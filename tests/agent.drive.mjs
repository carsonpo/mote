// `self.mote` and tools/drive/mote-drive.mjs (tests/agent): the page as text, driven by name
// with real input, a slow call and a move to another page waited for by themselves, the
// page's clock in hand. There is no sleep in this file.
//   node tests/agent.drive.mjs http://127.0.0.1:5964/
import { launch } from "../tools/drive/mote-drive.mjs";
const app = await launch(process.argv[2], { phone: true });
const say = (what, text) => console.log(what + ":\n" + String(text).split("\n").map((l) => "  " + l).join("\n"));
await app.clock.hold();
say("the page, as text", await app.read());
say("typed, and Enter: a call 350 ms long is waited for", (await app.type("New item", "Milk", { enter: true })).changed);
say("pressed by name, beside words", (await app.tap({ name: "more", text: "Bread" })).changed);
say("dropped", (await app.press({ name: "drop", text: "Apples" })).changed);
say("refused by the back end", (await app.type("draft", "Gold", { enter: true })).changed);
try {
  await app.press("drop");
} catch (e) {
  say("two things of one name", e.message);
}
try {
  await app.press("checkout");
} catch (e) {
  say("nothing of that name", e.message);
}
say("swiped left with a finger", (await app.swipe("pad", "left")).changed);
say("held for 600 ms of the page's time", (await app.hold("pad", 600)).changed);
say("two seconds of the page's time, at once", (await app.clock.advance(2000)).settled + "\n" + (await app.changed()));
say("to another page, by its link", (await app.tap("About")).changed);
say("and back, by its path", (await app.go("/")).changed.split("\n").slice(0, 3).join("\n"));
say("one part of it", await app.read({ within: "pad" }));
say("loaded again", (await app.reload()).settled);
say("it says", await app.see("Bread"));
say("what the page logged as wrong", app.errors.filter((e) => !/no gold/.test(e)).length);
await app.close();
