// The tables of before-after.sh: medians (fastest–slowest) of its results.jsonl, the build before and the build
// after, as Markdown.   node before-after.mjs results.jsonl
import { readFileSync } from "node:fs";
const rows = readFileSync(process.argv[2], "utf8").trim().split("\n").map((l) => JSON.parse(l));
const med = (xs) => { const s = [...xs].sort((a, b) => a - b); return s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2; };
const span = (xs, d = 0) => { if (!xs.length) return "n/a"; const f = (x) => (d ? x.toFixed(d) : Math.round(x).toLocaleString("en-US")); const m = f(med(xs)), lo = f(Math.min(...xs)), hi = f(Math.max(...xs)); return lo == hi ? m : `${m} (${lo}–${hi})`; };
const kb = (xs) => (med(xs) / 1024).toFixed(1);
const pick = (f, nosw = false) => rows.filter((x) => !!x.nosw == nosw && f(x));
const out = [];
const sites = ["before", "after"];
out.push("**Bytes on the wire, first load, 1280 × 900, unthrottled** (KB, median; as sent / as read):", "", "| Page | Build | HTML | Batteries (wasm) | Manifest, icons | All but pictures | Requests (no pictures) | Pictures (requests, KB) |", "|---|---|---|---|---|---|---|---|");
for (const page of ["home", "article"]) for (const s of sites) {
  const r = pick((x) => x.site == s && x.mode == "load" && x.view == "desk" && x.cpu == 1 && x.page == page);
  const w = (k) => r.map((x) => x.wire[k] || 0), b = (k) => r.map((x) => x.body[k] || 0);
  const all = r.map((x) => x.wireAll - (x.wire.img || 0)), allB = r.map((x) => x.bodyAll - (x.body.img || 0));
  out.push(`| ${page} | ${s} | ${kb(w("html"))} / ${kb(b("html"))} | ${kb(w("wasm"))} / ${kb(b("wasm"))} | ${kb(w("icons"))} | ${kb(all)} / ${kb(allB)} | ${med(r.map((x) => x.requests - (x.count.img || 0)))} | ${med(r.map((x) => x.count.img || 0))}, ${kb(w("img"))} |`);
}
for (const [view, cpu, title] of [["desk", 1, "1280 × 900, unthrottled"], ["desk", 4, "1280 × 900, 4x processor, Slow 4G"], ["phone", 1, "phone, 412 × 915, unthrottled"], ["phone", 4, "phone, 412 × 915, 4x processor, Slow 4G"]]) {
  out.push("", `**Cold load, ${title}** (ms, median (fastest–slowest)):`, "", "| Page | Build | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |", "|---|---|---|---|---|---|---|---|---|---|");
  for (const page of ["home", "article"]) for (const s of sites) {
    const r = pick((x) => x.site == s && x.mode == "load" && x.view == view && x.cpu == cpu && x.page == page);
    const c = (k) => span(r.map((x) => x[k]));
    out.push(`| ${page} | ${s} | ${c("ttfb")} | ${c("fcp")} | ${c("lcp")} | ${c("shown")} | ${c("code")} | ${c("tti")} | ${c("tbt")} | ${med(r.map((x) => x.cls)).toFixed(3)} |`);
  }
}
for (const nosw of [false, true]) {
  const which = nosw ? "with no service worker" : "with the app's service worker installing as it does";
  out.push("", `**A press made early, ${which}** (100 ms after what is pressed was first on the screen, and after the first contentful paint; ms from the press to its result on the screen, median (fastest–slowest); when the press was made, ms after the page was asked for; in how many runs the link was followed as a link and the page loaded whole; in how many the press had no answer):`, "", "| Press | Build | Unthrottled: to the result | pressed at | loaded whole | no answer | 4x, Slow 4G: to the result | pressed at | loaded whole | no answer | 4x, Slow 4G: result on screen, ms after the page was asked for |", "|---|---|---|---|---|---|---|---|---|---|---|");
  for (const [view, press, title] of [["desk", "tag", "1280 × 900: a tag in the sidebar → its list"], ["desk", "article", "1280 × 900: the first article → its body"], ["phone", "article", "phone: the first article → its body"]]) for (const s of sites) {
    const cell = (cpu) => { const r = pick((x) => x.site == s && x.mode == "early" && x.view == view && x.cpu == cpu && x.press == press, nosw); const ok = r.filter((x) => x.answered);
      return [span(ok.map((x) => x.ms)), span(r.map((x) => x.pressed)), `${r.filter((x) => x.reloaded).length} of ${r.length}`, `${r.filter((x) => !x.answered).length} of ${r.length}`, ok.length ? Math.round(med(ok.map((x) => x.pressed + x.ms))) : "n/a"]; };
    const a = cell(1), b = cell(4);
    out.push(`| ${title} | ${s} | ${a[0]} | ${a[1]} | ${a[2]} | ${a[3]} | ${b[0]} | ${b[1]} | ${b[2]} | ${b[3]} | ${b[4]} |`);
  }
  out.push("", `**Interactions on a page at rest, ${which}** (ms from the input to the frame that shows its result; median (fastest–slowest); network unthrottled):`, "", "| Where | Build | First press in the browser (page 2) | A tag → its list | The first article → its body | Back → the list | Page 2 → its list |", "|---|---|---|---|---|---|---|");
  for (const [view, cpu, title] of [["desk", 1, "1280 × 900"], ["desk", 4, "1280 × 900, 4x processor"], ["phone", 4, "phone, 4x processor"]]) for (const s of sites) {
    const r = pick((x) => x.site == s && x.mode == "interact" && x.view == view && x.cpu == cpu, nosw);
    const c = (k) => span(r.map((x) => x.ms[k]), 1);
    out.push(`| ${title} | ${s} | ${c("first")} | ${c("tag")} | ${c("open")} | ${c("back")} | ${c("page2")} |`);
  }
}
console.log(out.join("\n"));
