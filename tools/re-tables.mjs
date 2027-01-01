// Writes batteries/re/tables.bin: the Unicode data the `re` engine needs, read
// from the JavaScript engine that runs this script (its own `\p{…}` and its
// own case-insensitive matching), so nothing is downloaded and the tables are
// the same Unicode version as the RegExp the engine is compared against.
//
//   node tools/re-tables.mjs
//
// What it writes:
//   - every General_Category value, as ranges (the groups L, LC, M, N, P, S,
//     Z, C and Cn are made from these by the engine);
//   - every script, as Script and as Script_Extensions;
//   - the binary properties JavaScript has, but the few the engine works out
//     itself (Any, ASCII, Assigned) and seven left out (see BINARY);
//   - the names and aliases of each, as JavaScript accepts them;
//   - case folding twice over: the "u" kind (simple case folding) and the
//     kind without "u" (by toUpperCase, as ECMAScript's Canonicalize says).
// A table is a run of LEB128 numbers: for each range, the gap from the end
// of the one before (or from 0), then its length less one.
//
// The file, all numbers u32 and little-endian:
//   - 18 of them: how many entries each directory has and where it is (the
//     categories, their names, Script, Script_Extensions, the scripts' names,
//     the binary properties), then where each of the two foldings is, its
//     bytes and its entries;
//   - the directories, four numbers an entry: where a name is and its length,
//     and where what it stands for is (a table, or a short name) and its length;
//   - the names and tables themselves, each written once.
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

// Every code point but the surrogates, in one string, and where each starts in it.
const cps = [];
for (let c = 0; c <= 0x10ffff; c++) if (c < 0xd800 || c > 0xdfff) cps.push(c);
const fromCps = (list) => {
  let s = "";
  for (let i = 0; i < list.length; i += 10000) s += String.fromCodePoint(...list.slice(i, i + 10000));
  return s;
};
const all = fromCps(cps);
const unitToCp = new Map();
{
  let u = 0;
  for (const c of cps) {
    unitToCp.set(u, c);
    u += c > 0xffff ? 2 : 1;
  }
}

/** The ranges of what `\p{name}` matches, as [start, end] pairs. */
function ranges(name) {
  const re = new RegExp(`\\p{${name}}+`, "gu");
  const out = [];
  for (const m of all.matchAll(re)) {
    const a = unitToCp.get(m.index);
    // A run in the string is a run of code points, but across the surrogates' gap.
    let s = a;
    let prev = a;
    for (const ch of m[0]) {
      const c = ch.codePointAt(0);
      if (c != prev && c != prev + 1) {
        out.push([s, prev]);
        s = c;
      }
      prev = c;
    }
    out.push([s, prev]);
  }
  if (name == "gc=Cs" || name == "General_Category=Surrogate") return [[0xd800, 0xdfff]];
  return merge(out);
}

function merge(rs) {
  rs.sort((x, y) => x[0] - y[0]);
  const out = [];
  for (const r of rs) {
    const last = out[out.length - 1];
    if (last && r[0] <= last[1] + 1) last[1] = Math.max(last[1], r[1]);
    else out.push([...r]);
  }
  return out;
}

function leb(n, out) {
  do {
    let b = n & 127;
    n = Math.floor(n / 128);
    if (n) b |= 128;
    out.push(b);
  } while (n);
}

function pack(rs) {
  const out = [];
  let end = 0;
  for (const [a, b] of rs) {
    leb(a - end, out);
    leb(b - a, out);
    end = b + 1;
  }
  return out;
}

const valid = (p) => {
  try {
    new RegExp(`\\p{${p}}`, "u");
    return true;
  } catch {
    return false;
  }
};

