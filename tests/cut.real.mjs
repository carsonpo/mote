// The cut example: a video editor, worked the way a person would — the
// mouse on the timeline and the monitor, the wheel, the keys, the buttons,
// the file dialog — and then its export judged by the browser's own player.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;
const setField = (id, v) =>
  `(()=>{const e=document.querySelector('#${id}');e.value=${JSON.stringify(String(v))};e.dispatchEvent(new Event('input',{bubbles:true}))})()`;
const helpers = `(()=>{
  // The longest the page went without running a timer.
  window.gap = 0; let last = performance.now();
  setInterval(() => { const n = performance.now(); if (n - last > gap) gap = n - last; last = n; }, 4);
  // What \`fs.save\` hands over.
  HTMLAnchorElement.prototype.click = function () { window.saved = fetch(this.href).then(r => r.blob()); window.savedAs = this.download; };
  // A point of the monitor's picture, as [r, g, b]; the middle if none is given.
  window.at = (x = 480, y = 270) => [...document.querySelector('#monitor').getContext('2d').getImageData(x, y, 1, 1).data].slice(0, 3);
  window.middle = () => at();
  window.names = () => [...document.querySelectorAll('.clip')].map(e => e.textContent.split(" ")[0]).join(" ");
  window.layers = () => [...document.querySelectorAll('.layer')].map(e => e.textContent).join(" | ");
})()`;

