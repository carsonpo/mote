// What a `mote check … --json` printed, on standard input, read with JSON.parse (which takes
// JSON and nothing looser). Says how much there was, and whether any text in it holds a `<`.
//   mote check app.mote --json | bun check_json.mjs "<what was asked>"
const text = await Bun.stdin.text();
let data;
try {
  data = JSON.parse(text);
} catch (e) {
  console.log(`${process.argv[2]}: NOT JSON: ${e.message}: ${text.slice(0, 200)}`);
  process.exit(0);
}
let texts = 0, withLt = 0;
const walk = (v) => {
  if (typeof v == "string") {
    texts++;
    if (v.includes("<")) withLt++;
  } else if (v && typeof v == "object") for (const [k, x] of Object.entries(v)) (walk(k), walk(x));
};
walk(data);
const what = Array.isArray(data) ? `a list of ${data.length}${data.length ? ` (${[...new Set(data.map((d) => d.id ?? d.kind))].join(", ")})` : ""}` : `a record of ${Object.keys(data).join(", ")}`;
console.log(`${process.argv[2]}: JSON, ${what}; texts with a \`<\` in them: ${withLt > 0}; written as \\x3c anywhere: ${text.includes("\\x3c")}`);
