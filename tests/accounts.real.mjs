// Two apps that share their accounts (tests/accounts/desk.mote on 5730 and
// shop.mote on 5731: two builds, two processes, two data folders, one
// MOTE_ACCOUNTS folder), asked directly as any program could. A third back
// end (the shop again, on 5732) is given a cookie Domain. Run by Bun, whose
// WebSocket can be given a cookie.
//
//   bun accounts.real.mjs <the desk's data folder> <the shop's> <the accounts folder>
import { readFileSync, existsSync } from "node:fs";

const [deskData, shopData, accounts] = process.argv.slice(2);
const at = { desk: "http://localhost:5730", shop: "http://localhost:5731", wide: "http://localhost:5732" };
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
// A browser's cookies, one jar a browser: the apps are on one host, so a jar is sent to both.
const jars = {};
// Ids and tokens are made anew each run: what is printed names them.
const known = new Map();
const name = (text) => {
  let t = String(text);
  for (const [id, label] of known) t = t.split(id).join(`<${label}>`);
  return t.replace(/mote_sid=[0-9a-f]{64}/g, "mote_sid=<session>");
};
const raw = async (app, jar, fn, args = [], headers = {}) => {
  const r = await fetch(`${at[app]}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: { ...headers, ...(jars[jar] ? { cookie: jars[jar] } : {}) } });
  const set = r.headers.getSetCookie();
  for (const cookie of set) {
    const pair = cookie.split(";")[0];
    if (pair == "mote_sid=") delete jars[jar];
    else jars[jar] = pair;
  }
  return { status: r.status, answer: await r.json(), set };
};
const call = async (app, jar, fn, args, headers) => {
  const { status, answer } = await raw(app, jar, fn, args, headers);
  return status == 200 ? answer.v : `${status} ${answer.e}`;
};
const say = (what, got) => console.log(`${what}: ${name(typeof got == "string" ? got : JSON.stringify(got))}`);
const who = (app, jar) => call(app, jar, "who");

// Both are up (a page is served) before either has opened the accounts.
for (const app of ["desk", "shop", "wide"]) {
  for (let i = 0; i < 100; i++) {
    if (await fetch(at[app]).then((r) => r.ok, () => false)) break;
    await sleep(50);
  }
}

// ---- Both open the empty accounts folder at the same moment.
say("the accounts folder before anyone asks", existsSync(`${accounts}/mote_auth.sqlite`) ? "has a database" : "empty");
const [ada, bo] = await Promise.all([
  raw("desk", "ada", "auth.signUp", ["ada@example.com", "correct horse"]),
  raw("shop", "bo", "auth.signUp", ["bo@example.com", "battery staple"]),
]);
known.set(ada.answer.v.id, "ada");
known.set(bo.answer.v.id, "bo");
say("Ada signs up in the desk and Bo in the shop, each app's first call, at once", [ada.status, ada.answer.v, bo.status, bo.answer.v]);
say("the cookie the desk set (plain http, no Domain: as it always was)", ada.set);
say("where the accounts are", [["the accounts folder", accounts], ["the desk's data", deskData], ["the shop's data", shopData]].map(([what, folder]) => `${what}: ${existsSync(`${folder}/mote_auth.sqlite`) ? "mote_auth.sqlite" : "none"}`).join(", "));

// ---- One sign-in, both apps, one id.
say("the shop, sent the desk's cookie, knows Ada by the same id", await who("shop", "ada"));
say("and the desk knows Bo, who signed up in the shop", await call("desk", "bo", "auth.me"));
say("a second account for Ada's address, tried in the shop", await call("shop", "nobody", "auth.signUp", ["ada@example.com", "another one"]));
say("each app keeps its own row about her, under that id: the desk's Member", await call("desk", "ada", "Member.add", [{ name: "Ada" }]));
say("the shop's Buyer", await call("shop", "ada", "Buyer.add", [{ basket: ["door"] }]));
say("the shop has no Member, nor the desk a Buyer", [await call("shop", "ada", "Member.get", [ada.answer.v.id]), await call("desk", "ada", "Buyer.get", [ada.answer.v.id])]);

// ---- Signing out in one is signing out in all; an open line finds out at its next run.
const heard = [];
const line = new WebSocket("ws://localhost:5730/live", { headers: { cookie: jars.ada } });
await new Promise((ok) => (line.onopen = ok));
line.onmessage = (m) => heard.push(m.data);
line.send(JSON.stringify({ t: "sub", id: 1, n: "mine", a: [] }));
for (let i = 0; i < 40 && heard.length < 1; i++) await sleep(25);
say("Ada's page in the desk keeps a live value, for the signed in only", heard[0]);
say("she signs out in the shop", await call("shop", "ada", "auth.signOut"));
say("the desk, sent the cookie she had", await call("desk", "nobody", "who", [], { cookie: ada.set[0].split(";")[0] }));
await call("desk", "nobody", "poke");
for (let i = 0; i < 40 && heard.length < 2; i++) await sleep(25);
say("her open line in the desk, the next time its value is worked out", heard[1]);
line.close();

// ---- A forgotten password, start to end. Ada is signed in twice: one browser at the desk, another at the shop.
await call("desk", "ada", "auth.signIn", ["ada@example.com", "correct horse"]);
await call("shop", "ada2", "auth.signIn", ["ada@example.com", "correct horse"]);
say("signed in again, in two browsers", [await who("desk", "ada"), await who("shop", "ada2")]);
const asked = await raw("desk", "stranger", "forgot", ["ada@example.com"]);
const unknown = await raw("desk", "stranger", "forgot", ["nobody@example.com"]);
say("asked to reset, for her address", [asked.status, asked.answer]);
say("for an address with no account, the answer is the same", JSON.stringify([asked.status, asked.answer]) == JSON.stringify([unknown.status, unknown.answer]));
const mail = readFileSync(`${deskData}/outbox.txt`, "utf8").trim().split("\n");
const token = mail[0].split(" ")[1];
known.set(token, "token");
say("what was sent", mail);
say("the link, with a password too short (the link is not spent)", await call("desk", "phone", "reset", [token, "short"]));
const done = await raw("desk", "phone", "reset", [token, "a new password"]);
say("the link, with a new password: signed in on that call", [done.status, done.answer, done.set]);
say("who the phone is now, in the desk and in the shop", [await who("desk", "phone"), await who("shop", "phone")]);
say("the sessions she had before", [await who("desk", "ada"), await who("shop", "ada2")]);
say("the old password", await call("shop", "x", "auth.signIn", ["ada@example.com", "correct horse"]));
say("the new one, in the shop", await call("shop", "ada2", "auth.signIn", ["ada@example.com", "a new password"]));
say("the link a second time", await call("desk", "thief", "reset", [token, "the thief's own"]));
say("a link nobody was sent", await call("desk", "thief", "reset", ["0".repeat(64), "the thief's own"]));
say("and her password is still the new one", (await call("desk", "y", "auth.signIn", ["ada@example.com", "a new password"])).email);

// ---- Setting a password from an admin's fn.
say("for an id nobody has", await call("desk", "admin", "setTemporary", ["let-me-in", "no-such-id", "temporary 1", false]));
say("without the fn's own check passing", await call("desk", "admin", "setTemporary", ["guess", ada.answer.v.id, "temporary 1", false]));
say("a password too short", await call("desk", "admin", "setTemporary", ["let-me-in", ada.answer.v.id, "short", false]));
say("keeping her sessions", [await call("desk", "admin", "setTemporary", ["let-me-in", ada.answer.v.id, "temporary 1", true]), await who("desk", "phone"), await who("shop", "ada2")]);
say("ending them (the default)", [await call("desk", "admin", "setTemporary", ["let-me-in", ada.answer.v.id, "temporary 2", false]), await who("desk", "phone"), await who("shop", "ada2")]);
say("the calls themselves are not ones a page can make", [await call("desk", "thief", "auth.setPassword", [ada.answer.v.id, "the thief's own"]), await call("desk", "thief", "auth.signInAs", [ada.answer.v.id]), await call("desk", "thief", "auth.find", ["ada@example.com"]), await call("desk", "thief", "auth.signOutAll", [ada.answer.v.id])]);

// ---- Her own password, changed by her.
await call("desk", "ada", "auth.signIn", ["ada@example.com", "temporary 2"]);
await call("shop", "ada2", "auth.signIn", ["ada@example.com", "temporary 2"]);
say("changing it with nobody signed in", await call("shop", "nobody", "auth.changePassword", ["temporary 2", "mine again 1"]));
say("with the old one wrong", await call("shop", "ada2", "auth.changePassword", ["temporary 9", "mine again 1"]));
say("with it right, from the shop", await call("shop", "ada2", "auth.changePassword", ["temporary 2", "mine again 1"]));
say("the browser that changed it is signed in still; the other is not", [await who("shop", "ada2"), await who("desk", "ada")]);

// ---- Every session at once, from the other app.
await call("desk", "ada", "auth.signIn", ["ada@example.com", "mine again 1"]);
const left = await raw("shop", "ada2", "leaveEverywhere");
say("the shop signs her out everywhere", [left.answer, left.set]);
say("and she is, in both", [await who("shop", "ada2"), await who("desk", "ada")]);
say("Bo was signed in all along", await who("desk", "bo"));

// ---- Behind https, and with a Domain for apps on sibling subdomains.
const https = { "x-forwarded-proto": "https" };
say("signing in to the desk through a proxy that took https", (await raw("desk", "tls", "auth.signIn", ["bo@example.com", "battery staple"], https)).set);
const wide = await raw("wide", "wide", "auth.signIn", ["bo@example.com", "battery staple"], https);
say("the same from a back end given MOTE_COOKIE_DOMAIN=.example.test", wide.set);
say("which knows the same Bo", await who("wide", "wide"));
say("signing out there takes the cookie back with the same Domain (and the host's own, if it had one)", (await raw("wide", "wide", "auth.signOut", [], https)).set);
