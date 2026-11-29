// The page of tests/stopping/app.mote, in a browser, while its back end is stopped
// (MOTE_SERVER_PID) and another is started in its place (C1_DIST, C1_DATA): the page's
// call still gets its answer, its line is told the back end is going, and it comes back.
import { spawn } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const settle = async (id, has, tries = 100) => {
    for (let i = 0; i < tries && !(await text(id)).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  // What comes down the page's open line, as the browser saw it.
  await page.send("Network.enable");
  await page.reload();
  const frames = () => page.events.filter((e) => e.method == "Network.webSocketFrameReceived").map((e) => e.params.response.payloadData);
  const sockets = () => page.events.filter((e) => e.method == "Network.webSocketCreated").length;

  out.push("the live value, and the line: " + (await settle("now", "100")) + ", online " + (await settle("online", "true")));
  out.push("lines opened so far: " + sockets());
  // A list kept by its rows. What the line carried of it: a list whole (`val`), or one row (`row`).
  const ofList = (from = 0) => frames().slice(from).map((f) => JSON.parse(f)).filter((m) => (m.t == "val" && Array.isArray(m.v)) || m.t == "row").map((m) => m.t);
  await page.click("#mark");
  out.push("a row is added: the page's list is " + JSON.stringify(await settle("marks", "0")) + ", and the line carried: " + ofList().join(", "));
  // A row whose `after` hook breaks: the page has the row all the same, and the back end hears the fault.
  await page.click("#unlucky");
  out.push("a row whose `after` hook breaks is in the page's list: " + JSON.stringify(await settle("marks", "0 13")));
  const faults = process.env.C1_DATA + "/faults.txt";
  for (let i = 0; i < 100 && !existsSync(faults); i++) await page.sleep(20);
  out.push("`server on failure` heard: " + (existsSync(faults) ? readFileSync(faults, "utf8").trim() : "nothing"));
  const before = frames().length;
  await page.click("#ask");
  await page.sleep(300);
  process.kill(+process.env.MOTE_SERVER_PID, "SIGTERM");
  const asked = Date.now();
  out.push("the call that was being answered when the back end was told to stop: " + (await settle("said", "after")) + " (failure: " + JSON.stringify(await text("failure")) + ")");
  for (let i = 0; i < 60 && !frames().some((f) => f.includes('"bye"')); i++) await page.sleep(50);
  out.push("the line was told (MOTE_BYE_MS=3000 here): " + frames().find((f) => f.includes('"bye"')));
  out.push("and the page knows it has no line: online " + (await settle("online", "false")));

  // Another back end takes its place, as a deploy's would.
  const next = spawn("bun", ["server/main.js", "--port", "5962"], { cwd: process.env.C1_DIST, env: { ...process.env, MOTE_DATA: process.env.C1_DATA, MOTE_BYE_MS: undefined }, stdio: "ignore" });
  let third = null;
  try {
    out.push("with a back end there again, the page comes back by itself: online " + (await settle("online", "true", 300)));
    const took = Date.now() - asked;
    out.push("after a random part of the three seconds it was given (or its usual pauses, if the new one was not up yet), not at once and not never: " + (took > 300 && took < 14000));
    out.push("lines opened in all: " + sockets());
    await page.click("#again");
    out.push("and its live value is asked of the new one: " + (await settle("now", "101")));
    await page.click("#mark");
    out.push("its list too: " + JSON.stringify(await settle("marks", "0 1 13")) + "; since it was told the back end was going the line carried, of the list: " + ofList(before).join(", ") + " (whole from the new back end, then the row)");
    // The first was started with MOTE_BYE_MS=3000 (tests/all.sh); that one with none: a second.
    const told = frames().length;
    const gone = new Promise((ok) => next.on("exit", ok));
    next.kill("SIGTERM");
    for (let i = 0; i < 60 && !frames().slice(told).some((f) => f.includes('"bye"')); i++) await page.sleep(50);
    out.push("a back end started with no MOTE_BYE_MS tells its pages: " + frames().slice(told).find((f) => f.includes('"bye"')));
    await gone;
    await settle("online", "false");
    third = spawn("bun", ["server/main.js", "--port", "5962"], { cwd: process.env.C1_DIST, env: { ...process.env, MOTE_DATA: process.env.C1_DATA }, stdio: "ignore" });
    out.push("and the page comes back to the next: online " + (await settle("online", "true", 300)));
  } finally {
    next.kill("SIGTERM");
    third?.kill("SIGTERM");
  }
  const errors = page.events.filter((e) => e.method == "Runtime.exceptionThrown" || (e.method == "Runtime.consoleAPICalled" && e.params.type == "error")).length;
  out.push("errors the page logged: " + errors);
  return out;
};
