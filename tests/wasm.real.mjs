// `wasm fn` (tests/wasm): each answer worked out as JavaScript and as WebAssembly, and compared.
export default async (page) => {
  const out = [];
  const text = () => page.eval(`document.querySelector('#said').textContent`);
  // (Each press says how many there have been, so that the same answer twice is seen twice.)
  const press = async (id) => { const was = await text(); await page.click("#" + id); for (let i = 0; i < 100 && (await text()) == was; i++) await page.sleep(20); return (await text()).replace(/^\d+: /, ""); };
  for (let i = 0; i < 100 && !(await page.eval(`!!globalThis.__motew`)); i++) await page.sleep(20);
  out.push("the module is there: " + (await page.eval(`!!globalThis.__motew`)) + ", exports " + (await page.eval(`Object.keys(globalThis.__motew).sort().join(" ")`)));
  const wasm = await press("run");
  await page.eval(`globalThis.__kept = globalThis.__motew; globalThis.__motew = 0`);
  const js = await press("run");
  await page.eval(`globalThis.__motew = globalThis.__kept`);
  out.push("as JavaScript: " + js);
  out.push("as WebAssembly, the same: " + (wasm == js) + (wasm == js ? "" : " NO: " + wasm));
  out.push("memory is given back after each call: " + (await page.eval(`(()=>{const m=globalThis.__motew,a=m.k();document.querySelector('#run').click();return a==m.k()&&a==16})()`)));
  await page.click("#over");
  await page.sleep(200);
  out.push("an index past the end of a list is done as JavaScript, which gives: " + (await text()));
  page.events.length = 0;
  return out;
};
