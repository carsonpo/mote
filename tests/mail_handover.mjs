// The mail queue's message as a stored file (extensions/mail/deliver.mote, tests/all.sh
// real_mail_handover), against tests/mail_deliver/app.mote:
//   old <data folder>        a row queued as a build before stored files queued it (its message only
//                            a file of the data folder, a job waiting for it), written into app.sqlite
//   upgraded <http address>  that build's back end, started again, has delivered it
//   queue <http address>     a message queued, its first try deferred
//   taken <http address>     another back end, with an empty data folder, has delivered it
import { Database } from "bun:sqlite";
import fs from "node:fs";

const [step, where] = process.argv.slice(2);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const state = async () => (await fetch(where + "/t/state")).json();
const until = async (test) => {
  let s = {};
  for (let i = 0; i < 300; i++) {
    s = await state().catch(() => ({}));
    if (s.queued && test(s)) return s;
    await sleep(100);
  }
  return s;
};

if (step === "old") {
  fs.mkdirSync(`${where}/out`, { recursive: true });
  fs.writeFileSync(`${where}/out/old.eml`, "From: shop@sender.test\r\nTo: ada\r\nSubject: queued before\r\nMessage-ID: <old@sender.test>\r\n\r\nHello from before.\r\n");
  const db = new Database(`${where}/app.sqlite`);
  const now = Date.now();
  db.run(`INSERT INTO "MailQueued" ("id", "from", "path", "waiting", "settled", "tries", "made", "next") VALUES ('old-1', 'shop@sender.test', 'out/old.eml', 'ada@dest.test', '', 0, ?, ?)`, [now, now]);
  db.run(`INSERT INTO mote_jobs (id, app, name, args, state, due, tries, retries, ms, at) VALUES ('old-job', 'Deliver', 'mailDeliverLater', '["old-1"]', 'waiting', ?, 0, 3, 300000, ?)`, [now + 1500, now]);
  // (As a build before the block: it has not run here.)
  db.run(`DELETE FROM mote_migrated WHERE name = 'mail: queued messages kept as stored files'`);
  db.close();
  console.log("a row queued as before, its message a file of the data folder: written");
} else if (step === "upgraded") {
  const s = await until((s) => s.taken.some((t) => t.includes("queued before")));
  console.log(`delivered after the upgrade: ${s.taken.filter((t) => t.includes("queued before")).join(", ") || "NO"}; still queued: ${s.queued.length}; the old file: ${fs.existsSync(`${process.argv[4]}/out/old.eml`) ? "still there" : "gone"}`);
} else if (step === "queue") {
  const post = await (await fetch(where + "/t/queue", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ to: ["later@dest.test"], subject: "handed over" }) })).json();
  console.log(`queued: ${typeof post.id === "string"}`);
  const s = await until((s) => s.queued.some((q) => q.tries === 1));
  console.log(`after the first try: ${s.queued.map((q) => `waiting for ${q.waiting}, tries ${q.tries}`).join("; ")}; the outbox file taken away: ${s.outbox === 0}`);
} else if (step === "taken") {
  await fetch(where + "/t/open", { method: "POST", body: "{}" });
  const s = await until((s) => s.taken.some((t) => t.includes("handed over")));
  console.log(`delivered by the other back end: ${s.taken.filter((t) => t.includes("handed over")).join(", ") || "NO"}; still queued: ${s.queued.length}`);
}
