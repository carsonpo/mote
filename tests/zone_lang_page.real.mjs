// What a large chat app asked of a page, second batch (tests/zone_lang_page/app.mote).
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const press = async (id) => {
    await q(`document.querySelector('#${id}').scrollIntoView({block:'center'})`);
    await page.click(`#${id}`);
    await page.sleep(60);
  };
  // (A narrow no-break space is how some languages part a clock from its AM: said as a space.)
  const plain = (s) => s.replace(/[  ]/g, " ");

  out.push("-- time: a moment in a zone and a language");
  // The browser is told it is in Los Angeles and reads American English.
  await page.send("Emulation.setTimezoneOverride", { timezoneId: "America/Los_Angeles" });
  await page.send("Emulation.setLocaleOverride", { locale: "en-US" });
  await page.reload();
  await page.sleep(300);
  const time = async (what) => {
    for (const id of ["t-clock", "t-seconds", "t-date", "t-full", "t-styles", "t-parts", "t-tomorrow", "t-words", "t-week", "t-day"]) out.push(`${what}: ${plain(await text(id))}`);
  };
  await time("Tokyo, in German, 24 hours");
  await press("new-york");
  await time("New York, in American English, 12 hours");
  await press("nowhere");
  out.push("a zone and a language nobody knows are this device's own: " + plain(await text("t-clock")) + " on " + plain(await text("t-date")));
  out.push("the day before the clocks change in Berlin: " + (await text("t-dst")));
  await page.click("#due");
  await q(`(()=>{const f=document.querySelector('#due');f.value='2026-10-24T09:00';f.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await page.sleep(60);
  out.push("the day before they change back: " + (await text("t-dst")));
  out.push("this device: " + plain(await text("t-device")));
  out.push("the zones: " + (await text("t-zones")));
  await page.send("Emulation.setTimezoneOverride", { timezoneId: "Europe/Berlin" });
  await page.send("Emulation.setLocaleOverride", { locale: "de-DE" });
  await page.reload();
  await page.sleep(300);
  out.push("another device: " + plain(await text("t-device")));

  out.push("-- values of the whole page, set in prefs.mote and asked about in app.mote");
  const style = (id, prop) => q(`getComputedStyle(document.querySelector('#${id}'))['${prop}']`);
  const look = async () =>
    `padding ${await style("prefs", "padding")}, gap ${await style("prefs", "rowGap")}, zoom ${await q(`getComputedStyle(document.documentElement).zoom`)}, the link ${await style("p-link", "color")} ${await style("p-link", "textDecorationLine")}, root says ${await q(`JSON.stringify({...document.documentElement.dataset})`)}`;
  out.push("at first: " + (await look()));
  await press("compact");
  await press("bigger");
  await press("brand");
  await press("underline");
  out.push("compact, bigger, another brand, links underlined: " + (await look()));
  out.push("a worked-out value under a root condition (10 times the zoom): font-size " + (await style("p-grow", "fontSize")));
  await press("cozy");
  await press("underline");
  out.push("cozy again, no underline: " + (await look()));

  out.push("-- less motion");
  const motion = async () => `an eased thing takes ${await style("p-ease", "transitionDuration")}; \`still width=200\`: ${await style("p-grow", "width")}; screen.still ${(await text("p-still")).slice(7)}`;
  out.push("the system asks for nothing: " + (await motion()));
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await page.sleep(80);
  out.push("the system asks for less: " + (await motion()));
  await press("full");
  out.push("and the page says full: " + (await motion()));
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "" }] });
  await press("less");
  out.push("the system asks for nothing, the page says less: " + (await motion()));
  await press("system");

  out.push("-- a popover and a dialog closed by a call");
  const open = () => q(`(document.querySelector('#card').matches(':popover-open')?'the card is open':'the card is closed')+', the dialog is '+(document.querySelector('#dlg').open?'open':'closed')+'; '+document.querySelector('#p-say').textContent`);
  await press("who");
  out.push("pressed who: " + (await open()));
  await press("close-card");
  out.push("pressed a button in the card whose handler says close(): " + (await open()));
  await press("who");
  await press("save-card");
  for (let i = 0; i < 40 && !(await open()).includes("saved 1"); i++) await page.sleep(50);
  await page.sleep(60);
  out.push("an action that waits, then says close(): " + (await open()));
  await press("who");
  await q(`document.querySelector('#close-outside').click()`);
  await page.sleep(60);
  out.push('close("card") from outside it: ' + (await open()));
  await press("ask");
  out.push("pressed ask: " + (await open()));
  await press("dlg-done");
  out.push("close() in the dialog (and `asking` hears it): " + (await open()));

  out.push("-- links in a program that reads route.path itself");
  const href = (id) => q(`document.querySelector('#${id}').getAttribute('href')`);
  for (const id of ["r-link", "r-room", "r-file", "r-file2", "r-download", "r-tab", "r-out"]) out.push(`${id}: href ${await href(id)}`);
  await q(`self.__same = 1`);
  await press("r-link");
  out.push("pressed the link: " + (await text("r-path")) + "; the address ends " + (await q(`location.hash`)) + "; the page is the same one: " + (await q(`self.__same == 1`)));
  await press("r-room");
  out.push("pressed the room's link: " + (await text("r-path")) + "; the same page: " + (await q(`self.__same == 1`)));
  await press("r-go");
  out.push("go(\"/later\"): " + (await text("r-path")));

  out.push("-- scrolling a thing into view, and an element's place");
  const top = () => q(`Math.round(document.querySelector('#msgs').scrollTop)`);
  await press("s-center");
  out.push("message 20 to the centre of a list 120 high (rows of 20), at once: scrolled to " + (await top()));
  await press("s-start");
  out.push("message 30 to the start: " + (await top()));
  await press("s-place");
  out.push("el.rect in the list, and in the window: " + (await text("x-seen")));
  await press("s-end");
  out.push("message 10 to the end: " + (await top()));
  await press("s-nearest");
  out.push("message 12, no further than needed (it is just below): " + (await top()));
  await press("s-seen");
  out.push("message 9, which is in view already: " + (await top()));
  const pageAt = await q(`Math.round(scrollY)`);
  await press("s-bottom");
  out.push('scroll("msgs", "end", {behavior: "instant"}): ' + (await top()) + "; the page itself moved: " + ((await q(`Math.round(scrollY)`)) != pageAt));
  // A glide has not moved by the time the press returns; with less motion it has arrived.
  out.push("gliding to message 0: right after the press it is at " + (await q(`(()=>{document.querySelector('#s-glide').click();return Math.round(document.querySelector('#msgs').scrollTop)})()`)));
  for (let i = 0; i < 60 && (await top()) != 0; i++) await page.sleep(50);
  out.push("and then at " + (await top()));
  await press("s-bottom");
  await press("less");
  out.push("with less motion asked for, right after the press: " + (await q(`(()=>{document.querySelector('#s-glide').click();return Math.round(document.querySelector('#msgs').scrollTop)})()`)));
  await press("system");

  out.push("-- a field another component drew");
  const caret = () => q(`(()=>{const f=document.querySelector('#composer');return (document.activeElement==f?'the keyboard is in the field':'the keyboard is elsewhere')+', '+f.selectionStart+' to '+f.selectionEnd+' selected, it holds '+JSON.stringify(f.value)})()`);
  await press("x-id");
  out.push("by its id (el.select, then focus): " + (await caret()));
  await press("x-ref");
  out.push("by the program's ref: " + (await caret()));
  await press("x-replace");
  await page.sleep(60);
  out.push('el.replace("composer", 0, 5, "howdy"): ' + (await caret()));
  await press("x-where");
  out.push("read by id: " + (await text("x-seen")));

  out.push("-- notes (toast): three at most, the rest in turn");
  const notes = () => q(`[...document.querySelectorAll('[role=status] > div:not([data-leaving])')].map(n => n.firstChild.textContent).join(", ") || "none"`);
  await q(`document.querySelector('#n-five').click()`);
  await page.sleep(120);
  out.push("five at once: showing " + (await notes()));
  // Between two notes, and beside them: what is under gets the press.
  const gap = await q(`(()=>{const [a,b]=[...document.querySelectorAll('[role=status] > div:not([data-leaving])')].map(n=>n.getBoundingClientRect());return [a.left+20,(a.bottom+b.top)/2]})()`);
  out.push("before any press there: " + (await text("n-under")));
  out.push("under the gap between two notes is " + (await q(`document.elementFromPoint(${gap[0]},${gap[1]})?.id || "something else"`)));
  await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x: gap[0], y: gap[1], button: "left", clickCount: 1 });
  await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: gap[0], y: gap[1], button: "left", clickCount: 1 });
  await page.sleep(60);
  out.push("a press there: " + (await text("n-under")));
  const onNote = await q(`(()=>{const r=document.querySelector('[role=status] > div:not([data-leaving])').getBoundingClientRect();return [r.left+20,r.top+10]})()`);
  out.push("and under a note itself is " + (await q(`document.elementFromPoint(${onNote[0]},${onNote[1]})?.id || "the note"`)));
  const started = Date.now();
  let most = 0;
  let order = "";
  for (let i = 0; i < 200 && (await notes()) != "none"; i++) {
    const now = await notes();
    most = Math.max(most, now.split(", ").length);
    if (!order.endsWith(now)) order += (order ? " / " : "") + now;
    await page.sleep(50);
  }
  out.push("as they took their turns: " + order);
  out.push("never more than three: " + (most <= 3) + "; all gone in under 9 s: " + (Date.now() - started < 9000));
  // One note, with the pointer on it: it stays past its four seconds, and goes a second after the pointer leaves.
  await page.sleep(400);
  await q(`document.querySelector('#n-one').click()`);
  await page.sleep(150);
  const one = await q(`(()=>{const r=document.querySelector('[role=status] > div:not([data-leaving])').getBoundingClientRect();return [r.left+20,r.top+10]})()`);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: one[0], y: one[1] });
  await page.sleep(4700);
  out.push("with the pointer on it, after 4.7 s: " + (await notes()));
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5 });
  for (let i = 0; i < 100 && (await notes()) != "none"; i++) await page.sleep(50);
  out.push("after the pointer left: " + (await notes()));

  out.push("-- the kit's Avatar keeps the corner it is given");
  const corner = (id) => q(`(()=>{const a=document.querySelector('#${id}');return 'the face '+getComputedStyle(a).borderRadius+', its picture '+getComputedStyle(a.querySelector('img')).borderRadius})()`);
  out.push("as it comes: " + (await corner("av-round")));
  out.push("given border-radius=10: " + (await corner("av-square")));
  out.push("with AvatarImage inside, given 30%: " + (await corner("av-parts")));

  out.push("-- a failure made on purpose (fail(\"…\")?) is read by the page, and is no console error");
  const logged = () => page.events.filter((e) => e.method == "Runtime.exceptionThrown" || (e.method == "Runtime.consoleAPICalled" && e.params.type == "error")).length;
  const before = logged();
  await press("f-schedule");
  out.push("an action that does not wait, with nothing typed: " + (await text("f-say")));
  await press("f-when");
  await page.type("past");
  await press("f-schedule");
  out.push("with something typed: " + (await text("f-say")));
  await press("f-later");
  await page.sleep(300);
  out.push("an action that waits, then fails on purpose: " + (await text("f-say")));
  out.push("errors on the console so far: " + (logged() - before));
  await press("f-broken");
  for (let i = 0; i < 40 && !(await text("f-say")).includes("broken: failed"); i++) await page.sleep(50);
  out.push("a fault (nobody at that address): " + (await text("f-say")) + "; and that one is logged, below");
  return out;
};
