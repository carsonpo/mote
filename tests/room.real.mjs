// Storage that stays (tests/room/app.mote): `db.persist`, `db.persisted` and `db.room`; a disk (the site's share of
// it, held to 30 MB here) found full by `fs.write`, `db.set`, `sql` and a local model, each with the kind "full" and
// what was there before still there; a database the browser closed behind the page's back; and `persist` states in
// a page that is killed the moment it was touched, and in one whose storage is full.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const said = () => q(`document.querySelector('#said').textContent`);
  const until = async (js) => { for (let i = 0; i < 200 && !(await q(js)); i++) await page.sleep(50); };
  const press = async (id) => { await page.click("#" + id); await until(`document.querySelector('#said').textContent`); return said(); };
  const origin = await q("location.origin");
  const kept = () => q(`document.querySelector('#kept-state').textContent`);

  // ---- asked, and read without asking.
  out.push("before it is asked: " + (await press("look")));
  await page.send("Browser.setPermission", { permission: { name: "persistent-storage" }, setting: "denied", origin });
  out.push("the browser says no: " + (await press("ask")) + "; " + (await press("look")));
  await page.send("Browser.setPermission", { permission: { name: "persistent-storage" }, setting: "granted", origin });
  out.push("the browser says yes: " + (await press("ask")) + "; " + (await press("look")));
  await page.send("Storage.overrideQuotaForOrigin", { origin, quotaSize: 30 * 1048576 });
  // (How much is left is the browser's own round figure: Chrome says ten gigabytes whatever there is.)
  out.push("room: " + (await press("room")));

  // ---- a full disk.
  out.push("a file of 1 MB: " + (await press("kept")));
  out.push("40 MB over it: " + (await press("over")));
  out.push("40 MB in a new one: " + (await press("fresh")));
  out.push("what is there: " + (await press("there")));
  out.push("db.set of 40 MB: " + (await press("put")) + "; then a word: " + (await press("small")));
  out.push("a row of 1 MB: " + (await press("row")) + "; a row of 40 MB: " + (await press("rows")) + "; " + (await press("count")));
  out.push("another of 1 MB: " + (await press("row")) + "; " + (await press("count")));
  out.push("a local model's row of 40 MB: " + (await press("model")) + "; " + (await press("models")));
  await page.reload();
  out.push("after a reload: " + (await press("count")) + "; " + (await press("models")) + "; " + (await press("there")) + "; " + (await press("small")));

  // ---- a database closed by the browser, as a phone does to a page it kept in the background.
  await q(`(()=>{const real=IDBDatabase.prototype.transaction;let once=1;IDBDatabase.prototype.transaction=function(...a){if(once){once=0;this.close()}return real.apply(this,a)}})()`);
  out.push("the database was closed: " + (await press("small")));

  // ---- `persist`, in a page killed the moment it was touched (its process ends: nothing more of it runs).
  await page.click("#shoot"); await page.click("#shoot"); await page.click("#shoot");
  page.send("Page.crash");
  await page.sleep(500);
  await page.send("Page.navigate", { url: origin + "/" });
  await until(`document.querySelector('#kept-state')`);
  out.push("pressed three times and killed at once, then opened again: " + (await kept()));
  await q(`(()=>{const e=document.querySelector('#draft');e.value="typed";e.dispatchEvent(new Event("input",{bubbles:true}));Object.defineProperty(document,"hidden",{value:true});document.dispatchEvent(new Event("visibilitychange"))})()`);
  out.push("typed, and hidden in the same breath: " + (await q(`localStorage.getItem("draft")`)));

  // ---- and with its storage full, the page still opens, and says what it could not keep.
  await q(`(()=>{localStorage.clear();let s="x".repeat(1<<20);for(let i=0;s.length;i++)try{localStorage.setItem("fill"+i,s)}catch{s=s.slice(0,s.length>>1)}})()`);
  await page.reload();
  out.push("a full localStorage: " + ((await q(`!!document.querySelector('#kept-state')`)) ? "opened, " + (await kept()) : "a blank page"));
  return out;
};
