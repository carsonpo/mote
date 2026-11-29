// The PayPal extension against a stand-in PayPal (tests/all.sh real_svc_paypal): the shop of
// tests/svc_paypal/app.mote twice (one checking events by PayPal's verify call, one set to
// PAYPAL_VERIFY=cert, which checks each event's signature by the stand-in's certificate), tests/svc_standin.mjs
// paypal beside them. Each step calls one of the shop's
// /t/ routes, or has the stand-in send an event, signed as PayPal signs one, and prints what
// came of it and what the stand-in was sent.
//
//   node tests/svc_paypal.mjs <shop's port> <the cert shop's port> <stand-in's port>
const [shopPort, certPort, standinPort] = process.argv.slice(2);
const shop = `http://localhost:${shopPort}`;
const certShop = `http://localhost:${certPort}`;
const standin = `http://localhost:${standinPort}`;
const say = (...xs) => console.log(...xs);
const post = async (path, body, at = shop) => (await fetch(at + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const get = async (path, at = shop) => (await fetch(at + path)).json();
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
let seen = 0;
const lately = async () => {
  const all = await (await fetch(standin + "/_sent")).json();
  const out = all.slice(seen);
  seen = all.length;
  return out.filter((r) => !r.path.startsWith("/_paypal"));
};
const line = (r) => `${r.method} ${r.path}`;

say("-- a token, then an order: the buyer is sent to PayPal's page");
const o = await post("/t/order", { amount: 4500, currency: "USD", user: "u1", ref: "order-17", key: "order-17" });
let r = await lately();
say(`  ${r.map(line).join(" | ")}`);
say(`  token: Basic ${r[0].headers.authorization.startsWith("Basic ")}, a form ${r[0].headers["content-type"]}`);
const made = JSON.parse(r[1].body);
say(`  sent: intent ${made.intent}, ${made.purchase_units[0].amount.value} ${made.purchase_units[0].amount.currency_code}, custom_id ${made.purchase_units[0].custom_id}, invoice_id ${made.purchase_units[0].invoice_id}, return_url ${made.payment_source.paypal.experience_context.return_url}`);
say(`  bearer ${r[1].headers.authorization}, request id ${r[1].headers["paypal-request-id"]}, prefer ${r[1].headers.prefer}`);
say(`  made: ${o.status}, ${o.amount} ${o.currency}, for ${o.user}, approve at the stand-in ${o.approve.startsWith(standin + "/checkoutnow?token=")}`);

say("-- captured before the buyer approved: PayPal's words, with a kind");
let c = await post("/t/capture", { order: o.id });
say(`  ${c.failed} (${c.kind}, ${c.data.issue}, debug id given ${c.data.debug.startsWith("dbg")})`);
await lately();

say("-- approved, then captured twice (the buyer reloads): one capture");
await fetch(`${standin}/_paypal/approve/${o.id}`);
c = await post("/t/capture", { order: o.id });
const c2 = await post("/t/capture", { order: o.id });
r = await lately();
say(`  ${c.status}, capture ${c.captureStatus}, the same twice ${c.capture === c2.capture}, by ${c.email}`);
say(`  ${r.map(line).join(" | ")}; request ids ${[...new Set(r.filter((x) => x.method === "POST").map((x) => x.headers["paypal-request-id"]))].join(",")}`);

say("-- a declined way of paying: kind declined, and where to send the buyer again");
const d = await post("/t/order", { amount: 666, user: "u2" });
await fetch(`${standin}/_paypal/approve/${d.id}`);
const dc = await post("/t/capture", { order: d.id });
say(`  ${dc.failed} | ${dc.kind} | ${dc.data.issue} | again at the stand-in ${dc.data.approve.startsWith(standin + "/checkoutnow")}`);
const zero = await post("/t/order", { amount: 0 });
say(`  ${zero.failed} (${zero.kind})`);
await lately();

say("-- refunds: in part, the same key twice, then more than is left");
const re1 = await post("/t/refund", { capture: c.capture, amount: 1500, key: "refund-1" });
const re1b = await post("/t/refund", { capture: c.capture, amount: 1500, key: "refund-1" });
const re2 = await post("/t/refund", { capture: c.capture, amount: 4000, key: "refund-2" });
say(`  ${re1.status} ${re1.amount} ${re1.currency} of ${re1.capture === c.capture ? "the capture" : "?"}; the same refund twice ${re1.id === re1b.id}`);
say(`  ${re2.failed} (${re2.kind}, ${re2.data.issue})`);
await lately();

say("-- authorized, then taken in part and the rest let go");
const ao = await post("/t/order", { amount: 9000, intent: "AUTHORIZE", user: "u1" });
await fetch(`${standin}/_paypal/approve/${ao.id}`);
const au = await post("/t/authorize", { order: ao.id });
const take = await post("/t/take", { authorization: au.authorization, amount: 5000, final: false, key: "take-1" });
say(`  ${au.status}, authorization given ${au.authorization.startsWith("AUTH")}; taken ${take.status} ${take.amount}`);
say(`  the rest let go: ${(await post("/t/void", { authorization: au.authorization })).voided}; again: ${(await post("/t/void", { authorization: au.authorization })).voided}`);
await lately();

say("-- the token ends: got again once, and the call goes on");
await fetch(`${standin}/_paypal/expire`);
const again = await get(`/t/order/${o.id}`);
r = await lately();
say(`  ${again.status}; ${r.map((x) => `${line(x)} ${x.method === "GET" ? "" : ""}`.trim()).join(" | ")}`);

say("-- plans, page by page, typed");
for (const p of await get("/t/plans")) say(`  ${p.id}: ${p.name} ${p.amount} ${p.currency} a ${p.interval.toLowerCase()}${p.trial ? ", with a trial" : ""}`);
say(`  requests: ${(await lately()).map((x) => `${line(x)}?${x.query}`).join(" | ")}`);

say("-- a subscription: begun, approved at PayPal, suspended, activated, cancelled (twice)");
const s = await post("/t/subscribe", { plan: "P-PRO", user: "u1", email: "ada@shop.test" });
say(`  ${s.status}, approve given ${s.approve.includes("ba_token=")}, for ${s.user}`);
await fetch(`${standin}/_paypal/activate/${s.id}`);
say(`  ${(await get(`/t/subscription/${s.id}`)).status}`);
say(`  ${(await post("/t/sub/suspend", { id: s.id })).status}`);
say(`  ${(await post("/t/sub/activate", { id: s.id })).status}`);
const cancelled = await post("/t/sub/cancel", { id: s.id });
const twice = await post("/t/sub/cancel", { id: s.id });
say(`  ${cancelled.status}; twice: ${twice.status}`);
say(`  ${(await post("/t/subscribe", { plan: "P-NONE" })).failed}`);
await lately();

say("-- a payout batch, asked for twice with one ref: sent once");
const to = [{ email: "maker@shop.test", amount: 2500, currency: "USD", ref: "m1" }, { email: "nobody@shop.test", amount: 100, currency: "USD", ref: "m2" }];
const pb = await post("/t/payout", { ref: "week-48", to });
const pb2 = await post("/t/payout", { ref: "week-48", to });
const pbr = await get(`/t/payout/${pb.id}`);
say(`  ${pb.status}; the same batch twice ${pb.id === pb2.id}; then ${pbr.status}: ${pbr.items.map((i) => `${i.receiver} ${i.status} ${i.amount}`).join(", ")}`);
await lately();

// ---- Events
const settled = async (at = shop) => {
  for (let i = 0; i < 100; i++) {
    const h = await get("/t/heard", at);
    if (h.events.every((e) => e.endsWith(" done"))) return h;
    await wait(100);
  }
  return get("/t/heard", at);
};
let n = 0;
const event = (type, resource) => ({ id: `WH-STANDIN-${++n}`, create_time: new Date().toISOString(), resource_type: type.split(".")[1].toLowerCase(), event_type: type, summary: type, resource, links: [] });
const hook = async (e, more = {}, at = shop) => (await post("/_paypal/hook", { url: `${at}/paypal/webhook`, webhook: "WH-STANDIN-HOOK", event: e, ...more }, standin));

say("-- events, checked by PayPal's verify call: kept once, done by a job");
const paidEvent = event("PAYMENT.CAPTURE.COMPLETED", { id: c.capture, status: "COMPLETED", amount: { value: "45.00", currency_code: "USD" }, custom_id: "u1", invoice_id: "order-17", supplementary_data: { related_ids: { order_id: o.id } } });
let a = await hook(paidEvent);
say(`  ${a.status} ${a.body}`);
a = await hook(paidEvent);
say(`  again: ${a.status} ${a.body}`);
r = await lately();
say(`  asked: ${r.map(line).join(" | ")}; webhook_id ${JSON.parse(r[0].body).webhook_id}`);
say(`  signed for another webhook: ${(await hook(event("PAYMENT.CAPTURE.COMPLETED", {}), { forge: true })).body}`);
await lately();
let h = await settled();
say(`  given: ${h.given.map((g) => `${g.capture === c.capture ? "the capture" : g.capture} to ${g.user}, ${g.amount}`).join(" | ")}`);

say("-- an approved order whose buyer never came back is captured by the event");
const lost = await post("/t/order", { amount: 1200, user: "u3", key: "order-lost" });
await fetch(`${standin}/_paypal/approve/${lost.id}`);
await hook(event("CHECKOUT.ORDER.APPROVED", { id: lost.id, intent: "CAPTURE", status: "APPROVED" }));
await settled();
const lostNow = await get(`/t/order/${lost.id}`);
say(`  ${lostNow.status}, capture ${lostNow.captureStatus}; the page's capture after: ${(await post("/t/capture", { order: lost.id })).capture === lostNow.capture ? "the same one" : "another"}`);
await lately();

say("-- a subscription's events: read again from PayPal, whatever order they come in");
const s2 = await post("/t/subscribe", { plan: "P-PRO", user: "u1", email: "ada@shop.test" });
await fetch(`${standin}/_paypal/activate/${s2.id}`);
// (The event's copy says APPROVAL_PENDING, as an old one would: what is kept is what PayPal says now.)
await hook(event("BILLING.SUBSCRIPTION.ACTIVATED", { id: s2.id, status: "APPROVAL_PENDING", plan_id: "P-PRO" }));
await hook(event("BILLING.SUBSCRIPTION.PAYMENT.FAILED", { id: s2.id, status: "ACTIVE" }));
await hook(event("PAYMENT.CAPTURE.REFUNDED", { id: "REF9", status: "COMPLETED", amount: { value: "15.00", currency_code: "USD" }, links: [{ rel: "up", href: `${standin}/v2/payments/captures/${c.capture}`, method: "GET" }] }));
await hook(event("PAYMENT.CAPTURE.REVERSED", { id: c.capture, status: "REVERSED", amount: { value: "45.00", currency_code: "USD" } }));
h = await settled();
r = await lately();
say(`  read again: ${r.filter((x) => x.path.startsWith("/v1/billing/subscriptions/")).length} times`);
// (Jobs run side by side: what they heard is printed in order of its words.)
for (const w of [...h.heard].sort()) say(`  heard: ${w.replace(s2.id, "the subscription").replace(c.capture, "the capture")}`);
say(`  kept: ${h.subscriptions.map((x) => `${x.id === s2.id ? "the subscription" : "?"} ${x.status} ${x.plan} next ${x.nextBilling > 0}`).join(" | ")}; active ${h.active}`);
await post("/t/sub/cancel", { id: s2.id });
await hook(event("BILLING.SUBSCRIPTION.CANCELLED", { id: s2.id, status: "CANCELLED" }));
h = await settled();
say(`  cancelled: ${h.subscriptions[0].status}, still had until what was paid for ends: ${h.active}`);
say(`  events kept: ${h.events.length}, all done ${h.events.every((e) => e.endsWith(" done"))}`);
await lately();

say("-- PAYPAL_VERIFY=cert: the signature checked by the certificate, PayPal's verify call never asked");
const certEvent = event("PAYMENT.CAPTURE.COMPLETED", { id: "CAPX1", status: "COMPLETED", amount: { value: "1.50", currency_code: "USD" } });
say(`  signed: ${(await hook(certEvent, {}, certShop)).body}`);
say(`  again: ${(await hook(certEvent, {}, certShop)).body}`);
say(`  signed for another webhook: ${(await hook(event("PAYMENT.CAPTURE.COMPLETED", {}), { forge: true }, certShop)).body}`);
say(`  changed on the way: ${(await hook(event("PAYMENT.CAPTURE.COMPLETED", { id: "CAPX2", status: "COMPLETED" }), { tamper: true }, certShop)).body}`);
say(`  a certificate from elsewhere: ${(await hook(event("PAYMENT.CAPTURE.COMPLETED", {}), { certUrl: "https://evil.test/cert.pem" }, certShop)).body}`);
say(`  another alg: ${(await hook(event("PAYMENT.CAPTURE.COMPLETED", {}), { algo: "SHA1withRSA" }, certShop)).body}`);
r = await lately();
say(`  asked of the stand-in: ${[...new Set(r.map(line))].join(" | ")}`);
