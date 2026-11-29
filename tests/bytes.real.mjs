// Bytes made and written in Mote (tests/bytes/app.mote): the page works its
// cases and writes a line for each. What `zip.zlib` made is read back by the
// browser's own inflate, which shares no code with it.
export default async (page) => {
  for (let i = 0; i < 150 && !(await page.eval(`[...document.querySelectorAll('.line')].some(e => e.textContent == 'done')`)); i++) await page.sleep(100);
  const out = await page.eval(`[...document.querySelectorAll('.line')].map(e => e.textContent).filter(t => t != 'done')`);
  out.push(await page.eval(`document.querySelector('#kept').textContent`));
  out.push("the browser's inflate reads what zip.zlib wrote: " + await page.eval(`(async()=>{
    const z = Uint8Array.from(atob(JSON.parse(localStorage.getItem("zlib"))), c => c.charCodeAt(0));
    const t = await new Response(new Blob([z]).stream().pipeThrough(new DecompressionStream("deflate"))).text();
    return t.length + " bytes, all a: " + /^a+$/.test(t);
  })()`));
  return out;
};
