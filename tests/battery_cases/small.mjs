import fs from 'node:fs';
import zlib from 'node:zlib';
import { read, readText, enc, latin, cat, u32, f32, f64s, len32, hex, lits, png, unpng, by, pack, ls } from './lib.mjs';
export const S = {};   // battery → {section: fn}

// ---------------------------------------------------------------- argon2
S.argon2 = {
  rfc(t) {
    const go = (label, pwd, salt, key, ad, tt, m, p, n) => t.case(label, [pwd, salt, key, ad, enc(`t${tt} m${m} p${p} n${n}`)], (x, s) => {
      x.reset(); const at = [pwd, salt, key, ad].map(b => s.put(b)), out = s.put(new Uint8Array(n || 1));
      const c = x.hash(at[0], pwd.length, at[1], salt.length, tt, m, p, out, n, at[2], key.length, at[3], ad.length); return [c, s.bytes(out, n)];
    });
    const f = (n, v) => new Uint8Array(n).fill(v), none = new Uint8Array(0);
    go('hash', f(32, 1), f(16, 2), f(8, 3), f(12, 4), 3, 32, 4, 32); // RFC 9106 5.3
    for (const [sl, tt, m, p, n] of [[7, 1, 8, 1, 32], [0, 1, 8, 1, 32], [8, 0, 8, 1, 32], [8, 1, 7, 1, 32], [8, 1, 8, 0, 32], [8, 1, 512, 64, 32], [8, 1, 520, 65, 32], [8, 1, 8, 1, 3], [8, 1, 8, 1, 4], [8, 1, 8, 1, 0], [8, 1, 0xffffffff, 1, 32], [8, 1, 0x7fffffff, 1, 32], [8, 0xffffffff | 0, 7, 1, 32], [8, 1, 4194303, 1, 32]])
      go('hash.edge', enc('pw'), f(sl, 9), none, none, tt, m, p, n);
    for (let k = t.n_(220); k--;) go('hash', t.rbytes(t.i(200)), t.rbytes(8 + t.i(40)), t.rbytes(t.chance(.3) ? t.i(64) : 0), t.rbytes(t.chance(.3) ? t.i(200) : 0), 1 + t.i(4), 8 + t.i(200), 1 + t.i(5), 4 + t.i(t.chance(.2) ? 300 : 70));
    const hb = (x, s, m, tt) => { x.reset(); const a = s.put('correct horse'), b = s.put('saltsaltsaltsalt'), o = s.put(new Uint8Array(32)); const c = x.hash(a, 13, b, 16, tt, m, 1, o, 32, 0, 0, 0, 0); return [c, s.bytes(o, 32)]; };
    t.perf('hash 19 MiB t2', [], (x, s) => hb(x, s, 19456, 2), 5);
    t.grow('hash 1 MiB', (x, s) => hb(x, s, 1024, 1), 100);
  },
  blake2b(t) {
    const go = (d, k, n) => t.case('blake2b', [d, k, enc('n' + n)], (x, s) => { x.reset(); const a = s.put(d), b = s.put(k), o = s.put(new Uint8Array(80)); return [x.blake2b(a, d.length, b, k.length, o, n), s.bytes(o, 80)]; });
    for (const n of [0, 1, 32, 63, 64, 65, 80]) for (const k of [0, 1, 64, 65]) for (const l of [0, 1, 127, 128, 129, 255, 256, 257]) go(t.rbytes(l), t.rbytes(k), n);
    for (let k = t.n_(4000); k--;) go(t.rbytes(t.i(400)), t.rbytes(t.chance(.5) ? t.i(65) : 0), 1 + t.i(64));
    const big = t.rbytes(4 << 20); go(big, new Uint8Array(0), 64);
    t.perf('blake2b 4 MiB', [big], (x, s) => { x.reset(); const a = s.put(big), o = s.put(new Uint8Array(64)); return [x.blake2b(a, big.length, 0, 0, o, 64), s.bytes(o, 64)]; });
  },
};

