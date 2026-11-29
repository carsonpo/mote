// `assume` + a block (tests/assume), on a line 400 ms there and back: what an action assigns
// shows at once; it stays when the call is done; it is taken back when the action fails, a
// `+=` by as much, an `=` only where nothing wrote after it.
export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const text = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? ""`);
  const all = async () => `${await text("#post-a")}; ${await text("#post-b")}; ${await text("#said")}; ${await text("#why")}`;
  const settled = async () => { for (let i = 0; i < 160; i++) { const a = await all(); await sleep(150); if (a == await all() && i > 4) return a; } return all(); };
  await fetch(process.env.A2_PROXY + "/__proxy", { method: "POST", body: JSON.stringify({ up: 200, down: 200 }) });
  out.push("at first: " + (await all()));
  await page.click("#like-a");
  await sleep(60);
  out.push("a liked, before the answer: " + (await all()));
  out.push("after it: " + (await settled()));
  await page.click("#like-b");
  await sleep(60);
  out.push("b liked, before the answer: " + (await all()));
  out.push("refused, taken back: " + (await settled()));
  // Two at once, one of them refused: the other's part stays.
  await page.click("#like-b");
  await page.click("#like-a");
  await sleep(60);
  out.push("b and a liked together, before the answers: " + (await all()));
  out.push("b's taken back, a's kept: " + (await settled()));
  await page.click("#anyway-b");
  await sleep(60);
  out.push("a refusal the action answers itself, before: " + (await all()));
  out.push("after (not taken back): " + (await settled()));
  await page.click("#next");
  await sleep(60);
  out.push("a page turned to, before: " + (await text("#said")));
  out.push("after: " + (await settled()));
  // One refused, and another write made while it was asked: the later write stands.
  await page.click("#far");
  await sleep(60);
  out.push("a page there is not, before: " + (await text("#said")));
  out.push("taken back: " + (await settled()));
  await page.click("#far");
  await sleep(40);
  await page.click("#next");
  out.push("two refused, the second made on top of the first: " + (await settled()));
  return out;
};
