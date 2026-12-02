// Drives a built page with real input: trusted clicks and key presses sent
// over the Chrome DevTools Protocol, which dispatch as a person's do
// (microtasks run between listeners; a synthetic `dispatchEvent` does not).
//
//   node tests/real.mjs <page.html or http URL> <steps.mjs>
//
// The steps module default-exports `async (page) => string[]`; `page` has
// click(selector), type(text), key(name: "Escape", "Shift+ArrowLeft", "Mod+k"), eval(js), reload(), shot(png path), close(),
// size(width, height), setFiles(selector, paths) for a file chooser, touch([fingers]) for real
// fingers on it, and send(method, params) for any other protocol command; another(url) opens a second page
// with cookies of its own (another person's browser) and gives its `page`; tab(url) another tab of the same browser;
// browser(method, params) a command to the browser itself (its processes, its permissions).
import { spawn, execSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [file, steps] = process.argv.slice(2);
const chrome =
  process.env.CHROME ||
  execSync(`find "${process.env.HOME}/Library/Caches/ms-playwright" -type f -name chrome-headless-shell | head -1`)
    .toString()
    .trim();
// (The browser's profile is this run's alone, and goes with it.)
const profile = mkdtempSync(join(tmpdir(), "mote-"));
process.on("exit", () => {
  try { proc.kill(); } catch {}
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 3 }); } catch {}
});
const proc = spawn(chrome, [
  "--headless", "--no-sandbox", ...(process.env.GPU ? [] : ["--disable-gpu"]), "--remote-debugging-port=0",
  // (Scrollbars that take no room, as the expectations were recorded: with macOS's "show
  // scrollbars: automatic" a mouse plugged in makes Chrome draw 15px ones, and every width shifts.)
  "--hide-scrollbars",
  // More flags for one test (a pretend camera, say), space-separated (a space inside one is %20).
  ...(process.env.CHROME_FLAGS || "").split(" ").filter(Boolean).map((flag) => flag.replaceAll("%20", " ")),
  `--user-data-dir=${profile}`, "about:blank",
]);
const wsUrl = await new Promise((ok) => {
  let err = "";
  proc.stderr.on("data", (d) => {
    err += d;
    const m = err.match(/ws:\/\/[^\s]+/);
    if (m) ok(m[0]);
  });
});
const port = new URL(wsUrl).port;
const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// One protocol line (to a page, or to the browser itself): its `send`, and the events it was told.
const line = async (url) => {
  const ws = new WebSocket(url);
  await new Promise((ok) => (ws.onopen = ok));
  let id = 0;
  const waiting = new Map();
  const events = [];
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id) waiting.get(d.id)?.(d);
    else events.push(d);
  };
  const send = (method, params = {}) =>
    new Promise((ok) => {
      waiting.set(++id, ok);
      ws.send(JSON.stringify({ id, method, params }));
    });
  return { send, events };
};
// Every page opened, for what each one logged.
const pages = [];
let browserLine;
const open = async (debuggerUrl) => {
const { send, events } = await line(debuggerUrl);
const errors = [];
// The fingers on the glass now, by number: where each is.
const fingers = new Map();
let nextFinger = 0;
const page = {
  async eval(js) {
    const r = await send("Runtime.evaluate", { expression: js, returnByValue: true, awaitPromise: true });
    if (r.result.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description || "eval failed");
    return r.result.result.value;
  },
  async click(sel) {
    const box = await page.eval(
      `(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`,
    );
    for (const type of ["mousePressed", "mouseReleased"])
      await send("Input.dispatchMouseEvent", { type, x: box[0], y: box[1], button: "left", clickCount: 1 });
    await sleep(30);
  },
  async type(text) {
    for (const ch of text) {
      await send("Input.dispatchKeyEvent", { type: "keyDown", text: ch, key: ch });
      await send("Input.dispatchKeyEvent", { type: "keyUp", key: ch });
    }
    await sleep(30);
  },
  // A key by its name ("Escape", "ArrowLeft", "Delete", "a"), with the keys held
  // before it joined by `+`: key("Shift+ArrowLeft"), key("Meta+k"), key("Control+Shift+End").
  // ("Mod" is the command key on Apple's machines and Control elsewhere, as `keys.mod` is.)
  // It is sent as a keyboard sends it: its name, its code, its number and what is held, so the
  // browser acts on it (Escape closes a dialog, an arrow moves the caret, Delete deletes).
  async key(chord) {
    const parts = chord === "+" || chord.endsWith("++") ? [...chord.slice(0, -1).split("+").filter(Boolean), "+"] : chord.split("+");
    let name = parts.pop();
    // (With Shift held a letter's name is its capital, as a keyboard says it.)
    if (parts.some((held) => held.toLowerCase() === "shift") && /^[a-z]$/.test(name)) name = name.toUpperCase();
    const apple = process.platform === "darwin";
    const bit = { alt: 1, control: 2, ctrl: 2, meta: 4, shift: 8, mod: apple ? 4 : 2 };
    let modifiers = 0;
    for (const held of parts) {
      if (!bit[held.toLowerCase()]) throw new Error(`key("${chord}"): no modifier called ${held} (Alt, Control, Meta, Shift, Mod)`);
      modifiers |= bit[held.toLowerCase()];
    }
    const named = {
      Enter: [13, "Enter"], Backspace: [8, "Backspace"], Tab: [9, "Tab"], Escape: [27, "Escape"], " ": [32, "Space"],
      ArrowLeft: [37, "ArrowLeft"], ArrowUp: [38, "ArrowUp"], ArrowRight: [39, "ArrowRight"], ArrowDown: [40, "ArrowDown"],
      PageUp: [33, "PageUp"], PageDown: [34, "PageDown"], End: [35, "End"], Home: [36, "Home"],
      Insert: [45, "Insert"], Delete: [46, "Delete"],
    };
    for (let n = 1; n <= 12; n++) named["F" + n] = [111 + n, "F" + n];
    let [number, code] = named[name] || [];
    let text;
    if (!code) {
      if ([...name].length !== 1) throw new Error(`key("${chord}"): no key called ${name}`);
      // A character: its key on a US keyboard where it has one. (It is pressed, as a shortcut
      // hears it, and types nothing: `type` types.)
      const upper = name.toUpperCase();
      if (/^[A-Z]$/.test(upper)) [number, code] = [upper.charCodeAt(0), "Key" + upper];
      else if (/^[0-9]$/.test(name)) [number, code] = [name.charCodeAt(0), "Digit" + name];
      else [number, code] = { "/": [191, "Slash"], ".": [190, "Period"], ",": [188, "Comma"], "-": [189, "Minus"], "=": [187, "Equal"], ";": [186, "Semicolon"], "'": [222, "Quote"], "[": [219, "BracketLeft"], "]": [221, "BracketRight"], "\\": [220, "Backslash"], "`": [192, "Backquote"] }[name] || [0, ""];
    } else if (name === "Enter") text = "\r";
    // What a Mac does with a key is the system's, and the protocol has to be told it by name.
    const commands = [];
    if (apple) {
      const shift = modifiers & 8 ? "AndModifySelection" : "";
      const act = {
        Home: "moveToBeginningOfLine", End: "moveToEndOfLine", "4:ArrowLeft": "moveToBeginningOfLine", "4:ArrowRight": "moveToEndOfLine",
        "4:ArrowUp": "moveToBeginningOfDocument", "4:ArrowDown": "moveToEndOfDocument", "1:ArrowLeft": "moveWordLeft", "1:ArrowRight": "moveWordRight",
      }[(modifiers & 5 ? (modifiers & 5) + ":" : "") + name];
      if (act) commands.push(act + shift);
      if (modifiers === 4 && name === "a") commands.push("selectAll");
      if (modifiers === 4 && name === "z") commands.push("undo");
      if (modifiers === 12 && name === "Z") commands.push("redo");
    }
    const p = { key: name, code, windowsVirtualKeyCode: number, nativeVirtualKeyCode: number, modifiers };
    await send("Input.dispatchKeyEvent", { type: text === undefined ? "rawKeyDown" : "keyDown", text, unmodifiedText: text, commands, ...p });
    await send("Input.dispatchKeyEvent", { type: "keyUp", ...p });
    await sleep(30);
  },
  // Fingers, as the screen tells of them (the browser scrolls, taps and takes the touch away
  // as it would a person's). Each is a record, and all of them move at once:
  //   {at: "#id" or [x, y]}                 a tap
  //   {at, by: [dx, dy], ms: 150}           a swipe, taking that long (in `steps` moves, 10 unsaid)
  //   {at, by: [[0, 60], [0, -20]]}         one leg after another, each taking `ms`
  //   {at, by, hold: 200}                   it rests that long before it lifts
  //   {at, after: 80}                       it comes down that much later than the call
  //   {at, by, end: "cancel"}               the system takes every touch away (a call comes in)
  //   {at, by, end: "stay"}                 it stays down; a later touch([]) lifts what stayed
  // A selector is its first match's middle; `from: [dx, dy]` moves the place it comes down at.
  async touch(list) {
    const points = () => [...fingers].map(([id, [x, y]]) => ({ x, y, id }));
    // (One that lifts while others stay is left out of the points of a move.)
    const tell = (type) => send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" || type === "touchCancel" ? [] : points() });
    const lift = (ids) => {
      ids.forEach((id) => fingers.delete(id));
      return tell(fingers.size ? "touchMove" : "touchEnd");
    };
    if (!list.length && fingers.size) await lift([...fingers.keys()]);
    // What each finger does, as [when, which, where or how it ends]; then all of it in order of time.
    const acts = [];
    for (const f of list) {
      const id = nextFinger++;
      let [x, y] = f.at;
      if (typeof f.at === "string")
        [x, y] = await page.eval(
          `(()=>{const r=document.querySelector(${JSON.stringify(f.at)}).getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`,
        );
      x += f.from?.[0] ?? 0;
      y += f.from?.[1] ?? 0;
      let when = f.after ?? 0;
      acts.push([when, id, [x, y]]);
      const legs = f.by === undefined ? [] : Array.isArray(f.by[0]) ? f.by : [f.by];
      const steps = f.steps ?? 10;
      for (const [dx, dy] of legs) {
        for (let i = 1; i <= steps; i++) acts.push([(when += (f.ms ?? 150) / steps), id, [x + (dx * i) / steps, y + (dy * i) / steps]]);
        x += dx;
        y += dy;
      }
      acts.push([when + (f.hold ?? 0), id, f.end ?? "up"]);
    }
    acts.sort((a, b) => a[0] - b[0]);
    // (None is waited for until all are sent, or a slow machine would draw every swipe out.)
    const told = [];
    const start = Date.now();
    for (const [when, id, what] of acts) {
      const left = start + when - Date.now();
      if (left > 0) await sleep(left);
      if (what === "stay" || (typeof what === "string" && !fingers.has(id))) continue;
      if (what === "cancel") {
        fingers.clear();
        told.push(tell("touchCancel"));
      } else if (what === "up") told.push(lift([id]));
      else {
        const type = fingers.has(id) ? "touchMove" : "touchStart";
        fingers.set(id, what);
        told.push(tell(type));
      }
    }
    await Promise.all(told);
    await sleep(30);
  },
  async reload() {
    await send("Page.reload");
    await sleep(300);
  },
  async shot(path) {
    const r = await send("Page.captureScreenshot", { format: "png" });
    (await import("node:fs")).writeFileSync(path, Buffer.from(r.result.data, "base64"));
  },
  async size(width, height) {
    await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  },
  // A file chooser, answered: `press` (a selector to click, or a fn) opens it, and `files` (paths; a folder's
  // path for a folder chooser) are chosen in it. An empty list dismisses it, as Cancel does; `null` leaves it
  // unanswered, as a camera that was dismissed and said nothing. Gives what was asked for, {mode, accept, capture},
  // or null if no chooser opened within three seconds.
  async setFiles(press, files = null) {
    await send("DOM.enable");
    await send("Page.setInterceptFileChooserDialog", { enabled: true, cancel: !!files && !files.length });
    const seen = events.length;
    await (typeof press === "function" ? press() : page.click(press));
    let dialog;
    for (let i = 0; i < 60 && !dialog; i++) {
      dialog = events.slice(seen).find((e) => e.method === "Page.fileChooserOpened");
      if (!dialog) await sleep(50);
    }
    if (!dialog) return null;
    const { mode, backendNodeId } = dialog.params;
    const { node } = (await send("DOM.describeNode", { backendNodeId })).result ?? {};
    const given = Object.fromEntries((node?.attributes ?? []).flatMap((name, i, all) => (i % 2 ? [] : [[name, all[i + 1]]])));
    if (files && files.length) await send("DOM.setFileInputFiles", { files: files.map((f) => resolve(f)), backendNodeId });
    return { mode, accept: given.accept ?? "", capture: given.capture ?? "" };
  },
  // Another tab of the same browser (its cookies and all), and closing a page as a person closes a tab.
  async tab(url) {
    const browser = await line(wsUrl);
    const { targetId } = (await browser.send("Target.createTarget", { url: "about:blank" })).result;
    const other = await open(`ws://127.0.0.1:${port}/devtools/page/${targetId}`);
    await other.send("Page.navigate", { url });
    await sleep(300);
    return other;
  },
  async close() {
    const browser = await line(wsUrl);
    await browser.send("Target.closeTarget", { targetId: debuggerUrl.split("/").pop() });
    await sleep(100);
  },
  // A second browser, as far as the site can tell: a page in a context of its own.
  async another(url) {
    const browser = await line(wsUrl);
    const { browserContextId } = (await browser.send("Target.createBrowserContext")).result;
    const { targetId } = (await browser.send("Target.createTarget", { url: "about:blank", browserContextId })).result;
    const other = await open(`ws://127.0.0.1:${port}/devtools/page/${targetId}`);
    await other.send("Page.navigate", { url });
    await sleep(300);
    return other;
  },
  // (One line to the browser, made when first wanted.)
  async browser(method, params = {}) {
    browserLine ??= line(wsUrl);
    return (await browserLine).send(method, params);
  },
  send,
  events,
  sleep,
  errors,
};
await send("Page.enable");
await send("Runtime.enable");
// VIOLATIONS=1: what the page's Content-Security-Policy refused is gathered, in the page (the
// `securitypolicyviolation` event) and from the browser's own log (which has a worker's too),
// and said at the end, a line each: a run under `policy=strict` is to say none.
if (process.env.VIOLATIONS) {
  await send("Log.enable");
  await send("Page.addScriptToEvaluateOnNewDocument", {
    source: `self.__moteRefused=[];addEventListener("securitypolicyviolation",e=>self.__moteRefused.push(e.effectiveDirective+" "+(e.blockedURI||"inline")+(e.sample?" "+e.sample.slice(0,60):"")))`,
  });
}
await send("Emulation.setDeviceMetricsOverride", { width: 900, height: 600, deviceScaleFactor: 1, mobile: false });
pages.push(page);
return page;
};