// ---------------------------------------------------------------- mlkem
const M = (x, s, at, b) => new Uint8Array(x.memory.buffer, x.buffer() + at, b.length).set(b);
S.mlkem = {
  kem(t) {
    const pair = seed => t.case('pair', [seed], (x, s) => { M(x, s, 0, seed); x.pair(); return [0, s.bytes(x.buffer() + 64, 1184 + 2400)]; });
    const seal = (ek, m) => t.case('seal', [ek, m], (x, s) => { M(x, s, 0, ek); M(x, s, 1184, m); const c = x.seal(); return [c, s.bytes(x.buffer() + 1216, 1088 + 32)]; });
    const open = (dk, ct, l = 'open') => t.case(l, [dk, ct], (x, s) => { M(x, s, 0, dk); M(x, s, 2400, ct); const c = x.open(); return [c, s.bytes(x.buffer() + 3488, 32)]; });
    for (let k = t.n_(250); k--;) {
      const seed = k == 0 ? new Uint8Array(64) : k == 1 ? new Uint8Array(64).fill(255) : t.rbytes(64); const kp = pair(seed)?.[1]; if (!kp) continue;
      const ek = kp.slice(0, 1184), dk = kp.slice(1184); const c = seal(ek, t.rbytes(32))[1]; const ct = c.slice(0, 1088);
      open(dk, ct);
      const bad = ct.slice(); bad[t.i(1088)] ^= 1 << t.i(8); open(dk, bad, 'open.badct');
      const ek2 = ek.slice(); for (let j = 0; j < 1 + t.i(3); j++) ek2[t.i(1184)] = 255; seal(ek2, t.rbytes(32));
      const dk2 = dk.slice(); dk2[t.i(2400)] ^= 1 << t.i(8); open(dk2, ct, 'open.baddk');
      seal(t.rbytes(1184), t.rbytes(32)); open(t.rbytes(2400), t.rbytes(1088), 'open.baddk');
    }
    const seed = t.rbytes(64);
    t.perf('pair', [], (x, s) => { M(x, s, 0, seed); x.pair(); return 0; });
    t.perf('pair+seal', [], (x, s) => { M(x, s, 0, seed); x.pair(); const ek = s.bytes(x.buffer() + 64, 1184); M(x, s, 0, ek); M(x, s, 1184, seed.slice(32)); return x.seal(); });
    t.perf('pair+open', [], (x, s) => { M(x, s, 0, seed); x.pair(); const dk = s.bytes(x.buffer() + 1248, 2400); M(x, s, 0, dk); M(x, s, 2400, new Uint8Array(1088)); return x.open(); });
    t.grow('pair', (x, s) => { M(x, s, 0, seed); x.pair(); });
  },
  digest(t) {
    const run = (x, s, kind, d, n) => { const need = x.heap() + d.length + n - x.memory.buffer.byteLength; if (need > 0) x.memory.grow(Math.ceil(need / 65536)); new Uint8Array(x.memory.buffer, x.heap(), d.length).set(d); x.digest(kind, d.length, n); return [0, s.bytes(x.heap() + d.length, n)]; };
    const go = (kind, d, n) => t.case('digest.' + kind, [d, enc('n' + n)], (x, s) => run(x, s, kind, d, n));
    for (const kind of [0, 1, 2, 3, 4]) { const n = [32, 64, 200, 300, 100][kind]; for (const l of [0, 1, 7, 71, 72, 73, 135, 136, 137, 167, 168, 169, 1000]) go(kind, t.rbytes(l), n); }
    for (let k = t.n_(4000); k--;) { const kind = t.i(4); go(kind, t.rbytes(t.i(600)), kind < 2 ? [32, 64][kind] : t.i(500)); }
    go(2, new Uint8Array(0), 0); go(0, new Uint8Array(0), 32);
    const big = t.rbytes(3 << 20); go(0, big, 32); go(3, big, 1 << 20);
    t.perf('sha3-256 3 MiB', [], (x, s) => run(x, s, 0, big, 32));
    // the kem's room is not touched by a hash of much
    t.case('digest then pair', [], (x, s) => { M(x, s, 0, big.slice(0, 64)); run(x, s, 3, big, 1000); x.pair(); return s.bytes(x.buffer() + 64, 3584); });
  },
};

// ---------------------------------------------------------------- pow
S.pow = {
  find(t) {
    const go = (msg, bits, from, tries, len = msg.length) => t.case('find', [msg, enc(`${bits} ${from} ${tries} ${len}`)], (x, s) => { M(x, s, 0, msg); const c = x.find(len, bits, from, tries); return [c, s.bytes(x.buffer(), msg.length)]; });
    t.case('room', [], x => x.room());
    for (const l of [0, 1, 3, 4, 5, 51, 54, 55, 56, 59, 60, 61, 63, 64, 65, 67, 68, 119, 120, 128, 1000, 65535, 65536]) { const m = t.rbytes(l); go(m, 0, 5, 1); go(m, 4, 0, 200); go(m, 8, 0xfffffff0, 1000); go(m, 1, 0, 0); go(m, 33, 0, 50); go(m, 200, 0, 50); go(m, 64, 0, 50); }
    go(t.rbytes(65536), 1, 0, 100, 65537); go(t.rbytes(100), 1, 0, 100, 0xffffffff);
    for (let k = t.n_(4000); k--;) go(t.rbytes(4 + t.i(200)), t.i(9), t.chance(.1) ? 0xffffffff - t.i(300) : t.i(2 ** 32), t.i(600));
    const m = t.rbytes(60); go(m, 18, 0, 1 << 21);
    t.perf('1M tries', [], (x, s) => { M(x, s, 0, m); return x.find(60, 60, 0, 1 << 20); }, 3);
    t.perf('1M tries, two blocks', [], (x, s) => { M(x, s, 0, m); return x.find(58, 60, 0, 1 << 20); }, 3);
  },
};