// General categories: the short name first, then the aliases JavaScript takes.
const GC = [
  ["Lu", "Uppercase_Letter"], ["Ll", "Lowercase_Letter"], ["Lt", "Titlecase_Letter"], ["Lm", "Modifier_Letter"],
  ["Lo", "Other_Letter"], ["Mn", "Nonspacing_Mark"], ["Mc", "Spacing_Mark"], ["Me", "Enclosing_Mark"],
  ["Nd", "Decimal_Number", "digit"], ["Nl", "Letter_Number"], ["No", "Other_Number"], ["Pc", "Connector_Punctuation"],
  ["Pd", "Dash_Punctuation"], ["Ps", "Open_Punctuation"], ["Pe", "Close_Punctuation"], ["Pi", "Initial_Punctuation"],
  ["Pf", "Final_Punctuation"], ["Po", "Other_Punctuation"], ["Sm", "Math_Symbol"], ["Sc", "Currency_Symbol"],
  ["Sk", "Modifier_Symbol"], ["So", "Other_Symbol"], ["Zs", "Space_Separator"], ["Zl", "Line_Separator"],
  ["Zp", "Paragraph_Separator"], ["Cc", "Control", "cntrl"], ["Cf", "Format"], ["Cs", "Surrogate"], ["Co", "Private_Use"],
];
// The groups, which the engine makes from the values above.
const GROUPS = [
  ["L", "Letter"], ["LC", "Cased_Letter"], ["M", "Mark", "Combining_Mark"], ["N", "Number"],
  ["P", "Punctuation", "punct"], ["S", "Symbol"], ["Z", "Separator"], ["C", "Other"], ["Cn", "Unassigned"],
];
// Scripts (Unicode::UCD's list for Unicode 13, and those added since): the short name, then the long ones.
const SCRIPTS = `Adlm,Adlam Ahom,Ahom Hluw,Anatolian_Hieroglyphs Arab,Arabic Armn,Armenian Avst,Avestan Bali,Balinese
Bamu,Bamum Bass,Bassa_Vah Batk,Batak Beng,Bengali Bhks,Bhaiksuki Bopo,Bopomofo Brah,Brahmi Brai,Braille Bugi,Buginese
Buhd,Buhid Cans,Canadian_Aboriginal Cari,Carian Aghb,Caucasian_Albanian Cakm,Chakma Cham,Cham Cher,Cherokee
Chrs,Chorasmian Zyyy,Common Copt,Coptic,Qaac Xsux,Cuneiform Cprt,Cypriot Cyrl,Cyrillic Dsrt,Deseret Deva,Devanagari
Diak,Dives_Akuru Dogr,Dogra Dupl,Duployan Egyp,Egyptian_Hieroglyphs Elba,Elbasan Elym,Elymaic Ethi,Ethiopic
Geor,Georgian Glag,Glagolitic Goth,Gothic Gran,Grantha Grek,Greek Gujr,Gujarati Gong,Gunjala_Gondi Guru,Gurmukhi
Hani,Han Hang,Hangul Rohg,Hanifi_Rohingya Hano,Hanunoo Hatr,Hatran Hebr,Hebrew Hira,Hiragana Armi,Imperial_Aramaic
Zinh,Inherited,Qaai Phli,Inscriptional_Pahlavi Prti,Inscriptional_Parthian Java,Javanese Kthi,Kaithi Knda,Kannada
Kana,Katakana Kali,Kayah_Li Khar,Kharoshthi Kits,Khitan_Small_Script Khmr,Khmer Khoj,Khojki Sind,Khudawadi Laoo,Lao
Latn,Latin Lepc,Lepcha Limb,Limbu Lina,Linear_A Linb,Linear_B Lisu,Lisu Lyci,Lycian Lydi,Lydian Mahj,Mahajani
Maka,Makasar Mlym,Malayalam Mand,Mandaic Mani,Manichaean Marc,Marchen Gonm,Masaram_Gondi Medf,Medefaidrin
Mtei,Meetei_Mayek Mend,Mende_Kikakui Merc,Meroitic_Cursive Mero,Meroitic_Hieroglyphs Plrd,Miao Modi,Modi
Mong,Mongolian Mroo,Mro Mult,Multani Mymr,Myanmar Nbat,Nabataean Nand,Nandinagari Talu,New_Tai_Lue Newa,Newa Nkoo,Nko
Nshu,Nushu Hmnp,Nyiakeng_Puachue_Hmong Ogam,Ogham Olck,Ol_Chiki Hung,Old_Hungarian Ital,Old_Italic
Narb,Old_North_Arabian Perm,Old_Permic Xpeo,Old_Persian Sogo,Old_Sogdian Sarb,Old_South_Arabian Orkh,Old_Turkic
Orya,Oriya Osge,Osage Osma,Osmanya Hmng,Pahawh_Hmong Palm,Palmyrene Pauc,Pau_Cin_Hau Phag,Phags_Pa Phnx,Phoenician
Phlp,Psalter_Pahlavi Rjng,Rejang Runr,Runic Samr,Samaritan Saur,Saurashtra Shrd,Sharada Shaw,Shavian Sidd,Siddham
Sgnw,SignWriting Sinh,Sinhala Sogd,Sogdian Sora,Sora_Sompeng Soyo,Soyombo Sund,Sundanese Sylo,Syloti_Nagri
Syrc,Syriac Tglg,Tagalog Tagb,Tagbanwa Tale,Tai_Le Lana,Tai_Tham Tavt,Tai_Viet Takr,Takri Taml,Tamil Tang,Tangut
Telu,Telugu Thaa,Thaana Thai,Thai Tibt,Tibetan Tfng,Tifinagh Tirh,Tirhuta Ugar,Ugaritic Vaii,Vai Wcho,Wancho
Wara,Warang_Citi Yezi,Yezidi Yiii,Yi Zanb,Zanabazar_Square Cpmn,Cypro_Minoan Ougr,Old_Uyghur Tnsa,Tangsa Toto,Toto
Vith,Vithkuqi Kawi,Kawi Nagm,Nag_Mundari Gara,Garay Gukh,Gurung_Khema Krai,Kirat_Rai Onao,Ol_Onal Sunu,Sunuwar
Todr,Todhri Tutg,Tulu_Tigalari Sidt,Sidetic Tols,Tolong_Siki Berf,Beria_Erfe Tayo,Tai_Yo Zzzz,Unknown`
  .split(/\s+/)
  .map((s) => s.split(","));
