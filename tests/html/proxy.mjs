// The test's picture proxy (tests/html.real.mjs, images "proxy"): every picture it is asked for
// is the same grey 2×2 GIF. `node tests/html/proxy.mjs PORT`
import { createServer } from "node:http";
const gif = Buffer.from("R0lGODlhAgACAIAAAICAgP///yH5BAAAAAAALAAAAAACAAIAAAIChF8AOw==", "base64");
createServer((req, res) => {
  res.writeHead(req.url.startsWith("/proxy?u=") ? 200 : 404, { "content-type": "image/gif", "cache-control": "no-store" });
  res.end(gif);
}).listen(Number(process.argv[2]), "127.0.0.1");
