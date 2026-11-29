// The page of tests/e2c_live/app.mote, in a browser, two ways (E2_MODE): `on` (usage over the
// open line, the line's life as who is here, autocapture) and `off` (no usage: no line at all).
export default async (page) => {
  const out = [];
  const mode = process.env.E2_MODE;
  const url = process.env.E2_URL;
  const sleep = (ms) => page.sleep(ms);
  const q = (p, js) => p.eval(js);
  const rpc = async (p, fn, args = []) =>
    (await q(p, `fetch('/rpc/${fn}',{method:'POST',body:${JSON.stringify(JSON.stringify(args))}}).then(r=>r.json())`)).v;
  // Every line a page opens is kept where the run can reach it (to cut one, as a network would).
  const keep = async (p) => {
    await p.send("Network.enable");
    await p.send("Page.addScriptToEvaluateOnNewDocument", {
      source: `self.__socks=[];const W=WebSocket;self.WebSocket=function(u,x){const s=new W(u,x);self.__socks.push(s);return s};self.WebSocket.prototype=W.prototype;Object.assign(self.WebSocket,{OPEN:1,CLOSED:3})`,
    });
    await p.reload();
    await sleep(400);
  };
  const lines = (p) => p.events.filter((e) => e.method === "Network.webSocketCreated" && e.params.url.endsWith("/live")).length;
  const posts = (p) => p.events.filter((e) => e.method === "Network.requestWillBeSent" && e.params.request.url.includes("/rpc/usage.send")).length;
  const until = async (p, js) => {
    for (let i = 0; i < 80 && !(await q(p, js)); i++) await sleep(50);
  };
  // What the page saw has gone over the line (every three seconds) and been handed over.
  const settle = () => sleep(3600);

  if (mode === "off") {
    out.push("-- no usage: the page opens no line, and has no way to");
    await keep(page);
    await page.click("#bump");
    await sleep(500);
    out.push("lines opened: " + lines(page) + "; posts to the usage door: " + posts(page));
    out.push("the page names /live: " + (await q(page, `[...document.scripts].some(s => s.textContent.includes('/live'))`)));
    return out;
  }

  out.push("-- usage=on autocapture=on: what the page saw goes over the open line");
  await keep(page);
  await until(page, `self.__socks.length > 0 && self.__socks.at(-1).readyState == 1`);
  out.push("lines opened: " + lines(page));
  // (A screen shown with the line open. The first load's was handed to the browser to send as the run reloaded it.)
  await q(page, `location.hash = "/job/7"`);
  await sleep(200);
  await q(page, `location.hash = "/"`);
  await sleep(200);
  // (A press that changes nothing, given a second and a half with nothing else going on.)
  await page.click("#nothing");
  await sleep(1700);
  await page.click("#bump");
  await page.click("#name");
  await page.type("ada");
  await page.click("#count");
  await page.click("#hidden");
  // (Three presses on the same spot, inside a second: a rage click.)
  for (let i = 0; i < 3; i++) await page.click("#count");
  await sleep(1700);
  await settle();
  out.push("posts to the usage door meanwhile: " + posts(page));
  out.push("screen: " + JSON.stringify((await rpc(page, "kept", ["screen"])).filter((s) => s.startsWith("/job"))));
  for (const kind of ["action", "click", "change", "rage", "dead"]) out.push(`${kind}: ${JSON.stringify(await rpc(page, "kept", [kind]))}`);
  let now = await rpc(page, "hereNow");
  out.push(`here now: ${now.people} people, ${now.tabs} tabs, ${now.looking} looking, exact ${now.exact}`);

  out.push("-- a second tab of the same browser: one person, two tabs");
  const second = await page.tab(url);
  await keep(second);
  await q(second, `location.hash = "/job/7"`);
  await sleep(300);
  await settle();
  now = await rpc(page, "hereNow");
  out.push(`here now: ${now.people} people, ${now.tabs} tabs; on ${JSON.stringify(now.pages.map((p) => p.page + " " + p.people))}`);
  out.push("tabs: " + JSON.stringify(await rpc(page, "tabs")));

  out.push("-- the second tab's line drops and opens again: the same tab, not a new one");
  await q(second, `self.__socks.at(-1).close()`);
  await sleep(300);
  await until(second, `self.__socks.at(-1).readyState == 1`);
  out.push("lines the second tab has opened: " + lines(second));
  await sleep(2000);
  await settle();
  out.push("tabs: " + JSON.stringify(await rpc(page, "tabs")) + "; " + JSON.stringify(await rpc(page, "people")));

  out.push("-- the first tab's line is cut, and stays cut: what it saw is posted instead");
  const before = posts(page);
  await q(page, `self.__motews = "ws://127.0.0.1:9/"; self.__socks.at(-1).close()`);
  await sleep(300);
  await page.click("#bump");
  await sleep(3500);
  out.push("posts to the usage door since: " + (posts(page) - before));
  await sleep(500);
  out.push("action: " + JSON.stringify(await rpc(page, "kept", ["action"])));

  out.push("-- the second tab is closed: gone, once its line has stayed closed");
  await second.close();
  await sleep(2200);
  await settle();
  out.push("tabs: " + JSON.stringify(await rpc(page, "tabs")));
  now = await rpc(page, "hereNow");
  out.push(`here now: ${now.people} people, ${now.tabs} tabs, exact ${now.exact} (the first tab's line is still cut)`);

  out.push("-- a browser that asks not to be tracked: no line for usage, nothing sent");
  const dnt = await page.another("about:blank");
  await dnt.send("Page.addScriptToEvaluateOnNewDocument", { source: `Object.defineProperty(Navigator.prototype, "globalPrivacyControl", {get: () => true})` });
  await dnt.send("Page.navigate", { url });
  await keep(dnt);
  await dnt.click("#bump");
  await sleep(500);
  await settle();
  out.push("lines opened: " + lines(dnt) + "; posts: " + posts(dnt));
  out.push("people with a tab, as kept: " + JSON.stringify(await rpc(page, "people")));
  return out;
};
