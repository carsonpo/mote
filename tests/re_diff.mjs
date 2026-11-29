// `re` against JavaScript's RegExp on thousands of random patterns and texts:
// Mote's runtime part RE (and INF) as the compiler ships it, over the engine's
// wasm built here from batteries/re with rustc, beside what the runtime did
// before (the host's RegExp), call by call: test, find, all, at, from,
// replace, split. Only patterns both engines run, and texts without
// characters beyond U+FFFF unless the flags have "u" (without it JavaScript
// takes half of such a character; the engine never does).
//
//   node tests/re_diff.mjs [count] [seed]
//
// It also runs every pattern written out in the tree's programs, docs and
// tests (with texts made from the pattern's own characters) the same way,
// and says what differs. Exit status 1 if anything does.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync, statSync } from "node:fs";
import { deflateRawSync } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const count = Number(process.argv[2] ?? 5000);
let seed = Number(process.argv[3] ?? 12345);

// The engine, built as compiler/build.rs builds it.
mkdirSync(join(here, "out"), { recursive: true });
const wasm = join(here, "out", "re.wasm");
execFileSync("rustc", [
  "--target", "wasm32-unknown-unknown", "--crate-type", "cdylib", "--edition", "2021",
  "-C", "opt-level=s", "-C", "lto=fat", "-C", "panic=abort", "-C", "strip=symbols", "-C", "debuginfo=0",
  "-A", "dead_code", "--crate-name", "re", "-o", wasm, join(root, "batteries/re/lib.rs"),
]);
const REW = deflateRawSync(readFileSync(wasm), { level: 9 }).toString("base64");

// The runtime's parts, as the compiler writes them.
const mote = process.env.MOTE_BIN || join(root, "compiler/target/debug/mote");
const env = { ...process.env, MOTE_RUNTIME: join(root, "runtime") };
const part = (name) => execFileSync(mote, ["runtime", name], { env }).toString();
const RE = new Function("REW", `${part("INF")}\n${part("RE")}\nreturn RE;`)(REW);

