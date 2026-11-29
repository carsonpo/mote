// A stand-in Redis for tests/all.sh real_svc_redis: RESP2 and RESP3 over TCP (and TLS), and
// Upstash's REST API over HTTP, on one store. It knows the commands extensions/redis sends, and
// runs the extension's three scripts (by their text) as Redis would run their Lua; it has never
// been compared with a real server's traffic.
//
//   node tests/redis_standin.mjs <port> <TLS port> <REST port> <log file>
//
// It asks for a password (user "default" or "app", password "hunter2"; the REST token is
// "upstash-token"). After `CLIENT SETNAME split`, every reply goes a byte at a time;
// `MOTE.DROP` closes the connection without a reply; `MOTE.OLD` makes the next connections
// answer HELLO as a server older than 6 does.
import net from "node:net";
import tls from "node:tls";
import http from "node:http";
import fs from "node:fs";

const [port, tlsPort, restPort, logFile] = process.argv.slice(2);
const here = new URL(".", import.meta.url).pathname;
const cert = fs.readFileSync(here + "fixtures/tls/cert.pem"), key = fs.readFileSync(here + "fixtures/tls/key.pem");
fs.writeFileSync(logFile, "");
const log = (o) => fs.appendFileSync(logFile, JSON.stringify(o) + "\n");
const users = { default: "hunter2", app: "hunter2" };
let old = false;

const store = new Map(); // key -> {type, value, expires}
const subs = new Set();
const now = () => Date.now();
const get = (k) => { const e = store.get(k); if (e && e.expires && e.expires <= now()) { store.delete(k); return undefined; } return e; };
const typed = (k, type, make) => { let e = get(k); if (!e) { e = { type, value: make() }; store.set(k, e); } if (e.type !== type) throw new Error("WRONGTYPE Operation against a key holding the wrong kind of value"); return e; };
let streamSeq = 0;

const LIMIT = "redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', ARGV[1] - ARGV[2]) local n = redis.call('ZCARD', KEYS[1]) local allowed = 0 if n < tonumber(ARGV[3]) then redis.call('ZADD', KEYS[1], ARGV[1], ARGV[4]) n = n + 1 allowed = 1 end redis.call('PEXPIRE', KEYS[1], ARGV[2]) local first = redis.call('ZRANGE', KEYS[1], 0, 0, 'WITHSCORES') return {allowed, n, first[2] or ARGV[1]}";
const LOCK = "if redis.call('SET', KEYS[1], ARGV[1], 'NX', 'PX', ARGV[2]) then return redis.call('INCR', KEYS[2]) end return false";
const UNLOCK = "if redis.call('GET', KEYS[1]) == ARGV[1] then return redis.call('DEL', KEYS[1]) end return 0";
const EXTEND = "if redis.call('GET', KEYS[1]) == ARGV[1] then return redis.call('PEXPIRE', KEYS[1], ARGV[2]) end return 0";

class Reply { constructor(v) { this.v = v; } }
const err = (s) => { const e = new Error(s); e.redis = true; return e; };
const map = (o) => ({ map: o });
const zsorted = (z) => [...z.entries()].sort((a, b) => a[1] - b[1] || (a[0] < b[0] ? -1 : 1));

