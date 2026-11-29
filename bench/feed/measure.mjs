// Measures one load of a page and one scroll down it, and prints the numbers
// as a line of JSON. Run through tests/real.mjs from start.html, so that the
// page under test is the first thing this browser profile ever loads:
//
//   URL=https://… [CPU=4] node tests/real.mjs bench/feed/start.html bench/feed/measure.mjs
//
// The network is shaped the same for every page (NET, default "10000,40":
// 10 Mbit/s down, 40 ms latency), so that a page served from this machine
// is not loaded faster than one across the internet would be.
const url = process.env.URL;
const cpu = +(process.env.CPU || 1);
const [kbps, latency] = (process.env.NET || "10000,40").split(",").map(Number);

const observers = `(()=>{
  const m = self.__m = {fcp: 0, lcp: 0, cls: 0, long: []};
  new PerformanceObserver(l => { for (const e of l.getEntries()) if (e.name == "first-contentful-paint") m.fcp = e.startTime; }).observe({type: "paint", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) m.lcp = e.startTime; }).observe({type: "largest-contentful-paint", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) if (!e.hadRecentInput) m.cls += e.value; }).observe({type: "layout-shift", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) m.long.push([e.startTime, e.duration]); }).observe({type: "longtask", buffered: true});
})()`;

export default async (page) => {
  await page.size(1280, 900);
  await page.send("Network.enable");
  await page.send("Performance.enable");
  await page.send("Network.setCacheDisabled", { cacheDisabled: true });
  await page.send("Network.emulateNetworkConditions", { offline: false, latency, downloadThroughput: (kbps * 1000) / 8, uploadThroughput: (kbps * 1000) / 8 });
  if (cpu > 1) await page.send("Emulation.setCPUThrottlingRate", { rate: cpu });
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: observers });
  const from = page.events.length;
  await page.send("Page.navigate", { url });

  // Loaded when the load event has fired and nothing has arrived for two seconds (or 25 s have passed).
  let quiet = 0, seen = from, loaded = false;
  for (let i = 0; i < 250 && !(loaded && quiet >= 20); i++) {
    await page.sleep(100);
    const now = page.events.length;
    loaded ||= page.events.slice(from).some((e) => e.method == "Page.loadEventFired");
    const busy = page.events.slice(seen).some((e) => e.method.startsWith("Network."));
    quiet = busy ? 0 : quiet + 1;
    seen = now;
  }

  // What came over the wire, by kind.
  const kinds = new Map(), bytes = {};
  let requests = 0;
  for (const e of page.events.slice(from)) {
    if (e.method == "Network.responseReceived") kinds.set(e.params.requestId, e.params.type);
    if (e.method == "Network.loadingFinished") {
      requests++;
      const k = kinds.get(e.params.requestId) || "Other";
      bytes[k] = (bytes[k] || 0) + e.params.encodedDataLength;
    }
  }
  const total = Object.values(bytes).reduce((a, b) => a + b, 0);
  const m = await page.eval(`(()=>{const m=self.__m;return {fcp:m.fcp,lcp:m.lcp,cls:m.cls,tbt:m.long.filter(l=>l[0]>=m.fcp).reduce((s,l)=>s+Math.max(0,l[1]-50),0),nodes:document.querySelectorAll('*').length,height:document.documentElement.scrollHeight}})()`);
  const perf = Object.fromEntries((await page.send("Performance.getMetrics")).result.metrics.map((x) => [x.name, x.value]));

  // A scroll from top to bottom over six seconds, a step every frame.
  const scroll = await page.eval(`new Promise(done=>{
    const end=document.documentElement.scrollHeight-innerHeight,t0=performance.now(),gaps=[];let last=t0;
    const step=now=>{gaps.push(now-last);last=now;const p=Math.min(1,(now-t0)/6000);scrollTo(0,end*p);p<1?requestAnimationFrame(step):done({frames:gaps.length-1,gaps:gaps.slice(1)})};
    requestAnimationFrame(step)})`);
  const gaps = scroll.gaps.sort((a, b) => a - b);
  const pct = (p) => gaps[Math.min(gaps.length - 1, Math.floor(gaps.length * p))];
  const out = {
    url, cpu,
    requests, kb: Math.round(total / 1024), js_kb: Math.round((bytes.Script || 0) / 1024), img_kb: Math.round((bytes.Image || 0) / 1024),
    doc_kb: Math.round((bytes.Document || 0) / 1024), css_kb: Math.round((bytes.Stylesheet || 0) / 1024), font_kb: Math.round((bytes.Font || 0) / 1024),
    fcp: Math.round(m.fcp), lcp: Math.round(m.lcp), tbt: Math.round(m.tbt), cls: +m.cls.toFixed(3),
    nodes: m.nodes, height: m.height, heap_mb: +(perf.JSHeapUsedSize / 1048576).toFixed(1), script_ms: Math.round(perf.ScriptDuration * 1000), layout_ms: Math.round((perf.LayoutDuration + perf.RecalcStyleDuration) * 1000),
    fps: +(scroll.frames / 6).toFixed(1), slow_frames: gaps.filter((g) => g > 25).length, frame_p95: +pct(0.95).toFixed(1), frame_worst: +gaps[gaps.length - 1].toFixed(1),
  };
  if (process.env.SHOT) await page.shot(process.env.SHOT);
  return ["RESULT " + JSON.stringify(out)];
};
