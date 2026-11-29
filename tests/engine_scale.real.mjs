// The back end of tests/engine_scale/app.mote, asked directly by several callers at once.
//
//   node engine_scale.real.mjs <the data folder> <where to write how long things took>
//
// What is printed is what should hold on any machine; how long each thing took
// goes to the second file, for whoever wants to look.
import http from "node:http";
import fs from "node:fs";

const [data, timesFile] = process.argv.slice(2);
const base = "http://localhost:5840";
const web = "http://127.0.0.1:5841";
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const times = [];
const raw = async (fn, args = []) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
  const text = await r.text();
  let answer = {};
  try {
    answer = JSON.parse(text);
  } catch {}
  return { status: r.status, v: answer.v, e: answer.e ?? text };
};
const call = async (fn, args = []) => {
  const r = await raw(fn, args);
  return r.status == 200 ? r.v : `refused (${r.status}): ${r.e}`;
};
// (A call, with how long it took.)
const timed = async (label, fn, args = []) => {
  const from = performance.now();
  const v = await call(fn, args);
  const ms = performance.now() - from;
  times.push(`${label}: ${ms.toFixed(1)} ms`);
  return { v, ms };
};

// ---- A server of the test's own: /wait/<ms> answers after that long.
let waiting = 0;
const slowServer = http
  .createServer((req, res) => {
    const ms = Number(req.url.split("/wait/")[1] ?? 0);
    waiting += 1;
    setTimeout(() => {
      waiting -= 1;
      res.writeHead(200, { "content-type": "text/plain" });
      res.end("ok");
    }, ms);
  })
  .listen(5841, "127.0.0.1");
await sleep(200);
// (Until the back end's block is at its wait.)
const atTheWait = async () => {
  for (let i = 0; i < 200 && !waiting; i++) await sleep(5);
};

console.log("-- a read does not wait for another call's atomic block");
const first = await call("Entry.add", [{ name: "first" }]);
say("before the block", await call("names"));
const began = performance.now();
let blockDone = 0;
const block = call("slow", ["held", `${web}/wait/1500`, false]).then((v) => ((blockDone = performance.now() - began), v));
await atTheWait();
const during = [];
during.push(["find, from the page", await timed("find during the block", "Entry.find", [{}, { order: "name" }]), (v) => JSON.stringify(v.map((e) => e.name)) == '["first"]']);
during.push(["count, from the page", await timed("count during the block", "Entry.count", [{}]), (v) => v === 1]);
during.push(["get, from the page", await timed("get during the block", "Entry.get", [first.id]), (v) => v?.name == "first"]);
during.push(["search, from the page", await timed("search during the block", "Entry.search", ["first"]), (v) => JSON.stringify(v.map((e) => e.name)) == '["first"]']);
during.push(["searchCount of the block's row, from the page", await timed("searchCount during the block", "Entry.searchCount", ["held"]), (v) => v === 0]);
during.push(["has, from the page", await timed("has during the block", "Entry.has", [{ name: "held" }]), (v) => v === false]);
during.push(["one, from the page", await timed("one during the block", "Entry.one", [{ name: "held" }]), (v) => v === null]);
during.push(["a server fn's find", await timed("a server fn's read during the block", "names"), (v) => JSON.stringify(v) == '["first"]']);
for (const [what, got, right] of during) say(`${what}: the state before the block, at once`, right(got.v) && got.ms < 300 ? true : `no: ${JSON.stringify(got.v)}`);
say("the block still holds its turn", blockDone == 0 && waiting == 1);
// A write, meanwhile: it waits for the block, and lands after it.
let writeDone = 0;
const write = call("Entry.add", [{ name: "waiter" }]).then((v) => ((writeDone = performance.now() - began), v));
await sleep(300);
say("a write made meanwhile is still waiting", writeDone == 0);
say("and reads go on answering beside it", (await timed("count while a write waits", "Entry.count", [{}])).v);
say("inside the block, its own row was counted", await block);
await write;
times.push(`the block: ${blockDone.toFixed(1)} ms; the write that waited for it: ${writeDone.toFixed(1)} ms`);
say("the write came back after the block", writeDone >= blockDone && blockDone >= 1400);
say("as they were added", (await call("Entry.find", [{}])).map((e) => e.name));
say("a server fn reads its own write at once", await call("echo", ["mine"]));

console.log("-- a block that fails leaves nothing");
const failing = call("slow", ["ghost", `${web}/wait/400`, true]);
await atTheWait();
say("during it, from the page", (await call("Entry.find", [{ name: "ghost" }])).length);
say("the block", await failing);
say("after it", await call("names"));

