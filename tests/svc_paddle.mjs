// The Paddle extension against a stand-in Paddle (tests/all.sh real_svc_paddle): the shop of
// tests/svc_paddle/app.mote on one port, tests/svc_standin.mjs paddle on another. Each step
// calls one of the shop's /t/ routes, or has the stand-in send an event signed as Paddle
// signs one, and prints what came of it and what the stand-in was sent.
//
//   node tests/svc_paddle.mjs <shop's port> <stand-in's port>
import crypto from "node:crypto";

const [shopPort, standinPort] = process.argv.slice(2);
const shop = `http://localhost:${shopPort}`;
const standin = `http://localhost:${standinPort}`;
const say = (...xs) => console.log(...xs);
const post = async (path, body, at = shop) => (await fetch(at + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const get = async (path) => (await fetch(shop + path)).json();
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
let seen = 0;
const lately = async () => {
  const all = await (await fetch(standin + "/_sent")).json();
  const out = all.slice(seen);
  seen = all.length;
  return out.filter((r) => !r.path.startsWith("/_paddle"));
};
const line = (r) => `${r.method} ${r.path}${r.query ? "?" + decodeURIComponent(r.query) : ""}`;

say("-- prices and products, page by page, typed");
for (const p of await get("/t/prices")) say(`  ${p.id}: ${p.description} ${p.amount} ${p.currency}${p.interval ? ` every ${p.frequency} ${p.interval}` : ""}${p.trialInterval ? `, a trial of ${p.trialFrequency} ${p.trialInterval}s` : ""}`);
let r = await lately();
say(`  requests: ${r.map(line).join(" | ")}`);
say(`  the key as a bearer ${r[0].headers.authorization === "Bearer pdl_sdbx_apikey_standin_0123456789"}, Paddle-Version ${r[0].headers["paddle-version"]}`);
say(`  products: ${(await get("/t/products")).map((p) => `${p.name} (${p.taxCategory})`).join(", ")}`);
await lately();

say("-- a customer for an account, made once; one Paddle has already is found");
const c1 = await post("/t/customer", { user: "u1", email: "ada@shop.test" });
const c2 = await post("/t/customer", { user: "u1", email: "ada@shop.test" });
const c3 = await post("/t/customer", { user: "u1-again", email: "ada@shop.test" });
r = await lately();
say(`  the same twice ${c1.customer === c2.customer}; another account with the address: the same customer ${c3.customer === c1.customer}`);
say(`  ${r.map(line).join(" | ")}; custom_data.user ${JSON.parse(r[0].body).custom_data.user}`);
say(`  a bad address: ${(await post("/t/customer", { user: "u9", email: "nope" })).customer}`);
await lately();

say("-- a checkout: a transaction with its items, and where the buyer pays");
const t = await post("/t/checkout", { items: [{ price: "pri_pro_month", quantity: 1 }], customer: c1.customer, user: "u1" });
r = await lately();
say(`  ${t.status}, ${t.total} ${t.currency} (tax ${t.tax}), for ${t.user}, checkout ${t.checkout.replace(t.id, "<id>")}`);
const sentT = JSON.parse(r[0].body);
say(`  sent: items ${JSON.stringify(sentT.items)}, customer_id given ${sentT.customer_id === c1.customer}, collection_mode ${sentT.collection_mode}, retried ${r.length > 1}`);
const bad = await post("/t/checkout", { items: [{ price: "pri_gone" }] });
say(`  ${bad.failed} | ${bad.kind} | ${bad.data.code} | ${bad.data.field} | request id given ${bad.data.request.length > 10}`);
say(`  no items: ${(await post("/t/checkout", { items: [] })).failed}`);
say(`  an invoice before it is paid: ${(await get(`/t/invoice/${t.id}`)).url}`);
await lately();

say("-- paid at the checkout: the event, signed, kept once, done by a job");
await fetch(`${standin}/_paddle/complete/${t.id}`);
const paidT = await get(`/t/transaction/${t.id}`);
say(`  ${paidT.status}, subscription made ${paidT.subscription.startsWith("sub_")}; invoice ${(await get(`/t/invoice/${t.id}`)).url.includes(".pdf")}`);
let n = 0;
const event = (type, data) => ({ event_id: `evt_${String(++n).padStart(26, "0")}`, event_type: type, occurred_at: new Date().toISOString(), notification_id: `ntf_${n}`, data });
const hook = async (e, more = {}) => post("/_paddle/hook", { url: `${shop}/paddle/webhook`, event: e, ...more }, standin);
const settled = async () => {
  for (let i = 0; i < 100; i++) {
    const h = await get("/t/heard");
    if (h.events.every((e) => e.endsWith(" done"))) return h;
    await wait(100);
  }
  return get("/t/heard");
};
const raw = await (await fetch(`${standin}/_paddle/complete/${t.id}`)).json();
const done = event("transaction.completed", raw);
let a = await hook(done);
say(`  ${a.status} ${a.body}`);
a = await hook(done);
say(`  again: ${a.status} ${a.body}`);
const sub = event("subscription.created", { id: paidT.subscription, status: "past_due" });
await hook(sub);
let h = await settled();
say(`  given: ${h.given.map((g) => `${g.txn === t.id ? "the transaction" : g.txn} to ${g.user}, ${g.total}`).join(" | ")}`);
say(`  ${h.heard.join(" | ")} (read again from Paddle: the event's copy said past_due); active ${h.active}`);

say("-- what is refused");
const body = event("transaction.completed", { id: "txn_x" });
say(`  no header: ${(await hook(body, { header: "" })).body}`);
say(`  another secret: ${(await hook(body, { secret: "pdl_ntfset_not_ours" })).body}`);
say(`  ten minutes old: ${(await hook(body, { ts: Math.floor(Date.now() / 1000) - 600 })).body}`);
say(`  the body changed: ${(await hook(body, { tamper: true })).body}`);
const ts = Math.floor(Date.now() / 1000);
const rot = event("customer.created", { id: "ctm_rot" });
const right = crypto.createHmac("sha256", "pdl_ntfset_standin_secret").update(`${ts}:${JSON.stringify(rot)}`).digest("hex");
say(`  two h1 while a key is rotated, one of them right: ${(await hook(rot, { header: `ts=${ts};h1=${"0".repeat(64)};h1=${right}` })).status}`);
await settled();
await lately();

say("-- a change previewed, then made; cancelled at the period's end, then kept; paused, resumed; cancelled now");
const id = paidT.subscription;
const pv = await post("/t/sub/preview", { id, items: [{ price: "pri_pro_year", quantity: 1 }], proration: "prorated_immediately" });
say(`  preview: now ${pv.now} (${pv.action}), next ${pv.next}`);
const pv2 = await post("/t/sub/preview", { id, items: [{ price: "pri_pro_month", quantity: 1 }], proration: "prorated_next_billing_period" });
say(`  the same price: now ${pv2.now} (${pv2.action || "nothing"}), next ${pv2.next}`);
const ch = await post("/t/sub/change", { id, items: [{ price: "pri_pro_month", quantity: 3 }], proration: "prorated_next_billing_period" });
say(`  changed: ${ch.price} x${ch.quantity}`);
say(`  ${(await post("/t/sub/change", { id, items: [], proration: "sometimes" })).failed}`);
const end = await post("/t/sub/cancel", { id, atEnd: true });
say(`  at the period's end: ${end.status}, ${end.scheduled} at the end ${end.scheduledAt === end.periodEnd}`);
const kept = await post("/t/sub/keep", { id });
r = await lately();
say(`  kept: scheduled "${kept.scheduled}"; sent ${r.filter((x) => x.method === "PATCH").at(-1).body}`);
say(`  paused: ${(await post("/t/sub/pause", { id, atEnd: false })).status}; resumed: ${(await post("/t/sub/resume", { id })).status}; again: ${(await post("/t/sub/resume", { id })).failed}`);
await hook(event("subscription.updated", { id }));
// (Done before the next change, so that what it reads again is the subscription as it was.)
await settled();
const now = await post("/t/sub/cancel", { id, atEnd: false });
say(`  now: ${now.status}, at ${now.canceledAt > 0}; twice: ${(await post("/t/sub/cancel", { id, atEnd: false })).kind}`);
await hook(event("subscription.canceled", { id }));
h = await settled();
for (const w of h.heard.slice(1)) say(`  heard: ${w}`);
say(`  active now ${h.active}`);
await lately();

say("-- a refund: an adjustment that waits for Paddle's approval");
const re1 = await post("/t/refund", { txn: t.id });
const re2 = await post("/t/refund", { txn: t.id });
say(`  ${re1.action} ${re1.status} ${re1.amount} ${re1.currency}; asked again: ${re2.failed} (${re2.kind})`);
await hook(event("adjustment.updated", { ...re1, id: re1.id, action: "refund", status: "approved", transaction_id: t.id, totals: { total: String(re1.amount) }, currency_code: "USD" }));
h = await settled();
say(`  heard: ${h.heard.at(-1)}`);
say(`  the portal: ${(await post("/t/portal", { customer: c1.customer })).url.startsWith(standin + "/portal/")}`);
say(`  events kept: ${h.events.length}, all done ${h.events.every((e) => e.endsWith(" done"))}`);
