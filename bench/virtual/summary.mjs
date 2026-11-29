// The medians of bench/virtual's runs, a table for each page.
import { readFileSync } from "node:fs";
const runs = readFileSync(process.argv[2], "utf8").trim().split("\n").map((l) => JSON.parse(l));
const med = (xs) => [...xs].sort((a, b) => a - b)[xs.length >> 1];
for (const page of [...new Set(runs.map((r) => r.page))]) {
  const rs = runs.filter((r) => r.page === page).map((r) => r.r);
  console.log(`${page}: first paint ${med(rs.map((r) => r.fcp))} ms, loaded ${med(rs.map((r) => r.loaded))} ms, ${med(rs.map((r) => r.elements))} elements, heap ${med(rs.map((r) => r.heapMB))} MB`);
  for (const k of ["full", "slow4x"]) {
    const f = rs.map((r) => r[k]).filter(Boolean);
    if (!f.length) continue;
    console.log(`  ${k}: ${med(f.map((x) => x.frames))} frames, ${med(f.map((x) => x.dropped))} dropped, frame p50 ${med(f.map((x) => x.p50ms))} ms p95 ${med(f.map((x) => x.p95ms))} ms max ${med(f.map((x) => x.maxms))} ms, main thread ${med(f.map((x) => x.mainPerFrameMs))} ms a frame, reached ${med(f.map((x) => x.scrolledTo))} px`);
  }
}