// ---------------------------------------------------------------- charsets
S.charsets = {
  all(t) {
    const dec = (e, b, l = 'decode.' + e) => t.std(l, [b], (x, [a]) => x.decode(e, a, b.length));
    const lit = [[0x82, 0xA0, 0x80, 0xA1, 0x5C], [0x81, 0x7F, 0x81, 0x41], [0x81, 0xFD], [0xA0, 0xFD, 0xFE, 0xFF], [0x8F, 0xA1, 0xA1], [0x84, 0x31, 0xA4, 0x39], [0x84, 0x31, 0xA5, 0x30], [0xE3, 0x32, 0x9A, 0x35], [0xE3, 0x32, 0x9A, 0x36], [0x81, 0x35, 0xF4, 0x37], [0x81, 0x30, 0x81, 0x7F], [0x81, 0x30, 0x41], [0x88, 0x62, 0x88, 0x64, 0x88, 0xA3, 0x88, 0xA5], [0x87, 0x45]].map(a => Uint8Array.from(a)).concat(['\x1b$B\x30\x21\x1b(B!', '\x1b(J\\~\x1b(I\x31', '\x1b(B\x1b(B', '\x1b$\x0eA', '\x1b$B\x30', '\x1b', '\x1b(', '\x0e\x80', '\x1b$@!!', '\x1b(I\x5f\x60'].map(latin));
    for (let e = 0; e < 9; e++) {
      dec(e, new Uint8Array(0)); for (const b of lit) dec(e, b);
      // every one and two bytes
      const two = new Uint8Array(3 * 65536); for (let i = 0; i < 65536; i++) { two[3 * i] = i >> 8; two[3 * i + 1] = i; two[3 * i + 2] = 10; } dec(e, two, `every pair.${e}`);
      for (let hi = 0; hi < 256; hi += 1) dec(e, Uint8Array.from({ length: 512 }, (_, i) => i & 1 ? i >> 1 : hi));
    }
    const three = new Uint8Array(4 * 65536); for (let i = 0; i < 65536; i++) three.set([0x8f, i >> 8, i, 10], 4 * i); dec(1, three, 'every 8f pair');
    // every four-byte code of gb18030, a line of them each
    for (let a = 0x81; a < 0xff; a++) { const b = new Uint8Array(10 * 126 * 10 * 4); let p = 0; for (let q = 0x30; q < 0x3a; q++) for (let c = 0x81; c < 0xff; c++) for (let d = 0x30; d < 0x3a; d++) { b.set([a, q, c, d], p); p += 4; } dec(4, b, 'every four'); }
    const j = [[0x1b, 0x24, 0x42], [0x1b, 0x28, 0x42], [0x1b, 0x28, 0x4a], [0x1b, 0x28, 0x49], [0x1b, 0x24, 0x40], [0x1b], [0x24], [0x28], [0x0e], [10], [0x30, 0x21]];
    for (let k = t.n_(6000); k--;) { const e = t.i(7); let b = t.rbytes(t.i(80)); if (e == 2) b = cat(...Array.from({ length: t.i(20) }, () => t.chance(.5) ? Uint8Array.from(t.pick(j)) : t.rbytes(t.i(6)).map(v => v & (t.chance(.9) ? 127 : 255)))); dec(e, b); }
    const big = t.rbytes(1 << 20).map((v, i) => i & 1 ? 0xa1 + v % 90 : 0xb0 + v % 60); const jp = Uint8Array.from(Array.from({ length: 16000 }, (_, l) => [0x1b, 0x24, 0x42, ...[...big.subarray(l * 60, l * 60 + 60)].map(v => v & 127), 0x1b, 0x28, 0x42, 10]).flat());
    for (let e = 0; e < 7; e++) { const d = e == 2 ? jp : big; dec(e, d, 'big'); t.stdperf('decode.' + e + ' 1 MiB', [d], (x, [a]) => x.decode(e, a, d.length), 3); }
    const small = big.slice(0, 200); for (const e of [0, 4]) t.stdperf('decode.' + e + ' 200 B', [small], (x, [a]) => x.decode(e, a, small.length), 3);
    t.grow('decode', (x, s) => { x.reset(); x.decode(4, s.put(big), big.length); }, 50);
  },
};

