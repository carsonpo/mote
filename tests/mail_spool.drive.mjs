// Drives the SMTP server's spool (tests/mail_spool/app.mote) with raw sockets: a message of
// 20 MB, signed with DKIM, sent by DATA while the data folder is scanned, again and again, for
// any piece of its body in the clear; the same by BDAT; what the program made of each (its DKIM
// result, the hash of its body as the parser read it); a sealed file opened here by the format
// docs/data.md writes down, and spoiled four ways; in memory, a body past SIZE refused.
//
//   node tests/mail_spool.drive.mjs <smtp port> <http address> <data folder> <mode> [key hex]
//
// <mode> is "sealed" (the program's key, given here too), "sealed-own" (a key of each
// message's own) or "memory".
import net from "node:net";
import crypto from "node:crypto";
import { readFileSync, writeFileSync, readdirSync, statSync, existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const [port, http, data, mode, keyHex] = [Number(process.argv[2]), process.argv[3], process.argv[4], process.argv[5], process.argv[6]];
const say = (...a) => console.log(...a);
const spoolDir = join(data, "smtp", "spool");

// ---- What is looked for: pieces of the body, each of which no file may hold in the clear.
const FRAGMENTS = ["must not be on the disk", "Line 0012345 ", "unsealed.\r\nLine"].map((s) => Buffer.from(s));

function body(bytes) {
  const lines = [];
  let n = 0;
  for (let i = 0; n < bytes; i++) {
    const l = `Line ${String(i).padStart(7, "0")} of the body that must not be on the disk unsealed.\r\n`;
    lines.push(l);
    n += l.length;
  }
  return Buffer.from(lines.join(""));
}

// ---- DKIM, ed25519-sha256 (RFC 8463), relaxed/simple, with the key whose public half is in
// tests/mail_spool/dns.json.
const SEED = Buffer.from("267ea1177d0f79b095adf2c9557e2a074dcabd41a72c3b3b741531712d2f3926", "hex");
const PRIVATE = crypto.createPrivateKey({ key: Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), SEED]), format: "der", type: "pkcs8" });
const relaxed = (name, value) => `${name.toLowerCase()}:${value.replace(/\r\n/g, "").replace(/[ \t]+/g, " ").trim()}`;

function message(subject, b) {
  const fields = [
    ["From", "Ada <ada@sender.test>"],
    ["To", "box@example.com"],
    ["Subject", subject],
    ["Date", "Tue, 01 Dec 2026 10:00:00 +0000"],
    ["Message-ID", `<${subject.replace(/\W/g, "")}@sender.test>`],
  ];
  const bh = crypto.createHash("sha256").update(b).digest("base64");
  const tags = `v=1; a=ed25519-sha256; c=relaxed/simple; d=sender.test; s=spool1; h=from:to:subject:date:message-id; bh=${bh}; b=`;
  const signed = fields.map(([n, v]) => relaxed(n, v) + "\r\n").join("") + relaxed("DKIM-Signature", tags);
  const sig = crypto.sign(null, crypto.createHash("sha256").update(signed).digest(), PRIVATE).toString("base64");
  const head = [["DKIM-Signature", tags + sig], ...fields, ["MIME-Version", "1.0"], ["Content-Type", "text/plain; charset=us-ascii"]];
  return Buffer.concat([Buffer.from(head.map(([n, v]) => `${n}: ${v}\r\n`).join("") + "\r\n"), b]);
}

// ---- The data folder, scanned: every file, for every fragment.
function files(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    let st;
    try {
      st = statSync(p);
    } catch {
      continue; // (gone between the list and the look: a spool file deleted)
    }
    if (st.isDirectory()) files(p, out);
    else out.push(p);
  }
  return out;
}
function scan() {
  let hits = 0;
  for (const f of files(data)) {
    let b;
    try {
      b = readFileSync(f);
    } catch {
      continue;
    }
    for (const frag of FRAGMENTS) if (b.indexOf(frag) >= 0) hits++, say(`  plain text in ${f.slice(data.length)}: "${frag}"`);
  }
  const spool = files(spoolDir).map((f) => {
    try {
      return statSync(f).size;
    } catch {
      return 0;
    }
  });
  return { hits, spool };
}

// A scanner that runs while a message goes: how many looks, the most spool files at once, the
// largest spool file seen, and every hit.
function scanner() {
  const seen = { looks: 0, hits: 0, files: 0, largest: 0, stop: false };
  (async () => {
    while (!seen.stop) {
      const s = scan();
      seen.looks++;
      seen.hits += s.hits;
      seen.files = Math.max(seen.files, s.spool.length);
      seen.largest = Math.max(seen.largest, ...s.spool, 0);
      await new Promise((r) => setTimeout(r, 40));
    }
  })();
  return seen;
}
const until = async (what, ms = 60000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (what()) return true;
    await new Promise((r) => setTimeout(r, 25));
  }
  return false;
};

