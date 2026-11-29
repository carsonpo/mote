// Large data (tests/charts_big/app.mote): a line of a million points and a scatter of 200,000
// zoomed and panned, 50,000 bars, a grid of 1000 × 1000, a line fed 60 times a second, and 200
// small charts in a long list of which only those in view are drawn. Each case is driven as a
// person would (the wheel, a drag) while every frame is timed.
//
// As a test it says whether each case keeps to its budget; with BENCH=1 it gives the numbers
// instead (bench/charts/run.sh).
const pct = (xs, p) => { const s = [...xs].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.floor(p * s.length))] : NaN; };
const r1 = (v) => Math.round(v * 10) / 10;
export default async (page) => {
  const bench = !!process.env.BENCH;
  const out = [];
  const nums = {};
  const ok = (what, pass, got) => out.push((pass ? "ok " : "WRONG ") + what + (pass || got === undefined ? "" : ` (got ${JSON.stringify(got)})`));
  await page.size(940, 900);
  const mouse = (type, x, y, more = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", ...more });
  const box = (sel) => page.eval(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height}})()`);
  const drawn = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)}).chartMarks()`);
  const times = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)}).chartTimes()`);
  const until = async (js, ms = 20000) => { for (let t = 0; t < ms; t += 50) { if (await page.eval(js)) return true; await page.sleep(50); } return false; };
  // Every frame's time while something is done, and what the chart itself spent.
  const frames = async (sel, work) => {
    // (A dot that moves every frame, so that the browser makes every frame: a headless one makes
    // none while nothing changes, and a gap would be counted that no one would see.)
    await page.eval(`window.__f = []; window.__on = true; window.__dot ||= document.body.appendChild(Object.assign(document.createElement("div"), {style: "position:fixed;left:0;top:0;width:2px;height:2px;background:#888"})); (function f() { if (!window.__on) return; window.__f.push(performance.now()); window.__dot.style.transform = "translateX(" + (window.__f.length % 50) + "px)"; requestAnimationFrame(f) })()`);
    const before = (await times(sel)).paint.length;
    await work();
    await page.sleep(300);
    const f = await page.eval(`(window.__on = false, window.__f)`);
    const gaps = f.slice(1).map((t, i) => t - f[i]);
    const t = await times(sel);
    const paints = t.paint.slice(Math.max(0, t.paint.length - (t.paint.length - before)));
    return { frames: gaps.length, gap50: r1(pct(gaps, 0.5)), gap95: r1(pct(gaps, 0.95)), gapMax: r1(Math.max(...gaps)), long: gaps.filter((g) => g > 34).length, paint50: r1(pct(paints, 0.5)), paint95: r1(pct(paints, 0.95)), scene50: r1(pct(t.scene.slice(-40), 0.5)), scene95: r1(pct(t.scene.slice(-40), 0.95)), trip50: r1(pct(t.trip.slice(-40), 0.5)), trip95: r1(pct(t.trip.slice(-40), 0.95)) };
  };
  const zoomPan = async (sel) => {
    const b = await box(`${sel} [data-chart-plot]`);
    const cx = b.x + b.w * 0.6, cy = b.y + b.h / 2;
    for (let i = 0; i < 12; i++) { await mouse("mouseWheel", cx, cy, { deltaX: 0, deltaY: -40, modifiers: 2 }); await page.sleep(16); }
    await mouse("mousePressed", cx, cy, { clickCount: 1 });
    for (let i = 1; i <= 60; i++) { await mouse("mouseMoved", cx - i * 5, cy); await page.sleep(16); }
    await mouse("mouseReleased", cx - 300, cy, { clickCount: 1 });
    for (let i = 0; i < 12; i++) { await mouse("mouseWheel", cx, cy, { deltaX: 0, deltaY: 60, modifiers: 2 }); await page.sleep(16); }
  };
  const scrollTo = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)}).scrollIntoView({block: "center"})`);

  // (What this browser's frames are with nothing to do, for comparison.)
  if (bench) {
    await page.eval(`document.querySelector("#b-line").scrollIntoView({block: "center"})`);
    await until(`!!document.querySelector("#b-line").chartMarks()`);
    nums.idle = await frames("#b-line", () => page.sleep(2000));
  }
  // ---- a line of a million points ----
  ok("a million points: drawn", await until(`!!document.querySelector("#b-line").chartMarks()`));
  let t = await times("#b-line");
  nums.lineFirst = r1(t.first);
  let d = await drawn("#b-line");
  const path = d.marks.find((m) => m.op == "path");
  ok("a million points: no more than four points a pixel column are drawn", path.n <= d.plot[2] * 4 + 8, [path.n, d.plot[2]]);
  await scrollTo("#b-line");
  let f = await frames("#b-line", () => zoomPan("#b-line"));
  nums.line = f;
  ok("a million points: zoomed and panned, the chart paints in under a frame (p95 " + (bench ? f.paint95 : "<") + " 8 ms)", f.paint95 < 8, f);
  ok("a million points: a new picture comes back within two frames (p95 under 33 ms)", f.trip95 < 33, f);
  ok("a million points: hardly a frame is late (no more than one in thirty past 34 ms, none past 150 ms)", f.long <= f.frames / 30 && f.gapMax < 150, f);
  nums.mem = await page.eval(`(async()=>({main: performance.memory?.usedJSHeapSize, wasm: await document.querySelector("#b-line").chartMemory()}))()`);

  // ---- a scatter of 200,000 ----
  await scrollTo("#b-dots");
  ok("200,000 points: drawn", await until(`!!document.querySelector("#b-dots").chartMarks()`));
  nums.dotsFirst = r1((await times("#b-dots")).first);
  d = await drawn("#b-dots");
  ok("200,000 points: as a density while they are too many to tell apart", d.marks.some((m) => m.op == "raster"), d.marks.map((m) => m.op));
  f = await frames("#b-dots", () => zoomPan("#b-dots"));
  nums.dots = f;
  ok("200,000 points: zoomed and panned, painted in under a frame, hardly a frame late", f.paint95 < 8 && f.long <= f.frames / 30 && f.gapMax < 150, f);
  const b = await box("#b-dots [data-chart-plot]");
  for (let i = 0; i < 30; i++) { await mouse("mouseWheel", b.x + b.w / 2, b.y + b.h / 2, { deltaX: 0, deltaY: -80, modifiers: 2 }); await page.sleep(16); }
  await page.sleep(500);
  d = await drawn("#b-dots");
  ok("200,000 points: zoomed far in, each point drawn as itself", d.marks.some((m) => m.op == "marks") && !d.marks.some((m) => m.op == "raster"), d.marks.map((m) => m.op + m.n));

  // ---- 50,000 bars ----
  await scrollTo("#b-bars");
  ok("50,000 bars: drawn", await until(`!!document.querySelector("#b-bars").chartMarks()`));
  nums.barsFirst = r1((await times("#b-bars")).first);
  d = await drawn("#b-bars");
  let bars = d.marks.find((m) => m.op == "rects");
  ok("50,000 bars: at most a bar a pixel column (the tallest of those under it)", bars.n <= d.plot[2] + 2, [bars.n, d.plot[2]]);
  f = await frames("#b-bars", async () => {
    const bb = await box("#b-bars [data-chart-plot]");
    for (let i = 0; i < 40; i++) { await mouse("mouseWheel", bb.x + bb.w / 2, bb.y + bb.h / 2, { deltaX: 0, deltaY: -100, modifiers: 2 }); await page.sleep(16); }
  });
  nums.bars = f;
  d = await drawn("#b-bars");
  bars = d.marks.find((m) => m.op == "rects");
  ok("50,000 bars: zoomed in, only the bars in view are laid out, each its own", bars.n < 2000 && d.ticks.x.length > 0, [bars.n, d.ticks.x.slice(0, 3)]);
  ok("50,000 bars: zoomed, painted in under a frame, hardly a frame late", f.paint95 < 8 && f.long <= f.frames / 30 && f.gapMax < 150, f);

  // ---- a grid of 1000 × 1000 ----
  await scrollTo("#b-heat");
  ok("1000 × 1000: drawn", await until(`!!document.querySelector("#b-heat").chartMarks()`, 30000));
  nums.heatFirst = r1((await times("#b-heat")).first);
  d = await drawn("#b-heat");
  const raster = d.marks.find((m) => m.op == "raster");
  ok("1000 × 1000: drawn from a coarser grid, about a cell a pixel", !!raster && raster.n <= 1000 * 1000 / 2, raster?.n);
  f = await frames("#b-heat", async () => {
    const hb = await box("#b-heat [data-chart-plot]");
    for (let i = 0; i < 30; i++) { await mouse("mouseWheel", hb.x + hb.w / 3, hb.y + hb.h / 2, { deltaX: 0, deltaY: -100, modifiers: 2 }); await page.sleep(16); }
  });
  nums.heat = f;
  d = await drawn("#b-heat");
  ok("1000 × 1000: zoomed, the cells in view are drawn one by one", d.marks.some((m) => (m.op == "rects" || m.op == "raster") && m.n < 100000), d.marks.map((m) => m.op + m.n));
  ok("1000 × 1000: zoomed, painted in under a frame, hardly a frame late", f.paint95 < 8 && f.long <= f.frames / 30 && f.gapMax < 150, f);

  // ---- fed 60 times a second ----
  await scrollTo("#b-feed");
  await page.click("#b-tick");
  f = await frames("#b-feed", () => page.sleep(3000));
  await page.click("#b-tick");
  nums.feed = { ...f, fed: +(await page.eval(`document.querySelector("#b-fed").textContent`)).split(" ")[0] };
  d = await drawn("#b-feed");
  ok("a line fed 60 times a second: it follows (each new row sent alone, the oldest let go)", nums.feed.fed > 120 && d.marks.find((m) => m.op == "path")?.n > 100, nums.feed);
  ok("a line fed 60 times a second: painted in under a frame, no frame dropped twice over", f.paint95 < 8 && f.long <= f.frames / 30 && f.gapMax < 150, f);

  // ---- 200 small charts in a long list ----
  await scrollTo("#b-table");
  await page.sleep(800);
  const live = () => page.eval(`document.querySelectorAll("#b-table [data-chart]").length`);
  const held = () => page.eval(`document.querySelector("#b-table [data-chart]").chartHeld().then(h => h[0])`);
  const atTop = { drawn: await live(), held: await held() };
  await page.eval(`document.querySelector("#b-table").scrollTop = 1e6`);
  await page.sleep(800);
  const atEnd = { drawn: await live(), held: await held(), last: await page.eval(`[...document.querySelectorAll("#b-table [data-row]")].at(-1)?.dataset.row`) };
  nums.table = { atTop, atEnd };
  ok("200 small charts: only those in view are made (about a tenth of them)", atTop.drawn > 5 && atTop.drawn < 30, atTop);
  ok("200 small charts: scrolled to the end, the last rows' charts are drawn and the ones scrolled away let go of their data", atEnd.last == "199" && atEnd.drawn < 30 && atEnd.held < 40, atEnd);

  if (bench) return [JSON.stringify(nums, null, 1)];
  return out;
};
