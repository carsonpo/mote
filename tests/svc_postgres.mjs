// The Postgres extension against tests/pg_standin.mjs (tests/all.sh real_svc_postgres): the
// ways in (SCRAM, MD5, cleartext, TLS each way), what goes on the wire, and the stand-in made
// to misbehave. The checks that mean the same against a real server are real_pg_live's.
//
//   node tests/svc_postgres.mjs <program's port> <stand-in's port> <its port without TLS> <its log>
import fs from "node:fs";

const [port, pg, plain, logFile] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const at = async (url, sql, params = []) => (await fetch(`http://localhost:${port}/t/at`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ url, sql, params }) })).json();
const brief = (r) => (r.failed ? r.failed : `${r.command}: ${r.rows.join(" / ")}`);
let seen = 0;
const lately = () => {
  const all = fs.readFileSync(logFile, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
  const out = all.slice(seen);
  seen = all.length;
  return out;
};
const url = (who, query = "sslmode=require", p = pg) => `postgres://${who}@127.0.0.1:${p}/shop?${query}`;
const said = "select $1::text as said";

say("-- the ways in");
lately();
say(`  SCRAM-SHA-256: ${brief(await at(url("mote_scram:pencil", "sslmode=require&pool=1"), said, ["in"]))}`);
for (const l of lately()) {
  if (l.scram) say(`    the client's first: ${l.scram}, gs2 header ${JSON.stringify(l.gs2)}, ${l.bare}`);
  if (l.scramFinal) say(`    its last: ${l.scramFinal}, and its proof holds: ${l.proofHolds}`);
  if (l.startup) say(`    startup: ${Object.entries(l.startup).map(([k, v]) => `${k}=${v}`).join(" ")}; over TLS: ${l.tls}`);
}
say(`  MD5: ${brief(await at(url("mote_md5:secret"), said, ["in"]))}`);
say(`  cleartext: ${brief(await at(url("mote_plain:plain"), said, ["in"]))}`);
lately();
say(`  a wrong password: ${brief(await at(url("mote_scram:wrong"), said, ["in"]))}`);
say(`  a server that does not know the password (its signature is not the password's): ${brief(await at(url("mote_forged:pencil"), said, ["in"]))}`);
say(`  a role there is not: ${brief(await at(url("nobody:x"), said, ["in"]))}`);
say(`  a password with characters a URL escapes: ${brief(await at("postgres://mote_plain:pl%61in@127.0.0.1:" + pg + "/shop?sslmode=require", said, ["in"]))}`);

say("-- TLS");
lately();
await at(url("mote_md5:secret", "sslmode=disable"), said, ["plain"]);
say(`  sslmode=disable: asked for TLS ${lately().some((l) => l.ssl)}`);
say(`  verify-full, the certificate's own name, its authority given (PG_CA): ${brief(await at(url("mote_md5:secret", "sslmode=verify-full&host=secure.test&hostaddr=127.0.0.1"), said, ["checked"]))}`);
say(`  verify-full at a name the certificate is not for: ${brief(await at(url("mote_md5:secret", "sslmode=verify-full"), said, ["x"]))}`);
say(`  require, at a server that takes no TLS: ${brief(await at(url("mote_md5:secret", "sslmode=require", plain), said, ["x"]))}`);
say(`  prefer, at the same: ${brief(await at(url("mote_md5:secret", "sslmode=prefer", plain), said, ["plain then"]))}`);
say(`  channel_binding=require: ${brief(await at(url("mote_md5:secret", "channel_binding=require"), said, ["x"]))}`);

say("-- what goes on the wire");
lately();
const trick = "it's '; drop table items; -- $1";
await at(url("mote_md5:secret", "sslmode=require&pool=1&application_name=wire"), said, [trick]);
for (const l of lately()) {
  if (l.parse !== undefined) say(`  Parse ${JSON.stringify(l.parse)}: ${l.sql}`);
  if (l.bind !== undefined) say(`  Bind ${JSON.stringify(l.bind)}: ${JSON.stringify(l.params)}`);
}
for (let i = 0; i < 3; i++) await at(url("mote_md5:secret", "sslmode=require&pool=1&application_name=thrice"), said, [`turn ${i}`]);
let parses = lately().filter((l) => l.parse !== undefined);
say(`  the same statement three times on one connection: ${parses.length} Parse`);
for (let i = 0; i < 3; i++) await at(url("mote_md5:secret", "sslmode=require&pool=1&pooler=transaction"), said, [`turn ${i}`]);
parses = lately().filter((l) => l.parse !== undefined);
say(`  through a transaction pooler: ${parses.length} Parse, named ${JSON.stringify([...new Set(parses.map((p) => p.parse))])}`);
say(`  every message a byte at a time: ${brief(await at(url("mote_md5:secret", "sslmode=require&application_name=split"), "select 1::int2 as a, 2::int4 as b, 9007199254740993::int8 as c, 42::int8 as d, 1.5::float8 as e, 'NaN'::float8 as f, 12.50::numeric as g, true as h, 'x y'::text as i, '\\x0102ff'::bytea as j, '{\"b\":[1,\"x\"],\"a\":null}'::jsonb as k, '2026-01-02 03:04:05.678+05:30'::timestamptz as l, '2026-01-02'::date as m, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'::uuid as n, array[1,2,null]::int4[] as o, array['a','b c','d\"e',null]::text[] as p, null::text as q, '2026-01-02 03:04:05'::timestamp as r, 'infinity'::timestamptz as s"))}`);

say("-- what goes wrong");
const main = url("mote_scram:pencil", "sslmode=require&pool=2");
say(`  the connection dropped in the middle of the rows: ${brief(await at(main, "select 'drop me' as x"))}`);
say(`  and the next statement: ${brief(await at(main, said, ["still here"]))}`);
say(`  an error after two rows: ${brief(await at(main, "select 'error after rows' as x"))}`);
say(`  and the next: ${brief(await at(main, said, ["still here"]))}`);
await at(main, "select pg_backend_pid() as pid");
await at(url("mote_md5:secret"), "select 'close idle' as x");
await new Promise((ok) => setTimeout(ok, 100));
say(`  after the server closed the idle connections: ${brief(await at(main, said, ["a new one"]))}`);
lately();
say(`  statement_timeout, sent at the start: ${brief(await at(url("mote_scram:pencil", "sslmode=require&options=-c%20statement_timeout%3D100"), "select pg_sleep($1)", [1]))}`);
say(`  options sent: ${JSON.stringify(lately().find((l) => l.startup)?.startup?.options ?? "none")}`);

say("-- the pool");
const small = url("mote_scram:pencil", "sslmode=require&pool=2&pool_wait=300");
const three = await Promise.all([0, 1, 2].map(() => at(small, "select pg_sleep($1)", [0.6])));
say(`  three at once in a pool of two: ${three.map((r) => (r.failed ? r.failed.replace(/ [0-9a-f]{8}"/, '"') : "answered")).sort().join(" | ")}`);
const pools = await (await fetch(`http://localhost:${port}/t/pools`, { method: "POST" })).json();
const two = pools.filter((p) => p.size === 2);
say(`  ${pools.length} pools (one for each way in it was given); the one of two: ${two.map((p) => `out ${p.out}, idle ${p.idle}`).join(" | ")}`);
