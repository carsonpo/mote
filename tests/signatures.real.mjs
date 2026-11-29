// tests/signatures/app.mote: `crypto.sign`, `crypto.verify`, `crypto.jwt.read` and `crypto.jwt.verify`,
// with keys made here, two published examples, and tokens made to be refused.
// (bun tests/signatures.real.mjs <port>)
const base = `http://localhost:${process.argv[2]}`;
const out = [];
const say = (what, got) => out.push(`${what}: ${got}`);
const call = async (name, args) => {
  const r = await fetch(`${base}/rpc/${name}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(args) });
  const j = await r.json().catch(() => null);
  return r.ok ? j.v : `${r.status} ${j?.e}`;
};
const hex = (b) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
const b64u = (b) => Buffer.from(b).toString("base64url");
const pem = (label, der) => `-----BEGIN ${label}-----\n${Buffer.from(der).toString("base64").match(/.{1,64}/g).join("\n")}\n-----END ${label}-----\n`;
const kinds = {
  RS256: [{ name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" }, { name: "RSASSA-PKCS1-v1_5" }],
  ES256: [{ name: "ECDSA", namedCurve: "P-256" }, { name: "ECDSA", hash: "SHA-256" }],
  EdDSA: [{ name: "Ed25519" }, { name: "Ed25519" }],
};
const keys = {};
for (const alg of Object.keys(kinds)) {
  const pair = await crypto.subtle.generateKey(kinds[alg][0], true, ["sign", "verify"]);
  keys[alg] = { pair, pub: await crypto.subtle.exportKey("jwk", pair.publicKey), priv: await crypto.subtle.exportKey("jwk", pair.privateKey) };
}
const data = "what was agreed, word for word";

out.push("-- crypto.sign and crypto.verify, each alg, keys as JWKs");
for (const alg of Object.keys(kinds)) {
  const made = await call("sign", [keys[alg].priv, data, alg]);
  const theirs = await crypto.subtle.verify(kinds[alg][1], keys[alg].pair.publicKey, Buffer.from(made, "hex"), new TextEncoder().encode(data));
  const mine = hex(await crypto.subtle.sign(kinds[alg][1], keys[alg].pair.privateKey, new TextEncoder().encode(data)));
  say(alg, `a signature of ${made.length / 2} bytes that WebCrypto takes: ${theirs}; one WebCrypto made is taken: ${await call("check", [keys[alg].pub, data, mine, alg])}; of other words: ${await call("check", [keys[alg].pub, data + "!", mine, alg])}; with one bit turned: ${await call("check", [keys[alg].pub, data, (mine[0] == "0" ? "1" : "0") + mine.slice(1), alg])}; as base64url text: ${await call("checkText", [keys[alg].pub, data, b64u(Buffer.from(mine, "hex")), alg])}`);
}
out.push("-- keys in PEM");
const spki = pem("PUBLIC KEY", await crypto.subtle.exportKey("spki", keys.ES256.pair.publicKey));
const pkcs8 = pem("PRIVATE KEY", await crypto.subtle.exportKey("pkcs8", keys.ES256.pair.privateKey));
const made = await call("signPem", [pkcs8, data]);
say("signed with a PKCS #8 key, checked with the public key in PEM", await call("checkPem", [spki, data, made]));
say("the private key where the public one belongs", await call("checkPem", [pkcs8, data, made]));
out.push("-- refused");
say("an alg there is not", await call("sign", [keys.ES256.priv, data, "HS256"]));
say("a key of another kind than the alg's", await call("check", [keys.RS256.pub, data, made, "ES256"]));
say("a private JWK to check with", await call("check", [keys.ES256.priv, data, made, "ES256"]));
say("a public JWK to sign with", await call("sign", [keys.ES256.pub, data, "ES256"]));
say("a key that is no key", await call("check", [{ kty: "EC", crv: "P-256", x: "AA", y: "AA" }, data, made, "ES256"]));
say("text that is no key", await call("checkPem", ["not a key", data, made]));

out.push("-- published examples");
// RFC 8037, appendix A.4: an Ed25519 signature of a JWS (its payload is plain words, not a token's record).
const okp = { kty: "OKP", crv: "Ed25519", x: "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo" };
const jws8037 = "eyJhbGciOiJFZERTQSJ9.RXhhbXBsZSBvZiBFZDI1NTE5IHNpZ25pbmc.hgyY0il_MGCjP0JzlnLWG1PPOt7-09PGcvMg3AIbQR6dWbhijcNR4ki4iylGjg5BhVsPt9g7sVvpAr_MuM0KAg";
const [h8, p8, s8] = jws8037.split(".");
say("RFC 8037 A.4 (EdDSA): the signature holds", await call("checkText", [okp, `${h8}.${p8}`, s8, "EdDSA"]));
say("with a word of it changed", await call("checkText", [okp, `${h8}.${p8}x`, s8, "EdDSA"]));
// RFC 7515, appendix A.3: an ES256 JWS whose payload is a token's claims, long ended (2011).
const ec = { kty: "EC", crv: "P-256", x: "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU", y: "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0" };
const jws7515 = "eyJhbGciOiJFUzI1NiJ9.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ.DtEhU3ljbEg8L38VWAfUAqOyKAM6-Xx-F4GawxaepmXFCgfTjDxw5djxLa8ISlSApmWQxfKTUJqPP3-Kg6NU1Q";
const [h7, p7, s7] = jws7515.split(".");
say("RFC 7515 A.3 (ES256): the signature holds", await call("checkText", [ec, `${h7}.${p7}`, s7, "ES256"]));
say("as a token: read", JSON.stringify(await call("read", [jws7515])));
say("as a token: verified (it ended in 2011)", await call("whoLoosely", [jws7515, ec, 0]));
say("with leeway enough for the years since", await call("whoLoosely", [jws7515, ec, 4000000000]));

out.push("-- crypto.jwt.verify");
const now = Math.floor(Date.now() / 1000);
const token = async (alg, header, claims, signWith) => {
  const head = b64u(JSON.stringify({ alg, typ: "JWT", ...header }));
  const body = b64u(JSON.stringify(claims));
  const k = signWith ?? keys[alg];
  const sig = k ? b64u(await crypto.subtle.sign(kinds[alg][1], k.pair.privateKey, new TextEncoder().encode(`${head}.${body}`))) : "";
  return `${head}.${body}.${sig}`;
};
const good = { sub: "ada", iss: "https://issuer.test", aud: "mote-test", exp: now + 600, nbf: now - 10 };
const jwks = { keys: Object.keys(kinds).map((alg) => ({ ...keys[alg].pub, kid: `k-${alg}`, use: "sig", alg })) };
for (const alg of Object.keys(kinds)) say(`${alg}, by kid, from a JWKS`, await call("who", [await token(alg, { kid: `k-${alg}` }, good), jwks]));
say("no kid: every key of the alg's kind is tried", await call("who", [await token("ES256", {}, good), jwks]));
say("one JWK", await call("who", [await token("ES256", {}, good), keys.ES256.pub]));
say("a list of JWKs", await call("who", [await token("EdDSA", {}, good), [keys.RS256.pub, keys.EdDSA.pub]]));
say("an audience among several", await call("who", [await token("ES256", {}, { ...good, aud: ["other", "mote-test"] }), jwks]));
say("read, without checking, of a token signed by nobody", JSON.stringify(await call("read", [`${b64u('{"alg":"none","kid":"x"}')}.${b64u('{"sub":"mallory"}')}.`])));
out.push("-- refused");
say("alg none", await call("who", [`${b64u('{"alg":"none"}')}.${b64u(JSON.stringify(good))}.`, jwks]));
// (The old trick: the token says HS256, and is signed with the public key's own text as if that were a shared secret.)
const hsHead = b64u('{"alg":"HS256","typ":"JWT"}'), hsBody = b64u(JSON.stringify(good));
const mac = await crypto.subtle.sign("HMAC", await crypto.subtle.importKey("raw", new TextEncoder().encode(spki), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]), new TextEncoder().encode(`${hsHead}.${hsBody}`));
say("HS256, signed with the public key as a shared secret", await call("who", [`${hsHead}.${hsBody}.${b64u(mac)}`, jwks]));
say("an RSA token whose header says ES256", await call("who", [(await token("RS256", {}, good)).replace(/^[^.]+/, b64u('{"alg":"ES256"}')), jwks]));
const other = { pair: await crypto.subtle.generateKey(kinds.ES256[0], true, ["sign", "verify"]) };
say("signed by a key that is not among them", await call("who", [await token("ES256", {}, good, other), jwks]));
say("a kid the keys do not have", await call("who", [await token("ES256", { kid: "k-other" }, good, other), jwks]));
say("the kid of another key (an RSA key's, on an ES256 token)", await call("who", [await token("ES256", { kid: "k-RS256" }, good), jwks]));
const t = await token("ES256", {}, good);
const [th, tb, ts] = t.split(".");
say("the payload changed after signing", await call("who", [`${th}.${b64u(JSON.stringify({ ...good, sub: "mallory" }))}.${ts}`, jwks]));
say("the signature cut short", await call("who", [`${th}.${tb}.${ts.slice(0, 40)}`, jwks]));
say("ended", await call("who", [await token("ES256", {}, { ...good, exp: now - 600 }), jwks]));
say("ended, within the leeway (60 s unsaid)", await call("who", [await token("ES256", {}, { ...good, exp: now - 20 }), jwks]));
say("no exp", await call("who", [await token("ES256", {}, { ...good, exp: undefined }), jwks]));
say("exp that is text", await call("who", [await token("ES256", {}, { ...good, exp: "tomorrow" }), jwks]));
say("not good yet", await call("who", [await token("ES256", {}, { ...good, nbf: now + 600 }), jwks]));
say("for someone else", await call("who", [await token("ES256", {}, { ...good, aud: "another-app" }), jwks]));
say("for nobody in particular", await call("who", [await token("ES256", {}, { ...good, aud: undefined }), jwks]));
say("from someone else", await call("who", [await token("ES256", {}, { ...good, iss: "https://evil.test" }), jwks]));
say("a key marked for another use", await call("who", [await token("ES256", {}, good), { keys: [{ ...keys.ES256.pub, use: "enc" }] }]));
say("a key that says another alg", await call("who", [await token("ES256", {}, good), { keys: [{ ...keys.ES256.pub, alg: "ES384" }] }]));
say("not a token", await call("who", ["hello", jwks]));
say("two parts", await call("who", ["a.b", jwks]));
say("parts that are not JSON", await call("who", ["aGk.aGk.aGk", jwks]));
say("a payload that is a list", await call("who", [`${th}.${b64u("[1]")}.${ts}`, jwks]));
say("no keys", await call("who", [t, { keys: [] }]));
console.log(out.join("\n"));
process.exit(0);
