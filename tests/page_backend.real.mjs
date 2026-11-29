// What a large chat app asked of a page with a back end, third batch (tests/page_backend/app.mote).
import { spawn } from "node:child_process";

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const press = async (id) => {
    await page.click(`#${id}`);
    await page.sleep(60);
  };
  const until = async (id, has, tries = 200) => {
    for (let i = 0; i < tries && !(await text(id)).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  const logged = () => page.events.filter((e) => e.method == "Runtime.exceptionThrown" || (e.method == "Runtime.consoleAPICalled" && e.params.type == "error")).length;

  out.push("-- on the back end: url, bit operators, for x, i");
  out.push("a webhook's form-encoded body: " + (await until("hooked", "in")));

  out.push("-- net.online: the browser's word and the line to the back end");
  await until("say", "kept 7");
  out.push(`the line is open: ${await text("online")}; ${await text("say")}`);
  await press("ask");
  await until("say", "asked 1");
  out.push("a call: " + (await text("say")));

  process.kill(+process.env.MOTE_SERVER_PID);
  out.push("the back end is stopped: " + (await until("online", "offline")));
  await press("ask");
  await until("say", "asked 2");
  out.push("a call settled with else: " + (await text("say")) + "; errors logged: " + logged());
  await press("send");
  await until("say", "send failed");
  out.push("a call passed on with ?: " + (await text("say")) + "; errors logged: " + logged());

  const server = spawn("bun", ["server/main.js", "--port", "5811"], { cwd: process.env.PAGE_BACKEND_OUT, env: { ...process.env }, stdio: "ignore" });
  out.push("it is started again, and the page finds it by itself: " + (await until("online", "online", 400)) + "; " + (await until("say", "back 1")));
  await press("send");
  await until("say", "sent 1");
  out.push("a call now: " + (await text("say")));

  // The browser itself says there is no network. The page is this machine's own and its line
  // is still open, so that is what it goes by (tests/loopback has the rest).
  await page.send("Network.enable");
  await page.send("Network.emulateNetworkConditions", { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await page.sleep(300);
  out.push("the browser says it has no network, and the line on this machine is open: " + (await text("online")));
  await page.send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  out.push("and that it has one again: " + (await until("online", "online", 400)));
  server.kill();
  return out;
};
