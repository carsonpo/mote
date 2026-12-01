// The parts of tests/backend3.real.mjs, each given {base, say, ada, bob, nobody, …}.
export const parts = {};

// Every place the word could be: a field's name or its value, at any depth.
const leaks = (value) => /secret|s3cret|made by the back end/.test(JSON.stringify(value));

parts["a hidden field never comes back from a server fn"] = async ({ say, ada, bob, nobody }) => {
  const a = await ada.call("noteAdded", ["a first"]);
  say("a row the back end added with the hidden field given, as its caller is told", a.secret === undefined && a.text == "a first" ? "the row, without it" : a);
  await ada.call("Note.add", [{ text: "b second" }]);
  for (const [fn, args, shape] of [
    ["noteRow", [a.id], "a row"],
    ["noteRows", [], "a list"],
    ["noteMaybe", [a.id], "an optional row"],
    ["noteMaybe", ["no such"], "an optional row that is none"],
    ["notePage", [], "a shape with a row, a list and a record inside a record"],
    ["noteTree", [], "a shape that holds itself"],
    ["noteInferred", [], "a fn with no return type written"],
    ["noteWith", [], "rows with a reference followed"],
  ]) {
    const got = await bob.call(fn, args);
    const text = JSON.stringify(got);
    const full = text.includes("a first") || got === null;
    say(`${shape} (${fn})`, leaks(got) ? `LEAKS ${text}` : full ? "nothing hidden in it" : `not what was asked for: ${text}`);
  }
  say("the same asked by nobody (noteRows)", leaks(await nobody.call("noteRows")) ? "LEAKS" : "nothing hidden in it");
  say("the back end's own code still reads it", await ada.call("noteSecrets"));
  // The open line: a `server live fn`'s value is what the fn returns, too.
  const line = new WebSocket(`ws://localhost:${process.env.BACKEND3_PORT ?? 5750}/live`);
  await new Promise((ok) => (line.onopen = ok));
  const value = new Promise((ok) => (line.onmessage = (m) => ok(JSON.parse(m.data))));
  line.send(JSON.stringify({ t: "sub", id: 1, n: "noteLive", a: [] }));
  const live = await value;
  say("a live value of rows", leaks(live) ? `LEAKS ${JSON.stringify(live)}` : `${live.v.length} rows, nothing hidden in them`);
  line.close();
  say("the model's own door, as before", leaks(await bob.call("Note.find", [{}])) ? "LEAKS" : "nothing hidden in it");
};

parts["a rule names the fields a page may change"] = async ({ say, ada, bob, nobody }) => {
  const room = await ada.call("Room.add", [{ name: "den" }]);
  const m = await ada.call("Msg.add", [{ room: room.id, text: "helo" }]);
  const now = async () => {
    const r = await ada.call("Msg.get", [m.id]);
    return `${r.text} | edited ${r.edited} | ${r.state} | pinned ${r.pinned} | replies ${r.replies} | reacts ${JSON.stringify(r.reacts)}`;
  };
  say("someone else rewords it", await bob.call("Msg.set", [m.id, { text: "bob was here" }]));
  say("nobody rewords it", await nobody.call("Msg.set", [m.id, { text: "nobody was here" }]));
  say("its author rewords it, and the hook before the change marks it", (await ada.call("Msg.set", [m.id, { text: "hello" }])).edited);
  say("its author changes a field no rule names", await ada.call("Msg.set", [m.id, { replies: 99 }]));
  say("its author marks it not edited (the hook's to say)", await ada.call("Msg.set", [m.id, { edited: false }]));
  say("its author gives it to someone else", await ada.call("Msg.set", [m.id, { from: bob.id }]));
  say("its author moves it to another room", await ada.call("Msg.set", [m.id, { room: "elsewhere" }]));
  say("a field that is theirs with one that is not: neither is changed", await bob.call("Msg.set", [m.id, { pinned: true, text: "sneaked in" }]));
  say("  the row", await now());
  say("someone else pins it (a rule of its own lets them)", (await bob.call("Msg.set", [m.id, { pinned: true }])).pinned);
  say("someone else reacts: a JSON field, named like any other", JSON.stringify((await bob.call("Msg.set", [m.id, { reacts: [{ emoji: "+1", who: ["bob"] }] }])).reacts));
  say("nobody reacts", await nobody.call("Msg.set", [m.id, { reacts: [] }]));
  say("`then`: its author sends it", (await ada.call("Msg.set", [m.id, { state: "sent" }])).state);
  say("`then`: its author gives it a state the rule does not allow", await ada.call("Msg.set", [m.id, { state: "deleted" }]));
  say("`then`: someone else sends it", await bob.call("Msg.set", [m.id, { state: "draft" }]));
  say("setAll by someone else, of the author's field: how many changed", await bob.call("Msg.setAll", [{ room: room.id }, { text: "all mine" }]));
  say("setAll of a field no rule names", await ada.call("Msg.setAll", [{ room: room.id }, { replies: 7 }]));
  say("setAll by someone else, of a field that is theirs: how many changed", await bob.call("Msg.setAll", [{ room: room.id }, { pinned: true }]));
  say("the back end's own code changes what no rule names", await ada.call("msgReplied", [m.id]));
  say("  the row", await now());
  // The hooks, before.
  say("removing it while it is pinned (the hook before a removal refuses)", await ada.call("Msg.del", [m.id]));
  say("removing its room, which would take it along: all or nothing", await ada.call("Room.del", [room.id]));
  say("  rooms and messages still there", `${await ada.call("Room.count", [{}])} ${await ada.call("Msg.count", [{}])}`);
  say("the back end locks it", await ada.call("msgLock", [m.id]));
  say("its author rewords a locked one (the hook before a change refuses)", await ada.call("Msg.set", [m.id, { text: "again" }]));
  say("  the row", await now());
};

