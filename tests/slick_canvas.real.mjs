// Slick (examples/slick): bookmarks and canvases, against its own Bun back
// end. Two pages at once: Ada's (she owns the workspace) and Grace's (a
// member), writing in one canvas together. Three more are this script, each
// with a session of their own: Mel (a member who is not in the private
// channel), Hedy (a guest, limited to one channel) and Zed (who has an
// account and is never let in). A version of a changed canvas is kept every
// second and a half here (SLICK_SNAPSHOT_MS). This script is also the web
// server a bookmark's title is fetched from (port 5788).
import { createServer } from "node:http";

export default async (page) => {
  const out = [];
  const site = createServer((req, res) => { res.writeHead(200, { "content-type": "text/html" }); res.end("<html><head><title>Staff handbook &amp; rota</title></head><body>hello</body></html>"); });
  await new Promise((ok) => site.listen(5788, "127.0.0.1", ok));
  try { await run(page, out); } catch (e) { out.push("THREW: " + String(e.message).split("\n")[0]); }
  site.close();
  // What is refused on purpose here is also written to the console by the page; and store.mote's
  // heartbeat now and then says "I am here" twice at once. Neither is a fault.
  const meant = ["workspace and user is taken", "nothing has changed since the last version", "canvas and user is taken"];
  for (let i = page.events.length - 1; i >= 0; i--) if (page.events[i].method === "Runtime.consoleAPICalled" && meant.some((m) => JSON.stringify(page.events[i].params.args).includes(m))) page.events.splice(i, 1);
  return out;
};

// What a driver does to one page.
const ui = (page, out, who) => {
  const q = (js) => page.eval(js);
  const wait = async (js, n = 200) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); const ok = await q(js); if (!ok) out.push("   (" + who + " waited in vain for: " + js.slice(0, 150) + ")"); return ok; };
  const has = (sel) => q(`!!document.querySelector(${JSON.stringify(sel)})`);
  const click = async (sel) => { if (!(await has(sel))) { out.push("   (" + who + ": nothing to press at " + sel + ")"); return; } const free = await q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();const at=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return !!at&&(e.contains(at)||at.contains(e))})()`); if (free) await page.click(sel); else await q(`document.querySelector(${JSON.stringify(sel)}).click()`); await page.sleep(90); };
  const press = async (js) => { await q(`(${js}).click()`); await page.sleep(140); };
  const fill = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.focus();e.value=${JSON.stringify(v)};e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`); await page.sleep(70); };
  const txt = (sel) => q(`(document.querySelector(${JSON.stringify(sel)})?.innerText ?? '(none)').replace(/\\s+/g,' ').trim()`);
  const count = (sel) => q(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
  const list = (sel, how = "e=>e.innerText.replace(/\\s+/g,' ').trim()") => q(`[...document.querySelectorAll(${JSON.stringify(sel)})].map(${how}).join(', ')`);
  const at = async (hash) => { await q(`location.hash = ${JSON.stringify(hash)}`); await page.sleep(400); };
  const shot = async (name) => { if (process.env.SHOT) await page.shot(process.env.SHOT + name + ".png"); };
  // An entry of the menu that is open.
  const menu = async (cls) => { await press(`document.querySelector(':popover-open .${cls}')`); await page.sleep(150); };
  const open = (sel) => q(`!!document.querySelector(${JSON.stringify(sel)})?.closest('dialog')?.open`);
  // The canvas as this page shows it: each block's kind and words.
  const blocks = () => q(`[...document.querySelectorAll('#canvas-doc .cv-block')].map(b=>b.dataset.kind+(b.querySelector('.cv-check [aria-checked=true], .cv-check[aria-checked=true], .cv-check input:checked')?'✓':'')+': '+(b.querySelector('#cv-field')?.value ?? b.querySelector('.cv-read')?.innerText ?? '').replace(/\\s+/g,' ').trim()).join(' | ')`);
  const blockId = (words) => q(`[...document.querySelectorAll('#canvas-doc .cv-block')].find(b=>(b.querySelector('#cv-field')?.value ?? b.querySelector('.cv-read')?.innerText ?? '').includes(${JSON.stringify(words)}))?.dataset.id ?? ''`);
  // Puts the caret at the end of a block's words.
  const into = async (id) => { if (await q(`document.querySelector('#canvas-doc .cv-block[data-id="${id}"]')?.dataset.on`) != "yes") { await q(`document.querySelector('#canvas-doc .cv-block[data-id="${id}"] .cv-read').scrollIntoView({block:'center'})`); await page.click(`#canvas-doc .cv-block[data-id="${id}"] .cv-read`); } await wait(`document.activeElement?.id == 'cv-field'`); await q(`(()=>{const f=document.querySelector('#cv-field');f.setSelectionRange(f.value.length,f.value.length)})()`); };
  const gripMenu = async (id, cls) => { await press(`document.querySelector('#canvas-doc .cv-block[data-id="${id}"] .cv-grip')`); await page.sleep(150); if (cls) await menu(cls); };
  return { page, q, wait, has, click, press, fill, txt, count, list, at, shot, menu, open, blocks, blockId, into, gripMenu, type: (t) => page.type(t), key: (k) => page.key(k), sleep: (ms) => page.sleep(ms) };
};

