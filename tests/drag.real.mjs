// tests/drag/app.mote: `drag=` and `dropped=`, with a real mouse and a finger.
//   mote build tests/drag/app.mote --out tests/out/drag --single
//   node tests/real.mjs tests/out/drag/index.html tests/drag.real.mjs
export default async (page) => {
  const out = [];
  await page.size(900, 600);
  await page.sleep(300);
  const txt = (id) => page.eval(`document.getElementById(${JSON.stringify(id)}).textContent`);
  // Where in an element: its middle, or a part of the way across and down.
  const at = (id, fx = 0.5, fy = 0.5) =>
    page.eval(`(()=>{const r=document.getElementById(${JSON.stringify(id)}).getBoundingClientRect();return [r.x+r.width*${fx},r.y+r.height*${fy}]})()`);
  const mouse = (type, [x, y], more = {}) =>
    page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type == "mouseReleased" ? 0 : 1, clickCount: 1, ...more });
  // Press on `from`, move in steps to `to`, and (unless told not to) let go.
  const carry = async (from, to, { fx = 0.5, fy = 0.5, drop = true, more = {} } = {}) => {
    const a = await at(from, 0.3, 0.5);
    const b = await at(to, fx, fy);
    await mouse("mousePressed", a);
    for (let i = 1; i <= 6; i++) await mouse("mouseMoved", [a[0] + ((b[0] - a[0]) * i) / 6, a[1] + ((b[1] - a[1]) * i) / 6], more);
    await page.sleep(40);
    if (drop) {
      await mouse("mouseReleased", b, more);
      await page.sleep(40);
    }
    return b;
  };
  const style = (id, prop) => page.eval(`getComputedStyle(document.getElementById(${JSON.stringify(id)})).${prop}`);
  const ghost = () =>
    page.eval(`(()=>{const g=document.body.lastElementChild;return g.style.position=="fixed"?g.textContent.trim()+" at "+g.style.transform:"none"})()`);

  // A photo over a folder: marked while it is there, then handed over.
  let end = await carry("p1", "trips", { drop: false });
  out.push("held over a folder: the folder says " + (await page.eval(`document.getElementById("trips").getAttribute("data-over")`)) +
    ", its background " + (await style("trips", "backgroundColor")) + ", the other's " + (await style("family", "backgroundColor")));
  out.push("what is carried is marked: opacity " + (await style("p1", "opacity")) + "; a copy follows the pointer: " + (await ghost()));
  await mouse("mouseReleased", end);
  await page.sleep(40);
  out.push("let go: " + (await txt("said")) + "; " + (await txt("state")));
  out.push("after: marks " + (await page.eval(`document.querySelectorAll("[data-over],[data-dragging]").length`)) + ", copy " + (await ghost()));

  // A receiver that takes anything says where it landed; one that takes another kind is passed over.
  out.push("a receiver that hears what is over it, before anything was: " + (await txt("hover")));
  end = await carry("p2", "anything", { fx: 0.25, fy: 0.5, drop: false, more: { modifiers: 1 } });
  out.push("held over it: " + (await txt("hover")));
  await mouse("mouseMoved", [end[0] + 300, end[1]]);
  await page.sleep(40);
  out.push("moved off it: " + (await txt("hover")));
  await mouse("mouseMoved", [end[0] + 35, end[1]], { modifiers: 1 });
  await page.sleep(40);
  out.push("and back: " + (await txt("hover")));
  await mouse("mouseReleased", end, { modifiers: 1 });
  await page.sleep(40);
  out.push("let go, with Alt held: " + (await txt("said")) + "; then " + (await txt("hover")));
  end = await carry("p2", "chip", { drop: false });
  out.push("a photo over what takes only words: " + (await page.eval(`document.getElementById("chip").getAttribute("data-over")`)));
  await mouse("mouseReleased", end);
  await page.sleep(40);
  out.push("let go there: " + (await txt("said")));
  await carry("word", "chip");
  out.push("a word, from one component to another: " + (await txt("said")));
  await carry("word", "trips");
  out.push("a word over a folder (takes photos): " + (await txt("said")));

  // A press without a move is a press; the press that ends a carry is not.
  await page.click("#p3 button");
  out.push("a press on a button inside what can be carried: " + (await txt("state")));
  await carry("p3", "p1");
  out.push("carried and let go over another photo (no press): " + (await txt("state")));

  // Escape, and letting go over nothing.
  end = await carry("p3", "family", { drop: false });
  await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", windowsVirtualKeyCode: 27 });
  await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", windowsVirtualKeyCode: 27 });
  await mouse("mouseReleased", end);
  await page.sleep(40);
  out.push("Escape while held: " + (await txt("state")) + "; marks " + (await page.eval(`document.querySelectorAll("[data-over],[data-dragging]").length`)));
  await carry("p3", "said");
  out.push("let go over nothing that takes it: " + (await txt("state")));

  // A list put in a new order: the line shows where it would land.
  end = await carry("one", "three", { fy: 0.8, drop: false });
  out.push("a row over the lower half of another: " + (await page.eval(`document.getElementById("three").getAttribute("data-over")`)) +
    ", lines " + (await style("three", "borderTopColor")) + " above, " + (await style("three", "borderBottomColor")) + " below");
  await mouse("mouseReleased", end);
  await page.sleep(40);
  out.push("let go: " + (await txt("said")) + "; " + (await txt("state")));
  await carry("four", "two", { fy: 0.2 });
  out.push("the last over the upper half of the first: " + (await txt("said")) + "; " + (await txt("state")));
  await carry("two", "two", { fy: 0.9 });
  out.push("a row over itself: " + (await txt("state")));

  // Held near the edge of something that scrolls, it scrolls.
  const a = await at("p3", 0.3, 0.5);
  const edge = await page.eval(`(()=>{const r=document.getElementById("tall").getBoundingClientRect();return [r.x+40,r.bottom-6]})()`);
  await mouse("mousePressed", a);
  for (let i = 1; i <= 6; i++) await mouse("mouseMoved", [a[0] + ((edge[0] - a[0]) * i) / 6, a[1] + ((edge[1] - a[1]) * i) / 6]);
  await page.sleep(600);
  const scrolled = await page.eval(`document.getElementById("tall").scrollTop`);
  await mouse("mouseReleased", edge);
  await page.sleep(40);
  out.push("held at the foot of a list that scrolls: it scrolled " + (scrolled > 60) + ", and landed on a later slot " + /slot (6|7|8|9|1\d)/.test(await txt("said")));

  // A finger: it rests, then carries; one that moves at once is scrolling.
  await page.send("Emulation.setTouchEmulationEnabled", { enabled: true });
  const touch = (type, pts) => page.send("Input.dispatchTouchEvent", { type, touchPoints: pts.map(([x, y]) => ({ x, y, id: 1 })) });
  const from = await at("p2", 0.3, 0.5);
  const to = await at("family");
  await touch("touchStart", [from]);
  await page.sleep(450);
  for (let i = 1; i <= 5; i++) await touch("touchMove", [[from[0] + ((to[0] - from[0]) * i) / 5, from[1] + ((to[1] - from[1]) * i) / 5]]);
  await page.sleep(40);
  out.push("a finger that rested, over a folder: " + (await page.eval(`document.getElementById("family").getAttribute("data-over")`)));
  await touch("touchEnd", []);
  await page.sleep(40);
  out.push("lifted: " + (await txt("said")));
  const from3 = await at("p3", 0.3, 0.5);
  await touch("touchStart", [from3]);
  for (let i = 1; i <= 5; i++) await touch("touchMove", [[from3[0] + ((to[0] - from3[0]) * i) / 5, from3[1] + ((to[1] - from3[1]) * i) / 5]]);
  await page.sleep(450);
  out.push("a finger that moved at once: over " + (await page.eval(`document.getElementById("family").getAttribute("data-over")`)));
  await touch("touchEnd", []);
  await page.sleep(40);
  out.push("lifted: " + (await txt("state")));
  return out;
};
