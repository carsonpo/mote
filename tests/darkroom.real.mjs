// The darkroom example: the img battery, checked against the browser's own
// codecs (which share no code with it), and a 20-megapixel photo opened with
// the page kept live.
const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;
const setField = (id, v) =>
  `(()=>{const e=document.querySelector('#${id}');e.value=${JSON.stringify(String(v))};e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`;

// Helpers the page gets: the browser's decode of a picture, and a way to
// hand `fs.pick` a file without a dialog.
const helpers = `(()=>{
  window.pixels = async (src, w, h) => {
    const b = await createImageBitmap(src instanceof Blob ? src : await (await fetch(src)).blob());
    const c = new OffscreenCanvas(w ?? b.width, h ?? b.height), g = c.getContext("2d", {willReadFrequently: true});
    g.imageSmoothingQuality = "high";
    g.drawImage(b, 0, 0, c.width, c.height);
    return {w: c.width, h: c.height, d: g.getImageData(0, 0, c.width, c.height).data};
  };
  window.differ = (a, b) => {
    if (a.w != b.w || a.h != b.h) return "sizes differ: " + a.w + "×" + a.h + " and " + b.w + "×" + b.h;
    let max = 0, sum = 0;
    for (let i = 0; i < a.d.length; i++) { const d = Math.abs(a.d[i] - b.d[i]); sum += d; if (d > max) max = d; }
    return {max, mean: sum / a.d.length};
  };
  window.give = (blob, name) => {
    HTMLInputElement.prototype.click = function () {
      const t = new DataTransfer();
      t.items.add(new File([blob], name));
      this.files = t.files;
      this.dispatchEvent(new Event("change"));
    };
  };
  // A drawing with edges, gradients and transparency.
  window.drawing = (w, h, clear) => {
    const c = new OffscreenCanvas(w, h), g = c.getContext("2d");
    const grad = g.createLinearGradient(0, 0, w, h);
    grad.addColorStop(0, "#124"); grad.addColorStop(0.5, "#e83"); grad.addColorStop(1, "#3c9");
    g.fillStyle = grad; g.fillRect(0, 0, w, h);
    g.fillStyle = "#fff"; g.beginPath(); g.arc(w * 0.3, h * 0.4, h * 0.2, 0, 7); g.fill();
    g.fillStyle = "rgba(200,30,60,0.5)"; g.fillRect(w * 0.5, h * 0.2, w * 0.3, h * 0.6);
    if (clear) g.clearRect(w * 0.1, h * 0.7, w * 0.5, h * 0.2);
    return c;
  };
  // How many jobs have been sent to workers.
  window.jobs = 0;
  const post = Worker.prototype.postMessage;
  Worker.prototype.postMessage = function (...a) { jobs++; return post.apply(this, a); };
  window.gap = 0; let last = performance.now();
  setInterval(() => { const n = performance.now(); if (n - last > gap) gap = n - last; last = n; }, 4);
})()`;

