// Drives tests/mail_deliver/app.mote: messages delivered by the mail extension to its own
// servers on loopback, with DNS from a stand-in (tests/mail_deliver/dns.json): MX in order and
// the next one when the first turns it away, a domain with no MX, a null MX, MTA-STS enforced
// and in testing, opportunistic STARTTLS; then the queue, tried again on its schedule, and the
// bounces it makes, read back.
//
//   node tests/mail_deliver.drive.mjs <http address>
const http = process.argv[2];
const post = async (path, body) => (await fetch(http + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const state = async () => (await fetch(http + "/t/state")).json();
const out = [];
const say = (r) => `${r.to} ${r.status} ${r.code}${r.host ? ` via ${r.host}` : ""}${r.tls ? " (TLS)" : ""}${r.sts ? ` [${r.sts}]` : ""}${r.status === "delivered" ? "" : `: ${r.text.replace(/\s+/g, " ").slice(0, 120)}`}`;

for (const [what, to] of [
  ["MX in order, the first turning it away", ["ada@dest.test", "gone@dest.test"]],
  ["no MX: the domain itself", ["ada@plain.test"]],
  ["a null MX", ["ada@nullmx.test"]],
  ["MTA-STS enforced, no MX it names", ["ada@sts.test"]],
  ["MTA-STS enforced, an MX it names, its certificate checked", ["ada@sts-ok.test"]],
  ["MTA-STS enforced, an MX it names, again (the policy kept)", ["bo@sts-ok.test"]],
  ["MTA-STS enforced, an MX with no STARTTLS", ["ada@sts-plain.test"]],
  ["MTA-STS in testing", ["ada@testing.test"]],
  ["a domain with no address at all", ["ada@nowhere.test"]],
]) {
  const got = await post("/t/deliver", { to, subject: what });
  out.push(`${what}: ${got.map(say).join(" | ")}`);
}

// The queue: tried at once (one taken, one refused, one deferred), then again once the deferred
// one's mailbox is open; another tried until the schedule is over, and bounced.
await post("/t/queue", { to: ["ada@dest.test", "gone@dest.test", "later@dest.test"], subject: "queued" });
await post("/t/queue", { to: ["ada@sts.test"], subject: "never" });
const until = async (test, ms = 30000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const s = await state();
    if (test(s)) return s;
    await new Promise((r) => setTimeout(r, 200));
  }
  return state();
};
const first = await until((s) => s.queued.some((q) => q.tries === 1 && q.waiting === "later@dest.test"));
const waiting = first.queued.find((q) => q.waiting === "later@dest.test");
out.push(`queued, after the first try: waiting for ${waiting?.waiting}; settled: ${JSON.parse(waiting?.settled || "[]").map((r) => `${r.to} ${r.status}`).join(", ")}`);
await post("/t/open", {});
const last = await until((s) => s.done.length >= 2);
for (const d of last.done.sort((a, b) => a.results.localeCompare(b.results))) out.push(`settled: ${d.results}${d.bounce ? ` | the bounce, read back: ${d.bounce}` : ""}`);
out.push(`MTA-STS policies fetched: ${last.fetched.join(", ")}`);
out.push(`still queued: ${last.queued.length}; files left in the outbox: ${last.outbox}`);
out.push("taken by the servers:");
for (const t of last.taken) out.push("  " + t);
console.log(out.join("\n"));
