// The page of tests/pg_move/app.mote, in a browser: the `live` list of the rows, as the page
// draws it (tests/all.sh real_pg_move: on SQLite, then on Postgres after the move).
export default async (page) => {
  const text = () => page.eval(`document.querySelector('#labels')?.textContent ?? ''`);
  for (let i = 0; i < 100 && !(await text()).includes("seeded"); i++) await page.sleep(50);
  return [`the page: ${await text()}`];
};
