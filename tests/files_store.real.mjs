// A model's `file` fields kept in an S3-compatible store (MOTE_FILES), not on the back end's
// disk: tests/files_store/app.mote, two back ends at one database (MOTE_SQL=file:) and one
// store (the stand-in of tests/svc_standin.mjs, asking what Cloudflare R2 asks), and two more
// alone. Run by Bun, which opens the database itself to look and to age a row.
//
//   bun files_store.real.mjs <tests/out> <the stand-in's port>
//
// Ports: 8461 and 8462 (the two at one database), 8463 (one whose files may be 10 MB at
// most), 8464 (one with the wrong key), 8470 (settings that stop it); with FILES_PG_URL, a
// Postgres the run started (8471), 8472 and 8473 (two back ends with their models in it).
import { Database } from "bun:sqlite";
import fs from "node:fs";
import crypto from "node:crypto";
import { spawn, spawnSync } from "node:child_process";

const [out, storePort] = process.argv.slice(2);
const store = `http://localhost:${storePort}`;
const shared = `${out}/files_store-db`;
const app = `${out}/files_store`;
const at = { a: 8461, b: 8462, small: 8463, wrong: 8464 };
const big = Number(process.env.FILES_STORE_MB ?? 256) * 1024 * 1024;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const known = new Map();
const name = (text) => {
  let t = String(text);
  for (const [id, label] of known) t = t.split(id).join(`<${label}>`);
  return t.split(out).join("<out>");
};
const say = (what, got) => console.log(`${name(what)}: ${name(typeof got == "string" ? got : JSON.stringify(got))}`);
const setting = { MOTE_FILES: `s3://shop/app?endpoint=${store}`, MOTE_FILES_KEY_ID: "standin-key-id", MOTE_FILES_SECRET: "standin-secret-0123456789" };

