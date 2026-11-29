// One measurement of one Conduit, in a fresh Chrome (tests/real.mjs starts one with a profile of its own, and
// removes it), printed as one line: RESULT {json}. run.sh calls it for each app, each kind and each run:
//
//   SITE=mote|exact|react|next|svelte BASE=http://127.0.0.1:6101 MODE=load|early|interact|memory \
//   [VIEW=phone] [CPU=4] [NET=slow] [PAGE=article] [PRESS=article] [NOSW=1] DUMP=<the API's /api/dump, saved> \
//   node tests/real.mjs about:blank bench/conduit/measure.mjs
//
// load      a cold load of home or of an article (PAGE): first and largest contentful paint, when the list (or
//           the article's body) is on the screen, when its code has all arrived, when it answers input, what came
//           over the wire by kind
// early     a press made 100 ms after the thing pressed was first on the screen (and no sooner than 100 ms after
//           the first contentful paint): a tag in the sidebar (PRESS=tag) or the first article (PRESS=article),
//           timed until the tag's list, or the article's body, is on the screen
// interact  the first press in the browser, then four interactions on a page at rest, each timed from the input
//           to the frame that shows its result
// memory    the JS heap and the DOM after home has loaded, and after twenty articles opened and left by Back
//
// VIEW: desk is a window of 1280 × 900 at one device pixel per CSS pixel; phone is 412 × 915 at 2.625, with
// touch and a phone's user agent (every press is then a finger's). NET=slow is Chrome's "Slow 4G" profile, as
// Lighthouse has it: 150 ms there and back, 1.6 Mbit/s down, 750 kbit/s up. CPU=4 slows the processor four times.
import { readFileSync } from "node:fs";

const site = process.env.SITE;
const base = process.env.BASE;
const mode = process.env.MODE;
const view = process.env.VIEW === "phone" ? "phone" : "desk";
const cpu = +(process.env.CPU || 1);
const slow = process.env.NET === "slow";
const dump = JSON.parse(readFileSync(process.env.DUMP, "utf8"));

// What the measurements look at.
const TAG = "rust";
const first = dump.articles[0];
const tagged = dump.articles.filter((a) => a.tagList.includes(TAG));
const second = dump.articles[10];
if (tagged[0].slug === first.slug) throw new Error(`the first ${TAG} article is the first article: pick another tag`);
// (The first paragraph of a body is plain words: no Markdown marks in it.)
const opening = (a) => a.body.split("\n\n")[0].slice(0, 60);

// Where each app keeps them (`open` is an article's title in the list, which is pressed at the start of its
// first line: the link around it is not one box). (Exact writes a `testId` as data-testid; the other four carry Conduit's own
// classes, or in Mote's case the same names as hooks, and the ids this bench gave the title and the body.)
const where = site === "exact"
  ? { titles: `[data-testid^="open-"]`, inner: true, tag: `[data-testid="tag-${TAG}"]`, page2: `[data-testid="page-2"]`,
      open: (slug) => `[data-testid="open-${slug}"] > :first-child`, title: `[data-testid="article-title"]`, body: `[data-testid="article-body"]` }
  : { titles: `.article-preview h1`, inner: false, tag: `.sidebar a[href="/tag/${TAG}"]`, page2: `.pagination a[href$="page=2"]`,
      open: (slug) => `a.preview-link[href="/article/${slug}"] h1`, title: `#article-title`, body: `#article-body` };