// Binary properties: the long name, then the short ones. (Left out, for the size of the tables: the
// six Changes_When_… and Grapheme_Base, which patterns hardly use.)
const BINARY = [
  ["ASCII_Hex_Digit", "AHex"], ["Alphabetic", "Alpha"], ["Bidi_Control", "Bidi_C"], ["Bidi_Mirrored", "Bidi_M"],
  ["Case_Ignorable", "CI"], ["Cased"], ["Dash"], ["Default_Ignorable_Code_Point", "DI"], ["Deprecated", "Dep"],
  ["Diacritic", "Dia"], ["Emoji"], ["Emoji_Component", "EComp"], ["Emoji_Modifier", "EMod"],
  ["Emoji_Modifier_Base", "EBase"], ["Emoji_Presentation", "EPres"], ["Extended_Pictographic", "ExtPict"],
  ["Extender", "Ext"], ["Grapheme_Extend", "Gr_Ext"], ["Hex_Digit", "Hex"],
  ["IDS_Binary_Operator", "IDSB"], ["IDS_Trinary_Operator", "IDST"], ["ID_Continue", "IDC"], ["ID_Start", "IDS"],
  ["Ideographic", "Ideo"], ["Join_Control", "Join_C"], ["Logical_Order_Exception", "LOE"], ["Lowercase", "Lower"],
  ["Math"], ["Noncharacter_Code_Point", "NChar"], ["Pattern_Syntax", "Pat_Syn"], ["Pattern_White_Space", "Pat_WS"],
  ["Quotation_Mark", "QMark"], ["Radical"], ["Regional_Indicator", "RI"], ["Sentence_Terminal", "STerm"],
  ["Soft_Dotted", "SD"], ["Terminal_Punctuation", "Term"], ["Unified_Ideograph", "UIdeo"], ["Uppercase", "Upper"],
  ["Variation_Selector", "VS"], ["White_Space", "space"], ["XID_Continue", "XIDC"], ["XID_Start", "XIDS"],
];

let bytes = 0;
const table = (rs) => {
  const b = pack(rs);
  bytes += b.length;
  return b;
};
// The directories, in the file's order: [name, what it stands for], as text or bytes.
const gc = [];
const gcNames = [];
const script = { sc: [], scx: [] };
const scriptNames = [];
const binary = [];

// General categories, and every name of one or of a group of them.
for (const [short, ...rest] of GC) {
  for (const n of [short, ...rest]) if (!valid(`gc=${n}`)) throw Error(`gc=${n}`);
  gc.push([short, table(ranges(`gc=${short}`))]);
}
for (const [short, ...rest] of [...GC, ...GROUPS]) {
  for (const n of [short, ...rest]) {
    if (!valid(`gc=${n}`)) throw Error(`not a category: ${n}`);
    gcNames.push([n, short]);
  }
}

// Scripts.
const scripts = SCRIPTS.filter(([short]) => valid(`sc=${short}`));
const dropped = SCRIPTS.filter(([short]) => !valid(`sc=${short}`)).map((s) => s[1]);
if (dropped.length) console.error(`scripts this engine does not know, left out: ${dropped.join(" ")}`);
for (const kind of ["sc", "scx"]) for (const [short] of scripts) script[kind].push([short, table(ranges(`${kind}=${short}`))]);
for (const [short, ...rest] of scripts) {
  for (const n of [short, ...rest]) {
    if (!valid(`sc=${n}`)) throw Error(`not a script: ${n}`);
    scriptNames.push([n, short]);
  }
}

// Binary properties, under every name.
for (const ns of BINARY) {
  for (const n of ns) if (!valid(n)) throw Error(`not a property: ${n}`);
  const b = table(ranges(ns[0]));
  for (const n of ns) binary.push([n, b]);
}

