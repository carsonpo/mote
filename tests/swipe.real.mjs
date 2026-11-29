// tests/swipe: swipe= by finger and by mouse, what it leaves alone, and how it ends; el.transform.
//   mote build tests/swipe/app.mote --out tests/out/swipe --single
//   node tests/real.mjs tests/out/swipe/index.html tests/swipe.real.mjs
export default async (page) => {
  const out = [];
  await page.size(700, 900);
  await page.sleep(200);
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)}).textContent`);
  // Every scroller back to its start (a fling over first), and the list of what was heard emptied.
  const tidy = async () => {
    await page.sleep(150);
    await q(`document.getElementById("clear").click(); document.querySelectorAll("*").forEach(n => { if (n.scrollTop) n.scrollTop = 0; if (n.scrollLeft) n.scrollLeft = 0 })`);
    await page.sleep(60);
  };
  const heard = async (said, more = "") => {
    await page.sleep(60);
    out.push(`${said}: ${(await text("heard")) || "(nothing)"}${more && "; " + (await q(more))}`);
    await tidy();
  };
  const middle = (sel) => q(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  const mouse = (type, [x, y], more = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1, ...more });
  const drag = async (sel, dx, dy, { from = [0, 0], more = {}, up = true, steps = 6 } = {}) => {
    const [x, y] = await middle(sel);
    const a = [x + from[0], y + from[1]];
    await mouse("mousePressed", a, more);
    for (let i = 1; i <= steps; i++) {
      await mouse("mouseMoved", [a[0] + (dx * i) / steps, a[1] + (dy * i) / steps], more);
      await page.sleep(12);
    }
    const end = [a[0] + dx, a[1] + dy];
    if (up) await mouse("mouseReleased", end, more);
    return end;
  };
  // (A machine that is busy may draw a flick out: a few tries at one.)
  const flick = async (by, want, more = {}) => {
    for (let i = 0; ; i++) {
      await page.touch([{ at: "#deck", from: [80, 20], by, ms: 120, steps: 8, ...more }]);
      const is = await text("going");
      await tidy();
      if (is === want || i === 5) return is;
    }
  };
  const still = { steps: 8, hold: 150 };

  out.push("-- a finger");
  await page.touch([{ at: "#deck", from: [80, 20], by: [-120, 0], steps: 12 }]);
  await heard("across, 120: it starts after 8, and counts from there");
  await page.touch([{ at: "#deck", from: [80, 20], by: [-100, 0], hold: 200 }]);
  await heard("the same, resting before it lifts");
  out.push(`how fast: to the left ${await flick([-120, 0], "fast back")}, to the right ${await flick([120, 0], "fast")}, after a rest ${await flick([-120, 0], "still", { hold: 250 })}, taken away ${await flick([-120, 0], "still", { end: "cancel" })}`);
  await page.touch([{ at: "#deck", from: [80, 20], by: [[-60, 0], [100, 0]], ms: 200 }]);
  await heard("there and back, and further");
  await page.touch([{ at: "#deck", from: [80, 20], by: [0, -120], ...still }]);
  await heard("up: the page scrolls", `document.getElementById("scroller").scrollTop > 60 ? "scrolled" : "not scrolled"`);
  await page.touch([{ at: "#comp", by: [0, -60] }]);
  await heard(`swipes="y", on a component, up: the page stays`, `"scrolled " + document.getElementById("scroller").scrollTop`);
  await page.touch([{ at: "#comp", by: [-60, 0] }]);
  await heard(`swipes="y", across`);
  await page.touch([{ at: "#left", by: [-60, 0] }]);
  await heard(`swipes="left", to the left`);
  await page.touch([{ at: "#left", by: [60, 0] }]);
  await heard(`swipes="left", to the right`);
  await page.touch([{ at: "#deck", from: [80, 20], by: [-5, 0] }]);
  await heard("five pixels are a press");

  out.push("-- presses inside");
  await page.touch([{ at: "#press" }]);
  await page.sleep(350);
  await heard("a tap on a button");
  await page.click("#press");
  await heard("a click on a button");
  await page.click("#link");
  await heard("a click on a link", `location.hash + " " + (history.replaceState(null, "", "#"), "")`);
  await page.click("#tick");
  await heard("a click on a checkbox");
  await drag("#press", 60, 0);
  await heard("a mouse from the button, let go off it");
  await drag("#press", 20, 0, { from: [-25, 0] });
  await heard("a mouse from the button, let go on it: no press");
  await page.click("#press");
  await heard("and the next click is one");
  await drag("#press", 20, 0, { from: [-25, 0] });
  await q(`document.getElementById("press").click()`);
  await heard("nor is a program's click dropped, right after");
  await drag("#press", 20, 0, { from: [-25, 0] });
  await q(`document.getElementById("press").focus()`);
  await page.key("Enter");
  await heard("nor the keyboard's", `(document.activeElement.blur(), "")`);
  await drag("#link", -60, 0);
  await heard("a mouse from a link: not followed, not carried off", `location.hash`);
  await drag("#picture", -60, 0);
  await heard("a mouse from a picture: not carried off");
  await drag("#deck", -120, 0, { from: [100, 30] });
  await heard("a mouse across words: none chosen", `"chosen: " + getSelection().toString().length`);
  await drag("#words", 0, 40);
  await heard("a mouse down over words is no swipe");
  await q(`getSelection().removeAllRanges()`);
  await drag("#field", 60, 0, { from: [-30, 0] });
  await heard("a mouse in a field");
  await page.touch([{ at: "#tick", by: [60, 0] }]);
  await heard("a finger from a checkbox");
  await drag("#deck", -120, 0, { from: [80, 20], more: { button: "right" } });
  await heard("the other button");
  await drag("#knob", 80, 0);
  await heard("from something that follows the pointer itself");
  await page.touch([{ at: "#knob", by: [80, 0] }]);
  await heard("the same, a finger");

  out.push("-- how it ends");
  await page.touch([{ at: "#deck", from: [80, 20], by: [-80, 0], end: "cancel" }]);
  await heard("the system takes the touch");
  await page.touch([{ at: "#deck", from: [80, 20], by: [-80, 0], ms: 200, hold: 100 }, { at: "#scroller", from: [0, 100], after: 120 }]);
  await heard("a second finger, elsewhere");
  await page.touch([{ at: "#both", from: [60, 10], by: [-60, 0], ms: 160, hold: 260 }, { at: "#both", from: [-80, 10], after: 200, by: [30, 0], ms: 100 }]);
  await heard("a second finger on one that pinches too");
  await page.touch([{ at: "#both", from: [60, 10], by: [-60, 0] }]);
  await heard("and one finger on it");
  await page.touch([{ at: "#inboth" }]);
  await page.sleep(350);
  await heard("a tap on a button in what pinches");
  await page.touch([{ at: "#doomed", from: [-20, 0], by: [42, 0], steps: 3 }]);
  await heard("the element goes as it is swiped");
  let at = await drag("#deck", -80, 0, { from: [80, 20], up: false });
  await q(`(()=>{Object.defineProperty(document,"visibilityState",{get:()=>"hidden",configurable:true});document.dispatchEvent(new Event("visibilitychange"));delete document.visibilityState})()`);
  for (const dx of [-5, -10]) await mouse("mouseMoved", [at[0] + dx, at[1]]);
  await mouse("mouseReleased", at);
  await heard("the page is hidden");
  at = await drag("#deck", -80, 0, { from: [80, 20], up: false });
  await q(`document.getElementById("deck").releasePointerCapture(1)`);
  for (const dx of [-5, -10]) await mouse("mouseMoved", [at[0] + dx, at[1]]);
  await mouse("mouseReleased", at);
  await heard("the capture is lost");
  await page.click("#press");
  await heard("a click after all that");

  out.push("-- what scrolls the same way inside");
  await page.touch([{ at: "#head", from: [40, 0], by: [0, 60] }]);
  await heard("a sheet, down from its head");
  await page.touch([{ at: "#headbutton" }]);
  await page.sleep(350);
  await heard("a tap on a button in its head");
  await page.touch([{ at: "#list", by: [0, 60] }]);
  await heard("down from the top of its list", `"scrolled " + document.getElementById("list").scrollTop`);
  await page.touch([{ at: "#list", by: [0, -60], ...still }]);
  await heard("up on its list: the list scrolls", `document.getElementById("list").scrollTop > 20`);
  await q(`document.getElementById("list").scrollTop = 120`);
  await page.sleep(100);
  await page.touch([{ at: "#list", by: [0, 50], ...still }]);
  await heard("down from further down its list: the list scrolls", `document.getElementById("list").scrollTop < 100`);
  await q(`document.getElementById("list").scrollTop = 9999`);
  await page.sleep(100);
  await page.touch([{ at: "#list", by: [0, -50], ...still }]);
  await heard(`up from its end (it is swiped "down")`);
  await page.touch([{ at: "#self", by: [0, 60] }]);
  await heard("what scrolls itself, down from its top");
  await page.touch([{ at: "#self", by: [0, -60], ...still }]);
  await heard("and up", `document.getElementById("self").scrollTop > 20`);
  await page.touch([{ at: "#wide", by: [-50, 0], ...still }]);
  await heard("to the left on what scrolls across", `document.getElementById("wide").scrollLeft > 20`);
  await page.touch([{ at: "#wide", by: [50, 0] }]);
  await heard("to the right, where it can go no further");
  await page.touch([{ at: "#rtl", by: [50, 0], ...still }]);
  await heard("from right to left: to the right, it scrolls", `document.getElementById("rtl").scrollLeft < -20`);
  await page.touch([{ at: "#rtl", by: [-50, 0] }]);
  await heard("and to the left it can go no further");
  await drag("#list", 0, 60);
  await heard("a mouse, down from the top of the sheet's list");

  out.push("-- one in the other");
  await page.touch([{ at: "#inner", by: [60, 0] }]);
  await heard("the inner one, the same way");
  await page.touch([{ at: "#upright", by: [60, 0] }]);
  await heard("the inner one goes the other way");
  await page.touch([{ at: "#upright", by: [0, 60] }]);
  await heard("and its own way");
  await drag("#inner", 60, 0);
  await heard("a mouse, the same way");
  await drag("#carried", 200, 0, { steps: 20 });
  await heard("something carried from inside (drag=)");
  await page.touch([{ at: "#carried", by: [60, 0] }]);
  await heard("a finger that swipes from it at once");

  out.push("-- swipes= worked out");
  const ways = [];
  for (let i = 0; i < 3; i++) {
    ways.push(`${await q(`document.getElementById("any").style.touchAction || "(unsaid)"`)}`);
    await page.touch([{ at: "#any", by: [50, 0] }]);
    await page.touch([{ at: "#any", by: [0, 50] }]);
    await page.click("#way");
  }
  await heard(`x, then y, then none (touch-action ${ways.join(", ")})`);
  out.push("touch-action the page says itself is left: " + (await q(`["marked", "both", "self", "list"].map((id) => { const n = document.getElementById(id); return id + " " + (n.style.touchAction || "-") + "/" + getComputedStyle(n).touchAction }).join(", ")`)));

  out.push("-- pixels");
  await drag("#half", 50, 0, { steps: 10 });
  await heard("at half the size, 50 of the window's, 8 of them to start");
  await drag("#twice", 40, 0, { steps: 4 });
  await heard("at twice the size (zoom), 40 of the window's");
  await drag("#fromright", -50, 0, { steps: 5 });
  await heard("read from the right: the left is less");
  await drag("#fromright", 50, 0, { steps: 5 });
  await heard("and the right more");

  out.push("-- caught as it slides");
  await page.click("#slideit");
  await page.sleep(1200);
  const where = () => q(`document.getElementById("slide").getBoundingClientRect().x - document.getElementById("track").getBoundingClientRect().x`);
  const [sx, sy] = await middle("#slide");
  await mouse("mousePressed", [sx + 20, sy]);
  await mouse("mouseMoved", [sx + 30, sy]);
  await page.sleep(30);
  const was = await where();
  await page.sleep(200);
  const now = await where();
  const caught = +(await text("caught"));
  out.push(`part of the way: ${caught > 20 && caught < 290}; it stands where it was caught: ${Math.abs(was - caught) < 1 && Math.abs(now - caught) < 1}`);
  await mouse("mouseMoved", [sx + 70, sy]);
  await page.sleep(30);
  out.push(`and goes with the pointer, 40 on: ${Math.round((await where()) - now)}`);
  await mouse("mouseReleased", [sx + 70, sy]);

  out.push("-- el.transform");
  await page.click("#measure");
  out.push("at rest, through translate, scale and transform, and of nothing: " + (await text("stripped")));
  await page.click("#go");
  await page.sleep(500);
  await page.click("#measure");
  const half = parseInt(await text("stripped"));
  out.push(`half way to 100% of 100 pixels: ${half > 30 && half < 80}`);
  await page.sleep(700);
  await page.click("#measure");
  out.push("there: " + (await text("stripped")));
  return out;
};
