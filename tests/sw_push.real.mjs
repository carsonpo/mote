// tests/sw_push/app.mote in a full Chrome (the headless shell never shows a notification):
// a push sealed to a key kept in IndexedDB, delivered with no page of the app open
// (`ServiceWorker.deliverPushMessage`: the browser's own push event, without a push service),
// opened by `on push.received` in the service worker and read back with
// `registration.getNotifications()`; the default it shows when the handler shows nothing; a
// press on a button heard by `on notify.opened`; a share posted to the worker, and a link the
// app handles, heard by `on app.handed`; the manifest as the browser reads it. ASK=1: the app
// says `update=ask`, and a `push.js` the server changed is not taken (OUT: the built folder).
import { readFileSync, writeFileSync } from "node:fs";

export default async (app) => {
  const out = [];
  const page = app;
  const origin = new URL(await page.eval("location.href")).origin;
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const settle = async (id, has) => {
    for (let i = 0; i < 100 && !(await text(id).catch(() => "")).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  const press = async (id) => {
    await q(`document.querySelector('#${id}').click()`);
    await page.sleep(150);
  };
  await page.send("Browser.setPermission", { origin, permission: { name: "notifications" }, setting: "granted" });
  await q(`navigator.serviceWorker.ready.then(()=>1)`);
  // (Loaded again, so that the worker holds the page.)
  await page.reload();
  await q(`navigator.serviceWorker.ready.then(()=>1)`);

  // One line to the service worker: what an expression there gives. (A worker that was stopped
  // is another target when it starts again: it is looked for each time.)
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
    inWorker(`registration.getNotifications().then(ns=>ns.map(n=>n.title+' / '+n.body+(n.actions?.length?' / buttons '+n.actions.map(a=>a.action+'='+a.title).join(','):'')+(n.tag?' / tag '+n.tag:'')+' / kept '+JSON.stringify(n.data)).join(' ; ')||'none')`);
  const clear = () => inWorker(`registration.getNotifications().then(ns=>{ns.forEach(n=>n.close());return ns.length})`);

  out.push("-- the device's key, and a note sealed to it");
  await press("setup");
  out.push("key made and kept in IndexedDB: " + (await settle("ready", "ready")));
  await press("seal");
  const sealed = await settle("sealed", "=");
  out.push("sealed, base64: " + (sealed.length > 40 && !sealed.includes("lunch")));
  out.push("the page carries none of the handler: " + !(await q(`document.documentElement.outerHTML.includes("push$received")`)));

  out.push("-- a push, with no page of the app open");
  await page.send("ServiceWorker.enable");
  await page.sleep(300);
  const registration = page.events
    .filter((e) => e.method == "ServiceWorker.workerRegistrationUpdated")
    .flatMap((e) => e.params.registrations)
    .find((r) => r.scopeURL.startsWith(origin));
  // The app's page leaves for no site, and the worker holds none.
  await page.send("Page.navigate", { url: "about:blank" });
  const holds = () => {
    const last = page.events.filter((e) => e.method == "ServiceWorker.workerVersionUpdated").flatMap((e) => e.params.versions).filter((v) => v.scriptURL.startsWith(origin) && v.status == "activated").at(-1);
    return last?.controlledClients?.length ?? 0;
  };
  for (let i = 0; i < 100 && holds(); i++) await page.sleep(50);
  out.push("windows of the app open: " + (await inWorker(`clients.matchAll({type:"window",includeUncontrolled:true}).then(w=>w.length)`)));
  // A push, and what it showed once it is shown. (The worker's `showNotification` is watched from
  // here, over the protocol: Chrome forgets a notification it is still putting on the screen when
  // `getNotifications()` is asked in that moment, so nothing is asked until the browser has said
  // it is shown. A page of the app never asks, and is not in that race.)
  const showsSoFar = () =>
    inWorker(`(()=>{if(self.__shows===undefined){self.__shows=0;const o=registration.showNotification.bind(registration);registration.showNotification=(t,op)=>o(t,op).then(r=>{self.__shows+=1;return r})}return self.__shows})()`);
  const push = async (data) => {
    const before = await showsSoFar();
    await page.send("ServiceWorker.deliverPushMessage", { origin, registrationId: registration.registrationId, data: JSON.stringify(data) });
    for (let i = 0; i < 100 && (await showsSoFar()) <= before; i++) await page.sleep(100);
    await page.sleep(500);
  };
  await push({ id: 3, title: "", body: "", url: "", data: { sealed, why: "message" } });
  out.push("opened in the worker and shown: " + (await shown()));
  // A push whose handler shows nothing, one whose handler fails, and one sealed to another key.
  for (const [why, data] of [
    ["the handler shows nothing", { sealed, why: "nothing" }],
    ["it fails", { sealed, why: "fails" }],
    ["what came was changed on the way", { sealed: sealed.slice(0, -6) + "AAAA==", why: "message" }],
  ]) {
    await clear();
    await push({ data });
    out.push(why + ": " + (await shown()));
  }

  out.push("-- a button pressed, the app's page open");
  await clear();
  await push({ data: { sealed, why: "message" } });
  await page.send("Page.navigate", { url: origin + "/" });
  await page.sleep(500);
  await q(`navigator.serviceWorker.ready.then(()=>1)`);
  const pressOn = (action) =>
    inWorker(`registration.getNotifications().then(ns=>{const n=ns.find(n=>n.title=="New message");if(!n)return "none";self.dispatchEvent(new NotificationEvent("notificationclick",{notification:n,action:${JSON.stringify(action)}}));return "pressed"})`);
  out.push("pressed: " + (await pressOn("archive")));
  out.push("on notify.opened: " + (await settle("opened", "archive")));
  out.push("and it is closed: " + (await shown()));

  out.push("-- a button pressed, no page of the app open");
  await push({ data: { sealed, why: "message" } });
  await page.send("Page.navigate", { url: "about:blank" });
  await page.sleep(300);
  const before = new Set((await page.send("Target.getTargets")).result.targetInfos.map((t) => t.targetId));
  out.push("pressed: " + (await pressOn("reply")));
  await page.sleep(800);
  const opened = (await page.send("Target.getTargets")).result.targetInfos.find((t) => t.type == "page" && !before.has(t.targetId) && t.url.startsWith(origin));
  if (!opened) {
    // (A press made by dispatching the event is not a person's: a browser may refuse it a window.)
    out.push("a window opened for it: no (" + (await inWorker(`clients.openWindow("./").then(()=>"opened",e=>e.name)`)) + ")");
  } else {
    const { sessionId } = (await page.send("Target.attachToTarget", { targetId: opened.targetId, flatten: false })).result;
    let said = "";
    for (let i = 0; i < 60 && !said.includes("reply"); i++) {
      const seen = page.events.length;
      await page.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id: 9000 + i, method: "Runtime.evaluate", params: { expression: "document.querySelector('#opened')?.textContent ?? ''", returnByValue: true } }) });
      await page.sleep(100);
      const answer = page.events.slice(seen).find((e) => e.method == "Target.receivedMessageFromTarget" && JSON.parse(e.params.message).id == 9000 + i);
      said = answer ? JSON.parse(answer.params.message).result?.result?.value ?? "" : "";
    }
    out.push("a window opened for it, and told: " + said);
    await page.send("Target.closeTarget", { targetId: opened.targetId });
  }

  out.push("-- shared into the app (the share target's POST, to the worker)");
  await page.send("Page.navigate", { url: origin + "/" });
  await page.sleep(500);
  await q(`navigator.serviceWorker.ready.then(()=>1)`);
  await q(`(()=>{const f=document.createElement("form");f.method="post";f.enctype="multipart/form-data";f.action="mote-share";
    const add=(n,v)=>{const i=document.createElement("input");i.name=n;i.value=v;f.append(i)};add("title","A trip");add("text","see this");add("url","https://example.com/a");
    const i=document.createElement("input");i.type="file";i.name="files";const d=new DataTransfer();d.items.add(new File(["From: ada@example.com\\r\\nSubject: hi\\r\\n\\r\\nhello"],"note.eml",{type:"message/rfc822"}));i.files=d.files;f.append(i);
    document.body.append(f);f.submit();return 1})()`);
  await page.sleep(600);
  out.push("on app.handed: " + (await settle("handed", "share")));
  out.push("what the address kept: " + (await q("location.search || '(nothing)'")));
  out.push("nothing left behind: " + (await q(`new Promise(ok=>{const r=indexedDB.open("mote:handed",1);r.onsuccess=()=>{const t=r.result.transaction("given").objectStore("given").count();t.onsuccess=()=>ok(t.result)}})`)));

  out.push("-- a mailto: link the app handles");
  await page.send("Page.navigate", { url: origin + "/?mote-link=" + encodeURIComponent("mailto:ada@example.com?subject=hi") });
  await page.sleep(500);
  out.push("on app.handed: " + (await settle("handed", "link")));

  out.push("-- the manifest, as the browser reads it");
  const m = (await page.send("Page.getAppManifest")).result;
  out.push("errors: " + JSON.stringify(m.errors ?? []));
  const said = JSON.parse(m.data);
  for (const k of ["id", "scope", "share_target", "protocol_handlers", "file_handlers", "shortcuts"]) out.push(k + ": " + JSON.stringify(said[k]));
  const parsed = (await page.send("Page.getAppId")).result;
  out.push("the id the browser gives the app: " + (parsed.appId ?? "").replace(origin, "<origin>"));

  if (process.env.ASK) {
    out.push("-- update=ask: a push.js the server changed is not taken");
    // (Another build's handler, as a server that moved on would send it: its button is named otherwise.)
    const file = process.env.OUT + "/push.js";
    writeFileSync(file, readFileSync(file, "utf8").replace('"Archive"', '"Changed"'));
    const seen = page.events.length;
    await q(`navigator.serviceWorker.ready.then(r=>r.update()).then(()=>1,()=>1)`);
    await page.sleep(800);
    // (What became of each new worker the browser tried, as it tells of them.)
    const versions = new Map();
    for (const e of page.events.slice(seen))
      if (e.method == "ServiceWorker.workerVersionUpdated")
        for (const v of e.params.versions) versions.set(v.versionId, [...(versions.get(v.versionId) ?? []), v.status]);
    const turned = [...versions.values()].filter((s) => s.includes("installing") && s.at(-1) == "redundant" && !s.includes("activated"));
    out.push("the browser fetched the new push.js, and the worker made of it was turned away: " + (turned.length > 0));
    out.push("a worker installing or waiting: " + (await q(`navigator.serviceWorker.ready.then(r=>!!(r.installing||r.waiting))`)));
    await clear();
    await page.send("Page.navigate", { url: "about:blank" });
    await page.sleep(300);
    await push({ data: { sealed, why: "message" } });
    out.push("a push still opened by the build's own handler: " + (await shown()));
  }
  await page.send("Page.navigate", { url: origin + "/" });
  await page.sleep(300);
  return out;
};
