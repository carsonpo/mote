// The glass example: every `glass` element is blurred glass by CSS alone,
// and in this browser (Chromium) its rim also bends what is behind it.
export default async (page) => {
  const out = [];
  await page.size(1100, 760);
  await page.sleep(600);
  const css = (id, prop) => page.eval(`getComputedStyle(document.querySelector('#${id}'))['${prop}']`);
  out.push("glass elements: " + (await page.eval(`["bar","card","thin","dock"].filter(i=>getComputedStyle(document.querySelector('#'+i)).backdropFilter.includes("blur")).length`)) + " of 4 blur what is behind them");
  out.push("each has its own bending filter: " + (await page.eval(`document.querySelectorAll('filter').length`)) + "; the card's: " + (await css("card", "backdropFilter")));
  // The map is the element's size, and neutral (no bending) in the middle.
  out.push("the card's map is its size: " + (await page.eval(`(()=>{const c=document.querySelector('#card'),m=document.querySelector('#hg2 feImage');return m.getAttribute('width')==c.offsetWidth&&m.getAttribute('height')==c.offsetHeight})()`)));
  out.push("the dock's blur is 3: " + (await css("dock", "backdropFilter")));
  await page.click("[role=switch]");
  await page.sleep(200);
  out.push("an element taken away takes its filter with it: " + (await page.eval(`document.querySelectorAll('filter').length`)) + " left");
  if (process.env.SHOT) await page.shot(process.env.SHOT);
  return out;
};
