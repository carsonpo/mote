// The slack and discord extensions against a stand-in of both (tests/all.sh real_svc_chat): the
// program of tests/svc_chat/app.mote on one port, tests/svc_standin.mjs chat on another. The
// run posts to the program's /slack/… and /discord/… routes as Slack and Discord would, signed
// (Slack with the signing secret, Discord with RFC 8032's first test key, whose public half is
// the program's DISCORD_PUBLIC_KEY), and prints what was answered and what the stand-in was sent
// after (the work done in jobs).
//
//   node tests/svc_chat.mjs <program's port> <stand-in's port> <slack signing secret>
import crypto from "node:crypto";

const [appPort, standinPort, signing] = process.argv.slice(2);
const app = `http://localhost:${appPort}`;
const standin = `http://localhost:${standinPort}`;
const say = (...xs) => console.log(...xs);
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const form = (text) => Object.fromEntries(new URLSearchParams(text));
const post = async (path, body) => (await fetch(app + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body ?? {}) })).json();

let seen = 0;
const lately = async () => {
  const all = await (await fetch(standin + "/_sent")).json();
  const out = all.slice(seen);
  seen = all.length;
  return out;
};
// What the stand-in was sent, once `n` requests have come (the jobs run within a second or so).
const after = async (n) => {
  let all = [];
  for (let i = 0; i < 50; i++) {
    all = await (await fetch(standin + "/_sent")).json();
    if (all.length - seen >= n) break;
    await wait(100);
  }
  await wait(150);
  return lately();
};

// ---- Slack, as Slack sends

const now = () => Math.floor(Date.now() / 1000);
const slackSign = (ts, body) => "v0=" + crypto.createHmac("sha256", signing).update(`v0:${ts}:${body}`).digest("hex");
const slack = async (path, body, { ts = now(), sig, type = "application/json" } = {}) => {
  const r = await fetch(app + path, { method: "POST", headers: { "content-type": type, "x-slack-request-timestamp": String(ts), "x-slack-signature": sig ?? slackSign(ts, body) }, body });
  const text = await r.text();
  return `${r.status}${text ? " " + text : ""}`;
};
const slackForm = (fields) => new URLSearchParams(fields).toString();
const interact = (payload) => slack("/slack/interactivity", slackForm({ payload: JSON.stringify(payload) }), { type: "application/x-www-form-urlencoded" });

say("-- Slack: the signature, first");
say(`  url_verification: ${await slack("/slack/events", JSON.stringify({ type: "url_verification", challenge: "3eZbrw1aBm2rZgRNFdxV2595E9CY3gmdALWMmHkvFXO7tYXAYM8P", token: "x" }))}`);
const body = JSON.stringify({ type: "event_callback", event_id: "Ev01", event: { type: "app_mention" } });
say(`  unsigned: ${await slack("/slack/events", body, { sig: "" })}`);
say(`  signed by someone else: ${await slack("/slack/events", body, { sig: "v0=" + crypto.createHmac("sha256", "not-the-secret").update(`v0:${now()}:${body}`).digest("hex") })}`);
const old = now() - 600;
say(`  ten minutes old: ${await slack("/slack/events", body, { ts: old, sig: slackSign(old, body) })}`);
say(`  the stand-in was sent: ${(await after(0)).length}`);

say("-- Slack: an event, sent twice (as Slack does when the answer is slow), done once");
const mention = JSON.stringify({ type: "event_callback", team_id: "T1", event_id: "Ev02", event_time: 1700000000, event: { type: "app_mention", user: "U1", text: "<@U3> ship it", ts: "1700000000.000050", channel: "C1" } });
say(`  first: ${await slack("/slack/events", mention)}; again: ${await slack("/slack/events", mention)}`);
let r = await after(1);
say(`  then: ${r.map((x) => `${x.path} channel=${form(x.body).channel} thread_ts=${form(x.body).thread_ts} text=${JSON.stringify(form(x.body).text)}`).join(" | ")}`);

