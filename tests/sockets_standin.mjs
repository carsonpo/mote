// What tests/all.sh real_sockets connects to (tests/sockets/app.mote): one plain port whose first
// line says what to be, and one TLS port.
//
//   node tests/sockets_standin.mjs <plain port> <TLS port> <log file>
//
// On the plain port, the first line is one of:
//   echo        "hello\n", then each piece sent back after "echo:"; at the end of what it is sent, "bye" and the end
//   silent      nothing at all
//   short       "abc", then the end
//   big         100 000 bytes
//   reset       the connection broken off (a reset)
//   starttls    "ready\n"; after "STARTTLS\n", "go\n" and TLS (secure.test's certificate), then echo
//   CONNECT h:p a proxy's CONNECT: "HTTP/1.1 200" and the bytes both ways (407 without "Proxy-Authorization: Basic dXNlcjpwdw==")
// On the TLS port: "secure hello, a client certificate: <yes|no>\n", then echo.
import net from "node:net";
import tls from "node:tls";
import fs from "node:fs";

const [plainPort, tlsPort, logFile] = process.argv.slice(2);
const here = new URL(".", import.meta.url).pathname;
const cert = fs.readFileSync(here + "fixtures/tls/cert.pem"), key = fs.readFileSync(here + "fixtures/tls/key.pem");
fs.writeFileSync(logFile, "");
const log = (o) => fs.appendFileSync(logFile, JSON.stringify(o) + "\n");

function echo(s, greeting = "hello\n") {
  s.write(greeting);
  s.on("data", (d) => s.write("echo:" + d));
  s.on("end", () => { log({ ended: "by the client" }); s.end("bye"); });
}

net.createServer({ allowHalfOpen: true }, (s) => {
  let head = "";
  s.on("error", () => {});
  s.on("close", () => log({ closed: head.split("\n")[0] }));
  const first = (d) => {
    head += d.toString("latin1");
    const at = head.indexOf("\n");
    if (at < 0) return;
    s.removeListener("data", first);
    const mode = head.slice(0, at).trim();
    const rest = Buffer.from(head.slice(at + 1), "latin1");
    log({ mode: mode.split(" ")[0] });
    if (mode === "echo") { echo(s, ""); if (rest.length) s.write("echo:" + rest); return; }
    if (mode === "silent") return;
    if (mode === "short") return s.end("abc");
    if (mode === "big") return s.write(Buffer.alloc(100000, 120));
    if (mode === "reset") return s.resetAndDestroy();
    if (mode === "starttls") {
      s.write("ready\n");
      s.once("data", () => {
        s.write("go\n");
        const t = new tls.TLSSocket(s, { isServer: true, cert, key });
        t.on("error", () => {});
        echo(t, "secure\n");
      });
      return;
    }
    if (mode.startsWith("CONNECT ")) {
      const wait = () => {
        if (!head.includes("\r\n\r\n")) return s.once("data", (d) => { head += d.toString("latin1"); wait(); });
        if (!head.includes("Proxy-Authorization: Basic dXNlcjpwdw==")) return s.end("HTTP/1.1 407 Proxy Authentication Required\r\n\r\n");
        const [h, p] = mode.split(" ")[1].split(":");
        log({ proxied: `${h}:${p}` });
        const up = net.connect(+p, h, () => { s.write("HTTP/1.1 200 Connection established\r\n\r\n"); s.pipe(up); up.pipe(s); });
        up.on("error", () => s.destroy());
      };
      return wait();
    }
    s.end("what?\n");
  };
  s.on("data", first);
}).listen(+plainPort, "127.0.0.1");

tls.createServer({ cert, key, requestCert: true, rejectUnauthorized: false, ca: [cert] }, (s) => {
  s.on("error", () => {});
  echo(s, `secure hello, a client certificate: ${s.authorized ? "yes" : "no"}\n`);
}).listen(+tlsPort, "127.0.0.1");
