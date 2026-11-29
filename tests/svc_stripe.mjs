// The Stripe extension against a stand-in Stripe (tests/all.sh real_svc_stripe): the shop of
// tests/svc_stripe/app.mote on one port, tests/svc_standin.mjs stripe on another. Each step
// calls one of the shop's /t/ routes, or posts an event to its /stripe/webhook as Stripe
// would (signed with the endpoint's secret), and prints what came of it and what the
// stand-in was sent.
//
//   node tests/svc_stripe.mjs <shop's port> <stand-in's port> <webhook secret>
import crypto from "node:crypto";

const [shopPort, standinPort, whsec] = process.argv.slice(2);
const shop = `http://localhost:${shopPort}`;
const standin = `http://localhost:${standinPort}`;
const say = (...xs) => console.log(...xs);
const post = async (path, body) => (await fetch(shop + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const get = async (path) => (await fetch(shop + path)).json();
const sentTo = async () => (await fetch(standin + "/_sent")).json();
const form = (text) => Object.fromEntries(new URLSearchParams(text));
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));

let seen = 0;
// What the stand-in was sent since the last time this was asked.
const lately = async () => {
  const all = await sentTo();
  const out = all.slice(seen);
  seen = all.length;
  return out;
};

// ---- The API

say("-- prices, page by page, typed");
for (const p of await get("/t/prices")) say(`  ${p.id}: ${p.productName} ${p.amount} ${p.currency}${p.interval ? " a " + p.interval : ""}`);
say(`  requests: ${(await lately()).map((r) => `${r.method} ${r.path}?${decodeURIComponent(r.query)}`).join(" | ")}`);

say("-- a customer for an account, made once");
const c1 = await post("/t/customer", { user: "u1", email: "ada@shop.test" });
const c2 = await post("/t/customer", { user: "u1", email: "ada@shop.test" });
let r = await lately();
say(`  ${c1.customer == c2.customer ? "the same customer twice" : "two customers"}; posts to /v1/customers: ${r.length}, with the key ${r[0].headers["idempotency-key"]}, metadata[user]=${form(r[0].body)["metadata[user]"]}`);
say(`  the key as a bearer: ${r[0].headers.authorization === "Bearer sk_test_standin_0123456789"}; version: ${r[0].headers["stripe-version"]}; a form: ${r[0].headers["content-type"]}`);

say("-- a checkout of a subscription, for that customer");
const cs = await post("/t/checkout", { mode: "subscription", items: [{ price: "price_pro_month", quantity: 1 }], customer: c1.customer, user: "u1" });
r = await lately();
const f = form(r[0].body);
say(`  ${cs.id ? "made" : "not made"}: url at the stand-in ${cs.url.startsWith(standin + "/c/pay/")}, mode ${cs.mode}, status ${cs.status}, for ${cs.user}, ${cs.amountTotal} ${cs.currency}`);
say(`  sent: ${["mode", "line_items[0][price]", "line_items[0][quantity]", "customer", "client_reference_id", "subscription_data[metadata][user]", "success_url"].map((k) => `${k}=${f[k]}`).join(" ")}`);

say("-- a one-off of an amount said here, by address");
const one = await post("/t/checkout", { mode: "payment", items: [{ amount: 2500, currency: "usd", name: "A lamp", quantity: 2 }], email: "bo@shop.test", user: "u2", key: "order-42" });
r = await lately();
say(`  ${one.amountTotal} ${one.currency}; key ${r[0].headers["idempotency-key"]}; customer_email=${form(r[0].body).customer_email}`);

say("-- what Stripe refuses is its sentence, with a kind");
const bad = await post("/t/checkout", { mode: "payment", items: [{ price: "price_gone" }] });
say(`  ${bad.failed} | kind ${bad.kind} | param ${bad.data.param} | status ${bad.data.status} | request id given ${bad.data.request.startsWith("req_")}`);
const declined = await post("/t/pay", { amount: 666, user: "u1", key: "pay-666" });
say(`  ${declined.failed} | kind ${declined.kind} | decline ${declined.data.decline}`);
await lately();

