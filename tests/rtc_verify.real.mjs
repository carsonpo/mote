// Calls that prove their connections (tests/rtc_verify/app.mote), and calls only through a relay.
// Ada and Bo are two browsers; between them and the back end stands tests/rtc_verify/relay.mjs,
// which passes the open line on, or sits in the middle of it with Mallory (a third page that
// answers each side as if she were the other), and is a TURN server too.
export default async (ada) => {
  const out = [];
  const say = (what, got) => { out.push(`${what}: ${got}`); if (process.env.RTC_TRACE) console.error(out.at(-1)); };
  const base = `http://localhost:${process.env.RELAY_PORT}`;
  const waitFor = async (page, js, n = 300) => { for (let i = 0; i < n && !(await page.eval(js)); i++) await page.sleep(50); return page.eval(js); };
  const txt = (page, sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? "(not there)"`);
  const press = async (page, id, until, n) => { await page.eval(`document.querySelector('#${id}').click()`); if (until) await waitFor(page, until, n); else await page.sleep(200); };
  const has = (sel, words) => `(document.querySelector(${JSON.stringify(sel)})?.textContent ?? "").includes(${JSON.stringify(words)})`;
  const line = (page) => txt(page, ".peer .line");
  const mode = async (m) => (await fetch(`${base}/mode?m=${m}`)).text();
  const seen = async () => JSON.parse(await (await fetch(`${base}/seen`)).text());
  // Whether what a page has received from the other goes up.
  const received = async (page) => { await press(page, "measure"); await page.sleep(150); return (await txt(page, "#flow")).split(" ")[0] ?? ""; };
  const flowing = async (page) => { const a = +(await received(page)).split("/")[0]; await page.sleep(700); const b = +(await received(page)).split("/")[0]; return b > a; };
  const picture = (page) => waitFor(page, `document.querySelector('.cam')?.videoWidth > 0`, 100);
  const both = async (a, b, until, n) => { await Promise.all([press(ada, a), press(bo, b)]); await Promise.all([waitFor(ada, until, n), waitFor(bo, until, n)]); };
  const leave = async () => { for (const page of [ada, bo]) await press(page, "leave", `!document.querySelector('#state')`); await ada.sleep(300); };
  let bo;
  try {
    await mode("pass");
    await press(ada, "ada", has("#who", "ada"));
    bo = await ada.another(base + "/");
    await press(bo, "bo", has("#who", "bo"));

    // ---- Both hold the room's key: each proves itself to the other, and then the call is as any.
    await both("right", "right", has(".peer .line", "connected verified true"));
    say("both hold the room's key. Ada sees", await line(ada));
    say("Bo sees", await line(bo));
    const [aLocal, aRemote, bLocal, bRemote] = [await txt(ada, ".local"), await txt(ada, ".remote"), await txt(bo, ".local"), await txt(bo, ".remote")];
    say("the fingerprints, as the proof covers them", `${/^sha-256 ([0-9A-F]{2}:){31}[0-9A-F]{2}$/.test(aLocal)}; what Ada has as Bo's is Bo's own: ${aRemote == bLocal}; and the other way: ${bRemote == aLocal}`);
    say("a picture, and sound", `${await picture(bo)}, ${await flowing(ada)}`);
    await press(ada, "wave");
    await waitFor(bo, has("#heard", "ada"));
    say("a message", await txt(bo, "#heard"));
    await leave();

    // ---- One holds another key: neither is shown anything of the other.
    await both("right", "wrong", has(".peer .line", "refused"));
    say("Bo holds another key. Ada sees", `${await line(ada)}: ${await txt(ada, ".peer .error")}`);
    say("Bo sees", `${await line(bo)}: ${await txt(bo, ".peer .error")}`);
    await ada.sleep(1000);
    say("no picture, and nothing measured from a connection that is closed", `${await ada.eval(`document.querySelector('.cam').srcObject == null`)}, ${(await received(ada)) || "(none)"}`);
    await leave();

    // ---- A signalling server in the middle, with no key: the call goes through Mallory, and nobody can tell.
    const mallory = await ada.another(base + "/mallory");
    await mallory.sleep(300);
    await mode("mitm");
    await both("plain", "plain", has(".peer .line", "connected"));
    say("no key, and Mallory in the middle. Ada sees", await line(ada));
    say("Bo sees", await line(bo));
    say("what Ada has as Bo's fingerprint is not Bo's; nor the other way", `${(await txt(ada, ".remote")) != (await txt(bo, ".local"))}, ${(await txt(bo, ".remote")) != (await txt(ada, ".local"))}`);
    await press(ada, "wave");
    await waitFor(bo, has("#heard", "ada"), 100);
    say("Ada waves; Bo hears, through Mallory", `${await txt(bo, "#heard")}; Mallory read it: ${await mallory.eval(`log.some(l => (l.said ?? "").includes("wave"))`)}`);
    await leave();
    await mallory.eval("reset()");

    // ---- The same, with the room's key: both refuse, and nothing was sent to Mallory but the proofs.
    await both("right", "right", has(".peer .line", "refused"));
    say("the room's key, and Mallory in the middle, passing on what each says. Ada sees", `${await line(ada)}: ${await txt(ada, ".peer .error")}`);
    say("Bo sees", `${await line(bo)}: ${await txt(bo, ".peer .error")}`);
    say("what Mallory got over the channels", await mallory.eval(`JSON.stringify([...new Set(log.filter(l => l.said).map(l => Object.keys(JSON.parse(l.said)).join()))])`));
    say("what the offers Mallory got carried", await mallory.eval(`JSON.stringify([...new Set(log.filter(l => l.sdp).map(l => l.media))])`));
    await ada.sleep(1500);
    say("and a while later, still", `${await line(ada)} / ${await line(bo)}`);
    await leave();
    await mallory.eval("reset()");

    // ---- Mallory passes nothing on: nobody's proof comes, and after ten seconds both refuse.
    await mode("drop");
    const t = Date.now();
    await both("right", "right", has(".peer .line", "refused"), 400);
    say("the room's key, and Mallory in the middle keeping the proofs. Ada sees", `${await line(ada)}: ${await txt(ada, ".peer .error")}`);
    say("Bo sees", `${await line(bo)}: ${await txt(bo, ".peer .error")}`);
    say("after ten seconds or so", Math.abs(Date.now() - t - 10000) < 6000);
    await leave();
    await mallory.eval("reset()");
    await mode("pass");

    // ---- Only through the relay: no other candidate is gathered, and the sound crosses the TURN server.
    await seen();
    await both("relay", "relay", has(".peer .line", "connected verified true"));
    say("both only through a relay. Ada sees", await line(ada));
    await ada.sleep(500);
    say("sound and pictures", `${await flowing(ada)}, ${await flowing(bo)}, ${await picture(ada)}`);
    const [ma, mb] = [await received(ada), await received(bo)];
    say("each side's connection goes from its relay", `${ma.split("/")[3]}, ${mb.split("/")[3]}`);
    const kinds = await seen();
    say("the candidates the two sent each other", `relay ${kinds.relay > 0}, host ${kinds.host}, srflx ${kinds.srflx}, prflx ${kinds.prflx}`);
    say("and the TURN server relayed it", kinds.relayed > 10000);
    await leave();

    // ---- Relay asked for, and the back end gives no TURN server.
    await mode("noturn");
    await press(ada, "relay", `${has("#why", "rtc")}`);
    say("relay asked for, no TURN server", await txt(ada, "#why"));
    await mode("pass");

    // ---- Ringing: Ada, in the call, offers it to Bo, who is not in the room, over his open line.
    // (Signing up opens each page's line again, as the person: rung before that, Bo is not there to ring.)
    const opened = async () => +(await (await fetch(`${base}/opened`)).text());
    const reopened = async (page, id) => { const was = await opened(); await press(page, id, `document.querySelector('#mine').textContent != ''`); for (let i = 0; i < 200 && (await opened()) == was; i++) await page.sleep(50); };
    await reopened(ada, "upada");
    await reopened(bo, "upbo");
    const boId = await txt(bo, "#mine");
    const named = async () => (await txt(ada, "#rings")).replaceAll(boId, "bo");
    await ada.click("#targets");
    await ada.type(boId);
    await press(ada, "plain", has("#state", "joined"));
    await press(ada, "ring", has("#rings", "ringing"));
    await waitFor(bo, `document.querySelector('.ringing') != null`);
    say("Ada rings Bo. She sees", await named());
    say("Bo's page is offered the call", await txt(bo, ".ringing .what"));
    await bo.eval(`document.querySelector('.ringing .no').click()`);
    await waitFor(ada, has("#rings", "declined"));
    say("he declines. She sees", `${await named()}; his page: ${await bo.eval(`document.querySelectorAll('.ringing').length`)} ringing`);
    await press(ada, "ring", has("#rings", "ringing"));
    await waitFor(bo, `document.querySelector('.ringing') != null`);
    await press(bo, "plain", has("#state", "joined"));
    await waitFor(ada, has("#rings", "answered"));
    await waitFor(bo, `document.querySelector('.ringing') == null`);
    say("rung again, he joins the room: she sees", `${await named()}; his page: ${await bo.eval(`document.querySelectorAll('.ringing').length`)} ringing`);
    await press(bo, "leave", `!document.querySelector('#state')`);
    await press(ada, "ring", has("#rings", "ringing"));
    await waitFor(bo, `document.querySelector('.ringing') != null`);
    await waitFor(ada, has("#rings", "missed"), 200);
    await waitFor(bo, `document.querySelector('.ringing') == null`);
    say("rung, he does nothing (MOTE_RING_TIME, 3 s): she sees", `${await named()}; his page: ${await bo.eval(`document.querySelectorAll('.ringing').length`)} ringing`);
    await press(ada, "ring", has("#rings", "ringing"));
    await waitFor(bo, `document.querySelector('.ringing') != null`);
    await press(ada, "leave", `!document.querySelector('#state')`);
    await waitFor(bo, `document.querySelector('.ringing') == null`);
    say("rung, and Ada leaves before he answers: his page", `${await bo.eval(`document.querySelectorAll('.ringing').length`)} ringing`);
    await ada.eval(`(() => { const i = document.querySelector('#targets'); i.value = 'an-account-with-no-open-line,' + ${JSON.stringify(boId)}; i.dispatchEvent(new Event('input', {bubbles: true})); })()`);
    await bo.close();
    await press(ada, "plain", has("#state", "joined"));
    await press(ada, "ring", `${has("#rings", "offline")} && !${has("#rings", "ringing")}`);
    say("Bo's browser is closed; she rings an account with no open line, and him", await named());
  } catch (e) {
    out.push("threw: " + e.message);
  }
  return out;
};
