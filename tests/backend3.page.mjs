// The page of tests/backend3/app.mote, in a browser: a file sent with
// `files.upload` and shown by an `image` straight from its address, a download
// link, and bytes given to a `server fn` and got back.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, n = 100) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); return q(js); };
  const txt = (id) => q(`document.querySelector('#${id}')?.textContent`);
  out.push(`before: ${await txt("sent")}`);
  await q(`document.querySelector('#page').click()`);
  await wait(`document.querySelector('#said').textContent != '' || document.querySelector('#why').textContent != ''`);
  out.push(`the page sent a file, and bytes to two calls: ${await txt("said")}${await txt("why")}`);
  out.push(`after: ${await txt("sent")}`);
  await wait(`document.querySelector('#pic')?.naturalWidth > 0`);
  out.push(`an image drew it from the row's address: ${await q(`(i => i ? i.naturalWidth + ' by ' + i.naturalHeight + ', from ' + new URL(i.src).pathname.replace(/[0-9a-f-]{36}/, '<key>') : 'no image')(document.querySelector('#pic'))`)}`);
  out.push(`the download link: ${await q(`fetch(document.querySelector('#link').href).then(r => r.status + ' ' + r.headers.get('content-disposition'))`)}`);
  out.push(`the same address with no cookie: ${await q(`fetch(document.querySelector('#pic').src, {credentials: 'omit'}).then(r => r.status)`)} (anyone may read a Profile)`);
  return out;
};
