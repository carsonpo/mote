// `mote dev` takes a change whole (tests/all.sh real_dev_swap). The program's source is
// changed again and again while clients keep asking for its page, calling its `server fn`, asking
// its back end directly for an address in the app, and holding the open line (`live`). Every
// answer must be the build before the change or the one after (said by its words and by
// `x-mote-build`), or 503 with `Retry-After`: never an ENOENT, a stack, a page cut short or a
// 502. A change that breaks the build leaves the calls answered by the last good back end and
// the page saying what is wrong (503, `x-mote-build: failed`); the change that mends it is
// taken as any other. The open line comes back after every restart, with the new build's value.
//   node tests/dev_swap.mjs <mote> <folder> <port>
import { spawn } from "node:child_process";
import { writeFileSync, mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";

const [mote, dir, portText] = process.argv.slice(2);
const port = +portText;
const back = port + 1;
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
const file = join(dir, "app.mote");
const source = (v) => `app "Swap"

server fn version(): string
  return "v${v}"

server live fn mark(): string
  return "v${v}"

live m = mark() else ""

h1 "build v${v}"
p m
`;
// (Written in two goes, a little apart, as some editors save: a build of half of it is not the program.)
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
async function save(text) {
  const half = Math.floor(text.length / 2);
  writeFileSync(file, text.slice(0, half));
  await sleep(15);
  writeFileSync(file, text);
}
writeFileSync(file, source(1));

const dev = spawn(mote, ["dev", "app.mote", "--port", String(port)], { cwd: dir, stdio: ["ignore", "pipe", "pipe"], detached: true });
let devSaid = "";
dev.stdout.on("data", (d) => (devSaid += d));
dev.stderr.on("data", (d) => (devSaid += d));
// (`mote dev` and the back end it began, together.)
const done = (code) => {
  try {
    process.kill(-dev.pid);
  } catch {}
  process.exit(code);
};
setTimeout(() => {
  console.log("gave up: the run took longer than two minutes");
  console.log(devSaid.slice(-2000));
  done(1);
}, 120000).unref();

// Every answer, judged. `bad` keeps the first few that are none of the allowed kinds.
const counts = { page: 0, call: 0, direct: 0, busy: {}, refused: 0 };
const bad = [];
let seen = { page: 0, call: 0 };
// The build a client last saw, by client: a later answer is never of an earlier one.
const went = {};
function wrong(what) {
  if (bad.length < 8) bad.push(what);
}
const versionOf = (text) => +(/build v(\d+)|"v(\d+)"/.exec(text)?.slice(1).find(Boolean) ?? 0);

async function ask(kind, client) {
  const url =
    kind == "page" ? `http://127.0.0.1:${port}/` : kind == "call" ? `http://127.0.0.1:${port}/rpc/version` : `http://127.0.0.1:${back}/`;
  let res;
  try {
    res = await fetch(url, kind == "call" ? { method: "POST", headers: { "content-type": "application/json" }, body: "[]" } : {});
  } catch (e) {
    // (The back end's own port, asked directly, is closed between one back end and the next: that is
    // not `mote dev`'s to hold. Through `mote dev`, a refusal is wrong.)
    if (kind == "direct") return counts.refused++;
    return wrong(`${kind}: ${e.cause?.code ?? e.message}`);
  }
  let text;
  try {
    text = await res.text();
  } catch (e) {
    return wrong(`${kind}: cut short (${e.cause?.code ?? e.message})`);
  }
  if (/ENOENT|no such file/i.test(text)) return wrong(`${kind}: ${res.status} ENOENT`);
  if (res.status == 503) {
    if (res.headers.get("retry-after") != "1") return wrong(`${kind}: 503 without Retry-After`);
    if (kind == "page" && res.headers.get("x-mote-build") != "failed") return wrong(`page: 503 not of a failed build`);
    return (counts.busy[kind] = (counts.busy[kind] ?? 0) + 1);
  }
  if (res.status != 200) return wrong(`${kind}: ${res.status} ${text.slice(0, 120)}`);
  const v = versionOf(text);
  // (A whole page ends as the build wrote it; a page cut short does not.)
  if (kind != "call" && !text.trimEnd().endsWith("</html>") && !text.trimEnd().endsWith("</script>"))
    return wrong(`${kind}: a page cut short (${text.length} bytes)`);
  if (!v) return wrong(`${kind}: an answer of no build: ${text.slice(0, 120)}`);
  if (kind != "direct" && !/^\d+$/.test(res.headers.get("x-mote-build") ?? "")) return wrong(`${kind}: no x-mote-build`);
  const key = client + kind;
  if ((went[key] ?? 0) > v) return wrong(`${kind}: v${v} after v${went[key]}`);
  went[key] = v;
  if (kind != "direct") seen[kind] = Math.max(seen[kind], v);
  counts[kind]++;
}

// The open line: opened again whenever it closes, its value kept.
let line = { value: "", opens: 0 };
function openLine() {
  const ws = new WebSocket(`ws://127.0.0.1:${back}/live`);
  ws.onopen = () => {
    line.opens++;
    ws.send(JSON.stringify({ t: "sub", id: 1, n: "mark", a: [] }));
  };
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.t == "val" && m.id == 1) line.value = m.v;
  };
  ws.onclose = () => hammering && setTimeout(openLine, 50);
  ws.onerror = () => {};
}

