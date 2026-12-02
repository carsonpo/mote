// `tests/all.sh -j N`: N entries at once. Each runs as `tests/all.sh --one <name>` (its locks,
// its compare, its status line), and what each prints is shown whole, in the order all.sh
// runs them, as soon as those before it are done. Two entries that share a port, a folder
// under tests/out or a file (tests/entries.mjs says which) never run together, and those
// tests/entries.mjs keeps alone run with nothing beside them, last. The longest go first (as
// long as they took last time: tests/out/.times). While they run, what each one's processes
// listen on is looked at every second; a port that tests/entries.mjs did not find for it is
// said at the end (and kept in tests/out/.ports-seen), as it could be another entry's. One
// still running a minute past its time limit (all.sh's `limit`, which stops it itself) is
// stopped here, its process group and its locks, and said as TIMEOUT.
//   node tests/parallel.mjs -j N [--accept] name…
import { spawn, execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, readdirSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { entries, clash, ALONE } from "./entries.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
let jobs = 4;
let accept = false;
const names = [];
for (let i = 0; i < args.length; i++) {
  if (args[i] === "-j") jobs = +args[++i];
  else if (args[i] === "--accept") accept = true;
  else names.push(args[i]);
}
const known = new Map(entries().map((e) => [e.name, e]));
const list = names.map((n) => known.get(n) || { name: n, ports: new Set(), outs: new Set([n]), shared: [] });

// How long each took last time. (A run stopped at its limit, or skipped, is no time it took.)
const timesOf = (text) => {
  const m = new Map();
  for (const line of text.split("\n")) {
    const [n, s, status] = line.split(" ");
    if (n && +s >= 0 && status !== "TIMEOUT" && status !== "skip") m.set(n, +s);
  }
  return m;
};
let last = new Map();
try {
  last = timesOf(readFileSync(join(here, "out/.times"), "utf8"));
} catch {}
const guess = (e) => last.get(e.name) ?? 30;

// How long an entry may run: as all.sh's `limit` says (MOTE_TEST_LIMIT seconds, 900 unsaid, or
// three times its last time when that is longer). all.sh stops one that runs past it; this is
// the same stop for a run that all.sh itself could not end (held in a wait), a minute later.
const base = +process.env.MOTE_TEST_LIMIT > 0 ? Math.floor(+process.env.MOTE_TEST_LIMIT) : 900;
const limitOf = (name) => Math.max(base, Math.round((last.get(name) ?? 0) * 3));

const started = Date.now();
const results = new Array(list.length);
let printed = 0;
const flush = () => {
  while (printed < list.length && results[printed]) process.stdout.write(results[printed++].out);
};
const running = new Map(); // index -> {entry, child, t0}
const waiting = list.map((e, i) => i).sort((a, b) => (ALONE[list[a].name] ? 1 : 0) - (ALONE[list[b].name] ? 1 : 0) || guess(list[b]) - guess(list[a]));
const seen = new Map(); // name -> ports it was seen listening on

function next() {
  while (running.size < jobs && waiting.length) {
    const alone = [...running.values()].some((r) => ALONE[r.entry.name]);
    if (alone) return;
    const k = waiting.findIndex((i) => {
      const e = list[i];
      if (ALONE[e.name]) return running.size === 0;
      return ![...running.values()].some((r) => clash(r.entry, e));
    });
    if (k < 0) return;
    const [i] = waiting.splice(k, 1);
    start(i);
  }
}

function start(i) {
  const entry = list[i];
  // (MOTE_TEST_RUNNER: another script in all.sh's place, to try the scheduling itself.)
  const child = spawn("sh", [process.env.MOTE_TEST_RUNNER || join(here, "all.sh"), "--one", ...(accept ? ["--accept"] : []), entry.name], {
    stdio: ["ignore", "pipe", "pipe"],
    detached: true,
  });
  let out = "";
  let err = "";
  child.stdout.on("data", (d) => (out += d));
  child.stderr.on("data", (d) => (err += d));
  // (Past its limit and a minute more: every process of it is stopped, and its locks let go.)
  const most = limitOf(entry.name);
  let overran = false;
  const timer = setTimeout(() => {
    overran = true;
    stopGroup(child.pid);
  }, (most + 60) * 1000);
  running.set(i, { entry, child, t0: Date.now() });
  child.on("close", (code) => {
    clearTimeout(timer);
    running.delete(i);
    if (overran) {
      freeLocks(child.pid);
      out = `TIMEOUT ${entry.name.padEnd(28)} ${String(most).padStart(6)} s\n` + out.split("\n").slice(-20).filter(Boolean).map((l) => `  ${l}\n`).join("");
      code = 1;
    }
    // (What the runner says on its standard error, a wait for a lock, goes with the entry.)
    const notes = err
      .split("\n")
      .filter(Boolean)
      .map((l) => `  ${l}\n`)
      .join("");
    results[i] = { code, out: out + notes };
    // (A skip, a port another program holds, is said by its line; it fails the run only under STRICT_PORTS=1.)
    if (/^skip /m.test(out)) skipped.push(entry.name);
    if (code !== 0) failed.push(entry.name);
    flush();
    next();
    if (!running.size && !waiting.length) finish();
  });
}

// What every process of a running entry listens on (TCP, and UDP bound to a port), by walking
// up from each listener to the entry's own runner.
function look() {
  if (!running.size) return;
  let ps, lsof;
  try {
    ps = execFileSync("ps", ["-A", "-o", "pid=,ppid="], { encoding: "utf8" });
    lsof = execFileSync("lsof", ["-nP", "-iTCP", "-sTCP:LISTEN", "-iUDP", "-Fpn"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  } catch {
    return;
  }
  const parent = new Map();
  for (const l of ps.split("\n")) {
    const [p, pp] = l.trim().split(/\s+/).map(Number);
    if (p) parent.set(p, pp);
  }
  const roots = new Map([...running.values()].map((r) => [r.child.pid, r.entry.name]));
  let pid = 0;
  for (const l of lsof.split("\n")) {
    if (l[0] === "p") pid = +l.slice(1);
    else if (l[0] === "n") {
      // (A UDP socket that is connected says `local->remote`: the local end is its own.)
      const port = +(/:(\d+)$/.exec(l.split("->")[0]) || [])[1];
      // (Ports a system hands out, 49152 and up, are a browser's own or one asked for as "any".)
      if (!port || port >= 49152) continue;
      let p = pid;
      for (let n = 0; n < 30 && p > 1 && !roots.has(p); n++) p = parent.get(p);
      if (!roots.has(p)) continue;
      const name = roots.get(p);
      if (!seen.has(name)) seen.set(name, new Set());
      seen.get(name).add(port);
    }
  }
}
const watch = setInterval(look, 1000);

// An entry's whole process group: asked to stop, then made to, five seconds later.
function stopGroup(pid) {
  try {
    process.kill(-pid, "SIGTERM");
  } catch {}
  setTimeout(() => {
    try {
      process.kill(-pid, "SIGKILL");
    } catch {}
  }, 5000).unref();
}
// The locks a stopped run held (tests/out/.locks/<entry>, /tmp/mote-test-ports/<port>), each a
// folder holding the pid of the run that made it: those of this pid go.
function freeLocks(pid) {
  for (const dir of [join(here, "out/.locks"), "/tmp/mote-test-ports"]) {
    let names = [];
    try {
      names = readdirSync(dir);
    } catch {}
    for (const n of names) {
      try {
        if (readFileSync(join(dir, n, "pid"), "utf8").trim() === String(pid)) rmSync(join(dir, n), { recursive: true, force: true });
      } catch {}
    }
  }
}

const failed = [];
const skipped = [];
function finish() {
  clearInterval(watch);
  // The last time each took, for the next run's order.
  const times = new Map(last);
  try {
    for (const [n, s] of timesOf(readFileSync(join(here, "out/.times"), "utf8"))) times.set(n, s);
  } catch {}
  try {
    writeFileSync(join(here, "out/.times"), [...times].map(([n, s]) => `${n} ${s}`).join("\n") + "\n");
  } catch {}
  const unsaid = [];
  for (const [name, ports] of seen) {
    const e = known.get(name);
    for (const p of ports) if (!e?.ports.has(p)) unsaid.push(`${name} listened on ${p}, which tests/entries.mjs does not give it`);
  }
  try {
    writeFileSync(join(here, "out/.ports-seen"), [...seen].map(([n, ps]) => `${n} ${[...ps].sort((a, b) => a - b).join(" ")}`).join("\n") + "\n");
  } catch {}
  for (const u of unsaid) process.stderr.write(u + "\n");
  const s = (Date.now() - started) / 1000;
  console.log(`${list.length} entries, ${failed.length - (process.env.STRICT_PORTS === "1" ? skipped.length : 0)} failed, ${skipped.length} skipped (a port held), ${s.toFixed(1)} s (${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}) with -j ${jobs}`);
  process.exit(failed.length ? 1 : 0);
}

// Cut short: every entry's processes are stopped (each runs in a group of its own), and their locks go with them.
for (const sig of ["SIGINT", "SIGTERM"])
  process.on(sig, () => {
    for (const r of running.values()) {
      try {
        process.kill(-r.child.pid, "SIGTERM");
      } catch {}
    }
    process.exit(130);
  });

if (!list.length) finish();
next();