// In every document, from its first moment: paints, layout shifts and long tasks; what is on the screen now
// (`__c`); and the first trusted press after arming.
const observers = (ready, target, done) => `(()=>{
  if (self !== top) return;
  const W = ${JSON.stringify({ titles: where.titles, inner: where.inner, title: where.title, body: where.body })};
  const m = self.__m = {fcp: 0, lcp: 0, cls: 0, long: [], shown: 0};
  const say = o => { try { self.__sig && self.__sig(JSON.stringify(o)); } catch {} };
  const at = t => performance.timeOrigin + t;
  say({k: "doc", t: at(0)});
  new PerformanceObserver(l => { for (const e of l.getEntries()) if (e.name == "first-contentful-paint") { m.fcp = e.startTime; say({k: "fcp", t: at(e.startTime)}); } }).observe({type: "paint", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) m.lcp = e.startTime; }).observe({type: "largest-contentful-paint", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) if (!e.hadRecentInput) m.cls += e.value; }).observe({type: "layout-shift", buffered: true});
  new PerformanceObserver(l => { for (const e of l.getEntries()) m.long.push([e.startTime, e.duration]); }).observe({type: "longtask", buffered: true});
  const vis = el => !!el && el.getClientRects().length > 0 && el.checkVisibility({visibilityProperty: true, opacityProperty: true, contentVisibilityAuto: true});
  const words = el => el.textContent.replace(/\\s+/g, " ").trim();
  const one = sel => [...document.querySelectorAll(sel)].find(vis);
  const c = self.__c = {
    vis,
    // The title of the first article in the list that can be seen, or null.
    firstTitle() { const el = one(W.titles); return el ? words(W.inner ? el.firstElementChild || el : el) : null; },
    // The title of the article that can be seen, and whether its body holds these words.
    articleTitle() { const el = one(W.title); return el ? words(el) : null; },
    bodyHas(s) { const el = one(W.body); return !!el && words(el).includes(s); },
    // Where to press a thing: its middle, or for a title the start of its first line.
    point(sel, start) { const r = one(sel).getBoundingClientRect(); return start ? [r.x + 30, r.y + Math.min(12, r.height / 2)] : [r.x + r.width / 2, r.y + r.height / 2]; },
    list(title) { return c.firstTitle() === title && c.articleTitle() === null; },
    article(title, opening) { return c.articleTitle() === title && c.bodyHas(opening); },
  };
  // An input to be timed: the moment the first trusted press or key after arming was made.
  self.__t0 = 0; self.__armed = false;
  for (const type of ["pointerdown", "mousedown", "keydown"]) addEventListener(type, e => {
    if (!e.isTrusted) return;
    if (self.__armed && !self.__t0) self.__t0 = e.timeStamp;
    if (type == "pointerdown") say({k: "down", t: at(e.timeStamp)});
  }, true);
  // Each frame until it is so: is what this load is for on the screen (the frame after the one it was first in
  // the page), where is what an early press will press, and is that press's result on the screen.
  const ready = ${ready ? `() => ${ready}` : "null"}, target = ${target ? JSON.stringify(target[0]) : "null"}, start = ${target ? target[1] : false}, done = ${done ? `() => ${done}` : "null"};
  let r1 = 0, t1 = 0, d1 = 0, r2 = !ready, t2 = !target, d2 = !done;
  const tick = ts => {
    const ok = f => { try { return !!f(); } catch { return false; } };
    if (!r2) { if (r1) { m.shown = ts; r2 = true; } else if (ok(ready)) r1 = ts; }
    if (!t2) {
      const el = one(target), r = el && el.getBoundingClientRect();
      const inView = r && r.width > 0 && r.top >= 0 && r.bottom <= innerHeight;
      if (t1 && inView) { const [x, y] = c.point(target, start); say({k: "target", t: at(ts), x, y}); t2 = true; } else t1 = inView ? ts : 0;
    }
    // (Its result is on the screen no sooner than this document's first paint: a page loaded whole has it in
    // the page before anything is painted.)
    if (!d2) { if (d1) { d2 = true; const tell = () => m.fcp ? say({k: "done", t: at(Math.max(ts, m.fcp))}) : setTimeout(tell, 4); tell(); } else if (ok(done)) d1 = ts; }
    if (!(r2 && t2 && d2)) requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
})()`;

// (A run that fails says what the page looked like: where it was, what it showed, and a picture if FAILS names a folder.)
export default async (page) => {
  try {
    // (Two minutes at most: a page the browser has marked hidden is drawn no frames, and a wait for one never ends.)
    return await Promise.race([measure(page), new Promise((_, no) => setTimeout(() => no(new Error("no answer in 120 s")), 120000))]);
  } catch (e) {
    let state = "";
    try {
      state = await page.eval(`JSON.stringify({at: location.pathname + location.search, first: self.__c?.firstTitle(), title: self.__c?.articleTitle(), shown: document.visibilityState, body: (document.querySelector(${JSON.stringify(where.body)})?.textContent || "").length, busy: !!document.querySelector("[data-busy]"), words: document.body.innerText.slice(0, 200)})`);
      if (process.env.FAILS) await page.shot(`${process.env.FAILS}/fail-${site}-${mode}-${view}-${cpu}-${Date.now()}.png`);
    } catch {}
    throw new Error(`${e.message} :: ${state}`);
  }
};

