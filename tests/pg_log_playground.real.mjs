// The playground with its models, log and facts in Postgres (tests/all.sh real_pg_log): its
// Analytics page, a demo account made, the demo shop's eight weeks made, and the panel's tabs.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const until = async (js, tries = 200) => {
    for (let i = 0; i < tries && !(await q(js)); i++) await page.sleep(100);
    return q(js);
  };
  out.push("the page reaches its back end: " + (await until(`!!document.querySelector(".backend-who")`)));
  await q(`document.querySelector(".backend-who-make").click()`);
  out.push("a demo account made: " + (await until(`(document.querySelector(".backend-who-email")?.textContent ?? "").includes("@playground.test")`)));
  await until(`[...document.querySelectorAll("button")].some(b => b.textContent.includes("Show the demo shop"))`);
  await q(`[...document.querySelectorAll("button")].find(b => b.textContent.includes("Show the demo shop")).click()`);
  out.push("the demo shop made, and the panel shown: " + (await until(`!!document.querySelector("[data-analytics-panel]") && !!document.querySelector("[data-usage-choice=trends]")`, 600)));
  await page.sleep(2500);
  const look = async (tab, js) => {
    await q(`document.querySelector('[data-usage-choice="${tab}"]').click()`);
    await until(js, 50);
    return q(js);
  };
  out.push("trends, a chart: " + (await look("trends", `!!document.querySelector("[data-analytics-panel] [data-chart-layer]")`)));
  out.push("retention: 8 cohorts or more, each a row of shaded cells: " + (await look("retention", `document.querySelectorAll("[data-analytics-cohort]").length >= 8 && document.querySelectorAll("[data-analytics-cell]").length > 20`)));
  out.push("new and returning, three lists of bars: " + (await look("loyalty", `document.querySelectorAll("[data-analytics-bars]").length`)));
  out.push("funnel steps: " + (await look("funnel", `[...document.querySelectorAll("[data-analytics-step]")].map(e => e.dataset.analyticsStep).join(", ")`)));
  out.push("paths, steps shown: " + (await look("paths", `document.querySelectorAll("[data-analytics-path-step]").length > 0`)));
  out.push("people listed: " + (await look("people", `document.querySelectorAll("[data-analytics-person]").length > 50`)));
  out.push("the dashboard's insights: " + (await look("boards", `[...document.querySelectorAll("[data-analytics-insight]")].length > 0`)));
  out.push("the experiment's variants: " + (await look("flags", `[...document.querySelectorAll("[data-analytics-variant]")].map(e => e.dataset.analyticsVariant).join(", ")`)));
  return out;
};
