// `shortcut`: chords heard by the whole page (tests/shortcuts/app.mote), with real keys.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  // What the page has heard since the last time this was asked.
  let told = 0;
  const heard = async () => {
    await page.sleep(40);
    const all = (await q(`document.querySelector('#heard').textContent`)).split(", ").filter(Boolean);
    const fresh = all.slice(told);
    told = all.length;
    return fresh.length ? fresh.join(", ") : "nothing";
  };
  // Whether the browser was kept from acting on the last key: asked by a listener that comes
  // after the page's own.
  await q(`addEventListener('keydown', e => window.kept = e.defaultPrevented) && 1`);
  const key = async (chord) => {
    await q(`window.kept = 'no key came'`);
    await page.key(chord);
    return `${await heard()} (${(await q(`window.kept`)) === true ? "kept from the browser" : "left to the browser"})`;
  };
  const focused = () => q(`document.activeElement.id || document.activeElement.tagName.toLowerCase()`);

  out.push(`straight after the page opens the keyboard is on: ${await focused()}`);
  out.push(`mod+z there: ${await key("Mod+z")}`);
  out.push(`mod+k: ${await key("Mod+k")}`);
  out.push(`mod+1, a call with an argument: ${await key("Mod+1")}`);
  out.push(`mod+2 and mod+3, one line with two chords: ${await key("Mod+2")}; ${await key("Mod+3")}`);
  out.push(`shift+a, statements indented under the line: ${await key("Shift+a")}`);
  out.push(`a alone: ${await key("a")}`);
  out.push(`mod+y, which no line names: ${await key("Mod+y")}`);
  await page.key("Mod+m");
  out.push(`mod+m, a line at the top of a used file: ran ${await q(`document.querySelector('#more').textContent`)} time`);
  await heard();

  // A handler that fails: `on failure` hears it.
  const failedWith = async (chord) => {
    await page.key(chord);
    await page.sleep(60);
    return q(`document.querySelector('#failed').textContent`);
  };
  out.push(`mod+b, an action that fails with \`fail\`: on failure heard "${await failedWith("Mod+b")}"`);
  await heard();

  // A field has the caret.
  await page.click("#field");
  out.push(`the caret is in: ${await focused()}`);
  out.push(`mod+z in the field: ${await key("Mod+z")}`);
  out.push(`mod+k in the field: ${await key("Mod+k")}`);
  out.push(`mod+s in the field (the line says \`fields\`): ${await key("Mod+s")}`);
  out.push(`Escape in the field: ${await key("Escape")}`);
  await page.type("x");
  out.push(`typing still types: "${await q(`document.querySelector('#field').value`)}"; heard ${await heard()}`);
  await page.click("#area");
  out.push(`mod+z in a textarea: ${await key("Mod+z")}; mod+s: ${await key("Mod+s")}`);

  // An element that takes the chord for itself.
  await page.click("#pad");
  out.push(`mod+k on an element with key= and keys="mod+k": ${await key("Mod+k")}; the element: "${await q(`document.querySelector('#pad-said').textContent`)}"`);
  out.push(`mod+z on it (not in its keys=): ${await key("Mod+z")}`);

  // A button has the keyboard: Enter is its own.
  await q(`document.querySelector('#panel').focus()`);
  out.push(`mod+k with the keyboard on a button: ${await key("Mod+k")}`);

  // Under an `if`: live while shown, and the later line wins.
  await page.click("#panel");
  out.push(`an \`if\` shows a second mod+k line: ${await key("Mod+k")}`);
  out.push(`mod+e, a line in a component drawn there: ${await key("Mod+e")}`);
  await page.click("#panel");
  out.push(`the \`if\` is gone: mod+k ${await key("Mod+k")}; mod+e ${await key("Mod+e")}`);

  // A dialog.
  await q(`document.activeElement.blur()`);
  out.push(`Enter while the dialog is closed (its line is inside it): ${await key("Enter")}`);
  await page.click("#ask");
  await page.sleep(80);
  out.push(`the dialog is open: ${await q(`document.querySelector('#dialog').open`)}, the caret in: ${await focused()}`);
  out.push(`mod+k in its field: ${await key("Mod+k")}`);
  await q(`document.activeElement.blur()`);
  out.push(`mod+k in the dialog, off the field: ${await key("Mod+k")}`);
  out.push(`mod+z, which only the page names: ${await key("Mod+z")}`);
  await q(`document.querySelector('#menu').focus()`);
  out.push(`Enter with the keyboard on the dialog's button: ${await key("Enter")}; its popover opened: ${await q(`document.querySelector('#pop').matches(':popover-open')`)}`);
  out.push(`mod+k with the popover open: ${await key("Mod+k")}`);
  out.push(`Escape, which the popover's own line hears: ${await key("Escape")}; the popover is open: ${await q(`document.querySelector('#pop').matches(':popover-open')`)}`);
  await q(`document.querySelector('#pop').hidePopover()`);
  await q(`document.activeElement.blur()`);
  out.push(`the popover closed, mod+k: ${await key("Mod+k")}`);
  out.push(`Escape, which the page's line hears but the dialog's has none: ${await key("Escape")}; the dialog is open: ${await q(`document.querySelector('#dialog').open`)}`);
  await page.click("#ask");
  await page.sleep(80);
  await q(`document.activeElement.blur()`);
  out.push(`open again, Enter: ${await key("Enter")}; the dialog is open: ${await q(`document.querySelector('#dialog').open`)}`);
  out.push(`Escape with nothing open: ${await key("Escape")}`);

  // A route.
  await page.click("#away");
  await page.sleep(80);
  await q(`document.activeElement.blur()`);
  out.push(`on the route "${await q(`document.querySelector('#where').textContent`)}": mod+j ${await key("Mod+j")}; mod+z ${await key("Mod+z")}`);
  await page.click("#home");
  await page.sleep(80);
  await q(`document.activeElement.blur()`);
  out.push(`back on "${await q(`document.querySelector('#where').textContent`)}": mod+j ${await key("Mod+j")}; mod+z ${await key("Mod+z")}`);
  return out;
};
