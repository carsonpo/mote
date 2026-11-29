// Path routes (tests/paths/app.mote, `routes=paths`): opened at a deep path, links and `go` moving the
// address with the History API (the page is never loaded again), back and forward, where the window was
// scrolled to put back, an in-page `#plans`, `route.query` read and written, a file's link left to the
// browser, unsaved work asked about (in the app and by `beforeunload`), a reload at a path. The same
// script then runs against `mote serve` (a static host) and the page as one file from file://, where the
// routes are after `#`.
export default async (page) => { try { return await run(page) } catch (e) { return [...(globalThis.got ?? []), String(e)] } };
const run = async (page) => {
  const out = (globalThis.got = []);
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "not there"`);
  const where = async () => `${await text("path")} | ${await text("page")} | q=${await text("q")} | ${await q(`location.protocol == "file:" ? location.hash : location.pathname + location.search + location.hash`)}`;
  const file = await q(`location.protocol == "file:"`);
  out.push("opened: " + (await where()));
  out.push("marked: " + (await q(`document.documentElement.dataset.routes`)));
  await q(`window.stayed = 1`);
  await page.click("#notes");
  await page.sleep(200);
  out.push("a link: " + (await where()) + " | title " + (await q(`document.title`)));
  out.push("the page was not loaded again: " + (await q(`window.stayed == 1`)));
  if (file) {
    await page.click("#go");
    await page.sleep(200);
    out.push("go: " + (await where()));
    await q(`history.back()`);
    await page.sleep(300);
    out.push("back: " + (await where()));
    return out;
  }
  out.push("the whole address of a path: " + (await text("whole")).replace(/:\d+/, ":PORT"));
  // (Scrolled down, then a link: the next page is at its top; back puts the window where it was.)
  await q(`window.scrollTo(0, 2000)`);
  await page.sleep(100);
  await q(`document.getElementById("n3").click()`);
  await page.sleep(200);
  out.push("from far down: " + (await where()) + " | scrolled " + (await q(`scrollY`)));
  await q(`history.back()`);
  await page.sleep(300);
  out.push("back: " + (await where()) + " | scrolled " + (await q(`Math.round(scrollY)`)));
  await q(`history.forward()`);
  await page.sleep(300);
  out.push("forward: " + (await where()) + " | scrolled " + (await q(`scrollY`)));
  await q(`history.back()`);
  await page.sleep(300);
  await q(`window.scrollTo(0, 0)`);
  await page.sleep(100);
  await page.click("#plans-link");
  await page.sleep(300);
  out.push("an anchor: " + (await where()) + " | plans in view " + (await q(`(r => r.top >= 0 && r.top < innerHeight)(document.getElementById("plans").getBoundingClientRect())`)));
  await q(`window.scrollTo(0, 0)`);
  await page.sleep(100);
  const before = await q(`history.length`);
  await page.click("#go");
  await page.sleep(200);
  out.push("go: " + (await where()));
  await page.click("#filter");
  await page.sleep(200);
  out.push("a query set: " + (await where()));
  await page.click("#clear");
  await page.sleep(200);
  out.push("taken away: " + (await where()) + " | entries added " + ((await q(`history.length`)) - before));
  out.push("a worked-out link: " + (await q(`document.getElementById("dyn").getAttribute("href")`)));
  await page.click("#dyn");
  await page.sleep(200);
  out.push("pressed: " + (await where()));
  out.push("a file's link, left to the browser: " + (await q(`document.getElementById("file").href`)).replace(/:\d+/, ":PORT") + " " + (await q(`fetch(document.getElementById("file").href).then(r => r.status)`)));
  // Unsaved work: asked first; "no" stays, in the app and back and forward.
  await page.click("#draft");
  await page.type("draft");
  await page.sleep(100);
  await q(`window.asked = []; window.confirm = (w) => (window.asked.push(w), window.answer ?? false)`);
  await page.click("#home");
  await page.sleep(200);
  out.push("unsaved, a link refused: " + (await where()) + " | asked " + (await q(`JSON.stringify(window.asked)`)));
  await q(`history.back()`);
  await page.sleep(400);
  out.push("unsaved, back refused: " + (await where()) + " | asked " + (await q(`window.asked.length`)));
  out.push("unsaved, closing the tab asks: " + (await q(`(e => (dispatchEvent(e), e.defaultPrevented))(new Event("beforeunload", {cancelable: true}))`)));
  await q(`window.answer = true`);
  await page.click("#home");
  await page.sleep(200);
  out.push("unsaved, a link agreed to: " + (await where()));
  await page.click("#save");
  await page.sleep(100);
  out.push("saved, closing asks: " + (await q(`(e => (dispatchEvent(e), e.defaultPrevented))(new Event("beforeunload", {cancelable: true}))`)) + " | asked " + (await q(`window.asked.length`)));
  await q(`history.back()`);
  await page.sleep(400);
  await page.reload();
  await page.sleep(500);
  out.push("reloaded: " + (await where()));
  out.push("a path not there: " + (await q(`fetch("no/such/place").then(r => r.status + " " + r.headers.get("content-type"))`)));
  return out;
};
