// The page of tests/markup_try/app.mote, in a browser: what each `try` shows as its input
// breaks and is fixed, and what `on failure` heard (only what no `try` caught).
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? '(nothing)'`);
  const heard = () => q(`[...document.querySelectorAll('.heard')].map(e => e.textContent.replace(/[0-9a-f]{24}/, 'ID'))`);
  const wait = async (id, not) => {
    for (let i = 0; i < 60 && (await text(id)).startsWith(not); i++) await page.sleep(50);
    return text(id);
  };
  const all = async () => {
    for (const id of ["inverse", "chart", "count", "left", "inner", "outer", "bare", "below"]) out.push(`  ${id}: ${await text(id)}`);
  };
  const chart = () => q(`[...document.querySelectorAll('span')].map(s => s.textContent).filter(t => t.endsWith(' rows')).join(', ') || '(no chart)'`);
  await wait("count", "count null");
  await wait("left", "left null");
  out.push("-- as the page opens");
  await all();
  out.push(`  the chart: ${await chart()}`);

  out.push("-- a derive that throws (n = 0)");
  await page.click("#zero");
  await page.sleep(100);
  await all();
  for (let i = 0; i < 40 && (await heard()).length < 1; i++) await page.sleep(50);
  out.push("  `on failure` heard (the try with no else): " + JSON.stringify(await heard()));
  out.push("-- n = 1, and nothing else: each try shows its else until it is built again");
  await page.click("#one");
  await page.sleep(100);
  out.push(`  inverse: ${await text("inverse")}; inner: ${await text("inner")}; bare: ${await text("bare")}`);
  await page.click("#again-inverse");
  await page.sleep(100);
  out.push(`  again: inverse: ${await text("inverse")}`);

  out.push("-- a component given none (rows = none)");
  await page.click("#norows");
  await page.sleep(100);
  out.push(`  chart: ${await text("chart")}; the chart: ${await chart()}`);
  out.push(`  inner: ${await text("inner")}; outer: ${await text("outer")}`);
  await page.click("#again-chart");
  await page.sleep(100);
  out.push(`  fixed (rows = [3]) and again: the chart: ${await chart()}; chart: ${await text("chart")}`);

  out.push("-- a live value that fails on the back end (room 2)");
  await page.click("#room2");
  out.push(`  count: ${await wait("count", "count")}`);
  await page.click("#room1");
  await page.sleep(300);
  await page.click("#again-count");
  out.push(`  room 1 and again: count: ${await wait("count", "live")}`);

  out.push("-- a resource whose call says no (gone)");
  await page.click("#gone");
  out.push(`  left: ${await wait("left", "left")}`);
  await page.click("#lamp");
  await page.sleep(400);
  await page.click("#again-left");
  out.push(`  lamp and again: left: ${await wait("left", "resource")}`);

  out.push("-- a fault outside any try");
  const before = (await heard()).length;
  await page.click("#outside");
  for (let i = 0; i < 60 && (await heard()).length <= before; i++) await page.sleep(50);
  out.push("  `on failure` heard: " + JSON.stringify((await heard()).slice(before)));
  out.push("everything `on failure` heard, in all (what the tries caught is not in it): " + (await heard()).length);
  out.push("the page is still alive: " + (await text("below")));
  return out;
};