// ---------------------------------------------------------------- zip
const texts = () => ['', 'a', 'abc', 'a'.repeat(1000), readText('docs/language.md').slice(0, 60000), readText('tests/html/cases.txt')];
const Z = { deflate: b => new Uint8Array(zlib.deflateRawSync(b)), zlib: b => new Uint8Array(zlib.deflateSync(b)), gzip: b => new Uint8Array(zlib.gzipSync(b)) };
const zipop = (t, label, op, b, arg = 0x5b6c0000) => t.std(label, [b], (x, [a]) => x.run(op, a, b.length, arg));
const packin = files => cat(u32(files.length), ...files.flatMap(([n, d]) => [len32(n), len32(d)]));
S.zip = {
  pack(t) { // compressing: the same bytes at every size
    const T = texts();
    for (const s of T) for (const op of [0, 2, 6]) zipop(t, 'op' + op, op, enc(s));
    for (let k = t.n_(700); k--;) {
      const op = t.pick([0, 2, 6]); const n = t.i(t.chance(.1) ? 70000 : 3000); let b;
      switch (t.i(5)) { case 0: b = t.rbytes(n); break; case 1: b = t.rbytes(n).map(v => 97 + v % 4); break; case 2: { const u = t.rbytes(1 + t.i(300)); b = new Uint8Array(n).map((_, i) => u[i % u.length]); break; } case 3: { const s = enc(t.pick(T)); const a = t.i(s.length); b = s.slice(a, a + n); break; } default: b = t.mutate(new Uint8Array(n).fill(t.i(256)), 20); }
      zipop(t, 'op' + op, op, b);
    }
    const src = read('compiler/src/build.rs'), big = cat(src, t.rbytes(200000), src, new Uint8Array(1 << 20), read('docs/language.md'));
    for (const op of [0, 2, 6]) zipop(t, 'op' + op, op, big);
    const text = cat(...ls('docs', /\.md$/).map(read)).slice(0, 1500000); zipop(t, 'op0', 0, text);
    const rnd = t.rbytes(1 << 20); zipop(t, 'op0', 0, rnd);
    t.stdperf('deflate 1.5 MB text', [text], (x, [a]) => x.run(0, a, text.length, 0), 3); t.stdperf('deflate 1 MiB noise', [rnd], (x, [a]) => x.run(0, a, rnd.length, 0), 3);
    t.stdperf('gzip 1.5 MB text', [text], (x, [a]) => x.run(2, a, text.length, 0), 3);
    t.grow('deflate', (x, s) => { x.reset(); x.run(0, s.put(src), src.length, 0); }, 40);
  },
  unpack(t) { // reading back, whole and damaged
    const T = texts().map(enc); T.push(read('compiler/src/build.rs'), t.rbytes(5000), new Uint8Array(100000));
    const src = [];
    for (const b of T) { src.push([1, Z.deflate(b)], [3, Z.gzip(b)], [7, Z.zlib(b)], [1, new Uint8Array(zlib.deflateRawSync(b, { level: 0 }))], [1, new Uint8Array(zlib.deflateRawSync(b, { strategy: zlib.constants.Z_FIXED }))], [1, new Uint8Array(zlib.deflateRawSync(b, { strategy: zlib.constants.Z_HUFFMAN_ONLY }))]); }
    src.push([3, cat(Z.gzip(T[2]), Z.gzip(T[1]))], [3, cat(hex('1f8b081c00000000000304004142434466696c6500636f6d6d656e7400'), Z.deflate(T[2]), hex('c24124352000000003'))]);
    for (const [op, b] of src) { zipop(t, 'op' + op, op, b); zipop(t, 'op9', 9, b); }
    const small = src.filter(s => s[1].length < 30000);
    for (const [op, b] of small.filter(s => s[1].length < 300)) for (let c = 0; c <= b.length; c++) zipop(t, `op${op}.cut`, op, b.slice(0, c));
    for (let k = t.n_(12000); k--;) { const [op, b] = t.pick(small); zipop(t, `op${op}.bad`, op, t.mutate(b)); }
    for (let k = t.n_(8000); k--;) zipop(t, `inflate.noise`, t.pick([1, 3, 7]), t.rbytes(t.i(60)));
    const text = cat(...ls('docs', /\.md$/).map(read)).slice(0, 1500000), z = Z.deflate(text), g = Z.gzip(text), st = new Uint8Array(zlib.deflateRawSync(t.rbytes(1 << 20)));
    zipop(t, 'op1', 1, z); t.stdperf('inflate 1.5 MB text', [z], (x, [a]) => x.run(1, a, z.length, 0)); t.stdperf('gunzip 1.5 MB text', [g], (x, [a]) => x.run(3, a, g.length, 0)); t.stdperf('inflate 1 MiB stored', [st], (x, [a]) => x.run(1, a, st.length, 0));
    zipop(t, 'op1', 1, Z.deflate(new Uint8Array(100 << 20)));
  },
  archives(t) {
    const files = () => Array.from({ length: t.i(6) }, () => [t.pick(['a.txt', 'dir/b.bin', 'é😀.md', '', 'x'.repeat(300), 'a.txt']), t.chance(.2) ? new Uint8Array(0) : t.chance(.5) ? t.rbytes(t.i(3000)) : enc('text '.repeat(t.i(500)))]);
    const made = [read('tests/fixtures/system.zip')];
    for (let k = t.n_(150); k--;) { const b = packin(files()); const r = zipop(t, 'op4', 4, b, t.i(2 ** 32)); if (r && r[0] == 0) made.push(r[1]); }
    for (const m of made) zipop(t, 'op5', 5, m);
    for (const m of made.slice(0, 6)) for (let c = 0; c < Math.min(m.length, 500); c++) zipop(t, 'op5.cut', 5, m.slice(0, m.length - c));
    for (let k = t.n_(6000); k--;) { const m = t.pick(made); let b = t.mutate(m); if (t.chance(.5) && b.length > 40) { const d = Math.max(0, m.length - 60 * (1 + t.i(4))); b = cat(m.slice(0, d), t.mutate(m.slice(d))); } zipop(t, 'op5.bad', 5, b); }
    for (let k = t.n_(1500); k--;) zipop(t, 'op4.bad', 4, t.mutate(packin(files())));
    for (const b of [new Uint8Array(0), u32(0), u32(1), u32(0xffffffff), cat(u32(1), u32(0xffffffff))]) zipop(t, 'op4.bad', 4, b);
    // a comment, bytes before, encryption, zip64
    const m = made[0]; zipop(t, 'op5', 5, cat(enc('junk before'), m)); zipop(t, 'op5', 5, cat(m, enc('trailing')));
    const many = packin(Array.from({ length: 3000 }, (_, i) => [`f/${i}.txt`, enc('file ' + i)])); zipop(t, 'op4', 4, many);
    t.stdperf('pack 3000 files', [many], (x, [a]) => x.run(4, a, many.length, 0), 3);
    const z = pack(Array.from({ length: 3000 }, (_, i) => [`f/${i}.txt`, enc('file ' + i)])); zipop(t, 'op5', 5, z); t.stdperf('unpack 3000 files', [z], (x, [a]) => x.run(5, a, z.length, 0), 3);
  },
  pieces(t) { // op 8, a stream a piece at a time
    const T = texts().map(enc); T.push(read('compiler/src/build.rs').slice(0, 200000), t.rbytes(3000), new Uint8Array(300000));
    const states = [];
    for (let k = t.n_(260); k--;) {
      const b = t.pick(T), z = t.pick([Z.deflate(b), new Uint8Array(zlib.deflateRawSync(b, { level: 0 })), new Uint8Array(zlib.deflateRawSync(b, { strategy: zlib.constants.Z_FIXED }))]);
      let state = new Uint8Array(0), at = 0, stuck = 0; const step = t.pick([1, 7, 100, 5000, 1 << 20]), max = t.pick([1, 50, 4096, 65536, 1 << 20]);
      for (let g = 0; g < 60; g++) {
        const piece = z.subarray(at, at + step), inp = cat(u32(max), u32(state.length), state, piece);
        const r = zipop(t, 'op8', 8, inp); if (!r || r[0]) break; const v = new DataView(r[1].buffer), used = v.getUint32(0, true), n = v.getUint32(20, true);
        state = r[1].slice(24, 24 + n); if (states.length < 300) states.push(inp); at += used; if (v.getUint32(4, true)) break; if (!used && r[1].length == 24 + n && ++stuck > 2) break;
      }
    }
    for (let k = t.n_(5000); k--;) { const s = t.pick(states); if (s.length < 60000) { const m = t.mutate(s), v = new DataView(m.buffer, m.byteOffset, m.length); /* a state no call gave: bits over those it says it holds */ if (m.length > 20 && v.getUint32(4, true) >= 344 && m[10] < 8 && v.getUint32(12, true) >>> m[10]) continue; zipop(t, 'op8.bad', 8, m); } }
    for (const b of [new Uint8Array(0), u32(5), cat(u32(5), u32(0)), cat(u32(5), u32(0xffffffff)), cat(u32(0), u32(0), Z.deflate(T[3])), cat(u32(0xffffffff), u32(0), Z.deflate(T[3]))]) zipop(t, 'op8.bad', 8, b);
    const whole = Z.deflate(T[6]), inp = cat(u32(1 << 20), u32(0), whole); t.stdperf('op8 200 KB', [inp], (x, [a]) => x.run(8, a, inp.length, 0));
  },
};

