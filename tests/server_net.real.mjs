// The back end of tests/server_net/app.mote, asked directly as any program could.
//
//   node server_net.real.mjs <the data folder> <the lookups' log>
import http from "node:http";
import https from "node:https";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const base = "http://localhost:5800";
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const call = async (fn, args = []) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
  const answer = await r.json();
  return r.status == 200 ? answer.v : `refused: ${answer.e}`;
};
// (An answer in a line: the status, where it came from, and what it said.)
const line = (g) => (typeof g == "string" ? g : `${g.status} from ${g.url}${g.location ? ` to ${g.location}` : ""}${g.text ? `: ${g.text}` : ""}`);

// ---- Two servers of this machine's own: 5801 is "the web", 5802 is what nobody outside should reach.
const hits = { 5801: 0, 5802: 0, 5803: 0 };
const serve = (port) => (req, res) => {
  hits[port] += 1;
  const say = (status, text, headers = {}) => {
    res.writeHead(status, { "content-type": "text/plain", ...headers });
    res.end(text);
  };
  const who = `${req.method} ${req.url} host=${req.headers.host}${req.headers.authorization ? ` authorization=${req.headers.authorization}` : ""}`;
  if (req.url == "/hop") return say(302, "", { location: "/hello" });
  if (req.url == "/inward") return say(302, "", { location: "http://127.0.0.1:5802/secret" });
  if (req.url == "/metadata") return say(307, "", { location: "http://169.254.169.254/latest/meta-data/" });
  if (req.url == "/round") return say(302, "", { location: "/round" });
  if (req.url == "/login") return say(303, "", { location: "/hello" });
  if (req.url == "/away") return say(307, "", { location: "http://open.test:5801/hello" });
  if (req.url == "/big") return say(200, "x".repeat(200000));
  if (req.url == "/secret") return say(200, "the back end's own secret");
  say(200, who);
};
const web = http.createServer(serve(5801)).listen(5801, "127.0.0.1");
const inside = http.createServer(serve(5802)).listen(5802, "127.0.0.1");
const tls = { key: fs.readFileSync(`${here}/fixtures/tls/key.pem`), cert: fs.readFileSync(`${here}/fixtures/tls/cert.pem`) };
const secure = https.createServer(tls, serve(5803)).listen(5803, "127.0.0.1");
await new Promise((ok) => setTimeout(ok, 200));

console.log("-- net.send: redirects, and where the answer came from");
say("followed (as before)", line(await call("plain", ["http://127.0.0.1:5801/hop", "follow"])));
say("manual", line(await call("plain", ["http://127.0.0.1:5801/hop", "manual"])));
say("error", line(await call("plain", ["http://127.0.0.1:5801/hop", "error"])).replace(/: .*$/, ": …"));
say("a way there is not", line(await call("plain", ["http://127.0.0.1:5801/hop", "sideways"])));

