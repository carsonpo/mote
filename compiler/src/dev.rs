//! `mote dev`: an HTTP server on `std` alone. It serves the compiled page,
//! polls the sources' modification times, and tells open pages to reload over
//! server-sent events. A program with `server fn`s has a back end too: it is
//! run with Bun on the next port up, started again on every change, and the
//! page's calls (`/rpc/…`) are passed on to it.
//!
//! A change is taken whole, as seen from outside: each build of the back end is
//! written into a folder of its own (`next`) and renamed into place (`current`)
//! only once complete, after the last back end has stopped; while the new one
//! starts, the requests for it are held ([`HOLD`]) until its `/readyz` says 200,
//! and answered 503 with `Retry-After` if it is not ready by then. A build that
//! fails leaves the last good back end running: only the page shows the error.

use crate::build::{compile, Mode};
use crate::view::esc;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// The back end's port, for the page to open its line to.
static BACK_PORT: AtomicU64 = AtomicU64::new(0);

/// How long a request for the back end is held while a new back end starts after a change:
/// it is answered by the new one as soon as that says it is ready (`/readyz`), or, if it is
/// not ready by then, with 503 and `Retry-After: 1`.
const HOLD: Duration = Duration::from_secs(5);

/// How long a change waits for its new back end to be ready before the pages are told to
/// reload anyway (they are then answered 503 until it is, or told why it stopped).
const START: Duration = Duration::from_secs(30);

/// Where the back end is, as the requests for it see it.
#[derive(Clone, PartialEq)]
enum Up {
    /// None runs, and none is coming: why (502).
    Off(&'static str),
    /// A new one is starting: requests wait for it.
    Starting,
    /// It said `/readyz` 200.
    Ready,
    /// It stopped as it started (503 until the next change).
    Down,
}

struct Shared {
    /// The back end, while one runs.
    back: Mutex<Option<std::process::Child>>,
    back_port: u16,
    /// The desktop local host (`native fn`s), while running under `mote dev --desktop`.
    desk: Mutex<Option<std::process::Child>>,
    desk_port: u16,
    desk_token: Option<String>,
    /// The app's title from the last successful build.
    title: Mutex<String>,
    /// Where it is, and the waiting for it to be ready.
    up: Mutex<Up>,
    upped: Condvar,
    /// How many back ends have been started: an answer cut short by a restart is told apart from one by a fault.
    starts: AtomicU64,
    /// The page of the last build that worked.
    html: Mutex<String>,
    /// Generated build assets (e.g. split route chunks `assets/r.*.js`) of the last build that worked.
    assets: Mutex<HashMap<String, Vec<u8>>>,
    /// The page that says what is wrong, while the last build failed.
    error: Mutex<Option<String>>,
    /// The number of the last build that worked (1 the first), sent as `x-mote-build`.
    build: AtomicU64,
    /// Whether the last build failed (`x-mote-build: failed` on what it changed).
    failed: AtomicBool,
    /// The paths of the program's routes (`server route`): a request for one is the back end's.
    routes: Mutex<Vec<String>>,
    /// The page, assets, and routes of a build whose back end is starting: put in place as it is ready.
    pending: Mutex<Option<(String, HashMap<String, Vec<u8>>, Vec<String>)>>,
    version: AtomicU64,
    /// Where what the pages measure is kept (`perf.rs`).
    perf: PathBuf,
}

impl Shared {
    fn set_up(&self, up: Up) {
        *self.up.lock().unwrap() = up;
        self.upped.notify_all();
    }