// Waits for a state, as long as ten seconds.
async function until(what, test) {
  const end = Date.now() + 10000;
  while (!(await test())) {
    if (Date.now() > end) {
      console.log(`gave up waiting for ${what}`);
      console.log(JSON.stringify({ seen, line, counts, bad }));
      console.log(devSaid.split("\n").filter((l) => !/ info  call /.test(l)).join("\n").slice(-3000));
      done(1);
    }
    await sleep(20);
  }
}
const now = async (kind) => {
  const res = await fetch(`http://127.0.0.1:${port}${kind == "page" ? "/" : "/rpc/version"}`, kind == "call" ? { method: "POST", body: "[]" } : {}).catch(() => none);
  return res && { status: res.status, build: res.headers.get("x-mote-build"), v: versionOf(await res.text()) };
};
const none = undefined;

await until("the first build", async () => (await now("call"))?.v == 1);
let hammering = true;
const clients = [];
for (let c = 0; c < 6; c++)
  clients.push(
    (async () => {
      const kinds = ["page", "call", "direct"];
      for (let i = 0; hammering; i++) await ask(kinds[(i + c) % 3], c);
    })(),
  );

openLine();
await until("the open line", () => line.value == "v1");
console.log("v1: the page, a call and the open line say v1");

let v = 1;
for (let round = 0; round < 4; round++) {
  const opens = line.opens;
  v++;
  await save(source(v));
  await until(`v${v}`, async () => seen.page == v && seen.call == v && line.value == `v${v}` && line.opens > opens);
  await sleep(300);
  console.log(`v${v}: the page, a call and the open line (opened again) say v${v}`);
}

// A change that breaks the build: the page says so, the calls are the last good back end's.
await save(source(v).replace(`return "v${v}"`, `return v${v} +`));
await until("the failed build", async () => (await now("page"))?.build == "failed");
const page = await fetch(`http://127.0.0.1:${port}/`);
console.log(`broken: the page is ${page.status}, retry-after ${page.headers.get("retry-after")}, x-mote-build ${page.headers.get("x-mote-build")}`);
const call = await now("call");
console.log(`broken: a call is answered ${call.status} by v${call.v}, the open line still says ${line.value}`);
await sleep(300);

// The change that mends it.
v++;
await save(source(v));
await until(`v${v}`, async () => seen.page == v && seen.call == v && line.value == `v${v}`);
await sleep(300);
console.log(`mended, v${v}: the page, a call and the open line say v${v}`);

hammering = false;
await Promise.all(clients);
console.log(`every answer the build before or after a change, or 503 with Retry-After: ${bad.length == 0 ? "yes" : "no"}`);
for (const b of bad) console.log("  " + b);
console.log(`pages, calls and the back end's own page all answered: ${counts.page > 50 && counts.call > 50 && counts.direct > 50 ? "yes" : `no (${JSON.stringify(counts)})`}`);
if (process.env.DEV_SWAP_COUNTS) console.error(JSON.stringify(counts));
done(0);
