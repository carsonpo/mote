// tests/drawer/edges.mote, on a phone with a notch (59) and a home bar (34): what the drawers leave free.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const box = (id) => q(`(()=>{const r=document.getElementById("${id}").getBoundingClientRect();return Math.round(r.top)+" to "+Math.round(r.bottom)})()`);
  await page.size(390, 844);
  const told = await page.send("Emulation.setSafeAreaInsetsOverride", { insets: { top: 59, bottom: 34, left: 0, right: 0 } });
  if (told.error) out.push("this browser cannot be told of a notch: " + told.error.message);
  await page.reload();
  await page.sleep(300);
  out.push(`at its peek of 64, above the bar: ${await box("sheet")}; its header ${await box("head")}`);
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/e1.png");
  await page.touch([{ at: "#head" }]);
  await page.sleep(600);
  out.push(`open, as tall as it may be: ${await box("sheet")}; its list ends above the bar: ${await box("list")}`);
  out.push(`under the bar it is the sheet, to ${await q(`document.getElementById("sheet").firstElementChild.getBoundingClientRect().bottom`)}`);
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/e2.png");
  await q(`document.getElementById("close").click()`);
  await page.sleep(500);
  await page.click("#modal");
  await page.sleep(600);
  out.push(`the modal one, all the way in: ${await box("box")}; what it holds ${await box("inbox")}`);
  await page.send("Emulation.setSafeAreaInsetsOverride", { insets: { top: 0, bottom: 21, left: 59, right: 59 } });
  await page.size(844, 390);
  await page.reload();
  await page.sleep(300);
  out.push(`on its side: ${await box("sheet")}; its header from ${await q(`document.getElementById("head").getBoundingClientRect().left`)}`);
  return out;
};