say("-- Slack: a slash command, answered at once and replied to in a job");
const cmd = (command, text) => slackForm({ token: "x", team_id: "T1", channel_id: "C1", channel_name: "ops", user_id: "U1", user_name: "ada", command, text, response_url: `${standin}/slack/respond/${command.slice(1)}`, trigger_id: "trig.1" });
say(`  /ticket: ${await slack("/slack/commands", cmd("/ticket", "printer on fire"), { type: "application/x-www-form-urlencoded" })}`);
r = await after(1);
for (const x of r) {
  const b = JSON.parse(x.body);
  say(`  then: ${x.path}: ${b.response_type}, ${JSON.stringify(b.text)}, blocks ${b.blocks.map((k) => k.type).join(",")}, a button ${b.blocks[1].elements[0].action_id}=${b.blocks[1].elements[0].value}`);
}
say(`  /form: ${await slack("/slack/commands", cmd("/form", ""), { type: "application/x-www-form-urlencoded" })}`);
r = await after(1);
for (const x of r) say(`  in the answer: ${x.path} trigger_id=${form(x.body).trigger_id} view=${JSON.parse(form(x.body).view).callback_id}`);
await wait(500);
say(`  then, from its job: ${(await lately()).length} requests (the command said nothing more)`);

say("-- Slack: a button pressed, the reply in the place of the message");
say(`  ${await interact({ type: "block_actions", user: { id: "U2" }, team: { id: "T1" }, channel: { id: "C1" }, trigger_id: "trig.2", response_url: `${standin}/slack/respond/button`, container: { message_ts: "1700000002.000100" }, actions: [{ action_id: "close", block_id: "ticket", value: "T-1", type: "button" }] })}`);
r = await after(1);
for (const x of r) { const b = JSON.parse(x.body); say(`  then: ${x.path}: replace_original ${b.replace_original}, ${JSON.stringify(b.text)}`); }

say("-- Slack: a modal submitted: its errors in the answer, else done in a job");
const submit = (title) => interact({ type: "view_submission", user: { id: "U1" }, team: { id: "T1" }, view: { id: "V0001", hash: "h-1", callback_id: "ticket", private_metadata: "", state: { values: { title: { title: { type: "plain_text_input", value: title } } } } } });
say(`  empty: ${await submit(" ")}`);
say(`  said: ${await submit("The printer is on fire")}`);
r = await after(1);
say(`  then: ${r.map((x) => `${x.path} ${JSON.stringify(form(x.body).text)}`).join(" | ")}`);

say("-- Slack: the Web API, from the program");
const up = await post("/t/slack/upload");
r = await lately();
say(`  a file: ${up.id} "${up.title}" ${up.url}`);
say(`  in three steps: ${r.map((x) => x.path.replace(/\/F\d+$/, "/<id>")).join(" → ")}; the bytes without the token: ${r[1].headers.authorization === undefined}`);
say(`  people, page by page: ${(await post("/t/slack/users")).join(" ")}`);
r = await lately();
say(`  pages: ${r.length}, ${r.map((x) => `${x.method} ?${decodeURIComponent(x.query)}`).join(" | ")}`);
const upd = await post("/t/slack/update");
r = await lately();
say(`  an update Slack limits once (429, Retry-After: 1): done ${upd.ok}, waited ${upd.waited}, asked ${r.length} times`);
const refused = await post("/t/slack/refused");
await lately();
say(`  refused: ${refused.failed} (${refused.kind})`);

// ---- Discord, as Discord sends

const rfcKey = crypto.createPrivateKey({ key: { kty: "OKP", crv: "Ed25519", d: Buffer.from("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60", "hex").toString("base64url"), x: Buffer.from("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a", "hex").toString("base64url") }, format: "jwk" });
const discord = async (payload, { ts = String(now()), sig, raw } = {}) => {
  const body = raw ?? JSON.stringify(payload);
  const r = await fetch(app + "/discord/interactions", { method: "POST", headers: { "content-type": "application/json", "x-signature-timestamp": ts, "x-signature-ed25519": sig ?? crypto.sign(null, Buffer.from(ts + body), rfcKey).toString("hex") }, body });
  const text = await r.text();
  return `${r.status}${text ? " " + text : ""}`;
};
const who = { user: { id: "5", username: "ada", global_name: "Ada" }, roles: ["6"] };

