// Pictures from a phone (tests/photos/app.mote): what `camera` asks of the browser, and a pick however it ends
// (chosen, cancelled, left with no word, superseded); then files chosen and not read: what each says of itself,
// its bytes when asked for, one that has gone since, a worker, an upload sent from the file itself, and `db`.
import { copyFileSync, mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const fixture = (name) => fileURLToPath(new URL("./fixtures/" + name, import.meta.url));

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const said = () => q(`document.querySelector('#said').textContent`);
  const until = async (js) => { for (let i = 0; i < 100 && !(await q(js)); i++) await page.sleep(50); };
  const says = async (start) => { await until(`document.querySelector('#said').textContent.startsWith(${JSON.stringify(start)})`); return said(); };
  const fields = () => q(`document.querySelectorAll('input[type=file]').length`);
  const choosing = () => q(`document.querySelector('#choosing').textContent`);
  const rows = () => q(`[...document.querySelectorAll('.row')].map(r => r.textContent).join(' | ')`);
  // What listens on the window, of the kinds a pick may hear.
  const heard = async () => {
    const { objectId } = (await page.send("Runtime.evaluate", { expression: "window" })).result.result;
    const { listeners } = (await page.send("DOMDebugger.getEventListeners", { objectId })).result;
    return listeners.filter((l) => ["blur", "focus", "visibilitychange", "pointerdown", "keydown"].includes(l.type)).length;
  };
  const dir = mkdtempSync(join(tmpdir(), "mote-photos-"));
  const jpg = join(dir, "roof.jpg"), png = join(dir, "door.png"), note = join(dir, "note.txt");
  copyFileSync(fixture("img/base420.jpg"), jpg);
  copyFileSync(fixture("img/rgba8.png"), png);
  writeFileSync(note, "measured twice");

  // ---- the camera.
  const asked = async (press, files) => { const c = await page.setFiles(press, files); return c ? `asked for ${c.accept || "anything"}, capture ${c.capture || "unsaid"}` : "no chooser opened"; };
  const bytes = statSync(jpg).size;
  const before = await heard();
  out.push("back: " + (await asked("#back", [jpg])) + "; " + (await says("roof")).replace(`${bytes} bytes`, "every byte of it") + "; fields left: " + (await fields()));
  out.push("front: " + (await asked("#front", [jpg])) + "; " + (await says("roof")).replace(`${bytes} bytes`, "its size known"));
  out.push("no camera said: " + (await asked("#plain", [jpg])) + "; " + (await says("roof")).replace(`${bytes} bytes`, "every byte of it"));
  out.push("cancelled: " + (await asked("#back", [])) + "; " + (await says("nothing")) + "; fields left: " + (await fields()) + ", listeners: " + ((await heard()) - before));

  // ---- a camera left with no word. (The wait, ten seconds, is cut to one here.)
  await q(`(()=>{const real=setTimeout;window.setTimeout=(f,ms,...a)=>real(f,ms==10000?1000:ms,...a)})()`);
  const back = () => q(`dispatchEvent(new Event("focus"))`);
  const away = () => q(`dispatchEvent(new Event("blur"))`);
  await page.setFiles("#back", null);
  await away(); await page.sleep(1300);
  out.push("the camera is open: " + (await choosing()) + ", fields " + (await fields()));
  await back(); await page.sleep(300);
  out.push("the page is back, and nothing was said yet: " + (await choosing()));
  await until(`document.querySelector('#choosing').textContent == 'not choosing'`);
  out.push("some while later: " + (await said()) + "; fields left: " + (await fields()) + ", listeners: " + ((await heard()) - before));

  await page.setFiles("#back", null);
  await away(); await back(); await page.sleep(500);
  const opened = page.events.filter((e) => e.method === "Page.fileChooserOpened").at(-1);
  await page.send("DOM.setFileInputFiles", { files: [jpg], backendNodeId: opened.params.backendNodeId });
  out.push("the page is back, and the photo comes after it: " + (await says("roof")).replace(`${bytes} bytes`, "every byte of it") + "; fields left: " + (await fields()) + ", listeners: " + ((await heard()) - before));

  await page.setFiles("#back", null);
  await away(); await back(); await page.sleep(500); await away(); await page.sleep(1200);
  out.push("back for a moment, and away again: " + (await choosing()));
  await back();
  await until(`document.querySelector('#choosing').textContent == 'not choosing'`);

  await page.setFiles("#back", null);
  out.push("a camera that never hid the page: " + (await choosing()));
  await page.click("#said");
  await until(`document.querySelector('#choosing').textContent == 'not choosing'`);
  out.push("the page is touched, and some while later: " + (await said()) + "; fields left: " + (await fields()));

  await page.setFiles("#back", null);
  await asked("#plain", [note]);
  out.push("a pick over one left open: " + (await says("note")) + "; the first: " + (await choosing()) + "; fields left: " + (await fields()) + ", listeners: " + ((await heard()) - before));

  // ---- files chosen and not read.
  await q(`(()=>{const real=Blob.prototype.arrayBuffer;window.reads=0;window.held=[];Blob.prototype.arrayBuffer=function(){window.reads++;const p=real.call(this);p.then(b=>window.held.push(new WeakRef(b)),()=>{});return p};const send=XMLHttpRequest.prototype.send;window.sent=[];XMLHttpRequest.prototype.send=function(d){if(d)window.sent.push(d.constructor.name);return send.call(this,d)}})()`);
  await asked("#many", [jpg, png, note]);
  out.push("three chosen: " + (await says("3")) + ", read so far: " + (await q("reads")));
  out.push("what each says: " + (await rows()));
  rmSync(png);
  await page.click("#read"); await says("read");
  out.push("one of them gone from the disk, then each read: " + (await rows()));
  await page.send("HeapProfiler.collectGarbage"); await page.sleep(200); await page.send("HeapProfiler.collectGarbage");
  out.push("bytes read: " + (await q("held.length")) + ", still held after: " + (await q("held.filter(h => h.deref()).length")));
  await page.click("#words"); await says("words");
  out.push("as words, the failure's: " + (await rows()).split(" | ").slice(1).join(" | "));
  await q("reads = 0");
  await page.click("#sizes"); await says("sizes");
  out.push("img.info and img.decode of the same: " + (await rows()) + "; read in the page: " + (await q("reads")));
  await page.click("#big");
  out.push("through a worker and back: " + (await says("the largest")).replace(`${bytes} read`, "every byte read"));
  await q("reads = 0");
  await page.click("#send"); await says("sent");
  out.push("uploaded: " + (await rows()) + "; sent as: " + (await q(`sent.join(", ")`)) + "; read in the page: " + (await q("reads")));
  await until(`document.querySelector('#kept').textContent.includes('note.txt')`);
  out.push("kept by the back end: " + (await q(`document.querySelector('#kept').textContent`)));
  await asked("#many", [note]);
  await says("1");
  await page.click("#keep");
  out.push("kept in db and taken out: " + (await says("from db")));
  await asked("#folder", [fixture("desk/trip")]);
  out.push("a folder: " + (await says("trip")));
  rmSync(dir, { recursive: true });
  return out;
};
