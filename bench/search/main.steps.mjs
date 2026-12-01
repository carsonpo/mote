// The battery and its driver on the page's main thread, which Chrome slows down four times
// (it does not slow workers: see the README). Prints RESULT {json}.
//   node tests/real.mjs bench/search/out/main.html bench/search/main.steps.mjs
export default async (page) => {
  const q = (js) => page.eval(js);
  const result = {};
  // 40 segments of 12,500 at full speed (making them is not what is measured).
  result.build = await q(`(async () => {
    const t = performance.now(); self.segs = []; let bytes = 0;
    for (let i = 0; i < 40; i++) { const b = await SE(0, segmentDocs(i, 12500)); segs.push(b); bytes += b.length; }
    const built = performance.now() - t;
    const t2 = performance.now(); self.s = await SE(3, segs); const opened = performance.now() - t2;
    self.segs = null;
    return {documents: await SE(8, s), bytes, buildMs: Math.round(built), openMs: Math.round(opened)};
  })()`);
  await page.send("HeapProfiler.collectGarbage");
  result.memory = await q(`({searcher: [...SE.held.values()].map(h => h.wasm.memory.buffer.byteLength)[0], heap: performance.memory?.usedJSHeapSize})`);
  const queries = (rate) => q(`(async () => {
    const words = vocabulary();
    const asked = [
      ["common + rare", words[2] + " " + words[20000], false],
      ["rare + rare", words[5000] + " " + words[9000], false],
      ["common + common", words[1] + " " + words[4], false],
      ["a phrase", '"' + words[3] + " " + words[120] + '"', false],
      ["a prefix", words[3000].slice(0, 4) + "*", false],
      ["common + a prefix, as typed", words[2] + " " + words[700].slice(0, 3), true],
    ];
    const out = [];
    for (const [kind, query, prefix] of asked) {
      const times = []; let hits = 0;
      for (let i = 0; i < 31; i++) { const t = performance.now(); hits = (await SE(1, s, query, {limit: 20, prefix})).length; times.push(performance.now() - t); }
      times.shift(); times.sort((a, b) => a - b);
      out.push({kind, q: query, hits, median: +times[15].toFixed(1), p95: +times[Math.floor(times.length * 0.95)].toFixed(1)});
    }
    return out;
  })()`);
  const spin = () => q(`(() => { const t = performance.now(); let x = 0; for (let i = 0; i < 2e7; i++) x = (x + Math.imul(i, i)) >>> 0; return Math.round(performance.now() - t); })()`);
  result.spin1 = await spin();
  result.queries1 = await queries();
  await page.send("Emulation.setCPUThrottlingRate", { rate: 4 });
  result.spin4 = await spin();
  result.queries4 = await queries();
  // Five segments of 500 added: each made (search.index) and added (search.add), apart from
  // generating its documents.
  result.add4 = await q(`(async () => {
    const made = [], added = [];
    for (let i = 0; i < 5; i++) {
      const docs = segmentDocs(100 + i, 500);
      let t = performance.now(); const b = await SE(0, docs); made.push(Math.round(performance.now() - t));
      t = performance.now(); await SE(4, s, b); added.push(Math.round(performance.now() - t));
    }
    return {made, added, documents: await SE(8, s)};
  })()`);
  result.queries4after = await queries();
  await page.send("Emulation.setCPUThrottlingRate", { rate: 1 });
  console.log("RESULT " + JSON.stringify(result));
  return [];
};
