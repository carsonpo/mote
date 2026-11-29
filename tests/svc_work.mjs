// The notion, airtable and linear extensions against a stand-in of the three (tests/all.sh
// real_svc_work): the program of tests/svc_work/app.mote on one port, tests/svc_standin.mjs work
// on another. The run calls the program's routes under /t/, and prints what came back and what
// the stand-in was sent; the stand-in pings the program's /airtable/webhook itself, signed.
//
//   node tests/svc_work.mjs <program's port> <stand-in's port> <Linear's webhook secret>
import crypto from "node:crypto";

const [appPort, standinPort, linearSecret] = process.argv.slice(2);
const app = `http://localhost:${appPort}`;
const standin = `http://localhost:${standinPort}`;
const say = (...xs) => console.log(...xs);
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const post = async (path, body) => {
  const r = await fetch(app + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body ?? {}) });
  const t = await r.text();
  try {
    return JSON.parse(t);
  } catch {
    return t;
  }
};
let seen = 0;
const lately = async () => {
  const all = await (await fetch(standin + "/_sent")).json();
  const out = all.slice(seen);
  seen = all.length;
  return out;
};
const next = (n) => fetch(standin + "/_next", { method: "POST", body: JSON.stringify(n) });
const brief = (rs) => rs.map((r) => `${r.method} ${r.path.replace(/\/[0-9a-f]{32}\//, "/<id>/")}${r.query ? "?" + r.query : ""}`).join(", ");

say("-- Notion");
say(`  data sources of a database (by its address): ${JSON.stringify(await post("/t/notion/sources"))}`);
let s = await lately();
say(`  sent: ${brief(s)}; Notion-Version ${s[0].headers["notion-version"]}; bearer ${s[0].headers.authorization === "Bearer ntn_standin_0123456789"}`);
const doc = "# Plan\n\nWords with **bold** and [a link](https://a.test).\n\n- one\n- two\n  - deeper\n    - deepest\n\n```javascript\nlet x = 1\n```\n\n| a | b |\n| --- | --- |\n| 1 | 2 |";
const a = await post("/t/notion/create", { title: "Write the plan", status: "To do", points: 3, markdown: doc });
say(`  a row made with its content: ${a.title} / ${a.status} / ${a.points}`);
s = await lately();
say(`  sent: ${brief(s)} (the page, then its blocks, then the list under its item)`);
say(`  blocks sent with the page: ${JSON.parse(s[0].body).children?.length ?? 0} (a list nested three deep is put in after, under its item)`);
const b = await post("/t/notion/create", { title: "Ship it", status: "Done", points: 1 });
const c = await post("/t/notion/create", { title: "Tell people", status: "To do", points: 2 });
await lately();
const readBack = await post("/t/notion/read", { id: a.id });
say(`  the content read back as Markdown is the same: ${readBack === doc}${readBack === doc ? "" : "\n" + readBack}`);
s = await lately();
say(`  read in ${s.length} requests, every level down: ${s.every((r) => r.method === "GET")}`);
const all = await post("/t/notion/query", { size: 2 });
say(`  every row, two a page: ${all.map((t) => t.title).join(", ")}`);
s = await lately();
say(`  pages asked: ${s.length}; cursors ${JSON.stringify(s.map((r) => JSON.parse(r.body).start_cursor ?? null))}`);
say(`  "To do" only: ${(await post("/t/notion/query", { status: "To do" })).map((t) => t.title).join(", ")}`);
await lately();
say(`  updated: ${JSON.stringify(await post("/t/notion/update", { id: c.id, status: "Done" }))}`.replace(c.id, "<id>"));
await lately();
const long = Array.from({ length: 130 }, (_, i) => `Line ${i}`).join("\n\n");
say(`  130 paragraphs appended: ${JSON.stringify(await post("/t/notion/append", { id: b.id, markdown: long }))}`);
s = await lately();
say(`  in ${s.length} requests of ${s.map((r) => JSON.parse(r.body).children.length).join(" and ")} blocks`);
say(`  replaced: ${JSON.stringify(await post("/t/notion/replace", { id: b.id, markdown: "Only this." }))}; now ${JSON.stringify(await post("/t/notion/read", { id: b.id }))}`);
s = await lately();
say(`  (${s.filter((r) => r.method === "DELETE").length} blocks to the trash, one request each)`);
say(`  found by its title: ${JSON.stringify(await post("/t/notion/search", { words: "plan" }))}`);
say(`  trashed: ${JSON.stringify(await post("/t/notion/trash", { id: b.id }))}`);
say(`  a page not shared: ${JSON.stringify(await post("/t/notion/missing"))}`);
await next({ status: 429, headers: { "retry-after": "1" }, json: { object: "error", status: 429, code: "rate_limited", message: "You have been rate limited. Please try again in a few minutes." } });
await lately();
const t0 = Date.now();
const again = await post("/t/notion/query", { status: "Done" });
s = await lately();
say(`  a 429, waited out: ${again.map((t) => t.title).join(", ")}; asked ${s.length} times, after ${Date.now() - t0 >= 1000 ? "a second or more" : "less than a second"}`);
say(`  a token refused: ${JSON.stringify(await post("/t/notion/create", { title: "x", status: "x", points: 0, token: "ntn_someone_elses" }))}`);

