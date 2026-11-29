// Calls to a back end on this machine while the browser says there is no network
// (tests/loopback). `onLine` is made false before the page loads, as Chromium has it in a
// container with `--network none`; then the line is cut and put back for real.
//   LOOPBACK_OTHER=http://shop.test:<port>/ node tests/real.mjs http://localhost:<port>/ tests/loopback.real.mjs
const NEVER = `Object.defineProperty(Navigator.prototype, "onLine", {get: () => false, configurable: true})`;

export default async (page) => {
  const out = [];
  const tell = (p) => {
    const text = (id) => p.eval(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
    const until = async (id, test, ms = 6000) => {
      for (let i = 0; i < ms / 25 && !test(await text(id)); i++) await p.sleep(25);
      return text(id);
    };
    return { text, until, press: (id) => p.click("#" + id) };
  };
  const settled = (s) => s != "" && !s.includes("pending");

  out.push("-- the browser says there is no network, before the page loads; the page is this machine's own");
  const script = await page.send("Page.addScriptToEvaluateOnNewDocument", { source: NEVER });
  await page.reload();
  let t = tell(page);
  await t.until("online", (s) => s.startsWith("online"));
  out.push(`onLine ${await page.eval("navigator.onLine")}; ${await t.text("online")}`);
  await t.press("join");
  out.push(`signed up: ${await t.until("said", (s) => s != "")}${await t.text("failed")}`);
  await t.press("one");
  out.push(`a write, and the live value that holds it: ${await t.until("notes", settled)}${await t.text("failed")}`);
  await t.press("greet");
  out.push(`a call: ${await t.until("said", (s) => s.startsWith("hello"))}; ${await t.text("online")}`);
  await t.press("send");
  out.push(`an upload: ${await t.until("kept", (s) => s != "")}${await t.text("failed")}`);

  out.push("-- another host: untried, as ever");
  const far = await page.another("about:blank");
  let asked = 0;
  await far.send("Page.enable");
  await far.send("Network.enable");
  await far.send("Page.addScriptToEvaluateOnNewDocument", { source: NEVER });
  await far.send("Page.navigate", { url: process.env.LOOPBACK_OTHER });
  t = tell(far);
  await t.until("online", (s) => s.startsWith("online"));
  await t.press("greet");
  out.push(`${await far.eval("location.hostname")}: ${await t.until("said", (s) => s.includes(","))}; ${await t.text("online")}`);
  asked = far.events.filter((e) => e.method == "Network.requestWillBeSent" && e.params.request.url.endsWith("/rpc/hello")).length;
  out.push(`requests it made for the call: ${asked}`);

  out.push("-- the line cut, and put back (onLine the browser's own again)");
  await page.send("Page.removeScriptToEvaluateOnNewDocument", { identifier: script.result.identifier });
  await page.reload();
  t = tell(page);
  await t.until("notes", settled);
  await page.send("Network.enable");
  const cut = (offline) => page.send("Network.emulateNetworkConditions", { offline, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await cut(true);
  await page.sleep(200);
  await t.press("greet");
  out.push(`cut: ${await t.until("said", (s) => s.includes(","))}; ${await t.until("online", (s) => s.endsWith("false"))}`);
  await t.press("two");
  await page.sleep(300);
  out.push(`a write meanwhile: ${await page.eval("[...document.querySelectorAll('.note')].map(n => n.textContent).join(' | ')")}`);
  await cut(false);
  await t.press("greet");
  out.push(`back: ${await t.until("said", (s) => s.startsWith("hello"))}; ${await t.until("online", (s) => s.endsWith("true"))}`);
  await t.until("notes", settled);
  out.push(`the write went: ${await page.eval("[...document.querySelectorAll('.note')].map(n => n.textContent).join(' | ')")}${await t.text("failed")}`);
  return out;
};
