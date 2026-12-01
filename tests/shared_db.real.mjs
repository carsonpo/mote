// Two different programs, two back ends, one database: tests/shared_db/pro (the shop's
// app, port 5872) and tests/shared_db/customer (the customers', 5873), both given
// MOTE_SQL=file:<one folder>, each with a data folder of its own. Asked directly, as a
// customer (Ada), another (Bo), someone at the shop (Sam) and nobody. Run by Bun (whose
// WebSocket can be given a cookie, and which opens the database itself to look, and to forge).
//
//   bun shared_db.real.mjs <tests/out> <mote>
//
// The driver starts and stops the back ends itself: both at the same instant on an empty
// folder, a second back end of the shop's app, programs that the database refuses.
import { Database } from "bun:sqlite";
import fs from "node:fs";
import http from "node:http";
import { spawn, spawnSync } from "node:child_process";

const [out, mote] = process.argv.slice(2);
const shared = `${out}/shared_db-db`;
const at = { pro: 5872, customer: 5873, pro2: 5874, other: 5875 };
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const known = new Map();
const name = (text) => {
  let t = String(text);
  for (const [id, label] of known) t = t.split(id).join(`<${label}>`);
  return t.split(out).join("<out>");
};
const say = (what, got) => console.log(`${name(what)}: ${name(typeof got == "string" ? got : JSON.stringify(got))}`);

