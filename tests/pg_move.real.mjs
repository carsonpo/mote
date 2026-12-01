// The back end of tests/pg_move/app.mote, asked as any program could: `seed` gives it data on
// SQLite and writes down what it answers; `check`, against the same build started on Postgres
// after `mote migrate --to postgres`, asks the same and says what is the same; `ran` waits for
// a job queued on SQLite to be run on Postgres. (tests/all.sh real_pg_move.)
//
//   node pg_move.real.mjs seed|check|ran <port> <the file what was answered is kept in>
import fs from "node:fs";
import crypto from "node:crypto";

const [step, port, kept] = process.argv.slice(2);
const base = `http://localhost:${port}`;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);

const person = (cookie = "") => {
  const p = {
    cookie,
    async ask(path, options = {}) {
      const headers = { ...(options.headers ?? {}), ...(p.cookie ? { cookie: p.cookie } : {}) };
      const r = await fetch(base + path, { redirect: "manual", ...options, headers });
      const set = r.headers.get("set-cookie");
      if (set) p.cookie = set.split(";")[0];
      return r;
    },
    async call(fn, args = []) {
      const r = await p.ask(`/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
      const answer = await r.json();
      return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
    },
  };
  return p;
};

// A device as a browser subscribes one: its own key and secret, an address at a push service.
const device = (name) => ({
  endpoint: `http://[::1]:8489/push/${name}`,
  keys: {
    p256dh: crypto.createECDH("prime256v1").generateKeys().toString("base64url"),
    auth: crypto.randomBytes(16).toString("base64url"),
  },
});

// What the back end answers that a move must keep: asked the same way before and after.
const answers = async (ada, bob, key, token) => ({
  items: await ada.call("items"),
  jobs: await ada.call("jobsNow"),
  adaDevices: await ada.call("devicesNow"),
  bobDevices: await bob.call("devicesNow"),
  adaInbox: await ada.call("inboxNow"),
  adaSession: await ada.call("whoAmI"),
  bobSession: await bob.call("whoAmI"),
  byKey: await (await fetch(`${base}/api/me`, { headers: { authorization: `Bearer ${key}` } })).text(),
  byToken: await (await fetch(`${base}/api/me`, { headers: { authorization: `Bearer ${token}` } })).text(),
  pushKey: await ada.call("notify.key"),
  letter: await ada.call("readBack", ["letter"]),
  bigFile: await ada.call("readBack", ["big"]),
  thumb: await thumbOf(ada),
});
// The picture kept beside the letter, as a page is sent it.
const thumbOf = async (who) => {
  const url = JSON.parse(await who.call("Doc.find", [{ label: "letter" }]).then((rows) => JSON.stringify(rows[0]?.file?.url ?? "")));
  const r = await who.ask(`${url}/thumb`);
  return `${r.status} ${r.headers.get("content-type")} ${Buffer.from(await r.arrayBuffer()).toString("hex")}`;
};

if (step == "seed") {
  const ada = person(), bob = person();
  say("ada signs up", (await ada.call("auth.signUp", ["ada@example.test", "ada's long password"])).email);
  say("bob signs up", (await bob.call("auth.signUp", ["bob@example.test", "bob's long password"])).email);
  say("rows of every kind", await ada.call("odd"));
  for (const label of ["a", "b", "c"]) await ada.call("Item.add", [{ label, n: label.charCodeAt(0) / 4, tags: [label] }]);
  say("a text with U+0000 in it", (await ada.call("Item.add", [{ label: "nul", note: "a\u0000b" }])).note == "a\u0000b");
  say("the key a page signs its device up with (vapid.json is made)", (await ada.call("notify.key")).length);
  say("ada's diary", (await ada.call("Diary.add", [{ text: "dear diary" }])).text);
  say("a note to herself, kept in her inbox", await ada.call("note", ["hello"]));
  say("ada's devices", [await ada.call("notify.register", [device("ada-desk"), "desk"]), await ada.call("notify.register", [device("ada-phone"), "phone"])].map((id) => /^[0-9a-f]{16}$/.test(id)));
  say("bob's device", /^[0-9a-f]{16}$/.test(await bob.call("notify.register", [device("bob-phone"), "phone"])));
  say("a webhook's event, first", await (await fetch(`${base}/hook/evt1`, { method: "POST" })).text());
  const key = await ada.call("keyFor");
  const token = await ada.call("tokenFor");
  say("an API key and a token", [key.startsWith("mk_"), token.split(".").length]);
  say("a stored file, with a picture beside it", (await ada.call("keepText", ["letter", "dear ada, é"])).startsWith("/file/"));
  say("a stored file of 9 MB", (await ada.call("keepBig", ["big", 9000000])).startsWith("/file/"));
  say("ada turns on a second factor", await ada.call("factorOn"));
  await ada.call("Item.add", [{ label: "fail" }]);
  fs.writeFileSync(kept, JSON.stringify({ ada: ada.cookie, bob: bob.cookie, key, token }));
} else if (step == "jobs") {
  // (The last thing asked before the back end is stopped.) A job that fails while an Item "fail"
  // is there: tried twice, then it waits (4 s) for its third; one for tomorrow; one 3 s on.
  const was = JSON.parse(fs.readFileSync(kept, "utf8"));
  const ada = person(was.ada), bob = person(was.bob);
  await ada.call("queueFlaky", ["twice"]);
  let jobs = "";
  for (let i = 0; i < 100 && !/tries 2/.test(jobs); i++) {
    await sleep(100);
    jobs = await ada.call("jobsNow");
  }
  say("a job tried twice, waiting", /flaky\(twice\) due \d+ tries 2/.test(jobs));
  await ada.call("queue", ["tomorrow", 86400000]);
  await ada.call("queue", ["soon", 3000]);
  const before = await answers(ada, bob, was.key, was.token);
  say("jobs waiting", before.jobs.replace(/due \d+/g, "due …"));
  fs.writeFileSync(kept, JSON.stringify({ ...was, before }));
} else if (step == "check") {
  const was = JSON.parse(fs.readFileSync(kept, "utf8"));
  const ada = person(was.ada), bob = person(was.bob);
  const now = await answers(ada, bob, was.key, was.token);
  for (const name of Object.keys(was.before)) {
    if (name == "items") continue;
    say(`${name}, as on SQLite`, now[name] == was.before[name] ? "same" : `NOT: ${now[name]} (was ${was.before[name]})`);
  }
  // Each value of a row, as the back end gives it on SQLite and on Postgres.
  console.log("-- the rows, as the back end reads them back");
  const fields = ["label", "n", "whole", "yes", "tags", "place", "when", "note"];
  const before = JSON.parse(was.before.items), after = JSON.parse(now.items);
  say("rows", `${before.length} on SQLite, ${after.length} on Postgres`);
  for (let r = 0; r < before.length; r++) {
    for (let f = 1; f < before[r].length; f++) {
      const a = JSON.stringify(before[r][f]), b = JSON.stringify(after[r]?.[f]);
      if (/^(big|empty|seeded|nul|blob )/.test(before[r][0]) || a != b) {
        console.log(`  ${before[r][0]}.${before[r][0].startsWith("blob ") ? "raw" : fields[f]}: ${a == b ? `same, ${a}` : `${a} on SQLite, ${b} on Postgres`}`);
      }
    }
  }
  console.log("-- signing in again, with the passwords given on SQLite");
  const ada2 = person(), bob2 = person();
  say("bob, his password", (await bob2.call("auth.signIn", ["bob@example.test", "bob's long password"]))?.email ?? "no");
  say("bob, a wrong one", await bob2.call("auth.signIn", ["bob@example.test", "not his password"]));
  say("ada, her password (she has a second factor)", await ada2.call("auth.signIn", ["ada@example.test", "ada's long password"]));
  say("ada owes her second factor", await ada2.call("owed"));
  say("who she is until she shows it", await ada2.call("whoAmI"));
  await ada2.call("passed");
  say("once shown", await ada2.call("whoAmI"));
  say("the webhook's event, sent again", await (await fetch(`${base}/hook/evt1`, { method: "POST" })).text());
  say("a new row", (await ada2.call("Item.add", [{ label: "after the move" }])).label);
} else if (step == "ran") {
  const ada = person();
  let items = "";
  for (let i = 0; i < 100 && !items.includes('"soon"'); i++) {
    await sleep(100);
    items = await ada.call("items");
  }
  say("the job queued on SQLite for 3 s on, run on Postgres", items.includes('"soon"') ? "yes" : "NO");
}
