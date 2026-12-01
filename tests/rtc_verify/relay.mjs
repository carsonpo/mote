// For tests/rtc_verify.real.mjs, run by Bun: what stands between the browsers and the back end.
//
//   bun relay.mjs <port> <back end's port> <TURN port> <first relay port> <last relay port> <TURN secret>
//
// 1. A relay of the page and its open line (/live). Set to "pass" it passes everything and
//    notes the kind of each ICE candidate the pages send each other. Set to "mitm" (or "drop")
//    it is a signalling server that sits in the middle: every offer, answer and candidate for a
//    page goes to Mallory instead (a page of its own, /mallory), who answers each side as if it
//    were the other, with connections, and so fingerprints, of her own; with "mitm" she passes on
//    what comes over the data channels from one side to the other, with "drop" nothing.
//    Set to "noturn" it passes everything but takes the TURN servers out of what the back end gives.
// 2. A TURN server (RFC 8656, over UDP, as much as a browser uses): the long-term credentials
//    a back end with MOTE_TURN_SECRET hands out are checked, and it counts what it relays.
import dgram from "node:dgram";
import { createHash, createHmac } from "node:crypto";

const [port, upstream, turnPort, firstRelay, lastRelay, secret] = process.argv.slice(2).map((a, i) => (i < 5 ? +a : a));
let mode = "pass";
const seen = { host: 0, srflx: 0, prflx: 0, relay: 0 };
const lines = new Set();
let mallory = null;
// How many lines to the back end have opened (a page signed in opens its line again).
let opened = 0;

// What is on its way to Mallory before her line is open.
const forMallory = [];
const toMallory = (m) => (mallory ? mallory.send(JSON.stringify(m)) : forMallory.push(m));

const mallorysPage = `<!doctype html><meta charset=utf-8><title>mallory</title><script>
// One connection for each page she talks to, as the peer that page wanted to reach.
const pcs = new Map();
// What is for a page whose connection to her is not open yet (or not made yet), by that page.
const pending = new Map();
const waiting = (id) => (pending.has(id) ? pending.get(id) : (pending.set(id, []), pending.get(id)));
window.log = [];
let mode = "mitm";
const line = new WebSocket("ws://" + location.host + "/mallory-line");
const tell = (s, d) => line.send(JSON.stringify({ victim: s.victim, as: s.as, r: s.r, d: { ...d, g: s.g } }));
const make = (victim, as, r, g) => {
  const pc = new RTCPeerConnection();
  const ch = pc.createDataChannel("mote", { negotiated: true, id: 0 });
  const s = { pc, ch, victim, as, r, g, chain: Promise.resolve() };
  pc.onicecandidate = (e) => e.candidate && tell(s, { ice: e.candidate });
  ch.onopen = () => { for (const m of waiting(victim).splice(0)) ch.send(m); };
  // What one side says over its channel, passed to the other as if from this side.
  ch.onmessage = (e) => {
    window.log.push({ from: victim, said: e.data });
    if (mode != "mitm") return;
    const other = pcs.get(as);
    if (other?.ch.readyState == "open") other.ch.send(e.data); else waiting(as).push(e.data);
  };
  return s;
};
line.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.mode) { mode = m.mode; return; }
  const { victim, as, r, d } = m;
  let s = pcs.get(victim);
  if (!s || d.g > s.g) { s?.pc.close(); s = make(victim, as, r, d.g); pcs.set(victim, s); }
  if (d.g < s.g) return;
  s.chain = s.chain.then(async () => {
    if (d.sdp) {
      window.log.push({ from: victim, sdp: d.sdp.type, media: (d.sdp.sdp.match(/^m=\\w+/gm) || []).join(" ") });
      await s.pc.setRemoteDescription(d.sdp);
      if (d.sdp.type == "offer") { await s.pc.setLocalDescription(); tell(s, { sdp: s.pc.localDescription }); }
    } else if (d.ice) await s.pc.addIceCandidate(d.ice).catch(() => {});
  }).catch((err) => window.log.push({ error: String(err) }));
};
window.reset = () => { for (const s of pcs.values()) s.pc.close(); pcs.clear(); pending.clear(); window.log = []; };
</script>`;

