// What was measured, exactly: node versions.mjs <work> <softbench> <repo root> <chrome> <bun>  (prints JSON)
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const [work, soft, root, chrome, bun] = process.argv.slice(2);
const sh = (cmd, args, cwd) => { try { return execFileSync(cmd, args, { cwd, encoding: "utf8" }).trim(); } catch { return "unknown"; } };
const pkg = (app, name) => { try { return JSON.parse(readFileSync(join(work, "build", app, "node_modules", name, "package.json"), "utf8")).version; } catch { return "unknown"; } };
console.log(JSON.stringify({
  date: new Date().toISOString().slice(0, 10),
  machine: `${sh("sysctl", ["-n", "machdep.cpu.brand_string"])}, ${sh("sysctl", ["-n", "hw.memsize"]) / 2 ** 30} GB, macOS ${sh("sw_vers", ["-productVersion"])} (${sh("uname", ["-sr"])})`,
  chrome: sh(chrome, ["--version"]),
  node: process.version,
  bun: sh(bun, ["--version"]),
  mote: { commit: sh("git", ["rev-parse", "--short", "HEAD"], root), compilerFrom: sh("git", ["log", "-1", "--format=%h", "--", "compiler", "runtime", "kit", "batteries"], root) },
  exact: { commit: sh("git", ["rev-parse", "--short", "HEAD"], join(soft, "exact")) },
  react: { react: pkg("react", "react"), "react-dom": pkg("react", "react-dom"), "react-router": pkg("react", "react-router"), vite: pkg("react", "vite"), "@vitejs/plugin-react": pkg("react", "@vitejs/plugin-react"), marked: pkg("react", "marked"), typescript: pkg("react", "typescript") },
  next: { next: pkg("next", "next"), react: pkg("next", "react"), "react-dom": pkg("next", "react-dom"), marked: pkg("next", "marked"), typescript: pkg("next", "typescript") },
  svelte: { svelte: pkg("svelte", "svelte"), "@sveltejs/kit": pkg("svelte", "@sveltejs/kit"), "@sveltejs/adapter-node": pkg("svelte", "@sveltejs/adapter-node"), "@sveltejs/vite-plugin-svelte": pkg("svelte", "@sveltejs/vite-plugin-svelte"), vite: pkg("svelte", "vite"), marked: pkg("svelte", "marked"), polka: pkg("svelte", "polka"), "@polka/compression": pkg("svelte", "@polka/compression"), typescript: pkg("svelte", "typescript") },
}, null, 2));
