// The Polar extension against a stand-in Polar (tests/all.sh real_svc_polar): the shop of
// tests/svc_polar/app.mote on one port, tests/svc_standin.mjs polar on another. Each step
// calls one of the shop's /t/ routes, or has the stand-in send an event signed as Standard
// Webhooks sign one, and prints what came of it and what the stand-in was sent.
//
//   node tests/svc_polar.mjs <shop's port> <stand-in's port>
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
  return out.filter((r) => !r.path.startsWith("/_polar"));
};
const line = (r) => `${r.method} ${r.path}${r.query ? "?" + decodeURIComponent(r.query) : ""}`;

say("-- products, page by page, typed");
for (const p of await get("/t/products")) say(`  ${p.id}: ${p.name} ${p.amount} ${p.currency}${p.recurring ? " a " + p.interval : ""}`);
let r = await lately();
say(`  requests: ${r.map(line).join(" | ")}`);
say(`  the token as a bearer ${r[0].headers.authorization === "Bearer polar_oat_standin_0123456789"}`);

say("-- a customer for an account, by its external_id: found, else made");
const c1 = await post("/t/customer", { user: "u1", email: "ada@shop.test" });
const c2 = await post("/t/customer", { user: "u1", email: "ada@shop.test" });
r = await lately();
say(`  the same twice ${c1.id === c2.id}, for ${c1.user}; ${r.map(line).join(" | ")}`);
const taken = await post("/t/customer", { user: "u9", email: "ada@shop.test" });
say(`  another account with that address: ${taken.failed} (${taken.kind}, ${taken.data.field})`);
await lately();

say("-- a checkout: Polar's page, for the account");
const ck = await post("/t/checkout", { products: ["prod-pro-month"], user: "u1", email: "ada@shop.test" });
r = await lately();
const sentC = JSON.parse(r[0].body);
say(`  ${ck.status}, url at the stand-in ${ck.url.startsWith(standin + "/checkout/")}, ${ck.total} ${ck.currency}, for ${ck.user}`);
say(`  sent: products ${JSON.stringify(sentC.products)}, customer_external_id ${sentC.customer_external_id}, success_url ${sentC.success_url}, metadata ${JSON.stringify(sentC.metadata)}; tried again ${r.length > 1}`);
const bad = await post("/t/checkout", { products: ["prod-gone"] });
say(`  ${bad.failed} | ${bad.kind} | ${bad.data.field}`);
const link = await post("/t/link", { products: ["prod-pro-month", "prod-pro-year"] });
say(`  a checkout link: ${link.label}, at the stand-in ${link.url.startsWith(standin)}`);
await lately();

// ---- Events
let n = 0;
const hook = async (type, data, more = {}) => post("/_polar/hook", { url: `${shop}/polar/webhook`, event: { type, timestamp: new Date().toISOString(), data }, ...more }, standin);
const settled = async () => {
  for (let i = 0; i < 100; i++) {
    const h = await get("/t/heard");
    if (h.events.every((e) => e.endsWith(" done"))) return h;
    await wait(100);
  }
  return get("/t/heard");
};

say("-- paid at Polar: the events, signed, kept once, done by a job");
const paid = await post(`/_polar/pay/${ck.id}`, {}, standin);
let a = await hook("order.paid", paid.order, { id: "msg_paid" });
say(`  ${a.status} ${a.body}`);
a = await hook("order.paid", paid.order, { id: "msg_paid" });
say(`  again: ${a.status} ${a.body}`);
// (The event's copy says incomplete, as an old one would: what is kept is what Polar says now.)
await hook("subscription.created", { ...paid.subscription, status: "incomplete" });
await hook("benefit_grant.created", { id: "grant-1", is_granted: true, benefit_id: "ben-export", customer: { external_id: "u1" } });
let h = await settled();
r = await lately();
say(`  given: ${h.given.map((g) => `${g.order === paid.order.id ? "the order" : g.order} to ${g.user}, ${g.total}`).join(" | ")}`);
// (Jobs run side by side: what they heard is printed in order of its words.)
for (const w of [...h.heard].sort()) say(`  heard: ${w.replace(paid.subscription.id, "the subscription")}`);
say(`  read again: ${r.map((x) => line(x).replace(paid.subscription.id, "<sub>")).join(" | ")}`);
say(`  active ${h.active}, may export ${h.canExport}, has a license key ${h.canKey}`);

