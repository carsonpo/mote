// The `editor` element (examples/kit/editor.mote), driven with real keys: what
// the text is after each thing a programmer does in an editor.
//
//   mote dev examples/kit/editor.mote --port 5003 &
//   node tests/real.mjs http://localhost:5003/ tests/kit_editor.real.mjs
//
// SHOTS=<dir> also saves pictures (light, dark, phone, the find bar).
export default async (page) => {
  const out = [];
  const say = (what, ok, more = "") => out.push(`${what}: ${ok}${more ? " " + more : ""}`);
  await page.size(1200, 900);
  const wait = async (js, tries = 80) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  const ta = (id) => `document.querySelector('#${id} textarea')`;
  const val = (id) => page.eval(`${ta(id)}.value`);
  const sel = (id) => page.eval(`[${ta(id)}.selectionStart,${ta(id)}.selectionEnd]`);
  const frame = () => page.eval(`new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(1))))`);
  await wait(`${ta("big")} && ${ta("big")}.value.length > 100000`);

  const mac = await page.eval(`/Mac|iP(hone|ad|od)/.test(navigator.platform)`);
  const MOD = mac ? 4 : 2;
  // A key with modifiers (1 alt, 2 ctrl, 4 meta, 8 shift); `commands` are the
  // browser's own editing commands that the keys stand for (undo, selectAll).
  const key = async (key, code, vk, modifiers = 0, commands) => {
    const p = { key, code, windowsVirtualKeyCode: vk, modifiers, ...(commands ? { commands } : {}) };
    await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...p });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: vk, modifiers });
    await page.sleep(30);
  };
  const undo = () => key("z", "KeyZ", 90, MOD, ["undo"]);
  const redo = () => (mac ? key("z", "KeyZ", 90, MOD | 8, ["redo"]) : key("y", "KeyY", 89, MOD, ["redo"]));
  const all = () => key("a", "KeyA", 65, MOD, ["selectAll"]);
  const focus = async (id) => {
    await page.eval(`${ta(id)}.scrollIntoView({block:"center"})`);
    await page.click(`#${id} textarea`);
  };
  const shots = process.env.SHOTS;

  // Typing, with pairs closed and typed over.
  await focus("empty");
  await page.type("function f() {");
  say("typing `function f() {` closes ( and {, and ) is typed over", JSON.stringify(await val("empty")), "caret " + (await sel("empty"))[0]);
  await page.key("Enter");
  say("Enter between { and } opens three lines", JSON.stringify(await val("empty")), "caret " + (await sel("empty"))[0]);
  await page.type('return [1, "a"];');
  const body = 'function f() {\n  return [1, "a"];\n}';
  say("brackets and quotes typed in full leave no doubles", (await val("empty")) === body, JSON.stringify(await val("empty")));
  say("  written back into page state", await page.eval(`document.querySelector('#empty-stat').textContent`));

  // Pairs go together; indentation goes a level at a time.
  await page.type("(");
  const paired = await val("empty");
  await page.key("Backspace");
  say("( makes (), Backspace takes both", paired.includes(";()") && (await val("empty")) === body);
  await page.key("Enter");
  const kept = await val("empty");
  await page.key("Backspace");
  say("Enter keeps the indent, Backspace there removes one level", JSON.stringify(kept.split("\n")[2]) + " then " + JSON.stringify((await val("empty")).split("\n")[2]));
  await page.key("Backspace");
  say("  and the next Backspace joins the lines", (await val("empty")) === body);

  // Tab and Shift+Tab on several lines; comments; undo and redo through them.
  await all();
  await page.key("Tab");
  const in1 = await val("empty");
  say("Tab on a selection of lines indents each", JSON.stringify(in1));
  await key("Tab", "Tab", 9, 8);
  say("Shift+Tab takes it back", (await val("empty")) === body, "selection " + (await sel("empty")).join("-"));
  await key("/", "Slash", 191, MOD);
  const com = await val("empty");
  say("Cmd/Ctrl+/ comments the lines", JSON.stringify(com));
  await undo();
  const u1 = await val("empty");
  await undo();
  const u2 = await val("empty");
  await undo();
  const u3 = await val("empty");
  say("undo three times: uncommented, indented, as typed", [u1 === body, u2 === in1, u3 === body].join(" "));
  await redo();
  const r1 = await val("empty");
  await redo();
  await redo();
  say("redo three times: indented, then commented again", [r1 === in1, (await val("empty")) === com].join(" "));
  await all();
  await key("/", "Slash", 191, MOD);
  say("Cmd/Ctrl+/ again uncomments", (await val("empty")) === body);
  for (let i = 0; i < 40; i++) await undo();
  say("undo all the way: empty again", JSON.stringify(await val("empty")));
  for (let i = 0; i < 40; i++) await redo();
  say("redo all the way", (await val("empty")) === body);

  // A bracket typed over a selection wraps it.
  await page.eval(`${ta("empty")}.setSelectionRange(25,26)`);
  await page.type("(");
  say("( over a selection wraps it", JSON.stringify((await val("empty")).split("\n")[1]), "selected " + JSON.stringify(await page.eval(`(()=>{const t=${ta("empty")};return t.value.slice(t.selectionStart,t.selectionEnd)})()`)));
  await undo();

  // The bracket at the caret and its partner are marked.
  await page.eval(`${ta("empty")}.setSelectionRange(14,14)`);
  await frame();
  say("brackets marked at the caret", await page.eval(`[...document.querySelectorAll('#empty .hk-ed-k mark.b')].map(m=>m.textContent).join("")`));

  // Escape, then Tab, leaves.
  await key("Escape", "Escape", 27);
  await page.key("Tab");
  say("Escape then Tab leaves the editor", await page.eval(`document.activeElement !== ${ta("empty")}`), "text unchanged " + ((await val("empty")) === body));

  // Python: a line ending in a colon.
  await focus("py");
  await page.eval(`(()=>{const t=${ta("py")},i=t.value.indexOf("radius):")+8;t.setSelectionRange(i,i)})()`);
  await page.key("Enter");
  await page.type("pass");
  say("python: Enter after a colon indents (tab=4)", JSON.stringify((await val("py")).split("\n").slice(3, 5)));
  await key("/", "Slash", 191, MOD);
  say("  and its comment is #", JSON.stringify((await val("py")).split("\n")[4]));

  // change: once, when the editor is left.
  await focus("main");
  await page.type("x");
  await page.type("y");
  const before = await page.eval(`document.querySelector('#main-stat').textContent`);
  await page.click("#main-stat");
  await page.sleep(60);
  say("input writes back on each key, change comes on leaving", before + " -> " + (await page.eval(`document.querySelector('#main-stat').textContent`)));

  // A value from outside: taken, not echoed.
  await page.eval(`window.__in=0;document.querySelector('#main').addEventListener('input',()=>__in++)`);
  await page.click("#outside");
  await page.sleep(80);
  say("a value set by the page is taken", JSON.stringify(await val("main")), "inputs raised " + (await page.eval(`__in`)));

  // Readonly.
  await focus("ro");
  const fixed = await val("ro");
  await page.type("x(");
  await page.key("Enter");
  await page.key("Backspace");
  await key("/", "Slash", 191, MOD);
  await page.key("Tab");
  say("readonly refuses typing, Enter, Backspace, comments, Tab", (await val("ro")) === fixed, "Tab moved on " + (await page.eval(`document.activeElement !== ${ta("ro")}`)));
  await page.eval(`document.querySelector("#locked").click()`);
  await focus("main");
  const held = await val("main");
  await page.type("zzz");
  say("readonly turned on by the page holds", (await val("main")) === held);
  await page.eval(`document.querySelector("#locked").click()`);

  // The long file: only what is in view is in the page.
  await focus("big");
  const lh = await page.eval(`parseFloat(getComputedStyle(${ta("big")}).lineHeight)`);
  say("5,000 lines", await page.eval(`${ta("big")}.value.split("\\n").length`), "highlighted line elements " + (await page.eval(`document.querySelector('#big .hk-ed-c').children.length`)) + ", gutter numbers " + (await page.eval(`document.querySelector('#big .hk-ed-g').firstChild.children.length`)));

  // Line 4,000: a real key there makes the browser bring its own caret into
  // view; the gutter's 4000 must then be level with where the browser itself
  // has that line (a real click at that height lands in it).
  await page.eval(`(()=>{const t=${ta("big")};let i=0;for(let k=0;k<3999;k++)i=t.value.indexOf("\\n",i)+1;t.setSelectionRange(i,i)})()`);
  await page.type("q");
  await frame();
  const g = await page.eval(`(()=>{const e=document.querySelector('#big'),n=[...e.querySelectorAll('.hk-ed-g i')].find(i=>i.textContent==="4000");if(!n)return null;const r=n.getBoundingClientRect(),b=e.querySelector('.hk-ed-band').getBoundingClientRect(),l=[...e.querySelectorAll('.hk-ed-c>div')].find(d=>d.textContent.startsWith("q")).getBoundingClientRect(),m=e.querySelector('.hk-ed-m').getBoundingClientRect();return {top:r.top,mid:r.top+r.height/2,on:n.className,band:b.top,line:l.top,x:m.left+60,inside:r.top>=m.top&&r.bottom<=m.bottom}})()`);
  if (!g) say("line 4000 is in view after typing there", false);
  else {
    say("line 4000 in view after typing there, its number lit", g.inside + " " + g.on);
    say("  number, current-line band and highlighted line level (px apart)", Math.abs(g.top - g.band) + " " + Math.abs(g.top - g.line));
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: g.x, y: g.mid, button: "left", clickCount: 1 });
    await page.sleep(40);
    say("  a click at the number's height lands in the textarea's line", await page.eval(`${ta("big")}.value.slice(0,${ta("big")}.selectionStart).split("\\n").length`));
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: g.x, y: g.mid - 3 * lh, button: "left", clickCount: 1 });
    await page.sleep(40);
    say("  and three rows up, in line", await page.eval(`${ta("big")}.value.slice(0,${ta("big")}.selectionStart).split("\\n").length`));
  }

  // Typing there: how long a key takes to handle (the key and input events,
  // then the frame's drawing and layout).
  await page.eval(`(()=>{const t=${ta("big")};let i=0;for(let k=0;k<3999;k++)i=t.value.indexOf("\\n",i)+1;t.setSelectionRange(i+1,i+1);
    window.__lat=[];let t0=0,r0=0;
    addEventListener("keydown",()=>{t0=performance.now();requestAnimationFrame(()=>{r0=performance.now()})},true);
    document.querySelector('#big').addEventListener("input",()=>queueMicrotask(()=>{const s=performance.now()-t0;requestAnimationFrame(()=>{t.offsetHeight;__lat.push(s+performance.now()-r0)})}))})()`);
  for (const ch of "wertyuiopasdfghjklzxcvbnmqwerty") {
    await page.type(ch);
    await frame();
  }
  const lat = await page.eval(`__lat`);
  const avg = lat.reduce((a, b) => a + b, 0) / (lat.length || 1);
  if (process.env.LAT) console.error("latency ms: avg " + avg.toFixed(2) + " max " + Math.max(...lat).toFixed(2) + " n " + lat.length);
  say("typing at line 4000 of 5,000: a key handled in under 16 ms on average", lat.length > 20 && avg < 16);
  say("  the text took the keys", (await val("big")).split("\n")[3999].startsWith("qwertyuiop"));

  // Find.
  await key("f", "KeyF", 70, MOD);
  await page.type("clamp");
  await frame();
  const count = () => page.eval(`document.querySelector('#big .hk-ed-f span').textContent`);
  const first = await count();
  await page.key("Enter");
  const second = await count();
  await key("Enter", "Enter", 13, 8);
  say("find `clamp`", first, "Enter " + second + ", Shift+Enter " + (await count()));
  await frame();
  say("  matches marked in view", await page.eval(`document.querySelectorAll('#big .hk-ed-k mark.f, #big .hk-ed-k mark.fc').length > 3`), "the current one: " + (await page.eval(`document.querySelector('#big .hk-ed-k mark.fc')?.textContent`)));
  if (shots) await page.shot(shots + "/find.png");
  await page.eval(`document.querySelector('#big .hk-ed-f button[aria-label="Match case"]').click()`);
  const same = await count();
  await page.eval(`(()=>{const i=document.querySelector('#big .hk-ed-f input');i.value="CLAMP";i.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  const none = await count();
  await page.eval(`document.querySelector('#big .hk-ed-f button[aria-label="Match case"]').click()`);
  say("  case: on " + JSON.stringify(same) + ", CLAMP " + JSON.stringify(none) + ", off", await count());
  await key("Escape", "Escape", 27);
  say("  Escape closes it, the match selected in the editor", await page.eval(`(()=>{const t=${ta("big")};return document.querySelector('#big .hk-ed-f').hidden+" "+(document.activeElement===t)+" "+t.value.slice(t.selectionStart,t.selectionEnd)})()`));

  // Replace, as one step.
  await key("f", "KeyF", 70, MOD);
  await page.eval(`(()=>{const e=document.querySelector('#big');const i=e.querySelector('.hk-ed-f input');i.value="limit";i.dispatchEvent(new Event("input",{bubbles:true}));e.querySelector('.hk-ed-f button.rp').click();e.querySelectorAll('.hk-ed-f input')[1].value="cap";e.querySelector('.hk-ed-f button[aria-label="Replace all matches"]').click()})()`);
  await page.sleep(100);
  const capped = await page.eval(`[(${ta("big")}.value.match(/limit/g)||[]).length,(${ta("big")}.value.match(/\\bcap\\b/g)||[]).length]`);
  await key("Escape", "Escape", 27);
  await undo();
  say("replace all `limit` with `cap`", capped.join(" left, ") + " made", "one undo brings back " + (await page.eval(`(${ta("big")}.value.match(/limit/g)||[]).length`)));

  // A value from outside keeps the place.
  await page.eval(`${ta("big")}.scrollTop=30000`);
  await frame();
  await page.eval(`window.__in=0;document.querySelector('#big').addEventListener('input',()=>__in++);document.querySelector('#big-add').click()`);
  await page.sleep(150);
  say("a value from outside keeps the scroll position", await page.eval(`${ta("big")}.scrollTop`), "last line " + JSON.stringify((await val("big")).split("\n").pop()) + ", inputs raised " + (await page.eval(`__in`)) + ", " + (await page.eval(`document.querySelector('#big-stat').textContent`)));

  // Soft wrap: numbers beside the first row of their line.
  await focus("md");
  const w = await page.eval(`(()=>{const e=document.querySelector('#md'),n=[...e.querySelectorAll('.hk-ed-g i')].find(i=>i.textContent==="5"),r=n.getBoundingClientRect(),m=e.querySelector('.hk-ed-m').getBoundingClientRect();return {y:r.top+r.height/2,x:m.left+40}})()`);
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: w.x, y: w.y, button: "left", clickCount: 1 });
  await page.sleep(40);
  const at5 = await page.eval(`${ta("md")}.value.slice(0,${ta("md")}.selectionStart).split("\\n").length`);
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: w.x, y: w.y - 2.5 * lh, button: "left", clickCount: 1 });
  await page.sleep(40);
  say("wrapped: a click beside number 5 is in line", at5, "and two rows up is still in the wrapped line " + (await page.eval(`${ta("md")}.value.slice(0,${ta("md")}.selectionStart).split("\\n").length`)));
  await page.eval(`document.querySelector("#wrapped").click()`);
  await page.eval(`document.querySelector("#numbered").click()`);
  await frame();
  say("wrap and line numbers follow the page", await page.eval(`(()=>{const e=document.querySelector('#main');return e.classList.contains('hk-ed-w')+" "+getComputedStyle(e.querySelector('.hk-ed-g')).display})()`));
  await page.eval(`document.querySelector("#wrapped").click()`);
  await page.eval(`document.querySelector("#numbered").click()`);

  if (shots) {
    await page.eval(`scrollTo(0,0)`);
    await page.size(1200, 1400);
    await page.sleep(300);
    await page.shot(shots + "/light.png");
    await page.eval(`document.querySelector('#scheme').click()`);
    await page.sleep(300);
    await page.shot(shots + "/dark.png");
    await page.size(390, 2000);
    await page.sleep(400);
    await page.shot(shots + "/phone.png");
  }
  return out;
};
