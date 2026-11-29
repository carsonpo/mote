// What a page hears and knows of itself (tests/input2/app.mote), with real keys and presses.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const txt = (id) => q(`document.querySelector('#${id}').textContent`);
  const sel = (id = "box") => q(`(()=>{const b=document.querySelector('#${id}');return b.selectionStart+'-'+b.selectionEnd+' of "'+b.value+'"'})()`);
  const put = (a, b, id = "box") => q(`(()=>{const b=document.querySelector('#${id}');b.focus();b.setSelectionRange(${a},${b})})()`);
  const active = () => q(`document.activeElement.id`);
  await page.sleep(200);

  // ---- A field's caret and selection.
  await put(6, 11);
  await page.click("#read");
  out.push("el.selection of a textarea with `brave` selected: " + (await txt("said")));
  await put(4, 4, "line");
  await page.click("#readline");
  out.push("el.selection of an input with the caret alone at 4: " + (await txt("said")));

  await put(6, 11);
  await page.click("#bold");
  await page.sleep(60);
  out.push("el.replace wraps the selection, el.select keeps it selected: " + (await sel()) + "; the bound state: " + (await txt("draft")) + "; the keyboard is in #" + (await active()) + "; `input=` ran " + (await txt("inputs")) + " time(s)");
  await page.type("BOLD");
  out.push("typed over it: " + (await sel()) + "; the state: " + (await txt("draft")));
  await page.key("Mod+z");
  await page.key("Mod+z");
  out.push("undone twice (the field's own undo): " + (await q(`document.querySelector('#box').value`)) + "; the state: " + (await txt("draft")));

  // A bound field: typing in the middle stays in the middle.
  await put(5, 5);
  await page.type("XY");
  out.push("typing at 5 in a bound field: " + (await sel()) + "; the state: " + (await txt("draft")));
  await page.key("ArrowLeft");
  await page.key("Shift+ArrowLeft");
  await page.key("Delete");
  out.push("ArrowLeft, Shift+ArrowLeft, Delete: " + (await sel()));
  await put(5, 6);
  await page.key("Backspace");
  await put(17, 17);
  await page.type(" @ad");
  await page.click("#complete");
  await page.sleep(60);
  out.push("a completion replaces the word at the caret: " + (await sel()) + "; the state: " + (await txt("draft")));
  await put(11, 11);
  await page.type(" @lov");
  await page.click("#complete");
  await page.sleep(60);
  out.push("and in the middle: " + (await sel()));
  await page.type("!");
  out.push("typing goes on from there: " + (await sel()) + "; the state: " + (await txt("draft")));

  await page.click("#rewrite");
  await page.sleep(80);
  out.push("the state is written, then el.select(4, 7): " + (await sel()) + "; the keyboard is in #" + (await active()));
  await page.click("#cut");
  await page.sleep(60);
  out.push("el.replace with no words deletes: " + (await sel()) + "; the state: " + (await txt("draft")));

  // Where the caret is in the window. The field is monospace: a letter's width is measured
  // on a canvas, the field's corner, border (2) and padding (6) are known.
  const wide = await q(`(()=>{const c=document.createElement('canvas').getContext('2d');c.font='16px monospace';return c.measureText('m').width})()`);
  const corner = await q(`(()=>{const r=document.querySelector('#box').getBoundingClientRect();return [r.left,r.top]})()`);
  const place = async () => (await txt("menu")).split(",").map(Number);
  const off = (got, want) => (Math.abs(got - want) <= 1.5 ? "as measured" : `${got}, not ${want}`);
  await q(`(()=>{const b=document.querySelector('#box');b.value='abcdef\\nghi';b.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await put(4, 4);
  await page.click("#place");
  let [x, y, h] = await place();
  out.push(`el.caret at 4 on the first line: x ${off(x, corner[0] + 8 + 4 * wide)}, y ${off(y, corner[1] + 8)}, a line ${h} tall`);
  await put(9, 9);
  await page.click("#place");
  [x, y, h] = await place();
  out.push(`el.caret at 2 on the second line: x ${off(x, corner[0] + 8 + 2 * wide)}, y ${off(y, corner[1] + 8 + 20)}`);
  await page.click("#place0");
  [x, y, h] = await place();
  out.push(`el.caret(box, 0), whatever is selected: x ${off(x, corner[0] + 8)}, y ${off(y, corner[1] + 8)}`);
  // A long word wraps as it does in the field; a field scrolled down gives where the caret shows.
  await q(`(()=>{const b=document.querySelector('#box');b.value='aaaa '.repeat(5)+'bbbbbbbbbbbb\\n1\\n2\\n3\\n4\\n5';b.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await put(28, 28);
  await q(`document.querySelector('#box').scrollTop=0`);
  await page.click("#place");
  [x, y, h] = await place();
  out.push(`el.caret inside a word that wrapped to the second line: x ${off(x, corner[0] + 8 + 3 * wide)}, y ${off(y, corner[1] + 8 + 20)}`);
  await q(`document.querySelector('#box').scrollTop=40`);
  await page.click("#place");
  [x, y, h] = await place();
  out.push(`the same with the field scrolled 40 down: y ${off(y, corner[1] + 8 + 20 - 40)}`);
  const lineBox = await q(`(()=>{const r=document.querySelector('#line').getBoundingClientRect();const s=getComputedStyle(document.querySelector('#line'));return [r.left+parseFloat(s.borderLeftWidth)+parseFloat(s.paddingLeft),r.top,r.height]})()`);
  await put(3, 3, "line");
  await page.click("#placeline");
  [x, y, h] = await place();
  out.push(`el.caret in an input at 3: x ${off(x, lineBox[0] + 3 * wide)}, in the middle of its height: ${Math.abs(y + h / 2 - (lineBox[1] + lineBox[2] / 2)) <= 1.5}`);
  const mark = await q(`(()=>{const r=document.querySelector('#mark').getBoundingClientRect();return [Math.round(r.left),Math.round(r.top)]})()`);
  out.push(`a \`view position=fixed\` put there stands under the caret: ${mark[0] == x && mark[1] == y + h}`);

  // ---- Keys typed in a field, and the element around it.
  const heard = async () => {
    const said = [await txt("heard"), await txt("ownheard")];
    await q(`document.querySelector('#clear').click()`);
    await page.sleep(30);
    return `the frame heard [${said[0]}], the field's own handler [${said[1]}]`;
  };
  const fresh = (id) => q(`(()=>{const b=document.querySelector('#${id}');b.value='';b.focus()})()`);
  await fresh("plain");
  await page.type("a/b");
  await page.key("ArrowLeft");
  await page.key("Enter");
  out.push("typing `a/b`, ArrowLeft, Enter in a plain field (the frame names `/` in keys=): " + (await q(`document.querySelector('#plain').value`)) + " is in the field; " + (await heard()));
  await fresh("plain");
  await page.key("Mod+k");
  await page.key("Alt+ArrowDown");
  await page.key("Mod+Shift+p");
  await page.key("Mod+j");
  out.push("Mod+k, Alt+ArrowDown, Mod+Shift+p (named) and Mod+j (not named) in a plain field: " + (await heard()));
  await fresh("plain");
  await page.key("Escape");
  out.push("Escape in a plain field: " + (await heard()));
  await fresh("plain");
  await page.key("Tab");
  out.push("Tab in a plain field (named, but it has no modifier): the keyboard moved on to #" + (await active()) + "; " + (await heard()));
  await fresh("own");
  await page.key("Mod+k");
  await page.key("Escape");
  await page.key("Alt+ArrowDown");
  out.push("Mod+k and Escape in a field that takes them with its own keys=, then Alt+ArrowDown: " + (await heard()));
  await q(`document.querySelector('#frame').focus()`);
  await page.type("a/");
  await page.key("Tab");
  out.push("`a`, `/` and Tab with the keyboard on the frame itself: still on #" + (await active()) + "; " + (await heard()));
  await page.click("#ask");
  await page.sleep(100);
  await q(`document.querySelector('#indialog').focus()`);
  await page.key("Mod+k");
  await page.key("Escape");
  await page.sleep(100);
  out.push("Mod+k then Escape in a field in an open dialog: the dialog is " + ((await q(`document.querySelector('#dialog').open`)) ? "open" : "closed") + "; " + (await heard()));

  // ---- Where the page is, and where its back end was reached.
  out.push("route.origin: " + (await txt("origin")) + "; route.url: " + (await txt("url")) + "; route.link(\"/join/abc\"): " + (await txt("link")));
  await q(`document.querySelector('#join').click()`);
  await page.sleep(80);
  out.push("after a link to /join/abc: route.url is " + (await txt("url")) + ", the same as route.link gave: " + ((await txt("url")) == (await txt("link"))) + "; the page shows `" + (await txt("joining")) + "`");
  await q(`history.back()`);
  await page.sleep(80);
  await q(`document.querySelector('#where').click()`);
  await page.sleep(150);
  out.push("route.origin in a `server fn`, called by the page: " + (await txt("reached")));
  const told = (headers) => q(`fetch('/rpc/where',{method:'POST',headers:${JSON.stringify(headers)},body:'[]'}).then(r=>r.json()).then(j=>j.v)`);
  out.push("behind a proxy that says X-Forwarded-Proto and X-Forwarded-Host: " + (await told({ "x-forwarded-proto": "https", "x-forwarded-host": "chat.example.com, inner:8080" })));
  out.push("behind one that says Forwarded: " + (await told({ forwarded: 'for=10.0.0.9;proto=https;host="rookery.example.com"' })));

  // ---- A `live` value that is only for someone signed in.
  await page.sleep(300);
  out.push("a `live` on a `requires signedIn` fn with nobody signed in: " + (await txt("me")) + " (and the console has no error: one would be the last line here)");
  await q(`document.querySelector('#signup').click()`);
  await page.sleep(1200);
  out.push("someone signs up: " + (await txt("me")));
  await q(`document.querySelector('#signout').click()`);
  await page.sleep(1200);
  out.push("and signs out: " + (await txt("me")));

  // ---- Whether the page is in front, and whether anybody is at it.
  // (A headless browser has one page, always in front: it is told otherwise, as a browser tells a page.)
  await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await q(`document.querySelector('#clear').click()`);
  const here = () => txt("here");
  await page.sleep(800);
  out.push("left alone for 800 ms, with `screen.idle(500)`: " + (await here()));
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 30, y: 30 });
  await page.sleep(60);
  out.push("the pointer moves: " + (await here()));
  await page.sleep(250);
  await page.key("Shift+ArrowLeft");
  await page.sleep(250);
  out.push("a key 250 ms later, and 250 ms more: " + (await here()));
  await page.sleep(600);
  out.push("then nothing for 600 ms: " + (await here()));
  await q(`(()=>{Object.defineProperty(document,'hidden',{get:()=>true,configurable:true});document.dispatchEvent(new Event('visibilitychange'));Object.defineProperty(document,'hasFocus',{value:()=>false,configurable:true});dispatchEvent(new Event('blur'))})()`);
  await page.sleep(60);
  out.push("another tab is put in front: " + (await here()));
  await q(`(()=>{delete document.hidden;delete document.hasFocus;document.dispatchEvent(new Event('visibilitychange'));dispatchEvent(new Event('focus'))})()`);
  await page.sleep(60);
  out.push("and this one again (coming back is being at it): " + (await here()));
  out.push("what three `watch`es were told: " + (await txt("seen")));

  // ---- A press inside a press: the innermost thing that takes it hears it.
  const press = async (sel) => {
    await q(`document.querySelector('${sel}').scrollIntoView({block:'center'})`);
    await page.click(sel);
  };
  await press("#cardtext");
  out.push("a press on the words of a `row press=`: [" + (await txt("log")) + "]");
  for (const [sel, what] of [["#star", "a button inside it with a press= of its own"], ["#bare", "a button with none"], ["#cardfield", "a field"], ["#cardview", "a `view press=`"], ["#cardlink", "a link"]]) {
    const before = (await txt("log")).split(" ").filter(Boolean).length;
    await press(sel);
    out.push(`then on ${what}: [${(await txt("log")).split(" ").filter(Boolean).slice(before).join(" ")}]`);
  }
  out.push("the link was followed: " + (await txt("joining")));
  let before = (await txt("log")).split(" ").filter(Boolean).length;
  await press("#inside");
  out.push("a button under a wrapper with `presses=`: [" + (await txt("log")).split(" ").filter(Boolean).slice(before).join(" ") + "]");

  // ---- A tip and a popover under one element.
  await q(`document.querySelector('#more').scrollIntoView({block:'center'})`);
  const more = await q(`(()=>{const r=document.querySelector('#more').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2,r.left,r.top,r.bottom]})()`);
  const near = (id) => q(`(()=>{const p=document.querySelector('#${id}');if(!p.matches(':popover-open'))return 'closed';const r=p.getBoundingClientRect();return 'open, '+Math.round(r.left-${more[2]})+' right of the button and '+Math.round(r.top-${more[4]})+' below its foot'})()`);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: more[0], y: more[1] });
  await page.sleep(150);
  out.push("the pointer on a button with a tip and a popover: the tip is " + (await q(`(()=>{const p=document.querySelector('#moretip');if(!p.matches(':popover-open'))return 'closed';const r=p.getBoundingClientRect();return 'open, its foot '+Math.round(${more[3]}-r.bottom)+' above the button, its middle '+Math.round(r.left+r.width/2-${more[0]})+' from the button\\'s'})()`)));
  before = (await txt("log")).split(" ").filter(Boolean).length;
  await page.click("#more");
  await page.sleep(150);
  out.push("pressed while the tip shows: the popover is " + (await near("morepop")) + "; the tip is " + ((await q(`document.querySelector('#moretip').matches(':popover-open')`)) ? "open" : "closed"));
  await page.click("#item");
  await page.sleep(100);
  out.push("a press on an item in it: [" + (await txt("log")).split(" ").filter(Boolean).slice(before).join(" ") + "] (not the card's too); the popover is " + (await near("morepop")));

  // ---- focus("id") and focus("id", true).
  const caret = () => q(`(()=>{const b=document.querySelector('#named');return (document.activeElement==b?'the keyboard is in it, ':'')+b.selectionStart+'-'+b.selectionEnd})()`);
  await q(`document.querySelector('#named').setSelectionRange(5,5)`);
  await press("#focus");
  out.push("focus(\"named\") on a field whose caret was at 5: " + (await caret()));
  await press("#focusall");
  out.push("focus(\"named\", true): " + (await caret()));

  // ---- The kit's switches: two-way, and driven.
  const sw = () => q(`['two','driven','dtoggle'].map(id=>id+' '+(document.querySelector('#'+id).getAttribute('aria-checked')??document.querySelector('#'+id).getAttribute('aria-pressed'))).join(', ')+', dcheck '+document.querySelector('#dcheck input').checked+'; state '+document.querySelector('#switches').textContent`);
  out.push("at first: " + (await sw()));
  await press("#two");
  out.push("a press on `Switch on=flag`: " + (await sw()));
  await press("#driven");
  out.push("a press on `Switch value=chan.muted change=mute`: " + (await sw()));
  await press("#dcheck input");
  await press("#dtoggle");
  await page.sleep(60);
  out.push("on the driven Checkbox and Toggle: " + (await sw()));
  await press("#agree");
  await page.sleep(60);
  out.push("the page agrees and writes the value: " + (await sw()));

  // ---- A conditional style line with a value worked out when the page runs.
  await q(`document.querySelector('#themed').scrollIntoView({block:'center'})`);
  const themed = () => q(`(()=>{const s=getComputedStyle(document.querySelector('#themed'));return s.backgroundColor+', outline '+s.outlineWidth})()`);
  const at = await q(`(()=>{const r=document.querySelector('#themed').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 2, y: 2 });
  await page.sleep(80);
  const rest = await themed();
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
  await page.sleep(80);
  out.push("`hover background=skin.hover outline-width=skin.wide`: at rest " + rest + "; with the pointer on it " + (await themed()));
  await q(`document.querySelector('#reskin').click()`);
  await page.sleep(80);
  out.push("the state changes while the pointer is on it: " + (await themed()));

  // ---- Where notes stand.
  await q(`document.querySelector('#note').click()`);
  await page.sleep(400);
  out.push("`app … toasts=\"top\"`: a note stands " + (await q(`(()=>{const n=document.querySelector('[role=status]').firstElementChild.getBoundingClientRect();return Math.round(n.top)+' from the top, its middle '+Math.round(n.left+n.width/2-innerWidth/2)+' from the window\\'s'})()`)));
  return out;
};
