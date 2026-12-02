// What the build writes, run (tests/built_whole/app.mote): the page loads and draws; a `fail`
// whose words waited for the back end says them, in the page and from a `server fn`; keys, a hash
// of pieces of bytes, base32 and base64url, on a page with no worker; and no fault in the console.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "(none)"`);
  const until = async (js, n = 250) => {
    for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(20);
    return q(js);
  };
  const changed = (id, was) => until(`(document.getElementById(${JSON.stringify(id)})?.textContent ?? "") !== ${JSON.stringify(was)}`);

  await page.send("Runtime.enable");
  await page.send("Page.enable");
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: `window.faults = []; addEventListener("error", (e) => faults.push(e.message)); addEventListener("unhandledrejection", (e) => faults.push(String(e.reason?.message ?? e.reason)));`,
  });
  await page.reload();
  await until(`document.getElementById("drawn") != null`);
  out.push(`drawn: ${await text("drawn")}`);

  await page.click("#refuse");
  await changed("failed", "");
  out.push(`refused on the page: ${await text("failed")}`);

  await page.click("#there");
  await changed("failedThere", "");
  out.push(`refused by the back end: ${await text("failedThere")}`);

  await page.click("#keys");
  await changed("said", "");
  out.push(`keys: ${await text("said")}`);

  out.push(`faults: ${JSON.stringify(await q("faults"))}`);
  return out;
};
