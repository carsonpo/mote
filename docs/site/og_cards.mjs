#!/usr/bin/env bun
// Pre-generates 1200x630 OG PNG cards for a static Mote site using Mote's own `img.draw` WASM battery.
//
// Usage (imported or CLI):
//   import { generateOgCards } from "./og_cards.mjs";
//   await generateOgCards({ mote, theme: "docs", outDir, cacheDir, cards: [{ slug, section, title, summary, urlPath }] });

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { inflateRawSync } from "node:zlib";

if (typeof globalThis.Bun === "undefined") {
  globalThis.Bun = { inflateSync: (b) => new Uint8Array(inflateRawSync(b)) };
}

const here = path.dirname(fileURLToPath(import.meta.url));
const cardSource = path.join(here, "og_card.mote");

const THEMES = {
  docs: {
    site: "Mote Docs",
    bgFrom: "#14110e",
    bgTo: "#271c14",
    accent: "#f0a44e",
    accentSoft: "#b0480a44",
    glow2: "#6b7d4226",
  },
  playground: {
    site: "Mote Playground",
    bgFrom: "#0c0c18",
    bgTo: "#181430",
    accent: "#8b7eff",
    accentSoft: "#6d5efc3c",
    glow2: "#38bdf824",
  },
};

function findFont(candidates) {
  for (const p of candidates) {
    if (fs.existsSync(p)) return new Uint8Array(fs.readFileSync(p));
  }
  const fallback = path.join(here, "..", "..", "tests", "fixtures", "font", "mote-test.ttf");
  return new Uint8Array(fs.readFileSync(fallback));
}

function loadFonts() {
  const bold = findFont([
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    "/System/Library/Fonts/SFNS.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
  ]);
  const reg = findFont([
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/Geneva.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
  ]);
  return { bold, reg };
}

export async function generateOgCards({ mote, theme = "docs", outDir, cacheDir, cards }) {
  const pal = THEMES[theme] ?? THEMES.docs;
  fs.mkdirSync(outDir, { recursive: true });
  if (cacheDir) fs.mkdirSync(cacheDir, { recursive: true });

  const sourceHash = createHash("sha256").update(fs.readFileSync(cardSource)).digest("hex").slice(0, 12);
  let libMod = null;
  let libTmp = null;
  let fonts = null;
  let rendered = 0;
  let cached = 0;

  try {
    for (const c of cards) {
      const slug = c.slug || "home";
      const key = createHash("sha256")
        .update(JSON.stringify([sourceHash, theme, c.section || "", c.title || "", c.summary || "", c.urlPath || ""]))
        .digest("hex")
        .slice(0, 20);
      const dest = path.join(outDir, `${slug}.png`);
      const cacheFile = cacheDir ? path.join(cacheDir, `${key}.png`) : null;
      if (cacheFile && fs.existsSync(cacheFile)) {
        fs.copyFileSync(cacheFile, dest);
        cached++;
        continue;
      }
      if (!libMod) {
        libTmp = fs.mkdtempSync(path.join(os.tmpdir(), "mote-og-lib-"));
        const libJs = path.join(libTmp, "og_card.mjs");
        const r = spawnSync(mote, ["build", cardSource, "--lib", "--out", libJs], { encoding: "utf8" });
        if (r.status !== 0) {
          throw new Error(`mote build --lib og_card.mote failed:\n${r.stdout}\n${r.stderr}`);
        }
        libMod = await import(pathToFileURL(libJs).href);
        fonts = loadFonts();
      }
      const png = await libMod.renderCard(
        pal.site,
        c.section || "",
        c.title || pal.site,
        c.summary || "",
        c.urlPath || "",
        pal.bgFrom,
        pal.bgTo,
        pal.accent,
        pal.accentSoft,
        pal.glow2,
        fonts.bold,
        fonts.reg,
      );
      fs.writeFileSync(dest, png);
      if (cacheFile) fs.writeFileSync(cacheFile, png);
      rendered++;
    }
  } finally {
    if (libTmp) fs.rmSync(libTmp, { recursive: true, force: true });
  }
  return { total: cards.length, rendered, cached };
}
