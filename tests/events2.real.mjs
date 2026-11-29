// tests/events2/app.mote: `it` in handler blocks, events through components, events on the
// built-in widgets, `watch`, and state told of writes through a hidden name and a json alias.
//   mote build tests/events2/app.mote --out tests/out/events2 --single
//   node tests/real.mjs tests/out/events2/index.html tests/events2.real.mjs
export default async (page) => {
  const out = [];
  await page.size(1000, 700);
  await page.sleep(400);
  const txt = (id) => page.eval(`document.getElementById(${JSON.stringify(id)}).textContent`);
  const heard = async () => {
    const h = await txt("heard");
    await page.click("#clear");
    return h || "(nothing)";
  };
  const away = () => page.click("#heard");
  out.push("when the page opens, no watch has run: " + (await txt("trail")));

  // `it` in a block on an element.
  await page.click("#plain");
  await page.type("hi");
  out.push("a field's block: " + (await txt("values")) + "; " + (await heard()));
  await page.click("#num");
  await page.type("4");
  await page.click("#tick");
  out.push("a number field's it is a number, a checkbox's a bool: " + (await txt("values")));
  await page.eval(`(()=>{const p=document.getElementById("pad"),r=p.getBoundingClientRect();
    const at={bubbles:true,cancelable:true,clientX:r.left+12,clientY:r.top+7};
    p.dispatchEvent(new PointerEvent("pointerdown",{...at,pointerId:1}));
    p.dispatchEvent(new MouseEvent("contextmenu",at));
    p.dispatchEvent(new MouseEvent("dblclick",at))})()`);
  out.push("a press, the menu button and a double press say where: " + (await heard()));

  // Events that are not props of a component, on its first element.
  await page.click("#entry");
  await page.type("!");
  await page.key("Enter");
  await away();
  out.push("on a component whose first element is the field: " + (await heard()));
  await page.click("#wrapped input");
  await page.type("?");
  await page.key("Enter");
  await away();
  out.push("on one whose field is inside its first element: " + (await heard()));
  await page.eval(`(()=>{const s=document.getElementById("choice");s.value="b";s.dispatchEvent(new Event("input",{bubbles:true}));s.dispatchEvent(new Event("change",{bubbles:true}))})()`);
  await page.sleep(50);
  out.push("on a select of the page's own: " + (await heard()) + "; " + (await txt("trail")));
  await page.click("#numc");
  await page.type("1");
  await away();
  out.push("a block on a prop the component hands its field (it + 1): " + (await txt("values")));
  await page.click("#tap button, #tap");
  out.push("a block where nothing is handed over: " + (await heard()));

  // The built-in widgets hear the keyboard come, go, and type.
  for (const id of ["ed", "term", "flow", "surf", "canv", "reel"]) {
    await page.click("#" + id);
    await page.type("k");
    await away();
    out.push(id + ": " + (await heard()));
  }

  // watch.
  await page.click("#to-b-again");
  await page.sleep(50);
  out.push("set to what it already is: " + (await txt("trail")));
  await page.click("#expose");
  await page.click("#expose");
  await page.sleep(50);
  out.push("a record written into, twice: " + (await txt("trail")));
  await page.click("#deep");
  await page.click("#num");
  await page.type("3");
  await page.sleep(50);
  out.push("a watch among markup, while its part is shown: " + (await txt("trail")));
  await page.click("#deep");
  await page.click("#num");
  await page.type("0");
  await page.sleep(50);
  out.push("and after it is gone: " + (await txt("trail")));

  // Telling state.
  await page.click("#nudge");
  out.push("a local named like a state, in an action that writes into what it was handed: " + (await txt("frames")));
  await page.click("#put");
  out.push("a write through a json name with a computed key: " + (await txt("frames")));

  // submit= on a field is the Enter that sends it, not the Enter that takes what an
  // input method was composing.
  for (const id of ["ime", "imec"]) {
    await page.click("#" + id);
    await page.send("Input.imeSetComposition", { text: "にほ", selectionStart: 2, selectionEnd: 2 });
    await page.sleep(50);
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 229 });
    await page.send("Input.insertText", { text: "日本" });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
    await page.sleep(50);
    await page.eval(`(()=>{const f=document.getElementById(${JSON.stringify(id)});
      f.dispatchEvent(new CompositionEvent("compositionstart",{bubbles:true,data:""}));
      f.dispatchEvent(new KeyboardEvent("keydown",{bubbles:true,cancelable:true,key:"Enter",isComposing:true}));
      f.dispatchEvent(new CompositionEvent("compositionend",{bubbles:true,data:"日本"}));
      f.dispatchEvent(new KeyboardEvent("keydown",{bubbles:true,cancelable:true,key:"Enter",keyCode:229}))})()`);
    await page.sleep(50);
    const composing = await heard();
    await page.click("#" + id);
    await page.key("Enter");
    out.push(id + ": the Enter that takes a composition sends nothing: " + composing + "; " + (await page.eval(`document.getElementById(${JSON.stringify(id)}).value`)) + "; Enter after: " + (await heard()));
  }
  return out;
};
