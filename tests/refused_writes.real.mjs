// A write that showed at once and is refused (tests/refused_writes), on a line
// 400 ms there and back: the row is seen, then taken back; the failure reaches
// `failure(action)`, the `else` beside the write, or `on failure`.
//   A2_PROXY=http://127.0.0.1:5995 A2_BACK=http://127.0.0.1:5994 node tests/real.mjs http://127.0.0.1:5995/ tests/refused_writes.real.mjs
export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const at = process.env.A2_PROXY;
  const proxy = (said) => fetch(at + "/__proxy", { method: "POST", body: JSON.stringify(said) }).then((r) => r.json());
  const back = (fn, ...args) => fetch(process.env.A2_BACK + "/rpc/" + fn, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(args) }).then((r) => r.json()).then((r) => r.v);
  const text = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? ""`);
  const notes = () => page.eval(`[...document.querySelectorAll(".note .what")].map(n => n.textContent).join(" | ")`);
  const draft = () => page.eval("document.querySelector('#draft').value");
  const until = async (test, ms = 4000) => {
    for (let i = 0; i < ms / 25; i++) {
      if (await test()) return true;
      await sleep(25);
    }
    return false;
  };
  const write = async (words, button) => {
    await page.click("#draft");
    await page.type(words);
    await page.click(button);
  };
  await back("seed");
  await back("gate", false);
  await until(async () => (await notes()).split(" | ").length == 3);
  await proxy({ up: 200, down: 200 });

  out.push("-- a rule the page cannot ask: the gate is shut");
  await write("fourth", "#send");
  out.push(`at once: ${await notes()}; ${await text("#count")}; the draft: ${JSON.stringify(await draft())}`);
  await until(async () => (await text("#failure")).trim() != "[] null");
  out.push(`refused: ${await notes()}; ${await text("#count")}`);
  out.push(`failure(send): ${await text("#failure")}; the draft stays as the action left it: ${JSON.stringify(await draft())}`);

  out.push("-- with an `else` beside the write");
  await write("fifth", "#sendor");
  out.push(`at once: ${(await notes()).split(" | ").at(-1)}; the draft: ${JSON.stringify(await draft())}`);
  await until(async () => (await text("#said")) != "");
  out.push(`the handler ran: ${await text("#said")}; it put the words back: ${JSON.stringify(await draft())}; rows: ${(await notes()).split(" | ").length}`);
  await page.eval("document.querySelector('#draft').value = ''; document.querySelector('#draft').dispatchEvent(new Event('input', {bubbles: true}))");

  out.push("-- an action whose failure nothing reads");
  await write("sixth", "#quiet");
  await until(async () => (await text("#heard")) != "");
  out.push(`on failure heard: ${await text("#heard")}; rows: ${(await notes()).split(" | ").length}`);
  await page.eval("self.__heard = document.querySelector('#heard').textContent");

  out.push("-- a change refused: the old values come back");
  await page.click(".note:nth-child(2) .toggle");
  out.push(`at once: ${await notes()}; ${await text("#count")}`);
  await until(async () => (await text("#failure2")) != "");
  out.push(`refused: ${await notes()}; ${await text("#count")}; ${await text("#failure2")}`);

  out.push("-- a removal refused: the row is back in its place");
  await page.eval("document.querySelectorAll('.note')[1].__mine = 1");
  await page.click(".note:nth-child(2) .drop");
  out.push(`at once: ${await notes()}; ${await text("#count")}`);
  await until(async () => (await text("#failure2")).includes("remove"));
  out.push(`refused: ${await notes()}; ${await text("#count")}; ${await text("#failure2")}; its node is a new one, the row having gone: ${await page.eval("document.querySelectorAll('.note')[1].__mine != 1")}`);

  out.push("-- the gate opens; a `before` hook says no, with a kind and data of its own");
  await back("gate", true);
  await write("damn it", "#send");
  out.push(`at once: ${(await notes()).split(" | ").at(-1)}`);
  await until(async () => (await text("#failure")).includes("word"));
  out.push(`refused: rows ${(await notes()).split(" | ").length}; failure(send): ${await text("#failure")}`);
  await write("fourth", "#send");
  await until(async () => (await notes()).includes("fourth to do") && !(await notes()).includes("pending"));
  out.push(`and one that is kept: ${await notes()}; ${await text("#count")}; failure(send): ${await text("#failure")}`);

  out.push("-- a name taken by a row this page does not hold");
  await write("saw", "#label");
  out.push(`at once: ${JSON.stringify(await text("#labels"))}`);
  await until(async () => (await text("#failure2")).includes("taken"));
  out.push(`refused: ${JSON.stringify(await text("#labels"))}; ${await text("#failure2")}`);
  await write("plane", "#label");
  await until(async () => (await text("#labels")) == "plane");
  out.push(`one that is free: ${await text("#labels")}`);

  out.push("-- a row its writer may not read: kept by the back end, and not shown");
  await write("for later", "#memo");
  out.push(`at once: ${JSON.stringify(await text("#memos"))}`);
  await until(async () => (await text("#memos")) == "");
  const told = await page.eval(`fetch("/rpc/Memo.add", {method: "POST", headers: {"content-type": "application/json"}, body: '[{"text":"another"}]'}).then(r => r.json()).then(r => r.u)`);
  out.push(`answered: ${JSON.stringify(await text("#memos"))}; more failures heard: ${(await text("#heard")) != (await page.eval("self.__heard"))}; a write's answer says when its row is not its writer's to read: ${told == 1}`);

  await sleep(800);
  const rows = await page.eval("({same: __moterows.same, differ: __moterows.differ, asked: __moterows.asked})");
  const have = (await back("Note.find", { shelf: "a" }, { order: "at" })).map((n) => `${n.text} ${n.done ? "done" : "to do"}`).join(" | ");
  out.push(`-- when all is quiet: the list is what the back end has: ${have == (await notes())}; values held against the back end's own: some were ${rows.same > 0}, differing ${rows.differ}; asked for whole again after a refusal: ${rows.asked > 0}`);
  return out;
};
