// What the batteries' cases are written with (small.mjs, text.mjs, pages.mjs): random changes that
// are the same each time, and the two kinds of run. `tests/battery_cases/run.mjs` says what is done.
import fs from 'node:fs';
import zlib from 'node:zlib';
import crypto from 'node:crypto';
export const HERE = import.meta.dirname, ROOT = HERE.replace(/\/tests\/battery_cases$/, '');

// The texts the cases are made from are kept as they were when the answers were written down
// (texts.json.gz): a page of the docs may change, and its case may not. The pictures, fonts and
// documents of tests/fixtures are read where they are.
const kept = `${HERE}/texts.json.gz`;
export const texts = process.env.BATTERIES_RECORD ? { files: {}, words: {} } : JSON.parse(zlib.gunzipSync(fs.readFileSync(kept)));
const own = p => p.startsWith('tests/fixtures/');
export function read(p) {
  if (own(p)) return new Uint8Array(fs.readFileSync(`${ROOT}/${p}`));
  if (process.env.BATTERIES_RECORD) texts.files[p] ??= fs.readFileSync(`${ROOT}/${p}`, 'utf8');
  return new TextEncoder().encode(texts.files[p]);
}
export const readText = p => new TextDecoder().decode(read(p));
export function ls(d, re) {
  if (own(d + '/')) return fs.readdirSync(`${ROOT}/${d}`).filter(f => re.test(f)).sort().map(f => `${d}/${f}`);
  const key = `${d} ${re}`;
  return process.env.BATTERIES_RECORD ? texts.words[key] ??= fs.readdirSync(`${ROOT}/${d}`).filter(f => re.test(f)).sort().slice(0, 12).map(f => `${d}/${f}`) : texts.words[key];
}
// The texts written out in a source (once the Rust tests; now kept in texts.json.gz).
export function lits(path, min = 1) {
  const key = `${path} ${min}`;
  if (!process.env.BATTERIES_RECORD) return texts.words[key];
  if (texts.words[key]) return texts.words[key];
  const read = p => fs.readFileSync(`${ROOT}/${p}`);
  const src = new TextDecoder().decode(read(path)).replace(/^\s*\/\/.*$/gm, ''), out = new Set();
  const re = /r(#*)"([\s\S]*?)"\1|"((?:\\[\s\S]|[^"\\])*)"|'(?:\\.|[^'\\])'/g;
  let m; while ((m = re.exec(src))) {
    let s = m[2]; if (m[3] != null) s = m[3].replace(/\\\n\s*/g, '').replace(/\\(u\{([0-9a-fA-F_]+)\}|x([0-9a-fA-F]{2})|[\s\S])/g, (_, e, u, x) => u ? String.fromCodePoint(parseInt(u, 16)) : x ? String.fromCharCode(parseInt(x, 16)) : ({ n: '\n', t: '\t', r: '\r', '0': '\0' })[e] ?? e);
    if (s != null && s.length >= min) out.add(s);
  }
  return (texts.words[key] = [...out]);
}
export const enc = s => new TextEncoder().encode(s);
export const latin = s => Uint8Array.from(s, c => c.charCodeAt(0));
export const cat = (...ps) => new Uint8Array(Buffer.concat(ps.map(p => typeof p == 'string' ? enc(p) : p)));
export const u32 = n => { const b = new Uint8Array(4); new DataView(b.buffer).setUint32(0, n >>> 0, true); return b; };
export const f32 = n => { const b = new Uint8Array(4); new DataView(b.buffer).setFloat32(0, n, true); return b; };
export const f64s = a => new Uint8Array(new Float64Array(a).buffer);
export const len32 = b => cat(u32((typeof b == 'string' ? enc(b) : b).length), b);
export const hex = s => new Uint8Array(Buffer.from(s, 'hex'));


// A battery: the module, and how it is given bytes and asked for them.
const mods = {};
const dir = { now: process.env.BATTERIES_DIR || `${ROOT}/build/wasm`, was: process.env.BATTERIES_RECORD };
class Side {
  constructor(name, which) { this.path = `${dir[which]}/${name}.wasm`; this.make(); }
  make() {
    let x = new WebAssembly.Instance((mods[this.path] ??= new WebAssembly.Module(fs.readFileSync(this.path)))).exports;
    if (x.__flint_reset_heap) { const was = x.reset; const e = x; x = Object.assign({}, e, { reset: () => { e.__flint_reset_heap(); was?.(); } }); }
    this.x = x;
  }
  put(b) { if (typeof b == 'string') b = enc(b); const at = this.x.alloc(b.length || 1) >>> 0; if (!at) throw Error('NOMEM'); new Uint8Array(this.x.memory.buffer, at, b.length).set(b); return at; }
  out() { return new Uint8Array(this.x.memory.buffer, this.x.out_ptr() >>> 0, this.x.out_len() >>> 0).slice(); }
  bytes(p, n) { return new Uint8Array(this.x.memory.buffer, p, n).slice(); }
  mem() { return this.x.memory.buffer.byteLength; }
}
export function png(w, h, rgba) { // 8-bit RGBA, for corpora
  const raw = Buffer.alloc(h * (w * 4 + 1)); for (let y = 0; y < h; y++) Buffer.from(rgba.buffer, rgba.byteOffset + y * w * 4, w * 4).copy(raw, y * (w * 4 + 1) + 1);
  const ch = (k, d) => { const b = Buffer.concat([Buffer.from(k), d]); const o = Buffer.alloc(8 + d.length + 4); o.writeUInt32BE(d.length, 0); b.copy(o, 4); o.writeUInt32BE(zlib.crc32(b), 8 + d.length); return o; };
  const hd = Buffer.alloc(13); hd.writeUInt32BE(w, 0); hd.writeUInt32BE(h, 4); hd[8] = 8; hd[9] = 6;
  return new Uint8Array(Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), ch('IHDR', hd), ch('IDAT', zlib.deflateSync(raw)), ch('IEND', Buffer.alloc(0))]));
}
export function unpng(file) { // any picture of the fixtures, by the `img` battery
  const s = new Side('img', 'now'); s.x.fresh(); const at = s.put(file); if (s.x.run(0, at, file.length, 0, 0, 0, 0, 0, 0)) return null; return { w: s.x.out_w(), h: s.x.out_h(), data: s.out() };
}
// A battery by itself (to make what another is given).
export function by(name) { return new Side(name, 'now'); }
export function pack(files, stamp = 0x5b6c0000) { const s = by('zip'); s.x.reset(); const b = cat(u32(files.length), ...files.flatMap(([n, d]) => [len32(n), len32(d)])); const at = s.put(b); s.x.run(4, at, b.length, stamp); return s.out(); }

