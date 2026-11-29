// Mote's own engine (tests/re2/app.mote): the page works its cases and writes a line for each.
export default async (page) => {
  for (let i = 0; i < 100 && !(await page.eval(`[...document.querySelectorAll('.line')].some(e => e.textContent == 'done')`)); i++) await page.sleep(100);
  return page.eval(`[...document.querySelectorAll('.line')].map(e => e.textContent).filter(t => t != 'done')`);
};
