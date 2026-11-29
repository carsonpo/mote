// The back end of tests/wal_snapshots/app.mote: how its databases are kept, a hard stop in the
// middle of a burst of writes, and a snapshot taken and put back.
//
//   node wal_snapshots.real.mjs <the built folder> <the data folder> <mote>
//
// The driver starts and stops the back end itself (it is stopped with SIGKILL, which no
// program gets a word in before). What is printed holds on any machine: how many of the
// burst's writes had been answered when the stop came is not said, only that each is there.
import fs from "node:fs";
import { spawn, spawnSync } from "node:child_process";

const [built, data, mote] = process.argv.slice(2);
const port = 5871;
const base = `http://localhost:${port}`;
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const call = async (fn, args = []) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
  const answer = await r.json().catch(() => ({}));
  return r.status == 200 ? answer.v : `refused (${r.status}): ${answer.e}`;
};

// A back end, started with these settings; `up` once it answers, `log` what it said on stderr,
// `out` its log (standard output: a line of JSON each).
const start = async (env) => {
  const child = spawn("bun", ["server/main.js", "--port", String(port)], { cwd: built, env: { ...process.env, MOTE_DATA: data, ...env }, stdio: ["ignore", "pipe", "pipe"] });
  const back = { child, log: "", out: "", gone: new Promise((ok) => child.on("exit", ok)) };
  child.stderr.on("data", (d) => (back.log += d));
  child.stdout.on("data", (d) => (back.out += d));
  for (let i = 0; i < 200; i++) {
    if (child.exitCode != null) break;
    try {
      await fetch(`${base}/rpc/none`, { method: "POST", body: "[]" });
      break;
    } catch {
      await sleep(25);
    }
  }
  return back;
};
const stopHard = async (back) => {
  back.child.kill("SIGKILL");
  await back.gone;
};
// Whether a file says, in its header, that it is kept with a write-ahead log.
const logged = (file) => {
  const head = fs.readFileSync(file).subarray(0, 20);
  return head[18] == 2 && head[19] == 2;
};
const snaps = `${built}/snaps`;
const whole = (dir) => fs.existsSync(dir) ? fs.readdirSync(dir).filter((n) => /^\d{4}-\d\d-\d\dT\d\d-\d\d-\d\dZ(-\d+)?$/.test(n)).sort() : [];

console.log("-- every database is kept with a write-ahead log");
let back = await start({ MOTE_BACKUP: `${snaps}?every=2s&keep=2` });
for (let n = 0; n < 5; n++) await call("Entry.add", [{ n }]);
say("the program's own database", await call("shop", ["a chair"]));
say("an account, and a note in its inbox", typeof (await call("join", ["ada@d1.test"])));
for (const name of ["app", "shop", "mote_auth", "mote_notify"]) say(`${name}.sqlite: a log beside it, and its header says so`, fs.existsSync(`${data}/${name}.sqlite-wal`) && logged(`${data}/${name}.sqlite`));
say("as their connections say (the models', the named one, one loaded from bytes)", await call("modes"));
say("nothing wrong was logged", back.log.trim() == "" ? "nothing" : back.log);