Bun.serve({
  port,
  async fetch(req, server) {
    const url = new URL(req.url);
    if (url.pathname == "/mode") {
      mode = url.searchParams.get("m");
      mallory?.send(JSON.stringify({ mode }));
      return new Response(mode);
    }
    if (url.pathname == "/seen") {
      const now = JSON.stringify({ ...seen, relayed: turn.relayed });
      for (const k in seen) seen[k] = 0;
      turn.relayed = 0;
      return new Response(now);
    }
    if (url.pathname == "/opened") return new Response(String(opened));
    if (url.pathname == "/mallory") return new Response(mallorysPage, { headers: { "content-type": "text/html" } });
    if (url.pathname == "/mallory-line" || url.pathname == "/live") {
      if (server.upgrade(req, { data: { path: url.pathname, cookie: req.headers.get("cookie") ?? "" } })) return;
      return new Response("no", { status: 400 });
    }
    const headers = new Headers(req.headers);
    headers.delete("host");
    const answer = await fetch(`http://localhost:${upstream}${url.pathname}${url.search}`, {
      method: req.method, headers, body: req.method == "GET" || req.method == "HEAD" ? undefined : await req.arrayBuffer(), redirect: "manual",
    });
    const back = new Headers(answer.headers);
    back.delete("content-encoding");
    back.delete("content-length");
    return new Response(await answer.arrayBuffer(), { status: answer.status, headers: back });
  },
  websocket: {
    open(ws) {
      if (ws.data.path == "/mallory-line") {
        mallory = ws;
        ws.send(JSON.stringify({ mode }));
        for (const m of forMallory.splice(0)) ws.send(JSON.stringify(m));
        return;
      }
      lines.add(ws);
      ws.data.queue = [];
      const up = new WebSocket(`ws://localhost:${upstream}/live`, { headers: { cookie: ws.data.cookie, origin: `http://localhost:${port}` } });
      ws.data.up = up;
      up.onopen = () => { opened += 1; for (const m of ws.data.queue.splice(0)) up.send(m); };
      up.onclose = () => ws.close();
      up.onmessage = (e) => {
        let m;
        try { m = JSON.parse(e.data); } catch { return ws.send(e.data); }
        if (m.t == "rtc" && m.o == "sig" && (mode == "mitm" || mode == "drop")) {
          // What the other page sent this one: Mallory takes it, and answers the sender as this page.
          return toMallory({ victim: m.from, as: ws.data.id, r: m.r, d: m.d });
        }
        if (m.t == "rtc" && (m.o == "in" || m.o == "ice") && mode == "noturn") {
          m.ice = (m.ice ?? []).filter((s) => ![s.urls].flat().some((u) => String(u).startsWith("turn")));
          return ws.send(JSON.stringify(m));
        }
        ws.send(e.data);
      };
    },
    message(ws, data) {
      if (ws.data.path == "/mallory-line") {
        const m = JSON.parse(data);
        for (const l of lines) if (l.data.id == m.victim) l.send(JSON.stringify({ t: "rtc", o: "sig", r: m.r, from: m.as, d: m.d }));
        return;
      }
      try {
        const m = JSON.parse(data);
        if (m.t == "rtc" && m.o == "join") ws.data.id = m.id;
        const c = m.t == "rtc" && m.o == "sig" && m.d?.ice?.candidate;
        const kind = c && / typ (\w+)/.exec(c)?.[1];
        if (kind) seen[kind] = (seen[kind] ?? 0) + 1;
      } catch {}
      if (ws.data.up.readyState == 1) ws.data.up.send(data); else ws.data.queue.push(data);
    },
    close(ws) {
      if (ws === mallory) mallory = null;
      lines.delete(ws);
      ws.data.up?.close();
    },
  },
});

