// The github, graphql and telegram extensions against a stand-in of GitHub and Telegram
// (tests/all.sh real_svc_code): the program of tests/svc_code/app.mote on one port,
// tests/svc_standin.mjs code on another. The run calls the program's routes under /t/ and
// prints what came back and what the stand-in was sent; it posts GitHub's webhooks to the
// program itself, signed as GitHub signs them, and Telegram's updates both ways: to the
// program's webhook with the secret token, and to the stand-in for the program's long poll.
//
//   node tests/svc_code.mjs <program's port> <stand-in's port> <GitHub's webhook secret> <Telegram's secret token>
import crypto from "node:crypto";

const [appPort, standinPort, ghSecret, tgSecret] = process.argv.slice(2);
const app = `http://localhost:${appPort}`;
const standin = `http://localhost:${standinPort}`;
const say = (...xs) => console.log(...xs);
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const post = async (path, body, headers = {}, raw) => {
  const r = await fetch(app + path, { method: "POST", headers: { "content-type": "application/json", ...headers }, body: raw ?? JSON.stringify(body ?? {}) });
  const t = await r.text();
  try {
    return { status: r.status, ...JSON.parse(t) };
  } catch {
    return { status: r.status, text: t };
  }
};
let seen = 0;
// What the stand-in was sent since last asked (Telegram's long polls left out: they come each second).
const lately = async () => {
  const all = await (await fetch(standin + "/_sent")).json();
  const out = all.slice(seen);
  seen = all.length;
  return out.filter((r) => !r.path.endsWith("/getUpdates") && !r.path.startsWith("/_"));
};
const next = (n) => fetch(standin + "/_next", { method: "POST", body: JSON.stringify(n) });
const brief = (rs) => rs.map((r) => `${r.method} ${r.path.replace(/\/bot[^/]+\//, "/bot<token>/")}${r.query ? "?" + r.query.replace(/page=\d+/, (p) => p) : ""}`).join(", ");
const show = (x) => JSON.stringify(x, (k, v) => (k === "status" && typeof v === "number" && v === 200 ? undefined : v));
const told = async () => (await (await fetch(app + "/t/told")).json());
const until = async (n) => {
  for (let i = 0; i < 100; i++) {
    const t = await told();
    if (t.length >= n) return t;
    await wait(100);
  }
  return told();
};

say("-- GitHub: issues");
const issues = await post("/t/gh/issues");
say(`  ${show(issues)}`);
let s = await lately();
say(`  sent: ${brief(s)}`);
say(`  every request: a bearer ${s.every((r) => r.headers.authorization === "Bearer ghp_standin_0123456789")}, the version ${s.every((r) => r.headers["x-github-api-version"] === "2022-11-28")}, a User-Agent ${s.every((r) => r.headers["user-agent"] === "mote-github")}`);

say("-- GitHub: a file read, written with its sha, refused with an old one, a new one made");
say(`  ${show(await post("/t/gh/file"))}`);
s = await lately();
say(`  sent: ${brief(s)}`);
const put = JSON.parse(s.find((r) => r.method === "PUT").body);
say(`  the write: ${Object.keys(put).sort().join(" ")}; its content ${JSON.stringify(Buffer.from(put.content, "base64").toString())}`);

say("-- GitHub: as an App (its JWT checked by the stand-in with the App's public key), checks and a status");
say(`  ${show(await post("/t/gh/app"))}`);
s = await lately();
say(`  sent: ${brief(s)}`);
const jwt = s[0].headers.authorization.replace("Bearer ", "").split(".");
const claims = JSON.parse(Buffer.from(jwt[1], "base64url").toString());
say(`  the JWT: ${JSON.parse(Buffer.from(jwt[0], "base64url").toString()).alg}, iss ${claims.iss}, ${claims.exp - claims.iat} s long`);
say(`  installation tokens made: ${(await (await fetch(standin + "/_gh/tokens")).json()).made}`);
await post("/t/gh/app");
await lately();
say(`  asked again: tokens made ${(await (await fetch(standin + "/_gh/tokens")).json()).made} (the kept one was used)`);

