// Element handles (tests/el/app.mote): `ref=`, `el.…` and `resized`.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  await page.sleep(300);
  const at = () => q(`(()=>{const b=document.querySelector('#box');return 'scrolled to '+Math.round(b.scrollTop)+' of '+(b.scrollHeight-b.clientHeight)+'; '+document.querySelector('#say').textContent})()`);
  out.push("at first: " + await at());
  await q(`document.querySelector('#more').click()`); await page.sleep(300);
  out.push("eight more lines: it stays at its end: " + await at());
  await q(`document.querySelector('#top').click()`); await page.sleep(300);
  out.push("sent to the top (el.scrollTo): " + await at());
  await q(`document.querySelector('#more').click()`); await page.sleep(300);
  out.push("eight more while the reader is away from the end: it stays put: " + await at());
  // A child styled from the state of an element above it.
  const tip = () => q(`getComputedStyle(document.querySelector('#tip')).opacity`);
  const before = await tip();
  const r = await q(`(()=>{const r=document.querySelector('#card').getBoundingClientRect();return [r.x+10,r.y+10]})()`);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: r[0], y: r[1] });
  await page.sleep(150);
  const over = await tip();
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: r[0] + 400, y: r[1] + 300 });
  await page.sleep(150);
  out.push("a child with `in hover opacity=1` under a `group`: opacity " + before + " at rest, " + over + " with the pointer on the group, " + await tip() + " after it leaves");
  return out;
};
