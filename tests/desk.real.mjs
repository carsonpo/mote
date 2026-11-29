// What a page asks of the machine (tests/desk/app.mote): several files and a
// folder from the file dialog (answered through the browser's own dialog
// hook, with the files of tests/fixtures/desk), a folder dropped, the
// clipboard both ways, the print dialog and the whole screen.
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL("./fixtures/desk/", import.meta.url));

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const said = () => q(`document.querySelector('#said').textContent`);
  const until = async (js) => { for (let i = 0; i < 60 && !(await q(js)); i++) await page.sleep(50); };
  const origin = await q(`location.origin`);

  // ---- files: the dialog is the browser's; what is chosen in it is said here.
  await page.send("Page.setInterceptFileChooserDialog", { enabled: true });
  const choose = async (button, files) => {
    const seen = page.events.length;
    await page.click(button);
    let dialog;
    for (let i = 0; i < 60 && !dialog; i++) {
      await page.sleep(50);
      dialog = page.events.slice(seen).find((e) => e.method == "Page.fileChooserOpened");
    }
    if (!dialog) return "no dialog opened";
    const before = await said();
    await page.send("DOM.setFileInputFiles", { files, backendNodeId: dialog.params.backendNodeId });
    await until(`document.querySelector('#said').textContent != ${JSON.stringify(before)}`);
    return `(the dialog let ${dialog.params.mode == "selectMultiple" ? "several" : "one"} be chosen) ` + (await said());
  };
  out.push("fs.pick: " + (await choose("#one", [dir + "a.txt"])));
  out.push("fs.pickMany: " + (await choose("#many", [dir + "a.txt", dir + "b.txt"])));
  out.push("fs.pickFolder, of .txt and pictures: " + (await choose("#folder", [dir + "trip"])));

  // ---- a folder let go over the page: every file in it, with its path.
  const place = await q(`(()=>{const r=document.querySelector('#desk').getBoundingClientRect();return [r.x+20,r.y+r.height-10]})()`);
  const data = { items: [], files: [dir + "trip", dir + "a.txt"], dragOperationsMask: 1 };
  for (const type of ["dragEnter", "dragOver", "drop"]) await page.send("Input.dispatchDragEvent", { type, x: place[0], y: place[1], data });
  await until(`document.querySelector('#drops').textContent.split(', ').length >= 4`);
  out.push("a folder and a file dropped: " + (await q(`document.querySelector('#drops').textContent`)));

  // ---- the clipboard: refused, then allowed.
  for (const name of ["clipboard-read", "clipboard-write"]) await page.send("Browser.setPermission", { permission: { name }, setting: "denied", origin });
  await page.click("#get-text"); await until(`document.querySelector('#said').textContent.startsWith('text')`);
  out.push("the browser says no: " + (await said()));
  for (const name of ["clipboard-read", "clipboard-write"]) await page.send("Browser.setPermission", { permission: { name }, setting: "granted", origin });
  await page.click("#put-text"); await until(`document.querySelector('#said').textContent == 'put text'`);
  out.push("clipboard.put(text), then the browser's own read: " + JSON.stringify(await q(`navigator.clipboard.readText()`)));
  await q(`navigator.clipboard.writeText("from another program")`);
  await page.click("#get-text"); await until(`document.querySelector('#said').textContent.startsWith('text')`);
  out.push("clipboard.text(): " + (await said()));
  await page.click("#get-picture"); await until(`document.querySelector('#said').textContent.startsWith('picture')`);
  out.push("clipboard.image() with only words there: " + (await said()));
  await page.click("#put-picture"); await until(`document.querySelector('#said').textContent == 'put a picture'`);
  out.push("clipboard.put(picture), then the browser's own read: " + (await q(`(async()=>{const items=await navigator.clipboard.read();const b=await items[0].getType("image/png");const h=new Uint8Array(await b.arrayBuffer());return items[0].types.join(",")+", "+(h[1]==80&&h[2]==78&&h[3]==71?"a PNG":"not a PNG")})()`)));
  await page.click("#get-picture"); await until(`document.querySelector('#said').textContent.startsWith('picture: 2')`);
  out.push("clipboard.image(): " + (await said()));

  // ---- paste: the event, with words and a file; a field keeps its own.
  const paste = (on) => q(`(()=>{const t=new DataTransfer();t.setData("text/plain","pasted words");t.items.add(new File([new Uint8Array(5)],"shot.png",{type:"image/png"}));document.querySelector(${JSON.stringify(on)}).dispatchEvent(new ClipboardEvent("paste",{clipboardData:t,bubbles:true,cancelable:true}))})()`);
  await paste("body"); await until(`document.querySelector('#said').textContent.startsWith('pasted')`);
  out.push("paste with the keyboard nowhere: " + (await said()));
  await page.click("#put-text"); await until(`document.querySelector('#said').textContent == 'put text'`);
  await paste("#field"); await page.sleep(150);
  out.push("paste into a field inside it is the field's: the page heard " + ((await said()) == "put text" ? "nothing" : "it too"));

  // ---- print: what is laid out for the printer, read while the dialog would be open.
  await page.send("Emulation.setEmulatedMedia", { media: "print" });
  await q(`window.print = () => { const shown = (id) => document.querySelector(id).getClientRects().length > 0; window.__printed = "inside " + shown("#inside") + ", outside " + shown("#outside") + ", the buttons " + shown("#print") + ", what says print display=none: " + shown("#off-paper"); dispatchEvent(new Event("afterprint")); }`);
  await page.click("#print");
  out.push("screen.print(): on paper: " + (await q(`window.__printed`)));
  await page.click("#print-box");
  out.push("screen.print(box): on paper: " + (await q(`window.__printed`)) + "; afterwards the page is whole again: " + (await q(`document.querySelector("#outside").getClientRects().length > 0 && !document.querySelector("[data-mote-print]")`)));
  await page.send("Emulation.setEmulatedMedia", { media: "" });

  // ---- the whole screen.
  const full = () => q(`document.querySelector('#is-full').textContent + ", the browser's full-screen element: " + (document.fullscreenElement ? (document.fullscreenElement.id || document.fullscreenElement.tagName.toLowerCase()) : "none")`);
  out.push("at first: " + (await full()));
  await page.click("#full"); await page.sleep(400);
  out.push("screen.fullscreen(true): " + (await full()));
  await q(`document.querySelector('#leave').click()`); await page.sleep(400);
  out.push("screen.fullscreen(false): " + (await full()));
  await page.click("#full-box"); await page.sleep(400);
  out.push("screen.fullscreen(true, box): " + (await full()));
  await q(`document.exitFullscreen()`); await page.sleep(400);
  out.push("left by the browser (Escape): " + (await full()));

  // ---- a style that was refused.
  out.push("image-rendering=pixelated: " + (await q(`getComputedStyle(document.querySelector('#pixels')).imageRendering`)));
  return out;
};
