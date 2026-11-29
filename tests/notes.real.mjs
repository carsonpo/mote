// The notes example, used with real clicks and keys.
const items = `[...document.querySelectorAll('.item')].map(i=>i.firstChild.textContent+" ("+i.lastChild.textContent+")").join(" | ")`;
const stored = `(JSON.parse(localStorage.getItem("notes")||"[]")).map(n=>n.title+":"+n.body).join(" | ")`;

export default async (page) => {
  const out = [];
  const say = async (k, js) => out.push(k + ": " + (await page.eval(js)));
  await page.click("#new");
  await say("made", items);
  await page.click("#title");
  await page.type("!");
  await say("typed in the title", items);
  await say("title field", `document.querySelector('#title').value`);
  await page.click("#body");
  await page.type("milk eggs");
  await say("typed in the body", items);
  await say("stored", stored);
  await page.click("#new");
  await page.click("#title");
  await page.type("2");
  await say("second note", items);
  await page.reload();
  await say("after reload", items);
  await say("editor after reload", `document.querySelector('#title')?.value+" / "+document.querySelector('#body')?.value`);
  await page.click("#body");
  await page.type("x");
  await say("typed after reload", stored);
  return out;
};
