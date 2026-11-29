// What Continue with Google (extensions/google) refuses: every wrong token, every wrong
// state, a callback in the wrong browser, a code used twice or brought to another
// sign-in, one Google person for two accounts, and what its log never holds. Against a
// pretend Google (tests/google_fakeidp.mjs on 6155); the shop of tests/google_signin on 6156, and
// once more on 6157 with a client secret that is not the client's. Run by Node.
import { readFileSync } from "node:fs";
import { browser, provider, up } from "./google_client.mjs";

const H = "http://localhost:6156";
const W = "http://localhost:6157";
const idp = provider("http://localhost:6155");
const out = process.env.RUN_OUT;
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const logOf = (file) => readFileSync(`${out}/${file}`, "utf8").split("\n").filter((l) => l).map((l) => JSON.parse(l));
// The last line the log has of a sign-in refused: why, and what else it says.
const lastWarn = () => {
  const l = logOf("google_hostile-h.log").filter((l) => l.level == "warn" && /^google sign-in (refused|failed)/.test(l.msg)).pop();
  return l ? `${l.fields.why}${l.fields.words ? ` (${l.fields.words})` : ""}${l.fields.error ? ` (${l.fields.error})` : ""}` : "(nothing)";
};
// Everything that passed through a browser's hands in this run and must not be in a log.
const held = new Set();
const note = (hops) => {
  for (const hop of hops) {
    for (const where of [hop.url, hop.location ?? ""]) {
      const q = where.includes("?") ? new URL(where, H).searchParams : new URLSearchParams();
      for (const name of ["code", "state", "nonce", "code_challenge", "connect"]) if (q.get(name)) held.add(q.get(name));
    }
    for (const line of hop.set) if (/^mote_(oidc_google|sid)=[0-9a-f]{64}/.test(line)) held.add(line.split(";")[0].split("=")[1]);
  }
};
let n = 0;
const fresh = () => browser(`10.1.${Math.floor(n / 200)}.${(n++ % 200) + 1}`);
const whoIs = async (b, base = H) => (await b.rpc(base, "mine"))?.email ?? "nobody";
// A whole sign-in in a browser: where it ended.
const signIn = async (b, base = H) => {
  const got = await b.get(base + "/auth/google/start");
  note(got.hops);
  return got;
};
// Begins a sign-in and stops where `at` says: "authorize" (about to go to Google) or
// "callback" (Google sent it back; the callback has not been asked).
const upTo = async (b, at) => {
  const got = await b.get(H + "/auth/google/start", (hop) => (at == "authorize" ? hop.location.includes("/authorize") : hop.location.includes("/callback")));
  note(got.hops);
  return got.location;
};
const ended = async (b, got) => `${got.status} "${got.why}", a session's cookie ${b.cookie("mote_sid") ? "SET" : "not set"}, signed in as ${await whoIs(b)}`;

await up([H, W]);
const ada = { sub: "g-1001", email: "ada@example.com", email_verified: true, hd: "example.com", name: "Ada" };

console.log("-- first, that it works: Ada signs in");
await idp({ who: ada });
const adas = fresh();
await signIn(adas);
say("Ada", await whoIs(adas));

console.log("-- Google rotates its keys");
await idp({ who: ada, rotate: true, clear: true });
let b = fresh();
await signIn(b);
say("a token under a key published since the keys were last read", `signed in as ${await whoIs(b)}; the keys were read again ${(await idp()).seen.filter((s) => s.what == "keys").length} time`);

console.log("-- a wrong id token: a plain page, a line of the log at warn, and no session");
const wrong = [["aud", "made out to another client"], ["azp", "for two clients, and made out to the other"], ["iss", "from another issuer"], ["expired", "over an hour ago"], ["nonce", "with another sign-in's nonce"], ["nosub", "with no sub"], ["none", "alg none, unsigned"], ["hs256", "HS256, an HMAC under the public key"], ["kid", "signed by a key Google never published"]];
for (const [bad, what] of wrong) {
  await idp({ bad });
  const one = fresh();
  say(what, `${await ended(one, await signIn(one))}; the log: ${lastWarn()}`);
}
await idp({ bad: "" });
for (const [verified, what] of [[false, "email_verified false"], ["true", "email_verified \"true\", a text"], [undefined, "email_verified not said"]]) {
  await idp({ who: { sub: "g-4000", email: "nia@example.com", email_verified: verified, hd: "example.com", name: "Nia" } });
  const one = fresh();
  say(what, `${await ended(one, await signIn(one))}; the log: ${lastWarn()}`);
}
await idp({ who: ada });
await idp({ tokenStatus: 503 });
b = fresh();
say("the token endpoint is down", `${await ended(b, await signIn(b))}; the log: ${lastWarn()}`);
await idp({ tokenStatus: 0 });
say("accounts made by all of that", `${await adas.rpc(H, "peek", ["run-key", "account", "nia@example.com"])}; links: ${await adas.rpc(H, "peek", ["run-key", "links", ""])}`);

