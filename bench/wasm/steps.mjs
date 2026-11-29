// Times each kernel of bench/wasm/app.mote as JavaScript and as WebAssembly (run by run.sh
// through tests/real.mjs). Each is run 4 times to warm up, then 9 times; the median is said.
export default async (page) => {
  const out = [];
  for (let i = 0; i < 200 && !(await page.eval(`!!globalThis.__motew`)); i++) await page.sleep(20);
  await page.eval(`globalThis.__kept = globalThis.__motew`);
  const once = async (which) => {
    const was = await page.eval(`document.querySelector('#out').textContent`);
    await page.eval(`(()=>{const f=document.querySelector('#which');f.value=${JSON.stringify(which)};f.dispatchEvent(new Event('input',{bubbles:true}));document.querySelector('#go').click()})()`);
    for (let i = 0; i < 3000; i++) {
      const now = await page.eval(`document.querySelector('#out').textContent`);
      if (now != was && now.startsWith(which + " ")) return now.split(" ");
      await page.sleep(5);
    }
    return [which, "none", "NaN"];
  };
  const median = (xs) => xs.sort((a, b) => a - b)[xs.length >> 1];
  const time = async (which, wasm) => {
    await page.eval(`globalThis.__motew = ${wasm ? "globalThis.__kept" : "0"}`);
    for (let i = 0; i < 4; i++) await once(which);
    const ms = [];
    let value = "";
    for (let i = 0; i < 9; i++) {
      const [, v, t] = await once(which);
      value = v;
      ms.push(+t);
    }
    return { value, ms: median(ms) };
  };
  out.push("| kernel | JavaScript | WebAssembly | speed-up | same answer |");
  out.push("|---|---|---|---|---|");
  for (const which of ["geometry", "nbody", "mandelbrot", "matrix", "sieve", "sorting"]) {
    const js = await time(which, false);
    const wasm = await time(which, true);
    out.push(`| ${which} | ${js.ms.toFixed(1)} ms | ${wasm.ms.toFixed(1)} ms | ${(js.ms / wasm.ms).toFixed(2)}x | ${js.value == wasm.value ? "yes" : "NO: " + js.value + " / " + wasm.value} |`);
  }
  return out;
};
