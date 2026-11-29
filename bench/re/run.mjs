// `re` on Mote's own engine (batteries/re, as wasm) against what it was before
// (the host's RegExp), through the runtime's own part RE, in Chrome and in Bun.
//
//   node bench/re/run.mjs
//
// The engine is built here with rustc as compiler/build.rs builds it; the
// runtime's parts come from the compiler (`mote runtime`). Each workload gives
// a checksum, and both engines must give the same one. Times are the median of
// 5 runs after one to warm up.
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { deflateRawSync } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../..");
const out = join(root, "tests/out/bench-re");
mkdirSync(out, { recursive: true });
const wasm = join(out, "re.wasm");
execFileSync("rustc", [
  "--target", "wasm32-unknown-unknown", "--crate-type", "cdylib", "--edition", "2021",
  "-C", "opt-level=s", "-C", "lto=fat", "-C", "panic=abort", "-C", "strip=symbols", "-C", "debuginfo=0",
  "-A", "dead_code", "--crate-name", "re", "-o", wasm, join(root, "batteries/re/lib.rs"),
]);
const REW = deflateRawSync(readFileSync(wasm), { level: 9 }).toString("base64");
const mote = process.env.MOTE_BIN || join(root, "compiler/target/debug/mote");
const env = { ...process.env, MOTE_RUNTIME: join(root, "runtime") };
const part = (name) => execFileSync(mote, ["runtime", name], { env }).toString();

// What runs in each place: the two engines, the workloads, and the timing. It returns its lines.
const bench = `
const REW = ${JSON.stringify(REW)};
${part("INF")}
${part("RE")}
const NEW = RE;
const OLD = (() => {
  const made = new Map();
  const pattern = (source, flags) => {
    const key = flags + "/" + source;
    let r = made.get(key);
    if (!r) made.set(key, (r = new RegExp(source, flags)));
    r.lastIndex = 0;
    return r;
  };
  const match = (m) => m && { text: m[0], at: m.index, end: m.index + m[0].length, groups: m.slice(1).map((g) => g ?? "") };
  return {
    test: (t, s, f) => pattern(s, f || "").test(t),
    at: (t, s, i, f) => { const r = pattern(s, (f || "") + "y"); r.lastIndex = i; return match(r.exec(t)); },
    all: (t, s, f) => [...t.matchAll(pattern(s, (f || "") + "g"))].map(match),
    replace: (t, s, w, f) => t.replace(pattern(s, (f || "") + "g"), w),
  };
})();
const snippet = "let total = price * 1.0825 + 'tax' // a comment\\nfn area(w, h) = w * h\\n";
const code = snippet.repeat(2500);
const words = "The quick brown fox jumps over the lazy dog; quietly, the queen quotes Quine. ";
const prose = words.repeat(13000);
const rules = [/\\s+/, /\\d+(?:\\.\\d+)?/, /[A-Za-z_]\\w*/, /'[^']*'/, /\\/\\/[^\\n]*/, /./].map((r) => r.source);
const work = {
  "tokeniser: re.at, 6 rules, 170 KB of code": (R) => {
    let i = 0, n = 0;
    while (i < code.length) {
      for (const p of rules) {
        const m = R.at(code, p, i);
        if (m) { i = m.end; n++; break; }
      }
    }
    return n;
  },
  "re.all of \\\\bqu\\\\w+, any case, in 1 MB of prose": (R) => R.all(prose, "\\\\bqu\\\\w+", "i").length,
  "re.test of a word that is not there, 1 MB": (R) => R.test(prose, "zebra"),
  "re.replace of \\\\s+ by one space, 1 MB": (R) => R.replace(prose, "\\\\s+", " ").length,
  "re.all of [aeiou]{2}, 1 MB": (R) => R.all(prose, "[aeiou]{2}").length,
};
const median = (xs) => xs.sort((a, b) => a - b)[Math.floor(xs.length / 2)];
function time(f) {
  f();
  const ts = [];
  for (let k = 0; k < 5; k++) { const t = performance.now(); f(); ts.push(performance.now() - t); }
  return median(ts);
}
const lines = [];
for (const [name, f] of Object.entries(work)) {
  const a = f(OLD), b = f(NEW);
  if (a !== b) lines.push("DIFFER " + name + ": " + a + " " + b);
  const old = time(() => f(OLD)), now = time(() => f(NEW));
  lines.push(name + " | " + old.toFixed(1) + " ms | " + now.toFixed(1) + " ms | " + (old / now).toFixed(2) + "x");
}
// (a+)+$ on n a's and a b: the host backtracks (about 2^n steps); the engine steps once a character.
for (const n of [20, 24, 28]) {
  const t = "a".repeat(n) + "b";
  // (The host's, once: it is slow enough to measure in one go.)
  const t0 = performance.now();
  OLD.test(t, "^(a+)+$");
  const old = performance.now() - t0, now = time(() => NEW.test(t, "^(a+)+$"));
  lines.push("(a+)+$ on " + n + " a's and a b | " + old.toFixed(1) + " ms | " + (now * 1000).toFixed(1) + " µs |");
}
const big = "a".repeat(1000000) + "b";
lines.push("(a+)+$ on a million a's and a b | (not tried) | " + time(() => NEW.test(big, "^(a+)+$")).toFixed(1) + " ms |");
lines.push("the module: " + Math.round(REW.length / 1024) + " KB of base64");
return lines;
`;

// Chrome: a page that runs it and writes its lines.
writeFileSync(join(out, "index.html"), `<!doctype html><meta charset="utf-8"><pre id="o"></pre><script>
const t0 = performance.now();
const lines = (function(){${bench}})();
document.getElementById("o").textContent = lines.join("\\n");
document.title = "done";
</script>`);
writeFileSync(join(out, "steps.mjs"), `export default async (page) => {
  for (let i = 0; i < 600 && (await page.eval("document.title")) != "done"; i++) await page.sleep(100);
  return (await page.eval("document.getElementById('o').textContent")).split("\\n");
};`);
const chrome = spawnSync("node", [join(root, "tests/real.mjs"), join(out, "index.html"), join(out, "steps.mjs")], { encoding: "utf8" });
writeFileSync(join(out, "bun.mjs"), `const lines = (function(){${bench}})();\nconsole.log(lines.join("\\n"));`);
const bun = spawnSync("bun", [join(out, "bun.mjs")], { encoding: "utf8" });
console.log("Chrome (V8):\n" + chrome.stdout + chrome.stderr);
console.log("Bun (JavaScriptCore):\n" + bun.stdout + bun.stderr);
