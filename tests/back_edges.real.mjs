// tests/back_edges_paths/app.mote in a browser (tests/all.sh real_back_edges): a name the page adds
// that another row holds shows at once, is taken back, and the action's failure is `taken`, with
// the field. Then an address no route names: the page, with its `route "*"`.
export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const text = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? ""`);
  const until = async (test, ms = 4000) => {
    for (let i = 0; i < ms / 25; i++) {
      if (await test()) return true;
      await sleep(25);
    }
    return false;
  };
  await fetch(process.env.A2_PROXY + "/__proxy", { method: "POST", body: JSON.stringify({ up: 200, down: 200 }) });
  await page.eval(`fetch("/rpc/seed", {method: "POST", headers: {"content-type": "application/json"}, body: "[]"}).then(r => r.json())`);
  out.push(`labels on this shelf: ${JSON.stringify(await text("#labels"))}`);
  await page.click("#draft");
  await page.type("saw");
  await page.click("#label");
  out.push(`at once: ${await text("#labels")}`);
  await until(async () => (await text("#failure")).includes("["  + "taken]"));
  await until(async () => (await text("#labels")) == "");
  out.push(`taken back: ${JSON.stringify(await text("#labels"))}; failure(label): ${await text("#failure")}`);
  await page.eval(`document.querySelector('#draft').value = ''; document.querySelector('#draft').dispatchEvent(new Event('input', {bubbles: true}))`);
  await page.click("#draft");
  await page.type("plane");
  await page.click("#label");
  await until(async () => (await text("#labels")) == "plane");
  out.push(`one that is free: ${await text("#labels")}; failure(label): ${await text("#failure")}`);
  await page.eval(`history.pushState(null, "", "/nowhere"); dispatchEvent(new PopStateEvent("popstate"))`);
  await until(async () => (await text("#nothing")) != "");
  out.push(`at /nowhere, in the page: ${await text("#nothing")}`);
  return out;
};
