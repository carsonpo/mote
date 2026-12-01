// The mail extension's library in a page (tests/mail_lib/app.mote): one message parsed on the
// page, in a worker and by the back end, to the same structure byte for byte; then an mbox of
// gigabytes ($MAIL_LIB_DIR/big.mbox, made by tests/mail_lib_make.mjs) picked and read in a worker
// a message at a time, every message parsed, while the tab's memory is watched. The numbers of
// the memory are written to $MAIL_LIB_REPORT.
import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? ''`);
  const press = async (id, ms = 3600000) => {
    const before = await text("said");
    const failedBefore = await text("failed");
    await page.click("#" + id);
    const end = Date.now() + ms;
    while (Date.now() < end) {
      const [said, failed] = [await text("said"), await text("failed")];
      if (failed && failed !== failedBefore) return "failed: " + failed;
      if (said !== before) return said;
      await page.sleep(100);
    }
    return "no answer in time";
  };

  // ---- one message, three places.
  for (const part of (await press("compare", 60000)).split(" | ")) out.push(part);

  // ---- the mbox.
  const dir = process.env.MAIL_LIB_DIR;
  if (!dir) return out;
  const want = JSON.parse(readFileSync(join(dir, "expect.json"), "utf8"));
  await page.setFiles("#choose", [join(dir, "big.mbox")]);
  await press("choose", 20000);
  const pids = async () => {
    const r = await page.browser("SystemInfo.getProcessInfo");
    return (r.result?.processInfo ?? []).filter((p) => p.type === "renderer").map((p) => p.id);
  };
  const rss = (ids) => {
    if (!ids.length) return 0;
    try {
      return execSync(`ps -o rss= -p ${ids.join(",")}`).toString().trim().split(/\s+/).reduce((a, b) => a + Number(b), 0) * 1024;
    } catch {
      return 0;
    }
  };
  const ids = await pids();
  const base = rss(ids);
  let peak = base;
  const samples = [];
  let going = true;
  const sampling = (async () => {
    while (going) {
      const now = rss(ids);
      samples.push(now);
      peak = Math.max(peak, now);
      await page.sleep(250);
    }
  })();
  const started = Date.now();
  const said = await press("count");
  const seconds = Math.round((Date.now() - started) / 1000);
  going = false;
  await sampling;
  const mb = (n) => Math.round(n / 1048576);
  const quarters = [0, 1, 2, 3].map((k) => Math.max(0, ...samples.slice(Math.floor((k * samples.length) / 4), Math.floor(((k + 1) * samples.length) / 4))));
  const whole = `read ${want.messages} messages, ${want.parts} parts, check ${want.check}, to ${want.size}`;
  out.push("the mbox: " + (said === whole ? "every message read and parsed, in order, to its end" : said + ` (wanted: ${whole})`));
  const report = `mail_lib: ${(want.size / 1e9).toFixed(2)} GB mbox, ${want.messages} messages, read and parsed in a worker in ${seconds} s; renderer RSS ${mb(base)} MB before, peak ${mb(peak)} MB (${mb(peak - base)} MB more at most, ${ids.length} process(es)); the most in each quarter: ${quarters.map(mb).join(", ")} MB\n`;
  if (process.env.MAIL_LIB_REPORT) writeFileSync(process.env.MAIL_LIB_REPORT, report);
  const [first, , , last] = quarters;
  out.push(`memory: the renderer grew by less than 384 MB: ${ids.length > 0 && peak - base < 384 * 1048576}, and did not climb as it read on: ${last <= first + 64 * 1048576}`);
  return out;
};
