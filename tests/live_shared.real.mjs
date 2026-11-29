// Lists kept by their rows, across two programs at one database (tests/live_shared:
// the desk's app on 5884, the floor's on 5885, both with MOTE_SQL and
// MOTE_ROWS_CHECK=1). A page of each, in two browsers. The desk's page writes;
// what the floor's page is sent is read here frame by frame.
//   node tests/real.mjs http://localhost:5884/ tests/live_shared.real.mjs
export default async (desk) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const floor = await desk.another("http://localhost:5885/");
  await floor.send("Network.enable");
  await floor.reload();
  const lives = ["jobs", "fresh", "tallies", "count"];
  let seen = 0;
  const received = () => floor.events.filter((e) => e.method == "Network.webSocketFrameReceived").map((e) => e.params.response.payloadData);
  const frames = () => {
    const got = received().slice(seen);
    seen += got.length;
    const said = [];
    for (const text of got) {
      const m = JSON.parse(text);
      if (m.t == "chk") continue;
      const name = lives[(m.id - 1) % lives.length];
      said.push(m.t == "row" ? `${name}: row (${m.o.map((o) => (o[0] ? ["put", "new", "same place"][o[2]] : "out")).join(",")})` : `${name}: ${m.t}`);
    }
    // (Each kind once: how many polls the changes were heard in is not what is looked at.)
    return [...new Set(said)].sort().join("; ") || "nothing";
  };
  const text = (p, id) => p.eval(`document.getElementById(${JSON.stringify(id)})?.textContent`);
  const call = (p, fn, ...args) => p.eval(`fetch("/rpc/${fn}", {method: "POST", headers: {"content-type": "application/json"}, body: ${JSON.stringify(JSON.stringify(args))}}).then(r => r.json()).then(r => r.v ?? ("failed: " + r.e))`);
  const shows = async (id, want) => {
    let got = [];
    for (let i = 0; i < 80; i++) {
      got = [await text(desk, id), await text(floor, id)];
      if (got[0] == want && got[1] == want) return want;
      await sleep(40);
    }
    return `NOT ${JSON.stringify(want)}: ${JSON.stringify(got)}`;
  };
  const settle = () => sleep(250);
  await sleep(300);
  frames();

  const a = (await call(desk, "Job.add", { name: "a", at: 1, detail: { parts: [1, 2], note: "kept as JSON" } })).id;
  out.push(`the desk adds a job, with a field kept as JSON: both pages: ${await shows("jobs", 'jobs: a new {"parts":[1,2],"note":"kept as JSON"}')} · ${await shows("count", "count: 1")}`);
  await settle();
  out.push(`  the floor's page was sent: ${frames()}`);
  const b = (await call(desk, "Job.add", { name: "b", at: 2 })).id;
  const c = (await call(floor, "Job.add", { name: "c", at: 3 })).id;
  out.push(`one more from each: ${await shows("jobs", 'jobs: a new {"parts":[1,2],"note":"kept as JSON"} | b new {} | c new {}')} · the newest two: ${await shows("fresh", "fresh: c | b")}`);
  await settle();
  out.push(`  the floor's page was sent: ${frames()}`);
  await call(desk, "Job.set", c, { state: "done", detail: { by: "desk" } });
  out.push(`the desk says one is done: ${await shows("jobs", 'jobs: a new {"parts":[1,2],"note":"kept as JSON"} | b new {} | c done {"by":"desk"}')} · it leaves the newest two, and the next comes in: ${await shows("fresh", "fresh: b | a")}`);
  await settle();
  out.push(`  the floor's page was sent: ${frames()}`);
  await call(desk, "Job.del", b);
  out.push(`the desk removes one: ${await shows("jobs", 'jobs: a new {"parts":[1,2],"note":"kept as JSON"} | c done {"by":"desk"}')} · ${await shows("fresh", "fresh: a")} · ${await shows("count", "count: 2")}`);
  await settle();
  out.push(`  the floor's page was sent: ${frames()}`);
  await call(desk, "Job.add", { name: "tie", at: 1 });
  out.push(`a job equal in the order to one that is there (which comes first is the database's to say): ${await shows("jobs", 'jobs: a new {"parts":[1,2],"note":"kept as JSON"} | tie new {} | c done {"by":"desk"}')}`);
  await settle();
  out.push(`  the floor's page was sent: ${frames()}`);
  await call(desk, "Job.add", { name: "w".repeat(3000), at: 9 });
  out.push(`a row too large for a record (told as "some row of Job changed"): ${(await shows("count", "count: 4"))}`);
  await settle();
  out.push(`  the floor's page was sent: ${frames()}`);
  await call(desk, "Tally.add", { name: "t1", n: 1 });
  const t2 = (await call(desk, "Tally.add", { name: "t2", n: 2 })).id;
  await call(desk, "Tally.set", t2, { n: 20 });
  const each = async (id, wants) => {
    for (let i = 0; i < 80; i++) {
      if ((await text(desk, id)) == wants[0] && (await text(floor, id)) == wants[1]) return wants.join(" · ");
      await sleep(40);
    }
    return `NOT ${JSON.stringify(wants)}: ${JSON.stringify([await text(desk, id), await text(floor, id)])}`;
  };
  out.push(`a list in no order; the floor's program declares a field more, with a default, which the desk's rows are given by the database: ${await each("tallies", ["tallies: t1 1 | t2 20", "tallies: t1 1 (none yet) | t2 20 (none yet)"])}`);
  await settle();
  out.push(`  the floor's page was sent: ${frames()}`);

  out.push("-- a record no write made");
  await call(desk, "forge", a);
  await settle();
  await settle();
  out.push(`the lists are as they were: ${await shows("jobs", 'jobs: a new {"parts":[1,2],"note":"kept as JSON"} | tie new {} | c done {"by":"desk"} | ' + "w".repeat(3000) + " new {}")}`.replace(/w{3000}/, "<3000 letters>"));
  out.push(`  the floor's page was sent: ${frames()}`);
  out.push(`  was either page's socket ever sent the forged words: ${received().some((t) => t.includes("forged"))}`);

  for (const [name, p] of [["the desk's page", desk], ["the floor's page", floor]]) {
    const r = await p.eval(`self.__moterows`);
    out.push(`${name}: values that were not what the back end had: ${r.differ}; checked and the same: ${r.same > 5 ? "over 5" : r.same}`);
  }
  return out;
};
