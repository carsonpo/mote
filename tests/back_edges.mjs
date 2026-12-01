// tests/back_edges/app.mote asked over HTTP (tests/all.sh real_back_edges):
//   node tests/back_edges.mjs <port> [<port of a second back end at the same database>]
// What a back end with no page answers at an address nothing names; the kind `taken` of every
// create that loses (and what it says of the field); `body=` on a route and on a fn.
const [port, other] = process.argv.slice(2);
const at = `http://localhost:${port}`;
const there = other ? `http://localhost:${other}` : at;
const say = (s) => console.log(s);
const call = async (name, ...args) => {
  const r = await fetch(`${at}/rpc/${name}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(args) });
  const j = await r.json();
  return r.status == 200 ? j.v : `${r.status} ${JSON.stringify(j)}`;
};
const send = async (path, body, init = {}) => {
  const r = await fetch(at + path, { method: "POST", body, ...init });
  return `${r.status} ${(await r.text()).slice(0, 60)}`;
};

say("-- a back end with no page: an address nothing names is 404");
for (const p of ["/", "/index.html", "/nope", "/a/b/c", "/x.png", "/v1/accounts", "/v1/accounts/ada", "/manifest.webmanifest", "/healthz"]) {
  const r = await fetch(at + p);
  say(`  GET ${p}: ${r.status}`);
}
say(`  HEAD /nope: ${(await fetch(at + "/nope", { method: "HEAD" })).status}`);
say(`  POST /nope: ${(await fetch(at + "/nope", { method: "POST", body: "x" })).status}`);

say("-- a create that loses: kind taken, and which fields");
say(`  add ada: ${await call("add", "ada", "ada@example.com")}`);
say(`  add ada again: ${await call("add", "ada", "other@example.com")}`);
say(`  add bo with ada's address: ${await call("add", "bo", "ada@example.com")}`);
say(`  add bo: ${await call("add", "bo", "bo@example.com")}`);
say(`  bo renamed ada: ${await call("rename", "bo", "ada")}`);
say(`  bo renamed bea: ${await call("rename", "bo", "bea")}`);
say(`  put bea with ada's address: ${await call("putEmail", "bea", "ada@example.com")}`);
say(`  a seat: ${await call("sit", "one", 1)}; the same seat: ${await call("sit", "one", 1)}; another: ${await call("sit", "one", 2)}`);
say(`  two adds in one turn, the second taken: ${await call("both", "cy", "ada")}`);
say(`  tallies: ${await call("tally", "a", 1)}, ${await call("tally", "b", 0)}; b bumped into a's number: ${await call("bump", "b")}`);
say(`  an account for an address: ${await call("account", "dee@example.com")}; again: ${await call("account", "dee@example.com")}`);
say(`  passed on with err?: ${await call("passOn", "ada", "x@example.com")}`);
say(`  and where nothing is taken: ${await call("passOn", "eve", "eve@example.com")}`);

say("-- made once over HTTP: two PUTs of one handle at once" + (other ? ", one to each back end" : ""));
{
  let pairs = 0;
  for (let i = 0; i < 20; i++) {
    const path = `/v1/accounts/race${i}`;
    const [a, b] = await Promise.all([
      fetch(at + path, { method: "PUT", body: `a${i}@example.com` }),
      fetch(there + path, { method: "PUT", body: `b${i}@example.com` }),
    ]);
    if ([a.status, b.status].sort().join(" ") == "201 409") pairs++;
  }
  say(`  of 20 pairs, 201 and 409 in ${pairs}`);
  const twelve = await Promise.all(Array.from({ length: 12 }, (_, i) => fetch((i % 2 ? there : at) + "/v1/accounts/twelve", { method: "PUT", body: `t${i}@example.com` })));
  const n = (s) => twelve.filter((r) => r.status == s).length;
  say(`  twelve at once: 201 ${n(201)} time(s), 409 ${n(409)}`);
}

say("-- body= on a route and on a fn (MOTE_MAX_BODY=40 here)");
say(`  PUT a handle, 60 bytes (its route says 64): ${(await fetch(at + "/v1/accounts/long", { method: "PUT", body: "l".repeat(48) + "@example.com" })).status}`);
say(`  PUT a handle, 65 bytes: ${(await fetch(at + "/v1/accounts/longer", { method: "PUT", body: "l".repeat(53) + "@example.com" })).status}`);
say(`  ping, 8 bytes: ${await send("/v1/ping", "12345678")}`);
say(`  ping, 9 bytes (the route never reads it): ${await send("/v1/ping", "123456789")}`);
say(`  echo, 9 bytes sent in pieces, with no length said: ${await send("/v1/echo", new Blob(["12345", "6789"]).stream(), { duplex: "half" })}`);
say(`  echo, 8 bytes sent in pieces: ${await send("/v1/echo", new Blob(["1234", "5678"]).stream(), { duplex: "half" })}`);
say(`  a route with no body=, 30 bytes: ${await send("/v1/plain", "p".repeat(30))}; 41: ${await send("/v1/plain", "p".repeat(41))}`);
say(`  a fn with body=48, its arguments 47 bytes: ${await call("note", "n".repeat(43))}`);
say(`  49 bytes: ${await call("note", "n".repeat(45))}`);
say(`  a fn without, 41 bytes: ${await call("add", "z".repeat(10), "z".repeat(24))}`);