// A back end: its log is kept (standard error, and every log line that is a warning or a fault).
const backs = {};
const start = (as, env = {}) => {
  const child = spawn("bun", ["server/main.js", "--port", String(at[as])], {
    cwd: app,
    env: { ...process.env, MOTE_SQL: `file:${shared}`, MOTE_DATA: `${out}/files_store-${as}-data`, MOTE_MAX_FILE: String(big + 1048576), ...setting, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const back = { child, log: "", all: "", gone: new Promise((ok) => child.on("exit", ok)) };
  child.stderr.on("data", (d) => ((back.log += d), (back.all += d)));
  let rest = "";
  child.stdout.on("data", (d) => {
    back.all += d;
    const lines = (rest + d).split("\n");
    rest = lines.pop();
    for (const text of lines) {
      let line = null;
      try {
        line = JSON.parse(text);
      } catch {
        back.log += text + "\n";
      }
      if (line && (line.level == "warn" || line.level == "error")) back.log += `${line.level}: ${line.msg}${line.where ? ` (${line.where})` : ""}: ${line.words ?? line.error ?? line.message ?? ""}\n`;
    }
  });
  backs[as] = back;
  return back;
};
const up = async (as) => {
  for (let i = 0; i < 400; i++) {
    if (backs[as].child.exitCode != null) return false;
    if (await fetch(`http://localhost:${at[as]}/readyz`).then((r) => r.ok, () => false)) return true;
    await sleep(25);
  }
  return false;
};
const stop = async (as) => {
  backs[as].child.kill("SIGTERM");
  await backs[as].gone;
};
// How much memory a process holds (resident), in MB.
const rss = (pid) => Number(spawnSync("ps", ["-o", "rss=", "-p", String(pid)]).stdout.toString().trim()) / 1024;
// The most a process held while `work` ran, over what it held before.
const peak = async (as, work) => {
  const pid = backs[as].child.pid;
  const before = rss(pid);
  let most = before;
  let going = true;
  const watch = (async () => {
    while (going) {
      most = Math.max(most, rss(pid));
      await sleep(50);
    }
  })();
  try {
    return { got: await work(), over: most - before };
  } finally {
    going = false;
    await watch;
  }
};

const jars = {};
const raw = async (as, jar, fn, args = []) => {
  const r = await fetch(`http://localhost:${at[as]}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: jars[jar] ? { cookie: jars[jar] } : {} });
  for (const cookie of r.headers.getSetCookie()) jars[jar] = cookie.split(";")[0];
  const answer = await r.json().catch(() => ({}));
  return { status: r.status, v: answer.v, e: answer.e };
};
const call = async (as, jar, fn, args) => {
  const r = await raw(as, jar, fn, args);
  return r.status == 200 ? r.v : `refused (${r.status}): ${r.e}`;
};
const ask = (as, jar, path, options = {}) => fetch(`http://localhost:${at[as]}${path}`, { ...options, headers: { ...(options.headers ?? {}), ...(jars[jar] ? { cookie: jars[jar] } : {}) } });
// A file sent as a page sends one: `POST /file?name=…`, the body as it is.
const send = async (as, jar, fileName, body, headers = {}) => {
  const r = await ask(as, jar, `/file?name=${encodeURIComponent(fileName)}`, { method: "POST", body, headers, duplex: "half" });
  const answer = await r.json().catch(() => ({ e: "(no words)" }));
  if (r.status == 200) known.set(answer.v.id, fileName);
  return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
};
const got = async (as, jar, path, options = {}, headers = []) => {
  const r = await ask(as, jar, path, options);
  const body = new Uint8Array(await r.arrayBuffer());
  const more = headers.map((h) => `${h}: ${r.headers.get(h)}`).join(" | ");
  return `${r.status} ${r.status < 300 ? `${body.length} bytes${body.length && body.length < 12 ? ` (${[...body].join(" ")})` : ""}` : new TextDecoder().decode(body)}${more ? ` [${more}]` : ""}`;
};
// What the store holds: its keys (and whether any upload in parts was left unfinished).
const inStore = async () => (await (await fetch(`${store}/_s3/keys`)).json());
const keys = async () => (await inStore()).keys.map((k) => k.key).sort();
const has = async (key) => (await keys()).includes(key);
// Waits until the store has (or has not) a key: a row's file is taken out just after its turn.
const until = async (key, wanted) => {
  for (let i = 0; i < 200; i++) {
    if ((await has(key)) == wanted) return wanted ? "there" : "gone";
    await sleep(50);
  }
  return wanted ? "NOT there" : "still there";
};
// A warning of the back end's log, by its words (the last of them).
const warning = (as, msg) => backs[as].all.split("\n").filter((l) => l.startsWith("{")).map((l) => { try { return JSON.parse(l); } catch { return {}; } }).filter((l) => l.msg == msg).at(-1);
const db = () => new Database(`${shared}/app.sqlite`);
const fileRow = (id) => {
  const d = db();
  try {
    return d.query("SELECT held, size FROM mote_files WHERE id = ?").get(id) ?? "no row";
  } finally {
    d.close();
  }
};
const age = (id, ms) => {
  const d = db();
  d.query("UPDATE mote_files SET at = at - ? WHERE id = ?").run(ms, id);
  d.close();
};
// The bytes of the large file: byte i is (i * 131 + 17) & 255, made a megabyte at a time.
const piece = new Uint8Array(1048576).map((_, i) => (i * 131 + 17) & 255);
const largeBody = (size) => {
  let sent = 0;
  return new ReadableStream({
    pull(c) {
      if (sent >= size) return c.close();
      const n = Math.min(piece.length, size - sent);
      c.enqueue(piece.slice(0, n));
      sent += n;
    },
  });
};
const largeHash = (size) => {
  const h = crypto.createHash("sha256");
  for (let sent = 0; sent < size; sent += piece.length) h.update(piece.subarray(0, Math.min(piece.length, size - sent)));
  return h.digest("hex");
};

fs.rmSync(shared, { recursive: true, force: true });
for (const as of Object.keys(at)) fs.rmSync(`${out}/files_store-${as}-data`, { recursive: true, force: true });

console.log("-- two back ends at one database and one store");
start("a");
start("b");
say("both up", `${await up("a")} ${await up("b")}`);
for (const [jar, who] of [["ada", "ada"], ["bob", "bob"]]) {
  await call("a", jar, "auth.signUp", [`${who}@example.test`, "a long password"]);
  await call("a", jar, "Member.add", [{ name: who }]);
}

console.log("-- a small file, sent to one and served by the other");
const note = await send("a", "ada", "note.txt", "plain words");
say("sent", { ...note, id: "<an id>" });
say("  in the store, under the folder", await until(`app/${note.id}`, true));
say("  its row in mote_files (pending, its size)", fileRow(note.id));
const doc = await call("a", "ada", "Doc.add", [{ file: note }]);
known.set(doc.id, "a row");
say("a row takes it", fileRow(note.id));
say("the other back end serves it to its owner", await got("b", "ada", doc.file.url, {}, ["content-type", "content-disposition", "content-security-policy", "cache-control", "etag", "accept-ranges", "cross-origin-resource-policy", "x-content-type-options"]));
say("  to someone the row's rule refuses", await got("b", "bob", doc.file.url));
say("  to nobody", await got("b", "nobody", doc.file.url));
say("  a row that is not there", await got("b", "ada", doc.file.url.replace(doc.id, "0".repeat(doc.id.length))));
say("  a browser that has it already", await got("b", "ada", doc.file.url, { headers: { "if-none-match": `"${note.id}"` } }));
say("  HEAD", await got("b", "ada", doc.file.url, { method: "HEAD" }, ["content-length"]));
say("  as a download, under another name", await got("b", "ada", `${doc.file.url}?download=mine`, {}, ["content-disposition"]));
await call("a", "ada", "Doc.set", [doc.id, { shown: true }]);
say("shown to all: bob is sent it", await got("b", "bob", doc.file.url));

console.log("-- pieces, asked of the store as the browser asked");
const ranges0 = (await inStore()).ranges.length;
say("the first four bytes", await got("a", "ada", doc.file.url, { headers: { range: "bytes=0-3" } }, ["content-range", "content-length"]));
say("from the sixth on", await got("a", "ada", doc.file.url, { headers: { range: "bytes=6-" } }, ["content-range"]));
say("the last two", await got("a", "ada", doc.file.url, { headers: { range: "bytes=-2" } }, ["content-range"]));
say("past its end", await got("a", "ada", doc.file.url, { headers: { range: "bytes=99-" } }, ["content-range"]));
say("two pieces at once: the whole file", await got("a", "ada", doc.file.url, { headers: { range: "bytes=0-1,4-5" } }));
say("  what the store was asked for", (await inStore()).ranges.slice(ranges0).join(", "));

console.log("-- a large file, both ways, never held whole");
const hash = largeHash(big);
const sentLarge = await peak("a", () => send("a", "ada", "large.bin", largeBody(big)));
say(`${big / 1048576} MB sent`, typeof sentLarge.got == "string" ? sentLarge.got : `${sentLarge.got.size} bytes`);
say("  what the back end held meanwhile, over what it held before: under 120 MB", sentLarge.over < 120 || `${Math.round(sentLarge.over)} MB`);
const largeKey = (await inStore()).keys.find((k) => k.key == `app/${sentLarge.got.id}`);
say("  in the store: whole, in parts, as R2 takes them, and none left unfinished", `${largeKey?.size == big} ${(await inStore()).uploads}`);
const parts = (await (await fetch(`${store}/_sent`)).json()).filter((r) => r.query.includes("partNumber=")).length;
say("  parts sent", parts);
const largeDoc = await call("a", "ada", "Doc.add", [{ file: sentLarge.got }]);
const back = await peak("b", async () => {
  const r = await ask("b", "ada", largeDoc.file.url);
  const h = crypto.createHash("sha256");
  let n = 0;
  for await (const chunk of r.body) {
    h.update(chunk);
    n += chunk.length;
  }
  return `${r.status} ${n} bytes, ${h.digest("hex") == hash ? "the same" : "NOT the same"}`;
});
say("  read from the other back end", back.got);
say("  what that one held meanwhile, over what it held before: under 120 MB", back.over < 120 || `${Math.round(back.over)} MB`);
const mid = Math.floor(big / 2);
const pieceBack = new Uint8Array(await (await ask("b", "ada", largeDoc.file.url, { headers: { range: `bytes=${mid}-${mid + 999}` } })).arrayBuffer());
say("  a thousand bytes from its middle", pieceBack.length == 1000 && pieceBack.every((x, i) => x == ((((mid + i) % 1048576) * 131 + 17) & 255)));
say("  what the store was asked for", (await inStore()).ranges.at(-1) == `${mid}-${mid + 999}`);

console.log("-- nothing of them on either back end's disk");
say("files/ in the shared folder, or in a data folder", [shared, `${out}/files_store-a-data`, `${out}/files_store-b-data`].map((d) => fs.existsSync(`${d}/files`)).join(" "));

console.log("-- the back end's own code");
const kept = await call("a", "ada", "keepText", ["made here", "made.txt"]);
known.set(kept.file.id, "made.txt");
say("files.keep", `${kept.file.name}, ${kept.file.type}, ${kept.file.size} bytes; in the store: ${await has(`app/${kept.file.id}`)}`);
say("files.bytes, on the other", await call("b", "ada", "readBack", [kept.id]));
const where = await call("b", "ada", "whereOnDisk", [kept.id]);
say("files.path: brought to that machine", `${where} holds ${fs.readFileSync(where, "utf8")}`);
const thumb = await call("a", "ada", "thumb", [doc.id, true]);
say("files.derive", `${thumb.replace(doc.id, "<a row>")}; in the store: ${await has(`app/${note.id}.thumb`)}`);
say("  served by the other", await got("b", "bob", thumb, {}, ["content-type", "etag"]));
say("  not a picture", await call("a", "ada", "thumb", [doc.id, false]));

console.log("-- what a row lets go, goes; a turn undone keeps what it would have changed");
const swap = await send("a", "ada", "next.txt", "the next one");
say("a row given another file", (await call("b", "ada", "Doc.set", [doc.id, { file: swap }])).file.name);
say("  the old one, and the picture beside it, out of the store", `${await until(`app/${note.id}`, false)}, ${await until(`app/${note.id}.thumb`, false)}`);
// (Its row goes once its bytes are out of the store: waited for.)
for (let i = 0; i < 200 && fileRow(note.id) != "no row"; i++) await sleep(50);
say("  and out of mote_files", fileRow(note.id));
const undone = await send("a", "ada", "undone.txt", "sent, its row undone");
say("a row added with a file in a turn that is undone", await call("a", "ada", "addUndone", [undone]));
say("  the file stays, pending, to be used again", `${await has(`app/${undone.id}`)} ${JSON.stringify(fileRow(undone.id))}`);
const other = await send("a", "ada", "other.txt", "another");
say("a row's file changed in a turn that is undone", await call("a", "ada", "swapUndone", [doc.id, other]));
await sleep(300);
say("  the row's own is still there and served", `${await has(`app/${swap.id}`)}, ${await got("b", "ada", doc.file.url)}`);
say("  the new one stays pending", JSON.stringify(fileRow(other.id)));
say("a row removed on the other back end", await call("b", "ada", "Doc.del", [largeDoc.id]));
say("  its file out of the store", `${await until(`app/${sentLarge.got.id}`, false)}; its address: ${await got("a", "ada", largeDoc.file.url)}`);

console.log("-- the store does not answer as a row goes: the sweep takes it later");
const stuck = await send("a", "ada", "stuck.txt", "held on");
const stuckDoc = await call("a", "ada", "Doc.add", [{ file: stuck }]);
// (Three times: the back end asks three times before it gives up.)
await fetch(`${store}/_s3/refuse?key=app/${stuck.id}&times=3`, { method: "POST" });
say("removed while the store fails", await call("a", "ada", "Doc.del", [stuckDoc.id]));
for (let i = 0; i < 200 && !backs.a.log.includes("refused to delete a file"); i++) await sleep(50);
say("  its bytes are still there, and its row is marked to go", `${await has(`app/${stuck.id}`)} ${JSON.stringify(fileRow(stuck.id))}`);
say("  the store was asked again before the back end gave up", (await (await fetch(`${store}/_sent`)).json()).filter((r) => r.method == "DELETE" && r.path.endsWith(stuck.id)).length);
say("  the log says so", backs.a.log.split("\n").filter((l) => l.includes("refused to delete a file")).join(" "));

console.log("-- the sweep, as a back end starts");
// (A pending file an hour old, a row marked to go a minute ago, and a key no row knows, an hour old.)
age(undone.id, 2 * 3600000);
age(stuck.id, 120000);
const lost = await send("a", "ada", "lost.txt", "known to no row");
const d = db();
d.query("DELETE FROM mote_files WHERE id = ?").run(lost.id);
d.close();
await fetch(`${store}/_s3/age?key=app/${lost.id}&ms=${2 * 3600000}`, { method: "POST" });
await stop("a");
start("a");
await up("a");
const undoneGone = await until(`app/${undone.id}`, false);
for (let i = 0; i < 200 && fileRow(undone.id) != "no row"; i++) await sleep(50);
say("a pending file an hour old", `${undoneGone}, ${JSON.stringify(fileRow(undone.id))}`);
const stuckGone = await until(`app/${stuck.id}`, false);
// (Its row goes once its objects are out of the store: waited for.)
for (let i = 0; i < 200 && fileRow(stuck.id) != "no row"; i++) await sleep(50);
say("a row's file the store did not let go of", `${stuckGone}, ${JSON.stringify(fileRow(stuck.id))}`);
for (let i = 0; i < 200 && !warning("a", "stored files no row knows: kept"); i++) await sleep(50);
say("a key no row knows, an hour old: kept, and counted in the log", `${await has(`app/${lost.id}`)}, ${JSON.stringify(warning("a", "stored files no row knows: kept")?.count)}`);
say("a pending file just sent stays", `${await has(`app/${other.id}`)}`);
say("the row's own file stays", `${await has(`app/${swap.id}`)}`);

console.log("-- a file over the cap, sent to one whose files are 10 MB at most");
start("small", { MOTE_MAX_FILE: "10485760", MOTE_SQL: "", MOTE_FILES: `s3://shop/small?endpoint=${store}` });
await up("small");
await call("small", "cy", "auth.signUp", ["cy@example.test", "a long password"]);
say("its length said first", await send("small", "cy", "huge.bin", new Uint8Array(10485761)));
say("its length not said first", await send("small", "cy", "huge.bin", largeBody(20 * 1048576)).catch((e) => `the line was closed (${e.cause?.code ?? e.message})`));
await sleep(500);
const smallKeys = (await keys()).filter((k) => k.startsWith("small/"));
say("  what either left in the store", `${smallKeys.length} keys, ${(await inStore()).uploads} uploads in parts unfinished`);
say("one of 9 MB, in two parts", (await send("small", "cy", "nine.bin", largeBody(9 * 1048576))).size);
await stop("small");

console.log("-- the wrong key");
start("wrong", { MOTE_SQL: "", MOTE_FILES: `s3://shop/wrong?endpoint=${store}`, MOTE_FILES_SECRET: "not-the-secret-at-all" });
await up("wrong");
await call("wrong", "cy", "auth.signUp", ["cy@example.test", "a long password"]);
say("a file sent", await send("wrong", "cy", "a.txt", "words"));
await sleep(200);
say("  the log", backs.wrong.log.split("\n").filter((l) => l.includes("SignatureDoesNotMatch")).length > 0 ? "says the store refused it (SignatureDoesNotMatch)" : backs.wrong.log);
say("  the log never holds the secret", !backs.wrong.all.includes("not-the-secret-at-all"));
say("  nothing pending is left", (() => {
  const w = new Database(`${out}/files_store-wrong-data/app.sqlite`);
  try {
    return w.query("SELECT count(*) AS n FROM mote_files").get().n;
  } finally {
    w.close();
  }
})());
await stop("wrong");

console.log("-- settings that stop the back end as it starts");
for (const [what, env] of [
  ["not a bucket", { MOTE_FILES: "files/here" }],
  ["a word it does not take", { MOTE_FILES: `s3://shop/app?endpoint=${store}&acl=private` }],
  ["no key", { MOTE_FILES_KEY_ID: "", MOTE_FILES_SECRET: "", AWS_ACCESS_KEY_ID: "", AWS_SECRET_ACCESS_KEY: "" }],
  ["an endpoint that is not an address", { MOTE_FILES: "s3://shop/app?endpoint=r2" }],
]) {
  at.bad = 8470;
  const b = start("bad", { MOTE_SQL: "", ...env });
  const code = await b.gone;
  say(what, `exit ${code}: ${b.log.trim().split("\n").at(-1)}`);
}

console.log("-- a database that does not know the files: none is deleted unless told");
// (A back end of its own, whose database is then lost: the store's objects no row knows.)
at.restored = 8463;
const restoredData = `${out}/files_store-restored-data`;
start("restored", { MOTE_SQL: "", MOTE_FILES: `s3://shop/restored?endpoint=${store}` });
await up("restored");
await call("restored", "eve", "auth.signUp", ["eve@example.test", "a long password"]);
await call("restored", "eve", "Member.add", [{ name: "eve" }]);
const kept1 = await send("restored", "eve", "one.txt", "a file people kept");
await call("restored", "eve", "Doc.add", [{ file: kept1 }]);
await call("restored", "eve", "thumb", [(await call("restored", "eve", "Doc.find", [{}]))[0].id, true]);
await send("restored", "eve", "two.txt", "a file still pending");
await stop("restored");
await fetch(`${store}/_s3/age?ms=${2 * 3600000}`, { method: "POST" });
const restoredKeys = async () => (await keys()).filter((k) => k.startsWith("restored/")).length;
say("in the store", `${await restoredKeys()} objects`);
fs.rmSync(restoredData, { recursive: true, force: true });
start("restored", { MOTE_SQL: "", MOTE_FILES: `s3://shop/restored?endpoint=${store}` });
await up("restored");
for (let i = 0; i < 200 && !warning("restored", "stored files no row knows: kept"); i++) await sleep(50);
const said = warning("restored", "stored files no row knows: kept");
say("started at an empty database: what the log says", `${said?.msg}: ${said?.count} in ${said?.where}`);
say("  what is still in the store", `${await restoredKeys()} objects`);
await stop("restored");
start("restored", { MOTE_SQL: "", MOTE_FILES: `s3://shop/restored?endpoint=${store}`, MOTE_FILES_SWEEP_UNKNOWN: "1" });
await up("restored");
for (let i = 0; i < 200 && (await restoredKeys()) > 0; i++) await sleep(50);
const gone = warning("restored", "stored files no row knows were taken away (MOTE_FILES_SWEEP_UNKNOWN=1)");
say("with MOTE_FILES_SWEEP_UNKNOWN=1", `${await restoredKeys()} objects left; the log: ${gone?.count} taken away`);
await stop("restored");

console.log("-- the same in files/ of the data folder");
at.disk = 8464;
const diskData = `${out}/files_store-disk-data`;
start("disk", { MOTE_SQL: "", MOTE_FILES: "" });
await up("disk");
await call("disk", "fay", "auth.signUp", ["fay@example.test", "a long password"]);
const pendingDisk = await send("disk", "fay", "pending.txt", "never taken");
await stop("disk");
const diskDb = new Database(`${diskData}/app.sqlite`);
diskDb.query("UPDATE mote_files SET at = at - ? WHERE id = ?").run(2 * 3600000, pendingDisk.id);
diskDb.close();
const hex = () => crypto.randomBytes(16).toString("hex");
const strangers = [hex(), hex()];
const cut = hex() + ".part";
const old2 = new Date(Date.now() - 2 * 3600000);
for (const name of [strangers[0], strangers[1], `${strangers[1]}.thumb`, cut]) {
  fs.writeFileSync(`${diskData}/files/${name}`, "bytes no row knows");
  fs.utimesSync(`${diskData}/files/${name}`, old2, old2);
}
const inFolder = () => fs.readdirSync(`${diskData}/files`).map((n) => (n == pendingDisk.id ? "<the pending file>" : n == cut ? "<a .part>" : strangers.some((x) => n.startsWith(x)) ? "<no row>" : n)).sort().join(" ");
say("files/ before", inFolder());
start("disk", { MOTE_SQL: "", MOTE_FILES: "" });
await up("disk");
for (let i = 0; i < 200 && !warning("disk", "stored files no row knows: kept"); i++) await sleep(50);
say("after the sweep", `${inFolder()}; the log: ${warning("disk", "stored files no row knows: kept")?.count} kept`);
await stop("disk");
start("disk", { MOTE_SQL: "", MOTE_FILES: "", MOTE_FILES_SWEEP_UNKNOWN: "1" });
await up("disk");
for (let i = 0; i < 200 && fs.readdirSync(`${diskData}/files`).length; i++) await sleep(50);
say("with MOTE_FILES_SWEEP_UNKNOWN=1", `${inFolder() || "nothing"}; the log: ${warning("disk", "stored files no row knows were taken away (MOTE_FILES_SWEEP_UNKNOWN=1)")?.count} taken away`);
await stop("disk");

if (process.env.FILES_PG_URL) {
  console.log("-- the models in Postgres (MOTE_SQL=postgres://…), the files in the store: two more back ends, nothing on disk");
  const url = process.env.FILES_PG_URL;
  at.pa = 8472;
  at.pb = 8473;
  start("pa", { MOTE_SQL: url, MOTE_FILES: `s3://shop/pg?endpoint=${store}` });
  start("pb", { MOTE_SQL: url, MOTE_FILES: `s3://shop/pg?endpoint=${store}` });
  say("both up", `${await up("pa")} ${await up("pb")}`);
  await call("pa", "pg", "auth.signUp", ["dee@example.test", "a long password"]);
  await call("pa", "pg", "Member.add", [{ name: "dee" }]);
  const f = await send("pa", "pg", "pg.txt", "kept by way of Postgres");
  const row = await call("pa", "pg", "Doc.add", [{ file: f }]);
  const sql = new Bun.SQL(url);
  say("sent to one; its row in Postgres's mote_files", JSON.stringify((await sql`SELECT held, size FROM mote_files WHERE id = ${f.id}`)[0]));
  say("served by the other", await got("pb", "pg", row.file.url));
  say("refused to nobody", await got("pb", "nobody", row.file.url));
  const g = await send("pb", "pg", "pg2.txt", "sent, its row undone");
  say("a turn undone in Postgres", await call("pb", "pg", "addUndone", [g]));
  say("  the file stays, pending", `${await has(`pg/${g.id}`)} ${JSON.stringify((await sql`SELECT held FROM mote_files WHERE id = ${g.id}`)[0])}`);
  say("the row removed by the other", await call("pb", "pg", "Doc.del", [row.id]));
  const gone = await until(`pg/${f.id}`, false);
  let rows = 1;
  for (let i = 0; i < 200 && rows; i++, await sleep(50)) rows = (await sql`SELECT count(*)::int AS n FROM mote_files WHERE id = ${f.id}`)[0].n;
  say("  its file out of the store and out of mote_files", `${gone}, ${rows} rows`);
  say("files/ in either data folder", ["pa", "pb"].map((as) => fs.existsSync(`${out}/files_store-${as}-data/files`)).join(" "));
  await sql.end();
  await stop("pa");
  await stop("pb");
}

await stop("a");
await stop("b");
say("the logs never hold the secret", !backs.a.all.includes("standin-secret-0123456789") && !backs.b.all.includes("standin-secret-0123456789"));
say("faults in the two back ends' logs (since the first was started again)", (backs.a.log + backs.b.log).split("\n").filter((l) => l.startsWith("error")).length);
