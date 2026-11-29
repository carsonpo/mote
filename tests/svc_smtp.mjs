// The mail extension's SMTP provider against tests/smtp_standin.mjs (tests/all.sh real_svc_smtp):
// the conversation, STARTTLS and implicit TLS, AUTH, the MIME message as sent, a recipient
// refused, a wrong password, a server that offers no STARTTLS.
//
//   node tests/svc_smtp.mjs <STARTTLS program's port> <TLS program's port> <no-STARTTLS program's port> <stand-in's log>
import fs from "node:fs";

const [a, b, c, logFile] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const send = async (port, body) => (await fetch(`http://localhost:${port}/t/send`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
let seen = 0;
const lately = () => {
  const all = fs.readFileSync(logFile, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
  const out = all.slice(seen);
  seen = all.length;
  return out;
};

say("-- STARTTLS at 587, AUTH PLAIN, a message with files");
lately();
say(`  ${JSON.stringify(await send(a, { to: ["Ada Lovelace <ada@example.test>"], cc: ["bob@example.test"], subject: "Your invoice — №17", text: "Hello Ada,\n.\nA line that is a dot, and é.", html: "<p>Hello <b>Ada</b> <img src=\"cid:logo\"></p>", files: true }))}`);
const wire = lately();
for (const l of wire) if (l.cmd) say(`  ${l.cmd}${l.user ? ` ${l.user}, the password right: ${l.right}` : ""}${l.tls ? "  (TLS)" : ""}`);
const message = wire.find((l) => l.message).message;
const head = message.slice(0, message.indexOf("\r\n\r\n")).split("\r\n").filter((h) => !/^(Date|Message-ID):/.test(h));
say("  the message's head:");
for (const h of head) say(`    ${h.replace(/boundary="mote-[0-9a-f]+"/, 'boundary="mote-…"')}`);
const parts = message.split(/--mote-[0-9a-f]+/).map((p) => p.trim()).filter((p) => /^Content-Type/.test(p));
const decode = (p) => Buffer.from(p.slice(p.indexOf("\r\n\r\n") + 4).replace(/\r\n/g, ""), "base64");
say(`  its parts: ${parts.map((p) => /Content-Type: ([^;\r\n]+)/.exec(p)?.[1]).join(", ")}`);
for (const p of parts) {
  const t = /Content-Type: ([^;\r\n]+)/.exec(p)[1];
  if (t.startsWith("multipart")) continue;
  const d = /Content-Disposition: ([^\r\n]+)/.exec(p)?.[1] ?? "";
  const id = /Content-ID: ([^\r\n]+)/.exec(p)?.[1] ?? "";
  say(`    ${t}${d ? `, ${d}` : ""}${id ? `, ${id}` : ""}: ${t.startsWith("text") || t === "application/pdf" ? JSON.stringify(decode(p).toString()) : decode(p).toString("hex")}`);
}
say(`  a line that is a dot arrived as it was: ${decode(parts[1]).toString().includes("\n.\n")}`);

say("-- implicit TLS at 465, a wrong password");
lately();
say(`  ${JSON.stringify(await send(b, { to: ["ada@example.test"], subject: "Hi", text: "Hi" }))}`);
say(`  ${lately().filter((l) => l.cmd).map((l) => `${l.cmd}${l.tls ? " (TLS)" : ""}`).join(" | ")}`);

say("-- a recipient refused, and one taken");
say(`  ${JSON.stringify(await send(a, { to: ["nobody@nowhere.test", "ada@example.test"], subject: "Hi", text: "Hi" }))}`);
say(`  all refused: ${JSON.stringify(await send(a, { to: ["nobody@nowhere.test"], subject: "Hi", text: "Hi" }))}`);

say("-- a server that offers no STARTTLS");
lately();
say(`  ${JSON.stringify(await send(c, { to: ["ada@example.test"], subject: "Hi", text: "Hi" }))}`);
say(`  what it was told: ${lately().filter((l) => l.cmd).map((l) => l.cmd).join(" | ")}`);
