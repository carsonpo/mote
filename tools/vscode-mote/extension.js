// The Mote extension's own code: it starts `mote lsp` and passes the editor's questions to it
// (the Language Server Protocol, spoken by hand: nothing is installed or downloaded).
const vscode = require("vscode");
const { spawn } = require("child_process");
const fs = require("fs");
const path = require("path");

let server = null; // { proc, ask, tell, caps }
let diagnostics = null;
let registered = [];
let stopping = false;

function binary() {
  const said = vscode.workspace.getConfiguration("mote").get("path");
  if (said) return said;
  // (`mote editor vscode` writes down where the mote that installed this is.)
  try {
    const kept = JSON.parse(fs.readFileSync(path.join(__dirname, "server.json"), "utf8")).path;
    if (kept && fs.existsSync(kept)) return kept;
  } catch {}
  return "mote";
}

function start(context) {
  const proc = spawn(binary(), ["lsp"], { stdio: ["pipe", "pipe", "ignore"] });
  const waiting = new Map();
  let next = 0;
  let buffer = Buffer.alloc(0);
  const post = (m) => {
    const body = JSON.stringify({ jsonrpc: "2.0", ...m });
    if (proc.stdin.writable) proc.stdin.write(`Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`);
  };
  const me = {
    proc,
    caps: {},
    ask: (method, params) => new Promise((ok) => { const id = ++next; waiting.set(id, ok); post({ id, method, params }); }),
    tell: (method, params) => post({ method, params }),
  };
  proc.stdout.on("data", (d) => {
    buffer = Buffer.concat([buffer, d]);
    for (;;) {
      const head = buffer.indexOf("\r\n\r\n");
      if (head < 0) return;
      const length = +(/Content-Length: (\d+)/i.exec(buffer.subarray(0, head).toString()) || [0, 0])[1];
      if (buffer.length < head + 4 + length) return;
      let m = null;
      try { m = JSON.parse(buffer.subarray(head + 4, head + 4 + length).toString()); } catch {}
      buffer = buffer.subarray(head + 4 + length);
      if (!m) continue;
      if (m.id !== undefined && waiting.has(m.id)) { waiting.get(m.id)(m.result ?? null); waiting.delete(m.id); }
      else if (m.method == "textDocument/publishDiagnostics") told(m.params);
    }
  });
  proc.on("error", () => {
    if (server === me) server = null;
    vscode.window.showWarningMessage("Mote: could not start the language server. Set `mote.path` to the mote binary, or run `mote editor vscode` again.");
  });
  proc.on("exit", () => {
    for (const ok of waiting.values()) ok(null);
    if (server === me) server = null;
    // (It is started again when a Mote file is next touched.)
  });
  server = me;
  me.ready = me.ask("initialize", { processId: process.pid, rootUri: null, capabilities: {} }).then((r) => {
    me.caps = (r && r.capabilities) || {};
    me.tell("initialized", {});
    for (const doc of vscode.workspace.textDocuments) opened(doc);
    provide(context, me.caps);
  });
  return me;
}

const ours = (doc) => doc.languageId == "mote" && doc.uri.scheme == "file";
const id = (doc) => ({ uri: doc.uri.toString() });
const at = (doc, pos) => ({ textDocument: id(doc), position: { line: pos.line, character: pos.character } });
const range = (r) => new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);
const place = (l) => new vscode.Location(vscode.Uri.parse(l.uri), range(l.range));

function opened(doc) {
  if (ours(doc) && server) server.tell("textDocument/didOpen", { textDocument: { ...id(doc), languageId: "mote", version: doc.version, text: doc.getText() } });
}

function told(params) {
  if (!diagnostics) return;
  diagnostics.set(vscode.Uri.parse(params.uri), params.diagnostics.map((d) => {
    const one = new vscode.Diagnostic(range(d.range), d.message, d.severity == 2 ? vscode.DiagnosticSeverity.Warning : vscode.DiagnosticSeverity.Error);
    one.code = d.code;
    one.source = "mote";
    return one;
  }));
}

async function ask(method, params) {
  if (!server) return null;
  await server.ready;
  return server ? server.ask(method, params) : null;
}

const SYMBOL = { 2: "Module", 5: "Class", 8: "Field", 12: "Function", 13: "Variable", 23: "Struct" };
const ITEM = { 3: "Function", 5: "Field", 6: "Variable", 7: "Class", 14: "Keyword", 22: "Struct" };

