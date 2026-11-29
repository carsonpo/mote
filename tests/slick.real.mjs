// Slick (examples/slick) against its own Bun back end: the core of a team
// chat, start to finish. The page is one person (Ada). Three more are this
// script, each calling the same back end with a session of their own, by the
// models' own calls (`Message.add`, `Reaction.add`, …) checked by their
// rules: Grace, who is invited in; Hedy, invited as a guest; and Zed, who
// has an account and a workspace of his own and is never let into Ada's.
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
  const write = async (sel, v) => { await click(sel); await page.type(v); };
  const txt = (sel) => q(`(document.querySelector(${JSON.stringify(sel)})?.innerText ?? '(none)').replace(/\\s+/g,' ').trim()`);
  const ids = (s) => String(s).replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "ID");
  const side = () => q(`[...document.querySelectorAll('#side .chan')].map(c=>c.dataset.name+(c.dataset.unread!='0'?' ('+c.dataset.unread+(c.querySelector('.count')?', named '+c.querySelector('.count').innerText:'')+')':'')+(c.querySelector('.chan-draft')?' ✎':'')).join(', ')`);
  const line = `(m=>(m.querySelector('.msg-name')?.innerText??'…')+': '+(m.querySelector('.msg-deleted')?'[deleted]':m.querySelector('.msg-text')?.innerText.replace(/\\s+/g,' ').trim()??'')+[...m.querySelectorAll('.msg-reaction')].map(r=>' ['+r.dataset.emoji+r.querySelector('.msg-reaction-n').innerText+']').join('')+(m.querySelector('.msg-thread-n')?' ('+m.querySelector('.msg-thread-n').innerText+')':'')+(m.querySelector('.msg-in-thread')?' (in a thread)':''))`;
  const stream = (n = 3) => q(`[...document.querySelectorAll('#stream .msg')].slice(-${n}).map(${line}).join(' | ')`);
  const system = () => q(`[...document.querySelectorAll('#stream .msg-system')].map(m=>m.firstElementChild.innerText).join(' | ')`);
  const count = () => q(`document.querySelectorAll('#stream .msg').length`);
  const room = () => txt('#room');
  const go = async (name) => { await press(`[...document.querySelectorAll('#side .chan')].find(c=>c.dataset.name==${JSON.stringify(name)})`); await wait(`document.querySelector('#room')?.innerText.trim()==${JSON.stringify(name)} && document.querySelector('#stream')?.dataset.for != ''`); await page.sleep(250); };
  const hoverLast = async (sel = '#stream .msg') => { await q(`[...document.querySelectorAll(${JSON.stringify(sel)})].at(-1).dispatchEvent(new PointerEvent('pointerenter'))`); await page.sleep(140); };
  const base = await q(`location.origin`);
  // Someone else: their own cookie, the same back end.
  const person = () => { let cookie = ""; return async (name, args) => { const r = await fetch(base + "/rpc/" + name, { method: "POST", headers: { "content-type": "application/json", cookie }, body: JSON.stringify(args) }); const c = r.headers.get("set-cookie"); if (c) cookie = c.split(";")[0]; const j = await r.json(); return j.e !== undefined ? { e: j.e } : j.v; }; };
  const grace = person(), hedy = person(), zed = person(), ada2 = person();
  const names = (rows) => rows.map((r) => r.name).join(", ") || "(nothing)";

  await page.size(1280, 800);
  await wait(`!!document.querySelector('#door')`);
  // ---- 1. Accounts.
  await fill('#email', 'ada@work.example'); await fill('#password', 'correct horse'); await click('#signin');
  await wait(`document.querySelector('#door-why').innerText != ''`);
  out.push("1. the door, signed out. A sign-in nobody has: " + await txt('#door-why'));
  await click('#tab-up'); await fill('#fullname', 'Ada Lovelace'); await click('#signup');
  await wait(`!!document.querySelector('#lobby')`);
  out.push("   an account made: " + await txt('#lobby-hello') + "; workspaces: " + await q(`document.querySelectorAll('.space').length`));
  // ---- 2. A workspace.
  await fill('#space-name', 'Shop Floor Co'); await click('#space-create');
  await wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
  out.push("2. a workspace made: " + await txt('#space-name-shown') + " at " + await q(`location.hash`) + "; in #" + await room() + "; sidebar: " + await side());
  const ws = (await ada2("auth.signIn", ["ada@work.example", "correct horse"])) && (await ada2("Workspace.find", [{}]))[0].id;
  const adaId = (await ada2("auth.me", [])).id;
  out.push("   Ada is " + (await ada2("Member.find", [{ workspace: ws }]))[0].role + ", @" + (await ada2("Profile.find", [{ workspace: ws }]))[0].handle);
  // ---- 3. Writing: marks, completions, an emoji by name.
  await write('#composer .draft', 'Morning. **Blade** order is _in_, see https://example.com/blades and `SKU-7` :tad');
  await page.sleep(150);
  out.push("3. typing \":tad\" offers: " + await q(`[...document.querySelectorAll('.offer')].map(o=>o.dataset.key).join(', ')`));
  await page.key("Enter"); await page.key("Enter");
  await wait(`document.querySelectorAll('#stream .msg').length == 1`);
  out.push("   sent: " + await stream() + "; drawn as: " + await q(`[...document.querySelector('#stream .msg .md-p').children].map(e=>e.tagName.toLowerCase()+(e.className.includes('md-')?'.'+[...e.classList].find(c=>c.startsWith('md-')):'')).join(' ')`));
  await write('#composer .draft', '- oak'); await q(`document.querySelector('#composer .draft').value += '\\n- ash\\n> measure twice'`); await q(`document.querySelector('#composer .draft').dispatchEvent(new Event('input',{bubbles:true}))`); await page.sleep(60); await page.key("Enter");
  await wait(`document.querySelectorAll('#stream .msg-text').length == 2`);
  out.push("   a list and a quote: " + await q(`[...[...document.querySelectorAll('#stream .msg-text')].at(-1).querySelector('.rich').children].map(e=>e.tagName.toLowerCase()+'('+e.children.length+')').join(' ')`));
  // ---- 4. An invitation, and Grace.
  await click('#side-invite'); await click('#invite-make');
  await wait(`!!document.querySelector('#invite-link')`);
  const code = (await txt('#invite-link')).split("/").pop();
  out.push("4. an invitation link: " + (await txt('#invite-link')).replace(code, "CODE"));
  await press(`document.querySelector('#invite').closest('dialog').querySelector('[aria-label=Close]')`);
  const graceId = (await grace("auth.signUp", ["grace@work.example", "battery staple"])).id;
  await grace("Account.add", [{ email: "grace@work.example", name: "Grace Hopper" }]);
  const peek = await grace("peekInvite", [code]);
  out.push("   Grace holds it: " + peek.by + " invited her to " + peek.name + " (" + peek.people + " there); she joins: /" + await grace("joinInvite", [code, "Grace Hopper"]));
  await wait(`document.querySelector('#members-n')?.innerText == '2'`);
  out.push("   the page hears of it: " + await system() + "; people in #general: " + await txt('#members-n'));
  const general = (await grace("Channel.one", [{ workspace: ws, name: "general" }])).id;
  const random = (await grace("Channel.one", [{ workspace: ws, name: "random" }])).id;
  // ---- 5. Live: Grace speaks and types; the page does nothing.
  await grace("Message.add", [{ workspace: ws, channel: general, text: "morning all" }]);
  await wait(`document.querySelectorAll('#stream .msg').length == 3`);
  out.push("5. Grace says something: " + await stream(1));
  await grace("typing", [general, ""]);
  await wait(`document.querySelector('#composer .typing').innerText != ''`);
  out.push("   Grace types: " + await txt('#composer .typing'));
  await grace("Presence.add", [{ workspace: ws }]);
  await wait(`document.querySelector('#me .presence').dataset.here == 'yes'`);
  out.push("   Ada is here: her own mark says " + await q(`document.querySelector('#me .presence').dataset.here`));
  // ---- 6. A private channel, and who can see what.
  await click('#chan-add'); await click('#chan-new');
  await fill('#chan-name', 'Hiring Plans'); await fill('#chan-about', 'Who we hire next'); await click('#chan-private');
  out.push("6. a private channel: " + await txt('#chan-slug'));
  await click('#chan-create');
  await wait(`document.querySelector('#room')?.innerText.trim()=='hiring-plans'`);
  const plans = (await ada2("Channel.one", [{ workspace: ws, name: "hiring-plans" }])).id;
  await write('#composer .draft', 'second builder before summer'); await page.key("Enter");
  await wait(`document.querySelectorAll('#stream .msg').length == 1`);
  out.push("   made: #" + await room() + "; " + (await txt('.beginning')).replace(/ on .*/, ""));
  out.push("   Grace (a member, not in it) sees channels: " + names(await grace("Channel.find", [{ workspace: ws }, { order: "name" }])) + "; its messages: " + (await grace("Message.find", [{ channel: plans }])).length + "; adding herself: " + (await grace("ChannelMember.add", [{ workspace: ws, channel: plans, user: graceId }])).e);
  // Zed: an account, a workspace of his own, and nothing of Ada's.
  const zedId = (await zed("auth.signUp", ["zed@elsewhere.example", "tr0ub4dor&3"])).id;
  await zed("Account.add", [{ email: "zed@elsewhere.example", name: "Zed" }]);
  await zed("createWorkspace", ["Elsewhere", "Zed"]);
  out.push("   Zed (not in the workspace) sees: workspaces " + names(await zed("Workspace.find", [{}])) + "; Ada's channels " + (await zed("Channel.find", [{ workspace: ws }])).length + ", messages " + (await zed("Message.find", [{ channel: general }])).length + ", people " + (await zed("Profile.find", [{ workspace: ws }])).length + ", members " + (await zed("Member.find", [{ workspace: ws }])).length + ", unread " + (await zed("unread", [ws, adaId])).length);
  out.push("   Zed writes into #general: " + (await zed("Message.add", [{ workspace: ws, channel: general, text: "let me in" }])).e + "; joins it: " + (await zed("ChannelMember.add", [{ workspace: ws, channel: general, user: zedId }])).e + "; opens a DM with Ada: " + (await zed("openDm", [ws, [adaId]])).e);
  // Ada brings Grace in.
  await click('#members-open'); await click('#add-people');
  await press(`[...document.querySelectorAll('.add-row')].find(r=>r.innerText.includes('Grace')).querySelector('.add-go')`);
  await wait(`document.querySelector('#members-count')?.innerText.startsWith('2')`);
  await click('#add-done');
  out.push("   Ada adds Grace: " + await txt('#members-count') + " (Grace, who said she is here, is marked " + await q(`document.querySelector('.member-row[data-user="${graceId}"] .presence')?.dataset.here`) + "); " + await system() + "; Grace now sees: " + names(await grace("Channel.find", [{ workspace: ws }, { order: "name" }])) + " and reads " + (await grace("Message.find", [{ channel: plans, kind: "text" }])).map((m) => m.text).join(" | "));
  // ---- 7. A channel's details: reworded, by a member; the rest by its maker.
  await click('.details-tab[data-tab=about]'); await click('#about-edit-open');
  await fill('#about-topic', 'Role goes out on the 20th'); await fill('#about-name', 'Hiring'); await click('#about-save');
  await wait(`document.querySelector('#room')?.innerText.trim()=='hiring'`);
  out.push("7. renamed, with a topic: #" + await room() + " · " + await txt('#topic') + " at " + await q(`location.hash`));
  out.push("   Grace may reword it too: " + (await grace("Channel.set", [plans, { topic: "Role goes out on the 21st" }])).topic + "; but not open it up: " + (await grace("Channel.set", [plans, { private: false }])).e + "; nor archive it: " + (await grace("channelAdmin", [plans, "archived", true])).e);
  await click('#panel-close');
  // ---- 8. Unread, a mention, and where Ada has read to.
  await go('general');
  out.push("8. Grace writes in #random before joining it: " + (await grace("Message.add", [{ workspace: ws, channel: random, text: "hello?" }])).e + "; she joins (it is public): " + ((await grace("ChannelMember.add", [{ workspace: ws, channel: random, user: graceId }])).user == graceId));
  await grace("Message.add", [{ workspace: ws, channel: random, text: "saw blade is dull" }]);
  await grace("Message.add", [{ workspace: ws, channel: random, text: "@ada.lovelace can you order one?" }]);
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread == '2' && !!document.querySelector('#side .chan[data-name=random] .count')`);
  out.push("   in #general while Grace writes twice in #random, naming Ada once: " + await side());
  await go('random');
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread == '0'`);
  out.push("   opened: the \"new\" line stands above \"" + await q(`document.querySelector('#new-line')?.nextElementSibling?.querySelector('.msg-text')?.innerText ?? '(no line)'`) + "\"; her name is lit: " + await q(`document.querySelector('#stream .mention[data-me=yes]')?.innerText ?? '(no)'`) + "; sidebar: " + await side());
  await page.sleep(400);
  const seen = (await ada2("Place.find", [{ channel: random }]))[0];
  out.push("   on another device Ada has read #random to its end: " + (seen.seen == (await ada2("Message.find", [{ channel: random }, { order: "at", last: 1 }]))[0].at) + ", unread there: " + (await ada2("unread", [ws, adaId])).find((u) => u.channel == random).n);
  // ---- 9. Reactions.
  await hoverLast(); await click('.msg-bar .msg-react');
  await wait(`!![...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-reaction')`);
  const lastId = await q(`[...document.querySelectorAll('#stream .msg')].at(-1).dataset.id`);
  await grace("Reaction.add", [{ workspace: ws, channel: random, message: lastId, emoji: "👍" }]);
  await grace("Reaction.add", [{ workspace: ws, channel: random, message: lastId, emoji: "🛠️" }]);
  await wait(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelectorAll('.msg-reaction').length == 2`);
  out.push("9. a thumbs-up from Ada, then one from Grace, and tools: " + await stream(1) + "; the thumb is marked as Ada's own: " + await q(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-reaction').getAttribute('aria-pressed')`));
  await press(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-reaction')`);
  await wait(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-reaction-n').innerText == '1'`);
  out.push("   Ada takes hers back: " + await stream(1) + "; Zed reacting: " + (await zed("Reaction.add", [{ workspace: ws, channel: random, message: lastId, emoji: "👀" }])).e);
  // ---- 10. A thread.
  await hoverLast(); await click('.msg-bar .msg-reply');
  await wait(`!!document.querySelector('#thread')`);
  await write('#thread-composer .draft', 'which size?'); await page.key("Enter");
  await wait(`document.querySelectorAll('#thread .msg').length == 2`);
  await grace("Message.add", [{ workspace: ws, channel: random, parent: lastId, inChannel: false, text: "254 mm" }]);
  await press(`document.querySelector('#thread-composer .also input')`);
  await write('#thread-composer .draft', 'ordered, here Thursday'); await page.key("Enter");
  await wait(`document.querySelectorAll('#thread .msg').length == 4`);
  out.push("10. a thread at " + ids(await q(`location.hash`)) + ": " + await q(`[...document.querySelectorAll('#thread .msg')].map(${line}).join(' | ')`) + " · " + await txt('#thread-count'));
  await wait(`[...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-in-thread')`);
  out.push("    in the channel: " + await stream(2));
  out.push("    a reply to a reply is refused: " + (await grace("Message.add", [{ workspace: ws, channel: random, parent: (await grace("Message.find", [{ parent: lastId }]))[0].id, text: "nested" }])).e + "; a thread from another channel: " + (await grace("Message.add", [{ workspace: ws, channel: general, parent: lastId, text: "elsewhere" }])).e);
  await click('#thread-close');
  await press(`document.querySelector('#side .side-link[data-to=threads]')`);
  await wait(`document.querySelectorAll('.thread-card').length == 1`);
  out.push("    the threads view: " + await q(`[...document.querySelectorAll('.thread-card')].map(c=>c.querySelector('a').innerText+', '+c.querySelectorAll('.msg').length+' messages shown').join(' | ')`));
  // ---- 11. Edit and delete.
  await go('random');
  await click('#composer .draft'); await page.key("ArrowUp");
  await wait(`!!document.querySelector('#edit-box')`);
  out.push("11. up-arrow in an empty composer edits: " + await q(`document.querySelector('#edit-box').value`));
  await fill('#edit-box', 'ordered, here Friday'); await click('.edit-save');
  await wait(`!!document.querySelector('#stream .edited')`);
  out.push("    saved: " + await stream(1));
  const adas = (await ada2("Message.find", [{ channel: random, who: adaId }, { order: "at", last: 1 }]))[0].id;
  out.push("    Grace edits Ada's: " + (await grace("Message.set", [adas, { text: "mine now" }])).e + "; Ada moves her own to another channel: " + (await ada2("Message.set", [adas, { channel: general }])).e + "; Ada gives it reactions it never had: " + (await ada2("Message.set", [adas, { reacts: "👍=x,y,z" }])).e);
  await hoverLast(); await click('.msg-bar .msg-more'); await click('.msg-menu .mi-delete'); await click('#delete-yes button, button#delete-yes');
  await wait(`![...document.querySelectorAll('#stream .msg')].at(-1).querySelector('.msg-in-thread')`);
  out.push("    deleted: the channel ends with " + await stream(1));
  const dull = (await grace("Message.find", [{ channel: random, text: "saw blade is dull" }]))[0].id;
  await grace("Message.add", [{ workspace: ws, channel: random, parent: dull, inChannel: false, text: "very" }]);
  await grace("Message.set", [dull, { deleted: true, text: "" }]);
  await wait(`!!document.querySelector('#stream .msg-deleted')`);
  out.push("    Grace deletes one that has a reply: " + await q(`[...document.querySelectorAll('#stream .msg')].map(${line}).join(' | ')`));
  // ---- 12. A direct message, by the quick switcher.
  await click('#switch-open'); await page.type("grace"); await page.sleep(250); await page.key("Enter");
  await wait(`document.querySelector('#room')?.innerText.trim()=='Grace Hopper'`);
  await write('#composer .draft', 'lunch at noon?'); await page.key("Enter");
  await wait(`document.querySelectorAll('#stream .msg').length == 1`);
  const dm = (await ada2("Channel.find", [{ workspace: ws, kind: "dm" }]))[0];
  out.push("12. ⌘K, \"grace\", Enter: a conversation with " + await room() + " at " + ids(await q(`location.hash`)) + ": " + await stream(1) + "; sidebar: " + await side());
  out.push("    it is the same one from her side: " + ((await grace("openDm", [ws, [adaId]])) == dm.id) + "; Zed reads it: " + (await zed("Message.find", [{ channel: dm.id }])).length + " messages");
  await go('general');
  await grace("Message.add", [{ workspace: ws, channel: dm.id, text: "yes. the noodle place" }]);
  await wait(`!!document.querySelector('#side .chan[data-kind=dm] .count')`);
  out.push("    Grace answers while Ada is elsewhere: " + await side());
  // ---- 13. Mark unread.
  await go('random');
  await q(`document.querySelectorAll('#stream .msg')[1].dispatchEvent(new PointerEvent('pointerenter'))`); await page.sleep(140);
  await click('.msg-bar .msg-more'); await click('.msg-menu .mi-unread');
  await go('general');
  await wait(`document.querySelector('#side .chan[data-name=random]').dataset.unread != '0'`);
  out.push("13. #random marked unread from its second message, then left: " + await side());
  // ---- 14. A draft, kept a conversation each.
  await write('#composer .draft', 'half a thought'); await page.sleep(900);
  await go('hiring');
  out.push("14. a draft left in #general: " + await side() + "; the composer here holds \"" + await q(`document.querySelector('#composer .draft').value`) + "\"");
  await go('general');
  out.push("    back: \"" + await q(`document.querySelector('#composer .draft').value`) + "\"");
  await fill('#composer .draft', ''); await page.sleep(900);
  // ---- 15. Status, away, and what an admin may do.
  await click('#me'); await click('#me-status'); await press(`document.querySelectorAll('.status-idea')[4]`); await click('#status-save');
  await click('#me'); await click('#me-away-menu');
  await wait(`document.querySelector('#me .presence').dataset.here == 'no'`);
  await click('#me');
  out.push("15. a status, and away: " + await txt('#me-status') + ", " + await txt('#me-here') + "; as Grace sees Ada: " + ((p) => p.statusEmoji + " " + p.statusText)((await grace("Profile.find", [{ workspace: ws, user: adaId }]))[0]) + ", away " + (await grace("Presence.find", [{ workspace: ws, user: adaId }]))[0].away);
  await q(`document.activeElement.blur()`); await page.key("Escape");
  await press(`document.querySelector('#stream .msg[data-who="${graceId}"] .msg-name')`);
  await wait(`!!document.querySelector('#profile-admin')`);
  await press(`document.querySelector('.role-set[data-role=admin]')`);
  await wait(`document.querySelector('#profile-role')?.innerText == 'admin'`);
  out.push("    Ada makes Grace an admin: " + await txt('#profile-name') + ", " + await txt('#profile-role') + "; Grace may now limit who posts in #random: " + !! (await grace("channelAdmin", [random, "posting", true])) + "; but not unseat the owner: " + (await grace("adminRole", [ws, adaId, "member"])).e);
  await grace("channelAdmin", [random, "posting", false]);
  await click('#panel-close');
  // A guest sees only what she is put in.
  const guestCode = await grace("createInvite", [ws, "guest", ""]);
  const hedyId = (await hedy("auth.signUp", ["hedy@partner.example", "frequency hop"])).id;
  await hedy("Account.add", [{ email: "hedy@partner.example", name: "Hedy" }]);
  await hedy("joinInvite", [guestCode, "Hedy Lamarr"]);
  out.push("    Hedy joins as a guest and sees: " + names(await hedy("Channel.find", [{ workspace: ws }])) + "; joining #general herself: " + (await hedy("ChannelMember.add", [{ workspace: ws, channel: general, user: hedyId }])).e);
  await grace("ChannelMember.add", [{ workspace: ws, channel: random, user: hedyId }]);
  out.push("    Grace puts her in #random: she sees " + names(await hedy("Channel.find", [{ workspace: ws }])) + ", " + (await hedy("Message.find", [{ channel: random, kind: "text" }])).length + " messages there, and the DM between Ada and Grace: " + (await hedy("Message.find", [{ channel: dm.id }])).length);
  await ada2("adminActive", [ws, hedyId, false]);
  out.push("    deactivated, she sees: " + names(await hedy("Channel.find", [{ workspace: ws }])) + "; writes: " + (await hedy("Message.add", [{ workspace: ws, channel: random, text: "still here?" }])).e);
  // ---- 16. A long conversation: the newest fifty, then pages backwards.
  for (let i = 1; i <= 70; i++) await grace("Message.add", [{ workspace: ws, channel: plans, text: "line " + i }]);
  await go('hiring');
  await wait(`document.querySelectorAll('#stream .msg').length >= 50`);
  out.push("16. seventy more lines in #hiring; opened: " + await count() + " shown, from \"" + await q(`document.querySelector('#stream .msg .msg-text').innerText`) + "\", earlier ones offered: " + await has('#older'));
  await click('#older');
  await wait(`document.querySelectorAll('#stream .msg').length > 60`);
  out.push("    a page back: " + await count() + " shown, from \"" + await q(`document.querySelector('#stream .msg .msg-text').innerText`) + "\"; the very beginning shows: " + await has('.beginning'));
  await q(`document.querySelector('#stream').scrollTop = 200`); await page.sleep(300);
  await grace("Message.add", [{ workspace: ws, channel: plans, text: "line 71" }]);
  await wait(`!!document.querySelector('#to-latest')`);
  out.push("    scrolled up while one more arrives: \"Jump to latest\" is offered: " + await has('#to-latest') + ", and the sidebar still counts what Ada has not reached: " + await q(`document.querySelector('#side .chan[data-name=hiring]').dataset.unread`));
  await click('#to-latest'); await page.sleep(700);
  await wait(`document.querySelector('#side .chan[data-name=hiring]').dataset.unread == '0'`);
  out.push("    pressed: at the end again: " + !(await has('#to-latest')) + ", ending " + await stream(1) + "; unread now: " + await q(`document.querySelector('#side .chan[data-name=hiring]').dataset.unread`));
  // ---- 17. Folding the sidebar's sections; light and dark; a phone.
  await press(`document.querySelector('.side-section[data-name=channels] .side-fold')`);
  await wait(`document.querySelector('.side-section[data-name=channels]').dataset.shut == 'yes'`);
  out.push("17. channels folded: " + await side());
  await press(`document.querySelector('.side-section[data-name=channels] .side-fold')`);
  await click('#me'); await click('#look-dark'); await page.sleep(200);
  out.push("    the dark look: the page's ground is " + await q(`getComputedStyle(document.querySelector('#main')).backgroundColor`));
  if (process.env.SHOT) await page.shot(process.env.SHOT + "slick-dark.png");
  await click('#me'); await click('#look-light'); await page.sleep(200);
  out.push("    the light look: " + await q(`getComputedStyle(document.querySelector('#main')).backgroundColor`));
  if (process.env.SHOT) await page.shot(process.env.SHOT + "slick.png");
  await page.size(390, 780); await page.sleep(300);
  out.push("    at a phone's width, in a conversation: sidebar " + await has('#side') + ", rail " + await has('#rail') + ", conversation " + await has('#conversation'));
  await click('#mobile-back'); await page.sleep(300);
  out.push("    back: sidebar " + await has('#side') + ", conversation " + await has('#conversation') + ", at " + await q(`location.hash`));
  await page.size(1280, 800); await page.sleep(300);
  // ---- 18. What is not built says so.
  const areas = [];
  for (const a of ["activity", "later", "files", "people", "search", "prefs", "admin", "automation"]) { await q(`location.hash = '#/shop-floor-co/${a}'`); await page.sleep(160); areas.push(a + ": " + await q(`document.querySelector('#main .not-built')?.dataset.area ?? '(built)'`)); }
  out.push("18. the areas still to come, each at its address: " + areas.join("; "));
  // ---- 19. Out, and in again.
  await q(`location.hash = '#/shop-floor-co/c/general'`); await page.sleep(300);
  await click('#me'); await click('#signout');
  await wait(`!!document.querySelector('#door')`);
  out.push("19. signed out: the door, at " + (await q(`location.hash`) || "#/"));
  await fill('#email', 'ada@work.example'); await fill('#password', 'correct horse'); await click('#signin');
  await wait(`document.querySelector('#stream')?.dataset.for != '' && document.querySelectorAll('#side .chan').length > 2`, 240);
  out.push("    signed in again: straight to " + await txt('#space-name-shown') + ", #" + await room() + "; sidebar: " + await side());
  // ---- 20. The demo: a visitor's own workspace, apart from every real one.
  await click('#me'); await click('#signout');
  await wait(`!!document.querySelector('#try-demo')`);
  await click('#try-demo');
  await wait(`document.querySelector('#stream')?.dataset.for != '' && document.querySelectorAll('#side .chan').length > 5`, 400);
  // (The demo's own section of the sidebar is written a moment after it opens.)
  await wait(`!!document.querySelector('#side .side-section[data-label$=Making]')`, 200);
  await page.sleep(500);
  out.push("20. \"Try the demo\": " + await txt('#space-name-shown') + ", as " + await q(`document.querySelector('#me-name')?.innerText ?? ''`) + "; sidebar: " + await side() + "; in sections: " + await q(`[...document.querySelectorAll('#side .side-section')].map(s=>s.dataset.label+' '+s.querySelectorAll('.chan').length).join(', ')`));
  await go('launch-spring');
  out.push("    #launch-spring: " + await count() + " messages, " + await q(`document.querySelectorAll('#stream .msg-thread').length`) + " threads, " + await q(`document.querySelectorAll('#stream .msg-reaction').length`) + " reactions, the \"new\" line: " + await has('#new-line') + ", a block of code: " + await has('#stream .md-pre'));
  await click('#rail-space');
  await wait(`!!document.querySelector('#lobby')`);
  out.push("    the visitor's workspaces: " + await q(`[...document.querySelectorAll('.space')].map(s=>s.innerText.replace(/\\s+/g,' ').trim()).join(' | ')`) + "; Ada's is not among them, and to Ada the demo is not there: " + (await ada2("Workspace.find", [{}])).map((w) => w.name).join(", "));
};
