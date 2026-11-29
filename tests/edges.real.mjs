// `app … edges=cover` (tests/edges/app.mote), on a phone with a notch (59 at the top) and a home bar (34 at the
// bottom), which the browser is told it has: what each part leaves free. Run a second time without the word, where
// the kit leaves nothing. (The page's own lengths say the same both times here: this browser gives the insets it was
// told whatever the page's head says. A phone gives 0 without the word.)
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  await page.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  const told = await page.send("Emulation.setSafeAreaInsetsOverride", { insets: { top: 59, bottom: 34, left: 0, right: 0 } });
  if (told.error) out.push("this browser cannot be told of a notch: " + told.error.message);
  await page.reload();
  await page.sleep(300);
  out.push("the page's head: " + (await q(`document.querySelector('meta[name=viewport]').content`)));
  const pad = (sel) => q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});if(!e)return "not there";const c=getComputedStyle(e);return [c.paddingTop,c.paddingRight,c.paddingBottom,c.paddingLeft].join(" ")})()`);
  const open = async (id, sel, name) => {
    await page.click("#" + id);
    await page.sleep(500);
    out.push(`${name}: ${await pad(sel)}`);
    await page.reload();
    await page.sleep(300);
  };
  out.push("its own: " + (await pad("#page")) + "; its bar: " + (await pad("#bar")));
  await open("bottom", "dialog[open]", "a sheet from the bottom");
  await open("right", "dialog[open]", "a sheet from the right");
  await open("parts", "dialog[open]", "a sheet in parts, from the bottom");
  await open("drawer", "dialog[open]", "a drawer");
  await open("alert", "dialog[open] > div", "an alert");
  await page.click("#dialog"); await page.sleep(300);
  out.push("a dialog's most height: " + (await q(`getComputedStyle(document.querySelector('dialog[open]')).maxHeight`)));
  await page.reload(); await page.sleep(300);
  await open("menu", "dialog[data-mobile]", "the sidebar, on a phone");
  await page.click("#toast"); await page.sleep(400);
  const gap = (sel) => q(`Math.round(innerHeight - document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect().bottom)`);
  out.push("toast(…) stands above the bottom by " + (await gap("div[popover=manual][role=status]")));
  await page.click("#note"); await page.sleep(400);
  out.push("a Toaster's note by " + (await gap("[aria-label=Notifications]")));
  await page.send("Emulation.setDeviceMetricsOverride", { width: 1200, height: 800, deviceScaleFactor: 1, mobile: false });
  await page.reload(); await page.sleep(300);
  out.push("the sidebar, on a wide screen: " + (await pad("[data-sidebar=sidebar]")));
  return out;
};
