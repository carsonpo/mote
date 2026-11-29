// Another machine, for tests/tools.real.mjs: a small HTTP server that refuses
// (429 with `retry-after`), answers in JSON, says back what it was sent, is
// late, and sends a body in slow pieces: plain text, and server-sent events
// cut in awkward places.
import { createServer } from "node:http";

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const body = async (req) => {
  let all = "";
  for await (const piece of req) all += piece;
  return all;
};

// The events, as they go out: each string is one write, with a pause after it.
const pieces = [
  ": a comment, and nothing else\n\n",
  'event: start\ndata: {"a":1}\n\n',
  "data: line one\nda",
  "ta: line two\n\n",
  "event: delta\r\ndata: ends in a carriage return\r",
  "\n\r\n",
  "id: 7\ndata:no space after the colon\n\nevent: delta\ndata: two events\n\nevent: delta\ndata: in one piece\n\n",
  "event: stop\ndata: no blank line after this one",
];

export const upstream = (port) =>
  new Promise((ready) => {
    const server = createServer(async (req, res) => {
      const path = new URL(req.url, "http://x").pathname;
      if (path == "/limited") {
        res.writeHead(429, { "content-type": "text/plain", "Retry-After": "7" });
        return res.end("slow down");
      }
      if (path == "/json") {
        res.writeHead(200, { "content-type": "application/json" });
        return res.end('{"n":5}');
      }
      if (path == "/echo") {
        const text = await body(req);
        let sent = text;
        try { sent = JSON.parse(text); } catch {}
        res.writeHead(200, { "content-type": "application/json" });
        return res.end(JSON.stringify({ method: req.method, key: req.headers.authorization ?? "none", type: req.headers["content-type"] ?? "none", body: sent }));
      }
      if (path == "/bytes") {
        res.writeHead(200, { "content-type": "application/octet-stream" });
        return res.end(Buffer.from([7, 0, 255, 1]));
      }
      if (path == "/late") {
        await sleep(1500);
        res.writeHead(200);
        return res.end("at last");
      }
      if (path == "/pieces") {
        res.writeHead(200, { "content-type": "text/plain" });
        for (const piece of ["alpha ", "beta ", "gamma"]) {
          res.write(piece);
          await sleep(300);
        }
        return res.end();
      }
      if (path == "/events") {
        await body(req);
        res.writeHead(200, { "content-type": "text/event-stream" });
        for (const piece of pieces) {
          if (res.destroyed) return;
          res.write(piece);
          await sleep(150);
        }
        return res.end();
      }
      res.writeHead(404);
      res.end("no such thing");
    });
    server.listen(port, () => ready(server));
  });
