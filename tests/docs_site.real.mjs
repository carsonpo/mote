// The docs site (docs/site), driven as a reader would: every page, the list
// at the side, the outline, search, links, an example in its frame, the
// text for agents, a phone's width, dark. One line per check.
//
// It is assumed built and served (docs/site/build.sh, then one of):
//   mote serve docs/site/dist --port 5540
//   MOTE_DOCS_RUN=1 MOTE_BIN=$PWD/compiler/target/debug/mote MOTE_DATA=/tmp/mote-docs \
//     bun docs/site/dist/server/main.js --port 5540        (also checks editing an example)
//   node tests/real.mjs http://localhost:5540/ tests/docs_site.real.mjs
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, n = 160) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); return q(js); };
  const s = (v) => JSON.stringify(v);
  const go = async (to) => { await q(`(history.pushState({}, "", ${s(to)}), dispatchEvent(new PopStateEvent("popstate", {state: {}})), 1)`); await page.sleep(60); };
  const settled = (path) => wait(`!!document.querySelector('.doc-page[data-page=${s(path)}]') && !document.querySelector('.hk-md[data-busy]') && (!!document.querySelector('.doc-page .hk-md > *') || !document.querySelector('.doc-page .hk-md'))`);
  const text = (sel) => q(`document.querySelector(${s(sel)})?.textContent ?? '(none)'`);
  const type = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${s(sel)});e.focus();e.value=${s(v)};e.dispatchEvent(new Event('input',{bubbles:true}))})()`); await page.sleep(80); };
  const key = (sel, k) => q(`document.querySelector(${s(sel)}).dispatchEvent(new KeyboardEvent('keydown',{key:${s(k)},bubbles:true}))`);
  const route = () => q(`decodeURI(location.pathname)`);
  const yes = (ok) => (ok ? "yes" : "NO");

  await page.size(1440, 900);
  await wait(`!!document.querySelector('.doc-page') && document.querySelectorAll('#nav .nav-link').length > 0`);
  const site = await q(`fetch('pages.json').then(r => r.json()).then(s => ({mote: s.mote, root: s.root, sections: s.sections, pages: s.pages.map(p => ({path: p.path, title: p.title, md: p.md, parent: p.parent, headings: p.headings, examples: p.parts.filter(x => x.k == 'ex').map(x => ({id: x.id, built: x.built})), links: p.parts.filter(x => x.k == 'md').flatMap(x => [...x.text.matchAll(/\\]\\((#\\/[^)\\s]*)/g)].map(m => m[1]))}))}))`);

  const heads = site.pages.reduce((n, p) => n + p.headings.length, 0);
  const exs = site.pages.reduce((n, p) => n + p.examples.length, 0);
  const tops = site.sections.reduce((n, x) => n + x.pages.length, 0);
  const target = site.pages.find((p) => p.parent === "" && p.path !== "" && p.headings.filter((h) => h.level === 2).length >= 3) ?? site.pages.find((p) => p.path !== "");
  const other = site.pages.find((p) => p.parent === "" && p.path !== "" && p.path !== target.path);
  const wanted = target.headings.filter((h) => h.level === 2 || h.level === 3);
  const third = wanted[Math.min(2, wanted.length - 1)];
  const count = new Map();
  for (const p of site.pages) for (const h of p.headings) count.set(h.title.toLowerCase(), (count.get(h.title.toLowerCase()) ?? 0) + 1);
  let known = null;
  for (const p of site.pages) {
    known = p.headings.find((h) => h.level === 2 && /^[A-Za-z]+( [A-Za-z]+){1,3}$/.test(h.title) && count.get(h.title.toLowerCase()) === 1 && !site.pages.some((x) => x.title.toLowerCase() === h.title.toLowerCase()));
    if (known) { known = { page: p, h: known }; break; }
  }
  const got = async (url) => q(`fetch(${s(url)}).then(async r => ({status: r.status, type: r.headers.get('content-type'), text: await r.text()}))`);
  // A check that throws says so on its own line, and the rest go on.
  const step = async (n, f) => { try { await f(); } catch (e) { out.push(`${n}. THREW: ${String(e.message).split("\n")[0]}`); } };

  // 1. Every page.
  await step(1, async () => {
    let opened = 0;
    const wrong = [];
    for (const p of site.pages) {
      await go("/" + p.path);
      const ok = await settled(p.path);
      const shown = await q(`(()=>{const a=document.querySelector('.doc-page');return {heads:a?a.querySelectorAll('[data-head]').length:-1, crumb:document.querySelector('#crumb')?.textContent, ex:a?a.querySelectorAll('.ex').length:-1, md:document.querySelector('#open-md')?.getAttribute('href')}})()`);
      if (ok && shown.heads === p.headings.length && shown.crumb === p.title && shown.ex === p.examples.length && shown.md === p.md) opened++;
      else wrong.push(`${p.path || "/"} (${shown.heads}/${p.headings.length} headings, ${shown.ex}/${p.examples.length} examples, "${shown.crumb}")`);
    }
    out.push(`1. every page opens with its title, headings and examples: ${opened} of ${site.pages.length} (${heads} headings, ${exs} examples that run)${wrong.length ? "; WRONG: " + wrong.join("; ") : ""}`);
  });

  // 2. The list at the side: every page the map names, and a press goes there.
  await step(2, async () => {
    await go("/" + target.path);
    await settled(target.path);
    const listed = await q(`[...document.querySelectorAll('#nav .nav-link')].length`);
    const kids = site.pages.find((p) => p.path === target.path).parent === "" ? (await q(`document.querySelectorAll('#nav .nav-kids .nav-link').length`)) : 0;
    await q(`[...document.querySelectorAll('#nav .nav-link')].find(a => a.getAttribute('href') == ${s("/" + other.path)}).click()`);
    await settled(other.path);
    out.push(`2. the sidebar lists the map's pages (${listed - kids} of ${tops}, in ${site.sections.length} sections); a press on "${other.title}" goes to ${await route()}, marked: ${yes((await q(`document.querySelector('#nav .nav-link[data-on="1"]')?.textContent`)) === other.title)}`);
  });

  // 3. The outline: the page's headings, and it follows the scroll.
  await step(3, async () => {
    await go("/" + target.path);
    await settled(target.path);
    const lines = await q(`document.querySelectorAll('#aside .outline-link').length`);
    await q(`[...document.querySelectorAll('#aside .outline-link')].find(a => a.getAttribute('href').endsWith(${s("/" + third.id)})).click()`);
    await wait(`document.querySelector('#aside .outline-link[data-on="1"]')?.textContent == ${s(third.title)}`, 60);
    await wait(`(()=>{const h=[...document.querySelectorAll('[data-head]')].find(x=>x.dataset.head==${s(third.id)});const y=h.getBoundingClientRect().top;return y>=0&&y<200})()`, 60);
    await page.sleep(200);
    const at = await route();
    const marked = await text('#aside .outline-link[data-on="1"]');
    const near = await q(`(()=>{const h=[...document.querySelectorAll('[data-head]')].find(x=>x.dataset.head==${s(third.id)});return Math.round(h.getBoundingClientRect().top)})()`);
    await q(`document.querySelector('#scroller').scrollTo(0, 1e7)`);
    await page.sleep(300);
    const last = await text('#aside .outline-link[data-on="1"]');
    out.push(`3. the outline has the page's headings (${lines} of ${wanted.length}); a press on "${third.title}" goes to ${at}, the heading ${near >= 0 && near < 200 ? "at the top" : "NOT at the top (" + near + ")"}, marked "${marked}"; scrolled to the end it marks "${last}" (the last is "${wanted[wanted.length - 1].title}")`);
  });

  // 4. A heading's own address, opened cold.
  await step(4, async () => {
    await go("/");
    await page.sleep(150);
    await go(`/${target.path}/${third.id}`);
    await settled(target.path);
    await wait(`(()=>{const h=[...document.querySelectorAll('[data-head]')].find(x=>x.dataset.head==${s(third.id)});return h && h.getBoundingClientRect().top < 200 && h.getBoundingClientRect().top >= 0})()`, 80);
    out.push(`4. /${target.path}/${third.id} opened from elsewhere lands on its heading: ${yes(await q(`(()=>{const h=[...document.querySelectorAll('[data-head]')].find(x=>x.dataset.head==${s(third.id)});const y=h.getBoundingClientRect().top;return y>=0&&y<200})()`))}`);
  });

  // 5. Search: a heading that only one section has ranks that section first.
  await step(5, async () => {
    await key("#root", "/");
    await wait(`document.querySelector('#palette')?.open === true`);
    await wait(`!document.querySelector('#palette-hint')?.textContent.includes('Reading')`, 200);
    const hint = await text("#palette-hint");
    await type("#palette-input", known.h.title);
    await wait(`document.querySelectorAll('.hit').length > 0`);
    const first = await q(`(()=>{const h=document.querySelector('.hit');return {title:h.querySelector('.hit-title').textContent, where:h.querySelector('.hit-where').textContent, marks:h.querySelectorAll('mark').length, n:document.querySelectorAll('.hit').length}})()`);
    await key("#palette-input", "ArrowDown");
    await key("#palette-input", "ArrowUp");
    await key("#palette-input", "Enter");
    await wait(`document.querySelector('#palette')?.open !== true`);
    await settled(known.page.path);
    out.push(`5. search (opened with /, "${hint.split(",")[0]}"): "${known.h.title}" gives ${first.n} sections, first "${first.title}" in "${first.where}" (${first.title === known.h.title && first.where === known.page.title ? "the right one" : "WRONG, wanted " + known.page.title}), ${first.marks} words marked; Enter goes to ${await route()}`);
    // (⌘K on Apple's machines, Ctrl+K elsewhere: both are sent, one is heard.)
    await q(`(()=>{const r=document.querySelector('#root');r.focus();const mac=/Mac|iP(hone|ad|od)/.test(navigator.platform||navigator.userAgent);r.dispatchEvent(new KeyboardEvent('keydown',{key:'k',bubbles:true,cancelable:true,metaKey:mac,ctrlKey:!mac}))})()`);
    const byChord = await wait(`document.querySelector('#palette')?.open === true`, 20);
    if (!byChord) await key("#root", "/");
    await wait(`document.querySelector('#palette')?.open === true`);
    await type("#palette-input", "zzqqxx");
    await wait(`!!document.querySelector('#palette-empty')`, 60);
    const partial = known.h.title.split(" ")[0].slice(0, 3);
    await type("#palette-input", partial);
    await wait(`document.querySelectorAll('.hit').length > 0`, 60);
    out.push(`   ⌘K opens it again: ${yes(byChord)}; nothing for "zzqqxx": ${yes(await q(`!!document.querySelector('#palette-empty') || document.querySelectorAll('.hit').length > 0`))}; the start of a word ("${partial}") finds ${await q(`document.querySelectorAll('.hit').length`)} as it is typed`);
    await q(`document.querySelector('#palette').close()`);
    await page.sleep(100);
  });

  // 6. A link between pages goes where it says.
  await step(6, async () => {
    let from = null;
    for (const p of site.pages) {
      const l = p.links.find((x) => !x.startsWith("/missing/") && !x.startsWith("/file/") && decodeURI(x) !== "/" + p.path && !decodeURI(x).startsWith(`/${p.path || "index"}/`));
      if (l) { from = { page: p, link: l }; break; }
    }
    if (from) {
      await go("/" + from.page.path);
      await settled(from.page.path);
      await q(`[...document.querySelectorAll('.doc-page .hk-md a')].find(a => a.getAttribute('href') == ${s(from.link)}).click()`);
      await page.sleep(400);
      const landed = await q(`document.querySelector('.doc-page')?.dataset.page ?? '(no page)'`);
      const want = decodeURI(from.link).slice(2);
      out.push(`6. a link in ${from.page.md} to ${decodeURI(from.link)} goes to ${await route()}: the page shown is "${landed || "/"}" (${want === landed || want.startsWith(landed + "/") || (landed === "" && (want === "" || want.startsWith("index"))) ? "right" : "WRONG"})`);
    } else out.push("6. no page links to another yet");
    const broken = site.pages.flatMap((p) => p.links.filter((x) => x.startsWith("/missing/")).map((x) => ({ p, x })));
    if (broken.length > 0) {
      await go("/" + broken[0].p.path);
      await settled(broken[0].p.path);
      const says = await q(`(()=>{const a=[...document.querySelectorAll('.doc-page .hk-md a')].find(a => a.getAttribute('href') == ${s(broken[0].x)});return a ? a.parentElement.textContent.includes('(broken link)') : false})()`);
      out.push(`   ${broken.length} links lead to no file; the first, in ${broken[0].p.md}, is shown as broken: ${yes(says)}`);
    } else out.push("   no link leads to a missing file");
  });

  // 7. An address with no page says so and looks for the words.
  await step(7, async () => {
    await go("/no-such/" + known.h.title.toLowerCase().replace(/ /g, "-"));
    await wait(`!!document.querySelector('.doc-lost')`);
    await wait(`!!document.querySelector('#lost-hits .lost-hit')`, 80);
    out.push(`7. an address with no page: "${await text(".doc-lost h1")}", and the nearest it has: "${await q(`document.querySelector('#lost-hits .hit-title')?.textContent ?? '(nothing)'`)}"`);
  });

  // 8. An example runs in its frame (the site's own page always has one).
  await step(8, async () => {
    await go("/site/about");
    await settled("site/about");
    const before = page.events.length;
    const origin = await q("location.origin");
    await q(`document.querySelector('.ex-run').click()`);
    await wait(`!!document.querySelector('.ex-frame[src]')`);
    const frame = await q(`(()=>{const f=document.querySelector('.ex-frame');let reach='no';try{reach=f.contentDocument?'YES':'no'}catch(e){reach='no'};return {sandbox:f.getAttribute('sandbox'), src:f.getAttribute('src'), reach}})()`);
    let inside = "(the frame could not be reached by the debugger)";
    for (let i = 0; i < 60 && inside.startsWith("("); i++) {
      await page.sleep(100);
      const made = page.events.slice(before).filter((e) => e.method === "Runtime.executionContextCreated" && e.params.context.origin !== origin);
      for (const c of made.reverse()) {
        const ask = (expression) => page.send("Runtime.evaluate", { contextId: c.params.context.id, returnByValue: true, expression }).then((r) => r.result?.result?.value);
      if (!(await ask(`(()=>{const b=document.querySelector('#more');if(!b)return false;b.click();b.click();return true})()`))) continue;
      await page.sleep(150);
      const v = await ask(`document.querySelector('#n').textContent+', "'+(document.querySelector('#doubled')?.textContent??'')+'"; storage in the frame '+(()=>{try{localStorage.setItem('k','v');return localStorage.getItem('k')=='v'?'works':'is broken'}catch(e){return 'is refused'}})()`);
        if (v) { inside = v; break; }
      }
    }
    out.push(`8. Run on the site's own example: a frame (sandbox="${frame.sandbox}", ${frame.src?.startsWith("examples/") ? "a page built with the docs" : frame.src}, this page can reach into it: ${frame.reach}); inside, + pressed twice shows: ${inside}`);
    const builtOk = await q(`Promise.all(${s(site.pages.flatMap((p) => p.examples.map((e) => e.built)).filter(Boolean))}.map(u => fetch(u).then(r => r.ok && r.headers.get('content-type').includes('html')))).then(a => a.filter(Boolean).length)`);
    out.push(`   every example's built page is served: ${builtOk} of ${exs}${site.pages.flatMap((p) => p.examples).some((e) => !e.built) ? " (some did not compile: see build.sh --check)" : ""}`);
  });

  // 9. With the back end: edit, the compiler's complaint on its line, mend, run again.
  await step(9, async () => {
    const live = await q(`fetch('rpc/runnable',{method:'POST',headers:{'content-type':'application/json'},body:'[]'}).then(r=>r.ok?r.json():{v:false}).then(j=>j.v===true).catch(()=>false)`);
    if (live) {
      await wait(`!!document.querySelector('.ex-edit')`);
      await q(`document.querySelector('.ex-edit').click()`);
      await wait(`!!document.querySelector('.ex-editor textarea')`);
      const edit = (a, b) => q(`(()=>{const t=document.querySelector('.ex-editor textarea');t.focus();t.value=t.value.replace(${s(a)},${s(b)});t.dispatchEvent(new Event('input',{bubbles:true}))})()`);
      await edit("state n = 0", "state n = zero");
      await page.sleep(150);
      await q(`document.querySelector('.ex-run').click()`);
      await wait(`!!document.querySelector('.ex-problem')`, 300);
      const complaint = await q(`(()=>{const p=document.querySelector('.ex-problem');return p ? p.querySelector('.ex-problem-at').textContent+': '+p.querySelector('.ex-problem-what').textContent+' (shown on: '+p.querySelector('pre').textContent.trim()+')' : '(none)'})()`);
      await edit("state n = zero", "state n = 40");
      await page.sleep(150);
      const mark = page.events.length;
      await q(`document.querySelector('.ex-run').click()`);
      await wait(`!!document.querySelector('.ex-frame[srcdoc]')`, 300);
      let ran = "(not reached)";
      for (let i = 0; i < 60 && ran.startsWith("("); i++) {
        await page.sleep(100);
        for (const c of page.events.slice(mark).filter((e) => e.method === "Runtime.executionContextCreated").reverse()) {
          const r = await page.send("Runtime.evaluate", { contextId: c.params.context.id, returnByValue: true, expression: `document.querySelector('#n')?.textContent ?? ''` });
          if (r.result?.result?.value) { ran = r.result.result.value; break; }
        }
      }
      out.push(`9. with the back end: edited to \`state n = zero\`, Run again says ${complaint}; mended to 40, it runs and shows ${ran}; ${await text(".ex-what")}`);
      const refused = await q(`fetch('rpc/compile',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(['use "../../secret.mote"\\ntext "x"\\n'])}).then(r=>r.json()).then(j=>j.e ?? 'NOT REFUSED')`);
      out.push(`   a source that names another file is refused: ${refused}`);
    } else {
      const off = await q(`!document.querySelector('.ex-edit')`);
      out.push(`9. no back end here (or MOTE_DOCS_RUN is not 1): examples run as built, and Edit is not offered: ${yes(off)}`);
    }
  });

  // 10. For agents: the same docs as text.
  await step(10, async () => {
    const llms = await got("llms.txt");
    const full = await got("llms-full.txt");
    const md = await got(target.md);
    const perPage = (llms.text.match(/^\s*- \[/gm) ?? []).length;
    out.push(`10. llms.txt: ${llms.status} ${llms.type.split(";")[0]}, "${llms.text.split("\n")[0]}", a line for each page: ${perPage} of ${site.pages.length}; then how to drive the site itself: ${llms.text.includes("## This site as a program") ? "yes" : "no (build.sh adds it to a built site)"}`);
    out.push(`    llms-full.txt: ${full.status}, ${(full.text.match(/^<page /gm) ?? []).length} pages in one file, ${Math.round(full.text.length / 1024)} KB; ${target.md}: ${md.status} ${md.type.split(";")[0]}, starts "${md.text.split("\n")[0]}"`);
    await page.send("Browser.grantPermissions", { permissions: ["clipboardReadWrite", "clipboardSanitizedWrite"] });
    await go("/" + target.path);
    await settled(target.path);
    await page.click("#copy-md");
    await wait(`document.querySelector('#copy-md').textContent.includes('Copied')`, 60);
    const clip = await q(`navigator.clipboard.readText().catch(e => '(the clipboard cannot be read here)')`);
    out.push(`    "Copy page as Markdown": the button says "${(await text("#copy-md")).trim()}"; the clipboard holds ${clip === md.text ? "the page's Markdown, whole" : clip.startsWith("(") ? clip : "SOMETHING ELSE: " + clip.slice(0, 40)}`);
    out.push(`    the version line: "${await text("#nav .version")}"; edit this page: ${await text("#source-file")}`);
  });

  // 11. A phone's width: the list is a sheet.
  await step(11, async () => {
    await page.size(390, 844);
    await page.sleep(250);
    const hidden = await q(`getComputedStyle(document.querySelector('#nav')).display == 'none'`);
    const fits = await q(`document.querySelector('#scroller').scrollWidth <= 390 && document.querySelector('.doc-page').getBoundingClientRect().width <= 390`);
    await q(`document.querySelector('#menu').click()`);
    await wait(`document.querySelector('#nav-sheet')?.open === true`);
    const inSheet = await q(`document.querySelectorAll('#nav-sheet .nav-link').length`);
    await q(`[...document.querySelectorAll('#nav-sheet .nav-link')].find(a => a.getAttribute('href') == ${s("/" + other.path)}).click()`);
    await wait(`document.querySelector('#nav-sheet') && document.querySelector('#nav-sheet').open !== true`);
    await settled(other.path);
    const went = await route();
    await go("/" + target.path);
    await settled(target.path);
    await q(`document.querySelector('#outline-open')?.click()`);
    await page.sleep(200);
    const pop = await q(`document.querySelectorAll('#outline-panel .outline-link').length`);
    if (process.env.SHOT) await page.shot(process.env.SHOT + "docs-phone.png");
    out.push(`11. at 390 wide: the sidebar is gone: ${yes(hidden)}, the page fits: ${yes(fits)}; the menu opens a sheet of ${inSheet} pages, a press goes to ${went} and closes it; "On this page" opens ${pop} headings of ${target.md}`);
    await page.size(1440, 900);
    await page.sleep(200);
  });

  // 12. Dark and light.
  await step(12, async () => {
    const paper = () => q(`getComputedStyle(document.querySelector('.doc-page')).backgroundColor`);
    const one = await paper();
    await q(`document.querySelector('#scheme').click()`);
    await page.sleep(200);
    const two = await paper();
    await q(`document.querySelector('#scheme').click()`);
    await page.sleep(100);
    if (process.env.SHOT) await page.shot(process.env.SHOT + "docs.png");
    out.push(`12. the scheme switch: the paper goes from ${one} to ${two}, and back to ${await paper()}`);
  });

  const threw = page.events.filter((e) => e.method === "Runtime.exceptionThrown").length;
  out.push(`13. nothing threw on the way: ${threw === 0 ? "yes" : "NO, " + threw}`);
  return out;
};