const page = await open(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
const { send } = page;
await send("Page.navigate", { url: /^https?:/.test(file) ? file : pathToFileURL(resolve(file)).href });
await sleep(300);
let lines;
try {
  lines = await (await import(pathToFileURL(resolve(steps)).href)).default(page);
} catch (e) {
  lines = ["threw: " + e.message];
}
if (process.env.VIOLATIONS) {
  const refused = new Set();
  for (const p of pages) {
    try {
      // (A page that was closed answers nothing: it is not waited for.)
      for (const one of await Promise.race([p.eval(`self.__moteRefused||[]`), sleep(2000).then(() => [])])) refused.add(one);
    } catch {}
    for (const e of p.events)
      if (e.method === "Log.entryAdded" && /Content Security Policy|Refused to/.test(e.params.entry.text))
        refused.add("log: " + e.params.entry.text.replace(/\s+/g, " ").replace(/'sha256-[A-Za-z0-9+\/=]+'/g, "'sha256-…'").replace(/ Either the .*$| The action has been blocked\.$/, "").slice(0, 160));
  }
  for (const one of [...refused].sort()) lines.push("refused by the policy: " + one);
  lines.push("refused by the policy: " + refused.size + " in all");
}
for (const e of pages.flatMap((p) => p.events)) {
  if (e.method === "Runtime.exceptionThrown") lines.push("page error: " + e.params.exceptionDetails.exception?.description);
  if (e.method === "Runtime.consoleAPICalled" && e.params.type === "error")
    lines.push("console.error: " + e.params.args.map((a) => String(a.description || a.value).split("\n")[0]).join(" "));
}
console.log(lines.join("\n"));
proc.kill();
process.exit(0);
