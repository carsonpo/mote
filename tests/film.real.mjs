// What a film is made of beyond a row of cuts, on tests/film/app.mote: each
// scene is seen on the reel, exported, and seen again in the file, so that
// what is shown and what is exported are held to the same picture.
// count.mp4 is 63 frames at 30 a second, frame N a flat grey of 16 + 3N,
// which a screen shows as about 3.49 N (so frame 60 is 210, frame 30 is 105
// and frame 6 is 21); tone.wav is half a second of 660 Hz.
const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;
const setField = (id, v) =>
  `(()=>{const e=document.querySelector('#${id}');e.value=${JSON.stringify(String(v))};e.dispatchEvent(new Event('input',{bubbles:true}))})()`;

export default async (page) => {
  const out = [];
  const loud = !!process.env.VERBOSE;
  const wait = async (js, tries = 120) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  await wait(`(${text("#info")})=="ready" || !!document.querySelector('#load-error')`);
  if ((await page.eval(text("#info"))) != "ready") return ["did not load: " + (await page.eval(text("#load-error")))];

  let exports = 0;
  // A scene, on the reel at `t`.
  const scene = async (name, t = 0) => {
    await page.eval(setField("scene", name));
    await page.click("#cut");
    await page.eval(setField("seek", t));
    await page.sleep(300);
  };
  const seek = async (t) => {
    await page.eval(setField("seek", t));
    await page.sleep(300);
  };
  // A pixel of the reel, and of the exported file at `t`.
  const reel = async (x, y) => (await page.eval(`[...document.querySelector('#reel').getContext('2d').getImageData(${x},${y},1,1).data].slice(0,3)`));
  const file = async (t, x, y) => {
    await page.eval(setField("ft", t));
    await page.eval(setField("gx", x));
    await page.eval(setField("gy", y));
    await page.click("#grab");
    await wait(`(${text("#seen")}).startsWith("${t}@${x},${y}:")`);
    return (await page.eval(text("#seen"))).split(":")[1].split(",").map(Number);
  };
  const render = async () => {
    exports += 1;
    await page.click("#export");
    await wait(`(${text("#done")})=="${exports}"||!!document.querySelector('#render-error')`, 400);
    const failed = await page.eval(`document.querySelector('#render-error')?.textContent ?? ""`);
    if (failed) throw new Error("export failed: " + failed);
  };
  // A colour said shortly: a frame's grey by its number, or the colour itself if it is not one.
  const is = (c, want, by = 14) => c.every((v, i) => Math.abs(v - want[i]) <= by);
  const grey = (n) => [n * 3.493, n * 3.493, n * 3.493];
  // Both the reel and the file at (x, y), `t` seconds in: is each the colour wanted?
  const both = async (t, x, y, want) => {
    const a = await reel(x, y);
    const b = await file(t, x, y);
    return `${is(a, want, 4)}/${is(b, want)}` + (loud ? ` (reel ${a}, file ${b})` : "");
  };
  // The sound of the exported file: per channel, where it is louder than 0.1 and at what pitch.
  const sound = () =>
    page.eval(`(async()=>{const b=await new AudioContext({sampleRate:48000}).decodeAudioData(await (await fetch(document.querySelector('#get').href)).arrayBuffer());return [0,1].map(c=>{const x=b.getChannelData(Math.min(c,b.numberOfChannels-1));let a=-1,z=-1,ups=0;for(let i=1;i<x.length;i++)if(Math.abs(x[i])>0.1){if(a<0)a=i;z=i}for(let i=a+240;i<z-240;i++)if(x[i-1]<0&&x[i]>=0)ups++;return a<0?[-1,-1,0]:[a/48000,z/48000,ups/((z-a-480)/48000)]})})()`);
  const about = (v, want, by) => Math.abs(v - want) <= by;
  const frameOf = (c) => Math.round(c[1] / 3.493);

  // ---- Backwards, and held.
  await scene("reverse", 0.004);
  let a = frameOf(await reel(80, 60));
  await seek(0.504);
  let b = frameOf(await reel(80, 60));
  out.push(`reversed (the first 1.5 s, frames 0 to 44): the reel at 0 s shows frame ${a}, at 0.5 s frame ${b}`);
  // Played: the frame on show goes down as the time goes up, all the way.
  await seek(0);
  await page.eval(`window.log=[];window.iv=setInterval(()=>log.push([+(${text("#t")}),Math.round(document.querySelector('#reel').getContext('2d').getImageData(80,60,1,1).data[1]/3.493)]),40)`);
  await page.click("#play");
  await wait(`(${text("#t")})=="1.5"`, 100);
  await page.sleep(150);
  const log = (await page.eval(`clearInterval(iv),log`)).filter((x) => x[0] > 0 && x[0] < 1.5);
  const late = log.filter(([t, n]) => Math.abs(n - (44 - Math.floor(t * 30))) > 2).length;
  out.push("  played, the frame on show kept to the time, backwards: " + (log.length > 15 && late == 0) + (loud ? ` (${log.length} looks, ${late} late: ${JSON.stringify(log.filter(([t, n]) => Math.abs(n - (44 - Math.floor(t * 30))) > 2).slice(0, 8))})` : ""));
  await render();
  let got = [];
  for (const k of [1, 15, 44]) got.push(frameOf(await file(k / 30 + 0.004, 80, 60)));
  out.push("  exported, its frames 1 15 44 are the source's 43 29 0: " + got.join(" "));
  let heard = await sound();
  out.push("  and the tone that was at 1.0 s to 1.1 s is at 0.4 s to 0.5 s: " + (about(heard[0][0], 0.4, 0.02) && about(heard[0][1], 0.5, 0.02)) + (loud ? ` (${heard[0]})` : ""));

  await scene("hold", 0.504);
  a = frameOf(await reel(80, 60));
  await render();
  got = [];
  for (const k of [1, 15, 29]) got.push(frameOf(await file(k / 30 + 0.004, 80, 60)));
  out.push(`held at frame 30 for a second: the reel at 0.5 s shows frame ${a}; exported, frames 1 15 29 are ${got.join(" ")}; ${await page.eval(text("#made"))}`);

  // ---- Tracks, crop, blend.
  await scene("tracks", 0.304);
  a = frameOf(await reel(140, 60));
  await render();
  await seek(1.004);
  out.push(`a second track, a small frame 60 on the right from 0.5 s to 1.5 s with its left half cropped away: before it the reel shows frame ${a} there`);
  out.push("  at 1 s (reel/file): the first track on the left " + (await both(1.004, 40, 60, grey(30))) + ", where the crop cut " + (await both(1.004, 100, 60, grey(30))) + ", the second track over it " + (await both(1.004, 140, 60, grey(60))) + ", above it the first again " + (await both(1.004, 140, 10, grey(30))));
  await seek(1.704);
  out.push("  after it, at 1.7 s, frame 51 again: " + (await both(1.704, 140, 60, grey(51))));

  await scene("blend", 0.504);
  await render();
  out.push("frame 30 multiplied over frame 60 (210 × 105 / 255 = 86): " + (await both(0.504, 80, 60, [86, 86, 86])));
  await scene("between", 0.504);
  await render();
  out.push("a layer on track 1, between clips on tracks 0 and 2: the top clip " + (await both(0.504, 80, 60, grey(30))) + ", the layer's green round it " + (await both(0.504, 80, 25, [0, 255, 0], 40)) + ", the bottom clip beyond " + (await both(0.504, 10, 60, grey(60))));
  await scene("mirror", 0.504);
  await render();
  out.push("the right half of a picture, mirrored, is on the left: " + (await both(0.504, 40, 60, grey(60))) + ", and the right is bare: " + (await both(0.504, 120, 60, [0, 0, 0])));

  // ---- Ways in.
  await scene("wipe", 0.504);
  await render();
  const sides = async (t) => (await both(t, 40, 60, grey(60))) + " " + (await both(t, 120, 60, grey(6)));
  const before = (await both(0.504, 40, 60, grey(6))) + " " + (await both(0.504, 120, 60, grey(6)));
  await seek(0.804);
  const middle = await sides(0.804);
  await seek(1.204);
  out.push(`a wipe to the right, frame 60 over frame 6, from 0.6 s to 1 s: before it frame 6 on both sides ${before}; at its middle the new on the left and the old on the right ${middle}; after it the new on both ${(await both(1.204, 40, 60, grey(60))) + " " + (await both(1.204, 120, 60, grey(60)))}`);
  await scene("push", 0.804);
  await render();
  out.push("a push: at its middle the old has moved to the left half and the new is on the right: " + (await both(0.804, 40, 60, grey(6))) + " " + (await both(0.804, 120, 60, grey(60))));
  await scene("iris", 0.254);
  await render();
  out.push("an iris on a first clip that says `at`: half open, the middle shows " + (await both(0.254, 80, 60, grey(60))) + ", the top and the side do not " + (await both(0.254, 80, 4, [0, 0, 0])) + " " + (await both(0.254, 8, 60, [0, 0, 0])));

  // ---- Keys.
  await scene("keys", 0.504);
  await render();
  const half = await both(0.504, 80, 60, grey(30));
  await seek(1.504);
  const gone = await both(1.504, 80, 60, [0, 0, 0]);
  await seek(2.204);
  out.push(`opacity keyed to 0 at 1 s (linear) and to 1 at 2 s (hold): at 0.5 s half ${half}, at 1.5 s nothing ${gone}, at 2.2 s all ${await both(2.204, 80, 60, grey(60))}`);

  // ---- Colour.
  for (const [name, says, want] of [
    ["gain", "gain 1, 0.5, 0", [210, 105, 0]],
    ["matrix", "a matrix: red 1, green kept, blue 0", [255, 210, 0]],
    ["curve", "a curve from 1 down to 0", [45, 45, 45]],
    ["lut", "a table of 2: red kept, green 0, blue turned over", [210, 0, 45]],
  ]) {
    await scene(name, 0.504);
    await render();
    out.push(`grade, frame 60 (210) through ${says}, is ${want}: ` + (await both(0.504, 80, 60, want)));
  }
  await scene("adjust", 0.504);
  await render();
  out.push("a layer with only a grade and a crop changes what is under it: the left as it was " + (await both(0.504, 40, 60, grey(60))) + ", the right turned over " + (await both(0.504, 120, 60, [45, 45, 45])));

  await scene("sheet", 0.504);
  await render();
  out.push("a layer that is only a background, at half size: red in the middle " + (await both(0.504, 80, 60, [255, 0, 0], 40)) + ", the clip round it " + (await both(0.504, 10, 10, grey(60))));
  await scene("words", 0.504);
  // How much of the reel is the letters' green and their outline's red.
  const inked = await page.eval(`(()=>{const d=document.querySelector('#reel').getContext('2d').getImageData(0,0,160,120).data;let g=0,r=0;for(let i=0;i<d.length;i+=4){if(d[i+1]>200&&d[i]<80)g++;if(d[i]>200&&d[i+1]<80)r++}return [g,r]})()`);
  out.push("words with an outline: green letters " + (inked[0] > 150) + ", red round them " + (inked[1] > 150) + (loud ? ` (${inked})` : ""));

  // ---- The film's own shape.
  await scene("shape", 0.504);
  await render();
  out.push("frame={width: 320, height: 120}: the reel is " + (await page.eval(`document.querySelector('#reel').width+"x"+document.querySelector('#reel').height`)) + ", the clip in its middle " + (await both(0.504, 160, 60, grey(60))) + ", bare at the side " + (await both(0.504, 10, 60, [0, 0, 0])) + "; the file: " + (await page.eval(text("#made"))));

  // ---- Sound: speed, pan, pitch, a bus, a keyed volume; and how loud.
  await scene("pan", 0);
  // While the reel plays, the loudest it says each side was.
  await page.eval(`window.top4=[0,0,0,0];window.iv=setInterval(()=>(${text("#heard")}).split(" ").slice(0,4).forEach((v,i)=>top4[i]=Math.max(top4[i],+v)),15)`);
  await page.click("#play");
  await wait(`(${text("#state")})=="playing"`, 40);
  await wait(`(${text("#state")})=="stopped"`, 100);
  const top = await page.eval(`clearInterval(iv),top4`);
  out.push("a tone at twice the speed, all to the left; while the reel plays, levels says the left is loud and the right silent: " + (top[0] > 0.1 && top[1] == 0) + ", and silent again once stopped: " + ((await page.eval(text("#heard"))) == "0.000 0.000 0.000 0.000") + (loud ? ` (${top})` : ""));
  await render();
  heard = await sound();
  out.push("  exported: on the left it runs from 0.2 s to 0.45 s at 660 Hz: " + (about(heard[0][0], 0.2, 0.03) && about(heard[0][1], 0.45, 0.03) && about(heard[0][2], 660, 30)) + ", on the right there is nothing: " + (heard[1][0] < 0) + (loud ? ` (${heard})` : ""));
  let mixed = (await page.eval(text("#mixed"))).split(" ").map(Number);
  out.push("  vid.levels for that second: left loud, right silent: " + (mixed[0] > 0.1 && mixed[1] == 0 && mixed.length == 2) + (loud ? ` (${mixed})` : ""));
  await scene("bus", 0);
  await render();
  heard = await sound();
  // (Its volume comes up over a quarter of a second, so it passes 0.1 a little after it starts.)
  out.push("an octave up, to the right, on bus 1, its volume keyed up from nothing: on the right it ends at 0.7 s at 1320 Hz: " + (about(heard[1][1], 0.7, 0.03) && about(heard[1][2], 1320, 60) && heard[1][0] > 0.2) + ", on the left there is nothing: " + (heard[0][0] < 0) + (loud ? ` (${heard})` : ""));
  mixed = (await page.eval(text("#mixed"))).split(" ").map(Number);
  out.push("  vid.levels: the right of the whole and the right of bus 1 are the same and loud: " + (mixed.length == 4 && mixed[0] == 0 && mixed[2] == 0 && mixed[1] > 0.1 && mixed[1] == mixed[3]) + (loud ? ` (${mixed})` : ""));
  return out;
};
