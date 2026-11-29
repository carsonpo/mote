// The admin extension in a browser (tests/admin/app.mote), three ways (E3_MODE):
//
//   rules  the settings as they come: Data under the models' rules, acting only to look.
//          Beside it runs the same program built with no usage, at the same accounts
//          (E3_PLAIN): the panel without the Usage tab, and "sign out everywhere"
//          reaching another app.
//   all    ADMIN_READ_ALL=1, ADMIN_ACT_WRITE=1, MOTE_BACKUP: every row, to read; acting to
//          write; snapshots in Health.
//
//   node tests/real.mjs http://localhost:6160/ tests/admin.real.mjs
export default async (page) => {
  const out = [];
  try {
    return await run(page, out);
  } catch (e) {
    // (What was said before it stopped is the best account of where.)
    return [...out, "threw: " + (e.stack ?? e.message).split("\n").slice(0, 3).join(" | ")];
  }
};

const run = async (page, out) => {
  const mode = process.env.E3_MODE;
  const url = process.env.E3_URL;
  const sleep = (ms) => page.sleep(ms);
  const q = (p, js) => p.eval(js);
  const text = (p, sel) => q(p, `document.querySelector(${JSON.stringify(sel)})?.innerText.replace(/\\s+/g, " ").trim() ?? "none"`);
  const count = (p, sel) => q(p, `document.querySelectorAll(${JSON.stringify(sel)}).length`);
  const rpc = (p, fn, args = []) =>
    q(p, `fetch('/rpc/${fn}',{method:'POST',body:${JSON.stringify(JSON.stringify(args))}}).then(async r=>({status:r.status,...await r.json().catch(()=>({}))}))`);
  // (Asked as a yes or no: an element itself cannot be handed back.)
  const until = async (p, js, n = 100) => {
    for (let i = 0; i < n && !(await q(p, `!!(${js})`)); i++) await sleep(50);
    return q(p, `!!(${js})`);
  };
  const go = async (p, path) => {
    await q(p, `location.hash = ${JSON.stringify(path)}`);
    await sleep(150);
  };
  // Ids are made anew each run: what is printed names them.
  const known = new Map();
  const named = (t) => { let s = String(t); for (const [id, label] of known) s = s.split(id).join(`<${label}>`).split(id.slice(0, 13)).join(`<${label}>`).split(id.slice(0, 8)).join(`<${label}>`); return s; };
  const say = (line) => out.push(named(line));
  const answer = (r) => `${r.status} ${r.e ?? JSON.stringify(r.v)}${r.k ? " (" + r.k + ")" : ""}`;
  // (A press is at a place in the window: what is pressed is brought into it first.)
  const press = async (p, sel) => {
    await q(p, `document.querySelector(${JSON.stringify(sel)})?.scrollIntoView({block: "center"})`);
    await p.click(sel);
  };
  const join = async (p, name) => {
    await press(p, "#join-" + name);
    await until(p, `document.querySelector('#who').textContent.startsWith(${JSON.stringify(name)})`);
  };
  const enter = async (p, name) => {
    await press(p, "#enter-" + name);
    await until(p, `document.querySelector('#who').textContent.startsWith(${JSON.stringify(name)})`);
  };
  const leave = async (p) => {
    await press(p, "#leave");
    await until(p, `document.querySelector('#who').textContent == 'nobody'`);
  };
  const stock = async (p) => {
    await press(p, "#stock");
    await until(p, `document.querySelector('#said').textContent.trim().length > 20`);
    return (await q(p, `document.querySelector('#said').textContent.trim()`)).split(" ")[0];
  };
  const tab = async (p, name) => {
    await press(p, `[data-admin-tab="${name}"]`);
    await sleep(350);
  };
  const model = async (p, name) => {
    await press(p, `[data-admin-model="${name}"]`);
    await until(p, `document.querySelector('[data-admin-table="${name}"] [data-admin-key], [data-admin-table="${name}"] [data-admin-empty], [data-admin-problem="${name}"]')`);
    await sleep(150);
  };
  const admin = async (p) => {
    await go(p, "/admin");
    await until(p, `document.querySelector('[data-admin-tabs], [data-admin-closed]')`);
    await sleep(200);
  };
  const rowsShown = (p) => count(p, "[data-admin-key]");
  const firstCells = (p, n = 3) => q(p, `[...document.querySelectorAll('[data-admin-key]')].slice(0, ${n}).map(r => r.innerText.replace(/\\s+/g, " ").trim())`);
  const heads = (p) => q(p, `[...document.querySelectorAll('[data-admin-head]')].map(h => h.dataset.adminHead).join(" ")`);
  const banner = (p) => q(p, `document.querySelector('[data-mote-acting]')?.firstChild.textContent ?? "no banner"`);
  // Everything the admin's page is sent is kept, to be read at the end: every answer, every frame of the line.
  await page.send("Network.enable");
  // (Asked for at each point where the page is about to load again: an answer's words are let go then.)
  const sent = [];
  let read = 0;
  const gather = async (p) => {
    const done = p.events.filter((e) => e.method == "Network.loadingFinished");
    for (const e of done.slice(read)) {
      const r = await p.send("Network.getResponseBody", { requestId: e.params.requestId });
      if (r.result?.body) sent.push(r.result.body);
    }
    read = done.length;
    return [...sent, ...p.events.filter((e) => e.method == "Network.webSocketFrameReceived").map((e) => e.params.response.payloadData)];
  };

  // ---- Who there is: root (an admin), ada (an admin, in this browser), bob and cy.
  await join(page, "root");
  await leave(page);
  await join(page, "ada");
  known.set(await stock(page), "ada's order");
  const bob = await page.another(url);
  await join(bob, "bob");
  known.set(await stock(bob), "bob's order");
  await press(bob, "#ticket");
  await until(bob, `document.querySelectorAll('.ticket').length == 1`);
  await sleep(600);
  const ids = {};
  for (const who of [["ada", page], ["bob", bob]]) ids[who[0]] = (await rpc(who[1], "auth.me")).v.id;
  known.set(ids.ada, "ada");
  known.set(ids.bob, "bob");

  if (mode == "rules") {
    say("-- what nobody but an admin may do");
    const fns = [["adminAbout", []], ["adminRows", ["Order", {}]], ["adminCount", ["Order", {}]], ["adminRow", ["Order", "x", false]], ["adminSet", ["Order", "x", { title: "mine" }]], ["adminAdd", ["Order", { title: "mine" }]], ["adminDel", ["Order", "x"]], ["adminPeople", ["", ""]], ["adminPerson", [ids.ada]], ["adminSignOut", [ids.ada]], ["adminActAs", [ids.ada, false]], ["adminJobs", ["", ""]], ["adminJobRetry", ["x"]], ["adminJobCancel", ["x"]], ["adminHealth", []], ["adminAccess", []], ["adminLogs", [""]], ["usagePeople", [7]]];
    const out401 = [];
    const out403 = [];
    for (const [fn, args] of fns) {
      const r = await fetch(url + "rpc/" + fn, { method: "POST", body: JSON.stringify(args) });
      out401.push(r.status);
      out403.push((await rpc(bob, fn, args)).status);
    }
    say(`${fns.length} doors of the extension and of usage, signed out: ${[...new Set(out401)].join(",")}; signed in as bob: ${out403.filter((x) => x == 403).length} are 403 (the rule), and ${fns.filter((f, i) => out403[i] != 403).map((f, i) => f[0]).join(", ")} ${out403.filter((x) => x != 403).join(",")} (usage asks in its own way, and says no)`);
    say("bob, the panel's first question: " + answer(await rpc(bob, "adminHello")));
    for (const call of ["AdminLog.find", "AdminLog.add", "AdminLog.del", "AdminProbe.add", "AdminFault.find", "Vault.find", "models.list", "models.of", "models.find", "MDGO", "MDGL", "auth.list", "auth.sessions", "auth.as", "app.info", "app.access", "INFO", "jobs.list"])
      out.push(`bob, POST /rpc/${call}: ${answer(await rpc(bob, call, call.startsWith("Admin") || call == "Vault.find" ? [{ who: ids.bob, what: "x" }] : ["Order", "find", [{}], 0]))}`);
    say("bob, the probe the rule is asked through: " + answer(await rpc(bob, "AdminProbe.count", [{}])) + "; the readings: " + answer(await rpc(bob, "Reading.count", [{}])));
    const receipt = (await rpc(page, "Receipt.find", [{}])).v.find((r) => r.by == ids.ada);
    say("ada's receipt, its file: for ada " + (await q(page, `fetch(${JSON.stringify(receipt.scan.url)}).then(r => r.status)`)) + ", for bob " + (await q(bob, `fetch(${JSON.stringify(receipt.scan.url)}).then(r => r.status)`)) + ", signed out " + (await fetch(url + receipt.scan.url.slice(1))).status);

    say("-- the panel, for someone who is not an admin, and for one who is");
    await admin(bob);
    say("bob: " + (await text(bob, "[data-admin-panel]")));
    await go(bob, "/");
    await admin(page);
    say("ada's tabs: " + (await q(page, `[...document.querySelectorAll('[data-admin-tab]')].map(t => t.textContent).join(", ")`)));

    say("-- People");
    say((await text(page, '[data-admin-count="people"]')) + ": " + (await q(page, `[...document.querySelectorAll('[data-admin-account]')].map(r => r.dataset.adminAccount + " (" + r.querySelector('[data-admin-sessions]').textContent + ")").join(", ")`)));
    say("the note: " + (await text(page, '[data-admin-section="People"] > div:first-child')));
    await press(page, '[data-admin-section="People"] input');
    await page.type("bo");
    await page.key("Enter");
    await until(page, `document.querySelectorAll('[data-admin-account]').length == 1`);
    say("searched for bo: " + (await text(page, '[data-admin-count="people"]')) + ", " + (await q(page, `[...document.querySelectorAll('[data-admin-account]')].map(r => r.dataset.adminAccount).join(", ")`)));

    say("-- Data: what the rules let this admin read");
    await tab(page, "Data");
    await until(page, `document.querySelector('[data-admin-models]')`);
    say("models, the program's own: " + (await q(page, `[...document.querySelectorAll('[data-admin-model]')].map(t => t.textContent).join(" ")`)) + "; " + (await text(page, "[data-admin-more]")));
    await press(page, "[data-admin-more]");
    say("  those: " + (await q(page, `[...document.querySelectorAll('[data-admin-model]')].slice(6).map(t => t.textContent).join(" ")`)));
    say("every row is offered: " + (await count(page, "[data-admin-all]")) + " (ADMIN_READ_ALL is not set)");
    await model(page, "Customer");
    say("Customer: " + (await text(page, '[data-admin-count="Customer"]')) + "; columns: " + (await heads(page)) + " (note is hidden: not there)");
    say("  " + JSON.stringify((await firstCells(page)).map((c) => c.replace(/^[0-9a-f]{8}-[0-9a-f]{4} /, ""))) + " (owner is private: ada is given her own, and none of bob's)");
    await model(page, "Vault");
    say("Vault, which has no rule: " + (await text(page, '[data-admin-problem="Vault"]')));
    await model(page, "AdminLog");
    say("AdminLog: " + (await text(page, '[data-admin-problem="AdminLog"]')));

    say("-- a hundred thousand rows");
    const before = Date.now();
    await model(page, "Reading");
    const took = Date.now() - before;
    await until(page, `document.querySelector('[data-admin-count="Reading"]').textContent.includes("rows")`);
    say(`Reading: ${await text(page, '[data-admin-count="Reading"]')}; ${await rowsShown(page)} shown; open in under a second: ${took < 1000}`);
    say("  first: " + JSON.stringify(await firstCells(page, 1).then((r) => r.map((c) => c.split(" ").slice(0, 4).join(" ")))));
    await press(page, "[data-admin-next]");
    await until(page, `document.querySelector('[data-admin-key]')?.dataset.adminKey == "51"`);
    say("  More: " + (await text(page, "[data-admin-page]")) + " begins at " + (await q(page, `document.querySelector('[data-admin-key]').dataset.adminKey`)));
    await press(page, "[data-admin-prev]");
    await until(page, `document.querySelector('[data-admin-key]')?.dataset.adminKey == "1"`);
    await press(page, '[data-admin-head="label"]');
    await sleep(100);
    await press(page, '[data-admin-head="label"]');
    await until(page, `document.querySelector('[data-admin-key]')?.dataset.adminKey == "100000"`);
    say("  sorted by label, downwards: begins at " + (await q(page, `document.querySelector('[data-admin-key]').dataset.adminKey`)));
    say("  found by what a field starts with: " + answer(await rpc(page, "adminCount", ["Reading", { field: "label", text: "reading 0999" }])) + " rows; " + (await rpc(page, "adminRows", ["Reading", { field: "label", text: "reading 0999" }])).v.rows.length + " in the first page");
    say("  the full-text index of Customer, for Leeds: " + answer(await rpc(page, "adminCount", ["Customer", { field: "*", text: "leeds" }])));

    say("-- a row, the row it points at, and what points at that one");
    await model(page, "Order");
    say("Order: " + (await text(page, '[data-admin-count="Order"]')) + "; columns: " + (await heads(page)));
    await press(page, `[data-admin-key="${[...known].find((k) => k[1] == "bob's order")[0]}"]`);
    await until(page, `document.querySelector('[data-admin-line="title"]')`);
    say("opened: " + (await text(page, '[data-admin-line="title"]')) + " · " + (await text(page, '[data-admin-line="total"]')) + " · " + (await text(page, '[data-admin-line="paid"]')));
    say("its doc, whole: " + (await q(page, `document.querySelector('[data-admin-line="doc"]').innerText.includes("x".repeat(400))`)) + "; in the list it was cut: " + ((await rpc(page, "adminRows", ["Order", {}])).v.rows[0].doc.cut?.length ?? "no"));
    await press(page, '[data-admin-line="customer"] [data-admin-ref]');
    await until(page, `document.querySelector('[data-admin-row="Customer"] [data-admin-line="name"]')`);
    say("its customer: " + (await text(page, '[data-admin-line="name"]')) + " · " + (await text(page, '[data-admin-line="city"]')) + "; lines: " + (await q(page, `[...document.querySelectorAll('[data-admin-line]')].map(l => l.dataset.adminLine).join(" ")`)));
    say("pointed at by: " + (await text(page, "[data-admin-pointed]")));
    await press(page, "[data-admin-pointed]");
    await until(page, `document.querySelector('[data-admin-table="Order"] [data-admin-only]')`);
    await until(page, `document.querySelector('[data-admin-count="Order"]').textContent.includes("row")`);
    say("followed back: Order, " + (await text(page, '[data-admin-count="Order"]')) + ", " + (await text(page, "[data-admin-only]").then((t) => t.split(" is ")[0])));

    say("-- a change the rules allow, and bob's page meanwhile");
    await go(bob, "/");
    say("bob sees: " + (await q(bob, `[...document.querySelectorAll('.order')].map(o => o.textContent).join(" | ")`)));
    await press(page, "[data-admin-key]");
    await until(page, `document.querySelector('[data-admin-edit]')`);
    await press(page, "[data-admin-edit]");
    await until(page, `document.querySelector('[data-admin-form]')`);
    say("the fields offered: " + (await q(page, `[...document.querySelectorAll('[data-admin-field]')].map(l => l.dataset.adminField).join(" ")`)) + " (the rule: change title, total, paid if admin)");
    const typeIn = async (field, value) => {
      await q(page, `(() => { const i = document.querySelector('[data-admin-field="${field}"] input'); i.focus(); i.select(); })()`);
      await page.type(value);
      await q(page, `document.querySelector('[data-admin-field="${field}"] input').blur()`);
    };
    await typeIn("title", "checked by ada");
    await typeIn("total", "45.5");
    await press(page, "[data-admin-save]");
    await until(page, `!document.querySelector('[data-admin-form]')`);
    say("saved: " + (await text(page, '[data-admin-line="title"]')) + " · " + (await text(page, '[data-admin-line="total"]')));
    await until(bob, `document.querySelector('.order')?.textContent.includes("checked by ada")`);
    say("bob sees, without asking: " + (await q(bob, `[...document.querySelectorAll('.order')].map(o => o.textContent).join(" | ")`)));

    say("-- changes that are refused, in the words of what refused them");
    await press(page, "[data-admin-edit]");
    await until(page, `document.querySelector('[data-admin-form]')`);
    await typeIn("total", "-5");
    await press(page, "[data-admin-save]");
    await until(page, `document.querySelector('[data-admin-refused]')`);
    say("a hook: " + (await text(page, "[data-admin-refused]")));
    await typeIn("total", "a lot");
    await press(page, "[data-admin-save]");
    await sleep(200);
    say("not a number: " + (await text(page, "[data-admin-refused]")));
    const bobs = [...known].find((k) => k[1] == "bob's order")[0];
    say("a field the rule does not name (by): " + answer(await rpc(page, "adminSet", ["Order", bobs, { by: ids.ada }])));
    say("a model with no change rule: " + answer(await rpc(page, "adminSet", ["Receipt", receipt.id, { by: ids.bob }])) + "; Change is offered there: " + (await (async () => { await model(page, "Receipt"); await press(page, "[data-admin-key]"); await until(page, `document.querySelector('[data-admin-line="scan"]')`); return count(page, "[data-admin-edit]"); })()));
    say("its file is a link through the row: " + (await q(page, `document.querySelector('[data-admin-file]').getAttribute('href').replace(/[0-9a-f-]{36}/, "<key>")`)) + ", " + (await q(page, `fetch(document.querySelector('[data-admin-file]').href).then(r => r.text())`)));
    say("the log's own models, through Data: " + answer(await rpc(page, "adminAdd", ["AdminLog", { who: ids.ada, what: "made up" }])) + " · " + answer(await rpc(page, "adminDel", ["AdminProbe", 1])));
    say("reading past the rules, asked for anyway: " + answer(await rpc(page, "adminRows", ["Vault", { all: true }])));
    for (const [name, args] of [["a runtime table", ["mote_jobs", {}]], ["the accounts", ["user", {}]], ["a name with a quote", ['Order" --', {}]], ["a field that is SQL", ["Order", { field: 'title" OR 1=1 --', text: "x" }]], ["a filter that is SQL", ["Order", { filter: { 'title" OR "1"="1': "x" } }]], ["an order that is SQL", ["Order", { order: "title; DROP TABLE AdminLog" }]]])
      say(`${name}: ${answer(await rpc(page, "adminRows", args))}`);

    say("-- a ticket: a model whose writes wait, changed here");
    const ticket = (await rpc(page, "adminRows", ["Ticket", {}])).v.rows[0];
    say(answer(await rpc(page, "adminSet", ["Ticket", ticket.id, { words: "the door is fixed" }])).replace(ticket.id, "<ticket>"));
    await until(bob, `document.querySelector('.ticket')?.textContent == "the door is fixed"`);
    say("bob's page: " + (await q(bob, `document.querySelector('.ticket').textContent`)));

    say("-- Jobs");
    await tab(page, "Jobs");
    await until(page, `document.querySelector('[data-admin-job]')`);
    const tiles = () => q(page, `[...document.querySelectorAll('[data-admin-section="Jobs"] [data-admin-tile]')].map(t => t.dataset.adminTile + " " + t.querySelector('[data-admin-value]').textContent).join(", ")`);
    say(await tiles());
    say("the first that failed: " + (await text(page, '[data-admin-state="failed"] [data-admin-words]')));
    await press(page, '[data-admin-state="failed"] [data-admin-retry]');
    await sleep(900);
    await press(page, "[data-admin-refresh]");
    await sleep(400);
    say("tried again (it fails again, having one try): " + (await tiles()));
    say("its tries began again: " + (await rpc(page, "adminJobs", ["failed", "mail"])).v.jobs.map((j) => j.tries).join(","));

    say("-- Usage, which this program also takes");
    await tab(page, "Usage");
    await until(page, `document.querySelector('[data-usage-panel] [data-usage-section]')`);
    say("the usage panel is drawn in its tab: " + (await count(page, "[data-usage-panel]")) + "; sections " + ((await count(page, "[data-usage-section]")) > 3) + "; bob's own try at it: " + (await rpc(bob, "usagePeople", [7])).status);

    say("-- Health");
    await go(page, "/");
    await press(page, "#break");
    await sleep(500);
    await admin(page);
    await tab(page, "Health");
    await until(page, `document.querySelector('[data-admin-fault]')`);
    const api = JSON.parse((await import("node:fs")).readFileSync(process.env.E3_API, "utf8"));
    say("the build is the one api.json names: " + ((await rpc(page, "adminHealth")).v.info.build == api.build));
    say("databases: " + (await q(page, `[...document.querySelectorAll('[data-admin-db]')].map(d => d.dataset.adminDb).join(", ")`)) + "; snapshots: " + (await text(page, "[data-admin-snapshots]")));
    say("settings: " + (await q(page, `[...document.querySelectorAll('[data-admin-setting]')].map(d => d.innerText.replace(/\\s+/g, " ")).filter(s => !s.startsWith("MOTE_") || s.startsWith("MOTE_ACCOUNTS") || s.startsWith("MOTE_DATA")).join(" · ")`)));
    say("a MOTE_ setting's value is nowhere in what was sent: " + !JSON.stringify((await rpc(page, "adminHealth")).v).includes(process.env.E3_ACCOUNTS));
    say("faults: " + (await text(page, "[data-admin-fault]").then((t) => t.replace(/ \w+, \w+ \d+ [\d:]+ [AP]M [0-9a-f]+ /, " <when> <id> "))));
    say("the accounts are shared: " + (await q(page, `document.querySelector('[data-admin-section="Health"]').innerText.includes("The accounts are shared with other apps.")`)));

    say("-- Access");
    await tab(page, "Access");
    await until(page, `document.querySelector('[data-admin-call]')`);
    const access = (await rpc(page, "adminAccess")).v;
    say(`worth a look: ${await count(page, "[data-admin-look-at]")} shown, ${access.worth_a_look.length} in the report (E3_LOOKS, as the compiler prints it: ${process.env.E3_LOOKS})`);
    say("a door of the extension, as the report has it: " + (await text(page, '[data-admin-call="adminRows"]')));
    say("a model: " + (await text(page, '[data-admin-access-model="Vault"]')));

    say("-- People: signing someone out everywhere, in an app that shares the accounts");
    const cy = await page.another(process.env.E3_PLAIN);
    await join(cy, "cy");
    known.set((await rpc(cy, "auth.me")).v.id, "cy");
    say("cy, in the other app: " + (await text(cy, "#who")));
    await tab(page, "People");
    await until(page, `document.querySelector('[data-admin-account="cy@depot.test"]')`);
    say((await text(page, '[data-admin-count="people"]')) + "; " + (await text(page, '[data-admin-section="People"] > div:first-child')));
    await press(page, '[data-admin-account="cy@depot.test"]');
    await until(page, `document.querySelector('[data-admin-session]')`);
    say("cy: " + (await count(page, "[data-admin-session]")) + " session; write is offered: " + (await count(page, "[data-admin-write]")) + " (the page says write=true; the back end's ADMIN_ACT_WRITE is not set)");
    await press(page, "[data-admin-signout]");
    await press(page, "[data-admin-signout-yes]");
    await until(page, `document.querySelector('[data-admin-nosessions]')`);
    say("after: " + (await text(page, "[data-admin-nosessions]")));
    say("cy's browser, asked who it is: " + answer(await rpc(cy, "auth.me")));

    say("-- People: acting as bob, to look");
    await press(page, "[data-admin-back]");
    await until(page, `document.querySelector('[data-admin-account="root@depot.test"]')`);
    await press(page, '[data-admin-account="root@depot.test"]');
    await until(page, `document.querySelector('[data-admin-look]')`);
    await press(page, "[data-admin-look]");
    await until(page, `document.querySelector('[data-admin-refused]')`);
    say("as root, another admin: " + (await text(page, "[data-admin-refused]")) + " · banner: " + (await banner(page)));
    say("as herself: " + answer(await rpc(page, "adminActAs", [ids.ada, false])) + "; to write, asked for anyway: " + answer(await rpc(page, "adminActAs", [ids.bob, true])));
    await press(page, "[data-admin-back]");
    await until(page, `document.querySelector('[data-admin-account="bob@depot.test"]')`);
    await press(page, '[data-admin-account="bob@depot.test"]');
    await until(page, `document.querySelector('[data-admin-look]')`);
    await gather(page);
    await press(page, "[data-admin-look]");
    await until(page, `document.querySelector('[data-mote-acting]') && location.hash.replace("#", "") == "/"`);
    await until(page, `document.querySelectorAll('.order').length == 1`);
    say("the banner: " + (await banner(page)) + "; at " + (await q(page, `location.hash`)));
    say("ada sees bob's page: " + (await q(page, `[...document.querySelectorAll('.order')].map(o => o.textContent).join(" | ")`)));
    await press(page, "#ticket");
    await until(page, `document.querySelector('#said').textContent.includes("looking")`);
    say("a write there: " + (await text(page, "#said")).replace(/^\S+\s+/, "") + "; tickets: " + (await count(page, ".ticket")));
    say("the panel's doors, while she is bob: " + answer(await rpc(page, "adminAbout")));
    say("bob's own session is as it was: " + answer(await rpc(bob, "auth.me")).replace(/"email".*/, "…"));
    await admin(bob);
    await go(bob, "/");
    await gather(page);
    await q(page, `document.querySelector('[data-mote-acting] button').click()`);
    await until(page, `!document.querySelector('[data-mote-acting]') && document.querySelectorAll('.order').length == 2`);
    say("End: " + (await banner(page)) + "; orders she reads again: " + (await count(page, ".order")));

    say("-- the Log");
    await admin(page);
    await tab(page, "Log");
    await until(page, `document.querySelector('[data-admin-log]')`);
    for (const line of await q(page, `[...document.querySelectorAll('[data-admin-log]')].map(l => l.innerText.replace(/\\s+/g, " ").replace(/^\\w+, \\w+ \\d+ [\\d:]+ [AP]M /, ""))`)) say("  " + named(line).replace(/ [0-9a-f]{8}-[0-9a-f]{4}/, " <an id>"));

    say("-- what ada's page was ever sent");
    const all = await gather(page);
    const has = (words) => all.filter((b) => b.includes(words)).length;
    say(`answers and frames read, more than a hundred: ${all.length > 100}; with a customer's name in them (they are read): ${has('"name":"bob"') > 0}; with the hidden note in them: ${has("no page reads")}; with the row no rule opens: ${has("kept from every page")}; in the page as it stands: ${await q(page, `document.documentElement.innerHTML.includes("no page reads")`)}`);
    say("bob's customer, as ada is given it: " + JSON.stringify((await rpc(page, "adminRows", ["Customer", { field: "name", text: "bob" }])).v.rows.map((r) => ({ name: r.name, owner: r.owner, note: r.note }))));

    say("-- the panel as a page: light, dark, a phone's width");
    const look = async (label, name) => {
      await tab(page, name);
      if (name == "Data") await model(page, "Order");
      await sleep(250);
      const m = await q(page, `(() => {
        const section = document.querySelector('[data-admin-section]');
        const box = section.getBoundingClientRect();
        const bg = getComputedStyle(section).backgroundColor.match(/[0-9.]+/g).slice(0, 3).map(Number);
        const fg = getComputedStyle(section.querySelector('div')).color.match(/[0-9.]+/g).slice(0, 3).map(Number);
        const lum = c => (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255;
        const table = section.querySelector('table')?.parentElement;
        const tabs = document.querySelector('[data-admin-tabs]');
        return {
          insideThePage: box.left >= 0 && box.right <= innerWidth + 1,
          noSideScroll: document.documentElement.scrollWidth <= innerWidth,
          tabsScrollInTheirRow: tabs.scrollWidth > tabs.clientWidth ? getComputedStyle(tabs).overflowX == "auto" : "fit",
          tableScrollsInItsBox: table ? (table.scrollWidth > table.clientWidth ? getComputedStyle(table).overflowX == "auto" : "fits") : "none",
          firstColumnStays: table ? getComputedStyle(table.querySelector('td')).position : "none",
          ground: lum(bg) > 0.5 ? "light" : "dark", ink: lum(fg) > 0.5 ? "light" : "dark",
        };
      })()`);
      say(`${label}, ${name}: ${JSON.stringify(m)}`);
      if (process.env.E3_SHOT) await page.shot(`${process.env.E3_SHOT}/${(label + " " + name).replace(/[^a-z0-9]+/gi, "-")}.png`);
    };
    await page.size(900, 700);
    await look("900 wide, light", "Data");
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
    await look("900 wide, dark", "Data");
    await look("900 wide, dark", "Health");
    await page.size(390, 800);
    await look("390 wide, dark", "Data");
    await look("390 wide, dark", "People");
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
    await look("390 wide, light", "Jobs");
    await page.size(900, 700);

    say("-- a page of the program's own, made of the pieces");
    await go(page, "/mine");
    await until(page, `document.querySelector('[data-admin-table="Order"] [data-admin-key]') && document.querySelector('[data-admin-job]')`);
    say("AdminData model=\"Order\": " + (await text(page, '[data-admin-count="Order"]')) + ", a choice of models: " + (await count(page, "[data-admin-models]")) + "; AdminJobs: " + ((await count(page, "[data-admin-job]")) > 0) + "; UsageChart beside them: " + (await count(page, '[data-usage-section="checkout"]')));

    say("-- the same program with no usage (and no Usage tab), at the same accounts");
    const plain = await page.another(process.env.E3_PLAIN);
    await enter(plain, "ada");
    await admin(plain);
    say("tabs: " + (await q(plain, `[...document.querySelectorAll('[data-admin-tab]')].map(t => t.textContent).join(", ")`)));
    await until(plain, `document.querySelector('[data-admin-account]')`);
    say("People there: " + (await text(plain, '[data-admin-count="people"]')) + " (the same accounts)");
    await tab(plain, "Data");
    await until(plain, `document.querySelector('[data-admin-models]')`);
    await press(plain, "[data-admin-more]");
    say("models: " + (await q(plain, `[...document.querySelectorAll('[data-admin-model]')].map(t => t.textContent).join(" ")`)));
    return out;
  }

  // ---- ADMIN_READ_ALL=1, ADMIN_ACT_WRITE=1
  say("-- every row, to read: the back end says ADMIN_READ_ALL=1");
  await admin(page);
  await tab(page, "Data");
  await until(page, `document.querySelector('[data-admin-models]')`);
  say("the switch is offered: " + (await count(page, "[data-admin-all]")) + "; " + (await text(page, '[data-admin-section="Data"] > div:first-child')));
  await press(page, "[data-admin-all]");
  await until(page, `document.querySelector('[data-admin-section="Data"]').innerText.includes("past the rules")`);
  say("on: " + (await text(page, '[data-admin-section="Data"] > div:first-child')));
  await model(page, "Vault");
  say("Vault: " + (await text(page, '[data-admin-count="Vault"]')) + ", " + JSON.stringify((await firstCells(page, 1)).map((c) => c.replace(/^\S+ /, ""))));
  await model(page, "Customer");
  say("Customer's columns: " + (await heads(page)) + " (neither the hidden note nor the private owner)");
  say("Add is offered: " + (await count(page, "[data-admin-add]")));
  await press(page, "[data-admin-key]");
  await until(page, `document.querySelector('[data-admin-line="name"]')`);
  say("a row opened: Change " + (await count(page, "[data-admin-edit]")) + ", Remove " + (await count(page, "[data-admin-remove]")) + "; lines: " + (await q(page, `[...document.querySelectorAll('[data-admin-line]')].map(l => l.dataset.adminLine).join(" ")`)));
  say("asked of the hidden field anyway: " + answer(await rpc(page, "adminRows", ["Customer", { all: true, field: "note", text: "a note" }])));
  say("asked of the private one: " + answer(await rpc(page, "adminRows", ["Customer", { all: true, filter: { owner: ids.bob } }])));
  say("a write is still under the rules: " + answer(await rpc(page, "adminAdd", ["Vault", { word: "mine" }])));
  await press(page, "[data-admin-more]");
  await model(page, "AdminLog");
  say("AdminLog is read: " + (await text(page, '[data-admin-count="AdminLog"]')));
  const all = await gather(page);
  say(`in all that was sent, the hidden note: ${all.filter((b) => b.includes("no page reads")).length}; the row no rule opens (which this admin was shown): ${all.filter((b) => b.includes("kept from every page")).length > 0}`);

  say("-- acting as bob, able to write: ADMIN_ACT_WRITE=1, and the page says write=true");
  await tab(page, "People");
  await until(page, `document.querySelector('[data-admin-account="bob@depot.test"]')`);
  await press(page, '[data-admin-account="bob@depot.test"]');
  await until(page, `document.querySelector('[data-admin-write]')`);
  await press(page, "[data-admin-write]");
  say("asked once more: " + (await text(page, "[data-admin-write-yes]")) + "; nothing begun: " + (await banner(page)));
  await press(page, "[data-admin-write-yes]");
  await until(page, `document.querySelector('[data-mote-acting]') && document.querySelectorAll('.order').length == 1`);
  say("the banner: " + (await banner(page)));
  await press(page, "#ticket");
  await until(page, `document.querySelectorAll('.ticket').length == 2`);
  say("a write there, as bob: tickets " + (await count(page, ".ticket")));
  await until(bob, `document.querySelectorAll('.ticket').length == 2`);
  say("bob's page has it: " + (await count(bob, ".ticket")) + "; both are his: " + (await rpc(bob, "Ticket.find", [{}])).v.every((t) => t.by == ids.bob));
  await q(page, `document.querySelector('[data-mote-acting] button').click()`);
  await until(page, `!document.querySelector('[data-mote-acting]') && document.querySelectorAll('.order').length == 2`);

  say("-- Health: snapshots");
  await admin(page);
  await tab(page, "Health");
  await until(page, `document.querySelector('[data-admin-snapshot]')`, 200);
  say("snapshots are listed: " + ((await count(page, "[data-admin-snapshot]")) > 0) + "; MOTE_BACKUP: " + (await text(page, '[data-admin-setting="MOTE_BACKUP"]')));

  say("-- the Log");
  await tab(page, "Log");
  await until(page, `document.querySelector('[data-admin-log]')`);
  for (const line of await q(page, `[...document.querySelectorAll('[data-admin-log]')].map(l => l.innerText.replace(/\\s+/g, " ").replace(/^\\w+, \\w+ \\d+ [\\d:]+ [AP]M /, ""))`)) say("  " + named(line).replace(/ [0-9a-f]{8}-[0-9a-f]{4}/, " <an id>"));
  return out;
};
