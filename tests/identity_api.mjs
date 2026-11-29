// tests/identity/api/app.mote over HTTP: API keys and tokens at a route and at server fns,
// and everything that is not a key or a token of this back end refused.
//   node tests/identity_api.mjs <port>
import crypto from "node:crypto";
const base = `http://localhost:${process.argv[2]}`;
const out = [];
const say = (what, got) => out.push(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
let cookie = "";
const rpc = async (name, args, bearer, withCookie = true) => {
  const headers = { "content-type": "application/json", origin: base };
  if (bearer) headers.authorization = `Bearer ${bearer}`;
  if (withCookie && cookie) headers.cookie = cookie;
  const r = await fetch(`${base}/rpc/${name}`, { method: "POST", headers, body: JSON.stringify(args) });
  const set = r.headers.get("set-cookie");
  if (set && withCookie) cookie = set.split(";")[0];
  const j = await r.json().catch(() => null);
  return r.ok ? j.v : `${r.status} ${j?.e}`;
};
const get = async (path, bearer, extra = {}) => {
  const r = await fetch(base + path, { headers: { ...(bearer ? { authorization: `Bearer ${bearer}` } : {}), ...extra } });
  const t = await r.text();
  return `${r.status} ${t}`;
};
const b64u = (x) => Buffer.from(x).toString("base64url");

await rpc("auth.signUp", ["ada@shop.test", "a password of ada's"]);
say("signed in", await rpc("mine", []));
await rpc("placeOrder", ["a door"]);
const made = await rpc("jwtKeyMake", ["CI", ["orders:read"], 0]);
say("a key, as it is shown once", `${made.key.slice(0, 3)}…, ${made.key.length} characters, its prefix in it: ${made.key.includes(made.prefix)}`);
const listed = await rpc("jwtKeys", []);
say("listed", `${listed.length} key, ${listed[0].name}, ${JSON.stringify(listed[0].scopes)}, the secret nowhere in it: ${!JSON.stringify(listed).includes(made.key)}`);
say("a scope the program does not give", await rpc("jwtKeyMake", ["x", ["admin"], 0]));

out.push("-- the key");
say("GET /api/orders with the key", await get("/api/orders", made.key));
say("the same without it", await get("/api/orders"));
say("a key's write without the scope", await rpc("placeOrder", ["a window"], made.key, false));
say("apiOnly with the key", await rpc("apiOnly", [], made.key, false));
say("apiOnly by the session", await rpc("apiOnly", []));
say("a call of the page's, with the key and no session: nobody", await rpc("mine", [], made.key, false));
say("the session at the API route (its person has every scope)", await get("/api/orders", null, { cookie }));
out.push("-- what is not a key");
const wrong = made.key.slice(0, -4) + (made.key.endsWith("0000") ? "1111" : "0000");
say("the key with its secret changed", await get("/api/orders", wrong));
say("a key of the right shape that nobody made", await get("/api/orders", `mk_${"a".repeat(12)}_${"b".repeat(64)}`));
say("not a bearer at all", await get("/api/orders", null, { authorization: `Basic ${b64u("ada:pw")}` }));

out.push("-- tokens");
const tok = await (await fetch(`${base}/api/token`, { method: "POST", headers: { authorization: `Bearer ${made.key}`, "content-type": "application/json" }, body: JSON.stringify({ scopes: ["orders:read", "orders:write"] }) })).json();
say("a token for the key (asked for a scope the key has not)", `${tok.expires} seconds, scopes ${JSON.stringify(tok.scopes)}`);
say("GET /api/orders with the token", await get("/api/orders", tok.token));
say("a token for a token: refused", await (await fetch(`${base}/api/token`, { method: "POST", headers: { authorization: `Bearer ${tok.token}` } })).text());
const [h, p, s] = tok.token.split(".");
const header = JSON.parse(Buffer.from(h, "base64url"));
const claims = JSON.parse(Buffer.from(p, "base64url"));
say("the token says", `alg ${header.alg}, kid ${header.kid == undefined ? "none" : "given"}, iss ${claims.iss}, aud ${claims.aud}, scope "${claims.scope}", ${claims.exp - claims.iat} seconds`);
const jwks = JSON.parse((await get("/.well-known/jwks.json")).slice(4));
say("/.well-known/jwks.json", `${jwks.keys.length} key, ${jwks.keys[0].kty} ${jwks.keys[0].crv}, its kid the token's: ${jwks.keys[0].kid == header.kid}, no private part: ${jwks.keys[0].d == undefined}`);
// Its signature checks with the published key, as anyone else would check it.
const pub = crypto.createPublicKey({ key: jwks.keys[0], format: "jwk" });
say("checked by Node with the published key", crypto.verify("sha256", Buffer.from(`${h}.${p}`), { key: pub, dsaEncoding: "ieee-p1363" }, Buffer.from(s, "base64url")));
out.push("-- tokens made to be refused");
const forge = (hd, cl, sig = "") => `${b64u(JSON.stringify(hd))}.${b64u(JSON.stringify(cl))}.${sig}`;
say("alg none", await get("/api/orders", forge({ alg: "none" }, claims)));
const pem = pub.export({ type: "spki", format: "pem" });
const hsInput = `${b64u(JSON.stringify({ alg: "HS256", kid: header.kid }))}.${p}`;
say("HS256 with the public key as its secret", await get("/api/orders", `${hsInput}.${crypto.createHmac("sha256", pem).update(hsInput).digest("base64url")}`));
say("its claims changed (another person)", await get("/api/orders", `${h}.${b64u(JSON.stringify({ ...claims, sub: "someone-else" }))}.${s}`));
const stranger = crypto.generateKeyPairSync("ec", { namedCurve: "P-256" });
const signWith = (key, cl, hd = header) => { const i = `${b64u(JSON.stringify(hd))}.${b64u(JSON.stringify(cl))}`; return `${i}.${crypto.sign("sha256", Buffer.from(i), { key, dsaEncoding: "ieee-p1363" }).toString("base64url")}`; };
say("signed by a key that is not this back end's", await get("/api/orders", signWith(stranger.privateKey, claims)));
say("the same, under its own kid", await get("/api/orders", signWith(stranger.privateKey, claims, { alg: "ES256", kid: "mine" })));
out.push("-- keys turned over");
const kid2 = await rpc("rotate", []);
const after = JSON.parse((await get("/.well-known/jwks.json")).slice(4));
say("after rotateKeys", `${after.keys.length} keys published, the new first: ${after.keys[0].kid == kid2}`);
say("a token signed before it, still taken", (await get("/api/orders", tok.token)).slice(0, 3));
out.push("-- taken back");
say("revoked", await rpc("jwtKeyRevoke", [made.id]));
say("the key, after", await get("/api/orders", made.key));
console.log(out.join("\n"));
