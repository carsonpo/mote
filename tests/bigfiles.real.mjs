// Large files a piece at a time (tests/bigfiles/app.mote), against the files
// tests/bigfiles_make.mjs made in $BIGFILES_DIR: a .zip of gigabytes picked unread, its list
// read from its end, its .mbox read a message at a time with the tab's memory watched, stopped
// half way, the page reloaded, the file picked again and the reading gone on with from the
// offset kept; a private file written as it is made and read in a worker, likewise across a
// reload; a .tgz an entry at a time; the page's own files; a part of the file sent with its
// progress; the screen kept on. What the memory came to, in numbers, is written to
// $BIGFILES_REPORT.
import { execSync } from "node:child_process";
import { openSync, readFileSync, readSync, closeSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export default async (page) => {
  const dir = process.env.BIGFILES_DIR;
  const want = JSON.parse(readFileSync(join(dir, "expect.json"), "utf8"));
  const zip = join(dir, "big.zip");
  const tgz = join(dir, "mail.tgz");
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? ''`);
  // A button pressed, and its action seen to its end: what it said (or the failure it ended in).
  const press = async (id, ms = 1200000) => {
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
  const pick = async (id, file) => {
    await page.setFiles("#" + id, [file]);
    for (let i = 0; i < 100 && !(await text("said")).startsWith("chosen"); i++) await page.sleep(50);
    return text("said");
  };

  // What the tab holds: its JavaScript heap, and the resident memory of its renderer (where
  // its workers run too), as the browser names that process.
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
  const heap = async () => (await page.send("Runtime.getHeapUsage")).result?.usedSize ?? 0;
  // Samples taken while `work` runs: the most of each, and the least before it began.
  const watched = async (work) => {
    const ids = await pids();
    const base = { heap: await heap(), rss: rss(ids) };
    const peak = { ...base };
    const samples = [];
    let going = true;
    const sampling = (async () => {
      while (going) {
        const now = { heap: await heap().catch(() => 0), rss: rss(ids) };
        samples.push(now.rss);
        peak.heap = Math.max(peak.heap, now.heap);
        peak.rss = Math.max(peak.rss, now.rss);
        await page.sleep(200);
      }
    })();
    const said = await work();
    going = false;
    await sampling;
    // (The most in each quarter of the time it took: flat is no quarter far above the one before.)
    const quarters = [0, 1, 2, 3].map((k) => Math.max(0, ...samples.slice(Math.floor((k * samples.length) / 4), Math.floor(((k + 1) * samples.length) / 4))));
    return { said, base, peak, pids: ids.length, quarters };
  };
  const mb = (n) => Math.round(n / 1048576);
  // (Each hold on the screen the page is given, kept where the steps can see it, from the next load on.)
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: `if (navigator.wakeLock) { const ask = navigator.wakeLock.request.bind(navigator.wakeLock); self.__holds = []; navigator.wakeLock.request = async (t) => { const h = await ask(t); self.__holds.push(h); return h; }; }`,
  });

  // ---- the archive's list, read from its end.
  out.push("picked: " + (await pick("choose", zip)));
  const list = await press("list");
  out.push("list: " + list.replaceAll(String(want.filler), "<filler>").replace(String(want.mbox.size), "<mbox>").replace(String(want.mbox.packed), "<packed>"));
  out.push(`  the mail lies past 2^31: ${want.mailAt > 2 ** 31}; the archive is ${(want.zip / 1e9).toFixed(1)} GB`);

  // ---- half the mail, then a reload, the file picked again, and the rest.
  await press("forget");
  const half = await watched(() => press("readHalf"));
  const stopped = half.said.match(/^stopped at (\d+) after (\d+)$/);
  out.push("half: " + (stopped ? `stopped past half way (${Number(stopped[1]) >= want.mbox.size / 2 && Number(stopped[1]) < want.mbox.size}), after ${Number(stopped[2]) > 0 && Number(stopped[2]) < want.mbox.count ? "some" : stopped[2]} messages` : half.said));
  await page.reload();
  for (let i = 0; i < 50 && !(await q(`!!document.querySelector('#choose')`)); i++) await page.sleep(100);
  out.push("after the reload, picked again: " + (await pick("choose", zip)));
  const rest = await watched(() => press("readMail"));
  out.push("the rest: " + rest.said.replace(`read ${want.mbox.count} messages, check ${want.mbox.check}, to ${want.mbox.size}`, "every message, in order, to the end"));
  await page.send("HeapProfiler.collectGarbage");
  await page.sleep(3000);
  const after = rss(await pids());
  const most = Math.max(half.peak.rss - half.base.rss, rest.peak.rss - rest.base.rss);
  const heapMost = Math.max(half.peak.heap, rest.peak.heap);
  const report = `bigfiles: ${(want.zip / 1e9).toFixed(2)} GB archive, ${mb(want.mbox.size)} MB of mail inflated; renderer RSS ${mb(rest.base.rss)} MB before, peak ${mb(Math.max(half.peak.rss, rest.peak.rss))} MB (${mb(most)} MB more at most, ${half.pids} process(es)), ${mb(after)} MB three seconds after; the most in each quarter of the second read: ${rest.quarters.map(mb).join(", ")} MB; JS heap peak ${mb(heapMost)} MB\n`;
  if (process.env.BIGFILES_REPORT) writeFileSync(process.env.BIGFILES_REPORT, report);
  const [first, , , last] = rest.quarters;
  out.push(`memory: the page's heap stayed under 64 MB: ${heapMost < 64 * 1048576}; the renderer grew by less than 384 MB: ${half.pids > 0 && most < 384 * 1048576}, and did not climb as it read on: ${last <= first + 64 * 1048576}`);

  // ---- a private file, written as it is made, read in a worker, across a reload.
  await press("forget");
  out.push("made: " + (await press("make")));
  out.push("worker, half: " + (await press("readPrivateHalf")).replace(/^stopped at \d+ after \d+$/, "stopped"));
  await page.reload();
  for (let i = 0; i < 50 && !(await q(`!!document.querySelector('#choose')`)); i++) await page.sleep(100);
  const worker = await press("readPrivate");
  const here = await press("readHere");
  out.push("worker, the rest: " + worker);
  out.push("the same on the page: " + here + "; the same: " + (here.replace(/^here/, "") === worker.replace(/^read/, "")));

  // ---- a .tgz, an entry at a time.
  out.push("tgz picked: " + (await pick("chooseTgz", tgz)));
  out.push("tgz: " + (await press("readTgz")).replace(want.tgz.longName, "<the long name>").replace(`${want.tgz.size}: ${want.tgz.count} messages, check ${want.tgz.check}`, "every byte: every message, in order"));

  // ---- the page's own files.
  out.push("own: " + (await press("own")));

  // ---- a part of the picked file sent, with its progress.
  await pick("choose", zip);
  const fd = openSync(zip, "r");
  const b = Buffer.alloc(8000000);
  readSync(fd, b, 0, b.length, 1000);
  closeSync(fd);
  out.push("send: " + (await press("send")).replace(` ${b[0]} ${b[b.length - 1]};`, " <its first and last bytes>;"));
  out.push("send a private file: " + (await press("sendPrivate")));

  // ---- the screen kept on, let go when the page is hidden, and taken again when it is seen.
  // (A browser asks the person first; here it is told yes.)
  const origin = await q("location.origin");
  await page.browser("Browser.grantPermissions", { origin, permissions: ["wakeLockScreen"] });
  const awake = await press("awake", 10000);
  const failedAwake = await text("awakeFailed");
  const holds = () => q(`(self.__holds || []).map(h => h.released ? "let go" : "held").join(", ")`);
  out.push("awake: " + (failedAwake ? "refused: " + failedAwake : awake + "; " + (await holds())));
  // The window minimised hides the page; brought back, it shows it.
  const { windowId } = (await page.send("Browser.getWindowForTarget")).result ?? {};
  await page.browser("Browser.setWindowBounds", { windowId, bounds: { windowState: "minimized" } });
  for (let i = 0; i < 40 && (await q("document.visibilityState")) !== "hidden"; i++) await page.sleep(50);
  out.push(`minimised: this page is ${await q("document.visibilityState")}; ${await holds()}`);
  await page.browser("Browser.setWindowBounds", { windowId, bounds: { windowState: "normal" } });
  for (let i = 0; i < 40 && (await q("document.visibilityState")) !== "visible"; i++) await page.sleep(50);
  for (let i = 0; i < 40 && !(await holds()).endsWith("held"); i++) await page.sleep(50);
  out.push(`brought back: ${await q("document.visibilityState")}; ${await holds()}`);
  await press("asleep", 5000);
  for (let i = 0; i < 40 && (await holds()).endsWith("held"); i++) await page.sleep(50);
  out.push("asleep: " + (await holds()));
  return out;
};
