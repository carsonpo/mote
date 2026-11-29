// An app with no words and its own `lang=` (tests/words/plain.mote): `<html lang>` as built,
// `root lang=` over it while it says one, and the app's again when it says none.
export default async (page) => {
  const out = [];
  const lang = () => page.eval(`document.documentElement.lang`);
  out.push("no words, app \"X\" lang=\"de\": <html lang=" + (await lang()) + ">");
  await page.click("#pin");
  await page.sleep(50);
  out.push("root lang=\"la\": <html lang=" + (await lang()) + ">");
  await page.click("#unpin");
  await page.sleep(50);
  out.push("root lang= none: <html lang=" + (await lang()) + ">");
  return out;
};
