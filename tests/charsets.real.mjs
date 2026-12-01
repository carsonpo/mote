// The legacy multi-byte character sets (tests/charsets/app.mote, tests/all.sh real_charsets).
// The page reads each corpus (tests/charsets_make.mjs) with `b.text` on the page, in a worker and
// by the back end, and says each read by its SHA-256. Here each is held to:
//   - for the corpus of valid sequences, the text the index says they are (<name>.valid.txt);
//   - for the malformed records, each other, and the charsets battery run here (the very file the
//     page fetched) on the whole stream;
// and then the browser's own TextDecoder reads both corpora, the records each alone, and is
// compared with the battery record by record: where they part, the classes of record and the
// first of each are said.
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const NAMES = ["shift_jis", "euc-jp", "iso-2022-jp", "gbk", "gb18030", "big5", "euc-kr"];

export default async (page) => {
  const out = [];
  const built = process.env.CHARSETS_DIR;
  const corpus = join(built, "corpus");
  const { counts, classes } = JSON.parse(readFileSync(join(corpus, "counts.json"), "utf8"));
  const sha = (s) => createHash("sha256").update(s, "utf8").digest("hex");
  const hex = (bs) => [...bs].map((b) => b.toString(16).padStart(2, "0")).join(" ");
  const cps = (s) => [...s].map((c) => "U+" + c.codePointAt(0).toString(16).toUpperCase().padStart(4, "0")).join(" ");

  // The battery, as the page fetched it.
  const file = readdirSync(join(built, "assets")).filter((f) => /^charsets\.[0-9a-f]{8}\.wasm$/.test(f));
  out.push(`the battery: ${file.length} file in the build`);
  const w = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(join(built, "assets", file[0])))).exports;
  const battery = (name, bytes) => {
    w.reset();
    const at = w.alloc(bytes.length);
    new Uint8Array(w.memory.buffer, at, bytes.length).set(bytes);
    if (!w.decode(NAMES.indexOf(name), at, bytes.length)) throw new Error("no memory");
    return new TextDecoder("utf-16le", {ignoreBOM: true}).decode(new Uint8Array(w.memory.buffer, w.out_ptr(), w.out_len()));
  };

  // ---- the page, a worker, the back end.
  await page.click("#compare");
  let said = "";
  for (let i = 0; i < 1200 && !said; i++) {
    said = await page.eval(`document.querySelector('#said')?.textContent ?? ''`);
    const failed = await page.eval(`document.querySelector('#failed')?.textContent ?? ''`);
    if (failed) {
      out.push("failed: " + failed);
      return out;
    }
    if (!said) await page.sleep(100);
  }
  if (!said) return [...out, "no answer in time"];
  const fetched = await page.eval(`performance.getEntriesByType("resource").filter(e => e.name.includes("/assets/charsets.")).length`);
  out.push(`the page fetched the battery ${fetched} time(s)`);
  for (const line of said.split("|")) {
    const [name, pv, pb, wv, wb, bv, bb] = line.split(" ");
    const c = counts[name];
    const want = sha(readFileSync(join(corpus, `${name}.valid.txt`), "utf8"));
    const bad = new Uint8Array(readFileSync(join(corpus, `${name}.bad.bin`)));
    const standard = sha(battery(name, bad));
    const four = c.four ? `, and ${c.four} more in four bytes` : "";
    out.push(
      `${name}: ${c.pointers} pointers, the ${c.encoded} code points its encoder writes${four} (${c.bytes} bytes): read as the index says on the page ${pv === want}, in a worker ${wv === want}, on the back end ${bv === want}`,
    );
    out.push(
      `${name}: ${c.records} malformed and edge records (${c.badBytes} bytes): page, worker and back end alike ${pb === wb && wb === bb}, and as the battery reads them here ${pb === standard}`,
    );
  }

  // ---- the browser's own decoder, compared with the battery.
  for (const name of NAMES) {
    const want = sha(readFileSync(join(corpus, `${name}.valid.txt`), "utf8"));
    const native = await page.eval(`(async () => {
      const b = new Uint8Array(await (await fetch("corpus/${name}.valid.bin")).arrayBuffer());
      const t = new TextDecoder(${JSON.stringify(name)}).decode(b);
      const h = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(t));
      return [...new Uint8Array(h)].map(x => x.toString(16).padStart(2, "0")).join("");
    })()`);
    const records = await page.eval(`(async () => {
      const b = new Uint8Array(await (await fetch("corpus/${name}.bad.bin")).arrayBuffer());
      const n = new Uint8Array(await (await fetch("corpus/${name}.bad.len")).arrayBuffer());
      const all = [];
      let at = 0;
      for (const len of n) {
        all.push(new TextDecoder(${JSON.stringify(name)}).decode(b.subarray(at, at + len)));
        at += len;
      }
      return JSON.stringify(all);
    })()`);
    const theirs = JSON.parse(records);
    const bad = new Uint8Array(readFileSync(join(corpus, `${name}.bad.bin`)));
    const lens = readFileSync(join(corpus, `${name}.bad.len`));
    const kinds = readFileSync(join(corpus, `${name}.bad.cls`));
    const apart = new Map();
    let at = 0;
    for (let i = 0; i < lens.length; i++) {
      const bytes = bad.subarray(at, at + lens[i]);
      at += lens[i];
      const ours = battery(name, bytes);
      if (ours !== theirs[i]) {
        const k = classes[kinds[i]];
        if (!apart.has(k)) apart.set(k, { n: 0, first: `${hex(bytes)}: the standard ${cps(ours)}, the browser ${cps(theirs[i])}` });
        apart.get(k).n++;
      }
    }
    const differ = [...apart.values()].reduce((n, a) => n + a.n, 0);
    out.push(`${name}: the browser's TextDecoder reads the valid corpus as the index says ${native === want}; the records as the standard does, all but ${differ} of ${lens.length}`);
    for (const [k, a] of apart) out.push(`  ${a.n} of "${k}", the first ${a.first}`);
  }
  return out;
};