// A back end: `app` is the built program, `as` what it is called here (its port, its data folder).
const backs = {};
const start = (app, as, env = {}) => {
  const child = spawn("bun", ["server/main.js", "--port", String(at[as])], {
    cwd: `${out}/shared_db-${app}`,
    env: { ...process.env, MOTE_SQL: `file:${shared}`, MOTE_DATA: `${out}/shared_db-${as}-data`, STAFF_KEY: "the-key", WHO: as, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  // (`log`: what it said on standard error, and every line of its log, on standard output, that is a
  // warning or a fault. The line it writes for each call is not kept.)
  const back = { child, log: "", gone: new Promise((ok) => child.on("exit", ok)) };
  child.stderr.on("data", (d) => (back.log += d));
  let rest = "";
  child.stdout.on("data", (d) => {
    const lines = (rest + d).split("\n");
    rest = lines.pop();
    for (const text of lines) {
      let line = null;
      try {
        line = JSON.parse(text);
      } catch {
        back.log += text + "\n";
      }
      if (line && (line.level == "warn" || line.level == "error")) back.log += `${line.level}: ${line.msg}${line.where ? ` (${line.where})` : ""}: ${line.words ?? ""}\n`;
    }
  });
  backs[as] = back;
  return back;
};
const up = async (as) => {
  for (let i = 0; i < 200; i++) {
    if (backs[as].child.exitCode != null) return false;
    if (await fetch(`http://localhost:${at[as]}/rpc/none`, { method: "POST", body: "[]" }).then(() => true, () => false)) return true;
    await sleep(25);
  }
  return false;
};
const stop = async (as, how = "SIGTERM") => {
  backs[as].child.kill(how);
  await backs[as].gone;
};
// A browser's cookies, a jar a person: the apps are on one host, so a jar is sent to both.
const jars = {};
const raw = async (as, jar, fn, args = []) => {
  const r = await fetch(`http://localhost:${at[as]}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: jars[jar] ? { cookie: jars[jar] } : {} });
  for (const cookie of r.headers.getSetCookie()) jars[jar] = cookie.split(";")[0];
  const answer = await r.json().catch(() => ({}));
  return { status: r.status, v: answer.v, e: answer.e };
};
const call = async (as, jar, fn, args) => {
  const r = await raw(as, jar, fn, args);
  return r.status == 200 ? r.v : `refused (${r.status}): ${r.e}`;
};
// A page's open line: what it was sent for each value it keeps, newest last.
const line = async (as, jar) => {
  const ws = new WebSocket(`ws://localhost:${at[as]}/live`, { headers: jars[jar] ? { cookie: jars[jar] } : {} });
  await new Promise((ok) => (ws.onopen = ok));
  const got = { ws, vals: {}, events: [], all: [], n: 0 };
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    got.all.push(m.data);
    if (d.t == "val") (got.vals[d.id] ??= []).push(d.v);
    if (d.t == "ev") got.events.push([d.n, d.v]);
  };
  got.keep = async (fn, args) => {
    const id = ++got.n;
    ws.send(JSON.stringify({ t: "sub", id, n: fn, a: args }));
    for (let i = 0; i < 100 && !got.vals[id]; i++) await sleep(10);
    return id;
  };
  got.last = (id) => got.vals[id]?.at(-1);
  return got;
};
// Waits until `test` holds; gives how long it took, or none if it never did (two seconds).
const until = async (test) => {
  const from = performance.now();
  while (performance.now() - from < 2000) {
    if (test()) return performance.now() - from;
    await sleep(5);
  }
  return null;
};
const soon = (ms) => (ms == null ? "never" : ms < 1000 ? "within a second" : `late (${Math.round(ms)} ms)`);
const db = () => new Database(`${shared}/app.sqlite`);
const ask = (sql, ...params) => {
  const d = db();
  try {
    return d.query(sql).all(...params);
  } finally {
    d.close();
  }
};

console.log("-- both started at the same instant, on an empty folder");
start("pro", "pro");
start("customer", "customer");
say("both are up", [await up("pro"), await up("customer")]);
for (let i = 0; i < 200 && (!fs.existsSync(`${shared}/app.sqlite`) || ask("select count(*) n from sqlite_master where name = 'mote_apps'")[0].n == 0 || ask("select count(*) n from mote_apps")[0].n < 2); i++) await sleep(25);
say("neither logged anything", [backs.pro.log.trim(), backs.customer.log.trim()]);
say("the programs that keep their models there", ask("select app, version from mote_apps order by app"));
say("each table made once", ask("select name from sqlite_master where type = 'table' and name not like 'mote_%' and name not like 'sqlite_%' order by name").map((r) => r.name));
say("the database is in the shared folder, and in neither app's own", [fs.existsSync(`${shared}/app.sqlite`), fs.existsSync(`${out}/shared_db-pro-data/app.sqlite`), fs.existsSync(`${out}/shared_db-customer-data/app.sqlite`)]);

console.log("-- one sign-in, one set of rows");
const ada = await call("customer", "ada", "auth.signUp", ["ada@home.test", "password of ada"]);
const bo = await call("customer", "bo", "auth.signUp", ["bo@home.test", "password of bo"]);
const sam = await call("pro", "sam", "auth.signUp", ["sam@shop.test", "password of sam"]);
known.set(ada.id, "ada").set(bo.id, "bo").set(sam.id, "sam");
say("the accounts are beside the models (MOTE_ACCOUNTS is unset), and in neither app's own folder", [fs.existsSync(`${shared}/mote_auth.sqlite`), fs.existsSync(`${out}/shared_db-pro-data/mote_auth.sqlite`), fs.existsSync(`${out}/shared_db-customer-data/mote_auth.sqlite`)]);
say("Sam, who signed up at the shop's app, is someone at the customers' too", (await call("customer", "sam", "auth.me"))?.email);
say("Sam is taken on (the shop's app)", await call("pro", "sam", "hire", ["the-key"]));
const adaRow = await call("customer", "ada", "Customer.add", [{ name: "Ada" }]);
const boRow = await call("customer", "bo", "Customer.add", [{ name: "Bo" }]);
known.set(adaRow.id, "Ada's customer row").set(boRow.id, "Bo's customer row");
say("Ada's row, made in the customers' app, read by Sam in the shop's", (await call("pro", "sam", "Customer.find", [{}, { order: "name" }])).map((c) => c.name));
say("and by Bo in either app: only his own", [(await call("customer", "bo", "Customer.find", [{}])).map((c) => c.name), (await call("pro", "bo", "Customer.find", [{}])).map((c) => c.name)]);

console.log("-- a write in one app reaches the other's pages");
const adaLine = await line("customer", "ada");
const boLine = await line("customer", "bo");
const samLine = await line("pro", "sam");
const adaOrders = await adaLine.keep("Order.find", [{}, { order: "at" }]);
const boOrders = await boLine.keep("Order.find", [{}, { order: "at" }]);
const samOrders = await samLine.keep("Order.find", [{}, { order: "at" }]);
const adaPrices = await adaLine.keep("Price.find", [{}, { order: "item" }]);
const items = (rows) => (rows ?? []).map((o) => `${o.item}: ${o.state}`);
const chair = await call("customer", "ada", "Order.add", [{ customer: adaRow.id, item: "a chair" }]);
known.set(chair.id, "the chair");
say("Ada orders a chair in the customers' app: Sam's list, in the shop's app, has it", soon(await until(() => samLine.last(samOrders)?.length == 1)));
say("Sam's list", items(samLine.last(samOrders)));
say("Sam says it is ready, in the shop's app", (await call("pro", "sam", "Order.set", [chair.id, { state: "ready" }])).state);
say("Ada's list, in the customers' app, says so", soon(await until(() => adaLine.last(adaOrders)?.[0]?.state == "ready")));
say("Ada's list", items(adaLine.last(adaOrders)));
say("Bo's line was sent his own list once, and nothing since", boLine.all);
say("what the shop keeps of the order is in neither page's row", [Object.keys(adaLine.last(adaOrders)[0]).includes("cost"), Object.keys(samLine.last(samOrders)[0]).includes("cost")]);
say("the shop sets a price (a `server fn` of its own)", await call("pro", "sam", "price", ["a chair", 4000]));
say("the customers' price list has it", soon(await until(() => adaLine.last(adaPrices)?.length == 1)));
say("a write around the models, with `changed(\"Price\")`, in the shop's app", await call("pro", "sam", "sale"));
say("the customers' price list follows", soon(await until(() => adaLine.last(adaPrices)?.[0]?.cents == 3999)));
say("a hook runs in the app that made the write", await call("pro", "sam", "heard"));

console.log("-- a model one app only reads");
say("the customers' app has no call that writes a price", [(await raw("customer", "ada", "Price.add", [{ item: "a sofa", cents: 1 }])), (await raw("customer", "sam", "Price.set", ["x", { cents: 1 }])), (await raw("customer", "sam", "Price.del", ["x"]))].map((r) => `${r.status} ${r.e}`));
say("nor Sam's staff row, though he is the one asking", (await raw("customer", "sam", "Staff.add", [{ who: sam.id }])).status);
say("it reads them", [(await call("customer", "nobody", "Price.find", [{}])).map((p) => p.cents), (await call("customer", "sam", "Staff.count", [{}]))]);
say("the shop writes a note about Ada (a model the customers' app only reads)", await call("pro", "sam", "note", [adaRow.id, "pays late"]));
say("Ada takes her own row away in the customers' app: the note would go with it", await call("customer", "ada", "Customer.del", [adaRow.id]));
say("nothing went", [await call("pro", "sam", "Customer.count", [{}]), await call("pro", "sam", "note", [boRow.id, "pays early"])]);

console.log("-- a record that nobody's write made");
// Anything that can write the database can append to `mote_changes`. All a record can cause
// is that kept values are worked out again, each under its own reader's rule.
const cost = await call("pro", "sam", "cost", [chair.id, 1234]);
const before = [adaLine.all.length, boLine.all.length, samLine.all.length];
const forge = (kind, data, app = "Pro") => db().query("insert into mote_changes (by, app, kind, at, data) values ('someone', ?, ?, ?, ?)").run(app, kind, Date.now(), typeof data == "string" ? data : JSON.stringify(data));
forge("m", [{ m: "Order", b: null, a: { id: "forged", customer: boRow.id, item: "THE SECRET", state: "new", cost: 99 } }]);
forge("m", [{ m: "Order", b: { id: chair.id, customer: boRow.id, item: "a chair", state: "ready" }, a: { id: chair.id, customer: boRow.id, item: "a chair", state: "new" } }]);
forge("m", [{ m: "Order", x: 1 }, { m: "Customer", x: 1 }, { m: "Nothing" }, { m: "__proto__", a: {} }, null, 7, { m: "Order", a: [1, 2] }]);
forge("m", "this is not JSON");
forge("m", { not: "a list" });
forge("nonsense", [1, 2, 3]);
forge("c", [{ no: "name" }]);
await sleep(600);
say("forged records were read by both back ends, which went on", [await call("pro", "sam", "Order.count", [{}]), await call("customer", "ada", "Order.count", [{}])]);
say("Bo, whom the records named, was sent nothing: his list is what his rule gives", [boLine.all.length - before[1], items(boLine.last(boOrders))]);
say("Ada's and Sam's lists were worked out again, found the same, and not sent", [adaLine.all.length - before[0], samLine.all.length - before[2], cost]);
// (A forged `changed("Order")` has every list of orders sent again: to each reader, their own.)
forge("c", ["Order"]);
await sleep(600);
say("a forged `changed`: each is sent their own list again, and Bo's is still empty", [adaLine.all.length - before[0], boLine.all.length - before[1], samLine.all.length - before[2], items(boLine.last(boOrders))]);
say("nobody was ever sent the secret, or the row as a record had it", [adaLine.all, boLine.all, samLine.all].some((all) => all.some((text) => text.includes("SECRET") || text.includes("forged"))) ? "LEAKED" : "nobody");
say("neither back end logged a fault", [backs.pro.log.trim(), backs.customer.log.trim()]);

console.log("-- events are a program's own");
start("pro", "pro2");
say("a second back end of the shop's app is up", await up("pro2"));
const sam2 = await line("pro2", "sam");
const sam2Orders = await sam2.keep("Order.find", [{}, { order: "at" }]);
say("its pages have the same rows", items(sam2.last(sam2Orders)));
await call("pro", "sam", "shout", ["tea is ready"]);
say("an `emit` in one back end of the shop's app is heard by a page of the other", soon(await until(() => sam2.events.length == 1)));
say("what it heard", sam2.events);
await sleep(300);
say("and by the first one's own page, once", samLine.events);
say("the customers' app, another program, hears nothing of it", [adaLine.events, boLine.events]);

console.log("-- `server every … once`: one back end of the two runs it");
await sleep(1200);
const ticks = await call("pro", "sam", "ticks");
const by = [...new Set(ticks)];
say("ticks so far are all one back end's", by.length == 1 && ticks.length >= 4);
say("which holds the lease", ask("select name from mote_lease where until > ? and name like 'every:%'", Date.now()).map((r) => r.name.replace(/:\d+\)$/, ":<line>)")));
// The one that held it is stopped hard: the other takes over when its time is out.
const holder = by[0];
const other = holder == "pro" ? "pro2" : "pro";
await stop(holder, "SIGKILL");
let took = false;
for (let i = 0; i < 100 && !took; i++) {
  await sleep(100);
  took = (await call(other, "sam", "ticks")).includes(other);
}
say("stopped hard, the other back end takes over when the lease runs out", took);
// The one that was stopped is started again, and the one that holds the lease now is asked to
// stop (SIGTERM): it lets the lease go, and the block is the other's at its next turn, not
// when the lease would have run out (five seconds and more from the last tick).
start("pro", holder);
await up(holder);
const had = (await call(holder, "sam", "ticks")).filter((who) => who == holder).length;
await stop(other);
const asked = Date.now();
let after = 0;
for (let i = 0; i < 100 && !after; i++) {
  await sleep(50);
  if ((await call(holder, "sam", "ticks")).filter((who) => who == holder).length > had) after = Date.now() - asked;
}
say("asked to stop, it lets its lease go: the other takes the block over at once, long before the lease would have run out", after > 0 && after < 2500 ? true : `after ${after} ms`);
say("it stopped with nothing wrong", [backs[other].child.exitCode, backs[other].log.trim()]);
// (From here on the shop's app is the one on its first port again.)
if (other == "pro") {
  start("pro", "pro");
  await up("pro");
  await stop("pro2", "SIGKILL");
}

console.log("-- an `atomic` block in one app, a write in the other");
await stop("customer");
start("customer", "customer", { MOTE_SQL: `file:${shared}?wait=400&poll=20` });
await up("customer");
let waiting = 0;
const slowServer = http.createServer((req, res) => {
  waiting += 1;
  setTimeout(() => {
    waiting -= 1;
    res.end("ok");
  }, 1500);
}).listen(5876, "127.0.0.1");
await sleep(100);
const block = call("pro", "sam", "slow", ["a held price", "http://127.0.0.1:5876/"]);
for (let i = 0; i < 400 && !waiting; i++) await sleep(5);
let from = performance.now();
const refused = await raw("customer", "bo", "Order.add", [{ customer: boRow.id, item: "a table" }]);
let took2 = performance.now() - from;
say("the shop's block holds its turn; Bo's order in the customers' app, after waiting as long as it was told (400 ms)", `${refused.status} ${refused.e}`);
say("it waited about that long, and no longer", took2 > 350 && took2 < 1200);
from = performance.now();
say("reads in the customers' app go on meanwhile, and see the last state kept", [(await call("customer", "bo", "Order.count", [{}])), (await call("customer", "bo", "Price.has", [{ item: "a held price" }]))]);
say("at once", performance.now() - from < 300);
say("a `server fn` can meet it", await call("customer", "bo", "tryAdd", ["Bo again"]));
say("the block is still waiting", waiting == 1);
say("the block ends", await block);
const table = await call("customer", "bo", "Order.add", [{ customer: boRow.id, item: "a table" }]);
known.set(table.id, "the table");
say("and Bo's order goes through", table.item);
say("the customers' app's own hook heard its order; the shop's did not", (await call("customer", "bo", "heard")).filter((h) => h.includes("table")));
slowServer.close();

console.log("-- files: sent to one app, served by the other, under the row's rule");
const sent = await fetch(`http://localhost:${at.customer}/file?name=sketch.txt`, { method: "POST", body: "a sketch of the lamp", headers: { cookie: jars.ada } });
const file = (await sent.json()).v;
const lamp = await call("customer", "ada", "Order.add", [{ customer: adaRow.id, item: "a lamp", photo: { id: file.id } }]);
known.set(lamp.id, "the lamp").set(file.id, "the file");
say("Ada sends a file with an order, in the customers' app", lamp.photo);
say("the bytes are in the shared folder, and in neither app's own", [fs.existsSync(`${shared}/files/${file.id}`), fs.existsSync(`${out}/shared_db-customer-data/files`), fs.existsSync(`${out}/shared_db-pro-data/files`)]);
const get = async (as, jar) => {
  const r = await fetch(`http://localhost:${at[as]}${lamp.photo.url}`, { headers: jars[jar] ? { cookie: jars[jar] } : {} });
  return `${r.status} ${(await r.text()).slice(0, 30)}`;
};
say("the shop's app serves it to Sam", await get("pro", "sam"));
say("and to Ada, whose order it is", await get("pro", "ada"));
say("not to Bo, in either app; nor to nobody", [await get("pro", "bo"), await get("customer", "bo"), await get("pro", "nobody")]);
// A file being received by one app, and one just sent that no row has taken, are not the other's to sweep.
fs.writeFileSync(`${shared}/files/0123456789abcdef0123456789abcdef.part`, "half a file, arriving");
fs.writeFileSync(`${shared}/files/fedcba9876543210fedcba9876543210`, "what a stop left behind, two hours ago");
fs.utimesSync(`${shared}/files/fedcba9876543210fedcba9876543210`, Date.now() / 1000 - 7200, Date.now() / 1000 - 7200);
const pending = await (await fetch(`http://localhost:${at.customer}/file?name=later.txt`, { method: "POST", body: "for an order not made yet", headers: { cookie: jars.ada } })).json();
await stop("pro");
start("pro", "pro");
await up("pro");
await sleep(2600);
say("the shop's app, started again, sweeps: what the customers' app is receiving, and what it holds for an order to come, stay", [fs.existsSync(`${shared}/files/0123456789abcdef0123456789abcdef.part`), fs.existsSync(`${shared}/files/${pending.v.id}`)]);
// (A file no row knows is never swept: it is counted in the log. docs/back-end.md, "Files no row knows".)
say("what no row knows and nobody has touched for two hours is kept", `${fs.existsSync(`${shared}/files/fedcba9876543210fedcba9876543210`) ? "still there" : "gone"}, the log says so: ${backs.pro.log.includes("warn: stored files no row knows: kept")}`);
say("the sweep's lease is let go when it is done", ask("select count(*) n from mote_lease where name = 'files' and until > ?", Date.now())[0].n == 0);
say("Sam takes the order away in the shop's app", await call("pro", "sam", "Order.del", [lamp.id]));
say("the file is gone from the folder, and from the customers' app", [fs.existsSync(`${shared}/files/${file.id}`), await get("customer", "ada")]);

console.log("-- other programs at the same database");
const tables = () => ask("select name, sql from sqlite_master where name not like 'sqlite_%' order by name").map((r) => `${r.name}: ${r.sql}`).join("\n");
const rows = () => ["Customer", "Order", "Note", "Staff", "Heard"].map((t) => ask(`select count(*) n from "${t}"`)[0].n);
const [tablesWere, rowsWere] = [tables(), rows()];
start("kiosk", "other");
say("a program that keeps only the price list starts", await up("other"));
say("and reads it", (await call("other", "nobody", "Price.find", [{}, { order: "item" }])).map((p) => `${p.item} ${p.cents}`));
say("it has no call for the models it does not declare", (await raw("other", "sam", "Order.find", [{}])).status);
say("the tables it does not declare are as they were, and so are their rows", tables() == tablesWere && JSON.stringify(rows()) == JSON.stringify(rowsWere));
const kioskLine = await line("other", "nobody");
const kioskPrices = await kioskLine.keep("Price.find", [{}, { order: "item" }]);
await call("pro", "sam", "price", ["a stool", 900]);
say("a price set in the shop's app is in its list", soon(await until(() => kioskLine.last(kioskPrices)?.some((p) => p.item == "a stool"))));
await stop("other");
for (const rogue of ["rogue_type", "rogue_must"]) {
  start(rogue, "other");
  await backs.other.gone;
  say(`${rogue}: refused as it starts`, backs.other.log.trim());
}
say("nothing of theirs was kept", [ask("select app from mote_apps order by app").map((r) => r.app), tables() == tablesWere]);
start("newer", "other");
say("a newer build, with one more field that has a default, starts", await up("other"));
await call("pro", "sam", "price", ["a bench", 7000]);
say("a price the shop's app adds without the field has the default", await call("other", "nobody", "labels"));
say("the shop's app, which does not declare the field, reads on", (await call("pro", "sam", "Price.find", [{}, { order: "item" }])).map((p) => Object.keys(p).sort().join(",")).at(-1));
await stop("other");
// Both apps start again on what is there: nothing to do, and nothing lost.
await stop("customer");
await stop("pro");
start("pro", "pro");
start("customer", "customer");
say("both start again", [await up("pro"), await up("customer")]);
say("with the rows they left", [await call("pro", "sam", "Order.count", [{}]), (await call("customer", "nobody", "Price.count", [{}]))]);
say("what was logged since", [backs.pro.log.trim(), backs.customer.log.trim()]);
console.log("-- the models change: each program has its own lock, and they have one database");
// The package's Order gains a field with a default. The shop's own Tick has a field renamed and one dropped.
const edit = (file, was, now) => {
  const text = fs.readFileSync(`${out}/shared_db-src/${file}`, "utf8");
  if (!text.includes(was)) throw Error(`${file} has no ${was}`);
  fs.writeFileSync(`${out}/shared_db-src/${file}`, text.split(was).join(now));
};
edit("shop/orders.mote", `  state: string = "new"\n`, `  state: string = "new"\n  rush: bool = false\n`);
edit("pro/app.mote", `  by: string\n  spare: string = ""\n`, `  who: string was by\n  dropped spare\n`);
edit("pro/app.mote", `Tick.add({by: env("WHO")})`, `Tick.add({who: env("WHO")})`);
edit("pro/app.mote", `rows.map(t => t.by)`, `rows.map(t => t.who)`);
const ticksWere = (await call("pro", "sam", "ticks")).length;
const build = (app) => spawnSync(mote, ["build", `${out}/shared_db-src/${app}/app.mote`, "--out", `${out}/shared_db-${app}`]).stdout.toString().split("\n").filter((l) => l.startsWith("models") || l.includes("schema.lock")).join(" / ");
say("the shop's app, built again", build("pro"));
say("the customers' app, built again", build("customer"));
// The shop's app goes first; the customers' app is still the build from before, and still running.
await stop("pro");
start("pro", "pro");
say("the shop's new build starts beside the customers' old one", await up("pro"));
const columns = (table) => ask(`select name, dflt_value from pragma_table_info('${table}')`).map((c) => c.name + (c.dflt_value == null ? "" : ` default ${c.dflt_value}`));
say("Tick: the field renamed, the other dropped (its own lock's steps)", columns("Tick"));
say("the ticks from before are there under the new name", (await call("pro", "sam", "ticks")).length >= ticksWere && ticksWere > 0);
say("Order: the new field, added with its default (from the declaration)", columns("Order").filter((c) => c.startsWith("rush")));
const stool = await call("customer", "bo", "Order.add", [{ customer: boRow.id, item: "a stool" }]);
say("the old build, which does not know the field, adds an order: the new one reads the default", (await call("pro", "sam", "Order.find", [{ item: "a stool" }])).map((o) => o.rush));
say("the old build's own row has no such field", Object.keys(stool).includes("rush"));
await stop("customer");
start("customer", "customer");
say("the customers' new build starts: the field is there already", await up("customer"));
say("and it reads it", (await call("customer", "bo", "Order.find", [{ item: "a stool" }])).map((o) => o.rush));
say("each program at its own schema", ask("select app, version from mote_apps where app in ('Pro', 'Customer') order by app"));
say("what was logged", [backs.pro.log.trim(), backs.customer.log.trim()]);
console.log("-- a setting that is wrong");
for (const wrong of ["/srv/shop/data", "libsql://shop.example", "file:", `file:${shared}?each=1`]) {
  await stop("customer").catch(() => {});
  start("customer", "customer", { MOTE_SQL: wrong });
  await backs.customer.gone;
  say(`MOTE_SQL=${wrong}`, backs.customer.log.trim());
}
await stop("pro");
process.exit(0);
