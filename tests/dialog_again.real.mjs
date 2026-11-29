// A dialog closed and opened again at once, many times, each way a dialog is closed. The
// page is kept busy across the closing and the opening, so that the closing's `close` event
// (a task of its own) is still to come when the opening is done.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const click = (id) => `document.getElementById(${JSON.stringify(id)}).click()`;
  const tick = `await Promise.resolve();await Promise.resolve();await Promise.resolve();`;
  const ends = async (want) => {
    await page.sleep(60);
    return q(`(()=>{const d=document.getElementById("box").open,s=document.getElementById("says").textContent;return d===${want} && s===${want ? '"open"' : '"shut"'}})()`);
  };
  // `close` is what closes it, `times` how often; whether it was open, and said so, every time after.
  const round = async (name, close, times = 40) => {
    let right = 0;
    for (let i = 0; i < times; i++) {
      await q(`(async()=>{const d=document.getElementById("box");if(!d.open){${click("show")};${tick}}${close};${tick}${click("show")};${tick}})()`);
      if (await ends(true)) right++;
    }
    out.push(`${name}, and opened again at once: open after ${right} of ${times}`);
    await q(`(async()=>{${click("shut")};${tick}})()`);
    out.push(`  shut then, and it stays so: ${await ends(false)}`);
  };
  await round("the page's flag", click("off"));
  await round("close()", click("inside"));
  await round("the dialog's own close", `d.close()`);
  await round("a press outside it", `d.dispatchEvent(new MouseEvent("click",{bubbles:true}))`);
  // Closed, opened and closed again before either is told of: it is shut.
  let shut = 0;
  for (let i = 0; i < 20; i++) {
    await q(`(async()=>{const d=document.getElementById("box");if(!d.open){${click("show")};${tick}}${click("off")};${tick}${click("show")};${tick}${click("inside")};${tick}})()`);
    if (await ends(false)) shut++;
  }
  out.push(`closed, opened, closed: shut after ${shut} of 20`);
  // Real keys: Escape, then the button by the keyboard, with the page slowed so that the event is late.
  await page.send("Emulation.setCPUThrottlingRate", { rate: 6 });
  let keys = 0;
  for (let i = 0; i < 10; i++) {
    await q(`(async()=>{const d=document.getElementById("box");if(!d.open){${click("show")};${tick}}})()`);
    await page.key("Escape");
    await q(`(async()=>{${click("show")};${tick}})()`);
    if (await ends(true)) keys++;
  }
  await page.send("Emulation.setCPUThrottlingRate", { rate: 1 });
  out.push(`Escape, and opened again: open after ${keys} of 10`);
  // Real presses: the button that opens it, Enter in a field that closes it (the keyboard goes
  // back to the button as the key is still going down): shut, and the Enter pressed nothing more.
  for (const field of ["flag", "closer"]) {
    await q(`${click("shut")}`);
    const before = Number(await q(`document.getElementById("opened").textContent`));
    let shutBy = 0;
    for (let i = 0; i < 5; i++) {
      await q(`document.getElementById("show").focus()`);
      await page.key("Enter");
      await page.sleep(60);
      await q(`document.getElementById("${field}").focus()`);
      await page.key("Enter");
      if (await ends(false)) shutBy++;
    }
    out.push(`opened by Enter on its button, shut by Enter in a field (${field}): shut after ${shutBy} of 5, opened ${Number(await q(`document.getElementById("opened").textContent`)) - before} times, the keyboard on ${await q(`document.activeElement.id`)}`);
  }
  return out;
};
