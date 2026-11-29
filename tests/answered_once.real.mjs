// A call is answered once (tests/answered_once). A page behind tests/slowproxy.mjs
// loses answers and sends its calls again under the same id; and calls are
// sent straight to the back end as someone hostile would send them: the same
// id twice, at once, as another person, after the back end started again, to
// another back end at the same database, after the time an answer is kept.
//   A2_PROXY=… A2_BACK=… A2_OUT=tests/out node tests/real.mjs http://127.0.0.1:5997/ tests/answered_once.real.mjs
import { spawn } from "node:child_process";
import { readFileSync, rmSync } from "node:fs";

export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const at = process.env.A2_PROXY;
  const dist = process.env.A2_OUT + "/answered_once";
  const proxy = (said) => fetch(at + "/__proxy", { method: "POST", body: JSON.stringify(said) }).then((r) => r.json());
  // One call, as any program may send one: {status, v or e, k}.
  const post = async (base, fn, args, id, cookie) => {
    const headers = { "content-type": "application/json" };
    if (id) headers["x-mote-call"] = id;
    if (cookie) headers.cookie = cookie;
    const r = await fetch(base + "/rpc/" + fn, { method: "POST", headers, body: JSON.stringify(args) });
    const reply = await r.json().catch(() => ({}));
    return { status: r.status, ...reply, cookie: (r.headers.getSetCookie?.() ?? []).map((c) => c.split(";")[0]).join("; ") };
  };
  const main = process.env.A2_BACK;
  const say = (r) => (r.status == 200 ? JSON.stringify(r.v) : `${r.status} ${r.e}${r.k ? ` (${r.k})` : ""}`);
  const notes = () => page.eval(`[...document.querySelectorAll(".note")].map(n => n.textContent).join(" | ")`);
  const until = async (test, ms = 6000) => {
    for (let i = 0; i < ms / 25; i++) {
      if (await test()) return true;
      await sleep(25);
    }
    return false;
  };
  const seen = async (name) => (await proxy({})).seen.filter((one) => one.path == "/rpc/" + name);
  const add = async (words) => {
    await page.click("#draft");
    await page.type(words);
    await page.key("Enter");
  };
  await sleep(700);
  // (The page's waits between tries, shortened; a real page waits about 0.3 s and 1.2 s.)
  await page.eval("self.__motecall = {pauses: [80, 160]}; self.__motewrites = {again: 200}");

  out.push("-- a page: the back end added the row, and its answer was lost on the way");
  await proxy({ rules: [{ match: "Note.add", lose: "answer" }] });
  await add("kept once");
  await until(async () => (await notes()) == "kept once");
  let tries = await seen("Note.add");
  out.push(`the page shows: ${await notes()}; what the proxy saw: ${tries.map((t) => t.did).join(", ")}; the same id each time: ${new Set(tries.map((t) => t.call)).size == 1}`);
  out.push(`rows the back end has: ${(await post(main, "Note.count", [{}])).v}; its log has the second as the first's answer given again: ${readFileSync(process.env.A2_OUT + "/answered_once.out", "utf8").split("\n").filter((l) => l.includes(tries[0].call) && l.includes('"again":true')).length}`);

  out.push("-- a proxy that cannot reach the back end (503), then a connection that drops before the back end is asked");
  await proxy({ clear: true, rules: [{ match: "Note.add", status: 503 }] });
  await add("through a 503");
  await until(async () => (await notes()).endsWith("through a 503"));
  await proxy({ rules: [{ match: "Note.add", lose: "request" }] });
  await add("through a reset");
  await until(async () => (await notes()).endsWith("through a reset"));
  out.push(`the page shows: ${await notes()}; what the proxy saw: ${(await seen("Note.add")).map((t) => t.did).join(", ")}; rows: ${(await post(main, "Note.count", [{}])).v}`);

  out.push("-- every try unanswered, three times over: the write is kept and sent again, still under its id");
  await proxy({ clear: true, rules: [{ match: "Note.add", lose: "answer", times: 3 }] });
  await add("in the end");
  await until(async () => (await notes()).endsWith("in the end"));
  tries = await seen("Note.add");
  out.push(`the page shows: ${await notes()}; what the proxy saw: ${tries.map((t) => t.did).join(", ")}; ids: ${new Set(tries.map((t) => t.call)).size}; rows: ${(await post(main, "Note.count", [{}])).v}`);
  out.push("-- a call that takes too long (here over 150 ms; 30 s unless said) counts as unanswered, and the first try still arrives");
  await page.eval("self.__motecall = {pauses: [80, 160], timeout: 150}");
  await proxy({ clear: true, rules: [{ match: "Note.add", wait: 500 }] });
  await add("slowly");
  await until(async () => (await seen("Note.add")).length == 2 && (await seen("Note.add")).every((t) => t.did != "waiting"), 3000);
  await until(async () => (await notes()).endsWith("slowly"));
  tries = await seen("Note.add");
  out.push(`the page shows: ${(await notes()).split(" | ").at(-1)}; tries: ${tries.length}, under ${new Set(tries.map((t) => t.call)).size} id; rows of it: ${(await post(main, "Note.count", [{ text: "slowly" }])).v}`);
  await page.eval("self.__motecall = {pauses: [80, 160]}");

  out.push("-- too many calls (429): tried once more after the wait it names; with none named, it fails as limited");
  await proxy({ clear: true, rules: [{ match: "Note.add", status: 429, headers: { "retry-after": "0" } }] });
  await add("after a wait");
  await until(async () => (await notes()).endsWith("after a wait"));
  out.push(`the page shows: ${(await notes()).split(" | ").at(-1)}; what the proxy saw: ${(await seen("Note.add")).map((t) => t.did).join(", ")}`);
  await proxy({ clear: true, rules: [{ match: "Note.add", status: 429 }] });
  await add("too many");
  await until(async () => (await page.eval("document.querySelector('#failure').textContent")) != "");
  out.push(`with no wait named: ${await page.eval("document.querySelector('#failure').textContent")}; the row is taken back: ${!(await notes()).includes("too many")}; what the proxy saw: ${(await seen("Note.add")).map((t) => t.did).join(", ")}`);
  await proxy({ clear: true });

  out.push("-- sent again while the first is still being answered");
  const first = post(main, "slow", ["while running"], "id-while-running-1");
  await sleep(120);
  const second = post(main, "slow", ["while running"], "id-while-running-1");
  out.push(`both are answered ${say(await first)} and ${say(await second)}; it ran ${(await post(main, "ran", ["slow"])).v} time(s); notes of it: ${(await post(main, "Note.count", [{ text: "while running" }])).v}`);

  out.push("-- a write whose `before` hook queues a job, sent twice under one id");
  const slip = await post(main, "Slip.add", [{ text: "file me" }], "id-for-a-slip-and-its-job");
  const slipAgain = await post(main, "Slip.add", [{ text: "file me" }], "id-for-a-slip-and-its-job");
  await until(async () => (await post(main, "ran", ["filed"])).v >= 1, 4000);
  await sleep(400);
  out.push(`the second is given the first's row: ${slip.status == 200 && slipAgain.v?.id == slip.v?.id}; rows: ${(await post(main, "Slip.count", [{}])).v}; the job was queued, and ran: ${(await post(main, "ran", ["filed"])).v} time(s)`);

  out.push("-- a limit, and a call sent again");
  const r1 = await post(main, "rare", [], "id-rare-first-0001");
  const r1again = await post(main, "rare", [], "id-rare-first-0001");
  const r2 = await post(main, "rare", [], "id-rare-second-001");
  const r3 = await post(main, "rare", [], "id-rare-third-0001");
  const r3again = await post(main, "rare", [], "id-rare-third-0001");
  out.push(`two a minute: the first ${say(r1)}; sent again, the answer it was given, and not counted: ${say(r1again)}; a second ${say(r2)}; a third: ${r3.status}; the third sent again is asked again, and is not remembered as refused: ${r3again.status}; it ran ${(await post(main, "ran", ["rare"])).v} time(s)`);
  const bad = await post(main, "Note.add", [{ id: { not: "an id" }, text: "a key that is no key" }], "id-for-a-bad-key-01");
  const good = await post(main, "Note.add", [{ text: "the same id, a row that can be kept" }], "id-for-a-bad-key-01");
  out.push(`a write with a key that is no key: ${bad.status} (${bad.k ?? "invalid"}); refused, it is not remembered: the same id with a row that can be kept: ${good.status}`);

  out.push("-- an id is kept under who sent it");
  const ada = (await post(main, "auth.signUp", ["ada@example.com", "a long password"])).cookie;
  const bo = (await post(main, "auth.signUp", ["bo@example.com", "another long one"])).cookie;
  await post(main, "Member.add", [{ name: "Ada" }], null, ada);
  await post(main, "Member.add", [{ name: "Bo" }], null, bo);
  out.push(`Ada: ${say(await post(main, "whoami", [], "the-same-id-0001", ada))}; Bo, with her id: ${say(await post(main, "whoami", [], "the-same-id-0001", bo))}; nobody, with it: ${say(await post(main, "whoami", [], "the-same-id-0001"))}; Ada again: ${say(await post(main, "whoami", [], "the-same-id-0001", ada))}`);
  const hers = await post(main, "Mine.add", [{ text: "Ada's own" }], "the-same-id-0002", ada);
  const his = await post(main, "Mine.add", [{ text: "Ada's own" }], "the-same-id-0002", bo);
  out.push(`a row only its writer reads, added by Ada; Bo sends the same call with her id: he is given a row of his own (${his.v.id != hers.v.id}), not hers; Ada reads ${(await post(main, "Mine.count", [{}], null, ada)).v}, Bo reads ${(await post(main, "Mine.count", [{}], null, bo)).v}`);
  // A page makes a row's key itself, so the door takes a key from whoever calls: never over a row that is there.
  const taken = await post(main, "Mine.add", [{ id: hers.v.id, text: "over hers" }], null, bo);
  const own = await post(main, "Mine.add", [{ id: his.v.id, text: "over his own" }], null, bo);
  out.push(`a key the caller chose that another's row has: ${say(taken)}; that a row of their own has: ${say(own)}; hers still says ${JSON.stringify((await post(main, "Mine.get", [hers.v.id], null, ada)).v.text)}, his ${JSON.stringify((await post(main, "Mine.get", [his.v.id], null, bo)).v.text)}`);
  out.push(`with no id sent, a call runs each time: ${say(await post(main, "whoami", []))}; ${say(await post(main, "whoami", []))}`);

  out.push("-- what is remembered, and what is not");
  out.push(`a failure made on purpose: ${say(await post(main, "decline", ["no room"], "id-of-a-decline-1"))}; again: ${say(await post(main, "decline", ["no room"], "id-of-a-decline-1"))}; it ran ${(await post(main, "ran", ["decline"])).v} time(s)`);
  const broke = await post(main, "flaky", [], "id-of-a-fault-01");
  out.push(`a fault: ${broke.status}; again under its id: ${say(await post(main, "flaky", [], "id-of-a-fault-01"))} (it ran again); and again: ${say(await post(main, "flaky", [], "id-of-a-fault-01"))}; it ran ${(await post(main, "ran", ["flaky"])).v} time(s)`);
  out.push(`an id used for another call: ${say(await post(main, "slow", ["x"], "id-of-a-decline-1"))}`);
  out.push(`what is no id (too short) is not kept: ${say(await post(main, "whoami", [], "short"))}; ${say(await post(main, "whoami", [], "short"))}`);

  // Back ends of the driver's own: the same build, started as each case needs.
  const started = [];
  const start = async (port, env) => {
    const one = spawn("bun", ["server/main.js", "--port", String(port)], { cwd: dist, env: { ...process.env, ...env }, stdio: "ignore" });
    started.push(one);
    await until(async () => (await fetch(`http://127.0.0.1:${port}/readyz`).then((r) => r.ok, () => false)));
    return `http://127.0.0.1:${port}`;
  };
  const stop = (one) => new Promise((ok) => (one.on("exit", ok), one.kill()));
  try {
    for (const dir of ["answered_once-again", "answered_once-short", "answered_once-two-a", "answered_once-two-b", "answered_once-db"]) rmSync(`${process.env.A2_OUT}/${dir}`, { recursive: true, force: true });

    out.push("-- the back end stops and starts again");
    let again = await start(5980, { MOTE_DATA: process.env.A2_OUT + "/answered_once-again" });
    const row = await post(again, "Note.add", [{ text: "before it stopped" }], "id-kept-over-a-stop");
    await post(again, "slow", ["a fn"], "id-of-a-fn-over-it");
    await stop(started.pop());
    again = await start(5980, { MOTE_DATA: process.env.A2_OUT + "/answered_once-again" });
    const same = await post(again, "Note.add", [{ text: "before it stopped" }], "id-kept-over-a-stop");
    out.push(`a model's write, sent again: the same row ${same.v.id == row.v.id}, rows of it ${(await post(again, "Note.count", [{ text: "before it stopped" }])).v}`);
    out.push(`a server fn, sent again: ${say(await post(again, "slow", ["a fn"], "id-of-a-fn-over-it"))} (it ran again: a fn's answer is kept in memory only)`);
    await stop(started.pop());

    out.push("-- after the time an answer is kept (here 1.2 s; ten minutes unless said)");
    const short = await start(5981, { MOTE_DATA: process.env.A2_OUT + "/answered_once-short", MOTE_ONCE_MS: "1200" });
    const one = await post(short, "Note.add", [{ text: "late" }], "id-past-its-time-1");
    const two = await post(short, "Note.add", [{ text: "late" }], "id-past-its-time-1");
    out.push(`within it: the same row ${one.v.id == two.v.id}; a fn: ${say(await post(short, "whoami", [], "id-past-its-time-2"))}, ${say(await post(short, "whoami", [], "id-past-its-time-2"))}`);
    await sleep(1400);
    const three = await post(short, "Note.add", [{ text: "late" }], "id-past-its-time-1");
    out.push(`after it: another row ${three.v.id != one.v.id}, rows ${(await post(short, "Note.count", [{ text: "late" }])).v}; the fn: ${say(await post(short, "whoami", [], "id-past-its-time-2"))}`);
    await stop(started.pop());

    out.push("-- two back ends at one database (MOTE_SQL)");
    const shared = { MOTE_SQL: `file:${process.env.A2_OUT}/answered_once-db` };
    const a = await start(5982, { ...shared, MOTE_DATA: process.env.A2_OUT + "/answered_once-two-a" });
    const b = await start(5983, { ...shared, MOTE_DATA: process.env.A2_OUT + "/answered_once-two-b" });
    const there = await post(a, "Note.add", [{ text: "to one, then the other" }], "id-for-two-back-ends");
    const here = await post(b, "Note.add", [{ text: "to one, then the other" }], "id-for-two-back-ends");
    out.push(`sent to one, and again to the other: the same row ${there.v.id == here.v.id}, rows ${(await post(b, "Note.count", [{ text: "to one, then the other" }])).v}`);
    const both = await Promise.all([post(a, "Note.add", [{ text: "to both at once" }], "id-to-both-at-once-1"), post(b, "Note.add", [{ text: "to both at once" }], "id-to-both-at-once-1")]);
    out.push(`sent to both at once: the same row ${both[0].v.id == both[1].v.id}, rows ${(await post(a, "Note.count", [{ text: "to both at once" }])).v}`);
  } finally {
    for (const one of started) one.kill();
  }
  await sleep(300);
  const rows = await page.eval("({same: __moterows.same, differ: __moterows.differ})");
  out.push(`-- the page, when all is quiet: ${await notes()}; values held against the back end's own: some were ${rows.same > 0}, differing ${rows.differ}`);
  return out;
};
