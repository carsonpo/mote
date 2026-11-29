// The kit from Accordion to Dropdown Menu (kit/base.mote and the parts
// kit/kit.mote gained), driven in examples/kit/base.mote the way a person
// would: presses, keys, drags. One line per check, "ok …" or "WRONG …".
//
//   mote dev examples/kit/base.mote --port 5011 &
//   node tests/real.mjs http://localhost:5011/ tests/kit_base.real.mjs
//
// ONLY=chart,plain,menus,dates,page runs some of the parts.

// ==== Chart ====
// Charts: the marks land where the numbers say, the pointer finds the right
// row, and the parts say what they are. Each chart is drawn on a canvas from
// the plot battery's draw list; `el.chartMarks()` gives what was drawn as a
// table (the plot, the axes' words, each operation's first items in pixels).
const chart = async (page) => {
  const out = [];
  const ok = (cond, what, got) => out.push((cond ? "ok " : "WRONG ") + what + (cond || got === undefined ? "" : " (got " + JSON.stringify(got) + ")"));
  const near = (a, b, t = 1) => Math.abs(a - b) <= t;
  const S = "#sec-chart ";
  await page.size(1200, 900);
  const once = (sel) => page.eval(`JSON.stringify(document.querySelector(${JSON.stringify(S + sel + " [data-chart]")})?.chartMarks?.() ?? null)`);
  // What a chart drew, once it has settled (two looks a moment apart agree).
  const drawn = async (sel) => {
    let was = await once(sel);
    for (let i = 0; i < 20; i++) {
      await page.sleep(60);
      const now = await once(sel);
      if (now == was) return JSON.parse(now);
      was = now;
    }
    return JSON.parse(was);
  };
  for (let i = 0; i < 100 && !(await drawn("#ch-radial-text")); i++) await page.sleep(50);
  const show = async (sel) => { await page.eval(`document.querySelector(${JSON.stringify(S + sel)}).scrollIntoView({block:"center"})`); await page.sleep(120); };
  const ops = (d, op, paint) => d.marks.filter((m) => m.op == op && (paint == undefined || m.paint == paint));
  const box = (sel) => page.eval(`(()=>{const r=document.querySelector(${JSON.stringify(S + sel)}).getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height}})()`);
  const move = async (sel, fx, fy) => { const r = await box(sel); const p = { x: r.x + r.w * fx, y: r.y + r.h * fy }; await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", ...p }); await page.sleep(160); return p; };
  const at = async (sel, x, y) => { const r = await box(sel); await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: r.x + x, y: r.y + y }); await page.sleep(160); };
  const away = async () => { await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 2, y: 2 }); await page.sleep(160); };
  const tip = (card) => page.eval(`(()=>{const t=document.querySelector(${JSON.stringify(S + card + " [data-chart-tip]")});if(!t||t.style.display=="none")return null;const r=t.getBoundingClientRect();return {text:t.innerText.replace(/\\s+/g," ").trim(),x:r.x,y:r.y,w:r.width,h:r.height}})()`);

  // Grouped bars: ticks at 1-2-5 steps, and each bar where its value puts it.
  await show("#ch-bar");
  let d = await drawn("#ch-bar");
  ok(d.ticks.y.join(",") == "0,100,200,300,400", "bar chart: nice ticks 0 to 400 in hundreds for a largest value of 305", d.ticks.y);
  ok(d.ticks.x.join(",") == "Jan,Feb,Mar,Apr,May,Jun", "bar chart: the months, cut to three letters (xChars=3)", d.ticks.x);
  let [desk, mob] = [ops(d, "rects", "series 0")[0], ops(d, "rects", "series 1")[0]];
  ok(desk?.n == 6 && mob?.n == 6, "bar chart: six bars a series", [desk?.n, mob?.n]);
  const [px, py, pw, ph] = d.plot;
  ok(near(desk.items[1][3], ph * 305 / 400, 1.5) && near(desk.items[1][1] + desk.items[1][3], py + ph, 1), "bar chart: February desktop (305 of 400) stands on the baseline, 305/400 of the plot tall", desk.items[1]);
  ok(near(mob.items[1][3], ph / 2, 1.5), "bar chart: February mobile (200 of 400) is half the plot", mob.items[1]);
  ok(near(desk.items[1][0] + desk.items[1][2], mob.items[1][0], 1.5) && desk.items[1][0] > px + pw * 1.1 / 6.2 && mob.items[1][0] + mob.items[1][2] < px + pw * 2.1 / 6.2, "bar chart: grouped bars sit side by side in the second band", [desk.items[1], mob.items[1]]);
  ok(ops(d, "lines", "grid")[0]?.n == 5, "bar chart: a grid line at each tick", ops(d, "lines", "grid")[0]?.n);

  // The pointer: the row under it, in a card that follows it. (Over the plot's second band:
  // where that is, from what was drawn.)
  const band2 = async (sel) => { const r = await box(sel + " [data-chart-plot]"); const dd = await drawn(sel); const b = ops(dd, "rects", "series 0")[0].items[1]; return [(b[0] + b[2]) / r.w, 0.4]; };
  let [fx, fy] = await band2("#ch-bar");
  let p = await move("#ch-bar [data-chart-plot]", fx, fy);
  let t = await tip("#ch-bar");
  for (let i = 0; i < 8 && !(t && t.text.startsWith("February")); i++) { await away(); p = await move("#ch-bar [data-chart-plot]", fx, fy); t = await tip("#ch-bar"); }
  ok(t && t.text == "February Desktop 305 Mobile 200", "tooltip: over the second band it shows February, Desktop 305, Mobile 200", t?.text);
  ok(t && t.x > p.x && t.x - p.x < 40, "tooltip: it sits beside the pointer", t && [t.x - p.x]);
  p = await move("#ch-bar [data-chart-plot]", 0.9, 0.6);
  t = await tip("#ch-bar");
  ok(t && t.text.startsWith("June") && t.x + t.w < p.x, "tooltip: moved to the last band it shows June, and hangs to the left of the pointer there", t && [t.text, t.x + t.w - p.x]);
  await away();
  ok((await tip("#ch-bar")) == null, "tooltip: gone when the pointer leaves");
  const ind = async () => page.eval(`(()=>{const e=document.querySelector(${JSON.stringify(S + "#ch-bar [data-chart-tip] [data-indicator]")});const c=getComputedStyle(e);return [c.width,c.borderLeftStyle]})()`);
  await move("#ch-bar [data-chart-plot]", fx, fy);
  let i0 = await ind();
  ok(i0[0] == "10px", "tooltip: indicator dot is a 10px square", i0);
  await show("[data-ch-indicator=line]"); await page.click(S + "[data-ch-indicator=line]"); await show("#ch-bar"); await move("#ch-bar [data-chart-plot]", fx + 0.01, fy);
  i0 = await ind();
  ok(i0[0] == "4px", "tooltip: indicator line is a 4px bar", i0);
  await show("[data-ch-indicator=dashed]"); await page.click(S + "[data-ch-indicator=dashed]"); await show("#ch-bar"); await move("#ch-bar [data-chart-plot]", fx, fy);
  i0 = await ind();
  ok(i0[1] == "dashed", "tooltip: indicator dashed is a dashed rule", i0);
  await show("[data-ch-indicator=dot]"); await page.click(S + "[data-ch-indicator=dot]"); await away();

  // Legend, and what a screen reader is given.
  await show("#ch-bar");
  d = await drawn("#ch-bar");
  const leg = await page.eval(`[...document.querySelectorAll(${JSON.stringify(S + "#ch-bar [role=list] [role=listitem]")})].map(e=>e.textContent+":"+e.getAttribute("aria-pressed"))`);
  ok(leg.join(",") == "Desktop:true,Mobile:true", "legend: Desktop and Mobile, in the config's order, each a button that is on", leg);
  ok(d.colours.length == 2 && d.colours[0] != d.colours[1] && !d.colours[0].includes("0, 0, 0, 0"), "legend: two series, two colours", d.colours);
  const img = await page.eval(`document.querySelector(${JSON.stringify(S + "#ch-bar [role=img]")})?.getAttribute("aria-label")`);
  ok(img == "Visitors by month, desktop and mobile", "accessible: the chart is role=img with its label", img);
  const tab = await page.eval(`(()=>{const t=document.querySelector(${JSON.stringify(S + "#ch-bar [data-chart-table] table")});const r=t.parentElement.getBoundingClientRect();return {cap:t.caption.textContent,head:[...t.tHead.rows[0].cells].map(c=>c.textContent),rows:t.tBodies[0].rows.length,second:[...t.tBodies[0].rows[1].cells].map(c=>c.textContent),w:r.width,h:r.height,inImg:!!t.closest("[role=img]")}})()`);
  ok(tab.head.join() == "month,Desktop,Mobile" && tab.rows == 6 && tab.second.join() == "February,305,200" && tab.cap == img, "accessible: a data table with a caption, a heading row and the six rows", tab);
  ok(tab.w <= 1 && tab.h <= 1 && !tab.inImg, "accessible: the table takes no room on screen and is outside the role=img", [tab.w, tab.h, tab.inImg]);
  const summary = await page.eval(`document.getElementById(document.querySelector(${JSON.stringify(S + "#ch-bar [role=img]")}).getAttribute("aria-describedby")).textContent`);
  ok(summary.includes("Desktop: from 73 to 305") && summary.includes("Mobile: from 80 to 200"), "accessible: the chart is described in a sentence or two", summary);
  // The keyboard walks the bands, and what the tooltip says is said.
  await page.eval(`document.querySelector(${JSON.stringify(S + "#ch-bar [data-chart-plot]")}).focus()`);
  await page.key("ArrowRight"); await page.sleep(200); await page.key("ArrowRight"); await page.sleep(250);
  const heard = await page.eval(`document.querySelector(${JSON.stringify(S + "#ch-bar [data-chart-said]")}).textContent`);
  ok(heard == "February: Desktop 305, Mobile 200", "keyboard: two presses of → walk to February, and it is said", heard);
  await page.key("Escape"); await page.eval(`document.activeElement.blur()`);

  // Stacked: a segment starts where the one under it ends; the scale covers the sums.
  await show("#ch-bar-stacked");
  d = await drawn("#ch-bar-stacked");
  ok(d.ticks.y.join(",") == "0,100,200,300,400,500,600" || d.ticks.y.join(",") == "0,200,400,600", "stacked bars: ticks 0 to 600 for a largest sum of 505", d.ticks.y);
  [desk, mob] = [ops(d, "rects", "series 0")[0], ops(d, "rects", "series 1")[0]];
  ok(near(mob.items[1][1] + mob.items[1][3], desk.items[1][1], 1) && near(mob.items[1][1], d.plot[1] + d.plot[3] * (1 - 505 / 600), 1.5), "stacked bars: February mobile (200) sits on desktop (305): its top at 505 of 600", [mob.items[1], desk.items[1]]);
  ok(near(desk.items[1][0], mob.items[1][0], 0.5), "stacked bars: one column a band", [desk.items[1][0], mob.items[1][0]]);

  // Horizontal: the same numbers, along x.
  await show("#ch-bar-horizontal");
  d = await drawn("#ch-bar-horizontal");
  desk = ops(d, "rects", "series 0")[0];
  ok(near(desk.items[1][0], d.plot[0], 1) && near(desk.items[1][2], d.plot[2] * 305 / 400, 1.5) && desk.items[1][1] > desk.items[0][1], "horizontal bars: February runs from the left 305/400 of the way, in the second band down", desk.items[1]);
  ok(d.labels.join(",") == "186,305,237,73,209,214", "horizontal bars: a label a bar", d.labels);
  ok(d.ticks.x.join(",") == "Jan,Feb,Mar,Apr,May,Jun", "horizontal bars: the months down the side", d.ticks.x);
  d = await drawn("#ch-bar-hstacked");
  mob = ops(d, "rects", "series 1")[0];
  desk = ops(d, "rects", "series 0")[0];
  ok(near(mob.items[1][0], desk.items[1][0] + desk.items[1][2], 1.5) && near(mob.items[1][2] / desk.items[1][2], 200 / 305, 0.02), "horizontal stacked bars: February mobile (200) starts where desktop (305) ends", [desk.items[1], mob.items[1]]);
  d = await drawn("#ch-bar-labels");
  ok(d.labels.join(",") == "186,305,237,73,209,214" && d.ticks.y.length == 0, "bar labels: one over each bar, and yAxis=false leaves the value axis out", [d.labels, d.ticks.y]);

  // Lines: a point a month, evenly along.
  await show("#ch-line");
  d = await drawn("#ch-line");
  let line = ops(d, "path", "series 0")[0];
  const xs = line.items.map((q) => q[0]);
  const steps = xs.slice(1).map((x, i) => x - xs[i]);
  ok(line.n == 6 && steps.every((s) => near(s, steps[0], 0.2)), "line chart: six points, evenly along", xs);
  ok(near(line.items[1][1], d.plot[1] + d.plot[3] * (1 - 305 / 400), 1) && near(line.items[3][1], d.plot[1] + d.plot[3] * (1 - 73 / 400), 1), "line chart: February at 305 and April at 73 of 400", [line.items[1], line.items[3]]);
  p = await at("#ch-line [data-chart-plot]", xs[4] - 2, 60);
  t = await tip("#ch-line");
  ok(t && t.text == "May Desktop 209 Mobile 130", "line chart: the pointer near the fifth point shows May", t?.text);
  await away();
  d = await drawn("#ch-line-smooth");
  line = ops(d, "path", "series 0")[0];
  ok(line.n == 6, "line chart: smooth is five curves through the same six points", line.n);
  const pts = (await drawn("#ch-line")) && line.items;
  const dots = ops(d, "marks", "series 0")[0];
  ok(dots?.n == 6, "line chart: dots at the points", dots?.n);
  d = await drawn("#ch-line-step");
  line = ops(d, "path", "series 0")[0];
  ok(line.n == 16 && near(line.items[1][1], line.items[0][1], 0.1) && near(line.items[2][0], line.items[1][0], 0.1), "line chart: step turns half way between points", line.items.slice(0, 4));

  // Areas.
  await show("#ch-area");
  d = await drawn("#ch-area");
  const fill = ops(d, "path", "series 0")[0];
  ok(fill && fill.items.length > 6, "area chart: the line, closed along the baseline, filled", fill?.n);
  await show("#ch-area-stacked");
  d = await drawn("#ch-area-stacked");
  const tops = ops(d, "path", "series 1");
  ok(tops.length == 2, "stacked areas: each series a fill and a line", tops.length);
  ok(ops(await drawn("#ch-area-gradient"), "path", "series 0").length == 2, "area chart: a gradient fill and its line");

  // Pie: angles in proportion, clockwise from the top.
  await show("#ch-pie");
  d = await drawn("#ch-pie");
  const arcs = ops(d, "arcs", "by")[0];
  const tau = 2 * Math.PI;
  ok(arcs.n == 5 && near(arcs.items[0][4], 0, 0.06) && near(arcs.items[0][5], 275 / 925 * tau, 0.06) && near(arcs.items[1][5], 475 / 925 * tau, 0.06) && near(arcs.items[4][5], tau, 0.06), "pie chart: chrome from twelve o'clock to 275/925 of a turn, safari to 475/925, the last ends at a whole turn", arcs.items.map((a) => a.slice(4, 6)));
  ok(d.labels.join(",") == "275,200,187,173,90", "pie chart: labels on the slices", d.labels);
  ok(d.legend.join(",") == "Chrome,Safari,Firefox,Edge,Other", "pie chart: the legend names the rows by the config's labels", d.legend);
  await move("#ch-pie [data-chart-plot]", 0.75, 0.62);
  t = await tip("#ch-pie");
  ok(t && t.text.startsWith("Safari 200"), "pie chart: the pointer at four o'clock is on Safari", t?.text);
  ok((await drawn("#ch-pie")).focus == 1, "pie chart: the other slices step back (Safari's stays)", (await drawn("#ch-pie")).focus);
  await move("#ch-pie [data-chart-plot]", 0.02, 0.02);
  ok((await tip("#ch-pie")) == null, "pie chart: nothing outside the circle");
  await away();
  await show("#ch-donut");
  d = await drawn("#ch-donut");
  const dn = ops(d, "arcs", "by")[0].items[0];
  ok(near(dn[2] / dn[3], 0.6, 0.01), "donut: each slice's inner radius is 60% of its outer", dn);
  const centre = await page.eval(`(()=>{const c=document.querySelector(${JSON.stringify(S + "#ch-donut [data-chart-center]")});const r=c.getBoundingClientRect(),q=c.querySelector("span").getBoundingClientRect();return [c.innerText.replace(/\\s+/g," "),Math.abs(q.x+q.width/2-r.x-r.width/2)]})()`);
  ok(centre[0] == "925 Visitors" && centre[1] < 1, "donut: the centre label is in the middle", centre);
  await at("#ch-donut [data-chart-plot]", dn[0], dn[1]);
  ok((await tip("#ch-donut")) == null, "donut: nothing in the hole");
  await away();

  // Radar and radial.
  await show("#ch-radar");
  d = await drawn("#ch-radar");
  const shape = ops(d, "path", "series 0")[0];
  const [cx, cy] = [d.plot[0] + d.plot[2] / 2, d.plot[1] + d.plot[3] / 2];
  const r0 = cy - shape.items[0][1];
  ok(shape.n == 6 && near(shape.items[0][0], cx, 0.5) && r0 > 0, "radar chart: January straight up", shape.items[0]);
  const r1 = Math.hypot(shape.items[1][0] - cx, shape.items[1][1] - cy);
  ok(near(r1 / r0, 305 / 186, 0.02), "radar chart: February at 305 is 305/186 as far out as January's 186", r1 / r0);
  ok(ops(d, "marks", "series 0")[0]?.n == 6, "radar chart: dots at the corners");
  ok(ops(d, "lines", "grid")[0]?.n == 6 && ops(d, "path", "grid").length == 4, "radar chart: four rings and six spokes", [ops(d, "lines", "grid")[0]?.n, ops(d, "path", "grid").length]);
  ok(ops(await drawn("#ch-radar-circle"), "path", "grid")[0].n == 65, "radar chart: a circle grid is rings, not polygons");
  await at("#ch-radar [data-chart-plot]", shape.items[1][0], shape.items[1][1]);
  t = await tip("#ch-radar");
  ok(t && t.text == "February Desktop 305", "radar chart: the pointer on February's corner shows February", t?.text);
  await away();
  await show("#ch-radial");
  d = await drawn("#ch-radial");
  const rings = ops(d, "arcs", "by")[0];
  ok(rings.n == 5 && near(rings.items[0][5], tau, 0.06) && near(rings.items[1][5], 200 / 275 * tau, 0.06) && rings.items[0][3] > rings.items[1][3], "radial chart: a ring a row, outermost first; the largest a full turn, safari 200/275 of one", rings.items.map((a) => a.slice(3, 6)));
  const one = ops(await drawn("#ch-radial-text"), "arcs", "by")[0].items[0];
  const word = await page.eval(`document.querySelector(${JSON.stringify(S + "#ch-radial-text [data-chart-center]")}).innerText.replace(/\\s+/g," ")`);
  ok(near(one[5], 200 / 300 * tau, 0.06) && word == "200 Visitors" && ops(await drawn("#ch-radial-text"), "arcs", "track").length == 1, "radial chart: 200 of max 300 is two thirds of a turn over a track, with its text in the middle", [one[5], word]);
  const mid = rings.items[1];
  await at("#ch-radial [data-chart-plot]", mid[0], mid[1] - (mid[2] + mid[3]) / 2);
  t = await tip("#ch-radial");
  ok(t && t.text.startsWith("Safari 200"), "radial chart: the pointer on the second ring shows Safari", t?.text);
  await away();

  // The parts on their own.
  await show("#ch-parts");
  const parts = await page.eval(`(()=>{const c=document.querySelector(${JSON.stringify(S + "#ch-parts")});return [c.querySelectorAll("[role=status]").length,getComputedStyle(c.querySelector("[role=status]")).position,[...c.querySelectorAll("[role=list] [role=listitem]")].map(e=>e.textContent).join()]})()`);
  ok(parts[0] == 3 && parts[1] == "static" && parts[2] == "Desktop,Mobile", "ChartTooltip and ChartLegend stand on their own", parts);

  // Colours follow the scheme.
  const col = async () => (await drawn("#ch-radial")).colours.join("|");
  const stored = await page.eval(`document.documentElement.dataset.scheme||""`);
  if (stored) out.push("ok colours: (the page has a scheme told to it; the light and dark defaults are compared by media only when it has none)");
  else {
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
    await page.sleep(250);
    const light = await col();
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
    await page.sleep(250);
    const dark = await col();
    await page.send("Emulation.setEmulatedMedia", { features: [] });
    ok(light.split("|").length == 5 && new Set(light.split("|")).size == 5 && light.startsWith("rgb(42, 120, 214)"), "colours: five different chart colours in light, the first #2a78d6", light);
    ok(dark != light && dark.startsWith("rgb(57, 135, 229)") && new Set(dark.split("|")).size == 5, "colours: their dark steps in dark, the first #3987e5", dark);
  }

  // Narrow: a narrower plot, the same proportions, the labels still in line.
  await show("#ch-bar");
  const wide = (await drawn("#ch-bar")).plot[2];
  await page.size(390, 800);
  await page.sleep(400);
  await show("#ch-bar");
  d = await drawn("#ch-bar");
  desk = ops(d, "rects", "series 0")[0];
  const sw2 = await page.eval(`document.documentElement.scrollWidth`);
  ok(Math.abs(d.plot[2] - wide) > 10 && d.plot[2] > 150 && d.plot[2] < 390 && near(desk.items[1][3], d.plot[3] * 305 / 400, 1.5), "at 390 wide: the plot takes the one column's width (" + Math.round(wide) + " to " + Math.round(d.plot[2]) + "px) and the bars keep their proportions", [wide, d.plot[2]]);
  ok(d.ticks.x.length >= 3 && d.ticks.y.join(",") == "0,100,200,300,400", "at 390 wide: the months that fit, and every value", d.ticks);
  ok(sw2 <= 390, "at 390 wide: nothing is wider than the page", sw2);
  p = await move("#ch-bar [data-chart-plot]", 0.3, 0.4);
  t = await tip("#ch-bar");
  ok(t && t.text.startsWith("February"), "at 390 wide: the pointer still finds February", t?.text);
  await away();
  await page.size(1200, 900);
  await page.sleep(150);
  return out;
};

