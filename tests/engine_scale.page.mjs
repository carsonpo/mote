// The page of tests/engine_scale/names/app.mote, in a browser: the kit's Command,
// Dialog, Table and Select drawn beside a `live` list of the model Command.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const listed = () => q(`[...document.querySelectorAll('.cmd-name')].map(e => e.textContent).join(', ')`);
  for (let i = 0; i < 60 && !(await listed()).includes("help"); i++) await page.sleep(50);
  out.push("-- the page: the model's rows, live, and the kit's components of the same names");
  out.push("the live list: " + (await listed()));
  out.push("the kit's Command, Dialog, Table and Select are drawn: " + (await q(`JSON.stringify([!!document.querySelector('input[placeholder="Search"]'), !!document.querySelector('dialog'), !!document.querySelector('table'), !!document.querySelector('select, [role=combobox]')])`)));
  await page.click("#save");
  for (let i = 0; i < 60 && !(await listed()).includes("page"); i++) await page.sleep(50);
  out.push("after the page's action called a server fn: " + (await listed()));
  const logged = page.events.filter((e) => e.method == "Runtime.exceptionThrown" || (e.method == "Runtime.consoleAPICalled" && e.params.type == "error")).length;
  out.push("errors logged: " + logged);
  return out;
};
