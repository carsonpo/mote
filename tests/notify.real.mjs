// The back end of tests/notify/app.mote, asked directly as any program
// could, and mostly by someone hostile: whose devices a notification reaches,
// what a page may learn of them, where a "push service" may be; keyed hashes
// against the RFCs' own examples; the next 02:30 on the nights the clocks
// change; a download's name; a picture kept beside a file.
//
//   node notify.real.mjs <the data folder>
//
// 5817 is the back end. 5818 is a push service of the test's own (the back end
// is started with MOTE_PUSH_ALLOW=::1, so it may be one, over http): it
// opens what it is sent the way a browser would, with the device's own key.
// 5819 is a server nobody outside should reach.
import http from "node:http";
import fs from "node:fs";

const base = "http://localhost:5817";
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => {
  for (const line of [].concat(got)) console.log(`${what}: ${typeof line == "string" ? line : JSON.stringify(line)}`);
};
const person = () => {
  const p = {
    cookie: "",
    id: "",
    async ask(path, options = {}) {
      const headers = { ...(options.headers ?? {}), ...(p.cookie ? { cookie: p.cookie } : {}) };
      return fetch(base + path, { redirect: "manual", ...options, headers });
    },
    async call(fn, args = []) {
      const r = await p.ask(`/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
      const set = r.headers.get("set-cookie");
      if (set) p.cookie = set.split(";")[0];
      const answer = await r.json();
      return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
    },
    async join(name) {
      p.id = (await p.call("auth.signUp", [`${name}@example.test`, "a long password"])).id;
      await p.call("Member.add", [{ name }]);
      return p;
    },
  };
  return p;
};

// ---- The test's push service, and the devices it stands for.
const b64u = (b) => Buffer.from(b).toString("base64url");
const cat = (...a) => new Uint8Array(a.flatMap((x) => [...x]));
const hkdf = async (salt, ikm, info, len) =>
  new Uint8Array(await crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt, info }, await crypto.subtle.importKey("raw", ikm, "HKDF", false, ["deriveBits"]), len * 8));
const made = new Map();
// A device, as a browser makes one: a key pair and a secret of its own, and an address at the push service.
const device = async (name, where = `http://[::1]:5818/push/${name}`) => {
  const pair = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, ["deriveBits"]);
  const pub = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
  const auth = crypto.getRandomValues(new Uint8Array(16));
  made.set(name, { pair, pub, auth });
  return { endpoint: where, keys: { p256dh: b64u(pub), auth: b64u(auth) } };
};
// What a device reads of what its push service was handed (RFC 8291).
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
let inner = 0;
http
  .createServer((req, res) => {
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", async () => {
      const [, kind, name] = req.url.split("/");
      const raw = Buffer.concat(chunks);
      if (kind == "gone") return res.writeHead(410).end();
      if (kind == "inward") return res.writeHead(307, { location: "http://127.0.0.1:5819/secret" }).end();
      try {
        pushed.push({ to: name, bytes: raw.length, vapid: /^vapid t=[^,]+, k=.+$/.test(req.headers.authorization ?? ""), ...(await opened(name, raw)) });
      } catch (e) {
        pushed.push({ to: name, unreadable: String(e?.message ?? e) });
      }
      res.writeHead(201).end();
    });
  })
  .listen(5818, "::1");
http
  .createServer((req, res) => {
    inner += 1;
    res.writeHead(200).end("the back end's own secret");
  })
  .listen(5819, "127.0.0.1");
await sleep(200);
// What reached the push service since last asked: who for, and what each device read.
const reached = async (show = (p) => p.to) => {
  await sleep(350);
  const got = pushed.sort((a, b) => a.to.localeCompare(b.to)).map(show);
  pushed = [];
  return got.length ? got : "nobody";
};

const ada = await person().join("ada");
const bob = await person().join("bob");
const nobody = person();

