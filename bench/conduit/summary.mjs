// The medians of bench/conduit's runs, with their spread (the lowest and highest run): Markdown tables on
// standard output, and every median, minimum and maximum as JSON.
//   node bench/conduit/summary.mjs out/results.jsonl out/versions.json out/results.json [out/run/failed.txt] > out/results.md
import { existsSync, readFileSync, writeFileSync } from "node:fs";

const rows = readFileSync(process.argv[2], "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
const versions = process.argv[3] ? JSON.parse(readFileSync(process.argv[3], "utf8")) : {};
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[s.length >> 1] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};
const of = (f) => rows.filter((r) => Object.entries(f).every(([k, v]) => r[k] === v));
const get = (r, path) => path.split(".").reduce((o, k) => (o == null ? undefined : o[k]), r);
const num = (x, d = 0) => (Math.abs(x) >= 1000 && d == 0 ? Math.round(x).toLocaleString("en") : x.toFixed(d));
// The values of one measure over the runs that match (a missing kind of byte is 0; a press never answered is left out).
const values = (f, path, zero = false) => of(f).map((r) => get(r, path) ?? (zero ? 0 : null)).filter((x) => x != null);
const stat = (xs) => (xs.length ? { median: median(xs), min: Math.min(...xs), max: Math.max(...xs), n: xs.length } : null);
const cell = (f, path, d = 0, zero = false) => {
  const s = stat(values(f, path, zero));
  if (!s) return "–";
  return s.min == s.max ? num(s.median, d) : `${num(s.median, d)} (${num(s.min, d)}–${num(s.max, d)})`;
};
const kb = (f, path) => {
  const s = stat(values(f, path, true));
  return s ? (s.median / 1024).toFixed(1) : "–";
};
const sites = ["mote", "exact", "react", "next", "svelte"].filter((s) => rows.some((r) => r.site == s));
const name = { mote: "Mote", exact: "Exact", react: "React SPA", next: "Next.js", svelte: "SvelteKit" };
const views = [["desk", "1280 × 900"], ["phone", "phone, 412 × 915"]];
const speeds = [[1, "none", "unthrottled"], [4, "slow", "4x processor, Slow 4G"]];
const pages = [["home", "home"], ["article", "article"]];
const out = [];
const table = (head, body) => {
  out.push("| " + head.join(" | ") + " |", "|" + head.map(() => "---").join("|") + "|");
  for (const r of body) out.push("| " + r.join(" | ") + " |");
  out.push("");
};

const failed = process.argv[5] && existsSync(process.argv[5]) ? readFileSync(process.argv[5], "utf8").split("\n").filter(Boolean) : [];
out.push(`${rows.length} runs${failed.length ? `, and ${failed.length} that gave no result (${failed.map((l) => l.split(" : ")[0]).join("; ")})` : ""}.`, "");

out.push("**Bytes on the wire, first load, 1280 × 900, unthrottled** (KB, median; each as sent / as read: compressed / raw):", "");
table(
  ["Page", "App", "HTML", "JS", "CSS", "Data (API, back end)", "Link prefetches", "Manifest, icons", "All but pictures", "Requests (no pictures)", "Pictures (requests, KB)"],
  pages.flatMap(([p, label]) => sites.map((s) => {
    const f = { site: s, mode: "load", view: "desk", net: "none", page: p };
    const pair = (k) => `${kb(f, "wire." + k)} / ${kb(f, "body." + k)}`;
    const rs = of(f);
    const less = (r, w) => Object.entries(r[w]).filter(([k]) => k != "img").reduce((a, [, v]) => a + v, 0);
    return [label, name[s], pair("html"), pair("js"), pair("css"), pair("data"), pair("prefetch"), kb(f, "wire.icons"),
      rs.length ? `${(median(rs.map((r) => less(r, "wire"))) / 1024).toFixed(1)} / ${(median(rs.map((r) => less(r, "body"))) / 1024).toFixed(1)}` : "–",
      rs.length ? String(median(rs.map((r) => r.requests - (r.count.img || 0)))) : "–",
      rs.length ? `${median(rs.map((r) => r.count.img || 0))}, ${kb(f, "wire.img")}` : "–"];
  })),
);

