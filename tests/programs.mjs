// The compiler against written answers: some 2,500 small programs, right and wrong ones, each
// checked (`mote check --json`: every message, its place and its fix) and each right one built
// (`mote build --single`: sixteen hex digits of the page, and of its back end where it has one).
//
//   bun tests/programs.mjs                    all of them, with build/mote (or MOTE_BIN)
//   bun tests/programs.mjs str-single-05…     some of them, by the start of a name
//   bun tests/programs.mjs --accept [name …]  writes down what the compiler says now
//   bun tests/programs.mjs --show name        the program, and what is written down for it
//   bun tests/programs.mjs --jobs 8
//
// The programs (tests/programs.json.gz) are those of the compiler's tests as it was in Rust, and
// so are the answers first written down. What is built holds the runtime, the kit and the
// batteries: when one of those has changed since, every page has too, so the pages are not
// compared, which is said; `--accept` writes them down again once the messages are right.
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from "node:fs";
import { cpus, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { gunzipSync, gzipSync } from "node:zlib";

const here = import.meta.dirname, root = dirname(here), file = join(here, "programs.json.gz");
const args = process.argv.slice(2);
const flag = (n) => args.includes(n) && !!args.splice(args.indexOf(n), 1);
const value = (n, d) => (args.includes(n) ? args.splice(args.indexOf(n), 2)[1] : d);
const accept = flag("--accept"), show = flag("--show");
const jobs = Number(value("--jobs", Math.min(8, cpus().length)));
const mote = process.env.MOTE_BIN || join(root, "build/mote");
if (!existsSync(mote)) { console.error(`no compiler at ${mote}: ./build.sh compiler makes it, or set MOTE_BIN`); process.exit(2); }

const sha = (b) => createHash("sha256").update(b).digest("hex").slice(0, 16);
// What is carried into every page besides the program's own code.
const carried = () => {
  const h = createHash("sha256");
  const walk = (d) => { for (const n of readdirSync(d).sort()) { const p = join(d, n); if (statSync(p).isDirectory()) walk(p); else if (/\.(mote|js|txt|json|wasm)$/.test(n)) { h.update(p.slice(root.length)); h.update(readFileSync(p)); } } };
  for (const d of ["runtime", "kit", "icons", "build/wasm"]) if (existsSync(join(root, d))) walk(join(root, d));
  return h.digest("hex").slice(0, 16);
};

const all = JSON.parse(gunzipSync(readFileSync(file)));
const names = Object.keys(all.programs).filter((n) => !args.length || args.some((a) => n.startsWith(a)));
if (!names.length) { console.error(`no program is called ${args.join(" ")}`); process.exit(2); }
if (show) { for (const n of names.slice(0, 5)) { const p = all.programs[n]; console.log(`== ${n}`); for (const [f, t] of Object.entries(p.files)) console.log(`-- ${f}\n${typeof t == "string" ? t : "(bytes)"}`); console.log(`-- said (exit ${p.code})\n${p.said}\n-- page ${p.page ?? "none"}`); } process.exit(0); }

const run = (a, cwd) => new Promise((ok) => {
  const p = spawn(mote, a, { cwd, stdio: ["ignore", "pipe", "pipe"] }); let o = "", e = "";
  const late = setTimeout(() => p.kill("SIGKILL"), 30000);
  p.stdout.on("data", (x) => (o += x)); p.stderr.on("data", (x) => (e += x));
  p.on("close", (c, s) => { clearTimeout(late); ok({ code: c ?? s, out: o + e }); });
});
const now = carried(), same = all.carried == now, started = Date.now();
const dir = realpathSync(mkdtempSync(join(tmpdir(), "mote-programs-")));
const bad = []; let built = 0;
async function one(n) {
  const p = all.programs[n], at = join(dir, n);
  for (const [f, t] of Object.entries(p.files)) { mkdirSync(dirname(join(at, f)), { recursive: true }); writeFileSync(join(at, f), typeof t == "string" ? t : Buffer.from(t.bytes, "base64")); }
  const r = await run(["check", p.entry, "--json"], at);
  r.out = r.out.replaceAll(at, "…");
  let page = null;
  if (r.code === 0 && (accept || same)) {
    await run(["build", p.entry, "--single", "--out", ".out"], at);
    const parts = ["index.html", "server/main.js"].map((f) => join(at, ".out", f)).filter(existsSync).map((f) => sha(readFileSync(f)));
    page = parts.join(" ") || "none"; built++;
  }
  rmSync(at, { recursive: true, force: true });
  const why = r.code !== p.code || r.out !== p.said ? "said" : page != null && page !== p.page ? "page" : "";
  if (accept) { p.code = r.code; p.said = r.out; if (page != null) p.page = page; else delete p.page; if (why) bad.push([n, why, r]); } else if (why) bad.push([n, why, r]);
}
try {
  const queue = [...names];
  await Promise.all(Array.from({ length: jobs }, async () => { for (let n; (n = queue.shift()); ) await one(n); }));
} finally { rmSync(dir, { recursive: true, force: true }); }
const took = `${((Date.now() - started) / 1000).toFixed(1)} s`;
if (accept) {
  if (names.length == Object.keys(all.programs).length) all.carried = now;
  writeFileSync(file, gzipSync(JSON.stringify(all), { level: 9 }));
  console.log(`written down: ${names.length} programs, ${bad.length} changed, ${took}`);
  process.exit(0);
}
for (const [n, why, r] of bad.slice(0, 12)) {
  console.log(`FAILED ${n}: ${why == "page" ? "what is built is not as written down" : "what is said is not as written down"}`);
  if (why == "said") console.log(`  < ${all.programs[n].code} ${all.programs[n].said.trim().slice(0, 500)}\n  > ${r.code} ${r.out.trim().slice(0, 500)}`);
}
if (!same) console.log("the runtime, the kit or a battery has changed since: what is built was not compared (--accept writes it down)");
console.log(`${names.length} programs, ${built} built, ${bad.length} failed, ${took}`);
process.exit(bad.length ? 1 : 0);