console.log("-- the state");
const tamper = async (what, change) => {
  const b = fresh();
  const callback = new URL(await upTo(b, "callback"));
  change(callback.searchParams, b);
  const got = await b.get(callback.href);
  note(got.hops);
  say(what, `${await ended(b, got)}; the log: ${lastWarn()}`);
  return { b, callback };
};
await tamper("no state", (q) => q.delete("state"));
await tamper("another state", (q) => q.set("state", "0".repeat(48)));
const otherState = new URL(await upTo(fresh(), "callback")).searchParams.get("state");
await tamper("the state of another browser's sign-in", (q) => q.set("state", otherState));
await tamper("no code", (q) => q.delete("code"));
await tamper("the callback with no cookie", (q, b) => b.drop("mote_oidc_google"));
await tamper("the cookie of a sign-in never begun", (q, b) => { b.drop("mote_oidc_google"); b.jar.push({ name: "mote_oidc_google", value: "ab".repeat(32), host: "localhost", path: "/auth/google" }); });
// The whole callback a second time, by someone who kept the cookie.
b = fresh();
let callback = await upTo(b, "callback");
const kept = b.cookie("mote_oidc_google");
let got = await b.get(callback);
say("a callback, the first time", `${got.hops[0].status} to ${got.hops[0].location}, signed in as ${await whoIs(b)}`);
const again = fresh();
again.jar.push({ name: "mote_oidc_google", value: kept, host: "localhost", path: "/auth/google" });
got = await again.get(callback);
say("the same callback again, with the same cookie", `${await ended(again, got)}; the log: ${lastWarn()}`);

console.log("-- signing someone in as somebody else (a callback made in one browser, opened in another)");
await idp({ who: { sub: "g-666", email: "mallory@example.com", email_verified: true, hd: "example.com", name: "Mallory" } });
const mallory = fresh();
callback = await upTo(mallory, "callback");
const victim = fresh();
got = await victim.get(callback);
say("Mallory's callback in a browser that began nothing", `${await ended(victim, got)}; the log: ${lastWarn()}`);
const victim2 = fresh();
await upTo(victim2, "authorize");
got = await victim2.get(callback);
say("in a browser in the middle of a sign-in of its own", `${await ended(victim2, got)}; the log: ${lastWarn()}`);
got = await mallory.get(callback);
say("in Mallory's own browser it is hers", await whoIs(mallory));

console.log("-- a code used twice, and a code brought to another sign-in (PKCE)");
await idp({ who: ada, clear: true });
b = fresh();
callback = new URL(await upTo(b, "callback"));
const usedCode = callback.searchParams.get("code");
await b.get(callback.href);
const replay = fresh();
let mine = new URL(await upTo(replay, "callback"));
mine.searchParams.set("code", usedCode);
got = await replay.get(mine.href);
say("a code that was exchanged, in a new sign-in", `${await ended(replay, got)}; the log: ${lastWarn()}`);
const donor = fresh();
const unused = new URL(await upTo(donor, "callback")).searchParams.get("code");
const inject = fresh();
mine = new URL(await upTo(inject, "callback"));
mine.searchParams.set("code", unused);
got = await inject.get(mine.href);
say("a code never exchanged, taken from another browser's sign-in", `${await ended(inject, got)}; the log: ${lastWarn()}`);
say("what the provider said of the three exchanges", (await idp()).seen.filter((s) => s.what == "token").map((s) => s.did));

