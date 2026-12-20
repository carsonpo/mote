# Desktop apps

Native desktop apps built from the same `.mote` program: `native fn`,
`native off fn`, `native live fn`, `native start` / `native stop`,
`app.desktop`, `desktop.*`, hybrid local + remote back ends, and packaging
with `mote build --desktop` and `mote dev --desktop`. Back to the
[map](README.md).

```mote
// docs: whole
app "Local Notes"

native start
  log("desktop host ready")

native fn readNote(name: string): string
  if fs.exists(name) else false
    return fs.text(name)?
  return ""

native fn saveNote(name: string, body: string): none
  fs.write(name, body)?

native off fn countWords(text: string): number
  let words = text.trim().split(" ")
  let n = 0
  let i = 0
  while i < words.length
    if cancelled()
      return 0
    if words[i] != ""
      n += 1
    if i % 25 == 0
      progress({done: i, total: words.length})
    i += 1
  return n

state body = ""
state words = 0
state status = ""

action load
  if app.desktop
    desktop.setTitle("Local Notes (" + desktop.platform + ")")
    body = readNote("note.txt")?
    status = "Loaded"

action save
  saveNote("note.txt", body)?
  words = countWords(body)?
  status = "Saved"

box gap=2
  h1 "Local Notes"
  text `Running on: ${app.desktop ? desktop.platform : "web"}`
  button "Load" press=load
  button "Save & Count" press=save
  text `${status} — ${words} words`
```

## Mental model

A Mote desktop app splits cleanly into two local halves managed by one thin
native shell:

```text
  MyApp.app/Contents/MacOS/MyApp   (~445 KB Rust native shell, zero crates)
    ├─ Native OS window + menu bar + WKWebView (macOS)
    │    serves index.html + split route chunks over `mote://app/`
    │    handles OS dialogs & window APIs (`desktop.*`) over `moteShell`
    └─ Local desktop host (`desktop/host.js`, Bun on `127.0.0.1:0`)
         runs `native fn`, `native off fn`, `native live fn`, `native start`/`stop`
         authenticated by a per-launch 256-bit `MOTE_DESKTOP_TOKEN`
         full access to `fs`, `fs.folder`, `proc`, `sql`, `net`, `crypto`, batteries
```

- **Same RPC model as `server fn`**: calls from actions or `live` values cross
  a typed, checked boundary to the local host (`desktop/host.js`), which runs
  outside the browser sandbox on the user's machine.
- **No public web `requires` boilerplate**: because the local host binds
  strictly to `127.0.0.1` and rejects every request or WebSocket missing the
  per-launch 256-bit `MOTE_DESKTOP_TOKEN` with `403`, `native fn`s do not need
  `requires anyone` or `requires signedIn`.
- **Hybrid apps in one file**: a single `.mote` program can contain *both*
  `native fn` (running locally on the machine) and `server fn` (talking to your
  remote server via `--remote https://api.example.com`). The compiler keeps the
  two bundles strictly separated (`desktop/host.js` and `server/main.js`) and
  routes each call and `live` WebSocket to its own host.
- **Zero-dependency native shell**: `desktop/` is a standalone Rust shell with
  zero external crates (~445 KB on macOS) linking directly to `AppKit`,
  `WebKit`, and `Foundation`, with a full-bleed transparent titlebar,
  behind-window `NSVisualEffectView` vibrancy (ready for Liquid Glass UIs),
  native window dragging on `.mote-drag` / `[data-mote-drag]` regions,
  App/Edit/View/Window menu bars, frame autosave, and pure-Rust Retina
  `AppIcon.icns` generation. Zero-dependency Windows (Win32 + WebView2 COM) and
  Linux (dynamic `dlopen` GTK3 + WebKit2GTK) backends sit behind the same
  `platform` interface.

## Native host declarations

| Declaration | Where it runs | Notes |
|---|---|---|
| `native fn f(…): T` | Local desktop host (`desktop/host.js`) | Full host access: `fs`, `fs.folder`, `proc`, `sql`, `net`, `env`, `crypto`, WASM batteries. Called with `?` or `else` from page actions. |
| `native off fn f(…): T` | Dedicated Bun Worker thread inside the local desktop host | Keeps the local host responsive during heavy work. Supports `progress(v)`, `cancelled()`, `progress(action)`, and `cancel(action)` over `application/x-mote-stream` with keep-alive frames. |
| `native live fn f(…): T` | Local desktop host, pushed over `/live?token=…` | Used with `live x: T = f(…) else fallback`. Re-runs and pushes updates when `changed("f", …)` is called; `emit("ev", val)` reaches `on ev(val)` on the page. |
| `native start` | Local desktop host on boot | Runs once when the desktop host starts up. |
| `native stop` | Local desktop host on quit (`SIGTERM`) | Runs when the user closes the window or quits the app (before the process exits). |