say("-- Airtable");
say(`  a webhook made: ${JSON.stringify(await post("/t/air/watch", { address: `${app}/airtable/webhook` }))}`.replace(/ach_\d+/, "ach_…"));
await lately();
const rows = Array.from({ length: 23 }, (_, i) => ({ Name: `Task ${i}`, Status: i % 3 === 0 ? "Done" : "Open", Points: String(i) }));
const made = await post("/t/air/create", { rows, typecast: true });
s = (await lately()).filter((r) => r.path.startsWith("/v0/appStandin/"));
say(`  23 made: ${made.length}, in ${s.length} requests of ${s.map((r) => JSON.parse(r.body).records.length).join(", ")}; typecast ${JSON.parse(s[0].body).typecast}`);
const listed = await post("/t/air/list", { size: 10 });
s = (await lately()).filter((r) => r.path.startsWith("/v0/appStandin/"));
say(`  every record, ten a page: ${listed.length} in ${s.length} requests (offsets ${s.map((r) => (JSON.parse(r.body).offset ? "yes" : "none")).join(", ")}); the first ${JSON.stringify(listed[0]).replace(/rec_\d+/, "rec_…")}`);
const done = await post("/t/air/list", { status: "Done" });
s = (await lately()).filter((r) => r.path.startsWith("/v0/appStandin/"));
say(`  by a formula: ${done.map((t) => t.title).join(", ")}; sent ${JSON.stringify(JSON.parse(s[0].body).filterByFormula)}`);
const up = await post("/t/air/upsert", { rows: [{ Name: "Task 1", Status: "Done" }, { Name: "Task 99", Status: "Open" }] });
say(`  upserted on Name: ${up.created.length} made, ${up.updated.length} changed`);
say(`  updated: ${JSON.stringify(await post("/t/air/update", { id: made[2].id, status: "Done" })).replace(/rec_\d+/, "rec_…")}`);
say(`  deleted: ${(await post("/t/air/delete", { ids: made.slice(0, 12).map((r) => r.id) })).length}`);
s = (await lately()).filter((r) => r.path.startsWith("/v0/appStandin/"));
say(`  delete requests: ${s.filter((r) => r.method === "DELETE").map((r) => new URLSearchParams(r.query).getAll("records[]").length).join(" and ")}`);
say(`  a value of the wrong kind, typecast off: ${JSON.stringify(await post("/t/air/create", { rows: [{ Name: "x", Points: "many" }] }))}`);
say(`  a table that is not there: ${JSON.stringify(await post("/t/air/missing"))}`);
await next({ status: 429, json: { errors: [{ error: "RATE_LIMIT_REACHED", message: "Rate limit exceeded. Please try again later" }] }, headers: { "retry-after": "1" } });
await lately();
const t1 = Date.now();
const after = await post("/t/air/list", { status: "Done" });
s = (await lately()).filter((r) => r.path.startsWith("/v0/appStandin/"));
say(`  a 429, the base held and waited out: ${after.length} records; asked ${s.length} times, after ${Date.now() - t1 >= 1000 ? "a second or more" : "less than a second"}`);
// (The stand-in pinged the program after each change; the jobs read the payloads.)
let told = [];
for (let i = 0; i < 60; i++) {
  told = await post("/t/air/told");
  if (told.length >= 7) break;
  await wait(200);
}
say(`  changes told by the webhook, each once: ${told.length}`);
for (const t of told) say(`    ${t}`);
s = (await (await fetch(standin + "/_sent")).json()).filter((r) => r.path.endsWith("/payloads")).map((r) => Number(new URLSearchParams(r.query).get("cursor")));
say(`  payloads read from the cursor kept, never going back: ${s.length > 0 && s.every((c, i) => i === 0 || c >= s[i - 1])}`);
const forged = await fetch(app + "/airtable/webhook", { method: "POST", headers: { "content-type": "application/json", "x-airtable-content-mac": "hmac-sha256=00" }, body: JSON.stringify({ base: { id: "appStandin" }, webhook: { id: "ach_0001" }, timestamp: "x" }) });
say(`  a ping not signed: ${forged.status}`);

