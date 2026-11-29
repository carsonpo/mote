// Drives a Mote page: real taps, keys, holds and swipes, with nothing to wait for by hand.
//
//   import { launch } from "./mote-drive.mjs";
//   const app = await launch("http://localhost:4870");
//   await app.type("draft", "milk", { enter: true });
//   await app.press({ name: "remove", text: "milk" });
//   await app.swipe("card", "left");
//   console.log(await app.read());        // the page as text
//   await app.close();
//
// Every call comes back when the page is at rest (no request out, no timer about to ring,
// nothing moving, nothing drawn for two frames), with what changed: `{settled, changed}`.
// A call made while the page is loading, or going to another page, waits for it. There is
// no sleep to write.
//
// With Puppeteer or Playwright, `attach(page)` gives the same `app` on their page.
//
// No dependencies: Node 22 or Bun, and a Chrome on the machine ($CHROME, or the usual places).
// A thing on the page is named as `mote.read()` shows it: its number (`4`), its `data-mote`
// name ("add"), the words on it ("Add to bag"), or `{name, text, nth, within}`.
import { spawn, execSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const realSleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

function findChrome() {
  const named = process.env.CHROME;
  if (named) return named;
  const places = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  ];
  for (const place of places) if (existsSync(place)) return place;
  for (const name of ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "chrome-headless-shell"]) {
    try {
      const found = execSync(`command -v ${name}`, { stdio: ["ignore", "pipe", "ignore"] }).toString().trim();
      if (found) return found;
    } catch {}
  }
  // (One a test tool put on the machine.)
  try {
    const found = execSync(`find "${process.env.HOME}/Library/Caches/ms-playwright" "${process.env.HOME}/.cache/ms-playwright" -type f -name chrome-headless-shell 2>/dev/null | head -1`).toString().trim();
    if (found) return found;
  } catch {}
  throw new Error("mote-drive: no Chrome was found. Say where one is: CHROME=/path/to/chrome");
}

