// Lights (examples/kreative/lights): the main flows of the photo
// library and the developing bench, driven as a person would.
//
//   cd examples/kreative/lights && ../../../compiler/target/debug/mote dev app.mote --port 5161 &
//   GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" \
//     node tests/real.mjs http://localhost:5161/ tests/kreative_lights.real.mjs
//
// It needs http (the catalogue is SQLite in the site's private files) and a
// GL context (the bench is `surface gl`). One line per check; `SHOTS=dir`
// also saves screenshots there.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const fixture = (n) => readFileSync(join(here, "fixtures/img", n)).toString("base64");

// A JPEG fixture with a camera's Exif block spliced in after its first two
// bytes: make, model, orientation (6: held on its side), and in the Exif
// sub-directory the exposure, aperture, ISO, date, focal length and lens.
const withExif = (b64) => {
  const src = Buffer.from(b64, "base64");
  const ascii = (s) => Buffer.from(s + "\0", "latin1");
  const blobs = [];
  let dataAt = 0;
  const entries = (list, base) => {
    // base: where this directory's out-of-line data starts (from the TIFF header)
    const out = Buffer.alloc(2 + list.length * 12 + 4);
    out.writeUInt16LE(list.length, 0);
    list.forEach(([tag, type, count, value], i) => {
      const o = 2 + i * 12;
      out.writeUInt16LE(tag, o); out.writeUInt16LE(type, o + 2); out.writeUInt32LE(count, o + 4);
      if (Buffer.isBuffer(value)) {
        if (value.length <= 4) value.copy(out, o + 8);
        else { out.writeUInt32LE(base + dataAt, o + 8); blobs.push(value); dataAt += value.length; }
      } else if (type == 3) out.writeUInt16LE(value, o + 8);
      else out.writeUInt32LE(value, o + 8);
    });
    return out;
  };
  const rat = (n, d) => { const b = Buffer.alloc(8); b.writeUInt32LE(n, 0); b.writeUInt32LE(d, 4); return b; };
  const make = ascii("Mote Optical"), model = ascii("Fixture 100"), date = ascii("2024:05:17 14:03:22"), lens = ascii("Fixture 50mm f/1.4");
  const ifd0n = 4, exifn = 6;
  const ifd0Size = 2 + ifd0n * 12 + 4, exifSize = 2 + exifn * 12 + 4;
  const exifAt = 8 + ifd0Size, base = exifAt + exifSize;
  const ifd0 = entries([[0x010f, 2, make.length, make], [0x0110, 2, model.length, model], [0x0112, 3, 1, 6], [0x8769, 4, 1, exifAt]], base);
  const exif = entries([[0x829a, 5, 1, rat(1, 250)], [0x829d, 5, 1, rat(28, 10)], [0x8827, 3, 1, 400], [0x9003, 2, date.length, date], [0x920a, 5, 1, rat(50, 1)], [0xa434, 2, lens.length, lens]], base);
  const tiff = Buffer.concat([Buffer.from("II*\0", "latin1"), Buffer.from([8, 0, 0, 0]), ifd0, exif, ...blobs]);
  const body = Buffer.concat([Buffer.from("Exif\0\0", "latin1"), tiff]);
  const head = Buffer.from([0xff, 0xe1, (body.length + 2) >> 8, (body.length + 2) & 255]);
  return Buffer.concat([src.subarray(0, 2), head, body, src.subarray(2)]).toString("base64");
};

