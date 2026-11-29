// The Replicate extension against a stand-in Replicate (tests/all.sh real_svc_replicate):
// the studio of tests/svc_replicate/app.mote, and tests/svc_standin.mjs replicate, which
// sends its webhooks, signed, back to the studio.
//
//   node tests/svc_replicate.mjs <studio's port> <stand-in's port>
const [port, standin] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const get = async (path) => (await fetch(`http://localhost:${port}${path}`)).json();
let seen = 0;
const lately = async () => {
  const all = await (await fetch(`http://localhost:${standin}/_sent`)).json();
  const out = all.slice(seen);
  seen = all.length;
  return out;
};
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const brief = (p) => (p.failed ? `failed: ${p.failed} (${p.kind})` : `${p.id} ${p.model} ${p.status}, output ${JSON.stringify(p.output)}`);

say("-- a model run in the call, by its version, waited for");
let p = await post("/t/run", { model: "acme/echo:v-echo-1", input: { prompt: "a small lamp" }, most: 30 });
say(`  ${brief(p)}`);
let r = await lately();
say(`  ${r.map((x) => `${x.method} ${x.path} prefer=${x.headers.prefer} version=${JSON.parse(x.body || "{}").version ?? "-"}`).join(" | ")}`);

say("-- one that takes a while: asked again until it ends");
p = await post("/t/run", { model: "acme/art:v-art-2", input: { prompt: "a lamp" }, most: 30 });
say(`  ${brief(p).replace(/localhost:\d+/, "<stand-in>")}`);
r = (await lately()).filter((x) => x.method !== "HOOK");
say(`  begun by ${r[0].method} ${r[0].path}, then asked again by GET ${r[1].path}: ${r.slice(1).every((x) => x.method === "GET" && x.path === r[1].path)}`);

say("-- an official model by its name; one that fails; one there is not");
p = await post("/t/predict", { model: "acme/echo", input: { prompt: "hi" }, wait: 10 });
say(`  ${brief(p)}`);
say(`  ${brief(await post("/t/run", { model: "acme/broken:v-broken-1", input: {}, most: 10 }))}`);
say(`  ${brief(await post("/t/predict", { model: "acme/nothing:v0", input: {} }))}`);
await lately();

say("-- a model's output as it streams");
say(`  ${JSON.stringify((await post("/t/stream", { prompt: "one two three" })).text)}`);
r = await lately();
say(`  ${r.map((x) => `${x.method} ${x.path}${x.headers.accept ? " accept " + x.headers.accept : ""}`).join(" | ")}`);

say("-- a run kept as a row, followed by its job and told by the webhook");
const run = await post("/t/start", { model: "acme/art:v-art-2", input: { prompt: "a chair" }, purpose: "art:u1", key: "art-u1-1" });
const twice = await post("/t/start", { model: "acme/art:v-art-2", input: { prompt: "a chair" }, purpose: "art:u1", key: "art-u1-1" });
say(`  ${run.purpose} ${run.status}; begun twice with one key: the same run ${run.id === twice.id}`);
let runs;
for (let i = 0; i < 100; i++) {
  runs = await get("/t/runs/art:u1");
  if (runs.runs[0]?.told) break;
  await wait(200);
}
say(`  ${runs.runs.map((x) => `${x.status}, told ${x.told}, ${x.seconds} s`).join(" | ")}`);
say(`  heard: ${runs.heard.join(" | ")}`);
r = await lately();
say(`  the webhook: ${r.filter((x) => x.method === "HOOK").map((x) => x.body).join(" | ")}`);

say("-- cancelled");
const slow = await post("/t/start", { model: "acme/art:v-art-2", input: { prompt: "a table" }, purpose: "art:u2", key: "art-u2-1" });
say(`  ${(await post("/t/cancel", { id: slow.id })).status}`);
await wait(300);
const after = await get("/t/runs/art:u2");
say(`  ${after.runs.map((x) => `${x.status}, told ${x.told}`).join(" | ")}; heard ${after.heard.at(-1)}`);
await lately();

say("-- a webhook not signed by Replicate's secret");
const forged = await fetch(`http://localhost:${port}/replicate/webhook`, { method: "POST", headers: { "content-type": "application/json", "webhook-id": "msg_x", "webhook-timestamp": String(Math.floor(Date.now() / 1000)), "webhook-signature": "v1,bm90IG91cnM=" }, body: JSON.stringify({ id: slow.id, status: "succeeded", output: ["http://evil.test/x.png"] }) });
say(`  ${forged.status} ${await forged.text()}`);

say("-- files in and out");
const f = await post("/t/files", { download: `http://localhost:${standin}/delivery/pred_002/out.png` });
say(`  uploaded: ${f.uploaded.replace(/localhost:\d+/, "<stand-in>")}; downloaded: ${JSON.stringify(f.downloaded)}`);
const g = await post("/t/files", { download: "http://169.254.169.254/latest/meta-data" });
say(`  another address: ${g.downloaded}`);
r = await lately();
say(`  ${r.map((x) => `${x.method} ${x.path} ${x.headers["content-type"]?.split(";")[0] ?? ""}`).join(" | ")}`);
