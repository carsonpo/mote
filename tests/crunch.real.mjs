// The crunch example: the same work in a worker and on the main thread, and
// how long the page went without turning its own clock in each case.
const watch = `(()=>{window.gap=0;let last=performance.now();window.iv=setInterval(()=>{const n=performance.now();gap=Math.max(gap,n-last);last=n},5)})()`;
const done = `(()=>{clearInterval(iv);return gap})()`;
const result = `document.querySelector('#result')?.textContent.replace(/in \\d+ ms/,"in … ms") ?? "(none)"`;
const took = `Number(document.querySelector('#result')?.textContent.match(/in (\\d+) ms/)?.[1] ?? 0)`;

export default async (page) => {
  const out = [];
  await page.sleep(300);
  out.push("task ran at open: " + (await page.eval(`/Opened at \\d\\d:\\d\\d/.test(document.body.innerText)`)));
  const t0 = await page.eval(`parseInt(document.querySelector('#ticks').textContent)`);
  await page.sleep(300);
  const t1 = await page.eval(`parseInt(document.querySelector('#ticks').textContent)`);
  out.push("every 50 ticks: " + (t1 - t0 >= 4 && t1 - t0 <= 8));

  await page.eval(watch);
  await page.click("#off");
  out.push("status while it works: " + (await page.eval(`document.querySelector('#status').textContent`)));
  out.push("button disabled while pending: " + (await page.eval(`document.querySelector('#off').disabled`)));
  for (let i = 0; i < 100 && (await page.eval(result)) == "(none)"; i++) await page.sleep(100);
  const gapOff = await page.eval(done);
  const tookOff = await page.eval(took);
  out.push("in a worker: " + (await page.eval(result)));
  out.push(`  the work took over 150 ms: ${tookOff > 150}; the page never stalled 100 ms: ${gapOff < 100}`);

  await page.eval(watch);
  await page.click("#here");
  await page.sleep(200);
  for (let i = 0; i < 100 && (await page.eval(`document.querySelector('#status').textContent`)) != ""; i++) await page.sleep(100);
  const gapHere = await page.eval(done);
  out.push("on the main thread: " + (await page.eval(result)));
  out.push(`  the page stalled for most of it: ${gapHere > 150}`);
  if (process.env.VERBOSE) out.push(`  (worker: ${tookOff} ms, longest stall ${Math.round(gapOff)} ms; main: longest stall ${Math.round(gapHere)} ms)`);
  return out;
};