// ==== Accordion, Alert, Alert Dialog, Aspect Ratio, Avatar, Badge, Breadcrumb, Button, Button Group, Card, Carousel, Checkbox, Collapsible, Dialog, Direction, Drawer ====
// Accordion to Drawer: the plain components of kit/base.mote and the ones
// kit/kit.mote gained parts for. Every line is "ok …" or "WRONG …".
const plain = async (page) => {
  const out = [];
  const ok = (what, pass, got) => out.push((pass ? "ok " : "WRONG ") + what + (pass || got === undefined ? "" : ` (got ${JSON.stringify(got)})`));
  const ev = (js) => page.eval(js);
  const q = (sel) => `document.querySelector(${JSON.stringify(sel)})`;
  const txt = (sel) => ev(`${q(sel)}?.textContent ?? "(nothing)"`);
  const css = (sel, prop) => ev(`getComputedStyle(${q(sel)}).${prop}`);
  const box = (sel) => ev(`(()=>{const r=${q(sel)}.getBoundingClientRect();return {x:r.left,y:r.top,w:r.width,h:r.height,r:r.right,b:r.bottom}})()`);
  const see = async (sel) => { await ev(`${q(sel)}.scrollIntoView({block:"center",behavior:"instant"})`); await page.sleep(80); };
  const key = async (k, code) => {
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code: k == " " ? "Space" : k, windowsVirtualKeyCode: code, text: k == "Enter" ? "\r" : k == " " ? " " : undefined });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: code });
    await page.sleep(60);
  };
  const mouse = (type, x, y, extra = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type == "mouseReleased" ? 0 : 1, clickCount: 1, ...extra });
  const drag = async (x0, y0, x1, y1, steps = 8) => {
    await mouse("mouseMoved", x0, y0, { buttons: 0, button: "none" });
    await mouse("mousePressed", x0, y0);
    for (let i = 1; i <= steps; i++) { await mouse("mouseMoved", x0 + ((x1 - x0) * i) / steps, y0 + ((y1 - y0) * i) / steps); await page.sleep(25); }
    await mouse("mouseReleased", x1, y1);
    await page.sleep(60);
  };
  const until = async (js, tries = 40) => { for (let i = 0; i < tries && !(await ev(js)); i++) await page.sleep(50); return ev(js); };
  await page.size(1200, 900);
  await until(`!!${q("#sec-drawer")}`);

  // ---- Accordion ----
  await see("#my-acc-single");
  const trig = (root, n) => `${root} button[aria-expanded]:nth-of-type(1)`;
  const exp = (root) => ev(`[...document.querySelectorAll('${root} button[aria-expanded]')].map(b=>b.getAttribute("aria-expanded")=="true"?1:0).join("")`);
  const pressNth = async (root, n) => { await ev(`document.querySelectorAll('${root} button[aria-expanded]')[${n}].click()`); await page.sleep(60); };
  ok("accordion: single starts with the first open, said by aria-expanded", (await exp("#my-acc-single")) == "1000", await exp("#my-acc-single"));
  await pressNth("#my-acc-single", 1);
  ok("accordion: single, pressing the second opens it and closes the first", (await exp("#my-acc-single")) == "0100" && (await txt("#my-faq")) == "open: two", await exp("#my-acc-single"));
  await pressNth("#my-acc-single", 1);
  ok("accordion: collapsible, pressing the open one closes it (written back as none)", (await exp("#my-acc-single")) == "0000" && (await txt("#my-faq")) == "open: (none)", await txt("#my-faq"));
  await pressNth("#my-acc-single", 3);
  ok("accordion: a disabled trigger does nothing", (await exp("#my-acc-single")) == "0000" && (await ev(`document.querySelectorAll('#my-acc-single button[aria-expanded]')[3].disabled`)));
  await ev(`document.querySelectorAll('#my-acc-single button[aria-expanded]')[2].focus()`);
  await key("Enter", 13);
  ok("accordion: Enter on a focused trigger opens it", (await exp("#my-acc-single")) == "0010", await exp("#my-acc-single"));
  await page.sleep(300);
  const regs = await ev(`[...document.querySelectorAll('#my-acc-single [role=region]')].map(r=>[Math.round(r.getBoundingClientRect().height)>0?1:0,r.inert?1:0].join("")).join(" ")`);
  ok("accordion: only the open content has height; the closed are inert regions", regs == "01 01 10 01", regs);
  await pressNth("#my-acc-multi", 1);
  await pressNth("#my-acc-multi", 2);
  ok("accordion: multiple keeps several open, as a list", (await exp("#my-acc-multi")) == "111" && (await txt("#my-faqs")) == "open: a, b, c", await txt("#my-faqs"));
  await pressNth("#my-acc-multi", 0);
  ok("accordion: multiple, pressing an open one closes only it", (await exp("#my-acc-multi")) == "011" && (await txt("#my-faqs")) == "open: b, c", await txt("#my-faqs"));
  await pressNth("#my-acc-fixed", 0);
  ok("accordion: single without collapsible, the open one stays open", (await exp("#my-acc-fixed")) == "10" && (await txt("#my-fixed")) == "open: x");
  await pressNth("#my-acc-fixed", 1);
  ok("accordion: and another takes its place", (await exp("#my-acc-fixed")) == "01" && (await txt("#my-fixed")) == "open: y");
  const old = await ev(`[...document.querySelectorAll('#my-acc-old details')].map(d=>d.open?1:0).join("")`);
  await ev(`document.querySelector('#my-acc-old summary').click()`);
  ok("accordion: the one-line `Accordion title=` is still a details that opens", old == "01" && (await ev(`document.querySelector('#my-acc-old details').open`)), old);
  ok("accordion: its line under each item is in the line colour, not the text's", (await css("#my-acc-old details", "borderBottomColor")) != (await css("#my-acc-old details", "color")));

  // ---- Alert ----
  await see("#sec-alert");
  const alerts = await ev(`[...document.querySelectorAll('#sec-alert [role=alert]')].length`);
  ok("alert: each is role=alert", alerts == 6, alerts);
  const a1 = await ev(`(()=>{const a=document.querySelectorAll('#sec-alert [role=alert]');return [getComputedStyle(a[0]).borderColor!=getComputedStyle(a[1]).borderColor, getComputedStyle(a[1]).color==getComputedStyle(a[1]).borderColor, !!a[0].querySelector('svg'), !a[3].querySelector('svg')]})()`);
  ok("alert: destructive is drawn in the danger colour, border and words", a1[0] && a1[1]);
  ok("alert: it has its icon, and icon=false has none", a1[2] && a1[3]);
  const act = await ev(`(()=>{const a=document.querySelector('#my-alert-action'),b=a.querySelector('button').getBoundingClientRect(),r=a.getBoundingClientRect(),t=a.querySelector('span').getBoundingClientRect();return [b.right<=r.right&&b.right>r.right-40, b.left>t.right, b.top>=r.top&&b.bottom<=r.bottom]})()`);
  ok("alert: AlertAction sits at the far side, inside, clear of the title", act.every(Boolean), act);
  await page.click("#my-alert-action button");
  ok("alert: its button acts (the alert is dismissed)", !(await ev(`!!${q("#my-alert-action")}`)));
  ok("alert: the one-line `Alert title=` still shows title and words", (await txt("#my-alert-old")).includes("The one-line form") && (await txt("#my-alert-old")).includes("as before"));

  // ---- Alert Dialog ----
  await see("#my-ask");
  await page.click("#my-ask");
  await page.sleep(250);
  ok("alert dialog: opens as a modal with role=alertdialog", await ev(`${q("#my-ad")}.open && ${q("#my-ad")}.matches(":modal") && ${q("#my-ad")}.getAttribute("role")=="alertdialog"`));
  const panel = await ev(`(()=>{const n=document.querySelector('#my-ad [data-size]'),r=n.getBoundingClientRect();return [n.offsetWidth,Math.abs((r.left+r.right)/2-600)<2,Math.abs((r.top+r.bottom)/2-450)<2]})()`);
  ok("alert dialog: default size is 512 wide, in the middle of the window", Math.abs(panel[0] - 512) <= 1 && panel[1] && panel[2], panel);
  await mouse("mousePressed", 40, 40); await mouse("mouseReleased", 40, 40); await page.sleep(150);
  ok("alert dialog: a click outside does NOT close it", await ev(`${q("#my-ad")}.open`));
  await key("Escape", 27);
  await page.sleep(150);
  ok("alert dialog: Escape closes it, and the page's flag is written back (it opens again)", !(await ev(`${q("#my-ad")}.open`)));
  await page.click("#my-ask");
  await page.sleep(200);
  const reopened = await ev(`${q("#my-ad")}.open`);
  await ev(`[...document.querySelectorAll('#my-ad button')].find(b=>b.textContent.trim()=="Continue").click()`);
  await page.sleep(150);
  ok("alert dialog: Action runs its handler and closes", reopened && (await txt("#my-answer")) == "answer: continued" && !(await ev(`${q("#my-ad")}.open`)), await txt("#my-answer"));
  await page.click("#my-ask");
  await page.sleep(200);
  await ev(`[...document.querySelectorAll('#my-ad button')].find(b=>b.textContent.trim()=="Cancel").click()`);
  await page.sleep(150);
  ok("alert dialog: Cancel runs its handler and closes", (await txt("#my-answer")) == "answer: cancelled" && !(await ev(`${q("#my-ad")}.open`)), await txt("#my-answer"));
  await page.click("#my-ask-sm");
  await page.sleep(250);
  const sm = await ev(`(()=>{const p=document.querySelector('#my-ad-sm [data-size]');const r=p.getBoundingClientRect();return [Math.round(r.width),getComputedStyle(p).textAlign,!!p.querySelector('svg')]})()`);
  ok("alert dialog: size sm is 320 wide, centred text, with its media", sm[0] == 320 && sm[1] == "center" && sm[2], sm);
  await ev(`[...document.querySelectorAll('#my-ad-sm button')].find(b=>b.textContent.trim()=="Delete").click()`);
  await page.sleep(150);
  ok("alert dialog: a destructive Action", (await txt("#my-answer")) == "answer: deleted");

  // ---- Aspect Ratio ----
  await see("#my-ar-169");
  const ar = async (id) => { const b = await box(id); return b.w / b.h; };
  ok("aspect ratio: 16/9 holds", Math.abs((await ar("#my-ar-169")) - 16 / 9) < 0.01, await ar("#my-ar-169"));
  ok("aspect ratio: left out, it is square", Math.abs((await ar("#my-ar-1")) - 1) < 0.01);
  ok("aspect ratio: 9/16 holds", Math.abs((await ar("#my-ar-916")) - 9 / 16) < 0.01);
  await page.size(700, 900); await page.sleep(150);
  ok("aspect ratio: and still at another width", Math.abs((await ar("#my-ar-169")) - 16 / 9) < 0.01);
  await page.size(1200, 900); await page.sleep(150);

  // ---- Avatar ----
  await see("#my-av-sm");
  const sizes = [(await box("#my-av-sm")).w, (await box("#my-av-default")).w, (await box("#my-av-lg")).w, (await box("#my-av-old")).w];
  ok("avatar: sizes sm 24, default 32, lg 40; left out it is 40 as before", sizes.join() == "24,32,40,40", sizes);
  await until(`getComputedStyle(${q("#my-av-lg img")}).opacity=="1"`);
  ok("avatar: AvatarImage shows once it has loaded", (await css("#my-av-lg img", "opacity")) == "1");
  await page.sleep(300);
  ok("avatar: one that does not load stays unseen, and the fallback is read", (await css("#my-av-fallback img", "opacity")) == "0" && (await txt("#my-av-fallback")) == "AL");
  const badge = await ev(`(()=>{const a=document.querySelector('#my-av-badge').getBoundingClientRect(),b=document.querySelector('#my-av-badge').lastElementChild.getBoundingClientRect();return [Math.round(b.width),Math.abs(b.right-a.right)<1,Math.abs(b.bottom-a.bottom)<1]})()`);
  ok("avatar: AvatarBadge is a dot at the bottom corner", badge[0] == 12 && badge[1] && badge[2], badge);
  ok("avatar: the one-line `Avatar name=` still shows initials", (await txt("#my-av-old")) == "AL");
  const grp = await ev(`[...document.querySelector('#my-av-group').children].map(c=>Math.round(c.getBoundingClientRect().left))`);
  ok("avatar: in an AvatarGroup each overlaps the one before by 8, the count last", grp.length == 4 && grp.every((x, i) => i == 0 || x - grp[i - 1] == 24) && (await txt("#my-av-group")).endsWith("+3"), grp);
  ok("avatar: `ring` draws a rim in the page's colour", (await ev(`getComputedStyle(document.querySelector('#my-av-group').children[1]).boxShadow`)).includes("2px"));

  // ---- Badge ----
  await see("#sec-badge");
  const bd = await ev(`[...document.querySelectorAll('#sec-badge > div:nth-of-type(1) > span')].map(s=>{const c=getComputedStyle(s);return [s.textContent,c.backgroundColor,c.borderTopColor,c.textDecorationLine,c.color].join("|")})`);
  const bg = (i) => bd[i].split("|")[1], clear = "rgba(0, 0, 0, 0)";
  ok("badge: six variants", bd.length == 6 && bd.map((b) => b.split("|")[0]).join() == "Default,Secondary,Destructive,Outline,Ghost,Link", bd.map((b) => b.split("|")[0]));
  ok("badge: default, secondary and destructive are filled, each its own colour", new Set([bg(0), bg(1), bg(2)]).size == 3 && ![bg(0), bg(1), bg(2)].includes(clear));
  ok("badge: outline is clear with a border; ghost is clear without", bg(3) == clear && bd[3].split("|")[2] != clear && bg(4) == clear && bd[4].split("|")[2] == clear, [bd[3], bd[4]]);
  ok("badge: link is underlined, in the accent colour", bd[5].split("|")[3] == "underline" && bd[5].split("|")[4] == bg(0), bd[5]);

  // ---- Breadcrumb ----
  await see("#my-bc");
  const bc = await ev(`(()=>{const n=document.querySelector('#my-bc');return [n.tagName,n.getAttribute("aria-label"),n.querySelector('ol')?.children.length,n.querySelectorAll('a[href]').length,n.querySelector('[aria-current=page]')?.textContent,n.querySelectorAll('li[role=presentation][aria-hidden=true] svg').length]})()`);
  ok("breadcrumb: a nav labelled breadcrumb around an ordered list", bc[0] == "NAV" && bc[1] == "breadcrumb" && bc[2] == 7, bc);
  ok("breadcrumb: links are links; the page is aria-current and not a link", bc[3] == 2 && bc[4] == "Breadcrumb" && (await ev(`${q("#my-bc [aria-current=page]")}.tagName`)) == "SPAN", bc);
  ok("breadcrumb: separators are chevrons hidden from readers; the ellipsis too", bc[5] == 3 && (await ev(`!!${q("#my-bc li span[aria-hidden=true] svg")}`)), bc);
  ok("breadcrumb: `plain` leaves the chevron out for the page's own mark", (await ev(`document.querySelectorAll('#sec-breadcrumb nav')[1].querySelectorAll('li[role=presentation] svg').length`)) == 2);

  // ---- Button ----
  await see("#my-btn");
  await page.click("#my-btn");
  ok("button: a press runs its handler", (await txt("#my-pressed")) == "pressed 1", await txt("#my-pressed"));
  await ev(`${q("#my-btn")}.focus()`);
  await key("Enter", 13);
  await key(" ", 32);
  ok("button: Enter and Space press it from the keyboard", (await txt("#my-pressed")) == "pressed 3", await txt("#my-pressed"));
  const bv = await ev(`[...document.querySelectorAll('#my-btn-variants > button')].map(b=>{const c=getComputedStyle(b);return [c.backgroundColor,c.borderTopColor,c.textDecorationLine].join("|")})`);
  ok("button: six variants: three filled in different colours, outline bordered, ghost clear, link underlined", bv.length == 6 && new Set([bv[0], bv[1], bv[4]].map((x) => x.split("|")[0])).size == 3 && bv[2].split("|")[0] == clear && bv[2].split("|")[1] != clear && bv[3].split("|")[0] == clear && bv[3].split("|")[1] == clear && bv[5].split("|")[2] == "underline", bv);
  const bs = await ev(`[...document.querySelectorAll('#my-btn-sizes > button')].map(b=>{const r=b.getBoundingClientRect();return Math.round(r.height)+"x"+Math.round(r.width)})`);
  ok("button: heights xs 24, sm 32, default 36, md 36, lg 40", bs.slice(0, 5).map((s) => s.split("x")[0]).join() == "24,32,36,36,40", bs);
  ok("button: icon sizes are squares: icon-xs 24, icon-sm 32, icon 36, icon-lg 40", bs.slice(5).join() == "24x24,32x32,36x36,40x40", bs);
  const rad = await ev(`[getComputedStyle(${q("#my-btn")}).borderTopLeftRadius, getComputedStyle(${q("#my-btn")}).borderTopWidth, getComputedStyle(${q("#my-btn")}).borderLeftWidth, getComputedStyle(${q("#my-btn")}).borderRightWidth, getComputedStyle(${q("#my-btn")}).borderBottomWidth].join()`);
  ok("button: on its own, 8px corners and a 1px border all round", rad == "8px,1px,1px,1px,1px", rad);
  await page.click("#my-btn-off");
  await ev(`${q("#my-btn-off span")}.click()`);
  ok("button: disabled, it is not pressed, on its edge or on its words", (await txt("#my-pressed")) == "pressed 3" && (await ev(`${q("#my-btn-off")}.disabled`)), await txt("#my-pressed"));

  // ---- Button Group ----
  await see("#my-bg");
  const g = await ev(`(()=>{const g=document.querySelector('#my-bg'),bs=[...g.children].map(b=>b.getBoundingClientRect());const c=[...g.children].map(b=>getComputedStyle(b));return {role:g.getAttribute("role"),touch:bs.every((b,i)=>i==0||Math.abs(b.left-bs[i-1].right)<0.5),radii:c.map(x=>x.borderTopLeftRadius).join(),left:c.map(x=>x.borderLeftWidth).join(),top:c.map(x=>x.borderTopWidth).join(),right:c.map(x=>x.borderRightWidth).join(),gr:getComputedStyle(g).borderTopLeftRadius,ov:getComputedStyle(g).overflow,h:Math.round(g.getBoundingClientRect().height)}})()`);
  ok("button group: role=group, its buttons touching", g.role == "group" && g.touch, g);
  ok("button group: the buttons lose their own corners; the group has them (8px, clipped)", g.radii == "0px,0px,0px" && g.gr == "8px" && g.ov == "hidden", g);
  ok("button group: one 1px line between neighbours, not two", g.left == "1px,1px,1px" && g.right == "0px,0px,0px" && g.top == "0px,0px,0px", g);
  ok("button group: no taller than a button", g.h == 36, g.h);
  const gv = await ev(`(()=>{const g=document.querySelector('#my-bg-v'),bs=[...g.children].map(b=>b.getBoundingClientRect());const c=[...g.children].map(b=>getComputedStyle(b));return {stack:bs[1].top>=bs[0].bottom-0.5&&Math.abs(bs[1].left-bs[0].left)<0.5,top:c.map(x=>x.borderTopWidth).join(),left:c.map(x=>x.borderLeftWidth).join(),bottom:c.map(x=>x.borderBottomWidth).join(),radii:c.map(x=>x.borderTopLeftRadius).join()}})()`);
  ok("button group: vertical stacks them, the line now between top and bottom", gv.stack && gv.top == "1px,1px" && gv.left == "0px,0px" && gv.bottom == "0px,0px" && gv.radii == "0px,0px", gv);
  const sep = await ev(`(()=>{const s=document.querySelector('#my-bg-sep [role=separator]').getBoundingClientRect();return [Math.round(s.width),Math.round(s.height)]})()`);
  ok("button group: ButtonGroupSeparator is a 1px line the height of the group", sep[0] == 1 && sep[1] == 36, sep);
  await page.click("#my-bg-menu button:nth-of-type(2)");
  await page.sleep(200);
  const gm = await ev(`(()=>{const m=document.querySelector('#my-bg-menu [role=menu]');if(!m)return null;const i=[...m.querySelectorAll('[role=menuitem]')].map(x=>Math.round(x.getBoundingClientRect().height));return [m.closest(':popover-open')!=null,i]})()`);
  ok("button group: a DropdownMenu under one of its buttons opens with rows of full height", !!gm && gm[0] && gm[1].length == 2 && gm[1].every((h) => h >= 28), gm);
  await ev(`document.querySelectorAll('#my-bg-menu [role=menuitem]')[1].click()`);
  await page.sleep(150);
  ok("button group: and its item acts", (await txt("#my-bg-did")) == "chose: rebase", await txt("#my-bg-did"));
  ok("button group: a button's label is still in the middle of it", await ev(`(()=>{const b=document.querySelector('#my-bg button'),t=b.firstElementChild.getBoundingClientRect(),r=b.getBoundingClientRect();return Math.abs((t.top+t.bottom)/2-(r.top+r.bottom)/2)<1.5})()`));

  // ---- Card ----
  await see("#my-card");
  const cd = await ev(`(()=>{const c=document.querySelector('#my-card'),r=c.getBoundingClientRect(),k=[...c.children].map(x=>x.getBoundingClientRect());const h=c.children[0];const t=h.children[0].getBoundingClientRect(),d=h.children[1].getBoundingClientRect(),a=h.children[2].getBoundingClientRect();return {n:k.length,pad:Math.round(k[0].left-r.left),order:k[0].bottom<=k[1].top&&k[1].bottom<=k[2].top,titleOverDesc:t.bottom<=d.top+1,actionRight:a.left>=t.right-1&&Math.abs(a.right-k[0].right)<1&&Math.abs(a.top-t.top)<6,radius:getComputedStyle(c).borderRadius}})()`);
  ok("card: header, content, footer in that order inside a 12px-cornered card padded 24", cd.n == 3 && cd.order && cd.pad == 25 && cd.radius == "12px", cd);
  ok("card: in the header the title is over the description, the action at the far side on the title's line", cd.titleOverDesc && cd.actionRight, cd);
  const cs = await ev(`Math.round(document.querySelector('#my-card-sm').children[0].getBoundingClientRect().left-document.querySelector('#my-card-sm').getBoundingClientRect().left)`);
  ok("card: size sm is padded 16", cs == 17, cs);
  ok("card: the one-line `Card title= description=` still draws both, then its children", (await ev(`[...document.querySelectorAll('#my-card-old span')].map(s=>s.textContent).join("|")`)) == "The one-line form|Card title= description=, as before.|Its children go under the heading.");

  // ---- Carousel ----
  await see("#my-car");
  // The strip, and how far along it is (it is moved by `translate`, and its box clips it).
  const strip = (id) => `document.querySelector('${id} [aria-roledescription=slide]').parentElement`;
  const along = (id, side = "left") => ev(`Math.round(${strip(id)}.parentElement.getBoundingClientRect().${side} - ${strip(id)}.getBoundingClientRect().${side})`);
  const sl = (id) => along(id);
  const settle = async (id, side = "left") => { let last = -1; await page.sleep(200); for (let i = 0; i < 40; i++) { const v = await along(id, side); if (v == last) return v; last = v; await page.sleep(80); } return last; };
  const cw = (await ev(`${strip("#my-car")}.clientWidth`)) + 16; // a slide and the gap after it
  const near = (a, b) => Math.abs(a - b) <= 2;
  const cbtn = (id, n) => `document.querySelectorAll('${id} > button')[${n}]`;
  const off = (id) => ev(`[${cbtn(id, 0)}.disabled?1:0,${cbtn(id, 1)}.disabled?1:0].join("")`);
  ok("carousel: a region described as a carousel, its slides as slides", (await ev(`${q("#my-car")}.getAttribute("role")+" "+${q("#my-car")}.getAttribute("aria-roledescription")+" "+document.querySelectorAll('#my-car [aria-roledescription=slide]').length`)) == "region carousel 5");
  ok("carousel: at the start Previous is disabled and Next is not; it knows its 5 slides", (await off("#my-car")) == "10" && (await txt("#my-car-at")) == "Slide 1 of 5", [await off("#my-car"), await txt("#my-car-at")]);
  await ev(`${cbtn("#my-car", 1)}.click()`);
  let at = await settle("#my-car");
  ok("carousel: Next scrolls one slide along, to rest exactly on it", near(at, cw) && (await txt("#my-car-at")) == "Slide 2 of 5" && (await off("#my-car")) == "00", [at, cw, await txt("#my-car-at")]);
  await ev(`${q("#my-car")}.focus()`);
  await key("ArrowRight", 39);
  at = await settle("#my-car");
  ok("carousel: ArrowRight turns it while the keyboard is on it", near(at, cw * 2) && (await txt("#my-car-at")) == "Slide 3 of 5", [at, await txt("#my-car-at")]);
  await key("ArrowLeft", 37);
  at = await settle("#my-car");
  ok("carousel: ArrowLeft turns it back", near(at, cw) && (await txt("#my-car-at")) == "Slide 2 of 5", [at, await txt("#my-car-at")]);
  for (let i = 0; i < 3; i++) { await ev(`${cbtn("#my-car", 1)}.click()`); await settle("#my-car"); }
  ok("carousel: at the last slide Next is disabled", (await off("#my-car")) == "01" && (await txt("#my-car-at")) == "Slide 5 of 5" && near(await sl("#my-car"), cw * 4), [await off("#my-car"), await txt("#my-car-at"), await sl("#my-car")]);
  // A swipe: let go between two slides.
  const cb = await box("#my-car");
  await mouse("mousePressed", cb.x + cb.w / 2 - 80, cb.y + 60);
  for (let i = 1; i <= 8; i++) await mouse("mouseMoved", cb.x + cb.w / 2 - 80 + (i * cw * 1.6) / 8, cb.y + 60);
  await page.sleep(150);
  at = await sl("#my-car");
  ok("carousel: it follows a drag", at > cw * 2.3 && at < cw * 2.6, [at, cw]);
  await mouse("mouseReleased", cb.x + cb.w / 2 - 80 + cw * 1.6, cb.y + 60);
  ok("carousel: let go, it knows where it is going at once", (await txt("#my-car-at")) == "Slide 3 of 5" && (await off("#my-car")) == "00", await txt("#my-car-at"));
  at = await settle("#my-car");
  ok("carousel: let go between two slides, it snaps to the nearer", near(at, cw * 2), [at, cw]);
  await drag(cb.x + cb.w / 2 + 80, cb.y + 70, cb.x + cb.w / 2 - 80, cb.y + 70);
  at = await settle("#my-car");
  ok("carousel: a mouse drag to the left turns it on one", near(at, cw * 3) && (await txt("#my-car-at")) == "Slide 4 of 5", [at, await txt("#my-car-at")]);
  await see("#my-car3");
  const c3 = await ev(`(()=>{const s=${strip("#my-car3")};const k=[...document.querySelectorAll('#my-car3 [aria-roledescription=slide]')].map(e=>e.getBoundingClientRect().width);return [s.clientWidth,k.length,Math.abs(k[0]*3+32-s.clientWidth)<1.5]})()`);
  ok("carousel: basis 1/3 shows three slides at once; seven make three screens", c3[1] == 7 && c3[2] && (await txt("#my-car3-at")).endsWith("screen 1 of 3"), [c3, await txt("#my-car3-at")]);
  await ev(`${cbtn("#my-car3", 1)}.click()`); await settle("#my-car3");
  await ev(`${cbtn("#my-car3", 1)}.click()`); await settle("#my-car3");
  ok("carousel: its end is reached in two turns, and Next is then disabled", (await off("#my-car3")) == "01" && (await ev(`(()=>{const s=${strip("#my-car3")};return Math.abs(s.lastElementChild.getBoundingClientRect().right-s.parentElement.getBoundingClientRect().right)<2})()`)), await off("#my-car3"));
  await see("#my-carv");
  const cv0 = await ev(`(()=>{const s=${strip("#my-carv")};return [s.scrollHeight>s.clientHeight, s.scrollWidth<=s.clientWidth+1]})()`);
  await ev(`${cbtn("#my-carv", 1)}.click()`);
  const vt = await settle("#my-carv", "top");
  ok("carousel: vertical turns down", cv0[0] && cv0[1] && vt > 150 && (await txt("#my-carv-at")).endsWith("screen 2 of 2") && (await off("#my-carv")) == "01", [cv0, vt, await txt("#my-carv-at")]);
  await see("#my-carl");
  ok("carousel: with loop neither button is disabled at the start", (await off("#my-carl")) == "00");
  await ev(`${cbtn("#my-carl", 0)}.click()`);
  at = await settle("#my-carl");
  const lw = (await ev(`${strip("#my-carl")}.clientWidth`)) + 16;
  ok("carousel: loop, Previous at the start goes to the end", near(at, lw * 2) && (await txt("#my-carl-at")) == "loop: slide 3 of 3", [at, await txt("#my-carl-at")]);
  await ev(`${cbtn("#my-carl", 1)}.click()`);
  at = await settle("#my-carl");
  ok("carousel: loop, Next at the end goes to the start", at == 0 && (await txt("#my-carl-at")) == "loop: slide 1 of 3", [at, await txt("#my-carl-at")]);

  // ---- Checkbox ----
  await see("#my-cb");
  const cbx = (id) => `${q(id + " input")}`;
  const look = await ev(`(()=>{const i=${cbx("#my-cb")},c=getComputedStyle(i);return [i.type,c.appearance,c.width,c.borderRadius,c.backgroundColor!="rgba(0, 0, 0, 0)",!!document.querySelector('#my-cb svg')]})()`);
  ok("checkbox: the browser's checkbox, drawn by the kit: a 16px box, 4px corners, filled with a tick when checked", look.join() == "checkbox,none,16px,4px,true,true", look);
  await page.click("#my-cb input");
  await page.sleep(250);
  ok("checkbox: a press on the box unchecks it: written back, the fill and tick gone", (await txt("#my-cb-said")).startsWith("terms false") && !(await ev(`!!document.querySelector('#my-cb svg')`)) && (await css("#my-cb input", "backgroundColor")) == clear, await txt("#my-cb-said"));
  await ev(`${q("#my-cb span")}.click()`);
  await page.sleep(50);
  ok("checkbox: a press on its label checks it", (await txt("#my-cb-said")).startsWith("terms true"));
  await ev(`${cbx("#my-cb2")}.focus()`);
  await key(" ", 32);
  ok("checkbox: Space checks the focused one", (await txt("#my-cb-said")).includes("news true"), await txt("#my-cb-said"));
  await key(" ", 32);
  const mixed = await ev(`[${cbx("#my-cb-mixed")}.getAttribute("aria-checked"),!!document.querySelector('#my-cb-mixed svg'),getComputedStyle(${cbx("#my-cb-mixed")}).backgroundColor!="rgba(0, 0, 0, 0)",${cbx("#my-cb-mixed")}.checked]`);
  ok("checkbox: indeterminate shows a dash in a filled box and says mixed, while not checked", mixed.join() == "mixed,true,true,false", mixed);
  await page.click("#my-cb input");
  await page.click("#my-cb input");
  const bad = await ev(`[${cbx("#my-cb-bad")}.getAttribute("aria-invalid"),getComputedStyle(${cbx("#my-cb-bad")}).borderTopColor!=getComputedStyle(${cbx("#my-cb2")}).borderTopColor]`);
  ok("checkbox: invalid says aria-invalid and is drawn in the danger colour", bad.join() == "true,true", bad);
  await page.click("#my-cb-off input");
  ok("checkbox: disabled, a press changes nothing", (await txt("#my-cb-said")).endsWith("off true") && (await ev(`${cbx("#my-cb-off")}.disabled`)));

  // ---- Collapsible ----
  await see("#my-col");
  const colH = () => ev(`Math.round(${q("#my-col-content")}.getBoundingClientRect().height)`);
  ok("collapsible: closed, its content has no height and is inert; the trigger says so", (await colH()) == 0 && (await ev(`${q("#my-col-content")}.inert`)) && (await ev(`${q("#my-col-trigger")}.getAttribute("aria-expanded")`)) == "false");
  await page.click("#my-col-trigger");
  await page.sleep(70);
  const mid = await colH();
  await page.sleep(350);
  const full = await colH();
  ok("collapsible: a press opens it, the flag written back", (await txt("#my-col-said")) == "open: true" && (await ev(`${q("#my-col-trigger")}.getAttribute("aria-expanded")`)) == "true" && full > 80, full);
  ok("collapsible: its height runs open (part way after 70ms)", mid > 0 && mid < full, [mid, full]);
  await ev(`${q("#my-col-trigger")}.focus()`);
  await key("Enter", 13);
  await page.sleep(350);
  ok("collapsible: Enter on the trigger closes it again", (await txt("#my-col-said")) == "open: false" && (await colH()) == 0);

  // ---- Dialog ----
  await see("#my-dlg-open");
  await page.click("#my-dlg-open");
  await page.sleep(200);
  const dl = await ev(`(()=>{const d=document.querySelector('#my-dlg');const x=d.querySelector('button[aria-label=Close]').getBoundingClientRect(),r=d.getBoundingClientRect();return [d.open&&d.matches(":modal"),x.right<r.right&&x.right>r.right-40&&x.top>r.top&&x.top<r.top+40,d.textContent.includes("Edit profile")&&d.textContent.includes("Save when you are done.")]})()`);
  ok("dialog: parts: a modal with DialogTitle and DialogDescription", dl[0] && dl[2], dl);
  ok("dialog: DialogContent draws a close button at the far top corner", dl[1], dl);
  await ev(`${q("#my-dlg button[aria-label=Close]")}.click()`);
  await page.sleep(150);
  ok("dialog: it closes the dialog and the page's flag", !(await ev(`${q("#my-dlg")}.open`)) && (await txt("#my-dlg-said")).startsWith("open: false"));
  await page.click("#my-dlg-open");
  await page.sleep(200);
  await ev(`${q("#my-dlg input")}.focus()`);
  await page.type("!");
  await ev(`[...document.querySelectorAll('#my-dlg button')].find(b=>b.textContent.trim()=="Save changes").click()`);
  await page.sleep(150);
  ok("dialog: DialogClose with a handler runs it and closes; a field inside wrote back", !(await ev(`${q("#my-dlg")}.open`)) && (await txt("#my-pressed")) == "pressed 1003" && (await txt("#my-dlg-said")).endsWith("!"), [await txt("#my-pressed"), await txt("#my-dlg-said")]);
  await page.click("#my-dlg-open");
  await page.sleep(200);
  await key("Escape", 27);
  await page.sleep(150);
  const esc = !(await ev(`${q("#my-dlg")}.open`));
  await page.click("#my-dlg-open");
  await page.sleep(200);
  await mouse("mousePressed", 30, 30); await mouse("mouseReleased", 30, 30); await page.sleep(150);
  ok("dialog: Escape closes it, and so does a click outside", esc && !(await ev(`${q("#my-dlg")}.open`)));
  await page.click("#my-dlg-plain-open");
  await page.sleep(200);
  ok("dialog: showCloseButton=false leaves the cross out", (await ev(`${q("#my-dlg-plain")}.open`)) && !(await ev(`!!${q("#my-dlg-plain button[aria-label=Close]")}`)));
  await ev(`[...document.querySelectorAll('#my-dlg-plain button')].find(b=>b.textContent.trim()=="Close").click()`);
  await page.sleep(150);
  ok("dialog: its DialogClose button closes it", !(await ev(`${q("#my-dlg-plain")}.open`)));

  // ---- Direction ----
  await see("#my-dir");
  const dirs = async () => ev(`(()=>{const d=document.querySelector('#my-dir'),a=d.querySelector('[role=alert]'),i=a.querySelector('svg').getBoundingClientRect(),b=a.querySelector('button').getBoundingClientRect(),g=[...document.querySelector('#my-dir-bg').children].map(x=>x.getBoundingClientRect().left),c=d.querySelector('input[type=checkbox]').getBoundingClientRect(),l=d.querySelector('label span').getBoundingClientRect();return [d.getAttribute("dir"),i.left>b.right,g[0]>g[1]&&g[1]>g[2],c.left>l.right]})()`);
  let d = await dirs();
  ok("direction: rtl is set on its box; the alert's icon leads from the right and its action trails on the left", d[0] == "rtl" && d[1], d);
  ok("direction: a button group and a checkbox run right to left too", d[2] && d[3], d);
  const seam = await ev(`[...document.querySelector('#my-dir-bg').children].map(b=>getComputedStyle(b).borderRightWidth+"/"+getComputedStyle(b).borderLeftWidth).join()`);
  ok("direction: the group's shared lines are on each button's starting side, now the right", seam == "1px/0px,1px/0px,1px/0px", seam);
  await page.click("#my-dir-ltr");
  await page.sleep(80);
  d = await dirs();
  ok("direction: ltr turns all of it round", d[0] == "ltr" && !d[1] && !d[2] && !d[3], d);
  await page.click("#my-dir-rtl");

  // ---- Drawer ----
  await see("#my-dr-bottom");
  const dr = () => ev(`(()=>{const d=document.querySelector('#my-dr'),r=d.getBoundingClientRect();return {open:d.open,modal:d.open&&d.matches(":modal"),l:Math.round(r.left),t:Math.round(r.top),r:Math.round(r.right),b:Math.round(r.bottom),w:Math.round(r.width),h:Math.round(r.height)}})()`);
  const rest = async () => { let last = ""; for (let i = 0; i < 30; i++) { const v = JSON.stringify(await dr()); if (v == last) break; last = v; await page.sleep(80); } return dr(); };
  await page.click("#my-dr-bottom");
  await page.sleep(60);
  const early = await dr();
  let r = await rest();
  ok("drawer: opens as a modal across the bottom edge, with its title", r.modal && r.l == 0 && r.w == 1200 && r.b == 900 && r.h > 150 && (await txt("#my-dr")).includes("Move goal"), r);
  ok("drawer: it slides in from the edge (part way after 60ms)", early.t > r.t, [early.t, r.t]);
  await page.click("#my-goal-more");
  ok("drawer: what is inside works (a button in it)", (await txt("#my-goal")) == "360", await txt("#my-goal"));
  const hd = await box("#my-dr [role=separator]");
  ok("drawer: a handle at its top edge", hd.y - r.t < 16 && hd.h > 10, hd);
  await drag(600, hd.y + 8, 600, hd.y + 38, 4);
  await page.sleep(100);
  const held = await rest();
  ok("drawer: a short drag on the handle and it springs back", held.open && held.t == r.t, [held.t, r.t]);
  await mouse("mouseMoved", 600, hd.y + 8, { buttons: 0, button: "none" });
  await mouse("mousePressed", 600, hd.y + 8);
  for (let i = 1; i <= 5; i++) { await mouse("mouseMoved", 600, hd.y + 8 + i * 24); await page.sleep(30); }
  const dragging = await dr();
  ok("drawer: while dragged it follows the pointer down (120px)", Math.abs(dragging.t - r.t - 120) <= 2, [dragging.t, r.t]);
  await mouse("mouseReleased", 600, hd.y + 128);
  await until(`!${q("#my-dr")}.open`);
  // (A dialog opened again within a few ms of closing is closed by the first
  // closing's late `close` event: the runtime's, and so not waited out here by chance.)
  await page.sleep(200);
  ok("drawer: let go far enough, it closes, and the page's flag with it", !(await dr()).open && (await txt("#my-dr-said")).startsWith("open: false"), await txt("#my-dr-said"));
  for (const [side, test] of [["top", (r) => r.t == 0 && r.l == 0 && r.w == 1200 && r.b < 700], ["left", (r) => r.l == 0 && r.t == 0 && r.h == 900 && r.w == 384], ["right", (r) => r.r == 1200 && r.t == 0 && r.h == 900 && r.w == 384]]) {
    await page.click("#my-dr-" + side);
    r = await rest();
    ok(`drawer: direction ${side} comes from that edge`, r.modal && test(r), r);
    if (side == "top") { await key("Escape", 27); await page.sleep(150); ok("drawer: Escape closes it", !(await dr()).open); }
    else if (side == "left") { await mouse("mousePressed", 900, 450); await mouse("mouseReleased", 900, 450); await page.sleep(200); ok("drawer: a click outside closes it", !(await dr()).open); }
    else {
      const h = await box("#my-dr [role=separator]");
      await drag(h.x + h.w / 2, 450, h.x + h.w / 2 + 150, 450, 6);
      await until(`!${q("#my-dr")}.open`);
      await page.sleep(200);
      ok("drawer: the right one is dragged to the right to close", !(await dr()).open);
    }
  }
  await page.click("#my-dr-snap");
  r = await rest();
  const fullH = r.h;
  ok("drawer: snapPoints [0.45, 1] opens with 45% of it showing", r.open && Math.abs((900 - r.t) / fullH - 0.45) < 0.02, [r.t, fullH]);
  let h2 = await box("#my-dr [role=separator]");
  await drag(600, h2.y + 8, 600, h2.y - 100, 6);
  r = await rest();
  ok("drawer: dragged up, it rests at the next point (all of it)", r.open && Math.abs(r.t - (900 - fullH)) <= 1, r);
  h2 = await box("#my-dr [role=separator]");
  await drag(600, h2.y + 8, 600, h2.y + 110, 6);
  r = await rest();
  ok("drawer: dragged down, back to 45%", r.open && Math.abs((900 - r.t) / fullH - 0.45) < 0.02, r);
  await ev(`[...document.querySelectorAll('#my-dr button')].find(b=>b.textContent.trim()=="Cancel").click()`);
  await page.sleep(200);
  ok("drawer: DrawerClose closes it", !(await dr()).open && (await txt("#my-dr-said")).startsWith("open: false"));

  await page.size(1200, 900);
  return out;
};

