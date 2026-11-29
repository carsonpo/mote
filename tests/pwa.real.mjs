// A built app served over HTTP: it must be installable, and open with the
// server gone. MOTE_SERVER_PID is the server to stop.
export default async (page) => {
  const out = [];
  await page.eval(`navigator.serviceWorker.ready.then(()=>1)`);
  await page.sleep(300);
  out.push("controlled: " + (await page.eval(`!!navigator.serviceWorker.controller`)));
  out.push("cached: " + (await page.eval(
    `caches.keys().then(async ks=>(await Promise.all(ks.map(async k=>(await (await caches.open(k)).keys()).map(r=>new URL(r.url).pathname)))).flat().sort().join(" "))`)));
  const m = await page.send("Page.getAppManifest");
  out.push("manifest errors: " + JSON.stringify(m.result.errors));
  const inst = await page.send("Page.getInstallabilityErrors");
  out.push("installability errors: " + JSON.stringify(inst.result.installabilityErrors.map((e) => e.errorId)));
  await page.click("input[placeholder]");
  await page.type("Offline works");
  await page.key("Enter");
  process.kill(Number(process.env.MOTE_SERVER_PID));
  await page.sleep(200);
  await page.reload();
  out.push("after the server stopped: " + (await page.eval(`document.body.innerText.replace(/\\s+/g," ").trim()`)));
  out.push("icon still loads: " + (await page.eval(`fetch("icon-192.png").then(r=>r.ok)`)));
  return out;
};
