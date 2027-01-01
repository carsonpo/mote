// Writes batteries/html/entities.bin: the named character references of HTML
// (`&amp;`, `&nbsp`, `&NotNestedLessLess;`, …), from the list the HTML standard
// publishes, https://html.spec.whatwg.org/entities.json, which this script is
// handed as a file (it downloads nothing):
//
//   curl -fsSL -o /tmp/entities.json https://html.spec.whatwg.org/entities.json
//   node tools/html-entities.mjs /tmp/entities.json
//
// What it writes: every name without its `&` (with its `;` where it has one; a
// few old names are also listed without it), sorted by its bytes, each with the
// text it stands for, so that the battery (entities.fl) can look a name up by
// halves. Numbers are little-endian:
//
//   u32                how many names there are
//   u32, u16, u16      for each: where it is in the file, its length, its text's length
//   the names, in UTF-8, each followed at once by its text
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
const entries = names.map((n) => [Buffer.from(n), Buffer.from(list["&" + n].characters)]);
const head = Buffer.alloc(4 + entries.length * 8);
head.writeUInt32LE(entries.length, 0);
let at = head.length;
entries.forEach(([name, text], i) => {
  head.writeUInt32LE(at, 4 + i * 8);
  head.writeUInt16LE(name.length, 8 + i * 8);
  head.writeUInt16LE(text.length, 10 + i * 8);
  at += name.length + text.length;
});
writeFileSync(join(here, "../batteries/html/entities.bin"), Buffer.concat([head, ...entries.flat()]));
console.log(`batteries/html/entities.bin: ${names.length} names, ${at} bytes`);
