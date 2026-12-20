// `server off fn` driven in a real browser: progress(action) updates live while running,
// concurrent RPCs are not blocked, the final result arrives, cancel(action) aborts an
// in-flight run, and a plain `server fn` calling a `server off fn` also runs off-thread.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)}).textContent`);
  const until = async (js, n = 250) => {
    for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(20);
    return q(js);
  };

  // 1. Direct `server off fn`: progress updates live, ping is unblocked, final result arrives.
  await page.click("#run");
  const sawProg = await until(`document.getElementById("prog").textContent !== "none"`);
  const progDuring = await text("prog");
  let progOk = false;
  try {
    const p = JSON.parse(progDuring);
    progOk = p.total === 5 && p.i >= 1 && p.i <= 5;
  } catch {}
  const pendDuring = await text("pend");
  await page.click("#ping");
  const pingedDuring = await until(`document.getElementById("pings").textContent === "1"`);
  await until(`document.getElementById("pend").textContent === "false"`);
  out.push(`1. direct run: saw progress ${sawProg && progOk}, ping while running ${pingedDuring && pendDuring === "true"}`);
  out.push(`   out ${await text("out")}; prog ${await text("prog")}; fail ${await text("fail")}; pend ${await text("pend")}`);

  // 2. `cancel(go)` stops an in-flight `server off fn` quickly and sets failure(go) to "cancelled".
  const t0 = Date.now();
  await page.click("#long");
  const sawLongProg = await until(`document.getElementById("prog").textContent.includes('"total":40')`);
  await page.click("#cancel");
  const stopped = await until(`document.getElementById("pend").textContent === "false"`);
  const elapsed = Date.now() - t0;
  await page.sleep(250);
  out.push(`2. cancel: saw progress ${sawLongProg}, stopped ${stopped}, fast ${elapsed < 2000}`);
  out.push(`   out ${await text("out")}; prog ${await text("prog")}; fail ${await text("fail")}; pend ${await text("pend")}`);

  // 3. Plain `server fn` calling `server off fn`: runs on a Worker so ping responds while it works.
  await page.click("#plain");
  await until(`document.getElementById("pendPlain").textContent === "true"`);
  await page.click("#ping");
  const pingedPlain = await until(`document.getElementById("pings").textContent === "2"`);
  const stillRunning = (await text("pendPlain")) === "true";
  await until(`document.getElementById("pendPlain").textContent === "false"`);
  out.push(`3. via plain server fn: ping while running ${pingedPlain && stillRunning}`);
  out.push(`   out ${await text("out")}; fail ${await text("failPlain")}; pend ${await text("pendPlain")}`);

  // 4. Silent 15 s `server off fn` (zero progress() calls) and 12 s plain `server fn`
  //    both survive past Bun's 10 s default idle timeout while ping stays responsive.
  await page.click("#silent");
  await page.click("#slowPlain");
  await until(`document.getElementById("pendSilent").textContent === "true" && document.getElementById("pendSlow").textContent === "true"`);
  await page.click("#ping");
  const pingedLong = await until(`document.getElementById("pings").textContent === "3"`);
  const slowDone = await until(`document.getElementById("pendSlow").textContent === "false"`, 1000);
  const silentDone = await until(`document.getElementById("pendSilent").textContent === "false"`, 1000);
  out.push(`4. past 10s idle timeout: ping ${pingedLong}, slowPlain ${slowDone}, silentOff ${silentDone}`);
  out.push(`   slowOut ${await text("slowOut")}; failSlow ${await text("failSlow")}`);
  out.push(`   silentOut ${await text("silentOut")}; failSilent ${await text("failSilent")}`);

  return out;
};
