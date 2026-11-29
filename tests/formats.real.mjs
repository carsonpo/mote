// The picture battery's other formats on tests/formats/app.mote: TIFF, GIF,
// BMP and lossless WebP decoded by Mote and held against the browser's own
// decode of the same file (or, for TIFF, which a browser does not read,
// against the pixels the file was made from); what only the browser reads
// (lossy WebP, AVIF) through it; 16-bit pictures; colour profiles kept,
// written and converted, with the browser's colour management as the judge;
// `img.info`; and the preview in a camera's raw file.
import { readdirSync } from "node:fs";

const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;
const setField = (id, v) =>
  `(()=>{const e=document.querySelector('#${id}');e.value=${JSON.stringify(String(v))};e.dispatchEvent(new Event('input',{bubbles:true}))})()`;
const setBox = (id, on) =>
  `(()=>{const e=document.querySelector('#${id}');if(e.checked!=${on})e.click()})()`;

const helpers = `(()=>{
  // The browser's own decode of a file (or of an <img>'s address), as the canvas holds it.
  window.pixels = async (src) => {
    const b = await createImageBitmap(src instanceof Blob ? src : await (await fetch(src)).blob());
    const c = new OffscreenCanvas(b.width, b.height), g = c.getContext("2d", {willReadFrequently: true});
    g.drawImage(b, 0, 0);
    return {w: c.width, h: c.height, d: g.getImageData(0, 0, c.width, c.height).data};
  };
  // Raw RGBA from a file, through a canvas as a decoded picture goes.
  window.held = async (src, w, h, from = 0) => {
    const d = new Uint8ClampedArray(await (await fetch(src)).arrayBuffer()).slice(from * w * h * 4, (from + 1) * w * h * 4);
    const c = new OffscreenCanvas(w, h), g = c.getContext("2d", {willReadFrequently: true});
    g.putImageData(new ImageData(d, w, h), 0, 0);
    return {w, h, d: g.getImageData(0, 0, w, h).data};
  };
  window.differ = (a, b) => {
    if (a.w != b.w || a.h != b.h) return "sizes differ: " + a.w + "×" + a.h + " and " + b.w + "×" + b.h;
    let max = 0, sum = 0;
    for (let i = 0; i < a.d.length; i++) { const d = Math.abs(a.d[i] - b.d[i]); sum += d; if (d > max) max = d; }
    return {max, mean: sum / a.d.length};
  };
  // The page's own sum of a picture's bytes (tests/formats/app.mote).
  window.sumOf = async (src) => { let h = 7; for (const b of new Uint8Array(await (await fetch(src)).arrayBuffer())) h = (h * 31 + b) % 1000000007; return h; };
  // A drawing with edges, gradients, noise and holes, for Chrome's encoders.
  window.drawing = (w, h) => {
    const c = new OffscreenCanvas(w, h), g = c.getContext("2d");
    const grad = g.createLinearGradient(0, 0, w, h);
    grad.addColorStop(0, "#124"); grad.addColorStop(0.5, "#e83"); grad.addColorStop(1, "#3c9");
    g.fillStyle = grad; g.fillRect(0, 0, w, h);
    g.fillStyle = "#fff"; g.beginPath(); g.arc(w * 0.3, h * 0.4, h * 0.2, 0, 7); g.fill();
    g.fillStyle = "#c81e3c"; g.fillRect(w * 0.5, h * 0.2, w * 0.3, h * 0.6);
    g.font = "bold 40px sans-serif"; g.fillStyle = "#012"; g.fillText("Mote reads this", 20, h - 30);
    const im = g.getImageData(0, 0, w, h); let s = 1;
    for (let y = 0; y < h / 3; y++) for (let x = 0; x < w / 3; x++) { s = (s * 1664525 + 1013904223) >>> 0; im.data[(y * w + x) * 4 + 1] = s >>> 24; }
    for (let y = h - 60; y < h - 40; y++) for (let x = w - 90; x < w - 20; x++) im.data.fill(0, (y * w + x) * 4, (y * w + x) * 4 + 4);
    g.putImageData(im, 0, 0);
    return c;
  };
})()`;

