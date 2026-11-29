// A stand-in mail server for tests/all.sh real_svc_smtp: SMTP as RFC 5321 has it, enough to
// check what extensions/mail/smtp.mote says and sends. It has never been compared with a real
// server's traffic.
//
//   node tests/smtp_standin.mjs <STARTTLS port> <implicit TLS port> <port with no STARTTLS> <log file>
//
// It takes AUTH PLAIN or LOGIN of "shop" / "smtp-pass" only, refuses mail to anyone at
// nowhere.test (550), and logs each command (a password as <password>) and each message.
import net from "node:net";
import tls from "node:tls";
import fs from "node:fs";

const [startPort, tlsPort, plainPort, logFile] = process.argv.slice(2);
const here = new URL(".", import.meta.url).pathname;
const cert = fs.readFileSync(here + "fixtures/tls/cert.pem"), key = fs.readFileSync(here + "fixtures/tls/key.pem");
fs.writeFileSync(logFile, "");
const log = (o) => fs.appendFileSync(logFile, JSON.stringify(o) + "\n");

function session(sock0, how) {
  let sock = sock0;
  let buf = "";
  let data = null;
  let login = null;
  let authed = false;
  const say = (l) => sock.write(l + "\r\n");
  const caps = () => ["250-smtp.stand-in", ...(how === "start" && !(sock instanceof tls.TLSSocket) ? ["250-STARTTLS"] : []), "250-AUTH LOGIN PLAIN", "250 8BITMIME"].join("\r\n");
  const onData = (d) => {
    buf += d.toString("latin1");
    let at;
    while ((at = buf.indexOf("\r\n")) >= 0) {
      const line = buf.slice(0, at);
      buf = buf.slice(at + 2);
      if (data !== null) {
        if (line === ".") { log({ message: Buffer.from(data.join("\r\n"), "latin1").toString("utf8") }); data = null; say("250 2.0.0 Ok: queued as STAND1"); }
        else data.push(line);
        continue;
      }
      command(line);
    }
  };
  function command(line) {
    if (login) {
      const v = Buffer.from(line, "base64").toString();
      if (login.step === 0) { login.user = v; login.step = 1; return say("334 UGFzc3dvcmQ6"); }
      log({ cmd: "AUTH LOGIN", user: login.user, right: v === "smtp-pass" });
      authed = login.user === "shop" && v === "smtp-pass";
      login = null;
      return say(authed ? "235 2.7.0 Authentication successful" : "535 5.7.8 Authentication credentials invalid");
    }
    const word = line.split(" ")[0].toUpperCase();
    if (word === "AUTH") {
      const [, mech, arg] = line.split(" ");
      if (mech.toUpperCase() === "PLAIN") {
        const [, u, p] = Buffer.from(arg, "base64").toString().split("\0");
        log({ cmd: "AUTH PLAIN", user: u, right: p === "smtp-pass", tls: sock instanceof tls.TLSSocket });
        authed = u === "shop" && p === "smtp-pass";
        return say(authed ? "235 2.7.0 Authentication successful" : "535 5.7.8 Authentication credentials invalid");
      }
      login = { step: 0 };
      return say("334 VXNlcm5hbWU6");
    }
    log({ cmd: line, tls: sock instanceof tls.TLSSocket });
    if (word === "EHLO") return sock.write(caps() + "\r\n");
    if (word === "STARTTLS") {
      say("220 2.0.0 Ready to start TLS");
      sock.removeListener("data", onData);
      const t = new tls.TLSSocket(sock, { isServer: true, cert, key });
      t.on("data", onData);
      t.on("error", () => {});
      sock = t;
      return;
    }
    if (word === "MAIL") return say(authed ? "250 2.1.0 Ok" : "530 5.7.0 Authentication required");
    if (word === "RCPT") return /@nowhere\.test>/.test(line) ? say("550 5.1.1 <" + line.split("<")[1] + " Recipient address rejected: User unknown") : say("250 2.1.5 Ok");
    if (word === "DATA") { data = []; return say("354 End data with <CR><LF>.<CR><LF>"); }
    if (word === "QUIT") { say("221 2.0.0 Bye"); return sock.end(); }
    say("502 5.5.2 Error: command not recognized");
  }
  sock.on("data", onData);
  sock.on("error", () => {});
  say("220 smtp.stand-in ESMTP");
}

net.createServer((s) => session(s, "start")).listen(+startPort, "127.0.0.1");
tls.createServer({ cert, key }, (s) => session(s, "tls")).listen(+tlsPort, "127.0.0.1");
net.createServer((s) => session(s, "plain")).listen(+plainPort, "127.0.0.1");