    /// Puts the page and routes of the build that is starting in place (once), so that the page,
    /// the back end and the number `x-mote-build` says change together.
    fn swap(&self) {
        let Some((html, assets, routes)) = self.pending.lock().unwrap().take() else { return };
        *self.routes.lock().unwrap() = routes;
        *self.assets.lock().unwrap() = assets;
        *self.html.lock().unwrap() = html;
        *self.error.lock().unwrap() = None;
        self.build.fetch_add(1, Ordering::SeqCst);
        self.failed.store(false, Ordering::SeqCst);
    }
}

/// Stops the back end that runs, if one does.
fn stop(held: &mut Option<std::process::Child>, base: &Path) {
    if let Some(mut c) = held.take() {
        // (It is asked to stop first, so that it can finish the calls it is answering and stop
        // the programs it started (`proc`); then made to.)
        let asked =
            std::process::Command::new("kill").arg(c.id().to_string()).stderr(std::process::Stdio::null()).status();
        for _ in 0..300 {
            if asked.is_err() || !matches!(c.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = c.kill();
        let _ = c.wait();
    }
    // (A back end left running by a `mote dev` that was stopped is holding the port: it is stopped first.
    // Where an earlier compiler kept its number too, `server/pid`.)
    for pidfile in [base.join("pid"), base.join("server").join("pid")] {
        if let Ok(old) = std::fs::read_to_string(&pidfile) {
            let pid = old.trim();
            if pid.chars().all(|c| c.is_ascii_digit()) && !pid.is_empty() {
                let signal = |how: &str| {
                    std::process::Command::new("kill")
                        .args([how, pid])
                        .stderr(std::process::Stdio::null())
                        .status()
                        .is_ok_and(|s| s.success())
                };
                // (Until it has gone, as long as three seconds: one that still held the port would answer for the new one.)
                if signal("-TERM") {
                    for _ in 0..150 {
                        std::thread::sleep(Duration::from_millis(20));
                        if !signal("-0") {
                            break;
                        }
                    }
                    signal("-KILL");
                }
            }
            let _ = std::fs::remove_file(&pidfile);
        }
    }
}

/// Writes a build of the back end into `next`, whole: its module, the source maps beside it, and
/// the page (`index.html`, what the back end answers an address in the app with).
fn write_next(
    base: &Path,
    js: &str,
    maps: &[(&'static str, String)],
    html: &str,
    assets: &HashMap<String, Vec<u8>>,
) -> std::io::Result<()> {
    let next = base.join("next");
    if next.exists() {
        std::fs::remove_dir_all(&next)?;
    }
    std::fs::create_dir_all(next.join("server"))?;
    std::fs::write(next.join("server").join("main.js"), js)?;
    // (Its source maps beside it, as a build has them: a fault is told by its `.mote` lines.)
    for (name, map) in maps {
        std::fs::write(next.join("server").join(name), map)?;
    }
    for (name, bytes) in assets {
        let dst = next.join(name);
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(dst, bytes)?;
    }
    std::fs::write(next.join("index.html"), html)
}

/// Whether the back end on `port` says it is ready (`/readyz` 200).
fn says_ready(port: u16) -> bool {
    let Ok(mut t) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(200)) else {
        return false;
    };
    let _ = t.set_read_timeout(Some(Duration::from_millis(500)));
    if t.write_all(b"GET /readyz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").is_err() {
        return false;
    }
    let mut first = String::new();
    let _ = BufReader::new(t).read_line(&mut first);
    first.split_whitespace().nth(1) == Some("200")
}

/// Starts the back end afresh from a new build (or stops it, when the program has none now),
/// and waits until it is ready (as long as [`START`]). The requests for it are held meanwhile.
fn back(
    shared: &Arc<Shared>,
    entry: &Path,
    next: Option<(&str, &[(&'static str, String)], &str, &HashMap<String, Vec<u8>>)>,
) {
    let base = std::env::temp_dir().join(format!("mote-dev-{}", shared.back_port));
    let current = base.join("current");
    // (The new build is written whole while the last back end still answers.)
    if let Some((js, maps, html, assets)) = next {
        if let Err(e) = write_next(&base, js, maps, html, assets) {
            eprintln!("mote: can't write the back end to {}: {e}", base.join("next").display());
            // (The last build stays, page and back end together.)
            *shared.pending.lock().unwrap() = None;
            return;
        }
    }
    let mut held = shared.back.lock().unwrap();
    shared.set_up(if next.is_some() { Up::Starting } else { Up::Off("this program has no back end (no `server fn`)") });
    let started = shared.starts.fetch_add(1, Ordering::SeqCst) + 1;
    stop(&mut held, &base);
    // (The last one has stopped: its folder is put aside, and the new one renamed into its place.)
    let _ = std::fs::remove_dir_all(base.join("old"));
    let _ = std::fs::rename(&current, base.join("old"));
    let _ = std::fs::remove_dir_all(base.join("old"));
    if next.is_none() {
        return;
    }
    if let Err(e) = std::fs::rename(base.join("next"), &current) {
        eprintln!("mote: can't put the back end in place at {}: {e}", current.display());
        shared.set_up(Up::Down);
        return;
    }
    let mut cmd = std::process::Command::new("bun");
    // (What the back end logs is shown: it is this terminal's program too. `MOTE_DEV` lets
    // it tell the page why a call broke.)
    cmd.arg(current.join("server").join("main.js"))
        .arg("--port")
        .arg(shared.back_port.to_string())
        .env("MOTE_DEV", "1");
    // Its files and databases live beside the entry, in `.data`, unless told otherwise.
    if std::env::var_os("MOTE_DATA").is_none() {
        cmd.env("MOTE_DATA", entry.parent().unwrap_or(Path::new(".")).join(".data"));
    }
    match cmd.spawn() {
        Ok(c) => {
            let _ = std::fs::write(base.join("pid"), c.id().to_string());
            *held = Some(c);
        }
        Err(e) => {
            eprintln!(
                "mote: this program has a back end (`server fn`), which runs on Bun, and `bun` would not start: {e}"
            );
            shared.set_up(Up::Off("the back end is not running (it needs Bun: is `bun` installed?)"));
            return;
        }
    }
    drop(held);
    // Until it says it is ready, or stops, or a later change starts another.
    let (watch, port) = (shared.clone(), shared.back_port);
    std::thread::spawn(move || loop {
        if watch.starts.load(Ordering::SeqCst) != started || *watch.up.lock().unwrap() != Up::Starting {
            return;
        }
        if says_ready(port) {
            if watch.starts.load(Ordering::SeqCst) == started {
                watch.swap();
                watch.set_up(Up::Ready);
            }
            return;
        }
        let gone = watch
            .back
            .try_lock()
            .ok()
            .is_some_and(|mut b| b.as_mut().is_some_and(|c| !matches!(c.try_wait(), Ok(None))));
        if gone && watch.starts.load(Ordering::SeqCst) == started {
            eprintln!("mote: the back end stopped as it started (what it said is above); it is started again on the next change");
            watch.set_up(Up::Down);
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    });
    let until = Instant::now() + START;
    let mut up = shared.up.lock().unwrap();
    while *up == Up::Starting && Instant::now() < until {
        up = shared.upped.wait_timeout(up, until.saturating_duration_since(Instant::now())).unwrap().0;
    }
}

/// A request for the back end that cannot be answered yet: 503, to be asked again in a second.
fn busy(mut s: TcpStream, shared: &Shared, why: &str) {
    let body = format!("{{\"e\":\"{why}\"}}");
    let head = format!(
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nRetry-After: 1\r\nCache-Control: no-store\r\nx-mote-build: {}\r\nConnection: close\r\n\r\n",
        body.len(),
        built(shared)
    );
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(if head_asked() { b"" } else { body.as_bytes() }));
}

/// What `x-mote-build` says: the number of the build being served, or `failed`.
fn built(shared: &Shared) -> String {
    if shared.failed.load(Ordering::SeqCst) {
        "failed".into()
    } else {
        shared.build.load(Ordering::SeqCst).to_string()
    }
}

/// A request for the back end (a call, a file, one of its routes), passed on as it came, and
/// its answer passed back. While a new back end starts it waits (as long as [`HOLD`]).
fn pass(mut s: TcpStream, shared: &Shared, first: &str, headers: &[String], body: &[u8]) {
    let sorry = |s: TcpStream, why: &str| {
        respond(s, "502 Bad Gateway", "application/json", format!("{{\"e\":\"{why}\"}}").as_bytes())
    };
    let until = Instant::now() + HOLD;
    let (mut to, started) = loop {
        let up = {
            let mut up = shared.up.lock().unwrap();
            while *up == Up::Starting && Instant::now() < until {
                up = shared.upped.wait_timeout(up, until.saturating_duration_since(Instant::now())).unwrap().0;
            }
            up.clone()
        };
        let started = shared.starts.load(Ordering::SeqCst);
        match up {
            Up::Off(_) if shared.failed.load(Ordering::SeqCst) => {
                return busy(s, shared, "the program does not build: the page and the terminal say why")
            }
            Up::Off(why) => return sorry(s, why),
            Up::Starting => return busy(s, shared, "the back end is starting"),
            Up::Down => return busy(s, shared, "the back end stopped as it started: the terminal says why"),
            Up::Ready => match TcpStream::connect(("127.0.0.1", shared.back_port)) {
                Ok(t) => break (t, started),
                // (It is stopping, for a change not yet seen here, or it fell over.)
                Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => return busy(s, shared, "the back end did not answer"),
            },
        }
    };
    // (Cut short by a restart: to be asked again. Otherwise the back end fell over.)
    let lost = |s: TcpStream| {
        if shared.starts.load(Ordering::SeqCst) != started {
            busy(s, shared, "the back end was started again")
        } else {
            sorry(s, "the back end did not answer")
        }
    };
    // (Its headers go along, but for the ones that are about this line and not the request.)
    let mut head = format!("{}\r\n", first.trim_end());
    for h in headers {
        let name = h.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
        if !matches!(name.as_str(), "connection" | "content-length" | "transfer-encoding" | "keep-alive") {
            head.push_str(h.trim_end());
            head.push_str("\r\n");
        }
    }
    head.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
    if to.write_all(head.as_bytes()).and_then(|_| to.write_all(body)).is_err() {
        return lost(s);
    }
    // The answer is read to the length it says it has, not until the back end lets go of
    // the line (which it may hold open for seconds after some answers).
    let mut answer = Vec::new();
    let mut buf = [0u8; 16384];
    let mut want: Option<usize> = None;
    loop {
        if want.is_none() {
            if let Some(end) = answer.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&answer[..end]).to_ascii_lowercase();
                let length = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse::<usize>().ok());
                // (With no length said, it is whatever comes until the line closes.)
                want = Some(length.map_or(usize::MAX, |n| end + 4 + n));
            }
        }
        if want.is_some_and(|n| answer.len() >= n) {
            break;
        }
        match std::io::Read::read(&mut to, &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => answer.extend_from_slice(&buf[..n]),
        }
    }
    if answer.is_empty() {
        return lost(s);
    }
    // (Which build answered, after its status line.)
    if let Some(at) = answer.windows(2).position(|w| w == b"\r\n") {
        answer
            .splice(at + 2..at + 2, format!("x-mote-build: {}\r\n", shared.build.load(Ordering::SeqCst)).into_bytes());
    }
    let _ = s.write_all(&answer);
}

/// What a back end is started with: its module, the source maps beside it, and the paths of its routes.
type Back = (String, Vec<(&'static str, String)>, Vec<String>);
/// What a desktop local host is started with: its module and optional source map.
type Desk = (String, Option<String>);

/// A build: its title, page, generated assets, watched files, back end, desktop host, and whether it worked.
fn build(entry: &Path) -> (String, String, HashMap<String, Vec<u8>>, Vec<PathBuf>, Option<Back>, Option<Desk>, bool) {
    let built = compile(entry, Mode::Dev);
    // (What the models have become is kept beside the entry, as a build keeps it.)
    if let Some(Err(e)) = built.as_ref().ok().map(crate::build::keep_lock) {
        eprintln!("mote: {e}");
    }
    // (What is not wrong yet and will be: said when it changes, not at every save.)
    if let Ok(o) = &built {
        static SAID: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        let now = crate::guard::warned(&o.warnings).join("\n");
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if *said != now {
            if !now.is_empty() {
                eprintln!("{now}");
            }
            *said = now;
        }
    }
    match built {
        // (The page's open line goes straight to the back end, which is on the next port up.)
        Ok(o) if o.server.is_some() => {
            let port = BACK_PORT.load(Ordering::SeqCst);
            let mut maps = Vec::new();
            if let Some(m) = o.server_map {
                maps.push(("main.js.map", m));
            }
            if let Some(m) = o.page_map {
                maps.push(("page.map", m));
            }
            let assets: HashMap<String, Vec<u8>> = o.files.into_iter().collect();
            let desk = o.desktop_host.map(|(js, _)| (js, o.desktop_map));
            (
                o.title,
                // (Last in the page, so that the page's script stands where its map says: a module runs
                // after every plain script of the page, wherever that is.)
                format!("{}<script>self.__motews=\"ws://\"+location.hostname+\":{port}/live\"</script>", o.html),
                assets,
                o.sources.into_iter().chain(o.js_files).collect(),
                // (A route is told among what the back end answers as "POST /hooks/:token".)
                o.server.map(|s| {
                    (s.0, maps, s.1.iter().filter_map(|n| n.split_once(' ').map(|p| p.1.to_string())).collect())
                }),
                desk,
                true,
            )
        }
        Ok(o) => {
            let assets: HashMap<String, Vec<u8>> = o.files.into_iter().collect();
            let desk = o.desktop_host.map(|(js, _)| (js, o.desktop_map));
            (o.title, o.html, assets, o.sources.into_iter().chain(o.js_files).collect(), None, desk, true)
        }
        Err(errs) => {
            let text: Vec<String> = errs.iter().map(|d| d.human()).collect();
            for t in &text {
                eprintln!("{t}");
            }
            let page = format!(
                "<!doctype html><meta charset=utf-8><title>mote: error</title><pre style=\"font:14px ui-monospace,monospace;padding:16px;white-space:pre-wrap\">{}</pre><script>new EventSource(\"/__mote\").onmessage=()=>location.reload()</script>",
                esc(&text.join("\n"), false)
            );
            ("Mote".into(), page, HashMap::new(), vec![entry.to_path_buf()], None, None, false)
        }
    }
}

fn stamp(files: &[PathBuf]) -> Vec<Option<SystemTime>> {
    files.iter().map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).collect()
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "css" => "text/css",
        "json" | "webmanifest" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "wasm" => "application/wasm",
        // (Text a person or an agent reads in the browser: llms.txt, a page as Markdown.)
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

thread_local! {
    /// The headers a built folder's `_headers` file asks for at every address (a build with
    /// `policy=strict` and no back end writes one): what `mote serve` adds to each answer, as a
    /// host that reads the file does. Empty under `mote dev`.
    static EXTRA: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn extra() -> String {
    EXTRA.with(|e| e.borrow().clone())
}

/// What a `_headers` file asks for at this path, as header lines, read as Cloudflare and Netlify
/// read it: every rule whose pattern matches (a `*` is anything, `:name` one part of the path) adds
/// its headers, in the order of the file; a header two rules set is joined with a comma; and
/// `! Name` takes away what the rules above gave of it.
fn headers_of(root: &Path, path: &str) -> String {
    let Ok(text) = std::fs::read_to_string(root.join(crate::policy::HEADERS_FILE)) else { return String::new() };
    let mut got: Vec<(String, String)> = Vec::new();
    let mut on = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.starts_with([' ', '\t']) {
            on = header_rule_matches(trimmed, path);
        } else if !on || line.contains(['\r', '\n']) {
        } else if let Some(name) = trimmed.strip_prefix('!') {
            let name = name.trim();
            got.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        } else if let Some((name, value)) = trimmed.split_once(':') {
            let (name, value) = (name.trim(), value.trim());
            match got.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
                Some(had) => had.1 = format!("{}, {value}", had.1),
                None => got.push((name.to_string(), value.to_string())),
            }
        }
    }
    got.iter().map(|(n, v)| format!("{n}: {v}\r\n")).collect()
}

/// Whether a `_headers` rule's pattern (`/*`, `/assets/*`, `/docs/:page`, `/sw.js`) is this path.
/// (A pattern that is a whole address names a host, which `mote serve` has none of: it is
/// matched by its path.)
fn header_rule_matches(pattern: &str, path: &str) -> bool {
    fn go(p: &[u8], s: &[u8]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some(b'*') => (0..=s.len()).any(|i| go(&p[1..], &s[i..])),
            Some(b':') if p.get(1).is_some_and(|c| c.is_ascii_alphabetic()) => {
                let end =
                    p[1..].iter().position(|c| !(c.is_ascii_alphanumeric() || *c == b'_')).map_or(p.len(), |i| i + 1);
                let most = s.iter().position(|c| *c == b'/').unwrap_or(s.len());
                (1..=most).any(|i| go(&p[end..], &s[i..]))
            }
            Some(c) => s.first() == Some(c) && go(&p[1..], &s[1..]),
        }
    }
    let pattern = match pattern.find("://") {
        Some(i) => pattern[i + 3..].find('/').map_or("/", |j| &pattern[i + 3 + j..]),
        None => pattern,
    };
    go(pattern.as_bytes(), path.as_bytes())
}

/// The `Cache-Control` line `mote serve` sends, unless the `_headers` file said one.
fn cache_line(own: &str) -> String {
    let said = extra().lines().any(|l| l.to_ascii_lowercase().starts_with("cache-control:"));
    if said {
        String::new()
    } else {
        format!("Cache-Control: {own}\r\n")
    }
}

/// A file of a build, as `mote serve` sends it: one whose name has its contents' hash in it
/// (`assets/logo.1a2b3c4d.png`, a battery's `assets/zip.1a2b3c4d.wasm`) to be kept for good,
/// as the back end and a static host send it, and anything else never kept; text
/// and wasm packed, for a browser that takes gzip (the `.gz` a build wrote beside it, if one
/// did; else packed here).
fn respond_file(mut s: TcpStream, root: &Path, name: &str, body: &[u8], gzip: bool) {
    let hashed = name.strip_prefix("assets/").is_some_and(|rest| {
        let mut parts = rest.rsplit('.');
        let (last, before) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let hash = |p: &str| p.len() == 8 && p.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        !rest.contains('/') && (hash(before) || (hash(last) && parts.next().is_some()))
    });
    // (Only a `.gz` written after the file itself: one left beside a file changed since is not its own.)
    let written = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let beside = root.join(format!("{name}.gz"));
    let packed = (gzip && crate::ops::zips(name, body.len())).then(|| {
        std::fs::read(&beside)
            .ok()
            .filter(|_| written(&beside) >= written(&root.join(name)))
            .unwrap_or_else(|| crate::flate::gzip(body, 6))
    });
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}Vary: Accept-Encoding\r\n{}{}Connection: close\r\n\r\n",
        content_type(name),
        packed.as_ref().map_or(body.len(), |p| p.len()),
        cache_line(if hashed { "public, max-age=31536000, immutable" } else { "no-store" }),
        if packed.is_some() { "Content-Encoding: gzip\r\n" } else { "" },
        extra()
    );
    let body = if head_asked() { &[][..] } else { packed.as_deref().unwrap_or(body) };
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body));
}