console.log("-- a device is signed up by whoever is signed in, as theirs and nobody else's");
const adaDesk = await device("ada-desk"), adaPhone = await device("ada-phone"), adaOdd = await device("ada-odd"), bobPhone = await device("bob-phone");
say("nobody signed in", await nobody.call("notify.register", [await device("nobody"), "phone"]));
const deskId = await ada.call("notify.register", [adaDesk, "desk"]);
const phoneId = await ada.call("notify.register", [adaPhone, "phone"]);
say("ada's desk and phone get ids", [deskId, phoneId].map((id) => (/^[0-9a-f]{16}$/.test(id) ? "16 hex" : id)).join(", "));
say("a kind that is neither is a desk", /^[0-9a-f]{16}$/.test(await ada.call("notify.register", [adaOdd, "watch"])));
const bobId = await bob.call("notify.register", [bobPhone, "phone"]);
say("signed up again from the same browser: the same id", (await ada.call("notify.register", [adaDesk, "desk"])) == deskId);
say("a third value (someone else's id) is one too many", await ada.call("notify.register", [await device("x1"), "phone", bob.id]));
say("a subscription that names someone else is still the caller's", /^[0-9a-f]{16}$/.test(await ada.call("notify.register", [{ ...(await device("ada-extra")), user: bob.id, id: bobId, kind: "phone" }, "desk"])));
say("ada's devices, as she is told (never an address or a key)", (await ada.call("notify.devices", [])).map((d) => `${Object.keys(d).join("+")} ${d.kind}`));
say("bob's are his own", (await bob.call("notify.devices", [])).map((d) => `${d.kind} ${d.id == bobId}`));
say("this one is `here`", (await ada.call("notify.devices", [adaPhone.endpoint])).filter((d) => d.here).map((d) => d.kind));
say("asked with bob's address, ada learns nothing of it", (await ada.call("notify.devices", [bobPhone.endpoint])).filter((d) => d.here).length + " here, " + (await ada.call("notify.devices", [bobPhone.endpoint])).length + " devices");
say("asked with bob's id where the address goes", (await ada.call("notify.devices", [bob.id])).length + " devices, all her own");
say("nobody signed in asks", await nobody.call("notify.devices", []));
say("the back end's own code, for the caller (`notify.devices()` in a server fn)", await bob.call("mine", []));
say("there is no call that sends", await ada.call("notify.send", [bob.id, { title: "hi" }]));
say("nor one under the runtime's own name", await ada.call("NTSEND", [bob.id, { title: "hi" }]));

console.log("-- what is not a push service's address is refused when it is given");
const key = await device("probe");
for (const where of ["http://127.0.0.1:5819/x", "https://127.0.0.1:5819/x", "http://localhost:5819/x", "https://10.0.0.5/push", "https://169.254.169.254/latest/meta-data/", "https://[::ffff:127.0.0.1]/x", "https://0x7f.1/x", "https://2130706433/x", "https://user:pass@push.example.com/x", "http://push.example.com/x", "ftp://push.example.com/x", "file:///etc/passwd", "not an address", "https://push.example.com/" + "x".repeat(2100)]) {
  say(where.length > 80 ? where.slice(0, 40) + "… (2100 letters)" : where, await ada.call("notify.register", [{ ...key, endpoint: where }, "desk"]));
}
say("a key that is not a device's", await ada.call("notify.register", [{ endpoint: "https://push.example.com/a", keys: { p256dh: b64u(new Uint8Array(65)), auth: key.keys.auth } }, "desk"]));
say("a secret that is not one", await ada.call("notify.register", [{ endpoint: "https://push.example.com/a", keys: { p256dh: key.keys.p256dh, auth: "c2hvcnQ" } }, "desk"]));
say("no keys at all", await ada.call("notify.register", [{ endpoint: "https://push.example.com/a" }, "desk"]));
say("the inside server was reached", `${inner} times`);

