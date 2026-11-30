// tests/textures/app.mote: pictures on materials (`map`, `mapSize`, `grain`, `sides`), drawn plain and lit.
//   mote build tests/textures/app.mote --out tests/out/textures --single
//   GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node tests/real.mjs tests/out/textures/index.html tests/textures.real.mjs
// What is drawn is read back off the canvas. RAW=1 prints the numbers the checks go by.
export default async (page) => {
  const out = [];
  const raw = (...a) => process.env.RAW && out.push("  raw: " + a.join(" "));
  await page.size(1100, 900);
  const ev = (js) => page.eval(js);
  // __at: where a point in space is on a canvas. __px: the pixel there (the mean of a square 2r + 1 wide).
  // __run: along a line in space, the canvas pixels at which red turns to blue or blue to red.
  await ev(`window.__c = document.getElementById("c");
    window.__at = (c,x,y,z) => {const k=c.bx.cam(),m=(a,v)=>[0,1,2,3].map(r=>a[r]*v[0]+a[4+r]*v[1]+a[8+r]*v[2]+a[12+r]*v[3]),p=m(k.P,m(k.V,[x,y,z,1])),r=c.getBoundingClientRect();return {clientX:r.left+(p[0]/p[3]+1)/2*r.width,clientY:r.top+(1-p[1]/p[3])/2*r.height}};
    window.__read = (c,o,rad) => {const r=c.getBoundingClientRect(),g=c.getContext("webgl2"),n=2*rad+1,b=new Uint8Array(4*n*n);g.readPixels(Math.round((o.clientX-r.left)*c.width/r.width)-rad,Math.round(c.height-(o.clientY-r.top)*c.height/r.height)-rad,n,n,g.RGBA,g.UNSIGNED_BYTE,b);const s=[0,0,0,0];b.forEach((v,i)=>s[i%4]+=v);return s.map(v=>Math.round(v/n/n))};
    window.__px = (id,x,y,z,rad) => {const c=document.getElementById(id);return __read(c,__at(c,x,y,z),rad||0)};
    window.__run = (a,b) => {const c=__c,p=__at(c,...a),q=__at(c,...b),n=Math.round(q.clientX-p.clientX),o=[];let was=0;for(let i=0;i<=n;i++){const v=__read(c,{clientX:p.clientX+i,clientY:p.clientY},0),now=v[0]>v[2]+40?1:v[2]>v[0]+40?2:0;if(now&&was&&now!=was)o.push(i);if(now)was=now}return o};
    window.__saved = null; HTMLAnchorElement.prototype.click = function(){ window.__saved = this.href }; 1`);
  const kind = (p) => (p[3] < 10 ? "clear" : p[0] > p[2] + 60 && p[0] > p[1] + 40 ? "red" : p[2] > p[0] + 60 ? "blue" : p[1] > p[0] + 30 && p[1] > p[2] + 30 ? "green" : "other");
  const px = (x, y, z, rad = 0, id = "c") => ev(`__px("${id}",${x},${y},${z},${rad})`);
  const said = () => ev(`document.getElementById("said").textContent`);
  const heard = async () => (await ev(`document.getElementById("heard").textContent`)).split("\n").filter(Boolean).map((l) => JSON.parse(l));
  const near = (a, b, by) => a.slice(0, 3).every((v, i) => Math.abs(v - b[i]) <= by);
  // Wait for the pictures: the last `materials` event says `ready`.
  const ready = async () => { for (let i = 0; i < 100; i++) { const h = (await heard()).filter((e) => e.phase == "materials").pop(); if (h && h.ready) return h; await page.sleep(100); } return {}; };
  const first = await ready();
  await page.sleep(200);
  out.push("the pictures: " + first.loaded + " loaded of " + first.of + ", " + first.failed + " not to be had (" + first.error + ")");
  out.push("things drawn: " + (await ev(`__c.bx.n`)));

  // The front, head on: x across, z up, the things' fronts at y = 0. Each place is [name, x, z] from a thing's lower left corner.
  const front = [
    ["big top left", 50, 350, "red"], ["big, one square right", 150, 350, "blue"], ["big, one down", 50, 250, "blue"], ["big bottom left", 50, 50, "blue"], ["big, beside it", 150, 50, "red"], ["big, two squares right of top left", 250, 350, "red"],
    ["small bottom left", 450 + 50, 50, "blue"], ["small, beside it", 450 + 150, 50, "red"],
    ["stretched top left", 450 + 75, 150 + 75, "red"], ["stretched top right", 450 + 225, 150 + 75, "blue"], ["stretched bottom left", 450 + 75, 150 + 25, "blue"], ["stretched bottom right", 450 + 225, 150 + 25, "red"],
    ["grain z, top", 900, 150, "red"], ["grain z, top, to the left", 850, 150, "red"], ["grain z, bottom", 900, 50, "blue"],
    ["grain x, left", 1050 + 50, 100, "blue"], ["grain x, left, higher", 1050 + 50, 160, "blue"], ["grain x, right", 1050 + 150, 100, "red"],
    ["turned 90, left", 800 + 50, 350, "red"], ["turned 90, right", 800 + 150, 350, "blue"],
    ["moved 50, top at 25", 1050 + 25, 250 + 150, "blue"], ["moved 50, top at 75", 1050 + 75, 250 + 150, "red"],
    ["no picture to be had", 1500, 50, "green"],
    ["shelf, its side", 150, 480, "green"], ["banded shelf, its side top left", 350 + 25, 450 + 75, "red"], ["banded, beside it", 350 + 75, 450 + 75, "blue"], ["banded, below it", 350 + 25, 450 + 25, "blue"],
    ["faces x, its side", 750, 500, "green"],
    ["L, its side, upper half", 850 + 150, 450 + 75, "red"], ["L, its side, lower half", 850 + 150, 450 + 25, "blue"],
    ["L with grain x, its side at 25", 1200 + 25, 500, "blue"], ["L with grain x, its side at 75", 1200 + 75, 500, "red"],
  ];
  const plan = [
    ["shelf top, left middle", 50, 150, 510, "red"], ["shelf top, middle", 150, 150, 510, "blue"], ["shelf top, bottom left", 50, 50, 510, "blue"],
    ["banded top, bottom left", 350 + 50, 50, 550, "blue"], ["banded top, beside it", 350 + 150, 50, 550, "red"],
    ["faces x, its top (a side)", 750, 150, 550, "green"],
    ["L cap, left middle", 850 + 50, 150, 550, "red"], ["L cap, bottom left", 850 + 50, 50, 550, "blue"], ["L cap, beside it", 850 + 150, 50, 550, "red"],
  ];
  const see = async (places, rad) => {
    const got = [];
    for (const p of places) { const at = p.length == 4 ? [p[1], 0, p[2]] : [p[1], p[2], p[3]]; const v = await px(...at, rad); raw(p[0], v.join(",")); got.push([p[0], kind(v), p[p.length - 1]]); }
    return got;
  };
  const say = (got) => { const wrong = got.filter((g) => g[1] != g[2]); return got.length - wrong.length + " of " + got.length + " as they should be" + (wrong.length ? ": NOT " + wrong.map((g) => g[0] + " (" + g[1] + ", should be " + g[2] + ")").join("; ") : ""); };
  const plainFront = await see(front, 0);
  out.push("plain, from the front: " + say(plainFront));
  // The picture's colours are the colours themselves: a red square against a box of that red, a blue against that blue.
  const [redCell, redBox, blueCell, blueBox, tinted] = [await px(50, 0, 350), await px(1350, 0, 50), await px(150, 0, 350), await px(1350, 0, 200), await px(1350, 0, 350)];
  raw("cells", redCell.join(","), redBox.join(","), blueCell.join(","), blueBox.join(","), tinted.join(","));
  out.push("plain, the picture's red against a box of that red: within 2 " + near(redCell, redBox, 2) + "; its blue: " + near(blueCell, blueBox, 2) + "; tinted #808080, the blue is half as bright: " + near(tinted, blueBox.map((v) => v * 128 / 255), 3));
  // The same size on both panels: where red turns to blue along the bottom row, from each one's left edge.
  const runBig = await ev(`__run([0,0,50],[400,0,50])`), runSmall = await ev(`__run([450,0,50],[650,0,50])`);
  raw("runs", JSON.stringify(runBig), JSON.stringify(runSmall));
  out.push("a square of the checker on the large panel and on the small one: the first edge is " + runBig[0] + " and " + runSmall[0] + " pixels from the left (100 in the scene is " + Math.round(100 * 400 / 700) + ")");
  // A press picks as before; the title names.
  const press = async (x, y, z, types) => { const at = await ev(`__at(__c,${x},${y},${z})`); await ev(`(()=>{const o=${JSON.stringify(at)};for(const t of ${JSON.stringify(types)})__c.dispatchEvent(new PointerEvent(t,{bubbles:true,pointerId:1,...o}))})()`); await page.sleep(100); };
  await press(200, 0, 200, ["pointermove"]);
  const title = await ev(`__c.title`);
  await press(200, 0, 200, ["pointerdown", "pointerup"]);
  out.push("hover and a press on the large panel: " + JSON.stringify(title) + ", " + (await ev(`document.getElementById("picked").textContent`)));
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/textures-front.png");

  // `canvas boxes=`: a panel, and a rail whose sides are green.
  const box = (x, z) => px(x, 0, z, 0, "b");
  out.push("canvas boxes=: the panel " + [kind(await box(50, 150)), kind(await box(150, 150)), kind(await box(50, 50))].join(", ") + "; the rail's side " + kind(await box(200, 275)));

  // From above.
  await ev(`document.getElementById("plan").click()`);
  await page.sleep(300);
  const plainPlan = await see(plan, 0);
  out.push("plain, from above: " + say(plainPlan));
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/textures-plan.png");

  // The lit picture, from above and then from the front: the same colour at every place, and the checker's edges on the same pixels.
  // (Each render says `done` once: a new one is waited for.)
  const dones = async () => (await heard()).filter((e) => e.phase == "done");
  const lit = async () => { const had = (await dones()).length; let now = []; for (let i = 0; i < 900 && now.length <= had; i++) { await page.sleep(100); now = await dones(); } return now.length > had ? "done, " + now.pop().samples + " samples" : "NOT DONE: " + (await said()); };
  let wait = lit();
  await ev(`document.getElementById("real").click()`);
  out.push("lit, from above: " + (await wait) + "; " + say(await see(plan, 2)));
  await ev(`document.getElementById("plain").click()`);
  await ev(`document.getElementById("front").click()`);
  await page.sleep(300);
  const edgesPlain = await ev(`__run([0,0,150],[400,0,150])`);
  wait = lit();
  await ev(`document.getElementById("real").click()`);
  out.push("lit, from the front: " + (await wait) + "; " + say(await see(front, 2)));
  const edgesLit = await ev(`__run([0,0,150],[400,0,150])`);
  raw("edges", JSON.stringify(edgesPlain), JSON.stringify(edgesLit));
  out.push("the checker's edges along a row of the large panel, plain and lit: " + edgesPlain.length + " and " + edgesLit.length + ", none more than a pixel apart " + (edgesPlain.length == edgesLit.length && edgesPlain.every((v, i) => Math.abs(v - edgesLit[i]) <= 1)));
  const [litRed, litRedBox, litBlue, litBlueBox] = [await px(50, 0, 350, 4), await px(1350, 0, 50, 4), await px(150, 0, 350, 4), await px(1350, 0, 200, 4)];
  raw("lit cells", litRed.join(","), litRedBox.join(","), litBlue.join(","), litBlueBox.join(","));
  out.push("lit, the picture's red against a box of that red: within 12 " + near(litRed, litRedBox, 12) + "; its blue: " + near(litBlue, litBlueBox, 12));
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/textures-real.png");

  // The picture that is saved: the lit one, rendered whole, with the pictures in it.
  await ev(`document.getElementById("save").click()`);
  let saved = "";
  for (let i = 0; i < 900 && !saved.includes('"saved"'); i++) { await page.sleep(100); saved = await said(); }
  const file = await ev(`(async()=>{if(!__saved)return null;const i=new Image();i.src=__saved;await i.decode();const c=document.createElement("canvas");c.width=i.width;c.height=i.height;const g=c.getContext("2d");g.drawImage(i,0,0);const at=(x,z)=>{const o=__at(__c,x,0,z),r=__c.getBoundingClientRect();return [...g.getImageData(Math.round((o.clientX-r.left)*i.width/r.width)-2,Math.round((o.clientY-r.top)*i.height/r.height)-2,5,5).data].reduce((s,v,k)=>{s[k%4]+=v/25;return s},[0,0,0,0])};return [i.width,i.height,at(50,350),at(150,350),at(900,150),at(900,50)]})()`);
  out.push("saved: " + (saved.includes('"saved"') ? "a picture " + (file ? file[0] + " by " + file[1] + "; the large panel " + kind(file[2]) + ", " + kind(file[3]) + "; the stripes " + kind(file[4]) + " over " + kind(file[5]) : "that was not handed over") : "NOT SAVED: " + saved));

  // More pictures than there are layers: 130 where 128 fit. The last two are their colour, and `input` hears of it once.
  await ev(`document.getElementById("plain").click()`);
  const before = (await heard()).length;
  await ev(`document.getElementById("many").click()`);
  let last = {};
  for (let i = 0; i < 100 && !(last.phase == "materials" && last.ready && last.of == 128); i++) { await page.sleep(100); last = (await heard()).pop() || {}; }
  await page.sleep(200);
  const counts = {};
  for (let i = 0; i < 130; i++) { const k = kind(await px(40 + (i % 20) * 80, 0, 40 + Math.floor(i / 20) * 80)); counts[k] = (counts[k] || 0) + 1; }
  const limits = (await heard()).slice(before).filter((e) => e.phase == "limit");
  out.push("130 pictures: " + Object.keys(counts).sort().map((k) => counts[k] + " " + k).join(", ") + " (the last two: " + kind(await px(40 + 8 * 80, 0, 40 + 6 * 80)) + ", " + kind(await px(40 + 9 * 80, 0, 40 + 6 * 80)) + "); told " + limits.length + " time: " + JSON.stringify(limits[0]) + "; then " + JSON.stringify(last) + "; an extrusion beside them that wears nothing: " + kind(await px(1000, 0, 615)));
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/textures-many.png");
  // Back to the first scene: its pictures again, and nothing more said of the limit.
  await ev(`document.getElementById("things").click()`);
  await page.sleep(600);
  out.push("the first scene again: " + say(await see(front.slice(0, 6), 0)) + "; told of the limit " + (await heard()).slice(before).filter((e) => e.phase == "limit").length + " time in all");
  out.push("WebGL's errors, on the scene's canvas and the boxes': " + (await ev(`document.getElementById("c").getContext("webgl2").getError()`)) + ", " + (await ev(`document.getElementById("b").getContext("webgl2").getError()`)));
  return out;
};