thread_local! {
    /// Whether the request this thread is answering is a `HEAD`: its answer is the `GET`'s
    /// status and headers (the length too), and no body.
    static HEAD_ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn head_asked() -> bool {
    HEAD_ASKED.with(|h| h.get())
}

fn respond(mut s: TcpStream, status: &str, ctype: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n{}{}Connection: close\r\n\r\n",
        body.len(),
        cache_line("no-store"),
        extra()
    );
    let body = if head_asked() { &[][..] } else { body };
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body));
}

fn redirect(mut s: TcpStream, name: &str) {
    let to = format!("/#/{}", name.trim_end_matches('/'));
    let head = format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n");
    let _ = s.write_all(head.as_bytes());
}

/// Whether a built page's routes are paths (`app … routes=paths`): its root element says so.
fn paths_page(page: &[u8]) -> bool {
    let head = &page[..page.len().min(400)];
    head.windows(18).any(|w| w == b" data-routes=paths")
}

/// `mote serve`: the files of a built directory, as any static host would. With `not_found`
/// (`--404`), an address with no file gets `404.html` with the status 404, as a host told to does
/// (Workers Static Assets' `not_found_handling: "404-page"`, GitHub Pages).
pub fn serve_dir(root: &Path, port: u16, not_found: bool) -> ExitCode {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("mote: can't listen on port {port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("http://localhost:{port}");
    for s in listener.incoming().flatten() {
        let root = root.to_path_buf();
        std::thread::spawn(move || {
            let mut line = String::new();
            let mut reader = BufReader::new(&s);
            if reader.read_line(&mut line).is_err() {
                return;
            }
            // (Whether the asker takes gzip: `accept-encoding: gzip`, and not `gzip;q=0`.)
            let mut gzip = false;
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("accept-encoding:") {
                    gzip = v.split(',').any(|one| {
                        let mut parts = one.trim().split(';').map(str::trim);
                        matches!(parts.next(), Some("gzip" | "*"))
                            && parts.all(|p| p.strip_prefix("q=").is_none_or(|q| q.parse::<f32>().unwrap_or(1.0) > 0.0))
                    });
                }
            }
            drop(reader);
            HEAD_ASKED.with(|h| h.set(line.starts_with("HEAD ")));
            // (What the build's `_headers` asks of a host, this one does.)
            let path = line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
            EXTRA.with(|e| *e.borrow_mut() = headers_of(&root, &path));
            let mut name = path.trim_start_matches('/').to_string();
            if name.is_empty() || name.ends_with('/') {
                name.push_str("index.html");
            }
            // (What a build writes for whoever runs the back end is not the page's: `Dockerfile`, `.env.example`;
            // nor is what it writes for the host: `_headers`.)
            let kept = name == "Dockerfile"
                || name == crate::policy::HEADERS_FILE
                || name.split('/').any(|part| part.starts_with('.') && part != ".well-known");
            match std::fs::read(root.join(&name)) {
                Ok(bytes) if !name.contains("..") && !kept => respond_file(s, &root, &name, &bytes, gzip),
                _ if kept => respond(s, "404 Not Found", "text/plain", b"not found"),
                // (As `mote dev` does: a path with no file is an address in the app.)
                // (Unless its routes are paths, `routes=paths`: then the page answers it, and reads it.)
                // (A route a build wrote drawn, `about/index.html`, is that file. Any other address
                // gets the page as built: where the first page was written drawn, that is 404.html.)
                _ if !name.contains('.') && !name.contains("..") && root.join(&name).join("index.html").is_file() => {
                    match std::fs::read(root.join(&name).join("index.html")) {
                        Ok(page) => respond(s, "200 OK", "text/html; charset=utf-8", &page),
                        Err(_) => respond(s, "404 Not Found", "text/plain", b"not found"),
                    }
                }
                _ if not_found => match std::fs::read(root.join("404.html")) {
                    Ok(page) => respond(s, "404 Not Found", "text/html; charset=utf-8", &page),
                    Err(_) => respond(s, "404 Not Found", "text/plain", b"not found"),
                },
                _ if !name.contains('.') => match std::fs::read(root.join("index.html")) {
                    Ok(page) if paths_page(&page) => {
                        let built = std::fs::read(root.join("404.html")).ok().filter(|p| paths_page(p));
                        respond(s, "200 OK", "text/html; charset=utf-8", built.as_deref().unwrap_or(&page))
                    }
                    _ => redirect(s, &name),
                },
                _ => respond(s, "404 Not Found", "text/plain", b"not found"),
            }
        });
    }
    ExitCode::SUCCESS
}

