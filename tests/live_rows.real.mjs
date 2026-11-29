// Lists kept by their rows. Two browsers on one page of tests/live_rows: the first
// writes, the second only looks. After each write: what the second shows, the
// frames its socket was sent (their kinds, and how large a row's is), and, at
// the end, how often each page's values were what running the read again gave
// (the back end runs with MOTE_ROWS_CHECK=1 and sends a number for each).
//   node tests/real.mjs http://localhost:5880/ tests/live_rows.real.mjs
export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const other = await page.another("http://localhost:5880/");
  // (The second browser's frames are looked at: it is loaded again with the network watched.)
  await other.send("Network.enable");
  await other.reload();
  // A reader that is no page of this build (any program may open the line): it does not say it takes rows.
  const plainLine = new WebSocket("ws://localhost:5880/live");
  const plainGot = [];
  await new Promise((ok) => (plainLine.onopen = ok));
  plainLine.onmessage = (m) => plainGot.push(JSON.parse(m.data));
  plainLine.send(JSON.stringify({ t: "sub", id: 1, n: "Msg.find", a: [{ channel: "small" }] }));
  const lives = ["big", "top", "plain", "pinned", "words", "either", "starts", "posts", "count", "some", "first", "one"];
  let seen = 0;
  // The frames the second browser was sent since the last look: `big: row 231b` for each.
  const frames = () => {
    const got = other.events.filter((e) => e.method == "Network.webSocketFrameReceived").slice(seen);
    seen += got.length;
    const said = [];
    for (const e of got) {
      const text = e.params.response.payloadData;
      const m = JSON.parse(text);
      const name = lives[m.id - 1] ?? "one";
      if (m.t == "chk") continue;
      said.push(m.t == "row" ? `${name}: row ${text.length}b (${m.o.map((o) => (o[0] ? ["put", "new", "same place"][o[2]] : "out")).join(",")})` : `${name}: ${m.t} ${text.length > 2000 ? "over 2000b" : text.length + "b"}`);
    }
    return said.sort().join("; ") || "nothing";
  };
  const text = (p, id) => p.eval(`document.getElementById(${JSON.stringify(id)})?.textContent`);
  const call = (fn, ...args) => page.eval(`fetch("/rpc/${fn}", {method: "POST", headers: {"content-type": "application/json"}, body: ${JSON.stringify(JSON.stringify(args))}}).then(r => r.json()).then(r => r.v ?? ("failed: " + r.e))`);
  // Waits until both pages show `want` in the element `id`; says how they stand if they never do.
  const shows = async (id, want) => {
    let got = [];
    for (let i = 0; i < 80; i++) {
      got = [await text(page, id), await text(other, id)];
      if (got[0] == want && got[1] == want) return want;
      await sleep(40);
    }
    return `NOT ${JSON.stringify(want)}: ${JSON.stringify(got)}`;
  };
  // (Waits for what the back end sends after its rows: the number for the whole value.)
  const settle = () => sleep(120);
  const bigTexts = (p) => p.eval(`[...document.querySelectorAll(".m")].map(n => n.textContent)`);
  const bigIs = async (want) => {
    let got = [];
    for (let i = 0; i < 80; i++) {
      got = [await bigTexts(page), await bigTexts(other)];
      if (got.every((one) => one.length == want.length && want.every((w, j) => w == null || one[j] == w))) return "yes";
      await sleep(40);
    }
    return `no: ${JSON.stringify(got.map((g) => [g.length, g.slice(0, 3), g.slice(-3)]))}`;
  };

  out.push(`five hundred rows: ${await call("seed")}; both pages list them: ${await shows("size", "big: 500")}`);
  await settle();
  frames();
  // Every row's node in the second browser is marked: a node made again would not be.
  await other.eval(`document.querySelectorAll(".m").forEach(n => n.mark = 1)`);
  const marked = () => other.eval(`[...document.querySelectorAll(".m")].filter(n => n.mark).length + " of " + document.querySelectorAll(".m").length`);

  out.push("-- a list of 500, in order, the newest 500 kept");
  const added = await call("Msg.add", { channel: "big", text: "new1", at: 1000 });
  out.push(`a row is added: it is last, and the oldest is gone: ${await bigIs(["m1", ...Array(498).fill(null), "new1"])}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  out.push(`  nodes that are the ones marked: ${await marked()}`);
  const mid = (await call("Msg.one", { channel: "big", text: "m250" })).id;
  await call("Msg.set", mid, { text: "m250 changed" });
  out.push(`a row is changed: ${await shows("size", "big: 500")} ${(await bigTexts(other))[249]}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  out.push(`  nodes that are the ones marked: ${await marked()}`);
  await call("Msg.set", mid, { at: 2000 });
  out.push(`its place in the order changes: it is last: ${await bigIs(["m1", ...Array(498).fill(null), "m250 changed"])}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("Msg.del", added.id);
  out.push(`a row is removed from the full list: the oldest comes back: ${await bigIs(["m0", "m1", ...Array(497).fill(null), "m250 changed"])}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  out.push(`  nodes that are the ones marked: ${await marked()}`);
  await call("Msg.add", { channel: "big", text: "old", at: -5 });
  await sleep(200);
  out.push(`a row older than all it holds is added: the list is as it was: ${await bigIs(["m0", "m1", ...Array(497).fill(null), "m250 changed"])}`);
  out.push(`  sent: ${frames()}`);

  out.push("-- order, ties, a limit; no order; a filter a row moves into and out of; count, has, one");
  const s = {};
  for (const [name, rank] of [["s1", 1], ["s2", 5], ["s3", 5], ["s4", 9], ["s5", 0]]) s[name] = (await call("Msg.add", { channel: "small", text: name, at: 10, rank })).id;
  out.push(`five rows, two equal in rank: the top three (rows equal in the order come as added, here downwards): ${await shows("top", "top: s4 s3 s2")}`);
  out.push(`  ${await shows("plain", "plain: s1 s2 s3 s4 s5")} · ${await shows("count", "count: 5")} · ${await shows("first", "first: s1")} · ${await shows("some", "some: false")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("Msg.set", s.s2, { pinned: true });
  out.push(`a row comes to pass a filter: ${await shows("pinned", "pinned: s2")} · ${await shows("some", "some: true")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("Msg.set", s.s4, { pinned: true });
  await call("Msg.set", s.s2, { pinned: false });
  out.push(`another does, and the first no longer: ${await shows("pinned", "pinned: s4")} · ${await shows("some", "some: true")}`);
  await call("Msg.set", s.s4, { pinned: false });
  out.push(`nor the other: ${await shows("pinned", "pinned: ")} · ${await shows("some", "some: false")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("Msg.set", s.s1, { rank: 5 });
  out.push(`a row's rank becomes equal to two others': the top three: ${await shows("top", "top: s4 s3 s2")}`);
  await call("Msg.set", s.s5, { rank: 7 });
  out.push(`a row comes into the top three, and the last leaves: ${await shows("top", "top: s4 s5 s3")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("Msg.del", s.s4);
  out.push(`the first of the three is removed: the next comes in: ${await shows("top", "top: s5 s3 s2")} · ${await shows("count", "count: 4")}`);
  await call("Msg.del", s.s1);
  out.push(`the first row of all is removed: ${await shows("first", "first: s2")} · ${await shows("plain", "plain: s2 s3 s5")} · ${await shows("count", "count: 3")}`);
  await settle();
  out.push(`  sent: ${frames()}`);

  out.push("-- text in order, as the database orders it");
  for (const label of ["z", "é", "éa", "e", "\u{1F600}", "～", "E"]) await call("Msg.add", { channel: "words", text: "w", at: 1, label });
  out.push(`${await shows("words", "words: E e z é éa ～ \u{1F600}")}`);
  out.push(`${await shows("starts", "starts: éa é")}`);
  await settle();
  out.push(`  sent: ${frames()}`);

  out.push("-- any: one of two filters");
  await call("Msg.add", { channel: "a1", text: "in a1", at: 1 });
  const a2 = (await call("Msg.add", { channel: "a2", text: "in a2", at: 2, rank: 3 })).id;
  out.push(`a row for the first filter, and one the second does not find: ${await shows("either", "either: in a1")}`);
  await call("Msg.set", a2, { rank: 6 });
  out.push(`its rank rises: ${await shows("either", "either: in a2 in a1")}`);
  await call("Msg.set", a2, { channel: "elsewhere" });
  out.push(`it leaves the channel: ${await shows("either", "either: in a1")}`);
  await settle();
  out.push(`  sent: ${frames()}`);

  out.push("-- with: a reference followed");
  const ann = (await call("Writer.add", { name: "ann" })).id;
  const p1 = (await call("Post.add", { from: ann, title: "one", at: 1 })).id;
  out.push(`${await shows("posts", "posts: one by ann")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("Writer.set", ann, { name: "anne" });
  out.push(`the row it points at changes: ${await shows("posts", "posts: one by anne")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("Post.set", p1, { title: "first" });
  await call("Post.add", { from: ann, title: "second", at: 2 });
  out.push(`${await shows("posts", "posts: first by anne | second by anne")}`);
  await settle();
  out.push(`  sent: ${frames()}`);

  out.push("-- get: one row by its key");
  for (const p of [page, other]) {
    await p.click("#watched");
    await p.type(s.s3);
  }
  out.push(`${await shows("one", "one: s3")}`);
  await settle();
  frames();
  await call("Msg.set", s.s3, { text: "s3 now" });
  out.push(`it changes: ${await shows("one", "one: s3 now")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("Msg.del", s.s3);
  out.push(`it is removed: ${await shows("one", "one: none")} · ${await shows("plain", "plain: s2 s5")}`);
  await settle();
  out.push(`  sent: ${frames()}`);

  out.push("-- more than one row in a turn; many; a write around the model");
  await call("pair", "small", "p", "q", 50);
  out.push(`two rows in one turn, one of them written twice: ${await shows("plain", "plain: s2 s5 p! q")} · ${await shows("count", "count: 4")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("flood", "small", 20);
  out.push(`twenty rows in one turn: ${await shows("count", "count: 24")}`);
  await settle();
  out.push(`  sent: ${frames()}`);
  await call("shout", "small");
  out.push(`a write with sql.run, and changed("Msg"): ${await shows("top", "top: S5 S2 F19")}`);
  await settle();
  frames();

  out.push(`a reader that never said it takes rows was sent, all along: ${[...new Set(plainGot.map((m) => m.t))].join(",")}; and holds what the pages hold: ${"plain: " + plainGot.at(-1).v.map((m) => m.text).join(" ") == (await text(other, "plain"))}`);
  plainLine.close();
  out.push("-- the writer's own page");
  const twice = await page.eval(`(async () => {
    const row = await fetch("/rpc/Msg.add", {method: "POST", headers: {"content-type": "application/json"}, body: JSON.stringify([{channel: "big", text: "mine", at: 3000}])}).then(r => r.json());
    await new Promise(ok => setTimeout(ok, 300));
    return [...document.querySelectorAll(".m")].filter(n => n.textContent == "mine").length;
  })()`);
  out.push(`a row the page added itself is in its own list once: ${twice == 1}`);

  // What the runtime keeps for a write that is to show at once (nothing in a program calls it yet).
  out.push("-- a row the page expects to be kept, put in its lists before the back end says so; and taken back");
  const guess = { id: "a-key-the-page-made", channel: "small", text: "guessed", at: 70, rank: 99, label: "", pinned: true };
  await page.eval(`self.undoGuess = self.__moterows.put("Msg", "id", ${JSON.stringify(guess.id)}, ${JSON.stringify(guess)})`);
  await sleep(100);
  out.push(`put: ${await text(page, "top")} · ${await text(page, "pinned")} · ${(await text(page, "plain")).endsWith(" guessed")} · the other browser knows nothing of it: ${await text(other, "pinned")}`);
  await page.eval(`self.undoGuess()`);
  await sleep(100);
  out.push(`taken back: ${await text(page, "top")} · ${await text(page, "pinned")} · ${(await text(page, "plain")).endsWith(" guessed")}`);
  await page.eval(`self.__moterows.put("Msg", "id", ${JSON.stringify(guess.id)}, ${JSON.stringify(guess)})`);
  await call("Msg.add", { ...guess, text: "kept" });
  out.push(`put again, and then the write is made with that key: the row the back end sends stands where the guess stood: ${await shows("pinned", "pinned: kept")} · ${await shows("top", "top: kept S5 S2")} · once: ${(await text(page, "plain")).split(" ").filter((w) => w == "kept").length == 1}`);
  await settle();
  frames();
  out.push("-- the line drops: every value is asked for whole again");
  await other.eval(`self.__motere()`);
  await sleep(900);
  out.push(`after it: ${await shows("size", "big: 500")} · sent: ${[...new Set(frames().split("; ").map((f) => f.split(" ")[1]))].join(",")}`);
  await call("Msg.add", { channel: "big", text: "after", at: 4000 });
  out.push(`and rows go on from there: ${(await bigIs([...Array(499).fill(null), "after"]))}`);
  await settle();
  out.push(`  sent: ${frames()}`);

  for (const [name, p] of [["the writer's page", page], ["the other", other]]) {
    const r = await p.eval(`self.__moterows`);
    out.push(`${name}: values that were not what the back end had: ${r.differ}; checked and the same: ${r.same > 20 ? "over 20" : r.same}; asked for whole again: ${r.asked}`);
  }
  return out;
};
