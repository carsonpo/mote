// Generates `fold.bin` for the Flint search battery (`batteries/search/lib.fl`).
// What a character folds to, for searching: its compatibility decomposition (NFKD), less the
// marks that are accents (the blocks of combining diacritics, Hebrew points, Arabic vowel signs),
// lower-cased; and a few letters that are not decomposed but are read as plain ones (ß, ø, ł …,
// `extra` below). A character whose decomposition keeps a mark that is not an accent (a kana's
// voicing mark, an Indic sign) is left as it is, and so are Hangul syllables, which are words'
// letters, not a letter and its accent. Only the characters that fold to something other than
// their plain lower case are listed: for any other, the battery lower-cases (`chars.fl`).
//
// Run with: bun batteries/search/fold_fl.mjs

import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const accent = (cp) =>
  (cp >= 0x300 && cp <= 0x36f) ||
  (cp >= 0x1ab0 && cp <= 0x1aff) ||
  (cp >= 0x1dc0 && cp <= 0x1dff) ||
  (cp >= 0x20d0 && cp <= 0x20ff) ||
  (cp >= 0xfe20 && cp <= 0xfe2f) ||
  (cp >= 0x591 && cp <= 0x5c7 && /\p{Mn}/u.test(String.fromCodePoint(cp))) ||
  (cp >= 0x610 && cp <= 0x61a) ||
  (cp >= 0x64b && cp <= 0x65f) ||
  cp == 0x670 ||
  (cp >= 0x6d6 && cp <= 0x6ed && /\p{Mn}/u.test(String.fromCodePoint(cp)));

const extra = {
  "ß": "ss", "ẞ": "ss", "ı": "i", "ø": "o", "Ø": "o", "ł": "l", "Ł": "l",
  "đ": "d", "Đ": "d", "ħ": "h", "Ħ": "h", "æ": "ae", "Æ": "ae", "œ": "oe", "Œ": "oe",
  "þ": "th", "Þ": "th", "ð": "d", "Ð": "d", "ŧ": "t", "Ŧ": "t", "ŀ": "l", "Ŀ": "l",
};

const isMark = (s) => /\p{M}/u.test(s);
const fold = (ch) => {
  const cp = ch.codePointAt(0);
  if (extra[ch] != null) return extra[ch];
  if (accent(cp)) return "";
  if (cp >= 0xac00 && cp <= 0xd7a3) return ch.toLowerCase();
  let out = "";
  for (const x of ch.normalize("NFKD")) {
    const xc = x.codePointAt(0);
    if (accent(xc)) continue;
    if (isMark(x) && !isMark(ch)) return ch.toLowerCase();
    for (const y of x.toLowerCase()) {
      if (extra[y] != null) out += extra[y];
      else if (!accent(y.codePointAt(0))) out += y;
    }
  }
  return out;
};

const entries = [];
const marks = [];
const cjk = [];

const cjkRe = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u;
const alnumRe = /[\p{L}\p{N}]/u;

const pushRange = (list, cp) => {
  const last = list[list.length - 1];
  if (last && last[1] == cp - 1) last[1] = cp;
  else list.push([cp, cp]);
};

for (let cp = 0x80; cp <= 0x10ffff; cp++) {
  if (cp >= 0xd800 && cp <= 0xdfff) continue;
  const ch = String.fromCodePoint(cp);
  if (isMark(ch)) pushRange(marks, cp);
  if ((cjkRe.test(ch) && alnumRe.test(ch)) || cp == 0x30fc) pushRange(cjk, cp);
  const f = fold(ch);
  if (f !== ch.toLowerCase()) entries.push([cp, f]);
}

const foldToChunks = [];
const offsets = [];
let bytePos = 0;
const enc = new TextEncoder();
for (const [, f] of entries) {
  offsets.push(bytePos);
  const b = enc.encode(f);
  foldToChunks.push(b);
  bytePos += b.length;
}
offsets.push(bytePos);
const foldToBytes = new Uint8Array(bytePos);
let p = 0;
for (const b of foldToChunks) {
  foldToBytes.set(b, p);
  p += b.length;
}

const align4 = (n) => (n + 3) & ~3;
const HDR = 9 * 4;
const offFoldFrom = HDR;
const offFoldAt = offFoldFrom + entries.length * 4;
const offFoldTo = offFoldAt + offsets.length * 4;
const offMarks = align4(offFoldTo + foldToBytes.length);
const offCjk = offMarks + marks.length * 8;
const totalLen = offCjk + cjk.length * 8;

const buf = new Uint8Array(totalLen);
const dv = new DataView(buf.buffer);
const hdr = [
  entries.length,
  offFoldFrom,
  offFoldAt,
  offFoldTo,
  foldToBytes.length,
  offMarks,
  marks.length,
  offCjk,
  cjk.length,
];
for (let i = 0; i < hdr.length; i++) dv.setUint32(i * 4, hdr[i], true);

for (let i = 0; i < entries.length; i++) dv.setUint32(offFoldFrom + i * 4, entries[i][0], true);
for (let i = 0; i < offsets.length; i++) dv.setUint32(offFoldAt + i * 4, offsets[i], true);
buf.set(foldToBytes, offFoldTo);

const writeRanges = (off, list) => {
  for (let i = 0; i < list.length; i++) {
    dv.setUint32(off + i * 8, list[i][0], true);
    dv.setUint32(off + i * 8 + 4, list[i][1], true);
  }
};
writeRanges(offMarks, marks);
writeRanges(offCjk, cjk);

const outPath = join(dirname(fileURLToPath(import.meta.url)), "fold.bin");
writeFileSync(outPath, buf);
console.log(
  `fold.bin: ${totalLen} bytes (${entries.length} folds, ${marks.length} marks, ${cjk.length} cjk)`
);
