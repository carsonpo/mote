// The mail extension against stand-ins (tests/all.sh real_svc_mail): one build of
// tests/svc_mail/app.mote started at a stand-in Resend and at a stand-in Cloudflare Email
// Service (tests/svc_standin.mjs). The same messages through both, what each was sent;
// then Resend's events, signed as Svix signs them, into the suppression list.
//
//   node tests/svc_mail.mjs <resend shop> <resend stand-in> <cloudflare shop> <cloudflare stand-in> <webhook secret>
import crypto from "node:crypto";

const [rShop, rIn, cShop, cIn, whsec] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (port, path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const get = async (port, path) => (await fetch(`http://localhost:${port}${path}`)).json();
const seen = {};
const lately = async (port) => {
  const all = await (await fetch(`http://localhost:${port}/_sent`)).json();
  const out = all.slice(seen[port] ?? 0);
  seen[port] = all.length;
  return out;
};
const show = (x) => (x.failed ? `failed: ${x.failed} (${x.kind})` : `sent ${x.provider}: id given ${x.id !== ""}, to ${x.to.join(",")}${x.suppressed.length ? `, left out ${x.suppressed.join(",")}` : ""}`);

const message = { to: ["Ada <ada@shop.test>"], cc: ["bo@shop.test"], subject: "Your order", html: "<p>Thanks</p>", text: "Thanks", from: "Shop <hello@shop.test>", tags: [{ name: "kind", value: "receipt" }], files: [{ name: "receipt.txt", text: "paid", type: "text/plain" }], key: "receipt-1" };

for (const [name, shop, standin] of [["Resend", rShop, rIn], ["Cloudflare", cShop, cIn]]) {
  say(`-- ${name}: one message, every part`);
  say(`  ${show(await post(shop, "/t/send", message))}`);
  const [r] = await lately(standin);
  const b = JSON.parse(r.body);
  say(`  ${r.method} ${r.path}; bearer ${/^Bearer \w+_standin_/.test(r.headers.authorization)}; idempotency-key ${r.headers["idempotency-key"]}; ${r.headers["content-type"]}`);
  say(`  body: ${Object.keys(b).sort().join(" ")}`);
  say(`  attachment: ${JSON.stringify(b.attachments[0])}`);
  say(`  the same key again: ${show(await post(shop, "/t/send", message))}; requests ${(await lately(standin)).length}`);
  say(`  refused: ${show(await post(shop, "/t/send", { ...message, from: "Shop <hello@elsewhere.test>", key: "" }))}`);
  say(`  not an address: ${show(await post(shop, "/t/send", { ...message, to: ["ada at shop"], key: "" }))}`);
  await lately(standin);
  say(`  from Markdown: ${show(await post(shop, "/t/markdown", { to: ["ada@shop.test"], subject: "Hi", markdown: "# Hello\n\nSee **[your order](https://shop.test/o/1)**." }))}`);
  const [md] = await lately(standin);
  const mb = JSON.parse(md.body);
  say(`  html: ${mb.html.slice(mb.html.indexOf("<div"), mb.html.indexOf("</div>") + 6)}`);
  say(`  text: ${JSON.stringify(mb.text)}`);
  say(`  a batch: ${(await post(shop, "/t/batch", { messages: [{ to: ["one@shop.test"], subject: "1", text: "a", from: "hello@shop.test" }, { to: ["two@shop.test"], subject: "2", text: "b", from: "hello@shop.test" }] })).map(show).join(" | ")}; requests ${(await lately(standin)).length}`);
}

say("-- Resend: later, and taken back");
const later = await post(rShop, "/t/send", { to: ["ada@shop.test"], subject: "Tomorrow", text: "x", from: "hello@shop.test", at: Date.parse("2030-01-02T03:04:05Z") });
const [lr] = await lately(rIn);
say(`  scheduled_at ${JSON.parse(lr.body).scheduled_at}; cancelled ${(await post(rShop, "/t/cancel", { id: later.id })).cancelled}`);
say(`  again, with the same key, is answered as the first: ${JSON.stringify((await post(rShop, "/t/cancel", { id: later.id })).cancelled)}`);
await lately(rIn);

say("-- Cloudflare: a permanent bounce at the send is suppressed from then on");
say(`  ${show(await post(cShop, "/t/send", { to: ["ada@shop.test", "gone@shop.test"], subject: "x", text: "y", from: "hello@shop.test" }))}`);
say(`  ${show(await post(cShop, "/t/send", { to: ["gone@shop.test"], subject: "x", text: "y", from: "hello@shop.test" }))}`);
say(`  requests: ${(await lately(cIn)).length}`);

// Resend's events, as Svix signs them.
const key = Buffer.from(whsec.slice(6), "base64");
let n = 0;
const deliver = async (type, data, how = {}) => {
  const body = JSON.stringify({ type, created_at: "2026-11-27T10:00:00.000Z", data: { created_at: "2026-11-27T10:00:00.000Z", from: "hello@shop.test", subject: "Your order", ...data } });
  const id = how.id ?? `msg_${++n}`;
  const stamp = String(Math.floor((how.at ?? Date.now()) / 1000));
  const sig = `v1,${crypto.createHmac("sha256", how.key ?? key).update(`${id}.${stamp}.${how.body ?? body}`).digest("base64")}`;
  const a = await fetch(`http://localhost:${rShop}/mail/resend/webhook`, { method: "POST", headers: { "content-type": "application/json", "svix-id": id, "svix-timestamp": stamp, "svix-signature": how.signature ?? `v1,b3RoZXI= ${sig}` }, body });
  return `${a.status} ${await a.text()}`;
};
say("-- Resend's events, signed as Svix signs them");
say(`  delivered: ${await deliver("email.delivered", { email_id: "m1", to: ["ada@shop.test"] })}`);
say(`  bounced for good: ${await deliver("email.bounced", { email_id: "m2", to: ["bo@shop.test"], bounce: { type: "Permanent", subType: "General", message: "550 5.1.1 no such user" } })}`);
say(`  bounced for now: ${await deliver("email.bounced", { email_id: "m3", to: ["cy@shop.test"], bounce: { type: "Transient", subType: "MailboxFull", message: "452 mailbox full" } })}`);
say(`  complained: ${await deliver("email.complained", { email_id: "m4", to: ["dee@shop.test"] }, { id: "msg_c" })}`);
say(`  the same again: ${await deliver("email.complained", { email_id: "m4", to: ["dee@shop.test"] }, { id: "msg_c" })}`);
say(`  another secret: ${await deliver("email.complained", { email_id: "m5", to: ["ed@shop.test"] }, { key: Buffer.from("not ours") })}`);
say(`  ten minutes old: ${await deliver("email.complained", { email_id: "m5", to: ["ed@shop.test"] }, { at: Date.now() - 600000 })}`);
say(`  no signature: ${await deliver("email.complained", { email_id: "m5", to: ["ed@shop.test"] }, { signature: "" })}`);
const s = await get(rShop, "/t/suppressed");
say(`  suppressed: ${s.suppressed.join(" | ")}`);
say(`  heard: ${s.heard.join(" | ")}`);
say(`  then to bo: ${show(await post(rShop, "/t/send", { to: ["bo@shop.test"], subject: "x", text: "y", from: "hello@shop.test" }))}`);
say(`  to bo and ada: ${show(await post(rShop, "/t/send", { to: ["bo@shop.test", "ada@shop.test"], subject: "x", text: "y", from: "hello@shop.test" }))}`);
