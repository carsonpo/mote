// The corpora tests/charsets reads (tests/all.sh real_charsets): for each of the WHATWG Encoding
// Standard's seven multi-byte encodings,
//   <name>.valid.bin  every pointer of its index as the bytes that name it, then every code point
//                     the index maps as the standard's encoder writes it (gb18030: every code point
//                     of Unicode, its four-byte ranges too), and the few sequences the decoder reads
//                     outside the index (Shift_JIS's EUDC, Big5's four pairs, the single bytes);
//   <name>.valid.txt  what the standard says that reads as (UTF-8), worked out from the index alone;
//   <name>.bad.bin    malformed and edge records: every pair of bytes from 0x80, and each
//                     encoding's longer sequences and escapes, each record ended by a line feed
//                     (which ends a sequence left open, in all but ISO-2022-JP);
//   <name>.bad.len    each record's length, a byte each; <name>.bad.cls its class, a byte each (an
//                     index into the classes in counts.json).
// The index files are fetched at the commit, and held to the SHA-256s, of tools/charset-index.mjs,
// and kept in tests/out/charsets-index (git ignores it). A fetch that fails, or a wrong hash, stops
// this with the file's name: nothing is skipped.
//
//   node tests/charsets_make.mjs <folder>
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { entries, indexFile } from "../tools/charset-index.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const out = process.argv[2];
if (!out) {
  console.error("usage: node tests/charsets_make.mjs <folder>");
  process.exit(2);
}
mkdirSync(out, { recursive: true });
const keep = join(here, "out", "charsets-index");
const index = async (name) => {
  try {
    return entries(await indexFile(name, keep));
  } catch (e) {
    console.error(`charsets_make: ${e.message}`);
    process.exit(1);
  }
};
const jis0208 = await index("index-jis0208.txt");
const jis0212 = await index("index-jis0212.txt");
const gb18030 = await index("index-gb18030.txt");
const ranges = await index("index-gb18030-ranges.txt");
const big5 = await index("index-big5.txt");
const eucKr = await index("index-euc-kr.txt");

// The index pointer for a code point (the first), with some pointers left out.
const pointerOf = (list, skip = () => false) => {
  const m = new Map();
  for (const [p, c] of list) if (!skip(p) && !m.has(c)) m.set(c, p);
  return m;
};
const codePointOf = (list) => new Map(list);
const distinct = (list) => [...new Set(list.map(([, c]) => c))];

// A corpus: bytes, and the code points they read as.
const corpus = () => {
  const bytes = [];
  const text = [];
  return {
    bytes,
    text,
    add(bs, cps) {
      for (const b of bs) bytes.push(b);
      for (const c of [cps].flat()) text.push(String.fromCodePoint(c));
    },
  };
};
const ascii = (c) => {
  for (let b = 0; b < 0x80; b++) c.add([b], b);
};
const write = (name, c) => {
  writeFileSync(join(out, `${name}.valid.bin`), Buffer.from(c.bytes));
  writeFileSync(join(out, `${name}.valid.txt`), c.text.join(""));
  return { bytes: c.bytes.length, characters: c.text.length };
};
const counts = {};

// ---- Shift_JIS
{
  const c = corpus();
  ascii(c);
  c.add([0x80], 0x80);
  for (let b = 0xa1; b <= 0xdf; b++) c.add([b], 0xff61 - 0xa1 + b);
  const sjis = (p) => {
    const lead = Math.floor(p / 188);
    const trail = p % 188;
    return [lead + (lead < 0x1f ? 0x81 : 0xc1), trail + (trail < 0x3f ? 0x40 : 0x41)];
  };
  for (const [p, cp] of jis0208) c.add(sjis(p), cp);
  // (EUDC: the pointers 8836 to 10715 read as Private Use, by the decoder's own rule.)
  for (let p = 8836; p <= 10715; p++) c.add(sjis(p), 0xe000 - 8836 + p);
  const enc = pointerOf(jis0208, (p) => p >= 8272 && p <= 8835);
  let encoded = 0;
  for (const cp of distinct(jis0208)) {
    const p = enc.get(cp);
    if (p === undefined) continue;
    c.add(sjis(p), cp);
    encoded++;
  }
  counts.shift_jis = { pointers: jis0208.length, encoded, ...write("shift_jis", c) };
}

