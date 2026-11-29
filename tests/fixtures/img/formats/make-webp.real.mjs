// Makes the WebP fixtures with Chrome's own encoder (libwebp), which shares
// nothing with the battery: lossless ones (quality 1) with the pixels each
// holds beside it as .rgba, and one lossy one. Run by hand when the set
// should change:
//
//   node tests/real.mjs about:blank tests/fixtures/img/formats/make-webp.real.mjs
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

// In the page: pictures that exercise different parts of the format, each
// as [name, width, height, RGBA]. Alpha is all or nothing, so that a canvas
// holds exactly what it was given.
const pictures = `(() => {
  let seed = 3;
  const rand = () => (seed = (seed * 1664525 + 1013904223) >>> 0) >>> 24;
  const make = (w, h, f) => { const d = new Uint8ClampedArray(w * h * 4); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) d.set(f(x, y), (y * w + x) * 4); return [w, h, d]; };
  const drawn = (w, h) => {
    const c = new OffscreenCanvas(w, h), g = c.getContext("2d");
    const grad = g.createLinearGradient(0, 0, w, h);
    grad.addColorStop(0, "#124"); grad.addColorStop(0.5, "#e83"); grad.addColorStop(1, "#3c9");
    g.fillStyle = grad; g.fillRect(0, 0, w, h);
    g.fillStyle = "#fff"; g.beginPath(); g.arc(w * 0.3, h * 0.4, h * 0.2, 0, 7); g.fill();
    g.fillStyle = "#c81e3c"; g.fillRect(w * 0.5, h * 0.2, w * 0.3, h * 0.6);
    for (let i = 0; i < 6; i++) { g.fillStyle = ["#000", "#08f"][i % 2]; g.fillRect(8 + i * 12, h - 20, 8, 12); }
    return [w, h, g.getImageData(0, 0, w, h).data];
  };
  const few = (n) => { const cs = Array.from({length: n}, (_, i) => [i * 255 / (n - 1 || 1) | 0, 255 - i * 40 & 255, i * 97 & 255, 255]); return (x, y) => cs[((x >> 1) + y * 3 + (rand() & 1)) % n]; };
  return [
    ["web-rgb", ...make(64, 48, (x, y) => [x * 4, y * 5, rand(), 255])],
    ["web-rgba", ...make(64, 48, (x, y) => (x - 30) ** 2 + (y - 20) ** 2 < 150 ? [0, 0, 0, 0] : [x * 4, 255 - y * 5, (x * y) & 255, 255])],
    ["web-two", ...make(37, 21, few(2))],
    ["web-four", ...make(37, 21, few(4))],
    ["web-twelve", ...make(37, 21, few(12))],
    ["web-forty", ...make(37, 21, few(40))],
    ["web-smooth", ...make(96, 72, (x, y) => [128 + 100 * Math.sin(x / 9), 128 + 100 * Math.cos(y / 7), (x + y) * 1.5, 255])],
    ["web-drawn", ...drawn(160, 120)],
    ["web-one", ...make(1, 1, () => [9, 99, 199, 255])],
  ];
})()`;

export default async (page) => {
  const out = [];
  const made = await page.eval(`(async () => {
    const b64 = (u) => { let s = ""; for (let i = 0; i < u.length; i += 8192) s += String.fromCharCode(...u.subarray(i, i + 8192)); return btoa(s); };
    const all = [];
    for (const [name, w, h, d] of ${pictures}) {
      const c = new OffscreenCanvas(w, h), g = c.getContext("2d");
      g.putImageData(new ImageData(d, w, h), 0, 0);
      const held = g.getImageData(0, 0, w, h).data;
      const file = new Uint8Array(await (await c.convertToBlob({type: "image/webp", quality: 1})).arrayBuffer());
      all.push([name, b64(file), b64(new Uint8Array(held.buffer))]);
      if (name == "web-rgb") {
        const lossy = new Uint8Array(await (await c.convertToBlob({type: "image/webp", quality: 0.8})).arrayBuffer());
        all.push(["web-lossy", b64(lossy), ""]);
      }
    }
    return all;
  })()`);
  for (const [name, file, pixels] of made) {
    const bytes = Buffer.from(file, "base64");
    writeFileSync(join(here, name + ".webp"), bytes);
    if (pixels) writeFileSync(join(here, name + ".rgba"), Buffer.from(pixels, "base64"));
    out.push(`${name}.webp: ${bytes.length} bytes, ${bytes.includes("VP8L") ? "lossless" : "lossy"}`);
  }
  return out;
};
