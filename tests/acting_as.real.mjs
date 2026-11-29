// tests/acting_as/app.mote, asked by support, by the person acted as, and by someone hostile.
// (bun tests/acting_as.real.mjs <port> <port of another app at the same accounts> <accounts folder> <log>)
import { readFileSync } from "node:fs";
import { Database } from "bun:sqlite";
const [port, other, accounts, log] = process.argv.slice(2);
const out = [];
const say = (what, got) => out.push(`${what}: ${got}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function person() {
  const jar = new Map();
  const cookie = () => [...jar].map(([k, v]) => `${k}=${v}`).join("; ");
  const call = async (name, args = [], at = port) => {
    const r = await fetch(`http://localhost:${at}/rpc/${name}`, { method: "POST", headers: { "content-type": "application/json", cookie: cookie() }, body: JSON.stringify(args) });
    call.set = r.headers.getSetCookie();
    for (const c of call.set) {
      const [k, v] = c.split(";")[0].split("=");
      if (v && !/Max-Age=0/.test(c)) jar.set(k, v);
      else jar.delete(k);
    }
    const j = await r.json().catch(() => null);
    call.last = j;
    return `${r.status} ${j?.e ?? JSON.stringify(j?.v)}`.replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "<id>").replace(/"until":\d+/, '"until":<when>');
  };
  call.jar = jar;
  call.cookie = cookie;
  return call;
}
const support = person(), ada = person(), eve = person();
await support("auth.signUp", ["support@desk.test", "password1"]);
await ada("auth.signUp", ["ada@desk.test", "password1"]);
await eve("auth.signUp", ["eve@desk.test", "password1"]);
say("support is made support", await support("seed", ["support@desk.test", "seed-key-of-the-test"]));
await support("idOf", ["ada@desk.test"]);
const adaId = support.last.v;
await support("idOf", ["eve@desk.test"]);
const eveId = support.last.v;
await ada("Note.add", [{ text: "ada's own" }]);
const adaNote = ada.last.v.id;
// (A job support queued as themselves, due in an hour: there to be cancelled or tried again.)
await support("queue", ["for later"]);
const jobId = support.last.v;

out.push("-- who may begin");
say("eve calls the fn (requires support)", await eve("actAs", [adaId, true, 5]));
say("nobody calls it", await person()("actAs", [adaId, true, 5]));
say("the runtime answers no `auth.as`", await eve("auth.as", [adaId]));
say("nor `auth.actor`", await eve("auth.actor"));
say("`auth.acting`, for someone who is not", await support("auth.acting"));

out.push("-- looking only (what `auth.as(id)` is unless it says otherwise)");
say("support acts as ada", await support("actAs", [adaId, true, 5]));
say("the answer says the page is someone else now, and sets two cookies more", `w=${support.last.w} ${support.set.map((c) => c.split("=")[0] + (/HttpOnly/.test(c) ? " (HttpOnly)" : "") + " Max-Age=" + /Max-Age=(\d+)/.exec(c)[1]).join(", ")}`);
say("me, and who is really there", await support("whoAmI"));
say("auth.acting", await support("auth.acting"));
say("ada's rows are read as she reads them", await support("Note.find", [{}]));
say("a write from the page", await support("Note.add", [{ text: "forged" }]));
say("a change", await support("Note.set", [adaNote, { text: "changed" }]));
say("a removal", await support("Note.del", [adaNote]));
say("a `server fn` that writes", await support("scribble", ["forged"]));
say("notify.send in a `server fn`", await support("ping", [adaId]));
say("the page's own notify.read", await support("notify.read", [1]));
say("a job queued in a `server fn`", await support("queue", ["forged"]));
say("jobs.list (reading is not changing)", await support("jobsSeen"));
say("jobs.cancel", await support("jobCancel", [jobId]));
say("jobs.retry", await support("jobRetry", [jobId]));
say("the job is as it was", await support("jobsSeen"));
say("files.keep in a `server fn`", await support("keep", ["forged"]));
const send = async (who) => {
  const r = await fetch(`http://localhost:${port}/file?name=a.txt`, { method: "POST", headers: { cookie: who.cookie() }, body: "hello" });
  return `${r.status} ${(await r.json()).e ?? "kept"}`;
};
say("a file sent", await send(support));
say("auth.changePassword", await support("auth.changePassword", ["password1", "password2"]));
say("auth.setPassword on ada", await support("reset", [adaId]));
say("auth.setPassword on someone else", await support("reset", [eveId]));
say("auth.signOutAll", await support("outAll", [adaId]));
say("auth.signInAs", await support("become", [eveId]));
say("auth.signIn", await support("auth.signIn", ["support@desk.test", "password1"]));
say("acting again, to write this time (the rule is asked of ada, who is not support)", await support("actAs", [adaId, false, 500]));
say("ada's note is as it was", await ada("Note.find", [{}]));

