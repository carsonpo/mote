// The vault example: argon2id in wasm, in a worker. The expected key is what
// OpenSSL 3.5 gives for the same password, salt and parameters.
const setField = (id, v) =>
  `(()=>{const e=document.querySelector('#${id}');e.value=${JSON.stringify(v)};e.dispatchEvent(new Event('input',{bubbles:true}))})()`;
const watch = `(()=>{window.gap=0;let last=performance.now();window.iv=setInterval(()=>{const n=performance.now();gap=Math.max(gap,n-last);last=n},5)})()`;

export default async (page) => {
  const out = [];
  await page.sleep(200);
  out.push("a random salt: " + (await page.eval(`/^[0-9a-f]{32}$/.test(document.querySelector('#salt').value)`)));
  out.push("no password, no button: " + (await page.eval(`document.querySelector('#go').disabled`)));
  await page.eval(setField("password", "password"));
  await page.eval(setField("salt", "somesalt"));
  await page.eval(setField("memory", "65536"));
  await page.eval(watch);
  await page.click("#go");
  for (let i = 0; i < 200 && !(await page.eval(`!!document.querySelector('#key')`)); i++) await page.sleep(50);
  const gap = await page.eval(`(()=>{clearInterval(iv);return gap})()`);
  const took = await page.eval(`Number(document.querySelector('#took').textContent.match(/(\\d+) ms/)[1])`);
  out.push("key: " + (await page.eval(`document.querySelector('#key').textContent`)));
  out.push("  OpenSSL: 09316115d5cf24ed5a15a31a3ba326e5cf32edc24702987c02b6566f61913cf7");
  out.push(`  64 MiB filled, and the page never stalled 100 ms: ${gap < 100}`);
  out.push("its SHA-256 starts: " + (await page.eval(`document.querySelector('#took').textContent.match(/of it (\\w+)/)[1]`)));
  await page.eval(setField("salt", "short"));
  await page.click("#go");
  await page.sleep(400);
  out.push("a bad salt: " + (await page.eval(`document.querySelector('#error')?.textContent ?? "(no error)"`)));
  if (process.env.VERBOSE) out.push(`  (${took} ms, longest stall ${Math.round(gap)} ms)`);
  return out;
};