say("-- the portal");
say(`  ${(await post("/t/portal", { customer: c1.customer })).url.startsWith(standin + "/p/session/")}`);
say(`  ${(await post("/t/portal", { customer: "cus_nobody" })).url}`);
await lately();

say("-- busy: tried again after what Retry-After says, with the same idempotency key");
await fetch(standin + "/_next", { method: "POST", body: JSON.stringify({ status: 429, headers: { "retry-after": "1" }, json: { error: { type: "rate_limit_error", message: "Too many requests" } } }) });
const began = Date.now();
const paid = await post("/t/pay", { amount: 1500, user: "u1", key: "pay-u1-1" });
r = await lately();
say(`  ${paid.status} ${paid.amount} ${paid.currency}; client secret given ${paid.clientSecret.startsWith("pi_secret_")}; tries ${r.length}, keys ${[...new Set(r.map((x) => x.headers["idempotency-key"]))].join(",")}; waited a second ${Date.now() - began >= 1000}`);

say("-- a refund asked twice with one key is one refund");
const re1 = await post("/t/refund", { payment: paid.id, amount: 500, key: "refund-1" });
const re2 = await post("/t/refund", { payment: paid.id, amount: 500, key: "refund-1" });
r = await lately();
say(`  ${re1.id == re2.id ? "the same refund" : "two refunds"}: ${re1.status} ${re1.amount}, replayed ${r[1].headers["idempotency-key"] === "refund-1"}`);
const re3 = await post("/t/refund", { payment: paid.id, amount: 700, key: "refund-1" });
say(`  the same key for another amount: ${re3.failed} (${re3.kind})`);
await lately();

// ---- Events

const sign = (body, at = Date.now(), secret = whsec) => {
  const t = Math.floor(at / 1000);
  return `t=${t},v1=${crypto.createHmac("sha256", secret).update(`${t}.${body}`).digest("hex")}`;
};
let made = 1700000000;
const event = (type, object, created = ++made) => ({ id: `evt_${type.replace(/\W/g, "_")}_${created}`, object: "event", api_version: "2024-06-20", created, type, data: { object } });
const deliver = async (e, header) => {
  const body = typeof e == "string" ? e : JSON.stringify(e);
  const a = await fetch(shop + "/stripe/webhook", { method: "POST", headers: { "content-type": "application/json", "stripe-signature": header ?? sign(body) }, body });
  return `${a.status} ${await a.text()}`;
};
// Until the shop's jobs have done every event it kept.
const settled = async () => {
  for (let i = 0; i < 100; i++) {
    const h = await get("/t/heard");
    if (h.events.every((e) => e.endsWith(" done"))) return h;
    await wait(100);
  }
  return get("/t/heard");
};

const sub = await (await fetch(standin + "/_stripe/subscription", { method: "POST", body: JSON.stringify({ customer: c1.customer, price: "price_pro_month", quantity: 1, metadata: { user: "u1" } }) })).json();

say("-- an event, signed: kept once, answered at once, done by a job");
const created = event("customer.subscription.created", sub);
say(`  ${await deliver(created)}`);
say(`  again: ${await deliver(created)}`);
let h = await settled();
say(`  ${h.events.join(" | ")}`);
say(`  ${h.heard.join(" | ")}`);
let plan = await get("/t/plan/u1");
say(`  plan: ${plan.plan.id === sub.id ? "the subscription" : "?"}, ${plan.plan.status}, ${plan.plan.price}, active ${plan.active}`);

say("-- what is refused");
const body = JSON.stringify(event("customer.subscription.deleted", { ...sub, status: "canceled" }));
say(`  no header: ${await deliver(body, "")}`);
say(`  another secret: ${await deliver(body, sign(body, Date.now(), "whsec_not_ours"))}`);
say(`  ten minutes old: ${await deliver(body, sign(body, Date.now() - 600000))}`);
say(`  the body changed: ${await deliver(body.replace("canceled", "active"), sign(body))}`);
say(`  two signatures, one of them right: ${(await deliver(JSON.stringify(event("ping", {})), `${sign("x").split(",")[0]},v1=${"0".repeat(64)},${sign(JSON.stringify(event("ping", {}, made))).split(",")[1]}`)).split(" ")[0]}`);
h = await settled();
plan = await get("/t/plan/u1");
say(`  the plan is still ${plan.plan.status}`);