console.log("-- notify.send: every device, the desks, the phones, the ones named");
const line = (who) => {
  const heard = [];
  const ws = new WebSocket("ws://localhost:5817/live", { headers: who.cookie ? { cookie: who.cookie } : {} });
  ws.onmessage = (m) => heard.push(JSON.parse(m.data));
  return { ws, take: () => heard.splice(0).filter((m) => m.t == "ev").map((m) => `${m.n} ${m.v.title}/${m.v.body}${m.v.data ? " data " + JSON.stringify(m.v.data) : ""}${m.v.only ? " only " + JSON.stringify(m.v.only) : ""}`) };
};
const adaLine = line(ada), bobLine = line(bob), nobodyLine = line(nobody);
await sleep(300);
await ada.call("ping", ["a mention", ""]);
say("to all of ada's", await reached());
await ada.call("ping", ["a mention", ""]);
say("what a device reads", await reached((p) => (p.to == "ada-phone" ? `${p.title} / ${p.body} / ${p.url} / id ${typeof p.id} / data ${JSON.stringify(p.data)} / signed ${p.vapid}` : "")).then((all) => [].concat(all).filter(Boolean)));
say("her open page hears each", adaLine.take());
say("bob's hears", bobLine.take().length + " events; a page nobody is signed in on: " + nobodyLine.take().length);
await ada.call("ping", ["for desks", "desk"]);
say("only: \"desk\"", await reached());
await ada.call("ping", ["for phones", "phone"]);
say("only: \"phone\"", await reached());
await ada.call("ping", ["for watches", "watch"]);
say("only: a word that is neither (read as a device's id, and nobody has it)", await reached());
say("her open page is told which, and the page's runtime keeps to it", adaLine.take());
await ada.call("pingThese", [[phoneId], "dm-7"]);
say("only: [her phone's id], with a tag, silent, renotify", await reached((p) => `${p.to} tag ${p.tag} silent ${p.silent} renotify ${p.renotify}`));
await ada.call("pingThese", [[bobId], ""]);
say("only: [bob's device's id], sent by ada to herself", await reached());
await ada.call("pingThese", [[], ""]);
say("only: [] (no device)", await reached());
await ada.call("pingPlain", ["as before"]);
say("two values, as it always was", await reached((p) => `${p.to} ${p.title}/${p.body} data ${JSON.stringify(p.data ?? null)}`));
adaLine.take();
await ada.call("nudge", [bob.id, "lunch?"]);
say("a program's own fn sends to bob", await reached((p) => `${p.to} ${p.title}/${p.body} ${JSON.stringify(p.data)}`));
say("bob's page hears it", bobLine.take());
say("ada's does not", adaLine.take().length + " events");

console.log("-- a line cannot be used to notify anyone");
adaLine.ws.send(JSON.stringify({ t: "ev", n: "notified", v: { id: 1, title: "forged", body: "by ada", url: "/", only: "phone" } }));
adaLine.ws.send(JSON.stringify({ t: "sub", id: 77, n: "notify.devices", a: [] }));
adaLine.ws.send(JSON.stringify({ t: "sub", id: 78, n: "notify.send", a: [bob.id, { title: "forged" }] }));
await sleep(300);
say("an event sent up the line reaches", bobLine.take().length + " of bob's pages, " + nobodyLine.take().length + " of nobody's; pushes: " + (await reached()));

console.log("-- the inbox is each person's own");
const box = await ada.call("notify.inbox", []);
say("ada's newest", `${box[0].title}/${box[0].body} data ${JSON.stringify(box[0].data)} read ${box[0].read}; ${box.length} in all`);
const bobBox = await bob.call("notify.inbox", []);
say("bob's", bobBox.map((n) => `${n.title}/${n.body} ${JSON.stringify(n.data)}`));
await bob.call("notify.read", [box[0].id]);
say("bob marks ada's newest read: hers is", (await ada.call("notify.inbox", []))[0].read ? "read" : "still unread");
say("nobody signed in", await nobody.call("notify.inbox", []));

