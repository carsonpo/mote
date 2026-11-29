// The studio example: a picture editor with layers. Strokes are drawn with
// the mouse and read back off the canvas; then the history, the bucket, a
// filter, the marquee and what it fences in, shapes, a gradient, the
// adjustments, layers, keys, a picture dropped in, and the PNG it saves,
// opened by the browser.
import { readFileSync } from "node:fs";

export default async (page) => {
  const out = [];
  try {
    await run(page, out);
  } catch (e) {
    out.push("threw: " + e.message.split("\n")[0]);
  }
  return out;
};

const run = async (page, out) => {
  await page.size(1360, 860);
  const wait = async (js, tries = 100) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  await wait(`document.querySelectorAll('.layer').length==2`);
  await page.eval(`HTMLAnchorElement.prototype.click = function () { window.saved = fetch(this.href).then(r => r.blob()); window.savedAs = this.download; };
    window.px = (x, y) => [...document.querySelector('#canvas').getContext('2d').getImageData(x, y, 1, 1).data].join();
    window.field = (id, v) => { const e = document.querySelector('#' + id); e.value = v; e.dispatchEvent(new Event('input', {bubbles: true})); };
    window.tool = (name) => [...document.querySelectorAll('.tool')].find(t => t.getAttribute('aria-label').startsWith(name)).click();
    window.now = () => document.querySelector('.tool[aria-pressed=true]').getAttribute('aria-label');
    window.press = (k, on) => (on || document.querySelector('#app')).dispatchEvent(new KeyboardEvent('keydown', {key: k, bubbles: true}));
    window.names = () => [...document.querySelectorAll('.layer')].map(e => e.children[2].textContent).join(" / ");
    window.steps = () => [...document.querySelectorAll('.step')].map(e => e.textContent).join(", ");`);
  const q = (js) => page.eval(js);
  out.push("opens with: " + (await q(`names()`)) + ", " + (await q(`document.querySelector('#doc').textContent`)));
  // A point of the picture, as a place on the screen.
  const at = (x, y) => q(`(()=>{const c=document.querySelector('#canvas'),r=c.getBoundingClientRect();return [r.x+${x}*r.width/c.width,r.y+${y}*r.height/c.height]})()`);
  const mouse = (type, p) => page.send("Input.dispatchMouseEvent", { type, x: p[0], y: p[1], button: "left", buttons: type == "mouseReleased" ? 0 : 1, clickCount: 1 });
  const drag = async (x0, y0, x1, y1) => {
    await mouse("mousePressed", await at(x0, y0));
    for (let i = 1; i <= 6; i++) await mouse("mouseMoved", await at(x0 + ((x1 - x0) * i) / 6, y0 + ((y1 - y0) * i) / 6));
    await mouse("mouseReleased", await at(x1, y1));
    await page.sleep(120);
  };
  const click = (x, y) => drag(x, y, x, y);

  // A hard red stroke along the bottom, and the history.
  await q(`field("soft", 0)`);
  const before = await q(`px(200, 720)`);
  await drag(100, 720, 300, 720);
  out.push("a stroke: the pixel under it was " + before + " and is " + (await q(`px(200, 720)`)) + "; beside it still " + (await q(`px(200, 780)`)) + "; history: " + (await q(`steps()`)));
  await q(`press("z")`);
  await page.sleep(100);
  const undone = await q(`px(200, 720)`);
  await q(`press("Z")`);
  await page.sleep(100);
  out.push("Z: " + undone + "; Shift+Z: " + (await q(`px(200, 720)`)));

  // Keys pick tools; typed into a field, they are only letters.
  await q(`press("g")`);
  const bucket = await q(`now()`);
  await q(`press("b", document.querySelector('#name'))`);
  out.push("G: " + bucket + "; B typed into the layer's name: still " + (await q(`now()`)));

  // The bucket, in blue, on the clear part of the layer: it stops at the stroke.
  await q(`document.querySelectorAll('.ink')[7].click()`);
  await click(1100, 60);
  await wait(`px(1100, 60)=="59,130,246,255"`, 80);
  out.push("the bucket: where it was pressed " + (await q(`px(1100, 60)`)) + ", far away " + (await q(`px(60, 780)`)) + ", the stroke " + (await q(`px(200, 720)`)));
  await q(`press("z")`);
  await page.sleep(100);

  // A filter, in a worker: the layer inverted, so the red stroke is its opposite.
  await q(`document.querySelector('#f-invert').click()`);
  await wait(`px(200, 720)=="30,226,183,255"`, 80);
  out.push("inverted: the stroke is " + (await q(`px(200, 720)`)) + "; history: " + (await q(`steps()`)));
  await q(`document.querySelector('.step').click()`);
  await page.sleep(150);
  out.push("  a press on the newest step goes back to before it: " + (await q(`px(200, 720)`)) + "; " + (await q(`steps()`)));

  // The marquee: a selection fences in the brush, the bucket and the filters.
  await q(`tool("Select")`);
  await drag(800, 600, 1000, 700);
  out.push("a marquee: " + (await q(`document.querySelector('#marquee').textContent`)) + ", shown: " + (await q(`!!document.querySelector('#ants')`)));
  await q(`tool("Brush"); document.querySelectorAll('.ink')[5].click()`);
  await drag(700, 650, 1100, 650);
  out.push("a green stroke through it: inside " + (await q(`px(900, 650)`)) + ", after it " + (await q(`px(1050, 650)`)) + " (the paper)");
  await q(`document.querySelector('#f-invert').click()`);
  await wait(`px(900, 650)=="221,58,161,255"`, 80);
  out.push("inverted, only inside: " + (await q(`px(900, 650)`)) + "; the red stroke outside still " + (await q(`px(200, 720)`)));
  await q(`press("Delete")`);
  await page.sleep(100);
  out.push("Delete clears what is selected: " + (await q(`px(900, 650)`)) + " (the paper under it)");
  await q(`press("Escape")`);

  // Shapes and a gradient, on a new layer.
  await q(`document.querySelector('#new').click()`);
  await q(`tool("Rectangle"); document.querySelectorAll('.ink')[3].click()`);
  await drag(100, 100, 300, 200);
  out.push("a rectangle: inside " + (await q(`px(200, 150)`)) + ", just outside " + (await q(`px(320, 150)`)));
  await q(`tool("Gradient"); document.querySelectorAll('.ink')[0].click()`);
  await q(`tool("Select")`);
  await drag(400, 300, 800, 400);
  await q(`tool("Gradient")`);
  await drag(400, 350, 800, 350);
  const mid = (await q(`px(600, 350)`)).split(",").map(Number);
  out.push("a gradient from black to white across a selection: its left " + (await q(`px(402, 350)`)).split(",")[0] + ", its middle near 136: " + (Math.abs(mid[0] - 136) < 12) + ", its right " + (await q(`px(798, 350)`)).split(",")[0] + ", outside " + (await q(`px(850, 350)`)));
  await q(`press("Escape")`);

  // Adjust, by its dialog: darker.
  await q(`document.querySelector('#m-adjust').click()`);
  await page.sleep(100);
  await q(`field("a-bright", -0.5)`);
  const orange = await q(`px(200, 150)`);
  await q(`document.querySelector('#a-apply').click()`);
  await wait(`px(200, 150)!=${JSON.stringify(orange)}`, 80);
  const dark = (await q(`px(200, 150)`)).split(",").map(Number);
  out.push("Adjust, brightness down: the rectangle was " + orange + " and is darker: " + (dark[0] < 180 && dark[1] < 60) + "; history: " + (await q(`steps()`)));

  // Layers: the eye, opacity, merging down.
  await q(`document.querySelector('.eye').click()`);
  await page.sleep(100);
  const hidden = await q(`px(200, 150)`);
  await q(`document.querySelector('.eye').click(); field("opacity", 0.5)`);
  await page.sleep(100);
  const half = (await q(`px(200, 150)`)).split(",").map(Number);
  out.push("the layer's eye shut: " + hidden + "; open at half: between: " + (half[0] > dark[0] && half[0] < 255));
  await q(`field("opacity", 1)`);
  out.push("layers: " + (await q(`names()`)));
  await q(`document.querySelector('#merge').click()`);
  await page.sleep(150);
  out.push("merged down: " + (await q(`names()`)) + "; the stroke and the gradient both there: " + (await q(`px(200, 720)`)) + ", " + (await q(`px(402, 350)`)).split(",")[0]);
  await q(`tool("Dropper")`);
  await click(200, 720);
  out.push("the dropper on the red stroke: " + (await q(`document.querySelector('#color').value`)));

  // A selection lifted to a layer of its own; the picture cropped to one.
  await q(`tool("Select")`);
  await drag(100, 680, 300, 760);
  await q(`document.querySelector('#m-lift').click()`);
  await page.sleep(150);
  out.push("the selection as a layer: " + (await q(`names()`)));
  await q(`document.querySelector('#m-crop').click()`);
  await page.sleep(200);
  out.push("cropped to it: " + (await q(`document.querySelector('#doc').textContent`)) + ", the stroke at its middle " + (await q(`px(100, 40)`)));

  // A picture dropped in becomes a layer; saved, the browser opens it.
  const b64 = readFileSync(new URL("./fixtures/img/rgba8.png", import.meta.url)).toString("base64");
  await q(`(()=>{const t=new DataTransfer();t.items.add(new File([Uint8Array.from(atob(${JSON.stringify(b64)}),c=>c.charCodeAt(0))],"spot.png",{type:"image/png"}));document.querySelector('#stage').dispatchEvent(new DragEvent("drop",{dataTransfer:t,bubbles:true,cancelable:true}))})()`);
  await wait(`names().startsWith("spot.png")`, 80);
  out.push("a picture dropped: " + (await q(`names()`)));
  await q(`document.querySelector('#save-png').click()`);
  await wait(`!!window.saved`, 100);
  out.push("saved: " + (await q(`(async()=>{const b=await createImageBitmap(await saved),c=new OffscreenCanvas(b.width,b.height),g=c.getContext("2d");g.drawImage(b,0,0);return savedAs+", "+b.width+" × "+b.height+", the stroke "+[...g.getImageData(100,40,1,1).data].join()})()`)));

  // A new picture.
  await q(`document.querySelector('#m-new').click()`);
  await page.sleep(100);
  await q(`field("nw", 640); field("nh", 360); document.querySelector('#make').click()`);
  await page.sleep(200);
  out.push("a new picture: " + (await q(`document.querySelector('#doc').textContent`)) + ", " + (await q(`names()`)) + ", " + (await q(`px(320, 180)`)));
  if (process.env.SHOT) await page.shot(process.env.SHOT);
};