// Case folding with "u": the classes of characters that match each other under "iu".
const cand = new Set();
for (const ch of all.match(/[\p{CWCM}\p{CWCF}]/gu)) {
  cand.add(ch.codePointAt(0));
  for (const o of [ch.toLowerCase(), ch.toUpperCase()]) if ([...o].length == 1) cand.add(o.codePointAt(0));
}
const candList = [...cand].sort((a, b) => a - b);
const candStr = fromCps(candList);
const esc = (c) => `\\u{${c.toString(16)}}`;
function orbits(classOf) {
  // `classOf(c)`: the code points that match c, c among them.
  const seen = new Set();
  const pairs = [];
  for (const c of candList) {
    if (seen.has(c)) continue;
    const cls = [...new Set(classOf(c))].sort((a, b) => a - b);
    for (const x of cls) seen.add(x);
    if (cls.length < 2) continue;
    // Each points at the next of its class, the last at the first.
    for (let i = 0; i < cls.length; i++) pairs.push([cls[i], cls[(i + 1) % cls.length]]);
  }
  pairs.sort((a, b) => a[0] - b[0]);
  return pairs;
}
const foldU = orbits((c) => [...candStr.matchAll(new RegExp(esc(c), "giu"))].map((m) => m[0].codePointAt(0)));
// Without "u": Canonicalize by toUpperCase, one UTF-16 unit to one, never from beyond ASCII into it.
const canon = (c) => {
  const s = String.fromCharCode(c);
  const u = s.toUpperCase();
  if (u.length != 1) return c;
  const cu = u.charCodeAt(0);
  if (c >= 128 && cu < 128) return c;
  return cu;
};
const byKey = new Map();
for (let c = 0; c <= 0xffff; c++) {
  if (c >= 0xd800 && c <= 0xdfff) continue;
  const k = canon(c);
  if (!byKey.has(k)) byKey.set(k, []);
  byKey.get(k).push(c);
}
const foldLegacy = orbits((c) => (c > 0xffff ? [c] : byKey.get(canon(c))));
// Check both against the engine itself on every member.
for (const [a, b] of foldU) if (!new RegExp(`^${esc(a)}$`, "iu").test(String.fromCodePoint(b))) throw Error(`fold u ${a} ${b}`);
for (const [a, b] of foldLegacy)
  if (!new RegExp(`^\\u${a.toString(16).padStart(4, "0")}$`, "i").test(String.fromCharCode(b))) throw Error(`fold ${a} ${b}`);
// (Characters outside the candidates that fold without "u": those with no case are their own class.)
for (let c = 0; c <= 0xffff; c++) {
  if (c >= 0xd800 && c <= 0xdfff) continue;
  if (byKey.get(canon(c)).length > 1 && !cand.has(c)) throw Error(`a legacy fold outside the candidates: ${c}`);
}
function packFold(pairs) {
  const out = [];
  let prev = 0;
  for (const [a, b] of pairs) {
    leb(a - prev, out);
    const d = b - a;
    leb(d < 0 ? -2 * d - 1 : 2 * d, out);
    prev = a;
  }
  bytes += out.length;
  return out;
}
// Case classes, with "u" (simple case folding) and without (ECMAScript's Canonicalize by
// toUpperCase): for each character, the next of its class, as the gap from the character before
// and the distance to the next (zigzag).
const folds = [[packFold(foldU), foldU.length], [packFold(foldLegacy), foldLegacy.length]];

// The file.
const directories = [gc, gcNames, script.sc, script.scx, scriptNames, binary];
const HEAD = 18 * 4;
const base = HEAD + directories.flat().length * 16;
const parts = [];
const placed = new Map();
let size = 0;
const place = (what) => {
  const b = Buffer.from(what);
  const key = b.toString("base64");
  if (!placed.has(key)) {
    placed.set(key, base + size);
    parts.push(b);
    size += b.length;
  }
  return [placed.get(key), b.length];
};
const head = [];
const entries = [];
for (const d of directories) {
  head.push(d.length, HEAD + entries.length * 4);
  for (const [name, to] of d) entries.push(...place(name), ...place(to));
}
for (const [b, n] of folds) head.push(...place(b), n);
const numbers = Buffer.alloc(base);
[...head, ...entries].forEach((v, i) => numbers.writeUInt32LE(v, i * 4));
writeFileSync(join(here, "../batteries/re/tables.bin"), Buffer.concat([numbers, ...parts]));
console.log(`batteries/re/tables.bin: ${base + size} bytes (${bytes} of tables, Unicode ${process.versions.unicode}), ${scripts.length} scripts, ${foldU.length} + ${foldLegacy.length} fold entries`);
