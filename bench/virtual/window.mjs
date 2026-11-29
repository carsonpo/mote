// One page of bench/virtual/window.sh measured: what the open line carried before the first rows
// showed (its bytes, and the rows in it), when they showed, and the page's JS heap after. Prints
// one line: RESULT {json}.
export default async (page) => {
  await page.send("Network.enable");
  // (SLOW=1: a line of 1.6 Mbit/s down, 750 kbit/s up, 150 ms there and back.)
  if (process.env.SLOW) await page.send("Network.emulateNetworkConditions", { offline: false, latency: 150, downloadThroughput: 200000, uploadThroughput: 93750 });
  // (When the first row is drawn, in the page's own clock from its start.)
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(() => { const look = () => { if (document.querySelector("[data-n]")) self.__first = performance.now(); else requestAnimationFrame(look) }; requestAnimationFrame(look) })()` });
  await page.size(1000, 900);
  await page.reload();
  for (let i = 0; i < (process.env.SLOW ? 2400 : 600) && !(await page.eval("self.__first")); i++) await page.sleep(50);
  await page.sleep(1500);
  const frames = page.events.filter((e) => e.method == "Network.webSocketFrameReceived").map((e) => e.params.response.payloadData);
  let rows = 0;
  let bytes = 0;
  for (const f of frames) {
    bytes += f.length;
    const m = JSON.parse(f);
    if (m.t != "val") continue;
    if (Array.isArray(m.v)) rows += m.v.length;
    else if (m.v?.["~"]) rows += m.v["~"].slice(1).filter((s) => s[0] == 1).reduce((n, s) => n + s[2].length, 0);
  }
  await page.send("Performance.enable");
  await page.send("HeapProfiler.collectGarbage");
  const heap = (await page.send("Performance.getMetrics")).result.metrics.find((m) => m.name == "JSHeapUsedSize").value;
  return [`RESULT ${JSON.stringify({ first: Math.round(await page.eval("self.__first")), rows, bytes, heapMB: +(heap / 1048576).toFixed(1), count: await page.eval("document.querySelectorAll('[data-n]').length") })}`];
};
