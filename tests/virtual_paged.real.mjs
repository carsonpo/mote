// tests/virtual_paged: 100,000 orders on the back end, read a hundred at a time as their places come into view.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const said = () => q(`document.getElementById("said").textContent`);
  const shown = () => q(`(()=>{const l=document.getElementById("orders");const b=l.getBoundingClientRect();const r=[...l.querySelectorAll("[data-n]")].filter(e=>{const x=e.getBoundingClientRect();return x.bottom>b.top+1&&x.top<b.bottom-1}).map(e=>+e.dataset.n);const dots=[...l.children].filter(e=>e.textContent=="…").length;return r.length?\`orders \${r[0]} to \${r.at(-1)} show, \${dots} places still waiting among those drawn\`:"nothing shows"})()`);
  await page.size(1000, 800);
  for (let i = 0; i < 40 && !(await said()).startsWith("100000"); i++) await page.sleep(250);
  await page.sleep(600);
  out.push(`${await said()}; ${await shown()}`);
  for (const at of [50000, 99990, 1234]) {
    await q(`document.getElementById("orders").scrollTop=${at * 36}`);
    await page.sleep(800);
    out.push(`scrolled to place ${at}: ${await shown()}; ${await said()}`);
  }
  out.push(`elements in the list: ${(await q(`document.getElementById("orders").querySelectorAll("*").length`)) < 400 ? "fewer than 400" : "too many"}`);
  return out;
};
