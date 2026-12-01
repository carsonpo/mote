// The log and the facts in Postgres (tests/all.sh real_pg_log): three back ends of
// tests/pg_log/app.mote at one database, A and B started at the same moment on an empty one, C
// told it stands behind a transaction pooler; S the same program on SQLite.
//   node pg_log.mjs <A> <B> <C> <S>     (PG_PSQL: a psql command line at the database; C_PID: C's pid)
import { execFileSync } from "node:child_process";

const [A, B, C, S] = process.argv.slice(2);
const out = [];
const say = (line) => out.push(line);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const rpc = async (base, fn, args = []) => {
  const r = await fetch(new URL(`/rpc/${fn}`, base), { method: "POST", body: JSON.stringify(args) });
  const j = await r.json();
  if (!r.ok) throw new Error(`${fn} on ${base}: ${r.status} ${JSON.stringify(j).slice(0, 300)}`);
  return j.v;
};
const [psql, ...psqlArgs] = (process.env.PG_PSQL ?? "psql").split(" ");
const sql = (text) => execFileSync(psql, [...psqlArgs, "-A", "-t", "-c", text], { encoding: "utf8" }).trim();

say("-- three back ends of one program at one database");
say(`they are: ${(await Promise.all([A, B, C].map((u) => rpc(u, "whoAmI")))).join(", ")}; their facts are kept in ${await rpc(A, "dialect")}, S's in ${await rpc(S, "dialect")}`);
say(`the log's tables, made once though A and B started together: ${sql("SELECT string_agg(tablename, ', ' ORDER BY tablename) FROM pg_tables WHERE tablename LIKE 'mote_log%'")}; the function: ${sql("SELECT count(*) FROM pg_proc WHERE proname = 'mote_log_append'")}`);
say(`each fact a table, its alias and its rollups: ${sql("SELECT string_agg(tablename, ', ' ORDER BY tablename) FROM pg_tables WHERE tablename LIKE 'Got%' OR tablename LIKE 'Sale%'")}`);

// Retention's rows, early: it looks every minute, and is looked at last.
const oldLast = await rpc(A, "oldPut");
const oldBefore = await rpc(A, "oldStats");
say(`-- retention: 251 rows in segments of 100, the first 250 three days old (keep 1 days): last ${oldLast}, ${oldBefore.segments} segments`);

say("-- 24 writers on three back ends appending at once, while a reader on B follows the log");
const calls = [];
let appending = true;
const followed = [];
let gapsSeen = 0;
const follower = (async () => {
  let next = 0;
  for (;;) {
    const done = !appending;
    const rows = await rpc(B, "readFrom", [next, 1000]);
    for (const r of rows) {
      if (r.offset !== next) gapsSeen += 1;
      followed.push(r);
      next = r.offset + 1;
    }
    if (done && rows.length === 0) break;
    if (rows.length < 1000) await sleep(5);
  }
})();
const writers = [];
for (const [name, base] of [["a", A], ["b", B], ["c", C]]) {
  for (let w = 0; w < 8; w++) {
    writers.push(
      (async () => {
        for (let i = 0; i < 40; i++) {
          const n = [1, 1, 2, 5, 1, 30, 3, 1][(i + w) % 8];
          const src = `${name}${w}.${i}`;
          const last = await rpc(base, "put", [src, n]);
          calls.push({ src, n, last });
        }
      })(),
    );
  }
}
await Promise.all(writers);
appending = false;
await follower;
const total = calls.reduce((s, c) => s + c.n, 0);
const last = await rpc(A, "last");
say(`${calls.length} appends of ${total} rows answered; the log's last offset, asked of A: ${last}`);
const all = [];
for (let at = 0; ; ) {
  const rows = await rpc(C, "readFrom", [at, 1000]);
  if (!rows.length) break;
  all.push(...rows);
  at = rows[rows.length - 1].offset + 1;
}
say(`read back from C: ${all.length} rows; offsets 0 to ${all.length - 1} with none missing: ${all.every((r, i) => r.offset === i)}; ids all different: ${new Set(all.map((r) => r.id)).size === all.length}`);
let together = 0;
for (const c of calls) {
  const rows = all.slice(c.last - c.n + 1, c.last + 1);
  if (rows.length === c.n && rows.every((r, i) => r.src === c.src && r.n === i)) together += 1;
}
say(`appends whose rows are together and in order at the offsets each was answered: ${together} of ${calls.length}`);
say(`the reader on B, reading as rows came: ${followed.length} rows, an offset skipped and seen later: ${gapsSeen} times, the same rows in the same order as read after: ${followed.length === all.length && followed.every((r, i) => r.id === all[i].id)}`);
const segs = sql("SELECT count(*), sum(CASE WHEN rows = last - first + 1 AND first = (seg - 1) * 100 AND rows <= 100 THEN 1 ELSE 0 END) FROM mote_log_segments WHERE log = 'Events'").split("|");
say(`segments of 100 (MOTE_LOG_SEGMENT): ${segs[0]}, each its 100 offsets in order: ${segs[0] === segs[1]}; the head: ${sql("SELECT last || ' ' || seg || ' ' || segrows FROM mote_log_head WHERE log = 'Events'")}`);

