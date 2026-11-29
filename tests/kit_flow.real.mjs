// The `flow` element and the kit's workflow components (examples/kit/flow.mote),
// driven with real pointer events.
//
//   mote dev examples/kit/flow.mote --port 5009 &
//   node tests/real.mjs http://localhost:5009/ tests/kit_flow.real.mjs
//
// SHOTS=<dir> also saves pictures there (light, dark, phone).
export default async (page) => {
  const out = [];
  const shots = process.env.SHOTS;
  await page.size(1280, 900);
  await page.reload();
  const wait = async (js, tries = 80) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  const mouse = (type, x, y, o = {}) =>
    page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...o });
  const move = (x, y, o = {}) => mouse("mouseMoved", x, y, { button: "none", buttons: 0, ...o });
  const drag = async (x0, y0, x1, y1, o = {}, steps = 8) => {
    await move(x0, y0, o);
    await mouse("mousePressed", x0, y0, o);
    for (let i = 1; i <= steps; i++) await mouse("mouseMoved", x0 + ((x1 - x0) * i) / steps, y0 + ((y1 - y0) * i) / steps, o);
    await mouse("mouseReleased", x1, y1, o);
    await page.sleep(80);
  };
  const click = async (x, y, o = {}) => {
    await move(x, y, o);
    await mouse("mousePressed", x, y, o);
    await mouse("mouseReleased", x, y, o);
    await page.sleep(60);
  };
  const wheel = async (x, y, dx, dy, o = {}) => {
    await mouse("mouseWheel", x, y, { button: "none", buttons: 0, deltaX: dx, deltaY: dy, ...o });
    await page.sleep(60);
  };
  const key = async (name, code, o = {}) => {
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: name, code: name, windowsVirtualKeyCode: code, ...o });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: name, code: name, windowsVirtualKeyCode: code, ...o });
    await page.sleep(60);
  };
  const SHIFT = 8, CTRL = 2;
  // A rectangle on the screen: [left, top, width, height].
  const box = (sel) => page.eval(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.left,r.top,r.width,r.height]})()`);
  const centre = async (sel) => { const b = await box(sel); return [b[0] + b[2] / 2, b[1] + b[3] / 2]; };
  // Where a node is held: its title, clear of buttons and handles.
  const grip = async (id) => { const b = await box("#" + id); return [b[0] + b[2] * 0.3, b[1] + Math.min(18, b[3] / 2)]; };
  const text = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)}).textContent`);
  const view = async () => { const m = (await text("#view")).match(/x (\S+) · y (\S+) · zoom (\S+)/); return { x: +m[1], y: +m[2], zoom: +m[3] }; };
  const events = () => page.eval(`window.__ev.splice(0).map(e=>JSON.parse(e))`);
  const edgeD = (id) => page.eval(`[...document.querySelector('#canvas').shadowRoot.querySelectorAll('g')].find(g=>g.__k==${JSON.stringify(id)}).querySelector('.l').getAttribute('d')`);
  // An edge's two ends, and a point part of the way along it, on the screen.
  const edgeAt = (flow, id, part) => page.eval(`(()=>{const p=[...document.querySelector('${flow}').shadowRoot.querySelectorAll('g')].find(g=>g.__k==${JSON.stringify(id)}).querySelector('.l'),m=p.getScreenCTM(),n=p.getTotalLength(),q=p.getPointAtLength(n*${part});return [q.x*m.a+m.e,q.y*m.d+m.f]})()`);
  const inside = () => page.eval(`(()=>{const c=document.querySelector('#canvas'),r=c.getBoundingClientRect();return [...c.children].filter(e=>e.slot=="n").every(e=>{const b=e.getBoundingClientRect();return b.left>=r.left&&b.right<=r.right&&b.top>=r.top&&b.bottom<=r.bottom})})()`);
  const near = (a, b, by = 1) => Math.abs(a[0] - b[0]) <= by && Math.abs(a[1] - b[1]) <= by;

  try {
  await wait(`document.querySelector('#canvas')?.shadowRoot && document.querySelector('#view').textContent != "x 0 · y 0 · zoom 1"`);
  await page.eval(`(()=>{window.__ev=[];const c=document.querySelector('#canvas');c.addEventListener('change',e=>{e.target===c&&window.__ev.push(c.value)})})()`);
  await page.sleep(250);
  await events();
  const canvas = await box("#canvas");

  // Opening: nothing said where to look, so everything is in sight, and the page was told.
  let v = await view();
  out.push(`fit on open: every node inside the canvas ${await inside()}, view written back ${v.zoom < 1 && v.zoom >= 0.2}`);
  if (shots) await page.shot(shots + "/flow-light.png");

  // Drag a node: the page hears `move`, keeps the numbers, and the edge follows.
  let d0 = await edgeD("e1");
  let g = await grip("process");
  let b0 = await box("#process");
  await move(g[0], g[1]);
  await mouse("mousePressed", g[0], g[1]);
  for (let i = 1; i <= 6; i++) await mouse("mouseMoved", g[0] + 10 * i, g[1] + 5 * i);
  const mid = await box("#process");
  const dmid = await edgeD("e1");
  out.push(`while dragging: the node is under the pointer ${near([mid[0] - b0[0], mid[1] - b0[1]], [60, 30])}, its edge already moved ${dmid != d0}, the page not yet told ${(await text("#positions")).includes("420, 0")}`);
  await mouse("mouseReleased", g[0] + 60, g[1] + 30);
  await page.sleep(100);
  let ev = await events();
  let want = [Math.round(420 + 60 / v.zoom), Math.round(30 / v.zoom)];
  out.push(`drag a node: change ${ev.map((e) => e.type).join(",")} with ${JSON.stringify(ev.find((e) => e.type == "move")?.nodes)} (expected ${want}), the list shows ${(await text("#positions")).includes(want.join(", "))}, data-x is the page's ${await page.eval(`document.querySelector('#process').dataset.x`)}`);
  let b1 = await box("#process");
  out.push(`  it stays where it was let go: ${near([b1[0] - b0[0], b1[1] - b0[1]], [60, 30], 2)}; the edge into it ends elsewhere: ${(await edgeD("e1")) != d0}`);

  // Pan with the wheel, zoom with ctrl+wheel about the pointer.
  v = await view();
  await wheel(canvas[0] + 300, canvas[1] + 300, 40, 25);
  await page.sleep(80);
  let v2 = await view();
  out.push(`two-finger scroll pans: x ${r(v2.x - v.x)}, y ${r(v2.y - v.y)} written back, zoom unchanged ${v2.zoom == v.zoom}`);
  let before = await box("#decide");
  const px = before[0] + 20, py = before[1] + 20;
  await wheel(px, py, 0, -60, { modifiers: CTRL });
  await page.sleep(80);
  let v3 = await view();
  let after = await box("#decide");
  // The point of the node that was under the pointer is still under it.
  const k = after[2] / before[2];
  out.push(`ctrl+wheel zooms: zoom ${v2.zoom} -> ${v3.zoom > v2.zoom ? "larger" : "not larger"}, by ${r(k, 100)}x, about the pointer ${near([after[0] + 20 * k, after[1] + 20 * k], [px, py])}`);
  // After the zoom, an edge still ends on its handles' centres.
  const ends = async (flow, id, from, to) => {
    const a = await edgeAt(flow, id, 0), b = await edgeAt(flow, id, 1);
    const ha = await centre(`#${from} [data-handle=source]`), hb = await centre(`#${to} [data-handle=target]`);
    return [Math.hypot(a[0] - ha[0], a[1] - ha[1]), Math.hypot(b[0] - hb[0], b[1] - hb[1])];
  };
  let off = await ends("#canvas", "e2", "process", "decide");
  out.push(`after the zoom an edge's ends are on its handles' centres within a pixel: ${off.every((d) => d <= 1)}`);
  for (let i = 0; i < 12; i++) await wheel(px, py, 0, -200, { modifiers: CTRL });
  const top = (await view()).zoom;
  off = await ends("#canvas", "e2", "process", "decide");
  for (let i = 0; i < 30; i++) await wheel(px, py, 0, 200, { modifiers: CTRL });
  await page.sleep(250);
  out.push(`zoom is held between 0.2 and 2: ${top} and ${(await view()).zoom}; at 2 the ends are still on the centres: ${off.every((d) => d <= 1)}`);
  ev = await events();
  out.push(`the page also hears view: ${ev.some((e) => e.type == "view" && e.zoom == 0.2)}`);

  // Controls: fit view, zoom in, zoom out, lock.
  await page.click("#canvas [data-flow=fit]");
  await page.sleep(350);
  v = await view();
  out.push(`Controls, fit view: every node inside ${await inside()}`);
  await page.click("#canvas [data-flow=zoom-in]");
  await page.sleep(350);
  v2 = await view();
  await page.click("#canvas [data-flow=zoom-out]");
  await page.sleep(350);
  v3 = await view();
  out.push(`Controls, zoom in: x${r(v2.zoom / v.zoom, 100)}; zoom out: x${r(v3.zoom / v2.zoom, 100)}`);
  await page.click("#canvas [data-flow=lock]");
  await page.sleep(80);
  const lockIcons = () => page.eval(`[...document.querySelectorAll('#canvas [data-flow=lock] [data-flow-when]')].filter(e=>e.style.display!="none").map(e=>e.dataset.flowWhen).join()`);
  out.push(`Controls, lock: the page's state says ${(await text("#counts")).split(" · ")[2]}, the button shows ${await lockIcons()}, pressed ${await page.eval(`document.querySelector('#canvas [data-flow=lock]').getAttribute('aria-pressed')`)}`);
  await events();
  g = await grip("decide");
  b0 = await box("#decide");
  await drag(g[0], g[1], g[0] + 50, g[1] + 40);
  b1 = await box("#decide");
  ev = await events();
  out.push(`locked: a drag moves nothing ${near(b0, b1)}, no move is sent ${!ev.some((e) => e.type == "move")}`);
  const hs = await centre("#decide [data-handle=source]"), ht = await centre("#done [data-handle=target]");
  await drag(hs[0], hs[1], ht[0], ht[1]);
  ev = await events();
  out.push(`  and no connection: ${!ev.some((e) => e.type == "connect")}, edges ${(await text("#counts")).split(" · ")[1]}`);
  v = await view();
  await wheel(canvas[0] + 300, canvas[1] + 300, 10, 10);
  await page.sleep(80);
  v2 = await view();
  out.push(`  panning still works: ${r(v2.x - v.x)}, ${r(v2.y - v.y)}`);
  await page.click("#canvas [data-flow=lock]");
  await page.sleep(80);
  out.push(`  unlocked again: ${(await text("#counts")).split(" · ")[2]}, the button shows ${await lockIcons()}`);
  await page.click("#canvas [data-flow=fit]");
  await page.sleep(350);

  // Selection: a click, shift-click for more, and they move together.
  await events();
  g = await grip("start");
  await click(g[0], g[1]);
  out.push(`click selects: ${(await text("#picked")).trim()}; marked ${await page.eval(`document.querySelector('#start').hasAttribute('data-selected')`)}`);
  let g2 = await grip("process");
  await click(g2[0], g2[1], { modifiers: SHIFT });
  out.push(`shift-click adds: ${(await text("#picked")).trim()}`);
  v = await view();
  b0 = await box("#start");
  const p0 = await box("#process");
  await drag(g2[0], g2[1], g2[0] + 40, g2[1] + 40);
  ev = await events();
  const mv = ev.find((e) => e.type == "move");
  b1 = await box("#start");
  out.push(`the selected move together: ${mv?.nodes.map((n) => n.id).join(", ")}; start went ${near([b1[0] - b0[0], b1[1] - b0[1]], [40, 40], 2)}`);
  // Arrow keys nudge what is selected.
  const x0 = +(await page.eval(`document.querySelector('#start').dataset.x`));
  await key("ArrowRight", 39);
  await key("ArrowDown", 40, { modifiers: SHIFT });
  ev = await events();
  out.push(`arrow keys nudge: start x ${x0} -> ${await page.eval(`document.querySelector('#start').dataset.x`)}, shift by ten: y +${ev.filter((e) => e.type == "move").pop()?.nodes[0].y - mv.nodes.find((n) => n.id == "start").y}`);
  // A press on the background lets go of them; a drag there (Canvas) is a marquee.
  await click(canvas[0] + canvas[2] - 30, canvas[1] + 30);
  out.push(`a press on the background deselects: "${(await text("#picked")).replace("selected:", "").trim()}"`);
  const ok = await box("#ok"), bad = await box("#bad");
  await drag(ok[0] - 20, ok[1] - 20, bad[0] + bad[2] * 0.5, bad[1] + bad[3] * 0.5);
  out.push(`a marquee over two nodes: ${(await text("#picked")).trim()}`);
  await click(canvas[0] + canvas[2] - 30, canvas[1] + 30);

  // A toolbar shows beside its node while that is selected or hovered.
  const tb = (id) => page.eval(`(()=>{const t=document.querySelector('#canvas [data-toolbar-for=${id}]'),r=t.getBoundingClientRect(),n=document.querySelector('#${id}').getBoundingClientRect();return {open:t.hasAttribute('data-open'),shown:getComputedStyle(t).visibility,below:Math.round(r.top-n.bottom),mid:Math.abs((r.left+r.right)/2-(n.left+n.right)/2)<1}})()`);
  let t0 = await tb("decide");
  g = await grip("decide");
  await move(g[0], g[1]);
  await page.sleep(80);
  let t1 = await tb("decide");
  out.push(`Toolbar: hidden ${t0.shown == "hidden"}, on hover ${t1.shown}, ${t1.below}px under its node, centred ${t1.mid}`);
  // A press on a button inside a node is the button's, not a drag.
  await events();
  const bt = await centre("#decide button");
  b0 = await box("#decide");
  await drag(bt[0], bt[1], bt[0] + 30, bt[1] + 30);
  b1 = await box("#decide");
  out.push(`a press that starts on a button does not drag: ${near(b0, b1)}`);
  await move(canvas[0] + canvas[2] - 30, canvas[1] + 30);
  await click(canvas[0] + canvas[2] - 30, canvas[1] + 30);

  // Keyboard: a node takes focus; Enter selects it, Escape lets go.
  await page.eval(`document.querySelector('#ok').focus()`);
  await key("Enter", 13);
  const kb = (await text("#picked")).trim();
  await key("Escape", 27);
  out.push(`keyboard: Enter on a focused node: ${kb}; Escape: "${(await text("#picked")).replace("selected:", "").trim()}"`);
  // A node that changes size: its edges are routed again (the handle sits half way down).
  d0 = await edgeD("e3");
  await page.eval(`document.querySelector('#ok').style.paddingBottom="60px"`);
  await page.sleep(150);
  off = await ends("#canvas", "e3", "decide", "ok");
  out.push(`a node that grows: its edge is routed again ${d0 != (await edgeD("e3"))}, and ends on the handle ${off.every((d) => d <= 1)}`);
  await page.eval(`document.querySelector('#ok').style.paddingBottom=""`);
  await page.sleep(100);

  // Add a node, connect it: the live line, the snap, the page's new edge.
  await page.click("#add");
  await wait(`!!document.querySelector('#new1')`);
  await page.click("#canvas [data-flow=fit]");
  await page.sleep(400);
  await events();
  const src = await centre("#new1 [data-handle=source]"), dst = await centre("#bad [data-handle=target]");
  await move(src[0], src[1]);
  await mouse("mousePressed", src[0], src[1]);
  await mouse("mouseMoved", src[0] + 30, src[1] + 10);
  await mouse("mouseMoved", (src[0] + dst[0]) / 2, (src[1] + dst[1]) / 2 + 30);
  const line = () => page.eval(`(()=>{const s=document.querySelector('#canvas').shadowRoot,c=s.querySelector('.cc'),b=c.getBoundingClientRect();return {shown:getComputedStyle(s.querySelector('.cn')).display!="none",curve:s.querySelector('.cl').getAttribute('d').includes("C"),at:[b.left+b.width/2,b.top+b.height/2]}})()`);
  let l = await line();
  out.push(`Connection: a line from the handle ${l.shown && l.curve}, its circle at the pointer ${near(l.at, [(src[0] + dst[0]) / 2, (src[1] + dst[1]) / 2 + 30])}`);
  await mouse("mouseMoved", dst[0] - 9, dst[1] + 7);
  l = await line();
  out.push(`  near a target handle it snaps to its centre: ${near(l.at, dst)}`);
  await mouse("mouseReleased", dst[0] - 9, dst[1] + 7);
  await page.sleep(120);
  ev = await events();
  out.push(`  let go: ${JSON.stringify(ev.find((e) => e.type == "connect"))}; ${(await text("#counts")).split(" · ")[1]}; the line is gone ${!(await line()).shown}`);
  off = await page.eval(`(()=>{const g=[...document.querySelector('#canvas').shadowRoot.querySelectorAll('g')].pop(),p=g.querySelector('.l'),m=p.getScreenCTM(),a=p.getPointAtLength(0),b=p.getPointAtLength(p.getTotalLength());return [a.x*m.a+m.e,a.y*m.d+m.f,b.x*m.a+m.e,b.y*m.d+m.f]})()`);
  out.push(`  the new edge runs handle to handle: ${near([off[0], off[1]], src) && near([off[2], off[3]], dst)}`);
  // Let go over nothing: no edge.
  await drag(src[0], src[1], src[0] + 60, src[1] + 120);
  ev = await events();
  out.push(`  let go over nothing: ${ev.some((e) => e.type == "connect") ? "connected" : "no edge"}`);

  // An edge is selected by a press near it; Delete asks the page to remove.
  let ep = await edgeAt("#canvas", "e5", 0.3);
  await click(ep[0] + 3, ep[1] + 3);
  out.push(`a press near an edge selects it: ${(await text("#picked")).replace("selected:", "").trim()}`);
  await key("Delete", 46);
  ev = await events();
  out.push(`Delete: ${JSON.stringify(ev.find((e) => e.type == "remove"))}; ${(await text("#counts")).split(" · ")[1]}`);
  g = await grip("new1");
  await click(g[0], g[1]);
  await key("Backspace", 8);
  ev = await events();
  out.push(`Backspace on a node: ${JSON.stringify(ev.find((e) => e.type == "remove"))}; ${(await text("#counts")).split(" · ").slice(0, 2).join(", ")} (its edge went with it); selection now "${(await text("#picked")).replace("selected:", "").trim()}"`);
  out.push(`between events the element's value is empty JSON, so a field's own change inside is nothing: ${await page.eval(`document.querySelector('#canvas').value`)}`);

  if (shots) {
    g = await grip("decide");
    await click(g[0], g[1]);
    await page.shot(shots + "/flow-selected.png");
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
    await page.sleep(150);
    await page.shot(shots + "/flow-dark.png");
    await page.eval(`document.querySelector('#kinds').scrollIntoView({block:'center'})`);
    await page.sleep(150);
    const a2 = await centre("#a2");
    await move(a2[0], a2[1]);
    await page.sleep(100);
    await page.shot(shots + "/kinds-dark.png");
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
    await page.sleep(150);
    await page.shot(shots + "/kinds-light.png");
    await page.eval(`scrollTo(0,0)`);
    await click(canvas[0] + canvas[2] - 30, canvas[1] + 30);
  }

  // The other canvas: edge kinds, panels in the six corners, toolbars on four sides.
  await page.eval(`document.querySelector('#kinds').scrollIntoView({block:'center'})`);
  await page.sleep(150);
  out.push("edge kinds: " + (await page.eval(`[...document.querySelector('#kinds').shadowRoot.querySelectorAll('g')].map(g=>g.__k+" "+g.querySelector('.l').getAttribute('d').replace(/[^A-Z]/g,"")+(g.querySelector('.a')?" arrow":"")+(g.querySelector('.d')?" dot":"")+(g.classList.contains('da')?" dashed":"")).join(" · ")`)));
  out.push("  labels at the midpoints: " + (await page.eval(`(()=>{const s=document.querySelector('#kinds').shadowRoot;return [...s.querySelectorAll('.lb')].map((l,i)=>{const b=l.getBoundingClientRect();return l.textContent})})().join(", ")`)) + "; the first on its edge " + near(await page.eval(`(()=>{const b=document.querySelector('#kinds').shadowRoot.querySelector('.lb').getBoundingClientRect();return [b.left+b.width/2,b.top+b.height/2]})()`), await page.eval(`(()=>{const p=document.querySelector('#kinds').shadowRoot.querySelector('.l'),m=p.getScreenCTM(),q={x:0,y:0};const d=p.getAttribute('d').match(/-?[\\d.]+/g).map(Number);const x=(d[0]+3*d[2]+3*d[4]+d[6])/8,y=(d[1]+3*d[3]+3*d[5]+d[7])/8;return [x*m.a+m.e,y*m.d+m.f]})()`)));
  out.push("  the animated one's dot is on its path and moving: " + (await page.eval(`(async()=>{const g=[...document.querySelector('#kinds').shadowRoot.querySelectorAll('g')].find(g=>g.__k=="k5"),d=g.querySelector('.d'),p=g.querySelector('.l'),n=p.getTotalLength(),m=p.getScreenCTM();const at=()=>{const b=d.getBoundingClientRect();return [b.left+b.width/2,b.top+b.height/2]};const on=c=>{let best=1e9;for(let i=0;i<=400;i++){const q=p.getPointAtLength(n*i/400);best=Math.min(best,Math.hypot(q.x*m.a+m.e-c[0],q.y*m.d+m.f-c[1]))}return best};const a=at();await new Promise(r=>setTimeout(r,300));const b=at();return (on(a)<1.5&&on(b)<1.5)+" "+(Math.hypot(a[0]-b[0],a[1]-b[1])>5)+", 2s loop "+getComputedStyle(d).animationDuration})()`)));
  off = await ends("#kinds", "k1", "a1", "b1");
  out.push(`  ends on handle centres: ${off.every((d) => d <= 1)}`);
  out.push("Panel, the six words: " + (await page.eval(`(()=>{const c=document.querySelector('#kinds'),r=c.getBoundingClientRect();return [...c.querySelectorAll('[data-panel]')].map(p=>{const b=p.getBoundingClientRect(),h=b.left-r.left<40?"left":r.right-b.right<40?"right":Math.abs((b.left+b.right)/2-(r.left+r.right)/2)<2?"center":"?",v=b.top-r.top<40?"top":r.bottom-b.bottom<40?"bottom":"?";return (p.dataset.panel==v+"-"+h)}).join(" ")})()`)));
  const kv = () => page.eval(`document.querySelector('#kinds').shadowRoot.querySelector('.vp').style.transform`);
  const pb = await box("#kinds [data-panel=top-left]");
  let kv0 = await kv();
  await wheel((await box("#kinds"))[0] + 300, (await box("#kinds"))[1] + 200, 30, 0);
  const pb2 = await box("#kinds [data-panel=top-left]");
  out.push(`  a panel does not pan with the canvas: ${near(pb, pb2)} (the canvas did: ${kv0 != (await kv())})`);
  const sides = [];
  for (const [id, side] of [["a1", "top"], ["a2", "right"], ["a3", "bottom"], ["a4", "left"]]) {
    const c = await centre("#" + id);
    await move(c[0], c[1]);
    await page.sleep(60);
    sides.push(await page.eval(`(()=>{const t=document.querySelector('#kinds [data-toolbar-for=${id}]'),r=t.getBoundingClientRect(),n=document.querySelector('#${id}').getBoundingClientRect();const where=r.bottom<=n.top?"top":r.top>=n.bottom?"bottom":r.right<=n.left?"left":r.left>=n.right?"right":"over";return (t.hasAttribute('data-open')&&where=="${side}")?"${side}":"${side}?"+where})()`));
  }
  out.push("Toolbar sides: " + sides.join(" "));
  // The page did not keep these nodes' places: after a drag they are where it wrote them.
  g = await grip("b1");
  b0 = await box("#b1");
  await drag(g[0], g[1], g[0] + 50, g[1] + 30);
  await page.sleep(100);
  b1 = await box("#b1");
  out.push(`a page that ignores move keeps its nodes where it wrote them: ${near(b0, b1)}`);

  // The bare element, locked: a background drag pans (no Canvas defaults here), nodes stay.
  await page.eval(`document.querySelector('#bare').scrollIntoView({block:'center'})`);
  await page.sleep(150);
  const bare = await box("#bare");
  const bv = () => page.eval(`document.querySelector('#bare').shadowRoot.querySelector('.vp').style.transform.match(/-?[\\d.]+/g).map(Number)`);
  let bv0 = await bv();
  await drag(bare[0] + 40, bare[1] + 200, bare[0] + 90, bare[1] + 180);
  let bv1 = await bv();
  out.push(`flow alone: dragging the background pans by ${r(bv1[0] - bv0[0])}, ${r(bv1[1] - bv0[1])}`);
  const q0 = await box("#q");
  g = [q0[0] + 20, q0[1] + 12];
  await drag(g[0], g[1], g[0] + 40, g[1] + 10);
  out.push(`  locked by a plain attribute: the node stays ${near(q0, await box("#q"))}; an edge with no handles ends at the node's side ${near(await edgeAt("#bare", "p->q", 1), [q0[0], q0[1] + q0[3] / 2], 8)}`);
  // Two fingers: a pinch zooms.
  const t = (type, pts) => page.send("Input.dispatchTouchEvent", { type, touchPoints: pts.map(([x, y], id) => ({ x, y, id })) });
  const cx = bare[0] + 500, cy = bare[1] + 120;
  bv0 = await bv();
  await t("touchStart", [[cx - 30, cy]]);
  await t("touchStart", [[cx - 30, cy], [cx + 30, cy]]);
  for (let i = 1; i <= 5; i++) await t("touchMove", [[cx - 30 - 6 * i, cy], [cx + 30 + 6 * i, cy]]);
  await t("touchEnd", []);
  await page.sleep(80);
  bv1 = await bv();
  out.push(`  a pinch zooms: ${r(bv0[2], 100)} -> ${r(bv1[2], 100)}`);

  // 200 nodes and 300 edges.
  await page.eval(`scrollTo(0,0)`);
  await page.click("#stress");
  await wait(`document.querySelectorAll('#canvas > [data-x]').length == 200`);
  await page.click("#canvas [data-flow=fit]");
  await page.sleep(500);
  out.push(`the big graph: ${(await text("#counts")).split(" · ").slice(0, 2).join(", ")}; edges drawn ${await page.eval(`[...document.querySelector('#canvas').shadowRoot.querySelectorAll('g')].filter(g=>g.style.display!="none"&&g.querySelector('.l').getAttribute('d')).length`)}`);
  if (shots) await page.shot(shots + "/flow-200.png");
  await wheel(canvas[0] + 400, canvas[1] + 250, 0, -100, { modifiers: CTRL });
  await page.sleep(200);
  // Hold a node in the middle and drag it about, timing the frames.
  const id = await page.eval(`(()=>{const c=document.querySelector('#canvas').getBoundingClientRect(),far=e=>{const b=e.getBoundingClientRect();return Math.hypot((b.left+b.right)/2-(c.left+c.right)/2,(b.top+b.bottom)/2-(c.top+c.bottom)/2)};return [...document.querySelectorAll('#canvas > [data-x]')].sort((a,b)=>far(a)-far(b))[0].id})()`);
  g = await grip(id);
  await page.eval(`(()=>{window.__ft=[];let l=0;const f=t=>{l&&window.__ft.push(t-l);l=t;window.__go&&requestAnimationFrame(f)};window.__go=1;requestAnimationFrame(f)})()`);
  await move(g[0], g[1]);
  await mouse("mousePressed", g[0], g[1]);
  d0 = await page.eval(`document.querySelector('#${id}').style.translate`);
  for (let i = 1; i <= 90; i++) {
    await mouse("mouseMoved", g[0] + Math.sin(i / 8) * 120, g[1] + Math.cos(i / 8) * 80 - 80);
    await page.sleep(8);
  }
  await mouse("mouseReleased", g[0], g[1] - 0);
  const ft = await page.eval(`(()=>{window.__go=0;const a=window.__ft.slice(2);return [a.length,a.reduce((x,y)=>x+y,0)/a.length,Math.max(...a)]})()`);
  await page.sleep(150);
  ev = await events();
  if (process.env.FRAMES) console.error(`frames ${ft[0]}, mean ${ft[1].toFixed(2)} ms, worst ${ft[2].toFixed(1)} ms`);
  out.push(`dragging in the 200-node graph: frames under 20 ms on average ${ft[1] < 20}; the drag ended in one move for ${ev.filter((e) => e.type == "move").map((e) => e.nodes.length).join()} node`);

  // A phone.
  if (shots) {
    await page.size(390, 800);
    await page.reload();
    await page.sleep(700);
    await page.shot(shots + "/flow-phone.png");
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
    await page.sleep(150);
    await page.shot(shots + "/flow-phone-dark.png");
  }
  } catch (e) {
    out.push("threw: " + e.message);
  }
  return out;

  function r(n, to = 1) {
    return Math.round(n * to) / to;
  }
};