function run(args, conn) {
  const name = String(args[0]).toUpperCase();
  const a = args.slice(1).map(String);
  switch (name) {
    case "PING": return a[0] ?? { simple: "PONG" };
    case "SELECT": return { simple: "OK" };
    case "GET": { const e = get(a[0]); if (e && e.type !== "string") throw err("WRONGTYPE Operation against a key holding the wrong kind of value"); return e ? e.value : null; }
    case "SET": {
      const opts = a.slice(2).map((x) => x.toUpperCase());
      const e = get(a[0]);
      if (opts.includes("NX") && e) return null;
      if (opts.includes("XX") && !e) return null;
      let expires = 0;
      const ex = opts.indexOf("EX"), px = opts.indexOf("PX");
      if (ex >= 0) expires = now() + +a[2 + ex + 1] * 1000;
      if (px >= 0) expires = now() + +a[2 + px + 1];
      if (opts.includes("KEEPTTL") && e) expires = e.expires;
      store.set(a[0], { type: "string", value: a[1], expires });
      return { simple: "OK" };
    }
    case "DEL": return a.filter((k) => get(k) && store.delete(k)).length;
    case "EXISTS": return a.filter((k) => get(k)).length;
    case "INCR": case "INCRBY": {
      const e = get(a[0]) ?? { type: "string", value: "0", expires: 0 };
      const n = Number(e.value) + (name === "INCR" ? 1 : Number(a[1]));
      if (!Number.isInteger(n)) throw err("ERR value is not an integer or out of range");
      store.set(a[0], { ...e, value: String(n) });
      return n;
    }
    case "EXPIRE": case "PEXPIRE": { const e = get(a[0]); if (!e) return 0; e.expires = now() + +a[1] * (name === "EXPIRE" ? 1000 : 1); return 1; }
    case "TTL": { const e = get(a[0]); return !e ? -2 : !e.expires ? -1 : Math.ceil((e.expires - now()) / 1000); }
    case "HSET": { const h = typed(a[0], "hash", () => new Map()).value; let n = 0; for (let i = 1; i + 1 < a.length; i += 2) { if (!h.has(a[i])) n++; h.set(a[i], a[i + 1]); } return n; }
    case "HGET": return get(a[0])?.value.get(a[1]) ?? null;
    case "HDEL": { const h = get(a[0])?.value; return h ? a.slice(1).filter((f) => h.delete(f)).length : 0; }
    case "HINCRBY": { const h = typed(a[0], "hash", () => new Map()).value; const n = Number(h.get(a[1]) ?? 0) + Number(a[2]); h.set(a[1], String(n)); return n; }
    case "HGETALL": { const h = get(a[0])?.value ?? new Map(); return map(Object.fromEntries(h)); }
    case "LPUSH": case "RPUSH": { const l = typed(a[0], "list", () => []).value; for (const v of a.slice(1)) name === "LPUSH" ? l.unshift(v) : l.push(v); return l.length; }
    case "LPOP": case "RPOP": { const l = get(a[0])?.value; if (!l?.length) return null; return name === "LPOP" ? l.shift() : l.pop(); }
    case "LRANGE": { const l = get(a[0])?.value ?? []; const s = +a[1] < 0 ? l.length + +a[1] : +a[1]; const e = +a[2] < 0 ? l.length + +a[2] : +a[2]; return l.slice(s, e + 1); }
    case "LLEN": return get(a[0])?.value.length ?? 0;
    case "BLPOP": {
      for (const k of a.slice(0, -1)) { const l = get(k)?.value; if (l?.length) return [k, l.shift()]; }
      return new Promise((done) => {
        const until = now() + +a[a.length - 1] * 1000;
        const look = setInterval(() => {
          for (const k of a.slice(0, -1)) { const l = get(k)?.value; if (l?.length) { clearInterval(look); return done([k, l.shift()]); } }
          if (now() >= until) { clearInterval(look); done(conn?.resp === 3 ? { nil: true } : { nilArray: true }); }
        }, 10);
      });
    }
    case "SADD": { const s = typed(a[0], "set", () => new Set()).value; let n = 0; for (const m of a.slice(1)) if (!s.has(m)) { s.add(m); n++; } return n; }
    case "SREM": { const s = get(a[0])?.value; return s ? a.slice(1).filter((m) => s.delete(m)).length : 0; }
    case "SMEMBERS": return { set: [...(get(a[0])?.value ?? [])].sort() };
    case "SISMEMBER": return get(a[0])?.value.has(a[1]) ? 1 : 0;
    case "ZADD": { const z = typed(a[0], "zset", () => new Map()).value; let n = 0; for (let i = 1; i + 1 < a.length; i += 2) { if (!z.has(a[i + 1])) n++; z.set(a[i + 1], Number(a[i])); } return n; }
    case "ZINCRBY": { const z = typed(a[0], "zset", () => new Map()).value; const s = (z.get(a[2]) ?? 0) + Number(a[1]); z.set(a[2], s); return { double: s }; }
    case "ZSCORE": { const s = get(a[0])?.value.get(a[1]); return s === undefined ? null : { double: s }; }
    case "ZREM": { const z = get(a[0])?.value; return z ? a.slice(1).filter((m) => z.delete(m)).length : 0; }
    case "ZCARD": return get(a[0])?.value.size ?? 0;
    case "ZREMRANGEBYSCORE": { const z = get(a[0])?.value; if (!z) return 0; const lo = a[1] === "-inf" ? -Infinity : +a[1], hi = +a[2]; let n = 0; for (const [m, s] of [...z]) if (s >= lo && s <= hi) { z.delete(m); n++; } return n; }
    case "ZRANGE": {
      const z = get(a[0])?.value ?? new Map();
      const opts = a.slice(3).map((x) => x.toUpperCase());
      let items = zsorted(z);
      if (opts.includes("BYSCORE")) items = items.filter(([, s]) => s >= +a[1] && s <= +a[2]);
      else {
        if (opts.includes("REV")) items.reverse();
        const s = +a[1] < 0 ? items.length + +a[1] : +a[1]; const e = +a[2] < 0 ? items.length + +a[2] : +a[2];
        items = items.slice(s, e + 1);
      }
      if (!opts.includes("WITHSCORES")) return items.map(([m]) => m);
      return { scored: items };
    }
    case "XADD": {
      const x = typed(a[0], "stream", () => ({ entries: [], groups: new Map() })).value;
      let i = 1; let maxlen = 0;
      if (a[i].toUpperCase() === "MAXLEN") { i += a[i + 1] === "~" ? 2 : 1; maxlen = +a[i]; i++; }
      const id = `${1700000000000 + ++streamSeq}-0`;
      i++;
      x.entries.push([id, a.slice(i)]);
      if (maxlen) x.entries.splice(0, Math.max(0, x.entries.length - maxlen));
      return id;
    }
    case "XLEN": return get(a[0])?.value.entries.length ?? 0;
    case "XRANGE": { const x = get(a[0])?.value; const n = a[3] ? +a[4] : Infinity; return (x?.entries ?? []).slice(0, n).map(([id, f]) => [id, f]); }
    case "XGROUP": {
      if (a[0].toUpperCase() !== "CREATE") throw err("ERR syntax error");
      const x = typed(a[1], "stream", () => ({ entries: [], groups: new Map() })).value;
      if (x.groups.has(a[2])) throw err("BUSYGROUP Consumer Group name already exists");
      x.groups.set(a[2], { last: a[3] === "$" ? x.entries.length : 0, pending: new Set() });
      return { simple: "OK" };
    }
    case "XREADGROUP": {
      const g = a[1], count = +a[a.indexOf("COUNT") + 1] || Infinity; const s = a[a.indexOf("STREAMS") + 1];
      const x = get(s)?.value; const group = x?.groups.get(g);
      if (!group) throw err(`NOGROUP No such key '${s}' or consumer group '${g}' in XREADGROUP with GROUP option`);
      const out = x.entries.slice(group.last, group.last + count);
      group.last += out.length;
      for (const [id] of out) group.pending.add(id);
      if (!out.length) return conn?.resp === 3 ? { nil: true } : { nilArray: true };
      return conn?.resp === 3 ? map({ [s]: out }) : [[s, out]];
    }
    case "XACK": { const group = get(a[0])?.value.groups.get(a[1]); return group ? a.slice(2).filter((id) => group.pending.delete(id)).length : 0; }
    case "PUBLISH": { let n = 0; for (const s of subs) if (s.channels.has(a[0]) || [...s.patterns].some((p) => new RegExp("^" + p.replace(/[.]/g, "\\.").replace(/\*/g, ".*") + "$").test(a[0]))) { n++; s.deliver(a[0], a[1]); } return n; }
    case "EVAL": {
      const script = a[0], nkeys = +a[1], keys = a.slice(2, 2 + nkeys), argv = a.slice(2 + nkeys);
      log({ eval: script === LIMIT ? "limit" : script === LOCK ? "lock" : script === UNLOCK ? "unlock" : script === EXTEND ? "extend" : "other" });
      if (script === LIMIT) {
        const [at, win, most, member] = argv; const z = typed(keys[0], "zset", () => new Map()).value;
        for (const [m, s] of [...z]) if (s <= +at - +win) z.delete(m);
        let allowed = 0;
        if (z.size < +most) { z.set(member, +at); allowed = 1; }
        get(keys[0]).expires = now() + +win;
        const first = zsorted(z)[0];
        return [allowed, z.size, String(first ? first[1] : at)];
      }
      if (script === LOCK) { if (get(keys[0])) return null; store.set(keys[0], { type: "string", value: argv[0], expires: now() + +argv[1] }); return run(["INCR", keys[1]]); }
      if (script === UNLOCK) return get(keys[0])?.value === argv[0] ? run(["DEL", keys[0]]) : 0;
      if (script === EXTEND) return get(keys[0])?.value === argv[0] ? run(["PEXPIRE", keys[0], argv[1]]) : 0;
      throw err("ERR the stand-in runs only extensions/redis's own scripts");
    }
    case "MOTE.OLD": old = true; return { simple: "OK" };
  }
  throw err(`ERR unknown command '${args[0]}', with args beginning with: ${a.slice(0, 2).map((x) => `'${x}'`).join(" ")}`);
}

