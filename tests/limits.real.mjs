// tests/limits/app.mote, two ways (bun tests/limits.real.mjs <port A> <port B> <log of A>):
// A as it comes; B behind one proxy (MOTE_PROXY=1), with MOTE_ORIGINS, MOTE_AUTH_LIMIT=3, MOTE_FRAME.
import { readFileSync } from "node:fs";
const [portA, portB, logA] = process.argv.slice(2);
const out = [];
const say = (what, got) => out.push(`${what}: ${got}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function person(port) {
  const jar = new Map();
  const cookie = () => [...jar].map(([k, v]) => `${k}=${v}`).join("; ");
  const call = async (name, args = [], headers = {}) => {
    const r = await fetch(`http://localhost:${port}/rpc/${name}`, { method: "POST", headers: { "content-type": "application/json", cookie: cookie(), ...headers }, body: JSON.stringify(args) });
    for (const c of r.headers.getSetCookie()) {
      const [k, v] = c.split(";")[0].split("=");
      if (v) jar.set(k, v);
      else jar.delete(k);
    }
    const j = await r.json().catch(() => null);
    call.last = j;
    const after = r.headers.get("retry-after");
    // (How long is left of a minute is not what is tested: that there is a wait, and that the header says the same.)
    const wait = j?.d?.retryAfter;
    return `${r.status} ${(j?.e ?? JSON.stringify(j?.v)).replace(/wait \d+ seconds/, "wait N seconds")}` + (j?.k ? ` kind=${j.k}` : "") + (wait ? ` retryAfter is a number of seconds: ${wait > 0 && wait <= 60}, the header says the same: ${after == String(wait)}` : "");
  };
  call.cookie = cookie;
  return call;
}
const times = async (n, f) => {
  const all = [];
  for (let i = 0; i < n; i++) all.push((await f(i)).slice(0, 3));
  return all.join(" ");
};

// ---- A
const anon = person(portA), ada = person(portA), bo = person(portA);
await ada("auth.signUp", ["ada@gate.test", "password1"]);
await bo("auth.signUp", ["bo@gate.test", "password1"]);

out.push("-- limit 3 per minute, by who is signed in, else by address");
say("nobody, four times", await times(4, () => anon("search", ["oak"])));
say("the fourth", await anon("search", ["oak"]));
say("another address claimed in a header nobody was told to read (no MOTE_PROXY)", await anon("search", ["oak"], { "x-forwarded-for": "203.0.113.9" }));
say("and in the other headers a proxy might write", (await anon("search", ["oak"], { forwarded: "for=203.0.113.9", "x-real-ip": "203.0.113.9", "cf-connecting-ip": "203.0.113.9" })).slice(0, 3));
say("ada, signed in, has a bucket of her own", await times(4, () => ada("search", ["oak"])));
say("bo's is another", (await bo("search", ["oak"])).slice(0, 3));
out.push("-- limit 2 per minute by me");
say("ada", await times(3, () => ada("mine")));
say("bo", await times(3, () => bo("mine")));
out.push("-- limit 2 per minute by a parameter");
say("links to one address, asked by three people", [(await anon("sendLink", ["eve@x.test"])).slice(0, 3), (await ada("sendLink", ["eve@x.test"])).slice(0, 3), (await bo("sendLink", ["eve@x.test"])).slice(0, 3)].join(" "));
say("to another address", (await anon("sendLink", ["dan@x.test"])).slice(0, 3));
out.push("-- limit 2 per minute by ip: signed in or not, one address is one bucket");
say("ada, bo, nobody", [(await ada("perAddress")).slice(0, 3), (await bo("perAddress")).slice(0, 3), (await anon("perAddress")).slice(0, 3)].join(" "));
out.push("-- a route's limit, by a part of its path");
const hook = async (token) => {
  const r = await fetch(`http://localhost:${portA}/hooks/${token}`, { method: "POST", body: "{}" });
  const j = await r.json();
  return `${r.status}${r.headers.get("retry-after") ? " retry-after is set, " + JSON.stringify(Object.keys(j)) : ""}`;
};
say("one token, three times", [await hook("t1"), await hook("t1"), await hook("t1")].join(" · "));
say("another token", await hook("t2"));

