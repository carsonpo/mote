// `policy=strict` (tests/policy): what a page does under the policy, and what the policy
// refuses. OUT is the built folder; another server, at an origin the program lists, serves the
// same folder at :7166. PHASE=meta: the folder is served with no header at all, and the page's
// own `<meta>` is the policy.
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";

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
  const refused = () => page.eval(`[...new Set(self.__moteRefused.map(r=>r.split(" ")[0]))].sort().join(", ") || "nothing"`);
  const meta = process.env.PHASE === "meta";
  const headers = await page.eval(`fetch(location.href).then(r=>["content-security-policy","strict-transport-security","referrer-policy","cross-origin-opener-policy","permissions-policy","x-content-type-options"].filter(h=>r.headers.get(h)).join(" "))`);
  say("the page's headers: " + (headers || "none (the page's own <meta> is the policy)"));
  if (!meta) {
    const sent = await page.eval(`fetch(location.href).then(r=>r.headers.get("content-security-policy"))`);
    const own = await page.eval(`document.querySelector("meta[http-equiv=Content-Security-Policy]").content`);
    say("the header is the <meta>'s policy and who may frame the page: " + (sent === own + "; frame-ancestors 'self'"));
    say("no unsafe-inline, no unsafe-eval: " + !/unsafe-inline|unsafe-eval'|'unsafe-eval/.test(sent.replace(/'wasm-unsafe-eval'/g, "")));
    for (const part of sent.split("; ")) say("  " + part.replace(/'sha256-[^']+'/g, "'sha256-…'"));
    say("  permissions-policy: " + (await page.eval(`fetch(location.href).then(r=>r.headers.get("permissions-policy"))`)));
  }
  // ---- what it leaves open
  say("drawn, with its styles: " + (await page.eval(`getComputedStyle(document.querySelector("#bar")).height + " " + getComputedStyle(document.querySelector("#bar")).width`)));
  await page.click("#wider");
  say("a style that follows a value: " + (await page.eval(`getComputedStyle(document.querySelector("#bar")).width`)));
  await page.click("#count");
  say("a worker made from text: " + (await until(`document.getElementById("counted").textContent == "2262"`)) + ", " + (await text("counted")) + " primes");
  await page.click("#match");
  say("a battery (wasm, fetched as a file): " + (await until(`document.getElementById("matched").textContent == "yes"`)));
  await page.click("#own");
  say("a file of its own: " + (await until(`document.getElementById("asked").textContent == "answered"`)));
  say("a picture from a listed origin: " + (await until(`document.getElementById("pic-listed").naturalWidth == 192`)));
  await until(`document.getElementById("build").textContent.length == 64`);
  say("app.build() is the SHA-256 of build.txt: " + ((await text("build")) === createHash("sha256").update(readFileSync(`${process.env.OUT}/build.txt`)).digest("hex")));
  await page.eval(`navigator.serviceWorker.ready.then(()=>1)`);
  say("the service worker keeps the list with the build: " + (await page.eval(`caches.keys().then(async ks=>(await Promise.all(ks.map(async k=>(await (await caches.open(k)).keys()).some(r=>r.url.endsWith("/build.txt"))))).includes(true))`)));
  say("refused so far (the picture from an origin that is not listed): " + (await refused()));
  // ---- what it refuses
  await page.click("#listed");
  await until(`document.getElementById("asked").textContent != "asking"`);
  say("asking a listed origin is not the policy's to refuse: still " + (await refused()));
  await page.click("#other");
  await until(`document.getElementById("asked").textContent == "failed"`);
  say("asking another origin: " + (await text("asked")) + "; a picture from one: " + (await page.eval(`document.getElementById("pic-other").naturalWidth`)) + " wide");
  await page.eval(`document.body.appendChild(Object.assign(document.createElement("script"),{textContent:"self.__ran=1"})),1`);
  say("a script put into the page later runs: " + (await page.eval(`self.__ran === 1`)));
  await page.eval(`document.body.insertAdjacentHTML("beforeend",'<p id=later style="color:rgb(1, 2, 3)" onclick="self.__ran=2">later</p>'),1`);
  await page.click("#later");
  say("a style= in text put in later counts: " + (await page.eval(`getComputedStyle(document.getElementById("later")).color == "rgb(1, 2, 3)"`)) + "; its onclick runs: " + (await page.eval(`self.__ran === 2`)));
  await page.eval(`document.head.appendChild(Object.assign(document.createElement("style"),{textContent:"#later{letter-spacing:7px}"})),1`);
  say("a <style> put in later counts: " + (await page.eval(`getComputedStyle(document.getElementById("later")).letterSpacing == "7px"`)));
  // (From a turn of the page's own: what the driver evaluates is not held to the policy.)
  say("text run as code: " + (await page.eval(`new Promise(ok=>setTimeout(()=>{try{ok(String((0,eval)("1+1")))}catch(e){ok("refused")}},0))`)));
  await page.sleep(200);
  return out;
};
