// `surface` (tests/surface/app.mote): what the page's own code drew is read
// back off the canvas.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  await page.sleep(300);
  const px = (x, y) => q(`(()=>{const c=document.querySelector('#s'),r=c.width/c.clientWidth,d=c.getContext('2d').getImageData(Math.round(${x}*r),Math.round(${y}*r),1,1).data;return d[3]<10?'clear':d[0]>200&&d[1]>200&&d[2]>200?'white':d[1]>d[0]+40&&d[1]>d[2]+40?'green':d[0]>d[2]+60?'red':d[2]>d[0]+60?'blue':'dark'})()`);
  out.push("the surface is " + await q(`(()=>{const c=document.querySelector('#s');return c.tagName.toLowerCase()+' '+c.clientWidth+' by '+c.clientHeight+', drawn at '+(c.width/c.clientWidth)+' pixels to one'})()`));
  out.push("three bars (3, 7, 5), the middle one red: low in each third → " + [await px(50, 150), await px(150, 150), await px(250, 150)].join(", ") + "; above the short first bar → " + await px(50, 60) + "; the tall middle one there → " + await px(150, 60));
  await q(`document.querySelector('#grow').click()`); await page.sleep(200);
  out.push("a fourth bar (9) is pushed and it is drawn again by itself: " + await q(`document.querySelector('#n').textContent`) + "; low in each quarter → " + [await px(37, 150), await px(112, 150), await px(187, 150), await px(262, 150)].join(", ") + "; the new one is the tallest: at its top → " + await px(262, 30) + ", the old tallest there → " + await px(112, 30));
  const r = await q(`(()=>{const r=document.querySelector('#s').getBoundingClientRect();return [r.x,r.y]})()`);
  await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x: r[0] + 200, y: r[1] + 40, button: "left", buttons: 1, clickCount: 1 });
  await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: r[0] + 200, y: r[1] + 40, button: "left", buttons: 0, clickCount: 1 });
  await page.sleep(200);
  out.push("a press at 200, 40: the dot is drawn there → " + await px(200, 40) + "; text was measured and boxed: the box's line at its left edge → " + await px(6, 14));
  // WebGL 2.
  const gpx = (x, y) => q(`(()=>{const c=document.querySelector('#g'),g=c.getContext('webgl2'),r=c.width/c.clientWidth,b=new Uint8Array(4);g.bindFramebuffer(g.FRAMEBUFFER,null);g.readPixels(Math.round(${x}*r),c.height-1-Math.round(${y}*r),1,1,g.RGBA,g.UNSIGNED_BYTE,b);return b[0]>180&&b[2]<90?'red':b[2]>180&&b[0]<90?'blue':b[0]<40&&b[1]<40&&b[2]<40?'black':'other '+[...b]})()`);
  out.push("surface gl: a triangle drawn into a target, the target drawn to the screen: its middle → " + await gpx(100, 110) + ", a top corner → " + await gpx(10, 10));
  await q(`document.querySelector('#cool').click()`); await page.sleep(200);
  out.push("its colour is state; changed, it is drawn again: " + await gpx(100, 110));
  return out;
};
