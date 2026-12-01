// HEAD and other origins at a route (tests/all.sh real_routes_head): tests/routes_head/app.mote,
// asked by plain fetch.
//
//   node tests/routes_head.mjs <port>
const [port] = process.argv.slice(2);
const at = (path) => `http://localhost:${port}${path}`;
const say = (...xs) => console.log(...xs);
const pick = (r, names) => names.map((n) => `${n}: ${r.headers.get(n)}`).join("; ");
const size = async (r) => (await r.arrayBuffer()).byteLength;
const same = (a, b, names) => names.every((n) => a.headers.get(n) == b.headers.get(n));
const HEADS = ["content-type", "content-length", "cache-control", "x-content-type-options"];

say("-- a GET route asked with HEAD: its status, its headers, no body");
for (const [path, more] of [["/h/text", ["x-kind"]], ["/h/json", []], ["/h/none", []], ["/h/file", ["accept-ranges", "etag"]], ["/h/passed", ["x-passed"]]]) {
  const g = await fetch(at(path));
  const gsize = await size(g);
  const h = await fetch(at(path), { method: "HEAD" });
  say(`  ${path}: GET ${g.status} (${gsize} bytes), HEAD ${h.status}; ${pick(h, ["content-type", "content-length", "cache-control", ...more.filter((n) => n != "etag")])}; body ${await size(h)} bytes; the headers the GET had: ${same(g, h, [...HEADS.filter((n) => n != "content-length" || path != "/h/passed"), ...more])}`);
}
for (const path of ["/h/events", "/h/pieces"]) {
  const h = await fetch(at(path), { method: "HEAD" });
  say(`  ${path}: HEAD ${h.status}; ${pick(h, ["content-type", "cache-control"])}; body ${await size(h)} bytes`);
}
let r = await fetch(at("/h/file"), { method: "HEAD", headers: { range: "bytes=0-4" } });
say(`  /h/file with a range: HEAD ${r.status}; ${pick(r, ["content-range", "content-length"])}; body ${await size(r)} bytes`);
r = await fetch(at("/h/said"), { method: "HEAD" });
say(`  a route that fails: HEAD ${r.status}; body ${await size(r)} bytes`);
r = await fetch(at("/h/fault"), { method: "HEAD" });
say(`  a route that breaks: HEAD ${r.status}; body ${await size(r)} bytes`);
r = await fetch(at("/h/closed"), { method: "HEAD" });
say(`  a route for the signed in: HEAD ${r.status}; body ${await size(r)} bytes`);
r = await fetch(at("/h/own"), { method: "HEAD" });
say(`  a HEAD route of its own: ${r.status}; ${pick(r, ["x-own", "content-length"])}; and its GET: ${await (await fetch(at("/h/own"))).text()}`);
r = await fetch(at("/h/post"), { method: "HEAD" });
say(`  a path with no GET: HEAD ${r.status}; ${pick(r, ["allow", "cache-control"])}`);
r = await fetch(at("/h/text"), { method: "POST" });
say(`  a POST where only GET is: ${r.status}; ${pick(r, ["allow"])}`);
await new Promise((ok) => setTimeout(ok, 300));
say(`  what the routes saw: ${JSON.stringify(await (await fetch(at("/t/seen"))).json())}`);

say("-- a page and a file asked with HEAD");
for (const path of ["/", "/sw.js", "/none.txt"]) {
  r = await fetch(at(path), { method: "HEAD" });
  say(`  ${path}: ${r.status}; ${pick(r, ["content-type", "cache-control"])}; a length said: ${r.headers.get("content-length") != null}; body ${await size(r)} bytes`);
}

say("-- cors=");
const CORS = ["access-control-allow-origin", "access-control-allow-credentials", "access-control-expose-headers", "vary"];
const from = (path, origin, init = {}) => fetch(at(path), { ...init, headers: { ...(origin ? { Origin: origin } : {}), ...(init.headers ?? {}) } });
for (const [path, origin] of [["/c/any", "https://whoever.example"], ["/c/any", ""], ["/c/one", "https://app.example"], ["/c/one", "HTTPS://APP.example"], ["/c/one", "https://app.example:8443"], ["/c/one", "http://app.example"], ["/c/one", "null"], ["/c/listed", "https://b.example"], ["/c/listed", "https://c.example"], ["/h/text", "https://app.example"]]) {
  r = await from(path, origin);
  say(`  GET ${path} from ${origin || "no origin"}: ${r.status}; ${pick(r, CORS)}`);
}
r = await from("/c/full", "https://app.example", { method: "POST" });
say(`  POST /c/full: ${r.status}; ${pick(r, CORS)}`);
r = await from("/c/one", "https://other.example", { method: "PUT" });
say(`  PUT /c/one from the PUT's second origin: ${r.status}; ${pick(r, ["access-control-allow-origin"])}`);
r = await from("/c/one", "https://other.example");
say(`  GET /c/one from it: ${r.status}; ${pick(r, ["access-control-allow-origin"])}`);
r = await from("/c/one", "https://app.example", { method: "DELETE" });
say(`  DELETE /c/one, which says no cors: ${r.status}; ${pick(r, ["access-control-allow-origin", "vary"])}`);
r = await from("/c/one", "https://app.example", { method: "HEAD" });
say(`  HEAD /c/one: ${r.status}; ${pick(r, ["access-control-allow-origin"])}`);

