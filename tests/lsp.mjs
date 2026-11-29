// The language server (`mote lsp`), spoken to as an editor does: what is wrong as it is typed,
// hover, where a name is declared and used, renaming, what is offered, colours and hints.
//   node tests/lsp.mjs <mote binary> <folder with app.mote and parts.mote>
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [bin, dir] = process.argv.slice(2);
const server = spawn(bin, ["lsp"], { stdio: ["pipe", "pipe", "inherit"] });
let buffer = Buffer.alloc(0);
const waiting = new Map();
const told = [];
server.stdout.on("data", (d) => {
  buffer = Buffer.concat([buffer, d]);
  for (;;) {
    const head = buffer.indexOf("\r\n\r\n");
    if (head < 0) return;
    const length = +/Content-Length: (\d+)/i.exec(buffer.subarray(0, head).toString())[1];
    if (buffer.length < head + 4 + length) return;
    const m = JSON.parse(buffer.subarray(head + 4, head + 4 + length).toString());
    buffer = buffer.subarray(head + 4 + length);
    if (m.id !== undefined && waiting.has(m.id)) waiting.get(m.id)(m);
    else told.push(m);
  }
});
let next = 0;
const post = (m) => {
  const body = JSON.stringify({ jsonrpc: "2.0", ...m });
  server.stdin.write(`Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`);
};
const ask = (method, params) => new Promise((ok) => { const id = ++next; waiting.set(id, (m) => ok(m.result ?? m.error)); post({ id, method, params }); });
const tell = (method, params) => post({ method, params });
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const file = (name) => resolve(dir, name);
const uri = (name) => pathToFileURL(file(name)).href;
const text = { "app.mote": readFileSync(file("app.mote"), "utf8"), "parts.mote": readFileSync(file("parts.mote"), "utf8") };
// The place of the nth time `word` is written in a file (from 1), as an editor says it.
const at = (name, word, nth = 1, into = 0) => {
  const lines = text[name].split("\n");
  for (let l = 0, seen = 0; l < lines.length; l++)
    for (let c = lines[l].indexOf(word); c >= 0; c = lines[l].indexOf(word, c + 1)) if (++seen == nth) return { line: l, character: c + into };
  throw new Error(`no ${nth}th "${word}" in ${name}`);
};
const where = (name, word, nth, into) => ({ textDocument: { uri: uri(name) }, position: at(name, word, nth, into) });
const short = (u) => u.split("/").pop();
const spot = (l) => !l ? "nowhere" : `${short(l.uri)}:${l.range.start.line + 1}:${l.range.start.character + 1}`;
const said = async (name) => {
  for (let i = 0; i < 200; i++) {
    const m = told.findLast((m) => m.method == "textDocument/publishDiagnostics" && m.params.uri == uri(name));
    if (m) return m.params.diagnostics;
    await sleep(50);
  }
  return "nothing was said";
};
const out = [];

const hello = await ask("initialize", { processId: null, rootUri: null, capabilities: {} });
const can = hello.capabilities;
out.push("it says it can: " + Object.keys(can).filter((k) => can[k]).sort().join(" "));
tell("initialized", {});
tell("textDocument/didOpen", { textDocument: { uri: uri("app.mote"), languageId: "mote", version: 1, text: text["app.mote"] } });
out.push("opened as it is on disk, wrong: " + JSON.stringify(await said("app.mote")));

out.push("-- hover");
const md = async (...w) => ((await ask("textDocument/hover", where(...w)))?.contents?.value ?? "nothing").replace(/\n+/g, " | ");
out.push("a state where it is read: " + (await md("app.mote", "count", 3)));
out.push("a fn where it is called: " + (await md("app.mote", "double", 2)));
out.push("a let, its type found: " + (await md("app.mote", "twice", 2)));
out.push("a derive: " + (await md("app.mote", "shown", 2)));
out.push("a component of another file, on its tag: " + (await md("app.mote", "Card")));
out.push("its parameter, on the attribute: " + (await md("app.mote", "wide")));
out.push("a shape's field through a parameter: " + (await md("parts.mote", "title", 2)));
out.push("a fn handed in (n =>): " + (await md("app.mote", "n.done", 1)));
out.push("a word of the language's own: " + (await md("app.mote", "column")).slice(0, 90));

out.push("-- where");
out.push("double is declared: " + spot(await ask("textDocument/definition", where("app.mote", "double", 2))));
out.push("Card is declared: " + spot(await ask("textDocument/definition", where("app.mote", "Card"))));
out.push("Note (a type) is declared: " + spot(await ask("textDocument/definition", where("app.mote", "Note[]"))));
const refs = await ask("textDocument/references", { ...where("app.mote", "notes:", 1), context: { includeDeclaration: true } });
out.push("notes is written at: " + refs.map(spot).join(" "));
const n = await ask("textDocument/references", { ...where("app.mote", "n: number", 1), context: { includeDeclaration: true } });
out.push("double's n (not the other n) at: " + n.map(spot).join(" "));

out.push("-- rename");
const edit = await ask("textDocument/rename", { ...where("app.mote", "Note[]"), newName: "Memo" });
out.push("Note to Memo: " + Object.entries(edit.changes).map(([u, es]) => `${short(u)} ${es.length}`).sort().join(", "));
out.push("a tag of the language's own cannot be: " + JSON.stringify(await ask("textDocument/prepareRename", where("app.mote", "column"))));