console.log("-- net.lookup, net.public");
say("localhost has 127.0.0.1", (await call("addresses", ["localhost"])).includes("127.0.0.1"));
say("an address is its own", await call("addresses", ["10.1.2.3"]));
say("open.test (the test's resolver)", await call("addresses", ["open.test"]));
say("a name with no address", String(await call("addresses", ["nowhere.invalid"])).replace(/: [A-Z_]+$/, ": <the resolver's word>"));
const table = ["93.184.216.34", "8.8.8.8", "127.0.0.1", "127.8.9.1", "0.0.0.0", "10.0.0.5", "172.16.0.1", "172.31.255.255", "172.32.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "100.128.0.1", "224.0.0.1", "255.255.255.255", "2606:4700:4700::1111", "::1", "::", "::ffff:127.0.0.1", "::ffff:8.8.8.8", "fd00::1", "fc00::1", "fe80::1", "ff02::1", "64:ff9b::7f00:1", "2002:7f00:1::", "not an address", ""];
for (const a of table) say(`public ${JSON.stringify(a)}`, await call("open", [a]));

console.log("-- public: true refuses what is not the open internet, before any connection");
hits[5801] = hits[5802] = 0;
for (const u of ["http://127.0.0.1:5802/secret", "http://localhost:5802/secret", "http://[::1]:5802/secret", "http://[::ffff:127.0.0.1]:5802/secret", "http://0x7f.1:5802/secret", "http://2130706433:5802/secret", "http://017700000001:5802/secret", "http://10.0.0.5/", "http://192.168.1.1/admin", "http://169.254.169.254/latest/meta-data/", "http://100.64.0.1/", "http://0.0.0.0:5802/secret", "http://[fd00::1]/", "http://[fe80::1]/", "http://224.0.0.1/", "http://open.test:5802/secret", "http://both.test/", "ftp://example.com/x", "file:///etc/passwd", "http://user:pass@127.0.0.1:5802/secret", "not an address"]) {
  // (Which of this machine's two addresses `localhost` gives first is the machine's own business.)
  say(u, line(await call("preview", [u, "follow", []])).replace(/localhost is at \S+,/, "localhost is at <this machine>,"));
}
say("the inside server was reached", `${hits[5802]} times`);

console.log("-- an allow list lets an intranet host through, by name, by address, by network");
say("by name", line(await call("preview", ["http://open.test:5801/hello", "follow", ["open.test"]])));
say("by a name's ending", line(await call("preview", ["http://open.test:5801/hello", "follow", ["*.test"]])));
say("by address", line(await call("preview", ["http://127.0.0.1:5801/hello", "follow", ["127.0.0.1"]])));
say("by network", line(await call("preview", ["http://127.0.0.1:5801/hello", "follow", ["127.0.0.0/8"]])));
say("another network", line(await call("preview", ["http://127.0.0.1:5801/hello", "follow", ["10.0.0.0/8"]])));

console.log("-- every step of a redirect is checked");
hits[5802] = 0;
say("a hop on the same host", line(await call("preview", ["http://first.test:5801/hop", "follow", ["first.test"]])));
say("a hop inward", line(await call("preview", ["http://first.test:5801/inward", "follow", ["first.test"]])));
say("a hop to the cloud's metadata", line(await call("preview", ["http://first.test:5801/metadata", "follow", ["first.test"]])));
say("the inside server was reached", `${hits[5802]} times`);
say("manual: the 3xx itself", line(await call("preview", ["http://first.test:5801/inward", "manual", ["first.test"]])));
say("error", line(await call("preview", ["http://first.test:5801/hop", "error", ["first.test"]])));
say("round and round", line(await call("preview", ["http://first.test:5801/round", "follow", ["first.test"]])));
say("a POST after 303, and who is asking kept to its origin", line(await call("posted", ["http://first.test:5801/login", "Bearer k"])));
say("307 to another origin: the key stays behind", line(await call("posted", ["http://first.test:5801/away", "Bearer k"])));
say("a POST with a key, no redirect", line(await call("posted", ["http://first.test:5801/hello", "Bearer k"])));
say("more than `max`", line(await call("preview", ["http://first.test:5801/big", "follow", ["first.test"]])));

console.log("-- a name that answers differently the second time (DNS rebinding)");
fs.writeFileSync(process.argv[3], "");
hits[5802] = 0;
// flip.test is a public address when first asked and this machine after: a fetch that
// checked one answer and connected by name would reach the inside server.
say("flip.test", line(await call("preview", ["http://flip.test:5802/secret", "follow", []])));
say("the inside server was reached", `${hits[5802]} times`);
say("flip.test was looked up", `${fs.readFileSync(process.argv[3], "utf8").split("\n").filter((l) => l == "flip.test").length} time(s)`);
say("and asked again, it is this machine", line(await call("preview", ["http://flip.test:5802/secret", "follow", []])));

console.log("-- https to the address that was checked, the certificate still the name's");
say("secure.test (its certificate)", line(await call("preview", ["https://secure.test:5803/hello", "follow", ["secure.test"]])));
say("other.test (the same server, not its name)", line(await call("preview", ["https://other.test:5803/hello", "follow", ["other.test"]])).replace(/(no answer from \S+): .*$/, "$1: <the certificate is not other.test's>"));

console.log("-- time on the back end, the zone said");
const at = Date.UTC(2026, 2, 28, 13, 22, 5);
say("Berlin, in German, the day before the clocks change", String(await call("there", [at, "Europe/Berlin", "de"])).replace(/[\u202f\u00a0]/g, " "));
say("Tokyo, in Japanese", await call("there", [at, "Asia/Tokyo", "ja"]));
say("New York, in English", String(await call("there", [at, "America/New_York", "en-US"])).replace(/[\u202f\u00a0]/g, " "));
say("a zone nobody knows is UTC there", String(await call("there", [at, "Mars/Olympus", "en-GB"])).replace(/[\u202f\u00a0]/g, " "));

console.log("-- a private field: one vote a person, and nobody told who chose what");
// Someone with a session of their own.
const person = async (name) => {
  const p = { cookie: "", id: "", name };
  p.call = async (fn, args = []) => {
    const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: p.cookie ? { cookie: p.cookie } : {} });
    const set = r.headers.get("set-cookie");
    if (set) p.cookie = set.split(";")[0];
    const answer = await r.json();
    return r.status == 200 ? answer.v : `refused (${r.status}): ${answer.e}`;
  };
  if (name) {
    p.id = (await p.call("auth.signUp", [`${name}@example.test`, "a long password"])).id;
    await p.call("Member.add", [{ name }]);
  }
  return p;
};
const ada = await person("ada");
const bob = await person("bob");
const nobody = await person("");
const names = { [ada.id]: "ada", [bob.id]: "bob" };
// (A vote in a few words: its choice, and whose it is as far as the asker was told.)
const vote = (v) => (v == null ? "none" : typeof v == "string" ? v : `choice ${v.choice} by ${v.who == null ? "(not told)" : names[v.who] ?? "someone unknown: " + v.who}`);
const votes = (vs) => (Array.isArray(vs) ? vs.map(vote).join("; ") || "none" : String(vs));
const poll = (await ada.call("Poll.add", [{ question: "Lunch?" }])).id;
const adas = await ada.call("Vote.add", [{ poll, choice: 1 }]);
say("ada votes, and is given her own row", vote(adas));
const bobs = await bob.call("Vote.add", [{ poll, choice: 2 }]);
say("bob votes", vote(bobs));
say("ada votes again", vote(await ada.call("Vote.add", [{ poll, choice: 3 }])));
say("bob says the vote is ada's", vote(await bob.call("Vote.add", [{ poll, choice: 3, who: ada.id }])));
say("the votes, as ada is given them", votes(await ada.call("Vote.find", [{ poll }, { order: "choice" }])));
say("as bob is", votes(await bob.call("Vote.find", [{ poll }, { order: "choice" }])));
say("as nobody signed in is", votes(await nobody.call("Vote.find", [{ poll }, { order: "choice" }])));
say("bob gets ada's row by its id", vote(await bob.call("Vote.get", [adas.id])));
console.log("-- every way bob might ask whose a vote is");
say("find {who: ada}", votes(await bob.call("Vote.find", [{ who: ada.id }])));
say("one {who: ada}", vote(await bob.call("Vote.one", [{ who: ada.id }])));
say("count {poll, who: ada}", await bob.call("Vote.count", [{ poll, who: ada.id }]));
say("has {who: ada}", await bob.call("Vote.has", [{ who: ada.id }]));
say("count {poll} (the tally is everyone's)", await bob.call("Vote.count", [{ poll }]));
say("count {poll, who: bob} (his own)", await bob.call("Vote.count", [{ poll, who: bob.id }]));
say("find {who: [ada, bob]}", votes(await bob.call("Vote.find", [{ who: [ada.id, bob.id] }])));
// (Bob's own vote is found when his id begins with the letter hers does, one time in sixteen: either way nothing of hers is.)
say("find {who: startsWith(the first letter of ada's id)}", ((found) => (found == "none" || found == "choice 2 by bob" ? "nothing of ada's" : found))(votes(await bob.call("Vote.find", [{ poll, who: { startsWith: ada.id[0] } }]))));
say("find {who: after \"\"} (every id comes after that)", votes(await bob.call("Vote.find", [{ poll, who: { after: "" } }])));
say("find {who: none}", votes(await bob.call("Vote.find", [{ poll, who: null }])));
say("find {any: [{who: ada}, {who: bob}]}", votes(await bob.call("Vote.find", [{ any: [{ who: ada.id }, { who: bob.id }] }])));
say("has {choice: 1, who: ada} (is choice 1 ada's?)", await bob.call("Vote.has", [{ choice: 1, who: ada.id }]));
say("nobody signed in: count {who: ada}", await nobody.call("Vote.count", [{ who: ada.id }]));
say("nobody signed in: find {who: none}", votes(await nobody.call("Vote.find", [{ who: null }])));
say("order by who", votes(await bob.call("Vote.find", [{ poll }, { order: "who" }])));
say("with who", votes(await bob.call("Vote.find", [{ poll }, { with: ["who"] }])));
say("after ada's row, ordered by who", votes(await bob.call("Vote.find", [{ poll }, { order: "who", after: adas.id }])));
say("change by filter {who: ada}", await bob.call("Vote.setAll", [{ who: ada.id }, { choice: 9 }]));
say("remove by filter {who: ada}", await bob.call("Vote.del", [{ who: ada.id }]));
say("change ada's row", vote(await bob.call("Vote.set", [adas.id, { choice: 9 }])));
say("change whose his own row is", vote(await bob.call("Vote.set", [bobs.id, { who: ada.id }])));
say("remove ada's row", await bob.call("Vote.del", [adas.id]));
say("a server fn's rows, to bob", votes(await bob.call("tally", [poll])));
say("to nobody", votes(await nobody.call("tally", [poll])));
const c = await bob.call("counted", [poll]);
say("rows inside a shape, to bob", `${votes(c.votes)}; mine: ${vote(c.mine)}`);
say("after all that, ada's view", votes(await ada.call("Vote.find", [{ poll }, { order: "choice" }])));
say("bob changes his own", vote(await bob.call("Vote.set", [bobs.id, { choice: 1 }])));
say("ada removes her own", await ada.call("Vote.del", [adas.id]));
say("and what is left, to ada", votes(await ada.call("Vote.find", [{ poll }])));

