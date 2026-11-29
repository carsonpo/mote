// Local models in two windows of one origin at once (tests/tabs/app.mote). The
// second window is a frame of the same page: its own script, its own SQLite
// worker, the same private files. Each must see what the other wrote, and its
// resources must follow; neither may lose a write of the other's.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, n = 120) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); return q(js); };
  // A window by its name: the page itself, or the frame in it.
  const doc = { one: "document", two: "document.querySelector('#two').contentDocument" };
  const txt = (w, id) => q(`${doc[w]}.querySelector('#${id}').textContent`);
  const press = async (w, button, said) => {
    if (said != undefined) await q(`(d => { const i = d.querySelector('#said'); i.value = ${JSON.stringify(said)}; i.dispatchEvent(new Event('input', {bubbles: true})); })(${doc[w]})`);
    await q(`${doc[w]}.querySelector('#${button}').click()`);
  };
  const both = async (want) => {
    await wait(`${doc.one}.querySelector('#list').textContent == ${JSON.stringify(want)} && ${doc.two}.querySelector('#list').textContent == ${JSON.stringify(want)}`);
    return `one sees "${await txt("one", "list")}" (${await txt("one", "count")}), two sees "${await txt("two", "list")}" (${await txt("two", "count")})${(await txt("one", "why")) + (await txt("two", "why")) ? ` FAILED: ${await txt("one", "why")} ${await txt("two", "why")}` : ""}`;
  };
  await wait(`document.querySelector('#count').textContent == '0'`);
  await press("one", "add", "a");
  await wait(`document.querySelector('#list').textContent == 'a'`);
  out.push(`the first window adds a row: "${await txt("one", "list")}"`);
  await q(`document.body.appendChild(Object.assign(document.createElement('iframe'), {id: 'two', src: location.href})) && 1`);
  await wait(`${doc.two}?.querySelector('#count')?.textContent == '1'`);
  out.push(`a second window opens while the first is open: ${await both("a")}`);
  await press("two", "add", "b");
  out.push(`the second adds a row: ${await both("a b")}`);
  await press("one", "add", "c");
  out.push(`the first adds one: ${await both("a b c")}`);
  await press("two", "pair", "d");
  out.push(`the second adds two as one (atomic): ${await both("a b c d1 d2")}`);
  // Turn and turn about, as fast as they go: no write of either is lost.
  for (let i = 0; i < 6; i++) {
    await press(i % 2 ? "one" : "two", "add", `r${i}`);
    await press(i % 2 ? "two" : "one", "add", `s${i}`);
  }
  await wait(`${doc.one}.querySelector('#count').textContent == '17' && ${doc.two}.querySelector('#count').textContent == '17'`);
  const lists = [await txt("one", "list"), await txt("two", "list")];
  out.push(`twelve more, the two taking turns with no pause: ${await txt("one", "count")} and ${await txt("two", "count")} rows; the same list in both: ${lists[0] == lists[1]}; every one there: ${[0, 1, 2, 3, 4, 5].every((i) => lists[0].includes(`r${i}`) && lists[0].includes(`s${i}`))}`);
  // A write made around the models (`sql.run`) tells no resource, here or there; the next write shows it in both.
  await press("two", "clear");
  out.push(`the second removes every row: ${await both("")}`);
  await press("one", "raw", "x");
  await page.sleep(300);
  await press("two", "add", "y");
  out.push(`a row written with sql.run in the first, then one added in the second: ${await both("x y")}`);
  // The second window goes; the first works on, and what both wrote is still there after a reload.
  await q(`document.querySelector('#two').remove()`);
  await press("one", "add", "z");
  await wait(`document.querySelector('#list').textContent == 'x y z'`);
  out.push(`the second window is closed, and the first adds a row: "${await txt("one", "list")}"`);
  await page.reload();
  await wait(`document.querySelector('#count')?.textContent == '3'`);
  out.push(`after a reload: "${await txt("one", "list")}"`);
  return out;
};
