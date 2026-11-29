// The built app of tests/static_serve/app.mote, as its own back end serves it: what may
// be kept and what is asked for again, gzip, a part of a file, and what `mote build`
// wrote for whoever runs it (which nobody is served).
//
//   node static_serve.real.mjs <the built folder>
import { readFileSync, readdirSync, existsSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import http from "node:http";

const [dist] = process.argv.slice(2);
const port = 5953;
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
// (node's own http: fetch would unzip the body and hide the headers that say so.)
const get = (path, headers = {}, method = "GET") =>
  new Promise((ok) => {
    const req = http.request({ port, path, method, headers }, (r) => {
      const parts = [];
      r.on("data", (d) => parts.push(d));
      r.on("end", () => ok({ status: r.statusCode, headers: r.headers, body: Buffer.concat(parts) }));
    });
    req.end();
  });
const heads = (r, names) => names.map((n) => `${n}: ${r.headers[n] ?? "-"}`).join(" | ");
const asset = "assets/" + readdirSync(`${dist}/assets`).find((n) => n.endsWith(".svg"));
const same = (a, b) => Buffer.compare(a, b) == 0;

console.log("-- what may be kept, and what is asked for again");
say("the asset's name carries its hash", asset.replace(/\.[0-9a-f]{8}\./, ".<8 hex>."));
for (const path of ["/", "/index.html", "/" + asset, "/notes.txt", "/tiny.txt", "/sw.js", "/manifest.webmanifest", "/icon-192.png", "/an/address/in/the/app"]) {
  const r = await get(path);
  say(path.replace(/\.[0-9a-f]{8}\./, ".<8 hex>."), `${r.status} | ${heads(r, ["cache-control", "content-type", "x-content-type-options"])} | etag: ${r.headers.etag ? "yes" : "-"}`);
}

console.log("-- the page's tag");
const page = await get("/");
const tag = page.headers.etag;
say("its shape", tag.replace(/[0-9a-f]{20}/, "<20 hex>"));
for (const [what, value] of [["the tag", tag], ["a weak one", "W/" + tag], ["among others", `"other", ${tag}`], ["another tag", '"0000"'], ["*", "*"]]) {
  const r = await get("/", { "if-none-match": value });
  say(`if-none-match: ${what}`, `${r.status}, ${r.body.length ? "the page" : "no body"}, cache-control: ${r.headers["cache-control"]}`);
}
say("an address in the app has the same tag", (await get("/some/where")).headers.etag == tag);

console.log("-- gzip");
say("what the build wrote a .gz beside", readdirSync(dist, { recursive: true }).map(String).filter((n) => n.endsWith(".gz")).map((n) => n.replace(/\.[0-9a-f]{8}\./, ".<8 hex>.")).sort());
for (const path of ["/", "/notes.txt", "/" + asset, "/tiny.txt"]) {
  const plain = await get(path);
  const zipped = await get(path, { "accept-encoding": "gzip, deflate, br" });
  const is = zipped.headers["content-encoding"] == "gzip";
  const whole = readFileSync(dist + (path == "/" ? "/index.html" : path));
  // (The page is the file with what a shared link shows made whole for the address it was asked
  // at, runtime/server/share.mote: that taken out again, it is the file.)
  const built = (b) => path != "/" ? b : Buffer.from(b.toString().replace("<html data-paths", "<html").replace(/<meta property="og:(url|image|image:width|image:height)" content="[^"]*">|<link rel=canonical href="[^"]*">|<meta name="twitter:image" content="[^"]*">/g, ""));
  if (path == "/") say("/: written in by the back end", [...plain.body.toString().matchAll(/(og:url|og:image|canonical|twitter:image)"? (?:content|href)="([^"]*)"/g)].map((m) => `${m[1]} ${m[2]}`).join(", "));
  say(
    path.replace(/\.[0-9a-f]{8}\./, ".<8 hex>."),
    `${is ? "gzip" : "as it is"}, vary: ${zipped.headers.vary ?? "-"}, content-type: ${zipped.headers["content-type"]}, smaller: ${zipped.body.length < plain.body.length}, the same bytes once unzipped: ${same(built(is ? gunzipSync(zipped.body) : zipped.body), whole)}, and without accept-encoding the file itself: ${same(built(plain.body), whole) && !plain.headers["content-encoding"]}`,
  );
}
say("accept-encoding: gzip;q=0", (await get("/notes.txt", { "accept-encoding": "gzip;q=0, identity" })).headers["content-encoding"] ?? "as it is");
say("accept-encoding: br", (await get("/notes.txt", { "accept-encoding": "br" })).headers["content-encoding"] ?? "as it is");
say("the .gz itself is no secret, and is not what a path without it gets", (await get("/notes.txt.gz")).status);

console.log("-- a part of a file");
const big = readFileSync(`${dist}/big.bin`);
for (const range of ["bytes=100-199", "bytes=1499990-", "bytes=-10", "bytes=2000000-", "lines=1-2"]) {
  const r = await get("/big.bin", { range, "accept-encoding": "gzip" });
  const [, from, to] = /bytes (\d+)-(\d+)/.exec(r.headers["content-range"] ?? "") ?? [];
  say(range, `${r.status} | ${heads(r, ["content-range", "content-length", "content-encoding"])} | ${r.status == 206 ? "those bytes of the file: " + same(r.body, big.subarray(+from, +to + 1)) : r.status == 200 ? "the whole file: " + same(r.body, big) : "no body: " + !r.body.length}`);
}
const part = await get("/notes.txt", { range: "bytes=0-9", "accept-encoding": "gzip" });
say("a part of a file that has a .gz is of the file itself", `${part.status} ${JSON.stringify(String(part.body))} content-encoding: ${part.headers["content-encoding"] ?? "-"}`);

console.log("-- what the build wrote for whoever runs it");
const dockerfile = readFileSync(`${dist}/Dockerfile`, "utf8");
const lines = (text) => text.split("\n").filter((l) => l && !l.startsWith("#"));
for (const l of lines(dockerfile)) console.log("  " + (l.startsWith("HEALTHCHECK") ? l.slice(0, 64) + "…" : l));
say("the image is a version, not `latest`", /^FROM oven\/bun:\d+\.\d+\.\d+/m.test(dockerfile));
const example = readFileSync(`${dist}/.env.example`, "utf8");
console.log(example.split("\n").slice(4).map((l) => ("  " + l).trimEnd()).join("\n").trimEnd());
say("settings the program does not use are not listed", !/MOTE_TURN|MOTE_MAX_FILE|MOTE_ACCOUNTS|MOTE_NET_TIMEOUT/.test(example));

console.log("-- neither is served, nor anything else that begins with a dot");
for (const path of ["/Dockerfile", "/.env.example", "/.env", "/.git/config", "/assets/.hidden", "/%2eenv.example", "/Dockerfile.gz", "/server/main.js", "/.well-known/nothing.txt", "/.well-known/security"]) {
  const r = await get(path);
  say(path, `${r.status}${r.status == 200 ? " " + (String(r.body).includes("<!doctype html>") || String(r.body).includes("<html") ? "(the page: an address in the app)" : "LEAKED: " + String(r.body).slice(0, 40)) : ""}`);
}
say("(a .env the developer left there is on the disk)", existsSync(`${dist}/.env`));
say("the settings it reads are used", (await (await fetch(`http://localhost:${port}/rpc/hello`, { method: "POST", body: '["ada"]' })).json()).v);
