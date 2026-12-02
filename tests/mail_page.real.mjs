// The mail extension's library in a program with a page (tests/mail_page/app.mote): the page loads,
// and parses a message itself and in a worker, to the same; no fault in the console.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "(none)"`);
  const until = async (js, n = 500) => {
    for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(20);
    return q(js);
  };
  await page.send("Page.enable");
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: `window.faults = []; addEventListener("error", (e) => faults.push(e.message)); addEventListener("unhandledrejection", (e) => faults.push(String(e.reason?.message ?? e.reason)));`,
  });
  await page.reload();
  await until(`document.getElementById("parse") != null`);
  out.push(`drawn: ${await q(`document.getElementById("parse") != null`)}`);
  await page.click("#parse");
  await until(`document.getElementById("said").textContent !== "" || document.getElementById("failed").textContent !== ""`);
  out.push(`parsed: ${await text("said")}`);
  out.push(`failed: ${await text("failed")}`);
  out.push(`faults: ${JSON.stringify(await q("faults"))}`);
  return out;
};
