// webhook.check and webhook.once over HTTP (tests/all.sh real_webhook): the routes of
// tests/webhook/app.mote, posted to as each service would post, with bodies as bytes.
//
//   node tests/webhook.mjs <port> <stripe secret> <twilio token>
import crypto from "node:crypto";

const [port, whsec, token] = process.argv.slice(2);
const base = `http://localhost:${port}`;
const say = (...xs) => console.log(...xs);
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const post = async (path, body, headers) => {
  const r = await fetch(base + path, { method: "POST", headers, body });
  return `${r.status} ${await r.text()}`;
};
const stripeSign = (body, t) => `t=${t},v1=${crypto.createHmac("sha256", whsec).update(`${t}.${body}`).digest("hex")}`;
const now = () => Math.floor(Date.now() / 1000);

say("-- stripe: an event, signed, applied once by a job, whatever is sent again");
const event = JSON.stringify({ id: "evt_1", type: "payment_intent.succeeded", data: { object: { amount: 1200 } } });
say(`  ${await post("/hooks/stripe", event, { "stripe-signature": stripeSign(event, now()), "content-type": "application/json" })}`);
say(`  again: ${await post("/hooks/stripe", event, { "stripe-signature": stripeSign(event, now()) })}`);
const twice = await Promise.all([1, 2].map(() => post("/hooks/stripe", event, { "stripe-signature": stripeSign(event, now()) })));
say(`  twice at once: ${twice.join(" | ")}`);
await wait(600);
say(`  applied: ${JSON.stringify(await (await fetch(base + "/t/paid")).json())}`);

say("-- stripe: what is refused");
say(`  no header: ${await post("/hooks/stripe", event, {})}`);
say(`  another secret: ${await post("/hooks/stripe", event, { "stripe-signature": `t=${now()},v1=${crypto.createHmac("sha256", "whsec_other").update(`${now()}.${event}`).digest("hex")}` })}`);
say(`  ten minutes old: ${await post("/hooks/stripe", event, { "stripe-signature": stripeSign(event, now() - 600) })}`);
say(`  the body changed: ${await post("/hooks/stripe", event + " ", { "stripe-signature": stripeSign(event, now()) })}`);

say("-- twilio: the address it posted to, as the proxy in front says it");
const fields = { MessageSid: "SM1", MessageStatus: "delivered", From: "+15551234567", To: "+15557654321" };
const address = "https://shop.test/hooks/twilio?x=1";
const signed = address + Object.keys(fields).sort().map((k) => k + fields[k]).join("");
const sig = crypto.createHmac("sha1", token).update(signed).digest("base64");
const formBody = new URLSearchParams(fields).toString();
const proxied = { "content-type": "application/x-www-form-urlencoded", "x-twilio-signature": sig, "x-forwarded-proto": "https", "x-forwarded-host": "shop.test" };
say(`  ${await post("/hooks/twilio?x=1", formBody, proxied)}`);
say(`  without the proxy's word: ${await post("/hooks/twilio?x=1", formBody, { "content-type": "application/x-www-form-urlencoded", "x-twilio-signature": sig })}`);

say("-- bytes that are not UTF-8: signed as sent");
const bytes = new Uint8Array([0xff, 0xfe, 0x00, 0x80, 0x41]);
const mac = crypto.createHmac("sha256", whsec).update(bytes).digest("hex");
say(`  ${await post("/hooks/bytes", bytes, { "x-signature": mac })}`);
const lossy = crypto.createHmac("sha256", whsec).update(Buffer.from(new TextDecoder().decode(bytes))).digest("hex");
say(`  the signature of the bytes read as text and written again: ${await post("/hooks/bytes", bytes, { "x-signature": lossy })}`);
