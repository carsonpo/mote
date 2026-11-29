// The medians of bench/feed/run.sh's runs, as a table: a column for each page.
import { readFileSync } from "node:fs";
const rows = readFileSync(process.argv[2], "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l));
const median = (xs) => xs.sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const fields = [
  ["requests", "requests"], ["kb", "transferred, KB"], ["doc_kb", "  document, KB"], ["js_kb", "  scripts, KB"], ["css_kb", "  stylesheets, KB"], ["font_kb", "  fonts, KB"], ["img_kb", "  images, KB"],
  ["fcp", "first contentful paint, ms"], ["lcp", "largest contentful paint, ms"], ["tbt", "total blocking time, ms"], ["cls", "layout shift"],
  ["script_ms", "script time, ms"], ["layout_ms", "style and layout time, ms"], ["heap_mb", "JS heap, MB"], ["nodes", "elements"], ["height", "page height, px"],
  ["fps", "scroll: frames a second"], ["slow_frames", "scroll: frames over 25 ms"], ["frame_p95", "scroll: 95th percentile frame, ms"], ["frame_worst", "scroll: worst frame, ms"],
];
const pages = [...new Set(rows.map((r) => r.who))];
const name = (who) => (who.startsWith("http://localhost:4890") ? "Shelf (Mote)" : who);
for (const cpu of [1, 4]) {
  const runs = pages.map((who) => rows.filter((r) => r.who == who && r.r.cpu == cpu).map((r) => r.r));
  if (!runs.some((xs) => xs.length)) continue;
  console.log(`\n${cpu == 1 ? "Full speed" : "Processor slowed 4×"} (median of ${Math.max(...runs.map((xs) => xs.length))} loads)`);
  console.log(`| | ${pages.map(name).join(" | ")} |\n|---|${pages.map(() => "---|").join("")}`);
  for (const [k, label] of fields) {
    const v = (xs) => (xs.length ? median(xs.map((x) => x[k])) : "–");
    console.log(`| ${label} | ${runs.map(v).join(" | ")} |`);
  }
}
