// tests/drawer: the kit's Drawer that stays on the page, by finger, mouse and keys, on a phone and
// turned on its side; and the modal one: drawn by its header, and closed and opened again at once.
//   mote build tests/drawer/app.mote --out tests/out/drawer --single
//   node tests/real.mjs tests/out/drawer/index.html tests/drawer.real.mjs
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const by = (id) => `document.getElementById(${JSON.stringify(id)})`;
  const text = (id) => q(`${by(id)}.textContent`);
  const rest = () => page.sleep(480);
  const press = async (id) => {
    await q(`${by(id)}.click()`);
    await rest();
  };
  const top = (id = "sheet") => q(`Math.round(${by(id)}.getBoundingClientRect().top)`);
  const handle = `document.querySelector("#sheet [aria-expanded]")`;
  // Where it is, what it says, and whether what it holds is there for the keyboard.
  const says = async (what) => out.push(`${what}: ${await text("says")}; ${await q("innerHeight")} - ${await top()} = ${(await q("innerHeight")) - (await top())}; ${await q(`${handle}.ariaExpanded`)}; list ${await q(`getComputedStyle(${by("list")}).visibility`)}`);
  const key = async (k) => {
    await page.key(k);
    await rest();
  };
  const middle = (sel) => q(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  const mouse = (type, [x, y], more = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1, ...more });
  const drag = async (sel, dx, dy, hold = 150) => {
    const a = await middle(sel);
    await mouse("mousePressed", a);
    for (let i = 1; i <= 8; i++) {
      await mouse("mouseMoved", [a[0] + (dx * i) / 8, a[1] + (dy * i) / 8]);
      await page.sleep(12);
    }
    await page.sleep(hold);
    await mouse("mouseReleased", [a[0] + dx, a[1] + dy]);
    await rest();
  };
  // (A machine that is busy may draw a flick out: a few tries at one.)
  const flick = async (sel, dy, want, again = "") => {
    let is = "";
    for (let i = 0; i < 6; i++) {
      await page.touch([{ at: sel, from: [-60, 0], by: [0, dy], ms: 80, steps: 6 }]);
      await rest();
      is = await text("says");
      if (is.endsWith(want) || !again) break;
      await press(again);
    }
    return is.endsWith(want) ? `yes, ${want}` : `no: ${is}`;
  };
  const focused = () => q(`(n=>n.dataset.part ?? (n.id.endsWith("-handle") ? "handle" : n.id.endsWith("-body") ? "its box" : n.id || n.tagName))(document.activeElement)`);
  const tabs = async (n, k = "Tab") => {
    const reached = [];
    for (let i = 0; i < n; i++) {
      await page.key(k);
      reached.push(await focused());
    }
    return reached.join(" ");
  };
  await page.size(390, 844);
  await page.sleep(500);

  out.push("-- at its peek");
  await says("as it opens");
  out.push(`a ${await q(`${by("sheet")}.tagName + " " + ${by("sheet")}.role + " " + ${by("sheet")}.ariaLabel`)}; its handle: ${await q(`${handle}.tagName + " " + ${handle}.ariaLabel`)}`);
  await page.click("#behind");
  out.push(`the page behind works: ${await text("note")}`);
  await q(`${by("behind")}.focus()`);
  out.push(`Tab from the page: ${await tabs(3)}`);
  await page.touch([{ at: "#add" }]);
  await rest();
  out.push(`a tap on the button in its header: ${await text("note")}, ${await text("says")}`);
  await page.touch([{ at: [100, 500], by: [0, -150], ms: 200, hold: 150 }]);
  out.push(`the page scrolls: ${(await q("scrollY")) > 80}`);
  await q(`scrollTo(0, document.documentElement.scrollHeight)`);
  await q(`scrollTo(0, 0)`);
  await page.sleep(100);

  out.push("-- opened and shut");
  await page.touch([{ at: "#head", from: [-60, 0] }]);
  await rest();
  await says("a tap on its header");
  out.push(`the keyboard: ${await focused()}; Tab: ${await tabs(3)}`);
  await page.touch([{ at: "#head", from: [-60, 0] }]);
  await rest();
  await says("and again");
  out.push(`the keyboard: ${await focused()}`);
  await q(`${handle}.focus()`);
  await key("Enter");
  await says("Enter on its handle");
  await key(" ");
  await says("Space");
  await press("open");
  await says("open = true");
  await press("snap2");
  await says("snap = 2");
  await press("close");
  await says("open = false");
  await press("both");
  await says("open = true and snap = 2");
  await press("close");
  await press("snap9");
  await says("snap = 9");
  await press("close");
  await press("away");
  await press("away");
  await says("taken away and put back");
  await page.click("#head");
  await rest();
  await says("a click on its header");
  await page.click("#add");
  out.push(`a click on the button in it: ${await text("note")}, ${await text("says")}`);
  await page.click("[data-part='Part 1']");
  out.push(`and on one in its list: ${await text("note")}, ${await text("says")}`);
  await press("close");

  out.push("-- a finger");
  await page.touch([{ at: "#head", from: [-60, 0], by: [0, -108], ms: 200, hold: 60, end: "stay" }]);
  out.push(`drawn up 108: ${780 - (await top())}, ${await text("says")}, its list in sight: ${await q(`getComputedStyle(${by("list")}).visibility`)}`);
  await page.touch([]);
  await rest();
  await says("let go: 60 are enough");
  await page.touch([{ at: "#head", from: [-60, 0], by: [0, 40], ms: 200, hold: 150 }]);
  await rest();
  await says("40 down: back where it was");
  await page.touch([{ at: "#head", from: [-60, 0], by: [0, -280], ms: 300, hold: 150 }]);
  await rest();
  await says("up 280");
  await page.touch([{ at: "#head", from: [-60, 0], by: [0, -80], ms: 200, hold: 60, end: "stay" }]);
  out.push(`no further up: ${await top()}`);
  await page.touch([]);
  await rest();
  await page.touch([{ at: "#head", from: [-60, 0], by: [0, 640], ms: 400, hold: 150 }]);
  await rest();
  await says("all the way down");
  out.push(`a flick up: ${await flick("#head", -50, "rest 1", "close")}`);
  out.push(`and on: ${await flick("#head", -50, "rest 2", "open")}`);
  await press("snap2");
  out.push(`down: ${await flick("#head", 50, "rest 1", "snap2")}`);
  await page.touch([{ at: "#head", from: [-60, 0], by: [0, 100], ms: 200, end: "cancel" }]);
  await rest();
  await says("the system takes the touch");
  await page.touch([{ at: "#add", by: [0, 250], ms: 250, hold: 150 }]);
  await rest();
  await says(`from the button in its header, down (${await text("note")})`);
  await q(`${by("close")}.click(); ${by("open")}.click()`);
  await rest();
  await page.touch([{ at: "#head", from: [-60, 0], by: [0, 60], ms: 80, hold: 60, end: "stay" }]);
  await q(`${by("away")}.click()`);
  await page.touch([]);
  await press("away");
  await press("close");
  out.push(`taken away under a finger, and put back: ${await text("says")}`);

  out.push("-- its list");
  await press("snap2");
  await page.touch([{ at: "#list", from: [0, 100], by: [0, -200], ms: 250, hold: 200 }]);
  await page.sleep(100);
  out.push(`up: it scrolls ${(await q(`${by("list")}.scrollTop`)) > 100}, the page not ${await q("scrollY")}, ${await text("says")}`);
  await page.touch([{ at: "#list", from: [0, -100], by: [0, 60], ms: 250, hold: 200 }]);
  await page.sleep(100);
  out.push(`down, further down it: it scrolls, ${await text("says")}`);
  await q(`${by("list")}.scrollTop = 0`);
  await page.sleep(100);
  await page.touch([{ at: "#list", from: [0, -100], by: [0, 480], ms: 350, hold: 200 }]);
  await rest();
  await says("down from its top");
  await press("open");
  out.push(`at the middle rest the list ends where the window does: ${await q(`Math.round(${by("list")}.getBoundingClientRect().bottom) === innerHeight`)}`);
  await press("close");

  out.push("-- a finger on it as it moves");
  // (Low down on it, at its side: what is there by the time the finger is down is its list, at its top.)
  const moving = async (id, how) => {
    await q(`${by(id)}.click()`);
    await page.sleep(80);
    return how();
  };
  let y = await moving("snap2", async () => {
    await page.touch([{ at: [8, 800], end: "stay" }]);
    const a = await top();
    await page.sleep(120);
    return [a, await top()];
  });
  out.push(`it stops: ${y[0] > 118 && y[0] < 780 && y[0] === y[1]}`);
  await page.touch([]);
  await page.sleep(700);
  out.push(`(a tap on its list: ${await text("says")})`);
  await press("close");
  y = await moving("snap2", async () => {
    await page.touch([{ at: [8, 800], by: [[0, 10], [0, 20]], ms: 60, steps: 4, hold: 100, end: "stay" }]);
    const a = await top();
    await page.sleep(120);
    return [a, await top()];
  });
  out.push(`drawn on from where it was: ${y[0] > 118 && y[0] < 800 && y[0] === y[1]}`);
  await page.touch([]);
  await rest();
  await press("close");

  out.push("-- Escape, and the keyboard");
  await press("open");
  await page.click("#first");
  await page.type("a");
  await key("Escape");
  await says("Escape in a field in it");
  out.push(`the keyboard: ${await focused()}`);
  await press("open");
  await page.click("#field");
  await key("Escape");
  out.push(`Escape in the page's own field: ${await text("note")}, ${await text("says")}`);
  await page.click("#more");
  await page.sleep(100);
  out.push(`a popover in it: ${await q(`${by("inpop")}.checkVisibility()`)}`);
  await key("Escape");
  out.push(`Escape shuts that: ${await q(`${by("inpop")}.checkVisibility()`)}, ${await text("says")}`);
  await key("Escape");
  out.push(`and the next one the sheet: ${await text("says")}, the keyboard: ${await focused()}`);
  await press("open");
  await q(`document.querySelector("[data-part='Part 2']").focus()`);
  await press("close");
  out.push(`shut by the page with the keyboard in its list: ${await focused()}`);
  await q(`${by("field")}.focus()`);
  await press("open");
  await press("close");
  out.push(`opened and shut by the page: the keyboard stays, ${await focused()}`);
  // A keyboard on the screen: what shows of the page is shorter.
  await press("snap2");
  const tall = await q(`${by("list")}.scrollHeight`);
  await q(`(()=>{const v=visualViewport;Object.defineProperty(v,"height",{get:()=>innerHeight-300,configurable:true});v.dispatchEvent(new Event("resize"))})()`);
  await page.sleep(80);
  out.push(`a keyboard of 300: the list is ${(await q(`${by("list")}.scrollHeight`)) - tall} longer, ${await text("says")}`);
  await q(`(()=>{delete visualViewport.height;visualViewport.dispatchEvent(new Event("resize"))})()`);
  await page.sleep(80);
  out.push(`and gone: ${(await q(`${by("list")}.scrollHeight`)) - tall}`);

  out.push("-- the window");
  await page.size(844, 390);
  await page.sleep(100);
  await says("turned on its side");
  await press("close");
  await says("at its peek");
  await page.size(390, 844);
  await page.sleep(100);
  await says("and back");
  await press("open");
  await page.touch([{ at: "#head", from: [-60, 0], by: [0, 60], ms: 80, hold: 60, end: "stay" }]);
  await page.size(844, 390);
  await page.sleep(80);
  await page.touch([]);
  await rest();
  await says("turned under a finger");
  await page.size(390, 844);
  await press("close");

  out.push("-- a mouse");
  await drag("#head", 0, -200);
  await says("by its header");
  await drag("#head", 0, 250);
  await says("and back");
  await press("snap2");
  await drag("#list", 0, 200);
  await says("not by its list");
  await press("close");
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await page.sleep(60);
  await q(`${by("open")}.click()`);
  await page.sleep(60);
  await says("with less motion, 60 ms on");
  await page.send("Emulation.setEmulatedMedia", { features: [] });
  await press("close");

  out.push("-- the modal one");
  const ends = async (what) => out.push(`${what}: ${await text("modalsays")}, ${await q(`${by("modal-box")}.open`)}`);
  await press("modal");
  await page.touch([{ at: "#modal-add" }]);
  await rest();
  out.push(`a tap on the button in its header: ${await text("note")}`);
  const t0 = await top("modal-box");
  await page.touch([{ at: "#modal-head", from: [-60, 0], by: [0, 48], ms: 150, hold: 60, end: "stay" }]);
  out.push(`by its header, 48: ${(await top("modal-box")) - t0}`);
  await page.touch([]);
  await rest();
  await ends("let go");
  await page.touch([{ at: "#modal-list", from: [0, 60], by: [0, -150], ms: 200, hold: 200 }]);
  await page.sleep(100);
  out.push(`its list scrolls: ${(await q(`${by("modal-list")}.scrollTop`)) > 60}`);
  await q(`${by("modal-list")}.scrollTop = 0`);
  await page.touch([{ at: "#modal-head", from: [-60, 0], by: [0, 120], ms: 200, hold: 100 }]);
  await page.sleep(700);
  await ends("by its header, 120");
  await press("modal");
  await page.touch([{ at: "#modal-list", from: [0, -60], by: [0, 150], ms: 200, hold: 100 }]);
  await page.sleep(700);
  await ends("by its list, from its top");
  await press("modal");
  await drag("#modal-list", 0, 200);
  await ends("a mouse in its list");
  await drag("#modal-head", 0, 200);
  await page.sleep(300);
  await ends("a mouse by its header");
  await q(`${by("modal")}.click()`);
  await page.sleep(110);
  await page.touch([{ at: [100, 760], by: [[0, -14], [0, 24]], ms: 60, steps: 4, hold: 80, end: "stay" }]);
  const a = await top("modal-box");
  await page.sleep(100);
  out.push(`drawn as it comes in, it does not jump: ${a === (await top("modal-box"))}`);
  await page.touch([]);
  await page.sleep(700);
  await press("unmodal");
  // Closed and opened again at once, each way it is closed: what it shows is what its flag says.
  const tick = `await Promise.resolve();await Promise.resolve();await Promise.resolve();`;
  const show = `${by("modal")}.click();${tick}`;
  const round = async (what, close, times = 20) => {
    let right = 0;
    for (let i = 0; i < times; i++) {
      await q(`(async()=>{const d=${by("modal-box")};if(!d.open){${show}}${close};${tick}${show}})()`);
      await page.sleep(60);
      if ((await q(`${by("modal-box")}.open`)) && (await text("modalsays")) === "modal true") right++;
    }
    await page.sleep(450);
    const r = await q(`Math.round(${by("modal-box")}.getBoundingClientRect().bottom)`);
    out.push(`${what}, and opened again at once: open ${right} of ${times}, and all the way in: ${r === (await q("innerHeight"))}`);
  };
  await round("its flag", `${by("modal-shut")}.click()`);
  await round("DrawerClose", `document.querySelector("#modal-box form button").click()`);
  await round("a press outside", `d.dispatchEvent(new MouseEvent("click",{bubbles:true}))`);
  await round("the dialog's own close", `d.close()`);
  let right = 0;
  for (let i = 0; i < 10; i++) {
    await page.key("Escape");
    await q(`(async()=>{${show}})()`);
    await page.sleep(60);
    if ((await q(`${by("modal-box")}.open`)) && (await text("modalsays")) === "modal true") right++;
  }
  await page.sleep(450);
  out.push(`Escape, and opened again at once: open ${right} of 10, and all the way in: ${(await q(`Math.round(${by("modal-box")}.getBoundingClientRect().bottom)`)) === 844}`);
  right = 0;
  for (let i = 0; i < 5; i++) {
    await page.touch([{ at: "#modal-head", from: [-60, 0], by: [0, 150], ms: 150, hold: 60 }]);
    await q(`(async()=>{${by("unmodal")}.click();${tick}${show}})()`);
    await page.sleep(500);
    const r = await q(`Math.round(${by("modal-box")}.getBoundingClientRect().bottom)`);
    if ((await q(`${by("modal-box")}.open`)) && (await text("modalsays")) === "modal true" && r === 844) right++;
  }
  out.push(`drawn shut, and as it goes shut and opened by the page: open ${right} of 5`);
  await press("unmodal");
  await ends("shut");
  return out;
};
