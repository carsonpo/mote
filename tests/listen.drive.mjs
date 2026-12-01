// Drives tests/listen/app.mote (a program with only `server listen` blocks) as its clients
// would: lines, a line too long, a client that says nothing, one that leaves mid-line, many at
// once, a limit, STARTTLS, a body as a stream, a certificate replaced, and the back end's stop.
//
// node listen.drive.mjs <lines port> <secure port> <counted port> <folder of the certificates> <client's address>
// MOTE_SERVER_PID: the back end, stopped at the end.
import net from "node:net";
import tls from "node:tls";
import fs from "node:fs";
import { execFileSync } from "node:child_process";

const [LINES, SECURE, COUNTED] = process.argv.slice(2, 5).map(Number);
// (A port of the driver's own, the one after the counted listener's: a relay that counts.)
const RELAY = COUNTED + 3;
const dir = process.argv[5];
const clientAt = process.argv[6];
const pid = Number(process.env.MOTE_SERVER_PID);
const ca = () => fs.readFileSync(`${dir}/ca.pem`, "utf8");

// A connection whose lines are waited for one at a time.
function wrap(sock) {
  let buf = "";
  let waiters = [];
  let closed = false;
  const wake = () => waiters.splice(0).forEach(w => w());
  sock.on("data", d => { buf += d.toString("latin1"); wake(); });
  sock.on("close", () => { closed = true; wake(); });
  sock.on("error", () => {});
  const me = {
    sock,
    get closed() { return closed; },
    async line(ms = 4000) {
      const until = Date.now() + ms;
      while (!buf.includes("\n")) {
        if (closed) return null;
        const left = until - Date.now();
        if (left <= 0) return "(nothing)";
        await new Promise(ok => { waiters.push(ok); setTimeout(ok, left); });
      }
      const at = buf.indexOf("\n");
      const out = buf.slice(0, at).replace(/\r$/, "");
      buf = buf.slice(at + 1);
      return out;
    },
    async ask(text) { sock.write(text + "\r\n"); return me.line(); },
    async ended(ms = 4000) {
      const until = Date.now() + ms;
      while (!closed && Date.now() < until) await new Promise(ok => { waiters.push(ok); setTimeout(ok, 50); });
      return closed;
    },
    rest() { const r = buf; buf = ""; return r; },
  };
  return me;
}

const plain = (port, host = "127.0.0.1") => new Promise((ok, no) => {
  const s = net.connect(port, host, () => ok(wrap(s)));
  s.once("error", no);
});
const secure = (port, name = "one.test") => new Promise((ok, no) => {
  const s = tls.connect({ port, host: "127.0.0.1", servername: name, ca: ca() }, () => ok(wrap(s)));
  s.once("error", no);
});
const subject = c => c.sock.getPeerCertificate().subject.CN;
const say = (...a) => console.log(...a);

// A self-signed certificate for `name`, written over the listener's files (by a rename, as a
// renewal does). `withKey`: the key written beside it (another's, to make a pair that is wrong).
function certificate(name, into = dir) {
  execFileSync("openssl", ["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
    "-keyout", `${into}/new-key.pem`, "-out", `${into}/new-cert.pem`, "-days", "1", "-subj", `/CN=${name}`,
    "-addext", `subjectAltName=DNS:${name}`], { stdio: "ignore" });
}

say("-- lines");
let c = await plain(LINES);
say(await c.line());
say(await c.ask("WHO"));
say(await c.ask("hello"));
say(await c.ask("x".repeat(100)));
say(await c.ask("after the long one"));
// (A long line sent in pieces, its end long after the cap: let go as it comes.)
c.sock.write("y".repeat(50));
await new Promise(ok => setTimeout(ok, 100));
c.sock.write("y".repeat(50));
await new Promise(ok => setTimeout(ok, 100));
c.sock.write("y".repeat(50) + "\r\nnext\r\n");
say(await c.line());
say(await c.line());
say(await c.ask("QUIT"), "| closed:", await c.ended());

say("-- a client that sends nothing");
c = await plain(LINES);
await c.line();
let began = Date.now();
say(await c.line(5000));
let took = Date.now() - began;
say("closed:", await c.ended(), "| after the timeout (1.5 s):", took >= 1300 && took < 3500 ? "yes" : `no (${took} ms)`);

say("-- a client that leaves mid-line");
c = await plain(LINES);
await c.line();
c.sock.write("half a li");
await new Promise(ok => setTimeout(ok, 100));
c.sock.destroy();
await new Promise(ok => setTimeout(ok, 200));
c = await plain(LINES);
say("the next one:", await c.line(), "|", await c.ask("WHO"));
c.sock.destroy();

say("-- many at once from one address (maxIp=3)");
await new Promise(ok => setTimeout(ok, 200));
const three = [];
for (let i = 0; i < 3; i++) {
  three.push(await plain(LINES));
  say(`${i + 1}:`, await three[i].line());
}
c = await plain(LINES);
say("4:", await c.line(), "| closed:", await c.ended());
three[0].sock.destroy();
await new Promise(ok => setTimeout(ok, 200));
c = await plain(LINES);
say("one left, then another:", await c.line());
c.sock.destroy();
three.slice(1).forEach(t => t.sock.destroy());

say("-- many at once in all (secure: max=2)");
await new Promise(ok => setTimeout(ok, 200));
const two = [await secure(SECURE), await secure(SECURE)];
for (const t of two) say(await t.line());
const third = await new Promise(ok => {
  const s = tls.connect({ port: SECURE, host: "127.0.0.1", servername: "one.test", ca: ca() }, () => ok("greeted"));
  s.on("error", e => ok(`turned away (${e.code === "ECONNRESET" || /socket disconnected|closed/i.test(e.message) ? "closed before its handshake" : e.message})`));
});
say("3:", third);
two.forEach(t => t.sock.destroy());

