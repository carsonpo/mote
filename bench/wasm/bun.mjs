// Times bench/wasm's kernels on a back end (Bun): node/bun bench/wasm/bun.mjs <url>
const url = process.argv[2];
const call = async (which) => (await (await fetch(url + "/rpc/timed", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify([which]) })).json()).v;
const median = (xs) => xs.sort((a, b) => a - b)[xs.length >> 1];
const rows = [];
for (const which of ["geometry", "nbody", "mandelbrot", "matrix", "sieve", "sorting"]) {
  for (let i = 0; i < 3; i++) await call(which);
  const ms = [];
  let v;
  for (let i = 0; i < 7; i++) { const [value, t] = await call(which); v = value; ms.push(t); }
  rows.push(`${which} ${median(ms)} ${v}`);
}
console.log(rows.join("\n"));
