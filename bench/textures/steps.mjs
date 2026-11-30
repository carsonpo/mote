// What a frame costs with the panels in colours and in pictures (bench/textures/app.mote).
// A frame is one drawing of the whole scene (a turn of the wheel makes one), and then one pixel
// read back, so that the GPU's work is in the time. Each way is timed three times, 120 frames
// each, after 30 to warm up; and counted for two seconds at the screen's own pace.
export default async (page) => {
  await page.size(1400, 900);
  await page.sleep(1500);
  const ev = (js) => page.eval(js);
  await ev(`window.__c = document.getElementById("c"); window.__g = __c.getContext("webgl2");
    window.__frame = (i) => { __c.dispatchEvent(new WheelEvent("wheel", {deltaY: i % 2 ? 4 : -4, cancelable: true})); };
    window.__time = (n) => { const b = new Uint8Array(4), t = performance.now(); for (let i = 0; i < n; i++) { __frame(i); __g.readPixels(640, 360, 1, 1, __g.RGBA, __g.UNSIGNED_BYTE, b); } return (performance.now() - t) / n; };
    window.__paced = (ms) => new Promise((ok) => { let n = 0; const t = performance.now(); const go = () => { __frame(n); n += 1; if (performance.now() - t < ms) requestAnimationFrame(go); else ok(n * 1000 / (performance.now() - t)); }; requestAnimationFrame(go); }); 1`);
  const info = await ev(`(()=>{const e=__g.getExtension("WEBGL_debug_renderer_info");return e?__g.getParameter(e.UNMASKED_RENDERER_WEBGL):"unknown"})()`);
  const result = { gpu: info, things: await ev(`__c.bx.n`) };
  for (const way of ["colours", "pictures", "colours", "pictures"]) {
    await ev(`document.getElementById("${way}").click()`);
    for (let i = 0; i < 100; i++) {
      await page.sleep(100);
      const said = await ev(`document.getElementById("said").textContent`);
      if (way == "colours" || (said.includes('"ready":true') && said.includes('"of":20'))) break;
    }
    await page.sleep(300);
    await ev(`__time(30)`);
    const runs = [];
    for (let r = 0; r < 3; r++) runs.push(await ev(`__time(120)`));
    runs.sort((a, b) => a - b);
    const paced = await ev(`__paced(2000)`);
    (result[way] ||= []).push({ ms: Math.round(runs[1] * 100) / 100, fps: Math.round(paced * 10) / 10 });
  }
  return ["RESULT " + JSON.stringify(result)];
};