// An answer in brief: its status, what kind of thing it is, and its words (cut short).
const brief = async (r, headers = []) => {
  const kind = (r.headers.get("content-type") ?? "").split(";")[0];
  const text = kind == "application/octet-stream" ? `bytes(${[...new Uint8Array(await r.arrayBuffer())].join(" ")})` : (await r.text()).replace(/\s+/g, " ").slice(0, 110);
  const more = headers.map((h) => `${h}: ${r.headers.get(h)}`).join(", ");
  return `${r.status} ${kind || "-"} ${text.startsWith("<!doctype") ? "(the page)" : text}${more ? ` [${more}]` : ""}`;
};

parts["routes: addresses of the back end's own"] = async ({ say, ada, nobody, data }) => {
  const { mkdirSync, writeFileSync } = await import("node:fs");
  mkdirSync(`${data}/docs`, { recursive: true });
  writeFileSync(`${data}/docs/readme.md`, "# read me");
  writeFileSync(`${data}/secret.txt`, "the data folder's secret");
  writeFileSync(`${data}/../../b3-outside.txt`, "a secret outside the data folder");
  const token = await ada.call("hookMade", ["den"]);
  const post = (path, body, headers = {}) => ({ method: "POST", body, headers });
  // A webhook: another service's own body, no session.
  say("a webhook, with no cookie", await brief(await nobody.ask(`/hooks/${token}`, post("", JSON.stringify({ text: "deployed" }), { "content-type": "application/json" }))));
  say("the same from someone signed in: auth.me() works", await brief(await ada.ask(`/hooks/${token}`, post("", JSON.stringify({ text: "by hand" })))));
  say("a token that is not one", await brief(await nobody.ask("/hooks/nope", post("", "{}"))));
  say("a body that is not JSON", await brief(await nobody.ask(`/hooks/${token}`, post("", "text=hello"))));
  say("the wrong method", await brief(await nobody.ask(`/hooks/${token}`), ["allow"]));
  say("what was heard", await ada.call("heardAll"));
  // What a route is given.
  say("path parts, the query, a header", await brief(await nobody.ask("/api/echo/one/tw%20o?q=a%26b&q=second", { headers: { "x-agent": "tester" } })));
  say("bytes in, bytes out", await brief(await nobody.ask("/api/raw", { method: "PUT", body: new Uint8Array([0, 255, 7]) }), ["x-length"]));
  say("text in, text out", await brief(await nobody.ask("/api/text", post("", "shout"))));
  say("no body and a status", await brief(await nobody.ask("/api/thing/9", { method: "DELETE" })));
  say("a redirect", await brief(await nobody.ask("/api/thing/9"), ["location"]));
  say("a failure the program made", await brief(await nobody.ask("/api/thing/teapot")));
  say("a route that returns nothing", await brief(await nobody.ask("/api/silent")));
  say("every answer says nosniff and no-store", await brief(await nobody.ask("/api/who"), ["x-content-type-options", "cache-control"]));
  // Who is calling.
  say("`requires signedIn`, with no cookie", await brief(await nobody.ask("/api/me")));
  say("`requires signedIn`, signed in", await brief(await ada.ask("/api/me")));
  say("a cookie that is nobody's", await brief(await nobody.ask("/api/who", { headers: { cookie: "mote_sid=0000" } })));
  // Someone hostile.
  say("a file by its name", await brief(await nobody.ask("/api/docs/readme.md")));
  for (const name of ["..%2fsecret.txt", "%2e%2e%2f%2e%2e%2fb3-outside.txt", "..%5c..%5cb3-outside.txt", "%2fetc%2fpasswd", "..", "%00", "a%2f..%2f..%2fsecret.txt"]) {
    say(`  a name that climbs out (${name})`, await brief(await nobody.ask(`/api/docs/${name}`)));
  }
  say("dots in the address itself are gone before any route sees them (/api/docs/../../server/main.js)", await brief(await nobody.ask("/api/docs/../../server/main.js")));
  say("the back end's own module", await brief(await nobody.ask("/server/main.js")));
  say("an address that cannot be read (%zz)", await brief(await nobody.ask("/api/docs/%zz")));
  say("an empty part is not a name (/api/docs/)", await brief(await nobody.ask("/api/docs/")));
  say("more than the body may be", await brief(await nobody.ask("/api/text", post("", "x".repeat(300000)))));
  say("a line end put into a header", await brief(await nobody.ask("/api/header?v=a%0d%0aset-cookie:%20mote_sid=stolen"), ["x-said", "set-cookie"]));
  say("a slash written %2f does not reach a call past its checks", await brief(await nobody.ask("/rpc%2fnoteAdded", post("", '["x"]'))));
  // What was there before is still there.
  say("the page", await brief(await nobody.ask("/")));
  say("an address of the page's", await brief(await nobody.ask("/some/place")));
  say("a file that ships", await brief(await nobody.ask("/hello.txt")));
  say("a call", await nobody.call("noteSecrets").then((v) => v.length));
};