// ---- A client: what has come, read a reply at a time.
function client(sock) {
  let held = "";
  let closed = false;
  sock.on("data", (d) => (held += d.toString("latin1")));
  sock.on("close", () => (closed = true));
  sock.on("error", () => {});
  const reply = async (ms = 10000) => {
    const end = Date.now() + ms;
    while (true) {
      const m = held.match(/^((?:\d{3}-[^\n]*\n)*\d{3} [^\n]*\n)/);
      if (m) {
        held = held.slice(m[1].length);
        return m[1].replace(/\r/g, "").trim();
      }
      if (closed) return "(closed)";
      if (Date.now() > end) return "(nothing in time)";
      await new Promise((r) => setTimeout(r, 20));
    }
  };
  // Written a megabyte at a time, each waited for.
  const write = async (b) => {
    for (let i = 0; i < b.length; i += 1 << 20) {
      await new Promise((r) => sock.write(b.subarray(i, i + (1 << 20)), r));
    }
  };
  return { reply, write, says: async (s, ms) => (sock.write(s), reply(ms)), close: () => sock.end() };
}
const connect = () => new Promise((ok, no) => {
  const s = net.connect(port, "127.0.0.1", () => ok(client(s)));
  s.on("error", no);
});
const code = (r) => r.split("\n").pop().slice(0, 3);

async function session(c) {
  await c.reply();
  await c.says("EHLO client.test\r\n");
}

// By DATA: the message (its dots doubled, though none of its lines begins with one), the
// scanner going, a pause half way until the state it means is there.
async function byData(subject, size) {
  const b = body(size);
  const m = message(subject, b);
  const c = await connect();
  await session(c);
  say(`MAIL ${code(await c.says("MAIL FROM:<ada@sender.test>\r\n"))} RCPT ${code(await c.says("RCPT TO:<box@example.com>\r\n"))} DATA ${code(await c.says("DATA\r\n"))}`);
  const seen = scanner();
  const half = m.length >> 1;
  await c.write(m.subarray(0, half));
  if (mode != "memory") {
    // (Half of it in the spool's file, sealed: the server has written that much.)
    const there = await until(() => seen.largest > half - (2 << 20));
    say(`  half way: a spool file of more than ${(half - (2 << 20)) >> 20} MB seen: ${there}`);
  } else {
    const looks = seen.looks;
    await until(() => seen.looks > looks + 5);
  }
  await c.write(m.subarray(half));
  await c.write(Buffer.from(".\r\n"));
  const answer = await c.reply(180000);
  seen.stop = true;
  say(`  ${size >> 20} MB by DATA: ${code(answer)}${answer.startsWith("552") ? " " + answer.slice(4) : ""}`);
  say(`  while it went: ${seen.looks >= 3 ? "scanned again and again" : `scanned ${seen.looks} times`}, spool files at once at most ${seen.files}, plain text found ${seen.hits} times`);
  await c.says("QUIT\r\n");
  return { b, m, answer };
}

async function byBdat(subject, size, pieces) {
  const b = body(size);
  const m = message(subject, b);
  const c = await connect();
  await session(c);
  await c.says("MAIL FROM:<ada@sender.test>\r\n");
  await c.says("RCPT TO:<box@example.com>\r\n");
  const seen = scanner();
  const step = Math.ceil(m.length / pieces);
  let answer = "";
  for (let i = 0; i < m.length; i += step) {
    const piece = m.subarray(i, i + step);
    const last = i + step >= m.length;
    await c.write(Buffer.from(`BDAT ${piece.length}${last ? " LAST" : ""}\r\n`));
    await c.write(piece);
    answer = await c.reply(180000);
    if (!last && code(answer) != "250") break;
  }
  seen.stop = true;
  say(`  ${size >> 20} MB by BDAT in ${pieces}: ${code(answer)}${answer.startsWith("552") ? " " + answer.slice(4) : ""}`);
  say(`  while it went: plain text found ${seen.hits} times, spool files at once at most ${seen.files}`);
  await c.says("QUIT\r\n");
  return { b, m, answer };
}