say("-- the preflight");
const PRE = ["access-control-allow-origin", "access-control-allow-methods", "access-control-allow-headers", "access-control-max-age", "access-control-allow-credentials", "access-control-expose-headers", "vary", "cache-control"];
const pre = (path, origin, method, asks) => fetch(at(path), { method: "OPTIONS", headers: { Origin: origin, ...(method ? { "Access-Control-Request-Method": method } : {}), ...(asks ? { "Access-Control-Request-Headers": asks } : {}) } });
for (const [path, origin, method, asks] of [
  ["/c/any", "https://whoever.example", "GET", "x-anything, content-type"],
  ["/c/any", "https://whoever.example", "GET", ""],
  ["/c/one", "https://app.example", "PUT", "content-type"],
  ["/c/one", "https://other.example", "GET", ""],
  ["/c/one", "https://app.example", "DELETE", ""],
  ["/c/one", "https://app.example", "", ""],
  ["/c/full", "https://app.example", "POST", "x-key, x-more"],
  ["/c/me-too", "https://app.example", "GET", ""],
  ["/c/mine", "https://app.example", "GET", ""],
  ["/h/text", "https://app.example", "GET", ""],
  ["/c/limited", "https://app.example", "GET", ""],
]) {
  r = await pre(path, origin, method, asks);
  say(`  ${path} from ${origin} for ${method || "no method"}${asks ? ` with ${asks}` : ""}: ${r.status}; ${pick(r, PRE.filter((n) => r.headers.get(n) != null))}${r.headers.get("x-mine") ? "; x-mine: yes" : ""}; body ${await size(r)} bytes`);
}
for (let i = 0; i < 3; i++) await pre("/c/limited", "https://app.example", "GET", "");
say(`  preflights are not counted by a limit: ${(await from("/c/limited", "https://app.example")).status} ${(await from("/c/limited", "https://app.example")).status} ${await (async () => { const l = await from("/c/limited", "https://app.example"); return `${l.status}; ${pick(l, ["access-control-allow-origin", "retry-after"].filter((n) => n != "retry-after"))}`; })()}`);

say("-- the session's cookie, from another origin");
const rpc = (name, args, headers = {}) => fetch(at(`/rpc/${name}`), { method: "POST", body: JSON.stringify(args), headers: { "content-type": "application/json", ...headers } });
r = await rpc("auth.signUp", ["ada@example.com", "correct horse battery"]);
const cookie = (r.headers.get("set-cookie") ?? "").split(";")[0];
say(`  signed up: ${r.status}; a cookie: ${cookie.startsWith("mote_sid=")}`);
const me = async (path, origin) => {
  const a = await from(path, origin, { headers: { cookie } });
  return `${a.status} ${JSON.stringify(await a.json())}; ${pick(a, ["access-control-allow-origin", "access-control-allow-credentials"])}`;
};
say(`  /c/me with no origin: ${await me("/c/me", "")}`);
say(`  /c/me from the back end's own origin: ${await me("/c/me", `http://localhost:${port}`)}`);
say(`  /c/me from the origin its cors= names: ${await me("/c/me", "https://app.example")}`);
say(`  /c/me from another: ${await me("/c/me", "https://evil.example")}`);
say(`  /c/me-too (credentials) from the origin it names: ${await me("/c/me-too", "https://app.example")}`);
say(`  /c/me-too from another: ${await me("/c/me-too", "https://evil.example")}`);
r = await from("/c/members", "https://app.example", { headers: { cookie } });
say(`  a route for the signed in, from the origin it names: ${r.status}; ${pick(r, ["access-control-allow-origin"])}`);
r = await rpc("hello", [], { cookie, origin: "https://app.example" });
say(`  a call of a server fn from there: ${r.status} (cors= is a route's, and a call stays the app's own pages')`);
