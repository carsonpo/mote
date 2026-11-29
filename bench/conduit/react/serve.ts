// The React build, served as a static host serves one: each file compressed ahead (brotli, else gzip, by
// Accept-Encoding), the hashed files under /assets kept for a year, and index.html for any path that is no file.
//   bun serve.ts <dist> [--port 6103]
import { brotliCompressSync, gzipSync, constants } from "node:zlib";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, extname } from "node:path";

const dist = process.argv[2] ?? "dist";
const port = +(process.argv[process.argv.indexOf("--port") + 1] || 6103);
const types: Record<string, string> = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml", ".json": "application/json", ".map": "application/json" };
type Kept = { raw: Uint8Array; br?: Uint8Array; gz?: Uint8Array; type: string };
const files = new Map<string, Kept>();
const walk = (dir: string, at = "") => {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) { walk(path, `${at}/${name}`); continue; }
    const raw = readFileSync(path), type = types[extname(name)] ?? "application/octet-stream";
    const text = raw.length >= 1024 && /text|javascript|json|svg/.test(type);
    files.set(`${at}/${name}`, { raw, type,
      br: text ? brotliCompressSync(raw, { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }) : undefined,
      gz: text ? gzipSync(raw, { level: 9 }) : undefined });
  }
};
walk(dist);

Bun.serve({
  port, hostname: "127.0.0.1",
  fetch(req) {
    const path = decodeURIComponent(new URL(req.url).pathname);
    const hit = files.get(path);
    if (!hit && extname(path)) return new Response("not found", { status: 404 });
    const file = hit ?? files.get("/index.html")!;
    const accept = req.headers.get("accept-encoding") ?? "";
    const headers: Record<string, string> = { "content-type": file.type, vary: "accept-encoding",
      "cache-control": path.startsWith("/assets/") ? "public, max-age=31536000, immutable" : "no-cache" };
    let body = file.raw;
    if (file.br && /\bbr\b/.test(accept)) { body = file.br; headers["content-encoding"] = "br"; }
    else if (file.gz && /\bgzip\b/.test(accept)) { body = file.gz; headers["content-encoding"] = "gzip"; }
    return new Response(body, { headers });
  },
});
console.log(`conduit react on http://127.0.0.1:${port}`);