export default async (page) => {
  const out = [];
  await page.size(1440, 900);
  const wait = async (js, tries = 200) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  const mouse = (type, x, y, more = {}) =>
    page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type == "mouseReleased" ? 0 : 1, clickCount: 1, ...more });
  const click = async (x, y) => {
    await mouse("mousePressed", x, y);
    await mouse("mouseReleased", x, y);
    await page.sleep(150);
  };
  const drag = async (x, y, dx, dy) => {
    await mouse("mousePressed", x, y);
    for (let i = 1; i <= 10; i++) await mouse("mouseMoved", x + (dx * i) / 10, y + (dy * i) / 10);
    await mouse("mouseReleased", x + dx, y + dy);
    await page.sleep(250);
  };
  const tool = (label) => page.eval(`[...document.querySelectorAll('[role=button]')].find(e=>e.textContent==${JSON.stringify(label)}).click()`);
  const count = () => page.eval(text("#count"));
  await page.eval(helpers);

  // It opens with three clips, a title over the first and a badge over the third.
  await wait(`document.querySelectorAll('.clip').length==3 && document.querySelectorAll('.layer').length==2 && document.querySelectorAll('.tune').length==1`);
  out.push("opens with: " + (await page.eval(`names()`)) + "; over them: " + (await page.eval(`layers()`)) + "; under them: " + (await page.eval(`document.querySelector('.tune').textContent`)) + " (" + (await count()) + ")");
  await wait(`middle().some(v=>v>40)`);
  out.push("the monitor shows the first frame: " + (await page.eval(`middle().some(v=>v>40)`)));
  const [x0, y0] = await page.eval(`(()=>{const r=document.querySelector('#timeline').getBoundingClientRect();return [r.x,r.y]})()`);
  // Where things are on the timeline: 70 pixels a second; the upper row of layers, the clips, the music.
  const at = (seconds) => x0 + seconds * 70;
  const [upper, row, under] = [y0 + 42, y0 + 112, y0 + 190];

  // A click on the second clip picks it and moves the playhead there.
  await click(at(8.5), row);
  out.push("click at 8.5 s: the clock says " + (await page.eval(text("#clock"))) + ", picked " + (await page.eval(text("#picked-name"))));
  // It is the one that moves as it plays: larger at its end than at its start.
  out.push("  it is set to move over its length: " + (await page.eval(`document.querySelector('#zoomed').checked`)));

  // S splits it there.
  await page.key("s");
  await page.sleep(150);
  out.push("S: " + (await count()) + ", picked " + (await page.eval(text("#length-picked"))) + " long");

  // The first clip's right edge, dragged from 6 s back to 4 s.
  await drag(at(6) - 3, row, -140, 0);
  out.push("first clip trimmed by its edge: " + (await page.eval(text("#length-picked"))) + " (" + (await count()) + "), the monitor on its last frame at " + (await page.eval(text("#clock"))));

  // Later; then the clip now first is picked and removed.
  await tool("Later →");
  await page.sleep(150);
  out.push("moved later: " + (await page.eval(`names()`)));
  await click(at(1), row);
  await page.key("Delete");
  await page.sleep(150);
  out.push("the first picked, Delete: " + (await page.eval(`names()`)) + " (" + (await count()) + ")");

  // A look for the clip that is first now: the monitor goes grey. (Off to
  // one side: the title is over the middle.)
  await click(at(1), row);
  const grey = `(()=>{const [r,g,b]=at(200,120);return Math.abs(r-g)<4&&Math.abs(g-b)<4})()`;
  await page.sleep(300);
  out.push("the monitor is grey: " + (await page.eval(grey)));
  await page.eval(`[...document.querySelectorAll('.look')].find(e=>e.textContent=="Noir").click()`);
  out.push("and with the look Noir: " + (await wait(grey, 40)));

  // Twice the speed: half as long on the timeline.
  await page.eval(setField("speed", 2));
  await page.sleep(200);
  out.push("at twice the speed it is " + (await page.eval(text("#length-picked"))) + " long (" + (await count()) + "), and says so: " + (await page.eval(`document.querySelector('.clip').textContent`)));
  await page.eval(setField("pitch", 5));

  // T puts a title at the playhead; its words are edited, it is dragged
  // along the timeline (and snaps to the cut at 2 s), and dragged on the monitor.
  await page.key("Home");
  await page.key("t");
  await page.sleep(200);
  await page.eval(`(()=>{const e=document.querySelector('#words');e.value="Hello";e.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await page.sleep(150);
  out.push("T, and its words changed: " + (await page.eval(`layers()`)));
  // (It went on the upper row: the opening title is in the way on the lower.)
  await drag(at(1.5), upper, 137, 0);
  out.push("dragged along the timeline: " + (await page.eval(`document.querySelector('#layer').textContent.match(/from [0-9.]+ s/)[0]`)));
  const stage = await page.eval(`(()=>{const r=document.querySelector('#stage').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  const place = () => page.eval(`[...document.querySelectorAll('#layer span')].map(e=>e.textContent).find(t=>/^-?[0-9.]+, -?[0-9.]+$/.test(t))`);
  const was = await place();
  await drag(stage[0], stage[1], 93, -52);
  const now = await place();
  out.push("dragged on the monitor from " + was + ": right and up: " + (+now.split(", ")[0] > 0.05 && +now.split(", ")[1] < 0.28) + (process.env.VERBOSE ? ` (${now})` : ""));

  // The wheel zooms the monitor; Fit puts it back.
  await page.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: stage[0] + 100, y: stage[1], deltaX: 0, deltaY: -240 });
  await page.sleep(200);
  const zoomed = parseInt(await page.eval(text("#view")));
  await tool("Fit");
  await page.sleep(100);
  out.push("the wheel zooms the monitor in: " + (zoomed > 150) + (process.env.VERBOSE ? ` (${zoomed}%)` : "") + "; Fit: " + (await page.eval(text("#view"))));

  // Undo, three times: the move on the monitor, the move on the timeline, the title itself. Then one back.
  for (let i = 0; i < 3; i++) await page.key("z");
  await page.sleep(150);
  const undone = await page.eval(`layers()`);
  await page.key("Z");
  await page.sleep(150);
  out.push("Z three times: " + undone + "; Shift+Z: " + (await page.eval(`layers()`)));
  await page.key("z");

  // A dissolve: the second clip shares a second with the first, and the film is that much shorter.
  await click(at(3), row);
  const left = `Math.round(document.querySelectorAll('.clip')[1].offsetLeft)`;
  const before = await page.eval(left);
  await page.eval(setField("dissolve", 1));
  await page.sleep(150);
  out.push("a one-second dissolve into " + (await page.eval(text("#picked-name"))) + ": it starts " + (before - (await page.eval(left))) + " pixels (a second) sooner, over the end of the first");
  await page.eval(setField("dissolve", 0));
  // A clip dragged past its neighbour swaps with it; Z puts it back.
  await drag(at(1), row, 170, 0);
  const swapped = await page.eval(`names()`);
  await page.key("z");
  await page.sleep(150);
  out.push("the first clip dragged past the second: " + swapped + "; Z: " + (await page.eval(`names()`)));
  // The tune under it all, dragged a second later.
  await drag(at(3), under, 70, 0);
  out.push("the tune dragged along its row: " + (await page.eval(`document.querySelector('#tune')?.textContent.match(/from [0-9.]+ s/)?.[0] ?? "(not picked)"`)));

  // Space plays; the clock runs and the page stays live. The first clip's
  // sound has been through the stretcher by then: twice the pace, five
  // semitones up.
  await page.key("Home");
  await page.sleep(300);
  await page.eval(`gap = 0`);
  await page.key(" ");
  await page.sleep(1500);
  const clock = await page.eval(text("#clock"));
  await page.key(" ");
  const stall = await page.eval(`gap`);
  out.push("Space, a second and a half, Space: the clock is past one second: " + (clock >= "00:01:00" && clock < "00:02:00") + ", and the page never stalled 50 ms: " + (stall < 50));
  if (process.env.VERBOSE) out.push(`  (clock ${clock}; longest stall ${Math.round(stall)} ms)`);

  // A file of the user's own (63 frames with B-frames, from ffmpeg), through
  // the real file dialog: the protocol answers it as a person choosing would.
  // Memory is collected while the dialog is open, as it may be while a
  // person takes their time; the choice must still arrive.
  const mine = fileURLToPath(new URL("./fixtures/mp4/count.mp4", import.meta.url));
  await page.send("Page.setInterceptFileChooserDialog", { enabled: true });
  const seen = page.events.length;
  await page.click("#import");
  let dialog;
  for (let i = 0; i < 60 && !dialog; i++) {
    await page.sleep(50);
    dialog = page.events.slice(seen).find((e) => e.method == "Page.fileChooserOpened");
  }
  if (dialog) {
    await page.send("HeapProfiler.collectGarbage");
    await page.sleep(200);
    await page.send("DOM.setFileInputFiles", { files: [mine], backendNodeId: dialog.params.backendNodeId });
  }
  await wait(`document.querySelectorAll('.clip').length==4`, 100);
  out.push("Import opens a file dialog: " + !!dialog + "; chosen there: " + (await page.eval(`names()`)) + " (" + (await count()) + ")");

  // A video and a picture dropped on the window, and something that is neither.
  const drop = (b64, name, type) =>
    page.eval(`(()=>{const t=new DataTransfer();t.items.add(new File([Uint8Array.from(atob(${JSON.stringify(b64)}),c=>c.charCodeAt(0))],${JSON.stringify(name)},{type:${JSON.stringify(type)}}));document.querySelector('#timeline').dispatchEvent(new DragEvent("drop",{dataTransfer:t,bubbles:true,cancelable:true}))})()`);
  await drop(readFileSync(new URL("./fixtures/mp4/flat.mov", import.meta.url)).toString("base64"), "flat.mov", "video/quicktime");
  await wait(`document.querySelectorAll('.clip').length==5`, 100);
  out.push("a video dropped: " + (await page.eval(`names()`)) + " (" + (await count()) + ")");
  await drop(readFileSync(new URL("./fixtures/img/rgba8.png", import.meta.url)).toString("base64"), "spot.png", "image/png");
  await wait(`document.querySelectorAll('.layer').length==3`, 100);
  out.push("a picture dropped: " + (await page.eval(`layers()`)));
  await drop(Buffer.from("not a film").toString("base64"), "notes.txt", "text/plain");
  await wait(`!!document.querySelector('#add-error')`, 60);
  out.push("a text file dropped: " + (await page.eval(text("#add-error"))));

  // Export, and save.
  await page.eval(`gap = 0`);
  await tool("Export");
  await page.sleep(150);
  out.push("Export asks first: " + (await page.eval(`document.querySelector('dialog').open`)) + ", " + (await page.eval(text("#summary"))));
  await page.eval(`(()=>{const s=document.querySelector('#res');s.value="480p";s.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await page.eval(`document.querySelector('#go').click()`);
  out.push("exporting shows progress: " + (await wait(`!!document.querySelector('#rendering')`, 40)));
  await wait(`!!document.querySelector('#film')||!!document.querySelector('#render-error')`, 1200);
  const stall2 = await page.eval(`gap`);
  out.push("exported: " + (await page.eval(`(${text("#film")}).replace(/[0-9.]+ [KM]B/, "… MB")`)) + (await page.eval(`document.querySelector('#render-error')?.textContent ?? ""`)));
  out.push("  the page never stalled 50 ms meanwhile: " + (stall2 < 50));
  if (process.env.VERBOSE) out.push(`  (${await page.eval(text("#film"))}; longest stall ${Math.round(stall2)} ms)`);
  await tool("Save");
  // The browser's own player: the first clip is grey (Noir), and the title is over it in white.
  const played = await page.eval(`(async()=>{const b=await saved,v=document.createElement("video");v.muted=true;v.src=URL.createObjectURL(b);await new Promise((ok,no)=>{v.onloadeddata=ok;v.onerror=()=>no(Error("the browser cannot play it"))});
    v.currentTime=1.5;await new Promise(ok=>v.onseeked=ok);const c=new OffscreenCanvas(v.videoWidth,v.videoHeight),g=c.getContext("2d");g.drawImage(v,0,0);const [r,gg,bb]=g.getImageData(200,120,1,1).data;
    const d=g.getImageData(240,340,480,160).data;let white=0;for(let i=0;i<d.length;i+=4)if(d[i]>235&&d[i+1]>235&&d[i+2]>235)white++;
    return savedAs+": "+v.videoWidth+" × "+v.videoHeight+", "+v.duration.toFixed(1)+" s; its first clip is grey: "+(Math.abs(r-gg)<6&&Math.abs(gg-bb)<6)+"; the title is on it: "+(white>3000)${process.env.VERBOSE ? `+" ("+white+" white)"` : ""}})()`);
  out.push("  saved as " + played);
  if (process.env.SHOT) await page.shot(process.env.SHOT);
  return out;
};
