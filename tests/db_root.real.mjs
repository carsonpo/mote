// `db` is the app's (tests/db_root): one store, named for the app's root, whatever route the page
// is at. First the stores an older build kept, one for each path, are moved in (the root's own
// keys win; of the others, the first by name); another app's under a folder of its own is let be.
// Then a record written at `/signup` is read at `/account`, and the other way.
export default async (page) => {
  const out = [];
  const say = (line) => out.push(line);
  const text = (id) => page.eval(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "(none)"`);
  const until = async (js, ms = 8000) => {
    for (let waited = 0; waited < ms; waited += 50) {
      if (await page.eval(js).catch(() => false)) return true;
      await page.sleep(50);
    }
    return false;
  };
  const names = () => page.eval(`indexedDB.databases().then(l=>l.map(d=>d.name).sort().join(" "))`);
  const go = async (path) => {
    await page.send("Page.navigate", { url: new URL(path, await page.eval("location.href")).href });
    await until(`document.getElementById("page") != null && location.pathname == ${JSON.stringify(path)}`);
  };
  // What an older build would have left: a store for each path a page was opened at.
  const made = (name, rows) => `new Promise((ok,no)=>{const q=indexedDB.open(${JSON.stringify(name)},1);q.onupgradeneeded=()=>q.result.createObjectStore("kv");q.onerror=()=>no(q.error);q.onsuccess=()=>{const d=q.result,t=d.transaction("kv","readwrite"),s=t.objectStore("kv");for(const[k,v]of Object.entries(${JSON.stringify(rows)}))s.put(v,k);t.oncomplete=()=>{d.close();ok(1)}}})`;

  await until(`document.getElementById("page") != null`);
  say("opened at: " + (await text("path")) + ", " + (await text("page")));
  await page.eval(made("mote:/", { who: "root", c: 3 }));
  await page.eval(made("mote:/account", { who: "account", b: 2 }));
  await page.eval(made("mote:/signup", { who: "signup", a: 1, b: "signup" }));
  await page.eval(made("mote:/other/", { mine: "other app" }));
  await page.eval(made("mote:/other/inbox", { mine: "other app's route" }));
  say("an older build left: " + (await names()));
  await page.click("#load");
  await until(`document.getElementById("got").textContent != "not read"`);
  say("read at /signup: who=" + (await text("got")) + " | " + (await text("all")));
  await until(`indexedDB.databases().then(l=>!l.some(d=>d.name=="mote:/signup"||d.name=="mote:/account"))`);
  say("the old stores are gone, another app's are not: " + (await names()));

  await page.click("#save");
  await until(`document.getElementById("got").textContent == "saved"`);
  await go("/account");
  await page.click("#load");
  await until(`document.getElementById("got").textContent != "not read"`);
  say("written at /signup, read at /account: " + (await text("got")));
  await page.click("#save");
  await until(`document.getElementById("got").textContent == "saved"`);
  await go("/signup");
  await page.click("#load");
  await until(`document.getElementById("got").textContent != "not read"`);
  say("written at /account, read at /signup: " + (await text("got")));
  say("stores now: " + (await names()));
  return out;
};
