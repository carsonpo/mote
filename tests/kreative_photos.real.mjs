// Photos (examples/kreative/photos): the main flows, driven as a person
// would and read back off the canvas.
//
//   mote dev examples/kreative/photos/app.mote --port 5100 &
//   node tests/real.mjs http://localhost:5100/ tests/kreative_photos.real.mjs
//
// SHOTS=/some/dir keeps a screenshot after each part.
import { readFileSync } from "node:fs";

const other = (n) => readFileSync(new URL("./fixtures/img/formats/" + n, import.meta.url)).toString("base64");

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const shots = process.env.SHOTS;
  const shot = async (name) => { if (shots) await page.shot(`${shots}/${name}.png`); };
  await page.size(1440, 900);
  await page.sleep(900);

  // Where a pixel of the picture is on the screen, and what colour it is there.
  const at = async (x, y) => {
    const r = await q(`(()=>{const c=document.querySelector('#canvas'),r=c.getBoundingClientRect();return [r.x,r.y,r.width/c.width]})()`);
    return [r[0] + x * r[2], r[1] + y * r[2]];
  };
  const px = (x, y) => q(`(()=>{const d=document.querySelector('#canvas').getContext('2d').getImageData(${x},${y},1,1).data;return [d[0],d[1],d[2],d[3]].join(',')})()`);
  const mouse = (type, x, y, buttons = 1) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type == "mouseReleased" ? 0 : buttons, clickCount: 1 });
  const drag = async (pts) => {
    const p0 = await at(...pts[0]);
    await mouse("mouseMoved", p0[0], p0[1], 0);
    await mouse("mousePressed", p0[0], p0[1]);
    for (const p of pts.slice(1)) { const s = await at(...p); await mouse("mouseMoved", s[0], s[1]); await page.sleep(15); }
    const pe = await at(...pts[pts.length - 1]);
    await mouse("mouseReleased", pe[0], pe[1]);
    await page.sleep(250);
  };
  const tap = async (x, y) => drag([[x, y]]);
  const key = async (k, mods = []) => {
    for (const m of mods) await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: m });
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: k });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k });
    for (const m of mods) await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: m });
    await page.sleep(120);
  };
  const menu = async (name, item) => { await page.click(`#menu-${name}`); await page.sleep(80); await q(`document.querySelector('${item}').click()`); await page.sleep(250); };
  const text = (sel) => q(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? 'missing'`);
  const count = (sel) => q(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
  const layerNames = () => q(`[...document.querySelectorAll('#layer-list .layer')].map(n=>n.dataset.layer).join(' / ')`);
  const steps = () => q(`[...document.querySelectorAll('#panel-history .step')].map(n=>n.dataset.step).join(', ')`);
  const tab = async (t) => { await q(`document.querySelector('[data-tab="${t}"]').click()`); await page.sleep(80); };
  const setRange = async (sel, v) => { await q(`(()=>{const n=document.querySelector(${JSON.stringify(sel)});n.value=${v};n.dispatchEvent(new Event('input',{bubbles:true}));n.dispatchEvent(new Event('change',{bubbles:true}))})()`); await page.sleep(120); };
  const focusApp = () => q(`document.querySelector('#app').focus()`);

  // 1. It opens with a document.
  out.push("opens with " + await text("#doc-title") + ", " + await text("#doc-size") + ", " + await text("#layer-count") + "; the paper is " + await px(600, 400));

  // 2. A new document from the dialog.
  await menu("file", "#m-new");
  await q(`(()=>{for(const [s,v] of [['#new-w',800],['#new-h',600]]){const n=document.querySelector(s);n.value=v;n.dispatchEvent(new Event('input',{bubbles:true}))}})()`);
  await page.click("#new-create"); await page.sleep(400);
  out.push("new document: " + await text("#doc-size") + ", named " + (await text("#doc-title")).split(" @")[0] + ", layers: " + await layerNames());
  await menu("view", "#m-fit");

  // 3. A brush stroke, read back.
  await tab("History");
  await focusApp();
  await key("b");
  await setRange("#opt-size input", 40);
  await q(`document.querySelector('#chip-fg').click()`);
  await q(`(()=>{const n=document.querySelector('#hex');n.value='e11d48';n.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await page.sleep(100);
  await drag([[100, 100], [200, 100], [300, 100], [400, 100], [520, 100]]);
  out.push("a red stroke from 100 to 520 across y = 100: on it " + await px(250, 100) + ", beside it " + await px(250, 200) + "; history: " + await steps());
  await shot("03-stroke");

  // 4. Layers: add, paint on it, reorder, opacity, hide.
  await page.click("#add-layer"); await page.sleep(150);
  await q(`(()=>{const n=document.querySelector('#hex');n.value='2563eb';n.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await drag([[250, 40], [250, 100], [250, 200]]);
  out.push("a second layer with a blue stroke down x = 250: where they cross " + await px(250, 100) + "; layers (top first): " + await layerNames());
  await page.click("#layer-down"); await page.sleep(250);
  out.push("lowered under the background: layers " + await layerNames() + "; the crossing shows " + await px(250, 100));
  await page.click("#layer-up"); await page.sleep(250);
  await setRange("#layer-opacity", 0.5);
  out.push("raised again and set to 50%: the crossing " + await px(250, 100) + ", the blue alone " + await px(250, 180) + " (" + await text("#layer-opacity-text") + ")");
  await q(`document.querySelector('#layer-list .layer .eye').click()`); await page.sleep(250);
  out.push("hidden: the crossing is " + await px(250, 100));
  await q(`document.querySelector('#layer-list .layer .eye').click()`); await page.sleep(250);
  await setRange("#layer-opacity", 1);

  // 5. A selection keeps paint inside it.
  await key("m");
  await drag([[450, 300], [550, 350], [650, 450]]);
  out.push("a marquee from 450, 300 to 650, 450: " + await text("#sel-size"));
  await menu("edit", "#m-fill");
  out.push("filled with the foreground: inside " + await px(500, 350) + ", outside " + await px(700, 500));
  await shot("05-selection");
  await menu("select", "#m-inverse");
  out.push("inverse: " + await text("#sel-size"));
  await menu("select", "#m-none");
  out.push("deselected: " + (await count("#sel-size") == 0 ? "no selection" : "still selected"));

  // 6. An adjustment (invert), then undo and redo.
  await q(`document.querySelectorAll('#layer-list .layer .thumb')[1].click()`); await page.sleep(100);
  const before = await px(700, 500);
  await page.click("#menu-image"); await page.sleep(60); await q(`document.querySelector('#m-invert').click()`); await page.sleep(500);
  out.push("the background inverted: " + before + " became " + await px(700, 500));
  await focusApp();
  await key("z", ["Control"]); await page.sleep(300);
  out.push("undo: " + await px(700, 500) + " (" + await text("#last-step") + ")");
  await key("Z", ["Control"]); await page.sleep(300);
  out.push("redo: " + await px(700, 500) + " (" + await text("#last-step") + ")");
  await key("z", ["Control"]); await page.sleep(300);
  await q(`document.querySelectorAll('#layer-list .layer .thumb')[1].click()`); await page.sleep(100);

  // 7. Brightness with a preview, as a dialog.
  await page.click("#menu-image"); await page.sleep(60); await q(`document.querySelector('#m-brightness').click()`); await page.sleep(300);
  await setRange('.op-slider[data-key="brightness"] input', -60); await page.sleep(500);
  const tried = await px(700, 500);
  await page.click("#op-ok"); await page.sleep(400);
  out.push("brightness −60 on white: previewed " + tried + ", kept " + await px(700, 500));

  // 8. A filter on a selection only.
  await focusApp();
  await key("m");
  await drag([[40, 60], [200, 100], [460, 140]]);
  await page.click("#menu-filter"); await page.sleep(60); await q(`document.querySelector('#m-mosaic').click()`); await page.sleep(400);
  await setRange('.op-slider[data-key="size"] input', 30); await page.sleep(500);
  await page.click("#op-ok"); await page.sleep(400);
  out.push("mosaic inside a marquee over the red stroke: the stroke's edge at 110, 82 went from 255,255,255,255 to " + await px(110, 82) + "; outside the marquee, the stroke at 480, 100 is still " + await px(480, 100) + " and the paper at 600, 30 " + await px(600, 30));
  await menu("select", "#m-none");
  await shot("08-filter");

  // 9. History panel: step back by pressing a state.
  await tab("History");
  const n0 = await count("#panel-history .step");
  await q(`document.querySelectorAll('#panel-history .step')[2].click()`); await page.sleep(400);
  out.push("history has " + n0 + " steps; back at the third (" + await text("#last-step") + "): layers " + await layerNames() + ", the fill is " + await px(500, 350));
  await q(`(()=>{const s=document.querySelectorAll('#panel-history .step');s[s.length-1].click()})()`); await page.sleep(400);
  out.push("forward to the last (" + await text("#last-step") + "): the fill is " + await px(500, 350));

  // 10. A layer mask from a selection, and an adjustment layer over everything.
  await tab("Layers");
  await q(`document.querySelectorAll('#layer-list .layer .thumb')[0].click()`); await page.sleep(100);
  await focusApp(); await key("m");
  await drag([[450, 300], [500, 400], [550, 450]]);
  await page.click("#add-mask"); await page.sleep(400);
  out.push("a mask from a selection on the top layer: inside it the fill is still " + await px(500, 350) + ", outside it shows the background " + await px(600, 350) + "; mask thumbnails: " + await count("#layer-list .mask-thumb") + "; " + await text("#mask-flag"));
  await menu("select", "#m-none");
  await tab("Adjustments");
  await q(`document.querySelector('[data-adj="invert"]').click()`); await page.sleep(700);
  out.push("an Invert adjustment layer on top: the fill reads " + await px(500, 350) + ", the background " + await px(600, 350) + "; layers: " + await layerNames());
  await q(`document.querySelector('#layer-list .layer .eye').click()`); await page.sleep(500);
  out.push("the adjustment hidden: the fill is " + await px(500, 350) + " again");

  // 11. Kept in the browser as a Photos document, and opened again in a second tab.
  await menu("file", "#m-save-local"); await page.sleep(1500);
  await menu("file", "#m-new"); await page.click("#new-create"); await page.sleep(500);
  out.push("a second document beside the first: " + await count(".doc-tab") + " tabs, " + await text("#layer-count"));
  await page.click("#menu-file"); await page.sleep(80);
  await q(`[...document.querySelectorAll('.mi')].find(n=>n.textContent.includes('Open from This Browser')).click()`); await page.sleep(400);
  await q(`document.querySelector('.recent button').click()`); await page.sleep(2000);
  out.push("the saved document opened again: " + await text("#doc-size") + ", layers: " + await layerNames() + "; the fill " + await px(500, 350) + ", masked out at " + await px(600, 350) + "; tabs: " + await count(".doc-tab"));
  await q(`document.querySelector('.doc-name').click()`); await page.sleep(500);
  out.push("back on the first tab: " + (await text("#doc-title")).split(" @")[0] + ", " + await text("#layer-count"));

  // 12. Export: the picture as a PNG.
  await q(`(()=>{window.__saved=[];const c=HTMLAnchorElement.prototype.click;HTMLAnchorElement.prototype.click=function(){if(this.download){window.__saved.push(this.download);return}c.call(this)}})()`);
  await menu("file", "#m-quick-export"); await page.sleep(900);
  out.push("quick export saved: " + await q(`window.__saved.join(', ')`));
  await menu("file", "#m-save"); await page.sleep(1200);
  out.push("saved as a document: " + await q(`window.__saved.join(', ')`));
  await shot("10-end");

  // 13. Other kinds of picture: a TIFF, a GIF, a BMP and a WebP let go over the window, each a layer.
  for (const n of ["rgba-alpha.tif", "pal-87a.gif", "rgba-masks.bmp", "web-rgba.webp"]) {
    await q(`(()=>{const bytes=Uint8Array.from(atob(${JSON.stringify(other(n))}),c=>c.charCodeAt(0));const t=new DataTransfer();t.items.add(new File([bytes],${JSON.stringify(n)}));document.querySelector('#app').dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:t}))})()`);
    await page.sleep(700);
  }
  out.push("a TIFF, a GIF, a BMP and a WebP dropped on the window: " + await text("#layer-count") + ": " + await layerNames());
  // A moving GIF opened as a document: a layer for each frame.
  await q(`(()=>{const bytes=Uint8Array.from(atob(${JSON.stringify(other("moving.gif"))}),c=>c.charCodeAt(0));HTMLInputElement.prototype.click=function(){const t=new DataTransfer();t.items.add(new File([bytes],"moving.gif"));this.files=t.files;this.dispatchEvent(new Event("change"))}})()`);
  await menu("file", "#m-open"); await page.sleep(1200);
  out.push("a moving GIF opened: " + (await text("#doc-title")).split(" @")[0] + ", " + await text("#doc-size") + ", layers: " + await layerNames());
  // And out again as a TIFF.
  await q(`window.__saved=[]`);
  await menu("file", "#m-export"); await page.sleep(300);
  await q(`(()=>{const s=[...document.querySelectorAll('select')].find(s=>[...s.options].some(o=>o.value=='tiff'));s.value='tiff';s.dispatchEvent(new Event('input',{bubbles:true}));s.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await page.click("#export-go"); await page.sleep(1200);
  out.push("exported as TIFF: " + await q(`window.__saved.join(', ')`));
  await shot("11-other-kinds");
  return out;
};
