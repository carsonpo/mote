// What each browser-test entry of tests/all.sh uses, read off the source (no entry is run):
// the ports it listens on or talks to, the folders under tests/out it writes, the files it
// reads (its program, its driver, the extensions and examples it builds), and so which entries
// a change to the tree touches. tests/all.sh uses it for `-j` (two entries that share a port or
// a folder never run at once), for the machine-wide port locks, and for `--affected`.
//
//   node tests/entries.mjs list                 every entry, in the order all.sh runs them
//   node tests/entries.mjs ports [name…]        `name port port …`, a line an entry (and its groups)
//   node tests/entries.mjs sure [name…]         the ports it surely uses: held by another program, it is skipped
//   node tests/entries.mjs show name…           all that is known of an entry, and why
//   node tests/entries.mjs check                two entries that share a port or a folder
//   node tests/entries.mjs affected <ref> [<to>] [--why]  the entries a change since <ref> (to <to>) touches
//
// The reading is coarse and errs one way: a number that only looks like a port makes two
// entries wait for each other, never run together on one port. What the runner sees an entry
// listen on is checked against this at run time (tests/parallel.mjs).
import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const top = join(here, "..");

// Entries that run with nothing else beside them, and why. (The runner's `-j` keeps them alone.)
export const ALONE = {
  real_bigfiles: "writes a 3 GB zip and watches the tab's memory while it reads it",
  real_mail_lib: "writes a 5 GB mbox and watches a worker's memory while it reads it",
  real_perf: "measures how long things take",
};
// Things of the whole machine that some entries use, one entry at a time whatever checkout it
// is run from (the runner holds a lock for each, /tmp/mote-test-ports/<group>, as for a port),
// found in what the entry runs:
//   clipboard    a driver that grants the clipboard and reads it back with navigator.clipboard
//                (a copy that is only a ClipboardEvent with a DataTransfer of its own is not this)
//   full-chrome  a full Chrome, not the headless shell: the system's notifications, its camera
//                and screen are the machine's
export const GROUPS = {
  clipboard: { why: "reads the clipboard back", test: (driver, sh) => /clipboardReadWrite|clipboard-read|navigator\.clipboard\.read/.test(driver) },
  "full-chrome": { why: "runs a full Chrome", test: (driver, sh) => /Google Chrome/.test(sh) },
};
// Resources that are not ports or folders under tests/out, shared by entries that would
// trample each other.
const SHARED = {
  real_crypto: ["file:tests/crypto/vectors"],
  real_crypto_vectors: ["file:tests/crypto/vectors"],
};

const read = (p) => {
  try {
    return readFileSync(p, "utf8");
  } catch {
    return "";
  }
};