say("-- a checkout paid, a later change, an older one arriving late, a failed payment, a refund, the end");
// (The shop reads each object again from Stripe: the stand-in is made to say what each event says first.)
const setAt = (o) => fetch(standin + "/_stripe/set", { method: "POST", body: JSON.stringify(o) });
await setAt({ id: cs.id, status: "complete", payment_status: "paid", subscription: sub.id });
await deliver(event("checkout.session.completed", { id: cs.id, object: "checkout.session", mode: "subscription", status: "complete", payment_status: "paid", customer: c1.customer, client_reference_id: "u1", amount_total: 1200, currency: "usd", subscription: sub.id }));
const later = event("customer.subscription.updated", { ...sub, cancel_at_period_end: true, items: { data: [{ ...sub.items.data[0], quantity: 3 }] } });
const older = event("customer.subscription.updated", { ...sub, status: "past_due" }, later.created - 100);
await setAt(later.data.object);
await deliver(later);
await settled();
// (The older event, arriving late, is read as Stripe has the subscription now: nothing changes.)
await deliver(older);
await setAt({ id: "in_1", object: "invoice", customer: c1.customer, subscription: sub.id, status: "open", amount_due: 1200, amount_paid: 0, currency: "usd", attempt_count: 2, hosted_invoice_url: "https://invoice.stripe.test/i/1" });
await setAt({ id: "ch_1", object: "charge", customer: c1.customer, payment_intent: paid.id, amount: 1500, amount_refunded: 500, currency: "usd", refunded: false });
await deliver(event("invoice.payment_failed", { id: "in_1", object: "invoice", customer: c1.customer, subscription: sub.id, status: "open", amount_due: 1200, amount_paid: 0, currency: "usd", attempt_count: 2, hosted_invoice_url: "https://invoice.stripe.test/i/1" }));
await deliver(event("charge.refunded", { id: "ch_1", object: "charge", customer: c1.customer, payment_intent: paid.id, amount: 1500, amount_refunded: 500, currency: "usd", refunded: false }));
h = await settled();
plan = await get("/t/plan/u1");
say(`  plan: ${plan.plan.status}, x${plan.plan.quantity}, ends with its period ${plan.plan.cancelAtPeriodEnd}`);
await setAt({ ...later.data.object, status: "canceled", canceled_at: 1776000000 });
await deliver(event("customer.subscription.deleted", { ...sub, status: "canceled", canceled_at: 1776000000 }));
h = await settled();
for (const line of [...h.heard].sort()) say(`  heard: ${line}`);
say(`  given: ${h.given.map((g) => `${g.checkout === cs.id ? "the checkout" : g.checkout} to ${g.user}, ${g.amount}`).join(" | ")}`);
plan = await get("/t/plan/u1");
say(`  plan now: ${plan.plan}, active ${plan.active}`);
say(`  events kept: ${h.events.length}, all done ${h.events.every((e) => e.endsWith(" done"))}`);

say("-- the subscription changed and cancelled through the API");
const sub2 = await (await fetch(standin + "/_stripe/subscription", { method: "POST", body: JSON.stringify({ customer: c1.customer, price: "price_pro_month" }) })).json();
const changed = await post("/t/change", { id: sub2.id, price: "price_pro_year", quantity: 2 });
say(`  ${changed.price} x${changed.quantity}, item ${changed.item === sub2.items.data[0].id ? "the same" : "another"}`);
const ending = await post("/t/cancel", { id: sub2.id, atEnd: true });
say(`  at the period's end: ${ending.status}, ${ending.cancelAtPeriodEnd}`);
const ended = await post("/t/cancel", { id: sub2.id, atEnd: false });
say(`  now: ${ended.status}, cancelled at ${ended.canceledAt}`);
const missing = await get("/t/subscription/sub_nobody");
say(`  ${missing.failed} (${missing.kind})`);

// ---- Billing in depth, payments, Connect: the stand-in now posts its own events (signed) to
// the shop's two endpoints.

