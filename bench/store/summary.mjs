// The medians of bench/store's runs, with their spread (the lowest and highest run), as Markdown tables.
//   node bench/store/summary.mjs bench/store/out/results.jsonl
import { readFileSync } from "node:fs";

const rows = readFileSync(process.argv[2], "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[s.length >> 1] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};
const of = (f) => rows.filter((r) => Object.entries(f).every(([k, v]) => r[k] === v));
const get = (r, path) => path.split(".").reduce((o, k) => (o == null ? undefined : o[k]), r) ?? 0;
const num = (x, d = 0) => (Math.abs(x) >= 1000 && d == 0 ? Math.round(x).toLocaleString("en") : x.toFixed(d));
// "median (low–high)" of a value over the runs that match.
const cell = (f, path, d = 0) => {
  const xs = of(f).map((r) => get(r, path));
  if (!xs.length) return "–";
  const lo = Math.min(...xs), hi = Math.max(...xs);
  return lo == hi ? num(median(xs), d) : `${num(median(xs), d)} (${num(lo, d)}–${num(hi, d)})`;
};
const kb = (f, path) => {
  const xs = of(f).map((r) => get(r, path));
  return xs.length ? (median(xs) / 1024).toFixed(1) : "–";
};
const sites = ["exact", "mote"];
const name = { exact: "Exact", mote: "Mote" };
const pages = [["/", "home"], ["/shop", "catalogue"], ["/p/challenger-eco-fleece-hoodie", "product"]];
const out = [];
const table = (head, body) => {
  out.push("| " + head.join(" | ") + " |", "|" + head.map(() => "---").join("|") + "|");
  for (const r of body) out.push("| " + r.join(" | ") + " |");
  out.push("");
};

out.push(`${rows.length} runs.`, "");
out.push("**Bytes on the wire, first load, unthrottled** (KB, median; each as sent / as read: compressed / raw):", "");
table(
  ["Page", "Store", "HTML", "JS", "CSS", "Data (API, back end)", "Manifest, icons", "Requests (no photos)", "Photos", "Photos KB"],
  pages.flatMap(([p, label]) =>
    sites.map((s) => {
      const f = { site: s, mode: "load", net: "none", icons: "on", page: p };
      const pair = (k) => `${kb(f, "wire." + k)} / ${kb(f, "body." + k)}`;
      return [label, name[s], pair("html"), pair("js"), pair("css"), pair("data"), kb(f, "wire.icons"),
        String(median(of(f).map((r) => r.requests - (r.count.img || 0)))),
        String(median(of(f).map((r) => r.count.img || 0))), kb(f, "wire.img")];
    }),
  ),
);

for (const [net, cpu, icons, words] of [["none", 1, "on", "unthrottled"], ["slow", 4, "on", "4x processor, Slow 4G"], ["slow", 4, "off", "4x processor, Slow 4G, without the manifest and icons"]]) {
  out.push(`**Cold load, ${words}** (ms, median (fastest–slowest)):`, "");
  table(
    ["Page", "Store", "First contentful paint", "Largest contentful paint", "Photos in view arrived", "Answers input", "Blocking time", "Load event"],
    pages.flatMap(([p, label]) => sites.map((s) => {
      const f = { site: s, mode: "load", net, cpu, icons, page: p };
      return [label, name[s], cell(f, "fcp"), cell(f, "lcp"), cell(f, "inView"), cell(f, "tti"), cell(f, "tbt"), cell(f, "load")];
    })),
  );
}

out.push("**Interactions** (ms from the input to the frame that shows its result on the screen; median (fastest–slowest)):", "");
const acts = [["filter", "Filter: For → Women"], ["search", "Search: the last key of \"fleece\""], ["toProduct", "Catalogue → product"], ["back", "Product → Back to the catalogue"], ["colour", "Pick a colour"], ["size", "Pick a size"], ["addToBag", "Add to bag"], ["bagQty", "Bag: one more"]];
table(
  ["Interaction", "Exact 1x", "Mote 1x", "Exact 4x", "Mote 4x"],
  acts.map(([k, label]) => [label, ...[1, 4].flatMap((cpu) => sites.map((s) => cell({ site: s, mode: "interact", cpu }, "ms." + k, 1)))]),
);

out.push("**Scrolling the whole catalogue** (46 styles, top to bottom in 6 s; frame gaps in ms, median of the runs' own figures):", "");
table(
  ["Store", "CPU", "Frames", "Median gap", "95th", "Worst", "Dropped frames"],
  [1, 4].flatMap((cpu) => sites.map((s) => {
    const f = { site: s, mode: "scroll", cpu };
    return [name[s], `${cpu}x`, cell(f, "frames"), cell(f, "p50", 1), cell(f, "p95", 1), cell(f, "worst", 1), cell(f, "dropped")];
  })),
);

out.push("**Memory** (after a collection; median (lowest–highest)):", "");
table(
  ["Store", "JS heap, catalogue (MB)", "DOM nodes, catalogue", "Elements", "JS heap after 20 products (MB)", "DOM nodes after 20", "Elements after 20"],
  sites.map((s) => {
    const f = { site: s, mode: "memory" };
    return [name[s], cell(f, "catalogue.heapMB", 2), cell(f, "catalogue.domNodes"), cell(f, "catalogue.elements"), cell(f, "after20.heapMB", 2), cell(f, "after20.domNodes"), cell(f, "after20.elements")];
  }),
);
console.log(out.join("\n"));
