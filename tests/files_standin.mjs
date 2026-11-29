// A stand-in file service for net.send to and from files (tests/all.sh real_netfiles):
//   GET /file/big      256 MB made as it is sent (byte i is (i * 31 + 7) & 255), in ranges
//   GET /file/broken   the same 4 MB, but the first answer breaks off halfway
//   GET /file/cut      1 MB that always breaks off halfway
//   GET /file/small    1000 bytes
//   GET /file/slow     2 MB in 32 pieces, 40 ms apart
//   PUT /upload        what was sent: its length, its SHA-256, and the x-part header
//   GET /_seen         the range headers it was asked with
//
//   node tests/files_standin.mjs <port>
import http from "node:http";
import crypto from "node:crypto";

const [port] = process.argv.slice(2);
const sizes = { big: 256 * 1024 * 1024, broken: 4 * 1024 * 1024, small: 1000, slow: 2 * 1024 * 1024, cut: 1024 * 1024 };
const byte = (i) => (i * 31 + 7) & 255;
const seen = [];
let brokenOnce = false;

// (The bytes repeat every 256: one run of them, long enough for any piece, is cut from.)
const run = Buffer.alloc(65536 + 256);
for (let i = 0; i < run.length; i++) run[i] = byte(i);
const piece = (from, to) => run.subarray(from % 256, from % 256 + (to - from));

http.createServer((req, res) => {
  const url = new URL(req.url, "http://x");
  if (req.method === "GET" && url.pathname === "/_seen") return res.end(JSON.stringify(seen));
  if (req.method === "PUT" && url.pathname === "/upload") {
    const hash = crypto.createHash("sha256");
    let length = 0;
    req.on("data", (c) => { hash.update(c); length += c.length; });
    req.on("end", () => res.end(JSON.stringify({ length, sha: hash.digest("hex").slice(0, 16), part: req.headers["x-part"] ?? "", type: req.headers["content-type"] ?? "" })));
    return;
  }
  const name = url.pathname.slice("/file/".length);
  const size = sizes[name];
  if (!size) { res.writeHead(404); return res.end("no such file"); }
  const range = req.headers.range;
  seen.push(`${name} ${range ?? "whole"}`);
  let from = 0;
  if (range) {
    from = +/bytes=(\d+)-/.exec(range)[1];
    if (from >= size) { res.writeHead(416, { "content-range": `bytes */${size}` }); return res.end(); }
    res.writeHead(206, { "content-range": `bytes ${from}-${size - 1}/${size}`, "content-length": size - from, connection: "close" });
  } else {
    res.writeHead(200, { "content-length": size, "content-type": "application/octet-stream", connection: "close" });
  }
  // (The broken one, asked whole the first time, stops halfway and the line is cut.)
  const stop = name === "cut" ? size / 2 : name === "broken" && !range && !brokenOnce ? (brokenOnce = true, size / 2) : size;
  let at = from;
  if (name === "slow") {
    const tick = setInterval(() => {
      const end = Math.min(size, at + 65536);
      res.write(piece(at, end));
      at = end;
      if (at >= size) { clearInterval(tick); res.end(); }
    }, 40);
    return;
  }
  const step = () => {
    while (at < stop) {
      const end = Math.min(stop, at + 65536);
      const ok = res.write(piece(at, end));
      at = end;
      if (!ok) return res.once("drain", step);
    }
    if (stop < size) return res.destroy();
    res.end();
  };
  step();
}).listen(+port, "127.0.0.1");
