// The page of tests/stacks/app.mote: a call whose fn breaks on the back end, then the page's
// own faults (an action, a component's handler), and what `on failure` was told of where each
// was written; then the faults of the back end's own (a route, a block on a timer).
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const told = () => q(`[...document.querySelectorAll('.told')].map(e => e.textContent)`);
  const until = async (n) => {
    for (let i = 0; i < 60 && (await told()).length < n; i++) await page.sleep(50);
    return told();
  };
  await page.click("#go");
  for (let i = 0; i < 40 && (await q(`document.querySelector('#said').textContent`)) == ""; i++) await page.sleep(50);
  out.push("a call that broke on the back end, as the page has it: " + (await q(`document.querySelector('#said').textContent`)));
  await page.click("#bad");
  out.push("an action of the page's that breaks: " + (await until(1))[0]);
  await page.click("#card");
  out.push("a component's handler that breaks: " + (await until(2))[1]);
  await q(`fetch('/boom').then(r => r.status)`);
  await q(`fetch('/rpc/arm', {method: 'POST', body: '[]'}).then(r => r.status)`);
  await page.sleep(600);
  const heard = (await q(`fetch('/rpc/heard', {method: 'POST', body: '[]'}).then(r => r.json())`)).v;
  out.push("what `server on failure` heard:");
  for (const h of heard) out.push(`  ${h.where} at ${h.at}:\n    ${h.stack.split("\n").join("\n    ")}`);
  const status = (path) => q(`fetch('${path}').then(r => r.status)`);
  out.push(`the maps are never served: /server/page.map ${await status('/server/page.map')}, /server/main.js.map ${await status('/server/main.js.map')}, /server/page.map.gz ${await status('/server/page.map.gz')}`);
  return out;
};
