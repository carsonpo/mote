// Fonts (tests/font/app.mote): the page works its cases and writes a line for
// each; then what the browser itself makes of the font the page gave it.
export default async (page) => {
  for (let i = 0; i < 150 && !(await page.eval(`[...document.querySelectorAll('.line')].some(e => e.textContent == 'done')`)); i++) await page.sleep(100);
  const lines = await page.eval(`[...document.querySelectorAll('.line')].map(e => e.textContent).filter(t => t != 'done')`);
  await page.sleep(200);
  // The browser's own measure of the same words in the same font, and the
  // width of the element set in it: both are what font.layout said (243).
  lines.push("the browser has the family: " + await page.eval(`document.fonts.check('100px "Mote Test"')`));
  lines.push("the browser measures \"AVo fi\" at 100 as " + await page.eval(`(() => { const g = document.createElement('canvas').getContext('2d'); g.font = '100px "Mote Test"'; return g.measureText('AVo fi').width; })()`));
  lines.push("the element set in it is " + await page.eval(`document.querySelector('#set').getBoundingClientRect().width`) + " wide");
  // The surface drew with it: ink inside the A (a triangle on the line 90 down, 10 to 70 across), none beside it.
  lines.push("the surface drew with it: " + await page.eval(`(() => { const c = document.querySelector('#drawn'); const r = c.width / c.clientWidth; const g = c.getContext('2d'); const ink = (x, y) => g.getImageData(Math.round(x * r), Math.round(y * r), 1, 1).data[0] < 128; return ink(15, 88) + ' ' + ink(40, 60) + ' ' + ink(5, 88); })()`));
  return lines;
};
