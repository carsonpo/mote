// Models kept on the back end (tests/models_server/app.mote), against its own
// Bun server. Ada is signed in through the page; Bo is a second person and
// "nobody" a third who never signs in, both asking the back end directly (as
// any program could). What each may do is the models' rules; what none of them
// can find out, by any road, is whether a row they may not read is there.
export default async (page) => {
  const out = [];
  const base = "http://localhost:5710";
  const q = (js) => page.eval(js);
  const wait = async (js, n = 100) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); return q(js); };
  const txt = (id) => q(`document.querySelector('#${id}').textContent`);
  const press = async (id, until) => { await q(`document.querySelector('#${id}').click()`); if (until) await wait(until, 80); else await page.sleep(150); };
  // Ids are made anew each run: what is printed names them.
  const known = new Map();
  const name = (text) => { let t = String(text); for (const [id, label] of known) t = t.split(id).join(`<${label}>`); return t.replace(/"at":\d+/g, '"at":<time>'); };
  const cookies = {};
  // One call, as someone: Ada's go from her page (its cookie goes along), the others' from here.
  const call = async (as, fn, args) => {
    const body = JSON.stringify(args);
    if (as == "ada") return q(`fetch('/rpc/${fn}',{method:'POST',body:${JSON.stringify(body)}}).then(async r=>[r.status, await r.json()])`);
    const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body, headers: cookies[as] ? { cookie: cookies[as] } : {} });
    const set = r.headers.get("set-cookie");
    if (set) cookies[as] = set.split(";")[0];
    return [r.status, await r.json()];
  };
  const said = ([status, answer]) => name(status == 200 ? JSON.stringify(answer.v) : `${status} ${answer.e}`);
  const ask = async (as, fn, args) => said(await call(as, fn, args));
  const value = async (as, fn, args) => (await call(as, fn, args))[1].v;
  const say = (what, got) => out.push(`${what}: ${got}`);

  // ---- Closed by default, and nobody signed in.
  say("nobody adds a room (the rule is `add if me != none`)", await ask("nobody", "Room.add", [{ name: "nowhere" }]));
  say("a model with no rules, asked from outside", await ask("nobody", "Audit.find", [{}]));
  say("an operation with no rule (Seat has no `change`)", await ask("nobody", "Seat.setAll", [{}, {}]));
  say("Member.add with nobody signed in (its key is `= me`)", await ask("nobody", "Member.add", [{ name: "ghost" }]));

  // ---- Ada, through the page: `= me`, the page's own check, live lists.
  await press("ada", `document.querySelector('#who').textContent != 'signed in: nobody'`);
  const ada = (await value("ada", "auth.me", [])).id;
  known.set(ada, "ada");
  say("Ada signs up in the page and adds her Member row; its key is who she is", await ask("ada", "Member.get", [ada]));
  await press("den", `document.querySelector('#rooms').textContent.includes('den')`);
  await press("vault", `document.querySelector('#rooms').textContent.includes('vault')`);
  const [den, vault] = await value("ada", "Room.find", [{}, { order: "name" }]);
  known.set(den.id, "den"); known.set(vault.id, "vault");
  say("she makes two rooms; the page's live list shows them", await txt("rooms"));
  say("each room's owner was filled in by the back end", `${name(den.owner)}, ${name(vault.owner)}`);
  say("she tries to give the owner herself", await ask("ada", "Room.add", [{ name: "mine", owner: "someone-else" }]));
  const calls = () => q(`performance.getEntriesByType('resource').filter(e => e.name.endsWith('/rpc/Message.add')).length`);
  const sent = await calls();
  await press("say", `document.querySelector('#saywhy').textContent != ''`);
  say("an empty message from the page: the model's check says so before anything is sent", `${await txt("saywhy")} (calls made: ${(await calls()) - sent})`);
  const type = async (text) => { await q(`(() => { const i = document.querySelector('#draft'); i.value = ${JSON.stringify(text)}; i.dispatchEvent(new Event('input', {bubbles: true})); })()`); };
  await type("  hello  ");
  await press("say", `document.querySelector('#msgs').textContent.includes('hello')`);
  say("a message said in the vault (a hook trimmed it; `with` gave the name)", await txt("msgs"));
  await type("boom");
  await press("say", `document.querySelector('#saywhy').textContent.includes('hook')`);
  say("a hook that fails refuses the row", await txt("saywhy"));
  await press("edit", `document.querySelector('#msgs').textContent.includes('edited')`);
  say("she changes her message", await txt("msgs"));
  const [hello] = await value("ada", "Message.find", [{ room: vault.id }]);
  known.set(hello.id, "hello");
  say("`change if from == me then state in [...]`: a state the rule's second test refuses", await ask("ada", "Message.set", [hello.id, { state: "pinned" }]));
  say("the back end's check, when the page's is gone round", await ask("ada", "Message.add", [{ room: vault.id, text: "   " }]));

  // ---- What arrives is checked before anything runs; nothing given becomes SQL.
  say("a filter on a field that is not there", await ask("ada", "Message.find", [{ rooom: "x" }]));
  say("a filter value of the wrong type", await ask("ada", "Message.find", [{ room: 7 }]));
  say("a row with a field that is not there", await ask("ada", "Message.add", [{ room: vault.id, text: "x", extra: 1 }]));
  say("a filter whose value is SQL (it is a value: no row has that room)", await ask("ada", "Message.find", [{ room: "x' OR '1'='1" }]));
  say("a field name that is SQL", await ask("ada", "Message.find", [{ "room\" IS NOT NULL --": "x" }]));
  say("an order that is SQL", await ask("ada", "Message.find", [{}, { order: "at; DROP TABLE Message" }]));
  say("an order by a field that is not there", await ask("ada", "Message.find", [{}, { order: "when desc" }]));
  say("a comparison that is not one", await ask("ada", "Message.find", [{ at: { like: "%" } }]));
  say("a limit that is SQL", await ask("ada", "Message.find", [{}, { limit: "1; DROP TABLE Message" }]));
  say("`with` on a field that is not a reference", await ask("ada", "Message.find", [{}, { with: ["text"] }]));
  say("an option that is not there", await ask("ada", "Message.find", [{}, { where: "1=1" }]));
  say("and the table is still there", `${await value("ada", "Message.count", [{}])} message`);
  say("the comparison words, over the wire: at after 0", `${(await value("ada", "Message.find", [{ at: { after: 0 } }])).length} row; text startsWith "hel": ${(await value("ada", "Message.count", [{ text: { startsWith: "hel" } }]))}; state any of two: ${(await value("ada", "Message.count", [{ state: ["edited", "pinned"] }]))}; topic none: ${(await value("ada", "Room.count", [{ topic: null }]))} rooms`);

  // ---- Bo, a second person: the `read` rule is in every query.
  await call("bo", "auth.signUp", ["bo@rooms.test", "password of bo"]);
  const bo = (await value("bo", "auth.me", [])).id;
  known.set(bo, "bo");
  await call("bo", "Member.add", [{ name: "bo" }]);
  say("Bo reads the rooms: the open one only", (await value("bo", "Room.find", [{}])).map((r) => r.name).join(" "));
  say("nobody reads the rooms: the same", (await value("nobody", "Room.find", [{}])).map((r) => r.name).join(" "));
  say("Bo counts rooms, and asks whether the vault's name is there", `${await ask("bo", "Room.count", [{}])}, ${await ask("bo", "Room.has", [{ name: "vault" }])}`);
  say("Bo gets the vault by its key, and a key that never was", `${await ask("bo", "Room.get", [vault.id])}, ${await ask("bo", "Room.get", ["no-such-room"])}`);
  say("Bo reads the vault's messages: find, count, has, one, get", [await ask("bo", "Message.find", [{ room: vault.id }]), await ask("bo", "Message.count", [{ room: vault.id }]), await ask("bo", "Message.has", [{}]), await ask("bo", "Message.one", [{ text: "hello!" }]), await ask("bo", "Message.get", [hello.id])].join(", "));
  say("Bo pages past a row he may not read (`after` its key)", await ask("bo", "Message.find", [{}, { after: hello.id }]));
  say("Bo changes Ada's message, and one that never was", `${await ask("bo", "Message.set", [hello.id, { text: "mine now" }])} / ${await ask("bo", "Message.set", ["no-such-message", { text: "mine now" }])}`);
  say("Bo removes Ada's message, and one that never was", `${await ask("bo", "Message.del", [hello.id])} / ${await ask("bo", "Message.del", ["no-such-message"])}`);
  say("Bo removes every message he can name", await ask("bo", "Message.del", [{}]));
  say("Bo changes every message", await ask("bo", "Message.setAll", [{}, { text: "x" }]));
  say("Bo says something in the vault, and in a room that never was", `${await ask("bo", "Message.add", [{ room: vault.id, text: "let me in" }])} / ${await ask("bo", "Message.add", [{ room: "no-such-room", text: "let me in" }])}`);
  say("Bo takes a seat in the vault, and in a room that never was", `${await ask("bo", "Seat.add", [{ room: vault.id }])} / ${await ask("bo", "Seat.add", [{ room: "no-such-room" }])}`);
  say("Bo makes a room called den (he can read that one), called vault (he cannot), and called loft", `${await ask("bo", "Room.add", [{ name: "den" }])} / ${await ask("bo", "Room.add", [{ name: "vault" }])} / ${(await value("bo", "Room.add", [{ name: "loft", open: false }])).name}`);
  say("Bo follows `with` to an owner", JSON.stringify((await value("bo", "Room.find", [{ name: "den" }, { with: ["owner"] }])).map((r) => r.owner.name)));
  await call("ada", "Notice.add", [{ room: vault.id, words: "the vault is shut on Sundays" }]);
  const about = async (as) => JSON.stringify((await value(as, "Notice.find", [{}, { with: ["room"] }])).map((n) => `${n.words}: ${n.room ? "room " + n.room.name : "no room to be seen"}`));
  say("a notice anyone may read, about the vault, with its room followed: for Ada, for Bo, for nobody", `${await about("ada")} / ${await about("bo")} / ${await about("nobody")}`);
  say("Ada's vault, still as it was", `${await ask("ada", "Message.count", [{ room: vault.id }])} message, text ${JSON.stringify((await value("ada", "Message.get", [hello.id])).text)}`);

  // ---- Hidden fields.
  say("a Member as the page gets it (no `secret`)", await ask("bo", "Member.get", [ada]));
  say("a filter on the hidden field, and on a field that is not there", `${await ask("bo", "Member.find", [{ secret: "s3cret" }])} / ${await ask("bo", "Member.find", [{ sekret: "s3cret" }])}`);
  say("an order by the hidden field, and by a field that is not there", `${await ask("bo", "Member.find", [{}, { order: "secret" }])} / ${await ask("bo", "Member.find", [{}, { order: "sekret" }])}`);
  say("giving the hidden field", await ask("bo", "Member.set", [bo, { secret: "mine" }]));
  say("the back end's own code reads it", await ask("bo", "secretOf", [ada]));
  say("Bo changes his own Member row, and Ada's", `${(await value("bo", "Member.set", [bo, { name: "Bo" }])).name} / ${await ask("bo", "Member.set", [ada, { name: "Bo's" }])}`);

  // ---- The back end's own code, `T.as(me)`, `atomic`, the hooks' trail.
  say("a `server fn` counts the vault's messages for Bo: by itself, and with `.as(me)`", `${await ask("bo", "counted", [vault.id])}, ${await ask("bo", "countedAsMe", [vault.id])}`);
  say("`atomic` in a `server fn`, both rows good", await ask("ada", "two", [vault.id, "one", "two"]));
  say("`atomic`, the second row failing its check", await ask("ada", "two", [vault.id, "three", "  "]));
  say("…and neither was kept", `${await ask("ada", "Message.count", [{ room: vault.id }])} messages`);
  await press("unsay", `!document.querySelector('#msgs').textContent.includes('two')`);
  say("Ada removes her last message in the page", await txt("msgs"));
  // (The page shows the row gone before the back end has answered: what its hook wrote is waited for.)
  for (let i = 0; i < 40 && !(await ask("ada", "audit", [])).includes("unsaid"); i++) await page.sleep(50);
  say("what the hooks wrote down (none for the rows that were undone)", await ask("ada", "audit", []));

  // ---- `live` finds follow writes, by whoever makes them; and say nothing of rows a person may not read.
  await call("bo", "Seat.add", [{ room: den.id }]);
  const heard = async () => Number((await txt("mine")).match(/told (\d+)/)[1]);
  const mine = async () => (await txt("mine")).replace(/; told \d+ times/, "");
  let told = await heard();
  const after = async (what, doing) => {
    await doing();
    await page.sleep(400);
    const now = await heard();
    say(what, `${await mine()}; her page was told ${now - told} more time${now - told == 1 ? "" : "s"}`);
    told = now;
  };
  say("before", await mine());
  await after("Bo says something in the den, where Ada sits", () => call("bo", "Message.add", [{ room: den.id, text: "hi from bo" }]));
  const loft = (await value("bo", "Room.find", [{ name: "loft" }]))[0];
  known.set(loft.id, "loft");
  await call("bo", "Seat.add", [{ room: loft.id }]);
  await after("Bo says something in his loft, which Ada may not read", () => call("bo", "Message.add", [{ room: loft.id, text: "to myself" }]));
  say("Bo pages after Ada's message, which he may not read, and after a key that never was (his own row is not shown either way)", `${await ask("bo", "Message.find", [{ room: loft.id }, { after: hello.id }])} / ${await ask("bo", "Message.find", [{ room: loft.id }, { after: "no-such-message" }])}`);
  await after("Bo changes that message, then removes it", async () => {
    const [own] = await value("bo", "Message.find", [{ room: loft.id }]);
    await call("bo", "Message.set", [own.id, { text: "still to myself" }]);
    await call("bo", "Message.del", [own.id]);
  });
  await call("ada", "shout", [vault.id]);
  await wait(`document.querySelector('#msgs').textContent.includes('HELLO')`, 40);
  say("a `server fn` writes around the model with `sql.run` and says `changed(\"Message\")`: the vault on her page", await txt("msgs"));
  await after("Ada removes the den: its seats and messages go with it (cascade)", () => call("ada", "Room.del", [den.id]));
  say("the rooms on her page", await txt("rooms"));
  say("Bo removes Ada's vault, and a room that never was", `${await ask("bo", "Room.del", [vault.id])} / ${await ask("bo", "Room.del", ["no-such-room"])}`);

  // ---- Signed out again.
  await press("out", `document.querySelector('#who').textContent == 'signed in: nobody'`);
  await page.sleep(400);
  say("Ada signs out: her page's lists are asked for again as nobody", `${await txt("rooms")}; ${await mine()}`);
  return out;
};
