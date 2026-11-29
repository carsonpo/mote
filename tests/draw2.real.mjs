// tests/draw2/app.mote: the 2D surface beyond flat shapes. Every check reads
// the canvas's own pixels back.
//   mote build tests/draw2/app.mote --out tests/out/draw2 --single
//   node tests/real.mjs tests/out/draw2/index.html tests/draw2.real.mjs
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  await page.size(900, 1100);
  await page.sleep(500);
  // A pixel of a surface, by name: near enough to a plain colour, or its numbers.
  const names = { white: [255, 255, 255], black: [0, 0, 0], red: [255, 0, 0], green: [0, 255, 0], blue: [0, 0, 255], yellow: [255, 255, 0], "dark green": [0, 170, 0], "red and blue, half each": [128, 0, 128], "half red": [255, 128, 128], "half blue": [128, 128, 255], grey: [128, 128, 128], "blue at half over red at half": [127, 63, 191], accent: [10, 132, 255], "dark red": [128, 0, 0] };
  const name = (d) => {
    if (d[3] < 10) return "clear";
    for (const k in names) if (names[k].every((v, i) => Math.abs(v - d[i]) <= 14)) return k;
    return d.slice(0, 3).join(" ");
  };
  const raw = (id, x, y) => q(`(()=>{const c=document.querySelector('#${id}'),r=c.width/c.clientWidth;return [...c.getContext('2d').getImageData(Math.round(${x}*r),Math.round(${y}*r),1,1).data]})()`);
  const px = async (id, x, y) => name(await raw(id, x, y));
  const row = async (id, ...at) => { const got = []; for (let i = 0; i < at.length; i += 2) got.push(await px(id, at[i], at[i + 1])); return got.join(", "); };
  // Whether any pixel of a box is near a colour.
  const has = (id, x, y, w, h, c) => q(`(()=>{const k=document.querySelector('#${id}'),r=k.width/k.clientWidth,d=k.getContext('2d').getImageData(${x}*r,${y}*r,${w}*r,${h}*r).data,c=${JSON.stringify(c)};for(let i=0;i<d.length;i+=4)if(Math.abs(d[i]-c[0])<40&&Math.abs(d[i+1]-c[1])<40&&Math.abs(d[i+2]-c[2])<40)return true;return false})()`);
  const text = (id) => q(`document.querySelector('#${id}').textContent`);

  out.push("a fill that is a gradient, red to blue across 100: at 2, 50, 98 → " + await row("fills", 2, 20, 50, 20, 98, 20));
  out.push("a radial one, green to blue: its middle, its edge → " + await px("fills", 150, 20) + ", " + (await raw("fills", 150, 2)).map((v, i) => i == 2 ? v > 200 : v < 60).slice(0, 3).every(Boolean).toString().replace("true", "blue") + "; outside it → " + await px("fills", 128, 2));
  out.push("stops at places (red to the half, then blue): at 40, 49, 51, 60 of 100 → " + await row("fills", 240, 20, 249, 20, 251, 20, 260, 20));
  out.push("a stroke that is a gradient, green to blue: its ends → " + await row("fills", 2, 60, 98, 60) + "; beside the line → " + await px("fills", 50, 50));
  out.push("a conic one, red green blue red: right of the middle going round → " + [await raw("fills", 165, 71), await raw("fills", 143, 83), await raw("fills", 143, 57)].map((d) => d[0] > d[1] && d[0] > d[2] ? "mostly red" : d[1] > d[2] ? "mostly green" : "mostly blue").join(", "));
  out.push("a fill that is a pattern (a red and a blue pixel, ten times the size): tiles across → " + await row("fills", 205, 60, 215, 60, 225, 60, 235, 60));
  out.push("a role inside a gradient is the page's: " + await px("fills", 280, 70));

  out.push("a path of two contours, even-odd: the ring, its hole → " + await row("paths", 10, 10, 30, 30));
  out.push("both turning the same way, non-zero: " + await row("paths", 90, 10, 110, 30) + "; the inner one reversed: " + await row("paths", 170, 10, 190, 30));
  out.push("both contours stroked and closed: outer's left side, its closing side, the inner's closing side, between them → " + await row("paths", 240, 30, 240, 50, 255, 30, 248, 30));
  out.push("drawing only inside a triangle: inside it, past its slope → " + await row("paths", 10, 90, 50, 130));
  out.push("only inside a ring (even-odd): the ring, its hole → " + await row("paths", 85, 85, 110, 110));
  out.push("only inside curves, under a move: the middle, a corner of the square drawn → " + await row("paths", 190, 110, 163, 83));
  out.push("the rectangle form still clips, and a pop ends a clip: inside, outside, drawn after → " + await row("paths", 250, 100, 270, 100, 290, 130));

  out.push("green on red, multiply: red alone, where they cross, green alone → " + await row("mixes", 10, 20, 30, 20, 50, 20));
  out.push("green on red, screen: where they cross → " + await px("mixes", 110, 20) + "; the next drawing is plain → " + await px("mixes", 160, 10));
  out.push("two shapes at half opacity each: where they cross → " + await px("mixes", 30, 80));
  out.push("the same two as one layer at half opacity: red alone, where they cross, blue alone → " + await row("mixes", 90, 80, 110, 80, 130, 80));
  out.push("a layer multiplied as a whole, under a move, a push in it, a layer in it: red alone, green on red, black at half on red → " + await row("mixes", 170, 80, 200, 80, 240, 80) + "; off the red, green and the black → " + await row("mixes", 225, 80, 245, 80) + "; the pen after it → " + await px("mixes", 290, 70));
  out.push("a hard shadow, 10 down and right: the shape, below its corner, beside it → " + await row("mixes", 15, 135, 35, 155, 45, 125));
  const soft = await raw("mixes", 74, 135);
  out.push("a soft shadow: beside the shape it is " + (soft[0] < 250 && soft[0] > 60 && soft[0] === soft[1] ? "grey" : "not grey: " + soft) + ", far from it " + await px("mixes", 50, 160) + "; no shadow on the next drawing → " + await px("mixes", 175, 145));
  out.push("a layer's shadow is the group's: under both shapes at once → " + await row("mixes", 225, 143, 240, 135) + "; not between them → " + await px("mixes", 217, 130));
  out.push("a matrix that leans: the square's top left, its bottom left moved right → " + await row("mixes", 255, 122, 255, 148, 285, 148));
  out.push("a picture at half opacity: " + await row("mixes", 0, 170, 1, 170) + "; stretched with hard pixels: " + await row("mixes", 25, 180, 38, 180, 42, 180, 55, 180));
  out.push("a layer left open is put down: " + await px("mixes", 110, 180));

  out.push("text with only a line: red is drawn " + await has("words", 4, 4, 100, 40, [255, 0, 0]) + ", black is not " + !(await has("words", 4, 4, 100, 40, [0, 0, 0])));
  out.push("text filled and lined: blue " + await has("words", 4, 54, 100, 40, [0, 0, 255]) + ", red " + await has("words", 4, 54, 100, 40, [255, 0, 0]));
  out.push("room between letters (100): ink in the first letter's place " + await has("words", 4, 104, 24, 40, [0, 0, 0]) + ", none where the second would have been " + !(await has("words", 30, 104, 90, 40, [0, 0, 0])) + ", ink 124 further on " + await has("words", 128, 104, 24, 40, [0, 0, 0]) + "; measured, the two are 200 wider: " + await px("words", 4 + 248 - 2, 120).then((c) => c === "dark green" ? "yes" : "no (" + c + ")"));
  out.push("text filled with a gradient: green on the left " + await has("words", 4, 154, 44, 40, [0, 255, 0]) + ", blue on the right " + await has("words", 56, 154, 44, 40, [0, 0, 255]) + ", no blue on the left " + !(await has("words", 4, 154, 40, 40, [0, 0, 255])));
  out.push("what was drawn, read with the pen and drawn again beside it: red there too " + await has("words", 204, 4, 96, 40, [255, 0, 0]));

  await page.click("#snap");
  await page.sleep(100);
  out.push("a surface read from an action: " + await text("read"));
  await page.click("#export");
  await page.sleep(1500);
  out.push("a picture drawn off the page, 60 by 40 at 2 pixels each: " + await text("made"));
  await page.click("#rule");
  await page.sleep(100);
  out.push("text measured with no pen: " + await text("ruled"));

  // Typing: a press on the surface gives it the keyboard.
  const paper = await q(`(()=>{const r=document.querySelector('#paper').getBoundingClientRect();return [r.x,r.y]})()`);
  const where = () => q(`(()=>{const a=document.activeElement,c=document.querySelector('#paper').getBoundingClientRect(),r=a.getBoundingClientRect();return a.tagName.toLowerCase()+' at '+Math.round(r.x-c.x)+','+Math.round(r.y-c.y)+', '+Math.round(r.height)+' high'})()`);
  await page.click("#other");
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: paper[0] + 50, y: paper[1] + 50, button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 });
  await page.sleep(100);
  out.push("a press on the surface: the keyboard is with a " + await where() + " (the caret's place); " + await text("heard"));
  await page.type("hi");
  out.push("two letters typed: " + await text("heard"));
  await page.send("Input.insertText", { text: "é" });
  await page.sleep(50);
  out.push("a letter put in whole (a dead key's, an emoji's): " + await text("heard"));
  await page.send("Input.imeSetComposition", { text: "に", selectionStart: 1, selectionEnd: 1 });
  await page.sleep(50);
  out.push("an input method composing: " + await text("heard"));
  await page.send("Input.imeSetComposition", { text: "にほ", selectionStart: 2, selectionEnd: 2 });
  await page.sleep(50);
  out.push("composing more: " + await text("heard"));
  await page.send("Input.insertText", { text: "日本" });
  await page.sleep(50);
  out.push("the composition taken: " + await text("heard"));
  await page.send("Input.imeSetComposition", { text: "x", selectionStart: 1, selectionEnd: 1 });
  await page.send("Input.imeSetComposition", { text: "", selectionStart: 0, selectionEnd: 0 });
  await page.sleep(50);
  out.push("a composition given up: " + await text("heard"));
  await page.key("Enter");
  out.push("Enter is a key, not a line: " + await text("heard"));
  await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowLeft", windowsVirtualKeyCode: 37, modifiers: 8 });
  await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "ArrowLeft", windowsVirtualKeyCode: 37 });
  await page.sleep(50);
  out.push("shift and an arrow, heard above the surface: " + await text("heard"));
  await page.key("Tab");
  out.push("a chord the element above takes (tab) is kept from the browser: " + await text("heard") + ", the keyboard still with a " + await q(`document.activeElement.tagName.toLowerCase()`));
  // A paste: the clipboard's words go into the field as the browser puts them.
  await q(`document.execCommand("insertText", false, "two\\nlines")`);
  await page.sleep(50);
  out.push("words put in at once, as a paste is: " + await text("heard"));
  // The browser's own undo (⌘Z, Ctrl+Z) finds nothing in the field to bring back: undoing is the page's.
  const mac = await q(`/Mac|iP(hone|ad|od)/.test(navigator.platform||navigator.userAgent)`);
  await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "z", code: "KeyZ", windowsVirtualKeyCode: 90, modifiers: mac ? 4 : 2, commands: ["undo"] });
  await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "z", code: "KeyZ", windowsVirtualKeyCode: 90, modifiers: mac ? 4 : 2 });
  await page.sleep(50);
  out.push("the browser's undo: the key is heard, the words are as they were: " + await text("heard").then((t) => t.replace(/ inside.*/, "")));
  await page.click("#move");
  await page.sleep(100);
  await q(`document.querySelector('#paper').focus()`);
  await page.sleep(50);
  out.push("the caret moved, and the surface given the keyboard by the page: a " + await where());
  await page.click("#other");
  await page.sleep(50);
  out.push("a press elsewhere: " + await text("heard").then((t) => t.split(" key ")[1]));
  return out;
};
