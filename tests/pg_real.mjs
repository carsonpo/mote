// The Postgres extension at a real server (tests/all.sh real_pg_real): calls at once, wrong
// passwords, and what a restart of the server does to the pool's connections.
//
//   node tests/pg_real.mjs <program's port> <connection string> before|after
const [port, url, step] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const at = async (u, sql, params = []) => (await fetch(`http://localhost:${port}/t/at`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ url: u, sql, params }) })).json();
const brief = (r) => (r.failed ? r.failed : `${r.command}: ${r.rows.join(" / ")}`);

if (step === "before") {
  say("-- forty calls at once, through a pool of four");
  const four = url + "&pool=4";
  const all = await Promise.all(Array.from({ length: 40 }, (_, i) => at(four, "select $1::int4 * 2 as n, pg_sleep(0.02)::text as s", [i])));
  say(`  each its own answer: ${all.every((r, i) => r.rows?.[0] === `n=${i * 2} s=""`)}`);
  const pools = await (await fetch(`http://localhost:${port}/t/pools`, { method: "POST" })).json();
  const p = pools.find((x) => x.size === 4);
  say(`  the pool: ${p ? `size ${p.size}, ${p.out} out, at most 4 idle: ${p.idle <= 4}` : "not found"}`);
  say("-- signing in");
  say(`  a wrong password: ${brief(await at(url.replace("pencil", "wrong"), "select 1 as n"))}`);
  say(`  a role there is not: ${brief(await at(url.replace("mote:pencil", "nobody:pencil"), "select 1 as n"))}`);
  say(`  TLS asked of a server that has it (sslmode=require): ${brief(await at(url, "select ssl::text as tls from pg_stat_ssl where pid = pg_backend_pid()"))}`);
  // (Leaves idle connections in the pool for the restart.)
  await at(url, "create table if not exists restarts (n int4)");
} else {
  // (The server says goodbye on each connection as it stops: the pool lets those go and opens new ones.)
  say(`  a read after it: ${brief(await at(url, "select 'read' as said"))}`);
  say(`  a write after it: ${brief(await at(url, "insert into restarts values (1)"))}`);
  say(`  another: ${brief(await at(url, "insert into restarts values (2)"))}`);
  say(`  kept: ${brief(await at(url, "select count(*)::int4 as n from restarts"))}`);
  await at(url, "drop table restarts");
}
