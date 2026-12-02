// The docs site as plain files (docs/site/build.sh --static), served as a file host serves
// them (`mote serve --404`, which reads _headers): a page drawn in the HTML that arrives, read
// with scripts off; taken over by the page's own drawing with no frame between that shows no
// page; the reader's whole walk of docs_site.real.mjs (said as "ok" or its own line); a
// heading's address and an address from when they were after `#`, opened cold; an address
// with no page, with the status 404; and nothing failed, nothing asked of a back end, nothing
// logged as an error.
//
//   MOTE_URL=https://motelang.com docs/site/build.sh --static --out tests/out/docs_static
//   mote serve tests/out/docs_static --port 8500 --404 &
//   node tests/real.mjs http://localhost:8500/ tests/docs_static.real.mjs
import walk from "./docs_site.real.mjs";

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, n = 160) => { for (let i = 0; i < n && !(await q(js).catch(() => false)); i++) await page.sleep(50); return q(js).catch(() => false); };
  const s = (v) => JSON.stringify(v);
  const yes = (ok) => (ok ? "yes" : "NO");
  const origin = await q("location.origin");
  const settled = (path) => wait(`!document.getElementById('mote-ahead') && !!document.querySelector('.doc-page[data-page=${s(path)}]') && !document.querySelector('.hk-md[data-busy]')`, 200);
  const open = async (to) => {
    await page.send("Page.navigate", { url: origin + to });
    await page.sleep(150);
  };
  const atTop = (id) => q(`(()=>{const h=[...document.querySelectorAll('[data-head]')].find(x=>x.dataset.head==${s(id)});if(!h)return false;const y=h.getBoundingClientRect().top;return y>=0&&y<200})()`);

  await page.send("Network.enable");
  await page.send("Log.enable");
  await page.size(1440, 900);
  const site = await q(`fetch('pages.json').then(r => r.json()).then(s => s.pages.map(p => ({path: p.path, title: p.title, headings: p.headings.filter(h => h.level == 2 || h.level == 3).map(h => ({id: h.id, title: h.title}))})))`);
  const target = site.find((p) => p.path === "language") ?? site.find((p) => p.path !== "" && p.headings.length > 3);
  const head = target.headings[Math.min(3, target.headings.length - 1)];

  // 1. The HTML that arrives is the page drawn: read with scripts off.
  await page.send("Emulation.setScriptExecutionDisabled", { value: true });
  await open(`/${target.path}`);
  await wait(`document.readyState == 'complete'`);
  const bare = await q(`({title: document.title, h1: document.querySelector('#mote-ahead .doc-page h1')?.textContent ?? '', heads: document.querySelectorAll('#mote-ahead [id^="h:"]').length, nav: document.querySelectorAll('#mote-ahead #nav .nav-link').length, canonical: document.querySelector('link[rel=canonical]')?.href ?? '(none)'})`);
  out.push(`1. /${target.path} with scripts off: "${bare.title}", h1 "${bare.h1}", ${bare.heads >= target.headings.length ? "every" : "NOT every"} heading with its anchor (id="h:…"), the side list drawn: ${yes(bare.nav > 50)}, canonical ${bare.canonical}`);
  await page.send("Emulation.setScriptExecutionDisabled", { value: false });

  // 2. With scripts: the page's own drawing takes over, and no frame on the way shows no page.
  // (Each frame is looked at from the first moment the document has a body.)
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: `self.__frames={seen:0,shown:0,blank:0,first:""};(function look(){const hs=[...document.querySelectorAll('.doc-page h1')].filter(h=>h.getClientRects().length>0&&getComputedStyle(h).visibility!='hidden');if(document.body){__frames.seen++;if(hs.length){__frames.shown++;if(!__frames.first)__frames.first=document.getElementById('mote-ahead')?.contains(hs[0])?'the drawing that came with the page':'the script\\'s'}else if(__frames.shown)__frames.blank++}if(__frames.seen<2000)requestAnimationFrame(look)})()`,
  });
  await open(`/${target.path}`);
  await settled(target.path);
  await page.sleep(300);
  const f = await q(`__frames`);
  out.push(`2. /${target.path} with scripts: the first page seen is ${f.first || "NONE"}; then taken over by the script's drawing: ${yes(await q(`!document.getElementById('mote-ahead') && !!document.querySelector('.doc-page h1')`))}; frames with no page after the first: ${f.blank === 0 ? "none" : "NO, " + f.blank} (of ${f.seen > 20 ? "many" : f.seen})`);

  // 3. The reader's walk, from the start.
  await open("/");
  await settled("");
  const walkFrom = page.events.length;
  const lines = await walk(page);
  const walkTo = page.events.length;
  const bad = /\bNO\b|WRONG|THREW|\bNOT\b|SOMETHING ELSE/;
  for (const l of lines) {
    const n = (l.match(/^\s*(\d+)\./) ?? [])[1];
    if (bad.test(l)) out.push(`walk: ${l.trim()}`);
    else if (/^9\./.test(l)) out.push(`walk 9: ${l.trim().replace(/^9\. /, "")}`);
    else if (n) out.push(`walk ${n}: ok`);
  }

  // 4. A heading's own address, opened cold: its small file leads to the page, at the heading, at
  // the heading's own address again.
  await open(`/${target.path}/${head.id}`);
  await settled(target.path);
  await wait(`decodeURI(location.pathname) == ${s(`/${target.path}/${head.id}`)}`);
  await wait(`(()=>{const h=[...document.querySelectorAll('[data-head]')].find(x=>x.dataset.head==${s(head.id)});return !!h&&h.getBoundingClientRect().top>=0&&h.getBoundingClientRect().top<200})()`, 100);
  out.push(`4. /${target.path}/${head.id} opened cold: the address is ${await q(`decodeURI(location.pathname) + location.hash`)}, "${await q(`document.querySelector('.doc-page h1')?.textContent`)}", the heading "${head.title}" at the top: ${yes(await atTop(head.id))}, marked in the outline: ${yes(await q(`document.querySelector('.outline-link[data-on="1"]')?.textContent == ${s(head.title)}`))}`);

  // 5. An address from when they were after `#`.
  await open(`/#/${target.path}`);
  await settled(target.path);
  out.push(`5. /#/${target.path} opened cold: the address is ${await q(`decodeURI(location.pathname) + location.hash`)}, "${await q(`document.querySelector('.doc-page h1')?.textContent`)}"`);
  await open(`/#/${target.path}/${head.id}`);
  await settled(target.path);
  await wait(`(()=>{const h=[...document.querySelectorAll('[data-head]')].find(x=>x.dataset.head==${s(head.id)});return !!h&&h.getBoundingClientRect().top>=0&&h.getBoundingClientRect().top<200})()`, 100);
  out.push(`   /#/${target.path}/${head.id}: the address is ${await q(`decodeURI(location.pathname)`)}, the heading at the top: ${yes(await atTop(head.id))}`);

  // 6. An address with no page: 404.html, with the status 404, and the page says so.
  const before = page.events.length;
  await open("/no/such-page");
  await wait(`!!document.querySelector('.doc-lost h1')`, 200);
  const doc = page.events.slice(before).find((e) => e.method === "Network.responseReceived" && e.params.type === "Document");
  out.push(`6. /no/such-page: status ${doc?.params.response.status}, "${await q(`document.querySelector('.doc-lost h1')?.textContent`)}" for ${await q(`document.querySelector('#lost-path')?.textContent`)}`);

  // 7. Over all of it: nothing failed, nothing went to a back end, nothing logged as an error.
  // (But the walk's own question, step 9, whether a back end is there: a POST to rpc/runnable.)
  const wanted404 = `${origin}/no/such-page`;
  const probe = `${origin}/rpc/runnable`;
  const ids = new Set();
  const events = page.events.filter((e, i) => {
    if (i < walkFrom || i >= walkTo) return true;
    if (e.method === "Network.requestWillBeSent" && e.params.request.url === probe) ids.add(e.params.requestId);
    return !(ids.has(e.params?.requestId) || e.params?.entry?.url === probe);
  });
  const failed = events.filter((e) => e.method === "Network.loadingFailed" && !e.params.canceled);
  const bad4 = events.filter((e) => e.method === "Network.responseReceived" && e.params.response.status >= 400 && e.params.response.url !== wanted404);
  const asked = events.filter((e) => e.method === "Network.requestWillBeSent").map((e) => e.params.request.url);
  const backEnd = asked.filter((u) => u.startsWith(origin) && /^\/(rpc|file|live)\b/.test(new URL(u).pathname));
  const logged = events.filter((e) => e.method === "Log.entryAdded" && e.params.entry.level === "error" && e.params.entry.url !== wanted404);
  out.push(`7. requests: ${asked.length > 100 ? "many" : asked.length}; failed: ${failed.length === 0 ? "none" : "NO, " + failed.map((e) => e.params.errorText).join(", ")}; answered 400 or more (but /no/such-page): ${bad4.length === 0 ? "none" : "NO, " + bad4.map((e) => e.params.response.status + " " + e.params.response.url).join(", ")}; to a back end (/rpc, usage): ${backEnd.length === 0 ? "none" : "NO, " + backEnd.join(", ")}; logged as errors: ${logged.length === 0 ? "none" : "NO, " + logged.map((e) => e.params.entry.text.slice(0, 120)).join(" | ")}`);
  return out;
};