function provide(context, caps) {
  for (const r of registered) r.dispose();
  registered = [];
  const sel = { language: "mote", scheme: "file" };
  const L = vscode.languages;
  const add = (d) => registered.push(d);
  add(L.registerHoverProvider(sel, { async provideHover(doc, pos) {
    const h = await ask("textDocument/hover", at(doc, pos));
    return h && new vscode.Hover(new vscode.MarkdownString(h.contents.value), h.range && range(h.range));
  } }));
  add(L.registerDefinitionProvider(sel, { async provideDefinition(doc, pos) {
    const l = await ask("textDocument/definition", at(doc, pos));
    return l && place(l);
  } }));
  add(L.registerReferenceProvider(sel, { async provideReferences(doc, pos) {
    return ((await ask("textDocument/references", { ...at(doc, pos), context: { includeDeclaration: true } })) || []).map(place);
  } }));
  add(L.registerDocumentHighlightProvider(sel, { async provideDocumentHighlights(doc, pos) {
    return ((await ask("textDocument/documentHighlight", at(doc, pos))) || []).map((h) => new vscode.DocumentHighlight(range(h.range)));
  } }));
  add(L.registerRenameProvider(sel, {
    async prepareRename(doc, pos) {
      const r = await ask("textDocument/prepareRename", at(doc, pos));
      if (!r) throw new Error("This name is not one of the program's own to rename.");
      return range(r);
    },
    async provideRenameEdits(doc, pos, newName) {
      const r = await ask("textDocument/rename", { ...at(doc, pos), newName });
      const edit = new vscode.WorkspaceEdit();
      for (const [uri, edits] of Object.entries((r && r.changes) || {}))
        for (const e of edits) edit.replace(vscode.Uri.parse(uri), range(e.range), e.newText);
      return edit;
    },
  }));
  add(L.registerDocumentSymbolProvider(sel, { async provideDocumentSymbols(doc) {
    const made = (s) => {
      const one = new vscode.DocumentSymbol(s.name, s.detail || "", vscode.SymbolKind[SYMBOL[s.kind] || "Variable"], range(s.range), range(s.selectionRange));
      one.children = (s.children || []).map(made);
      return one;
    };
    return ((await ask("textDocument/documentSymbol", { textDocument: id(doc) })) || []).map(made);
  } }));
  add(L.registerCompletionItemProvider(sel, { async provideCompletionItems(doc, pos) {
    return ((await ask("textDocument/completion", at(doc, pos))) || []).map((i) => {
      const one = new vscode.CompletionItem(i.label, vscode.CompletionItemKind[ITEM[i.kind] || "Text"]);
      one.detail = i.detail || undefined;
      if (i.documentation && i.documentation.value) one.documentation = new vscode.MarkdownString(i.documentation.value);
      return one;
    });
  } }, "."));
  const legend = caps.semanticTokensProvider && caps.semanticTokensProvider.legend;
  if (legend) {
    add(L.registerDocumentSemanticTokensProvider(sel, { async provideDocumentSemanticTokens(doc) {
      const r = await ask("textDocument/semanticTokens/full", { textDocument: id(doc) });
      return r && new vscode.SemanticTokens(new Uint32Array(r.data));
    } }, new vscode.SemanticTokensLegend(legend.tokenTypes, legend.tokenModifiers)));
  }
  if (L.registerInlayHintsProvider) {
    add(L.registerInlayHintsProvider(sel, { async provideInlayHints(doc, r) {
      if (!vscode.workspace.getConfiguration("mote").get("hints")) return [];
      const got = await ask("textDocument/inlayHint", { textDocument: id(doc), range: { start: { line: r.start.line, character: 0 }, end: { line: r.end.line, character: 0 } } });
      return (got || []).map((h) => new vscode.InlayHint(new vscode.Position(h.position.line, h.position.character), h.label, vscode.InlayHintKind.Type));
    } }));
  }
}

function activate(context) {
  diagnostics = vscode.languages.createDiagnosticCollection("mote");
  context.subscriptions.push(diagnostics);
  const alive = () => server || (stopping ? null : start(context));
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => { if (ours(doc) && alive() && server.caps.textDocumentSync) opened(doc); }),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (ours(e.document) && alive()) server.tell("textDocument/didChange", { textDocument: { ...id(e.document), version: e.document.version }, contentChanges: [{ text: e.document.getText() }] });
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => { if (ours(doc) && alive()) server.tell("textDocument/didSave", { textDocument: id(doc) }); }),
    vscode.workspace.onDidCloseTextDocument((doc) => { if (ours(doc) && server) server.tell("textDocument/didClose", { textDocument: id(doc) }); }),
    vscode.commands.registerCommand("mote.restart", () => { if (server) server.proc.kill(); start(context); }),
  );
  start(context);
}

function deactivate() {
  stopping = true;
  if (server) server.proc.kill();
}

module.exports = { activate, deactivate };
