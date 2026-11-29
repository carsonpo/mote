// The docs site as built from this checkout: the whole reader's walk of
// docs_site.real.mjs (said here only as "ok" or, where it found something
// wrong, its own line, so that a page more or less changes nothing), then
// what the site's map holds now: the sections in order, the reading order
// following them, the extensions' pages, search for a few words, an example
// that runs, and nothing logged as an error.
//
//   docs/site/build.sh --out tests/out/pg_site && mote serve tests/out/pg_site --port 6540 &
//   node tests/real.mjs http://localhost:6540/ tests/pg_site.real.mjs
import walk from "./docs_site.real.mjs";

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, n = 160) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); return q(js); };
  const s = (v) => JSON.stringify(v);
  const go = async (to) => { await q(`(history.pushState({}, "", ${s(to)}), dispatchEvent(new PopStateEvent("popstate", {state: {}})), 1)`); await page.sleep(60); };
  const settled = (path) => wait(`!!document.querySelector('.doc-page[data-page=${s(path)}]') && !document.querySelector('.hk-md[data-busy]') && (!!document.querySelector('.doc-page .hk-md > *') || !document.querySelector('.doc-page .hk-md'))`);
  const route = () => q(`decodeURI(location.pathname)`);
  const yes = (ok) => (ok ? "yes" : "NO");

  // 1. The reader's walk: every page, the side list, outline, search, links, an example, agents' text, a phone, dark.
  const lines = await walk(page);
  const bad = /\bNO\b|WRONG|THREW|\bNOT\b|SOMETHING ELSE/;
  for (const l of lines) {
    const n = (l.match(/^\s*(\d+)\./) ?? [])[1];
    if (bad.test(l)) out.push(`walk: ${l.trim()}`);
    else if (n) out.push(`walk ${n}: ok`);
  }

  const site = await q(`fetch('pages.json').then(r => r.json()).then(s => ({sections: s.sections, pages: s.pages.map(p => ({path: p.path, title: p.title, section: p.section, parent: p.parent, kids: p.kids, next: p.next}))}))`);
  const by = (p) => site.pages.find((x) => x.path === p);

  // 2. The sections, as docs/README.md's headings over its tables make them.
  out.push(`sections: ${site.sections.map((x) => x.name).join(" · ")}`);
  const ext = site.sections.find((x) => x.name === "Extensions");
  out.push(`  Extensions: ${ext ? ext.pages.map((p) => by(p).title).join(", ") : "NO such section"}; under extensions: ${(by("extensions")?.kids ?? []).join(", ") || "NO pages"}`);

  // 3. The reading order follows the grouping: each section's pages, each with what hangs under it.
  const want = [];
  const follow = (p) => { want.push(p); for (const k of by(p).kids) follow(k); };
  for (const x of site.sections) x.pages.forEach(follow);
  const order = site.pages.map((p) => p.path);
  const chain = site.pages.every((p, i) => i + 1 === site.pages.length || p.next === site.pages[i + 1].path);
  out.push(`reading order is the sections' order: ${yes(want.join() === order.join())}; each page's next is the one after it: ${yes(chain)}`);
  // The last page of one section turns to the first of the next.
  const media = site.sections.find((x) => x.name === "Media and drawing");
  const lastOfMedia = media.pages[media.pages.length - 1];
  await go("/" + lastOfMedia);
  await settled(lastOfMedia);
  await q(`document.querySelector('.turn-next').click()`);
  await settled("extensions");
  out.push(`  "Next" at the end of Media and drawing goes to ${await route()} (${await q(`document.querySelector('#crumb')?.textContent`)})`);

  // 4. An extension's page: its README, with its link to the docs' page made the site's own.
  await go("/extensions/usage");
  await settled("extensions/usage");
  const extTitle = await q(`document.querySelector('.doc-page h1')?.textContent`);
  const link = await q(`[...document.querySelectorAll('.doc-page .hk-md a')].map(a => a.getAttribute('href')).find(h => h.includes('usage') && !h.includes('extensions')) ?? '(none)'`);
  const under = await q(`document.querySelector('#nav .nav-link[data-on="1"]')?.closest('.nav-section')?.querySelector('*')?.textContent?.trim() ?? '?'`);
  await q(`[...document.querySelectorAll('.doc-page .hk-md a')].find(a => a.getAttribute('href') == ${s(link)}).click()`);
  await settled("usage");
  out.push(`extensions/usage: "${extTitle}", in the side list under "${under}"; its link ${link} opens ${await route()}`);

  // 5. Search finds the new words, in the pages that are about them.
  for (const [words, page_] of [["usage", "usage"], ["shortcut", "events"], ["rule", "back-end"], ["googleMay", "google"], ["try again", "markup"]]) {
    await q(`document.querySelector('#palette')?.open || document.querySelector('#search').click()`);
    await wait(`document.querySelector('#palette')?.open === true`);
    await wait(`!document.querySelector('#palette-hint')?.textContent.includes('Reading')`, 200);
    await q(`(()=>{const e=document.querySelector('#palette-input');e.focus();e.value='';e.dispatchEvent(new Event('input',{bubbles:true}))})()`);
    await page.sleep(60);
    await q(`(()=>{const e=document.querySelector('#palette-input');e.value=${s(words)};e.dispatchEvent(new Event('input',{bubbles:true}))})()`);
    await wait(`document.querySelectorAll('.hit').length > 0`);
    // (A hit is a section of a page, "where" its page; or a page's opening, "where" its section.)
    const hits = await q(`[...document.querySelectorAll('.hit')].slice(0, 5).map(h => [h.querySelector('.hit-title').textContent.trim(), h.querySelector('.hit-where').textContent.trim()])`);
    const title = by(page_).title;
    const ok = hits.some(([t, w]) => w === title || (t === title && w === by(page_).section));
    out.push(`search "${words}": ${ok ? `"${title}" among the first five` : "NO, the first five are " + hits.map(([t, w]) => `${t} @ ${w}`).join(", ")}`);
  }
  await q(`document.querySelector('#palette').close()`);
  await page.sleep(100);

  // 6. An example of the card runs in its frame.
  await go("/card");
  await settled("card");
  await q(`document.querySelector('.ex-run').click()`);
  await wait(`!!document.querySelector('.ex-frame[src]')`);
  const src = await q(`document.querySelector('.ex-frame')?.getAttribute('src') ?? ''`);
  const served = await q(`fetch(${s(src)}).then(r => r.ok && r.headers.get('content-type').includes('html')).catch(() => false)`);
  out.push(`the card's first example runs: a frame of a page built with the docs: ${yes(src.startsWith("examples/") && served)}`);

  // 7. A page's Share button: with no share sheet (a desktop), the link is copied and a toast says so;
  // with one, it is handed the page's title, its blurb and its address.
  await go("/markup");
  await settled("markup");
  await q(`(()=>{Object.defineProperty(navigator,"share",{configurable:true,value:undefined});window.copied=[];Object.defineProperty(navigator,"clipboard",{configurable:true,value:{writeText:async t=>{window.copied.push(t)}}});return 1})()`);
  await q(`document.querySelector('#share-page').click()`);
  await wait(`window.copied.length > 0 && [...document.querySelectorAll('[popover] *')].some(e => e.textContent == 'Link copied')`);
  out.push(`Share, with no share sheet: copied ${await q(`window.copied[0]?.replace(location.origin, '') ?? 'NO'`)}, a toast: ${yes(await q(`[...document.querySelectorAll('[popover] *')].some(e => e.textContent == 'Link copied')`))}`);
  await q(`(()=>{window.handed=[];Object.defineProperty(navigator,"share",{configurable:true,value:async d=>{window.handed.push(d)}});return 1})()`);
  await q(`document.querySelector('#share-page').click()`);
  await wait(`window.handed.length > 0`);
  const handed = await q(`window.handed[0] ?? {}`);
  out.push(`  with one: "${handed.title}", ${handed.url?.replace(/^https?:\/\/[^/]+/, "")}, with words: ${yes(String(handed.text ?? "").length > 20)}`);
  const tags = await q(`fetch('/').then(r => r.text()).then(t => [...t.matchAll(/<meta property="(og:url|og:image|og:image:width)" content="([^"]*)">/g)].map(m => m[1] + " " + m[2]).join(", "))`);
  out.push(`what a link to the site shows: ${tags}`);

  // 8. Nothing logged as an error, nothing thrown.
  const errors = page.events.filter((e) => e.method === "Runtime.exceptionThrown" || (e.method === "Runtime.consoleAPICalled" && e.params.type === "error") || (e.method === "Log.entryAdded" && e.params.entry.level === "error"));
  out.push(`errors in the console: ${errors.length === 0 ? "none" : "NO, " + errors.length + ": " + errors.map((e) => JSON.stringify(e.params).slice(0, 120)).join(" | ")}`);
  return out;
};