// ---- EUC-JP
{
  const c = corpus();
  ascii(c);
  for (let b = 0xa1; b <= 0xdf; b++) c.add([0x8e, b], 0xff61 - 0xa1 + b);
  const euc = (p) => [Math.floor(p / 94) + 0xa1, (p % 94) + 0xa1];
  for (const [p, cp] of jis0208) if (p < 94 * 94) c.add(euc(p), cp);
  for (const [p, cp] of jis0212) c.add([0x8f, ...euc(p)], cp);
  const enc = pointerOf(jis0208);
  let encoded = 0;
  for (const cp of distinct(jis0208)) {
    const p = enc.get(cp);
    if (p === undefined || p >= 8836) continue;
    c.add(euc(p), cp);
    encoded++;
  }
  counts["euc-jp"] = { pointers: jis0208.filter(([p]) => p < 8836).length + jis0212.length, encoded, ...write("euc-jp", c) };
}

// ---- ISO-2022-JP: the standard's encoder, run over ASCII, ¥ and ‾, and every code point of
// index jis0208 it writes; then every pointer as written after ESC $ B, and katakana after ESC ( I.
{
  const c = corpus();
  const enc = pointerOf(jis0208);
  let state = "ascii";
  const encode = (cp) => {
    const bytes = [];
    for (;;) {
      if ((state === "ascii" || state === "roman") && [0x0e, 0x0f, 0x1b].includes(cp)) throw new Error("not written");
      if (state === "ascii" && cp < 0x80) return [...bytes, cp];
      if (state === "roman" && ((cp < 0x80 && cp !== 0x5c && cp !== 0x7e) || cp === 0xa5 || cp === 0x203e))
        return [...bytes, cp === 0xa5 ? 0x5c : cp === 0x203e ? 0x7e : cp];
      if (cp < 0x80) {
        state = "ascii";
        bytes.push(0x1b, 0x28, 0x42);
        continue;
      }
      if ((cp === 0xa5 || cp === 0x203e) && state !== "roman") {
        state = "roman";
        bytes.push(0x1b, 0x28, 0x4a);
        continue;
      }
      const p = enc.get(cp === 0x2212 ? 0xff0d : cp);
      if (p === undefined) throw new Error("not written");
      if (state !== "jis0208") {
        state = "jis0208";
        bytes.push(0x1b, 0x24, 0x42);
        continue;
      }
      return [...bytes, Math.floor(p / 94) + 0x21, (p % 94) + 0x21];
    }
  };
  const put = (cp) => c.add(encode(cp), cp);
  for (let b = 0; b < 0x80; b++) if (![0x0e, 0x0f, 0x1b].includes(b)) put(b);
  put(0xa5);
  put(0x203e);
  let encoded = 0;
  for (const cp of distinct(jis0208)) {
    const p = enc.get(cp);
    if (p === undefined || p >= 8836) continue;
    put(cp);
    encoded++;
    // (And back to ASCII now and then, so the escapes are read in many places.)
    if (encoded % 97 === 0) put(0x41);
  }
  put(0x41);
  c.add([0x1b, 0x24, 0x40], []);
  for (const [p, cp] of jis0208) if (p < 8836) c.add([Math.floor(p / 94) + 0x21, (p % 94) + 0x21], cp);
  c.add([0x1b, 0x28, 0x49], []);
  for (let b = 0x21; b <= 0x5f; b++) c.add([b], 0xff61 - 0x21 + b);
  c.add([0x1b, 0x28, 0x42], []);
  counts["iso-2022-jp"] = { pointers: jis0208.filter(([p]) => p < 8836).length, encoded, ...write("iso-2022-jp", c) };
}

