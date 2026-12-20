#!/usr/bin/env node
// The docs' build step: Markdown in, what the site loads out. No packages;
// runs on node or bun.
//
//   node docs/site/build.mjs                 write docs/site/public/
//   node docs/site/build.mjs --check         the same, then the checker's report; exit 1 if it found anything
//   node docs/site/build.mjs --finish DIR    after `mote build`: put the docs' llms.txt over the app's own
//   node docs/site/build.mjs --static-entry  write .static/app.mote: app.mote without its back end, with static.mote
//   node docs/site/build.mjs --static-finish DIR   after `mote build .static/app.mote`: every page drawn,
//                                            the headings' addresses, _headers (build.sh --static runs these)
//
//   --docs DIR      the Markdown (default: the folder above this one)
//   --out DIR       where to write (default: public/ beside this file)
//   --mote BIN      the compiler (default: $MOTE_BIN, else compiler/target/debug/mote)
//   --no-examples   do not compile the whole-program examples (quick; no Run buttons)
//
// What it writes: pages.json (every page: path, title, section, headings and
// its text cut into parts), a copy of every page as <path>.md, llms.txt,
// llms-full.txt, and each whole-program example compiled to one HTML file
// under examples/. docs/site/build.sh runs this and then `mote build`.
//
// What it reads of Markdown is small on purpose: fences, headings, links and
// their definitions. Drawing the text is the kit's `Markdown`, in the page.
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { generateOgCards } from "./og_cards.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const opt = (name, otherwise) => (args.includes(name) ? args[args.indexOf(name) + 1] : otherwise);

const docsDir = path.resolve(opt("--docs", path.join(here, "..")));
const repoDir = path.resolve(docsDir, "..");
const outDir = path.resolve(opt("--out", path.join(here, "public")));
const cacheDir = path.join(here, ".cache");
const moteBin = path.resolve(opt("--mote", process.env.MOTE_BIN || path.join(here, "../../compiler/target/debug/mote")));
const ownPages = path.join(here, "pages"); // the site's own pages (how to read it)
const WHOLE = /^\s*\/\/\s*docs:\s*whole\b/; // a block that starts with this line is a whole program
const SKIP = new Set(["plans", "site", "node_modules"]);
// Files under docs/ that are not documentation: a name in capitals (but README.md) is a
// working note, not a page. Whatever git ignores there is left out too, where there is a
// git to ask.
const INTERNAL = (name) => /^[A-Z0-9_]+\.md$/.test(name) && name != "README.md";
function ignored(files) {
  if (!files.length) return new Set();
  try {
    const r = spawnSync("git", ["check-ignore", "--stdin"], { cwd: path.dirname(files[0]), input: files.join("\n") + "\n", encoding: "utf8" });
    if (r.status === 0 || r.status === 1) return new Set(r.stdout.split("\n").filter(Boolean));
  } catch {
    // (No git here: the names above are what is known.)
  }
  return new Set();
}

const rel = (file) => path.relative(repoDir, file).split(path.sep).join("/");
const read = (file) => fs.readFileSync(file, "utf8").replace(/\r\n?/g, "\n");
const write = (file, data) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, data);
};
const sha = (text) => createHash("sha256").update(text).digest("hex");

