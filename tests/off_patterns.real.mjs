// `re`, `url` and the rest in an `off fn` (tests/off_patterns/app.mote): the page works its cases on
// the page, in a worker and on the back end, and writes a line for each; then what it fetched.
export default async (page) => {
  for (let i = 0; i < 100 && !(await page.eval(`[...document.querySelectorAll('.line')].some(e => e.textContent == 'done')`)); i++) await page.sleep(100);
  const lines = await page.eval(`[...document.querySelectorAll('.line')].map(e => e.textContent).filter(t => t != 'done')`);
  // (`re`'s engine is fetched once, by the page, however many workers ask for it; or it is inside the page.)
  const fetched = await page.eval(`performance.getEntriesByType('resource').filter(e => /\\/re\\.[0-9a-f]+\\.wasm/.test(e.name)).length`);
  return [...lines, `re's engine fetched: ${fetched} time(s)`];
};