export default async (page) => {
  const out = [];
  const wait = async (js, tries = 200) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(25);
    return page.eval(js);
  };
  await page.eval(helpers);
  await wait(`!!document.querySelector('#read')`);
  // Presses a button and waits for its action: what it said, or why it failed.
  const press = async (button) => {
    const n = await page.eval(text("#done"));
    await page.click("#" + button);
    await wait(`(${text("#done")})!="${n}"||(${text(`#${button}-error`)})!=""`, 800);
    const failed = await page.eval(text(`#${button}-error`));
    if ((await page.eval(text("#done"))) == n) return "failed: " + failed;
    await page.sleep(20);
    return page.eval(text("#said"));
  };
  const read = async (file, { deep = false, stored = false, own = false } = {}) => {
    await page.eval(setField("file", file));
    await page.eval(setBox("deep", deep));
    await page.eval(setBox("stored", stored));
    await page.eval(setBox("own", own));
    return press("read");
  };
  // The picture in hand as the page shows it (a PNG our encoder wrote), decoded by the browser.
  const shown = `(async()=>{const i=document.querySelector('#shot');await i.decode();return pixels(i.src)})()`;
  const against = async (other) => page.eval(`(async()=>differ(await ${shown}, await ${other}))()`);
  const say = (d) => (typeof d == "string" ? d : d.max == 0 ? "the same" : `within ${d.max} levels, ${d.mean.toFixed(3)} on average`);
  const all = readdirSync(new URL("./fixtures/img/formats/", import.meta.url)).sort();
  const of = (...ends) => all.filter((f) => ends.some((e) => f.endsWith(e)));

  // What the browser reads too: its decode and ours must be the same picture.
  for (const [kind, files] of [["BMP", of(".bmp")], ["GIF", of(".gif")], ["lossless WebP", of(".webp").filter((f) => !f.includes("lossy"))]]) {
    const off = [];
    for (const f of files) {
      const said = await read(f, { own: true });
      const d = said.startsWith("failed") ? said : await against(`pixels(${JSON.stringify(f)})`);
      if (typeof d == "string" || d.max > 0) off.push(`${f}: ${say(d)}`);
    }
    out.push(`${kind}: ${files.length} files, each as the browser decodes it: ${off.length == 0}` + off.map((o) => "\n  " + o).join(""));
  }

  // TIFF, which a browser does not read: against the pixels each file was made from.
  let off = [];
  const tiffs = of(".tif").filter((f) => !/^(sips|tiffutil|jpeg)/.test(f));
  for (const f of tiffs) {
    const kind = f.split(/[-.]/)[0];
    const said = await read(f, { own: true, stored: true });
    if (f.includes("multiplied")) {
      // (Alpha multiplied in comes back within a rounding.)
      const d = said.startsWith("failed") ? said : await against(`held("${kind}.rgba", 23, 17)`);
      if (typeof d == "string" || d.max > 2) off.push(`${f}: ${say(d)}`);
    } else {
      // The page's sum of the bytes it decoded is the sum of the bytes the file was made from.
      const want = await page.eval(`sumOf("${kind}.rgba")`);
      if (!said.startsWith("23×17 at 8 bits") || !said.endsWith(`sum ${want}`)) off.push(`${f}: ${said} (the sum should be ${want})`);
    }
    if (kind.endsWith("16")) {
      const deep = await read(f, { own: true, deep: true, stored: true });
      const want = await page.eval(`sumOf("${kind}.raw")`);
      if (!deep.includes(`at 16 bits`) || !deep.endsWith(`sum ${want}`)) off.push(`${f}, deep: ${deep} (the sum should be ${want})`);
    }
  }
  out.push(`TIFF: ${tiffs.length} files, each the pixels it was made from, at 16 bits where it has them: ${off.length == 0}` + off.map((o) => "\n  " + o).join(""));
  // And TIFFs from macOS's writer against the PNGs they were made from.
  off = [];
  for (const [f, from] of [["sips-plain.tif", "rgb8.png"], ["tiffutil-packbits.tif", "rgb8.png"], ["sips-16.tif", "rgb16.png"], ["sips-lzw.tif", "rgba8.png"], ["jpeg-inside.tif", "base444.jpg"]]) {
    const said = await read(f, { own: true });
    const d = said.startsWith("failed") ? said : await against(`pixels("${from}")`);
    if (typeof d == "string" || d.max > (f == "sips-lzw.tif" ? 30 : f.startsWith("jpeg") ? 3 : 0)) off.push(`${f}: ${say(d)}`);
  }
  out.push(`TIFFs written by macOS, and one that is a JPEG inside: ${off.length == 0}` + off.map((o) => "\n  " + o).join(""));

  // Larger lossless WebPs from Chrome's encoder, made here: a drawing with holes, and noise.
  await page.eval(`(async()=>{
    window.big = drawing(640, 400);
    window.bigUrl = URL.createObjectURL(await big.convertToBlob({type: "image/webp", quality: 1}));
    window.lossyUrl = URL.createObjectURL(await big.convertToBlob({type: "image/webp", quality: 0.7}));
  })()`);
  let said = await read(await page.eval(`bigUrl`), { own: true });
  out.push("a 640 × 400 lossless WebP from Chrome: " + said.split(",")[0] + ", " + say(await against(`pixels(bigUrl)`)));

  // What only the browser reads comes through the browser; with {native: false} it is refused.
  said = await read(await page.eval(`lossyUrl`));
  out.push("a lossy WebP, by the browser: " + said.replace(/, sum.*/, "") + ", " + say(await against(`pixels(lossyUrl)`)));
  said = await read("sips.avif");
  out.push("an AVIF, by the browser: " + said.replace(/, sum.*/, "") + ", " + say(await against(`pixels("sips.avif")`)));
  out.push("  and without the browser: " + (await read("sips.avif", { own: true })));
  out.push("a text file: " + (await read("make.py")));

  // Every frame of a moving GIF.
  await page.eval(setField("file", "moving.gif"));
  said = await press("frames");
  const frames = await page.eval(`(async()=>{const o=[];let k=0;for(const i of document.querySelectorAll('.frame')){await i.decode();o.push(differ(await pixels(i.src), await held("moving.rgba", 23, 17, k++)).max)}return o})()`);
  out.push(`a moving GIF: ${frames.length} frames, staying ${said} ms, each as it should look: ${frames.every((m) => m === 0)}`);

  // What a file says of itself.
  for (const f of ["exif.jpg", "rgb16-profiled.tif", "moving.gif", "web-lossy.webp", "sips.avif", "fake.dng"]) {
    await page.eval(setField("file", f));
    out.push(`info ${f}: ` + (await press("info")).replace(/,"exif":\{"make":"","model":"".*\}\}$/, ", no Exif}"));
  }
  await page.eval(setField("file", "make.py"));
  out.push("info make.py: " + (await press("info")));

  // Orientation: upright unless asked for as stored; the browser turns it too.
  said = await read("exif.jpg");
  let d = await against(`pixels("exif.jpg")`);
  out.push("a JPEG on its side: " + said.replace(/, sum.*/, "") + "; the browser's is the same picture: " + (typeof d != "string" && d.mean < 1));
  out.push("  as stored: " + (await read("exif.jpg", { stored: true })).split(",")[0]);

  // A raw file's preview.
  for (const f of ["fake.dng", "fake.arw", "fake.rw2", "fake.raf", "bare.nef"]) out.push(`raw ${f}: ` + (await read(f)).replace(/, sum.*/, ""));

  // Sixteen bits and a profile, through our PNG and TIFF and back.
  said = await read("rgba16-profiled.png", { deep: true });
  const want = await page.eval(`sumOf("rgba16.raw")`);
  out.push("a 16-bit PNG with a profile, read deep: " + said.replace(/sum \d+/, (s) => "the right 16-bit samples: " + (s == `sum ${want}`)));
  out.push("  written again as a 16-bit PNG, the browser sees what it sees in the first: " + say(await against(`pixels("rgba16-profiled.png")`)));
  for (const kind of ["tiff", "tiff-plain", "png"]) {
    await page.eval(setField("kind", kind));
    const size = await press("write");
    const back = await press("reread");
    out.push(`  as ${kind} and back: the same picture, depth, space and profile: ${back == said}` + (process.env.VERBOSE ? ` (${size})` : "") + (back == said ? "" : ` (${back})`));
  }
  out.push("  each operation on it:");
  for (const line of (await press("work")).split("\n")) out.push("    " + line.replace(/, sum \d+/, ""));
  // A sheet and a surface hold 8 bits: they take the high byte of each sample.
  const eight = await page.eval(`(async()=>{const p=await held("rgba16.rgba", 23, 17);window.eight=p;return p.d.length})()`);
  await page.sleep(100);
  const onSurface = await page.eval(`(()=>{const c=document.querySelector('#drawn');const k=c.width/64;const g=c.getContext('2d');let max=0;for(let y=0;y<17;y++)for(let x=0;x<23;x++){const d=g.getImageData(Math.floor((x+0.5)*k),Math.floor((y+0.5)*k),1,1).data;const a=eight.d[(y*23+x)*4+3]/255;for(let c2=0;c2<3;c2++)max=Math.max(max,Math.abs(d[c2]-Math.round(eight.d[(y*23+x)*4+c2]*a)))}return max})()`);
  out.push("  drawn on a surface (over black): its high bytes, " + (onSurface <= 2 ? "as near as blending rounds" : `off by ${onSurface}`));
  said = await press("sheeted");
  out.push("  put on a sheet and taken off: " + said.replace(/, sum.*/, "") + ", " + say(await page.eval(`(async()=>differ(await ${shown}, eight))()`)) + (eight ? "" : "?"));
  await read("rgba16-profiled.png", { deep: true });
  await page.eval(setBox("deep", false));
  out.push("  to 8 bits: " + (await press("deeper")).replace(/, sum.*/, ""));
  out.push("  read without {deep}: " + (await read("rgba16-profiled.png")).replace(/, sum.*/, ""));

  // Colour: an sRGB picture taken to other spaces. Chrome reads the profile
  // our file carries and brings it back to sRGB: it must find the picture it started as.
  await read("web-smooth.webp");
  await page.eval(`(async()=>{window.first=await ${shown}})()`);
  for (const deep of [false, true]) {
    for (const space of ["display-p3", "adobe-rgb", "prophoto", "linear-srgb"]) {
      await read("web-smooth.webp");
      if (deep) {
        await page.eval(setBox("deep", true));
        await press("deeper");
      }
      await page.eval(setField("space", space));
      said = await press("convert");
      d = await page.eval(`(async()=>differ(await ${shown}, first))()`);
      // (Chrome brings a picture to 8 bits before it converts, so a level here and there is its rounding.)
      const near = typeof d != "string" && d.mean < 0.75 && d.max <= 16;
      out.push(`sRGB to ${space} at ${deep ? 16 : 8} bits: ${said.replace(/^[^,]*, /, "").replace(/ of \d+ bytes, sum.*/, "")}; Chrome, reading the profile, sees the first picture: ${near}` + (near && !process.env.VERBOSE ? "" : ` (${say(d)})`));
    }
  }
  // (The last is linear sRGB at 16 bits.) Back again, and into a JPEG with its profile.
  await page.eval(setField("space", "display-p3"));
  await press("convert");
  await page.eval(setField("kind", "jpeg"));
  await press("write");
  d = await page.eval(`(async()=>differ(await pixels(document.querySelector('#out').href), first))()`);
  out.push("a Display P3 JPEG with its profile, as Chrome sees it: " + (typeof d != "string" && d.mean < 1.5) + (process.env.VERBOSE ? ` (${say(d)})` : ""));
  await page.eval(setField("space", "cmyk"));
  out.push("a space with no name here: " + (await press("convert")));
  said = await read("rgb-exif.tif", { own: true });
  await page.eval(setField("space", "srgb"));
  out.push("a TIFF in Adobe RGB: " + said.replace(/, sum.*/, "") + "; to sRGB: " + (await press("convert")).replace(/^[^,]*, /, "").replace(/, sum.*/, ""));

  // The other writers: a BMP the browser reads back, with and without alpha.
  for (const f of ["rgba-alpha.tif", "rgb-plain.tif"]) {
    await read(f);
    await page.eval(setField("kind", "bmp"));
    await press("write");
    d = await page.eval(`(async()=>differ(await pixels(document.querySelector('#out').href), await ${shown}))()`);
    out.push(`${f} written as BMP, as the browser reads it: ${say(d)}`);
  }
  if (process.env.SHOT) await page.shot(process.env.SHOT);
  return out;
};
