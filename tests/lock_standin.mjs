// A stand-in for net.pace and net.breaker (tests/all.sh real_lock): /up answers 200, /down
// 503; /_times says when each /up began, in ms after the first.
//
//   node tests/lock_standin.mjs <port>
import http from "node:http";

const [port] = process.argv.slice(2);
const times = [];
http.createServer((req, res) => {
  if (req.url === "/_times") return res.end(JSON.stringify(times.map((t) => t - times[0])));
  if (req.url.startsWith("/up")) { times.push(Date.now()); return res.end("up"); }
  res.writeHead(503);
  res.end("down");
}).listen(+port, "127.0.0.1");