console.log("-- what does not fit a push");
say("data of 3000 letters", await ada.call("pingBig", [3000]));
say("nothing was sent", await reached());
await ada.call("pingLong", [3000]);
say("a line of 3000 letters (6000 bytes): each device is sent", await reached((p) => `${p.to} ${p.bytes < 4096 ? "under 4096 bytes" : p.bytes + " bytes"}, the line cut to ${p.body.length} letters, data ${JSON.stringify(p.data)}`));
say("and the inbox keeps it whole", (await ada.call("notify.inbox", []))[0].body.length + " letters");

console.log("-- a device that is gone, an address that points inward, a person with too many");
const carol = await person().join("carol");
await carol.call("notify.register", [await device("carol-gone", "http://[::1]:5818/gone/carol-gone"), "desk"]);
await carol.call("notify.register", [await device("carol-inward", "http://[::1]:5818/inward/carol-inward"), "desk"]);
await carol.call("notify.register", [await device("carol-named", "https://localhost:5819/push"), "desk"]);
await carol.call("notify.register", [await device("carol-ok"), "phone"]);
say("carol has", (await carol.call("notify.devices", [])).length + " devices");
await carol.call("pingPlain", ["first"]);
say("reached", await reached());
say("the push service's 410 and the name that is this machine are forgotten; the one that answered 307 is kept", (await carol.call("notify.devices", [])).length + " devices");
say("the inside server was reached", `${inner} times`);
for (let i = 0; i < 25; i++) await carol.call("notify.register", [await device(`carol-${i}`), "desk"]);
say("after 25 more", (await carol.call("notify.devices", [])).length + " devices (the newest are kept)");
await carol.call("pingPlain", ["second"]);
const many = await reached();
say("a notification goes to", `${many.length} devices, the newest among them: ${many.includes("carol-24")}, the oldest: ${many.includes("carol-0")}`);

console.log("-- signing a device off");
say("ada, with bob's address", await ada.call("notify.forget", [bobPhone.endpoint]));
say("bob still has", (await bob.call("notify.devices", [])).length + " device");
say("bob, with his own", await bob.call("notify.forget", [bobPhone.endpoint]));
say("bob now has", (await bob.call("notify.devices", [])).length + " devices");
say("the same browser, signed in as bob, signs ada's phone up: it is his", /^[0-9a-f]{16}$/.test(await bob.call("notify.register", [adaPhone, "phone"])) && (await bob.call("notify.devices", [])).length + " of bob's, " + (await ada.call("notify.devices", [])).filter((d) => d.kind == "phone").length + " phones of ada's");
await ada.call("ping", ["after", "phone"]);
say("ada's phones are now", await reached());

console.log("-- crypto.hmac against RFC 4231 (and RFC 2202 for SHA-1)");
const rfc = [
  ["case 1", "0b".repeat(20), Buffer.from("Hi There").toString("hex"), { sha256: "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7", sha512: "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cdedaa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854", sha384: "afd03944d84895626b0825f4ab46907f15f9dadbe4101ec682aa034c7cebc59cfaea9ea9076ede7f4af152e8b2fa9cb6", sha1: "b617318655057264e28bc0b6fb378c8ef146be00" }],
  ["case 2", Buffer.from("Jefe").toString("hex"), Buffer.from("what do ya want for nothing?").toString("hex"), { sha256: "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843", sha512: "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737", sha1: "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79" }],
  ["case 3", "aa".repeat(20), "dd".repeat(50), { sha256: "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe" }],
  ["case 4", "0102030405060708090a0b0c0d0e0f10111213141516171819", "cd".repeat(50), { sha256: "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b" }],
  ["case 6 (a key longer than a block)", "aa".repeat(131), Buffer.from("Test Using Larger Than Block-Size Key - Hash Key First").toString("hex"), { sha256: "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54" }],
  ["case 7", "aa".repeat(131), Buffer.from("This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.").toString("hex"), { sha256: "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2" }],
];
for (const [name, k, d, wants] of rfc) {
  for (const [kind, want] of Object.entries(wants)) {
    const got = await ada.call("macOf", [k, d, kind]);
    say(`${name}, ${kind}`, got == want ? `${got.slice(0, 16)}… as the RFC has it` : `WRONG: ${got}`);
  }
}
say("a key and a text as texts (case 2 again)", await ada.call("mac", ["Jefe", "what do ya want for nothing?", "sha256"]));
say("with no hash named: SHA-256", (await ada.call("macPlain", ["Jefe", "what do ya want for nothing?"])) == rfc[1][3].sha256);
say("a key of no letters", (await ada.call("mac", ["", "", "sha256"])) == "b613679a0814d9ec772f95d778c35fc5ff1697c493715653c6c712144292c5ad");
say("a hash there is not", await ada.call("mac", ["k", "d", "md5"]));

