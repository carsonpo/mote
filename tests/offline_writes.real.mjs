// Writes made while the line is down (tests/offline_writes). tests/slowproxy.mjs
// cuts the line: every connection closes with no answer, and the open line
// with it. The writes stay on the page, pending, and go when it is back.
//   A2_PROXY=… A2_BACK=… node tests/real.mjs http://127.0.0.1:5999/ tests/offline_writes.real.mjs
export default async (page) => {
  const out = [];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const at = process.env.A2_PROXY;
  const proxy = (said) => fetch(at + "/__proxy", { method: "POST", body: JSON.stringify(said) }).then((r) => r.json());
  const back = (fn, ...args) => fetch(process.env.A2_BACK + "/rpc/" + fn, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(args) }).then((r) => r.json()).then((r) => r.v);
  const text = (sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? ""`);
  const notes = () => page.eval(`[...document.querySelectorAll(".note .what")].map(n => n.textContent).join(" | ")`);
  const until = async (test, ms = 8000) => {
    for (let i = 0; i < ms / 25; i++) {
      if (await test()) return true;
      await sleep(25);
    }
    return false;
  };
  const add = async (words) => {
    await page.click("#draft");
    await page.type(words);
    await page.key("Enter");
  };
  const kept = () => until(async () => (await notes()) != "" && !(await notes()).includes("pending"));
  const have = async () => (await back("Note.find", {}, { order: "at" })).map((n) => `${n.text} ${n.done ? "done" : "to do"}`).join(" | ");
  await sleep(700);
  // (The page's waits, shortened: between a call's tries, and before kept writes are tried again.)
  await page.eval("self.__motecall = {pauses: [60, 120]}; self.__motewrites = {again: 250}");
  await add("before");
  await kept();
  out.push(`with the line up: ${await notes()}; ${await text("#online")}`);

  out.push("-- the line is cut");
  await proxy({ cut: true });
  await add("one");
  await until(async () => (await text("#online")) == "online false");
  await add("two");
  await add("three");
  await page.click(".note:nth-child(2) .toggle");
  await page.click(".note:nth-child(4) .drop");
  await page.click(".note:nth-child(3) .toggle");
  out.push(`five writes made: ${await notes()}; ${await text("#online")}`);
  await page.click("#greet");
  await until(async () => (await text("#greeting")) != "");
  out.push(`a call to a server fn meanwhile: ${await text("#greeting")}; nothing has failed: ${JSON.stringify(await text("#failure"))}; the back end has: ${await have()}`);
  await sleep(700);
  out.push(`a while later, still kept: ${await notes()}`);

  out.push("-- the line is back");
  await proxy({ cut: false, clear: true });
  await kept();
  await until(async () => (await text("#online")) == "online true");
  out.push(`the page: ${await notes()}; ${await text("#online")}`);
  out.push(`the back end: ${await have()}`);
  const calls = (await proxy({})).seen.filter((one) => one.path.startsWith("/rpc/Note.") && one.path != "/rpc/Note.find");
  out.push(`sent in the order made, each once answered: ${calls.filter((c) => c.did == "passed").map((c) => c.path.slice(10)).join(", ")}`);

  out.push("-- cut again, and more writes than may be kept (three, here; two hundred unless said)");
  await page.eval("self.__motewrites = {again: 250, most: 3}");
  await proxy({ cut: true });
  for (const words of ["four", "five", "six"]) await add(words);
  await until(async () => (await text("#online")) == "online false");
  out.push(`three: ${await notes()}; failure: ${JSON.stringify(await text("#failure"))}`);
  await add("seven");
  await until(async () => (await text("#failure")).includes("offline"));
  out.push(`a fourth: ${await notes()}; failure(add): ${await text("#failure")}`);

  out.push("-- and kept longer than they may be (half a second, here; five minutes unless said)");
  await page.eval("self.__motewrites = {again: 150, age: 500}");
  await page.click(".note .toggle");
  out.push(`a change: ${await notes()}`);
  await until(async () => !(await notes()).includes("pending"));
  out.push(`after it: ${await notes()}`);
  await proxy({ cut: false });
  await until(async () => (await text("#online")) == "online true");
  await sleep(600);
  const rows = await page.eval("({same: __moterows.same, differ: __moterows.differ})");
  out.push(`-- the line back, and all quiet: the page ${await notes()}; the back end ${await have()}; differing from the back end's own: ${rows.differ}`);
  return out;
};
