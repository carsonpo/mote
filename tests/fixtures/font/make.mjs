// Makes the fonts tests/font uses, byte by byte (nothing is read from any
// other font): node tests/fixtures/font/make.mjs
//
//   mote-test.ttf       TrueType outlines; kerning in GPOS, a ligature in GSUB
//   mote-test-kern.ttf  the same with the old `kern` table instead, no ligature
//   mote-test.otf       the same glyphs as CFF outlines (Type 2 charstrings)
//   mote-test.woff      mote-test.ttf in a WOFF (each table deflated)
//   mote-test.ttc       mote-test.ttf and mote-test-kern.ttf as one collection
//
// 1000 units to the em. The glyphs, by number:
//   0 .notdef  a box (100,0)-(500,700), advance 600
//   1 space    nothing, advance 250
//   2 A        a triangle (0,0) (300,700) (600,0), advance 600
//   3 V        a triangle (0,700) (600,700) (300,0), advance 600
//   4 o        four quadratic curves about (300,250), 250 wide each way, advance 600
//   5 f        a box (50,0)-(250,700), advance 300
//   6 i        a box (50,0)-(200,500), advance 250
//   7 fi       f, and i moved 280 to the right (a composite glyph), advance 520
// Kerning: A V −80; V A −60 and V o −60 (in GPOS by class; in `kern` as pairs).
// Ascent 800, descent 200, line gap 90, cap height 700, x-height 500.
import { writeFileSync } from "node:fs";
import { deflateSync } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const u8 = (...v) => v.map((x) => x & 255);
const u16 = (...v) => v.flatMap((x) => [(x >> 8) & 255, x & 255]);
const u32 = (...v) => v.flatMap((x) => [(x >>> 24) & 255, (x >>> 16) & 255, (x >>> 8) & 255, x & 255]);
const tag = (s) => [...s].map((c) => c.charCodeAt(0));
const pad = (b) => { const o = [...b]; while (o.length % 4) o.push(0); return o; };

const advances = [600, 250, 600, 600, 600, 300, 250, 520];
const chars = { " ": 1, A: 2, V: 3, o: 4, f: 5, i: 6 };

// ---- glyf: each simple glyph is its contours' points, [x, y, on the curve]
const simple = [
  [[[100, 0, 1], [100, 700, 1], [500, 700, 1], [500, 0, 1]]],
  [],
  [[[0, 0, 1], [300, 700, 1], [600, 0, 1]]],
  [[[0, 700, 1], [600, 700, 1], [300, 0, 1]]],
  [[[300, 0, 1], [50, 0, 0], [50, 250, 1], [50, 500, 0], [300, 500, 1], [550, 500, 0], [550, 250, 1], [550, 0, 0]]],
  [[[50, 0, 1], [50, 700, 1], [250, 700, 1], [250, 0, 1]]],
  [[[50, 0, 1], [50, 500, 1], [200, 500, 1], [200, 0, 1]]],
];
const box = (pts) => [Math.min(...pts.map((p) => p[0])), Math.min(...pts.map((p) => p[1])), Math.max(...pts.map((p) => p[0])), Math.max(...pts.map((p) => p[1]))];
function glyph(contours) {
  if (!contours.length) return [];
  const pts = contours.flat();
  const ends = []; let n = 0;
  for (const c of contours) { n += c.length; ends.push(n - 1); }
  // Every coordinate as a two-byte step from the point before.
  const xs = [], ys = []; let px = 0, py = 0;
  for (const [x, y] of pts) { xs.push(...u16(x - px)); ys.push(...u16(y - py)); px = x; py = y; }
  return pad([...u16(contours.length, ...box(pts)), ...u16(...ends), ...u16(0), ...pts.map((p) => p[2]), ...xs, ...ys]);
}
const glyphs = simple.map(glyph);
// fi: f as it is, then i moved 280 across (flags: two words that are an offset; more follow).
glyphs.push(pad([...u16(-1, 50, 0, 480, 700), ...u16(0x23, 5, 0, 0), ...u16(0x03, 6, 280, 0)]));
const glyf = [], loca = [];
for (const g of glyphs) { loca.push(...u32(glyf.length)); glyf.push(...g); }
loca.push(...u32(glyf.length));