console.log("-- crypto.hash, crypto.crc32, crypto.equal");
say("sha1 of abc", await ada.call("digest", ["abc", "sha1"]));
say("sha256 of abc", await ada.call("digest", ["abc", "sha256"]));
say("sha512 of abc", (await ada.call("digest", ["abc", "sha512"])).slice(0, 32) + "…");
say("a hash there is not", await ada.call("digest", ["abc", "md5"]));
for (const text of ["123456789", "", "The quick brown fox jumps over the lazy dog"]) say(`crc32 of ${JSON.stringify(text)}`, (await ada.call("crc", [text])).toString(16).padStart(8, "0"));
say("crc32 of the bytes ff ff ff ff", (await ada.call("crcOf", ["ffffffff"])).toString(16));
for (const [a, b] of [["secret", "secret"], ["secret", "secreT"], ["secret", "secret "], ["secret", ""], ["", ""], ["", "x"], ["naïve ☕", "naïve ☕"], ["a", "aa"]]) say(`equal(${JSON.stringify(a)}, ${JSON.stringify(b)})`, await ada.call("same", [a, b]));
say("equal on bytes: 00ff and 00ff, 00ff and 00fe, 00 and 0000", [await ada.call("sameBytes", ["00ff", "00ff"]), await ada.call("sameBytes", ["00ff", "00fe"]), await ada.call("sameBytes", ["00", "0000"])].join(", "));
const hookBody = '{"event":"message","text":"hi"}';
const { createHmac } = await import("node:crypto");
say("a webhook's signature, made by Node, checked by the back end", await ada.call("signed", ["s3cret", hookBody, "sha256=" + createHmac("sha256", "s3cret").update(hookBody).digest("hex")]));
say("and one bit off", await ada.call("signed", ["s3cret", hookBody + " ", "sha256=" + createHmac("sha256", "s3cret").update(hookBody).digest("hex")]));

