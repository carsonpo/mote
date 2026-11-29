// A stand-in Postgres for tests/all.sh real_svc_postgres and real_pg_live: it speaks enough
// of the wire protocol (version 3) to check what extensions/postgres sends and how it reads
// what comes back. It has never been compared byte for byte with a real server's traffic;
// what it answers is written from the protocol's documentation and from what a server 16
// prints for the same statements (real_pg_live runs the same checks against a real one).
//
//   node tests/pg_standin.mjs <port> <log file> [notls]
//
// Users: mote_scram / pencil (SCRAM-SHA-256), mote_md5 / secret (MD5), mote_plain / plain
// (cleartext), mote_forged / pencil (SCRAM, and then a server signature that is not the
// password's). An application_name of "split" has every message sent a byte at a time.
// Statements it knows are those the runs send; any other is a syntax error, as Postgres's.
import net from "node:net";
import tls from "node:tls";
import fs from "node:fs";
import crypto from "node:crypto";

const [port, logFile, tlsMode] = process.argv.slice(2);
const here = new URL(".", import.meta.url).pathname;
const cert = fs.readFileSync(here + "fixtures/tls/cert.pem"), key = fs.readFileSync(here + "fixtures/tls/key.pem");
const log = (o) => fs.appendFileSync(logFile, JSON.stringify(o) + "\n");
fs.writeFileSync(logFile, "");

const users = { mote_scram: "pencil", mote_md5: "secret", mote_plain: "plain", mote_forged: "pencil" };
const OID = { bool: 16, bytea: 17, int8: 20, int2: 21, int4: 23, text: 25, json: 114, float8: 701, date: 1082, timestamp: 1114, timestamptz: 1184, numeric: 1700, uuid: 2950, jsonb: 3802, int4a: 1007, texta: 1009, void: 2278 };

// The data: schemas, each with tables of rows; a transaction works on a copy.
let store = { schemas: {} };
const listeners = new Set();
const backends = new Map();
let nextPid = 1000;

const int32 = (n) => { const b = Buffer.alloc(4); b.writeInt32BE(n); return b; };
const int16 = (n) => { const b = Buffer.alloc(2); b.writeInt16BE(n); return b; };
const cstr = (s) => Buffer.concat([Buffer.from(s, "utf8"), Buffer.from([0])]);
const msg = (type, body = Buffer.alloc(0)) => Buffer.concat([Buffer.from(type), int32(body.length + 4), body]);
const errorMsg = (f, type = "E") => msg(type, Buffer.concat([...Object.entries({ S: "ERROR", V: "ERROR", ...f }).map(([k, v]) => cstr(k + v)), Buffer.from([0])]));
const rowDesc = (cols) => msg("T", Buffer.concat([int16(cols.length), ...cols.map(([name, oid]) => Buffer.concat([cstr(name), int32(0), int16(0), int32(oid), int16(-1), int32(-1), int16(0)]))]));
const dataRow = (vals) => msg("D", Buffer.concat([int16(vals.length), ...vals.map((v) => (v == null ? int32(-1) : Buffer.concat([int32(Buffer.byteLength(v)), Buffer.from(v, "utf8")])))]));
const complete = (tag) => msg("C", cstr(tag));

// ---- What a few types look like as Postgres writes them
const jsonbText = (v) => (v === null ? "null" : Array.isArray(v) ? `[${v.map(jsonbText).join(", ")}]` : typeof v === "object" ? `{${Object.keys(v).sort((a, b) => a.length - b.length || (a < b ? -1 : 1)).map((k) => `${JSON.stringify(k)}: ${jsonbText(v[k])}`).join(", ")}}` : JSON.stringify(v));
const arrayIn = (t) => { const out = []; let i = 1; while (i < t.length - 1) { if (t[i] === ",") { i++; continue; } if (t[i] === '"') { let w = ""; i++; while (t[i] !== '"') { if (t[i] === "\\") i++; w += t[i++]; } i++; out.push(w); } else { let e = i; while (e < t.length - 1 && t[e] !== ",") e++; const w = t.slice(i, e); out.push(w === "NULL" ? null : w); i = e; } } return out; };
const arrayOut = (xs) => `{${xs.map((x) => (x === null ? "NULL" : /^[^",{}\\\s]+$/.test(x) && x !== "NULL" ? x : `"${x.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`)).join(",")}}`;
const tsOut = (ms) => { const d = new Date(ms).toISOString(); const frac = d.slice(19, 23).replace(/\.?0+$/, ""); return `${d.slice(0, 10)} ${d.slice(11, 19)}${frac}+00`; };