console.log("-- the same file through sql, and as bytes");
say("sql.run on sql.open(\"app\") counts the same rows", (await call("bySql")) === (await call("Entry.count", [{}])));
say("sql.bytes of it, loaded again, too", (await call("copied")) === (await call("Entry.count", [{}])));
const beside = fs.readdirSync(data).filter((name) => name.startsWith("app.sqlite")).sort();
say("in the data folder", beside);
const head = fs.readFileSync(`${data}/app.sqlite`).subarray(18, 20);
say("the file says it is kept with a log", head[0] == 2 && head[1] == 2);

console.log("-- many readers while many writers work");
say("the accounts", await call("seed"));
const bad = [];
const tally = { reads: 0, writes: 0 };
let writing = true;
const writers = [];
let moved = 0;
for (let i = 0; i < 30; i++) {
  const k = (i % 5) + 1;
  moved += k;
  writers.push(
    raw("move", [k, `${web}/wait/${i % 3}`]).then((r) => {
      tally.writes += 1;
      if (r.status != 200 || r.v !== k) bad.push(`move: ${r.status} ${r.e}`);
    }),
  );
}
for (let i = 0; i < 20; i++) {
  writers.push(
    (async () => {
      const made = await raw("family", [`owner ${i}`, `${web}/wait/${i % 4}`]);
      tally.writes += 1;
      if (made.status != 200) return bad.push(`family: ${made.status} ${made.e}`);
      // (Half of them go again, pets and all.)
      if (i % 2) {
        const went = await raw("gone", [made.v]);
        tally.writes += 1;
        if (went.status != 200 || went.v !== 1) bad.push(`gone: ${went.status} ${went.e}`);
      }
      const add = await raw("Entry.add", [{ name: `stress ${i}` }]);
      tally.writes += 1;
      if (add.status != 200) bad.push(`add: ${add.status} ${add.e}`);
    })(),
  );
}
const reader = async (n) => {
  const slowest = { ms: 0 };
  while (writing) {
    const from = performance.now();
    const which = (tally.reads + n) % 5;
    let r;
    if (which == 0) {
      r = await raw("Account.find", [{}]);
      if (r.status == 200 && r.v.reduce((sum, a) => sum + a.amount, 0) != 100) bad.push(`the accounts held ${JSON.stringify(r.v)}`);
    } else if (which == 1) {
      r = await raw("total");
      if (r.status == 200 && r.v !== 100) bad.push(`total gave ${r.v}`);
    } else if (which == 2) {
      r = await raw("Pet.find", [{}, { with: ["owner"], order: "name" }]);
      if (r.status == 200 && r.v.some((p) => !p.owner || !p.name.startsWith(p.owner.name))) bad.push("a pet without its owner");
      if (r.status == 200 && r.v.length % 2) bad.push(`half a family: ${r.v.length} pets`);
    } else if (which == 3) {
      r = await raw("strays");
      if (r.status == 200 && r.v !== 0) bad.push(`${r.v} strays`);
    } else {
      r = await raw("Pet.count", [{}]);
      if (r.status == 200 && r.v % 2) bad.push(`half a family: ${r.v} pets`);
    }
    if (r.status != 200) bad.push(`a read: ${r.status} ${r.e}`);
    tally.reads += 1;
    slowest.ms = Math.max(slowest.ms, performance.now() - from);
  }
  return slowest.ms;
};
const stressFrom = performance.now();
const readers = Array.from({ length: 24 }, (_, n) => reader(n));
await Promise.all(writers);
writing = false;
const slowest = Math.max(...(await Promise.all(readers)));
times.push(`the stress: ${tally.writes} writes and ${tally.reads} reads in ${(performance.now() - stressFrom).toFixed(0)} ms; the slowest read ${slowest.toFixed(1)} ms`);
say("writes made", tally.writes);
say("reads made beside them: more than 200", tally.reads > 200 ? true : tally.reads);
say("anything failed, was locked, or was seen half written", bad.length ? [...new Set(bad)].slice(0, 5) : "nothing");
const accounts = await call("Account.find", [{}, { order: "id" }]);
say("the accounts afterwards", accounts.map((a) => `${a.id} ${a.amount}`).join(", ") == `a ${100 - moved}, b ${moved}` ? "a and b as the moves leave them, 100 between them" : accounts);
say("families left, pets left", [await call("Owner.count", [{}]), await call("Pet.count", [{}])]);

