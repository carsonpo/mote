// The chat kit (kit/chat.mote) through its gallery, examples/kit/chat.mote:
// the whole chat driven end to end, then each component's behaviours.
//
//   mote dev examples/kit/chat.mote --port 5015 &
//   node tests/real.mjs http://localhost:5015/ tests/kit_chat.real.mjs
//
// One line per check: "ok …" or "WRONG …" (with what was found).
const ESC = "\x1b";

export default async (page) => {
  const out = [];
  const ok = (what, pass, found) => out.push((pass ? "ok " : "WRONG ") + what + (pass || found === undefined ? "" : " (found: " + JSON.stringify(found) + ")"));
  const ev = (js) => page.eval(js);
  const q = (sel) => `document.querySelector(${JSON.stringify(sel)})`;
  const text = (sel) => ev(`${q(sel)}?.textContent ?? "(nothing)"`);
  const wait = async (js, ms = 6000) => {
    for (let i = 0; i < ms / 50 && !(await ev(js)); i++) await page.sleep(50);
    return ev(js);
  };
  // A real press, where the pointer would be.
  const tap = async (sel) => {
    await ev(`${q(sel)}.scrollIntoView({block: "center", inline: "center"})`);
    await page.sleep(60);
    await page.click(sel);
    await page.sleep(60);
  };
  const press = (sel) => ev(`${q(sel)}.click()`);
  const codes = { ArrowDown: 40, ArrowUp: 38, ArrowLeft: 37, ArrowRight: 39, Home: 36, End: 35, Escape: 27, Enter: 13, Shift: 16, " ": 32 };
  const key = async (name, opts = {}) => {
    const p = { key: name, code: name == " " ? "Space" : name, windowsVirtualKeyCode: codes[name] ?? name.toUpperCase().charCodeAt(0), ...opts };
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", ...p, text: name.length == 1 ? name : name == "Enter" ? "\r" : undefined });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...p });
    await page.sleep(50);
  };
  const hover = async (sel) => {
    await ev(`${q(sel)}.scrollIntoView({block: "center", inline: "center"})`);
    await page.sleep(60);
    const [x, y] = await ev(`(()=>{const r=${q(sel)}.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
    await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: x - 3, y: y - 3 });
    await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
  };
  const away = () => page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 2, y: 2 });
  // A field's value set as typing would set it.
  const fill = async (sel, value) => {
    await ev(`(()=>{const n=${q(sel)};n.value=${JSON.stringify(value)};n.dispatchEvent(new Event("input",{bubbles:true}))})()`);
    await page.sleep(80);
  };
  const drop = async (sel, name, type, size = 10) => {
    await ev(`(()=>{const dt=new DataTransfer();dt.items.add(new File([new Uint8Array(${size})],${JSON.stringify(name)},{type:${JSON.stringify(type)}}));${q(sel)}.dispatchEvent(new DragEvent("drop",{dataTransfer:dt,bubbles:true,cancelable:true}))})()`);
    await page.sleep(150);
  };
  const shimmering = (sel) => ev(`[...${q(sel)}.querySelectorAll('[data-shimmer]')].some(b=>b.offsetWidth>0)`);

  await page.size(1200, 900);
  await wait(`!!${q("#prompt textarea")}`);
  const origin = await ev(`location.origin`);
  await page.send("Browser.grantPermissions", { origin, permissions: ["clipboardReadWrite", "clipboardSanitizedWrite"] });
  const demo = (title) => `document.querySelector('[data-demo="${title}"]')`;
  const term = `document.querySelector('#g-terminal')`;
  // A part that throws says so and the rest still run.
  const part = async (name, f) => {
    try {
      await f();
    } catch (e) {
      out.push("WRONG " + name + ": threw " + String(e.message).split("\n")[0]);
    }
  };

  // ── The chat, end to end ─────────────────────────────────────────────────
  await part('The chat, end to end'.replace(/"/g, ""), async () => {
    const status = () => ev(`${q("#prompt")}.dataset.status`);
    const turnsShown = () => ev(`document.querySelectorAll('#chat [data-message-id]').length`);
    ok("chat: empty, it says so and offers suggestions", (await ev(`!!${q("#empty")}`)) && (await ev(`document.querySelectorAll('#suggestions button').length`)) == 5);
    ok("chat: the thread is a log in a labelled region", (await ev(`!!document.querySelector('#chat [role=region][aria-label] [role=log]')`)));
    const used0 = await text("#usage");

    await tap("#prompt textarea");
    await page.type("What is a Mote file?");
    ok("chat: typing fills the field and the page's draft", (await ev(`${q("#prompt textarea")}.value`)) == "What is a Mote file?");
    await key("Enter");
    await page.sleep(120);
    ok("chat: Enter sends: the person's turn is in the thread, at its end side", (await ev(`document.querySelector('#chat [data-from=user] [data-variant=muted]')?.textContent`)) == "What is a Mote file?" && (await ev(`getComputedStyle(document.querySelector('#chat [data-from=user] [data-variant=muted]')).alignSelf`)) == "flex-end");
    ok("chat: the field is emptied, with no line break left in it", (await ev(`${q("#prompt textarea")}.value`)) === "", await ev(`${q("#prompt textarea")}.value`));
    ok("chat: the submit button shows it is busy", ["submitted", "streaming"].includes(await status()), await status());
    ok("chat: the suggestions go once there is a thread", !(await ev(`!!${q("#suggestions")}`)));

    // Reasoning streams: open, "Thinking…", shimmering.
    await wait(`document.querySelector('#chat details [data-shimmer]') && document.querySelector('#chat details').open`);
    ok("chat: reasoning opens while it streams and says Thinking…", (await ev(`document.querySelector('#chat details').open`)) && (await ev(`document.querySelector('#chat details summary').textContent`)).includes("Thinking"));
    ok("chat: Thinking… shimmers", await shimmering("#chat details summary"));
    ok("chat: the submit button is now a stop button", (await ev(`${q("#prompt button[data-status]")}.getAttribute("aria-label")`)) == "Stop" && (await ev(`${q("#prompt button[data-status]")}.type`)) == "button");

    // A second message while it streams goes on the queue.
    await tap("#prompt textarea");
    await page.type("And how do I ship it?");
    await key("Enter");
    await page.sleep(150);
    ok("chat: a message sent while a reply streams is queued", (await ev(`${q("#queue")}?.textContent ?? ""`)).includes("1 Queued") && (await ev(`${q("#queue")}.textContent`)).includes("And how do I ship it?"), await ev(`${q("#queue")}?.textContent`));

    // The tool: its states, then it asks.
    await wait(`!!document.querySelector('#chat [data-state="approval-requested"]')`);
    ok("chat: reasoning closes when it is done, and says how long it took", !(await ev(`document.querySelector('#chat details').open`)) && /Thought for \d+ seconds?/.test(await ev(`document.querySelector('#chat details summary').textContent`)), await ev(`document.querySelector('#chat details summary').textContent`));
    const tool = `[...document.querySelectorAll('#chat details')].find(d=>d.dataset.state)`;
    ok("chat: the tool call waits for leave: its badge says so, and it is still shut", (await ev(`${tool}.querySelector('summary').textContent`)).includes("Awaiting Approval") && !(await ev(`${tool}.open`)), await ev(`${tool}.querySelector('summary').textContent`));
    ok("chat: the confirmation asks, with Deny and Approve", (await ev(`document.querySelector('#chat [role=group][data-state]').textContent`)).includes("Let it?") && (await ev(`[...document.querySelectorAll('#chat [role=group][data-state] button')].map(b=>b.textContent.trim()).join("/")`)) == "Deny/Approve");
    const waited = await status();
    await page.sleep(400);
    ok("chat: nothing moves until it is answered", (await ev(`${tool}.dataset.state`)) == "approval-requested" && waited == (await status()));
    await ev(`[...document.querySelectorAll('#chat [role=group][data-state] button')].find(b=>b.textContent.trim()=="Approve").scrollIntoView({block:"center"})`);
    await ev(`[...document.querySelectorAll('#chat [role=group][data-state] button')].find(b=>b.textContent.trim()=="Approve").id="approve-1"`);
    await tap("#approve-1");
    await page.sleep(100);
    ok("chat: Approve is written to the tool: responded, and the confirmation says so", ["approval-responded", "output-available"].includes(await ev(`${tool}.dataset.state`)) && (await ev(`document.querySelector('#chat [role=group][data-state]').textContent`)).includes("You let it run"), await ev(`document.querySelector('#chat [role=group][data-state]').textContent`));
    await wait(`${tool}.dataset.state=="output-available"`);
    await page.sleep(100);
    ok("chat: the tool finishes: Completed, opened by itself, with its input and result as JSON", (await ev(`${tool}.querySelector('summary').textContent`)).includes("Completed") && (await ev(`${tool}.open`)) && (await ev(`[...${tool}.querySelectorAll('pre')].map(p=>p.textContent).join("")`)).includes('"command"') && (await ev(`[...${tool}.querySelectorAll('pre')].map(p=>p.textContent).join("")`)).includes('"errors": 0'));

    // The plan streams, then the text.
    await wait(`!!document.querySelector('#chat [data-streaming=true][open]')`, 4000);
    const plan = `[...document.querySelectorAll('#chat details')].find(d=>d.textContent.includes("How I will answer"))`;
    ok("chat: a plan appears, open, its title shimmering while it streams", (await ev(`!!${plan}`)) && (await ev(`${plan}.open`)) && (await ev(`[...${plan}.querySelectorAll('[data-shimmer]')].some(b=>b.offsetWidth>0)`)));
    await wait(`${q("#last-reply")}.textContent.length > 40`);
    const part = (await text("#last-reply")).length;
    ok("chat: the reply streams in (its text grows)", part > 40 && (await status()) == "streaming", part);
    const drawn = await ev(`document.querySelector('#chat [data-response]')?.innerHTML.length ?? -1`);
    ok("chat: the reply is given to the markdown element" + (drawn == 0 ? " (which draws nothing yet: its stub)" : ", which draws it: bold and a code block"), drawn == 0 || (await wait(`!!document.querySelector('#chat [data-response] strong')`, 3000)), drawn);
    // The thread stays at its end while it streams.
    const atEnd = `(()=>{const v=document.querySelector('#chat [role=region]');return v.scrollHeight-v.scrollTop-v.clientHeight})()`;
    ok("chat: the thread stays at its end as the reply grows", (await ev(atEnd)) < 30 && (await ev(`document.querySelector('#chat [role=region]').scrollHeight > document.querySelector('#chat [role=region]').clientHeight`)), await ev(atEnd));
    ok("chat: at its end, the scroll button is out of the way (inert, not shown)", (await ev(`document.querySelector('#chat [aria-label="Scroll to latest"]').inert`)) && (await ev(`getComputedStyle(document.querySelector('#chat [aria-label="Scroll to latest"]')).opacity`)) == "0");

    // The first reply finishes; the queued message is sent by itself.
    await wait(`document.querySelectorAll('#chat [data-from=user]').length == 2`, 12000);
    ok("chat: when the reply is done the queued message is sent", (await ev(`document.querySelectorAll('#chat [data-from=user]').length`)) == 2 && !(await ev(`!!${q("#queue")}`)));
    const first = `document.querySelectorAll('#chat [data-from=assistant]')[0]`;
    ok("chat: the finished reply has sources (Used 3 sources) and a task list", (await ev(`${first}.textContent`)).includes("Used 3 sources") && (await ev(`${first}.textContent`)).includes("What I looked at"));
    ok("chat: and a sentence with an inline citation: the first host and how many more", (await ev(`${first}.textContent`)).includes("mote.dev +2"));
    ok("chat: the plan's shimmer stops when it is done", !(await ev(`[...${plan}.querySelectorAll('[data-shimmer]')].some(b=>b.offsetWidth>0)`)));
    await wait(`${q("#prompt")}.dataset.status=="ready"`, 12000);
    ok("chat: the second reply (no tool this time) finishes; the button is Send again", (await status()) == "ready" && (await ev(`${q("#prompt button[data-status]")}.getAttribute("aria-label")`)) == "Send" && (await ev(`${q("#prompt button[data-status]")}.type`)) == "submit");
    ok("chat: four turns in the thread, each with its message id", (await turnsShown()) == 4);
    ok("chat: context usage has grown with the thread", parseFloat(await text("#usage")) > parseFloat(used0), [used0, await text("#usage")]);

    // Scroll up: the button shows; press it: back at the end.
    await ev(`(()=>{const v=document.querySelector('#chat [role=region]');v.scrollTop=0})()`);
    await page.sleep(250);
    ok("chat: scrolled up, the scroll button shows", (await ev(`document.querySelector('#chat [aria-label="Scroll to latest"]').dataset.active`)) == "true" && !(await ev(`document.querySelector('#chat [aria-label="Scroll to latest"]').inert`)) && (await ev(`getComputedStyle(document.querySelector('#chat [aria-label="Scroll to latest"]')).opacity`)) == "1");
    await ev(`document.querySelector('#chat [aria-label="Scroll to latest"]').id="to-end"`);
    await tap("#to-end");
    await wait(`${atEnd} < 30`, 3000);
    ok("chat: a press on it goes back to the end, and it hides again", (await ev(atEnd)) < 30 && (await wait(`document.querySelector('#to-end').dataset.active=="false"`, 2000)), await ev(atEnd));

    // Copy, good / bad.
    const firstText = await ev(`(()=>{const s=${JSON.stringify("A Mote file is a **whole app**")};return s})()`);
    await ev(`${first}.querySelector('[data-action=copy]').id="copy-1"`);
    await tap("#copy-1");
    await page.sleep(200);
    let clip = "(unread)";
    try {
      clip = await ev(`navigator.clipboard.readText()`);
    } catch (e) {
      clip = "(clipboard not readable here)";
    }
    ok("chat: Copy puts the reply's markdown on the clipboard", clip.startsWith(firstText) || clip == "(clipboard not readable here)", clip.slice(0, 60));
    ok("chat: and the button says Copied", (await ev(`document.querySelector('#copy-1').getAttribute("aria-label")`)) == "Copied");
    await ev(`${first}.querySelector('[data-action=good]').id="good-1"`);
    ok("chat: Good is a toggle, not pressed", (await ev(`document.querySelector('#good-1').getAttribute("aria-pressed")`)) == "false");
    await tap("#good-1");
    ok("chat: pressed, it says so (aria-pressed) and Bad does not", (await ev(`document.querySelector('#good-1').getAttribute("aria-pressed")`)) == "true" && (await ev(`${first}.querySelector('[data-action=bad]').getAttribute("aria-pressed")`)) == "false");

    // Retry: a second version; the selector turns between them.
    ok("chat: one version, no branch selector yet", !(await ev(`!!${first}.querySelector('[aria-label="Versions"] button')`)));
    await ev(`${first}.querySelector('[data-action=retry]').id="retry-1"`);
    await tap("#retry-1");
    await page.sleep(150);
    ok("chat: Try again starts another version of that turn", ["submitted", "streaming"].includes(await status()) && (await ev(`${first}.closest('[data-message-id]').querySelector('[data-branch]').dataset.branch`)) == "1");
    await wait(`${q("#prompt")}.dataset.status=="ready"`, 12000);
    await page.sleep(100);
    const branchText = () => ev(`${first}.querySelector('[aria-label="Versions"]').textContent.trim()`);
    ok("chat: done, the selector says 2 of 2 and the new version shows", (await branchText()) == "2 of 2" && (await ev(`${first}.textContent`)).includes("Used 1 source") && !(await ev(`${first}.textContent`)).includes("Used 3 sources"), await branchText());
    await ev(`${first}.querySelector('[aria-label="Previous version"]').id="prev-1"`);
    await tap("#prev-1");
    ok("chat: Previous shows the first version again (1 of 2), written to the turn's branch", (await branchText()) == "1 of 2" && (await ev(`${first}.textContent`)).includes("Used 3 sources") && (await ev(`${first}.closest('[data-message-id]').querySelector('[data-branch]').dataset.branch`)) == "0", await branchText());
    await tap("#prev-1");
    ok("chat: Previous again wraps to the last (2 of 2)", (await branchText()) == "2 of 2");

    // The inline citation's hover card and its carousel.
    await tap("#prev-1");
    await hover(`#chat [data-citation]`);
    const card = `[...document.querySelectorAll('#chat [data-index]')][0]`;
    await wait(`${card}?.closest('[popover]')?.matches(':popover-open')`, 2000);
    ok("chat: hovering the citation opens its card on the first source", (await ev(`${card}.closest('[popover]').matches(':popover-open')`)) && (await ev(`${card}.textContent`)).includes("1/3") && (await ev(`${card}.dataset.index`)) == "0");
    await ev(`${card}.querySelector('[aria-label=Next]').click()`);
    await page.sleep(100);
    ok("chat: Next shows the second (2/3)", (await ev(`${card}.textContent`)).includes("2/3") && (await ev(`${card}.dataset.index`)) == "1");
    await away();

    // The model selector, by keyboard.
    await tap("#model button");
    await page.sleep(200);
    ok("chat: the model button opens a modal window with the search focused", (await ev(`document.querySelector('#model dialog').matches(':modal')`)) && (await ev(`document.activeElement.getAttribute("role")`)) == "combobox");
    await page.type("ott");
    await page.sleep(100);
    ok("chat: typing narrows the list", (await ev(`[...document.querySelectorAll('#model [role=option]')].map(o=>o.textContent.trim()).join("|")`)) == "oOtter 4|oOtter 4 Mini", await ev(`[...document.querySelectorAll('#model [role=option]')].map(o=>o.textContent.trim()).join("|")`));
    await key("ArrowDown");
    await key("Enter");
    await page.sleep(150);
    ok("chat: down and Enter choose: the button names the model and the window is shut", (await ev(`document.querySelector('#model button').textContent`)).includes("Otter 4 Mini") && !(await ev(`document.querySelector('#model dialog').open`)), await ev(`document.querySelector('#model button').textContent`));

    // Context usage: the hover card.
    await hover("#usage");
    await wait(`document.querySelector('#usage').parentElement.nextElementSibling?.matches?.(':popover-open')`, 2000);
    ok("chat: hovering the usage ring shows the numbers and the page's cost", (await ev(`document.querySelector('#usage').parentElement.nextElementSibling.matches(':popover-open')`)) && /K\s*\/\s*32K/.test(await ev(`document.querySelector('#usage').parentElement.nextElementSibling.textContent`)) && (await ev(`document.querySelector('#usage').parentElement.nextElementSibling.textContent`)).includes("Total cost$"), await ev(`document.querySelector('#usage').parentElement.nextElementSibling.textContent`));
    await away();

    // Attachments: dropped on the prompt, removed, sent.
    await drop("#prompt", "sketch.png", "image/png", 2048);
    ok("chat: a file let go over the prompt is attached above the text", (await ev(`document.querySelector('#prompt [data-variant=inline]')?.textContent`)) == "sketch.png" && (await ev(`document.querySelector('#prompt [data-variant=inline] [data-kind]').dataset.kind`)) == "image", await ev(`document.querySelector('#prompt [data-variant=inline]')?.outerHTML.slice(0,200)`));
    ok("chat: a picture shows as its own thumbnail", await ev(`!!document.querySelector('#prompt [data-variant=inline] img')`));
    await press(`#prompt [aria-label="Remove sketch.png"]`);
    await page.sleep(100);
    ok("chat: its remove button takes it away", !(await ev(`!!document.querySelector('#prompt [data-variant=inline]')`)));
    await drop("#prompt", "notes.pdf", "application/pdf", 900);
    await tap("#prompt textarea");
    await page.type("Read this");
    await key("Enter");
    await page.sleep(200);
    const lastUser = `[...document.querySelectorAll('#chat [data-from=user]')].pop()`;
    ok("chat: sent with the message, it shows as a tile on the person's turn", (await ev(`${lastUser}.querySelector('[data-variant=grid][title]')?.getAttribute("title")`)) == "notes.pdf" && (await ev(`${lastUser}.textContent`)).includes("Read this") && !(await ev(`!!document.querySelector('#prompt [data-variant=inline]')`)));

    // Stop.
    await wait(`${q("#prompt")}.dataset.status=="streaming"`, 4000);
    await tap("#prompt button[data-status]");
    await page.sleep(150);
    ok("chat: Stop ends the reply where it is", (await status()) == "ready" && !(await ev(`!!document.querySelector('#chat details summary [data-shimmer]') && [...document.querySelectorAll('#chat details summary [data-shimmer]')].some(b=>b.offsetWidth>0)`)));

    // A checkpoint: back to the first exchange.
    const before = await turnsShown();
    await ev(`[...document.querySelectorAll('#chat button')].filter(b=>b.textContent.trim()=="Restore to here")[0].id="restore-1"`);
    await tap("#restore-1");
    await page.sleep(150);
    ok("chat: Restore at the first checkpoint forgets what came after", before == 6 && (await turnsShown()) == 2, [before, await turnsShown()]);
    if (process.env.SHOT) await page.shot(process.env.SHOT + "-chat.png");
  });

  // ── Bubble, Marker, Message ──────────────────────────────────────────────
  await part('Bubble, Marker, Message'.replace(/"/g, ""), async () => {
    ok("Bubble: seven variants, each named on its element", (await ev(`[...${demo("Bubble")}.querySelectorAll('[data-variant]')].map(b=>b.dataset.variant).slice(0,7).join(" ")`)) == "default secondary muted tinted outline ghost destructive");
    ok("Bubble: align=end sits at the end; ghost has no frame and may fill the row", (await ev(`getComputedStyle(${demo("Bubble")}.querySelector('[data-align=end]')).alignSelf`)) == "flex-end" && (await ev(`getComputedStyle(${demo("Bubble")}.querySelector('[data-variant=ghost]')).maxWidth`)) == "100%" && (await ev(`getComputedStyle(${demo("Bubble")}.querySelector('[data-variant=muted]')).maxWidth`)) == "80%");
    ok("Bubble: reactions hang on its edge, as one labelled picture", (await ev(`${demo("Bubble")}.querySelector('[role=img]').getAttribute("aria-label")`)) == "One thumbs up" && (await ev(`getComputedStyle(${demo("Bubble")}.querySelector('[role=img]')).position`)) == "absolute");
    ok("Marker: the separator is a separator with a rule each side of its label", (await ev(`${demo("Marker")}.querySelector('[data-variant=separator]').getAttribute("role")`)) == "separator" && (await ev(`${demo("Marker")}.querySelector('[data-variant=separator]').children.length`)) == 3);
    ok("Marker: border has a rule under it; a status marker shimmers", (await ev(`getComputedStyle(${demo("Marker")}.querySelector('[data-variant=border]')).borderBottomWidth`)) == "1px" && (await ev(`[...${demo("Marker")}.querySelector('[role=status]').querySelectorAll('[data-shimmer]')].some(b=>b.offsetWidth>0)`)) && !(await ev(`[...${demo("Marker")}.querySelector('[data-variant=border]').querySelectorAll('[data-shimmer]')].some(b=>b.offsetWidth>0)`)));
    ok("Message: from=user is the end side, and its footer follows it", (await ev(`${demo("Message")}.querySelector('[data-from=user]').dataset.align`)) == "end" && (await ev(`getComputedStyle(document.querySelector('#g-footer').parentElement).textAlign`)) == "end" && (await ev(`document.querySelector('#g-footer').getBoundingClientRect().right > ${demo("Message")}.getBoundingClientRect().right - 60`)));
    ok("Message: but the bubble's own text does not", (await ev(`getComputedStyle(${demo("Message")}.querySelector('[data-from=user] [data-variant]')).textAlign`)) == "start");
    ok("MessageBranch: starts on the branch the page holds (2 of 3)", (await text("#g-branch")).trim() == "2 of 3" && (await text("#g-version")) == "Second version, with code and a list.");
    await press(`#g-branch [aria-label="Next version"]`);
    await page.sleep(80);
    ok("MessageBranch: Next writes it back (3 of 3)", (await text("#g-branch")).trim() == "3 of 3" && (await text("#g-version")) == "Third version.");
    await press(`#g-branch [aria-label="Next version"]`);
    await page.sleep(80);
    ok("MessageBranch: and wraps to the first", (await text("#g-branch")).trim() == "1 of 3" && (await text("#g-version")) == "First version: short.");
    ok("MessageAction: the label names it, the tooltip is its tip", (await ev(`document.querySelector('#g-up').getAttribute("aria-label")`)) == "Good reply" && (await ev(`document.querySelector('#g-up').nextElementSibling.getAttribute("role")`)) == "tooltip" && (await ev(`document.querySelector('#g-up').nextElementSibling.textContent`)) == "Good");
    await press("#g-up");
    await press("#g-down");
    await page.sleep(80);
    ok("MessageAction: good and bad are toggles, one at a time here", (await ev(`document.querySelector('#g-up').getAttribute("aria-pressed")`)) == "false" && (await ev(`document.querySelector('#g-down').getAttribute("aria-pressed")`)) == "true");
    ok("MessageAction: one that is not a toggle has no aria-pressed; disabled is disabled", !(await ev(`${demo("Message")}.querySelector('[aria-label=Copy]').hasAttribute("aria-pressed")`)) && (await ev(`${demo("Message")}.querySelector('[aria-label=Edit]').disabled`)));
    ok("MessageActions: a toolbar", (await ev(`${demo("Message")}.querySelector('[role=toolbar]').children.length`)) >= 5);
  });

  // ── Message Scroller ─────────────────────────────────────────────────────
  await part('Message Scroller'.replace(/"/g, ""), async () => {
    const sv = `document.querySelector('#g-scroller [role=region]')`;
    const gap = `(()=>{const v=${sv};return Math.round(v.scrollHeight-v.scrollTop-v.clientHeight)})()`;
    await ev(`document.querySelector('#g-scroller').scrollIntoView({block:"center"})`);
    await page.sleep(200);
    ok("MessageScroller: opens at its end", (await ev(gap)) < 30 && (await text("#g-stuck")) == "at its end", await ev(gap));
    await press("#g-add-line");
    await press("#g-add-line");
    await page.sleep(200);
    ok("MessageScroller: lines added, it stays at its end", (await ev(gap)) < 30 && (await ev(`!!document.querySelector('#message-line-10')`)), await ev(gap));
    await ev(`${sv}.scrollTop=0`);
    await page.sleep(200);
    ok("MessageScroller: scrolled away, the page knows and the button shows", (await text("#g-stuck")) == "scrolled away" && (await ev(`document.querySelector('#g-scroller [aria-label="Scroll to latest"]').dataset.active`)) == "true");
    await press("#g-add-line");
    await page.sleep(200);
    ok("MessageScroller: a new line does not drag a reader who scrolled away", (await ev(`${sv}.scrollTop`)) < 5);
    await press(`#g-scroller [aria-label="Scroll to latest"]`);
    await wait(`${gap} < 30`, 3000);
    ok("MessageScroller: the button goes to the end and writes the flag", (await ev(gap)) < 30 && (await wait(`document.querySelector('#g-stuck').textContent=="at its end"`, 2000)));
  });

  // ── Attachment ───────────────────────────────────────────────────────────
  await part('Attachment'.replace(/"/g, ""), async () => {
    const att = (v) => `document.querySelector('[data-attachments=${v}]')`;
    ok("Attachments: grid shows tiles, inline pills, list rows", (await ev(`${att("grid")}.children.length`)) == 6 && (await ev(`${att("grid")}.firstElementChild.offsetWidth`)) == 96 && (await ev(`${att("inline")}.firstElementChild.offsetHeight`)) == 32 && (await ev(`getComputedStyle(${att("list")}).flexDirection`)) == "column");
    ok("Attachment: the preview's icon follows the kind of file", (await ev(`[...${att("inline")}.querySelectorAll('[data-kind]')].map(k=>k.dataset.kind).join(" ")`)) == "image text audio video source-document application");
    ok("Attachment: a tile hides the name (it is the tile's title); a row shows kind and size", (await ev(`getComputedStyle(${att("grid")}.firstElementChild.children[1]).display`)) == "none" && (await ev(`${att("grid")}.firstElementChild.title`)) == "chart.png" && (await ev(`${att("list")}.firstElementChild.textContent`)) == "chart.pngimage/png · 20 KB", await ev(`${att("list")}.firstElementChild.textContent`));
    await press(`[data-attachments=inline] [aria-label="Remove notes.md"]`);
    await page.sleep(100);
    ok("Attachment: remove is handed to the page", (await text("#g-attached")) == "5 files" && (await ev(`${att("grid")}.children.length`)) == 5);
    ok("Attachment: uploading shimmers its title; error is in the danger colour", (await shimmering("[data-att=uploading]")) && !(await shimmering("[data-att=error]")) && (await ev(`getComputedStyle(document.querySelector('[data-att=error]')).color == getComputedStyle(document.querySelector('[data-att=error]')).borderTopColor`)));
    ok("Attachment: its trigger covers it and is labelled", (await ev(`${demo("Attachment")}.querySelector('[aria-label="Open chart.png"]').offsetWidth >= ${demo("Attachment")}.querySelector('[aria-label="Open chart.png"]').parentElement.clientWidth - 2`)));
  });

  // ── Trace ────────────────────────────────────────────────────────────────
  await part('Trace'.replace(/"/g, ""), async () => {
    ok("Trace: a list of lines with their statuses", (await ev(`document.querySelector('#g-trace').getAttribute("role")`)) == "list" && (await ev(`[...document.querySelectorAll('#g-trace [role=listitem]')].map(l=>l.dataset.status).join(" ")`)) == "done done running error pending");
    ok("Trace: only the running line shimmers; error is in the danger colour; pending is faded", (await ev(`[...document.querySelectorAll('#g-trace [role=listitem]')].map(l=>[...l.querySelectorAll('[data-shimmer]')].some(b=>b.offsetWidth>0)).join(" ")`)) == "false false true false false" && (await ev(`getComputedStyle(document.querySelector('#g-trace [data-status=pending]')).opacity`)) == "0.6");
    ok("Trace: a rule joins the lines behind their icons", (await ev(`(()=>{const r=document.querySelector('#g-trace').firstElementChild;const s=getComputedStyle(r);return s.position=="absolute"&&r.offsetWidth==1&&r.offsetHeight>80})()`)));
    ok("TraceCollapsible: held by the page, shut", !(await ev(`document.querySelector('#g-trace details').open`)) && (await ev(`document.querySelector('#g-trace details summary button').getAttribute("aria-expanded")`)) == "false");
    await tap("#g-trace details summary button");
    ok("TraceCollapsible: a press opens it and writes open back", (await ev(`document.querySelector('#g-trace details').open`)) && (await text("#g-trace-open")) == "the page says: open" && (await ev(`document.querySelector('#g-trace details summary button').getAttribute("aria-expanded")`)) == "true");
    await tap("#g-trace details summary button");
    ok("TraceCollapsible: and shuts it again", !(await ev(`document.querySelector('#g-trace details').open`)) && (await text("#g-trace-open")) == "the page says: closed");
    await tap("#g-trace details:nth-of-type(2) summary");
    ok("TraceCollapsible: without state it opens by the element alone", (await ev(`document.querySelectorAll('#g-trace details')[1].open`)));
  });

  // ── Questionnaire ────────────────────────────────────────────────────────
  await part('Questionnaire'.replace(/"/g, ""), async () => {
    const qn = `document.querySelector('#g-quest')`;
    const shown = () => ev(`${qn}.querySelector('legend').textContent`);
    ok("Questionnaire: a form on its first question, with progress", (await ev(`${qn}.tagName`)) == "FORM" && (await shown()) == "How big is the team?" && (await ev(`${qn}.querySelector('[role=progressbar]').textContent`)) == "Question 1 of 3" && (await ev(`${qn}.querySelector('[role=progressbar]').getAttribute("aria-valuenow")`)) == "1");
    ok("Questionnaire: single choice is the browser's radios; a required item has no Skip", (await ev(`[...${qn}.querySelectorAll('input')].map(i=>i.type).join(" ")`)) == "radio radio radio" && (await ev(`[...${qn}.querySelectorAll('button')].filter(b=>getComputedStyle(b).display!="none").map(b=>b.textContent.trim()).join(" ")`)) == "Next");
    await ev(`[...${qn}.querySelectorAll('button')].find(b=>b.textContent.trim()=="Next").click()`);
    await page.sleep(100);
    ok("Questionnaire: Next with no answer is refused, says why, and goes to the first answer", (await shown()) == "How big is the team?" && (await ev(`${qn}.querySelector('[role=alert]')?.textContent`)) == "Answer this one to continue." && (await ev(`${qn}.querySelector('fieldset').getAttribute("aria-invalid")`)) == "true" && (await ev(`document.activeElement.type`)) == "radio");
    await ev(`${qn}.querySelector('fieldset').focus()`);
    await key("b");
    ok("Questionnaire: a shortcut letter picks its answer (B: the second)", (await ev(`[...${qn}.querySelectorAll('input')].map(i=>i.checked).join(" ")`)) == "false true false" && (await text("#g-answers")) == 'answers: {"size":"small"}' && !(await ev(`!!${qn}.querySelector('[role=alert]')`)), await text("#g-answers"));
    await ev(`[...${qn}.querySelectorAll('button')].find(b=>b.textContent.trim()=="Next").click()`);
    await page.sleep(100);
    ok("Questionnaire: Next goes on; multiple choice is checkboxes, with a free answer", (await shown()) == "Which tools do you use?" && (await ev(`[...${qn}.querySelectorAll('input')].map(i=>i.type).join(" ")`)) == "checkbox checkbox checkbox text" && (await ev(`${qn}.querySelector('[role=progressbar]').textContent`)) == "Question 2 of 3");
    ok("Questionnaire: an optional item offers Skip; not the first, so Previous too", (await ev(`[...${qn}.querySelectorAll('button')].filter(b=>getComputedStyle(b).display!="none").map(b=>b.textContent.trim()).join(" ")`)) == "Previous Skip Next");
    await ev(`${qn}.querySelectorAll('input')[0].click()`);
    await ev(`${qn}.querySelectorAll('input')[2].click()`);
    await fill("#g-quest fieldset > input", "Make");
    ok("Questionnaire: several picked and one written: a list", (await text("#g-answers")) == 'answers: {"size":"small","tools":["git","docker","Make"]}', await text("#g-answers"));
    await ev(`[...${qn}.querySelectorAll('button')].find(b=>b.textContent.trim()=="Previous").click()`);
    await page.sleep(100);
    ok("Questionnaire: Previous goes back, and the answer is still there", (await shown()) == "How big is the team?" && (await ev(`[...${qn}.querySelectorAll('input')].map(i=>i.checked).join(" ")`)) == "false true false");
    await ev(`${qn}.querySelector('fieldset').focus()`);
    await key("ArrowRight");
    ok("Questionnaire: the right arrow goes on from an answered item", (await shown()) == "Which tools do you use?" && (await ev(`[...${qn}.querySelectorAll('input')].map(i=>i.type=="text"?i.value:i.checked).join(" ")`)) == "true false true Make");
    await key("ArrowRight");
    ok("Questionnaire: the last item has Submit, not Next", (await shown()) == "What are you building?" && (await ev(`[...${qn}.querySelectorAll('button')].filter(b=>getComputedStyle(b).display!="none").map(b=>b.textContent.trim()).join(" ")`)) == "Previous Skip Submit" && (await ev(`[...${qn}.querySelectorAll('button')].find(b=>b.textContent.trim()=="Submit").type`)) == "submit");
    await ev(`[...${qn}.querySelectorAll('button')].find(b=>b.textContent.trim()=="Submit").click()`);
    await page.sleep(100);
    ok("Questionnaire: Submit with the last unanswered is refused", (await text("#g-submitted")) == "submitted: " && (await ev(`${qn}.querySelector('[role=alert]')?.textContent`)) == "Answer this one, or skip it.");
    await tap("#g-quest fieldset > input");
    await page.type("A chat app");
    await key("Enter");
    await page.sleep(150);
    ok("Questionnaire: typed and Enter: submit is handed every answer", (await text("#g-submitted")) == 'submitted: {"size":"small","tools":["git","docker","Make"],"why":"A chat app"}', await text("#g-submitted"));
    await ev(`[...${qn}.querySelectorAll('button')].find(b=>b.textContent.trim()=="Skip").click()`);
    await page.sleep(100);
    ok("Questionnaire: Skip on the last submits without it", (await text("#g-submitted")) == 'submitted: {"size":"small","tools":["git","docker","Make"]}', await text("#g-submitted"));
  });

  // ── Reasoning ────────────────────────────────────────────────────────────
  await part('Reasoning'.replace(/"/g, ""), async () => {
    const rs = `document.querySelector('#g-reasoning')`;
    ok("Reasoning: shut, and it has not thought yet", !(await ev(`${rs}.open`)) && (await ev(`${rs}.querySelector('summary').textContent`)).includes("Thought for a few seconds"));
    await press("#g-think");
    await page.sleep(1150);
    ok("Reasoning: streaming opens it and says Thinking…, shimmering", (await ev(`${rs}.open`)) && (await ev(`${rs}.querySelector('summary').textContent`)).includes("Thinking…") && (await shimmering("#g-reasoning summary")) && (await ev(`${rs}.dataset.streaming`)) == "true");
    await press("#g-think");
    await page.sleep(150);
    ok("Reasoning: done, it shuts and says the seconds it measured", !(await ev(`${rs}.open`)) && (await ev(`${rs}.querySelector('summary').textContent`)).includes("Thought for 1 second") && !(await shimmering("#g-reasoning summary")), await ev(`${rs}.querySelector('summary').textContent`));
    await tap("#g-reasoning summary");
    ok("Reasoning: a press opens it afterwards (the element's own)", await ev(`${rs}.open`));
    ok("Reasoning: `duration` given is said as it is", (await ev(`document.querySelector('#g-reasoning-held summary').textContent`)).includes("Thought for 4 seconds"));
    await tap("#g-reasoning-held summary button");
    ok("Reasoning: held by the page, its trigger writes open back", (await ev(`document.querySelector('#g-reasoning-held').open`)) && (await text("#g-reason-open")) == "held: open" && (await ev(`document.querySelector('#g-reasoning-held summary button').getAttribute("aria-expanded")`)) == "true");
  });

  // ── Chain of Thought ─────────────────────────────────────────────────────
  await part('Chain of Thought'.replace(/"/g, ""), async () => {
    ok("ChainOfThought: open, three steps: complete, active, pending", (await ev(`document.querySelector('#g-cot').open`)) && (await ev(`[...document.querySelectorAll('#g-cot [data-status]')].map(s=>s.dataset.status).join(" ")`)) == "complete active pending" && (await ev(`getComputedStyle(document.querySelector('#g-cot [data-status=pending]')).opacity`)) == "0.5");
    ok("ChainOfThought: a step has its label, description, results and picture with a caption", (await ev(`document.querySelector('#g-cot [data-status=complete]').textContent`)) == "Searching for the docsmote.devexample.com" && (await ev(`document.querySelector('#g-cot [data-status=active]').textContent`)).includes("From the build page") && (await ev(`document.querySelector('#g-cot [data-status=active]').textContent`)).includes("The build, as the docs draw it"));
    await tap("#g-cot summary");
    ok("ChainOfThought: its header shuts it", !(await ev(`document.querySelector('#g-cot').open`)));
  });

  // ── Tool ─────────────────────────────────────────────────────────────────
  await part('Tool'.replace(/"/g, ""), async () => {
    ok("Tool: each state's badge", (await ev(`[...document.querySelectorAll('#g-tools summary [data-state]')].map(b=>b.textContent).join(" | ")`)) == "Pending | Running | Awaiting Approval | Responded | Denied | Completed | Error", await ev(`[...document.querySelectorAll('#g-tools summary [data-state]')].map(b=>b.textContent).join(" | ")`));
    ok("Tool: a finished one is open by itself, the others shut", (await ev(`[...document.querySelectorAll('#g-tools details')].map(d=>d.open).join(" ")`)) == "false false false false false true false");
    ok("Tool: its name is the type without tool-, or toolName", (await ev(`document.querySelector('#g-tools summary').textContent`)).startsWith("read_file") && (await ev(`document.querySelector('#g-tool-held summary').textContent`)).startsWith("deploy"));
    ok("Tool: input and output are JSON in a highlight element", (await ev(`document.querySelectorAll('#g-tools details')[5].querySelectorAll('pre').length`)) == 2 && (await ev(`document.querySelectorAll('#g-tools details')[5].querySelectorAll('pre')[1].textContent`)).replace(/\s/g, "") == '{"lines":42,"bytes":1180}');
    await tap("#g-tool-held summary button");
    ok("Tool: held by the page (open on both), a press opens it; its error shows as an alert", (await ev(`document.querySelector('#g-tool-held').open`)) && (await ev(`document.querySelector('#g-tool-held [role=alert]').textContent`)) == "ENOENT: dist/index.html was not found");
  });

  // ── Confirmation ─────────────────────────────────────────────────────────
  await part('Confirmation'.replace(/"/g, ""), async () => {
    const cf = `document.querySelector('#g-confirm')`;
    ok("Confirmation: asks, with its two actions", (await ev(`${cf}.textContent`)) == "Delete the 3 files in /tmp/cache?RejectApprove" && (await ev(`${cf}.dataset.state`)) == "approval-requested");
    await ev(`[...${cf}.querySelectorAll('button')].find(b=>b.textContent.trim()=="Approve").click()`);
    await page.sleep(100);
    ok("Confirmation: approved: it says so and the actions go", (await ev(`${cf}.textContent`)) == "You approved this" && (await ev(`${cf}.dataset.approved`)) == "true");
    await press("#g-confirm-reset");
    await page.sleep(100);
    await ev(`[...${cf}.querySelectorAll('button')].find(b=>b.textContent.trim()=="Reject").click()`);
    await page.sleep(100);
    ok("Confirmation: asked again and rejected: it says that", (await ev(`${cf}.textContent`)) == "You rejected this" && (await ev(`${cf}.dataset.state`)) == "output-denied");
  });

  // ── Plan ─────────────────────────────────────────────────────────────────
  await part('Plan'.replace(/"/g, ""), async () => {
    ok("Plan: streaming, its title and description shimmer", (await ev(`document.querySelector('#g-plan').dataset.streaming`)) == "true" && (await ev(`[...document.querySelectorAll('#g-plan summary [data-shimmer]')].filter(b=>b.offsetWidth>0).length`)) == 2);
    await ev(`${demo("Plan")}.querySelector('input[type=checkbox]').click()`);
    await page.sleep(100);
    ok("Plan: not streaming, they do not", (await ev(`[...document.querySelectorAll('#g-plan summary [data-shimmer]')].filter(b=>b.offsetWidth>0).length`)) == 0);
    ok("Plan: open, with its content and footer", (await ev(`document.querySelector('#g-plan').open`)) && (await ev(`document.querySelector('#g-plan').textContent`)).includes("3. Run the tests") && (await ev(`document.querySelector('#g-plan button').textContent`)).includes("Build"));
    await tap("#g-plan summary");
    ok("Plan: a press on its header folds it", !(await ev(`document.querySelector('#g-plan').open`)));
  });

  // ── Task, Sources, Checkpoint ────────────────────────────────────────────
  await part('Task, Sources, Checkpoint'.replace(/"/g, ""), async () => {
    ok("Task: open as it comes, with its items and a file", (await ev(`document.querySelector('#g-task').open`)) && (await ev(`document.querySelector('#g-task').textContent`)) == "Found the project filesRead docs/card.mdScanned 52 files");
    await tap("#g-task summary");
    ok("Task: its trigger shuts it", !(await ev(`document.querySelector('#g-task').open`)));
    ok("Sources: shut, saying how many", !(await ev(`document.querySelector('#g-sources').open`)) && (await ev(`document.querySelector('#g-sources summary').textContent`)) == "Used 2 sources");
    await tap("#g-sources summary");
    ok("Sources: opened, each is a link that opens elsewhere", (await ev(`document.querySelector('#g-sources').open`)) && (await ev(`[...document.querySelectorAll('#g-sources a')].map(a=>a.getAttribute("href")+" "+a.target+" "+a.textContent).join(" | ")`)) == "https://mote.dev/docs/card _blank The Mote card | https://example.com/mote _blank A second source");
    await tap("#g-checkpoint button");
    ok("Checkpoint: its trigger is handed the press and has a tip; a rule follows it", (await text("#g-restored")) == "restored 1 times" && (await ev(`document.querySelector('#g-checkpoint [role=tooltip]').textContent`)) == "Restores the files and the thread to this point" && (await ev(`document.querySelector('#g-checkpoint').lastElementChild.getAttribute("role")`)) == "separator");
  });

  // ── Queue ────────────────────────────────────────────────────────────────
  await part('Queue'.replace(/"/g, ""), async () => {
    ok("Queue: a section's label counts its items; the first section is open, the second shut", (await ev(`[...document.querySelectorAll('#g-queue summary')].map(s=>s.textContent.trim()).join(" | ")`)) == "3 Todo | 1 Queued messages" && (await ev(`[...document.querySelectorAll('#g-queue details')].map(d=>d.open).join(" ")`)) == "true false");
    ok("Queue: a done item is struck through, with its description", (await ev(`[...document.querySelectorAll('#g-queue li')].map(li=>getComputedStyle(li.querySelector('span[class]:nth-of-type(2)')).textDecorationLine).join(" ")`)) == "line-through none none none" && (await ev(`document.querySelector('#g-queue [data-completed]').dataset.completed`)) == "true", await ev(`[...document.querySelectorAll('#g-queue li')].map(li=>getComputedStyle(li.querySelector('span[class]:nth-of-type(2)')).textDecorationLine).join(" ")`));
    await press(`#g-queue [data-todo=t2]`);
    await page.sleep(100);
    ok("Queue: an item's action is handed to the page", (await ev(`[...document.querySelectorAll('#g-queue [data-completed]')].map(i=>i.dataset.completed).join(" ")`)).startsWith("true true false") && (await ev(`document.querySelector('#g-queue [data-todo=t2]').getAttribute("aria-label")`)) == "Mark as not done");
    ok("Queue: an item can carry a picture and a file", (await ev(`!!document.querySelector('#g-queue li img[alt="A screenshot"]')`)) && (await ev(`document.querySelector('#g-queue li:nth-of-type(3)').textContent`)).includes("screens.zip"));
  });

  // ── Context ──────────────────────────────────────────────────────────────
  await part('Context'.replace(/"/g, ""), async () => {
    const compact = await ev(`[...document.querySelectorAll('#g-compact [data-n]')].map(n=>n.dataset.n+"="+n.textContent).join(" ")`);
    ok("Context: numbers in short form (K, M, B)", compact == "0=0 999=999 1000=1K 1234=1.2K 12500=12.5K 999949=999.9K 999950=1M 1500000=1.5M 2000000000=2B -4200=-4.2K", compact);
    ok("Context: the trigger says the percentage (48000 of 128000) and draws a ring", (await ev(`document.querySelector('#g-context button').textContent`)) == "37.5%" && (await ev(`document.querySelector('#g-context [role=img]').style.background`)).includes("37.5%"), await ev(`document.querySelector('#g-context button').textContent`));
    await fill("#g-used", "64000");
    ok("Context: it follows the page's numbers", (await ev(`document.querySelector('#g-context button').textContent`)) == "50%");
    await fill("#g-used", "1500000");
    await fill("#g-max", "2000000");
    await hover("#g-context button");
    await wait(`document.querySelector('#g-context').nextElementSibling?.matches(':popover-open')`, 2000);
    const ctx = await ev(`document.querySelector('#g-context').nextElementSibling.innerText.replace(/\\s+/g," ")`);
    ok("Context: hovered, a card: used of max, a bar, each usage with its cost, the total", (await ev(`document.querySelector('#g-context').nextElementSibling.matches(':popover-open')`)) && ctx.includes("75% 1.5M / 2M") && ctx.includes("Input 900K • $0.09") && ctx.includes("Output 450K • $0.21") && ctx.includes("Reasoning 150K") && ctx.includes("Total cost $0.30") && (await ev(`document.querySelector('#g-context').nextElementSibling.querySelector('[role=progressbar]').firstElementChild.style.width`)) == "75%", ctx);
    ok("Context: a usage of no tokens (the cache here) is left out", !ctx.includes("Cache"));
    await away();
    await page.sleep(350);
    ok("Context: the pointer gone, the card goes", !(await ev(`document.querySelector('#g-context').nextElementSibling.matches(':popover-open')`)));
  });

  // ── Inline Citation ──────────────────────────────────────────────────────
  await part('Inline Citation'.replace(/"/g, ""), async () => {
    ok("InlineCitation: the pill names the first host and counts the rest; one source alone has no count", (await ev(`[...document.querySelectorAll('#g-cite [data-citation]')].map(p=>p.textContent).join(" | ")`)) == "mote.dev +2 | mote.dev");
    await hover(`#g-cite [data-citation]`);
    const cc = `document.querySelector('#g-cite [data-index]')`;
    await wait(`${cc}.closest('[popover]').matches(':popover-open')`, 2000);
    const moved = () => ev(`getComputedStyle(${cc}.lastElementChild.firstElementChild).translate`);
    ok("InlineCitation: hovered, the card shows the first source (1/3), Previous disabled", (await ev(`${cc}.closest('[popover]').matches(':popover-open')`)) && (await ev(`${cc}.firstElementChild.textContent`)) == "1/3" && (await ev(`${cc}.querySelector('[aria-label=Previous]').disabled`)) && (await ev(`${cc}.textContent`)).includes("The whole language on one page."));
    await ev(`${cc}.querySelector('[aria-label=Next]').click()`);
    await ev(`${cc}.querySelector('[aria-label=Next]').click()`);
    await page.sleep(450);
    ok("InlineCitation: Next twice: the third (3/3), slid along, Next disabled", (await ev(`${cc}.firstElementChild.textContent`)) == "3/3" && (await moved()).startsWith("-200%") && (await ev(`${cc}.querySelector('[aria-label=Next]').disabled`)), [await ev(`${cc}.firstElementChild.textContent`), await moved()]);
    await ev(`${cc}.querySelector('[aria-label=Previous]').click()`);
    await page.sleep(100);
    ok("InlineCitation: Previous: the second, with its quote", (await ev(`${cc}.firstElementChild.textContent`)) == "2/3" && (await ev(`${cc}.querySelector('blockquote').textContent`)) == "One file in, one page out.");
    await away();
  });

  // ── File Tree ────────────────────────────────────────────────────────────
  await part('File Tree'.replace(/"/g, ""), async () => {
    const tree = `document.querySelector('#g-tree')`;
    const rows = () => ev(`[...${tree}.querySelectorAll('[role=treeitem]')].map(r=>r.dataset.path).join(" ")`);
    const focused = () => ev(`document.activeElement.dataset.path ?? "(none)"`);
    ok("FileTree: a tree of items; the open folders' children show, in the order given", (await ev(`${tree}.getAttribute("role")`)) == "tree" && (await rows()) == "src src/app.mote src/parts src/parts/button.mote src/parts/card.mote src/lib tests README.md", await rows());
    ok("FileTree: levels, expanded and selected are said", (await ev(`[...${tree}.querySelectorAll('[role=treeitem]')].map(r=>r.getAttribute("aria-level")+(r.getAttribute("aria-expanded")??"-")[0]+(r.getAttribute("aria-selected")=="true"?"*":"")).join(" ")`)) == "1t 2-* 2t 3- 3- 2f 1f 1-");
    ok("FileTree: one item is in the tab order", (await ev(`[...${tree}.querySelectorAll('[role=treeitem]')].filter(r=>r.tabIndex==0).length`)) == 1);
    await ev(`${tree}.scrollIntoView({block:"center"})`);
    await ev(`${tree}.querySelector('[role=treeitem]').focus()`);
    await key("ArrowDown");
    await key("ArrowDown");
    ok("FileTree: down, down: the keyboard is on src/parts", (await focused()) == "src/parts", await focused());
    await key("ArrowLeft");
    ok("FileTree: left closes the folder (written to the page's list)", (await rows()) == "src src/app.mote src/parts src/lib tests README.md" && (await text("#g-tree-state")).startsWith("open: src ·"), await text("#g-tree-state"));
    await key("ArrowLeft");
    ok("FileTree: left again goes to its parent", (await focused()) == "src");
    await key("End");
    ok("FileTree: End goes to the last item", (await focused()) == "README.md");
    await key("Enter");
    await page.sleep(100);
    ok("FileTree: Enter chooses a file: selectedPath written, and the page handed the path", (await text("#g-tree-state")).endsWith("selected: README.md · pressed: README.md") && (await ev(`${tree}.querySelector('[data-path="README.md"]').getAttribute("aria-selected")`)) == "true", await text("#g-tree-state"));
    await key("ArrowUp");
    await key("ArrowRight");
    ok("FileTree: up to tests, right opens it", (await focused()) == "tests" && (await rows()).endsWith("tests tests/app.test.mjs README.md"));
    await key("ArrowRight");
    ok("FileTree: right on an open folder goes into it", (await focused()) == "tests/app.test.mjs");
    await key("Home");
    await key(" ");
    await page.sleep(400);
    ok("FileTree: Home, then Space on a folder toggles it", (await focused()) == "src" && (await rows()) == "src tests tests/app.test.mjs README.md", await rows());
    await tap(`#g-tree [data-path="src"]`);
    await tap(`#g-tree [data-path="src/app.mote"]`);
    ok("FileTree: by pointer too: a press opens a folder, and chooses a file", (await text("#g-tree-state")).includes("selected: src/app.mote · pressed: src/app.mote"));
    const hand = `document.querySelector('#g-tree-hand')`;
    ok("FileTree: composed by hand, a folder is the element's own (open as it starts), its children a group", (await ev(`${hand}.querySelector('details').open`)) && (await ev(`${hand}.querySelector('details [role=group]').children.length`)) == 2 && !(await ev(`${hand}.querySelectorAll('details')[1].open`)));
    await ev(`${hand}.querySelector('[data-path="LICENSE"]').focus()`);
    await key("Enter");
    ok("FileTree: a file by hand is chosen by Enter and writes selectedPath", (await text("#g-tree-state")).includes("selected: LICENSE") && (await ev(`${hand}.querySelector('[data-path="LICENSE"]').getAttribute("aria-selected")`)) == "true");
  });

  // ── Model Selector ───────────────────────────────────────────────────────
  await part('Model Selector'.replace(/"/g, ""), async () => {
    const ms = `document.querySelector('#g-model')`;
    ok("ModelSelector: the button shows the chosen model and its roundel", (await ev(`${ms}.querySelector('button').textContent`)) == "oOtter 4" && (await ev(`${ms}.querySelector('[role=img]').getAttribute("aria-label")`)) == "otter logo" && (await ev(`${ms}.querySelector('button').getAttribute("aria-haspopup")`)) == "dialog");
    await tap("#g-model button");
    await page.sleep(200);
    ok("ModelSelector: opened: a modal, open written to the page, the search focused", (await ev(`${ms}.querySelector('dialog').matches(':modal')`)) && (await text("#g-model-state")) == "value: otter-4 · open: true" && (await ev(`document.activeElement.getAttribute("role")`)) == "combobox");
    ok("ModelSelector: a listbox in groups, the chosen one marked and under the keyboard", (await ev(`[...${ms}.querySelectorAll('[role=group]')].map(g=>g.getAttribute("aria-label")+":"+g.querySelectorAll('[role=option]').length).join(" ")`)) == "Mote:2 Others:3" && (await ev(`${ms}.querySelector('[aria-selected=true]').dataset.value`)) == "otter-4" && (await ev(`${ms}.querySelector('[data-active]').dataset.value`)) == "otter-4" && (await ev(`document.activeElement.getAttribute("aria-activedescendant")`)) == (await ev(`${ms}.querySelector('[data-active]').id`)));
    await key("ArrowDown");
    await key("ArrowDown");
    ok("ModelSelector: down, down: two on", (await ev(`${ms}.querySelector('[data-active]').dataset.value`)) == "magpie-pro");
    await key("ArrowDown");
    ok("ModelSelector: and round to the first", (await ev(`${ms}.querySelector('[data-active]').dataset.value`)) == "mote-large");
    await key("ArrowUp");
    ok("ModelSelector: up from the first is the last", (await ev(`${ms}.querySelector('[data-active]').dataset.value`)) == "magpie-pro");
    await page.type("mote");
    await page.sleep(100);
    ok("ModelSelector: typing narrows it, the keyboard on the first left", (await ev(`[...${ms}.querySelectorAll('[role=option]')].map(o=>o.dataset.value).join(" ")`)) == "mote-large mote-small" && (await ev(`${ms}.querySelector('[data-active]').dataset.value`)) == "mote-large");
    await page.type("zz");
    await page.sleep(100);
    ok("ModelSelector: nothing by that name: it says so", (await ev(`${ms}.querySelectorAll('[role=option]').length`)) == 0 && (await ev(`${ms}.querySelector('[role=listbox]').textContent`)) == "No models found.");
    await key("Backspace", { windowsVirtualKeyCode: 8 });
    await key("Backspace", { windowsVirtualKeyCode: 8 });
    await key("ArrowDown");
    await key("Enter");
    await page.sleep(150);
    ok("ModelSelector: Enter chooses: value and open written back, the window shut", (await text("#g-model-state")) == "value: mote-small · open: false" && !(await ev(`${ms}.querySelector('dialog').open`)) && (await ev(`${ms}.querySelector('button').textContent`)) == "mMote Small", await text("#g-model-state"));
    await tap("#g-model button");
    await page.sleep(150);
    await key("Escape");
    await page.sleep(150);
    ok("ModelSelector: Escape shuts it, and the page knows", !(await ev(`${ms}.querySelector('dialog').open`)) && (await text("#g-model-state")) == "value: mote-small · open: false");
    await tap("#g-model button");
    await page.sleep(150);
    await ev(`${ms}.querySelector('[data-value="otter-4-mini"]').click()`);
    await page.sleep(150);
    ok("ModelSelector: opened again (so the page knew), and a press on an item chooses it", (await text("#g-model-state")) == "value: otter-4-mini · open: false");
    await tap("#g-manual");
    await page.sleep(150);
    const md = `document.querySelector('#g-manual').parentElement.querySelector('dialog')`;
    ok("ModelSelector: composed by hand: its trigger opens the window, named by its title", (await ev(`${md}.open`)) && (await ev(`${md}.getAttribute("aria-label")`)) == "Models" && (await ev(`${md}.querySelector('[role=separator]') != null`)) && (await ev(`${md}.textContent`)).includes("⌘1"));
    await ev(`${md}.querySelector('[data-value="otter-4"]').click()`);
    await page.sleep(150);
    ok("ModelSelector: and an item's press is the page's to act on", (await ev(`document.querySelector('#g-manual').textContent`)) == "mootter-4" && !(await ev(`${md}.open`)), await ev(`document.querySelector('#g-manual').textContent`));
  });

  // ── Prompt Input ─────────────────────────────────────────────────────────
  await part('Prompt Input'.replace(/"/g, ""), async () => {
    const pi = `document.querySelector('#g-prompt')`;
    const pstate = () => text("#g-prompt-state");
    ok("PromptInput: a form; its files show above the text as pills with remove buttons", (await ev(`${pi}.tagName`)) == "FORM" && (await ev(`[...${pi}.querySelectorAll('[data-variant=inline]')].map(a=>a.textContent).join(" ")`)) == "sketch.png brief.pdf" && (await ev(`${pi}.querySelectorAll('[aria-label^=Remove]').length`)) == 2);
    const h0 = await ev(`${pi}.querySelector('textarea').offsetHeight`);
    await tap("#g-prompt textarea");
    await page.type("one");
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16 });
    for (let i = 0; i < 3; i++) await key("Enter", { modifiers: 8 });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16 });
    await page.type("two");
    const h1 = await ev(`${pi}.querySelector('textarea').offsetHeight`);
    ok("PromptInput: Shift+Enter breaks the line and does not send; the field grows with its text", (await ev(`${pi}.querySelector('textarea').value`)) == "one\n\n\ntwo" && (await pstate()).startsWith("sent:  ·") && h1 > h0 + 40, [h0, h1, await pstate()]);
    await fill("#g-prompt textarea", Array(30).fill("line").join("\n"));
    ok("PromptInput: up to its most (192), then it scrolls inside", (await ev(`${pi}.querySelector('textarea').offsetHeight`)) == 192 && (await ev(`${pi}.querySelector('textarea').scrollHeight`)) > 192, await ev(`${pi}.querySelector('textarea').offsetHeight`));
    await fill("#g-prompt textarea", "Hello there");
    ok("PromptInput: and shrinks back", (await ev(`${pi}.querySelector('textarea').offsetHeight`)) == h0);
    // An input method composing: its Enter is not ours.
    await ev(`${pi}.querySelector('textarea').focus()`);
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Process", code: "Enter", windowsVirtualKeyCode: 229 });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Process", code: "Enter", windowsVirtualKeyCode: 229 });
    await ev(`(()=>{const t=${pi}.querySelector('textarea');t.value="Hello there 日本";t.dispatchEvent(new Event("input",{bubbles:true}))})()`);
    await page.sleep(80);
    ok("PromptInput: Enter that settles an input method's text does not send", (await pstate()).startsWith("sent:  ·") && (await ev(`${pi}.querySelector('textarea').value`)) == "Hello there 日本");
    await drop("#g-prompt", "notes.txt", "text/plain");
    ok("PromptInput: a dropped file of a kind not in `accept` is refused, and the page told why", (await pstate()).endsWith("error: notes.txt is not a kind of file this takes.") && (await ev(`${pi}.querySelector('[role=alert]').textContent`)) == "notes.txt is not a kind of file this takes." && (await pstate()).includes("files: 2"), await pstate());
    await drop("#g-prompt", "big.png", "image/png", 2000001);
    ok("PromptInput: one over maxFileSize is refused", (await pstate()).endsWith("error: big.png is too large.") && (await pstate()).includes("files: 2"));
    await drop("#g-prompt", "ok.md", "text/markdown", 300);
    ok("PromptInput: one that fits is added (by its extension: .md), and the error clears", (await pstate()).includes("files: 3") && (await pstate()).endsWith("error: ") && !(await ev(`!!${pi}.querySelector('[role=alert]')`)) && (await ev(`[...${pi}.querySelectorAll('[data-variant=inline]')].pop().textContent`)) == "ok.md");
    await drop("#g-prompt", "more.png", "image/png");
    ok("PromptInput: past maxFiles it is refused", (await pstate()).endsWith("error: No more than 3 files.") && (await pstate()).includes("files: 3"));
    await press(`#g-prompt [aria-label="Remove brief.pdf"]`);
    await page.sleep(80);
    ok("PromptInput: an attachment's remove button takes it from the page's list", (await pstate()).includes("files: 2"));
    await tap("#g-web");
    ok("PromptInputButton: a toggle says it is pressed; its tooltip is its tip", (await ev(`document.querySelector('#g-web').getAttribute("aria-pressed")`)) == "true" && (await pstate()).includes("web: true") && (await ev(`document.querySelector('#g-web').nextElementSibling.textContent`)) == "Search the web");
    await tap("#g-mode button");
    await page.sleep(150);
    ok("PromptInputSelect: its button opens a list of options, the chosen one marked", (await ev(`document.querySelector('#g-mode').nextElementSibling.matches(':popover-open')`)) && (await ev(`[...document.querySelector('#g-mode').nextElementSibling.querySelectorAll('[role=option]')].map(o=>o.textContent+(o.getAttribute("aria-selected")=="true"?"*":"")).join(" ")`)) == "Agent* Ask Plan");
    await ev(`document.querySelector('#g-mode').nextElementSibling.querySelectorAll('[role=option]')[2].click()`);
    await page.sleep(100);
    ok("PromptInputSelect: a press chooses, writes the value back and shuts it", (await pstate()).includes("mode: Plan") && (await ev(`document.querySelector('#g-mode button').textContent`)) == "Plan" && !(await ev(`document.querySelector('#g-mode').nextElementSibling.matches(':popover-open')`)));
    await tap(`#g-prompt [aria-label=Add]`);
    await page.sleep(150);
    const menu = `document.querySelector('#g-prompt [role=menu]')`;
    ok("PromptInputActionMenu: its + opens a menu: add files, and the page's own item", (await ev(`${menu}.matches(':popover-open')`)) && (await ev(`[...${menu}.querySelectorAll('[role=menuitem]')].map(i=>i.textContent).join(" | ")`)) == "Add photos or files | Search the web");
    await ev(`${menu}.querySelectorAll('[role=menuitem]')[1].click()`);
    await page.sleep(100);
    ok("PromptInputActionMenu: an item acts and shuts the menu", !(await ev(`${menu}.matches(':popover-open')`)));
    ok("PromptInputSpeechButton: a labelled toggle for speech.listen", (await ev(`${pi}.querySelector('[aria-label=Dictate]').getAttribute("aria-pressed")`)) == "false");
    await hover(`#g-prompt [aria-label="What it can see"]`);
    await wait(`[...document.querySelectorAll('#g-prompt [popover]')].some(p=>p.matches(':popover-open')&&p.textContent.includes("Open files"))`, 2000);
    ok("PromptInputHoverCard: hovered, it shows its tabs: a label and items", await ev(`[...document.querySelectorAll('#g-prompt [popover]')].some(p=>p.matches(':popover-open')&&p.textContent=="Open filessrc/app.moteREADME.md")`));
    await away();
    const sub = `${pi}.querySelector('button[data-status]')`;
    const subs = [];
    for (const s of ["submitted", "streaming", "error", "ready"]) {
      await ev(`[...${demo("Prompt Input")}.querySelectorAll('[role=tab]')].find(t=>t.textContent=="${s}").click()`);
      await page.sleep(80);
      subs.push(s + ":" + (await ev(`${sub}.getAttribute("aria-label")+"/"+${sub}.type+"/"+${sub}.querySelector('svg').innerHTML.length`)));
    }
    ok("PromptInputSubmit: its icon and what it does follow the status (a different drawing for each)", /^submitted:Sending\/button\/(\d+) streaming:Stop\/button\/(\d+) error:Send\/submit\/(\d+) ready:Send\/submit\/(\d+)$/.test(subs.join(" ")) && new Set(subs.map((s) => s.split("/")[2])).size == 4, subs);
    await ev(`[...${demo("Prompt Input")}.querySelectorAll('[role=tab]')].find(t=>t.textContent=="streaming").click()`);
    await tap("#g-prompt button[data-status]");
    ok("PromptInputSubmit: while streaming, a press is Stop (handed to the page), not a send", (await ev(`${pi}.dataset.status`)) == "ready" && (await pstate()).startsWith("sent:  ·"));
    await tap("#g-prompt textarea");
    await ev(`${pi}.querySelector('textarea').setSelectionRange(99,99)`);
    await key("Enter");
    await page.sleep(120);
    ok("PromptInput: Enter sends: submit is handed {text, files}, then both are emptied", (await pstate()).startsWith("sent: Hello there 日本 · 2 files ·") && (await pstate()).includes("files: 0") && (await ev(`${pi}.querySelector('textarea').value`)) === "" && !(await ev(`!!${pi}.querySelector('[data-variant=inline]')`)), await pstate());
    await key("Enter");
    await page.sleep(120);
    ok("PromptInput: Enter on nothing sends nothing and leaves no line break", (await pstate()).startsWith("sent: Hello there 日本 · 2 files ·") && (await ev(`${pi}.querySelector('textarea').value`)) === "", JSON.stringify(await ev(`${pi}.querySelector('textarea').value`)));
    await page.type("By the button");
    await tap("#g-prompt button[data-status]");
    await page.sleep(100);
    ok("PromptInput: the submit button sends too", (await pstate()).startsWith("sent: By the button · 0 files ·"));
    const cmd = `[...${demo("Prompt Input")}.querySelectorAll('[role=listbox]')].pop()`;
    await fill(`[data-demo="Prompt Input"] input[role=combobox]`, "do");
    ok("PromptInputCommand: the page narrows the list by its search", (await ev(`[...${cmd}.querySelectorAll('[role=group] [role=option]')].map(o=>o.textContent).join(" | ")`)) == "Search the docs");
    await fill(`[data-demo="Prompt Input"] input[role=combobox]`, "zzz");
    ok("PromptInputCommand: and says when nothing is left", (await ev(`${cmd}.textContent`)).startsWith("No command by that name."));
  });

  // ── Suggestion ───────────────────────────────────────────────────────────
  await part('Suggestion'.replace(/"/g, ""), async () => {
    ok("Suggestions: one row that scrolls sideways, its edges faded", (await ev(`(()=>{const s=document.querySelector('#g-suggestions');const c=getComputedStyle(s);return s.scrollWidth>s.clientWidth&&c.overflowX=="auto"&&(c.maskImage||c.webkitMaskImage).includes("gradient")&&new Set([...s.children].map(b=>b.offsetTop)).size==1})()`)));
    await press(`#g-suggestions button:nth-of-type(3)`);
    await page.sleep(80);
    ok("Suggestion: a press hands its text to the page", (await text("#g-suggested")) == "asked: How do I deploy?");
  });

  // ── Stack Trace ──────────────────────────────────────────────────────────
  await part('Stack Trace'.replace(/"/g, ""), async () => {
    const st = `document.querySelector('#g-stack')`;
    const frames = () => ev(`JSON.stringify([...${st}.querySelectorAll('[data-frame]')].map(f=>[f.querySelector('[data-part=fn]')?.textContent.trim() ?? "", f.querySelector('[data-part=file]')?.textContent ?? "", f.querySelector('[data-part=pos]')?.textContent ?? "", f.dataset.internal=="true"?"internal":""].join("§")))`);
    const head = () => ev(`${st}.querySelector('[data-part=type]').textContent+"§"+${st}.querySelector('[data-part=message]').textContent`);
    ok("StackTrace (Node): the error's kind and message", (await head()) == "TypeError§Cannot read properties of undefined (reading 'map')", await head());
    const f1 = JSON.parse(await frames());
    ok("StackTrace (Node): frames as fn, file, line and column; node_modules and node: are internal", JSON.stringify(f1) == JSON.stringify(["renderList§/app/src/components/List.tsx§:42:18§", "async Promise.all (index 0)§§§", "Object.<anonymous>§/app/node_modules/react-dom/cjs/react-dom.development.js§:14985:18§internal", "§node:internal/process/task_queues§:95:5§internal"]), f1);
    ok("StackTrace: internal frames are dimmed", (await ev(`[...${st}.querySelectorAll('[data-frame]')].map(f=>getComputedStyle(f).opacity).join(" ")`)) == "1 1 0.5 0.5");
    await press(`#g-stack [data-part=file]`);
    await page.sleep(80);
    ok("StackTrace: a press on a path hands the page {file, line, col}", (await text("#g-frame")) == "pressed: /app/src/components/List.tsx:42:18");
    await ev(`${demo("Stack Trace")}.querySelector('input[type=checkbox]').click()`);
    await page.sleep(100);
    ok("StackTrace: showInternalFrames=false leaves them out", JSON.parse(await frames()).length == 2);
    await ev(`${demo("Stack Trace")}.querySelector('input[type=checkbox]').click()`);
    await fill("#g-trace-src", "Uncaught ReferenceError: total is not defined\n    at HTMLButtonElement.onClick (https://shop.example.com/assets/cart-4f2a.js:118:9)\n    at new Cart (https://shop.example.com/assets/cart-4f2a.js:12:5)\n    at <anonymous>:1:1\n    at eval (eval at run (https://shop.example.com/assets/vendor.js:2:100), <anonymous>:3:7)");
    ok("StackTrace (browser): Uncaught is dropped; the kind and message read", (await head()) == "ReferenceError§total is not defined", await head());
    const f2 = JSON.parse(await frames());
    ok("StackTrace (browser): URLs keep their colons; `new`, <anonymous> and eval frames read", JSON.stringify(f2.slice(0, 3)) == JSON.stringify(["HTMLButtonElement.onClick§https://shop.example.com/assets/cart-4f2a.js§:118:9§", "new Cart§https://shop.example.com/assets/cart-4f2a.js§:12:5§", "§<anonymous>§:1:1§internal"]) && f2.length == 4 && f2[3].startsWith("eval§") && f2[3].includes(":3:7"), f2);
    await fill("#g-trace-src", "Error [ERR_MODULE_NOT_FOUND]: Cannot find package 'left-pad' imported from /srv/app/index.mjs\n    at packageResolve (node:internal/modules/esm/resolve:854:9)\n    at async ModuleLoader.load (node:internal/modules/esm/loader:403:7)\n    at file:///srv/app/index.mjs:3:1\n    at C:\\Users\\ada\\app\\build.js:10:22\n    at process.processTicksAndRejections (node:internal/process/task_queues:95:5)");
    ok("StackTrace (Node ESM): a message with a code keeps its whole first line", (await head()) == "§Error [ERR_MODULE_NOT_FOUND]: Cannot find package 'left-pad' imported from /srv/app/index.mjs" || (await head()) == "Error§[ERR_MODULE_NOT_FOUND]: Cannot find package 'left-pad' imported from /srv/app/index.mjs", await head());
    const f3 = JSON.parse(await frames());
    ok("StackTrace (Node ESM): async frames, file:// and Windows paths, node: internals", JSON.stringify(f3) == JSON.stringify(["packageResolve§node:internal/modules/esm/resolve§:854:9§internal", "async ModuleLoader.load§node:internal/modules/esm/loader§:403:7§internal", "§file:///srv/app/index.mjs§:3:1§", "§C:\\Users\\ada\\app\\build.js§:10:22§", "process.processTicksAndRejections§node:internal/process/task_queues§:95:5§internal"]), f3);
    await fill("#g-trace-src", "render@https://example.com/app.js:10:15\nupdate@https://example.com/app.js:42:3\n@https://example.com/app.js:99:1");
    const f4 = JSON.parse(await frames());
    ok("StackTrace (Firefox and Safari): fn@file:line:col reads too; no error line, no kind", JSON.stringify(f4) == JSON.stringify(["render§https://example.com/app.js§:10:15§", "update§https://example.com/app.js§:42:3§", "§https://example.com/app.js§:99:1§"]), f4);
    ok("StackTrace: it folds (the header is its trigger), with a copy button that does not fold it", (await ev(`${st}.open`)) && (await ev(`${st}.querySelector('summary [aria-label="Copy stack trace"]') != null`)));
    await tap(`#g-stack summary [aria-label="Copy stack trace"]`);
    await page.sleep(150);
    let clip2 = "(clipboard not readable here)";
    try {
      clip2 = await ev(`navigator.clipboard.readText()`);
    } catch (e) {}
    ok("StackTrace: Copy copies the trace, says Copied, and leaves it open", (await ev(`${st}.open`)) && (await ev(`!!${st}.querySelector('summary [aria-label="Copied"]')`)) && (clip2.startsWith("render@https://example.com") || clip2 == "(clipboard not readable here)"), clip2.slice(0, 40));
    await tap("#g-stack summary [data-part=message]");
    ok("StackTrace: a press on the header shuts it", !(await ev(`${st}.open`)));
  });

  // ── Terminal ─────────────────────────────────────────────────────────────
  await part('Terminal'.replace(/"/g, ""), async () => {
    const spans = () =>
      ev(`JSON.stringify([...${term}.querySelectorAll('[data-line]')].map(l=>[...l.querySelectorAll('span:not([data-cursor])')].map(s=>{const c=getComputedStyle(s);return s.textContent+"{"+[s.style.color=="inherit"?"":s.style.color.replace(/ /g,""),s.style.background.replace(/ /g,"").replace("transparent",""),c.fontWeight=="700"?"bold":"",c.opacity=="0.6"?"dim":"",c.fontStyle=="italic"?"italic":"",c.textDecorationLine=="underline"?"underline":""].filter(Boolean).join(",")+"}"}).join("")))`);
    ok("Terminal: its demo output: colours, and the line a carriage return rewrote", (await ev(`[...${term}.querySelectorAll('[data-line]')].map(l=>l.textContent).join("/")`)) == "✓ compiled app.mote in 41ms/warn 1 name is never read/256 colours 24-bit underlined italic  on red /loading 100%/done", await ev(`[...${term}.querySelectorAll('[data-line]')].map(l=>l.textContent).join("/")`));
    ok("Terminal: a labelled log with a header, a title and a copy button", (await ev(`${term}.querySelector('[role=log]').getAttribute("aria-label")`)) == "Terminal output" && (await ev(`${term}.firstElementChild.textContent`)) == "Terminal" && (await ev(`!!${term}.querySelector('[aria-label="Copy output"]')`)));
    const R = "rgb(248,113,113)", G = "rgb(74,222,128)";
    const table = [
      ["a colour, then reset", `${ESC}[31mred${ESC}[0m plain`, [`red{${R}} plain{}`]],
      ["bold, underline and green together; 22 and 24 take two away", `${ESC}[1;4;32mB${ESC}[22;24mN`, [`B{${G},bold,underline}N{${G}}`]],
      ["256 colours: the cube (196, 21) and the greys (244)", `${ESC}[38;5;196mX${ESC}[38;5;21mY${ESC}[38;5;244mZ`, ["X{rgb(255,0,0)}Y{rgb(0,0,255)}Z{rgb(128,128,128)}"]],
      ["256 colours: the first 16 are the named ones", `${ESC}[38;5;1mA${ESC}[38;5;10mB`, [`A{${R}}B{rgb(134,239,172)}`]],
      ["24-bit, text and background", `${ESC}[38;2;1;2;3mY${ESC}[48;2;4;5;6mZ`, ["Y{rgb(1,2,3)}Z{rgb(1,2,3),rgb(4,5,6)}"]],
      ["dim, then italic as well", `${ESC}[2mdim${ESC}[3mit`, ["dim{dim}it{dim,italic}"]],
      ["bright white on red", `${ESC}[97;41m W ${ESC}[0m`, [` W {rgb(250,250,250),${R}}`]],
      ["bright black (90), then the default colour (39)", `${ESC}[90mgrey${ESC}[39mdef`, ["grey{rgb(113,113,122)}def{}"]],
      ["inverse", `${ESC}[7minv${ESC}[27mnot`, ["inv{rgb(11,11,14),rgb(228,228,231)}not{}"]],
      ["a carriage return: what follows overwrites the line", "abcdef\rxy", ["xycdef{}"]],
      ["a carriage return keeps the colours of what it left", `${ESC}[31mabcd${ESC}[0m\rxy`, [`xy{}cd{${R}}`]],
      ["\\r\\n is one line break", "a\r\nb", ["a{}", "b{}"]],
      ["erase line (2K) after a carriage return", `progress 10%\r${ESC}[2Kdone`, ["done{}"]],
      ["erase to the end of the line (K)", `abcdef\rxy${ESC}[K`, ["xy{}"]],
      ["other escapes are dropped: cursor hide, cursor up, a title", `${ESC}[?25lshown${ESC}[1A${ESC}]0;title\x07 too`, ["shown too{}"]],
      ["an empty reset (ESC[m) resets", `${ESC}[1mb${ESC}[mn`, ["b{bold}n{}"]],
      ["a blank line stays a line", "a\n\nb", ["a{}", "", "b{}"]],
    ];
    // The gallery's box reads \\e, \\r, \\n and \\a as the characters (a textarea keeps no carriage return).
    const typed = (s) => s.replaceAll(ESC, "\\e").replaceAll("\r", "\\r").replaceAll("\n", "\\n").replaceAll("\x07", "\\a");
    for (const [what, input, want] of table) {
      await fill("#g-ansi-src", typed(input));
      const got = JSON.parse(await spans());
      ok("Terminal ANSI: " + what, JSON.stringify(got) == JSON.stringify(want), got);
    }
    await ev(`${demo("Terminal")}.querySelector('input[type=checkbox]').click()`);
    await page.sleep(100);
    ok("Terminal: streaming shows a spinner (a status) and a cursor at the end", (await ev(`${term}.dataset.streaming`)) == "true" && (await ev(`!!${term}.querySelector('[role=status]')`)) && (await ev(`${term}.querySelector('[data-cursor]').parentElement == [...${term}.querySelectorAll('[data-line]')].pop()`)));
    await fill("#g-ansi-src", Array.from({ length: 60 }, (_, i) => "line " + i).join("\\n"));
    await page.sleep(200);
    ok("Terminal: long output scrolls inside it and stays at its end", await ev(`(()=>{const o=${term}.querySelector('[role=log]');return o.scrollHeight>o.clientHeight&&o.scrollHeight-o.scrollTop-o.clientHeight<30})()`));
    await press(`#g-terminal [aria-label=Clear]`);
    await page.sleep(100);
    ok("Terminal: Clear is handed to the page", (await ev(`document.querySelector('#g-ansi-src').value`)) == " " && (await ev(`${term}.querySelectorAll('[data-line]').length`)) == 1);
  });

  // ── Test Results ─────────────────────────────────────────────────────────
  await part('Test Results'.replace(/"/g, ""), async () => {
    const tr = `document.querySelector('#g-tests')`;
    ok("TestResults: the summary's counts and time (1504 ms as 1.50s)", (await ev(`[...${tr}.querySelectorAll('[data-count]')].map(c=>c.textContent).join(" ")`)) == "10 passed 2 failed 1 skipped" && (await ev(`${tr}.firstElementChild.lastElementChild.textContent`)) == "1.50s");
    ok("TestResults: a bar of passed and failed, and the share that passed", (await ev(`[...${tr}.querySelector('[role=progressbar]').children].map(c=>Math.round(parseFloat(c.style.width))).join(" ")`)) == "77 15" && (await ev(`${tr}.querySelector('[role=progressbar]').nextElementSibling.textContent`)) == "10/13 tests passed77%" && (await ev(`${tr}.querySelector('[role=progressbar]').getAttribute("aria-valuenow")`)) == "10");
    ok("TestSuite: the first open, the second shut; each with its status and stats", (await ev(`[...${tr}.querySelectorAll('details')].map(d=>d.dataset.suite+":"+d.open+":"+d.querySelector('summary').textContent).join(" | ")`)) == "auth:true:auth1 passed1 failed1 skipped | parser:false:parser9 passed");
    ok("Test: each with its status as a labelled picture, its name and its time", (await ev(`[...${tr}.querySelector('details').querySelectorAll('[data-test]')].map(t=>t.querySelector('[role=img]').getAttribute("aria-label")+":"+t.dataset.test+":"+(t.firstElementChild.lastElementChild.textContent.endsWith("ms")?t.firstElementChild.lastElementChild.textContent:"")).join(" | ")`)) == "passed:logs in:12ms | failed:logs out:40ms | skipped:resets a password: | running:refreshes a token:");
    ok("TestError: the failed test's message and stack", (await ev(`${tr}.querySelector('[data-test="logs out"]').lastElementChild.textContent`)) == "Expected 200, got 500  at logout (auth.test.ts:20:5)\n  at run (runner.ts:8:3)" && (await ev(`${tr}.querySelector('[data-test="logs out"] pre') != null`)));
    await tap("#g-tests details:nth-of-type(2) summary");
    ok("TestSuite: a press opens a suite", await ev(`${tr}.querySelectorAll('details')[1].open`));
  });

  // ── Subagent ─────────────────────────────────────────────────────────────
  await part('Subagent'.replace(/"/g, ""), async () => {
    const ag = `document.querySelector('#g-agent')`;
    ok("Agent: its name, its model, its instructions", (await ev(`${ag}.firstElementChild.textContent`)) == "Researchermote-small" && (await ev(`${ag}.textContent`)).includes("Find what the docs say, and quote it. Do not guess."));
    ok("AgentTool: shut, described", (await ev(`[...${ag}.querySelectorAll('details')].map(d=>d.dataset.tool+":"+d.open+":"+d.querySelector('summary').textContent).join(" | ")`)) == "search:false:Search the docs | read:false:Read a page");
    await tap("#g-agent details summary");
    ok("AgentTool: opened, its schema as JSON", (await ev(`${ag}.querySelector('details').open`)) && JSON.parse(await ev(`${ag}.querySelector('details pre').textContent`)).required[0] == "query");
    ok("AgentOutput: the schema as code", (await ev(`[...${ag}.querySelectorAll('pre')].pop().textContent`)).startsWith("z.object({"));
  });

  // ── Dark, and a phone's width ────────────────────────────────────────────
  await part("Dark, and a phone's width".replace(/"/g, ""), async () => {
    await ev(`scrollTo(0,0)`);
    const bg = `getComputedStyle(document.body).backgroundColor+"/"+getComputedStyle(document.querySelector('#chat [data-variant=muted]')).color`;
    const light = await ev(bg);
    if (process.env.SHOT) await page.shot(process.env.SHOT + "-light.png");
    await press("#scheme");
    await page.sleep(150);
    ok("the scheme button turns the page dark, the parts with it", (await ev(bg)) != light && (await ev(`document.documentElement.dataset.scheme`)) == "dark", [light, await ev(bg)]);
    ok("the terminal is dark in both", (await ev(`getComputedStyle(${term}).backgroundColor`)) == "rgb(11, 11, 14)");
    if (process.env.SHOT) await page.shot(process.env.SHOT + "-dark.png");
    await page.size(390, 800);
    await page.sleep(250);
    ok("at a phone's width nothing is wider than the page", (await ev(`document.documentElement.scrollWidth`)) <= 390, await ev(`document.documentElement.scrollWidth`));
    ok("the chat still fits: the prompt and its tools inside it", (await ev(`document.querySelector('#prompt').getBoundingClientRect().right`)) <= 390 && (await ev(`document.querySelector('#prompt button[data-status]').getBoundingClientRect().right`)) <= 390);
    if (process.env.SHOT) await page.shot(process.env.SHOT + "-phone.png");
    await press("#scheme");
    await page.size(1200, 900);
  });

  return out;
};
