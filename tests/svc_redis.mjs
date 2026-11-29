// The Redis extension against tests/redis_standin.mjs (tests/all.sh real_svc_redis): the same
// calls over TCP (RESP3), over TLS, and over Upstash's REST API, each giving the same answers;
// then pub/sub, a pop that waits, a dropped connection, a server older than 6, a reply that
// comes a byte at a time, and what went on the wire.
//
//   node tests/svc_redis.mjs <TCP program's port> <TLS program's port> <REST program's port> <stand-in's log>
import fs from "node:fs";

const [tcp, tls, rest, logFile] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (port, path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
let seen = 0;
const lately = () => {
  const all = fs.readFileSync(logFile, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
  const out = all.slice(seen);
  seen = all.length;
  return out;
};

const answers = {};
for (const [name, port] of [["TCP", tcp], ["TLS", tls], ["REST", rest]]) {
  lately();
  answers[name] = await post(port, "/t/common", { prefix: `mote_test_${name}` });
  const wire = lately();
  if (name === "TCP") {
    say("-- over TCP, RESP3");
    for (const l of answers[name]) say(`  ${l}`);
    const hello = wire.find((l) => l.cmd?.[0] === "HELLO");
    say(`  signed in with: ${hello.cmd.join(" ")}; then RESP ${wire.at(-1).resp}`);
    say(`  the scripts run: ${[...new Set(wire.filter((l) => l.eval).map((l) => l.eval))].join(", ")}`);
  } else {
    say(`-- over ${name}: the same answers ${JSON.stringify(answers[name]) === JSON.stringify(answers.TCP)}`);
    if (name === "TLS") say(`  each command over TLS: ${wire.filter((l) => l.cmd).every((l) => l.tls)}`);
    if (name === "REST") say(`  each request with the token: ${wire.every((l) => !l.rest || l.auth === "the token")}, at ${[...new Set(wire.map((l) => l.rest).filter(Boolean))].join(" ")}`);
  }
  await post(port, "/t/clean", { prefix: `mote_test_${name}` });
}

say("-- pub/sub and a pop that waits");
for (const l of await post(tcp, "/t/sub", { prefix: "mote_test_sub" })) say(`  ${l}`);
for (const l of await post(tcp, "/t/wait", { prefix: "mote_test_sub" })) say(`  ${l}`);
say(`  over REST: ${JSON.stringify(await post(rest, "/t/sub", { prefix: "mote_test_sub" }))}`);

say("-- what goes wrong");
say(`  an unknown command: ${JSON.stringify(await post(tcp, "/t/call", { args: ["NOPE", "x"] }))}`);
say(`  the connection dropped before its reply: ${JSON.stringify(await post(tcp, "/t/call", { args: ["MOTE.DROP"] }))}`);
say(`  and the next: ${JSON.stringify(await post(tcp, "/t/call", { args: ["PING"] }))}`);
await post(tcp, "/t/call", { args: ["MOTE.OLD"] });
await post(tcp, "/t/call", { args: ["MOTE.DROP"] });
lately();
say(`  at a server older than 6 (no HELLO): ${JSON.stringify(await post(tcp, "/t/call", { args: ["SET", "mote_test_old", "v"] }))}`);
const wire = lately();
say(`    it signed in with ${wire.filter((l) => l.cmd).map((l) => l.cmd[0]).join(", ")}, and spoke RESP ${wire.at(-1).resp}`);
say(`  every reply a byte at a time: ${JSON.stringify(await post(tcp, "/t/call", { args: ["CLIENT", "SETNAME", "split"] }))} then ${JSON.stringify(await post(tcp, "/t/call", { args: ["GET", "mote_test_old"] }))}`);
await post(tcp, "/t/call", { args: ["DEL", "mote_test_old"] });
const pools = await post(tcp, "/t/pools", {});
say(`  pools: ${pools.map((p) => `size ${p.size}, out ${p.out}`).join(" | ")}`);