say("-- the consumer, which one back end at a time holds");
for (let i = 0; i < 200; i++) {
  const s = await rpc(A, "stats");
  if (s.consumers.length && s.consumers[0].lag === 0) break;
  await sleep(100);
}
let t = await rpc(B, "tally");
say(`handed ${t.handed === total ? "every row" : t.handed + " rows"}, kept in the fact ${t.kept === total ? "every row" : t.kept + " rows"}, ${t.distinct === t.kept ? "each once" : "some twice"}`);
const stats = await rpc(C, "stats");
say(`stats: first ${stats.first}, last ${stats.last === total - 1}, rows ${stats.rows === total}, segments ${stats.segments}, consumers ${stats.consumers.map((c) => `${c.name} lag ${c.lag}`).join(", ")}`);
await rpc(B, "rewind", [0]);
for (let i = 0; i < 200; i++) {
  t = await rpc(B, "tally");
  if (t.handed >= 2 * total) break;
  await sleep(100);
}
say(`rewound to 0: handed again ${t.handed - total === total ? "every row" : t.handed - total + " rows"}; kept still ${t.kept === total ? "every row once" : t.kept}`);
const mid = all[Math.floor(all.length / 2)];
const since = await rpc(A, "since", [mid.at]);
say(`since(a row's time): ${since.length} rows, the first at or after it: ${since.length > 0 && since[0].at >= mid.at && (since[0].offset === 0 || all[since[0].offset - 1].at < mid.at)}`);

say("-- an append is kept once it is answered: C killed at once after one");
const kept = await rpc(C, "put", ["killed", 3]);
process.kill(Number(process.env.C_PID), "SIGKILL");
const after = await rpc(A, "readFrom", [kept - 2, 3]);
say(`A reads what C was told it kept: ${after.length === 3 && after.every((r) => r.src === "killed")}`);

say("-- facts: the same rows asked of SQLite (S) and of Postgres (A), in ANALYTICS_ZONE (nine hours ahead of UTC)");
say(`seeded: S ${await rpc(S, "seed")}, A ${await rpc(A, "seed")}; again: S ${await rpc(S, "seed")}, A ${await rpc(A, "seed")}`);
const span = { from: Date.UTC(2026, 10, 1), to: Date.UTC(2026, 10, 30, 23) };
const questions = [
  ["trend", { every: "day" }],
  ["trend", { every: "week", by: "plan" }],
  ["trend", { every: "month", by: "props.src" }],
  ["trend", { every: "hour", name: "checkout" }],
  ["trend", { every: "all", measure: "uniq" }],
  ["trend", { every: "week", measure: "sum", of: "total", by: "paid" }],
  ["trend", { every: "week", measure: "avg", of: "total" }],
  ["trend", { every: "all", measure: "p50", of: "props.ms", by: "name" }],
  ["trend", { every: "all", measure: "p90", of: "total" }],
  ["trend", { every: "all", measure: "max", of: "props.n" }],
  ["trend", { every: "all", by: "props.deep.k" }],
  ["trend", { every: "all", where: { paid: true } }],
  ["trend", { every: "all", where: { props: { src: ["mail", "ad"] }, any: [{ plan: "pro" }, { plan: "team" }] } }],
  ["trend", { every: "all", where: { who: { startsWith: "p1" }, at: { after: span.from + 5 * 86400000 } } }],
  ["trend", { every: "all", name: ["/", "/cart"], by: "name" }],
  ["funnel", { steps: ["/", "/cart", "checkout"], within: 24 }],
  ["funnel", { steps: ["/", "checkout"], within: 48, by: "plan" }],
  ["retention", { every: "day", periods: 8 }],
  ["retention", { every: "week", periods: 4, start: "/", again: "checkout" }],
  ["paths", { steps: 3 }],
  ["paths", { start: "/cart" }],
  ["stickiness", { every: "day" }],
  ["lifecycle", { every: "week" }],
  ["frequency", { count: "days" }],
  ["frequency", { count: "sessions" }],
  ["frequency", { count: "events" }],
  ["frequency", { count: "recency" }],
  ["people", { limit: 5, order: "last" }],
  ["rows", { limit: 3, order: "at" }],
  ["rows", { limit: 3, where: { name: "checkout" } }],
  ["daily", { where: { name: "checkout" } }],
  ["plans", {}],
];
// (jsonb keeps an object's keys in its own order, and a yes-or-no as true or false where SQLite has 1 or 0.)
const plain = (v) => JSON.stringify(v, (k, x) => (x && typeof x === "object" && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : 1))) : x === true ? 1 : x === false ? 0 : x));
const ask = async () => {
  let same = 0;
  for (const [kind, q] of questions) {
    const x = await rpc(S, "ask", [kind, { ...span, ...q }]);
    const y = await rpc(A, "ask", [kind, { ...span, ...q }]);
    if (plain(x) === plain(y) && x.length > 0) same += 1;
    else say(`not the same: ${kind} ${JSON.stringify(q)}\n  SQLite:   ${JSON.stringify(x).slice(0, 400)}\n  Postgres: ${JSON.stringify(y).slice(0, 400)}`);
  }
  return same;
};
say(`answered alike: ${await ask()} of ${questions.length}`);
say(`a visitor joined to a person, then the person forgotten: S ${await rpc(S, "alias", ["p2", "p1"]) ?? ""}${await rpc(S, "forget", ["p1"])}, A ${await rpc(A, "alias", ["p2", "p1"]) ?? ""}${await rpc(A, "forget", ["p1"])} rows`);
say(`answered alike after: ${await ask()} of ${questions.length}`);
say(`a text with U+0000 is kept with U+FFFF: ${sql(`SELECT props->>'note' = 'a' || chr(65535) || 'b' FROM "Sale" WHERE id = 'zero1'`) === "t" ? "yes" : "no"}; nobody's row (who "") kept: ${sql(`SELECT count(*) FROM "Sale" WHERE id = 'anon1'`)}`);

say("-- retention, which looks every minute");
let old = oldBefore;
for (let i = 0; i < 90 && old.segments > 1; i++) {
  await sleep(1000);
  old = await rpc(B, "oldStats");
}
say(`the old segments went: ${old.segments} left (the one written last), first ${old.first}, rows ${old.rows}`);
console.log(out.join("\n"));
