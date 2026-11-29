// In a page (tests/rule_reads_rows): a `live` list whose rule reads the reader's address
// and a setting (G1_STAFF=ada@counters.test, read as the back end starts), and counters
// written with `put` and `inc`. Three browsers: Ada (staff), Bo (not), nobody. Every frame
// each socket is sent is read: a note must never reach Bo or nobody. Each value is held
// against its read run again (MOTE_ROWS_CHECK=1).
//   node tests/real.mjs http://localhost:6500/ tests/rule_reads_rows.real.mjs
export default async (ada) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const url = "http://localhost:6500/";
  const bo = await ada.another(url);
  const nobody = await ada.another(url);
  const people = { ada, bo, nobody };
  for (const p of Object.values(people)) {
    await p.send("Network.enable");
    await p.reload();
  }
  const seen = { ada: 0, bo: 0, nobody: 0 };
  const received = (name) => people[name].events.filter((e) => e.method == "Network.webSocketFrameReceived").map((e) => e.params.response.payloadData);
  const known = new Map();
  const named = (text) => { let t = String(text); for (const [id, label] of known) t = t.split(id).join(`<${label}>`); return t; };
  // What one of them was sent since the last look: the rows, by what each says to do.
  const frames = (name) => {
    const got = received(name).slice(seen[name]);
    seen[name] += got.length;
    const said = [];
    for (const text of got) {
      const m = JSON.parse(text);
      if (m.t == "chk") continue;
      said.push(m.t == "row" ? `rows(${m.o.map((o) => (o[0] ? "have " + named(JSON.stringify(o[1])) : "out")).join(", ")})` : m.t);
    }
    return said.join("; ") || "nothing";
  };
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
  const settle = () => sleep(200);
  const look = async () => {
    await settle();
    for (const name of Object.keys(people)) out.push(`  ${name} was sent: ${frames(name)}`);
  };

  await ada.click("#ada");
  await bo.click("#bo");
  out.push(`${await shows("ada", "who", "signed in: ada")} · ${await shows("bo", "who", "signed in: bo")}`);
  known.set((await call("ada", "auth.me")).id, "ada");
  known.set((await call("bo", "auth.me")).id, "bo");
  await sleep(600);
  for (const name of Object.keys(people)) frames(name);

  out.push("-- a rule that reads the address and a setting: notes are staff's");
  const n1 = await call("bo", "note", "written-by-bo");
  known.set(n1, "n1");
  out.push(`Bo writes a note: Ada ${await shows("ada", "notes", "notes: written-by-bo")} · Bo ${await shows("bo", "notes", "notes: ")} · nobody ${await shows("nobody", "notes", "notes: ")}`);
  await look();
  const n2 = await call("ada", "note", "written-by-ada");
  known.set(n2, "n2");
  out.push(`Ada writes one: ${await shows("ada", "notes", "notes: written-by-ada | written-by-bo")}`);
  await look();
  out.push(`  was Bo, or nobody, ever sent a note: ${everSent("bo", "written-by")}, ${everSent("nobody", "written-by")}`);
  out.push(`the door's own answer: Bo's find ${JSON.stringify(await call("bo", "Note.find", {}))} · Ada's ${JSON.stringify((await call("ada", "Note.find", {})).length)} · Bo asks for the totals: ${await call("bo", "tallied")}`);

  out.push("-- put and inc, by the back end's own code");
  out.push(`a first hit adds the row: ${JSON.stringify((await call("bo", "hit", "a", 2)).hits)} · ${await shows("ada", "tallies", "tallies: a=2")} · ${await shows("nobody", "tallies", "tallies: a=2")}`);
  await look();
  out.push(`a second adds to it: ${JSON.stringify((await call("ada", "hit", "a", 3)).hits)} · ${await shows("bo", "tallies", "tallies: a=5")}`);
  await look();
  await call("ada", "hit", "b", 1);
  out.push(`the totals, asked of the database: ${JSON.stringify(await call("ada", "tallied"))}`);
  await settle();
  for (const name of Object.keys(people)) frames(name);

  out.push("-- a page's set with inc shows at once; a page's put waits");
  await ada.click("#plus");
  out.push(`Ada presses +1: ${await shows("ada", "tallies", "tallies: a=6 | b=1")} · Bo ${await shows("bo", "tallies", "tallies: a=6 | b=1")}`);
  await bo.click("#plus");
  await bo.click("#plus");
  out.push(`Bo presses twice: ${await shows("bo", "tallies", "tallies: a=8 | b=1")} · Ada ${await shows("ada", "tallies", "tallies: a=8 | b=1")} · the back end has ${JSON.stringify((await call("ada", "Tally.get", "a")).hits)}`);
  await look();
  await ada.click("#soup");
  out.push(`Ada votes soup: ${await shows("ada", "votes", "votes: soup")}`);
  await bo.click("#salad");
  out.push(`Bo votes salad: ${await shows("ada", "votes", "votes: salad | soup")}`);
  await ada.click("#salad");
  out.push(`Ada changes hers (the same row, found by poll and who): ${await shows("bo", "votes", "votes: salad | salad")} · rows: ${(await call("ada", "Vote.count", { poll: "lunch" }))}`);
  for (const v of await call("ada", "Vote.find", { poll: "lunch" })) known.set(v.id, `vote of ${known.get(v.who)}`);
  await look();
  out.push(`nothing failed: ${await text(ada, "said")} · ${await text(bo, "said")}`);
  for (const name of Object.keys(people)) {
    const r = await people[name].eval(`self.__moterows`);
    out.push(`${name}'s page: values that were not what the back end had: ${r.differ}; checked and the same: ${r.same > 5 ? "over 5" : r.same}`);
  }
  return out;
};