say("-- GitHub: GraphQL through pkg:graphql, page by page by its cursor");
say(`  ${show(await post("/t/gh/graphql"))}`);
s = await lately();
say(`  sent: ${s.length} POSTs to /graphql; their afters ${JSON.stringify(s.map((r) => JSON.parse(r.body).variables.after ?? null))}`);

say("-- GitHub: a release, its asset, a workflow dispatched");
say(`  ${show(await post("/t/gh/release"))}`);
s = await lately();
say(`  sent: ${brief(s)}; the asset as ${s[1].headers["content-type"]}`);

say("-- GitHub: a spent limit (primary, then secondary), waited out");
await next({ status: 403, headers: { "x-ratelimit-remaining": "0", "x-ratelimit-reset": String(Math.ceil(Date.now() / 1000) + 1) }, json: { message: "API rate limit exceeded for user ID 1." } });
let t0 = Date.now();
let r = await post("/t/gh/repo");
say(`  primary: ${r.name ?? show(r)}, after a wait of ${Date.now() - t0 >= 500 ? "about a second" : "nothing"}; sent ${(await lately()).length}`);
await next({ status: 403, headers: { "retry-after": "1" }, json: { message: "You have exceeded a secondary rate limit." } });
t0 = Date.now();
r = await post("/t/gh/repo");
say(`  secondary: ${r.name ?? show(r)}, after a wait of ${Date.now() - t0 >= 800 ? "about a second" : "nothing"}; sent ${(await lately()).length}`);
await next({ status: 403, headers: { "x-ratelimit-remaining": "0", "x-ratelimit-reset": String(Math.ceil(Date.now() / 1000) + 3600) }, json: { message: "API rate limit exceeded for user ID 1." } });
say(`  an hour's wait: ${show(await post("/t/gh/repo"))}`);
say(`  the next call is held without asking: ${show(await post("/t/gh/repo")).replace(/in \d+ s/, "in about an hour")}; sent ${(await lately()).length}`);

say("-- GitHub: webhooks");
const hook = async (event, payload, opts = {}) => {
  const body = opts.form ? `payload=${encodeURIComponent(JSON.stringify(payload))}` : JSON.stringify(payload);
  const sig = "sha256=" + crypto.createHmac("sha256", opts.secret ?? ghSecret).update(body).digest("hex");
  return post("/github/webhook", null, { "content-type": opts.form ? "application/x-www-form-urlencoded" : "application/json", "x-github-event": event, "x-github-delivery": opts.id ?? crypto.randomUUID(), "x-hub-signature-256": opts.unsigned ? "" : sig }, body);
};
const repo = { full_name: "acme/shop" };
say(`  ping: ${show(await hook("ping", { zen: "Keep it logically awesome.", hook_id: 1 }))}`);
say(`  unsigned: ${show(await hook("issues", { action: "opened" }, { unsigned: true }))}`);
say(`  another secret: ${show(await hook("issues", { action: "opened" }, { secret: "not-it" }))}`);
const first = await hook("issues", { action: "opened", repository: repo, issue: { number: 4, title: "Lamp buzzes", state: "open", labels: [{ name: "bug" }] }, installation: { id: 1 } }, { id: "delivery-1" });
const again = await hook("issues", { action: "opened", repository: repo, issue: { number: 4, title: "Lamp buzzes", state: "open", labels: [{ name: "bug" }] }, installation: { id: 1 } }, { id: "delivery-1" });
say(`  an issue opened: ${show(first)}; delivered again: ${show(again)}`);
say(`  a push (as a form): ${show(await hook("push", { ref: "refs/heads/main", before: "a1b2c3d4e5", after: "f6e5d4c3b2", repository: repo, pusher: { name: "ada" }, commits: [{ id: "f6e5d4c3b2", message: "Fix the lamp", author: { username: "ada" } }] }, { form: true }))}`);
say(`  a comment: ${show(await hook("issue_comment", { action: "created", repository: repo, issue: { number: 3, pull_request: { url: "x" } }, comment: { id: 5, body: "Looks good", user: { login: "bo" } } }))}`);
for (const line of (await until(6)).sort()) say(`  told: ${line}`);

