// The mcp extension (tests/all.sh real_svc_mcp): tests/svc_mcp/app.mote's /mcp asked by a plain
// fetch client that speaks MCP over Streamable HTTP as another program would (protocol version
// 2025-06-18), then by the extension's own client and the ai extension's tool loop, through the
// program's routes under /t/.
//
//   node tests/svc_mcp.mjs <port>
const [port] = process.argv.slice(2);
const at = `http://localhost:${port}`;
const say = (...xs) => console.log(...xs);
const token = "desk-token-0123";
let session = "";
let n = 0;
const post = async (body, { headers = {}, auth = token, raw = false } = {}) => {
  const h = { "content-type": "application/json", accept: "application/json, text/event-stream", ...headers };
  if (auth) h.authorization = `Bearer ${auth}`;
  if (session && !("mcp-session-id" in headers)) h["mcp-session-id"] = session;
  if (session) h["mcp-protocol-version"] ??= "2025-06-18";
  const r = await fetch(`${at}/mcp`, { method: "POST", headers: h, body: raw ? body : JSON.stringify(body) });
  const text = await r.text();
  return { status: r.status, headers: r.headers, text, json: text && !text.startsWith("event") && !text.startsWith("data") ? JSON.parse(text) : undefined };
};
const ask = async (method, params, opts) => post({ jsonrpc: "2.0", id: ++n, method, params }, opts);
const brief = (r) => (r.json?.error ? `error ${r.json.error.code}: ${r.json.error.message}` : JSON.stringify(r.json?.result));

say("-- the door");
let r = await ask("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fetch", version: "1" } }, { auth: "" });
say(`  no token: ${r.status}; www-authenticate: ${r.headers.get("www-authenticate")}; ${brief(r)}`);
r = await ask("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fetch", version: "1" } }, { auth: "wrong" });
say(`  a wrong token: ${r.status}; ${brief(r)}`);
r = await ask("initialize", {}, { headers: { origin: "http://evil.example" } });
say(`  another origin: ${r.status}; ${brief(r)}`);
r = await post("{not json", { raw: true });
say(`  not JSON: ${r.status}; ${brief(r)}`);

say("-- initialize");
r = await ask("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fetch", version: "1" } }, { headers: { origin: "http://localhost:6960" } });
session = r.headers.get("mcp-session-id") ?? "";
say(`  ${r.status}; a session id of ${session.length} characters; ${JSON.stringify(r.json.result)}`);
r = await post({ jsonrpc: "2.0", method: "notifications/initialized" });
say(`  notifications/initialized: ${r.status}, body ${JSON.stringify(r.text)}`);
const old = await ask("initialize", { protocolVersion: "2024-11-05", capabilities: {}, clientInfo: { name: "old", version: "1" } }, { headers: { "mcp-session-id": "" } });
say(`  an older version asked: ${old.json.result.protocolVersion}`);

say("-- tools");
r = await ask("tools/list", {});
for (const t of r.json.result.tools) say(`  ${t.name}: ${JSON.stringify(t)}`);
r = await ask("tools/call", { name: "weather", arguments: { city: "Paris" } });
say(`  weather: ${r.headers.get("content-type")}; ${brief(r)}`);
r = await ask("tools/call", { name: "weather", arguments: { city: "Atlantis" } });
say(`  a tool that fails: ${brief(r)}`);
r = await ask("tools/call", { name: "weather", arguments: { city: 7 } });
say(`  input not of its schema: ${brief(r)}`);
r = await ask("tools/call", { name: "note", arguments: { title: "refunds" } });
say(`  a typed value: ${brief(r)}`);
r = await ask("tools/call", { name: "nothing", arguments: {} });
say(`  no such tool: ${brief(r)}`);
r = await ask("tools/call", { name: "count", arguments: { n: 3 }, _meta: { progressToken: "p1" } });
say(`  told how far, as events: ${r.headers.get("content-type")}`);
for (const block of r.text.trim().split("\n\n")) say(`    ${block.replace(/\n/g, " | ")}`);
r = await ask("tools/call", { name: "count", arguments: { n: 2 }, _meta: { progressToken: "p2" } }, { headers: { accept: "application/json" } });
say(`  the same to a client that reads only JSON: ${r.headers.get("content-type")}; ${brief(r)}`);

say("-- resources and prompts");
r = await ask("resources/list", {});
say(`  ${brief(r)}`);
r = await ask("resources/read", { uri: "note://refunds" });
say(`  ${brief(r)}`);
r = await ask("resources/read", { uri: "note://none" });
say(`  ${brief(r)}`);
r = await ask("prompts/list", {});
say(`  ${brief(r)}`);
r = await ask("prompts/get", { name: "answer", arguments: { question: "Refunds?" } });
say(`  ${brief(r)}`);
r = await ask("prompts/get", { name: "answer", arguments: {} });
say(`  ${brief(r)}`);

say("-- the rest of the protocol");
r = await ask("ping", {});
say(`  ping: ${brief(r)}`);
r = await ask("sampling/nothing", {});
say(`  an unknown method: ${brief(r)}`);
r = await post([{ jsonrpc: "2.0", id: 901, method: "ping" }, { jsonrpc: "2.0", method: "notifications/cancelled", params: { requestId: 3 } }, { jsonrpc: "2.0", id: 902, method: "tools/list" }]);
say(`  a batch: ${r.json.map((m) => `${m.id}: ${m.result ? Object.keys(m.result).join(",") || "{}" : m.error.code}`).join("; ")}`);
r = await post({ jsonrpc: "2.0", id: "s1", result: {} });
say(`  a response from the client: ${r.status}`);
r = await ask("ping", {}, { headers: { "mcp-protocol-version": "1999-01-01" } });
say(`  an unknown protocol version: ${r.status}; ${brief(r)}`);
r = await ask("ping", {}, { headers: { "mcp-session-id": "" } });
say(`  no session: ${r.status}; ${brief(r)}`);
r = await ask("ping", {}, { headers: { "mcp-session-id": "nosuchsession" } });
say(`  an unknown session: ${r.status}; ${brief(r)}`);
r = await ask("ping", {}, { auth: "desk-token-other" });
say(`  this session with another's token: ${r.status}; ${brief(r)}`);
r = await fetch(`${at}/mcp`, { headers: { authorization: `Bearer ${token}`, accept: "text/event-stream" } });
say(`  GET: ${r.status}; allow: ${r.headers.get("allow")}`);
r = await fetch(`${at}/mcp`, { method: "DELETE", headers: { authorization: `Bearer ${token}`, "mcp-session-id": session } });
say(`  DELETE: ${r.status}`);
r = await ask("ping", {});
say(`  after it: ${r.status}; ${brief(r)}`);

say("-- the extension's client, of the same server");
const t = async (path) => (await fetch(`${at}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: "{}" })).json();
for (const [k, v] of Object.entries(await t("/t/client"))) say(`  ${k}: ${JSON.stringify(v)}`);
say(`  a session forgotten by the server: ${JSON.stringify(await t("/t/again"))}`);
say("-- the ai extension's tool loop, with the server's tools");
say(`  ${JSON.stringify(await t("/t/ai"))}`);
say(`  closed: ${JSON.stringify(await t("/t/close"))}`);
