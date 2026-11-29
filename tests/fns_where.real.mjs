// Where fns run, said once for a file, a package and a project (tests/fns_where): each button
// calls one fn from an action, and the page says whether a worker was asked for it.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  // Every message the page posts to a worker is counted.
  await q(`(() => { window.posted = 0; const post = Worker.prototype.postMessage; Worker.prototype.postMessage = function (...a) { window.posted += 1; return post.apply(this, a); }; return 1; })()`);
  for (const which of ["projectLoop", "projectAway", "autoLoop", "autoKept", "calcLight", "calcKept", "calcReads", "steadyLoop"]) {
    const before = await q(`window.posted`);
    await page.click(`#${which}`);
    for (let i = 0; i < 100 && !(await q(`document.querySelector('#got').textContent`)); i++) await page.sleep(30);
    const asked = (await q(`window.posted`)) - before;
    out.push(`${await q(`document.querySelector('#got').textContent`)} (${asked ? "in a worker" : "on the page"})`);
  }
  return out;
};