// ---- gb18030 and GBK
// (The last of the ranges whose column k is not more than v.)
const lastRange = (k, v) => {
  let [lo, hi] = [0, ranges.length - 1];
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (ranges[mid][k] <= v) lo = mid;
    else hi = mid - 1;
  }
  return ranges[lo];
};
const rangesCodePoint = (p) => {
  if ((p > 39419 && p < 189000) || p > 1237575) return null;
  if (p === 7457) return 0xe7c7;
  const [offset, cp] = lastRange(0, p);
  return cp + p - offset;
};
const rangesPointer = (cp) => {
  if (cp === 0xe7c7) return 7457;
  const [pointer, offset] = lastRange(1, cp);
  return pointer + cp - offset;
};
{
  const two = (p) => {
    const trail = p % 190;
    return [Math.floor(p / 190) + 0x81, trail + (trail < 0x3f ? 0x40 : 0x41)];
  };
  const read2 = codePointOf(gb18030);
  const enc = pointerOf(gb18030);
  // The encoder's table of Private Use code points written as two bytes (GB18030-2005's).
  const side = new Map([
    [0xe78d, [0xa6, 0xd9]], [0xe78e, [0xa6, 0xda]], [0xe78f, [0xa6, 0xdb]], [0xe790, [0xa6, 0xdc]],
    [0xe791, [0xa6, 0xdd]], [0xe792, [0xa6, 0xde]], [0xe793, [0xa6, 0xdf]], [0xe794, [0xa6, 0xec]],
    [0xe795, [0xa6, 0xed]], [0xe796, [0xa6, 0xf3]], [0xe81e, [0xfe, 0x59]], [0xe826, [0xfe, 0x61]],
    [0xe82b, [0xfe, 0x66]], [0xe82c, [0xfe, 0x67]], [0xe832, [0xfe, 0x6d]], [0xe843, [0xfe, 0x7e]],
    [0xe854, [0xfe, 0x90]], [0xe864, [0xfe, 0xa0]],
  ]);
  // What two bytes read as: the index's code point at their pointer.
  const reads = ([a, b]) => read2.get((a - 0x81) * 190 + b - (b < 0x7f ? 0x40 : 0x41));
  for (const gbk of [true, false]) {
    const c = corpus();
    // (gb18030 begins with U+FEFF, in four bytes: a text that begins so keeps it, as the standard's
    // decode does for every encoding but UTF-8 and UTF-16.)
    if (!gbk) c.add([0x84, 0x31, 0x95, 0x33], 0xfeff);
    ascii(c);
    c.add([0x80], 0x20ac);
    for (const [p, cp] of gb18030) c.add(two(p), cp);
    let encoded = 0;
    let four = 0;
    // The encoder, over every code point of Unicode (bar the surrogates), as gb18030 writes it;
    // as GBK writes it, those it can.
    for (let cp = 0x80; cp <= 0x10ffff; cp++) {
      if (cp >= 0xd800 && cp <= 0xdfff) continue;
      if (cp === 0xe5e5) continue;
      if (gbk && cp === 0x20ac) {
        c.add([0x80], 0x20ac);
        continue;
      }
      const s = side.get(cp);
      if (s) {
        c.add(s, reads(s));
        encoded++;
        continue;
      }
      const p = enc.get(cp);
      if (p !== undefined) {
        c.add(two(p), cp);
        encoded++;
        continue;
      }
      if (gbk) continue;
      let q = rangesPointer(cp);
      const b1 = Math.floor(q / 12600);
      q %= 12600;
      const b2 = Math.floor(q / 1260);
      q %= 1260;
      const bytes = [b1 + 0x81, b2 + 0x30, Math.floor(q / 10) + 0x81, (q % 10) + 0x30];
      const back = rangesCodePoint(rangesPointer(cp));
      c.add(bytes, back);
      four++;
    }
    counts[gbk ? "gbk" : "gb18030"] = { pointers: gb18030.length, encoded, four, ...write(gbk ? "gbk" : "gb18030", c) };
  }
}

// ---- Big5
{
  const c = corpus();
  ascii(c);
  const bytesOf = (p) => {
    const trail = p % 157;
    return [Math.floor(p / 157) + 0x81, trail + (trail < 0x3f ? 0x40 : 0x62)];
  };
  for (const [p, cp] of big5) c.add(bytesOf(p), cp);
  // (The four pointers the decoder reads as two code points each.)
  for (const [p, cps] of [[1133, [0xca, 0x304]], [1135, [0xca, 0x30c]], [1164, [0xea, 0x304]], [1166, [0xea, 0x30c]]]) c.add(bytesOf(p), cps);
  // The encoder: index Big5 less the pointers of Hong Kong's extensions below (0xA1 - 0x81) × 157,
  // and the last pointer of six code points.
  const kept = big5.filter(([p]) => p >= (0xa1 - 0x81) * 157);
  const first = pointerOf(kept);
  const last = new Map();
  for (const [p, cp] of kept) last.set(cp, p);
  let encoded = 0;
  for (const cp of distinct(big5)) {
    const p = [0x2550, 0x255e, 0x2561, 0x256a, 0x5341, 0x5345].includes(cp) ? last.get(cp) : first.get(cp);
    if (p === undefined) continue;
    c.add(bytesOf(p), cp);
    encoded++;
  }
  counts.big5 = { pointers: big5.length, encoded, ...write("big5", c) };
}

