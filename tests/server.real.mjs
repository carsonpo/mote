// A page with a back end (tests/server/app.mote), against its own Bun server:
// calls with typed answers, the back end's database and files, a failure
// made on purpose and handled, an argument refused, and nothing of the
// back end in what the browser was sent.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, n = 100) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); return q(js); };
  const txt = (id) => q(`document.querySelector('#${id}').textContent`);
  await wait(`document.querySelector('#visits')?.textContent != 'visit 0'`);
  out.push("on opening, a task asked the back end: " + await txt("visits"));
  await q(`document.querySelector('#ask').click()`);
  await wait(`document.querySelector('#said').textContent != ''`);
  out.push("a quote: " + await txt("said") + "; " + await txt("quote"));
  await q(`document.querySelector('#bad').click()`);
  await wait(`document.querySelector('#said').textContent.startsWith('the back end')`);
  out.push("something it does not sell: " + await txt("said") + "; " + await txt("quote"));
  await q(`document.querySelector('#ada').click()`); await wait(`document.querySelector('#names').textContent == 'Ada'`);
  await q(`document.querySelector('#grace').click()`); await wait(`document.querySelector('#names').textContent.includes('Grace')`);
  out.push("two names kept in the back end's database: " + await txt("names"));
  out.push("a call with the wrong type, refused before the fn ran: " + await q(`fetch('/rpc/price',{method:'POST',body:'[[{"sku":"door","qty":"two"}]]'}).then(async r=>r.status+" "+JSON.stringify(await r.json()))`));
  out.push("a call that is not there: " + await q(`fetch('/rpc/secretPrice',{method:'POST',body:'["door"]'}).then(async r=>r.status+" "+JSON.stringify(await r.json()))`));
  out.push("the back end's own file, asked for: " + await q(`fetch('/server/main.js').then(r=>r.status)`));
  const html = await q(`fetch('/').then(r=>r.text())`);
  out.push("in the page as sent: the price rule " + (html.includes("4175") || html.includes("secretPrice") ? "IS THERE" : "is not there") + ", the margin setting " + (html.includes("MARGIN_RULE") ? "IS THERE" : "is not there") + ", the shared fn " + (html.includes("$cents") ? "is there" : "IS MISSING"));
  // Signing in. A call marked `requires signedIn` is refused until then.
  const press = async (id, until) => { await q(`document.querySelector('#${id}').click()`); await wait(until, 60); };
  await press("order", `document.querySelector('#ordered').textContent != ''`);
  out.push("an order with nobody signed in: " + await txt("ordered"));
  await press("join", `document.querySelector('#who').textContent != 'nobody'`);
  out.push("an account made: signed in as " + await txt("who") + "; the page can read its cookie: " + await q(`document.cookie.includes('mote_sid')`));
  await press("order", `document.querySelector('#ordered').textContent.startsWith('order of')`);
  out.push("the order now: " + await txt("ordered"));
  await press("join", `document.querySelector('#joinwhy').textContent != ''`);
  out.push("the same email again: " + await txt("joinwhy"));
  await press("out", `document.querySelector('#who').textContent == 'nobody'`);
  await press("order", `document.querySelector('#ordered').textContent.startsWith('refused')`);
  out.push("signed out: " + await txt("who") + "; an order: " + await txt("ordered"));
  await press("wrong", `document.querySelector('#inwhy').textContent.includes('match')`);
  out.push("the wrong password: " + await txt("inwhy") + "; signed in as " + await txt("who"));
  await press("in", `document.querySelector('#who').textContent != 'nobody'`);
  out.push("the right one: signed in as " + await txt("who"));
  await q(`location.reload()`); await page.sleep(300);
  await wait(`document.querySelector('#visits')?.textContent != 'visit 0'`);
  await wait(`document.querySelector('#who')?.textContent != 'nobody'`, 60);
  out.push("after a reload: " + await txt("visits") + ", still signed in as " + await txt("who"));
  return out;
};