// The wire for a value with bytes in it, written here from its description in
// docs/back-end.md and not from the runtime: 4 bytes of length, a JSON head
// {j: the value with none where bytes stand, b: [[path, length]…]}, the runs.
const pack = (value, runs = []) => {
  const walk = (v, path) => {
    if (v instanceof Uint8Array) return runs.push([path, v]), null;
    if (Array.isArray(v)) return v.map((x, i) => walk(x, [...path, i]));
    if (v && typeof v == "object") return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, walk(x, [...path, k])]));
    return v;
  };
  const j = walk(value, []);
  return frame({ j, b: runs.map(([path, run]) => [path, run.length]) }, runs.map((r) => r[1]));
};
const frame = (head, runs) => {
  const text = new TextEncoder().encode(JSON.stringify(head));
  const out = new Uint8Array(4 + text.length + runs.reduce((n, r) => n + r.length, 0));
  new DataView(out.buffer).setUint32(0, text.length);
  out.set(text, 4);
  let at = 4 + text.length;
  for (const r of runs) out.set(r, at), (at += r.length);
  return out;
};
const unpack = (data) => {
  const n = new DataView(data.buffer, data.byteOffset).getUint32(0);
  const head = JSON.parse(new TextDecoder().decode(data.subarray(4, 4 + n)));
  let at = 4 + n;
  for (const [path, length] of head.b) {
    let where = head;
    let key = "j";
    for (const step of path) (where = where[key]), (key = step);
    where[key] = data.subarray(at, at + length);
    at += length;
  }
  return head.j;
};
// A call whose arguments are sent as given: a binary body, or any other.
const raw = async (p, fn, body, type = "application/x-mote-bytes") => {
  const r = await p.ask(`/rpc/${fn}`, { method: "POST", body, headers: { "content-type": type } });
  const binary = (r.headers.get("content-type") ?? "").startsWith("application/x-mote-bytes");
  const answer = binary ? unpack(new Uint8Array(await r.arrayBuffer())) : await r.json();
  return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
};
const shown = (v) => (v instanceof Uint8Array ? `bytes(${[...v.subarray(0, 6)].join(" ")}${v.length > 6 ? ` … ${v.length} in all` : ""})` : v);
const deep = (v) => JSON.stringify(v, (k, x) => (x instanceof Uint8Array ? shown(x) : x && x.type == "Buffer" ? "?" : x));

