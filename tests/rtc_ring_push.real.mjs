// The back end of tests/rtc_ring_push/app.mote, asked directly: a ring pushed to the devices of
// someone with no open line, what each device reads of it (opened with the device's own key,
// as a browser would, RFC 8291), the ring declined from a device, missed, answered on a line,
// and ended by the caller leaving; who is never pushed to (no device, or not admitted).
//
//   node rtc_ring_push.real.mjs
//
// 8270 is the back end (started with MOTE_PUSH_ALLOW=::1 and MOTE_RING_TIME=2). 8272 is a push
// service of the test's own.
import http from "node:http";

const base = "http://localhost:8270";
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const person = () => {
  const p = {
    cookie: "",
    id: "",
    async call(fn, args = []) {
      const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: p.cookie ? { cookie: p.cookie, origin: base } : {} });
      const set = r.headers.get("set-cookie");
      if (set) p.cookie = set.split(";")[0];
      const answer = await r.json();
      return r.status == 200 ? answer.v ?? "done" : `${r.status} ${answer.e ?? answer.why}`;
    },
    async join(name) {
      p.id = (await p.call("auth.signUp", [`${name}@example.com`, "a long password"])).id;
      return p;
    },
  };
  return p;
};

// ---- The push service, and the devices it stands for.
const b64u = (b) => Buffer.from(b).toString("base64url");
const cat = (...a) => new Uint8Array(a.flatMap((x) => [...x]));
const hkdf = async (salt, ikm, info, len) =>
  new Uint8Array(await crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt, info }, await crypto.subtle.importKey("raw", ikm, "HKDF", false, ["deriveBits"]), len * 8));
const made = new Map();
const device = async (name) => {
  const pair = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, ["deriveBits"]);
  const pub = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
  const auth = crypto.getRandomValues(new Uint8Array(16));
  made.set(name, { pair, pub, auth });
  return { endpoint: `http://[::1]:8272/push/${name}`, keys: { p256dh: b64u(pub), auth: b64u(auth) } };
};
const opened = async (name, raw) => {
  const { pair, pub, auth } = made.get(name);
  const body = new Uint8Array(raw);
  const salt = body.slice(0, 16), keyLen = body[20], theirs = body.slice(21, 21 + keyLen), sealed = body.slice(21 + keyLen);
  const shared = new Uint8Array(await crypto.subtle.deriveBits({ name: "ECDH", public: await crypto.subtle.importKey("raw", theirs, { name: "ECDH", namedCurve: "P-256" }, false, []) }, pair.privateKey, 256));
  const enc = new TextEncoder();
  const ikm = await hkdf(auth, shared, cat(enc.encode("WebPush: info\0"), pub, theirs), 32);
  const key = await hkdf(salt, ikm, enc.encode("Content-Encoding: aes128gcm\0"), 16);
  const nonce = await hkdf(salt, ikm, enc.encode("Content-Encoding: nonce\0"), 12);
  const plain = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: nonce }, await crypto.subtle.importKey("raw", key, "AES-GCM", false, ["decrypt"]), sealed));
  return JSON.parse(new TextDecoder().decode(plain.slice(0, plain.length - 1)));
};
let pushed = [];
let plainSeen = false;
const server = http
  .createServer((req, res) => {
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", async () => {
      const name = req.url.split("/")[2];
      const raw = Buffer.concat(chunks);
      // (What the push service is handed is sealed: none of the ring's words are in it.)
      if (raw.includes("Ada") || raw.includes("den")) plainSeen = true;
      try {
        pushed.push({ to: name, ...(await opened(name, raw)) });
      } catch (e) {
        pushed.push({ to: name, unreadable: String(e?.message ?? e) });
      }
      res.writeHead(201).end();
    });
  })
  .listen(8272, "::1");