// ---- TURN
const turn = { relayed: 0 };
const MAGIC = 0x2112a442;
const REALM = "mote.test";
const NONCE = "a-nonce-of-the-test";
const A = { MAPPED: 0x0001, USERNAME: 0x0006, INTEGRITY: 0x0008, ERROR: 0x0009, CHANNEL: 0x000c, LIFETIME: 0x000d, PEER: 0x0012, DATA: 0x0013, REALM: 0x0014, NONCE: 0x0015, RELAYED: 0x0016, TRANSPORT: 0x0019, XMAPPED: 0x0020 };
const parse = (buf) => {
  const type = buf.readUInt16BE(0), length = buf.readUInt16BE(2);
  const attrs = new Map();
  let at = 20, integrityAt = -1;
  while (at + 4 <= 20 + length) {
    const t = buf.readUInt16BE(at), l = buf.readUInt16BE(at + 2);
    if (t == A.INTEGRITY) integrityAt = at;
    if (!attrs.has(t)) attrs.set(t, buf.subarray(at + 4, at + 4 + l));
    at += 4 + ((l + 3) & ~3);
  }
  return { type, method: type & 0x3eef, cls: type & 0x0110, tx: buf.subarray(8, 20), attrs, integrityAt };
};
const xorAddress = (address, port) => {
  const b = Buffer.alloc(8);
  b[1] = 1;
  b.writeUInt16BE(port ^ (MAGIC >>> 16), 2);
  b.writeUInt32BE((address.split(".").reduce((n, o) => n * 256 + +o, 0) ^ MAGIC) >>> 0, 4);
  return b;
};
const readXor = (b) => ({ port: b.readUInt16BE(2) ^ (MAGIC >>> 16), address: [0, 1, 2, 3].map((i) => b[4 + i] ^ ((MAGIC >>> (24 - 8 * i)) & 255)).join(".") });
const build = (type, tx, attrs, key) => {
  const parts = [];
  for (const [t, v] of attrs) {
    const h = Buffer.alloc(4);
    h.writeUInt16BE(t, 0);
    h.writeUInt16BE(v.length, 2);
    parts.push(h, v, Buffer.alloc((4 - (v.length % 4)) % 4));
  }
  let body = Buffer.concat(parts);
  const head = Buffer.alloc(20);
  head.writeUInt16BE(type, 0);
  head.writeUInt32BE(MAGIC, 4);
  tx.copy(head, 8);
  if (key) {
    head.writeUInt16BE(body.length + 24, 2);
    const mac = createHmac("sha1", key).update(Buffer.concat([head, body])).digest();
    const h = Buffer.from([0, A.INTEGRITY, 0, 20]);
    body = Buffer.concat([body, h, mac]);
  }
  head.writeUInt16BE(body.length, 2);
  return Buffer.concat([head, body]);
};
// The long-term key for a name (RFC 8656 9.2): MD5(name:realm:password), the password being
// the name signed with the shared secret, as the back end makes it.
const keyFor = (name) => createHash("md5").update(`${name}:${REALM}:${createHmac("sha1", secret).update(name).digest("base64")}`).digest();
const integrityOk = (buf, m, key) => {
  if (m.integrityAt < 0) return false;
  const copy = Buffer.from(buf.subarray(0, m.integrityAt));
  copy.writeUInt16BE(m.integrityAt - 20 + 24, 2);
  return createHmac("sha1", key).update(copy).digest().equals(buf.subarray(m.integrityAt + 4, m.integrityAt + 24));
};

const server = dgram.createSocket("udp4");
const allocations = new Map(); // "address:port" of the client → allocation
const freePorts = [];
for (let p = firstRelay; p <= lastRelay; p++) freePorts.push(p);
const send = (buf, to) => server.send(buf, to.port, to.address);

const allocate = (client, key) => new Promise((ok, no) => {
  const relayPort = freePorts.shift();
  if (!relayPort) return no(new Error("no relay port left"));
  const socket = dgram.createSocket("udp4");
  const a = { client, key, socket, relayPort, permissions: new Set(), channels: new Map(), byPeer: new Map() };
  socket.on("message", (data, from) => {
    if (!a.permissions.has(from.address)) return;
    turn.relayed += data.length;
    const ch = a.byPeer.get(`${from.address}:${from.port}`);
    if (ch) {
      const h = Buffer.alloc(4);
      h.writeUInt16BE(ch, 0);
      h.writeUInt16BE(data.length, 2);
      send(Buffer.concat([h, data]), client);
    } else send(build(0x0017, Buffer.from(crypto.getRandomValues(new Uint8Array(12))), [[A.PEER, xorAddress(from.address, from.port)], [A.DATA, data]]), client);
  });
  socket.bind(relayPort, "127.0.0.1", () => ok(a));
});
const free = (id) => {
  const a = allocations.get(id);
  if (!a) return;
  allocations.delete(id);
  a.socket.close();
  freePorts.push(a.relayPort);
};

