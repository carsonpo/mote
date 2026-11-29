// PDF files (tests/pdf/app.mote): the page works its cases, in the page and
// on the back end, and writes a line for each.
export default async (page) => {
  for (let i = 0; i < 300 && !(await page.eval(`[...document.querySelectorAll('.line')].some(e => e.textContent == 'done')`)); i++) await page.sleep(100);
  return await page.eval(`[...document.querySelectorAll('.line')].map(e => e.textContent).filter(t => t != 'done')`);
};