// ---- EUC-KR
{
  const c = corpus();
  ascii(c);
  const bytesOf = (p) => [Math.floor(p / 190) + 0x81, (p % 190) + 0x41];
  for (const [p, cp] of eucKr) c.add(bytesOf(p), cp);
  const enc = pointerOf(eucKr);
  let encoded = 0;
  for (const cp of distinct(eucKr)) {
    c.add(bytesOf(enc.get(cp)), cp);
    encoded++;
  }
  counts["euc-kr"] = { pointers: eucKr.length, encoded, ...write("euc-kr", c) };
}

// ---- The malformed and edge records, each ended by a line feed.
const NAMES = ["shift_jis", "euc-jp", "iso-2022-jp", "gbk", "gb18030", "big5", "euc-kr"];
const classes = [];
for (const name of NAMES) {
  const bytes = [];
  const lengths = [];
  const kinds = [];
  const rec = (cls, bs) => {
    if (!classes.includes(cls)) classes.push(cls);
    kinds.push(classes.indexOf(cls));
    lengths.push(bs.length + 1);
    for (const b of bs) bytes.push(b);
    bytes.push(0x0a);
  };
  for (let a = 0x80; a <= 0xff; a++) for (let b = 0; b <= 0xff; b++) rec("a byte from 0x80, then any", [a, b]);
  for (let a = 0x80; a <= 0xff; a++) rec("a byte from 0x80 at the end", [a]);
  if (name === "gb18030" || name === "gbk") {
    for (let a = 0x81; a <= 0xfe; a += 5)
      for (let b = 0x2e; b <= 0x3a; b++)
        for (let c = 0; c <= 0xff; c++) for (const d of [0x30, 0x39, 0x2f, 0x3a, 0x41, 0x81]) rec("four bytes, the third and fourth any", [a, b, c, d]);
    for (const a of [0x81, 0x84, 0x8f, 0x90, 0xe3, 0xe4, 0xfd, 0xfe]) for (let b = 0x30; b <= 0x39; b++) for (let c = 0x81; c <= 0xfe; c++) for (let d = 0x30; d <= 0x39; d++) rec("four bytes in and out of the ranges", [a, b, c, d]);
    for (const tail of [[0x81, 0x30], [0x81, 0x30, 0x81], [0xfe, 0x39, 0xfe]]) rec("cut short", tail);
  }
  if (name === "euc-jp") {
    for (const x of [0x8e, 0x8f]) for (let a = 0; a <= 0xff; a++) for (let b = 0; b <= 0xff; b++) rec("0x8E or 0x8F, then any two", [x, a, b]);
  }
  if (name === "iso-2022-jp") {
    for (const [cls, pre] of [
      ["after ESC ( B, any two", [0x1b, 0x28, 0x42]],
      ["after ESC ( J, any two", [0x1b, 0x28, 0x4a]],
      ["after ESC ( I, any two", [0x1b, 0x28, 0x49]],
      ["after ESC $ B, any two", [0x1b, 0x24, 0x42]],
      ["after ESC $ @, any two", [0x1b, 0x24, 0x40]],
    ])
      for (let a = 0; a <= 0xff; a++) for (let b = 0; b <= 0xff; b++) rec(cls, [...pre, a, b, 0x1b, 0x28, 0x42]);
    for (let a = 0; a <= 0xff; a++) for (let b = 0; b <= 0xff; b++) rec("ESC and any two", [0x1b, a, b, 0x41]);
    for (const bs of [[0x1b], [0x1b, 0x28], [0x1b, 0x24], [0x1b, 0x24, 0x42, 0x30], [0x1b, 0x24, 0x42, 0x30, 0x30, 0x1b, 0x24, 0x42, 0x1b, 0x28, 0x42], [0x1b, 0x28, 0x42, 0x1b, 0x28, 0x42, 0x41], [0x1b, 0x28, 0x4a, 0x5c, 0x7e, 0x1b, 0x28, 0x4a, 0x5c]])
      rec("escapes cut short or said twice", bs);
  }
  writeFileSync(join(out, `${name}.bad.bin`), Buffer.from(bytes));
  writeFileSync(join(out, `${name}.bad.len`), Buffer.from(lengths));
  writeFileSync(join(out, `${name}.bad.cls`), Buffer.from(kinds));
  counts[name] = { ...counts[name], records: lengths.length, badBytes: bytes.length };
}
writeFileSync(join(out, "counts.json"), JSON.stringify({ counts, classes }));
console.log(JSON.stringify(counts));
