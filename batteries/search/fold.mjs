// Writes `fold.rs`, the search battery's tables of characters, from the host's own Unicode
// (String.prototype.normalize and its \p{…} classes). Run it again, with node or bun, when the
// rules below change:
//
//   node batteries/search/fold.mjs
//
// What a character folds to, for searching: its compatibility decomposition (NFKD), less the
// marks that are accents (the blocks of combining diacritics, Hebrew points, Arabic vowel signs),
// lower-cased; and a few letters that are not decomposed but are read as plain ones (ß, ø, ł …,
// `extra` below). A character whose decomposition keeps a mark that is not an accent (a kana's
// voicing mark, an Indic sign) is left as it is, and so are Hangul syllables, which are words'
// letters, not a letter and its accent. Only the characters that fold to something other than
// their plain lower case are listed: for any other, the battery lower-cases.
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

// Letters read as plain ones that Unicode does not decompose.
const extra = { "ß": "ss", "ẞ": "ss", "ı": "i", "ø": "o", "Ø": "o", "ł": "l", "Ł": "l", "đ": "d", "Đ": "d", "ħ": "h", "Ħ": "h", "æ": "ae", "Æ": "ae", "œ": "oe", "Œ": "oe", "þ": "th", "Þ": "th", "ð": "d", "Ð": "d", "ŧ": "t", "Ŧ": "t", "ŀ": "l", "Ŀ": "l" };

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
    // (A decomposition that keeps a mark that is not an accent: the character stays whole.)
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
const push = (list, cp) => {
  const last = list[list.length - 1];
  if (last && last[1] == cp - 1) last[1] = cp;
  else list.push([cp, cp]);
};
for (let cp = 0x80; cp <= 0x10ffff; cp++) {
  if (cp >= 0xd800 && cp <= 0xdfff) continue;
  const ch = String.fromCodePoint(cp);
  if (isMark(ch)) push(marks, cp);
  // (And the katakana's prolonged sound mark, ー, which Unicode counts as common to scripts.)
  if ((cjkRe.test(ch) && /[\p{L}\p{N}]/u.test(ch)) || cp == 0x30fc) push(cjk, cp);
  const f = fold(ch);
  if (f != ch.toLowerCase()) entries.push([cp, f]);
}

const text = entries.map(([, f]) => f).join("");
const utf8 = (s) => Buffer.byteLength(s, "utf8");
// Offsets are in bytes of the UTF-8 text.
const offsets = [];
let bytes = 0;
for (const [, f] of entries) {
  offsets.push(bytes);
  bytes += utf8(f);
}
offsets.push(bytes);
const chunk = (xs, per) => {
  const lines = [];
  for (let i = 0; i < xs.length; i += per) lines.push("    " + xs.slice(i, i + per).join(", ") + ",");
  return lines.join("\n");
};
const hex = (n) => "0x" + n.toString(16);
const esc = (s) => [...s].map((c) => (c == "\\" || c == '"' ? "\\" + c : c.codePointAt(0) < 0x20 || c.codePointAt(0) > 0x7e ? `\\u{${c.codePointAt(0).toString(16)}}` : c)).join("");
const out = `// Written by fold.mjs from the Unicode of ${typeof Bun != "undefined" ? "Bun " + Bun.version : "Node " + process.version} (${process.versions.icu ? "ICU " + process.versions.icu + ", Unicode " + process.versions.unicode : "its JavaScriptCore"}). Do not edit: run it again.

/// The characters that fold to something other than their lower case, in order.
static FOLD_FROM: [u32; ${entries.length}] = [
${chunk(entries.map(([cp]) => hex(cp)), 12)}
];
/// Where each one's folding starts in FOLD_TO (bytes), and one more for the end.
static FOLD_AT: [u32; ${offsets.length}] = [
${chunk(offsets, 16)}
];
static FOLD_TO: &str = "${esc(text)}";

/// The marks (Unicode's general category M), as ranges: part of a word, not between words.
static MARKS: [(u32, u32); ${marks.length}] = [
${chunk(marks.map(([a, b]) => `(${hex(a)}, ${hex(b)})`), 6)}
];

/// Han, hiragana, katakana and Hangul letters, as ranges: indexed as pairs of characters.
static CJK: [(u32, u32); ${cjk.length}] = [
${chunk(cjk.map(([a, b]) => `(${hex(a)}, ${hex(b)})`), 6)}
];
`;
writeFileSync(join(dirname(fileURLToPath(import.meta.url)), "fold.rs"), out);
console.log(`${entries.length} foldings, ${marks.length} ranges of marks, ${cjk.length} of CJK letters`);
