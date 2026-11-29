// Slick (examples/slick): calls, automation, and what the app does with no
// line. Ada (the workspace's owner) is the first browser; Bo and Cy get
// browsers of their own where a call needs them (pretend microphones and
// cameras). Dee is a member with no browser, Zed an outsider with a
// workspace of his own: both are this script, calling the back end directly.
// The script is also the web server that outgoing webhooks and a command's
// URL are sent to (port 5791), and it stops and starts the back end.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { createHmac } from "node:crypto";
import { readFileSync, existsSync } from "node:fs";

export default async (page) => {
  const out = [];
  const stop = [];
  try { await run(page, out, stop); } catch (e) { out.push("THREW: " + String(e.message).split("\n")[0]); }
  for (const f of stop) try { f(); } catch {}
  return out;
};

const J = JSON.stringify;
const only = (process.env.ONLY || "").split(",").filter(Boolean);
const part = (name) => only.length == 0 || only.includes(name);

// What a test does to one browser.
const hands = (page, out) => {
  const q = (js) => page.eval(js);
  const wait = async (js, n = 200) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); const ok = await q(js); if (!ok) out.push("   (waited in vain for: " + js.slice(0, 140) + ")"); return ok; };
  const has = (sel) => q(`!!document.querySelector(${J(sel)})`);
  const click = async (sel) => { if (!(await has(sel))) { out.push("   (nothing to press at " + sel + ")"); return; } const free = await q(`(()=>{const e=document.querySelector(${J(sel)});e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();const at=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return !!at&&(e.contains(at)||at.contains(e))})()`); if (free) await page.click(sel); else await q(`document.querySelector(${J(sel)}).click()`); await page.sleep(120); };
  const press = async (js) => { await q(`(${js}).click()`); await page.sleep(150); };
  const fill = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${J(sel)});e.focus();e.value=${J(v)};e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`); await page.sleep(70); };
  const txt = (sel) => q(`(document.querySelector(${J(sel)})?.innerText ?? '(none)').replace(/\\s+/g,' ').trim()`);
  const all = (sel, f = "e=>e.innerText.replace(/\\s+/g,' ').trim()") => q(`[...document.querySelectorAll(${J(sel)})].map(${f}).join(' | ')`);
  const count = (sel) => q(`document.querySelectorAll(${J(sel)}).length`);
  const at = async (h) => { await q(`location.hash = ${J(h)}`); await page.sleep(300); };
  const shot = async (name) => { if (process.env.SHOT) { await page.sleep(300); await page.shot(process.env.SHOT + "auto-" + name + ".png"); } };
  const say = async (text) => { await fill('#composer .draft', text); await page.sleep(60); await click('#composer .draft'); await page.key("Enter"); await page.sleep(200); };
  const toastSaid = () => q(`[...document.querySelectorAll('body > [role=status] > *')].map(e=>e.innerText.replace(/\\s+/g,' ').trim()).join(' / ') || '(no note)'`);
  const rpc = (name, args) => q(`fetch('/rpc/${name}',{method:'POST',headers:{'content-type':'application/json'},body:${J(J(args))}}).then(r=>r.json()).then(j=>j.e!==undefined?{e:j.e}:j.v)`);
  const menu = async (label) => { await press(`[...document.querySelectorAll('[role=menuitem], [popover] button')].filter(b=>b.offsetParent!==null||b.closest(':popover-open')).find(b=>b.innerText.trim().startsWith(${J(label)}))`); };
  return { page, q, wait, has, click, press, fill, txt, all, count, at, shot, say, toastSaid, rpc, menu, sleep: (ms) => page.sleep(ms) };
};

const run = async (page, out, stop) => {
  const A = hands(page, out);
  const base = await A.q(`location.origin`);
  const person = () => { let cookie = ""; const f = async (name, args) => { const r = await fetch(base + "/rpc/" + name, { method: "POST", headers: { "content-type": "application/json", cookie }, body: J(args) }); const c = r.headers.get("set-cookie"); if (c) cookie = c.split(";")[0]; const j = await r.json(); return j.e !== undefined ? { e: j.e } : j.v; }; f.cookie = () => cookie; return f; };
  const dee = person(), zed = person(), ada2 = person();
  const why = (r) => (r && r.e !== undefined ? "refused (" + r.e + ")" : "ALLOWED");
  const ids = (s) => String(s).replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "ID");
  const clock = (s) => String(s).replace(/\d+:\d{2}(:\d{2})?(\s?[AP]M)?/g, "N:NN").replace(/\b\d+ (s|min)\b/g, "N $1");
  // (While the back end is down on purpose, or a call is refused on purpose, the console says so: those lines are the test's own doing.)
  const quiet = (p, pattern) => { for (let i = p.events.length - 1; i >= 0; i--) { const e = p.events[i]; const said = e.method === "Runtime.consoleAPICalled" ? e.params.args.map((a) => String(a.description || a.value)).join(" ") : (e.method === "Runtime.exceptionThrown" ? String(e.params.exceptionDetails.exception?.description) : ""); if (said && pattern.test(said)) p.events.splice(i, 1); } };

  await page.size(1280, 800);
  await A.wait(`!!document.querySelector('#door')`);
  // ---- 0. Ada and her workspace; Bo and Cy members with browsers of their own, Dee a member, Zed outside.
  await A.click('#tab-up'); await A.fill('#fullname', 'Ada Lovelace'); await A.fill('#email', 'ada@work.example'); await A.fill('#password', 'correct horse'); await A.click('#signup');
  await A.wait(`!!document.querySelector('#lobby')`);
  await A.fill('#space-name', 'Harbour Crew'); await A.click('#space-create');
  await A.wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
  await ada2("auth.signIn", ["ada@work.example", "correct horse"]);
  const ws = (await ada2("Workspace.find", [{}]))[0].id;
  const adaId = (await ada2("auth.me", [])).id;
  const general = (await ada2("Channel.one", [{ workspace: ws, name: "general" }])).id;
  const random = (await ada2("Channel.one", [{ workspace: ws, name: "random" }])).id;
  const plans = (await ada2("Channel.add", [{ workspace: ws, name: "plans", private: true }])).id;
  // Another person, in a browser of their own: an account, a seat in the workspace, the page open.
  const browser = async (email, name) => {
    const p = await page.another(base + "/");
    const H = hands(p, out);
    await p.size(1100, 760);
    await H.wait(`!!document.querySelector('#door')`);
    const code = await ada2("createInvite", [ws, "member", ""]);
    const me = await H.rpc("auth.signUp", [email, "correct horse"]);
    await H.rpc("Account.add", [{ email, name }]);
    await H.rpc("joinInvite", [code, name]);
    await H.q(`location.hash = '#/harbour-crew/c/general'`);
    await p.reload();
    await H.wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
    H.id = me.id;
    return H;
  };
  const deeId = (await dee("auth.signUp", ["dee@work.example", "correct horse"])).id;
  await dee("Account.add", [{ email: "dee@work.example", name: "Dee Dee" }]);
  await dee("joinInvite", [await ada2("createInvite", [ws, "member", ""]), "Dee Dee"]);
  await zed("auth.signUp", ["zed@elsewhere.example", "tr0ub4dor&3"]);
  await zed("Account.add", [{ email: "zed@elsewhere.example", name: "Zed" }]);
  await zed("createWorkspace", ["Elsewhere", "Zed"]);
  out.push("0. Ada's workspace; Dee is a member (not in #plans), Zed is outside it");

  // ---- The back end, stopped and started again (with what all.sh started it with).
  let child = null;
  const down = () => { if (child) child.kill(); else process.kill(+process.env.BACK_PID); };
  const up = async () => {
    child = spawn("bun", ["server/main.js", "--port", new URL(base).port], { cwd: process.env.BACK_DIR, env: { ...process.env, MOTE_DATA: process.env.BACK_DATA, MOTE_CALL_RECHECK: "2", SLICK_HOOK_ALLOW: "127.0.0.1:5791", SLICK_HOOK_RATE: "8", SLICK_HOOK_RETRY_MS: "400", SLICK_WELCOME: "on", SLICK_URL: base }, stdio: "ignore" });
    for (let i = 0; i < 100; i++) { try { await fetch(base + "/rpc/siteAddress", { method: "POST", body: "[]" }); return; } catch { await page.sleep(50); } }
  };
  stop.push(() => child && child.kill());
  const ctx = { page, A, out, stop, base, ws, adaId, general, random, plans, browser, dee, deeId, zed, ada2, why, ids, clock, quiet, person, down, up };
  if (part("hooks")) await hooks(ctx);
  if (part("auto")) await auto(ctx);
  if (part("calls")) await calls(ctx);
  if (part("agent")) await agent(ctx);
  if (part("offline")) await offline(ctx);
};

// ---- Incoming webhooks.
const hooks = async ({ page, A, out, base, ws, general, random, dee, zed, ada2, why, ids, clock }) => {
  const post = async (url, body, headers = { "content-type": "application/json" }) => { const r = await fetch(url, { method: "POST", headers, body: typeof body == "string" ? body : J(body) }); const t = await r.text(); let j = null; try { j = JSON.parse(t); } catch {} return { status: r.status, json: j, text: t, retry: r.headers.get("retry-after") }; };
  const said = (r) => r.status + " " + (r.json ? (r.json.ok ? "ok" : r.json.error) : r.text.slice(0, 60));
  const lastMsg = (H, n = 1) => H.q(`[...document.querySelectorAll('#stream .msg')].slice(-${n}).map(m=>(m.querySelector('.msg-name')?.innerText??'…')+(m.querySelector('.msg-name')?.parentElement.innerText.includes('app')?' [app]':'')+': '+(m.querySelector('.msg-text')?.innerText.replace(/\\s+/g,' ').trim()??'')).join(' | ')`);
  await A.at('#/harbour-crew/automation');
  await A.wait(`!!document.querySelector('#auto-hooks')`);
  out.push("H1. Apps and automation, for an admin: " + await A.all('.auto-tab') + "; nothing yet: " + await A.txt('#auto-hooks .auto-empty'));
  await A.shot("hooks-empty");
  await A.click('#hook-new');
  await A.click('#hook-save');
  out.push("   a webhook with no name: " + await A.txt('#hook-why'));
  await A.fill('#hook-name-in', 'Builds'); await A.fill('#hook-icon-in', '🔧');
  await A.q(`(()=>{const s=document.querySelector('#hook-chan-in select, select#hook-chan-in');s.value=${J(general)};s.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await A.click('#hook-save');
  await A.wait(`!!document.querySelector('#hook-shown .auto-copy-value')`);
  const address = await A.txt('#hook-shown .auto-copy-value');
  out.push("   made: its address is shown once, " + address.replace(/[a-f0-9]{48}/, "<48 hex>") + "; with a command to try it: " + (await A.all('#hook-shown .auto-copy-value')).includes("curl -X POST"));
  await A.shot("hook-shown");
  await A.click('#hook-shown-done');
  await A.wait(`document.querySelectorAll('.hook-card').length == 1`);
  out.push("   the list: " + await A.txt('.hook-card .hook-name') + " · " + await A.txt('.hook-card .hook-about') + "; the address is nowhere in the page any more: " + !(await A.q(`document.body.innerHTML.includes(${J(address.split('/').at(-1))})`)));
  const kept = (await ada2("Webhook.find", [{ workspace: ws }]))[0];
  out.push("   what an admin's page can read of the row: " + Object.keys(kept).sort().join(", "));
  // ---- What it takes.
  const r1 = await post(address, { text: "Build **412** passed in 3 min. <https://ci.example/412|See the log>" });
  const r2 = await post(address, { text: "Deploy started", username: "Deploys", icon: "🚀" });
  const r3 = await post(address, "text=Form+says+hello%21+caf%C3%A9&username=Forms", { "content-type": "application/x-www-form-urlencoded" });
  const r4 = await post(address, "payload=" + encodeURIComponent(J({ text: "From a payload field" })), { "content-type": "application/x-www-form-urlencoded" });
  const r5 = await post(address, { blocks: [{ type: "header", text: "Nightly report" }, { type: "section", text: { text: "All green." }, fields: [{ title: "Tests", value: "1,204" }, { title: "Took", value: "6 min" }] }, { type: "divider" }, { type: "context", text: "from the build farm" }] });
  const r6 = await post(address, "Just words, as plain text", { "content-type": "text/plain" });
  out.push("H2. posts: JSON " + said(r1) + "; a username and an icon " + said(r2) + "; a form " + said(r3) + "; a form's payload " + said(r4) + "; blocks " + said(r5) + "; plain text " + said(r6));
  await A.at('#/harbour-crew/c/general');
  await A.wait(`document.querySelectorAll('#stream .msg').length >= 6`);
  out.push("   in #general: " + await lastMsg(A, 6));
  out.push("   the link written as other services write one is a link: " + await A.q(`[...document.querySelectorAll('#stream .msg .md-link')].map(a=>a.innerText+' → '+a.getAttribute('href')).join()`) + "; the blocks are drawn as marks: " + await A.q(`(()=>{const m=[...document.querySelectorAll('#stream .msg')].find(m=>m.innerText.includes('Nightly report'));return m.querySelectorAll('strong, b').length+' bold, '+m.querySelectorAll('li').length+' list items'})()`));
  await A.shot("hook-messages");
  // ---- What it refuses, and how it says so.
  const bad = [];
  bad.push("not JSON: " + said(await post(address, "{nope")));
  bad.push("nothing to say: " + said(await post(address, { text: "   " })));
  bad.push("text that is not text: " + said(await post(address, { text: { a: 1 } })));
  bad.push("a list: " + said(await post(address, [1, 2])));
  bad.push("an icon that is markup: " + said(await post(address, { text: "x", icon: "<img src=x>" })));
  bad.push("70 KB: " + said(await post(address, { text: "x".repeat(70000) })));
  bad.push("9000 letters: " + said(await post(address, { text: "y".repeat(9000) })));
  bad.push("a token nobody has: " + said(await post(base + "/hooks/" + "0".repeat(48), { text: "x" })));
  bad.push("a token of the wrong shape: " + said(await post(base + "/hooks/abc", { text: "x" })));
  out.push("H3. refused: " + bad.join("; "));
  const got = await fetch(address);
  out.push("   a GET explains the address and changes nothing: " + got.status + " \"" + (await got.text()).split("\n")[0] + "\"; a GET of a token nobody has says the same: " + ((await (await fetch(base + "/hooks/" + "0".repeat(48))).text()).split("\n")[0].length > 20));
  // (A signed-in admin's cookie opens nothing: only the token does.)
  out.push("   an admin's cookie with a wrong token: " + said(await post(base + "/hooks/" + "1".repeat(48), { text: "x" }, { "content-type": "application/json", cookie: ada2.cookie() })));
  // ---- The limit: eight a minute in this run (SLICK_HOOK_RATE).
  let last = null, n = 0;
  for (let i = 0; i < 6; i++) { last = await post(address, { text: "burst " + i }); if (last.status == 200) n++; }
  out.push("H4. six more at once (six were said already; the limit here is eight a minute): " + n + " said, then " + said(last) + ", retry-after " + last.retry);
  // ---- Who may manage them.
  out.push("H5. Dee (a member) reads " + (await dee("Webhook.find", [{ workspace: ws }])).length + " webhooks, makes one: " + why(await dee("hookCreate", [ws, general, "Mine", "📮"])) + ", makes a new address for this one: " + why(await dee("hookRotate", [kept.id])) + ", reads its log: " + (await dee("HookLog.find", [{ hook: kept.id }])).length + " lines, removes it by the model: " + (await dee("Webhook.del", [kept.id])) + "; Zed (outside): " + why(await zed("hookCreate", [ws, general, "Mine", "📮"])) + ", " + why(await zed("hookTest", [kept.id])));
  // ---- The log, pause, a new address, removal.
  await A.at('#/harbour-crew/automation/hooks');
  await A.wait(`!!document.querySelector('.hook-card')`);
  await A.click('.hook-log-open');
  await A.wait(`document.querySelectorAll('.hook-log-row').length > 5`);
  out.push("H6. the log, newest first: " + clock((await A.all('.hook-log-row')).split(' | ').slice(0, 4).join(' | ')));
  await A.shot("hook-log");
  await A.press(`[...document.querySelectorAll('#hook-log button')].find(b=>b.innerText.trim()=='Close')`);
  await A.sleep(200);
  await A.click('.hook-active');
  await A.wait(`document.querySelector('.hook-card').dataset.active == 'no'`);
  out.push("   paused: a post now is " + said(await post(address, { text: "while paused" })) + "; the card says " + await A.q(`[...document.querySelectorAll('.hook-card *')].filter(e=>e.children.length==0).map(e=>(e.innerText||'').trim()).filter(t=>t=='paused')[0] ?? '(nothing)'`));
  await A.click('.hook-active');
  await A.wait(`document.querySelector('.hook-card').dataset.active == 'yes'`);
  await A.click('.hook-rotate');
  await A.wait(`!!document.querySelector('#hook-shown .auto-copy-value')`);
  const address2 = await A.txt('#hook-shown .auto-copy-value');
  await A.click('#hook-shown-done');
  out.push("   a new address: different " + (address2 != address) + "; the old one answers " + said(await post(address, { text: "old" })) + ", the new one " + said(await post(address2, { text: "new" })).replace("429 too many messages: 8 a minute at most", "is known (429: the minute's limit is still on)"));
  await A.click('.hook-remove'); await A.click('#hook-remove-yes button, button#hook-remove-yes');
  await A.wait(`document.querySelectorAll('.hook-card').length == 0`);
  out.push("   removed: the address answers " + said(await post(address2, { text: "gone" })) + "; what it said stays in #general: " + (await ada2("Message.find", [{ channel: general, kind: "bot" }])).length + " messages; its app is out of the directory: " + !(await ada2("Profile.find", [{ workspace: ws }])).some((p) => p.name == "Builds"));
};

// ---- Event subscriptions, commands, Rook, workflows.
const auto = async ({ page, A, out, stop, base, ws, adaId, general, random, plans, dee, deeId, zed, ada2, why, ids, clock, quiet, person, down, up }) => {
  const sel = async (H, css, value) => { await H.q(`(()=>{const s=document.querySelector(${J(css)});const e=s.tagName=='SELECT'?s:s.querySelector('select');e.value=${J(value)};e.dispatchEvent(new Event('change',{bubbles:true}))})()`); await H.sleep(120); };
  const lastMsg = (H, n = 1) => H.q(`[...document.querySelectorAll('#stream .msg')].slice(-${n}).map(m=>(m.querySelector('.msg-name')?.innerText??'…')+(m.querySelector('.msg-name')?.parentElement.innerText.includes('app')?' [app]':'')+': '+(m.querySelector('.msg-text')?.innerText.replace(/\\s+/g,' ').trim()??'')).join(' | ')`);
  // ---- The other end: what subscriptions and commands are sent to.
  const got = [];
  let failing = 0;
  const receiver = createServer((req, res) => {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      const sig = req.headers["x-slick-signature"] || "";
      got.push({ url: req.url, body, sig, event: req.headers["x-slick-event"], delivery: req.headers["x-slick-delivery"], cookie: req.headers.cookie || "" });
      if (req.url == "/in" && failing > 0) { failing--; res.writeHead(503); return res.end("busy"); }
      if (req.url == "/ticket") { const j = JSON.parse(body); res.writeHead(200, { "content-type": "application/json" }); return res.end(J({ text: `Ticket **${j.args || "?"}**: open, with ${j.user.name}. Asked in #${j.channel.name}.` })); }
      if (req.url == "/broken") { res.writeHead(500); return res.end("no"); }
      // (An address that is allowed, and leads into the back end's own network.)
      if (req.url == "/hop") { res.writeHead(307, { location: "http://127.0.0.1:5792/secret" }); return res.end(); }
      if (req.url == "/moved") { res.writeHead(302, { location: "http://127.0.0.1:5792/secret" }); return res.end(); }
      res.writeHead(200, { "content-type": "application/json" }); res.end('{"ok":true}');
    });
  }).listen(5791, "127.0.0.1");
  let inner = 0;
  const secretSrv = createServer((req, res) => { inner++; res.writeHead(200); res.end("the back end's own network"); }).listen(5792, "127.0.0.1");
  stop.push(() => receiver.close(), () => secretSrv.close());
  const untilGot = async (test, n = 200) => { for (let i = 0; i < n; i++) { if (got.some(test)) return true; await page.sleep(50); } out.push("   (nothing arrived for " + String(test).slice(0, 100) + ")"); return false; };
  const signed = (g, secret) => { const m = /^t=(\d+),v1=([0-9a-f]{64})$/.exec(g.sig); return !!m && createHmac("sha256", secret).update(m[1] + "." + g.body).digest("hex") == m[2]; };

  // ---- E. Event subscriptions.
  await A.at('#/harbour-crew/automation/events');
  await A.wait(`!!document.querySelector('#auto-events')`);
  await A.click('#sub-new');
  await A.fill('#sub-name-in', 'Order desk');
  const tryUrl = async (u) => { await A.fill('#sub-url-in', u); await A.click('#sub-save'); await A.wait(`document.querySelector('#sub-why').innerText.trim() != ''`); const w = await A.txt('#sub-why'); await A.fill('#sub-url-in', ''); return u + " → " + w; };
  const refused = [];
  for (const u of ["http://example.com/hook", "https://localhost/hook", "https://127.0.0.1:5792/x", "https://10.1.2.3/x", "https://192.168.1.1/x", "https://169.254.169.254/latest", "https://user:pw@example.com/x", "https://[::1]/x", "https://2130706433/x", "https://intranet/x", "http://127.0.0.1:5792/x"]) refused.push(await tryUrl(u));
  out.push("E1. addresses a subscription may not have: " + refused.join("; "));
  out.push("   none of them was asked for anything: " + (inner == 0));
  // (Each refusal is the action's failure, which the page shows and Mote also writes to the console.)
  quiet(page, /that address|an address|write the address/);
  await A.press(`document.querySelector('.sub-event[data-event="reaction.added"]')`);
  await A.press(`document.querySelector('.sub-event[data-event="member.joined"]')`);
  await A.fill('#sub-url-in', 'http://127.0.0.1:5791/in'); await A.click('#sub-save');
  await A.wait(`!!document.querySelector('#sub-shown .auto-copy-value')`);
  const secret = await A.txt('#sub-shown .auto-copy-value');
  await A.shot("sub-secret");
  await A.click('#sub-shown-done');
  await A.wait(`document.querySelectorAll('.sub-card').length == 1`);
  out.push("E2. the test's own receiver (named in SLICK_HOOK_ALLOW) is taken; its secret is shown once (" + secret.length + " hex); the card: " + await A.txt('.sub-card .sub-name') + " " + await A.txt('.sub-card .sub-about') + " · " + await A.q(`[...document.querySelectorAll('.sub-card *')].filter(e=>e.children.length==0).map(e=>(e.innerText||'').trim()).filter(t=>/^(A message|A reaction|Someone joins)/.test(t)).join(', ')`));
  // A message, a reaction, a join: each arrives signed.
  const said = await ada2("Message.add", [{ workspace: ws, channel: general, text: "Two kayaks for the Tromsø order" }]);
  await untilGot((g) => g.event == "message.posted");
  const m1 = got.find((g) => g.event == "message.posted"); const b1 = JSON.parse(m1.body);
  out.push("E3. a message in #general arrives: " + b1.type + " in #" + b1.channel.name + " of " + b1.workspace.slug + ", \"" + b1.message.text + "\" by " + b1.message.user.name + " (@" + b1.message.user.handle + "); signed with the secret: " + signed(m1, secret) + ", not with another: " + signed(m1, "0".repeat(48)) + "; no cookie rides along: " + (m1.cookie == ""));
  await dee("Reaction.add", [{ workspace: ws, channel: general, message: said.id, emoji: "🛶" }]);
  await untilGot((g) => g.event == "reaction.added");
  const b2 = JSON.parse(got.find((g) => g.event == "reaction.added").body);
  await dee("ChannelMember.add", [{ workspace: ws, channel: random, user: deeId }]);
  await untilGot((g) => g.event == "member.joined");
  const b3 = JSON.parse(got.find((g) => g.event == "member.joined").body);
  out.push("   a reaction: " + b2.reaction.emoji + " by " + b2.reaction.user.name + "; a join: " + b3.user.name + " in #" + b3.channel.name);
  // What is nobody else's business is not sent.
  const before = got.length;
  await ada2("Message.add", [{ workspace: ws, channel: plans, text: "The offer for the second builder" }]);
  const dm = await ada2("openDm", [ws, [deeId]]);
  await ada2("Message.add", [{ workspace: ws, channel: dm, text: "Between us" }]);
  await page.sleep(1200);
  out.push("E4. a message in a private channel and one in a DM: " + (got.length - before) + " sent on (the subscription is to every public channel)");
  // The other end is down twice: tried again, further apart, and the log says so.
  failing = 2;
  await ada2("Message.add", [{ workspace: ws, channel: general, text: "Is the pontoon free on Thursday?" }]);
  await untilGot(() => got.filter((x) => x.body.includes("pontoon free")).length >= 3, 400);
  const tries = got.filter((x) => x.body.includes("pontoon free"));
  out.push("E5. the other end answers 503 twice: the same delivery came " + tries.length + " times (one id: " + (new Set(tries.map((t) => t.delivery)).size == 1) + "), each signed afresh: " + (new Set(tries.map((t) => t.sig)).size == tries.length && tries.every((t) => signed(t, secret))));
  await A.click('.sub-log-open');
  await A.wait(`[...document.querySelectorAll('.sub-log-row')].some(r=>r.innerText.includes('3 tries'))`);
  out.push("   the log: " + clock((await A.all('.sub-log-row')).split(' | ').slice(0, 2).join(' | ')));
  await A.shot("sub-log");
  await A.press(`[...document.querySelectorAll('#sub-log button')].find(b=>b.innerText.trim()=='Close')`);
  // Stopped with one waiting: it is sent when the back end is back.
  failing = 1000;
  await ada2("Message.add", [{ workspace: ws, channel: general, text: "Sent while the receiver was down" }]);
  await untilGot((g) => g.body.includes("receiver was down"));
  down(); await page.sleep(500);
  failing = 0;
  const n1 = got.filter((x) => x.body.includes("receiver was down")).length;
  await up();
  await untilGot(() => got.filter((x) => x.body.includes("receiver was down")).length > n1, 400);
  await A.sleep(1500); quiet(page, /Failed to load|WebSocket|ERR_CONNECTION|fetch|could not be done|live:|is already|unique/i);
  out.push("E6. the back end is stopped while a delivery waits to be tried again, and started: it arrives (" + (got.filter((x) => x.body.includes("receiver was down")).length > n1) + "), the one delivery in all its tries (" + (new Set(got.filter((x) => x.body.includes("receiver was down")).map((t) => t.delivery)).size == 1) + ")");
  // A ping, pause, who may.
  await A.click('.sub-ping');
  await untilGot((g) => g.event == "ping");
  await A.wait(`[...document.querySelectorAll('.sub-log-row')].some(r=>r.dataset.event=='ping' && r.dataset.state=='done')`);
  out.push("E7. a ping from the page arrives (" + JSON.parse(got.find((g) => g.event == "ping")?.body ?? '{"subscription":{}}').subscription.name + ") and is in the log as " + await A.q(`[...document.querySelectorAll('.sub-log-row')].find(r=>r.dataset.event=='ping')?.dataset.status`));
  await A.press(`[...document.querySelectorAll('#sub-log button')].find(b=>b.innerText.trim()=='Close')`);
  await A.click('.sub-active'); await A.wait(`[...document.querySelectorAll('.sub-card *')].some(e=>e.children.length==0 && (e.innerText||'').trim()=='paused')`);
  const n2 = got.length;
  await ada2("Message.add", [{ workspace: ws, channel: general, text: "Said while it was paused" }]);
  await page.sleep(900);
  out.push("   paused: " + (got.length - n2) + " sent");
  await A.click('.sub-active'); await A.sleep(300);
  const subId = await A.q(`document.querySelector('.sub-card').dataset.id`);
  const deesOwn = (await dee("Channel.add", [{ workspace: ws, name: "dees-own", private: true }])).id;
  out.push("   Dee (a member) reads " + (await dee("Subscription.find", [{ workspace: ws }])).length + " subscriptions and " + (await dee("Delivery.find", [{ sub: subId }])).length + " deliveries; subscribes an address: " + why(await dee("subCreate", [ws, { name: "x", url: "http://127.0.0.1:5791/in", events: ["message.posted"], channels: ["*"] }])) + "; asks for a new secret: " + why(await dee("subSecret", [subId])) + "; Ada subscribes to a private channel she is not in: " + why(await ada2("subCreate", [ws, { name: "x", url: "http://127.0.0.1:5791/in", events: ["message.posted"], channels: [deesOwn] }])));

  // ---- C. Slash commands of the workspace's own.
  await A.at('#/harbour-crew/automation/commands');
  await A.wait(`!!document.querySelector('#auto-commands')`);
  await A.click('#cmd-new');
  await A.fill('#cmd-name-in', 'remind'); await A.fill('#cmd-reply-in', 'x'); await A.click('#cmd-save');
  await A.wait(`document.querySelector('#cmd-why').innerText.trim() != ''`);
  const w1 = await A.txt('#cmd-why');
  await A.fill('#cmd-name-in', 'Wi Fi'); await A.click('#cmd-save'); await A.wait(`document.querySelector('#cmd-why').innerText.includes('letter')`);
  out.push("C1. a command called /remind: " + w1 + "; one called “Wi Fi”: " + await A.txt('#cmd-why'));
  await A.fill('#cmd-name-in', 'wifi'); await A.fill('#cmd-hint-in', '[which office]'); await A.fill('#cmd-about-in', 'The guest wifi, by office');
  await A.fill('#cmd-reply-in', 'Guest wifi {args}: **Harbour-Guest**, password “low sun”. Asked by {user}.');
  await A.click('#cmd-save');
  await A.wait(`document.querySelectorAll('.cmd-card').length == 1`);
  out.push("   /wifi is made: " + await A.txt('.cmd-card'));
  await A.click('#cmd-new');
  await A.fill('#cmd-name-in', 'ticket'); await A.fill('#cmd-hint-in', 'number'); await A.fill('#cmd-about-in', 'Look a ticket up at the order desk');
  await A.press(`document.querySelector('.cmd-kind[data-kind=url]')`);
  await A.fill('#cmd-url-in', 'https://192.168.0.9/ticket'); await A.click('#cmd-save');
  await A.wait(`document.querySelector('#cmd-why').innerText.trim() != ''`);
  out.push("C2. a command that asks an address inside the network: " + await A.txt('#cmd-why'));
  await A.fill('#cmd-url-in', 'http://127.0.0.1:5791/ticket'); await A.click('#cmd-save');
  await A.wait(`!!document.querySelector('#cmd-shown .auto-copy-value')`);
  const cmdSecret = await A.txt('#cmd-shown .auto-copy-value');
  await A.click('#cmd-shown-done');
  await A.wait(`document.querySelectorAll('.cmd-card').length == 2`);
  out.push("   to the test's receiver: made, its secret shown once; the list: " + await A.all('.cmd-card', "e=>e.querySelector('.cmd-name').innerText+' '+e.querySelector('.cmd-hint').innerText+' ('+e.dataset.kind+')'"));
  await A.shot("commands");
  quiet(page, /one of Slick|a command's name|that address/);
  await A.at('#/harbour-crew/c/general');
  await A.wait(`document.querySelector('#stream')?.dataset.for != '' && !document.querySelector('#stream-loading')`);
  await A.fill('#composer .draft', '/'); await A.wait(`document.querySelectorAll('.slash-offer').length > 3`);
  out.push("C3. typing / in #general offers them beside Slick's own: " + (await A.all('.slash-offer', "e=>e.dataset.name")).split(' | ').filter((n) => ["wifi", "ticket", "rook"].includes(n)).join(', ') + "; /wifi shows its hint: " + await A.q(`[...document.querySelectorAll('.slash-offer')].filter(e=>e.dataset.name=='wifi').map(e=>e.innerText.replace(/\\s+/g,' ').trim()).join(' || ')`));
  await A.say('/wifi east dock');
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('Harbour-Guest'))`);
  out.push("   /wifi east dock: " + await lastMsg(A));
  await A.say('/ticket 4471');
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('Ticket 4471'))`);
  const t1 = got.find((g) => g.url == "/ticket"); const tb = JSON.parse(t1.body);
  out.push("   /ticket 4471: the address was sent " + tb.command + " \"" + tb.args + "\" from " + tb.user.name + " in #" + tb.channel.name + ", signed: " + signed(t1, cmdSecret) + "; and its answer is said: " + await lastMsg(A));
  await A.shot("command-answer");
  // A command whose address fails says so under the composer, and nothing is posted.
  await ada2("Command.add", [{ workspace: ws, name: "broken", kind: "url", address: "http://127.0.0.1:5791/broken" }]);
  await A.sleep(500);
  await A.say('/broken now');
  await A.wait(`!!document.querySelector('.slash-why')`);
  out.push("C4. a command whose address answers 500: \"" + await A.txt('.slash-why') + "\", and what was typed is back: " + await A.q(`document.querySelector('#composer .draft').value`));
  quiet(page, /broken|500|could not be done|cmdCall/i);
  await A.fill('#composer .draft', '');
  out.push("   Dee (a member) reads the commands: " + (await dee("Command.find", [{ workspace: ws }, { order: "name" }])).map((c) => "/" + c.name + (c.url || c.address ? " WITH ITS ADDRESS" : "")).join(", ") + ", and " + (await dee("CommandAddress.find", [{ workspace: ws }])).length + " of their addresses (Ada: " + (await ada2("CommandAddress.find", [{ workspace: ws }])).length + ", with a secret in " + (await ada2("CommandAddress.find", [{ workspace: ws }])).filter((a) => a.secret !== undefined).length + "); makes one: " + why(await dee("Command.add", [{ workspace: ws, name: "mine", reply: "x" }])) + "; removes one: " + (await dee("Command.del", [{ workspace: ws, name: "wifi" }])) + " removed; asks for a command's secret: " + why(await dee("cmdSecret", [ws, "ticket"])) + "; Ada asks for it a second time: \"" + (await ada2("cmdSecret", [ws, "ticket"])) + "\"; one of Slick's own names: " + why(await ada2("Command.add", [{ workspace: ws, name: "remind", reply: "x" }])) + "; Zed runs /ticket here: " + why(await zed("cmdCall", [ws, "ticket", "1", general, ""])) + "; Dee runs it in a channel she is not in: " + why(await dee("cmdCall", [ws, "ticket", "1", plans, ""])));
  await ada2("Command.del", [{ workspace: ws, name: "broken" }]);
  // An allowed address that leads into the back end's own network: a subscription's, a command's.
  const innerWas = inner;
  const hop = await ada2("subCreate", [ws, { name: "Hop", url: "http://127.0.0.1:5791/hop", events: ["message.posted"], channels: ["*"] }]);
  const moved = await ada2("subCreate", [ws, { name: "Moved", url: "http://127.0.0.1:5791/moved", events: ["message.posted"], channels: ["*"] }]);
  await ada2("subPing", [hop.id]); await ada2("subPing", [moved.id]);
  const ended = async (id) => { for (let i = 0; i < 100; i++) { const d = (await ada2("Delivery.find", [{ sub: id }]))[0]; if (d && d.state != "waiting" && d.state != "sending") return d.state + " after " + d.tries + (d.tries == 1 ? " try" : " tries") + " (" + d.note + ")"; if (d && d.state == "waiting" && d.tries > 0) return "to be tried again (" + d.note + ")"; await page.sleep(50); } return "(still waiting)"; };
  out.push("C5. an allowed address that redirects into the back end's own network. A subscription's (307): " + await ended(hop.id) + "; one that answers 302: " + await ended(moved.id));
  await ada2("Command.add", [{ workspace: ws, name: "inward", kind: "url", address: "http://127.0.0.1:5791/hop" }]);
  out.push("   a command's: " + why(await ada2("cmdCall", [ws, "inward", "", general, ""])) + "; the server it must never reach was asked " + (inner - innerWas) + " times; a delivery's body is not sent to the admin's page: " + ((await ada2("Delivery.find", [{ sub: hop.id }]))[0].body === undefined));
  await ada2("subRemove", [hop.id]); await ada2("subRemove", [moved.id]); await ada2("Command.del", [{ workspace: ws, name: "inward" }]);

  // ---- R. Rook.
  await A.say('/rook');
  await A.wait(`document.querySelector('#room')?.innerText.trim() == 'Rook'`);
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes("own helper"))`);
  out.push("R1. /rook leads to a conversation with Rook, which says: " + (await A.q(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-text').innerText.split('\\n')[0]`)) + " … (" + await A.q(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelectorAll('li').length`) + " things)");
  await A.shot("rook-help");
  await A.say('digest at 9');
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('your digest comes at 9:00'))`);
  out.push("   “digest at 9” written to it: " + (await A.q(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-text').innerText`)).split(" (")[0]);
  // Someone names Ada where she has not read; the digest says so.
  await dee("Message.add", [{ workspace: ws, channel: random, text: "@ada.lovelace can the order desk have Friday's list?" }]);
  await A.at('#/harbour-crew/automation/rook');
  await A.wait(`!!document.querySelector('#rook-digest-hour')`);
  out.push("R2. the Rook page knows the hour: " + clock(await A.q(`(()=>{const s=document.querySelector('#rook-digest-hour'); const e=s.tagName=='SELECT'?s:s.querySelector('select'); return e.options[e.selectedIndex].text})()`)));
  await A.shot("rook-page");
  await A.click('#rook-digest-now');
  await A.wait(`document.querySelector('#room')?.innerText.trim() == 'Rook' && [...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('Your digest'))`);
  out.push("   “Send me one now”: " + (await A.q(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-text').innerText.replace(/\\s+/g,' ')`)));
  // A new member is welcomed; the workspace can say no.
  const fay = person();
  await fay("auth.signUp", ["fay@work.example", "correct horse"]);
  await fay("Account.add", [{ email: "fay@work.example", name: "Fay Wray" }]);
  await fay("joinInvite", [await ada2("createInvite", [ws, "member", ""]), "Fay Wray"]);
  let welcome = [];
  for (let i = 0; i < 60 && welcome.length == 0; i++) { await page.sleep(100); const dms = (await fay("Channel.find", [{ workspace: ws, kind: "dm" }])); welcome = dms.length ? await fay("Message.find", [{ channel: dms[0].id }]) : []; }
  out.push("R3. Fay joins by invitation: Rook writes to her: " + (welcome[0]?.text.split("\n")[0] ?? "(nothing)") + " (" + ((welcome[0]?.text.split("\n").length ?? 1) - 1) + " steps)");
  await A.at('#/harbour-crew/automation/rook');
  await A.wait(`!!document.querySelector('#rook-welcome')`);
  await A.click('#rook-welcome'); await A.sleep(300);
  await sel(A, '#rook-notices', random);
  await A.sleep(400);
  const gil = person();
  await gil("auth.signUp", ["gil@work.example", "correct horse"]);
  await gil("Account.add", [{ email: "gil@work.example", name: "Gil Scott" }]);
  await gil("joinInvite", [await ada2("createInvite", [ws, "member", ""]), "Gil Scott"]);
  const gilId = (await gil("auth.me", [])).id;
  await page.sleep(700);
  const dock = (await ada2("Channel.add", [{ workspace: ws, name: "dock" }])).id;
  await gil("ChannelMember.add", [{ workspace: ws, channel: dock, user: gilId }]);
  await gil("ChannelMember.del", [{ channel: dock, user: gilId }]);
  await page.sleep(500);
  const notices = (await ada2("Message.find", [{ channel: random, kind: "bot" }])).map((m) => m.text);
  out.push("R4. welcomes switched off (this run has them on unless a workspace says no: SLICK_WELCOME), joins and leaves announced in #random. Gil joins: Rook wrote to him " + (await gil("Channel.find", [{ workspace: ws, kind: "dm" }])).length + " times; #random says: " + notices.join(" | "));
  out.push("   Dee changes what the workspace wants of Rook: " + why(await dee("rookWant", [ws, true, ""])) + "; reads Ada's digest hour: " + (await dee("Digest.find", [{ workspace: ws }])).length + " rows (Ada reads her own: " + (await ada2("Digest.find", [{ workspace: ws }])).map((d) => d.hour).join() + "); gives herself one already sent: " + why(await dee("Digest.add", [{ workspace: ws, hour: 9, last: 5 }])) + "; Zed asks Rook for help here: " + why(await zed("rookAsk", [ws])));

  // ---- W. Workflows.
  await A.at('#/harbour-crew/automation/workflows');
  await A.wait(`!!document.querySelector('#flow-templates')`);
  out.push("W1. three templates: " + await A.all('.flow-template', "e=>e.innerText.split('\\n').filter(x=>x.trim()!='')[0]"));
  await A.press(`document.querySelector('.flow-template[data-key=request]')`);
  await A.wait(`!!document.querySelector('#flow-editor')`);
  out.push("   “Request” opens in the builder: starts by " + await A.q(`document.querySelector('.flow-trig[aria-checked=true]').innerText`) + " /" + await A.q(`document.querySelector('#flow-cmd-in').value`) + "; asks " + await A.all('.flow-field', "e=>e.querySelector('.flow-field-label').value+' '+e.querySelector('.flow-field-name').innerText") + "; then " + await A.all('.flow-step', "e=>e.firstElementChild.innerText.replace(/\\s+/g,' ').trim()"));
  await A.shot("flow-builder");
  await A.fill('#flow-cmd-in', 'wifi'); await A.click('#flow-save');
  await A.wait(`document.querySelector('#flow-save-why').innerText.trim() != ''`);
  out.push("   with a command's name that is taken: " + await A.txt('#flow-save-why'));
  quiet(page, /already a command/);
  await A.fill('#flow-cmd-in', 'request'); await A.click('#flow-save');
  await A.wait(`document.querySelectorAll('.flow-card').length == 1`);
  out.push("   saved: " + await A.txt('.flow-card .flow-name') + " [" + await A.txt('.flow-card .flow-trigger') + "] " + await A.txt('.flow-card .flow-about'));
  // Run it by its command.
  await A.at('#/harbour-crew/c/general');
  await A.wait(`document.querySelector('#stream')?.dataset.for != '' && !document.querySelector('#stream-loading')`);
  await A.say('/request');
  await A.wait(`!!document.querySelector('#flow-form')`);
  out.push("W2. /request in #general opens its form: " + await A.all('.flow-q', "e=>e.querySelector('label').innerText+' ('+e.dataset.kind+(e.innerText.includes('optional')?', optional':'')+')'"));
  await A.click('#flow-send');
  out.push("   sent empty: " + await A.txt('#flow-why'));
  await A.fill('.flow-q[data-name=what_do_you_need] input', 'A second trolley for the 5.2 m hulls');
  await A.fill('.flow-q[data-name=why] textarea', 'Two people carry them now.');
  await A.fill('.flow-q[data-name=needed_by] input', '2026-12-01');
  await sel(A, '.flow-q[data-name=who_decides] select', deeId);
  await A.shot("flow-form");
  await A.click('#flow-send');
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('second trolley'))`);
  out.push("   filled in and sent: " + await lastMsg(A));
  await A.wait(`!![...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-reaction')`);
  const rookDm = (await dee("Channel.find", [{ workspace: ws, kind: "dm" }])).find((c) => c.people.includes(":rook"));
  out.push("   a reaction was added to it: " + await A.q(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-reaction').dataset.emoji`) + "; Dee, named to decide, is written to by Rook: " + (rookDm ? (await dee("Message.find", [{ channel: rookDm.id }])).at(-1)?.text : "(nothing)") + "; and is named in the message: " + (await dee("Mention.find", [{ workspace: ws }])).length + " mention");
  await A.shot("flow-posted");
  // A button in a channel; a schedule that asks.
  const mk = async (name, trigger) => ada2("flowSave", [ws, "", { name, about: "", channel: general, active: true, spec: { trigger: { kind: trigger, command: "", days: "weekdays", day: 1, hour: 9, zone: "" }, fields: [{ name: "what_happened", label: "What happened", kind: "long", options: [], required: true }, { name: "how_bad", label: "How bad", kind: "choice", options: ["Low", "High"], required: true }], steps: [{ kind: "post", text: "🚨 **Incident** from {user}: {what_happened} ({how_bad})", to: "", emoji: "", url: "" }, { kind: "webhook", text: "", to: "", emoji: "", url: "http://127.0.0.1:5791/forms" }] } }]);
  const incident = await mk("Incident report", "button");
  await A.wait(`!!document.querySelector('#flow-bar .flow-button')`);
  out.push("W3. a workflow started by a button stands at the top of its channel: " + await A.all('#flow-bar .flow-button'));
  await A.click('#flow-bar .flow-button');
  await A.wait(`!!document.querySelector('#flow-form')`);
  await A.fill('.flow-q[data-name=what_happened] textarea', 'The shop page shows last year’s prices');
  await sel(A, '.flow-q[data-name=how_bad] select', 'High');
  await A.click('#flow-send');
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('last year'))`);
  await untilGot((g) => g.url == "/forms");
  const fb = JSON.parse(got.find((g) => g.url == "/forms")?.body ?? '{"workflow":{},"by":{}}');
  out.push("   its form, sent: " + await lastMsg(A) + "; and the answers were POSTed on: " + fb.workflow.name + " by " + fb.by.name + ", " + J(fb.answers));
  const standup = await mk("Stand-up", "schedule");
  await ada2("flowAskNow", [standup]);
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('Time for Stand-up'))`);
  out.push("W4. a scheduled one asks in the channel (asked now, not at 9:00): " + await lastMsg(A) + "; with a link to its form: " + ids(await A.q(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.md-link')?.getAttribute('href') ?? '(none)'`)));
  await A.at('#/harbour-crew/automation/run/' + standup);
  await A.wait(`!!document.querySelector('#flow-form')`);
  out.push("   that address opens the form: " + await A.q(`document.querySelector('#flow-form').closest('dialog')?.innerText.split('\\n')[0] ?? '(no dialog)'`));
  await A.press(`[...document.querySelectorAll('#flow-form button')].find(b=>b.innerText.trim()=='Cancel')`);
  // History, and who may.
  await A.at('#/harbour-crew/automation/workflows');
  await A.wait(`document.querySelectorAll('.flow-card').length == 3`);
  await A.shot("flows");
  await A.press(`[...document.querySelectorAll('.flow-card')].find(c=>c.dataset.name=='Request').querySelector('.flow-history-open')`);
  await A.wait(`document.querySelectorAll('.flow-run-row').length == 1`);
  out.push("W5. Request's history: " + clock(await A.all('.flow-run-row')));
  await A.shot("flow-history");
  await A.press(`[...document.querySelectorAll('#flow-history button')].find(b=>b.innerText.trim()=='Close')`);
  const bad = [];
  bad.push("an answer that is not one of the choices: " + why(await dee("flowRun", [incident, { what_happened: "x", how_bad: "Catastrophic" }, "button"])));
  bad.push("a needed answer left out: " + why(await dee("flowRun", [incident, { how_bad: "Low" }, "button"])));
  bad.push("Zed, outside: " + why(await zed("flowRun", [incident, { what_happened: "x", how_bad: "Low" }, "button"])));
  bad.push("Dee changes Ada's workflow: " + why(await dee("flowSwitch", [incident, false])));
  bad.push("Dee removes it: " + why(await dee("flowRemove", [incident])));
  bad.push("a step that POSTs inside the network: " + why(await ada2("flowSave", [ws, "", { name: "x", about: "", channel: general, active: true, spec: { trigger: { kind: "button", command: "", days: "daily", day: 1, hour: 9, zone: "" }, fields: [], steps: [{ kind: "webhook", text: "", to: "", emoji: "", url: "https://10.0.0.5/x" }] } }])));
  out.push("   refused: " + bad.join("; "));
  const ran = await dee("flowRun", [incident, { what_happened: "A loose cleat on pontoon B", how_bad: "Low" }, "button"]);
  await ada2("flowSwitch", [incident, false]);
  out.push("   Dee, a member, may fill one in: " + (typeof ran == "string" ? "posted" : why(ran)) + "; switched off by Ada, it is " + why(await dee("flowRun", [incident, { what_happened: "x", how_bad: "Low" }, "button"])));
};

// ---- The app as an installed one; with no line; an agent that knows only the names.
const offline = async ({ page, A, out, stop, base, ws, adaId, general, random, plans, dee, deeId, zed, ada2, why, ids, clock, quiet, person, down, up }) => {
  const texts = (H) => H.all('#stream .msg .msg-text');
  // ---- P. Installable.
  await A.q(`navigator.serviceWorker.ready.then(()=>1)`);
  await A.sleep(400);
  const m = await page.send("Page.getAppManifest");
  const man = JSON.parse(m.result.data || "{}");
  const inst = await page.send("Page.getInstallabilityErrors");
  out.push("P1. installable: a service worker has the page " + await A.q(`!!navigator.serviceWorker.controller || navigator.serviceWorker.ready.then(()=>true)`) + "; it keeps " + await A.q(`caches.keys().then(async ks=>(await Promise.all(ks.map(async k=>(await (await caches.open(k)).keys()).map(r=>new URL(r.url).pathname.replace(/\\.[0-9a-f]{8}\\.(wasm|js)$/,".$1"))))).flat().sort().join(" "))`) + "; the manifest: " + man.name + ", " + man.display + ", theme " + man.theme_color + ", icon " + (man.icons ?? []).map((i) => i.src + " (" + i.purpose + ")").join() + "; manifest errors " + J(m.result.errors) + ", installability errors " + J(inst.result.installabilityErrors.map((e) => e.errorId)));
  out.push("    the icon is the app's own mark: " + await A.q(`fetch('icon.svg').then(r=>r.text()).then(t=>t.includes('#f26a3d') && t.includes('#0e8a78'))`));
  // ---- O. What is kept for reading.
  await A.at('#/harbour-crew/c/random');
  await A.wait(`document.querySelector('#stream')?.dataset.for == ${J(random)}`);
  await A.say('The pontoon list is on the office door');
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('pontoon list'))`);
  await A.sleep(2200);
  await A.at('#/harbour-crew/c/general');
  await A.wait(`document.querySelector('#stream')?.dataset.for == ${J(general)}`);
  await A.say('Low tide is at 14:10 today');
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('Low tide'))`);
  await A.sleep(3200);
  // ---- The line drops while the page is open.
  quiet(page, /./);
  down();
  await A.wait(`!!document.querySelector('#offline-bar')`, 700);
  out.push("O1. two conversations were read, and then the back end stops: within half a minute the page says so: \"" + await A.txt('#offline-bar') + "\"");
  await A.fill('#composer .draft', 'Written with no line: bring the blue fenders');
  await A.shot("offline-bar");
  // (Sent as any message is: the composer's own send keeps it, in the one outbox, shown where it will stand.)
  await A.click('#composer .send');
  await A.wait(`document.querySelectorAll('#stream .unsent').length == 1`);
  out.push("   what is in the composer is kept to send: \"" + await A.txt('#stream .unsent .unsent-text') + "\" · " + await A.txt('#stream .unsent .unsent-why') + "; the composer is empty again: " + (await A.q(`document.querySelector('#composer .draft').value`) == ""));
  await A.shot("outbox");
  // ---- A reload with no back end.
  await page.reload();
  await A.wait(`!!document.querySelector('#offline')`, 400);
  out.push("O3. reloaded with the back end still gone: " + (await A.has('#offline') ? "the offline reader" : "NOT the reader") + ", for " + await A.txt('#offline-side > div') + "; among what it kept: " + (await A.all('.offline-chan', "e=>e.dataset.title")).split(' | ').filter((t) => t == "general" || t == "random").sort().join(' | '));
  out.push("   #general as it was: \"" + await A.txt('#offline-room') + "\", its last message: " + (await A.all('.offline-msg', "e=>e.querySelector('.offline-name').innerText+': '+e.querySelector('.offline-text').innerText.replace(/\\s+/g,' ').trim()")).split(' | ').slice(-1).join(' | ') + "; what waits is shown: " + await A.all('.offline-pending', "e=>e.innerText.replace(/\\s+/g,' ').trim()"));
  out.push("   the bar: \"" + await A.txt('#offline-bar') + "\"; nothing there can be changed: " + (await A.count('#offline-stream button:not(.offline-discard)')) + " buttons on the messages");
  await A.shot("offline-reader");
  await A.click('#offline-draft'); await page.type("Second one, written after a reload"); await page.key("Enter");
  await A.wait(`document.querySelectorAll('.offline-pending').length == 2`);
  await A.click('#offline-draft'); await page.type("A draft I did not send"); await A.sleep(1000);
  await A.press(`[...document.querySelectorAll('.offline-chan')].find(e=>e.dataset.title=='random')`);
  await A.wait(`document.querySelector('#offline-room')?.innerText.trim() == 'random'`);
  out.push("   a second message is written there (" + await A.count('.offline-pending') + " wait in #random, " + await A.q(`[...document.querySelectorAll('.offline-chan')].find(e=>e.dataset.title=='general').querySelector('.count')?.innerText ?? '0'`) + " in #general); #random was kept too: " + (await A.all('.offline-msg .offline-text')).split(' | ').at(-1));
  await A.page.size(390, 760); await A.sleep(300);
  out.push("   on a phone: the conversation alone " + !(await A.has('#offline-side')) + ", with a way back " + await A.has('#offline-main button[aria-label="Back to the list"]'));
  await A.shot("offline-phone");
  await A.page.size(1280, 800);
  // ---- The line is back.
  await up();
  await A.wait(`!!document.querySelector('#slick') && !document.querySelector('#offline')`, 400);
  await A.at('#/harbour-crew/c/general');
  await A.wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('Second one'))`, 400);
  await A.sleep(1200); quiet(page, /./);
  const sent = (await ada2("Message.find", [{ channel: general }])).filter((x) => /no line|Second one/.test(x.text)).map((x) => x.text);
  out.push("O4. the back end is back: signed in again by itself " + await A.has('#slick') + "; the outbox is sent, in the order written, once each: " + sent.join(" | ") + "; nothing waits: " + (await A.count('.unsent')) + "; the draft is in the composer: \"" + await A.q(`document.querySelector('#composer .draft').value`) + "\"");
  await A.fill('#composer .draft', ''); await A.sleep(900);
  // ---- Exactly once, whoever asks twice.
  const cid = "test-cid-0000000001";
  const one = await ada2("outboxDeliver", [cid, ws, general, "", true, "Said through the outbox's door"]);
  const two = await ada2("outboxDeliver", [cid, ws, general, "", true, "Said through the outbox's door"]);
  const three = await ada2("outboxDeliver", [cid, ws, general, "", true, "Other words under the same id"]);
  out.push("O5. the same id sent three times: " + (one.ok && two.ok && three.ok && one.id == two.id && two.id == three.id ? "one message, the same answer each time" : J([one, two, three])) + " (" + (await ada2("Message.find", [{ channel: general }])).filter((x) => x.text.includes("outbox's door") || x.text.includes("Other words")).length + " in the channel); Dee uses the same id: " + (await (async () => { const hers = await dee("outboxDeliver", [cid, ws, general, "", true, "Dee's own words"]); return hers.ok && hers.id != one.id ? "an id is its sender's: it is a message of her own, and Ada's stands as it was (" + ((await ada2("Message.get", [one.id])).text == "Said through the outbox's door") + ")" : J(hers); })()) + "; Dee sends to a channel she is not in: " + (await dee("outboxDeliver", ["dee-cid-000000001", ws, plans, "", true, "x"])).why + "; Zed, outside: " + (await zed("outboxDeliver", ["zed-cid-000000001", ws, general, "", true, "x"])).why);
  out.push("   to a channel that was archived meanwhile: \"" + (await (async () => { const shed = (await ada2("Channel.add", [{ workspace: ws, name: "old-shed" }])).id; await ada2("channelAdmin", [shed, "archived", true]); return (await ada2("outboxDeliver", ["ada-cid-archived-01", ws, shed, "", true, "to an archived channel"])).why; })()) + "\"");
};

const agent = async ({ page, A, out, base }) => {
  // Someone else's browser entirely: an "agent" that reads what the page says of itself and presses only named controls.
  const p = await page.another(base + "/");
  const q = (js) => p.eval(js);
  const wait = async (js, n = 300) => { for (let i = 0; i < n && !(await q(js)); i++) await p.sleep(50); return q(js); };
  await p.size(1200, 800);
  await wait(`!!document.querySelector('[data-mote="tryDemo"]')`);
  const block = await q(`(()=>{const a=JSON.parse(document.querySelector('#mote-agent').textContent);return {app:a.app, about:(a.about||'').slice(0,60), flows:(a.flows||[]).map(f=>f.name), notes:(a.notes||[]).length, hasSend:a.state.some(s=>s.name=='draftMain'), demo:a.actions.some(x=>x.name=='tryDemo'), hidden:['removeSpace','handOver','memberOut'].filter(n=>a.actions.some(x=>x.name==n)).concat(['deleteWorkspace','transferOwnership','removeMember','hookRemove'].filter(n=>a.server.some(x=>x.name==n)))}})()`);
  out.push("G1. the page says of itself: " + block.app + ": \"" + block.about + "…\"; flows: " + block.flows.join(", ") + "; " + block.notes + " notes; what an agent should not touch is left out: " + (block.hidden.length == 0 ? "yes" : "NO: " + block.hidden.join()));
  const llms = await (await fetch(base + "/llms.txt")).text();
  out.push("    llms.txt: starts \"" + llms.split("\n")[0] + "\", has a How to with " + (llms.split("## How to")[1] || "").split("\n").filter((l) => l.startsWith("### ") || /^\*\*|^- \*\*/.test(l)).length + " flows named, says deleteWorkspace: " + llms.includes("deleteWorkspace"));
  // By the names alone: the demo, then a message.
  const by = (name) => `document.querySelector('[data-mote="${name}"]')`;
  await p.click(`[data-mote="tryDemo"]`);
  await wait(`!!document.querySelector('#slick') && !!${by("draftMain")}`, 600);
  await wait(`document.querySelector('#stream')?.dataset.for != '' && !document.querySelector('#stream-loading')`);
  await p.click(`[data-mote="draftMain"]`);
  await p.type("Hello from an agent that knows only the names");
  // (The box a message is written in carries the names too, since it became one component: of what is named `send`, the button is what is pressed.)
  await p.click(`button[data-mote="send"]`);
  const said = await wait(`[...document.querySelectorAll('#stream .msg .msg-text')].some(e=>e.innerText.includes('knows only the names'))`);
  out.push("G2. pressing tryDemo, typing into draftMain and pressing send: in " + await q(`document.querySelector('#slick').dataset.space.replace(/-\\d+$/,'')`) + " #" + await q(`document.querySelector('#room').innerText.trim()`) + ", the message is there: " + said);
  // The demo's share of automation: seeded once, as its owner opens it.
  await q(`location.hash = '#/' + document.querySelector('#slick').dataset.space + '/c/workshop'`);
  await wait(`document.querySelector('#room')?.innerText.trim() == 'workshop' && !!document.querySelector('#flow-bar .flow-button')`, 300);
  // (The channel's name and its workflows' buttons are there before its messages are: what is
  // asked about below is waited for, for as long as a wait is, and then asked whatever came.)
  await wait(`[...document.querySelectorAll('#stream .msg')].some(m=>m.innerText.includes('Stand-up')) && !!document.querySelector('#stream .msg-system') && [...document.querySelectorAll('#stream .msg')].filter(m=>m.querySelector('.msg-name')?.innerText.trim()=='Orders').length >= 3`, 300);
  out.push("G3. the demo's #workshop: a workflow's button (" + await q(`[...document.querySelectorAll('#flow-bar .flow-button')].map(b=>b.innerText.trim()).join()`) + "), a stand-up it posted (" + await q(`[...document.querySelectorAll('#stream .msg')].some(m=>m.innerText.includes('Stand-up') && m.innerText.includes('app'))`) + "), and a call that happened: \"" + await q(`[...document.querySelectorAll('#stream .msg-system')].map(e=>e.firstElementChild.innerText).find(t=>t.includes('call')) ?? '(none)'`) + "\"");
  out.push("    and an app's messages: " + await q(`[...document.querySelectorAll('#stream .msg')].filter(m=>m.querySelector('.msg-name')?.innerText.trim()=='Orders').length`) + " from Orders, marked as an app's: " + await q(`[...document.querySelectorAll('#stream .msg')].filter(m=>m.querySelector('.msg-name')?.innerText.trim()=='Orders').every(m=>m.innerText.includes('app'))`));
  await q(`location.hash = '#/' + document.querySelector('#slick').dataset.space + '/automation'`);
  await wait(`document.querySelectorAll('.hook-card').length == 1`, 200);
  out.push("    its automation page: webhook " + await q(`document.querySelector('.hook-card .hook-name')?.innerText`) + "; workflows " + (await (async () => { await q(`document.querySelector('.auto-tab[data-tab=workflows]').click()`); await wait(`document.querySelectorAll('.flow-card').length == 2`, 100); return q(`[...document.querySelectorAll('.flow-card')].map(c=>c.dataset.name+' ['+c.querySelector('.flow-trigger').innerText+']').join(', ')`); })()) + "; commands " + (await (async () => { await q(`document.querySelector('.auto-tab[data-tab=commands]').click()`); await wait(`document.querySelectorAll('.cmd-card').length == 1`, 100); return q(`[...document.querySelectorAll('.cmd-card .cmd-name')].map(c=>c.innerText).join()`); })()));
};

// A line to the back end of one's own, as any program could open: to ask to be let into a call.
const lineOf = async (base, cookie, sleep) => {
  const ws = new WebSocket(base.replace("http", "ws") + "/live", cookie ? { headers: { cookie } } : undefined);
  const got = [];
  ws.onmessage = (m) => got.push(JSON.parse(m.data));
  await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
  return { ws, got, send: (m) => ws.send(J({ t: "rtc", ...m })), until: async (test) => { for (let i = 0; i < 100 && !got.some(test); i++) await sleep(30); return got.find(test); } };
};

const calls = async ({ page, A, out, stop, base, ws, adaId, general, random, plans, browser, dee, deeId, zed, ada2, why, ids, clock, quiet }) => {
  const tiles = (H) => H.all('.call-stage .call-tile', "e=>e.querySelector('.call-name').innerText.trim()+(e.dataset.video=='yes'?' (camera)':'')+(e.dataset.muted=='yes'?' (muted)':'')+(e.querySelector('.call-hand')?' (hand up)':'')+(e.querySelector('.call-fx')?' '+e.querySelector('.call-fx').innerText:'')+(e.dataset.state!='connected'&&e.dataset.me!='yes'?' ['+e.dataset.state+']':'')");
  const connected = (n) => `document.querySelectorAll('.call-stage .call-tile').length == ${n} && [...document.querySelectorAll('.call-stage .call-tile')].every(e=>e.dataset.me=='yes'||e.dataset.state=='connected')`;
  const lastSystem = (H) => H.q(`[...document.querySelectorAll('#stream .msg-system')].at(-1)?.firstElementChild.innerText ?? '(no line)'`);
  // ---- 1. Ada starts a call in #general.
  await A.at('#/harbour-crew/c/general');
  await A.wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
  await A.click('#call-open');
  await A.wait(`!!document.querySelector('.call-lobby')`);
  out.push("1. the header's button opens the check before a call: \"" + await A.txt('.call-lobby > div') + "\"; " + await A.txt('#call-pre-say') + "; the button says \"" + await A.txt('#call-join') + "\"");
  await A.press(`document.querySelector('.call-lobby .call-devices-open')`);
  await A.wait(`!!document.querySelector('.call-pick-mic')`);
  out.push("   its pickers offer: a microphone " + (await A.count('.call-pick-mic option') > 1) + ", a camera " + (await A.count('.call-pick-cam option') > 1));
  await A.shot("call-lobby");
  await A.click('#call-join');
  await A.wait(`!!document.querySelector('.call-room')`);
  out.push("   she starts it: " + await A.txt('.call-where') + ", " + await A.txt('#call-count') + ". " + await A.txt('#call-alone'));
  out.push("   the conversation says: " + await A.q(`[...document.querySelectorAll('#stream .msg .msg-text')].at(-1).innerText.trim()`));
  await A.shot("call-alone");

  // ---- 2. Bo, in his own browser, sees the banner; he joins from it.
  const B = await browser("bo@work.example", "Bo Diddley");
  await B.wait(`!!document.querySelector('#call-banner')`);
  out.push("2. Bo opens #general: \"" + clock(await B.txt('#call-banner')) + "\"");
  await B.shot("call-banner");
  // (Who else can tell: Dee is in #general; Zed is outside the workspace.)
  const row = (await dee("Call.find", [{ channel: general, ended: 0 }]))[0];
  out.push("   Dee, a member of #general, reads the call's rows: " + (await dee("Call.find", [{ channel: general, ended: 0 }])).length + " call, " + (await dee("CallPeer.find", [{ channel: general }])).length + " person; Zed, outside: " + (await zed("Call.find", [{ channel: general }])).length + " and " + (await zed("CallPeer.find", [{ workspace: ws }])).length + "; Zed writes himself in: " + why(await zed("CallPeer.add", [{ workspace: ws, channel: general, call: row.id }])) + ", through the back end: " + why(await zed("callEnter", [general, false, false])) + "; he ends it for everyone: " + why(await zed("callEndAll", [row.id])));
  const zedLine = await lineOf(base, zed.cookie(), page.sleep);
  zedLine.send({ o: "join", r: general, id: "z".repeat(16), n: "zed", m: {} });
  const no = await zedLine.until((m) => m.t == "rtc" && (m.o == "no" || m.o == "in"));
  out.push("   Zed asks the open line to be let into the room: " + (no ? (no.o == "no" ? "refused, and told only that (" + Object.keys(no).sort().join(",") + ")" : "LET IN") : "(no answer)"));
  zedLine.ws.close();
  await B.click('#call-banner-join');
  await B.wait(connected(2)); await A.wait(connected(2));
  out.push("   he joins from the banner. Ada sees: " + await tiles(A) + " · " + await A.txt('#call-count') + "; Bo sees: " + await tiles(B));
  // ---- 3. Mute, camera, levels, a hand, a reaction.
  await B.click('#call-mute');
  await A.wait(`!!document.querySelector('.call-tile[data-me=no][data-muted=yes]')`);
  out.push("3. Bo mutes: his own button now says \"" + await B.q(`document.querySelector('#call-mute').getAttribute('aria-label')`) + "\"; Ada sees " + await tiles(A));
  await B.click('#call-mute');
  await A.wait(`!document.querySelector('.call-tile[data-muted=yes]')`);
  await A.click('#call-camera');
  await B.wait(`[...document.querySelectorAll('.call-tile')].some(e=>e.dataset.me!='yes' && e.dataset.video=='yes' && e.querySelector('video')?.videoWidth > 0)`);
  out.push("   Ada turns her camera on: Bo's tile of her shows a moving picture " + await B.q(`(()=>{const v=[...document.querySelectorAll('.call-tile')].find(e=>e.dataset.me!='yes').querySelector('video');return v.videoWidth>0 && !v.paused})()`) + "; her own is mirrored: " + await A.q(`getComputedStyle(document.querySelector('.call-tile[data-me=yes] video')).transform != 'none'`));
  await A.wait(`[...document.querySelectorAll('.call-tile')].some(e=>e.dataset.speaking=='yes')`, 160);
  out.push("   the pretend microphones beep: a speaking ring shows " + (await A.count('.call-tile[data-speaking=yes]') > 0 || await A.wait(`!!document.querySelector('.call-tile[data-speaking=yes]')`)) + ", a level moves " + await A.wait(`[...document.querySelectorAll('.call-level')].some(e=>parseFloat(e.style.width)>0)`));
  await B.click('#call-hand');
  await A.wait(`!!document.querySelector('.call-tile[data-me=no] .call-hand')`);
  await B.click('#call-react'); await B.press(`document.querySelector('.call-react-pick[data-emoji="🎉"]')`);
  await A.wait(`!!document.querySelector('.call-tile[data-me=no] .call-fx')`);
  out.push("   Bo raises a hand and throws a 🎉: Ada sees " + await tiles(A));
  await A.shot("call-two");
  // (What is thrown is gone some four seconds later. Waited for here: whether it still showed in the steps after was a matter of how fast they ran.)
  out.push("   the 🎉 goes by itself: from Ada's page " + await A.wait(`!document.querySelector('.call-fx')`) + ", from Bo's " + await B.wait(`!document.querySelector('.call-fx')`));
  await B.click('#call-hand');
  await A.wait(`!document.querySelector('.call-hand')`);
  // ---- 4. A shared screen: the focused layout, on both sides.
  await A.click('#call-share');
  await A.wait(`document.querySelector('.call-stage')?.dataset.layout == 'focus'`);
  await B.wait(`document.querySelector('.call-stage')?.dataset.layout == 'focus' && document.querySelector('.call-screen video')?.videoWidth > 0`);
  out.push("4. Ada shares her screen: both go to the focused layout (" + await A.q(`document.querySelector('.call-stage').dataset.layout`) + ", " + await B.q(`document.querySelector('.call-stage').dataset.layout`) + "); Bo: \"" + await B.txt('.call-screen > div') + "\" with a picture, and " + await B.count('.call-strip .call-tile') + " small tiles under it");
  await B.click('#call-size');
  await B.wait(`!!document.querySelector('#call-big')`);
  await B.shot("call-screen-big");
  out.push("   Bo makes it large: over the whole window " + await B.q(`document.querySelector('#call-big').getBoundingClientRect().width == innerWidth`));
  await B.click('#call-size');
  await B.wait(`!document.querySelector('#call-big')`);
  await A.click('#call-share');
  await B.wait(`document.querySelector('.call-stage')?.dataset.layout == 'grid'`);
  out.push("   she stops: back to the grid " + await B.q(`document.querySelector('.call-stage').dataset.layout`));
  // ---- 5. Notes, kept in the call's thread.
  await A.click('#call-notes-toggle');
  await A.fill('#call-note', 'Decision: the pontoon is moved on Thursday'); await A.click('#call-note-add');
  await B.click('#call-notes-toggle');
  await B.wait(`document.querySelectorAll('.call-note').length == 1`);
  out.push("5. Ada writes a note; Bo reads it in his call: " + clock(await B.txt('.call-note')) + "; the conversation shows the thread: " + await B.txt('#stream .msg-thread-n'));
  await A.click('#call-notes-toggle'); await B.click('#call-notes-toggle');
  // ---- 6. Elsewhere, the call is a strip under the frame.
  await A.at('#/harbour-crew/c/random');
  await A.wait(`!!document.querySelector('#call-bar')`);
  out.push("6. Ada goes to #random: the call is a bar under the frame: " + clock(await A.txt('#call-bar-open')) + "; Bo still has her: " + await tiles(B));
  await A.shot("call-bar");
  await A.click('#call-bar-mute');
  await B.wait(`!!document.querySelector('.call-tile[data-me=no][data-muted=yes]')`);
  out.push("   she mutes from the bar: Bo sees " + await tiles(B));
  await A.click('#call-bar-mute');
  await A.click('#call-bar-open');
  await A.wait(`!!document.querySelector('.call-room') && document.querySelector('#room').innerText.trim()=='general'`);
  out.push("   the bar leads back: " + await A.txt('#room') + ", the call beside it " + await A.has('.call-room'));
  // ---- 7. A third person.
  const C = await browser("cy@work.example", "Cy Twombly");
  await C.wait(`!!document.querySelector('#call-banner')`);
  out.push("7. Cy arrives: \"" + clock(await C.txt('#call-banner')) + "\"");
  await C.click('#call-open'); await C.wait(`!!document.querySelector('#call-going')`);
  out.push("   his check before joining says who is there: " + clock(await C.txt('#call-going')));
  await C.click('#call-pre-mic'); await C.click('#call-join');
  await C.wait(connected(3)); await A.wait(connected(3)); await B.wait(connected(3));
  out.push("   he joins muted. Ada sees " + await A.count('.call-stage .call-tile') + " tiles in " + await A.q(`getComputedStyle(document.querySelector('.call-stage')).gridTemplateColumns.split(' ').length`) + " columns: " + await tiles(A));
  await A.shot("call-three");
  // ---- 8. Phone width.
  await C.page.size(390, 760); await C.sleep(500);
  out.push("8. on a phone the call takes the screen: " + await C.q(`document.querySelector('.call-room').getBoundingClientRect().width == innerWidth`) + ", no screen sharing offered: " + !(await C.has('#call-share')) + ", the controls are in view: " + await C.q(`document.querySelector('#call-leave').getBoundingClientRect().bottom <= innerHeight`));
  await C.shot("call-phone");
  await C.page.size(1100, 760); await C.sleep(300);
  out.push("   what was thrown is gone after a moment: " + await B.wait(`!document.querySelector('.call-fx')`));
  // ---- 9. Someone taken out of the workspace is out of its calls (the guard is asked again every two seconds here).
  quiet(C.page, /./);
  await ada2("adminActive", [ws, C.id, false]);
  await A.wait(connected(2));
  await C.wait(`!document.querySelector('.call-room')`, 300);
  out.push("9. Ada deactivates Cy while he is in the call: Ada sees " + await tiles(A) + "; Cy's call is over: " + !(await C.has('.call-room')));
  quiet(C.page, /./);
  await ada2("adminActive", [ws, C.id, true]);
  // ---- 10. Everyone leaves: the line that is left behind, and the notes.
  await B.click('#call-leave');
  await A.wait(connected(1));
  out.push("10. Bo leaves: Ada is alone again (" + await A.txt('#call-count') + "), the banner for Bo: \"" + clock(await B.txt('#call-banner')) + "\"");
  await A.click('#call-leave');
  await A.wait(`!document.querySelector('.call-room') && [...document.querySelectorAll('#stream .msg-system')].some(e=>e.innerText.includes('was in a call'))`);
  out.push("   Ada leaves, and the call is over: \"" + clock(await lastSystem(A)) + "\"; no banner " + !(await B.has('#call-banner')) + "; its notes stay as a thread: \"" + clock(await A.q(`[...document.querySelectorAll('#stream .msg')].find(m=>m.innerText.includes('Call notes')).querySelector('.msg-text').innerText.trim()`)) + "\", " + await A.txt('#stream .msg-thread-n'));
  out.push("   the rows: " + (await ada2("Call.find", [{ channel: general, ended: 0 }])).length + " calls going on, " + (await ada2("CallPeer.find", [{ channel: general }])).length + " people in one");
  await A.shot("call-over");
  // ---- 11. A private channel: someone who is not in it sees and learns nothing.
  await ada2("ChannelMember.add", [{ workspace: ws, channel: plans, user: B.id }]);
  await A.at('#/harbour-crew/c/plans');
  await A.wait(`document.querySelector('#room')?.innerText.trim()=='plans'`);
  await A.click('#call-open'); await A.wait(`!!document.querySelector('#call-join')`); await A.click('#call-join');
  await A.wait(`!!document.querySelector('.call-room')`);
  await B.wait(`[...document.querySelectorAll('#side .chan-name')].some(e=>e.innerText.trim()=='plans')`);
  await B.at('#/harbour-crew/c/plans'); await B.wait(`!!document.querySelector('#call-banner')`);
  out.push("11. a call in #plans (private; Ada and Bo are in it). Bo has the banner: " + await B.has('#call-banner') + ". Cy, who is not in #plans, reads " + (await C.rpc("Call.find", [{ workspace: ws, ended: 0 }])).length + " calls going on and " + (await C.rpc("CallPeer.find", [{ workspace: ws }])).length + " people in one; Dee the same: " + (await dee("Call.find", [{ workspace: ws, ended: 0 }])).length + ", " + (await dee("CallPeer.find", [{}])).length + "; Cy asks for that channel's by name: " + (await C.rpc("Call.find", [{ channel: plans }])).length);
  await C.at('#/harbour-crew/c/plans'); await C.sleep(400);
  out.push("   Cy opens its address: \"" + await C.txt('#no-channel') + "\", no banner " + !(await C.has('#call-banner')));
  quiet(C.page, /./);
  const refused = await C.q(`new Promise(ok=>{const w=new WebSocket(location.origin.replace('http','ws')+'/live');w.onopen=()=>w.send(JSON.stringify({t:'rtc',o:'join',r:${J(plans)},id:'c'.repeat(16),n:'cy',m:{}}));w.onmessage=m=>{const d=JSON.parse(m.data);if(d.t=='rtc'){ok(d.o+' '+Object.keys(d).sort().join(','));w.close()}};setTimeout(()=>ok('(no answer)'),3000)})`);
  out.push("   Cy's own browser asks the open line for that room: " + refused + "; and the back end: " + why(await C.rpc("callEnter", [plans, false, false])));
  await A.click('#call-leave');
  await A.wait(`[...document.querySelectorAll('#stream .msg-system')].some(e=>e.innerText.includes('nobody joined'))`);
  out.push("   Ada leaves it unanswered: \"" + clock(await lastSystem(A)) + "\"");
  // ---- 12. A call to one person rings.
  const dm = await ada2("openDm", [ws, [B.id]]);
  await B.at('#/harbour-crew/c/general');
  await A.at('#/harbour-crew/c/' + dm);
  await A.wait(`document.querySelector('#stream')?.dataset.for == ${J(dm)}`);
  await A.click('#call-open'); await A.wait(`!!document.querySelector('#call-join')`);
  out.push("12. Ada calls Bo from their conversation: the button says \"" + await A.txt('#call-join') + "\"");
  await A.click('#call-join');
  await A.wait(`!!document.querySelector('#call-alone')`);
  await B.wait(`!!document.querySelector('.call-ring')`);
  out.push("   Ada: \"" + await A.txt('#call-alone') + "\"; Bo, who is elsewhere: \"" + await B.txt('.call-ring') + "\"; Cy is told of no call: " + !(await C.has('.call-ring')));
  await B.shot("call-ringing");
  await B.click('.call-decline');
  await A.wait(`[...document.querySelectorAll('body > [role=status] > *')].some(e=>e.innerText.includes('cannot talk'))`);
  out.push("   Bo says not now: his card goes " + !(await B.has('.call-ring')) + "; Ada is told: " + (await A.toastSaid()).split(' / ').find((t) => t.includes('cannot talk')));
  await A.click('#call-leave');
  await A.wait(`[...document.querySelectorAll('#stream .msg-system')].some(e=>e.innerText.includes('missed a call'))`);
  out.push("   Ada hangs up: \"" + clock(await lastSystem(A)) + "\"; Bo is told: " + ((await B.all('[role=region][aria-label=Notifications] [role=status]', "e=>e.innerText.replace(/\\s+/g,' ').trim()")).split(' | ').find((t) => t.includes('Missed call')) ?? "(nothing)"));
  // Again, and this time he answers.
  await A.click('#call-open'); await A.wait(`!!document.querySelector('#call-join')`); await A.click('#call-join');
  await B.wait(`!!document.querySelector('.call-ring')`);
  await B.click('.call-accept');
  await B.wait(connected(2)); await A.wait(connected(2));
  out.push("   she calls again and he answers: he is brought to the conversation (" + await B.txt('#room') + ") and into the call: " + await tiles(B));
  // ---- 13. Ended for everyone, by whoever began it.
  out.push("13. Bo may not end it for both: " + why(await B.rpc("callEndAll", [(await ada2("Call.find", [{ channel: dm, ended: 0 }]))[0].id])) + "; no such entry for him: " + !(await B.has('#call-more')));
  await A.click('#call-more'); await A.menu('End the call for everyone');
  await B.wait(`!document.querySelector('.call-room')`);
  await A.wait(`[...document.querySelectorAll('#stream .msg-system')].some(e=>e.innerText.includes('was in a call'))`);
  out.push("   Ada ends it: Bo is told \"" + await B.txt('#call-said') + "\"; the conversation: \"" + clock(await lastSystem(A)) + "\"");
  // ---- 14. A page that vanishes: its row is swept, and the call finished.
  await B.at('#/harbour-crew/c/general'); await B.wait(`document.querySelector('#room')?.innerText.trim()=='general'`);
  await B.click('#call-open'); await B.wait(`!!document.querySelector('#call-join')`); await B.click('#call-join');
  await B.wait(`!!document.querySelector('.call-room')`);
  await A.at('#/harbour-crew/c/general'); await A.wait(`!!document.querySelector('#call-banner')`);
  await B.page.send("Page.navigate", { url: "about:blank" });
  out.push("14. Bo starts a call in #general and his browser is gone without a word. Ada's banner: " + await A.has('#call-banner') + "; within a minute it is cleared: " + await A.wait(`!document.querySelector('#call-banner')`, 1300) + ", and the conversation says \"" + clock(await lastSystem(A)) + "\"");
};