await sleep(200);
let ringId = "";
// What reached the push service since last asked, each as its device read it.
const reached = async () => {
  await sleep(400);
  const got = pushed.sort((a, b) => a.to.localeCompare(b.to)).map((p) => {
    if (!p.ring) return `${p.to}: ${JSON.stringify(p)}`;
    const r = { ...p.ring };
    r.id = r.id == ringId ? "<the ring>" : typeof r.id;
    if (r.at) r.at = typeof r.at;
    if (r.from) r.from = r.from == ada.id ? "<ada>" : r.from;
    return `${p.to}: ${JSON.stringify(Object.fromEntries(Object.entries(r).sort()))}`;
  });
  pushed = [];
  return got.length ? got.join(" | ") : "nothing";
};
// An open line, as a page has one.
const line = (who) => {
  const heard = [];
  const ws = new WebSocket("ws://localhost:8270/live", { headers: { cookie: who.cookie, origin: base } });
  ws.onmessage = (m) => heard.push(JSON.parse(m.data));
  const send = (m) => ws.send(JSON.stringify({ t: "rtc", ...m }));
  return {
    ws,
    send,
    // Where each ring stands, as the one who rang is told.
    rung: () =>
      heard
        .splice(0)
        .filter((m) => m.t == "rtc" && m.o == "rung")
        .map((m) => {
          ringId = m.id;
          return `${m.u == bob.id ? "bob" : m.u == carol.id ? "carol" : m.u == dan.id ? "dan" : m.u} ${m.s}`;
        })
        .join(", "),
    take: () => heard.splice(0),
  };
};

const ada = await person().join("ada");
const bob = await person().join("bob");
const carol = await person().join("carol");
const dan = await person().join("dan");
const nobody = person();
await bob.call("notify.register", [await device("bob-desk"), "desk"]);
await bob.call("notify.register", [await device("bob-phone"), "phone"]);
await dan.call("notify.register", [await device("dan-phone"), "phone"]);
// (carol has no device.)

const adaLine = line(ada);
await sleep(300);
adaLine.send({ o: "join", r: "den", id: "adaline00001", n: "Ada", m: {} });
await sleep(300);
say("ada is in the room", adaLine.take().some((m) => m.o == "in"));

console.log("-- a ring to people with no open line");
adaLine.send({ o: "ring", r: "den", to: [bob.id, carol.id, dan.id], url: "/#/call/den" });
await sleep(600);
say("where it stands", adaLine.rung());
say("pushed", await reached());
say("the push service saw none of it in the clear", !plainSeen);

console.log("-- turned down from a device");
say("by nobody signed in", await nobody.call("rtc.decline", [ringId]));
say("by carol, whom it did not ring", await carol.call("rtc.decline", [ringId]));
say("by dan, whom it did not reach", await dan.call("rtc.decline", [ringId]));
await sleep(200);
say("still", adaLine.rung() || "ringing");
say("pushed", await reached());
say("by bob", await bob.call("rtc.decline", [ringId]));
await sleep(300);
say("where it stands", adaLine.rung());
say("pushed (his notifications are closed)", await reached());
say("again, once it is over", await bob.call("rtc.decline", [ringId]));
say("pushed", await reached());

console.log("-- missed (MOTE_RING_TIME=2)");
adaLine.send({ o: "ring", r: "den", to: [bob.id] });
await sleep(400);
say("rung", adaLine.rung());
say("pushed, with the app's start as where Answer opens it", await reached());
await sleep(2200);
say("then", adaLine.rung());
say("pushed", await reached());

console.log("-- answered on an open line he opened after it rang");
adaLine.send({ o: "ring", r: "den", to: [bob.id], url: "https://elsewhere.example/x" });
await sleep(400);
say("rung", adaLine.rung());
say("pushed (an address elsewhere is not where Answer goes)", await reached());
const bobLine = line(bob);
await sleep(300);
bobLine.send({ o: "join", r: "den", id: "bobline00001", n: "Bob", m: {} });
await sleep(400);
say("where it stands", adaLine.rung());
say("pushed (closed on his devices)", await reached());
bobLine.send({ o: "leave", r: "den" });

console.log("-- the caller leaves before anyone answers");
adaLine.send({ o: "ring", r: "den", to: [bob.id] });
await sleep(400);
adaLine.rung();
await reached();
adaLine.send({ o: "leave", r: "den" });
await sleep(300);
say("pushed", await reached());

adaLine.ws.close();
bobLine.ws.close();
server.close();
process.exit(0);