// ---------------------------------------------------------------- mp4
// a track of no ticks a second never ends in the Rust (it runs out of memory); Flint gives an error
const endless = b => { const v = new DataView(b.buffer, b.byteOffset, b.length), g = i => i + 4 <= b.length ? v.getUint32(i, true) : NaN; let at = 4; for (let k = g(0); k > 0 && at < b.length; k--) { const c = g(at + 20), n = g(at + 24 + c); if (n > 0 && g(at + 4) === 0) return true; if (!(n >= 0)) return false; at += 28 + c + 12 * n; } return false; };
const mp4run = (t, l, op, b) => op != 0 && endless(b) ? null : t.std(l, [b], (x, [a]) => x.run(op, a, b.length));
S.mp4 = {
  index(t) {
    const fx = ls('tests/fixtures/mp4', /\.(mp4|mov|wav)$/).map(read);
    // the boxes alone, so that a change lands where it is read
    const heads = fx.map(b => { const v = new DataView(b.buffer); const out = []; let at = 0; while (at + 8 <= b.length) { let n = v.getUint32(at); const k = Buffer.from(b.slice(at + 4, at + 8)).toString(); if (n < 8) break; if (k != 'mdat') out.push(b.slice(at, at + n)); at += n; } return cat(...out); }).filter(b => b.length > 100);
    for (const b of [...fx, ...heads, new Uint8Array(0), new Uint8Array(8)]) mp4run(t, 'index', 0, b);
    for (const b of heads.slice(0, 5)) for (let c = 0; c < b.length; c += 3) mp4run(t, 'index.cut', 0, b.slice(0, c));
    for (let k = t.n_(20000); k--;) mp4run(t, 'index.bad', 0, t.mutate(t.pick(heads)));
    const b = fx.reduce((a, c) => c.length > a.length ? c : a); t.stdperf('index', [b], (x, [a]) => x.run(0, a, b.length)); t.grow('index', (x, s) => { x.reset(); x.run(0, s.put(b), b.length); });
  },
  plan(t) {
    const spec = (tr) => cat(u32(tr.length), ...tr.map(k => cat(u32(k.kind), u32(k.scale), u32(k.w), u32(k.h), u32(k.start), len32(k.config), u32(k.s.length), ...k.s.flat().map(u32))));
    const mk = big => ({ kind: t.pick([1, 2, 1, 2, 3, 0]), scale: t.pick([1000, 48000, 90000, 1, 600, 0]), w: t.pick([1920, 44100, 48000, 0, 70000]), h: t.pick([1080, 2, 1, 0]), start: t.pick([0, 0, 100, 5000, 0xffffffff]), config: t.rbytes(t.i(60)), s: Array.from({ length: t.i(big ? 3000 : 60) }, () => [t.pick([t.i(5000), 100, 0, t.chance(.02) ? 0x7fffffff : 5]), t.pick([t.i(3000), 1024, 512, 0]), t.i(2)]) });
    const all = [];
    for (let k = t.n_(2500); k--;) { const b = spec(Array.from({ length: t.i(4) }, () => mk(t.chance(.02)))); if (all.length < 200) all.push(b); mp4run(t, 'plan', 1, b); }
    for (let k = t.n_(6000); k--;) mp4run(t, 'plan.bad', t.pick([1, 1, 2, 7]), t.mutate(t.pick(all)));
    for (const b of [new Uint8Array(0), u32(0), u32(1), u32(0xffffffff)]) mp4run(t, 'plan.bad', 1, b);
    const s = spec([{ kind: 1, scale: 90000, w: 1920, h: 1080, start: 0, config: t.rbytes(40), s: Array.from({ length: 54000 }, (_, i) => [20000 + i % 777, 3000, +(i % 60 == 0)]) }, { kind: 2, scale: 48000, w: 48000, h: 2, start: 0, config: t.rbytes(2), s: Array.from({ length: 84000 }, () => [300, 1024, 1]) }]);
    mp4run(t, 'plan', 1, s); t.stdperf('plan, 30 minutes', [s], (x, [a]) => x.run(1, a, s.length));
  },
};

