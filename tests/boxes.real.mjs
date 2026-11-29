// `canvas boxes=`: what is drawn is read back off the canvas (a red pixel
// where the red box is), from four sides; a press picks the box under it.
export default async (page) => {
  const out = [];
  await page.size(700, 500);
  await page.sleep(400);
  const px = (x, y) => page.eval(`(()=>{const c=document.querySelector('#c'),g=c.getContext('webgl2'),r=c.width/c.clientWidth,b=new Uint8Array(4);g.readPixels(Math.round(${x}*r),Math.round((c.clientHeight-${y})*r),1,1,g.RGBA,g.UNSIGNED_BYTE,b);return b[3]==0?"clear":(b[0]>b[2]+40?"red":(b[2]>b[0]+40?"blue":"grey"))})()`);
  const press = async (x, y) => {
    const r = await page.eval(`(()=>{const r=document.querySelector('#c').getBoundingClientRect();return [r.x,r.y]})()`);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: r[0] + x, y: r[1] + y, button: "left", buttons: type == "mousePressed" ? 1 : 0, clickCount: 1 });
    await page.sleep(80);
    return page.eval(`document.querySelector('#picked').textContent`);
  };
  out.push("boxes drawn: " + (await page.eval(`document.querySelector('#c').bx.n`)));
  for (const v of ["front", "plan", "left", "iso"]) {
    await page.eval(`[...document.querySelectorAll('.view')].find(b=>b.textContent==${JSON.stringify(v)}).click()`);
    await page.sleep(120);
    const seen = [];
    for (const [x, y] of [[210, 200], [265, 250], [350, 250], [520, 200], [300, 60]]) seen.push(await px(x, y));
    out.push(v + ": five places → " + seen.join(", "));
    if (process.env.SHOT) await page.shot(process.env.SHOT + v + ".png");
  }
  await page.eval(`[...document.querySelectorAll('.view')].find(b=>b.textContent=="front").click()`);
  await page.sleep(120);
  out.push("front, a press on the left: " + (await press(210, 200)) + "; on the right: " + (await press(350, 250)) + "; on nothing: " + (await press(300, 20)));
  out.push("the title over the red box: " + (await (async () => { const r = await page.eval(`(()=>{const r=document.querySelector('#c').getBoundingClientRect();return [r.x,r.y]})()`); await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: r[0] + 210, y: r[1] + 200 }); await page.sleep(60); return page.eval(`document.querySelector('#c').title`); })()));
  // A tool: in plan, a press says where on the floor it was (the red box's near-left corner is 0, 0).
  await page.eval(`[...document.querySelectorAll('.view')].find(b=>b.textContent=="plan").click(); document.querySelector('#tool').click()`);
  await page.sleep(150);
  const where = await page.eval(`(()=>{const c=document.querySelector('#c'),r=c.getBoundingClientRect(),k=c.bx;let best=null;for(let x=0;x<r.width;x+=2)for(let y=0;y<r.height;y+=2){const f=k.floor({clientX:r.left+x,clientY:r.top+y});const d=Math.hypot(f[0]-400,f[1]-300);if(!best||d<best[0])best=[d,x,y]}return best})()`);
  await press(where[1], where[2]);
  const said = JSON.parse(await page.eval(`document.querySelector('#said').textContent`));
  out.push("a tool pressed where the floor is (400, 300): phase " + said.phase + ", within 5 of it: " + (Math.hypot(said.x - 400, said.y - 300) < 5) + ", over the " + said.id + " box");
  // The lit picture of three boxes seen from above, the sun low in the west:
  // worked out to its sixteen samples, then read back off the canvas.
  for (let i = 0; i < 300 && !(await page.eval(`document.querySelector('#heard').textContent.includes('"done"')`)); i++) await page.sleep(100);
  const lit = await page.eval(`document.querySelector('#l').bx.lit`);
  if (lit < 0) out.push("lit: this browser cannot (no float render targets): drawn plain");
  else {
    // (Read whole: where the red box is, the floor just west of it (toward the sun) and just east (its shadow), the brightest place, and how solid the picture is at its middle and its corner.)
    const seen = await page.eval(`(()=>{const c=document.querySelector('#l'),g=c.getContext('webgl2'),w=c.width,h=c.height,b=new Uint8Array(w*h*4);g.readPixels(0,0,w,h,g.RGBA,g.UNSIGNED_BYTE,b);
      const at=(x,y)=>{const i=(Math.max(0,Math.min(h-1,y))*w+Math.max(0,Math.min(w-1,x)))*4;return [b[i],b[i+1],b[i+2],b[i+3]]},lum=p=>p[0]+p[1]+p[2];
      let x0=w,x1=-1,ys=0,n=0,top=0;for(let y=0;y<h;y++)for(let x=0;x<w;x++){const p=at(x,y);top=Math.max(top,lum(p));if(p[0]>p[2]+70&&p[0]>p[1]+70){x0=Math.min(x0,x);x1=Math.max(x1,x);ys+=y;n++}}
      const y=n?Math.round(ys/n):0,k=Math.round(w/24);return {red:n,west:lum(at(x0-k,y)),east:lum(at(x1+k,y)),top,mid:at(w>>1,h>>1)[3],corner:at(1,1)[3]}})()`);
    out.push("lit: " + lit + " samples; the red box is " + (seen.red > 20 ? "red" : "NOT red (" + seen.red + " pixels)") + "; the floor toward the sun against the floor in its shadow: " + (seen.west > seen.east + 40 ? "brighter" : "NOT brighter " + seen.west + " / " + seen.east) + "; the lamp: " + (seen.top > 650 ? "bright" : "NOT bright " + seen.top) + "; the picture at its middle against its corner: " + (seen.mid == 255 && seen.corner < 255 ? "solid, then fading" : "NOT " + seen.mid + " / " + seen.corner));
  }
  return out;
};