parts["bytes cross to and from a server fn"] = async ({ say, ada, bob, nobody }) => {
  const b = new Uint8Array([1, 2, 3, 250, 251, 252, 0, 9]);
  say("bytes in, the same bytes out", shown(await raw(nobody, "bytesEcho", pack([b]))));
  say("bytes beside text", await raw(nobody, "bytesSize", pack(["a label", b])));
  say("bytes inside a record and a list, and back", deep(await raw(nobody, "bytesInside", pack([{ name: "parcel", data: b, parts: [new Uint8Array([7, 7])] }]))));
  say("no bytes where they may be none: plain JSON still", await nobody.call("bytesMaybe", [null]));
  const big = new Uint8Array(150000).map((_, i) => i % 251);
  const back = await raw(nobody, "bytesEcho", pack([big]));
  say("150 000 bytes, there and back", back.length == big.length && back.every((x, i) => x == big[i]) ? "the same" : "NOT the same");
  // A model on the back end keeps bytes, and its rows carry them.
  const t = await raw(ada, "Thumb.add", pack([{ name: "dot", data: new Uint8Array([137, 80, 78, 71]) }]));
  say("a row with bytes, added", deep({ name: t.name, data: t.data }));
  say("the row, found by someone else", deep((await raw(bob, "Thumb.find", JSON.stringify([{}]), "application/json")).map((r) => r.data)));
  // Someone hostile.
  say("bytes sent as a list of numbers", await nobody.call("bytesEcho", [[1, 2, 3]]));
  say("bytes sent as text", await nobody.call("bytesEcho", ["AQID"]));
  say("bytes sent as a record that looks like them", await nobody.call("bytesEcho", [{ 0: 1, 1: 2, length: 2 }]));
  say("a number where bytes are to be, in a binary body", await raw(nobody, "bytesSize", pack([b, b])));
  say("a run with a path that leads nowhere", await raw(nobody, "bytesEcho", frame({ j: [null], b: [[[3], 2]] }, [b])));
  say("a path through what every record has (__proto__)", await raw(nobody, "bytesEcho", frame({ j: [null], b: [[["__proto__", "polluted"], 2]] }, [b])));
  say("  and nothing was put there", String({}.polluted));
  say("a run put where a value already stands", await raw(nobody, "bytesSize", frame({ j: ["label", null], b: [[[0], 2], [[1], 2]] }, [b])));
  say("a run longer than the body", await raw(nobody, "bytesEcho", frame({ j: [null], b: [[[0], 999999]] }, [b])));
  say("a length that is not one", await raw(nobody, "bytesEcho", frame({ j: [null], b: [[[0], -1]] }, [b])));
  say("a head longer than the body", await raw(nobody, "bytesEcho", new Uint8Array([255, 255, 255, 255, 1, 2])));
  say("a head that is not JSON", await raw(nobody, "bytesEcho", new Uint8Array([0, 0, 0, 2, 1, 2])));
  say("more than a call may be sent", await raw(nobody, "bytesEcho", pack([new Uint8Array(250000)])));
  say("bytes to a call that takes text", await raw(nobody, "noteMaybe", pack([b])));
};

parts["mail, through a mail service's own API"] = async ({ say, ada, nobody }) => {
  // The service, stood in for: it keeps what it is sent, and refuses one address.
  const { createServer } = await import("node:http");
  const got = [];
  const service = createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      const mail = JSON.parse(body || "{}");
      got.push(`${req.method} ${req.url} | ${req.headers.authorization} | ${req.headers["content-type"]} | ${JSON.stringify(mail).replace(/join\/[0-9a-f]+/, "join/<a code>")}`);
      const refused = String(mail.to).startsWith("bounce");
      res.writeHead(refused ? 422 : 200, { "content-type": "application/json" });
      res.end(JSON.stringify(refused ? { message: "no such mailbox" } : { id: `mail-${got.length}` }));
    });
  });
  await new Promise((ok) => service.listen(Number(process.env.BACKEND3_MAIL_PORT ?? 5751), ok));
  say("an invitation is sent: what the fn gives", await ada.call("invite", ["cy@example.test"]));
  say("  what the service was sent", got);
  say("the service refuses one", await ada.call("invite", ["bounce@example.test"]));
  say("an address that is not one never reaches it", `${await ada.call("invite", ["no address"])} (${got.length} sent so far)`);
  say("nobody signed in", await nobody.call("invite", ["cy@example.test"]));
  await new Promise((ok) => service.close(ok));
  service.closeAllConnections?.();
  say("the service is down", await ada.call("invite", ["cy@example.test"]));
};

parts["how much a page is given at once"] = async ({ say, ada, nobody }) => {
  say("the back end's own code adds 1005 rows, and finds them all", await ada.call("crumbsMade", [1005]));
  const n = async (args) => { const got = await nobody.call("Crumb.find", args); return Array.isArray(got) ? `${got.length} rows` : got; };
  say("a page's find with no limit", await n([{}]));
  say("  with an order and no limit", await n([{}, { order: "n desc" }]));
  say("  with limit: 1005", await n([{}, { limit: 1005 }]));
  say("  with last: 3", await n([{}, { last: 3 }]));
  say("  with limit: 10000", await n([{}, { limit: 10000 }]));
  say("  with limit: 10001", await n([{}, { limit: 10001 }]));
  say("  with last: 20000", await n([{}, { last: 20000 }]));
  say("  the next page after the first thousand", await n([{}, { order: "n", after: (await nobody.call("Crumb.find", [{}, { order: "n" }])).at(-1) }]));
  say("count is of them all", await nobody.call("Crumb.count", [{}]));
  say("a filter's list of 1000 values", await n([{ n: Array.from({ length: 1000 }, (_, i) => i) }]));
  say("a filter's list of 1001 values", await n([{ n: Array.from({ length: 1001 }, (_, i) => i) }]));
};