const connectSecret = process.argv[5];
const hook = (on) => fetch(standin + "/_stripe/hook", { method: "POST", body: JSON.stringify(on ? { url: shop + "/stripe/webhook", secret: whsec, connectUrl: shop + "/stripe/connect/webhook", connectSecret } : {}) });
await hook(true);
await lately();
const plain = (t) => t.replace(/\b(sub|price|in)_\d+/g, "$1_…");
const heardSince = async (n) => (await settled()).heard.slice(n).map(plain).sort();
let heardAt = (await settled()).heard.length;
const standinPosts = (rows, part) => rows.filter((x) => x.method === "POST" && x.path.includes(part));

say("-- the plans kept at Stripe from the code");
const dry = await post("/t/sync", { apply: false });
say(`  would: ${dry.map((s) => `${s.what} ${s.name}`).join(" | ")}`);
say(`  writes while only looking: ${(await lately()).filter((x) => x.method === "POST").length}`);
const did = await post("/t/sync", { apply: true });
say(`  did: ${did.map((s) => `${s.what} ${s.name}${s.what === "replace price" ? ` (${s.why})` : ""}`).join(" | ")}`);
r = await lately();
say(`  every write keyed by what it asks: ${standinPosts(r, "/v1/").every((x) => x.headers["idempotency-key"].startsWith("mote-sync-"))}`);
const again = await post("/t/sync", { apply: true });
say(`  again: ${again.length} steps, ${standinPosts(await lately(), "/v1/").length} writes`);

say("-- a plan bought by its lookup key");
const cs3 = await post("/t/checkout", { mode: "subscription", items: [{ plan: "team_month", quantity: 3 }], customer: c1.customer, user: "u1" });
r = await lately();
const priceTeam = form(r.find((x) => x.path === "/v1/checkout/sessions").body)["line_items[0][price]"];
say(`  ${cs3.amountTotal} ${cs3.currency}: the price made for team_month ${priceTeam.startsWith("price_") && priceTeam !== "price_pro_month"}, x${form(r.find((x) => x.path === "/v1/checkout/sessions").body)["line_items[0][quantity]"]}`);

say("-- a subscription from the back end; an upgrade previewed and charged as shown; a downgrade at the period's end");
const c3 = await post("/t/customer", { user: "u3", email: "cy@shop.test" });
await fetch(standin + "/_stripe/card", { method: "POST", body: JSON.stringify({ customer: c3.customer, id: "pm_card_visa" }) });
await post("/t/card-default", { customer: c3.customer, pm: "pm_card_visa" });
say(`  cards: ${(await get(`/t/cards/${c3.customer}`)).map((c) => `${c.brand} ${c.last4}${c.isDefault ? " (default)" : ""}`).join(", ")}`);
const sub3 = await post("/t/subscribe", { customer: c3.customer, plan: "pro_month", user: "u3", key: "sub-u3" });
say(`  ${sub3.status}, ${sub3.lookupKey ?? sub3.items[0].lookupKey}`);
await wait(300);
let st = await get("/t/standing/u3");
say(`  standing: ${st.access}, export ${st.export}, sso ${st.sso}`);
const pv = await post("/t/preview", { id: sub3.id, price: "team_month", prorate: "now" });
say(`  preview: the change ${pv.change}, now ${pv.total} ${pv.currency}; lines: ${pv.lines.map((l) => `${l.amount}${l.proration ? " (prorated)" : ""}`).join(", ")}`);
await lately();
const up = await post("/t/change-plan", { id: sub3.id, price: "team_month", prorate: "now", prorationDate: pv.prorationDate, key: "up-u3" });
r = await lately();
const upForm = form(standinPosts(r, `/v1/subscriptions/${sub3.id}`)[0].body);
say(`  upgraded: ${up.items[0].lookupKey}, proration_date as previewed ${upForm.proration_date === String(Math.floor(pv.prorationDate / 1000))}, ${upForm.proration_behavior}, ${upForm.payment_behavior}`);
await wait(300);
st = await get("/t/standing/u3");
say(`  standing: ${st.access}, sso ${st.sso}`);
const down = await post("/t/change-plan", { id: sub3.id, price: "pro_month", at: "period_end", key: "down-u3" });
r = await lately();
const phases = form(standinPosts(r, "/v1/subscription_schedules/")[0].body);
say(`  downgrade waits for the period's end: a schedule ${down.schedule !== ""}; then ${phases["phases[1][items][0][price]"] === did.find((s) => s.name === "pro_month")?.id ? "pro_month" : phases["phases[1][items][0][price]"]}, still ${down.items[0].lookupKey} now`);