out.push("-- signing in is limited with nothing written: 10 tries a minute for one email, 30 from one address");
say("ten wrong passwords for ada", await times(10, () => anon("auth.signIn", ["ada@gate.test", "wrong-password"])));
say("the eleventh, with the right one", await anon("auth.signIn", ["ada@gate.test", "password1"]));
say("bo signs in from the same address", (await anon("auth.signIn", ["bo@gate.test", "password1"])).slice(0, 3));
await anon("auth.signOut");
// (Twelve tries so far from this address; eighteen more, each for an email of its own, are the thirty.)
say("eighteen more, each for another email, answered 422", (await times(18, (i) => anon("auth.signIn", [`nobody${i}@gate.test`, "wrong-password"]))).split(" ").filter((x) => x == "422").length);
say("the thirty-first try from this address", (await anon("auth.signIn", ["new@gate.test", "wrong-password"])).slice(0, 3));
say("signing up is counted apart", (await anon("auth.signUp", ["cy@gate.test", "password1"])).slice(0, 3));
await sleep(50);
const lines = readFileSync(logA, "utf8").split("\n").filter((l) => l).map((l) => JSON.parse(l));
const failed = lines.filter((l) => l.msg == "sign-in failed");
say("the log: failed sign-ins at warn, the email in part", `${failed.length} lines, ${failed[0]?.level}, ${failed[0]?.email}, address is there: ${!!failed[0]?.address}`);
say("the log: tries refused", `${lines.filter((l) => l.msg == "auth limited").length} lines, ${lines.find((l) => l.msg == "auth limited")?.email}`);
say("the log: a call made too often", lines.filter((l) => l.msg == "call" && l.status == "limited").length > 5);

out.push("-- the open line's bounds (MOTE_LIVE_SUBS=3, MOTE_LIVE_RATE=20, MOTE_LIVE_MESSAGE=2000, MOTE_LIVE_SOCKETS=3)");
const open = (port, headers = {}) =>
  new Promise((ok) => {
    const ws = new WebSocket(`ws://localhost:${port}/live`, { headers });
    const got = [];
    ws.onmessage = (m) => got.push(JSON.parse(m.data));
    ws.onopen = () => ok({ ws, got, closed: new Promise((done) => (ws.onclose = (e) => done(e.code))) });
    ws.onerror = () => ok(null);
    setTimeout(() => ok(null), 2000);
  });
let a = await open(portA);
for (let i = 1; i <= 4; i++) a.ws.send(JSON.stringify({ t: "sub", id: i, n: "clock", a: [i] }));
await sleep(150);
say("four values asked for on one line", a.got.map((m) => (m.t == "val" ? `val ${m.v}` : `${m.t} ${m.e} (${m.k})`)).join(" · "));
a.ws.send(JSON.stringify({ t: "unsub", id: 1 }));
a.ws.send(JSON.stringify({ t: "sub", id: 4, n: "clock", a: [4] }));
await sleep(100);
say("one let go, the fourth asked again", a.got.at(-1).t + " " + a.got.at(-1).v);
for (let i = 0; i < 400; i++) a.ws.send(JSON.stringify({ t: "unsub", id: 99 }));
say("four hundred messages in one moment (twenty a second, two hundred at once): the line is closed with", await Promise.race([a.closed, sleep(1500).then(() => "nothing")]));
let b = await open(portA);
b.ws.send(JSON.stringify({ t: "sub", id: 1, n: "clock", a: [1], pad: "x".repeat(3000) }));
say("one message of 3000 bytes: the line is closed with", await Promise.race([b.closed, sleep(1500).then(() => "nothing")]));
await sleep(100);
const held = [await open(portA), await open(portA), await open(portA)];
say("three lines from one address", held.every((h) => h));
say("a fourth", (await open(portA)) ? "opened" : "refused");
held[0].ws.close();
await sleep(100);
const again = await open(portA);
say("one closed, then another", again ? "opened" : "refused");
for (const h of [...held, again]) h?.ws.close();
await sleep(50);
const closed = readFileSync(logA, "utf8").split("\n").filter((l) => l.includes('"line closed"')).map((l) => JSON.parse(l));
say("the log: each line closed, at warn", closed.map((l) => `${l.level} ${l.reason} (${l.code})`).join(" · "));