// ---- SCRAM, the server's side (RFC 5802 / 7677)
const H = (b) => crypto.createHash("sha256").update(b).digest();
const HM = (k, b) => crypto.createHmac("sha256", k).update(b).digest();

function session(socket0) {
  let socket = socket0;
  let buf = Buffer.alloc(0);
  let started = false, user = "", app = "", options = "", pid = nextPid++, secret = crypto.randomInt(1 << 30);
  let auth = null, ready = false, split = false;
  let tx = null; // a copy of the store, with its savepoints
  let failedTx = false;
  const statements = new Map();
  let portal = null;
  let skipping = false;
  let copying = null;
  let running = null;
  let stmtTimeout = 0;
  backends.set(pid, { cancel: () => running?.cancel("canceling statement due to user request") });
  const send = (b) => {
    if (!split) return socket.write(b);
    for (let i = 0; i < b.length; i++) socket.write(b.subarray(i, i + 1));
  };
  const fail = (f) => send(errorMsg(f));
  let dropped = false;
  const readyFor = () => dropped || send(msg("Z", Buffer.from(tx ? (failedTx ? "E" : "T") : "I")));
  const data = () => tx ?? store;

  function onData(chunk) {
    buf = Buffer.concat([buf, chunk]);
    while (true) {
      if (!started) {
        if (buf.length < 4) return;
        const len = buf.readInt32BE(0);
        if (buf.length < len) return;
        const body = buf.subarray(4, len);
        buf = buf.subarray(len);
        const code = body.readInt32BE(0);
        if (code === 80877103) {
          log({ ssl: true });
          if (tlsMode === "notls") { socket.write("N"); continue; }
          socket.write("S");
          socket.removeListener("data", onData);
          const t = new tls.TLSSocket(socket, { isServer: true, cert, key });
          t.on("data", onData);
          t.on("error", () => {});
          socket = t;
          return;
        }
        if (code === 80877102) {
          const target = body.readInt32BE(4), k = body.readInt32BE(8);
          log({ cancel: target, right: backends.get(target)?.secret === k });
          if (backends.get(target)?.secret === k) backends.get(target).cancel();
          socket.end();
          return;
        }
        const parts = body.subarray(4).toString("utf8").split("\0");
        const p = {};
        for (let i = 0; i + 1 < parts.length; i += 2) if (parts[i]) p[parts[i]] = parts[i + 1];
        started = true;
        user = p.user; app = p.application_name ?? ""; options = p.options ?? "";
        split = app === "split";
        const m = /statement_timeout=(\d+)/.exec(options);
        stmtTimeout = m ? +m[1] : 0;
        log({ startup: p, tls: socket instanceof tls.TLSSocket });
        backends.get(pid).secret = secret;
        if (user === "mote_scram" || user === "mote_forged") {
          auth = { kind: "scram" };
          const mech = Buffer.concat([cstr("SCRAM-SHA-256"), Buffer.from([0])]);
          send(msg("R", Buffer.concat([int32(10), mech])));
        } else if (user === "mote_md5") {
          auth = { kind: "md5", salt: crypto.randomBytes(4) };
          send(msg("R", Buffer.concat([int32(5), auth.salt])));
        } else if (user === "mote_plain") {
          auth = { kind: "plain" };
          send(msg("R", int32(3)));
        } else {
          fail({ C: "28000", M: `role "${user}" does not exist` });
          socket.end();
          return;
        }
        continue;
      }
      if (buf.length < 5) return;
      const type = String.fromCharCode(buf[0]);
      const len = buf.readInt32BE(1);
      if (buf.length < len + 1) return;
      const body = buf.subarray(5, len + 1);
      buf = buf.subarray(len + 1);
      if (!ready) { password(type, body); continue; }
      message(type, body);
    }
  }

  function welcome() {
    ready = true;
    send(msg("R", int32(0)));
    for (const [k, v] of [["server_version", "16.4 (stand-in)"], ["server_encoding", "UTF8"], ["client_encoding", "UTF8"], ["DateStyle", "ISO, MDY"], ["TimeZone", "UTC"], ["integer_datetimes", "on"], ["standard_conforming_strings", "on"]]) send(msg("S", Buffer.concat([cstr(k), cstr(v)])));
    send(msg("K", Buffer.concat([int32(pid), int32(secret)])));
    readyFor();
  }
  const refused = () => { fail({ S: "FATAL", V: "FATAL", C: "28P01", M: `password authentication failed for user "${user}"` }); socket.end(); };

  function password(type, body) {
    const pw = users[user];
    if (auth.kind === "plain") return body.toString("utf8").replace(/\0$/, "") === pw ? (log({ auth: "cleartext" }), welcome()) : refused();
    if (auth.kind === "md5") {
      const inner = crypto.createHash("md5").update(pw + user).digest("hex");
      const want = "md5" + crypto.createHash("md5").update(Buffer.concat([Buffer.from(inner), auth.salt])).digest("hex");
      return body.toString("utf8").replace(/\0$/, "") === want ? (log({ auth: "md5" }), welcome()) : refused();
    }
    if (!auth.first) {
      const mech = body.toString("utf8", 0, body.indexOf(0));
      const at = body.indexOf(0) + 1;
      const n = body.readInt32BE(at);
      const first = body.toString("utf8", at + 4, at + 4 + n);
      const bare = first.slice(first.indexOf(",", first.indexOf(",") + 1) + 1);
      const nonce = /r=([^,]+)/.exec(bare)[1];
      auth.salt = crypto.randomBytes(16);
      auth.iterations = 4096;
      auth.nonce = nonce + crypto.randomBytes(18).toString("base64");
      auth.bare = bare;
      auth.serverFirst = `r=${auth.nonce},s=${auth.salt.toString("base64")},i=${auth.iterations}`;
      auth.first = first;
      log({ scram: mech, gs2: first.slice(0, first.indexOf(bare)), bare: bare.replace(nonce, "<nonce>") });
      return send(msg("R", Buffer.concat([int32(11), Buffer.from(auth.serverFirst)])));
    }
    const final = body.toString("utf8");
    const withoutProof = final.slice(0, final.lastIndexOf(",p="));
    const proof = Buffer.from(final.slice(final.lastIndexOf(",p=") + 3), "base64");
    const salted = crypto.pbkdf2Sync(pw, auth.salt, auth.iterations, 32, "sha256");
    const clientKey = HM(salted, "Client Key"), storedKey = H(clientKey);
    const authMessage = `${auth.bare},${auth.serverFirst},${withoutProof}`;
    const signature = HM(storedKey, authMessage);
    const theirs = Buffer.from(proof.map((b, i) => b ^ signature[i]));
    const nonceOk = withoutProof === `c=biws,r=${auth.nonce}`;
    log({ scramFinal: nonceOk ? "c=biws,r=<nonce>" : withoutProof, proofHolds: H(theirs).equals(storedKey) });
    if (!nonceOk || !H(theirs).equals(storedKey)) return refused();
    let serverSig = HM(HM(salted, "Server Key"), authMessage).toString("base64");
    if (user === "mote_forged") serverSig = Buffer.alloc(32, 7).toString("base64");
    send(msg("R", Buffer.concat([int32(12), Buffer.from(`v=${serverSig}`)])));
    welcome();
  }

  function message(type, body) {
    if (copying && type !== "d" && type !== "c" && type !== "f") return;
    switch (type) {
      case "Q": {
        const sql = body.toString("utf8").replace(/\0$/, "");
        log({ simple: sql });
        const r = run(sql, []);
        if (r === "copy") return;
        Promise.resolve(r).then((r) => { answer(r, true); readyFor(); });
        return;
      }
      case "P": {
        if (skipping) return;
        const name = body.toString("utf8", 0, body.indexOf(0));
        const rest = body.subarray(body.indexOf(0) + 1);
        const sql = rest.toString("utf8", 0, rest.indexOf(0));
        log({ parse: name, sql });
        if (name && statements.has(name)) { skipping = true; return fail({ C: "42P05", M: `prepared statement "${name}" already exists` }); }
        statements.set(name, sql);
        return send(msg("1"));
      }
      case "B": {
        if (skipping) return;
        let at = body.indexOf(0) + 1;
        const name = body.toString("utf8", at, body.indexOf(0, at));
        at = body.indexOf(0, at) + 1;
        const formats = body.readInt16BE(at); at += 2 + formats * 2;
        const n = body.readInt16BE(at); at += 2;
        const params = [];
        for (let i = 0; i < n; i++) { const l = body.readInt32BE(at); at += 4; params.push(l < 0 ? null : body.toString("utf8", at, at + l)); if (l > 0) at += l; }
        if (!statements.has(name)) { skipping = true; return fail({ C: "26000", M: `prepared statement "${name}" does not exist` }); }
        portal = { sql: statements.get(name), params };
        log({ bind: name, params });
        return send(msg("2"));
      }
      case "D": return;
      case "E": {
        if (skipping) return;
        const p = portal;
        portal = null;
        pending = Promise.resolve(run(p.sql, p.params)).then((r) => answer(r, false));
        return;
      }
      case "S": {
        const was = pending;
        pending = null;
        Promise.resolve(was).then(() => { skipping = false; readyFor(); });
        return;
      }
      case "C": return send(msg("3"));
      case "H": return;
      case "d": copying.data += body.toString("utf8"); return;
      case "c": { const c = copying; copying = null; answer(copyDone(c), true); readyFor(); return; }
      case "X": socket.end(); return;
    }
  }
  let pending = null;

  // What a statement gives: {cols, rows, tag} or {error} or a promise of one.
  function answer(r, simple) {
    if (r == null) return;
    if (r.drop) { dropped = true; send(rowDesc(r.cols)); send(dataRow(r.rows[0])); socket.end(); return; }
    if (r.error) {
      if (tx) failedTx = true;
      if (r.rows) { send(rowDesc(r.cols)); for (const row of r.rows) send(dataRow(row)); }
      if (!simple) skipping = true;
      return fail(r.error);
    }
    if (r.cols) send(rowDesc(r.cols)); else if (!simple) send(msg("n"));
    for (const row of r.rows ?? []) send(dataRow(row));
    send(complete(r.tag));
  }

  function copyDone(c) {
    const lines = c.data.split("\n").filter((l) => l !== "");
    const t = table(c.schema, c.table);
    for (const line of lines) {
      const cells = []; let i = 0;
      while (i <= line.length) {
        if (line[i] === '"') { let w = ""; i++; while (i < line.length) { if (line[i] === '"' && line[i + 1] === '"') { w += '"'; i += 2; } else if (line[i] === '"') { i++; break; } else w += line[i++]; } cells.push(w); i++; }
        else { let e = line.indexOf(",", i); if (e < 0) e = line.length; cells.push(line.slice(i, e) === "" ? null : line.slice(i, e)); i = e + 1; }
      }
      const row = { id: ++data().seq, name: null, n: 0, data: null };
      c.columns.forEach((col, k) => (row[col] = col === "n" ? +cells[k] : cells[k]));
      t.push(row);
    }
    return { tag: `COPY ${lines.length}` };
  }

  function table(schema, name) {
    const s = data().schemas[schema];
    return s?.[name];
  }

  const ok = (tag, cols, rows) => ({ tag, cols, rows });
  const err = (f) => ({ error: f });

  function sleep(seconds) {
    return new Promise((done) => {
      const timer = setTimeout(() => { running = null; done(ok("SELECT 1", [["pg_sleep", OID.void]], [[""]])); }, seconds * 1000);
      const stop = (why) => { clearTimeout(timer); running = null; done(err({ C: "57014", M: why })); };
      running = { cancel: stop };
      if (stmtTimeout) setTimeout(() => running?.cancel("canceling statement due to statement timeout"), stmtTimeout);
    });
  }

  function run(sql, params) {
    if (failedTx && !/^(ROLLBACK|COMMIT)/i.test(sql)) return err({ C: "25P02", M: "current transaction is aborted, commands ignored until end of transaction block" });
    let m;
    if (/^BEGIN$/i.test(sql)) { tx = structuredClone(store); tx.saves = []; return ok("BEGIN"); }
    if (/^COMMIT$/i.test(sql)) { const was = failedTx; if (tx && !was) { const s = tx.saves; delete tx.saves; store = tx; void s; flushNotes(); } tx = null; failedTx = false; queued = []; return ok(was ? "ROLLBACK" : "COMMIT"); }
    if (/^ROLLBACK$/i.test(sql)) { tx = null; failedTx = false; queued = []; return ok("ROLLBACK"); }
    if ((m = /^SAVEPOINT "(\w+)"$/.exec(sql))) { tx.saves.push([m[1], structuredClone({ ...tx, saves: [] })]); return ok("SAVEPOINT"); }
    if ((m = /^ROLLBACK TO SAVEPOINT "(\w+)"$/.exec(sql))) { const at = tx.saves.findLastIndex((s) => s[0] === m[1]); const saves = tx.saves.slice(0, at + 1); tx = { ...structuredClone(tx.saves[at][1]), saves }; failedTx = false; return ok("ROLLBACK"); }
    if ((m = /^RELEASE SAVEPOINT "(\w+)"$/.exec(sql))) return ok("RELEASE");
    if ((m = /^LISTEN "(\w+)"$/.exec(sql))) { listeners.add({ channel: m[1], send, pid }); return ok("LISTEN"); }
    if (sql === "select pg_notify($1, $2)") { queued.push({ channel: params[0], payload: params[1] }); if (!tx) flushNotes(); return ok("SELECT 1", [["pg_notify", OID.void]], [[""]]); }
    if ((m = /^create schema "(\w+)"$/.exec(sql))) { if (data().schemas[m[1]]) return err({ C: "42P06", M: `schema "${m[1]}" already exists` }); data().schemas[m[1]] = {}; return ok("CREATE SCHEMA"); }
    if ((m = /^drop schema "(\w+)" cascade$/.exec(sql))) { delete data().schemas[m[1]]; return ok("DROP SCHEMA"); }
    if ((m = /^create table "(\w+)"\.items \(id serial primary key, name text not null unique, n int4 not null default 0, data jsonb\)$/.exec(sql))) { data().schemas[m[1]].items = []; data().seq = 0; return ok("CREATE TABLE"); }
    if ((m = /^insert into "(\w+)"\.items \(name, n, data\) values \(\$1, \$2, \$3\) returning id$/.exec(sql))) {
      const t = table(m[1], "items");
      const id = ++data().seq;
      if (params[0] == null) return err({ C: "23502", M: 'null value in column "name" of relation "items" violates not-null constraint', s: m[1], t: "items", c: "name", D: `Failing row contains (${id}, null, ${params[1]}, ${params[2] == null ? "null" : jsonbText(JSON.parse(params[2]))}).` });
      if (t.some((r) => r.name === params[0])) return err({ C: "23505", M: 'duplicate key value violates unique constraint "items_name_key"', D: `Key (name)=(${params[0]}) already exists.`, s: m[1], t: "items", n: "items_name_key" });
      t.push({ id, name: params[0], n: +params[1], data: params[2] == null ? null : JSON.parse(params[2]) });
      return ok("INSERT 0 1", [["id", OID.int4]], [[String(id)]]);
    }
    if ((m = /^select id, name, n, data from "(\w+)"\.items where n >= \$1 order by id$/.exec(sql))) {
      const rows = table(m[1], "items").filter((r) => r.n >= +params[0]).sort((a, b) => a.id - b.id);
      return ok(`SELECT ${rows.length}`, [["id", OID.int4], ["name", OID.text], ["n", OID.int4], ["data", OID.jsonb]], rows.map((r) => [String(r.id), r.name, String(r.n), r.data == null ? null : jsonbText(r.data)]));
    }
    if ((m = /^update "(\w+)"\.items set n = n \+ \$1 where name = \$2$/.exec(sql))) { const rows = table(m[1], "items").filter((r) => r.name === params[1]); rows.forEach((r) => (r.n += +params[0])); return ok(`UPDATE ${rows.length}`); }
    if ((m = /^delete from "(\w+)"\.items where name = \$1$/.exec(sql))) { const t = table(m[1], "items"); const before = t.length; data().schemas[m[1]].items = t.filter((r) => r.name !== params[0]); return ok(`DELETE ${before - data().schemas[m[1]].items.length}`); }
    if ((m = /^select count\(\*\)::int4 as n from "(\w+)"\.items$/.exec(sql))) return ok("SELECT 1", [["n", OID.int4]], [[String(table(m[1], "items").length)]]);
    if ((m = /^COPY "(\w+)"\."items" \("name", "n"\) FROM STDIN \(FORMAT csv\)$/.exec(sql))) { copying = { schema: m[1], table: "items", columns: ["name", "n"], data: "" }; send(msg("G", Buffer.concat([Buffer.from([0]), int16(2), int16(0), int16(0)]))); return "copy"; }
    if (sql === "select pg_sleep($1)") return sleep(+params[0]);
    if (sql === TYPES) return ok("SELECT 1", TYPE_COLS, [TYPE_ROW]);
    if (sql === PARAMS) {
      const [a, t, b, j, y, arr, at, nul] = params;
      return ok("SELECT 1", [["n", OID.int4], ["t", OID.text], ["b", OID.bool], ["j", OID.jsonb], ["y", OID.bytea], ["arr", OID.texta], ["at", OID.timestamptz], ["nul", OID.text]],
        [[String(+a + 1), t, b === "true" ? "t" : "f", jsonbText(JSON.parse(j)), y.toLowerCase(), arrayOut(arrayIn(arr)), tsOut(Date.parse(at)), nul]]);
    }
    if (sql === "select $1::text as said") return ok("SELECT 1", [["said", OID.text]], [[params[0]]]);
    if (sql === "select 'drop me' as x") return { drop: true, cols: [["x", OID.text]], rows: [["drop me"]] };
    if (sql === "select 'close idle' as x") { setTimeout(() => closeIdle(pid), 10); return ok("SELECT 1", [["x", OID.text]], [["close idle"]]); }
    if (sql === "select 'error after rows' as x") return { error: { C: "22012", M: "division by zero" }, cols: [["x", OID.text]], rows: [["one"], ["two"]] };
    if (sql === "select pg_backend_pid() as pid") return ok("SELECT 1", [["pid", OID.int4]], [[String(pid)]]);
    const word = sql.trim().split(/\s+/)[0];
    return err({ C: "42601", M: `syntax error at or near "${word}"`, P: "1" });
  }

  let queued = [];
  function flushNotes() {
    for (const n of queued) for (const l of listeners) if (l.channel === n.channel) l.send(msg("A", Buffer.concat([int32(pid), cstr(n.channel), cstr(n.payload)])));
    queued = [];
  }

  sessions.add({ pid, end: () => socket.destroy() });
  socket.on("data", onData);
  socket.on("error", () => {});
  socket.on("close", () => { for (const l of listeners) if (l.pid === pid) listeners.delete(l); for (const s of sessions) if (s.pid === pid) sessions.delete(s); });
}

