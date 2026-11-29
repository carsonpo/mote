// The page of tests/notify/app.mote, in a browser: whether notifications
// are allowed (followed as it changes), what kind of device the page says it is,
// `on notified` with data and only on the devices meant, a push shown by the
// service worker, and a press on it heard by the page (`on notify.opened`).
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const press = async (id) => {
    await q(`document.querySelector('#${id}').click()`);
    await page.sleep(250);
  };
  const settle = async (id, has) => {
    for (let i = 0; i < 80 && !(await text(id)).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  const origin = "http://localhost:5817";
  await q(`navigator.serviceWorker.ready.then(()=>1)`);
  await page.sleep(300);

  out.push("-- notify.allowed(), followed");
  await page.send("Browser.resetPermissions");
  await page.send("Browser.setPermission", { origin, permission: { name: "notifications" }, setting: "prompt" });
  out.push("before anyone is asked: " + (await settle("allowed", "default")));
  await page.send("Browser.setPermission", { origin, permission: { name: "notifications" }, setting: "denied" });
  out.push("the person says no (in the browser's own settings; the page did nothing): " + (await settle("allowed", "denied")));
  await press("local");
  out.push("notify.show then: " + (await settle("why", "not allowed")));
  await page.send("Browser.setPermission", { origin, permission: { name: "notifications" }, setting: "granted" });
  out.push("and then yes: " + (await settle("allowed", "granted")));

  out.push("-- what the page says this device is, and which notes it hears");
  out.push(await text("kind"));
  await press("join");
  await page.sleep(900);
  await press("all");
  out.push("sent to every device: " + (await settle("heard", "a mention")));
  await press("phones");
  await press("desks");
  out.push("one for phones, then one for desks: " + (await settle("heard", "for desks")));
  await press("look");
  out.push("notify.devices() here, where nothing is enabled: " + (await settle("devices", "devices")));
  // The same browser, saying it is a phone (as a phone's browser does).
  await page.send("Emulation.setUserAgentOverride", { userAgent: "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36", userAgentMetadata: { platform: "Android", platformVersion: "14", architecture: "", model: "Pixel", mobile: true } });
  await page.reload();
  await page.sleep(500);
  out.push("a browser that says it is a phone: " + (await settle("kind", "phone")));
  await press("desks");
  await press("phones");
  out.push("one for desks, then one for phones: " + (await settle("heard", "for phones")));

  out.push("-- hashes and the next 02:30, in the page");
  await press("sum");
  out.push(await settle("sums", " "));

  out.push("-- a push, as the service worker shows it");
  const shown = () => q(`navigator.serviceWorker.ready.then(r=>r.getNotifications()).then(ns=>ns.map(n=>n.title+' / '+n.body+' / tag '+JSON.stringify(n.tag)+' / silent '+n.silent+' / kept '+JSON.stringify(n.data)).sort().join(' ; ')||'none')`);
  await page.send("ServiceWorker.enable");
  await page.sleep(200);
  const registration = page.events.filter((e) => e.method == "ServiceWorker.workerRegistrationUpdated").flatMap((e) => e.params.registrations).find((r) => r.scopeURL.startsWith(origin));
  const push = async (data) => {
    await page.send("ServiceWorker.deliverPushMessage", { origin, registrationId: registration.registrationId, data: typeof data == "string" ? data : JSON.stringify(data) });
    await page.sleep(400);
  };
  await push({ id: 41, title: "Ada", body: "lunch?", url: "/#/dm/ada", data: { why: "dm", message: 9 }, tag: "dm-ada", silent: true, renotify: true });
  out.push("what the back end sends: " + (await shown()));
  await push("not json at all");
  await push({ title: "No tag", renotify: true });
  out.push("text that is not JSON, and renotify with no tag (a browser refuses that): " + (await shown()));

  out.push("-- a press on one");
  // (Nothing presses a notification in a headless browser: the service worker is handed the press it would get.)
  const targets = (await page.send("Target.getTargets")).result.targetInfos;
  const worker = targets.find((t) => t.type == "service_worker" && t.url.startsWith(origin));
  const { sessionId } = (await page.send("Target.attachToTarget", { targetId: worker.targetId, flatten: false })).result;
  const pressOn = async (title) => {
    const expression = `registration.getNotifications().then(ns=>{const n=ns.find(n=>n.title==${JSON.stringify(title)});self.dispatchEvent(new NotificationEvent("notificationclick",{notification:n}));return 1})`;
    await page.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression, awaitPromise: true } }) });
    await page.sleep(400);
  };
  await pressOn("Ada");
  out.push("the page is told which: " + (await settle("pressed", "Ada")));
  out.push("and it is closed: " + (await shown()));
  await press("local");
  await page.sleep(300);
  await pressOn("Local");
  out.push("one the page showed itself (notify.show): " + (await settle("pressed", "Local")));

  out.push("-- signing this device up for pushes");
  // (Signing up asks the browser's own push service, over the network: with one in reach the device
  // is the signed-in person's, here, and a phone because the page said so; with none, the page is told why.
  // Either is right, so one line stands for both. And then it is signed off again.)
  await press("enable");
  for (let i = 0; i < 100 && !(await text("enabled")) && !(await text("why")).includes("ush"); i++) await page.sleep(100);
  const mine = () => q(`fetch('/rpc/notify.devices',{method:'POST',body:JSON.stringify([null])}).then(r=>r.json()).then(a=>a.v.length)`);
  if ((await text("enabled")) == "true") {
    const here = await q(`navigator.serviceWorker.ready.then(r=>r.pushManager.getSubscription()).then(s=>fetch('/rpc/notify.devices',{method:'POST',body:JSON.stringify([s.endpoint])})).then(r=>r.json()).then(a=>a.v.map(d=>d.kind+' '+d.here).join())`);
    const kept = await q(`JSON.parse(localStorage.getItem('mote:notify')).kind`);
    const off = await q(`(async()=>{const s=await (await navigator.serviceWorker.ready).pushManager.getSubscription();await fetch('/rpc/notify.forget',{method:'POST',body:JSON.stringify([s.endpoint])});await s.unsubscribe();return 1})()`);
    out.push("notify.enable({kind: \"phone\"}): signed up and listed here as a phone, then signed off; or no push service in reach: " + (here == "phone true" && kept == "phone" && off == 1 && (await mine()) == 0));
  } else {
    out.push("notify.enable({kind: \"phone\"}): signed up and listed here as a phone, then signed off; or no push service in reach: " + ((await text("why")).includes("ush") && (await mine()) == 0));
  }
  return out;
};