// One line of the DevTools protocol: `send(method, params, session)` and the events told on it.
async function line(url) {
  const ws = new WebSocket(url);
  await new Promise((ok, no) => {
    ws.onopen = ok;
    ws.onerror = () => no(new Error("mote-drive: could not reach the browser at " + url));
  });
  let id = 0;
  const waiting = new Map();
  const heard = new Set();
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id) {
      const [ok, no, method] = waiting.get(d.id) ?? [];
      waiting.delete(d.id);
      if (d.error) no?.(Object.assign(new Error(`${method}: ${d.error.message}`), { protocol: true }));
      else ok?.(d.result);
    } else for (const hear of heard) hear(d);
  };
  const send = (method, params = {}, sessionId) =>
    new Promise((ok, no) => {
      waiting.set(++id, [ok, no, method]);
      ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
  return { send, on: (hear) => heard.add(hear), close: () => ws.close() };
}

const keyBits = { alt: 1, control: 2, ctrl: 2, meta: 4, cmd: 4, shift: 8 };
const keyNames = {
  enter: [13, "Enter"], backspace: [8, "Backspace"], tab: [9, "Tab"], escape: [27, "Escape"], esc: [27, "Escape"], space: [32, "Space", " "], " ": [32, "Space", " "],
  left: [37, "ArrowLeft"], up: [38, "ArrowUp"], right: [39, "ArrowRight"], down: [40, "ArrowDown"],
  arrowleft: [37, "ArrowLeft"], arrowup: [38, "ArrowUp"], arrowright: [39, "ArrowRight"], arrowdown: [40, "ArrowDown"],
  pageup: [33, "PageUp"], pagedown: [34, "PageDown"], end: [35, "End"], home: [36, "Home"], insert: [45, "Insert"], delete: [46, "Delete"],
};
const keySigns = { "/": [191, "Slash"], ".": [190, "Period"], ",": [188, "Comma"], "-": [189, "Minus"], "=": [187, "Equal"], ";": [186, "Semicolon"], "'": [222, "Quote"], "[": [219, "BracketLeft"], "]": [221, "BracketRight"], "\\": [220, "Backslash"], "`": [192, "Backquote"] };

// A chord ("mod+k", "Shift+ArrowLeft", "Enter") as the protocol's key event.
function keyEvent(chord, apple) {
  const parts = chord === "+" || chord.endsWith("++") ? [...chord.slice(0, -1).split("+").filter(Boolean), "+"] : chord.split("+");
  let name = parts.pop();
  let modifiers = 0;
  for (const held of parts) {
    const bit = held.toLowerCase() === "mod" ? (apple ? 4 : 2) : keyBits[held.toLowerCase()];
    if (!bit) throw new Error(`key("${chord}"): no modifier called ${held} (alt, ctrl, meta, shift, mod)`);
    modifiers |= bit;
  }
  let number, code, key, text;
  const known = keyNames[name.toLowerCase()] ?? (/^f\d\d?$/i.test(name) ? [111 + +name.slice(1), name.toUpperCase()] : undefined);
  if (known) {
    [number, code] = known;
    key = known[2] ?? code;
    if (code === "Enter") text = "\r";
    if (code === "Space" && !modifiers) text = " ";
  } else {
    if ([...name].length !== 1) throw new Error(`key("${chord}"): no key called ${name}`);
    if (modifiers & 8 && /^[a-z]$/.test(name)) name = name.toUpperCase();
    key = name;
    const upper = name.toUpperCase();
    if (/^[A-Z]$/.test(upper)) [number, code] = [upper.charCodeAt(0), "Key" + upper];
    else if (/^[0-9]$/.test(name)) [number, code] = [name.charCodeAt(0), "Digit" + name];
    else [number, code] = keySigns[name] ?? [0, ""];
  }
  return { key, code, windowsVirtualKeyCode: number, nativeVirtualKeyCode: number, modifiers, text };
}

// The `app` over one protocol session. `send(method, params)` reaches the page.
function drive(send, options = {}) {
  const apple = process.platform === "darwin";
  const patience = options.timeout ?? 15000;
  const strict = options.strict !== false;
  const errors = [];
  let held = false;
  let early = "";

  const evaluate = async (expression) => {
    const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) {
      const x = r.exceptionDetails.exception;
      const said = x?.description ?? r.exceptionDetails.text ?? "the page threw";
      // (What the page's `mote` says is a sentence for whoever drives it: no stack.)
      throw Object.assign(new Error(said.startsWith("mote: ") ? said.slice(6).split("\n    at ")[0] : said), { page: true });
    }
    return r.result.value;
  };

  // The page is there and has `mote`: waited for across a load, a reload, or a move to another page.
  const ready = async () => {
    const until = Date.now() + patience;
    let last = "";
    for (;;) {
      try {
        const state = await evaluate(`document.readyState=="complete"&&self.mote?1:self.mote?2:document.readyState=="complete"?3:0`);
        if (state === 1) return;
        last = state === 3 ? "the page has no `mote` (not a Mote page, or one built with agents=off)" : "the page is still loading";
        if (state === 3 && Date.now() > until - patience + 3000) break;
      } catch (e) {
        if (e.page) throw e;
        last = e.message;
      }
      if (Date.now() > until) break;
      await realSleep(20);
    }
    throw new Error("mote-drive: " + last);
  };

  // One of `mote`'s own calls, made in the page.
  const call = async (name, ...given) => {
    await ready();
    const list = given.map((g) => (g === undefined ? "undefined" : JSON.stringify(g))).join(",");
    const path = name.split(".").map((p) => `[${JSON.stringify(p)}]`).join("");
    for (let tries = 0; ; tries++) {
      try {
        return await evaluate(`self.mote${path}(${list})`);
      } catch (e) {
        // (The page went elsewhere under the call: ask the page that came.)
        if (e.page || tries > 3 || !/context|navigat|destroyed|closed/i.test(e.message)) throw e;
        await ready();
      }
    }
  };

  // After real input: the page at rest, and what changed.
  const after = async (opts) => {
    const out = await call("after", opts);
    if (strict && !out.settled && opts?.strict !== false)
      throw new Error("mote-drive: the page did not come to rest; it waits for: " + out.waiting.join(", "));
    return out;
  };

  const mouse = (type, at, more = {}) => send("Input.dispatchMouseEvent", { type, x: at.x, y: at.y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...more });
  const touch = (type, points) => send("Input.dispatchTouchEvent", { type, touchPoints: points.map((p, id) => ({ x: p.x, y: p.y, id })) });
  // Time that a gesture takes: the page's own clock where it is held, the wall's where it is not.
  const pass = (ms) => (ms <= 0 ? null : held ? call("clock.advance", ms) : realSleep(ms));

  // A finger (or the mouse) down at a thing, along `legs` ({x, y} from where it began), and up.
  const gesture = async (target, legs, opts = {}) => {
    const from = await call("where", target);
    const byMouse = opts.mouse === true;
    const ms = opts.ms ?? 160;
    if (byMouse) {
      await mouse("mouseMoved", from, { buttons: 0 });
      await mouse("mousePressed", from);
    } else await touch("touchStart", [from]);
    await pass(opts.hold ?? 0);
    let at = from;
    const steps = Math.max(2, Math.round(ms / 16));
    for (const leg of legs) {
      const start = at;
      const end = { x: from.x + leg.x, y: from.y + leg.y };
      for (let i = 1; i <= steps; i++) {
        at = { x: start.x + ((end.x - start.x) * i) / steps, y: start.y + ((end.y - start.y) * i) / steps };
        await (byMouse ? mouse("mouseMoved", at) : touch("touchMove", [at]));
        await pass(ms / steps / legs.length);
      }
    }
    await pass(opts.rest ?? 0);
    await (byMouse ? mouse("mouseReleased", at) : touch("touchEnd", []));
    return after(opts);
  };

  const app = {
    errors,
    // The page as text; `{changed: true}` only what changed since the last read.
    read: (opts) => call("read", opts),
    changed: () => call("read", { changed: true }),
    find: (target) => call("find", target),
    about: () => call("about"),
    settled: (opts) => call("settled", opts),
    // Waits until the page says those words; gives the line that does.
    see: (words, opts) => call("see", words, opts),

    async press(target, opts) {
      const at = await call("where", target);
      await mouse("mouseMoved", at, { buttons: 0 });
      await mouse("mousePressed", at);
      await mouse("mouseReleased", at);
      return after(opts);
    },
    async tap(target, opts) {
      const at = await call("where", target);
      await touch("touchStart", [at]);
      await touch("touchEnd", []);
      return after(opts);
    },
    async hover(target, opts) {
      await mouse("mouseMoved", await call("where", target), { buttons: 0 });
      return after(opts);
    },
    // Types into a field, in place of what it holds (`{add: true}`: after it; `{enter: true}`: then Enter).
    async type(target, text, opts = {}) {
      const holds = await call("focus", target, { add: opts.add });
      if (!opts.add && holds && text === "") await app.key("Backspace", undefined, { strict: false });
      if (text !== "") await send("Input.insertText", { text: String(text) });
      if (opts.enter) return app.key("Enter", undefined, opts);
      return after(opts);
    },
    async key(chord, target, opts) {
      if (target !== undefined && target !== null) await call("focus", target, { add: true });
      const { text, ...event } = keyEvent(chord, apple);
      const commands = apple && event.modifiers === 4 && event.key === "a" ? ["selectAll"] : [];
      await send("Input.dispatchKeyEvent", { type: text === undefined ? "rawKeyDown" : "keyDown", text, unmodifiedText: text, commands, ...event });
      await send("Input.dispatchKeyEvent", { type: "keyUp", ...event });
      return after(opts);
    },
    check: (target, on, opts) => call("check", target, on, opts),
    pick: (target, option, opts) => call("pick", target, option, opts),
    hold: (target, ms = 600, opts) => gesture(target, [], { ...opts, hold: ms }),
    swipe(target, way, opts = {}) {
      return (async () => {
        const box = await call("where", target);
        const far = opts.by ?? Math.max(80, Math.min(box.width, box.height, 400) * 0.8);
        const to = typeof way === "object" ? way : { left: { x: -far, y: 0 }, right: { x: far, y: 0 }, up: { x: 0, y: -far }, down: { x: 0, y: far } }[way];
        if (!to) throw new Error(`swipe: "${way}" is no way to swipe (left, right, up, down, or {x, y})`);
        return gesture(target, [to], { ms: 120, ...opts });
      })();
    },
    // Drags one thing onto another (or by `{x, y}`), with the mouse; `{touch: true}` with a finger.
    async drag(target, to, opts = {}) {
      let by = to;
      if (typeof to !== "object" || to === null || to.x === undefined) {
        const [a, b] = [await call("where", target), await call("where", to)];
        by = { x: b.x - a.x, y: b.y - a.y };
      }
      return gesture(target, [by], { mouse: !opts.touch, ms: 240, rest: 40, ...opts });
    },
    // Two fingers on a thing, moved apart (`scale` over 1) or together.
    async pinch(target, scale = 2, opts = {}) {
      const c = await call("where", target);
      const start = opts.span ?? 60;
      const steps = 12;
      const at = (d) => [{ x: c.x - d / 2, y: c.y }, { x: c.x + d / 2, y: c.y }];
      await touch("touchStart", at(start));
      for (let i = 1; i <= steps; i++) {
        await touch("touchMove", at(start + ((start * scale - start) * i) / steps));
        await pass((opts.ms ?? 200) / steps);
      }
      await touch("touchEnd", []);
      return after(opts);
    },
    scroll: (target, to, opts) => call("scroll", target, to, opts),
    // To a page of the app, by its path; `open(url)` loads any address whole.
    go: (path, opts) => call("go", path, opts),
    async open(url, opts) {
      const to = /^[a-z]+:/i.test(url) ? url : pathToFileURL(resolve(url)).href;
      // A built app keeps `mote` in a file beside the page, taken when asked for. Here it is
      // put in the page before the page's own first line, so that every timer and request
      // the page makes as it starts is known.
      if (/^https?:/.test(to) && options.early !== false) {
        for (const at of [new URL("mote.js", to), new URL("/mote.js", to)]) {
          const got = await fetch(at).catch(() => null);
          const text = got?.ok ? await got.text() : "";
          if (text.includes("self.mote=")) {
            if (early) await send("Page.removeScriptToEvaluateOnNewDocument", { identifier: early }).catch(() => {});
            early = (await send("Page.addScriptToEvaluateOnNewDocument", { source: `if(!self.mote&&self.top===self){${text}}` })).identifier;
            break;
          }
        }
      }
      const went = await send("Page.navigate", { url: to });
      if (went.errorText) throw new Error(`mote-drive: ${to} could not be opened: ${went.errorText} (is it running?)`);
      return after(opts);
    },
    async reload(opts) {
      held = false;
      await send("Page.reload");
      return after(opts);
    },
    async back(opts) {
      await evaluate("history.back()");
      return after(opts);
    },
    // The page's timers in hand: `advance(ms)` lets that much of the page's time go by at once.
    clock: {
      async hold() {
        held = true;
        return call("clock.hold");
      },
      advance: (ms) => call("clock.advance", ms),
      async release() {
        held = false;
        return call("clock.release");
      },
    },
    // The screen: `size(390, 844, {touch: true})` is a phone.
    async size(width, height, opts = {}) {
      await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: opts.scale ?? 1, mobile: !!opts.touch });
      await send("Emulation.setTouchEmulationEnabled", { enabled: !!opts.touch });
      return after(opts);
    },
    async scheme(dark) {
      await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: dark === false || dark === "light" ? "light" : "dark" }] });
      return after();
    },
    async shot(path) {
      const r = await send("Page.captureScreenshot", { format: "png" });
      if (path) writeFileSync(path, Buffer.from(r.data, "base64"));
      return r.data;
    },
    // Anything else, in the page (an expression; a promise is waited for).
    eval: async (js) => {
      await ready();
      return evaluate(js);
    },
    send,
  };
  return app;
}