console.log("-- time.next: the next time a clock there reads so");
const at = (stamp, zone) => ada.call("momentOf", [stamp, zone]);
const next = async (hour, minute, zone, from) => ada.call("nextAt", [hour, minute, zone, typeof from == "number" ? from : await at(from, zone)]);
say("Berlin, 09:00, asked at noon the day before the clocks go forward (29 March 2026)", await next(9, 0, "Europe/Berlin", "2026-03-28T12:00"));
say("Berlin, 02:30 that night (there is no 02:30)", await next(2, 30, "Europe/Berlin", "2026-03-28T12:00"));
say("and the one after that", await next(2, 30, "Europe/Berlin", (await at("2026-03-29T03:30", "Europe/Berlin"))));
say("Berlin, 02:30 on the night they go back (25 October 2026: 02:30 comes twice)", await next(2, 30, "Europe/Berlin", "2026-10-24T12:00"));
const first = await at("2026-10-25T02:30", "Europe/Berlin");
say("asked at that first 02:30: not the second, an hour later, but the next day's", await next(2, 30, "Europe/Berlin", first));
say("asked between the two (02:45 the first time)", await next(2, 30, "Europe/Berlin", first + 900000));
say("asked during the second 02:30 hour", await next(2, 30, "Europe/Berlin", first + 3600000 + 60000));
say("New York, 02:30 on 8 March 2026 (skipped)", await next(2, 30, "America/New_York", "2026-03-07T12:00"));
say("New York, 01:30 on 1 November 2026 (twice)", await next(1, 30, "America/New_York", "2026-10-31T12:00"));
say("and the one after", await next(1, 30, "America/New_York", await at("2026-11-01T01:30", "America/New_York")));
say("Berlin, 09:00 across 28 March 2027", await next(9, 0, "Europe/Berlin", "2027-03-27T09:30"));
say("New York, 09:00 across 7 November 2027", await next(9, 0, "America/New_York", "2027-11-06T09:30"));
say("asked at 09:00 exactly: tomorrow's", await next(9, 0, "Europe/Berlin", "2026-06-01T09:00"));
say("asked a minute before", await next(9, 0, "Europe/Berlin", "2026-06-01T08:59"));
say("Kolkata, 09:00 (five and a half hours from UTC)", await next(9, 0, "Asia/Kolkata", "2026-06-01T10:00"));
say("a zone nobody knows is UTC", await next(9, 0, "Mars/Olympus", Date.UTC(2026, 5, 1, 10)));
say("Monday 09:00 in Berlin, asked on Sunday 29 March 2026", await ada.call("nextDay", [9, 1, "Europe/Berlin", await at("2026-03-29T12:00", "Europe/Berlin")]));
say("asked that Monday at 10:00", await ada.call("nextDay", [9, 1, "Europe/Berlin", await at("2026-03-30T10:00", "Europe/Berlin")]));
say("Sunday 02:00 in Berlin, asked on Saturday 28 March 2026 (the clocks go from 02:00 to 03:00)", await ada.call("nextDay", [2, 0, "Europe/Berlin", await at("2026-03-28T12:00", "Europe/Berlin")]));

console.log("-- a download's name");
const page = await ada.call("keepDoc", ["report.html", "<script>alert(1)</script>"]);
const photo = await ada.call("keepDoc", ["photo.png", "not really a picture"]);
const plain = await ada.call("keepDoc", ["Makefile", "all:"]);
const head = async (who, url) => {
  const r = await who.ask(url);
  await r.arrayBuffer();
  const extra = ["set-cookie", "x-injected", "location"].filter((h) => r.headers.has(h));
  return r.status == 200 ? `${r.headers.get("content-type")} | ${r.headers.get("content-disposition")}${extra.length ? " | AND " + extra.join(", ") : ""}` : `${r.status}`;
};
const named = (doc, name) => `${doc.file.url}?download=${name}`;
say("as it is kept (a page is never shown in place)", await head(ada, page.file.url));
say("?download", await head(ada, page.file.url + "?download"));
say("?download= (no name)", await head(ada, named(page, "")));
say("?download=Q3 report.html", await head(ada, named(page, "Q3%20report.html")));
say("?download=Q3 report (the kept ending is put back)", await head(ada, named(page, "Q3%20report")));
say("?download=R&D +1 (an & and a + written as they are)", await head(ada, named(page, "R&D%20+1")));
say("?download=100% (a % that begins nothing)", await head(ada, named(page, "100%")));
say("the name not first in the query", await head(ada, `${page.file.url}?x=1&download=later`));
say("?download=evil.exe", await head(ada, named(page, "evil.exe")));
say("?download=../../etc/passwd", await head(ada, named(page, "../../etc/passwd")));
say("?download=..\\..\\boot.ini", await head(ada, named(page, "..%5C..%5Cboot.ini")));
say("?download=..", await head(ada, named(page, "..")));
say("a line break and a header after it", await head(ada, named(page, "a%0D%0ASet-Cookie:%20x=1%0D%0AX-Injected:%201")));
say("a quote, to end the name early", await head(ada, named(page, "a%22;%20filename=%22x.sh")));
say("a backslash and a null", await head(ada, named(page, "a%5Cb%00c")));
say("letters outside ASCII", await head(ada, named(page, "r%C3%A9sum%C3%A9%20%E2%98%95")));
say("a mark that turns the letters around (exe.gpj would show as jpg.exe)", await head(ada, named(page, "%E2%80%AEgpj.exe")));
say("300 letters", (await head(ada, named(page, "n".repeat(300)))).replace(/n{20,}/g, (run) => `<${run.length} n>`));
say("a picture, kept as photo.png", await head(ada, photo.file.url));
say("a picture asked for as x.html: still a picture, and handed over", await head(ada, named(photo, "x.html")));
say("a file kept with no ending, asked for as run.sh", await head(ada, named(plain, "run.sh")));
const sandbox = await ada.ask(named(page, "evil.exe"));
say("the rest of the headers stay", `${sandbox.headers.get("x-content-type-options")} | ${sandbox.headers.get("content-security-policy")} | ${await sandbox.text()}`);
say("bob asks for ada's file under a name of his own", await head(bob, named(page, "mine.html")));
say("nobody signed in", await head(nobody, named(page, "mine.html")));
say("a row there is not", await head(ada, "/file/Doc/nope/file/x.html?download=y"));

