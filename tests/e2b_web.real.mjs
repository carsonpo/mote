// The web's own numbers of tests/e2b_web/app.mote, in browsers that differ as people's do
// (User-Agent, language, time zone, screen, where they came from, a campaign's words, a
// country a proxy in front says), five ways (E2B_MODE):
//   header  geo=city, MOTE_PROXY=1, MOTE_GEO_HEADER=cf-ipcountry (+ cf-region, cf-ipcity): the whole panel
//   file    MOTE_PROXY=1, MOTE_GEO_DB=ranges.csv: countries from the file, its edges, IPv4 and IPv6
//   zone    MOTE_GEO_HEADER without MOTE_PROXY: the header is not believed; the time zone says
//   off     geo=off: nothing of where, not even the time zone
//   bots    no USAGE_AUTOMATION: a browser a program drives is not counted
// (Every back end but `bots` says USAGE_AUTOMATION=count: this browser is one a program drives.)
import { readFileSync, readdirSync } from "node:fs";

export default async (page) => {
  const out = [];
  const mode = process.env.E2B_MODE;
  const base = process.env.E2B_URL;
  const sleep = (ms) => page.sleep(ms);
  const q = (p, js) => p.eval(js);
  // (Asked again while the page is still loading: a question asked as it changes page has no answer.)
  const until = async (p, js) => {
    for (let i = 0; i < 100 && !(await q(p, js).catch(() => false)); i++) await sleep(50);
  };
  // A browser of its own, as someone's would be: set up before it opens the site.
  const browser = async ({ ua, lang = "en-US", zone = "UTC", width = 1280, height = 800, dpr = 1, mobile = false, headers = {}, url = base, referrer, gpc = false }) => {
    const p = await page.another("about:blank");
    await p.send("Network.enable");
    if (ua) await p.send("Emulation.setUserAgentOverride", { userAgent: ua, acceptLanguage: lang });
    else await p.send("Emulation.setLocaleOverride", { locale: lang });
    await p.send("Emulation.setTimezoneOverride", { timezoneId: zone });
    await p.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: dpr, mobile, screenWidth: width, screenHeight: height });
    await p.send("Emulation.setFocusEmulationEnabled", { enabled: true });
    if (Object.keys(headers).length) await p.send("Network.setExtraHTTPHeaders", { headers });
    if (gpc) await p.send("Page.addScriptToEvaluateOnNewDocument", { source: "Object.defineProperty(navigator, 'globalPrivacyControl', {get: () => true})" });
    await p.send("Page.navigate", referrer ? { url, referrer } : { url });
    await sleep(500);
    return p;
  };
  const go = async (p, path, wait = 150) => {
    await q(p, `location.hash = ${JSON.stringify(path)}`);
    await sleep(wait);
  };
  // What the page has gathered goes now, as when it is hidden; then the back end's next handing over.
  const flush = async (p) => {
    await q(p, `dispatchEvent(new Event("pagehide"))`);
    await sleep(600);
  };
  const sent = (p) => p.events.filter((e) => e.method === "Network.requestWillBeSent" && e.params.request.url.includes("usage.send"));
  const rpc = (p, fn, args = []) =>
    q(p, `fetch('/rpc/${fn}',{method:'POST',body:${JSON.stringify(JSON.stringify(args))}}).then(async r=>({status:r.status,...await r.json()}))`);
  const dims = async (p, dim, days = 1) => ((await rpc(p, "usageDims", [dim, days, 20])).v ?? []).map((r) => `${r.value} ${r.sessions}`);
  const text = (p, sel) => q(p, `document.querySelector(${JSON.stringify(sel)})?.textContent ?? "none"`);
  const rows = (p, section, attr = "count") =>
    q(p, `[...document.querySelectorAll('[data-usage-section=${JSON.stringify(section)}] [data-usage-row]')].map(r => r.dataset.usageRow + " " + (r.querySelector('[data-usage-${attr}]')?.textContent ?? ""))`);
  // The admin: signs up in a browser of their own (Tokyo, the harness's own Chrome), then reads.
  const admin = async () => {
    const p = page;
    await p.click("#join-admin");
    await until(p, `document.querySelector('#who').textContent != 'nobody'`);
    await go(p, "/admin");
    return p;
  };
  const panel = async (p) => {
    await flush(p);
    await p.reload();
    await until(p, `document.querySelector('[data-usage-section="Pages"] [data-usage-row]') || document.querySelector('[data-usage-problem]')`);
    await sleep(500);
  };
  // The run's own page, which opened the site before these lines: it is the admin's browser, in
  // Tokyo. (What it noted of its first opening is sent now, with the zone it has now: someone not
  // yet signed in, who is the admin once they sign up in it, not one more visitor. It is opened
  // again so; that is a reload, and no screen shown again.)
  await page.send("Network.enable");
  await page.send("Emulation.setTimezoneOverride", { timezoneId: "Asia/Tokyo" });
  await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page.eval(`dispatchEvent(new Event("pagehide"))`);
  await sleep(400);
  await page.reload();
  const ua = {
    firefox: "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0",
    iphone: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
    edge: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.2903.51",
    googlebot: "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
    samsung: "Mozilla/5.0 (Linux; Android 13; SM-X710) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/25.0 Chrome/121.0.0.0 Safari/537.36",
  };

  if (mode === "header") {
    out.push("-- geo=city, behind a proxy that says the country (MOTE_PROXY=1, MOTE_GEO_HEADER=cf-ipcountry)");
    // Ada: Firefox on Windows, in Germany, from a search; three screens, one with an id in its address.
    const ada = await browser({ ua: ua.firefox, lang: "de-DE", zone: "Europe/Berlin", width: 1440, height: 900, referrer: "http://www.google.com/", headers: { "CF-IPCountry": "DE", "cf-region": "Bavaria", "cf-ipcity": "M%C3%BCnchen", "X-Forwarded-For": "203.0.113.77" } });
    await go(ada, "/pricing");
    await go(ada, "/job/42", 1500);
    await flush(ada);
    const adaSaid = sent(ada).map((e) => e.params.request.postData).join("\n");
    out.push("what Ada's page sent says of addresses: " + JSON.stringify([...new Set([...adaSaid.matchAll(/"x":"([^"]*)"/g)].map((m) => m[1]))]) + "; of where she came from: " + JSON.stringify([...adaSaid.matchAll(/"y":("[^"]*"|null)/g)].map((m) => m[1])));
    out.push("  the job's id is in it: " + adaSaid.includes("/job/42") + "; the search's address: " + adaSaid.includes("google.com/"));
    // Bea: Safari on an iPhone in New York, from a newsletter's link; one screen, then gone a while, then back.
    const bea = await browser({ ua: ua.iphone, lang: "en-US", zone: "America/New_York", width: 390, height: 844, dpr: 3, mobile: true, url: base + "?utm_source=newsletter&utm_medium=email&utm_campaign=spring#/pricing", headers: { "CF-IPCountry": "US", "X-Forwarded-For": "198.51.100.9" } });
    await flush(bea);
    // (The run's back end ends a visit after 3 seconds with nothing done: USAGE_SESSION_MINUTES=0.05.)
    await sleep(3500);
    await q(bea, `document.dispatchEvent(new Event("visibilitychange"))`);
    await go(bea, "/thanks");
    await flush(bea);
    // Cy: Edge on a Mac in France, from Facebook; reloads, then one more screen.
    const cy = await browser({ ua: ua.edge, lang: "fr-FR", zone: "Europe/Paris", width: 1024, height: 768, dpr: 2, referrer: "http://l.facebook.com/", headers: { "CF-IPCountry": "FR", "X-Forwarded-For": "192.0.2.44" } });
    await flush(cy);
    await cy.reload();
    await sleep(300);
    await go(cy, "/pricing");
    await flush(cy);
    out.push("a reload of the screen in front sends no screen again: " + JSON.stringify(sent(cy).map((e) => (e.params.request.postData.match(/"k":"screen","n":"[^"]*"/g) ?? []).length)));
    // A crawler, and a browser that asks not to be tracked.
    const crawler = await browser({ ua: ua.googlebot, headers: { "CF-IPCountry": "GB" } });
    await go(crawler, "/pricing");
    await flush(crawler);
    const quiet = await browser({ ua: ua.firefox, gpc: true });
    await go(quiet, "/pricing");
    await flush(quiet);
    out.push("requests to the usage door: the crawler's " + sent(crawler).length + " (sent, and not counted); the one that asks not to be tracked: " + sent(quiet).length);
    const boss = await admin();
    await panel(boss);
    out.push("-- the panel");
    const tiles = {};
    for (const label of ["Visitors", "Visits", "Pageviews", "Pages a visit", "Bounce rate"]) tiles[label] = await text(boss, `[data-usage-value=${JSON.stringify(label)}]`);
    out.push("tiles: " + JSON.stringify(tiles));
    out.push("time in front, a visit: more than nothing: " + ((await rpc(boss, "usageOverview", [1])).v.shown.engaged > 0));
    out.push("pages (views): " + JSON.stringify(await rows(boss, "Pages")));
    out.push("  entrances: " + JSON.stringify(await rows(boss, "Pages", "entrances")));
    out.push("  exits: " + JSON.stringify(await rows(boss, "Pages", "exits")));
    out.push("  titles: " + JSON.stringify(await q(boss, `[...document.querySelectorAll('[data-usage-section="Pages"] [data-usage-label]')].map(r => r.dataset.usageLabel + " " + r.textContent)`)));
    out.push("sources, as the panel shows them: " + JSON.stringify(await rows(boss, "Sources")));
    out.push("countries, as the panel shows them: " + JSON.stringify(await rows(boss, "Countries")));
    out.push("  with flags: " + JSON.stringify(await q(boss, `[...document.querySelectorAll('[data-usage-section="Countries"] [data-usage-row]')].map(r => r.textContent.slice(0, 4))`)));
    out.push("devices, as the panel shows them: " + JSON.stringify(await rows(boss, "Devices")));
    out.push("now: " + (await text(boss, "[data-usage-now]")) + " people; on " + JSON.stringify(await rows(boss, "Now")));
    out.push("goals: " + JSON.stringify(await q(boss, `[...document.querySelectorAll('[data-usage-goal]')].map(r => r.dataset.usageGoal + " " + r.querySelector('[data-usage-count]').textContent)`)));
    out.push("  the first by source: " + JSON.stringify(await rows(boss, "Goals", "rate")));
    out.push("speed: routes measured " + JSON.stringify(await q(boss, `[...document.querySelectorAll('[data-usage-section="Speed"] [data-usage-row]')].map(r => r.dataset.usageRow).sort()`)) + "; an LCP shown for /: " + (await q(boss, `!!document.querySelector('[data-usage-section="Speed"] [data-usage-row="/"] [data-usage-vital="lcp"]')?.textContent.match(/\\d/)`)));
    out.push("-- the questions, by dimension (today)");
    for (const dim of ["class", "source", "referrer", "campaign", "medium", "country", "region", "city", "geo", "browser", "version", "os", "device", "screen", "dpr", "language", "visitor"]) out.push(`${dim}: ${JSON.stringify(await dims(boss, dim))}`);
    out.push("conversions, by class: " + JSON.stringify(((await rpc(boss, "usageGoalBy", ["/thanks", "class", 1, 10])).v ?? []).map((r) => `${r.value} ${r.conversions}/${r.sessions}`)));
    out.push("-- what is kept, and what is not");
    out.push("rows kept (dimensions, visits now, visitors by day, speeds): " + JSON.stringify((await rpc(boss, "kept")).v));
    out.push("vitals of the crawler's page: none of it is counted: " + !JSON.stringify(await dims(boss, "browser")).includes("Other"));
    return out;
  }

  if (mode === "file") {
    out.push("-- MOTE_GEO_DB: a file of address ranges, read at start");
    // A browser behind the proxy, from an address in the file (a proxy's country header is not asked for here).
    const nl = await browser({ ua: ua.samsung, lang: "nl-NL", zone: "Europe/Amsterdam", width: 800, height: 1280, dpr: 2, mobile: true, headers: { "X-Forwarded-For": "192.0.2.50", "CF-IPCountry": "DE" } });
    await go(nl, "/pricing");
    await flush(nl);
    // Then a batch from each address, as another program would send it, to try the file's edges.
    const tried = ["198.51.100.0", "198.51.100.127", "198.51.100.128", "203.0.113.0", "203.0.113.1", "10.0.0.1", "2001:db8::5", "2001:db8:0:ffff:ffff:ffff:ffff:ffff", "2001:db8:1::ff", "2001:db8:1::100", "::ffff:192.0.2.9"];
    let n = 0;
    for (const ip of tried) {
      n += 1;
      const id = n.toString(16).padStart(32, "a");
      await fetch(base + "rpc/usage.send", { method: "POST", headers: { "content-type": "application/json", "x-forwarded-for": ip, "user-agent": ua.firefox }, body: JSON.stringify([{ s: id, u: id, c: { z: "", l: "en-US", w: 1280, v: 1280, d: 1, b: 0 }, e: [{ k: "screen", n: "/", x: "/", y: "", a: 0 }] }]) });
    }
    // And one as nothing but a forger would: what the door takes of it is what it may say.
    const forged = "f".repeat(32);
    const odd = await fetch(base + "rpc/usage.send", { method: "POST", headers: { "content-type": "application/json", "x-forwarded-for": "198.51.100.1", "user-agent": ua.firefox }, body: JSON.stringify([{ s: forged, u: forged, c: { z: "Mars/Olympus", l: 5, w: -40, v: "wide", d: 1e9, b: "no", h: { b: { x: 1 }, m: "yes", p: 7 } }, e: [{ k: "screen", n: "/", x: "javascript:alert(1)", y: "http://evil.example/a?b=c", q: { s: { nested: 1 }, c: "x".repeat(500) }, i: "t".repeat(500), a: 0 }, { k: "screen", n: "/", x: "/ok\u0000/x", a: 0 }, { k: "vital", n: "/", p: { lcp: "fast", cls: -1, ttfb: 1e12 }, a: 0 }] }]) });
    out.push("a forged batch is answered " + odd.status);
    await sleep(500);
    const boss = await admin();
    await panel(boss);
    out.push("what was kept of it: " + JSON.stringify(((await rpc(boss, "whereFrom")).v ?? []).filter((l) => l.startsWith("ff"))) + "; pages (views) " + JSON.stringify(((await rpc(boss, "usageDims", ["page", 1, 20])).v ?? []).map((r) => `${r.value} ${r.pageviews}`)) + "; referrers " + JSON.stringify(await dims(boss, "referrer")) + "; campaigns " + JSON.stringify(await dims(boss, "campaign")) + "; screens " + JSON.stringify(await dims(boss, "screen")) + "; pixel ratios " + JSON.stringify(await dims(boss, "dpr")));
    const put = Object.fromEntries(((await rpc(boss, "whereFrom")).v ?? []).map((line) => [line.slice(0, 2), line.slice(3)]));
    out.push("each address, as it was put:");
    tried.forEach((ip, i) => out.push(`  ${ip.padEnd(38)} ${put[(i + 1).toString(16).padStart(2, "a")] ?? "?"}`));
    out.push("countries (visits): " + JSON.stringify(await dims(boss, "country")));
    out.push("where each came from: " + JSON.stringify(await dims(boss, "geo")));
    out.push("the Samsung tablet: " + JSON.stringify([...(await dims(boss, "browser")), ...(await dims(boss, "device"))].filter((d) => d.includes("Samsung") || d.includes("tablet"))));
    return out;
  }

  if (mode === "zone") {
    out.push("-- MOTE_GEO_HEADER without MOTE_PROXY: anyone can write the header, so it is not believed");
    const p = await browser({ ua: ua.firefox, lang: "hi-IN", zone: "Asia/Kolkata", headers: { "CF-IPCountry": "DE" } });
    await go(p, "/pricing");
    await flush(p);
    const boss = await admin();
    await panel(boss);
    out.push("countries: " + JSON.stringify(await dims(boss, "country")) + "; from: " + JSON.stringify(await dims(boss, "geo")));
    return out;
  }

  if (mode === "off") {
    out.push("-- geo=off: nothing of where");
    const p = await browser({ ua: ua.firefox, lang: "es-ES", zone: "Europe/Madrid", headers: { "CF-IPCountry": "ES", "X-Forwarded-For": "198.51.100.200" } });
    await go(p, "/pricing");
    await flush(p);
    out.push("the time zone the page sent: " + JSON.stringify([...new Set(sent(p).map((e) => e.params.request.postData.match(/"z":"([^"]*)"/)?.[1]))]));
    const boss = await admin();
    await panel(boss);
    out.push("countries: " + JSON.stringify(await dims(boss, "country")) + "; regions: " + JSON.stringify(await dims(boss, "region")) + "; visits: " + JSON.stringify(await dims(boss, "class")));
    return out;
  }

  if (mode === "bots") {
    out.push("-- no USAGE_AUTOMATION: this browser says a program drives it (navigator.webdriver: " + (await q(page, "navigator.webdriver")) + "), and is not counted");
    const p = await browser({ ua: ua.firefox });
    await go(p, "/pricing");
    await flush(p);
    const boss = await admin();
    await flush(boss);
    await sleep(300);
    out.push("requests to the usage door: " + sent(p).length + "; rows kept (dimensions, visits now, visitors by day, speeds): " + JSON.stringify((await rpc(boss, "kept")).v));
    return out;
  }
  return out;
};
