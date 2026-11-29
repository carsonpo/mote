// tests/drags: every drag ends, with one up or one cancel, by each way it can be cut short.
//   mote build tests/drags/app.mote --out tests/out/drags --single
//   node tests/real.mjs tests/out/drags/index.html tests/drags.real.mjs
export default async (page) => {
  const out = [];
  await page.size(700, 620);
  await page.sleep(200);
  const q = (js) => page.eval(js);
  const heard = async (said) => {
    await page.sleep(40);
    out.push(`${said}: ${(await q(`document.getElementById("heard").textContent`)) || "(nothing)"}`);
    await q(`document.getElementById("clear").click(); document.getElementById("scroller").scrollTop = 0`);
    await page.sleep(40);
  };
  const middle = (sel) => q(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  const mouse = (type, [x, y], more = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1, ...more });
  const by = ([x, y], dx, dy = 0) => [x + dx, y + dy];
  const down = async (sel) => {
    const at = await middle(sel);
    await mouse("mousePressed", at);
    return at;
  };

  out.push("-- a drag as it should go");
  let at = await down("#pad");
  await mouse("mouseMoved", by(at, 20));
  await mouse("mouseMoved", by(at, 400));
  await mouse("mouseReleased", by(at, 400));
  await heard("a mouse, let go far away");
  await page.touch([{ at: "#pad", by: [30, 0] }]);
  await heard("a finger");
  await page.touch([{ at: "#pad", by: [30, 0], ms: 200 }, { at: "#pad", from: [-40, 0], after: 60, by: [0, 5], ms: 60 }]);
  await heard("two fingers, the second lifted first: each its own");
  await page.touch([{ at: "#comp", by: [30, 0] }]);
  await heard("on a component");

  out.push("-- cut short");
  await page.touch([{ at: "#pad", by: [30, 0], end: "cancel" }]);
  await heard("the system takes the touch");
  await page.touch([{ at: "#free", by: [0, -120], steps: 6, hold: 200 }]);
  await page.sleep(300);
  await heard("the browser takes it to scroll");
  at = await down("#pad");
  await mouse("mouseMoved", by(at, 20));
  await q(`document.getElementById("pad").releasePointerCapture(1)`);
  for (const dx of [25, 30, 35]) await mouse("mouseMoved", by(at, dx));
  await mouse("mouseReleased", by(at, 35));
  await heard("a mouse's capture lost, which then moves on and is let go");
  await page.touch([{ at: "#pad", by: [20, 0], end: "stay" }]);
  await q(`(()=>{const p=document.getElementById("pad");for(let i=0;i<60;i++)try{p.hasPointerCapture(i)&&p.releasePointerCapture(i)}catch{}})()`);
  await page.touch([]);
  await heard("a finger's capture lost");

  const hide = (how) => q(`(()=>{Object.defineProperty(document,"visibilityState",{get:()=>${JSON.stringify(how)},configurable:true});document.dispatchEvent(new Event("visibilitychange"))})()`);
  at = await down("#pad");
  await mouse("mouseMoved", by(at, 20));
  await hide("hidden");
  await hide("visible");
  for (const dx of [25, 30]) await mouse("mouseMoved", by(at, dx));
  await mouse("mouseReleased", by(at, 30));
  await heard("the page hidden and shown while a mouse drags, which then moves on and is let go");
  await page.touch([{ at: "#pad", by: [20, 0], end: "stay" }]);
  await q(`void dispatchEvent(new PageTransitionEvent("pagehide"))`);
  await page.touch([]);
  await heard("the page left while a finger drags");

  at = await down("#doomed");
  for (const dx of [-20, -10, 10, 30]) await mouse("mouseMoved", by(at, dx));
  await mouse("mouseReleased", by(at, 30));
  await heard("an element an `if` takes away at a move (a mouse)");
  await page.touch([{ at: "#doomed", from: [-30, 0], by: [36, 0], steps: 3 }]);
  await heard("the same, a finger");
  at = await down("#row-one");
  await mouse("mouseMoved", by(at, 20));
  await mouse("mouseMoved", by(at, 25));
  await mouse("mouseReleased", by(at, 25));
  await heard("a row of a `for` that goes (a mouse)");
  await page.touch([{ at: "#row-two", by: [15, 0], steps: 3 }]);
  await heard("the same, a finger");

  at = await down("#pad");
  await mouse("mouseMoved", by(at, 20));
  await mouse("mouseMoved", by(at, 24), { button: "none", buttons: 0 });
  await mouse("mouseMoved", by(at, 28), { button: "none", buttons: 0 });
  await heard("the up never came, and the mouse moves with no button held: that is a move, not a drag");
  await mouse("mouseReleased", by(at, 28));
  await q(`document.getElementById("clear").click()`);

  out.push("-- the pointer has gone when it is captured");
  await q(`void (Element.prototype.captureWas=Element.prototype.setPointerCapture,Element.prototype.setPointerCapture=function(){throw new DOMException("no such pointer","NotFoundError")})`);
  at = await down("#pad");
  await mouse("mouseMoved", by(at, 10));
  await mouse("mouseReleased", by(at, 10, 60));
  await heard("setPointerCapture throws: the press is heard, and an up outside");
  await q(`void (Element.prototype.setPointerCapture=Element.prototype.captureWas)`);

  out.push("-- what is as it was");
  at = await middle("#pad");
  await mouse("mouseMoved", at, { button: "none" });
  await heard("a mouse passing over");
  at = await middle("#clear");
  await mouse("mousePressed", at);
  const pad = await middle("#pad");
  await mouse("mouseMoved", pad);
  await mouse("mouseReleased", pad);
  await heard("a press from elsewhere, let go over it");
  at = await down("#pad");
  await mouse("mousePressed", at, { button: "right", buttons: 3 });
  await mouse("mouseMoved", by(at, 10));
  await mouse("mouseReleased", by(at, 10), { button: "right", buttons: 1 });
  await mouse("mouseReleased", by(at, 10));
  await heard("a second button while the first is down: one drag, until both are up");
  at = await down("#inner");
  await mouse("mouseMoved", by(at, 10));
  await mouse("mouseMoved", by(at, 10, 200));
  await mouse("mouseReleased", by(at, 10, 200));
  await heard("one in the other, let go far away: both hear all of it");
  at = await down("#plain");
  await mouse("mouseMoved", by(at, 10));
  await mouse("mouseReleased", by(at, 10));
  await mouse("mouseMoved", by(at, 20), { button: "none" });
  await heard("pointerdown= and pointermove= alone (a chart)");
  await page.touch([{ at: "#plain", by: [10, 0], end: "cancel" }]);
  await heard("the same, the touch taken away");

  out.push("-- pointercancel= with no pointermove=");
  at = await down("#still");
  await mouse("mouseMoved", by(at, 0, 200));
  await mouse("mouseReleased", by(at, 0, 200));
  await heard("a mouse let go elsewhere");
  await page.touch([{ at: "#still", by: [0, -120], steps: 6, hold: 200 }]);
  await heard("the browser takes the touch");
  return out;
};
