// Drives the mail extension's SMTP server (tests/mail_server/app.mote) with raw sockets: what
// EHLO offers, commands sent all at once (PIPELINING), the replies to commands out of order or
// wrong, a dot-stuffed line, a message over SIZE, BDAT, STARTTLS, a line too long, a client gone
// mid-message, one that says nothing; then the extension's own SMTP client through a route; then
// what was taken, as the program kept it.
//
//   node tests/mail_server.drive.mjs <smtp port> <http address> <ca.pem>
import net from "node:net";
import tls from "node:tls";
import { readFileSync } from "node:fs";

const [port, http, caFile] = [Number(process.argv[2]), process.argv[3], process.argv[4]];
const ca = readFileSync(caFile, "utf8");

// A client: what has come, read a reply at a time (a reply ends at a line "NNN ").
function client(sock) {
  let held = "";
  let waiting = null;
  const on = (d) => {
    held += d.toString("latin1");
    if (waiting) waiting();
  };
  sock.on("data", on);
  let closed = false;
  sock.on("close", () => {
    closed = true;
    if (waiting) waiting();
  });
  sock.on("error", () => {});
  const reply = async (ms = 8000) => {
    const end = Date.now() + ms;
    while (true) {
      const m = held.match(/^((?:\d{3}-[^\n]*\n)*\d{3} [^\n]*\n)/);
      if (m) {
        held = held.slice(m[1].length);
        return m[1].replace(/\r/g, "").trim();
      }
      if (closed) return "(closed)";
      if (Date.now() > end) return "(nothing in time)";
      await new Promise((r) => {
        waiting = r;
        setTimeout(r, 50);
      });
      waiting = null;
    }
  };
  return {
    sock,
    reply,
    send: (s) => sock.write(s),
    says: async (s) => {
      sock.write(s);
      return reply();
    },
    swap(next) {
      sock.off("data", on);
      next.on("data", on);
      next.on("close", () => (closed = true));
      this.sock = next;
      this.send = (s) => next.write(s);
      this.says = async (s) => {
        next.write(s);
        return reply();
      };
    },
    get closed() {
      return closed;
    },
  };
}
const open = () =>
  new Promise((ok, no) => {
    const s = net.connect(port, "127.0.0.1", () => ok(client(s)));
    s.on("error", no);
  });
const first = (r) => r.split("\n")[0];
const codes = (r) => r.split("\n").map((l) => l.slice(0, 3)).filter((c, i, a) => a.indexOf(c) === i).join("/");
const out = [];

// ---- What EHLO offers.
{
  const c = await open();
  out.push("greeting: " + (await c.reply()).replace(/^220 \S+/, "220 <name>"));
  const ehlo = await c.says("EHLO client.test\r\n");
  out.push("EHLO: " + ehlo.split("\n").slice(1).map((l) => l.slice(4)).join(", "));
  out.push("HELO: " + codes(await c.says("HELO client.test\r\n")));
  out.push("QUIT: " + (await c.says("QUIT\r\n")).replace(/\S+ closing/, "<name> closing"));
  out.push("then the connection: " + ((await c.reply(2000)) === "(closed)" ? "closed" : "open"));
}

// ---- Commands sent all at once, a dot-stuffed line, and each recipient's answer.
{
  const c = await open();
  await c.reply();
  c.send("EHLO pipe.test\r\nMAIL FROM:<ada@sender.example> BODY=8BITMIME SIZE=200\r\nRCPT TO:<ada@example.com>\r\nRCPT TO:<nobody@example.com>\r\nRCPT TO:<full@example.com>\r\nRCPT TO:<bo@elsewhere.example>\r\nRCPT TO:<Bo@Example.com>\r\nDATA\r\n");
  const replies = [];
  for (let i = 0; i < 8; i++) replies.push(first(await c.reply()));
  out.push("pipelined: " + replies.slice(1).join(" | "));
  const body = "Subject: pipelined\r\nFrom: ada@sender.example\r\n\r\nfirst line\r\n..a line that began with a dot\r\n.\r\n";
  out.push("the message: " + (await c.says(body)).replace(/Taken as \S+/, "Taken as <id>"));
  out.push("QUIT: " + codes(await c.says("QUIT\r\n")));
}

// ---- Commands out of order, or wrong.
{
  const c = await open();
  await c.reply();
  const ask = async (line) => `${line.trim() || "(empty)"} → ${first(await c.says(line))}`;
  out.push("before EHLO: " + (await ask("MAIL FROM:<a@sender.example>\r\n")));
  await c.says("EHLO wrong.test\r\n");
  for (const line of [
    "FROB this\r\n",
    "RCPT TO:<ada@example.com>\r\n",
    "DATA\r\n",
    "MAIL FROM ada@sender.example\r\n",
    "MAIL FROM:<ada@sender.example> COLOUR=blue\r\n",
    "MAIL FROM:<ada@spam.example>\r\n",
    "MAIL FROM:<ada@sender.example> SIZE=999999999\r\n",
    "MAIL FROM:<paweł@sender.example>\r\n",
    "MAIL FROM:<paweł@sender.example> SMTPUTF8\r\n",
    "MAIL FROM:<ada@sender.example>\r\n",
    "DATA\r\n",
    "RCPT TO:<>\r\n",
    "RCPT TO:<not an address>\r\n",
    "RSET\r\n",
    "NOOP\r\n",
    "VRFY ada\r\n",
    "EHLO\r\n",
  ])
    out.push("  " + (await ask(Buffer.from(line, "utf8").toString("latin1") === line ? line : line)));
  // A line longer than a command may be: refused, and the next is read as one.
  out.push("  a line of 10000 bytes → " + first(await c.says("NOOP " + "x".repeat(10000) + "\r\n")) + "; then NOOP → " + first(await c.says("NOOP\r\n")));
  await c.says("QUIT\r\n");
}

