// Local models (tests/models/app.mote): the page runs every operation and says
// what it saw; its lists follow the page's writes; a reload keeps the rows.
// Then a schema that changes (tests/models/v1.mote … v4.mote, built one after
// another over the same `schema.lock`): the browser's data follows it when the
// page opens, a change that would lose data is refused by the build until a
// person says so, and a page older than its data will not open it.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync } from "node:fs";

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, n = 200) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); return q(js); };
  const txt = (id) => q(`document.querySelector('#${id}')?.textContent`);
  const lines = async () => { await wait(`!!document.querySelector('#done')`); return q(`[...document.querySelectorAll('.line')].map(e => e.textContent)`); };
  out.push(...(await lines()));

  // The lists are resources: each runs again when a write could change what it found.
  const settle = async (was) => { await wait(`document.querySelector('#runs').textContent != ${JSON.stringify(was)}`, 40); await page.sleep(80); return txt("runs"); };
  const state = async () => `${await txt("open")}; ${await txt("finished")}; ${await txt("total")}`;
  out.push("the page's lists: " + (await state()));
  let runs = await txt("runs");
  const press = async (id, what) => {
    await q(`document.querySelector('#${id}').click()`);
    const now = await settle(runs);
    // (How often each ran while the task wrote depends on the clock; what is said is how many more times.)
    const [o0, f0] = runs.match(/\d+/g).map(Number), [o1, f1] = now.match(/\d+/g).map(Number);
    out.push(`${what}: open ran ${o1 - o0} more, finished ran ${f1 - f0} more; ${await state()}`);
    runs = now;
  };
  await press("addOpen", "a note added that is not done (the open list runs again, the finished one does not)");
  await press("addDone", "a note added that is done (the other way round)");
  await press("finishFirst", "the first open note set done (it leaves one list for the other: both run)");
  await press("partOnly", "a row of another model added (neither runs)");

  await page.reload();
  out.push(...(await lines()));
  out.push("the lists after the reload: " + (await state()));

  // A schema that changes. Each step is the next source built over the same lock.
  const { MOTE, MODELS_SRC, MODELS_OUT } = process.env;
  const src = `${MODELS_OUT}/models-mig-src`, built = `${MODELS_OUT}/models-mig`;
  const build = (version) => {
    copyFileSync(`${MODELS_SRC}/${version}.mote`, `${src}/app.mote`);
    try {
      execFileSync(MOTE, ["build", `${src}/app.mote`, "--out", built, "--single"], { stdio: "pipe" });
      return "built";
    } catch (e) {
      return "refused: " + String(e.stderr).trim().split("\n").map((l) => l.replace(/^.*app\.mote:/, "app.mote:")).join(" | ");
    }
  };
  const open = async () => {
    await page.send("Page.navigate", { url: "http://localhost:5701/" });
    await page.sleep(300);
    return (await lines()).join(" | ");
  };
  const steps = () => existsSync(`${src}/schema.lock`) ? readFileSync(`${src}/schema.lock`, "utf8").split("\n").filter((l) => l.startsWith("mote schema") || l.startsWith("step ")).join(" | ") : "no lock";
  out.push(`v1 ${build("v1")}; its schema.lock: ${steps()}`);
  out.push("v1 opened: " + (await open()));
  out.push(`v2 (a field with a default, one that may be none, a rename, an index, a new model) ${build("v2")}: ${steps()}`);
  copyFileSync(`${src}/schema.lock`, `${src}/v2.lock`);
  out.push("v2 opened over v1's data: " + (await open()));
  out.push("v2 opened again (nothing to do): " + (await open()));
  out.push(`v3 (a field taken away, a new one that must be there) ${build("v3")}`);
  out.push(`the lock is as it was: ${steps()}`);
  out.push(`v4 (the field said to be dropped, the new one given a default) ${build("v4")}: ${steps().split(" | ").slice(-3).join(" | ")}`);
  out.push("v4 opened over v2's data: " + (await open()));
  // An old page over newer data: v2's page is put back without its lock going back.
  copyFileSync(`${src}/v2.lock`, `${src}/schema.lock`);
  out.push(`v2's page built again from v2's lock: ${build("v2")}`);
  out.push("opened over v4's data: " + (await open()));
  return out;
};