fn handle(s: TcpStream, shared: &Shared, root: &Path) {
    let mut line = String::new();
    let mut reader = BufReader::new(&s);
    if reader.read_line(&mut line).is_err() {
        return;
    }
    HEAD_ASKED.with(|h| h.set(line.starts_with("HEAD ")));
    let path = line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
    // What is the back end's to answer: a call, a model's file, its health (`/healthz`,
    // `/readyz`), one of the program's routes.
    let routed = {
        let given: Vec<&str> = path.split('/').collect();
        shared.routes.lock().unwrap().iter().any(|r| {
            let parts: Vec<&str> = r.split('/').collect();
            parts.len() == given.len()
                && parts.iter().zip(&given).all(|(p, g)| p == g || (p.starts_with(':') && !g.is_empty()))
        })
    };
    if path.starts_with("/rpc/")
        || path == "/file"
        || path.starts_with("/file/")
        || path == "/healthz"
        || path == "/readyz"
        || routed
    {
        let mut len = 0usize;
        let mut headers = Vec::new();
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                break;
            }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap_or(0);
            }
            headers.push(h);
        }
        let mut body = vec![0u8; len.min(1 << 30)];
        let ok = std::io::Read::read_exact(&mut reader, &mut body).is_ok();
        drop(reader);
        return if ok {
            pass(s, shared, &line, &headers, &body)
        } else {
            respond(s, "400 Bad Request", "text/plain", b"")
        };
    }
    // A page's worker timings: kept whole, the latest replacing the last.
    if path == "/__mote/perf" {
        let mut len = 0usize;
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                break;
            }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0u8; len.min(1 << 20)];
        if std::io::Read::read_exact(&mut reader, &mut body).is_ok() {
            let _ = std::fs::write(&shared.perf, &body);
        }
        drop(reader);
        return respond(s, "204 No Content", "text/plain", b"");
    }
    drop(reader);
    if path == "/__mote" {
        let mut s = s;
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\n";
        if s.write_all(head.as_bytes()).is_err() {
            return;
        }
        let seen = shared.version.load(Ordering::SeqCst);
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let msg = if shared.version.load(Ordering::SeqCst) != seen { "data: reload\n\n" } else { ": \n\n" };
            if s.write_all(msg.as_bytes()).and_then(|_| s.flush()).is_err() || msg.starts_with('d') {
                return;
            }
        }
    }
    // A path with an extension is a file beside the entry; anything else is the app.
    let name = path.trim_start_matches('/');
    // (What the back end keeps, in `.data` beside the entry, is not a file of the page's.)
    if name.starts_with(".data") {
        return respond(s, "404 Not Found", "text/plain", b"not found");
    }
    if name.contains('.') && !name.contains("..") {
        if let Some(bytes) = shared.assets.lock().unwrap().get(name).cloned() {
            respond(s, "200 OK", content_type(name), &bytes);
            return;
        }
        match std::fs::read(root.join("public").join(name)).or_else(|_| std::fs::read(root.join(name))) {
            Ok(bytes) => respond(s, "200 OK", content_type(name), &bytes),
            // (A battery the page asks for, which a build would have written beside it: there
            // is no build here, so it is answered from the compiler's own copy.)
            Err(_) => match crate::build::battery_at(name) {
                Some(bytes) => respond(s, "200 OK", content_type(name), bytes),
                None => respond(s, "404 Not Found", "text/plain", b"not found"),
            },
        }
        return;
    }
    // An address inside the app lives after `#`: `/clean` typed as a path is
    // sent to `/#/clean`, or it would quietly show the front page.
    // (Unless its routes are paths, `routes=paths`: then every path is answered with the page.)
    // (While the last build failed, the page is what is wrong with it: 503, to be asked again,
    // and `x-mote-build: failed`, for a test to tell it from the app.)
    if let Some(error) = shared.error.lock().unwrap().clone() {
        let mut s = s;
        let head = format!(
            "HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nRetry-After: 1\r\nCache-Control: no-store\r\nx-mote-build: failed\r\nConnection: close\r\n\r\n",
            error.len()
        );
        let _ =
            s.write_all(head.as_bytes()).and_then(|_| s.write_all(if head_asked() { b"" } else { error.as_bytes() }));
        return;
    }
    let html = shared.html.lock().unwrap().clone();
    if !name.is_empty() && !paths_page(html.as_bytes()) {
        return redirect(s, name);
    }
    let mut s = s;
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nx-mote-build: {}\r\nConnection: close\r\n\r\n",
        html.len(),
        shared.build.load(Ordering::SeqCst)
    );
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(if head_asked() { b"" } else { html.as_bytes() }));
}