// ---- A message over SIZE (SMTP_MAX is 100000 here): read to its end, refused, nothing kept.
{
  const c = await open();
  await c.reply();
  c.send("EHLO big.test\r\nMAIL FROM:<ada@sender.example>\r\nRCPT TO:<ada@example.com>\r\nDATA\r\n");
  for (let i = 0; i < 4; i++) await c.reply();
  const line = "y".repeat(998) + "\r\n";
  out.push("over SIZE: " + (await c.says("Subject: big\r\n\r\n" + line.repeat(200) + ".\r\n")));
  out.push("and the session goes on: " + first(await c.says("RSET\r\n")));
  await c.says("QUIT\r\n");
}

// ---- BDAT: two chunks, the second LAST (no dot-stuffing: a line of one dot is the body's).
{
  const c = await open();
  await c.reply();
  c.send("EHLO chunks.test\r\nMAIL FROM:<ada@sender.example>\r\nRCPT TO:<ada@example.com>\r\n");
  for (let i = 0; i < 3; i++) await c.reply();
  const a = "Subject: chunked\r\n\r\none\r\n";
  const b = ".\r\ntwo\r\n";
  c.send(`BDAT ${a.length}\r\n${a}`);
  const r1 = first(await c.reply());
  c.send(`BDAT ${b.length} LAST\r\n${b}`);
  out.push(`BDAT: ${r1} | ${first(await c.reply()).replace(/Taken as \S+/, "Taken as <id>")}`);
  out.push("DATA after BDAT without MAIL: " + first(await c.says("BDAT 3 LAST\r\nabc")));
  await c.says("QUIT\r\n");
}

// ---- STARTTLS: what was sent after it in the clear is let go; EHLO again inside; a message.
{
  const c = await open();
  await c.reply();
  await c.says("EHLO secure.test\r\n");
  c.send("STARTTLS\r\nNOOP sent in the clear after STARTTLS\r\n");
  out.push("STARTTLS: " + first(await c.reply()));
  const secure = tls.connect({ socket: c.sock, servername: "mx.test", ca });
  await new Promise((ok, no) => {
    secure.once("secureConnect", ok);
    secure.once("error", no);
  });
  c.swap(secure);
  const ehlo = await c.says("EHLO secure.test\r\n");
  out.push(`inside TLS (${secure.getProtocol()}): EHLO offers STARTTLS again: ${ehlo.includes("STARTTLS")}; then MAIL → ${first(await c.says("MAIL FROM:<a@b.example>\r\n")).slice(0, 3)}`);
  c.send("RSET\r\nMAIL FROM:<ada@sender.example>\r\nRCPT TO:<ada@example.com>\r\nDATA\r\n");
  for (let i = 0; i < 4; i++) await c.reply();
  out.push("over TLS: " + first(await c.says("Subject: secure\r\n\r\nhello\r\n.\r\n")).replace(/Taken as \S+/, "Taken as <id>"));
  await c.says("QUIT\r\n");
}

// ---- A client gone mid-message: nothing is kept, the spool is empty.
{
  const c = await open();
  await c.reply();
  c.send("EHLO gone.test\r\nMAIL FROM:<ada@sender.example>\r\nRCPT TO:<ada@example.com>\r\nDATA\r\n");
  for (let i = 0; i < 4; i++) await c.reply();
  c.send("Subject: never ended\r\n\r\nhalf a mess");
  await new Promise((r) => setTimeout(r, 200));
  c.sock.destroy();
  await new Promise((r) => setTimeout(r, 500));
}

// ---- One that says nothing: told so after the listener's timeout (5 s here), and closed.
{
  const c = await open();
  await c.reply();
  const started = Date.now();
  const said = await c.reply(9000);
  out.push(`silent: ${said.replace(/\S+ nothing/, "<name> nothing")} after about ${Math.round((Date.now() - started) / 1000)} s; closed: ${(await c.reply(2000)) === "(closed)"}`);
}

// ---- The extension's own client (STARTTLS, which it requires), with an attachment.
{
  const r = await fetch(http + "/t/send", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ to: ["Ada <ada@example.com>", "nobody@example.com"], subject: "From the client", text: "Hello from Mote.", html: "<p>Hello from <b>Mote</b>.</p>", files: [{ name: "notes.txt", text: "a file", type: "text/plain" }] }),
  });
  out.push("the client: " + JSON.stringify(await r.json()));
}

// ---- What was taken.
const taken = await (await fetch(http + "/t/taken")).json();
for (const t of taken) out.push(`taken: ${t.subject} | from ${t.from} to ${t.to} | helo ${t.helo}, tls ${t.tls} | text ${JSON.stringify(t.text)} | ${t.parts.replace(/:[0-9a-f]{64}/g, (h) => ":" + h.slice(1, 9))}`);
out.push("the spool: " + JSON.stringify(await (await fetch(http + "/t/spool")).json()));
console.log(out.join("\n"));
