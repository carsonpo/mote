// One page measured: its first paint and what it holds, then flings, at full speed and with the
// processor slowed four times. Prints one line: RESULT {json}.
//   node tests/real.mjs bench/virtual/out/<page>/index.html bench/virtual/steps.mjs
export default async (page) => {
  const q = (js) => page.eval(js);
  const metrics = async () => Object.fromEntries((await page.send("Performance.getMetrics")).result.metrics.map((m) => [m.name, m.value]));
  await page.send("Performance.enable");
  await page.size(1000, 900);
  // (The page was opened before this ran: what it took is read from its own timings.)
  await page.sleep(1500);
  const load = await q(`(()=>{const p=performance.getEntriesByType("paint").find(e=>e.name=="first-contentful-paint");const n=performance.getEntriesByType("navigation")[0];return {fcp:Math.round(p?.startTime??-1),loaded:Math.round(n?.loadEventEnd??-1),nodes:document.getElementsByTagName("*").length}})()`);
  await page.send("HeapProfiler.collectGarbage");
  const m0 = await metrics();
  const result = { fcp: load.fcp, loaded: load.loaded, elements: load.nodes, heapMB: +(m0.JSHeapUsedSize / 1048576).toFixed(1), domNodes: m0.Nodes };
  const fling = async (cpu, label) => {
    await page.send("Emulation.setCPUThrottlingRate", { rate: cpu });
    await q(`document.getElementById("list").scrollTop = 0`);
    await page.sleep(300);
    await q(`(()=>{self.__f=[];let last=performance.now();const tick=t=>{self.__f.push(t-last);last=t;if(self.__on)requestAnimationFrame(tick)};self.__on=1;requestAnimationFrame(tick)})()`);
    const a = await metrics();
    const t0 = Date.now();
    // Six flings down and two back up, each 30,000px at 12,000px a second by a finger (the browser
    // carries each on after the finger lifts, as a phone does).
    for (const dy of [-30000, -30000, -30000, -30000, -30000, -30000, 30000, 30000]) {
      const g = await page.send("Input.synthesizeScrollGesture", { x: 500, y: 450, yDistance: dy, speed: 12000, gestureSourceType: "touch", preventFling: false });
      if (g.error) result.error = g.error.message;
    }
    await page.sleep(800);
    const b = await metrics();
    const ms = Date.now() - t0;
    const f = await q(`(()=>{self.__on=0;return self.__f.slice(1)})()`);
    const sorted = [...f].sort((x, y) => x - y);
    const frames = f.length;
    const vsync = 1000 / 60;
    const dropped = f.reduce((n, d) => n + Math.max(0, Math.round(d / vsync) - 1), 0);
    const work = (k) => (b[k] - a[k]) * 1000;
    const main = work("ScriptDuration") + work("LayoutDuration") + work("RecalcStyleDuration");
    result[label] = {
      frames,
      dropped,
      p50ms: +sorted[frames >> 1].toFixed(1),
      p95ms: +sorted[Math.floor(frames * 0.95)].toFixed(1),
      maxms: +sorted[frames - 1].toFixed(1),
      mainPerFrameMs: +(main / Math.max(1, frames)).toFixed(2),
      scrolledTo: await q(`document.getElementById("list").scrollTop`),
      wallMs: ms,
    };
    await page.send("Emulation.setCPUThrottlingRate", { rate: 1 });
  };
  await fling(1, "full");
  await fling(4, "slow4x");
  return ["RESULT " + JSON.stringify(result)];
};
