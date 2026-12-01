// Makes the files tests/bigfiles.real.mjs reads, into a folder of its own (git-ignored, and
// deleted by tests/all.sh when the run ends, however it ends):
//
//   node tests/bigfiles_make.mjs <folder> [gigabytes]
//
// big.zip: a small page, a filler stored as it is (most of the size, so that what follows
// lies past 2^31 bytes), and "Takeout/Mail/All mail.mbox" deflated, written with zip64 (its
// sizes and place in zip64's extra field, the archive's end in zip64's records); and
// mail.tgz: a tar (a folder, a pax header for a long name, a note, an .mbox) gzipped in two
// members. Prints what the test is to find, as JSON, and writes it to <folder>/expect.json.
import { closeSync, mkdirSync, openSync, writeSync, writeFileSync } from "node:fs";
import { randomFillSync } from "node:crypto";
import { createDeflateRaw, crc32, gzipSync } from "node:zlib";
import { join } from "node:path";

const [dir, gbArg] = process.argv.slice(2);
const gb = Number(gbArg || 3);
mkdirSync(dir, { recursive: true });

// Messages: each "From " line, a few headers, a body of words (no line begins "From "), now and
// then one of several megabytes, so that an end is looked for well past a megabyte.
const words = "the of and to in is was for on that with as by at from his her it an be this which or are were have had not but they all one there their been has more will would can".split(" ");
function* messages(seed, count) {
  let x = seed >>> 0;
  const rnd = () => ((x = (x * 1664525 + 1013904223) >>> 0), x / 4294967296);
  for (let i = 0; i < count; i++) {
    const big = i % 997 === 500;
    const lines = big ? 40000 + Math.floor(rnd() * 20000) : 5 + Math.floor(rnd() * 300);
    let body = "";
    for (let l = 0; l < lines; l++) {
      const n = 3 + Math.floor(rnd() * 12);
      let line = "";
      for (let w = 0; w < n; w++) line += (w ? " " : "") + words[Math.floor(rnd() * words.length)] + (rnd() < 0.1 ? Math.floor(rnd() * 1e6) : "");
      body += line + "\n";
    }
    yield `From ada${i}@example.com Mon Jan  1 00:00:00 2024\nFrom: ada${i}@example.com\nSubject: message ${i}\nMessage-ID: <${i}@example.com>\n\n${body}\n`;
  }
}
// What the test reads back: how many, and a check over their lengths in order.
const tally = () => ({ count: 0, check: 0, size: 0 });
const add = (t, m) => {
  t.count += 1;
  t.check = (t.check * 31 + m.length) % 1000000007;
  t.size += m.length;
};

const u16 = (v) => Buffer.from([v & 255, (v >>> 8) & 255]);
const u32 = (v) => { const b = Buffer.alloc(4); b.writeUInt32LE(v >>> 0); return b; };
const u64 = (v) => { const b = Buffer.alloc(8); b.writeBigUInt64LE(BigInt(v)); return b; };
const DOS_TIME = 0x6000; // 12:00:00
const DOS_DATE = ((2024 - 1980) << 9) | (3 << 5) | 15;

const fd = openSync(join(dir, "big.zip"), "w");
let at = 0;
const put = (b) => { writeSync(fd, b, 0, b.length, at); at += b.length; };
const central = [];

// A local header, its data written by `write`, and the central entry; `zip64`: sizes and place
// said only in zip64's extra field.
const entry = async (name, method, write, { zip64 = false, utf8 = false, time = false } = {}) => {
  const nameBytes = Buffer.from(name, "utf8");
  const offset = at;
  const flags = utf8 ? 0x800 : 0;
  const localExtra = zip64 ? Buffer.concat([u16(1), u16(16), u64(0), u64(0)]) : Buffer.alloc(0);
  const header = Buffer.concat([u32(0x04034b50), u16(zip64 ? 45 : 20), u16(flags), u16(method), u16(DOS_TIME), u16(DOS_DATE), u32(0), u32(zip64 ? 0xffffffff : 0), u32(zip64 ? 0xffffffff : 0), u16(nameBytes.length), u16(localExtra.length), nameBytes, localExtra]);
  put(header);
  const start = at;
  const { crc, size } = await write();
  const packed = at - start;
  // (The sizes, put back into the local header now that they are known.)
  const patch = (b, where) => writeSync(fd, b, 0, b.length, where);
  patch(u32(crc), offset + 14);
  if (zip64) patch(Buffer.concat([u64(size), u64(packed)]), offset + 30 + nameBytes.length + 4);
  else patch(Buffer.concat([u32(packed), u32(size)]), offset + 18);
  let extra = zip64 ? Buffer.concat([u16(1), u16(24), u64(size), u64(packed), u64(offset)]) : Buffer.alloc(0);
  if (time) extra = Buffer.concat([extra, u16(0x5455), u16(5), Buffer.from([1]), u32(1700000000)]);
  central.push(Buffer.concat([u32(0x02014b50), u16(45), u16(zip64 ? 45 : 20), u16(flags), u16(method), u16(DOS_TIME), u16(DOS_DATE), u32(crc), u32(zip64 ? 0xffffffff : packed), u32(zip64 ? 0xffffffff : size), u16(nameBytes.length), u16(extra.length), u16(0), u16(0), u16(0), u32(0), u32(zip64 ? 0xffffffff : offset), nameBytes, extra]));
  return { size, packed };
};