console.log("-- zip and img on the back end: an export built there and served as a file");
const zlib = await import("node:zlib");
await call("Note.add", [{ title: "alpha", body: "the first note\n" }]);
await call("Note.add", [{ title: "beta", body: "the second note, a longer one: " + "la ".repeat(200) }]);
const served = await fetch(`${base}/export.zip`);
const archive = new Uint8Array(await served.arrayBuffer());
say("GET /export.zip", `${served.status}, ${served.headers.get("content-type")}, ${served.headers.get("content-disposition")}, begins ${String.fromCharCode(archive[0], archive[1])}`);
// (Read as any unzipper would: each local header, then its data, stored or deflated.)
const entries = [];
for (let at = 0; archive[at] == 0x50 && archive[at + 1] == 0x4b && archive[at + 2] == 3 && archive[at + 3] == 4; ) {
  const view = new DataView(archive.buffer, at);
  const [method, size, nameLength, extra] = [view.getUint16(8, true), view.getUint32(18, true), view.getUint16(26, true), view.getUint16(28, true)];
  const name = new TextDecoder().decode(archive.subarray(at + 30, at + 30 + nameLength));
  const raw = archive.subarray(at + 30 + nameLength + extra, at + 30 + nameLength + extra + size);
  const data = method == 8 ? zlib.inflateRawSync(raw) : raw;
  entries.push(`${name}: ${JSON.stringify(new TextDecoder().decode(data).slice(0, 40))}${data.length > 40 ? ` … ${data.length} bytes, ${size} in the archive` : ""}`);
  at += 30 + nameLength + extra + size;
}
for (const e of entries) say("in it", e);
say("gzip and back", await call("squeezed", ["la ".repeat(500)]));
say("a picture made, sent on, made small", await call("thumbOf", [64, 32, 16]));

web.close();
inside.close();
secure.close();
process.exit(0);
