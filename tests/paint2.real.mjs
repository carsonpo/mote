// `paint`, the second half (tests/paint2/app.mote): everything is read back
// off the canvases as colours by name.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  await page.sleep(300);
  await q(`window.px = (id, x, y) => { const d = document.querySelector('#' + id).getContext('2d').getImageData(x, y, 1, 1).data; const [r, g, b, a] = d;
    if (a < 10) return 'clear';
    const near = (v, w) => Math.abs(v - w) < 40;
    const names = {white: [255, 255, 255], black: [0, 0, 0], red: [255, 0, 0], green: [0, 255, 0], blue: [0, 0, 255], 'dark green': [0, 128, 0], yellow: [255, 255, 0], grey: [128, 128, 128], 'pale blue': [128, 128, 255], pink: [255, 128, 128], 'pale grey': [200, 200, 200]};
    for (const n in names) if (near(r, names[n][0]) && near(g, names[n][1]) && near(b, names[n][2])) return n;
    return [r, g, b, a].join(); };
  window.ink = (id, x0, y0, x1, y1) => { const d = document.querySelector('#' + id).getContext('2d').getImageData(x0, y0, x1 - x0, y1 - y0).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] < 128 && d[i + 2] < 128) n++; return n; };`);
  const px = (id, x, y) => q(`px(${JSON.stringify(id)}, ${x}, ${y})`);
  const many = async (id, pts) => (await Promise.all(pts.map((p) => px(id, p[0], p[1])))).join(", ");

  out.push("paint.path, a filled triangle: inside → " + (await px("paths", 50, 50)) + ", outside its slanted side → " + (await px("paths", 15, 60)) + "; its edge is smoothed: " + (await q(`(()=>{const d=document.querySelector('#paths').getContext('2d').getImageData(0,50,60,1).data;for(let i=0;i<d.length;i+=4)if(d[i+1]>20&&d[i+1]<235)return true;return false})()`)));
  out.push("  an open line 6 thick, on it and in its angle → " + (await many("paths", [[120, 30], [130, 20]])) + "; a curve, closed: its top, its closing side, inside → " + (await many("paths", [[130, 67], [130, 90], [130, 80]])));
  out.push("  two outlines in one (even-odd): the frame, the hole → " + (await many("paths", [[165, 28], [178, 28]])) + "; a rectangle with round corners: its middle, its very corner → " + (await many("paths", [[178, 74], [161, 57]])));
  out.push("  erase rubs out of what is there: " + (await px("paths", 50, 30)) + "; a blend (green multiplied on red and on white) → " + (await many("paths", [[29, 45], [5, 45]])));

  out.push("paint.draw, a blue square on a sheet: as it is → " + (await many("drawn", [[30, 30], [52, 30]])) + "; 20 by 60 → " + (await many("drawn", [[70, 30], [85, 30]])) + "; turned 45°: its middle, its old corner, past its old side → " + (await many("drawn", [[120, 50], [102, 32], [145, 50]])));
  out.push("  at half opacity → " + (await px("drawn", 170, 30)) + "; a picture (a part of the sheet) by \"difference\" on white → " + (await px("drawn", 165, 75)));
  out.push("  a sheet kept only where another is (destination-in), then drawn: middle, corner → " + (await many("drawn", [[30, 76], [12, 58]])));
  out.push("  a list of layers drawn on (red at half over blue), inside its fence and past it → " + (await q(`(()=>{const d=document.querySelector('#drawn').getContext('2d').getImageData(75,76,1,1).data;return Math.abs(d[0]-128)<6&&d[1]<6&&Math.abs(d[2]-128)<6?'purple':[...d].join()})()`)) + ", " + (await px("drawn", 95, 76)));

  out.push("canvas layers: red through a mask (its left half) → " + (await many("stack", [[20, 20], [100, 60]])) + "; green with clip, where the red shows and where it does not → " + (await many("stack", [[50, 60], [90, 60]])) + "; above it still red → " + (await px("stack", 50, 30)));
  out.push("  a blue square at half size, turned 45°: its middle, a corner of where it would lie unturned → " + (await many("stack", [[90, 30], [81, 21]])) + "; paint.color reads through the mask: " + (await q(`document.querySelector('#picked').textContent`)));
  await q(`document.querySelector('#more').click()`); await page.sleep(150);
  out.push("  the mask is painted on (the top of its right half) and the canvas follows: there → " + (await px("stack", 110, 5)) + ", under it still " + (await px("stack", 100, 70)));
  await q(`document.querySelector('#grey').click()`); await page.sleep(150);
  out.push("  a layer with a filter and no sheet: what is under it, grey → " + (await q(`(()=>{const d=document.querySelector('#stack').getContext('2d').getImageData(20,20,1,1).data;return d[0]==d[1]&&d[1]==d[2]&&d[0]>20&&d[0]<120?'grey':[...d].join()})()`)) + ", white stays " + (await px("stack", 100, 70)));
  out.push("  a layer's own filter (blue inverted) → " + (await px("styled", 30, 30)) + "; the layer itself, and one clipped to it that lies outside it → " + (await many("styled", [[45, 45], [80, 60]])));

  out.push("paint.text, align right at 150: ink left of it " + (await q(`ink("type", 80, 0, 150, 30) > 20`)) + ", right of it " + (await q(`ink("type", 151, 0, 300, 30) > 0`)) + "; align center: on both sides " + (await q(`ink("type", 120, 30, 150, 60) > 10 && ink("type", 150, 30, 180, 60) > 10`)));
  out.push("  italic is not upright: " + (await q(`(()=>{const g=document.querySelector('#type').getContext('2d'),a=g.getImageData(10,70,130,40).data,b=g.getImageData(150,70,130,40).data;let n=0;for(let i=0;i<a.length;i+=4)if((a[i]<128)!=(b[i]<128))n++;return n>100})()`)));
  out.push("paint.measure, with no pen: " + (await q(`document.querySelector('#room').textContent`)));

  out.push("paint.stamp, a tip that is a bar (4 by 16): on it, beside it → " + (await many("brush", [[20, 20], [13, 20]])) + "; twice the size, turned 90°, in red: along it, above it → " + (await many("brush", [[38, 20], [50, 8]])) + "; flattened to a quarter, in blue: middle, where its end was → " + (await many("brush", [[90, 20], [90, 13]])));
  out.push("paint.line with spacing 2: dabs at 10, 30, 50, 70, 90, 110 and the gaps between, over two strokes → " + (await many("brush", [[10, 60], [20, 60], [30, 60], [40, 60], [50, 60], [60, 60], [70, 60], [80, 60], [90, 60], [110, 60]])));
  out.push("  a tip along a stroke going down, turned to follow it (the bar lies across): a dab's middle, its end, above it, between two → " + (await many("brush", [[150, 20], [157, 20], [150, 13], [150, 32]])));
  out.push("  scattered dabs, the same every time: " + (await q(`ink("brush", 170, 80, 300, 120)`)) + " dark pixels");
  return out;
};
