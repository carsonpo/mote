#!/usr/bin/env node
// Static build finish step for examples/playground:
//   node examples/playground/build.mjs --mote BIN --out DIR
//
// 1. Generates 1200x630 per-page OG PNG cards (`dist/og/<slug>.png`) via Mote's `img.draw` WASM battery.
// 2. Ensures every route in registry.mote has a static `<route>/index.html` with accurate per-page
//    <title>, description, og:*, and twitter:* tags (filling in any routes skipped by SSR).
// 3. Writes sitemap.xml / robots.txt when MOTE_URL is set, removes server-only files (server/,
//    Dockerfile, .env.example, *.gz), and writes `_headers` for static edge hosts (Workers Static Assets).

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { generateOgCards } from "../../docs/site/og_cards.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const argv = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = argv.indexOf(name);
  return i >= 0 && argv[i + 1] ? argv[i + 1] : fallback;
};

const dist = path.resolve(opt("--out", path.join(here, "dist")));
const mote = path.resolve(opt("--mote", process.env.MOTE_BIN || path.join(here, "..", "..", "compiler", "target", "release", "mote")));
const origin = (process.env.MOTE_URL ?? "").replace(/\/+$/, "");

// Parse pages() entries from registry.mote.
function readPages() {
  const src = fs.readFileSync(path.join(here, "registry.mote"), "utf8");
  const pages = [];
  const re = /\{path:\s*"([^"]+)",\s*title:\s*"([^"]+)",\s*section:\s*"([^"]+)",\s*blurb:\s*"((?:[^"\\]|\\.)*)"\}/g;
  for (const m of src.matchAll(re)) {
    pages.push({
      path: m[1],
      title: m[2],
      section: m[3],
      blurb: m[4].replace(/\\"/g, '"'),
    });
  }
  return pages;
}

const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function stampHead(shellHtml, page) {
  const slug = page.path === "/" ? "home" : page.path.slice(1).replaceAll("/", "-");
  const fullTitle = page.path === "/" ? "Mote playground" : `${page.title} · Mote playground`;
  const desc =
    page.path === "/"
      ? "Over 500 live demos of Mote: the language, its components and its back end, each with its source beside it."
      : page.blurb;
  const imgUrl = origin ? `${origin}/og/${slug}.png` : `/og/${slug}.png`;
  const pageUrl = origin ? `${origin}${page.path}` : "";
  let html = shellHtml.replace(/<title>[^<]*<\/title>/, `<title>${esc(fullTitle)}</title>`);
  const tags = [
    `<meta name="description" content="${esc(desc)}">`,
    `<meta property="og:type" content="website">`,
    `<meta property="og:site_name" content="Mote playground">`,
    `<meta property="og:title" content="${esc(fullTitle)}">`,
    `<meta property="og:description" content="${esc(desc)}">`,
    pageUrl ? `<meta property="og:url" content="${esc(pageUrl)}">` : "",
    `<meta property="og:image" content="${esc(imgUrl)}">`,
    `<meta name="twitter:card" content="summary_large_image">`,
    `<meta name="twitter:title" content="${esc(fullTitle)}">`,
    `<meta name="twitter:description" content="${esc(desc)}">`,
    `<meta name="twitter:image" content="${esc(imgUrl)}">`,
  ]
    .filter(Boolean)
    .join("");
  // Strip any existing description / og: / twitter: tags before </head> or <style> and insert fresh ones.
  const headEnd = html.indexOf("<style>");
  if (headEnd > 0) {
    let head = html.slice(0, headEnd);
    head = head.replace(/<meta\s+(?:name="(?:description|twitter:[^"]+)"|property="og:[^"]+")[^>]*>/g, "");
    html = head + tags + html.slice(headEnd);
  }
  return html;
}

const pages = readPages();
const hostLabel = origin ? origin.replace(/^https?:\/\//, "") : "playground.motelang.com";

// 1. Pre-generate 1200x630 per-page OG PNG cards.
const cards = pages.map((p) => {
  const slug = p.path === "/" ? "home" : p.path.slice(1).replaceAll("/", "-");
  return {
    slug,
    section: p.path === "/" ? "" : p.section,
    title: p.path === "/" ? "Mote Playground" : p.title,
    summary:
      p.path === "/"
        ? "Over 500 live demos of Mote: components, elements, WASM batteries, and language features."
        : p.blurb,
    urlPath: p.path === "/" ? hostLabel : `${hostLabel}${p.path}`,
  };
});

const ogRes = await generateOgCards({
  mote,
  theme: "playground",
  outDir: path.join(dist, "og"),
  cacheDir: path.join(here, ".og-cache"),
  cards,
});
console.log(`  og cards: ${ogRes.total} total (${ogRes.rendered} rendered, ${ogRes.cached} cached)`);

// 2. Fill in static `<route>/index.html` with exact per-page OG tags for any route not drawn by SSR.
const shellPath = path.join(dist, "server", "index.html");
const shellHtml = fs.existsSync(shellPath) ? fs.readFileSync(shellPath, "utf8") : fs.readFileSync(path.join(dist, "index.html"), "utf8");
let stamped = 0;
for (const p of pages) {
  if (p.path === "/") continue;
  const target = path.join(dist, p.path.slice(1), "index.html");
  if (!fs.existsSync(target)) {
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, stampHead(shellHtml, p));
    stamped++;
  }
}
if (stamped > 0) console.log(`  og fallback routes stamped: ${stamped} page(s)`);

// 3. Sitemap + robots.txt when MOTE_URL is set.
if (/^https?:\/\//.test(origin)) {
  const amp = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
  const urls = pages.map((p) => `  <url><loc>${amp(origin + p.path)}</loc></url>`);
  fs.writeFileSync(
    path.join(dist, "sitemap.xml"),
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join("\n")}\n</urlset>\n`,
  );
  fs.writeFileSync(path.join(dist, "robots.txt"), `User-agent: *\nAllow: /\n\nSitemap: ${origin}/sitemap.xml\n`);
}

// 4. Remove server-only files and pre-compressed .gz copies (edge hosts compress on the fly).
for (const name of ["server", "Dockerfile", ".env.example"]) {
  fs.rmSync(path.join(dist, name), { recursive: true, force: true });
}
const stripGz = (dir) => {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const at = path.join(dir, e.name);
    if (e.isDirectory()) stripGz(at);
    else if (e.name.endsWith(".gz")) fs.rmSync(at);
  }
};
stripGz(dist);

// 5. Write _headers for static hosting (Cloudflare Workers Static Assets, Pages, Netlify, mote serve).
const headersPath = path.join(dist, "_headers");
const prev = fs.existsSync(headersPath) ? fs.readFileSync(headersPath, "utf8").replace(/\n*$/, "\n\n") : "";
fs.writeFileSync(
  headersPath,
  prev +
    `/*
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
console.log(`  static playground ready in ${dist}`);
