// The key notifications are signed with, where a disk does not last, and the warning a back end
// gives as it starts about what it keeps on its own disk: tests/ephemeral/app.mote, its models in
// a Postgres the run started (8474). Two back ends (8475, 8476) start at once on an empty
// database; a device enabled through one is pushed to by the other after both start again with
// fresh data folders. A push service of the test's own (8477) checks each push's signed note
// against the key the device was enabled with, as a browser's would, and opens it. Then
// MOTE_VAPID (8478), a vapid.json carried into Postgres (8479), and no Postgres at all (8478).
// Run by Bun, which reads the database itself.
//
//   bun ephemeral.real.mjs <tests/out> <postgres url> <second database's url>
import fs from "node:fs";
import http from "node:http";
import crypto from "node:crypto";
import { spawn } from "node:child_process";

const [out, url, url2] = process.argv.slice(2);
const app = `${out}/ephemeral`;
const at = { a: 8475, b: 8476, c: 8478, d: 8479 };
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const data = (as) => `${out}/ephemeral-${as}-data`;

const backs = {};
const start = (as, env = {}) => {
  const child = spawn("bun", ["server/main.js", "--port", String(at[as])], {
    cwd: app,
    env: { ...process.env, MOTE_SQL: url, MOTE_DATA: data(as), MOTE_PUSH_ALLOW: "127.0.0.1", ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const back = { child, all: "", warned: [], gone: new Promise((ok) => child.on("exit", ok)) };
  child.stderr.on("data", (d) => (back.all += d));
  let rest = "";
  child.stdout.on("data", (d) => {
    back.all += d;
    const lines = (rest + d).split("\n");
    rest = lines.pop();
    for (const text of lines) {
      try {
        const line = JSON.parse(text);
        if (line.level == "warn" || line.level == "error") back.warned.push(line);
      } catch {}
    }
  });
  backs[as] = back;
  return back;
};
const up = async (as) => {
  for (let i = 0; i < 400; i++) {
    if (backs[as].child.exitCode != null) return false;
    if (await fetch(`http://localhost:${at[as]}/readyz`).then((r) => r.ok, () => false)) return true;
    await sleep(25);
  }
  return false;
};
const stop = async (as) => {
  backs[as].child.kill("SIGTERM");
  await backs[as].gone;
};
const jars = {};
const call = async (as, jar, fn, args = []) => {
  const r = await fetch(`http://localhost:${at[as]}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: jars[jar] ? { cookie: jars[jar] } : {} });
  for (const cookie of r.headers.getSetCookie()) jars[jar] = cookie.split(";")[0];
  const answer = await r.json().catch(() => ({}));
  return r.status == 200 ? answer.v : `refused (${r.status}): ${answer.e}`;
};
// What the back end warned of as it started: the one line about its disk.
const diskLine = (as) => {
  const line = backs[as].warned.find((l) => l.msg == "kept on this machine's disk, and lost with it");
  return line ? line.kept.map((w) => w.split(": ")[0] + (w.includes("`fs`") ? " (fs)" : w.includes("`sql.open`") ? " (sql.open)" : w.includes("{to}") ? " (net.send to)" : w.includes("{file}") ? " (routes)" : "")).join(" · ") : "no warning";
};

// ---- A push service, and a device it stands for: each push's note checked against the key
// the device was enabled with (the push service refuses another, as a browser's does), then opened.
const b64u = (b) => Buffer.from(b).toString("base64url");
const cat = (...a) => new Uint8Array(a.flatMap((x) => [...x]));
const hkdf = async (salt, ikm, info, len) => new Uint8Array(await crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt, info }, await crypto.subtle.importKey("raw", ikm, "HKDF", false, ["deriveBits"]), len * 8));
const pair = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, ["deriveBits"]);
const devPub = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
const devAuth = crypto.getRandomValues(new Uint8Array(16));
let enabledWith = "";
const pushed = [];
const open = async (raw) => {
  const body = new Uint8Array(raw);
  const salt = body.slice(0, 16), keyLen = body[20], theirs = body.slice(21, 21 + keyLen), sealed = body.slice(21 + keyLen);
  const shared = new Uint8Array(await crypto.subtle.deriveBits({ name: "ECDH", public: await crypto.subtle.importKey("raw", theirs, { name: "ECDH", namedCurve: "P-256" }, false, []) }, pair.privateKey, 256));
  const enc = new TextEncoder();
  const ikm = await hkdf(devAuth, shared, cat(enc.encode("WebPush: info\0"), devPub, theirs), 32);
  const key = await hkdf(salt, ikm, enc.encode("Content-Encoding: aes128gcm\0"), 16);
  const nonce = await hkdf(salt, ikm, enc.encode("Content-Encoding: nonce\0"), 12);
  const plain = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: nonce }, await crypto.subtle.importKey("raw", key, "AES-GCM", false, ["decrypt"]), sealed));
  return JSON.parse(new TextDecoder().decode(plain.slice(0, plain.length - 1)));
};
const service = http.createServer((req, res) => {
  const chunks = [];
  req.on("data", (c) => chunks.push(c));
  req.on("end", async () => {
    const m = /^vapid t=([^,]+), k=(.+)$/.exec(String(req.headers.authorization ?? ""));
    const [h, c, s] = (m?.[1] ?? "..").split(".");
    const signed = m && (await crypto.subtle.verify({ name: "ECDSA", hash: "SHA-256" }, await crypto.subtle.importKey("raw", Buffer.from(m[2], "base64url"), { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"]), Buffer.from(s, "base64url"), new TextEncoder().encode(h + "." + c)).catch(() => false));
    if (!m || m[2] != enabledWith || !signed) {
      pushed.push({ refused: !m ? "no note" : m[2] != enabledWith ? "signed with another key than the device was enabled with" : "a note that is not signed" });
      return res.writeHead(403).end();
    }
    pushed.push(await open(Buffer.concat(chunks)).catch((e) => ({ unreadable: String(e) })));
    res.writeHead(201).end();
  });
});
await new Promise((ok) => service.listen(8477, "127.0.0.1", ok));
const reached = async () => {
  for (let i = 0; i < 100 && !pushed.length; i++) await sleep(50);
  const got = pushed.splice(0).map((p) => p.refused ? `refused: ${p.refused}` : p.unreadable ?? `${p.title}: ${p.body}`);
  return got.length ? got.join(" | ") : "nothing";
};
const sql = new Bun.SQL(url);

for (const as of Object.keys(at)) fs.rmSync(data(as), { recursive: true, force: true });

console.log("-- two back ends at once on an empty database");
start("a");
start("b");
say("both up", `${await up("a")} ${await up("b")}`);
const keyA = await call("a", "x", "notify.key");
const keyB = await call("b", "x", "notify.key");
say("the key each gives a page is the same one", keyA == keyB && keyA.length > 80);
say("  kept once, in Postgres", (await sql`SELECT count(*)::int AS n FROM mote_vapid`)[0].n);
say("  vapid.json in either data folder", ["a", "b"].map((as) => fs.existsSync(`${data(as)}/vapid.json`)).join(" "));
say("what each said as it started, of its disk", `${diskLine("a")} / ${diskLine("b")}`);
await call("a", "ada", "auth.signUp", ["ada@example.test", "a long password"]);
enabledWith = keyA;
say("a device enabled through the first", (await call("a", "ada", "notify.register", [{ endpoint: "http://127.0.0.1:8477/push/ada", keys: { p256dh: b64u(devPub), auth: b64u(devAuth) } }, "phone"])).length > 0);
say("pushed to by the second", (await call("b", "ada", "nudge", ["hello"])) + ", " + (await reached()));

console.log("-- both again, their data folders gone");
await stop("a");
await stop("b");
for (const as of ["a", "b"]) fs.rmSync(data(as), { recursive: true, force: true });
start("a");
start("b");
say("both up", `${await up("a")} ${await up("b")}`);
say("the key is the one the device was enabled with", (await call("a", "x", "notify.key")) == keyA && (await call("b", "x", "notify.key")) == keyA);
say("the second pushes to the device", (await call("b", "ada", "nudge", ["after a new disk"])) + ", " + (await reached()));
say("the first too", (await call("a", "ada", "nudge", ["and from the first"])) + ", " + (await reached()));
await stop("a");
await stop("b");
const keptD = JSON.parse((await sql`SELECT jwk FROM mote_vapid`)[0].jwk).d;
say("the logs never hold the key's private part", keptD.length > 20 && !["a", "b"].some((as) => backs[as].all.includes(keptD)));

console.log("-- MOTE_VAPID: the key given, and it wins");
const given = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign"]);
const jwk = await crypto.subtle.exportKey("jwk", given.privateKey);
const givenPub = b64u(cat(new Uint8Array([4]), Buffer.from(jwk.x, "base64url"), Buffer.from(jwk.y, "base64url")));
start("c", { MOTE_VAPID: JSON.stringify(jwk) });
await up("c");
say("as a JWK: the key a page is given is its public one", (await call("c", "x", "notify.key")) == givenPub);
enabledWith = givenPub;
await call("c", "cy", "auth.signUp", ["cy@example.test", "a long password"]);
await call("c", "cy", "notify.register", [{ endpoint: "http://127.0.0.1:8477/push/cy", keys: { p256dh: b64u(devPub), auth: b64u(devAuth) } }, "phone"]);
say("  a push signed with it", (await call("c", "cy", "nudge", ["given"])) + ", " + (await reached()));
await stop("c");
say("  the log never holds it", !backs.c.all.includes(jwk.d));
start("c", { MOTE_VAPID: jwk.d });
await up("c");
say("as its 32 bytes alone: the same public key", (await call("c", "x", "notify.key")) == givenPub);
await stop("c");
say("  the log never holds it", !backs.c.all.includes(jwk.d));
say("Postgres still keeps its own", (await sql`SELECT count(*)::int AS n FROM mote_vapid`)[0].n);
for (const [what, value] of [["not a key", "pencil"], ["a JWK of no key", '{"kty":"EC","crv":"P-256","x":"AA","y":"AA","d":"AA"}']]) {
  const b = start("c", { MOTE_VAPID: value });
  const code = await b.gone;
  say(`${what}: the back end does not start`, `exit ${code}: ${b.all.trim().split("\n").at(-1)}`);
}

console.log("-- a vapid.json already in the data folder, a database with no key yet");
const old = await crypto.subtle.exportKey("jwk", (await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign"])).privateKey);
fs.mkdirSync(data("d"), { recursive: true });
fs.writeFileSync(`${data("d")}/vapid.json`, JSON.stringify(old));
start("d", { MOTE_SQL: url2 });
await up("d");
const oldPub = b64u(cat(new Uint8Array([4]), Buffer.from(old.x, "base64url"), Buffer.from(old.y, "base64url")));
say("the key kept in Postgres is the one the file had", (await call("d", "x", "notify.key")) == oldPub);
await stop("d");
const sql2 = new Bun.SQL(url2);
say("  in mote_vapid", JSON.parse((await sql2`SELECT jwk FROM mote_vapid`)[0].jwk).x == old.x);
await sql2.end();

console.log("-- no Postgres: as before");
fs.rmSync(data("c"), { recursive: true, force: true });
start("c", { MOTE_SQL: "" });
await up("c");
const own = await call("c", "x", "notify.key");
say("vapid.json made in the data folder, and its key given", fs.existsSync(`${data("c")}/vapid.json`) && own.length > 80);
say("what it said of its disk", diskLine("c"));
await stop("c");
start("c", { MOTE_SQL: "", MOTE_DISK: "ephemeral" });
await up("c");
say("the same key again", (await call("c", "x", "notify.key")) == own);
say("with MOTE_DISK=ephemeral, what it said of its disk", diskLine("c"));
await stop("c");
start("c", { MOTE_DISK: "kept" });
await up("c");
say("in Postgres with MOTE_DISK=kept", diskLine("c"));
await stop("c");
start("c", { MOTE_SQL: "", MOTE_DISK: "ephemeral", MOTE_VAPID: jwk.d, MOTE_ANALYTICS: "clickhouse://localhost:1/x" });
await up("c");
say("with MOTE_VAPID and ClickHouse", diskLine("c"));
await stop("c");
const bad = start("c", { MOTE_DISK: "lasting" });
say("MOTE_DISK=lasting", `exit ${await bad.gone}: ${bad.all.trim().split("\n").at(-1)}`);

await sql.end();
service.close();
