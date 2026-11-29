// The back end of tests/server_log/app.mote, started here several times with its standard
// output read: a secret in the log, the levels, the form under `mote dev`, who is asking,
// and what a hostile caller cannot write into the log or into the answer's headers.
//
//   node server_log.real.mjs <the built folder> <a folder for data>
import { spawn } from "node:child_process";
import { rmSync, readFileSync } from "node:fs";
import net from "node:net";
import http from "node:http";

const [dist, data] = process.argv.slice(2);
const port = 5961;
const base = `http://localhost:${port}`;
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SECRET = 'example-key-"quoted"-0123456789';

// The back end, with these settings; `stop()` gives everything it wrote.
const start = async (env) => {
  rmSync(data, { recursive: true, force: true });
  const child = spawn("bun", ["server/main.js", "--port", String(port)], { cwd: dist, env: { ...process.env, MOTE_DATA: data, API_KEY: SECRET, SHORT: "12345", ...env } });
  let text = "";
  child.stdout.on("data", (d) => (text += d));
  child.stderr.on("data", (d) => (text += d));
  const ended = new Promise((ok) => child.on("exit", ok));
  for (let i = 0; i < 100; i++) {
    if (await fetch(`${base}/healthz`).then((r) => r.ok, () => false)) break;
    await sleep(50);
  }
  return {
    stop: async () => {
      await sleep(150);
      child.kill("SIGTERM");
      await ended;
      return text;
    },
  };
};
const call = (fn, args = [], headers = {}) => fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers });
const parsed = (text) =>
  text
    .split("\n")
    .filter((l) => l)
    .map((l) => {
      try {
        return JSON.parse(l);
      } catch {
        return { notJson: l };
      }
    });

console.log("-- a secret the program logs");
let back = await start({});
await call("leak");
let text = await back.stop();
let lines = parsed(text);
const warned = lines.find((l) => l.level == "warn");
say("the line", `${warned.msg} ${JSON.stringify(warned.fields)}`);
say("the secret is nowhere in what was written", !text.includes(SECRET) && !text.includes("0123456789"));
say("a value of fewer than 6 characters is left as it is", warned.fields.short);
say("every line is still JSON", lines.every((l) => !l.notJson));

console.log("-- the levels");
for (const level of ["debug", "info", "warn", "error", "off", "nonsense"]) {
  back = await start({ MOTE_LOG: level });
  await call("hello", ["ada"]);
  await call("leak");
  await call("breaks");
  lines = parsed(await back.stop());
  const count = (l) => lines.filter((x) => x.level == l).length;
  say(`MOTE_LOG=${level}`, `debug ${count("debug")}, info ${count("info")}, warn ${count("warn")}, error ${count("error")}`);
}

console.log("-- who is asking, a route, a call nobody may make, one that is not there");
back = await start({});
const up = await call("auth.signUp", ["ada@logs.test", "a password of ada"]);
const cookie = up.headers.get("set-cookie").split(";")[0];
const me = (await up.json()).v.id;
await call("mine", [], { cookie });
await call("mine");
await call("nothing.here");
await call("hello", [3]);
const hook = await fetch(`${base}/hook/ada`, { headers: { "x-mote-call": "from-a-service-0001" } });
say("a route answers with the id it was sent", hook.headers.get("x-mote-call"));
lines = parsed(await back.stop());
const of = (name) => lines.filter((l) => l.msg == "call" && l.call == name).map((l) => `${l.status}${l.user ? " user=" + (l.user == me ? "<ada>" : l.user) : ""}`);
say("mine, signed in and not", of("mine"));
say("the program's own line there has the user too", lines.find((l) => l.msg == "for someone")?.user == me);
say("a call that is not there", of("nothing.here"));
say("arguments of the wrong type", of("hello"));
const hooked = lines.filter((l) => l.route);
say("the route's lines", hooked.map((l) => `${l.msg} route=${l.route}${l.status ? " status=" + l.status + " code=" + l.code : ""} id=${l.id}`));

console.log("-- what a caller cannot write");
back = await start({});
// (fetch refuses a line end in a header, so these are written on the socket as they are.)
const raw = (head) =>
  new Promise((ok) => {
    const s = net.connect(port, "localhost", () => s.write(head));
    let got = "";
    s.on("data", (d) => (got += d));
    s.on("end", () => ok(got));
    s.on("error", () => ok(got));
    setTimeout(() => {
      s.destroy();
      ok(got);
    }, 600);
  });