out.push("-- the origin check");
const from = (origin) => ({ origin });
say("ada's cookie, from the app's own origin", (await ada("search", ["x"], from(`http://localhost:${portA}`))).slice(0, 3) != "403");
say("ada's cookie, from another site", await ada("perAddress", [], from("https://evil.example")));
say("ada's cookie, from another port of this host", (await ada("perAddress", [], from(`http://localhost:1`))).slice(0, 3));
say("ada's cookie, an origin of `null`", (await ada("perAddress", [], from("null"))).slice(0, 3));
say("no cookie, from another site: nothing rides on it", (await person(portA)("sendLink", ["z@x.test"], from("https://evil.example"))).slice(0, 3));
say("no Origin at all (not a browser's page)", (await ada("sendLink", ["y@x.test"])).slice(0, 3));
say("the line, from another site", (await open(portA, { origin: "https://evil.example", cookie: ada.cookie() })) ? "opened" : "refused");
say("the line, from the app's own origin", (await open(portA, { origin: `http://localhost:${portA}`, cookie: ada.cookie() })) ? "opened" : "refused");
const upload = async (origin) => (await fetch(`http://localhost:${portA}/file?name=a.txt`, { method: "POST", headers: { cookie: ada.cookie(), ...(origin ? { origin } : {}) }, body: "hello" })).status;
say("a file sent from another site, and from the app's own", `${await upload("https://evil.example")} ${await upload(`http://localhost:${portA}`)}`);
await sleep(50);
const refused = readFileSync(logA, "utf8").split("\n").filter((l) => l.includes("own pages only") || l.includes('"line refused"')).length;
say("the log says nothing of them at info", refused == 0);

out.push("-- the page is not shown in another site's frame");
const page = await fetch(`http://localhost:${portA}/`);
say("content-security-policy", page.headers.get("content-security-policy"));
say("a file beside it carries none", (await fetch(`http://localhost:${portA}/manifest.webmanifest`)).headers.get("content-security-policy"));

out.push("-- a secret: used, and never written");
await ada("auth.signIn", ["ada@gate.test", "password1"]);
say("pay", (await ada("pay", [3])).replace(/"[0-9a-f]{8}"/, "a signature"));
await sleep(50);
const text = readFileSync(logA, "utf8");
const paid = text.split("\n").filter((l) => l.includes('"paying"') || l.includes("the key is")).map((l) => JSON.parse(l));
say("the log", paid.map((l) => `${l.msg} ${JSON.stringify(l.fields ?? "")}`).join(" · "));
say("the secret is nowhere in the log, and the setting read with `env` is", `${!text.includes("example-key-0123456789")} ${text.includes("https://gate.example.com")}`);

// ---- B: behind one proxy
out.push("-- behind one proxy (MOTE_PROXY=1): the address is what the proxy wrote, last in the header");
const via = (ip) => ({ "x-forwarded-for": ip });
const b1 = person(portB);
say("one visitor, three times", await times(3, () => b1("perAddress", [], via("198.51.100.7"))));
say("another visitor", (await b1("perAddress", [], via("198.51.100.8"))).slice(0, 3));
say("the first, claiming an address of their own before the proxy's", (await b1("perAddress", [], via("10.0.0.1, 198.51.100.7"))).slice(0, 3));
say("and many", (await b1("perAddress", [], via("1.1.1.1, 2.2.2.2, 3.3.3.3,198.51.100.7"))).slice(0, 3));
out.push("-- MOTE_AUTH_LIMIT=3, MOTE_ORIGINS, MOTE_FRAME");
say("four tries for one email", await times(4, () => b1("auth.signIn", ["ada@gate.test", "wrong-password"], via("198.51.100.20"))));
const dee = person(portB);
await dee("auth.signUp", ["dee@gate.test", "password1"], via("198.51.100.30"));
say("dee's cookie, from an origin the setting lists", (await dee("sendLink", ["q@x.test"], { origin: "https://partner.example", ...via("198.51.100.30") })).slice(0, 3));
say("from one it does not", (await dee("sendLink", ["q@x.test"], { origin: "https://evil.example", ...via("198.51.100.30") })).slice(0, 3));
say("content-security-policy", (await fetch(`http://localhost:${portB}/`)).headers.get("content-security-policy"));
console.log(out.join("\n"));
process.exit(0);
