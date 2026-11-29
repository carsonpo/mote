// Every chart of the kit, and what the pointer, the keyboard and the program do to one
// (tests/charts/app.mote). A chart is recorded as what it drew, by `el.chartMarks()`: its
// operations (how many of each, of which paint), the words on its axes, its labels and its
// legend. No pixels: the same drawing on another screen is the same record.
const settle = async (page, sel) => {
  let was = "";
  for (let i = 0; i < 40; i++) {
    const now = await page.eval(`JSON.stringify(document.querySelector(${JSON.stringify(sel)})?.chartMarks?.() ?? null)`);
    if (now != "null" && now == was) return JSON.parse(now);
    was = now;
    await page.sleep(80);
  }
  return JSON.parse(was);
};
const brief = (d) => {
  if (!d) return "nothing drawn";
  const ops = d.marks.map((m) => `${m.op}:${m.paint}×${m.n}`).join(" ");
  const few = (xs) => (xs.length > 8 ? [...xs.slice(0, 4), "…", ...xs.slice(-2)] : xs).join("; ") + ` (${xs.length})`;
  return `${d.kind} | ${ops} | x ${few(d.ticks.x)} | y ${few(d.ticks.y)}${d.ticks.right.length ? " | right " + few(d.ticks.right) : ""}${d.labels.length ? " | labels " + few(d.labels) : ""}${d.legend.length ? " | legend " + d.legend.join("; ") : ""}`;
};
export default async (page) => {
  const out = [];
  const ok = (what, pass, got) => out.push((pass ? "ok " : "WRONG ") + what + (pass || got === undefined ? "" : ` (got ${JSON.stringify(got)})`));
  await page.size(920, 900);
  // Every chart, once it has drawn.
  const ids = await page.eval(`[...document.querySelectorAll("[data-chart]")].map(e => e.id || e.closest("[id]")?.id || "?")`);
  for (let i = 0; i < 100; i++) {
    if (await page.eval(`[...document.querySelectorAll("[data-chart]")].every(e => e.chartMarks())`)) break;
    await page.sleep(100);
  }
  for (const id of [...new Set(ids)]) {
    if (id.startsWith("i-")) continue;
    await page.eval(`document.getElementById(${JSON.stringify(id)}).scrollIntoView({block: "center"})`);
    const own = await page.eval(`document.getElementById(${JSON.stringify(id)}).matches("[data-chart]")`);
    out.push(`${id}: ${brief(await settle(page, own ? "#" + id : `#${id} [data-chart]`))}`);
  }
  // Each is an image with a name, described, and its numbers are in a table.
  const named = await page.eval(`[...document.querySelectorAll("[data-chart]")].every(e => { const b = e.querySelector("[data-chart-plot]"); return b.getAttribute("role") == "img" && b.getAttribute("aria-label") && document.getElementById(b.getAttribute("aria-describedby")).textContent && e.querySelector("[data-chart-table] table") })`);
  ok("every chart is role=img with a name, a description and a table of its numbers", named);

  // ---- the pointer, the keyboard, the program ----
  const Z = "#i-zoom";
  await page.eval(`document.querySelector("${Z}").scrollIntoView({block: "center"})`);
  await page.sleep(200);
  const box = (sel) => page.eval(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height}})()`);
  const said = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)}).textContent`);
  const mouse = (type, x, y, more = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", ...more });
  let b = await box(`${Z} [data-chart-plot]`);
  await mouse("mouseMoved", b.x + b.w / 2, b.y + b.h / 2);
  await page.sleep(250);
  const tipText = await page.eval(`document.querySelector("${Z} [data-chart-tip]").innerText.replace(/\\s+/g, " ")`);
  ok("tooltip: shared along x, both series at once", /Price [\d.]+ Index [\d.]+$/.test(tipText), tipText);
  // Ctrl and the wheel zoom in about the pointer; the view is written back to `range`.
  await mouse("mouseWheel", b.x + b.w / 2, b.y + b.h / 2, { deltaX: 0, deltaY: -100, modifiers: 2 });
  await page.sleep(400);
  let r = JSON.parse((await said("#i-range")).slice(6));
  ok("zoom: the wheel with Ctrl narrows the view to about a third, and `range` follows", Array.isArray(r) && r[1] - r[0] > 500 && r[1] - r[0] < 900 && r[0] > 300 && r[1] < 1700, r);
  const before = (await settle(page, Z)).ticks.x;
  // A drag pans.
  await mouse("mousePressed", b.x + b.w / 2, b.y + b.h / 2, { clickCount: 1 });
  for (let i = 1; i <= 10; i++) { await mouse("mouseMoved", b.x + b.w / 2 - i * 20, b.y + b.h / 2); await page.sleep(20); }
  await mouse("mouseReleased", b.x + b.w / 2 - 200, b.y + b.h / 2, { clickCount: 1 });
  await page.sleep(400);
  const r2 = JSON.parse((await said("#i-range")).slice(6));
  ok("pan: a drag to the left moves the view to the right by as much", r2[0] > r[0] + 50 && Math.abs((r2[1] - r2[0]) - (r[1] - r[0])) < 1, [r, r2]);
  ok("pan: the axis says the new place", JSON.stringify((await settle(page, Z)).ticks.x) != JSON.stringify(before));
  // A double press shows all again.
  await mouse("mousePressed", b.x + b.w / 2, b.y + b.h / 2, { clickCount: 1 });
  await mouse("mouseReleased", b.x + b.w / 2, b.y + b.h / 2, { clickCount: 1 });
  await mouse("mousePressed", b.x + b.w / 2, b.y + b.h / 2, { clickCount: 2 });
  await mouse("mouseReleased", b.x + b.w / 2, b.y + b.h / 2, { clickCount: 2 });
  await page.sleep(400);
  ok("double press: the whole again, and `range` is none", (await said("#i-range")) == "range null", await said("#i-range"));
  // The program sets the view.
  await page.click("#i-set");
  await page.sleep(500);
  const set = (await settle(page, Z)).ticks.x.map(Number);
  ok("range set by the page: the axis runs from 500 to 600", set.length > 2 && set[0] >= 500 && set[set.length - 1] <= 600, set);
  await page.click("#i-all");
  await page.sleep(300);
  // A press on a point is `pick`.
  b = await box(`${Z} [data-chart-plot]`);
  const line = (await settle(page, Z)).marks.find((m) => m.op == "path" && m.paint == "series 0");
  const p0 = line.items[Math.floor(line.items.length / 2)];
  await mouse("mousePressed", b.x + p0[0], b.y + p0[1], { clickCount: 1 });
  await mouse("mouseReleased", b.x + p0[0], b.y + p0[1], { clickCount: 1 });
  await page.sleep(300);
  ok("pick: a press on the line hands the page its kind, series and row", /^pressed line Price row \d+$/.test(await said("#i-pressed")), await said("#i-pressed"));
  // The legend hides a series and shows it again; `hidden` follows.
  await page.click(`${Z} [data-series="1"]`);
  await page.sleep(400);
  let d = await settle(page, Z);
  ok("legend: a press hides Index: it is not drawn, its button is off, and `hidden` says [1]", !d.marks.some((m) => m.paint == "series 1") && (await said("#i-hidden")) == "hidden [1]" && (await page.eval(`document.querySelector('${Z} [data-series="1"]').getAttribute("aria-pressed")`)) == "false", [await said("#i-hidden")]);
  await page.click(`${Z} [data-series="1"]`);
  await page.sleep(400);
  d = await settle(page, Z);
  ok("legend: pressed again, it is back", d.marks.some((m) => m.paint == "series 1") && (await said("#i-hidden")) == "hidden []");
  ok("download: a PNG and a CSV button", (await page.eval(`[...document.querySelectorAll("${Z} [data-chart-plot] button")].map(b => b.textContent).join()`)) == "PNG,CSV");
  // The keyboard walks the points, and the tooltip's words are said.
  await page.eval(`document.querySelector("${Z} [data-chart-plot]").focus()`);
  await page.key("Home");
  await page.sleep(400);
  const first = await said(`${Z} [data-chart-said]`);
  await page.key("ArrowRight");
  await page.sleep(400);
  const second = await said(`${Z} [data-chart-said]`);
  ok("keyboard: Home goes to the first point and → to the next, each said with both series", /^0: Price [\d.]+, Index [\d.]+$/.test(first) && second != first && /^\d+: Price/.test(second), [first, second]);
  await page.key("ArrowDown");
  await page.sleep(150);
  ok("keyboard: ↓ says the next series at that point", /: Index [\d.]+$/.test(await said(`${Z} [data-chart-said]`)), await said(`${Z} [data-chart-said]`));
  ok("keyboard: the focus is shown", (await page.eval(`getComputedStyle(document.querySelector("${Z} [data-chart-plot]")).boxShadow`)) != "none");
  await page.key("Escape");
  await page.eval(`document.activeElement.blur()`);
  // A brush picks a range.
  await page.eval(`document.querySelector("#i-brush").scrollIntoView({block: "center"})`);
  await page.sleep(200);
  b = await box("#i-brush [data-chart-plot]");
  const plot = (await settle(page, "#i-brush")).plot;
  const xAt = (f) => b.x + plot[0] + plot[2] * f;
  await mouse("mousePressed", xAt(0.25), b.y + b.h / 2, { clickCount: 1 });
  for (let i = 1; i <= 8; i++) { await mouse("mouseMoved", xAt(0.25 + i * 0.25 / 8), b.y + b.h / 2); await page.sleep(15); }
  await mouse("mouseReleased", xAt(0.5), b.y + b.h / 2, { clickCount: 1 });
  await page.sleep(300);
  const picked = JSON.parse((await said("#i-picked")).slice(7));
  ok("brush: a drag over the second quarter picks about 500 to 1000", Array.isArray(picked) && Math.abs(picked[0] - 500) < 30 && Math.abs(picked[1] - 1000) < 30, picked);
  await mouse("mousePressed", xAt(0.8), b.y + b.h / 2, { clickCount: 1 });
  await mouse("mouseReleased", xAt(0.8), b.y + b.h / 2, { clickCount: 1 });
  await page.sleep(300);
  ok("brush: a press elsewhere lets it go", (await said("#i-picked")) == "picked null", await said("#i-picked"));
  // Two charts of one group share the pointer and the view.
  await page.eval(`document.querySelector("#i-g1").scrollIntoView({block: "start"})`);
  await page.sleep(200);
  b = await box("#i-g1 [data-chart-plot]");
  await mouse("mouseMoved", b.x + b.w * 0.1, b.y + b.h / 2);
  await page.sleep(400);
  const other = await page.eval(`(()=>{const t=document.querySelector("#i-g2 [data-chart-tip]");return t.style.display == "block" ? t.innerText.replace(/\\s+/g, " ") : ""})()`);
  ok("group: the pointer over one shows the other's tooltip at the same x", /^\d+ w [\d.]+$/.test(other), other);
  const g2Before = (await settle(page, "#i-g2")).ticks.x.join();
  await mouse("mouseWheel", b.x + b.w * 0.1, b.y + b.h / 2, { deltaX: 0, deltaY: -120, modifiers: 2 });
  await page.sleep(500);
  ok("group: a zoom in one is a zoom in the other", (await settle(page, "#i-g2")).ticks.x.join() != g2Before);
  await mouse("mouseMoved", 2, 2);
  // Light and dark: the colours are the page's own in each.
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
  await page.sleep(300);
  const light = (await settle(page, "#c-line")).colours.join("|");
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
  await page.sleep(300);
  const dark = (await settle(page, "#c-line")).colours.join("|");
  await page.send("Emulation.setEmulatedMedia", { features: [] });
  ok("light and dark: the series' colours are read again when the scheme changes", light != dark && light.startsWith("rgb(42, 120, 214)") && dark.startsWith("rgb(57, 135, 229)"), [light, dark]);
  return out;
};