console.log("-- one person at Google, one account");
await idp({ who: { sub: "g-9999", email: "ada@example.com", email_verified: true, hd: "example.com", name: "Not Ada" } });
b = fresh();
say("another Google person who shows Ada's address", `${await ended(b, await signIn(b))}; the log: ${lastWarn()}`);
const xu = fresh();
const yo = fresh();
await xu.rpc(H, "auth.signUp", ["xu@work.test", "xu's password"]);
await yo.rpc(H, "auth.signUp", ["yo@work.test", "yo's password"]);
await idp({ who: { sub: "g-77", email: "shared@example.com", email_verified: true, hd: "example.com", name: "Shared" } });
const connect = async (who) => {
  const handle = await who.rpc(H, "googleConnectHandle", ["/"]);
  held.add(handle);
  const got = await who.get(`${H}/auth/google/start?connect=${handle}`);
  note(got.hops);
  return got.why ? `${got.status} "${got.why}"` : `${got.hops.at(-2).status} to ${got.hops.at(-2).location}`;
};
say("Xu, signed in, connects a Google person", await connect(xu));
say("Yo, signed in, connects the same one", `${await connect(yo)}; the log: ${lastWarn()}`);
say("Xu connects a second Google person", await (async () => { await idp({ who: { sub: "g-78", email: "second@example.com", email_verified: true, hd: "example.com" } }); return connect(xu); })());
say("links for Xu and for Yo", `${await adas.rpc(H, "peek", ["run-key", "link", "xu@work.test"])} and ${await adas.rpc(H, "peek", ["run-key", "link", "yo@work.test"])}`);
// A handle is the session's that asked for it.
const handle = await xu.rpc(H, "googleConnectHandle", ["/"]);
held.add(handle);
got = await fresh().get(`${H}/auth/google/start?connect=${handle}`);
say("Xu's handle in a browser nobody is signed in to", `${got.status} "${got.why}"`);
got = await yo.get(`${H}/auth/google/start?connect=${handle}`);
say("Xu's handle in Yo's browser", `${got.status} "${got.why}"`);
say("a handle asked for signed out", await fresh().rpc(H, "googleConnectHandle", ["/"]));

console.log("-- what a page cannot ask for");
for (const call of ["auth.create", "auth.setEmail", "auth.setVerified", "auth.verified", "auth.signInAs", "OidcLink.find", "OidcPending.find", "OidcSignIn.add", "OidcCache.find", "googleProvider", "oidcFinish"]) say(call, await adas.rpc(H, call, call.startsWith("auth.") ? ["x@example.com", "x@example.com"] : [{}]));
say("the profile, signed out", await fresh().rpc(H, "googleProfile"));

console.log("-- the cookie that holds a sign-in begun");
b = fresh();
got = await b.get(H + "/auth/google/start", () => true);
note(got.hops);
say("set as", got.hops[0].set.map((c) => c.replace(/=[0-9a-f]{64}/, "=<64 hex digits>")));
say("the row is named by its hash, not by it", await adas.rpc(H, "peek", ["run-key", "pending", ""]) != "" ? "yes (extensions/google/tests.mote looks)" : "?");

console.log("-- a back end with a secret that is not the client's");
await idp({ who: ada });
b = fresh();
got = await b.get(W + "/auth/google/start");
note(got.hops);
say("a sign-in there", `${got.status} "${got.why}", signed in as ${await whoIs(b, W)}`);
say("its log", logOf("google_hostile-w.log").filter((l) => l.level == "warn").map((l) => `${l.msg}: ${l.fields.why} (${l.fields.status} ${l.fields.error})`));

console.log("-- the limits (30 a minute from one address, each route)");
const flood = browser("10.9.9.9");
const statuses = [];
let retry = "";
for (let i = 0; i < 34; i++) {
  const got = await flood.get(H + "/auth/google/start", () => true);
  statuses.push(got.status);
  retry = got.hops[0].retry ?? retry;
}
say("34 at once", `${statuses.filter((s) => s == 302).length} sent on to Google, ${statuses.filter((s) => s == 429).length} answered 429, retry-after ${retry ? "said" : "NOT said"}`);
const floodBack = [];
for (let i = 0; i < 34; i++) floodBack.push((await flood.get(H + "/auth/google/callback?state=x&code=y", () => true)).status);
say("34 callbacks", `${floodBack.filter((s) => s == 400).length} refused as callbacks, ${floodBack.filter((s) => s == 429).length} answered 429`);
say("another address meanwhile", (await fresh().get(H + "/auth/google/start", () => true)).status);

console.log("-- what the logs hold");
const lines = (readFileSync(`${out}/google_hostile-h.log`, "utf8") + readFileSync(`${out}/google_hostile-w.log`, "utf8")).split("\n");
const seen = (await idp()).seen;
for (const s of seen) if (s.what == "token") for (const name of ["code", "code_verifier", "client_secret"]) if (s.form[name]) held.add(s.form[name]);
held.add("secret-0123456789abcdef");
held.add("not-the-clients-secret");
say("codes, states, nonces, verifiers, handles, session ids and secrets this run saw", held.size > 60 ? "more than 60" : held.size);
say("lines of the two logs that hold one of them", lines.filter((l) => [...held].some((v) => l.includes(v))).length);
say("lines that hold a token (eyJ…, access-…)", lines.filter((l) => /eyJ[A-Za-z0-9_-]{10}|access-[0-9a-f]{8}/.test(l)).length);
say("lines at warn for sign-ins refused", lines.filter((l) => l.includes('"level":"warn"') && l.includes("google sign-in")).length > 20 ? "more than 20" : "few");
say("faults", lines.filter((l) => l.includes('"msg":"fault"')).length);