console.log("-- stopped hard in the middle of a burst of writes");
// Eight callers add rows as fast as they are answered; the stop comes when some hundreds have been.
const answered = [];
let next = 100;
let stopping = false;
const writer = async () => {
  while (!stopping) {
    const n = next++;
    try {
      const row = await call("Entry.add", [{ n }]);
      if (row?.n === n) answered.push(n);
    } catch {
      return;
    }
  }
};
const writers = Array.from({ length: 8 }, writer);
while (answered.length < 300) await sleep(2);
const midBurst = next - 100 > answered.length;
await stopHard(back);
stopping = true;
await Promise.all(writers);
say("writes were still being made when it stopped", midBurst);
back = await start({});
const kept = new Set((await call("Entry.find", [{}, { limit: 10000 }])).map((e) => e.n));
say("the five from before the burst are there", [0, 1, 2, 3, 4].every((n) => kept.has(n)));
say("every write that was answered is there after the start", answered.length >= 300 && answered.every((n) => kept.has(n)));
say("and nothing that was never asked for", [...kept].every((n) => n < 5 || (n >= 100 && n < next)));
say("the program's own database went on", await call("shop", ["a table"]));
say("the account is there (signing up again)", await call("join", ["ada@d1.test"]));
say("the files are whole", spawnSync("bun", ["-e", `const {Database}=require("bun:sqlite");console.log(["app","shop","mote_auth","mote_notify"].map(n=>new Database(${JSON.stringify(data)}+"/"+n+".sqlite",{readonly:true}).query("pragma integrity_check").get().integrity_check).join(" "))`]).stdout.toString().trim());
await stopHard(back);

console.log("-- snapshots");
// (The first back end took some while it ran: every two seconds, two kept.)
back = await start({ MOTE_BACKUP: `${snaps}?every=2s&keep=2` });
const atSnapshot = await call("Entry.count", [{}]);
// A stored file, and the notification key (made when first asked for): a snapshot has them too.
const fileId = await call("keep", ["a note kept as a file"]);
const key = await call("notify.key");
const before = whole(snaps).pop() ?? "";
// One taken wholly after the last write: the second new name (the first may have begun before it).
let fresh = [];
for (let i = 0; i < 400 && fresh.length < 2; i++) {
  await sleep(50);
  fresh = whole(snaps).filter((n) => n > before);
}
const snapshot = whole(snaps).pop();
say("snapshots are taken on the timer, named for when", fresh.length >= 2);
say("the two newest are kept, and nothing half made", fs.readdirSync(snaps).length == 2 && whole(snaps).length == 2);
say("one holds every database, the stored files and the notification key", fs.readdirSync(`${snaps}/${snapshot}`).sort());
say("each database a whole file, with no log beside it", fs.readdirSync(`${snaps}/${snapshot}`).filter((n) => n.includes(".sqlite")).every((n) => n.endsWith(".sqlite")));
say("the stored file is in it", fs.readFileSync(`${snaps}/${snapshot}/files/${fileId}`, "utf8"));
// (Snapshots never change, so one that is the same in the snapshot before is shared with it, not copied
// again; the live file is never shared, as it may be written again in place.)
const inode = (f) => fs.statSync(f).ino;
const [older] = whole(snaps);
say("the same file in the snapshot before is the one file", inode(`${snaps}/${older}/files/${fileId}`) == inode(`${snaps}/${snapshot}/files/${fileId}`) && inode(`${data}/files/${fileId}`) != inode(`${snaps}/${snapshot}/files/${fileId}`));
// (The snapshots are in the page's own folder here, where a file would be served.)
const asked = await fetch(`${base}/snaps/${snapshot}/app.sqlite`);
say("a snapshot is never served", `${asked.status} ${(await asked.text()).slice(0, 20)}`);
say("nor the folder's other files", (await fetch(`${base}/snaps/${snapshot}/mote_auth.sqlite`)).status);
say("while the page's own files are", (await fetch(`${base}/index.html`)).status);
// What is written after the snapshot is what restoring it loses.
for (let n = 5000; n < 5010; n++) await call("Entry.add", [{ n }]);
await call("shop", ["a lamp"]);
say("rows since the snapshot", (await call("Entry.count", [{}])) - atSnapshot);
await stopHard(back);
// What a restore is for: the file and the key lost with the disk they were on.
fs.rmSync(`${data}/files/${fileId}`);
fs.rmSync(`${data}/vapid.json`);
const restored = spawnSync(mote, ["restore", `${snaps}/${snapshot}`, data]);
say("mote restore", restored.stdout.toString().trim().replace(snaps, "<snaps>").replace(data, "<data>").replace(snapshot, "<the snapshot>") || restored.stderr.toString().trim());
say("not a snapshot", spawnSync(mote, ["restore", built + "/server", data]).stderr.toString().trim().replace(built, "<built>"));
// Started again, with snapshots in a folder named inside the data folder.
back = await start({ MOTE_BACKUP: "backups?every=1s" });
say("after the restore: the rows of the snapshot, and none since", (await call("Entry.count", [{}])) == atSnapshot && !(await call("Entry.has", [{ n: 5000 }])));
say("the program's own database is the snapshot's too", await call("shop", ["a rug"]));
say("and the account", await call("join", ["ada@d1.test"]));
say("the stored file is back", fs.readFileSync(`${data}/files/${fileId}`, "utf8"));
say("and the notification key, the one devices signed up with", (await call("notify.key")) == key);
for (let i = 0; i < 200 && !whole(`${data}/backups`).length; i++) await sleep(50);
say("a folder that is not a whole path is inside the data folder", whole(`${data}/backups`).length > 0);
await stopHard(back);

