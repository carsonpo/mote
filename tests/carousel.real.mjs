// tests/carousel: the kit's Carousel, by finger, mouse and keys, on a phone and turned on its side.
//   mote build tests/carousel/app.mote --out tests/out/carousel --single
//   node tests/real.mjs tests/out/carousel/index.html tests/carousel.real.mjs
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)}).textContent`);
  const rest = () => page.sleep(480);
  const press = async (id) => {
    await q(`document.getElementById(${JSON.stringify(id)}).click()`);
    await rest();
  };
  const name = `(n)=>n.querySelector("[data-words]")?.dataset.words ?? n.textContent`;
  const slides = (id) => `[...document.querySelectorAll("#${id} [aria-roledescription=slide]")]`;
  // What is in front: the slides wholly in view, by where they are on the screen, whatever the index says.
  const front = (id = "car") => q(`(()=>{const s=document.querySelector("#${id} [aria-roledescription=slide]").parentElement.parentElement.getBoundingClientRect();
    return ${slides(id)}.filter(n=>{const r=n.getBoundingClientRect();return r.left>=s.left-1.5&&r.right<=s.right+1.5&&r.top>=s.top-1.5&&r.bottom<=s.bottom+1.5}).map(${name}).join(" ")})()`);
  // ... and those the keyboard can be brought to.
  const open = (id = "car") => q(`${slides(id)}.filter(n=>!n.inert).map(${name}).join(" ")`);
  const left = (n = 0) => q(`${slides("car")}[${n}].getBoundingClientRect().left`);
  const says = async (what, id = "car", at = "at") => out.push(`${what}: ${await text(at)}; in front ${await front(id)}; open ${await open(id)}`);
  const key = async (k) => {
    await page.key(k);
    await rest();
  };
  const middle = (sel) => q(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  const mouse = (type, [x, y], more = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1, ...more });
  const drag = async (sel, dx, dy) => {
    const a = await middle(sel);
    await mouse("mousePressed", a);
    for (let i = 1; i <= 8; i++) {
      await mouse("mouseMoved", [a[0] + (dx * i) / 8, a[1] + (dy * i) / 8]);
      await page.sleep(12);
    }
    await page.sleep(150);
    await mouse("mouseReleased", [a[0] + dx, a[1] + dy]);
    await rest();
  };
  // (A machine that is busy may draw a flick out: a few tries at one.)
  const flick = async (by, want, at = "#strip", said = "at") => {
    let is = "";
    for (let i = 0; i < 6; i++) {
      const was = await text(said);
      await page.touch([{ at, from: at === "#strip" ? [0, 45] : [0, 0], by, ms: 90, steps: 6 }]);
      await rest();
      is = await text(said);
      if (is !== was) break;
    }
    return is.startsWith(want) ? `yes, ${want}` : `no: ${is}`;
  };
  await page.size(390, 844);
  await page.sleep(300);

  out.push("-- read and set");
  await says("as it opens");
  await says("as the page said it opens, 75% each", "opened", "opened-at");
  await page.click("#set3");
  await page.sleep(120);
  const mid = await left(3);
  await rest();
  out.push(`set to 3, part way there after 120 ms: ${mid > (await left(3)) + 5}`);
  await says("set to 3");
  await press("set99");
  await says("set past the end");
  await press("setneg");
  await says("set before the start");
  await press("set3");
  await press("setnan");
  await says("set to nonsense");
  await press("next");
  await says("Next");
  await press("prev");
  await says("Previous");
  out.push(`Previous is disabled at the start: ${await q(`document.getElementById("prev").disabled`)}`);
  for (const id of ["round-back", "round-on", "round-on", "round-on", "round-on"]) {
    await press(id);
    await says(`with loop, ${id}`, "round", "round-at");
  }

  out.push("-- a finger");
  const at0 = await left();
  await page.touch([{ at: "#strip", from: [0, 45], by: [-100, 0], ms: 120, hold: 60, end: "stay" }]);
  out.push(`drawn 100: the strip has gone ${Math.round(at0 - (await left()))}, ${(await text("at")).slice(0, 7)}, progress ${await text("progress")}, still open: ${await open()}`);
  await page.touch([]);
  await rest();
  await says("let go before the middle");
  await page.touch([{ at: "#strip", from: [0, 45], by: [-200, 0], ms: 200, hold: 200 }]);
  out.push(`let go past the middle, at once: ${await text("at")}`);
  await rest();
  await says("and at rest");
  out.push(`a flick of 70: ${await flick([-70, 0], "index 2")}`);
  out.push(`a flick back: ${await flick([70, 0], "index 1")}`);
  await page.touch([{ at: "#strip", from: [0, 45], by: [[-200, 0], [150, 0]], ms: 250, hold: 200 }]);
  await rest();
  await says("there and nearly back");
  await page.touch([{ at: "#strip", from: [0, 45], by: [-160, 0], ms: 150, end: "cancel" }]);
  await rest();
  await says("the system takes the touch");
  await page.touch([{ at: "#strip", from: [0, 45], by: [-120, 0], ms: 200, hold: 250 }, { at: [200, 700], after: 300 }]);
  await rest();
  await says("a second finger comes down");
  await press("setneg");
  await page.touch([{ at: "#strip", from: [0, 45], by: [128, 0], ms: 120, hold: 60, end: "stay" }]);
  out.push(`past the start by 120 it gives way by a third: ${Math.round((await left()) - at0)}`);
  await page.touch([]);
  await rest();
  await says("and comes back");

  out.push("-- a finger on a strip that is gliding");
  // (Anywhere between the first and the fourth.)
  const between = (x) => x < at0 - 5 && x > at0 - 334 * 3 + 5;
  await q(`document.getElementById("set3").click()`);
  await page.sleep(90);
  await page.touch([{ at: "#strip", from: [0, 45], end: "stay" }]);
  const stopped = await left();
  await page.sleep(150);
  out.push(`it stops: ${between(stopped)}, and stays there: ${stopped === (await left())}`);
  await page.touch([]);
  await rest();
  await says("let go of, it goes on");
  await press("setneg");
  await q(`document.getElementById("set3").click()`);
  await page.sleep(90);
  await page.touch([{ at: "#strip", from: [0, 45], end: "stay" }]);
  const held = await left();
  await page.touch([]);
  await press("setneg");
  await q(`document.getElementById("set3").click()`);
  await page.sleep(90);
  await page.touch([{ at: "#strip", from: [0, 45], by: [[-8, 0], [-30, 0]], ms: 100, steps: 5, hold: 200, end: "stay" }]);
  const drawn = await left();
  await page.sleep(100);
  out.push(`drawn on from where it was: ${between(held) && between(drawn) && drawn === (await left())}`);
  await page.touch([]);
  await rest();
  await press("setneg");

  out.push("-- the other way, and a mouse");
  await page.touch([{ at: "#strip", from: [0, 45], by: [0, -150], ms: 200, hold: 150 }]);
  await page.sleep(150);
  out.push(`up and down is the page's: scrolled ${(await q("scrollY")) > 80}`);
  await says("nothing turned");
  await q(`scrollTo(0,0)`);
  await page.sleep(80);
  await drag("#strip", -220, 0);
  await says("a mouse");
  await drag("#strip", 220, 0);
  await says("and back");
  await drag("#strip", -60, 0);
  await says("a mouse, 60: enough");
  await drag("#strip", 220, 0);

  out.push("-- what is inside");
  await page.touch([{ at: "[data-press='0']" }]);
  await page.sleep(400);
  out.push(`a tap on a button: ${await text("note")}`);
  await press("next");
  await press("prev");
  await page.touch([{ at: "[data-press='0']", by: [-60, 0], ms: 150, hold: 150 }]);
  await rest();
  out.push(`drawn from a button, no press: ${await text("note")}`);
  await page.click(`[data-words='0'] a`);
  out.push(`a link: ${await q("location.hash")}`);
  await q(`history.replaceState(null, "", "#")`);
  await drag(`[data-words='0'] a`, -230, 0);
  out.push(`drawn from the link, not followed: "${await q("location.hash")}", ${await text("at")}`);
  await press("setneg");
  await page.click(`[data-words='0'] input`);
  await page.type("!");
  await drag(`[data-words='0'] input`, 60, 0);
  await page.key("ArrowRight");
  await key("Home");
  out.push(`a field keeps its drags and its keys: ${await text("note")}, ${await text("at")}`);
  await q(`document.getElementById("page").scrollIntoView({ block: "center" })`);
  await page.sleep(80);
  await page.touch([{ at: "#page [aria-roledescription=slide] > *", by: [-150, 0], ms: 150, hold: 100 }]);
  await rest();
  out.push(`what follows the finger itself keeps it: ${await text("note")}, ${await front("page")}`);

  await q(`scrollTo(0,0)`);
  await page.sleep(80);

  out.push("-- keys");
  await q(`document.getElementById("car").focus()`);
  for (const k of ["ArrowRight", "ArrowRight", "ArrowLeft", "End", "Home"]) {
    await key(k);
    await says(k);
  }
  await q(`document.querySelector("[data-press='0']").focus()`);
  await key("ArrowRight");
  await says("ArrowRight, from a button in a slide");
  out.push(`the keyboard is with the carousel: ${await q(`document.activeElement.id`)}`);
  const tabs = async (n) => {
    const reached = [];
    for (let i = 0; i < n; i++) {
      await page.key("Tab");
      reached.push(await q(`(n=>n.dataset.press ?? n.dataset.three ?? (n.id || n.tagName))(document.activeElement)`));
    }
    return reached.join(" ");
  };
  out.push(`Tab from there: ${await tabs(6)}`);
  await q(`document.getElementById("three").focus()`);
  out.push(`with three in view: ${await tabs(4)}`);
  await q(`document.getElementById("tall").focus()`);
  await key("ArrowDown");
  await says("ArrowDown in a vertical one", "tall", "tall-at");

  out.push("-- several in view, and up and down");
  await q(`document.getElementById("three").focus()`);
  await key("End");
  await says("1/3 of seven, the last screenful", "three", "three-at");
  await key("ArrowLeft");
  await says("the one before", "three", "three-at");
  await press("basis");
  await says("made 50%: the slide that led still in front", "three", "three-at");
  await press("basis");
  await says("made 1/3 again", "three", "three-at");
  await q(`scrollTo(0,0)`);
  await page.sleep(80);
  out.push(`a flick up on the vertical one: ${await flick([0, -60], "2 of 4", "#tall", "tall-at")}; the page has scrolled ${await q("scrollY")}`);
  await says("so", "tall", "tall-at");

  out.push("-- slides that come and go");
  await press("five");
  await press("set3");
  await says("at the fourth");
  await press("before");
  await says("one more before it");
  await press("after");
  await says("one more after it");
  await press("gonefirst");
  await says("the first taken away");
  await press("gone");
  await says("itself taken away: the next stands there");
  await press("append");
  await says("one added, and shown in the same go");
  await press("gone");
  await says("the last taken away, at the last");
  await press("reverse");
  await says("turned round: the same one in front");
  await press("goneall");
  out.push(`none: ${await text("at")}`);
  await press("five");
  await says("five again");
  await press("setneg");
  await press("set3");
  await q(`document.getElementById("before").click()`);
  await page.sleep(30);
  out.push(`nothing glides for that: ${await front()}`);
  await press("gonefirst");
  await page.touch([{ at: "#strip", from: [0, 45], by: [-60, 0], ms: 80, hold: 40, end: "stay" }]);
  const under = await left(3);
  await q(`document.getElementById("before").click()`);
  await page.sleep(60);
  out.push(`under a finger, the slide it is on stays there: ${Math.abs(under - (await left(4))) < 1.5}`);
  await page.touch([]);
  await rest();
  await says("and let go");
  await press("gonefirst");

  out.push("-- the window");
  await page.size(844, 390);
  await page.sleep(150);
  await says("turned on its side");
  await says("several", "three", "three-at");
  await page.size(390, 844);
  await page.sleep(150);
  await says("and back");
  await press("hide");
  await page.size(500, 844);
  await press("hide");
  await says("put away, the window changed, and shown again");
  await page.size(390, 844);
  await page.sleep(100);
  await q(`document.getElementById("setneg").click()`);
  await page.sleep(100);
  await page.size(844, 390);
  await rest();
  await says("turned on its side as it glides");
  await press("set3");
  await page.touch([{ at: "#strip", from: [0, 45], by: [-80, 0], ms: 80, hold: 40, end: "stay" }]);
  await page.size(390, 844);
  await page.sleep(100);
  await says("turned under a finger");
  await page.touch([]);
  await rest();
  await says("let go");

  out.push("-- right to left");
  await says("one that opened so", "heb", "heb-at");
  await press("rtl");
  await says("turned round where it stands");
  await page.touch([{ at: "#strip", from: [0, 45], by: [200, 0], ms: 200, hold: 200 }]);
  await rest();
  await says("a finger to the right goes on");
  await q(`document.getElementById("car").focus()`);
  await key("ArrowRight");
  await says("ArrowRight goes back");
  await key("ArrowLeft");
  await says("ArrowLeft goes on");
  await press("before");
  await says("one more before it");
  await press("gonefirst");
  out.push(`Next points to the left: ${await q(`getComputedStyle(document.getElementById("next")).rotate`)}, and stands there: ${await q(`document.getElementById("next").getBoundingClientRect().x < document.getElementById("strip").getBoundingClientRect().x`)}`);
  await press("rtl");
  await says("left to right again");

  out.push("-- a trackpad, and less motion");
  const [x, y] = await middle("#strip");
  const wheel = (deltaX, deltaY) => page.send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX, deltaY });
  await press("setneg");
  for (let i = 0; i < 12; i++) await wheel(30 - i * 2, 0);
  await rest();
  await says("two fingers along it: one turn, however long it runs on");
  await wheel(-60, 0);
  await rest();
  await says("and back");
  await wheel(0, 120);
  await rest();
  out.push(`up and down is the page's: scrolled ${(await q("scrollY")) > 60}`);
  await q(`scrollTo(0,0)`);
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await page.sleep(60);
  await q(`document.getElementById("set3").click()`);
  await page.sleep(60);
  await says("set to 3 with less motion, 60 ms on");
  return out;
};
