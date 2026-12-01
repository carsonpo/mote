// Stand-ins for the services the extensions speak to (tests/all.sh real_svc_*): each answers
// in the shape of the service's API, checks what it was sent the way the service would (the
// key, the body's type, the fields it needs), and keeps every request for the run to look at.
// Nothing here is the service, and nothing in the runs reaches the network.
//
//   node tests/svc_standin.mjs <service> <port>
//
// The run talks to it at:
//   GET  /_sent          every request so far: [{method, path, query, headers, body}]
//   POST /_next          {status, headers, json, times}: the next `times` requests (1 unless
//                        said) are answered so, whatever they were
// and, for the S3 store:
//   GET  /_s3/keys       what is kept: [{key, size, type}], and the uploads in parts not finished
//   POST /_s3/age?key=k&ms=n   what is kept at k (every key, without one) written n ms earlier
//   POST /_s3/refuse?key=k&times=n   the next n requests for k are answered 503 (SlowDown)
// With S3_LIKE_R2=1 in its surroundings, the store asks what Cloudflare R2 asks of an upload in
// parts: every part 5 MiB at least and all of one size but the last; and it refuses `x-amz-acl`.
// (A request's body over 1 MB is not kept in /_sent, only its length.)
//
// Node's own modules and nothing else.
import http from "node:http";
import crypto from "node:crypto";
import zlib from "node:zlib";

const [service, port] = process.argv.slice(2);
const sent = [];
let next = [];
let count = 0;
const id = (prefix) => `${prefix}_${String(++count).padStart(4, "0")}`;

const reply = (res, status, json, headers = {}) => {
  res.writeHead(status, { "content-type": "application/json", ...headers });
  res.end(json === undefined ? "" : JSON.stringify(json));
};

// A form as Stripe reads one: `a[b][0][c]=v` into nested records (a list for a key of digits).
const unform = (text) => {
  const out = {};
  for (const [key, value] of new URLSearchParams(text)) {
    const path = key.replace(/\]/g, "").split("[");
    let at = out;
    path.forEach((part, i) => {
      if (i === path.length - 1) at[part] = value;
      else at = at[part] ??= /^\d+$/.test(path[i + 1]) ? [] : {};
    });
  }
  return out;
};

// ---- Stripe (https://api.stripe.com, API version 2024-06-20)
//
// Besides the API, for the run: POST /_stripe/subscription (a subscription made as a checkout
// would make it), /_stripe/hook {url, secret, connectUrl, connectSecret} (where events are
// posted, signed as Stripe signs them), /_stripe/event {type, object, account, deliver} (an
// event made, kept in /v1/events, and posted unless deliver is false), /_stripe/card
// {customer, id} (a saved card), /_stripe/dispute {payment} (a dispute opened), /_stripe/set
// {id, …} (an object made to say what an event the run sends says).

const stripe = {
  key: "sk_test_standin_0123456789",
  objects: new Map(),
  // Idempotency-Key → {body, status, json}: the same key and body is the same answer; the same
  // key with another body is refused.
  done: new Map(),
  meters: [],
  meterEvents: new Map(),
  events: [],
  hook: {},
  clock: 1772000000,
};
const stripeError = (res, status, type, message, more = {}) =>
  reply(res, status, { error: { type, message, ...more } }, { "request-id": id("req") });

const stripePrices = [
  { id: "price_pro_month", object: "price", active: true, currency: "usd", unit_amount: 1200, type: "recurring", recurring: { interval: "month", interval_count: 1, usage_type: "licensed" }, product: "prod_pro", nickname: "Pro monthly", lookup_key: "pro_month", metadata: {} },
  { id: "price_pro_year", object: "price", active: true, currency: "usd", unit_amount: 12000, type: "recurring", recurring: { interval: "year", interval_count: 1, usage_type: "licensed" }, product: "prod_pro", nickname: "Pro yearly", lookup_key: null, metadata: {} },
  { id: "price_lamp", object: "price", active: true, currency: "usd", unit_amount: 4500, type: "one_time", recurring: null, product: "prod_lamp", nickname: null, lookup_key: null, metadata: {} },
];
const stripeProducts = { prod_pro: { id: "prod_pro", object: "product", name: "Pro", description: "Everything", active: true, metadata: {} }, prod_lamp: { id: "prod_lamp", object: "product", name: "A lamp", description: null, active: true, metadata: {} } };
const priceOf = (pid) => stripePrices.find((x) => x.id === pid);

// A signed event, kept for /v1/events, and posted to the shop's endpoint (the Connect one for
// a connected account's) unless `deliver` is false.
const stripeEvent = async (type, object, account, deliver = true) => {
  const e = { id: id("evt"), object: "event", api_version: "2024-06-20", created: Math.floor(Date.now() / 1000), type, livemode: false, data: { object }, ...(account ? { account } : {}) };
  stripe.events.unshift(e);
  const to = account ? stripe.hook.connectUrl : stripe.hook.url;
  const secret = account ? stripe.hook.connectSecret : stripe.hook.secret;
  if (deliver && to) {
    const body = JSON.stringify(e);
    const t = Math.floor(Date.now() / 1000);
    const sig = crypto.createHmac("sha256", secret).update(`${t}.${body}`).digest("hex");
    try {
      const a = await fetch(to, { method: "POST", headers: { "content-type": "application/json", "stripe-signature": `t=${t},v1=${sig}` }, body });
      sent.push({ method: "EVENT", path: to, query: "", headers: {}, body: `${type} ${a.status}` });
    } catch (err) {
      sent.push({ method: "EVENT", path: to, query: "", headers: {}, body: `${type} no answer` });
    }
  }
  return e;
};

const stripeInvoice = (customer, subscription, amount, status, more = {}) => {
  const n = id("in");
  const inv = { id: n, object: "invoice", number: `STANDIN-${count}`, customer, subscription, status, billing_reason: "subscription_cycle", total: amount, subtotal: amount, tax: 0, amount_due: amount, amount_paid: status === "paid" ? amount : 0, amount_remaining: status === "paid" ? 0 : amount, currency: "usd", attempt_count: status === "paid" ? 1 : 0, next_payment_attempt: null, hosted_invoice_url: `http://localhost:${port}/i/${n}`, invoice_pdf: `http://localhost:${port}/i/${n}/pdf`, created: Math.floor(Date.now() / 1000), lines: { object: "list", data: [] }, ...more };
  stripe.objects.set(n, inv);
  return inv;
};

const stripeSubscription = (customer, price, quantity, metadata) => {
  const p = priceOf(price) ?? stripePrices[0];
  const start = stripe.objects.get(customer)?.test_clock ? stripe.objects.get(stripe.objects.get(customer).test_clock).frozen_time : 1774000000;
  const s = { id: id("sub"), object: "subscription", customer, status: "active", currency: p.currency, cancel_at_period_end: false, cancel_at: null, canceled_at: null, current_period_start: start, current_period_end: start + 30 * 86400, trial_end: null, pause_collection: null, schedule: null, discounts: [], latest_invoice: null, metadata: metadata ?? {}, items: { object: "list", data: [{ id: id("si"), object: "subscription_item", quantity: Number(quantity ?? 1), price: { ...p } }] } };
  stripe.objects.set(s.id, s);
  return s;
};

// A subscription as answered: its latest invoice and its prices' products expanded when asked.
const stripeShowSub = (s, expand) => {
  const out = JSON.parse(JSON.stringify(s));
  if (expand.includes("latest_invoice") || expand.includes("latest_invoice.payment_intent")) out.latest_invoice = s.latest_invoice ? stripe.objects.get(s.latest_invoice) ?? s.latest_invoice : null;
  if (expand.includes("items.data.price.product")) for (const it of out.items.data) it.price.product = stripeProducts[it.price.product] ?? it.price.product;
  return out;
};

const expandOf = (f) => [].concat(f.expand ?? []);