const page = Buffer.from("<!doctype html><title>An archive</title>\n");
await entry("Takeout/archive_browser.html", 0, async () => { put(page); return { crc: crc32(page), size: page.length }; }, { time: true });
await entry("Takeout/Mail/Étiquettes.json", 0, async () => { const b = Buffer.from('["inbox"]'); put(b); return { crc: crc32(b), size: b.length }; }, { utf8: true });

// The mail: about 150 MB a gigabyte before deflating (messages of about 6.5 KB).
const mail = tally();
const mailCount = Math.round((gb * 1e9 * 0.15) / 6500);
let fillerSize = 0;
// The filler first, so that the mail lies past 2^31.
const filler = await entry("Takeout/Drive/filler.bin", 0, async () => {
  const piece = Buffer.alloc(1 << 26);
  let crc = 0;
  const want = Math.max(0, Math.round(gb * 1e9 * 0.88));
  while (fillerSize < want) {
    const n = Math.min(piece.length, want - fillerSize);
    randomFillSync(piece, 0, n);
    const b = piece.subarray(0, n);
    crc = crc32(b, crc);
    put(b);
    fillerSize += n;
  }
  return { crc, size: fillerSize };
});
const mailAt = at;
const mbox = await entry("Takeout/Mail/All mail.mbox", 8, () => new Promise((ok, no) => {
  const d = createDeflateRaw({ level: 1 });
  let crc = 0, size = 0;
  d.on("data", (b) => put(b));
  d.on("end", () => ok({ crc, size }));
  d.on("error", no);
  const gen = messages(7, mailCount);
  const pump = () => {
    // (Taken with next(): a `break` out of a for-of would end the generator.)
    let batch = "";
    for (let m = gen.next(); !m.done; m = batch.length > 1 << 22 ? { done: true } : gen.next()) {
      add(mail, m.value);
      batch += m.value;
    }
    if (!batch) return d.end();
    const b = Buffer.from(batch, "utf8");
    crc = crc32(b, crc);
    size += b.length;
    if (d.write(b)) setImmediate(pump);
    else d.once("drain", pump);
  };
  pump();
}), { zip64: true });

// The list, then zip64's end record and its locator, then the end record, which sends a reader to them.
const listAt = at;
for (const c of central) put(c);
const listSize = at - listAt;
const end64 = at;
put(Buffer.concat([u32(0x06064b50), u64(44), u16(45), u16(45), u32(0), u32(0), u64(central.length), u64(central.length), u64(listSize), u64(listAt)]));
put(Buffer.concat([u32(0x07064b50), u32(0), u64(end64), u32(1)]));
put(Buffer.concat([u32(0x06054b50), u16(0), u16(0), u16(0xffff), u16(0xffff), u32(0xffffffff), u32(0xffffffff), u16(0)]));
closeSync(fd);

// The .tgz: ustar headers written here.
const tarHeader = (name, size, type, prefix = "") => {
  const h = Buffer.alloc(512);
  h.write(name, 0, 100, "utf8");
  h.write("0000644\0", 100);
  h.write("0001750\0", 108);
  h.write("0001750\0", 116);
  h.write(size.toString(8).padStart(11, "0") + "\0", 124);
  h.write((1700000000).toString(8).padStart(11, "0") + "\0", 136);
  h.write("        ", 148);
  h.write(type, 156);
  h.write("ustar\0" + "00", 257);
  h.write(prefix, 345, 155, "utf8");
  let sum = 0;
  for (const b of h) sum += b;
  h.write(sum.toString(8).padStart(6, "0") + "\0 ", 148);
  return h;
};
const pad = (b) => Buffer.concat([b, Buffer.alloc((512 - (b.length % 512)) % 512)]);
const small = tally();
let smallText = "";
for (const m of messages(11, 300)) {
  add(small, m);
  smallText += m;
}
const smallBytes = Buffer.from(smallText, "utf8");
const longName = "mail/" + "a-folder-name-that-goes-on-".repeat(5) + "box.mbox";
const pax = (key, value) => { let line = ` ${key}=${value}\n`; let n = line.length; n += String(n + String(n).length).length; return `${n}${line}`; };
const paxBody = Buffer.from(pax("path", longName), "utf8");
const note = Buffer.from("read me first\nand then the rest\n");
const tar = Buffer.concat([
  tarHeader("mail/", 0, "5"),
  tarHeader("PaxHeaders/box", paxBody.length, "x"), pad(paxBody),
  tarHeader("box.mbox", smallBytes.length, "0", "mail"), pad(smallBytes),
  tarHeader("readme.txt", note.length, "0", "mail"), pad(note),
  Buffer.alloc(1024),
]);
const half = Math.floor(tar.length / 2);
writeFileSync(join(dir, "mail.tgz"), Buffer.concat([gzipSync(tar.subarray(0, half)), gzipSync(tar.subarray(half))]));

const expect = {
  zip: at,
  filler: filler.size,
  mailAt,
  mbox: { size: mbox.size, packed: mbox.packed, count: mail.count, check: mail.check },
  tgz: { longName, size: smallBytes.length, count: small.count, check: small.check },
};
writeFileSync(join(dir, "expect.json"), JSON.stringify(expect));
console.log(JSON.stringify(expect));