// A line to the back end, as someone: every value it is sent, by the id asked under.
const line = async (p) => {
  const ws = new WebSocket(`ws://localhost:${process.env.BACKEND3_PORT ?? 5750}/live`, { headers: p.cookie ? { cookie: p.cookie } : {} });
  await new Promise((ok) => (ws.onopen = ok));
  const told = [];
  ws.onmessage = (m) => told.push(JSON.parse(m.data));
  return { told, ask: (id, n, a) => ws.send(JSON.stringify({ t: "sub", id, n, a })), close: () => ws.close() };
};

parts["a write that another model's read rule looks into tells whom it is about"] = async ({ say, ada, bob, person, sleep }) => {
  const cy = await person().join("cy");
  const den = await ada.call("Channel.add", [{ name: "another den", private: true }]);
  await ada.call("Seat.add", [{ channel: den.id, who: ada.id }]);
  await ada.call("fileMade", [den.id, "seen by those with a seat"]);
  const lines = { ada: await line(ada), bob: await line(bob), cy: await line(cy) };
  for (const l of Object.values(lines)) l.ask(1, "Attachment.find", [{ channel: den.id }]);
  await sleep(300);
  const heard = () => Object.entries(lines).map(([who, l]) => `${who} ${l.told.map((m) => (m.t == "val" ? `${m.v.length} row${m.v.length == 1 ? "" : "s"}` : m.e)).join(", ") || "nothing"}`).join(" · ");
  say("each keeps the den's attachments: what each was sent at first", heard());
  for (const l of Object.values(lines)) l.told.length = 0;
  const seat = await ada.call("Seat.add", [{ channel: den.id, who: bob.id }]);
  await sleep(300);
  say("bob is given a seat: who is sent a new value", heard());
  for (const l of Object.values(lines)) l.told.length = 0;
  await ada.call("Seat.del", [seat.id]);
  await sleep(300);
  say("bob's seat is taken back", heard());
  for (const l of Object.values(lines)) l.told.length = 0;
  await ada.call("fileMade", [den.id, "a second one"]);
  await sleep(300);
  say("an attachment is added (a write to the model itself)", heard());
  for (const l of Object.values(lines)) l.close();
};

parts["a filter's any: one of several filters"] = async ({ say, ada, bob, nobody, sleep }) => {
  const ns = async (p, model, args) => { const got = await p.call(`${model}.find`, args); return Array.isArray(got) ? got.map((r) => r.n ?? r.text ?? r.file?.name).join(" ") || "nothing" : got; };
  say("either of two, and a field beside them", await ns(nobody, "Crumb", [{ kind: "plain", any: [{ n: 3 }, { n: { before: 2 } }] }, { order: "n" }]));
  say("  counted", await nobody.call("Crumb.count", [{ any: [{ n: [7, 8] }, { n: { between: [100, 102] } }] }]));
  say("  none of no filters", await ns(nobody, "Crumb", [{ any: [] }]));
  say("  one whose filters are all empty is every row (the first thousand)", (await nobody.call("Crumb.find", [{ any: [{}] }])).length);
  // The read rule is around the whole of it: an `any` does not reach past the rule.
  const den = await ada.call("Channel.add", [{ name: "a den for any", private: true }]);
  await ada.call("Seat.add", [{ channel: den.id, who: ada.id }]);
  await ada.call("fileMade", [den.id, "private"]);
  say("an outsider asks for a private channel's rows, or any at all", await ns(bob, "Attachment", [{ any: [{ channel: den.id }, {}] }]));
  say("  one with a seat asks the same", await ns(ada, "Attachment", [{ any: [{ channel: den.id }, {}] }]));
  say("a hidden field inside it", await ns(bob, "Note", [{ any: [{ secret: "s3cret" }] }]));
  say("an any inside an any", await ns(bob, "Crumb", [{ any: [{ any: [{ n: 1 }] }] }]));
  say("an any that is not a list", await ns(bob, "Crumb", [{ any: { n: 1 } }]));
  say("more filters than it may hold", await ns(bob, "Crumb", [{ any: Array.from({ length: 21 }, (_, i) => ({ n: i })) }]));
  say("removing by it, where the rule lets nothing be removed", await bob.call("Msg.del", [{ any: [{ text: "hello" }, { pinned: true }] }]));
  // A value kept on it follows the rows that pass either.
  const room = await ada.call("Room.add", [{ name: "any room" }]);
  const l = await line(bob);
  l.ask(1, "Msg.find", [{ room: room.id, any: [{ text: "alpha" }, { pinned: true }] }]);
  await sleep(200);
  l.told.length = 0;
  await ada.call("Msg.add", [{ room: room.id, text: "alpha" }]);
  const beta = await ada.call("Msg.add", [{ room: room.id, text: "beta" }]);
  await sleep(200);
  await bob.call("Msg.set", [beta.id, { pinned: true }]);
  await sleep(200);
  say("a live value on it: told when a row comes to pass one of them", l.told.map((m) => m.v.map((r) => r.text).join("+")).join(", then "));
  l.close();
};