const stripeHandle = async (req, res, path, query, form) => {
  if (req.method === "POST" && path === "/_stripe/subscription") {
    const body = JSON.parse(req.body);
    return reply(res, 200, stripeSubscription(body.customer, body.price, body.quantity, body.metadata));
  }
  // (What an event the run sends says, made so at the stand-in first: the shop reads it again.)
  if (req.method === "POST" && path === "/_stripe/set") {
    const b = JSON.parse(req.body);
    stripe.objects.set(b.id, { ...(stripe.objects.get(b.id) ?? {}), ...b });
    return reply(res, 200, stripe.objects.get(b.id));
  }
  if (req.method === "POST" && path === "/_stripe/hook") { stripe.hook = JSON.parse(req.body); return reply(res, 200, { ok: true }); }
  if (req.method === "POST" && path === "/_stripe/event") {
    const b = JSON.parse(req.body);
    const object = b.object?.id && stripe.objects.has(b.object.id) ? { ...stripe.objects.get(b.object.id), ...b.object } : b.object;
    return reply(res, 200, await stripeEvent(b.type, object, b.account, b.deliver !== false));
  }
  if (req.method === "POST" && path === "/_stripe/card") {
    const b = JSON.parse(req.body);
    stripe.objects.set(b.id, { id: b.id, object: "payment_method", type: "card", customer: b.customer, card: { brand: "visa", last4: b.id.includes("authentication") ? "3184" : "4242", exp_month: 12, exp_year: 2030 } });
    return reply(res, 200, { ok: true });
  }
  if (req.method === "POST" && path === "/_stripe/dispute") {
    const b = JSON.parse(req.body);
    const d = { id: id("dp"), object: "dispute", amount: 1500, currency: "usd", status: "needs_response", reason: "fraudulent", payment_intent: b.payment, charge: id("ch"), evidence: {}, evidence_details: { due_by: 1780000000, submission_count: 0 }, created: Math.floor(Date.now() / 1000) };
    stripe.objects.set(d.id, d);
    await stripeEvent("charge.dispute.created", d);
    return reply(res, 200, d);
  }
  if (req.headers.authorization !== `Bearer ${stripe.key}`)
    return stripeError(res, 401, "invalid_request_error", "Invalid API Key provided: sk_****");
  if (req.method === "POST" && path === "/v1/files") {
    if (!String(req.headers["content-type"]).startsWith("multipart/form-data; boundary=")) return stripeError(res, 400, "invalid_request_error", "a file is sent as multipart/form-data");
    if (!/name="purpose"\r\n\r\ndispute_evidence/.test(req.body)) return stripeError(res, 400, "invalid_request_error", "Missing required param: purpose.", { param: "purpose" });
    return reply(res, 200, { id: id("file"), object: "file", purpose: "dispute_evidence" });
  }
  if (req.method === "POST" && req.headers["content-type"] !== "application/x-www-form-urlencoded")
    return stripeError(res, 400, "invalid_request_error", "Stripe takes a form, not " + req.headers["content-type"]);
  if (req.method === "POST" && !req.headers["idempotency-key"])
    return stripeError(res, 400, "invalid_request_error", "this stand-in asks every POST for an Idempotency-Key");
  const acct = req.headers["stripe-account"];
  if (acct && !stripe.objects.has(acct)) return stripeError(res, 403, "invalid_request_error", `The provided key does not have access to account '${acct}' (or that account does not exist).`);
  const key = req.headers["idempotency-key"];
  if (key && stripe.done.has(key)) {
    const was = stripe.done.get(key);
    if (was.body !== req.body) return stripeError(res, 400, "idempotency_error", "Keys for idempotent requests can only be used with the same parameters they were first used with.");
    return reply(res, was.status, was.json, { "idempotent-replayed": "true" });
  }
  const answer = (status, json) => {
    if (key) stripe.done.set(key, { body: req.body, status, json });
    reply(res, status, json, { "request-id": id("req") });
  };
  const missing = (what, param = "id") => stripeError(res, 404, "invalid_request_error", `No such ${what}: '${parts[2]}'`, { param, code: "resource_missing" });
  const parts = path.split("/").filter(Boolean);
  const f = unform(req.method === "POST" ? req.body : query);
  const list = (rows, url) => {
    const limit = Number(f.limit ?? 10);
    let r = rows;
    if (f.starting_after) r = r.slice(r.findIndex((p) => p.id === f.starting_after) + 1);
    return answer(200, { object: "list", url, has_more: r.length > limit, data: r.slice(0, limit) });
  };

  // ---- Checkout and the portal
  if (req.method === "POST" && path === "/v1/checkout/sessions") {
    for (const need of ["mode", "success_url"]) if (!f[need]) return stripeError(res, 400, "invalid_request_error", `Missing required param: ${need}.`, { param: need });
    if (f.mode === "setup") {
      if (!f.currency && !f.payment_method_types) return stripeError(res, 400, "invalid_request_error", "currency is required in setup mode", { param: "currency" });
    } else if (!Array.isArray(f.line_items) || !f.line_items.length) return stripeError(res, 400, "invalid_request_error", "line_items is required", { param: "line_items" });
    for (const [i, item] of (f.line_items ?? []).entries()) {
      if (item.price && !priceOf(item.price)) return stripeError(res, 400, "invalid_request_error", `No such price: '${item.price}'`, { param: `line_items[${i}][price]`, code: "resource_missing" });
      if (!item.price && !item.price_data?.unit_amount) return stripeError(res, 400, "invalid_request_error", "a line item needs a price or price_data", { param: `line_items[${i}]` });
    }
    if (f.automatic_tax?.enabled === "true" && f.customer && f.customer_update?.address !== "auto") return stripeError(res, 400, "invalid_request_error", "Automatic tax calculation in Checkout requires a valid address on the Customer. Add a valid address to the Customer or set either `customer_update[address]` to 'auto' or `customer_update[shipping]` to 'auto' to save the address entered in Checkout to the Customer.", { param: "customer_update" });
    if (f.payment_intent_data?.transfer_data?.destination && !stripe.objects.has(f.payment_intent_data.transfer_data.destination)) return stripeError(res, 400, "invalid_request_error", `No such destination: '${f.payment_intent_data.transfer_data.destination}'`, { param: "payment_intent_data[transfer_data][destination]" });
    const total = (f.line_items ?? []).reduce((n, item) => n + Number(item.quantity ?? 1) * Number(item.price ? priceOf(item.price).unit_amount : item.price_data.unit_amount), 0);
    const s = { id: id("cs_test"), object: "checkout.session", url: `http://localhost:${port}/c/pay/${count}`, mode: f.mode, status: "open", payment_status: "unpaid", customer: f.customer ?? null, customer_email: f.customer_email ?? null, client_reference_id: f.client_reference_id ?? null, amount_total: total, currency: f.currency ?? "usd", metadata: f.metadata ?? {}, subscription: null, payment_intent: null, setup_intent: null, _asked: f };
    stripe.objects.set(s.id, s);
    const { _asked, ...shown } = s;
    return answer(200, shown);
  }
  if (parts[1] === "checkout" && parts[3] && req.method === "GET") {
    const s = stripe.objects.get(parts[3]);
    if (!s) return stripeError(res, 404, "invalid_request_error", `No such checkout.session: '${parts[3]}'`, { code: "resource_missing" });
    const { _asked, ...shown } = s;
    return answer(200, shown);
  }
  if (req.method === "POST" && path === "/v1/billing_portal/sessions") {
    if (!stripe.objects.has(f.customer)) return stripeError(res, 400, "invalid_request_error", `No such customer: '${f.customer}'`, { param: "customer", code: "resource_missing" });
    return answer(200, { id: id("bps"), object: "billing_portal.session", customer: f.customer, return_url: f.return_url, url: `http://localhost:${port}/p/session/${count}${f.flow_data?.type ? "/" + f.flow_data.type : ""}` });
  }

  // ---- Customers, their cards, tax ids, balance
  if (req.method === "POST" && path === "/v1/customers") {
    if (f.test_clock && !stripe.objects.has(f.test_clock)) return stripeError(res, 400, "invalid_request_error", `No such test clock: '${f.test_clock}'`, { param: "test_clock" });
    const c = { id: id("cus"), object: "customer", email: f.email ?? null, name: f.name ?? null, balance: 0, currency: null, address: null, invoice_settings: { default_payment_method: null }, test_clock: f.test_clock ?? null, metadata: f.metadata ?? {} };
    stripe.objects.set(c.id, c);
    return answer(200, c);
  }
  if (parts[1] === "customers" && parts[2]) {
    const c = stripe.objects.get(parts[2]);
    if (!c) return missing("customer");
    if (parts[3] === "payment_methods") return list([...stripe.objects.values()].filter((o) => o.object === "payment_method" && o.customer === c.id), path);
    if (parts[3] === "balance_transactions" && req.method === "POST") {
      c.balance += Number(f.amount);
      return answer(200, { id: id("cbtxn"), object: "customer_balance_transaction", amount: Number(f.amount), currency: f.currency, description: f.description ?? null, ending_balance: c.balance, type: "adjustment", created: Math.floor(Date.now() / 1000) });
    }
    if (parts[3] === "tax_ids" && req.method === "POST") {
      if (!/^[A-Z]{2}[0-9A-Z]{8,12}$/.test(f.value ?? "")) return stripeError(res, 400, "invalid_request_error", `Invalid value for ${f.type}.`, { param: "value", code: "tax_id_invalid" });
      return answer(200, { id: id("txi"), object: "tax_id", type: f.type, value: f.value, country: f.value.slice(0, 2), verification: { status: "pending" } });
    }
    if (req.method === "POST") {
      if (f.invoice_settings?.default_payment_method) {
        const pm = stripe.objects.get(f.invoice_settings.default_payment_method);
        if (!pm || pm.customer !== c.id) return stripeError(res, 400, "invalid_request_error", "The customer does not have a payment method with that ID.", { param: "invoice_settings[default_payment_method]" });
        c.invoice_settings.default_payment_method = pm.id;
      }
      if (f.address) c.address = { line1: null, line2: null, city: null, state: null, postal_code: null, country: null, ...f.address };
      if (f.name) c.name = f.name;
    }
    const shown = { ...c };
    if (expandOf(f).includes("tax")) shown.tax = { automatic_tax: c.address?.country ? "supported" : "unrecognized_location" };
    return answer(200, shown);
  }
  if (parts[1] === "charges" && parts[2]) return stripe.objects.has(parts[2]) ? answer(200, stripe.objects.get(parts[2])) : missing("charge");
  if (parts[1] === "payment_methods" && parts[3] === "detach") {
    const pm = stripe.objects.get(parts[2]);
    if (!pm) return missing("payment_method");
    pm.customer = null;
    return answer(200, pm);
  }

  // ---- Products and prices (kept by the program's plans: products by id, prices by lookup key)
  if (path === "/v1/products" && req.method === "POST") {
    if (f.id && stripeProducts[f.id]) return stripeError(res, 400, "invalid_request_error", `Product already exists.`, { param: "id", code: "resource_already_exists" });
    const p = { id: f.id ?? id("prod"), object: "product", name: f.name, description: f.description ?? null, active: true, tax_code: f.tax_code ?? null, metadata: f.metadata ?? {} };
    stripeProducts[p.id] = p;
    return answer(200, p);
  }
  if (parts[1] === "products" && parts[2]) {
    const p = stripeProducts[parts[2]];
    if (!p) return missing("product");
    if (req.method === "POST") {
      for (const k of ["name", "description", "tax_code"]) if (f[k] !== undefined) p[k] = f[k] || null;
      if (f.active !== undefined) p.active = f.active === "true";
      if (f.metadata) p.metadata = { ...p.metadata, ...f.metadata };
    }
    return answer(200, p);
  }
  if (path === "/v1/products" && req.method === "GET") return list(Object.values(stripeProducts).filter((p) => f.active === undefined || String(p.active) === f.active), path);
  if (path === "/v1/prices" && req.method === "POST") {
    if (!stripeProducts[f.product]) return stripeError(res, 400, "invalid_request_error", `No such product: '${f.product}'`, { param: "product", code: "resource_missing" });
    const holder = f.lookup_key && stripePrices.find((p) => p.lookup_key === f.lookup_key);
    if (holder && f.transfer_lookup_key !== "true") return stripeError(res, 400, "invalid_request_error", `A price (\`${holder.id}\`) already uses that lookup key.`, { param: "lookup_key" });
    if (holder) holder.lookup_key = null;
    if (f.recurring?.usage_type === "metered" && !stripe.meters.some((m) => m.id === f.recurring.meter)) return stripeError(res, 400, "invalid_request_error", "A metered price needs a meter (recurring[meter]).", { param: "recurring[meter]" });
    const options = f.currency_options ? Object.fromEntries(Object.entries({ ...f.currency_options, [f.currency]: { unit_amount: f.unit_amount } }).map(([c, o]) => [c, { unit_amount: Number(o.unit_amount) }])) : undefined;
    const p = { id: id("price"), object: "price", active: true, currency: f.currency, unit_amount: Number(f.unit_amount), type: f.recurring ? "recurring" : "one_time", recurring: f.recurring ? { interval: f.recurring.interval, interval_count: Number(f.recurring.interval_count ?? 1), usage_type: f.recurring.usage_type ?? "licensed", meter: f.recurring.meter ?? null } : null, product: f.product, nickname: f.nickname ?? null, lookup_key: f.lookup_key ?? null, tax_behavior: f.tax_behavior ?? "unspecified", metadata: f.metadata ?? {}, ...(options ? { currency_options: options } : {}) };
    stripePrices.push(p);
    return answer(200, p);
  }
  if (parts[1] === "prices" && parts[2]) {
    const p = priceOf(parts[2]);
    if (!p) return missing("price");
    if (req.method === "POST") {
      if (f.unit_amount !== undefined) return stripeError(res, 400, "invalid_request_error", "Received unknown parameter: unit_amount", { param: "unit_amount" });
      if (f.active !== undefined) p.active = f.active === "true";
      if (f.nickname !== undefined) p.nickname = f.nickname || null;
    }
    return answer(200, expandOf(f).includes("product") ? { ...p, product: stripeProducts[p.product] } : p);
  }
  if (path === "/v1/prices" && req.method === "GET") {
    const keys = f.lookup_keys ? [].concat(f.lookup_keys) : null;
    const rows = stripePrices.filter((p) => (!f.product || p.product === f.product) && (!keys || keys.includes(p.lookup_key)) && (f.active === undefined || String(p.active) === f.active));
    const show = rows.map((p) => (expandOf(f).includes("data.product") ? { ...p, product: stripeProducts[p.product] } : p));
    return list(show, path);
  }

  // ---- Meters and their events
  if (path === "/v1/billing/meters" && req.method === "GET") return list(stripe.meters, path);
  if (path === "/v1/billing/meters" && req.method === "POST") {
    if (stripe.meters.some((m) => m.event_name === f.event_name)) return stripeError(res, 400, "invalid_request_error", `A meter with event_name ${f.event_name} already exists.`, { param: "event_name" });
    const m = { id: id("mtr"), object: "billing.meter", display_name: f.display_name, event_name: f.event_name, status: "active", default_aggregation: { formula: f.default_aggregation?.formula }, customer_mapping: f.customer_mapping, value_settings: f.value_settings };
    stripe.meters.push(m);
    return answer(200, m);
  }
  if (path === "/v1/billing/meter_events" && req.method === "POST") {
    if (!stripe.meters.some((m) => m.event_name === f.event_name)) return stripeError(res, 400, "invalid_request_error", `No active meter was found for event_name '${f.event_name}'.`, { param: "event_name" });
    if (!stripe.objects.has(f.payload?.stripe_customer_id)) return stripeError(res, 400, "invalid_request_error", `No such customer: '${f.payload?.stripe_customer_id}'`, { param: "payload[stripe_customer_id]" });
    const at = Number(f.timestamp);
    const now = Date.now() / 1000;
    if (at < now - 35 * 86400 || at > now + 300) return stripeError(res, 400, "invalid_request_error", "Timestamp must be within the past 35 days and not more than 5 minutes in the future.", { param: "timestamp" });
    if (stripe.meterEvents.has(f.identifier)) return stripeError(res, 400, "invalid_request_error", `An event with identifier ${f.identifier} already exists.`, { param: "identifier" });
    stripe.meterEvents.set(f.identifier, { event: f.event_name, customer: f.payload.stripe_customer_id, value: Number(f.payload.value), at });
    return answer(200, { object: "billing.meter_event", event_name: f.event_name, identifier: f.identifier, payload: f.payload, timestamp: at });
  }
  if (parts[1] === "billing" && parts[4] === "event_summaries") {
    const m = stripe.meters.find((x) => x.id === parts[3]);
    if (!m) return missing("billing.meter");
    const sum = [...stripe.meterEvents.values()].filter((e) => e.event === m.event_name && e.customer === f.customer && e.at >= Number(f.start_time) && e.at < Number(f.end_time)).reduce((n, e) => n + e.value, 0);
    return list([{ id: id("mtrusg"), object: "billing.meter_event_summary", aggregated_value: sum, meter: m.id, start_time: Number(f.start_time), end_time: Number(f.end_time) }], path);
  }

  // ---- Subscriptions, their schedules, previews of their invoices
  if (path === "/v1/subscriptions" && req.method === "POST") {
    const c = stripe.objects.get(f.customer);
    if (!c) return stripeError(res, 400, "invalid_request_error", `No such customer: '${f.customer}'`, { param: "customer", code: "resource_missing" });
    for (const [i, it] of (f.items ?? []).entries()) {
      const p = priceOf(it.price);
      if (!p) return stripeError(res, 400, "invalid_request_error", `No such price: '${it.price}'`, { param: `items[${i}][price]` });
      if (p.recurring?.usage_type === "metered" && it.quantity !== undefined) return stripeError(res, 400, "invalid_request_error", "Quantity should not be specified where usage_type is `metered`. Remove quantity from `items[" + i + "]`.", { param: `items[${i}][quantity]` });
    }
    const s = stripeSubscription(c.id, f.items[0].price, f.items[0].quantity, f.metadata);
    s.items.data = f.items.map((it) => ({ id: id("si"), object: "subscription_item", quantity: it.quantity === undefined ? (priceOf(it.price).recurring?.usage_type === "metered" ? undefined : 1) : Number(it.quantity), price: { ...priceOf(it.price) } }));
    const pm = f.default_payment_method ?? c.invoice_settings.default_payment_method;
    const amount = s.items.data.reduce((n, it) => n + (it.quantity ?? 0) * it.price.unit_amount, 0);
    if (f.trial_period_days) { s.status = "trialing"; s.trial_end = s.current_period_start + Number(f.trial_period_days) * 86400; }
    else if (!pm) { s.status = "incomplete"; s.latest_invoice = stripeInvoice(c.id, s.id, amount, "open").id; }
    else if (pm.includes("authentication")) { s.status = "incomplete"; const inv = stripeInvoice(c.id, s.id, amount, "open"); inv.payment_intent = { id: id("pi"), client_secret: `pi_secret_${count}`, status: "requires_action" }; s.latest_invoice = inv.id; }
    else s.latest_invoice = stripeInvoice(c.id, s.id, amount, "paid").id;
    if (f.discounts) s.discounts = f.discounts.map((d) => ({ id: id("di"), coupon: d.coupon ?? null, promotion_code: d.promotion_code ?? null }));
    await stripeEvent("customer.subscription.created", s);
    return answer(200, stripeShowSub(s, expandOf(f)));
  }
  if (parts[1] === "subscriptions" && parts[2]) {
    const s = stripe.objects.get(parts[2]);
    if (!s) return missing("subscription");
    if (parts[3] === "discount" && req.method === "DELETE") { s.discounts = []; return answer(200, { object: "discount", deleted: true }); }
    if (parts[3] === "resume") {
      if (s.status !== "paused") return stripeError(res, 400, "invalid_request_error", "Only a paused subscription can be resumed.");
      s.status = "active";
      s.current_period_start = Math.floor(Date.now() / 1000);
      s.current_period_end = s.current_period_start + 30 * 86400;
      return answer(200, stripeShowSub(s, expandOf(f)));
    }
    if (req.method === "DELETE") { s.status = "canceled"; s.canceled_at = 1775000000; s.cancellation_details = f.cancellation_details ?? null; }
    if (req.method === "POST") {
      if (f.payment_behavior === "pending_if_incomplete" && f.cancel_at_period_end !== undefined) return stripeError(res, 400, "invalid_request_error", "The parameter cancel_at_period_end cannot be used with payment_behavior=pending_if_incomplete.", { param: "cancel_at_period_end" });
      if (f.cancel_at_period_end !== undefined) s.cancel_at_period_end = f.cancel_at_period_end === "true";
      if (f.cancellation_details) s.cancellation_details = f.cancellation_details;
      if (f.pause_collection !== undefined) {
        if (f.pause_collection === "") s.pause_collection = null;
        else if (!["void", "keep_as_draft", "mark_uncollectible"].includes(f.pause_collection.behavior)) return stripeError(res, 400, "invalid_request_error", "Invalid pause_collection[behavior].", { param: "pause_collection[behavior]" });
        else s.pause_collection = { behavior: f.pause_collection.behavior, resumes_at: f.pause_collection.resumes_at ? Number(f.pause_collection.resumes_at) : null };
      }
      if (f.discounts) s.discounts = f.discounts.map((d) => ({ id: id("di"), coupon: d.coupon ?? null, promotion_code: d.promotion_code ?? null }));
      for (const item of f.items ?? []) {
        const at = s.items.data.find((x) => x.id === item.id);
        if (!at) return stripeError(res, 400, "invalid_request_error", `No such subscription item: '${item.id}'`, { param: "items[0][id]" });
        if (item.price && !priceOf(item.price)) return stripeError(res, 400, "invalid_request_error", `No such price: '${item.price}'`, { param: "items[0][price]" });
        if (item.price) at.price = { ...priceOf(item.price) };
        if (item.quantity) at.quantity = Number(item.quantity);
      }
      if (f.items && f.proration_behavior === "always_invoice") s.latest_invoice = stripeInvoice(s.customer, s.id, 950, "paid", { billing_reason: "subscription_update" }).id;
      if (f.items || f.pause_collection !== undefined || f.cancel_at_period_end !== undefined) await stripeEvent("customer.subscription.updated", s);
    }
    return answer(200, stripeShowSub(s, expandOf(f)));
  }
  if (path === "/v1/subscriptions" && req.method === "GET") return list([...stripe.objects.values()].filter((o) => o.object === "subscription" && o.customer === f.customer), path);
  if (path === "/v1/subscription_schedules" && req.method === "POST") {
    const s = stripe.objects.get(f.from_subscription);
    if (!s) return stripeError(res, 400, "invalid_request_error", `No such subscription: '${f.from_subscription}'`, { param: "from_subscription" });
    if (s.schedule) return stripeError(res, 400, "invalid_request_error", `You cannot migrate a subscription that is already attached to a schedule: \`${s.schedule}\`.`);
    const sch = { id: id("sub_sched"), object: "subscription_schedule", subscription: s.id, end_behavior: "release", current_phase: { start_date: s.current_period_start, end_date: s.current_period_end }, phases: [{ start_date: s.current_period_start, end_date: s.current_period_end, items: s.items.data.map((i) => ({ price: i.price.id, quantity: i.quantity })) }] };
    stripe.objects.set(sch.id, sch);
    s.schedule = sch.id;
    return answer(200, sch);
  }
  if (parts[1] === "subscription_schedules" && parts[2]) {
    const sch = stripe.objects.get(parts[2]);
    if (!sch) return missing("subscription_schedule");
    if (parts[3] === "release") { stripe.objects.get(sch.subscription).schedule = null; sch.status = "released"; return answer(200, sch); }
    if (req.method === "POST") {
      if (f.phases && Number(f.phases[0].start_date) !== sch.current_phase.start_date) return stripeError(res, 400, "invalid_request_error", "You can not modify the start date of the current phase.", { param: "phases[0][start_date]" });
      if (f.phases) sch.phases = f.phases;
      if (f.end_behavior) sch.end_behavior = f.end_behavior;
    }
    return answer(200, sch);
  }
  if (path === "/v1/invoices/create_preview" && req.method === "POST") {
    const s = stripe.objects.get(f.subscription);
    if (!s) return stripeError(res, 400, "invalid_request_error", `No such subscription: '${f.subscription}'`, { param: "subscription" });
    const asked = f.subscription_details?.items?.[0];
    const old = s.items.data[0];
    const next = asked?.price ? priceOf(asked.price) : old.price;
    if (!next) return stripeError(res, 400, "invalid_request_error", `No such price: '${asked.price}'`, { param: "subscription_details[items][0][price]" });
    const q = Number(asked?.quantity ?? old.quantity);
    // (Half the period is left, in the stand-in.)
    const lines = asked ? [{ id: id("il"), amount: -Math.round(old.price.unit_amount * old.quantity / 2), currency: "usd", description: `Unused time on ${old.price.nickname ?? old.price.id}`, proration: true, quantity: old.quantity, price: old.price }, { id: id("il"), amount: Math.round(next.unit_amount * q / 2), currency: "usd", description: `Remaining time on ${next.nickname ?? next.id}`, proration: true, quantity: q, price: next }] : [];
    if (f.subscription_details?.proration_behavior !== "always_invoice") lines.push({ id: id("il"), amount: next.unit_amount * q, currency: "usd", description: next.nickname ?? next.id, proration: false, quantity: q, price: next });
    const total = lines.reduce((n, l) => n + l.amount, 0);
    return answer(200, { id: "upcoming_in_standin", object: "invoice", customer: s.customer, subscription: s.id, status: "draft", total, subtotal: total, tax: 0, amount_due: Math.max(0, total), currency: "usd", lines: { object: "list", data: lines }, subscription_proration_date: Number(f.subscription_details?.proration_date ?? 0) });
  }

  // ---- Invoices
  if (path === "/v1/invoices" && req.method === "POST") {
    if (!stripe.objects.has(f.customer)) return stripeError(res, 400, "invalid_request_error", `No such customer: '${f.customer}'`, { param: "customer" });
    if (f.collection_method === "send_invoice" && !f.days_until_due) return stripeError(res, 400, "invalid_request_error", "Missing required param: days_until_due.", { param: "days_until_due" });
    return answer(200, stripeInvoice(f.customer, null, 0, "draft", { billing_reason: "manual", collection_method: f.collection_method, description: f.description ?? null }));
  }
  if (path === "/v1/invoiceitems" && req.method === "POST") {
    const inv = stripe.objects.get(f.invoice);
    if (!inv || inv.status !== "draft") return stripeError(res, 400, "invalid_request_error", "An item can be added to a draft invoice only.", { param: "invoice" });
    const amount = f.price ? priceOf(f.price).unit_amount * Number(f.quantity ?? 1) : Number(f.amount);
    inv.lines.data.push({ id: id("il"), amount, currency: "usd", description: f.description ?? null, proration: false, quantity: Number(f.quantity ?? 1) });
    inv.total += amount; inv.subtotal += amount; inv.amount_due += amount; inv.amount_remaining += amount;
    return answer(200, { id: id("ii"), object: "invoiceitem", invoice: inv.id, amount });
  }
  if (parts[1] === "invoices" && parts[2]) {
    const inv = stripe.objects.get(parts[2]);
    if (!inv) return missing("invoice");
    if (parts[3] === "finalize") { if (inv.status !== "draft") return stripeError(res, 400, "invalid_request_error", "This invoice is already finalized."); inv.status = "open"; }
    if (parts[3] === "void") { if (inv.status !== "open") return stripeError(res, 400, "invalid_request_error", "You can only void an open invoice."); inv.status = "void"; }
    if (parts[3] === "pay") { if (inv.status !== "open") return stripeError(res, 400, "invalid_request_error", "Invoice is already paid."); inv.status = "paid"; inv.amount_paid = inv.amount_due; inv.amount_remaining = 0; }
    return answer(200, inv);
  }
  if (path === "/v1/invoices" && req.method === "GET") return list([...stripe.objects.values()].filter((o) => o.object === "invoice" && o.customer === f.customer && (!f.status || o.status === f.status)).reverse(), path);
  if (path === "/v1/credit_notes" && req.method === "POST") {
    const inv = stripe.objects.get(f.invoice);
    if (!inv) return stripeError(res, 400, "invalid_request_error", `No such invoice: '${f.invoice}'`, { param: "invoice" });
    if (Number(f.amount) > inv.total) return stripeError(res, 400, "invalid_request_error", "The sum of credit amount, refund amount and out of band amount must equal the credit note amount.", { param: "amount" });
    return answer(200, { id: id("cn"), object: "credit_note", number: `${inv.number}-CN-01`, invoice: inv.id, amount: Number(f.amount), credit_amount: Number(f.credit_amount ?? 0), currency: "usd", status: "issued", reason: f.reason ?? null, pdf: `http://localhost:${port}/cn.pdf` });
  }

  // ---- Coupons and promotion codes
  if (path === "/v1/coupons" && req.method === "POST") {
    if (!f.percent_off && !f.amount_off) return stripeError(res, 400, "invalid_request_error", "Must specify either amount_off or percent_off.");
    const c = { id: f.id ?? id("coupon"), object: "coupon", name: f.name ?? null, percent_off: f.percent_off ? Number(f.percent_off) : null, amount_off: f.amount_off ? Number(f.amount_off) : null, currency: f.currency ?? null, duration: f.duration, duration_in_months: f.duration_in_months ? Number(f.duration_in_months) : null, valid: true, times_redeemed: 0 };
    stripe.objects.set(c.id, c);
    return answer(200, c);
  }
  if (path === "/v1/promotion_codes" && req.method === "POST") {
    const c = stripe.objects.get(f.coupon);
    if (!c) return stripeError(res, 400, "invalid_request_error", `No such coupon: '${f.coupon}'`, { param: "coupon" });
    const p = { id: id("promo"), object: "promotion_code", code: f.code, coupon: c, active: true, times_redeemed: 0, max_redemptions: f.max_redemptions ? Number(f.max_redemptions) : null, expires_at: f.expires_at ? Number(f.expires_at) : null };
    stripe.objects.set(p.id, p);
    return answer(200, p);
  }
  if (path === "/v1/promotion_codes" && req.method === "GET") return list([...stripe.objects.values()].filter((o) => o.object === "promotion_code" && (!f.code || o.code === f.code)), path);

  // ---- Payments: payment intents, setup intents, refunds, links, disputes, balance, payouts
  if (req.method === "POST" && path === "/v1/payment_intents") {
    if (!(Number(f.amount) > 0)) return stripeError(res, 400, "invalid_request_error", "This value must be greater than or equal to 1.", { param: "amount" });
    if (f.amount === "666") return stripeError(res, 402, "card_error", "Your card was declined.", { code: "card_declined", decline_code: "generic_decline" });
    const p = { id: id("pi"), object: "payment_intent", amount: Number(f.amount), amount_received: 0, currency: f.currency, customer: f.customer ?? null, payment_method: f.payment_method ?? null, status: "requires_payment_method", client_secret: `pi_secret_${count}`, application_fee_amount: f.application_fee_amount ? Number(f.application_fee_amount) : null, transfer_data: f.transfer_data ?? null, transfer_group: f.transfer_group ?? null, latest_charge: null, metadata: f.metadata ?? {} };
    if (f.confirm === "true") {
      const pm = stripe.objects.get(f.payment_method);
      if (!pm || pm.customer !== f.customer) return stripeError(res, 400, "invalid_request_error", "The provided PaymentMethod was previously used with a PaymentIntent without Customer attachment, or does not belong to this customer.", { param: "payment_method" });
      if (pm.id.includes("authentication") && f.off_session === "true") {
        p.status = "requires_payment_method";
        stripe.objects.set(p.id, p);
        return answer(402, { error: { type: "card_error", code: "authentication_required", message: "Your card was declined. This transaction requires authentication.", decline_code: "authentication_required", payment_intent: p, payment_method: pm } });
      }
      p.status = "succeeded"; p.amount_received = p.amount; p.latest_charge = id("ch");
    }
    stripe.objects.set(p.id, p);
    return answer(200, p);
  }
  if (parts[1] === "payment_intents" && parts[2]) {
    const p = stripe.objects.get(parts[2]);
    if (!p) return missing("payment_intent");
    if (parts[3] === "cancel") p.status = "canceled";
    return answer(200, p);
  }
  if (req.method === "POST" && path === "/v1/setup_intents") {
    if (!stripe.objects.has(f.customer)) return stripeError(res, 400, "invalid_request_error", `No such customer: '${f.customer}'`, { param: "customer" });
    return answer(200, { id: id("seti"), object: "setup_intent", status: "requires_payment_method", customer: f.customer, usage: f.usage, client_secret: `seti_secret_${count}`, payment_method: null });
  }
  if (req.method === "POST" && path === "/v1/refunds") {
    const p = stripe.objects.get(f.payment_intent);
    if (!p) return stripeError(res, 400, "invalid_request_error", `No such payment_intent: '${f.payment_intent}'`, { param: "payment_intent" });
    if (f.reverse_transfer === "true" && !p.transfer_data) return stripeError(res, 400, "invalid_request_error", "reverse_transfer is for a destination charge.", { param: "reverse_transfer" });
    return answer(200, { id: id("re"), object: "refund", amount: Number(f.amount ?? p.amount), currency: p.currency, payment_intent: p.id, charge: id("ch"), status: "succeeded", reason: f.reason ?? null });
  }
  if (req.method === "POST" && path === "/v1/payment_links") {
    for (const [i, item] of (f.line_items ?? []).entries()) if (!priceOf(item.price)) return stripeError(res, 400, "invalid_request_error", `No such price: '${item.price}'`, { param: `line_items[${i}][price]` });
    const l = { id: id("plink"), object: "payment_link", url: `http://localhost:${port}/b/${count}`, active: true, metadata: f.metadata ?? {} };
    stripe.objects.set(l.id, l);
    return answer(200, l);
  }
  if (parts[1] === "disputes") {
    if (!parts[2]) return list([...stripe.objects.values()].filter((o) => o.object === "dispute").map((d) => (expandOf(f).includes("data.charge") ? { ...d, charge: { id: d.charge, customer: null } } : d)), path);
    const d = stripe.objects.get(parts[2]);
    if (!d) return missing("dispute");
    if (parts[3] === "close") d.status = "lost";
    else if (req.method === "POST") {
      if (!["needs_response", "warning_needs_response"].includes(d.status)) return stripeError(res, 400, "invalid_request_error", "This dispute is already closed or under review.");
      d.evidence = { ...d.evidence, ...(f.evidence ?? {}) };
      if (f.submit === "true") { d.status = "under_review"; d.evidence_details.submission_count += 1; }
    }
    return answer(200, d);
  }
  if (path === "/v1/balance") return answer(200, { object: "balance", available: [{ currency: "usd", amount: acct ? 4200 : 98000 }], pending: [{ currency: "usd", amount: 1500 }], instant_available: acct ? [] : [{ currency: "usd", amount: 50000 }] });
  if (path === "/v1/payouts" && req.method === "GET") return list([{ id: id("po"), object: "payout", amount: 9000, currency: "usd", status: "paid", arrival_date: 1775100000, method: "standard", failure_code: null, failure_message: null, created: 1775000000 }], path);
  if (path === "/v1/payouts" && req.method === "POST") return answer(200, { id: id("po"), object: "payout", amount: Number(f.amount), currency: f.currency, status: "pending", arrival_date: 1775200000, method: f.method ?? "standard", created: Math.floor(Date.now() / 1000) });

  // ---- Connect: accounts, onboarding, transfers
  if (path === "/v1/accounts" && req.method === "POST") {
    if (!["express", "standard", "custom"].includes(f.type) && !f.controller) return stripeError(res, 400, "invalid_request_error", "Missing required param: type.", { param: "type" });
    const a = { id: id("acct"), object: "account", type: f.type, country: f.country ?? "US", email: f.email ?? null, charges_enabled: false, payouts_enabled: false, details_submitted: false, capabilities: Object.fromEntries(Object.keys(f.capabilities ?? {}).map((c) => [c, "inactive"])), requirements: { currently_due: ["external_account", "tos_acceptance.date", "tos_acceptance.ip"], past_due: [], eventually_due: [], disabled_reason: "requirements.past_due", current_deadline: null }, metadata: f.metadata ?? {} };
    stripe.objects.set(a.id, a);
    return answer(200, a);
  }
  if (parts[1] === "accounts" && parts[2]) {
    const a = stripe.objects.get(parts[2]);
    if (!a) return missing("account");
    if (parts[3] === "login_links") return answer(200, { object: "login_link", url: `http://localhost:${port}/express/${a.id}` });
    return answer(200, a);
  }
  if (path === "/v1/account_links" && req.method === "POST") {
    const a = stripe.objects.get(f.account);
    if (!a) return stripeError(res, 400, "invalid_request_error", `No such account: '${f.account}'`, { param: "account" });
    if (!f.return_url || !f.refresh_url) return stripeError(res, 400, "invalid_request_error", "Missing required param: refresh_url.", { param: "refresh_url" });
    if (a.type === "standard" && f.type === "account_update") return stripeError(res, 400, "invalid_request_error", "You cannot create `account_update` type Account Links for Standard accounts.", { param: "type" });
    // (The seller finishes onboarding there: in the stand-in, at once.)
    Object.assign(a, { charges_enabled: true, payouts_enabled: true, details_submitted: true, requirements: { currently_due: [], past_due: [], eventually_due: [], disabled_reason: null, current_deadline: null }, capabilities: Object.fromEntries(Object.keys(a.capabilities).map((c) => [c, "active"])) });
    setTimeout(() => stripeEvent("account.updated", a, a.id), 50);
    return answer(200, { object: "account_link", url: `http://localhost:${port}/setup/${a.id}/${f.type}`, expires_at: Math.floor(Date.now() / 1000) + 300 });
  }
  if (path === "/v1/account_sessions" && req.method === "POST") return answer(200, { object: "account_session", account: f.account, client_secret: `accs_secret_${count}`, components: f.components });
  if (path === "/v1/transfers" && req.method === "POST") {
    if (!stripe.objects.has(f.destination)) return stripeError(res, 400, "invalid_request_error", `No such destination: '${f.destination}'`, { param: "destination" });
    const t = { id: id("tr"), object: "transfer", amount: Number(f.amount), amount_reversed: 0, currency: f.currency, destination: f.destination, source_transaction: f.source_transaction ?? null, transfer_group: f.transfer_group ?? null, metadata: {} };
    stripe.objects.set(t.id, t);
    return answer(200, t);
  }
  if (parts[1] === "transfers" && parts[2]) {
    const t = stripe.objects.get(parts[2]);
    if (!t) return missing("transfer");
    if (parts[3] === "reversals") {
      const n = Number(f.amount ?? t.amount - t.amount_reversed);
      if (n > t.amount - t.amount_reversed) return stripeError(res, 400, "invalid_request_error", "Reversal amount exceeds the transfer amount.", { param: "amount" });
      t.amount_reversed += n;
      return answer(200, { id: id("trr"), object: "transfer_reversal", amount: n, transfer: t.id });
    }
    return answer(200, t);
  }

  // ---- Test clocks: moved on, each subscription of their customers renewed for each period
  // passed, with its invoice and its events.
  if (path === "/v1/test_helpers/test_clocks" && req.method === "POST") {
    const c = { id: id("clock"), object: "test_helpers.test_clock", name: f.name ?? null, frozen_time: Number(f.frozen_time), status: "ready" };
    stripe.objects.set(c.id, c);
    return answer(200, c);
  }
  if (parts[1] === "test_helpers" && parts[3]) {
    const c = stripe.objects.get(parts[3]);
    if (!c) return missing("test_clock");
    if (req.method === "DELETE") { stripe.objects.delete(c.id); return answer(200, { id: c.id, deleted: true }); }
    if (parts[4] === "advance") {
      const to = Number(f.frozen_time);
      if (to <= c.frozen_time) return stripeError(res, 400, "invalid_request_error", "The test clock can only move forward.", { param: "frozen_time" });
      c.status = "advancing";
      c.frozen_time = to;
      setTimeout(async () => {
        for (const s of [...stripe.objects.values()].filter((o) => o.object === "subscription" && stripe.objects.get(o.customer)?.test_clock === c.id && o.status !== "canceled")) {
          while (s.current_period_end <= to) {
            if (s.cancel_at_period_end) { s.status = "canceled"; s.canceled_at = s.current_period_end; await stripeEvent("customer.subscription.deleted", s); break; }
            const pm = stripe.objects.get(s.customer).invoice_settings.default_payment_method ?? "";
            const amount = s.items.data.reduce((n, it) => n + (it.quantity ?? 0) * it.price.unit_amount, 0);
            s.current_period_start = s.current_period_end;
            s.current_period_end += 30 * 86400;
            const inv = stripeInvoice(s.customer, s.id, amount, pm.includes("fails") ? "open" : "paid", pm.includes("fails") ? { attempt_count: 1, next_payment_attempt: s.current_period_start + 3 * 86400 } : {});
            s.latest_invoice = inv.id;
            if (pm.includes("fails")) s.status = "past_due";
            await stripeEvent(pm.includes("fails") ? "invoice.payment_failed" : "invoice.paid", inv);
            await stripeEvent("customer.subscription.updated", s);
          }
        }
        c.status = "ready";
      }, 300);
    }
    return answer(200, c);
  }

  // ---- Events: what was made, newest first, from a moment on
  if (path === "/v1/events" && req.method === "GET") {
    const since = Number(f.created?.gte ?? 0);
    return list(stripe.events.filter((e) => e.created >= since && (acct ? e.account === acct : !e.account)), path);
  }
  return stripeError(res, 404, "invalid_request_error", `Unrecognized request URL (${req.method}: ${path}).`);
};

