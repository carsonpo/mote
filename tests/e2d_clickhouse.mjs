// A stand-in for ClickHouse's HTTP interface (E2d), and the run against it. No ClickHouse is
// installed or reached: this answers as ClickHouse's HTTP interface does (SQL posted, `query` in
// the address for an INSERT with its rows as JSONEachRow in the body, `param_*` for the values
// apart, `FORMAT JSON` answers with `data`), keeps what it was sent, and answers a SELECT with a
// few rows of the shape asked for. Then it says what the shop sent it, and what the shop made of
// the answers. It proves the SQL is what the builder writes, not that ClickHouse takes it.
//
//   node tests/e2d_clickhouse.mjs <port to answer on> <the shop's address>
import { createServer } from "node:http";
import { gzipSync } from "node:zlib";

const [port, shop] = [+process.argv[2], process.argv[3]];
const seen = [];
const tables = new Map();
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

// One statement as a line to read: its first words, and what marks it as what it is.
const short = (sql) => sql.replace(/\s+/g, " ").trim();

const server = createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  let body = "";
  for await (const chunk of req) body += chunk;
  const query = url.searchParams.get("query");
  const sql = short(query ?? body);
  const params = [...url.searchParams.keys()].filter((k) => k.startsWith("param_"));
  const one = {
    sql,
    database: url.searchParams.get("database"),
    user: req.headers["x-clickhouse-user"],
    key: req.headers["x-clickhouse-key"] ? "given" : "none",
    params: params.length,
    token: url.searchParams.has("insert_deduplication_token") ? "a token" : "",
  };
  if (query && /^INSERT INTO/i.test(sql)) {
    const rows = body.split("\n").filter(Boolean).map((l) => JSON.parse(l));
    one.rows = rows.length;
    const table = sql.match(/INSERT INTO `?([A-Za-z0-9_]+)`?/)[1];
    tables.set(table, (tables.get(table) ?? []).concat(rows));
    one.sample = rows[0];
  }
  seen.push(one);
  res.setHeader("content-type", "application/json");
  if (!/^(SELECT|WITH)\b/i.test(sql)) return res.end("");
  // (A few rows of the shape each question asks for.)
  const now = new Date();
  const day = now.toISOString().slice(0, 10);
  const monday = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() - ((now.getUTCDay() + 6) % 7))).toISOString().slice(0, 10);
  let data = [];
  if (sql.includes("windowFunnel")) data = [{ by: "", level: 2, people: 3 }, { by: "", level: 1, people: 2 }];
  else if (/'' AS bucket/.test(sql)) data = [{ bucket: "", by: "pro", value: 49.5 }];
  else if (/AS bucket/.test(sql)) data = [{ bucket: day, by: "", value: 7 }];
  else if (/SELECT periods, count/.test(sql)) data = [{ periods: 1, people: 4 }, { periods: 2, people: 1 }];
  else if (/AS period,/.test(sql)) data = [{ cohort: monday, period: -1, people: 4 }, { cohort: monday, period: 0, people: 4 }];
  else if (/AS visit/.test(sql)) data = [{ person: "u1", visit: "s1", name: "/", at: 1 }, { person: "u1", visit: "s1", name: "/cart", at: 2 }];
  else if (/AS first FROM/.test(sql)) data = [{ person: "u1", b: day, first: day }];
  else if (/AS n FROM/.test(sql)) data = [{ person: "u1", n: 2 }];
  else if (/AS first/.test(sql) && /AS last/.test(sql)) data = [{ person: "u1", first: 1, last: 2, events: 3 }];
  res.end(JSON.stringify({ meta: [], data, rows: data.length }));
});
await new Promise((ok) => server.listen(port, ok));

const out = [];
const rpc = async (fn, args = []) => {
  const r = await fetch(new URL(`/rpc/${fn}`, shop), { method: "POST", body: JSON.stringify(args) });
  const j = await r.json();
  return j.v ?? j;
};
const capture = (path, body, headers = {}) =>
  fetch(new URL(path, shop), { method: "POST", body, headers: { "content-type": "application/json", ...headers } });

