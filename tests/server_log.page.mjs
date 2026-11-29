// The page of tests/server_log/app.mote in a browser, and the log its back end wrote
// (C1_LOG: the file its standard output went to). Every call the page made is one
// line there, under the id the page was answered with.
import { readFileSync } from "node:fs";

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const settle = async (id, has) => {
    for (let i = 0; i < 80 && !(await text(id)).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  const lines = () =>
    readFileSync(process.env.C1_LOG, "utf8")
      .split("\n")
      .filter((l) => l)
      .map((l) => {
        try {
          return JSON.parse(l);
        } catch {
          return { notJson: l };
        }
      });
  const shape = (l) => Object.keys(l).join(" ");
  // What the page was answered with: the `x-mote-call` of every call it makes, and what it sent.
  await q(`(()=>{const f=window.fetch;window.calls=[];window.fetch=async(u,o)=>{const r=await f(u,o);window.calls.push({url:String(u),sent:o?.headers?.["x-mote-call"]??null,got:r.headers.get("x-mote-call")});return r}})()`);

  out.push("-- a call from the page");
  await page.click("#ask");
  out.push("the page: " + (await settle("said", "hello")));
  const [call] = await q(`window.calls`);
  out.push("it sent an id of 24 hex digits: " + /^[0-9a-f]{24}$/.test(call.sent) + "; it was answered with the same: " + (call.sent == call.got));
  await page.sleep(100);
  const mine = lines().filter((l) => l.id == call.got);
  out.push("the log has " + mine.length + " lines under that id: " + mine.map((l) => `${l.level} ${JSON.stringify(l.msg)}`).join(", "));
  const access = mine.find((l) => l.msg == "call");
  out.push("the call's own line: " + shape(access) + " -> call=" + access.call + " status=" + access.status + " ms is a number: " + (typeof access.ms == "number"));
  out.push("the program's line carries its fields and the call: " + JSON.stringify(mine.find((l) => l.msg == "greeting")?.fields) + " " + mine.find((l) => l.msg == "greeting")?.call);
  out.push("`log(a, b, c)` is one message at info: " + JSON.stringify(mine.find((l) => l.msg.startsWith("plain"))?.msg));
  out.push("log.debug is not written at the default level: " + !lines().some((l) => l.msg == "only at debug"));
  out.push("every line is JSON with a time, a level and a message: " + lines().every((l) => !l.notJson && !isNaN(Date.parse(l.time)) && l.level && typeof l.msg == "string"));
  out.push("a `server start` block's line names the block: " + lines().find((l) => l.msg == "started")?.block);

  out.push("-- a fault");
  await page.click("#bad");
  const told = await settle("failure", "could not be done");
  const id = await text("failure-id");
  out.push("the page is told: " + told.replace(id, "<the id>"));
  out.push("failure(bad)?.id is the id in those words, and the one the answer carried: " + (told.includes(`(id ${id})`) && (await q(`window.calls.at(-1).got`)) == id));
  await page.sleep(100);
  const fault = lines().find((l) => l.id == id && l.msg == "fault");
  out.push("the log has the fault under it: " + shape(fault));
  out.push("  where=" + fault.where + " call=" + fault.call + " words=" + JSON.stringify(fault.words));
  out.push("  the stack names the fn: " + /at breaks \(app\.mote:\d+:\d+\)/.test(fault.stack) + "; the page was told none of it: " + !told.includes("null"));
  out.push("  and the call's line says fault: " + lines().find((l) => l.id == id && l.msg == "call")?.status);

  out.push("-- in the page, log.info and log.warn are the console's");
  const before = page.events.length;
  await page.click("#tell");
  await page.sleep(100);
  out.push(
    page.events
      .slice(before)
      .filter((e) => e.method == "Runtime.consoleAPICalled")
      .map((e) => `${e.params.type}: ${e.params.args.map((a) => a.value ?? JSON.stringify(a.preview?.properties?.map((p) => [p.name, p.value]))).join(" ")}`)
      .join(" | "),
  );
  return out;
};
