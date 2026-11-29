// Lists kept by their rows, and what a page must never be sent (tests/live_rules).
// Three browsers on one page: Ada, Bo, and one where nobody signs in. Every
// frame each socket is sent is read here, as text: a row its reader's `read`
// rule refuses must not be in any of them, nor what is `hidden`, nor a
// `private` field for anyone but whom it names. And each value is held
// against what running the read again gives (MOTE_ROWS_CHECK=1).
//   node tests/real.mjs http://localhost:5882/ tests/live_rules.real.mjs
export default async (ada) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const url = "http://localhost:5882/";
  const bo = await ada.another(url);
  const nobody = await ada.another(url);
  const people = { ada, bo, nobody };
  // (Loaded again with the network watched, so that every frame of each is kept.)
  for (const p of Object.values(people)) {
    await p.send("Network.enable");
    await p.reload();
  }
  const lives = ["msgs", "cards", "votes", "counted", "any"];
  const seen = { ada: 0, bo: 0, nobody: 0 };
  const received = (name) => people[name].events.filter((e) => e.method == "Network.webSocketFrameReceived").map((e) => e.params.response.payloadData);
  // Ids are made anew each run: what is printed names them.
  const known = new Map();
  const named = (text) => { let t = String(text); for (const [id, label] of known) t = t.split(id).join(`<${label}>`); return t; };
  // What one of them was sent since the last look, each frame by its kind (and a row's by what it says to do).
  const frames = (name) => {
    const got = received(name).slice(seen[name]);
    seen[name] += got.length;
    const said = [];
    for (const text of got) {
      const m = JSON.parse(text);
      if (m.t == "chk") continue;
      // (Subscriptions are numbered as they are made: again from the next number when `at` is typed, or the line reopens.)
      const kind = m.t == "row" ? `rows(${m.o.map((o) => (o[0] ? "have " + named(JSON.stringify(o[1])) : "out")).join(", ")})` : m.t;
      said.push(kind);
    }
    return said.join("; ") || "nothing";
  };
  // Whether any frame someone was ever sent has `words` in it.
  const everSent = (name, words) => received(name).some((text) => text.includes(words));
  const text = (p, id) => p.eval(`document.getElementById(${JSON.stringify(id)})?.textContent`);
  const call = (name, fn, ...args) => people[name].eval(`fetch("/rpc/${fn}", {method: "POST", headers: {"content-type": "application/json"}, body: ${JSON.stringify(JSON.stringify(args))}}).then(r => r.json()).then(r => r.v ?? ("failed: " + r.e))`);
  const shows = async (name, id, want) => {
    let got = "";
    for (let i = 0; i < 80; i++) {
      got = await text(people[name], id);
      if (got == want) return want;
      await sleep(40);
    }
    return `NOT ${JSON.stringify(want)}: ${JSON.stringify(got)}`;
  };
  const settle = () => sleep(150);
  const look = async (what) => {
    await settle();
    for (const name of Object.keys(people)) out.push(`  ${name} was sent: ${what ? frames(name).split("; ").filter((f) => f.startsWith(what) || f == "nothing").join("; ") || "nothing" : frames(name)}`);
  };

  await ada.click("#ada");
  await bo.click("#bo");
  out.push(`${await shows("ada", "who", "signed in: ada")} · ${await shows("bo", "who", "signed in: bo")}`);
  known.set((await call("ada", "auth.me")).id, "ada");
  known.set((await call("bo", "auth.me")).id, "bo");
  const room = (await call("ada", "Room.add", { name: "den" })).id;
  known.set(room, "den");
  await call("ada", "Seat.add", { room });
  for (const p of Object.values(people)) {
    await p.click("#at");
    await p.type(room);
  }
  await sleep(400);
  for (const name of Object.keys(people)) frames(name);

  out.push("-- a rule that looks into another model: read by those seated in the room");
  const m1 = (await call("ada", "Message.add", { room, text: "words-for-the-seated", at: 1 })).id;
  known.set(m1, "m1");
  out.push(`Ada, seated, says something: ${await shows("ada", "msgs", "msgs: words-for-the-seated")} · Bo, not seated: ${await shows("bo", "msgs", "msgs: ")}`);
  await look();
  out.push(`  was Bo, or nobody, ever sent it: ${everSent("bo", "words-for-the-seated")}, ${everSent("nobody", "words-for-the-seated")}`);
  const seat = (await call("bo", "Seat.add", { room })).id;
  out.push(`Bo takes a seat (a row of the model the rule looks into: his read is run again): ${await shows("bo", "msgs", "msgs: words-for-the-seated")} · ${await shows("bo", "any", "any: true")}`);
  await look();
  const m2 = (await call("ada", "Message.add", { room, text: "second", at: 2 })).id;
  known.set(m2, "m2");
  out.push(`Ada says more: ${await shows("bo", "msgs", "msgs: words-for-the-seated | second")}`);
  await look();
  out.push(`  was anyone ever sent the hidden field's name or what it holds: ${["ada", "bo", "nobody"].map((n) => everSent(n, "trace") || everSent(n, "the-trace-nobody-sees")).join(", ")}`);
  await call("ada", "Message.set", m2, { shown: false, text: "words-nobody-may-read-now" });
  out.push(`a row becomes one nobody may read, and is changed in the same write: ${await shows("bo", "msgs", "msgs: words-for-the-seated")} · ${await shows("ada", "msgs", "msgs: words-for-the-seated")}`);
  await look();
  out.push(`  was anyone ever sent what it now says: ${["ada", "bo", "nobody"].map((n) => everSent(n, "words-nobody-may-read-now")).join(", ")}`);
  await call("ada", "show", m2, "shown-again");
  out.push(`it becomes readable again: ${await shows("bo", "msgs", "msgs: words-for-the-seated | shown-again")}`);
  await look();
  await call("bo", "Seat.del", seat);
  out.push(`Bo gives his seat up: ${await shows("bo", "msgs", "msgs: ")} · ${await shows("bo", "any", "any: false")}`);
  await look();
  known.set((await call("ada", "Message.add", { room, text: "after-bo-left", at: 3 })).id, "m3");
  await call("ada", "Message.set", m1, { text: "edited-after-bo-left" });
  await call("ada", "Message.del", m2);
  out.push(`Ada adds, changes and removes: ${await shows("ada", "msgs", "msgs: edited-after-bo-left | after-bo-left")} · Bo: ${await shows("bo", "msgs", "msgs: ")}`);
  await look();
  out.push(`  was Bo, or nobody, ever sent either: ${everSent("bo", "after-bo-left")}, ${everSent("nobody", "after-bo-left")}`);

  out.push("-- a rule that reads the row a reference points at: read by all while the room is open, by its owner always");
  const c1 = (await call("bo", "Card.add", { room, text: "c1" })).id;
  known.set(c1, "c1");
  out.push(`a card in an open room: ${await shows("ada", "cards", "cards: c1")} · ${await shows("bo", "cards", "cards: c1")} · ${await shows("nobody", "cards", "cards: c1")}`);
  await look("rows");
  await call("ada", "Room.set", room, { open: false });
  out.push(`the room is closed (the row the rule reads: each read is run again): ${await shows("ada", "cards", "cards: c1")} · ${await shows("bo", "cards", "cards: ")} · ${await shows("nobody", "cards", "cards: ")}`);
  await look();
  known.set((await call("ada", "Card.add", { room, text: "c2-in-a-closed-room" })).id, "c2");
  await call("ada", "Card.set", c1, { text: "c1-edited-while-closed" });
  out.push(`a card is added and one changed while it is closed: ${await shows("ada", "cards", "cards: c1-edited-while-closed | c2-in-a-closed-room")} · Bo: ${await shows("bo", "cards", "cards: ")}`);
  await look();
  out.push(`  was Bo, or nobody, ever sent either: ${everSent("bo", "closed")}, ${everSent("nobody", "closed")}`);
  await call("ada", "Card.set", c1, { text: "c1 again" });
  await call("ada", "Room.set", room, { open: true });
  out.push(`the room opens: ${await shows("bo", "cards", "cards: c1 again | c2-in-a-closed-room")}`);
  await settle();
  for (const name of Object.keys(people)) frames(name);

  out.push("-- a rule about the row and `me`: a vote is its owner's until it is open; whose it is, is private");
  const v = (await call("bo", "Vote.add", { poll: "p", choice: "bo-chose-this" })).id;
  known.set(v, "v");
  out.push(`Bo votes: ${await shows("bo", "votes", "votes: bo-chose-this (mine)")} · ${await shows("bo", "counted", "counted: 1")} · Ada: ${await shows("ada", "votes", "votes: ")} · ${await shows("ada", "counted", "counted: 0")}`);
  await look();
  out.push(`  was Ada, or nobody, ever sent it: ${everSent("ada", "bo-chose-this")}, ${everSent("nobody", "bo-chose-this")}`);
  await call("bo", "Vote.set", v, { open: true });
  out.push(`he opens it: ${await shows("ada", "votes", "votes: bo-chose-this (someone's)")} · ${await shows("ada", "counted", "counted: 1")} · ${await shows("nobody", "votes", "votes: bo-chose-this (someone's)")} · his own: ${await shows("bo", "votes", "votes: bo-chose-this (mine)")}`);
  await look();
  await call("bo", "Vote.set", v, { open: false, choice: "bo-chose-again-in-private" });
  out.push(`he closes it, and changes it in the same write: ${await shows("ada", "votes", "votes: ")} · ${await shows("ada", "counted", "counted: 0")} · his own: ${await shows("bo", "votes", "votes: bo-chose-again-in-private (mine)")}`);
  await look();
  out.push(`  was Ada, or nobody, ever sent what it now says: ${everSent("ada", "in-private")}, ${everSent("nobody", "in-private")}`);
  out.push(`  was anyone ever sent the hidden field's name or what it holds: ${["ada", "bo", "nobody"].map((n) => everSent(n, "secret") || everSent(n, "the-word-nobody-sees")).join(", ")}`);
  const boId = [...known].find(([, label]) => label == "bo")[0];
  out.push(`  was Ada, or nobody, ever sent a vote that names Bo: ${["ada", "nobody"].map((n) => received(n).some((t) => t.includes('"poll"') && t.includes(boId))).join(", ")}`);

  for (const name of Object.keys(people)) {
    const r = await people[name].eval(`self.__moterows`);
    out.push(`${name}'s page: values that were not what the back end had: ${r.differ}; checked and the same: ${r.same > 5 ? "over 5" : r.same}`);
  }
  return out;
};
