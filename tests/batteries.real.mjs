// The batteries as files of the build (tests/batteries/app.mote): what the page holds, what it
// asks for and when, that the answers are right, that a file that cannot be fetched fails the
// call and the next call fetches it, and that an installed app has them with the server gone.
// Opened from a file (the `--single` build), that everything is inside the page. PHASE=ahead
// and PHASE=start: the same in pages drawn ahead (tests/batteries_ahead, tests/batteries_start).
//
// MOTE_SERVER_PID: the server to stop. BROKEN: a second server's address, whose build has lost
// its zip battery; BROKEN_DIR and WHOLE_DIR: that build's folder, and the whole one's.
import { copyFileSync, readdirSync, readFileSync, existsSync } from "node:fs";
import { join } from "node:path";

export default async (page) => {
  const out = [];
  const until = async (js, what, p = page) => {
    for (let i = 0; i < 200; i++) {
      if (await p.eval(js)) return;
      await p.sleep(25);
    }
    out.push("never: " + what);
  };
  // (A press on a thing once it is there: a page just opened may not have drawn it yet.)
  const press = async (sel, p = page) => {
    await until(`!!document.querySelector(${JSON.stringify(sel)})`, sel + " drawn", p);
    await p.click(sel);
  };
  // The batteries' files the page itself has asked for, by name and in order (no hash: it
  // changes with the battery).
  const asked = (p = page) =>
    p.eval(`performance.getEntriesByType("resource").map(e=>/assets\\/([a-z0-9]+)\\.[0-9a-f]{8}\\.(wasm|js)$/.exec(e.name)).filter(Boolean).map(m=>m[1]+"."+m[2]).join(" ")||"nothing"`);
  const words = (sel, p = page) => p.eval(`(document.querySelector(${JSON.stringify(sel)})?.innerText??"(not drawn)").replace(/\\s+/g," ").trim()`);
  const doc = async (p = page) => {
    await until(`!!document.querySelector("#md a")&&!!document.querySelector("#md pre span")`, "the Markdown drawn", p);
    return p.eval(`(()=>{const m=document.querySelector("#md"),a=m.querySelector("a");return "h1 "+JSON.stringify(m.querySelector("h1")?.innerText)+", a link to "+a?.getAttribute("href")+" "+JSON.stringify(a?.innerText)+", code "+JSON.stringify(m.querySelector("pre")?.innerText.trim())+" in "+m.querySelectorAll("pre span").length+" coloured parts"})()`);
  };
  // The batteries' files the page has asked for, each with what asked (`link`: its head's preload).
  const how = () => page.eval(`performance.getEntriesByType("resource").map(e=>[/assets\\/([a-z0-9]+)\\.[0-9a-f]{8}\\.(wasm|js)$/.exec(e.name),e.initiatorType]).filter(m=>m[0]).map(m=>m[0][1]+"."+m[0][2]+" ("+m[1]+")").sort().join(" ")||"nothing"`);
  // A page drawn ahead, whose route draws Markdown (tests/batteries_ahead).
  if (process.env.PHASE == "ahead") {
    await page.send("Page.enable");
    // (What the script's own drawing held at the moment it took the first one's place.)
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `new MutationObserver(()=>{if(self.__first&&!document.getElementById("mote-ahead")&&self.__at===undefined)self.__at=!!document.querySelector("#md a")&&!!document.querySelector("#md pre span");if(document.getElementById("mote-ahead"))self.__first=1}).observe(document,{childList:true,subtree:true})` });
    await page.send("Page.navigate", { url: process.env.AHEAD + "doc" });
    await until(`self.__at!==undefined`, "the script's drawing in place");
    out.push("drawn ahead, opened at the doc: when the script's drawing took the first one's place it had the link and the coloured code: " + (await page.eval(`self.__at`)) + "; " + (await doc()));
    out.push("the page asked for: " + (await how()));
    await press("#home");
    await until(`!!document.querySelector("#plain")`, "home");
    await press("#doc");
    out.push("to home and back, drawn by the page: " + (await doc()) + "; asked for: " + (await how()));
    await page.send("Page.navigate", { url: process.env.AHEAD });
    await until(`!!document.querySelector("#plain")&&!document.getElementById("mote-ahead")`, "home");
    out.push("opened at home: " + (await words("#plain")) + "; asked for: " + (await how()));
    return out;
  }
  // A page whose own line runs a pattern, drawn ahead (tests/batteries_start).
  if (process.env.PHASE == "start") {
    await until(`!document.getElementById("mote-ahead")&&!!document.querySelector("#digits")`, "the page's own drawing");
    out.push("a page whose own line runs a pattern: " + (await words("#digits")) + "; asked for: " + (await how()));
    await press("#more");
    out.push("pressed: " + (await words("#digits")));
    return out;
  }
  const single = (await page.eval(`location.protocol`)) == "file:";
  if (single) {
    const dir = process.env.SINGLE_DIR;
    const html = readFileSync(join(dir, "index.html"), "utf8");
    out.push("--single: one file, with no assets beside it: " + !existsSync(join(dir, "assets")) + "; it names no battery's file: " + !/assets\/[a-z0-9]+\.[0-9a-f]{8}\.wasm/.test(html) + "; it is over 150 KB: " + (html.length > 150000));
    await press("#doc");
    out.push("opened from a file, the doc: " + (await doc()));
    await press("#pattern");
    await until(`!!document.querySelector("#year")`, "the year drawn");
    out.push("the pattern: " + (await words("#year")));
    await press("#zip");
    await press("#pack");
    await until(`document.querySelector("#packed").innerText!=""`, "packed");
    out.push("the pack: " + (await words("#packed")));
    out.push("fetched: " + (await asked()));
    return out;
  }
  const html = await page.eval(`fetch("./").then(r=>r.text())`);
  out.push("the page names its batteries' files: " + ["zip", "syntax", "re"].map((n) => n + " " + new RegExp(`assets/${n}\\.[0-9a-f]{8}\\.wasm`).test(html)).join(", ") + "; it is under 80 KB: " + (html.length < 80000) + "; no start waits for re: " + !html.includes("await REP()") + "; no file is asked for in its head: " + !html.includes("rel=preload"));
  out.push("the build's assets: " + readdirSync(join(process.env.WHOLE_DIR, "assets")).map((n) => n.replace(/\.[0-9a-f]{8}\./, ".")).sort().join(" "));
  await press("#count");
  out.push("at home: " + (await words("#count")) + "; the page has asked for: " + (await asked()));

  // A battery whose file is not there: the call fails, and the next one asks again.
  const broken = await page.another(process.env.BROKEN);
  await press("#zip", broken);
  await press("#pack", broken);
  await until(`document.querySelector("#failed").innerText.trim()!=""`, "the failure said", broken);
  out.push("its file gone, the pack fails: " + (await words("#failed", broken)).replace(/\.[0-9a-f]{8}\./, ".<hash>."));
  for (const name of readdirSync(join(process.env.WHOLE_DIR, "assets")))
    if (name.startsWith("zip.")) copyFileSync(join(process.env.WHOLE_DIR, "assets", name), join(process.env.BROKEN_DIR, "assets", name));
  await press("#pack", broken);
  await until(`document.querySelector("#packed").innerText!=""`, "packed", broken);
  out.push("its file back, the next press: " + (await words("#packed", broken)) + "; asked for: " + (await asked(broken)));
  await broken.close?.();

  // The route that draws Markdown: `syntax` for its worker, `re` for the page.
  await press("#doc");
  out.push("the doc: " + (await doc()));
  out.push("the page has asked for: " + (await asked()));
  await press("#pattern");
  await until(`!!document.querySelector("#year")`, "the year drawn");
  out.push("the pattern: " + (await words("#year")) + "; asked for: " + (await asked()));
  await press("#zip");
  await press("#pack");
  await until(`document.querySelector("#packed").innerText!=""`, "packed");
  out.push("the pack: " + (await words("#packed")) + "; asked for: " + (await asked()));

  // A page opened at the route that runs a pattern: drawn when `re` has arrived, and right.
  const direct = await page.another(process.env.WHOLE + "#/year");
  await until(`!!document.querySelector("#year")`, "the year drawn", direct);
  out.push("opened at the pattern's route: " + (await words("#year", direct)) + "; asked for: " + (await asked(direct)));
  await direct.close?.();

  // Installed, and the server gone.
  await page.eval(`navigator.serviceWorker.ready.then(()=>1)`);
  await page.sleep(300);
  out.push("stored for offline: " + (await page.eval(
    `caches.keys().then(async ks=>(await Promise.all(ks.map(async k=>(await (await caches.open(k)).keys()).map(r=>new URL(r.url).pathname.replace(/\\.[0-9a-f]{8}\\./,".")).filter(p=>p.startsWith("/assets/"))))).flat().sort().join(" "))`)));
  process.kill(Number(process.env.MOTE_SERVER_PID));
  await page.sleep(200);
  await page.reload();
  out.push("the server stopped, the page opened again has asked for: " + (await asked()));
  await press("#doc");
  out.push("offline, the doc: " + (await doc()));
  await press("#pattern");
  await until(`!!document.querySelector("#year")`, "the year drawn");
  out.push("offline, the pattern: " + (await words("#year")));
  await press("#zip");
  await press("#pack");
  await until(`document.querySelector("#packed").innerText!=""`, "packed");
  out.push("offline, the pack: " + (await words("#packed")));
  return out;
};
