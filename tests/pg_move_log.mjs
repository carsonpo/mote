// A log and facts moved from SQLite to Postgres (tests/all.sh real_pg_move): tests/pg_log/app.mote
// on SQLite given rows (`seed`: appends over several segments, a consumer that has read part of
// the log, facts with rollups, an alias, a text with U+0000), what it answers written down; then,
// after `mote migrate --to postgres`, the same build on Postgres asked the same (`check`), and an
// append there, which must take the offset after the last.
//
//   node pg_move_log.mjs seed|check <port> <the file what was answered is kept in>
import fs from "node:fs";

const [step, port, kept] = process.argv.slice(2);
const base = `http://localhost:${port}`;
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const rpc = async (fn, args = []) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
  const j = await r.json();
  if (!r.ok) throw new Error(`${fn}: ${r.status} ${JSON.stringify(j).slice(0, 300)}`);
  return j.v;
};
const span = { from: Date.UTC(2026, 10, 1), to: Date.UTC(2026, 10, 30, 23) };
const questions = [
  ["trend", { every: "day" }],
  ["trend", { every: "week", measure: "avg", of: "total" }],
  ["trend", { every: "all", by: "props.deep.k" }],
  ["trend", { every: "all", where: { paid: true } }],
  ["funnel", { steps: ["/", "/cart", "checkout"], within: 24 }],
  ["retention", { every: "day", periods: 8 }],
  ["paths", { steps: 3 }],
  ["people", { limit: 5, order: "last" }],
  ["rows", { limit: 3, where: { name: "checkout" } }],
  ["daily", { where: { name: "checkout" } }],
  ["plans", {}],
];
// (jsonb keeps an object's keys in its own order, and a yes-or-no as true or false where SQLite has 1 or 0.)
const plain = (v) => JSON.stringify(v, (k, x) => (x && typeof x === "object" && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : 1))) : x === true ? 1 : x === false ? 0 : x));
const answers = async () => {
  const out = { last: await rpc("last"), stats: await rpc("stats"), rows: await rpc("readFrom", [0, 1000]), old: await rpc("oldStats"), tally: await rpc("tally") };
  for (const [kind, q] of questions) out[`${kind} ${JSON.stringify(q)}`] = plain(await rpc("ask", [kind, { ...span, ...q }]));
  return out;
};

if (step == "seed") {
  for (const src of ["a", "b", "c"]) await rpc("put", [src, 120]);
  say("appended", await rpc("last"));
  say("facts", await rpc("seed"));
  await rpc("alias", ["p2", "p1"]);
  say("an old log, given rows of three days ago", await rpc("oldPut"));
  // (The consumer reads in its own time: once it has read all, nothing changes until the move.)
  let t = {};
  for (let i = 0; i < 200 && t.handed !== 360; i++) {
    await sleep(100);
    t = await rpc("tally");
  }
  say("the consumer has read the log", t);
  fs.writeFileSync(kept, JSON.stringify(await answers()));
} else {
  const was = JSON.parse(fs.readFileSync(kept, "utf8"));
  const now = await answers();
  let same = 0;
  for (const name of Object.keys(was)) {
    const a = JSON.stringify(was[name]), b = JSON.stringify(now[name]);
    if (a == b) same += 1;
    else say(`not as on SQLite: ${name}`, `${b.slice(0, 300)} (was ${a.slice(0, 300)})`);
  }
  say("answered as on SQLite", `${same} of ${Object.keys(was).length}`);
  say("an append on Postgres takes the offset after the last", (await rpc("put", ["d", 1])) == was.last + 1);
  say("the dialect", await rpc("dialect"));
}