// A line cut in two by a pause, after a line that was read whole from the same packet: the rest
// of it comes in a new packet, joined to what was unread (where `readUntil` once looked past it).
async function cutLine() {
  const c = await connect();
  await session(c);
  await c.says("MAIL FROM:<ada@sender.test>\r\n");
  await c.says("RCPT TO:<box@example.com>\r\n");
  await c.says("DATA\r\n");
  await c.write(Buffer.from("Subject: cut\r\n\r\nline one\r\nhal"));
  await new Promise((r) => setTimeout(r, 300));
  await c.write(Buffer.from("f a line\r\n.\r\n"));
  say(`  a line cut in two by a pause: ${code(await c.reply(5000))}`);
  await c.says("QUIT\r\n");
}

const taken = async () =>(await fetch(`${http}/t/taken`)).json();
const last = async () => (await taken()).pop();

function check(t, b, label) {
  const sha = crypto.createHash("sha256").update(b.subarray(0, b.length - 2)).digest("hex");
  say(`  ${label}: spool ${t.spool}, DKIM ${t.dkim.split(" ").slice(0, 2).join(" ")}, the body as parsed ${t.body == sha ? "is what was sent" : `differs (${t.body})`}`);
}

function after(label) {
  const s = scan();
  say(`  after ${label}: spool files ${s.spool.length}, plain text anywhere in the data folder ${s.hits}`);
}

// ---- A sealed file opened here, by the format written down in docs/data.md.
function unseal(file, key) {
  const head = file.subarray(0, 24);
  if (head.subarray(0, 8).toString() != "moteseal" || head[8] != 1 || head[9] != 16) throw Error("not a sealed file");
  const derive = crypto.createCipheriv("aes-256-gcm", key, head.subarray(12, 24));
  const own = derive.update(Buffer.alloc(32));
  const span = 65536 + 16;
  const count = Math.ceil((file.length - 24) / span);
  const out = [];
  for (let i = 0; i < count; i++) {
    const c = file.subarray(24 + i * span, 24 + (i + 1) * span);
    const nonce = Buffer.alloc(12);
    nonce.writeUIntBE(i, 5, 6);
    nonce[11] = i == count - 1 ? 1 : 0;
    const d = crypto.createDecipheriv("aes-256-gcm", own, nonce);
    d.setAAD(head);
    d.setAuthTag(c.subarray(c.length - 16));
    out.push(d.update(c.subarray(0, c.length - 16)), d.final());
  }
  return Buffer.concat(out);
}

const opened = async (path) => (await (await fetch(`${http}/t/open`, { method: "POST", body: JSON.stringify({ path }) })).json()).said;

try {
  say(`-- ${mode}`);
  const first = await byData(mode == "sealed" ? "twenty, keep" : "twenty", 20 << 20);
  check(await last(), first.b, "20 MB by DATA");
  after("it");
  const second = await byBdat("by chunks", 3 << 20, 3);
  check(await last(), second.b, "3 MB by BDAT");
  after("it");
  await cutLine();
  if (mode == "sealed") {
    const t = (await taken())[0];
    const kept = readFileSync(join(data, t.kept));
    const plain = unseal(kept, Buffer.from(keyHex, "hex"));
    say(`  the kept file opened here by the written format: ${plain.toString("latin1").startsWith("Received: from client.test ([127.0.0.1])") && plain.subarray(plain.length - first.m.length).equals(first.m) ? "a Received field, then the message as sent" : "something else"}`);
    say(`  the kept file read by the program: ${await opened(t.kept) == `ok ${plain.length}` ? "whole" : await opened(t.kept)}`);
    mkdirSync(join(data, "spoiled"), { recursive: true });
    const span = 65536 + 16;
    const flip = Buffer.from(kept);
    flip[24 + 5 * span + 7] ^= 1;
    const spoiled = {
      "a bit changed": flip,
      "its last chunk cut off": kept.subarray(0, kept.length - ((kept.length - 24) % span || span)),
      "cut short in a chunk": kept.subarray(0, kept.length - 100),
      "two chunks swapped": Buffer.concat([kept.subarray(0, 24 + span), kept.subarray(24 + 2 * span, 24 + 3 * span), kept.subarray(24 + span, 24 + 2 * span), kept.subarray(24 + 3 * span)]),
      "a chunk dropped": Buffer.concat([kept.subarray(0, 24 + span), kept.subarray(24 + 2 * span)]),
    };
    for (const [what, b] of Object.entries(spoiled)) {
      const name = `spoiled/${what.replace(/\W+/g, "-")}.sealed`;
      writeFileSync(join(data, name), b);
      say(`  ${what}: ${await opened(name)}`);
    }
  }
  if (mode == "memory") {
    say("-- past SIZE, in memory");
    await byData("too large", 22 << 20);
    after("it");
    await byBdat("too large by chunks", 22 << 20, 4);
    after("it");
    say(`  messages taken in all: ${(await taken()).length}`);
  }
} catch (e) {
  say(`the drive failed: ${e.stack}`);
}
