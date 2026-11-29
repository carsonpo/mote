// Clips (examples/kreative/clips): the main flows of the editor, driven as a
// person would: files dropped in, clips dragged to the timeline, trimmed, cut,
// ripple-deleted, joined by a transition, a title laid over, the playhead
// scrubbed and the frame read, undo and redo, the project saved and reopened.
// Serve it (mote dev or mote serve: the project store needs http), then
//   GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" \
//     node tests/real.mjs http://localhost:5141/ tests/kreative_clips.real.mjs
// (colour is worked by the graphics card, so the browser is given one, in software).
// The program monitor is one canvas (#monitor), the sequence played as a film: what it
// shows is read from its pixels.
// count.mp4 is 63 frames at 30 a second, frame N a flat grey of 16 + 3N.
import { readFileSync } from "node:fs";

export default async (page) => {
  const out = [];
  try {
    await run(page, out);
  } catch (e) {
    out.push("threw: " + e.message.split("\n")[0]);
  }
  if (process.env.SHOT) await page.shot(process.env.SHOT);
  return out;
};

const run = async (page, out) => {
  const fx = (n) => new URL("./fixtures/" + n, import.meta.url);
  const mouse = (type, x, y) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type == "mouseReleased" ? 0 : 1, clickCount: 1 });
  const drag = async (x0, y0, x1, y1, steps = 10) => {
    await mouse("mousePressed", x0, y0);
    for (let i = 1; i <= steps; i++) await mouse("mouseMoved", x0 + ((x1 - x0) * i) / steps, y0 + ((y1 - y0) * i) / steps);
    await page.sleep(40);
    await mouse("mouseReleased", x1, y1);
    await page.sleep(150);
  };
  const click = async (x, y) => {
    await mouse("mousePressed", x, y);
    await mouse("mouseReleased", x, y);
    await page.sleep(100);
  };
  const drop = (name, type) =>
    page.eval(`(()=>{const t=new DataTransfer();t.items.add(new File([Uint8Array.from(atob(${JSON.stringify(readFileSync(fx(name)).toString("base64"))}),c=>c.charCodeAt(0))],${JSON.stringify(name.split("/").pop())},{type:${JSON.stringify(type)}}));document.querySelector('#app').dispatchEvent(new DragEvent("drop",{dataTransfer:t,bubbles:true,cancelable:true}))})()`);
  const wait = async (js, tries = 100) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  const txt = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? "(nothing)"`);
  const key = async (k, mods = 0) => {
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: k, modifiers: mods });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k, modifiers: mods });
    await page.sleep(80);
  };
  const down = (k) => page.send("Input.dispatchKeyEvent", { type: "keyDown", key: k });
  const up = (k) => page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k });
  // Ctrl held round a key, as the app follows the modifiers itself.
  const ctrl = async (k, shift) => {
    await down("Control");
    if (shift) await down("Shift");
    await key(k);
    if (shift) await up("Shift");
    await up("Control");
    await page.sleep(80);
  };
  // Every clip as track:kind@start+length, in order.
  const clips = (kind = "") =>
    page.eval(`[...document.querySelectorAll('.clip')].filter(e=>${JSON.stringify(kind)}==""||e.dataset.kind==${JSON.stringify(kind)}).map(e=>e.dataset.track+":"+e.dataset.kind+"@"+(+e.dataset.at).toFixed(2)+"+"+(+e.dataset.len).toFixed(2)).sort().join(" ")`);
  // Where second `t` on track `name` is on the screen.
  const tl = (t, name) =>
    page.eval(`(()=>{const r=document.querySelector('#timeline').getBoundingClientRect(),z=+document.querySelector('#zoom').value,h=[...document.querySelectorAll('.track-head')].find(e=>e.firstElementChild.textContent.trim()==${JSON.stringify(name)}).getBoundingClientRect();return [r.x+${t}*z,h.y+h.height/2+6]})()`);
  const ruler = (t) => page.eval(`(()=>{const r=document.querySelector('#timeline').getBoundingClientRect(),z=+document.querySelector('#zoom').value;return [r.x+${t}*z,r.y+8]})()`);
  const row = (name) => page.eval(`(()=>{const e=[...document.querySelectorAll('.prow')].find(e=>e.textContent.includes(${JSON.stringify(name)}));const r=e.getBoundingClientRect();return [r.x+70,r.y+r.height/2]})()`);
  const tab = (id) => page.eval(`document.querySelector('.tab[data-tab="${id}"]').click()`);
  const menu = async (name, item) => {
    await page.eval(`document.querySelector('.menu[data-menu="${name}"]').click()`);
    await page.sleep(120);
    await page.eval(`[...document.querySelectorAll('[role=menuitem]')].find(e=>e.textContent.trim().startsWith(${JSON.stringify(item)})).click()`);
    await page.sleep(150);
  };
  // A pixel of the program monitor; the frame of count.mp4 it shows there (its corner, clear
  // of any title); and how many of its pixels are white (a title's letters).
  const pixel = (x, y) => page.eval(`[...document.querySelector('#monitor').getContext('2d').getImageData(${x},${y},1,1).data].slice(0,3)`);
  const frame = async (x = 4, y = 4) => Math.round((await pixel(x, y))[1] / 3.493);
  const white = () => page.eval(`(()=>{const c=document.querySelector('#monitor'),d=c.getContext('2d').getImageData(0,0,c.width,c.height).data;let n=0;for(let i=0;i<d.length;i+=4)if(d[i]>235&&d[i+1]>235&&d[i+2]>235)n++;return n})()`);

  await page.size(1440, 900);
  await page.sleep(600);
  await page.eval(`localStorage.clear(); HTMLAnchorElement.prototype.click = function () { window.saved = fetch(this.href).then(r => r.blob()); window.savedAs = this.download; }`);
  await page.reload();
  await wait(`!!document.querySelector('.seq-tab')`);
  out.push("opens with: " + (await txt(".seq-tab")) + ", " + (await txt("#seq-info")));

  // Import.
  await drop("mp4/count.mp4", "video/mp4");
  await wait(`document.querySelectorAll('.prow').length>=2&&!document.querySelector('#busy')`);
  await drop("mp4/plain.mp4", "video/mp4");
  await wait(`document.querySelectorAll('.prow').length>=3&&!document.querySelector('#busy')`);
  await drop("mp4/tone.wav", "audio/wav");
  await drop("img/rgba8.png", "image/png");
  await wait(`document.querySelectorAll('.prow').length>=5&&!document.querySelector('#busy')`);
  out.push("imported: " + (await page.eval(`[...document.querySelectorAll('.prow')].map(e=>e.dataset.kind+" "+e.children[1].textContent).join(", ")`)));

  // The same clip on the timeline twice: dragged from the project, the second snapping to the first's end.
  let from = await row("count.mp4");
  let to = await tl(0, "V1");
  await drag(from[0], from[1], to[0] + 2, to[1], 12);
  out.push("dragged to V1 at 0: " + (await clips()) + "; the sequence took its shape: " + (await txt("#seq-info")));
  to = await tl(2.14, "V1");
  await drag(from[0], from[1], to[0], to[1], 12);
  out.push("dragged again near its end (snaps): " + (await clips("video")));

  // Trim: the second clip's tail pulled 0.6 s in; then its head 0.3 s in (leaves a gap).
  let a = await tl(4.2 - 0.02, "V1");
  await drag(a[0], a[1], a[0] - 60, a[1]);
  out.push("tail trimmed by 0.6 s (sound follows, linked): " + (await clips()));
  await ctrl("z");
  a = await tl(2.1 + 0.02, "V1");
  await drag(a[0], a[1], a[0] + 30, a[1]);
  out.push("head trimmed by 0.3 s: " + (await clips("video")));
  await ctrl("z");
  out.push("undo: " + (await clips("video")));

  // Razor: C, a click at 1.0 s on the first clip.
  await key("c");
  a = await tl(1.0, "V1");
  await click(a[0], a[1]);
  await key("v");
  out.push("razor at 1.0 s: " + (await clips("video")));

  // Ripple delete: the piece from 1.0 to 2.1 picked, Shift+Delete; what follows closes up.
  a = await tl(1.5, "V1");
  await click(a[0], a[1]);
  await down("Shift");
  await key("Delete");
  await up("Shift");
  out.push("ripple delete of the middle piece: " + (await clips()));

  // Ripple and rolling edits at the cut (1.0 s).
  await key("b");
  a = await tl(1.0 - 0.02, "V1");
  await drag(a[0], a[1], a[0] - 20, a[1]);
  out.push("ripple tool, first clip's tail 0.2 s in: " + (await clips("video")));
  await key("n");
  a = await tl(0.8 + 0.02, "V1");
  await drag(a[0], a[1], a[0] + 10, a[1]);
  out.push("rolling tool, the cut 0.1 s later: " + (await clips("video")));
  await key("y");
  a = await tl(1.5, "V1");
  const was = await page.eval(`[...document.querySelectorAll('.clip')].filter(e=>e.dataset.kind=="video").map(e=>(+e.dataset.from).toFixed(2)).join(",")`);
  await drag(a[0], a[1], a[0] + 10, a[1]);
  out.push("slip tool, the second clip 0.1 s: source in was " + was + ", is " + (await page.eval(`[...document.querySelectorAll('.clip')].filter(e=>e.dataset.kind=="video").map(e=>(+e.dataset.from).toFixed(2)).join(",")`)) + "; " + (await clips("video")));
  await key("v");

  // A transition on the cut: the second clip picked, Ctrl+D.
  a = await tl(1.6, "V1");
  await click(a[0], a[1]);
  await ctrl("d");
  out.push("Ctrl+D: " + (await page.eval(`[...document.querySelectorAll('.trans')].map(e=>e.textContent.trim()).join(", ")`)) + " (" + (await page.eval(`document.querySelectorAll('.trans').length`)) + ")");
  // Its controls: picked on the timeline, made a wipe half a second long.
  a = await tl(0.9, "V1");
  const top = await page.eval(`document.querySelector('.trans').getBoundingClientRect().y+5`);
  await click(a[0] + 4, top);
  await tab("fxc");
  await page.sleep(100);
  await page.eval(`(()=>{const s=document.querySelector('#trans-kind');s.value="wipeL";s.dispatchEvent(new Event('change',{bubbles:true}));const d=document.querySelector('#trans-dur');d.value="0.5";d.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await page.sleep(150);
  out.push("made a wipe of half a second: " + (await page.eval(`[...document.querySelectorAll('.trans')].map(e=>e.textContent.trim()+" "+Math.round(e.getBoundingClientRect().width)+"px").join(", ")`)));
  // Half way through it the incoming picture is cut in half.
  a = await ruler(0.9);
  await click(a[0], a[1]);
  await page.sleep(300);
  out.push("at 0.9 s, half way: the left of the monitor shows the incoming clip's frame " + (await frame(20, 60)) + ", the right the outgoing clip's frame " + (await frame(140, 60)));

  // A title.
  await ctrl("t");
  await page.sleep(150);
  const letters = await white();
  out.push("a title: " + (await clips("title")) + ", its letters white on the monitor: " + (letters > 20) + (process.env.VERBOSE ? ` (${letters} pixels)` : ""));
  await page.eval(`(()=>{const e=document.querySelector('#title-text');e.value="Hello Clips";e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await page.sleep(150);
  out.push("reworded to \"Hello Clips\", more of the monitor is letters: " + ((await white()) > letters * 1.5) + (process.env.VERBOSE ? ` (${await white()} pixels)` : ""));

  // Scrub: a press on the ruler, and the frame on the monitor is that frame.
  const seen = [];
  for (const t of [0.5, 0.1, 1.5]) {
    a = await ruler(t);
    await click(a[0], a[1]);
    await wait(`true`, 1);
    await page.sleep(350);
    seen.push((await txt("#tc")) + " shows frame " + (await frame()));
  }
  out.push("scrubbed: " + seen.join("; "));
  await key("ArrowRight");
  await page.sleep(300);
  out.push("one frame on: " + (await txt("#tc")) + " shows frame " + (await frame()));

  // An effect with keyframes: opacity from 100 at the clip's start to 20 half a second in.
  a = await tl(0.3, "V1");
  await click(a[0], a[1]);
  await key("Home");
  await page.eval(`document.querySelector('.par[data-k="op"] .stopwatch').click()`);
  a = await ruler(0.5);
  await click(a[0], a[1]);
  await page.eval(`(()=>{const e=document.querySelector('.par[data-k="op"] input');e.value="20";e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  a = await ruler(0.25);
  await click(a[0], a[1]);
  await page.sleep(200);
  // (Frame 8 of count.mp4 is a grey of 28 on a screen.)
  const dimmed = (await pixel(4, 4))[1];
  out.push("opacity keyed 100 to 20 over half a second, at 0.25 s the monitor's frame 8 is about 0.57 as bright: " + (dimmed / 28).toFixed(1));
  await tab("effects");
  await page.eval(`[...document.querySelectorAll('.fx-row')].find(e=>e.textContent.includes("Colour correction")).dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))`);
  await page.sleep(150);
  const par = (k, v) => page.eval(`(()=>{const e=document.querySelector('.par[data-k="${k}"] input');e.value="${v}";e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await par("expo", 1);
  await page.sleep(250);
  out.push("colour correction applied, exposure +1: the monitor is " + ((await pixel(4, 4))[1] / dimmed).toFixed(1) + " times as bright");
  // Lift, gamma, gain: the red gain doubled.
  await tab("effects");
  await page.eval(`[...document.querySelectorAll('.fx-row')].find(e=>e.textContent.includes("Lift, gamma, gain")).dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))`);
  await page.sleep(150);
  await par("gr", 100);
  await page.sleep(250);
  const tinted = await pixel(4, 4);
  out.push("lift, gamma, gain applied, red gain doubled: red is " + (tinted[0] / tinted[1]).toFixed(1) + " times green");
  await tab("project");

  // From the source monitor: marks, then an overwrite at the playhead on V2.
  a = await row("plain.mp4");
  await click(a[0], a[1]);
  await click(a[0], a[1]);
  await page.sleep(300);
  a = await page.eval(`(()=>{const r=document.querySelector('#src-bar').getBoundingClientRect();return [r.x,r.y+6,r.width]})()`);
  await click(a[0] + a[2] * 0.2, a[1]);
  await page.eval(`[...document.querySelectorAll('#src-pane ~ div [role=button]')][0].click()`);
  await click(a[0] + a[2] * 0.6, a[1]);
  await page.eval(`[...document.querySelectorAll('#src-pane ~ div [role=button]')][1].click()`);
  await page.sleep(100);
  out.push("source marked: " + (await txt("#src-dur")) + " of plain.mp4");
  await key("End");
  const before = await clips("video");
  await key(".");
  out.push("overwrite at the end: " + (await clips("video")).replace(before, "…"));
  await key("Home");
  await key(",");
  out.push("insert at the start (everything moves later): " + (await clips("video")));
  await ctrl("z");

  // Marks on the sequence, a marker, lift.
  a = await ruler(0.2);
  await click(a[0], a[1]);
  await key("i");
  a = await ruler(0.4);
  await click(a[0], a[1]);
  await key("o");
  await key("m");
  await tab("info");
  out.push("in and out: " + (await txt("#info-range")) + "; markers: " + (await page.eval(`document.querySelectorAll('.marker').length`)));
  await key(";");
  out.push("lift: " + (await clips("video")));
  await ctrl("z");
  await tab("project");

  // Playing: time moves, and J K L.
  await key("Home");
  await key(" ");
  await page.sleep(700);
  await key(" ");
  const played = await txt("#tc");
  await key("l");
  await key("l");
  await page.sleep(300);
  const fast = await txt("#rate");
  await key("k");
  out.push("played 0.7 s to " + played + " (moved: " + (played != "00:00:00:00") + "); L twice: " + fast);
  // The meters read the sound itself: the second clip's tenth of a second of tone is at 1.9 s.
  const meters = `Math.max(...[...document.querySelectorAll('.master-meter')].map(e=>parseFloat(e.style.height)||0))`;
  a = await ruler(1.7);
  await click(a[0], a[1]);
  // (Read at every change of a meter as well as on a timer: a tenth of a second of tone may be one frame of the meters.)
  await page.eval(`window.rose=0;window.mo=new MutationObserver(()=>{rose=Math.max(rose,${meters})});document.querySelectorAll('.master-meter').forEach(e=>mo.observe(e,{attributes:true,attributeFilter:['style']}));window.iv=setInterval(()=>{rose=Math.max(rose,${meters})},15)`);
  await key(" ");
  await page.sleep(60);
  const quiet = await page.eval(`rose`);
  await page.sleep(1500);
  await key(" ");
  const rose = await page.eval(`clearInterval(iv),mo.disconnect(),rose`);
  if (process.env.VERBOSE) out.push("  (sound: " + (await clips("audio")) + "; stopped at " + (await txt("#tc")) + ")");
  await page.sleep(100);
  out.push("the master meters, played from 1.7 s: still down before the tone: " + (quiet == 0) + ", up while it sounds: " + (rose > 30) + ", down again once stopped: " + ((await page.eval(meters)) == 0) + (process.env.VERBOSE ? ` (${quiet}, ${rose})` : ""));

  // More of the editing model: a copy dragged up a track with Alt, a slide, a frame held, a clip reversed, a nest.
  a = await tl(0.3, "V1");
  let b = await tl(0.3, "V3");
  await down("Alt");
  await drag(a[0], a[1], b[0], b[1]);
  await up("Alt");
  out.push("Alt-drag leaves a copy: on V3 " + (await clips("video")).split(" ").filter((c) => c.startsWith("V3")).join(" "));
  await ctrl("z");
  a = await ruler(0.3);
  await click(a[0], a[1]);
  a = await tl(0.35, "V1");
  await click(a[0], a[1]);
  await menu("Clip", "Hold frame");
  a = await ruler(0.6);
  await click(a[0], a[1]);
  await page.sleep(350);
  // (The clip is at a fifth of its opacity there and twice as bright: the grey is 0.4 of the frame's.)
  out.push("frame held from 0.3 s, at 0.6 s the monitor still shows frame " + Math.round((await pixel(4, 4))[1] / 0.4 / 3.493));
  await ctrl("z");
  a = await tl(0.35, "V1");
  await click(a[0], a[1]);
  await ctrl("r");
  await page.sleep(200);
  await page.eval(`document.querySelector('#speed-dialog [role=checkbox], #speed-dialog input[type=checkbox]').click()`);
  await page.eval(`document.querySelector('#sp-ok').click()`);
  await page.sleep(300);
  a = await ruler(0.1);
  await click(a[0], a[1]);
  await page.sleep(350);
  // (At 0.1 s its opacity is 0.84, and it is twice as bright. A reversed clip shows the frame that ends at each moment.)
  out.push("the first clip (frames 0 to 27) reversed: at 0.1 s the monitor shows frame " + Math.round((await pixel(4, 4))[1] / 1.68 / 3.493));
  await ctrl("z");
  const unnested = await pixel(4, 4);
  await ctrl("a");
  await menu("Clip", "Nest");
  await page.sleep(500);
  out.push("nest: " + (await clips()) + "; sequences: " + (await page.eval(`[...document.querySelectorAll('.seq-tab')].map(e=>e.textContent).join(", ")`)) + "; the monitor shows what it did: " + ((await pixel(4, 4)).join() == unnested.join()));
  await ctrl("z");
  await key("Escape");

  // Undo and redo, through the history.
  const n0 = await txt("#hist-count");
  const c0 = await clips();
  await ctrl("z");
  await ctrl("z");
  const c1 = await clips();
  await ctrl("z", true);
  await ctrl("z", true);
  out.push("history " + n0 + "; two undos change the timeline: " + (c0 != c1) + "; two redos bring it back: " + ((await clips()) == c0));

  // Save, reload, and it is all there.
  const kept = await clips();
  await ctrl("s");
  await wait(`document.querySelector('#status').textContent.startsWith("Saved")`);
  out.push("saved: " + (await txt("#status")));
  await page.reload();
  await wait(`document.querySelectorAll('.clip').length>0&&!document.querySelector('#busy')`, 200);
  await page.sleep(300);
  out.push("reopened after a reload: the same clips: " + ((await clips()) == kept) + ", files: " + (await page.eval(`document.querySelectorAll('.prow').length`)) + ", transition: " + (await page.eval(`[...document.querySelectorAll('.trans')].map(e=>e.textContent.trim()).join(", ")`)) + ", title: " + JSON.stringify(await page.eval(`[...document.querySelectorAll('.clip')].find(e=>e.dataset.kind=="title")?.textContent.replace("fx","").trim() ?? ""`)));

  // What the monitor shows at three moments, at three places: a clip dimmed, brightened and
  // tinted; the middle of the wipe; the title over the second clip.
  const places = [[20, 60], [140, 60], [4, 4]];
  const moments = [0.1, 0.9, 2];
  const shown = [];
  for (const t of moments) {
    a = await ruler(t);
    await click(a[0], a[1]);
    await page.sleep(450);
    const row = [];
    for (const [x, y] of places) row.push(await pixel(x, y));
    shown.push(row);
  }

  // Export: an MP4 comes out, as long as the sequence.
  await page.eval(`HTMLAnchorElement.prototype.click = function () { window.saved = fetch(this.href).then(r => r.blob()); window.savedAs = this.download; }`);
  const total = await txt("#total");
  await menu("File", "Export media");
  await page.eval(`document.querySelector('#go-export').click()`);
  await wait(`document.querySelector('#status').textContent.startsWith("Exported")||!!document.querySelector('#render-error')`, 600);
  out.push("export of " + total + ": " + (await txt("#status")) + (await page.eval(`document.querySelector('#render-error')?.textContent ?? ""`)) + "; " + (await page.eval(`(async()=>{if(!window.saved)return "nothing saved";const b=await saved;const v=document.createElement('video');v.src=URL.createObjectURL(b);await new Promise(r=>{v.onloadedmetadata=r;v.onerror=r});return savedAs+", "+v.videoWidth+" × "+v.videoHeight+", "+v.duration.toFixed(1)+" s"})()`)));
  // And the file is the film the monitor showed: the same colours at the same moments and places.
  // (Each moment is read once the video element has painted the frame it was sent to, which can be after `seeked`.)
  const filed = await page.eval(`(async()=>{const b=await saved;const v=document.createElement('video');v.muted=true;v.src=URL.createObjectURL(b);await new Promise(r=>{v.onloadeddata=r;v.onerror=r});const c=document.createElement('canvas');c.width=v.videoWidth;c.height=v.videoHeight;const g=c.getContext('2d',{willReadFrequently:true});const out=[];for(const t of ${JSON.stringify(moments)}){const painted=new Promise(r=>{v.requestVideoFrameCallback(r);setTimeout(r,1000)});v.currentTime=t+0.017;await new Promise(r=>v.onseeked=r);await painted;g.drawImage(v,0,0);out.push(${JSON.stringify(places)}.map(p=>[...g.getImageData(p[0],p[1],1,1).data].slice(0,3)))}return out})()`);
  const same = shown.map((row, i) => row.every((c, j) => c.every((v, k) => Math.abs(v - filed[i][j][k]) <= 16)));
  out.push("the file shows what the monitor showed at 0.1 s (a clip dimmed, brightened, tinted), 0.9 s (half way through the wipe) and 2 s (the title's clip): " + same.join(" ") + (process.env.VERBOSE ? ` (monitor ${JSON.stringify(shown)}, file ${JSON.stringify(filed)})` : ""));

  // An effect carried from its panel onto a clip (`drag=` on the row, `dropped=` on the timeline).
  await tab("effects");
  await page.sleep(150);
  const fxAt = await page.eval(`(()=>{const r=[...document.querySelectorAll('.fx-row')].find(e=>e.textContent.includes("Colour correction")).getBoundingClientRect();return [r.x+40,r.y+r.height/2]})()`);
  const onClip = await tl(1, "V1");
  await drag(fxAt[0], fxAt[1], onClip[0], onClip[1], 12);
  out.push("an effect carried onto a clip: " + (await txt("#status")));
};
