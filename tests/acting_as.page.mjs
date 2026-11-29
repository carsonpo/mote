// The page of tests/acting_as/app.mote in a browser: the banner while support acts as ada,
// through a change of address and a reload, with the page trying to be rid of it; a write
// refused; and the banner's own button, which ends it.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const settle = async (id, has) => {
    for (let i = 0; i < 100 && !(await text(id)).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  const banner = () =>
    q(`(()=>{const b=document.querySelector('[data-mote-acting]');if(!b)return 'none';const r=b.getBoundingClientRect();const s=getComputedStyle(b);return JSON.stringify({text:b.firstChild.textContent,button:b.querySelector('button')?.textContent,top:Math.round(r.top),wide:Math.round(r.width)==innerWidth,shown:r.height>0&&s.display!='none'&&s.visibility!='hidden'&&s.opacity=='1',position:s.position,inMarkup:!!b.closest('body')})})()`);
  const waitBanner = async (there) => {
    for (let i = 0; i < 100 && ((await banner()) != "none") != there; i++) await page.sleep(50);
    return banner();
  };

  out.push("-- before anyone acts");
  await page.click("#enter");
  out.push("who: " + (await settle("who", "support@")));
  out.push("the banner: " + (await banner()));
  out.push("auth.acting: " + (await text("acting")));
  out.push("the page asked nothing about acting (no mark, no call): " + (await q(`!document.cookie.includes('mote_acting')`)));

  out.push("-- support acts as ada");
  await page.click("#act");
  out.push("who: " + (await settle("who", "ada@")));
  out.push("the banner: " + (await waitBanner(true)));
  out.push("auth.acting: " + (await settle("acting", "ada@")));
  out.push("the page's live values are ada's: " + (await settle("notes", "ada's own")));
  out.push("the cookie a script can read is a mark, not the acting: " + (await q(`document.cookie`)));

  out.push("-- another address of the app");
  await page.click("#other");
  out.push("where: " + (await settle("where", "other")));
  out.push("the banner: " + (await banner()));

  out.push("-- the page tries to be rid of it");
  await q(`document.querySelector('[data-mote-acting]').remove()`);
  await page.sleep(100);
  out.push("taken out of the page: " + (await banner()));
  await q(`document.querySelector('[data-mote-acting]').style.display='none'`);
  await page.sleep(100);
  out.push("hidden by a style of its own: " + JSON.parse(await banner()).shown);
  await q(`(()=>{const b=document.querySelector('[data-mote-acting]');b.style.cssText='position:static;opacity:0;height:0';b.hidden=true})()`);
  await page.sleep(100);
  out.push("restyled and marked hidden: " + (await banner()));
  await q(`document.querySelector('[data-mote-acting]').hidePopover()`);
  await page.sleep(100);
  out.push("its popover closed: it is shown still: " + JSON.parse(await banner()).shown);
  await q(`document.body.replaceChildren()`);
  await page.sleep(100);
  out.push("the whole body emptied: " + JSON.parse(await banner()).shown);

  out.push("-- a reload");
  await page.reload();
  out.push("who: " + (await settle("who", "ada@")));
  out.push("the banner: " + (await waitBanner(true)));
  out.push("auth.acting: " + (await settle("acting", "ada@")));
  out.push("where: " + (await text("where")));

  out.push("-- a write, while only looking");
  await page.click("#write");
  out.push("said: " + (await settle("said", "looking")));
  out.push("ada's notes are as they were: " + (await text("notes")));

  out.push("-- the banner's End");
  await q(`document.querySelector('[data-mote-acting] button').click()`);
  for (let i = 0; i < 100 && !(await text("who")).includes("really themselves"); i++) await page.sleep(50);
  out.push("who: " + (await text("who")));
  out.push("the banner: " + (await waitBanner(false)));
  out.push("auth.acting: " + (await text("acting")));
  out.push("the mark is gone: " + (await q(`!document.cookie.includes('mote_acting')`)));
  out.push("the page's live values are support's own: " + (await settle("notes", "notes")));
  await page.click("#write");
  out.push("a write, as oneself: " + (await settle("said", "written")));
  return out;
};
