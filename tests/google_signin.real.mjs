// Continue with Google (extensions/google), against a pretend Google (tests/google_fakeidp.mjs).
// tests/google_signin/app.mote runs three times: the shop on 6151 and the same build as a
// second app on 6152, with one accounts folder between them; and on 6153 (reached as
// 127.0.0.1) with GOOGLE_DOMAIN, GOOGLE_LINK=ask, GOOGLE_REDIRECT and its endpoints read
// from the provider's discovery document.
import { readFileSync } from "node:fs";
import { browser, provider, sleep, up } from "./google_client.mjs";

const A = "http://localhost:6151";
const B = "http://localhost:6152";
const C = "http://127.0.0.1:6153";
const idp = provider("http://localhost:6150");
const key = "run-key";

export default async (page) => {
  const out = [];
  await up([A, B, C]);
  const admin = browser("10.0.0.1");
  const peek = (base, what, email = "") => admin.rpc(base, "peek", [key, what, email]);
  const known = new Map();
  const name = (text) => {
    let t = String(text);
    for (const [id, label] of known) t = t.split(id).join(`<${label}>`);
    return t;
  };
  const say = (what, got) => out.push(`${what}: ${name(typeof got == "string" ? got : JSON.stringify(got))}`);
  const text = (p, id) => p.eval(`document.querySelector('#${id}')?.textContent ?? "(not there)"`);
  const until = async (p, js) => {
    for (let i = 0; i < 100; i++) {
      if (await p.eval(js).catch(() => false)) return true;
      await sleep(50);
    }
    return false;
  };
  const signedIn = (p, who) => until(p, `location.port != "6150" && document.querySelector('#who')?.textContent == "Signed in: ${who}"`);
  const where = (p) => p.eval(`location.pathname + location.hash`);
  const log = (file) => readFileSync(process.env.RUN_OUT + "/" + file, "utf8").split("\n").filter((l) => l).map((l) => JSON.parse(l));

  out.push("-- a browser presses the button, and comes back signed in");
  await signedIn(page, "nobody");
  say("at first", await text(page, "who"));
  say("the button is a link to", (await page.eval(`document.querySelector('#g').getAttribute('href')`)).replace(A, ""));
  say("and says", await page.eval(`document.querySelector("#g").lastElementChild.textContent`));
  await page.click("#g");
  say("back from Google, signed in as Ada", await signedIn(page, "ada@example.com"));
  say("the page says", `${await text(page, "who")} · ${await text(page, "google")}`);
  say("it came back to", await where(page));
  const ada = await peek(A, "account", "ada@example.com");
  known.set(ada, "ada");
  say("auth.me() in a server fn is the account", await page.eval(`fetch("/rpc/mine", {method: "POST", body: "[]"}).then(r => r.json()).then(a => a.v.id + ", verified " + a.v.verified + ", a row of the app's own " + a.v.member)`));
  say("scripts see no cookie of it", await page.eval(`document.cookie.includes("mote_sid") || document.cookie.includes("mote_oidc")`));
  say("links kept", await peek(A, "links"));

  out.push("-- signed out (auth.signOut, as ever), then in again from /admin with the action");
  await page.click('[data-mote="leave"]');
  say("signed out", await signedIn(page, "nobody"));
  await page.eval(`location.hash = "/admin"`);
  await until(page, `!!document.querySelector('#admin')`);
  await page.click("#g2");
  say("back, signed in as Ada again", await signedIn(page, "ada@example.com"));
  say("it came back to where the page was", await where(page));
  say("the account is the one made before, and there is still one link", `${await peek(A, "account", "ada@example.com")}, ${await peek(A, "links")}`);
  await page.click('[data-mote="leave"]');
  await signedIn(page, "nobody");
  await page.click("#g3");
  await signedIn(page, "ada@example.com");
  say("a button with to=\"/\" came back to", await where(page));
  await sleep(400);
  say("usage heard (a first time is a signup, each time after a signin)", await peek(A, "seen"));
  await page.click('[data-mote="leave"]');
  await signedIn(page, "nobody");

  out.push("-- an account made with a password under someone's address, before they came with Google");
  // Mallory signs up as bob@example.com with a password of her own, and stays signed in.
  const mallory = browser("10.0.0.2");
  const squat = await mallory.rpc(A, "auth.signUp", ["bob@example.com", "mallory's own"]);
  known.set(squat.id, "bob");
  say("Mallory signed up as bob@example.com with her own password", squat);
  say("the address was never shown to be hers", await peek(A, "verified", "bob@example.com"));
  await idp({ who: { sub: "g-2002", email: "bob@example.com", email_verified: true, hd: "example.com", name: "Bob" } });
  await page.click("#g");
  say("Bob himself comes with Google, and is signed in", await signedIn(page, "bob@example.com"));
  say("to that account (linked, not a second one)", await page.eval(`fetch("/rpc/mine", {method: "POST", body: "[]"}).then(r => r.json()).then(a => a.v.id)`));
  say("Mallory's session is", (await mallory.rpc(A, "mine")) ?? "nobody's");
  say("her password", await browser("10.0.0.3").rpc(A, "auth.signIn", ["bob@example.com", "mallory's own"]));
  say("the address is now", await peek(A, "verified", "bob@example.com"));
  say("the log says so", log("google_signin-a.log").filter((l) => /never verified/.test(l.msg)).map((l) => `${l.level}: ${l.msg} (${l.fields.email})`));
  await page.click('[data-mote="leave"]');
  await signedIn(page, "nobody");

  out.push("-- an account whose address was verified (the program said so) keeps its password");
  const carol = browser("10.0.0.4");
  const made = await carol.rpc(A, "auth.signUp", ["carol@example.com", "carol's own"]);
  known.set(made.id, "carol");
  say("marked", await peek(A, "setVerified", "carol@example.com"));
  await idp({ who: { sub: "g-3003", email: "carol@example.com", email_verified: true, hd: "example.com", name: "Carol" } });
  const carolG = browser("10.0.0.5");
  say("Carol comes with Google from another browser", (await carolG.get(A + "/auth/google/start")).hops.map((h) => h.status));
  say("and is", (await carolG.rpc(A, "mine")).id);
  say("her first browser is still signed in", (await carol.rpc(A, "mine"))?.email ?? "nobody");
  say("her password still works", (await browser("10.0.0.6").rpc(A, "auth.signIn", ["carol@example.com", "carol's own"])).email ?? "no");

  out.push("-- where it comes back to");
  const back = async (to) => {
    const b = browser("10.0.1." + (out.length % 250));
    const done = await b.get(`${A}/auth/google/start?to=${encodeURIComponent(to)}`, (hop) => hop.url.includes("/callback"));
    return `${done.status} to ${done.location}`;
  };
  for (const to of ["/#/admin", "/orders?page=2", "//evil.test", "https://evil.test/", "/\\evil.test", "\\\\evil.test", "/\t/evil.test", "javascript:alert(1)", ""]) say(`to=${JSON.stringify(to)}`, await back(to));

  out.push("-- an address Google is not the mail service of (no hosted domain, not its own mail)");
  await browser("10.0.0.7").rpc(A, "auth.signUp", ["erin@yahoo.test", "erin's own"]);
  await idp({ who: { sub: "g-5005", email: "erin@yahoo.test", email_verified: true, name: "Erin" } });
  const erin = browser("10.0.0.8");
  let got = await erin.get(A + "/auth/google/start");
  say("an account that is there is not taken on Google's word", `${got.status} ${got.why}`);
  say("nobody is signed in", (await erin.rpc(A, "mine")) ?? "nobody");
  await idp({ who: { sub: "g-6006", email: "frank@yahoo.test", email_verified: true, name: "Frank" } });
  const frank = browser("10.0.0.9");
  await frank.get(A + "/auth/google/start");
  say("someone new with such an address gets an account", (await frank.rpc(A, "mine"))?.email ?? "nobody");
  say("which no password signs in to", await browser("10.0.0.10").rpc(A, "auth.signIn", ["frank@yahoo.test", ""]));

  out.push("-- the program's own say (a `server before OidcSignIn.add` hook)");
  await idp({ who: { sub: "g-7007", email: "blocked@example.com", email_verified: true, hd: "example.com", name: "Nope" } });
  const blocked = browser("10.0.0.11");
  got = await blocked.get(A + "/auth/google/start");
  say("refused with the hook's words", `${got.status} ${got.why}`);
  say("no account was made, and nobody is signed in", `${await peek(A, "account", "blocked@example.com")}, ${(await blocked.rpc(A, "mine")) ?? "nobody"}`);

  out.push("-- Google's address for someone changes");
  await idp({ who: { sub: "g-1001", email: "ada.lovelace@example.com", email_verified: true, hd: "example.com", name: "Ada Lovelace" } });
  const ada2 = browser("10.0.0.12");
  await ada2.get(A + "/auth/google/start");
  say("the account's follows", await ada2.rpc(A, "mine"));
  await idp({ who: { sub: "g-1001", email: "carol@example.com", email_verified: true, hd: "example.com", name: "Ada Lovelace" } });
  await ada2.get(A + "/auth/google/start");
  say("but not to an address another account has", (await ada2.rpc(A, "mine")).email);

  out.push("-- while acting as someone");
  await idp({ who: { sub: "g-1001", email: "ada.lovelace@example.com", email_verified: true, hd: "example.com", name: "Ada Lovelace" } });
  await ada2.get(A + "/auth/google/start");
  say("Ada acts as Carol", await ada2.rpc(A, "lookAs", ["carol@example.com"]));
  got = await ada2.get(A + "/auth/google/start");
  say("beginning a sign-in", `${got.status} ${got.why}`);
  say("connecting", await ada2.rpc(A, "googleConnectHandle", ["/"]));
  await ada2.rpc(A, "auth.asEnd");

  out.push("-- a second app at the same accounts (MOTE_ACCOUNTS), with links of its own");
  say("the second app's links at first", await peek(B, "links"));
  await idp({ who: { sub: "g-2002", email: "bob@example.com", email_verified: true, hd: "example.com", name: "Bob" } });
  await page.send("Page.navigate", { url: B + "/" });
  await signedIn(page, "nobody");
  await page.click("#g");
  say("Bob presses the button there, and is signed in", await signedIn(page, "bob@example.com"));
  say("as the same person", await page.eval(`fetch("/rpc/mine", {method: "POST", body: "[]"}).then(r => r.json()).then(a => a.v.id)`));
  say("the second app's links now", await peek(B, "links"));
  await page.send("Page.navigate", { url: A + "/" });
  say("and the first app's page, opened in that browser, is his too", await signedIn(page, "bob@example.com"));
  // Carol set a password after her address was verified; the second app linking her leaves it be.
  await idp({ who: { sub: "g-3003", email: "carol@example.com", email_verified: true, hd: "example.com", name: "Carol" } });
  const carolB = browser("10.0.0.13");
  await carolB.get(B + "/auth/google/start");
  say("Carol at the second app", (await carolB.rpc(B, "mine")).id);
  say("her password still works", (await browser("10.0.0.14").rpc(B, "auth.signIn", ["carol@example.com", "carol's own"])).email ?? "no");

  out.push("-- only people of a Workspace domain (GOOGLE_DOMAIN=shop.test), and GOOGLE_LINK=ask; endpoints from discovery");
  await idp({ clear: true, who: { sub: "g-8001", email: "gil@shop.test", email_verified: true, name: "Gil", hd: "shop.test" } });
  const gil = browser("10.0.2.1");
  got = await gil.get(C + "/auth/google/start");
  say("someone whose token says hd shop.test", (await gil.rpc(C, "mine"))?.email ?? `${got.status} ${got.why}`);
  let seen = (await idp()).seen;
  const asked = seen.find((s) => s.what == "authorize").query;
  say("Google was asked with", `response_type ${asked.response_type}, scope "${asked.scope}", hd ${asked.hd}, ${asked.code_challenge_method}, redirect ${asked.redirect_uri}, a state of ${asked.state.length} letters, a nonce of ${asked.nonce.length}, access_type ${asked.access_type ?? "unsaid"}`);
  const sent = seen.find((s) => s.what == "token");
  say("the code was exchanged as", `${sent.type}, grant_type ${sent.form.grant_type}, a verifier of ${sent.form.code_verifier.length} letters: ${sent.did}`);
  await idp({ who: { sub: "g-8002", email: "hal@shop.test", email_verified: true, name: "Hal" } });
  const hal = browser("10.0.2.2");
  got = await hal.get(C + "/auth/google/start");
  say("an address that ends @shop.test, with no hd in the token", `${got.status} ${got.why}`);
  await idp({ who: { sub: "g-8003", email: "ivy@other.test", email_verified: true, name: "Ivy", hd: "other.test" } });
  got = await browser("10.0.2.3").get(C + "/auth/google/start");
  say("another domain's person", `${got.status} ${got.why}`);
  say("accounts made for the two", `${await peek(C, "account", "hal@shop.test")}, ${await peek(C, "account", "ivy@other.test")}`);
  const jo = browser("10.0.2.4");
  await jo.rpc(C, "auth.signUp", ["jo@shop.test", "jo's own pass"]);
  await idp({ who: { sub: "g-8004", email: "jo@shop.test", email_verified: true, name: "Jo", hd: "shop.test" } });
  const joG = browser("10.0.2.5");
  got = await joG.get(C + "/auth/google/start");
  say("with `ask`, an unverified account is not taken", `${got.status} ${got.why}`);
  say("its password is as it was", (await browser("10.0.2.6").rpc(C, "auth.signIn", ["jo@shop.test", "jo's own pass"])).email ?? "no");
  const handle = await jo.rpc(C, "googleConnectHandle", ["/#/admin"]);
  got = await jo.get(`${C}/auth/google/start?connect=${handle}`, (hop) => hop.url.includes("/callback"));
  say("signed in with the password, Jo connects Google", `${got.status} to ${got.location}`);
  got = await joG.get(C + "/auth/google/start");
  say("and from then on Google signs Jo in", (await joG.rpc(C, "mine"))?.email ?? `${got.status} ${got.why}`);
  got = await jo.get(`${C}/auth/google/start?connect=${handle}`);
  say("the handle a second time", `${got.status} ${got.why}`);
  // GOOGLE_REDIRECT names 127.0.0.1; someone who reached the site as localhost is sent there to begin.
  const other = browser("10.0.2.7");
  got = await other.get("http://localhost:6153/auth/google/start?to=%2F%23%2Fadmin", (hop) => hop.url.includes("/callback"));
  say("begun at another name of the site", got.hops.map((h) => `${h.status} ${new URL(h.url).host}${new URL(h.url).pathname}`).join(", ") + ` to ${got.location}`);
  say("signed in at the name Google sends people back to", (await other.rpc(C, "mine"))?.email ?? "nobody");
  seen = (await idp()).seen;
  say("the discovery document and the keys were each read", `${seen.filter((s) => s.what == "discovery").length} time and ${seen.filter((s) => s.what == "keys").length} time, for ${seen.filter((s) => s.what == "token").length} sign-ins`);

  out.push("-- in the browser: a refusal is a plain page");
  await idp({ deny: "access_denied" });
  await page.click('[data-mote="leave"]');
  await signedIn(page, "nobody");
  await page.click("#g");
  await until(page, `!!document.querySelector('#why')`);
  say("Google said no", `${await page.eval(`document.querySelector('h1').textContent`)} · ${await text(page, "why")}`);
  say("its address", (await page.eval(`location.pathname`)));
  await page.eval(`document.querySelector('a').click()`);
  say("Back leads to the app, signed out", await signedIn(page, "nobody"));
  await idp({ deny: "" });
  return out;
};