// ---- After `mote build`: the compiler writes an llms.txt of its own (what
// can be pressed on the page). The docs' index goes first; that follows it.
if (flag("--finish")) {
  const dist = path.resolve(opt("--finish"));
  // Where the site will be (MOTE_URL), its pages are listed for whoever indexes it: each is an
  // address of its own, and arrives with its words (the app says routes=paths render=ahead).
  const origin = (process.env.MOTE_URL ?? "").replace(/\/+$/, "");
  if (fs.existsSync(path.join(dist, "pages.json"))) {
    const pages = JSON.parse(read(path.join(dist, "pages.json"))).pages;
    if (/^https?:\/\//.test(origin)) {
      const amp = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
      const urls = pages.map((p) => `  <url><loc>${amp(origin + "/" + encodeURI(p.path))}</loc></url>`);
      write(path.join(dist, "sitemap.xml"), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join("\n")}\n</urlset>\n`);
      if (!fs.existsSync(path.join(dist, "robots.txt"))) write(path.join(dist, "robots.txt"), `User-agent: *\nAllow: /\n\nSitemap: ${origin}/sitemap.xml\n`);
    }
    const hostLabel = origin ? origin.replace(/^https?:\/\//, "") : "motelang.com";
    const cards = pages.map((p) => ({
      slug: p.path === "" ? "home" : p.path.replaceAll("/", "-"),
      section: p.path === "" ? "" : p.section || "Docs",
      title: p.path === "" ? "Mote" : p.title,
      summary:
        p.path === ""
          ? "One file holds the pages, the back end, the data and sign-in; one zero-dependency Rust compiler."
          : p.blurb || "",
      urlPath: p.path === "" ? hostLabel : `${hostLabel}/${p.path}`,
    }));
    const ogRes = await generateOgCards({
      mote: moteBin,
      theme: "docs",
      outDir: path.join(dist, "og"),
      cacheDir: path.join(here, ".og-cache"),
      cards,
    });
    console.log(`  og cards: ${ogRes.total} total (${ogRes.rendered} rendered, ${ogRes.cached} cached)`);
  }
  const index = path.join(outDir, "llms.txt");
  const built = path.join(dist, "llms.txt");
  if (fs.existsSync(index)) {
    let own = fs.existsSync(built) ? read(built) : "";
    const docs = read(index);
    if (own.startsWith(docs)) process.exit(0);
    own = own.replace(/^# .*\n+/, "").replace(/^#/gm, "##");
    write(built, docs + (own.trim() ? "\n## This site as a program\n\nThe site is a Mote app; a program driving a browser can press its controls.\n\n" + own.trim() + "\n" : ""));
  }
  process.exit(0);
}

// ---- The docs as plain files (build.sh --static) ------------------------
//
// --static-entry: the program, as .static/app.mote beside this file: app.mote with its back
// end left out (found by the compiler's own reading of it, `mote tree --json`: each item at
// the top whose line begins `server` or `extern server` is blanked, so that every other line
// keeps its number), `usage=…` taken off its app line, and static.mote after it. Beside it,
// agents.mote without its `server` lines (there are none), and the rest of this folder as it is.
if (flag("--static-entry")) {
  const dir = path.join(here, ".static");
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir);
  const app = path.join(here, "app.mote");
  const tree = spawnSync(moteBin, ["tree", app, "--json"], { encoding: "utf8", maxBuffer: 64 << 20 });
  if (tree.status !== 0) {
    console.error(`build.mjs: \`mote tree\` could not read app.mote:\n${tree.stderr}`);
    process.exit(1);
  }
  const lines = read(app).split("\n");
  let dropped = 0;
  let usage = false;
  for (const node of JSON.parse(tree.stdout)) {
    const first = lines[node.start[0] - 1];
    if (node.kind === "app") {
      const line = first.replace(/\s+usage=\S+/, "");
      usage = line !== first;
      lines[node.start[0] - 1] = line;
    } else if (/^(extern\s+)?server\s/.test(first)) {
      for (let at = node.start[0]; at <= node.end[0]; at++) lines[at - 1] = "";
      dropped++;
    }
  }
  const left = lines.findIndex((l) => /^(extern\s+)?server\s/.test(l));
  if (!dropped || left >= 0) {
    console.error(`build.mjs: the back end of app.mote was not found whole${left >= 0 ? ` (line ${left + 1} is left)` : ""}`);
    process.exit(1);
  }
  write(path.join(dir, "app.mote"), lines.join("\n").replace(/\n*$/, "\n\n") + read(path.join(here, "static.mote")));
  write(path.join(dir, "agents.mote"), read(path.join(here, "agents.mote")).split("\n").filter((l) => !/^server\s/.test(l)).join("\n"));
  const own = new Set(["app.mote", "agents.mote", "static.mote"]);
  for (const name of fs.readdirSync(here)) {
    if (!own.has(name) && !name.startsWith(".") && !name.startsWith("dist")) fs.symlinkSync(path.join("..", name), path.join(dir, name));
  }
  console.log(`  ${rel(path.join(dir, "app.mote"))}: app.mote less ${dropped} item(s) of its back end${usage ? " and usage=" : ""}, with static.mote`);
  process.exit(0);
}

// --static-finish DIR: after `mote build .static/app.mote --out DIR`, which drew `/`. Every
// other page is drawn by the back end that build made (it does nothing but draw), as
// <page>/index.html; each heading's address gets a small file that sends the browser to the
// page at it; then what is only a back end's goes (server/, Dockerfile, .env.example, the
// .gz copies a host makes itself), and _headers says what the docs' back end sent.
if (flag("--static-finish")) {
  const dist = path.resolve(opt("--static-finish"));
  const site = JSON.parse(read(path.join(dist, "pages.json")));
  const origin = (process.env.MOTE_URL ?? "").replace(/\/+$/, "");
  const net = await import("node:net");
  const port = await new Promise((ok) => {
    const s = net.createServer().listen(0, "127.0.0.1", () => {
      const p = s.address().port;
      s.close(() => ok(p));
    });
  });
  const data = fs.mkdtempSync(path.join(os.tmpdir(), "mote-docs-draw-"));
  const env = { ...process.env, MOTE_DATA: data, MOTE_LOG: "off" };
  delete env.MOTE_AHEAD;
  delete env.MOTE_AHEAD_KEEP;
  const back = spawn("bun", ["server/main.js", "--port", String(port)], { cwd: dist, env, stdio: "ignore" });
  const base = `http://127.0.0.1:${port}`;
  // (A tag of the head that names where it was drawn goes, as from the compiler's own drawing.)
  const unaddressed = (html) => {
    const end = html.indexOf("<style>");
    if (end < 0 || !html.slice(0, end).includes(base)) return html;
    return html.slice(0, end).replace(/<[^>]*>/g, (tag) => (tag.includes(base) ? "" : tag)) + html.slice(end);
  };
  let drawn = 0;
  let stubs = 0;
  try {
    let up = false;
    for (let i = 0; i < 200 && !up; i++) {
      up = await fetch(`${base}/healthz`).then((r) => r.ok, () => false);
      if (!up) await new Promise((ok) => setTimeout(ok, 50));
    }
    if (!up) throw new Error("the back end that draws did not come up");
    const todo = site.pages.filter((p) => p.path !== "");
    const draw = async (p) => {
      const r = await fetch(`${base}/${encodeURI(p.path)}`);
      const html = await r.text();
      if (r.status !== 200 || !html.includes("<div id=mote-ahead")) throw new Error(`/${p.path} was not drawn (${r.status})`);
      write(path.join(dist, p.path, "index.html"), unaddressed(html));
      drawn++;
    };
    await Promise.all(
      Array.from({ length: 4 }, async () => {
        while (todo.length) await draw(todo.shift());
      }),
    );
    if (!read(path.join(dist, "index.html")).includes("<div id=mote-ahead")) throw new Error("/ was not drawn by mote build");
  } catch (e) {
    console.error(`build.mjs: ${e.message}`);
    process.exitCode = 1;
  } finally {
    back.kill();
    fs.rmSync(data, { recursive: true, force: true });
  }
  if (process.exitCode) process.exit(1);
  const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
  const paths = new Set(site.pages.map((p) => p.path));
  for (const p of site.pages) {
    const at = p.path === "" ? "index" : p.path;
    for (const h of p.headings) {
      if (!h.id || paths.has(`${at}/${h.id}`) || /[./\\?#%]/.test(h.id)) continue;
      const to = `/${encodeURI(p.path)}#h:${h.id}`;
      const file = path.join(dist, at, h.id, "index.html");
      if (fs.existsSync(file)) continue;
      write(
        file,
        `<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">` +
          `<title>${esc(h.title)} · ${esc(p.title)} · Mote docs</title><meta name=robots content=noindex>` +
          (origin ? `<link rel=canonical href="${esc(origin + "/" + encodeURI(p.path))}">` : "") +
          `<script>location.replace(${JSON.stringify(to)})</script>` +
          `<noscript><meta http-equiv=refresh content="0; url=${esc(to)}"></noscript>` +
          `<p><a href="${esc(to)}">${esc(h.title)}</a>, in ${esc(p.title)}.</p>\n`,
      );
      stubs++;
    }
  }
  for (const name of ["server", "Dockerfile", ".env.example"]) fs.rmSync(path.join(dist, name), { recursive: true, force: true });
  const unzip = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const at = path.join(dir, e.name);
      if (e.isDirectory()) unzip(at);
      else if (e.name.endsWith(".gz")) fs.rmSync(at);
    }
  };
  unzip(dist);
  const headers = path.join(dist, "_headers");
  const had = fs.existsSync(headers) ? read(headers).replace(/\n*$/, "\n\n") : "";
  write(
    headers,
    had +
      `# What the docs' back end sent with each answer, for a host that reads this file (Workers
# Static Assets, Cloudflare Pages, Netlify; \`mote serve\`). Every page, and sw.js, is asked
# for again each time; a file whose name has its hash in it is kept for good.
/*
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  Content-Security-Policy: frame-ancestors 'self'
  Cache-Control: no-cache
/assets/*
  ! Cache-Control
  Cache-Control: public, max-age=31536000, immutable
/og/*
  ! Cache-Control
  Cache-Control: public, max-age=86400
`,
  );
  console.log(`  drawn: ${drawn + 1} page(s), and ${stubs} heading address(es) that lead to them; _headers written`);
  process.exit(0);
}

