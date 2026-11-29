// `server at`, by the machine's own clock: a program is written whose blocks are due at the
// next minute, built, and started twice at one database (ports 6135 and 6136). One of the
// two runs each block. Then the back ends are stopped, the database is told the blocks last
// ran yesterday, and the next start makes up the moment that was missed, once.
// (It waits for the minute to come: up to 70 seconds.)
//
//   bun server_at.real.mjs <tests/out> <mote>
import { Database } from "bun:sqlite";
import fs from "node:fs";
import { spawn, spawnSync } from "node:child_process";

const [out, mote] = process.argv.slice(2);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const two = (n) => String(n).padStart(2, "0");

// The moment: the next whole minute that is at least six seconds off.
const now = Date.now();
const moment = Math.ceil((now + 6000) / 60000) * 60000;
const utc = new Date(moment);
const clock = `${two(utc.getUTCHours())}:${two(utc.getUTCMinutes())}`;
const tokyo = new Intl.DateTimeFormat("en-GB", { timeZone: "Asia/Tokyo", hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(utc);
const days = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const today = days[utc.getUTCDay()];
const tomorrow = days[(utc.getUTCDay() + 1) % 7];

const src = `${out}/server_at-src`;
fs.rmSync(src, { recursive: true, force: true });
for (const dir of ["server_at", "server_at-a-data", "server_at-b-data", "server_at-shared"]) fs.rmSync(`${out}/${dir}`, { recursive: true, force: true });
fs.mkdirSync(src, { recursive: true });
fs.writeFileSync(
  `${src}/app.mote`,
  fs
    .readFileSync(new URL("./server_at/app.mote", import.meta.url), "utf8")
    .replaceAll("HH:MM", clock)
    .replaceAll("TT:TT", tokyo)
    .replaceAll("DAY1", today)
    .replaceAll("DAY2", tomorrow),
);
const built = spawnSync(mote, ["build", `${src}/app.mote`, "--out", `${out}/server_at`], { encoding: "utf8" });
say("built", built.status == 0 ? "yes" : built.stdout + built.stderr);

const shared = `${out}/server_at-shared`;
const backs = {};
const start = async (as, port, env = {}) => {
  const child = spawn("bun", ["server/main.js", "--port", String(port)], {
    cwd: `${out}/server_at`,
    env: { ...process.env, MOTE_SQL: `file:${shared}`, MOTE_DATA: `${out}/server_at-${as}-data`, WHO: as, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const back = { child, text: "", gone: new Promise((ok) => child.on("exit", ok)) };
  child.stdout.on("data", (d) => (back.text += d));
  child.stderr.on("data", (d) => (back.text += d));
  backs[as] = back;
  for (let i = 0; i < 200; i++) {
    if (await fetch(`http://localhost:${port}/readyz`).then((r) => r.ok, () => false)) break;
    await sleep(25);
  }
};
const stop = async (as) => {
  backs[as].child.kill("SIGTERM");
  await backs[as].gone;
};
// What each block wrote, in both back ends' data folders together.
const ran = () => {
  const lines = [];
  for (const as of ["a", "b"]) {
    const file = `${out}/server_at-${as}-data/ran.txt`;
    if (fs.existsSync(file)) lines.push(...fs.readFileSync(file, "utf8").trim().split("\n"));
  }
  return lines.map((l) => l.replace(/ by [ab]$/, "")).sort();
};
const errors = () =>
  Object.values(backs)
    .flatMap((b) => b.text.split("\n"))
    .filter((l) => l.includes('"level":"error"') || l.startsWith("mote:"));

await Promise.all([start("a", 6135), start("b", 6136)]);
say("before the minute", ran());
await sleep(Math.max(0, moment - Date.now()) + 1500);
say("after it: each block that was due ran once, in one of the two back ends", ran());
const db = new Database(`${shared}/app.sqlite`);
say("what the database has written down as run at that minute", db.query("select count(*) n from mote_ran where at = ?").get(moment).n);
db.close();
await Promise.all([stop("a"), stop("b")]);

console.log("-- a moment the back end was down for");
const forget = () => {
  const d = new Database(`${shared}/app.sqlite`);
  d.query("update mote_ran set at = ?").run(moment - 86400000);
  d.close();
};
forget();
await Promise.all([start("a", 6135), start("b", 6136)]);
await sleep(500);
say("started after the minute, with yesterday's the last run written down: made up, once", ran());
await Promise.all([stop("a"), stop("b")]);
await start("a", 6135);
await sleep(300);
say("started again: not again", ran().length);
await stop("a");
forget();
await sleep(Math.max(0, moment + 2100 - Date.now()));
await start("a", 6135, { MOTE_AT_LATE: "2s" });
await sleep(300);
say("with MOTE_AT_LATE=2s, more than two seconds after: let be", ran().length);
await stop("a");
say("no fault", errors());
process.exit(0);
