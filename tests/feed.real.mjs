// The feed example served over HTTP: a resource that follows state, a failed
// load, IndexedDB, the private file system, and an action that fails.
const posts = `[...document.querySelectorAll('.post')].map(p=>p.firstChild.textContent+"["+p.lastChild.textContent+"]").join(" | ")`;
const text = (id) => `document.querySelector('#${id}')?.textContent ?? "(absent)"`;

export default async (page) => {
  const out = [];
  const say = async (k, js) => out.push(k + ": " + (await page.eval(js)));
  const tag = async (i) => {
    await page.eval(`document.querySelectorAll('.tag')[${i}].click()`);
    await page.sleep(150);
  };
  await page.sleep(200);
  await say("loaded", posts);
  await say("loading gone", text("loading"));
  await tag(1);
  await say("tag rust", posts);
  await tag(3);
  await say("tag gone: fallback", `document.querySelectorAll('.post').length + " posts"`);
  await say("its failure", text("load-error"));
  await tag(0);
  await say("back to all, failure cleared", text("load-error"));
  await page.eval(`document.querySelectorAll('.post button')[1].click()`);
  await page.sleep(150);
  await say("kept", text("kept"));
  await say("button", posts);
  await page.click("#write");
  await page.sleep(200);
  await say("file written and read", text("note"));
  await say("directory listing", text("report"));
  await page.click("#break");
  await page.sleep(200);
  await say("failed action", text("broken-error"));
  await page.click("#tally");
  await page.sleep(300);
  await say("fn that can fail", text("report"));
  await page.reload();
  await page.sleep(200);
  const both = "`${" + text("kept") + "} / ${" + text("note") + "}`";
  await say("after reload, before restore", both);
  await page.click("#restore");
  await page.sleep(300);
  await say("restored from db and fs", both);
  return out;
};