// ==== Dropdown Menu, Context Menu, Command, Combobox ====
// Dropdown Menu, Context Menu, Command, Combobox: what a person would notice.
const menus = async (page) => {
  const out = [];
  const ok = (cond, what, got) => out.push((cond ? "ok " : "WRONG ") + what + (cond || got === undefined ? "" : ` (got: ${typeof got == "string" ? got : JSON.stringify(got)})`));
  const VK = { ArrowDown: 40, ArrowUp: 38, ArrowLeft: 37, ArrowRight: 39, Enter: 13, Escape: 27, Home: 36, End: 35, Tab: 9, Backspace: 8, " ": 32, Meta: 91, Control: 17 };
  const down = (k) => page.send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code: k, windowsVirtualKeyCode: VK[k] ?? k.toUpperCase().charCodeAt(0), ...(k.length == 1 ? { text: k } : k == "Enter" ? { text: "\r" } : {}) });
  const up = (k) => page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: VK[k] ?? k.toUpperCase().charCodeAt(0) });
  const key = async (k, n = 1) => { for (let i = 0; i < n; i++) { await down(k); await up(k); await page.sleep(40); } };
  const typed = async (s) => { for (const c of s) await key(c); await page.sleep(60); };
  const ev = (js) => page.eval(`(()=>{${js}})()`);
  const q = (sel) => JSON.stringify(sel);
  const show = (sel) => ev(`document.querySelector(${q(sel)}).scrollIntoView({block:"center"})`);
  const at = (sel) => ev(`const r=document.querySelector(${q(sel)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]`);
  const move = async (x, y) => { await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: x - 3, y: y - 2 }); await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }); await page.sleep(40); };
  const text = (sel) => ev(`return document.querySelector(${q(sel)})?.textContent ?? "(nothing)"`);
  const isOpen = (sel) => ev(`return !!document.querySelector(${q(sel)})?.matches(":popover-open")`);
  const opened = () => ev(`return document.querySelectorAll(":popover-open").length`);
  // The active item of a menu level (not of a menu inside it).
  const active = (pop) => ev(`const p=document.querySelector(${q(pop)});return [...p.querySelectorAll("[data-active=true]")].filter(e=>e.closest("[popover]")==p).map(e=>[...e.childNodes].find(n=>n.nodeName!="svg").textContent).join("+")`);
  const focusIn = (pop) => ev(`const a=document.activeElement;return a.tagName=="INPUT"&&a.closest("[popover]")==document.querySelector(${q(pop)})`);
  // Press an item of a menu by its words.
  const pressItem = async (pop, words) => {
    const [x, y] = await ev(`const e=[...document.querySelector(${q(pop)}).querySelectorAll("[role^=menuitem]")].find(e=>[...e.childNodes].find(n=>n.nodeName!="svg").textContent==${q(words)});const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]`);
    await move(x, y);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    await page.sleep(120);
  };
  const quiet = () => page.sleep(700); // longer than the typeahead's memory

  await page.size(1200, 900);
  await page.sleep(300);

  // ---------------- Dropdown Menu ----------------
  {
    const P = "#mx-dm-open + [popover]";
    await show("#mx-dm-open");
    await page.sleep(100);
    const y0 = await ev(`return scrollY`);
    await page.click("#mx-dm-open");
    await page.sleep(200);
    ok(await isOpen(P), "dropdown: a press on its button opens it");
    ok(await ev(`const p=document.querySelector(${q(P)});return !!p.querySelector("[role=menu]")&&p.querySelectorAll("[role=menuitem]").length==14&&p.querySelectorAll("[role=separator]").length==4&&p.querySelectorAll("[role=group]").length==2`), "dropdown: role=menu with 14 menuitems and 4 separators (the submenu's too), 2 groups");
    ok(await focusIn(P), "dropdown: the keyboard is in the menu once it is open");
    ok((await active(P)) == "", "dropdown: nothing is active when it opens by a press", await active(P));
    await key("ArrowDown");
    ok((await active(P)) == "Profile", "dropdown: ArrowDown makes the first item active", await active(P));
    ok(await ev(`const a=document.activeElement.getAttribute("aria-activedescendant");return !!a&&document.getElementById(a).firstChild.textContent=="Profile"`), "dropdown: aria-activedescendant names the active item");
    await key("End");
    ok((await active(P)) == "Log out", "dropdown: End goes to the last item", await active(P));
    await key("ArrowUp");
    ok((await active(P)) == "Support", "dropdown: ArrowUp skips the disabled item (API)", await active(P));
    await key("ArrowDown");
    ok((await active(P)) == "Log out", "dropdown: ArrowDown skips it too", await active(P));
    await key("ArrowDown");
    ok((await active(P)) == "Profile", "dropdown: ArrowDown from the last goes round to the first", await active(P));
    await key("Home");
    await key("ArrowUp");
    ok((await active(P)) == "Log out", "dropdown: Home, then ArrowUp goes round to the last", await active(P));
    await key("s");
    ok((await active(P)) == "Settings", "dropdown: typing s jumps to Settings", await active(P));
    await key("s");
    ok((await active(P)) == "Support", "dropdown: s again goes on to Support", await active(P));
    await quiet();
    await typed("ke");
    ok((await active(P)) == "Keyboard shortcuts", "dropdown: typing ke jumps to Keyboard shortcuts", await active(P));
    ok((await ev(`return scrollY`)) == y0, "dropdown: the page did not scroll under the arrow keys, Home and End");
    await key("Enter");
    await page.sleep(200);
    ok((await text("#mx-dm-out")).startsWith("Chosen: Keyboard shortcuts"), "dropdown: Enter runs the active item", await text("#mx-dm-out"));
    ok(!(await isOpen(P)), "dropdown: and closes the menu (it does not open again)");
    ok(await ev(`return document.activeElement.id=="mx-dm-open"`), "dropdown: the keyboard goes back to the button");
    await page.click("#mx-dm-open");
    await page.sleep(150);
    await pressItem(P, "Billing");
    ok((await text("#mx-dm-out")).startsWith("Chosen: Billing") && !(await isOpen(P)), "dropdown: a press on an item runs it and closes the menu", await text("#mx-dm-out"));
    await page.click("#mx-dm-open");
    await page.sleep(150);
    await pressItem(P, "API");
    ok((await text("#mx-dm-out")).startsWith("Chosen: Billing") && (await isOpen(P)), "dropdown: a press on a disabled item does nothing");
    ok(await ev(`return [...document.querySelector(${q(P)}).querySelectorAll("[role=menuitem]")].find(e=>e.textContent=="API").getAttribute("aria-disabled")=="true"`), "dropdown: the disabled item says aria-disabled");
    await page.click("#mx-dm-out");
    await page.sleep(150);
    ok(!(await isOpen(P)), "dropdown: a press outside closes it");
    await page.click("#mx-dm-open");
    await page.sleep(150);
    await key("Escape");
    await page.sleep(150);
    ok(!(await isOpen(P)), "dropdown: Escape closes it");

    // The menu inside the menu.
    const S = P + " [popover]";
    await page.click("#mx-dm-open");
    await page.sleep(150);
    const [sx, sy] = await at(P + " [aria-haspopup=menu]");
    await move(sx, sy);
    await page.sleep(400);
    ok((await isOpen(S)) && (await text(P + " [aria-haspopup=menu]")) == "Invite users" && (await ev(`return document.querySelector(${q(P + " [aria-haspopup=menu]")}).getAttribute("aria-expanded")`)) == "true", "submenu: the pointer over Invite users opens it (aria-expanded true)");
    ok(await ev(`const a=document.querySelector(${q(P + " [aria-haspopup=menu]")}).getBoundingClientRect(),s=document.querySelector(${q(S)}).getBoundingClientRect();return s.left>=a.right-8&&Math.abs(s.top-a.top)<12`), "submenu: it sits to the right of its item, in line with it");
    const [bx, by] = await ev(`const e=[...document.querySelector(${q(P)}).querySelectorAll("[role=menuitem]")].find(e=>e.firstChild.textContent=="Profile");const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]`);
    await move(bx, by);
    await page.sleep(450);
    ok(!(await isOpen(S)) && (await isOpen(P)), "submenu: the pointer gone elsewhere in the menu closes it, and the menu stays");
    await quiet();
    await key("i");
    ok((await active(P)) == "Invite users", "submenu: typing i goes to Invite users", await active(P));
    await key("ArrowRight");
    await page.sleep(250);
    ok((await isOpen(S)) && (await active(S)) == "Email" && (await focusIn(S)), "submenu: ArrowRight opens it with its first item active and the keyboard inside", await active(S));
    await key("ArrowDown");
    ok((await active(S)) == "Message" && (await active(P)) == "Invite users", "submenu: ArrowDown moves inside it", await active(S));
    await key("ArrowLeft");
    await page.sleep(200);
    ok(!(await isOpen(S)) && (await isOpen(P)) && (await focusIn(P)), "submenu: ArrowLeft closes it and gives the keyboard back to the menu");
    await key("ArrowRight");
    await page.sleep(250);
    await key("Enter");
    await page.sleep(250);
    ok((await text("#mx-dm-out")).startsWith("Chosen: Invite by email") && (await opened()) == 0, "submenu: Enter on Email runs it and closes both", (await text("#mx-dm-out")) + " open " + (await opened()));
    await page.click("#mx-dm-open");
    await page.sleep(150);
    await key("Escape");
    await page.sleep(150);
    ok(!(await isOpen(S)) && !(await isOpen(P)), "submenu: it is not left open when the menu is opened again and closed");

    // Checkbox items.
    const C = "#mx-dm-checks + [popover]";
    await page.click("#mx-dm-checks");
    await page.sleep(150);
    ok(await ev(`const xs=[...document.querySelector(${q(C)}).querySelectorAll("[role=menuitemcheckbox]")];return xs.length==3&&xs.map(e=>e.getAttribute("aria-checked")).join()=="true,false,false"`), "checkbox items: role=menuitemcheckbox, aria-checked true,false,false");
    await key("ArrowDown");
    await key("Enter");
    await page.sleep(100);
    ok((await text("#mx-dm-out")).includes("status bar off") && (await isOpen(C)), "checkbox items: Enter unchecks Status Bar, written back, and the menu stays open", await text("#mx-dm-out"));
    await key("ArrowDown");
    ok((await active(C)) == "Panel", "checkbox items: ArrowDown skips the disabled one", await active(C));
    await key(" ");
    await page.sleep(100);
    ok((await text("#mx-dm-out")).includes("panel on") && (await isOpen(C)), "checkbox items: Space checks Panel", await text("#mx-dm-out"));
    await pressItem(C, "Status Bar");
    ok((await text("#mx-dm-out")).includes("status bar on") && (await isOpen(C)) && (await focusIn(C)), "checkbox items: a press checks Status Bar again, the menu stays open and keeps the keyboard", await text("#mx-dm-out"));
    await key("Escape");
    await page.sleep(150);

    // Radio items.
    const R = "#mx-dm-radio + [popover]";
    await page.click("#mx-dm-radio");
    await page.sleep(150);
    ok(await ev(`const xs=[...document.querySelector(${q(R)}).querySelectorAll("[role=menuitemradio]")];return xs.map(e=>e.getAttribute("aria-checked")).join()=="false,true,false"`), "radio items: role=menuitemradio, the page's value (bottom) is the checked one");
    await pressItem(R, "Right");
    ok((await text("#mx-dm-out")).endsWith("position right") && (await isOpen(R)), "radio items: a press on Right writes it back and the menu stays open", await text("#mx-dm-out"));
    await key("Home");
    await key("Enter");
    await page.sleep(100);
    ok((await text("#mx-dm-out")).endsWith("position top") && (await ev(`return [...document.querySelector(${q(R)}).querySelectorAll("[role=menuitemradio]")].map(e=>e.getAttribute("aria-checked")).join()`)) == "true,false,false", "radio items: Home, Enter picks Top; only one is checked", await text("#mx-dm-out"));
    await key("Escape");
    await page.sleep(150);

    // Variants, inset, align.
    const A = "#mx-dm-row + [popover]";
    await page.click("#mx-dm-row");
    await page.sleep(150);
    const look = await ev(`const p=document.querySelector(${q(A)}),it=[...p.querySelectorAll("[role=menuitem]")],c=e=>getComputedStyle(e);const b=document.querySelector("#mx-dm-row").getBoundingClientRect(),r=p.getBoundingClientRect();return {del:c(it[3]).color,edit:c(it[0]).color,variant:it[3].dataset.variant,inset:c(it[2]).paddingInlineStart,plain:c(it[0]).paddingInlineStart,end:Math.abs(r.right-b.right)}`);
    ok(look.variant == "destructive" && look.del != look.edit, "variant destructive: Delete is drawn in the danger colour", look);
    ok(look.inset == "34px" && look.plain == "10px", "inset: Archive is set in as far as the items with an icon", look);
    ok(look.end < 2, "align end: the menu's right edge is the button's", look.end);
    await key("End");
    const tint = await ev(`return getComputedStyle([...document.querySelector(${q(A)}).querySelectorAll("[role=menuitem]")][3]).backgroundColor`);
    ok(tint != "rgba(0, 0, 0, 0)" && (await active(A)) == "Delete", "variant destructive: active, it is tinted", tint);
    await key("Enter");
    await page.sleep(200);
    ok((await text("#mx-dm-out")).startsWith("Chosen: Delete") && (await opened()) == 0, "dropdown: Delete run by Enter", await text("#mx-dm-out"));
  }

  // ---------------- Context Menu ----------------
  {
    const P = "#mx-cm-area + [popover]";
    const S = P + " [popover][data-on=hover]";
    await show("#mx-cm-area");
    await page.sleep(100);
    const y0 = await ev(`return scrollY`);
    const [cx, cy] = await at("#mx-cm-area");
    const context = async () => {
      for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: cx, y: cy, button: "right", clickCount: 1 });
      await page.sleep(250);
    };
    await page.click("#mx-cm-area");
    await page.sleep(150);
    ok(!(await isOpen(P)), "context menu: an ordinary press on the area does not open it");
    await context();
    ok(await isOpen(P), "context menu: the other mouse button opens it (and letting the button go does not close it)");
    const where = await ev(`const r=document.querySelector(${q(P)}).getBoundingClientRect();return [Math.round(r.left-${cx}),Math.round(r.top-${cy})]`);
    ok(Math.abs(where[0]) <= 6 && Math.abs(where[1]) <= 6, "context menu: its corner is at the pointer", where);
    ok((await focusIn(P)) && (await ev(`return !!document.querySelector(${q(P + " [role=menu]")})`)), "context menu: role=menu, and the keyboard is in it");
    await key("ArrowDown", 2);
    ok((await active(P)) == "Reload", "context menu: ArrowDown twice is Reload (Forward is disabled)", await active(P));
    await key("Enter");
    await page.sleep(300);
    ok((await text("#mx-cm-out")).startsWith("Chosen: Reload") && (await opened()) == 0, "context menu: Enter runs it and the menu closes", (await text("#mx-cm-out")) + " open " + (await opened()));
    await context();
    await pressItem(P, "Back");
    await page.sleep(150);
    ok((await text("#mx-cm-out")).startsWith("Chosen: Back") && (await opened()) == 0, "context menu: a press on Back runs it and closes the menu", await text("#mx-cm-out"));
    await context();
    await quiet();
    await key("s");
    ok((await active(P)) == "Show Bookmarks", "context menu: typing s goes to Show Bookmarks", await active(P));
    await quiet();
    await key(" ");
    await page.sleep(100);
    ok((await text("#mx-cm-out")).includes("bookmarks off") && (await isOpen(P)), "context menu: Space unchecks it, written back, menu still open", await text("#mx-cm-out"));
    await pressItem(P, "Colm Tuite");
    ok((await text("#mx-cm-out")).endsWith("person colm") && (await isOpen(P)) && (await ev(`return [...document.querySelector(${q(P)}).querySelectorAll("[role=menuitemradio]")].map(e=>e.getAttribute("aria-checked")).join()`)) == "false,true", "context menu: a press on a radio item writes the group's value back", await text("#mx-cm-out"));
    await quiet();
    await key("m");
    await key("ArrowRight");
    await page.sleep(250);
    ok((await isOpen(S)) && (await active(S)) == "Save Page…" && (await focusIn(S)), "context submenu: m, ArrowRight opens More Tools on its first item", await active(S));
    await key("End");
    ok((await active(S)) == "Delete" && (await ev(`return document.querySelector(${q(S + " [data-active=true]")}).dataset.variant`)) == "destructive", "context submenu: End is Delete, the destructive one", await active(S));
    await key("ArrowLeft");
    await page.sleep(200);
    ok(!(await isOpen(S)) && (await isOpen(P)) && (await focusIn(P)), "context submenu: ArrowLeft closes it");
    const [sx, sy] = await at(P + " [aria-haspopup=menu]");
    await move(sx, sy);
    await page.sleep(400);
    ok(await isOpen(S), "context submenu: the pointer over More Tools opens it");
    await pressItem(S, "Developer Tools");
    await page.sleep(200);
    ok((await text("#mx-cm-out")).startsWith("Chosen: Developer Tools") && (await opened()) == 0, "context submenu: a press on an item runs it and closes both", (await text("#mx-cm-out")) + " open " + (await opened()));
    await context();
    await key("Escape");
    await page.sleep(150);
    ok((await opened()) == 0, "context menu: Escape closes it");
    await context();
    await page.click("#mx-cm-out");
    await page.sleep(150);
    ok((await opened()) == 0, "context menu: a press outside closes it");
    ok((await ev(`return scrollY`)) == y0, "context menu: the page did not scroll under the keys");
    await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5 });
  }

  // ---------------- Command ----------------
  {
    const C = "#mx-cmd";
    const shown = () => ev(`return [...document.querySelectorAll(${q(C + " [role=option]")})].filter(e=>e.offsetParent).sort((a,b)=>a.getBoundingClientRect().top-b.getBoundingClientRect().top).map(e=>e.dataset.value).join(", ")`);
    const act = () => ev(`return [...document.querySelectorAll(${q(C + " [role=option][aria-selected=true]")})].map(e=>e.dataset.value).join("+")`);
    const groups = () => ev(`return [...document.querySelectorAll(${q(C + " [role=listbox] [role=group]")})].filter(e=>e.offsetParent).sort((a,b)=>a.getBoundingClientRect().top-b.getBoundingClientRect().top).map(e=>e.getAttribute("aria-label")).join(", ")`);
    const inView = () => ev(`const l=document.querySelector(${q(C + " [role=listbox]")}).getBoundingClientRect(),a=document.querySelector(${q(C + " [role=option][aria-selected=true]")}).getBoundingClientRect();return a.top>=l.top-1&&a.bottom<=l.bottom+1`);
    const clear = async () => { await key("Backspace", (await ev(`return document.querySelector(${q(C + " input")}).value.length`))); await page.sleep(60); };
    await show(C);
    await page.sleep(300);
    const y0 = await ev(`return scrollY`);
    ok(await ev(`const c=document.querySelector(${q(C)});return !!c.querySelector("input[role=combobox]")&&!!c.querySelector("[role=listbox]")&&c.querySelectorAll("[role=option]").length==9&&c.querySelectorAll("[role=listbox] [role=group]").length==3`), "command: an input (role=combobox) over a listbox of 9 options in 3 groups");
    ok((await act()) == "Calendar", "command: the first item is the active one to begin with", await act());
    await page.click(C + " input");
    await key("ArrowDown", 2);
    ok((await act()) == "Profile", "command: ArrowDown twice crosses into the next group, past the disabled Calculator", await act());
    ok(await ev(`const a=document.activeElement.getAttribute("aria-activedescendant");return document.getElementById(a)?.dataset.value=="Profile"`), "command: aria-activedescendant names it");
    await key("End");
    await page.sleep(500);
    ok((await act()) == "Open the docs" && (await inView()), "command: End is the last item, scrolled into view in the list", await act());
    ok(await ev(`return document.querySelector(${q(C + " [role=listbox]")}).scrollTop>0`), "command: (the list is taller than its box, and did scroll)");
    await key("ArrowDown");
    await page.sleep(500);
    ok((await act()) == "Calendar" && (await inView()), "command: ArrowDown from the last goes round to the first, back in view", await act());
    await key("ArrowUp");
    await key("Home");
    await page.sleep(400);
    ok((await act()) == "Calendar", "command: Home is the first", await act());
    ok((await ev(`return scrollY`)) == y0, "command: the page did not scroll under the keys");
    await typed("c");
    ok((await shown()) == "Calendar, Calculator, Search Emoji, Send feedback, Open the docs, Keyboard shortcuts, Profile, Billing", "command: c: starts-with (Calendar, Calculator) before inside a word (Search Emoji); then the group whose best is feedbaCk, then the one found only by keywords (aCcount, invoiCe)", await shown());
    ok((await act()) == "Calendar", "command: the best match is the active one", await act());
    await clear();
    await typed("e");
    ok((await shown()).startsWith("Search Emoji, Calendar"), "command: e: a word's start (Search Emoji) before the middle of one (Calendar), whatever their order on the page", await shown());
    await clear();
    await typed("ed");
    ok((await shown()).startsWith("Send feedback, Keyboard shortcuts, Open the docs"), "command: ed: letters together (Send feedback) before letters merely in order (Keyboard shortcuts, Open the docs)", await shown());
    await clear();
    await typed("se");
    ok((await shown()) == "Settings, Profile, Search Emoji, Send feedback" && (await groups()) == "Settings, Suggestions, Help", "command: se: the groups are ordered by their best match too", (await shown()) + " / " + (await groups()));
    await clear();
    await typed("user");
    ok((await shown()) == "Profile" && (await groups()) == "Settings", "command: user finds Profile by its keywords; groups with no match are hidden", (await shown()) + " / " + (await groups()));
    ok(await ev(`return [...document.querySelectorAll(${q(C + " [role=separator]")})].every(e=>!e.offsetParent)`), "command: the separators are hidden while something is typed");
    await clear();
    await typed("zzz");
    ok((await shown()) == "" && (await groups()) == "" && (await ev(`return document.querySelector(${q(C)}).textContent.includes("No results found.")`)), "command: zzz: nothing, no groups, and the empty line", await shown());
    await clear();
    ok(!(await ev(`return document.querySelector(${q(C)}).textContent.includes("No results found.")`)) && (await shown()).split(", ").length == 9, "command: cleared, everything is back and the empty line is gone");
    await typed("bil");
    await key("Enter");
    await page.sleep(100);
    ok((await text("#mx-cmd-out")) == "Ran: Billing", "command: bil, Enter runs Billing's select", await text("#mx-cmd-out"));
    await clear();
    const [sx, sy] = await ev(`const r=document.querySelector(${q(C + ' [data-value="Search Emoji"]')}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]`);
    await move(sx, sy);
    ok((await act()) == "Search Emoji", "command: the pointer over an item makes it the active one", await act());
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: sx, y: sy, button: "left", clickCount: 1 });
    await page.sleep(120);
    ok((await text("#mx-cmd-out")) == "Ran: Search Emoji" && (await ev(`return document.activeElement==document.querySelector(${q(C + " input")})`)), "command: a press runs it, and the keyboard stays in the field", await text("#mx-cmd-out"));
    const [dx, dy] = await ev(`const r=document.querySelector(${q(C + ' [data-value="Calculator"]')}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]`);
    await move(dx, dy);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: dx, y: dy, button: "left", clickCount: 1 });
    await page.sleep(120);
    ok((await text("#mx-cmd-out")) == "Ran: Search Emoji" && (await ev(`return document.querySelector(${q(C + ' [data-value="Calculator"]')}).getAttribute("aria-disabled")`)) == "true", "command: a disabled item (aria-disabled) is not run by a press");

    // The dialog.
    const D = "#mx-pal";
    const dOpen = () => ev(`const d=document.querySelector(${q(D)});return d.open&&d.matches(":modal")`);
    await ev(`document.querySelector("#mx-pal-open").focus()`);
    await down("Meta");
    // (with ⌘ held a key types nothing, so no text goes with it)
    await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "k", code: "KeyK", windowsVirtualKeyCode: 75, modifiers: 4 });
    await up("k");
    await up("Meta");
    await page.sleep(250);
    ok(await dOpen(), "command dialog: ⌘K, with the keyboard in the section, opens it as a modal dialog");
    ok(await ev(`return document.activeElement.tagName=="INPUT"&&!!document.activeElement.closest(${q(D)})`), "command dialog: the keyboard is in its field");
    await typed("calc");
    ok((await ev(`return [...document.querySelectorAll(${q(D + " [role=option]")})].filter(e=>e.offsetParent).map(e=>e.dataset.value).join()`)) == "Calculator", "command dialog: calc leaves Calculator");
    await key("Enter");
    await page.sleep(250);
    ok((await text("#mx-cmd-out")) == "Ran: Calculator (dialog)" && !(await ev(`return document.querySelector(${q(D)}).open`)), "command dialog: Enter runs it; the page's handler closes the dialog (and it stays closed)", await text("#mx-cmd-out"));
    await key("k");
    await page.sleep(150);
    ok(!(await ev(`return document.querySelector(${q(D)}).open`)), "command dialog: k alone does not open it");
    await page.click("#mx-pal-open");
    await page.sleep(250);
    ok(await dOpen(), "command dialog: its button opens it");
    await key("Escape");
    await page.sleep(200);
    ok(!(await ev(`return document.querySelector(${q(D)}).open`)), "command dialog: Escape closes it");
  }

  // ---------------- Combobox ----------------
  {
    const pop = (id) => `#${id} > [popover]`;
    const opts = (id) => ev(`return [...document.querySelectorAll(${q(pop(id) + " [role=option]")})].map(e=>e.textContent).join(" ")`);
    const act = (id) => ev(`return [...document.querySelectorAll(${q(pop(id) + " [role=option][data-active=true]")})].map(e=>e.textContent).join("+")`);
    const outv = () => text("#mx-cb-out");
    await show("#mx-cb-zone");
    await page.sleep(300);
    const y0 = await ev(`return scrollY`);

    // As it always was.
    await page.click("#mx-cb-city [role=combobox]");
    await page.sleep(200);
    ok((await isOpen(pop("mx-cb-city"))) && (await ev(`return document.querySelector("#mx-cb-city [role=combobox]").nextElementSibling.matches("[popover]")`)), "combobox: a press opens the list, which is the button's next sibling as before");
    ok(await ev(`return document.activeElement==document.querySelector(${q(pop("mx-cb-city") + " input")})`), "combobox: the keyboard goes to its field");
    ok((await ev(`return document.querySelector("#mx-cb-city [role=combobox]").getAttribute("aria-expanded")`)) == "true" && (await ev(`return !!document.querySelector(${q(pop("mx-cb-city") + " [role=listbox]")})`)), "combobox: aria-expanded true, the choices in a listbox");
    await typed("li");
    ok((await opts("mx-cb-city")) == "Lisbon Lima", "combobox: li narrows the words to Lisbon Lima", await opts("mx-cb-city"));
    await page.click(pop("mx-cb-city") + " [role=option]:nth-of-type(2)");
    await page.sleep(150);
    ok((await outv()).startsWith("city Lima ·") && !(await isOpen(pop("mx-cb-city"))), "combobox: a press on the second picks Lima and closes", await outv());
    await page.click("#mx-cb-city [role=combobox]");
    await page.sleep(200);
    ok((await ev(`return document.querySelector(${q(pop("mx-cb-city") + " input")}).value`)) == "" && (await ev(`return document.querySelector(${q(pop("mx-cb-city") + " [aria-selected=true]")})?.textContent`)) == "Lima", "combobox: opened again, the field is empty and Lima is the selected option");
    await typed("o");
    ok((await act("mx-cb-city")) == "", "combobox: without autoHighlight, typing makes nothing active", await act("mx-cb-city"));
    await key("Enter");
    await page.sleep(100);
    ok((await isOpen(pop("mx-cb-city"))) && (await outv()).startsWith("city Lima ·"), "combobox: so Enter picks nothing");
    await key("Escape");
    await page.sleep(150);
    ok(!(await isOpen(pop("mx-cb-city"))) && (await outv()).startsWith("city Lima ·"), "combobox: Escape closes it, nothing changed");

    // {value, label}, the keyboard, showClear.
    ok((await ev(`return document.querySelector("#mx-cb-fw").innerText.trim()`)) == "Next.js" && (await outv()).includes("framework next"), "items {value, label}: the button shows the label (Next.js), the page holds the value (next)", await ev(`return document.querySelector("#mx-cb-fw").innerText`));
    await page.click("#mx-cb-fw [role=combobox]");
    await page.sleep(200);
    await key("ArrowDown", 2);
    ok((await act("mx-cb-fw")) == "SvelteKit", "combobox keyboard: ArrowDown twice is the second option", await act("mx-cb-fw"));
    await key("ArrowUp", 2);
    ok((await act("mx-cb-fw")) == "Astro", "combobox keyboard: ArrowUp goes round to the last", await act("mx-cb-fw"));
    await key("Enter");
    await page.sleep(200);
    ok((await outv()).includes("framework astro") && !(await isOpen(pop("mx-cb-fw"))) && (await ev(`return document.activeElement.getAttribute("role")`)) == "combobox", "combobox keyboard: Enter picks it, closes, and the keyboard is back on the button (which does not open again)", await outv());
    await page.click("#mx-cb-fw [aria-label=Clear]");
    await page.sleep(150);
    ok((await outv()).includes("framework —") && !(await ev(`return !!document.querySelector("#mx-cb-fw [aria-label=Clear]")`)) && !(await isOpen(pop("mx-cb-fw"))) && (await ev(`return document.querySelector("#mx-cb-fw").innerText.trim()`)) == "Select a framework", "showClear: the × empties the value, shows the placeholder, goes away, and does not open the list", await outv());

    // autoHighlight, and the empty line.
    await page.click("#mx-cb-fruit [role=combobox]");
    await page.sleep(200);
    ok((await act("mx-cb-fruit")) == "Apple", "autoHighlight: the first option is active as it opens", await act("mx-cb-fruit"));
    await typed("b");
    ok((await act("mx-cb-fruit")) == "Banana" && (await opts("mx-cb-fruit")) == "Banana Blueberry", "autoHighlight: typing b makes the first match (Banana) active", await act("mx-cb-fruit"));
    await typed("zz");
    ok((await opts("mx-cb-fruit")) == "" && (await ev(`return document.querySelector(${q(pop("mx-cb-fruit"))}).textContent`)).includes("No fruit found."), "ComboboxEmpty: nothing matches bzz, and the page's own words say so");
    await key("Backspace", 2);
    await key("Enter");
    await page.sleep(200);
    ok((await outv()).includes("fruit Banana") && !(await isOpen(pop("mx-cb-fruit"))), "autoHighlight: Enter picks Banana", await outv());

    // Groups.
    await page.click("#mx-cb-zone [role=combobox]");
    await page.sleep(200);
    const g = () => ev(`const p=document.querySelector(${q(pop("mx-cb-zone"))});return [...p.querySelectorAll("[role=group]")].map(e=>e.getAttribute("aria-label")+":"+e.querySelectorAll("[role=option]").length).join(" ")+" | "+p.querySelectorAll("[role=separator]").length`);
    ok((await g()) == "Americas:3 Europe:3 Asia:2 | 2", "groups: three labelled groups (role=group) with a separator between each", await g());
    await key("ArrowUp");
    await page.sleep(500);
    ok((await act("mx-cb-zone")) == "Singapore" && (await ev(`const l=document.querySelector(${q(pop("mx-cb-zone") + " [role=listbox]")}),a=l.querySelector("[data-active=true]").getBoundingClientRect(),r=l.getBoundingClientRect();return l.scrollTop>0&&a.bottom<=r.bottom+1`)), "groups: ArrowUp is the last option of the last group, scrolled into view", await act("mx-cb-zone"));
    await typed("on");
    ok((await g()) == "Europe:1 | 0" && (await opts("mx-cb-zone")) == "London", "groups: on leaves London under Europe; the other groups and the separators go", await g());
    await key("ArrowDown");
    await key("Enter");
    await page.sleep(200);
    ok((await outv()).includes("zone lon") && (await ev(`return document.querySelector("#mx-cb-zone").innerText.trim()`)) == "London", "groups: ArrowDown, Enter picks it: value lon, shown as London", await outv());
    ok((await ev(`return scrollY`)) == y0, "combobox: the page did not scroll under the arrow keys");

    // Several, as chips.
    const chips = () => ev(`return [...document.querySelectorAll("#mx-cb-stack [aria-label^=Remove]")].map(e=>e.getAttribute("aria-label").slice(7)).join(", ")`);
    ok((await chips()) == "Next.js, Astro", "multiple: the page's values show as chips", await chips());
    await page.click("#mx-cb-stack [role=combobox]");
    await page.sleep(200);
    ok((await ev(`return [...document.querySelectorAll(${q(pop("mx-cb-stack") + " [aria-selected=true]")})].map(e=>e.textContent).join()`)) == "Next.js,Astro", "multiple: both are selected in the list");
    await page.click(pop("mx-cb-stack") + " [role=option]:nth-of-type(4)");
    await page.sleep(150);
    ok((await chips()) == "Next.js, Astro, Remix" && (await isOpen(pop("mx-cb-stack"))) && (await outv()).endsWith("stack next, astro, remix"), "multiple: a press on Remix adds it, written back, and the list stays open", await outv());
    ok(await ev(`return document.activeElement==document.querySelector(${q(pop("mx-cb-stack") + " input")})`), "multiple: the keyboard is still in the field");
    await key("Backspace");
    await page.sleep(100);
    ok((await chips()) == "Next.js, Astro", "multiple: Backspace in the empty field drops the last chip", await chips());
    await key("ArrowDown", 2);
    await key("Enter");
    await page.sleep(100);
    ok((await chips()) == "Next.js, Astro, SvelteKit" && (await isOpen(pop("mx-cb-stack"))), "multiple: ArrowDown twice, Enter adds SvelteKit", await chips());
    await key("Enter");
    await page.sleep(100);
    ok((await chips()) == "Next.js, Astro", "multiple: Enter on it again takes it away", await chips());
    await key("Escape");
    await page.sleep(150);
    await page.click("#mx-cb-stack [aria-label='Remove Next.js']");
    await page.sleep(150);
    ok((await chips()) == "Astro" && !(await isOpen(pop("mx-cb-stack"))) && (await outv()).endsWith("stack astro"), "ComboboxChip: its × drops that one, and does not open the list", await outv());
    await page.click("#mx-cb-stack [aria-label=Clear]");
    await page.sleep(150);
    ok((await chips()) == "" && (await ev(`return document.querySelector("#mx-cb-stack").innerText.trim()`)) == "Select frameworks", "multiple, showClear: the × drops them all and the placeholder shows", await chips());
    ok(await ev(`return document.querySelector("#mx-cb-off [role=combobox]").disabled`), "disabled: the button is disabled");
    await page.click("#mx-cb-off");
    await page.sleep(150);
    ok((await opened()) == 0, "disabled: a press does not open it");
  }
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5 });
  await page.size(1200, 900);
  return out;
};

