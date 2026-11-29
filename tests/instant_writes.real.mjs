// A write that shows at once (tests/instant_writes), on a line made slow by
// tests/slowproxy.mjs: 300 ms each way, so a call's answer is 600 ms away.
// What is looked at is what a person would see: when the row shows, what it
// says while it waits, that its node is the same node when the answer comes.
//   A2_PROXY=http://127.0.0.1:5991 A2_BACK=http://127.0.0.1:5990 A2_WHOLE=http://127.0.0.1:5993 \
//     node tests/real.mjs http://127.0.0.1:5991/ tests/instant_writes.real.mjs
export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const at = process.env.A2_PROXY;
  const proxy = (said, where = at) => fetch(where + "/__proxy", { method: "POST", body: JSON.stringify(said) }).then((r) => r.json());
  // (Asked of the back end itself, round the proxy: what it has now.)
  const back = (fn, ...args) => fetch(process.env.A2_BACK + "/rpc/" + fn, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(args) }).then((r) => r.json()).then((r) => r.v);
  const other = await page.another(at + "/");
  await sleep(900);
  const text = (p, sel) => p.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? ""`);
  const tasks = (p) => p.eval(`[...document.querySelectorAll(".task")].map(n => [".title", ".state", ".pending"].map(s => n.querySelector(s).textContent).join(" ")).join(" | ")`);
  const until = async (test, ms = 4000) => {
    for (let i = 0; i < ms / 25; i++) {
      if (await test()) return true;
      await sleep(25);
    }
    return false;
  };
  const kept = (p = page) => until(async () => !(await tasks(p)).includes("pending"));
  const calls = async (name) => (await proxy({})).seen.filter((one) => one.path == "/rpc/" + name);
  const enter = async (p, sel, words) => {
    await p.click(sel);
    await p.type(words);
    await p.key("Enter");
  };

  // Seen from inside the page: when Enter went down, and when a row came into the list.
  await page.eval(`(() => {
    self.__t = {};
    addEventListener("keydown", e => { if (e.key == "Enter") __t.down = performance.now() }, true);
    new MutationObserver(() => { __t.shown ??= performance.now() }).observe(document.querySelector("#all"), {childList: true});
  })()`);
  await proxy({ up: 300, down: 300 });

  out.push("-- a row added: there before the back end has heard of it");
  await enter(page, "#draft", "plane");
  const took = await page.eval("__t.shown - __t.down");
  out.push(`shown in the same frame as the key: ${took < 17}; the row: ${await tasks(page)}`);
  out.push(`the draft is cleared: ${JSON.stringify(await page.eval("document.querySelector('#draft').value"))}; the action went on: ${await text(page, "#log")}`);
  out.push(`open and any done, at once: ${await text(page, "#counts")}; its row is dimmed: ${await page.eval("getComputedStyle(document.querySelector('.task')).opacity")}`);
  out.push(`the back end's answer is still on its way: ${(await calls("Task.add"))[0]?.did}; the other browser shows: ${JSON.stringify(await tasks(other))}`);
  // While it waits: its node is marked, and something is typed into a field inside the row.
  await page.eval("document.querySelector('.task').__mine = 1");
  await page.click(".task .memo");
  await page.type("abc");
  out.push(`still pending while a memo is typed in its row: ${(await tasks(page)).includes("pending")}`);
  await kept();
  out.push(`answered: ${await tasks(page)}; the call ${(await calls("Task.add"))[0]?.did}`);
  out.push(`the same node: ${await page.eval("document.querySelector('.task').__mine == 1")}; the caret is still in its memo: ${await page.eval("document.activeElement == document.querySelector('.task .memo')")}, which holds ${JSON.stringify(await page.eval("document.querySelector('.task .memo').value"))}; dimmed no more: ${await page.eval("getComputedStyle(document.querySelector('.task')).opacity")}`);
  await until(async () => (await tasks(other)) != "");
  out.push(`the other browser: ${await tasks(other)}`);

  out.push("-- the row's message on the open line before the call's answer, and after it");
  await proxy({ rules: [{ match: "Task.add", late: 500 }] });
  await enter(page, "#draft", "saw");
  await sleep(450);
  out.push(`the line has told of it, the call is ${(await calls("Task.add"))[1]?.did}: ${await tasks(page)}`);
  await kept();
  out.push(`answered: ${await tasks(page)}`);
  await proxy({ hold: true });
  await enter(page, "#draft", "chisel");
  await until(async () => (await calls("Task.add"))[2]?.did == "passed");
  await sleep(60);
  out.push(`the call is answered, the line held: ${await tasks(page)}`);
  await proxy({ hold: false });
  await sleep(500);
  out.push(`the line let go: ${await tasks(page)}`);
  await enter(page, "#draft", "awl");
  await kept();
  out.push(`the other browser has each once: ${(await tasks(other)).split(" | ").map((t) => t.split(" ")[0]).join(", ")}`);

  out.push("-- a list kept to three by title, the newest three not done, a count");
  out.push(`top: ${await text(page, "#top")}; recent: ${await text(page, "#recent")}; ${await text(page, "#counts")}`);

  out.push("-- a row changed");
  await page.eval(`(() => {
    const row = document.querySelector(".task");
    row.__mine = 2;
    self.__states = [];
    new MutationObserver(() => { const s = row.querySelector(".state").textContent; if (__states.at(-1) != s) __states.push(s) }).observe(row, {childList: true, subtree: true, characterData: true});
  })()`);
  await page.click(".task .toggle");
  out.push(`at once: ${(await tasks(page)).split(" | ")[0]}; ${await text(page, "#counts")}; recent: ${await text(page, "#recent")}`);
  await kept();
  out.push(`answered: ${(await tasks(page)).split(" | ")[0]}; the same node: ${await page.eval("document.querySelector('.task').__mine == 2")}`);
  // Twice, quickly: the second waits behind the first, and the row never shows the first again.
  await page.eval("__states.length = 0");
  await page.click(".task .toggle");
  await page.click(".task .toggle");
  out.push(`toggled twice quickly: ${(await tasks(page)).split(" | ")[0]}`);
  await kept();
  await sleep(700);
  out.push(`answered: ${(await tasks(page)).split(" | ")[0]}; what the row said on the way: ${await page.eval("__states.join(', ')")}; calls made: ${(await calls("Task.set")).length}`);
  await page.click(".task .rename");
  out.push(`renamed, at once: top: ${await text(page, "#top")}`);
  await kept();
  await until(async () => (await text(other, "#top")).includes("plane!"));
  await sleep(500);
  out.push(`answered: top: ${await text(page, "#top")}; the other browser: ${await text(other, "#top")}`);

  out.push("-- a row removed");
  await page.click(".task:nth-child(2) .drop");
  out.push(`at once: ${(await tasks(page)).split(" | ").map((t) => t.split(" ")[0]).join(", ")}; top: ${await text(page, "#top")}; recent: ${await text(page, "#recent")}; ${await text(page, "#counts")}`);
  await until(async () => (await calls("Task.del"))[0]?.did == "passed");
  await sleep(700);
  out.push(`answered: ${(await tasks(page)).split(" | ").map((t) => t.split(" ")[0]).join(", ")}; top: ${await text(page, "#top")}; recent: ${await text(page, "#recent")}; ${await text(page, "#counts")}`);

  out.push("-- added and removed before its add was sent: neither is");
  const before = (await calls("Task.add")).length;
  await page.click(".task .toggle");
  await enter(page, "#draft", "ghost");
  out.push(`shown: ${(await tasks(page)).includes("ghost pending") || (await tasks(page)).includes("ghost to do pending")}`);
  await page.click(".task:last-child .drop");
  out.push(`gone: ${!(await tasks(page)).includes("ghost")}`);
  await kept();
  await sleep(700);
  out.push(`adds sent for it: ${(await calls("Task.add")).length - before}; removals: ${(await calls("Task.del")).length - 1}; the back end has a ghost: ${(await back("Task.has", { title: "ghost" }))}`);

  out.push("-- a check fails in the page: nothing shows, nothing is sent");
  await page.click("#draft");
  await page.key("Enter");
  await sleep(60);
  out.push(`the failure: ${await text(page, "#failure")}; rows: ${(await tasks(page)).split(" | ").length}; adds sent: ${(await calls("Task.add")).length - before}`);

  out.push("-- `confirmed` at a call, and in a model: those wait");
  await page.click("#draft");
  await page.type("waits");
  await page.click("#wait");
  await sleep(120);
  out.push(`after 120 ms: shown ${(await tasks(page)).includes("waits")}, the draft still holds ${JSON.stringify(await page.eval("document.querySelector('#draft').value"))}`);
  await until(async () => (await tasks(page)).includes("waits"));
  out.push(`answered: shown ${(await tasks(page)).includes("waits to do kept")}, the draft ${JSON.stringify(await page.eval("document.querySelector('#draft').value"))}`);
  await enter(page, "#order", "two planes");
  await sleep(120);
  out.push(`an Order, after 120 ms: ${JSON.stringify(await text(page, "#orders"))}, its field still holds ${JSON.stringify(await page.eval("document.querySelector('#order').value"))}`);
  await until(async () => (await text(page, "#orders")) != "");
  out.push(`answered: ${await text(page, "#orders")}`);

  out.push("-- a row that names who wrote it and a task, in a list that follows both");
  await page.click("#join");
  await until(async () => (await page.eval("document.cookie.length >= 0")) && (await back("Person.count", {})) == 1);
  await sleep(1500);
  await page.click("#said");
  await page.type("sharpen it");
  await page.click(".task .remark");
  out.push(`at once: ${await text(page, ".remarked")}`);
  await until(async () => !(await text(page, ".remarked")).includes("pending"));
  out.push(`answered: ${await text(page, ".remarked")}; the other browser: ${await text(other, ".remarked")}`);

  out.push("-- when all is quiet");
  await sleep(900);
  const titles = (rows) => rows.map((t) => t.title).join(", ");
  const same = async (p) =>
    (await p.eval(`[...document.querySelectorAll(".task .title")].map(n => n.textContent).join(", ")`)) == titles(await back("Task.find", {}, { order: "at" })) &&
    (await text(p, "#top")) == titles(await back("Task.find", {}, { order: "title", limit: 3 })) &&
    (await text(p, "#recent")) == titles(await back("Task.find", { done: false }, { order: "at", last: 3 })) &&
    (await text(p, "#counts")) == `open ${await back("Task.count", { done: false })}, any done ${await back("Task.has", { done: true })}`;
  out.push(`every list is what the back end has: here ${await same(page)}, in the other browser ${await same(other)}`);
  for (const [name, p] of [["here", page], ["the other browser", other]]) {
    const rows = await p.eval("({rows: __moterows.rows, same: __moterows.same, differ: __moterows.differ})");
    out.push(`${name}: values held against the back end's own (MOTE_ROWS_CHECK): some were ${rows.same > 0}, differing ${rows.differ}`);
  }

  out.push("-- a program that says writes=confirmed");
  const whole = await page.another(process.env.A2_WHOLE + "/");
  await sleep(700);
  await proxy({ up: 300, down: 300 }, process.env.A2_WHOLE);
  await enter(whole, "#draft", "slow and sure");
  await sleep(120);
  out.push(`after 120 ms: ${JSON.stringify(await text(whole, ".title"))}, the draft still holds ${JSON.stringify(await whole.eval("document.querySelector('#draft').value"))}`);
  await until(async () => (await text(whole, ".title")) != "");
  out.push(`answered: ${await text(whole, ".title")}; its page carries nothing that shows a write at once: ${!(await (await fetch(process.env.A2_WHOLE + "/")).text()).includes("MW(")}`);
  return out;
};
