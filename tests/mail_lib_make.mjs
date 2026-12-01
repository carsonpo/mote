// An mbox of some gigabytes for tests/mail_lib.real.mjs (tests/all.sh real_mail_lib), made where
// it is asked (a folder git ignores) and deleted by the run: messages of three kinds one after
// another (plain text; text with an attachment in base64; a body with lines that begin "From ",
// quoted as mboxrd quotes them, and an encoded subject), written a piece at a time. What reading
// it should come to is written beside it, as expect.json: the messages, their parts, and a check
// over each one's subject and parts, in order (as tests/mail_lib/app.mote's countOff works it out).
//
//   node tests/mail_lib_make.mjs <folder> <gigabytes>
import { mkdirSync, openSync, writeSync, closeSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [dir, gb] = [process.argv[2], Number(process.argv[3] ?? "1")];
mkdirSync(dir, { recursive: true });
const want = Math.round(gb * 1e9);
const fd = openSync(join(dir, "big.mbox"), "w");
let seed = 7;
const rand = (n) => {
  seed = (seed * 1103515245 + 12345) % 2147483648;
  return seed % n;
};
const words = "the quick brown fox jumps over a lazy dog while mail arrives in order".split(" ");
const line = () => Array.from({ length: 12 }, () => words[rand(words.length)]).join(" ") + "\n";
const blob = Buffer.alloc(3 * 1024 * 1024, 0);
for (let i = 0; i < blob.length; i++) blob[i] = (i * 7919 + 13) & 255;

let size = 0;
let messages = 0;
let parts = 0;
let check = 0;
let pending = [];
let held = 0;
const put = (s) => {
  const b = typeof s === "string" ? Buffer.from(s) : s;
  pending.push(b);
  held += b.length;
  size += b.length;
  if (held > 64 * 1048576) flush();
};
const flush = () => {
  const all = Buffer.concat(pending);
  writeSync(fd, all);
  pending = [];
  held = 0;
};

while (size < want) {
  const n = messages;
  const kind = n % 3;
  let subject;
  let subjectText;
  let partCount;
  let body;
  if (kind === 0) {
    subject = subjectText = `Message ${n}`;
    partCount = 1;
    body = `Content-Type: text/plain; charset=utf-8\n\n${Array.from({ length: 5 + rand(200) }, line).join("")}`;
  } else if (kind === 1) {
    subject = subjectText = `A file, number ${n}`;
    partCount = 3;
    const len = 1000 + rand(400000);
    const data = blob.subarray(rand(1000), rand(1000) + len).toString("base64").replace(/.{76}/g, "$&\n");
    body = `MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary="b${n}"\n\n--b${n}\nContent-Type: text/plain\n\n${line()}${line()}\n--b${n}\nContent-Type: application/octet-stream; name="f${n}.bin"\nContent-Disposition: attachment; filename="f${n}.bin"\nContent-Transfer-Encoding: base64\n\n${data}\n--b${n}--\n`;
  } else {
    subjectText = `Größe ${n}`;
    subject = `=?utf-8?B?${Buffer.from(subjectText).toString("base64")}?=`;
    partCount = 1;
    body = `Content-Type: text/plain\n\nFrom the top: a line that begins so\n>From one quoted already\n${line()}From again\n`;
    // (mboxrd: every line that begins with ">"s and "From " gets one more ">".)
    body = body.replace(/^(>*From )/gm, ">$1");
  }
  put(`From sender${n % 17}@example.com Mon Jan  1 00:00:00 2024\nFrom: sender${n % 17}@example.com\nTo: ada@example.com\nSubject: ${subject}\nDate: Mon, 1 Jan 2024 00:00:00 +0000\n${body}\n`);
  messages += 1;
  parts += partCount;
  check = (check * 31 + subjectText.length + partCount) % 1000000007;
}
flush();
closeSync(fd);
writeFileSync(join(dir, "expect.json"), JSON.stringify({ messages, parts, check, size }));
console.log(`big.mbox: ${(size / 1e9).toFixed(2)} GB, ${messages} messages`);