const helpers = `(()=>{
  // fs.pick without a dialog: the next file field "clicked" is handed this file.
  window.give = (b64, name) => {
    const bytes = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
    HTMLInputElement.prototype.click = function () {
      if (this.type != "file") return;
      const t = new DataTransfer();
      t.items.add(new File([bytes], name));
      this.files = t.files;
      this.dispatchEvent(new Event("change"));
    };
  };
  // fs.save without a download: what would have been saved is kept here.
  window.saved = [];
  const mk = URL.createObjectURL;
  const blobs = new Map();
  URL.createObjectURL = function (b) { const u = mk.call(URL, b); blobs.set(u, b); return u; };
  const click = HTMLAnchorElement.prototype.click;
  HTMLAnchorElement.prototype.click = function () {
    if (this.download && blobs.has(this.href)) { saved.push({name: this.download, blob: blobs.get(this.href)}); return; }
    return click.call(this);
  };
  window.pixels = async (blob) => {
    const b = await createImageBitmap(blob);
    const c = new OffscreenCanvas(b.width, b.height), g = c.getContext("2d");
    g.drawImage(b, 0, 0);
    const d = g.getImageData(0, 0, b.width, b.height).data;
    let sum = 0;
    for (let i = 0; i < d.length; i += 4) sum += d[i] + d[i + 1] + d[i + 2];
    return {w: b.width, h: b.height, mean: sum / (d.length / 4 * 3), mid: [...d.slice((Math.floor(b.height / 2) * b.width + Math.floor(b.width / 2)) * 4, (Math.floor(b.height / 2) * b.width + Math.floor(b.width / 2)) * 4 + 3)]};
  };
})()`;

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, tries = 150) => { for (let i = 0; i < tries && !(await q(js)); i++) await page.sleep(100); return q(js); };
  const text = (sel) => q(`document.querySelector(${JSON.stringify(sel)})?.innerText ?? "(nothing)"`);
  const count = (sel) => q(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
  const shot = async (n) => { if (process.env.SHOTS) await page.shot(join(process.env.SHOTS, n + ".png")); };
  const mouse = async (x, y, x2, y2) => {
    await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount: 1 });
    if (x2 !== undefined) {
      for (let i = 1; i <= 6; i++) await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: x + (x2 - x) * i / 6, y: y + (y2 - y) * i / 6, button: "left", buttons: 1 });
    }
    await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: x2 ?? x, y: y2 ?? y, button: "left", buttons: 0, clickCount: 1 });
    await page.sleep(120);
  };
  const box = (sel) => q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.scrollIntoView({block:'nearest'});const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]})()`);
  // A develop slider put at a part of its travel (0 left, 1 right).
  const dial = async (id, part) => { const r = await box(`#${id} .track`); await mouse(r[0] + 6 + (r[2] - 12) * part, r[1] + r[3] / 2); };
  const tap = async (sel) => { const r = await box(sel); await mouse(r[0] + r[2] / 2, r[1] + r[3] / 2); };
  const fill = async (sel, value) => { await page.click(sel); await q(`document.querySelector(${JSON.stringify(sel)}).select?.()`); await page.type(value); };
  const choose = (sel, v) => q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.value=${JSON.stringify(v)};e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  const chord = async (key, shift) => {
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Control" });
    if (shift) await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Shift" });
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key });
    if (shift) await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Shift" });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Control" });
    await page.sleep(150);
  };
  // The bench's picture, read off the GL canvas at a part of its width and height.
  const bench = (fx, fy) => q(`(()=>{const c=document.querySelector('#gl'),g=c.getContext('webgl2'),b=new Uint8Array(4);g.bindFramebuffer(g.FRAMEBUFFER,null);g.readPixels(Math.round(c.width*${fx}),Math.round(c.height*(1-${fy})),1,1,g.RGBA,g.UNSIGNED_BYTE,b);return [b[0],b[1],b[2]]})()`);
  const lum = (p) => Math.round(p[0] * 0.2126 + p[1] * 0.7152 + p[2] * 0.0722);
  const ready = () => wait(`!document.querySelector('#booting') && !document.querySelector('#loading')`);

  try {
  await page.size(1440, 900);
  await q(helpers);
  out.push("the catalogue opens (SQLite in the page): " + (await wait(`!document.querySelector('#booting')`)) + (await count("#boot-error") ? " but: " + await text("#boot-error") : ""));

  // ---- import: three fixtures through the import dialog, one of them with Exif
  await page.click("#import-open");
  for (const [b64, name] of [[withExif(fixture("q100.jpg")), "with-exif.jpg"], [fixture("prog444.jpg"), "progressive.jpg"], [fixture("rgb8.png"), "eight-bit.png"]]) {
    await q(`give(${JSON.stringify(b64)}, ${JSON.stringify(name)})`);
    await page.click("#imp-pick");
    await wait(`[...document.querySelectorAll('.imp-row')].some(r => r.innerText.includes(${JSON.stringify(name)}))`);
  }
  out.push("three files staged for import: " + (await text("#imp-count")));
  await fill("#imp-folder", "Fixtures");
  await fill("#imp-keywords", "fixture, tiny");
  await page.click("#imp-run");
  out.push("imported, and listed in the grid: " + (await wait(`document.querySelectorAll('.cell').length == 3`)) + "; " + (await text("#source-name")) + ", " + (await text("#shown-count")));
  await page.sleep(400);
  // The Exif fixture is the first cell.
  await page.click(".cell .thumb");
  await page.sleep(300);
  out.push("Exif read from the JPEG's own bytes: " + [await text("#md-model"), await text("#md-taken"), await text("#shot-line")].join(" | "));
  out.push("  and its orientation (6) applied: " + (await text("#md-size")));

  // ---- a file let go over the window is imported at once
  await q(`(()=>{const bytes=Uint8Array.from(atob(${JSON.stringify(fixture("rgba8.png"))}),c=>c.charCodeAt(0));const t=new DataTransfer();t.items.add(new File([bytes],'dropped.png',{type:'image/png'}));document.querySelector('#app').dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:t}))})()`);
  out.push("a file dropped on the window is imported, and is the last import: " + (await wait(`document.querySelectorAll('.cell').length == 1`, 60)));
  await page.click(".cell .thumb");
  await page.key("Backspace");
  await page.sleep(200);
  await page.click("#confirm-remove");
  await page.sleep(300);
  await page.click("#src-all");
  out.push("  and removed again, after asking: " + (await wait(`document.querySelectorAll('.cell').length == 3`, 40)));
  await page.click(".cell .thumb");

  // ---- six sample pictures, drawn by the app
  await q(`[...document.querySelectorAll('.menu')].find(m => m.innerText == 'File').click()`);
  await page.sleep(150);
  await q(`[...document.querySelectorAll('[role=menuitem]')].find(m => m.innerText.includes('sample')).click()`);
  out.push("six sample pictures added: " + (await wait(`document.querySelectorAll('.cell').length == 9`, 300)));
  await page.sleep(600);
  await shot("01-grid");

  // ---- rate, flag, label, keyword
  const ids = await q(`[...document.querySelectorAll('.cell')].map(c => +c.id.slice(4))`);
  const dusk = ids[3], chart = ids[4], night = ids[5], haze = ids[6], door = ids[7], fruit = ids[8];
  await page.click(`#cell${dusk} .thumb`);
  await page.type("5"); await page.type("p"); await page.type("6");
  await page.click(`#cell${haze} .thumb`);
  await page.type("3"); await page.type("p");
  await page.click(`#cell${night} .thumb`);
  await page.type("4");
  await page.click(`#cell${door} .thumb`);
  await page.type("x");
  await page.click(`#cell${fruit} .thumb`);
  await page.type("2");
  await fill("#kw-add", "kitchen, red");
  await page.key("Enter");
  await page.sleep(300);
  out.push("keys rate, flag and label; keywords are added: " + (await q(`document.querySelector('#cell${dusk} .stars').innerText.replace(/\\s/g,'')`)) + " | " + (await q(`[...document.querySelectorAll('.kw-tag')].map(t => t.innerText.trim()).join(',')`)));
  await page.click("#md-title");
  await page.type("Five fruit");
  await page.key("Tab");
  await page.sleep(300);

  // ---- the filter bar
  await page.type("\\");
  await page.sleep(200);
  await page.click("#f-pick");
  await page.sleep(300);
  out.push("attribute filter, picks only: " + (await text("#filter-count")));
  await page.click("#f-pick");
  await q(`document.querySelectorAll('#f-stars span')[3].dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}))`);
  await page.sleep(300);
  out.push("  four stars or more: " + (await text("#filter-count")));
  await q(`document.querySelectorAll('#f-stars span')[3].dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}))`);
  await page.click("#fbar-text");
  await fill("#filter-text", "kitchen");
  await wait(`document.querySelector('#filter-count').innerText.startsWith('1 of')`, 40);
  out.push("text filter (the search battery, ranked): \"kitchen\" → " + (await text("#filter-count")));
  await fill("#filter-text", "fruit");
  await wait(`document.querySelector('#filter-count').innerText.startsWith('1 of')`, 40);
  out.push("  \"fruit\" (title, name and keyword) → " + (await text("#filter-count")));
  await fill("#filter-text", "landsc");
  await wait(`document.querySelector('#filter-count').innerText.startsWith('2 of')`, 40);
  out.push("  \"landsc\", a word's start → " + (await text("#filter-count")));
  await page.click("#fbar-meta");
  await q(`document.querySelector('#filter-text')`);
  await page.sleep(200);
  await q(`(()=>{const e=document.querySelector('#fbar-text');e.click()})()`);
  await page.sleep(100);
  await q(`document.querySelector('#filter-text') && (document.querySelector('#filter-text').value='', document.querySelector('#filter-text').dispatchEvent(new Event('input',{bubbles:true})))`);
  await page.click("#fbar-meta");
  await page.sleep(200);
  await q(`[...document.querySelectorAll('.meta-row')].find(r => r.innerText.includes('Fixture 100')).click()`);
  await page.sleep(300);
  out.push("metadata filter, camera \"Fixture 100\": " + (await text("#filter-count")));
  await page.click("#fbar-none");
  await page.sleep(200);

  // ---- sort
  await choose("#sort-by", "rating");
  await page.click("#sort-dir");
  await page.sleep(300);
  out.push("sorted by rating, highest first: the first cell is the five-star one → " + (await q(`document.querySelector('.cell').id == 'cell${dusk}'`)));
  await choose("#sort-by", "added");
  await page.click("#sort-dir");

  // ---- collections, a smart collection, a stack, a virtual copy
  await page.click(`#cell${dusk} .thumb`);
  await page.click("#coll-add");
  await fill("#name-text", "Keepers");
  await page.click("#name-ok");
  await page.sleep(300);
  await page.click("#src-all");
  await page.click(`#cell${dusk} .thumb`);
  await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Shift" });
  await page.click(`#cell${night} .thumb`);
  await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Shift" });
  out.push("a run selected with Shift: " + (await text("#sel-count")));
  const collId = await q(`document.querySelector('[id^=coll]:not(#coll-add)').id`);
  await q(`document.querySelector('#${collId}').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:60,clientY:500}))`);
  await page.sleep(200);
  await q(`[...document.querySelectorAll('[role=menuitem]')].find(m => m.innerText.includes('Add what is selected')).click()`);
  await page.sleep(300);
  out.push("a collection holds them: " + (await text(`#${collId}`)).replace(/\s+/g, " "));

  // ---- carrying: a photo onto the collection, the collection put in an order of its own, photos onto a folder
  {
  const spot = (sel, fx = 0.5) => q(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x+r.width*${fx},r.y+r.height/2]})()`);
  const mouse = (type, [x, y]) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type == "mouseReleased" ? 0 : 1, clickCount: 1 });
  const carry = async (from, to, fx = 0.5) => {
    const a = await spot(from), b = await spot(to, fx);
    await mouse("mousePressed", a);
    for (let i = 1; i <= 8; i++) await mouse("mouseMoved", [a[0] + ((b[0] - a[0]) * i) / 8, a[1] + ((b[1] - a[1]) * i) / 8]);
    await page.sleep(60);
    const over = await q(`document.querySelector('[data-over]')?.id ?? document.querySelector('[data-over]')?.className ?? "nothing"`);
    await mouse("mouseReleased", b);
    await page.sleep(300);
    return over;
  };
  await carry(`#cell${door} .thumb`, `#${collId}`);
  out.push("a photo carried onto the collection: " + (await text(`#${collId}`)).replace(/\s+/g, " "));
  await page.click(`#${collId}`);
  await page.sleep(300);
  const inColl = () => q(`[...document.querySelectorAll('.cell')].map(c => +c.id.slice(4))`);
  const was = await inColl();
  await carry(`#cell${was[0]} .thumb`, `#cell${was[was.length - 1]}`, 0.85);
  const now = await inColl();
  out.push("in the collection, the first photo carried past the last: it is last now " + (now[now.length - 1] == was[0] && now[0] == was[1]) + ", sorted by " + (await q(`document.querySelector('#sort-by').value`)));
  await carry(`#cell${now[now.length - 1]} .thumb`, `#cell${now[0]}`, 0.15);
  out.push("  and back before the first: " + (JSON.stringify(await inColl()) == JSON.stringify(was)));
  await page.click("#src-all");
  await page.sleep(200);
  await choose("#sort-by", "added");
  await page.click("#folder-add");
  await fill("#name-text", "Carried");
  await page.click("#name-ok");
  await page.sleep(300);
  await page.click(`#cell${door} .thumb`);
  const folderOf = () => q(`(()=>{const ls=[...document.querySelectorAll('.line.folder')];ls.forEach((l,i)=>l.id='folder'+i);return ls.map(l=>l.innerText.replace(/\\s+/g,' ').trim())})()`);
  const before = await folderOf();
  const to = before.findIndex((l) => l.startsWith("Carried"));
  const over = await carry(`#cell${door} .thumb`, "#folder" + to);
  const after = await folderOf();
  out.push("a photo carried onto a folder (" + (over == "folder" + to ? "marked while over it" : "over " + over) + "): " + after[to]);
  // (And back where it was, and the folder removed, for what follows.)
  await carry(`#cell${door} .thumb`, "#folder" + before.findIndex((l, i) => l != after[i] && i != to));
  out.push("  and carried back: " + (JSON.stringify(await folderOf()) == JSON.stringify(before)));
  await q(`document.querySelector('#folder${to}').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:60,clientY:300}))`);
  await page.sleep(200);
  await q(`[...document.querySelectorAll('[role=menuitem]')].find(m => m.innerText.includes('Remove (if empty)')).click()`);
  await page.sleep(300);
  await page.click(`#cell${dusk} .thumb`);
  }
  await page.click("#smart-add");
  await fill("#name-text", "Three stars up");
  await page.click("#name-ok");
  await page.sleep(300);
  await page.click("#smart-save");
  await page.sleep(300);
  out.push("a smart collection (rating ≥ 3) fills itself: " + (await text("#shown-count")));
  await page.click("#src-all");
  await page.click(`#cell${dusk} .thumb`);
  await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Shift" });
  await page.click(`#cell${chart} .thumb`);
  await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Shift" });
  await chord("g");
  await page.sleep(300);
  out.push("two photos stacked: " + (await count(".cell")) + " cells, badge " + (await text(".stack-badge")).trim());
  await page.type("s");
  await page.sleep(200);
  out.push("  the stack opened with S: " + (await count(".cell")) + " cells");
  await chord("G", true);
  await page.click(`#cell${fruit} .thumb`);
  await chord("'");
  await wait(`document.querySelectorAll('.cell').length == 10`, 40);
  out.push("a virtual copy: " + (await count(".cell")) + " cells, named " + (await q(`[...document.querySelectorAll('.cell')].map(c => c.innerText).find(t => t.includes('Copy'))?.match(/Copy \\d/)?.[0]`)));
  await shot("02-library");

  // ---- develop: exposure makes the picture on the bench lighter
  await page.click(`#cell${haze} .thumb`);
  await page.type("d");
  await ready();
  await page.sleep(700);
  const p0 = await bench(0.5, 0.75);
  await dial("d-exposure", 0.62);
  await page.sleep(400);
  const p1 = await bench(0.5, 0.75);
  out.push("Develop: exposure up, and the hills are lighter on the GL canvas: " + (lum(p1) > lum(p0) + 25) + (process.env.VERBOSE ? ` (${p0} → ${p1})` : ""));
  await dial("d-saturation", 0);
  await page.sleep(300);
  const p2 = await bench(0.5, 0.75);
  out.push("  saturation at -100 leaves grey: " + (Math.max(...p2) - Math.min(...p2) <= 3));
  await dial("d-saturation", 0.5);
  await dial("d-temp", 0.9);
  await page.sleep(300);
  const p3 = await bench(0.5, 0.75);
  out.push("  temperature up warms it (more red, less blue): " + (p3[0] - p3[2] > p1[0] - p1[2] + 20));
  await dial("d-temp", 0.5);
  await shot("03-develop");

  // ---- a preset, and the history
  await q(`[...document.querySelectorAll('.preset')].find(p => p.innerText.includes('Silver')).click()`);
  await page.sleep(400);
  const p4 = await bench(0.5, 0.75);
  out.push("a preset (black and white): grey → " + (Math.max(...p4) - Math.min(...p4) <= 3) + "; history: " + (await q(`[...document.querySelectorAll('.step')].slice(0, 3).map(s => s.innerText.trim().replace(/\\s+/g,' ')).join(' ← ')`)));
  const steps = await count(".step");
  await q(`document.querySelectorAll('.step')[1].click()`);
  await page.sleep(400);
  const p5 = await bench(0.5, 0.75);
  out.push("  one step back in the history: colour again → " + (Math.max(...p5) - Math.min(...p5) > 10) + ", steps kept: " + ((await count(".step")) == steps));
  await chord("z");
  await chord("z", true);
  await chord("z", true);
  await page.sleep(300);
  const p6 = await bench(0.5, 0.75);
  out.push("  undo, then redo twice: back at the preset → " + (Math.max(...p6) - Math.min(...p6) <= 3));
  await chord("z");

  // ---- a colour grading wheel: the angle is the hue, the distance the strength
  const wh = await box("#wheel-g");
  await mouse(wh[0] + wh[2] / 2, wh[1] + wh[3] / 2, wh[0] + wh[2] * 0.85, wh[1] + wh[3] / 2);
  await page.sleep(300);
  const p7 = await bench(0.5, 0.8);
  out.push("a drag to the right in the overall wheel: hue " + (await q(`document.querySelector('#d-ggh input').value`)) + ", and the picture takes a red cast → " + (p7[0] - p7[1] > p1[0] - p1[1] + 6) + (process.env.VERBOSE ? ` (${p7}; ${await q(`[...document.querySelectorAll('.step')].slice(0,4).map(s => s.innerText.trim()).join(' ← ')`)})` : ""));
  await chord("z");

  // ---- before and after, clipping
  await page.type("y");
  await page.sleep(400);
  const left = await bench(0.25, 0.6), right = await bench(0.75, 0.6);
  out.push("before and after, side by side: the after is the lighter → " + (lum(right) > lum(left) + 20) + (process.env.VERBOSE ? ` (${left} | ${right}; ${await q(`[...document.querySelectorAll('.step')].slice(0,4).map(s => s.innerText.trim()).join(' ← ')`)})` : ""));
  await shot("04-before-after");
  await page.type("y");

  // ---- copy the settings, paste them onto another photo
  await page.click("#copy-open");
  await page.sleep(200);
  await page.click("#copy-run");
  await page.click(`#film${fruit}`);
  await ready();
  await page.sleep(500);
  const f0 = await bench(0.5, 0.3);
  await page.click("#paste");
  await page.sleep(500);
  const f1 = await bench(0.5, 0.3);
  out.push("settings copied and pasted onto another photo: it is lighter too → " + (lum(f1) > lum(f0) + 15) + "; its history says: " + (await q(`document.querySelector('.step').innerText.trim()`)));

  // ---- crop to a square
  await page.type("r");
  await page.sleep(300);
  await choose("#crop-ratio", "1");
  await page.sleep(300);
  await page.key("Enter");
  await page.sleep(300);
  out.push("cropped 1 × 1: " + (await q(`document.querySelector('.step').innerText.trim()`)));

  // ---- local adjustment and a spot
  await page.type("K");
  await page.sleep(300);
  const ov = await box("#over");
  await mouse(ov[0] + ov[2] * 0.4, ov[1] + ov[3] * 0.4, ov[0] + ov[2] * 0.6, ov[1] + ov[3] * 0.6);
  await page.sleep(300);
  out.push("a brush stroke is a list of dabs, in the history: " + (await q(`document.querySelector('.step').innerText.trim()`)));
  await page.key("Enter");
  await page.type("q");
  await page.sleep(200);
  await mouse(ov[0] + ov[2] * 0.5, ov[1] + ov[3] * 0.5);
  await page.sleep(300);
  out.push("a spot: " + (await text("#spot-count")) + ", " + (await q(`document.querySelector('.step').innerText.trim()`)));
  await page.key("Enter");
  await shot("05-tools");

  // ---- the thumbnail follows (developed in a worker by the same sums)
  await page.type("g");
  await wait(`!document.querySelector('#filmstrip').innerText.includes('Updating thumbnails')`, 100);
  await page.sleep(500);
  const tw = await q(`(async()=>{const i=document.querySelector('#cell${fruit} .thumb');const b=await (await fetch(i.src)).blob();const p=await pixels(b);return p.w+'×'+p.h})()`);
  out.push("the grid's thumbnail is developed again, cropped square: " + tw);
  await shot("06-grid-after");

  // ---- export: one photo, resized, and it is a real JPEG of the developed picture
  await page.click(`#cell${haze} .thumb`);
  await page.click("#export-open");
  await page.sleep(200);
  await choose("#ex-resize", "long");
  await page.sleep(100);
  await fill("#ex-size", "600");
  await choose("#ex-naming", "edited");
  await page.sleep(100);
  out.push("export, named: " + (await text("#ex-example")));
  await q(`saved.length = 0`);
  await page.click("#ex-run");
  await wait(`saved.length > 0`, 300);
  const ex = await q(`(async()=>{const s=saved[0];const p=await pixels(s.blob);return {name:s.name,size:s.blob.size,...p}})()`);
  out.push("  the file: " + ex.name + ", " + ex.w + " × " + ex.h + ", a JPEG the browser reads → " + (ex.size > 2000));
  // Against the untouched original, exported the same way after a reset.
  await q(`saved.length = 0`);
  await page.type("d");
  await ready();
  await page.sleep(300);
  await page.click("#reset");
  await page.sleep(300);
  await chord("E", true);
  await page.sleep(200);
  await page.click("#ex-run");
  await wait(`saved.length > 0`, 300);
  const plain = await q(`(async()=>{const p=await pixels(saved[0].blob);return p})()`);
  out.push("  developed it is lighter than the same photo reset: " + (ex.mean > plain.mean + 10) + (process.env.VERBOSE ? ` (${ex.mean.toFixed(1)} against ${plain.mean.toFixed(1)})` : ""));
  await chord("z");
  await page.sleep(300);

  // ---- what is known about a photo goes into the exported JPEG
  await page.type("g");
  await page.click("#src-all");
  await page.click(".cell .thumb");
  await page.sleep(200);
  await q(`saved.length = 0`);
  await chord("E", true);
  await page.sleep(200);
  await choose("#ex-resize", "none");
  await page.click("#ex-run");
  await wait(`saved.length > 0`, 200);
  out.push("the exported JPEG carries an Exif block again: " + (await q(`(async()=>{const b=new Uint8Array(await saved[0].blob.arrayBuffer());const t=new TextDecoder('latin1').decode(b.slice(0,600));return (b[2]==255&&b[3]==225&&t.includes('Exif'))+', camera '+(t.includes('Fixture 100'))+', keywords '+(t.includes('f\0i\0x\0t\0u\0r\0e'))})()`)));

  // ---- a snapshot, auto tone, and synchronising two photos
  await page.click(`#cell${night} .thumb`);
  await page.type("d");
  await ready();
  await page.sleep(400);
  await tap("#auto-tone");
  await page.sleep(500);
  out.push("auto tone reads the picture and sets the sliders: " + (await q(`document.querySelector('.step').innerText.trim()`)) + ", exposure " + (await q(`document.querySelector('#d-exposure input').value`)));
  await chord("n");
  await fill("#name-text", "After auto");
  await page.click("#name-ok");
  await page.sleep(300);
  await q(`document.querySelector('#dev-left').scrollTo(0, 5000)`);
  out.push("a snapshot is kept by name: " + (await q(`[...document.querySelectorAll('.snap')].map(s => s.innerText.trim()).join(', ') || [...document.querySelectorAll('.panel-head')].filter(h => h.innerText.includes('Snapshots')).length + ' panel (folded)'`)));
  await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Control" });
  await page.click(`#film${door}`);
  await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Control" });
  await page.click(`#film${night}`);
  await page.sleep(300);
  out.push("two selected in the filmstrip: " + (await text("#sel-count")));

  // ---- the other modules
  await page.click("#mod-print");
  await page.sleep(300);
  await q(`saved.length = 0`);
  await page.click("#sheet-run");
  await wait(`saved.length > 0`, 300);
  const sheet = await q(`(async()=>{const p=await pixels(saved[0].blob);return saved[0].name+', '+p.w+' × '+p.h})()`);
  out.push("Print: a sheet of the selected photos as a picture: " + sheet);
  await page.click("#mod-web");
  await page.sleep(300);
  await q(`saved.length = 0`);
  await page.click("#web-run");
  await wait(`saved.length > 0`, 300);
  out.push("Web: a gallery as a .zip: " + (await q(`(async()=>{const b=new Uint8Array(await saved[0].blob.arrayBuffer());const t=new TextDecoder('latin1').decode(b);return saved[0].name+', '+(t.includes('index.html')&&t.includes('images/001-')&&t.includes('thumbs/002-'))})()`)));
  await page.click("#mod-slideshow");
  await ready();
  const before = await text("#slide-count");
  await fill("#slide-secs", "1");
  await page.click("#slide-play");
  await page.sleep(2600);
  out.push("Slideshow: it moves on by itself: " + before + " → " + (await text("#slide-count")));
  await page.click("#slide-play");
  await page.click("#mod-map");
  await page.sleep(200);
  await fill("#map-lat", "48.8584");
  await fill("#map-lon", "2.2945");
  await page.click("#map-set");
  await page.sleep(300);
  out.push("Map: a place given by hand: " + (await text("#map-place")) + "; " + (await text("#map-count")));
  await page.click("#mod-library");
  await page.type("g");
  await page.sleep(300);

  // ---- the catalogue is still there after a reload
  await page.reload();
  await q(helpers);
  await wait(`!document.querySelector('#booting') && document.querySelectorAll('.cell, .film').length > 0`);
  await page.sleep(500);
  out.push("after a reload the catalogue is as it was: " + (await count(".film")) + " photos, the five-star one still " + (await q(`[...document.querySelectorAll('.film')].map(f => f.innerText.replace(/\\s/g,'')).find(t => t.length == 5) ?? 'missing'`)));
  await shot("07-reloaded");

  // ---- other kinds of file: a TIFF (stored upside down, in Adobe RGB), and a camera's raw file, by the preview in it
  await page.click("#mod-library");
  await page.type("g");
  await page.click("#src-all");
  await page.sleep(300);
  for (const [file, name] of [["formats/rgb-exif.tif", "scan.tif"], ["formats/fake.dng", "frame.dng"], ["formats/bare.nef", "bare.nef"]]) {
    await q(`(()=>{const bytes=Uint8Array.from(atob(${JSON.stringify(fixture(file))}),c=>c.charCodeAt(0));const t=new DataTransfer();t.items.add(new File([bytes],${JSON.stringify(name)}));document.querySelector('#app').dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:t}))})()`);
    const had = await count(".cell");
    if (name == "bare.nef") {
      out.push(`${name}, a raw file with no preview in it: ` + (await wait(`[...document.querySelectorAll('*')].some(e => e.children.length == 0 && e.innerText?.includes('was not imported'))`, 60) ? "refused, and said so" : "nothing said"));
      break;
    }
    await wait(`document.querySelectorAll('.cell').length == ${had + 1}`, 80);
    await q(`(()=>{document.querySelector('#newest')?.removeAttribute('id');[...document.querySelectorAll('.cell')].at(-1).querySelector('.thumb').id="newest"})()`);
    await tap("#newest");
    await page.sleep(300);
    out.push(`${name} imported: ` + [await text("#md-kind"), await text("#md-size"), await text("#md-model"), await text("#md-taken")].join(" | "));
  }
  await shot("08-other-kinds");
  } catch (e) {
    out.push("stopped after the line above: " + e.message.split("\n")[0]);
    await shot("99-stopped");
  }
  return out;
};
