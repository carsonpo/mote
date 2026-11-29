// `api Harbor from "./harbor.json"` against a stand-in Harbor (tests/all.sh real_openapi): this
// file is both. It serves Harbor on one port, keeping what it was sent; the shop of
// tests/openapi/app.mote is on another, its HARBOR_API pointed here. Each step calls one of the
// shop's /t/ routes (one operation each) and prints what came of it and what Harbor was sent.
//
//   node tests/openapi.mjs <shop's port> <stand-in's port>
import http from "node:http";

const [shopPort, standinPort] = process.argv.slice(2);
const shop = `http://localhost:${shopPort}`;
const say = (...xs) => console.log(...xs);
const sent = [];
const boat = (id, name) => ({ id, name, kind: "sail", berths: 4, tags: ["red sails"], length_m: null, "home-port": "Hull" });
let harborAsked = 0;

const standin = http.createServer((req, res) => {
  const chunks = [];
  req.on("data", (c) => chunks.push(c));
  req.on("end", () => {
    const body = Buffer.concat(chunks);
    const url = new URL(req.url, "http://x");
    sent.push({ method: req.method, path: url.pathname, query: url.search, headers: req.headers, body });
    const answer = (status, json, headers = {}) => {
      res.writeHead(status, { "content-type": "application/json", ...headers });
      res.end(json === undefined ? "" : JSON.stringify(json));
    };
    const p = url.pathname.replace(/^\/v1/, "");
    if (req.headers.authorization !== "Bearer hk_run_secret") return answer(401, { error: { code: "auth", message: "That key is not one of ours." } });
    if (req.method === "GET" && p === "/boats") return answer(200, { data: [boat("b1", "Wren"), boat("b2", "Tern")], next: null }, { "x-request-id": req.headers["x-request-id"] ?? "" });
    if (req.method === "GET" && p === "/boats/b1") return answer(200, boat("b1", "Wren"));
    if (req.method === "GET" && p.startsWith("/boats/") && !p.includes("bookings")) return answer(404, { error: { code: "missing", message: `No boat ${decodeURIComponent(p.slice(7))}.` } });
    if (req.method === "POST" && p === "/boats") return answer(201, { ...boat("b3", JSON.parse(body).name), berths: 2 });
    if (req.method === "PATCH") return answer(200, boat(decodeURIComponent(p.slice(7)), JSON.parse(body).name));
    if (req.method === "DELETE") return answer(204);
    if (p === "/boats/b1/bookings") return answer(200, [{ id: "k1", boat: "b1", from: "2026-06-01", to: "2026-06-03", status: "paid", note: null }]);
    if (p === "/boats/b1/photos") return answer(201, { url: "https://cdn.harbor.example/deck.png", bytes: body.length });
    if (p === "/bookings") return answer(409, { error: { code: "taken", message: "Those days are booked." } });
    if (p === "/bookings/k1/cancel") return answer(200, { id: "k1", boat: "b1", from: "2026-06-01", to: "2026-06-03", status: "cancelled" });
    if (p === "/search") return answer(200, { hits: [{ boat: boat("b2", "Tern"), score: 0.9 }] });
    if (p === "/harbor") {
      harborAsked += 1;
      if (harborAsked === 1) return answer(503, { error: { code: "busy", message: "Busy." } }, { "retry-after": "1" });
      return answer(200, { name: "Hull", weather: { wind: 12 }, tide: null });
    }
    if (p === "/status") {
      res.writeHead(200, { "content-type": "text/plain" });
      return res.end("calm");
    }
    answer(404, { error: { message: "no such address" } });
  });
});
await new Promise((ok) => standin.listen(+standinPort, ok));

let seen = 0;
const lately = () => {
  const out = sent.slice(seen);
  seen = sent.length;
  return out;
};
const call = async (method, path) => (await fetch(shop + path, { method })).json();
const show = (r) => `${r.method} ${r.path}${decodeURIComponent(r.query)}`;

say("-- a page of boats: the query, a header parameter, the key and the version");
let a = await call("GET", "/t/boats");
let r = lately();
say(`  ${a.data.map((b) => `${b.id} ${b.name}`).join(", ")}; next ${a.next}`);
say(`  ${show(r[0])} | x-request-id ${r[0].headers["x-request-id"]} | ${r[0].headers.authorization} | harbor-version ${r[0].headers["harbor-version"]}`);

say("-- one boat, and one Harbor has not: its words, kind missing");
a = await call("GET", "/t/boat/b1");
say(`  ${a.name}: ${a.kind}, ${a.berths} berths, tags ${a.tags.join("/")}`);
a = await call("GET", "/t/boat/b9");
say(`  ${a.failed} (${a.kind}, ${a.status})`);
lately();

say("-- made: a JSON body, the idempotency key as its header parameter");
a = await call("POST", "/t/boat");
r = lately();
say(`  ${a.id} ${a.name}; ${show(r[0])} ${r[0].headers["content-type"]} ${r[0].body} | idempotency-key ${r[0].headers["idempotency-key"]}`);

say("-- a path parameter is percent-encoded; a 204 is nothing");
a = await call("POST", "/t/rename");
r = lately();
say(`  ${a.id} is ${a.name}; ${r[0].method} ${r[0].path}`);
a = await call("POST", "/t/delete");
r = lately();
say(`  gone ${a.gone}; ${show(r[0])}`);

say("-- a list, a required query parameter and an optional one left out");
a = await call("GET", "/t/bookings");
r = lately();
say(`  ${a.map((k) => `${k.id} ${k.status}`).join(", ")}; ${show(r[0])}`);

say("-- parts: a file and a caption");
a = await call("POST", "/t/photo");
r = lately();
say(`  ${a.url} (${a.bytes} bytes sent); ${r[0].headers["content-type"].split(";")[0]}, names photo ${r[0].body.includes('name="photo"; filename="deck.png"')}, caption ${r[0].body.includes("the deck")}`);

say("-- a conflict is Harbor's own words, kind conflict; a POST is not tried again");
a = await call("POST", "/t/book");
r = lately();
say(`  ${a.failed} (${a.kind}, ${a.status}); asked ${r.length}; sent ${r[0].body}`);

say("-- a form");
a = await call("POST", "/t/cancel");
r = lately();
say(`  ${a.status}; ${r[0].headers["content-type"]} ${r[0].body}`);

say("-- an answer of shapes inside shapes; a header parameter");
a = await call("GET", "/t/search?q=tern");
r = lately();
say(`  ${a.hits.map((h) => `${h.boat.name} ${h.score}`).join(", ")}; ${show(r[0])} accept-language ${r[0].headers["accept-language"]}`);

say("-- a GET that is busy is asked again after what Retry-After says; oneOf is json");
const began = Date.now();
a = await call("GET", "/t/harbor");
r = lately();
say(`  ${a.name}, wind ${a.weather.wind}, tide ${a.tide}; asked ${r.length}; waited a second ${Date.now() - began >= 900}`);

say("-- an answer that is text");
a = await call("GET", "/t/status");
say(`  ${a.word}`);
lately();

standin.close();
