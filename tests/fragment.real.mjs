// A value handed from one origin's page to another's after `#` (tests/all.sh real_fragment):
// tests/fragment/sender (http://localhost:7144, routes after `#`) leaves for
// tests/fragment/receiver (http://127.0.0.1:7145, `routes=paths`), which takes it as it opens.
// Then everything that could still hold it is looked into: the address, the entries of the
// history, what the page's later requests say, its storage, the service worker's caches, what
// the agent reads, the page as its back end draws it. (tests/all.sh looks into the back end's
// log and data.) `SECRET` is in each value handed over, and in nothing the page shows.
export default async (page) => { try { return await run(page) } catch (e) { return [...(globalThis.got ?? []), String(e)] } };
const SECRET = "c2VjcmV0";
const run = async (page) => {
  const out = (globalThis.got = []);
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "not there"`);
  const address = () => q(`location.href`);
  const until = async (js, ms = 4000) => { for (let i = 0; i < ms / 50; i++) { if (await q(js)) return true; await page.sleep(50); } return false; };
  // The entries of this tab's history, as the browser has them, with whether any holds the value.
  const entries = async () => {
    const h = (await page.send("Page.getNavigationHistory")).result;
    return `${h.entries.length} entries, at ${h.currentIndex + 1}: ${h.entries.map((e) => e.url.replace(/^http:\/\//, "")).join(" | ")}`;
  };
  const holds = (t) => (String(t).includes(SECRET) ? "HOLDS THE VALUE" : "clean");
  const state = async () => `${await address()} | key: ${await text("key")} | taken ${await text("taken")} | route.fragment "${await text("frag")}" | route.url ${await text("url")} | ${await text("at")}`;

  out.push("-- the sender");
  out.push(`  ${await address()} | ${await text("which")}`);
  await page.click("#leave");
  await until(`document.getElementById("which")?.textContent == "The page that receives" && document.getElementById("taken")?.textContent == "1"`);
  out.push("-- the receiver, arrived at by go(…) with the value after #");
  out.push(`  ${await state()}`);
  out.push(`  the history: ${await entries()}`);
  out.push(`  history.length ${await q(`history.length`)}; the first script of the page is the one that takes it: ${await q(`document.scripts[0].textContent.includes("MOTEF") && !document.scripts[0].src`)}`);
  out.push(`  what a later request says of where it came from: ${await q(`fetch("/t/referer").then(r => r.text())`)}`);
  out.push(`  a call's too: ${holds(await q(`fetch("/rpc/echo", {method: "POST", body: "[\\"x\\"]"}).then(r => r.text())`))}`);
  // (The one place it stays: the browser's own record of how the page loaded, which no script
  // can change and a script of the page can read. Nothing of Mote's reads its address.)
  out.push(`  the browser's own timing of this load still has the address it was opened at: ${await q(`performance.getEntriesByType("navigation")[0].name.includes(${JSON.stringify(SECRET)})`)}`);

  out.push("-- back to the sender and forward again: the value does not come twice");
  await q(`history.back()`);
  await until(`document.getElementById("which")?.textContent == "The page that sends"`);
  out.push(`  back: ${await address()}`);
  await q(`history.forward()`);
  await until(`document.getElementById("which")?.textContent == "The page that receives" && document.getElementById("opened")?.textContent == "2"`);
  out.push(`  forward: ${await state()}`);
  out.push(`  the history: ${await entries()}`);
  out.push(`  a reload: ${await (async () => { await page.reload(); await until(`document.getElementById("opened")?.textContent == "3"`); return state(); })()}`);

  out.push("-- one that arrives while the page is open (an address pasted over this one)");
  const before = await q(`history.length`);
  await q(`window.stayed = 1; location.hash = "k4.${SECRET}LWZvdXI"`);
  await until(`document.getElementById("taken")?.textContent == "1" && document.getElementById("key").textContent.endsWith("dXI")`);
  out.push(`  ${await state()}`);
  out.push(`  the page was not loaded again: ${await q(`window.stayed == 1`)}; the history: ${await entries()}`);
  out.push(`  entries more than before: ${(await q(`history.length`)) - before}`);

  out.push("-- what could hold it");
  await page.click("#track");
  await page.click("#break");
  await until(`document.getElementById("heard").textContent != ""`);
  out.push(`  a fault of the page's own, told to its back end: "${(await text("heard")).slice(0, 40)}"`);
  // (Usage is sent every five seconds.)
  await page.sleep(6500);
  out.push(`  localStorage (${await q(`Object.keys(localStorage).length`)} keys): ${holds(await q(`JSON.stringify(Object.entries(localStorage))`))}; sessionStorage (${await q(`Object.keys(sessionStorage).length`)} keys): ${holds(await q(`JSON.stringify(Object.entries(sessionStorage))`))}`);
  out.push(`  the service worker: ${await until(`navigator.serviceWorker.controller != null`) ? "controls the page" : "does not control the page"}; its caches: ${await q(`(async () => {
    let n = 0, found = 0;
    for (const name of await caches.keys()) {
      const c = await caches.open(name);
      for (const req of await c.keys()) {
        n++;
        const body = await (await c.match(req)).text();
        if (req.url.includes(${JSON.stringify(SECRET)}) || body.includes(${JSON.stringify(SECRET)})) found++;
      }
    }
    return n + " kept, " + (found ? "HOLDS THE VALUE" : "clean");
  })()`)}`);
  out.push(`  IndexedDB: ${await q(`(async () => {
    let n = 0, found = 0;
    for (const d of await indexedDB.databases()) {
      const db = await new Promise((ok, no) => { const r = indexedDB.open(d.name); r.onsuccess = () => ok(r.result); r.onerror = no; });
      for (const s of db.objectStoreNames) {
        const all = await new Promise((ok) => { const r = db.transaction(s).objectStore(s).getAll(); r.onsuccess = () => ok(r.result); r.onerror = () => ok([]); });
        n += all.length;
        if (JSON.stringify(all).includes(${JSON.stringify(SECRET)})) found++;
      }
      db.close();
    }
    return n + " values, " + (found ? "HOLDS THE VALUE" : "clean");
  })()`)}`);
  out.push(`  what the agent reads of the page (mote.read()): ${holds(await q(`mote.read()`))}; the agent's block: ${holds(await q(`document.getElementById("mote-agent")?.textContent ?? ""`))}`);
  out.push(`  the page as its back end draws it: ${await q(`fetch("/in").then(r => r.text()).then(t => (t.includes("id=mote-ahead") ? "drawn" : "not drawn") + ", " + (t.includes(${JSON.stringify(SECRET)}) ? "HOLDS THE VALUE" : "clean"))`)}`);
  out.push(`  the page's own text and attributes: ${holds(await q(`document.documentElement.outerHTML`))}`);

  out.push("-- route.fragment and route.setFragment");
  const length = await q(`history.length`);
  await page.click("#set");
  out.push(`  set: ${await state()} | entries more: ${(await q(`history.length`)) - length} | scrolled ${await q(`Math.round(scrollY)`)}`);
  await page.click("#clear");
  out.push(`  cleared: ${await state()} | entries more: ${(await q(`history.length`)) - length}`);
  await page.click("#anchor");
  await page.sleep(300);
  out.push(`  a link to #plans in the page: ${await state()} | entries more: ${(await q(`history.length`)) - length} | plans in view ${await q(`(r => r.top >= 0 && r.top < innerHeight)(document.getElementById("plans").getBoundingClientRect())`)}`);
  await q(`history.back()`);
  await page.sleep(300);
  out.push(`  back: ${await state()}`);
  await page.click("#about");
  await page.sleep(200);
  out.push(`  a route's link: ${await state()}`);

  out.push("-- leaving a page whose routes are paths, with something after #");
  await page.click("#on");
  await until(`document.getElementById("which")?.textContent == "The page that sends"`);
  out.push(`  ${await address()} | ${await text("at")}`);
  out.push("-- a link with the value after #");
  await page.click("#link");
  await until(`document.getElementById("which")?.textContent == "The page that receives" && document.getElementById("taken")?.textContent == "1"`);
  out.push(`  ${await state()}`);
  out.push(`  the history: ${holds(await entries())}`);
  return out;
};
