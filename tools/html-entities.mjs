// Writes batteries/html/entities.rs: the named character references of HTML
// (`&amp;`, `&nbsp`, `&NotNestedLessLess;`, …), from the list the HTML standard
// publishes, https://html.spec.whatwg.org/entities.json, which this script is
// handed as a file (it downloads nothing):
//
//   curl -fsSL -o /tmp/entities.json https://html.spec.whatwg.org/entities.json
//   node tools/html-entities.mjs /tmp/entities.json
//
// What it writes: every name without its `&` (with its `;` where it has one; a
// few old names are also listed without it), sorted by its bytes, each with the
// text it stands for, so that the battery can look a name up by halves.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const from = process.argv[2];
if (!from) {
  console.error("html-entities.mjs: give the path of entities.json");
  process.exit(1);
}
const list = JSON.parse(readFileSync(from, "utf8"));
const names = Object.keys(list)
  .map((k) => k.slice(1))
  .sort((a, b) => (Buffer.compare(Buffer.from(a), Buffer.from(b))));
const rust = (s) =>
  [...s].map((c) => {
    const n = c.codePointAt(0);
    return n < 0x20 || n > 0x7e || c === '"' || c === "\\" ? `\\u{${n.toString(16)}}` : c;
  }).join("");
let out = `// Written by tools/html-entities.mjs from the HTML standard's entities.json: do not edit.
// Every named character reference, without its \`&\`, sorted by its bytes, and what it stands for.
pub static ENTITIES: &[(&str, &str)] = &[\n`;
for (const n of names) out += `    ("${n}", "${rust(list["&" + n].characters)}"),\n`;
out += "];\n";
writeFileSync(join(here, "../batteries/html/entities.rs"), out);
console.log(`batteries/html/entities.rs: ${names.length} names`);
