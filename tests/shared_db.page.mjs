// A page of each app, in two browsers: a customer in the customers' app (port 5873), and
// someone at the shop in the shop's app (5872). Neither page is reloaded, and neither app
// calls the other: each list follows what the other app wrote in the database they share.
//   node tests/real.mjs http://localhost:5873/ tests/shared_db.page.mjs
export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const texts = (p, selector) => p.eval(`[...document.querySelectorAll(${JSON.stringify(selector)})].map(e => e.textContent)`);
  // Waits until a page's list is `want`; says how it stands if it never is.
  const follows = async (p, selector, want) => {
    let got = [];
    for (let i = 0; i < 60; i++) {
      got = await texts(p, selector);
      if (JSON.stringify(got) == JSON.stringify(want)) return "yes";
      await sleep(50);
    }
    return `no: ${JSON.stringify(got)}`;
  };
  const shop = await page.another("http://localhost:5872/");
  await sleep(300);
  await page.click("#join");
  await shop.click("#join");
  for (let i = 0; i < 60 && ((await texts(page, "#who"))[0] != "customer: cy" || (await texts(shop, "#who"))[0] != "staff: pat"); i++) await sleep(50);
  out.push(`who is signed in, in each: ${JSON.stringify([...(await texts(page, "#who")), ...(await texts(shop, "#who"))])}`);
  // (What the driver left: Ada's chair, which the shop made ready, and Bo's table and stool.)
  out.push(`the shop's page lists every order there is: ${await follows(shop, ".order", ["a chair: ready", "a table: new", "a stool: new"])}`);
  out.push(`the customer's page lists none: theirs are their own: ${await follows(page, ".order", [])}`);
  await page.click("#order");
  out.push(`the customer orders a chair: their own page lists it: ${await follows(page, ".order", ["a chair: new"])}`);
  out.push(`the shop's page, not reloaded, has it too: ${await follows(shop, ".order", ["a chair: ready", "a table: new", "a stool: new", "a chair: new"])}`);
  // The shop says the newest order is ready.
  await shop.eval(`[...document.querySelectorAll(".ready")].at(-1).click()`);
  out.push(`the shop says it is ready: the customer's page, not reloaded, says so: ${await follows(page, ".order", ["a chair: ready"])}`);
  out.push(`the price list the customers' app only reads is on its page: ${JSON.stringify(await texts(page, ".price")) == JSON.stringify(await texts(shop, ".price")) && (await texts(page, ".price")).length > 0}`);
  return out;
};
