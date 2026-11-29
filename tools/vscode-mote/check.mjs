// Checks the grammar without an editor: every pattern compiles, every include
// names something, and every line of every .mote file in the repository is
// tried against the line-start rules, in the grammar's order.
//   node check.mjs [folder]
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const here = new URL(".", import.meta.url).pathname;
const g = JSON.parse(readFileSync(join(here, "syntaxes/mote.tmLanguage.json"), "utf8"));
let bad = 0;
const walk = (node, at) => {
  if (Array.isArray(node)) return node.forEach((n, i) => walk(n, `${at}[${i}]`));
  if (!node || typeof node !== "object") return;
  for (const k of ["match", "begin", "end"]) {
    if (typeof node[k] === "string") {
      try { new RegExp(node[k].replace("\\G", ""), "u"); } catch (e) { bad++; console.log(`bad pattern at ${at}.${k}: ${e.message}`); }
    }
  }
  if (node.include && node.include.startsWith("#") && !g.repository[node.include.slice(1)]) { bad++; console.log(`no such rule ${node.include} at ${at}`); }
  for (const k in node) walk(node[k], `${at}.${k}`);
};
walk(g, "grammar");

const rules = (name) => (g.repository[name].patterns ?? [g.repository[name]]).map((p) => [name, new RegExp(p.match)]);
const starts = ["comment", "declaration", "pseudo-line", "statement-keyword", "markup-line"].flatMap(rules);
const files = [];
const find = (dir) => {
  for (const n of readdirSync(dir)) {
    if (n === "target" || n === "out" || n === "exact" || n === "node_modules" || n.startsWith(".")) continue;
    const p = join(dir, n);
    if (statSync(p).isDirectory()) find(p); else if (n.endsWith(".mote")) files.push(p);
  }
};
find(process.argv[2] ?? join(here, "../.."));
const count = {};
const loose = [];
let lines = 0;
for (const f of files) {
  let inTemplate = false;
  for (const line of readFileSync(f, "utf8").split("\n")) {
    const ticks = (line.match(/(?<!\\)`/g) ?? []).length;
    const was = inTemplate;
    if (ticks % 2) inTemplate = !inTemplate;
    if (was || !line.trim()) continue;
    lines++;
    const hit = starts.find(([, re]) => re.test(line));
    const kind = hit ? hit[0] : "expression";
    count[kind] = (count[kind] ?? 0) + 1;
    // A line that is not a declaration, a tag or a statement word should be logic:
    // an assignment, a call, a value. Anything else is worth a look.
    if (!hit && !/^\s*(?:[{\["'`]|[\w$.[\]"'`?()!-]+\s*(?:[-+*/%|&?]?=(?!=)|\(|\.|\[)|[)\]}]|[\w$"'`.\-[{(!#]+[,)}\]]?\s*$|\.\.\.|[\w$"']+\s*[:,])/.test(line)) loose.push(`${f.split("/").slice(-2).join("/")}: ${line.trim().slice(0, 90)}`);
  }
}
console.log(`${files.length} files, ${lines} lines: ` + Object.entries(count).map(([k, v]) => `${k} ${v}`).join(", "));
console.log(`lines no rule placed and that do not look like logic: ${loose.length}`);
for (const l of loose.slice(0, 25)) console.log("  " + l);
console.log(bad ? `${bad} problems in the grammar` : "the grammar's patterns compile and its includes resolve");
process.exit(bad ? 1 : 0);
