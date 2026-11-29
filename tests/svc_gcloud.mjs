// The gcloud extension against a stand-in of Google's APIs (tests/all.sh real_svc_gcloud)
// that checks the service account's assertion, every access token and every V4 signature
// for itself: the program of tests/svc_gcloud/app.mote, and a browser's part played here.
//
//   node tests/svc_gcloud.mjs <program's port> <stand-in's port>
const [port, standin] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body ?? {}) })).json();
let seen = 0;
const lately = async () => {
  const all = await (await fetch(`http://localhost:${standin}/_sent`)).json();
  const out = all.slice(seen);
  seen = all.length;
  return out;
};
const brief = (o) => (o.failed ? `failed: ${o.failed} (${o.kind})` : `${o.key} ${o.size} bytes, generation ${o.generation ? "given" : "none"}`);
const tokenOf = (x) => (x.headers.authorization ?? "").replace(/ya29\.standin-\d+/, "ya29.<token>");

say("-- the service account's token, asked once and kept");
say(`  ${brief(await post("/t/put", { key: "photos/a lamp.png", text: "PNG", type: "image/png" }))}`);
let r = await lately();
say(`  ${r.map((x) => `${x.method} ${x.path}`).join(" | ")}`);
say(`  then: ${tokenOf(r[1])}`);
const h = (await post("/t/head", { key: "photos/a lamp.png" })).head;
say(`  head: ${h.size} bytes, ${h.type}`);
say(`  get: ${JSON.stringify(await post("/t/get", { key: "photos/a lamp.png" }))}`);
r = await lately();
say(`  no new token: ${!r.some((x) => x.path === "/token")}`);

say("-- what is not there");
say(`  get: ${JSON.stringify(await post("/t/get", { key: "photos/nothing.png" }))}`);
say(`  head: ${JSON.stringify(await post("/t/head", { key: "photos/nothing.png" }))}`);

say("-- a large file, resumably, in pieces of 256 KiB");
const big = await post("/t/put", { key: "big/film.bin", text: "0123456789", times: 60000 });
say(`  ${brief(big)}`);
r = (await lately()).filter((x) => x.path.startsWith("/upload/"));
say(`  ${r.map((x) => `${x.method} ${x.path.replace(/session-\d+/, "session")}${x.headers["content-range"] ? ` ${x.headers["content-range"]}` : ""}`).join(" | ")}`);
say(`  read back: ${JSON.stringify(await post("/t/get", { key: "big/film.bin" }))}`);

say("-- a list, page by page");
for (const k of ["p/1", "p/2", "p/3", "q/1"]) await post("/t/put", { key: k, text: k });
await lately();
const l = await post("/t/list", { prefix: "p/", most: 10 });
say(`  ${l.map((o) => `${o.key}:${o.size}`).join(" ")}`);
say(`  ${(await lately()).map((x) => `${x.method} ?${decodeURIComponent(x.query)}`).join(" | ")}`);
say(`  deleted: ${JSON.stringify(await post("/t/delete", { key: "q/1" }))} ${JSON.stringify(await post("/t/head", { key: "q/1" }))}`);

say("-- a browser sends a file straight to the bucket by a V4 signed address, and fetches it");
const put = await post("/t/sign", { method: "PUT", key: "uploads/u1/cat.png", seconds: 600, type: "image/png" });
let a = await fetch(put.url, { method: "PUT", headers: { "content-type": "image/png" }, body: "meow" });
say(`  PUT with the type it was signed for: ${a.status}`);
a = await fetch(put.url, { method: "PUT", headers: { "content-type": "text/html" }, body: "<script>" });
say(`  PUT with another type: ${a.status} ${(await a.text()).match(/<Code>(\w+)<\/Code>/)[1]}`);
const getUrl = await post("/t/sign", { method: "GET", key: "uploads/u1/cat.png", seconds: 60, download: "my cat.png" });
a = await fetch(getUrl.url);
say(`  GET: ${a.status} ${JSON.stringify(await a.text())}, saved as ${a.headers.get("content-disposition")}`);
a = await fetch(getUrl.url.replace("cat.png", "dog.png"));
say(`  the same signature for another key: ${a.status} ${(await a.text()).match(/<Code>(\w+)<\/Code>/)[1]}`);
const late = await post("/t/sign", { method: "GET", key: "uploads/u1/cat.png", seconds: 1 });
await new Promise((ok) => setTimeout(ok, 2100));
a = await fetch(late.url);
say(`  after its time: ${a.status} ${(await a.text()).match(/<Code>(\w+)<\/Code>/)[1]}`);
await lately();