console.log("-- asked to stop (SIGTERM): a last snapshot, and every database closed");
// (A day between snapshots: the one at the start, and then none but the stop's.)
back = await start({ MOTE_BACKUP: "last?every=1d&keep=5" });
for (let i = 0; i < 200 && !whole(`${data}/last`).length; i++) await sleep(50);
const atStart = whole(`${data}/last`);
for (let n = 7000; n < 7005; n++) await call("Entry.add", [{ n }]);
await call("shop", ["a chair"]);
await call("join", ["bo@d1.test"]);
const rowsKept = await call("Entry.count", [{}]);
// (A snapshot is named to the second: the one at the stop is a later second than the one at the start.)
await sleep(1100);
back.child.kill("SIGTERM");
say("it ended with", await back.gone);
const atStop = whole(`${data}/last`);
say("one snapshot more than before it was asked", atStop.length - atStart.length);
// (Asked of Bun, which has SQLite: this driver is Node's.)
const rowsIn = (file, table) => +spawnSync("bun", ["-e", `const {Database}=require("bun:sqlite");console.log(new Database(${JSON.stringify(file)},{readonly:true}).query("select count(*) n from ${table}").get().n)`]).stdout.toString().trim();
say("the last has what was written since the one before", rowsIn(`${data}/last/${atStop.at(-1)}/app.sqlite`, "Entry") == rowsKept && rowsIn(`${data}/last/${atStart.at(-1)}/app.sqlite`, "Entry") == rowsKept - 5);
say("the log says so", JSON.parse(back.out.split("\n").find((l) => l.includes('"msg":"snapshot"')) ?? "{}").words ?? "nothing");
say("stopping, the snapshot, stopped: in that order", back.out.split("\n").filter((l) => /"msg":"(stopping|snapshot|stopped)"/.test(l)).map((l) => JSON.parse(l).msg));
// (The log's file may stay, empty: what it held is in the database's own file.)
say("each database was closed with its log folded into its file: what is left in a log", fs.readdirSync(data).filter((n) => n.endsWith("-wal")).map((n) => fs.statSync(`${data}/${n}`).size));
say("nothing on standard error", back.log.trim() == "" ? "nothing" : back.log);

