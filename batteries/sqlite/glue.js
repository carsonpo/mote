// SQLite, driven without Emscripten's JavaScript. `sqlite3.wasm` is the
// SQLite project's own build (see README.md for the pinned version and its
// hash); it imports a memory and 34 functions, nearly all of them for a file
// system. Databases here live in memory and are saved as whole files by the
// caller, so every file call says "no such thing" and SQLite never asks
// twice. What is used is the C API as it is exported.
//
// SQG(bytes of the wasm, or the module compiled) -> {open, load, run, batch, save, close, version,
// dirty}; `dirty` is set by any statement that is not read-only.
// A database is a number. Values cross as JavaScript's: null, numbers,
// strings, Uint8Array (blobs); an integer past 2^53 comes back as a string.
const SQG = async (wasm) => {
  const memory = new WebAssembly.Memory({ initial: 256, maximum: 32768 });
  const no = () => -52; // -ENOSYS, for syscalls; WASI ones return 52 (ENOSYS) too
  const env = new Proxy({
    memory,
    emscripten_date_now: () => Date.now(),
    emscripten_get_now: () => performance.now(),
    _emscripten_get_now_is_monotonic: () => 1,
    emscripten_resize_heap: (want) => {
      const have = memory.buffer.byteLength;
      if (want >>> 0 <= have) return 1;
      try { memory.grow(Math.ceil(((want >>> 0) - have) / 65536)); return 1; } catch { return 0; }
    },
    _tzset_js: () => {},
    _localtime_js: (t, tm) => {
      const d = new Date(Number(t) * 1000), v = new DataView(memory.buffer), y0 = new Date(d.getFullYear(), 0, 1);
      [d.getSeconds(), d.getMinutes(), d.getHours(), d.getDate(), d.getMonth(), d.getFullYear() - 1900, d.getDay(), Math.floor((d - y0) / 864e5), 0, -d.getTimezoneOffset() * 60].forEach((x, i) => v.setInt32(tm + i * 4, x, true));
    },
    _mmap_js: () => -52,
    _munmap_js: () => -52,
  }, { get: (t, k) => t[k] ?? no });
  const wasi = new Proxy({ environ_sizes_get: (n, s) => { const v = new DataView(memory.buffer); v.setUint32(n, 0, true); v.setUint32(s, 0, true); return 0; }, environ_get: () => 0 }, { get: (t, k) => t[k] ?? (() => 52) });
  const x = (await WebAssembly.instantiate(wasm.byteLength === undefined ? wasm : await WebAssembly.compile(wasm), { env, wasi_snapshot_preview1: wasi })).exports;
  x.__wasm_call_ctors?.();
  const enc = new TextEncoder, dec = new TextDecoder;
  const u8 = () => new Uint8Array(memory.buffer), dv = () => new DataView(memory.buffer);
  const cstr = (s) => { const b = enc.encode(s), p = x.sqlite3_malloc(b.length + 1); u8().set(b, p); u8()[p + b.length] = 0; return [p, b.length]; };
  const str = (p) => { if (!p) return ""; const m = u8(); let e = p; while (m[e]) e++; return dec.decode(m.slice(p, e)); };
  const slot = x.sqlite3_malloc(16);
  const fail = (db, what) => { throw Error(`sql: ${db ? str(x.sqlite3_errmsg(db)) : what}`); };
  if (x.sqlite3_initialize()) fail(0, "SQLite did not start");
  const open = () => {
    const [name] = cstr(":memory:");
    const rc = x.sqlite3_open_v2(name, slot, 6, 0); // READWRITE | CREATE
    x.sqlite3_free(name);
    const db = dv().getUint32(slot, true);
    if (rc) fail(db, "could not open");
    run(db, "PRAGMA temp_store=memory", []);
    run(db, "PRAGMA foreign_keys=on", []);
    return db;
  };
  // One statement after another until the text runs out; the rows of the last that gave any.
  const run = (db, sql, params) => {
    const [text, len] = cstr(sql);
    let at = text, rows = [], bound = 0;
    try {
      while (at < text + len) {
        if (x.sqlite3_prepare_v2(db, at, text + len - at, slot, slot + 4)) fail(db);
        const st = dv().getUint32(slot, true);
        at = dv().getUint32(slot + 4, true);
        if (!st) continue;
        if (!x.sqlite3_stmt_readonly(st)) api.dirty = true;
        try {
          const n = x.sqlite3_bind_parameter_count(st);
          for (let i = 1; i <= n; i++) {
            const v = params?.[bound++];
            let rc = 0;
            if (v == null) rc = x.sqlite3_bind_null(st, i);
            else if (typeof v == "number") rc = Number.isInteger(v) && Math.abs(v) < 2 ** 53 ? x.sqlite3_bind_int64(st, i, BigInt(v)) : x.sqlite3_bind_double(st, i, v);
            else if (typeof v == "boolean") rc = x.sqlite3_bind_int64(st, i, v ? 1n : 0n);
            else if (typeof v == "bigint") rc = x.sqlite3_bind_int64(st, i, v);
            else if (ArrayBuffer.isView(v)) { const p = x.sqlite3_malloc(v.length || 1); u8().set(v, p); rc = x.sqlite3_bind_blob(st, i, p, v.length, -1); x.sqlite3_free(p); }
            else { const [p, l] = cstr(typeof v == "string" ? v : JSON.stringify(v)); rc = x.sqlite3_bind_text(st, i, p, l, -1); x.sqlite3_free(p); } // -1: SQLITE_TRANSIENT, it takes a copy
            if (rc) fail(db);
          }
          const cols = x.sqlite3_column_count(st), names = [];
          for (let c = 0; c < cols; c++) names.push(str(x.sqlite3_column_name(st, c)));
          const got = [];
          for (;;) {
            const rc = x.sqlite3_step(st);
            if (rc == 101) break; // DONE
            if (rc != 100) fail(db); // ROW
            const row = {};
            for (let c = 0; c < cols; c++) {
              const t = x.sqlite3_column_type(st, c);
              if (t == 1) { const b = x.sqlite3_column_int64(st, c); row[names[c]] = b >= -(2n ** 53n) && b <= 2n ** 53n ? Number(b) : b.toString(); }
              else if (t == 2) row[names[c]] = x.sqlite3_column_double(st, c);
              else if (t == 3) { const p = x.sqlite3_column_text(st, c), l = x.sqlite3_column_bytes(st, c); row[names[c]] = dec.decode(u8().slice(p, p + l)); }
              else if (t == 4) { const p = x.sqlite3_column_blob(st, c), l = x.sqlite3_column_bytes(st, c); row[names[c]] = u8().slice(p, p + l); }
              else row[names[c]] = null;
            }
            got.push(row);
          }
          if (cols) rows = got;
        } finally { x.sqlite3_finalize(st); }
      }
    } finally { x.sqlite3_free(text); }
    return rows;
  };
  // Several statements as one transaction: all of them, or none.
  const batch = (db, steps) => {
    run(db, "BEGIN IMMEDIATE", []);
    try { let last = []; for (const [sql, params] of steps) last = run(db, sql, params); run(db, "COMMIT", []); return last; }
    catch (e) { try { run(db, "ROLLBACK", []); } catch {} throw e; }
  };
  const [main] = cstr("main");
  const save = (db) => {
    const p = x.sqlite3_serialize(db, main, slot, 0);
    const n = Number(dv().getBigInt64(slot, true));
    if (!p) fail(db, "could not write the database out");
    const out = u8().slice(p, p + n);
    x.sqlite3_free(p);
    return out;
  };
  // A database from a file's bytes. SQLite owns the copy and may grow it.
  const load = (bytes) => {
    if (bytes.length < 100 || dec.decode(bytes.slice(0, 15)) != "SQLite format 3") throw Error("sql: this is not a SQLite database");
    const db = open(), p = x.sqlite3_malloc64(BigInt(bytes.length));
    if (!p) fail(0, "not enough memory");
    u8().set(bytes, p);
    if (x.sqlite3_deserialize(db, main, p, BigInt(bytes.length), BigInt(bytes.length), 3)) fail(db); // FREEONCLOSE | RESIZEABLE
    run(db, "PRAGMA foreign_keys=on", []);
    return db;
  };
  const api = { open, load, run, batch, save, close: (db) => { x.sqlite3_close_v2(db); }, version: () => str(x.sqlite3_libversion()), dirty: false };
  return api;
};
