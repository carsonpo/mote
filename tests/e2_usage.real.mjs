// The page of tests/e2_usage/app.mote, in a browser, three ways (E2_MODE): `on`
// (usage=on: what is gathered, what the panel prints, what a page cannot do, how the
// panel stands in light, dark and at a phone's width), `signed` (usage="signed in")
// and `off` (no usage: nothing on the wire, nothing kept).
export default async (page) => {
  const out = [];
  const mode = process.env.E2_MODE;
  const sleep = (ms) => page.sleep(ms);
  const q = (p, js) => p.eval(js);
  const text = (p, sel) => q(p, `document.querySelector(${JSON.stringify(sel)})?.textContent ?? "none"`);
  const rpc = (p, fn, args = []) =>
    q(p, `fetch('/rpc/${fn}',{method:'POST',body:${JSON.stringify(JSON.stringify(args))}}).then(async r=>({status:r.status,...await r.json()}))`);
  const go = async (p, path) => {
    await q(p, `location.hash = ${JSON.stringify(path)}`);
    await sleep(120);
  };
  // What the page has gathered goes now, as when it is hidden; then the back end's next handing over.
  const flush = async (p) => {
    await q(p, `dispatchEvent(new Event("pagehide"))`);
    await sleep(700);
  };
  // The requests a page made to the usage door.
  const watch = async (p) => {
    await p.send("Network.enable");
    return () => p.events.filter((e) => e.method === "Network.requestWillBeSent" && e.params.request.url.includes("usage")).length;
  };
  const until = async (p, js) => {
    for (let i = 0; i < 80 && !(await q(p, js)); i++) await sleep(50);
  };
  const tile = (p, label) => text(p, `[data-usage-value=${JSON.stringify(label)}]`);
  const rows = (p, section) =>
    q(p, `[...document.querySelectorAll('[data-usage-section=${JSON.stringify(section)}] [data-usage-row]')].map(r => r.dataset.usageRow + " " + r.querySelector('[data-usage-count]').textContent + (r.querySelector('[data-usage-failed]') ? " (" + r.querySelector('[data-usage-failed]').textContent + ")" : ""))`);
  // The admin's panel, read after everything the page has gathered has been handed over:
  // the page is opened again there, so what it prints is asked for afresh.
  const panel = async (p) => {
    await go(p, "/admin");
    await flush(p);
    await p.reload();
    await until(p, `document.querySelectorAll('[data-usage-section] [data-usage-row]').length > 0 || document.querySelector('[data-usage-problem]')`);
    await sleep(300);
  };
  const sent = await watch(page);

  if (mode === "off") {
    out.push("-- no usage said: the extension is taken, and nothing is gathered");
    await page.click("#join-admin");
    await until(page, `document.querySelector('#who').textContent != 'nobody'`);
    await page.click("#look");
    await page.click("#checkout");
    await go(page, "/job/7");
    await flush(page);
    out.push("requests to the usage door: " + sent());
    out.push("the door itself: " + JSON.stringify(await rpc(page, "usage.send", [{ s: "0".repeat(32), u: "1".repeat(32), e: [{ k: "track", n: "sneaked" }] }])));
    await sleep(500);
    out.push("rows kept (events, counts, people seen): " + JSON.stringify((await rpc(page, "kept")).v));
    await panel(page);
    out.push("the panel, for the admin: active today " + (await tile(page, "Active today")) + "; screens " + JSON.stringify(await rows(page, "Screens")));
    return out;
  }

  if (mode === "signed") {
    out.push("-- usage=\"signed in\": someone signed out is not counted");
    await page.click("#look");
    await page.click("#checkout");
    await go(page, "/job/7");
    await go(page, "/");
    await flush(page);
    out.push("requests to the usage door while signed out: " + sent() + " (the back end said nobody is counted; the page then holds off for a minute)");
    await page.click("#look");
    await flush(page);
    out.push("and after that, with more done: " + sent());
    out.push("a visitor's id was made: " + (await q(page, `document.cookie.includes("mote_visitor")`)));
    const other = await page.another(process.env.E2_URL);
    await other.click("#join-admin");
    await until(other, `document.querySelector('#who').textContent != 'nobody'`);
    await other.click("#look");
    await other.click("#checkout");
    await flush(other);
    out.push("rows kept, after the admin signed up and did the same: " + JSON.stringify((await rpc(other, "kept")).v));
    await panel(other);
    out.push("the panel: active today " + (await tile(other, "Active today")) + "; actions " + JSON.stringify(await rows(other, "Actions")));
    out.push("  calls are the back end's to count, whoever made them: " + JSON.stringify((await rows(other, "Calls to the back end")).filter((r) => r.startsWith("quote"))));
    return out;
  }

  out.push("-- usage=on: someone signed out, then signed up as the admin");
  await page.click("#look");
  await page.click("#look");
  await page.click("#missing");
  await until(page, `document.querySelector('#said').textContent.includes('no such thing')`);
  out.push("the page says of the action that failed: " + (await text(page, "#said")));
  await go(page, "/job/7");
  await go(page, "/job/8");
  await go(page, "/");
  await flush(page);
  await page.click("#join-admin");
  await until(page, `document.querySelector('#who').textContent != 'nobody'`);
  await page.click("#checkout");
  await page.click("#checkout");
  await page.click("#free");
  await page.click("#checkout");
  await page.click("#leave");
  await until(page, `document.querySelector('#who').textContent == 'nobody'`);
  await page.click("#enter-admin");
  await until(page, `document.querySelector('#who').textContent != 'nobody'`);
  await flush(page);
  out.push("requests to the usage door so far: " + sent());

  out.push("-- a second browser, signed out");
  const other = await page.another(process.env.E2_URL);
  await other.click("#look");
  await go(other, "/job/3");
  await flush(other);

  out.push("-- what a page cannot do");
  const refused = async (label, r) => out.push(`${label}: ${r.status} ${r.e ?? JSON.stringify(r.v)}${r.k ? " (" + r.k + ")" : ""}`);
  await refused("signed out, the extension's fn", await rpc(other, "usageTop", ["screen", 7, 10]));
  await refused("signed out, people", await rpc(other, "usagePeople", [7]));
  await refused("signed out, a funnel", await rpc(other, "usageFunnel", [["signup"], 7, 24]));
  await refused("the model's own door, find", await rpc(other, "UsageRaw.find", [{}]));
  await refused("the model's own door, add", await rpc(other, "UsageCount.add", [{ slug: "x", day: "x", kind: "x", name: "x" }]));
  await refused("the model's own door, del", await rpc(other, "UsageSeen.del", [{}]));
  await other.click("#home");
  await other.click("#join-bea");
  await until(other, `document.querySelector('#who').textContent != 'nobody'`);
  await refused("signed in as someone who is not the admin", await rpc(other, "usageTop", ["screen", 7, 10]));
  await refused("  and the run's own fn", await rpc(other, "whoDid", ["checkout"]));
  await go(other, "/admin");
  await until(other, `document.querySelector('[data-usage-problem]')`);
  out.push("the panel, for her: " + JSON.stringify(await q(other, `[...new Set([...document.querySelectorAll('[data-usage-problem]')].map(e => e.textContent))]`)) + "; numbers shown: " + JSON.stringify(await q(other, `[...document.querySelectorAll('[data-usage-row]')].length`)));
  await go(other, "/");
  await flush(other);
  // Said to be the admin's, in every way a page could say it; and what only the back end says.
  const adminId = (await rpc(page, "auth.me")).v.id;
  const forged = { s: "ab".repeat(16), u: "cd".repeat(16), user: adminId, e: [
    { k: "track", n: "forged", user: adminId, anon: adminId, u: adminId, p: { plan: "pro" } },
    { k: "call", n: "quote", o: false }, { k: "signup", n: "signup" }, { k: "signin", n: "signin" }, { k: "job", n: "tidy" },
    { k: "track", n: "<script>alert(1)</script>" }, { k: "track", n: "x".repeat(300) }, { k: "screen", n: "/job/7?token=secret" },
    { k: "track", n: "odd", p: { "<b>": 1, fine: "y".repeat(999), deep: { a: 1 }, list: [1, 2], n: 1e999 } },
    { k: "action", n: "look", m: -5, o: "yes", f: "<img>", a: 9e15 }, null, 7, "x",
  ] };
  await refused("a batch that says it is the admin's, with what a page may not say", await rpc(other, "usage.send", [forged]));
  await refused("a batch that is not one", await rpc(other, "usage.send", ["nonsense"]));
  await refused("  nor this", await rpc(other, "usage.send", [{ s: 1, u: 2, e: "x" }]));
  // A flood: 40 requests of 250 events each, from one visitor signed out.
  const flood = { s: "ef".repeat(16), u: "12".repeat(16), e: Array.from({ length: 250 }, () => ({ k: "track", n: "flood" })) };
  await q(other, `fetch('/rpc/auth.signOut',{method:'POST',body:'[]'})`);
  const answers = await q(other, `Promise.all(Array.from({length: 40}, () => fetch('/rpc/usage.send',{method:'POST',body:${JSON.stringify(JSON.stringify([flood]))}}).then(r => r.status))).then(all => [...new Set(all)])`);
  out.push("a flood of 10000 events in 40 requests is answered: " + JSON.stringify(answers));
  await sleep(900);

  out.push("-- a browser that asks not to be tracked");
  const quiet = await page.another("about:blank");
  await quiet.send("Page.addScriptToEvaluateOnNewDocument", { source: "Object.defineProperty(navigator, 'globalPrivacyControl', {get: () => true})" });
  const quietSent = await watch(quiet);
  await quiet.send("Page.navigate", { url: process.env.E2_URL });
  await sleep(400);
  await quiet.click("#look");
  await quiet.click("#checkout");
  await go(quiet, "/job/5");
  await flush(quiet);
  out.push("requests to the usage door: " + quietSent() + "; a visitor's id was made: " + (await q(quiet, `document.cookie.includes("mote_visitor")`)));
  // (Its requests say so too, as such a browser's do: the back end counts what it does for nobody.)
  await quiet.send("Network.setExtraHTTPHeaders", { headers: { "Sec-GPC": "1" } });
  await go(quiet, "/");
  await quiet.click("#join-cy");
  await until(quiet, `document.querySelector('#who').textContent != 'nobody'`);
  await quiet.click("#look");
  await sleep(400);
  out.push("it signs up as cy and asks for a quote: requests to the usage door " + quietSent() + "; who the sign-ups are kept as: " + JSON.stringify((await rpc(page, "whoDid", ["signup"])).v));

  out.push("-- the admin's panel");
  await panel(page);
  out.push("active today: " + (await tile(page, "Active today")) + " (the admin, with what the same browser did before signing up; bea, with what the second browser did before she signed up in it; the two visitors the hostile batches made up)");
  out.push("this week: " + (await tile(page, "This week")) + "; this month: " + (await tile(page, "This month")));
  out.push("screens: " + JSON.stringify(await rows(page, "Screens")));
  out.push("actions: " + JSON.stringify(await rows(page, "Actions")));
  out.push("calls: " + JSON.stringify((await rows(page, "Calls to the back end")).filter((r) => /^(quote|whoDid)/.test(r))));
  out.push("tracked: " + JSON.stringify(await rows(page, "Tracked events")));
  out.push("checkout by plan: " + JSON.stringify(await q(page, `[...document.querySelectorAll('[data-usage-section="checkout"] [data-usage-tile]')].map(t => t.dataset.usageTile + " = " + t.querySelector('[data-usage-value]').textContent)`)));
  out.push("  its chart's numbers, today: " + JSON.stringify(await q(page, `[...[...document.querySelectorAll('[data-usage-section="checkout"] [data-chart-table] tbody tr')].at(-1).children].slice(1).map(td => td.textContent)`)));
  out.push("funnel: " + JSON.stringify(await q(page, `[...document.querySelectorAll('[data-usage-step]')].map(s => s.dataset.usageStep + " " + s.querySelector('[data-usage-count]').textContent)`)));
  out.push("sign-ups and sign-ins, as the back end counted them: " + JSON.stringify([(await rpc(page, "usageTop", ["signup", 7, 5])).v.map((r) => r.count), (await rpc(page, "usageTop", ["signin", 7, 5])).v.map((r) => r.count)]));
  out.push("who the forged event is kept as: " + JSON.stringify((await rpc(page, "whoDid", ["forged"])).v));
  out.push("who a checkout is kept as: " + JSON.stringify([...new Set((await rpc(page, "whoDid", ["checkout"])).v)]));
  out.push("names a page made up that were kept: " + JSON.stringify((await rpc(page, "usageTop", ["track", 7, 50])).v.map((r) => r.name).filter((n) => !["checkout", "flood", "forged", "odd"].includes(n))));
  out.push("what was kept of the odd properties: " + JSON.stringify((await rpc(page, "usageBreakdown", ["odd", "fine", 7])).v.values.map((v) => v.value.length + " letters")) + "; of the others: " + JSON.stringify(await Promise.all(["<b>", "deep", "list", "n"].map(async (p) => (await rpc(page, "usageBreakdown", ["odd", p, 7])).v.values.length))));
  out.push("the flood, counted: " + JSON.stringify((await rpc(page, "usageTop", ["track", 7, 50])).v.filter((r) => r.name == "flood").map((r) => r.count)));

  out.push("-- a model's write from the page, which shows at once");
  await go(page, "/");
  await page.click("#wish");
  await other.click("#wish");
  await sleep(500);
  out.push("the admin's wish is kept, and the one from nobody signed in is not: " + JSON.stringify((await rpc(page, "Wish.count", [{}])).v));

  out.push("-- the usage door, asked as a page of another site would, and twice under one id");
  const batch = JSON.stringify([{ s: "ab".repeat(16), u: "cd".repeat(16), e: [{ k: "track", n: "twice" }] }]);
  const post = (headers) => fetch(process.env.E2_URL + "rpc/usage.send", { method: "POST", headers, body: batch }).then(async (r) => `${r.status} ${JSON.stringify(await r.json())}`);
  out.push("with another site's Origin, and no cookie: " + (await post({ origin: "https://elsewhere.example" })));
  out.push("with no Origin, under an id, twice: " + (await post({ "x-mote-call": "usage-under-one-id-1" })) + ", " + (await post({ "x-mote-call": "usage-under-one-id-1" })) + " (each is taken: no answer of this door is remembered)");

  out.push("-- acting as someone: nothing done meanwhile is counted");
  const before = sent();
  out.push("the admin looks as bea: " + JSON.stringify((await rpc(page, "lookAs", ["bea@shop.test"])).v));
  await page.reload();
  await until(page, `document.querySelector('[data-mote-acting]')`);
  out.push("the page says so: " + (await q(page, `document.querySelector('[data-mote-acting]')?.firstChild.textContent ?? "no banner"`)));
  await page.click("#checkout");
  await page.click("#look");
  await page.click("#stamp");
  await sleep(300);
  await flush(page);
  out.push("requests the page made to the usage door while acting: " + (sent() - before));
  // (Sent all the same, as a page that did not know better would: the session says who it is.)
  out.push("a batch sent anyway, on that session: " + JSON.stringify((await rpc(page, "usage.send", [{ s: "78".repeat(16), u: "9a".repeat(16), e: [{ k: "track", n: "sneaked" }] }])).v));
  await rpc(page, "auth.asEnd");
  // (The admin again, and back at the panel: what was gathered meanwhile has been handed over.)
  await panel(page);

  const callsOf = async (name) => (await rpc(page, "usageTop", ["call", 7, 50])).v.filter((r) => r.name == name).map((r) => `${r.count}${r.failed ? `, ${r.failed} failed` : ""}`);
  out.push("Wish.add, as the back end counted it (two presses, one refused): " + JSON.stringify(await callsOf("Wish.add")));
  out.push("the call that began the acting is the admin's: " + JSON.stringify(await callsOf("lookAs")) + "; what was done while acting (the call stamp, the tracked stamped and sneaked, a checkout more than the three before): " + JSON.stringify([await callsOf("stamp"), (await rpc(page, "usageTop", ["track", 7, 50])).v.filter((r) => ["stamped", "sneaked"].includes(r.name)).map((r) => r.name), (await rpc(page, "usageTop", ["track", 7, 50])).v.filter((r) => r.name == "checkout").map((r) => r.count)]));
  out.push("the batch sent twice under one id is counted twice: " + JSON.stringify((await rpc(page, "usageTop", ["track", 7, 50])).v.filter((r) => r.name == "twice").map((r) => r.count)));

  out.push("-- the panel as a page: light, dark, a phone's width");
  const look = async (label) => {
    await sleep(250);
    const m = await q(page, `(() => {
      const plots = [...document.querySelectorAll('[data-chart-plot]')].map(p => p.getBoundingClientRect());
      const sections = [...document.querySelectorAll('[data-usage-section]')].map(s => s.getBoundingClientRect());
      const bg = getComputedStyle(document.querySelector('[data-usage-section]')).backgroundColor.match(/[0-9.]+/g).slice(0, 3).map(Number);
      const fg = getComputedStyle(document.querySelector('[data-usage-value]')).color.match(/[0-9.]+/g).slice(0, 3).map(Number);
      const lum = c => (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255;
      return {
        sections: sections.length, tiles: document.querySelectorAll('[data-usage-tile]').length, charts: plots.length,
        chartsHaveRoom: plots.every(r => r.width >= 200 && r.height >= 120),
        layers: document.querySelectorAll('[data-chart-layer]').length > 0,
        insideThePage: sections.every(r => r.left >= 0 && r.right <= innerWidth + 1),
        noSideScroll: document.documentElement.scrollWidth <= innerWidth,
        ground: lum(bg) > 0.5 ? "light" : "dark", ink: lum(fg) > 0.5 ? "light" : "dark",
      };
    })()`);
    out.push(`${label}: ${JSON.stringify(m)}`);
    // (To look at it: E2_SHOT=/some/folder writes a picture of each.)
    if (process.env.E2_SHOT) await page.shot(`${process.env.E2_SHOT}/${label.replace(/[^a-z0-9]+/g, "-")}.png`);
  };
  await look("900 wide, light");
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
  await look("900 wide, dark");
  await page.size(390, 800);
  await look("390 wide, dark");
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
  await look("390 wide, light");
  return out;
};