// ---- Resend (https://api.resend.com)

const resendKey = "re_standin_0123456789";
const resendDone = new Map();
const resendEmails = new Map();
const resendCheck = (e) => {
  for (const need of ["from", "to", "subject"]) if (!e[need]) return `The \`${need}\` field is missing.`;
  if (!e.html && !e.text) return "Missing `html` or `text` field.";
  if (!/@shop\.test>?$/.test(e.from)) return `The ${String(e.from).split("@")[1].replace(">", "")} domain is not verified. Please, add and verify your domain on https://resend.com/domains`;
  for (const t of e.tags ?? []) if (!/^[A-Za-z0-9_-]+$/.test(t.name) || !/^[A-Za-z0-9_-]+$/.test(t.value)) return "Tags should only contain ASCII letters, numbers, underscores, or dashes.";
  return "";
};
const resendHandle = (req, res, path) => {
  if (req.headers.authorization !== `Bearer ${resendKey}`) return reply(res, 401, { statusCode: 401, name: "missing_api_key", message: "Missing API key in the authorization header." });
  const key = req.headers["idempotency-key"];
  if (key && resendDone.has(key)) return reply(res, 200, resendDone.get(key));
  const answer = (json) => { if (key) resendDone.set(key, json); reply(res, 200, json); };
  if (req.method === "POST" && path === "/emails") {
    const e = JSON.parse(req.body);
    const wrong = resendCheck(e);
    if (wrong) return reply(res, 422, { statusCode: 422, name: "validation_error", message: wrong });
    const made = { id: crypto.randomUUID() };
    resendEmails.set(made.id, { ...e, last_event: e.scheduled_at ? "scheduled" : "sent" });
    return answer(made);
  }
  if (req.method === "POST" && path === "/emails/batch") {
    const es = JSON.parse(req.body);
    for (const e of es) {
      const wrong = resendCheck(e) || (e.attachments || e.scheduled_at ? "attachments and scheduled_at are not supported in a batch" : "");
      if (wrong) return reply(res, 422, { statusCode: 422, name: "validation_error", message: wrong });
    }
    return answer({ data: es.map((e) => { const id = crypto.randomUUID(); resendEmails.set(id, e); return { id }; }) });
  }
  const cancel = path.match(/^\/emails\/([^/]+)\/cancel$/);
  if (req.method === "POST" && cancel) {
    const e = resendEmails.get(cancel[1]);
    if (!e) return reply(res, 404, { statusCode: 404, name: "not_found", message: "Email not found" });
    if (e.last_event !== "scheduled") return reply(res, 422, { statusCode: 422, name: "validation_error", message: "Only scheduled emails can be canceled." });
    e.last_event = "canceled";
    return answer({ object: "email", id: cancel[1] });
  }
  return reply(res, 404, { statusCode: 404, name: "not_found", message: "The requested endpoint does not exist." });
};

// ---- Cloudflare Email Service (https://api.cloudflare.com/client/v4)

const cloudflareToken = "cf_standin_0123456789";
const cloudflareHandle = (req, res, path) => {
  const fail = (status, code, message) => reply(res, status, { success: false, errors: [{ code, message }], messages: [], result: null });
  if (req.headers.authorization !== `Bearer ${cloudflareToken}`) return fail(401, 10000, "Authentication error");
  const m = path.match(/^\/client\/v4\/accounts\/([^/]+)\/email\/sending\/send$/);
  if (req.method !== "POST" || !m) return fail(404, 7003, "No route for that URI");
  if (m[1] !== "acc_standin") return fail(403, 10000, "Authentication error");
  const e = JSON.parse(req.body);
  const to = [e.to].flat().filter(Boolean);
  if (!e.from || !to.length || !e.subject || (!e.html && !e.text)) return fail(400, 10001, "email.sending.error.invalid_request_schema");
  // (Words of the stand-in's own: Cloudflare's for this were not to hand.)
  if (!/@shop\.test>?$/.test(e.from)) return fail(403, 10200, "the stand-in: that sender's domain is not one of this account's");
  for (const a of e.attachments ?? []) if (!a.filename || !a.content || !a.type) return fail(400, 10001, "email.sending.error.invalid_request_schema");
  const bounce = to.filter((t) => t.startsWith("gone@"));
  return reply(res, 200, { success: true, errors: [], messages: [], result: { delivered: to.filter((t) => !bounce.includes(t)), queued: [], permanent_bounces: bounce, message_id: `<${crypto.randomUUID()}@shop.test>` } });
};

// ---- Replicate (https://api.replicate.com)
//
// Models it has: "acme/echo" (version v-echo-1: streams its prompt back word by word, done
// at once), "acme/art" (version v-art-2: ends a second after it is begun, gives a file),
// "acme/broken" (version v-broken-1: fails). A webhook is sent, signed as Standard Webhooks
// sign, to the address a prediction asked for, when it ends.

const replicateToken = "r8_standin_0123456789";
const replicateSecret = "whsec_cmVwbGljYXRlLXN0YW5kaW4tc2VjcmV0";
const predictions = new Map();
const replicateModels = { "v-echo-1": "acme/echo", "v-art-2": "acme/art", "v-broken-1": "acme/broken" };
const replicateShown = (p) => { const { reads, hooked, made, ...shown } = p; return shown; };
const replicateHook = async (p) => {
  if (!p.webhook || p.hooked) return;
  p.hooked = true;
  const body = JSON.stringify(replicateShown(p));
  const id = `msg_${p.id}`;
  const stamp = String(Math.floor(Date.now() / 1000));
  const sig = crypto.createHmac("sha256", Buffer.from(replicateSecret.slice(6), "base64")).update(`${id}.${stamp}.${body}`).digest("base64");
  try {
    const a = await fetch(p.webhook, { method: "POST", headers: { "content-type": "application/json", "webhook-id": id, "webhook-timestamp": stamp, "webhook-signature": `v1,${sig}` }, body });
    sent.push({ method: "HOOK", path: p.webhook, query: "", headers: {}, body: `${a.status} ${await a.text()}` });
  } catch (e) {
    sent.push({ method: "HOOK", path: p.webhook, query: "", headers: {}, body: `no answer: ${e.message}` });
  }
};
const replicateStep = (p) => {
  if (["succeeded", "failed", "canceled"].includes(p.status)) return;
  p.reads += 1;
  const model = p.model;
  if (model === "acme/broken") { p.status = "failed"; p.error = "the stand-in's broken model always fails"; }
  else if (model === "acme/echo" || Date.now() - p.made >= 1000) {
    p.status = "succeeded";
    p.output = model === "acme/echo" ? String(p.input.prompt ?? "").split(" ").map((w, i) => (i ? " " : "") + w) : [`http://localhost:${port}/delivery/${p.id}/out.png`];
    p.metrics = { predict_time: 1.25 };
  } else p.status = "processing";
  if (p.status !== "processing") { p.completed_at = new Date().toISOString(); replicateHook(p); }
};
const replicateHandle = (req, res, path) => {
  const fail = (status, title, detail) => reply(res, status, { title, detail, status });
  if (path.startsWith("/delivery/")) { res.writeHead(200, { "content-type": "image/png" }); return res.end(Buffer.from("\x89PNG stand-in")); }
  const streamed = path.match(/^\/stream\/([^/]+)$/);
  if (streamed) {
    const p = predictions.get(streamed[1]);
    res.writeHead(200, { "content-type": "text/event-stream" });
    const words = String(p?.input.prompt ?? "").split(" ");
    words.forEach((w, i) => res.write(`event: output\nid: ${i}\ndata: ${i ? " " : ""}${w}\n\n`));
    return res.end("event: done\ndata: {}\n\n");
  }
  if (req.headers.authorization !== `Bearer ${replicateToken}`) return fail(401, "Unauthenticated", "You did not pass a valid authentication token");
  if (req.method === "POST" && path === "/v1/files") {
    if (!String(req.headers["content-type"]).startsWith("multipart/form-data; boundary=")) return fail(400, "Bad request", "a file is sent as multipart/form-data");
    const name = req.body.match(/name="content"; filename="([^"]+)"/)?.[1];
    if (!name) return fail(400, "Bad request", "the part is named content");
    return reply(res, 201, { id: "file_1", name, size: req.raw.length, urls: { get: `http://localhost:${port}/v1/files/file_1` } });
  }
  let m = path.match(/^\/v1\/models\/([^/]+\/[^/]+)\/predictions$/);
  if (req.method === "POST" && (path === "/v1/predictions" || m)) {
    const b = JSON.parse(req.body);
    const model = m ? m[1] : replicateModels[b.version];
    if (!model || (m && !Object.values(replicateModels).includes(model))) return fail(422, "Invalid version or not permitted", "The specified version does not exist (or perhaps you don't have permission to use it?)");
    if (!b.input || typeof b.input !== "object") return fail(422, "Input validation failed", "- input: input is required");
    const id = `pred_${String(predictions.size + 1).padStart(3, "0")}`;
    const p = { id, model, version: b.version ?? "latest", input: b.input, status: "starting", output: null, error: null, logs: "", metrics: {}, webhook: b.webhook ?? null, urls: { get: `http://localhost:${port}/v1/predictions/${id}`, cancel: `http://localhost:${port}/v1/predictions/${id}/cancel`, stream: model === "acme/echo" ? `http://localhost:${port}/stream/${id}` : undefined }, reads: 0 };
    p.made = Date.now();
    predictions.set(id, p);
    // (A long one ends by itself after a second, and sends its webhook then.)
    if (model === "acme/art") setTimeout(() => replicateStep(p), 1000);
    // (With `Prefer: wait`, a model that is done at once is answered done.)
    if (/^wait/.test(req.headers.prefer ?? "") && model !== "acme/art") replicateStep(p);
    return reply(res, 201, replicateShown(p));
  }
  m = path.match(/^\/v1\/predictions\/([^/]+)(\/cancel)?$/);
  if (m) {
    const p = predictions.get(m[1]);
    if (!p) return fail(404, "Not found", "The requested resource could not be found.");
    if (m[2] && req.method === "POST") { if (!["succeeded", "failed"].includes(p.status)) { p.status = "canceled"; replicateHook(p); } }
    else replicateStep(p);
    return reply(res, 200, replicateShown(p));
  }
  return fail(404, "Not found", "The requested resource could not be found.");
};

// ---- An S3-compatible store (path style: /<bucket>/<key>), which checks every signature for
// itself: SigV4 worked out again here, from the request as it arrived, with Node's crypto.