say("-- a limit (3 an hour from one address)");
for (let i = 0; i < 4; i++) {
  c = await plain(COUNTED);
  say(`${i + 1}:`, await c.line());
  await c.ended();
}

say("-- STARTTLS");
// (A socket of its own, read by hand until TLS: what is sent in the clear after STARTTLS,
// before the handshake, is let go and never answered.)
const raw = net.connect(LINES, "127.0.0.1");
let clear = "";
const hear = d => { clear += d.toString("latin1"); };
raw.on("data", hear);
while (!clear.includes("220 lines ready\r\n")) await new Promise(ok => setTimeout(ok, 20));
clear = "";
raw.write("STARTTLS\r\nWHO\r\n");
while (!clear.includes("\n")) await new Promise(ok => setTimeout(ok, 20));
say(clear.trim());
await new Promise(ok => setTimeout(ok, 100));
say("answered in the clear after it:", clear.trim() === "220 go ahead" ? "nothing" : JSON.stringify(clear));
raw.removeListener("data", hear);
let t = await new Promise((ok, no) => {
  const s = tls.connect({ socket: raw, servername: "one.test", ca: ca() }, () => ok(wrap(s)));
  s.once("error", no);
});
say("in TLS: authorized", t.sock.authorized, "| certificate for", subject(t));
say(await t.ask("PING"));
say(await t.ask("WHO"));

say("-- a body as a stream (5 MB, in TLS)");
const body = Buffer.alloc(5_000_000, 0x61);
t.sock.write("BODY 5000000\r\n");
t.sock.write(body);
say(await t.line(15000));
t.sock.write("PART\r\n");
t.sock.write(Buffer.alloc(1_000_000, 0x62));
t.sock.write("END");
say(await t.line(15000));
// (Nothing read for a while: how much of 60 MB the back end has taken off the network in that
// time, counted by a relay of the driver's own between this client and the port, which passes
// on no more than the other side takes. The rest waits in the client, held back by TCP.)
say(await t.ask("QUIT"));
t.sock.destroy();
let passed = 0;
const relay = net.createServer(from => {
  const to = net.connect(LINES, "127.0.0.1");
  from.on("data", d => { passed += d.length; if (!to.write(d)) from.pause(); });
  to.on("drain", () => from.resume());
  to.on("data", d => from.write(d));
  to.on("close", () => from.destroy());
  from.on("close", () => to.destroy());
  from.on("error", () => {});
  to.on("error", () => {});
}).listen(RELAY, "127.0.0.1");
await new Promise(ok => relay.once("listening", ok));
const viaRelay = net.connect(RELAY, "127.0.0.1");
let clear2 = "";
viaRelay.on("data", d => { clear2 += d; });
while (!clear2.includes("\n")) await new Promise(ok => setTimeout(ok, 20));
viaRelay.write("STARTTLS\r\n");
while (!clear2.includes("go ahead")) await new Promise(ok => setTimeout(ok, 20));
viaRelay.removeAllListeners("data");
t = await new Promise((ok, no) => {
  const s = tls.connect({ socket: viaRelay, servername: "one.test", ca: ca() }, () => ok(wrap(s)));
  s.once("error", no);
});
say(await t.ask("NAP"));
const before = passed;
t.sock.write(Buffer.alloc(60_000_000, 0x63));
await new Promise(ok => setTimeout(ok, 1000));
const taken = passed - before;
say("taken off the network while it napped:", taken < 20_000_000 ? "less than a third of it" : `${Math.round(taken / 1e6)} MB`);
say(await t.line(30000));
say(await t.ask("QUIT"));
t.sock.destroy();
relay.close();

say("-- the other side in Mote (tcp.open, then startTls)");
say(await (await fetch(`${clientAt}/t/starttls`)).text());

say("-- the certificate, replaced");
let a = await secure(SECURE);
say("before:", subject(a), "|", await a.line());
certificate("two.test");
fs.renameSync(`${dir}/new-key.pem`, `${dir}/key.pem`);
fs.renameSync(`${dir}/new-cert.pem`, `${dir}/cert.pem`);
// (The client trusts the new one: it is its own authority, as the first was.)
fs.writeFileSync(`${dir}/ca.pem`, ca() + fs.readFileSync(`${dir}/cert.pem`, "utf8"));
let b = await secure(SECURE, "two.test");
say("a new connection:", subject(b), "|", await b.line());
say("the one open before:", await a.ask("WHO"));
a.sock.destroy();
b.sock.destroy();
// A certificate whose key is not beside it: not taken, the one before kept.
certificate("three.test");
fs.renameSync(`${dir}/new-cert.pem`, `${dir}/cert.pem`);
fs.rmSync(`${dir}/new-key.pem`);
b = await secure(SECURE, "two.test");
say("a pair that is wrong:", subject(b), "is kept");
b.sock.destroy();

say("-- the back end stops");
await new Promise(ok => setTimeout(ok, 300));
c = await plain(LINES);
await c.line();
say(await c.ask("SLOW"));
began = Date.now();
process.kill(pid, "SIGTERM");
say(await c.line(), "| closed:", await c.ended());
let gone = false;
while (Date.now() - began < 8000) {
  try { process.kill(pid, 0); } catch { gone = true; break; }
  await new Promise(ok => setTimeout(ok, 50));
}
say("the back end ended:", gone, "| in less than MOTE_STOP_MS:", Date.now() - began < 3000);
say("a new connection:", await plain(LINES).then(() => "taken", e => e.code));
