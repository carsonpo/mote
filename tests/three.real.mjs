// tests/three/app.mote: `canvas scene=` (meshes, groups, materials, lights, a camera).
//   mote build tests/three/app.mote --out tests/out/three --single
//   GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node tests/real.mjs tests/out/three/index.html tests/three.real.mjs
export default async (page) => {
  const out = [];
  await page.size(900, 640);
  await page.sleep(600);
  const ev = (js) => page.eval(js);
  out.push("things drawn: " + (await ev(`document.getElementById("c").bx.n`)));
  // Where a point in space is on the canvas (through the camera's own matrices), and what is hit there.
  await ev(`window.__at = (x,y,z) => {const c=document.getElementById("c"),k=c.bx.cam(),m=(a,v)=>[0,1,2,3].map(r=>a[r]*v[0]+a[4+r]*v[1]+a[8+r]*v[2]+a[12+r]*v[3]),p=m(k.P,m(k.V,[x,y,z,1])),r=c.getBoundingClientRect();return {clientX:r.left+(p[0]/p[3]+1)/2*r.width,clientY:r.top+(1-p[1]/p[3])/2*r.height}}; window.__hit = (x,y,z) => {const h=document.getElementById("c").bx.hit(__at(x,y,z));return h?h.id:"nothing"}; 1`);
  out.push("the eye is where the camera says: " + (await ev(`document.getElementById("c").bx.cam().eye.map(v=>Math.round(v)).join(",")`)));
  out.push("under the crate's middle: " + (await ev(`__hit(90,-60,15)`)));
  out.push("under the glass ball: " + (await ev(`__hit(-20,0,86)`)));
  out.push("under the lamp: " + (await ev(`__hit(30,10,80)`)));
  out.push("under the rug's near corner: " + (await ev(`__hit(-120,-90,0)`)));
  // The table is turned 25 degrees: its top's corner is where the turn puts it, and a leg stands under it.
  const turned = (x, y) => { const a = 25 * Math.PI / 180; return [x * Math.cos(a) - y * Math.sin(a), x * Math.sin(a) + y * Math.cos(a)]; };
  const [cx, cy] = turned(55, 30);
  out.push("on the turned table's top, near its corner: " + (await ev(`__hit(${cx},${cy},74)`)));
  const [lx, ly] = turned(52, -28);
  out.push("a leg, half way up: " + (await ev(`__hit(${lx},${ly},35)`)));
  out.push("beside the leg (through where an unturned leg would be): " + (await ev(`__hit(52,-28,35)`)));
  // A press picks.
  const at = await ev(`__at(90,-60,15)`);
  await ev(`(()=>{const c=document.getElementById("c"),o=${JSON.stringify(at)};for(const t of ["pointerdown","pointerup"])c.dispatchEvent(new PointerEvent(t,{bubbles:true,pointerId:1,...o}))})()`);
  await page.sleep(100);
  out.push("a press on the crate: " + (await ev(`document.getElementById("picked").textContent`)));
  // The group moves as one.
  await ev(`document.getElementById("lift").click()`);
  await page.sleep(150);
  out.push("lifted 20: the top is found 20 higher (" + (await ev(`__hit(0,0,94)`)) + "), the legs with it (" + (await ev(`__hit(${lx},${ly},55)`)) + ")");
  // Pixels of the plain drawing: the crate's red, the rug's green.
  const pixel = (x, y, z) => ev(`(()=>{const c=document.getElementById("c"),o=__at(${x},${y},${z}),r=c.getBoundingClientRect(),g=c.getContext("webgl2"),b=new Uint8Array(4);c.bx.cam();g.readPixels(Math.round((o.clientX-r.left)*c.width/r.width),Math.round(c.height-(o.clientY-r.top)*c.height/r.height),1,1,g.RGBA,g.UNSIGNED_BYTE,b);return [...b]})()`);
  const kind = (p) => (p[3] < 10 ? "clear" : p[0] > p[1] * 1.4 && p[0] > p[2] * 1.4 ? "red" : p[1] > p[0] && p[1] > p[2] ? "green" : Math.abs(p[0] - p[1]) < 30 && p[0] > 150 ? "pale" : "other");
  out.push("the plain drawing: crate " + kind(await pixel(90, -60, 31)) + ", rug " + kind(await pixel(-120, 80, 0)) + ", outside " + kind(await ev(`(()=>{const c=document.getElementById("c"),g=c.getContext("webgl2"),b=new Uint8Array(4);g.readPixels(2,2,1,1,g.RGBA,g.UNSIGNED_BYTE,b);return [...b]})()`)));
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/three-plain.png");
  // The other camera.
  await ev(`document.getElementById("far").click()`);
  await page.sleep(150);
  out.push("the far camera: eye " + (await ev(`document.getElementById("c").bx.cam().eye.map(v=>Math.round(v)).join(",")`)) + ", the crate still found (" + (await ev(`__hit(90,-60,15)`)) + ")");
  await ev(`document.getElementById("far").click()`);
  // The lit picture.
  await ev(`document.getElementById("real").click()`);
  let done = "";
  for (let i = 0; i < 400 && !done.includes('"done"'); i++) { await page.sleep(100); done = await ev(`document.getElementById("said").textContent`); }
  out.push("the lit picture: " + (done.includes('"done"') ? "done, " + JSON.parse(done).samples + " samples" : "NOT DONE: " + done));
  const lit = async (x, y, z) => kind(await pixel(x, y, z));
  out.push("lit: crate " + (await lit(90, -60, 31)) + ", rug " + (await lit(-120, 80, 0)) + "; the floor is drawn beside the rug: " + ((await pixel(-170, -130, 0))[3] > 200));
  out.push("the lamp glows (near white): " + (await pixel(30, 10, 100)).slice(0, 3).every((v) => v > 200));
  if (process.env.SHOTS) await page.shot(process.env.SHOTS + "/three-real.png");
  return out;
};