const s3 = { id: "standin-key-id", secret: "standin-secret-0123456789", region: "auto", bucket: "shop", objects: new Map(), uploads: new Map(), ranges: [], refuse: new Map() };
const s3Enc = (t, slash) => {
  const out = encodeURIComponent(t).replace(/[!'()*]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
  return slash ? out.replace(/%2F/g, "/") : out;
};
const hmac = (k, d) => crypto.createHmac("sha256", k).update(d).digest();
const sha = (d) => crypto.createHash("sha256").update(d).digest("hex");
const s3Xml = (res, status, xml, headers = {}) => { res.writeHead(status, { "content-type": "application/xml", ...headers }); res.end(`<?xml version="1.0" encoding="UTF-8"?>${xml}`); };
const s3Err = (res, status, code, message) => s3Xml(res, status, `<Error><Code>${code}</Code><Message>${message}</Message></Error>`);
// The signature this request should carry, from its own method, path, query and headers.
const s3Expected = (req, path, params, signedNames, stamp, payload) => {
  const day = stamp.slice(0, 8);
  const scope = `${day}/${s3.region}/s3/aws4_request`;
  const query = [...params].filter(([k]) => k !== "X-Amz-Signature").map(([k, v]) => [s3Enc(k), s3Enc(v)]).sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : a[1] < b[1] ? -1 : 1)).map(([k, v]) => `${k}=${v}`).join("&");
  const headers = signedNames.map((n) => `${n}:${String(req.headers[n] ?? "").trim().replace(/\s+/g, " ")}\n`).join("");
  const canonical = [req.method, s3Enc(decodeURIComponent(path), true), query, headers, signedNames.join(";"), payload].join("\n");
  const toSign = ["AWS4-HMAC-SHA256", stamp, scope, sha(canonical)].join("\n");
  const key = hmac(hmac(hmac(hmac("AWS4" + s3.secret, day), s3.region), "s3"), "aws4_request");
  return { signature: hmac(key, toSign).toString("hex"), scope };
};
const s3Handle = (req, res, path, query) => {
  const params = new URLSearchParams(query);
  let stamp, signedNames, given, payload;
  if (params.has("X-Amz-Signature")) {
    stamp = params.get("X-Amz-Date");
    signedNames = params.get("X-Amz-SignedHeaders").split(";");
    given = params.get("X-Amz-Signature");
    payload = "UNSIGNED-PAYLOAD";
    const age = (Date.now() - Date.parse(stamp.replace(/(\d{4})(\d\d)(\d\d)T(\d\d)(\d\d)(\d\d)Z/, "$1-$2-$3T$4:$5:$6Z"))) / 1000;
    if (age > Number(params.get("X-Amz-Expires"))) return s3Err(res, 403, "AccessDenied", "Request has expired");
    if (!params.get("X-Amz-Credential").startsWith(s3.id + "/")) return s3Err(res, 403, "InvalidAccessKeyId", "The AWS Access Key Id you provided does not exist in our records.");
  } else {
    const auth = String(req.headers.authorization ?? "");
    const m = auth.match(/^AWS4-HMAC-SHA256 Credential=([^/]+)\/[^,]+, SignedHeaders=([^,]+), Signature=([0-9a-f]{64})$/);
    if (!m) return s3Err(res, 403, "AccessDenied", "No signature: the request is not signed with SigV4");
    if (m[1] !== s3.id) return s3Err(res, 403, "InvalidAccessKeyId", "The AWS Access Key Id you provided does not exist in our records.");
    stamp = req.headers["x-amz-date"];
    signedNames = m[2].split(";");
    given = m[3];
    payload = req.headers["x-amz-content-sha256"];
    if (payload !== sha(req.raw)) return s3Err(res, 400, "XAmzContentSHA256Mismatch", "The provided 'x-amz-content-sha256' header does not match what was computed.");
  }
  if (!signedNames.includes("host")) return s3Err(res, 403, "AccessDenied", "host is not signed");
  const want = s3Expected(req, path, params, signedNames, stamp, payload);
  if (want.signature !== given && process.env.S3_DEBUG) console.error(JSON.stringify({ path, query, headers: req.headers }));
  if (want.signature !== given) return s3Err(res, 403, "SignatureDoesNotMatch", "The request signature we calculated does not match the signature you provided. Check your key and signing method.");
  const [, bucket, ...rest] = path.split("/");
  const key = decodeURIComponent(rest.join("/"));
  if (bucket !== s3.bucket) return s3Err(res, 404, "NoSuchBucket", "The specified bucket does not exist");
  if (s3.refuse.get(key) > 0) {
    s3.refuse.set(key, s3.refuse.get(key) - 1);
    return s3Err(res, 503, "SlowDown", "Please reduce your request rate.");
  }
  if (process.env.S3_LIKE_R2 && req.headers["x-amz-acl"]) return s3Err(res, 501, "NotImplemented", "x-amz-acl is not implemented");
  const etag = (data) => `"${crypto.createHash("md5").update(data).digest("hex")}"`;
  if (req.method === "GET" && key === "" && params.get("list-type") === "2") {
    const prefix = params.get("prefix") ?? "";
    // (Two keys a page at most, so that a list of three is read in two.)
    const most = Math.min(2, Number(params.get("max-keys") ?? 1000));
    let keys = [...s3.objects.keys()].filter((k) => k.startsWith(prefix)).sort();
    const after = params.get("continuation-token");
    if (after) keys = keys.filter((k) => k > after);
    const page = keys.slice(0, most);
    const more = keys.length > most;
    const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
    return s3Xml(res, 200, `<ListBucketResult><Name>${bucket}</Name><Prefix>${esc(prefix)}</Prefix><KeyCount>${page.length}</KeyCount><IsTruncated>${more}</IsTruncated>${more ? `<NextContinuationToken>${esc(page.at(-1))}</NextContinuationToken>` : ""}${page.map((k) => { const o = s3.objects.get(k); return `<Contents><Key>${esc(k)}</Key><LastModified>${o.at}</LastModified><ETag>${o.etag.replace(/"/g, "&quot;")}</ETag><Size>${o.data.length}</Size></Contents>`; }).join("")}</ListBucketResult>`);
  }
  if (req.method === "POST" && params.has("uploads")) {
    const id = `upload-${s3.uploads.size + 1}`;
    s3.uploads.set(id, { key, type: req.headers["content-type"], parts: [] });
    return s3Xml(res, 200, `<InitiateMultipartUploadResult><Bucket>${bucket}</Bucket><Key>${key}</Key><UploadId>${id}</UploadId></InitiateMultipartUploadResult>`);
  }
  if (params.has("uploadId")) {
    const up = s3.uploads.get(params.get("uploadId"));
    if (!up) return s3Err(res, 404, "NoSuchUpload", "The specified upload does not exist.");
    if (req.method === "PUT") {
      const n = Number(params.get("partNumber"));
      up.parts[n] = { data: req.raw, etag: etag(req.raw) };
      res.writeHead(200, { etag: up.parts[n].etag });
      return res.end();
    }
    if (req.method === "DELETE") { s3.uploads.delete(params.get("uploadId")); res.writeHead(204); return res.end(); }
    if (req.method === "POST") {
      const asked = [...req.body.matchAll(/<PartNumber>(\d+)<\/PartNumber><ETag>([^<]+)<\/ETag>/g)];
      for (const [, n, e] of asked) if (up.parts[n]?.etag !== e.replace(/&quot;/g, '"')) return s3Err(res, 400, "InvalidPart", `part ${n} is not one that was sent`);
      if (process.env.S3_LIKE_R2) {
        const sizes = asked.map(([, n]) => up.parts[n].data.length);
        if (sizes.slice(0, -1).some((n) => n < 5 * 1024 * 1024)) return s3Err(res, 400, "EntityTooSmall", "Your proposed upload is smaller than the minimum allowed object size.");
        if (sizes.slice(0, -1).some((n) => n !== sizes[0]) || sizes.at(-1) > sizes[0]) return s3Err(res, 400, "InvalidPart", "All non-trailing parts must have the same length.");
      }
      const data = Buffer.concat(asked.map(([, n]) => up.parts[n].data));
      const whole = `"${crypto.createHash("md5").update(data).digest("hex")}-${asked.length}"`;
      s3.objects.set(key, { data, type: up.type ?? "application/octet-stream", etag: whole, at: new Date().toISOString() });
      s3.uploads.delete(params.get("uploadId"));
      return s3Xml(res, 200, `<CompleteMultipartUploadResult><Key>${key}</Key><ETag>${whole.replace(/"/g, "&quot;")}</ETag></CompleteMultipartUploadResult>`);
    }
  }
  if (req.method === "PUT") {
    s3.objects.set(key, { data: req.raw, type: req.headers["content-type"] ?? "application/octet-stream", etag: etag(req.raw), at: new Date().toISOString() });
    res.writeHead(200, { etag: etag(req.raw) });
    return res.end();
  }
  const o = s3.objects.get(key);
  if (req.method === "DELETE") { s3.objects.delete(key); res.writeHead(204); return res.end(); }
  if (!o) { if (req.method === "HEAD") { res.writeHead(404); return res.end(); } return s3Err(res, 404, "NoSuchKey", "The specified key does not exist."); }
  const headers = { "content-type": o.type, "content-length": o.data.length, etag: o.etag, "last-modified": new Date(o.at).toUTCString(), "accept-ranges": "bytes" };
  if (params.get("response-content-disposition")) headers["content-disposition"] = params.get("response-content-disposition");
  // A piece (`Range: bytes=a-b`, `bytes=a-`, `bytes=-n`), as S3 answers one: 206, or 416 past the end.
  const range = /^bytes=(\d*)-(\d*)$/.exec(String(req.headers.range ?? ""));
  if (range && req.method === "GET" && (range[1] !== "" || range[2] !== "")) {
    const size = o.data.length;
    const from = range[1] === "" ? Math.max(0, size - Number(range[2])) : Number(range[1]);
    const to = range[1] === "" || range[2] === "" ? size - 1 : Math.min(Number(range[2]), size - 1);
    if (from > to || from >= size) { res.writeHead(416, { "content-range": `bytes */${size}` }); return res.end(); }
    s3.ranges.push(`${from}-${to}`);
    res.writeHead(206, { ...headers, "content-length": to - from + 1, "content-range": `bytes ${from}-${to}/${size}` });
    return res.end(o.data.subarray(from, to + 1));
  }
  res.writeHead(200, headers);
  return res.end(req.method === "HEAD" ? undefined : o.data);
};

// ---- Anthropic's Messages API and an OpenAI-style Chat Completions API (the same scripted
// model behind both): given a `weather` tool and a question that names a city, it calls the
// tool for it; given the tool's result, it answers with it; else it answers the last thing
// said, word by word when asked to stream.

const aiKeys = { anthropic: "sk-ant-standin-0123456789", openai: "sk-standin-0123456789" };
const aiAnswer = (said, hasTool, results) => {
  if (results.length) return { text: `It is ${results.join(" and ")}.`, calls: [] };
  const city = said.match(/weather in (\w+)/i)?.[1];
  if (hasTool && city) return { text: "Let me look.", calls: [{ id: `toolu_${city.toLowerCase()}`, name: "weather", input: { city } }] };
  return { text: `You said: ${said}`, calls: [] };
};
const sse = (res, events) => {
  res.writeHead(200, { "content-type": "text/event-stream" });
  for (const e of events) res.write(e.raw ?? `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`);
  res.end();
};
const anthropicHandle = (req, res, path) => {
  const fail = (status, type, message) => reply(res, status, { type: "error", error: { type, message } });
  if (req.headers["x-api-key"] !== aiKeys.anthropic) return fail(401, "authentication_error", "invalid x-api-key");
  if (req.headers["anthropic-version"] !== "2026-10-21") return fail(400, "invalid_request_error", "anthropic-version: the stand-in takes 2026-10-21");
  if (req.method !== "POST" || path !== "/v1/messages") return fail(404, "not_found_error", "Not found");
  const b = JSON.parse(req.body);
  if (!b.model || !b.max_tokens || !Array.isArray(b.messages)) return fail(400, "invalid_request_error", "model, max_tokens and messages are required");
  if (b.temperature !== undefined) return fail(400, "invalid_request_error", "temperature: not taken by this model");
  const last = b.messages.at(-1);
  if (last.role !== "user") return fail(400, "invalid_request_error", "the last message is the user's");
  const results = Array.isArray(last.content) ? last.content.filter((c) => c.type === "tool_result").map((c) => c.content) : [];
  const said = typeof last.content === "string" ? last.content : "";
  if (said.includes("refuse")) return reply(res, 200, { id: "msg_r", type: "message", role: "assistant", model: b.model, content: [], stop_reason: "refusal", stop_details: { type: "refusal", category: "cyber", explanation: "the stand-in declines" }, usage: { input_tokens: 5, output_tokens: 0 } });
  // (The model's own thinking block must come back as it went: the next turn checks for it.)
  if (results.length && !b.messages.some((m) => m.role === "assistant" && Array.isArray(m.content) && m.content.some((c) => c.type === "thinking" && c.signature === "sig-standin"))) return fail(400, "invalid_request_error", "the assistant turn was not sent back as it came: its thinking block is missing");
  const a = aiAnswer(said, (b.tools ?? []).some((t) => t.name === "weather"), results);
  const blocks = [{ type: "thinking", thinking: "", signature: "sig-standin" }, { type: "text", text: a.text }, ...a.calls.map((c) => ({ type: "tool_use", ...c }))];
  const stop = a.calls.length ? "tool_use" : "end_turn";
  if (!b.stream) return reply(res, 200, { id: "msg_1", type: "message", role: "assistant", model: b.model, content: blocks, stop_reason: stop, usage: { input_tokens: 10, output_tokens: 7 } });
  const ev = [{ type: "message_start", message: { id: "msg_1", model: b.model, usage: { input_tokens: 10, output_tokens: 1 } } }, { raw: ": a comment the stream may hold\n\n" }, { type: "ping" }];
  blocks.forEach((bl, i) => {
    if (bl.type === "thinking") { ev.push({ type: "content_block_start", index: i, content_block: { type: "thinking", thinking: "" } }, { type: "content_block_delta", index: i, delta: { type: "signature_delta", signature: bl.signature } }); }
    if (bl.type === "text") { ev.push({ type: "content_block_start", index: i, content_block: { type: "text", text: "" } }); bl.text.split(/(?<= )/).forEach((w) => ev.push({ type: "content_block_delta", index: i, delta: { type: "text_delta", text: w } })); }
    if (bl.type === "tool_use") { const j = JSON.stringify(bl.input); ev.push({ type: "content_block_start", index: i, content_block: { type: "tool_use", id: bl.id, name: bl.name, input: {} } }, { type: "content_block_delta", index: i, delta: { type: "input_json_delta", partial_json: j.slice(0, 5) } }, { type: "content_block_delta", index: i, delta: { type: "input_json_delta", partial_json: j.slice(5) } }); }
    ev.push({ type: "content_block_stop", index: i });
  });
  ev.push({ type: "message_delta", delta: { stop_reason: stop }, usage: { output_tokens: 7 } }, { type: "message_stop" });
  return sse(res, ev);
};
const openaiHandle = (req, res, path) => {
  const fail = (status, message, type) => reply(res, status, { error: { message, type, code: null } });
  if (req.headers.authorization !== `Bearer ${aiKeys.openai}`) return fail(401, "Incorrect API key provided.", "invalid_request_error");
  if (req.method !== "POST" || path !== "/v1/chat/completions") return fail(404, "Not found", "invalid_request_error");
  const b = JSON.parse(req.body);
  if (!b.model) return fail(400, "you must provide a model parameter", "invalid_request_error");
  const last = b.messages.at(-1);
  const results = b.messages.slice(b.messages.findLastIndex((m) => m.role === "assistant") + 1).filter((m) => m.role === "tool").map((m) => m.content);
  const said = last.role === "user" ? last.content : "";
  const a = aiAnswer(said, (b.tools ?? []).some((t) => t.function?.name === "weather"), results);
  const calls = a.calls.map((c) => ({ id: c.id.replace("toolu", "call"), type: "function", function: { name: c.name, arguments: JSON.stringify(c.input) } }));
  const finish = calls.length ? "tool_calls" : "stop";
  if (!b.stream) return reply(res, 200, { id: "chatcmpl-1", object: "chat.completion", model: b.model, choices: [{ index: 0, message: { role: "assistant", content: a.text, tool_calls: calls.length ? calls : undefined }, finish_reason: finish }], usage: { prompt_tokens: 10, completion_tokens: 7 } });
  const chunk = (delta, finish_reason = null) => ({ raw: `data: ${JSON.stringify({ id: "chatcmpl-1", object: "chat.completion.chunk", model: b.model, choices: [{ index: 0, delta, finish_reason }] })}\n\n` });
  const ev = [chunk({ role: "assistant", content: "" })];
  a.text.split(/(?<= )/).forEach((w) => ev.push(chunk({ content: w })));
  calls.forEach((c, i) => { ev.push(chunk({ tool_calls: [{ index: i, id: c.id, type: "function", function: { name: c.function.name, arguments: c.function.arguments.slice(0, 4) } }] }), chunk({ tool_calls: [{ index: i, function: { arguments: c.function.arguments.slice(4) } }] })); });
  ev.push(chunk({}, finish), { raw: `data: ${JSON.stringify({ id: "chatcmpl-1", choices: [], usage: { prompt_tokens: 10, completion_tokens: 7 } })}\n\n` }, { raw: "data: [DONE]\n\n" });
  return sse(res, ev);
};

// ---- OpenAI's Responses API (with embeddings) and Google's Gemini API, the same scripted model
// as above behind each; asked for an answer in a schema, it writes a recipe that holds to it.

const aiRecipe = { title: "Soup", minutes: 20, steps: ["chop", "boil"], note: null };
const aiVector = (text) => { const v = new Array(8).fill(0); for (const w of text.toLowerCase().split(/\W+/).filter((w) => w.length > 2)) v[[...w.slice(0, 5)].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 1000003, 7) % 8] += 1; return v; };
const responsesKey = "sk-standin-0123456789";
const responsesHandle = (req, res, path) => {
  const fail = (status, message, type, headers) => reply(res, status, { error: { message, type, code: null } }, headers);
  if (req.headers.authorization !== `Bearer ${responsesKey}`) return fail(401, "Incorrect API key provided.", "invalid_request_error");
  const b = JSON.parse(req.body || "{}");
  if (req.method === "POST" && path === "/v1/embeddings") return reply(res, 200, { object: "list", model: b.model, data: [b.input].flat().map((t, index) => ({ object: "embedding", index, embedding: aiVector(t) })), usage: { prompt_tokens: 4, total_tokens: 4 } });
  if (req.method !== "POST" || path !== "/v1/responses") return fail(404, "Not found", "invalid_request_error");
  if (!b.model || !Array.isArray(b.input)) return fail(400, "model and input are required", "invalid_request_error");
  const items = b.input;
  const lastCall = items.findLastIndex((i) => i.type === "function_call");
  const results = lastCall >= 0 ? items.slice(lastCall + 1).filter((i) => i.type === "function_call_output").map((i) => i.output) : [];
  if (results.length && !items.some((i) => i.type === "reasoning" && i.id === "rs_standin")) return fail(400, "the reasoning item of the turn before was not sent back", "invalid_request_error");
  const lastUser = items.findLast((i) => i.role === "user");
  const said = lastUser?.content?.find((c) => c.type === "input_text")?.text ?? "";
  const fmt = b.text?.format;
  if (fmt && (fmt.type !== "json_schema" || fmt.strict !== true || !fmt.schema.required.includes("note"))) return fail(400, "text.format: a strict json_schema with every field required", "invalid_request_error");
  const a = fmt ? { text: JSON.stringify(aiRecipe), calls: [] } : aiAnswer(said, (b.tools ?? []).some((t) => t.type === "function" && t.name === "weather"), results);
  const output = [{ type: "reasoning", id: "rs_standin", summary: [] }, ...(a.text ? [{ type: "message", id: "msg_1", role: "assistant", status: "completed", content: [{ type: "output_text", text: a.text, annotations: [] }] }] : []), ...a.calls.map((c) => ({ type: "function_call", id: `fc_${c.input.city}`, call_id: c.id.replace("toolu", "call"), name: c.name, arguments: JSON.stringify(c.input), status: "completed" }))];
  const whole = { id: "resp_1", object: "response", status: "completed", model: b.model, output, usage: { input_tokens: 10, output_tokens: 7, input_tokens_details: { cached_tokens: 0 } } };
  if (!b.stream) return reply(res, 200, whole);
  const ev = [{ type: "response.created", response: { ...whole, status: "in_progress", output: [] } }];
  a.text.split(/(?<= )/).forEach((w) => ev.push({ type: "response.output_text.delta", item_id: "msg_1", output_index: 1, content_index: 0, delta: w }));
  ev.push({ type: "response.completed", response: whole });
  return sse(res, ev);
};
const geminiKey = "g-standin-0123456789";
const geminiHandle = (req, res, path, query) => {
  const fail = (status, message, st) => reply(res, status, { error: { code: status, message, status: st } });
  if (req.headers["x-goog-api-key"] !== geminiKey) return fail(400, "API key not valid. Please pass a valid API key.", "INVALID_ARGUMENT");
  const m = path.match(/^\/v1beta\/models\/([^:]+):(\w+)$/);
  if (req.method !== "POST" || !m) return fail(404, "Not found", "NOT_FOUND");
  const [, model, verb] = m;
  const b = JSON.parse(req.body || "{}");
  if (verb === "batchEmbedContents") return reply(res, 200, { embeddings: b.requests.map((r) => ({ values: aiVector(r.content.parts.map((p) => p.text).join(" ")) })) });
  if (!["generateContent", "streamGenerateContent"].includes(verb) || !Array.isArray(b.contents)) return fail(400, "contents is required", "INVALID_ARGUMENT");
  if (verb === "streamGenerateContent" && query !== "alt=sse") return fail(400, "the stand-in streams as server-sent events only (alt=sse)", "INVALID_ARGUMENT");
  const last = b.contents.at(-1);
  if (last.role !== "user") return fail(400, "the last content is the user's", "INVALID_ARGUMENT");
  const results = last.parts.filter((p) => p.functionResponse).map((p) => p.functionResponse.response.result ?? p.functionResponse.response.error);
  // (A function call goes back with its thought signature, as Gemini asks.)
  if (results.length && !b.contents.some((c) => c.role === "model" && c.parts.some((p) => p.functionCall && p.thoughtSignature === "sig-gemini"))) return fail(400, "Function call is missing a thought_signature", "INVALID_ARGUMENT");
  const said = last.parts.filter((p) => p.text).map((p) => p.text).join(" ");
  const cfg = b.generationConfig ?? {};
  if (cfg.responseJsonSchema && cfg.responseMimeType !== "application/json") return fail(400, "responseJsonSchema needs responseMimeType application/json", "INVALID_ARGUMENT");
  const a = cfg.responseJsonSchema ? { text: JSON.stringify(aiRecipe), calls: [] } : aiAnswer(said, (b.tools ?? []).some((t) => (t.functionDeclarations ?? []).some((f) => f.name === "weather")), results);
  const parts = a.calls.length ? a.calls.map((c) => ({ functionCall: { name: c.name, args: c.input }, thoughtSignature: "sig-gemini" })) : [{ text: a.text }];
  const usageMetadata = { promptTokenCount: 10, candidatesTokenCount: 7, totalTokenCount: 17 };
  if (verb === "generateContent") return reply(res, 200, { candidates: [{ content: { role: "model", parts }, finishReason: "STOP", index: 0 }], usageMetadata, modelVersion: model });
  const pieces = a.calls.length ? [parts] : a.text.split(/(?<= )/).map((w) => [{ text: w }]);
  return sse(res, pieces.map((ps, i) => ({ raw: `data: ${JSON.stringify({ candidates: [{ content: { role: "model", parts: ps }, ...(i === pieces.length - 1 ? { finishReason: "STOP" } : {}) }], ...(i === pieces.length - 1 ? { usageMetadata } : {}), modelVersion: model })}\n\n` })));
};

// ---- The small ones, at one address: Twilio (Messages, Verify, and a signed status callback
// sent back), a Slack and a Discord incoming webhook, a Sentry project's envelopes, and
// Turnstile's siteverify.

const more = { sid: "ACstandin", token: "twilio-token-0123456789", status: "", codes: new Map(), discordBusy: true };
const twilioSign = (address, fields) => crypto.createHmac("sha1", more.token).update(address + Object.keys(fields).sort().map((k) => k + fields[k]).join("")).digest("base64");
const moreHandle = (req, res, path) => {
  const tFail = (status, code, message) => reply(res, status, { code, message, more_info: `https://www.twilio.com/docs/errors/${code}`, status });
  if (path.startsWith("/2010-04-01/") || path.startsWith("/v2/")) {
    if (req.headers.authorization !== "Basic " + Buffer.from(`${more.sid}:${more.token}`).toString("base64")) return tFail(401, 20003, "Authenticate");
    const f = Object.fromEntries(new URLSearchParams(req.body));
    if (path === `/2010-04-01/Accounts/${more.sid}/Messages.json`) {
      if (!/^\+[1-9]\d{6,14}$/.test(f.To ?? "")) return tFail(400, 21211, `The 'To' number ${f.To} is not a valid phone number.`);
      if (f.To === "+15550000000") return tFail(400, 21610, "Attempt to send to unsubscribed recipient");
      const sid = `SM${String(sent.length).padStart(6, "0")}`;
      if (f.StatusCallback) setTimeout(async () => {
        const fields = { MessageSid: sid, MessageStatus: "delivered", To: f.To, AccountSid: more.sid };
        const a = await fetch(f.StatusCallback, { method: "POST", headers: { "content-type": "application/x-www-form-urlencoded", "x-twilio-signature": twilioSign(f.StatusCallback, fields) }, body: new URLSearchParams(fields).toString() });
        const b = await fetch(f.StatusCallback, { method: "POST", headers: { "content-type": "application/x-www-form-urlencoded", "x-twilio-signature": "forged=" }, body: new URLSearchParams({ ...fields, MessageStatus: "failed" }).toString() });
        sent.push({ method: "CALLBACK", path: f.StatusCallback, query: "", headers: {}, body: `signed ${a.status}, forged ${b.status}` });
      }, 100);
      return reply(res, 201, { sid, status: "queued", to: f.To, from: f.From ?? null, messaging_service_sid: f.MessagingServiceSid ?? null, body: f.Body, num_segments: String(Math.ceil((f.Body ?? "").length / 160) || 1) });
    }
    if (path === "/v2/Services/VAstandin/Verifications") { more.codes.set(f.To, "424242"); return reply(res, 201, { sid: "VEstandin", status: "pending", to: f.To, channel: f.Channel }); }
    if (path === "/v2/Services/VAstandin/VerificationCheck") {
      if (!more.codes.has(f.To)) return tFail(404, 20404, "The requested resource was not found");
      const ok = more.codes.get(f.To) === f.Code;
      if (ok) more.codes.delete(f.To);
      return reply(res, 200, { status: ok ? "approved" : "pending", valid: ok });
    }
    return tFail(404, 20404, "The requested resource was not found");
  }
  if (path.startsWith("/services/")) { res.writeHead(JSON.parse(req.body).text ? 200 : 400, { "content-type": "text/plain" }); return res.end(JSON.parse(req.body).text ? "ok" : "no_text"); }
  if (path.startsWith("/api/webhooks/")) {
    if (more.discordBusy) { more.discordBusy = false; return reply(res, 429, { message: "You are being rate limited.", retry_after: 0.2, global: false }); }
    const b = JSON.parse(req.body);
    if (!b.content || b.content.length > 2000) return reply(res, 400, { message: "Invalid Form Body", code: 50035 });
    res.writeHead(204); return res.end();
  }
  if (path === "/api/42/envelope/") {
    if (!/^Sentry sentry_version=7, sentry_key=standinkey, /.test(req.headers["x-sentry-auth"] ?? "")) return reply(res, 401, { detail: "missing authorization information" });
    const lines = req.body.split("\n");
    if (lines.length !== 3) return reply(res, 400, { detail: "invalid envelope" });
    return reply(res, 200, { id: JSON.parse(lines[0]).event_id });
  }
  if (path === "/turnstile/v0/siteverify") {
    const f = Object.fromEntries(new URLSearchParams(req.body));
    if (f.secret !== "turnstile-secret-standin") return reply(res, 200, { success: false, "error-codes": ["invalid-input-secret"] });
    if (f.response === "spent") return reply(res, 200, { success: false, "error-codes": ["timeout-or-duplicate"] });
    return reply(res, 200, { success: f.response === "good" || f.response === "elsewhere", "error-codes": f.response === "good" || f.response === "elsewhere" ? [] : ["invalid-input-response"], hostname: f.response === "elsewhere" ? "evil.test" : "shop.test", action: "signup" });
  }
  return reply(res, 404, { message: "no such address at the stand-in" });
};

// ---- PayPal (https://api-m.sandbox.paypal.com: OAuth, Orders v2, Payments v2, Subscriptions
// v1, Payouts v1, verify-webhook-signature). It signs the events it sends as PayPal does, with
// a key of its own and a certificate written here (DER by hand, signed with that key), which
// it serves at /v1/notifications/certs/CERT-standin.

const paypal = { id: "paypal-client-standin", secret: "paypal-secret-standin", tokens: new Set(), orders: new Map(), captures: new Map(), auths: new Map(), subs: new Map(), payouts: new Map(), batches: new Set(), done: new Map(), n: 0 };
paypal.keys = crypto.generateKeyPairSync("rsa", { modulusLength: 2048 });
// DER, written out: a tag, its length, its content.
const der = (tag, ...parts) => {
  const body = Buffer.concat(parts.map((p) => (Buffer.isBuffer(p) ? p : Buffer.from(p))));
  const n = body.length;
  const len = n < 128 ? Buffer.from([n]) : n < 256 ? Buffer.from([0x81, n]) : Buffer.from([0x82, n >> 8, n & 255]);
  return Buffer.concat([Buffer.from([tag]), len, body]);
};
const derOid = (dotted) => {
  const [a, b, ...rest] = dotted.split(".").map(Number);
  const out = [a * 40 + b];
  for (let v of rest) { const bytes = [v & 127]; while ((v >>= 7)) bytes.unshift((v & 127) | 128); out.push(...bytes); }
  return der(0x06, Buffer.from(out));
};
const derName = (pairs) => der(0x30, ...pairs.map(([oid, v]) => der(0x31, der(0x30, derOid(oid), der(0x0c, Buffer.from(v))))));
const derUtc = (ms) => der(0x17, Buffer.from(new Date(ms).toISOString().replace(/[-:T]/g, "").slice(2, 14) + "Z"));
paypal.cert = (() => {
  const alg = der(0x30, derOid("1.2.840.113549.1.1.11"), Buffer.from([5, 0]));
  const name = derName([["2.5.4.6", "US"], ["2.5.4.10", "Stand-in PayPal"], ["2.5.4.3", "messageverificationcerts.standin.test"]]);
  const tbs = der(0x30, der(0xa0, der(0x02, Buffer.from([2]))), der(0x02, Buffer.from([0x01, 0x23, 0x45])), alg, name, der(0x30, derUtc(Date.now() - 86400000), derUtc(Date.now() + 365 * 86400000)), name, paypal.keys.publicKey.export({ type: "spki", format: "der" }));
  const sig = crypto.sign("sha256", tbs, paypal.keys.privateKey);
  const whole = der(0x30, tbs, alg, der(0x03, Buffer.concat([Buffer.from([0]), sig])));
  const pem = `-----BEGIN CERTIFICATE-----\n${whole.toString("base64").replace(/.{64}/g, "$&\n")}\n-----END CERTIFICATE-----\n`;
  // (Node reads it, and checks its signature: so it is a certificate, written right.)
  if (!new crypto.X509Certificate(pem).verify(paypal.keys.publicKey)) throw new Error("the stand-in's certificate is not one");
  return pem;
})();
const paypalSign = (id, time, webhook, body) => crypto.sign("sha256", Buffer.from(`${id}|${time}|${webhook}|${zlib.crc32(Buffer.from(body))}`), paypal.keys.privateKey).toString("base64");
const paypalPlans = ["P-BASIC", "P-PRO", "P-TEAM"].map((id, i) => ({ id, product_id: "PROD-SHOP", name: ["Basic", "Pro", "Team"][i], status: "ACTIVE", billing_cycles: [...(i == 1 ? [{ tenure_type: "TRIAL", sequence: 1, total_cycles: 1, frequency: { interval_unit: "MONTH", interval_count: 1 }, pricing_scheme: { fixed_price: { value: "0", currency_code: "USD" } } }] : []), { tenure_type: "REGULAR", sequence: i == 1 ? 2 : 1, total_cycles: 0, frequency: { interval_unit: i == 2 ? "YEAR" : "MONTH", interval_count: 1 }, pricing_scheme: { fixed_price: { value: ["5.00", "12.00", "120.00"][i], currency_code: "USD" } } }] }));
const paypalHandle = async (req, res, path) => {
  const fail = (status, name, message, issue, field) => reply(res, status, { name, message, debug_id: `dbg${++paypal.n}`, details: issue ? [{ issue, description: `${issue.toLowerCase().replace(/_/g, " ")} (the stand-in)`, field }] : [] , links: [] }, { "paypal-debug-id": `dbg${paypal.n}` });
  const here = `http://localhost:${port}`;
  if (path === "/v1/notifications/certs/CERT-standin") { res.writeHead(200, { "content-type": "text/plain" }); return res.end(paypal.cert); }
  // (For the run: the buyer approves an order or a subscription at "PayPal"; tokens end; an event is sent.)
  if (path.startsWith("/_paypal/approve/")) { const o = paypal.orders.get(path.split("/")[3]); if (o) { o.status = "APPROVED"; o.payer = { email_address: "buyer@shop.test", payer_id: "PAYERSTANDIN" }; } return reply(res, 200, o ?? {}); }
  if (path.startsWith("/_paypal/activate/")) { const s = paypal.subs.get(path.split("/")[3]); if (s) { s.status = "ACTIVE"; s.subscriber.payer_id = "PAYERSTANDIN"; s.billing_info = { next_billing_time: "2026-12-27T10:00:00Z", failed_payments_count: 0, last_payment: { amount: { value: "12.00", currency_code: "USD" }, time: "2026-11-27T10:00:00Z" } }; } return reply(res, 200, s ?? {}); }
  if (path === "/_paypal/expire") { paypal.tokens.clear(); return reply(res, 200, {}); }
  if (path === "/_paypal/hook") {
    const b = JSON.parse(req.body);
    const body = JSON.stringify(b.event);
    const id = crypto.randomUUID();
    const time = b.time ?? new Date().toISOString();
    const headers = { "content-type": "application/json", "paypal-transmission-id": id, "paypal-transmission-time": time, "paypal-transmission-sig": b.forge ? paypalSign(id, time, "WH-OTHER", body) : paypalSign(id, time, b.webhook, body), "paypal-cert-url": b.certUrl ?? `${here}/v1/notifications/certs/CERT-standin`, "paypal-auth-algo": b.algo ?? "SHA256withRSA" };
    const a = await fetch(b.url, { method: "POST", headers, body: b.tamper ? body.replace("COMPLETED", "PENDING") : body });
    return reply(res, 200, { status: a.status, body: await a.text() });
  }
  if (path === "/v1/oauth2/token") {
    if (req.headers.authorization !== "Basic " + Buffer.from(`${paypal.id}:${paypal.secret}`).toString("base64")) return reply(res, 401, { error: "invalid_client", error_description: "Client Authentication failed" });
    if (new URLSearchParams(req.body).get("grant_type") !== "client_credentials") return reply(res, 400, { error: "unsupported_grant_type", error_description: "Grant Type is NULL" });
    const token = `A21AA-standin-${++paypal.n}`;
    paypal.tokens.add(token);
    return reply(res, 200, { scope: "https://uri.paypal.com/services/payments/payment", access_token: token, token_type: "Bearer", app_id: "APP-STANDIN", expires_in: 32400, nonce: "n" });
  }
  const bearer = String(req.headers.authorization ?? "").replace(/^Bearer /, "");
  if (!paypal.tokens.has(bearer)) return reply(res, 401, { error: "invalid_token", error_description: "Token signature verification failed" });
  const write = req.method === "POST" || req.method === "PATCH";
  const rid = req.headers["paypal-request-id"];
  if (write && !rid) return fail(400, "INVALID_REQUEST", "the stand-in asks every write for a PayPal-Request-Id", "MISSING_REQUEST_ID");
  if (write && paypal.done.has(rid)) { const was = paypal.done.get(rid); return reply(res, was.status, was.json); }
  const answer = (status, json) => { if (write) paypal.done.set(rid, { status, json }); if (status === 204) { res.writeHead(204); return res.end(); } return reply(res, status, json); };
  if (write && req.headers["content-type"] !== "application/json") return fail(415, "UNSUPPORTED_MEDIA_TYPE", "The request payload is not supported");
  const b = write ? JSON.parse(req.body || "{}") : {};
  const money = (a) => typeof a?.value === "string" && /^\d+(\.\d{2})?$/.test(a.value) && /^[A-Z]{3}$/.test(a.currency_code ?? a.currency ?? "");
  let m;
  if (req.method === "POST" && path === "/v2/checkout/orders") {
    if (!["CAPTURE", "AUTHORIZE"].includes(b.intent)) return fail(400, "INVALID_REQUEST", "Request is not well-formed", "INVALID_PARAMETER_VALUE", "/intent");
    const unit = b.purchase_units?.[0];
    if (!money(unit?.amount)) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "DECIMAL_PRECISION", "/purchase_units/@reference_id=='default'/amount/value");
    if (unit.invoice_id && [...paypal.orders.values()].some((o) => o.purchase_units[0].invoice_id === unit.invoice_id && o.status === "COMPLETED")) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "DUPLICATE_INVOICE_ID");
    const ctx = b.payment_source?.paypal?.experience_context;
    if (!ctx?.return_url || !ctx?.cancel_url) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "MISSING_REQUIRED_PARAMETER", "/payment_source/paypal/experience_context/return_url");
    const id = `ORDER${String(++paypal.n).padStart(6, "0")}`;
    const o = { id, intent: b.intent, status: "PAYER_ACTION_REQUIRED", purchase_units: [{ reference_id: unit.reference_id ?? "default", amount: unit.amount, custom_id: unit.custom_id, invoice_id: unit.invoice_id, description: unit.description }], payment_source: { paypal: {} }, links: [{ href: `${here}/v2/checkout/orders/${id}`, rel: "self", method: "GET" }, { href: `${here}/checkoutnow?token=${id}`, rel: "payer-action", method: "GET" }] };
    paypal.orders.set(id, o);
    return answer(200, o);
  }
  if ((m = path.match(/^\/v2\/checkout\/orders\/([^/]+)(\/capture|\/authorize)?$/))) {
    const o = paypal.orders.get(m[1]);
    if (!o) return fail(404, "RESOURCE_NOT_FOUND", "The specified resource does not exist.", "INVALID_RESOURCE_ID");
    if (!m[2]) return answer(200, o);
    if (o.status === "COMPLETED") return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", m[2] === "/capture" ? "ORDER_ALREADY_CAPTURED" : "ORDER_ALREADY_AUTHORIZED");
    if (o.status !== "APPROVED") return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "ORDER_NOT_APPROVED");
    const unit = o.purchase_units[0];
    if (unit.amount.value === "6.66") { o.status = "PAYER_ACTION_REQUIRED"; return fail(422, "UNPROCESSABLE_ENTITY", "The instrument presented was either declined by the processor or bank, or it can't be used for this payment.", "INSTRUMENT_DECLINED"); }
    const pay = { id: `${m[2] === "/capture" ? "CAP" : "AUTH"}${String(++paypal.n).padStart(6, "0")}`, status: m[2] === "/capture" ? "COMPLETED" : "CREATED", amount: unit.amount, custom_id: unit.custom_id, invoice_id: unit.invoice_id, supplementary_data: { related_ids: { order_id: o.id } }, links: [] };
    if (m[2] === "/capture") { unit.payments = { captures: [pay] }; paypal.captures.set(pay.id, { ...pay, refunded: 0 }); }
    else { unit.payments = { authorizations: [pay] }; paypal.auths.set(pay.id, pay); }
    o.status = "COMPLETED";
    o.payer = o.payer ?? {};
    return answer(201, o);
  }
  if ((m = path.match(/^\/v2\/payments\/authorizations\/([^/]+)\/(capture|void)$/))) {
    const a = paypal.auths.get(m[1]);
    if (!a) return fail(404, "RESOURCE_NOT_FOUND", "The specified resource does not exist.", "INVALID_RESOURCE_ID");
    if (a.status !== "CREATED" && !(a.status === "PARTIALLY_CAPTURED")) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", a.status === "VOIDED" ? "AUTHORIZATION_VOIDED" : "AUTHORIZATION_ALREADY_CAPTURED");
    if (m[2] === "void") { a.status = "VOIDED"; return answer(204); }
    if (a.status !== "CREATED") return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "AUTHORIZATION_ALREADY_CAPTURED");
    if (b.amount && !money(b.amount)) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "DECIMAL_PRECISION", "/amount/value");
    a.status = b.final_capture === false ? "PARTIALLY_CAPTURED" : "CAPTURED";
    const cap = { id: `CAP${String(++paypal.n).padStart(6, "0")}`, status: "COMPLETED", amount: b.amount ?? a.amount, custom_id: a.custom_id, invoice_id: a.invoice_id, final_capture: b.final_capture !== false, links: [] };
    paypal.captures.set(cap.id, { ...cap, refunded: 0 });
    return answer(201, cap);
  }
  if ((m = path.match(/^\/v2\/payments\/captures\/([^/]+)(\/refund)?$/))) {
    const c = paypal.captures.get(m[1]);
    if (!c) return fail(404, "RESOURCE_NOT_FOUND", "The specified resource does not exist.", "INVALID_RESOURCE_ID");
    const { refunded, ...shown } = c;
    if (!m[2]) return answer(200, shown);
    if (b.amount && !money(b.amount)) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "DECIMAL_PRECISION", "/amount/value");
    const want = Math.round(Number((b.amount ?? c.amount).value) * 100);
    const whole = Math.round(Number(c.amount.value) * 100);
    if (c.refunded + want > whole) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", c.refunded === whole ? "CAPTURE_FULLY_REFUNDED" : "REFUND_AMOUNT_EXCEEDED");
    c.refunded += want;
    c.status = c.refunded === whole ? "REFUNDED" : "PARTIALLY_REFUNDED";
    return answer(201, { id: `REF${String(++paypal.n).padStart(6, "0")}`, status: "COMPLETED", amount: { value: (want / 100).toFixed(2), currency_code: c.amount.currency_code }, links: [{ href: `${here}/v2/payments/captures/${c.id}`, rel: "up", method: "GET" }] });
  }
  if (req.method === "GET" && path === "/v1/billing/plans") {
    const q = new URLSearchParams(req.url.split("?")[1] ?? "");
    // (Two a page at most, so that three are read in two.)
    const size = Math.min(2, Number(q.get("page_size") ?? 10));
    const page = Number(q.get("page") ?? 1);
    const rows = paypalPlans.filter((p) => !q.get("product_id") || p.product_id === q.get("product_id"));
    return answer(200, { plans: rows.slice((page - 1) * size, page * size), total_items: rows.length, total_pages: Math.ceil(rows.length / size), links: [] });
  }
  if ((m = path.match(/^\/v1\/billing\/plans\/([^/]+)$/))) { const p = paypalPlans.find((x) => x.id === m[1]); return p ? answer(200, p) : fail(404, "RESOURCE_NOT_FOUND", "The specified resource does not exist.", "INVALID_RESOURCE_ID"); }
  if (req.method === "POST" && path === "/v1/billing/subscriptions") {
    if (!paypalPlans.some((p) => p.id === b.plan_id)) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "INVALID_PLAN_ID", "/plan_id");
    if (!b.application_context?.return_url) return fail(400, "INVALID_REQUEST", "Request is not well-formed", "MISSING_REQUIRED_PARAMETER", "/application_context/return_url");
    const id = `I-STANDIN${String(++paypal.n).padStart(4, "0")}`;
    const s = { id, plan_id: b.plan_id, status: "APPROVAL_PENDING", quantity: b.quantity ?? "1", custom_id: b.custom_id, subscriber: { email_address: b.subscriber?.email_address }, create_time: new Date().toISOString(), links: [{ href: `${here}/webapps/billing/subscriptions?ba_token=BA-${id}`, rel: "approve", method: "GET" }, { href: `${here}/v1/billing/subscriptions/${id}`, rel: "self", method: "GET" }] };
    paypal.subs.set(id, s);
    return answer(201, s);
  }
  if ((m = path.match(/^\/v1\/billing\/subscriptions\/([^/]+)(\/cancel|\/suspend|\/activate)?$/))) {
    const s = paypal.subs.get(m[1]);
    if (!s) return fail(404, "RESOURCE_NOT_FOUND", "The specified resource does not exist.", "INVALID_RESOURCE_ID");
    if (!m[2]) { const { links, ...rest } = s; return answer(200, s.status === "APPROVAL_PENDING" ? s : { ...rest, links: links.filter((l) => l.rel !== "approve") }); }
    if (!b.reason) return fail(400, "INVALID_REQUEST", "Request is not well-formed", "MISSING_REQUIRED_PARAMETER", "/reason");
    const to = { "/cancel": "CANCELLED", "/suspend": "SUSPENDED", "/activate": "ACTIVE" }[m[2]];
    const from = { "/cancel": ["ACTIVE", "SUSPENDED", "APPROVED"], "/suspend": ["ACTIVE"], "/activate": ["SUSPENDED"] }[m[2]];
    if (!from.includes(s.status)) return fail(422, "UNPROCESSABLE_ENTITY", "The requested action could not be performed", "SUBSCRIPTION_STATUS_INVALID");
    s.status = to;
    if (to === "CANCELLED" && s.billing_info) delete s.billing_info.next_billing_time;
    return answer(204);
  }
  if (req.method === "POST" && path === "/v1/payments/payouts") {
    const id = b.sender_batch_header?.sender_batch_id;
    if (!id) return fail(400, "VALIDATION_ERROR", "Invalid request - see details", "REQUIRED_FIELD_MISSING", "sender_batch_header.sender_batch_id");
    if (paypal.batches.has(id)) return fail(422, "USER_BUSINESS_ERROR", "User business error.", "DUPLICATE_SENDER_BATCH_ID", "sender_batch_header.sender_batch_id");
    for (const i of b.items ?? []) if (!money({ ...i.amount, currency_code: i.amount?.currency }) || !i.receiver) return fail(400, "VALIDATION_ERROR", "Invalid request - see details", "VALIDATION_ERROR", "items.amount");
    paypal.batches.add(id);
    const p = { batch_header: { payout_batch_id: `PB${String(++paypal.n).padStart(6, "0")}`, batch_status: "PENDING", sender_batch_header: b.sender_batch_header }, items: (b.items ?? []).map((i, k) => ({ payout_item_id: `PI${paypal.n}${k}`, transaction_status: i.receiver.startsWith("nobody@") ? "UNCLAIMED" : "SUCCESS", payout_item: i })) };
    paypal.payouts.set(p.batch_header.payout_batch_id, p);
    return answer(201, { batch_header: p.batch_header, links: [] });
  }
  if ((m = path.match(/^\/v1\/payments\/payouts\/([^/]+)$/))) { const p = paypal.payouts.get(m[1]); if (p) p.batch_header.batch_status = "SUCCESS"; return p ? answer(200, p) : fail(404, "RESOURCE_NOT_FOUND", "The specified resource does not exist.", "INVALID_RESOURCE_ID"); }
  if (req.method === "POST" && path === "/v1/notifications/verify-webhook-signature") {
    for (const need of ["auth_algo", "cert_url", "transmission_id", "transmission_sig", "transmission_time", "webhook_id", "webhook_event"]) if (!b[need]) return fail(400, "VALIDATION_ERROR", "Invalid request - see details", "MISSING_REQUIRED_PARAMETER", need);
    // (PayPal checks the event as it is sent here, written again: so does the stand-in.)
    const ok = b.cert_url === `${here}/v1/notifications/certs/CERT-standin` && b.auth_algo === "SHA256withRSA" && crypto.verify("sha256", Buffer.from(`${b.transmission_id}|${b.transmission_time}|${b.webhook_id}|${zlib.crc32(Buffer.from(JSON.stringify(b.webhook_event)))}`), paypal.keys.publicKey, Buffer.from(b.transmission_sig, "base64"));
    return answer(200, { verification_status: ok ? "SUCCESS" : "FAILURE" });
  }
  return fail(404, "NOT_FOUND", "The specified resource does not exist.", "INVALID_RESOURCE_ID");
};

