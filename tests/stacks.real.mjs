// After tests/stacks.page.mjs: what the back end's log says of each fault, and the source maps
// beside the back end, decoded here (by this file's own reading of version 3), held against the
// built code: a fn's place in main.js and in the page is where its source says it is.
//
//   node tests/stacks.real.mjs <the build> <the back end's log>
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const [dist, logFile] = process.argv.slice(2);
const out = [];
const lines = readFileSync(logFile, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));

out.push("-- the log's faults");
for (const l of lines.filter((l) => l.msg == "fault")) {
  out.push(`${l.where} (${l.call ?? l.route ?? l.block}) at ${l.at}:\n  ${l.stack.split("\n").join("\n  ")}`);
}
out.push("-- the log's page faults (warn)");
for (const l of lines.filter((l) => l.msg == "page fault")) {
  out.push(`${l.level} ${l.where} at ${l.at}:\n  ${l.stack.split("\n").join("\n  ")}`);
}

// Version 3, read: each segment [generated line, column, source, line, column, name].
const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const decode = (map) => {
  const segs = [];
  let [s, l, c, n] = [0, 0, 0, 0];
  map.mappings.split(";").forEach((row, gl) => {
    let gc = 0;
    for (const seg of row.split(",").filter(Boolean)) {
      const vals = [];
      let [v, shift] = [0, 0];
      for (const ch of seg) {
        const d = B64.indexOf(ch);
        v += (d & 31) << shift;
        if (d & 32) shift += 5;
        else {
          vals.push(v & 1 ? -(v >> 1) : v >> 1);
          v = 0;
          shift = 0;
        }
      }
      gc += vals[0];
      s += vals[1];
      l += vals[2];
      c += vals[3];
      if (vals.length > 4) n += vals[4];
      segs.push([gl, gc, map.sources[s], l + 1, c + 1, vals.length > 4 ? map.names[n] : null]);
    }
  });
  return segs;
};
// Where the map says the first place of `what` in `text` came from.
const from = (text, segs, what) => {
  const at = text.indexOf(what);
  const before = text.slice(0, at);
  const line = before.split("\n").length - 1;
  const col = at - (before.lastIndexOf("\n") + 1);
  const seg = segs.filter((g) => g[0] == line && g[1] <= col).at(-1);
  return seg ? `${seg[2]}:${seg[3]}:${seg[4]}${seg[5] ? ` (${seg[5]})` : ""}` : "nothing";
};
out.push("-- the source maps");
const server = readdirSync(join(dist, "server")).sort();
out.push("beside the back end: " + server.join(", "));
out.push("a .gz of either anywhere in the build: " + readdirSync(dist, { recursive: true }).filter((f) => String(f).endsWith(".map.gz")).length);
const main = readFileSync(join(dist, "server/main.js"), "utf8");
const mainMap = JSON.parse(readFileSync(join(dist, "server/main.js.map"), "utf8"));
const mainSegs = decode(mainMap);
out.push(`main.js.map: version ${mainMap.version}, file ${mainMap.file}, ${mainMap.sources.filter((s) => !s.startsWith("mote:")).join(" and ")} and ${mainMap.sources.filter((s) => s.startsWith("mote:")).length} of the runtime's files; ${mainSegs.length} segments`);
out.push("  `server fn place` is from " + from(main, mainSegs, "function $place("));
out.push("  its `return` is from " + from(main, mainSegs, "return ($total("));
out.push("  `fn total`, in another file, is from " + from(main, mainSegs, "function $total("));
out.push("  the server's own part is from " + from(main, mainSegs, "let SRV=").replace(/:\d+:\d+/, ":<line>"));
const page = readFileSync(join(dist, "index.html"), "utf8");
const pageMap = JSON.parse(readFileSync(join(dist, "server/page.map"), "utf8"));
const pageSegs = decode(pageMap);
out.push(`page.map: version ${pageMap.version}, file ${pageMap.file}, ${pageMap.sources.filter((s) => !s.startsWith("mote:")).join(" and ")}; ${pageSegs.length} segments`);
out.push("  `fn broken`, in the page, is from " + from(page, pageSegs, "function $broken("));
out.push("  the Card's handler is from " + from(page, pageSegs, "$said.v=`${$broken()}`"));
out.push("  the reactive core is from " + from(page, pageSegs, "let fl=").replace(/:\d+:\d+/, ":<line>"));
console.log(out.join("\n"));
