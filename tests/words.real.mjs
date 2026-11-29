// The app's own words (tests/words/app.mote), as one file: the language the browser asks for,
// `t(…)` with values and a count, `fmt.*` and `time.date` in that language, the root's `lang`,
// a language chosen and kept across a reload, one the app has only some words of, `root lang=`
// over the words' language while it says one.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const all = async () => {
    const ids = ["hello", "items", "total", "lang", "number", "compact", "percent", "list", "or", "plural", "date"];
    const got = [];
    for (const id of ids) got.push(await q(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "not there"`));
    return got.join(" | ").replaceAll(" ", " ").replaceAll(" ", " ") + " | <html lang=" + (await q(`document.documentElement.lang`)) + ">";
  };
  await q(`localStorage.removeItem("mote:lang")`);
  await page.reload();
  out.push("the reader: " + (await q(`document.getElementById("reader").textContent`)) + "; the app's: " + (await q(`document.getElementById("langs").textContent`)));
  out.push("opened: " + (await all()));
  await page.click("#add");
  await page.sleep(50);
  out.push("one: " + (await q(`document.getElementById("items").textContent + " | " + document.getElementById("plural").textContent`)));
  await page.click("#add");
  await page.sleep(50);
  out.push("two: " + (await q(`document.getElementById("items").textContent + " | " + document.getElementById("plural").textContent`)));
  await page.click("#de");
  await page.sleep(50);
  out.push("Deutsch: " + (await all()));
  await page.reload();
  out.push("reloaded, kept: " + (await all()));
  await page.click("#fr");
  await page.sleep(50);
  out.push("fr-CA, the nearest, some words in English: " + (await all()));
  await page.click("#en");
  await page.sleep(50);
  out.push("English again: " + (await q(`document.getElementById("hello").textContent + " <html lang=" + document.documentElement.lang + ">"`)));
  const lang = () => q(`document.documentElement.lang`);
  // (The two buttons are below the window's foot: pressed from the page itself.)
  await q(`document.getElementById("pin").click()`);
  await page.sleep(50);
  out.push("root lang=\"la\" over the words: <html lang=" + (await lang()) + ">");
  await page.click("#de");
  await page.sleep(50);
  out.push("Deutsch chosen while it says la: " + (await q(`document.getElementById("hello").textContent`)) + " <html lang=" + (await lang()) + ">");
  await q(`document.getElementById("unpin").click()`);
  await page.sleep(50);
  out.push("root lang= none: the words' again: <html lang=" + (await lang()) + ">");
  await page.click("#en");
  await page.sleep(50);
  await q(`localStorage.removeItem("mote:lang")`);
  return out;
};