for (const [view, vname] of views) for (const [cpu, net, words] of speeds) {
  out.push(`**Cold load, ${vname}, ${words}** (ms, median (fastest–slowest)):`, "");
  table(
    ["Page", "App", "First byte", "First contentful paint", "Largest contentful paint", "List (or article body) on screen", "Code all arrived", "Answers input", "Blocking time", "Layout shift"],
    pages.flatMap(([p, label]) => sites.map((s) => {
      const f = { site: s, mode: "load", view, net, cpu, page: p };
      return [label, name[s], cell(f, "ttfb"), cell(f, "fcp"), cell(f, "lcp"), cell(f, "shown"), cell(f, "code"), cell(f, "tti"), cell(f, "tbt"), cell(f, "cls", 3)];
    })),
  );
}

out.push("**A press made early** (100 ms after what is pressed was first on the screen, and after the first contentful paint; ms from the press to its result on the screen, median (fastest–slowest); then when the press was made, ms after the page was asked for; then in how many runs the link was followed as a link and the page loaded whole):", "");
const earlies = [["desk", "tag", "1280 × 900: a tag in the sidebar → its list"], ["desk", "article", "1280 × 900: the first article → its body"], ["phone", "article", "phone: the first article → its body"]];
table(
  ["Press", "App", "Unthrottled: press → result", "pressed at", "whole-page loads", "4x, Slow 4G: press → result", "pressed at", "whole-page loads", "press + wait: result at"],
  earlies.flatMap(([view, press, label]) => sites.map((s) => {
    const cols = speeds.flatMap(([cpu, net]) => {
      const f = { site: s, mode: "early", view, press, cpu, net };
      const rs = of(f);
      return [cell(f, "ms", 0), cell(f, "pressed"), rs.length ? `${rs.filter((r) => r.reloaded).length} of ${rs.length}` : "–"];
    });
    const slow = of({ site: s, mode: "early", view, press, cpu: 4, net: "slow" }).filter((r) => r.ms != null).map((r) => r.pressed + r.ms);
    return [label, name[s], ...cols, slow.length ? num(median(slow)) : "–"];
  })),
);

out.push("**Interactions on a page at rest** (ms from the input to the frame that shows its result on the screen; median (fastest–slowest); network unthrottled; the first row is the first press made in a fresh browser, the rest come after it):", "");
const acts = [["first", "The first press in the browser: page 2 → its list"], ["tag", "A tag → its list"], ["open", "The first article → its body"], ["back", "Back → the list"], ["page2", "Page 2 → its list"]];
const settings = [["desk", 1, "1280 × 900, 1x"], ["desk", 4, "1280 × 900, 4x"], ["phone", 4, "phone, 4x"]];
for (const [view, cpu, label] of settings) {
  out.push(`${label}:`, "");
  table(["Interaction", ...sites.map((s) => name[s])], acts.map(([k, l]) => [l, ...sites.map((s) => cell({ site: s, mode: "interact", view, cpu }, "ms." + k, 1))]));
}

out.push("**Memory, 1280 × 900** (after a collection; median (lowest–highest)):", "");
table(
  ["App", "JS heap, home (MB)", "DOM nodes, home", "Elements", "JS heap after 20 articles (MB)", "DOM nodes after 20", "Elements after 20"],
  sites.map((s) => {
    const f = { site: s, mode: "memory" };
    return [name[s], cell(f, "home.heapMB", 2), cell(f, "home.domNodes"), cell(f, "home.elements"), cell(f, "after20.heapMB", 2), cell(f, "after20.domNodes"), cell(f, "after20.elements")];
  }),
);
console.log(out.join("\n"));

