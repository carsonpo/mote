// The pack example: gzip and zip in Mote's own wasm, checked against the
// browser's inflate (which shares no code with it) and against a zip that
// the system's `zip` made.
import fs from "fs";

const setField = (id, v) =>
  `(()=>{const e=document.querySelector('#${id}');e.value=${JSON.stringify(v)};e.dispatchEvent(new Event('input',{bubbles:true}))})()`;
const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;

// Reads bundle.zip from the page's private files with the browser's own
// inflate, and compares every file with what the server has.
const check = `(async()=>{
  const root = await navigator.storage.getDirectory();
  const z = new Uint8Array(await (await (await root.getFileHandle("bundle.zip")).getFile()).arrayBuffer());
  const v = new DataView(z.buffer), out = [];
  const end = z.length - 22;
  let at = v.getUint32(end + 16, true);
  for (let i = v.getUint16(end + 10, true); i--;) {
    const method = v.getUint16(at + 10, true), packed = v.getUint32(at + 20, true), size = v.getUint32(at + 24, true);
    const nl = v.getUint16(at + 28, true), local = v.getUint32(at + 42, true);
    const name = new TextDecoder().decode(z.subarray(at + 46, at + 46 + nl));
    at += 46 + nl + v.getUint16(at + 30, true) + v.getUint16(at + 32, true);
    const from = local + 30 + v.getUint16(local + 26, true) + v.getUint16(local + 28, true);
    let body = z.subarray(from, from + packed);
    if (method == 8) body = new Uint8Array(await new Response(new Blob([body]).stream().pipeThrough(new DecompressionStream("deflate-raw"))).arrayBuffer());
    const want = name == "draft.txt" ? new TextEncoder().encode(document.querySelector("#draft").value) : new Uint8Array(await (await fetch(name)).arrayBuffer());
    const same = body.length == size && want.length == size && body.every((b, k) => b == want[k]);
    out.push("  " + name + ": " + size + " bytes, " + (method == 8 ? "deflated to " + packed : "stored") + ", the browser reads it back the same: " + same);
  }
  return out;
})()`;

const gunzipped = `(async()=>{
  const root = await navigator.storage.getDirectory();
  let f;
  try { f = await (await root.getFileHandle("draft.txt.gz")).getFile() } catch { return null }
  if (!f.size) return null;
  const t = await new Response(f.stream().pipeThrough(new DecompressionStream("gzip"))).text();
  return f.size + " bytes kept; the browser's gunzip gives the draft back: " + (t == document.querySelector("#draft").value);
})()`;

export default async (page) => {
  const out = [];
  const wait = async (js) => {
    for (let i = 0; i < 100 && !(await page.eval(js)); i++) await page.sleep(50);
  };
  await wait(`!!document.querySelector('#sizes')`);
  out.push(await page.eval(text("#sizes")));
  await page.eval(setField("draft", "abc ".repeat(500)));
  await wait(`document.querySelector('#sizes')?.textContent.startsWith("2000 ")`);
  out.push(await page.eval(text("#sizes")));

  await page.click("#keep");
  await wait(gunzipped);
  out.push("draft.txt.gz: " + (await page.eval(gunzipped)));

  await page.click("#bundle");
  await wait(`!!document.querySelector('#zipsize')`);
  out.push(await page.eval(text("#zipsize")));
  out.push(...(await page.eval(check)));
  await page.click("#open");
  await wait(`document.querySelectorAll('.file').length == 4`);
  out.push("opened: " + (await page.eval(`[...document.querySelectorAll('.file')].map(r => r.textContent).join(" | ")`)));
  out.push("its first text: " + (await page.eval(text("#back"))));

  // A zip from the system's `zip`, put where the page looks for its own.
  const b64 = fs.readFileSync(new URL("./fixtures/system.zip", import.meta.url)).toString("base64");
  const put = (bytes) => `(async()=>{
    const root = await navigator.storage.getDirectory();
    const w = await (await root.getFileHandle("bundle.zip", {create: true})).createWritable();
    await w.write(${bytes}); await w.close();
  })()`;
  await page.eval(put(`Uint8Array.from(atob("${b64}"), c => c.charCodeAt(0))`));
  await page.click("#open");
  await wait(`document.querySelectorAll('.file').length == 3`);
  out.push("the system's zip: " + (await page.eval(`[...document.querySelectorAll('.file')].map(r => r.textContent).join(" | ")`)));
  out.push("  " + (await page.eval(text("#back"))));

  // Damage, and something that is no zip at all.
  await page.eval(put(`(()=>{const b = Uint8Array.from(atob("${b64}"), c => c.charCodeAt(0)); b[200] ^= 255; return b})()`));
  await page.click("#open");
  await wait(`!!document.querySelector('#open-error')`);
  out.push("a damaged zip: " + (await page.eval(text("#open-error"))));
  await page.eval(put(`new TextEncoder().encode("just some text, long enough to hold an end record")`));
  await page.click("#open");
  await wait(`document.querySelector('#open-error')?.textContent.includes("not a zip")`);
  out.push("not a zip: " + (await page.eval(text("#open-error"))));
  return out;
};