// Sixteen bits of a value: what is kept of each case's answer, and of what it was given.
function feed(h, v) {
  if (v instanceof Uint8Array) { h.update(`b${v.length};`); h.update(v); }
  else if (Array.isArray(v)) { h.update(`[${v.length};`); for (const x of v) feed(h, x); }
  else h.update(`${typeof v}${Object.is(v, -0) ? '-0' : v};`);
}
const mark = v => { const h = crypto.createHash('sha256'); feed(h, v); return h.digest().readUInt16LE(0) || 1; };
const brief = v => v instanceof Uint8Array ? `<${v.length} bytes> ${JSON.stringify(Buffer.from(v.subarray(0, 160)).toString('latin1'))}` : Array.isArray(v) ? `[${v.map(brief).join(', ')}]` : String(v);

export class T {
  // `was`: the marks written down (pairs: what was given, what was answered; an answer of 0 for a
  // case the old battery stopped at), or none when they are being written.
  constructor(name, section, scale, was) {
    Object.assign(this, { name, section, scale, was, n: 0, marks: [], bad: [], other: 0, free: 0 });
    let h = 1; for (const c of name + section) h = Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0;
    this.s = h || 1;
    this.side = new Side(name, process.env.BATTERIES_RECORD ? 'was' : 'now');
  }
  // ---- random
  r() { let t = this.s = (this.s + 0x6D2B79F5) >>> 0; t = Math.imul(t ^ t >>> 15, t | 1); t ^= t + Math.imul(t ^ t >>> 7, t | 61); return ((t ^ t >>> 14) >>> 0) / 4294967296; }
  i(n) { return Math.floor(this.r() * n); }
  pick(a) { return a[this.i(a.length)]; }
  chance(p) { return this.r() < p; }
  rbytes(n) { const b = new Uint8Array(n); for (let i = 0; i < n; i++) b[i] = this.i(256); return b; }
  // bytes changed in a few places
  mutate(b, times = 1 + this.i(4)) {
    b = Uint8Array.from(b);
    for (let k = 0; k < times; k++) {
      if (!b.length) return this.rbytes(this.i(8));
      const at = this.i(b.length);
      switch (this.i(8)) {
        case 0: b[at] ^= 1 << this.i(8); break;
        case 1: b[at] = this.pick([0, 1, 0x7f, 0x80, 0xff, 0xfe]); break;
        case 2: b[at] = this.i(256); break;
        case 3: b = b.slice(0, at); break;
        case 4: { const n = this.i(16); b = cat(b.subarray(0, at), b.subarray(Math.min(b.length, at + n))); break; }
        case 5: { const n = this.i(24), f = this.i(b.length); b = cat(b.subarray(0, at), b.subarray(f, f + n), b.subarray(at)); break; }
        case 6: { const v = this.pick([0, 1, 0xffffffff, 0x7fffffff, 0x80000000, this.i(65536), b.length]); const big = this.chance(.5); for (let j = 0; j < 4 && at + j < b.length; j++) b[at + j] = v >>> (big ? 24 - 8 * j : 8 * j); break; }
        case 7: { b[at] = (b[at] + this.pick([1, 255, 2, 16])) & 255; break; }
      }
    }
    return b;
  }
  // text changed, out of a corpus of pieces
  remix(corpus, bits) {
    const cps = [...this.pick(corpus)];
    let s = cps;
    for (let k = 1 + this.i(5); k--;) {
      const at = this.i(s.length + 1);
      switch (this.i(6)) {
        case 0: s = [...s.slice(0, at), ...s.slice(at + 1 + this.i(6))]; break;
        case 1: s = [...s.slice(0, at), ...this.pick(bits), ...s.slice(at)]; break;
        case 2: { const o = [...this.pick(corpus)], f = this.i(o.length); s = [...s.slice(0, at), ...o.slice(f, f + 1 + this.i(40)), ...s.slice(at)]; break; }
        case 3: { const f = this.i(s.length), n = this.i(20); s = [...s.slice(0, at), ...s.slice(f, f + n), ...s.slice(at)]; break; }
        case 4: s = s.slice(0, at); break;
        case 5: s = [...s.slice(0, at), ...this.pick(bits), ...s.slice(at + this.i(4))]; break;
      }
    }
    return s.join('').toWellFormed();
  }
  n_(n) { return Math.max(1, Math.round(n * this.scale)); }
  // ---- a case
  case(label, inputs, fn, opt = {}) {
    const no = this.n++, side = this.side;
    let v, stopped = false;
    try { v = fn(side.x, side, inputs); } catch (e) { if (!(e instanceof WebAssembly.RuntimeError || e instanceof RangeError || e.message == 'NOMEM')) throw e; v = 'TRAP'; stopped = true; side.make(); opt.persist?.(); }
    const given = mark(inputs), got = stopped ? 0 : mark(v);
    if (!this.was) { this.marks.push(given, got); return v; }
    const [g, a] = [this.was[2 * no], this.was[2 * no + 1]];
    // (Made in another way here: another zlib, another `Math.sin`. It is not the same case.)
    if (g != given) this.other++;
    else if (a == 0) { this.free++; return 'TRAP'; }
    else if (a != got) this.bad.push({ label, no, got: stopped ? 'it stopped (a trap)' : brief(v).slice(0, 600), inputs });
    return v;
  }
  // `alloc`ed inputs, a call, its code and its answer
  std(label, inputs, call, opt) { return this.case(label, inputs, (x, s) => { x.reset(); const at = inputs.map(b => s.put(b)); const code = call(x, at, s); return [code, s.out()]; }, opt); }
  // (What the cases also say of time and memory is for bench/, not for here.)
  perf() {}
  stdperf() {}
  grow() {}
}