export default async (page) => {
  const out = [];
  const wait = async (js, tries = 200) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  // The preview has settled when the <img> has loaded the latest address.
  const shot = (w) => wait(`(()=>{const i=document.querySelector('#shot');return !!i && i.complete && i.naturalWidth==${w}})()`);
  const say = (d) => (typeof d == "string" ? d : `within ${d.max} levels, ${d.mean.toFixed(2)} on average`);
  await page.eval(helpers);

  // The shipped photo is a progressive JPEG. Our decode, resize and encode
  // against the browser's decode and resize of the same file.
  out.push("the photo, developed at 800 wide: " + (await shot(800)));
  out.push("  " + (await page.eval(text("#source"))));
  let d = await page.eval(`(async()=>differ(await pixels(document.querySelector('#shot').src), await pixels("photo.jpg", 800, 534)))()`);
  out.push("  our decode, resize and JPEG against the browser's decode and resize: " + (d.mean < 2.5) + (process.env.VERBOSE ? ` (${say(d)})` : ""));

  // Lossless all the way: full size, as PNG, must be the browser's decode of the file.
  await page.eval(setField("width", 1600));
  await page.eval(setField("format", "png"));
  await shot(1600);
  await wait(`document.querySelector('#size')?.textContent.includes("PNG")`);
  await page.sleep(300);
  await shot(1600);
  d = await page.eval(`(async()=>differ(await pixels(document.querySelector('#shot').src), await pixels("photo.jpg")))()`);
  out.push("the same JPEG decoded by us and by the browser: " + say(d));

  // The controls.
  await page.eval(setField("format", "jpeg"));
  await page.eval(setField("width", 400));
  out.push("400 wide: " + (await shot(400)));
  // A slider dragged: eleven widths in a tenth of a second. Each change
  // starts a run of two jobs (fit, then JPEG); a run that is overtaken is
  // called off, so far fewer than twenty-two are sent.
  await page.sleep(300);
  await page.eval(`jobs = 0`);
  for (const w of [450, 500, 550, 600, 650, 700, 750, 800, 850, 900, 300]) {
    await page.eval(setField("width", w));
    await page.sleep(8);
  }
  await shot(300);
  await page.sleep(300);
  const jobs = await page.eval(`jobs`);
  out.push("eleven changes in a row end on the last (" + (await shot(300)) + "), and the runs overtaken were called off: " + (jobs <= 14) + (process.env.VERBOSE ? ` (${jobs} jobs)` : ""));
  await page.eval(setField("width", 400));
  await shot(400);
  await page.click("#turn");
  out.push("turned: " + (await wait(`(()=>{const i=document.querySelector('#shot');return i.complete && i.naturalWidth==267 && i.naturalHeight==400})()`)));
  await page.eval(setField("colour", -1));
  await page.sleep(400);
  await shot(267);
  out.push("no colour: " + (await page.eval(`(async()=>{const p=await pixels(document.querySelector('#shot').src);let m=0;for(let i=0;i<p.d.length;i+=4)m=Math.max(m,Math.abs(p.d[i]-p.d[i+1]),Math.abs(p.d[i+1]-p.d[i+2]));return m<=6})()`)));
  await page.click("#turn");
  await page.click("#turn");
  await page.click("#turn");
  await page.eval(setField("colour", 0));
  await page.eval(setField("width", 1600));
  await page.eval(setField("format", "png"));

  // A PNG with transparency from the browser's encoder, through ours both
  // ways, and back into the browser: every pixel as it was.
  await page.eval(`(async()=>{window.c1=drawing(300,200,true);window.b1=await c1.convertToBlob({type:"image/png"});give(b1,"drawing.png")})()`);
  await page.click("#open");
  await wait(`document.querySelector('#source')?.textContent.startsWith("drawing.png")`);
  out.push(await page.eval(text("#source")));
  await shot(300);
  d = await page.eval(`(async()=>differ(await pixels(document.querySelector('#shot').src), await pixels(b1)))()`);
  out.push("  the browser's PNG, through our decoder and encoder: " + say(d));

  // A JPEG from the browser's encoder, decoded by us and by the browser.
  await page.eval(`(async()=>{window.b2=await drawing(640,480,false).convertToBlob({type:"image/jpeg",quality:0.9});give(b2,"drawing.jpg")})()`);
  await page.click("#open");
  await wait(`document.querySelector('#source')?.textContent.startsWith("drawing.jpg")`);
  await shot(640);
  d = await page.eval(`(async()=>differ(await pixels(document.querySelector('#shot').src), await pixels(b2)))()`);
  out.push("the browser's JPEG, decoded by us and by the browser: " + say(d));

  // Not a picture.
  await page.eval(`give(new Blob(["%PDF-1.4 and then nothing useful"]),"old.pdf")`);
  await page.click("#open");
  await wait(`!!document.querySelector('#open-error')`);
  out.push("a file it does not read: " + (await page.eval(text("#open-error"))));

  // Twenty megapixels. The page must not stall while it is decoded and shrunk.
  await page.eval(setField("format", "jpeg"));
  await page.eval(`(async()=>{window.b3=await drawing(5472,3648,false).convertToBlob({type:"image/jpeg",quality:0.9});give(b3,"twenty.jpg")})()`);
  await page.sleep(300);
  await page.eval(`gap = 0`);
  await page.click("#open");
  await wait(`document.querySelector('#source')?.textContent.startsWith("twenty.jpg")`, 400);
  await shot(1600);
  const gap = await page.eval(`gap`);
  out.push(await page.eval(text("#source")));
  out.push("  20 megapixels opened, and the page never stalled 50 ms: " + (gap < 50));
  d = await page.eval(`(async()=>differ(await pixels(document.querySelector('#shot').src), await pixels(b3, 1600, 1067)))()`);
  out.push("  and it is the same picture the browser sees: " + (d.mean < 2.5));
  if (process.env.VERBOSE) out.push(`  (${await page.eval(text("#opened"))}; longest stall ${Math.round(gap)} ms; ${say(d)})`);
  if (process.env.SHOT) await page.shot(process.env.SHOT);
  return out;
};
