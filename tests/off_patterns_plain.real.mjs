// tests/off_patterns/plain.mote: the answer from the worker, and what the page fetched.
export default async (page) => {
  for (let i = 0; i < 100 && (await page.eval(`document.querySelector('.line')?.textContent`)) == "host: "; i++) await page.sleep(100);
  const line = await page.eval(`document.querySelector('.line').textContent`);
  const wasm = await page.eval(`performance.getEntriesByType('resource').filter(e => e.name.endsWith('.wasm')).length`);
  return [line, `wasm fetched: ${wasm}`];
};
