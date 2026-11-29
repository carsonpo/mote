// tests/keys/app.mote: modifier keys.
//   mote build tests/keys/app.mote --out tests/out/keys --single
//   node tests/real.mjs tests/out/keys/index.html tests/keys.real.mjs
export default async (page) => {
  const out = [];
  await page.size(800, 600);
  await page.sleep(300);
  const txt = (id) => page.eval(`document.getElementById(${JSON.stringify(id)}).textContent`);
  // A key event made by hand: what it carried, and whether the page kept it from the browser.
  const press = (key, mods = {}) => page.eval(`(()=>{const p=document.getElementById("pad");p.focus();const e=new KeyboardEvent("keydown",{key:${JSON.stringify(key)},bubbles:true,cancelable:true,...${JSON.stringify(mods)}});p.dispatchEvent(e);return e.defaultPrevented})()`);
  const mac = await page.eval(`/Mac|iP(hone|ad|od)/.test(navigator.platform||navigator.userAgent)`);
  const mod = mac ? { metaKey: true } : { ctrlKey: true };
  const other = mac ? { ctrlKey: true } : { metaKey: true };
  out.push("a plain key: kept from the browser " + (await press("a")) + ", heard as " + (await txt("said")));
  out.push("mod+s (a chord it takes): kept " + (await press("s", mod)) + ", heard as " + (await txt("said")));
  out.push("mod+shift+s (not listed): kept " + (await press("S", { ...mod, shiftKey: true })) + ", heard as " + (await txt("said")));
  out.push("the other command key + s: kept " + (await press("s", other)));
  out.push("Tab: kept " + (await press("Tab")) + ", heard as " + (await txt("said")));
  out.push("alt+x: heard as " + ((await press("x", { altKey: true })), await txt("said")));
  await page.eval(`(()=>{const p=document.getElementById("pad"),r=p.getBoundingClientRect();p.dispatchEvent(new PointerEvent("pointerdown",{bubbles:true,clientX:r.left+10,clientY:r.top+20,shiftKey:true,button:2,pressure:0.5,pointerId:1}))})()`);
  out.push("a press: " + (await txt("drawn")));
  await page.eval(`(()=>{const p=document.getElementById("pad"),r=p.getBoundingClientRect();p.dispatchEvent(new PointerEvent("pointerdown",{bubbles:true,clientX:r.left+10,clientY:r.top+20,pointerId:1}))})()`);
  out.push("a plain press after it: " + (await txt("drawn")));
  await press("q", { shiftKey: true });
  await page.eval(`window.dispatchEvent(new Event("blur"))`);
  await press("z");
  out.push("after the window lost the keyboard, nothing is held: " + (await txt("said")));
  return out;
};
