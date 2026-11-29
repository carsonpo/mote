// extensions/oauth over HTTP: tests/oauth/shop.mote on 6894, the pretend provider on 6893.
// Each sign-in is a browser of its own that follows the redirects and keeps its cookies.
import { browser, provider } from "./google_client.mjs";

const S = "http://localhost:6894";
const idp = provider("http://localhost:6893");
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
let n = 0;
const fresh = () => browser(`10.2.0.${++n}`);
const whoIs = async (b) => { const m = await b.rpc(S, "mine"); return m == null ? "nobody" : typeof m == "string" ? m : `${m.email} (github ${m.github || "-"}, microsoft ${m.microsoft || "-"}, google ${m.google || "-"})`; };
const ended = (got) => `${got.status}${got.why ? ` "${got.why}"` : ""}`;

console.log("-- GitHub: no id token; who someone is, from its API");
await idp({ who: { sub: "gh-583231", email: "octo@shop.test", name: "Octo" }, clear: true });
const octo = fresh();
const g1 = await octo.get(S + "/auth/github/start");
say("signed in", `${ended(g1)}, as ${await whoIs(octo)}`);
const seen = (await idp({})).seen;
const gtok = seen.find((s) => s.what == "gh token");
say("the token was asked for as JSON, with the verifier", `${gtok?.accept}, ${gtok?.form?.code_verifier ? "a verifier" : "no verifier"}`);
say("its API asked with the token", seen.filter((s) => s.what == "gh api").map((s) => s.path).join(", "));
console.log("-- GitHub: a primary address it has not verified");
await idp({ who: { sub: "gh-99", email: "eve@shop.test", email_verified: false, name: "Eve" } });
const eve = fresh();
say("refused", `${ended(await eve.get(S + "/auth/github/start"))}, as ${await whoIs(eve)}`);
console.log("-- GitHub: a code used twice, and a callback in another browser");
await idp({ who: { sub: "gh-7", email: "kim@shop.test", name: "Kim" } });
const kim = fresh();
const upTo = await kim.get(S + "/auth/github/start", (hop) => hop.location?.includes("/auth/github/callback"));
const callback = upTo.location;
const thief = fresh();
say("the callback, opened in another browser", ended(await thief.get(callback)));
const first = await kim.get(callback);
say("the callback in the browser that began it", `${ended(first)}, as ${await whoIs(kim)}`);
const again = fresh();
await again.get(S + "/auth/github/start", (hop) => hop.location?.includes("/auth/github/callback"));
// (The old code brought to a new sign-in: the state is not this sign-in's.)
say("the first code brought to another sign-in", ended(await again.get(callback)));
const wrongState = callback.replace(/state=[^&]+/, "state=" + "0".repeat(48));
const once = fresh();
await once.get(S + "/auth/github/start", (hop) => hop.location?.includes("/auth/github/callback"));
say("a wrong state", ended(await once.get(wrongState)));

console.log("-- Microsoft: the common issuer, the token's own tenant in it");
await idp({ who: { sub: "ms-1", oid: "o-1", tid: "11111111-1111-1111-1111-111111111111", email: "ada@contoso.test", name: "Ada" } });
const ada = fresh();
say("a work account of a trusted tenant", `${ended(await ada.get(S + "/auth/microsoft/start"))}, as ${await whoIs(ada)}`);
await idp({ who: { sub: "ms-2", tid: "33333333-3333-3333-3333-333333333333", email: "ceo@victim.test", name: "Mallory" } });
const mal = fresh();
say("a tenant nobody trusts, an address its admin typed", `${ended(await mal.get(S + "/auth/microsoft/start"))}, as ${await whoIs(mal)}`);
await idp({ who: { sub: "ms-3", tid: "33333333-3333-3333-3333-333333333333", email: "x@fabrikam.test", xms_edov: true }, bad: "tid" });
const mix = fresh();
say("tid of one tenant, issuer of another", `${ended(await mix.get(S + "/auth/microsoft/start"))}, as ${await whoIs(mix)}`);
await idp({ bad: "" });

console.log("-- Google with its tokens kept: refreshed, turned over, revoked");
await idp({ who: { sub: "g-1", email: "bo@example.com", email_verified: true, hd: "example.com", name: "Bo" }, expires: 30, clear: true });
const bo = fresh();
say("signed in", `${ended(await bo.get(S + "/auth/google/start"))}, as ${await whoIs(bo)}`);
const asked = (await idp({})).seen.find((s) => s.what == "authorize")?.query;
say("asked for offline access", `${asked?.access_type}, prompt ${asked?.prompt}`);
const t1 = await bo.rpc(S, "googleToken");
const t2 = await bo.rpc(S, "googleToken");
say("a token good for 30 seconds is refreshed at once (a minute is the margin), each time", `${t1.startsWith("access-")} ${t2.startsWith("access-")} ${t1 != t2}`);
say("what the provider did with each refresh", (await idp({})).seen.filter((s) => s.what == "refresh").map((s) => s.did).join("; "));
say("taken back", await bo.rpc(S, "googleForget"));
say("what the provider was told", JSON.stringify((await idp({})).seen.filter((s) => s.what == "revoke")));
say("then", await bo.rpc(S, "googleToken"));