// Every measure of every app, as numbers.
if (process.argv[4]) {
  const json = { versions, runs: rows.length, definitions: {
    load: "cold first load in a fresh browser; ms from navigation start. shown: first article title of the list (home) or the article's title and first paragraph (article) in the page, the frame after, and no sooner than FCP. code: the document and the last script or wasm file have arrived (response end). tti ('answers input'): max(FCP, DOMContentLoaded end, end of last long task of 50 ms or more). tbt: sum over long tasks ending after FCP of (duration - 50). wire/body: bytes as sent (with headers) / as read, by kind.",
    early: "a trusted press 100 ms after max(FCP, first frame with the target in view); ms: from the press's own timestamp to the frame after its result is in the page (no sooner than a new document's FCP); pressed: when, from navigation start; reloaded: the press was followed as a plain link and loaded a whole page.",
    interact: "on a loaded, settled page, network unthrottled: ms from the input's timestamp to the frame after the result is in the page.",
    memory: "after a forced collection: JS heap used, DOM nodes Chrome counts, elements in the document; after home, and after 20 open-article/Back cycles.",
    throttle: "cpu 4 = Emulation.setCPUThrottlingRate 4; net slow = Slow 4G: 150 ms latency, 1.6 Mbit/s down, 750 kbit/s up.",
  }, apps: {} };
  const put = (o, path, v) => { const ks = path.split("/"); let at = o; for (const k of ks.slice(0, -1)) at = at[k] ??= {}; at[ks.at(-1)] = v; };
  const round = (s) => s && Object.fromEntries(Object.entries(s).map(([k, v]) => [k, +v.toFixed(2)]));
  for (const s of sites) {
    const app = (json.apps[s] = { name: name[s] });
    for (const [view] of views) for (const [cpu, net] of speeds) for (const [p] of pages) {
      const f = { site: s, mode: "load", view, cpu, net, page: p };
      if (!of(f).length) continue;
      const key = `load/${p}/${view}/${net == "slow" ? "throttled" : "unthrottled"}`;
      for (const m of ["ttfb", "fcp", "lcp", "shown", "code", "tti", "tbt", "cls", "dcl", "load", "longTasks", "requests", "wireAll", "bodyAll", "scriptMs", "layoutMs"]) put(app, `${key}/${m}`, round(stat(values(f, m))));
      const kinds = [...new Set(of(f).flatMap((r) => Object.keys(r.wire)))];
      for (const k of kinds) { put(app, `${key}/wire/${k}`, round(stat(values(f, "wire." + k, true)))); put(app, `${key}/body/${k}`, round(stat(values(f, "body." + k, true)))); put(app, `${key}/count/${k}`, round(stat(values(f, "count." + k, true)))); }
    }
    for (const [view, press] of earlies) for (const [cpu, net] of speeds) {
      const f = { site: s, mode: "early", view, press, cpu, net };
      const rs = of(f);
      if (!rs.length) continue;
      const key = `early/${press}/${view}/${net == "slow" ? "throttled" : "unthrottled"}`;
      for (const m of ["ms", "pressed", "fcp", "target", "late"]) put(app, `${key}/${m}`, round(stat(values(f, m))));
      put(app, `${key}/resultAt`, round(stat(rs.filter((r) => r.ms != null).map((r) => r.pressed + r.ms))));
      put(app, `${key}/reloaded`, rs.filter((r) => r.reloaded).length);
      put(app, `${key}/unanswered`, rs.filter((r) => !r.answered).length);
      put(app, `${key}/runs`, rs.length);
    }
    for (const [view, cpu] of settings) for (const [k] of acts) {
      const f = { site: s, mode: "interact", view, cpu };
      if (of(f).length) put(app, `interact/${view}/${cpu}x/${k}`, round(stat(values(f, "ms." + k))));
    }
    for (const when of ["home", "after20"]) for (const m of ["heapMB", "domNodes", "elements", "listeners"]) {
      const f = { site: s, mode: "memory" };
      if (of(f).length) put(app, `memory/${when}/${m}`, round(stat(values(f, `${when}.${m}`))));
    }
  }
  // (Runs that gave no result, as run.sh noted them: what was asked, and what the page said.)
  json.failed = process.argv[5] && existsSync(process.argv[5]) ? readFileSync(process.argv[5], "utf8").split("\n").filter(Boolean) : [];
  // (Each measure's four numbers on one line.)
  writeFileSync(process.argv[4], JSON.stringify(json, null, 2).replace(/\{\s+"median": [^{}]*?\}/g, (m) => m.replace(/\s+/g, " ")) + "\n");
}
