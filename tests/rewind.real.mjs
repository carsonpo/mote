// The rewind example: a little computer in two years and two sizes. Its
// programs are used, its windows dragged, the year flipped, the things that
// are hidden in it found, and then all of it again as a phone.
const text = (sel) => `document.querySelector('${sel}')?.textContent ?? "(nothing)"`;

// What was seen up to a failure is still worth having.
export default async (page) => {
  const out = [];
  try {
    await run(page, out);
  } catch (e) {
    out.push("threw: " + e.message.split("\n")[0]);
  }
  return out;
};

const run = async (page, out) => {
  await page.size(1280, 800);
  await page.sleep(400);
  await page.eval(`localStorage.clear(); HTMLAnchorElement.prototype.click = function () { window.saved = fetch(this.href).then(r => r.blob()); window.savedAs = this.download; }`);
  const launch = (name) => page.eval(`[...document.querySelectorAll('.app')].find(e=>e.textContent.trim()==${JSON.stringify(name)}).click()`);
  const win = (name) => `[...document.querySelectorAll('.window')].find(w=>w.querySelector('.title').textContent.trim()==${JSON.stringify(name)})`;
  const mouse = (type, x, y) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type == "mouseReleased" ? 0 : 1, clickCount: 1 });
  const say = async (cmd) => {
    // (Focused, not clicked: another window may be lying over it.)
    await page.eval(`document.querySelector('#cmd').focus()`);
    await page.type(cmd);
    await page.key("Enter");
    await page.sleep(80);
    return page.eval(`[...document.querySelectorAll('#term span')].map(e=>e.textContent).filter(t=>t!=">").at(-1)`);
  };

  // The desktop, then: programs open as windows, each with a button on the bar.
  for (const n of ["Terminal", "Calculator"]) { await launch(n); await page.sleep(100); }
  out.push("two programs opened: " + (await page.eval(`[...document.querySelectorAll('.task')].map(e=>e.textContent.trim()).join(", ")`)));

  // The calculator.
  for (const k of ["7", "×", "6", "="]) await page.eval(`[...document.querySelectorAll('.key')].find(e=>e.textContent==${JSON.stringify(k)}).click()`);
  out.push("7 × 6 = " + (await page.eval(text("#shown"))));

  // A window dragged by its title.
  const at = await page.eval(`(()=>{const r=${win("Terminal")}.querySelector('.title').getBoundingClientRect();return [r.x+120,r.y+12,${win("Terminal")}.offsetLeft,${win("Terminal")}.offsetTop]})()`);
  await mouse("mousePressed", at[0], at[1]);
  for (let i = 1; i <= 8; i++) await mouse("mouseMoved", at[0] + i * 25, at[1] + i * 10);
  await mouse("mouseReleased", at[0] + 200, at[1] + 80);
  await page.sleep(100);
  out.push("the terminal dragged 200 across and 80 down moved by: " + (await page.eval(`(${win("Terminal")}.offsetLeft-${at[2]})+", "+(${win("Terminal")}.offsetTop-${at[3]})`)));

  // The command line, and what it knows.
  out.push("help: " + (await say("help")));
  out.push("cat secrets.txt: " + (await say("cat secrets.txt")));
  out.push("sudo: " + (await say("sudo make me a sandwich")));
  await say("open mines");
  await page.sleep(150);
  out.push("open mines: " + (await page.eval(`[...document.querySelectorAll('.task')].map(e=>e.textContent.trim()).join(", ")`)));

  // Mines: every cell that is not a mine is dug, which wins; a flag first.
  await page.eval(`(()=>{const c=document.querySelectorAll('.cell');c[0].dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}))})()`);
  out.push("a flag planted: " + (await page.eval(text("#mines-left"))) + " left to find");
  await page.eval(`document.querySelectorAll('.cell')[0].dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}))`);
  // The test cannot see the mines, so it digs cell after cell until the game ends one way or the other.
  let face = "🙂";
  for (let i = 0; i < 81 && face == "🙂"; i++)
    face = await page.eval(`(()=>{const c=document.querySelectorAll('.cell')[${i}];c.textContent==""&&getComputedStyle(c).borderTopStyle=="outset"&&c.click();return document.querySelector('#face').textContent})()`);
  out.push("dug until the game ended: the face is no longer 🙂: " + (face != "🙂") + "; a press on it deals again: " + (await page.eval(`(()=>{document.querySelector('#face').click();return 1})()`)) + " " + (await page.eval(text("#face"))));

  // Paint: a dab, a fill, and a PNG from Mote's own encoder.
  await launch("Paint");
  await page.sleep(150);
  const cv = await page.eval(`(()=>{const r=document.querySelector('#canvas').getBoundingClientRect();return [r.x,r.y]})()`);
  await mouse("mousePressed", cv[0] + 6 + 12 * 5, cv[1] + 6 + 12 * 5);
  for (let x = 6; x <= 9; x++) await mouse("mouseMoved", cv[0] + 6 + 12 * x, cv[1] + 6 + 12 * 5);
  await mouse("mouseReleased", cv[0] + 6 + 12 * 9, cv[1] + 6 + 12 * 5);
  await page.sleep(100);
  out.push("a stroke from cell 5 to cell 9: " + (await page.eval(`[...document.querySelector('#canvas').children].filter(c=>c.style.background.includes("17, 17, 17")).length`)) + " cells inked");
  await page.eval(`[...document.querySelectorAll('button')].find(b=>b.textContent.trim()=="Save as PNG").click()`);
  await page.sleep(500);
  out.push("saved: " + (await page.eval(`(async()=>{const b=await createImageBitmap(await saved),c=new OffscreenCanvas(b.width,b.height),g=c.getContext("2d");g.drawImage(b,0,0);return savedAs+", "+b.width+" × "+b.height+", the stroke is in it: "+(g.getImageData(8*5+4,8*5+4,1,1).data[0]<40)+", the paper is white: "+(g.getImageData(4,4,1,1).data[0]>250)})()`)));

  // Now: the same windows, in glass.
  const corner = `getComputedStyle(${win("Paint")}).borderTopLeftRadius+" / "+getComputedStyle(${win("Paint")}).backdropFilter.includes("blur")`;
  const then = await page.eval(corner);
  await page.eval(`document.querySelector('#flip').click()`);
  await page.sleep(300);
  out.push("then, a window's corner and glass: " + then + "; now: " + (await page.eval(corner)) + "; a dock: " + (await page.eval(`document.querySelectorAll('.dock').length`)) + " programs");
  await page.eval(`document.querySelector('#flip').click()`);
  await page.sleep(200);

  // Things that are hidden.
  for (const k of ["ArrowUp", "ArrowUp", "ArrowDown", "ArrowDown", "ArrowLeft", "ArrowRight", "ArrowLeft", "ArrowRight", "b", "a"]) await page.eval(`document.querySelector('#screen').dispatchEvent(new KeyboardEvent('keydown',{key:${JSON.stringify(k)},bubbles:true}))`);
  await page.sleep(200);
  out.push("the keys from secrets.txt: \"" + (await page.eval(`document.querySelector('[role=status]')?.lastChild?.firstChild?.textContent ?? ""`)) + "\"");
  await say("crash");
  out.push("crash: " + (await page.eval(`document.querySelector('#crash')?.children[1]?.textContent ?? "(nothing)"`)));
  await page.eval(`document.querySelector('#crash').click()`);
  await page.sleep(100);
  await page.eval(`document.querySelector('#start').click()`);
  await page.sleep(150);
  await page.eval(`document.querySelector('#off').click()`);
  await page.sleep(100);
  out.push("start, Turn off: " + (await page.eval(text("#off-screen"))));
  await page.eval(`document.querySelector('#off-screen').click()`);

  // The phone, then: locked, a home screen, a program, home again. And now.
  await page.size(390, 780);
  await page.sleep(300);
  out.push("at 390 wide it is a phone: " + (await page.eval(`!!document.querySelector('#phone')`)) + ", locked: " + (await page.eval(`!!document.querySelector('#unlock')`)));
  await page.eval(`document.querySelector('#unlock').click()`);
  await page.sleep(150);
  out.push("unlocked: " + (await page.eval(`[...document.querySelectorAll('.app')].map(e=>e.textContent.trim()).join(" ")`)));
  await launch("Calculator");
  await page.sleep(150);
  out.push("a program fills it, still showing " + (await page.eval(text("#shown"))) + "; Home: " + (await page.eval(text("#home"))));
  await page.eval(`document.querySelector('#home').click()`);
  await page.eval(`document.querySelector('#flip').click()`);
  await page.sleep(300);
  out.push("now: glass icons " + (await page.eval(`[...document.querySelectorAll('.app > div')].filter(e=>getComputedStyle(e).backdropFilter.includes("blur")).length`)) + ", no lock: " + !(await page.eval(`!!document.querySelector('#unlock')`)));
  if (process.env.SHOT) await page.shot(process.env.SHOT);
};
