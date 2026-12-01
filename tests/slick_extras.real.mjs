// Slick (examples/slick), what a message can do beyond being said: pins,
// Later (saved, reminders, scheduled), sharing, a link to a message and the
// window around it, jump to a date, slash commands, polls, link previews,
// code. The page is Ada, and at the end Grace and then a visitor to the demo.
// The others are this script, each with a session of their own, calling the
// same back end by the models' own calls, checked by their rules: Grace (a
// member), Hedy (a guest, in one channel only), Zed (an outsider with a
// workspace of his own).
// The script also stops the back end and starts it again twice (a scheduled
// message and a reminder fall due while it is down), and is two small web
// servers: one the previews may fetch (SLICK_PREVIEW_ALLOW), and one on
// this machine that they must never reach.
import { spawn } from "node:child_process";
import { createServer } from "node:http";

export default async (page) => {
  const out = [];
  const stop = [];
  try { await run(page, out, stop); } catch (e) { out.push("THREW: " + String(e.message).split("\n")[0]); }
  for (const f of stop) try { f(); } catch {}
  return out;
};

const run = async (page, out, stop) => {
  const q = (js) => page.eval(js);
  const J = JSON.stringify;
  const wait = async (js, n = 160) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); const ok = await q(js); if (!ok) out.push("   (waited in vain for: " + js.slice(0, 130) + ")"); return ok; };
  const until = async (f, n = 160) => { for (let i = 0; i < n; i++) { if (await f()) return true; await page.sleep(50); } out.push("   (waited in vain for: " + String(f).slice(0, 130) + ")"); return false; };
  const has = (sel) => q(`!!document.querySelector(${J(sel)})`);
  const click = async (sel) => { if (!(await has(sel))) { out.push("   (nothing to press at " + sel + ")"); return; } await page.click(sel); await page.sleep(110); };
  const press = async (js) => { await q(`(${js}).click()`); await page.sleep(150); };
  const fill = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${J(sel)});e.focus();e.value=${J(v)};e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`); await page.sleep(80); };
  const txt = (sel) => q(`(document.querySelector(${J(sel)})?.innerText ?? '(none)').replace(/\\s+/g,' ').trim()`);
  const all = (sel, f = "e=>e.innerText.replace(/\\s+/g,' ').trim()") => q(`[...document.querySelectorAll(${J(sel)})].map(${f}).join(' | ')`);
  const count = (sel) => q(`document.querySelectorAll(${J(sel)}).length`);
  const ids = (s) => String(s).replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "ID");
  const room = () => txt('#room');
  const hash = () => q(`location.hash`);
  const at = async (h) => { await q(`location.hash = ${J(h)}`); await page.sleep(250); };
  const go = async (name) => { await at(`#/shop-floor-co/c/${name}`); await wait(`document.querySelector('#stream')?.dataset.for != '' && !document.querySelector('#stream-loading')`); await page.sleep(250); };
  const msg = (text) => `[...document.querySelectorAll('#stream .msg')].filter(m=>(m.querySelector('.msg-text')?.innerText ?? '').includes(${J(text)})).at(-1)`;
  const hover = async (text) => { await q(`${msg(text)}.dispatchEvent(new PointerEvent('pointerenter'))`); await page.sleep(150); };
  // (A message's row may be out of sight: its menu is pressed where it is, not where the pointer would be.)
  const menu = async (text, item) => { await hover(text); await press(`document.querySelector('.msg-bar .msg-more')`); if (!(await has(`.msg-menu ${item}`))) out.push("   (no " + item + " in the menu of " + text + ")"); else await press(`document.querySelector('.msg-menu ${item}')`); await page.sleep(120); };
  const say = async (text) => { await fill('#composer .draft', text); await page.sleep(60); await click('#composer .draft'); await page.key("Enter"); await page.sleep(160); };
  const last = (n = 1) => q(`[...document.querySelectorAll('#stream .msg')].slice(-${n}).map(m=>(m.querySelector('.msg-name')?.innerText??'…')+': '+(m.querySelector('.msg-text')?.innerText.replace(/\\s+/g,' ').trim()??'')).join(' | ')`);
  const toastSaid = () => q(`(document.querySelector('body > [role=status]')?.lastElementChild?.innerText ?? '(no note)').replace(/\\s+/g,' ').trim()`);
  const shot = async (name) => { if (process.env.SHOT) { await page.sleep(350); await page.shot(process.env.SHOT + "slick-extras-" + name + ".png"); } };
  const base = await q(`location.origin`);
  const person = () => { let cookie = ""; return async (name, args) => { const r = await fetch(base + "/rpc/" + name, { method: "POST", headers: { "content-type": "application/json", cookie }, body: J(args) }); const c = r.headers.get("set-cookie"); if (c) cookie = c.split(";")[0]; const j = await r.json(); return j.e !== undefined ? { e: j.e } : j.v; }; };
  const grace = person(), hedy = person(), zed = person(), ada2 = person();
  const why = (r) => (r && r.e !== undefined ? "refused (" + r.e + ")" : "ALLOWED");

  // ---- The back end, stopped and started again.
  let child = null;
  const down = () => { if (child) child.kill(); else process.kill(+process.env.BACK_PID); };
  const up = async () => {
    child = spawn("bun", ["server/main.js", "--port", "5770"], { cwd: process.env.BACK_DIR, env: { ...process.env, MOTE_DATA: process.env.BACK_DATA, SLICK_PREVIEW_ALLOW: "127.0.0.1:5771" }, stdio: "ignore" });
    for (let i = 0; i < 100; i++) { try { await fetch(base + "/rpc/siteAddress", { method: "POST", body: "[]" }); return; } catch { await page.sleep(50); } }
  };
  stop.push(() => child && child.kill());
  // While the back end is down on purpose the page's calls fail, and say so in the console
  // (and its heartbeat, on the line's return, can find its own row already there): those
  // lines are the stop's, not a fault of what is tested. Anything else stays.
  const quiet = () => { for (let i = page.events.length - 1; i >= 0; i--) { const e = page.events[i]; const said = e.method === "Runtime.consoleAPICalled" ? e.params.args.map((a) => String(a.description || a.value)).join(" ") : ""; if (/Failed to fetch|workspace and user is taken|WebSocket|ERR_CONNECTION/.test(said)) page.events.splice(i, 1); } };

  // ---- Two web servers of the test's own.
  let secretHits = 0, pageHits = 0;
  const html = (head) => `<!doctype html><html><head>${head}</head><body>hello</body></html>`;
  const allowed = createServer((req, res) => {
    pageHits++;
    if (req.url == "/hop") { res.writeHead(302, { location: "http://127.0.0.1:5772/secret" }); return res.end(); }
    if (req.url == "/twice") { res.writeHead(301, { location: "/kiln" }); return res.end(); }
    if (req.url == "/kiln") { res.writeHead(200, { "content-type": "text/html; charset=utf-8" }); return res.end(html(`<title>ignored</title><meta property="og:title" content="Kiln schedule &amp; firing log"><meta property="og:description" content="What is in the kiln this week, and when it opens."><meta property="og:site_name" content="Shop Floor Wiki"><meta property="og:image" content="/kiln.png">`)); }
    if (req.url == "/plain") { res.writeHead(200, { "content-type": "text/html" }); return res.end(html(`<title>Just a  title</title>`)); }
    if (req.url == "/data") { res.writeHead(200, { "content-type": "application/json" }); return res.end(`{"title":"not a page"}`); }
    res.writeHead(404); res.end("no");
  }).listen(5771, "127.0.0.1");
  const secret = createServer((req, res) => { secretHits++; res.writeHead(200, { "content-type": "text/html" }); res.end(html(`<title>The back end's own network</title>`)); }).listen(5772);
  stop.push(() => allowed.close(), () => secret.close());

  await page.size(1280, 800);
  await wait(`!!document.querySelector('#door')`);
  // ---- 0. Ada and her workspace; Grace a member, Hedy a guest in #random only, Zed outside.
  await click('#tab-up'); await fill('#fullname', 'Ada Lovelace'); await fill('#email', 'ada@work.example'); await fill('#password', 'correct horse'); await click('#signup');
  await wait(`!!document.querySelector('#lobby')`);
  await fill('#space-name', 'Shop Floor Co'); await click('#space-create');
  await wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
  await ada2("auth.signIn", ["ada@work.example", "correct horse"]);
  const ws = (await ada2("Workspace.find", [{}]))[0].id;
  const adaId = (await ada2("auth.me", [])).id;
  const graceId = (await grace("auth.signUp", ["grace@work.example", "battery staple"])).id;
  await grace("Account.add", [{ email: "grace@work.example", name: "Grace Hopper" }]);
  await grace("joinInvite", [await ada2("createInvite", [ws, "member", ""]), "Grace Hopper"]);
  const hedyId = (await hedy("auth.signUp", ["hedy@partner.example", "frequency hop"])).id;
  await hedy("Account.add", [{ email: "hedy@partner.example", name: "Hedy" }]);
  await hedy("joinInvite", [await ada2("createInvite", [ws, "guest", ""]), "Hedy Lamarr"]);
  await zed("auth.signUp", ["zed@elsewhere.example", "tr0ub4dor&3"]);
  await zed("Account.add", [{ email: "zed@elsewhere.example", name: "Zed" }]);
  await zed("createWorkspace", ["Elsewhere", "Zed"]);
  const general = (await ada2("Channel.one", [{ workspace: ws, name: "general" }])).id;
  const random = (await ada2("Channel.one", [{ workspace: ws, name: "random" }])).id;
  await grace("ChannelMember.add", [{ workspace: ws, channel: random, user: graceId }]);
  await ada2("ChannelMember.add", [{ workspace: ws, channel: random, user: hedyId }]);
  const plans = (await ada2("Channel.add", [{ workspace: ws, name: "hiring", private: true }])).id;
  await wait(`document.querySelectorAll('#side .chan').length >= 3`);
  out.push("0. Ada's workspace; Grace is a member, Hedy a guest who sees " + (await hedy("Channel.find", [{ workspace: ws }])).map((c) => c.name).join(", ") + ", Zed is outside and sees " + (await zed("Channel.find", [{ workspace: ws }])).length + " channels");

  // ---- 1. Pins.
  await say('Blade order: 254 mm, ten of them, by Friday');
  await wait(`document.querySelectorAll('#stream .msg').length == 1`);
  const blade = await q(`document.querySelector('#stream .msg').dataset.id`);
  await menu('Blade order', '.mi-pin');
  await wait(`document.querySelector('#stream .msg').dataset.pinned == 'yes'`);
  out.push("1. pinned from its menu: the row says \"" + await txt('#stream .msg .msg-pinned') + "\"; the conversation says \"" + await q(`[...document.querySelectorAll('#stream .msg-system')].at(-1).firstElementChild.innerText`) + "\"");
  await click('#details-open'); await click('.details-tab[data-tab=pins]');
  await wait(`document.querySelectorAll('#pins .pin-card').length == 1`);
  out.push("   the Pins tab: " + await txt('#pins-count') + ": " + await txt('#pins .pin-text'));
  await shot("pins");
  out.push("   Grace reads the pin: " + (await grace("Pin.find", [{ channel: general }])).length + "; Hedy (a guest, not in #general): " + (await hedy("Pin.find", [{ channel: general }])).length + ", pinning there: " + why(await hedy("Pin.add", [{ workspace: ws, channel: general, message: blade }])) + "; Zed: " + (await zed("Pin.find", [{ channel: general }])).length + ", pinning: " + why(await zed("Pin.add", [{ workspace: ws, channel: general, message: blade }])));
  await click('#pins .pin-remove');
  await wait(`document.querySelector('#stream .msg').dataset.pinned == 'no'`);
  out.push("   unpinned from the tab: the row is marked " + await q(`document.querySelector('#stream .msg').dataset.pinned`) + ", the tab says \"" + await txt('#pins [data-slot=empty-title], #pins h3, #pins') .then((s) => s.slice(0, 18)) + "\"");
  await grace("Pin.add", [{ workspace: ws, channel: general, message: blade }]);
  await wait(`document.querySelector('#stream .msg').dataset.pinned == 'yes'`);
  out.push("   Grace pins it again, and the page hears: \"" + await txt('#stream .msg .msg-pinned') + "\"");
  await click('#panel-close');

  // ---- 2. Later: saved, with a reminder, in progress / completed / archived.
  await hover('Blade order'); await click('.msg-bar .msg-save');
  await wait(`document.querySelector('#stream .msg').dataset.saved == 'yes'`);
  out.push("2. saved with the bookmark: the row says \"" + await txt('#stream .msg .msg-saved') + "\"");
  await menu('Blade order', '.mi-remind');
  await wait(`document.querySelector('#remind')?.closest('dialog')?.open === true`);
  await shot("remind");
  await click('.remind-pick[data-when="tom9"]');
  await wait(`document.querySelector('#remind').closest('dialog').open === false`);
  out.push("   \"Remind me about this\", tomorrow at 9:00: a reminder at " + new Date((await ada2("Reminder.find", [{ workspace: ws }]))[0].due).getHours() + " o'clock; the dialog has shut: " + !(await q(`document.querySelector('#remind').closest('dialog').open`)));
  await at('#/shop-floor-co/later');
  await wait(`document.querySelectorAll('.saved-card').length == 1`);
  await shot("later");
  out.push("   Later: tabs " + await all('.later-tab') + "; the card: " + await txt('.saved-card .msg-text'));
  await click('.saved-remind-open'); await click('.saved-remind-pick[data-when="20m"]');
  await wait(`document.querySelector('.saved-remind')?.dataset.due == 'ahead'`);
  await until(async () => (await ada2("Reminder.find", [{ workspace: ws }]))[0].due < Date.now() + 3600000);
  const rem = (await ada2("Reminder.find", [{ workspace: ws }]))[0];
  out.push("   changed on the card to 20 minutes: " + (await ada2("Reminder.find", [{ workspace: ws }])).length + " reminder; the card says a reminder is " + await q(`document.querySelector('.saved-remind').dataset.due`) + "; kept as a row due in " + Math.round((rem.due - Date.now()) / 60000) + " min about \"" + rem.text + "\"");
  await click('.saved-done');
  await wait(`document.querySelectorAll('.saved-card').length == 0`);
  // (Two notes, one under the other at the top in the middle, reach down to the tabs: they are let go first.)
  await wait(`!document.querySelector('body > [role=status] > *')`, 240);
  await click('.later-tab[data-tab=done]');
  await wait(`document.querySelectorAll('.saved-card').length == 1`);
  out.push("   marked complete: In progress is empty, Completed at " + await hash() + " has " + await count('.saved-card'));
  await click('.saved-reopen'); await click('.later-tab[data-tab=open]');
  await wait(`document.querySelectorAll('.saved-card').length == 1`);
  await click('.saved-archive'); await click('.later-tab[data-tab=archived]');
  await wait(`document.querySelectorAll('.saved-card').length == 1`);
  out.push("   moved back, then archived: tabs " + await all('.later-tab'));
  const savedRow = (await ada2("Saved.find", [{ workspace: ws }]))[0];
  out.push("   Grace sees of Ada's Later: " + (await grace("Saved.find", [{ workspace: ws }])).length + " rows, " + (await grace("Reminder.find", [{ workspace: ws }])).length + " reminders; changing Ada's: " + why(await grace("Saved.set", [savedRow.id, { state: "done" }])) + "; Zed saving a message of Ada's workspace: " + why(await zed("Saved.add", [{ workspace: ws, channel: general, message: blade }])));
  await click('.saved-remove');
  await wait(`document.querySelectorAll('.saved-card').length == 0`);
  out.push("   removed: " + (await ada2("Saved.find", [{ workspace: ws }])).length + " saved, " + (await ada2("Reminder.find", [{ workspace: ws }])).length + " reminders left");

  // ---- 3. The reminders engine: the back end's own timer, Rook, a notification.
  await go('general');
  await ada2("Reminder.add", [{ workspace: ws, user: adaId, text: "check the kiln", due: Date.now() + 800 }]);
  await wait(`!!document.querySelector('#side .chan[data-kind=dm]')`, 240);
  const dmName = await q(`document.querySelector('#side .chan[data-kind=dm]').dataset.name`);
  out.push("3. a reminder falls due: a conversation with " + dmName + " appears in the sidebar, unread " + await q(`document.querySelector('#side .chan[data-kind=dm]').dataset.unread`) + "; her inbox: " + (await ada2("notify.inbox", [])).map((n) => n.title + ": " + n.body).join(" | "));
  await press(`document.querySelector('#side .chan[data-kind=dm]')`);
  await wait(`document.querySelectorAll('#stream .msg').length == 1`);
  out.push("   opened: " + await last() + " (marked " + await txt('#stream .msg [data-slot=badge], #stream .msg .msg-name + *') + ")");
  await grace("Reminder.add", [{ workspace: ws, user: adaId, text: "sign the blade order", due: Date.now() + 500, channel: general, message: blade }]);
  await wait(`document.querySelectorAll('#stream .msg').length == 2`, 240);
  await wait(`!!document.querySelector('#stream .shared .shared-text')`);
  out.push("   Grace sets one for Ada, about a message: " + await last() + "; with the message as a card: \"" + await txt('#stream .shared .shared-text') + "\" · " + await txt('#stream .shared .shared-open'));
  out.push("   Zed sets one for Ada: " + why(await zed("Reminder.add", [{ workspace: ws, user: adaId, text: "let me in", due: Date.now() }])) + "; Hedy reads Ada's reminders: " + (await hedy("Reminder.find", [{ workspace: ws }])).length);
  // The back end is stopped while one falls due.
  await ada2("Reminder.add", [{ workspace: ws, user: adaId, text: "due while the back end was down", due: Date.now() + 1200 }]);
  down(); await page.sleep(2600); await up();
  await wait(`document.querySelectorAll('#stream .msg').length == 3`, 300);
  await page.sleep(4500); quiet();
  const rookDm = (await ada2("Channel.find", [{ workspace: ws, kind: "dm" }]))[0].id;
  out.push("   one falls due while the back end is stopped; started again, Rook says it: " + await last() + "; said " + (await ada2("Message.find", [{ channel: rookDm, text: "⏰ Reminder: due while the back end was down" }])).length + " time(s), every reminder fired: " + (await ada2("Reminder.find", [{ workspace: ws }])).every((r) => r.fired));

  // ---- 4. Scheduled send.
  await go('general');
  await fill('#composer .draft', 'Stocktake starts at two'); await page.sleep(100);
  await click('#composer .later-open'); await click('.later-pick[data-when="20m"]');
  await wait(`!!document.querySelector('#composer .sched-here')`);
  let sched = (await ada2("Scheduled.find", [{ workspace: ws }]))[0];
  out.push("4. \"send later\", in 20 minutes: the composer is \"" + await q(`document.querySelector('#composer .draft').value`) + "\", says \"" + await txt('#composer .sched-here') + "\"; kept as a row due in " + Math.round((sched.sendAt - Date.now()) / 60000) + " min; nothing is said yet: " + await count('#stream .msg') + " message");
  await fill('#composer .draft', 'The order sheet is on the bench'); await page.sleep(100);
  await click('#composer .later-open'); await click('.later-own');
  await wait(`!!document.querySelector('#schedule')`);
  await fill('#sched-when', '2020-01-01T08:00'); await click('#sched-go');
  await wait(`document.querySelector('#sched-why')?.innerText != ''`);
  out.push("   at a time of one's own, in the past: \"" + await txt('#sched-why') + "\"");
  await fill('#sched-when', '2031-03-05T08:00'); await click('#sched-go');
  await wait(`document.querySelector('#composer .sched-here')?.innerText.startsWith('2')`);
  out.push("   in 2031: the composer says \"" + await txt('#composer .sched-here') + "\"");
  await click('#composer .sched-here');
  await wait(`document.querySelectorAll('.sched-row').length == 2`);
  await shot("scheduled");
  await press(`[...document.querySelectorAll('.sched-row')].at(-1).querySelector('.sched-drop')`);
  await wait(`document.querySelectorAll('.sched-row').length == 1`);
  out.push("   the Scheduled list at " + await hash() + ": " + await txt('.sched-row .sched-where') + ": " + await txt('.sched-row .sched-text'));
  await click('.sched-edit'); await fill('.sched-edit-box', 'Stocktake starts at **two**, bring a pen'); await click('.sched-save');
  await wait(`document.querySelector('.sched-row .sched-text')?.innerText.includes('pen')`);
  await click('.sched-move'); await fill('#sched-when', '2031-03-04T09:30'); await click('#sched-go');
  await until(async () => (await ada2("Scheduled.find", [{ workspace: ws }]))[0].sendAt > Date.now() + 86400000);
  sched = (await ada2("Scheduled.find", [{ workspace: ws }]))[0];
  out.push("   edited and given another time: \"" + sched.text + "\", for the year " + new Date(sched.sendAt).getFullYear() + ", at " + new Date(sched.sendAt).getHours() + ":" + new Date(sched.sendAt).getMinutes() + " in the reader's own time");
  out.push("   Grace sees of Ada's scheduled messages: " + (await grace("Scheduled.find", [{ workspace: ws }])).length + "; sends it now herself: " + why(await grace("Scheduled.set", [sched.id, { sendAt: 1 }])) + "; Hedy schedules into #general: " + why(await hedy("Scheduled.add", [{ workspace: ws, channel: general, text: "hello", sendAt: 1 }])) + "; Zed: " + why(await zed("Scheduled.add", [{ workspace: ws, channel: general, text: "hello", sendAt: 1 }])) + "; Ada marks one as sent already: " + why(await ada2("Scheduled.add", [{ workspace: ws, channel: general, text: "x", sendAt: 1, sent: true }])));
  await click('.sched-now');
  await wait(`document.querySelectorAll('.sched-row').length == 0`, 240);
  await go('general');
  await wait(`document.querySelectorAll('#stream .msg').length == 2`);
  out.push("   \"Send now\": the list is empty and #general ends with " + await last());
  // One that is deleted is never sent; one due while the back end is down is sent once.
  const gone = await ada2("Scheduled.add", [{ workspace: ws, channel: general, text: "taken back before its time", sendAt: Date.now() + 1500 }]);
  await ada2("Scheduled.del", [gone.id]);
  await ada2("Scheduled.add", [{ workspace: ws, channel: general, text: "sent across a restart", sendAt: Date.now() + 1200 }]);
  // Grace schedules into #random and then leaves it.
  await grace("Scheduled.add", [{ workspace: ws, channel: random, text: "I will be gone by then", sendAt: Date.now() + 1200 }]);
  await grace("ChannelMember.del", [{ channel: random, user: graceId }]);
  down(); await page.sleep(2600); await up();
  await wait(`document.querySelectorAll('#stream .msg').length == 3`, 300);
  await page.sleep(5000); quiet();
  const texts = (await ada2("Message.find", [{ channel: general, kind: "text" }, { order: "at" }])).map((m) => m.text);
  out.push("   stopped while one fell due, started again: sent " + texts.filter((t) => t == "sent across a restart").length + " time(s), as Ada: " + await q(`[...document.querySelectorAll('#stream .msg')].at(-1).dataset.who == ${J(adaId)}`) + "; the one deleted: sent " + texts.filter((t) => t.startsWith("taken back")).length + " times");
  const graceDm = (await grace("Channel.find", [{ workspace: ws, kind: "dm" }]))[0];
  out.push("   Grace's, to a channel she has left: in #random " + (await ada2("Message.find", [{ channel: random, text: "I will be gone by then" }])).length + " times; Rook tells her: " + (await grace("Message.find", [{ channel: graceDm.id }]))[0].text.replace(/\n/g, " / "));
  await grace("ChannelMember.add", [{ workspace: ws, channel: random, user: graceId }]);

  // ---- 5. Sharing a message on.
  await go('hiring');
  await say('Second builder: we hire before summer');
  await wait(`document.querySelectorAll('#stream .msg').length == 1`);
  const hire = await q(`document.querySelector('#stream .msg').dataset.id`);
  await menu('Second builder', '.mi-share');
  await wait(`!!document.querySelector('#share')`);
  out.push("5. \"Share\": offered " + await all('.share-to', 'e=>e.dataset.name'));
  await shot("share");
  await press(`document.querySelector('.share-to[data-name=general]')`); await fill('#share-note', 'For Friday: **this** is decided'); await click('#share-go');
  await go('general');
  await wait(`!!document.querySelector('#stream .shared .shared-text')`);
  out.push("   in #general: " + await last() + "; the card: \"" + await txt('#stream .shared .shared-text') + "\" · " + await txt('#stream .shared .shared-open'));
  const fwd = (await grace("Message.find", [{ channel: general }, { order: "at", last: 1 }]))[0];
  out.push("   Grace, who is not in #hiring, reads the note \"" + fwd.text + "\", is given the original's id (" + (fwd.shared == hire) + "), and asking for it gets: " + J((await grace("Message.get", [hire])) ?? null) + "; she shares it on herself: " + why(await grace("Message.add", [{ workspace: ws, channel: general, text: "me too", shared: hire }])));
  await click('#stream .shared .shared-open');
  await wait(`document.querySelector('#room')?.innerText.trim()=='hiring' && document.querySelector('#stream .msg')?.dataset.lit == 'yes'`);
  out.push("   \"See it\" leads back: #" + await room() + " at " + ids(await hash()) + ", the message lit: " + await q(`document.querySelector('#stream .msg').dataset.lit`));

  // ---- 6. A link to a message, and the window around it.
  for (let i = 1; i <= 130; i++) await grace("Message.add", [{ workspace: ws, channel: random, text: "line " + i }]);
  const lines = await grace("Message.find", [{ channel: random, kind: "text" }, { order: "at" }]);
  const idOf = (n) => lines.find((m) => m.text == "line " + n).id;
  await go('random');
  await wait(`document.querySelectorAll('#stream .msg').length >= 50`);
  await menu('line 130', '.mi-link');
  out.push("6. #random, 130 lines; opened at its end: " + await count('#stream .msg') + " shown; \"Copy link\" says: " + await toastSaid());
  await at(`#/shop-floor-co/c/random/m/${idOf(40)}`);
  await wait(`document.querySelector('#stream .msg[data-lit=yes]')?.innerText.includes('line 40')`);
  await page.sleep(1000);
  const shown = () => q(`(m=>m.length+' shown, '+m[0].querySelector('.msg-text').innerText+' to '+m.at(-1).querySelector('.msg-text').innerText)([...document.querySelectorAll('#stream .msg')])`);
  const inView = (sel) => q(`(()=>{const m=document.querySelector(${J(sel)}).getBoundingClientRect(),s=document.querySelector('#stream').getBoundingClientRect();return m.top>=s.top-2&&m.bottom<=s.bottom+2})()`);
  out.push("   at " + ids(await hash()) + ": " + await shown() + "; lit: " + await txt('#stream .msg[data-lit=yes] .msg-text') + ", in view: " + await inView('#stream .msg[data-lit=yes]') + "; earlier offered: " + await has('#older') + ", later offered: " + await has('#newer') + ", \"Jump to latest\": " + await has('#to-latest'));
  await grace("Message.add", [{ workspace: ws, channel: random, text: "line 131" }]);
  await page.sleep(500);
  out.push("   a new message arrives meanwhile: still " + await shown() + ", and the sidebar counts it unread: " + await q(`document.querySelector('#side .chan[data-name=random]').dataset.unread`));
  await press(`document.querySelector('#newer')`);
  await wait(`document.querySelectorAll('#stream .msg').length > 90`);
  out.push("   a page later: " + await shown());
  await press(`document.querySelector('#older')`);
  await wait(`document.querySelectorAll('#stream .msg').length > 110`);
  out.push("   a page earlier: " + await shown() + "; the very beginning shows: " + await has('.beginning'));
  await click('#to-latest');
  await wait(`!document.querySelector('#to-latest') && [...document.querySelectorAll('#stream .msg')].at(-1)?.innerText.includes('line 131')`, 240);
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread == '0'`);
  out.push("   \"Jump to latest\": " + await shown() + " at " + await hash() + ", unread " + await q(`document.querySelector('#side .chan[data-name=random]').dataset.unread`));
  // A reply that is only in its thread; a message that is not Ada's to read; a pin's "Open".
  const reply = await grace("Message.add", [{ workspace: ws, channel: random, parent: idOf(130), inChannel: false, text: "a reply in the thread" }]);
  await at(`#/shop-floor-co/c/random/m/${reply.id}`);
  await wait(`!!document.querySelector('#thread .msg[data-lit=yes]')`);
  out.push("   a link to a reply opens its thread: " + ids(await hash()) + ", lit there: " + await txt('#thread .msg[data-lit=yes] .msg-text'));
  await click('#thread-close');
  const zeds = await zed("Message.add", [{ workspace: (await zed("Workspace.find", [{}]))[0].id, channel: (await zed("Channel.find", [{}]))[0].id, text: "elsewhere" }]);
  await at(`#/shop-floor-co/c/random/m/${zeds.id}`);
  await wait(`document.querySelector('#stream')?.dataset.for != '' && document.querySelectorAll('#stream .msg').length >= 50`);
  out.push("   a link to a message of another workspace: " + await toastSaid() + "; the conversation opens at its end: " + await shown());
  await grace("Pin.add", [{ workspace: ws, channel: random, message: idOf(7) }]);
  await click('#details-open'); await click('.details-tab[data-tab=pins]');
  await wait(`document.querySelectorAll('#pins .pin-card').length == 1`);
  await click('#pins .pin-open');
  await wait(`document.querySelector('#stream .msg[data-lit=yes]')?.innerText.includes('line 7')`);
  await page.sleep(900);
  out.push("   a pin's \"Open\": lit " + await txt('#stream .msg[data-lit=yes] .msg-text') + ", marked pinned: " + await q(`document.querySelector('#stream .msg[data-lit=yes]').dataset.pinned`) + "; " + await shown());
  await click('#panel-close');
  // ---- 7. Jump to a date (here: the calendar opens; the demo, below, has days to jump between).
  await press(`document.querySelector('#stream .day-label')`);
  await wait(`!!document.querySelector('.day-first')`);
  out.push("7. the day's name opens a calendar: today is marked " + await q(`document.querySelector('[role=gridcell][aria-current=date]')?.getAttribute('aria-selected')`) + ", tomorrow can be picked: " + await q(`!([...document.querySelectorAll('[role=gridcell]')].find(b=>b.getAttribute('aria-current')=='date')?.nextElementSibling?.disabled === false)`).then((v) => !v));
  await click('.day-first');
  await wait(`document.querySelector('#stream .msg[data-lit=yes]')?.innerText.includes('line 1')`);
  out.push("   \"The very beginning\": lit " + await txt('#stream .msg[data-lit=yes] .msg-text') + "; " + await shown());

  // ---- 8. Slash commands.
  await go('general');
  await fill('#composer .draft', '/');
  await wait(`document.querySelectorAll('.slash-offer').length > 5`);
  out.push("8. \"/\" offers: " + await all('.slash-offer', 'e=>e.dataset.name'));
  await shot("slash");
  await fill('#composer .draft', '/to');
  await wait(`document.querySelectorAll('.slash-offer').length == 1`);
  await click('.slash-offer');
  await wait(`!!document.querySelector('.slash-hint')`);
  out.push("   \"/to\" offers " + "topic; taken: the composer holds \"" + await q(`document.querySelector('#composer .draft').value`) + "\" and says: " + await txt('.slash-hint'));
  const before = await count('#stream .msg');
  await say('/topic Blades on Friday');
  await wait(`document.querySelector('#topic')?.innerText == 'Blades on Friday'`);
  out.push("   /topic: the header reads \"" + await txt('#topic') + "\"");
  await say('/me sharpens a pencil'); await wait(`document.querySelectorAll('#stream .msg').length == ${before + 1}`);
  await say('/shrug who knows'); await wait(`document.querySelectorAll('#stream .msg').length == ${before + 2}`);
  out.push("   /me and /shrug: " + await last(2) + "; drawn as " + await q(`[...document.querySelectorAll('#stream .msg')].slice(-2).map(m=>m.querySelector('.md-p').lastElementChild.tagName.toLowerCase()).join(' and ')`));
  await say('/rem');
  await wait(`document.querySelector('#composer .draft').value == '/remind '`);
  out.push("   \"/rem\" and Enter finishes the name: \"" + await q(`document.querySelector('#composer .draft').value`) + "\"");
  await say('/remind me call Kofi');
  await wait(`!!document.querySelector('.slash-why')`);
  await shot("slash-why");
  out.push("   /remind with no time: under the composer: \"" + await txt('.slash-why') + "\"; the composer still holds \"" + await q(`document.querySelector('#composer .draft').value`) + "\"; messages sent: " + (await count('#stream .msg') - before - 2));
  await say('/remind me call Kofi in 20 minutes');
  await until(async () => (await ada2("Reminder.find", [{ workspace: ws, fired: false }])).length == 1);
  const kofi = (await ada2("Reminder.find", [{ workspace: ws, fired: false }]))[0];
  out.push("   with one: a reminder \"" + kofi.text + "\" due in " + Math.round((kofi.due - Date.now()) / 60000) + " min, asked in #general: " + (kofi.channel == general) + "; the refusal is gone: " + !(await has('.slash-why')));
  await say('/remind @grace.hopper order the blades tomorrow at 9');
  await until(async () => (await grace("Reminder.find", [{ workspace: ws, fired: false }])).some((r) => r.user == graceId));
  const forGrace = (await grace("Reminder.find", [{ workspace: ws, fired: false }])).find((r) => r.user == graceId);
  out.push("   for someone else, tomorrow at 9: \"" + forGrace.text + "\", for Grace: " + (forGrace.user == graceId) + ", at " + new Date(forGrace.due).getHours() + " o'clock, " + Math.round((new Date(forGrace.due).setHours(0, 0, 0, 0) - new Date().setHours(0, 0, 0, 0)) / 86400000) + " day ahead");
  await say('/nope'); await wait(`!!document.querySelector('.slash-why')`);
  out.push("   an unknown one: \"" + await txt('.slash-why') + "\"");
  await fill('#composer .draft', '');
  await say('/mute'); await until(async () => (await ada2("Place.find", [{ channel: general }]))[0]?.muted === true);
  await say('/away'); await wait(`document.querySelector('#me .presence').dataset.here == 'no'`);
  await say('/status 🎧 Heads down'); await until(async () => (await grace("Profile.find", [{ workspace: ws, user: adaId }]))[0].statusText == "Heads down");
  out.push("   /mute, /away, /status: muted " + (await ada2("Place.find", [{ channel: general }]))[0].muted + ", away " + (await grace("Presence.find", [{ workspace: ws, user: adaId }]))[0].away + ", status " + ((p) => p.statusEmoji + " " + p.statusText)((await grace("Profile.find", [{ workspace: ws, user: adaId }]))[0]));
  await say('/mute'); await say('/away'); await say('/status clear');
  await until(async () => (await grace("Profile.find", [{ workspace: ws, user: adaId }]))[0].statusText == "");
  out.push("   and back: muted " + (await ada2("Place.find", [{ channel: general }]))[0].muted + ", away " + (await grace("Presence.find", [{ workspace: ws, user: adaId }]))[0].away + ", status \"" + (await grace("Profile.find", [{ workspace: ws, user: adaId }]))[0].statusText + "\"");
  await go('hiring');
  await say('/invite @grace.hopper'); await page.key("Enter");
  await wait(`document.querySelector('#members-n')?.innerText == '2'`);
  out.push("   /invite @grace.hopper in #hiring: " + await txt('#members-n') + " people; Grace now reads the message that was shared: \"" + ((await grace("Message.get", [hire]))?.text ?? "(nothing)") + "\"");
  await say('/leave');
  await wait(`document.querySelector('#room')?.innerText.trim() != 'hiring'`);
  out.push("   /leave: Ada is in #hiring: " + (await ada2("ChannelMember.find", [{ channel: plans, user: adaId }])).length + "; in #general, /leave says: " + await (async () => { await go('general'); await say('/leave'); await wait(`!!document.querySelector('.slash-why')`); return txt('.slash-why'); })());
  await fill('#composer .draft', '');
  // A command of the workspace's own (model Command): only an admin makes one.
  out.push("   a command of the workspace's own: Grace makes one: " + why(await grace("Command.add", [{ workspace: ws, name: "standup", reply: "x" }])) + "; Ada does: " + !!(await ada2("Command.add", [{ workspace: ws, name: "standup", about: "Call the stand-up", reply: "Stand-up in five. {user} says: {args}" }])).id);
  await fill('#composer .draft', '/st');
  await wait(`document.querySelectorAll('.slash-offer').length == 2`);
  out.push("   \"/st\" offers: " + await all('.slash-offer', 'e=>e.dataset.name'));
  await say('/standup bring the order sheet');
  await wait(`[...document.querySelectorAll('#stream .msg')].at(-1)?.innerText.includes('Stand-up in five')`);
  out.push("   /standup: " + await last());

  // ---- 9. Polls.
  await say('/poll "Friday lunch?" "Noodles" "The market" "Bring your own"');
  await wait(`!!document.querySelector('#stream .poll')`);
  const pollId = await q(`document.querySelector('#stream .poll').closest('.msg').dataset.id`);
  const tally = () => q(`[...[...document.querySelectorAll('#stream .poll')].at(-1).querySelectorAll('.poll-opt-row')].map(r=>r.innerText.replace(/\\s+/g,' ').trim().replace(/ (\\d+) (\\d+)%$/,': $1')+(r.dataset.mine=='yes'?' (mine)':'')).join(', ')`);
  out.push("9. /poll: \"" + await txt('#stream .poll .poll-q') + "\": " + await tally());
  out.push("   a poll with one choice is refused: " + why(await ada2("Message.add", [{ workspace: ws, channel: general, text: "x", kind: "poll", data: { question: "Only one?", options: ["Yes"] } }])));
  await press(`document.querySelector('#stream .poll .poll-opt-row[data-option="0"]')`);
  await wait(`document.querySelector('#stream .poll .poll-opt-row[data-option="0"]').dataset.n == '1'`);
  await grace("PollVote.add", [{ workspace: ws, channel: general, message: pollId, option: 1 }]);
  await wait(`document.querySelector('#stream .poll .poll-opt-row[data-option="1"]').dataset.n == '1'`);
  out.push("   Ada chooses, then Grace: " + await tally() + " · " + await txt('#stream .poll .poll-total'));
  await grace("PollVote.add", [{ workspace: ws, channel: general, message: pollId, option: 0 }]);
  await wait(`document.querySelector('#stream .poll .poll-opt-row[data-option="0"]').dataset.n == '2'`);
  out.push("   Grace changes her mind (one choice each): " + await tally() + "; her rows: " + (await grace("PollVote.find", [{ message: pollId, who: graceId }])).length);
  await press(`document.querySelector('#stream .poll .poll-opt-row[data-option="2"]')`);
  await wait(`document.querySelector('#stream .poll .poll-opt-row[data-option="2"]').dataset.n == '1'`);
  out.push("   Ada moves hers: " + await tally());
  out.push("   a choice that is not there: " + why(await grace("PollVote.add", [{ workspace: ws, channel: general, message: pollId, option: 7 }])) + "; Hedy (not in #general): " + why(await hedy("PollVote.add", [{ workspace: ws, channel: general, message: pollId, option: 0 }])) + ", reads " + (await hedy("PollVote.find", [{ message: pollId }])).length + " votes; Zed: " + why(await zed("PollVote.add", [{ workspace: ws, channel: general, message: pollId, option: 0 }])) + "; Ada takes Grace's vote away: " + (await ada2("PollVote.del", [{ message: pollId, who: graceId }])) + " rows; a vote on a message that is no poll: " + why(await grace("PollVote.add", [{ workspace: ws, channel: general, message: blade, option: 0 }])));
  await click('#stream .poll .poll-close');
  await wait(`document.querySelector('#stream .poll').dataset.closed == 'yes'`);
  out.push("   closed by its author: " + await txt('#stream .poll .poll-closed') + "; Grace choosing now: " + why(await grace("PollVote.add", [{ workspace: ws, channel: general, message: pollId, option: 2 }])) + "; Grace closing a poll of her own making that is Ada's: " + why(await grace("Message.set", [pollId, { data: {} }])));
  // Whose a vote is: the back end tells only that person, however it is asked.
  const votesSeen = await ada2("PollVote.find", [{ message: pollId }]);
  out.push("   Ada asks the back end who voted: " + votesSeen.length + " votes, with a name on " + votesSeen.filter((v) => v.who != null).length + " (her own: " + votesSeen.filter((v) => v.who != null).every((v) => v.who == adaId) + "); Grace's by her id: " + (await ada2("PollVote.find", [{ message: pollId, who: graceId }])).length + " rows, count " + (await ada2("PollVote.count", [{ message: pollId, who: graceId }])) + ", has " + (await ada2("PollVote.has", [{ message: pollId, who: graceId }])) + "; in a list of ids: " + (await ada2("PollVote.find", [{ message: pollId, who: [graceId, adaId] }])).every((v) => v.who == adaId) + "; ordered by who: " + why(await ada2("PollVote.find", [{ message: pollId }, { order: "who" }])) + "; removing Grace's vote: " + (await ada2("PollVote.del", [{ message: pollId, who: graceId }])));
  out.push("   the poll's own count (kept by the back end): " + J((await grace("Message.get", [pollId])).data.tally.counts) + ", " + (await grace("Message.get", [pollId])).data.tally.voters + " people; its author rewrites the question after votes: " + why(await ada2("Message.set", [pollId, { text: "Friday dinner?" }])) + "; the choices: " + why(await ada2("Message.set", [pollId, { data: { question: "x", options: ["Mine", "Mine too"] } }])) + "; Grace closes it by the back end's own door: " + why(await grace("pollClose", [pollId])));
  // The dialog: several choices each, no names.
  await click('#composer .plus-open'); await click('.poll-open');
  await wait(`!!document.querySelector('#poll-new')`);
  await fill('#poll-q', 'Which days suit the stocktake?');
  await q(`document.querySelectorAll('#poll-new .poll-opt')[0].focus()`); await fill('#poll-new .poll-opt', 'Thursday');
  await q(`(e=>{e.focus();e.value='Friday';e.dispatchEvent(new Event('input',{bubbles:true}))})(document.querySelectorAll('#poll-new .poll-opt')[1])`);
  await click('#poll-more'); await q(`(e=>{e.focus();e.value='Saturday';e.dispatchEvent(new Event('input',{bubbles:true}))})(document.querySelectorAll('#poll-new .poll-opt')[2])`);
  await press(`document.querySelector('#poll-multi input, #poll-multi')`); await press(`document.querySelector('#poll-anon input, #poll-anon')`);
  await click('#poll-send');
  await wait(`document.querySelectorAll('#stream .poll').length == 2`);
  const poll2 = await q(`[...document.querySelectorAll('#stream .poll')].at(-1).closest('.msg').dataset.id`);
  await grace("PollVote.add", [{ workspace: ws, channel: general, message: poll2, option: 0 }]);
  await grace("PollVote.add", [{ workspace: ws, channel: general, message: poll2, option: 1 }]);
  await wait(`[...document.querySelectorAll('#stream .poll')].at(-1).querySelector('.poll-opt-row[data-option="1"]').dataset.n == '1'`);
  await shot("polls");
  out.push("   from the dialog, several choices, no names: " + await tally() + " · " + await q(`[...document.querySelectorAll('#stream .poll')].at(-1).lastElementChild.innerText.replace(/\\s+/g,' ').trim()`) + "; faces shown: " + await q(`[...document.querySelectorAll('#stream .poll')].at(-1).querySelectorAll('.poll-opt-row [data-slot=avatar], .poll-opt-row img').length`));

  out.push("   a poll with no names, asked directly: names in its count: " + (await ada2("Message.get", [poll2])).data.tally.who.flat().length + "; votes with a name that is not the asker's: " + (await ada2("PollVote.find", [{ message: poll2 }])).filter((v) => v.who != null && v.who != adaId).length + " of " + (await ada2("PollVote.find", [{ message: poll2 }])).length);
  const poll3 = (await ada2("Message.add", [{ workspace: ws, channel: random, text: "Tea?", kind: "poll", data: { question: "Tea?", options: ["Yes", "No"] } }])).id;
  out.push("   a poll nobody has chosen in yet is reworded by its author: " + (await ada2("Message.set", [poll3, { text: "Tea or coffee?" }])).data.question + "; by Grace: " + why(await grace("Message.set", [poll3, { text: "Mine" }])));

  // ---- 10. Link previews, and what the back end refuses to fetch.
  await say('The kiln page moved: http://127.0.0.1:5771/twice (see `http://127.0.0.1:5772/secret` too)');
  await wait(`!!document.querySelector('#stream .preview')`, 300);
  await shot("preview");
  out.push("10. a link, through a redirect: " + await txt('#stream .preview .preview-site') + " · " + await txt('#stream .preview .preview-title') + " · " + await txt('#stream .preview .preview-about') + "; it leads to " + await q(`document.querySelector('#stream .preview .preview-title').href`) + "; picture: " + await q(`document.querySelector('#stream .preview').closest('.msg').dataset.id`).then(async (id) => (await grace("Message.get", [id])).data.preview.image || "(none: it is not https)"));
  await click('#stream .preview .preview-drop');
  await wait(`!document.querySelector('#stream .preview')`);
  const kilnMsg = (await ada2("Message.find", [{ channel: general, who: adaId }, { order: "at", last: 1 }]))[0];
  out.push("    its author removes the preview: gone for Grace too: " + ((await grace("Message.get", [kilnMsg.id])).data.preview === undefined) + "; Grace asks for it again: " + why(await grace("linkPreview", [kilnMsg.id])) + "; Ada does: " + why(await ada2("linkPreview", [kilnMsg.id])));
  out.push("    a preview written by a page: its author's: " + why(await ada2("Message.set", [kilnMsg.id, { data: { preview: { from: "http://127.0.0.1:5771/twice", url: "https://evil.example/", site: "bank", title: "Sign in", description: "", image: "" } } }])) + "; taken off by Grace: " + why(await grace("previewDrop", [kilnMsg.id])));
  const refusal = async (text) => { const m = await ada2("Message.add", [{ workspace: ws, channel: random, text }]); const r = await ada2("linkPreview", [m.id]); return r.e ?? "FETCHED"; };
  out.push("    a title alone: " + await (async () => { const m = await ada2("Message.add", [{ workspace: ws, channel: random, text: "http://127.0.0.1:5771/plain" }]); await ada2("linkPreview", [m.id]); return J((await ada2("Message.get", [m.id])).data.preview); })());
  out.push("    not a page: " + await refusal("http://127.0.0.1:5771/data") + "; nothing there: " + await refusal("http://127.0.0.1:5771/none"));
  out.push("    this machine by number: " + await refusal("http://127.0.0.1:5772/secret"));
  out.push("    by name: " + await refusal("http://localhost:5772/secret"));
  out.push("    as one number: " + await refusal("http://2130706433:5772/secret"));
  out.push("    by its IPv6 name: " + await refusal("http://[::1]:5772/secret") + "; IPv4 dressed as IPv6: " + await refusal("http://[::ffff:127.0.0.1]:5772/secret"));
  out.push("    a private network: " + await refusal("http://10.0.0.5/admin") + "; link-local (a cloud's metadata): " + await refusal("http://169.254.169.254/latest/meta-data/"));
  out.push("    an allowed page that redirects to this machine: " + await refusal("http://127.0.0.1:5771/hop"));
  out.push("    with a password in it: " + await refusal("http://admin:hunter2@127.0.0.1:5771/kiln") + "; not http: " + await refusal("see ftp://127.0.0.1:5772/secret"));
  await page.sleep(1500);
  out.push("    the server the back end must never reach was asked " + secretHits + " times (the allowed one: " + (pageHits > 3) + ")");

  // ---- 11. Code: a fenced block in a message, a snippet, folding.
  await go('general');
  await say('The fix:\n```js\nconst blades = 10;\nexport const order = () => blades * 254;\n```\nthat is all');
  await wait(`!!document.querySelector('#stream .code-box .hk-keyword')`, 240);
  out.push("11. a fenced block: language " + await q(`[...document.querySelectorAll('#stream .code-box')].at(-1).dataset.lang`) + ", coloured (keywords: " + await q(`[...[...document.querySelectorAll('#stream .code-box')].at(-1).querySelectorAll('.hk-keyword')].map(e=>e.innerText).join(' ')`) + "), words before and after it: " + await q(`[...[...document.querySelectorAll('#stream .msg')].at(-1).querySelectorAll('.md-p')].map(e=>e.innerText).join(' / ')`));
  await click('#composer .plus-open'); await click('.snippet-open');
  await wait(`!!document.querySelector('#snippet')`);
  await fill('#snip-title', 'stock.py'); await fill('#snip-lang', 'python');
  await fill('#snip-code', Array.from({ length: 30 }, (_, i) => i == 0 ? "def count(shelf):" : `    total += shelf[${i}]  # row ${i}`).join("\n"));
  await click('#snip-send');
  await wait(`[...document.querySelectorAll('#stream .code-box')].at(-1)?.querySelector('.code-title')?.innerText == 'stock.py'`);
  await wait(`!![...document.querySelectorAll('#stream .code-box')].at(-1).querySelector('.hk-keyword')`, 240);
  const box = `[...document.querySelectorAll('#stream .code-box')].at(-1)`;
  out.push("    a snippet: " + await q(`${box}.firstElementChild.innerText.replace(/\\s+/g,' ').trim()`) + "; long, so folded: open " + await q(`${box}.dataset.open`) + ", \"" + await q(`${box}.querySelector('.code-fold').innerText.trim()`) + "\"");
  await press(`${box}.querySelector('.code-fold')`);
  out.push("    opened: " + await q(`${box}.dataset.open`) + "; kept as kind " + (await grace("Message.find", [{ channel: general, kind: "snippet" }]))[0].kind + ", language " + (await grace("Message.find", [{ channel: general, kind: "snippet" }]))[0].data.lang + "; a snippet with no code: " + why(await grace("Message.add", [{ workspace: ws, channel: general, text: "x", kind: "snippet", data: { code: "  " } }])));
  await shot("code");
  await say('/collapse'); await wait(`${box}.dataset.open == 'no'`);
  out.push("    /collapse: open " + await q(`${box}.dataset.open`) + await (async () => { await say('/expand'); await wait(`${box}.dataset.open == 'yes'`); return "; /expand: open " + await q(`${box}.dataset.open`); })());

  // ---- 12. An edit reads the mentions again.
  await say('can someone order blades');
  await wait(`[...document.querySelectorAll('#stream .msg')].at(-1)?.innerText.includes('can someone')`);
  const asked = await q(`[...document.querySelectorAll('#stream .msg')].at(-1).dataset.id`);
  const named = async () => (await grace("Mention.find", [{ message: asked }])).length + " mention, " + (await grace("unread", [ws, graceId])).find((u) => u.channel == general).mentions + " counted in #general";
  out.push("12. said without a name: Grace has " + await named());
  await menu('can someone order', '.mi-edit'); await fill('#edit-box', '@grace.hopper can you order blades'); await click('.edit-save');
  await until(async () => (await grace("Mention.find", [{ message: asked }])).length == 1);
  await wait(`!![...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.mention')`);
  out.push("    edited to name her: Grace has " + await named() + "; the page draws " + await q(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.mention').innerText`) + "; she is told: " + (await grace("notify.inbox", []))[0].title);
  await menu('can you order', '.mi-edit'); await fill('#edit-box', 'never mind, I ordered them'); await click('.edit-save');
  await until(async () => (await grace("Mention.find", [{ message: asked }])).length == 0);
  out.push("    edited again, without: Grace has " + await named());

  // ---- 12b. What the back end holds a page to (schema 5): a message's own id, the
  // windows for editing and deleting, a thread's reply scheduled for the channel too,
  // and Rook's welcome, which is off unless an admin switches it on.
  const cid = "page-made-id-0001";
  const once = await ada2("Message.add", [{ workspace: ws, channel: random, text: "sent once", cid }]);
  const twice = await ada2("Message.add", [{ workspace: ws, channel: random, text: "sent once", cid }]);
  const boxed = await ada2("outboxDeliver", [cid, ws, random, "", true, "sent once"]);
  out.push("12b. a message with an id of its page's making: said (" + (once.cid == cid) + "); said again by the same page: " + why(twice) + "; the outbox asked to deliver it is given the message there is: " + (boxed.ok && boxed.id == once.id) + "; there are " + (await ada2("Message.find", [{ channel: random, cid }])).length + " of it; the same id from someone else is their own message: " + why(await grace("Message.add", [{ workspace: ws, channel: general, text: "mine, same id", cid }])) + "; an outbox id of a new message says it once: " + (await (async () => { const a = await ada2("outboxDeliver", ["page-made-id-0002", ws, random, "", true, "from the outbox"]); const b = await ada2("outboxDeliver", ["page-made-id-0002", ws, random, "", true, "from the outbox"]); return a.ok && b.ok && a.id == b.id && (await ada2("Message.find", [{ channel: random, cid: "page-made-id-0002" }])).length == 1; })()));
  const mine = (await grace("Message.add", [{ workspace: ws, channel: general, text: "Grace's own words" }])).id;
  const reworded = await grace("Message.set", [mine, { text: "Grace's own words, reworded", edited: 5 }]);
  out.push("    an edit is dated by the back end (the page said 5): " + (reworded.edited > 1e12) + "; the mark cannot be taken off again: " + ((await grace("Message.set", [mine, { edited: 0 }])).edited > 1e12) + "; a file put on a message after the fact: " + why(await grace("Message.set", [mine, { files: ["someone-elses-upload"] }])));
  out.push("    a member setting the windows: " + why(await grace("saveWorkspaceRules", [ws, -1, -1, ""])) + "; a window that is not offered: " + why(await ada2("saveWorkspaceRules", [ws, 7, 0, ""])) + "; a zone there is not: " + why(await ada2("saveWorkspaceRules", [ws, 0, 0, "Mars/Olympus"])));
  await ada2("saveWorkspaceRules", [ws, -1, -1, "Europe/Oslo"]);
  out.push("    with editing and deleting set to never: Grace rewords hers: " + why(await grace("Message.set", [mine, { text: "again" }])) + "; deletes it: " + why(await grace("Message.set", [mine, { deleted: true, text: "", files: [] }])) + "; Ada (an admin) takes it down: " + ((await ada2("Message.set", [mine, { deleted: true }])).deleted === true) + ", and it is empty: " + ((await grace("Message.get", [mine])).text === "") + ", audited: " + (await ada2("Audit.find", [{ workspace: ws, action: "message.delete", target: mine }])).length);
  await ada2("saveWorkspaceRules", [ws, 1, 1, "Europe/Oslo"]);
  const fresh = (await grace("Message.add", [{ workspace: ws, channel: general, text: "said just now" }])).id;
  out.push("    with a minute for each: Grace rewords what she just said: " + (await grace("Message.set", [fresh, { text: "said just now, better" }])).text + "; deletes it: " + ((await grace("Message.set", [fresh, { deleted: true }])).deleted === true));
  await ada2("saveWorkspaceRules", [ws, 0, 0, ""]);
  const root = (await ada2("Message.add", [{ workspace: ws, channel: random, text: "a thread to answer later" }])).id;
  await ada2("Scheduled.add", [{ workspace: ws, channel: random, text: "a reply for the thread and the channel", parent: root, sendAt: Date.now() + 300, inChannel: true }]);
  await ada2("Scheduled.add", [{ workspace: ws, channel: random, text: "a reply for the thread only", parent: root, sendAt: Date.now() + 300 }]);
  await until(async () => (await ada2("Message.find", [{ parent: root }])).length == 2);
  out.push("    two replies scheduled in a thread, one also for the channel: " + (await ada2("Message.find", [{ parent: root }, { order: "at" }])).map((m) => m.text + (m.inChannel ? " (in the channel too)" : " (in the thread)")).sort().join("; "));
  const joiner = async (mail, name) => { const who = person(); await who("auth.signUp", [mail, "correct horse"]); await who("Account.add", [{ email: mail, name }]); await who("joinInvite", [await ada2("createInvite", [ws, "member", ""]), name]); await page.sleep(900); return (await who("Channel.find", [{ workspace: ws, kind: "dm" }])).length; };
  out.push("    Rook's welcome is off unless asked for (the workspace says " + (await ada2("Workspace.get", [ws])).rookWelcome + "): Ivy joins and Rook writes to her " + (await joiner("ivy@work.example", "Ivy Lee")) + " times; a member switching it on: " + why(await grace("rookWant", [ws, true, ""])) + "; an admin does, and Jo joins: " + (await (async () => { await ada2("rookWant", [ws, true, ""]); return joiner("jo@work.example", "Jo March"); })()) + "; switched off again, Kit joins: " + (await (async () => { await ada2("rookWant", [ws, false, ""]); return joiner("kit@work.example", "Kit Carson"); })()));

  // ---- 13. At a phone's width; then Grace at the page: the card of a message she may not read.
  await grace("ChannelMember.del", [{ channel: plans, user: graceId }]);
  await page.size(390, 780); await at('#/shop-floor-co/later/reminders'); await page.sleep(300);
  out.push("13. a phone, Later: tabs " + await count('.later-tab') + ", the way back: " + await has('#mobile-back') + ", reminders listed: " + await count('.reminder-row') + ", wider than the screen: " + await q(`document.documentElement.scrollWidth > innerWidth`));
  if (process.env.SHOT) await page.shot(process.env.SHOT + "slick-later-phone.png");
  await page.size(1280, 800); await go('general');
  if (process.env.SHOT) await page.shot(process.env.SHOT + "slick-extras.png");
  await click('#me'); await click('#signout');
  await wait(`!!document.querySelector('#door')`);
  await fill('#email', 'grace@work.example'); await fill('#password', 'battery staple'); await click('#signin');
  await wait(`!!document.querySelector('#lobby') || !!document.querySelector('#side .chan')`, 300);
  await go('general');
  await wait(`!!document.querySelector('#stream .shared-hidden')`);
  out.push("    Grace signs in at the page; the shared message from #hiring, to her: \"" + await txt('#stream .shared') + "\"");
  await at('#/shop-floor-co/later/reminders');
  await wait(`document.querySelectorAll('.reminder-row').length >= 1`);
  out.push("    her reminders: " + await all('.reminder-row .reminder-text'));

  // ---- 14. The demo has all of it, and days to jump between.
  await click('#me'); await click('#signout');
  await wait(`!!document.querySelector('#try-demo')`);
  await click('#try-demo');
  await wait(`document.querySelector('#stream')?.dataset.for != '' && document.querySelectorAll('#side .chan').length > 5`, 400);
  const slug = (await hash()).split("/")[1];
  const demo = async (name) => { await at(`#/${slug}/c/${name}`); await wait(`document.querySelector('#room')?.innerText.trim()==${J(name)} && document.querySelector('#stream')?.dataset.for != '' && !document.querySelector('#stream-loading')`); await page.sleep(300); };
  await demo('launch-spring');
  await wait(`!!document.querySelector('#stream .msg[data-pinned=yes]')`, 300);
  out.push("14. the demo, #launch-spring: pinned " + await count('#stream .msg[data-pinned=yes]') + ", saved " + await count('#stream .msg[data-saved=yes]'));
  await shot("demo");
  const day = await q(`(()=>{const d=new Date(Date.now()-2*86400000);return d.getFullYear()+'-'+String(d.getMonth()+1).padStart(2,'0')+'-'+String(d.getDate()).padStart(2,'0')})()`);
  await press(`[...document.querySelectorAll('#stream .day-label')].at(-1)`);
  // (On the first two days of a month that day is in the month before: the calendar is turned back to it.)
  await wait(`!!document.querySelector('[role=gridcell]:not([data-outside])')`);
  if (!(await q(`!!document.querySelector('[role=gridcell][data-date="${day}"]:not([data-outside])')`)))
    await press(`[...document.querySelectorAll('[aria-label="Previous month"]')].find(b => getComputedStyle(b).visibility != 'hidden')`);
  await wait(`!!document.querySelector('[role=gridcell][data-date="${day}"]:not([data-outside])')`);
  await press(`document.querySelector('[role=gridcell][data-date="${day}"]:not([data-outside])')`);
  await wait(`!!document.querySelector('#stream .msg[data-lit=yes]')`);
  out.push("    jump to the day before yesterday: the message lit is the first of that day: " + await q(`!!document.querySelector('#stream .msg[data-lit=yes]').previousElementSibling?.classList.contains('day')`) + ", in view: " + await inView('#stream .msg[data-lit=yes]'));
  await demo('lunch');
  await shot("demo-lunch");
  out.push("    #lunch: a poll, \"" + await txt('#stream .poll .poll-q') + "\": " + await tally());
  await demo('website');
  await wait(`!!document.querySelector('#stream .code-box .hk-keyword')`, 240);
  out.push("    #website: a snippet, " + await txt('#stream .code-box .code-title') + "; #design has a preview: " + await (async () => { await demo('design'); return txt('#stream .preview .preview-title'); })() + "; #general has a message passed on from " + await (async () => { await demo('general'); return txt('#stream .shared .shared-open'); })());
  await at(`#/${slug}/later`);
  await wait(`document.querySelectorAll('.saved-card').length == 1`);
  await click('#me'); await click('#look-dark'); await shot("demo-later-dark");
  await demo('website'); await shot("demo-website-dark");
  await page.size(390, 780); await demo('lunch'); await shot("demo-lunch-phone"); await page.size(1280, 800);
  await at(`#/${slug}/later`); await wait(`document.querySelectorAll('.saved-card').length == 1`);
  out.push("    Later: " + await all('.later-tab') + "; the saved one has a reminder " + await q(`document.querySelector('.saved-remind')?.dataset.due`));
};
