// The same app (tests/paths/app.mote) with its routes after `#`, as unsaid: `route.query` and
// `route.setQuery` there, and unsaved work asked about before a link or `go` moves the route.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "not there"`);
  const where = async () => `${await text("path")} | ${await text("page")} | q=${await text("q")} | ${await q(`location.hash`)}`;
  out.push("marked: " + (await q(`document.documentElement.dataset.routes ?? "nothing"`)) + " | links " + (await q(`document.getElementById("notes").getAttribute("href")`)));
  await page.click("#go");
  await page.sleep(200);
  out.push("go: " + (await where()));
  await page.click("#filter");
  await page.sleep(200);
  out.push("a query set: " + (await where()));
  await page.click("#clear");
  await page.sleep(200);
  out.push("taken away: " + (await where()));
  await page.click("#draft");
  await page.type("draft");
  await q(`window.asked = 0; window.confirm = () => (window.asked++, window.answer ?? false)`);
  await page.click("#notes");
  await page.sleep(200);
  out.push("unsaved, a link refused: " + (await where()) + " | asked " + (await q(`window.asked`)));
  await page.click("#go");
  await page.sleep(200);
  out.push("unsaved, go refused: " + (await where()) + " | asked " + (await q(`window.asked`)));
  out.push("closing the tab asks: " + (await q(`(e => (dispatchEvent(e), e.defaultPrevented))(new Event("beforeunload", {cancelable: true}))`)));
  await q(`window.answer = true`);
  await page.click("#notes");
  await page.sleep(200);
  out.push("agreed to: " + (await where()));
  return out;
};