// ---- RESP
function encode(v, resp) {
  if (v instanceof Error) return Buffer.from(`-${v.message}\r\n`);
  if (v === null || v === undefined) return Buffer.from(resp === 3 ? "_\r\n" : "$-1\r\n");
  if (v.nil) return Buffer.from("_\r\n");
  if (v.nilArray) return Buffer.from("*-1\r\n");
  if (v.simple) return Buffer.from(`+${v.simple}\r\n`);
  if (typeof v === "number") return Buffer.from(`:${v}\r\n`);
  if (v.double !== undefined) return resp === 3 ? Buffer.from(`,${v.double}\r\n`) : encode(String(v.double), resp);
  if (typeof v === "string") return Buffer.concat([Buffer.from(`$${Buffer.byteLength(v)}\r\n`), Buffer.from(v), Buffer.from("\r\n")]);
  if (Array.isArray(v)) return Buffer.concat([Buffer.from(`*${v.length}\r\n`), ...v.map((x) => encode(x, resp))]);
  if (v.map) { const ks = Object.keys(v.map); return resp === 3 ? Buffer.concat([Buffer.from(`%${ks.length}\r\n`), ...ks.flatMap((k) => [encode(k, resp), encode(v.map[k], resp)])]) : encode(ks.flatMap((k) => [k, v.map[k]]), resp); }
  if (v.set) return resp === 3 ? Buffer.concat([Buffer.from(`~${v.set.length}\r\n`), ...v.set.map((x) => encode(x, resp))]) : encode(v.set, resp);
  if (v.scored) return resp === 3 ? encode(v.scored.map(([m, s]) => [m, { double: s }]), resp) : encode(v.scored.flatMap(([m, s]) => [m, String(s)]), resp);
  if (v.push) return Buffer.concat([Buffer.from(`${resp === 3 ? ">" : "*"}${v.push.length}\r\n`), ...v.push.map((x) => encode(x, resp))]);
  return encode(String(v), resp);
}