Just like `server fn`, plain helper functions called only by `native fn`s stay
out of the page bundle (`H090` / `H092` rules apply identically). `native fn`s
are also exported by `mote build --lib` and runnable headless with `mote run`.

## Page & OS shell APIs

### `app.desktop` and `desktop.platform`

- `app.desktop: bool` — `true` inside the native desktop app (and inside the
  desktop local host), `false` in a regular browser tab.
- `desktop.platform: string` — `"macos"`, `"windows"`, `"linux"`, or `"web"`.

### `desktop.*` native shell calls

These run in the native OS shell process (and reject cleanly with a `desktop`
failure if called from a plain browser tab — guard with `if app.desktop`):

| Call | Type | What it does |
|---|---|---|
| `desktop.openFile(opts?)` | `string[]?` (can fail) | Native open-file dialog (`opts`: `{title?, multiple?, dir?}`). Returns selected path(s), or `none` if cancelled. |
| `desktop.openFolder(opts?)` | `string?` (can fail) | Native folder picker (`opts`: `{title?}`). Returns selected folder path, or `none` if cancelled. |
| `desktop.saveFile(opts?)` | `string?` (can fail) | Native save-file dialog (`opts`: `{title?, defaultName?}`). Returns chosen path, or `none` if cancelled. |
| `desktop.setTitle(title)` | `none` | Updates the native OS window title. |
| `desktop.setBadge(text)` | `none` | Sets the Dock/taskbar badge label (`""` clears it). |
| `desktop.reveal(path)` | `none` | Reveals a file or folder in Finder / file explorer. |
| `desktop.openExternal(url)` | `none` | Opens an `http://`, `https://`, or `mailto:` URL in the user's default browser. |

To read or write files outside `MOTE_DATA` after the user picks a folder with
`desktop.openFolder()`, pass the path to `fs.folder(dir)` inside a `native fn`.

## Building and developing

```sh
# Develop with a live native window, Web Inspector, and hot reload + host restart on save
mote dev app.mote --desktop

# Build a macOS .app bundle into dist/<AppName>.app
mote build app.mote --desktop

# Self-contained bundle: compiles desktop/host.js into a standalone binary via `bun build --compile`
mote build app.mote --desktop --standalone

# Hybrid desktop + cloud app: `native fn` runs locally, `server fn` talks to the remote URL
mote build app.mote --desktop --remote https://api.example.com
```

`mote build` writes `dist/desktop/host.js` (and `host.js.map`) whenever a
program declares `native` items. Passing `--desktop` packages the native shell,
`Info.plist`, a pure-Rust Retina `Resources/AppIcon.icns` (generated from the
app's `icon.png`), `Resources/app.json`, `Resources/web/` (HTML, split route
chunks, and assets), and `Resources/desktop/host[.js]` into `dist/<AppName>.app`.
See `examples/desktop_studio/app.mote` for a complete native desktop example
with folder picking, local file editing, Finder reveal, Dock badges, system
telemetry, and off-thread scanning.

Data written by `fs.*` and local `sql` inside the desktop host is stored under
`MOTE_DATA`, which defaults to `~/Library/Application Support/<appId>` on macOS
(and `<entry>/.data` under `mote dev --desktop`).

## Hybrid desktop + remote apps

```mote
// docs: whole
app "Hybrid Sync"

server fn pushRemote(note: string): string requires anyone
  return "synced:" + note

native fn readLocal(name: string): string
  return fs.text(name) else ""

state status = ""

action sync
  let local = readLocal("draft.txt")?
  status = pushRemote(local)?

box gap=2
  button "Sync" press=sync
  text status
```

Build the web/server deployment as usual (`mote build app.mote`), deploy
`dist/server/main.js`, and build the desktop client with
`mote build app.mote --desktop --remote https://your-server.example.com`.

## In the source

- `compiler/src/ast.rs` (`NATIVE_FN..=NATIVE_STOP`), `compiler/src/parse.rs`,
  `compiler/src/types.rs`, `compiler/src/emit.rs`, `compiler/src/build.rs`
- `compiler/src/desktop.rs` (macOS `.app` packager and shell discovery)
- `compiler/src/dev.rs` (`serve_desktop` hot-restarting local host + native window)
- `runtime/page/desktop.mote` (`DSK`, `DSKP`, `DSKI`, `DSKF`)
- `runtime/page/rpc.mote` (hybrid `native: 1` RPC & separate desktop WebSocket)
- `runtime/server/serve.mote` (`MOTE_DESKTOP_TOKEN` constant-time auth & loopback CORS)
- `desktop/` (zero-dependency Rust native shell: `host.rs`, `platform/macos.rs`)