// ---- Reading Markdown -------------------------------------------------

// The words of a line of Markdown, without its marks.
function plain(md) {
  return md
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[((?:[^\[\]]|\[[^\[\]]*\])*)\]\([^)]*\)/g, "$1")
    .replace(/\[((?:[^\[\]]|\[[^\[\]]*\])*)\]\[[^\]]*\]/g, "$1")
    .replace(/<((?:https?|mailto):[^>]+)>/g, "$1")
    .replace(/(`+)(.*?)\1/g, "$2")
    .replace(/(\*\*|__)(?=\S)(.+?)(?<=\S)\1/g, "$2")
    .replace(/(?<![\w*])\*(?=\S)(.+?)(?<=\S)\*(?![\w*])/g, "$1")
    .replace(/(?<![\w_])_(?=\S)(.+?)(?<=\S)_(?![\w_])/g, "$1")
    .replace(/~~(.+?)~~/g, "$1")
    .replace(/\\([\\`*_{}\[\]()#+\-.!|<>~])/g, "$1")
    .replace(/\s+/g, " ")
    .trim();
}

// A heading's anchor, as GitHub and the syntax battery make it.
function slug(title) {
  const s = title.toLowerCase().trim().replace(/[^\p{L}\p{N}\s_-]/gu, "").replace(/\s+/g, "-");
  return s || "section";
}

// A line with what is inside its code spans blanked, so marks in code are not read as marks.
function maskCode(line) {
  let out = "";
  let i = 0;
  while (i < line.length) {
    if (line[i] === "\\" && i + 1 < line.length) {
      out += "\\" + (line[i + 1] === "`" ? "x" : line[i + 1]);
      i += 2;
      continue;
    }
    if (line[i] !== "`") {
      out += line[i++];
      continue;
    }
    let n = 0;
    while (line[i + n] === "`") n++;
    let j = i + n;
    let close = -1;
    while (j < line.length) {
      if (line[j] !== "`") {
        j++;
        continue;
      }
      let m = 0;
      while (line[j + m] === "`") m++;
      if (m === n) {
        close = j;
        break;
      }
      j += m;
    }
    if (close < 0) {
      out += line.slice(i, i + n);
      i += n;
    } else {
      out += "`".repeat(n) + "x".repeat(close - i - n) + "`".repeat(n);
      i = close + n;
    }
  }
  return out;
}

const INLINE_LINK = /(!?)\[((?:[^\[\]]|\[[^\[\]]*\])*)\]\(\s*(<[^>]*>|[^)\s]*)((?:\s+(?:"[^"]*"|'[^']*'|\([^)]*\)))?\s*)\)/g;
const LINK_DEF = /^( {0,3}\[(?!\^)([^\]]+)\]:\s*)(<[^>]*>|\S+)(.*)$/;
const LIST_ITEM = /^\s*(?:[-*+]|\d{1,9}[.)])\s+/;

// One page, read: its lines sorted into prose, fences and indented code;
// its headings, links and code blocks, each with the line it stands on.
function scan(text) {
  const lines = text.split("\n");
  const kinds = new Array(lines.length).fill("prose"); // prose | fence | code (inside a fence) | indented
  const heads = [];
  const fences = [];
  const links = [];
  const indented = [];
  let fence = null;
  let inList = false;
  let prevBlank = true;
  let inIndented = false;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (fence) {
      const close = line.match(/^\s*(`{3,}|~{3,})\s*$/);
      if (close && close[1][0] === fence.mark[0] && close[1].length >= fence.mark.length) {
        kinds[i] = "fence";
        fence.end = i + 1;
        fence.code = fence.rows.map((r) => (r.startsWith(fence.pad) ? r.slice(fence.pad.length) : r.trimStart())).join("\n");
        fence.whole = fence.indent === 0 && fence.rows.length > 0 && WHOLE.test(fence.rows[0]);
        fences.push(fence);
        fence = null;
      } else {
        kinds[i] = "code";
        fence.rows.push(line);
      }
      continue;
    }
    const open = line.match(/^(\s*(?:>\s*)*)(`{3,}|~{3,})\s*([^`]*)$/);
    if (open) {
      kinds[i] = "fence";
      fence = { line: i + 1, end: lines.length, mark: open[2], pad: open[1], indent: open[1].length, lang: open[3].trim().split(/\s+/)[0] || "", rows: [], code: "", whole: false };
      prevBlank = false;
      inIndented = false;
      continue;
    }
    if (line.trim() === "") {
      prevBlank = true;
      continue;
    }
    if (/^(?: {4}|\t)/.test(line) && !inList && (prevBlank || inIndented)) {
      kinds[i] = "indented";
      if (!inIndented) indented.push({ line: i + 1 });
      inIndented = true;
      prevBlank = false;
      continue;
    }
    inIndented = false;
    if (LIST_ITEM.test(line)) inList = true;
    else if (/^\S/.test(line)) inList = false;
    // A heading: `# words`, or words with `===` / `---` under them.
    const atx = line.match(/^ {0,3}(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/);
    const under = i + 1 < lines.length && prevBlank && /^\S/.test(line) && !/^[#>|`~\-*+]/.test(line) && !LIST_ITEM.test(line) ? lines[i + 1].match(/^ {0,3}(=+|-+)[ \t]*$/) : null;
    if (atx && atx[2].trim() !== "") heads.push({ level: atx[1].length, raw: atx[2].trim(), line: i + 1, top: /^#/.test(line), span: 1 });
    else if (under) {
      heads.push({ level: under[1][0] === "=" ? 1 : 2, raw: line.trim(), line: i + 1, top: true, span: 2 });
      kinds[i + 1] = "under";
    }
    prevBlank = false;
    if (kinds[i] === "under") continue;
    // Links: written in place, or by a name defined elsewhere.
    const masked = maskCode(line);
    const def = masked.match(LINK_DEF);
    if (def) {
      links.push({ line: i + 1, dest: line.slice(def[1].length, def[1].length + def[3].length), from: def[1].length, to: def[1].length + def[3].length, image: false, def: true, text: def[2] });
      continue;
    }
    for (const m of masked.matchAll(INLINE_LINK)) {
      const from = m.index + m[1].length + 1 + m[2].length + 2 + (m[0].slice(m[1].length + m[2].length + 3).length - m[0].slice(m[1].length + m[2].length + 3).trimStart().length);
      links.push({ line: i + 1, dest: line.slice(from, from + m[3].length), from, to: from + m[3].length, image: m[1] === "!", def: false, text: line.slice(m.index + m[1].length + 1, m.index + m[1].length + 1 + m[2].length) });
    }
  }
  if (fence) {
    fence.code = fence.rows.join("\n");
    fences.push(fence);
  }
  // Anchors: a repeat gets -1, -2 (and is reported by the checker).
  const seen = new Map();
  for (const h of heads) {
    h.title = plain(h.raw);
    h.base = slug(h.title);
    const n = seen.get(h.base) ?? 0;
    seen.set(h.base, n + 1);
    h.id = n === 0 ? h.base : `${h.base}-${n}`;
    h.again = n > 0;
  }
  return { lines, kinds, heads, fences, links, indented };
}

// ---- The pages ----------------------------------------------------------

function walk(dir, top) {
  const found = [];
  for (const name of fs.readdirSync(dir).sort()) {
    const full = path.join(dir, name);
    const st = fs.statSync(full);
    if (st.isDirectory()) {
      if (!(top && SKIP.has(name)) && !name.startsWith(".")) found.push(...walk(full, false));
    } else if (name.toLowerCase().endsWith(".md") && !INTERNAL(name)) found.push(full);
  }
  if (!top) return found;
  const out = ignored(found);
  return found.filter((f) => !out.has(f));
}

const pages = [];
const byFile = new Map();
function addPage(file, pagePath, own) {
  const text = read(file);
  const s = scan(text);
  const h1 = s.heads.find((h) => h.level === 1);
  const title = h1 ? h1.title : path.basename(file, ".md");
  // What it is about: its first paragraph.
  let blurb = "";
  for (let i = h1 ? h1.line + h1.span - 1 : 0; i < s.lines.length; i++) {
    const line = s.lines[i];
    if (line.trim() === "") {
      if (blurb) break;
      continue;
    }
    if (s.kinds[i] !== "prose" || /^\s*(#|\||>|```|~~~)/.test(line) || LIST_ITEM.test(line)) {
      if (blurb) break;
      continue;
    }
    blurb += " " + line.trim();
  }
  // (A sentence that only points back at the root doc says nothing of the page.)
  blurb = plain(
    blurb
      .split(/(?<=[.!?])\s+/)
      .filter((s) => !/\]\((?:\.\.?\/)*README\.md[^)]*\)/.test(s))
      .join(" "),
  );
  if (blurb.length > 220) blurb = blurb.slice(0, 217).replace(/\s+\S*$/, "") + "…";
  const page = { path: pagePath, file: rel(file), abs: file, text, title, blurb, section: "", parent: "", own, placed: false, kids: [], ...s };
  pages.push(page);
  byFile.set(file, page);
  return page;
}

const rootFile = path.join(docsDir, "README.md");
for (const file of walk(docsDir, true)) {
  const p = path.relative(docsDir, file).split(path.sep).join("/").replace(/\.md$/i, "");
  addPage(file, file === rootFile ? "" : p, false);
}
// The extensions' READMEs (extensions/README.md, extensions/usage/README.md, …)
// are pages too, at extensions and extensions/usage: the map links to the
// first, and each folder's hangs under it.
const extDir = path.join(repoDir, "extensions");
if (path.resolve(docsDir) === path.join(repoDir, "docs") && fs.existsSync(extDir)) {
  for (const file of walk(extDir, true)) {
    const p = path.relative(repoDir, file).split(path.sep).join("/").replace(/\/?README\.md$/i, "").replace(/\.md$/i, "");
    addPage(file, p, false);
  }
}
if (fs.existsSync(ownPages)) for (const file of walk(ownPages, false)) addPage(file, "site/" + path.basename(file, ".md"), true);
const root = byFile.get(rootFile) ?? null;

const routeOf = (page, anchor) => (anchor ? `/${page.path || "index"}/${anchor}` : `/${page.path}`);
const mdOf = (page) => (page.path || "index") + ".md";

// Where a link written on `page` goes.
function resolve(page, dest) {
  let d = dest.trim();
  if (d.startsWith("<") && d.endsWith(">")) d = d.slice(1, -1);
  if (d === "") return { kind: "empty" };
  if (/^[a-z][a-z0-9+.\-]*:/i.test(d) || d.startsWith("//")) return { kind: "outside" };
  let hash = "";
  const at = d.indexOf("#");
  if (at >= 0) {
    hash = d.slice(at + 1);
    d = d.slice(0, at);
  }
  d = d.replace(/\?.*$/, "");
  try {
    d = decodeURIComponent(d);
    hash = decodeURIComponent(hash);
  } catch {}
  let target = page;
  if (d !== "") {
    const file = path.resolve(path.dirname(page.abs), d);
    target = byFile.get(file) ?? (fs.existsSync(file) && fs.statSync(file).isDirectory() ? byFile.get(path.join(file, "README.md")) : null) ?? null;
    if (!target) {
      const inRepo = !path.relative(repoDir, file).startsWith("..");
      if (fs.existsSync(file) && inRepo) return { kind: "file", file, route: "/file/" + rel(file) };
      return { kind: "missing", route: "/missing/" + path.relative(docsDir, file).split(path.sep).join("/"), why: `${d} does not exist` };
    }
  }
  if (hash !== "" && !target.heads.some((h) => h.id === hash)) {
    const near = target.heads.find((h) => h.id.includes(hash.toLowerCase()) || hash.toLowerCase().includes(h.id));
    return { kind: "anchor", target, route: routeOf(target), why: `no heading makes #${hash} in ${target.file}${near ? ` (nearest: #${near.id})` : ""}` };
  }
  return { kind: "page", target, hash, route: routeOf(target, hash) };
}

// ---- The order: the root doc's links, section by section ------------------

const sections = [];
function sectionNamed(name) {
  let s = sections.find((x) => x.name === name);
  if (!s) sections.push((s = { name, pages: [] }));
  return s;
}
function place(page, section, parent) {
  page.placed = true;
  page.section = section;
  page.parent = parent ? parent.path : "";
  if (parent) parent.kids.push(page);
  else sectionNamed(section).pages.push(page);
}
// A page that sits in a folder named after another page hangs under that page.
const folderOf = (p) => pages.find((x) => x.placed && !x.own && x.path !== "" && x.path === path.posix.dirname(p.path));
const hang = () => {
  for (let changed = true; changed; ) {
    changed = false;
    for (const p of pages.filter((x) => !x.placed && !x.own)) {
      const folder = folderOf(p);
      if (!folder) continue;
      place(p, folder.section, folder);
      changed = true;
    }
  }
};
const reached = new Set();
if (root) {
  place(root, "Start", null);
  const headAt = new Map(root.heads.map((h) => [h.line, h]));
  const linksAt = new Map();
  for (const l of root.links) linksAt.set(l.line, [...(linksAt.get(l.line) ?? []), l]);
  // First the root doc's lists: a link that opens a row of a table or an
  // item of a list names a page, under the heading it stands under. Then
  // the pages it only mentions in passing, in the order it mentions them.
  for (const listed of [true, false]) {
    let section = "Start";
    for (let n = 1; n <= root.lines.length; n++) {
      const h = headAt.get(n);
      if (h && h.level >= 2) section = h.title;
      const text = root.lines[n - 1];
      for (const l of linksAt.get(n) ?? []) {
        const opens = /^\s*(?:\|\s*|(?:[-*+]|\d{1,9}[.)])\s+)\[$/.test(text.slice(0, text.lastIndexOf("[", l.from)) + "[");
        if (listed && !opens) continue;
        const r = resolve(root, l.dest);
        if (r.kind !== "page" || r.target.placed || r.target.own) continue;
        place(r.target, section, null);
        if (listed) {
          // What the root doc says of it: the rest of the row or the item.
          const after = plain(text.slice(text.indexOf(")", l.to) + 1).replace(/\|\s*$/, "").replace(/^[\s|:–—\-,.]+/, ""));
          if (after.length > 12 && !after.includes("](")) r.target.note = after;
        }
      }
    }
    if (listed) hang();
  }
  // What can be reached from the root doc, by any number of links.
  const walkFrom = (p) => {
    if (reached.has(p)) return;
    reached.add(p);
    for (const l of p.links) {
      const r = resolve(p, l.dest);
      if (r.kind === "page" || r.kind === "anchor") walkFrom(r.target);
    }
  };
  walkFrom(root);
} else {
  // No root doc yet: the folders are the sections.
  for (const p of pages.filter((x) => !x.own)) place(p, p.path.includes("/") ? p.path.split("/")[0] : "Mote", null);
  sections.sort((a, b) => (a.name === "Mote" ? -1 : b.name === "Mote" ? 1 : a.name.localeCompare(b.name)));
  for (const p of pages) reached.add(p);
}
// Pages the root doc does not name but its pages do: under the page that leads to them.
for (let changed = true; changed; ) {
  changed = false;
  hang();
  for (const p of pages.filter((x) => x.placed && !x.own)) {
    for (const l of p.links) {
      const r = resolve(p, l.dest);
      if (r.kind !== "page" || r.target.placed || r.target.own) continue;
      place(r.target, p.section, p);
      changed = true;
    }
  }
}
const unreachable = pages.filter((p) => !p.own && !reached.has(p));
for (const p of pages.filter((x) => !x.placed && !x.own)) place(p, "Not in the map", null);
for (const p of pages.filter((x) => x.own)) place(p, "This site", null);

// What hangs under a page, in the order that page names them.
for (const p of pages.filter((x) => x.kids.length > 1)) {
  const named = p.links.map((l) => resolve(p, l.dest)).filter((r) => r.kind === "page").map((r) => r.target);
  const at = (k) => (named.indexOf(k) < 0 ? 1e9 : named.indexOf(k));
  p.kids.sort((a, b) => at(a) - at(b));
}

// Reading order: each section's pages, each followed by what hangs under it.
const order = [];
const follow = (p) => {
  order.push(p);
  p.kids.forEach(follow);
};
for (const s of sections) s.pages.forEach(follow);

// ---- Each page's text, cut into parts: headings, prose, runnable examples ---

const problems = [];
const problem = (page, line, what) => problems.push({ file: page.file, line, what });
let linkCount = 0;

function partsOf(page) {
  const parts = [];
  const headAt = new Map(page.heads.filter((h) => h.top).map((h) => [h.line, h]));
  const fenceAt = new Map(page.fences.map((f) => [f.line, f]));
  const linksAt = new Map();
  for (const l of page.links) linksAt.set(l.line, [...(linksAt.get(l.line) ?? []), l]);
  const defs = [];
  let buf = [];
  const flush = () => {
    const text = buf.join("\n").replace(/^\n+|\s+$/g, "");
    if (text !== "") parts.push({ k: "md", text });
    buf = [];
  };
  for (let n = 1; n <= page.lines.length; n++) {
    let line = page.lines[n - 1];
    const h = headAt.get(n);
    if (h) {
      flush();
      parts.push({ k: "h", level: h.level, id: h.id, title: h.title, raw: h.raw, line: n });
      n += h.span - 1;
      continue;
    }
    const f = fenceAt.get(n);
    if (f && f.whole) {
      flush();
      const code = f.code.split("\n").slice(1).join("\n").replace(/^\n+/, "");
      parts.push({ k: "ex", id: `${(page.path || "index").replace(/\//g, "-")}-L${f.line}`, lang: f.lang || "mote", code, line: f.line, built: "", errors: [] });
      n = f.end;
      continue;
    }
    // Links become the site's own addresses (the .md copies keep them as written).
    for (const l of [...(linksAt.get(n) ?? [])].reverse()) {
      const r = resolve(page, l.dest);
      linkCount++;
      let to = null;
      if (r.kind === "page") to = encodeURI(r.route);
      else if (r.kind === "anchor") {
        problem(page, n, `broken link: ${l.dest}: ${r.why}`);
        to = encodeURI(r.route);
      } else if (r.kind === "missing") {
        problem(page, n, `broken link: ${l.dest}: ${r.why}`);
        to = encodeURI(r.route);
      } else if (r.kind === "file") {
        if (l.image) {
          const name = "_files/" + rel(r.file);
          write(path.join(outDir, name), fs.readFileSync(r.file));
          to = encodeURI(name);
        } else to = encodeURI(r.route);
      } else if (r.kind === "empty") problem(page, n, `broken link: [${l.text}] goes nowhere`);
      if (to !== null) {
        line = line.slice(0, l.from) + to + line.slice(l.to);
        if (r.kind === "missing" && !l.def && !l.image) {
          // Shown as broken: the words stay, and say so.
          const end = line.indexOf(")", l.from + to.length);
          if (end >= 0) line = line.slice(0, end + 1) + " *(broken link)*" + line.slice(end + 1);
        }
      }
      if (l.def) defs.push(line);
    }
    buf.push(line);
  }
  flush();
  // A link's definition may stand anywhere on the page: every part gets them.
  if (defs.length > 0) for (const p of parts) if (p.k === "md" && /\]\[|\[[^\]]+\](?!\()/.test(p.text)) p.text += "\n\n" + defs.filter((d) => !p.text.includes(d)).join("\n");
  return parts;
}

fs.rmSync(outDir, { recursive: true, force: true, maxRetries: 3 });
fs.mkdirSync(outDir, { recursive: true });
for (const p of order) p.parts = partsOf(p);

// ---- The checker's other rules -----------------------------------------------

if (!root) problems.push({ file: rel(rootFile), line: 1, what: "missing: the root doc, whose links are the map" });
for (const p of unreachable) problem(p, 1, `unreachable: no page leads here from ${root ? root.file : "the root doc"}`);
// Two files at one address (docs/x.md and extensions/x/README.md both make /x): the site would show one of them.
for (const p of pages) {
  const first = pages.find((x) => x.path === p.path);
  if (first !== p) problem(p, 1, `the same address as ${first.file}, /${p.path || "index"}: rename one of the two files`);
}
for (const p of order) {
  for (const h of p.heads) {
    if (!h.again) continue;
    const first = p.heads.find((x) => x.base === h.base);
    problem(p, h.line, `same anchor twice: "${h.title}" makes #${h.base} again (first on line ${first.line})`);
  }
  for (const f of p.fences) if (f.lang === "") problem(p, f.line, "code block names no language");
  // A heading of one page and another page may want the same address.
  for (const h of p.heads) {
    const other = order.find((x) => x.path === `${p.path || "index"}/${h.id}`);
    if (other) problem(p, h.line, `address taken twice: #${h.id} here and the page ${other.file} are both /${other.path}`);
  }
}

// ---- The examples: every whole program, checked and built ---------------------

// What a built page needs to live in a sandboxed frame: there the browser
// refuses localStorage outright, and a page with `persist` would stop at
// its first line. This gives it one that lasts as long as the frame.
const FRAME_HEAD =
  '<script>(function(){try{window.localStorage.getItem("")}catch(e){var m={};var s={getItem:function(k){return Object.prototype.hasOwnProperty.call(m,k)?m[k]:null},setItem:function(k,v){m[k]=String(v)},removeItem:function(k){delete m[k]},clear:function(){m={}},key:function(i){return Object.keys(m)[i]||null}};Object.defineProperty(s,"length",{get:function(){return Object.keys(m).length}});try{Object.defineProperty(window,"localStorage",{value:s,configurable:true})}catch(e){}}})()</script>';
const framed = (html) => (html.includes("<body>") ? html.replace("<body>", "<body>" + FRAME_HEAD) : FRAME_HEAD + html);

const run = (cmd, argv, cwd) =>
  new Promise((done) => {
    const child = spawn(cmd, argv, { cwd, stdio: ["ignore", "pipe", "pipe"] });
    let out = "";
    let err = "";
    const timer = setTimeout(() => child.kill("SIGKILL"), 60000);
    child.stdout.on("data", (d) => (out += d));
    child.stderr.on("data", (d) => (err += d));
    child.on("error", (e) => {
      clearTimeout(timer);
      done({ code: 127, out, err: String(e.message) });
    });
    child.on("close", (code) => {
      clearTimeout(timer);
      done({ code: code ?? 1, out, err });
    });
  });

const examples = order.flatMap((p) => p.parts.filter((x) => x.k === "ex").map((ex) => ({ page: p, ex })));
let compiler = { version: "", build: "", date: "" };
const haveMote = fs.existsSync(moteBin);
if (haveMote) {
  const bin = fs.readFileSync(moteBin);
  compiler.build = sha(bin).slice(0, 8);
  compiler.date = fs.statSync(moteBin).mtime.toISOString();
  try {
    compiler.version = (read(path.join(repoDir, "compiler/Cargo.toml")).match(/^version\s*=\s*"([^"]+)"/m) ?? [])[1] ?? "";
  } catch {}
}
if (examples.length > 0 && !flag("--no-examples")) {
  if (!haveMote) {
    problems.push({ file: rel(moteBin), line: 1, what: "no compiler here: the examples were not checked or built (set MOTE_BIN or --mote)" });
  } else {
    const kept = path.join(cacheDir, "examples");
    fs.mkdirSync(kept, { recursive: true });
    const work = fs.mkdtempSync(path.join(os.tmpdir(), "mote-docs-"));
    const queue = [...examples];
    const one = async ({ page, ex }) => {
      const key = sha(compiler.build + "\n" + ex.code).slice(0, 16);
      const keptHtml = path.join(kept, key + ".html");
      const keptErr = path.join(kept, key + ".json");
      if (!fs.existsSync(keptHtml) && !fs.existsSync(keptErr)) {
        const dir = path.join(work, ex.id);
        write(path.join(dir, "app.mote"), ex.code.endsWith("\n") ? ex.code : ex.code + "\n");
        const checked = await run(moteBin, ["check", "--json", "app.mote"], dir);
        let errors = [];
        try {
          // (A warning is said by `mote check`, and is no reason an example does not compile.)
          errors = JSON.parse(checked.out || "[]").filter((e) => e.severity !== "warning");
        } catch {
          errors = [{ line: 1, col: 1, id: "", message: (checked.err || checked.out).trim().split("\n")[0] || "mote check gave no answer", fix: null }];
        }
        if (checked.code !== 0 && errors.length === 0) errors = [{ line: 1, col: 1, id: "", message: checked.err.trim().split("\n")[0] || `mote check ended with ${checked.code}`, fix: null }];
        if (errors.length === 0) {
          const built = await run(moteBin, ["build", "app.mote", "--single", "--out", "out"], dir);
          const html = path.join(dir, "out", "index.html");
          if (built.code === 0 && fs.existsSync(html)) write(keptHtml, framed(read(html)));
          else errors = [{ line: 1, col: 1, id: "", message: "mote build failed: " + (built.err.trim().split("\n")[0] || built.code), fix: null }];
        }
        if (errors.length > 0) write(keptErr, JSON.stringify(errors));
      }
      if (fs.existsSync(keptHtml)) {
        ex.built = `examples/${key}.html`;
        write(path.join(outDir, ex.built), fs.readFileSync(keptHtml));
      } else {
        ex.errors = JSON.parse(read(keptErr)).map((e) => ({ line: e.line, col: e.col, id: e.id ?? "", message: e.message, fix: e.fix ?? "" }));
        // (The program's first line is two under the fence: the fence, then the marker.)
        for (const e of ex.errors) problem(page, ex.line + 1 + e.line, `example does not compile: ${e.id ? e.id + " " : ""}${e.message}${e.fix ? ` (${e.fix})` : ""}`);
      }
    };
    const worker = async () => {
      for (let next = queue.shift(); next; next = queue.shift()) await one(next);
    };
    await Promise.all(Array.from({ length: Math.max(2, Math.min(8, os.cpus().length)) }, worker));
    fs.rmSync(work, { recursive: true, force: true });
    // What no page uses any more is dropped from the cache.
    const used = new Set(examples.map(({ ex }) => path.basename(ex.built)).filter(Boolean));
    for (const name of fs.readdirSync(kept)) {
      if (name.endsWith(".html") && !used.has(name) && Date.now() - fs.statSync(path.join(kept, name)).mtimeMs > 7 * 864e5) fs.rmSync(path.join(kept, name));
    }
  }
}
write(path.join(outDir, "examples/frame-head.html"), FRAME_HEAD);

// ---- Writing ---------------------------------------------------------------

const site = {
  mote: compiler,
  built: new Date().toISOString(),
  root: root ? root.file : "",
  sections: sections.map((s) => ({ name: s.name, pages: s.pages.map((p) => p.path) })),
  pages: order.map((p, i) => ({
    path: p.path,
    file: p.file,
    md: mdOf(p),
    title: p.title,
    section: p.section,
    parent: p.parent,
    kids: p.kids.map((k) => k.path),
    blurb: p.note ?? p.blurb,
    prev: i > 0 ? order[i - 1].path : "",
    next: i + 1 < order.length ? order[i + 1].path : "",
    first: i === 0,
    last: i + 1 === order.length,
    headings: p.heads.filter((h) => h.top).map((h) => ({ level: h.level, id: h.id, title: h.title })),
    parts: p.parts.map((x) => ({ k: x.k, text: x.text ?? "", level: x.level ?? 0, id: x.id ?? "", title: x.title ?? "", raw: x.raw ?? "", lang: x.lang ?? "", code: x.code ?? "", built: x.built ?? "", line: x.line ?? 0, errors: x.errors ?? [] })),
  })),
};
write(path.join(outDir, "pages.json"), JSON.stringify(site));

for (const p of order) write(path.join(outDir, mdOf(p)), p.text);

const name = root ? root.title : "Mote";
let llms = `# ${name}\n\n`;
if (root && root.blurb) llms += `> ${root.blurb}\n\n`;
llms +=
  "Every page of these docs is plain Markdown at the address beside its name (relative to this file); the site's `/language` is `language.md`, and a heading is the same `#anchor` in it. `llms-full.txt` is all of them in reading order, in one file. `pages.json` is the same as data: each page's path, title, section, headings and text. A `mote` block whose first line is `// docs: whole` is a whole program that compiles as it stands.\n\n";
for (const s of sections) {
  llms += `## ${s.name}\n\n`;
  const line = (p, depth) => {
    llms += `${"  ".repeat(depth)}- [${p.title}](${encodeURI(mdOf(p))})${p.note ?? p.blurb ? ": " + (p.note ?? p.blurb) : ""}\n`;
    p.kids.forEach((k) => line(k, depth + 1));
  };
  s.pages.forEach((p) => line(p, 0));
  llms += "\n";
}
write(path.join(outDir, "llms.txt"), llms);

let full = `# ${name}: every page, in reading order\n\nEach page stands between <page> marks that say its address as Markdown, its source file and its title. Links between pages are as written in the sources (relative .md paths).\n`;
for (const p of order) full += `\n<page path="${mdOf(p)}" source="${p.file}" title="${p.title.replace(/"/g, "'")}" section="${p.section.replace(/"/g, "'")}">\n\n${p.text.trim()}\n\n</page>\n`;
write(path.join(outDir, "llms-full.txt"), full);

// ---- The report -------------------------------------------------------------

problems.sort((a, b) => (a.file === b.file ? a.line - b.line : a.file < b.file ? -1 : 1));
const report = problems.map((p) => `${p.file}:${p.line}: ${p.what}`);
const bare = order.filter((p) => !p.own && p.fences.length === 0 && p.indented.length === 0);
const still = order.filter((p) => !p.own && !bare.includes(p) && !p.parts.some((x) => x.k === "ex"));
const notes = [];
if (bare.length > 0) notes.push(`note: no code at all: ${bare.map((p) => p.file).join(" ")}`);
if (still.length > 0) notes.push(`note: no example that runs (no block starts with \`// docs: whole\`): ${still.map((p) => p.file).join(" ")}`);
const built = examples.filter(({ ex }) => ex.built).length;
const summary = `${order.length} pages, ${linkCount} links, ${examples.length} whole-program examples (${built} built): ${problems.length === 0 ? "nothing wrong" : problems.length + (problems.length === 1 ? " problem" : " problems")}`;
write(path.join(cacheDir, "check.txt"), [...report, ...notes, summary].join("\n") + "\n");
if (flag("--check")) {
  for (const l of [...report, ...notes]) console.log(l);
  console.log(`docs check: ${summary}`);
  process.exit(problems.length === 0 ? 0 : 1);
}
console.log(`docs: ${summary}${problems.length ? ` (docs/site/build.sh --check lists them)` : ""}`);
console.log(`docs: wrote ${path.relative(process.cwd(), outDir) || "."}: pages.json ${fs.statSync(path.join(outDir, "pages.json")).size} bytes, ${order.length} .md, llms.txt, llms-full.txt, ${built} examples`);
