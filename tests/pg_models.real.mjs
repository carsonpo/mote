// Models in Postgres, two back ends of one program at one database (tests/pg_models/app.mote;
// tests/all.sh real_pg_models): A on 8106, B on 8107 (its `wait` 500 ms), and C on 8108, which
// is told a transaction pooler stands before the database. A page on A, and one on C.
//
// PG_PSQL is a command that runs one statement at that database and prints what it gives.
import { execSync } from "node:child_process";

export default async (page) => {
  const out = [];
  const say = (what, got) => out.push(`${what}: ${got}`);
  const post = async (port, path) => (await fetch(`http://localhost:${port}${path}`, { method: "POST" })).text();
  const get = async (port, path) => (await fetch(`http://localhost:${port}${path}`)).text();
  const psql = (sql) => execSync(`${process.env.PG_PSQL} -tAc ${JSON.stringify(sql)}`).toString().trim();
  const shown = (p) => p.eval(`document.querySelector('#claims')?.textContent ?? ''`);
  // Waits until the page shows `want` (5 s at most): how long it took, or "never".
  const until = async (p, want) => {
    const began = Date.now();
    while (Date.now() - began < 5000) {
      if ((await shown(p)).includes(want)) return Date.now() - began;
      await page.sleep(20);
    }
    return "never";
  };
  const fast = (ms) => (ms === "never" ? "never" : ms < 1500 ? "within 1.5 s" : `in ${ms} ms`);

  await page.sleep(300);
  say("A's page, at first", await shown(page));
  const pageC = await page.another("http://localhost:8108/");
  await page.sleep(300);

  out.push("-- a page on A follows what B writes (LISTEN/NOTIFY)");
  await post(8107, "/t/claim/oak");
  say("B adds oak; A's page shows it", fast(await until(page, "oak@b")));
  say("and C's page (C polls: it is behind a pooler, with no direct address)", fast(await until(pageC, "oak@b")));
  await post(8108, "/t/claim/ash");
  say("C adds ash; A's page shows it", fast(await until(page, "ash@c")));

  out.push("-- create-once: the same name added on A and on B at the same moment");
  let once = 0;
  const rounds = 25;
  for (let i = 0; i < rounds; i++) {
    const [a, b] = await Promise.all([post(8106, `/t/claim/race${i}`), post(8107, `/t/claim/race${i}`)]);
    if ([a, b].filter((x) => x.endsWith("won")).length === 1 && [a, b].filter((x) => x.endsWith("taken")).length === 1) once += 1;
  }
  say(`${rounds} races, each won by exactly one back end`, once === rounds);
  say("rows kept for them", psql(`select count(*) from "Claim" where name like 'race%'`));

  out.push("-- atomic: a read and a write as one turn of all the back ends");
  const bumps = await Promise.all(Array.from({ length: 30 }, (_, i) => post([8106, 8107, 8108][i % 3], "/t/bump")));
  const seen = bumps.map(Number).sort((x, y) => x - y);
  say("30 bumps at once over three back ends gave 1 to 30, each once", seen.every((n, i) => n === i + 1));
  say("the count kept", await get(8107, "/t/ticks"));

  out.push("-- jobs: forty queued on A, each run once, by the back end that took it");
  await post(8106, "/t/queue/40");
  const began = Date.now();
  while (Date.now() - began < 10000 && Number(psql(`select count(*) from mote_jobs where state = 'done'`)) < 40) await page.sleep(100);
  say("done", psql(`select count(*) from mote_jobs where state = 'done'`));
  say("their rows, each once", psql(`select count(distinct name) || ' of ' || count(*) from "Claim" where name like 'job %'`));
  say("run on more than one back end", Number(psql(`select count(distinct by) from "Claim" where name like 'job %'`)) > 1);

  out.push("-- a turn waits for another back end's");
  const held = post(8106, "/t/hold/1500");
  await page.sleep(250);
  say("B writes while A holds a turn for 1.5 s (B waits 500 ms at most)", await post(8107, "/t/hold/0"));
  await held;
  say("and once A's turn is over", await post(8107, "/t/hold/0"));

  out.push("-- A's LISTEN connection is cut from the server's side");
  psql(`select count(pg_terminate_backend(pid)) from pg_stat_activity where query like 'LISTEN%' and application_name = 'mote-a'`);
  await page.sleep(100);
  await post(8107, "/t/claim/elm");
  say("B adds elm; A's page shows it (A looks every 250 ms until it LISTENs again)", fast(await until(page, "elm@b")));
  await page.sleep(1500);
  say("A LISTENs again", psql(`select count(*) from pg_stat_activity where query like 'LISTEN%' and application_name = 'mote-a'`));
  await post(8107, "/t/claim/fir");
  say("B adds fir; A's page shows it", fast(await until(page, "fir@b")));

  out.push("-- accounts: one set for the three back ends");
  const rpc = async (port, fn, args = [], cookie) => {
    const r = await fetch(`http://localhost:${port}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: cookie ? { cookie } : {} });
    const body = await r.json();
    return { status: r.status, v: body.v, e: body.e, cookie: (r.headers.get("set-cookie") ?? "").split(";")[0] };
  };
  const up = await rpc(8106, "auth.signUp", ["ada@example.com", "correct horse"]);
  say("Ada signs up on A", up.status);
  say("her session, on B and on C", `${(await rpc(8107, "whoHere", [], up.cookie)).v} / ${(await rpc(8108, "whoHere", [], up.cookie)).v}`);
  say("a second account for her address, on C", (await rpc(8108, "auth.signUp", ["ada@example.com", "another one"])).e);
  const inB = await rpc(8107, "auth.signIn", ["ada@example.com", "correct horse"]);
  say("she signs in on B too; that session, on A", (await rpc(8106, "whoHere", [], inB.cookie)).v);
  say("she signs out everywhere, on C", (await rpc(8108, "outEverywhere", [], up.cookie)).v);
  say("both sessions, on A, B and C", [8106, 8107, 8108].flatMap((p) => [up.cookie, inB.cookie].map((c) => [p, c])).length + " asked: " + (await Promise.all([8106, 8107, 8108].flatMap((p) => [up.cookie, inB.cookie].map(async (c) => (await rpc(p, "whoHere", [], c)).v.split(": ")[1])))).join(" "));
  out.push("-- limits: counted once for the three");
  const pings = await Promise.all(Array.from({ length: 15 }, (_, i) => rpc([8106, 8107, 8108][i % 3], "ping")));
  say("15 calls of a fn limited to 5 a minute, over three back ends: answered", pings.filter((r) => r.status == 200).length + ", refused (429): " + pings.filter((r) => r.status == 429).length);
  const tries = [];
  for (let i = 0; i < 9; i++) tries.push((await rpc([8106, 8107, 8108][i % 3], "auth.signIn", ["ada@example.com", "wrong password"])).status);
  say("9 wrong passwords for one address over three back ends, after her one right one (MOTE_AUTH_LIMIT=4 a minute)", tries.join(" "));

  out.push("-- the server restarts under the three back ends");
  execSync(`${process.env.PG_CTL} restart -m fast -w -D ${process.env.PG_DIR}/data -o "-p 8105 -k ${process.env.PG_DIR}" -l ${process.env.PG_DIR}/pg.log`, { stdio: "ignore" });
  say("B adds pine (its pool's connections were closed: it opens new ones)", await post(8107, "/t/claim/pine"));
  say("A's page shows it", fast(await until(page, "pine@b")));
  say("C adds yew", await post(8108, "/t/claim/yew"));
  say("A's page shows it", fast(await until(page, "yew@c")));
  await page.sleep(2500);
  say("A LISTENs again", psql(`select count(*) from pg_stat_activity where query like 'LISTEN%' and application_name = 'mote-a'`));
  return out;
};
