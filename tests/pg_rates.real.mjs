// tests/pg_rates/app.mote, its models in Postgres on one connection that keeps its statements by
// name (bun tests/pg_rates.real.mjs <port>; tests/all.sh real_pg_rates).
const [port] = process.argv.slice(2);
const call = async (name, args = []) => {
  const r = await fetch(`http://localhost:${port}/rpc/${name}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(args) });
  const j = await r.json().catch(() => null);
  return { status: r.status, value: j?.v, error: j?.e, kind: j?.k, wait: j?.d?.retryAfter };
};
// Calls one n times: the statuses, and what the last said where it was refused.
const times = async (name, n) => {
  const all = [];
  let last;
  for (let i = 0; i < n; i++) {
    last = await call(name);
    all.push(last.status);
  }
  const counts = {};
  for (const s of all) counts[s] = (counts[s] ?? 0) + 1;
  return `${Object.entries(counts).map(([s, c]) => `${c} × ${s}`).join(", ")}; the last: ${last.status}${last.kind ? ` kind=${last.kind}` : ""}${last.status == 429 ? `, retryAfter a number of seconds: ${Number.isInteger(last.wait) && last.wait > 0}` : ""}${last.status >= 500 ? ` ${last.error}` : ""}`;
};
const say = (what, got) => console.log(`${what}: ${got}`);

console.log("-- limits, the first a whole number of tokens a second");
say("limit 60 per minute (1 a second), twice", await times("whole", 2));
say("limit 30 per minute (0.5 a second), 31 times", await times("login", 31));
say("limit 7 per hour, 8 times", await times("hourly", 8));
say("limit 5 per day, 6 times", await times("daily", 6));
say("limit 60 per minute again", await times("whole", 1));

console.log("-- a number field: a whole number, then fractions, by one add and one set");
for (const [label, value] of [["a", 1], ["b", 1.5], ["c", 2.25], ["d", -3], ["e", 0.1]]) {
  const r = await call("put", [label, value]);
  say(`add ${label} = ${value}`, r.status == 200 ? r.value : `${r.status} ${r.error}`);
}
for (const [label, value] of [["a", 4], ["a", 4.5], ["b", 7], ["b", 1e-7]]) {
  const r = await call("change", [label, value]);
  say(`set ${label} to ${value}`, r.status == 200 ? r.value : `${r.status} ${r.error}`);
}
const t = await call("total");
say("the total", t.status == 200 ? Math.round(t.value * 1e9) / 1e9 : `${t.status} ${t.error}`);