out.push("-- offered");
const offer = async (typed, line) => {
  const lines = text["app.mote"].split("\n");
  lines.splice(line, 0, typed);
  tell("textDocument/didChange", { textDocument: { uri: uri("app.mote"), version: ++next }, contentChanges: [{ text: lines.join("\n") }] });
  const got = await ask("textDocument/completion", { textDocument: { uri: uri("app.mote") }, position: { line, character: typed.length } });
  return got.map((i) => i.label);
};
const names = await offer("  let x = ", 14);
out.push("inside double: " + ["twice", "n", "count", "double", "Card", "note"].map((w) => `${w} ${names.includes(w) ? "yes" : "no"}`).join(", "));
out.push("after `notes[0].`: " + (await offer("  let x = notes[0].", 14)).join(" "));
out.push("after a parameter of a shape: " + JSON.stringify(await (async () => {
  tell("textDocument/didOpen", { textDocument: { uri: uri("parts.mote"), languageId: "mote", version: 1, text: text["parts.mote"] + "    text note." } });
  const got = await ask("textDocument/completion", { textDocument: { uri: uri("parts.mote") }, position: { line: 10, character: 14 } });
  tell("textDocument/didChange", { textDocument: { uri: uri("parts.mote"), version: 2 }, contentChanges: [{ text: text["parts.mote"] }] });
  return got.map((i) => i.label);
})()));

out.push("-- what is wrong, as it is typed and not saved");
const wrong = text["app.mote"].replace("count = double(count)", "count = double(cuont, 1)");
tell("textDocument/didChange", { textDocument: { uri: uri("app.mote"), version: ++next }, contentChanges: [{ text: wrong }] });
told.length = 0;
for (const d of await said("app.mote")) out.push(`${d.code} at ${d.range.start.line + 1}:${d.range.start.character + 1}-${d.range.end.character + 1} (${d.severity == 1 ? "error" : "warning"}): ${d.message.replace(/\n/g, " | ")}`);
const broken = text["parts.mote"].replace("title: string", "title: strin");
tell("textDocument/didChange", { textDocument: { uri: uri("parts.mote"), version: ++next }, contentChanges: [{ text: broken }] });
tell("textDocument/didChange", { textDocument: { uri: uri("app.mote"), version: ++next }, contentChanges: [{ text: text["app.mote"] }] });
told.length = 0;
out.push("a slip in the other file, said of that file: " + (await said("parts.mote")).map((d) => `${d.code} ${d.range.start.line + 1}:${d.range.start.character + 1}`).join(" ") + "; and of this one: " + JSON.stringify(await said("app.mote")));
tell("textDocument/didChange", { textDocument: { uri: uri("parts.mote"), version: ++next }, contentChanges: [{ text: text["parts.mote"] }] });
told.length = 0;
out.push("put right, it is unsaid: " + JSON.stringify(await said("parts.mote")));
tell("textDocument/didChange", { textDocument: { uri: uri("app.mote"), version: ++next }, contentChanges: [{ text: "state n = (\ncolumn\n  text `${" }] });
told.length = 0;
out.push("a file half typed is answered still: " + (await said("app.mote")).map((d) => d.code).join(" ") + "; symbols " + (await ask("textDocument/documentSymbol", { textDocument: { uri: uri("app.mote") } })).map((s) => s.name).join(" "));
tell("textDocument/didChange", { textDocument: { uri: uri("app.mote"), version: ++next }, contentChanges: [{ text: text["app.mote"] }] });

out.push("-- the outline, colours and hints");
const tree = (ss, depth = 0) => ss.flatMap((s) => [`${"  ".repeat(depth)}${s.detail} ${s.name}`, ...tree(s.children ?? [], depth + 1)]);
out.push(...tree(await ask("textDocument/documentSymbol", { textDocument: { uri: uri("parts.mote") } })));
const legend = can.semanticTokensProvider.legend;
const { data } = await ask("textDocument/semanticTokens/full", { textDocument: { uri: uri("app.mote") } });
const lines = text["app.mote"].split("\n");
const coloured = [];
for (let i = 0, line = 0, ch = 0; i < data.length; i += 5) {
  line += data[i];
  ch = data[i] ? data[i + 1] : ch + data[i + 1];
  const mods = legend.tokenModifiers.filter((_, b) => data[i + 4] & (1 << b));
  coloured.push({ line, word: lines[line].slice(ch, ch + data[i + 2]), as: legend.tokenTypes[data[i + 3]] + (mods.length ? "." + mods.join(".") : "") });
}
for (const l of [6, 8, 11, 15, 16, 19, 21, 23]) out.push(`${l + 1}: ` + coloured.filter((c) => c.line == l).map((c) => `${c.word}=${c.as}`).join(" "));
const hints = await ask("textDocument/inlayHint", { textDocument: { uri: uri("app.mote") }, range: { start: { line: 0, character: 0 }, end: { line: 40, character: 0 } } });
out.push("hints: " + hints.map((h) => `${h.position.line + 1}:${h.position.character + 1} "${h.label}"`).join(", "));

out.push("an unknown question: " + JSON.stringify(await ask("textDocument/unheardOf", {})));
await ask("shutdown", null);
tell("exit", null);
await sleep(100);
out.push("it has stopped: " + (server.exitCode === 0));
console.log(out.join("\n"));
process.exit(0);
