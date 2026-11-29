// A rough number for lists kept by their rows: a list of 1,000 rows, one row
// added at a time, with 1 and with 50 sockets keeping the list. For each: the
// bytes all the sockets were sent for one added row, and the time from the
// write being asked for to the last socket having heard of it. Run once with
// the back end as it is, and once with MOTE_ROWS=0 (every read run again, as
// it was before). Not part of tests/all.sh: timings are a machine's own.
//   mkdir -p tests/out/bench-src && cp tests/live_rows/app.mote tests/out/bench-src/   (a schema.lock is written beside what is built)
//   mote build tests/out/bench-src/app.mote --out tests/out/bench
//   bun tests/live_rows.bench.mjs $PWD/tests/out/bench
import { spawn } from "node:child_process";
import { rmSync } from "node:fs";

const [built] = process.argv.slice(2);
const port = 5886;
const base = `http://localhost:${port}`;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const call = async (fn, ...args) => (await (await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) })).json()).v;

const run = async (rows, sockets) => {
  const data = `${built}-bench-data`;
  rmSync(data, { recursive: true, force: true });
  const proc = spawn("bun", ["server/main.js", "--port", String(port)], { cwd: built, env: { ...process.env, MOTE_DATA: data, MOTE_ROWS: rows ? "1" : "0" }, stdio: "ignore" });
  await sleep(700);
  await call("flood", "bench", 1000);
  let bytes = 0;
  let heard = 0;
  let told = () => {};
  const lines = [];
  for (let i = 0; i < sockets; i++) {
    const ws = new WebSocket(`ws://localhost:${port}/live`);
    await new Promise((ok) => (ws.onopen = ok));
    ws.onmessage = (m) => {
      bytes += m.data.length;
      heard += 1;
      told();
    };
    ws.send(JSON.stringify({ t: "sub", id: 1, n: "Msg.find", a: [{ channel: "bench" }, { order: "at", last: 1000 }], rows: 1 }));
    lines.push(ws);
  }
  const all = (n) => new Promise((ok) => { told = () => heard >= n && ok(); told(); });
  await all(sockets);
  const times = [];
  const sizes = [];
  for (let i = 0; i < 30; i++) {
    bytes = 0;
    heard = 0;
    const from = performance.now();
    await call("Msg.add", { channel: "bench", text: `added ${i}`, at: 9000 + i });
    await all(sockets);
    times.push(performance.now() - from);
    sizes.push(bytes);
  }
  for (const ws of lines) ws.close();
  proc.kill();
  await sleep(200);
  rmSync(data, { recursive: true, force: true });
  // (The first few are left out: the back end is warming up.)
  const middle = (xs) => xs.slice(5).sort((a, b) => a - b)[Math.floor((xs.length - 5) / 2)];
  return { bytes: middle(sizes), ms: middle(times) };
};

for (const sockets of [1, 50]) {
  const before = await run(false, sockets);
  const after = await run(true, sockets);
  console.log(`${sockets} socket${sockets > 1 ? "s" : ""} keeping a list of 1,000 rows, one row added:`);
  console.log(`  every read run again (MOTE_ROWS=0): ${before.bytes} bytes sent in all, ${before.ms.toFixed(1)} ms until the last socket had it`);
  console.log(`  rows:                               ${after.bytes} bytes sent in all, ${after.ms.toFixed(1)} ms until the last socket had it`);
}
process.exit(0);