say("-- Discord: the signature, first (Ed25519)");
say(`  PING: ${await discord({ type: 1 })}`);
say(`  unsigned: ${await discord({ type: 1 }, { sig: "" })}`);
const ts = String(now());
say(`  a signature of another body: ${await discord({ type: 1 }, { ts, sig: crypto.sign(null, Buffer.from(ts + '{"type":2}'), rfcKey).toString("hex") })}`);
const oldTs = String(now() - 600);
say(`  ten minutes old: ${await discord({ type: 1 }, { ts: oldTs })}`);
say(`  the stand-in was sent: ${(await after(0)).length}`);

say("-- Discord: commands");
say(`  /ping: ${await discord({ id: "i1", type: 2, token: "tok-ping", guild_id: "77", channel_id: "111", member: who, data: { name: "ping" } })}`);
say(`  /ticket: ${await discord({ id: "i2", type: 2, token: "tok-ticket", guild_id: "77", channel_id: "111", member: who, data: { name: "ticket" } })}`);
say(`  /deploy prod build:v42: ${await discord({ id: "i3", type: 2, token: "tok-deploy", guild_id: "77", channel_id: "111", member: who, data: { name: "deploy", options: [{ type: 1, name: "prod", options: [{ type: 3, name: "build", value: "v42" }] }] } })}`);
r = await after(1);
for (const x of r) { const b = JSON.parse(x.body); say(`  then: ${x.method} ${x.path}: ${JSON.stringify(b.content)}, embed ${b.embeds[0].title}, mentions ${JSON.stringify(b.allowed_mentions)}`); }
say(`  autocomplete of "v4": ${await discord({ id: "i4", type: 4, token: "tok-auto", member: who, data: { name: "deploy", options: [{ type: 3, name: "build", value: "v4", focused: true }] } })}`);

say("-- Discord: a button and a modal");
say(`  a button: ${await discord({ id: "i5", type: 3, token: "tok-button", channel_id: "111", member: who, message: { id: "900" }, data: { custom_id: "rollback:v42", component_type: 2 } })}`);
r = await after(1);
for (const x of r) say(`  then: ${x.method} ${x.path}: ${JSON.stringify(JSON.parse(x.body).content)}`);
say(`  a modal: ${await discord({ id: "i6", type: 5, token: "tok-modal", channel_id: "111", member: who, data: { custom_id: "ticket", components: [{ type: 1, components: [{ type: 4, custom_id: "title", value: "Printer on fire" }] }] } })}`);
r = await after(1);
for (const x of r) { const b = JSON.parse(x.body); say(`  then: ${x.method} ${x.path}: ${JSON.stringify(b.content)}, flags ${b.flags}`); }

say("-- Discord: the API, from the program");
say(`  commands registered: ${(await post("/t/discord/register")).join(" ")}`);
r = await lately();
say(`  as: ${r[0].method} ${r[0].path}, ${JSON.parse(r[0].body).map((c) => c.name + (c.options ? `(${c.options.map((o) => o.type + ":" + o.name).join(",")})` : "")).join(" ")}`);
const burst = await post("/t/discord/burst");
r = await lately();
say(`  two messages to a bucket that is spent after one: the second waited for its reset ${burst.waited}, sent ${r.length}`);
const roles = await post("/t/discord/roles");
r = await lately();
say(`  roles, after a global 429: ${roles.roles.join(", ")}; waited ${roles.waited}; asked ${r.length} times`);
say(`  members, two to a page: ${(await post("/t/discord/members")).join(" ")}`);
r = await lately();
say(`  pages: ${r.map((x) => decodeURIComponent(x.query)).join(" | ")}`);
const file = await post("/t/discord/file");
r = await lately();
say(`  a file: ${file.files} attachment, sent as ${r[0].headers["content-type"].split(";")[0]}`);
const hook = await post("/t/discord/webhook", { url: `${standin}/discord/webhooks/1/hook-token` });
r = await lately();
say(`  a webhook: from ${hook.name}, webhook ${hook.webhook}, ${r[0].path}?${r[0].query}, no token sent ${r[0].headers.authorization === undefined}`);
const dRefused = await post("/t/discord/refused");
await lately();
say(`  refused: ${dRefused.failed} (${dRefused.kind})`);
