// Every script of the builds under the folders given, read by Node as the browser or Bun would
// read it (`node --check`): a page's inline scripts (a `type=module` one as a module, any other
// as a classic script), and every .js and .mjs file beside it (the back end, the service worker,
// `mote.js`, the program's own files). Nothing is run. Used by tests/built_js.sh.
//
//   node tests/built_js.mjs <scratch> <dist>…
//
// Prints one line for each script that does not read: the build's folder, the file, and what Node
// said; then, on stderr, how many scripts were read.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const [scratch, ...dists] = process.argv.slice(2);
mkdirSync(scratch, { recursive: true });
let read = 0;
let n = 0;

const files = (dir) => {
  const out = [];
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    const s = statSync(p);
    if (s.isDirectory()) out.push(...files(p));
    else out.push(p);
  }
  return out;
};

// Node reads the file as `module` (an ES module) or `script` (CommonJS's wrapper is no script, so
// a classic script is checked inside a block that is not a function: `return` at its top is
// still refused).
const check = (dist, where, text, module) => {
  read++;
  const f = join(scratch, `s${n++}.${module ? "mjs" : "cjs"}`);
  writeFileSync(f, module ? text : `{\n${text}\n}`);
  try {
    execFileSync(process.execPath, ["--check", f], { stdio: ["ignore", "ignore", "pipe"] });
  } catch (e) {
    const said = String(e.stderr ?? e.message)
      .split("\n")
      .filter((l) => /^[A-Za-z]*Error\b/.test(l))
      .slice(0, 1)
      .join(" ");
    console.log(`${dist}: ${where}: ${said || "does not read"}`);
  }
};

for (const dist of dists) {
  for (const f of files(dist)) {
    const where = relative(dist, f);
    if (f.endsWith(".html")) {
      const html = readFileSync(f, "utf8");
      let k = 0;
      for (const m of html.matchAll(/<script([^>]*)>([\s\S]*?)<\/script>/g)) {
        const attrs = m[1];
        k++;
        if (/\bsrc=/.test(attrs) || /type="?application\/(json|ld\+json)/.test(attrs)) continue;
        check(dist, `${where} script ${k}`, m[2], /type=("|')?module/.test(attrs));
      }
    } else if (f.endsWith(".mjs") || (f.endsWith(".js") && !f.includes("/node_modules/"))) {
      // (The back end, `mote.js` and a program's own files are modules; the service worker and
      // what it loads are classic scripts.)
      const text = readFileSync(f, "utf8");
      const module = f.endsWith(".mjs") || /^\s*(import|export)\b/m.test(text) || where.startsWith("server/") || where === "mote.js";
      check(dist, where, text, module);
    }
  }
}
console.error(`${read} scripts read`);
