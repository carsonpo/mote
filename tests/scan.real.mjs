// `scan`, `camera` and `cam` on tests/scan/app.mote. Each fixture is read
// twice: by Mote's own reader, and by the browser's BarcodeDetector, which
// shares no code with it. Then the browser is given a pretend camera that
// shows a barcode, and the page scans it live.
import { readFileSync } from "node:fs";

const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;
const setField = (id, v) =>
  `(()=>{const e=document.querySelector('#${id}');e.value=${JSON.stringify(String(v))};e.dispatchEvent(new Event('input',{bubbles:true}))})()`;

export default async (page) => {
  const out = [];
  const wait = async (js, tries = 100) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  const list = readFileSync(new URL("./fixtures/scan/expect.txt", import.meta.url), "utf8").trim().split("\n").map((l) => l.split("\t"));
  let n = 0;
  for (const [file, kind, want] of list) {
    await page.eval(setField("file", file));
    await page.click("#read");
    n++;
    await wait(`(${text("#done")})=="${n}"||!!document.querySelector('#read-error')`);
    const [ours, theirs] = [await page.eval(text("#ours")), await page.eval(text("#theirs"))];
    const right = `${kind} ${want}`;
    const short = want.length > 24 ? want.slice(0, 21) + "…" : want;
    // The browser's reader calls a UPC-A in EAN-13 clothing what it likes; the digits are what matter.
    const agree = theirs == right || theirs.replace(/^\S+ 0?/, "") == want.replace(/^0/, "");
    out.push(`${file}: ${kind} ${short}: ours ${ours == right}, the browser's ${agree}` + (ours == right && agree ? "" : ` (ours "${ours}", the browser's "${theirs}")`));
  }

  // A notification: refused, the page is told; allowed, it is shown through the service worker.
  await page.send("Browser.grantPermissions", { permissions: [], origin: "http://localhost:4881" });
  await page.send("Browser.setPermission", { permission: { name: "notifications" }, setting: "denied", origin: "http://localhost:4881" });
  await page.click("#tell");
  await wait(`(${text("#noted")})!=""||!!document.querySelector('#tell-error')`, 60);
  out.push("notifications refused: " + (await page.eval(text("#noted"))));
  await page.send("Browser.setPermission", { permission: { name: "notifications" }, setting: "granted", origin: "http://localhost:4881" });
  await page.click("#tell");
  await wait(`(${text("#noted")})=="shown"||!!document.querySelector('#tell-error')`, 60);
  out.push("allowed: " + (await page.eval(text("#noted"))) + (await page.eval(`document.querySelector('#tell-error')?.textContent ?? ""`)) + "; the service worker holds: " + (await page.eval(`(async()=>{const r=await navigator.serviceWorker.getRegistration();return r?(await r.getNotifications()).map(n=>n.title+": "+n.body).join(" | "):"(no service worker)"})()`)));

  // The camera: a pretend one that shows an EAN-13.
  await page.click("#live");
  if (!(await wait(`document.querySelector('#cam')?.readyState>=2`, 60))) {
    out.push("the camera: this browser takes one but shows no frames from it, so the rest is not tried");
    return out;
  }
  await wait(`(${text("#seen")})!=""`, 120);
  out.push("the camera, shown a barcode, hands it over: " + (await page.eval(text("#seen"))) + " " + (await page.eval(text("#cam-error"))));
  await page.click("#snap");
  await wait(`(${text("#shot")})!=""||!!document.querySelector('#snap-error')`, 60);
  out.push("cam.shot is the frame, and holds the code: " + (await page.eval(text("#shot"))) + (await page.eval(`document.querySelector('#snap-error')?.textContent ?? ""`)));
  await page.click("#live");
  await page.sleep(200);
  out.push("turned off: the element is gone " + !(await page.eval(`!!document.querySelector('#cam')`)) + ", and a shot now fails:");
  await page.eval(`document.querySelector('#shot').textContent`);
  await page.click("#snap");
  await wait(`!!document.querySelector('#snap-error')`, 40);
  out.push("  " + (await page.eval(text("#snap-error"))));
  return out;
};