parts["a rule follows a reference one step more"] = async ({ say, ada, bob, person, sleep }) => {
  const dee = await person().join("dee");
  const [here, there] = [await ada.call("Space.add", [{ name: "here" }]), await ada.call("Space.add", [{ name: "there" }])];
  await ada.call("Joined.add", [{ space: here.id, who: ada.id }]);
  await bob.call("Joined.add", [{ space: there.id, who: bob.id }]);
  const board = await ada.call("Board.add", [{ space: here.id, name: "plans" }]);
  const card = await ada.call("Card.add", [{ board: board.id, text: "ship it" }]);
  const sees = async (p) => { const got = await p.call("Card.find", [{}]); return Array.isArray(got) ? got.map((c) => c.text).join(", ") || "nothing" : got; };
  say("a card is read by whoever joined the space its board is in: one who did", await sees(ada));
  say("  one who joined another space", await sees(bob));
  say("  one who joined none", await sees(dee));
  say("an outsider gets it by its key", await bob.call("Card.get", [card.id]));
  say("an outsider rewords it", await bob.call("Card.set", [card.id, { text: "mine now" }]));
  say("an outsider adds a card to the board", await bob.call("Card.add", [{ board: board.id, text: "sneaked in" }]));
  say("someone joins a space on another's behalf", await bob.call("Joined.add", [{ space: here.id, who: dee.id }]));
  // Kept values follow both steps: who joined, and where the board is.
  const lines = { bob: await line(bob), dee: await line(dee) };
  for (const l of Object.values(lines)) l.ask(1, "Card.find", [{}]);
  await sleep(250);
  const heard = () => { const said = Object.entries(lines).map(([who, l]) => `${who} ${l.told.map((m) => (m.t == "val" ? m.v.map((c) => c.text).join("+") || "none" : m.e)).join(", ") || "not told"}`).join(" · "); for (const l of Object.values(lines)) l.told.length = 0; return said; };
  say("two who see no card keep the list: at first", heard());
  await dee.call("Joined.add", [{ space: here.id, who: dee.id }]);
  await sleep(250);
  say("dee joins the space", heard());
  say("  and rewords the card", (await dee.call("Card.set", [card.id, { text: "ship it soon" }])).text);
  await sleep(250);
  say("  which those who see it are told", heard());
  await ada.call("boardMoved", [board.id, there.id]);
  await sleep(250);
  say("the board is moved to the other space", heard());
  say("  what each sees now", `ada ${await sees(ada)} · bob ${await sees(bob)} · dee ${await sees(dee)}`);
  for (const l of Object.values(lines)) l.close();
};

