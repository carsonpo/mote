// A page with an open line to its back end (tests/live/app.mote): a `live`
// list that follows what anyone says, re-asked when its argument changes,
// an event heard, and the line coming back after the back end restarts.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const wait = async (js, n = 100) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); return q(js); };
  const txt = (id) => q(`document.querySelector('#${id}').textContent`);
  const other = (room, who, text) => q(`fetch('/rpc/say',{method:'POST',body:JSON.stringify([${JSON.stringify(room)},${JSON.stringify(who)},${JSON.stringify(text)}])}).then(r=>r.status)`);
  await wait(`document.querySelector('#msgs')?.textContent.startsWith('0 in kitchen')`);
  out.push("on opening: " + await txt("msgs"));
  await q(`(()=>{const e=document.querySelector('#draft');e.value='hello';e.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await q(`document.querySelector('#send').click()`);
  await wait(`document.querySelector('#msgs').textContent.startsWith('1 in')`);
  out.push("after sending: " + await txt("msgs") + "; heard: " + await txt("heard"));
  await other("kitchen", "Grace", "is the kettle on?");
  await wait(`document.querySelector('#msgs').textContent.startsWith('2 in')`);
  out.push("someone else spoke (the page did nothing): " + await txt("msgs") + "; heard: " + await txt("heard"));
  await other("garage", "Linus", "where is the saw");
  await page.sleep(300);
  out.push("someone spoke in another room: here still " + (await txt("msgs")).slice(0, 12) + "; heard: " + await txt("heard"));
  await q(`[...document.querySelectorAll('.room')][1].click()`);
  await wait(`document.querySelector('#msgs').textContent.startsWith('1 in garage')`);
  out.push("the room changed, so the list was asked for again: " + await txt("msgs"));
  await other("garage", "Ada", "on the bench");
  await wait(`document.querySelector('#msgs').textContent.startsWith('2 in garage')`);
  out.push("and it is followed: " + await txt("msgs"));
  out.push("a subscription with the wrong type is refused: " + await q(`new Promise(ok=>{const w=new WebSocket('ws://'+location.host+'/live');w.onopen=()=>w.send(JSON.stringify({t:'sub',id:1,n:'messages',a:[7]}));w.onmessage=e=>{ok(e.data);w.close()}})`));
  // Notifications from the back end.
  const press = async (id, until) => { await q(`document.querySelector('#${id}').click()`); await wait(until, 60); };
  await press("poke", `document.querySelector('#pokewhy').textContent != ''`);
  out.push("a nudge with nobody signed in: " + await txt("pokewhy"));
  await q(`document.querySelector('#signup').click()`); await page.sleep(1200);
  await press("poke", `document.querySelector('#note').textContent != ''`);
  out.push("signed in (the line opens again by itself, as that person), a nudge is heard in the page: " + await txt("note"));
  await press("look", `document.querySelector('#inbox').textContent != ''`);
  out.push("and waits in the inbox: " + await txt("inbox"));
  await press("read", `document.querySelector('#inbox').textContent.includes('/read')`);
  out.push("read: " + await txt("inbox"));
  return out;
};
