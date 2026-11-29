// `migrate "name"`: tests/migrate_blocks/, three builds of one program on one data folder (port
// 6137; then two back ends at one shared database, 6137 and 6138). The first build fills the
// table; the second adds a column and two `migrate` blocks; the third has one that fails.
//
//   bun migrate_blocks.real.mjs <tests/out>
import { Database } from "bun:sqlite";
import fs from "node:fs";
import { spawn } from "node:child_process";

const [out] = process.argv.slice(2);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const data = `${out}/migrate_blocks-data`;

const start = async (build, { port = 6137, env = {}, folder = data } = {}) => {
  const child = spawn("bun", ["server/main.js", "--port", String(port)], {
    cwd: `${out}/migrate_blocks-${build}`,
    env: { ...process.env, MOTE_DATA: folder, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const back = { child, port, out: "", err: "", gone: new Promise((ok) => child.on("exit", ok)) };
  child.stdout.on("data", (d) => (back.out += d));
  child.stderr.on("data", (d) => (back.err += d));
  for (let i = 0; i < 200; i++) {
    if (child.exitCode != null) break;
    if (await fetch(`http://localhost:${port}/readyz`).then((r) => r.ok, () => false)) break;
    await sleep(25);
  }
  return back;
};
const stop = async (back) => {
  back.child.kill("SIGTERM");
  return await back.gone;
};
const call = async (back, fn, args = []) => {
  const r = await fetch(`http://localhost:${back.port}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
  const body = await r.json();
  return r.ok ? body.v : `${r.status} ${body.e}`;
};
const lines = (back, msg) =>
  back.out
    .split("\n")
    .filter((l) => l.startsWith("{"))
    .map((l) => JSON.parse(l))
    .filter((l) => l.msg == msg);

for (const dir of ["migrate_blocks-data", "migrate_blocks-b-data", "migrate_blocks-shared"]) fs.rmSync(`${out}/${dir}`, { recursive: true, force: true });

console.log("-- the first build: three entries, their amounts as text");
let back = await start("v1");
for (const [what, amount] of [["  oak ", "12.5"], ["pulls", "3"], [" glue", "0.99"]]) await call(back, "Entry.add", [{ what, amount }]);
say("entries", await call(back, "count"));
await stop(back);

console.log("-- the second build: a column, and two `migrate` blocks");
back = await start("v2");
say("the rows, as the first call finds them", await call(back, "rows"));
say("what the blocks wrote down", await call(back, "tallies"));
say("each said so in the log, in the order written", lines(back, "migrated").map((l) => `${l.name} [${l.block.replace(/:\d+/, ":N")}]`));
say("`server start` ran after them", fs.readFileSync(`${data}/starts.txt`, "utf8").trim());
await stop(back);
back = await start("v2");
say("started again: neither ran again", [lines(back, "migrated").length, await call(back, "tallies")]);
let db = new Database(`${data}/app.sqlite`, { readonly: true });
say("what the database has of them", db.query("select name, app from mote_migrated order by rowid").all().map((r) => `${r.name} (${r.app})`));
db.close();
await stop(back);

console.log("-- the third build: a block that fails");
back = await start("v3");
say("the back end did not start: exit", await back.gone);
say("and said why", back.err.trim());
back = await start("v2");
say("nothing of it was kept (the second build, started on the same data)", [await call(back, "rows"), await call(back, "tallies")]);
await stop(back);

console.log("-- two back ends started at once on one empty shared database");
const shared = { MOTE_SQL: `file:${out}/migrate_blocks-shared` };
const [a, b] = await Promise.all([start("v2", { env: shared }), start("v2", { port: 6138, env: shared, folder: `${out}/migrate_blocks-b-data` })]);
say("each block ran in one of them", [...lines(a, "migrated"), ...lines(b, "migrated")].map((l) => l.name).sort());
say("and both answer", [await call(a, "tallies"), await call(b, "tallies")]);
say("nothing on standard error", (a.err + b.err).trim());
await Promise.all([stop(a), stop(b)]);
process.exit(0);
