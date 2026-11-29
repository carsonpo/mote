// A page drawn ahead, in a browser (tests/ahead, `render=ahead`): the page's own drawing stands
// where the one sent stood, its first calls were answered from the page, and it works as ever.
//   node tests/ahead.drive.mjs http://127.0.0.1:5975
import { launch } from "../tools/drive/mote-drive.mjs";
const at = process.argv[2];
const app = await launch(at + "/");
const calls = () => app.eval(`performance.getEntriesByType("resource").filter(e => e.name.includes("/rpc/")).length`);
const state = async () => `drawn ahead still there: ${await app.eval(`!!document.getElementById("mote-ahead")`)}; ${await app.eval(`document.getElementById("n")?.textContent ?? document.querySelector("h1")?.textContent`)}; cards ${await app.eval(`document.querySelectorAll("a[href^='/item/']").length`)}; calls sent ${await calls()}`;
console.log("opened at /: " + (await state()));
console.log("a call of the person's own is a call: " + (await app.press("again")).changed.replace(/\n/g, " | ") + "; calls sent " + (await calls()));
console.log("typed in the field: " + (await app.type("q", "thing 1")).changed.replace(/\n/g, " | "));
await app.open(at + "/item/4");
console.log("opened at /item/4: " + (await state()));
console.log("pressed: " + (await app.press("Add")).changed.replace(/\n/g, " | "));
await app.open(at + "/notes");
const notes = () => app.eval(`[...document.querySelectorAll(".note")].map(n => n.textContent).join(", ")`);
console.log("opened at /notes, a live value: " + (await notes()) + "; drawn ahead still there: " + (await app.eval(`!!document.getElementById("mote-ahead")`)));
await app.press("Add note");
console.log("and it is kept over the page's own line after: " + (await notes()));
await app.open(at + "/about");
console.log("a picture of the first drawing is the page's own: asked for " + (await app.eval(`performance.getEntriesByType("resource").filter(e => e.name.endsWith("/icon-192.png")).length`)) + " time(s); there " + (await app.eval(`(p => !!p && p.complete && p.naturalWidth > 0 && p.alt == "The icon")(document.getElementById("pic"))`)) + "; pictures in the page " + (await app.eval(`document.images.length`)));
await app.open(at + "/item/4");
await app.reload();
console.log("loaded again, with what the device keeps: " + (await app.eval(`document.getElementById("bag").textContent`)) + "; calls sent " + (await calls()));
// A page whose call is too slow to come with it: typed into while the first drawing stands.
await app.send("Page.navigate", { url: at + "/slow" });
let stood = false;
for (let i = 0; i < 200 && !stood; i++) {
  stood = await app.eval(`(f => f ? (f.focus(), true) : false)(document.querySelector("#mote-ahead #early"))`).catch(() => false);
  if (!stood) await new Promise((ok) => setTimeout(ok, 10));
}
await app.send("Input.insertText", { text: "early" });
const during = await app.eval(`!!document.getElementById("mote-ahead") + ", n " + document.querySelector("#slown").textContent`);
await app.settled();
console.log("typed while the first drawing stood (" + stood + "; then: first drawing there " + during + "): after the change the field holds " + JSON.stringify(await app.eval(`document.querySelector("#early").value`)) + ", the page says " + JSON.stringify(await app.eval(`document.querySelector("#typedOut").textContent`)) + " and " + JSON.stringify(await app.eval(`document.querySelector("#slown").textContent`)) + ", the caret is in it: " + (await app.eval(`document.activeElement?.id == "early" && !document.getElementById("mote-ahead")`)));
// And pressed while the first drawing stands (the script has run, and waits for its call): the
// press puts the script's drawing there, and is a press on it.
await app.send("Page.navigate", { url: at + "/slow" });
let waiting = false;
for (let i = 0; i < 300 && !waiting; i++) {
  waiting = await app.eval(`document.documentElement.dataset.ahead == "1" && !!document.querySelector("#mote-ahead #pressEarly")`).catch(() => false);
  if (!waiting) await new Promise((ok) => setTimeout(ok, 5));
}
const [px, py] = await app.eval(`(r => [r.x + r.width / 2, r.y + r.height / 2])(document.querySelector("#mote-ahead #pressEarly").getBoundingClientRect())`);
await app.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
await app.send("Input.dispatchMouseEvent", { type: "mousePressed", x: px, y: py, button: "left", clickCount: 1 });
const swapped = await app.eval(`!document.getElementById("mote-ahead")`);
await app.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: px, y: py, button: "left", clickCount: 1 });
await new Promise((ok) => setTimeout(ok, 100));
const once = await app.eval(`document.querySelector("#pressedOut").textContent`);
await app.settled();
console.log("pressed while the first drawing stood (" + waiting + "; the press put the script's drawing there: " + swapped + "): the page says " + JSON.stringify(once) + ", and when its call is in " + JSON.stringify(await app.eval(`document.querySelector("#pressedOut").textContent + ", " + document.querySelector("#slown").textContent`)));
console.log("faults: " + JSON.stringify(app.errors ?? []));
await app.close();
