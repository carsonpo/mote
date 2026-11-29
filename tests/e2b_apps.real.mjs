// Several apps, one panel (tests/e2b_apps): one build of a small site run twice, as "site"
// (E2B_SITE) and "planner" (E2B_PLANNER), each passing its batches over a signed call to the
// keeper (E2B_KEEPER), which keeps them under their app and shows one at a time. Ada looks
// around the site signed out and signs up there; two visitors look at the planner. The panel
// for each, switched without loading again; what the keeper kept of each, and of its own pages
// (nothing); and the keeper's door, asked by a browser.
export default async (page) => {
  const out = [];
  const sleep = (ms) => page.sleep(ms);
  const q = (p, js) => p.eval(js);
  const until = async (p, js) => {
    for (let i = 0; i < 100 && !(await q(p, js).catch(() => false)); i++) await sleep(50);
  };
  const go = async (p, path) => {
    await q(p, `location.hash = ${JSON.stringify(path)}`);
    await sleep(200);
  };
  // What the page has gathered goes now, as when it is hidden; then its back end hands it over.
  const flush = async (p) => {
    await q(p, `dispatchEvent(new Event("pagehide"))`);
    await sleep(700);
  };
  const rpc = (p, fn, args = []) =>
    q(p, `fetch('/rpc/${fn}',{method:'POST',body:${JSON.stringify(JSON.stringify(args))}}).then(async r=>({status:r.status,...await r.json()}))`);
  const rows = (p, section) =>
    q(p, `[...document.querySelectorAll('[data-usage-section=${JSON.stringify(section)}] [data-usage-row]')].map(r => r.dataset.usageRow + " " + (r.querySelector('[data-usage-count]')?.textContent ?? ""))`);
  const value = (p, label) => q(p, `document.querySelector('[data-usage-value=${JSON.stringify(label)}]')?.textContent ?? "none"`);
  const goals = (p) => q(p, `[...document.querySelectorAll('[data-usage-goal]')].map(g => g.dataset.usageGoal + " " + g.querySelector('[data-usage-count]').textContent)`);
  const shown = async (p) => `visitors ${await value(p, "Visitors")}, visits ${await value(p, "Visits")}, pageviews ${await value(p, "Pageviews")}; active today ${await value(p, "Active today")}; screens ${JSON.stringify(await rows(p, "Screens"))}; tracked ${JSON.stringify(await rows(p, "Tracked events"))}; goals ${JSON.stringify(await goals(p))}`;

  out.push("-- ada on the site: three screens signed out, then she signs up, checks out, and looks at the pricing again");
  await sleep(400);
  await go(page, "/pricing");
  await go(page, "/");
  await flush(page);
  await page.click("#join-ada");
  await until(page, `document.querySelector('#who').textContent != 'nobody'`);
  await page.click("#checkout");
  await go(page, "/pricing");
  await flush(page);
  out.push("she is " + (await q(page, `document.querySelector('#who').textContent`)));

  out.push("-- two visitors on the planner, signed out");
  const one = await page.another(process.env.E2B_PLANNER);
  await sleep(400);
  await go(one, "/pricing");
  await flush(one);
  const two = await page.another(process.env.E2B_PLANNER);
  await sleep(400);
  await flush(two);
  await sleep(600);

  out.push("-- the keeper's panel, for its admin");
  const keeper = await page.another(process.env.E2B_KEEPER);
  await sleep(400);
  await keeper.click("#join-admin");
  await until(keeper, `document.querySelector('#who').textContent != 'nobody'`);
  await keeper.reload();
  await until(keeper, `document.querySelector('[data-usage-section="Screens"] [data-usage-row]')`);
  await sleep(400);
  out.push("site: " + (await shown(keeper)));
  await keeper.click("#app-planner");
  await until(keeper, `document.querySelector('[data-usage-value="Visitors"]')?.textContent == "2"`);
  await sleep(600);
  out.push("planner (chosen, the page not loaded again): " + (await shown(keeper)));
  await keeper.click("#app-site");
  await until(keeper, `document.querySelector('[data-usage-value="Visitors"]')?.textContent == "1"`);
  await sleep(400);
  out.push("site again: visitors " + (await value(keeper, "Visitors")) + "; screens " + JSON.stringify(await rows(keeper, "Screens")));

  out.push("-- what the keeper kept (events, people, dimensions' rows, counts)");
  for (const app of ["site", "planner", ""]) out.push(`${app == "" ? "its own pages (no usage=on)" : app}: ${JSON.stringify((await rpc(keeper, "keptOf", [app])).v)}`);
  const q2 = (fn, args) => rpc(keeper, fn, args).then((r) => r.v);
  out.push("the questions, asked of each: people today " + JSON.stringify([(await q2("usagePeople", [1, "site"])).today, (await q2("usagePeople", [1, "planner"])).today, (await q2("usagePeople", [1])).today]) + "; a funnel through the sign-up, on the site " + JSON.stringify((await q2("usageFunnel", [["/", "signup", "checkout"], 1, 24, "site"])).map((s) => s.people)));

  out.push("-- the keeper's door, asked by a browser");
  const forged = [{ name: "/", kind: "screen", at: Date.now(), user: "x", anon: null, session: "", route: "/", ms: null, ok: null, failKind: null, props: null }];
  const asked = await rpc(keeper, "usageFrom", ["site", forged]);
  out.push("usageFrom from a page: " + asked.status + " " + (asked.e ?? ""));
  out.push("what the site has kept since: " + JSON.stringify((await rpc(keeper, "keptOf", ["site"])).v));
  return out;
};