say("-- what is refused");
const ev = { type: "order.paid", timestamp: new Date().toISOString(), data: { id: "o-x", status: "paid" } };
say(`  another secret: ${(await hook(ev.type, ev.data, { secret: "polar_whs_not_ours" })).body}`);
say(`  ten minutes old: ${(await hook(ev.type, ev.data, { ts: Math.floor(Date.now() / 1000) - 600 })).body}`);
say(`  the body changed: ${(await hook(ev.type, ev.data, { tamper: true })).body}`);
say(`  no signature: ${(await hook(ev.type, ev.data, { signature: "" })).body}`);
const ts = Math.floor(Date.now() / 1000);
const body = JSON.stringify(ev);
const right = crypto.createHmac("sha256", Buffer.from("polar_whs_standin_secret", "utf8")).update(`msg_rot.${ts}.${body}`).digest("base64");
say(`  two signatures, one of them right: ${(await post("/_polar/hook", { url: `${shop}/polar/webhook`, event: ev, id: "msg_rot", ts, signature: `v1,bm90IGl0 v1,${right}` }, standin)).status}`);
await settled();
await lately();

say("-- the subscription: upgraded, cancelled at its period's end, kept, revoked");
const sid = paid.subscription.id;
const up = await post("/t/sub/change", { id: sid, product: "prod-pro-year", proration: "prorate" });
r = await lately();
say(`  ${up.product} ${up.amount} a ${up.interval}; sent ${r[0].body}`);
say(`  ${(await post("/t/sub/change", { id: sid, product: "prod-pro-year", proration: "sometimes" })).failed}`);
const end = await post("/t/sub/cancel", { id: sid });
say(`  at the period's end: ${end.status}, ${end.cancelAtPeriodEnd}`);
const kept = await post("/t/sub/keep", { id: sid });
say(`  kept: ${kept.status}, ${kept.cancelAtPeriodEnd}`);
say(`  active subscriptions of the customer: ${(await get(`/t/subscriptions/${c1.id}`)).length}`);
await hook("subscription.updated", { id: sid, status: "active" });
await hook("customer.state_changed", { id: c1.id, external_id: "u1" });
h = await settled();
say(`  heard: ${h.heard.slice(-2).sort().join(" | ")}; has a license key now ${h.canKey}`);
const gone = await post("/t/sub/revoke", { id: sid });
say(`  revoked: ${gone.status}, ended ${gone.endedAt > 0}; again: ${(await post("/t/sub/revoke", { id: sid })).failed}`);
await hook("subscription.revoked", { id: sid });
await hook("benefit_grant.revoked", { id: "grant-1", is_revoked: true, benefit_id: "ben-export", customer: { external_id: "u1" } });
h = await settled();
say(`  heard: ${h.heard.slice(-2).sort().join(" | ")}; active ${h.active}, may export ${h.canExport}`);
await lately();

say("-- orders, an invoice, refunds in part and of what is left, the portal");
const orders = await get(`/t/orders/${c1.id}`);
say(`  ${orders.length} order: ${orders.map((o) => `${o.reason} ${o.status} ${o.total} (tax ${o.tax}) ${o.currency}`).join(", ")}`);
const oid = orders[0].id;
say(`  invoice at the stand-in: ${(await get(`/t/invoice/${oid}`)).url.endsWith(".pdf")}`);
const re1 = await post("/t/refund", { order: oid, amount: 500 });
const re2 = await post("/t/refund", { order: oid, amount: 0, reason: "satisfaction_guarantee", revoke: true });
const re3 = await post("/t/refund", { order: oid, amount: 100 });
say(`  ${re1.status} ${re1.amount}; the rest: ${re2.status} ${re2.amount}; more: ${re3.failed} (${re3.kind})`);
r = await lately();
say(`  sent: ${r.filter((x) => x.method === "POST").map((x) => x.body.replaceAll(oid, "<the order>")).join(" | ")}`);
await hook("order.refunded", { ...paid.order, status: "refunded", refunded_amount: paid.order.total_amount });
h = await settled();
say(`  heard: ${h.heard.at(-1)}`);
say(`  the portal: ${(await post("/t/portal", { user: "u1" })).url.includes("customer_session_token=")}; for nobody: ${(await post("/t/portal", { user: "nobody" })).url}`);
say(`  events kept: ${h.events.length}, all done ${h.events.every((e) => e.endsWith(" done"))}`);
