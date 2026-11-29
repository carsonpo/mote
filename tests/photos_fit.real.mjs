// img.decode(b, {fit}) (tests/photos_fit/app.mote): the size it gives, upright, never enlarged, in every kind of
// file; how near it is to decoding whole and shrinking; the back end; and a 24-megapixel photo where memory is
// short (the battery's is held to 40 MB here, by the page): whole it fails with a sentence and a kind, fitted it is
// read, and the battery works on.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const fixture = (name) => fileURLToPath(new URL("./fixtures/img/" + name, import.meta.url));

// A photo drawn by the browser, as a JPEG (or another kind) of that size.
const draw = (w, h, type = "image/jpeg") => `(async () => {
  const c = new OffscreenCanvas(${w}, ${h}), g = c.getContext("2d");
  const sky = g.createLinearGradient(0, 0, ${w}, ${h});
  sky.addColorStop(0, "#1b3a5c"); sky.addColorStop(0.5, "#e8a860"); sky.addColorStop(1, "#2d5a3d");
  g.fillStyle = sky; g.fillRect(0, 0, ${w}, ${h});
  for (let i = 0; i < 900; i++) { g.fillStyle = "hsl(" + (i * 47) % 360 + " 60% " + (20 + i % 60) + "%)"; g.beginPath(); g.arc((i * 7919) % ${w}, (i * 104729) % ${h}, 4 + i % 90, 0, 7); g.fill(); }
  g.fillStyle = "#fff"; g.font = "bold ${Math.round(h / 9)}px sans-serif"; g.fillText("24 MP", ${w} * 0.1, ${h} * 0.6);
  const b = new Uint8Array(await (await c.convertToBlob({type: ${JSON.stringify(type)}, quality: 0.85})).arrayBuffer());
  let s = ""; for (let i = 0; i < b.length; i += 32768) s += String.fromCharCode.apply(null, b.subarray(i, i + 32768));
  return btoa(s);
})()`;

// In every worker made after this, a wasm module's memory may grow to so many 64 KiB pages and no further:
// where a module is compiled, its bytes are given that most first. (A battery of a build is a file the page
// fetches and compiles for its workers, runtime/page/lazy.mote: so on the page too, and from the bytes.)
const hold = (pages) => `(() => {
  const Real = Blob;
  const front = ${JSON.stringify(`const compile=WebAssembly.compile;WebAssembly.compileStreaming=r=>Promise.resolve(r).then(x=>x.arrayBuffer()).then(b=>WebAssembly.compile(b));WebAssembly.compile=b=>{
    const d=new Uint8Array(b),out=[...d.subarray(0,8)];let at=8;
    const num=()=>{let v=0,s=0,x;do{x=d[at++];v|=(x&127)<<s;s+=7}while(x&128);return v>>>0};
    const leb=v=>{const o=[];do{let x=v&127;v>>>=7;o.push(v?x|128:x)}while(v);return o};
    const parts=[d.subarray(0,8)];
    while(at<d.length){const id=d[at++],len=num(),end=at+len;
      if(id==5){num();num();const least=num();const body=[1,1,...leb(least),...leb(PAGES)];parts.push(Uint8Array.from([5,...leb(body.length),...body]))}
      else parts.push(Uint8Array.from([id,...leb(len)]),d.subarray(at,end));
      at=end}
    return new Response(new Blob(parts)).arrayBuffer().then(compile)};`)}.replace("PAGES", ${pages});
  window.Blob = class extends Real { constructor(parts, how) { super(parts && typeof parts[0] == "string" && parts[0].includes("onmessage") ? [front, ...parts] : parts, how); } };
  (0, eval)(front);
})()`;

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const said = () => q(`document.querySelector('#said').textContent`);
  const until = async (js) => { for (let i = 0; i < 400 && !(await q(js)); i++) await page.sleep(50); };
  const press = async (id) => { await page.click("#" + id); await until(`document.querySelector('#said').textContent || document.querySelector('#why').textContent || document.querySelector('#zeroed').textContent || document.querySelector('#failed').textContent`); return said(); };
  const choose = async (files) => { await page.setFiles("#choose", files); await until(`document.querySelector('#said').textContent.endsWith('chosen')`); };
  const limit = (n) => q(`(()=>{const e=document.querySelector('#n');e.value=${n};e.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  const dir = mkdtempSync(join(tmpdir(), "mote-fit-"));
  const write = (name, base64) => { const path = join(dir, name); writeFileSync(path, Buffer.from(base64, "base64")); return path; };
  const photo = write("photo.jpg", await q(draw(6000, 4000)));
  const middling = write("middling.jpg", await q(draw(1600, 1066)));
  const drawn = write("drawn.png", await q(draw(1200, 900, "image/png")));
  // The same, stored on its side, as a phone held upright stores it (its Exif says turn it a quarter).
  const exif = Buffer.from("ffe100224578696600004d4d002a00000008000101120003000000010006000000000000", "hex");
  const side = join(dir, "side.jpg");
  const plain = readFileSync(middling);
  writeFileSync(side, Buffer.concat([plain.subarray(0, 2), exif, plain.subarray(2)]));

  await choose([photo, middling, side, drawn]);
  for (const n of [2560, 1200, 400]) { await limit(n); out.push(`fit ${n}: ` + (await press("fit"))); }
  await limit(800);
  await choose(["moving.gif", "sips.bmp", "web-rgb.webp", "rgb-lzw.tif", "rgba16-profiled.png", "fake.dng"].map((f) => fixture("formats/" + f)));
  out.push("small ones, never enlarged: " + (await press("fit")));
  await limit(20);
  out.push("the same to 20: " + (await press("fit")));
  await choose([fixture("formats/web-lossy.webp"), fixture("formats/sips.avif"), fixture("prog420.jpg")]);
  out.push("what the browser reads, and a progressive JPEG: " + (await press("fit")));

  // ---- as good as decoding whole and shrinking.
  for (const [what, file, n] of [["a JPEG", photo, 2560], ["a JPEG, exactly half", middling, 800], ["on its side", side, 640], ["a PNG", drawn, 500]]) {
    await choose([file]); await limit(n);
    out.push(`${what} to ${n}: ` + (await press("compare")) + (await q(`document.querySelector('#failed').textContent`)));
  }
  await choose([side]); await limit(300);
  out.push("on the back end: " + (await press("back")) + (await q(`document.querySelector('#failed').textContent`)));
  await page.click("#zero"); await until(`document.querySelector('#zeroed').textContent`);
  out.push("a fit of 0: " + (await q(`document.querySelector('#zeroed').textContent`)));

  // ---- where memory is short.
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: hold(640) });
  await page.reload();
  await choose([photo]);
  out.push("40 MB of memory, 24 megapixels whole: " + (await press("whole")));
  await page.click("#told"); await until(`document.querySelector('#why').textContent`);
  out.push("  what it says: " + (await q(`document.querySelector('#why').textContent`)));
  await page.reload();
  await choose([photo]);
  await limit(2560);
  out.push("  fitted to 2560: " + (await press("fit")));
  out.push("  whole again: " + (await press("whole")) + ", and fitted after that: " + (await press("fit")));
  await choose([middling]);
  out.push("  a smaller one whole, after all that: " + (await press("whole")));
  rmSync(dir, { recursive: true });
  return out;
};
