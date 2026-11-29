// `action name newest`: what a run that was called off does after its wait (nothing), what becomes
// of what it waited for (out of the queue; its worker ended; the call to the back end let go of),
// and what is untouched beside it. The page's workers and calls are counted from outside.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)}).textContent`);
  const say = (line) => `(()=>{const e=document.getElementById("run");e.value=${JSON.stringify(line)};e.dispatchEvent(new Event("input",{bubbles:true}))})()`;
  const run = (line) => q(say(line));
  const until = async (js, n = 200) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(20); return q(js); };
  const is = (id, what) => until(`document.getElementById(${JSON.stringify(id)}).textContent.includes(${JSON.stringify(what)})`);
  const still = async (id, ms) => { const a = await text(id); await page.sleep(ms); return (await text(id)) === a; };

  await page.send("Page.enable");
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `
    Object.defineProperty(navigator, "hardwareConcurrency", {get: () => 3});
    window.seen = {made: 0, ended: 0, asked: [], rpc: 0, let_go: 0, paths: []};
    const W = window.Worker;
    window.Worker = class extends W {
      constructor(...a) { super(...a); seen.made++; }
      terminate() { seen.ended++; super.terminate(); }
      postMessage(m, t) { seen.asked.push(m[1] + " " + JSON.stringify(m[2])); if (m[1] == "$total") seen.moved = t.length; super.postMessage(m, t); }
    };
    const f = window.fetch;
    window.fetch = (u, o) => {
      const path = String(u);
      if (path.startsWith("/rpc/")) { seen.rpc++; o?.signal?.addEventListener("abort", () => seen.let_go++); }
      else if (path.includes("part-") || path.includes("more-")) { seen.paths.push(path); return new Promise(ok => setTimeout(() => ok(new Response("part")), 120)); }
      return f(u, o);
    };` });
  await page.reload();
  await page.sleep(300);

  // 1. A task by that name, and one worker.
  await is("steps", "loaded 7");
  out.push(`1. task loaded newest: ${await text("steps")}`);

  // 2. Three runs, the first two running: the last is shown, the others end in nothing.
  await run("clear");
  await q(`seen.ended=0`);
  await run("preview 1 5000");
  await page.sleep(120);
  await run("preview 2 5000");
  await page.sleep(120);
  out.push(`2. while it runs: pending ${await text("pending")}`);
  await run("preview 3 100");
  await is("preview", "shown 3");
  out.push(`   ${await text("preview")}; pending ${await text("pending")}; workers ended ${await q("seen.ended")}`);

  // 3. Called off as soon as it is asked for: a short one is left to finish, its worker kept.
  await q(`seen.ended=0;seen.made=0`);
  for (let n = 10; n < 16; n++) await run(`preview ${n} 5`);
  await is("preview", "shown 15");
  out.push(`3. six short ones at once: ${await text("preview")}; workers ended ${await q("seen.ended")}`);

  // 4. A newer run that returns at once calls the older off all the same.
  await run("preview 4 200");
  await run("preview 0 0");
  await page.sleep(350);
  out.push(`4. then one that only clears: ${await text("preview")}; pending ${await text("pending")}`);

  // 5. The failure of one that was called off is nobody's; that of the one that stands is kept.
  await run("preview -1 100");
  await run("preview 5 150");
  await is("preview", "shown 5");
  out.push(`5. a failing one called off: ${await text("preview")}`);
  await run("strict -1 100");
  await is("strict", "below zero");
  out.push(`   one that stands: ${await text("strict")}`);
  await run("strict -1 100");
  await run("strict 8 120");
  await is("strict", "; 8;");
  out.push(`   a failing one called off by one that ends well: ${await text("strict")}`);

  // 6. Two workers at most here: both held by others, and three runs queued behind them. Only the
  // last is ever sent, and the others' answers are not lost.
  await q(`seen.asked=[];seen.ended=0`);
  await run("hold 1 300");
  await run("hold 2 300");
  await run("preview 21 10");
  await run("preview 22 10");
  await run("preview 23 10");
  await is("preview", "shown 23");
  await is("held", "2");
  out.push(`6. queued: sent ${await q(`seen.asked.filter(a=>/,2\\d\\]/.test(a)).join(" ")`)}; held ${await text("held")}; workers ended ${await q("seen.ended")}`);

  // 7. One beside a held call is ended while that goes on.
  await q(`seen.ended=0`);
  await run("hold 3 500");
  await run("preview 31 5000");
  await page.sleep(100);
  await run("preview 32 50");
  await is("preview", "shown 32");
  out.push(`7. ended beside a held call: workers ended ${await q("seen.ended")}, held ${(await is("held", "3"), await text("held"))}`);

  // 8. Two in turn: what was written before the wait stays, what comes after is not done.
  await run("twice 1");
  await page.sleep(220);
  await run("twice 2");
  await is("steps", "2c");
  out.push(`8. two in turn: ${await text("steps")}; and so it stays: ${await still("steps", 250)}`);

  // 9. Bytes that were moved are gone with the call; the next has its own.
  await run("weigh 60 300");
  await page.sleep(80);
  await run("weigh 61 10");
  await is("preview", "shown 61");
  out.push(`9. moved bytes: ${await q("seen.moved")} moved, ${(await text("preview")).split(", ").pop()}`);

  // 10. An action that calls it is not called off, and goes on with what the newest gives.
  await run("asks 1");
  await page.sleep(60);
  await run("asks 2");
  await is("answers", "2: ");
  out.push(`10. called by another: ${await text("answers")}`);

  // 11. A fn it calls stops at its wait.
  await run("whole 1");
  await page.sleep(60);
  await run("whole 2");
  await is("parts", "2: ");
  await page.sleep(300);
  out.push(`11. a fn that waits twice: ${await text("parts")}; asked for ${(await q("seen.paths")).join(" ")}`);

  // 12. The back end: the call is let go of, and is not tried again; the page is not offline for it.
  await q(`seen.rpc=0;seen.let_go=0`);
  await run("search a 0.6");
  await page.sleep(80);
  await run("search ab 0.6");
  await page.sleep(80);
  await run("search abc 0.1");
  await is("search", "found abc");
  await page.sleep(900);
  out.push(`12. the back end: ${await text("search")}; ${await q("seen.rpc")} calls, ${await q("seen.let_go")} let go of`);

  // 13. A block that is one is never left half done, nor its turn kept.
  await run("clear");
  for (let n = 1; n <= 5; n++) await run(`write ${n}`);
  await is("steps", "wrote 5");
  out.push(`13. atomic: ${await text("steps")}, ${await text("lines")}`);

  // 14. Two of a component: each its own. One taken out of the page while it works: it ends.
  await page.click("#row1");
  await page.click("#row2");
  await is("told", "2");
  out.push(`14. two rows: ${await text("told")} (${await text("row1")} ${await text("row2")})`);
  await page.click("#row1");
  await run("gone");
  await is("told", "1 2 1");
  out.push(`    taken out while it works: ${await text("told")}, gone ${await q(`!document.getElementById("row1")`)}`);

  // 15. Called off at every moment there is: what stands is the last begun, and nothing after the wait of any other.
  await q(`(async()=>{for(let i=100;i<500;i++){const e=document.getElementById("run");e.value="preview "+i+" "+(i%4);e.dispatchEvent(new Event("input",{bubbles:true}));if(i%3)await new Promise(r=>setTimeout(r,i%7))}})()`);
  await is("preview", "shown 499");
  const last = await text("preview");
  out.push(`15. four hundred: ${last.split(", ").slice(2).join(", ")}; pending ${await text("pending")}`);
  out.push(`on failure heard: "${await text("heard")}"`);
  return out;
};
