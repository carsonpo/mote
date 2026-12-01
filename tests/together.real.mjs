// tests/together/app.mote: three pages (three people, each a browser of their own) edit one
// document at once through a real back end that stores their units sealed and numbers them;
// each page opens the others' and its editor takes them. Typing in three places at once, two
// people typing at one place, one page offline while all three type and back again, undo of
// one's own words after others' have landed, a word being composed while another's edit comes,
// a caret that stays where it was when text is put before it. After each, the three hold the
// same document.
//
// C reaches the back end through a stand-in for its network (a TCP relay on the next port,
// here), which the run cuts: the open line drops, calls fail, as when a phone loses its signal.
//
//   bun tests/out/together/server/main.js --port 8421 &
//   node tests/real.mjs http://localhost:8421/ tests/together.real.mjs
import net from "node:net";

export default async (a) => {
  const out = [];
  const say = (what, got) => (out.push(`${what}: ${typeof got === "string" ? got : JSON.stringify(got)}`), process.env.STEPS && console.error(out[out.length - 1]));
  const url = await a.eval("location.href");
  const port = +new URL(url).port;
  // C's network: everything it says goes through here, and nothing while it is cut.
  let cut = false;
  const held = new Set();
  const relay = net.createServer((inside) => {
    if (cut) return inside.destroy();
    const outside = net.connect(port, "127.0.0.1");
    held.add(inside);
    held.add(outside);
    inside.pipe(outside);
    outside.pipe(inside);
    const gone = () => (inside.destroy(), outside.destroy(), held.delete(inside), held.delete(outside));
    inside.on("error", gone).on("close", gone);
    outside.on("error", gone).on("close", gone);
  });
  await new Promise((ok) => relay.listen(port + 1, "127.0.0.1", ok));
  const offline = (yes) => {
    cut = yes;
    if (yes) for (const s of held) s.destroy();
  };
  const b = await a.another(url);
  const c = await a.another(url.replace(`:${port}`, `:${port + 1}`));
  const pages = [a, b, c];
  const names = ["A", "B", "C"];
  const wait = async (p, js, tries = 200) => {
    for (let i = 0; i < tries && !(await p.eval(js)); i++) await p.sleep(50);
    return p.eval(js);
  };
  const plain = (p) => p.eval(`document.querySelector('#plain').textContent`);
  const json = (p) => p.eval(`document.querySelector('#json').textContent`);
  // What the page's editor keeps of the list: how far it has taken it, and whether it has
  // anything of its own not yet in it.
  const where = (p) => p.eval(`(()=>{const c=document.querySelector('#ed').rxl.copy;return {seq:c.seq,mine:!!c.flying||c.waiting.length>0,waiting:document.querySelector('#counts').textContent}})()`);
  const settle = async (also = []) => {
    const ps = pages.filter((p) => !also.includes(p));
    for (let i = 0; i < 400; i++) {
      const ws = await Promise.all(ps.map(where));
      const docs = await Promise.all(ps.map(json));
      if (ws.every((w) => !w.mine && w.seq === ws[0].seq && w.waiting.includes(" 0 waiting")) && docs.every((d) => d === docs[0])) return true;
      await a.sleep(50);
    }
    return false;
  };
  // (Where two typed at one place, which of them is first is the server's order: said apart.)
  const lines = async (p) => (await plain(p)).split("\n").map((t) => t.replace(" [aaa bbb] (xxx yyy)", " <both>").replace(" (xxx yyy) [aaa bbb]", " <both>"));
  const same = async () => {
    const docs = await Promise.all(pages.map(json));
    return docs.every((d) => d === docs[0]);
  };
  // The caret at the end (or the start) of the block whose text starts with `start`.
  const at = async (p, start, end = true) => {
    await p.eval(`(()=>{const el=[...document.querySelectorAll('#ed .hk-rx-s [data-b]')].find(e=>e.textContent.startsWith(${JSON.stringify(start)}));
      const r=el.getBoundingClientRect();window.__at=[r.left+4,r.top+r.height/2]})()`);
    const [x, y] = await p.eval(`window.__at`);
    for (const type of ["mousePressed", "mouseReleased"]) await p.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    await p.sleep(40);
    await p.key(end ? "End" : "Home");
  };

  for (const p of pages) await wait(p, `document.querySelector('#plain')?.textContent.includes('Monday')`);
  say("each page begins with the list's first entry", (await Promise.all(pages.map(plain))).map((t) => t.replace(/\n/g, " / ")));

  // --- three people typing in three places at once --------------------------------------------
  await Promise.all([
    (async () => (await at(a, "We meet"), await a.type(" Bring the plans.")))(),
    (async () => (await at(b, "Plans"), await b.type(" for May")))(),
    (async () => (await at(c, "We meet", false), await c.type("Note: ")))(),
  ]);
  say("three typing at once, then all settled", await settle());
  say("the three hold the same document", await same());
  say("what it says", (await plain(a)).split("\n"));

  // --- two typing at one place at once ---------------------------------------------------------
  await Promise.all([at(a, "Note:"), at(b, "Note:")]);
  await Promise.all([a.type(" [aaa bbb]"), b.type(" (xxx yyy)")]);
  say("two typing at one place, then all settled", await settle());
  say("the three hold the same document", await same());
  const body = (await plain(a)).split("\n")[1];
  say("each one's words are there whole, one after the other", body.includes(" [aaa bbb]") && body.includes(" (xxx yyy)") && body.startsWith("Note: We meet on Monday. Bring the plans. "));

  // --- one page offline while all three type ---------------------------------------------------
  offline(true);
  say("C is offline", await wait(c, `document.querySelector('#line').textContent == 'offline'`));
  await at(a, "Plans");
  await a.type(" (draft)");
  await at(b, "Plans", false);
  await b.type("Our ");
  await at(c, "Note:");
  await c.key("Enter");
  await c.type("Written offline");
  await settle([c]);
  await c.sleep(400);
  const away = await plain(c);
  const there = await plain(a);
  say("while C is offline it has not the others' words, nor they its", !away.includes("(draft)") && !away.includes("Our ") && !there.includes("Written offline"));
  say("C, offline", await lines(c));
  offline(false);
  say("C back, then all settled", await settle());
  say("the three hold the same document", await same());
  say("what it says", await lines(b));

  // --- undo of one's own words after others' have landed ---------------------------------------
  await at(a, "Written offline");
  await a.type(" (seen)");
  await settle();
  await c.key("Mod+z");
  say("C undoes its last step, after A's words in the same block", await settle());
  say("the three hold the same document", await same());
  say("what it says", await lines(c));

  // --- a word being composed while another's edit comes -----------------------------------------
  await at(b, "Our Plans");
  await b.send("Input.imeSetComposition", { text: "か", selectionStart: 1, selectionEnd: 1 });
  const before = (await where(b)).seq;
  await at(a, "Our Plans", false);
  await a.type("!! ");
  await settle([b]);
  await wait(b, `document.querySelector('#ed').rxl.deferred.length > 0`);
  await b.sleep(200);
  const title = await b.eval(`document.querySelector('#ed .hk-rx-s h1').textContent`);
  say("while B composes, the others' edit waits (the word is left alone)", { title, taken: (await where(b)).seq > before });
  await b.send("Input.insertText", { text: "かな" });
  say("B's word ends, then all settled", await settle());
  say("the three hold the same document", await same());
  say("the title", (await plain(a)).split("\n")[0]);

  // --- a caret kept where it was when text is put before it ------------------------------------
  await at(b, "Note:");
  await at(a, "Note:", false);
  await a.type("Hey. ");
  await settle();
  await b.type("Z");
  await settle();
  say("B's caret stayed at the end of its line while A typed at its start", (await lines(c))[1]);
  say("the three hold the same document", await same());

  // --- the same merge in a worker and in a server fn ------------------------------------------
  await a.click("#replay");
  await wait(a, `document.querySelector('#sides').textContent.length > 0`);
  say("a list replayed in the page, a worker and a server fn", await a.eval(`document.querySelector('#sides').textContent`));

  for (const [i, p] of pages.entries()) if (p.errors?.length) say(`errors on ${names[i]}`, p.errors);
  relay.close();
  for (const s of held) s.destroy();
  return out;
};
