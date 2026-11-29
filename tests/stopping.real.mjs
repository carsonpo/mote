// The back end of tests/stopping/app.mote, stopped while it is busy.
//
//   node stopping.real.mjs <the built folder> <a folder for data>
import { spawn } from "node:child_process";
import { readFileSync, rmSync, existsSync } from "node:fs";
import net from "node:net";

const [dist, data] = process.argv.slice(2);
const port = 5963;
const base = `http://localhost:${port}`;
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const read = (name) => (existsSync(`${data}/${name}`) ? readFileSync(`${data}/${name}`, "utf8") : "");
const count = (text, word) => text.split("\n").filter((l) => l == word).length;

const start = async (env = {}) => {
  rmSync(data, { recursive: true, force: true });
  const child = spawn("bun", ["server/main.js", "--port", String(port)], { cwd: dist, env: { ...process.env, MOTE_DATA: data, ...env } });
  let text = "";
  child.stdout.on("data", (d) => (text += d));
  child.stderr.on("data", (d) => (text += d));
  const ended = new Promise((ok) => child.on("exit", (code, signal) => ok({ code, signal, at: Date.now() })));
  for (let i = 0; i < 100; i++) {
    if (await fetch(`${base}/readyz`).then((r) => r.ok, () => false)) break;
    await sleep(50);
  }
  return { child, ended, log: () => text };
};
const call = (fn, args = []) => fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
// One request on a connection that is already open, as a load balancer's would be.
const held = () =>
  new Promise((ok) => {
    const s = net.connect(port, "localhost", () =>
      ok({
        ask: (path) =>
          new Promise((done) => {
            let got = "";
            s.on("data", (d) => {
              got += d;
              if (got.includes("\r\n\r\n")) done(got.split("\r\n")[0] + " " + JSON.stringify(got.split("\r\n\r\n")[1] ?? ""));
            });
            s.on("error", () => done("the line broke"));
            s.on("close", () => done(got ? got.split("\r\n")[0] : "the line was closed"));
            s.write(`GET ${path} HTTP/1.1\r\nHost: localhost\r\n\r\n`);
          }),
        end: () => s.destroy(),
      }),
    );
  });

console.log("-- SIGTERM while a call is being answered");
let back = await start();
say("/readyz before", (await fetch(`${base}/readyz`)).status);
const line = await held();
const line2 = await held();
const began = Date.now();
const slow = call("slow", ["1.2"]).then(async (r) => `${r.status} ${JSON.stringify(await r.json())}`, (e) => "no answer: " + e.message);
await sleep(300);
back.child.kill("SIGTERM");
await sleep(100);
say("/readyz, on a connection that was already open", await line.ask("/readyz"));
say("/healthz, on another, still says the process is up", await line2.ask("/healthz"));
say("a new connection", await new Promise((ok) => net.connect(port, "localhost").on("connect", () => ok("taken")).on("error", () => ok("refused"))));
say("the slow call", await slow);
let ended = await back.ended;
line.end();
line2.end();
say("it took its time, and not the whole of MOTE_STOP_MS", ended.at - began > 1100 && ended.at - began < 4000);
say("exit code", ended.code);
say("the call's own write was made", read("calls.txt").trim());
const every = read("every.txt");
say("every `server every` run that began has ended", count(every, "began") > 0 && count(every, "began") == count(every, "ended"));
say("`server stop` ran once", count(read("stops.txt"), "stopped"));
const lines = back
  .log()
  .split("\n")
  .filter((l) => l)
  .map((l) => JSON.parse(l));
const order = lines.filter((l) => ["stopping", "the program's own last word", "stopped"].includes(l.msg) || (l.msg == "call" && l.call == "slow")).map((l) => (l.msg == "call" ? `call slow ${l.status}` : l.msg + (l.signal ? " " + l.signal : "") + (l.block ? ` [${l.block.replace(/:\d+/, ":N")}]` : "")));
say("the log, in order", order);
say("no fault was logged", !lines.some((l) => l.level == "error"));

console.log("-- a second SIGTERM");
back = await start();
const never = call("slow", ["30"]).then((r) => "answered " + r.status, () => "dropped");
await sleep(300);
const first = Date.now();
back.child.kill("SIGTERM");
await sleep(200);
back.child.kill("SIGTERM");
ended = await back.ended;
say("it ends at once", ended.at - first < 1500);
say("exit code", ended.code);
say("the call that was being answered", await never);
await sleep(300);
say("the program it had started is stopped too", (await new Promise((ok) => spawn("pgrep", ["-f", "sleep 30$"]).on("exit", (code) => ok(code)))) == 1);

console.log("-- a call that outlasts MOTE_STOP_MS");
back = await start({ MOTE_STOP_MS: "400" });
const long = call("slow", ["31"]).then((r) => "answered " + r.status, () => "dropped");
await sleep(300);
const asked = Date.now();
back.child.kill("SIGTERM");
ended = await back.ended;
say("it waited about that long, then went", ended.at - asked >= 350 && ended.at - asked < 2500);
say("exit code", ended.code);
say("the call", await long);
say("`server stop` still ran", count(read("stops.txt"), "stopped"));

console.log("-- SIGINT, with nothing under way");
back = await start();
back.child.kill("SIGINT");
ended = await back.ended;
say("exit code", ended.code);
