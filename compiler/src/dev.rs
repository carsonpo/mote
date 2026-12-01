//! `mote dev`: an HTTP server on `std` alone. It serves the compiled page,
//! polls the sources' modification times, and tells open pages to reload over
//! server-sent events. A program with `server fn`s has a back end too: it is
//! run with Bun on the next port up, started again on every change, and the
//! page's calls (`/rpc/…`) are passed on to it.

use crate::build::{compile, Mode};
use crate::view::esc;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// The back end's port, for the page to open its line to.
static BACK_PORT: AtomicU64 = AtomicU64::new(0);

struct Shared {
    /// The back end, while one runs, and the port it listens on.
    back: Mutex<Option<std::process::Child>>,
    back_port: u16,
    html: Mutex<String>,
    /// The paths of the program's routes (`server route`): a request for one is the back end's.
    routes: Mutex<Vec<String>>,
    version: AtomicU64,
    /// Where what the pages measure is kept (`perf.rs`).
    perf: PathBuf,
}

/// Starts the back end afresh (or stops it, when the program has none now).
fn back(shared: &Shared, entry: &Path, js: Option<(String, Vec<(&'static str, String)>)>) {
    let mut held = shared.back.lock().unwrap();
    if let Some(mut c) = held.take() {
        // (It is asked to stop first, so that it can stop the programs it started (`proc`); then made to.)
        let asked =
            std::process::Command::new("kill").arg(c.id().to_string()).stderr(std::process::Stdio::null()).status();
        for _ in 0..50 {
            if asked.is_err() || !matches!(c.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = c.kill();
        let _ = c.wait();
    }
    let dir = std::env::temp_dir().join(format!("mote-dev-{}", shared.back_port)).join("server");
    let file = dir.join("main.js");
    // (A back end left running by a `mote dev` that was stopped is holding the port: it is stopped first.)
    let pidfile = dir.join("pid");
    if let Ok(old) = std::fs::read_to_string(&pidfile) {
        if old.trim().chars().all(|c| c.is_ascii_digit()) && !old.trim().is_empty() {
            let _ = std::process::Command::new("kill").arg(old.trim()).stderr(std::process::Stdio::null()).status();
            std::thread::sleep(Duration::from_millis(80));
        }
        let _ = std::fs::remove_file(&pidfile);
    }
    let Some((js, maps)) = js else { return };
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, js)) {
        eprintln!("mote: can't write the back end to {}: {e}", file.display());
        return;
    }
    // (Its source maps beside it, as a build has them: a fault is told by its `.mote` lines.)
    for (name, map) in maps {
        let _ = std::fs::write(dir.join(name), map);
    }
    let mut cmd = std::process::Command::new("bun");
    // (What the back end logs is shown: it is this terminal's program too. `MOTE_DEV` lets
    // it tell the page why a call broke.)
    cmd.arg(&file).arg("--port").arg(shared.back_port.to_string()).env("MOTE_DEV", "1");
    // Its files and databases live beside the entry, in `.data`, unless told otherwise.
    if std::env::var_os("MOTE_DATA").is_none() {
        cmd.env("MOTE_DATA", entry.parent().unwrap_or(Path::new(".")).join(".data"));
    }
    match cmd.spawn() {
        Ok(c) => {
            let _ = std::fs::write(&pidfile, c.id().to_string());
            *held = Some(c);
        }
        Err(e) => eprintln!(
            "mote: this program has a back end (`server fn`), which runs on Bun, and `bun` would not start: {e}"
        ),
    }
}

/// A request for the back end (a call, a file, one of its routes), passed on as it came, and
/// its answer passed back.
fn pass(mut s: TcpStream, shared: &Shared, first: &str, headers: &[String], body: &[u8]) {
    let sorry = |s: TcpStream, why: &str| {
        respond(s, "502 Bad Gateway", "application/json", format!("{{\"e\":\"{why}\"}}").as_bytes())
    };
    if shared.back.lock().unwrap().is_none() {
        return sorry(s, "the back end is not running (it needs Bun: is `bun` installed?)");
    }
    // (It may still be starting.)
    let mut to = None;
    for _ in 0..40 {
        match TcpStream::connect(("127.0.0.1", shared.back_port)) {
            Ok(t) => {
                to = Some(t);
                break;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let Some(mut to) = to else { return sorry(s, "the back end did not answer") };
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
        return sorry(s, "the back end did not answer");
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
        return sorry(s, "the back end did not answer");
    }
    let _ = s.write_all(&answer);
}

/// What a back end is started with: its module, the source maps beside it, and the paths of its routes.
type Back = (String, Vec<(&'static str, String)>, Vec<String>);

fn build(entry: &Path) -> (String, Vec<PathBuf>, Option<Back>) {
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
            (
                // (Last in the page, so that the page's script stands where its map says: a module runs
                // after every plain script of the page, wherever that is.)
                format!("{}<script>self.__motews=\"ws://\"+location.hostname+\":{port}/live\"</script>", o.html),
                o.sources.into_iter().chain(o.js_files).collect(),
                // (A route is told among what the back end answers as "POST /hooks/:token".)
                o.server.map(|s| {
                    (s.0, maps, s.1.iter().filter_map(|n| n.split_once(' ').map(|p| p.1.to_string())).collect())
                }),
            )
        }
        Ok(o) => (o.html, o.sources.into_iter().chain(o.js_files).collect(), None),
        Err(errs) => {
            let text: Vec<String> = errs.iter().map(|d| d.human()).collect();
            for t in &text {
                eprintln!("{t}");
            }
            let page = format!(
                "<!doctype html><meta charset=utf-8><title>mote: error</title><pre style=\"font:14px ui-monospace,monospace;padding:16px;white-space:pre-wrap\">{}</pre><script>new EventSource(\"/__mote\").onmessage=()=>location.reload()</script>",
                esc(&text.join("\n"), false)
            );
            (page, vec![entry.to_path_buf()], None)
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

/// The lines under `/*` of a `_headers` file, as header lines.
fn headers_of(root: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(root.join(crate::policy::HEADERS_FILE)) else { return String::new() };
    let mut out = String::new();
    let mut every = false;
    for line in text.lines() {
        if !line.starts_with([' ', '\t']) {
            every = line.trim() == "/*";
        } else if every && line.contains(':') && !line.contains(['\r', '\n']) {
            out.push_str(line.trim());
            out.push_str("\r\n");
        }
    }
    out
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
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nVary: Accept-Encoding\r\n{}{}Connection: close\r\n\r\n",
        content_type(name),
        packed.as_ref().map_or(body.len(), |p| p.len()),
        if hashed { "public, max-age=31536000, immutable" } else { "no-store" },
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
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{}Connection: close\r\n\r\n",
        body.len(),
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

/// `mote serve`: the files of a built directory, as any static host would.
pub fn serve_dir(root: &Path, port: u16) -> ExitCode {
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
            EXTRA.with(|e| *e.borrow_mut() = headers_of(&root));
            let path = line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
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
    let html = shared.html.lock().unwrap().clone();
    if !name.is_empty() && !paths_page(html.as_bytes()) {
        return redirect(s, name);
    }
    respond(s, "200 OK", "text/html; charset=utf-8", html.as_bytes());
}

pub fn serve(entry: &Path, port: u16) -> ExitCode {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("mote: can't listen on port {port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    BACK_PORT.store(port.wrapping_add(1) as u64, Ordering::SeqCst);
    let (html, mut files, server) = build(entry);
    let perf = crate::perf::path(entry);
    let _ = std::fs::remove_file(&perf);
    let shared = Arc::new(Shared {
        back: Mutex::new(None),
        back_port: port.wrapping_add(1),
        html: Mutex::new(html),
        routes: Mutex::new(server.as_ref().map(|s| s.2.clone()).unwrap_or_default()),
        version: AtomicU64::new(0),
        perf,
    });
    back(&shared, entry, server.map(|s| (s.0, s.1)));
    println!("http://localhost:{port}");

    let (watch, entry2) = (shared.clone(), entry.to_path_buf());
    std::thread::spawn(move || {
        let mut last = stamp(&files);
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let now = stamp(&files);
            if now != last {
                let (html, f, server) = build(&entry2);
                *watch.routes.lock().unwrap() = server.as_ref().map(|s| s.2.clone()).unwrap_or_default();
                back(&watch, &entry2, server.map(|s| (s.0, s.1)));
                *watch.html.lock().unwrap() = html;
                files = f;
                last = stamp(&files);
                watch.version.fetch_add(1, Ordering::SeqCst);
            }
        }
    });

    let root = entry.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    for s in listener.incoming().flatten() {
        let (shared, root) = (shared.clone(), root.clone());
        std::thread::spawn(move || handle(s, &shared, &root));
    }
    ExitCode::SUCCESS
}
