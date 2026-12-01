// tests/richtext/app.mote: a document made into mail in the page, in a worker and in a `server fn`
// (they must agree, byte for byte); what each edit hands `edit=`, applied to a copy with
// `richtext.apply` (the copy must follow the editor); a picture shown from `pictures=`.
export default async (page) => {
  const out = [];
  const say = (what, got) => out.push(`${what}: ${typeof got === "string" ? got : JSON.stringify(got)}`);
  const wait = async (js, tries = 100) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  const text = (id) => page.eval(`document.querySelector('#${id}').textContent`);
  await wait(`document.querySelector('#doc [data-b]')`);
  await page.click("#make");
  await wait(`document.querySelector('#server').textContent && document.querySelector('#worker').textContent`);
  say("the page's HTML and text", (await text("page")).split("\n"));
  say("in a worker", await text("worker"));
  say("in a server fn", await text("server"));
  say("the pictures it refers to", await text("refs"));
  say("a picture shown from pictures= by its ref", await page.eval(`(()=>{const i=document.querySelector('#doc figure img');return i.src.slice(0,19)+' alt='+i.alt})()`));
  say("a link to javascript: never reaches the document", await page.eval(`[...document.querySelectorAll('#doc a')].map(a=>a.getAttribute('href')).join(' ')`));
  // Edits, each one's operations applied to a copy.
  const editor = () => page.eval(`[...document.querySelectorAll('#doc [data-b]')].map(e=>e.textContent).join('|')`);
  await page.click("#doc li");
  await page.key("End");
  await page.type(" three");
  await page.key("Enter");
  await page.type("four");
  await page.key("Mod+b");
  await page.key("Shift+Home");
  await page.key("Mod+b");
  await page.key("ArrowUp");
  await page.key("Shift+ArrowUp");
  await page.key("Backspace");
  await page.key("Mod+z");
  await page.key("Mod+Shift+z");
  await page.send("Input.imeSetComposition", { text: "ü", selectionStart: 1, selectionEnd: 1 });
  await page.send("Input.insertText", { text: "ü" });
  await page.sleep(100);
  say("the editor", await editor());
  say("the copy the operations were applied to", (await text("applied")).split("\n"));
  await page.click("#make");
  await page.sleep(300);
  say("the copy's text is the editor's own, made again", (await text("page")).split("\n").slice(1).join("\n") === (await text("applied")));
  say("errors", page.errors);
  return out;
};
