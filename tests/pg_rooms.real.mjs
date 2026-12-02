// A call across three back ends of one program at one Postgres database (tests/pg_rooms/app.mote;
// tests/all.sh real_pg_rooms starts them). Ada's browser is on A (8321), Cy's on C (8323), and
// Bo's reaches B (8322) through "one address" (8325, a plain TCP proxy here, which is pointed at A
// once B is gone). Dee, Eve, Fay, Gus and Hal have no browser: their open lines and calls are
// made here, as any program could. A push service of the test's own (8324) stands for devices.
import net from "node:net";
import http from "node:http";
import { execFileSync } from "node:child_process";

export default async (ada) => {
  const out = [];
  const say = (what, got) => { out.push(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`); if (process.env.RTC_TRACE) console.error(out.at(-1)); };
  const [A, B, C, PUSH, ONE] = [8321, 8322, 8323, 8324, 8325];
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const waitFor = async (page, js, n = 300) => { for (let i = 0; i < n && !(await page.eval(js)); i++) await page.sleep(50); return page.eval(js); };
  const txt = (page, sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? "(not there)"`);
  const press = async (page, id, until, n) => { await page.eval(`document.querySelector('#${id}').click()`); if (until) await waitFor(page, until, n); else await page.sleep(200); };
  const has = (sel, words) => `(document.querySelector(${JSON.stringify(sel)})?.textContent ?? "").includes(${JSON.stringify(words)})`;
  const peers = (page) => page.eval(`[...document.querySelectorAll('.peer .line')].map(e => e.textContent).sort().join(' | ') || '(nobody)'`);
  const count = (n, words) => `[...document.querySelectorAll('.peer .line')].filter(e => e.textContent.includes(${JSON.stringify(words)})).length == ${n}`;
  const psql = (sql) => execFileSync(process.env.PG_PSQL_BIN, [...process.env.PG_PSQL_ARGS.split(" "), "-tAc", sql]).toString().trim();
  const received = async (page) => { await press(page, "measure"); await page.sleep(150); return (await txt(page, "#flow")).split(" ").map((s) => +s.split("/")[0]); };
  // Whether sound from every other member goes up at a page.
  const flowing = async (page, n) => { const a = await received(page); await page.sleep(800); const b = await received(page); return b.length == n && b.every((x, i) => x > a[i]); };

  // ---- One address in front of the back ends: each connection goes to `target`.
  let target = B;
  const held = new Set();
  const one = net.createServer((client) => {
    const up = net.connect(target, "127.0.0.1");
    held.add(client);
    client.pipe(up);
    up.pipe(client);
    const end = () => { client.destroy(); up.destroy(); held.delete(client); };
    client.on("error", end); up.on("error", end); client.on("close", end); up.on("close", end);
  }).listen(ONE, "127.0.0.1");

  // ---- A push service, and the devices it stands for (each push opened as its browser would).
  const b64u = (b) => Buffer.from(b).toString("base64url");
  const cat = (...a) => new Uint8Array(a.flatMap((x) => [...x]));
  const hkdf = async (salt, ikm, info, len) => new Uint8Array(await crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt, info }, await crypto.subtle.importKey("raw", ikm, "HKDF", false, ["deriveBits"]), len * 8));
  const made = new Map();
  const device = async (name) => {
    const pair = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, ["deriveBits"]);
    const pub = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
    const auth = crypto.getRandomValues(new Uint8Array(16));
    made.set(name, { pair, pub, auth });
    return { endpoint: `http://[::1]:${PUSH}/push/${name}`, keys: { p256dh: b64u(pub), auth: b64u(auth) } };
  };
  const opened = async (name, raw) => {
    const { pair, pub, auth } = made.get(name);
    const body = new Uint8Array(raw);
    const salt = body.slice(0, 16), keyLen = body[20], theirs = body.slice(21, 21 + keyLen), sealed = body.slice(21 + keyLen);
    const shared = new Uint8Array(await crypto.subtle.deriveBits({ name: "ECDH", public: await crypto.subtle.importKey("raw", theirs, { name: "ECDH", namedCurve: "P-256" }, false, []) }, pair.privateKey, 256));
    const enc = new TextEncoder();
    const ikm = await hkdf(auth, shared, cat(enc.encode("WebPush: info\0"), pub, theirs), 32);
    const key = await hkdf(salt, ikm, enc.encode("Content-Encoding: aes128gcm\0"), 16);
    const nonce = await hkdf(salt, ikm, enc.encode("Content-Encoding: nonce\0"), 12);
    const plain = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: nonce }, await crypto.subtle.importKey("raw", key, "AES-GCM", false, ["decrypt"]), sealed));
    return JSON.parse(new TextDecoder().decode(plain.slice(0, plain.length - 1)));
  };
  let pushed = [];
  const push = http.createServer((req, res) => {
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", async () => {
      const name = req.url.split("/")[2];
      try { pushed.push({ to: name, ...(await opened(name, Buffer.concat(chunks))) }); } catch (e) { pushed.push({ to: name, unreadable: String(e?.message ?? e) }); }
      res.writeHead(201).end();
    });
  }).listen(PUSH, "::1");
  const reached = async (until) => {
    for (let i = 0; i < 60 && !(until ? pushed.some(until) : pushed.length); i++) await sleep(50);
    await sleep(150);
    const got = pushed.map((p) => p.ring ? `${p.to}: ring ${p.ring.s}${p.ring.room ? " into " + p.ring.room : ""}${p.ring.name ? " from " + p.ring.name : ""}` : `${p.to}: ${p.title ?? ""} ${p.body ?? JSON.stringify(p)}`);
    pushed = [];
    return got.length ? got.join(" | ") : "nothing";
  };

  // ---- People with no browser: a cookie, calls to any back end, and open lines.
  const person = async (name, port) => {
    const p = { port };
    const r = await fetch(`http://localhost:${port}/rpc/auth.signUp`, { method: "POST", body: JSON.stringify([`${name}@example.com`, "correct horse"]) });
    p.cookie = r.headers.get("set-cookie").split(";")[0];
    p.id = (await r.json()).v.id;
    p.call = async (at, fn, args = []) => {
      const r = await fetch(`http://localhost:${at}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: { cookie: p.cookie, origin: `http://localhost:${at}` } });
      const answer = await r.json();
      return r.status == 200 ? answer.v ?? "done" : `${r.status} ${answer.e ?? answer.why}`;
    };
    return p;
  };
  const lineOf = async (who, port) => {
    const ws = new WebSocket(`ws://localhost:${port}/live`, { headers: { cookie: who.cookie, origin: `http://localhost:${port}` } });
    const got = [];
    ws.onmessage = (m) => got.push(JSON.parse(m.data));
    await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
    return {
      ws, got,
      send: (m) => ws.send(JSON.stringify({ t: "rtc", ...m })),
      until: async (test, n = 100) => { for (let i = 0; i < n && !got.some(test); i++) await sleep(30); const i = got.findIndex(test); return i < 0 ? undefined : got.splice(i, 1)[0]; },
    };
  };
  const id = (c) => `${c}`.repeat(16);

  const pages = [];
  try {
    await sleep(300);
    // ---- Three browsers, each on a back end of its own.
    await press(ada, "ada", has("#who", "ada"));
    const bo = await ada.another(`http://localhost:${ONE}/`);
    await press(bo, "bo", has("#who", "bo"));
    const cy = await ada.another(`http://localhost:${C}/`);
    await press(cy, "cy", has("#who", "cy"));
    pages.push(bo, cy);
    for (const page of [ada, bo, cy]) await press(page, "join", has("#state", "joined"));
    for (const page of [ada, bo, cy]) await waitFor(page, count(2, "connected verified true"), 400);
    say("Ada (on A), Bo (on B) and Cy (on C) join one room. Ada sees", await peers(ada));
    say("Bo sees", await peers(bo));
    say("Cy sees", await peers(cy));
    say("the members, as the database has them", psql("select count(*) || ' members, held by ' || count(distinct proc) || ' back ends' from mote_rtc_member where room = 'den'"));
    say("the back ends there are", psql("select count(*) from mote_rtc_proc"));
    say("sound from both others, at each", `${await flowing(ada, 2)}, ${await flowing(bo, 2)}, ${await flowing(cy, 2)}`);
    await press(ada, "wave");
    await waitFor(bo, has("#heard", "ada"));
    await waitFor(cy, has("#heard", "ada"));
    say("Ada sends a message. Bo and Cy hear", `${await txt(bo, "#heard")}, ${await txt(cy, "#heard")}`);

    // ---- `emit` and `notify` reach pages on the other back ends.
    await press(cy, "yell");
    await waitFor(ada, has("#shouted", "cy yells"));
    await waitFor(bo, has("#shouted", "cy yells"));
    say("Cy's call to C emits. Ada (A) and Bo (B) hear", `${await txt(ada, "#shouted")} / ${await txt(bo, "#shouted")}`);
    const gus = await person("gus", B);
    say("Gus enables a device, at C", (await gus.call(C, "notify.register", [await device("gus-phone"), "phone"])).length);
    say("his devices, as A has them", JSON.stringify((await gus.call(A, "notify.devices", [])).map((d) => d.kind)));
    const adaId = await txt(ada, "#mine");
    say("Gus nudges Ada, at B. Her page on A is told", (await gus.call(B, "nudge", [adaId, "hello from gus"])) + " " + (await waitFor(ada, has("#noted", "hello"), 100) && (await txt(ada, "#noted"))));
    await gus.call(A, "nudge", [gus.id, "to myself"]);
    say("Gus nudges himself, at A: his device (enabled at C)", await reached());
    const inbox = await gus.call(C, "notify.inbox", []);
    say("his inbox, read at C", inbox.map((n) => `${n.body} (${n.read ? "read" : "new"})`).join(", "));
    await gus.call(B, "notify.read", [inbox[0].id]);
    say("one marked read at B, read again at A", (await gus.call(A, "notify.inbox", [])).map((n) => `${n.body} (${n.read ? "read" : "new"})`).join(", "));
    say("the inbox and devices are Postgres's", psql("select (select count(*) from mote_inbox) || ' notes, ' || (select count(*) from mote_device) || ' device'"));

    // ---- A note too long for NOTIFY (8000 bytes) goes in a row that the notification names.
    const dee = await person("dee", B);
    const eve = await person("eve", C);
    const deeLine = await lineOf(dee, B);
    const eveLine = await lineOf(eve, C);
    deeLine.send({ o: "join", r: "big", id: id("d"), n: "dee", m: {} });
    await deeLine.until((m) => m.o == "in");
    eveLine.send({ o: "join", r: "big", id: id("e"), n: "eve", m: {} });
    const eveIn = await eveLine.until((m) => m.o == "in");
    say("Eve (on C) joins Dee (on B) in another room: she is told", eveIn.peers.map((p) => p.n).join(", "));
    say("Dee is told", (await deeLine.until((m) => m.o == "peer"))?.p.n);
    const sdp = "v=0 " + "a=candidate:1 1 udp 2122260223 192.0.2.1 50000 typ host ".repeat(600);
    deeLine.send({ o: "sig", r: "big", to: id("e"), d: { sdp: { type: "offer", sdp } } });
    deeLine.send({ o: "sig", r: "big", to: id("e"), d: { candidate: "after it" } });
    const big = await eveLine.until((m) => m.o == "sig" && m.d.sdp);
    const after = await eveLine.until((m) => m.o == "sig" && m.d.candidate);
    say(`an offer of ${sdp.length} bytes from Dee to Eve, then a candidate: Eve is sent`, `${big?.d.sdp.sdp == sdp}, from ${big?.from == id("d") ? "Dee" : big?.from}; then ${after?.d.candidate}`);
    await sleep(200);
    say("the rows that carried it are gone", psql("select count(*) from mote_rtc_note"));
    deeLine.send({ o: "st", r: "big", m: { a: true, v: true } });
    say("what Dee has on, as Eve is told", JSON.stringify((await eveLine.until((m) => m.o == "st"))?.m));
    eveLine.send({ o: "leave", r: "big" });
    say("Eve leaves: Dee is told", JSON.stringify(await deeLine.until((m) => m.o == "gone")));
    deeLine.send({ o: "leave", r: "big" });

    // ---- One id asked for twice at once, on one line (as a page asks as its line opens, and again
    // once it is open): each join waits for the database with notes of its own.
    deeLine.send({ o: "join", r: "twice", id: id("d"), n: "dee", m: {} });
    deeLine.send({ o: "join", r: "twice", id: id("d"), n: "dee", m: {} });
    const firstIn = await deeLine.until((m) => m.o == "in" && m.r == "twice");
    const againIn = await deeLine.until((m) => m.o == "in" && m.r == "twice");
    say("Dee's line asks to join a room twice at once, at B: it is let in", `${!!firstIn}, and again ${!!againIn}`);
    deeLine.send({ o: "leave", r: "twice" });
    await sleep(200);
    say("and once it leaves, the database has it in no room", psql("select count(*) from mote_rtc_member where room = 'twice'"));

    // ---- MOTE_CALL_MAX (4 here) counts the room across back ends.
    const eveFull = await lineOf(eve, C);
    eveFull.send({ o: "join", r: "den", id: id("f"), n: "eve", m: {} });
    say("a fourth joins the room, at C", (await eveFull.until((m) => m.o == "no" || m.o == "in"))?.o);
    const deeFull = await lineOf(dee, B);
    deeFull.send({ o: "join", r: "den", id: id("g"), n: "dee", m: {} });
    say("a fifth tries it, at B", JSON.stringify(await deeFull.until((m) => m.o == "no" || m.o == "in")));
    eveFull.send({ o: "leave", r: "den" });
    await waitFor(ada, `document.querySelectorAll('.peer').length == 2`);
    eveFull.ws.close();
    deeFull.ws.close();

    // ---- Ringing: the line rung is on another back end, or nowhere, and a device.
    const fay = await person("fay", C);
    const fayLine = await lineOf(fay, C);
    const fayOther = await lineOf(fay, B);
    const rung = (page, words) => waitFor(page, has("#rings", words), 100);
    await ada.eval(`(() => { const i = document.querySelector('#targets'); i.value = ${JSON.stringify(fay.id)}; i.dispatchEvent(new Event('input', {bubbles: true})); })()`);
    await press(ada, "ring");
    const r1 = await fayLine.until((m) => m.o == "ring");
    const r1b = await fayOther.until((m) => m.o == "ring");
    await rung(ada, "ringing");
    say("Ada (A) rings Fay, who has lines on C and on B. They ring", `${r1?.n} into ${r1?.r}, ${r1?.u == adaId ? "from Ada's account" : r1?.u}; on B too: ${r1b?.id == r1?.id}; Ada sees ${await txt(ada, "#rings")}`);
    fayLine.send({ o: "decline", r: "den", id: r1.id });
    await rung(ada, "declined");
    say("Fay turns it down on C. Ada sees", await txt(ada, "#rings"));
    say("and her line on B stops ringing", (await fayOther.until((m) => m.o == "unring" && m.id == r1.id))?.s);
    await press(ada, "ring");
    const r2 = await fayLine.until((m) => m.o == "ring");
    await fayOther.until((m) => m.o == "ring");
    fayLine.send({ o: "join", r: "den", id: id("9"), n: "fay", m: {} });
    await rung(ada, "answered");
    say("rung again, she joins from C. Ada sees", await txt(ada, "#rings"));
    say("her other line stops ringing", (await fayOther.until((m) => m.o == "unring" && m.id == r2.id))?.s);
    fayLine.send({ o: "leave", r: "den" });
    await waitFor(ada, count(2, "connected verified true"));
    fayLine.ws.close();
    fayOther.ws.close();
    // (Gus has no open line: a device he enabled at C.)
    await ada.eval(`(() => { const i = document.querySelector('#targets'); i.value = ${JSON.stringify(gus.id)}; i.dispatchEvent(new Event('input', {bubbles: true})); })()`);
    await press(ada, "ring");
    for (let i = 0; i < 60 && !pushed.some((p) => p.ring); i++) await sleep(50);
    const pushedId = pushed.find((p) => p.ring)?.ring.id;
    say("Ada rings Gus, who has no line open anywhere: his device", await reached((p) => p.ring));
    await sleep(2300);
    say("and not offline once every back end has said", await txt(ada, "#rings"));
    say("Gus turns it down from his device, at B", await gus.call(B, "rtc.decline", [pushedId]));
    await rung(ada, "declined");
    say("Ada sees", await txt(ada, "#rings"));
    say("and his device is told it is over", await reached((p) => p.ring?.s == "declined"));
    const hal = await person("hal", C);
    await ada.eval(`(() => { const i = document.querySelector('#targets'); i.value = ${JSON.stringify(hal.id)}; i.dispatchEvent(new Event('input', {bubbles: true})); })()`);
    const t0 = Date.now();
    await press(ada, "ring");
    await rung(ada, "offline");
    say("Hal has no line and no device: offline, once B and C have said", `${await txt(ada, "#rings")}, within ${Date.now() - t0 < 2000 ? "two seconds" : Date.now() - t0 + " ms"}`);

    // ---- A back end dies mid-call. Dee (no browser) is on B too.
    const deeHere = await lineOf(dee, B);
    deeHere.send({ o: "join", r: "den", id: id("d"), n: "dee", m: {} });
    await deeHere.until((m) => m.o == "in");
    await waitFor(ada, `document.querySelectorAll('.peer').length == 3`);
    await waitFor(cy, `document.querySelectorAll('.peer').length == 3`);
    say("Dee joins at B. Ada sees", await peers(ada));
    process.kill(+process.env.ROOMS_B_PID, "SIGKILL");
    const killed = Date.now();
    target = A;
    for (const c of held) c.destroy();
    await waitFor(ada, `document.querySelectorAll('.peer').length == 2`, 600);
    await waitFor(cy, `document.querySelectorAll('.peer').length == 2`, 600);
    say("B is killed (no goodbye; MOTE_CALL_BEAT=1). Dee is gone, for Ada and for Cy", `${await peers(ada)} / ${await peers(cy)}; within ${Date.now() - killed < 8000 ? "eight seconds" : Date.now() - killed + " ms"}`);
    await waitFor(bo, `${has("#state", "joined")} && ${count(2, "connected verified true")}`, 400);
    await sleep(1500);
    say("Bo's page comes back through the one address, now A's, and is let in again as himself", await peers(bo));
    say("Ada and Cy never lost him", `${await peers(ada)} / ${await peers(cy)}`);
    say("sound from both others, at each", `${await flowing(ada, 2)}, ${await flowing(bo, 2)}, ${await flowing(cy, 2)}`);
    say("the members, as the database has them", psql("select count(*) || ' members, held by ' || count(distinct proc) || ' back ends' from mote_rtc_member where room = 'den'"));
    say("the back ends there are", psql("select count(*) from mote_rtc_proc"));
    await press(bo, "wave");
    await waitFor(cy, has("#heard", "bo"));
    say("Bo sends a message. Cy hears", await txt(cy, "#heard"));

    // ---- Leaving.
    await press(cy, "leave");
    await waitFor(ada, `document.querySelectorAll('.peer').length == 1`, 60);
    await waitFor(bo, `document.querySelectorAll('.peer').length == 1`, 60);
    say("Cy leaves. Ada and Bo see, at once", `${await peers(ada)} / ${await peers(bo)}`);
    await press(ada, "leave");
    await press(bo, "leave");
    await sleep(300);
    say("everyone has left: the database's members", psql("select count(*) from mote_rtc_member"));
    deeHere.ws.close();
    deeLine.ws.close();
    eveLine.ws.close();
  } catch (e) {
    out.push("threw: " + (e?.stack ?? e));
  }
  one.close();
  for (const c of held) c.destroy();
  push.close();
  return out;
};
