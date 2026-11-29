// `gl`, read back (tests/glread/app.mote): what the shaders drew comes back
// as pictures, which are put on sheets and read off their canvases.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  await page.sleep(400);
  await q(`window.px = (id, x, y) => { const d = document.querySelector('#' + id).getContext('2d').getImageData(x, y, 1, 1).data; const [r, g, b, a] = d;
    if (a < 10) return 'clear';
    const names = {white: [255, 255, 255], black: [0, 0, 0], red: [255, 0, 0], green: [0, 255, 0], blue: [0, 0, 255], 'half blue': [0, 0, 128], 'half red': [128, 0, 0]};
    for (const n in names) if (Math.abs(r - names[n][0]) < 4 && Math.abs(g - names[n][1]) < 4 && Math.abs(b - names[n][2]) < 4) return n;
    return [r, g, b, a].join(); };`);
  const px = (id, x, y) => q(`px(${JSON.stringify(id)}, ${x}, ${y})`);
  const many = async (id, pts) => (await Promise.all(pts.map((p) => px(id, p[0], p[1])))).join(", ");

  out.push("gl.image of a target (green over the top quarter, then red | blue), upright: top left, top right, lower left, lower right → " + (await many("shot", [[2, 2], [61, 2], [2, 40], [61, 40]])) + "; the last green row and the first under it → " + (await many("shot", [[10, 15], [10, 16]])));
  out.push("  a part of it (32 by 16 from 32, 8): " + (await q(`document.querySelector('#part').width + ' by ' + document.querySelector('#part').height`)) + "; its top (green rows 8 to 15), its bottom (blue) → " + (await many("part", [[1, 1], [30, 7], [1, 8], [30, 15]])));
  out.push("gl.image of the screen, which shows a red sheet as a texture: " + (await many("seen", [[50, 10], [50, 90]])));
  await q(`document.querySelector('#paint').click()`); await page.sleep(250);
  out.push("the sheet is painted on (its top half blue): the surface draws again by itself, the texture is the sheet as it is now → top " + (await px("seen", 50, 10)) + ", bottom " + (await px("seen", 50, 90)));
  await q(`document.querySelector('#off').click()`);
  for (let i = 0; i < 100 && (await q(`document.querySelector('#filed').textContent`)) == "0"; i++) await page.sleep(50);
  out.push("gl.pen, not on the page, in an action: the flag drawn and read → " + (await many("away", [[1, 1], [14, 1], [1, 8], [14, 8]])));
  out.push("gl.floats of a float target: " + (await q(`document.querySelector('#note').textContent`)));
  out.push("gl.filter, a picture through a shader (red and blue change places), upright: top, lower left, lower right → " + (await many("swapped", [[2, 2], [2, 40], [61, 40]])));
  out.push("  a sheet through it at half strength, made 8 by 8: its top (blue, so red), its bottom → " + (await many("halved", [[4, 1], [4, 6]])));
  out.push("  and encoded as a PNG in a worker, decoded again: the green of its first pixel → " + (await q(`document.querySelector('#filed').textContent`)));
  return out;
};
