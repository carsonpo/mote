// tests/window: 100,000 orders kept a window at a time (`live orders = Order.find({}, {order:
// "placed", window: 200})`), drawn by a `for … virtual`. The page is reached through
// tests/slowproxy.mjs; a second browser goes to the back end itself. After every change what the
// first browser draws is held against the back end: each row drawn at the place the back end
// gives it, no row twice, none left out between two drawn, and the count.
//   A2_PROXY=http://127.0.0.1:6421 A2_BACK=http://127.0.0.1:6420 node tests/real.mjs http://127.0.0.1:6421/ tests/window.real.mjs
export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const proxy = (said) => fetch(process.env.A2_PROXY + "/__proxy", { method: "POST", body: JSON.stringify(said) }).then((r) => r.json());
  // (Asked of the back end itself: what it has now.)
  const back = (fn, ...args) =>
    fetch(process.env.A2_BACK + "/rpc/" + fn, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(args) })
      .then((r) => r.json())
      .then((r) => r.v);
  const until = async (test, ms = 6000) => {
    for (let i = 0; i < ms / 50; i++) {
      if (await test()) return true;
      await sleep(50);
    }
    return false;
  };
  const count = (p = page) => p.eval(`parseInt(document.getElementById("count").textContent)`);
  // The rows drawn, by place: [place, number, placed, dimmed], and which of them show in the list's box.
  const drawn = (p = page, list = "orders") =>
    p.eval(`(() => {
      const l = document.getElementById(${JSON.stringify(list)}), b = l.getBoundingClientRect();
      return [...l.querySelectorAll("[data-n]")].map(e => {
        const x = e.getBoundingClientRect();
        return [+e.dataset.i, +e.dataset.n, +e.dataset.at, getComputedStyle(e).opacity < 1, x.bottom > b.top + 1 && x.top < b.bottom - 1];
      }).sort((a, b) => a[0] - b[0]);
    })()`);
  const view = async (p = page, list = "orders") => {
    const rows = (await drawn(p, list)).filter((r) => r[4]);
    return rows.length ? `${rows.map((r) => r[1]).join(" ")}` : "nothing";
  };
  const scroll = (place, p = page) => p.eval(`document.getElementById("orders").scrollTop = ${place * 36}`);
  // What the first browser draws, against the back end.
  const held = async (p = page, list = "orders") => {
    const rows = await drawn(p, list);
    const wrong = [];
    const numbers = rows.map((r) => r[1]);
    if (new Set(numbers).size != numbers.length) wrong.push("a row drawn twice");
    const n = await back("Order.count", {});
    if ((await count(p)) != n) wrong.push(`the count is ${await count(p)}, the back end has ${n}`);
    // Each run of places drawn side by side, against the rows the back end has from its first.
    let run = [];
    const runs = [];
    for (const r of rows) {
      if (run.length && r[0] != run.at(-1)[0] + 1) runs.push(run), (run = []);
      run.push(r);
    }
    if (run.length) runs.push(run);
    for (const one of runs) {
      const before = await back("Order.count", { placed: { before: one[0][2] } });
      if (before != one[0][0]) wrong.push(`#${one[0][1]} is drawn at place ${one[0][0]}, the back end has it at ${before}`);
      const there = await back("Order.find", { placed: { after: one[0][2] - 1 } }, { order: "placed", limit: one.length });
      const a = one.map((r) => r[1]).join(" "), b = there.map((r) => r.number).join(" ");
      if (a != b) wrong.push(`places ${one[0][0]} to ${one.at(-1)[0]} are drawn as ${a}, the back end has ${b}`);
    }
    return wrong.length ? "NOT what the back end has: " + wrong.join("; ") : `what the back end has (${rows.length} rows drawn, count ${n})`;
  };
  const fill = async (p, at, num, who = "other") => {
    for (const [sel, v] of [["#at", at], ["#num", num], ["#who", who]]) {
      await p.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.value = ${JSON.stringify(String(v))}; e.dispatchEvent(new Event("input", {bubbles: true})) })()`);
    }
  };
  const act = async (p, what, at, num, who) => {
    await fill(p, at, num, who);
    await p.click("#" + what);
  };
  const settle = async (n) => {
    await until(async () => (await count()) == n);
    await sleep(400);
  };

  // ---- What the line carries first, against the whole read.
  // (Tall enough for both lists and the fields.)
  await page.size(1000, 1000);
  await page.send("Network.enable");
  await page.reload();
  await until(async () => (await count()) == 100000, 20000);
  await sleep(500);
  const frames = page.events.filter((e) => e.method == "Network.webSocketFrameReceived").map((e) => e.params.response.payloadData);
  const first = frames.find((f) => f.includes('"~"'));
  const steps = JSON.parse(first).v["~"];
  const rowsSent = steps.slice(1).filter((s) => s[0] == 1).reduce((n, s) => n + s[2].length, 0);
  let whole = 0;
  let wholeRows = 0;
  let after = undefined;
  for (;;) {
    const r = await fetch(process.env.A2_BACK + "/rpc/Order.find", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify([{}, { order: "placed", limit: 10000, ...(after == undefined ? {} : { after }) }]) });
    const text = await r.text();
    const got = JSON.parse(text).v;
    if (!got.length) break;
    whole += JSON.stringify(got).length;
    wholeRows += got.length;
    after = got.at(-1);
  }
  out.push("-- first: the count and the first window");
  out.push(`shows: ${await count()} orders; in view: ${await view()}`);
  out.push(`on the line at first: ${rowsSent} rows, ${first.length} bytes; the whole read is ${wholeRows} rows, ${whole} bytes (${Math.round(whole / first.length)} times as much)`);
  out.push(`held: ${await held()}`);

  out.push("-- scrolled to the middle and to the end");
  for (const at of [50000, 99990]) {
    await scroll(at);
    await until(async () => (await view()).startsWith(String(at)));
    await sleep(300);
    out.push(`scrolled to place ${at}: ${await view()}`);
  }
  const places = await page.eval(`document.querySelectorAll("#orders [data-i]").length`);
  out.push(`places drawn: ${places < 120 ? "fewer than 120" : places}; held: ${await held()}`);

  out.push("-- another browser writes while this one is at the middle");
  const other = await page.another(process.env.A2_BACK + "/");
  await until(async () => (await count(other)) == 100000);
  await scroll(50000);
  await until(async () => (await view()).startsWith("50000"));
  await sleep(400);
  const atFirst = await view();
  out.push(`in view: ${atFirst}`);
  // Above every window: a row in, a row out.
  await act(other, "add", 1005, 100001);
  await settle(100001);
  out.push(`a row added far above: ${await count()} orders; in view: ${(await view()) == atFirst ? "the same rows" : await view()}; held: ${await held()}`);
  await act(other, "drop", 0, 5);
  await settle(100000);
  out.push(`a row removed far above: ${await count()} orders; in view: ${(await view()) == atFirst ? "the same rows" : await view()}; held: ${await held()}`);
  // Inside the window in view.
  await act(other, "add", 500055, 100002);
  await settle(100001);
  out.push(`a row added in view, after #50005: ${await view()}; held: ${await held()}`);
  await act(other, "drop", 0, 50007);
  await settle(100000);
  out.push(`#50007 removed: ${await view()}; held: ${await held()}`);
  // Below every window.
  await act(other, "add", 900005, 100003);
  await settle(100001);
  out.push(`a row added far below: ${await count()} orders; in view: ${await view()}; held: ${await held()}`);
  // A row whose order changes: into view from far below, and out of view to far below.
  await act(other, "move", 500085, 70000);
  await until(async () => (await view()).includes("70000"));
  await sleep(300);
  out.push(`#70000 moved to after #50008: ${await view()}; held: ${await held()}`);
  await act(other, "move", 990005, 50003);
  await until(async () => !(await view()).includes("50003"));
  await sleep(300);
  out.push(`#50003 moved far below: ${await view()}; held: ${await held()}`);
  // Many at once, above and inside: the place of every row drawn.
  for (const [at, num] of [[2005, 100010], [3005, 100011], [500025, 100012], [4005, 100013]]) await act(other, "add", at, num);
  await settle(100005);
  out.push(`four more, three above and one in view: ${await count()} orders; ${await view()}; held: ${await held()}`);

  out.push("-- who may read a row is the row's own word (`read if shown`)");
  await act(other, "hide", 0, 50009);
  await until(async () => !(await view()).includes("50009"));
  await sleep(300);
  out.push(`#50009 hidden: ${await count()} orders; ${await view()}; held: ${await held()}`);
  await act(other, "hide", 0, 20);
  await settle(100003);
  out.push(`#20 hidden, far above: ${await count()} orders; held: ${await held()}`);
  await act(other, "show", 0, 50009);
  await act(other, "show", 0, 20);
  await settle(100005);
  await until(async () => (await view()).includes("50009"));
  out.push(`both shown again: ${await count()} orders; ${await view()}; held: ${await held()}`);

  out.push("-- many rows in one turn (a server fn's setAll): what is held is read again");
  // (The rows drawn whose `placed` is from 499,900 to 500,100, and their totals.)
  const totals = () => page.eval(`[...document.querySelectorAll("#orders [data-n]")].filter(e => +e.dataset.at >= 499900 && +e.dataset.at <= 500100).map(e => e.querySelector(".total").textContent)`);
  await act(other, "bulk", 499900, 0);
  await until(async () => (await other.eval(`document.getElementById("said").textContent`)).endsWith("changed"));
  await until(async () => (await totals()).every((t) => t == "2"));
  const t = await totals();
  out.push(`the other browser says: ${await other.eval(`document.getElementById("said").textContent`)}; of the ${t.length} rows drawn here in that run, ${t.filter((x) => x == "2").length} have the new total; held: ${await held()}`);

  out.push("-- a row added in this browser shows at once; one the back end refuses is taken back");
  await proxy({ rules: [{ match: "Order.add", late: 600, times: 2 }, { match: "Order.set", late: 600 }, { match: "Order.del", late: 600 }] });
  const n0 = await count();
  await act(page, "add", 500065, 100020, "here");
  const right = await drawn();
  const mine = right.find((r) => r[1] == 100020);
  out.push(`at once: ${await count()} orders (was ${n0}); in view: ${await view()}; it is dimmed: ${mine?.[3]}`);
  await until(async () => !(await drawn()).find((r) => r[1] == 100020)?.[3]);
  await sleep(700);
  out.push(`answered: dimmed ${(await drawn()).find((r) => r[1] == 100020)?.[3]}; ${await count()} orders; held: ${await held()}`);
  out.push(`the other browser: ${(await count(other))} orders`);
  // #30000 is a row this browser does not hold (no list is near it): its number is taken.
  await act(page, "add", 500075, 30000, "here");
  out.push(`a row whose number is taken, at once: ${await count()} orders; shows: ${(await view()).includes(" 30000 ") ? "yes" : "no"}`);
  await until(async () => (await page.eval(`document.getElementById("said").textContent`)) != "");
  await sleep(300);
  out.push(`refused: ${await page.eval(`document.getElementById("said").textContent`)}`);
  out.push(`taken back: ${await count()} orders; shows: ${(await view()).includes(" 30000 ") ? "yes" : "no"}; held: ${await held()}`);
  // A row this browser holds, moved and removed: at once too.
  await act(page, "move", 500015, 100020, "here");
  out.push(`#100020 moved to after #50001, at once: ${await view()}`);
  await until(async () => !(await drawn()).find((r) => r[1] == 100020)?.[3]);
  await sleep(700);
  out.push(`answered: ${await view()}; held: ${await held()}`);
  await act(page, "drop", 0, 100020, "here");
  out.push(`#100020 removed, at once: ${await count()} orders; ${await view()}`);
  await sleep(1500);
  out.push(`answered: ${await count()} orders; held: ${await held()}`);
  await proxy({ clear: true });

  out.push("-- a second list of the same value, its rows measured, scrolled elsewhere");
  await page.eval(`document.getElementById("measured").scrollTop = 70000 * 26`);
  await until(async () => (await view(page, "measured")) != "nothing" && !(await view(page, "measured")).startsWith("0 "));
  await sleep(1000);
  const m = (await drawn(page, "measured")).filter((r) => r[4]);
  const wants = page.events.filter((e) => e.method == "Network.webSocketFrameSent" && e.params.response.payloadData.includes('"want"')).length;
  await sleep(1000);
  const still = page.events.filter((e) => e.method == "Network.webSocketFrameSent" && e.params.response.payloadData.includes('"want"')).length == wants;
  out.push(`it shows ${m.length} rows from place ${m[0]?.[0] > 40000 ? "past 40,000" : m[0]?.[0]}, and asks for no more while it is still: ${still}; held: ${await held(page, "measured")}`);
  out.push(`the first list, where it was: ${await view()}; held: ${await held()}`);

  out.push("-- the line is cut, and comes back");
  await proxy({ cut: true });
  await sleep(600);
  await act(other, "add", 500035, 100030);
  await act(other, "drop", 0, 6);
  await act(other, "add", 600005, 100031);
  await sleep(400);
  out.push(`while cut, this browser shows: ${await count()} orders; the back end has ${await back("Order.count", {})}`);
  await proxy({ cut: false });
  await until(async () => (await count()) == (await back("Order.count", {})), 15000);
  await until(async () => (await view()).includes("100030"));
  await sleep(500);
  out.push(`back: ${await count()} orders; in view: ${await view()}; held: ${await held()}`);
  out.push(`the other browser: ${await held(other)}`);
  return out;
};