async function begin(send, on) {
  await send("Page.enable");
  await send("Runtime.enable");
  // (So that `mote` is there from the page's first moment, and knows of every request it makes.)
  await send("Page.addScriptToEvaluateOnNewDocument", { source: "self.MOTE_AGENT=1" });
  const errors = [];
  on?.((e) => {
    if (e.method === "Runtime.exceptionThrown") errors.push(e.params.exceptionDetails.exception?.description ?? e.params.exceptionDetails.text);
    if (e.method === "Runtime.consoleAPICalled" && e.params.type === "error") errors.push(e.params.args.map((a) => String(a.description ?? a.value).split("\n")[0]).join(" "));
  });
  return errors;
}

// Starts a Chrome and opens `url` (an address, or a built page's file) in it.
//   {phone: true} a phone's screen and fingers · {width, height} · {show: true} a window to watch
//   {timeout} how long a page may take to be there (15 s) · {strict: false} a page that does not
//   come to rest is told in the answer (`settled: false, waiting`) and not thrown
export async function launch(url, options = {}) {
  const chrome = findChrome();
  // A profile of its own, in the temporary folder, gone when the browser is: with the browser's
  // own fetching of components and updates off, which would put hundreds of megabytes in it.
  const profile = mkdtempSync(join(tmpdir(), "mote-drive-"));
  const proc = spawn(chrome, [
    ...(options.show ? [] : ["--headless=new"]), "--no-first-run", "--no-default-browser-check", "--remote-debugging-port=0",
    "--disable-component-update", "--disable-background-networking", "--disable-sync",
    ...(process.env.MOTE_DRIVE_FLAGS ?? "").split(" ").filter(Boolean), ...(options.flags ?? []),
    `--user-data-dir=${profile}`, "about:blank",
  ]);
  const tidy = () => {
    try { proc.kill(); } catch {}
    try { rmSync(profile, { recursive: true, force: true, maxRetries: 3 }); } catch {}
  };
  proc.on("exit", () => { try { rmSync(profile, { recursive: true, force: true, maxRetries: 3 }); } catch {} });
  // (A script that ends without closing, or is stopped, leaves neither the browser nor its profile.)
  process.on("exit", tidy);
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.once(signal, () => { tidy(); process.exit(1); });
  const wsUrl = await new Promise((ok, no) => {
    let said = "";
    proc.stderr.on("data", (d) => {
      said += d;
      const m = said.match(/ws:\/\/[^\s]+/);
      if (m) ok(m[0]);
    });
    proc.on("exit", () => no(new Error("mote-drive: Chrome did not start: " + said.slice(0, 400))));
  });
  const browser = await line(wsUrl);
  const pages = [];
  const openPage = async (address, context) => {
    const { targetId } = await browser.send("Target.createTarget", { url: "about:blank", ...(context ? { browserContextId: context } : {}) });
    const { sessionId } = await browser.send("Target.attachToTarget", { targetId, flatten: true });
    const send = (method, params) => browser.send(method, params, sessionId);
    const hear = new Set();
    browser.on((e) => e.sessionId === sessionId && hear.forEach((h) => h(e)));
    const errors = await begin(send, (h) => hear.add(h));
    const app = drive(send, options);
    app.errors = errors;
    const phone = options.phone;
    await app.send("Emulation.setDeviceMetricsOverride", { width: options.width ?? (phone ? 390 : 1100), height: options.height ?? (phone ? 844 : 760), deviceScaleFactor: 1, mobile: !!phone });
    if (phone) await app.send("Emulation.setTouchEmulationEnabled", { enabled: true });
    // Another tab of this browser; `{fresh: true}` one with cookies of its own (another person).
    app.another = async (other = address, opts = {}) => openPage(other, opts.fresh ? (await browser.send("Target.createBrowserContext")).browserContextId : context);
    app.close = async () => {
      pages.splice(pages.indexOf(app), 1);
      await browser.send("Target.closeTarget", { targetId }).catch(() => {});
      if (!pages.length) {
        browser.close();
        proc.kill();
      }
    };
    pages.push(app);
    if (address) await app.open(address);
    return app;
  };
  return openPage(url);
}

// The same `app` on a page of Puppeteer's or Playwright's (Chromium).
export async function attach(page, options = {}) {
  const session = page.createCDPSession ? await page.createCDPSession() : page.target ? await page.target().createCDPSession() : await page.context().newCDPSession(page);
  const send = (method, params) => session.send(method, params ?? {});
  const hear = new Set();
  for (const name of ["Runtime.exceptionThrown", "Runtime.consoleAPICalled"]) session.on?.(name, (params) => hear.forEach((h) => h({ method: name, params })));
  const errors = await begin(send, (h) => hear.add(h));
  await send("Runtime.evaluate", { expression: "self.MOTE_AGENT=1" });
  const app = drive(send, options);
  app.errors = errors;
  return app;
}