say("-- Telegram: messages, a photo as bytes and again by its id, an edit, refusals, the webhook set");
say(`  ${show(await post("/t/tg/send"))}`);
s = await lately();
say(`  sent: ${brief(s)}`);
say(`  the photo: ${s[1].headers["content-type"].split(";")[0]}; the first message's body ${s[0].body}`);
say(`  the token in no header: ${s.every((r) => !JSON.stringify(r.headers).includes("standin-token"))}; the webhook: ${show(await (await fetch(standin + "/_tg/hook")).json())}`);
await next({ status: 429, json: { ok: false, error_code: 429, description: "Too Many Requests: retry after 1", parameters: { retry_after: 1 } } });
t0 = Date.now();
r = await post("/t/tg/limited");
say(`  a 429 waited out: ${r.text}, after ${Date.now() - t0 >= 800 ? "about a second" : "nothing"}; sent ${(await lately()).length}`);

say("-- Telegram: updates by the webhook");
const tgHook = (update, token) => post("/telegram/webhook", update, token === undefined ? {} : { "x-telegram-bot-api-secret-token": token });
const ada = { id: 42, is_bot: false, first_name: "Ada", username: "ada" };
const chat = { id: 42, type: "private", first_name: "Ada" };
say(`  without the secret token: ${show(await tgHook({ update_id: 900, message: { message_id: 1, chat, from: ada, date: 1, text: "hi" } }))}`);
say(`  a wrong one: ${show(await tgHook({ update_id: 900, message: { message_id: 1, chat, from: ada, date: 1, text: "hi" } }, "wrong"))}`);
say(`  /start: ${show(await tgHook({ update_id: 901, message: { message_id: 2, chat, from: ada, date: 1, text: "/start@shop_bot hello" } }, tgSecret))}`);
say(`  the same again: ${show(await tgHook({ update_id: 901, message: { message_id: 2, chat, from: ada, date: 1, text: "/start@shop_bot hello" } }, tgSecret))}`);
say(`  a press: ${show(await tgHook({ update_id: 902, callback_query: { id: "cbq-1", from: ada, data: "show:lamps", message: { message_id: 7, chat, date: 1, text: "Welcome" } } }, tgSecret))}`);
for (const line of (await until(8)).slice(6).sort()) say(`  told: ${line}`);
await wait(300);
s = await lately();
say(`  the bot then sent: ${brief(s)}`);
const welcome = JSON.parse(s.find((x) => x.path.endsWith("/sendMessage")).body);
say(`  its welcome: ${welcome.text}, with ${welcome.reply_markup.inline_keyboard[0].map((b) => b.callback_data).join(" and ")}; the press answered with ${JSON.parse(s.find((x) => x.path.endsWith("/answerCallbackQuery")).body).text}`);

say("-- Telegram: updates by long polling (TELEGRAM_POLL=on)");
await fetch(standin + "/_tg/update", { method: "POST", body: JSON.stringify({ message: { message_id: 3, chat, from: ada, date: 1, text: "Do you have lamps?" } }) });
await fetch(standin + "/_tg/update", { method: "POST", body: JSON.stringify({ message: { message_id: 4, chat, from: ada, date: 1, caption: "my receipt", document: { file_id: "receipt-1", file_unique_id: "r1", file_name: "receipt.txt", mime_type: "text/plain", file_size: 30 } } }) });
for (const line of (await until(10)).slice(8).sort()) say(`  told: ${line}`);
await wait(300);
s = await lately();
say(`  the bot then sent: ${brief(s)}`);
const all = await (await fetch(standin + "/_sent")).json();
const polls = all.filter((x) => x.path.endsWith("/getUpdates")).map((x) => JSON.parse(x.body));
say(`  the polls asked for timeout ${[...new Set(polls.map((p) => p.timeout))].join(",")}; the last from offset ${polls[polls.length - 1].offset}`);