out.push("-- someone hostile");
eve.jar.set("mote_as", support.jar.get("mote_as"));
eve.jar.set("mote_acting", "1");
say("eve, with support's acting cookie beside her own session", await eve("whoAmI"));
const forged = person();
forged.jar.set("mote_as", support.jar.get("mote_as"));
say("the acting cookie alone", await forged("whoAmI"));
forged.jar.set("mote_sid", "0".repeat(64));
say("with a session that is nobody's", await forged("whoAmI"));
eve.jar.set("mote_as", "f".repeat(64));
say("eve, with an acting id of her own making", await eve("whoAmI"));
eve.jar.delete("mote_as");
const headed = await fetch(`http://localhost:${port}/rpc/whoAmI`, { method: "POST", headers: { "content-type": "application/json", cookie: eve.cookie(), "x-mote-as": adaId, "x-mote-actor": adaId, authorization: `Bearer ${adaId}` }, body: "[]" });
say("eve, with headers that name ada", (await headed.json()).v);
say("in another app at the same accounts, support is support", await support("whoAmI", [], other));
const lineAs = async (who) => {
  const ws = new WebSocket(`ws://localhost:${port}/live`, { headers: { cookie: who.cookie() } });
  const got = await new Promise((ok) => {
    ws.onopen = () => ws.send(JSON.stringify({ t: "sub", id: 1, n: "Note.find", a: [{}, {}] }));
    ws.onmessage = (m) => ok(JSON.parse(m.data));
    setTimeout(() => ok({ t: "nothing" }), 2000);
  });
  return { ws, said: got.t == "val" ? got.v.map((n) => n.text).join(", ") : `${got.t} ${got.e ?? ""}` };
};
const kept = await lineAs(support);
say("the open line, while acting, keeps ada's notes", kept.said);

out.push("-- ending");
say("auth.asEnd", await support("auth.asEnd"));
say("the cookies taken back", support.set.map((c) => c.split(";")[0] + " " + /Max-Age=\d+/.exec(c)[0]).join(", "));
say("support is support again, on the same session", await support("whoAmI"));
say("and writes as themselves", await support("scribble", ["support's own"]));
say("auth.acting", await support("auth.acting"));
say("and cancels the job, tries it again, keeps a file", [await support("jobCancel", [jobId]), await support("jobsSeen"), await support("jobRetry", [jobId]), await support("jobsSeen"), await support("keep", ["support's own"])].join(" · "));
say("a second auth.asEnd changes nothing", await support("auth.asEnd"));
await support("Note.add", [{ text: "another of support's" }]);
await sleep(150);
kept.ws.close();

out.push("-- acting to write: {look: false}");
say("support acts as ada, to write, for 500 minutes (the most is 240)", await support("actAs", [adaId, false, 500]));
await support("auth.acting");
const mins = Math.round((support.last.v.until - Date.now()) / 60000);
say("it ends in 240 minutes", mins >= 239 && mins <= 240);
say("a `server fn` writes as ada", await support("scribble", ["by support, as ada"]));
say("ada has it", (await ada("Note.find", [{}, { order: "text" }])).replace(/\{"id":"<id>","by":"<id>","text":("[^"]*"),"photo":null\}/g, "$1"));
say("still never: auth.changePassword", await support("auth.changePassword", ["password1", "password2"]));
say("auth.setPassword on ada", await support("reset", [adaId]));
say("auth.signOutAll", await support("outAll", [eveId]));
say("beginning another", await support("actAs", [eveId, true, 5]));

out.push("-- what ends it without being asked");
say("ada signs out everywhere", await ada("outAll", [adaId]));
say("support, at the next call", await support("whoAmI"));
await ada("auth.signIn", ["ada@desk.test", "password1"]);
await support("actAs", [adaId, true, 5]);
say("acting once more", await support("whoAmI"));
const db = new Database(`${accounts}/mote_auth.sqlite`);
db.run("update acting set until = ?", [Date.now() - 1000]);
db.close();
say("its time has run out", await support("whoAmI"));
say("auth.acting", await support("auth.acting"));
await support("actAs", [adaId, true, 5]);
say("acting once more", await support("whoAmI"));
say("support signs out", await support("auth.signOut"));
say("the cookies left", [...support.jar.keys()].join(",") || "none");
const db2 = new Database(`${accounts}/mote_auth.sqlite`);
say("rows left in `acting`", db2.query("select count(*) n from acting").get().n);
db2.close();
await support("auth.signIn", ["support@desk.test", "password1"]);
say("what the program kept of it (its own model, written before each `auth.as`)", await support("acted"));

await sleep(50);
out.push("-- the log");
const lines = readFileSync(log, "utf8").split("\n").filter((l) => l).map((l) => JSON.parse(l));
const users = new Map([[adaId, "ada"], [eveId, "eve"]]);
const name = (id) => users.get(id) ?? (id ? "support" : "nobody");
for (const l of lines.filter((l) => l.msg.startsWith("acting") && l.msg != "acting: refused"))
  out.push(`${l.level} ${JSON.stringify(l.msg)} call=${l.call ?? "(none: found as the call arrived)"} ` + ["as", "by", "of"].filter((k) => l[k]).map((k) => `${k}=${name(l[k])}`).join(" ") + (l.look != undefined ? ` look=${l.look} minutes=${l.minutes}` : "") + (l.how ? ` how=${JSON.stringify(l.how)}` : ""));
const refused = lines.filter((l) => l.msg == "acting: refused");
say("refused, each a line at info with both people", `${refused.length} lines; ${[...new Set(refused.map((l) => l.what))].join(" · ")}`);
say("every one names who was acted as and who did", refused.every((l) => l.level == "info" && l.as == adaId && name(l.by) == "support"));
const during = lines.filter((l) => l.msg == "call" && l.actor);
say("each call's own line, while acting, carries the actor", `${during.length} lines, user=${name(during[0].user)} actor=${name(during[0].actor)}`);
say("and none outside", lines.filter((l) => l.msg == "call" && !l.actor && l.call == "scribble").length);
console.log(out.join("\n"));
process.exit(0);