console.log("-- one snapshot at a time, and a name of its own for each");
const snapLines = (b) => b.out.split("\n").filter((l) => l.includes('"msg":"snapshot"')).map((l) => JSON.parse(l).words);
const faults = (b) => b.out.split("\n").filter((l) => l.includes('"msg":"fault"')).map((l) => JSON.parse(l).words ?? JSON.parse(l).error ?? l);
// Asked to stop the moment the timer's own is whole: the stop's would be a second copy of the same moment.
back = await start({ MOTE_BACKUP: "soon?every=1d&keep=5" });
for (let i = 0; i < 4000 && !whole(`${data}/soon`).length; i++) await sleep(5);
back.child.kill("SIGTERM");
say("asked to stop as the timer's was whole: it ended with", await back.gone);
say("snapshots there", whole(`${data}/soon`).length);
say("the log says which is the last", snapLines(back));
say("faults", faults(back));
// Asked to stop while the timer's is being taken: it is waited for.
back = await start({ MOTE_BACKUP: "during?every=1d&keep=5" });
const half = () => (fs.existsSync(`${data}/during`) ? fs.readdirSync(`${data}/during`) : []).filter((n) => n.endsWith(".part"));
for (let i = 0; i < 10000 && !half().length; i++) await sleep(2);
const wasHalf = half().length == 1 && whole(`${data}/during`).length == 0;
back.child.kill("SIGTERM");
say("asked to stop while one was being taken: it ended with", await back.gone);
say("it was half made when the stop was asked", wasHalf);
say("snapshots there, and what is half made", [whole(`${data}/during`).length, half().length]);
say("the log", snapLines(back));
say("faults", faults(back));
// A second that has a snapshot already (another back end at the same folder took it): the name is
// that second's, and a number. (Folders named for the seconds around now stand for the other's.)
const stamp = (t) => new Date(t).toISOString().slice(0, 19).replaceAll(":", "-") + "Z";
const t0 = Date.now();
fs.mkdirSync(`${data}/named`);
for (let i = -10; i <= 20; i++) {
  fs.mkdirSync(`${data}/named/${stamp(t0 + i * 1000)}`);
  fs.writeFileSync(`${data}/named/${stamp(t0 + i * 1000)}/app.sqlite`, "another back end's");
}
back = await start({ MOTE_BACKUP: "named?every=1d&keep=25" });
back.child.kill("SIGTERM");
say("asked to stop in a second that has a snapshot: it ended with", await back.gone);
const second = whole(`${data}/named`).filter((n) => n.endsWith("Z-2"));
say("the stop's is that second's, with a number after it", second.length == 1 && fs.existsSync(`${data}/named/${second[0].slice(0, 20)}`));
say("it holds every database", second.length == 1 ? fs.readdirSync(`${data}/named/${second[0]}`).sort() : "none");
say("the log", snapLines(back));
say("faults", faults(back));
// (32 there were with it, 25 are kept: the 7 oldest went, by both forms of name.)
say("the oldest went, and the newest are kept", [whole(`${data}/named`).length, fs.existsSync(`${data}/named/${stamp(t0 - 4000)}`), fs.existsSync(`${data}/named/${stamp(t0 - 3000)}`), fs.existsSync(`${data}/named/${stamp(t0 + 20000)}`)]);
const again = spawnSync(mote, ["restore", `${data}/named/${second[0]}`, data]);
say("mote restore takes it", again.stdout.toString().trim().replace(data, "<data>") || again.stderr.toString().trim());

console.log("-- a snapshot that cannot be taken, and a setting that is wrong");
fs.writeFileSync(`${data}/in-the-way`, "a file where the folder would be");
back = await start({ MOTE_BACKUP: `${data}/in-the-way/backups?every=1s` });
for (let i = 0; i < 200 && !back.out.includes('"where":"snapshot"'); i++) await sleep(50);
const told = back.out.split("\n").find((l) => l.includes('"where":"snapshot"'));
say("it is a fault in the log", told ? `${JSON.parse(told).level} ${JSON.parse(told).msg}, where: ${JSON.parse(told).where}` : "nothing");
for (let i = 0; i < 100 && !fs.existsSync(`${data}/faults.txt`); i++) await sleep(20);
say("`server on failure` heard it", [...new Set(fs.readFileSync(`${data}/faults.txt`, "utf8").trim().split("\n"))]);
say("and the back end goes on", await call("Entry.count", [{}]) == rowsKept);
await stopHard(back);
for (const wrong of ["backups?every=soon", "backups?keep=0", "backups?each=1h", "?every=1h"]) {
  back = await start({ MOTE_BACKUP: wrong });
  await back.gone;
  say(`MOTE_BACKUP=${wrong}`, back.log.trim());
}