parts["files: sent by the page, served through the row that holds them"] = async ({ say, ada, bob, nobody, data, person }) => {
  const { readdirSync, existsSync } = await import("node:fs");
  // (How many files are kept: in the data folder's `files/`; or, run with the files in a store
  // (FILES_STORE: tests/all.sh real_files_store), the keys the store holds, once they have
  // stopped changing: a row's file is taken out of a store just after its turn is kept.)
  const inStore = async () => (await (await fetch(`${process.env.FILES_STORE}/_s3/keys`)).json()).keys.length;
  const settled = async () => {
    let last = await inStore();
    for (let same = 0; same < 5; ) {
      await new Promise((ok) => setTimeout(ok, 100));
      const now = await inStore();
      same = now == last ? same + 1 : 0;
      last = now;
    }
    return last;
  };
  const kept = async () => (process.env.FILES_STORE ? settled() : existsSync(`${data}/files`) ? readdirSync(`${data}/files`).length : 0);
  // A file sent as the page sends one: `POST /file?name=…`, the body as it is.
  const send = async (p, name, body, headers = {}) => {
    const r = await p.ask(`/file?name=${encodeURIComponent(name)}`, { method: "POST", body, headers, duplex: "half" });
    const answer = await r.json().catch(() => ({ e: "(no words)" }));
    return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
  };
  const got = async (p, url, options = {}, headers = []) => {
    const r = await p.ask(url, options);
    const body = new Uint8Array(await r.arrayBuffer());
    const more = headers.map((h) => `${h}: ${r.headers.get(h)}`).join(" | ");
    return `${r.status} ${r.status < 300 ? `${body.length} bytes${body.length && body.length < 12 ? ` (${[...body].join(" ")})` : ""}` : new TextDecoder().decode(body)}${more ? ` [${more}]` : ""}`;
  };
  const png = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 1, 2, 3, 4, 5, 6, 7, 8]);
  const den = await ada.call("Channel.add", [{ name: "private den", private: true }]);
  await ada.call("Seat.add", [{ channel: den.id, who: ada.id }]);
  const open = await ada.call("Channel.add", [{ name: "the square" }]);

  const sent = await send(ada, "cat.png", png, { "content-type": "text/html" });
  say("a file sent: what the page gets back (its type is from its name, whatever the page says)", { ...sent, id: sent.id?.length == 32 ? "<an id>" : sent.id });
  say("a file sent by nobody", await send(nobody, "cat.png", png));
  const row = await ada.call("Attachment.add", [{ channel: den.id, file: { id: sent.id, name: "evil.html", type: "text/html", size: 1 } }]);
  if (typeof row == "string") return say("the row was refused", row);
  say("a row takes it: what the row keeps is the back end's record, not what the page said of it", { ...row.file, id: "<an id>", url: row.file.url.replace(row.id, "<key>") });
  const url = row.file.url;
  say("whoever may read the row is sent it", await got(ada, url, {}, ["content-type", "content-disposition", "x-content-type-options", "cache-control", "accept-ranges", "content-security-policy", "cross-origin-resource-policy"]));

  // Someone hostile: an outsider of a private channel.
  say("an outsider who has the address", await got(bob, url));
  say("nobody, with the address", await got(nobody, url));
  say("an outsider who says they have it already (If-None-Match)", await got(bob, url, { headers: { "if-none-match": `"${sent.id}"` } }));
  say("an outsider asking for a piece of it (Range)", await got(bob, url, { headers: { range: "bytes=0-3" } }));
  say("the file's own id in place of the row's key", await got(bob, `/file/Attachment/${sent.id}/file`));
  say("the file's id as an address of its own", await got(bob, `/file/${sent.id}`));
  say("a field that is not a file", await got(ada, `/file/Attachment/${row.id}/note`));
  say("a model that is not one", await got(ada, `/file/Nope/${row.id}/file`));
  say("a name every record has, for the model and for the field", `${await got(ada, `/file/constructor/${row.id}/file`)} · ${await got(ada, `/file/Attachment/${row.id}/constructor`)}`);
  say("the name at the end is for show: another one there changes nothing", await got(ada, `${url.split("/").slice(0, 5).join("/")}/..%2f..%2fapp.sqlite`, {}, ["content-type"]));
  say("climbing out by the key", await got(ada, `/file/Attachment/..%2f..%2fapp.sqlite/file`));
  // (This back end's data folder is inside the folder its page is served from: the worst place for it.)
  for (const path of ["/data/app.sqlite", "/data/mote_auth.sqlite", `/data/files/${sent.id}`, "/data/", "/data/docs/readme.md", "/file/../data/app.sqlite", "/data%2fapp.sqlite", "/hello.txt/../data/app.sqlite"]) {
    say(`what is kept is not served as a file (${path.replace(sent.id, "<the file's id>")})`, await got(bob, path));
  }
  const fresh = await send(ada, "fresh.png", png);
  const mine = await bob.call("Attachment.add", [{ channel: open.id, file: { id: sent.id } }]);
  say("an outsider puts the file's id in a row of their own, to read it through that row", mine);
  say("an outsider takes a file someone else sent and no row has taken yet", await bob.call("Attachment.add", [{ channel: open.id, file: { id: fresh.id } }]));
  await bob.call("Profile.add", [{}]);
  say("the same through a change", await bob.call("Profile.set", [bob.id, { photo: { id: sent.id } }]));
  say("an outsider adds to the private channel", await bob.call("Attachment.add", [{ channel: den.id, file: { id: (await send(bob, "b.png", png)).id } }]));
  say("a file that is not a record with an id", await ada.call("Attachment.add", [{ channel: den.id, file: "cat.png" }]));
  say("an id that never was", await ada.call("Attachment.add", [{ channel: den.id, file: { id: "0".repeat(32) } }]));
  // The rule decides, each time.
  const seat = await ada.call("Seat.add", [{ channel: den.id, who: bob.id }]);
  say("given a seat, the outsider is sent it", await got(bob, url));
  await ada.call("Seat.del", [seat.id]);
  say("the seat taken back: not found again, also to a browser that kept it", await got(bob, url, { headers: { "if-none-match": `"${sent.id}"` } }));

  // Pieces, and what a browser does with a file.
  say("the first four bytes", await got(ada, url, { headers: { range: "bytes=0-3" } }, ["content-range", "content-length"]));
  say("from the twelfth on", await got(ada, url, { headers: { range: "bytes=12-" } }, ["content-range"]));
  say("the last two", await got(ada, url, { headers: { range: "bytes=-2" } }, ["content-range"]));
  say("past its end", await got(ada, url, { headers: { range: "bytes=99-" } }, ["content-range"]));
  say("an end before its start", await got(ada, url, { headers: { range: "bytes=5-2" } }, ["content-range"]));
  say("two pieces at once: the whole file", await got(ada, url, { headers: { range: "bytes=0-1,4-5" } }));
  say("HEAD", await got(ada, url, { method: "HEAD" }, ["content-length", "etag"].slice(0, 1)));
  say("a browser that has it already", await got(ada, url, { headers: { "if-none-match": `"${sent.id}"` } }));
  say("as a download", await got(ada, `${url}?download`, {}, ["content-disposition"]));
  for (const [name, body] of [["evil.html", "<script>alert(document.cookie)</script>"], ["drawing.svg", "<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>"], ["paper.pdf", "%PDF-1.4"], ["notes.txt", "plain words"], ["film.mp4", "0000"], ["résumé \"final\".PDF", "%PDF"], ["../../etc/passwd", "root"], ["no end", "?"], ["x.png\r\nset-cookie: a=b", "p"]]) {
    const f = await send(ada, name, body);
    const a = await ada.call("Attachment.add", [{ channel: open.id, file: f }]);
    say(`  ${JSON.stringify(name)} is kept as ${JSON.stringify(a.file.name)}`, await got(nobody, a.file.url, {}, ["content-type", "content-disposition", "content-security-policy"]));
  }

  // Sizes.
  const large = new Uint8Array(2500000).map((_, i) => (i * 7) % 256);
  const big = await ada.call("Attachment.add", [{ channel: open.id, file: await send(ada, "large.bin", large) }]);
  const back = new Uint8Array(await (await nobody.ask(big.file.url)).arrayBuffer());
  say("2.5 MB, there and back", back.length == large.length && back.every((x, i) => x == large[i]) ? `the same ${big.file.size} bytes` : "NOT the same");
  const before = await kept();
  say("more than a file may be", await send(ada, "huge.bin", new Uint8Array(3100000)));
  // (Sent in pieces with no length said first: it is stopped on the way.)
  const pieces = new ReadableStream({ pull(c) { (this.n = (this.n ?? 0) + 1) > 40 ? c.close() : c.enqueue(new Uint8Array(100000)); } });
  say("more than a file may be, its length not said first", await send(ada, "huge.bin", pieces).catch((e) => `the line was closed (${e.cause?.code ?? e.message})`));
  await new Promise((ok) => setTimeout(ok, 200));
  say("  what either left in the folder", (await kept()) - before);

  // What the row lets go, goes.
  say("the back end's own code keeps a file", await ada.call("fileMade", [den.id, "made by a server fn"]).then((a) => `${a.file.name}, ${a.file.type}, ${a.file.size} bytes`));
  const made = (await ada.call("Attachment.find", [{ channel: den.id }])).find((a) => a.file.name == "made here.txt");
  say("  and reads it", await ada.call("fileRead", [made.id]));
  say("  an outsider asking the same fn (it does not ask as them: a `server fn` is trusted)", await bob.call("fileRead", [made.id]));
  let count = await kept();
  say("a row changed with the file it already has", (await ada.call("Attachment.set", [row.id, { file: row.file, note: "still here" }])).file.name + `, files gone: ${count - (await kept())}`);
  say("a change refused by a check leaves its new file to be used again", await ada.call("Attachment.set", [row.id, { file: fresh, note: "x".repeat(200) }]));
  const swapped = await ada.call("Attachment.set", [row.id, { file: fresh }]);
  say("a row given another file: the old one's bytes go", `${swapped.file.name}, files gone: ${count - (await kept())}`);
  say("  the row's address now gives the new one", await got(ada, swapped.file.url, { headers: { "if-none-match": `"${sent.id}"` } }, ["content-disposition"]));
  count = await kept();
  say("an outsider removes the row", await bob.call("Attachment.del", [row.id]));
  say("its author removes it", `${await ada.call("Attachment.del", [row.id])}, files gone: ${count - (await kept())}, its address: ${await got(ada, swapped.file.url)}`);
  await ada.call("Profile.add", [{}]);
  const face = await ada.call("Profile.set", [ada.id, { photo: await send(ada, "face.png", png) }]);
  count = await kept();
  say("a file that may be none, set to none", `${(await ada.call("Profile.set", [ada.id, { photo: null }])).photo}, files gone: ${count - (await kept())}, its address: ${await got(ada, face.photo.url)}`);
  count = await kept();
  const inOpen = (await ada.call("Attachment.count", [{ channel: open.id }]));
  say("a channel removed takes its attachments, and their files", `${await ada.call("Channel.del", [open.id])} channel, ${inOpen} attachments, files gone: ${count - (await kept())}`);
  say("a file sent and never taken waits (it is swept after an hour)", (await send(ada, "waiting.png", png)).name);
};