// The shell functions of all.sh: name, body, and the comment above it.
function functions(src) {
  const lines = src.split("\n");
  const fns = new Map();
  let cur = null;
  let body = [];
  let comment = [];
  let pending = [];
  for (const line of lines) {
    const m = /^([a-z_0-9]+)\(\) \{$/.exec(line);
    if (!cur && m) {
      cur = m[1];
      body = [];
      comment = pending;
      continue;
    }
    if (cur && line === "}") {
      fns.set(cur, { name: cur, body: body.join("\n"), comment: comment.join("\n") });
      cur = null;
      pending = [];
      continue;
    }
    if (cur) body.push(line);
    else if (line.startsWith("#")) pending.push(line);
    else if (line.trim() === "") pending = pending.length ? pending : [];
    else pending = [];
  }
  return fns;
}

// A function's body with the helpers it calls written in (their $1, $2, "$@" given), and
// `out=`/`src=` style names of folders put back as what they name.
function expand(fns, name, args = [], depth = 0) {
  const fn = fns.get(name);
  if (!fn || depth > 4) return "";
  let body = fn.body;
  if (args.length) {
    body = body.replace(/"\$@"/g, args.join(" "));
    body = body.replace(/\$\{?([1-9])\}?/g, (_, n) => args[+n - 1] ?? "");
  }
  let out = body;
  for (const [h] of fns) {
    if (h.startsWith("real_") || h === name) continue;
    const call = new RegExp(`(?:^|[;&|(]\\s*|\\s)${h}((?:[ \\t]+[^;&|\\n]*)?)(?=$|[;&|\\n])`, "gm");
    for (const m of body.matchAll(call)) {
      const a = (m[1] || "").trim().split(/\s+/).filter(Boolean).map((s) => s.replace(/^"|"$/g, ""));
      out += "\n" + expand(fns, h, a, depth + 1);
    }
  }
  return out;
}

function resolveVars(text) {
  // Assignments of a folder or a file to a name, used later as "$name/…".
  const vars = {};
  for (const m of text.matchAll(/^\s*([a-z_][a-z_0-9]*)="?(\$here[^"\s;]*|\$out[^"\s;]*|\$src[^"\s;]*)"?\s*$/gm)) {
    vars[m[1]] = m[2];
  }
  let t = text;
  for (let i = 0; i < 3; i++) {
    for (const [k, v] of Object.entries(vars)) t = t.replace(new RegExp(`\\$\\{?${k}\\}?(?=[/"\\s])`, "g"), v);
  }
  // (`out` is tests/out unless said otherwise.)
  return t.replace(/\$\{?out\}?(?=[/"\s])/g, "$here/out");
}

const PORT_SH = [
  /(?:--port[ =]|taken |localhost:|127\.0\.0\.1:|\]:|\.localhost:|\.test:|\.example:|_PORT=|\bPORT=|\bport=|tcp:|udp:|stun:[\d.]+:|turn:[\d.]+:)(\d{4,5})\b/g,
];
const PORT_JS = [
  /(?:localhost:|127\.0\.0\.1:|\]:|\.localhost:|\.test:|\.example:)(\d{4,5})\b/g,
  /(?:\b|[a-z])port\s*[:=]\s*(\d{4,5})\b/gi,
  /\.listen\(\s*(\d{4,5})\b/g,
  /PORT\s*(?:\?\?|\|\|)\s*(\d{4,5})\b/g,
  // (A driver that starts its own back ends: `start("a", 6135)`.)
  /\b(?:start|serve|boot|launch)[A-Za-z]*\([^)\n]*?[\s(,](\d{4,5})\b/g,
];
const PORT_MOTE = [
  /(?:localhost:|127\.0\.0\.1:|\]:|\.localhost:|\.test:)(\d{4,5})\b/g,
  /\bport[ :=]+(\d{4,5})\b/gi,
];

function ports(text, patterns) {
  const found = new Set();
  for (const re of patterns) for (const m of text.matchAll(re)) {
    const n = +m[1];
    if (n >= 1024 && n <= 65535) found.add(n);
  }
  return found;
}

// A list of files under a folder (not too deep, not too many), for what a program is made of.
function files(dir, all = [], depth = 0) {
  if (depth > 3 || all.length > 400) return all;
  let names = [];
  try {
    names = readdirSync(dir);
  } catch {
    return all;
  }
  for (const n of names) {
    if (n === "node_modules" || n.startsWith(".") || n === "vectors") continue;
    const p = join(dir, n);
    let s;
    try {
      s = statSync(p);
    } catch {
      continue;
    }
    if (s.isDirectory()) files(p, all, depth + 1);
    else if (s.size < 2_000_000) all.push(p);
  }
  return all;
}

// The .mjs files a driver brings in, and theirs.
function imports(file, seen) {
  if (seen.has(file) || !existsSync(file)) return;
  seen.add(file);
  for (const m of read(file).matchAll(/(?:from|import\()\s*["'](\.\.?\/[^"']+\.m?js)["']/g)) imports(join(dirname(file), m[1]), seen);
}

let cached;
export function entries() {
  if (cached) return cached;
  const src = read(join(here, "all.sh"));
  const fns = functions(src);
  const list = [];
  for (const f of readdirSync(here).filter((n) => n.endsWith(".drive.html")).sort()) {
    const name = f.replace(/\.drive\.html$/, "");
    list.push({
      name,
      kind: "drive",
      ports: new Set(),
      sure: new Set(),
      outs: new Set([name, `${name}.test.html`, `profile-${name}`]),
      uses: new Set([`tests/${f}`, `tests/pages/${name}`, "tests/browser.sh", `tests/expect/${name}.txt`]),
      shared: [],
      text: "",
    });
  }
  for (const [name, fn] of fns) {
    if (!name.startsWith("real_")) continue;
    const raw = expand(fns, name);
    const text = resolveVars(raw);
    // (`ports`: every number that may be one of its ports, to keep two entries apart; `sure`: those it
    // surely listens on or talks to, which another program on the machine must not hold when it starts.)
    const entry = { name, kind: "real", ports: new Set(), sure: new Set(), outs: new Set(), uses: new Set(), shared: SHARED[name] || [], text };
    // Ports: said in the shell…
    const both = (p) => (entry.ports.add(p), entry.sure.add(p));
    for (const p of ports(text, PORT_SH)) both(p);
    for (const m of text.matchAll(/for [a-z]+ in ((?:\d{4,5}\s*)+);/g)) for (const p of m[1].trim().split(/\s+/)) both(+p);
    for (const m of text.matchAll(/node "\$here\/[^"]+\.m?js"((?: +\d{4,5}\b)+)/g)) for (const p of m[1].trim().split(/\s+/)) both(+p);
    // (A port in a `$mote` or stand-in line written as `a:8106` in a list: `for one in a:8106 b:8107`.)
    for (const m of text.matchAll(/for [a-z]+ in ((?:[a-z]+:\d{4,5}\s*)+);/g)) for (const p of m[1].trim().split(/\s+/)) both(+p.split(":")[1]);
    // …a port counted up in a loop (`port=6140` … `port=$((port + 1))`): as many as the loop's
    // items surely, and up to nine more to keep others away…
    for (const m of text.matchAll(/\b([a-z_]*port)=(\d{4,5})\b/g)) {
      if (!new RegExp(`${m[1]}=\\$\\(\\(\\s*\\$?${m[1]} \\+ 1`).test(text)) continue;
      const loop = /for [a-z_]+ in ([^;\n]+);/.exec(text.slice(m.index));
      const n = loop ? loop[1].trim().split(/\s+/).length : 1;
      for (let i = 0; i < 10; i++) (i < n ? both : (p) => entry.ports.add(p))(+m[2] + i);
    }
    // …and what the comment above it says: a port on its own ("on 6135 and 6136": any number from
    // 4000 to 9999 there is taken for one), or a range ("ports 7160 to 7169", "ports 5817-5819").
    for (const m of fn.comment.matchAll(/(?<![\d.\-])([4-9]\d{3})(?![\d.])/g)) entry.ports.add(+m[1]);
    for (const m of fn.comment.matchAll(/\b(\d{4,5})\s*(?:to|-|–)\s*(\d{4,5})\b/g)) {
      const [a, b] = [+m[1], +m[2]];
      if (b >= a && b - a < 40 && a >= 1024) for (let p = a; p <= b; p++) entry.ports.add(p);
    }
    // Folders and files under tests/out.
    // (A name in one, `$svc` or `$mode`, stands for each value the function gives it, or for anything.)
    const words = {};
    const say = (k, v) => (words[k] ??= new Set()).add(v);
    for (const m of text.matchAll(/(?:^|[\s;(])([a-z_][a-z_0-9]*)=([A-Za-z0-9_.-]+)(?=[\s;)]|$)/gm)) say(m[1], m[2]);
    for (const m of text.matchAll(/\bfor ([a-z_][a-z_0-9]*) in ([^;\n]+);/g))
      for (const v of m[2].trim().split(/\s+/)) if (/^[A-Za-z0-9_.:-]+$/.test(v)) say(m[1], v);
    const names = (tok, depth = 0) => {
      const m = /\$\{?([a-z_][a-z_0-9]*)\}?/.exec(tok);
      if (!m) return [tok];
      const vals = words[m[1]];
      // (`${build%%:*}`: each value up to its first colon.)
      const cut = /^\$\{([a-z_][a-z_0-9]*)%%(.)\*\}/.exec(tok.slice(m.index));
      if (cut && vals) return [...vals].flatMap((v) => names(tok.slice(0, m.index) + v.split(cut[2])[0] + tok.slice(m.index + cut[0].length), depth + 1));
      if (!vals || depth > 3 || tok[m.index + m[0].length - 1] !== "}" && tok[m.index + 1] === "{") return [tok.slice(0, m.index) + "*"];
      return [...vals].flatMap((v) => names(tok.slice(0, m.index) + v + tok.slice(m.index + m[0].length), depth + 1));
    };
    for (const m of text.matchAll(/\$here\/out\/([^/"'\s;)|]+)/g)) for (const n of names(m[1])) entry.outs.add(n);
    // (A name in a path, `kit_$g.real.mjs`, stands for each value it is given, as in a folder's name.)
    for (const m of text.matchAll(/\$here\/((?:\.\.\/)?(?:[A-Za-z0-9_.\-\/]|\$\{?[a-z_][a-z_0-9]*\}?)+)/g)) {
      for (let p of names(m[1])) {
        if (p.startsWith("out/") || p === "out") continue;
        p = p.startsWith("../") ? p.slice(3) : "tests/" + p;
        p = p.replace(/\/\.$/, "").replace(/\/+$/, "").replace(/\/?\*.*$/, "");
        if (p.includes("*")) p = p.slice(0, p.indexOf("*")).replace(/\/[^/]*$/, "");
        if (p && p !== "tests" && p !== "tests/expect") entry.uses.add(p);
      }
    }
    if (/\$here\/out"?\s*(?:$|[;&|)])/m.test(text) && /rm -rf "\$here\/out"\s/.test(text)) entry.outs.add("*");
    // What it reads: files of the tree it names.
    // Extensions named by a variable (`svc_build stripe stripe` writes `extensions/$ext`).
    if (/extensions\/\$/.test(text)) {
      const exts = readdirSync(join(top, "extensions"));
      for (const e of exts) if (new RegExp(`\\b${e}\\b`).test(text)) entry.uses.add(`extensions/${e}`);
    }
    entry.uses.add(`tests/expect/${name}.txt`);
    // Drivers and what they import, and the programs' own files: more ports.
    const drivers = new Set();
    for (const u of entry.uses) if (/\.m?js$/.test(u)) imports(join(top, u), drivers);
    let driverText = "";
    for (const d of drivers) {
      entry.uses.add(relative(top, d));
      // (Not in its comments: a usage line such as `launch("http://localhost:4870")` is no port of the run's.)
      if (!d.endsWith("/real.mjs")) for (const p of ports(read(d).replace(/^\s*\/\/.*$/gm, ""), PORT_JS)) both(p);
      if (!d.endsWith("/real.mjs")) driverText += read(d);
    }
    entry.shared = [...entry.shared];
    for (const [g, { test }] of Object.entries(GROUPS)) if (test(driverText, text)) entry.shared.push("group:" + g);
    for (const u of [...entry.uses]) {
      if (!u.startsWith("tests/") || u.startsWith("tests/expect/") || /\.m?js$/.test(u)) continue;
      const abs = join(top, u);
      let dir = abs;
      try {
        if (!statSync(abs).isDirectory()) dir = dirname(abs);
      } catch {
        continue;
      }
      if (dir === here) continue;
      for (const f of files(dir)) if (/\.(mote|json|toml|txt)$/.test(f)) for (const p of ports(read(f), PORT_MOTE)) both(p);
    }
    list.push(entry);
  }
  // An entry that runs others inside it (real_pg_suite runs a dozen against Postgres) uses what they use.
  const byName = new Map(list.map((e) => [e.name, e]));
  for (const e of list) {
    if (e.kind !== "real") continue;
    // (A name it runs, not one whose expectation it reads: `expect/real_kit.txt` is not a run of real_kit.)
    const inner = new Set([...e.text.matchAll(/(?<![\w/])real_[a-z0-9_]+(?![\w.])/g)].map((m) => m[0]).filter((n) => n !== e.name && byName.has(n)));
    e.runs = [...inner];
    for (const n of inner) {
      const o = byName.get(n);
      for (const p of o.ports) e.ports.add(p);
      for (const p of o.sure) e.sure.add(p);
      for (const g of o.shared) if (!e.shared.includes(g)) e.shared.push(g);
      for (const x of o.outs) e.outs.add(x);
      for (const u of o.uses) e.uses.add(u);
    }
  }
  // (The order all.sh runs them in: the .drive.html pages, then real_* as written.)
  cached = list;
  return list;
}

// Whether two names under tests/out are the same folder, or one's pattern (`e2c_live-*`) holds the other.
function same(a, b) {
  if (a === "*" || b === "*") return true;
  const glob = (g) => new RegExp("^" + g.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*") + "$");
  if (a === b) return true;
  if (a.includes("*") && glob(a).test(b)) return true;
  if (b.includes("*") && glob(b).test(a)) return true;
  return false;
}

// Whether two entries may run at once: no port, folder or shared file in common, neither alone.
export function clash(a, b) {
  if (ALONE[a.name] || ALONE[b.name]) return "alone";
  for (const p of a.ports) if (b.ports.has(p)) return `port ${p}`;
  for (const x of a.outs) for (const y of b.outs) if (same(x, y)) return `tests/out/${x.includes("*") ? x : y}`;
  for (const s of a.shared) if (b.shared.includes(s)) return s;
  return null;
}

// Files changed since a git ref (committed, staged, not yet staged, and new ones).
function changed(ref, to) {
  const git = (...args) => execFileSync("git", ["-C", top, ...args], { encoding: "utf8" }).split("\n").filter(Boolean);
  if (to) return git("diff", "--name-only", ref, to);
  const all = new Set([...git("diff", "--name-only", ref), ...git("ls-files", "--others", "--exclude-standard")]);
  return [...all];
}

// Runtime and compiler parts that every program goes through: a change there touches them all.
const CORE_RUNTIME = new Set([
  "core", "dom", "events", "model", "rpc", "storage", "lazy", "actions", "workers", "routes", "delivery", "trace", "try",
  "writes", "batteries", "serve", "shared", "log", "guard", "auth", "stack", "once", "migrate", "boxes", "window", "screen",
]);
// Compiler files that only some programs go through, and words in a test's name or its program
// that say it does. A compiler file not here touches every entry.
const COMPILER_PARTS = {
  "lsp.fl": ["lsp"], "lsp_extra.fl": ["lsp"], "editor.fl": ["lsp", "syntax"], "editor_embed.fl": ["lsp", "syntax"], "openapi.fl": ["openapi", "api_described"], "policy.fl": ["policy"],
  "perf.fl": ["perf"], "agents.fl": ["agent"], "agents_survey.fl": ["agent"], "wasm.fl": ["wasm"], "wasm_expr.fl": ["wasm"], "wasm_stmt.fl": ["wasm"], "wasm_types.fl": ["wasm"], "share.fl": ["share"], "listen.fl": ["listen", "mail_server", "mail_deliver", "sockets"],
  "pwa.fl": ["pwa", "update_ask", "sw_push", "newest", "offline", "atlas"], "sw.fl": ["pwa", "update_ask", "sw_push", "newest", "offline", "atlas"],
  "usage.fl": ["e2", "usage"], "dev.fl": [], "dev_http.fl": [], "icons.fl": ["icon", "kit"],
};
const always = (f) => /^(docs\/|CHANGELOG|README|LICENSE|\.git|bench\/|tools\/(?!drive))/.test(f) || /^tests\/(programs\.|battery_cases\/)/.test(f);

// Which entries a set of changed files touches, and why: entry name -> reasons.
export function affected(ref, to) {
  const list = entries();
  const why = new Map();
  const add = (e, r) => {
    if (!why.has(e.name)) why.set(e.name, []);
    if (why.get(e.name).length < 4) why.get(e.name).push(r);
  };
  const progText = new Map();
  const program = (e) => {
    if (progText.has(e.name)) return progText.get(e.name);
    let t = e.name + "\n" + e.text;
    for (const u of e.uses) {
      const abs = join(top, u);
      if (u.startsWith("tests/expect") || u === "tests/real.mjs") continue;
      try {
        if (statSync(abs).isDirectory()) for (const f of files(abs)) t += f.endsWith(".mote") ? read(f) : "";
        else if (abs.endsWith(".mote")) t += read(abs);
      } catch {}
    }
    progText.set(e.name, t);
    return t;
  };
  const byWord = (words, reason) => {
    let n = 0;
    for (const e of list) if (words.some((w) => new RegExp(`\\b${w}`).test(program(e)))) (add(e, reason), n++);
    return n;
  };
  const every = (reason) => list.forEach((e) => add(e, reason));
  const allLines = read(join(here, "all.sh")).split("\n");
  for (const f of changed(ref, to)) {
    if (always(f)) continue;
    // A file an entry names, or is in a folder it names.
    let hit = 0;
    for (const e of list) for (const u of e.uses) if (f === u || f.startsWith(u + "/")) (add(e, f), hit++);
    if (f === "tests/all.sh") {
      // The entries whose functions the change is in; a change elsewhere (the runner, a helper) is every one's.
      const fns = functions(allLines.join("\n"));
      const spans = [];
      let cur = null;
      allLines.forEach((l, i) => {
        const m = /^([a-z_0-9]+)\(\) \{$/.exec(l);
        if (m) cur = { name: m[1], from: i + 1 };
        else if (cur && l === "}") (spans.push({ ...cur, to: i + 1 }), (cur = null));
      });
      let diff = "";
      try {
        diff = execFileSync("git", ["-C", top, "diff", "-U0", ref, ...(to ? [to] : []), "--", "tests/all.sh"], { encoding: "utf8" });
      } catch {}
      const touched = new Set();
      // (A line between functions that is a comment or blank is the next function's.)
      const owner = (line) => {
        const s = spans.find((s) => line >= s.from && line <= s.to);
        if (s) return s.name;
        if (!/^\s*(#.*)?$/.test(allLines[line - 1] ?? "x")) return "*";
        const after = spans.find((s) => s.from > line);
        return after ? after.name : "*";
      };
      for (const m of diff.matchAll(/^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/gm)) {
        const [a, n] = [+m[1], m[2] === undefined ? 1 : +m[2]];
        if (n === 0) touched.add(owner(Math.max(a, 1)));
        for (let l = a; l < a + n; l++) touched.add(owner(l));
      }
      for (const t of touched) {
        if (t === "*") every("tests/all.sh outside an entry");
        else if (t.startsWith("real_")) list.filter((e) => e.name === t).forEach((e) => add(e, "its function in tests/all.sh"));
        else list.filter((e) => new RegExp(`\\b${t}\\b`).test(fns.get(e.name)?.body || "")).forEach((e) => add(e, `tests/all.sh: ${t}`));
      }
      continue;
    }
    if (f === "tests/real.mjs") {
      list.filter((e) => e.kind === "real" && /real\.mjs/.test(e.text)).forEach((e) => add(e, f));
      continue;
    }
    if (f === "tests/entries.mjs" || f === "tests/parallel.mjs") continue;
    let m;
    if ((m = /^tests\/expect\/(.+)\.txt$/.exec(f))) continue;
    if ((m = /^runtime\/(page|server)\/([a-z0-9_]+)\.mote$/.exec(f))) {
      if (CORE_RUNTIME.has(m[2]) || !byWord([m[2]], f)) every(f);
      // (The kit and the examples go through most of the runtime.)
      list.filter((e) => [...e.uses].some((u) => /^examples\//.test(u))).forEach((e) => add(e, f));
      continue;
    }
    if ((m = /^batteries\/([a-z0-9_]+)\//.exec(f))) {
      if (["sqlite"].includes(m[1]) || !byWord([m[1]], f)) every(f);
      continue;
    }
    if ((m = /^compiler-fl\/([a-z0-9_]+\.fl)$/.exec(f)) && COMPILER_PARTS[m[1]]) {
      byWord(COMPILER_PARTS[m[1]], f);
      continue;
    }
    if (/^kit\//.test(f)) {
      if (!byWord(["kit"], f)) every(f);
      continue;
    }
    if ((m = /^extensions\/([a-z0-9_-]+)\//.exec(f))) {
      byWord([`extensions/${m[1]}\\b`], f);
      continue;
    }
    if (/^(compiler-fl|runtime|batteries|icons|tools\/drive)\//.test(f)) {
      every(f);
      continue;
    }
    // Anything else under tests/ that no entry names, or anywhere else: every entry, to be safe.
    if (!hit && !/^tests\/(out|crypto\/vectors)\//.test(f)) every(f);
  }
  return list.filter((e) => why.has(e.name)).map((e) => ({ name: e.name, why: why.get(e.name) }));
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [cmd, ...rest] = process.argv.slice(2);
  const list = entries();
  const pick = rest.length ? list.filter((e) => rest.includes(e.name)) : list;
  if (cmd === "list") for (const e of list) console.log(e.name);
  // (With the groups of the machine it is in: a lock is taken for each, as for a port.)
  // (The ports another program must not hold when it starts.)
  else if (cmd === "sure") for (const e of pick) console.log([e.name, ...[...e.sure].sort((a, b) => a - b)].join(" "));
  else if (cmd === "ports")
    for (const e of pick) console.log([e.name, ...[...e.ports].sort((a, b) => a - b), ...e.shared.filter((g) => g.startsWith("group:")).map((g) => g.slice(6))].join(" "));
  else if (cmd === "show")
    for (const e of pick) {
      console.log(e.name + (ALONE[e.name] ? `  (runs alone: ${ALONE[e.name]})` : ""));
      console.log("  ports:", [...e.ports].sort((a, b) => a - b).join(" ") || "none");
      console.log("  surely:", [...e.sure].sort((a, b) => a - b).join(" ") || "none");
      console.log("  tests/out:", [...e.outs].sort().join(" ") || "none");
      if (e.shared.length) console.log("  shared:", e.shared.join(" "));
      console.log("  uses:", [...e.uses].sort().join(" "));
    }
  else if (cmd === "check") {
    let n = 0;
    for (let i = 0; i < list.length; i++)
      for (let j = i + 1; j < list.length; j++) {
        const c = clash(list[i], list[j]);
        if (c && c !== "alone") (console.log(`${list[i].name} ${list[j].name}: ${c}`), n++);
      }
    console.log(`${n} pair(s) that may not run at once (and ${Object.keys(ALONE).length} entries that run alone)`);
  } else if (cmd === "affected") {
    if (!rest[0]) (console.error("affected <git-ref>"), process.exit(2));
    const hits = affected(rest[0], rest[1] && !rest[1].startsWith("--") ? rest[1] : undefined);
    if (rest.includes("--why")) for (const h of hits) console.log(`${h.name}  (${h.why.join("; ")})`);
    else console.log(hits.map((h) => h.name).join("\n"));
  } else {
    console.error("node tests/entries.mjs list | ports [name…] | show name… | check | affected <ref> [<to>] [--why]");
    process.exit(2);
  }
}
