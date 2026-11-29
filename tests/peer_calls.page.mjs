// The planner's page (tests/peer_calls/planner.mote), in a browser: its action calls a
// `server fn` of its own back end, which calls the shop's. What the shop refuses with
// `fail` is the action's failure, in the shop's words.
export default async (page) => {
  const out = [];
  const text = (id) => page.eval(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const settle = async (id, has) => {
    for (let i = 0; i < 80 && !(await text(id)).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  await page.click("#send");
  out.push("a kitchen sent from the page, through two back ends: " + (await settle("said", "job-")));
  await page.click("#empty");
  out.push("an empty one: the shop's own words are the action's failure: " + (await settle("why", "cabinets")));
  const calls = await page.eval(`performance.getEntriesByType('resource').map(e => new URL(e.name)).filter(u => u.pathname.startsWith('/rpc/')).map(u => u.port + u.pathname)`);
  out.push("what the page itself called: " + [...new Set(calls)].join(", "));
  return out;
};
