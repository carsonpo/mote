// A back end described (tests/api_described/app.mote, on 5855): what `mote build` wrote beside it,
// that none of it is served, and the back end driven through the client `--api` made.
// Run by Bun, which runs TypeScript as it is.
//
//   bun api_described.real.mjs <the built app> <the same program built a second time>
import { readFileSync, readdirSync } from "node:fs";

const [dir, again] = process.argv.slice(2);
const at = "http://localhost:5855";
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
for (let i = 0; i < 100; i++) {
  if (await fetch(at).then((r) => r.ok, () => false)) break;
  await sleep(50);
}

console.log("-- server/api.json, whole (its build's name aside)");
const text = readFileSync(`${dir}/server/api.json`, "utf8");
console.log(text.replace(/"build": "[0-9a-f]{16}"/, '"build": "<what names this build>"').trimEnd());
const api = JSON.parse(text);
say("built again from the same source, every file of the three is the same", ["api.json", "openapi.json", "client.ts"].every((f) => readFileSync(`${dir}/server/${f}`, "utf8") == readFileSync(`${again}/server/${f}`, "utf8")));

console.log("-- none of it is served");
for (const path of ["/server/api.json", "/server/openapi.json", "/server/client.ts", "/api.json", "/server/main.js", "/server/api.json.gz", "/server/client.ts.gz", "/Dockerfile", "/.env.example"]) {
  const r = await fetch(at + path);
  say(path, r.status);
}
// (A build writes a `.gz` beside the page's text files, for the back end to send: none beside these.)
say("what is in server/", readdirSync(`${dir}/server`).sort());
say("the .gz files of the build", readdirSync(dir, { recursive: true }).map(String).filter((n) => n.endsWith(".gz")).sort());
// What .env.example lists: the program's own settings, and the runtime's that this back end reads
// (it has a fn for other back ends, models and accounts; it makes no request of its own).
const example = readFileSync(`${dir}/.env.example`, "utf8");
say(".env.example names", [...example.matchAll(/^(?:# )?([A-Z][A-Z0-9_]*)=/gm)].map((m) => m[1]));
say("api.json's env is the program's own settings, and none of the runtime's", api.env);

console.log("-- server/openapi.json");
const open = JSON.parse(readFileSync(`${dir}/server/openapi.json`, "utf8"));
say("it says it is", open.openapi);
say("its paths", Object.entries(open.paths).map(([p, ops]) => `${Object.keys(ops).join("+").toUpperCase()} ${p}`));
say("the body of price", open.paths["/rpc/price"].post.requestBody.content["application/json"].schema);
say("what price gives", open.paths["/rpc/price"].post.responses["200"].content["application/json"].schema);
say("who may call mine", open.paths["/rpc/mine"].post.security);
say("who may call restock", open.paths["/rpc/restock"].post.security);
say("its schemas", Object.keys(open.components.schemas));
say("Quote", open.components.schemas.Quote);
say("the ways in", Object.entries(open.components.securitySchemes).map(([k, v]) => `${k}: ${v.in} ${v.name}`));
// (Every $ref in it leads somewhere.)
const refs = [...JSON.stringify(open).matchAll(/"\$ref":"#\/components\/schemas\/([^"]+)"/g)].map((m) => m[1]);
say("a $ref that leads nowhere", [...new Set(refs)].filter((r) => !open.components.schemas[r]));

console.log("-- server/client.ts, imported and called");
const made = await import(`${dir}/server/client.ts`);
const shop = made.client(at);
say("its calls", Object.keys(shop));
say("price, with a shape in and a shape out", await shop.price([{ sku: "a", qty: 2 }, { sku: "b", qty: 1 }]));
say("the argument that may be left out, given", (await shop.price([{ sku: "a", qty: 2 }], true)).total);
const back = await shop.backwards(new Uint8Array([1, 2, 3, 250]), 2);
say("bytes there and back", `${back.data instanceof Uint8Array} ${[...back.data]} ${back.times}`);
const failed = async (run) => {
  try {
    return await run();
  } catch (x) {
    // (`id`: the call's id, which the client made and the back end's log has the call under.)
    return `${x.name} ${x instanceof made.MoteError} status ${x.status}, why ${JSON.stringify(x.why)}, call ${x.call}, kind ${x.kind}, id ${/^[0-9a-f]{24}$/.test(x.id) ? "<24 hex>" : JSON.stringify(x.id)}`;
  }
};
say("what the program refuses", await failed(() => shop.refuse("no")));
say("for the signed in only, asked by nobody", await failed(() => shop.mine()));
say("arguments of the wrong type, sent past TypeScript", await failed(() => shop.price("lines")));
say("a call there is none of", await failed(() => shop.call("nothing", [])));
say("a back end that is not there", (await failed(() => made.client("http://localhost:5859").count())).replace(/why .*, call/, "why …, call"));
// A failure with a kind and data of the program's own, and an id the caller gave.
try {
  await made.client(at, { headers: { "x-mote-call": "an-id-of-my-own" } }).reserve("lamp", 5);
} catch (x) {
  say("the program's own kind, its data, and the id the caller gave", `${x.status} ${x.kind} ${JSON.stringify(x.data)} ${x.id}`);
}
say("the back end's log has that call under that id", readFileSync(`${dir}/../api_described.out`, "utf8").split("\n").filter((l) => l.includes('"id":"an-id-of-my-own"')).map((l) => { const j = JSON.parse(l); return `${j.msg} ${j.call} ${j.status}`; }));
say("signing up, by name", (await shop.call("auth.signUp", ["ada@api.test", "correct horse"])).email);
say("a model's own call, by name", (await shop.call("Order.add", [{ sku: "walnut", qty: 3 }])).sku);
say("mine, now that the client holds a session", (await shop.mine()).map((o) => `${o.sku} x${o.qty}, cost ${o.cost}`));
say("count", await shop.count());
say("another client of the same back end is nobody", await failed(() => made.client(at).mine()));
say("headers given to every call", await failed(() => made.client(at, { headers: { cookie: "mote_sid=" + "0".repeat(64) } }).mine()));
say("the fn for back ends only, by name", await failed(() => shop.call("restock", ["walnut", 1])));
say("and among the client's own", "restock" in shop);
