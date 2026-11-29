// Illustrations (examples/kreative/illustrations): the main flows of the vector editor,
// driven with real pointer and key input on the canvas. One line per check.
//   mote build examples/kreative/illustrations/app.mote --out <dir>
//   node tests/real.mjs <dir>/index.html tests/kreative_illustrations.real.mjs
// ILLUSTRATIONS_SHOTS=<folder> also saves a screenshot at each stage.
import { readFileSync } from "node:fs";

export default async (page) => {
  const out = [];
  try {
    await run(page, out);
  } catch (e) {
    out.push("stopped: " + e.message.split("\n")[0]);
  }
  return out;
};

async function run(page, out) {
  const q = (js) => page.eval(js);
  const shots = process.env.ILLUSTRATIONS_SHOTS;
  let shotN = 0;
  const shot = async (name) => { if (shots) await page.shot(`${shots}/${String(++shotN).padStart(2, "0")}-${name}.png`); };
  await page.size(1440, 900);
  await page.sleep(900);
  const text = (sel) => q(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? ""`);
  const probe = async () => JSON.parse(await text("#probe"));
  const view = async () => (await text("#view")).split(" ").map(Number);
  const cv = async () => q(`(()=>{const r=document.querySelector('#canvas').getBoundingClientRect();return [r.x,r.y,r.width,r.height]})()`);
  // a document point as a screen point
  const at = async (x, y) => { const [z, px, py] = await view(); const c = await cv(); return [c[0] + x * z + px, c[1] + y * z + py]; };
  const mouse = (type, x, y, extra = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...extra });
  const hover = async (x, y) => { const p = await at(x, y); await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1], button: "none", buttons: 0 }); await page.sleep(20); };
  const drag = async (x0, y0, x1, y1, steps = 6) => {
    const a = await at(x0, y0), b = await at(x1, y1);
    await mouse("mousePressed", a[0], a[1]);
    for (let i = 1; i <= steps; i++) await mouse("mouseMoved", a[0] + (b[0] - a[0]) * i / steps, a[1] + (b[1] - a[1]) * i / steps);
    await mouse("mouseReleased", b[0], b[1]);
    await page.sleep(60);
  };
  const press = async (x, y) => { const a = await at(x, y); await mouse("mousePressed", a[0], a[1]); await mouse("mouseReleased", a[0], a[1]); await page.sleep(40); };
  const keyDown = (key) => page.send("Input.dispatchKeyEvent", { type: "keyDown", key });
  const keyUp = (key) => page.send("Input.dispatchKeyEvent", { type: "keyUp", key });
  const key = async (k) => { await keyDown(k); await keyUp(k); await page.sleep(30); };
  const cmd = async (k, more = []) => { await keyDown("Meta"); for (const m of more) await keyDown(m); await keyDown(k); await keyUp(k); for (const m of more) await keyUp(m); await keyUp("Meta"); await page.sleep(50); };
  const menu = async (m, item) => { await page.click(m); await page.sleep(60); await page.click(item); await page.sleep(80); };
  const focusCanvas = async () => { await q(`document.querySelector('#app').focus()`); };
  const setNum = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.focus();e.value=${JSON.stringify(String(v))};e.dispatchEvent(new Event('change',{bubbles:true}));e.blur()})()`); await page.sleep(60); await focusCanvas(); };
  const near = (a, b, tol = 1) => Math.abs(a - b) <= tol;

  // ---- it opens with a document
  let p = await probe();
  out.push(`opens with a welcome document: ${p.objects} objects on ${await text("#layer-count")}, ${p.boards} artboard`);
  await shot("open");
  // the sky is a gradient the canvas itself paints: far more colours down it than any number of bands
  const skyAt = await at(40, 0), skyTo = await at(40, 500), c0 = await cv();
  const sky = await q(`(()=>{const c=document.querySelector('#canvas'),r=c.width/c.clientWidth,x=Math.round(${skyAt[0] - c0[0]}*r),y0=Math.round(${skyAt[1] - c0[1]}*r),y1=Math.round(${skyTo[1] - c0[1]}*r),d=c.getContext('2d').getImageData(x,y0,1,y1-y0).data,s=new Set();for(let i=0;i<d.length;i+=4)s.add(d[i]<<16|d[i+1]<<8|d[i+2]);return [s.size,y1-y0]})()`);
  out.push(`the sky's gradient on the canvas: ${sky[0] > 150 ? "over 150" : sky[0]} colours down ${sky[1] > 300 ? "its" : sky[1]} rows (painted as bands it had 90 at most)`);

  // ---- a new document
  await menu("#m-file", "#mi-new");
  await page.click("#new-go"); await page.sleep(200);
  await focusCanvas();
  p = await probe();
  out.push(`File > New makes an empty document: ${p.objects} objects, tab "${(await text("#tabs")).includes("Untitled-1") ? "Untitled-1" : "?"}"`);

  // ---- shapes
  await key("m");
  await drag(100, 100, 300, 220);
  p = await probe();
  out.push(`rectangle tool (M), dragged 100,100 → 300,220: ${p.name}, box ${p.box.join(" ")}, ${p.pts.length} anchors, closed ${p.closed}`);
  await key("l");
  await drag(400, 100, 560, 260);
  p = await probe();
  out.push(`ellipse tool (L), dragged 400,100 → 560,260: ${p.name}, box ${p.box.join(" ")}, ${p.pts.length} anchors`);
  await page.click("#tool-star");
  await drag(700, 200, 700, 120);
  p = await probe();
  out.push(`star tool, dragged out 80 from 700,200: ${p.name}, ${p.pts.length} anchors`);
  await shot("shapes");

  // ---- the pen: a corner, a curve, a corner; Enter ends it
  await key("p");
  await press(120, 400);
  await drag(220, 340, 270, 340);
  await press(340, 400);
  await key("Enter");
  p = await probe();
  const mid = p.pts[1] || [];
  out.push(`pen (P): press, drag, press, Enter → ${p.name} of ${p.pts.length} anchors, open ${!p.closed}; the dragged one is smooth with handles at ${mid[2]},${mid[3]} and ${mid[4]},${mid[5]}`);
  // a closed triangle
  await press(420, 420); await press(520, 420); await press(470, 340); await press(420, 420);
  p = await probe();
  out.push(`pen: three presses and one on the first anchor closes the path: ${p.pts.length} anchors, closed ${p.closed}, pen done ${!p.pen}`);
  await shot("pen");

  // ---- direct selection: move one anchor
  await key("a");
  await press(470, 340);
  let before = await probe();
  await drag(470, 340, 470, 300);
  p = await probe();
  const moved = p.pts.find((a) => near(a[0], 470) && near(a[1], 300));
  out.push(`direct selection (A): the top anchor dragged up 40 → ${before.psel} anchor selected, now at ${moved ? moved[0] + "," + moved[1] : "?"}; the others stay: ${p.pts.filter((a) => near(a[1], 420)).length} at y 420`);

  // ---- a handle of the pen curve
  await press(220, 340);
  before = await probe();
  await drag(270, 340, 270, 300);
  p = await probe();
  const sm = p.pts[1] || [];
  out.push(`a smooth anchor's handle dragged from 270,340 to 270,300: out handle ${sm[4]},${sm[5]}, its twin stays in line at ${sm[2]},${sm[3]}`);

  // ---- fill and stroke
  await key("v");
  await press(200, 160);
  await page.click("#chip-fill"); await page.sleep(80);
  await q(`document.querySelectorAll(':popover-open .sw')[6].click()`); await page.sleep(80);
  await page.click("#chip-fill"); await focusCanvas();
  await setNum("#cb-weight", 6);
  p = await probe();
  out.push(`the rectangle selected (V), a swatch pressed for its fill and 6 typed for its stroke: fill ${p.fill}, stroke ${p.stroke}, weight ${p.sw}`);
  await shot("fill");

  // ---- group and ungroup
  await cmd("a");
  p = await probe();
  const all = p.sel;
  await cmd("g");
  p = await probe();
  out.push(`select all (⌘A): ${all} objects; group (⌘G): ${p.sel} selected, ${p.groups} group`);
  await cmd("g", ["Shift"]);
  p = await probe();
  out.push(`ungroup (⇧⌘G): ${p.sel} selected, ${p.groups} groups`);

  // ---- align
  await key("Escape");
  await press(200, 160);
  await keyDown("Shift"); await press(480, 180); await keyUp("Shift");
  p = await probe();
  await q(`[...document.querySelectorAll('.ptab')].find(b=>b.textContent==='Align').click()`); await page.sleep(80);
  await page.click("#al-bottom"); await page.sleep(80);
  await focusCanvas(); await key("Escape"); await press(200, 200);
  let p2 = await probe();
  out.push(`rectangle (bottom at 220) and ellipse (bottom at 260) selected (${p.sel}), Align > bottom edges: the rectangle's box is now ${p2.box.join(" ")}`);
  await shot("align");

  // ---- a boolean: the ellipse moved over the rectangle, then united
  await focusCanvas();
  await key("Escape");
  await drag(480, 180, 300, 180);
  await cmd("a");
  await key("Escape");
  await press(150, 200);
  await keyDown("Shift"); await press(360, 180); await keyUp("Shift");
  p = await probe();
  await q(`[...document.querySelectorAll('.ptab')].find(b=>b.textContent==='Pathfinder').click()`); await page.sleep(80);
  await page.click("#pf-unite"); await page.sleep(300);
  p2 = await probe();
  out.push(`ellipse dragged onto the rectangle, both selected (${p.sel}), Pathfinder > Unite: ${p2.sel} ${p2.name.toLowerCase()} of ${p2.pts.length} anchors, box ${p2.box.join(" ")}`);
  await shot("unite");

  // ---- undo and redo
  await focusCanvas();
  const steps = await text("#steps");
  await cmd("z");
  p = await probe();
  out.push(`undo (⌘Z) after Unite (${steps}): ${p.objects} objects again, ${await text("#steps")}`);
  await cmd("z", ["Shift"]);
  p = await probe();
  out.push(`redo (⇧⌘Z): ${p.objects} objects, ${await text("#steps")}`);

  // ---- export SVG
  await menu("#m-file", "#mi-export-svg");
  await page.sleep(300);
  const svg = await text("#svg-out");
  const paths = (svg.match(/<path /g) || []).length;
  out.push(`File > Export SVG: ${svg.startsWith("<svg xmlns=\"http://www.w3.org/2000/svg\"") ? "an <svg>" : "?"} with viewBox ${(svg.match(/viewBox="([^"]+)"/) || [])[1]}, ${paths} paths, ${(svg.match(/C[-0-9. ]+/g) || []).length > 0 ? "curves as C" : "no curves"}, a layer group ${/<g id="Layer_1" data-layer="true">/.test(svg)}, ends ${svg.trim().endsWith("</svg>")}`);
  const united = (svg.match(/<path d="[^"]+" fill="#ffffff" stroke="#000000"/g) || []).find((t) => /C/.test(t) && /L/.test(t)) || "";
  out.push(`  the united shape is one path of lines and curves with the top shape's look: ${united.length > 0}, closed ${/Z" fill/.test(united)}; the pen's curve keeps its handles: ${/M120 400C120 400 [-0-9. ]+ 220 340/.test(svg)}`);
  if (process.env.ILLUSTRATIONS_DUMP) out.push(svg);

  // ---- type on a point
  await focusCanvas();
  await key("t"); await press(700, 420); await page.sleep(150);
  await page.type("Hi there"); await key("Escape"); await page.sleep(120);
  p = await probe();
  out.push(`type tool (T): a press, "Hi there" typed, Escape → a ${p.kind} object named "${p.name}", ${p.box[2] - p.box[0] > 40 ? "measured on the page" : "not measured"}, tool back to ${p.tool}`);

  // ---- a clipping mask and a compound path
  await key("Escape");
  await press(700, 200);
  await keyDown("Shift"); await press(445, 400); await keyUp("Shift");
  await cmd("8");
  p = await probe();
  out.push(`star and triangle selected, Make Compound Path (⌘8): ${p.sel} ${p.name.toLowerCase()} of ${p.subs} contours`);
  await cmd("z");

  // ---- PNG: the canvas's own drawing, on a surface off the page, read back
  await menu("#m-file", "#mi-export");
  await page.click("#ex-png"); await page.click("#ex-preview");
  let info = "";
  for (let i = 0; i < 40 && !info; i++) { await page.sleep(250); info = await q(`document.querySelector('#modal')?.textContent.match(/[0-9]+ × [0-9]+ px · [0-9]+ KB/)?.[0] ?? ''`); }
  out.push(`Export > PNG > Preview: ${info || "nothing"}, shown ${await q(`!!document.querySelector('#png-preview')`)}`);
  // the PNG is the canvas's own drawing: the same colours at the same places of the document
  const same = [];
  for (const [x, y] of [[200, 200], [700, 200], [50, 50]]) {
    const sp = await at(x, y), c1 = await cv();
    const onCanvas = await q(`(()=>{const c=document.querySelector('#canvas'),r=c.width/c.clientWidth;return [...c.getContext('2d').getImageData(Math.round(${sp[0] - c1[0]}*r),Math.round(${sp[1] - c1[1]}*r),1,1).data].slice(0,3)})()`);
    const inPng = await q(`(async()=>{const i=new Image();i.src=document.querySelector('#png-preview').src;await i.decode();const c=new OffscreenCanvas(i.naturalWidth,i.naturalHeight),g=c.getContext('2d');g.drawImage(i,0,0);return [...g.getImageData(${x},${y},1,1).data]})()`);
    const hex = (c) => "#" + c.slice(0, 3).map((v) => v.toString(16).padStart(2, "0")).join("");
    same.push(inPng[3] == 0 ? `clear (the canvas shows the artboard, ${hex(onCanvas)})` : onCanvas.every((v, i) => Math.abs(v - inPng[i]) <= 2) ? hex(inPng) : `canvas ${onCanvas} png ${inPng}`);
  }
  out.push(`the PNG has the canvas's colours: in the united shape ${same[0]}, in the star ${same[1]}; where nothing is drawn it is ${same[2]}`);
  await page.click("#modal-close"); await focusCanvas();
  await shot("end");

  // ---- the SVG read back in
  await q(`(()=>{const dt=new DataTransfer();dt.items.add(new File([${JSON.stringify(svg)}],'back.svg',{type:'image/svg+xml'}));document.querySelector('#app').dispatchEvent(new DragEvent('drop',{dataTransfer:dt,bubbles:true,cancelable:true}))})()`);
  await page.sleep(500); await focusCanvas();
  await cmd("a");
  p = await probe();
  out.push(`the exported SVG dropped on the window opens as a document: ${p.objects} paths (${paths} were written), the united one again ${p.pts.length} anchors, tab "${(await text("#tabs")).includes("back") ? "back" : "?"}"`);

  // ---- type to outlines, through a font file (tests/fixtures/font: A is a triangle 600 wide and 700 high in 1000)
  const drop = (b64, name, type) => q(`(()=>{const dt=new DataTransfer();dt.items.add(new File([Uint8Array.from(atob(${JSON.stringify(b64)}),c=>c.charCodeAt(0))],${JSON.stringify(name)},{type:${JSON.stringify(type)}}));document.querySelector('#app').dispatchEvent(new DragEvent('drop',{dataTransfer:dt,bubbles:true,cancelable:true}))})()`);
  const typed = `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="300"><text x="50" y="150" font-family="Mote Test" font-size="100" fill="#cc0000">AVo fi</text></svg>`;
  await drop(Buffer.from(typed).toString("base64"), "type.svg", "image/svg+xml");
  await page.sleep(500);
  await drop(readFileSync(new URL("./fixtures/font/mote-test.ttf", import.meta.url)).toString("base64"), "mote-test.ttf", "font/ttf");
  await page.sleep(800); await focusCanvas();
  await cmd("a");
  const had = await probe();
  await page.click("#m-type"); await page.sleep(100);
  await page.click("#mi-outlines"); await page.sleep(900);
  p = await probe();
  out.push(`a font file dropped is a family the browser has: ${await q(`document.fonts.check('20px "Mote Test"')`)}; Type > Create Outlines turns the ${had.kind} "AVo fi" set in it into ${p.objects} paths in ${p.groups} group (the ligature fi is one, the space none); "${p.name}" is ${JSON.stringify(p.pts.map((a) => [a[0], a[1]]))}, fill ${p.fill}; the group's box ${JSON.stringify(p.box)}`);
}