for (let i = 0; i < 40; i++) {
  try {
    await fetch(shop);
    break;
  } catch {
    await sleep(100);
  }
}
out.push("-- the shop, told MOTE_ANALYTICS=clickhouse://mote:…@localhost:" + port + "/shop");
out.push("dialect: " + (await rpc("dialect")));
// (Mote's shape, and PostHog's gzipped, as posthog-js sends it.)
let r = await capture("/capture", JSON.stringify({ key: "pk_test_site1", events: [{ name: "signup", who: "v1", session: "s1", props: { plan: "pro" } }, { name: "/cart", who: "v1", session: "s1" }] }));
out.push(`the door: ${r.status} ${await r.text()}`);
const ph = gzipSync(JSON.stringify({ api_key: "pk_test_site1", batch: [{ event: "$identify", distinct_id: "u1", properties: { $anon_distinct_id: "v1", $set: { plan: "pro" } }, uuid: "018f0000-0000-7000-8000-000000000001" }] }));
r = await fetch(new URL("/batch/?compression=gzip-js", shop), { method: "POST", body: ph, headers: { "content-type": "text/plain" } });
out.push(`PostHog's, gzipped: ${r.status} ${await r.text()}`);
await sleep(1500);
const stats = await rpc("logStats");
out.push("the log: " + stats.rows + " rows; consumers " + stats.consumers.map((c) => `${c.name} at ${c.offset}, lag ${c.lag}`).join("; "));
for (const [kind, q] of [
  ["trend", { last: "7 days", every: "day", measure: "uniq" }],
  ["trend", { last: "7 days", every: "all", measure: "p95", of: "props.total", by: "props.plan" }],
  ["funnel", { steps: ["signup", "/cart"], within: 24, last: "7 days" }],
  ["retention", { every: "week", periods: 4, last: "4 weeks", start: "signup" }],
  ["paths", { last: "7 days" }],
  ["stickiness", { last: "7 days" }],
  ["lifecycle", { last: "7 days", every: "day" }],
  ["frequency", { last: "7 days", count: "sessions" }],
]) {
  const a = await rpc("ask", [kind, q, "site"]);
  const shown = Array.isArray(a) ? a.filter((x) => x.value !== 0 && x.people !== 0 && x.fresh !== 0).slice(0, 3) : a;
  out.push(`${kind}: ${JSON.stringify(shown).replace(/\d{4}-\d\d-\d\d/g, "DAY")}`);
}
out.push("-- what the stand-in was sent, in order (statements of the same shape once)");
const said = new Set();
for (const s of seen) {
  let line = s.sql.replace(/\d{4}-\d\d-\d\d/g, "DAY");
  if (s.rows != null) line = `${line} (${s.rows} rows${s.token ? ", " + s.token : ""})`;
  if (/^SELECT|^WITH/.test(line)) {
    const marks = ["windowFunnel", "quantile(0.95)", "uniqIf(", "argMax(who, v)", "toMonday", "toStartOfDay", "fromUnixTimestamp64Milli", "JSONExtractRaw", "dateDiff"];
    line = line.slice(0, 70) + " … [" + marks.filter((m) => s.sql.includes(m)).join(", ") + `] ${s.params} values apart`;
  }
  if (/^ALTER TABLE `(\w+)` ADD COLUMN IF NOT EXISTS/.test(line)) line = line.replace(/ADD COLUMN IF NOT EXISTS .*/, "ADD COLUMN IF NOT EXISTS …, each of its fields (a field added since is a column more)");
  if (said.has(line)) continue;
  said.add(line);
  out.push(line);
}
const users = new Set(seen.map((s) => `${s.user} ${s.key} ${s.database}`));
out.push("as: " + [...users].join("; "));
const events = tables.get("UsageEvents") ?? [];
out.push(`UsageEvents in the stand-in: ${events.length} rows; who: ${[...new Set(events.map((e) => e.who))].sort().join(", ")}; at as ${JSON.stringify(events[0]?.at).replace(/\d/g, "9")}; props as ${typeof events[0]?.props}`);
out.push("aliases: " + JSON.stringify((tables.get("UsageEvents__alias") ?? []).map((a) => `${a.anon} → ${a.who}`)));
console.log(out.join("\n"));
server.close();
process.exit(0);
