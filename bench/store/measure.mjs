// One measurement of one store, in a fresh Chrome (tests/real.mjs starts one with a profile of its own), printed as
// one line: RESULT {json}. run.sh calls it for each store, each kind of measurement and each run:
//
//   SITE=exact|mote BASE=http://127.0.0.1:18790 MODE=load|interact|scroll|memory [CPU=4] [NET=slow] [ICONS=off] [PAGE=/shop] \
//   CATALOG=<catalog.json> node tests/real.mjs about:blank bench/store/measure.mjs
//
// load      a cold load of PAGE (the cache emptied): first and largest contentful paint, when it answers input,
//           what came over the wire by kind (each body as sent and as read), and how many requests
// interact  six interactions, each timed from the input to the frame that shows its result
// scroll    the whole catalogue scrolled from top to bottom in six seconds: the gaps between frames
// memory    the JS heap and the DOM after loading the catalogue, and after visiting 20 products from it
//
// The window is 1280 × 900 at one device pixel per CSS pixel. NET=slow is Chrome's "Slow 4G" profile, as
// Lighthouse has it: 150 ms there and back, 1.6 Mbit/s down, 750 kbit/s up. CPU=4 slows the processor four times.
import { readFileSync } from "node:fs";

const site = process.env.SITE;
const base = process.env.BASE;
const mode = process.env.MODE;
const cpu = +(process.env.CPU || 1);
const slow = process.env.NET === "slow";
const catalog = JSON.parse(readFileSync(process.env.CATALOG, "utf8"));

// Where each store keeps what an interaction looks at. (Exact writes a `testId` as data-testid; Mote's
// store says ids of its own.)
const sel = {
  exact: {
    card: (slug) => `[data-testid="card-${slug}"]`,
    cards: `[data-testid="shop-grid"] [data-testid^="card-"]`,
    count: `[data-testid="shop-count"]`,
    gender: `select[data-testid="gender"]`,
    search: `input[data-testid="search"]`,
    results: `[data-testid="result-count"]`,
    name: `[data-testid="product-name"]`,
    color: (i) => `[data-testid="color-${i}"]`,
    size: (s) => `[data-testid="size-${s}"]`,
    add: `[data-testid="add-to-bag"]`,
    bagCount: `[data-testid="bag-count"]`,
    more: `[data-testid="qty-more-0"]`,
    lineTotal: `[data-testid="line-total-0"]`,
  },
  mote: {
    card: (slug) => `a.card[href="/p/${slug}"]`,
    cards: `#shop-grid a.card`,
    count: `#shop-count`,
    gender: `#gender select`,
    search: `#search`,
    results: `#result-count`,
    name: `#product-name`,
    color: (i) => `#color-${i}`,
    size: (s) => `#size-${s}`,
    add: `#add-to-bag`,
    bagCount: `#bag-count`,
    more: `#line-0 button[aria-label^="One more"]`,
    lineTotal: `#line-total-0`,
  },
}[site];

// Paints, layout shifts and long tasks, from the first moment of each document.
const observers = `(()=>{
  const m = self.__m = {fcp: 0, lcp: 0, cls: 0, long: []};
  new PerformanceObserver(l => { for (const e of l.getEntries()) if (e.name == "first-contentful-paint") m.fcp = e.startTime; }).observe({type: "paint", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) m.lcp = e.startTime; }).observe({type: "largest-contentful-paint", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) if (!e.hadRecentInput) m.cls += e.value; }).observe({type: "layout-shift", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) m.long.push([e.startTime, e.duration]); }).observe({type: "longtask", buffered: true});
  // An input to be timed: the moment the first trusted press or key after arming was made.
  self.__t0 = 0; self.__armed = false;
  for (const type of ["pointerdown", "mousedown", "keydown"]) addEventListener(type, e => { if (self.__armed && e.isTrusted && !self.__t0) self.__t0 = e.timeStamp; }, true);
})()`;

