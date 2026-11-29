// The S3 extension against a stand-in store (tests/all.sh real_svc_s3) that works every
// SigV4 signature out again for itself and refuses one that differs: the program of
// tests/svc_s3/app.mote, and a browser's part played here (a PUT to a presigned address).
//
//   node tests/svc_s3.mjs <program's port> <store's port>
const [port, store] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
let seen = 0;
const lately = async () => {
  const all = await (await fetch(`http://localhost:${store}/_sent`)).json();
  const out = all.slice(seen);
  seen = all.length;
  return out;
};
const brief = (o) => (o.failed ? `failed: ${o.failed} (${o.kind})` : `${o.key} ${o.size} bytes, etag ${o.etag ? "given" : "none"}`);

say("-- put, head, get, each signed and taken");
say(`  ${brief(await post("/t/put", { key: "photos/a lamp.png", text: "PNG", type: "image/png" }))}`);
const h = (await post("/t/head", { key: "photos/a lamp.png" })).head;
say(`  head: ${h.size} bytes, ${h.type}, modified given ${h.modified > 0}`);
say(`  get: ${JSON.stringify(await post("/t/get", { key: "photos/a lamp.png" }))}`);
let r = await lately();
say(`  ${r.map((x) => `${x.method} ${x.path}`).join(" | ")}`);
say(`  signed: ${r.map((x) => x.headers.authorization.replace(/\d{8}/, "<day>").replace(/[0-9a-f]{64}$/, "<64 hex>")).join(" | ")}`);

say("-- what is not there");
say(`  get: ${JSON.stringify(await post("/t/get", { key: "photos/nothing.png" }))}`);
say(`  head: ${JSON.stringify(await post("/t/head", { key: "photos/nothing.png" }))}`);

say("-- a large file, in parts");
const big = await post("/t/put", { key: "big/film.bin", text: "0123456789", times: 1200 });
say(`  ${brief(big)}, a whole of parts ${/-3$/.test(big.etag)}`);
r = (await lately()).filter((x) => x.path.startsWith("/shop/big/"));
say(`  ${r.map((x) => `${x.method}?${x.query.replace(/uploadId=[^&]+/, "uploadId=…")}`).join(" | ")}`);
say(`  read back: ${JSON.stringify(await post("/t/get", { key: "big/film.bin" }))}`);

say("-- a list, page by page");
for (const k of ["p/1", "p/2", "p/3", "q/1"]) await post("/t/put", { key: k, text: k });
await lately();
const l = await post("/t/list", { prefix: "p/", most: 10 });
say(`  ${l.map((o) => `${o.key}:${o.size}`).join(" ")}`);
say(`  ${(await lately()).map((x) => `${x.method} ?${decodeURIComponent(x.query)}`).join(" | ")}`);
const two = await post("/t/list", { prefix: "", most: 2 });
say(`  two of them: ${two.map((o) => o.key).join(" ")}`);

say("-- a browser sends a file straight to the bucket, and fetches it");
const put = await post("/t/presign", { method: "PUT", key: "uploads/u1/cat.png", seconds: 600, type: "image/png" });
let a = await fetch(put.url, { method: "PUT", headers: { "content-type": "image/png" }, body: "meow" });
say(`  PUT with the type it was signed for: ${a.status}`);
a = await fetch(put.url, { method: "PUT", headers: { "content-type": "text/html" }, body: "<script>" });
say(`  PUT with another type: ${a.status} ${(await a.text()).match(/<Code>(\w+)<\/Code>/)[1]}`);
const getUrl = await post("/t/presign", { method: "GET", key: "uploads/u1/cat.png", seconds: 60, download: "my cat.png" });
a = await fetch(getUrl.url);
say(`  GET: ${a.status} ${JSON.stringify(await a.text())}, saved as ${a.headers.get("content-disposition")}`);
a = await fetch(getUrl.url.replace("cat.png", "dog.png"));
say(`  the same signature for another key: ${a.status} ${(await a.text()).match(/<Code>(\w+)<\/Code>/)[1]}`);
const late = await post("/t/presign", { method: "GET", key: "uploads/u1/cat.png", seconds: 1 });
await new Promise((ok) => setTimeout(ok, 2100));
a = await fetch(late.url);
say(`  after its time: ${a.status} ${(await a.text()).match(/<Message>([^<]+)<\/Message>/)[1]}`);

say("-- deleted");
say(`  ${JSON.stringify(await post("/t/delete", { key: "photos/a lamp.png" }))} ${JSON.stringify(await post("/t/head", { key: "photos/a lamp.png" }))}`);
