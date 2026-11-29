// What a large chat app asked of the language, a page and the kit, third batch (tests/slots_page/app.mote).
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const press = async (sel) => {
    await q(`document.querySelector('${sel}').scrollIntoView({block:'center'})`);
    await page.click(sel);
    await page.sleep(60);
  };

  out.push("-- agents.mote with < in it");
  out.push("the block is JSON: " + (await q(`(()=>{try{return JSON.parse(document.querySelector('#mote-agent').textContent).about}catch(e){return 'not JSON: '+e.message}})()`)));
  out.push("agent.json is JSON: " + (await q(`fetch('agent.json').then(r=>r.json()).then(j=>j.state.find(s=>s.name=='draft').note,e=>'not JSON: '+e.message)`)));

  out.push("-- leaving early");
  out.push(`a row that is there: ${await text("e-found")}; one that is not: ${await text("e-missing")}`);

  out.push("-- named slots");
  out.push("the top, in the order of the files and lines: " + (await q(`[...document.querySelector('#top').children].map(e=>e.id).join(', ')`)));
  out.push("above the composer's field: " + (await q(`[...document.querySelector('#composer').children].map(e=>e.id).join(', ')`)) + ": " + (await text("tray-says")));
  await press("#to-random");
  out.push("what the slot gives is followed: " + (await text("tray-says")));
  out.push("a slot in a for draws once a row: " + (await q(`[...document.querySelectorAll('.tools')].map(r=>r.textContent).join(' | ')`)));
  await q(`document.querySelectorAll('.star')[1].click()`);
  await page.sleep(60);
  out.push("a row's own fill is pressed: " + (await q(`[...document.querySelectorAll('.tools')].map(r=>r.textContent).join(' | ')`)) + "; " + (await text("stars")));
  await press("#tray-send");
  out.push(`a fill writes what the slot gave: the draft is "${await text("s-draft")}", the field "${await q(`document.querySelector('#draft').value`)}"; ${await text("tray-says")}`);

  out.push("-- a => that starts an action which waits, and wait(promise)");
  await press("#w-start");
  await page.sleep(80);
  out.push("three begun from a forEach, each answered after the line that follows it: " + (await text("w-say")));
  await press("#w-refused");
  await page.sleep(80);
  out.push("a promise that is refused is a failure: " + (await text("w-waited")));

  out.push("-- forward()");
  await press("#h-a");
  await press("#h-b");
  await press("#h-back");
  await page.sleep(80);
  const wentBack = await text("h-path");
  await press("#h-forward");
  await page.sleep(80);
  out.push(`to /a, to /b, back: ${wentBack}; forward: ${await text("h-path")}`);

  out.push("-- an icon whose name is a value");
  const drawn = (sel) => q(`(()=>{const s=document.querySelector('${sel}');return s? [...s.children].map(c=>c.tagName).join(' ')+' '+s.getAttribute('viewBox')+' '+Math.round(s.getBoundingClientRect().width)+'px' : 'no svg'})()`);
  out.push("a prop's icon is the one written out: " + (await q(`document.querySelector('#i-camera svg').innerHTML === document.querySelector('#i-static').innerHTML && document.querySelector('#i-camera svg').namespaceURI`)) + "; " + (await drawn("#i-camera svg")));
  const before = await q(`document.querySelector('#i-tab svg').innerHTML`);
  await press("#i-another");
  out.push("it follows the value: " + (await q(`document.querySelector('#i-tab svg').innerHTML !== ${JSON.stringify(before)}`)) + "; " + (await drawn("#i-tab svg")));
  out.push("a list's rows: " + (await q(`[...document.querySelectorAll('#icons .head')].slice(2,4).map(h=>h.textContent+' '+h.querySelector('svg').children.length+' shapes').join(', ')`)));
  out.push("a name the page was not told of is a dashed box: " + (await drawn("#i-unknown svg")) + "; no name is nothing: '" + (await q(`document.querySelector('#i-none svg').innerHTML`)) + "'");
  out.push("only what icon(…) named is in the page: " + (await q(`fetch(location.href).then(r=>r.text()).then(t=>['hash','file','users','camera','at-sign','lock','star'].filter(n=>t.includes('"'+n+'":"')).join(' '))`)));

  out.push("-- where a key was pressed, a row by its key, what is at a point");
  await q(`document.querySelectorAll('.k-row')[2].focus()`);
  await page.key("x");
  await page.sleep(60);
  out.push("a key on a row: " + (await text("k-where")));
  await q(`document.querySelectorAll('.k-react')[1].focus()`);
  await page.key("e");
  await page.sleep(60);
  out.push("a key on a button inside a row: " + (await text("k-where")));
  await press("#k-jump");
  await page.sleep(100);
  const kb = await q(`document.activeElement.id`);
  await press("#k-top");
  out.push(`el.row scrolled to and focused: the keyboard is in ${kb}, the list at ${await q(`document.querySelector('#k-list').scrollTop`)}; el.at says: ${await text("k-say")}`);
  await q(`document.querySelectorAll('.k-react')[8].click()`);
  await page.sleep(60);
  out.push("a press heard on the list knows its row: " + (await text("k-say")));

  out.push("-- what an action does to what it has just made appear");
  await press("#late-link");
  await page.sleep(80);
  out.push("focus(\"id\") right after the write: the keyboard is in " + (await q(`document.activeElement.id || document.activeElement.tagName`)));
  await press("#late-open");
  await page.sleep(80);
  out.push(`${await text("late-say")}; el.select by id: ${await q(`(()=>{const f=document.querySelector('#late-field');return f.value.slice(f.selectionStart,f.selectionEnd)})()`)}`);

  out.push("-- files held over the window, let go, and pasted");
  // (A drag from outside the window, as the browser tells a page of it.)
  const drag = (kind, on, more = "") => q(`(()=>{const t=new DataTransfer();t.items.add(new File([new Uint8Array(7)],"shot.png",{type:"image/png"}));const e=new DragEvent(${JSON.stringify(kind)},{dataTransfer:t,bubbles:true,cancelable:true${more}});document.querySelector(${JSON.stringify(on)}).dispatchEvent(e);return e.defaultPrevented})()`);
  const overlay = () => q(`!!document.querySelector('#f-overlay')`);
  out.push("before: the overlay is there " + (await overlay()));
  const over = await drag("dragover", "#where");
  await page.sleep(60);
  out.push(`files over the page, not over a drop= element: the overlay is there ${await overlay()}; the browser is refused the file: ${over}`);
  await drag("dragleave", "body", ",relatedTarget:null");
  await page.sleep(60);
  out.push("they leave the window: the overlay is there " + (await overlay()));
  await drag("dragover", "#where");
  await page.sleep(60);
  const let_go = await drag("drop", "#where");
  await page.sleep(100);
  out.push(`let go outside any drop=: the page is not left (refused ${let_go}), the overlay is there ${await overlay()}, and nothing is told: ${JSON.stringify((await text("f-say")).split(";")[0])}`);
  await drag("drop", "#f-zone");
  await page.sleep(150);
  out.push("let go on the drop= element: " + (await text("f-say")).split(";")[0]);
  // (A paste, as the browser tells a page of it: words, a file, or both.)
  const paste = (on, words, file) => q(`(()=>{const t=new DataTransfer();${words ? `t.setData("text/plain",${JSON.stringify(words)});` : ""}${file ? `t.items.add(new File([new Uint8Array(5)],"shot.png",{type:"image/png"}));` : ""}const e=new ClipboardEvent("paste",{clipboardData:t,bubbles:true,cancelable:true});document.querySelector(${JSON.stringify(on)}).dispatchEvent(e);return e.defaultPrevented?'kept from the field':'left to the field'})()`);
  const said = async (n) => (await text("f-say")).split("; ")[n];
  let how = await paste("#f-field", "some words", false);
  await page.sleep(100);
  out.push(`words pasted into a field with pastefiles=: ${how}; ${await said(1)}`);
  how = await paste("#f-field", "", true);
  await page.sleep(100);
  out.push(`a screenshot pasted into it: ${how}; ${await said(1)}`);
  how = await paste("#f-field", "words", true);
  await page.sleep(100);
  out.push(`words and a picture of them: ${how}; ${await said(1)}`);
  how = await paste("#f-inner", "plain", false);
  await page.sleep(100);
  out.push(`words pasted into a field inside a pastefiles= element: ${how}; ${await said(2)}`);
  how = await paste("#f-inner", "", true);
  await page.sleep(100);
  out.push(`a screenshot pasted into that field: ${how}; ${await said(2)}`);
  how = await paste("#f-inner", "a caption", true);
  await page.sleep(100);
  out.push(`words and a picture pasted into it: ${how}; ${await said(2)}`);

  out.push("-- bit operators, and a loop that counts");
  out.push(`CRC-32 of "123456789" (cbf43926): ${await text("b-crc")}`);
  out.push("5 & 3, 5 | 3, 5 ^ 3, ~5, 1 << 10, -16 >> 2, -16 >>> 28, 0xff, 6 & 3 == 2: " + (await text("b-ops")));
  out.push("for x, i in a fn, with a continue: " + (await text("b-for")));

  out.push("-- patterns: \\p{…} with no flag said");
  out.push(await text("re-u"));

  out.push("-- url: percent-encoding and an address as its parts");
  for (const id of ["u-encode", "u-decode", "u-bad", "u-query", "u-parse", "u-noparse", "u-build", "u-build2", "u-form"]) out.push(`${id.slice(2)}: ${await text(id)}`);

  out.push("-- the kit: no \"undefined\", an id where it is pressed, a Select a script sets");
  const attr = (sel, name) => q(`JSON.stringify(document.querySelector('${sel}').getAttribute('${name}'))`);
  // Every attribute of everything on the page: none may read "undefined" or "null".
  const stray = () => q(`[...document.querySelectorAll('*')].flatMap(e=>[...e.attributes].filter(a=>a.value==='undefined'||a.value==='null').map(a=>e.tagName.toLowerCase()+(e.id?'#'+e.id:'')+' '+a.name+'='+a.value)).join(', ') || 'none'`);
  out.push(`a Button with no title: title ${await attr("#kit-plain", "title")}; with one: ${await attr("#kit-titled", "title")}`);
  out.push(`a title, a placeholder, a link.s title and a value that are none: ${await attr("#kit-turns", "title")}, ${await attr("#kit-field", "placeholder")}, ${await attr("#kit-image", "title")}, the field holds ${await q(`JSON.stringify(document.querySelector('#kit-field').value)`)}`);
  await press("#kit-turns");
  out.push(`given: ${await attr("#kit-turns", "title")}, ${await attr("#kit-field", "placeholder")}`);
  await press("#kit-turns");
  out.push(`none again: ${await attr("#kit-turns", "title")}, ${await attr("#kit-field", "placeholder")}`);
  out.push("attributes on the page that read undefined or null: " + (await stray()));
  out.push("Select items=: the list is in the page: " + (await q(`[...document.querySelectorAll('#kit-select select option')].map(o=>o.value+'='+o.textContent).join(' ')`)) + "; it shows " + (await q(`document.querySelector('#kit-select select').value`)));
  await q(`(()=>{const s=document.querySelector('#kit-select select');s.value='fig';s.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await page.sleep(80);
  out.push("set by a script: " + (await text("kit-say")) + "; the trigger says " + (await q(`document.querySelector('#kit-select button')?.textContent.trim()`)));
  await press("#kit-ask");
  await page.sleep(150);
  out.push(`AlertDialogAction id=: it is the ${await q(`document.querySelector('#kit-yes').tagName.toLowerCase()`)}, ${await q(`(r=>Math.round(r.width)>0&&Math.round(r.height)>0?'with a box':'with no box')(document.querySelector('#kit-yes').getBoundingClientRect())`)}, data-kind ${await attr("#kit-yes", "data-kind")}, aria-label ${await attr("#kit-yes", "aria-label")}`);
  await press("#kit-yes");
  await page.sleep(150);
  out.push(`pressed by its id: ${await text("kit-say")}; the dialog is open: ${await q(`!!document.querySelector('dialog[open]')`)}`);
  out.push("attributes that read undefined or null, with the dialog drawn: " + (await stray()));

  out.push("-- styles and attributes");
  const cs = (sel, prop) => q(`getComputedStyle(document.querySelector('${sel}'))['${prop}']`);
  out.push(`lines=2: ${await q(`Math.round(document.querySelector('#st-lines').getBoundingClientRect().height)`)}px high at 20px a line, of ${await q(`document.querySelector('#st-lines').scrollHeight > 45`) ? "more" : "no more"} to show; clamp ${await cs("#st-lines", "webkitLineClamp")}, overflow ${await cs("#st-lines", "overflow")}`);
  out.push(`a property that begins with a hyphen: -webkit-text-stroke-width ${await cs("#st-prefixed", "webkitTextStrokeWidth")}, -webkit-line-clamp ${await cs("#st-prefixed", "webkitLineClamp")}`);
  out.push(`flex-wrap=wrap and justify-content=center beside actions called wrap and center: ${await cs("#st-chips", "flexWrap")}, ${await cs("#st-chips", "justifyContent")}`);
  const attrs = (sel, names) => q(`${JSON.stringify(names)}.map(n=>n+'='+document.querySelector('${sel}').getAttribute(n)).join(' ')`);
  out.push("audio: " + (await attrs("#st-audio", ["preload"])));
  out.push("input: " + (await attrs("#st-input", ["inputmode", "enterkeyhint", "autocapitalize", "autocorrect", "spellcheck"])));
  out.push("img: " + (await attrs("#st-img", ["decoding", "fetchpriority", "loading"])));
  out.push("link: " + (await attrs("#st-link", ["download", "lang", "dir"])));

  out.push("-- which pointer it is, and a pinch");
  // (Two fingers, as the browser tells a page of them: each a pointer with its own number.)
  const finger = (kind, on, id, x, y, primary) => q(`(()=>{const n=document.querySelector(${JSON.stringify(on)});const b=n.getBoundingClientRect();n.dispatchEvent(new PointerEvent(${JSON.stringify(kind)},{pointerId:${id},pointerType:"touch",isPrimary:${primary},clientX:b.left+${x},clientY:b.top+${y},bubbles:true,cancelable:true}))})()`);
  const ptSaid = async (n) => (await text("pt-say")).split(" | ")[n];
  await q(`document.querySelector('#pt-box').scrollIntoView({block:'center'})`);
  await finger("pointerdown", "#pt-box", 11, 20, 10, true);
  await page.sleep(40);
  out.push("one finger down: " + (await ptSaid(0)));
  await finger("pointerdown", "#pt-box", 12, 120, 10, false);
  await page.sleep(40);
  out.push("a second: " + (await ptSaid(0)));
  await finger("pointerup", "#pt-box", 11, 20, 10, true);
  await finger("pointerdown", "#pt-box", 13, 60, 10, false);
  await page.sleep(40);
  out.push("the first lifted, a third down: " + (await ptSaid(0)));
  await finger("pointerdown", "#pinch-box", 21, 80, 50, true);
  await finger("pointerdown", "#pinch-box", 22, 120, 50, false);
  await finger("pointermove", "#pinch-box", 22, 160, 50, false);
  await page.sleep(40);
  out.push("pinch=: two fingers 40 apart, then 80: " + (await ptSaid(1)));
  await finger("pointermove", "#pinch-box", 21, 60, 50, true);
  await finger("pointerup", "#pinch-box", 21, 60, 50, true);
  await page.sleep(40);
  out.push("100 apart, and one lifts: " + (await ptSaid(1)) + "; " + (await ptSaid(2)));
  await finger("pointermove", "#pinch-box", 22, 190, 50, false);
  await page.sleep(40);
  out.push("one finger moving is no pinch: " + (await ptSaid(1)));
  await finger("pointerup", "#pinch-box", 22, 190, 50, false);
  await q(`(()=>{const n=document.querySelector('#pinch-box');const b=n.getBoundingClientRect();n.dispatchEvent(new WheelEvent("wheel",{deltaY:-69.3147,ctrlKey:true,clientX:b.left+50,clientY:b.top+20,bubbles:true,cancelable:true}))})()`);
  await page.sleep(40);
  out.push("a trackpad's pinch (a wheel with Ctrl): " + (await ptSaid(1)));
  await page.sleep(300);
  out.push("and when it rests: " + (await ptSaid(1)) + "; " + (await ptSaid(2)));

  out.push("-- where a popover is in the page");
  const pops = () => q(`[...document.querySelector('#pops').children].map(e=>e.hasAttribute('popover')?'popover('+e.textContent+')':e.tagName.toLowerCase()+'('+e.textContent+')').join(' ')`);
  out.push("written under each button, it is the button's next sibling: " + (await pops()));
  await press("#pop-drop");
  await page.sleep(80);
  out.push("a row taken away takes its popover: " + (await pops()));

  //NEXT
  return out;
};
