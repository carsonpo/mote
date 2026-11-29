// `sql`: the page says what it found; then it is reloaded and says again.
export default async (page) => {
  const read = async () => {
    for (let i = 0; i < 200 && !(await page.eval(`!!document.querySelector('#done')`)); i++) await page.sleep(100);
    return page.eval(`[...document.querySelectorAll('.line')].map(e => e.textContent)`);
  };
  const first = await read();
  await page.reload();
  return [...first, ...(await read())];
};