export default async (page) => {
  const q = (js) => page.eval(js);
  const sleep = page.sleep;
  await page.size(1280, 900);
  await page.send("Network.enable");
  // A service worker's own requests are not slowed by the protocol's network profile, and one that a store
  // registers on its first load would carry the rest of that load's requests: every request goes to the
  // network as the page makes it (neither store's worker is wanted on a first visit anyway).
  await page.send("Network.setBypassServiceWorker", { bypass: true });
  await page.send("Performance.enable");
  if (slow) await page.send("Network.emulateNetworkConditions", { offline: false, latency: 150, downloadThroughput: 1600000 / 8, uploadThroughput: 750000 / 8 });
  if (cpu > 1) await page.send("Emulation.setCPUThrottlingRate", { rate: cpu });
  // ICONS=off: no manifest and no icons (the page's own photos are never blocked).
  const noIcons = process.env.ICONS === "off";
  if (noIcons) await page.send("Network.setBlockedURLs", { urls: ["*manifest*", "*/icon*", "*/assets/brand/*"] });
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: observers });

  // Waits until the load event has fired and nothing has come over the wire for 1.5 s (30 s at most).
  const settle = async (from) => {
    let quiet = 0, seen = from, loaded = false;
    for (let i = 0; i < 300 && !(loaded && quiet >= 15); i++) {
      await sleep(100);
      const now = page.events.length;
      loaded ||= page.events.slice(from).some((e) => e.method == "Page.loadEventFired");
      quiet = page.events.slice(seen, now).some((e) => e.method.startsWith("Network.")) ? 0 : quiet + 1;
      seen = now;
    }
  };
  const open = async (path) => {
    const from = page.events.length;
    await page.send("Page.navigate", { url: base + path });
    await settle(from);
    return from;
  };
  // Waits for something to be true in the page (10 s at most).
  const until = async (js) => {
    for (let i = 0; i < 200; i++) {
      if (await q(`(()=>{try{return !!(${js})}catch{return false}})()`)) return true;
      await sleep(50);
    }
    throw new Error(`never true: ${js}`);
  };
  const metrics = async () => Object.fromEntries((await page.send("Performance.getMetrics")).result.metrics.map((m) => [m.name, m.value]));
  // What the page holds, after a collection.
  const memory = async () => {
    await page.send("HeapProfiler.collectGarbage");
    await sleep(200);
    const m = await metrics();
    return { heapMB: +(m.JSHeapUsedSize / 1048576).toFixed(2), domNodes: m.Nodes, elements: await q(`document.getElementsByTagName("*").length`), listeners: m.JSEventListeners };
  };

  // An interaction, timed: `arm` the page with what shows its result, make the input, and read how long it took
  // from the input (its event's own time stamp) to the frame after the one in which the result was first there,
  // which is when that frame has been put on the screen. `input` is a fn that makes it: a trusted press or key
  // over the protocol, or (for a native select, whose list the protocol cannot open) setting it and sending
  // `change` and `input` events, timed from just before.
  const timed = async (result, input) => {
    if (await q(`(()=>{try{return !!(${result})}catch{return false}})()`)) throw new Error(`already true before the input: ${result}`);
    await q(`(()=>{self.__t0 = 0; self.__armed = true; self.__p = new Promise(done => {
      let seen = 0; const start = performance.now();
      const tick = ts => {
        if (seen) { self.__armed = false; return done(ts - self.__t0); }
        let ok = false; try { ok = !!(${result}); } catch {}
        if (ok && self.__t0) seen = ts;
        if (performance.now() - start > 15000) { self.__armed = false; return done(-1); }
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    })})()`);
    await input();
    const ms = await q(`self.__p`);
    if (ms < 0) throw new Error(`no result within 15 s: ${result}`);
    return +ms.toFixed(1);
  };
  const press = async (s) => {
    await q(`document.querySelector(${JSON.stringify(s)}).scrollIntoView({block: "center"})`);
    await sleep(150);
    await page.click(s);
  };
  const choose = (s, value) => () => q(`(()=>{const el = document.querySelector(${JSON.stringify(s)}); self.__t0 = performance.now(); el.value = ${JSON.stringify(value)}; el.dispatchEvent(new Event("input", {bubbles: true})); el.dispatchEvent(new Event("change", {bubbles: true}));})()`);

  const out = { site, mode, cpu, net: slow ? "slow" : "none", icons: noIcons ? "off" : "on" };

  if (mode == "load") {
    const path = process.env.PAGE || "/";
    out.page = path;
    // (A first visit: nothing kept, and the cache working as it does for a person. With the cache
    // switched off instead, a picture named by two elements is fetched twice, which no visit does.)
    await page.send("Network.clearBrowserCache");
    const from = await open(path);
    // What came over the wire, by kind: as sent (compressed, with headers) and as read (the body).
    const kinds = new Map(), urls = new Map(), raw = new Map();
    const wire = {}, body = {}, count = {};
    let requests = 0;
    for (const e of page.events.slice(from)) {
      if (e.method == "Network.responseReceived") {
        // (A picture written into the page as a data: address is no request.)
        if (e.params.response.url.startsWith("data:")) continue;
        kinds.set(e.params.requestId, e.params.type);
        urls.set(e.params.requestId, e.params.response.url);
      }
      if (e.method == "Network.dataReceived") raw.set(e.params.requestId, (raw.get(e.params.requestId) || 0) + e.params.dataLength);
      if (e.method == "Network.loadingFinished") {
        if (!kinds.has(e.params.requestId)) continue;
        requests++;
        // The manifest and the icons it names (a favicon too) are "icons"; the API's answers and the back end's are "data".
        const url = urls.get(e.params.requestId);
        const k = /manifest|icon/.test(url) && !/\/(t|p)\//.test(url) ? "icons" : { Document: "html", Script: "js", Stylesheet: "css", Image: "img", Fetch: "data", XHR: "data", Font: "font" }[kinds.get(e.params.requestId)] || "other";
        wire[k] = (wire[k] || 0) + e.params.encodedDataLength;
        body[k] = (body[k] || 0) + (raw.get(e.params.requestId) || 0);
        count[k] = (count[k] || 0) + 1;
      }
    }
    const m = await q(`(()=>{const m = self.__m, n = performance.getEntriesByType("navigation")[0];
      // Answers input: the end of the last long task (50 ms or more) on the main thread, and no sooner than
      // the first contentful paint and the document's own scripts (DOMContentLoaded).
      const last = m.long.reduce((t, l) => Math.max(t, l[0] + l[1]), 0);
      return {fcp: m.fcp, lcp: m.lcp, cls: m.cls, dcl: n.domContentLoadedEventEnd, load: n.loadEventEnd,
        tti: Math.max(m.fcp, n.domContentLoadedEventEnd, last),
        tbt: m.long.filter(l => l[0] + l[1] > m.fcp).reduce((s, l) => s + Math.max(0, l[1] - 50), 0),
        longTasks: m.long.length,
        // The photos in the first view, all of them come: the last one's arrival (its response's end), as the
        // page's own resource timings have it. (Decoding and the paint after it are not in this.)
        inView: Math.max(0, ...[...document.images].filter(i => /\\/(t|p)\\/[^/]+\\.jpg/.test(i.currentSrc || i.src) && (r => r.bottom > 0 && r.top < innerHeight && r.width > 0)(i.getBoundingClientRect()))
          .map(i => performance.getEntriesByName(i.currentSrc || i.src).at(-1)?.responseEnd ?? 0)),
        photos: [...document.images].filter(i => /\\/(t|p)\\/[^/]+\\.jpg/.test(i.currentSrc || i.src)).length,
        photosLoaded: [...document.images].filter(i => /\\/(t|p)\\/[^/]+\\.jpg/.test(i.currentSrc || i.src) && i.complete && i.naturalWidth).length}})()`);
    for (const k of ["fcp", "lcp", "inView", "dcl", "load", "tti", "tbt"]) out[k] = Math.round(m[k]);
    out.cls = +m.cls.toFixed(3);
    out.longTasks = m.longTasks;
    out.photos = m.photos;
    out.photosLoaded = m.photosLoaded;
    out.requests = requests;
    out.count = count;
    out.wire = wire;
    out.body = body;
    const pm = await metrics();
    out.scriptMs = Math.round(pm.ScriptDuration * 1000);
    out.layoutMs = Math.round((pm.LayoutDuration + pm.RecalcStyleDuration) * 1000);
    if (process.env.SHOT) await page.shot(process.env.SHOT);
  }

  if (mode == "interact") {
    const slug = "challenger-eco-fleece-hoodie";
    const p = catalog.find((x) => x.slug == slug);
    const t = (out.ms = {});
    // A filter: For → Women, on the whole catalogue.
    await open("/shop");
    const women = catalog.filter((x) => x.gender == "women" || x.gender == "unisex").length;
    t.filter = await timed(`document.querySelector(${JSON.stringify(sel.count)}).textContent.trim() == "${women} styles"`, choose(sel.gender, "women"));
    // Catalogue → product: a card pressed, until its product's name is drawn; then back, until the whole
    // catalogue is drawn again.
    await open("/shop");
    const card = catalog[12];
    await press(sel.card(card.slug));
    // (press scrolls the card into view first; that is not timed: the press below is a second one, after a
    // return, so that the first one's scroll is not in it.)
    await until(`document.querySelector(${JSON.stringify(sel.name)})?.textContent.trim() == ${JSON.stringify(card.name)}`);
    await q(`history.back()`);
    await until(`document.querySelectorAll(${JSON.stringify(sel.cards)}).length == ${catalog.length}`);
    await sleep(500);
    await q(`document.querySelector(${JSON.stringify(sel.card(card.slug))}).scrollIntoView({block: "center"})`);
    await sleep(300);
    t.toProduct = await timed(`document.querySelector(${JSON.stringify(sel.name)})?.textContent.trim() == ${JSON.stringify(card.name)}`, () => page.click(sel.card(card.slug)));
    await sleep(800);
    t.back = await timed(`!document.querySelector(${JSON.stringify(sel.name)}) && document.querySelectorAll(${JSON.stringify(sel.cards)}).length == ${catalog.length}`, () => q(`self.__t0 = performance.now(); history.back()`));
    // Colour and size on a product page, then Add to bag.
    await open(`/p/${slug}`);
    const c2 = p.colors[2].name;
    t.colour = await timed(`[...document.querySelectorAll("*")].some(e => e.childElementCount == 0 && e.textContent.trim() == ${JSON.stringify("Colour: " + c2)})`, () => press(sel.color(2)));
    await sleep(300);
    t.size = await timed(`[...document.querySelectorAll("*")].some(e => e.childElementCount == 0 && e.textContent.trim() == "Size: M")`, () => press(sel.size("M")));
    await sleep(300);
    t.addToBag = await timed(`document.querySelector(${JSON.stringify(sel.bagCount)})?.textContent.trim() == "1"`, () => press(sel.add));
    await sleep(500);
    // The bag: one more of the line, until its total is twice the price.
    await open("/bag");
    const twice = "$" + ((p.priceCents * 2) / 100).toFixed(2);
    t.bagQty = await timed(`document.querySelector(${JSON.stringify(sel.lineTotal)})?.textContent.trim() == "${twice}"`, () => press(sel.more));
    // Search: "fleece" typed a key at a time; timed from the last key to the count of what it finds.
    await open("/search");
    const found = catalog.filter((x) => `${x.name} ${x.category} ${x.fabric} ${x.gender} ${x.tags.join(" ")} ${x.kind} ${x.fit} ${x.style} ${x.colors.map((c) => c.name).join(" ")}`.toLowerCase().includes("fleece")).length;
    await page.click(sel.search);
    await page.type("fleec");
    await sleep(500);
    t.search = await timed(`document.querySelector(${JSON.stringify(sel.results)})?.textContent.trim() == "${found} matches" && document.querySelector(${JSON.stringify(sel.search)}).value == "fleece"`, () => page.type("e"));
  }

  if (mode == "scroll") {
    await open("/shop");
    await sleep(500);
    const s = await q(`new Promise(done=>{
      const end = document.documentElement.scrollHeight - innerHeight, t0 = performance.now(), gaps = []; let last = t0;
      const step = now => { gaps.push(now - last); last = now; const p = Math.min(1, (now - t0) / 6000); scrollTo(0, end * p); p < 1 ? requestAnimationFrame(step) : done({gaps: gaps.slice(1), end}) };
      requestAnimationFrame(step)})`);
    const g = [...s.gaps].sort((a, b) => a - b);
    const vsync = 1000 / 60;
    out.frames = g.length;
    out.scrolled = s.end;
    out.p50 = +g[g.length >> 1].toFixed(1);
    out.p95 = +g[Math.floor(g.length * 0.95)].toFixed(1);
    out.worst = +g[g.length - 1].toFixed(1);
    out.dropped = s.gaps.reduce((n, d) => n + Math.max(0, Math.round(d / vsync) - 1), 0);
  }

  if (mode == "memory") {
    await open("/shop");
    await sleep(500);
    out.catalogue = await memory();
    // Twenty products, each opened from the catalogue by its card and left by Back.
    for (const p of catalog.slice(0, 20)) {
      await q(`document.querySelector(${JSON.stringify(sel.card(p.slug))}).scrollIntoView({block: "center"})`);
      await sleep(100);
      await page.click(sel.card(p.slug));
      await until(`document.querySelector(${JSON.stringify(sel.name)})?.textContent.trim() == ${JSON.stringify(p.name)}`);
      await sleep(400);
      await q(`history.back()`);
      await until(`document.querySelectorAll(${JSON.stringify(sel.cards)}).length == ${catalog.length}`);
      await sleep(200);
    }
    out.after20 = await memory();
  }
  return ["RESULT " + JSON.stringify(out)];
};
