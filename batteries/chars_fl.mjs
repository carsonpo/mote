// Generates `chars.bin` and `cased.bin` for `chars.fl`: which characters are letters or numbers, and what each
// is in lower case, as Unicode 16 has it (which the Rust batteries were built with).
//
// Three tables of u32, little-endian, after a header of six (each one's place in bytes, then its
// count):
//   letters   where a run of Alphabetic characters begins, where it ends, where the next begins…
//   alnum     the same for Alphabetic or a number (Nd, Nl, No)
//   lower     records of three: first, last (with the top bit set, every second one only), what is
//             added
//
// `cased.bin` has two tables of the first kind, for the one letter whose lower case hangs on what
// stands around it (Σ): the characters that are Cased, and those that are Case_Ignorable.
//
// Run with: bun batteries/chars_fl.mjs

import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// (Bun 1.5 knows Unicode 17. These letters, numbers and marks are new in it.)
if (!process.versions.unicode?.startsWith("17.")) throw Error(`this is Unicode ${process.versions.unicode}: say here which characters are newer than 16`);
const NEW = [
  [0x88f, 0x88f], [0xc5c, 0xc5c], [0xcdc, 0xcdc], [0xa7ce, 0xa7cf], [0xa7d2, 0xa7d2],
  [0xa7d4, 0xa7d4], [0xa7f1, 0xa7f1], [0x10940, 0x10959], [0x10ec5, 0x10ec7],
  [0x10efa, 0x10efb], [0x11b60, 0x11b67], [0x11db0, 0x11ddb], [0x11de0, 0x11de9],
  [0x1acf, 0x1add], [0x1ae0, 0x1aeb], [0x16ea0, 0x16eb8], [0x16ebb, 0x16ed3], [0x16ff2, 0x16ff6], [0x187f8, 0x187ff],
  [0x18d09, 0x18d1e], [0x18d80, 0x18df2], [0x1e6c0, 0x1e6de], [0x1e6e0, 0x1e6f5],
  [0x1e6fe, 0x1e6ff], [0x2b73a, 0x2b73f], [0x2cea2, 0x2cead], [0x323b0, 0x33479],
];
const isNew = (c) => NEW.some(([a, b]) => a <= c && c <= b);

const chars = [];
for (let c = 0; c < 0x110000; c++) if (c < 0xd800 || c > 0xdfff) chars.push([c, String.fromCodePoint(c)]);

function edges(re, also) {
  const out = [];
  let inside = false, next = 0;
  for (const [c, s] of chars) {
    const y = (!isNew(c) && re.test(s)) || c == also;
    if (c != next && inside) { out.push(next); inside = false; }
    if (y != inside) { out.push(c); inside = y; }
    next = c + 1;
  }
  if (inside) out.push(next);
  return out;
}

const lower = [];
for (const [c, s] of chars) {
  if (isNew(c) || c == 0x130) continue; // (İ is two characters: chars.fl says so itself.)
  const l = s.toLowerCase().codePointAt(0);
  if (l == c) continue;
  const by = l - c, was = lower.at(-1);
  if (was && was.by == by && c - was.last == (was.step || c - was.last) && c - was.last <= 2) {
    was.step = c - was.last;
    was.last = c;
  } else lower.push({ first: c, last: c, step: 0, by });
}

function write(name, tables, size) {
  const head = [];
  let at = 8 * tables.length;
  for (const t of tables) head.push(at), (at += 4 * t.length);
  head.push(...tables.map((t, i) => t.length / (size[i] ?? 1)));
  const all = [...head, ...tables.flat()];
  const out = new DataView(new ArrayBuffer(4 * all.length));
  all.forEach((v, i) => out.setUint32(4 * i, v, true));
  writeFileSync(join(dirname(fileURLToPath(import.meta.url)), name), out);
  console.log(`${name}: ${4 * all.length} bytes (${head.slice(tables.length).join(", ")})`);
}
write("chars.bin", [edges(/\p{Alphabetic}/u), edges(/[\p{Alphabetic}\p{N}]/u), lower.flatMap((r) => [r.first, r.step == 2 ? r.last + 0x80000000 : r.last, r.by >>> 0])], [1, 1, 3]);
// (U+0295 was a small letter until Unicode 17.)
write("cased.bin", [edges(/\p{Cased}/u, 0x295), edges(/\p{Case_Ignorable}/u)], []);
