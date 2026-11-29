// A language of one's own (tests/grammar): a grammar read, a text parsed by it and worked
// out from its tree, coloured by it; a text that is wrong, one read on past its mistake, and a
// grammar that is wrong.
export default async (page) => {
  const out = [];
  const text = () => page.eval(`document.querySelector('#said').textContent`);
  const press = async (id) => { const was = await text(); await page.click("#" + id); for (let i = 0; i < 200 && (await text()) == was; i++) await page.sleep(25); return text(); };
  const ran = JSON.parse(await press("run"));
  out.push("rules: " + ran.rules);
  out.push("tree: " + ran.tree);
  out.push("worked out from the tree: " + ran.printed.join(", "));
  out.push("coloured: " + ran.colours);
  out.push("a text that is wrong: " + (await press("wrong")));
  const rec = JSON.parse(await press("recover"));
  out.push("read on past a mistake: kept " + rec.kept.join(" | ") + "; said " + rec.errors.join(" | "));
  out.push("a grammar from a file, checked at the build: " + (await press("built")));
  out.push("a grammar that is wrong: " + (await press("bad")));
  return out;
};
