// Designs (examples/kreative/designs): the main flows, driven with real input.
// One line per check.
import { readFileSync } from "node:fs";

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const probe = async () => { await q(`document.querySelector('#probe-go').click()`); await page.sleep(30); return JSON.parse(await q(`document.querySelector('#probe').textContent`)); };
  const rect = (sel) => q(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x,r.y,r.width,r.height]})()`);
  // A point on a page (points from its corner) as a point on the screen.
  const at = async (pid, x, y) => { const p = await probe(), c = await rect("#canvas"), o = p.org[pid]; return [c[0] + p.rul + (o.x + x - p.panX) * p.zoom, c[1] + p.rul + (o.y + y - p.panY) * p.zoom]; };
  const mouse = (type, x, y, extra = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...extra });
  const press = async (x, y, n = 1) => { for (let i = 1; i <= n; i++) { await mouse("mousePressed", x, y, { clickCount: i }); await mouse("mouseReleased", x, y, { clickCount: i }); } await page.sleep(80); };
  const drag = async (x0, y0, x1, y1) => { await mouse("mousePressed", x0, y0); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", x0 + (x1 - x0) * i / 6, y0 + (y1 - y0) * i / 6); await mouse("mouseReleased", x1, y1); await page.sleep(100); };
  const codes = { Enter: 13, Backspace: 8, Tab: 9, Escape: 27, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Delete: 46, Home: 36, End: 35 };
  const key = async (k, mods = {}) => {
    for (const m of ["Meta", "Shift", "Alt"]) if (mods[m.toLowerCase()]) await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: m });
    await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, windowsVirtualKeyCode: codes[k] });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k, windowsVirtualKeyCode: codes[k] });
    for (const m of ["Alt", "Shift", "Meta"]) if (mods[m.toLowerCase()]) await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: m });
    await page.sleep(50);
  };
  const type = async (text) => {
    for (const ch of text) {
      if (ch === "\n") { await key("Enter"); continue; }
      await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: ch, text: ch });
      await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: ch });
    }
    await page.sleep(80);
  };
  const menu = async (m, item) => { await page.click(`[data-menu="${m}"]`); await page.sleep(100); await page.click(`[data-item="${item}"]`); await page.sleep(150); };
  const setField = async (sel, value) => { await page.click(sel); await q(`document.querySelector(${JSON.stringify(sel)}).select()`); await type(value); await key("Enter"); await page.sleep(100); };
  const pick = async (sel, value) => { await q(`(()=>{const s=document.querySelector(${JSON.stringify(sel)});s.value=${JSON.stringify(value)};s.dispatchEvent(new Event('change',{bubbles:true}))})()`); await page.sleep(100); };
  const tab = async (name) => { if (!(await q(`!!document.querySelector('#dock [data-tab="${name}"]')`))) return; await page.click(`#dock [data-tab="${name}"]`); await page.sleep(100); };
  const shot = (name) => process.env.DESIGNS_SHOTS ? page.shot(`${process.env.DESIGNS_SHOTS}/${name}.png`) : null;

  await page.size(1440, 900);
  await page.sleep(500);
  out.push("the start screen offers a new publication: " + (await q(`!!document.querySelector('#home-new')`)));

  // ---- A new publication: three pages, A4.
  await page.click("#home-new"); await page.sleep(200);
  await pick("#nd-preset", "A4");
  await setField("#nd-pages", "3");
  await page.click("#nd-create"); await page.sleep(1300);
  let p = await probe();
  out.push(`new publication: ${p.pages.length} pages numbered ${p.pages.map((x) => x.label).join(", ")}, the first on the right of the spine: ${p.org.p1.side}, pages 2 and 3 a spread: ${p.org.p2.sp === p.org.p3.sp}`);
  await shot("01-new");

  // ---- A text frame, and words typed into it.
  await page.click("#tool-type");
  let a = await at("p1", 50, 60), b = await at("p1", 290, 300);
  await drag(a[0], a[1], b[0], b[1]);
  p = await probe();
  out.push(`a text frame dragged with the type tool: ${p.frames.length} frame, ${Math.round(p.frames[0].w)} by ${Math.round(p.frames[0].h)} pt, caret in its story: ${p.ed === p.frames[0].story}`);
  const words = "Setting type\nA page is a quiet machine. Its margins hold the measure, its columns carry the eye, and every line is broken where the words allow. When a frame is full the story runs on into the next, and the reader never sees the join.\nThe second frame takes what the first cannot hold, so nothing is lost when a column fills up before the story has finished telling itself to the page.";
  await type(words);
  await page.sleep(400);
  p = await probe();
  out.push(`typed ${p.stories[0].text.length} characters in ${p.stories[0].paras.length} paragraphs, composed into ${p.stories[0].lines[0]} lines; faces measured: ${p.fm > 0}; all of it fits: ${p.stories[0].over === -1}`);
  await shot("02-typed");

  // The caret: back two words, a word selected and made bold.
  await key("ArrowLeft", { alt: true }); await key("ArrowLeft", { alt: true, shift: true });
  p = await probe();
  out.push(`Alt+Left, then Shift+Alt+Left: a word is selected (${p.stories[0].text.slice(Math.min(p.caret, p.anchor), Math.max(p.caret, p.anchor)).trim()})`);
  await key("b", { meta: true }); await page.sleep(150);
  p = await probe();
  out.push(`Command+B makes it a run of its own: ${p.stories[0].runs} runs`);

  // ---- Overset: the frame made too short for its story.
  await key("Escape");
  const frame1 = p.frames[0].id;
  await setField("#geo-h", "90");
  p = await probe();
  out.push(`the frame cut to 90 pt: overset from character ${p.stories[0].over} of ${p.stories[0].text.length}; preflight: ${p.problems.join(", ")}`);
  out.push("the status bar says: " + (await q(`document.querySelector('#preflight-count').textContent`)));
  await shot("03-overset");

  // ---- Thread: the out port, then a second frame dragged out on page 1.
  const f1 = p.frames[0];
  let port = await at("p1", f1.x + f1.w, f1.y + f1.h - Math.min(f1.h / 4, 12));
  await press(port[0], port[1]);
  out.push("pressing the out port loads the thread: " + (await q(`!!document.querySelector('#loaded')`)));
  a = await at("p1", 320, 60); b = await at("p1", 540, 420);
  await drag(a[0], a[1], b[0], b[1]);
  await page.sleep(300);
  p = await probe();
  const st = p.stories[0];
  out.push(`a second frame dragged out is threaded: story in ${st.frames.length} frames, lines ${st.lines.join(" + ")}, overset now: ${st.over === -1 ? "none" : st.over}; preflight: ${p.problems.length === 0 ? "no errors" : p.problems.join(", ")}`);
  await shot("04-threaded");

  // ---- Paragraph style: applied, then changed.
  await page.click("#tool-type");
  let c = await at("p1", f1.x + 20, f1.y + 8);
  await press(c[0], c[1]);
  await pick("#pstyle-pick", "Heading");
  p = await probe();
  const before = p.stories[0].lines.join("+");
  out.push(`the first paragraph given the Heading style: ${p.stories[0].paras[0]}; lines now ${before}`);
  await tab("Paragraph styles");
  await q(`document.querySelector('#dock [data-style="Heading"]').scrollIntoView()`);
  const sr = await rect('#dock [data-style="Heading"]');
  await press(sr[0] + 30, sr[1] + 8, 2);
  await page.sleep(200);
  out.push("double-pressing the style opens its editor: " + (await q(`!!document.querySelector('#style-size')`)));
  await setField("#style-size", "40");
  await page.click("#style-done"); await page.sleep(300);
  p = await probe();
  out.push(`the style's size changed to 40 pt and every paragraph in it follows: lines ${before} became ${p.stories[0].lines.join("+")}`);
  await shot("05-style");

  // ---- A picture placed (dropped on the window), with text wrap.
  await key("Escape"); await key("Escape");
  const png = readFileSync(new URL("./fixtures/img/rgba8.png", import.meta.url)).toString("base64");
  await q(`(()=>{const t=new DataTransfer();t.items.add(new File([Uint8Array.from(atob(${JSON.stringify(png)}),c=>c.charCodeAt(0))],"spot.png",{type:"image/png"}));document.querySelector('#app').dispatchEvent(new DragEvent("drop",{dataTransfer:t,bubbles:true,cancelable:true}))})()`);
  await page.sleep(500);
  out.push("a picture dropped waits to be placed: " + (await q(`!!document.querySelector('#loaded')`)));
  a = await at("p1", 330, 75); b = await at("p1", 430, 150);
  await drag(a[0], a[1], b[0], b[1]);
  await page.sleep(300);
  p = await probe();
  const pic = p.frames.find((f) => f.content === "image");
  const linesNoWrap = p.stories[0].lines.join("+");
  out.push(`placed by dragging a size: a picture frame ${pic ? Math.round(pic.w) + " by " + Math.round(pic.h) : "none"} holding ${p.pics.join(", ")}`);
  await tab("Text wrap");
  await q(`document.querySelector('#panel-wrap').scrollIntoView()`);
  await page.click('#panel-wrap [title="Wrap around its box"]'); await page.sleep(300);
  p = await probe();
  out.push(`wrap around its box: ${p.frames.find((f) => f.content === "image").wrap}; the story's lines ${linesNoWrap} became ${p.stories[0].lines.join("+")}`);
  await shot("06-wrap");

  // ---- A parent page with a page number.
  await pick("#page-pick", "A:0"); await page.sleep(300);
  p = await probe();
  out.push(`the parent is on show: ${p.viewing}`);
  await page.click("#tool-type");
  a = await at("A:0", 60, 790); b = await at("A:0", 240, 815);
  await drag(a[0], a[1], b[0], b[1]);
  await type("Page ");
  await menu("Type", "Current page number");
  a = await at("A:1", 300, 790); b = await at("A:1", 500, 815);
  await drag(a[0], a[1], b[0], b[1]);
  await type("Designs, page ");
  await menu("Type", "Current page number");
  await key("Escape");
  await pick("#page-pick", "p2"); await page.sleep(400);
  p = await probe();
  const ms = p.stories.filter((s) => p.frames.find((f) => f.id === s.frames[0]).page.includes(":"));
  out.push(`two frames on parent A, each with the page-number mark: ${ms.length}; back on page ${p.pages.find((x) => x.id === p.pageNow).label}, every page takes parent ${p.pages.map((x) => x.master).join("")}`);
  await shot("07-parent");

  // ---- Undo and redo.
  const count = p.frames.length, steps = p.past;
  await page.click("#tool-select");
  await key("z", { meta: true }); await key("z", { meta: true }); await page.sleep(200);
  p = await probe();
  out.push(`undo twice: ${steps} steps became ${p.past}, redo has ${p.future}`);
  await key("z", { meta: true, shift: true }); await key("z", { meta: true, shift: true }); await page.sleep(200);
  p = await probe();
  out.push(`redo twice: back to ${p.past} steps, ${p.frames.length === count ? "the same" : "different"} frames`);

  // ---- Export a PDF: what is handed to the browser to save is read back.
  await q(`(()=>{const o=URL.createObjectURL;window.__saved=[];URL.createObjectURL=b=>{window.__saved.push(b);return o(b)}})()`);
  await menu("File", "Export…");
  await page.click("#export-go"); await page.sleep(2500);
  // (The file is bytes: a JPEG as it is, each page's content deflated. It is read a byte to a
  // character, so that offsets hold, and the deflated streams are inflated here, by Node's own
  // zlib, before the words in them are looked for.)
  const saved = async () => Buffer.from(await q(`(async()=>{const b=window.__saved[window.__saved.length-1];if(!b)return "";const u=new Uint8Array(await b.arrayBuffer());let s="";for(let i=0;i<u.length;i+=8192)s+=String.fromCharCode(...u.subarray(i,i+8192));return btoa(s)})()`), "base64").toString("latin1");
  const rawPdf = await saved();
  if (process.env.DESIGNS_SHOTS) (await import("node:fs")).writeFileSync(`${process.env.DESIGNS_SHOTS}/out.pdf`, rawPdf, "latin1");
  const xref = Number((rawPdf.match(/startxref\n(\d+)/) || [])[1]);
  const { inflateSync } = await import("node:zlib");
  const inflated = (raw) => raw.replace(/\/Filter \/FlateDecode \/Length (\d+) >>\nstream\n/g, (head, n, at) => head + inflateSync(Buffer.from(raw.slice(at + head.length, at + head.length + Number(n)), "latin1")).toString("latin1") + "\n%inflated\n");
  const pdf = inflated(rawPdf);
  out.push(`PDF written: ${pdf.length > 2000 ? "some thousands of" : pdf.length} bytes, begins ${pdf.slice(0, 8)}, ends ${pdf.trimEnd().slice(-5)}, page objects: ${(pdf.match(/\/Type \/Page /g) || []).length}, /Count ${(pdf.match(/\/Count (\d+)/) || [])[1]}, the xref table is where startxref says: ${rawPdf.slice(xref, xref + 4) === "xref"}`);
  out.push(`in it: text set in ${[...new Set(pdf.match(/\/BaseFont \/[A-Za-z-]+/g) || [])].length} standard fonts, shown with ${(pdf.match(/\] TJ\nET/g) || []).length} text runs; the picture as a JPEG: ${/\/DCTDecode/.test(pdf)}; page 2's number from its parent: ${/\(Page 2\)\] TJ/.test(pdf) || /\(2\)\] TJ/.test(pdf)}`);

  // ---- Save: a .designs file is a zip of the document and its pictures; dropped back on the window it opens.
  await menu("File", "Save a copy to disk"); await page.sleep(1500);
  const designsFile = await q(`(async()=>{const b=window.__saved[window.__saved.length-1];if(!b)return "";const u=new Uint8Array(await b.arrayBuffer());let s="";for(let i=0;i<u.length;i+=8192)s+=String.fromCharCode(...u.subarray(i,i+8192));return btoa(s)})()`);
  const raw = Buffer.from(designsFile, "base64").toString("latin1");
  out.push(`saved: a zip (${raw.slice(0, 2)}) holding ${["document.json", "pictures/"].filter((n) => raw.includes(n)).join(" and ")}`);
  p = await probe();
  const was = { frames: p.frames.length, stories: p.stories.length, text: p.stories[0].text.length };
  await menu("File", "Close"); await page.sleep(400);
  out.push("closed: the start screen is back: " + (await q(`!!document.querySelector('#home')`)) + ", and lists it under Recent: " + (await q(`document.querySelectorAll('.recent').length`)));
  await q(`(()=>{const t=new DataTransfer();t.items.add(new File([Uint8Array.from(atob(${JSON.stringify(designsFile)}),c=>c.charCodeAt(0))],"saved.designs"));document.querySelector('#app').dispatchEvent(new DragEvent("drop",{dataTransfer:t,bubbles:true,cancelable:true}))})()`);
  await page.sleep(1500);
  p = await probe();
  out.push(`the file dropped on the window opens: ${p.frames.length} of ${was.frames} frames, ${p.stories.length} of ${was.stories} stories, the first story's ${p.stories[0].text.length} of ${was.text} characters, its picture ${p.pics.join(", ")}, nothing to undo: ${p.past === 0}`);

  // ---- A page as a PNG: the window's own drawing of it, made off the page and read back.
  await menu("File", "Export…");
  await q(`(()=>{const e=document.querySelector('#export-kind');const f=e.matches('select')?e:e.querySelector('select');f.value='png';f.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await q(`(()=>{const e=document.querySelector('#export-range');const f=e.matches('input')?e:e.querySelector('input');f.value='1';f.dispatchEvent(new Event('input',{bubbles:true}));f.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await page.sleep(150);
  const savedBefore = await q(`window.__saved.length`);
  await page.click("#export-go"); await page.sleep(3000);
  const pagePng = await q(`(async()=>{if(window.__saved.length==${savedBefore})return null;const b=window.__saved[window.__saved.length-1];const head=new Uint8Array(await b.slice(0,4).arrayBuffer());if(head[0]==80&&head[1]==75)return {zip:true};const i=await createImageBitmap(b),c=new OffscreenCanvas(i.width,i.height),g=c.getContext('2d');g.drawImage(i,0,0);const k=i.width/${p.w};const at=(x,y)=>[...g.getImageData(Math.round(x*k),Math.round(y*k),1,1).data];const box=(x,y,w,h)=>{const d=g.getImageData(Math.round(x*k),Math.round(y*k),Math.round(w*k),Math.round(h*k)).data;let dark=0;for(let j=0;j<d.length;j+=4)if(d[j]+d[j+1]+d[j+2]<200)dark++;return dark};return {w:i.width,h:i.height,corner:at(4,4),ink:box(50,60,240,60)}})()`);
  out.push(pagePng == null ? "pages as PNG: nothing was saved" : pagePng.zip ? "pages as PNG: a zip of them (PK), one for each page" : `page 1 as a PNG at 144 to the inch: ${pagePng.w === p.w * 2 && pagePng.h === p.h * 2 ? "twice the page's points each way" : pagePng.w + " by " + pagePng.h}, its corner ${pagePng.corner.join(",")}, ink where the heading is: ${pagePng.ink > 50}`);

  // ---- Typing on the canvas: the keyboard is with a field no one sees; composed and pasted words arrive.
  await page.click("#tool-type");
  a = await at("p1", 60, 70);
  await mouse("mousePressed", a[0], a[1]); await mouse("mouseReleased", a[0], a[1]); await page.sleep(200);
  p = await probe();
  const sid = p.ed, len = () => p.stories.find((s) => s.id === sid)?.text.length, paras = () => p.stories.find((s) => s.id === sid)?.paras.length;
  const l0 = len(), p0 = paras();
  const spot = await q(`(()=>{const f=document.activeElement,c=document.querySelector('#canvas').getBoundingClientRect(),r=f.getBoundingClientRect();return [f.tagName.toLowerCase(),r.x>c.x&&r.x<c.right&&r.y>c.y&&r.y<c.bottom]})()`);
  out.push(`a press in the story with the type tool: the keyboard is with a ${spot[0]}, placed at the caret on the canvas: ${spot[1]}; the canvas knows: ${p.field}`);
  await page.send("Input.imeSetComposition", { text: "に", selectionStart: 1, selectionEnd: 1 }); await page.sleep(80);
  p = await probe();
  out.push(`an input method composing "に": shown at the caret ("${p.ime}"), nothing in the story yet: ${len() === l0}`);
  await page.send("Input.insertText", { text: "日本" }); await page.sleep(120);
  p = await probe();
  out.push(`the composition taken as 日本: ${len() - l0} characters more, nothing composing: ${p.ime === ""}`);
  await page.send("Input.insertText", { text: "pasted\nwords" }); await page.sleep(120);
  p = await probe();
  out.push(`words pasted in two lines: ${len() - l0 - 2} characters more, ${paras() - p0} paragraph more`);
  await type("ok"); await key("Backspace"); await page.sleep(100);
  p = await probe();
  out.push(`two letters typed and one rubbed out: ${len() - l0 - 14} more`);

  // ---- A font file (tests/fixtures/font: 1000 units; A V o 600 wide, a space 250, the ligature fi 520;
  // A V kerned -80, V o -60; ascent 800): text set in it is measured from the file, and the PDF carries it.
  await menu("File", "Close"); await page.sleep(400);
  await page.click("#home-new"); await page.sleep(200);
  await page.click("#nd-create"); await page.sleep(1300);
  const face = readFileSync(new URL("./fixtures/font/mote-test.ttf", import.meta.url)).toString("base64");
  await q(`(()=>{const t=new DataTransfer();t.items.add(new File([Uint8Array.from(atob(${JSON.stringify(face)}),c=>c.charCodeAt(0))],"mote-test.ttf"));document.querySelector('#app').dispatchEvent(new DragEvent("drop",{dataTransfer:t,bubbles:true,cancelable:true}))})()`);
  await page.sleep(600);
  await page.click("#tool-type");
  a = await at("p1", 50, 60); b = await at("p1", 400, 300);
  await drag(a[0], a[1], b[0], b[1]);
  await pick("#font-pick", "Mote Test");
  await type("AVo fi");
  await page.sleep(900);
  p = await probe();
  out.push(`a font file dropped is a family (${p.files.join(", ")}) the browser has: ${await q(`document.fonts.check('12px "Mote Test"')`)}; "AVo fi" set in it at 12 pt stands at ${p.first.xs.map((x) => Math.round(x * 100) / 100).join(" ")} (from the file: ${p.first.file}), ascent ${Math.round(p.first.asc * 100) / 100}`);
  await key("Escape");
  await menu("File", "Export…");
  // (The format is as the PNG export above left it.)
  await q(`(()=>{const e=document.querySelector('#export-kind');const f=e.matches('select')?e:e.querySelector('select');f.value='pdf';f.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await q(`(()=>{const e=document.querySelector('#export-range');const f=e.matches('input')?e:e.querySelector('input');f.value='';f.dispatchEvent(new Event('input',{bubbles:true}));f.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await page.sleep(150);
  await page.click("#export-go"); await page.sleep(2500);
  // (Bytes again: the font file is in it as it is, and the glyph runs are in the pages' deflated content.)
  const rawPdf2 = await saved();
  if (process.env.DESIGNS_SHOTS) (await import("node:fs")).writeFileSync(`${process.env.DESIGNS_SHOTS}/font.pdf`, rawPdf2, "latin1");
  const pdf2 = inflated(rawPdf2);
  out.push(`its PDF embeds the font: ${(pdf2.match(/\/BaseFont \/[A-Z]{6}\+[A-Za-z]+/) || ["no"])[0].replace(/\/[A-Z]{6}\+/, "/ABCDEF+")}, as a TrueType file: ${/\/FontFile2 \d+ 0 R/.test(pdf2)}, widths ${(pdf2.match(/\/W \[[^\n]*?\]\]/) || [""])[0]}; the words by glyph, kerned: ${(pdf2.match(/\[<[^\n]*?\] TJ/g) || []).join(" ")}`);
  return out;
};