// ---- the small tables
const head = (loc) => [...u32(0x00010000, 0x00010000, 0, 0x5f0f3cf5), ...u16(0x000b, 1000), ...u32(0, 0, 0, 0), ...u16(0, 0, 600, 700, 0, 8, 2, loc, 0)];
const hhea = [...u32(0x00010000), ...u16(800, -200, 90, 600, 0, 0, 600, 1, 0, 0, 0, 0, 0, 0, 0, advances.length)];
const maxpTrue = [...u32(0x00010000), ...u16(advances.length, 8, 1, 8, 2, 1, 0, 0, 0, 0, 0, 0, 2, 1)];
const maxpCff = [...u32(0x00005000), ...u16(advances.length)];
const hmtx = advances.flatMap((a) => u16(a, 0));
const os2 = [
  ...u16(4, 500, 400, 5, 0, 650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0), ...u8(0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
  ...u32(1, 0, 0, 0), ...tag("MOTE"), ...u16(0x40, 32, 111, 800, -200, 90, 800, 200), ...u32(1, 0), ...u16(500, 700, 0, 32, 2),
];
const post = [...u32(0x00030000, 0), ...u16(-100, 50), ...u32(0, 0, 0, 0, 0)];
function name(family) {
  const strings = { 1: family, 2: "Regular", 4: family, 6: family.replaceAll(" ", "") };
  const records = [], data = [];
  for (const [id, s] of Object.entries(strings)) {
    const b = [...s].flatMap((c) => u16(c.charCodeAt(0)));
    records.push(...u16(3, 1, 0x409, +id, b.length, data.length));
    data.push(...b);
  }
  return [...u16(0, 4, 6 + 4 * 12), ...records, ...data];
}
// cmap, format 4: one run for each character, and the one that ends it.
function cmap() {
  const list = Object.entries(chars).map(([c, g]) => [c.charCodeAt(0), g]).sort((a, b) => a[0] - b[0]);
  const n = list.length + 1;
  const sub = [
    ...u16(4, 16 + n * 8, 0, n * 2, 8, 2, n * 2 - 8),
    ...u16(...list.map((c) => c[0]), 0xffff, 0),
    ...u16(...list.map((c) => c[0]), 0xffff),
    ...u16(...list.map((c) => c[1] - c[0]), 1),
    ...u16(...list.map(() => 0), 0),
  ];
  return [...u16(0, 1, 3, 1), ...u32(12), ...sub];
}

// ---- layout: one script (DFLT), one feature, one lookup, given its subtables
function layoutTable(feature, type, subtables) {
  const scripts = [...u16(1), ...tag("DFLT"), ...u16(8), ...u16(4, 0), ...u16(0, 0xffff, 1, 0)];
  const features = [...u16(1), ...tag(feature), ...u16(8), ...u16(0, 1, 0)];
  let at = 6 + subtables.length * 2;
  const offsets = subtables.map((s) => { const o = at; at += s.length; return o; });
  const lookups = [...u16(1, 4), ...u16(type, 0, subtables.length, ...offsets), ...subtables.flat()];
  return [...u32(0x00010000), ...u16(10, 10 + scripts.length, 10 + scripts.length + features.length), ...scripts, ...features, ...lookups];
}
// A V −80, by glyph: the first glyphs (A), then for each the seconds and what is added.
const byGlyph = [...u16(1, 12, 4, 0, 1, 18), ...u16(1, 1, 2), ...u16(1, 3, -80)];
// V before A or o −60, by class: V is first class 1; A and o are second class 1.
const byClass = [
  ...u16(2, 24, 4, 0, 30, 40, 2, 2), ...u16(0, 0, 0, -60),
  ...u16(1, 1, 3), ...u16(2, 1, 3, 3, 1), ...u16(2, 2, 2, 2, 1, 4, 4, 1),
];
const gpos = layoutTable("kern", 2, [byGlyph, byClass]);
// f i → fi
const gsub = layoutTable("liga", 4, [[...u16(1, 8, 1, 14), ...u16(1, 1, 5), ...u16(1, 4), ...u16(7, 2, 6)]]);
const pairs = [[2, 3, -80], [3, 2, -60], [3, 4, -60]];
const kern = [...u16(0, 1), ...u16(0, 14 + pairs.length * 6, 1), ...u16(pairs.length, 12, 1, 6), ...pairs.flatMap((p) => u16(...p))];

// ---- CFF: the same shapes as charstrings
const num = (v) => (v >= -107 && v <= 107 ? [v + 139] : [28, ...u16(v)]);
const ops = (...list) => list.flatMap((x) => (typeof x == "string" ? [{ rmoveto: 21, rlineto: 5, hlineto: 6, vlineto: 7, rrcurveto: 8, callsubr: 10, ret: 11, endchar: 14 }[x]] : num(x)));
const index = (items) => {
  if (!items.length) return u16(0);
  const offsets = [1];
  for (const it of items) offsets.push(offsets.at(-1) + it.length);
  return [...u16(items.length), 2, ...u16(...offsets), ...items.flat()];
};
function cff() {
  // Subroutine 0 (called as −107): up 700, across 200, down 700: f's box, once it has moved.
  const subrs = index([ops(700, "vlineto", 200, "hlineto", -700, "vlineto", "ret")]);
  const strings = index([
    ops(100, 0, "rmoveto", 700, 400, -700, "vlineto", "endchar"),
    ops("endchar"),
    ops(0, 0, "rmoveto", 300, 700, 300, -700, "rlineto", "endchar"),
    ops(0, 700, "rmoveto", 600, 0, -300, -700, "rlineto", "endchar"),
    // o: the same four curves, each a quadratic raised to a cubic by hand.
    ops(300, 0, "rmoveto", ...[[-250, 0, 0, 250], [0, 250, 250, 0], [250, 0, 0, -250], [0, -250, -250, 0]].flatMap(([ax, ay, bx, by]) => {
      const r = (v) => Math.round(v * 2 / 3);
      return [r(ax), r(ay), ax + bx - r(ax) - r(bx), ay + by - r(ay) - r(by), r(bx), r(by)];
    }), "rrcurveto", "endchar"),
    ops(50, 0, "rmoveto", -107, "callsubr", "endchar"),
    ops(50, 0, "rmoveto", 500, "vlineto", 150, "hlineto", -500, "vlineto", "endchar"),
    ops(50, 0, "rmoveto", -107, "callsubr", 80, 0, "rmoveto", 500, "vlineto", 150, "hlineto", -500, "vlineto", "endchar"),
  ]);
  const int5 = (v) => [29, ...u32(v)];
  const headPart = [1, 0, 4, 1];
  const names = index([tag("MoteTest")]);
  const empty = index([]);
  const priv = [...int5(6), 19];
  // The top dictionary: where the charstrings are (17), and the private dictionary's size and place (18).
  const topSize = 5 + 1 + 5 + 5 + 1;
  const before = headPart.length + names.length + (2 + 1 + 4 + topSize) + empty.length + empty.length;
  const top = index([[...int5(before), 17, ...int5(priv.length), ...int5(before + strings.length), 18]]);
  return [...headPart, ...names, ...top, ...empty, ...empty, ...strings, ...priv, ...subrs];
}

// ---- the files
function sum(b) { let s = 0; for (let i = 0; i < b.length; i += 4) s = (s + ((b[i] << 24) | (b[i + 1] << 16) | (b[i + 2] << 8) | b[i + 3])) >>> 0; return s; }
function sfnt(kind, tables, base = 0) {
  const names = Object.keys(tables).sort();
  const n = names.length;
  let power = 1, log = 0;
  while (power * 2 <= n) { power *= 2; log++; }
  const dir = [...kind, ...u16(n, power * 16, log, n * 16 - power * 16)];
  let at = base + 12 + n * 16;
  const body = [];
  for (const t of names) {
    const data = pad(tables[t]);
    dir.push(...tag(t), ...u32(sum(data), at, tables[t].length));
    body.push(...data);
    at += data.length;
  }
  return [...dir, ...body];
}
const common = (family) => ({ "OS/2": os2, cmap: cmap(), hhea, hmtx, name: name(family), post });
const ttf = sfnt(u32(0x00010000), { ...common("Mote Test"), head: head(1), maxp: maxpTrue, glyf, loca, GPOS: gpos, GSUB: gsub });
const old = (base) => sfnt(u32(0x00010000), { ...common("Mote Test Kern"), head: head(1), maxp: maxpTrue, glyf, loca, kern }, base);
const otf = sfnt(tag("OTTO"), { ...common("Mote Test CFF"), head: head(0), maxp: maxpCff, "CFF ": cff(), GPOS: gpos, GSUB: gsub });

function woff(font) {
  const n = (font[4] << 8) | font[5];
  const records = [], body = [];
  let at = 44 + n * 20;
  const rd = (o) => ((font[o] << 24) | (font[o + 1] << 16) | (font[o + 2] << 8) | font[o + 3]) >>> 0;
  for (let i = 0; i < n; i++) {
    const r = 12 + i * 16;
    const raw = font.slice(rd(r + 8), rd(r + 8) + rd(r + 12));
    const packed = [...deflateSync(Buffer.from(raw), { level: 9 })];
    const data = packed.length < raw.length ? packed : raw;
    records.push(...font.slice(r, r + 4), ...u32(at, data.length, raw.length, rd(r + 4)));
    body.push(...pad(data));
    at += pad(data).length;
  }
  return [...tag("wOFF"), ...font.slice(0, 4), ...u32(at), ...u16(n, 0), ...u32(font.length), ...u16(1, 0), ...u32(0, 0, 0, 0, 0), ...records, ...body];
}
// A collection: the header, where each font's directory is, then the fonts (their tables' places counted from the file's start).
const second = 12 + 2 * 4 + ttf.length;
const ttc = [...tag("ttcf"), ...u32(0x00010000, 2, 20, second), ...sfnt(u32(0x00010000), { ...common("Mote Test"), head: head(1), maxp: maxpTrue, glyf, loca, GPOS: gpos, GSUB: gsub }, 20), ...old(second)];

for (const [file, bytes] of Object.entries({ "mote-test.ttf": ttf, "mote-test-kern.ttf": old(0), "mote-test.otf": otf, "mote-test.woff": woff(ttf), "mote-test.ttc": ttc })) {
  writeFileSync(join(here, file), Uint8Array.from(bytes));
  console.log(file, bytes.length);
}