console.log("-- a picture kept beside a file");
const png = "89504e470d0a1a0a" + "00".repeat(40);
const thumb = await ada.call("derive", [photo.id, "thumb", png]);
say("files.derive(f, \"thumb\", bytes): its address is the file's and /thumb", thumb == photo.file.url + "/thumb");
const shown = async (who, url, method = "GET") => {
  const r = await who.ask(url, { method });
  const body = await r.arrayBuffer();
  return r.status == 200 ? `${r.headers.get("content-type")} | ${r.headers.get("content-disposition")} | ${r.headers.get("x-content-type-options")} | ${r.headers.get("content-security-policy")} | ${r.headers.get("cache-control")} | ${r.headers.get("cross-origin-resource-policy")} | ${method == "HEAD" ? "length " + r.headers.get("content-length") : body.byteLength + " bytes"}` : `${r.status}`;
};
say("ada", await shown(ada, thumb));
say("HEAD", await shown(ada, thumb, "HEAD"));
const tagged = (await ada.ask(thumb)).headers.get("etag");
say("asked again with its etag", (await ada.ask(thumb, { headers: { "if-none-match": tagged } })).status);
say("bob", await shown(bob, thumb));
say("nobody signed in", await shown(nobody, thumb));
say("a kind that was not kept", await shown(ada, photo.file.url + "/poster"));
say("a kind there is not", await shown(ada, photo.file.url + "/exe"));
say("a path past it", await shown(ada, thumb + "/more"));
say("climbing out", await shown(ada, photo.file.url + "/..%2F..%2Fapp.sqlite"));
say("a file with none", await shown(ada, page.file.url + "/thumb"));
say("bytes that are a page, not a picture", await ada.call("derive", [photo.id, "thumb", Buffer.from("<html><script>alert(1)</script>").toString("hex")]));
say("a picture with a script after it is still served as a picture, not sniffed", await ada.call("derive", [photo.id, "preview", "ffd8ff" + Buffer.from("<script>alert(1)</script>").toString("hex")]).then((url) => shown(ada, url)));
say("a kind there is not", await ada.call("derive", [photo.id, "exe", png]));
say("a kind that climbs", await ada.call("derive", [photo.id, "../../x", png]));
say("more than the most (the test's cap is 3000 bytes)", await ada.call("derive", [photo.id, "thumb", png + "00".repeat(3000)]));
say("bob, for ada's file (he cannot read the row)", await bob.call("derive", [photo.id, "thumb", png]));
await ada.call("derive", [photo.id, "thumb", "47494638396101000100" + "00".repeat(20)]);
say("kept again: the new one", (await shown(ada, thumb)).split(" | ")[0]);
const files = () => fs.readdirSync(`${process.argv[2]}/files`).filter((name) => name.includes(".")).map((name) => name.split(".")[1]).sort();
say("on disk beside the files", files());
await ada.call("Doc.del", [photo.id]);
await sleep(200);
say("the row is removed: they go with the file", `${JSON.stringify(files())}; asked for: ${await shown(ada, thumb)}`);
process.exit(0);