say("-- usage: counted once each, late ones with their own moment, the too-late kept back");
await post("/t/use", { user: "u3", value: 3, id: "r1" });
await post("/t/use", { user: "u3", value: 3, id: "r1" });
await post("/t/use", { user: "u3", value: 5, id: "r2", at: Date.now() - 2 * 86400000 });
await post("/t/use", { user: "u3", value: 7, id: "r3", at: Date.now() - 40 * 86400000 });
say(`  nobody: ${(await post("/t/use", { user: "nobody", value: 1, id: "r4" })).id}`);
await wait(1200);
for (const line of await get("/t/usage")) say(`  ${line}`);
r = await lately();
say(`  meter events sent: ${standinPosts(r, "/v1/billing/meter_events").map((x) => form(x.body).identifier).sort().join(", ")}`);

say("-- a card whose bank wants the person, charged off-session");
await fetch(standin + "/_stripe/card", { method: "POST", body: JSON.stringify({ customer: c3.customer, id: "pm_card_authenticationRequired" }) });
await post("/t/card-default", { customer: c3.customer, pm: "pm_card_authenticationRequired" });
const ch = await post("/t/charge", { customer: c3.customer, amount: 900, key: "topup-u3" });
say(`  ${ch.failed} | kind ${ch.kind} | payment given ${ch.data.payment.startsWith("pi_")} | its secret given ${ch.data.clientSecret.startsWith("pi_secret_")}`);
say(`  where they confirm it, no script: ${(await post("/t/confirm", { customer: c3.customer, amount: 900, key: "topup-u3-page" })).url.startsWith(standin + "/i/")}`);
await post("/t/card-default", { customer: c3.customer, pm: "pm_card_visa" });
const ok = await post("/t/charge", { customer: c3.customer, amount: 900, key: "topup-u3-2" });
say(`  with the other card: ${ok.status} ${ok.received}`);
await lately();

say("-- a seller (Connect): an account made once, onboarding, its events on Connect's endpoint");
const seller = await post("/t/seller", { user: "s1", email: "sam@shop.test" });
say(`  ${seller.account.type}, charges ${seller.account.charges}, due "${seller.account.due}"; onboarding at the stand-in ${seller.url.startsWith(standin + "/setup/")}`);
await post("/t/seller", { user: "s1", email: "sam@shop.test" });
r = await lately();
say(`  accounts made: ${standinPosts(r, "/v1/accounts").length}, with the key ${standinPosts(r, "/v1/accounts")[0].headers["idempotency-key"]}`);
await wait(300);
let sl = await get("/t/seller/s1");
say(`  after account.updated: charges ${sl.account.charges}, payouts ${sl.account.payouts}, ready ${sl.ready}`);
const sale = await post("/t/sell", { account: seller.account.id, amount: 5000, fee: 500, key: "sale-1" });
r = await lately();
const saleForm = form(r.find((x) => x.path === "/v1/checkout/sessions").body);
say(`  a destination charge: ${sale.amountTotal}, to the seller ${saleForm["payment_intent_data[transfer_data][destination]"] === seller.account.id}, the platform's fee ${saleForm["payment_intent_data[application_fee_amount]"]}`);
const tr = await post("/t/transfer", { account: seller.account.id, amount: 900, key: "tr-1" });
const back = await post("/t/transfer-back", { id: tr.id, amount: 400, key: "tr-1-back" });
say(`  a transfer of ${tr.amount}, ${back.reversed} of it taken back`);
const bal = await get(`/t/balance/${seller.account.id}`);
r = await lately();
say(`  the seller's balance: ${bal.available[0].amount} ${bal.available[0].currency}, asked with Stripe-Account ${r.at(-1).headers["stripe-account"] === seller.account.id}`);
say(`  an account the key cannot reach: ${(await get("/t/balance/acct_nobody")).kind}`);

