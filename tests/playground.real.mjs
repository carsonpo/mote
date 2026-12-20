// The playground (examples/playground): every route opens with its demos,
// nothing throws, and one thing per battery, element and family is worked.
// One line per check; a line that ends "FAILED" is a failure.
//
//   mote dev examples/playground/app.mote --port 5320 &
//   node tests/real.mjs http://localhost:5320/ tests/playground.real.mjs
//
// With the back end (mote dev runs it) the Back end page is driven; on a
// static build the same line checks that it says there is none.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const S = (v) => JSON.stringify(v);
  const wait = async (js, n = 100) => { for (let i = 0; i < n; i++) { try { if (await q(js)) return true; } catch {} await page.sleep(100); } return false; };
  const go = async (r, ready = `document.querySelectorAll('.demo').length > 0`) => { await q(`(history.pushState({}, "", ${JSON.stringify(r)}), dispatchEvent(new PopStateEvent("popstate", {state: {}})), 1)`); await page.sleep(250); await wait(`document.querySelector('#crumb') && ${ready}`); await page.sleep(350); };
  const txt = (sel) => q(`(document.querySelector(${S(sel)})?.textContent ?? '(none)').trim()`);
  const count = (sel) => q(`document.querySelectorAll(${S(sel)}).length`);
  const click = async (sel) => { await q(`document.querySelector(${S(sel)}).click()`); await page.sleep(150); };
  const real = async (sel) => { await q(`document.querySelector(${S(sel)}).scrollIntoView({block: 'center'})`); await page.sleep(200); await page.click(sel); await page.sleep(150); };
  const set = async (sel, v) => { await q(`(() => { const e = document.querySelector(${S(sel)}); e.focus(); e.value = ${S(v)}; e.dispatchEvent(new Event('input', {bubbles: true})); e.dispatchEvent(new Event('change', {bubbles: true})); })()`); await page.sleep(150); };
  const check = async (name, fn) => { let r; try { r = await fn(); } catch (e) { r = [false, 'threw ' + String(e.message || e).split('\n')[0]]; } out.push(`${name}: ${r[1]}${r[0] ? '' : '  FAILED'}`); };
  const is = (got, want) => [got === want, got];
  const has = (got, want) => [String(got).includes(want), String(got).includes(want) ? want : got];
  const like = (got, re, say) => [re.test(String(got)), re.test(String(got)) && say ? say : got];

  await page.size(1280, 900);
  await wait(`document.querySelectorAll('#nav .nav-link').length > 40`);

  // ---- every route, against the inventory the About page counts from the registry
  await go('/about');
  const want = await q(`Object.fromEntries([...document.querySelectorAll('.about-row')].map(r => [r.children[0].textContent.trim(), Number(r.children[2].textContent)]))`);
  const routes = await q(`[...document.querySelectorAll('#nav .nav-link')].map(a => [a.getAttribute('href').replace(/^#/, ''), a.textContent.trim()])`);
  let pagesOk = 0, demos = 0; const wrong = [];
  for (const [r, title] of routes) {
    await go(r);
    await page.sleep(500);
    const got = await q(`(() => { const ds = [...document.querySelectorAll('#scroller .demo')]; const ids = ds.map(d => d.id); return {n: ds.length, dup: ids.filter((x, i) => ids.indexOf(x) != i).length, nosrc: ds.filter(d => !d.querySelector('.demo-src')).length, crumb: document.querySelector('#crumb').textContent.trim()}; })()`);
    demos += got.n;
    if (got.n > 0 && got.n === want[title] && got.dup === 0 && got.nosrc === 0 && got.crumb === title) pagesOk++;
    else wrong.push(`${r} shows ${got.n} of ${want[title]} demos, ${got.dup} twice, ${got.nosrc} without source`);
  }
  out.push(`routes: ${pagesOk} of ${routes.length} pages open with every demo the registry lists, each with its source${wrong.length ? ' — ' + wrong.join('; ') + '  FAILED' : ''}`);
  out.push(`demos: ${demos > 450 ? 'over 450' : demos + '  FAILED'} on the pages`);
  await check('no such page', async () => { await go('/nowhere', `!!document.querySelector('.page-title')`); return is(await txt('.page-title'), 'Nothing here'); });

  // ---- the shell
  await go('/');
  await check('start: the counter', async () => { await click('#start-plus'); await click('#start-plus'); return is(await txt('#start-n') + ' / ' + await txt('#start-double'), '2 / doubled: 4'); });
  await check('start: a demo shows its source', async () => { await click('#start-counter .demo-src'); await wait(`!!document.querySelector('#start-counter .demo-source')`); return has(await txt('#start-counter .demo-source'), 'state n = 0 persist'); });
  await check('palette: the search battery finds a demo by name', async () => {
    await q(`document.querySelector('#root').focus()`); await page.key('/'); await wait(`!!document.querySelector('#palette[open]')`);
    await set('#palette-input', 'argon2id'); await wait(`document.querySelectorAll('.pal-title').length > 0`);
    const first = await txt('.pal-row .pal-sub');
    await q(`document.querySelector('#palette-input').dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', bubbles: true}))`);
    await wait(`location.pathname == '/batteries/crypto'`);
    return is(first + ' -> ' + await q(`location.pathname`), 'Crypto & bytes -> /batteries/crypto');
  });
  await check('palette: mod+k opens it from anywhere, a shortcut line', async () => {
    // (After the palette's own jump to a page: wait for it to close and the page to settle, with the caret in no field.)
    await wait(`!document.querySelector('#palette[open]') && document.querySelectorAll('#scroller .demo').length > 0`, 30); await page.sleep(400);
    await q(`document.activeElement?.blur()`); await page.key('Mod+k'); await wait(`!!document.querySelector('#palette[open]')`, 30);
    const open = await q(`!!document.querySelector('#palette[open]')`); await page.key('Escape'); await wait(`!document.querySelector('#palette[open]')`, 30);
    return is(`open ${open}, then closed ${await q(`!document.querySelector('#palette[open]')`)}`, 'open true, then closed true');
  });
  await check('accent: a swatch re-tints the roles', async () => { await click('.swatch[data-name="teal"]'); await wait(`getComputedStyle(document.querySelector('#scroller')).getPropertyValue('--accent').trim() != '#6d5efc'`); const v = await q(`getComputedStyle(document.querySelector('#scroller')).getPropertyValue('--accent').trim()`); await click('.swatch[data-name="violet"]'); await page.sleep(300); return like(v, /^#(0d9488|14a89a)$/, 'teal'); });
  await check('scheme: dark, then back', async () => { await q(`[...document.querySelectorAll('.scheme-opt')].find(b => b.textContent.trim() == 'dark').click()`); await page.sleep(200); const d = await q(`getComputedStyle(document.documentElement).colorScheme`); await q(`[...document.querySelectorAll('.scheme-opt')].find(b => b.textContent.trim() == 'light').click()`); await page.sleep(200); return is(d + ' -> ' + await q(`getComputedStyle(document.documentElement).colorScheme`), 'dark -> light'); });
  await check('phone: the sidebar gives way to a sheet', async () => { await page.size(390, 800); await page.sleep(400); const hidden = await q(`getComputedStyle(document.querySelector('#nav')).display`); await click('#menu'); await wait(`!!document.querySelector('#nav-sheet[open]')`); const open = await q(`!!document.querySelector('#nav-sheet[open]')`); await q(`document.querySelector('#nav-sheet').close()`); await page.size(1280, 900); await page.sleep(400); return is(`${hidden}, sheet open ${open}`, 'none, sheet open true'); });

  // ---- batteries
  await go('/batteries/sql', `document.querySelectorAll('#sql-rows tr').length > 0`);
  await check('sql: a query returns rows', async () => { const a = await count('#sql-rows tr'); await click('#sql-preset-all'); await wait(`document.querySelectorAll('#sql-rows tr').length == 38`); return is(`${a}, then ${await count('#sql-rows tr')}`, '5, then 38'); });
  await check('sql: a failing batch changes nothing', async () => { await click('#sql-batch-bad'); await wait(`document.querySelector('#sql-batch-said').textContent.includes('UNIQUE')`); return is((await txt('#sql-batch-before .stat-value')) === (await txt('#sql-batch-after .stat-value')) ? 'unchanged' : 'changed', 'unchanged'); });
  await go('/batteries/storage');
  await check('db: a key is kept', async () => { await click('#storage-db-set'); await wait(`document.querySelector('#storage-db-count').textContent.trim() == '1 key'`); return is(await txt('#storage-db-count'), '1 key'); });
  await check('store: set and read back', async () => { await click('#storage-store-set'); await page.sleep(200); return is(await txt('#storage-store-out'), 'kept by store.set'); });
  await check('fs: a private file is written', async () => { await wait(`document.querySelectorAll('.storage-file').length == 2`); await click('#storage-fs-new'); await wait(`document.querySelectorAll('.storage-file').length == 3`); return is(`${await count('.storage-file')} files, open ${await txt('#storage-fs-open-name')}`, '3 files, open notes.txt'); });
  await check('db.persisted and db.room: whether it is kept, and how much fits', async () => { await wait(`!document.querySelector('#storage-room-left .stat-value').textContent.includes('…')`); const v = await q(`[...document.querySelectorAll('#storage-persisted .stat-value, #storage-room-used .stat-value, #storage-room-left .stat-value')].map(e => e.textContent.trim())`); return like(v.join(' · '), /^(true|false) · [\d.]+ (B|KB|MB|GB) · [\d.]+ (B|KB|MB|GB)$/, 'a bool, bytes used, bytes left'); });
  await go('/batteries/net', `document.querySelectorAll('#net-resource-rows tr').length > 0`);
  await check('net: a resource loads, and net.get on a press', async () => { const a = await count('#net-resource-rows tr'); await click('#net-get-button'); await wait(`document.querySelectorAll('#net-get-rows tr').length == 8`); return is(`${a} and ${await count('#net-get-rows tr')} rows`, '8 and 8 rows'); });
  await check('net: a failure is handled', async () => { await click('#net-post'); await wait(`!!document.querySelector('.net-log-said')`); return like(await txt('.net-log-said'), /^failed:/); });
  await go('/batteries/crypto');
  await check('crypto.hash: 64 hex digits, and the known one for abc', async () => { await wait(`/^[0-9a-f]{64}$/.test(document.querySelector('#crypto-hash-out').textContent.trim())`); await set('#crypto-hash-in', 'abc'); await wait(`document.querySelector('#crypto-hash-out').textContent.trim().startsWith('ba7816bf')`); return is(await txt('#crypto-hash-out'), 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'); });
  await check('crypto.argon2id: the defaults', async () => { await click('#crypto-argon-go'); await wait(`!!document.querySelector('#crypto-argon-ms')`, 300); return is(await txt('#crypto-argon-out'), 'ccfc355028630e47f2e218e0ed6dd687994d71661537c5f85be51a681bf9bf9c'); });
  await check('bytes: text as hex', async () => is(await txt('#crypto-bytes-hex'), '4d 6f 74 65 20 e2 86 92 20 62 79 74 65 73'));
  await go('/batteries/zip');
  await check('zip: gzip and deflate round-trip', async () => { await wait(`document.querySelector('#zip-gzip-back')?.textContent.includes('same text')`); return is(`${await txt('#zip-gzip-back')} / ${await txt('#zip-deflate-back')}`, 'back to the same text / back to the same text'); });
  await check('zip: packed, then unpacked', async () => { await click('#zip-pack-go'); await wait(`document.querySelectorAll('#zip-packed-list .zip-entry').length == 3`); await click('#zip-open-packed'); await wait(`document.querySelectorAll('#zip-open-list .zip-entry').length == 3`); return is(await txt('#zip-open-count'), '3 files'); });
  await go('/batteries/sheets');
  await check('tables: a CSV shown, then typed rows refused where they are wrong', async () => { await click('#sheets-sample'); await wait(`!!document.querySelector('#sheets-count')`); const shown = await txt('#sheets-count'); await click('#sheets-typed-go'); await wait(`!!document.querySelector('#sheets-typed-error')`); return is(`${shown}; ${await txt('#sheets-typed-error')}`, '5 rows; csv: row 4, column "qty": "four" is not a number'); });
  await go('/batteries/pdf');
  await check('pdf: an invoice made and read back', async () => { await click('#pdf-make'); await wait(`document.querySelector('#pdf-made-text')?.textContent.includes('Total')`); return has(await txt('#pdf-made-text'), 'Total: €40.50'); });
  await check('pdf: the invoice opened and read', async () => { await click('#pdf-read-made'); await wait(`document.querySelectorAll('#pdf-facts > *').length >= 4`); return is(await q(`[...document.querySelectorAll('#pdf-facts > *')].slice(0, 2).map(e => e.textContent).join('; ')`), '1 page, the first 595 by 842 points; PDF 1.7, "Invoice 42" by Mote playground'); });
  await check('pdf: a form filled and flattened', async () => { await click('#pdf-fill'); await wait(`!!document.querySelector('#pdf-filled-text')`); return is(`${await txt('#pdf-fields')} / ${await txt('#pdf-filled-text')}`, 'its fields: Name (text), Agree (check) / read back, flattened: Name · I agree · Ada Lovelace'); });
  await go('/batteries/time');
  await check('time: now() moves, and a stopwatch runs on every', async () => { const a = Number(await txt('#time-now-ms')); await click('#time-watch-toggle'); await page.sleep(1300); const b = Number(await txt('#time-now-ms')); const w = await txt('#time-watch'); return is(`${b > a ? 'later' : 'not later'}, ${w != '00:00.0' ? 'running' : 'still'}`, 'later, running'); });
  await go('/batteries/img', `!!document.querySelector('#img-out-size')`);
  await check('img: a picture resizes', async () => { await wait(`document.querySelector('#img-size .stat-value')?.textContent.trim() == '480 × 320'`); await set('#img-width', '200'); await wait(`document.querySelector('#img-out-size').textContent.trim() == '200 × 133'`); return is(`${await txt('#img-out-size')}, drawn ${await q(`document.querySelector('#img-after').naturalWidth`)} wide`, '200 × 133, drawn 200 wide'); });
  await check('img: a photo picked unread, decoded to fit', async () => { await q(`document.querySelector('#img-fit-pick').scrollIntoView({block: 'center'})`); await page.sleep(300); const asked = await page.setFiles('#img-fit-pick', [new URL('./pages/darkroom/public/photo.jpg', import.meta.url).pathname]); await wait(`!!document.querySelector('.img-fit-row .img-fit-after')`, 150); return is(`${asked ? 'chooser opened' : 'no chooser'}; ${await txt('.img-fit-row .img-fit-before .stat-value')} -> ${await txt('.img-fit-row .img-fit-after .stat-value')}`, 'chooser opened; 1600 × 1067 -> 800 × 534'); });
  await go('/batteries/scan', `!!document.querySelector('#scan-results .scan-text')`);
  await check('scan: a QR code, then a barcode', async () => { const a = await txt('#scan-results .scan-format'); await click('.scan-fixture[data-file="scan-ean13.png"]'); await wait(`document.querySelector('#scan-results .scan-text')?.textContent.trim() == '5901234123457'`); return is(`${a}, then ${await txt('#scan-results .scan-format')} ${await txt('#scan-results .scan-text')}`, 'qr_code, then ean_13 5901234123457'); });
  await go('/batteries/video', `document.querySelectorAll('#video-info .stat-value').length >= 5`);
  await check('vid: a clip opens', async () => is(await q(`[...document.querySelectorAll('#video-info .stat-value')].map(e => e.textContent.trim()).join(', ')`), '160 × 120, 1.50 s, 30, 45, yes'));
  await check('vid: a frame is a picture', async () => { await wait(`document.querySelector('#video-frame-picture')?.naturalWidth > 0`); return is(await q(`document.querySelector('#video-frame-picture').naturalWidth`), 480); });
  await go('/batteries/search');
  await check('search: the right document is first', async () => { await page.sleep(800); await set('#search-q', 'barcode'); await wait(`document.querySelector('#search-hits .search-hit')?.dataset.id == 'scan'`); const a = await q(`document.querySelector('#search-hits .search-hit')?.dataset.id`); await set('#search-q', 'pass'); await wait(`document.querySelector('#search-hits .search-hit')?.dataset.id == 'crypto'`); return is(`${a}, ${await q(`document.querySelector('#search-hits .search-hit')?.dataset.id`)}`, 'scan, crypto'); });
  await check('search: an index kept in an older format is made again on load, not refused', async () => { await q(`(async () => { const d = await (await navigator.storage.getDirectory()).getDirectoryHandle('playground', {create: true}); const w = await (await d.getFileHandle('search.index', {create: true})).createWritable(); await w.write(new Uint8Array([72, 83, 66, 49, 0, 0, 0, 0, 1, 0, 0, 0])); await w.close(); return 1; })()`); await click('#search-load'); await wait(`document.querySelector('#search-kept')?.textContent.includes('older format')`); const a = (await txt('#search-kept')).replace(/\(.*?\)/, '(…)'); await click('#search-load'); await wait(`document.querySelector('#search-kept')?.textContent.startsWith('Loaded')`); await set('#search-q', 'barcode'); await wait(`document.querySelector('#search-hits .search-hit')?.dataset.id == 'scan'`); return is(`${a} | ${(await txt('#search-kept')).replace(/[0-9.]+ KB/, '… KB')} | ${await q(`document.querySelector('#search-hits .search-hit')?.dataset.id`)}`, 'The kept index was of an older format: built again (…) and kept in fs in its place. | Loaded … KB from fs: no documents were read again. | scan'); });
  await go('/batteries/syntax', `document.querySelectorAll('.syntax-decl').length > 0`);
  await check('syntax: declarations found in a parse', async () => { await click('.syntax-lang[data-lang="python"]'); await wait(`[...document.querySelectorAll('.syntax-decl .syntax-name')].map(e => e.textContent.trim()).join(', ') == 'os, Shop, open, close, main'`); return is(`${await q(`[...document.querySelectorAll('.syntax-decl .syntax-name')].map(e => e.textContent.trim()).join(', ')`)}; ${await txt('#syntax-joined')}`, 'os, Shop, open, close, main; joined, they are the text'); });
  await go('/batteries/re');
  await check('re: matches, a replace, and a wrong pattern', async () => { const a = `${await txt('#re-count')} ${await txt('#re-test')}`; await click('.re-preset[data-name="Email"]'); await page.sleep(200); const b = await q(`[...document.querySelectorAll('.re-hit')].map(e => e.textContent.trim()).join(' ')`); await set('#re-pattern', '(\\d+'); await wait(`!!document.querySelector('#re-error')`); return is(`${a}; ${b}; ${(await txt('#re-error')).includes('a `(` that is never closed') ? 'refused' : 'accepted'}`, '3 true; ada@example.com grace.hopper@example.org; refused'); });
  await go('/batteries/notify');
  await check('notify: asked, and a toast', async () => { await click('#notify-toast-btn'); await page.sleep(200); await click('#notify-ask-btn'); await wait(`/allowed|refused/.test(document.querySelector('#notify-state').textContent)`); return like(`${await txt('#notify-toasts')}, ${await txt('#notify-state')}`, /^1 shown, (allowed|refused)$/, '1 shown, allowed or refused'); });
  await go('/batteries/share');
  await check('share: the tab says the route\'s title, and the sheet is handed it with the route\'s own path', async () => {
    await q(`(()=>{window.handed=[];Object.defineProperty(navigator,"share",{configurable:true,value:async d=>{window.handed.push(d)}});return 1})()`);
    await click('#share-page-btn'); await wait(`document.querySelector('#share-how').textContent == 'shared'`);
    const h = await q(`window.handed[0] ?? {}`);
    return is(`${await q('document.title')}; handed "${h.title}" at ${new URL(h.url ?? 'x:').pathname}`, 'Share · Mote playground; handed "Share · Mote playground" at /batteries/share');
  });
  await check('share: the back end answers the route\'s path with its own tags', async () => {
    const t = await q(`fetch('/batteries/share').then(r => r.text()).then(t => [...t.matchAll(/<title>([^<]*)|<meta property="(og:url|og:image)" content="([^"]*)">/g)].map(m => m[1] ?? m[2] + " " + m[3]).join(", "))`);
    return is(t, 'Share · Mote playground, og:url https://playground.motelang.com/batteries/share, og:image https://playground.motelang.com/og/batteries-share.png');
  });
  await go('/');
  await check('share: home has the app\'s own title again', async () => is(await q('document.title'), 'Mote playground'));

  // ---- elements
  await go('/elements/editor');
  await check('editor: a value set from outside', async () => { await click('#editor-outside'); await page.sleep(200); return is(await q(`document.querySelector('#editor-main-ed textarea').value`), 'let answer = 42;\n'); });
  await go('/elements/terminal');
  await check('terminal: a shell in Mote answers', async () => { await real('#terminal-sh'); await page.type('echo hi there'); await page.key('Enter'); await wait(`document.querySelector('#terminal-sh').hkScreen().some(r => r.trim() == 'hi there')`); return is(await txt('#terminal-sh-ran'), '1 run'); });
  await go('/elements/flow');
  await check('flow: a node is added', async () => { await click('#flow-add'); await page.sleep(200); return is(await txt('#flow-node-count'), '5 nodes'); });
  await go('/elements/boxes');
  await check('canvas boxes: a view, and a box added', async () => { await q(`[...document.querySelectorAll('.boxes-view')].find(b => b.textContent.trim() == 'plan').click()`); await page.sleep(200); const n = await count('.boxes-chip'); await click('#boxes-add'); await page.sleep(200); return is(`${await txt('#boxes-view-out')}, ${n} then ${await count('.boxes-chip')} boxes`, 'view="plan", 4 then 5 boxes'); });
  await go('/elements/paint');
  await check('paint: layers flattened to a picture', async () => { await click('#paint-flatten'); await wait(`document.querySelector('#paint-flat-out').textContent.includes('320')`); return has(await txt('#paint-flat-out'), 'an image 320 × 200, 256000 bytes of pixels'); });
  await go('/elements/surface');
  await check('surface: a press is drawn', async () => { await real('#surface-pointer-c'); return like(await txt('#surface-pointer-out'), /^pointerdown at \d+, \d+: 1 rings$/, 'pointerdown at x, y: 1 rings'); });
  await go('/elements/media', `!!document.querySelector('#media-info')`);
  await check('reel, image: a film and a picture from assets', async () => { await wait(`document.querySelector('#media-info').textContent.trim().startsWith('vid.open: 160')`); await wait(`document.querySelector('#media-dusk')?.naturalWidth == 960`); return is(`${(await txt('#media-info')).startsWith('vid.open: 160 × 120, 1.50 s, 30 fps, 45 frames') ? '160 × 120, 45 frames' : await txt('#media-info')}; ${await q(`document.querySelector('#media-dusk').naturalWidth`)} wide`, '160 × 120, 45 frames; 960 wide'); });
  await go('/elements/icons');
  await check('icons: the wall narrows as you type', async () => { const a = await txt('#icons-count'); await set('#icons-search', 'arrow'); await wait(`document.querySelector('#icons-count').textContent.trim() != ${S('420 shown')}`); return is(`${a}, then ${await txt('#icons-count')}`, '420 shown, then 8 shown'); });
  await go('/elements/primitives');
  await check('primitives: a dialog, and a prop written back', async () => { await click('#primitives-ask'); await page.sleep(200); const open = await q(`document.querySelector('#primitives-dialog-el').open`); await click('#primitives-delete'); await page.sleep(200); await click('#primitives-stepper .primitives-step-up'); await click('#primitives-stepper .primitives-step-up'); return is(`open ${open}, ${await txt('#primitives-answer')}; ${await txt('#primitives-props-out')}`, 'open true, deleted; qty = 6 · press was called 2 times'); });

  // ---- the kit
  await go('/components/buttons');
  await check('kit: a button', async () => { await click('#buttons-default'); await click('#buttons-default'); return is(await txt('#buttons-count'), '2 times · last: default'); });
  await go('/components/dialogs');
  await check('kit: a drawer that stays on the page', async () => { await wait(`!!document.querySelector('#dialogs-sheet-show')`); await click('#dialogs-sheet-show'); await page.sleep(400); const r = () => page.eval(`innerHeight - Math.round(document.querySelector('#dialogs-sheet').getBoundingClientRect().top)`); const peek = await r(); await page.click('#dialogs-sheet-head'); await page.sleep(600); const said = await txt('#dialogs-sheet-out'); const more = (await r()) > 200; await page.key('Escape'); await page.sleep(500); return is(`${peek}; ${said}, ${more}; ${await txt('#dialogs-sheet-out')}`, '72; open: true · snap: 1, true; open: false · snap: 0'); });
  await go('/components/surfaces');
  await check('kit: a carousel set, and its slides changed', async () => { await wait(`!!document.querySelector('#surfaces-cars-before')`); await page.sleep(300); await click('#surfaces-cars-before'); await page.sleep(400); const one = await txt('#surfaces-cars-at'); await click('#surfaces-cars-gone'); await page.sleep(400); return is(`${one} / ${await txt('#surfaces-cars-at')}`, 'Slide 3 of 4; pressed nothing yet / Slide 3 of 3; pressed nothing yet'); });
  await check('kit: the carousel follows a finger', async () => { const a = await txt('#surfaces-cars-at'); await q(`document.querySelector('#surfaces-cars').scrollIntoView({block: 'center'})`); await page.sleep(300); await page.touch([{ at: '#surfaces-cars', from: [-120, 0], by: [240, 0], ms: 160, steps: 8 }]); await page.sleep(800); return is(`${a.split(';')[0]} -> ${(await txt('#surfaces-cars-at')).split(';')[0]}`, 'Slide 3 of 3 -> Slide 2 of 3'); });
  await check('kit: a carousel and a checkbox', async () => { await wait(`!!document.querySelector('#surfaces-car-next')`); await click('#surfaces-car-next'); await page.sleep(700); await click('#surfaces-car-next'); await page.sleep(700); await click('#surfaces-cb-all input'); await page.sleep(200); return is(`${await txt('#surfaces-car-at')}; ${await txt('#surfaces-cb-count')}`, 'Slide 3 of 5; 3 of 3: Compiler, Runtime, Kit'); });
  await go('/components/dialogs');
  await check('kit: a dialog opens, saves and closes', async () => { await click('#dialogs-oneline-open'); await page.sleep(300); await click('#dialogs-oneline-save'); await page.sleep(300); return is(`${await txt('#dialogs-oneline-out')}, ${await txt('#dialogs-oneline-flag')}`, 'saved, open: false'); });
  await go('/components/menus');
  await check('kit: a command list filters and runs', async () => { await page.sleep(600); await real('#menus-cmd input'); await q(`document.querySelector('#menus-cmd input').focus()`); await page.type('inv'); await wait(`document.querySelector('#menus-cmd-q').textContent.includes('inv')`, 30); await page.sleep(300); await page.key('Enter'); await wait(`document.querySelector('#menus-cmd-out').textContent.includes('Billing')`, 30); const ran = await txt('#menus-cmd-out'); return is(ran == 'ran: Billing' ? ran : `${ran} (${await txt('#menus-cmd-q')}; focus in ${await q(`document.activeElement.tagName + (document.activeElement.closest('#menus-cmd') ? ' in the list' : ' elsewhere')`)})`, 'ran: Billing'); });
  await go('/components/data');
  await check('kit: a calendar range and a filtered table', async () => { await click('#data-cal-range [data-date="2025-01-10"]'); await click('#data-cal-range [data-date="2025-01-15"]'); const r = await txt('#data-range-out'); await set('#data-dt input', 'fail'); await page.sleep(300); return is(`${r}; ${await count('#data-dt tbody tr')} rows`, '{from: "2025-01-10", to: "2025-01-15"}; 2 rows'); });
  await go('/components/charts');
  await check('kit: charts on changing data', async () => { const a = await txt('#charts-bar-box [data-chart-table] tbody'); await click('#charts-shuffle'); await page.sleep(300); const b = await txt('#charts-bar-box [data-chart-table] tbody'); await click('#charts-third'); await page.sleep(300); return is(`${await txt('#charts-shuffles')}, data ${a != b ? 'changed' : 'the same'}, ${await count('#charts-bar-box [data-series]')} series`, '1 shuffle, data changed, 3 series'); });
  await go('/components/fields');
  await check('kit: a form that validates', async () => { await click('#fields-s-go'); await page.sleep(200); return is(await txt('#fields-s-state'), 'has errors'); });
  await go('/components/choices');
  await check('kit: a switch and a toggle group', async () => { await click('#choices-tgg button[title="Italic"]'); await page.sleep(150); return is(await txt('#choices-tgg-out'), 'marks: bold + italic'); });
  await go('/components/display');
  await check('kit: a table row and a feed', async () => { await click('.display-row:nth-child(3)'); const t = await txt('#display-table-out'); for (let i = 0; i < 12; i++) await click('#display-feed-add'); return is(`${t}; ${await count('.display-line')} lines`, 'selected INV003; 15 lines'); });
  await go('/components/navigation');
  await check('kit: pagination', async () => { await click('#nav-pg-last'); await page.sleep(150); return is(await txt('#nav-pg-out'), '10 of 10 · rows 91 to 100'); });
  await go('/components/floating');
  await check('kit: a menu and toasts', async () => { await click('#fl-menu'); await page.sleep(200); await click('#fl-menu-rename'); await page.sleep(150); await click('#fl-t-success'); await page.sleep(200); return is(`${await txt('#fl-menu-out')}, ${await txt('#fl-t-showing')} toast`, 'Rename, 1 toast'); });
  await go('/components/chat-messages');
  await check('kit: a chat answers', async () => { await real('#cm-prompt textarea'); await page.type('Show me a counter'); await page.key('Enter'); await wait(`document.querySelector('#cm-status').textContent.trim() == 'streaming'`, 60); await wait(`document.querySelector('#cm-status').textContent.trim() == 'ready'`, 300); return has(await txt('.cm-reply'), 'A counter is a value'); });
  await go('/components/chat-prompt');
  await check('kit: a questionnaire reports its answers', async () => { const b = (t) => q(`[...document.querySelectorAll('#cp-quest button')].find(x => x.textContent.trim() == ${S(t)}).click()`); await click('#cp-quest input[value=small]'); await b('Next'); await page.sleep(200); await b('Skip'); await page.sleep(200); await b('Skip'); await page.sleep(300); return is(await txt('#cp-submitted'), '{"size":"small"}'); });
  await go('/components/chat-thinking');
  await check('kit: a confirmation is approved', async () => { await click('#chat-thinking-approve'); await page.sleep(300); return has(await txt('#chat-thinking-confirm'), 'You approved this'); });
  await go('/components/chat-dev');
  await check('kit: a file tree selects', async () => { await click('#chat-dev-tree-root [data-path="README.md"]'); await page.sleep(150); return is(await txt('#chat-dev-tree-sel'), 'README.md'); });
  await go('/components/ai-chatbot');
  await check('kit: a question is answered', async () => { await click('#ai-chatbot-q-one [data-value="postgres"]'); await click('#ai-chatbot-q-one button[type=submit]'); await page.sleep(200); return is(await txt('#ai-chatbot-one-said'), 'postgres'); });
  await go('/components/ai-code');
  await check('kit: an artifact runs', async () => { await click('#ai-code-act-run'); await page.sleep(300); return is(await txt('#ai-code-did'), 'ran'); });
  await go('/components/ai-voice');
  await check('kit: a persona changes state', async () => { await click('[data-mood=thinking]'); await click('[data-look=glint]'); return is(await txt('#ai-voice-persona-line'), 'Persona state="thinking" variant="glint"'); });
  await go('/components/code');
  await check('kit: code in 37 languages', async () => { await click('#code-lang-chips [data-lang="zig"]'); await page.sleep(300); return is(`${(await txt('#code-lang-count')).includes('37 languages') ? 37 : '?'}, ${await q(`document.querySelector('#code-lang-block .hk').dataset.lang`)}`, '37, zig'); });
  await go('/components/markdown');
  await check('kit: Markdown laid out', async () => is(`${await count('#markdown-lists-out input[type=checkbox]')} boxes, ${await count('#markdown-table-out td')} cells`, '3 boxes, 12 cells'));

  // ---- the language
  await go('/language/state');
  await check('language: state, a fn with a loop', async () => { await click('#lang-state-plus'); await click('#lang-state-sieve'); await wait(`document.querySelector('#lang-state-primes-count').textContent.includes('primes')`); return is(`${await txt('#lang-state-count')}; ${await txt('#lang-state-primes-count')}`, '1; 10 primes, 35 trial divisions'); });
  await go('/language/workers');
  await check('language: a worker fn, and the page ticks meanwhile', async () => { await click('#lang-workers-run-fn'); await wait(`document.querySelector('#lang-workers-answer').textContent.includes('primes')`, 300); return like(`${await txt('#lang-workers-answer')}; ${await txt('.lang-workers-ticks')}`, /^539,777 primes; [1-9]\d* ticks meanwhile$/, '539,777 primes; some ticks meanwhile'); });
  await check('language: newest calls the earlier runs off', async () => { await q(`(() => { const r = document.querySelector('#lang-workers-newest-range'); for (const v of [20, 30, 40, 50, 25]) { r.value = v; r.dispatchEvent(new Event('input', {bubbles: true})); } return 1; })()`); await wait(`!document.querySelector('#lang-workers-newest-shown .stat-value').textContent.includes('Working')`, 200); const v = await q(`['#lang-workers-newest-started', '#lang-workers-newest-ended', '#lang-workers-newest-off', '#lang-workers-newest-shown'].map(s => document.querySelector(s + ' .stat-value').textContent.trim())`); return is(`${v[0]} started, ${v[1]} answered, ${v[2]} called off; ${v[3]} primes under 2,500,000`, '5 started, 1 answered, 4 called off; 183,072 primes under 2,500,000'); });
  await check('language: wasm fn, the same kernels timed both ways', async () => { const said = []; for (const k of ['sort', 'matrix']) { await click(`#lang-workers-wasm-${k}`); const was = await txt('#lang-workers-wasm-same'); await click('#lang-workers-wasm-go'); await wait(`(document.querySelector('#lang-workers-wasm-same')?.textContent.trim() ?? '(none)') != ${S(was)}`, 200); const ms = await q(`[...document.querySelectorAll('#lang-workers-wasm-js .stat-value, #lang-workers-wasm-wasm .stat-value')].map(e => /^\\d+ ms$/.test(e.textContent.trim())).join(' ')`); said.push(`${k}: ${(await txt('#lang-workers-wasm-same')).replace(/: .*/, '')}, timed ${ms}`); } return is(said.join('; '), 'sort: the same answer both ways, timed true true; matrix: the same answer both ways, timed true true'); });
  await go('/language/events');
  await check('language: events and el.*', async () => { await click('#lang-events-scrollto'); await page.sleep(500); await click('#lang-events-read-scrollTop'); await page.sleep(150); await click('#lang-events-add'); await page.sleep(250); return is(`${await txt('#lang-events-el-out')}; contents ${(await txt('#lang-events-changes')).includes('1 time') ? 'heard' : 'not heard'}`, 'el.scrollTop(box) = 120; contents heard'); });
  await check('language: swipe= throws a card, and every drag ends once', async () => { await q(`document.querySelector('#lang-events-swipe-card').scrollIntoView({block: 'center'})`); await page.sleep(300); await page.touch([{ at: '#lang-events-swipe-card', by: [-260, 0], ms: 120, steps: 8 }]); await page.sleep(900); const thrown = await txt('#lang-events-swipe-thrown'); const log = await q(`[...document.querySelectorAll('#lang-events-swipe-log > *')].map(e => e.textContent.trim().split(/\\s+/)[0]).join(' ')`); await real('#lang-events-swipe-catch'); const caught = await txt('#lang-events-swipe-caught'); await real('#lang-events-drag-pad'); return is(`thrown ${thrown.replace(/\D/g, '')}; ${log}; ${caught.replace(/ \(.*/, '')}; ${await txt('#lang-events-ends')}`, 'thrown 1; end start; el.transform(card).tx = 0; Every press ends once: 1 by pointerup, 0 by pointercancel.'); });
  await go('/language/styling');
  await check('language: an animation replays', async () => { await click('#lang-styling-replay'); await page.sleep(150); return is(await txt('#lang-styling-plays'), 'made 2 times'); });
  await go('/language/routes');
  await check('language: a route with a parameter', async () => { await q(`[...document.querySelectorAll('.lang-routes-pill')].find(b => b.textContent.trim() == 'Mars').click()`); await wait(`location.pathname == '/language/routes/mars' && document.querySelector('#lang-routes-planet')?.textContent.trim() == 'Mars'`); return is(`${await q(`location.pathname`)}: ${await txt('#lang-routes-planet')}`, '/language/routes/mars: Mars'); });

  await go('/language/keys');
  await check('language: shortcut lines (a field, under an if, in a dialog)', async () => {
    await q(`document.querySelector('#lang-keys-draft').focus()`); await page.key('Mod+s'); await page.sleep(200);
    const kept = await txt('#lang-keys-kept');
    await page.key('Mod+ArrowUp'); await page.sleep(150);
    await q(`document.activeElement?.blur()`); await click('#lang-keys-armed'); await page.key('Mod+ArrowUp'); await page.sleep(150); await page.key('Mod+ArrowUp'); await page.sleep(150);
    const nudged = await txt('#lang-keys-nudged .stat-value');
    await page.key('Mod+Enter'); await page.sleep(150); await click('#lang-keys-open'); await wait(`document.querySelector('#lang-keys-dialog-el').open`, 30); await page.key('Mod+Enter'); await wait(`!document.querySelector('#lang-keys-dialog-el').open`, 30);
    return is(`kept "${kept}", nudged ${nudged}; ${await txt('#lang-keys-dialog-out')}, closed ${!(await q(`document.querySelector('#lang-keys-dialog-el').open`))}`, `kept "A note to keep", nudged 2; the page's line: 1 · the dialog's: 1, closed true`);
  });
  await go('/language/failures');
  await check('language: try catches a chart given bad data, and again', async () => {
    await click('#lang-fail-chart-none'); await wait(`!!document.querySelector('#lang-fail-chart-words')`, 30);
    const said = await txt('#lang-fail-chart-words');
    await click('#lang-fail-chart-again'); await wait(`!!document.querySelector('#lang-fail-chart-drawn')`, 30);
    return like(`${said}; again: ${await txt('#lang-fail-chart-drawn')}`, /^This chart could not be drawn: .*null.*; again: .*4 rows, the biggest 9$/, 'caught (null), again: 4 rows, the biggest 9');
  });
  await check('language: a derive that throws, caught where it is read', async () => {
    await click('#lang-fail-derive-break'); await wait(`!document.querySelector('#lang-fail-derive-out').textContent.includes('items:')`, 30);
    const broken = await txt('#lang-fail-derive-out');
    await click('#lang-fail-derive-mend'); await click('#lang-fail-derive-again'); await wait(`document.querySelector('#lang-fail-derive-out').textContent.includes('items:')`, 30);
    return like(`${broken.includes('JSON') ? 'the JSON error' : broken}; mended: ${await txt('#lang-fail-derive-out')}`, /^the JSON error; mended: 4 items: oak, ash, elm, yew$/);
  });
  await check('language: a kind of its own, and on failure', async () => {
    await click('#lang-fail-split-loud'); const a = await txt('#lang-fail-kind-out');
    await click('#lang-fail-unheard'); await wait(`document.querySelectorAll('.lang-fail-heard-line').length > 0`, 30);
    return is(`${a}; heard: ${await txt('.lang-fail-heard-line')}`, '40 each; heard: people · unheard · nobody to split it with');
  });

  // ---- the back end, or its absence
  await go('/backend', `!!document.querySelector('#backend-conn')`);
  await check('back end', async () => {
    await wait(`/answered|failed|not enabled/.test(document.querySelector('#backend-conn').textContent)`, 200);
    if (/failed|not enabled/.test(await txt('#backend-conn'))) return like(`none here, and the page says so: ${await count('.backend-absent')} demos wait for it`, /: [1-9]\d* demos/, 'none here, and the page says so');
    await click('#backend-ask'); await wait(`document.querySelector('#backend-quote-out').textContent.includes('83.50')`, 100);
    await click('#backend-wave'); await wait(`/^1 wave/.test(document.querySelector('#backend-hands').textContent.trim())`, 100);
    return is(`a server fn answered ${(await txt('#backend-quote-out')).includes('83.50') ? '83.50' : '?'}, an emit was heard: ${(await txt('#backend-hands')).slice(0, 6)}`, 'a server fn answered 83.50, an emit was heard: 1 wave');
  });

  // ---- the back end's own pages: models, rules, jobs, health, extensions
  if ((await txt('#backend-conn')).includes('answered')) {
    const setv = async (sel, v) => { await q(`(() => { const e = document.querySelector(${S(sel)}); e.value = ${S(v)}; e.dispatchEvent(new Event('input', {bubbles: true})); })()`); await page.sleep(120); };
    const notes = (w) => q(`[...document.querySelectorAll('.bdata-list[data-which=${w}] .bdata-note')].map(n => n.querySelector('.bdata-note-text').textContent.trim() + (n.dataset.pending == '1' ? ' (pending)' : '')).join(', ')`);
    await check('back end: bytes across a server fn, both ways', async () => { await click('#backend-bytes-go'); await wait(`document.querySelector('#backend-bytes-out').textContent.includes('came back')`, 50); return like(await txt('#backend-bytes-out'), /^89 bytes went, \d+ came back gzipped; unpacked, the same words$/, '89 bytes went, fewer came back gzipped; unpacked, the same words'); });
    await go('/backend/data', `!!document.querySelector('#bdata-slow')`);
    await check('models: a write shows at once, pending on a slow line, in both lists', async () => {
      await click('#bdata-slow'); await wait(`document.querySelector('#bdata-slow').getAttribute('aria-checked') == 'true'`, 50); await page.sleep(300);
      await setv('#bdata-draft', 'first note'); await click('#bdata-add');
      const now = `${await notes('a')} / ${await notes('c')}, the field "${await q(`document.querySelector('#bdata-draft').value`)}"`;
      await wait(`!document.querySelector('.bdata-note[data-pending="1"]')`, 40);
      return is(`${now}; then ${await notes('a')} / ${await notes('b')}`, 'first note (pending) / first note (pending), the field ""; then first note / first note');
    });
    await check('models: a refused write is taken back, and its else runs', async () => {
      await click('#bdata-refuse'); const now = await notes('a');
      await wait(`document.querySelector('#bdata-refused-said').textContent.includes('refused')`, 40);
      return is(`${now}; then ${await notes('a')}; ${await txt('#bdata-refused-said')}`, 'please refuse this one (pending), first note; then first note; else err => … ran when the answer came: "the back end refused this note" (kind said)');
    });
    await check('models: confirmed waits, put and inc, count by', async () => {
      await click('#bdata-wait'); await setv('#bdata-draft', 'waited'); await click('#bdata-add');
      const now = `${await notes('a')}, Add ${await q(`document.querySelector('#bdata-add').disabled`) ? 'pending' : 'free'}`;
      await wait(`document.querySelectorAll('.bdata-list[data-which=a] .bdata-note').length == 2`, 40);
      await click('#bdata-slow'); await page.sleep(400);
      await click('#bdata-hit'); await wait(`document.querySelector('#bdata-put-said').textContent.includes('hits: 1')`, 30);
      await click('.bdata-bump'); const inc = await txt('.bdata-tally-hits');
      await click('#bdata-order'); await wait(`document.querySelector('#bdata-orders').textContent.startsWith('1 order')`, 30);
      await click('#bdata-count'); await wait(`!!document.querySelector('#bdata-totals')`, 30);
      return is(`${now}; then ${await notes('a')}; put ${await txt('#bdata-put-said')}, inc at once ${inc}; ${(await txt('#bdata-totals')).split('\n')[0]}`, 'first note, Add pending; then waited, first note; put set with inc(1): shown at once, the sum is the database\'s, inc at once 2; notes by done: to do 2');
    });
    await go('/backend/guard', `!!document.querySelector('.backend-who')`);
    await check('rules: signed out, a rule asks for a session', async () => { await click('#bguard-ask'); await wait(`document.querySelector('#bguard-rule-out').textContent.includes('·')`, 30); return is(await txt('#bguard-rule-out'), 'sign in first · signin'); });
    await go('/backend', `!!document.querySelector('#backend-signup')`);
    await check('auth: an account for the admin the run names', async () => { await setv('#backend-email', 'ada@playground.test'); await setv('#backend-password', 'a long password'); await click('#backend-signup'); await wait(`document.querySelector('#backend-me-email').textContent.includes('@')`, 50); return is(await txt('#backend-me-email'), 'ada@playground.test'); });
    await go('/backend/guard', `!!document.querySelector('.backend-who-email')`);
    await check('rules: refused, then a member; a rule that reads a setting', async () => {
      await wait(`document.querySelector('.backend-who-email').textContent.includes('@')`, 30);
      await click('#bguard-ask'); await wait(`document.querySelector('#bguard-rule-out').textContent.includes('·')`, 30); const a = await txt('#bguard-rule-out');
      await click('#bguard-join'); await page.sleep(400); await click('#bguard-ask'); await wait(`document.querySelector('#bguard-rule-out').textContent.includes('sawdust')`, 30);
      await click('#bguard-admin'); await wait(`document.querySelector('#bguard-setting-out').textContent != 'Press it.'`, 30);
      return is(`${a}; ${await txt('#bguard-rule-out')}; ${await txt('#bguard-setting-out')}`, 'you may not do that · refused; The club\'s word is "sawdust".; ada@playground.test is in PLAYGROUND_ADMINS.');
    });
    await check('rules: limit 3 per minute', async () => { await click('#bguard-spam'); await wait(`document.querySelector('#bguard-limit-out').textContent.includes('call 4')`, 50); return like((await txt('#bguard-limit-out')).replace(/\d+:\d+ [AP]M/g, 'T'), /^call 1: answered at T UTC\ncall 2: answered at T UTC\ncall 3: answered at T UTC\ncall 4: too many tries: wait \d+ seconds and try again · limited · retryAfter \d+ s$/, 'three answered, the fourth limited with retryAfter'); });
    await check('failures: the words of each kind, from this back end', async () => {
      for (const k of ['invalid', 'fault', 'said', 'stock']) { await click('#bguard-try-' + k); await wait(`!!document.querySelector('.bguard-kind[data-kind=${k}] .bguard-kind-got')`, 30); }
      return is(await q(`[...document.querySelectorAll('.bguard-kind-got')].map(e => e.closest('.bguard-kind').dataset.kind + ': ' + e.textContent.trim().replace(/^got: /, '').replace(/id [0-9a-f]{24}/, 'id …')).join(' | ')`), 'invalid: pgTyped: n is to be a number · invalid | fault: pgBreaks could not be done (id …) · fault | said: the program said no · said | stock: out of stock · stock · data {"left":0}');
    });
    await go('/backend/work', `!!document.querySelector('#bwork-jobs')`);
    await check('jobs: queued, run, listed; one that fails is tried again', async () => {
      await click('#bwork-now'); await wait(`document.querySelectorAll('.bwork-brew').length == 1`, 60);
      await click('#bwork-fails'); await wait(`[...document.querySelectorAll('.bwork-job')].some(e => e.dataset.state == 'waiting' && e.textContent.includes('tries 1'))`, 60);
      return is(`${await count('.bwork-brew')} brewed; ${await q(`[...document.querySelectorAll('.bwork-job')].map(e => e.dataset.state).join(', ')`)}`, '1 brewed; waiting, done');
    });
    await go('/backend/ops', `!!document.querySelector('#bops-healthz')`);
    await check('running it: /healthz and /readyz asked live', async () => { await wait(`document.querySelector('#bops-readyz .stat-value').textContent.trim() == 'ok'`, 30); return is(`${await txt('#bops-healthz .stat-value')} ${await txt('#bops-readyz .stat-value')}`, 'ok ok'); });
    await go('/backend/extensions', `!!document.querySelector('#bext-admin-panel')`);
    await check('extensions: the usage panel and the admin panel, for an admin', async () => {
      await wait(`!!document.querySelector('#bext-usage-panel') && document.querySelector('#bext-admin-panel').textContent.includes('ada@playground.test')`, 80);
      await q(`document.querySelector('.bext-flavour').click()`); await page.sleep(150);
      return is(`usage ${(await txt('#bext-usage-panel')).startsWith('Usage') ? 'shown' : 'missing'}, ${await txt('#bext-tracked')}; admin: ${(await txt('#bext-admin-panel')).includes('1 account') ? '1 account, ada@playground.test' : (await txt('#bext-admin-panel')).slice(0, 80)}`, 'usage shown, 1 tracked from this page; admin: 1 account, ada@playground.test');
    });
    await go('/backend/ai', `!!document.querySelector('#bai-chat-box textarea')`);
    await check('ai: the chat calls a typed tool and streams its answer, then answers from the nearest note', async () => {
      const ask = async (t) => { await q(`document.querySelector('#bai-chat-box textarea').focus()`); await page.type(t); await page.key('Enter'); };
      await ask('How many lamps are in stock?');
      await wait(`document.querySelector('#bai-chat-box').innerText.includes('The shop has 14 lamps in stock.')`, 80);
      await ask('How long does delivery take?');
      await wait(`document.querySelector('#bai-chat-box').innerText.includes('(from the note "delivery")')`, 80);
      const box = await txt('#bai-chat-box');
      return is(`${box.includes('The shop has 14 lamps in stock.') ? 'the tool answered' : 'no tool'}; ${box.includes('(from the note "delivery")') ? 'the delivery note' : 'no note'}`, 'the tool answered; the delivery note');
    });
    await check('ai: an order read into a shape; the schema written by the compiler; the nearest note', async () => {
      await click('#bai-order-go'); await wait(`!!document.querySelector('#bai-order-out')`, 50);
      await click('#bai-find'); await wait(`!!document.querySelector('.bai-hit')`, 50);
      return is(`${await txt('#bai-order-out')}; ${(await txt('#bai-schema')).includes('"additionalProperties": false') ? 'schema shown' : 'no schema'}; ${await q(`document.querySelector('.bai-hit').innerText.includes('care')`) ? 'care first' : 'not care'}`, '2 × lamp to Bristol, wrapped as a gift; schema shown; care first');
    });
  }

  out.push(`${out.filter((l) => l.endsWith('FAILED')).length} failed of ${out.length}`);
  return out;
};