// ==== Calendar, Date Picker, Data Table ====
// Calendar, Date Picker and Data Table, driven as a person would.
const dates = async (page) => {
  const out = [];
  const ok = (cond, what, got) => out.push((cond ? "ok " : "WRONG ") + what + (cond || got === undefined ? "" : " (got " + JSON.stringify(got) + ")"));
  const ev = (js) => page.eval(js);
  const wait = async (js, tries = 60) => {
    for (let i = 0; i < tries && !(await ev(js)); i++) await page.sleep(50);
    return ev(js);
  };
  // A real click on the element a JS expression finds, brought into view first.
  const click = async (js) => {
    const box = await ev(`(()=>{const n=${js};if(!n)return null;n.scrollIntoView({block:"center",behavior:"instant"});const r=n.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
    if (!box) { out.push("WRONG nothing to click: " + js); return; }
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: box[0], y: box[1], button: "left", clickCount: 1 });
    await page.sleep(80);
  };
  const codes = { ArrowDown: 40, ArrowUp: 38, ArrowLeft: 37, ArrowRight: 39, PageDown: 34, PageUp: 33, End: 35, Home: 36, " ": 32, Enter: 13, Escape: 27, Shift: 16 };
  const down = (k) => page.send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code: k == " " ? "Space" : k, windowsVirtualKeyCode: codes[k], text: k == " " ? " " : k == "Enter" ? "\r" : undefined });
  const up = (k) => page.send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k == " " ? "Space" : k, windowsVirtualKeyCode: codes[k] });
  const key = async (k) => {
    await down(k);
    await up(k);
    await page.sleep(90);
  };
  const q = (sel) => `document.querySelector(${JSON.stringify(sel)})`;
  const text = (sel) => ev(`${q(sel)}?.textContent ?? "(nothing)"`);
  const day = (root, date) => `document.querySelector('${root} [data-date="${date}"]:not([data-outside])')`;
  const focused = () => ev(`document.activeElement?.dataset?.date ?? "(none)"`);
  const mon = (y, m) => ev(`new Date(${y},${m - 1},15).toLocaleDateString([], {month:"short"})+" ${y}"`);
  const caption = (root) => ev(`[...document.querySelectorAll('${root} [data-caption]')].map(n=>n.textContent).join(" | ")`);
  const inMonth = (root, ym) => ev(`document.querySelectorAll('${root} [data-date^="${ym}"]:not([data-outside])').length`);
  const column = (root, date) => ev(`(()=>{const b=${day(root, date)};return [...b.parentElement.parentElement.children].indexOf(b.parentElement)})()`);

  await page.size(1200, 900);
  await wait(`!!document.querySelector('#sec-calendar [role=grid]')`);

  // ---- Calendar: the months themselves ----
  const S = "#dx-cal-single";
  ok((await caption(S)) == (await mon(2024, 2)), "calendar: the caption is the month in the reader's own words", await caption(S));
  ok((await inMonth(S, "2024-02")) == 29, "calendar: February 2024 has 29 days", await inMonth(S, "2024-02"));
  ok((await column(S, "2024-02-01")) == 4, "calendar: 1 Feb 2024 is under Thursday (fifth column, weeks from Sunday)", await column(S, "2024-02-01"));
  const heads = (root) => ev(`[...document.querySelectorAll('${root} [role=columnheader]')].map(n=>n.getAttribute("aria-label")).join(" ")`);
  const names = (from) => ev(`[0,1,2,3,4,5,6].map(i=>new Date(2023,0,1+(i+${from})).toLocaleDateString([], {weekday:"short"})).join(" ")`);
  ok((await heads(S)) == (await names(0)), "calendar: weekStartsOn 0 heads the columns Sunday to Saturday, in the reader's words", await heads(S));
  ok((await ev(`document.querySelectorAll('${S} [data-outside]').length`)) == 6, "calendar: days of the months either side fill the weeks (4 before, 2 after)", await ev(`document.querySelectorAll('${S} [data-outside]').length`));
  await click(`${q(S + ' [aria-label="Previous month"]')}`);
  ok((await inMonth(S, "2024-01")) == 31 && (await caption(S)) == (await mon(2024, 1)), "calendar: previous month is January 2024, 31 days", await caption(S));
  await click(`${q(S + ' [aria-label="Previous month"]')}`);
  ok((await inMonth(S, "2023-12")) == 31 && (await text("#dx-single")).includes("month: 2023-12"), "calendar: before January comes December of the year before, and `month` is written back", await text("#dx-single"));
  await click(`${q(S + ' [aria-label="Next month"]')}`);
  await click(`${q(S + ' [aria-label="Next month"]')}`);
  ok((await text("#dx-single")).includes("month: 2024-02"), "calendar: next month twice is February 2024 again", await text("#dx-single"));
  const M = "#dx-cal-monday";
  ok((await inMonth(M, "2023-02")) == 28, "calendar: February 2023 has 28 days", await inMonth(M, "2023-02"));
  ok((await heads(M)) == (await names(1)), "calendar: weekStartsOn 1 heads the columns Monday to Sunday", await heads(M));
  ok((await column(M, "2023-02-01")) == 2, "calendar: 1 Feb 2023 is under Wednesday (third column, weeks from Monday)", await column(M, "2023-02-01"));
  ok((await ev(`document.querySelectorAll('${M} [role=gridcell]').length`)) == 28, "calendar: showOutsideDays false shows the month's own days only", await ev(`document.querySelectorAll('${M} [role=gridcell]').length`));
  await click(`${q(M + ' [aria-label="Next month"]')}`);
  for (const [ym, n, go] of [["2023-04", 30, "Next"], ["2023-03", 31, "Previous"]]) {
    await click(`${q(M + ' [aria-label="' + go + ' month"]')}`);
    const last = await ev(`[...document.querySelectorAll('${M} [role=gridcell]')].pop().dataset.date`);
    ok((await inMonth(M, ym)) == n && last == ym + "-" + n, `calendar: ${ym} ends on the ${n}th`, last);
  }
  const today = await ev(`(()=>{const d=new Date();return d.getFullYear()+"-"+String(d.getMonth()+1).padStart(2,"0")+"-"+String(d.getDate()).padStart(2,"0")})()`);
  ok((await ev(`document.querySelector('#dx-cal-today [aria-current=date]')?.dataset.date`)) == today, "calendar: today is marked (aria-current=date) in a calendar given no month", await ev(`document.querySelector('#dx-cal-today [aria-current=date]')?.dataset.date`));
  ok((await ev(`document.querySelector('${S} [role=grid]').getAttribute("aria-label")+"/"+${day(S, "2024-02-14")}.getAttribute("aria-selected")+"/"+${day(S, "2024-02-15")}.getAttribute("aria-selected")`)) == (await mon(2024, 2)) + "/true/false", "calendar: role=grid named by its month; the picked day is aria-selected");

  // ---- Calendar: picking ----
  await click(day(S, "2024-02-20"));
  ok((await text("#dx-single")).includes("selected: 2024-02-20 ") && (await text("#dx-single")).includes("changes: 1"), "calendar single: a press picks the day, writes it back and calls change", await text("#dx-single"));
  await click(day(S, "2024-02-20"));
  ok((await text("#dx-single")).includes("selected:  "), "calendar single: a press on the picked day unpicks it", await text("#dx-single"));
  await click(day(S, "2024-02-20"));

  // ---- Calendar: keys ----
  const y0 = await ev(`scrollY`);
  const steps = [
    ["ArrowRight", "2024-02-21", "ArrowRight is the next day"],
    ["ArrowDown", "2024-02-28", "ArrowDown is a week on"],
    ["ArrowDown", "2024-03-06", "ArrowDown past the month's end turns to March"],
    ["ArrowUp", "2024-02-28", "ArrowUp is a week back, into February again"],
    ["ArrowLeft", "2024-02-27", "ArrowLeft is the day before"],
    ["Home", "2024-02-25", "Home is the start of the week (Sunday)"],
    ["End", "2024-03-02", "End is the end of the week (Saturday, in March)"],
    ["PageUp", "2024-02-02", "PageUp is the same day a month before"],
    ["PageUp", "2024-01-02", "PageUp again is January"],
    ["ArrowLeft", "2024-01-01", "ArrowLeft to New Year's Day"],
    ["ArrowLeft", "2023-12-31", "ArrowLeft from 1 January is 31 December of the year before"],
    ["PageDown", "2024-01-31", "PageDown is 31 January"],
    ["PageDown", "2024-02-29", "PageDown from 31 January stops at 29 February (a leap year)"],
    ["PageDown", "2024-03-29", "PageDown is 29 March"],
  ];
  for (const [k, want, what] of steps) {
    await key(k);
    const got = await focused();
    ok(got == want, "calendar keys: " + what, got);
  }
  ok((await caption(S)) == (await mon(2024, 3)), "calendar keys: the month shown follows the day in focus", await caption(S));
  ok((await ev(`scrollY`)) == y0, "calendar keys: the page does not scroll under the arrow and page keys", (await ev(`scrollY`)) - y0);
  await key("Enter");
  ok((await text("#dx-single")).includes("selected: 2024-03-29 "), "calendar keys: Enter picks the day in focus", await text("#dx-single"));
  await key("ArrowRight");
  await key(" ");
  ok((await text("#dx-single")).includes("selected: 2024-03-30 "), "calendar keys: Space picks the day in focus", await text("#dx-single"));
  ok((await ev(`document.querySelectorAll('${S} [role=gridcell][tabindex="0"]').length`)) == 1, "calendar keys: one day is in the tab order (a roving tabindex)");

  // ---- Calendar: multiple, range ----
  const U = "#dx-cal-multiple";
  await click(day(U, "2025-06-20"));
  ok((await text("#dx-multi")) == "selected: 2025-06-12, 2025-06-18, 2025-06-20", "calendar multiple: a press adds a day, kept in order", await text("#dx-multi"));
  await click(day(U, "2025-06-12"));
  ok((await text("#dx-multi")) == "selected: 2025-06-18, 2025-06-20" && (await ev(`document.querySelectorAll('${U} [aria-selected=true]').length`)) == 2, "calendar multiple: a press on a picked day takes it out", await text("#dx-multi"));
  const R = "#dx-cal-range";
  ok((await ev(`[...document.querySelectorAll('${R} [data-month]')].map(n=>n.dataset.month).join(" ")`)) == "2025-01 2025-02" && (await ev(`document.querySelectorAll('${R} [role=grid]').length`)) == 2, "calendar: numberOfMonths 2 shows January and February side by side");
  ok((await ev(`document.querySelectorAll('${R} [aria-selected=true]:not([data-outside])').length`)) == 8, "calendar range: 28 Jan to 4 Feb marks 8 days across the two months", await ev(`document.querySelectorAll('${R} [aria-selected=true]:not([data-outside])').length`));
  await click(day(R, "2025-01-10"));
  ok((await text("#dx-range")) == "from 2025-01-10 to ", "calendar range: a press with a whole range picked starts a new one", await text("#dx-range"));
  await click(day(R, "2025-02-20"));
  ok((await text("#dx-range")) == "from 2025-01-10 to 2025-02-20", "calendar range: a second press, in the other month, ends it", await text("#dx-range"));
  ok((await ev(`document.querySelectorAll('${R} [aria-selected=true]:not([data-outside])').length`)) == 42, "calendar range: 10 Jan to 20 Feb is 42 days marked", await ev(`document.querySelectorAll('${R} [aria-selected=true]:not([data-outside])').length`));
  await click(day(R, "2025-01-05"));
  await click(day(R, "2025-01-02"));
  ok((await text("#dx-range")) == "from 2025-01-02 to 2025-01-05", "calendar range: a second press before the first swaps the ends", await text("#dx-range"));

  // ---- Calendar: limits ----
  const L = "#dx-cal-limited";
  for (const [d, why] of [["2025-06-11", "a disabled day"], ["2025-06-02", "a day before min"], ["2025-06-14", "a disabled weekday (Saturday)"]]) {
    await click(day(L, d));
    ok((await text("#dx-limited")) == "selected: 2025-06-10" && (await ev(`${day(L, d)}.disabled`)), `calendar limits: ${why} refuses a press`, await text("#dx-limited"));
  }
  ok(await ev(`${q(L + ' [aria-label="Previous month"]')}.disabled`), "calendar limits: no going to the month before min");
  await click(day(L, "2025-06-09"));
  const lim = [
    ["ArrowRight", "2025-06-10", "ArrowRight to the 10th"],
    ["ArrowRight", "2025-06-13", "ArrowRight steps over the disabled 11th and 12th"],
    ["ArrowRight", "2025-06-16", "ArrowRight steps over the weekend"],
    ["ArrowLeft", "2025-06-13", "ArrowLeft steps back over it"],
    ["Home", "2025-06-06", "Home, on a disabled Sunday, goes on to the day before that can be picked"],
    ["ArrowUp", "2025-06-06", "ArrowUp to before min stays where it is"],
    ["PageUp", "2025-06-06", "PageUp to before min stays where it is"],
  ];
  for (const [k, want, what] of lim) {
    await key(k);
    const got = await focused();
    ok(got == want, "calendar limits: " + what, got);
  }
  await click(`${q(L + ' [aria-label="Next month"]')}`);
  ok((await ev(`${q(L + ' [aria-label="Next month"]')}.disabled`)) && (await ev(`${day(L, "2025-07-21")}.disabled`)) && !(await ev(`${day(L, "2025-07-18")}.disabled`)), "calendar limits: July is the last month, and its days after max are disabled");
  await click(`${q(L + ' [aria-label="Previous month"]')}`);

  // ---- Calendar: month and year selects ----
  const P = "#dx-cal-dropdown";
  const choose = (root, label, v) => ev(`(()=>{const s=document.querySelector('${root} select[aria-label="${label}"]');s.value="${v}";s.dispatchEvent(new Event("change",{bubbles:true}))})()`);
  ok((await ev(`document.querySelector('${P} select[aria-label=Month]').value+"/"+document.querySelector('${P} select[aria-label=Year]').value+"/"+document.querySelectorAll('${P} select[aria-label=Year] option').length`)) == "11/2023/11", "calendar dropdown: the selects show December 2023, years 2020 to 2030");
  await choose(P, "Month", 1);
  await page.sleep(80);
  ok((await inMonth(P, "2023-02")) == 28, "calendar dropdown: choosing February shows February 2023", await inMonth(P, "2023-02"));
  await choose(P, "Year", 2024);
  await page.sleep(80);
  ok((await inMonth(P, "2024-02")) == 29 && (await text("#dx-drop")) == "selected: 2023-12-25", "calendar dropdown: choosing 2024 shows its 29-day February; the pick is untouched", await inMonth(P, "2024-02"));

  // ---- Date Picker ----
  const isOpen = (id) => ev(`document.querySelector('${id}').nextElementSibling.matches(":popover-open")`);
  const ym = today.slice(0, 7);
  const add = (n) => ev(`(()=>{const d=new Date();d.setDate(d.getDate()+${n});return d.getFullYear()+"-"+String(d.getMonth()+1).padStart(2,"0")+"-"+String(d.getDate()).padStart(2,"0")})()`);
  const shown = (iso) => ev(`new Date(${+iso.slice(0, 4)},${+iso.slice(5, 7) - 1},15).toLocaleDateString([], {month:"short"})+" ${+iso.slice(8, 10)}, ${iso.slice(0, 4)}"`);
  ok((await text("#dx-dp")).trim() == "Pick a date" && !(await isOpen("#dx-dp")), "date picker: closed, it shows its placeholder", await text("#dx-dp"));
  await click(q("#dx-dp"));
  await page.sleep(200);
  ok((await isOpen("#dx-dp")) && (await ev(`!!document.querySelector('#dx-dp').nextElementSibling.querySelector('[role=grid]')`)), "date picker: a press opens a calendar under the button");
  ok((await focused()) == today, "date picker: opened, today is in focus", await focused());
  await click(`document.querySelector('#dx-dp').nextElementSibling.querySelector('[data-date="${ym}-15"]:not([data-outside])')`);
  ok((await text("#dx-picked")) == `value: ${ym}-15` && !(await isOpen("#dx-dp")), "date picker: picking a day writes it back and closes", await text("#dx-picked"));
  ok((await ev(`document.querySelector('#dx-dp').firstElementChild.nextElementSibling.textContent`)) == (await shown(`${ym}-15`)), "date picker: the button shows the date", await text("#dx-dp"));
  await click(q("#dx-dp"));
  await page.sleep(200);
  await key("Escape");
  ok(!(await isOpen("#dx-dp")) && (await text("#dx-picked")) == `value: ${ym}-15`, "date picker: Escape closes it and leaves the date");
  await click(q("#dx-dp"));
  await page.sleep(200);
  await key("ArrowRight");
  await key("Enter");
  ok((await text("#dx-picked")) == `value: ${ym}-16`, "date picker: opened again, ArrowRight and Enter pick the next day", await text("#dx-picked"));
  await click(q("#dx-dpp"));
  await page.sleep(200);
  await click(`document.querySelector('#dx-dpp').nextElementSibling.querySelector('[data-preset="In 3 days"]')`);
  ok((await text("#dx-preset")) == `value: ${await add(3)}` && !(await isOpen("#dx-dpp")), "date picker presets: \"In 3 days\" is three days from today, and closes", await text("#dx-preset"));
  await click(q("#dx-dpp"));
  await page.sleep(200);
  await click(`document.querySelector('#dx-dpp').nextElementSibling.querySelector('[data-preset="New Year 2030"]')`);
  ok((await text("#dx-preset")) == "value: 2030-01-01", "date picker presets: a preset with a date of its own", await text("#dx-preset"));
  await click(q("#dx-dob"));
  await page.sleep(200);
  await ev(`(()=>{const p=document.querySelector('#dx-dob').nextElementSibling;for(const [l,v] of [["Year","1990"],["Month","5"]]){const s=p.querySelector('select[aria-label="'+l+'"]');s.value=v;s.dispatchEvent(new Event("change",{bubbles:true}))}})()`);
  await page.sleep(100);
  await click(`document.querySelector('#dx-dob').nextElementSibling.querySelector('[data-date="1990-06-15"]')`);
  ok((await text("#dx-birth")) == "value: 1990-06-15", "date picker, date of birth: year and month from the selects, then the day", await text("#dx-birth"));
  await click(q("#dx-drp"));
  await page.sleep(200);
  const next = await ev(`document.querySelector('#dx-drp').nextElementSibling.querySelectorAll('[data-month]')[1]?.dataset.month`);
  ok((await ev(`document.querySelector('#dx-drp').nextElementSibling.querySelectorAll('[role=grid]').length`)) == 2, "date range picker: opens two months");
  await click(`document.querySelector('#dx-drp').nextElementSibling.querySelector('[data-date="${ym}-10"]:not([data-outside])')`);
  await click(`document.querySelector('#dx-drp').nextElementSibling.querySelector('[data-date="${next}-05"]:not([data-outside])')`);
  ok((await text("#dx-stay")) == `from ${ym}-10 to ${next}-05` && (await isOpen("#dx-drp")), "date range picker: two presses, one in each month, write {from, to}; it stays open", await text("#dx-stay"));
  await click(`document.querySelector('#dx-drp').nextElementSibling.querySelector('[data-preset="Q1 2025"]')`);
  ok((await text("#dx-stay")) == "from 2025-01-01 to 2025-03-31" && !(await isOpen("#dx-drp")), "date range picker presets: a named range, and closes", await text("#dx-stay"));
  ok((await ev(`document.querySelector('#dx-drp').firstElementChild.nextElementSibling.textContent`)) == `${await shown("2025-01-01")} – ${await shown("2025-03-31")}`, "date range picker: the button shows both ends", await text("#dx-drp"));
  await click(q("#dx-drp"));
  await page.sleep(200);
  await click(`document.querySelector('#dx-drp').nextElementSibling.querySelector('[data-preset="Last 7 days"]')`);
  ok((await text("#dx-stay")) == `from ${await add(-7)} to ${today}`, "date range picker presets: the last 7 days end today", await text("#dx-stay"));

  // ---- Date Picker: typed ----
  const typeIn = async (s) => {
    await click(q("#dx-dpi input"));
    await ev(`document.querySelector('#dx-dpi input').select()`);
    await page.type(s);
    await page.sleep(80);
  };
  ok((await ev(`document.querySelector('#dx-dpi input').value`)) == (await shown("2025-06-12")), "date input: shows its date to begin with", await ev(`document.querySelector('#dx-dpi input').value`));
  for (const [typed, want] of [["2024-02-29", "2024-02-29"], ["3/5/2026", "2026-03-05"], ["12 June 2025", "2025-06-12"], ["June 1st, 2025", "2025-06-01"], ["Dec 31 99", "2099-12-31"], ["tomorrow", await add(1)]]) {
    await typeIn(typed);
    ok((await text("#dx-typed")) == `value: ${want}` && (await ev(`document.querySelector('#dx-dpi input').getAttribute("aria-invalid")`)) == "false", `date input: "${typed}" is read as ${want}`, await text("#dx-typed"));
  }
  await typeIn("2023-07-04");
  for (const bad of ["Feb 30 2024", "13/45/2025", "2023-13-01", "soon"]) {
    await typeIn(bad);
    ok((await text("#dx-typed")) == "value: 2023-07-04" && (await ev(`document.querySelector('#dx-dpi input').getAttribute("aria-invalid")`)) == "true", `date input: "${bad}" is not a date: marked invalid, the value kept`, await text("#dx-typed"));
  }
  await click(q('#dx-dpi button[aria-label="Choose a date"]'));
  await page.sleep(200);
  ok((await focused()) == "2023-07-04", "date input: its button opens the calendar at the value", await focused());
  await click(`document.querySelector('#dx-dpi button').nextElementSibling.querySelector('[data-date="2023-07-20"]')`);
  ok((await text("#dx-typed")) == "value: 2023-07-20" && (await ev(`document.querySelector('#dx-dpi input').value`)) == (await shown("2023-07-20")), "date input: a day picked there is written into the field", await ev(`document.querySelector('#dx-dpi input').value`));

  // ---- Data Table ----
  const T = "#dx-dt-full";
  const col = (root, k) => ev(`[...document.querySelectorAll('${root} tbody td[data-key="${k}"]')].map(n=>n.textContent.trim()).join("|")`);
  const head = (root, k) => `document.querySelector('${root} th[data-key="${k}"] button')`;
  const sortOf = (root, k) => ev(`document.querySelector('${root} th[data-key="${k}"]').getAttribute("aria-sort")+"/"+${head(root, k)}.dataset.sort`);
  const pageOf = (root) => text(`${root} [data-page]`);
  const count = (root) => text(`${root} [data-count]`);
  const first = "ken99@example.com|abe45@example.com|monserrat44@example.com|silas22@example.com|carmella@example.com";
  ok((await col(T, "email")) == first && (await pageOf(T)) == "Page 1 of 3", "data table: five rows of twelve, page 1 of 3, in the order given", await col(T, "email"));
  ok((await sortOf(T, "amount")) == "none/", "data table: a sortable column starts aria-sort=none", await sortOf(T, "amount"));
  await click(head(T, "amount"));
  ok((await col(T, "amount")) == "$58.00|$64.00|$125.50|$242.00|$242.00" && (await sortOf(T, "amount")) == "ascending/asc", "data table sort: a press on Amount sorts ascending (all rows, not the page's)", await col(T, "amount"));
  ok(await ev(`!!${head(T, "amount")}.querySelector("svg")`), "data table sort: the heading shows an indicator");
  await click(head(T, "amount"));
  ok((await col(T, "amount")) == "$1,299.00|$990.00|$874.00|$837.00|$721.00" && (await sortOf(T, "amount")) == "descending/desc", "data table sort: a second press sorts descending", await col(T, "amount"));
  await click(head(T, "amount"));
  ok((await col(T, "email")) == first && (await sortOf(T, "amount")) == "none/", "data table sort: a third press puts the rows back", await col(T, "email"));
  await click(head(T, "due"));
  ok((await col(T, "due")).startsWith(await shown("2024-11-18")), "data table sort: dates sort by the date, not by how they read", await col(T, "due"));
  await click(head(T, "status"));
  ok((await sortOf(T, "due")) == "none/" && (await sortOf(T, "status")) == "ascending/asc", "data table sort: a press on another column replaces the sort");
  await down("Shift");
  await click(head(T, "amount"));
  await up("Shift");
  await page.sleep(80);
  ok((await col(T, "status")).startsWith("failed|failed|pending") && (await col(T, "amount")).startsWith("$64.00|$721.00|$58.00") && (await sortOf(T, "status")) == "ascending/asc" && (await sortOf(T, "amount")) == "ascending/asc", "data table multi-sort: Shift held, a press on Amount sorts within Status", (await col(T, "status")) + " " + (await col(T, "amount")));
  await click(head(T, "email"));
  await click(head(T, "email"));
  await click(head(T, "email"));
  ok((await col(T, "email")) == first, "data table sort: without Shift, a press replaces both; three presses and it is unsorted");
  const S2 = "#dx-dt-sticky";
  await click(head(S2, "status"));
  await click(head(S2, "amount"));
  await click(head(S2, "amount"));
  ok((await col(S2, "status")).startsWith("failed|failed|pending") && (await col(S2, "amount")).startsWith("721|64|410"), "data table multi-sort: with multiSort every press adds: Status up, then Amount down", (await col(S2, "amount")).slice(0, 30));
  ok((await ev(`${head(S2, "amount")}.textContent.trim()`)) == "Amount2", "data table multi-sort: each heading says its place in the order", await ev(`${head(S2, "amount")}.textContent.trim()`));
  ok((await ev(`(()=>{const b=document.querySelector('${S2} table').parentElement;b.scrollTop=150;const t=document.querySelector('${S2} th');return getComputedStyle(t).position+" "+Math.round(t.getBoundingClientRect().top-b.getBoundingClientRect().top)+" "+b.scrollTop})()`)) == "sticky 1 150", "data table: the header stays at the top of its box as the rows scroll", "");
  ok((await ev(`document.querySelectorAll('${S2} tbody tr').length`)) == 12 && (await ev(`!document.querySelector('${S2} [data-page]')`)), "data table: pagination false shows every row and no pager");
  ok((await ev(`(()=>{const c=getComputedStyle(document.querySelector('${T} td[data-key=amount]'));return c.textAlign+" "+c.fontVariantNumeric})()`)) == "end tabular-nums", "data table: a number column is set to the end, in tabular figures", await ev(`(()=>{const c=getComputedStyle(document.querySelector('${T} td[data-key=amount]'));return c.textAlign+" "+c.fontVariantNumeric})()`));

  // Filter.
  await click(q(T + " input[type=search]"));
  await page.type("success");
  await page.sleep(100);
  ok((await col(T, "status")) == "success|success|success|success|success" && (await count(T)) == "0 of 5 row(s) selected." && (await pageOf(T)) == "Page 1 of 1", "data table filter: \"success\" leaves the five rows with it", await count(T));
  await ev(`document.querySelector('${T} input[type=search]').select()`);
  await page.type("ADA@");
  await page.sleep(100);
  ok((await col(T, "email")) == "ada@example.com", "data table filter: it searches the columns named, whatever the case", await col(T, "email"));
  await ev(`document.querySelector('${T} input[type=search]').select()`);
  await page.type("zzz");
  await page.sleep(100);
  ok((await text(`${T} [data-empty]`)) == "No results." && (await ev(`document.querySelector('${T} [data-empty]').colSpan`)) == 6, "data table filter: nothing found shows the empty row across every column", await text(`${T} [data-empty]`));
  await ev(`document.querySelector('${T} input[type=search]').select()`);
  await page.key("Backspace");
  await page.sleep(100);
  ok((await col(T, "email")) == first, "data table filter: cleared, the rows are back");
  ok((await text("#dx-dt-empty [data-empty]")) == "No people yet.", "data table: no rows shows the words given for that", await text("#dx-dt-empty [data-empty]"));

  // Hiding columns.
  const viewBtn = `[...document.querySelectorAll('${T} button')].find(b=>b.textContent.trim()=="Columns")`;
  await click(viewBtn);
  await page.sleep(150);
  const items = `[...(${viewBtn}).nextElementSibling.querySelectorAll('[role=menuitemcheckbox]')]`;
  ok((await ev(`${items}.map(n=>n.textContent.trim()+":"+n.getAttribute("aria-checked")).join(" ")`)) == "Status:true Due:true Amount:true", "data table columns: the menu lists the columns that may be hidden (not Email, not the actions), ticked", await ev(`${items}.map(n=>n.textContent.trim()+":"+n.getAttribute("aria-checked")).join(" ")`));
  await click(`${items}[1]`);
  ok((await ev(`!document.querySelector('${T} th[data-key=due]')&&!document.querySelector('${T} td[data-key=due]')`)) && (await ev(`${items}[1].getAttribute("aria-checked")`)) == "false" && (await ev(`(${viewBtn}).nextElementSibling.matches(":popover-open")`)), "data table columns: unticking Due hides the column; the menu stays open");
  await click(`${items}[1]`);
  ok(await ev(`!!document.querySelector('${T} th[data-key=due]')`), "data table columns: ticked again, it is back");
  await key("Escape");

  // Selecting.
  const headBox = `document.querySelector('${T} thead [role=checkbox]')`;
  const rowBox = (i) => `document.querySelectorAll('${T} tbody [role=checkbox]')[${i}]`;
  await click(rowBox(0));
  ok((await text("#dx-dt-out")).startsWith("selected: m5gr84i9 ·") && (await ev(`${rowBox(0)}.getAttribute("aria-checked")+"/"+${headBox}.getAttribute("aria-checked")+"/"+document.querySelector('${T} tbody tr').getAttribute("aria-selected")`)) == "true/mixed/true", "data table select: a row ticked is written back; the header box is mixed", await text("#dx-dt-out"));
  await click(headBox);
  ok((await ev(`${headBox}.getAttribute("aria-checked")`)) == "true" && (await count(T)) == "5 of 12 row(s) selected.", "data table select: the header box ticks the page's rows", await count(T));
  ok((await text(`${T} [data-select-all]`)).startsWith("All 5 rows on this page are selected."), "data table select: and offers the rest", await text(`${T} [data-select-all]`));
  await click(`document.querySelector('${T} [data-select-all] button')`);
  ok((await count(T)) == "12 of 12 row(s) selected." && (await text("#dx-dt-out")).includes("u7i8o9p0"), "data table select: \"Select all 12 rows\" ticks every row, on every page", await count(T));
  await click(headBox);
  ok((await ev(`${headBox}.getAttribute("aria-checked")`)) == "false" && (await count(T)) == "7 of 12 row(s) selected.", "data table select: the header box unticks the page's rows only", await count(T));

  // Pages.
  const nav = (label) => `document.querySelector('${T} [aria-label="Go to ${label} page"]')`;
  ok(await ev(`${nav("first")}.disabled&&${nav("previous")}.disabled&&!${nav("next")}.disabled`), "data table pages: on the first page, first and previous are disabled");
  await click(nav("next"));
  ok((await pageOf(T)) == "Page 2 of 3" && (await col(T, "email")).startsWith("ada@example.com|grace@") && (await ev(`${headBox}.getAttribute("aria-checked")`)) == "true", "data table pages: next is page 2 of 3, rows six to ten (all ticked still)", await pageOf(T));
  await click(nav("last"));
  ok((await pageOf(T)) == "Page 3 of 3" && (await col(T, "email")) == "edsger@example.com|margaret@example.com" && (await ev(`${nav("next")}.disabled&&${nav("last")}.disabled`)), "data table pages: last is page 3, the two rows left; next and last disabled", await col(T, "email"));
  await click(nav("previous"));
  ok((await pageOf(T)) == "Page 2 of 3", "data table pages: previous is page 2", await pageOf(T));
  await click(nav("last"));
  await ev(`(()=>{const s=document.querySelector('${T} select[aria-label="Rows per page"]');s.value="10";s.dispatchEvent(new Event("change",{bubbles:true}))})()`);
  await page.sleep(100);
  ok((await pageOf(T)) == "Page 1 of 2" && (await ev(`document.querySelectorAll('${T} tbody tr').length`)) == 10, "data table pages: ten rows per page is two pages, from the first", await pageOf(T));
  await click(nav("first"));

  // A row's menu.
  const menuBtn = `document.querySelector('${T} tbody tr:nth-of-type(2) [aria-label="Open menu"]')`;
  await click(menuBtn);
  await page.sleep(150);
  ok((await ev(`(${menuBtn}).nextElementSibling.matches(":popover-open")`)) && (await ev(`[...(${menuBtn}).nextElementSibling.querySelectorAll('[role=menuitem]')].map(n=>n.textContent.trim()).join("|")`)) == "Copy payment ID|View customer|Delete", "data table actions: a row's button opens its menu");
  await click(`[...(${menuBtn}).nextElementSibling.querySelectorAll('[role=menuitem]')][2]`);
  ok((await text("#dx-dt-out")).endsWith("action: delete 3u1reuv4") && !(await ev(`(${menuBtn}).nextElementSibling.matches(":popover-open")`)), "data table actions: an item hands the page {action, row} and closes the menu", await text("#dx-dt-out"));

  // The parts on their own.
  const X = "#dx-dt-parts";
  await click(`document.querySelector('${X} button[data-sort]')`);
  ok((await text("#dx-parts-out")).includes('sort: [{"key":"email","dir":"asc"}]'), "DataTableColumnHeader alone writes the page's sort list", await text("#dx-parts-out"));
  await click(`document.querySelector('${X} [aria-label="Go to next page"]')`);
  await click(`document.querySelector('${X} [aria-label="Go to last page"]')`);
  ok((await text("#dx-parts-out")).includes("page 10 ·") && (await text(`${X} [data-page]`)) == "Page 10 of 10", "DataTablePagination alone: 95 rows by ten, last is page 10", await text("#dx-parts-out"));
  await ev(`(()=>{const s=document.querySelector('${X} select[aria-label="Rows per page"]');s.value="20";s.dispatchEvent(new Event("change",{bubbles:true}))})()`);
  await page.sleep(100);
  ok((await text("#dx-parts-out")).endsWith("page 1 · size 20") && (await text(`${X} [data-page]`)) == "Page 1 of 5", "DataTablePagination alone: twenty a page writes the size and goes to page 1 of 5", await text("#dx-parts-out"));
  const xBtn = `[...document.querySelectorAll('${X} button')].find(b=>b.textContent.trim()=="Columns")`;
  await click(xBtn);
  await page.sleep(150);
  await click(`(${xBtn}).nextElementSibling.querySelector('[role=menuitemcheckbox]')`);
  ok((await text("#dx-parts-out")).includes("hidden: status ·"), "DataTableViewOptions alone writes the page's hidden list", await text("#dx-parts-out"));
  await key("Escape");

  // A phone's width: nothing wider than the window; the table scrolls in its own box.
  await page.size(390, 800);
  await page.sleep(200);
  ok((await ev(`document.documentElement.scrollWidth<=390`)), "at 390 wide the page does not scroll sideways", await ev(`document.documentElement.scrollWidth`));
  ok(await ev(`(()=>{const b=document.querySelector('${T} table').parentElement;return b.scrollWidth>b.clientWidth&&b.getBoundingClientRect().right<=390})()`), "at 390 wide the table scrolls sideways inside its own box");
  if (process.env.SHOT) await page.shot(process.env.SHOT + "-phone.png");
  await page.size(1200, 900);
  await page.sleep(100);
  return out;
};

// ==== The page: its scheme button, and a phone's width ====
const whole = async (page) => {
  const out = [];
  const ok = (what, pass, got) => out.push((pass ? "ok " : "WRONG ") + what + (pass || got === undefined ? "" : ` (got ${JSON.stringify(got)})`));
  await page.size(1200, 900);
  await page.eval(`scrollTo(0, 0)`);
  await page.sleep(150);
  const secs = await page.eval(`[...document.querySelectorAll('[id^="sec-"] > h2')].map(h=>h.textContent)`);
  ok("page: a section with a heading for each of the 24", secs.length == 24 && secs[0] == "Accordion" && secs[23] == "Dropdown Menu", secs);
  const colours = `getComputedStyle(document.querySelector('#my-card')).backgroundColor+" / "+getComputedStyle(document.querySelector('#sec-button h2')).color+" / "+getComputedStyle(document.querySelector('#my-card')).borderTopColor`;
  const first = await page.eval(colours);
  await page.click("#scheme");
  await page.sleep(200);
  const second = await page.eval(colours);
  ok("page: the scheme button turns the page, the words and the lines to the other scheme", first.split(" / ").every((c, i) => c != second.split(" / ")[i]), [first, second]);
  await page.click("#scheme");
  await page.sleep(150);
  ok("page: and back", (await page.eval(colours)) == first);
  await page.size(390, 800);
  await page.sleep(300);
  const wide = await page.eval(`(()=>{const w=document.documentElement.clientWidth;const bad=[...document.querySelectorAll('[id^="sec-"]')].filter(s=>s.getBoundingClientRect().right>w+1).map(s=>s.id);return [document.documentElement.scrollWidth<=w+1,bad]})()`);
  ok("page: at a phone's width (390) nothing is wider than the window", wide[0] && wide[1].length == 0, wide);
  await page.size(1200, 900);
  await page.sleep(150);
  return out;
};

export default async (page) => {
  const only = (process.env.ONLY || "").split(",").filter(Boolean);
  const all = [];
  for (const [name, part] of [["chart", chart], ["plain", plain], ["menus", menus], ["dates", dates], ["page", whole]]) {
    if (only.length && !only.includes(name)) continue;
    try {
      all.push(...(await part(page)));
    } catch (e) {
      all.push(`WRONG ${name}: the test stopped: ${e.message.split("\n")[0]}`);
    }
  }
  return all;
};