say("-- Linear");
await lately();
say(`  teams, states, who: ${JSON.stringify(await post("/t/linear/teams"))}`);
s = await lately();
say(`  sent: ${s.length} requests to ${[...new Set(s.map((r) => r.path))].join(" ")}; the key as it is: ${s.every((r) => r.headers.authorization === "lin_api_standin_0123456789")}`);
const made1 = await post("/t/linear/create", { title: "Fix the lamp", description: "It *flickers*.", priority: 2 });
say(`  made: ${JSON.stringify(made1)}`);
for (const t of ["Order bulbs", "Tell the shop", "Sweep up"]) await post("/t/linear/create", { title: t });
say(`  in a team there is not: ${JSON.stringify(await post("/t/linear/create", { team: "tmX", title: "x" }))}`);
say(`  moved: ${JSON.stringify(await post("/t/linear/update", { id: "ENG-2", state: "st3" }))}`);
say(`  open, every page: ${JSON.stringify(await post("/t/linear/open"))}`);
const p1 = await post("/t/linear/page", { size: 3 });
const p2 = await post("/t/linear/page", { size: 3, cursor: p1.next });
say(`  three a page: ${JSON.stringify(p1.ids)} then ${JSON.stringify(p2.ids)} (next ${JSON.stringify(p2.next)})`);
say(`  a comment, and the issue's comments: ${JSON.stringify(await post("/t/linear/comment", { id: "ENG-1", body: "On **it**" }))}`);
say(`  an issue that is not there: ${JSON.stringify(await post("/t/linear/missing"))}`);
say(`  another key: ${JSON.stringify(await post("/t/linear/someone"))}`);
await next({ status: 400, headers: { "x-ratelimit-requests-reset": String(Date.now() + 1000) }, json: { errors: [{ message: "Rate limit exceeded", extensions: { code: "RATELIMITED" } }] } });
await lately();
const t2 = Date.now();
const late = await post("/t/linear/teams");
s = await lately();
say(`  a spent limit, waited out until it reset: ${JSON.stringify(late.teams)}; asked ${s.length} times (three questions, the first twice), after ${Date.now() - t2 >= 900 ? "a second or so" : "less than a second"}`);
const delivery = (when, id, more) => {
  const body = JSON.stringify({ action: "update", type: "Issue", data: { id: "iss2", identifier: "ENG-2", title: "Order bulbs", state: { id: "st3", name: "Done", type: "completed" }, team: { id: "tm1", key: "ENG" }, priority: 0, ...more }, updatedFrom: { stateId: "st1" }, url: "https://linear.app/standin/issue/ENG-2", createdAt: new Date(when).toISOString(), webhookTimestamp: when, webhookId: "wh1" });
  return { body, sig: crypto.createHmac("sha256", linearSecret).update(body).digest("hex"), id };
};
const send = async (d, sig) => (await fetch(app + "/linear/webhook", { method: "POST", headers: { "content-type": "application/json", "linear-signature": sig ?? d.sig, "linear-delivery": d.id, "linear-event": "Issue" }, body: d.body })).status;
const d1 = delivery(Date.now(), "dlv-1");
say(`  a delivery: ${await send(d1)}; again: ${await send(d1)}; unsigned: ${await send(delivery(Date.now(), "dlv-2"), "00")}; two minutes old: ${await send(delivery(Date.now() - 120000, "dlv-3"))}`);
let heard = [];
for (let i = 0; i < 50; i++) {
  heard = await post("/t/linear/heard");
  if (heard.length >= 1) break;
  await wait(200);
}
await wait(400);
say(`  heard, once: ${JSON.stringify(await post("/t/linear/heard"))}`);
say(`-- requests sooner than each service's rate allows: ${JSON.stringify(await (await fetch(standin + "/_work/soon")).json())}`);
