// Writes runtime/shared/charsets.mote: what `b.text("iso-8859-2")` reads bytes with, made from
// the WHATWG Encoding Standard's own files at a pinned commit of github.com/whatwg/encoding,
// each held to the SHA-256 written below. A page's TextDecoder is made from the same files,
// so a page, its workers and the back end (Bun's TextDecoder knows only UTF-8, UTF-16 and
// windows-1252) read every single-byte set alike.
//
//   node tools/charset-tables.mjs
//
// What it writes, in the part TXC:
//   - every label of every encoding (encodings.json), as "label=name" pairs;
//   - for each of the 28 single-byte encodings, its 128 upper code points (0x80 to 0xFF), four
//     hex digits each, fffd where the index has none.
// The multi-byte encodings (GBK, gb18030, Big5, EUC-JP, ISO-2022-JP, Shift_JIS, EUC-KR) are
// read by the host's TextDecoder where it has them (a page and its workers do), else refused.
import { createHash } from "node:crypto";
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const COMMIT = "7d2e3e08e11f57ba1b080390b490d53648c6f69c";
const BASE = `https://raw.githubusercontent.com/whatwg/encoding/${COMMIT}/`;

// The SHA-256 of each file at that commit.
const SHA = {
  "encodings.json": "078212b3697f60b81225b6671bd9da2604497abff0aa8e96e4d46605c02ac9e7",
  "index-ibm866.txt": "1796f4955dbc5c94e3951a940e9250c819580ce5dd1c9ac396ef73a26e938264",
  "index-iso-8859-10.txt": "6c1863fca2ad99eed23cc77cce075fcd3cac6bd7b50a584d3067456c2180f16e",
  "index-iso-8859-13.txt": "5c5fe48042ef633a88d1aeed72dd3a2e1fb5202b70c5b7696b53e76ac5e56752",
  "index-iso-8859-14.txt": "310ec047fbd33d8c02de309f0bc8562e453e7d873cc2093005a5d954fc8f0032",
  "index-iso-8859-15.txt": "1171d20bd7c98b5755e8802480d2799527a99847531284cd8d860ffda7cde449",
  "index-iso-8859-16.txt": "e7bee177fdf60c5167b7c44351cd25f51caf9780889493c7855c0eb222a31660",
  "index-iso-8859-2.txt": "86a09a772c5ff8631dc47b8838f0b7751dc31d53fd2eb4262f0fc858e638468b",
  "index-iso-8859-3.txt": "d49c03f3e8cab4fbf861b4471ce121beb937dbd56dfd3106b997326c4b97da0d",
  "index-iso-8859-4.txt": "d93b8b6606e1a12ccf28418a629911b497cb7a354c8a740207992059c50917b3",
  "index-iso-8859-5.txt": "b42bf0bb8d49701efbd8c0fb2bc7330985ce84c576ac51efe86aeff6b47aea5d",
  "index-iso-8859-6.txt": "84b979a90c6a4fb2a2dffe37994647cd4836f918550b46d329b0d798f4b84d52",
  "index-iso-8859-7.txt": "fc1d4295d73dfd0dd6e1b2c2ee3de7a52c6e94ddb09358161d02a2adb08a5151",
  "index-iso-8859-8.txt": "25a8f4366e7935f2c5d59f34e59c400683a1df86546776e7d4e527ae7235cc9e",
  "index-koi8-r.txt": "482889b92f244a03fd33ceee13a248a5fd479a3d1633019cc3b21910b8824f52",
  "index-koi8-u.txt": "3b8bfcaa2b7fb125e9790cc4964c4c9e51eee2c9c6e2a80ba7dfd8901546a2c6",
  "index-macintosh.txt": "5e2b0aa162f3032cf6c96a119f59f698da80c16d58014080a6bd246d7ade3c38",
  "index-windows-1250.txt": "857f28be0681aae376f1671ab388d8e141cff9648a68803b53887bfdf950f464",
  "index-windows-1251.txt": "bf29b6293d8b5f8011804c575b78a3b589a3fd6a4ace29ff788e3445157a13c0",
  "index-windows-1252.txt": "2c5fa192d566f92b8b9e6e116255b1f94016b4ece5b9dacb3b98be70b8c60795",
  "index-windows-1253.txt": "38390cd918ac2c78c47be62bd486598e7d129e0adceb140c8a7f0165ddbbf3f5",
  "index-windows-1254.txt": "88b7acb81b616bec879521d371eee5766b9306eb050b814e4dce9468e0725822",
  "index-windows-1255.txt": "4a3ca10dd8ef4ce06b929f6bf66d7ea8932ab3c06e07162b0f8a9536a692e6ac",
  "index-windows-1256.txt": "a3e9e6fcf4c3eda90275c791d5d7dad08700374ebe67b17cabdfff1e48f984c1",
  "index-windows-1257.txt": "7e56420f3460befff856365b37733f9eabc1342e82be5999ce34c5eb518fddda",
  "index-windows-1258.txt": "2236cdac45f5970629881d09908d13af96965f1c67617160734cbefb54aa3176",
  "index-windows-874.txt": "81b42398e8bef2acc004f38ed6ae2c4d162dfdc367e5ddfcb1cb752ac8814a1e",
  "index-x-mac-cyrillic.txt": "a01be0035d0cfbb8da0af780eeb6e7c6169ab26d748d03d15ccd4cd969c5b786",
};

