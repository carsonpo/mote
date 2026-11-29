// Times the log, the consumer and the door of bench/analytics/app.mote, which run.sh started.
//   bun run.mjs http://localhost:6730/
const url = process.argv[2];
const rpc = async (fn, args = []) => (await (await fetch(new URL(`/rpc/${fn}`, url), { method: "POST", body: JSON.stringify(args) })).json()).v;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const out = [];
for (const [batch, total] of [[1, 2000], [10, 20000], [100, 100000], [1000, 300000], [10000, 500000]]) {
  out.push(`appendAll to a log nobody reads, ${batch} a call (${total} rows): ${(await rpc("appendRate", [batch, total, true])).toLocaleString()} rows/s`);
}
for (const [batch, total] of [[100, 100000], [1000, 300000]]) {
  out.push(`appendAll with the consumer keeping the store meanwhile, ${batch} a call (${total} rows): ${(await rpc("appendRate", [batch, total, false])).toLocaleString()} rows/s`);
}
for (const rollup of [false, true]) {
  out.push(`addAll into the store (SQLite), ${rollup ? "with a rollup by name and day, its count and uniq(who)" : "no rollup"}, 1000 a call (200000 rows): ${(await rpc("addRate", [1000, 200000, rollup])).toLocaleString()} rows/s`);
}
let b = await rpc("behind");
while (b.lag > 0) {
  await sleep(250);
  b = await rpc("behind");
}
for (const k of ["trend", "uniq", "funnel", "retention"]) out.push(`a question of ${b.kept.toLocaleString()} rows, ${k}: ${await rpc("askTime", [k])} ms`);
// The door: clients each posting batches of 100 events, at once, for five seconds.
for (const clients of [1, 8, 32]) {
  const body = JSON.stringify({ key: "pk_bench_key1", events: Array.from({ length: 100 }, (v, i) => ({ name: "screen", who: `v${i}`, props: { path: "/" } })) });
  let sent = 0;
  let failed = 0;
  const until = Date.now() + 5000;
  const t0 = Date.now();
  await Promise.all(
    Array.from({ length: clients }, async () => {
      while (Date.now() < until) {
        const r = await fetch(new URL("/capture", url), { method: "POST", body, headers: { "content-type": "application/json" } });
        const j = await r.json();
        if (r.ok) sent += j.ok;
        else failed += 1;
      }
    }),
  );
  out.push(`the capture door, ${clients} client${clients > 1 ? "s" : ""} posting 100 events a request: ${Math.round(sent / ((Date.now() - t0) / 1000)).toLocaleString()} events/s${failed ? `, ${failed} requests refused` : ""}`);
}
console.log(out.join("\n"));
process.exit(0);
