// A bad network, for tests: stands between a page and its back end and makes
// the line slow, lossy or dead, on purpose.
//
//   node tests/slowproxy.mjs <port to listen on> <port of the back end>
//
// Everything is passed on as it is (calls, files, the page itself, the open
// line's WebSocket) until it is told otherwise. It is told at its own address,
// which is never passed on:
//
//   POST /__proxy   {up, down, cut, hold, rules, clear}   (JSON; any of them)
//   GET  /__proxy   what it is set to, and what it has seen
//
//   up, down   ms added to everything going to the back end, and coming from it
//              (a call's round trip grows by up + down; so does a message on the
//              open line each way)
//   cut        true: the line is dead. Every request's connection is closed with
//              no answer, the open lines are closed, and no new one opens.
//   hold       true: what the open line carries is kept, both ways, until false
//   rules      [{match, times, lose | status}…]: for a request whose path holds
//              `match`, `times` times (1 unless said):
//                lose: "answer"   the back end is asked and answers, and the
//                                 answer is thrown away: the connection closes
//                lose: "request"  the connection closes, the back end never asked
//                status: 503      answered so here, the back end never asked
//                                 (`headers`: sent with it, {"retry-after": "1"})
//                wait: ms         held that much longer before it is passed on
//                late: ms         its answer held that much longer on the way back
//   clear      true: forget the rules and what was seen
//
// What it has seen (`seen`): one line a request, {path, call, did}: `call` is
// the id the page sent (`x-mote-call`), `did` what became of it ("waiting"
// until it is known, then "passed", "lost answer", "lost request",
// "status 503", "cut", "no back end").
//
// It uses nothing but node:http and node:net. (Run it with Node: Bun's
// node:http does not hand an upgraded connection's bytes on, and the open
// line would stay silent.)
import http from "node:http";
import net from "node:net";

const [listen, target] = process.argv.slice(2).map(Number);
const state = { up: 0, down: 0, cut: false, hold: false, rules: [] };
let seen = [];
const lines = new Set();
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const body = (req) =>
  new Promise((ok) => {
    const parts = [];
    req.on("data", (part) => parts.push(part));
    req.on("end", () => ok(Buffer.concat(parts)));
    req.on("error", () => ok(Buffer.concat(parts)));
  });
// The rule a request meets, used up by one.
const ruleFor = (path) => {
  const at = state.rules.findIndex((rule) => path.includes(rule.match ?? "") && (rule.times ?? 1) > 0);
  if (at < 0) return null;
  const rule = state.rules[at];
  rule.times = (rule.times ?? 1) - 1;
  return rule;
};

const server = http.createServer(async (req, res) => {
  if (req.url.startsWith("/__proxy")) {
    if (req.method == "POST") {
      const said = JSON.parse((await body(req)).toString() || "{}");
      if (said.clear) {
        state.rules = [];
        seen = [];
      }
      for (const name of ["up", "down", "cut", "hold", "rules"]) if (name in said) state[name] = said[name];
      if (state.cut) for (const line of lines) line.end();
      if (!state.hold) for (const line of lines) line.flush();
    }
    res.writeHead(200, { "content-type": "application/json", "access-control-allow-origin": "*" });
    return res.end(JSON.stringify({ ...state, seen }));
  }
  const note = { path: req.url, call: req.headers["x-mote-call"] ?? "", did: "waiting" };
  seen.push(note);
  const sent = await body(req);
  if (state.cut) {
    note.did = "cut";
    return req.socket.destroy();
  }
  const rule = ruleFor(req.url);
  if (rule?.lose == "request") {
    note.did = "lost request";
    return req.socket.destroy();
  }
  if (rule?.status) {
    note.did = "status " + rule.status;
    res.writeHead(rule.status, { "content-type": "text/plain", ...(rule.headers ?? {}) });
    return res.end("the proxy said so");
  }
  await sleep(state.up + (rule?.wait ?? 0));
  const ask = http.request({ host: "127.0.0.1", port: target, method: req.method, path: req.url, headers: req.headers }, async (answer) => {
    const got = await body(answer);
    await sleep(state.down + (rule?.late ?? 0));
    if (rule?.lose == "answer" || state.cut) {
      note.did = state.cut ? "cut" : "lost answer";
      return req.socket.destroy();
    }
    note.did = "passed";
    res.writeHead(answer.statusCode, answer.headers);
    res.end(got);
  });
  ask.on("error", () => {
    note.did = "no back end";
    req.socket.destroy();
  });
  ask.end(sent);
});

// The open line: bytes both ways, each chunk after its delay and in its order, kept while `hold`.
server.on("upgrade", (req, socket, head) => {
  if (state.cut) return socket.destroy();
  const far = net.connect(target, "127.0.0.1");
  const waiting = [];
  let last = 0;
  const pass = (to, chunk, ms) => {
    const at = Math.max(last, Date.now() + ms);
    last = at;
    setTimeout(() => {
      if (state.hold) waiting.push([to, chunk]);
      else if (!to.destroyed) to.write(chunk);
    }, at - Date.now());
  };
  const line = {
    end: () => {
      socket.destroy();
      far.destroy();
    },
    flush: () => {
      for (const [to, chunk] of waiting.splice(0)) if (!to.destroyed) to.write(chunk);
    },
  };
  lines.add(line);
  far.on("connect", () => {
    let text = `${req.method} ${req.url} HTTP/1.1\r\n`;
    for (let i = 0; i < req.rawHeaders.length; i += 2) text += `${req.rawHeaders[i]}: ${req.rawHeaders[i + 1]}\r\n`;
    far.write(text + "\r\n");
    if (head?.length) far.write(head);
  });
  socket.on("data", (chunk) => pass(far, chunk, state.up));
  far.on("data", (chunk) => pass(socket, chunk, state.down));
  const done = () => {
    lines.delete(line);
    line.end();
  };
  for (const one of [socket, far]) {
    one.on("close", done);
    one.on("error", done);
  }
});
server.listen(listen, "127.0.0.1");
