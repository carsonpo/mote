// Calls (tests/rtc/app.mote), against its own Bun server. Ada and Bo are two
// browsers (pretend microphones and cameras); Cy is signed in but has no seat
// in the room, "nobody" is not signed in, and Dee has a seat but no browser:
// those three speak to the open line directly, as any program could.
import { spawn } from "node:child_process";
import { createHmac } from "node:crypto";

export default async (ada) => {
  const out = [];
  const say = (what, got) => { out.push(`${what}: ${got}`); if (process.env.RTC_TRACE) console.error(out.at(-1)); };
  const base = "http://localhost:5760";
  const waitFor = async (page, js, n = 200) => { for (let i = 0; i < n && !(await page.eval(js)); i++) await page.sleep(50); return page.eval(js); };
  const txt = (page, sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? "(not there)"`);
  const press = async (page, id, until, n) => { await page.eval(`document.querySelector('#${id}').click()`); if (until) await waitFor(page, until, n); else await page.sleep(200); };
  const has = (sel, words) => `(document.querySelector(${JSON.stringify(sel)})?.textContent ?? "").includes(${JSON.stringify(words)})`;
  const peers = (page) => page.eval(`[...document.querySelectorAll('.peer .line')].map(e => e.textContent).sort().join(' | ') || '(nobody)'`);

  // ---- Someone with no browser: a cookie, and the open line.
  const person = async (name) => {
    const r = await fetch(`${base}/rpc/auth.signUp`, { method: "POST", body: JSON.stringify([`${name}@example.com`, "correct horse"]) });
    return { cookie: r.headers.get("set-cookie").split(";")[0], id: (await r.json()).v.id };
  };
  const rpc = async (who, fn, args) => (await (await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: { cookie: who.cookie } })).json());
  const lineOf = async (who) => {
    const ws = new WebSocket("ws://localhost:5760/live", who ? { headers: { cookie: who.cookie } } : undefined);
    const got = [];
    ws.onmessage = (m) => got.push(JSON.parse(m.data));
    await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
    return { ws, got, send: (m) => ws.send(JSON.stringify({ t: "rtc", ...m })), until: async (test) => { for (let i = 0; i < 100 && !got.some(test); i++) await ada.sleep(30); return got.find(test); } };
  };
  const id = (n) => `${n}`.repeat(16);
  try {

  // ---- The servers a member is given: STUN and TURN from the settings, a TURN password made for an hour.
  const dee = await person("dee");
  await rpc(dee, "sit", ["den", "open sesame"]);
  const deeLine = await lineOf(dee);
  deeLine.send({ o: "join", r: "den", id: id("d"), n: "dee", m: {} });
  const let_in = await deeLine.until((m) => m.o == "in");
  const [stun, turn] = let_in.ice;
  const [ends, forWhom] = turn.username.split(":");
  say("a member alone in the room is let in and told who is there", JSON.stringify(let_in.peers));
  say("the STUN server from MOTE_STUN", JSON.stringify(stun));
  say("the TURN servers from MOTE_TURN", JSON.stringify(turn.urls));
  say("the TURN name is when it ends (an hour on), and who it is for", `${Math.abs(+ends - Date.now() / 1000 - 3600) < 30}, ${forWhom == dee.id ? "her id" : forWhom}; asked again after ${let_in.ttl} s`);
  say("the TURN password is that name signed with MOTE_TURN_SECRET (HMAC-SHA1)", turn.credential == createHmac("sha1", "s3cret-of-the-turn-server").update(turn.username).digest("base64"));
  deeLine.send({ o: "leave", r: "den" });

  // ---- Ada and Bo, each in a browser of their own.
  await press(ada, "ada", `document.querySelector('#who').textContent == 'ada'`);
  await press(ada, "join", has("#why", "rtc"));
  say("Ada, signed in but with no seat, tries to join", await txt(ada, "#why"));
  await press(ada, "seat");
  await press(ada, "join", has("#state", "joined"));
  say("seated, she joins: her call", `${await txt(ada, "#state")}/ ${await txt(ada, "#me")}; with her: ${await peers(ada)}`);
  const bo = await ada.another(base + "/");
  await press(bo, "bo", `document.querySelector('#who').textContent == 'bo'`);
  await press(bo, "seat");

  // ---- The outsiders listen from now on: Cy (his browser's cookie, and a line of his own) and nobody.
  const cys = await ada.another(base + "/");
  await press(cys, "cy", `document.querySelector('#who').textContent == 'cy'`);
  await press(cys, "join", has("#why", "rtc"));
  say("Cy, signed in, with no seat, tries to join from his browser", await txt(cys, "#why"));
  const jar = (await cys.send("Network.getCookies", { urls: [base] })).result.cookies;
  const cyLine = await lineOf({ cookie: jar.map((c) => `${c.name}=${c.value}`).join("; ") });
  const nobodyLine = await lineOf(null);
  for (const l of [cyLine, nobodyLine]) {
    l.send({ o: "join", r: "den", id: id("c"), n: "cy", m: {} });
    l.send({ o: "join", r: "a room nobody is in", id: id("c"), n: "cy", m: {} });
  }

  await press(bo, "join", has("#state", "joined"));
  await waitFor(ada, has("#peers", "connected"));
  await waitFor(bo, has("#peers", "connected"));
  say("Bo joins. Ada sees", await peers(ada));
  say("Bo sees", await peers(bo));

  // ---- Sound is crossing: what each has received goes up.
  const received = async (page) => { await press(page, "measure"); await page.sleep(150); return +(await txt(page, "#flow")).split("/")[0]; };
  const flowing = async (page) => { const a = await received(page); await page.sleep(600); const b = await received(page); return b > a && a >= 0; };
  const flowingAll = async (page) => { const read = async () => { await press(page, "measure"); await page.sleep(150); return (await txt(page, "#flow")).split(" ").map((s) => +s.split("/")[0]); }; const a = await read(); await page.sleep(600); const b = await read(); return b.length == 2 && b.every((n, i) => n > a[i]); };
  await ada.sleep(500);
  say("sound received goes up, at Ada's and at Bo's", `${await flowing(ada)}, ${await flowing(bo)}`);
  await waitFor(ada, has(".speaking", "speaking"), 100);
  say("the pretend microphone beeps: Ada sees Bo", await txt(ada, ".speaking"));
  await press(ada, "list", `document.querySelector('#found').textContent != ''`);
  say("the devices there are to choose from (microphones, cameras)", await txt(ada, "#found"));

  // ---- Mute, a message, a camera turned on mid-call, the screen.
  await press(ada, "mute", has("#me", "mic false"));
  await waitFor(bo, has("#peers", "mic false"));
  say("Ada mutes. Bo sees", await peers(bo));
  await press(ada, "mute", has("#me", "mic true"));
  await waitFor(bo, has("#peers", "mic true"));
  say("and unmutes", await peers(bo));
  await press(ada, "wrong", `document.querySelector('#wrongwhy').textContent != ''`);
  say("Ada asks for a microphone that is not there", await txt(ada, "#wrongwhy"));
  await press(ada, "wave", null);
  await waitFor(bo, has("#heard", "wave"));
  say("Ada sends a message. Bo hears", await txt(bo, "#heard"));
  const showing = (page, sel) => waitFor(page, `document.querySelector(${JSON.stringify(sel)})?.videoWidth > 0`, 200);
  await press(ada, "camera", has("#me", "cam true"));
  await waitFor(bo, has("#peers", "cam true"));
  say("Ada turns her camera on mid-call (the two settle again). Bo sees", `${await peers(bo)}; a picture: ${await showing(bo, ".cam")}; Ada sees her own: ${await showing(ada, "#mine")}`);
  await press(bo, "camera", has("#me", "cam true"));
  say("Bo turns his on too. Ada sees a picture", await showing(ada, ".cam"));
  await press(ada, "share", `${has("#me", "screen true")} || document.querySelector('#sharewhy').textContent != ''`);
  if (await ada.eval(has("#me", "screen true"))) {
    await waitFor(bo, has("#peers", "screen true"));
    say("Ada shares her screen. Bo sees", `${await peers(bo)}; a picture of it: ${await showing(bo, ".screen")}; and still her camera: ${await showing(bo, ".cam")}`);
    await press(ada, "share", has("#me", "screen false"));
    await waitFor(bo, has("#peers", "screen false"));
    say("she stops sharing", `${await peers(bo)}; the screen's picture is gone: ${await bo.eval(`document.querySelector('.screen').srcObject == null`)}`);
    await press(ada, "share", has("#me", "screen true"));
    await waitFor(bo, has("#peers", "screen true"));
    say("and shares again", `a picture: ${await showing(bo, ".screen")}`);
    await press(ada, "share", has("#me", "screen false"));
  } else say("Ada shares her screen", "not here: " + (await txt(ada, "#sharewhy")));
  // ---- Both at once: each has to settle again with the other at the same moment, and one gives way.
  if (await ada.eval(`document.querySelector('#sharewhy').textContent == ''`)) {
    const both = (js) => Promise.all([ada, bo].map((page) => page.eval(js)));
    await both(`document.querySelector('#share').click()`);
    for (const page of [ada, bo]) await waitFor(page, has("#peers", "screen true"));
    say("Ada and Bo share their screens at the same instant. Each sees the other's", `${await showing(ada, ".screen")}, ${await showing(bo, ".screen")}`);
    await both(`document.querySelector('#share').click()`);
    for (const page of [ada, bo]) await waitFor(page, has("#peers", "screen false"));
    say("and stop at the same instant", `${await peers(ada)} / ${await peers(bo)}`);
  }
  say("sound still crosses after all that", `${await flowing(ada)}, ${await flowing(bo)}`);

  // ---- What the outsiders were told, all through.
  for (const l of [cyLine, nobodyLine]) {
    l.send({ o: "sig", r: "den", to: id("a"), d: { sdp: { type: "offer", sdp: "" } } });
    l.send({ o: "st", r: "den", m: { a: true } });
    l.send({ o: "ice", r: "den" });
  }
  await ada.sleep(300);
  say("Cy (signed in, no seat) asked for the busy room and for an empty one, then tried to signal, and was told", JSON.stringify(cyLine.got));
  say("nobody (not signed in) did the same, and was told", JSON.stringify(nobodyLine.got));
  say("and nothing of Cy's reached Ada", await peers(ada));

  // ---- A third comes late: everyone is connected to everyone.
  await press(cys, "seat");
  await press(cys, "join", has("#state", "joined"));
  for (const page of [ada, bo, cys]) await waitFor(page, `[...document.querySelectorAll('.peer .line')].filter(e => e.textContent.includes('connected')).length == 2`);
  say("Cy is given a seat and joins late. Ada sees", await peers(ada));
  say("Bo sees", await peers(bo));
  say("Cy sees", `${await peers(cys)}; Ada's camera: ${await showing(cys, ".cam")}; sound from both: ${await flowingAll(cys)}`);
  await press(cys, "leave");
  await waitFor(ada, `document.querySelectorAll('.peer').length == 1`);
  await waitFor(bo, `document.querySelectorAll('.peer').length == 1`);
  say("Cy leaves. Ada and Bo see", `${await peers(ada)} / ${await peers(bo)}`);

  // ---- The back end goes down and comes back: the call goes on, and the two are let in again.
  process.kill(+process.env.MOTE_SERVER_PID);
  await waitFor(ada, has("#state", "joined"));
  await ada.sleep(700);
  say("the back end is stopped. Ada still has Bo", `${await peers(ada)}; sound: ${await flowing(ada)}`);
  const server = spawn("bun", ["server/main.js", "--port", "5760"], { cwd: process.env.RTC_OUT, env: { ...process.env }, stdio: "ignore" });
  await ada.sleep(2500);
  const again = await lineOf(dee);
  // (Each page's line comes back after a pause of its own: Dee looks until both are there, or ten seconds.)
  let back;
  for (let tries = 0; tries < 20; tries++) {
    again.got.splice(0);
    again.send({ o: "join", r: "den", id: id("d"), n: "dee", m: {} });
    back = await again.until((m) => m.o == "in");
    if ((back?.peers.length ?? 0) >= 2) break;
    again.send({ o: "leave", r: "den" });
    await ada.sleep(500);
  }
  say("it is started again: both are in the room again, as the same two", back.peers.map((p) => p.n).sort().join(", "));
  await waitFor(ada, `document.querySelectorAll('.peer').length == 2`);
  say("Dee joined to look. Ada sees", await peers(ada));
  again.send({ o: "leave", r: "den" });
  await waitFor(ada, `document.querySelectorAll('.peer').length == 1`);
  say("Dee leaves (she never connected); Ada sees, at once", await peers(ada));
  say("Ada and Bo never lost each other", `${await peers(ada)}; sound: ${await flowing(ada)}`);

  // ---- No longer admitted.
  await press(bo, "unseat");
  await waitFor(bo, has("#state", "left"), 200);
  say("Bo's seat is taken away: within the next look he is out", await txt(bo, "#state"));
  await waitFor(ada, `document.querySelectorAll('.peer').length == 0`);
  say("and Ada sees", await peers(ada));

  // ---- Leaving, and vanishing.
  await press(bo, "leave");
  await press(bo, "seat");
  await press(bo, "join", has("#state", "joined"));
  await waitFor(ada, has("#peers", "connected"));
  say("Bo, seated again, joins again", await peers(ada));
  await press(bo, "leave");
  await waitFor(ada, `document.querySelectorAll('.peer').length == 0`, 40);
  say("Bo leaves. Ada sees, at once", await peers(ada));
  await press(bo, "join", has("#state", "joined"));
  await waitFor(ada, has("#peers", "connected"));
  const t = Date.now();
  bo.send("Page.crash");
  await waitFor(ada, `document.querySelectorAll('.peer').length == 0`, 500);
  say("Bo's browser dies with no goodbye. Ada stops showing him", `${await peers(ada)}, within ${Date.now() - t < 20000 ? "twenty seconds" : Math.round((Date.now() - t) / 1000) + " s"}`);
  server.kill();
  } catch (e) {
    out.push("threw: " + e.message);
  }
  return out;
};
