// Two programs, two back ends, one secret (tests/peer_calls/design.mote on 5850, the shop that
// is called; planner.mote on 5851, which calls it). A third process is the planner again
// with another secret (5852), and a fourth the shop with two secrets, a new one and the old
// (5853). Asked directly, as any program could, and then as someone who has no secret.
//
//   bun peer_calls.real.mjs <the secret> <the new secret> <the built shop> <the built planner>
import { createHmac, createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";

const [secret, fresh, shopDir, plannerDir] = process.argv.slice(2);
const at = { shop: "http://localhost:5850", planner: "http://localhost:5851", stranger: "http://localhost:5852", rotated: "http://localhost:5853" };
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const jar = {};
const raw = async (app, fn, args = [], headers = {}, method = "POST") => {
  const body = typeof args == "string" || args instanceof Uint8Array ? args : JSON.stringify(args);
  const r = await fetch(`${at[app]}/rpc/${fn}`, { method, body: method == "GET" ? undefined : body, headers: { ...(jar[app] ? { cookie: jar[app] } : {}), ...headers } });
  for (const cookie of r.headers.getSetCookie()) if (cookie.startsWith("mote_sid=")) jar[app] = cookie.split(";")[0];
  const text = await r.text();
  return { status: r.status, text };
};
const call = async (app, fn, args, headers) => {
  const { status, text } = await raw(app, fn, args, headers);
  const answer = JSON.parse(text);
  return status == 200 ? answer.v : `${status} ${answer.e}`;
};
for (const app of Object.keys(at)) {
  for (let i = 0; i < 100; i++) {
    if (await fetch(at[app]).then((r) => r.ok, () => false)) break;
    await sleep(50);
  }
}

console.log("-- a typed call from one back end to another");
say("a kitchen of two cabinets, sent through the planner", await call("planner", "send", ["k1", 2]));
say("bytes come back", await call("planner", "drawn", ["k1"]));
say("bytes go", await call("planner", "weighed", ["twelve bytes"]));
say("where it goes is the caller's to say", await call("planner", "counted", [at.shop]));
console.log("-- what goes wrong, in words");
say("the shop refuses with `fail`: its words, and a 422, reach the planner's caller", await call("planner", "send", ["k0", 0]));
say("the shop gives something else than declared", await call("planner", "wrong", []));
say("it takes longer than the declaration allows", await call("planner", "tooSlow", []));
say("it breaks inside", await call("planner", "crashed", []));
say("it has no such fn", await call("planner", "absent", []));
say("nobody is at the address", (await call("planner", "counted", ["http://localhost:5859"])).replace(/\(.*\)$/, "(…)"));
say("no address at all", await call("planner", "counted", [""]));

console.log("-- a failure says what kind it is, and the two logs have the call under one id");
// (This call is sent with an id of the driver's own, as a page sends one: tests/all.sh then looks for it in both logs.)
const under = "c4c4c4c4c4c4c4c4c4c4c4c4";
for (const one of await call("planner", "kinds", ["http://localhost:5859"], { "x-mote-call": under })) console.log("  " + one.replace(under, "<the id the planner's caller sent>"));
const kept = await raw("planner", "reserve", [5]);
say("not caught, the shop's refusal is the planner's answer, kind and data with it", `${kept.status} ${kept.text}`);
say("and when the shop takes it", await call("planner", "reserve", [2]));

console.log("-- who it is made as");
say("not `as me`: nobody is signed in at the shop", (await call("planner", "send", ["k2", 1])).from);
say("Ada signs up at the planner", (await call("planner", "auth.signUp", ["ada@peer.test", "correct horse"])).email);
say("`as me`, with the accounts shared", await call("planner", "asMe", []));
say("still nobody where the declaration does not say `as me`", (await call("planner", "send", ["k3", 1])).from);

console.log("-- someone with no secret");
const none = await raw("shop", "receiveKitchen", [{ id: "x", owner: "eve", cabinets: [{ name: "B1", width: 1 }] }]);
const nowhere = await raw("shop", "noSuchFnAnywhere", []);
say("a page POSTs straight to the fn", `${none.status} ${none.text}`);
say("which is what a name that is no fn gets, to the byte", none.status == nowhere.status && none.text == nowhere.text);
say("with a GET", (await raw("shop", "receiveKitchen", [], {}, "GET")).status);
say("with a made-up header", (await raw("shop", "receiveKitchen", [], { "x-mote-peer": "v1;t=" + Date.now() + ";n=00;u=;s=" + "0".repeat(64) })).status);
say("too much sent to it says no more", (await raw("shop", "receiveKitchen", new Uint8Array(300000))).status + " (a fn a page may call: " + (await raw("shop", "hello", new Uint8Array(300000))).status + ")");
say("a fn pages may call is still there", await call("shop", "hello", ["page"]));
const line = new WebSocket("ws://localhost:5850/live");
const heard = [];
await new Promise((ok) => (line.onopen = line.onclose = ok));
line.onmessage = (m) => heard.push(m.data);
line.send(JSON.stringify({ t: "sub", id: 1, n: "receiveKitchen", a: [{ id: "x", owner: "eve", cabinets: [{ name: "B1", width: 1 }] }] }));
line.send(JSON.stringify({ t: "sub", id: 2, n: "tick", a: [] }));
for (let i = 0; i < 40 && heard.length < 2; i++) await sleep(25);
say("over the open line", heard);
line.close();

console.log("-- someone who has seen a signed request, or has another secret");
// A request signed as the runtime signs one (runtime/server/peer.mote says how).
const signed = (key, fn, body, { when = Date.now(), nonce = createHash("sha256").update(String(Math.random())).digest("hex").slice(0, 16), user = "", path = "/rpc/" + fn } = {}) => {
  const lines = ["v1", "POST", path, String(when), nonce, user, "", createHash("sha256").update(body).digest("hex")];
  const s = createHmac("sha256", key).update(lines.join("\n")).digest("hex");
  return { "content-type": "application/json", "x-mote-peer": `v1;t=${when};n=${nonce};u=${encodeURIComponent(user)};s=${s}` };
};
const kitchen = JSON.stringify([{ id: "k9", owner: "eve", cabinets: [{ name: "B1", width: 450 }] }]);
const good = signed(secret, "receiveKitchen", kitchen);
const first = await raw("shop", "receiveKitchen", kitchen, good);
say("signed with the secret, as the runtime signs", `${first.status} ${first.text}`);
say("the same request sent again", (await raw("shop", "receiveKitchen", kitchen, good)).status);
say("signed six minutes ago", (await raw("shop", "receiveKitchen", kitchen, signed(secret, "receiveKitchen", kitchen, { when: Date.now() - 360000 }))).status);
say("signed six minutes ahead", (await raw("shop", "receiveKitchen", kitchen, signed(secret, "receiveKitchen", kitchen, { when: Date.now() + 360000 }))).status);
say("the body changed after signing", (await raw("shop", "receiveKitchen", kitchen.replace("450", "9450"), signed(secret, "receiveKitchen", kitchen))).status);
say("signed for another fn", (await raw("shop", "receiveKitchen", kitchen, signed(secret, "weigh", kitchen))).status);
say("who it is for changed after signing", (await raw("shop", "whoAmI", "[]", { ...signed(secret, "whoAmI", "[]"), "x-mote-peer": signed(secret, "whoAmI", "[]")["x-mote-peer"].replace(";u=;", ";u=someone;") })).status);
say("signed with another secret", (await raw("shop", "receiveKitchen", kitchen, signed("another secret, as long as it likes", "receiveKitchen", kitchen))).status);
say("signed with the secret, the arguments wrong", `${(await raw("shop", "receiveKitchen", "[{\"id\":7}]", signed(secret, "receiveKitchen", "[{\"id\":7}]"))).text}`);
say("a planner with another secret", await call("stranger", "send", ["k1", 2]));

console.log("-- changing the secret: the shop is given `new,old`");
say("the planner that still has the old one", await call("planner", "counted", [at.rotated]));
say("the planner that has the new one", await call("stranger", "counted", [at.rotated]));
say("and neither", (await raw("rotated", "count", "[]", signed("a third secret, just as long", "count", "[]"))).status);

console.log("-- what is built");
const files = (dir, under = "") => readdirSync(dir + under, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(dir, `${under}/${e.name}`) : [`${under}/${e.name}`]));
for (const [name, dir] of [["the shop", shopDir], ["the planner", plannerDir]]) {
  const served = files(dir).filter((f) => !f.startsWith("/server/") && !f.startsWith("/data/"));
  const all = served.map((f) => readFileSync(dir + f, "latin1")).join("\n");
  const peerFns = ["receiveKitchen", "drawing", "weigh", "whoAmI", "crash", "odd", "slow"];
  say(`${name}: what a browser can be sent names a fn between back ends`, peerFns.filter((f) => new RegExp(`\\b${f}\\b`).test(all)));
  say(`${name}: the secret is in what was built, the back end included`, files(dir).some((f) => readFileSync(dir + f, "latin1").includes(secret)));
}
say("the page of the shop still has its own call", readFileSync(shopDir + "/index.html", "utf8").includes('RPC("hello"'));