// ---- Paddle Billing (https://sandbox-api.paddle.com, Paddle-Version 1). Keeps no idempotency
// key, as Paddle keeps none; signs the events it sends as Paddle does (`Paddle-Signature:
// ts=…;h1=…`, an HMAC-SHA256 of `ts:body` under the destination's secret key).

const paddle = { key: "pdl_sdbx_apikey_standin_0123456789", secret: "pdl_ntfset_standin_secret", customers: new Map(), txns: new Map(), subs: new Map(), adjustments: [], n: 0 };
const paddleId = (p) => `${p}_${String(++paddle.n).padStart(26, "0")}`;
const paddleProducts = [{ id: "pro_shop_pro", name: "Pro", description: "Everything", tax_category: "saas", status: "active", custom_data: null }, { id: "pro_shop_lamp", name: "A lamp", description: null, tax_category: "standard", status: "active", custom_data: null }];
const paddlePricesList = [
  { id: "pri_pro_month", product_id: "pro_shop_pro", name: "Monthly", description: "Pro, monthly", unit_price: { amount: "1200", currency_code: "USD" }, billing_cycle: { interval: "month", frequency: 1 }, trial_period: { interval: "day", frequency: 14 }, status: "active" },
  { id: "pri_pro_year", product_id: "pro_shop_pro", name: "Yearly", description: "Pro, yearly", unit_price: { amount: "12000", currency_code: "USD" }, billing_cycle: { interval: "year", frequency: 1 }, trial_period: null, status: "active" },
  { id: "pri_lamp", product_id: "pro_shop_lamp", name: "Lamp", description: "A lamp", unit_price: { amount: "4500", currency_code: "USD" }, billing_cycle: null, trial_period: null, status: "active" },
];
const paddleSub = (t) => {
  const items = t.items.map((i) => ({ status: "active", quantity: i.quantity, price: paddlePricesList.find((p) => p.id === i.price.id) }));
  const s = { id: paddleId("sub"), status: "active", customer_id: t.customer_id, currency_code: "USD", custom_data: t.custom_data, items, current_billing_period: { starts_at: "2026-11-27T10:00:00.000000Z", ends_at: "2026-12-27T10:00:00.000000Z" }, next_billed_at: "2026-12-27T10:00:00.000000Z", scheduled_change: null, canceled_at: null, paused_at: null, management_urls: { update_payment_method: `http://localhost:${port}/subscriptions/update`, cancel: `http://localhost:${port}/subscriptions/cancel` } };
  paddle.subs.set(s.id, s);
  return s;
};
const paddleTotal = (items) => items.reduce((n, i) => n + Number(i.price.unit_price.amount) * i.quantity, 0);
const paddleHandle = async (req, res, path, query) => {
  const here = `http://localhost:${port}`;
  const fail = (status, type, code, detail, errors) => reply(res, status, { error: { type, code, detail, documentation_url: `https://developer.paddle.com/v1/errors/shared/${code}`, ...(errors ? { errors } : {}) }, meta: { request_id: crypto.randomUUID() } });
  const ok = (status, data, more = {}) => reply(res, status, { data, meta: { request_id: crypto.randomUUID(), ...more } });
  // (For the run: a buyer pays a transaction at the checkout; an event is sent, signed.)
  if (path.startsWith("/_paddle/complete/")) {
    const t = paddle.txns.get(path.split("/")[3]);
    if (!t) return reply(res, 404, {});
    t.status = "completed";
    t.customer_id = t.customer_id ?? paddleId("ctm");
    t.checkout = { url: null };
    t.invoice_number = `325-${paddle.n}`;
    if (t.items.some((i) => i.price.billing_cycle)) t.subscription_id = paddleSub(t).id;
    return reply(res, 200, t);
  }
  if (path === "/_paddle/hook") {
    const b = JSON.parse(req.body);
    const body = JSON.stringify(b.event);
    const ts = String(b.ts ?? Math.floor(Date.now() / 1000));
    const h1 = crypto.createHmac("sha256", b.secret ?? paddle.secret).update(`${ts}:${body}`).digest("hex");
    const a = await fetch(b.url, { method: "POST", headers: { "content-type": "application/json", "paddle-signature": b.header ?? `ts=${ts};h1=${h1}` }, body: b.tamper ? body.replace("completed", "canceled") : body });
    return reply(res, 200, { status: a.status, body: await a.text() });
  }
  if (req.headers.authorization !== `Bearer ${paddle.key}`) return fail(403, "request_error", "forbidden", "You aren't permitted to perform this request.");
  if (req.headers["paddle-version"] && req.headers["paddle-version"] !== "1") return fail(400, "request_error", "invalid_paddle_version", "Paddle-Version is 1");
  const write = req.method !== "GET";
  if (write && req.headers["content-type"] !== "application/json") return fail(400, "request_error", "bad_request", "the stand-in takes JSON");
  const b = write ? JSON.parse(req.body || "{}") : {};
  const q = new URLSearchParams(query);
  // A page of a list: two rows at most, so that three are read in two; `after` an id.
  const list = (rows, base) => {
    const size = Math.min(2, Number(q.get("per_page") ?? 50));
    let from = 0;
    if (q.get("after")) from = rows.findIndex((r) => r.id === q.get("after")) + 1;
    const page = rows.slice(from, from + size);
    const more = from + size < rows.length;
    const next = new URLSearchParams(q);
    if (page.length) next.set("after", page.at(-1).id);
    return ok(200, page, { pagination: { per_page: size, next: `${here}${base}?${next}`, has_more: more, estimated_total: rows.length } });
  };
  let m;
  if (req.method === "GET" && path === "/products") return list(paddleProducts.filter((p) => !q.get("status") || p.status === q.get("status")), path);
  if (req.method === "GET" && path === "/prices") return list(paddlePricesList.filter((p) => !q.get("product_id") || p.product_id === q.get("product_id")), path);
  if ((m = path.match(/^\/prices\/([^/]+)$/))) { const p = paddlePricesList.find((x) => x.id === m[1]); return p ? ok(200, p) : fail(404, "request_error", "entity_not_found", `Entity ${m[1]} not found`); }
  if (req.method === "POST" && path === "/customers") {
    if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(b.email ?? "")) return fail(400, "request_error", "bad_request", "Invalid request.", [{ field: "email", message: "must be a valid email address" }]);
    const was = [...paddle.customers.values()].find((c) => c.email === b.email);
    if (was) return fail(409, "request_error", "customer_already_exists", `customer email conflicts with customer of id ${was.id}`);
    const c = { id: paddleId("ctm"), email: b.email, name: b.name ?? null, custom_data: b.custom_data ?? null, status: "active" };
    paddle.customers.set(c.id, c);
    return ok(201, c);
  }
  if (req.method === "GET" && path === "/customers") return ok(200, [...paddle.customers.values()].filter((c) => !q.get("email") || c.email === q.get("email")), { pagination: { per_page: 50, next: "", has_more: false } });
  if ((m = path.match(/^\/customers\/([^/]+)(\/portal-sessions)?$/))) {
    const c = paddle.customers.get(m[1]);
    if (!c) return fail(404, "request_error", "entity_not_found", `Entity ${m[1]} not found`);
    if (!m[2]) return ok(200, c);
    return ok(201, { id: paddleId("cpls"), customer_id: c.id, urls: { general: { overview: `${here}/portal/${c.id}` }, subscriptions: (b.subscription_ids ?? []).map((id) => ({ id, cancel_subscription: `${here}/portal/${c.id}/cancel/${id}`, update_subscription_payment_method: `${here}/portal/${c.id}/card/${id}` })) } });
  }
  if (req.method === "POST" && path === "/transactions") {
    if (!Array.isArray(b.items) || !b.items.length) return fail(400, "request_error", "bad_request", "Invalid request.", [{ field: "items", message: "must contain at least 1 item" }]);
    const items = [];
    for (const [i, it] of b.items.entries()) {
      const p = paddlePricesList.find((x) => x.id === it.price_id);
      if (!p) return fail(400, "request_error", "transaction_price_not_found", `price ${it.price_id} not found`, [{ field: `items[${i}].price_id`, message: "not found" }]);
      items.push({ price: p, quantity: Number(it.quantity ?? 1) });
    }
    if (b.customer_id && !paddle.customers.has(b.customer_id)) return fail(400, "request_error", "transaction_customer_not_found", `customer ${b.customer_id} not found`, [{ field: "customer_id", message: "not found" }]);
    const total = paddleTotal(items);
    const tax = Math.round(total * 0.2);
    const id = paddleId("txn");
    const t = { id, status: "ready", customer_id: b.customer_id ?? null, subscription_id: null, currency_code: "USD", origin: "api", collection_mode: b.collection_mode, custom_data: b.custom_data ?? null, items, details: { totals: { subtotal: String(total), tax: String(tax), total: String(total + tax), grand_total: String(total + tax), currency_code: "USD" } }, checkout: { url: `${b.checkout?.url ?? "https://shop.test/pay"}?_ptxn=${id}` }, invoice_number: null };
    paddle.txns.set(id, t);
    return ok(201, t);
  }
  if ((m = path.match(/^\/transactions\/([^/]+)(\/invoice)?$/))) {
    const t = paddle.txns.get(m[1]);
    if (!t) return fail(404, "request_error", "entity_not_found", `Entity ${m[1]} not found`);
    if (!m[2]) return ok(200, t);
    return t.status === "completed" ? ok(200, { url: `${here}/invoices/${t.id}.pdf?expires=3600` }) : fail(400, "request_error", "transaction_not_ready", "an invoice is had only for a completed transaction");
  }
  if (req.method === "GET" && path === "/subscriptions") return list([...paddle.subs.values()].filter((s) => s.customer_id === q.get("customer_id")), path);
  if ((m = path.match(/^\/subscriptions\/([^/]+)(\/preview|\/cancel|\/pause|\/resume)?$/))) {
    const s = paddle.subs.get(m[1]);
    if (!s) return fail(404, "request_error", "entity_not_found", `Entity ${m[1]} not found`);
    if (req.method === "GET") return ok(200, s);
    const end = s.current_billing_period.ends_at;
    if (req.method === "PATCH") {
      if (b.items) {
        if (!["prorated_immediately", "prorated_next_billing_period", "full_immediately", "full_next_billing_period", "do_not_bill"].includes(b.proration_billing_mode)) return fail(400, "request_error", "bad_request", "Invalid request.", [{ field: "proration_billing_mode", message: "is required when items change" }]);
        const items = b.items.map((i) => ({ status: "active", quantity: Number(i.quantity ?? 1), price: paddlePricesList.find((p) => p.id === i.price_id) }));
        if (items.some((i) => !i.price)) return fail(400, "request_error", "subscription_price_not_found", "a price is not found");
        const before = paddleTotal(s.items);
        const after = paddleTotal(items);
        // (Half the period is left, in the stand-in.)
        const diff = b.proration_billing_mode.startsWith("prorated") ? Math.round((after - before) / 2) : after - before;
        if (m[2] === "/preview") return ok(200, { ...s, items, update_summary: b.proration_billing_mode.endsWith("immediately") ? { result: { action: diff < 0 ? "credit" : "charge", amount: String(Math.abs(diff)), currency_code: "USD" } } : null, next_transaction: { details: { totals: { total: String(after + (b.proration_billing_mode.endsWith("next_billing_period") ? diff : 0)) } } } });
        s.items = items;
      }
      if ("scheduled_change" in b) { if (b.scheduled_change !== null) return fail(400, "request_error", "bad_request", "scheduled_change can only be set to null"); s.scheduled_change = null; }
      return ok(200, s);
    }
    if (m[2] === "/cancel") {
      if (s.status === "canceled") return fail(400, "request_error", "subscription_locked_canceled", "this subscription is canceled already");
      if (b.effective_from === "immediately") { s.status = "canceled"; s.canceled_at = "2026-11-28T10:00:00.000000Z"; s.scheduled_change = null; s.next_billed_at = null; }
      else s.scheduled_change = { action: "cancel", effective_at: end, resume_at: null };
      return ok(200, s);
    }
    if (m[2] === "/pause") {
      if (s.status !== "active") return fail(400, "request_error", "subscription_not_active", "only an active subscription is paused");
      if (b.effective_from === "immediately") { s.status = "paused"; s.paused_at = "2026-11-28T10:00:00.000000Z"; s.scheduled_change = b.resume_at ? { action: "resume", effective_at: b.resume_at } : null; }
      else s.scheduled_change = { action: "pause", effective_at: end, resume_at: b.resume_at ?? null };
      return ok(200, s);
    }
    if (m[2] === "/resume") {
      if (s.status !== "paused") return fail(400, "request_error", "subscription_is_not_paused", "only a paused subscription is resumed");
      s.status = "active"; s.paused_at = null; s.scheduled_change = null;
      return ok(200, s);
    }
  }
  if (req.method === "POST" && path === "/adjustments") {
    const t = paddle.txns.get(b.transaction_id);
    if (!["refund", "credit"].includes(b.action) || !b.reason) return fail(400, "request_error", "bad_request", "Invalid request.", [{ field: b.reason ? "action" : "reason", message: "is required" }]);
    if (!t) return fail(400, "request_error", "entity_not_found", `Entity ${b.transaction_id} not found`);
    if (t.status !== "completed") return fail(400, "request_error", "adjustment_transaction_invalid_status_for_refund", "a refund is of a completed transaction");
    if (paddle.adjustments.some((a) => a.transaction_id === t.id && a.status !== "rejected")) return fail(400, "request_error", "adjustment_pending_refund_request", "a refund of this transaction is waiting already");
    const a = { id: paddleId("adj"), action: b.action, type: b.type, transaction_id: t.id, status: "pending_approval", reason: b.reason, currency_code: "USD", totals: { total: t.details.totals.grand_total, currency_code: "USD" } };
    paddle.adjustments.push(a);
    return ok(201, a);
  }
  return fail(404, "request_error", "not_found", "Path not found");
};

