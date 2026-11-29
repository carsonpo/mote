// The shelf example: a shopping feed. It loads its feed, turns its hero,
// searches, filters by category, and keeps what is saved.
const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;

export default async (page) => {
  const out = [];
  await page.size(1280, 900);
  const wait = async (js, tries = 100) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  await wait(`!!document.querySelector('#hero')`);
  out.push("the feed: " + (await page.eval(`document.querySelectorAll('.store').length`)) + " stores on the first shelf, " + (await page.eval(`document.querySelectorAll('.trend').length`)) + " trending, " + (await page.eval(`document.querySelectorAll('.category').length`)) + " categories, " + (await page.eval(`document.querySelectorAll('.item').length`)) + " products on shelves");
  out.push("pictures marked to wait until they are near: " + (await page.eval(`[...document.images].filter(i=>i.loading=="lazy").length`)) + " of " + (await page.eval(`document.images.length`)));
  const first = await page.eval(text("#hero-title"));
  await page.eval(`document.querySelectorAll('#hero [role=button]')[1].click()`);
  await page.sleep(100);
  out.push("the hero: \"" + first + "\", and its second dot: \"" + (await page.eval(text("#hero-title"))) + "\"");

  // Search, and a category.
  await page.click("#search");
  await page.type("tea");
  await wait(`!!document.querySelector('#results')`);
  out.push("\"tea\" typed: " + (await page.eval(text("#results-count"))) + ": " + (await page.eval(`[...document.querySelectorAll('#results .item span')].map(e=>e.textContent)[0]`)) + "; the feed is put away: " + !(await page.eval(`!!document.querySelector('#hero')`)));
  await page.click("#clear");
  await page.sleep(100);
  await page.eval(`[...document.querySelectorAll('.chip')].find(e=>e.textContent=="Men").click()`);
  await page.sleep(100);
  out.push("the Men chip: " + (await page.eval(text("#results-count"))));

  // Saving: a count on the rail, a toast, and it is still there after a reload.
  await page.eval(`document.querySelectorAll('.like')[0].click(); document.querySelectorAll('.like')[2].click()`);
  await page.sleep(200);
  out.push("two saved: the rail says " + (await page.eval(text("#count"))) + ", a toast says \"" + (await page.eval(`document.querySelector('[role=status]')?.firstChild?.firstChild?.textContent ?? ""`)) + "\"");
  await page.reload();
  await wait(`!!document.querySelector('#hero')`);
  out.push("after a reload: " + (await page.eval(text("#count"))));

  // On a phone: the rail is along the bottom, and nothing is wider than the screen.
  await page.size(390, 800);
  await page.sleep(200);
  out.push("at 390 wide: side rail " + (await page.eval(`getComputedStyle(document.querySelector('#rail')).display`)) + ", page no wider than the screen: " + (await page.eval(`document.documentElement.scrollWidth<=390`)));
  return out;
};
