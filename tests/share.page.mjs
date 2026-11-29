// tests/share/app.mote in a browser, opened at a route's own path (as a shared
// link is): the route shows, the tab follows the routes, and `share()` hands the
// share sheet the page (its route's title, description and own address), or,
// with no share sheet, copies the link and says so.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const settle = async (js, want) => {
    for (let i = 0; i < 60 && (await q(js)) != want; i++) await page.sleep(50);
    return q(js);
  };
  const where = () => q(`document.querySelector('#where')?.textContent`);
  const head = () => q(`document.title + " | " + (document.querySelector('meta[name=description]')?.content ?? "no description")`);
  // (What the share numbered `k` gave.)
  let k = 0;
  const how = async (want) => {
    k += 1;
    return settle(`document.querySelector('#how').textContent`, `${k} ${want}`);
  };
  const toast = () => q(`[...document.querySelectorAll('[popover] *')].map(e => e.childElementCount ? '' : e.textContent).filter(Boolean).join(' / ')`);
  // A share sheet that keeps what it is handed, and is pressed as the test says.
  const sheet = (answer) =>
    q(`(()=>{window.handed=[];Object.defineProperty(navigator,"share",{configurable:true,value:async d=>{window.handed.push(d);${answer}}});Object.defineProperty(navigator,"canShare",{configurable:true,value:()=>true});return 1})()`);

  out.push("-- opened at /pricing, as a shared link is");
  out.push(`the route: ${await where()}; the address now: ${(await q("location.pathname + location.hash"))}`);
  out.push(`the tab and the description: ${await head()}`);
  out.push(`what it names beside itself is found: ${await q(`fetch(document.querySelector('link[rel=manifest]').href).then(r => r.status)`)}`);

  out.push("-- share(), with a share sheet");
  await sheet("");
  await page.click("#share");
  out.push(`gives: ${await how("shared")}; handed: ${JSON.stringify(await q("window.handed[0]"))}`);
  await page.click("#home");
  await settle(`document.querySelector('#where').textContent`, "Home");
  out.push(`home: the tab and the description are the app's again: ${await head()}`);
  await page.click("#share");
  await how("shared");
  out.push(`home shares its address as it stands: ${JSON.stringify(await q("window.handed[1]"))}`);
  await page.click("#mars");
  await settle(`document.querySelector('#where').textContent`, "Planet mars");
  out.push(`/planet/mars: ${await head()}`);
  await page.click("#share");
  await how("shared");
  out.push(`shared by its own path: ${await q("window.handed[2].url")}`);
  await page.click("#table");
  await how("shared");
  out.push(`share({title, text, url}): ${JSON.stringify(await q("window.handed[3]"))}`);

  out.push("-- cancelled is not a failure");
  await sheet(`throw new DOMException("Share canceled", "AbortError")`);
  await page.click("#share");
  out.push(`gives: ${await how("cancelled")}; logged: ${page.events.filter((e) => e.method == "Runtime.exceptionThrown").length}`);

  out.push("-- no share sheet: the link is copied, and a toast says so");
  await q(`(()=>{Object.defineProperty(navigator,"share",{configurable:true,value:undefined});window.copied=[];Object.defineProperty(navigator,"clipboard",{configurable:true,value:{writeText:async t=>{window.copied.push(t)}}});return 1})()`);
  await page.click("#share");
  out.push(`gives: ${await how("copied")}; copied: ${JSON.stringify(await q("window.copied"))}`);
  out.push(`the toast: ${await settle(`[...document.querySelectorAll('[popover] *')].some(e => e.textContent.includes('Link copied'))`, true) && (await toast())}`);
  out.push("-- a share sheet that refuses (no press to share from): copied the same");
  await sheet(`throw new DOMException("Must be handling a user gesture", "NotAllowedError")`);
  await q(`window.copied=[]`);
  await page.click("#share");
  out.push(`gives: ${await how("copied")}; copied: ${JSON.stringify(await q("window.copied"))}`);
  out.push("-- and with no clipboard either, the toast holds the link");
  await q(`(()=>{Object.defineProperty(navigator,"share",{configurable:true,value:undefined});Object.defineProperty(navigator,"clipboard",{configurable:true,value:undefined});return 1})()`);
  await page.click("#share");
  out.push(`gives: ${await how("shown")}; the toast: ${await settle(`[...document.querySelectorAll('[popover] *')].some(e => e.textContent.includes('Copy this link'))`, true)}`);
  out.push(`nothing went wrong in the page: ${page.events.filter((e) => e.method == "Runtime.exceptionThrown" || (e.method == "Runtime.consoleAPICalled" && e.params.type == "error")).length} errors`);
  return out;
};