// ---- Polar (https://sandbox-api.polar.sh/v1). Keeps no idempotency key, as Polar keeps none;
// signs the events it sends as Standard Webhooks sign (`webhook-id`, `webhook-timestamp`,
// `webhook-signature: v1,<base64>`), under the endpoint's secret taken as its UTF-8 bytes.

const polar = { token: "polar_oat_standin_0123456789", secret: "polar_whs_standin_secret", customers: new Map(), checkouts: new Map(), subs: new Map(), orders: new Map(), refunds: [], grants: new Map(), n: 0 };
const polarId = () => crypto.randomUUID();
const polarProducts = [
  { id: "prod-pro-month", name: "Pro", description: "Everything", is_recurring: true, recurring_interval: "month", is_archived: false, prices: [{ amount_type: "fixed", price_amount: 1200, price_currency: "usd" }], benefits: [{ id: "ben-export", type: "custom", description: "Export" }] },
  { id: "prod-pro-year", name: "Pro yearly", description: "Everything, a year", is_recurring: true, recurring_interval: "year", is_archived: false, prices: [{ amount_type: "fixed", price_amount: 12000, price_currency: "usd" }], benefits: [{ id: "ben-export", type: "custom", description: "Export" }, { id: "ben-key", type: "license_keys", description: "A license key" }] },
  { id: "prod-icons", name: "Icons", description: "A set of icons", is_recurring: false, recurring_interval: null, is_archived: false, prices: [{ amount_type: "fixed", price_amount: 2900, price_currency: "usd" }], benefits: [{ id: "ben-zip", type: "downloadables", description: "The files" }] },
];
const polarSubOf = (s) => ({ ...s, customer: polar.customers.get(s.customer_id) });
const polarHandle = async (req, res, rawPath, query) => {
  const here = `http://localhost:${port}`;
  const path = rawPath.replace(/\/$/, "");
  const fail = (status, detail, error) => reply(res, status, { ...(error ? { error } : {}), detail });
  const field = (loc, msg) => fail(422, [{ loc: ["body", ...loc], msg, type: "value_error" }]);
  // (For the run: a buyer pays a checkout at Polar; an event is sent, signed.)
  if (path.startsWith("/_polar/pay/")) {
    const c = polar.checkouts.get(path.split("/")[3]);
    if (!c) return reply(res, 404, {});
    let cus = [...polar.customers.values()].find((x) => x.external_id && x.external_id === c.customer_external_id);
    if (!cus) { cus = { id: polarId(), email: c.customer_email ?? "buyer@shop.test", name: null, external_id: c.customer_external_id ?? null }; polar.customers.set(cus.id, cus); }
    const p = polarProducts.find((x) => x.id === c.product_id);
    c.status = "succeeded";
    c.customer_id = cus.id;
    let sub = null;
    if (p.is_recurring) { sub = { id: polarId(), status: "active", customer_id: cus.id, product_id: p.id, amount: p.prices[0].price_amount, currency: "usd", recurring_interval: p.recurring_interval, current_period_end: "2026-12-27T10:00:00.000000Z", cancel_at_period_end: false, canceled_at: null, ended_at: null, metadata: c.metadata }; polar.subs.set(sub.id, sub); }
    const total = p.prices[0].price_amount;
    const o = { id: polarId(), status: "paid", customer_id: cus.id, product_id: p.id, subscription_id: sub?.id ?? null, billing_reason: sub ? "subscription_create" : "purchase", subtotal_amount: total, tax_amount: Math.round(total * 0.2), total_amount: total + Math.round(total * 0.2), refunded_amount: 0, currency: "usd", metadata: c.metadata };
    polar.orders.set(o.id, o);
    if (cus.external_id) polar.grants.set(cus.external_id, p.benefits.map((b) => ({ benefit_id: b.id, benefit_type: b.type, benefit_metadata: { description: b.description } })));
    return reply(res, 200, { checkout: c, order: { ...o, customer: cus }, subscription: sub && polarSubOf(sub), customer: cus });
  }
  if (path === "/_polar/hook") {
    const b = JSON.parse(req.body);
    const body = JSON.stringify(b.event);
    const id = b.id ?? `msg_${++polar.n}`;
    const ts = String(b.ts ?? Math.floor(Date.now() / 1000));
    const sig = crypto.createHmac("sha256", Buffer.from(b.secret ?? polar.secret, "utf8")).update(`${id}.${ts}.${body}`).digest("base64");
    const a = await fetch(b.url, { method: "POST", headers: { "content-type": "application/json", "webhook-id": id, "webhook-timestamp": ts, "webhook-signature": b.signature ?? `v1,${sig}` }, body: b.tamper ? body.replace("paid", "pending") : body });
    return reply(res, 200, { status: a.status, body: await a.text() });
  }
  if (req.headers.authorization !== `Bearer ${polar.token}`) return fail(401, "Unauthorized", "Unauthorized");
  const write = req.method === "POST" || req.method === "PATCH";
  if (write && req.headers["content-type"] !== "application/json") return fail(415, "the stand-in takes JSON");
  const b = write ? JSON.parse(req.body || "{}") : {};
  const q = new URLSearchParams(query);
  // A page of a list: two rows at most, so that three are read in two.
  const list = (rows) => {
    const limit = Math.min(2, Number(q.get("limit") ?? 10));
    const page = Number(q.get("page") ?? 1);
    return reply(res, 200, { items: rows.slice((page - 1) * limit, page * limit), pagination: { total_count: rows.length, max_page: Math.max(1, Math.ceil(rows.length / limit)) } });
  };
  const missing = () => fail(404, "Not found", "ResourceNotFound");
  let m;
  if (req.method === "GET" && path === "/v1/products") return list(polarProducts.filter((p) => q.get("is_archived") !== "false" || !p.is_archived));
  if ((m = path.match(/^\/v1\/products\/([^/]+)$/))) { const p = polarProducts.find((x) => x.id === m[1]); return p ? reply(res, 200, p) : missing(); }
  if ((m = path.match(/^\/v1\/customers\/external\/([^/]+)(\/state)?$/))) {
    const ext = decodeURIComponent(m[1]);
    const c = [...polar.customers.values()].find((x) => x.external_id === ext);
    if (!c) return missing();
    if (!m[2]) return reply(res, 200, c);
    return reply(res, 200, { ...c, active_subscriptions: [...polar.subs.values()].filter((s) => s.customer_id === c.id && s.status === "active"), granted_benefits: polar.grants.get(ext) ?? [], active_meters: [] });
  }
  if (req.method === "POST" && path === "/v1/customers") {
    if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(b.email ?? "")) return field(["email"], "value is not a valid email address");
    if ([...polar.customers.values()].some((c) => c.email === b.email)) return field(["email"], "A customer with this email address already exists.");
    if (b.external_id && [...polar.customers.values()].some((c) => c.external_id === b.external_id)) return field(["external_id"], "A customer with this external ID already exists.");
    const c = { id: polarId(), email: b.email, name: b.name ?? null, external_id: b.external_id ?? null, metadata: {} };
    polar.customers.set(c.id, c);
    return reply(res, 201, c);
  }
  if (req.method === "POST" && path === "/v1/checkouts") {
    if (!Array.isArray(b.products) || !b.products.length) return field(["products"], "List should have at least 1 item after validation, not 0");
    for (const [i, id] of b.products.entries()) if (!polarProducts.some((p) => p.id === id)) return field(["products", i], "Product does not exist.");
    const p = polarProducts.find((x) => x.id === b.products[0]);
    const c = { id: polarId(), status: "open", url: `${here}/checkout/polar_c_${++polar.n}`, client_secret: `polar_c_${polar.n}`, product_id: p.id, products: b.products, customer_id: null, customer_external_id: b.customer_external_id ?? null, customer_email: b.customer_email ?? null, success_url: b.success_url ?? null, total_amount: p.prices[0].price_amount, currency: "usd", metadata: b.metadata ?? {} };
    polar.checkouts.set(c.id, c);
    return reply(res, 201, c);
  }
  if ((m = path.match(/^\/v1\/checkouts\/([^/]+)$/))) { const c = polar.checkouts.get(m[1]); return c ? reply(res, 200, c) : missing(); }
  if (req.method === "POST" && path === "/v1/checkout-links") {
    if (!Array.isArray(b.products) || !b.products.length) return field(["products"], "List should have at least 1 item after validation, not 0");
    return reply(res, 201, { id: polarId(), url: `${here}/v1/checkout-links/polar_cl_${++polar.n}/redirect`, label: b.label ?? null, products: b.products, success_url: b.success_url ?? null });
  }
  if (req.method === "GET" && path === "/v1/subscriptions") return list([...polar.subs.values()].filter((s) => s.customer_id === q.get("customer_id") && (q.get("active") !== "true" || ["active", "trialing", "past_due"].includes(s.status))).map(polarSubOf));
  if ((m = path.match(/^\/v1\/subscriptions\/([^/]+)$/))) {
    const s = polar.subs.get(m[1]);
    if (!s) return missing();
    if (req.method === "GET") return reply(res, 200, polarSubOf(s));
    if (["canceled", "revoked"].includes(s.status) && s.ended_at) return fail(403, "This subscription is already revoked.", "AlreadyCanceledSubscription");
    if (req.method === "DELETE") { s.status = "canceled"; s.canceled_at = s.ended_at = "2026-11-28T10:00:00.000000Z"; s.cancel_at_period_end = false; polar.grants.delete(polar.customers.get(s.customer_id)?.external_id); return reply(res, 200, polarSubOf(s)); }
    if ("product_id" in b) {
      if (!["prorate", "invoice"].includes(b.proration_behavior ?? "prorate")) return field(["proration_behavior"], "Input should be 'invoice' or 'prorate'");
      const p = polarProducts.find((x) => x.id === b.product_id);
      if (!p || !p.is_recurring) return field(["product_id"], "Product does not exist or is not recurring.");
      s.product_id = p.id; s.amount = p.prices[0].price_amount; s.recurring_interval = p.recurring_interval;
      const ext = polar.customers.get(s.customer_id)?.external_id;
      if (ext) polar.grants.set(ext, p.benefits.map((x) => ({ benefit_id: x.id, benefit_type: x.type, benefit_metadata: { description: x.description } })));
    }
    if ("cancel_at_period_end" in b) { s.cancel_at_period_end = b.cancel_at_period_end === true; s.canceled_at = s.cancel_at_period_end ? "2026-11-28T10:00:00.000000Z" : null; }
    return reply(res, 200, polarSubOf(s));
  }
  if (req.method === "GET" && path === "/v1/orders") return list([...polar.orders.values()].filter((o) => o.customer_id === q.get("customer_id")));
  if ((m = path.match(/^\/v1\/orders\/([^/]+)(\/invoice)?$/))) {
    const o = polar.orders.get(m[1]);
    if (!o) return missing();
    return reply(res, 200, m[2] ? { url: `${here}/invoices/${o.id}.pdf` } : { ...o, customer: polar.customers.get(o.customer_id) });
  }
  if (req.method === "POST" && path === "/v1/refunds") {
    const o = polar.orders.get(b.order_id);
    if (!o) return field(["order_id"], "Order not found.");
    if (!["customer_request", "duplicate", "fraudulent", "service_disruption", "satisfaction_guarantee", "other"].includes(b.reason)) return field(["reason"], "Input should be 'duplicate', 'fraudulent', 'customer_request', 'service_disruption', 'satisfaction_guarantee' or 'other'");
    if (!(b.amount > 0) || o.refunded_amount + b.amount > o.total_amount) return fail(400, "The refund amount is more than what is left of the order.", "RefundAmountTooHigh");
    o.refunded_amount += b.amount;
    o.status = o.refunded_amount === o.total_amount ? "refunded" : "partially_refunded";
    const r = { id: polarId(), status: "succeeded", order_id: o.id, amount: b.amount, currency: o.currency, reason: b.reason, revoke_benefits: b.revoke_benefits === true };
    polar.refunds.push(r);
    return reply(res, 201, r);
  }
  if (req.method === "POST" && path === "/v1/customer-sessions") {
    const c = [...polar.customers.values()].find((x) => x.id === b.customer_id || (b.external_customer_id && x.external_id === b.external_customer_id));
    if (!c) return field(["external_customer_id"], "Customer does not exist.");
    return reply(res, 201, { id: polarId(), token: `polar_cst_${++polar.n}`, customer_id: c.id, customer_portal_url: `${here}/portal/${c.id}?customer_session_token=polar_cst_${polar.n}` });
  }
  return missing();
};

