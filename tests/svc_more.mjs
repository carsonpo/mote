// The twilio, alert, sentry and captcha extensions against one stand-in of their services
// (tests/all.sh real_svc_more): the shop of tests/svc_more/app.mote, tests/svc_standin.mjs more.
//
//   node tests/svc_more.mjs <shop's port> <stand-in's port>
const [port, standin] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const get = async (path) => (await fetch(`http://localhost:${port}${path}`)).json();
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
let seen = 0;
const lately = async () => {
  const all = await (await fetch(`http://localhost:${standin}/_sent`)).json();
  const out = all.slice(seen);
  seen = all.length;
  return out;
};
const brief = (x) => (typeof x.failed === "string" ? `failed: ${x.failed} (${x.kind})` : JSON.stringify(x));

say("-- Twilio: a text, and how it went, signed");
say(`  ${brief(await post("/t/sms", { to: "+1 555 123 4567", body: "Your table is ready." }))}`);
await wait(400);
say(`  heard: ${(await get("/t/heard")).join(" | ")}`);
let r = await lately();
say(`  ${r.map((x) => (x.method === "CALLBACK" ? `the callbacks: ${x.body}` : `${x.method} ${x.path} ${JSON.stringify(Object.fromEntries(new URLSearchParams(x.body)))}`)).join("\n  ")}`);
say(`  ${brief(await post("/t/sms", { to: "+15550000000", body: "x" }))}`);
say(`  ${brief(await post("/t/sms", { to: "12345", body: "x" }))}`);
await wait(300);
await lately();

say("-- Twilio Verify");
say(`  ${brief(await post("/t/verify", { to: "+15551234567" }))}`);
say(`  a wrong code: ${(await post("/t/check", { to: "+15551234567", code: "000000" })).right}; the right one: ${(await post("/t/check", { to: "+15551234567", code: "424242" })).right}; again: ${(await post("/t/check", { to: "+15551234567", code: "424242" })).right}`);
await lately();

say("-- an alert to Slack and Discord (busy once)");
say(`  ${brief(await post("/t/alert", { text: "Stock is low: lamps @everyone", level: "warn" }))}`);
r = await lately();
say(`  ${r.map((x) => `${x.method} ${x.path.replace(/\/[^/]+$/, "/…")} ${x.body}`).join("\n  ")}`);

say("-- a fault: to Sentry, and to the team's chat once");
for (let i = 0; i < 2; i++) await fetch(`http://localhost:${port}/t/break`);
await wait(600);
r = await lately();
const sentry = r.filter((x) => x.path.endsWith("/envelope/"));
const event = JSON.parse(sentry[0].body.split("\n")[2]);
say(`  sentry events: ${sentry.length}; ${event.level} "${event.exception.values[0].value}" in ${event.transaction}, frames ${event.exception.values[0].stacktrace.frames.map((f) => `${f.function}@${f.filename}:${f.lineno}`).join(" < ")}, release ${event.release}, call id given ${event.extra.call_id.length === 24}`);
const chats = r.filter((x) => !x.path.endsWith("/envelope/"));
say(`  alerts for two faults: ${chats.filter((x) => x.path.startsWith("/services/")).length} to Slack, ${chats.filter((x) => x.path.startsWith("/api/webhooks/")).length} to Discord: ${chats.slice(0, 1).map((x) => JSON.parse(x.body).text ?? JSON.parse(x.body).content).map((t) => t.replace(/\[[0-9a-f]{24}\]/, "[<id>]")).join(" | ")}`);

say("-- Turnstile");
for (const token of ["good", "spent", "elsewhere", ""]) say(`  ${JSON.stringify(token)}: ${brief(await post("/t/captcha", { token }))}`);
r = await lately();
say(`  asked ${r.length} times, each with an idempotency key ${r.every((x) => new URLSearchParams(x.body).get("idempotency_key")?.length > 10)}`);