say("-- a test clock: a month passes and the renewal is paid; another, and the card fails");
const clocked = await post("/t/clock", { at: 1772000000000, email: "di@shop.test", user: "u4" });
await fetch(standin + "/_stripe/card", { method: "POST", body: JSON.stringify({ customer: clocked.customer, id: "pm_card_visa_4" }) });
await post("/t/card-default", { customer: clocked.customer, pm: "pm_card_visa_4" });
const sub4 = await post("/t/subscribe", { customer: clocked.customer, plan: "pro_month", user: "u4", key: "sub-u4" });
await wait(300);
heardAt = (await settled()).heard.length;
const moved = await post("/t/clock-advance", { id: clocked.clock.id, to: (sub4.periodEnd + 86400000) });
await wait(400);
say(`  clock ${moved.status}; ${(await heardSince(heardAt)).filter((h) => h.includes("u4") || h.startsWith("invoice paid")).join(" | ")}`);
await fetch(standin + "/_stripe/card", { method: "POST", body: JSON.stringify({ customer: clocked.customer, id: "pm_card_fails" }) });
await post("/t/card-default", { customer: clocked.customer, pm: "pm_card_fails" });
heardAt = (await settled()).heard.length;
await post("/t/clock-advance", { id: clocked.clock.id, to: (sub4.periodEnd + 32 * 86400000) });
await wait(400);
say(`  ${(await heardSince(heardAt)).filter((h) => h.includes("u4")).join(" | ")}`);
st = await get("/t/standing/u4");
say(`  standing: ${st.access}, next ${st.next}, the invoice's page given ${st.url.startsWith(standin + "/i/")}, export ${st.export}`);

say("-- after downtime: events missed are read from Stripe's list");
await hook(false);
await post("/t/cancel", { id: sub3.id, atEnd: true });
await hook(true);
await wait(200);
let plan3 = await get("/t/plan/u3");
say(`  before: ends with its period ${plan3.plan.cancelAtPeriodEnd}`);
const caught = await post("/t/catchup", { since: Date.now() - 3600000 });
await settled();
plan3 = await get("/t/plan/u3");
say(`  caught up: ${caught.fresh > 0 ? "the missed events" : "nothing"}; ends with its period ${plan3.plan.cancelAtPeriodEnd}; again: ${(await post("/t/catchup", { since: Date.now() - 3600000 })).fresh} new`);
await lately();

say("-- a dispute: told, answered with evidence and a file, submitted");
heardAt = (await settled()).heard.length;
const dp = await (await fetch(standin + "/_stripe/dispute", { method: "POST", body: JSON.stringify({ payment: paid.id }) })).json();
await wait(300);
say(`  ${(await heardSince(heardAt)).join(" | ")}`);
const answered = await post("/t/dispute", { id: dp.id, text: "The order was delivered on 3 March.", submit: true });
r = await lately();
say(`  ${answered.status}, submitted ${answered.submitted}; the file uploaded as multipart ${r.some((x) => x.path === "/v1/files" && String(x.headers["content-type"]).startsWith("multipart/form-data"))}, named in the evidence ${form(standinPosts(r, "/v1/disputes/")[0].body)["evidence[receipt]"].startsWith("file_")}`);

say("-- an invoice of the program's own, and a payment link");
const inv = await post("/t/invoice", { customer: c3.customer, key: "setup-u3" });
say(`  ${inv.status} ${inv.total} ${inv.currency}, its page ${inv.url.startsWith(standin + "/i/")}, its pdf ${inv.pdf.endsWith("/pdf")}`);
const link = await post("/t/link", { plan: "pro_year", key: "link-pro-year" });
say(`  a link: ${link.active}, at the stand-in ${link.url.startsWith(standin + "/b/")}`);
h = await settled();
say(`  events kept: ${h.events.length}, all done ${h.events.every((e) => e.endsWith(" done"))}`);