// ---------------------------------------------------------------- aud
S.aud = {
  run(t) {
    const go = (b, frames, chans, factor, ratio, l = 'run') => t.std(l, [b, enc(`${frames} ${chans} ${factor} ${ratio}`)], (x, [a]) => x.run(a, frames, chans, factor, ratio));
    const wave = (n, c, f) => new Uint8Array(new Float32Array(n * c).map((_, i) => f(i % n, (i / n) | 0)).buffer);
    const tone = (n, c) => wave(n, c, (i, k) => Math.sin(i * .05 * (k + 1)) * .5 + Math.sin(i * .013) * .3 + (t.r() - .5) * .1);
    const fs_ = [1, 2, .5, 1.5, .75, 1.01, 3.3, .04, 20, 20.1, 0, -1, NaN, Infinity, 1 + 1e-10, .05], rs = [1, 2, .5, 1.0594631, .25, 4, 100, 0, -1, NaN, Infinity, 1e-3];
    for (const n of [0, 1, 2, 100, 1535, 3071, 3072, 3073, 8000]) for (const c of [1, 2]) for (const f of [1, 2, .5, 1.3]) for (const r of [1, .7, 1.5]) go(tone(n, c), n, c, f, r);
    const a = tone(5000, 1); for (const f of fs_) for (const r of rs) go(a, 5000, 1, f, r, 'run.args');
    go(new Uint8Array(0), 0, 0, 1, 1); go(new Uint8Array(0), 0, 2, 2, 2); go(new Uint8Array(0), 100, 0, 2, 2);
    for (let k = t.n_(120); k--;) { const n = t.i(20000), c = 1 + t.i(3); go(t.chance(.8) ? tone(n, c) : wave(n, c, () => t.pick([NaN, Infinity, -Infinity, 1e30, 0, -0, t.r()])), n, c, .3 + t.r() * 3, .3 + t.r() * 3); }
    const s = tone(48000 * 5, 2); go(s, 240000, 2, 1.25, 1.25); t.stdperf('5 s stereo, stretch', [s], (x, [p]) => x.run(p, 240000, 2, 1.25, 1), 3); t.stdperf('5 s stereo, pitch', [s], (x, [p]) => x.run(p, 240000, 2, 1.25, 1.25), 3); t.stdperf('5 s stereo, speed', [s], (x, [p]) => x.run(p, 240000, 2, 1, 1.5), 3);
    t.grow('run', (x, z) => { x.reset(); x.run(z.put(a), 5000, 1, 1.5, 1); });
  },
};

