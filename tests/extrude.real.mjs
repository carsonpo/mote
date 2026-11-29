// tests/extrude/app.mote: `three.extrude` (an outline pushed up) in `canvas scene=`, drawn plain and lit.
//   mote build tests/extrude/app.mote --out tests/out/extrude --single
//   GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node tests/real.mjs tests/out/extrude/index.html tests/extrude.real.mjs
// What is drawn is read back off the canvas. RAW=1 prints the numbers the checks go by.
export default async (page) => {
  const out = [];
  const raw = (...a) => process.env.RAW && out.push("  raw: " + a.join(" "));
  await page.size(900, 640);
  await page.sleep(600);
  const ev = (js) => page.eval(js);
  // __at: where a point in space is on the canvas. __hit: the id of what is under it. __px: the pixel there.
  // __row: the pixels along a line in space, one a canvas pixel.
  await ev(`window.__c = document.getElementById("c");
    window.__at = (x,y,z) => {const c=__c,k=c.bx.cam(),m=(a,v)=>[0,1,2,3].map(r=>a[r]*v[0]+a[4+r]*v[1]+a[8+r]*v[2]+a[12+r]*v[3]),p=m(k.P,m(k.V,[x,y,z,1])),r=c.getBoundingClientRect();return {clientX:r.left+(p[0]/p[3]+1)/2*r.width,clientY:r.top+(1-p[1]/p[3])/2*r.height}};
    window.__hit = (x,y,z) => {const h=__c.bx.hit(__at(x,y,z));return h?h.id:"nothing"};
    window.__read = (o) => {const c=__c,r=c.getBoundingClientRect(),g=c.getContext("webgl2"),b=new Uint8Array(4);g.readPixels(Math.round((o.clientX-r.left)*c.width/r.width),Math.round(c.height-(o.clientY-r.top)*c.height/r.height),1,1,g.RGBA,g.UNSIGNED_BYTE,b);return [...b]};
    window.__px = (x,y,z) => __read(__at(x,y,z));
    window.__row = (a,b) => {const p=__at(...a),q=__at(...b),n=Math.ceil(Math.hypot(q.clientX-p.clientX,q.clientY-p.clientY)*__c.width/__c.getBoundingClientRect().width),o=[];for(let i=0;i<=n;i++)o.push(__read({clientX:p.clientX+(q.clientX-p.clientX)*i/n,clientY:p.clientY+(q.clientY-p.clientY)*i/n}));return o}; 1`);
  const hit = (x, y, z) => ev(`__hit(${x},${y},${z})`);
  const px = (x, y, z) => ev(`__px(${x},${y},${z})`);
  const row = (a, b) => ev(`__row(${JSON.stringify(a)},${JSON.stringify(b)})`);
  const kind = (p) => (p[3] < 10 ? "clear" : p[0] > p[1] * 1.4 && p[0] > p[2] * 1.4 ? "red" : p[1] > p[0] && p[1] > p[2] ? "green" : p[2] > p[0] + 12 ? "blue" : p[0] > p[2] + 40 ? "wood" : "grey");
  // How far apart the pixels of a row are: the biggest step between two neighbours, and between any two.
  const spread = (pixels) => {
    let step = 0, lo = 255, hi = 0;
    pixels.forEach((p, i) => { for (let k = 0; k < 3; k++) { if (i) step = Math.max(step, Math.abs(p[k] - pixels[i - 1][k])); } lo = Math.min(lo, p[0]); hi = Math.max(hi, p[0]); });
    return { step, range: hi - lo, n: pixels.length };
  };
  const darkest = (pixels) => Math.min(...pixels.map((p) => (p[3] < 10 ? 255 : p[0])));
  // The wedge: its mesh stretches x by 1.5, its group turns it 30 degrees about z and sets it at -110, 30, 15.
  const wedge = (x, y, z) => { const a = Math.PI / 6; return [-110 + x * 1.5 * Math.cos(a) - y * Math.sin(a), 30 + x * 1.5 * Math.sin(a) + y * Math.cos(a), z]; };

  out.push("things drawn: " + (await ev(`__c.bx.n`)) + " (the eight that are no shape draw nothing)");
  out.push("the L: over one arm " + (await hit(15, 60, 40)) + ", over the other " + (await hit(60, 15, 40)) + ", on the floor of its notch " + (await hit(75, 75, 0)));
  out.push("the wedge, turned and stretched: on its top " + (await hit(...wedge(10, 10, 30))) + ", past its long side (inside its bounds) " + (await hit(...wedge(27, 30, 0))) + ", by its far corner " + (await hit(...wedge(37, 1, 30))));
  out.push("the glass: on its top " + (await hit(130, -80, 50)) + ", in its notch " + (await hit(130, -45, 0)));
  out.push("the top with a hole: on its rim " + (await hit(-60, -125, 4)) + ", through the hole " + (await hit(-30, -125, 0)));
  // Hover names it and gives its bounding size; a press picks.
  const over = async (p, types) => {
    const at = await ev(`__at(${p.join(",")})`);
    await ev(`(()=>{const o=${JSON.stringify(at)};for(const t of ${JSON.stringify(types)})__c.dispatchEvent(new PointerEvent(t,{bubbles:true,pointerId:1,...o}))})()`);
    await page.sleep(100);
  };
  await over([15, 60, 40], ["pointermove"]);
  const title1 = await ev(`__c.title`);
  await over(wedge(10, 10, 30), ["pointermove"]);
  out.push("hover: " + JSON.stringify(title1) + ", " + JSON.stringify(await ev(`__c.title`)));
  await over([15, 60, 40], ["pointerdown", "pointerup"]);
  const pick1 = await ev(`document.getElementById("picked").textContent`);
  await over([75, 75, 0], ["pointerdown", "pointerup"]);
  out.push("a press on the L: " + pick1 + "; in its notch: " + (await ev(`document.getElementById("picked").textContent`)));

  // The plain drawing.
  out.push("plain: L " + kind(await px(15, 60, 40)) + " and " + kind(await px(60, 15, 40)) + ", its notch " + kind(await px(75, 75, 0)) + "; wedge " + kind(await px(...wedge(10, 10, 30))) + ", past its long side " + kind(await px(...wedge(27, 30, 0))) + "; glass " + kind(await px(130, -80, 50)) + "; top " + kind(await px(-60, -125, 4)) + ", its hole " + kind(await px(-30, -125, 0)));
  // A flat top is one colour from side to side: no line where its triangles meet.
  const flat = async (name, a, b) => { const s = spread(await row(a, b)); raw(name, JSON.stringify(s)); return name + " " + (s.n > 20 && s.range <= 2 ? "one colour" : "NOT one colour: " + JSON.stringify(s)); };
  out.push("plain, across the tops: " + [await flat("L along x", [4, 15, 40], [86, 15, 40]), await flat("L along y", [15, 4, 40], [15, 86, 40]), await flat("L corner to corner", [3, 3, 40], [28, 87, 40]), await flat("glass", [3, 12, 50].map((v, i) => v + [100, -90, 0][i]), [57, 12, 50].map((v, i) => v + [100, -90, 0][i])), await flat("top round the hole", [-65, -145, 4], [25, -145, 4])].join("; "));
  // The true edges are drawn (the L's are dark): the notch's edge on the top, the upright in the notch's corner.
  const edge1 = darkest(await row([60, 26, 40], [60, 34, 40])), edge2 = darkest(await row([30, 37, 20], [37, 30, 20])), inner = darkest(await row([4, 15, 40], [86, 15, 40]));
  raw("edges", edge1, edge2, inner);
  out.push("plain, the L's edges: where the top meets the notch " + (edge1 < 100) + ", the upright in the notch's corner " + (edge2 < 100) + ", none across the top " + (inner > 150));
  const noEdge = darkest(await row([-60, -146, 4], [-60, -152, 4]));
  raw("top edge", noEdge);
  out.push("plain, edges: false: the top's rim has no line " + (noEdge > 100));
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/extrude-plain.png");

  // The lit picture.
  await ev(`document.getElementById("real").click()`);
  let done = "";
  for (let i = 0; i < 600 && !done.includes('"done"'); i++) { await page.sleep(100); done = await ev(`document.getElementById("said").textContent`); }
  out.push("the lit picture: " + (done.includes('"done"') ? "done, " + JSON.parse(done).samples + " samples" : "NOT DONE: " + done));
  const light = (p) => (p[0] + p[1] + p[2]) / 3;
  const floor = async (x, y) => { const p = await px(x, y, 0); raw("floor", x, y, p.join(",")); return p[3] > 200 ? light(p) : -1; };
  out.push("lit: L " + kind(await px(15, 60, 40)) + ", wedge " + kind(await px(...wedge(10, 10, 30))) + ", top " + kind(await px(-60, -125, 4)) + ", the floor shows through its hole " + ((await px(-30, -125, 0))[3] > 200));
  // The sun is low behind the L: its shadow is an L, not its bounds'. (Shadows fall 28 along x and y for the 40 it is tall.)
  const sunlit = await floor(110, 110), inNotch = await floor(75, 75), pastCorner = await floor(100, 100), behindArm = await floor(100, 45), behindOther = await floor(45, 100), inCorner = await floor(45, 45);
  const lit = (v) => v > sunlit * 0.88, dark = (v) => v > 0 && v < sunlit * 0.8;
  out.push("lit, the L's shadow: sun in the notch " + lit(inNotch) + ", sun past where a box's corner would be " + lit(pastCorner) + ", shade behind each arm " + dark(behindArm) + " " + dark(behindOther) + ", shade in the notch's corner " + dark(inCorner));
  // The wedge's shadow ends at its long side.
  const wedgeShade = await floor(...wedge(8, 8, 0).map((v) => v + 25).slice(0, 2)), wedgeSun = await floor(...wedge(36, 36, 0).map((v) => v + 25).slice(0, 2));
  out.push("lit, the wedge's shadow: behind it " + dark(wedgeShade) + ", past its long side " + lit(wedgeSun));
  // Its top faces the sun and its long side (turned and stretched with it) faces away.
  const wedgeTop = light(await px(...wedge(10, 10, 30))), wedgeSide = light(await px(...wedge(20, 26.6, 15)));
  raw("wedge top, side", wedgeTop, wedgeSide);
  out.push("lit, the wedge: its top is in the sun and its long side is not " + (wedgeSide < wedgeTop * 0.7));
  // The glass lets the sun through, dimmed.
  const through = await px(180, -50, 0), shade = light(through);
  raw("glass shadow", through.join(","));
  out.push("lit, the glass: its shadow is light let through, tinted " + (shade > sunlit * 0.8 && shade < sunlit * 0.99 && through[2] > through[0] + 8));
  // No seam: a row of pixels across a top is smooth, on the L and through the glass.
  const smooth = async (name, a, b, most) => { const s = spread(await row(a, b)); raw(name, JSON.stringify(s)); return name + " " + (s.n > 20 && s.step <= most && s.range <= most * 2 ? "smooth" : "NOT smooth: " + JSON.stringify(s)); };
  out.push("lit, across the tops: " + [await smooth("L along x", [4, 15, 40], [86, 15, 40], 16), await smooth("L along y", [15, 4, 40], [15, 86, 40], 16), await smooth("glass", [118, -78, 50], [156, -78, 50], 16), await smooth("top round the hole", [-65, -145, 4], [25, -145, 4], 16)].join("; "));
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/extrude-real.png");
  return out;
};