const sessions = new Set();
// (The server closes the connections that are idle, as one does after a restart or an idle timeout.)
function closeIdle(except) { for (const s of [...sessions]) if (s.pid !== except) s.end(); }

const TYPES = `select 1::int2 as a, 2::int4 as b, 9007199254740993::int8 as c, 42::int8 as d, 1.5::float8 as e, 'NaN'::float8 as f, 12.50::numeric as g, true as h, 'x y'::text as i, '\\x0102ff'::bytea as j, '{"b":[1,"x"],"a":null}'::jsonb as k, '2026-01-02 03:04:05.678+05:30'::timestamptz as l, '2026-01-02'::date as m, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'::uuid as n, array[1,2,null]::int4[] as o, array['a','b c','d"e',null]::text[] as p, null::text as q, '2026-01-02 03:04:05'::timestamp as r, 'infinity'::timestamptz as s`;
const TYPE_COLS = [["a", OID.int2], ["b", OID.int4], ["c", OID.int8], ["d", OID.int8], ["e", OID.float8], ["f", OID.float8], ["g", OID.numeric], ["h", OID.bool], ["i", OID.text], ["j", OID.bytea], ["k", OID.jsonb], ["l", OID.timestamptz], ["m", OID.date], ["n", OID.uuid], ["o", OID.int4a], ["p", OID.texta], ["q", OID.text], ["r", OID.timestamp], ["s", OID.timestamptz]];
const TYPE_ROW = ["1", "2", "9007199254740993", "42", "1.5", "NaN", "12.50", "t", "x y", "\\x0102ff", '{"a": null, "b": [1, "x"]}', "2026-01-01 21:34:05.678+00", "2026-01-02", "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11", "{1,2,NULL}", '{a,"b c","d\\"e",NULL}', null, "2026-01-02 03:04:05", "infinity"];
const PARAMS = "select $1::int4 + 1 as n, $2::text as t, $3::bool as b, $4::jsonb as j, $5::bytea as y, $6::text[] as arr, $7::timestamptz as at, $8::text as nul";

net.createServer(session).listen(+port, "127.0.0.1");
