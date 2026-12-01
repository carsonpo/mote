// tests/rtc_ring_push/app.mote in a full Chrome (the headless shell never shows a notification):
// a ring pushed to the service worker (`ServiceWorker.deliverPushMessage`, the browser's own push
// event) is shown with Answer and Decline, once; Answer brings the page forward and tells it
// (`on rtc.answer`, which joins the room); Decline is the call `rtc.decline`, made by the worker
// with the browser's own session; the ring over closes it, and shows a quiet note of how it ended
// only when no window of the app is in view; the program's own `on notify.opened` never hears a ring.
export default async (page) => {
  const out = [];
  const origin = new URL(await page.eval("location.href")).origin;
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const settle = async (id, has) => {
    for (let i = 0; i < 100 && !(await text(id).catch(() => "")).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  await page.send("Browser.setPermission", { origin, permission: { name: "notifications" }, setting: "granted" });
  await q(`navigator.serviceWorker.ready.then(()=>1)`);
  await page.reload();
  await q(`navigator.serviceWorker.ready.then(()=>1)`);
  await q(`document.querySelector('#upeve').click()`);
  await page.sleep(600);

  let asked = 0;
  const inWorker = async (expression) => {
    for (let tries = 0; tries < 40; tries++) {
      const targets = (await page.send("Target.getTargets")).result.targetInfos;
      const worker = targets.find((t) => t.type == "service_worker" && t.url.startsWith(origin));
      if (!worker) {
        await page.sleep(100);
        continue;
      }
      const { sessionId } = (await page.send("Target.attachToTarget", { targetId: worker.targetId, flatten: false })).result;
      const id = 1000 + ++asked;
      const seen = page.events.length;
      await page.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }) });
      for (let i = 0; i < 100; i++) {
        const answer = page.events.slice(seen).find((e) => e.method == "Target.receivedMessageFromTarget" && JSON.parse(e.params.message).id == id);
        if (answer) {
          await page.send("Target.detachFromTarget", { sessionId });
          const r = JSON.parse(answer.params.message).result;
          if (r?.exceptionDetails) return "threw: " + r.exceptionDetails.exception?.description?.split("\n")[0];
          return r?.result?.value;
        }
        await page.sleep(50);
      }
    }
    return "no service worker";
  };
  const shown = () =>
    inWorker(`registration.getNotifications().then(ns=>ns.map(n=>n.title+' / '+n.body+(n.actions?.length?' / buttons '+n.actions.map(a=>a.action+'='+a.title).join(','):'')+(n.tag?' / tag '+n.tag:'')+(n.requireInteraction?' / until dealt with':'')+(n.silent?' / silent':'')+' / kept '+JSON.stringify(n.data)).join(' ; ')||'none')`);
  // (Each `showNotification` of the worker's is counted as it resolves: Chrome forgets one that
  // `getNotifications()` is asked about while it is still being shown.)
  const showsSoFar = () =>
    inWorker(`(()=>{if(self.__shows===undefined){self.__shows=0;const o=registration.showNotification.bind(registration);registration.showNotification=(t,op)=>o(t,op).then(r=>{self.__shows+=1;return r})}return self.__shows})()`);
  await page.send("ServiceWorker.enable");
  await page.sleep(300);
  const registration = page.events
    .filter((e) => e.method == "ServiceWorker.workerRegistrationUpdated")
    .flatMap((e) => e.params.registrations)
    .find((r) => r.scopeURL.startsWith(origin));
  // A push; `shows`: whether it is to show something (else it is given time to do nothing).
  const push = async (data, shows) => {
    const before = await showsSoFar();
    await page.send("ServiceWorker.deliverPushMessage", { origin, registrationId: registration.registrationId, data: JSON.stringify(data) });
    for (let i = 0; i < (shows ? 100 : 8) && (await showsSoFar()) <= before; i++) await page.sleep(100);
    await page.sleep(400);
    return (await showsSoFar()) - before;
  };
  const ring = (id, more = {}) => ({ ring: { id, s: "ringing", room: "den", from: "an-account", name: "Ada", at: 1, url: "/#/call/den", ...more } });
  const pressOn = (tag, action) =>
    inWorker(`registration.getNotifications({tag:${JSON.stringify(tag)}}).then(ns=>{const n=ns[0];if(!n)return "none";self.dispatchEvent(new NotificationEvent("notificationclick",{notification:n,action:${JSON.stringify(action)}}));return "pressed"})`);

  out.push("-- a ring, pushed");
  await push(ring("r1"), true);
  out.push("shown: " + (await shown()));
  out.push("the same ring pushed again shows " + (await push(ring("r1"), false)) + " more: " + (await inWorker(`registration.getNotifications().then(ns=>ns.length)`)) + " shown");

  out.push("-- Answer, the app's page open");
  out.push("pressed: " + (await pressOn("mote-ring:r1", "answer")));
  out.push("on rtc.answer: " + (await settle("answered", "Ada")));
  out.push("and it joins the room: " + (await settle("state", "joined")));
  out.push("the ring's notification is closed: " + (await shown()));
  out.push("on notify.opened heard nothing: " + JSON.stringify(await text("opened")));

  out.push("-- Decline: the call rtc.decline, as the browser's own person");
  await inWorker(`(()=>{self.__asked=[];const f=self.fetch;self.fetch=(u,o)=>f(u,o).then(r=>{self.__asked.push(u+" "+o.body+" "+r.status);return r});return 1})()`);
  await push(ring("r2"), true);
  out.push("pressed: " + (await pressOn("mote-ring:r2", "decline")));
  await page.sleep(500);
  out.push("asked: " + (await inWorker(`self.__asked.join(" ; ")`)));
  out.push("closed: " + (await shown()));
  out.push("on rtc.answer was not told again: " + (await text("answered")));

  out.push("-- the ring over, a window of the app in view");
  await push(ring("r3"), true);
  out.push("then missed: " + (await push({ ring: { id: "r3", s: "missed", name: "Ada" } }, false)) + " shown; " + (await shown()));

  out.push("-- the ring over, no window of the app open");
  await push(ring("r4"), true);
  await page.send("Page.navigate", { url: "about:blank" });
  await page.sleep(500);
  out.push("windows of the app: " + (await inWorker(`clients.matchAll({type:"window",includeUncontrolled:true}).then(w=>w.length)`)));
  await push({ ring: { id: "r4", s: "missed", name: "Ada" } }, true);
  out.push("missed: " + (await shown()));
  await inWorker(`registration.getNotifications().then(ns=>{ns.forEach(n=>n.close());return 1})`);
  await push(ring("r5"), true);
  await push({ ring: { id: "r5", s: "answered", name: "Ada" } }, true);
  out.push("answered elsewhere: " + (await shown()));
  await inWorker(`registration.getNotifications().then(ns=>{ns.forEach(n=>n.close());return 1})`);
  await page.send("Page.navigate", { url: origin + "/" });
  await page.sleep(300);
  return out;
};