function session(socket) {
  const conn = { resp: 2, authed: false, user: "", split: false, multi: null };
  let buf = Buffer.alloc(0);
  let chain = Promise.resolve();
  const send = (b) => { if (!conn.split) return socket.write(b); for (let i = 0; i < b.length; i++) socket.write(b.subarray(i, i + 1)); };
  const sub = { channels: new Set(), patterns: new Set(), deliver: (ch, m) => send(encode({ push: ["message", ch, m] }, conn.resp)) };
  socket.on("data", (d) => {
    buf = Buffer.concat([buf, d]);
    while (true) {
      const cmd = parse();
      if (!cmd) return;
      chain = chain.then(() => handle(cmd));
    }
  });
  socket.on("error", () => {});
  socket.on("close", () => subs.delete(sub));
  function parse() {
    if (!buf.length || buf[0] !== 42) return null;
    let at = buf.indexOf("\r\n");
    if (at < 0) return null;
    const n = +buf.toString("utf8", 1, at);
    let i = at + 2; const out = [];
    for (let k = 0; k < n; k++) {
      const e = buf.indexOf("\r\n", i);
      if (e < 0) return null;
      const len = +buf.toString("utf8", i + 1, e);
      if (buf.length < e + 2 + len + 2) return null;
      out.push(buf.toString("utf8", e + 2, e + 2 + len));
      i = e + 2 + len + 2;
    }
    buf = buf.subarray(i);
    return out;
  }
  async function handle(cmd) {
    const name = cmd[0].toUpperCase();
    log({ cmd: name === "HELLO" || name === "AUTH" ? cmd.map((x) => (x === "hunter2" ? "<password>" : x)) : cmd.slice(0, 3), resp: conn.resp, tls: socket instanceof tls.TLSSocket });
    if (name === "HELLO") {
      if (old) return send(encode(err(`ERR unknown command 'HELLO', with args beginning with: '${cmd[1] ?? ""}'`), 2));
      const ai = cmd.findIndex((x) => x.toUpperCase() === "AUTH");
      if (ai > 0) { if (users[cmd[ai + 1]] !== cmd[ai + 2]) return send(encode(err("WRONGPASS invalid username-password pair or user is disabled."), 2)); conn.authed = true; }
      if (!conn.authed) return send(encode(err("NOAUTH HELLO must be called with the client already authenticated, otherwise the HELLO <proto> AUTH <user> <pass> option can be used to authenticate the client and select the RESP protocol version at the same time"), 2));
      conn.resp = +cmd[1];
      return send(encode({ map: { server: "redis", version: "7.2.4", proto: conn.resp, mode: "standalone" } }, conn.resp));
    }
    if (name === "AUTH") { const [u, p] = cmd.length === 2 ? ["default", cmd[1]] : [cmd[1], cmd[2]]; if (users[u] !== p) return send(encode(err("WRONGPASS invalid username-password pair or user is disabled."), conn.resp)); conn.authed = true; return send(encode({ simple: "OK" }, conn.resp)); }
    if (!conn.authed) return send(encode(err("NOAUTH Authentication required."), conn.resp));
    if (name === "CLIENT") { if (cmd[2] === "split") conn.split = true; return send(encode({ simple: "OK" }, conn.resp)); }
    if (name === "MOTE.DROP") return socket.destroy();
    if (name === "MULTI") { conn.multi = []; return send(encode({ simple: "OK" }, conn.resp)); }
    if (name === "EXEC") { const q = conn.multi; conn.multi = null; if (q.aborted) return send(encode(err("EXECABORT Transaction discarded because of previous errors."), conn.resp)); const out = []; for (const c of q) { try { out.push(await run(c, conn)); } catch (e) { out.push(e); } } return send(encode(out, conn.resp)); }
    if (conn.multi) { if (!KNOWN.has(name)) { conn.multi.aborted = true; return send(encode(err(`ERR unknown command '${cmd[0]}'`), conn.resp)); } conn.multi.push(cmd); return send(encode({ simple: "QUEUED" }, conn.resp)); }
    if (name === "SUBSCRIBE" || name === "PSUBSCRIBE") {
      subs.add(sub);
      for (const c of cmd.slice(1)) { (name === "SUBSCRIBE" ? sub.channels : sub.patterns).add(c); send(encode({ push: [name.toLowerCase(), c, sub.channels.size + sub.patterns.size] }, conn.resp)); }
      sub.deliver = (ch, m) => { const p = [...sub.patterns].find((p) => new RegExp("^" + p.replace(/[.]/g, "\\.").replace(/\*/g, ".*") + "$").test(ch)); send(encode({ push: p && !sub.channels.has(ch) ? ["pmessage", p, ch, m] : ["message", ch, m] }, conn.resp)); };
      return;
    }
    try { send(encode(await run(cmd, conn), conn.resp)); } catch (e) { send(encode(e, conn.resp)); }
  }
}
const KNOWN = new Set(["GET", "SET", "DEL", "INCR", "INCRBY", "HSET", "HGET", "EXPIRE", "LPUSH", "RPUSH", "SADD", "ZADD"]);

