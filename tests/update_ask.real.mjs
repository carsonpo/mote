// `update=ask` (tests/update_ask): an installed app keeps its build until told otherwise.
// MOTE is the compiler, SRC the program's folder (a copy this run may change), OUT the folder
// `mote serve` serves, SERVER_PID the server to stop near the end.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";

const { MOTE, SRC, OUT } = process.env;
const sha = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");
const build = (words) => {
  const at = `${SRC}/app.mote`;
  writeFileSync(at, readFileSync(at, "utf8").replace(/text "version \w+"/, `text "version ${words}"`));
  execFileSync(MOTE, ["build", at, "--out", OUT], { stdio: "ignore" });
  return sha(`${OUT}/build.txt`);
};

export default async (page) => {
  const out = [];
  const say = (line) => out.push(line);
  const text = (p, id) => p.eval(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "(none)"`);
  const until = async (p, js, ms = 8000) => {
    for (let waited = 0; waited < ms; waited += 50) {
      if (await p.eval(js).catch(() => false)) return true;
      await p.sleep(50);
    }
    return false;
  };
  const one = sha(`${OUT}/build.txt`);
  const worker = readFileSync(`${OUT}/sw.js`, "utf8");

  // ---- installed
  await page.eval(`navigator.serviceWorker.ready.then(()=>1)`);
  await until(page, `!!navigator.serviceWorker.controller`);
  await page.reload();
  await until(page, `document.getElementById("build")?.textContent.length == 64`);
  say("the page is the worker's: " + (await page.eval(`!!navigator.serviceWorker.controller`)));
  say("app.build() is the SHA-256 of build.txt: " + ((await text(page, "build")) === one));
  say("each file is the one build.txt names (shasum -c): " + readFileSync(`${OUT}/build.txt`, "utf8").trim().split("\n").every((l) => sha(`${OUT}/${l.slice(66)}`) === l.slice(0, 64)));
  say("kept: " + (await page.eval(
    `caches.keys().then(async ks=>(await Promise.all(ks.map(async k=>k.replace(/[0-9a-f]{64}/,"<build>")+" "+(await (await caches.open(k)).keys()).map(r=>new URL(r.url).pathname).sort().join(" ")))).sort().join(" | "))`)));
  say("the worker names no build and no file: " + (!/[0-9a-f]{16}/.test(worker) && !worker.includes("index.html\",")));
  say("nothing waits: " + JSON.stringify([await text(page, "waiting"), await text(page, "heard")]));

  // ---- a newer build on the server
  const two = build("two");
  say("the new build has another hash: " + (two !== one) + "; and the same worker: " + (readFileSync(`${OUT}/sw.js`, "utf8") === worker));
  await page.reload();
  say("opened again, it is still: " + (await text(page, "version")));
  say("the page hears of it: " + (await until(page, `document.getElementById("waiting")?.textContent.length == 64`)));
  say("with its hash: " + ((await text(page, "waiting")) === two) + ", forced: " + (await text(page, "forced")) + ", heard " + (await text(page, "heard")) + " time(s)");
  say("and runs the build it had: " + ((await text(page, "build")) === one));
  await page.reload();
  await until(page, `document.getElementById("waiting")?.textContent.length == 64`);
  say("opened once more: " + (await text(page, "version")) + ", told again: " + ((await text(page, "waiting")) === two));
  const other = await page.tab(await page.eval(`location.href`));
  await until(other, `document.getElementById("waiting")?.textContent.length == 64`);
  say("a second window: " + (await text(other, "version")) + ", told too: " + ((await text(other, "waiting")) === two));
  await page.click("#look");
  await until(page, `document.getElementById("asked").textContent.length == 64`);
  say("app.check() gives the waiting build: " + ((await text(page, "asked")) === two));

  // ---- the person agrees
  await page.click("#change");
  say("after app.update(): " + (await until(page, `document.getElementById("version")?.textContent == "version two"`)) + ", " + (await text(page, "version")));
  await until(page, `document.getElementById("build")?.textContent.length == 64`);
  say("it runs the new build: " + ((await text(page, "build")) === two));
  say("the second window was loaded again too: " + (await until(other, `document.getElementById("version")?.textContent == "version two"`)));
  say("kept now: " + (await page.eval(`caches.keys().then(ks=>ks.length)`)) + " stores (the build's, and the one that says which)");
  await page.click("#look");
  await until(page, `document.getElementById("asked").textContent == "none"`);
  say("app.check() with nothing newer: " + (await text(page, "asked")));
  await page.click("#change");
  await until(page, `document.getElementById("changed").textContent != "not asked"`);
  say("app.update() with nothing waiting: " + (await text(page, "changed")));

  // ---- a build whose files are not the ones its list names
  build("three");
  writeFileSync(`${OUT}/index.html`, readFileSync(`${OUT}/index.html`, "utf8").replace("version three", "version evil!"));
  await page.click("#look");
  await until(page, `document.getElementById("looks").textContent == "2"`);
  say("a build with a file that is not the one its list names: app.check() gives " + (await text(page, "asked")));
  await page.reload();
  await page.sleep(400);
  say("and it is not kept: " + (await text(page, "version")) + ", " + (await page.eval(`caches.keys().then(ks=>ks.length)`)) + " stores");

  // ---- the worker itself is another: the browser fetches sw.js by itself, and installs one that differs
  build("two");
  const watch = `self.__changes=0;navigator.serviceWorker.addEventListener("controllerchange",()=>self.__changes++)`;
  const again = `navigator.serviceWorker.getRegistration().then(r=>r.update()).then(()=>1)`;
  const honest = readFileSync(`${OUT}/sw.js`, "utf8");
  await page.reload();
  await until(page, `document.getElementById("build")?.textContent.length == 64`);
  const heardBefore = await text(page, "heard");
  await page.eval(watch);
  // (One a newer Mote would write: other bytes, the same keeping. Written only once the page
  // watches, or the reload's own look at sw.js may take it over first, unseen.)
  writeFileSync(`${OUT}/sw.js`, honest + "\n// as another compiler would write it");
  await page.eval(again);
  say("a worker of other bytes takes the page over: " + (await until(page, `self.__changes == 1`)));
  await page.sleep(600);
  say("it keeps the build it found, and the page is told nothing: " + (await text(page, "version")) + ", forced: " + (await text(page, "forced")) + ", heard no more: " + ((await text(page, "heard")) === heardBefore));
  // (And one that keeps something else, in a browser of its own: the page cannot stop it, and says so.)
  writeFileSync(`${OUT}/sw.js`, honest);
  const victim = await page.another(await page.eval(`location.href`));
  await victim.eval(`navigator.serviceWorker.ready.then(()=>1)`);
  await until(victim, `!!navigator.serviceWorker.controller`);
  await victim.reload();
  await until(victim, `document.getElementById("build")?.textContent.length == 64`);
  await victim.eval(watch);
  writeFileSync(`${OUT}/sw.js`, `addEventListener("install",()=>skipWaiting());addEventListener("activate",e=>e.waitUntil(clients.claim()));addEventListener("message",e=>e.ports[0]?.postMessage("another build"))`);
  await victim.eval(again);
  await until(victim, `self.__changes == 1`);
  say("a worker that keeps another build: the page is told, forced: " + (await until(victim, `document.getElementById("forced").textContent == "true"`)) + ", its build: " + (await text(victim, "waiting")));
  writeFileSync(`${OUT}/sw.js`, honest);
  await victim.close();

  // ---- the server gone
  process.kill(Number(process.env.SERVER_PID));
  await page.sleep(200);
  await page.reload();
  await until(page, `document.getElementById("build")?.textContent.length == 64`);
  say("with the server gone: " + (await text(page, "version")) + ", its build still told: " + ((await text(page, "build")) === two));
  await other.close();
  return out;
};