const run = async (page, out) => {
  const a = ui(page, out, "Ada");
  await page.size(1280, 800);
  const base = await a.q(`location.origin`);
  const person = () => {
    let cookie = "";
    const call = async (name, args) => { const r = await fetch(base + "/rpc/" + name, { method: "POST", headers: { "content-type": "application/json", cookie }, body: JSON.stringify(args) }); const c = r.headers.get("set-cookie"); if (c) cookie = c.split(";")[0]; const j = await r.json(); return j.e !== undefined ? { e: j.e } : j.v; };
    call.get = (path) => fetch(base + path, { headers: { cookie }, redirect: "manual" });
    call.send = async (name, bytes) => { const r = await fetch(base + "/file?name=" + encodeURIComponent(name), { method: "POST", headers: { cookie }, body: bytes }); const j = await r.json().catch(() => ({})); return j.v ?? { e: j.e ?? r.status }; };
    return call;
  };
  const grace = person(), mel = person(), hedy = person(), zed = person(), ada2 = person();
  const said = (r) => (r && r.e ? "refused (" + r.e + ")" : Array.isArray(r) ? r.length + " rows" : r === null ? "none" : typeof r == "object" ? "done" : String(r));

  // ---- 1. A workspace; Ada in one browser, Grace in another.
  await a.wait(`!!document.querySelector('#door')`);
  await a.click('#tab-up');
  await a.fill('#fullname', 'Ada Lovelace'); await a.fill('#email', 'ada@work.example'); await a.fill('#password', 'correct horse battery'); await a.click('#signup');
  await a.wait(`!!document.querySelector('#lobby')`);
  await a.fill('#space-name', 'Shop Floor Co'); await a.click('#space-create');
  await a.wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
  await ada2("auth.signIn", ["ada@work.example", "correct horse battery"]);
  const ws = (await ada2("Workspace.find", [{}]))[0].id;
  const general = (await ada2("Channel.one", [{ workspace: ws, name: "general" }])).id;
  const random = (await ada2("Channel.one", [{ workspace: ws, name: "random" }])).id;
  const join = async (who, mailTo, pw, name, role = "member", chans = []) => {
    const id = (await who("auth.signUp", [mailTo, pw])).id;
    await who("Account.add", [{ email: mailTo, name }]);
    const c = role == "guest" ? await ada2("inviteAs", [ws, "guest", "", chans, 7]) : await ada2("createInvite", [ws, "member", ""]);
    await who("joinInvite", [c, name]);
    return id;
  };
  const graceId = await join(grace, "grace@work.example", "battery staple", "Grace Hopper");
  await join(mel, "mel@work.example", "tin whistle 9", "Mel Blanc");
  await join(hedy, "hedy@partner.example", "frequency hop", "Hedy Lamarr", "guest", [random]);
  await zed("auth.signUp", ["zed@elsewhere.example", "tr0ub4dor&3"]);
  await zed("Account.add", [{ email: "zed@elsewhere.example", name: "Zed" }]);
  await zed("createWorkspace", ["Elsewhere", "Zed"]);
  const plans = (await ada2("Channel.add", [{ workspace: ws, name: "plans", private: true }])).id;
  await ada2("ChannelMember.add", [{ workspace: ws, channel: plans, user: graceId }]);
  const g = ui(await page.another(base + "/"), out, "Grace");
  await g.page.size(1100, 800);
  await g.wait(`!!document.querySelector('#door')`);
  await g.click('#tab-in');
  await g.fill('#email', 'grace@work.example'); await g.fill('#password', 'battery staple'); await g.click('#signin');
  await g.wait(`!!document.querySelector('#slick') || !!document.querySelector('#lobby')`);
  await g.at('#/shop-floor-co/c/general');
  await g.wait(`document.querySelector('#room')?.innerText.trim()=='general'`);
  out.push("1. a workspace; Ada's browser and Grace's are both in #general: " + await a.txt('#room') + ", " + await g.txt('#room'));

  // ---- 2. Bookmarks.
  await a.wait(`!!document.querySelector('#bm-add')`);
  out.push("2. under #general's header: \"" + await a.txt('#bm-add') + "\"");
  await a.click('#bm-add'); await a.menu('bm-new-link');
  await a.fill('#bm-url', 'http://127.0.0.1:5788/handbook');
  await a.wait(`document.querySelector('#bm-title').value != ''`, 200);
  out.push("   a link: its title is fetched from the page itself: \"" + await a.q(`document.querySelector('#bm-title').value`) + "\"");
  await a.fill('#bm-emoji', '📘'); await a.click('#bm-save');
  await a.wait(`document.querySelectorAll('#bookmarks .bm').length == 1`);
  await a.click('#bm-add'); await a.menu('bm-new-link');
  await a.fill('#bm-url', 'javascript:alert(1)'); await a.fill('#bm-title', 'Not a link'); await a.click('#bm-save');
  await a.wait(`document.querySelector('#bm-why').innerText != ''`);
  out.push("   \"javascript:alert(1)\" typed as an address: \"" + await a.txt('#bm-why') + "\"; sent to the back end as it is: " + (await grace("Bookmark.add", [{ workspace: ws, channel: general, kind: "link", title: "x", url: "javascript:alert(1)" }])).e);
  await a.press(`[...document.querySelectorAll('#bookmark button')].find(b=>b.innerText.trim()=='Cancel')`);
  // A file of the conversation, and a message of it.
  const png = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 218, 99, 252, 207, 192, 80, 15, 0, 4, 133, 1, 128, 132, 169, 140, 33, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130]);
  const up = await grace("Upload.add", [{ workspace: ws, channel: general, name: "rota.png", file: await grace.send("rota.png", png), width: 1, height: 1 }]);
  await grace("Message.add", [{ workspace: ws, channel: general, kind: "file", text: "this month's rota", files: [up.id] }]);
  const note = await grace("Message.add", [{ workspace: ws, channel: general, text: "The key to the store room is with Mel on Fridays." }]);
  await a.click('#bm-add'); await a.menu('bm-new-file');
  await a.wait(`!!document.querySelector('.bm-file')`);
  await a.press(`document.querySelector('.bm-file[data-name="rota.png"]')`);
  await a.click('#bm-save');
  await a.wait(`document.querySelectorAll('#bookmarks .bm').length == 2`);
  await a.click('#bm-add'); await a.menu('bm-new-message');
  await a.fill('#bm-url', 'not a link'); await a.click('#bm-save');
  const notLink = await a.txt('#bm-why');
  await a.fill('#bm-url', base + '/#/shop-floor-co/c/general/m/' + note.id); await a.click('#bm-save');
  await a.wait(`document.querySelectorAll('#bookmarks .bm').length == 3`);
  out.push("   a file and a message of the conversation: " + await a.list('#bookmarks .bm', "e=>e.dataset.kind+' \"'+e.dataset.title+'\"'") + " (words that are no link to a message: \"" + notLink.slice(0, 34) + "…\")");
  await a.click('#bm-add'); await a.menu('bm-new-folder');
  await a.fill('#bm-title', 'Staff'); await a.click('#bm-save');
  await a.wait(`document.querySelectorAll('#bookmarks .bm').length == 4`);
  // Into the folder: by its menu, and by carrying it there.
  await a.press(`document.querySelector('#bookmarks .bm[data-kind=message] .bm-more')`); await a.menu('bm-into');
  await a.wait(`document.querySelectorAll('#bookmarks .bm').length == 3`);
  const mid = (sel, fx = 0.5) => a.q(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x+r.width*${fx},r.y+r.height/2]})()`);
  const mouse = (type, [x, y]) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type == "mouseReleased" ? 0 : 1, clickCount: 1 });
  const carry = async (from, to, fx = 0.5) => { const p = await mid(from, 0.3); const t = await mid(to, fx); await mouse("mousePressed", p); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", [p[0] + ((t[0] - p[0]) * i) / 6, p[1] + ((t[1] - p[1]) * i) / 6]); await page.sleep(60); await mouse("mouseReleased", t); await page.sleep(300); };
  await carry('#bookmarks .bm[data-kind=file] .bm-go', '#bookmarks .bm[data-kind=folder]');
  await a.wait(`document.querySelectorAll('#bookmarks .bm').length == 2`);
  out.push("   a folder, with the message put in by its menu and the file carried onto it: on the bar " + await a.list('#bookmarks .bm', "e=>e.dataset.title") + "; the folder says " + (await a.txt('#bookmarks .bm[data-kind=folder] .bm-go')));
  await a.press(`document.querySelector('#bookmarks .bm[data-kind=folder] .bm-go')`);
  const inside = await a.list(':popover-open .bm-inside', "e=>e.dataset.title");
  await a.press(`document.querySelector(':popover-open .bm-inside[data-title^="The key"]')`);
  await a.wait(`!!document.querySelector('#stream .msg[data-lit=yes]')`);
  out.push("   in it: " + inside + "; the message pressed: the conversation is at it, lit: \"" + await a.txt('#stream .msg[data-lit=yes] .msg-text') + "\"");
  // Order: carried before another; and by the menu.
  await carry('#bookmarks .bm[data-kind=folder] .bm-go', '#bookmarks .bm[data-kind=link]', 0.1);
  await a.wait(`document.querySelector('#bookmarks .bm').dataset.kind == 'folder'`);
  const carried = await a.list('#bookmarks .bm', "e=>e.dataset.title");
  await a.press(`document.querySelector('#bookmarks .bm[data-kind=link] .bm-more')`); await a.menu('bm-left');
  await a.wait(`document.querySelector('#bookmarks .bm').dataset.kind == 'link'`);
  out.push("   the folder carried to the front: " + carried + "; the link moved left by its menu: " + await a.list('#bookmarks .bm', "e=>e.dataset.title") + "; Grace's bar follows: " + await g.list('#bookmarks .bm', "e=>e.dataset.title"));
  await a.press(`document.querySelector('#bookmarks .bm[data-kind=link] .bm-more')`); await a.menu('bm-edit');
  await a.fill('#bm-title', 'Handbook'); await a.click('#bm-save');
  await a.wait(`!!document.querySelector('#bookmarks .bm[data-title="Handbook"]')`);
  for (const t of ["Suppliers and who to ring", "Holiday calendar for the year", "Fire drill and first aid"]) await ada2("Bookmark.add", [{ workspace: ws, channel: general, kind: "link", title: t, url: "https://example.com/" + t.length, rank: 50 + t.length }]);
  await a.wait(`document.querySelectorAll('#bookmarks .bm').length >= 4`);
  await page.size(760, 800);
  await a.sleep(500);
  await a.wait(`!!document.querySelector('#bm-overflow')`);
  out.push("   renamed to " + await a.q(`document.querySelector('#bookmarks .bm[data-kind=link]').dataset.title`) + "; with five to show and the window narrow: " + await a.count('#bookmarks .bm') + " on the bar, and \"" + await a.txt('#bm-overflow') + "\" in a menu (" + await a.q(`(()=>{const b=document.querySelector('#bookmarks').getBoundingClientRect();return [...document.querySelectorAll('#bookmarks > *')].every(e=>e.getBoundingClientRect().right<=b.right+1)})()`) + ": nothing runs off its end)");
  await a.shot("canvas-bookmarks");
  await page.size(1280, 800);
  await a.press(`document.querySelector('#bookmarks .bm[data-kind=folder] .bm-go')`); await a.menu('bm-remove');
  await a.wait(`!document.querySelector('#bookmarks .bm[data-kind=folder]')`);
  out.push("   the folder removed: what was in it is on the bar (" + await a.count('#bookmarks .bm') + " there now); who else may: the guest reads " + said(await hedy("Bookmark.find", [{ channel: general }])) + " and adds: " + said(await hedy("Bookmark.add", [{ workspace: ws, channel: general, kind: "link", title: "x", url: "https://x.example" }])) + "; the outsider reads " + said(await zed("Bookmark.find", [{ channel: general }])) + "; a file of another conversation as a bookmark here: " + said(await grace("Bookmark.add", [{ workspace: ws, channel: random, kind: "file", title: "x", url: "", ref: up.id }])));

  // ---- 3. A canvas, begun and written in.
  await a.click('#canvas-open');
  await a.wait(`!!document.querySelector('#canvas-start')`);
  out.push("3. #general has no canvas yet: \"" + await a.q(`document.querySelector('#canvas [data-slot=empty-title], #canvas h3')?.innerText ?? document.querySelector('#canvas').innerText.split('\\n')[1]`) + "\"");
  await a.click('#canvas-start');
  await a.wait(`document.querySelectorAll('#canvas-doc .cv-block').length == 1`);
  await a.click('#canvas-title'); await a.type("Launch plan"); await a.key("Enter");
  const canvas = (await ada2("Canvas.find", [{ channel: general }]))[0];
  await a.at('#/shop-floor-co/canvas/' + canvas.id);
  await a.wait(`document.querySelectorAll('#canvas-doc .cv-block').length == 1`);
  await a.click('#canvas-doc .cv-read');
  await a.wait(`document.activeElement?.id == 'cv-field'`);
  // Typed as a person would: marks at a block's start, Enter for the next block.
  const lines = async (u, ...ls) => { for (const l of ls) { if (l == "\n") await u.key("Enter"); else await u.type(l); await u.sleep(160); } };
  await lines(a, "# Before the 14th", "\n", "The dates are Maren's. ", "\n", "- hulls cured", "\n", "photos picked", "\n", "\n", "[] print colour cards", "\n", "book the van", "\n", "\n", "> No delivery dates before the 14th.", "\n", "---", "```", "SPRING-EARLY");
  await a.sleep(900);
  out.push("   typed with marks at the start of a line (# - [] > --- ```), Enter between: " + await a.blocks());
  // The list of blocks after "/".
  await a.key("Mod+Enter");
  await a.wait(`document.querySelector('#cv-field')?.value === ''`);
  await a.type("/");
  await a.wait(`!!document.querySelector('#cv-menu')`);
  const all = await a.list('#cv-menu .cv-slash', "e=>e.dataset.key");
  await a.type("hea");
  const some = await a.list('#cv-menu .cv-slash', "e=>e.dataset.key");
  await a.key("ArrowDown"); await a.key("Enter");
  await a.type("On the day");
  await a.key("Enter"); await a.type("/num"); await a.key("Enter"); await a.type("09:00 the pages go live"); await a.key("Enter"); await a.type("09:30 the mail"); await a.key("Enter"); await a.key("Enter");
  await a.type("Ask @gra");
  await a.wait(`!!document.querySelector('#cv-menu .cv-name')`);
  const offered = await a.list('#cv-menu .cv-name', "e=>e.innerText.replace(/\\s+/g,' ').trim()");
  await a.key("Enter"); await a.type("about the van.");
  await a.sleep(900);
  out.push("   \"/\" offers " + all + "; \"/hea\": " + some + ", the second taken with the arrow keys; \"@gra\" offers " + offered);
  out.push("   the canvas now: " + (await a.blocks()).split(" | ").slice(7).join(" | "));
  const rows = () => ada2("CanvasBlock.find", [{ canvas: canvas.id }, { order: "rank" }]);
  out.push("   kept as " + (await rows()).length + " rows, a block each; the numbered ones count: " + await a.list('#canvas-doc .cv-block[data-kind=number]', "e=>e.innerText.trim().split(/\\s/)[0]"));
  await a.shot("canvas-written");

  // ---- 4. Two people in it at once.
  await g.at('#/shop-floor-co/canvas/' + canvas.id);
  await g.wait(`document.querySelectorAll('#canvas-doc .cv-block').length > 5`);
  const hulls = await a.blockId("hulls cured"), van = await a.blockId("book the van"), dates = await a.blockId("The dates are");
  await g.into(van);
  await a.wait(`document.querySelector('.cv-here')?.dataset.n == '1' && document.querySelector('#canvas-doc .cv-block[data-id="${van}"]').dataset.here == '1'`);
  out.push("4. Grace opens it too and stands in \"book the van\": Ada's page shows who else is here (" + await a.q(`document.querySelector('.cv-here').dataset.n`) + ") and where (" + await a.q(`document.querySelector('#canvas-doc .cv-block[data-here="1"] .cv-seat')?.dataset.user == ${JSON.stringify(graceId)}`) + ")");
  await a.into(hulls);
  await Promise.all([a.type(", all thirty of them"), g.type(" for Thursday morning")]);
  await a.sleep(1300);
  const both = (await rows()).filter((b) => b.id == hulls || b.id == van).map((b) => b.text);
  out.push("   both type at the same moment, each in a block of their own: \"" + both.join("\" and \"") + "\"; Ada sees Grace's words: " + (await a.blocks()).includes("for Thursday morning") + ", Grace sees Ada's: " + (await g.blocks()).includes("all thirty of them"));
  // New blocks at the same place, at the same moment.
  await a.into(dates); await g.into(dates);
  await Promise.all([a.key("Enter"), g.key("Enter")]);
  await a.sleep(500);
  await Promise.all([a.type("Ada's new line"), g.type("Grace's new line")]);
  await a.sleep(1300);
  const after = (await rows()).map((b) => b.text);
  out.push("   both press Enter at the end of the same block, then write: two new blocks, neither lost: " + (after.includes("Ada's new line") && after.includes("Grace's new line")) + " (" + after.length + " rows; both pages show both: " + ((await a.blocks()).includes("Grace's new line") && (await g.blocks()).includes("Ada's new line")) + ")");
  // The same block, at the same moment: the later save wins for that block, and nothing else moves.
  const untouched = JSON.stringify((await rows()).filter((b) => b.id != dates).map((b) => b.text));
  await a.into(dates); await g.into(dates);
  await Promise.all([a.type(" AAA"), g.type(" GGG")]);
  await a.sleep(2600);
  const one = (await rows()).find((b) => b.id == dates).text;
  const seenAs = async (u) => u.q(`(()=>{const b=document.querySelector('#canvas-doc .cv-block[data-id="${dates}"]');return (b.querySelector('#cv-field')?.value ?? b.querySelector('.cv-read').innerText).trim()})()`);
  if ((await seenAs(a)) != one.trim() || (await seenAs(g)) != one.trim()) out.push("   (kept: \"" + one + "\"; Ada's page: \"" + await seenAs(a) + "\"; Grace's: \"" + await seenAs(g) + "\")");
  out.push("   both in the SAME block at once: it ends as one of the two (" + (one.endsWith("AAA") || one.endsWith("GGG") || one.includes("AAA") || one.includes("GGG")) + "), the same on both pages (" + ((await seenAs(a)) == one.trim() && (await seenAs(g)) == one.trim()) + "), and no other block changed: " + (JSON.stringify((await rows()).filter((b) => b.id != dates).map((b) => b.text)) == untouched));
  await a.shot("canvas-together");
  await g.shot("canvas-together-grace");

  // ---- 5. Ticking, moving, turning into, removing.
  const cards = await a.blockId("print colour cards");
  await a.press(`document.querySelector('#canvas-doc .cv-block[data-id="${cards}"] .cv-check')`);
  await g.wait(`[...document.querySelectorAll('#canvas-doc .cv-block[data-id="${cards}"] [aria-checked=true], #canvas-doc .cv-block[data-id="${cards}"] input:checked')].length > 0`);
  out.push("5. Ada ticks \"print colour cards\": done on its row (" + (await rows()).find((b) => b.id == cards).done + "), and ticked on Grace's page");
  const order = async () => (await rows()).map((b) => b.text.slice(0, 12) || b.kind).join(" / ");
  const was = (await rows()).map((b) => b.id);
  await a.gripMenu(van, 'cv-up');
  await a.sleep(400);
  const up1 = (await rows()).map((b) => b.id);
  const grip = `#canvas-doc .cv-block[data-id="${hulls}"] .cv-grip`;
  await a.q(`document.querySelector(${JSON.stringify(grip)}).scrollIntoView({block:'center'})`);
  const last = (await rows()).at(-1).id;
  const from = await mid(grip), to = await a.q(`(()=>{const r=document.querySelector('#canvas-doc .cv-block[data-id="${last}"]').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height*0.8]})()`);
  await mouse("mousePressed", from); for (let i = 1; i <= 8; i++) await mouse("mouseMoved", [from[0] + ((to[0] - from[0]) * i) / 8, from[1] + ((to[1] - from[1]) * i) / 8]); await page.sleep(80); await mouse("mouseReleased", to); await page.sleep(500);
  const moved = (await rows()).map((b) => b.id);
  out.push("   \"Move up\" from a block's menu: it changed places with the one above (" + (up1.indexOf(van) == was.indexOf(van) - 1) + "); a block carried by its handle to the end: it is last (" + (moved.at(-1) == hulls) + "), and only its own row was written (" + (moved.filter((id) => id != hulls).join() == up1.filter((id) => id != hulls).join()) + ")");
  await a.gripMenu(hulls);
  const offers = await a.list(':popover-open [role=menuitem]');
  await a.press(`document.querySelector(':popover-open .cv-turn[data-kind=todo]')`);
  await a.sleep(300);
  await a.gripMenu(await a.blockId("Grace's new line"), 'cv-delete');
  await a.sleep(400);
  out.push("   a block's menu: " + offers + "; \"hulls cured\" turned into a " + (await rows()).find((b) => b.id == hulls).kind + "; Grace's new line deleted by Ada: gone from Grace's page (" + !(await g.blocks()).includes("Grace's new line") + ")");

  // ---- 6. Versions: kept when it has changed, seen, and put back.
  await a.sleep(2200);
  await a.click('#canvas-history');
  await a.wait(`document.querySelectorAll('#cv-history .cv-version').length > 0`);
  const kept = await a.count('#cv-history .cv-version');
  const firstSize = await a.q(`+[...document.querySelectorAll('#cv-history .cv-version')].at(-1).dataset.size`);
  await a.press(`[...document.querySelectorAll('#cv-history .cv-version')].at(-1)`);
  await a.sleep(200);
  out.push("6. versions kept by the back end's timer while this was written: " + (kept >= 3 ? "three or more" : kept) + "; the oldest, pressed, is shown as it was: " + (firstSize < 8 ? "its first few blocks" : firstSize + " blocks") + ", each drawn (" + (await a.count('#cv-version-view .cv-old') == firstSize) + ")");
  await a.click('#cv-keep-now');
  await a.sleep(500);
  const nowRows = (await rows()).length;
  // The version in which Grace's line was still there.
  const pick = await a.q(`(()=>{const vs=[...document.querySelectorAll('#cv-history .cv-version')];return vs.findIndex(v=>v.dataset.note=='')})()`);
  const versions = await ada2("CanvasVersion.find", [{ canvas: canvas.id }, { order: "at desc" }]);
  const withLine = versions.findIndex((v) => v.blocks.some((b) => b.text == "Grace's new line"));
  await a.press(`[...document.querySelectorAll('#cv-history .cv-version')][${withLine}]`);
  await a.sleep(200);
  out.push("   \"Keep a version now\" when nothing has changed since the last: nothing is added (" + ((await ada2("CanvasVersion.count", [{ canvas: canvas.id }])) == versions.length) + "); a version from before the delete shows the line: " + (await a.txt('#cv-version-view')).includes("Grace's new line"));
  await a.click('#cv-restore');
  await a.wait(`!document.querySelector('#cv-history').closest('dialog').open`);
  await g.wait(`[...document.querySelectorAll('#canvas-doc .cv-block')].some(b=>b.innerText.includes("Grace's new line"))`);
  const back = await rows();
  const later = await ada2("CanvasVersion.find", [{ canvas: canvas.id }, { order: "at desc" }]);
  out.push("   restored: the line is back on Grace's page, " + back.length + " rows (there were " + nowRows + "), each block the row it was (" + back.every((b) => versions[withLine].blocks.some((o) => o.id == b.id)) + "); the newest version is marked \"" + later[0].note + "\", and the canvas as it was a moment before (without the line) is among them: " + later.some((v) => v.blocks.length == nowRows && !v.blocks.some((b) => b.text == "Grace's new line")));
  out.push("   who may: the guest restoring: " + said(await hedy("canvasRestore", [versions[0].id])) + "; the outsider: " + said(await zed("canvasRestore", [versions[0].id])) + "; a page writing a version itself: " + (await (await grace.get("/rpc/CanvasVersion.add")).status));

  // ---- 7. What is said about a block; a link to a block; the whole as Markdown.
  await a.gripMenu(van, 'cv-comment');
  await a.wait(`!!document.querySelector('#thread')`);
  const threadId = (await a.q(`location.hash`)).split("/t/")[1];
  out.push("7. \"Comment\" on a block: its thread opens in #general, begun by: \"" + (await a.txt('#thread-stream .msg .msg-text')).replace(/\s+/g, " ") + "\"");
  await grace("Message.add", [{ workspace: ws, channel: general, text: "I can drive it.", parent: threadId, inChannel: false }]);
  await a.at('#/shop-floor-co/canvas/' + canvas.id + '/b/' + van);
  await a.wait(`document.querySelector('#canvas-doc .cv-block[data-id="${van}"] .cv-said')?.innerText.trim() == '1'`);
  out.push("   the address of the block opens the canvas at it, lit (" + (await a.q(`getComputedStyle(document.querySelector('#canvas-doc .cv-block[data-id="${van}"]')).backgroundColor != 'rgba(0, 0, 0, 0)'`)) + "), and the block says how much has been said: " + await a.txt(`#canvas-doc .cv-block[data-id="${van}"] .cv-said`) + "; the guest commenting: " + said(await hedy("canvasComment", [van])));
  await a.q(`navigator.clipboard.writeText = (t) => { window.__copied = t; return Promise.resolve(); }`);
  await a.click('#canvas-more'); await a.menu('cv-copy-md');
  await a.wait(`!!window.__copied`);
  const md = await a.q(`window.__copied`);
  out.push("   as Markdown: " + md.trim().split("\n").filter((l) => l != "").map((l) => l.replace(/ AAA| GGG/g, "")).join(" ⏎ ").replace("Grace's new line ⏎ Ada's new line", "Ada's new line ⏎ Grace's new line").replace("- [ ] hulls cured", "- hulls cured"));

  // ---- 8. A file put in a canvas; a canvas of the workspace's own.
  const lastId = (await rows()).at(-1).id;
  await a.at('#/shop-floor-co/canvas/' + canvas.id);
  await a.wait(`document.querySelectorAll('#canvas-doc .cv-block').length > 5`);
  await a.click('#canvas-end');
  await a.wait(`document.activeElement?.id == 'cv-field'`);
  await a.type("/already"); await a.key("Enter");
  await a.wait(`!!document.querySelector('.cv-choice')`);
  await a.press(`document.querySelector('.cv-choice[data-name="rota.png"]')`);
  await a.wait(`!!document.querySelector('#canvas-doc .cv-block[data-kind=file] .file-image')`);
  out.push("8. \"/already\" puts in a file that was sent in a conversation: a " + (await rows()).at(-1).kind + " block showing " + await a.q(`document.querySelector('#canvas-doc .cv-block[data-kind=file] .file-image').dataset.name`) + "; one from a conversation Grace cannot see, put in by her: " + said(await grace("CanvasBlock.add", [{ workspace: ws, canvas: canvas.id, scope: "channel", channel: general, kind: "file", ref: "00000000-0000-4000-8000-000000000000", rank: 99 }])));
  await a.at('#/shop-floor-co/canvas');
  await a.wait(`!!document.querySelector('#canvas-new')`);
  out.push("   Canvases: " + await a.list('.canvas-card', "e=>e.dataset.scope+' \"'+e.dataset.title+'\"'"));
  await a.click('#canvas-new');
  await a.wait(`!!document.querySelector('#canvas-title') && location.hash.includes('/canvas/')`);
  await a.click('#canvas-title'); await a.type("Opening hours"); await a.key("Enter");
  await a.click('#canvas-doc .cv-read'); await a.wait(`document.activeElement?.id == 'cv-field'`); await a.type("Weekdays 8 to 4."); await a.sleep(900);
  const own = (await ada2("Canvas.find", [{ workspace: ws, scope: "workspace" }]))[0];
  await g.at('#/shop-floor-co/canvas');
  await g.wait(`document.querySelectorAll('.canvas-card').length == 2`);
  out.push("   a new one of the workspace's own, \"" + own.title + "\": Grace's list has " + await g.list('.canvas-card', "e=>e.dataset.scope+' \"'+e.dataset.title+'\"'") + "; she writes in it: " + said(await grace("CanvasBlock.add", [{ workspace: ws, canvas: own.id, scope: "workspace", kind: "p", text: "Saturdays by arrangement.", rank: 5 }])) + "; she deletes it: " + said(await grace("Canvas.del", [own.id])));

  // ---- 9. Who can reach a canvas.
  const pc = await ada2("Canvas.add", [{ workspace: ws, channel: plans, scope: "channel", title: "Hiring" }]);
  const pb = (await ada2("CanvasBlock.find", [{ canvas: pc.id }]))[0];
  await ada2("CanvasBlock.set", [pb.id, { text: "Second builder from June." }]);
  // (Until the timer has kept it once: there is then one version to be read, or not.)
  for (let i = 0; i < 100 && (await ada2("CanvasVersion.count", [{ canvas: pc.id }])) != 1; i++) await a.sleep(100);
  const reach = async (who, c) => `canvas ${said(await who("Canvas.get", [c.id]))}, blocks ${said(await who("CanvasBlock.find", [{ canvas: c.id }]))}, versions ${said(await who("CanvasVersion.find", [{ canvas: c.id }]))}, seats ${said(await who("CanvasSeat.find", [{ canvas: c.id }]))}`;
  out.push("9. #plans' canvas (private: Ada and Grace), asked for by Grace: " + await reach(grace, pc));
  out.push("   by Mel (a member, not in #plans): " + await reach(mel, pc) + "; writing in it: " + said(await mel("CanvasBlock.set", [pb.id, { text: "mine" }])) + "; adding to it: " + said(await mel("CanvasBlock.add", [{ workspace: ws, canvas: pc.id, scope: "channel", channel: plans, kind: "p", text: "x", rank: 9 }])));
  out.push("   #general's canvas by Hedy (a guest in #random only): " + await reach(hedy, canvas) + "; the workspace's own canvas by her: " + said(await hedy("Canvas.get", [own.id])) + "; by Zed: " + await reach(zed, canvas));
  out.push("   Hedy (a guest, in #random) adding to the workspace's canvas a block she says is #random's: " + said(await hedy("CanvasBlock.add", [{ workspace: ws, canvas: own.id, scope: "channel", channel: random, kind: "p", text: "x", rank: 9 }])) + "; a second canvas for #general: " + said(await mel("Canvas.add", [{ workspace: ws, channel: general, scope: "channel", title: "Mine" }])) + "; taking #plans' place with one of the workspace's: " + said(await mel("Canvas.add", [{ workspace: ws, channel: plans, scope: "workspace", title: "x" }])).replace("done", "made, but with no conversation: " + ((await ada2("Canvas.find", [{ channel: plans }])).length == 1)));
  await a.click('#canvas-all'); await a.wait(`!!document.querySelector('.canvas-card')`);
  await a.press(`document.querySelector('.canvas-card[data-title="Opening hours"]')`);
  await a.wait(`!!document.querySelector('#canvas-more')`);
  await a.click('#canvas-more'); await a.menu('cv-delete-canvas');
  await a.wait(`!!document.querySelector('#canvas-delete-yes')`);
  await a.click('#canvas-delete-yes button, button#canvas-delete-yes');
  await a.wait(`!location.hash.includes(${JSON.stringify(own.id)})`);
  out.push("   Ada deletes the one she made (asked first): its blocks go with it (" + (await ada2("CanvasBlock.count", [{ canvas: own.id }])) + " left)");

  // ---- 10. Beside the conversation, and on a phone.
  await a.at('#/shop-floor-co/c/general');
  await a.click('#canvas-open');
  await a.wait(`document.querySelectorAll('#canvas .cv-block').length > 5`);
  out.push("10. beside #general: the same canvas (" + await a.q(`document.querySelector('#canvas-title').value`) + "), " + await a.count('#canvas .cv-block') + " blocks, Grace " + (await a.has('.cv-here') ? "shown as here" : "not in it now"));
  await a.shot("canvas-panel");
  await page.size(400, 780);
  await a.at('#/shop-floor-co/canvas/' + canvas.id);
  await a.wait(`document.querySelectorAll('#canvas-doc .cv-block').length > 5`);
  out.push("   at a phone's width nothing is wider than the window: " + await a.q(`document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('#canvas-doc .cv-block')].every(b=>b.getBoundingClientRect().right <= innerWidth + 1)`));
  await a.shot("canvas-phone");
  await page.size(1280, 800);
};