// ---- Slack (https://slack.com/api) and Discord (https://discord.com/api/v10), one stand-in of
// both (`chat`): the Web API and the REST API, and the addresses a reply goes to (a
// response_url, an upload's address, a webhook). The requests Slack and Discord would send the
// program (events, commands, interactions) are sent by the run itself, signed.
const chat = { slackToken: "xoxb-standin-0123456789", discordToken: "Bot discord-standin-0123456789", ts: 1700000000, updates: 0, rolesAsked: 0, burst: 0, uploads: new Map() };
const slackUsers = [{ id: "U1", name: "ada", profile: { display_name: "Ada", real_name: "Ada Lovelace" } }, { id: "U2", name: "bob", profile: { real_name: "Bob" } }, { id: "U3", name: "deploybot", is_bot: true, profile: {} }];
const slackHandle = (req, res, method, args) => {
  const ok = (j) => reply(res, 200, { ok: true, ...j });
  const no = (error, more = {}) => reply(res, 200, { ok: false, error, ...more });
  if (req.headers.authorization !== `Bearer ${chat.slackToken}`) return no("invalid_auth");
  if (req.method === "POST" && req.headers["content-type"] !== "application/x-www-form-urlencoded") return no("invalid_form_data");
  const json = (k) => { try { return JSON.parse(args[k]); } catch { return undefined; } };
  if (method === "chat.postMessage") {
    if (!args.channel) return no("channel_not_found");
    if (!args.text && !args.blocks) return no("no_text");
    if (args.blocks && !Array.isArray(json("blocks"))) return no("invalid_blocks");
    return ok({ channel: args.channel, ts: `${++chat.ts}.000100`, message: { text: args.text, thread_ts: args.thread_ts } });
  }
  if (method === "chat.update") {
    if (chat.updates++ === 0) { res.writeHead(429, { "content-type": "application/json", "retry-after": "1" }); return res.end(JSON.stringify({ ok: false, error: "ratelimited" })); }
    return ok({ channel: args.channel, ts: args.ts, text: args.text });
  }
  if (method === "users.list") {
    const from = args.cursor ? Number(Buffer.from(args.cursor, "base64").toString().split(":")[1]) : 0;
    const page = slackUsers.slice(from, from + 2);
    const next = from + 2 < slackUsers.length ? Buffer.from(`user:${from + 2}`).toString("base64") : "";
    return ok({ members: page, response_metadata: { next_cursor: next } });
  }
  if (method === "views.open") {
    if (!args.trigger_id) return no("invalid_trigger_id");
    const view = json("view");
    if (view?.type !== "modal" || !view.title) return no("invalid_arguments");
    return ok({ view: { id: "V0001", hash: "h-1", callback_id: view.callback_id } });
  }
  if (method === "files.getUploadURLExternal") {
    if (!args.filename || !(Number(args.length) > 0)) return no("invalid_arguments");
    const id = `F${String(chat.uploads.size + 1).padStart(4, "0")}`;
    chat.uploads.set(id, { name: args.filename, length: Number(args.length), got: 0 });
    return ok({ upload_url: `http://localhost:${port}/slack/upload/${id}`, file_id: id });
  }
  if (method === "files.completeUploadExternal") {
    const files = json("files") ?? [];
    for (const f of files) if (!chat.uploads.get(f.id)?.got) return no("file_upload_not_complete");
    return ok({ files: files.map((f) => ({ id: f.id, title: f.title, name: chat.uploads.get(f.id).name, permalink: `https://standin.slack.com/files/${f.id}` })) });
  }
  return no("unknown_method");
};
const discordHandle = (req, res, path) => {
  if (req.headers.authorization !== chat.discordToken) return reply(res, 401, { message: "401: Unauthorized", code: 0 });
  if (!/^DiscordBot \(/.test(req.headers["user-agent"] ?? "")) return reply(res, 400, { message: "a User-Agent of the form DiscordBot (url, version) is asked for", code: 0 });
  const body = () => { try { return JSON.parse(req.body); } catch { return {}; } };
  const message = (channel, b) => ({ id: String(++chat.ts), channel_id: channel, content: b.content ?? "", author: { id: "4242", username: "standin-bot", bot: true }, timestamp: new Date().toISOString(), embeds: b.embeds ?? [], components: b.components ?? [], attachments: [] });
  let m;
  if ((m = path.match(/^\/channels\/(\d+)\/messages$/)) && req.method === "POST") {
    if (m[1] === "999") {
      const first = chat.burst++ === 0;
      res.writeHead(200, { "content-type": "application/json", "x-ratelimit-bucket": "b999", "x-ratelimit-limit": "1", "x-ratelimit-remaining": first ? "0" : "0", "x-ratelimit-reset-after": "1.000" });
      return res.end(JSON.stringify(message(m[1], body())));
    }
    if ((req.headers["content-type"] ?? "").startsWith("multipart/form-data")) {
      const boundary = /boundary=(.+)$/.exec(req.headers["content-type"])[1];
      const parts = req.body.split(`--${boundary}`).slice(1, -1).map((p) => { const at = p.indexOf("\r\n\r\n"); return { head: p.slice(0, at), body: p.slice(at + 4, -2) }; });
      const payload = parts.find((p) => /name="payload_json"/.test(p.head));
      const files = parts.map((p) => /name="files\[(\d+)\]"; filename="([^"]+)"/.exec(p.head)).filter(Boolean).map((f) => f[2]);
      if (!payload) return reply(res, 400, { message: "Invalid Form Body", code: 50035 });
      const b = JSON.parse(payload.body);
      return reply(res, 200, { ...message(m[1], b), attachments: files.map((name, i) => ({ id: String(i + 1), filename: name })) });
    }
    const b = body();
    if (!b.content && !(b.embeds ?? []).length) return reply(res, 400, { message: "Cannot send an empty message", code: 50006 });
    if (!b.allowed_mentions) return reply(res, 400, { message: "this stand-in asks for allowed_mentions on every message", code: 0 });
    return reply(res, 200, message(m[1], b));
  }
  if (path === "/guilds/1/roles") {
    if (chat.rolesAsked++ === 0) { res.writeHead(429, { "content-type": "application/json", "x-ratelimit-global": "true", "retry-after": "1" }); return res.end(JSON.stringify({ message: "You are being rate limited.", retry_after: 0.5, global: true })); }
    return reply(res, 200, [{ id: "1", name: "@everyone", color: 0, position: 0, permissions: "0", managed: false, mentionable: false }, { id: "6", name: "Pro", color: 0x5865f2, position: 1, permissions: "0", managed: false, mentionable: true }]);
  }
  if (path === "/guilds/1/members") {
    const q = new URLSearchParams(req.url.split("?")[1] ?? "");
    const all = [5, 8, 13].map((n) => ({ user: { id: String(n), username: `member${n}` }, nick: null, roles: n === 5 ? ["6"] : [], joined_at: "2026-01-01T00:00:00Z" }));
    return reply(res, 200, all.filter((x) => Number(x.user.id) > Number(q.get("after") ?? 0)).slice(0, Number(q.get("limit") ?? 1)));
  }
  if ((m = path.match(/^\/applications\/4242\/guilds\/(\d+)\/commands$/)) && req.method === "PUT") return reply(res, 200, body().map((c, i) => ({ id: `c${i}`, application_id: "4242", ...c })));
  if ((m = path.match(/^\/webhooks\/4242\/([^/]+)\/messages\/@original$/)) && req.method === "PATCH") return reply(res, 200, message("111", body()));
  if ((m = path.match(/^\/webhooks\/4242\/([^/]+)$/)) && req.method === "POST") return reply(res, 200, message("111", body()));
  return reply(res, 404, { message: "404: Not Found", code: 0 });
};
const chatHandle = (req, res, path, query) => {
  if (path.startsWith("/slack/api/")) return slackHandle(req, res, path.slice("/slack/api/".length), req.method === "GET" ? Object.fromEntries(new URLSearchParams(query)) : Object.fromEntries(new URLSearchParams(req.body)));
  if (path.startsWith("/slack/upload/")) {
    const u = chat.uploads.get(path.slice("/slack/upload/".length));
    if (!u || !(req.headers["content-type"] ?? "").startsWith("multipart/form-data")) return reply(res, 404, { error: "no such upload" });
    u.got = req.raw.length;
    res.writeHead(200, { "content-type": "text/plain" });
    return res.end(`OK - ${u.length}`);
  }
  if (path.startsWith("/slack/respond/")) { res.writeHead(200, { "content-type": "application/json" }); return res.end('{"ok":true}'); }
  if (path === "/discord/webhooks/1/hook-token") {
    if (query !== "wait=true") return reply(res, 400, { message: "this stand-in asks for wait=true", code: 0 });
    const b = JSON.parse(req.body);
    return reply(res, 200, { id: String(++chat.ts), channel_id: "111", content: b.content, webhook_id: "1", author: { id: "1", username: b.username ?? "Hook", bot: true }, timestamp: new Date().toISOString() });
  }
  if (path.startsWith("/discord/api/v10/")) return discordHandle(req, res, path.slice("/discord/api/v10".length));
  return reply(res, 404, { error: "no such address at the stand-in" });
};

// ---- Notion (https://api.notion.com, version 2025-09-03), Airtable (https://api.airtable.com)
// and Linear (https://api.linear.app/graphql): the services a team's work lives in, one stand-in
// of the three at one address ("work"): /v1/… is Notion's, /v0/… Airtable's, /graphql Linear's.
// Each checks its token; Notion its version, a hundred blocks a request and how deep they nest;
// Airtable ten records a request; both note a request that came sooner than their rate allows.

const work = {
  notionToken: "ntn_standin_0123456789",
  airtableToken: "pat_standin.0123456789",
  linearKey: "lin_api_standin_0123456789",
  pages: new Map(),
  blocks: new Map(),
  kids: new Map(),
  // When each service was last asked, and how often too soon.
  last: {},
  tooSoon: { notion: 0, airtable: 0 },
  records: new Map(),
  hooks: new Map(),
  payloads: [],
};
const workPace = (who, gap) => {
  const t = Date.now();
  // (Give or take 40 ms: two requests that Mote spaced by `gap` arrive a little either side.)
  if (work.last[who] && t - work.last[who] < gap - 40) work.tooSoon[who] += 1;
  work.last[who] = t;
};
const notionError = (res, status, code, message) => reply(res, status, { object: "error", status, code, message, request_id: id("req") });
// Rich text as Notion gives it back: each piece with its plain_text, its href and every mark said.
const notionRichOut = (rich) => (rich ?? []).map((r) => ({ ...r, plain_text: r.text?.content ?? r.plain_text ?? "", href: r.text?.link?.url ?? null, annotations: { bold: false, italic: false, strikethrough: false, underline: false, code: false, color: "default", ...(r.annotations ?? {}) } }));
const notionPropOut = (name, v) => {
  const type = Object.keys(v).find((k) => k !== "type");
  let val = v[type];
  if (type === "title" || type === "rich_text") val = notionRichOut(val);
  return { id: name.slice(0, 4), type, [type]: val };
};
const notionPageOut = (p) => ({ object: "page", id: p.id, created_time: p.created, last_edited_time: p.edited, in_trash: p.trashed, url: `https://www.notion.so/${p.id.replaceAll("-", "")}`, parent: p.parent, properties: p.properties });
// A block as it was sent, kept as Notion would give it back; its children kept under it.
const notionKeep = (b, parent) => {
  const type = b.type;
  const inner = { ...(b[type] ?? {}) };
  const children = inner.children ?? [];
  delete inner.children;
  if (inner.rich_text) inner.rich_text = notionRichOut(inner.rich_text);
  if (inner.caption) inner.caption = notionRichOut(inner.caption);
  if (type === "table_row") inner.cells = inner.cells.map(notionRichOut);
  const kept = { object: "block", id: crypto.randomUUID(), type, [type]: inner, parent: { block_id: parent } };
  work.blocks.set(kept.id, kept);
  if (!work.kids.has(parent)) work.kids.set(parent, []);
  work.kids.get(parent).push(kept.id);
  for (const c of children) notionKeep(c, kept.id);
  return kept;
};
const notionBlockOut = (id) => ({ ...work.blocks.get(id), has_children: (work.kids.get(id) ?? []).length > 0 });
// What Notion refuses of blocks to append: more than a hundred, a piece of text over 2000
// characters, or nesting deeper than two levels in one request.
const notionBlocksBad = (blocks, depth) => {
  if (blocks.length > 100) return `body.children.length should be ≤ 100, instead was ${blocks.length}.`;
  for (const b of blocks) {
    const inner = b[b.type] ?? {};
    if ((inner.rich_text ?? []).some((r) => (r.text?.content ?? "").length > 2000)) return "body.children[].rich_text[].text.content.length should be ≤ 2000.";
    const kids = inner.children ?? [];
    if (kids.length && depth >= 2) return "body.children should nest at most two levels deep.";
    const bad = kids.length ? notionBlocksBad(kids, depth + 1) : "";
    if (bad) return bad;
  }
  return "";
};
// The filters the stand-in understands: a status, select or checkbox equals / does not equal,
// a number greater than, and `and` of those.
const notionFits = (p, f) => {
  if (!f) return true;
  if (f.and) return f.and.every((g) => notionFits(p, g));
  if (f.or) return f.or.some((g) => notionFits(p, g));
  const prop = p.properties[f.property];
  const type = Object.keys(f).find((k) => k !== "property");
  const test = f[type];
  const v = prop ? (type === "status" || type === "select" ? prop[type]?.name : prop[type]) : null;
  if ("equals" in test) return v === test.equals;
  if ("does_not_equal" in test) return v !== test.does_not_equal;
  if ("greater_than" in test) return Number(v) > test.greater_than;
  return true;
};
const notionHandle = (req, res, path, query) => {
  workPace("notion", 333);
  if (req.headers.authorization !== `Bearer ${work.notionToken}`) return notionError(res, 401, "unauthorized", "API token is invalid.");
  if (req.headers["notion-version"] !== "2025-09-03") return notionError(res, 400, "missing_version", "Notion-Version header failed validation: it should be 2025-09-03 here.");
  const body = req.body ? JSON.parse(req.body) : {};
  const q = new URLSearchParams(query);
  let m;
  if (req.method === "GET" && path === "/v1/databases/dbdb00000000400080000000000000a1")
    return reply(res, 200, { object: "database", id: "dbdb0000-0000-4000-8000-0000000000a1", data_sources: [{ id: "da7a5000-0000-4000-8000-0000000000a1", name: "Tasks" }] });
  if ((m = path.match(/^\/v1\/data_sources\/([0-9a-f]{32})\/query$/)) && req.method === "POST") {
    if (m[1] !== "da7a50000000400080000000000000a1") return notionError(res, 404, "object_not_found", `Could not find data_source with ID: ${m[1]}.`);
    const rows = [...work.pages.values()].filter((p) => p.parent.data_source_id && !p.trashed && notionFits(p, body.filter));
    const size = Math.min(100, body.page_size ?? 100);
    const from = Number(body.start_cursor ?? 0);
    const page = rows.slice(from, from + size);
    const more = from + size < rows.length;
    return reply(res, 200, { object: "list", results: page.map(notionPageOut), has_more: more, next_cursor: more ? String(from + size) : null, type: "page_or_data_source" });
  }
  if (req.method === "POST" && path === "/v1/pages") {
    const parent = body.parent ?? {};
    if (parent.type === "data_source_id" && parent.data_source_id !== "da7a50000000400080000000000000a1") return notionError(res, 404, "object_not_found", "Could not find data_source.");
    const bad = notionBlocksBad(body.children ?? [], 1);
    if (bad) return notionError(res, 400, "validation_error", bad);
    const pid = crypto.randomUUID();
    const props = {};
    for (const [k, v] of Object.entries(body.properties ?? {})) props[k] = notionPropOut(k, v);
    const p = { id: pid, parent, properties: props, created: new Date().toISOString(), edited: new Date().toISOString(), trashed: false };
    work.pages.set(pid, p);
    for (const b of body.children ?? []) notionKeep(b, pid);
    return reply(res, 200, notionPageOut(p));
  }
  if ((m = path.match(/^\/v1\/pages\/([0-9a-f]{32})$/))) {
    const p = [...work.pages.values()].find((x) => x.id.replaceAll("-", "") === m[1]);
    if (!p) return notionError(res, 404, "object_not_found", `Could not find page with ID: ${m[1]}. Make sure the relevant pages and databases are shared with your integration.`);
    if (req.method === "PATCH") {
      for (const [k, v] of Object.entries(body.properties ?? {})) p.properties[k] = notionPropOut(k, v);
      if ("in_trash" in body) p.trashed = body.in_trash;
      p.edited = new Date().toISOString();
    }
    return reply(res, 200, notionPageOut(p));
  }
  const blockOf = (bare) => [...work.pages.keys(), ...work.blocks.keys()].find((k) => k.replaceAll("-", "") === bare);
  if ((m = path.match(/^\/v1\/blocks\/([0-9a-f]{32})\/children$/))) {
    const at = blockOf(m[1]);
    if (!at) return notionError(res, 404, "object_not_found", `Could not find block with ID: ${m[1]}.`);
    if (req.method === "PATCH") {
      const bad = notionBlocksBad(body.children ?? [], 1);
      if (bad) return notionError(res, 400, "validation_error", bad);
      const made = (body.children ?? []).map((b) => notionKeep(b, at));
      return reply(res, 200, { object: "list", results: made.map((b) => notionBlockOut(b.id)), has_more: false, next_cursor: null });
    }
    const all = (work.kids.get(at) ?? []).filter((k) => !work.blocks.get(k).in_trash);
    const size = Math.min(100, Number(q.get("page_size") ?? 100));
    const from = Number(q.get("start_cursor") ?? 0);
    const more = from + size < all.length;
    return reply(res, 200, { object: "list", results: all.slice(from, from + size).map(notionBlockOut), has_more: more, next_cursor: more ? String(from + size) : null });
  }
  if ((m = path.match(/^\/v1\/blocks\/([0-9a-f]{32})$/)) && req.method === "DELETE") {
    const at = blockOf(m[1]);
    if (!at || !work.blocks.has(at)) return notionError(res, 404, "object_not_found", `Could not find block with ID: ${m[1]}.`);
    const b = work.blocks.get(at);
    b.in_trash = true;
    return reply(res, 200, notionBlockOut(at));
  }
  if (req.method === "POST" && path === "/v1/search") {
    const words = (body.query ?? "").toLowerCase();
    const found = [...work.pages.values()].filter((p) => Object.values(p.properties).some((v) => v.type === "title" && v.title.map((t) => t.plain_text).join("").toLowerCase().includes(words)));
    return reply(res, 200, { object: "list", results: found.map(notionPageOut), has_more: false, next_cursor: null });
  }
  return notionError(res, 400, "invalid_request_url", `The stand-in has no ${req.method} ${path}.`);
};

const airtableError = (res, status, type, message) => reply(res, status, { error: message === undefined ? type : { type, message } });
const airtableOut = (r) => ({ id: r.id, createdTime: r.created, fields: r.fields });
// A formula the stand-in reads: `{Field} = "value"`, or `` (all).
const airtableFits = (r, formula) => {
  if (!formula) return true;
  const m = formula.match(/^\{([^}]+)\} = "((?:[^"\\]|\\.)*)"$/);
  if (!m) return true;
  return String(r.fields[m[1]] ?? "") === m[2].replace(/\\(.)/g, "$1");
};
const airtableChanged = (made, changed, gone) => {
  const tx = work.payloads.length + 1;
  const created = Object.fromEntries(made.map((r) => [r.id, { cellValuesByFieldId: r.fields, createdTime: r.created }]));
  const changes = Object.fromEntries(changed.map((r) => [r.id, { current: { cellValuesByFieldId: r.fields }, previous: { cellValuesByFieldId: {} } }]));
  work.payloads.push({ timestamp: new Date().toISOString(), baseTransactionNumber: tx, payloadFormat: "v0", actionMetadata: { source: "publicApi", sourceMetadata: {} }, changedTablesById: { tblTasks: { createdRecordsById: created, changedRecordsById: changes, destroyedRecordIds: gone } } });
  for (const h of work.hooks.values()) {
    const body = JSON.stringify({ base: { id: "appStandin" }, webhook: { id: h.id }, timestamp: new Date().toISOString() });
    const mac = crypto.createHmac("sha256", Buffer.from(h.mac, "base64")).update(body).digest("hex");
    fetch(h.url, { method: "POST", headers: { "content-type": "application/json", "x-airtable-content-mac": `hmac-sha256=${mac}` }, body }).catch(() => {});
  }
};
const airtableHandle = (req, res, path, query) => {
  workPace("airtable", 200);
  if (req.headers.authorization !== `Bearer ${work.airtableToken}`) return airtableError(res, 401, "AUTHENTICATION_REQUIRED", "Authentication required");
  const body = req.body ? JSON.parse(req.body) : {};
  let m;
  if ((m = path.match(/^\/v0\/bases\/appStandin\/webhooks(?:\/([^/]+)(\/payloads|\/refresh)?)?$/))) {
    if (req.method === "POST" && !m[1]) {
      const h = { id: id("ach"), url: body.notificationUrl, mac: Buffer.from(`mac-${count}-standin`).toString("base64"), cursor: work.payloads.length + 1 };
      work.hooks.set(h.id, h);
      return reply(res, 200, { id: h.id, macSecretBase64: h.mac, expirationTime: new Date(Date.now() + 7 * 86400000).toISOString() });
    }
    if (m[2] === "/payloads") {
      const from = Number(new URLSearchParams(query).get("cursor") ?? 1);
      const page = work.payloads.slice(from - 1, from - 1 + 2);
      return reply(res, 200, { payloads: page, cursor: from + page.length, mightHaveMore: from - 1 + 2 < work.payloads.length });
    }
    return airtableError(res, 404, "NOT_FOUND");
  }
  if (!(m = path.match(/^\/v0\/appStandin\/(Tasks|tblTasks)(?:\/(listRecords|rec\w+))?$/))) return airtableError(res, 403, "INVALID_PERMISSIONS_OR_MODEL_NOT_FOUND", "Invalid permissions, or the requested model was not found. Check that both your user and your token have the required permissions, and that the model names and/or ids are correct.");
  const [, , rest] = m;
  if (req.method === "POST" && rest === "listRecords") {
    const rows = [...work.records.values()].filter((r) => airtableFits(r, body.filterByFormula)).sort((a, b) => a.created.localeCompare(b.created) || a.id.localeCompare(b.id));
    const size = Math.min(100, body.pageSize ?? 100);
    const from = body.offset ? Number(body.offset.split("/")[1]) : 0;
    const page = rows.slice(from, from + size).map((r) => (body.fields ? { ...r, fields: Object.fromEntries(Object.entries(r.fields).filter(([k]) => body.fields.includes(k))) } : r));
    return reply(res, 200, { records: page.map(airtableOut), ...(from + size < rows.length ? { offset: `itr${count}/${from + size}` } : {}) });
  }
  if (rest && req.method === "GET") {
    const r = work.records.get(rest);
    return r ? reply(res, 200, airtableOut(r)) : airtableError(res, 404, "NOT_FOUND");
  }
  if (req.method === "DELETE") {
    const ids = new URLSearchParams(query).getAll("records[]");
    if (ids.length > 10) return airtableError(res, 422, "INVALID_RECORDS", "You can delete at most 10 records at a time");
    const gone = ids.filter((i) => work.records.delete(i));
    airtableChanged([], [], gone);
    return reply(res, 200, { records: gone.map((i) => ({ id: i, deleted: true })) });
  }
  const records = body.records ?? [];
  if (records.length > 10) return airtableError(res, 422, "INVALID_RECORDS", "You can create, update or upsert at most 10 records at a time");
  for (const r of records)
    for (const [k, v] of Object.entries(r.fields ?? {}))
      if (k === "Points" && typeof v !== "number" && !(body.typecast && !isNaN(Number(v)))) return airtableError(res, 422, "INVALID_VALUE_FOR_COLUMN", `Field "Points" cannot accept the provided value`);
  const fix = (f) => (body.typecast && f.Points !== undefined ? { ...f, Points: Number(f.Points) } : f);
  if (req.method === "POST") {
    const made = records.map((r) => ({ id: id("rec"), created: new Date().toISOString(), fields: fix(r.fields) }));
    for (const r of made) work.records.set(r.id, r);
    airtableChanged(made, [], []);
    return reply(res, 200, { records: made.map(airtableOut) });
  }
  if (req.method === "PATCH") {
    const merge = body.performUpsert?.fieldsToMergeOn;
    const out = [], madeIds = [], updatedIds = [];
    for (const r of records) {
      let had = r.id ? work.records.get(r.id) : merge ? [...work.records.values()].find((x) => merge.every((f) => x.fields[f] === r.fields[f])) : null;
      if (!had && !merge) return airtableError(res, 404, "NOT_FOUND");
      if (!had) {
        had = { id: id("rec"), created: new Date().toISOString(), fields: {} };
        work.records.set(had.id, had);
        madeIds.push(had.id);
      } else updatedIds.push(had.id);
      had.fields = { ...had.fields, ...fix(r.fields) };
      out.push(had);
    }
    airtableChanged(out.filter((r) => madeIds.includes(r.id)), out.filter((r) => updatedIds.includes(r.id)), []);
    return reply(res, 200, { records: out.map(airtableOut), ...(merge ? { createdRecords: madeIds, updatedRecords: updatedIds } : {}) });
  }
  return airtableError(res, 404, "NOT_FOUND");
};