// What the runtime did before: the host's RegExp.
const old = (() => {
  const made = new Map();
  const pattern = (source, flags) => {
    // (Before, a "y" given and the one `re.at` adds made "yy", which throws: once is meant.)
    flags = [...new Set(flags)].join("");
    if (!/[uv]/.test(flags) && /\\[pP]\{|\\u\{/.test(source)) flags += "u";
    const key = flags + "/" + source;
    let r = made.get(key);
    if (!r) made.set(key, (r = new RegExp(source, flags)));
    r.lastIndex = 0;
    return r;
  };
  const match = (m) =>
    m && {
      text: m[0], at: m.index, end: m.index + m[0].length,
      groups: m.slice(1).map((g) => g ?? ""),
      group: Math.max(0, m.findIndex((g, i) => i > 0 && g != undefined)),
      named: Object.fromEntries(Object.entries(m.groups ?? {}).map(([k, v]) => [k, v ?? ""])),
    };
  return {
    test: (t, s, f) => pattern(s, f || "").test(t),
    find: (t, s, f) => match(pattern(s, f || "").exec(t)),
    at: (t, s, i, f) => { const r = pattern(s, (f || "") + "y"); r.lastIndex = i; return match(r.exec(t)); },
    from: (t, s, i, f) => { const r = pattern(s, (f || "") + "g"); r.lastIndex = i; return match(r.exec(t)); },
    all: (t, s, f) => [...t.matchAll(pattern(s, (f || "") + "g"))].map(match),
    replace: (t, s, w, f) => t.replace(pattern(s, (f || "") + "g"), w),
    split: (t, s, f) => t.split(pattern(s, f || "")).map((x) => x ?? ""),
  };
})();

const rand = () => {
  seed ^= seed << 13;
  seed ^= seed >>> 17;
  seed ^= seed << 5;
  return (seed >>> 0) / 4294967296;
};
const pick = (xs) => xs[Math.floor(rand() * xs.length)];

// A random pattern of the subset both run, from a small grammar.
function pat(depth, u) {
  const atoms = [
    "a", "b", "c", "A", "B", "é", "É", "ſ", "K", "ß", "1", "2", " ", "-", "_", ".", "\\.", "\\d", "\\D", "\\w",
    "\\W", "\\s", "\\S", "[abc]", "[^ab]", "[a-c]", "[A-Z]", "[\\d\\s]", "[^\\w]", "[.-]", "[é-ê]", "\\x61", "\\u0062",
    ...(u ? ["\\p{L}", "\\p{Lu}", "\\P{L}", "\\p{N}", "[\\p{L}\\d]", "😀", "\\u{1F600}", "[😀-😂]"] : []),
  ];
  const r = rand();
  if (depth > 3 || r < 0.3) return rand() < 0.05 ? pick(["()", "(?:)", "(|a)", "(a|)"]) : pick(atoms);
  if (r < 0.5) return pat(depth + 1, u) + pat(depth + 1, u);
  if (r < 0.6) return pat(depth + 1, u) + "|" + pat(depth + 1, u);
  if (r < 0.7) return "(" + pat(depth + 1, u) + ")";
  if (r < 0.75) return "(?:" + pat(depth + 1, u) + ")";
  if (r < 0.78) return `(?<g${Math.floor(rand() * 1e6)}>` + pat(depth + 1, u) + ")";
  if (r < 0.83) return pick(["^", "$", "\\b", "\\B"]) + pat(depth + 1, u);
  const q = pick(["*", "+", "?", "*?", "+?", "??", "{2}", "{0,2}", "{1,}", "{1,3}?", "{0}"]);
  const inner = pat(depth + 1, u);
  return (inner.length > 1 && !/^\(.*\)$/.test(inner) ? "(?:" + inner + ")" : inner) + q;
}

function text(u) {
  const chars = ["a", "b", "c", "A", "B", "é", "É", "ſ", "K", "k", "ß", "ẞ", "1", "2", " ", "\n", "-", "_", ".", ...(u ? ["😀", "😁"] : [])];
  let s = "";
  const n = Math.floor(rand() * 10);
  for (let i = 0; i < n; i++) s += pick(chars);
  return s;
}

const show = (x) => JSON.stringify(x);
let known = 0;
// Whether an answer has a match that begins or ends inside a character (or is half of one).
const halves = (t, answer) => {
  if (/\\ud[89a-f][0-9a-f]{2}/.test(answer)) return true;
  const inside = (i) => i > 0 && i < t.length && /[\ud800-\udbff]/.test(t[i - 1]) && /[\udc00-\udfff]/.test(t[i]);
  return [...answer.matchAll(/"(?:at|end)":(\d+)/g)].some((m) => inside(Number(m[1])));
};
let ran = 0;
let skipped = 0;
const differ = [];

function compare(p, f, t, label) {
  let pattern;
  try {
    pattern = new RegExp(p, (!/[uv]/.test(f) && /\\[pP]\{|\\u\{/.test(p) ? f + "u" : f) + "g");
  } catch {
    skipped++;
    return;
  }
  void pattern;
  if (RE.check(p, f)) return;
  let i = Math.floor(rand() * (t.length + 1));
  // (Not inside a pair of surrogates: there the two engines see different characters.)
  if (i > 0 && /[\ud800-\udbff]/.test(t[i - 1])) i--;
  const calls = [
    ["test", [t, p, f]], ["find", [t, p, f]], ["all", [t, p, f]], ["at", [t, p, i, f]], ["from", [t, p, i, f]],
    ["replace", [t, p, "<$&|$1>", f]], ["split", [t, p, f]],
  ];
  for (const [name, args] of calls) {
    let a, b;
    try {
      a = show(RE[name](...args));
    } catch (e) {
      a = "throws " + e.message;
    }
    try {
      b = show(old[name](...args));
    } catch (e) {
      b = "throws " + e.message;
    }
    // (V8 with "u" finds an empty match between the two halves of a character, as in
    // /\B/gu on "1😁": a character is whole here. Counted, not reported.)
    if (a != b && (halves(t, b) || (name == "test" && halves(t, show(old.find(t, p, f)))))) {
      known++;
      continue;
    }
    if (a != b) differ.push(`${label} re.${name}(${args.map(show).join(", ")})\n    new ${a}\n    old ${b}`);
    ran++;
  }
}

for (let n = 0; n < count; n++) {
  const f = pick(["", "", "", "i", "m", "s", "u", "iu", "y", "im"]);
  const u = f.includes("u");
  const p = pat(0, u);
  for (let k = 0; k < 3; k++) compare(p, f, text(u), "random");
}
const randomDiffer = differ.length;

// Every pattern written out in the tree: `re.<call>(…, r"…" or "…"` with its flags if they are written.
const found = [];
function walk(dir) {
  for (const name of readdirSync(dir)) {
    if (name.startsWith(".") || ["out", "target", "node_modules"].includes(name)) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/\.(mote|md)$/.test(name)) {
      const src = readFileSync(path, "utf8");
      const call = /\bre\.(test|find|all|at|from|replace|split)\(([^\n]*)/g;
      for (const m of src.matchAll(call)) {
        const lits = [...m[2].matchAll(/r"([^"\n]*)"|"((?:[^"\\\n]|\\.)*)"/g)].map((x) =>
          x[1] != null ? x[1] : JSON.parse('"' + x[2] + '"'),
        );
        // (A literal inside a template is a piece of a pattern, not one.)
        if (lits.length && !lits[0].includes("${")) found.push({ where: path.slice(root.length + 1), p: lits[0], f: /^[imsuy]+$/.test(lits.at(-1)) && lits.length > 1 ? lits.at(-1) : "" });
      }
    }
  }
}
walk(join(root, "examples"));
walk(join(root, "kit"));
walk(join(root, "docs"));
walk(join(root, "tests"));
walk(join(root, "extensions"));
let refused = [];
for (const { where, p, f } of found) {
  const why = RE.check(p, f);
  if (why) refused.push(`${where}: /${p}/${f}: ${why}`);
  // Texts from the pattern's own characters, so they are likely to match some.
  const letters = [...new Set(p.replace(/\\[a-zA-Z]/g, "").split(""))].concat(["a", "1", " ", "é", "\n"]);
  for (let k = 0; k < 8; k++) {
    let t = "";
    for (let j = 0; j < 12; j++) t += pick(letters);
    compare(p, f, t, where);
  }
}

console.log(`${count} random patterns and ${found.length} from the tree: ${ran} calls compared, ${skipped} patterns JavaScript refuses left out`);
console.log(`${known} answers differ only where V8 finds an empty match between the halves of a character (with "u"), which this engine never does`);
console.log(`refused by the engine (what JavaScript runs and it does not):\n  ${refused.join("\n  ") || "none"}`);
if (differ.length) {
  console.log(`${differ.length} differ (${randomDiffer} of them random):`);
  for (const d of differ.slice(0, 40)) console.log("  " + d);
  process.exit(1);
}
console.log("no difference");
