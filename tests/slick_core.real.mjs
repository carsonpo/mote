// Slick (examples/slick) against its own Bun back end: what the core
// gained in stage 2. The composer at the caret, the same box for rewording a
// message, send later on the send button, shortcuts heard from any field,
// presence, links with the page's own address, cards on names, a link to a
// reply that is only in its thread, the list of messages by keyboard and
// what it does while the reader is away from its end, the sidebar's own
// sections, the channel browser, and what a group conversation can become.
// The page is Ada. Grace (a member), Hedy (a guest) and Zed (an outsider)
// are this script, each with a session of their own.
export default async (page) => {
  const out = [];
  try { await run(page, out); } catch (e) { out.push("THREW: " + String(e.message).split("\n")[0]); }
  return out;
};

const run = async (page, out) => {
  const q = (js) => page.eval(js);
  const wait = async (js, n = 160) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); const ok = await q(js); if (!ok) out.push("   (waited in vain for: " + js.slice(0, 110) + ")"); return ok; };
  const has = (sel) => q(`!!document.querySelector(${JSON.stringify(sel)})`);
  const click = async (sel) => { if (!(await has(sel))) { out.push("   (nothing to press at " + sel + ")"); return; } await page.click(sel); await page.sleep(90); };
  const press = async (js) => { await q(`(${js}).click()`); await page.sleep(140); };
  const fill = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.focus();e.value=${JSON.stringify(v)};e.dispatchEvent(new Event('input',{bubbles:true}))})()`); await page.sleep(70); };
  const txt = (sel) => q(`(document.querySelector(${JSON.stringify(sel)})?.innerText ?? '(none)').replace(/\\s+/g,' ').trim()`);
  const ids = (s) => String(s).replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "ID");
  const D = '#composer .draft';
  const val = (sel = D) => q(`document.querySelector(${JSON.stringify(sel)}).value`);
  const show = async (sel = D) => JSON.stringify(await val(sel));
  const caret = (sel = D) => q(`(e=>e.selectionStart==e.selectionEnd?''+e.selectionStart:e.selectionStart+'-'+e.selectionEnd)(document.querySelector(${JSON.stringify(sel)}))`);
  const select = (a, b, sel = D) => q(`(e=>{e.focus();e.setSelectionRange(${a},${b});e.dispatchEvent(new KeyboardEvent('keyup',{key:'Shift',bubbles:true}))})(document.querySelector(${JSON.stringify(sel)}))`);
  const clear = async (sel = D) => { await fill(sel, ''); };
  const paste = async (text, sel = D) => { await q(`(e=>{const d=new DataTransfer();d.setData('text/plain',${JSON.stringify(text)});e.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}))})(document.querySelector(${JSON.stringify(sel)}))`); await page.sleep(120); };
  const focused = () => q(`document.activeElement?.id || document.activeElement?.className?.split?.(' ').pop() || document.activeElement?.tagName`);
  const side = () => q(`[...document.querySelectorAll('#side .side-section')].map(s=>s.dataset.label+': '+([...s.querySelectorAll('.chan')].map(c=>c.dataset.name+(c.dataset.unread!='0'?' ('+c.dataset.unread+')':'')).join(', ')||'—')).join(' | ')`);
  const line = `(m=>(m.querySelector('.msg-name')?.innerText??'…')+': '+(m.querySelector('.msg-deleted')?'[deleted]':m.querySelector('.msg-text')?.innerText.replace(/\\s+/g,' ').trim()??''))`;
  const stream = (n = 3) => q(`[...document.querySelectorAll('#stream .msg')].slice(-${n}).map(${line}).join(' | ')`);
  const count = (sel = '#stream .msg') => q(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
  const room = () => txt('#room');
  const go = async (name) => { await press(`[...document.querySelectorAll('#side .chan')].find(c=>c.dataset.name==${JSON.stringify(name)})`); await wait(`document.querySelector('#room')?.innerText.trim()==${JSON.stringify(name)} && document.querySelector('#stream')?.dataset.for != ''`); await page.sleep(250); };
  const at = (sel) => q(`(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  const mouse = (type, x, y, more = {}) => page.send("Input.dispatchMouseEvent", { type, x, y, button: type == "mouseMoved" && !more.buttons ? "none" : "left", clickCount: type == "mouseMoved" ? 0 : 1, ...more });
  const hover = async (sel) => { const p = await at(sel); await mouse("mouseMoved", p[0], p[1]); };
  // Carrying one element onto another, as a mouse does it: down, a few moves, up.
  const carry = async (from, to, where = 0.5) => {
    const a = await at(from);
    const b = await q(`(()=>{const r=document.querySelector(${JSON.stringify(to)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height*${where}]})()`);
    await mouse("mousePressed", a[0], a[1]);
    for (let i = 1; i <= 6; i++) { await mouse("mouseMoved", a[0] + (b[0] - a[0]) * i / 6, a[1] + (b[1] - a[1]) * i / 6, { buttons: 1 }); await page.sleep(40); }
    await mouse("mouseReleased", b[0], b[1]);
    await page.sleep(300);
  };
  const closeDialog = (inside) => press(`document.querySelector(${JSON.stringify(inside)}).closest('dialog').querySelector('[aria-label=Close]')`);
  const base = await q(`location.origin`);
  const person = () => { let cookie = ""; return async (name, args) => { const r = await fetch(base + "/rpc/" + name, { method: "POST", headers: { "content-type": "application/json", cookie }, body: JSON.stringify(args) }); const c = r.headers.get("set-cookie"); if (c) cookie = c.split(";")[0]; const j = await r.json(); return j.e !== undefined ? { e: j.e } : j.v; }; };
  const grace = person(), hedy = person(), zed = person(), kofi = person(), ada2 = person();

  await page.size(1280, 800);
  await wait(`!!document.querySelector('#door')`);
  await click('#tab-up'); await fill('#email', 'ada@work.example'); await fill('#password', 'correct horse'); await fill('#fullname', 'Ada Lovelace'); await click('#signup');
  await wait(`!!document.querySelector('#lobby')`);
  await fill('#space-name', 'Shop Floor Co'); await click('#space-create');
  await wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
  await ada2("auth.signIn", ["ada@work.example", "correct horse"]);
  const ws = (await ada2("Workspace.find", [{}]))[0].id;
  const adaId = (await ada2("auth.me", [])).id;
  const general = (await ada2("Channel.one", [{ workspace: ws, name: "general" }])).id;
  const random = (await ada2("Channel.one", [{ workspace: ws, name: "random" }])).id;
  const graceId = (await grace("auth.signUp", ["grace@work.example", "battery staple"])).id;
  await grace("Account.add", [{ email: "grace@work.example", name: "Grace Hopper" }]);
  await grace("joinInvite", [await ada2("createInvite", [ws, "member", ""]), "Grace Hopper"]);
  await kofi("auth.signUp", ["kofi@work.example", "staple battery"]);
  await kofi("Account.add", [{ email: "kofi@work.example", name: "Kofi Mensah" }]);
  await kofi("joinInvite", [await ada2("createInvite", [ws, "member", ""]), "Kofi Mensah"]);
  const hedyId = (await hedy("auth.signUp", ["hedy@partner.example", "frequency hop"])).id;
  await hedy("Account.add", [{ email: "hedy@partner.example", name: "Hedy" }]);
  const zedId = (await zed("auth.signUp", ["zed@elsewhere.example", "tr0ub4dor&3"])).id;
  await zed("Account.add", [{ email: "zed@elsewhere.example", name: "Zed" }]);
  await zed("createWorkspace", ["Elsewhere", "Zed"]);
  await page.sleep(300);

  // ---- 1. The composer acts where the caret is.
  out.push("1. a conversation opens with the keyboard in its composer: #" + await focused());
  await page.type("hello brave new world");
  await select(6, 11); await page.key("Mod+b");
  out.push("   ⌘B with \"brave\" selected: " + await show() + ", selected " + await caret());
  await page.key("Mod+b");
  out.push("   again takes the marks off: " + await show() + ", selected " + await caret());
  await select(6, 11); await click('.fmt[data-fmt=Italic]');
  out.push("   the Italic button on the same word: " + await show() + ", selected " + await caret() + ", keyboard back in #" + await focused());
  await select(13, 13); await page.key("Mod+e"); await page.type("x");
  out.push("   ⌘E with nothing selected, then a letter: " + await show());
  await page.key("Mod+e");
  out.push("   ⌘E again steps out of the pair: caret at " + await caret() + " of " + (await val()).length);
  await clear();
  await page.type("oak"); await page.key("Shift+Enter"); await page.type("ash");
  await select(0, 7); await click('.fmt[data-fmt="Bulleted list"]');
  out.push("   two lines selected, Bulleted list: " + await show());
  await click('.fmt[data-fmt="Numbered list"]');
  out.push("   then Numbered list: " + await show());
  await page.key("Mod+Shift+9");
  out.push("   then ⌘⇧9 (quote) on the same lines: " + await show());
  await page.key("Mod+Shift+9"); await click('.fmt[data-fmt="Numbered list"]');
  out.push("   both taken off again: " + await show());
  await clear();
  await page.type("- oak"); await page.key("Enter"); await page.type("ash"); await page.key("Enter");
  out.push("   in a list, Enter goes on with it: " + await show());
  await page.key("Enter");
  out.push("   Enter on an empty item ends it: " + await show() + "; nothing was sent: " + await count() + " messages");
  await clear();
  await page.type("1. measure"); await page.key("Enter");
  out.push("   a numbered one counts: " + await show());
  await clear();
  // Completion anywhere in the text, its list at the caret.
  await page.type("ask  about the blades"); await select(4, 4); await page.type("@gr"); await page.sleep(200);
  const menu = await q(`(()=>{const m=document.querySelector('.offers').getBoundingClientRect(),f=document.querySelector('#composer .draft').getBoundingClientRect();return {above: m.bottom <= f.top + 30, near: Math.abs(m.left - f.left) < 80}})()`);
  out.push("   \"@gr\" typed in the middle offers: " + await q(`[...document.querySelectorAll('.offer')].map(o=>o.innerText.replace(/\\s+/g,' ').trim()).join(' | ')`) + "; the list stands over the caret: " + menu.above + ", at the word: " + menu.near);
  await page.key("Tab");
  out.push("   Tab takes it: " + await show() + ", caret at " + await caret());
  await page.type("#"); await page.sleep(150); await page.key("ArrowDown");
  out.push("   \"#\" offers " + await q(`[...document.querySelectorAll('.offer')].map(o=>o.querySelector('span:nth-of-type(2)')?.innerText ?? o.innerText.split('\\n')[1]).join(', ')`) + "; ↓ chooses " + await q(`document.querySelector('.offer[aria-selected=true]').innerText.replace(/\\s+/g,' ').trim().split(' ')[1]`));
  await page.key("Escape"); await page.sleep(100);
  out.push("   Escape puts the list away: " + !(await has('.offers')) + ", and the words stay: " + await show());
  await page.key("Backspace"); await page.type(":roc"); await page.sleep(150);
  await press(`document.querySelector('.offer')`);
  out.push("   \":roc\" taken with the pointer: " + await show() + ", keyboard back in #" + await focused() + ", caret at " + await caret());
  await clear();
  await page.type("/"); await page.sleep(200);
  const cmds = await q(`[...document.querySelectorAll('.slash-offer')].map(o=>o.dataset.name)`);
  await page.key("ArrowDown"); await page.key("ArrowDown");
  out.push("   \"/\" offers " + cmds.length + " commands in the same list (" + await count('.offers') + " list), first " + cmds.slice(0, 3).join(", ") + "; ↓↓ chooses " + await q(`document.querySelector('.offer[aria-selected=true]').dataset.name`));
  await page.key("Enter"); await page.sleep(150);
  out.push("   Enter takes it: " + await show() + "; under it: " + (await txt('.slash-hint')).slice(0, 60));
  await clear();
  // A link.
  await page.type("see the order sheet today"); await select(8, 19); await page.key("Mod+Shift+u"); await page.sleep(200);
  out.push("   ⌘⇧U on \"order sheet\": the link's row, words \"" + await val('#draft-main-link-words') + "\", keyboard in #" + await focused());
  await page.type("example.com/sheet"); await page.key("Enter"); await page.sleep(150);
  out.push("   an address and Enter: " + await show());
  await clear();
  await page.type("the supplier is here"); await select(4, 12); await paste("https://blades.example/");
  out.push("   an address pasted over \"supplier\": " + await show());
  await clear();
  await paste("fn cut(len: number) {\n  return len * 2;\n}");
  out.push("   three lines of code pasted: offered \"" + await txt('.paste-code-yes') + "\": " + await has('.paste-code'));
  await click('.paste-code-yes');
  out.push("   taken: " + await show());
  await click('#composer .preview-toggle'); await page.sleep(200);
  out.push("   the preview shows it as it will be: a block of code " + await has('#composer .draft-preview .code-box, #composer .draft-preview .md-pre') + "; back to writing");
  await click('#composer .preview-toggle');
  await clear();
  await page.type("ab"); await select(1, 1);
  await click('#composer .emoji-open'); await page.sleep(200); await press(`document.querySelector('.emoji[data-name=wave]')`);
  out.push("   an emoji picked with the caret between two letters: " + await show() + ", keyboard back in #" + await focused() + ", caret at " + await caret());
  await clear();
  out.push("   the box grows with what is in it: " + await q(`(e=>e.clientHeight)(document.querySelector('#composer .draft'))`) + " px tall, then " + await (async () => { await fill(D, "a\nb\nc\nd\ne\nf"); return q(`document.querySelector('#composer .draft').clientHeight`); })() + ", and never past " + await (async () => { await fill(D, Array(40).fill("line").join("\n")); return q(`document.querySelector('#composer .draft').clientHeight`); })());
  await clear();

  // ---- 2. A message is reworded in the same box.
  await page.type("blade order is in"); await page.key("Enter");
  await wait(`document.querySelectorAll('#stream .msg').length == 1`);
  await click(D); await page.key("ArrowUp");
  await wait(`!!document.querySelector('#edit-box')`); await page.sleep(150);
  out.push("2. ↑ in the empty composer: the message is in a box of the same kind (formatting bar " + await has('.msg-edit .fmt-bar') + "), keyboard in #" + await focused() + ", caret at its end: " + (await caret('#edit-box') == '' + (await val('#edit-box')).length));
  await select(0, 5, '#edit-box'); await page.key("Mod+i");
  await q(`(e=>e.setSelectionRange(e.value.length,e.value.length))(document.querySelector('#edit-box'))`);
  await page.type(" @gra"); await page.sleep(200);
  out.push("   ⌘I and \"@gra\" there: " + await show('#edit-box') + ", offering " + await q(`[...document.querySelectorAll('.offer')].map(o=>o.dataset.key.length>20?'Grace':o.dataset.key).join(', ')`));
  await page.key("Enter"); await page.sleep(100); await page.key("Enter");
  await wait(`!!document.querySelector('#stream .edited')`);
  out.push("   Enter takes the name, Enter saves: " + await stream(1));
  await click(D); await page.key("ArrowUp"); await wait(`!!document.querySelector('#edit-box')`); await page.sleep(100);
  await page.type(" never mind"); await page.key("Escape"); await page.sleep(150);
  out.push("   again, some words, Escape: the box is gone " + !(await has('#edit-box')) + ", the message is as it was: " + await stream(1) + "; the thread and panel stay shut: " + !(await has('#beside')));

  // ---- 3. Send later is the second half of the send button.
  await click(D); await page.type("Stocktake starts at two"); await page.sleep(100);
  out.push("3. the send button has two halves: " + await q(`[...document.querySelector('#composer .send-split').querySelectorAll('button[aria-label]')].map(b=>b.getAttribute('aria-label')).join(' | ')`));
  await click('#composer .send-split .later-open'); await click('.later-pick[data-when="20m"]');
  await wait(`!!document.querySelector('#side .side-link[data-to="drafts/scheduled"]')`);
  out.push("   \"in 20 minutes\": the composer is " + await show() + "; the sidebar says: " + await txt('#side .side-link[data-to="drafts/scheduled"]') + "; kept: " + (await ada2("Scheduled.find", [{ workspace: ws }])).map((s) => s.text).join(", "));

  // ---- 4. Shortcuts from any field.
  await click(D);
  await page.key("Mod+Shift+d"); await page.sleep(200);
  out.push("4. ⌘⇧D in the composer hides the sidebar: " + !(await has('#side')));
  await page.key("Mod+Shift+d"); await page.sleep(200);
  await page.key("Mod+g"); await page.sleep(300);
  out.push("   again shows it: " + await has('#side') + "; ⌘G puts the keyboard in #" + await focused());
  await page.key("Mod+k"); await page.sleep(300);
  out.push("   ⌘K from the search field opens the switcher: " + await q(`!!document.querySelector('#switcher')?.closest('dialog')?.open`));
  await page.key("Escape"); await page.sleep(200);
  await q(`location.hash = '#/shop-floor-co/c/general'`); await wait(`document.querySelector('#stream')?.dataset.for != ''`); await page.sleep(300);
  await page.key("Mod+."); await page.sleep(200);
  const opened = await q(`document.querySelector('#beside')?.dataset.what`);
  await page.key("Escape"); await page.sleep(200);
  out.push("   ⌘. opens the details: " + opened + "; Escape closes them: " + !(await has('#beside')));
  await grace("Message.add", [{ workspace: ws, channel: random, text: "one" }]);
  await grace("ChannelMember.add", [{ workspace: ws, channel: random, user: graceId }]);
  await grace("Message.add", [{ workspace: ws, channel: random, text: "saw blade is dull" }]);
  await grace("Message.add", [{ workspace: ws, channel: general, text: "morning all" }]);
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread == '1'`);
  out.push("   Grace writes in #random and #general: " + await side());
  await page.key("Shift+Escape"); await page.sleep(500);
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread == '0'`);
  out.push("   ⇧Esc marks everything read: " + await side());
  await page.key("Alt+ArrowDown"); await wait(`document.querySelector('#room')?.innerText.trim()=='random'`); await page.sleep(300);
  await q(`document.querySelectorAll('#stream .msg')[0].dispatchEvent(new PointerEvent('pointerenter'))`); await page.sleep(140);
  await click('.msg-bar .msg-more'); await click('.msg-menu .mi-unread');
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread != '0'`);
  const marked = await q(`document.querySelector('#side .chan[data-name=random]').dataset.unread`);
  await click(D); await page.key("Escape");
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread == '0'`);
  out.push("   #random marked unread from its first message: " + marked + " unread, the \"new\" line shows: " + (marked != '0') + "; Escape in the composer, with nothing to close, reads it: " + await q(`document.querySelector('#side .chan[data-name=random]').dataset.unread`) + " unread, the line gone: " + !(await has('#new-line')));
  await page.key("Mod+["); await wait(`document.querySelector('#room')?.innerText.trim()=='general'`); await page.sleep(200);
  const backTo = await room();
  await page.key("Mod+]"); await wait(`document.querySelector('#room')?.innerText.trim()=='random'`); await page.sleep(200);
  out.push("   ⌥↓ goes to the next conversation, ⌘[ back to #" + backTo + ", ⌘] forward to #" + await room());

  // ---- 5. Presence.
  await wait(`document.querySelector('#me .presence').dataset.here == 'yes'`);
  out.push("5. the page is in front with someone at it: Ada is " + await q(`document.querySelector('#me .presence').getAttribute('aria-label')`) + "; rows that say so: " + (await ada2("Presence.find", [{ workspace: ws, user: adaId }])).length);
  await page.reload(); await wait(`document.querySelector('#stream')?.dataset.for != ''`, 240); await page.sleep(1200);
  out.push("   the page loaded again: still " + (await ada2("Presence.find", [{ workspace: ws, user: adaId }])).length + " row, and Grace sees Ada here: " + ((p) => !p.away && Date.now() - p.at < 100000)((await grace("Presence.find", [{ workspace: ws, user: adaId }]))[0]));
  await go('random'); await click('#members-open'); await page.sleep(200);
  out.push("   Grace, with no page open, shows to Ada as " + await q(`document.querySelector('.member-row[data-user="${graceId}"] .presence').getAttribute('aria-label')`) + "; Ada herself as " + await q(`document.querySelector('.member-row[data-user="${adaId}"] .presence').getAttribute('aria-label')`));
  await click('#panel-close');

  // ---- 6. Names carry the person's card.
  await hover('#stream .msg-name'); await page.sleep(900);
  out.push("6. the pointer rests on a name: the card of " + await q(`[...document.querySelectorAll('.person-pop')].filter(p=>p.matches(':popover-open')).map(p=>p.querySelector('.card-name')?.innerText).join(', ')`) + "; the name itself still reads \"" + await q(`document.querySelector('#stream .msg-name').innerText`) + "\"");
  await mouse("mouseMoved", 900, 760); await page.sleep(500);
  await grace("Message.add", [{ workspace: ws, channel: random, text: "@ada.lovelace can you order one?" }]);
  await wait(`!!document.querySelector('#stream .mention')`);
  await hover('#stream .mention'); await page.sleep(900);
  out.push("   on a mention: the card of " + await q(`[...document.querySelectorAll('.person-pop')].filter(p=>p.matches(':popover-open')).map(p=>p.querySelector('.card-name')?.innerText).join(', ')`));
  await mouse("mouseMoved", 900, 760); await page.sleep(500);
  await click('#members-open'); await page.sleep(200);
  await hover(`.member-row[data-user="${graceId}"] .member-open`); await page.sleep(900);
  out.push("   in the list of members: the card of " + await q(`[...document.querySelectorAll('#details .person-pop')].filter(p=>p.matches(':popover-open')).map(p=>p.querySelector('.card-name')?.innerText).join(', ')`));
  await mouse("mouseMoved", 700, 760); await page.sleep(400);
  await click('#panel-close');

  // ---- 7. A link to a reply that is only in its thread.
  const dull = (await grace("Message.find", [{ channel: random, text: "saw blade is dull" }]))[0].id;
  for (let i = 1; i <= 14; i++) await grace("Message.add", [{ workspace: ws, channel: random, parent: dull, inChannel: false, text: "reply " + i }]);
  const fourth = (await grace("Message.find", [{ parent: dull, text: "reply 4" }]))[0].id;
  await q(`location.hash = '#/shop-floor-co/c/random/m/${fourth}'`);
  await wait(`!!document.querySelector('#thread .msg[data-lit=yes]')`); await page.sleep(900);
  out.push("7. a link to \"reply 4\" (in its thread only): at " + ids(await q(`location.hash`)) + ", lit there: " + await q(`document.querySelector('#thread .msg[data-lit=yes] .msg-text')?.innerText`) + ", in view: " + await q(`(()=>{const r=document.querySelector('#thread .msg[data-lit=yes]').getBoundingClientRect(),b=document.querySelector('#thread-stream').getBoundingClientRect();return r.top>=b.top-1&&r.bottom<=b.bottom+1})()`) + ", the thread has not gone to its end: " + await q(`(b=>b.scrollHeight-b.scrollTop-b.clientHeight>40)(document.querySelector('#thread-stream'))`));
  await click('#thread-close');

  // ---- 8. The list of messages.
  await go('general');
  await q(`document.querySelector('#stream').focus()`); await page.key("ArrowUp"); await page.key("ArrowUp"); await page.sleep(150);
  out.push("8. the list by keyboard: ↑↑ from its end is at \"" + await q(`document.activeElement.querySelector('.msg-text')?.innerText`) + "\", with its toolbar: " + await q(`!!document.activeElement.querySelector('.msg-bar')`));
  await page.type("e"); await wait(`!!document.querySelector('#edit-box')`);
  out.push("   E edits it: " + await show('#edit-box'));
  await page.key("Escape"); await page.sleep(150);
  await q(`document.querySelector('#stream').focus()`); await page.key("End"); await page.sleep(100);
  await page.type("r"); await page.sleep(400);
  out.push("   End, then R: the reaction picker is open: " + await q(`!!document.querySelector('#stream .emoji-picker')`));
  await press(`document.querySelector('#stream .emoji[data-name=tada]')`); await wait(`!!document.querySelector('#stream .msg-reaction')`);
  out.push("   one picked: " + await q(`[...document.querySelectorAll('#stream .msg-reaction')].map(r=>r.dataset.emoji+r.querySelector('.msg-reaction-n').innerText).join(' ')`));
  await q(`document.querySelector('#stream').focus()`); await page.key("End"); await page.type("t"); await wait(`!!document.querySelector('#thread')`);
  out.push("   T opens its thread: " + await has('#thread') + ", the keyboard in #" + await focused());
  await click('#thread-close');
  await q(`document.querySelector('#stream').focus()`); await page.key("End"); await page.key("Enter"); await page.sleep(150);
  out.push("   Enter goes into its toolbar: " + await q(`document.activeElement.getAttribute('role')`) + "; Tab is at \"" + await (async () => { await page.key("Tab"); return q(`document.activeElement.getAttribute('aria-label')`); })() + "\"");
  // Long, and nothing but emoji.
  await grace("Message.add", [{ workspace: ws, channel: general, text: Array(40).fill("a long line of words about the stocktake").join("\n") }]);
  await grace("Message.add", [{ workspace: ws, channel: general, text: "🎉 👍" }]);
  await wait(`!!document.querySelector('#stream .msg-show-more')`);
  out.push("   forty lines from Grace: shown " + await q(`document.querySelector('#stream .msg-text:not([data-long=no])').dataset.long`) + ", " + await q(`document.querySelector('#stream .msg-text[data-long=shut]').clientHeight`) + " px, with \"" + await txt('#stream .msg-show-more') + "\"");
  await click('#stream .msg-show-more');
  out.push("   pressed: " + await q(`document.querySelector('#stream .msg-show-more').closest('.msg').querySelector('.msg-text').dataset.long`) + ", \"" + await txt('#stream .msg-show-more') + "\"; and \"🎉 👍\" is drawn at " + await q(`getComputedStyle(document.querySelector('#stream .rich[data-big=yes]')).fontSize`));
  // Comings and goings in one line.
  await click('#chan-add'); await click('#chan-new'); await fill('#chan-name', 'workshop'); await click('#chan-create');
  await wait(`document.querySelector('#room')?.innerText.trim()=='workshop'`);
  const workshop = (await ada2("Channel.one", [{ workspace: ws, name: "workshop" }])).id;
  out.push("   a new channel, nothing said: it asks " + await q(`[...document.querySelectorAll('.beginning-prompts button')].map(b=>b.innerText.trim()).join(' · ')`));
  // (Hedy comes in as a guest of this channel.)
  await hedy("joinInvite", [await ada2("inviteAs", [ws, "guest", "", [workshop], 0]), "Hedy Lamarr"]);
  await grace("ChannelMember.add", [{ workspace: ws, channel: workshop, user: graceId }]);
  await wait(`document.querySelector('#stream .msg-system')?.dataset.n == '2'`);
  out.push("   Hedy is added and Grace joins: one line, \"" + await q(`document.querySelector('#stream .msg-system').firstElementChild.innerText`) + "\"");
  await click('.msg-system-more');
  out.push("   \"Show each\": " + await q(`[...document.querySelectorAll('.msg-system-each > *')].map(r=>r.firstElementChild.innerText).join(' | ')`));
  await click('.msg-system-more');
  // What does not send.
  await fill(D, "x".repeat(12001)); await click('#composer .send');
  await wait(`!!document.querySelector('#stream .unsent')`);
  out.push("   a message the back end refuses stays in the list: \"" + (await txt('#stream .unsent-why')) + "\" with " + await q(`[...document.querySelectorAll('#stream .unsent button')].map(b=>b.innerText).join(' · ')`) + "; the composer is empty: " + ((await val()) == ""));
  await click('#stream .unsent-retry'); await page.sleep(500);
  out.push("   \"Try again\": still not sent: " + await has('#stream .unsent') + "; \"Edit\" puts its " + await (async () => { await click('#stream .unsent-edit'); await page.sleep(300); return (await val()).length; })() + " letters back in the composer, and the line goes: " + !(await has('#stream .unsent')));
  await clear();
  // Away from the end.
  for (let i = 1; i <= 60; i++) await grace("Message.add", [{ workspace: ws, channel: workshop, text: "line " + i }]);
  await wait(`document.querySelectorAll('#stream .msg').length >= 60`);
  await wait(`document.querySelector('#side .chan[data-name=workshop]').dataset.unread == '0'`); await page.sleep(300);
  await q(`document.querySelector('#stream').scrollTop = 600`); await page.sleep(400);
  await grace("Message.add", [{ workspace: ws, channel: workshop, text: "line 61" }]);
  await grace("Message.add", [{ workspace: ws, channel: workshop, text: "line 62" }]);
  await wait(`document.querySelector('#to-latest')?.dataset.new == '2'`);
  out.push("   scrolled back while two more arrive: \"" + await txt('#to-latest') + "\"; the day's name stays at the top: " + await q(`getComputedStyle(document.querySelector('#stream .day-head')).position`));
  const was = await q(`document.querySelector('#stream').scrollTop`);
  const first = await q(`[...document.querySelectorAll('#stream .msg')].find(m=>m.getBoundingClientRect().top >= document.querySelector('#stream').getBoundingClientRect().top)?.querySelector('.msg-text').innerText`);
  await go('general'); await go('workshop'); await page.sleep(500);
  const firstNow = await q(`[...document.querySelectorAll('#stream .msg')].find(m=>m.getBoundingClientRect().top >= document.querySelector('#stream').getBoundingClientRect().top)?.querySelector('.msg-text').innerText`);
  out.push("   to #general and back: #workshop is where it was left (\"" + first + "\" at the top: " + (firstNow == first ? "still" : "no, " + firstNow) + ", scrolled to " + (Math.abs(await q(`document.querySelector('#stream').scrollTop`) - was) < 4 ? "the same place" : "another place") + "), still unread: " + await q(`document.querySelector('#side .chan[data-name=workshop]').dataset.unread`));
  // (Kept in the browser: the page loaded again finds the same place.)
  await page.reload(); await wait(`document.querySelector('#stream')?.dataset.for != '' && document.querySelectorAll('#stream .msg').length >= 20`, 240); await page.sleep(1200);
  const firstAgain = await q(`[...document.querySelectorAll('#stream .msg')].find(m=>m.getBoundingClientRect().top >= document.querySelector('#stream').getBoundingClientRect().top)?.querySelector('.msg-text').innerText`);
  out.push("   the page loaded again: #" + await room() + " is still where it was left (\"" + first + "\" at the top: " + (firstAgain == first ? "still" : "no, " + firstAgain) + ", scrolled to " + (Math.abs(await q(`document.querySelector('#stream').scrollTop`) - was) < 4 ? "the same place" : "another place") + "), and says \"" + await txt('#to-latest') + "\"");
  await click('#to-latest'); await page.sleep(700);
  await wait(`document.querySelector('#side .chan[data-name=workshop]').dataset.unread == '0'`);
  out.push("   pressed: at its end, ending " + await stream(1) + "; read");
  await go('general');
  for (let i = 63; i <= 100; i++) await grace("Message.add", [{ workspace: ws, channel: workshop, text: "line " + i }]);
  await wait(`document.querySelector('#side .chan[data-name=workshop]').dataset.unread == '38'`);
  await go('workshop'); await page.sleep(600);
  await q(`document.querySelector('#stream').scrollTop = document.querySelector('#stream').scrollHeight`); await page.sleep(400);
  out.push("   thirty-eight more while Ada is elsewhere; opened and scrolled down: \"" + (await txt('#new-above-go')).replace(/since .*/, "since …") + "\" at the top");
  await click('#new-above-go'); await page.sleep(900);
  out.push("   pressed: the \"new\" line is in view: " + await q(`(()=>{const r=document.querySelector('#new-line').getBoundingClientRect(),b=document.querySelector('#stream').getBoundingClientRect();return r.top>=b.top&&r.bottom<=b.bottom})()`) + ", above \"" + await q(`document.querySelector('#new-line').nextElementSibling.querySelector('.msg-text').innerText`) + "\"");

  // ---- 9. The sidebar's own sections.
  await go('general');
  await page.key("Shift+Escape"); await wait(`document.querySelector('#side .chan[data-name=workshop]').dataset.unread == '0'`); await page.sleep(300);
  await click('#side-add-channels'); await click('#foot-section-new');
  await fill('#section-name', 'Projects'); await click('#section-save');
  await wait(`!!document.querySelector('.side-section[data-label=Projects]')`);
  out.push("9. a section of one's own: " + await side());
  await carry('#side .chan[data-name=workshop]', '.side-section[data-label=Projects] .side-head');
  await wait(`!!document.querySelector('.side-section[data-label=Projects] .chan[data-name=workshop]')`);
  out.push("   #workshop dragged onto it: " + await side());
  await q(`document.querySelector('#side .chan[data-name=random]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:160,clientY:300}))`); await page.sleep(200);
  out.push("   the menu of #random: " + await q(`[...document.querySelector('.chan-menu:popover-open').querySelectorAll('[role=menuitem]')].map(b=>b.innerText.trim()).join(' · ')`));
  await press(`document.querySelector('.chan-menu:popover-open .mi-move[data-section=Projects]')`);
  await wait(`!!document.querySelector('.side-section[data-label=Projects] .chan[data-name=random]')`);
  out.push("   \"Projects\" from it: " + await side() + "; kept on the back end, for any device: " + (await ada2("Place.find", [{ workspace: ws }])).filter((p) => p.section != "").length + " places");
  await grace("Message.add", [{ workspace: ws, channel: random, text: "anyone?" }]);
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread == '1'`);
  const pid = await q(`document.querySelector('.side-section[data-label=Projects]').dataset.name`);
  await click(`.side-section[data-label=Projects] .side-options`); await press(`document.querySelector('.side-section[data-label=Projects] ~ * .show-pick, .show-pick[data-show=unreads]')`);
  await wait(`document.querySelector('.side-section[data-label=Projects]').dataset.show == 'unreads'`);
  out.push("   Grace writes in #random; the section shows only what is unread: " + await side());
  await click(`.side-section[data-label=Projects] .side-options`); await press(`[...document.querySelectorAll('.show-pick[data-show=all]')].find(e=>e.closest(':popover-open'))`);
  await click(`.side-section[data-label=Projects] .side-options`); await press(`[...document.querySelectorAll('.sort-pick[data-sort=recent]')].find(e=>e.closest(':popover-open'))`);
  await wait(`document.querySelector('.side-section[data-label=Projects]').dataset.sort == 'recent'`);
  out.push("   everything again, sorted by what was said last: " + await side());
  await press(`document.querySelector('.side-section[data-label=Projects] .side-fold')`);
  await wait(`document.querySelector('.side-section[data-label=Projects]').dataset.shut == 'yes'`);
  out.push("   folded (what is unread still shows): " + await side());
  await press(`document.querySelector('.side-section[data-label=Projects] .side-fold')`);
  // A second one, their order, a new name, and gone.
  await click('#side-add-channels'); await click('#foot-section-new'); await fill('#section-name', 'On hold'); await click('#section-save');
  await wait(`!!document.querySelector('.side-section[data-label="On hold"]')`);
  await click(`.side-section[data-label="On hold"] .side-options`); await press(`[...document.querySelectorAll('.section-up')].find(e=>e.closest(':popover-open'))`);
  await wait(`document.querySelector('.side-section').dataset.label == 'On hold'`);
  out.push("   a second section, moved up: " + await side());
  await click(`.side-section[data-label="On hold"] .side-options`); await press(`[...document.querySelectorAll('.section-rename')].find(e=>e.closest(':popover-open'))`);
  await fill('#section-name', 'Waiting'); await click('#section-save');
  await wait(`!!document.querySelector('.side-section[data-label=Waiting]')`);
  await click(`.side-section[data-label=Projects] .side-options`); await press(`[...document.querySelectorAll('.section-drop')].find(e=>e.closest(':popover-open'))`); await click('#section-drop-yes button, button#section-drop-yes');
  await wait(`!document.querySelector('.side-section[data-label=Projects]')`);
  out.push("   renamed, and \"Projects\" removed: " + await side() + "; Grace's sections (they are each person's own): " + (await grace("Section.find", [{ workspace: ws }])).length + "; Zed making one in Ada's workspace: " + (await zed("Section.add", [{ workspace: ws, name: "Mine" }])).e);
  // Starred, in the order they are dragged to.
  for (const n of ["general", "random", "workshop"]) { await q(`document.querySelector('#side .chan[data-name=${n}]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:160,clientY:300}))`); await page.sleep(150); await press(`document.querySelector('.chan-menu:popover-open .mi-star')`); await page.sleep(200); }
  await wait(`document.querySelectorAll('.side-section[data-name=starred] .chan').length == 3`);
  out.push("   three starred: " + await side());
  await carry('#side .chan[data-name=workshop]', '#side .chan[data-name=general]', 0.2);
  await wait(`document.querySelector('.side-section[data-name=starred] .chan').dataset.name == 'workshop'`);
  out.push("   #workshop dragged above #general: " + await side());
  for (const n of ["general", "random", "workshop"]) { await q(`document.querySelector('#side .chan[data-name=${n}]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:160,clientY:300}))`); await page.sleep(150); await press(`document.querySelector('.chan-menu:popover-open .mi-star')`); await page.sleep(200); }
  await wait(`!document.querySelector('.side-section[data-name=starred]')`);
  // Drafts.
  await go('random'); await click(D); await page.type("half a thought"); await page.sleep(900);
  await go('general');
  await wait(`!!document.querySelector('#side .side-link[data-to=drafts]')`);
  out.push("   a draft left in #random: the sidebar says " + await txt('#side .side-link[data-to=drafts]') + "; the foot of it: " + await q(`[...document.querySelectorAll('#side-foot > button')].map(b=>b.innerText.trim()).join(' · ')`));
  await press(`document.querySelector('#side .side-link[data-to=drafts]')`); await wait(`!!document.querySelector('.draft-line')`);
  out.push("   its view at " + await q(`location.hash`) + ": " + await q(`[...document.querySelectorAll('.draft-line')].map(c=>c.querySelector('.draft-where').innerText+': '+c.querySelector('.draft-text').innerText).join(' | ')`));
  await click('.draft-open'); await wait(`document.querySelector('#room')?.innerText.trim()=='random'`); await page.sleep(300);
  out.push("   \"Open\": in #" + await room() + " with " + await show());
  await clear(); await page.sleep(900);

  // ---- 10. Channels: browsing, looking before joining, private and archived.
  await grace("Channel.add", [{ workspace: ws, name: "lunch", about: "Where and when" }]);
  await grace("Channel.add", [{ workspace: ws, name: "deliveries" }]);
  await page.sleep(300);
  await click('#chan-add'); await click('#chan-browse'); await page.sleep(300);
  const rows = () => q(`[...document.querySelectorAll('.browse-row')].map(r=>r.dataset.name).join(', ')`);
  out.push("10. every channel, by name: " + await rows() + " (" + await txt('#browse-n') + ")");
  await fill('#browse-sort select', 'members'); await page.sleep(200);
  out.push("    by members: " + await rows());
  await fill('#browse-sort select', 'newest'); await page.sleep(200);
  out.push("    newest first: " + (await rows()).split(", ").slice(0, 3).join(", ") + ", …");
  await click('.browse-show[data-show=not]'); await page.sleep(150);
  out.push("    not joined: " + await rows());
  await press(`document.querySelector('.browse-row[data-name=lunch] .browse-look')`);
  await wait(`document.querySelector('#room')?.innerText.trim()=='lunch'`); await page.sleep(300);
  out.push("    \"Look\" at #lunch: " + (await txt('#join-bar')).replace(/\s+/g, " ") + "; in the sidebar: " + await has('#side .chan[data-name=lunch]'));
  await click('#join-channel'); await wait(`!!document.querySelector('#side .chan[data-name=lunch]')`);
  out.push("    joined: a composer " + await has('#composer') + ", in the sidebar " + await has('#side .chan[data-name=lunch]'));
  await click('#chan-add'); await click('#chan-new');
  await fill('#chan-name', 'Lunch'); await page.sleep(100);
  const taken = await txt('#chan-slug');
  await fill('#chan-name', '!!!'); await page.sleep(100);
  const empty = await txt('#chan-slug');
  await fill('#chan-name', 'Spring Launch'); await page.sleep(100);
  out.push("    a new channel's name as it is typed: \"Lunch\": " + taken + " \"!!!\": " + empty + " \"Spring Launch\": " + await txt('#chan-slug') + " (Create " + (await q(`document.querySelector('#chan-create').disabled`) ? "off" : "on") + ")");
  await closeDialog('#new-channel');
  // Private, with what it means.
  await go('workshop');
  await click('#details-open'); await click('.details-tab[data-tab=settings]');
  await click('#set-private'); await page.sleep(200);
  out.push("    the Private switch asks first: \"" + await txt('#setting-title') + "\" with " + await count('#setting-means > *') + " things it means; the switch has not moved: " + await q(`document.querySelector('#set-private').getAttribute('aria-checked')`));
  await click('#setting-yes button, button#setting-yes');
  await wait(`document.querySelector('#set-private').getAttribute('aria-checked') == 'true'`);
  out.push("    agreed: private " + await q(`document.querySelector('#set-private').getAttribute('aria-checked')`) + "; Zed sees " + (await zed("Channel.find", [{ workspace: ws }])).length + " of Ada's channels; Hedy (a guest in it) still reads it: " + ((await hedy("Message.find", [{ channel: workshop, kind: "text" }, { limit: 1 }])).length == 1));
  await click('#set-archived'); await page.sleep(200); await click('#setting-yes button, button#setting-yes');
  await wait(`!!document.querySelector('#archived-bar')`);
  out.push("    archived: " + (await txt('#archived-bar')).replace(/\s+/g, " ") + "; out of the sidebar: " + !(await has('#side .chan[data-name=workshop]')) + "; Grace bringing it back: " + (await grace("channelAdmin", [workshop, "archived", false])).e);
  await click('#unarchive'); await wait(`!!document.querySelector('#composer')`);
  out.push("    Ada brings it back from the bar: a composer again " + await has('#composer') + ", in the sidebar " + await has('#side .chan[data-name=workshop]'));
  await click('#panel-close');

  // ---- 11. Group conversations.
  await click('#compose'); await press(`document.querySelector('.dm-row[data-handle="grace.hopper"]')`); await press(`document.querySelector('.dm-row[data-handle="hedy.lamarr"]')`); await click('#dm-go');
  await wait(`document.querySelector('#room')?.innerText.trim()=='Grace, Hedy'`); await page.sleep(300);
  const group = (await ada2("Channel.find", [{ workspace: ws, kind: "group" }]))[0].id;
  out.push("11. a conversation of three: " + await room() + "; it begins: " + (await txt('.beginning-about')).replace(/Started on .*/, "Started on DATE."));
  await click('#details-open'); await click('.details-tab[data-tab=about]');
  await click('#group-name-open'); await fill('#group-name', 'Friday lunch'); await click('#group-name-save');
  await wait(`document.querySelector('#room')?.innerText.trim()=='Friday lunch'`);
  out.push("    a name of Ada's own: " + await room() + ", in the sidebar: " + await has('#side .chan[data-name="Friday lunch"]') + "; to Grace it is still " + (await grace("Channel.get", [group])).kind + " of " + (await grace("Channel.get", [group])).people.split(",").length);
  await click('#group-add-about'); await page.sleep(200);
  out.push("    \"Add people\": \"" + (await q(`document.querySelector('#new-dm').closest('dialog').innerText`)).split("\n")[0] + "\", with " + await count('.dm-chip') + " chosen already; it says: " + (await q(`document.querySelector('#new-dm').closest('dialog').innerText`)).split("\n").filter((l) => l.trim() != "")[1].split(":")[0]);
  await press(`document.querySelector('.dm-row[data-handle="kofi.mensah"]')`); await click('#dm-go');
  await wait(`document.querySelector('#room')?.innerText.trim()=='Grace, Hedy, Kofi'`); await page.sleep(300);
  out.push("    with Kofi: a new conversation, " + await room() + ", with " + await count() + " messages; the first is still there: " + await has('#side .chan[data-name="Friday lunch"]') + "; group conversations now: " + (await ada2("Channel.find", [{ workspace: ws, kind: "group" }])).length);
  await go('Friday lunch'); await click('.details-tab[data-tab=about]');
  out.push("    made a channel by Hedy (a guest): " + (await hedy("groupToChannel", [group, "the-move"])).e + "; by Zed: " + (await zed("groupToChannel", [group, "the-move"])).e + "; by Grace, with a name that is taken: " + (await grace("groupToChannel", [group, "General"])).e);
  await click('#group-to-channel'); await fill('#to-channel-name', 'The Move'); await page.sleep(100);
  out.push("    \"Make it a private channel\": " + await count('#to-channel li, #to-channel > div:first-child > *') + " things it means; " + await txt('#to-channel-slug'));
  await click('#to-channel-go');
  await wait(`document.querySelector('#room')?.innerText.trim()=='the-move'`); await page.sleep(300);
  const moved = await ada2("Channel.get", [group]);
  out.push("    done: #" + await room() + " at " + await q(`location.hash`) + ", " + moved.kind + ", private " + moved.private + ", " + await txt('#members-n') + " people; Grace sees it among her channels: " + (await grace("Channel.find", [{ workspace: ws, kind: "channel" }])).some((c) => c.name == "the-move") + "; Zed: " + (await zed("Channel.find", [{ workspace: ws }])).length);
  await click('#panel-close');
  // More people: a new conversation.
  await click('#compose'); await press(`document.querySelector('.dm-row[data-handle="grace.hopper"]')`); await click('#dm-go');
  await wait(`document.querySelector('#room')?.innerText.trim()=='Grace Hopper'`); await page.sleep(300);
  out.push("    with Grace alone it begins: " + await q(`document.querySelector('.beginning').innerText.replace(/\\s+/g,' ').trim().replace(/^GH /, '')`));
};