const workHandle = (req, res, path, query, body) => {
  if (path === "/_work/soon") return reply(res, 200, work.tooSoon);
  if (path.startsWith("/v1/")) return notionHandle(req, res, path, query);
  if (path.startsWith("/v0/")) return airtableHandle(req, res, path, query);
  if (path === "/graphql") return linearHandle(req, res);
  return reply(res, 404, { error: `the stand-in has no ${path}` });
};
// Linear's GraphQL API: the operation is told from its query's text (the stand-in is no GraphQL
// server: it knows the queries the extension sends), the variables are what it acts on.
const linear = { issues: [], comments: [], teams: [{ id: "tm1", key: "ENG", name: "Engineering" }], states: [{ id: "st1", name: "Todo", type: "unstarted" }, { id: "st2", name: "In Progress", type: "started" }, { id: "st3", name: "Done", type: "completed" }] };
const linearOut = (i) => ({ ...i, state: linear.states.find((s) => s.id === i.stateId), team: { id: i.teamId, key: "ENG" }, assignee: null, labels: { nodes: [] } });
const linearError = (res, status, message, code, type) => reply(res, status, { errors: [{ message, extensions: { code, type, userPresentableMessage: message } }] });
const linearHandle = (req, res) => {
  const auth = req.headers.authorization ?? "";
  if (auth !== work.linearKey && !auth.startsWith("Bearer ")) return linearError(res, 400, "Authentication required, not authenticated", "AUTHENTICATION_ERROR", "authentication error");
  if (auth.startsWith("lin_api_") && auth !== work.linearKey) return linearError(res, 400, "Authentication required, not authenticated", "AUTHENTICATION_ERROR", "authentication error");
  const { query, variables: v = {} } = JSON.parse(req.body || "{}");
  if (typeof query !== "string") return linearError(res, 400, "Must provide query string.", "GRAPHQL_PARSE_FAILED", "graphql error");
  const head = { "x-ratelimit-requests-limit": "1500", "x-ratelimit-requests-remaining": "1499" };
  const ok = (data) => reply(res, 200, { data }, head);
  if (query.includes("issueCreate(")) {
    if (!v.input?.teamId || !v.input?.title) return linearError(res, 400, "Argument Validation Error", "INVALID_INPUT", "invalid input");
    if (v.input.teamId !== "tm1") return linearError(res, 200, "Could not find referenced Team.", "ENTITY_NOT_FOUND", "invalid input");
    const n = linear.issues.length + 1;
    const i = { id: `iss${n}`, identifier: `ENG-${n}`, url: `https://linear.app/standin/issue/ENG-${n}`, priority: 0, estimate: null, dueDate: null, stateId: "st1", createdAt: new Date().toISOString(), updatedAt: new Date().toISOString(), description: "", ...v.input };
    linear.issues.push(i);
    return ok({ issueCreate: { success: true, issue: linearOut(i) } });
  }
  if (query.includes("issueUpdate(")) {
    const i = linear.issues.find((x) => x.id === v.id || x.identifier === v.id);
    if (!i) return linearError(res, 200, "Could not find referenced Issue.", "ENTITY_NOT_FOUND", "invalid input");
    Object.assign(i, v.input, { updatedAt: new Date().toISOString() });
    return ok({ issueUpdate: { success: true, issue: linearOut(i) } });
  }
  if (query.includes("commentCreate(")) {
    const c = { id: `cm${linear.comments.length + 1}`, issueId: v.input.issueId, body: v.input.body, url: "https://linear.app/c", createdAt: new Date().toISOString(), user: { id: "u1", name: "Stand-in" } };
    linear.comments.push(c);
    return ok({ commentCreate: { success: true, comment: c } });
  }
  if (query.includes("comments(first")) {
    const i = linear.issues.find((x) => x.id === v.id || x.identifier === v.id);
    return ok({ issue: i ? { comments: { nodes: linear.comments.filter((c) => c.issueId === i.id), pageInfo: { hasNextPage: false, endCursor: null } } } : null });
  }
  if (query.includes("issues(filter")) {
    const notDone = v.filter?.state?.type?.nin;
    const rows = linear.issues.filter((i) => !notDone || !notDone.includes(linear.states.find((s) => s.id === i.stateId).type));
    const from = v.after ? Number(v.after.slice(1)) : 0;
    const page = rows.slice(from, from + v.first);
    const more = from + v.first < rows.length;
    return ok({ issues: { nodes: page.map(linearOut), pageInfo: { hasNextPage: more, endCursor: more ? `c${from + v.first}` : null } } });
  }
  if (query.includes("issue(id")) {
    const i = linear.issues.find((x) => x.id === v.id || x.identifier === v.id);
    return i ? ok({ issue: linearOut(i) }) : linearError(res, 200, "Could not find referenced Issue.", "ENTITY_NOT_FOUND", "invalid input");
  }
  if (query.includes("teams(")) return ok({ teams: { nodes: linear.teams } });
  if (query.includes("workflowStates(")) return ok({ workflowStates: { nodes: v.team === "tm1" ? linear.states : [] } });
  if (query.includes("viewer")) return ok({ viewer: { id: "u1", name: "Stand-in", email: "standin@linear.test" } });
  return linearError(res, 400, "Cannot query that here.", "GRAPHQL_VALIDATION_FAILED", "graphql error");
};

// ---- GitHub (REST at /, GraphQL at /graphql, an upload address at /uploads) and Telegram's Bot
// API (/bot<token>/<method>, /file/bot<token>/<path>), one stand-in of both (`code`). GitHub's
// App JWTs are checked with the public half of tests/fixtures/github/app-key.pem, as GitHub
// checks them with the App's; lists come two a page (whatever per_page says) so that paging is
// seen. The webhooks GitHub and Telegram would send the program are sent by the run itself.
import fs from "node:fs";
const code = {
  pat: "ghp_standin_0123456789",
  installation: "ghs_standin_installation_1",
  appId: "1001",
  appKey: crypto.createPublicKey(fs.readFileSync(new URL("./fixtures/github/app-key.pem", import.meta.url))),
  tokensMade: 0,
  issues: [],
  comments: [],
  files: new Map([["README.md", { text: "# Shop\n", sha: "sha-readme-1" }]]),
  releases: [],
  checks: [],
  tg: "123456:standin-token-abc",
  tgUpdates: [],
  tgWaiting: [],
  tgNext: 1,
  tgMessages: 0,
  tgHook: null,
};
const ghError = (res, status, message, more = {}) => reply(res, status, { message, documentation_url: "https://docs.github.com/rest", ...more }, { "x-github-request-id": id("GH") });
const ghIssue = (i) => ({ number: i.number, title: i.title, body: i.body ?? null, state: i.state, state_reason: i.reason ?? null, user: { login: "ada" }, labels: (i.labels ?? []).map((name) => ({ name })), assignees: [], comments: code.comments.filter((c) => c.issue === i.number).length, html_url: `https://github.com/acme/shop/issues/${i.number}`, created_at: "2026-11-27T10:00:00Z", updated_at: "2026-11-27T10:00:00Z" });
// The App's JWT, as GitHub checks it: RS256 under the App's key, its iss the App's, ten minutes at most.
const ghJwtOk = (token) => {
  const [h, p, s] = token.split(".");
  if (!s) return "not a JWT";
  const head = JSON.parse(Buffer.from(h, "base64url").toString());
  const body = JSON.parse(Buffer.from(p, "base64url").toString());
  if (head.alg !== "RS256") return "alg is not RS256";
  if (!crypto.verify("RSA-SHA256", Buffer.from(`${h}.${p}`), code.appKey, Buffer.from(s, "base64url"))) return "the signature is not the App's key's";
  if (`${body.iss}` !== code.appId) return "the iss is not this App's";
  if (body.exp - body.iat > 600) return "'Expiration time' claim ('exp') is too far in the future";
  if (body.exp < Date.now() / 1000) return "'Expiration time' claim ('exp') must be a numeric value representing the future time";
  return "";
};
const ghPage = (req, res, query, items, key) => {
  const q = new URLSearchParams(query);
  const page = Number(q.get("page") ?? 1);
  const slice = items.slice((page - 1) * 2, page * 2);
  const headers = { "x-github-request-id": id("GH") };
  const at = `http://localhost:${port}${req.url.split("?")[0]}`;
  if (page * 2 < items.length) {
    q.set("page", String(page + 1));
    headers.link = `<${at}?${q}>; rel="next", <${at}?page=${Math.ceil(items.length / 2)}>; rel="last"`;
  }
  return reply(res, 200, key ? { total_count: items.length, [key]: slice } : slice, headers);
};
const githubHandle = (req, res, path, query) => {
  if (!req.headers["user-agent"]) return ghError(res, 403, "Request forbidden by administrative rules. Please make sure your request has a User-Agent header.");
  if (req.headers["x-github-api-version"] !== "2022-11-28") return ghError(res, 400, "this stand-in asks for X-GitHub-Api-Version: 2022-11-28");
  const auth = (req.headers.authorization ?? "").replace(/^Bearer /, "");
  const body = () => { try { return JSON.parse(req.body); } catch { return {}; } };
  let m;
  if (path.startsWith("/app/") || path === "/repos/acme/shop/installation") {
    const why = ghJwtOk(auth);
    if (why) return ghError(res, 401, `A JSON web token could not be decoded: ${why}`);
    if (path === "/repos/acme/shop/installation") return reply(res, 200, { id: 1, account: { login: "acme" } });
    if (path === "/app/installations/1/access_tokens" && req.method === "POST") {
      code.tokensMade++;
      return reply(res, 201, { token: code.installation, expires_at: new Date(Date.now() + 3600000).toISOString(), permissions: { checks: "write", issues: "write" } });
    }
    return ghError(res, 404, "Not Found");
  }
  if (auth !== code.pat && auth !== code.installation) return ghError(res, 401, "Bad credentials");
  if (path === "/graphql") {
    const b = body();
    if (/nope/.test(b.query)) return reply(res, 200, { data: { repository: null }, errors: [{ type: "NOT_FOUND", path: ["repository"], locations: [{ line: 1, column: 3 }], message: "Could not resolve to a Repository with the name 'acme/nope'." }] });
    const from = b.variables?.after ? Number(Buffer.from(b.variables.after, "base64").toString().split(":")[1]) : 0;
    const nodes = code.issues.slice(from, from + 2).map((i) => ({ number: i.number, title: i.title }));
    const more = from + 2 < code.issues.length;
    return reply(res, 200, { data: { repository: { issues: { totalCount: code.issues.length, nodes, pageInfo: { hasNextPage: more, endCursor: Buffer.from(`cursor:${from + 2}`).toString("base64") } } } } });
  }
  if (path === "/repos/acme/shop" && req.method === "GET") return reply(res, 200, { id: 1, full_name: "acme/shop", private: true, description: "The shop", default_branch: "main", html_url: "https://github.com/acme/shop", archived: false });
  if (path === "/repos/acme/shop/issues" && req.method === "POST") {
    const b = body();
    if (!b.title) return ghError(res, 422, "Validation Failed", { errors: [{ resource: "Issue", field: "title", code: "missing_field" }] });
    const i = { number: code.issues.length + 1, title: b.title, body: b.body, labels: b.labels, state: "open" };
    code.issues.push(i);
    return reply(res, 201, ghIssue(i));
  }
  if (path === "/repos/acme/shop/issues" && req.method === "GET") {
    const state = new URLSearchParams(query).get("state") ?? "open";
    return ghPage(req, res, query, code.issues.filter((i) => state === "all" || i.state === state).map(ghIssue).reverse());
  }
  if ((m = path.match(/^\/repos\/acme\/shop\/issues\/(\d+)$/))) {
    const i = code.issues.find((x) => x.number === Number(m[1]));
    if (!i) return ghError(res, 404, "Not Found");
    if (req.method === "PATCH") Object.assign(i, { state: body().state ?? i.state, reason: body().state_reason ?? i.reason, title: body().title ?? i.title });
    return reply(res, 200, ghIssue(i));
  }
  if ((m = path.match(/^\/repos\/acme\/shop\/issues\/(\d+)\/comments$/))) {
    if (req.method === "POST") {
      const c = { id: 900 + code.comments.length, issue: Number(m[1]), body: body().body };
      code.comments.push(c);
      return reply(res, 201, { id: c.id, body: c.body, user: { login: "shop-bot[bot]" }, html_url: `https://github.com/acme/shop/issues/${m[1]}#issuecomment-${c.id}`, created_at: "2026-11-27T10:00:00Z" });
    }
    return ghPage(req, res, query, code.comments.filter((c) => c.issue === Number(m[1])).map((c) => ({ id: c.id, body: c.body, user: { login: "shop-bot[bot]" } })));
  }
  if ((m = path.match(/^\/repos\/acme\/shop\/contents\/(.+)$/))) {
    const name = decodeURIComponent(m[1]);
    const f = code.files.get(name);
    if (req.method === "GET") {
      if (!f) return ghError(res, 404, "Not Found");
      const b64 = Buffer.from(f.text).toString("base64").replace(/(.{60})/g, "$1\n");
      return reply(res, 200, { type: "file", name: name.split("/").pop(), path: name, sha: f.sha, size: Buffer.byteLength(f.text), encoding: "base64", content: b64 });
    }
    if (req.method === "PUT") {
      const b = body();
      if (!b.message) return ghError(res, 422, "Invalid request.\n\n\"message\" wasn't supplied.");
      if (f && b.sha !== f.sha) return ghError(res, 409, `${name} does not match ${b.sha ?? "(none)"}`);
      if (!f && b.sha) return ghError(res, 422, "Invalid request.\n\n\"sha\" was given for a file that is not there.");
      const sha = `sha-${crypto.createHash("sha1").update(b.content).digest("hex").slice(0, 10)}`;
      code.files.set(name, { text: Buffer.from(b.content, "base64").toString(), sha });
      return reply(res, f ? 200 : 201, { content: { path: name, sha }, commit: { sha: `commit-${sha.slice(4)}`, message: b.message } });
    }
  }
  if (path === "/repos/acme/shop/check-runs" && req.method === "POST") {
    if (auth !== code.installation) return ghError(res, 403, "You must authenticate via a GitHub App.");
    const b = body();
    const c = { id: 7000 + code.checks.length, name: b.name, head_sha: b.head_sha, status: b.status ?? "queued", conclusion: b.conclusion ?? null };
    code.checks.push(c);
    return reply(res, 201, { ...c, html_url: `https://github.com/acme/shop/runs/${c.id}` });
  }
  if ((m = path.match(/^\/repos\/acme\/shop\/check-runs\/(\d+)$/)) && req.method === "PATCH") {
    const c = code.checks.find((x) => x.id === Number(m[1]));
    if (!c) return ghError(res, 404, "Not Found");
    const b = body();
    if (b.status === "completed" && !b.conclusion) return ghError(res, 422, "Validation Failed", { errors: ["conclusion is required when status is completed"] });
    Object.assign(c, { status: b.status ?? c.status, conclusion: b.conclusion ?? c.conclusion, output: b.output });
    return reply(res, 200, c);
  }
  if ((m = path.match(/^\/repos\/acme\/shop\/commits\/([^/]+)\/check-runs$/))) return ghPage(req, res, query, code.checks.filter((c) => c.head_sha === m[1]), "check_runs");
  if ((m = path.match(/^\/repos\/acme\/shop\/statuses\/(\w+)$/)) && req.method === "POST") {
    const b = body();
    if (!["pending", "success", "failure", "error"].includes(b.state)) return ghError(res, 422, "Validation Failed", { errors: [{ field: "state", code: "invalid" }] });
    return reply(res, 201, { id: 31, state: b.state, context: b.context });
  }
  if (path === "/repos/acme/shop/releases" && req.method === "POST") {
    const b = body();
    if (code.releases.some((r) => r.tag_name === b.tag_name)) return ghError(res, 422, "Validation Failed", { errors: [{ resource: "Release", code: "already_exists", field: "tag_name" }] });
    const n = 50 + code.releases.length;
    const r = { id: n, tag_name: b.tag_name, name: b.name ?? b.tag_name, body: b.generate_release_notes ? "## What's Changed\n* Lamps" : b.body ?? "", draft: !!b.draft, prerelease: !!b.prerelease, html_url: `https://github.com/acme/shop/releases/tag/${b.tag_name}`, upload_url: `http://localhost:${port}/uploads/repos/acme/shop/releases/${n}/assets{?name,label}` };
    code.releases.push(r);
    return reply(res, 201, r);
  }
  if ((m = path.match(/^\/uploads\/repos\/acme\/shop\/releases\/(\d+)\/assets$/)) && req.method === "POST") {
    const name = new URLSearchParams(query).get("name");
    if (!name) return ghError(res, 422, "name is asked for");
    return reply(res, 201, { id: 1, name, size: req.raw.length, content_type: req.headers["content-type"], browser_download_url: `https://github.com/acme/shop/releases/download/v1/${name}` });
  }
  if (path === "/repos/acme/shop/actions/workflows/deploy.yml/dispatches" && req.method === "POST") {
    if (!body().ref) return ghError(res, 422, "Invalid request.\n\n\"ref\" wasn't supplied.");
    res.writeHead(204);
    return res.end();
  }
  return ghError(res, 404, "Not Found");
};
const tgOk = (res, result) => reply(res, 200, { ok: true, result });
const tgNo = (res, status, description, parameters) => reply(res, status, { ok: false, error_code: status, description, ...(parameters ? { parameters } : {}) });
const tgMessage = (chat, more = {}) => ({ message_id: ++code.tgMessages, date: 1767225600, chat: { id: Number(chat), type: "private", first_name: "Ada" }, from: { id: 1, is_bot: true, first_name: "Shop", username: "shop_bot" }, ...more });
// What arrived of a form's parts: {name: text, or {filename, type, size}}.
const tgParts = (req) => {
  const boundary = (req.headers["content-type"] ?? "").split("boundary=")[1];
  const out = {};
  if (!boundary) return out;
  for (const part of req.raw.toString("latin1").split(`--${boundary}`)) {
    const at = part.indexOf("\r\n\r\n");
    if (at < 0) continue;
    const head = part.slice(0, at);
    const name = head.match(/name="([^"]+)"/)?.[1];
    if (!name) continue;
    const value = part.slice(at + 4).replace(/\r\n$/, "");
    const file = head.match(/filename="([^"]*)"/)?.[1];
    out[name] = file !== undefined ? { filename: file, type: head.match(/Content-Type: (.+)/i)?.[1]?.trim(), size: value.length } : value;
  }
  return out;
};
const tgFlush = () => {
  while (code.tgWaiting.length && code.tgUpdates.length) {
    const w = code.tgWaiting.shift();
    clearTimeout(w.timer);
    w.answer();
  }
};
const telegramHandle = (req, res, path) => {
  let m = path.match(/^\/file\/bot([^/]+)\/(.+)$/);
  if (m) {
    if (m[1] !== code.tg) return tgNo(res, 404, "Not Found");
    res.writeHead(200, { "content-type": "application/octet-stream" });
    return res.end(`the bytes of ${m[2]}`);
  }
  m = path.match(/^\/bot([^/]+)\/(\w+)$/);
  if (!m || m[1] !== code.tg) return tgNo(res, 401, "Unauthorized");
  const method = m[2];
  const multipart = (req.headers["content-type"] ?? "").startsWith("multipart/form-data");
  let b = {};
  try { b = multipart ? tgParts(req) : req.body ? JSON.parse(req.body) : {}; } catch { return tgNo(res, 400, "Bad Request: the body is not JSON"); }
  if (method === "getMe") return tgOk(res, { id: 1, is_bot: true, first_name: "Shop", username: "shop_bot" });
  if (method === "sendMessage") {
    if (!b.text) return tgNo(res, 400, "Bad Request: message text is empty");
    if (String(b.chat_id) === "404") return tgNo(res, 400, "Bad Request: chat not found");
    if (String(b.chat_id) === "403") return tgNo(res, 403, "Forbidden: bot was blocked by the user");
    return tgOk(res, tgMessage(b.chat_id, { text: b.text, reply_markup: b.reply_markup }));
  }
  if (method === "sendPhoto" || method === "sendDocument") {
    const kind = method === "sendPhoto" ? "photo" : "document";
    const f = b[kind];
    if (!f) return tgNo(res, 400, `Bad Request: there is no ${kind} in the request`);
    const fileId = typeof f === "string" ? f : `file-${f.filename}-${f.size}`;
    const seen = kind === "photo" ? { photo: [{ file_id: `${fileId}-small`, file_unique_id: "u1", file_size: 10 }, { file_id: fileId, file_unique_id: "u2", file_size: typeof f === "string" ? 1000 : f.size }] } : { document: { file_id: fileId, file_unique_id: "u3", file_name: f.filename ?? "file", mime_type: f.type, file_size: f.size ?? 0 } };
    let markup;
    try { markup = typeof b.reply_markup === "string" ? JSON.parse(b.reply_markup) : b.reply_markup; } catch { return tgNo(res, 400, "Bad Request: can't parse reply keyboard markup JSON object"); }
    return tgOk(res, tgMessage(b.chat_id, { caption: b.caption, reply_markup: markup, ...seen }));
  }
  if (method === "editMessageText") return b.message_id ? tgOk(res, tgMessage(b.chat_id, { message_id: b.message_id, text: b.text })) : tgNo(res, 400, "Bad Request: message identifier is not specified");
  if (method === "answerCallbackQuery") return b.callback_query_id ? tgOk(res, true) : tgNo(res, 400, "Bad Request: query is too old and response timeout expired or query ID is invalid");
  if (method === "getFile") return tgOk(res, { file_id: b.file_id, file_unique_id: "u9", file_size: 20, file_path: `documents/${b.file_id}.txt` });
  if (method === "setWebhook") {
    if (b.secret_token && !/^[A-Za-z0-9_-]{1,256}$/.test(b.secret_token)) return tgNo(res, 400, "Bad Request: secret token contains unallowed characters");
    code.tgHook = b;
    return tgOk(res, true);
  }
  if (method === "getUpdates") {
    const offset = Number(b.offset ?? 0);
    code.tgUpdates = code.tgUpdates.filter((u) => u.update_id >= offset);
    const answer = () => tgOk(res, code.tgUpdates.slice(0, 100));
    if (code.tgUpdates.length) return answer();
    // (A long poll: answered when an update comes, or after its timeout, a second at most here.)
    const w = { answer };
    w.timer = setTimeout(() => { code.tgWaiting = code.tgWaiting.filter((x) => x !== w); answer(); }, Math.min(1000, Number(b.timeout ?? 0) * 1000));
    code.tgWaiting.push(w);
    return;
  }
  return tgNo(res, 404, "Not Found");
};
const codeHandle = (req, res, path, query) => {
  // (For the run: an update for the bot, as someone's message or press would make one.)
  if (path === "/_tg/update") {
    const u = { update_id: code.tgNext++, ...JSON.parse(req.body) };
    code.tgUpdates.push(u);
    tgFlush();
    return reply(res, 200, u);
  }
  if (path === "/_tg/hook") return reply(res, 200, code.tgHook ?? {});
  if (path === "/_gh/tokens") return reply(res, 200, { made: code.tokensMade });
  if (path.startsWith("/bot") || path.startsWith("/file/bot")) return telegramHandle(req, res, path);
  return githubHandle(req, res, path, query);
};

const services = { stripe: stripeHandle, resend: resendHandle, cloudflare: cloudflareHandle, replicate: replicateHandle, s3: s3Handle, anthropic: anthropicHandle, openai: openaiHandle, responses: responsesHandle, gemini: geminiHandle, more: moreHandle, chat: chatHandle, work: workHandle, code: codeHandle, paypal: paypalHandle, paddle: paddleHandle, polar: polarHandle };

http
  .createServer((req, res) => {
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", () => {
      const raw = Buffer.concat(chunks);
      req.body = raw.length > 1048576 ? `(${raw.length} bytes)` : raw.toString("utf8");
      req.raw = raw;
      const u = new URL(req.url, `http://localhost:${port}`);
      const path = u.pathname;
      const query = u.search.slice(1);
      if (path === "/_sent") return reply(res, 200, sent);
      if (path === "/_s3/keys") return reply(res, 200, { keys: [...s3.objects].map(([key, o]) => ({ key, size: o.data.length, type: o.type })), uploads: s3.uploads.size, ranges: s3.ranges });
      if (path === "/_s3/refuse") {
        s3.refuse.set(u.searchParams.get("key"), Number(u.searchParams.get("times") ?? 1));
        return reply(res, 200, { ok: true });
      }
      if (path === "/_s3/age") {
        const key = u.searchParams.get("key");
        for (const [k, o] of s3.objects) if (!key || k === key) o.at = new Date(Date.parse(o.at) - Number(u.searchParams.get("ms"))).toISOString();
        return reply(res, 200, { ok: true });
      }
      if (path === "/_next") {
        const n = JSON.parse(req.body);
        for (let i = 0; i < (n.times ?? 1); i++) next.push(n);
        return reply(res, 200, { ok: true });
      }
      sent.push({ method: req.method, path, query, headers: req.headers, body: req.body });
      if (next.length) {
        const n = next.shift();
        return reply(res, n.status, n.json, n.headers ?? {});
      }
      services[service](req, res, path, query, req.body);
    });
  })
  .listen(Number(port));
