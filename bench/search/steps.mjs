// The search bench's steps (bench/search/app.mote), for tests/real.mjs. Prints RESULT {json}.
//   node tests/real.mjs bench/search/out/index.html bench/search/steps.mjs
export default async (page) => {
  const q = (js) => page.eval(js);
  const wait = async (phase, seconds) => {
    for (let i = 0; i < seconds * 10; i++) {
      if ((await q(`document.getElementById("phase").textContent`)) == phase) return JSON.parse(await q(`document.getElementById("out").textContent`));
      const failed = await q(`document.getElementById("failed").textContent`);
      if (failed) throw new Error(failed);
      await page.sleep(100);
    }
    throw new Error("waited too long for " + phase);
  };
  const press = async (id, phase, seconds = 60) => {
    await page.click("#" + id);
    return wait(phase, seconds);
  };
  // The workers: each is attached to, so that it can be slowed down as the page is, and asked
  // what its memory holds. (Messages to a worker go through the page's line: Target.sendMessageToTarget.)
  await page.send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: false, flatten: false });
  let n = 1e6;
  const worker = async (sessionId, method, params = {}) => {
    const id = ++n;
    await page.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id, method, params }) });
    for (let i = 0; i < 100; i++) {
      const e = page.events.find((e) => e.method == "Target.receivedMessageFromTarget" && e.params.sessionId == sessionId && JSON.parse(e.params.message).id == id);
      if (e) return JSON.parse(e.params.message);
      await page.sleep(20);
    }
    return { error: "no answer" };
  };
  const workers = () => page.events.filter((e) => e.method == "Target.attachedToTarget" && e.params.targetInfo.type == "worker").map((e) => e.params.sessionId);
  const throttle = async (rate) => {
    await page.send("Emulation.setCPUThrottlingRate", { rate });
    const told = [];
    for (const w of workers()) told.push((await worker(w, "Emulation.setCPUThrottlingRate", { rate })).error?.message ?? "ok");
    return told;
  };
  const result = {};
  result.built = await press("build", "built", 900);
  // The search worker's memory: the modules of its searchers (`SE.held`), by evaluating there.
  const memory = [];
  for (const w of workers()) {
    const r = await worker(w, "Runtime.evaluate", { expression: `typeof SE != "undefined" && SE.held ? [...SE.held.values()].map(h => h.wasm.memory.buffer.byteLength) : []`, returnByValue: true });
    memory.push(...(r.result?.result?.value ?? []));
  }
  result.searcherMemory = memory;
  await page.send("HeapProfiler.collectGarbage");
  result.pageHeap = (await page.send("Runtime.getHeapUsage")).result;
  result.spin1 = await press("spin", "spun");
  result.throttled = await throttle(4);
  result.spin4 = await press("spin", "spun");
  result.queries4 = await press("queries", "asked", 300);
  result.add4 = await press("add", "added", 300);
  await throttle(1);
  result.queries1 = await press("queries", "asked", 300);
  console.log("RESULT " + JSON.stringify(result));
  return [];
};