/// Restarts the desktop local host (`desktop/host.js`) on the fixed dev loopback port
/// with the session's `MOTE_DESKTOP_TOKEN`, waiting until `/readyz` responds 200.
fn desk_restart(shared: &Arc<Shared>, entry: &Path, next: Option<&Desk>) {
    let Some(token) = shared.desk_token.as_deref() else { return };
    let base = std::env::temp_dir().join(format!("mote-dev-desk-{}", shared.desk_port));
    let mut held = shared.desk.lock().unwrap();
    stop(&mut held, &base);
    let Some((js, map)) = next else { return };
    let dir = base.join("desktop");
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join("host.js"), js)) {
        eprintln!("mote: can't write desktop host to {}: {e}", dir.display());
        return;
    }
    if let Some(m) = map {
        let _ = std::fs::write(dir.join("host.js.map"), m);
    }
    let mut cmd = std::process::Command::new("bun");
    cmd.arg(dir.join("host.js"))
        .arg("--port")
        .arg(shared.desk_port.to_string())
        .env("MOTE_DESKTOP_TOKEN", token)
        .env("MOTE_DEV", "1");
    if std::env::var_os("MOTE_DATA").is_none() {
        cmd.env("MOTE_DATA", entry.parent().unwrap_or(Path::new(".")).join(".data"));
    }
    match cmd.spawn() {
        Ok(c) => {
            let _ = std::fs::write(base.join("pid"), c.id().to_string());
            *held = Some(c);
        }
        Err(e) => {
            eprintln!("mote: desktop local host needs Bun, and `bun` would not start: {e}");
            return;
        }
    }
    drop(held);
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until {
        if says_ready(shared.desk_port) {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

pub fn serve(entry: &Path, port: u16) -> ExitCode {
    serve_inner(entry, port, false, None)
}

pub fn serve_desktop(entry: &Path, port: u16, remote: Option<&str>) -> ExitCode {
    serve_inner(entry, port, true, remote)
}

fn serve_inner(entry: &Path, port: u16, desktop_mode: bool, remote: Option<&str>) -> ExitCode {
    let shell_bin = if desktop_mode {
        match crate::desktop::find_shell() {
            Ok(p) => Some(p),
            Err(e) => {
                eprintln!("mote: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("mote: can't listen on port {port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let desk_port = if desktop_mode {
        TcpListener::bind(("127.0.0.1", 0))
            .ok()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port())
            .unwrap_or_else(|| port.wrapping_add(2))
    } else {
        0
    };
    let desk_token = desktop_mode.then(crate::desktop::random_token);
    BACK_PORT.store(port.wrapping_add(1) as u64, Ordering::SeqCst);
    let perf = crate::perf::path(entry);
    let _ = std::fs::remove_file(&perf);
    let shared = Arc::new(Shared {
        back: Mutex::new(None),
        back_port: port.wrapping_add(1),
        desk: Mutex::new(None),
        desk_port,
        desk_token: desk_token.clone(),
        title: Mutex::new("Mote".into()),
        up: Mutex::new(Up::Off("this program has no back end (no `server fn`)")),
        upped: Condvar::new(),
        starts: AtomicU64::new(0),
        html: Mutex::new(String::new()),
        assets: Mutex::new(HashMap::new()),
        error: Mutex::new(None),
        build: AtomicU64::new(0),
        failed: AtomicBool::new(false),
        routes: Mutex::new(Vec::new()),
        pending: Mutex::new(None),
        version: AtomicU64::new(0),
        perf,
    });
    let (mut files, again) = take(&shared, entry, Vec::new());
    if desktop_mode {
        println!("desktop dev: http://127.0.0.1:{port}");
    } else {
        println!("http://localhost:{port}");
    }

    if let Some(shell) = shell_bin {
        let title = shared.title.lock().unwrap().clone();
        let mut cmd = std::process::Command::new(&shell);
        cmd.args(["--dev-url", &format!("http://127.0.0.1:{port}"), "--title", &title, "--inspector"]);
        if let Some(tok) = &desk_token {
            cmd.args(["--host-url", &format!("http://127.0.0.1:{desk_port}"), "--host-token", tok]);
        }
        if let Some(r) = remote {
            cmd.args(["--remote", r]);
        }
        match cmd.spawn() {
            Ok(mut child) => {
                let cleanup = shared.clone();
                std::thread::spawn(move || {
                    let _ = child.wait();
                    stop(
                        &mut cleanup.desk.lock().unwrap(),
                        &std::env::temp_dir().join(format!("mote-dev-desk-{}", cleanup.desk_port)),
                    );
                    stop(
                        &mut cleanup.back.lock().unwrap(),
                        &std::env::temp_dir().join(format!("mote-dev-{}", cleanup.back_port)),
                    );
                    std::process::exit(0);
                });
            }
            Err(e) => {
                eprintln!("mote: failed to launch desktop shell {}: {e}", shell.display());
                return ExitCode::FAILURE;
            }
        }
    }

    let (watch, entry2) = (shared.clone(), entry.to_path_buf());
    std::thread::spawn(move || {
        let mut last = if again { Vec::new() } else { stamp(&files) };
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let mut now = stamp(&files);
            if now == last {
                continue;
            }
            // (A save is waited out: an editor may write a file in more than one go, and a build
            // of half of it is not the program. As long as a second, at most.)
            for _ in 0..25 {
                std::thread::sleep(Duration::from_millis(40));
                let again = stamp(&files);
                if again == now {
                    break;
                }
                now = again;
            }
            let again;
            (files, again) = take(&watch, &entry2, files);
            last = if again { Vec::new() } else { stamp(&files) };
        }
    });

    let root = entry.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    for s in listener.incoming().flatten() {
        let (shared, root) = (shared.clone(), root.clone());
        std::thread::spawn(move || handle(s, &shared, &root));
    }
    ExitCode::SUCCESS
}

/// Builds the program and puts what it built in place: the back end started afresh (and
/// waited for), then the page, then every open page told to reload. A build that fails keeps
/// the last good back end and its routes, and its page is what is wrong. What is watched
/// next is said back (after a failure, what was watched before and the entry).
fn take(shared: &Arc<Shared>, entry: &Path, watched: Vec<PathBuf>) -> (Vec<PathBuf>, bool) {
    let began = SystemTime::now();
    let (title, html, assets, files, server, desk, ok) = build(entry);
    let files = if ok {
        *shared.title.lock().unwrap() = title;
        let routes = server.as_ref().map(|s| s.2.clone()).unwrap_or_default();
        *shared.pending.lock().unwrap() = Some((html.clone(), assets.clone(), routes));
        desk_restart(shared, entry, desk.as_ref());
        back(shared, entry, server.as_ref().map(|s| (s.0.as_str(), s.1.as_slice(), html.as_str(), &assets)));
        shared.swap();
        files
    } else {
        *shared.error.lock().unwrap() = Some(html);
        shared.failed.store(true, Ordering::SeqCst);
        let mut files = watched;
        if !files.iter().any(|f| f == entry) {
            files.push(entry.to_path_buf());
        }
        files
    };
    shared.version.fetch_add(1, Ordering::SeqCst);
    // (Whether a file was saved again while it was built: then it is built again.)
    let again = stamp(&files).iter().any(|t| t.is_some_and(|t| t >= began));
    (files, again)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_file_rules_as_a_host_reads_them() {
        let dir = std::env::temp_dir().join(format!("mote-headers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(crate::policy::HEADERS_FILE),
            "# a comment\n/*\n  X-Content-Type-Options: nosniff\n  Cache-Control: no-cache\n  X-Two: a\n/assets/*\n  ! Cache-Control\n  Cache-Control: public, max-age=31536000, immutable\n/docs/:page\n  X-Two: b\nhttps://example.com/only\n  X-Only: yes\n",
        )
        .unwrap();
        let at = |p: &str| headers_of(&dir, p);
        assert_eq!(at("/"), "X-Content-Type-Options: nosniff\r\nCache-Control: no-cache\r\nX-Two: a\r\n");
        assert_eq!(
            at("/assets/a.1a2b3c4d.wasm"),
            "X-Content-Type-Options: nosniff\r\nX-Two: a\r\nCache-Control: public, max-age=31536000, immutable\r\n"
        );
        assert!(at("/docs/one").contains("X-Two: a, b\r\n"));
        assert!(!at("/docs/one/two").contains("X-Two: a, b"));
        assert!(at("/only").contains("X-Only: yes"));
        assert!(!at("/onlyx").contains("X-Only"));
        EXTRA.with(|e| *e.borrow_mut() = at("/"));
        assert_eq!(cache_line("no-store"), "");
        EXTRA.with(|e| *e.borrow_mut() = String::new());
        assert_eq!(cache_line("no-store"), "Cache-Control: no-store\r\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
