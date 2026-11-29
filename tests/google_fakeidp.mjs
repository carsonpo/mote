// A pretend OpenID provider, for the runs of extensions/google (tests/all.sh real_google_signin,
// real_google_hostile): nothing in those runs reaches the network.
//
//   node tests/google_fakeidp.mjs <port> <client id> <client secret>
//
// It has what a provider has: an authorization endpoint (which approves at once, as
// whoever the run said is "signed in to Google", and sends the browser back with a code
// and the state), a token endpoint (which checks the client's id and secret, the redirect
// address, the PKCE verifier against the challenge, and that a code is used once), its
// keys (a JWKS; an RS256 key made when it starts), and a discovery document. Node's own
// modules and nothing else.
//
// For extensions/oauth's runs (tests/all.sh real_oauth_flows) it is also: a refresh token for a
// sign-in that asked for `access_type=offline`, turned over at each use (an old one is
// `invalid_grant`), revocation (/revoke, RFC 7009), a GitHub (under /gh: no id token, the
// person and their addresses from its API, which take the access token), and a Microsoft
// under /ms/<tenant> whose tokens say the tenant (`tid`) and an issuer with it in it.
//
// The run tells it what to do at POST /__idp, with a JSON body holding any of:
//   who     {sub, email, email_verified, name, picture, hd}: who approves from now on
//   deny    "access_denied": the authorization endpoint sends that error back instead
//   bad     how the next id tokens are wrong: "aud" "iss" "expired" "nonce" "kid" (signed
//           with a key that is not among the published ones) "none" (alg none) "hs256"
//           (an HMAC with the public key as its secret) "azp" "nosub"; "" for right again
//   rotate  true: a new key under a new name replaces the published one
//   tokenStatus  503: the token endpoint answers that
//   expires  how many seconds the access tokens it gives are good for (3600 unset)
// and answers {seen: [...]}: what was asked of it, for the run to look at (the codes and
// secrets it was sent are what the back end's log must not have).
import http from "node:http";
import crypto from "node:crypto";

const [port, clientId, clientSecret] = process.argv.slice(2);
const issuer = `http://localhost:${port}`;
const b64 = (data) => Buffer.from(data).toString("base64url");

let keyCount = 0;
const makeKey = () => {
  const pair = crypto.generateKeyPairSync("rsa", { modulusLength: 2048 });
  keyCount += 1;
  return { kid: `key-${keyCount}`, pair, jwk: { ...pair.publicKey.export({ format: "jwk" }), kid: `key-${keyCount}`, alg: "RS256", use: "sig" } };
};
let key = makeKey();
const stray = makeKey();
stray.kid = "key-nobody-published";

// The tests' people are of a Workspace domain (hd), example.com: Google is the mail service
// of their addresses, as it is of gmail.com ones, without a real domain in the tests.
let who = { sub: "g-1001", email: "ada@example.com", email_verified: true, hd: "example.com", name: "Ada Lovelace", picture: "https://pictures.test/ada.png" };
let deny = "";
let bad = "";
let tokenStatus = 0;
let expires = 3600;
// Refresh tokens: what each is good for, and whether it was spent (turned over) or revoked.
const refreshes = new Map();
const accesses = new Map();
const makeAccess = (who) => { const t = "access-" + crypto.randomBytes(12).toString("hex"); accesses.set(t, who); return t; };
const makeRefresh = (grant) => { const t = "refresh-" + crypto.randomBytes(12).toString("hex"); refreshes.set(t, { ...grant, spent: false }); return t; };
const codes = new Map();
const seen = [];

const sign = (header, payload, how) => {
  const signed = b64(JSON.stringify(header)) + "." + b64(JSON.stringify(payload));
  if (how === "none") return signed + ".";
  if (how === "hs256") return signed + "." + crypto.createHmac("sha256", key.pair.publicKey.export({ type: "spki", format: "pem" })).update(signed).digest("base64url");
  const by = how === "kid" ? stray : key;
  return signed + "." + crypto.sign("sha256", Buffer.from(signed), by.pair.privateKey).toString("base64url");
};

const idToken = (grant) => {
  const now = Math.floor(Date.now() / 1000);
  const payload = { iss: issuer, aud: clientId, azp: clientId, iat: now, exp: now + 3600, nonce: grant.nonce, ...grant.who };
  let header = { alg: "RS256", typ: "JWT", kid: key.kid };
  if (bad === "aud") { payload.aud = "another-client"; delete payload.azp; }
  if (bad === "azp") { payload.aud = [clientId, "another-client"]; payload.azp = "another-client"; }
  if (bad === "iss") payload.iss = "https://accounts.evil.test";
  if (bad === "expired") { payload.iat = now - 7200; payload.exp = now - 3600; }
  if (bad === "nonce") payload.nonce = "0".repeat(48);
  if (bad === "nosub") delete payload.sub;
  if (bad === "kid") header.kid = stray.kid;
  if (bad === "none") header = { alg: "none", typ: "JWT" };
  if (bad === "hs256") header = { alg: "HS256", typ: "JWT", kid: key.kid };
  return sign(header, payload, bad);
};

