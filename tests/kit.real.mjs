// The kit example: Mote's own components, icons, assets, breakpoints and
// schemes, used the way a person would.
const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;

export default async (page) => {
  const out = [];
  await page.size(1200, 900);
  const wait = async (js, tries = 60) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  const press = (label) => page.eval(`[...document.querySelectorAll('button')].find(b=>b.textContent.trim()==${JSON.stringify(label)}).click()`);
  await wait(`!!document.querySelector('#said')`);

  // Only what the page names is in it.
  const html = await page.eval(`document.documentElement.outerHTML`);
  out.push("icons in the page: " + (await page.eval(`document.querySelectorAll('svg').length`)) + "; one it does not name is not: " + !html.includes("M10.268 21a2 2 0 0 0 3.464 0"));
  out.push("the picture is from assets/ by a hashed name, with its size: " + (await page.eval(`(()=>{const i=document.querySelector('img');return /assets\\/badge\\.[0-9a-f]{8}\\.png$/.test(i.src)+" "+i.getAttribute("width")+" "+i.naturalWidth})()`)));

  // Fields write back.
  out.push("to begin: " + (await page.eval(text("#said"))));
  await page.click("#name");
  await page.type("!");
  await page.click("[role=switch]");
  await page.eval(`document.querySelector('input[type=checkbox]').click()`);
  await page.eval(`(()=>{const s=document.querySelector('select');s.value="Plum";s.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await page.eval(`document.querySelectorAll('input[type=radio]')[1].click()`);
  await page.sleep(100);
  out.push("after typing and clicking: " + (await page.eval(text("#said"))));
  await page.eval(`(()=>{const s=document.querySelector('input[type=range]');s.value=75;s.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await page.sleep(100);
  out.push("the slider at 75: " + (await page.eval(text("#level"))) + ", the bar " + (await page.eval(`document.querySelector('[role=progressbar]').firstChild.style.width`)));

  // Tabs, a toggle, an accordion.
  await press("Team");
  await page.sleep(50);
  out.push("tabs: " + (await page.eval(text("#tab"))) + " selected=" + (await page.eval(`document.querySelector('[role=tab][aria-selected=true]').textContent`)));
  await page.eval(`document.querySelector('summary').click()`);
  out.push("accordion open: " + (await page.eval(`document.querySelector('details').open`)));

  // A dialog: opened as a modal, closed by Escape, and by its button after an action.
  await press("Open a dialog");
  await page.sleep(100);
  out.push("dialog: open " + (await page.eval(`document.querySelector('dialog').open`)) + ", modal " + (await page.eval(`document.querySelector('dialog').matches(':modal')`)));
  await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await page.sleep(100);
  out.push("  Escape closes it: " + !(await page.eval(`document.querySelector('dialog').open`)));
  await press("Open a dialog");
  await page.sleep(100);
  await press("Save");
  await page.sleep(100);
  out.push("  opened again (so the page knew it had closed), Save: " + (await page.eval(text("#saved"))) + ", open " + (await page.eval(`document.querySelector('dialog').open`)));

  // Floating things. A menu opens beside its button, an item acts and closes it.
  const open = (sel) => page.eval(`(()=>{const p=document.querySelector('${sel}').nextElementSibling;return p.matches(':popover-open')})()`);
  const box = (js) => page.eval(`(()=>{const r=(${js}).getBoundingClientRect();return [Math.round(r.left),Math.round(r.top),Math.round(r.right),Math.round(r.bottom)]})()`);
  await page.eval(`document.querySelector('#floated').scrollIntoView({block:"center"})`);
  await page.sleep(100);
  await page.click("#options");
  await page.sleep(150);
  const [b, m] = [await box(`document.querySelector('#options')`), await box(`document.querySelector('#options').nextElementSibling`)];
  out.push("a press on Options opens its menu: " + (await open("#options")) + ", against it (under, or over where there is no room under) and in line with its left: " + ((Math.abs(m[1] - b[3] - 6) < 2 || Math.abs(b[1] - m[3] - 6) < 2) && Math.abs(m[0] - b[0]) < 2) + (process.env.VERBOSE ? ` (${b} / ${m})` : ""));
  await page.click("[role=menuitem]:nth-of-type(2)");
  await page.sleep(100);
  out.push("  an item pressed: " + (await page.eval(text("#floated"))).split(" · ")[0] + ", menu open " + (await open("#options")));
  await page.click("#options");
  await page.sleep(100);
  await page.click("#said");
  await page.sleep(100);
  out.push("  opened again, a press elsewhere closes it: " + !(await open("#options")));
  // A popover; a tip on hover; a toast.
  await page.click("#about");
  await page.sleep(100);
  out.push("a popover: " + (await open("#about")) + ", " + (await page.eval(`document.querySelector('#about').nextElementSibling.textContent.slice(0,9)`)));
  await page.click("#about");
  await page.sleep(100);
  const tip = await box(`document.querySelector('#tipped')`);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: (tip[0] + tip[2]) / 2, y: (tip[1] + tip[3]) / 2 });
  await page.sleep(150);
  const over = await box(`document.querySelector('[role=tooltip]')`);
  out.push("the pointer over a button shows its tip above it: " + (await page.eval(`document.querySelector('[role=tooltip]').matches(':popover-open')`)) + " " + (over[3] <= tip[1]) + ", \"" + (await page.eval(`document.querySelector('[role=tooltip]').textContent`)) + "\"");
  await page.click("#tipped");
  await page.sleep(300);
  out.push("pressed, a toast: " + (await page.eval(`document.querySelector('[role=status]')?.textContent ?? "(none)"`)) + ", showing " + (await page.eval(`!!document.querySelector('[role=status]')?.matches(':popover-open')`)));
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5 });
  // A combobox: typed into, narrowed, picked. Pages turned.
  await page.click("[role=combobox]");
  await page.sleep(100);
  await page.eval(`document.querySelector('[role=combobox]').nextElementSibling.querySelector('input').focus()`);
  await page.type("li");
  await page.sleep(100);
  out.push("combobox, \"li\" typed: " + (await page.eval(`[...document.querySelectorAll('[role=option]')].map(e=>e.textContent).join(" ")`)));
  await page.click("[role=option]:nth-of-type(2)");
  await page.sleep(100);
  await page.eval(`document.querySelector('[title=Next]').click()`);
  await page.sleep(100);
  out.push("  picked, and the next page: " + (await page.eval(text("#floated"))));

  // The scheme: told, kept, and there before the page draws next time.
  await page.eval(`scrollTo(0, 0)`);
  await page.sleep(100);
  const bg = `getComputedStyle(document.body).backgroundColor+" / "+getComputedStyle(document.querySelector('#said')).color`;
  const first = await page.eval(bg);
  await page.click("#scheme");
  await page.sleep(100);
  const second = await page.eval(bg);
  out.push("the scheme button changes the colours: " + (first != second) + ", and says " + (await page.eval(`document.querySelector('#scheme').textContent`)));
  await page.reload();
  await wait(`!!document.querySelector('#said')`);
  out.push("after a reload it is still so: " + ((await page.eval(bg)) == second) + " (" + (await page.eval(`document.documentElement.dataset.scheme`)) + ")");
  if (process.env.SHOT) await page.shot(process.env.SHOT + "-desktop.png");

  // A phone's width: one column, less padding, and the page knows.
  await page.size(390, 800);
  await page.sleep(150);
  out.push("at 390 wide: " + (await page.eval(text("#width"))) + ", the cards in " + (await page.eval(`getComputedStyle(document.querySelector('#said').closest('div[class]').parentElement.parentElement).gridTemplateColumns.split(" ").length`)) + " column");
  if (process.env.SHOT) await page.shot(process.env.SHOT + "-phone.png");
  await page.size(1200, 900);
  await page.sleep(100);
  out.push("at 1200 wide: " + (await page.eval(text("#width"))));
  return out;
};
