// Accounts with no address and no password, signed in by the program's own check (a
// signature of a challenge), in two apps on sibling subdomains that share them:
// tests/accounts_shared/id.mote at http://id.suite.localhost:7180 and mail.mote at
// http://mail.suite.localhost:7181 (two builds, two processes, one MOTE_ACCOUNTS folder,
// MOTE_COOKIE_DOMAIN=.suite.localhost; to a browser every name under localhost is this machine).
// Every call is made by a page of the app it is for, so the cookies are the browser's own.
const id = "http://id.suite.localhost:7180/";
const mail = "http://mail.suite.localhost:7181/";
const known = new Map();
const name = (text) => {
  let t = String(text);
  for (const [value, label] of known) t = t.split(value).join(`<${label}>`);
  return t;
};
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
// What a person's browser would hold: a key pair, and a sign-in id (both made from their own secrets).
const person = async (label) => {
  const pair = await crypto.subtle.generateKey("Ed25519", true, ["sign", "verify"]);
  const login = b64(crypto.getRandomValues(new Uint8Array(16)));
  known.set(login, `${label}'s sign-in id`);
  return { label, login, key: (await crypto.subtle.exportKey("jwk", pair.publicKey)).x, sign: async (challenge) => b64(await crypto.subtle.sign("Ed25519", pair.privateKey, new TextEncoder().encode("suite/v1/login" + challenge))) };
};
// A call of the page's own back end, made by the page.
const call = (page, fn, args = []) =>
  page.eval(`fetch("/rpc/${fn}", {method: "POST", body: ${JSON.stringify(JSON.stringify(args))}}).then(async r => r.status == 200 ? (await r.json()).v : r.status + " " + (await r.json()).e)`);
const shown = (page, what) => page.eval(`document.querySelector("#${what}")?.textContent ?? "(nothing)"`);
const signIn = async (page, who, sign = who.sign, login = who.login) => {
  const challenge = await call(page, "begin", [login]);
  return call(page, "finish", [login, challenge, await sign(challenge)]);
};

export default async (page) => {
  const out = [];
  const say = (what, got) => out.push(`${what}: ${name(typeof got == "string" ? got : JSON.stringify(got))}`);
  const ada = await person("Ada");
  const bo = await person("Bo");

  // ---- An account with no address, and the cookie it is given.
  const adaId = await call(page, "signUp", [ada.login, ada.key]);
  known.set(adaId, "ada");
  say("Ada signs up at the identity app, with a sign-in id and a public key", adaId);
  const cookies = (await page.send("Network.getCookies", { urls: [id] })).result.cookies;
  say("the cookie her browser now holds", cookies.map((c) => `${c.name} for ${c.domain}, ${c.httpOnly ? "not for scripts" : "readable by scripts"}, SameSite=${c.sameSite}`));
  say("who the identity app says she is (no address)", await call(page, "who"));
  say("she signs out", await call(page, "auth.signOut"));
  say("and is nobody", await call(page, "who"));

  // ---- Signing in by the program's own check.
  say("a signature of another challenge", await signIn(page, ada, async () => ada.sign("0".repeat(64))));
  say("Bo's key for Ada's sign-in id", await signIn(page, ada, bo.sign));
  say("a sign-in id nobody has", await signIn(page, ada, ada.sign, b64(crypto.getRandomValues(new Uint8Array(16)))));
  say("still nobody", await call(page, "who"));
  say("her own signature of the challenge she was given", await signIn(page, ada));
  say("the identity app", await call(page, "who"));
  say("the calls that make and sign in accounts are not a page's", [await call(page, "auth.create"), await call(page, "auth.signInAs", [adaId]), await call(page, "auth.limit", ["x"])]);

  // ---- The second app, at a sibling subdomain, in the same browser.
  const letters = await page.tab(mail);
  await letters.sleep(400);
  say("the mail app, opened in the same browser, says she is", await shown(letters, "who"));
  say("its model read under a `me` rule, kept current over its open line", await shown(letters, "count"));
  await letters.click("#write");
  await letters.sleep(300);
  await letters.click("#write");
  await letters.sleep(300);
  say("after she writes two letters", await shown(letters, "count"));
  say("asked as a call", (await call(letters, "Letter.find", [{}])).map((l) => `${l.subject} of ${l.owner}`));
  say("auth.me() there", await call(letters, "auth.me"));

  // ---- Another person, another browser: a second account with no address.
  const other = await page.another(id);
  const boId = await call(other, "signUp", [bo.login, bo.key]);
  known.set(boId, "bo");
  say("Bo signs up in a browser of his own: a second account with no address", boId);
  say("how many accounts there are", await call(other, "count"));
  await other.send("Page.navigate", { url: mail });
  await other.sleep(500);
  say("the mail app says he is", await shown(other, "who"));
  say("and he reads none of her letters", [await shown(other, "count"), await call(other, "Letter.find", [{}])]);
  say("a letter of hers by its id, asked by him", await call(other, "Letter.get", [(await call(letters, "Letter.find", [{}]))[0].id]));

  // ---- An address, given at the identity app, is the account's in the mail app.
  say("Ada is given a primary address at the identity app", await call(page, "addAddress", ["Ada@SUITE.test", true]));
  say("the mail app, at her next call", await call(letters, "who"));
  await other.send("Page.navigate", { url: id });
  await other.sleep(400);
  say("Bo, back at the identity app, asks for the same address", await call(other, "addAddress", ["ada@suite.test", true]));
  say("and stays without one", await call(other, "who"));

  // ---- Tries are limited, as auth.signIn's are.
  const guess = await person("someone");
  const tries = [];
  for (let i = 0; i < 12; i++) tries.push(await call(page, "finish", [guess.login, "0".repeat(64), "AAAA"]));
  say("twelve tries at one sign-in id in a minute", tries.map((t) => t.replace(/wait \d+ seconds?|wait a second/, "wait a while")).reduce((all, t) => (all.length && all[all.length - 1][0] == t ? (all[all.length - 1][1]++, all) : [...all, [t, 1]]), []));
  say("Ada's own sign-in is not held up by them", await call(page, "who"));

  // ---- Every session, from the other app.
  say("the mail app signs her out everywhere", await call(letters, "leaveEverywhere"));
  say("and she is nobody at the identity app", await call(page, "who"));
  say("Bo was signed in all along", await call(other, "who"));
  return out;
};
