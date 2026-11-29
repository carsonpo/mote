// Pages written drawn at build, served as plain files (tests/ahead_static): the page's own
// drawing takes each one over, the data that came with the first page is not asked for again.
//   node tests/ahead_static.drive.mjs http://127.0.0.1:5976
import { launch } from "../tools/drive/mote-drive.mjs";
const at = process.argv[2];
const app = await launch(at + "/about");
try {
  const state = async () => `${await app.eval("location.pathname")} | ${await app.eval("document.querySelector('h1')?.textContent")} | first drawing left: ${await app.eval("!!document.getElementById('mote-ahead')")} | items ${await app.eval("document.querySelectorAll('.item').length")}`;
  console.log("opened:", await state());
  await app.press("Home"); console.log("home:", await state());
  await app.press("One"); console.log("one:", await state());
  await app.open(at + "/"); console.log("loaded at /:", await state(), "| requests for stock.json:", await app.eval("performance.getEntriesByType('resource').filter(e => e.name.endsWith('stock.json')).length"));
  console.log("errors:", JSON.stringify(app.errors));
} finally { await app.close(); }
