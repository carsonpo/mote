// `vid` and `reel` on tests/vid/app.mote. The fixture count.mp4 is 63 frames
// at 30 a second, frame N a flat grey of 16 + 3N (so a pixel says which
// frame it is), coded with B-frames; its sound is silence but for a tenth
// of a second of tone from 1.0 s.
const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;
const setField = (id, v) =>
  `(()=>{const e=document.querySelector('#${id}');e.value=${JSON.stringify(String(v))};e.dispatchEvent(new Event('input',{bubbles:true}))})()`;
// The frame the reel shows, from the green of a pixel (limited-range video: 219 steps of grey over 255).
const shown = `Math.round(document.querySelector('#reel').getContext('2d').getImageData(80,60,1,1).data[1]/3.493)`;

export default async (page) => {
  const out = [];
  const wait = async (js, tries = 120) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  const load = async (name) => {
    await page.eval(setField("file", name));
    await page.click("#load");
    await wait(`(${text("#info")})!="" || !!document.querySelector('#load-error')`);
    return (await page.eval(text("#info"))) || "refused: " + (await page.eval(text("#load-error")));
  };
  await wait(`(${text("#info")})!=""`);
  out.push("count.mp4: " + (await page.eval(text("#info"))));

  // vid.frame: any frame, in any order, is the frame asked for.
  let got = [];
  for (const k of [0, 1, 2, 7, 30, 31, 62, 12, 11, 45]) {
    await page.eval(setField("ft", k / 30 + 0.004));
    await page.click("#grab");
    await wait(`(${text("#seen")}).startsWith("${k / 30 + 0.004}:")`);
    got.push(Math.round(+(await page.eval(text("#seen"))).split(":")[1] / 3.493));
  }
  out.push("vid.frame at frames 0 1 2 7 30 31 62 12 11 45 gives: " + got.join(" "));

  // The reel, paused: set the time, see the frame. Forwards, backwards, across key frames.
  got = [];
  for (const k of [0, 5, 6, 7, 40, 39, 62, 20, 21, 3]) {
    await page.eval(setField("seek", k / 30 + 0.004));
    await wait(`${shown}==${k}`, 40);
    got.push(await page.eval(shown));
  }
  out.push("the reel, sent to frames 0 5 6 7 40 39 62 20 21 3, shows: " + got.join(" "));

  // Playing: the frame on show is the frame the time says, all the way.
  await page.eval(setField("seek", 0));
  await page.eval(`window.log=[];window.iv=setInterval(()=>log.push([+(${text("#t")}),${shown}]),40)`);
  await page.click("#play");
  await wait(`(${text("#t")})=="2.1"`, 100);
  await page.sleep(150);
  const log = (await page.eval(`clearInterval(iv),log`)).filter((x) => x[0] > 0 && x[0] < 2.1);
  const late = log.filter(([t, n]) => Math.abs(n - Math.floor(t * 30)) > 1).length;
  out.push(`played to the end: ${await page.eval(text("#t"))} s, and it has ${await page.eval(text("#state"))}`);
  out.push("while playing, the frame on show kept to the time: " + (log.length > 20 && late == 0) + (process.env.VERBOSE ? ` (${log.length} looks, ${late} late)` : ""));

  // Export the middle second, and judge the file three ways.
  await page.eval(setField("a", 0.5));
  await page.eval(setField("b", 1.5));
  await page.click("#cut");
  await page.click("#export");
  await wait(`!!document.querySelector('#get')||!!document.querySelector('#render-error')`, 300);
  out.push("exported 0.5 s to 1.5 s: " + ((await page.eval(`!!document.querySelector('#get')`)) || (await page.eval(text("#render-error")))) + ", progress " + (await page.eval(text("#progress"))));
  // 1. The browser's own player and its own reading of the file.
  out.push("  the browser plays it: " + (await page.eval(`(async()=>{const v=document.createElement("video");v.muted=true;v.src=document.querySelector('#get').href;await new Promise((ok,no)=>{v.onloadeddata=ok;v.onerror=()=>no(Error("video error"))});return v.videoWidth+"x"+v.videoHeight+", "+v.duration.toFixed(1)+" s"})()`)));
  // 2. Its sound: the tone that was at 1.0 s is now at 0.5 s.
  const tone = await page.eval(`(async()=>{const b=await new AudioContext({sampleRate:48000}).decodeAudioData(await (await fetch(document.querySelector('#get').href)).arrayBuffer()),x=b.getChannelData(0);let a=-1,z=-1;for(let i=0;i<x.length;i++)if(Math.abs(x[i])>0.1){if(a<0)a=i;z=i}return [a/48000,z/48000]})()`);
  out.push("  the tone runs from " + tone[0].toFixed(2) + " s to " + tone[1].toFixed(2) + " s" + (process.env.VERBOSE ? ` (${tone})` : ""));
  // 3. Opened again as a source: frames 15 to 44, each in its place.
  await page.click("#reopen");
  await wait(`(${text("#info")})!=""`);
  out.push("  opened again: " + (await page.eval(text("#info"))));
  got = [];
  // (Not frame 0: an encoder's first frame is its roughest, and here a level or two off.)
  for (const k of [1, 2, 14, 15, 29]) {
    await page.eval(setField("ft", k / 30 + 0.004));
    await page.click("#grab");
    await wait(`(${text("#seen")}).startsWith("${k / 30 + 0.004}:")`);
    got.push(Math.round(+(await page.eval(text("#seen"))).split(":")[1] / 3.493));
    if (process.env.VERBOSE) out.push("   raw " + (await page.eval(text("#seen"))));
  }
  out.push("  its frames 1 2 14 15 29 are the source's 16 17 29 30 44: " + got.join(" "));
  if (process.env.VERBOSE) out.push("  (last raw: " + (await page.eval(text("#seen"))) + ")");

  // ---- A film is more than cuts. Back to the source.
  out.push("count.mp4 again: " + (await load("count.mp4")).slice(0, 14));
  const px = (x, y) => page.eval(`[...document.querySelector('#reel').getContext('2d').getImageData(${x},${y},1,1).data].slice(0,3).join()`);
  const set = async (fields) => {
    for (const [k, v] of Object.entries(fields)) await page.eval(setField(k, v));
    await page.click("#cut");
    await page.sleep(60);
  };
  const seek = async (t) => {
    await page.eval(setField("seek", t));
    await page.sleep(250);
  };
  const plain = { a: 0, b: 2.1, speed: 1, pitch: 0, scale: 1, fade: 0, grow: 0, over: 0, dis: 0, music: 0 };
  // Export once more: the progress starts over, and the link is new when it is done.
  const again = async () => {
    const was = await page.eval(`document.querySelector('#get').href`);
    await page.click("#export");
    await wait(`document.querySelector('#get').href!=${JSON.stringify(was)}||!!document.querySelector('#render-error')`, 400);
  };

  // Speed: at twice the pace, half a second in is frame 30.
  await set({ ...plain, speed: 2 });
  await seek(0.504);
  await wait(`${shown}==30`, 40);
  out.push("at speed 2, the reel at 0.5 s shows frame " + (await page.eval(shown)));

  // Placing: at half size the corner is bare and the middle is the picture;
  // growing to full size over the clip, the corner fills by the end.
  await set({ ...plain, scale: 0.5 });
  await seek(1.004);
  out.push("at half size: corner " + (await px(5, 5)) + ", middle frame " + (await page.eval(shown)));
  await set({ ...plain, scale: 0.5, grow: 1 });
  await seek(2.09);
  out.push("grown to full size by the end, the corner is the picture: " + ((await px(5, 5)) != "0,0,0"));

  // Fades: a clip that fades in over a second is half as bright half a second in.
  await set({ ...plain, fade: 1 });
  await seek(0.504);
  const half = +(await px(80, 60)).split(",")[1];
  out.push("half-way through a fade in, frame 15 (grey 52) shows as about half: " + (half > 20 && half < 32) + (process.env.VERBOSE ? ` (${half})` : ""));

  // Layers: a picture for a stretch of time, and a text.
  await set({ ...plain, over: 1 });
  await seek(0.304);
  const before = await px(120, 60);
  await seek(1.204);
  const during = await px(120, 60);
  await seek(0.704);
  const fading = (await px(120, 60)).split(",").map(Number);
  out.push("a red square over the right from 0.5 s: before it " + (before.split(",")[0] == before.split(",")[1] ? "grey" : before) + ", during " + during + ", fading in it is between: " + (fading[0] > 100 && fading[0] < 220 && fading[1] > 10));
  const green = await page.eval(`(()=>{const d=document.querySelector('#reel').getContext('2d').getImageData(0,0,80,120).data;let n=0;for(let i=0;i<d.length;i+=4)if(d[i+1]>200&&d[i]<60&&d[i+2]<60)n++;return n})()`);
  out.push("a green text over the left: " + (green > 300) + (process.env.VERBOSE ? ` (${green} green pixels)` : ""));

  // All of it exported: speed 2 with the layers, opened again.
  await set({ ...plain, speed: 2, over: 1 });
  await again();
  out.push("exported at speed 2 with the layers: " + (await page.eval(`document.querySelector('#render-error')?.textContent ?? "done"`)));
  // The text layer runs to 9 s, so the film does; the clip is its first 1.05 s.
  const heard = await page.eval(`(async()=>{const b=await new AudioContext({sampleRate:48000}).decodeAudioData(await (await fetch(document.querySelector('#get').href)).arrayBuffer()),x=b.getChannelData(0);let a=-1,z=-1,ups=0;for(let i=1;i<x.length;i++){if(Math.abs(x[i])>0.1){if(a<0)a=i;z=i}}for(let i=a+240;i<z-240;i++)if(x[i-1]<0&&x[i]>=0)ups++;return [a/48000,z/48000,ups/((z-a-480)/48000),b.duration]})()`);
  // (The stretch that keeps the pitch smears an edge by a hundredth of a second or two.)
  const about = (v, want, by) => Math.abs(v - want) <= by;
  out.push("  its tone, from 1.0 s to 1.1 s at 1000 Hz, now runs from 0.5 s to 0.55 s at the same pitch: " + (about(heard[0], 0.5, 0.03) && about(heard[1], 0.55, 0.03) && about(heard[2], 1000, 40)) + ", in a film of " + heard[3].toFixed(1) + " s" + (process.env.VERBOSE ? ` (${heard})` : ""));
  await page.click("#reopen");
  await wait(`(${text("#info")})!=""`);
  await page.eval(setField("gx", 12));
  await page.eval(setField("gy", 6));
  got = [];
  for (const at of [0.404, 0.704, 1.204]) {
    await page.eval(setField("ft", at));
    await page.click("#grab");
    await wait(`(${text("#seen")}).startsWith("${at}:")`);
    const [, g0, rgb] = (await page.eval(text("#seen"))).split(":");
    const [r, g, b] = rgb.split(",").map(Number);
    got.push(`frame ${Math.round(+g0 / 3.493)} ${r > 200 && g < 60 ? "red" : Math.abs(r - g) < 12 ? "grey" : "between"}`);
  }
  out.push("  opened again, at 0.4, 0.7 and 1.2 s the top-left and the square's place are: " + got.join("; "));

  // Pitch: an octave up, the tone is where it was and twice as high.
  await load("count.mp4");
  await set({ ...plain, pitch: 12 });
  await again();
  const high = await page.eval(`(async()=>{const b=await new AudioContext({sampleRate:48000}).decodeAudioData(await (await fetch(document.querySelector('#get').href)).arrayBuffer()),x=b.getChannelData(0);let a=-1,z=-1,ups=0;for(let i=1;i<x.length;i++){if(Math.abs(x[i])>0.1){if(a<0)a=i;z=i}}for(let i=a+240;i<z-240;i++)if(x[i-1]<0&&x[i]>=0)ups++;return [a/48000,z/48000,ups/((z-a-480)/48000)]})()`);
  out.push("pitched up an octave, the tone still runs from 1.0 s to 1.1 s, at 2000 Hz: " + (about(high[0], 1, 0.03) && about(high[1], 1.1, 0.03) && about(high[2], 2000, 60)) + (process.env.VERBOSE ? ` (${high})` : ""));
  // A dissolve: the first second (frames 0 to 29), its last 0.3 s shared with
  // what follows 1.5 s (frame 45 on). Half-way through, the picture is half of each.
  await set({ ...plain, dis: 0.3, music: 1 });
  await wait(`!document.querySelector('#cut-error')`, 5);
  await seek(0.304);
  const alone = await page.eval(shown);
  await seek(0.854);
  const mixed = +(await px(80, 60)).split(",")[1];
  await seek(1.004);
  out.push("a dissolve: before it frame " + alone + "; half-way, between frames 25 and 49 (grey 130): " + (Math.abs(mixed - 130) <= 6) + (process.env.VERBOSE ? ` (${mixed})` : "") + "; after it frame " + (await page.eval(shown)));
  // Exported, with a sound of its own under it: 660 Hz from 0.2 s to 0.7 s.
  await again();
  const mix = await page.eval(`(async()=>{const b=await new AudioContext({sampleRate:48000}).decodeAudioData(await (await fetch(document.querySelector('#get').href)).arrayBuffer()),x=b.getChannelData(0);let a=-1,z=-1,ups=0;for(let i=1;i<x.length;i++){if(Math.abs(x[i])>0.1){if(a<0)a=i;z=i}}for(let i=a+240;i<z-240;i++)if(x[i-1]<0&&x[i]>=0)ups++;return [a/48000,z/48000,ups/((z-a-480)/48000),b.duration]})()`);
  out.push("  exported with a tone of its own under it: it runs from 0.2 s to 0.7 s at 660 Hz: " + (about(mix[0], 0.2, 0.02) && about(mix[1], 0.7, 0.02) && about(mix[2], 660, 15)) + ", in a film of " + mix[3].toFixed(1) + " s" + (process.env.VERBOSE ? ` (${mix})` : ""));
  await page.click("#reopen");
  await wait(`(${text("#info")})!=""`);
  await page.eval(setField("gx", 8));
  await page.eval(setField("ft", 0.854));
  await page.click("#grab");
  await wait(`(${text("#seen")}).startsWith("0.854:")`);
  const both = +(await page.eval(text("#seen"))).split(":")[2].split(",")[1];
  out.push("  opened again, the dissolve is in the file: " + (Math.abs(both - 130) <= 10) + (process.env.VERBOSE ? ` (${both})` : ""));
  await load("count.mp4");
  await set(plain);

  // Other files.
  for (const name of ["plain.mp4", "flat.mov", "turned.mp4", "silent.mp4", "pcm.mov", "pieces.mp4", "hevc.mp4", "sw.js"])
    out.push(name + ": " + (await load(name)).replace(/this browser cannot decode hvc1.*/, "this browser cannot decode hvc1…"));
  return out;
};