const post = (id, name = "hello") => `POST /rpc/${name} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nx-mote-call: ${id}\r\nContent-Length: 7\r\nConnection: close\r\n\r\n["ada"]`;
const idOf = (answer) => (answer.match(/x-mote-call: ([^\r\n]*)/i) ?? [])[1];
const tries = {
  "a quote and a brace": 'a","level":"error","msg":"forged',
  "a line end folded into the header": "abcdefgh\r\n forged-line: 1",
  "a second header": "abcdefgh\r\nx-forged: yes",
  "ten thousand letters": "a".repeat(10000),
  "too short": "abc",
  "letters outside the shape": "id with spaces!",
};
for (const [what, id] of Object.entries(tries)) {
  const answer = await raw(post(id));
  const got = idOf(answer);
  say(what, answer ? `answered ${answer.split(" ")[1]}, with ${got == id ? "the id as sent" : /^[0-9a-f]{24}$/.test(got ?? "") ? "an id of the back end's own" : got === undefined ? "no id" : id.startsWith(got + "\r\n") ? "what stood before the line end, " + got : "something else: " + got}; forged header in the answer: ${/x-forged|forged-line/i.test(answer)}` : "the line was closed");
}
const good = await raw(post("ok_ID-0123456789"));
say("an id of the right shape is kept", idOf(good));
// A call's name is the caller's to write too.
await raw(post("abcdefgh12", encodeURIComponent('x","level":"error","msg":"forged\n{"msg":"forged"}')));
text = await back.stop();
lines = parsed(text);
say("every line of the log is still one line of JSON", lines.every((l) => !l.notJson));
say("no line was forged", !lines.some((l) => l.msg == "forged" || (l.level == "error" && l.msg != "fault")));
say("the ids the log has", [...new Set(lines.filter((l) => l.msg == "call").map((l) => (/^[0-9a-f]{24}$/.test(l.id) ? "<its own>" : l.id)))]);

console.log("-- /healthz and /readyz");
back = await start({});
for (const path of ["/healthz", "/readyz", "/healthz?verbose=1", "/readyz/"]) {
  const r = await fetch(base + path);
  say(path, `${r.status} ${JSON.stringify(await r.text())} ${r.headers.get("content-type")} cache-control=${r.headers.get("cache-control")}`);
}
const posted = await fetch(base + "/healthz", { method: "POST", body: "x" });
say("POST /healthz", `${posted.status} ${JSON.stringify(await posted.text())}`);
await back.stop();

console.log("-- a request to another machine has a limit (MOTE_NET_TIMEOUT=300 here; 30 s unset)");
// Another machine, on 5964: one address never answers, one answers late, one begins at once and takes its time.
const upstream = http
  .createServer((req, res) => {
    if (req.url == "/late") setTimeout(() => res.end("late but whole"), 600);
    else if (req.url == "/drip") {
      res.writeHead(200, { "content-type": "text/plain" });
      res.write("a,");
      setTimeout(() => res.write("b,"), 350);
      setTimeout(() => res.end("c"), 700);
    }
  })
  .listen(5964);
back = await start({ MOTE_NET_TIMEOUT: "300" });
const reach = async (path, how) => {
  const began = Date.now();
  const r = await (await call("reach", [`http://localhost:5964${path}`, how])).json();
  return `${r.v ?? "failed: " + r.e} (${Date.now() - began < 1500 ? "soon" : "after a long while"})`;
};
say("net.text, an address that never answers", await reach("/never", "get"));
say("net.send, the same", await reach("/never", "send"));
say("net.stream, the same", await reach("/never", "stream"));
say("with `timeout: 150` of its own", await reach("/never", "own"));
say("net.text, an answer that comes after 600 ms", await reach("/late", "get"));
say("the same with `timeout: 0`: no limit", await reach("/late", "none"));
say("net.send, an answer that begins at once and ends after 700 ms", await reach("/drip", "send"));
say("net.stream of it: the limit is on its beginning", await reach("/drip", "stream"));
await back.stop();
upstream.closeAllConnections();
upstream.close();
say("the build's .env.example names the setting", /^# MOTE_NET_TIMEOUT=30000$/m.test(readFileSync(`${dist}/.env.example`, "utf8")));

console.log("-- under `mote dev` the same lines, for a person");
back = await start({ MOTE_DEV: "1" });
await call("hello", ["ada"], { "x-mote-call": "dev-call-0001" });
await call("leak", [], { "x-mote-call": "dev-call-0002" });
const broke = await call("breaks", [], { "x-mote-call": "dev-call-0003" });
say("the page is told why, as before", (await broke.json()).e);
text = await back.stop();
for (const line of text.split("\n").filter((l) => /dev-call-000[12]/.test(l))) console.log("  " + line.replace(/^\d\d:\d\d:\d\d/, "HH:MM:SS").replace(/ms=\d+/, "ms=N"));
say("a fault's line is followed by its stack, indented", /fault .*id=dev-call-0003.*\n  TypeError.*\n\s+at breaks \(app\.mote:\d+:\d+\)/.test(text));
say("none of it is JSON, and the secret is still not there", !text.split("\n").some((l) => l.startsWith("{")) && !text.includes(SECRET));