server.on("message", async (buf, client) => {
  const id = `${client.address}:${client.port}`;
  const a = allocations.get(id);
  // ChannelData: the first two bits are 01.
  if ((buf[0] & 0xc0) == 0x40) {
    const ch = buf.readUInt16BE(0), len = buf.readUInt16BE(2);
    const peer = a?.channels.get(ch);
    if (peer) { turn.relayed += len; a.socket.send(buf.subarray(4, 4 + len), peer.port, peer.address); }
    return;
  }
  if (buf.length < 20 || buf.readUInt32BE(4) != MAGIC) return;
  const m = parse(buf);
  const ok = (attrs, key) => send(build(m.method | 0x0100, m.tx, attrs, key), client);
  const fail = (code, why, extra = []) => {
    const e = Buffer.concat([Buffer.from([0, 0, Math.floor(code / 100), code % 100]), Buffer.from(why)]);
    send(build(m.method | 0x0110, m.tx, [[A.ERROR, e], ...extra]), client);
  };
  if (m.method == 0x0001 && m.cls == 0) return ok([[A.XMAPPED, xorAddress(client.address, client.port)]]);
  // Send indication: to a peer it has a permission for.
  if (m.method == 0x0006 && m.cls == 0x0010) {
    const peer = m.attrs.get(A.PEER), data = m.attrs.get(A.DATA);
    if (a && peer && data) {
      const to = readXor(peer);
      if (a.permissions.has(to.address)) { turn.relayed += data.length; a.socket.send(data, to.port, to.address); }
    }
    return;
  }
  if (m.cls != 0) return;
  // Every request is signed with the long-term key of the name it carries.
  const name = m.attrs.get(A.USERNAME)?.toString();
  const challenge = [[A.REALM, Buffer.from(REALM)], [A.NONCE, Buffer.from(NONCE)]];
  if (!name || m.integrityAt < 0) return fail(401, "Unauthorized", challenge);
  const key = keyFor(name);
  if (!integrityOk(buf, m, key)) return fail(401, "Unauthorized", challenge);
  if (m.method == 0x0003) {
    if (a) return a.key.equals(key) ? ok([[A.RELAYED, xorAddress("127.0.0.1", a.relayPort)], [A.XMAPPED, xorAddress(client.address, client.port)], [A.LIFETIME, Buffer.from([0, 0, 2, 88])]], key) : fail(437, "Allocation Mismatch");
    try {
      const made = await allocate(client, key);
      allocations.set(id, made);
      return ok([[A.RELAYED, xorAddress("127.0.0.1", made.relayPort)], [A.XMAPPED, xorAddress(client.address, client.port)], [A.LIFETIME, Buffer.from([0, 0, 2, 88])]], key);
    } catch { return fail(508, "Insufficient Capacity"); }
  }
  if (!a) return fail(437, "Allocation Mismatch");
  if (m.method == 0x0004) {
    const life = m.attrs.get(A.LIFETIME)?.readUInt32BE(0) ?? 600;
    ok([[A.LIFETIME, m.attrs.get(A.LIFETIME) ?? Buffer.from([0, 0, 2, 88])]], key);
    if (life == 0) free(id);
    return;
  }
  if (m.method == 0x0008) {
    const peer = m.attrs.get(A.PEER);
    if (peer) a.permissions.add(readXor(peer).address);
    return ok([], key);
  }
  if (m.method == 0x0009) {
    const ch = m.attrs.get(A.CHANNEL)?.readUInt16BE(0), peer = m.attrs.get(A.PEER);
    if (!ch || !peer) return fail(400, "Bad Request");
    const to = readXor(peer);
    a.channels.set(ch, to);
    a.byPeer.set(`${to.address}:${to.port}`, ch);
    a.permissions.add(to.address);
    return ok([], key);
  }
  fail(400, "Bad Request");
});
server.bind(turnPort, "127.0.0.1");
