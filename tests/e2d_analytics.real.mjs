// The shop of tests/e2d_analytics/shop.mote, on SQLite (E2d): what its page does reaches the
// store by the log; the capture door's keys, shapes, limits and a browser that asks not to be
// tracked; then the panel over the demo's eight weeks, as a person signed in sees it.
export default async (page) => {
  const out = [];
  const url = process.env.E2_URL;
  const sleep = (ms) => page.sleep(ms);
  const q = (js) => page.eval(js);
  const rpc = async (fn, args = []) => {
    const r = await fetch(new URL(`/rpc/${fn}`, url), { method: "POST", body: JSON.stringify(args) });
    return (await r.json()).v;
  };
  const door = async (path, body, headers = {}) => {
    const r = await fetch(new URL(path, url), { method: "POST", body: typeof body === "string" ? body : JSON.stringify(body), headers: { "content-type": "application/json", ...headers } });
    return `${r.status} ${await r.text()}`;
  };
  const until = async (js) => {
    for (let i = 0; i < 100 && !(await q(js)); i++) await sleep(50);
  };

  out.push("-- the page: what it does goes over the open line, into the log, into the store");
  await until(`!!document.querySelector("#add")`);
  for (let i = 0; i < 3; i++) await page.click("#add");
  await sleep(4500);
  const names = await rpc("ask", ["trend", { last: "1 days", every: "all", by: "name", limit: 20 }, ""]);
  out.push("kept, by name: " + names.filter((r) => ["added", "/", "add"].includes(r.by)).map((r) => `${r.by} ${r.value}`).sort().join(", "));
  const kinds = await rpc("ask", ["trend", { last: "1 days", every: "all", by: "kind", limit: 20 }, ""]);
  out.push("and by kind: " + kinds.map((r) => r.by).sort().join(", "));

  out.push("-- the capture door");
  const one = { name: "signup", who: "v1", session: "s1", props: { plan: "pro", $ip: "203.0.113.9", ip: "203.0.113.9" } };
  out.push("a project's key, Mote's shape: " + (await door("/capture", { key: "pk_test_site1", events: [one, { name: "/cart", who: "v1", session: "s1" }, { name: 5 }] })));
  out.push("PostHog's shape, its key in the body: " + (await door("/batch/", { api_key: "pk_test_site1", batch: [{ event: "$identify", distinct_id: "u1", properties: { $anon_distinct_id: "v1", $set: { plan: "pro", seats: 3 } } }, { event: "checkout", properties: { distinct_id: "u1", $session_id: "s2", total: 30 } }] })));
  out.push("as sendBeacon sends it (text/plain): " + (await door("/e/", JSON.stringify({ token: "pk_test_site1", event: "/thanks", distinct_id: "u1" }), { "content-type": "text/plain" })));
  out.push("a key nobody has: " + (await door("/capture", { key: "pk_wrong_key", events: [one] })));
  out.push("no key: " + (await door("/capture", { events: [one] })));
  out.push("not JSON: " + (await door("/capture", "{events")));
  out.push("1001 events: " + (await door("/capture", { key: "pk_test_site1", events: Array.from({ length: 1001 }, () => one) })));
  out.push("a browser that asks not to be tracked: " + (await door("/capture", { key: "pk_test_site1", events: [{ name: "/", who: "v9", session: "s9", props: { $set: { plan: "pro" } } }] }, { "sec-gpc": "1" })));
  const pre = await fetch(new URL("/capture", url), { method: "OPTIONS" });
  out.push(`a page on another site asks first: ${pre.status}, ${pre.headers.get("access-control-allow-origin")}, ${pre.headers.get("access-control-allow-methods")}`);
  out.push("asked with GET: " + (await fetch(new URL("/capture", url))).status);
  await sleep(1200);
  const people = await rpc("ask", ["trend", { last: "1 days", every: "all", measure: "uniq" }, "site"]);
  out.push("people of the project \"site\": " + people[0].value + " (v1 signed in as u1: one; v9 asked not to be: nobody)");
  const f = await rpc("ask", ["funnel", { steps: ["signup", "checkout", "/thanks"], last: "1 days" }, "site"]);
  out.push("its funnel: " + f.map((s) => `${s.step} ${s.people}`).join(", "));
  out.push("what is known of u1: " + JSON.stringify(await rpc("person", ["u1", "site"])));
  const stats = await rpc("logStats");
  out.push(`the log: consumers ${stats.consumers.map((c) => `${c.name} lag ${c.lag}`).join(", ")}; segments ${stats.segments}`);
  const flood = Array.from({ length: 40 }, () => ({ name: "flood", who: "v2" }));
  const answers = [];
  for (let i = 0; i < 3; i++) answers.push((await door("/capture", { key: "pk_test_site1", events: flood })).split(" ")[0]);
  out.push("120 events in a minute, where a key may send 100 (MOTE_CAPTURE_RATE): " + answers.join(", "));

  out.push("-- the panel, signed in, over the demo's eight weeks");
  await q(`location.hash = "/panel"`);
  await until(`!!document.querySelector("[data-analytics-panel]") && !!document.querySelector("[data-usage-choice=trends]")`);
  await sleep(2500);
  const look = async (tab, js) => {
    await q(`document.querySelector('[data-usage-choice="${tab}"]').click()`);
    await sleep(1800);
    return q(js);
  };
  out.push("trends, a chart: " + (await look("trends", `!!document.querySelector("[data-analytics-panel] [data-chart-layer]")`)));
  out.push("retention: 8 cohorts or more, each a row of shaded cells: " + (await look("retention", `document.querySelectorAll("[data-analytics-cohort]").length >= 8 && document.querySelectorAll("[data-analytics-cell]").length > 20`)));
  out.push("new and returning, three lists of bars: " + (await look("loyalty", `document.querySelectorAll("[data-analytics-bars]").length`)));
  out.push("funnel steps: " + (await look("funnel", `[...document.querySelectorAll("[data-analytics-step]")].map(e => e.dataset.analyticsStep).join(", ")`)));
  out.push("paths, steps shown: " + (await look("paths", `document.querySelectorAll("[data-analytics-path-step]").length`)));
  out.push("people listed: " + (await look("people", `document.querySelectorAll("[data-analytics-person]").length > 50`)));
  await q(`document.querySelector('[data-analytics-person^="u-"]').click()`);
  await sleep(1500);
  out.push("a person: their properties, and a timeline: " + (await q(`!!document.querySelector("[data-analytics-props]") && document.querySelectorAll("[data-analytics-timeline] > *").length > 0`)));
  out.push("the dashboard's insights: " + (await look("boards", `[...document.querySelectorAll("[data-analytics-insight]")].map(e => e.dataset.analyticsInsight).join(", ")`)));
  out.push("the experiment's variants: " + (await look("flags", `[...document.querySelectorAll("[data-analytics-variant]")].map(e => e.dataset.analyticsVariant).join(", ")`)) + "; a verdict: " + (await q(`!!document.querySelector("[data-analytics-verdict]")`)));
  out.push("live, the last half hour: " + (await look("live", `!!document.querySelector("[data-analytics-feed]")`)));
  await page.size(390, 900);
  for (const tab of ["retention", "funnel", "people", "boards"]) {
    out.push(`at a phone's width, ${tab}: the page ${await look(tab, `document.documentElement.scrollWidth <= 390 ? "fits" : "is " + document.documentElement.scrollWidth + " wide"`)}`);
  }
  return out;
};
