// `extern js` (tests/externjs/app.mote), built and served by its back end: fns of the program's own JavaScript
// called on the page, a promise waited for, what a file gives checked against the declared type, a throw as a
// failure, a widget mounted in an element and told when the element goes, a callback, a file that says `off`
// run in a worker and on the back end (in Bun), and a third-party script by its address in the head.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "not there"`);
  out.push("the head: " + (await q(`[...document.querySelectorAll("script[src]")].map(s => s.outerHTML).join(" ")`)));
  await page.click("#run");
  await page.sleep(400);
  out.push("run: " + (await text("said")));
  await page.click("#failures");
  await page.sleep(400);
  out.push("a wrong answer, kept as -1: " + (await text("said")));
  out.push("a text for a number: " + (await text("f1")));
  out.push("a field of a shape: " + (await text("f2")));
  out.push("what it threw: " + (await text("f3")));
  await page.click("#mount");
  await page.sleep(300);
  out.push("mounted: " + (await text("said")) + "; in the element: " + (await q(`document.querySelector("#host #mounted")?.textContent`)));
  await page.click("#hide");
  await page.sleep(300);
  out.push("the element gone, the file told: " + (await q(`window.unmounted ?? 0`)) + " of " + (await q(`window.mountCount ?? 0`)));
  await page.click("#soon");
  await page.sleep(300);
  out.push("a callback: " + (await text("heard")));
  await page.click("#worker");
  await page.sleep(800);
  out.push("an off fn: " + (await text("said")));
  // (One file, from file://: no back end, and the files are inside the page.)
  if (await q(`location.protocol == "file:"`)) return out;
  await page.click("#back");
  await page.sleep(800);
  out.push("a server fn: " + (await text("said")));
  out.push("the files: " + (await q(`fetch("assets/" + [...performance.getEntriesByType("resource")].map(r => r.name).find(n => n.includes("/assets/glue."))?.split("/assets/")[1]).then(r => r.status + " " + r.headers.get("cache-control"))`)));
  out.push("beside the back end, not served: " + (await q(`fetch("server/js/work.4fb0f423.js").then(r => r.status)`)));
  return out;
};