const body = (req) => new Promise((done) => {
  let text = "";
  req.on("data", (chunk) => (text += chunk));
  req.on("end", () => done(text));
});
const json = (res, status, value, headers = {}) => {
  res.writeHead(status, { "content-type": "application/json", ...headers });
  res.end(JSON.stringify(value));
};

http.createServer(async (req, res) => {
  const url = new URL(req.url, issuer);
  if (url.pathname === "/__idp") {
    const said = JSON.parse((await body(req)) || "{}");
    if (said.who) who = said.who;
    if (said.deny !== undefined) deny = said.deny;
    if (said.bad !== undefined) bad = said.bad;
    if (said.tokenStatus !== undefined) tokenStatus = said.tokenStatus;
    if (said.expires !== undefined) expires = said.expires;
    if (said.rotate) key = makeKey();
    if (said.clear) seen.length = 0;
    return json(res, 200, { seen, kid: key.kid });
  }
  if (url.pathname === "/.well-known/openid-configuration") {
    seen.push({ what: "discovery" });
    return json(res, 200, { issuer, authorization_endpoint: issuer + "/authorize", token_endpoint: issuer + "/token", jwks_uri: issuer + "/keys" });
  }
  if (url.pathname === "/keys") {
    seen.push({ what: "keys" });
    return json(res, 200, { keys: [key.jwk] }, { "cache-control": "public, max-age=600" });
  }
  if (url.pathname === "/authorize") {
    const q = Object.fromEntries(url.searchParams);
    seen.push({ what: "authorize", query: q });
    const back = new URL(q.redirect_uri ?? "http://localhost/");
    back.searchParams.set("state", q.state ?? "");
    const wrong = q.client_id !== clientId ? "unauthorized_client" : q.response_type !== "code" ? "unsupported_response_type" : q.code_challenge_method !== "S256" || !q.code_challenge ? "invalid_request" : deny;
    if (wrong) back.searchParams.set("error", wrong);
    else {
      const code = "code-" + crypto.randomBytes(12).toString("hex");
      codes.set(code, { redirect: q.redirect_uri, challenge: q.code_challenge, nonce: q.nonce, who: { ...who }, used: false, offline: q.access_type === "offline" });
      back.searchParams.set("code", code);
    }
    res.writeHead(302, { location: back.href });
    return res.end();
  }
  // GitHub's shape: its authorize and token addresses under /gh/login/oauth, its API under /gh/api.
  if (url.pathname === "/gh/login/oauth/authorize") {
    const q = Object.fromEntries(url.searchParams);
    seen.push({ what: "gh authorize", query: q });
    const back = new URL(q.redirect_uri ?? "http://localhost/");
    back.searchParams.set("state", q.state ?? "");
    const code = "code-" + crypto.randomBytes(12).toString("hex");
    codes.set(code, { redirect: q.redirect_uri, challenge: q.code_challenge, who: { ...who }, used: false, gh: true });
    back.searchParams.set("code", code);
    res.writeHead(302, { location: back.href });
    return res.end();
  }
  if (url.pathname === "/gh/login/oauth/access_token" && req.method === "POST") {
    const form = Object.fromEntries(new URLSearchParams(await body(req)));
    const grant = codes.get(form.code);
    seen.push({ what: "gh token", accept: req.headers.accept, form });
    // (GitHub answers 200 with an error in the body.)
    if (form.client_id !== clientId || form.client_secret !== clientSecret) return json(res, 200, { error: "incorrect_client_credentials" });
    if (!grant || grant.used) return json(res, 200, { error: "bad_verification_code" });
    grant.used = true;
    if (grant.challenge && crypto.createHash("sha256").update(form.code_verifier ?? "").digest("base64url") !== grant.challenge) return json(res, 200, { error: "bad_verification_code" });
    return json(res, 200, { access_token: makeAccess(grant.who), token_type: "bearer", scope: "read:user,user:email" });
  }
  if (url.pathname === "/gh/api/user" || url.pathname === "/gh/api/user/emails") {
    const person = accesses.get((req.headers.authorization ?? "").replace(/^Bearer /, ""));
    seen.push({ what: "gh api", path: url.pathname });
    if (!person) return json(res, 401, { message: "Bad credentials" });
    if (url.pathname.endsWith("/emails")) return json(res, 200, [{ email: "old-" + person.email, primary: false, verified: true }, { email: person.email, primary: true, verified: person.email_verified !== false }]);
    return json(res, 200, { id: Number(String(person.sub).replace(/\D/g, "")) || 1, login: person.name ?? "someone", name: person.name, avatar_url: "https://avatars.test/" + person.sub });
  }
  // Microsoft's shape: /ms/<tenant>/oauth2/v2.0/…, keys under /ms/<tenant>/discovery/v2.0/keys.
  const ms = /^\/ms\/([^/]+)\/(oauth2\/v2\.0\/authorize|oauth2\/v2\.0\/token|discovery\/v2\.0\/keys)$/.exec(url.pathname);
  if (ms && ms[2] === "discovery/v2.0/keys") return json(res, 200, { keys: [key.jwk] });
  if (ms && ms[2].endsWith("authorize")) {
    const q = Object.fromEntries(url.searchParams);
    const back = new URL(q.redirect_uri ?? "http://localhost/");
    back.searchParams.set("state", q.state ?? "");
    const code = "code-" + crypto.randomBytes(12).toString("hex");
    codes.set(code, { redirect: q.redirect_uri, challenge: q.code_challenge, nonce: q.nonce, who: { ...who }, used: false });
    back.searchParams.set("code", code);
    res.writeHead(302, { location: back.href });
    return res.end();
  }
  if (ms && req.method === "POST") {
    const form = Object.fromEntries(new URLSearchParams(await body(req)));
    const grant = codes.get(form.code);
    seen.push({ what: "ms token", form });
    if (!grant || grant.used || form.client_secret !== clientSecret) return json(res, 400, { error: "invalid_grant" });
    grant.used = true;
    const now = Math.floor(Date.now() / 1000);
    const tid = grant.who.tid ?? "11111111-1111-1111-1111-111111111111";
    // (`bad: "tid"`: the token says one tenant in `tid` and another in its issuer.)
    const issTenant = bad === "tid" ? "22222222-2222-2222-2222-222222222222" : tid;
    const payload = { iss: `${issuer}/ms/${issTenant}/v2.0`, aud: clientId, iat: now, exp: now + 3600, nonce: grant.nonce, ...grant.who, tid };
    delete payload.email_verified;
    return json(res, 200, { access_token: makeAccess(grant.who), token_type: "Bearer", expires_in: expires, id_token: sign({ alg: "RS256", typ: "JWT", kid: key.kid }, payload, "") });
  }
  if (url.pathname === "/revoke" && req.method === "POST") {
    const form = Object.fromEntries(new URLSearchParams(await body(req)));
    const r = refreshes.get(form.token);
    seen.push({ what: "revoke", hint: form.token_type_hint, known: !!r });
    if (form.client_id !== clientId || form.client_secret !== clientSecret) return json(res, 401, { error: "invalid_client" });
    if (r) r.revoked = true;
    return json(res, 200, {});
  }
  if (url.pathname === "/token" && req.method === "POST") {
    const form = Object.fromEntries(new URLSearchParams(await body(req)));
    if (form.grant_type === "refresh_token") {
      const r = refreshes.get(form.refresh_token);
      const said = { what: "refresh", did: "" };
      seen.push(said);
      if (form.client_id !== clientId || form.client_secret !== clientSecret) { said.did = "invalid_client"; return json(res, 401, { error: "invalid_client" }); }
      if (!r || r.spent || r.revoked) { said.did = r ? (r.revoked ? "revoked" : "spent: turned over already") : "unknown"; return json(res, 400, { error: "invalid_grant" }); }
      r.spent = true;
      said.did = "turned over";
      return json(res, 200, { access_token: makeAccess(r.who), token_type: "Bearer", expires_in: expires, refresh_token: makeRefresh(r), scope: "openid email profile" });
    }
    const grant = codes.get(form.code);
    const said = { what: "token", type: req.headers["content-type"], form, did: "" };
    seen.push(said);
    const no = (error) => { said.did = error; return json(res, 400, { error }); };
    if (tokenStatus) { said.did = "status " + tokenStatus; return json(res, tokenStatus, { error: "temporarily_unavailable" }); }
    if (form.client_id !== clientId || form.client_secret !== clientSecret) { said.did = "invalid_client"; return json(res, 401, { error: "invalid_client" }); }
    if (form.grant_type !== "authorization_code" || !grant) return no("invalid_grant: no such code");
    if (grant.used) return no("invalid_grant: the code was used");
    grant.used = true;
    if (form.redirect_uri !== grant.redirect) return no("invalid_grant: another redirect address");
    if (crypto.createHash("sha256").update(form.code_verifier ?? "").digest("base64url") !== grant.challenge) return no("invalid_grant: the verifier is not the challenge's");
    said.did = "granted";
    const answer = { access_token: makeAccess(grant.who), token_type: "Bearer", expires_in: expires, scope: "openid email profile", id_token: idToken(grant) };
    if (grant.offline) answer.refresh_token = makeRefresh(grant);
    return json(res, 200, answer);
  }
  res.writeHead(404);
  res.end("not found");
}).listen(+port, () => console.log("idp at " + issuer));
