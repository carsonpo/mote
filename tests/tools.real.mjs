// The back end's tools (tests/tools/app.mote), asked directly as any program
// could: `proc`, `fs.folder`, `server start` / `server every` / `detach`,
// `net.send` and `net.stream`. Run twice by tests/all.sh: `first` against a
// back end just started, `again` after it was stopped and started on the same
// data, to see that what was running is taken up again.
//
//   node tools.real.mjs first|again <a folder to work in>
import { mkdirSync, writeFileSync, readFileSync, symlinkSync, rmSync, realpathSync } from "node:fs";
import { upstream } from "./tools.upstream.mjs";

const [phase, workGiven] = process.argv.slice(2);
const base = "http://localhost:5720";
const other = "http://localhost:5721";
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
let cookie = "";
const call = async (fn, args = []) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: cookie ? { cookie } : {} });
  const set = r.headers.get("set-cookie");
  if (set) cookie = set.split(";")[0];
  const answer = await r.json();
  return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
};
const say = (what, got) => {
  for (const line of [].concat(got)) console.log(`${what}: ${line}`);
};
// (What Bun says of a program it cannot find, or a machine it cannot reach, is Bun's wording: only ours is printed.)
const ours = (text, upTo) => String(text).split(upTo)[0] + upTo + " <why>";
const marks = async () => (await call("marks")).filter((m) => m != "tick" && m != "busy");

if (phase == "again") {
  const work = realpathSync(workGiven);
  const id = readFileSync(`${work}/../tools-job.id`, "utf8");
  for (let i = 0; i < 40 && (await call("jobState", [id])) != "done"; i++) await sleep(100);
  say("the job that was running when the back end stopped", await call("jobState", [id]));
  const all = await marks();
  say("it started twice, and the second start took the job up, as nobody", all.filter((m) => m.startsWith("started") || m.startsWith("job done")).join(" | "));
  process.exit(0);
}

// A folder to work in, with links out of it; and something outside that must stay unread.
rmSync(workGiven, { recursive: true, force: true });
mkdirSync(`${workGiven}/repo/notes`, { recursive: true });
mkdirSync(`${workGiven}/outside`);
const work = realpathSync(workGiven);
const repo = `${work}/repo`;
writeFileSync(`${work}/secret.txt`, "the secret");
writeFileSync(`${work}/outside/secret.txt`, "the secret");
symlinkSync(`${work}/outside`, `${repo}/outlink`);
symlinkSync(`${work}/secret.txt`, `${repo}/outfile`);
symlinkSync(`${work}/outside/not-there-yet.txt`, `${repo}/dangling`);
symlinkSync(`${repo}/deep/er`, `${repo}/inlink`);
const there = (text) => String(text).split(work).join("<work>");

const server = await upstream(5721);
// The open line: every event the back end sends, and one `live` value.
const heard = new Set();
const states = [];
const line = new WebSocket("ws://localhost:5720/live");
await new Promise((ok) => (line.onopen = ok));
line.onmessage = (m) => {
  const message = JSON.parse(m.data);
  if (message.t == "ev") heard.add(message.n);
  if (message.t == "val") states.push(message.v);
};

// ---- proc
say("a shell's line, said to be one", await call("sh", ["echo out; echo err >&2; exit 3"]));
say("a code that is not 0 is an answer, not a failure", await call("sh", ["exit 1"]));
say("one that takes too long is stopped", await call("slow"));
say("its input, its surroundings, where it runs", there(JSON.stringify(await call("fed", [repo]))));
say("no more kept than `max`", await call("capped"));
say("a program there is none of", ours(await call("absent"), "could not be started:"));
say("line by line", await call("lines"));
say("stopped by the program", await call("stopped"));

// ---- files
say("a folder", (await call("files", [repo])).map(there));
say("out of the folder", (await call("refused", [repo])).map(there));
say("nothing outside was written", `${readFileSync(`${work}/secret.txt`, "utf8")}; ${JSON.stringify(await call("sh", [`ls ${work}/outside`]))}`);
say("the data folder's new calls", await call("dataFolder"));

// ---- net
say("429", await call("limited", [other]));
say("a POST of JSON", await call("posted", [other]));
say("text as it is, and bytes", await call("plain", [other]));
say("too late", await call("late", [other]));
say("nobody there", ours(await call("nobody"), "http://localhost:5729/:"));
say("the calls there were", await call("old", [other]));
say("a body in pieces", await call("chunks", [other]));
say("events", await call("events", [other]));
say("the first event only", await call("firstOnly", [other]));
say("a stream that was refused", await call("refusedStream", [other]));

// ---- work of the back end's own
cookie = "";
await call("auth.signUp", ["ada@tools.test", "password of ada"]);
const id = await call("begin", ["as ada"]);
line.send(JSON.stringify({ t: "sub", id: 1, n: "jobState", a: [id] }));
say("a call that began work answers at once", await call("jobState", [id]));
for (let i = 0; i < 40 && (await call("jobState", [id])) != "done"; i++) await sleep(100);
say("and the work goes on after it", await call("jobState", [id]));
say("detached work that fails does not fail the call", await call("beginBroken"));
const made = await call("insideAtomic");
await sleep(300);
say("detached inside `atomic`", await call("jobState", [made]));
say("a block that fails", await call("atomicFails"));
await sleep(300);
const all = await marks();
say("marks", all.filter((m) => !m.startsWith("started")));
say("the start ran once, as nobody", all.filter((m) => m.startsWith("started")).join(" | "));
const raw = await call("marks");
say("the timer ran", `more than once ${raw.filter((m) => m == "tick").length > 1}, never two at a time ${!raw.includes("overlapped")}`);
await sleep(100);
say("events heard on the open line", [...heard].sort().join(", "));
say("the `live` value followed the job", states.join(" -> "));

// A job that will be running when the back end is stopped, and a program of its own that must stop with it.
cookie = "";
const left = await call("begin", ["interrupted"]);
writeFileSync(`${work}/../tools-job.id`, left);
await call("hang");
await sleep(150);
line.close();
server.close();
server.closeAllConnections();
