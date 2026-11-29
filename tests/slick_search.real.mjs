// Slick (examples/slick): search, activity and how people are told.
// The page is Ada, who owns the workspace. The rest are this script, each
// with a session of their own on the same back end: Grace, a member; Hedy, a
// guest; Ivan, a member who is in nothing but #general; and Zed, who has an
// account and a workspace of his own and is never let into Ada's.
//
// First what nobody may find (the hostile part), then what the modifiers
// do, then who is told about a message and why (a table of cases through
// `explainNotify` and each person's inbox), then the views themselves.
export default async (page) => {
  const out = [];
  try { await run(page, out); } catch (e) { out.push("THREW: " + String(e.message).split("\n")[0]); }
  return out;
};

const run = async (page, out) => {
  const q = (js) => page.eval(js);
  const wait = async (js, n = 160) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); const ok = await q(js); if (!ok) out.push("   (waited in vain for: " + js.slice(0, 140) + ")"); return ok; };
  const has = (sel) => q(`!!document.querySelector(${JSON.stringify(sel)})`);
  const click = async (sel) => { if (!(await has(sel))) { out.push("   (nothing to press at " + sel + ")"); return; } await q(`document.querySelector(${JSON.stringify(sel)}).scrollIntoView({block:'center'})`); await page.click(sel); await page.sleep(90); };
  const real = async (js) => { const at = await q(`(()=>{const e=(${js});if(!e)return null;const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`); if (!at) { out.push("   (nothing to press: " + js.slice(0, 80) + ")"); return; } for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", clickCount: 1 }); await page.sleep(140); };
  // (What Ada was told of Grace's messages stands at the top in the middle for five seconds, and its box is
  // over the search field and its chips: before searching, the notes are let go.)
  const calm = async () => { await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 640, y: 520 }); await wait(`!document.querySelector('[role=region][aria-label=Notifications] [data-title]') && !document.querySelector('[popover][role=status] > div')`, 240); };
  const until = async (f) => { for (let i = 0; i < 120; i++) { if (await f()) return true; await page.sleep(100); } out.push("   (waited in vain for the back end)"); return false; };
  const press = async (js) => { await q(`(${js}).click()`); await page.sleep(140); };
  const fill = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.focus();e.value=${JSON.stringify(v)};e.dispatchEvent(new Event('input',{bubbles:true}))})()`); await page.sleep(70); };
  const txt = (sel) => q(`(document.querySelector(${JSON.stringify(sel)})?.innerText ?? '(none)').replace(/\\s+/g,' ').trim()`);
  const all = (sel, f = "e=>e.innerText.replace(/\\s+/g,' ').trim()") => q(`[...document.querySelectorAll(${JSON.stringify(sel)})].map(${f}).join(' | ')`);
  const base = await q(`location.origin`);
  // (`file`: sends a file to the back end's store and puts it in a conversation, as a page does; with `say`, in a message.)
  const person = () => { let cookie = ""; const call = async (name, args) => { const r = await fetch(base + "/rpc/" + name, { method: "POST", headers: { "content-type": "application/json", cookie }, body: JSON.stringify(args) }); const c = r.headers.get("set-cookie"); if (c) cookie = c.split(";")[0]; const j = await r.json(); return j.e !== undefined ? { e: j.e } : j.v; }; call.file = async (ws, channel, name, bytes, say) => { const r = await fetch(base + "/file?name=" + encodeURIComponent(name), { method: "POST", headers: { cookie }, body: bytes }); const f = (await r.json().catch(() => ({}))).v; if (!f) return { e: "the file store said " + r.status }; const u = await call("Upload.add", [{ workspace: ws, channel, name, file: f }]); if (u.e || say === undefined) return u; const m = await call("Message.add", [{ workspace: ws, channel, kind: "file", text: say, files: [u.id] }]); return m.e ? m : u; }; return call; };
  const ada = person(), grace = person(), hedy = person(), ivan = person(), zed = person();
  const Q = (o = {}) => ({ words: [], phrases: [], minus: [], inChannels: [], inPeople: [], from: [], after: 0, before: 0, has: [], is: [], ...o });
  const find = (who, ws, o, tab = "messages", sort = "relevance", n = 1) => who("searchFor", [ws, Q(o), tab, sort, n]);
  const sum = (f) => f.e !== undefined ? "refused (" + f.e + ")" : f.error ? "told: " + f.error.replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "ID") : `${f.messages} messages, ${f.files} files, ${f.people} people, ${f.channels} channels`;
  const lit = (s) => s.replace(/\u0001/g, "[").replace(/\u0002/g, "]").replace(/\s+/g, " ");
  const snips = (f) => f.hits ? f.hits.map((h) => lit(h.snippet)).join(" | ") || "(nothing)" : "(nothing)";

  await page.size(1280, 800);
  await wait(`!!document.querySelector('#door')`);
  // ---- 0. The cast. Ada through the page; the others through the back end.
  await click('#tab-up'); await fill('#email', 'ada@work.example'); await fill('#password', 'correct horse'); await fill('#fullname', 'Ada Lovelace'); await click('#signup');
  await wait(`!!document.querySelector('#lobby')`);
  await fill('#space-name', 'Kiln Works'); await click('#space-create');
  await wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
  await ada("auth.signIn", ["ada@work.example", "correct horse"]);
  const ws = (await ada("Workspace.find", [{}]))[0].id;
  const adaId = (await ada("auth.me", [])).id;
  const join = async (who, mail, name, role) => { const id = (await who("auth.signUp", [mail, "battery staple"])).id; await who("Account.add", [{ email: mail, name }]); const code = await ada("createInvite", [ws, role, ""]); await who("joinInvite", [code, name]); return id; };
  const graceId = await join(grace, "grace@work.example", "Grace Hopper", "member");
  const hedyId = await join(hedy, "hedy@work.example", "Hedy Lamarr", "guest");
  const ivanId = await join(ivan, "ivan@work.example", "Ivan Sutherland", "member");
  const zedId = (await zed("auth.signUp", ["zed@elsewhere.example", "tr0ub4dor&3"])).id;
  await zed("Account.add", [{ email: "zed@elsewhere.example", name: "Zed" }]);
  await zed("createWorkspace", ["Elsewhere", "Zed"]);
  const zws = (await zed("Workspace.find", [{}]))[0].id;
  const chan = async (name) => (await ada("Channel.one", [{ workspace: ws, name }])).id;
  const general = await chan("general"), random = await chan("random");
  const glaze = (await ada("Channel.add", [{ workspace: ws, name: "glaze" }])).id;
  const plans = (await ada("Channel.add", [{ workspace: ws, name: "plans", private: true, about: "The quiet budget" }])).id;
  await grace("ChannelMember.add", [{ workspace: ws, channel: random, user: graceId }]);
  await ada("ChannelMember.add", [{ workspace: ws, channel: random, user: hedyId }]);
  const dm = await ada("openDm", [ws, [graceId]]);
  const say = async (who, channel, text, more = {}) => (await who("Message.add", [{ workspace: ws, channel, text, ...more }])).id;
  const m1 = await say(ada, general, "The kiln schedule is posted by the door.");
  await say(ada, glaze, "Celadon wants the kiln at cone 10, see https://example.com/cones for the chart");
  const secret = await say(ada, plans, "Kiln budget is 9000 and nobody outside this room knows");
  await say(ada, random, "Whoever left the kiln shelf out, thank you");
  await say(ada, dm, "Between us: the kiln repair is booked");
  await say(grace, dm, "Understood, I will keep the kiln log");
  // (The first thing that comes for Ada while her page is open: a note, a sound, and an offer of desktop notifications.)
  await wait(`document.querySelectorAll('[role=region][aria-label=Notifications] [role=status]').length == 2 && !!document.querySelector('.ping-tone')`);
  const firstNotes = await all('[role=region][aria-label=Notifications] [role=status]', "e=>e.innerText.replace(/\\s+/g,' ').trim()"), firstTone = await q(`(a=>!!a && a.src.startsWith('blob:') && a.autoplay)(document.querySelector('.ping-tone'))`);
  await zed("Message.add", [{ workspace: zws, channel: (await zed("Channel.one", [{ workspace: zws, name: "general" }])).id, text: "Our kiln is elsewhere" }]);

  // ---- 1. Hostile: who finds what, for the one word every conversation holds.
  out.push("1. \"kiln\" is said in #general, #glaze (public, only Ada in it), #plans (private, only Ada), #random, a DM of Ada and Grace, and in Zed's own workspace.");
  const a1 = await find(ada, ws, { words: ["kiln"] });
  out.push("   Ada (in all of hers): " + sum(a1));
  const g1 = await find(grace, ws, { words: ["kiln"] }, "messages", "newest");
  out.push("   Grace (a member; not in #plans): " + sum(g1) + ": " + snips(g1));
  const h1 = await find(hedy, ws, { words: ["kiln"] });
  out.push("   Hedy (a guest, in #random only): " + sum(h1) + ": " + snips(h1));
  const i1 = await find(ivan, ws, { words: ["kiln"] }, "messages", "newest");
  out.push("   Ivan (a member, in #general only; the DM is not his): " + sum(i1) + ": " + snips(i1));
  const z1 = await find(zed, ws, { words: ["kiln"] });
  out.push("   Zed, asking Ada's workspace: " + sum(z1) + "; asking his own: " + sum(await find(zed, zws, { words: ["kiln"] })) + "; Ada asking Zed's: " + sum(await find(ada, zws, { words: ["kiln"] })));
  out.push("   nobody signed in: " + sum(await person()("searchFor", [ws, Q({ words: ["kiln"] }), "messages", "relevance", 1])));
  out.push("   the private words themselves, by Grace: \"budget\" " + sum(await find(grace, ws, { words: ["budget"] })) + "; \"9000\" " + sum(await find(grace, ws, { phrases: ["budget is 9000"] })) + "; by what it is not: -schedule " + (await find(grace, ws, { words: ["kiln"], minus: ["schedule"] })).messages + " (Ada: " + (await find(ada, ws, { words: ["kiln"], minus: ["schedule"] })).messages + ")");
  out.push("   Grace narrows to it: in:#plans " + sum(await find(grace, ws, { words: ["kiln"], inChannels: ["plans"] })) + "; a channel that never was: " + sum(await find(grace, ws, { words: ["kiln"], inChannels: ["planz"] })));
  out.push("   Grace by its id: " + sum(await find(grace, ws, { inChannels: [plans] })) + "; by who wrote, with no words: from:@ada.lovelace gives " + (await find(grace, ws, { from: ["ada.lovelace"] })).messages + " (Ada herself: " + (await find(ada, ws, { from: ["me"] })).messages + ")");
  out.push("   channels named \"plans\": Grace " + (await find(grace, ws, { words: ["plans"] }, "channels")).channels + ", Hedy " + (await find(hedy, ws, { words: ["plans"] }, "channels")).channels + ", Ada " + (await find(ada, ws, { words: ["plans"] }, "channels")).channels + "; \"glaze\" (public): Grace " + (await find(grace, ws, { words: ["glaze"] }, "channels")).channels + ", Hedy (a guest) " + (await find(hedy, ws, { words: ["glaze"] }, "channels")).channels);
  out.push("   people called Grace: Hedy finds " + (await find(hedy, ws, { words: ["grace"] }, "people")).people + ", Zed " + (await find(zed, ws, { words: ["grace"] }, "people")).people + "; in the DM of Ada and Grace, Ivan asks in:@grace.hopper: " + sum(await find(ivan, ws, { words: ["kiln"], inPeople: ["grace.hopper"] })) + ", Grace asks in:@ada.lovelace: " + (await find(grace, ws, { words: ["kiln"], inPeople: ["ada.lovelace"] })).messages);
  // Let in, then put out again: what she finds follows.
  const row = await ada("ChannelMember.add", [{ workspace: ws, channel: plans, user: graceId }]);
  out.push("   Ada lets Grace into #plans: she finds " + (await find(grace, ws, { words: ["budget"] })).messages + "; Ada takes her out again: " + (await ada("ChannelMember.del", [row.id])) + " row, and she finds " + (await find(grace, ws, { words: ["budget"] })).messages);
  await ada("adminActive", [ws, hedyId, false]);
  out.push("   Hedy, deactivated: " + sum(await find(hedy, ws, { words: ["kiln"] })) + "; back again: " + ((await ada("adminActive", [ws, hedyId, true])) && sum(await find(hedy, ws, { words: ["kiln"] }))));
  out.push("   rebuilding the index: Grace " + (await grace("reindex", [ws])).e + "; Zed " + (await zed("reindex", [ws])).e + "; Ada: " + ((await ada("reindex", [ws])) > 6 ? "done" : "?") + ", and Grace still finds " + (await find(grace, ws, { words: ["kiln"] })).messages);

  // ---- 2. The index follows the messages.
  const e1 = await say(grace, general, "The wedging table wobbles");
  out.push("2. a message found: " + snips(await find(ada, ws, { words: ["wobbles"] })));
  await grace("Message.set", [e1, { text: "The wedging table is fixed", edited: Date.now() }]);
  out.push("   edited: \"wobbles\" " + (await find(ada, ws, { words: ["wobbles"] })).messages + ", \"fixed\" " + (await find(ada, ws, { words: ["fixed"] })).messages);
  await grace("Message.set", [e1, { deleted: true, text: "", files: [] }]);
  out.push("   deleted: \"wedging\" " + (await find(ada, ws, { words: ["wedging"] })).messages);
  out.push("   a start of a word finds it (\"sched\"): " + (await find(ada, ws, { words: ["sched"] })).messages + "; two letters do not (\"ki\"): " + (await find(ada, ws, { words: ["ki"] })).messages + "; marks only: " + sum(await find(ada, ws, { words: ["***"] })) + "; a quote in a word does no harm: " + sum(await find(ada, ws, { words: ['kiln"*) OR ("'] })));

  // ---- 3. Modifiers.
  const t0 = Date.now();
  const root = await say(grace, random, "Glaze test tiles are out of the kiln, come and look");
  await say(ada, random, "On my way", { parent: root, inChannel: false });
  await ada("Reaction.add", [{ workspace: ws, channel: random, message: root, emoji: "🔥" }]);
  const day = 86400000;
  out.push("3. from:@grace.hopper kiln: " + snips(await find(ada, ws, { words: ["kiln"], from: ["grace.hopper"] }, "messages", "newest")));
  out.push("   in:#random kiln, newest first: " + snips(await find(ada, ws, { words: ["kiln"], inChannels: ["random"] }, "messages", "newest")));
  out.push("   has:link " + snips(await find(ada, ws, { has: ["link"] })) + "; has:reaction " + (await find(ada, ws, { has: ["reaction"] })).messages + "; has:pin " + (await find(ada, ws, { has: ["pin"] })).messages + "; has:file " + (await find(ada, ws, { has: ["file"] })).messages);
  out.push("   is:thread " + (await find(ada, ws, { is: ["thread"] })).messages + " (the first message and its reply); is:dm kiln " + (await find(ada, ws, { words: ["kiln"], is: ["dm"] })).messages + "; is:saved " + (await find(ada, ws, { is: ["saved"] })).messages);
  out.push("   after today's start " + ((await find(ada, ws, { words: ["kiln"], after: t0 - day })).messages) + ", before it " + ((await find(ada, ws, { words: ["kiln"], before: t0 - day })).messages) + ", since this step began " + ((await find(ada, ws, { words: ["kiln"], after: t0 })).messages));
  out.push("   a phrase \"out of the kiln\": " + (await find(ada, ws, { phrases: ["out of the kiln"] })).messages + "; \"kiln of the out\": " + (await find(ada, ws, { phrases: ["kiln of the out"] })).messages + "; kiln -glaze -shelf: " + (await find(ada, ws, { words: ["kiln"], minus: ["glaze", "shelf"] })).messages);
  out.push("   a wrong name is said kindly: " + sum(await find(ada, ws, { from: ["nobody"] })) + " " + sum(await find(ada, ws, { has: ["hat"] })));
  for (let i = 1; i <= 23; i++) await say(ivan, general, "Crate " + i + " of porcelain is unpacked");
  const p1 = await find(ada, ws, { words: ["porcelain"] }, "messages", "newest", 1), p2 = await find(ada, ws, { words: ["porcelain"] }, "messages", "newest", 2);
  out.push("   23 alike, in pages: " + p1.messages + " in all; page 1 has " + p1.hits.length + " from \"" + lit(p1.hits[0].snippet) + "\"; page 2 has " + p2.hits.length + " to \"" + lit(p2.hits.at(-1).snippet) + "\"");

  // ---- 4. Who is told, and why: one decision, a table of cases.
  const inbox = async (who) => (await who("notify.inbox", [])).length;
  const pref = async (who, changes) => { const had = (await who("NotifyPref.find", [{ workspace: ws }]))[0]; return had ? who("NotifyPref.set", [had.id, changes]) : who("NotifyPref.add", [{ workspace: ws, ...changes }]); };
  const place = async (who, channel, changes) => { const had = (await who("Place.find", [{ channel }]))[0]; return had ? who("Place.set", [had.id, changes]) : who("Place.add", [{ workspace: ws, channel, ...changes }]); };
  const told = async (label, who, send) => {
    const before = await inbox(who);
    const id = await send();
    const v = await who("explainNotify", [id]);
    const box = await who("notify.inbox", []);
    out.push("   " + label + ": " + (v.why || "nothing to tell") + (v.held ? ", held (" + v.held + ")" : "") + (v.word ? " [" + v.word + "]" : "") + "; desk " + (v.desk ? "yes" : "no") + ", phone " + (v.phone ? "yes" : "no") + "; inbox +" + (box.length - before) + (box.length > before ? " \"" + box[0].title + ": " + box[0].body + "\"" : ""));
    return id;
  };
  out.push("4. Grace's preferences as they come (mentions and DMs), Ada writing:");
  await told("a plain message in #general", grace, () => say(ada, general, "Clay delivery on Tuesday"));
  await told("naming her", grace, () => say(ada, general, "@grace.hopper can you sign for it?"));
  await told("@channel", grace, () => say(ada, general, "@channel studio closes early"));
  await told("@here while she is not here", grace, () => say(ada, general, "@here anyone near the door?"));
  await grace("Presence.add", [{ workspace: ws }]);
  await told("@here once she is", grace, () => say(ada, general, "@here anyone near the door now?"));
  await told("a DM", grace, () => say(ada, dm, "Did the kiln log get filled in?"));
  await told("her own message", grace, () => say(grace, general, "I will sign for it"));
  await pref(grace, { level: "all" });
  await told("level all, a plain message", grace, () => say(ada, general, "Wheel 3 is free"));
  await pref(grace, { level: "nothing" });
  await told("level nothing, naming her", grace, () => say(ada, general, "@grace.hopper lunch?"));
  await told("level nothing, a DM", grace, () => say(ada, dm, "Lunch?"));
  await place(grace, general, { notify: "mentions" });
  await told("level nothing but #general set to mentions, naming her", grace, () => say(ada, general, "@grace.hopper really, lunch?"));
  await told("…and a plain message there", grace, () => say(ada, general, "Soup today"));
  await pref(grace, { level: "all" }); await place(grace, general, { notify: "nothing" });
  await told("level all but #general set to nothing, naming her", grace, () => say(ada, general, "@grace.hopper soup is going"));
  await place(grace, general, { notify: "default", muted: true });
  await told("#general muted, naming her", grace, () => say(ada, general, "@grace.hopper last call"));
  await place(grace, general, { muted: false }); await pref(grace, { level: "mentions", keywords: ["Raku", "bone dry"] });
  await told("a keyword, any case", grace, () => say(ada, general, "The RAKU firing is on Friday."));
  await told("a keyword inside a longer word", grace, () => say(ada, general, "Rakuware sells well"));
  await told("a keyword of two words", grace, () => say(ada, general, "Wait until it is bone dry, then trim"));
  const thread = await say(ada, general, "Who can open on Saturday?");
  await told("a reply in a thread she does not follow", grace, () => say(ada, general, "Still looking", { parent: thread, inChannel: false }));
  await say(grace, general, "I can", { parent: thread, inChannel: false });
  await told("a reply in a thread she wrote in", grace, () => say(ada, general, "Thank you, 9 o'clock", { parent: thread, inChannel: false }));
  await pref(grace, { threads: false });
  await told("…with thread replies off", grace, () => say(ada, general, "Bring the key", { parent: thread, inChannel: false }));
  await pref(grace, { threads: true, snoozeUntil: Date.now() + 30 * 60000 });
  await told("snoozed for half an hour, naming her", grace, () => say(ada, general, "@grace.hopper are you there?"));
  await pref(grace, { snoozeUntil: Date.now() - 1000 });
  await told("the snooze is over", grace, () => say(ada, general, "@grace.hopper and now?"));
  const minute = Math.floor(Date.now() / 60000) % 1440, wrap = (n) => ((n % 1440) + 1440) % 1440;
  // (The window is measured where her profile says she is: activity.mote `minuteIn`.)
  const zone = async (who, id, name) => { const row = (await who("Profile.find", [{ workspace: ws, user: id }]))[0]; return who("Profile.set", [row.id, { zone: name }]); };
  await zone(grace, graceId, "UTC");
  await pref(grace, { dnd: true, dndFrom: wrap(minute - 30), dndTo: wrap(minute + 30) });
  await told("do not disturb, the hour around now", grace, () => say(ada, general, "@grace.hopper quietly"));
  await zone(grace, graceId, "Pacific/Port_Moresby");
  await told("the same window by a clock ten hours ahead", grace, () => say(ada, general, "@grace.hopper where you are it is another time"));
  await pref(grace, { dndFrom: wrap(minute + 600 - 30), dndTo: wrap(minute + 600 + 30) });
  await told("…moved to the hour around now there", grace, () => say(ada, general, "@grace.hopper sleep well"));
  await pref(grace, { dnd: false, phone: "nothing" });
  await told("a phone set to nothing, naming her", grace, () => say(ada, general, "@grace.hopper desk only"));
  await pref(grace, { level: "nothing", phone: "all" });
  await told("a desk set to nothing and a phone to all, a plain message", grace, () => say(ada, general, "Phone only"));
  await pref(grace, { level: "mentions", phone: "same", preview: false });
  await told("no preview, naming her", grace, () => say(ada, general, "@grace.hopper the safe's code is 4411"));
  await pref(grace, { preview: true, keywords: [] });
  out.push("   someone else's message, asked about by Zed: " + (await zed("explainNotify", [m1])).e + "; the private one by Grace: " + (await grace("explainNotify", [secret])).e + "; Grace changing Ada's preferences: " + ((await grace("NotifyPref.find", [{ workspace: ws, user: adaId }])).length) + " of hers seen");

  // ---- 5. The search field and the view, as Ada.
  const slug = (await q(`location.hash`)).split("/")[1];
  await calm();
  const offers = () => all('.suggest', "e=>e.dataset.kind+':'+(e.dataset.label??e.innerText.replace(/\\s+/g,' ').trim())");
  const results = async (words) => { await wait(`document.querySelector('#search-results')?.dataset.for == ${JSON.stringify(words)}`); await page.sleep(120); };
  const ask = async (words) => { await fill('#search', words); await page.key("Enter"); await results(words); };
  const tabs = () => all('.search-tab', "e=>e.innerText.replace(/\\s+/g,' ').trim()");
  const hits = () => all('.hit', "e=>e.querySelector('.hit-who').innerText+' in '+e.querySelector('.hit-where').innerText+(e.querySelector('.hit-thread')?' (thread)':'')+': '+[...e.querySelector('.hit-text').querySelectorAll('span,mark')].filter(x=>x.children.length==0).map(x=>x.tagName=='MARK'?'['+x.innerText+']':x.innerText).join('')");
  await click('#search'); await page.type("fr");
  out.push("5. the top bar's field, \"fr\": " + await offers());
  await fill('#search', 'kiln from:@gr'); await page.sleep(120);
  out.push("   \"kiln from:@gr\": " + await offers());
  await page.key("Tab"); await page.sleep(120);
  out.push("   Tab completes it: \"" + await q(`document.querySelector('#search').value`) + "\"; then \"has:\": " + ((await fill('#search', 'kiln has:')) ?? await offers()) + "; \"in:#pl\": " + ((await fill('#search', 'in:#pl')) ?? await offers()));
  await fill('#search', 'gla'); await page.sleep(120);
  out.push("   \"gla\" (a channel's name): " + await offers());
  await ask('kiln from:@grace.hopper');
  out.push("   Enter: at " + await q(`location.hash`) + "; " + await tabs() + "; chips: " + await all('.chip'));
  out.push("   " + await hits());
  await click('.sort[data-value=newest]'); await wait(`document.querySelector('.hit .hit-text')?.innerText.startsWith('Glaze')`);
  out.push("   newest first: " + (await hits()).split(" | ").map((h) => h.split(": ")[1].slice(0, 28)).join(" | "));
  await click('.chip-drop'); await results('kiln');
  out.push("   the chip taken off: \"" + await q(`document.querySelector('#search').value`) + "\", " + await tabs());
  await ask('in:#plans budget');
  out.push("   in:#plans budget (she is in it): " + await hits());
  await ask('grace'); await click('.search-tab[data-tab=people]');
  out.push("   \"grace\", People: " + await all('.hit-person', "e=>e.innerText.replace(/\\s+/g,' ').trim()") + "; lit: " + await all('.hit-person .lit'));
  await ask('glaze'); await click('.search-tab[data-tab=channels]'); await page.sleep(200);
  out.push("   \"glaze\", Channels: " + await all('.hit-channel', "e=>e.innerText.replace(/\\s+/g,' ').trim()") + "; Files: " + ((await click('.search-tab[data-tab=files]')) ?? await txt('#search-empty')));
  await click('.search-tab[data-tab=messages]'); await ask('porcelain');
  out.push("   \"porcelain\": " + await q(`document.querySelectorAll('.hit').length`) + " shown, " + await txt('#search-pages'));
  await press(`document.querySelector('#search-pages [title=Next]')`); await wait(`document.querySelectorAll('.hit').length == 3`);
  out.push("   the next page: " + await q(`document.querySelectorAll('.hit').length`) + " shown, " + await txt('#search-pages'));
  await fill('#search', 'kiln has:hat before:soon in:'); await page.key("Enter"); await wait(`!!document.querySelector('#search-errors')`);
  out.push("   a search that cannot be read: " + await txt('#search-errors'));
  await ask('kiln in:#nowhere');
  out.push("   one the back end cannot place: " + await txt('#search-told'));
  await ask('"out of the kiln"');
  out.push("   a phrase: " + await hits());
  await click('.hit'); await wait(`location.hash.includes('/m/') && !!document.querySelector('#to-latest')`);
  const pressedAt = (await q(`location.hash`)).replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "ID");
  // (Brought to a message, the conversation is not read until its end is reached: messages.mote.)
  await click('#to-latest');
  await until(async () => (await ada("unread", [ws, adaId])).find((u) => u.channel == random).n == 0);
  out.push("   pressed: at " + pressedAt + ", in #" + await txt('#room'));
  await ask('"on my way"'); await click('.hit'); await wait(`!!document.querySelector('#thread')`);
  out.push("   a reply, pressed: at " + (await q(`location.hash`)).replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "ID") + ", the thread is open: " + await has('#thread'));
  await fill('#search', ''); await page.key("Enter"); await wait(`!!document.querySelector('#search-start')`);
  out.push("   an empty search: recent ones are " + await all('.recent', "e=>e.dataset.words") + "; modifiers offered: " + await q(`document.querySelectorAll('.modifier').length`));
  await press(`document.querySelector('.recent[data-words="porcelain"] .recent-go')`); await results('porcelain');
  out.push("   a recent one pressed: " + await tabs());
  await fill('#search', ''); await page.key("Enter"); await wait(`!!document.querySelector('#search-start')`);
  await press(`document.querySelector('.recent[data-words="glaze"] .recent-drop')`); await page.sleep(150);
  out.push("   one forgotten: " + await all('.recent', "e=>e.dataset.words") + "; all: " + ((await click('#recent-clear')) ?? await q(`document.querySelectorAll('.recent').length`)));
  await click('.modifier[data-mod="from:"]'); await page.sleep(120);
  out.push("   a modifier pressed: the field holds \"" + await q(`document.querySelector('#search').value`) + "\" and offers " + (await offers()).split(" | ").slice(0, 3).join(" | "));

  // ---- 6. Activity. Others name Ada, react to her, reply in her thread, add her to a channel.
  await q(`location.hash = '#/${slug}/activity'`); await wait(`!!document.querySelector('#act-list')`); await page.sleep(300);
  const acts = () => all('.act', "e=>(e.dataset.unread=='yes'?'• ':'')+e.querySelector('.act-who').innerText+' '+e.querySelector('.act-says').innerText+(e.querySelector('.act-text')?': '+e.querySelector('.act-text').innerText.replace(/\\s+/g,' ').slice(0,40):'')");
  const pills = (sel) => all(sel + ' .pill-tab', "e=>e.dataset.tab+(e.dataset.n!='0'?' '+e.dataset.n:'')");
  out.push("6. Activity before anyone names her: " + await acts());
  await say(grace, random, "@ada.lovelace the tiles came out well, come and see");
  await wait(`document.querySelectorAll('[role=region][aria-label=Notifications] [role=status]').length == 1`);
  const note = await all('[role=region][aria-label=Notifications] [role=status]', "e=>e.innerText.replace(/\\s+/g,' ').trim()"), leaveAsk = await txt('#leave-ask');
  await grace("Reaction.add", [{ workspace: ws, channel: general, message: m1, emoji: "👍" }]);
  await say(grace, general, "I have the Saturday key", { parent: thread, inChannel: false });
  const watch = (await grace("Channel.add", [{ workspace: ws, name: "kiln-watch" }])).id;
  await grace("ChannelMember.add", [{ workspace: ws, channel: watch, user: adaId }]);
  await ada("ChannelMember.add", [{ workspace: ws, channel: plans, user: graceId }]);
  await say(ada, plans, "@grace.hopper the budget is yours to keep now");
  await wait(`document.querySelectorAll('.act[data-unread=yes]').length >= 4`); await page.sleep(300);
  out.push("   then: " + await acts());
  out.push("   tabs: " + await pills('#act-tabs') + "; when she was named a note came: " + note + "; and Activity asks: " + leaveAsk);
  out.push("   (the first time anything came for her, Grace's DM at the start: " + firstNotes + "; a sound was made: " + firstTone + ")");
  await click('#leave-no');
  out.push("   \"Not now\": asked again? " + await has('#leave-ask'));
  await click('.pill-tab[data-tab=mentions]'); await page.sleep(150);
  out.push("   Mentions: " + await acts());
  await click('.act[data-kind=mention] .act-mark'); await wait(`document.querySelector('.act[data-kind=mention]').dataset.unread == 'no'`);
  out.push("   marked read: " + await acts() + "; tabs: " + await pills('#act-tabs'));
  await click('.pill-tab[data-tab=all]'); await click('#act-unread-only input'); await page.sleep(200);
  out.push("   unread only: " + await q(`document.querySelectorAll('.act').length`) + " of " + ((await click('#act-unread-only input')) ?? await q(`document.querySelectorAll('.act').length`)));
  const ga = await grace("activity", [ws, graceId, 50]);
  out.push("   Grace's own feed (through the back end): " + ga.map((a) => a.kind + (a.unread ? "•" : "") + (a.text ? " \"" + a.text.slice(0, 24) + "\"" : "")).slice(0, 4).join(", ") + " … " + ga.length + " in all");
  out.push("   hostile: Zed asks for Ada's feed: " + (await zed("activity", [ws, adaId, 50])).length + "; for his own in her workspace: " + (await zed("activity", [ws, zedId, 50])).length + "; Grace asks for Ada's: " + (await grace("activity", [ws, adaId, 50])).length + "; Zed marks hers read: " + await zed("activitySeen", [ws]));
  const row2 = (await ada("ChannelMember.find", [{ channel: plans, user: graceId }]))[0];
  await ada("ChannelMember.del", [row2.id]);
  out.push("   Grace, named in #plans and then taken out of it: her feed quotes the budget " + (await grace("activity", [ws, graceId, 50])).filter((a) => a.text.includes("budget")).length + " times; her Mention rows there: " + (await grace("Mention.find", [{ channel: plans }])).length + " (the row is hers, the words are not)");
  await click('.act[data-kind=thread] .act-open'); await wait(`!!document.querySelector('#thread')`);
  out.push("   a thread's line pressed: at " + (await q(`location.hash`)).replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, "ID"));
  await q(`location.hash = '#/${slug}/activity'`); await wait(`!!document.querySelector('#act-all-read')`); await page.sleep(1500);
  await click('#act-all-read'); await wait(`document.querySelectorAll('.act[data-unread=yes]').length == 0`);
  out.push("   mark all read: unread " + await q(`document.querySelectorAll('.act[data-unread=yes]').length`) + " of " + await q(`document.querySelectorAll('.act').length`) + "; tabs: " + await pills('#act-tabs'));

  // ---- 7. Unreads: a conversation at a time, stepped through by keys.
  await say(grace, random, "Kiln 2 is cooling"); await say(grace, random, "Do not open it before four");
  await say(ivan, general, "Is the slab roller booked?");
  await say(grace, dm, "Lunch at one?");
  await q(`location.hash = '#/${slug}/unreads'`); await wait(`document.querySelectorAll('.unread-group').length >= 3`); await page.sleep(400);
  const groups = () => all('.unread-group', "e=>(e.dataset.on=='yes'?'> ':'')+e.dataset.name+' ('+e.dataset.n+'): '+[...e.querySelectorAll('.msg-text')].map(t=>t.innerText.replace(/\\s+/g,' ').trim().slice(0,22)).join(' / ')");
  out.push("7. Unreads: " + await groups());
  await page.type("j"); await page.sleep(150);
  out.push("   j: " + (await groups()).split(" | ").map((g) => g.split(":")[0]).join(" | "));
  await page.type("m"); await wait(`document.querySelectorAll('.unread-group').length == 2`); await page.sleep(200);
  out.push("   m marks it read: " + (await groups()).split(" | ").map((g) => g.split(":")[0]).join(" | "));
  await click('.unread-group .unread-read'); await wait(`document.querySelectorAll('.unread-group').length == 1`);
  out.push("   \"Mark as read\" on the first: " + (await groups()).split(" | ").map((g) => g.split(":")[0]).join(" | "));
  await click('#unreads-all-read'); await wait(`!!document.querySelector('#unreads-empty')`);
  out.push("   mark all as read: " + await txt('#unreads-empty'));

  // ---- 8. Drafts and sent.
  await q(`location.hash = '#/${slug}/c/random'`); await wait(`document.querySelector('#room')?.innerText.trim()=='random' && document.querySelector('#stream')?.dataset.for != ''`);
  await click('#composer .draft'); await page.type("Half a thought about glaze"); await page.sleep(1100);
  await q(`location.hash = '#/${slug}/drafts'`); await wait(`!!document.querySelector('.draft-line')`);
  out.push("8. Drafts: " + await all('.draft-line', "e=>e.querySelector('.draft-where').innerText+': '+e.querySelector('.draft-text').innerText") + "; tabs: " + await all('#drafts-tabs .pill-tab'));
  await click('.pill-tab[data-tab=sent]'); await wait(`!!document.querySelector('.sent-line')`);
  out.push("   Sent: " + await q(`document.querySelectorAll('.sent-line').length`) + " of hers, the newest: " + await q(`(e=>e.querySelector('.sent-where').innerText+': '+e.querySelector('.sent-text').innerText)(document.querySelector('.sent-line'))`));
  await click('.pill-tab[data-tab=scheduled]');
  out.push("   Scheduled (another part's to fill): " + await txt('#scheduled-empty'));
  await click('.pill-tab[data-tab=drafts]'); await click('.draft-open'); await wait(`document.querySelector('#room')?.innerText.trim()=='random'`); await page.sleep(300);
  out.push("   the draft pressed: in #" + await txt('#room') + ", the composer holds \"" + await q(`document.querySelector('#composer .draft').value`) + "\"");
  await q(`location.hash = '#/${slug}/drafts'`); await wait(`!!document.querySelector('.draft-line')`);
  await click('.draft-drop'); await wait(`!!document.querySelector('#drafts-empty')`);
  out.push("   deleted: " + await txt('#drafts-empty'));

  // ---- 9. Preferences, through the page; the back end has them.
  const mine = async () => (await ada("NotifyPref.find", [{ workspace: ws }]))[0];
  await q(`location.hash = '#/${slug}/activity/settings'`); await wait(`!!document.querySelector('#notify-prefs')`);
  out.push("9. settings as they come: tell me about \"" + await q(`document.querySelector('.choice[data-name="Tell me about"]').dataset.value`) + "\", on a phone \"" + await q(`document.querySelector('.choice[data-name="On a phone"]').dataset.value`) + "\"; a row kept: " + ((await mine()) ? "yes" : "none yet"));
  await press(`document.querySelector('.choice[data-name="Tell me about"] .choice-line[data-value=all]')`); await wait(`document.querySelector('.choice[data-name="Tell me about"]').dataset.value == 'all'`);
  await press(`document.querySelector('.choice[data-name="On a phone"] .choice-line[data-value=mentions]')`); await wait(`document.querySelector('.choice[data-name="On a phone"]').dataset.value == 'mentions'`);
  await click('#pref-threads'); await page.sleep(200);
  await fill('#keyword-new', 'Kiln, cone 10 , kiln'); await click('#keyword-add'); await wait(`document.querySelectorAll('.keyword').length == 2`);
  let p = await mine();
  out.push("   chosen: level " + p.level + ", phone " + p.phone + ", threads " + p.threads + ", keywords " + JSON.stringify(p.keywords) + "; her profile says where she is (this device's zone, put there by her page): " + ((await ada("Profile.find", [{ workspace: ws, user: adaId }]))[0].zone == Intl.DateTimeFormat().resolvedOptions().timeZone));
  await press(`document.querySelector('.keyword[data-word="cone 10"] .keyword-drop')`); await wait(`document.querySelectorAll('.keyword').length == 1`);
  await press(`document.querySelector('.snooze-for[data-min="30"]')`); await wait(`!!document.querySelector('#snoozed')`);
  p = await mine();
  out.push("   a keyword taken off: " + JSON.stringify((await mine()).keywords) + "; paused for 30 minutes: until " + Math.round((p.snoozeUntil - Date.now()) / 60000) + " minutes from now, the page says \"" + (await txt('#snoozed')).replace(/\d+:\d+( [AP]M)?/, "TIME") + "\"");
  await told("   Grace names her meanwhile", ada, () => say(grace, general, "@ada.lovelace are you about?"));
  await click('#snooze-end'); await wait(`!document.querySelector('#snoozed')`);
  await press(`document.querySelector('.snooze-for[data-min="0"]')`); await wait(`!!document.querySelector('#snoozed')`);
  p = await mine();
  out.push("   resumed, then until tomorrow: " + (p.snoozeUntil > Date.now() && p.snoozeUntil - Date.now() <= 32 * 3600000 && new Date(p.snoozeUntil).getHours() == 8 ? "eight in the morning by her clock" : "?? " + new Date(p.snoozeUntil)) + "; \"" + (await txt('#snoozed')).replace(/\d+:\d+( [AP]M)?/, "TIME") + "\"");
  await click('#snooze-end'); await wait(`!document.querySelector('#snoozed')`);
  await click('#pref-dnd'); await wait(`!!document.querySelector('#dnd-window')`);
  const now = new Date(), hm = (d) => String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
  const setTime = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.value=${JSON.stringify(v)};e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`); await page.sleep(250); };
  await setTime('#dnd-from', hm(new Date(now - 20 * 60000))); await setTime('#dnd-to', hm(new Date(+now + 40 * 60000)));
  await wait(`!!document.querySelector('#dnd-now')`);
  p = await mine();
  out.push("   do not disturb around now, by the page's clock: on " + p.dnd + ", an hour long " + (((p.dndTo - p.dndFrom + 1440) % 1440) == 60) + ", \"" + await txt('#dnd-now') + "\"");
  await told("   Grace names her in that hour", ada, () => say(grace, general, "@ada.lovelace quietly then"));
  await click('#pref-dnd'); await click('#pref-preview'); await page.sleep(250);
  await press(`document.querySelector('.sound[data-value=chime]')`); await wait(`document.querySelector('#pref-sound').dataset.value == 'chime'`);
  p = await mine();
  out.push("   dnd " + p.dnd + ", preview " + p.preview + ", sound " + p.sound + "; it is played, and what is played is sound: " + await q(`fetch(document.querySelector('.ping-tone').src).then(r=>r.arrayBuffer()).then(b=>new AudioContext().decodeAudioData(b)).then(a=>a.duration.toFixed(2)+' s, '+a.numberOfChannels+' channel, as loud as '+Math.max(...a.getChannelData(0).map(Math.abs)).toFixed(1)+' of 1').catch(e=>'not sound: '+e.message)`));
  await click('#leave-ask-here'); await page.sleep(600);
  out.push("   desktop notifications asked for (a headless browser has none to give): " + await q(`document.querySelector('#leave-ask-here').parentElement.innerText.replace(/\\s+/g,' ').trim()`));
  // A conversation's own answer, on its About tab.
  await q(`location.hash = '#/${slug}/c/general'`); await wait(`document.querySelector('#room')?.innerText.trim()=='general'`);
  await click('#details-open'); await wait(`!!document.querySelector('#channel-notify')`);
  await press(`document.querySelector('#channel-notify .choice-line[data-value=nothing]')`); await wait(`document.querySelector('#channel-notify').dataset.level == 'nothing'`);
  out.push("   #general's About tab, \"Nothing\": Place.notify is " + (await ada("Place.find", [{ channel: general }]))[0].notify);
  await told("   Grace names her there", ada, () => say(grace, general, "@ada.lovelace anything?"));
  await click('#channel-notify-all'); await wait(`!!document.querySelector('.place-override')`);
  out.push("   the settings list it: " + await all('.place-override', "e=>e.innerText.replace(/\\s+/g,' ').trim()"));
  await click('.place-reset'); await wait(`!document.querySelector('.place-override')`);
  await told("   reset, Grace names her again (preview off)", ada, () => say(grace, general, "@ada.lovelace and now?"));

  // ---- 10. The demo: an Activity that is alive.
  await q(`location.hash = '#/'`); await wait(`!!document.querySelector('#lobby')`);
  await press(`[...document.querySelectorAll('button')].find(b=>/demo/i.test(b.innerText))`);
  await wait(`!!document.querySelector('#stream') && document.querySelector('#stream').dataset.for != '' && document.querySelector('#slick').dataset.space != ${JSON.stringify(slug)}`, 400);
  const demo = (await q(`location.hash`)).split("/")[1];
  const dws = (await ada("Workspace.find", [{ slug: demo }]))[0].id;
  // (Its activity is seeded by the one call that made it, seed.mote: there is no call of its own for that any more.)
  out.push("10. a demo of her own, its activity seeded with it (" + (await ada("NotifyPref.find", [{ workspace: dws }])).length + " row of her preferences there)");
  await q(`location.hash = '#/${demo}/activity'`); await wait(`document.querySelectorAll('.act').length == 22`); await page.sleep(300);
  const kinds = await q(`[...document.querySelectorAll('.act')].reduce((o,e)=>{o[e.dataset.kind]=(o[e.dataset.kind]??0)+1;return o},{})`);
  out.push("    Activity there: " + Object.keys(kinds).sort().map((k) => k + " " + kinds[k]).join(", ") + "; tabs: " + await pills('#act-tabs'));
  out.push("    its keywords found in search: " + ((await ask('stocktake')) ?? await tabs()));

  // ---- 11. Files, found by their names, by those who may read them and nobody else.
  await ask('price');
  await press(`[...document.querySelectorAll('.search-tab')].find(b=>/Files/.test(b.innerText))`); await wait(`!!document.querySelector('.hit-file')`);
  out.push("11. in the demo, \"price\": " + await tabs() + "; the Files tab: " + (await all('.hit-file')).replace(/ · [^·|]*$/, " · WHEN"));
  const sheet = new TextEncoder().encode("cone,hours\n10,14\n");
  const kept = [await ada.file(ws, plans, "firing-ledger.csv", sheet, ""), await ada.file(ws, glaze, "glaze-ledger.csv", sheet, "what each glaze took"), await grace.file(ws, random, "shelf-ledger.csv", sheet, ""), await ada.file(ws, random, "unsent-ledger.csv", sheet)];
  const ledgers = async (who, where = ws) => { const f = await find(who, where, { words: ["ledger"] }, "files"); return f.e !== undefined || f.error ? sum(f) : f.files + (f.files ? " (" + f.fileHits.map((h) => h.name.replace("-ledger.csv", "")).sort().join(", ") + ")" : ""); };
  out.push("    four sheets named …-ledger.csv: firing in #plans (private, Ada's), glaze in #glaze (public, only Ada in it), shelf in #random, and one of Ada's kept for #random but in no message yet: " + kept.map((k) => k.e ?? "kept").join(", "));
  out.push("    \"ledger\" in Files: Ada " + await ledgers(ada) + "; Grace (a member, not in #plans) " + await ledgers(grace) + "; Ivan (a member, in #general only) " + await ledgers(ivan) + "; Hedy (a guest, in #random only) " + await ledgers(hedy) + "; Zed " + await ledgers(zed) + "; nobody signed in: " + await ledgers(person()));
  const seat = await ada("ChannelMember.one", [{ channel: random, user: hedyId }]);
  out.push("    Hedy taken out of #random: " + (await ada("ChannelMember.del", [seat.id])) + " row, and she finds " + await ledgers(hedy) + "; has:file, by Grace: " + (await find(grace, ws, { has: ["file"] })).messages + " messages");
};