// ---------------------------------------------------------------- scan
S.scan = (() => {
  const run = (t, l, p) => t.std(l, [p.data, enc(p.w + 'x' + p.h)], (x, [a]) => x.run(a, p.w, p.h));
  const pics = () => ls('tests/fixtures/scan', /\.png$/).map(f => unpng(read(f)));
  const qrs = () => readText('tests/fixtures/scan/qr.txt').trim().split('\n').map(l => { const [n, rows] = l.split('\t'); return { n: +n, rows: rows.split(',').map(r => BigInt('0x' + r)), bits: rows.split(',')[0].length * 4 }; });
  const draw = (q, s, m = 4) => { const w = (q.n + 2 * m) * s, d = new Uint8Array(w * w * 4).fill(255); for (let y = 0; y < q.n * s; y++) for (let x = 0; x < q.n * s; x++) if (q.rows[(y / s) | 0] >> BigInt(q.bits - 1 - ((x / s) | 0)) & 1n) { const o = ((y + m * s) * w + x + m * s) * 4; d[o] = d[o + 1] = d[o + 2] = 0; } return { w, h: w, data: d }; };
  const warp = (t, p) => { // turned, scaled, lit unevenly, noisy
    const an = t.r() * 6.3, sc = .6 + t.r(), w = Math.min(900, Math.ceil(p.w * sc * 1.5)), h = Math.min(900, Math.ceil(p.h * sc * 1.5)), d = new Uint8Array(w * h * 4), c = Math.cos(an) / sc, s = Math.sin(an) / sc, noise = t.pick([0, 0, 20, 60]), slope = t.r();
    const persp = t.chance(.5) ? (t.r() - .5) / w : 0;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const k = 1 + persp * (x - w / 2), u = (x - w / 2) / k, v = (y - h / 2) / k; const sx = Math.round(u * c - v * s + p.w / 2), sy = Math.round(u * s + v * c + p.h / 2), o = (y * w + x) * 4; let l = sx >= 0 && sy >= 0 && sx < p.w && sy < p.h ? p.data[(sy * p.w + sx) * 4] : 255; l = l * (1 - slope * .6 * x / w) + (noise ? (t.r() - .5) * noise : 0); d[o] = d[o + 1] = d[o + 2] = l < 0 ? 0 : l > 255 ? 255 : l; d[o + 3] = 255; } return { w, h, data: d };
  };
  const part = k => t => { const ps = [...pics(), ...qrs().filter((_, i) => i % 7 == k % 7).map(q => draw(q, 3))]; for (let n = t.n_(70); n--;) run(t, 'warped', warp(t, t.pick(ps))); };
  return {
    fixtures(t) {
      for (const p of pics()) { run(t, 'fixture', p); for (const f of [(x, y) => [p.w - 1 - x, y], (x, y) => [x, p.h - 1 - y], (x, y) => [p.w - 1 - x, p.h - 1 - y]]) { const d = new Uint8Array(p.data.length); for (let y = 0; y < p.h; y++) for (let x = 0; x < p.w; x++) { const [a, b] = f(x, y); d.set(p.data.subarray((b * p.w + a) * 4, (b * p.w + a) * 4 + 4), (y * p.w + x) * 4); } run(t, 'fixture', { ...p, data: d }); run(t, 'inverted', { ...p, data: d.map((v, i) => i % 4 == 3 ? v : 255 - v) }); } }
      for (const [w, h] of [[0, 0], [1, 1], [0, 5], [5, 0], [2, 200], [200, 2], [39, 39], [40, 40], [41, 57]]) for (const f of [0, 255, 128]) run(t, 'edge', { w, h, data: new Uint8Array(w * h * 4).fill(f) });
      for (let k = t.n_(300); k--;) { const w = 1 + t.i(130), h = 1 + t.i(130); run(t, 'noise', { w, h, data: t.rbytes(w * h * 4) }); }
      const y = read('tests/fixtures/scan/camera.y4m'), hd = Buffer.from(y.slice(0, 200)).toString('latin1'), W = +/W(\d+)/.exec(hd)[1], H = +/H(\d+)/.exec(hd)[1], at = hd.indexOf('FRAME'); const s = y.indexOf(10, at) + 1; const cam = new Uint8Array(W * H * 4).map((_, i) => i % 4 == 3 ? 255 : y[s + (i >> 2)]);
      run(t, 'camera', { w: W, h: H, data: cam }); t.stdperf(`camera ${W}x${H}`, [cam], (x, [a]) => x.run(a, W, H), 3);
      const qr = pics()[8]; t.grow('run', (x, z) => { x.reset(); x.run(z.put(qr.data), qr.w, qr.h); }, 40);
      const W2 = 1280, H2 = 720, n = new Uint8Array(W2 * H2 * 4).fill(255); for (let j = 0; j < H2; j++) for (let i = 0; i < W2; i++) { const o = (j * W2 + i) * 4; n[o] = n[o + 1] = n[o + 2] = 128 + 60 * Math.sin(i / 17) * Math.cos(j / 23) + t.i(30); } run(t, '720p', { w: W2, h: H2, data: n }); t.stdperf('720p, nothing in it', [n], (x, [a]) => x.run(a, W2, H2), 3);
    },
    grids(t) { for (const q of qrs()) { run(t, 'qr grid', draw(q, 2)); run(t, 'qr grid', draw(q, 4)); const p = draw(q, 3); for (let k = 0; k < 2; k++) { const d = p.data.slice(); for (let j = t.i(40); j--;) { const x = t.i(p.w - 4), y = t.i(p.h - 4), v = t.pick([0, 255]); for (let a = 0; a < 3; a++) for (let b = 0; b < 3; b++) d.fill(v, ((y + a) * p.w + x + b) * 4, ((y + a) * p.w + x + b) * 4 + 3); } run(t, 'qr spoilt', { ...p, data: d }); } } },
    warp0: part(0), warp1: part(1), warp2: part(2),
  };
})();