console.log("-- T.take: a queue the page never sees");
const dues = Array.from({ length: 50 }, (_, i) => ((i * 37) % 50) + 1);
say("fifty jobs, waiting", await call("enqueue", [dues]));
say("the page asks for them", await call("Job.find", [{}]));
say("the page tries to take one", await call("Job.take", [{ state: "waiting" }, { state: "running" }]));
say("taken in a block that fails", await call("fumble"));
say("still waiting", (await call("jobs")).filter((j) => j.endsWith(" waiting 0")).length);
const drained = await Promise.all(Array.from({ length: 8 }, (_, i) => call("drain", [`drainer ${i}`, `${web}/wait/${i % 3}`])));
const all = drained.flat();
say("eight drainers at once took", all.length);
say("every job exactly once", new Set(all).size == 50 && all.length == 50);
say("each of the eight took some", drained.every((took) => took.length > 0));
say("each drainer was given the one due first, every time", drained.every((took) => took.every((due, i) => i == 0 || took[i - 1] < due)));
times.push(`the drainers took ${drained.map((took) => took.length).join(", ")}`);
say("each done, once", (await call("jobs")).every((j) => j.endsWith(" done 1")));
say("nothing left to take", await call("drain", ["late", `${web}/wait/0`]));
say("three tickets", await call("tickets", [["a", "b", "c"]]));
say("the page takes one, last title first", await call("Ticket.take", [{ state: "open" }, { state: "held", holder: "x" }, { order: "title desc" }]).then((t) => `${t.title} ${t.state} ${t.holder}${"secret" in t ? " (with its secret)" : ""}`));
const three = await Promise.all(["p", "q", "r"].map((holder) => call("Ticket.take", [{ state: "open" }, { state: "held", holder }])));
say("three pages at once, for the two that are left", three.map((t) => (t ? t.title : "none")).sort());
say("three tickets again", await call("tickets", [["a", "b", "c"]]));
say("a change the rule's `then` refuses", await call("Ticket.take", [{ state: "open" }, { state: "shut" }]));
say("a field no rule names", await call("Ticket.take", [{ state: "open" }, { title: "mine" }]));
say("an option it has not", await call("Ticket.take", [{ state: "open" }, { state: "held" }, { limit: 2 }]));
say("ordered by what is hidden", await call("Ticket.take", [{ state: "open" }, { state: "held" }, { order: "secret" }]));
say("none match", await call("Ticket.take", [{ state: "lost" }, { state: "held" }]));
say("all three still open", await call("Ticket.count", [{ state: "open" }]));

console.log("-- a hook is told who writes: caller.page");
const x = await call("Step.add", [{ name: "x" }]);
say("the page adds: the hook saw", `${x.saw}, and left kind=${x.kind}`);
say("a server fn adds: the hook saw", await call("step", ["y", 0, null]));
say("a server fn adds as the page would (.as(me))", await call("stepAsPage", ["z"]));
say("after each was kept", await call("trail"));
say("two in one block, one of each", await call("both", ["p", "q"]));
say("after the block", await call("trail"));

console.log("-- the order of a write: defaults, the before hook, checks, the rule, references and unique, kept, the after hook");
say("the hook fails, the check would, the rule would: the hook's words", await call("Step.add", [{ name: "boom", n: 20 }]));
say("the check fails, the rule would: the check's words", await call("Step.add", [{ name: "plain one", n: 20 }]));
say("the hook makes n too large: the check sees the row as the hook left it", await call("Step.add", [{ name: "big" }]));
say("the hook leaves kind plain: the rule sees the row as the hook left it", await call("Step.add", [{ name: "plain two" }]));
say("(the back end's own code is not asked the rule)", (await call("step", ["plain three", 0, null])).length > 0);
say("the rule fails, the name is taken: the rule's words", await call("Step.add", [{ name: "plain three" }]));
say("no such owner, and the name is taken: the reference's words", await call("step", ["x", 0, "nobody"]));
say("the name is taken", await call("step", ["x", 0, null]));
say("an after hook ran for the one that was kept, and no other", await call("trail"));
say("a change: the hook makes kind seven, and the rule's `then` passes", await call("Step.set", [x.id, { n: 7 }]).then((s) => `${s.n} ${s.kind}`));
say("a change: the hook makes kind eight, and the rule's `then` refuses", await call("Step.set", [x.id, { n: 8 }]));
say("a change the check refuses", await call("Step.set", [x.id, { n: 12 }]));
say("after the one that was kept", await call("trail"));

console.log("-- rows a cascade takes are told as the removal that took them");
say("parts of x", await call("parts", [x.id, ["bolt", "nut"]]));
say("the page removes x", await call("Step.del", [x.id]));
say("the hooks were told", await call("trail"));
const y = (await call("Step.find", [{ name: "y" }]))[0];
say("parts of y", await call("parts", [y.id, ["pin"]]));
say("a server fn removes y", await call("unstep", [y.id]));
say("the hooks were told", await call("trail"));

fs.writeFileSync(timesFile, times.join("\n") + "\n");
slowServer.close();
