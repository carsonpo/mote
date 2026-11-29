// The back end's Web Push, checked without a push service: a message is
// sealed for a device's key as the back end seals it, then opened the way a
// browser would (RFC 8291), and the sender's note (VAPID, RFC 8292) is
// checked against the back end's public key. Run under Bun, with the built
// server's own code: `bun tests/push_check.mjs <server/main.js>`.
const src = (await Bun.file(process.argv[2]).text()).replace(/\nSRV\(\{[^\n]*\n?$/, "\n");
const dir = (await import("node:fs")).mkdtempSync((await import("node:os")).tmpdir() + "/mote-push-");
process.env.MOTE_DATA = dir;
// (The address below is no real push service: the back end is told it may send there, as one of its own.)
process.env.MOTE_PUSH_ALLOW = "push.example";
let sent = null;
globalThis.fetch = async (url, o) => { sent = { url, ...o }; return new Response("", { status: 201 }); };
await Bun.write(dir + "/back.mjs", src + "\nexport { PENC, PSEND, PVK };\n");
const { PENC, PSEND, PVK } = await import(dir + "/back.mjs");
const b64u = (b) => Buffer.from(b).toString("base64url"), cat = (...a) => new Uint8Array(a.flatMap((x) => [...x]));
const hkdf = async (salt, ikm, info, len) => new Uint8Array(await crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt, info }, await crypto.subtle.importKey("raw", ikm, "HKDF", false, ["deriveBits"]), len * 8));
// A device: its own key pair and secret, as a browser makes for a subscription.
const dev = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, ["deriveBits"]);
const devPub = new Uint8Array(await crypto.subtle.exportKey("raw", dev.publicKey)), auth = crypto.getRandomValues(new Uint8Array(16));
const sub = { endpoint: "https://push.example/send/abc", keys: { p256dh: b64u(devPub), auth: b64u(auth) } };
const out = [];
out.push("sent: " + await PSEND(sub, JSON.stringify({ title: "Order shipped", body: "#4471" })));
// Open it as the device would.
const body = new Uint8Array(sent.body), salt = body.slice(0, 16), keyLen = body[20], senderPub = body.slice(21, 21 + keyLen), sealed = body.slice(21 + keyLen);
const shared = new Uint8Array(await crypto.subtle.deriveBits({ name: "ECDH", public: await crypto.subtle.importKey("raw", senderPub, { name: "ECDH", namedCurve: "P-256" }, false, []) }, dev.privateKey, 256));
const enc = new TextEncoder(), ikm = await hkdf(auth, shared, cat(enc.encode("WebPush: info\0"), devPub, senderPub), 32);
const cek = await hkdf(salt, ikm, enc.encode("Content-Encoding: aes128gcm\0"), 16), nonce = await hkdf(salt, ikm, enc.encode("Content-Encoding: nonce\0"), 12);
const plain = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: nonce }, await crypto.subtle.importKey("raw", cek, "AES-GCM", false, ["decrypt"]), sealed));
out.push("the device opens it and reads: " + new TextDecoder().decode(plain.slice(0, plain.length - 1)) + " (last byte " + plain[plain.length - 1] + ", record size " + ((body[16] << 24) | (body[17] << 16) | (body[18] << 8) | body[19]) + ")");
// The sender's note.
const m = /^vapid t=([^,]+), k=(.+)$/.exec(sent.headers.authorization), [h, c, s] = m[1].split(".");
const pubRaw = new Uint8Array(Buffer.from(m[2], "base64url"));
const ok = await crypto.subtle.verify({ name: "ECDSA", hash: "SHA-256" }, await crypto.subtle.importKey("raw", pubRaw, { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"]), Buffer.from(s, "base64url"), enc.encode(h + "." + c));
const claims = JSON.parse(Buffer.from(c, "base64url").toString());
out.push("the note is signed by the key it names: " + ok + "; it is for " + claims.aud + ", good for " + Math.round((claims.exp - Date.now() / 1000) / 3600) + " hours; that key is the back end's: " + (m[2] == (await PVK()).pub));
out.push("headers: " + sent.headers["content-encoding"] + ", ttl " + sent.headers.ttl + ", to " + sent.url);
globalThis.fetch = async () => new Response("", { status: 410 });
out.push("a device that is gone: " + await PSEND(sub, "x"));
console.log(out.join("\n"));
(await import("node:fs")).rmSync(dir, { recursive: true, force: true });