say("-- Sheets: records appended, and read back by the header row");
say(`  ${JSON.stringify(await post("/t/sheets"))}`);
r = await lately();
say(`  ${r.map((x) => `${x.method} ${decodeURIComponent(x.path)}`).join(" | ")}`);

say("-- Drive: uploaded in one request, shared, listed, downloaded");
say(`  ${JSON.stringify(await post("/t/drive"))}`);
await lately();

say("-- Calendar: an event made and listed, busy, a channel watched and Google's post checked");
say(`  ${JSON.stringify(await post("/t/calendar", { address: `http://localhost:${port}/gcloud/calendar/notify` }))}`);
say(`  Google posts to the channel: ${JSON.stringify(await (await fetch(`http://localhost:${standin}/_calendar/ping`, { method: "POST" })).json())}`);
await lately();

say("-- Gmail behind mailSend, as GMAIL_SENDER (domain-wide delegation), and read back");
say(`  ${JSON.stringify(await post("/t/mail"))}`);
r = await lately();
const assertion = r.find((x) => x.path === "/token" && x.body.includes("assertion="));
if (assertion) {
  const claims = JSON.parse(Buffer.from(decodeURIComponent(assertion.body.split("assertion=")[1]).split(".")[1], "base64url"));
  say(`  its assertion acts as ${claims.sub}, for ${claims.scope.split("/").pop()}`);
}

say("-- pushes: FCM for the apps, APNs over HTTP/2, a token that is gone forgotten");
say(`  ${JSON.stringify(await post("/t/push"))}`);
r = await lately();
const apns = r.find((x) => x.headers.http2 === "yes");
say(`  APNs was asked over HTTP/2: ${!!apns}, ${apns?.headers["apns-push-type"]}, topic ${apns?.headers["apns-topic"]}`);

say("-- Pub/Sub: published, pulled and acknowledged; a push checked as Google's");
say(`  ${JSON.stringify(await post("/t/pubsub"))}`);
const audience = `http://localhost:${port}/gcloud/pubsub/push`;
say(`  Google's push: ${JSON.stringify(await (await fetch(`http://localhost:${standin}/_pubsub/push`, { method: "POST", body: JSON.stringify({ audience }) })).json())}`);
say(`  a push signed by another key: ${JSON.stringify(await (await fetch(`http://localhost:${standin}/_pubsub/push`, { method: "POST", body: JSON.stringify({ audience, forged: true }) })).json())}`);
say(`  heard: ${JSON.stringify(await post("/t/heard"))}`);
await lately();

say("-- BigQuery: a query waited for and read in two pages; rows streamed in");
say(`  ${JSON.stringify(await post("/t/bigquery"))}`);
r = await lately();
say(`  ${r.map((x) => `${x.method} ${x.path.replace("/bigquery/v2/projects/proj", "")}`).join(" | ")}`);

say("-- Gemini on Vertex behind the ai extension: a turn, and one streamed");
say(`  ${JSON.stringify(await post("/t/ai", { text: "What is the weather in Oslo?" }))}`);
say(`  ${JSON.stringify(await post("/t/ai", { text: "hello there", stream: true }))}`);
r = await lately();
say(`  ${r.filter((x) => x.path.includes("/models/")).map((x) => `${x.method} ${x.path.split("/models/")[1]}${x.query ? `?${x.query}` : ""}`).join(" | ")}`);
say(`  a token of its own scope asked for: ${r.some((x) => x.path === "/token")}`);
