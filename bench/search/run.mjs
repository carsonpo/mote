// Search that grows, measured (bench/README.md, "Search that grows"):
//
//   MOTE_BIN=compiler/target/release/mote node bench/search/run.mjs
//
// 1. app.mote, built and opened: 500,000 documents made in workers, a searcher in the page's
//    search worker, queries and new segments as a program makes them (steps.mjs).
// 2. main.html: the battery that build carries and the runtime's own driver (part SE) on the
//    page's main thread, slowed down four times (main.steps.mjs), the same documents.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../..");
const mote = process.env.MOTE_BIN || join(root, "compiler/target/debug/mote");
const out = join(here, "out");
mkdirSync(out, { recursive: true });
execFileSync(mote, ["build", join(here, "app.mote"), "--out", out, "--single"], { stdio: "ignore" });
// The battery as the build carries it (deflated, base64), and the page's parts that drive it.
const SEW = readFileSync(join(out, "index.html"), "utf8").match(/SEW:"([^"]+)"/)[1];
const part = (name) => execFileSync(mote, ["runtime", name]).toString();
writeFileSync(
  join(out, "main.html"),
  `<!doctype html><meta charset="utf-8"><title>search on the main thread</title><script>const SEW=${JSON.stringify(SEW)};\n${part("WX")};\n${part("SE")};\n${readFileSync(join(here, "docs.js"), "utf8")}</script><p>main thread</p>`,
);
const run = (page, steps) => {
  const text = execFileSync("node", [join(root, "tests/real.mjs"), join(out, page), join(here, steps)], { maxBuffer: 1 << 26 }).toString();
  const line = text.split("\n").find((l) => l.startsWith("RESULT "));
  if (!line) throw new Error(text);
  return JSON.parse(line.slice(7));
};
const worker = run("index.html", "steps.mjs");
const main = run("main.html", "main.steps.mjs");
writeFileSync(join(out, "results.json"), JSON.stringify({ worker, main }, null, 1));
const mb = (n) => (n / 1048576).toFixed(1) + " MB";
console.log(`documents ${main.build.documents} in 40 segments, ${mb(main.build.bytes)}; searcher's memory ${mb(main.memory.searcher)}`);
console.log(`main thread: spin ${main.spin1} ms at 1x, ${main.spin4} ms at 4x; worker: spin ${worker.spin1.spinMs} ms, ${worker.spin4.spinMs} ms "at 4x" (${worker.throttled[0] ?? ""})`);
console.log("| Query | Main thread 4x: median / p95 | Main thread 1x | Page to search worker (1x) |");
console.log("|---|---|---|---|");
for (const [i, r] of main.queries4.entries()) {
  const one = main.queries1[i];
  const w = worker.queries1[i];
  console.log(`| ${r.kind} (\`${r.q}\`, ${r.hits} hits) | ${r.median} / ${r.p95} ms | ${one.median} / ${one.p95} ms | ${w.median} / ${w.p95} ms |`);
}
console.log(`adding 500 (4x, main thread): search.index ${main.add4.made.join(", ")} ms; search.add ${main.add4.added.join(", ")} ms`);
console.log(`adding 500 (search worker, 1x): made in a worker with its documents ${worker.add4.made.join(", ")} ms; search.add ${worker.add4.added.join(", ")} ms`);
console.log(`building 500,000 in workers: ${worker.built.buildMs} ms; opening the searcher: ${worker.built.openMs} ms`);
