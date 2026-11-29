// `job fn`, in a back end that is really running: tests/jobs/app.mote (ports 6130
// and 6132) and tests/jobs/other.mote (6133, another program at the same database).
// The jobs post to a hook this run answers itself (6131), so it can count what arrived,
// and say no. Run by Bun (which opens the database itself, to look).
//
//   bun jobs.real.mjs <tests/out>
import { Database } from "bun:sqlite";
import fs from "node:fs";
import { spawn } from "node:child_process";

const [out] = process.argv.slice(2);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const hookPort = 6131;

// The hook: counts what arrives at each path, and answers what it is told to.
const arrived = new Map();
let hookStatus = 200;
const hook = Bun.serve({
  port: hookPort,
  fetch: async (req) => {
    const to = new URL(req.url).pathname.slice(1);
    arrived.set(to, (arrived.get(to) ?? 0) + 1);
    return new Response("{}", { status: hookStatus, headers: { "content-type": "application/json" } });
  },
});
const got = (to) => arrived.get(to) ?? 0;
const until = async (what, ms = 8000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await what()) return true;
    await sleep(25);
  }
  return false;
};

const backs = {};
const start = async (as, { app = "jobs", port = 6130, data = `${out}/jobs-data`, env = {} } = {}) => {
  const child = spawn("bun", ["server/main.js", "--port", String(port)], {
    cwd: `${out}/${app}`,
    env: { ...process.env, MOTE_DATA: data, HOOK_URL: `http://localhost:${hookPort}`, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const back = { child, port, data, lines: [], err: "", gone: new Promise((ok) => child.on("exit", (code) => ok(code))) };
  let rest = "";
  child.stdout.on("data", (d) => {
    const lines = (rest + d).split("\n");
    rest = lines.pop();
    for (const text of lines) {
      try {
        back.lines.push(JSON.parse(text));
      } catch {
        back.err += text + "\n";
      }
    }
  });
  child.stderr.on("data", (d) => (back.err += d));
  backs[as] = back;
  for (let i = 0; i < 200; i++) {
    if (await fetch(`http://localhost:${port}/readyz`).then((r) => r.ok, () => false)) break;
    await sleep(25);
  }
  return back;
};
const stop = async (as, signal = "SIGTERM") => {
  backs[as].child.kill(signal);
  return await backs[as].gone;
};
const call = async (as, fn, args = [], headers = {}) => {
  const r = await fetch(`http://localhost:${backs[as].port}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers });
  const body = await r.json();
  return r.ok ? body.v : `${r.status} ${body.e}`;
};
const read = (as, name) => (fs.existsSync(`${backs[as].data}/${name}`) ? fs.readFileSync(`${backs[as].data}/${name}`, "utf8").trim().split("\n") : []);
const jobLines = (as, job) => backs[as].lines.filter((l) => (l.msg == "job" || l.msg == "job failed") && l.job == job).map((l) => `${l.level} ${l.msg} ${l.job} tries=${l.tries} status=${l.status}${l.words ? ` (${l.words})` : ""}`);

for (const dir of ["jobs-data", "jobs-b-data", "jobs-other-data", "jobs-shared"]) fs.rmSync(`${out}/${dir}`, { recursive: true, force: true });

console.log("-- a job is queued by a call, and runs after it");
await start("a");
const id = "7d0c1a52e0b74d86a1f0c2d4";
const first = await call("a", "queue", ["the oak is in", "first"], { "x-mote-call": id });
say("the call gives the job's id", /^[0-9a-f-]{36}$/.test(first));
say("it ran", await until(() => got("first") == 1));
say("its note", await until(async () => (await call("a", "notes", ["sent"])) == 1));
say("the job, as jobs.list gives it", (await call("a", "find", [first])).map((j) => `${j.name} ${j.state} tries=${j.tries} args=${JSON.stringify(j.args.slice(1))}`));
const line = backs.a.lines.find((l) => l.msg == "job" && l.job == "deliver");
say("its line in the log", `${line.level} job=${line.job} status=${line.status} tries=${line.tries} ms is a number: ${typeof line.ms == "number"} block=${line.block}`);
say("the line says which call queued it", line.from == id);
const own = backs.a.lines.find((l) => l.msg == "delivered");
say("what the job logged carries the run's id, and its block", own.id == line.id && own.block == "job deliver" && own.id != id);

console.log("-- one the hook refuses is tried again, then given up on");
hookStatus = 503;
const began = Date.now();
const refused = await call("a", "queue", ["no", "refused"]);
say("tried twice (retries=1), about a second apart", (await until(() => got("refused") == 2)) && Date.now() - began >= 900 && Date.now() - began < 3500);
await until(() => read("a", "failed.txt").length == 1);
say("kept as failed, with why", await call("a", "list", ["failed"]));
say("`server on jobFailed` heard it", read("a", "failed.txt"));
say("its lines in the log", jobLines("a", "deliver").slice(1));
hookStatus = 200;
say("jobs.retry, now that the hook is well", await call("a", "again", [refused]));
say("it ran", await until(() => got("refused") == 3));
await until(async () => (await call("a", "list", ["failed"])).length == 0);
say("failed now", await call("a", "list", ["failed"]));
say("jobs.retry of one that is done", await call("a", "again", [refused]));

console.log("-- one that breaks, and one that runs too long");
await call("a", "queueBroken");
await until(() => read("a", "faults.txt").length == 1);
say("`server on failure` heard the fault, where: job", read("a", "faults.txt").map((l) => l.replace(/:.*/, "")));
const faultLine = backs.a.lines.find((l) => l.msg == "fault" && l.where == "job");
say("the fault's line", `${faultLine.level} where=${faultLine.where} block=${faultLine.block} has a stack: ${String(faultLine.stack).length > 20}`);
await call("a", "queueHang", ["hang"]);
await until(() => read("a", "failed.txt").length == 3);
say("both were given up on (retries=0)", read("a", "failed.txt").slice(1));
await sleep(2200);
say("the run that was too long still finished (a job may run on after it is given up on)", got("hang"));

console.log("-- queued inside `atomic`: only if the block is kept");
const before = await call("a", "notes", ["new"]);
say("a block that fails", await call("a", "queueBoth", ["x", "undone", false]));
await sleep(300);
say("nothing was queued, and nothing ran", [(await call("a", "list", ["waiting"])).length, got("undone"), (await call("a", "notes", ["new"])) - before]);
await call("a", "queueBoth", ["x", "kept", true]);
say("a block that is kept: it ran", await until(() => got("kept") == 1));

console.log("-- unique, later, cancel");
const s1 = await call("a", "queueSweep", ["den"]);
const s2 = await call("a", "queueSweep", ["den"]);
const s3 = await call("a", "queueSweep", ["attic"]);
say("the same job while it waits; another for other arguments", [s1 == s2, s1 != s3]);
say("waiting", await call("a", "list", ["waiting"]));
say("cancel", [await call("a", "cancel", [s1]), await call("a", "cancel", [s1]), await call("a", "cancel", [s3])]);
say("cancelled", await call("a", "list", ["cancelled"]));
const t0 = Date.now();
await call("a", "queueIn", [700, "later", "later"]);
await sleep(300);
say("one queued for 700 ms on has not run at 300", got("later"));
say("and has by about then", (await until(() => got("later") == 1)) && Date.now() - t0 >= 650 && Date.now() - t0 < 2500);
await call("a", "queueAt", [Date.now() + 400, "at", "at"]);
say("one queued for a moment", await until(() => got("at") == 1));

console.log("-- a page cannot reach any of it");
for (const name of ["deliver", "job$deliver", "jobs.list", "jobs.cancel", "jobs.retry", "sweep", "mine"]) say(`POST /rpc/${name}`, await call("a", name, [first, "x"]));
say("nothing ran for those", [...arrived.keys()].sort());

console.log("-- a job outlives the back end");
await call("a", "queueIn", [1500, "survives", "survives"]);
await stop("a", "SIGKILL");
await start("a");
say("queued, the back end killed, started again: it ran when it was due", await until(() => got("survives") == 1));

console.log("-- a worker that dies mid-job");
await call("a", "queueSlow", ["1", "dies"]);
await until(() => backs.a.lines.length > 0 && new Database(`${out}/jobs-data/app.sqlite`, { readonly: true }).query("select count(*) n from mote_jobs where state = 'running'").get().n == 1);
await stop("a", "SIGKILL");
const db = new Database(`${out}/jobs-data/app.sqlite`);
say("its row says running, held", db.query("select state, tries, holder is not null held from mote_jobs where name = 'slow'").get());
// (The lease: as long as the job may run, five minutes unless it says, and five seconds. The run does not wait that long.)
db.query("update mote_jobs set until = ? where name = 'slow'").run(Date.now() + 600);
db.close();
await start("a");
say("another start takes it once its deadline has passed, and it runs to its end", await until(() => got("dies") == 1));
say("as its second try", (await call("a", "list", ["done"])).filter((l) => l.startsWith("slow")));

console.log("-- stopping");
await call("a", "queueSlow", ["0.4", "finishes"]);
await sleep(150);
say("SIGTERM while a job runs: exit", await stop("a"));
say("it was let finish", got("finishes"));
await start("a", { env: { MOTE_STOP_MS: "300" } });
await call("a", "queueSlow", ["3", "letgo"]);
await sleep(200);
say("SIGTERM while a job that outlasts MOTE_STOP_MS runs: exit", await stop("a"));
say("it says so", backs.a.lines.filter((l) => l.msg == "jobs let go").map((l) => `${l.level} jobs=${l.jobs}`));
const db2 = new Database(`${out}/jobs-data/app.sqlite`, { readonly: true });
say("its row waits again, and the try is not counted", db2.query("select state, tries, holder from mote_jobs where args like '%letgo%'").get());
db2.close();
await start("a");
say("the next back end takes it at once", await until(() => got("letgo") >= 1, 6000));
await stop("a");

console.log("-- MOTE_JOBS=0: this back end runs none");
await start("a", { env: { MOTE_JOBS: "0" } });
await call("a", "queue", ["x", "idle"]);
await sleep(1500);
say("after a second and a half", [got("idle"), await call("a", "list", ["waiting"])]);
await stop("a");
await start("a");
say("a back end that runs jobs takes it", await until(() => got("idle") == 1));
await stop("a");

console.log("-- MOTE_JOBS=2: two at once, no more; and rows that have been kept long enough go");
await sleep(1200);
await start("a", { env: { MOTE_JOBS: "2", MOTE_JOBS_DONE: "1s" } });
await sleep(300);
say("started with MOTE_JOBS_DONE=1s: the finished jobs' rows are gone, the failed ones' are not", [(await call("a", "list", ["done"])).length, (await call("a", "list", ["failed"])).length]);
for (let i = 0; i < 5; i++) await call("a", "queueSlow", ["0.3", `bounded-${i}`]);
let most = 0;
const look = new Database(`${out}/jobs-data/app.sqlite`, { readonly: true });
await until(() => {
  most = Math.max(most, look.query("select count(*) n from mote_jobs where state = 'running'").get().n);
  return [0, 1, 2, 3, 4].every((i) => got(`bounded-${i}`) == 1);
});
look.close();
say("five jobs of 300 ms each: the most running at once", most);
await stop("a");

console.log("-- `as me`");
await start("a");
const signed = await fetch(`http://localhost:6130/rpc/auth.signUp`, { method: "POST", body: JSON.stringify(["ada@example.com", "a long password"]) });
const cookie = signed.headers.get("set-cookie").split(";")[0];
await call("a", "queueMine", ["ada's"], { cookie });
await call("a", "queueMine", ["nobody's"]);
await until(() => read("a", "mine.txt").length == 2);
say("who each ran as", read("a", "mine.txt").sort());
await stop("a");

console.log("-- two back ends of the program at one database, and another program");
const shared = { MOTE_SQL: `file:${out}/jobs-shared` };
await start("a", { env: { ...shared, MOTE_JOBS: "0" } });
await start("b", { port: 6132, data: `${out}/jobs-b-data`, env: shared });
await start("other", { app: "jobs-other", port: 6133, data: `${out}/jobs-other-data`, env: shared });
const t1 = Date.now();
await call("a", "queue", ["x", "woken"]);
say("queued in the one that runs none: the other is woken, and runs it well within a second", (await until(() => got("woken") == 1)) && Date.now() - t1 < 800);
say("the other program lists none of them", await call("other", "list", [""]));
await call("other", "queue", ["theirs"]);
await until(() => read("other", "others.txt").length == 1);
say("its own job of the same name ran in it, and not in the first program", [read("other", "others.txt"), got("theirs")]);
say("and the first program lists only its own", (await call("a", "list", [""])).length);
await stop("a");
await start("a", { env: shared });
const many = [];
for (let i = 0; i < 40; i++) many.push(call(i % 2 ? "a" : "b", "queue", ["x", `many-${i}`]));
await Promise.all(many);
await until(() => [...Array(40).keys()].every((i) => got(`many-${i}`) >= 1));
await sleep(400);
say("40 jobs, two workers: each ran once", [...Array(40).keys()].every((i) => got(`many-${i}`) == 1));
const ran = (as) => backs[as].lines.filter((l) => l.msg == "job" && l.status == "ok").length;
// (The second has also run the one it was woken for, above.)
say("and both back ends ran some", ran("a") > 0 && ran("b") > 1 && ran("a") + ran("b") == 41);
say("no fault in either", [...backs.a.lines, ...backs.b.lines, ...backs.other.lines].filter((l) => l.level == "error").map((l) => l.words));
say("nothing on standard error", [backs.a.err, backs.b.err, backs.other.err].join("").trim());
await Promise.all([stop("a"), stop("b"), stop("other")]);
hook.stop(true);
process.exit(0);
