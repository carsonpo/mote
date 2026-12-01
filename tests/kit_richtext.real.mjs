// The `richtext` element (examples/kit/richtext.mote), driven with real keys, an input method's
// composition and the text a phone keyboard commits (CDP's Input.imeSetComposition and
// Input.insertText), pastes and drops: what the document is after each thing a person does, as
// the page's plain text and HTML say it, and what a screen reader is told (the accessibility tree).
//
//   mote serve tests/out/richtext --port 8160 &
//   node tests/real.mjs http://localhost:8160/ tests/kit_richtext.real.mjs
//
// SHOTS=<dir> also saves pictures (light, dark, a phone's width).
import { resolve } from "node:path";

export default async (page) => {
  const out = [];
  const say = (what, got) => out.push(`${what}: ${typeof got === "string" ? got : JSON.stringify(got)}`);
  await page.size(1000, 1400);
  const wait = async (js, tries = 80) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  await wait(`document.querySelector('#mail [data-b]')`);
  const text = (id) => page.eval(`document.querySelector('#${id}').textContent`);
  const plain = () => text("plain");
  const html = () => text("html");
  const surf = (id = "mail") => `#${id} .hk-rx-s`;
  const active = () => page.eval(`(()=>{const a=document.activeElement;return a.getAttribute('aria-label')||a.id||a.tagName})()`);
  const live = async () => (await page.sleep(80), page.eval(`document.querySelector('#mail .hk-rx-a').textContent`));
  // The caret at the end of the block whose text starts with `start`.
  const endOf = async (start, id = "mail") => {
    await page.eval(`(()=>{const el=[...document.querySelectorAll('${surf(id)} [data-b]')].find(e=>e.textContent.startsWith(${JSON.stringify(start)}));
      const r=el.getBoundingClientRect();window.__at=[r.right-2,r.top+r.height/2]})()`);
    const [x, y] = await page.eval(`window.__at`);
    for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    await page.sleep(40);
    await page.key("End");
  };
  const shots = process.env.SHOTS;

  // --- what a screen reader is told ------------------------------------------------------
  await page.send("Accessibility.enable");
  const tree = (await page.send("Accessibility.getFullAXTree")).result.nodes;
  const prop = (n, k) => n.properties?.find((p) => p.name === k)?.value?.value;
  const box = tree.find((n) => n.role?.value === "textbox" && n.name?.value === "Message");
  say("the surface is a textbox named by its aria-label, multiline", box ? { multiline: prop(box, "multiline"), editable: prop(box, "editable"), description: box.description?.value } : "none");
  const bars = tree.filter((n) => n.role?.value === "toolbar");
  say("the toolbars", bars.map((n) => n.name?.value));
  const kids = (n) => tree.filter((m) => n.childIds?.includes(m.nodeId));
  const buttons = kids(bars[0]).filter((n) => n.role?.value === "button");
  say("the mail's buttons", buttons.map((n) => `${n.name.value}${prop(n, "pressed") !== undefined ? (prop(n, "pressed") === "true" || prop(n, "pressed") === true ? " (pressed)" : " (not pressed)") : ""}${prop(n, "keyshortcuts") ? " " + prop(n, "keyshortcuts").replace("Meta", "Mod").replace("Control", "Mod") : ""}`));
  say("one of them is a stop for Tab", await page.eval(`[...document.querySelectorAll('#mail .hk-rx-bar button')].map(b=>b.tabIndex).join(",")`));
  say("the live region", await page.eval(`(()=>{const l=document.querySelector('#mail .hk-rx-a');return l.getAttribute('role')+' '+l.getAttribute('aria-live')})()`));
  say("plain text at the start", await plain());

  // --- typing, Enter, Backspace at a block's edges ----------------------------------------
  await endOf("Hello Ada");
  await page.type(" and Grace");
  say("typed at a block's end", (await plain()).split("\n")[0]);
  await page.key("Enter");
  await page.type("Second line");
  say("Enter splits the paragraph", (await plain()).split("\n").slice(0, 3));
  await page.key("Home");
  await page.key("Backspace");
  say("Backspace at a block's start joins it to the one before", (await plain()).split("\n")[0]);
  await page.key("Enter");
  say("Enter in the middle splits there", (await plain()).split("\n").slice(0, 2));
  await page.key("ArrowLeft");
  await page.key("Delete");
  say("Delete at a block's end joins the next", (await plain()).split("\n")[0]);
  await page.key("Shift+Enter");
  say("Shift+Enter is a line break inside the block", JSON.stringify((await plain()).split("\n").slice(0, 2)) + " " + (await page.eval(`document.querySelector('${surf()} p').innerHTML`)));
  await page.key("Backspace");
  say("and Backspace takes it out", (await plain()).split("\n")[0]);
  await page.key("Shift+End");
  await page.key("Backspace");
  say("Shift+End and Backspace: what follows the caret goes", (await plain()).split("\n")[0]);
  say("the page counts every edit", await text("counts"));

  // --- marks ---------------------------------------------------------------------------------
  for (let i = 0; i < 5; i++) await page.key("Shift+ArrowLeft");
  await page.key("Mod+b");
  say("Mod+B on a selection", (await html()).match(/<p[^>]*>[^]*?<\/p>/)[0]);
  say("  announced", await live());
  say("  the Bold button says so", await page.eval(`document.querySelector('#mail [data-tool=bold]').getAttribute('aria-pressed')`));
  await page.key("Mod+b");
  say("Mod+B again takes it off", (await html()).includes("<strong>") + " " + (await live()));
  await page.key("Mod+z");
  say("Mod+Z puts it back", (await html()).match(/<strong>[^<]*<\/strong>/)?.[0]);
  await page.key("End");
  await page.key("Mod+i");
  say("Mod+I with nothing selected: announced, and pressed", (await live()) + " " + (await page.eval(`document.querySelector('#mail [data-tool=italic]').getAttribute('aria-pressed')`)));
  await page.type(" too");
  say("  what is typed next is italic (and bold, as the word before it is)", (await html()).match(/<p[^>]*>[^]*?<\/p>/)[0]);
  await page.key("ArrowLeft");
  await page.key("ArrowRight");
  say("  moving the caret lets go of it", await page.eval(`document.querySelector('#mail [data-tool=italic]').getAttribute('aria-pressed')`));

  // --- links -----------------------------------------------------------------------------------
  await page.key("Home");
  for (let i = 0; i < 5; i++) await page.key("Shift+ArrowRight");
  await page.key("Mod+k");
  say("Mod+K opens the link field, focused", await active());
  await page.type("javascript:alert(1)");
  await page.key("Enter");
  say("  an address that is not the web, mail or a telephone is refused", (await live()) + " | still open: " + !(await page.eval(`document.querySelector('#mail .hk-rx-l').hidden`)));
  await page.eval(`document.querySelector('#mail .hk-rx-l input').select()`);
  await page.type("example.com/hello");
  await page.key("Enter");
  say("  a link made", (await html()).match(/<a [^>]*>[^<]*<\/a>/)?.[0]);
  say("  as plain text", (await plain()).split("\n")[0]);
  say("  focus is back in the text", await active());
  await page.key("ArrowLeft");
  await page.key("ArrowRight");
  await page.key("Mod+k");
  say("Mod+K in a link edits it", await page.eval(`document.querySelector('#mail .hk-rx-l input').value`));
  await page.key("Escape");
  say("  Escape closes it, back in the text", (await active()) + " " + (await page.eval(`document.querySelector('#mail .hk-rx-l').hidden`)));

  // --- blocks: markdown-style prefixes, lists, quotes, headings ---------------------------------
  await endOf("The plans are attached");
  await page.key("Enter");
  await page.type("## ");
  say("`## ` makes a heading", (await page.eval(`document.querySelector('${surf()} h2')?.outerHTML.replace(/ data-b="[a-z0-9]+"/, "")`)) + " | " + (await live()));
  await page.key("Mod+z");
  say("  Undo gives back what was typed", JSON.stringify((await plain()).split("\n").find((l) => l.startsWith("#"))));
  await page.key("Mod+Shift+z");
  await page.type("Agenda");
  say("  a heading in the HTML", (await html()).match(/<h2[^>]*>[^]*?<\/h2>/)?.[0]);
  await page.key("Enter");
  await page.type("- first");
  await page.key("Enter");
  await page.type("second");
  await page.key("Enter");
  await page.key("Mod+]");
  await page.type("deeper");
  await page.key("Enter");
  await page.key("Enter");
  say("Enter in an empty item a level down takes it up a level", (await live()) + " " + (await plain()).split("\n").slice(-6, -2).join(" / "));
  await page.key("Enter");
  await page.type("1. one");
  await page.key("Enter");
  await page.type("two");
  const at = async () => (await plain()).split("\n").indexOf("Agenda");
  const from = await at();
  const lines = async (k, n = 1) => (await plain()).split("\n").slice(from + k, from + k + n);
  say("lists, a level deeper, numbered", await lines(0, 7));
  say("  as HTML", (await html()).match(/<ul[^]*<\/ol>/)?.[0]);
  await page.key("Home");
  await page.key("Backspace");
  say("Backspace at an item's start makes it a paragraph", await lines(5, 2));
  await page.key("Mod+Shift+8");
  say("Mod+Shift+8 makes it a bulleted item again", (await lines(5)) + " | " + (await live()));
  await page.key("End");
  await page.key("Enter");
  await page.key("Enter");
  say("Enter in an empty item leaves the list", await lines(5, 2));
  await page.type("> quoted");
  say("`> ` quotes", await lines(6));
  await page.key("Mod+Alt+1");
  say("Mod+Alt+1 makes a heading, quoted", (await html()).match(/<blockquote[^>]*><h1[^]*?<\/h1>/)?.[0]);
  await page.key("Mod+Alt+0");
  say("  and Mod+Alt+0 a paragraph", await lines(6));
  await page.key("Mod+Shift+9");
  say("  Mod+Shift+9 takes the quote off", (await lines(6)) + " | " + (await live()));

  // --- selections across blocks ------------------------------------------------------------------
  await page.key("Shift+ArrowUp");
  await page.key("Shift+ArrowUp");
  const before = (await plain()).split("\n").length;
  await page.type("X");
  say("typing over a selection across blocks joins them", `${before} lines, then ${(await plain()).split("\n").length}: ${JSON.stringify(await lines(4, 2))}`);
  await page.key("Mod+z");
  say("  Undo gives them back", (await plain()).split("\n").length === before);
  await page.key("Mod+Shift+z");
  say("  Redo takes them again", (await plain()).split("\n").length === before - 2);
  await page.key("Mod+z");

  // --- an input method, and a keyboard that commits words -------------------------------------------
  await endOf("The plans are attached");
  const opsBefore = await text("counts");
  await page.send("Input.imeSetComposition", { text: "に", selectionStart: 1, selectionEnd: 1 });
  await page.send("Input.imeSetComposition", { text: "にほ", selectionStart: 2, selectionEnd: 2 });
  await page.send("Input.imeSetComposition", { text: "日本", selectionStart: 2, selectionEnd: 2 });
  say("while composing, the document waits", (await plain()).split("\n").find((l) => l.startsWith("The plans")) + " | " + ((await text("counts")) === opsBefore));
  await page.send("Input.insertText", { text: "日本語" });
  await page.sleep(80);
  say("the composition, committed", (await plain()).split("\n").find((l) => l.startsWith("The plans")));
  await page.send("Input.insertText", { text: " ok" });
  await page.sleep(50);
  say("a word committed as a phone keyboard does", (await plain()).split("\n").find((l) => l.startsWith("The plans")));
  await page.key("Mod+z");
  say("  Undo takes back what was composed and committed", (await plain()).split("\n").find((l) => l.startsWith("The plans")));
  await page.key("Mod+Shift+z");
  // A composition that begins in a bold word takes its bold.
  await endOf("Hello");
  for (let i = 0; i < 3; i++) await page.key("ArrowLeft");
  await page.send("Input.imeSetComposition", { text: "é", selectionStart: 1, selectionEnd: 1 });
  await page.send("Input.insertText", { text: "é" });
  await page.sleep(80);
  say("composed inside a bold, italic word", (await html()).match(/<p[^>]*>[^]*?<\/p>/)[0]);

  // --- the browser's own ranges: a word, a grapheme of two code units ---------------------------
  await page.type(" two words");
  const mac = process.platform === "darwin";
  const word = { key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8, modifiers: mac ? 1 : 2, commands: mac ? ["deleteWordBackward"] : [] };
  await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...word });
  await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...word });
  await page.sleep(50);
  say("a word deleted backward (the range the browser gave)", (await plain()).split("\n")[0]);
  await page.send("Input.insertText", { text: "👍🏽" });
  await page.sleep(50);
  await page.key("Backspace");
  say("Backspace after an emoji of two code points takes the whole of it", JSON.stringify((await plain()).split("\n")[0].match(/two.{0,4}/u)[0]));

  // --- copy and paste ------------------------------------------------------------------------------
  const paste = (data) =>
    page.eval(`(()=>{const d=new DataTransfer();for(const[k,v]of Object.entries(${JSON.stringify(data)}))d.setData(k,v);
      document.querySelector('${surf()}').dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));return 1})()`);
  await endOf("The plans are attached");
  await page.key("Enter");
  await paste({ "text/plain": "one line" });
  say("plain text pasted, one line", (await plain()).split("\n").find((l) => l.includes("one line")));
  await page.key("Enter");
  await paste({ "text/plain": "first\nsecond" });
  say("plain text of two lines: two paragraphs", (await plain()).split("\n").filter((l) => l === "first" || l === "second"));
  await page.key("Enter");
  const hostile =
    `<meta charset="utf-8"><b style="font-weight:normal" id="docs-internal-guid-1"><h3>Heads</h3><p>A <span style="font-weight:700">strong</span> and <i>leaning</i> word, ` +
    `<a href="https://example.com/x" onclick="window.__hit=1">a link</a>, <a href="javascript:window.__hit=2">not a link</a>.</p>` +
    `<ul><li>dot</li><li>dot two<ol><li>inner</li></ol></li></ul><blockquote><p>said before</p></blockquote>` +
    `<img src="http://127.0.0.1:1/beacon.png" onerror="window.__hit=3"><script>window.__hit=4</script><style>p{color:red}</style>` +
    `<iframe src="http://127.0.0.1:1/frame"></iframe><form action="http://127.0.0.1:1/post"><input value="x"><button>Send</button></form></b>`;
  await paste({ "text/html": hostile, "text/plain": "fallback" });
  // (Cleaned by the html battery in a worker first: the paste lands when that answers.)
  await wait(`document.querySelector('#plain').textContent.includes('Heads')`, 200);
  say("HTML pasted, cleaned on the way in", (await plain()).split("\n").filter((l, i, all) => i >= all.indexOf("Heads") && i < all.indexOf("Heads") + 7));
  say("  its marks and link", (await html()).match(/<p[^>]*>A [^]*?<\/p>/)?.[0]);
  say("  nothing in it ran or was fetched", `ran: ${await page.eval(`window.__hit ?? "nothing"`)}, fetched: ${await page.eval(`performance.getEntriesByType('resource').filter(e=>e.name.includes('127.0.0.1:1')).length`)}`);
  // Copied out of the editor and pasted back: the same blocks.
  await endOf("Heads");
  await page.key("Home");
  await page.key("Shift+ArrowDown");
  await page.key("Shift+End");
  const copied = await page.eval(`(()=>{const d=new DataTransfer();document.querySelector('${surf()}').dispatchEvent(new ClipboardEvent('copy',{clipboardData:d,bubbles:true,cancelable:true}));
    return {plain:d.getData('text/plain'),html:d.getData('text/html').slice(0,120),own:!!d.getData('application/x-mote-richtext')}})()`);
  say("copied: plain text, mail-safe HTML, and the blocks themselves", copied);

  // --- pictures --------------------------------------------------------------------------------
  await endOf("Hello");
  const chooser = await page.setFiles("#mail [data-tool=picture]", [resolve("tests/fixtures/img/pal8.png")]);
  say("the Picture button opens a chooser of pictures", chooser);
  await wait(`document.querySelector('#dropped').textContent.startsWith('1')`);
  say("a picture put in, after the caret's block; the page handed its bytes", (await text("dropped")) + " | " + (await page.eval(`(()=>{const f=document.querySelector('${surf()} figure img');return f&&f.src.slice(0,5)})()`)));
  say("  as HTML (a cid the mail fills), and as plain text", (await html()).match(/<img [^>]*>/)?.[0].replace(/cid:[a-z0-9]+/, "cid:<ref>") + " | " + (await plain()).split("\n").find((l) => l.startsWith("[")));
  say("  the caret is in the paragraph after it", await page.eval(`(()=>{const s=getSelection();const el=s.anchorNode.nodeType==3?s.anchorNode.parentElement:s.anchorNode;return el.closest('[data-b]').previousElementSibling?.tagName})()`));
  // Dragged below the next paragraph (the drag's events, as a drag would send them).
  const order = () => page.eval(`(()=>{const all=[...document.querySelectorAll('${surf()} > *')];const k=all.findIndex(e=>e.tagName=='FIGURE');return all.slice(Math.max(0,k-1),k+2).map(e=>e.tagName+(e.tagName=='P'?':'+e.textContent.slice(0,10):'')).join(' ')})()`);
  say("before the drag", await order());
  await page.eval(`(()=>{const s=document.querySelector('${surf()}');const fig=s.querySelector('figure');const d=new DataTransfer();
    fig.dispatchEvent(new DragEvent('dragstart',{dataTransfer:d,bubbles:true}));
    const t=[...s.querySelectorAll('p')].find(p=>p.textContent.startsWith('The plans'));const r=t.getBoundingClientRect();
    s.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true,clientX:r.left+40,clientY:r.top+r.height/2}));return 1})()`);
  say("after it: the picture follows that paragraph", await order());
  await page.click(`${surf()} figure`);
  await page.key("Backspace");
  say("chosen and Backspace: gone", await page.eval(`document.querySelectorAll('${surf()} figure').length`));
  await page.key("Mod+z");
  say("  Undo brings it back", await page.eval(`document.querySelectorAll('${surf()} figure').length`));

  // --- the keyboard leaves; the toolbar is one stop with arrows inside --------------------------------
  await endOf("Hello");
  await page.key("Tab");
  say("Tab leaves the editor (to the next one)", await active());
  await page.key("Shift+Tab");
  await page.key("Shift+Tab");
  say("Shift+Tab from the text goes to the toolbar", await active());
  await page.key("ArrowRight");
  say("  ArrowRight moves along it", (await active()) + " " + (await page.eval(`[...document.querySelectorAll('#mail .hk-rx-bar button')].map(b=>b.tabIndex).join(",")`)));
  await page.key("End");
  say("  End to the last", await active());
  await page.key("Shift+Tab");
  say("  Shift+Tab leaves it", await active());
  await page.key("Tab");
  await page.key("Escape");
  say("  Escape from it goes back to the text", await active());
  await page.key("Home");
  await page.key("Alt+F10");
  say("Alt+F10 in the text goes to the toolbar", await active());
  await page.key("Home");
  await page.key("ArrowRight");
  await page.key(" ");
  say("  Space on Italic, with the caret in plain text: pressed", await page.eval(`document.querySelector('#mail [data-tool=italic]').getAttribute('aria-pressed')`));
  await page.key("Escape");

  // --- the page's side: leaving, a value from nothing, readonly ------------------------------------
  say("leaving it with a changed document tells `change`", await text("saved"));
  say("the last edit's operations, as `edit=` hands them", await text("last"));
  await page.click(surf("notes"));
  await page.type("A note");
  await page.key("Enter");
  await page.type("- with a list");
  say("an editor whose value began as none writes it back", await text("notes-text"));
  await page.click("#lock");
  const locked = await plain();
  await page.click(surf());
  await page.type("zzz");
  await page.key("Backspace");
  say("read only: typing changes nothing", ((await plain()) === locked) + " " + (await page.eval(`document.querySelector('${surf()}').getAttribute('contenteditable')+' '+document.querySelector('#mail .hk-rx-bar').hidden`)));
  await page.click("#lock");

  say("the plain text at the end", (await plain()).split("\n"));
  say("errors", page.errors);
  if (shots) {
    await page.shot(`${shots}/richtext-light.png`);
    await page.click("#scheme");
    await page.shot(`${shots}/richtext-dark.png`);
    await page.size(390, 844);
    await page.shot(`${shots}/richtext-phone.png`);
  }
  return out;
};
