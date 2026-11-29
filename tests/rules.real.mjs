// tests/rules/app.mote, asked by three people and by nobody: rules a model's lines and
// a `requires` share, `requires anyone`, a rule over a shape's field, a `live` value and a
// route under a rule, and what someone hostile sends. (bun tests/rules.real.mjs <port>)
const base = `http://localhost:${process.argv[2]}`;
const out = [];
const say = (what, got) => out.push(`${what}: ${got}`);

function person() {
  const jar = new Map();
  const cookie = () => [...jar].map(([k, v]) => `${k}=${v}`).join("; ");
  const call = async (name, args = []) => {
    const r = await fetch(`${base}/rpc/${name}`, { method: "POST", headers: { "content-type": "application/json", cookie: cookie() }, body: JSON.stringify(args) });
    for (const c of r.headers.getSetCookie()) {
      const [k, v] = c.split(";")[0].split("=");
      if (v) jar.set(k, v);
      else jar.delete(k);
    }
    const j = await r.json().catch(() => null);
    call.last = j;
    return `${r.status} ${j?.e ?? JSON.stringify(j?.v)}`.replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "<id>");
  };
  call.cookie = cookie;
  return call;
}
// The open line, as a page keeps a value on it: what it is sent for one subscription.
function line(who) {
  const ws = new WebSocket(base.replace("http", "ws") + "/live", { headers: { cookie: who.cookie() } });
  const got = [];
  ws.onmessage = (m) => got.push(JSON.parse(m.data));
  const open = new Promise((ok) => (ws.onopen = ok));
  return {
    got,
    sub: async (id, n, a) => {
      await open;
      ws.send(JSON.stringify({ t: "sub", id, n, a }));
    },
    next: async (count) => {
      for (let i = 0; i < 100 && got.length < count; i++) await new Promise((r) => setTimeout(r, 20));
      const m = got[count - 1];
      return m ? (m.t == "val" ? `val ${JSON.stringify(m.v)}` : `${m.t} ${m.e} (${m.k})`) : "nothing";
    },
    close: () => ws.close(),
  };
}

const ada = person(), bo = person(), cy = person(), nobody = person();
await ada("auth.signUp", ["ada@den.test", "password1"]);
await bo("auth.signUp", ["bo@den.test", "password1"]);
await cy("auth.signUp", ["cy@den.test", "password1"]);
const adaId = ada.last.v.id;
await ada("Member.add", [{ channel: "den" }]);
await bo("Member.add", [{ channel: "den" }]);
await nobody("promote", ["den", adaId]);
out.push("-- ada is the den's admin, bo a member, cy in no channel");

out.push("-- a model's line that names a rule");
say("bo adds a message (add if member(channel))", await bo("Message.add", [{ channel: "den", text: "b: hello" }]));
const boMsg = bo.last.v.id;
say("cy adds one", await cy("Message.add", [{ channel: "den", text: "c: let me in" }]));
say("cy reads the den's", await cy("Message.find", [{ channel: "den" }]));
say("bo reads them", (await bo("Message.find", [{ channel: "den" }])));
say("bo pins his own (change pinned if keeper(channel))", await bo("Message.set", [boMsg, { pinned: true }]));
say("ada pins it", (await ada("Message.set", [boMsg, { pinned: true }])));
say("bo removes his own message (from == me || admin)", await bo("Message.del", [boMsg]));
await bo("Message.add", [{ channel: "den", text: "b: again" }]);
say("ada, an admin, removes bo's", await ada("Message.del", [bo.last.v.id]));
say("ada reads every member's row (who == me || admin)", JSON.parse((await ada("Member.count", [{}])).slice(4)));
say("bo reads his own alone", JSON.parse((await bo("Member.count", [{}])).slice(4)));

out.push("-- `requires` a test of rules");
await bo("Message.add", [{ channel: "den", text: "b: one" }]);
say("nobody: purge", await nobody("purge", ["den"]));
say("cy: purge", await cy("purge", ["den"]));
say("bo (a member, no admin): purge", await bo("purge", ["den"]));
say("ada: purge of a channel she is not in", await ada("purge", ["attic"]));
say("ada: purge", await ada("purge", ["den"]));
say("nobody: status (requires anyone)", await nobody("status"));
say("cy: post, a shape's field handed to the rule", await cy("post", [{ channel: "den", text: "c: hi" }]));
say("bo: post", await bo("post", [{ channel: "den", text: "b: hi" }]));
say("nobody: tryBeta (a rule that asks nothing of who is calling), flag off", await nobody("tryBeta"));
say("bo: flag", await bo("flag", [true]));
await ada("flag", [true]);
say("nobody: tryBeta, flag on", await nobody("tryBeta"));
say("ada: count, loud (quiet || !admin)", await ada("count", ["den", false]));
say("ada: count, quiet", await ada("count", ["den", true]));
say("bo: count, loud", await bo("count", ["den", false]));

out.push("-- what someone hostile sends");
say("a record where the rule is handed an id", await bo("purge", [{ channel: "den" }]));
say("a list", await bo("post", [{ channel: ["den"], text: "x" }]));
say("a number", await bo("count", [7, true]));
say("text that would be SQL", await bo("purge", ["den' OR '1'='1"]));
say("no argument at all", await ada("purge", []));
say("one too many", await ada("purge", ["den", "attic"]));
say("a `me` of one's own choosing changes nothing", await cy("post", [{ channel: "den", text: "x", me: adaId, who: adaId }]));

out.push("-- a `live` value under a rule");
const cyLine = line(cy), boLine = line(bo), noLine = line(nobody);
await cyLine.sub(1, "feed", ["den"]);
say("cy keeps the den's feed", await cyLine.next(1));
await noLine.sub(1, "feed", ["den"]);
say("nobody keeps it", await noLine.next(1));
await boLine.sub(1, "feed", ["den"]);
say("bo keeps it", await boLine.next(1));
await ada("post", [{ channel: "den", text: "a: news" }]);
say("ada posts: bo's line", await boLine.next(2));
say("cy's line was sent nothing more", cyLine.got.length == 1);
// (Bo leaves the channel: the rule is asked again at the next run, and says no.)
await ada("Member.count", [{ channel: "den" }]);
const sqlite = await import("bun:sqlite");
const db = new sqlite.Database(process.argv[3] + "/app.sqlite");
db.run("delete from Member where role != 'admin'");
db.close();
await ada("post", [{ channel: "den", text: "a: more" }]);
say("bo is no member any more: his line at the next run", await boLine.next(3));
cyLine.close(), boLine.close(), noLine.close();

out.push("-- a route under a rule");
const route = async (who, path) => {
  const r = await fetch(base + path, { headers: { cookie: who.cookie() } });
  return `${r.status} ${JSON.stringify(await r.text())}`;
};
say("nobody", await route(nobody, "/export/den"));
say("cy", await route(cy, "/export/den"));
say("ada", await route(ada, "/export/den"));
say("ada, a channel she is not in", await route(ada, "/export/attic"));
console.log(out.join("\n"));
process.exit(0);