net.createServer(session).listen(+port, "127.0.0.1");
tls.createServer({ cert, key }, session).listen(+tlsPort, "127.0.0.1");

// ---- Upstash's REST API: a command as a JSON list, the answer {result} or {error}.
const rest = (v) => (v instanceof Error ? { error: v.message } : { result: plain(v) });
const plain = (v) => (v === null || v === undefined || v.nil || v.nilArray ? null : Array.isArray(v) ? v.map(plain) : v.simple ? v.simple : v.double !== undefined ? String(v.double) : v.map ? Object.entries(v.map).flat() : v.set ? v.set : v.scored ? v.scored.flatMap(([m, s]) => [m, String(s)]) : Array.isArray(v) ? v.map(plain) : v);
http.createServer(async (req, res) => {
  let body = "";
  for await (const c of req) body += c;
  const out = (status, o) => { res.writeHead(status, { "content-type": "application/json" }); res.end(JSON.stringify(o)); };
  log({ rest: req.url, auth: req.headers.authorization === "Bearer upstash-token" ? "the token" : req.headers.authorization ?? "none" });
  if (req.headers.authorization !== "Bearer upstash-token") return out(401, { error: "Unauthorized" });
  const cmds = JSON.parse(body);
  const each = async (c) => { try { return rest(await run(c, { resp: 2 })); } catch (e) { return rest(e); } };
  if (req.url === "/pipeline") { const r = []; for (const c of cmds) r.push(await each(c)); return out(200, r); }
  if (req.url === "/multi-exec") { const r = []; for (const c of cmds) r.push(await each(c)); return out(200, r); }
  return out(200, await each(cmds));
}).listen(+restPort, "127.0.0.1");
