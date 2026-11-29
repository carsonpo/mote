// Routes that answer as they go (tests/all.sh real_routes_stream): tests/routes_stream/app.mote,
// asked by plain fetch, as a client that is not a Mote page would.
//
//   node tests/routes_stream.mjs <port>
const [port] = process.argv.slice(2);
const at = (path) => `http://localhost:${port}${path}`;
const say = (...xs) => console.log(...xs);
const ask = (path, headers = {}) => fetch(at(path), { headers });
const pick = (r, names) => names.map((n) => `${n}: ${r.headers.get(n)}`).join("; ");
const oneLine = (t) => JSON.stringify(t);

say("-- events with ids");
let r = await ask("/sse/count");
say(`  ${r.status}; ${pick(r, ["content-type", "cache-control"])}`);
say(`  ${oneLine(await r.text())}`);
r = await ask("/sse/count", { "last-event-id": "3" });
say(`  resumed after 3: ${oneLine(await r.text())}`);

say("-- the one asking goes");
const stop = new AbortController();
r = await fetch(at("/sse/wait"), { signal: stop.signal });
const reader = r.body.getReader();
const first = new TextDecoder().decode((await reader.read()).value);
say(`  first: ${oneLine(first)}`);
stop.abort();
await new Promise((ok) => setTimeout(ok, 400));
say(`  the route saw: ${JSON.stringify(await (await ask("/t/left")).json())}`);

say("-- a body in pieces");
r = await ask("/pieces");
say(`  ${r.status}; ${pick(r, ["content-type", "content-length", "transfer-encoding"])}`);
const pieces = [];
const pr = r.body.getReader();
for (;;) {
  const got = await pr.read();
  if (got.done) break;
  pieces.push(new TextDecoder().decode(got.value));
}
say(`  ${pieces.length > 1 ? "came in more than one piece" : "came in one piece"}: ${oneLine(pieces.join(""))}`);
r = await ask("/pieces/bytes");
say(`  bytes: ${pick(r, ["content-type"])}; ${[...new Uint8Array(await r.arrayBuffer())].join(",")}`);

say("-- a net.stream passed on");
r = await ask("/proxy/count");
say(`  ${r.status}; ${pick(r, ["content-type", "x-passed", "x-accel-buffering"])}`);
const direct = await (await ask("/sse/count")).text();
const passed = await r.text();
say(`  the same events as asked directly: ${passed === direct}`);
r = await ask("/proxy/missing");
say(`  a 404 passed on: ${r.status}; ${pick(r, ["content-type"])}; ${await r.text()}`);

say("-- a file of the data folder, with Range");
r = await ask("/media/clip.bin");
const tag = r.headers.get("etag");
say(`  whole: ${r.status}; ${pick(r, ["content-type", "content-length", "accept-ranges", "cache-control"])}; ${(await r.arrayBuffer()).byteLength} bytes`);
for (const range of ["bytes=0-9", "bytes=990-", "bytes=-5", "bytes=995-5000", "bytes=1000-", "bytes=-0", "bytes=0-1,5-6", "items=0-1", "bytes=5-2"]) {
  r = await ask("/media/clip.bin", { range });
  const b = new Uint8Array(await r.arrayBuffer());
  say(`  ${range}: ${r.status}; ${pick(r, ["content-range", "content-length"])}; ${b.length > 12 ? b.length + " bytes" : "[" + [...b].join(",") + "]"}`);
}
r = await ask("/media/clip.bin", { "if-none-match": tag });
say(`  if-none-match its etag: ${r.status}`);
r = await ask("/media/clip.bin", { range: "bytes=0-1", "if-range": tag });
say(`  if-range its etag: ${r.status}`);
r = await ask("/media/clip.bin", { range: "bytes=0-1", "if-range": '"another"' });
say(`  if-range another: ${r.status}; ${(await r.arrayBuffer()).byteLength} bytes`);
r = await ask("/media/notes.txt", { range: "bytes=10-" });
say(`  text: ${r.status}; ${pick(r, ["content-type"])}; ${await r.text()}`);
r = await ask("/media/none.bin");
say(`  none: ${r.status}; ${await r.text()}`);
r = await ask("/media/..%2fsecret");
say(`  out of the folder: ${r.status}; ${await r.text()}`);

say("-- a file of a folder");
r = await ask("/shared/hello.txt", { range: "bytes=0-4" });
say(`  ${r.status}; ${pick(r, ["content-range"])}; ${await r.text()}`);
r = await ask("/shared/..%2f..%2fetc%2fpasswd");
say(`  out of it: ${r.status}; ${await r.text()}`);

say("-- a failure once the answer has begun");
r = await ask("/fails/events");
say(`  events: ${oneLine(await r.text())}`);
r = await ask("/fails/pieces");
try {
  const t = await r.text();
  say(`  pieces: ended where it was (${oneLine(t)})`);
} catch (e) {
  say(`  pieces: cut off`);
}
r = await ask("/fails/mixed");
say(`  events, then a piece: ${oneLine(await r.text())}`);
