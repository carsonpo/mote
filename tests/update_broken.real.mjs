// `update=ask` and a build whose page cannot run (tests/update_ask's program; all.sh real_update_broken).
// A broken build here is one whose page script is a SyntaxError: the page's module, changed after
// the build, with the policy's hash of it and its line in build.txt made to match, so the worker
// keeps it as it would any build. MOTE is the compiler, SRC the program's folder (a copy this run
// may change), OUT the folder `mote serve` serves.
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
// The build in OUT, its page made one that cannot parse. Its hash.
const breakIt = () => {
  const page = readFileSync(`${OUT}/index.html`, "utf8");
  const [, script] = page.match(/<script type=module>([^]*?)<\/script>/);
  const broken = script + "\n}}} a page that does not parse";
  const b64 = (t) => createHash("sha256").update(t).digest("base64");
  const out = page.replace(script, () => broken).replace(`'sha256-${b64(script)}'`, `'sha256-${b64(broken)}'`);
  writeFileSync(`${OUT}/index.html`, out);
  // (And in the policy the host is given, which `mote serve` sends as a header.)
  writeFileSync(`${OUT}/_headers`, readFileSync(`${OUT}/_headers`, "utf8").replace(`'sha256-${b64(script)}'`, `'sha256-${b64(broken)}'`));
  const list = readFileSync(`${OUT}/build.txt`, "utf8").replace(/^[0-9a-f]{64}(  index\.html)$/m, (_, name) => sha(`${OUT}/index.html`) + name);
  writeFileSync(`${OUT}/build.txt`, list);
  return sha(`${OUT}/build.txt`);
};

export default async (page) => {
  const out = [];
  const say = (line) => out.push(line);
  const text = (id) => page.eval(`document.getElementById(${JSON.stringify(id)})?.textContent ?? "(none)"`);
  const until = async (js, ms = 8000) => {
    for (let waited = 0; waited < ms; waited += 100) {
      if (await page.eval(js).catch(() => false)) return true;
      await page.sleep(100);
    }
    return false;
  };
  const kept = (what) => page.eval(`caches.open("mote:ask:@").then(c=>c.match(${JSON.stringify(what)})).then(r=>r?r.text():"")`);
  const loaded = `document.readyState == "complete"`;
  const runs = `document.getElementById("build")?.textContent.length == 64`;
  const one = sha(`${OUT}/build.txt`);

  // ---- installed, and something kept beside it
  await page.eval(`navigator.serviceWorker.ready.then(()=>1)`);
  await until(`!!navigator.serviceWorker.controller`);
  await page.reload();
  await until(runs);
  await page.eval(`caches.open("person").then(c=>c.put("kept",new Response("what the person kept"))).then(()=>1)`);
  say("installed: " + (await text("version")) + ", it started: " + (await until(`caches.open("mote:ask:@").then(c=>c.match("ok")).then(r=>r?r.text():"").then(t=>t==${JSON.stringify(one)})`)));

  // ---- a broken build waits, and the one the app has works: it is never taken unasked
  build("two");
  const two = breakIt();
  await page.reload();
  await until(`document.getElementById("waiting")?.textContent.length == 64`);
  say("a build that cannot run waits: " + ((await text("waiting")) === two));
  await page.sleep(23000);
  say("23 s later, the app is still: " + (await text("version")) + ", the build it had: " + ((await text("build")) === one) + ", still waiting: " + ((await kept("next")) === two));
  for (let i = 0; i < 3; i++) {
    await page.reload();
    await until(runs);
  }
  await page.sleep(1000);
  say("opened three times more: " + (await text("version")) + ", the app's: " + ((await kept("now")) === one));

  // ---- the person agrees to it, and it does not start
  await page.click("#change");
  await until(`${loaded} && !document.getElementById("version")`);
  await page.sleep(500);
  say("after app.update(): the page drew nothing: " + ((await text("version")) === "(none)") + ", the app's build is the broken one: " + ((await kept("now")) === two));

  // ---- a fixed build on the server: fetched as the page opens, and the broken one left for it
  const three = build("three");
  const at = Date.now();
  await page.reload();
  const back = await until(`document.getElementById("version")?.textContent == "version three"`, 40000);
  const took = Math.round((Date.now() - at) / 1000);
  say("a fixed build arrives: the app is " + (await text("version")) + " again by itself: " + back + " (after 20 s or so: " + (took >= 18 && took <= 35) + ")");
  await until(`document.getElementById("forced")?.textContent == "true"`);
  say("it runs the fixed build: " + ((await until(runs)) && (await text("build")) === three) + ", told forced: " + (await text("forced")) + ", with its hash: " + ((await text("waiting")) === three));
  say("nothing kept was cleared: " + (await page.eval(`caches.open("person").then(c=>c.match("kept")).then(r=>r?r.text():"gone")`)) + ", " + (await page.eval(`caches.keys().then(k=>k.length)`)) + " stores of the cache");

  // ---- broken again, and nothing waits: the worker asks the server when it leaves it
  build("four");
  const four = breakIt();
  await page.click("#look");
  await until(`document.getElementById("asked").textContent.length == 64`);
  await page.click("#change");
  await until(`${loaded} && !document.getElementById("version")`);
  await page.sleep(1500);
  say("another that cannot run, agreed to: " + ((await kept("now")) === four) + ", nothing waits: " + ((await kept("next")) === ""));
  const five = build("five");
  const fixed = await until(`document.getElementById("version")?.textContent == "version five"`, 40000);
  await until(runs);
  say("the server's newest, asked for when the page did not start: " + fixed + ", " + (await text("version")) + ", its build: " + ((await text("build")) === five));
  say("told forced: " + (await until(`document.getElementById("forced")?.textContent == "true"`)) + ", kept: " + (await page.eval(`caches.open("person").then(c=>c.match("kept")).then(r=>r?r.text():"gone")`)));
  return out;
};