const measure = async (page) => {
  const q = (js) => page.eval(js);
  const sleep = page.sleep;
  if (view === "phone") {
    await page.send("Emulation.setDeviceMetricsOverride", { width: 412, height: 915, deviceScaleFactor: 2.625, mobile: true });
    await page.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
    const version = (await page.send("Browser.getVersion")).result.product.split("/")[1];
    await page.send("Emulation.setUserAgentOverride", {
      userAgent: `Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${version.split(".")[0]}.0.0.0 Mobile Safari/537.36`,
      userAgentMetadata: { platform: "Android", platformVersion: "15", architecture: "", model: "Pixel 9", mobile: true },
    });
  } else await page.size(1280, 900);
  await page.send("Network.enable");
  await page.send("Runtime.enable");
  await page.send("Runtime.addBinding", { name: "__sig" });
  // A service worker's own requests are not slowed by the protocol's network profile: every request goes to the
  // network as the page makes it (no app's worker is wanted on a first visit anyway).
  await page.send("Network.setBypassServiceWorker", { bypass: true });
  // (NOSW=1: no service worker at all, for a measurement that says so. A worker that stores files as it is
  // installed fetches them unslowed, and they reach the page through the browser's cache: a page that fetches a
  // file when it first needs it, as Mote's does a battery, then finds it there. Without one it fetches it itself.)
  // (The page is told the browser has none, before any script of it runs: it then registers none.)
  if (process.env.NOSW) await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `Object.defineProperty(Navigator.prototype, "serviceWorker", {get: () => undefined, configurable: true})` });
  await page.send("Performance.enable");
  if (slow) await page.send("Network.emulateNetworkConditions", { offline: false, latency: 150, downloadThroughput: 1600000 / 8, uploadThroughput: 750000 / 8 });
  if (cpu > 1) await page.send("Emulation.setCPUThrottlingRate", { rate: cpu });

  const on = process.env.PAGE === "article" ? "article" : "home";
  const path = on === "article" ? `/article/${first.slug}` : "/";
  const listOf = (a) => `__c.list(${JSON.stringify(a.title)})`;
  const articleOf = (a) => `__c.article(${JSON.stringify(a.title)}, ${JSON.stringify(opening(a))})`;
  const press = process.env.PRESS === "article" ? "article" : "tag";
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: observers(
      on === "article" ? articleOf(first) : listOf(first),
      mode === "early" ? (press === "tag" ? [where.tag, false] : [where.open(first.slug), true]) : null,
      mode === "early" ? (press === "tag" ? listOf(tagged[0]) : articleOf(first)) : null,
    ),
  });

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
  const open = async (p) => {
    const from = page.events.length;
    await page.send("Page.navigate", { url: base + p });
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
  const memory = async () => {
    await page.send("HeapProfiler.collectGarbage");
    await sleep(200);
    const m = await metrics();
    return { heapMB: +(m.JSHeapUsedSize / 1048576).toFixed(2), domNodes: m.Nodes, elements: await q(`document.getElementsByTagName("*").length`), listeners: m.JSEventListeners };
  };
  // A press at a place: a mouse's, or on the phone a finger's.
  const pressAt = async (x, y) => {
    // (All sent at once, in order: the protocol answers each only when the page has taken it, and a busy page
    // would hold the press back behind the move before it.)
    const sent = view === "phone"
      ? [page.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y, id: 1 }] }), page.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })]
      : [page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }), ...["mousePressed", "mouseReleased"].map((type) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 }))];
    await Promise.all(sent);
  };
  const visible = (s) => `[...document.querySelectorAll(${JSON.stringify(s)})].find(__c.vis)`;
  const pressOn = async (s, start = false) => {
    const [x, y] = await q(`__c.point(${JSON.stringify(s)}, ${start})`);
    await pressAt(x, y);
  };
  const intoView = async (s) => {
    await q(`${visible(s)}.scrollIntoView({block: "center"})`);
    await sleep(300);
  };
  // An interaction, timed: from the input (its event's own time stamp) to the frame after the one in which the
  // result was first in the page, which is when that frame has been put on the screen.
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

  const out = { site, mode, view, cpu, net: slow ? "slow" : "none" };

  if (mode == "load") {
    out.page = on;
    // (A first visit: nothing kept, and the cache working as it does for a person.)
    await page.send("Network.clearBrowserCache");
    const from = await open(path);
    // What came over the wire, by kind: as sent (compressed, with headers) and as read (the body).
    const kinds = new Map(), urls = new Map(), raw = new Map();
    const wire = {}, body = {}, count = {};
    let requests = 0, away = 0;
    for (const e of page.events.slice(from)) {
      if (e.method == "Network.requestWillBeSent" && !/^(data:|about:|blob:)/.test(e.params.request.url) && !/^https?:\/\/(127\.0\.0\.1|localhost)[:/]/.test(e.params.request.url)) away++;
      if (e.method == "Network.responseReceived") {
        if (e.params.response.url.startsWith("data:")) continue;
        kinds.set(e.params.requestId, e.params.type);
        urls.set(e.params.requestId, e.params.response.url);
      }
      if (e.method == "Network.dataReceived") raw.set(e.params.requestId, (raw.get(e.params.requestId) || 0) + e.params.dataLength);
      if (e.method == "Network.loadingFinished") {
        if (!kinds.has(e.params.requestId)) continue;
        requests++;
        const url = urls.get(e.params.requestId);
        // The manifest and the icons it names are "icons"; a wasm file is "wasm"; what a framework fetches for links
        // it may be asked for next (Next's `_rsc`) is "prefetch"; the API's answers and a back end's are "data".
        const k = /manifest|\/icon[-.]/.test(url) ? "icons" : /\.wasm(\?|$)/.test(url) ? "wasm" : /[?&]_rsc=/.test(url) ? "prefetch"
          : { Document: "html", Script: "js", Stylesheet: "css", Image: "img", Fetch: "data", XHR: "data", Font: "font" }[kinds.get(e.params.requestId)] || "other";
        wire[k] = (wire[k] || 0) + e.params.encodedDataLength;
        body[k] = (body[k] || 0) + (raw.get(e.params.requestId) || 0);
        count[k] = (count[k] || 0) + 1;
      }
    }
    const m = await q(`(()=>{const m = self.__m, n = performance.getEntriesByType("navigation")[0];
      // Answers input: the end of the last long task (50 ms or more) on the main thread, and no sooner than
      // the first contentful paint and the document's own scripts (DOMContentLoaded).
      const last = m.long.reduce((t, l) => Math.max(t, l[0] + l[1]), 0);
      // The page's code all arrived: the document itself (a script may be written in it) and the last script or wasm file.
      const code = Math.max(n.responseEnd, ...performance.getEntriesByType("resource").filter(r => /\\.(m?js|wasm)(\\?|$)/.test(r.name)).map(r => r.responseEnd));
      return {fcp: m.fcp, lcp: m.lcp, cls: m.cls, shown: m.shown, ttfb: n.responseStart, dcl: n.domContentLoadedEventEnd, load: n.loadEventEnd, code,
        tti: Math.max(m.fcp, n.domContentLoadedEventEnd, last),
        tbt: m.long.filter(l => l[0] + l[1] > m.fcp).reduce((s, l) => s + Math.max(0, l[1] - 50), 0),
        longTasks: m.long.length}})()`);
    if (!m.shown) throw new Error(`${on} was never on the screen`);
    // (On the screen: the frame after the one it was first in the page, and no sooner than the first paint.)
    m.shown = Math.max(m.shown, m.fcp);
    for (const k of ["fcp", "lcp", "shown", "ttfb", "dcl", "load", "code", "tti", "tbt"]) out[k] = Math.round(m[k]);
    out.cls = +m.cls.toFixed(3);
    out.longTasks = m.longTasks;
    out.requests = requests;
    out.away = away;
    out.count = count;
    out.wire = wire;
    out.body = body;
    out.wireAll = Object.values(wire).reduce((a, b) => a + b, 0);
    out.bodyAll = Object.values(body).reduce((a, b) => a + b, 0);
    const pm = await metrics();
    out.scriptMs = Math.round(pm.ScriptDuration * 1000);
    out.layoutMs = Math.round((pm.LayoutDuration + pm.RecalcStyleDuration) * 1000);
    if (process.env.SHOT) await page.shot(process.env.SHOT);
  }

  if (mode == "early") {
    out.press = press;
    await page.send("Network.clearBrowserCache");
    const from = page.events.length;
    const said = (k, after = 0) => page.events.slice(from).filter((e) => e.method == "Runtime.bindingCalled" && e.params.name == "__sig").map((e) => JSON.parse(e.params.payload)).filter((s) => s.k == k && s.t >= after);
    const wait = async (k, ms, after = 0) => {
      for (const end = Date.now() + ms; Date.now() < end; ) {
        const s = said(k, after)[0];
        if (s) return s;
        await sleep(2);
      }
      return null;
    };
    await page.send("Page.navigate", { url: base + "/" });
    const fcp = await wait("fcp", 30000), heard = performance.timeOrigin + performance.now(), target = fcp && (await wait("target", 30000));
    if (!target) throw new Error("what was to be pressed never came into view");
    const doc = said("doc")[0];
    // 100 ms after it could first be seen, and no sooner than 100 ms after the first contentful paint.
    const due = Math.max(fcp.t, target.t) + 100;
    while (performance.timeOrigin + performance.now() < due) await sleep(1);
    const sent = performance.timeOrigin + performance.now();
    await pressAt(target.x, target.y);
    // (The press's own time stamp, as the page had it; if its document went before it could say, when it was sent.)
    const down = (await wait("down", 2000, sent - 50)) ?? { t: sent, unsaid: true };
    const done = await wait("done", 30000, down.t);
    out.fcp = Math.round(fcp.t - doc.t);
    out.target = Math.round(target.t - doc.t);
    out.pressed = Math.round(down.t - doc.t);
    out.late = +(down.t - due).toFixed(1);
    out.heard = +(heard - fcp.t).toFixed(1);
    out.sentLate = +(sent - due).toFixed(1);
    // A second document after the press: the link was followed as a link, and the page loaded whole.
    out.reloaded = said("doc", down.t).length > 0;
    out.answered = !!done;
    out.ms = done ? +(done.t - down.t).toFixed(1) : null;
    await sleep(1000);
    out.path = await q(`location.pathname + location.search`);
  }

  if (mode == "interact") {
    const t = (out.ms = {});
    // The first press in a fresh browser pays for what no later one does (the code its answer runs has never run):
    // it is timed by itself, page 2 of the list, and the four after it are then all alike.
    await open("/");
    await intoView(where.page2);
    t.first = await timed(listOf(second), () => pressOn(where.page2));
    // A tag in the sidebar, until its list is shown.
    await open("/");
    await intoView(where.tag);
    t.tag = await timed(listOf(tagged[0]), () => pressOn(where.tag));
    // The first article, until its body is shown; then Back, until the list is shown again.
    await open("/");
    await intoView(where.open(first.slug));
    t.open = await timed(articleOf(first), () => pressOn(where.open(first.slug), true));
    await sleep(800);
    t.back = await timed(listOf(first), () => q(`self.__t0 = performance.now(); history.back()`));
    // The second page of the list.
    await open("/");
    await intoView(where.page2);
    t.page2 = await timed(listOf(second), () => pressOn(where.page2));
  }

  if (mode == "memory") {
    await open("/");
    await sleep(500);
    out.home = await memory();
    // Twenty articles (the ten of the first page, twice), each opened from the list and left by Back.
    for (let i = 0; i < 20; i++) {
      const a = dump.articles[i % 10];
      await intoView(where.open(a.slug));
      await pressOn(where.open(a.slug), true);
      await until(articleOf(a));
      await sleep(400);
      await q(`history.back()`);
      await until(listOf(first));
      await sleep(200);
    }
    out.after20 = await memory();
  }
  return ["RESULT " + JSON.stringify(out)];
};