const sha256 = (buf) => createHash("sha256").update(buf).digest("hex");
const failed = [];
async function get(name) {
  const res = await fetch(BASE + name);
  if (!res.ok) throw new Error(`${name}: ${res.status} at ${BASE + name}`);
  const buf = Buffer.from(await res.arrayBuffer());
  const want = SHA[name];
  const got = sha256(buf);
  if (want !== got) failed.push(`${name}: sha256 ${got}, and ${want ?? "none"} is written here`);
  return buf.toString("utf8");
}

const groups = JSON.parse(await get("encodings.json"));
const labels = [];
const single = [];
for (const g of groups) {
  for (const e of g.encodings) {
    for (const l of e.labels) labels.push(`${l}=${e.name.toLowerCase()}`);
    if (g.heading === "Legacy single-byte encodings") single.push(e.name);
  }
}
const tables = [];
for (const name of single) {
  // (ISO-8859-8-I is ISO-8859-8's table, read left to right.)
  const file = `index-${name.toLowerCase().replace(/^iso-8859-8-i$/, "iso-8859-8")}.txt`;
  const text = await get(file);
  const cps = new Array(128).fill(0xfffd);
  for (const line of text.split("\n")) {
    const m = line.match(/^\s*(\d+)\s+0x([0-9A-Fa-f]+)/);
    if (m) cps[Number(m[1])] = parseInt(m[2], 16);
  }
  tables.push(`${name.toLowerCase()}=${cps.map((c) => c.toString(16).padStart(4, "0")).join("")}`);
}
if (failed.length) {
  console.error(`charset-tables: ${failed.length} file(s) not as written here:\n  ${failed.join("\n  ")}`);
  process.exit(1);
}

const out = `// Generated by tools/charset-tables.mjs from the WHATWG Encoding Standard
// (github.com/whatwg/encoding at ${COMMIT}; encodings.json sha256 ${SHA["encodings.json"]},
// and each index file's beside it in the script). Do not edit: run the script again.

host TextDecoder

// \`b.text(label)\`: bytes read in a character set named by any of its WHATWG labels. UTF-8 and
// UTF-16 by the host's TextDecoder; the single-byte sets by the tables below, the same on every
// side; the multi-byte ones by the host's TextDecoder where it has them, else "unsupported".
part TXC
  // (Fns, not lets: a worker is sent them by their text.)
  fn charsetLabels() as TXL = " ${labels.join(" ")} "
  fn charsetTables() as TXT = " ${tables.join(" ")} "

  fn charsetName(label) as TXA
    let all = charsetLabels()
    let at = all.indexOf(" " + String(label ?? "").trim().toLowerCase() + "=")
    if at < 0
      return none
    let from = all.indexOf("=", at) + 1
    return all.slice(from, all.indexOf(" ", from))

  fn singleByte(name) as TXS
    let all = charsetTables()
    let at = all.indexOf(" " + name + "=")
    if at < 0
      return none
    let hex = all.slice(at + name.length + 2, at + name.length + 2 + 512)
    let table = []
    for i in 0..128
      table.push(String.fromCharCode(parseInt(hex.slice(i * 4, i * 4 + 4), 16)))
    return table

  fn textIn(bytes, label) as TXC
    let name = charsetName(label)
    if name == none
      throw Object.assign(Error(\`there is no character set \${JSON.stringify(String(label))}\`), {said: 1, sort: "unsupported"})
    if name == "utf-8" || name == "utf-16le" || name == "utf-16be"
      return new TextDecoder(name).decode(bytes)
    if name == "replacement"
      return bytes.length > 0 ? String.fromCharCode(0xfffd) : ""
    if name == "x-user-defined"
      let s = ""
      for b in bytes
        s += String.fromCharCode(b < 128 ? b : 0xf780 + b - 128)
      return s
    let table = singleByte(name)
    if table != none
      let parts = []
      let run = ""
      for i in 0..bytes.length
        let b = bytes[i]
        run += b < 128 ? String.fromCharCode(b) : table[b - 128]
        if run.length >= 8192
          parts.push(run)
          run = ""
      parts.push(run)
      return parts.join("")
    let decoder = none
    try
      decoder = new TextDecoder(name)
    catch
      throw Object.assign(Error(\`the character set \${name} is not read here\`), {said: 1, sort: "unsupported"})
    return decoder.decode(bytes)
`;
writeFileSync(join(here, "..", "runtime", "shared", "charsets.mote"), out);
console.log(`charsets.mote: ${labels.length} labels, ${tables.length} single-byte tables, ${out.length} bytes`);
