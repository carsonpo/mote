//! A `.mote` entry file to one HTML document.

use crate::ast::*;
use crate::diag::Diag;
use crate::emit::Gen;
use crate::parse::{Parser, FILE_LINES};
use crate::pwa;
use crate::view::esc;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The argon2id battery, built from `batteries/argon2` by `build.rs`.
const ARGON2: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/argon2.wasm"));
/// ML-KEM-768 (`batteries/mlkem`) and the proof-of-work search (`batteries/pow`), for `crypto`.
const MLKEM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mlkem.wasm"));
const POW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pow.wasm"));
const ZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/zip.wasm"));
const XLSX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/xlsx.wasm"));
const IMG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/img.wasm"));
const MP4: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mp4.wasm"));
const AUD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/aud.wasm"));
const SCAN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/scan.wasm"));
/// Full-text search ranked by BM25 (`batteries/search`).
const SEARCH: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/search.wasm"));
/// What a font file says: its facts, a line laid out, outlines (`batteries/font`).
const FONT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/font.wasm"));
/// Text to a tree: code's tokens and brackets, a Markdown document (`batteries/syntax`).
const SYNTAX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/syntax.wasm"));
/// A grammar of the program's own read, and a text parsed by it (`batteries/grammar`).
const GRAMMAR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/grammar.wasm"));

thread_local! {
    /// Whether the program has a `grammar Name from "file"`: its texts are then parsed by the
    /// grammar battery, though nothing calls `syntax.grammar`.
    static GRAMMARS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// `mote migrate --to postgres`: the back end is built as the mover (runtime/server/move.mote,
    /// part MOVE) in place of the server: the runtime the program uses, and `MOVE(schema, plan)`.
    static MOVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The program's back end built as the mover of `mote migrate --to postgres`: its JavaScript, for
/// Bun to run with the data folder and the target (main.rs, `migrate_to`).
pub fn compile_move(entry: &Path) -> Result<Output, Vec<Diag>> {
    MOVING.set(true);
    let out = compile_with(entry, Mode::Single, &[]);
    MOVING.set(false);
    out
}

/// A chart's numbers: scales, reductions, layouts, the pointer (`batteries/plot`).
const PLOT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/plot.wasm"));
/// The rarer chart layouts: treemap, sunburst, Sankey (`batteries/layouts`).
const LAYOUTS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/layouts.wasm"));
/// PDF files made, read and changed (`batteries/pdf`).
const PDF: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pdf.wasm"));
/// HTML read as a browser reads it, held to an allow-list, and as text (`batteries/html`).
const HTMLB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/html.wasm"));
/// The `re` engine (`batteries/re`), for `re.*` on a page and on the back end.
const RE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/re.wasm"));
/// The legacy multi-byte character sets' decoders (batteries/charsets).
const CHARSETS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/charsets.wasm"));
/// SQLite as its own project builds it, pinned (`batteries/sqlite/README.md`),
/// and the JavaScript that drives it.
const SQLITE: &[u8] = include_bytes!("../../batteries/sqlite/sqlite3.wasm");
const SQLITE_GLUE: &str = include_str!("../../batteries/sqlite/glue.js");
include!(concat!(env!("OUT_DIR"), "/runtime_mote.rs"));

/// The glue as a page carries it: without its comment lines.
fn sqlite_glue() -> String {
    SQLITE_GLUE.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// A battery as a file of a build: the name it is asked for by here, the path it is written at
/// and fetched from (`assets/syntax.1a2b3c4d.wasm`: its contents' hash in the name, as an
/// asset's is, so the back end and any host that knows the convention serve it to be kept for
/// good), and its bytes.
pub struct Battery {
    pub name: &'static str,
    pub path: String,
    pub bytes: std::borrow::Cow<'static, [u8]>,
}

/// Every battery, as a file. (`sqlite.js` is SQLite's glue: the one that is not wasm.)
pub fn batteries() -> &'static [Battery] {
    static ALL: std::sync::OnceLock<Vec<Battery>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let wasm: [(&'static str, &'static [u8]); 20] = [
            ("argon2", ARGON2),
            ("mlkem", MLKEM),
            ("pow", POW),
            ("zip", ZIP),
            ("xlsx", XLSX),
            ("img", IMG),
            ("mp4", MP4),
            ("aud", AUD),
            ("scan", SCAN),
            ("search", SEARCH),
            ("font", FONT),
            ("syntax", SYNTAX),
            ("grammar", GRAMMAR),
            ("plot", PLOT),
            ("layouts", LAYOUTS),
            ("pdf", PDF),
            ("re", RE),
            ("html", HTMLB),
            ("charsets", CHARSETS),
            ("sqlite", SQLITE),
        ];
        let mut all: Vec<Battery> = wasm
            .into_iter()
            .map(|(name, bytes)| {
                let hash = pwa::hash(&[bytes]);
                Battery { name, path: format!("assets/{name}.{}.wasm", &hash[..8]), bytes: bytes.into() }
            })
            .collect();
        let glue = sqlite_glue().into_bytes();
        let hash = pwa::hash(&[&glue]);
        all.push(Battery { name: "sqlite.js", path: format!("assets/sqlite.{}.js", &hash[..8]), bytes: glue.into() });
        all
    })
}

/// The battery written at `path` in a build, if it is one: what `mote dev` answers with, having
/// no build to read it from.
pub fn battery_at(path: &str) -> Option<&'static [u8]> {
    batteries().iter().find(|b| b.path == path).map(|b| &*b.bytes)
}

/// How a page carries its batteries: as files beside it, each fetched when it is first needed
/// (`mote build`, `mote dev`), or inside itself (`mote build --single`, which is one file and
/// opens from `file://`, where there is nothing to fetch; and `mote test`).
struct Carry {
    files: bool,
    /// The batteries the page names, in the order it came to them: what the build writes.
    named: std::cell::RefCell<Vec<&'static str>>,
}

impl Carry {
    /// What stands in the page for battery `name`: its path, or its wasm deflated, as base64.
    /// (A path has a `.` in it and base64 never has: the runtime tells them apart by that.)
    fn of(&self, name: &'static str) -> String {
        let b = batteries().iter().find(|b| b.name == name).expect("a battery by that name");
        if self.files {
            let mut named = self.named.borrow_mut();
            if !named.contains(&name) {
                named.push(name);
            }
            return b.path.clone();
        }
        if name == "sqlite.js" {
            return pwa::base64(&b.bytes);
        }
        pwa::base64(&crate::flate::deflate(&b.bytes, 9))
    }

    /// The files to write: each battery the page named.
    fn written(&self) -> Vec<(String, Vec<u8>)> {
        let named = self.named.borrow();
        batteries().iter().filter(|b| named.contains(&b.name)).map(|b| (b.path.clone(), b.bytes.to_vec())).collect()
    }
}

/// The runtime's files written in Mote: each one's path under `runtime/` and its text. They are
/// the ones built into the compiler, or, when `MOTE_RUNTIME` names a folder, the ones there now
/// (so the runtime can be worked on without building the compiler again).
pub fn runtime_files() -> Vec<(String, String)> {
    fn walk(dir: &Path, rel: &str, all: &mut Vec<(String, String)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut es: Vec<_> = rd.flatten().collect();
        es.sort_by_key(|e| e.file_name());
        for e in es {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                walk(&e.path(), &format!("{rel}{name}/"), all);
            } else if name.ends_with(".mote") {
                all.push((format!("{rel}{name}"), std::fs::read_to_string(e.path()).unwrap_or_default()));
            }
        }
    }
    match std::env::var("MOTE_RUNTIME") {
        Ok(dir) if !dir.is_empty() => {
            let mut all = Vec::new();
            walk(Path::new(&dir), "", &mut all);
            all
        }
        _ => RUNTIME_MOTE.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect(),
    }
}

/// The parts of the runtime that are written in Mote, compiled: the page's (`runtime/page/`
/// and `runtime/shared/`) or the back end's (`runtime/server/` and `runtime/shared/`).
pub fn mote_parts(server: bool) -> Result<Vec<crate::sys::Part>, Vec<String>> {
    let other = if server { "page/" } else { "server/" };
    let files: Vec<(String, String)> = runtime_files().into_iter().filter(|(n, _)| !n.starts_with(other)).collect();
    crate::sys::compile(&files, &[])
}

/// The same, kept for the life of the process. A runtime that does not compile is the
/// compiler's own fault, and stops it.
fn mote_parts_kept(server: bool) -> &'static [crate::sys::Part] {
    static PAGE: std::sync::OnceLock<Vec<crate::sys::Part>> = std::sync::OnceLock::new();
    static SERVER: std::sync::OnceLock<Vec<crate::sys::Part>> = std::sync::OnceLock::new();
    (if server { &SERVER } else { &PAGE }).get_or_init(|| match mote_parts(server) {
        Ok(p) => p,
        Err(errs) => {
            for e in errs {
                eprintln!("runtime/{e}");
            }
            eprintln!("mote: its own runtime does not compile");
            std::process::exit(70);
        }
    })
}

/// A built app's `self.mote` before `mote.js` is there: every call takes the file, then is made.
const AGENT_STUB: &str = "<script>{let d=0;const l=()=>LOAD,p=g=>new Proxy({},{get:(t,k)=>k==\"then\"?void 0:k==\"clock\"?p(()=>self.mote.clock):(...a)=>l().then(()=>g()[k](...a))});self.mote||(self.mote=p(()=>self.mote),self.MOTE_AGENT&&l())}</script>";
const BASE_CSS: &str = ":root{color-scheme:light dark;font:16px/1.5 system-ui}*{box-sizing:border-box}body{margin:0}";
/// What a `mote dev` page adds: reload when the server says so, and time
/// every worker call (`__hp` is called by the pool with the call's name, the
/// time from sending to answer and the time the worker spent), posting the
/// totals back once a second for `mote check --perf`.
/// Run first on a page, in each of its workers and in the back end: a fn's `constructor` is no
/// longer `Function` (nor its async and generator kin), which would run any text as code. A
/// program cannot write `constructor` (H246), but a key it computes (`o[k]`) could be that word;
/// after this, what it finds there only refuses. (Stand-ins keep their names, for the host's own
/// printing of values.)
pub const HARDEN: &str = "function MOTEH(){for(const f of[function(){},async function(){},function*(){},async function*(){}]){const p=Object.getPrototypeOf(f),n=p.constructor.name,s={[n]:function(){throw new TypeError(\"Mote does not run text as code\")}}[n];Object.defineProperty(p,\"constructor\",{value:s})}}MOTEH();";
const RELOAD: &str = "<script>new EventSource(\"/__mote\").onmessage=()=>location.reload();{const p={};let d=0;self.__hp=(n,t,w)=>{const e=p[n]||=[0,0,0,0];e[0]++;e[1]+=t;e[2]+=w;e[3]=Math.max(e[3],t-w);d=1};setInterval(()=>{d&&(d=0,fetch(\"/__mote/perf\",{method:\"POST\",body:Object.entries(p).map(([k,v])=>k+\" \"+v.join(\" \")).join(\"\\n\")}))},1000)}</script>";

pub struct Output {
    pub title: String,
    pub html: String,
    /// Bytes of JavaScript in the document, runtime included.
    pub js: usize,
    /// Every source file read, for the dev server to watch.
    pub sources: Vec<PathBuf>,
    /// The `extern js` files the program names: watched by the dev server too.
    pub js_files: Vec<PathBuf>,
    /// The files that go beside `index.html`: name and bytes.
    pub files: Vec<(String, Vec<u8>)>,
    /// Named values copied to a worker (`mote check --perf`).
    pub notes: Vec<Diag>,
    /// The page's fns that run in a worker when an action calls them, and those that would
    /// and are kept on the page by `main fn` or `fns main` (`mote check --perf`).
    pub placed: (Vec<String>, Vec<String>),
    /// The back end, when the program has `server fn`s: a module Bun runs
    /// (`server/main.js`), the calls it answers, and the fns that are in it
    /// and not in the page.
    pub server: Option<(String, Vec<String>, Vec<String>)>,
    /// The back end described, as `server/api.json` holds it (`api.rs`): there when `server` is.
    pub api: Option<String>,
    /// The program's models, if it has any: what `schema.lock` is to hold, and who may do what.
    pub models: Option<Models>,
    /// Every `env("KEY")` the program reads by a written key, and where (`ops.rs`).
    pub env: Vec<(String, Vec<String>)>,
    /// The program itself, when it has a back end: what `mote check --access` reads (`access.rs`).
    pub program: Option<crate::access::Program>,
    /// The warnings, every kind in the one list: what does not stop a build and is worth
    /// changing (`H144`: something waits inside `atomic`), and what is not wrong yet and will be
    /// (`H134`: a `server fn` with no `requires` where people sign in). `mote check` says each
    /// (`warning[…]`; with `--json`, `"severity":"warning"`), and `--strict` makes errors of
    /// them all; `build` and `dev` say a line for each kind that has one (`guard::warned`).
    pub warnings: Vec<Diag>,
    /// Where the compiler's checks stop: each `extern js` file with the fns declared of it, and
    /// each `extern script` (js.rs `edge`). `mote check` and `--access` say them, for a reviewer.
    pub edge: Vec<String>,
    /// The addresses `mote build` writes drawn, as files, for a host that only serves files: `/`
    /// and each route whose path is written out. Only for a program that says `render=ahead` and
    /// has no back end of its own (nothing but its files to ask); empty otherwise.
    pub drawn: Vec<String>,
    /// Every `secret("KEY")` the program reads, and where: the back end does not start without them.
    pub secrets: Vec<(String, Vec<String>)>,
    /// The source maps (`srcmap.rs`): of the page's script, as it stands in `index.html`, when it
    /// has one; and of `server/main.js`, when there is a back end. `mote build` writes them as
    /// `server/page.map` and `server/main.js.map`, where nothing is served.
    pub page_map: Option<String>,
    pub server_map: Option<String>,
    /// The desktop local host, when the program has `native fn`s: a module Bun runs locally
    /// (`desktop/host.js`, bound to 127.0.0.1 with `MOTE_DESKTOP_TOKEN`), and the calls it answers.
    pub desktop_host: Option<(String, Vec<String>)>,
    pub desktop_map: Option<String>,
}

pub struct Models {
    /// `schema.lock` beside the entry, and its new text when this build changes it.
    pub lock: Option<(PathBuf, String)>,
    /// The statements this build adds for databases to run, and whether each is the browser's.
    pub pending: Vec<(bool, String)>,
    pub version: u32,
    /// Who may do what from the page, a line a model.
    pub table: Vec<String>,
    /// The declarations themselves (`mote check --against`).
    pub schema: crate::model::Schema,
}

/// Writes `schema.lock` if this build changed it. (`mote check` does not: it only looks.)
pub fn keep_lock(o: &Output) -> Result<(), String> {
    match o.models.as_ref().and_then(|m| m.lock.as_ref()) {
        Some((path, text)) => std::fs::write(path, text).map_err(|e| format!("can't write {}: {e}", path.display())),
        None => Ok(()),
    }
}

/// The program's shapes as written: what a typed read of a table is told of them.
fn shape_tys(body: &Body) -> HashMap<String, Vec<(String, Ty)>> {
    body.items
        .iter()
        .filter_map(|it| match it {
            Item::Shape { name, fields, .. } => Some((name.clone(), fields.clone())),
            _ => None,
        })
        .collect()
}

/// A type as the back end checks an argument against it (`runtime/server/serve.mote`, VAL).
fn wire(t: &Ty, shapes: &HashSet<String>) -> String {
    match t {
        Ty::Name(n, _) => match n.as_str() {
            // (An `id` is a text and a `time` a number here as they are to the checker: a
            // `requires` test may be handed either, and what it is handed has been checked.)
            "string" | "id" => "\"s\"".into(),
            "number" | "int" | "time" => "\"n\"".into(),
            "bool" => "\"b\"".into(),
            "bytes" => "\"y\"".into(),
            n if shapes.contains(n) => format!("[\"$\",{}]", crate::diag::json_str(n)),
            _ => "\"j\"".into(),
        },
        Ty::Array(t) => format!("[\"a\",{}]", wire(t, shapes)),
        Ty::Opt(t) => format!("[\"o\",{}]", wire(t, shapes)),
        Ty::Record(fs) => {
            let all: Vec<String> =
                fs.iter().map(|(k, t)| format!("{}:{}", crate::diag::json_str(k), wire(t, shapes))).collect();
            format!("[\"r\",{{{}}}]", all.join(","))
        }
        Ty::Unknown => "\"j\"".into(),
    }
}

/// The runtime's parts for one side, each after the parts it needs (a part's own lines may
/// run when the page loads, and read what those made).
fn sections(server: bool) -> Vec<&'static crate::sys::Part> {
    let parts = mote_parts_kept(server);
    let mut out: Vec<&'static crate::sys::Part> = Vec::new();
    fn place(
        p: &'static crate::sys::Part,
        parts: &'static [crate::sys::Part],
        out: &mut Vec<&'static crate::sys::Part>,
        depth: u32,
    ) {
        if out.iter().any(|o| o.name == p.name) || depth > 64 {
            return;
        }
        for n in &p.needs {
            if let Some(d) = parts.iter().find(|q| &q.name == n) {
                place(d, parts, out, depth + 1);
            }
        }
        if !out.iter().any(|o| o.name == p.name) {
            out.push(p);
        }
    }
    for p in parts {
        place(p, parts, &mut out, 0);
    }
    out
}

thread_local! {
    /// What the program being built asked of how it is delivered, as the letters the runtime's
    /// own `if STRICT` and `if ASK` are settled by (`sys::pick`): "S", "A", both or neither.
    static ASKED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn asked() -> String {
    ASKED.with(|a| a.borrow().clone())
}

/// The parts `used` names, with all they need, as JavaScript; and the names asked for that no part has.
fn runtime_for(used: &BTreeSet<&'static str>, server: bool) -> (String, Vec<String>) {
    let secs = sections(server);
    let want = parts_with_needs(used, server);
    let missing: Vec<String> =
        want.iter().filter(|w| !secs.iter().any(|s| s.name == **w)).map(|w| w.to_string()).collect();
    // (Where a `b.text` can be given a legacy multi-byte set's label, the charsets battery reads
    // it: `if CHARSETS` in the runtime, and part TXB.)
    let mut on = if want.contains("TXB") { format!("{}C", asked()) } else { asked() };
    // (A page that makes passkeys and has workers carries a passkey's result to them with its
    // hidden PRF output: `if PASSKEY` in workers.mote, part PKY's `pkyCarry`.)
    if want.contains("PKW") {
        on.push('P');
    }
    // (A back end where `fail` says something for the log (part FKL) says it on its call's line: `if LOGGED` in serve.mote.)
    if want.contains("FKL") {
        on.push('L');
    }
    // (Each part after a mark of which it is, for the source maps: srcmap.rs.)
    let mut js: String = secs
        .iter()
        .filter(|s| want.contains(s.name.as_str()))
        .map(|s| format!("{}{}\n", crate::srcmap::part(&s.name), crate::sys::pick(&s.js, &on)))
        .collect();
    // `re` runs its own engine where it is called, not in a worker. Part REI makes it from the
    // wasm, deflated, as base64, beside it: on the back end, and in a page that is one file. (A
    // page of a build fetches it as a file, part REQ: `finish` says where.)
    if want.contains("REI") {
        static PACKED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let packed = PACKED.get_or_init(|| pwa::base64(&crate::flate::deflate(RE, 9)));
        js = format!("const REW=\"{packed}\";\n{js}");
    }
    // The charsets battery, on the back end: inside it, deflated, as base64, made when a text is
    // first read in one of those sets. (A page's is put in by `finish`.)
    if server && want.contains("TXB") {
        static PACKED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let packed = PACKED.get_or_init(|| pwa::base64(&crate::flate::deflate(CHARSETS, 9)));
        js = format!("const CSW=\"{packed}\";\n{js}");
    }
    (js, missing)
}

/// The exact page runtime parts in `parts` (without expanding `needs`), picked with the
/// conditional flags implied by `all`. Used for split route chunks carrying only exclusive parts.
fn runtime_exact(parts: &BTreeSet<&'static str>, all: &BTreeSet<&'static str>) -> String {
    let secs = sections(false);
    let mut on = if all.contains("TXB") { format!("{}C", asked()) } else { asked() };
    if all.contains("PKW") {
        on.push('P');
    }
    if all.contains("FKL") {
        on.push('L');
    }
    secs.iter()
        .filter(|s| parts.contains(s.name.as_str()))
        .map(|s| format!("{}\n", crate::sys::pick(&s.js, &on)))
        .collect()
}

/// The parts `used` names, and all they need.
fn parts_with_needs(used: &BTreeSet<&'static str>, server: bool) -> BTreeSet<&'static str> {
    let secs = sections(server);
    let mut want: BTreeSet<&'static str> = used.iter().copied().collect();
    loop {
        let n = want.len();
        for p in &secs {
            if want.contains(p.name.as_str()) {
                want.extend(p.needs.iter().map(|s| s.as_str()));
            }
        }
        if want.len() == n {
            break;
        }
    }
    // (A page that makes passkeys and has workers: part PKW, `if PASSKEY` in workers.mote. Here,
    // so what the build reads back (`unsupplied`) knows it comes too.)
    if !server && want.contains("PKY") && want.contains("WK") {
        want.insert("PKW");
    }
    want
}

/// What `code` (the compiler's own writing, not the runtime's) calls by a name a part of the
/// runtime ships, where that part is not among the parts `used` brings: each would stop the
/// file with a `ReferenceError` where it runs. As "`NAME` (part P)".
pub(crate) fn unsupplied(code: &str, used: &BTreeSet<&'static str>, server: bool) -> Vec<String> {
    let want = parts_with_needs(used, server);
    let secs = sections(server);
    let mut out = Vec::new();
    for name in crate::jscheck::names(code) {
        if let Some(p) = secs.iter().find(|p| p.defines.iter().any(|d| d == name)) {
            if !want.contains(p.name.as_str()) {
                out.push(format!("`{name}` (part {})", p.name));
            }
        }
    }
    out
}

/// What the build finds wrong with JavaScript it wrote, read back before it ships (`jscheck.rs`):
/// a fault of the compiler's, never of the program; said so, with where it is, to be reported.
/// `what` says which file; `mine` is the compiler's own writing in it, `used` the parts it carries.
pub(crate) fn written_wrong(
    what: &str,
    js: &str,
    mine: &str,
    used: &BTreeSet<&'static str>,
    server: bool,
) -> Vec<Diag> {
    let mut errs = Vec::new();
    let missing = unsupplied(mine, used, server);
    if !missing.is_empty() {
        let msg = format!("internal: {what} would call {}, which the build did not put in it", missing.join(", "));
        errs.push(Diag::new((1, 1), "H535", &msg).fix(INTERNAL_FIX));
    }
    if let Err((at, why)) = crate::jscheck::check(js) {
        let (line, col, near) = crate::jscheck::place(js, at);
        let msg =
            format!("internal: {what} as written would not load: {why}, at its line {line}, column {col}: `{near}`");
        errs.push(Diag::new((1, 1), "H536", &msg).fix(INTERNAL_FIX));
    }
    errs
}

const INTERNAL_FIX: &str = "this is a fault of Mote's, not of the program: please report it, with the program (or the part of it that makes this); writing that part another way may go round it";

/// Where a part of the runtime is written: its file under `runtime/` and the line of its `part`.
fn part_place(name: &str, server: bool) -> Option<(String, u32)> {
    mote_parts_kept(server).iter().find(|p| p.name == name).map(|p| (p.file.clone(), p.line))
}

/// Where the build's name and the access report are put into a back end that asks for them.
const BUILD_MARK: &str = "@@mote-build@@";
/// Where the strict policy's words are put into a back end that sends them (`POLS(…)`, runtime/server/delivery.mote).
const POLICY_MARK: &str = "/*@@mote-policy@@*/null";
const ACCESS_MARK: &str = "/*@@mote-access@@*/null";

/// The back end's runtime (`runtime/server/` and `runtime/shared/`). A name that is no part of
/// it is the page's alone, and is handed back as the second result.
fn server_runtime(used: &BTreeSet<&'static str>) -> (String, Vec<String>) {
    runtime_for(used, true)
}

/// The page's runtime (`runtime/page/` and `runtime/shared/`): the parts `used` needs.
fn runtime(used: &BTreeSet<&'static str>) -> String {
    runtime_for(used, false).0
}

/// Where plain fns run, as the project's `mote.toml` says it once (the nearest at or above
/// the entry): `fns = "main"` at its top for the project's own files, and under `[fns]` a
/// line for a package, `engine = "main"`. A file's own `fns …` line is said after, and wins.
#[derive(Default)]
struct Placing {
    /// The folder of the `mote.toml`, and what its top says.
    own: Option<(PathBuf, u8)>,
    /// Each package's folder, and what `[fns]` says of it.
    packages: Vec<(PathBuf, u8)>,
    /// Each package of `[packages]` by its name: a `use "pkg:name/…"` anywhere in the program,
    /// a package's own files too, is looked up here first.
    names: Vec<(String, PathBuf)>,
}

impl Placing {
    fn read(entry: &Path, errs: &mut Vec<Diag>) -> Placing {
        let start = entry.canonicalize().unwrap_or(entry.to_path_buf());
        let mut dir = start.parent();
        while let Some(d) = dir {
            let file = d.join("mote.toml");
            let Ok(text) = std::fs::read_to_string(&file) else {
                dir = d.parent();
                continue;
            };
            let mut refuse = |line: usize, msg: String, fix: &str| {
                let mut e = Diag::new((line as u32 + 1, 1), "H102", &msg).fix(fix);
                e.file = file.display().to_string();
                errs.push(e);
            };
            let words =
                "\"main\" (on the page), \"off\" (in a worker, each that can go) or \"auto\" (as the compiler finds)";
            let word = |v: &str| match v.trim().trim_matches('"') {
                "auto" => Some(0),
                "off" => Some(1),
                "main" => Some(2),
                _ => None,
            };
            let mut section = "";
            let mut own = 0;
            let mut folders: Vec<(&str, PathBuf)> = Vec::new();
            let mut said: Vec<(usize, &str, u8)> = Vec::new();
            for (i, line) in text.lines().map(|l| l.split('#').next().unwrap_or("").trim()).enumerate() {
                if line.starts_with('[') {
                    section = line;
                    continue;
                }
                let Some((k, v)) = line.split_once('=') else { continue };
                let k = k.trim();
                match section {
                    "[packages]" => {
                        let folder = d.join(v.trim().trim_matches('"'));
                        folders.push((k, folder.canonicalize().unwrap_or(folder)));
                    }
                    "" | "[fns]" if section == "[fns]" || k == "fns" => match word(v) {
                        Some(w) if section.is_empty() => own = w,
                        Some(w) => said.push((i, k, w)),
                        None => refuse(i, format!("`{line}`: {} is not a place fns run", v.trim()), words),
                    },
                    _ => {}
                }
            }
            let names: Vec<(String, PathBuf)> = folders.iter().map(|(k, f)| (k.to_string(), f.clone())).collect();
            let mut packages: Vec<(PathBuf, u8)> = Vec::new();
            for (i, name, w) in said {
                match folders.iter().find(|f| f.0 == name) {
                    Some((_, folder)) => packages.push((folder.clone(), w)),
                    None => refuse(
                        i,
                        format!("`[fns]` names `{name}`, and `[packages]` has no `{name}`"),
                        "under [fns], a line for a package of [packages]: engine = \"main\"; the project's own files are `fns = \"main\"` at the top of mote.toml",
                    ),
                }
            }
            // (A package that says nothing is as the compiler finds, whatever the project says of its own files.)
            for (_, folder) in folders {
                if !packages.iter().any(|p| p.0 == folder) {
                    packages.push((folder, 0));
                }
            }
            return Placing { own: Some((d.to_path_buf(), own)), packages, names };
        }
        Placing::default()
    }

    /// Which package `file` is in (the innermost if one is inside another), numbered from 1; 0 if none.
    fn package_of(&self, file: &Path) -> u32 {
        let real = file.canonicalize().unwrap_or(file.to_path_buf());
        let found = self.packages.iter().enumerate().filter(|(_, p)| real.starts_with(&p.0));
        found.max_by_key(|(_, p)| p.0.components().count()).map(|(i, _)| i as u32 + 1).unwrap_or(0)
    }

    /// The name `[packages]` gives the package numbered `n` (from 1).
    fn name_of(&self, n: u32) -> String {
        let Some((folder, _)) = self.packages.get(n.saturating_sub(1) as usize) else { return String::new() };
        self.names.iter().find(|(_, f)| f == folder).map(|(k, _)| k.clone()).unwrap_or_default()
    }

    /// What is said of the fns of `file`: 0 nothing, 1 `off`, 2 `main`.
    fn of(&self, file: &Path) -> u8 {
        let real = file.canonicalize().unwrap_or(file.to_path_buf());
        // (The package it is in, the innermost if one is inside another; or else the project.)
        let inside = self.packages.iter().filter(|p| real.starts_with(&p.0)).max_by_key(|p| p.0.components().count());
        match (inside, &self.own) {
            (Some(p), _) => p.1,
            (None, Some((dir, own))) if real.starts_with(dir) => *own,
            _ => 0,
        }
    }
}

thread_local! {
    /// For an editor (`lsp.rs`): files as they stand in its windows, not yet saved, by their path;
    /// and the files the last program compiled was read from.
    pub static UNSAVED: std::cell::RefCell<std::collections::HashMap<PathBuf, String>> = Default::default();
    pub static READ: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn read_source(path: &Path) -> std::io::Result<String> {
    let real = path.canonicalize().unwrap_or(path.to_path_buf());
    match UNSAVED.with(|u| u.borrow().get(&real).cloned()) {
        Some(text) => Ok(text),
        None => std::fs::read_to_string(path),
    }
}

/// What a JSON file holds, as the program would have written it (`data name from "file"`).
fn data_expr(j: &crate::api::Json) -> Expr {
    use crate::api::Json;
    match j {
        Json::Null => Expr::None,
        Json::Bool(b) => Expr::Bool(*b),
        Json::Num(n) => match n.strip_prefix('-') {
            Some(rest) => Expr::Unary("-", Box::new(Expr::Num(rest.to_string()))),
            None => Expr::Num(n.clone()),
        },
        Json::Str(s) => Expr::Str(s.clone()),
        Json::Arr(xs) => Expr::Array(xs.iter().map(data_expr).collect()),
        Json::Obj(fs) => Expr::Object(fs.iter().map(|(k, v)| (k.clone(), data_expr(v))).collect()),
    }
}

/// An `api` declaration (`parse.rs`: `api$from`), as `openapi::make` takes it: its file, and its
/// lines read again from the source by their numbers.
pub fn api_said(it: &Item, src: &str) -> Option<(String, crate::openapi::Said)> {
    let Item::Derive { name, expr: Expr::Call(f, args), pos } = it else { return None };
    let (Expr::Id(n, _), [Expr::Str(rel), only, Expr::Array(lines)]) = (&**f, args.as_slice()) else { return None };
    if n != "api$from" {
        return None;
    }
    let only = match only {
        Expr::Array(xs) => {
            Some(xs.iter().map(|x| if let Expr::Str(s) = x { s.clone() } else { String::new() }).collect())
        }
        _ => None,
    };
    let all: Vec<&str> = src.lines().collect();
    let lines = lines
        .iter()
        .filter_map(|l| match l {
            Expr::Num(n) => n.parse::<u32>().ok(),
            _ => None,
        })
        .map(|l| {
            let local = (l % FILE_LINES) as usize;
            let text = all.get(local.saturating_sub(1)).copied().unwrap_or("");
            let text = text.split(" //").next().unwrap_or(text);
            ((l, 1 + (text.len() - text.trim_start().len()) as u32), text.trim().to_string())
        })
        .collect();
    Some((rel.clone(), crate::openapi::Said { name: name.clone(), pos: *pos, only, lines }))
}

/// `mote api expand app.mote [Name]`: the Mote each `api` of the file is made into.
pub fn api_expand(path: &Path, which: Option<&str>) -> Result<String, Vec<Diag>> {
    let src = read_source(path).map_err(|e| vec![Diag::new((1, 1), "H090", &format!("can't read the file: {e}"))])?;
    let mut p = Parser::in_file(&src, 0);
    let body = p.body();
    let mut out = String::new();
    let mut errs = Vec::new();
    for it in &body.items {
        let Some((rel, said)) = api_said(it, &src) else { continue };
        if which.is_some_and(|w| w != said.name) {
            continue;
        }
        let file = path.parent().unwrap_or(Path::new(".")).join(&rel);
        match read_source(&file) {
            Err(e) => errs.push(Diag::new(said.pos, "H322", &format!("can't read the OpenAPI file `{rel}`: {e}"))),
            Ok(text) => {
                let (made, mut wrong) = crate::openapi::make(&said, &text);
                errs.append(&mut wrong);
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&made);
            }
        }
    }
    for d in errs.iter_mut() {
        d.file = path.display().to_string();
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    if out.is_empty() {
        let what = which.map(|w| format!("no `api {w} from …`")).unwrap_or("no `api … from …`".into());
        return Err(vec![Diag::new((1, 1), "H322", &format!("{} has {what}", path.display()))
            .fix("api Pets from \"./pets.json\" only [\"listPets\"]")]);
    }
    Ok(out)
}

fn load(path: &Path, seen: &mut Vec<PathBuf>, errs: &mut Vec<Diag>, top: bool, placing: &Placing) -> Body {
    let shown = path.display().to_string();
    let src = match read_source(path) {
        Ok(s) => s,
        Err(e) => {
            let mut d = Diag::new((1, 1), "H090", &format!("can't read the file: {e}"));
            d.file = shown;
            errs.push(d);
            return Body::default();
        }
    };
    seen.push(path.to_path_buf());
    let mut p = Parser::in_file(&src, seen.len() as u32 - 1);
    p.fns = placing.of(path);
    let mut body = p.body();
    body.tree = std::mem::take(&mut p.tree);
    errs.append(&mut p.errs);
    // (An `extern js` file is found beside the file that names it.)
    crate::js::place(&mut body.items, path.parent().unwrap_or(Path::new(".")));
    // (So is a file of words, `words "de" from "./de.words"`: its lines are read as under a `words`.)
    for w in body.words.iter_mut() {
        let Some(rel) = w.from.clone() else { continue };
        let file = path.parent().unwrap_or(Path::new(".")).join(&rel);
        match read_source(&file) {
            Ok(text) => {
                seen.push(file);
                let mut p = Parser::in_file(&text, seen.len() as u32 - 1);
                w.lines = p.words_file();
                errs.append(&mut p.errs);
            }
            Err(_) => {
                let d = Diag::new(w.pos, "H254", &format!("no file `{rel}` beside this one")).fix(
                    "words \"de\" from \"./de.words\": a file of `key = \"text\"` lines, beside the file that names it",
                );
                errs.push(d);
            }
        }
    }
    let mut items = Vec::new();
    let mut starts = Vec::new();
    let mut fills = Vec::new();
    for it in std::mem::take(&mut body.items) {
        // `data prices from "./prices.json"`: the file is read here, and the name is what it holds,
        // written out (so it is the page's and the back end's alike: `ast::constant`).
        if let Item::Derive { name, expr, pos } = &it {
            let (call, ty) = match expr {
                Expr::Typed(inner, t) => (&**inner, Some(t.clone())),
                other => (other, None),
            };
            if let Expr::Call(f, args) = call {
                if let (Expr::Id(n, _), [Expr::Str(rel)]) = (&**f, args.as_slice()) {
                    if n == "data$from" {
                        let file = path.parent().unwrap_or(Path::new(".")).join(rel);
                        let is_text = matches!(&ty, Some(Ty::Name(t, _)) if t == "text" || t == "string");
                        let is_bytes = matches!(&ty, Some(Ty::Name(t, _)) if t == "bytes");
                        let mut made = Expr::None;
                        if !rel.is_empty() {
                            if is_bytes {
                                match std::fs::read(&file) {
                                    Err(e) => errs.push(
                                        Diag::new(*pos, "H333", &format!("can't read the data file `{rel}`: {e}")).fix(
                                            "a data file is beside this one: `data raw: bytes from \"./file.bin\"`",
                                        ),
                                    ),
                                    Ok(raw) => {
                                        let b64 = crate::pwa::base64(&raw);
                                        made = Expr::Call(
                                            Box::new(Expr::Id("data$bytes".into(), *pos)),
                                            vec![Expr::Str(b64)],
                                        );
                                    }
                                }
                            } else if is_text {
                                match read_source(&file) {
                                    Err(e) => errs.push(
                                        Diag::new(*pos, "H333", &format!("can't read the data file `{rel}`: {e}")).fix(
                                            "a data file is beside this one: `data page: text from \"./template.html\"`",
                                        ),
                                    ),
                                    Ok(read) => made = Expr::Str(read),
                                }
                            } else {
                                match read_source(&file) {
                                    Err(e) => errs.push(
                                        Diag::new(*pos, "H333", &format!("can't read the data file `{rel}`: {e}")).fix(
                                            "a data file is JSON, text or bytes beside this one: `data prices from \"./prices.json\"`",
                                        ),
                                    ),
                                    Ok(read) => match crate::api::parse(&read) {
                                        Ok(json) => made = data_expr(&json),
                                        Err(why) => {
                                            let mut d = Diag::new((1, 1), "H334", &format!("this is not JSON: {why}"));
                                            d.file = file.display().to_string();
                                            errs.push(d);
                                        }
                                    },
                                }
                            }
                        }
                        // (A file that could not be read has been said: nothing more is said of its type.)
                        let read = !matches!(made, Expr::None);
                        let ty = if is_text { Some(Ty::Name("string".into(), *pos)) } else { ty };
                        let expr = match ty {
                            Some(t) if read => Expr::Typed(Box::new(made), t),
                            _ if read => made,
                            _ => Expr::Raw("null".into()),
                        };
                        items.push(Item::Derive { name: name.clone(), expr, pos: *pos });
                        continue;
                    }
                }
            }
        }
        // `grammar Calc from "./calc.grammar"`: the file is read and checked here, and `Calc` is
        // its text and its rules (what `syntax.grammar` gives when it reads one as the program runs).
        if let Item::Derive { name, expr: Expr::Call(f, args), pos } = &it {
            if let (Expr::Id(n, _), [Expr::Str(rel)]) = (&**f, args.as_slice()) {
                if n == "grammar$from" {
                    let file = path.parent().unwrap_or(Path::new(".")).join(rel);
                    let mut text = String::new();
                    let mut rules = Vec::new();
                    match read_source(&file) {
                        Err(e) => errs.push(
                            Diag::new(*pos, "H310", &format!("can't read the grammar `{rel}`: {e}"))
                                .fix("a grammar is a file beside this one: `grammar Calc from \"./calc.grammar\"`"),
                        ),
                        Ok(read) => match crate::grammar::compile(&read) {
                            Ok(g) => {
                                let s = |v: &str| Expr::Str(v.to_string());
                                rules = g
                                    .rules
                                    .iter()
                                    .map(|r| {
                                        Expr::Object(vec![
                                            ("name".into(), s(&r.name)),
                                            ("token".into(), Expr::Bool(r.token)),
                                            ("colour".into(), s(&r.colour)),
                                        ])
                                    })
                                    .collect();
                                text = read;
                            }
                            // (Said of the grammar's own file, at the place in it.)
                            Err(w) => {
                                let mut d = Diag::new((w.line, w.col), "H311", &w.message);
                                d.file = file.display().to_string();
                                errs.push(d);
                            }
                        },
                    }
                    GRAMMARS.set(true);
                    let made =
                        Expr::Object(vec![("grammar".into(), Expr::Str(text)), ("rules".into(), Expr::Array(rules))]);
                    items.push(Item::Derive { name: name.clone(), expr: made, pos: *pos });
                    continue;
                }
            }
        }
        // `api Pets from "./pets.json" only [...]` + its lines: the file read here (`openapi.rs`), and
        // what is made of it parsed as though a file of it were used.
        if let Some(said) = api_said(&it, &src) {
            let (rel, said) = said;
            let file = path.parent().unwrap_or(Path::new(".")).join(&rel);
            let (source, mut wrong) = match read_source(&file) {
                Err(e) => (
                    String::new(),
                    vec![Diag::new(said.pos, "H322", &format!("can't read the OpenAPI file `{rel}`: {e}"))
                        .fix("an OpenAPI 3 file in JSON, kept beside this one: `api Pets from \"./pets.json\"`")],
                ),
                Ok(text) => crate::openapi::make(&said, &text),
            };
            errs.append(&mut wrong);
            if !source.is_empty() {
                seen.push(PathBuf::from(format!("{} (api {})", file.display(), said.name)));
                let mut p = Parser::in_file(&source, seen.len() as u32 - 1);
                let mut made = p.body();
                errs.append(&mut p.errs);
                items.append(&mut made.items);
            }
            continue;
        }
        if let Item::Use(rel, pos) = &it {
            // `use "pkg:name/file.mote"`: a file of another project, found through the
            // nearest `mote.toml` at or above this file (`[packages]`, `name = "../where"`).
            // (The taking program's `[packages]` first, so that a package may take another for it;
            // then the nearest mote.toml at or above the file, as before.)
            let taker = rel.strip_prefix("pkg:").and_then(|rest| {
                let (name, inside) = rest.split_once('/').unwrap_or((rest, ""));
                placing.names.iter().find(|(k, _)| k == name).map(|(_, folder)| folder.join(inside))
            });
            let target = match rel.strip_prefix("pkg:") {
                Some(_) if taker.is_some() => taker.unwrap_or_default(),
                Some(rest) => match package(path, rest) {
                    Ok(t) => t,
                    Err(why) => {
                        errs.push(Diag::new(*pos, "H091", &why).fix(
                            "beside the entry (or above it), a mote.toml with:  [packages]  name = \"../folder\"",
                        ));
                        continue;
                    }
                },
                None => path.parent().unwrap_or(Path::new(".")).join(rel),
            };
            // One file reached by two spellings (`./a.mote`, `../x/a.mote`) is one file.
            let real = target.canonicalize().ok();
            if seen.iter().any(|s| *s == target || (real.is_some() && s.canonicalize().ok() == real)) {
                continue;
            }
            if !target.exists() {
                errs.push(Diag::new(*pos, "H091", &format!("no file `{rel}`")));
                continue;
            }
            // A used file gives its declarations; of what it would show, only
            // its tasks and timers are kept: they start when the page opens.
            let mut used = load(&target, seen, errs, false, placing);
            fills.append(&mut used.fills);
            body.fns.extend(used.fns);
            body.wasm.extend(used.wasm);
            body.scripts.extend(used.scripts);
            body.words.extend(used.words);
            body.tree.extend(used.tree);
            items.extend(used.items);
            starts.extend(used.view);
        } else {
            items.push(it);
        }
    }
    body.items = items;
    // (What a used file fills comes before what this one does: the order of `use`.)
    fills.append(&mut body.fills);
    body.fills = fills;
    if !top {
        // (And its own `task`, `every`, `after`, `watch` and `shortcut`: they start with the page too.)
        // (And a `root …` line: what it sets is the whole page's, whichever file says it.)
        body.view.retain(|n| {
            matches!(
                n,
                Node::Start(_) | Node::Task(..) | Node::Timer { .. } | Node::Watch { .. } | Node::Shortcut { .. }
            ) || matches!(n, Node::El(el) if el.tag == "root")
        });
    }
    starts.append(&mut body.view);
    body.view = starts;
    body
}

/// `AdminPanel trusted`: a lone word first after a component's name, where the component has a
/// `bool` prop of that name and the program no value of it, is that prop, true (as a lone word
/// is a bool attribute on `input`). Elsewhere it stays what it was: the text the tag is given.
fn lone_props(body: &mut Body) {
    let comps: std::collections::HashMap<String, Vec<String>> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Component { name, params, types, .. } => Some((
                name.clone(),
                params
                    .iter()
                    .zip(types)
                    .filter(|(_, t)| match t {
                        Some(Ty::Name(n, _)) => n == "bool",
                        Some(Ty::Opt(t)) => matches!(&**t, Ty::Name(n, _) if n == "bool"),
                        _ => false,
                    })
                    .map(|(p, _)| p.clone())
                    .collect(),
            )),
            _ => None,
        })
        .collect();
    if comps.values().all(|ps| ps.is_empty()) {
        return;
    }
    let names: std::collections::HashSet<String> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::State { name, .. }
            | Item::Derive { name, .. }
            | Item::Resource { name, .. }
            | Item::Func { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    // (`names`: what a word there could be the name of instead: the program's declarations, a
    // component's props, a `for`'s names, a `let` among the markup.)
    fn nodes(ns: &mut [Node], comps: &std::collections::HashMap<String, Vec<String>>, names: &mut Vec<String>) {
        let held = names.len();
        for n in ns {
            match n {
                Node::El(el) => {
                    if let (Some(props), Some(Expr::Id(word, pos))) = (comps.get(&el.tag), el.text.as_ref()) {
                        if props.contains(word) && !names.contains(word) && !el.attrs.iter().any(|a| &a.name == word) {
                            el.attrs.insert(0, Attr { name: word.clone(), pos: *pos, val: Expr::Bool(true) });
                            el.text = None;
                        }
                    }
                    nodes(&mut el.children, comps, names);
                }
                Node::Let(name, _, _) => names.push(name.clone()),
                Node::For { var, idx, body, .. } => {
                    let at = names.len();
                    names.push(var.clone());
                    names.extend(idx.clone());
                    nodes(body, comps, names);
                    names.truncate(at);
                }
                Node::Route { body, .. } => nodes(body, comps, names),
                Node::If(_, a, b, _) => {
                    nodes(a, comps, names);
                    nodes(b, comps, names);
                }
                _ => {}
            }
        }
        names.truncate(held);
    }
    let mut known: Vec<String> = names.iter().cloned().collect();
    nodes(&mut body.view, &comps, &mut known);
    for it in body.items.iter_mut() {
        if let Item::Component { body: b, params, .. } = it {
            let mut known: Vec<String> = names.iter().cloned().chain(params.iter().cloned()).collect();
            nodes(&mut b.view, &comps, &mut known);
        }
    }
}

/// `wants fn name(params): ret` (thread `WANTS`, or `WANTS_SAID` with a default body): a fn a
/// file asks of the program that takes it. Where the program declares a fn of that name, the
/// program's is the one (its parameters and what it gives checked against what is wanted);
/// where it does not, the default is; with no default, the build says what to declare.
pub const WANTS: u8 = 30;
pub const WANTS_SAID: u8 = 31;

fn wanted(body: &mut Body, sources: &[PathBuf], errs: &mut Vec<Diag>) {
    let is_wants = |it: &Item| matches!(it, Item::Func { thread: WANTS | WANTS_SAID, .. });
    if !body.items.iter().any(is_wants) {
        return;
    }
    let text = |t: &Option<Ty>| t.as_ref().map(crate::model::ty_text).unwrap_or_else(|| "…".into());
    let said = |name: &str, params: &[String], types: &[Option<Ty>], ret: &Option<Ty>| {
        let ps: Vec<String> = params.iter().zip(types).map(|(p, t)| format!("{p}: {}", text(t))).collect();
        format!(
            "fn {name}({}){}",
            ps.join(", "),
            ret.as_ref().map(|r| format!(": {}", crate::model::ty_text(r))).unwrap_or_default()
        )
    };
    let whose = |pos: Pos, body: &Body| -> String {
        let file = (pos.0 / crate::parse::FILE_LINES) as usize;
        let n = body.packages.get(file).copied().unwrap_or(0);
        match body.package_names.get(n.saturating_sub(1) as usize).filter(|_| n > 0) {
            Some(name) if !name.is_empty() => format!("pkg:{name}"),
            _ => sources
                .get(file)
                .and_then(|f| f.file_name())
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_else(|| "this file".into()),
        }
    };
    let mut keep = vec![true; body.items.len()];
    let mut made: Vec<(usize, Item)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for (i, it) in body.items.iter().enumerate() {
        let Item::Func { name, params, types, ret, thread, pos, .. } = it else { continue };
        if !matches!(*thread, WANTS | WANTS_SAID) {
            continue;
        }
        keep[i] = false;
        if !names.contains(name) {
            names.push(name.clone());
        }
        let want = said(name, params, types, ret);
        let from = whose(*pos, body);
        // (Another file that wants the same fn wants the same one.)
        if let Some(Item::Func { params: p2, types: t2, ret: r2, pos: p, .. }) = body.items[..i]
            .iter()
            .find(|o| matches!(o, Item::Func { name: n, thread: WANTS | WANTS_SAID, .. } if n == name))
        {
            let other = said(name, p2, t2, r2);
            if other != want {
                let msg = format!("{from} wants `{want}`, and {} wants `{other}`", whose(*p, body));
                errs.push(Diag::new(*pos, "H166", &msg).fix(
                    "two packages that want a fn of one name want it alike: say the same parameters and type in both",
                ));
            }
            continue;
        }
        let theirs = body.items.iter().find(|o| {
            matches!(o, Item::Func { name: n, thread: t, pure: true, .. } if n == name && !matches!(*t, WANTS | WANTS_SAID) && matches!(*t, 0 | 1 | 2 | 11 | 12))
        });
        match theirs {
            Some(Item::Func { params: p2, types: t2, ret: r2, pos: p, .. }) => {
                let given = said(name, p2, t2, r2);
                if given != want {
                    let msg = format!("{from} wants `{want}`, and the program declares `{given}`");
                    let fix = format!("declare it as {from} wants it: `{want}`");
                    errs.push(Diag::new(*p, "H166", &msg).fix(&fix));
                }
            }
            _ if *thread == WANTS_SAID => {
                let Item::Func { name, params, types, muts, ret, body: b, guard, every, pos, .. } = it.clone() else {
                    continue;
                };
                made.push((
                    i,
                    Item::Func {
                        name,
                        params,
                        types,
                        muts,
                        ret,
                        body: b,
                        pure: true,
                        thread: 0,
                        requires: None,
                        guard,
                        every,
                        newest: false,
                        pos,
                    },
                ));
            }
            _ => {
                // (Said at the program's entry, where the fn is to be written.)
                let msg = format!("the program must declare `{want}` for {from}");
                let fix = format!("write it in the program (its entry, or any file it uses): `{want}` and its body; {from} calls it (`wants fn {name}` at {})", crate::ops::place(sources, *pos));
                errs.push(Diag::new((1, 1), "H166", &msg).fix(&fix));
                // (So that each call of it in the package is not said again as a name nobody declared.)
                let Item::Func { name, params, types, muts, ret, pos, .. } = it.clone() else { continue };
                let stub = vec![Stmt::Return(Some(Expr::Try(Box::new(Expr::Raw("undefined".into())))))];
                made.push((
                    i,
                    Item::Func {
                        name,
                        params,
                        types,
                        muts,
                        ret,
                        body: stub,
                        pure: true,
                        thread: 0,
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    },
                ));
            }
        }
    }
    for (i, item) in made {
        body.items[i] = item;
        keep[i] = true;
    }
    body.wanted.extend(names);
    let mut i = 0;
    body.items.retain(|_| {
        i += 1;
        keep[i - 1]
    });
}

/// Where `name/rest` of a `use "pkg:name/rest"` is: the folder `mote.toml` gives `name`, then `rest`.
fn package(from: &Path, spec: &str) -> Result<PathBuf, String> {
    let (name, rest) = spec.split_once('/').unwrap_or((spec, ""));
    let start = from.canonicalize().unwrap_or(from.to_path_buf());
    let mut dir = start.parent();
    while let Some(d) = dir {
        if let Ok(text) = std::fs::read_to_string(d.join("mote.toml")) {
            let mut on = false;
            for line in text.lines().map(|l| l.split('#').next().unwrap_or("").trim()) {
                if line.starts_with('[') {
                    on = line == "[packages]";
                } else if on {
                    if let Some((k, v)) = line.split_once('=') {
                        if k.trim() == name {
                            return Ok(d.join(v.trim().trim_matches('"')).join(rest));
                        }
                    }
                }
            }
            return Err(format!("`{}` has no package `{name}`", d.join("mote.toml").display()));
        }
        dir = d.parent();
    }
    Err(format!("`pkg:{name}/…` needs a mote.toml that says where `{name}` is, and there is none here or above"))
}

fn title_from(entry: &Path) -> String {
    let stem = entry.file_stem().and_then(|s| s.to_str()).unwrap_or("app");
    let name = if stem == "app" || stem == "index" {
        entry
            .canonicalize()
            .ok()
            .and_then(|p| p.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| stem.to_string())
    } else {
        stem.to_string()
    };
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => "App".into(),
    }
}

fn public_files(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        let name = format!("{prefix}{}", p.file_name().unwrap_or_default().to_string_lossy());
        if p.is_dir() {
            public_files(&p, &format!("{name}/"), out);
        } else if let Ok(bytes) = std::fs::read(&p) {
            out.push((name, bytes));
        }
    }
}

/// The first script of a page that calls `route.takeFragment()`: see where it is written out.
pub const TAKE_FRAGMENT: &str = "<script>{const f=self.MOTEF={got:[],told:null},t=()=>{const h=location.hash;if(h.length>1&&location.protocol!=\"file:\"){f.got.push(h.slice(1));history.replaceState(history.state,\"\",location.pathname+location.search);f.told&&f.told()}};t();addEventListener(\"hashchange\",t,true)}</script>";

/// What a build is for.
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// An installable app: the page, a manifest, a service worker, icons.
    Pwa,
    /// One HTML file and nothing else.
    Single,
    /// The page with the dev server's reload hook.
    Dev,
    /// `mote test`: the back end with its `test` blocks, and a harness where the listener would be.
    Test,
}

pub fn compile(entry: &Path, mode: Mode) -> Result<Output, Vec<Diag>> {
    compile_with(entry, mode, &[])
}

/// `drops`: the fields (`Model.field`) and models a person has said may go, data and all
/// (`mote migrate --drop`).
pub fn compile_with(entry: &Path, mode: Mode, drops: &[String]) -> Result<Output, Vec<Diag>> {
    GRAMMARS.set(false);
    let mut errs = Vec::new();
    let mut sources = Vec::new();
    let placing = Placing::read(entry, &mut errs);
    let mut body = load(entry, &mut sources, &mut errs, true, &placing);
    READ.with(|r| *r.borrow_mut() = sources.clone());
    body.packages = sources.iter().map(|file| placing.package_of(file)).collect();
    body.package_names = (1..=placing.packages.len() as u32).map(|n| placing.name_of(n)).collect();
    let dir = entry.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    finish(body, &entry.display().to_string(), title_from(entry), errs, sources, mode, Some(&dir), drops)
}

/// Output of `mote build --lib` / `mote run`: a standalone ES module exporting the file's fns
/// for Bun (no browser, no HTTP listener).
pub struct LibOutput {
    pub js: String,
    /// Exported `(name, param_names)` in declaration order.
    pub exports: Vec<(String, Vec<String>)>,
}

/// Compiles `entry` (and everything it `use`s) into a headless ES module for Bun.
pub fn compile_lib(entry: &Path) -> Result<LibOutput, Vec<Diag>> {
    GRAMMARS.set(false);
    let mut errs = Vec::new();
    let mut sources = Vec::new();
    let placing = Placing::read(entry, &mut errs);
    let mut body = load(entry, &mut sources, &mut errs, true, &placing);
    READ.with(|r| *r.borrow_mut() = sources.clone());
    body.packages = sources.iter().map(|file| placing.package_of(file)).collect();
    body.package_names = (1..=placing.packages.len() as u32).map(|n| placing.name_of(n)).collect();
    wanted(&mut body, &sources, &mut errs);
    crate::c3::without_tests(&mut body);
    let schema = crate::model::read(&body, &mut errs);
    // All top-level callable fns run in Bun on the server runtime.
    let mut all_fns: HashSet<String> = HashSet::new();
    let mut exports: Vec<(String, Vec<String>)> = Vec::new();
    for it in &body.items {
        if let Item::Func { name, params, pure, thread, .. } = it {
            if *pure
                && matches!(*thread, 0..=4 | 11 | 12 | SERVER_OFF | NATIVE_FN | NATIVE_LIVE | NATIVE_OFF)
                && !name.starts_with("on$")
                && !name.contains('$')
            {
                all_fns.insert(name.clone());
                exports.push((name.clone(), params.clone()));
            }
        }
    }
    let docs = schema_docs(&body, &sources);
    let (terrs, method_waits, door) = crate::types::check(&body, 0, &schema, &all_fns, &HashSet::new(), &docs);
    errs.extend(terrs);
    let wasm_mod = crate::wasm::compile(&body, &mut errs);
    let method_waits = std::rc::Rc::new(method_waits);
    let async_fns = crate::emit::find_async(&body, &HashSet::new(), &method_waits, 0, false);
    let mut s = Gen::new();
    s.shape_tys = shape_tys(&body);
    s.outside = std::rc::Rc::new(door.outside.clone());
    s.schema = std::rc::Rc::new(schema);
    s.server_mode = true;
    s.js = crate::js::server_loads(&body, true);
    s.server_needs = all_fns.clone();
    s.async_fns = async_fns;
    s.waits = method_waits;
    s.index_fors = std::rc::Rc::new(door.index_fors.clone());
    crate::wasm::set_roots(wasm_mod.as_ref());
    let mut code = String::new();
    if let Some(m) = &wasm_mod {
        code.push_str(&m.loader());
        code.push_str("WSL();\n");
    }
    // Emit constant `data` and literal `derive`s first so fns can read them.
    for it in &body.items {
        if let Item::Derive { name, expr, .. } = it {
            if crate::ast::constant(expr) {
                s.constant(name, expr, &mut code);
            }
        }
    }
    let fns: Vec<Item> = body
        .items
        .iter()
        .filter(|it| matches!(it, Item::Func { name, .. } if all_fns.contains(name)))
        .cloned()
        .collect();
    s.items(&fns, &mut code);
    crate::wasm::set_roots(None);
    if s.used.contains("RE") {
        s.u("REI");
    }
    let (rt, missing) = server_runtime(&s.used);
    if !missing.is_empty() {
        let msg = format!("a headless fn uses something only a page has (runtime `{}`)", missing.join("`, `"));
        s.errs.push(
            Diag::new((1, 1), "H091", &msg)
                .fix("headless / `--lib` runs on Bun (sql, fs, net, proc, env, crypto, xlsx, pdf, wasm)"),
        );
    }
    errs.append(&mut s.errs);
    if !errs.is_empty() {
        return Err(errs);
    }
    for (name, f, wasm) in [
        ("search", "SE", SEARCH),
        ("syntax", "SY", SYNTAX),
        ("font", "FT", FONT),
        ("zip", "ZP", ZIP),
        ("img", "IM", IMG),
        ("xlsx", "XL", XLSX),
        ("pdf", "PB", PDF),
        ("argon2", "A2", ARGON2),
        ("mlkem", "KEM", MLKEM),
        ("pow", "POW", POW),
        ("html", "HT", HTMLB),
    ] {
        if s.batteries.contains(name) {
            code = format!("const {f}W=\"{}\";\n{code}", pwa::base64(&crate::flate::deflate(wasm, 9)));
        }
    }
    if s.batteries.contains("grammar") || (s.batteries.contains("syntax") && GRAMMARS.get()) {
        code = format!("const GRW=\"{}\";\n{code}", pwa::base64(&crate::flate::deflate(GRAMMAR, 9)));
    }
    let raw = format!("{rt}{code}");
    let (mut js, _) = crate::srcmap::strip(&raw);
    let exp_list: Vec<String> = exports.iter().map(|(n, _)| format!("${n} as {n}")).collect();
    if !exp_list.is_empty() {
        js.push_str(&format!("\nexport {{{}}};\n", exp_list.join(",")));
    }
    Ok(LibOutput { js, exports })
}

/// Compiles source text with no file behind it (tests).
#[allow(dead_code)]
pub fn compile_str(src: &str) -> Result<Output, Vec<Diag>> {
    GRAMMARS.set(false);
    let mut p = Parser::new(src);
    let mut body = p.body();
    body.tree = std::mem::take(&mut p.tree);
    finish(body, "page.mote", "Page".into(), p.errs, Vec::new(), Mode::Single, None, &[])
}

/// The same, as `mote test` builds it: the back end with its `test` blocks and the harness.
#[cfg(test)]
pub fn compile_str_test(src: &str) -> Result<Output, Vec<Diag>> {
    GRAMMARS.set(false);
    let mut p = Parser::new(src);
    let mut body = p.body();
    body.tree = std::mem::take(&mut p.tree);
    finish(body, "page.mote", "Page".into(), p.errs, Vec::new(), Mode::Test, None, &[])
}

/// The same, as `mote build` builds it: a page that has a back end to talk to.
#[cfg(test)]
pub fn compile_str_built(src: &str) -> Result<Output, Vec<Diag>> {
    GRAMMARS.set(false);
    let mut p = Parser::new(src);
    let mut body = p.body();
    body.tree = std::mem::take(&mut p.tree);
    finish(body, "page.mote", "Page".into(), p.errs, Vec::new(), Mode::Pwa, None, &[])
}

/// Whether parameter `i` of the page's fn `name` may be large: anything but
/// a number, a text or a bool.
fn heavy(b: &Body, name: &str, i: usize) -> bool {
    b.items.iter().any(|it| match it {
        Item::Func { name: n, types, .. } if n == name => {
            !matches!(types.get(i), Some(Some(Ty::Name(t, _))) if matches!(t.as_str(), "number" | "int" | "string" | "bool"))
        }
        Item::Component { body, .. } => heavy(body, name, i),
        _ => false,
    })
}

/// The components that come with Mote (`kit/kit.mote`).
const KIT: &str = concat!(
    include_str!("../../kit/kit.mote"),
    "\n",
    include_str!("../../kit/base.mote"),
    "\n",
    include_str!("../../kit/more.mote"),
    "\n",
    include_str!("../../kit/chat.mote"),
    "\n",
    include_str!("../../kit/ai.mote"),
    "\n",
    include_str!("../../kit/flow.mote"),
    "\n",
    include_str!("../../kit/code.mote"),
    "\n",
    include_str!("../../kit/charts.mote"),
);

/// The components named as tags under `ns`.
fn tags(ns: &[Node], out: &mut BTreeSet<String>) {
    for n in ns {
        match n {
            Node::El(el) => {
                if el.tag.starts_with(char::is_uppercase) {
                    out.insert(el.tag.clone());
                }
                tags(&el.children, out);
            }
            Node::Route { body, .. } | Node::For { body, .. } => tags(body, out),
            Node::If(_, a, b, _) => {
                tags(a, out);
                tags(b, out);
            }
            _ => {}
        }
    }
}

fn body_tags(b: &Body, out: &mut BTreeSet<String>) {
    tags(&b.view, out);
    for it in &b.items {
        if let Item::Component { body, .. } = it {
            body_tags(body, out);
        }
    }
}

/// Whether the program writes `<tag … prop=…>` anywhere.
fn says(b: &Body, tag: &str, prop: &str) -> bool {
    fn nodes(ns: &[Node], tag: &str, prop: &str) -> bool {
        ns.iter().any(|n| match n {
            Node::El(el) => {
                (el.tag == tag && el.attrs.iter().any(|a| a.name == prop)) || nodes(&el.children, tag, prop)
            }
            Node::Route { body, .. } | Node::For { body, .. } => nodes(body, tag, prop),
            Node::If(_, a, b, _) => nodes(a, tag, prop) || nodes(b, tag, prop),
            _ => false,
        })
    }
    nodes(&b.view, tag, prop)
        || b.items.iter().any(|it| matches!(it, Item::Component { body, .. } if says(body, tag, prop)))
}

/// The kit's `Drawer` is a dialog or a sheet that stays on the page, by `modal=`: in a program
/// that never says `modal=` it is the dialog (its `else`), and the sheet is not in the page.
fn without_sheet(kit: &mut Body) {
    for it in &mut kit.items {
        if let Item::Component { name, body, .. } = it {
            if let (true, Some(Node::If(_, _, dialog, _))) = (name == "Drawer", body.view.first_mut()) {
                body.view = std::mem::take(dialog);
            }
        }
    }
}

/// Whether the page goes to the screen's edges: `app "Shop" edges=cover`.
fn covers(body: &Body) -> bool {
    body.items.iter().any(|it| {
        matches!(it, Item::App { attrs, .. }
            if attrs.iter().any(|a| a.name == "edges" && matches!(&a.val, Expr::Id(v, _) if v == "cover")))
    })
}

/// What the program says of how it is delivered (`policy.rs`): `policy=strict` with its lists
/// (`connect=`, `images=`, `media=`, `frames=`), and `update=ask`. (Read before anything is
/// written, as the runtime's own parts differ by it. What is said wrongly is told where the
/// app's other settings are read.) `mote dev` serves the page as it always has: the policy and
/// the asking are a build's.
fn delivery(body: &Body, mode: Mode) -> crate::policy::Said {
    let mut said = crate::policy::Said::default();
    for it in &body.items {
        let Item::App { attrs, .. } = it else { continue };
        for a in attrs {
            match (a.name.as_str(), &a.val) {
                ("policy", Expr::Id(s, _)) if s == "strict" => said.strict = mode != Mode::Dev && mode != Mode::Test,
                ("update", Expr::Id(s, _)) if s == "ask" => {
                    said.ask = mode == Mode::Pwa;
                    said.ask_said = true;
                }
                ("connect" | "images" | "media" | "frames", Expr::Str(s)) => {
                    let list: Vec<String> =
                        s.split_whitespace().filter(|w| crate::policy::source_ok(w)).map(str::to_string).collect();
                    match a.name.as_str() {
                        "connect" => said.connect = list,
                        "images" => said.images = list,
                        "media" => said.media = list,
                        _ => said.frames = list,
                    }
                }
                _ => {}
            }
        }
    }
    said
}

/// The kit's parts that touch the screen's edges say what they leave free there, in attributes
/// of their own (`padding-bottom="env(safe-area-inset-bottom)"`). In a page that does not go to
/// the edges those lengths are nothing, and the attributes are not there.
fn without_edges(b: &mut Body) {
    fn nodes(ns: &mut [Node]) {
        for n in ns {
            match n {
                Node::El(el) => {
                    el.attrs.retain(|a| !format!("{:?}", a.val).contains("env(safe-area-inset-"));
                    nodes(&mut el.children);
                }
                Node::Route { body, .. } | Node::For { body, .. } => nodes(body),
                Node::If(_, a, b, _) => {
                    nodes(a);
                    nodes(b);
                }
                _ => {}
            }
        }
    }
    nodes(&mut b.view);
    for it in &mut b.items {
        if let Item::Component { body, .. } = it {
            without_edges(body);
        }
    }
}

/// Puts before the page's own items the kit components it uses, and those
/// they use. One the page declares itself is the page's.
fn with_kit(body: &mut Body, sources: &mut Vec<PathBuf>, errs: &mut Vec<Diag>) -> u32 {
    let edges = covers(body);
    let mut used = BTreeSet::new();
    body_tags(body, &mut used);
    let own: Vec<&String> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Component { name, .. } => Some(name),
            _ => None,
        })
        .collect();
    used.retain(|n| !own.contains(&n));
    if used.is_empty() {
        return 0;
    }
    let file = sources.len().max(1) as u32;
    while sources.len() < file as usize {
        sources.push(PathBuf::from("page.mote"));
    }
    sources.push(PathBuf::from("kit.mote (built in)"));
    let mut p = Parser::in_file(KIT, file);
    let mut kit = p.body();
    errs.append(&mut p.errs);
    if !says(body, "Drawer", "modal") {
        without_sheet(&mut kit);
    }
    let mut take: Vec<usize> = Vec::new();
    loop {
        let before = take.len();
        for (i, it) in kit.items.iter().enumerate() {
            if let Item::Component { name, body: inner, .. } = it {
                // (A component the page declares itself takes the kit's place, for the kit's own
                // components too: the kit's is not brought in beside it.)
                if used.contains(name) && !own.contains(&name) && !take.contains(&i) {
                    take.push(i);
                    body_tags(inner, &mut used);
                }
            }
        }
        if take.len() == before {
            break;
        }
    }
    take.sort();
    let mut items: Vec<Item> = take.into_iter().map(|i| kit.items[i].clone()).collect();
    if !edges {
        for it in &mut items {
            if let Item::Component { body, .. } = it {
                without_edges(body);
            }
        }
    }
    items.append(&mut body.items);
    body.items = items;
    file
}

/// One name declared twice at the top of a program's files (whichever files: `use` makes them
/// one program). Said once, at the later one, with where the other is. States, derives,
/// resources, fns and actions share their names; shapes and models share theirs; components
/// have their own (a model and a component may be called the same).
///
/// Gives the names it found twice: a call of one is checked against whichever declaration won,
/// and what that says of the call's arguments would only mislead.
fn twice(body: &Body, sources: &[PathBuf], shown: &str, errs: &mut Vec<Diag>) -> Vec<String> {
    let mut again = Vec::new();
    let mut seen: [HashMap<&str, (&'static str, Pos)>; 3] = Default::default();
    for it in &body.items {
        let (space, name, kind, pos) = match it {
            Item::State { name, pos, .. } => (0, name, "a state", *pos),
            Item::Derive { name, pos, .. } => (0, name, "a derive", *pos),
            Item::Resource { name, pos, live, .. } => {
                (0, name, if *live { "a live value" } else { "a resource" }, *pos)
            }
            Item::Func { name, pos, pure, thread, .. } if !name.contains('$') && *thread < 5 => {
                let kind = match (*thread, *pure) {
                    (3, _) => "a server fn",
                    (4, _) => "a server live fn",
                    (_, true) => "a fn",
                    _ => "an action",
                };
                (0, name, kind, *pos)
            }
            Item::Shape { name, pos, .. } => (1, name, "a shape", *pos),
            Item::Model(m) => (1, &m.name, "a model", m.pos),
            Item::Component { name, pos, .. } => (2, name, "a component", *pos),
            _ => continue,
        };
        if let Some((was, at)) = seen[space].get(name.as_str()) {
            let file = sources
                .get((at.0 / FILE_LINES) as usize)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| shown.to_string());
            let msg = format!("`{name}` is declared twice: {kind} here, and {was} at {file}:{}", at.0 % FILE_LINES);
            errs.push(Diag::new(pos, "H022", &msg).fix(
                "a name is one thing in a program, whichever file declares it: rename one of the two, or take one away",
            ));
            again.push(name.clone());
        } else {
            seen[space].insert(name, (kind, pos));
        }
    }
    again
}

/// Two `shortcut` lines at the top of the program's files that hear the same chord: both are
/// live from the moment the page opens, so one of them could never be heard (`H022`, naming both).
/// (Under an `if`, a route or a component they take turns: the one shown later is heard.)
fn shortcuts_twice(body: &Body, sources: &[PathBuf], shown: &str, errs: &mut Vec<Diag>) {
    let mut seen: HashMap<String, Pos> = HashMap::new();
    for n in &body.view {
        let Node::Shortcut { chords, pos, .. } = n else { continue };
        for chord in crate::tables::chords(chords) {
            if let Some(at) = seen.get(&chord) {
                let file = sources
                    .get((at.0 / FILE_LINES) as usize)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| shown.to_string());
                let msg = format!("`{chord}` is a shortcut twice: here, and at {file}:{}", at.0 % FILE_LINES);
                errs.push(Diag::new(*pos, "H022", &msg).fix(
                    "a chord runs one thing at a time: take one line away, or put each under the `if` or the route it belongs to",
                ));
            } else {
                seen.insert(chord, *pos);
            }
        }
    }
}

/// What `fill_slots` hands each `slot "name"` line to: what stands in its place, if it is one.
type Put<'a> = dyn FnMut(&El, &mut Vec<Diag>) -> Option<Vec<Node>> + 'a;

/// Named slots: every `slot "name" a=b` in the program becomes what each `fill "name"(a: T)` block
/// draws, in the order of the files (`use`) and of the lines. A fill is a component of no name
/// that takes the props it declares from what the slot gives; so it is checked as a component is.
fn fill_slots(body: &mut Body, sources: &[PathBuf], shown: &str, errs: &mut Vec<Diag>) {
    fn inner(b: &Body, errs: &mut Vec<Diag>) {
        for it in &b.items {
            if let Item::Component { body, .. } = it {
                for (slot, _, pos) in &body.fills {
                    let msg = format!("`fill \"{slot}\"` is written inside a component");
                    errs.push(
                        Diag::new(*pos, "H048", &msg).fix("a fill stands at the top of a file, as a component does"),
                    );
                }
                inner(body, errs);
            }
        }
    }
    inner(body, errs);
    // Each fill's props: (name, may be left out).
    type Fill = (String, String, Pos, Vec<(String, bool)>);
    let fills: Vec<Fill> = body
        .fills
        .iter()
        .map(|(slot, comp, pos)| {
            let props = body
                .items
                .iter()
                .find_map(|it| match it {
                    Item::Component { name, params, types, .. } if name == comp => Some(
                        params.iter().zip(types).map(|(p, t)| (p.clone(), matches!(t, Some(Ty::Opt(_))))).collect(),
                    ),
                    _ => None,
                })
                .unwrap_or_default();
            (slot.clone(), comp.clone(), *pos, props)
        })
        .collect();
    let at = |pos: Pos| {
        let file = sources.get((pos.0 / FILE_LINES) as usize).map(|p| p.display().to_string());
        format!("{}:{}", file.unwrap_or_else(|| shown.to_string()), pos.0 % FILE_LINES)
    };
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut put = |el: &El, errs: &mut Vec<Diag>| -> Option<Vec<Node>> {
        let Some(Expr::Str(name)) = &el.text else { return None };
        if el.tag != "slot" {
            return None;
        }
        seen.insert(name.clone());
        if !el.children.is_empty() {
            let msg = format!("`slot \"{name}\"` takes no children: `fill \"{name}\"` blocks say what it draws");
            errs.push(Diag::new(el.pos, "H048", &msg));
        }
        let mut out = Vec::new();
        for (_, comp, pos, props) in fills.iter().filter(|f| f.0 == *name) {
            let missing: Vec<&str> = props
                .iter()
                .filter(|(p, opt)| !opt && !el.attrs.iter().any(|a| a.name == *p))
                .map(|(p, _)| p.as_str())
                .collect();
            if !missing.is_empty() {
                let msg = format!(
                    "`slot \"{name}\"` gives no `{}`, which the fill at {} takes",
                    missing.join("`, `"),
                    at(*pos)
                );
                let fix = format!(
                    "give it here (`slot \"{name}\" {}=…`), or make the fill's prop optional: `T?`",
                    missing[0]
                );
                errs.push(Diag::new(el.pos, "H072", &msg).fix(&fix));
                continue;
            }
            // (What a fill does not take is not handed to it: another fill of the slot may.)
            let attrs = el.attrs.iter().filter(|a| props.iter().any(|(p, _)| *p == a.name)).cloned().collect();
            out.push(Node::El(El {
                tag: comp.clone(),
                pos: el.pos,
                text: None,
                attrs,
                pseudo: vec![],
                children: vec![],
            }));
        }
        Some(out)
    };
    fn nodes(ns: &mut Vec<Node>, put: &mut Put, errs: &mut Vec<Diag>) {
        let mut out = Vec::with_capacity(ns.len());
        for mut n in std::mem::take(ns) {
            match &mut n {
                Node::El(el) => {
                    if let Some(drawn) = put(el, errs) {
                        out.extend(drawn);
                        continue;
                    }
                    nodes(&mut el.children, put, errs);
                }
                Node::Route { body, .. } | Node::For { body, .. } => nodes(body, put, errs),
                Node::If(_, a, b, _) => {
                    nodes(a, put, errs);
                    nodes(b, put, errs);
                }
                _ => {}
            }
            out.push(n);
        }
        *ns = out;
    }
    fn bodies(b: &mut Body, put: &mut Put, errs: &mut Vec<Diag>) {
        nodes(&mut b.view, put, errs);
        for it in &mut b.items {
            if let Item::Component { body, .. } = it {
                bodies(body, put, errs);
            }
        }
    }
    bodies(body, &mut put, errs);
    for (slot, _, pos, _) in &fills {
        if !seen.contains(slot) {
            let msg = format!("`fill \"{slot}\"`: no `slot \"{slot}\"` is written anywhere in the program");
            let fix = format!("write `slot \"{slot}\"` where this should be drawn");
            errs.push(Diag::new(*pos, "H048", &msg).fix(&fix));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn finish(
    mut body: Body,
    shown: &str,
    mut title: String,
    mut errs: Vec<Diag>,
    mut sources: Vec<PathBuf>,
    mode: Mode,
    dir: Option<&Path>,
    drops: &[String],
) -> Result<Output, Vec<Diag>> {
    // What a package wants of the program that takes it (`wants fn`): the program's own fn, or
    // the package's default, or the build says what to declare.
    wanted(&mut body, &sources, &mut errs);
    // Which source the kit is, if the page uses it: its components see only
    // their own names, not the page's.
    // A program with `test` blocks is first built as `mote test` builds it, for what that finds
    // wrong (a test is checked by every build, to its last name); then, unless this is `mote
    // test`, it is built as if it had none.
    if !matches!(mode, Mode::Test)
        && body.items.iter().any(|it| matches!(it, Item::Func { thread: crate::c3::TEST, .. }))
    {
        finish(body.clone(), shown, title.clone(), errs.clone(), sources.clone(), Mode::Test, dir, drops)?;
        crate::c3::without_tests(&mut body);
    }
    // How it is delivered: settled first, as the runtime's own parts are written by it.
    let said = delivery(&body, mode);
    // (And whether a `richtext` keeps a list of edits others make too: its hooks for it, part RXL.)
    let together = crate::view::says_together(&body);
    ASKED.with(|a| {
        *a.borrow_mut() = format!(
            "{}{}{}",
            if said.strict { "S" } else { "" },
            if said.ask { "A" } else { "" },
            if together { "T" } else { "" }
        )
    });
    // What the program says of itself, for agents (`agents.rs`), before the kit joins it.
    fill_slots(&mut body, &sources, shown, &mut errs);
    let agents_off = body.items.iter().any(|it| matches!(it, Item::App { attrs, .. } if attrs.iter().any(|a| a.name == "agents" && matches!(&a.val, Expr::Id(v, _) if v == "off"))));
    // The models, and what a database must do to follow them since the last build
    // (`schema.lock` beside the entry). A change that could lose data is refused here.
    let schema = crate::model::read(&body, &mut errs);
    let lock_path = dir.map(|d| d.join("schema.lock")).filter(|p| !schema.models.is_empty() || p.exists());
    let lock_was = lock_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
    let lock_old = lock_was.as_deref().map(crate::model::Lock::parse);
    let (lock, pending) = crate::model::plan(lock_old.as_ref(), &schema, drops, &mut errs);
    let survey = crate::agents::survey(&body, &schema);
    let agent_notes = crate::agents::read(dir, &survey, &mut errs, &mut sources);
    let declared_twice = twice(&body, &sources, shown, &mut errs);
    shortcuts_twice(&body, &sources, shown, &mut errs);
    // (Asked of the program's own files: what the kit does inside itself decides nothing.)
    let reads_route = crate::view::reads_route(&body);
    let kit = with_kit(&mut body, &mut sources, &mut errs);
    lone_props(&mut body);
    let marks = if agents_off { Vec::new() } else { crate::agents::mark(&mut body) };
    crate::c3::check(&body, &mut errs);
    let (servers, server_only, server_needs, limbo) = crate::emit::find_server(&body, &mut errs);
    // (What ships beside the page: a route may not stand in front of any of it.)
    let mut shipped: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(d) = dir {
        public_files(&d.join("public"), "", &mut shipped);
    }
    let mut shipped: Vec<String> = shipped.into_iter().map(|f| f.0).collect();
    shipped.extend(
        ["manifest.webmanifest", "sw.js", "icon.png", "icon-192.png", "icon-512.png", "agent.json", "llms.txt"]
            .map(String::from),
    );
    crate::routes::check(&body, &shipped, &mut errs);
    // (A fn nothing reaches yet is neither side's for the checker: `limbo`.)
    let back: HashSet<String> = server_only.difference(&limbo).cloned().collect();
    // (The app's own words, checked, and their keys kept for `t(…)`: words.rs.)
    let mut words_warned = Vec::new();
    crate::words::settle(&body, &mut errs, &mut words_warned);
    let docs = schema_docs(&body, &sources);
    let (type_errs, method_waits, door) = crate::types::check(&body, kit, &schema, &back, &limbo, &docs);
    errs.extend(type_errs);
    let testing = matches!(mode, Mode::Test);
    let job_fns = crate::c3::jobs(&body);
    // Inside `atomic` on the back end, nothing waits but the data (`atomic.rs`): said, and not
    // refused, since programs written before the rule do it (`Output::warnings`).
    let (mut warnings, refused) = crate::atomic::check(&body, &server_needs);
    warnings.append(&mut words_warned);
    // (Each kind in the order it finds them: these by where they stand, said once each; the
    // fns with no `requires`, added below, in the order they are written.)
    warnings.sort();
    warnings.dedup();
    // (A rule that can never pass, or always does: said, since it compiles and is likely a slip.)
    warnings.extend(crate::guard::constant_rules(&body, kit));
    errs.extend(refused);
    // The `rule`s, and what guards each call before its body: `requires` tests and `limit`s.
    let guards = crate::guard::plan(&body, &schema, &mut errs);
    // (`body=` on what is not a route or a `server fn`, or that is not a number of bytes: H480.)
    crate::routes::body_caps(&body, &mut errs);
    crate::guard::secrets_leaving(&body, &schema, &mut errs);
    // Key bytes where they would be kept or seen in the clear (`H460`).
    crate::keyflow::check(&body, kit, &sources, &mut errs);
    crate::guard::acting_guarded(&body, &mut errs);
    let method_waits = std::rc::Rc::new(method_waits);
    let mut g = Gen::new();
    // `extern js` (js.rs): the files said wrong where they are named, what each fn is to give, and
    // what the page loads each file by.
    crate::js::check_files(&body, &mut errs);
    let js_rets = crate::js::rets(&body);
    let scripts = crate::js::head(&body);
    let edge = crate::js::edge(&body);
    let js_files: Vec<PathBuf> = crate::js::all(&body).into_iter().map(PathBuf::from).collect();
    g.js_rets = js_rets.clone();
    g.js = crate::js::page_loads(
        &body,
        match mode {
            Mode::Dev => 0,
            Mode::Pwa => 1,
            Mode::Single | Mode::Test => 2,
        },
        dir,
    );
    let mut server_js = None;
    g.shape_tys = shape_tys(&body);
    g.outside = std::rc::Rc::new(door.outside.clone());
    g.waits = method_waits.clone();
    g.el_ids = std::rc::Rc::new(door.ids.clone());
    g.plain = std::rc::Rc::new(door.plain.clone());
    g.index_fors = std::rc::Rc::new(door.index_fors.clone());
    g.kit = kit;
    g.ask_said = said.ask_said;
    g.schema = std::rc::Rc::new(schema.clone());
    // (`server before T.add`, `server before T.change`: the row kept may not be the row given.)
    for it in &body.items {
        if let Item::Func { name, thread: 5, .. } = it {
            let parts: Vec<&str> = name.split('$').collect();
            if parts.len() > 3 && parts[1] == "before" && parts[3] != "remove" {
                g.before_hooks
                    .insert((parts[2].to_string(), if parts[3] == "add" { "add" } else { "set" }.to_string()));
            }
        }
    }
    // What is gathered of how the program is used, if it says so (`app "Shop" usage=on`): usage.rs.
    // (A page built as one file is not served by a back end, and sends it nothing.)
    let (usage, usage_errs) = crate::usage::of(&body);
    errs.extend(usage_errs);
    if !matches!(mode, Mode::Single) {
        g.usage = usage;
    }
    let mut theme = None;
    let mut scheme: Option<String> = None;
    // `toasts="top"`: where the notes of `toast(…)` stand.
    let mut toasts: Option<String> = None;
    // Where the app says `policy=strict`, one of the policy's lists, and `update=ask`.
    let mut policy_at: Option<Pos> = None;
    let mut lists_at: Option<(Pos, String)> = None;
    let mut ask_at: Option<Pos> = None;
    let mut offline = true;
    let mut offline_at: Option<Pos> = None;
    // `edges=cover`: the page goes under a phone's notch and home bar.
    let mut edges = false;
    // `render=ahead`: the back end draws the page it sends (runtime/server/ahead.mote).
    let mut ahead = false;
    // `routes=paths`: a route is the address's own path (`/notes/3`), not what stands after `#`;
    // `base="/shop/"`: where the page lives on its host, when that is not the root.
    let mut base: Option<String> = None;
    let mut base_at = (0, 0);
    // `timeout=30000`: how long a call from the page may go unanswered (unsaid: no limit).
    let mut call_timeout: Option<String> = None;
    let mut faults_told = true;
    // `lang="de"`: the language the page is written in (unsaid: English).
    let mut lang = "en".to_string();
    let mut share = crate::share::Share::default();
    // What the installed app is (`id=`, `scope=`, `share=`, `handles=`, `opens=`, `shortcuts=`): its manifest.
    let mut installed = pwa::Installed::default();
    for it in &body.items {
        if let Item::App { name, attrs } = it {
            title = name.clone();
            for a in attrs {
                match (a.name.as_str(), &a.val) {
                    ("accent", Expr::Color(c)) => {
                        g.css.accent = Some(c.clone());
                        theme = Some(c.clone());
                    }
                    // Always dark, or always light, whatever the system says.
                    ("scheme", Expr::Id(s, _)) if s == "dark" || s == "light" => {
                        scheme = Some(s.clone());
                        g.css.schemed = true;
                    }
                    ("agents", Expr::Id(s, _)) if s == "off" || s == "on" => {}
                    // Every write of a model from the page waits for the back end before it shows.
                    ("writes", Expr::Id(s, _)) if s == "confirmed" || s == "instant" => {
                        g.writes_confirmed = s == "confirmed";
                    }
                    ("writes", _) => g.err(
                        a.pos,
                        "H126",
                        "`writes=` says whether a write of a model from the page shows at once",
                        Some("writes=confirmed (each waits for the back end before it shows), or leave it out: they show at once"),
                    ),
                    // How long a call to the back end may take, in milliseconds, before it counts as unanswered.
                    ("timeout", Expr::Num(n)) if n.parse::<f64>().is_ok_and(|v| v >= 0.0) => {
                        call_timeout = Some(n.clone());
                    }
                    ("timeout", _) => g.err(
                        a.pos,
                        "H126",
                        "`timeout=` is how long a call to the back end may take, in milliseconds",
                        Some("timeout=30000 for thirty seconds; unsaid, or timeout=0, a call may take as long as it takes"),
                    ),
                    // What a link to the page shows where it is shared (a chat, a feed, a search result,
                    // a phone's share sheet): `description=` (or a second string: `app "Shop" "…"`),
                    // `image=` (a file of the program's own, or an address) and `url=` (where it lives).
                    ("description", Expr::Str(s)) => {
                        if share.description.is_some() {
                            g.err(
                                a.pos,
                                "H168",
                                "the app's description is said twice",
                                Some("say it once: app \"Shop\" \"One line on what it is\" (the second string is the description), or description=\"…\""),
                            );
                        }
                        share.description = Some(s.clone())
                    }
                    ("url", Expr::Str(s)) if s.starts_with("https://") || s.starts_with("http://") => {
                        share.url = Some(s.trim_end_matches('/').to_string())
                    }
                    ("image", Expr::Str(s)) => {
                        let own = if mode == Mode::Pwa { dir } else { None };
                        let mut found = Vec::new();
                        share.image = share.picture(s, a.pos, own, &mut found);
                        g.errs.append(&mut found);
                    }
                    ("description" | "image" | "url", _) => g.err(
                        a.pos,
                        "H168",
                        &format!("`{}=` is what a shared link to the page shows, and takes a string", a.name),
                        Some("app \"Shop\" \"One line on what it is\" image=\"share.png\" (a file of its own) url=\"https://example.com\" (its whole address)"),
                    ),
                    // (What is gathered of how the program is used: usage.rs.)
                    ("usage" | "dnt" | "visitors" | "paths" | "geo" | "vitals" | "autocapture", _) => {}
                    // A page with `on failure` tells its back end of a fault in its own code, which says where
                    // it was written (`f.at`): `faults=off` keeps that out of the page.
                    ("faults", Expr::Id(s, _)) if s == "off" || s == "on" => faults_told = s == "on",
                    ("faults", _) => g.err(
                        a.pos,
                        "H126",
                        "`faults=` says whether a page tells its back end of a fault in its own code",
                        Some("faults=off keeps it in the page (`f.at` is then none); unsaid, a page with `on failure` and a back end tells it"),
                    ),
                    // The page goes to the screen's edges, under a notch and a home bar (its parts keep clear
                    // of them with `env(safe-area-inset-…)`).
                    ("routes", Expr::Id(s, _)) if s == "paths" || s == "hash" => g.paths = s == "paths",
                    ("routes", _) => g.err(
                        a.pos,
                        "H247",
                        "`routes=` says where a route stands in the address: `paths` (`/notes/3`) or `hash` (`#/notes/3`, unsaid)",
                        Some("app \"Shop\" routes=paths, and a host that answers every route's path with the page (docs/markup.md#routes-as-paths)"),
                    ),
                    ("base", Expr::Str(s))
                        if s.starts_with('/') && s.ends_with('/') && !s.contains("//") && !s.contains(['"', '<', '>', '?', '#', ' ', '\\']) =>
                    {
                        base = Some(s.clone());
                        base_at = a.pos;
                    }
                    ("base", _) => g.err(
                        a.pos,
                        "H247",
                        "`base=` is the path the page lives at on its host, with a `/` at each end",
                        Some("base=\"/shop/\" for a page served at https://example.com/shop/; unsaid, it is the host's root, \"/\""),
                    ),
                    // How the app is delivered (read above, `delivery`): the strict policy and its lists,
                    // and a new build that waits for the person's word.
                    ("policy", Expr::Id(s, _)) if s == "strict" => policy_at = Some(a.pos),
                    ("policy", _) => g.err(
                        a.pos,
                        "H365",
                        "`policy=strict` is the one word `policy` takes: the page is sent with a Content-Security-Policy made from its own build, and the headers that go with it",
                        Some("app \"Mail\" policy=strict connect=\"https://api.example.com\"; or leave it out (docs/delivery.md#the-strict-policy)"),
                    ),
                    ("connect" | "images" | "media" | "frames", Expr::Str(s)) => {
                        lists_at = lists_at.or(Some((a.pos, a.name.clone())));
                        if let Some(bad) = s.split_whitespace().find(|w| !crate::policy::source_ok(w)) {
                            g.err(
                                a.pos,
                                "H366",
                                &format!("`{}=` lists origins, and `{bad}` is not one", a.name),
                                Some("origins with spaces between: \"https://api.example.com wss://relay.example.com:8443 https://*.example.com\"; or a scheme alone: \"https:\", \"data:\". The page's own origin is always there; a path, a `*` alone and a word in quotes are not taken"),
                            );
                        }
                    }
                    ("connect" | "images" | "media" | "frames", _) => g.err(
                        a.pos,
                        "H366",
                        &format!("`{}=` is a list of origins, in one string", a.name),
                        Some("connect=\"https://api.example.com wss://relay.example.com\""),
                    ),
                    ("update", Expr::Id(s, _)) if s == "ask" || s == "auto" => {
                        if s == "ask" {
                            ask_at = Some(a.pos);
                        }
                    }
                    ("update", _) => g.err(
                        a.pos,
                        "H367",
                        "`update=` says how a new build takes over: `ask` (it waits until the page says `app.update()`) or `auto` (in the background, as unsaid)",
                        Some("app \"Mail\" update=ask, with `on app.update(u: {build: string, forced: bool})` to hear of one (docs/delivery.md#updates-that-ask)"),
                    ),
                    ("offline", Expr::Id(s, _)) if s == "on" || s == "off" => {
                        offline = s == "on";
                        if !offline {
                            offline_at = Some(a.pos);
                        }
                    }
                    ("offline", _) => g.err(
                        a.pos,
                        "H435",
                        "`offline=` says whether the service worker caches the app for offline use: `on` (as unsaid) or `off` (always fetch fresh; unregisters any prior worker)",
                        Some("app \"Site\" offline=off"),
                    ),
                    // The installed app, in its manifest: a name of its own and the addresses that are its,
                    // what may be shared into it, the links it handles, the files it opens, its shortcuts.
                    ("id", Expr::Str(s)) if !s.is_empty() && !s.contains(|c: char| c.is_whitespace() || c == '"' || c == '<') => {
                        installed.id = Some(s.clone())
                    }
                    ("scope", Expr::Str(s))
                        if (s.starts_with('/') || s.starts_with("./")) && s.ends_with('/') && !s.contains(|c: char| c.is_whitespace() || matches!(c, '"' | '<' | '?' | '#')) =>
                    {
                        installed.scope = Some(s.clone())
                    }
                    ("id" | "scope", _) => g.err(
                        a.pos,
                        "H430",
                        &format!("`{}=` is {} the installed app, as a string", a.name, if a.name == "id" { "the name the browser knows" } else { "the path of the addresses that are" }),
                        Some("app \"Mail\" id=\"mail\" scope=\"/\": an id the app keeps whatever its start address becomes, and a scope that is a path with a `/` at its end (unsaid: \"./\" for both)"),
                    ),
                    ("share", Expr::Str(s)) => {
                        let mut kinds = Vec::new();
                        let mut said = false;
                        for w in s.split_whitespace() {
                            match w {
                                "text" | "links" => said = true,
                                w if (w.starts_with('.') && w.len() > 1 && w[1..].chars().all(|c| c.is_ascii_alphanumeric()))
                                    || (w.contains('/') && w.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '*' | '.' | '+' | '-'))) =>
                                {
                                    kinds.push(w.to_string())
                                }
                                w => g.err(
                                    a.pos,
                                    "H431",
                                    &format!("`share=` says what may be shared into the app, and `{w}` is none of it"),
                                    Some("words with spaces between: `text`, `links`, and the kinds of files: share=\"text links image/* .eml\""),
                                ),
                            }
                        }
                        if said || !kinds.is_empty() {
                            installed.share = Some(kinds);
                        }
                    }
                    ("handles", Expr::Str(s)) => {
                        for w in s.split_whitespace() {
                            let plain = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase());
                            let safe = [
                                "bitcoin", "ftp", "ftps", "geo", "im", "irc", "ircs", "magnet", "mailto", "matrix", "mms", "news", "nntp",
                                "openpgp4fpr", "sftp", "sip", "sms", "smsto", "ssh", "tel", "urn", "webcal", "wtai", "xmpp",
                            ];
                            if safe.contains(&w) || w.strip_prefix("web+").is_some_and(plain) {
                                installed.handles.push(w.to_string());
                            } else {
                                g.err(
                                    a.pos,
                                    "H431",
                                    &format!("`handles=` names the links the app opens, and a browser lets no site open `{w}` links"),
                                    Some("a scheme a browser lets a site handle (`mailto`, `tel`, `webcal`, `xmpp`, …), or one of the app's own that begins `web+`: handles=\"mailto web+notes\""),
                                );
                            }
                        }
                    }
                    ("opens", Expr::Str(s)) => {
                        for w in s.split_whitespace() {
                            if w.starts_with('.') && w.len() > 1 && w[1..].chars().all(|c| c.is_ascii_alphanumeric()) {
                                installed.opens.push(w.to_ascii_lowercase());
                            } else {
                                g.err(
                                    a.pos,
                                    "H431",
                                    &format!("`opens=` names the endings of the files the app opens, and `{w}` is not one"),
                                    Some("endings with a dot, spaces between: opens=\".eml .mbox\""),
                                );
                            }
                        }
                    }
                    ("share" | "handles" | "opens", _) => g.err(
                        a.pos,
                        "H431",
                        &format!("`{}=` takes a string", a.name),
                        Some("app \"Mail\" share=\"text links image/*\" handles=\"mailto\" opens=\".eml\""),
                    ),
                    ("shortcuts", Expr::Str(s)) => {
                        for one in s.split(';').map(str::trim).filter(|o| !o.is_empty()) {
                            match one.split_once(": ") {
                                Some((n, u)) if !n.trim().is_empty() && !u.trim().is_empty() && !u.trim().contains(char::is_whitespace) => {
                                    installed.shortcuts.push((n.trim().to_string(), u.trim().to_string()))
                                }
                                _ => g.err(
                                    a.pos,
                                    "H433",
                                    &format!("a shortcut is a name, `: ` and the address it opens, and `{one}` is not"),
                                    Some("shortcuts=\"New message: #/compose; Inbox: #/inbox\" (`;` between them)"),
                                ),
                            }
                        }
                    }
                    ("shortcuts", _) => g.err(
                        a.pos,
                        "H433",
                        "`shortcuts=` takes a string: names and the addresses they open",
                        Some("shortcuts=\"New message: #/compose; Inbox: #/inbox\""),
                    ),
                    ("edges", Expr::Id(s, _)) if s == "cover" => edges = true,
                    // (One file with no back end has nothing to draw it.)
                    ("render", Expr::Id(s, _)) if s == "ahead" => ahead = mode != Mode::Single,
                    ("render", Expr::Id(s, _)) if s == "page" => {}
                    ("render", _) => g.err(
                        a.pos,
                        "H335",
                        "`render=` says where the page is first drawn: `ahead` (by the back end, as it is sent) or `page` (in the browser, as unsaid)",
                        Some("app \"Shop\" render=ahead"),
                    ),
                    ("edges", _) => g.err(
                        a.pos,
                        "H188",
                        "`edges=cover` is the one word `edges` takes: the page goes to the screen's edges, under a phone's notch and home bar",
                        Some("app \"Shop\" edges=cover, and keep what matters clear of them: padding-bottom=\"max(16px, env(safe-area-inset-bottom))\"; or leave it out"),
                    ),
                    // The page's language, as `<html lang>` says it to screen readers, translators,
                    // hyphenation and the spelling a field checks against.
                    ("lang", Expr::Str(s) | Expr::Id(s, _)) if language_tag(s) => lang = s.clone(),
                    ("lang", _) => g.err(
                        a.pos,
                        "H231",
                        "`lang=` is the language the page is written in, as a language tag",
                        Some("lang=\"de\", lang=\"pt-BR\", lang=\"zh-Hant\": a language's two or three letters, then a region or script after a `-`; unsaid, it is \"en\""),
                    ),
                    // An edge (top, bottom) and a side (left, center, right); a side left out is the centre.
                    ("toasts", Expr::Str(s) | Expr::Id(s, _)) => {
                        let words: Vec<&str> =
                            s.split_whitespace().map(|w| if w == "centre" { "center" } else { w }).collect();
                        let count = |of: &[&str]| words.iter().filter(|w| of.contains(w)).count();
                        if words.is_empty()
                            || count(&["top", "bottom"]) != 1
                            || count(&["left", "center", "right"]) != words.len() - 1
                            || words.len() > 2
                        {
                            g.err(
                                a.pos,
                                "H047",
                                &format!("`toasts=\"{s}\"` is not a place for notes"),
                                Some("an edge and a side: toasts=\"top\", \"top right\", \"bottom left\", \"bottom center\" (unsaid: \"bottom right\")"),
                            );
                        }
                        toasts = Some(words.join(" "));
                    }
                    _ => g.err(
                        a.pos,
                        "H047",
                        &format!("`app` has no setting `{}`", a.name),
                        Some("settings: accent=#rrggbb scheme=dark (or light) lang=\"de\" toasts=\"top right\" edges=cover routes=paths base=\"/shop/\" agents=off writes=confirmed timeout=30000 usage=on faults=off policy=strict update=ask description=\"…\" image=\"share.png\" url=\"https://…\" id=\"mail\" scope=\"/\" share=\"text links image/*\" handles=\"mailto\" opens=\".eml\" shortcuts=\"New: #/new\""),
                    ),
                }
            }
        }
    }
    if let (None, Some((at, name))) = (policy_at, &lists_at) {
        g.err(
            *at,
            "H366",
            &format!("`{name}=` is a list of the strict policy, and this app does not say `policy=strict`"),
            Some("app \"Mail\" policy=strict connect=\"https://api.example.com\"; without the policy a page may ask anywhere"),
        );
    }
    // (A handler of what the app is given, in an app that takes nothing, would never be called.)
    if installed.share.is_none() && installed.handles.is_empty() && installed.opens.is_empty() {
        for it in &body.items {
            if let Item::Func { name, pos, .. } = it {
                if name.starts_with("on$app$handed$") {
                    g.err(
                        *pos,
                        "H434",
                        "`on app.handed` hears what is shared into the installed app, the links it handles and the files it opens, and this app takes none of them",
                        Some("app \"Mail\" share=\"text links image/*\" handles=\"mailto\" opens=\".eml\" (any of the three)"),
                    );
                }
            }
        }
    }
    if !said.ask_said {
        for it in &body.items {
            if let Item::Func { name, pos, .. } = it {
                if name.starts_with("on$app$update$") {
                    g.err(
                        *pos,
                        "H369",
                        "`on app.update` hears of a build that waits to be asked for, and this app's builds take over by themselves",
                        Some("app \"Mail\" update=ask"),
                    );
                }
            }
        }
    }
    if let (Some(at), true) = (ask_at, ahead) {
        g.err(
            at,
            "H368",
            "`update=ask` keeps the build a person agreed to, and `render=ahead` has the back end draw each page as it is asked for: an app says one or the other",
            Some("leave out `render=ahead` (the page is then drawn in the browser, from the build it keeps), or `update=ask`"),
        );
    }
    if let (Some(_), Some(at)) = (ask_at, offline_at) {
        g.err(
            at,
            "H368",
            "`update=ask` relies on the offline service worker to hold a build, and `offline=off` turns that worker off",
            Some("leave out `offline=off`, or leave out `update=ask`"),
        );
    }
    if base.is_some() && !g.paths {
        let fix = "app \"Shop\" routes=paths base=\"/shop/\"; a page whose routes are after `#` finds its files beside itself, wherever it is";
        g.err(
            base_at,
            "H247",
            "`base=` is where the page lives, for routes that are paths: this app's are after `#`",
            Some(fix),
        );
    }
    // What a shared link shows, unsaid: the picture by its name (`share.png` beside the entry or
    // in public/), else the app's icon; and what each route says of itself (share.rs).
    {
        let own = if mode == Mode::Pwa { dir } else { None };
        let first = body
            .items
            .iter()
            .find_map(|it| if let Item::App { attrs, .. } = it { attrs.first().map(|a| a.pos) } else { None })
            .unwrap_or((1, 1));
        if let Some(d) = own {
            // (The icon the build ships: the app's own PNG, or the one it makes; an SVG is no picture here.)
            let icon = if d.join("icon.svg").exists() {
                None
            } else if let Ok(b) = std::fs::read(d.join("icon.png")) {
                Some(("icon.png", pwa::png_size(&b)))
            } else {
                Some(("icon-512.png", Some((512, 512))))
            };
            share.find(d, icon, first, &mut g.errs);
        }
        share.routes(&body, own, &mut g.errs);
    }

    // `route.fragment`, `route.setFragment`, `route.takeFragment`: where routes are after `#`,
    // what stands after `#` is the route, and there is no fragment beside it.
    // (A program with a value of its own called `route` means that one.)
    fn own_route(b: &Body) -> bool {
        b.items.iter().any(|it| match it {
            Item::State { name, .. } | Item::Derive { name, .. } => name == "route",
            Item::Component { body, .. } => own_route(body),
            _ => false,
        })
    }
    if !g.paths && !own_route(&body) {
        let mut found: Vec<(Pos, String)> = Vec::new();
        crate::ast::walk_body(&body, &mut |e| {
            if let Expr::Member(o, name, _) = e {
                if let (Expr::Id(r, pos), "fragment" | "setFragment" | "takeFragment") = (&**o, name.as_str()) {
                    if r == "route" && !found.iter().any(|(p, _)| p == pos) {
                        found.push((*pos, name.clone()));
                    }
                }
            }
        });
        for (pos, what) in found {
            let msg = format!("`route.{what}`: this app's routes are after `#`, so what stands after `#` is the route, and there is no fragment beside it");
            let fix = "say `app \"Name\" routes=paths`: the route is then the address's own path, and what stands after `#` is free (docs/markup.md#the-fragment). A host with no back end answers every path with 404.html, which the build writes";
            g.err(pos, "H355", &msg, Some(fix));
        }
    }

    // (What a route that says nothing of itself puts back in the tab and the description.)
    g.app_head = match &share.description {
        Some(d) => format!("{{t:{},d:{}}}", crate::diag::json_str(&title), crate::diag::json_str(d)),
        None => format!("{{t:{}}}", crate::diag::json_str(&title)),
    };
    g.assets.dir = dir.map(|d| d.to_path_buf());
    g.assets.how = match mode {
        Mode::Dev => 0,
        Mode::Pwa => 1,
        Mode::Single | Mode::Test => 2,
    };
    g.routed = crate::view::has_routes(&body) || reads_route;
    // (Where routes are paths, links of the app are followed by the page itself: part RTP.)
    // (A program with no route has nothing to read from the path: it is built as it was.)
    g.paths &= g.routed;
    if g.paths {
        g.u("RTP");
    }
    g.unsaved = crate::view::says_unsaved(&body);
    g.words = !body.words.is_empty();
    // (What is only on the back end is in no worker of the page's.)
    let (off, mut worker_fns, kept_fns) = crate::emit::find_off(&body, &server_only, &mut errs);
    let mut fn_places = (off.iter().cloned().collect::<Vec<String>>(), kept_fns);
    fn_places.0.sort();
    fn_places.1.sort();
    worker_fns.retain(|f| !server_only.contains(f));
    // A call to the back end waits, as a worker's does.
    let mut waits = off.clone();
    waits.extend(servers.iter().cloned());
    // (What waits is worked out twice: among the program's own names, and among the kit's.
    // A kit component's `fn picked` is not the page's `action picked`.)
    g.async_fns = crate::emit::find_async(&body, &waits, &method_waits, kit, false);
    g.kit_async = crate::emit::find_async(&body, &HashSet::new(), &method_waits, kit, true);
    crate::emit::find_actions(&body, &mut g.actions);
    g.any_newest = crate::emit::any_newest(&body);
    if door.bytes {
        g.u("WB");
    }
    // (A call between back ends is none of the page's: no stub of it is written there.)
    let peers: HashSet<String> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Func { name, thread: 10, .. } => Some(name.clone()),
            Item::Func { name, thread: 3, requires: Some(r), .. } if r == "peer" => Some(name.clone()),
            _ => None,
        })
        .collect();
    // Desktop local host fns (`native fn`, `native live fn`, `native off fn`, `native start`, `native stop`).
    let native_all: HashSet<String> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Func { name, thread, .. } if is_native_thread(*thread) => Some(name.clone()),
            _ => None,
        })
        .collect();
    let native_fns: HashSet<String> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Func { name, thread, .. } if is_native_callable(*thread) => Some(name.clone()),
            _ => None,
        })
        .collect();
    let native_off_fns: HashSet<String> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Func { name, thread: NATIVE_OFF, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    let remote_off_fns: HashSet<String> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Func { name, thread: SERVER_OFF, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    let remote_servers: HashSet<String> = servers.difference(&native_all).cloned().collect();
    // (Nor is a `job fn`: the checker has refused a page's call of one.)
    g.server_fns = servers.difference(&peers).filter(|n| !job_fns.contains(*n)).cloned().collect();
    g.native_fns = native_fns.clone();
    g.server_off_fns = remote_off_fns.union(&native_off_fns).cloned().collect();
    // (Where the back end may act as someone, every page says so while it does: a banner of the runtime's own.)
    if crate::guard::acts(&body) {
        g.u("ACT");
        g.auth = true;
    }
    g.peer_fns = peers.clone();
    g.hears = body.items.iter().any(|it| matches!(it, Item::Func { name, .. } if name.starts_with("on$failure$")));
    g.tries = crate::view::has_try(&body);
    g.dev = mode == Mode::Dev;
    g.server_only = server_only.clone();
    g.server_needs = server_needs.clone();
    g.limbo = limbo.clone();
    let mut moves = crate::moves::Moves::default();
    crate::moves::find(&body, &off, &mut moves);
    g.moves = moves.moved;
    // What is copied instead, for `check --perf`: data, not a fn's numbers and texts.
    let mut notes: Vec<Diag> = Vec::new();
    for (pos, name, callee, i) in &moves.copied {
        if callee.contains('.') || heavy(&body, callee, *i) {
            let msg = format!("`{name}` in `{callee}(…)`");
            notes.push(Diag::new(*pos, "P001", &msg));
        }
    }
    g.off_fns = off;
    g.worker_fns = worker_fns.iter().cloned().collect();
    g.locals = crate::emit::local_names(&body);
    let mut decls = String::new();
    crate::view::markup_lets(&body.view, &mut g.markup_lets);
    // The fns that say `wasm`, and what they reach, as one module (`wasm.rs`): its loader is
    // declared with the program, and each such fn begins by going in.
    let wasm = if errs.is_empty() { crate::wasm::compile(&body, &mut errs) } else { None };
    crate::wasm::set_roots(wasm.as_ref());
    if let Some(m) = &wasm {
        decls.push_str(&m.loader());
        decls.push_str("WSL();");
    }
    // The batteries: files of the build, or inside the page.
    let carry = Carry { files: matches!(mode, Mode::Pwa | Mode::Dev), named: Default::default() };
    // Where `re`'s engine is a file, what waits for it (lazy.rs): the page's start, or the
    // components that can run a pattern, each where it is drawn.
    let re_lazy = if carry.files { crate::lazy::re(&body, &server_only) } else { Default::default() };
    g.re_gate = std::rc::Rc::new(re_lazy.gate.clone());
    g.re_warm = std::rc::Rc::new(re_lazy.warm.clone());
    // And the charsets battery's, where a `b.text` of the page's can read a legacy multi-byte set.
    let cs_lazy = if carry.files { crate::lazy::charsets(&body, &server_only) } else { Default::default() };
    g.cs_gate = std::rc::Rc::new(cs_lazy.gate.clone());
    g.cs_warm = std::rc::Rc::new(cs_lazy.warm.clone());
    g.cs_fns = std::rc::Rc::new(crate::lazy::charsets_fns(&body));
    g.compute_param_taint(&body.items, &body.view);
    if matches!(mode, Mode::Pwa | Mode::Dev) {
        let wasm_roots: HashSet<String> = wasm.iter().flat_map(|m| m.roots.iter().cloned()).collect();
        g.split_plan = crate::split::plan(&body, &server_only, &g.worker_fns, &wasm_roots);
        if !g.split_plan.is_empty() {
            g.split_items = body
                .items
                .iter()
                .filter(|it| match it {
                    Item::Func { name, .. } | Item::Component { name, .. } => g.split_plan.owned_by.contains_key(name),
                    _ => false,
                })
                .cloned()
                .collect();
        }
    }
    g.items(&body.items, &mut decls);
    // The program's own push handler, for the service worker's `push.js` (sw.rs): written apart,
    // with what it uses counted apart, so the page carries none of it.
    let push_needs = crate::sw::check(&body, &servers, &mut errs);
    let mut push_js: Option<String> = None;
    if let (Mode::Pwa, Some(Item::Func { name: handler, .. })) = (mode, crate::sw::handler(&body)) {
        let items: Vec<Item> = body
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Func { name, .. } if push_needs.contains(name) => Some(it.clone()),
                // (Written as a fn: it keeps no `pending` for a page.)
                Item::Func { name, .. } if name == handler => {
                    let mut it = it.clone();
                    if let Item::Func { pure, .. } = &mut it {
                        *pure = true;
                    }
                    Some(it)
                }
                _ => None,
            })
            .collect();
        let used = std::mem::take(&mut g.used);
        // (No worker of its own: what would be sent to one runs in the service worker itself.)
        let off = std::mem::take(&mut g.off_fns);
        let sent = std::mem::take(&mut g.worker_fns);
        g.sw = true;
        let mut code = String::new();
        // (In a scope of its own: these fns were declared at the top already, for the page.)
        g.push();
        g.items(&items, &mut code);
        g.pop();
        g.sw = false;
        let mut parts = std::mem::replace(&mut g.used, used);
        (g.off_fns, g.worker_fns) = (off, sent);
        parts.insert("NTW");
        // (Each part as it stands in a service worker: `if SWORKER`.)
        let was = asked();
        ASKED.with(|a| *a.borrow_mut() = format!("{was}W"));
        let rt = runtime(&parts);
        ASKED.with(|a| *a.borrow_mut() = was);
        // (Without the marks of where each line came from: no map is made of this file.)
        let (js, _) = crate::srcmap::strip(&format!("{rt}{code}"));
        if errs.is_empty() {
            errs.extend(written_wrong("the push handler's script", &js, &code, &parts, false));
        }
        push_js = Some(crate::sw::file(&js, handler));
    }
    let worker = |g: &Gen| {
        // The worker's source is these fns' own text, read back at run time.
        let fns: Vec<String> = worker_fns.iter().map(|f| format!("${f}")).collect();
        let mut helpers: Vec<String> = Vec::new();
        if g.used.contains("rmv") {
            helpers.push("rmv".into());
        }
        // A battery: the fn that drives it, and its wasm (its file's path, or itself: `Carry`).
        for (name, f) in [
            ("argon2", "A2"),
            ("mlkem", "KEM"),
            ("pow", "POW"),
            ("zip", "ZP"),
            ("img", "IM"),
            ("mp4", "MP"),
            ("aud", "AU"),
            ("scan", "SN"),
            ("search", "SE"),
            ("syntax", "SY"),
            ("font", "FT"),
            ("pdf", "PB"),
            ("html", "HT"),
        ] {
            if g.batteries.contains(name) {
                helpers.push(format!("{f},{f}W:\"{}\"", carry.of(name)));
            }
        }
        // A grammar of the program's own: its battery beside the driver of `syntax`.
        if g.batteries.contains("grammar") || (g.batteries.contains("syntax") && GRAMMARS.get()) {
            helpers.push(format!("GRW:\"{}\"", carry.of("grammar")));
        }
        // Tables: the driver, and the workbook battery's wasm only where a workbook is read or written.
        if g.batteries.contains("xlsx") {
            helpers.push(format!("SH,XLW:\"{}\"", carry.of("xlsx")));
        } else if g.batteries.contains("csv") {
            helpers.push("SH".into());
        }
        if !g.batteries.is_empty() {
            helpers.push("WX".into());
        }
        // A passkey's result carried to a worker and back with its hidden PRF output (`if PASSKEY`).
        if g.used.contains("PKY") {
            helpers.push("pkyw".into());
        }
        // A legacy multi-byte character set read in a worker: the charsets battery, which the
        // worker asks for before a call (part TXB; `if CHARSETS` in workers.mote).
        if g.used.contains("TXB") {
            helpers.push(format!("TXB,CSW:\"{}\",WX,CSR", carry.of("charsets")));
            // (A call the page makes of an `off fn` that can read one waits for it first, in the
            // worker: its entry in the worker's table is wrapped, once the table is made and
            // before any call can come. The fn itself is as it was, for the calls made inside.)
            let mut entries: Vec<String> =
                g.off_fns.iter().filter(|n| g.cs_fns.contains(*n)).map(|n| format!("\\\"${n}\\\"")).collect();
            entries.sort();
            if !entries.is_empty() {
                helpers.push(format!(
                    "CSRW:{{toString:()=>\"queueMicrotask(()=>{{for(const k of[{}])if(T[k]){{const f=T[k];T[k]=async(...a)=>(await CSR(),f(...a))}}}})\"}}",
                    entries.join(",")
                ));
            }
        }
        // What bytes are made from and read as, for the fns that say so.
        for (part, fns) in [
            ("BY", "BY,TX,HX,B64,BYH,BYB"),
            ("BYJ", "BYJ"),
            ("BYN", "BRD,BWR"),
            ("BYF", "BYF"),
            ("BYW", "BYW,BRD,BWR"),
            ("BY32", "B32,BY32,B64U,BYU"),
            ("TXC", "TXC,TXA,TXS,TXL,TXT"),
        ] {
            if g.used.contains(part) {
                helpers.push(fns.into());
            }
        }
        // `richtext` in a fn of the workers': its one fn goes with them, by name.
        if g.used.contains("RXM") && crate::emit::worker_names(&body, &worker_fns, "richtext") {
            helpers.push(if g.used.contains("RXO") { "RXM,RXO".into() } else { "RXM".into() });
        }
        // What an `off fn` calls of the runtime's own that touches no page (`re`, `url`, `xml`,
        // `cbor`, `fmt`, `time`: emit.rs, `WORKER_PARTS`): those parts, as they are written for
        // the page, made once in the worker in a scope of their own (`WPS`), and each name its
        // calls are written as taken from there. `re`'s engine is made in the worker from the
        // module the page hands it (`WX`, as a battery's), before a call of an `off fn` that can
        // run a pattern (its entry in the worker's table is wrapped, as for the charsets'), as a
        // pattern cannot wait where it is run.
        let mut pure: BTreeSet<&'static str> = BTreeSet::new();
        let mut calls: Vec<&str> = Vec::new();
        for (ns, part, names) in crate::emit::WORKER_PARTS {
            if g.used.contains(part) && crate::emit::worker_names(&body, &worker_fns, ns) {
                pure.insert(part);
                calls.extend(names.iter());
            }
        }
        if !pure.is_empty() {
            let (js, _) = runtime_for(&pure, false);
            let (js, _) = crate::srcmap::strip(&js);
            let re = pure.contains("RE");
            let ready = if re {
                "rst=()=>{throw Object.assign(Error(\"re: its engine is not here\"),{said:1})};self.REN=async()=>{if(!rmo)rmo=await WX({},REW)};"
            } else {
                ""
            };
            let code = format!("(()=>{{{js}\n{ready}return{{{}}}}})()", calls.join(","));
            helpers.push(format!("WPS:{{toString:()=>{}}}", crate::diag::json_str(&code)));
            for n in &calls {
                helpers.push(format!("{n}:{{toString:()=>\"WPS.{n}\"}}"));
            }
            if re {
                helpers.push("WX,REW".into());
                let can = crate::lazy::re_fns(&body);
                let mut entries: Vec<String> =
                    g.off_fns.iter().filter(|n| can.contains(*n)).map(|n| format!("\\\"${n}\\\"")).collect();
                entries.sort();
                if !entries.is_empty() {
                    helpers.push(format!(
                        "RENW:{{toString:()=>\"queueMicrotask(()=>{{for(const k of[{}])if(T[k]){{const f=T[k];T[k]=async(...a)=>(await self.REN(),f(...a))}}}})\"}}",
                        entries.join(",")
                    ));
                }
            }
        }
        // `crypto` in an `off fn`: what its calls are made of goes to the workers by name, as the
        // batteries' drivers do. (`SHA`'s table of names is no fn, and `CRC` keeps a table of its
        // own: each is written out there for what it is. `W`, in a worker, is the battery itself.)
        let crypto = crate::emit::worker_crypto(&body, &worker_fns);
        // Files in an `off fn` (`fs`, `zip`, `tar`): a reader, its sources and what inflates, and
        // the private files' own calls, by name as `crypto`'s are (runtime/shared/files.mote).
        let files = crate::emit::worker_reads(&body, &worker_fns, &["fs", "zip", "tar"]);
        if files {
            // (Each with what it needs: a reader's maker and its sources.)
            let mut sent: Vec<&str> = Vec::new();
            for (part, names) in [
                ("FSO", "RDR,RDB,FSO,FSOP"),
                ("ZPS", "RDR,RDB,FSO,FSOP,ZPD,ZPN,ZPO,ZPI,ZPG"),
                ("TAR", "RDR,RDB,TRE"),
                ("FWR", "FWR"),
                ("SLD", "RDR,RDB,FSO,FSOP,FWR,SLK,SLN,SLW,SLO"),
                ("FS", "FSP,fsFile,fsRead,FSR,FSB,FSW,FSD,FSL,noRoom"),
                ("FSM", "FSP,noRoom,FSA,FSE,FSI,FSX,FSM,FSN"),
            ] {
                if g.used.contains(part) {
                    for name in names.split(',') {
                        if !sent.contains(&name) {
                            sent.push(name);
                        }
                    }
                }
            }
            if !sent.is_empty() {
                helpers.push(sent.join(","));
            }
        }
        // `html` in an `off fn` (the battery's calls, by name).
        let html = crate::emit::worker_html(&body, &worker_fns);
        if !crypto && (files || html) {
            // (And what such a fn reads a failure with: once, whichever needs it.)
            if g.used.contains("FK") {
                helpers.push("FK,FKM".into());
            }
            if g.used.contains("ER") || g.used.contains("FK") {
                helpers.push("ER".into());
            }
        }
        if !crypto && html {
            helpers.push("W:{toString:()=>\"(n,a)=>T[n](...a)\"}".into());
        }
        if crypto {
            for (part, sent) in [
                ("SHA", "shk:{toString:()=>JSON.stringify(shk)},shn,shb,SHA"),
                ("MD5", "MD5"),
                ("HMAC", "HMAC"),
                ("PBK", "PBK"),
                ("HKDF", "HKDF"),
                ("CEQ", "CEQ"),
                ("CRC", "CRC:{toString:()=>\"(()=>{let crt=null;return \"+CRC+\"})()\"}"),
                ("RND", "RND"),
                ("RNB", "RNB"),
                ("AES", "AES"),
                ("X25", "X25"),
                ("EDS", "EDS"),
                // (And what such a fn reads a failure with, and writes base32 with: a fn that
                // could wait for nothing had no failure to read.)
                ("FK", "FK,FKM"),
                ("BY32", "B32,BY32,B64U,BYU"),
            ] {
                // (HMAC, PBKDF2 and HKDF need SHA's own helpers, whether or not `crypto.hash` is called.)
                let needed = part == "SHA" && ["HMAC", "PBK", "HKDF"].iter().any(|p| g.used.contains(*p));
                if g.used.contains(part) || needed {
                    helpers.push(sent.into());
                }
            }
            if g.used.contains("ER") || g.used.contains("FK") {
                helpers.push("ER".into());
            }
        }
        if crypto || files {
            helpers.push("W:{toString:()=>\"(n,a)=>T[n](...a)\"}".into());
        }
        // `search` in an `off fn`: the battery is called in the worker itself (part SK, on a page,
        // sends a searcher's calls to the search worker).
        if g.batteries.contains("search") && crate::emit::worker_names(&body, &worker_fns, "search") {
            helpers.push("SK:{toString:()=>\"a=>SE(...a)\"}".into());
        }
        // (A fn of an `extern js` file that says `off`: the call, and where the page's files are found from.)
        let js_off = body.items.iter().any(|it| {
            matches!(it, Item::Func { name, body, .. } if worker_fns.contains(name) && crate::js::of(body).is_some())
        });
        if js_off {
            helpers.push("XJ,XJB".into());
        }
        // (The WebAssembly of the fns that say `wasm` goes to the workers too.)
        if crate::wasm::ROOTS.with(|r| !r.borrow().is_empty()) {
            helpers.push("WSL".into());
        }
        // (Each once: what two features both send, `W` or base32's, is one key of the object.)
        let mut once: Vec<String> = Vec::new();
        for h in helpers {
            if !once.contains(&h) {
                once.push(h);
            }
        }
        format!("WK([{}],{{{}}});", fns.join(","), once.join(","))
    };
    let mark = g.errs.len();
    // Whether the page's start waits for `re`'s engine: its head then asks for the file.
    let mut re_waits = false;
    // And for the charsets battery.
    let mut cs_waits = false;
    // (The compiler's own writing in the page's script, the runtime's left out: `written_wrong`.)
    let mut mine = String::new();
    // Split route chunks finalized below: (filename, js_source, is_home).
    let mut route_chunks: Vec<(String, String, bool)> = Vec::new();
    let (html, js) = match g.html_nodes(&body.view) {
        // Nothing on the page can change, so no JavaScript ships.
        Some(h) => (h, String::new()),
        None => {
            g.errs.truncate(mark);
            g.u("F");
            let mut view = String::new();
            g.nodes(&body.view, "f", &mut view);
            g.settle();
            // Parts that require shell-level setup or write to `core`'s live mutable bindings
            // stay in the shell even if first referenced inside a split route chunk.
            const SHELL_PINNED: &[&str] = &[
                "SQ", "RE", "TXB", "RPC", "LV", "WV", "WK", "WX", "SY", "HT", "SE", "FT", "ZP", "IM", "PB", "SH", "SN",
                "MP", "AU", "A2", "KEM", "POW", "PKY", "TRY", "NT", "NTK", "NTO", "NTE", "NTSO", "RTC", "RTCA", "RTA",
                "RTF", "RTT", "RTH", "RTP", "RTPL", "RTQ", "GO", "UNS", "SC", "SCK", "SCI", "SCP", "SCF", "SCW", "SCO",
                "SCC", "AG", "AHP", "APU", "APB", "APH", "CSP", "DSK", "FH", "FR", "UG", "WD", "MD", "MW", "MDK",
                "MDL", "MDM", "MDQ", "LVR", "ACT", "ASM", "FUP", "NW", "NWS", "AC", "PD", "RC", "TS", "RS", "FK", "ER",
                "RXM", "RXO", "SHA", "HMAC", "PBK", "HKDF",
            ];
            let mut chunk_has_ch = false;
            for draft in &mut g.split_chunks {
                if g.dress_said && draft.used.contains("BX") {
                    draft.used.insert("BXP");
                    if draft.used.contains("BT") {
                        draft.used.insert("BTP");
                    }
                }
                let needed = parts_with_needs(&draft.used, false);
                if needed.contains("CH") {
                    chunk_has_ch = true;
                }
                for p in needed {
                    if SHELL_PINNED.contains(&p) {
                        g.used.insert(p);
                    }
                }
            }
            if carry.files && chunk_has_ch {
                g.u("BL");
            }
            // (What a run of a `newest` action waits for may be in a worker: it is stopped there.)
            if g.off_used && g.used.contains("NW") {
                g.u("NWS");
            }
            // (Where the batteries are files, the page answers the workers that ask for one: BL.)
            // (And `re` in an `off fn`: its engine is made in the worker, from the page's module.)
            let re_off = g.off_used && g.used.contains("RE") && crate::emit::worker_names(&body, &worker_fns, "re");
            if re_off {
                g.u("WX");
            }
            let filed = carry.files
                && g.off_used
                && (g.batteries.iter().any(|b| *b != "csv") || g.used.contains("TXB") || re_off);
            if g.off_used && g.used.contains("TXB") {
                g.u("WX");
                g.u("CSR");
            }
            if filed {
                g.u("WXL");
            }
            if carry.files && (g.used.contains("CH") || g.used.contains("SQ")) {
                g.u("BL");
            }
            let mut start = if g.off_used { worker(&g) } else { String::new() };
            // The app's own words, by language (words.rs): the language is chosen before anything is drawn.
            if !body.words.is_empty() {
                g.u("WD");
                start.push_str(&crate::words::init(&body));
            }
            // Usage: who is counted, and whether the page has routes of its own to say are shown.
            // (What is gathered rides the open line, which a page with usage on keeps: part LV.)
            if g.usage.on() {
                g.u("UG");
                g.u("LV");
                start.push_str(&format!(
                    "UG({},{},{},{},{},{},{},{});",
                    u8::from(g.usage.mode == 2),
                    u8::from(g.usage.dnt),
                    u8::from(g.usage.kept),
                    u8::from(g.used.contains("RS")),
                    u8::from(g.usage.full),
                    g.usage.geo,
                    g.usage.vitals,
                    u8::from(g.usage.auto)
                ));
            }
            if g.used.contains("CH") {
                // A chart's batteries, for the charts' own worker (the rarer layouts only where
                // a chart names one).
                let layouts = if g.chart_layouts { carry.of("layouts") } else { String::new() };
                start.push_str(&format!("CHI(\"{}\",\"{layouts}\");", carry.of("plot")));
            }
            if g.used.contains("SQ") {
                // The glue and the wasm, for its worker: each a file's path, or the glue as text
                // and the wasm deflated, both as base64.
                let glue = carry.of("sqlite.js");
                let glue = if carry.files { format!("\"{glue}\"") } else { format!("atob(\"{glue}\")") };
                start.push_str(&format!("SQI({glue},\"{}\");", carry.of("sqlite")));
            }
            // The local models: the schema the engine reads, and the steps that bring the
            // browser's database to it when the page first uses one.
            if g.local_models {
                let mut all = Vec::new();
                for m in schema.models.iter().filter(|m| m.local) {
                    let checks = g.model_checks(m, false);
                    all.push(crate::model::data(m, &checks));
                }
                start.push_str(&format!("MDS({{{}}},{});", all.join(","), lock.plan(&schema, true)));
            }
            // The checks of the back end's models that the page tries before it sends a row.
            if !g.page_checks.is_empty() {
                let mut all = Vec::new();
                let tried = g.page_checks.clone();
                for m in schema.models.iter().filter(|m| tried.contains(&m.name)) {
                    all.push(format!("{}:[{}]", m.name, g.model_checks(m, true)));
                }
                start.push_str(&format!("MDKS({{{}}});", all.join(",")));
            }
            // The models whose writes the page shows at once: what it needs to know of a row to
            // say what the back end will keep (the key, what fills a field left out, what a
            // reference points at). Nothing of a hidden field, and no rule.
            if !g.page_writes.is_empty() {
                let shown = g.page_writes.clone();
                let all: Vec<String> = schema
                    .models
                    .iter()
                    .filter(|m| shown.contains(&m.name))
                    .map(|m| crate::model::page_data(m, &schema))
                    .collect();
                start.push_str(&format!("MWS({{{}}});", all.join(",")));
            }
            // A page that hears its failures, and has a back end to ask, is told where a fault of its
            // own code was written (part FR; the back end's door: stack.mote).
            if faults_told
                && g.hears
                && (!remote_servers.is_empty()
                    || g.auth
                    || g.live
                    || (g.on_events && native_all.is_empty())
                    || g.notes
                    || g.rtc
                    || schema.any(false))
            {
                g.u("FR");
            }
            // (What the runtime does another way under the strict policy; and, where a new build
            // waits to be asked for, every page listens for one and for the word to change.)
            if said.strict {
                g.u("CSP");
            }
            // (And, once it is drawn, tells the worker it started: `APUR`.)
            let mut drawn = "";
            if said.ask {
                g.u("APU");
                start.push_str("APUI();");
                drawn = "APUR();";
            }
            if let Some(ms) = call_timeout.as_ref().filter(|_| g.used.contains("RPC")) {
                start.push_str(&format!("RPCT({ms});"));
            }
            // The drawings an `icon` whose name is a value may be asked for: those named with `icon("…")`.
            if g.icon_table {
                let all: Vec<String> = g
                    .icons
                    .iter()
                    .map(|n| {
                        format!(
                            "{}:{}",
                            crate::diag::json_str(n),
                            crate::diag::json_str(crate::icons::find(n).unwrap_or(""))
                        )
                    })
                    .collect();
                start.push_str(&format!("ICS({{{}}});", all.join(",")));
            }
            // (Drawn ahead, the page's own drawing takes the place of the one sent: AHT.)
            let put = if ahead {
                g.u("AHP");
                "AHT(f);"
            } else {
                "document.body.append(f);"
            };
            // `re`'s engine: inside the page (part REI), or a file that is here before any
            // pattern runs (part REQ): the page's start waits for it where its own lines run
            // one, and otherwise the components that do are drawn under it (lazy.rs).
            let mut rew = String::new();
            if g.used.contains("RE") {
                if carry.files {
                    g.u("REQ");
                    // (Used, and nothing was found to wait for it: then the page does.)
                    re_waits = re_lazy.start || g.re_gate.is_empty();
                    rew = format!("const REW=\"{}\";\n", carry.of("re"));
                    if re_waits {
                        start.insert_str(0, "await REP();");
                    }
                } else {
                    g.u("REI");
                }
            }
            // The charsets battery, where a `b.text` of the page's can read a legacy multi-byte
            // set: inside the page, or a file that is here before any such call runs (part CSQ),
            // as `re`'s engine is.
            if g.used.contains("TXB") {
                if carry.files {
                    g.u("CSQ");
                    cs_waits = cs_lazy.start || g.cs_gate.is_empty();
                    if cs_waits {
                        start.insert_str(0, "await CSP();");
                    }
                }
                rew.push_str(&format!("const CSW=\"{}\";\n", carry.of("charsets")));
            }
            // Pictures on materials: only where the program says `map` or `sides` somewhere
            // (a field of a record written out), and the lit picture's share only with `render=`.
            if g.dress_said && g.used.contains("BX") {
                g.u("BXP");
                if g.used.contains("BT") {
                    g.u("BTP");
                }
            }
            let shell_rt = runtime(&g.used);
            let mut bridge_js = String::new();
            if !g.split_chunks.is_empty() {
                let shell_closure = parts_with_needs(&g.used, false);
                let mut all_used = g.used.clone();
                for draft in &g.split_chunks {
                    all_used.extend(draft.used.iter().copied());
                }
                let all_closure = parts_with_needs(&all_used, false);
                let (shell_rt_clean, _) = crate::srcmap::strip(&shell_rt);
                let (decls_clean, _) = crate::srcmap::strip(&decls);
                let (start_clean, _) = crate::srcmap::strip(&start);
                let mut shell_decls =
                    crate::split::top_level_decls(&format!("{rew}{shell_rt_clean}{start_clean}{decls_clean}"));
                // `HARDEN` (`function MOTEH(){…}`) is prepended to the shell script later.
                shell_decls.insert("MOTEH".to_string());
                let mut bridge_exports: BTreeSet<String> = BTreeSet::new();
                let mut needs_live_core = false;
                let drafts = std::mem::take(&mut g.split_chunks);
                for (chunk_id, draft) in drafts.into_iter().enumerate() {
                    let chunk_closure = parts_with_needs(&draft.used, false);
                    let exclusive: BTreeSet<&'static str> = chunk_closure.difference(&shell_closure).copied().collect();
                    let mut ex_rt = if exclusive.is_empty() {
                        String::new()
                    } else {
                        crate::split::rewrite_core_live(&runtime_exact(&exclusive, &all_closure))
                    };
                    if exclusive.contains("CH") {
                        let layouts = if g.chart_layouts { carry.of("layouts") } else { String::new() };
                        ex_rt.push_str(&format!("CHI(\"{}\",\"{layouts}\");", carry.of("plot")));
                    }
                    let (owned_clean, _) = crate::srcmap::strip(&draft.owned_code);
                    let (body_clean, _) = crate::srcmap::strip(&draft.body_js);
                    let inner = format!(
                        "{ex_rt}{owned_clean}return ({})=>{{{}const f=F();{}return f}};",
                        draft.params_js, draft.shown_js, body_clean
                    );
                    let refs = crate::split::referenced_idents(&inner);
                    let imports: Vec<String> = refs
                        .intersection(&shell_decls)
                        .filter(|id| !matches!(id.as_str(), "own" | "cur" | "__M"))
                        .cloned()
                        .collect();
                    bridge_exports.extend(imports.iter().cloned());
                    needs_live_core |= inner.contains("__M.own") || inner.contains("__M.cur");
                    let chunk_js = if imports.is_empty() {
                        format!("export default function(__M){{{inner}}}")
                    } else {
                        format!("export default function(__M){{const {{{}}}=__M;{inner}}}", imports.join(","))
                    };
                    if g.errs.is_empty() && errs.is_empty() {
                        if let Err((at, why)) = crate::jscheck::check(&chunk_js) {
                            let (line, col, near) = crate::jscheck::place(&chunk_js, at);
                            let msg = format!(
                                "internal: route chunk `{}` as written would not load: {why}, at its line {line}, column {col}: `{near}`",
                                draft.slug
                            );
                            errs.push(Diag::new((1, 1), "H536", &msg).fix(INTERNAL_FIX));
                        }
                    }
                    let hash = pwa::hash(&[chunk_js.as_bytes()]);
                    let filename = format!("assets/r.{}.{hash}.js", draft.slug);
                    let marker = format!("\"__MOTE_CHUNK_{chunk_id}__\"");
                    let quoted = crate::diag::json_str(&filename);
                    view = view.replace(&marker, &quoted);
                    decls = decls.replace(&marker, &quoted);
                    route_chunks.push((filename, chunk_js, draft.is_home));
                }
                let mut entries: Vec<String> = bridge_exports.into_iter().collect();
                if needs_live_core {
                    entries.push("get own(){return own}".into());
                    entries.push("get cur(){return cur}".into());
                }
                bridge_js = format!("const __M={{{}}};", entries.join(","));
            }
            mine = format!("{start}{decls}{bridge_js}const f=F();{view}{put}{drawn}");
            (String::new(), format!("{rew}{shell_rt}{mine}"))
        }
    };

    // The marks of where each statement came from are taken out: what ships is as it was.
    let (js, page_segs) = crate::srcmap::strip(&js);
    // (And it is read back: every name of the runtime's it calls is in it, and it would load.)
    if !js.is_empty() && g.errs.is_empty() && errs.is_empty() {
        errs.extend(written_wrong("the page's script", &js, &mine, &g.used, false));
    }
    errs.append(&mut g.errs);
    // (For `check --perf`: the lists a page keeps whole.)
    for (pos, msg) in &g.unbounded {
        notes.push(Diag::new(*pos, "P002", msg));
    }
    // (And what the back end does in a loop, and the `live` fns that cannot be shared: perf.rs.)
    notes.extend(crate::perf::back_end_notes(&body, &schema, &server_only));
    // (The paths the back end answers itself, `server route`s: never the page, as a service worker that keeps the build must know.)
    let mut back_paths: Vec<String> = Vec::new();
    // The back end: the `server fn`s and what they reach, as one module for Bun.
    let mut server = None;
    // (The mover's arguments: the schema and the plan, as `MDS` is given them.)
    let mut moving: Option<String> = None;
    // (And the logs and facts, as `STS` is given them: the mover copies them too.)
    let mut moving_streams: Option<String> = None;
    let mut server_segs = Vec::new();
    let mut desktop_host = None;
    let mut desktop_segs = Vec::new();
    // (The parts of the runtime the back end carries that open doors of their own: `access.rs`.)
    let mut doors: Vec<&'static str> = Vec::new();
    let own_back_end = !remote_servers.is_empty()
        || g.auth
        || g.live
        || (g.on_events && native_all.is_empty())
        || g.notes
        || g.rtc
        || schema.any(false);
    let has_back_end = own_back_end || ahead;
    // A program with no page (no markup, and no code of the page's): its back end answers 404 at
    // an address that no route and no file is, as for a file that is not there (`if PAGELESS`,
    // runtime/server/serve.mote). One with a page answers such an address with the page.
    if body.view.is_empty() && js.is_empty() {
        ASKED.with(|a| a.borrow_mut().push('N'));
    }
    // (A picture of the program's own needs the page's whole address: `url=`, or a back end that
    // serves the page and writes in the address it was asked at: a program with a back end has one.)
    {
        let first = body
            .items
            .iter()
            .find_map(|it| if let Item::App { attrs, .. } = it { attrs.first().map(|a| a.pos) } else { None })
            .unwrap_or((1, 1));
        share.settle(has_back_end, &mut errs, &mut warnings, first);
    }
    if has_back_end {
        let mut s = Gen::new();
        s.shape_tys = shape_tys(&body);
        s.outside = g.outside.clone();
        s.kit = kit;
        s.schema = g.schema.clone();
        s.server_mode = true;
        s.js_rets = js_rets.clone();
        s.js = crate::js::server_loads(&body, matches!(mode, Mode::Dev | Mode::Test));
        s.usage = usage;
        s.server_fns = remote_servers.clone();
        s.server_off_fns = remote_off_fns.clone();
        s.server_only = server_only.clone();
        s.server_needs = server_needs.clone();
        s.async_fns = g.async_fns.clone();
        s.kit_async = g.kit_async.clone();
        s.waits = method_waits.clone();
        s.index_fors = g.index_fors.clone();
        s.c3.jobs = job_fns.clone();
        s.c3.test = testing;
        s.c3.callable = body
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Func { name, thread: 3 | 4 | SERVER_OFF, requires, .. }
                    if requires.as_deref() != Some("peer") =>
                {
                    Some(name.clone())
                }
                _ => None,
            })
            .collect();
        if testing {
            for (i, file) in sources.iter().enumerate() {
                for (n, line) in std::fs::read_to_string(file).unwrap_or_default().lines().enumerate() {
                    s.c3.lines.insert(i as u32 * FILE_LINES + n as u32 + 1, line.to_string());
                }
            }
        }
        let fns: Vec<Item> = body
            .items
            .iter()
            .filter(|it| matches!(it, Item::Func { name, thread, .. } if server_needs.contains(name) && !is_native_thread(*thread)))
            .cloned()
            .collect();
        // (A model is a shape too, for an argument a `server fn` takes.)
        let shapes: HashSet<String> = body
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Shape { name, .. } => Some(name.clone()),
                Item::Model(m) => Some(m.name.clone()),
                _ => None,
            })
            .collect();
        // What each call to another back end is to give: the runtime checks the answer against it.
        for it in &body.items {
            if let Item::Func { name, thread: 10, ret, .. } = it {
                s.extern_rets.insert(name.clone(), ret.as_ref().map(|t| wire(t, &shapes)).unwrap_or("\"j\"".into()));
            }
        }
        let mut code = String::new();
        // (The back end's fns that say `wasm` go into the same module, brought in the same way.)
        if let Some(m) = wasm
            .as_ref()
            .filter(|m| fns.iter().any(|it| matches!(it, Item::Func { name, .. } if m.roots.contains(name))))
        {
            code.push_str(&m.loader());
            code.push_str("WSL();");
        }
        // The derives written out whole that those fns name: the back end's too.
        let mut named: HashSet<String> = HashSet::new();
        for it in &fns {
            if let Item::Func { body, .. } = it {
                crate::ast::walk_stmts(body, &mut |x| {
                    if let Expr::Id(n, _) = x {
                        named.insert(n.clone());
                    }
                });
            }
        }
        for it in &body.items {
            if let Item::Derive { name, expr, .. } = it {
                if named.contains(name) && crate::ast::constant(expr) {
                    s.constant(name, expr, &mut code);
                }
            }
        }
        s.items(&fns, &mut code);
        server_js = Some(s.js.clone());
        let mut table = Vec::new();
        let mut names = Vec::new();
        let mut first = (1, 1);
        for it in &body.items {
            if let Item::Func { name, params, types, thread: t @ (3 | 4 | SERVER_OFF), requires, pos, .. } = it {
                first = *pos;
                let ts: Vec<String> =
                    types.iter().map(|t| t.as_ref().map(|t| wire(t, &shapes)).unwrap_or("\"j\"".into())).collect();
                let ps: Vec<String> = params.iter().map(|p| crate::diag::json_str(p)).collect();
                // Who may call: one of the runtime's own words; a test that asks who is signed in is
                // `signedIn` first (nobody is "sign in first"), and then the test (`guard.rs`).
                let word = match requires.as_deref() {
                    Some(r @ ("signedIn" | "peer" | "anyone")) => Some(r),
                    _ if guards.signed.contains(name) => Some("signedIn"),
                    _ => None,
                };
                let mut rule = word.map(|r| format!(",{}", crate::diag::json_str(r))).unwrap_or_default();
                // (Where a model's hidden fields stand in what it returns: the door leaves them out.)
                let hidden = door.hides.get(name);
                let guard = guards.guards.get(name);
                let is_off = *t == SERVER_OFF;
                if hidden.is_some() || guard.is_some() || is_off {
                    rule = format!(
                        "{},{}",
                        if rule.is_empty() { ",null" } else { &rule },
                        hidden.map(|p| p.as_str()).unwrap_or("null")
                    );
                }
                if guard.is_some() || is_off {
                    rule = format!("{rule},{}", guard.map(|g| g.as_str()).unwrap_or("null"));
                }
                if is_off {
                    s.u("SOFF");
                    rule.push_str(",4");
                }
                table.push(format!(
                    "{}:[${name},[{}],[{}]{rule}]",
                    crate::diag::json_str(name),
                    ts.join(","),
                    ps.join(",")
                ));
                names.push(name.clone());
            }
        }
        let mut defs: Vec<String> = body
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Shape { name, fields, .. } => {
                    Some(format!("{}:{}", crate::diag::json_str(name), wire(&Ty::Record(fields.clone()), &shapes)))
                }
                _ => None,
            })
            .collect();
        for m in &schema.models {
            defs.push(format!("{}:{}", crate::diag::json_str(&m.name), wire(&crate::model::row_type(m), &shapes)));
        }
        s.u("SRV");
        // (Bytes in a call or in its answer: both sides pack and unpack them.)
        if door.bytes || door.peer_bytes {
            s.u("WB");
        }
        // A fn only other back ends call: the runtime checks each request's signature (peer.mote).
        if !peers.is_empty() {
            s.u("PEER");
        }
        // The models kept here: the schema the engine reads, the steps that bring the
        // database to it when the back end starts, the hooks, and the door the page calls through.
        // (Jobs, `server at` and `migrate` keep what they know in the models' database, so a
        // program with any of them has one, models or not.)
        let later = body
            .items
            .iter()
            .any(|it| matches!(it, Item::Func { thread: crate::c3::JOB | crate::c3::AT | crate::c3::MIGRATE, .. }));
        if schema.any(false) || later {
            s.u("MD");
            s.u("MDD");
            if schema.uses_me() {
                s.u("AUTH");
            }
            if schema.models.iter().any(|m| m.fields.iter().any(|f| f.file)) {
                s.u("FILE");
            }
            let mut all = Vec::new();
            for m in schema.models.iter().filter(|m| !m.local) {
                let checks = s.model_checks(m, false);
                all.push(crate::model::data(m, &checks));
            }
            let mut hooks: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<String>>> =
                Default::default();
            for it in &body.items {
                if let Item::Func { name, thread: 5, .. } = it {
                    let parts: Vec<&str> = name.split('$').collect();
                    let when = format!("{} {}", parts[1], parts[3]);
                    hooks.entry(parts[2].to_string()).or_default().entry(when).or_default().push(format!("${name}"));
                }
            }
            let hooks: Vec<String> = hooks
                .iter()
                .map(|(model, by)| {
                    let each: Vec<String> = by
                        .iter()
                        .map(|(when, fns)| format!("{}:[{}]", crate::diag::json_str(when), fns.join(",")))
                        .collect();
                    format!("{model}:{{{}}}", each.join(","))
                })
                .collect();
            // (`app`: what this program is called, among the apps that share a database.)
            let plan = lock.plan(&schema, false).replacen('{', &format!("{{app:{},", crate::diag::json_str(&title)), 1);
            moving = Some(format!("{{{}}},{plan}", all.join(",")));
            code.push_str(&format!("\nMDS({{{}}},{plan});MDH({{{}}});", all.join(","), hooks.join(",")));
            table.push("...MDD()".into());
        }
        let label_of = |word: &str, pos: &Pos| {
            let file = sources
                .get((pos.0 / FILE_LINES) as usize)
                .and_then(|f| f.file_name())
                .map(|f| format!("{}:", f.to_string_lossy()))
                .unwrap_or_else(|| "line ".into());
            format!("{word} ({file}{})", pos.0 % FILE_LINES)
        };
        // Work that is done later: each `job fn` (its work, the types its arguments are checked
        // against when it runs, their names, its options), and who hears one given up on.
        let mut jobs = Vec::new();
        let mut ats = Vec::new();
        let mut migrations = Vec::new();
        let mut tests = Vec::new();
        for it in &body.items {
            match it {
                Item::Func { name, params, types, thread: crate::c3::JOB, every, .. } => {
                    let ts: Vec<String> =
                        types.iter().map(|t| t.as_ref().map(|t| wire(t, &shapes)).unwrap_or("\"j\"".into())).collect();
                    let ps: Vec<String> = params.iter().map(|p| crate::diag::json_str(p)).collect();
                    let said = |which: &str| match every {
                        Some(Expr::Object(fs)) => fs.iter().find(|(k, _)| k == which).map(|(_, v)| v.clone()),
                        _ => None,
                    };
                    let number = |which: &str, unsaid: &str| match said(which) {
                        Some(Expr::Num(n)) => n,
                        _ => unsaid.to_string(),
                    };
                    jobs.push(format!(
                        "{}:[$job${name},[{}],[{}],{{retries:{},timeout:{},unique:{},me:{}}}]",
                        crate::diag::json_str(name),
                        ts.join(","),
                        ps.join(","),
                        number("retries", "5"),
                        number("timeout", "300000"),
                        said("unique").is_some(),
                        said("me").is_some()
                    ));
                }
                Item::Func { name, thread: crate::c3::ON_JOB, .. } => {
                    s.u("JOB");
                    code.push_str(&format!("\nJOBH(${name});"));
                }
                Item::Func { name, thread: crate::c3::AT, every: Some(Expr::Str(said)), pos, .. } => {
                    let (spec, zone) = said.split_once('|').unwrap_or((said, ""));
                    if let Ok((days, hour, minute)) = crate::c3::at_spec(spec) {
                        let days: Vec<String> = days.iter().map(|d| d.to_string()).collect();
                        ats.push(format!(
                            "[{},{{days:[{}],hour:{hour},minute:{minute},zone:{}}},${name}]",
                            crate::diag::json_str(&label_of("server at", pos)),
                            days.join(","),
                            crate::diag::json_str(if zone.is_empty() { "UTC" } else { zone })
                        ));
                    }
                }
                Item::Func { name, thread: crate::c3::MIGRATE, every: Some(Expr::Str(said)), pos, .. } => {
                    migrations.push(format!(
                        "[{},{},${name}]",
                        crate::diag::json_str(said),
                        crate::diag::json_str(&label_of("migrate", pos))
                    ));
                }
                Item::Func {
                    name, thread: crate::c3::TEST, every: Some(Expr::Str(said)), pos, body: lines, ..
                } => {
                    // (`given env "KEY" is "value"`: the settings its back end starts with.)
                    let env: Vec<String> = lines
                        .iter()
                        .filter_map(|s| match s {
                            Stmt::Expr(Expr::Call(c, args), _) if matches!(&**c, Expr::Id(n, _) if n == "given$env") => {
                                match (args.get(1), args.get(2)) {
                                    (Some(Expr::Str(k)), Some(Expr::Str(v))) => {
                                        Some(format!("{}:{}", crate::diag::json_str(k), crate::diag::json_str(v)))
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        })
                        .collect();
                    // (A test of the page says so last: the harness listens for it, and gives it a browser.)
                    let paged = crate::c3::paged(name);
                    tests.push(format!(
                        "[{},{},${name}{}{}]",
                        crate::diag::json_str(said),
                        crate::diag::json_str(label_of("", pos).trim().trim_matches(|c| c == '(' || c == ')')),
                        if env.is_empty() && !paged { String::new() } else { format!(",{{{}}}", env.join(",")) },
                        if paged { ",1" } else { "" }
                    ));
                }
                _ => {}
            }
        }
        if !migrations.is_empty() {
            s.u("MIG");
            code.push_str(&format!("\nMIG([{}]);", migrations.join(",")));
        }
        if !jobs.is_empty() {
            s.u("JOB");
            // (With usage on, each run of a job is told: usage.rs.)
            let (open, shut) = if s.usage.on() { ("UGJ(", ")") } else { ("", "") };
            code.push_str(&format!("\nJOBS({open}{{{}}}{shut},{{{}}});", jobs.join(","), defs.join(",")));
        }
        if !ats.is_empty() {
            s.u("AT");
            code.push_str(&format!("\nAT([{}]);", ats.join(",")));
        }
        // The back end's own work: what runs when it has started, and what runs on a timer.
        let mut starts = Vec::new();
        let mut everys = Vec::new();
        let mut stops = Vec::new();
        for it in &body.items {
            // `server on failure(f)`: told of every fault, in the order written.
            if let Item::Func { name, thread: 13, .. } = it {
                s.u("LOG");
                code.push_str(&format!("\nLOGH(${name});"));
            }
            if let Item::Func { name, thread: thread @ (6 | 7 | 14), every, pos, .. } = it {
                let file = sources
                    .get((pos.0 / FILE_LINES) as usize)
                    .and_then(|f| f.file_name())
                    .map(|f| format!("{}:", f.to_string_lossy()))
                    .unwrap_or_else(|| "line ".into());
                let word = match *thread {
                    6 => "start",
                    7 => "every",
                    _ => "stop",
                };
                let label = crate::diag::json_str(&format!("server {word} ({file}{})", pos.0 % FILE_LINES));
                match every {
                    Some(ms) => {
                        s.pos = *pos;
                        // (`once`: of the back ends that share the models' database, one runs it.)
                        let once = if name.ends_with("$once") { ",1" } else { "" };
                        everys.push(format!("[{label},{},${name}{once}]", s.expr(ms)));
                    }
                    None if *thread == 14 => stops.push(format!("[{label},${name}]")),
                    None => starts.push(format!("[{label},${name}]")),
                }
            }
        }
        // `server listen name(c) port=…`: [what to call it, its name, what it says, its limit, fn] each,
        // the listeners opened once the back end has started (runtime/server/socket.mote, part LSN).
        let mut listens = Vec::new();
        for it in &body.items {
            if let Item::Func { name, thread: crate::listen::LISTEN, every, guard, pos, .. } = it {
                let shown = crate::listen::name_of(name);
                let label = crate::diag::json_str(&label_of(&format!("server listen {shown}"), pos));
                s.pos = *pos;
                let said = every.as_ref().map(|e| s.expr(e)).unwrap_or_else(|| "{}".into());
                let limit = guard
                    .as_ref()
                    .and_then(|g| g.limit.as_ref())
                    .and_then(|l| crate::listen::limit(shown, l).ok())
                    .unwrap_or_else(|| "0".into());
                listens.push(format!("[{label},{},{said},{limit},${name}]", crate::diag::json_str(shown)));
            }
        }
        if !listens.is_empty() {
            s.u("LSN");
            code.push_str(&format!("\nLSN([{}]);", listens.join(",")));
        }
        // Usage: each `server on usage(batch)` block is told what was gathered, on a timer (one more
        // `server every`, so that a test's clock runs it and stopping lets it finish) and once more as
        // the back end stops; the door a page posts what it saw to is one more call.
        // The door a page tells its faults at (stack.mote), where it does.
        if g.used.contains("FR") {
            s.u("PFD");
            table.push("...PFD()".into());
        }
        // A `live` value kept a window at a time (runtime/server/window.mote): only a page that
        // keeps one has the back end wrap its line and the telling of a turn.
        if g.used.contains("WV") {
            s.u("WIN");
            code.push_str("\nWINS();");
        }
        if s.usage.on() {
            s.u("UG");
            for it in &body.items {
                if let Item::Func { name, thread: crate::usage::ON_USAGE, .. } = it {
                    code.push_str(&format!("\nUGH(${name});"));
                }
            }
            // (`dnt=ignore` is said to the back end too: unsaid, a request whose browser asks not
            // to be tracked is counted by name and for nobody.)
            if s.usage.dnt {
                code.push_str(&format!("\nUG({},{},1);", s.usage.mode, s.usage.geo));
            } else {
                code.push_str(&format!("\nUG({},{});", s.usage.mode, s.usage.geo));
            }
            // (In a test it is handed over when the test moves its clock: runtime/server/test.mote.)
            if !testing {
                everys.push("[\"server on usage\",UGE(),UGF]".to_string());
            }
            table.push("...UGD()".into());
        }
        // Logs and facts (stream.rs): what each is, and each log's consumers; in a test, the
        // consumers are handed what they have not seen whenever the test moves its clock.
        if !s.schema.streams.is_empty() {
            s.u("ST");
            let streams = crate::stream::data(&s.schema.streams);
            code.push_str(&format!("\nSTS({streams});"));
            moving_streams = Some(streams);
            for st in s.schema.streams.clone().iter() {
                for (c, f) in &st.consumers {
                    let (log, c) = (crate::diag::json_str(st.name()), crate::diag::json_str(c));
                    code.push_str(&format!("\nSTC({log},{c},${f});"));
                }
            }
        }
        // (The page is sent with the strict policy's headers: the words are put in once the page is whole.)
        if said.strict {
            s.u("POL");
            code.push_str(&format!("\nPOLS({POLICY_MARK});"));
        }
        // The routes, in the order written: [method, path, fn, who may call].
        let mut routes = Vec::new();
        for it in &body.items {
            if let Item::Func { name, thread: 8, every, requires, guard, .. } = it {
                let (method, path) = crate::routes::of(name, every);
                // (`cors=`: what the route says of other origins' pages, the sixth of its row.)
                let cors = guard
                    .as_ref()
                    .and_then(|g| g.cors.as_ref())
                    .and_then(|(said, _)| crate::routes::cors_plan(said, &method).ok());
                let word = match requires.as_deref() {
                    Some(r @ ("signedIn" | "anyone")) => Some(r),
                    _ if guards.signed.contains(name) => Some("signedIn"),
                    _ => None,
                };
                let mut rule = word.map(|r| format!(",{}", crate::diag::json_str(r))).unwrap_or_default();
                if let Some(g) = guards.guards.get(name) {
                    rule = format!("{},{g}", if rule.is_empty() { ",null" } else { &rule });
                }
                // (A row with no `cors=` is as it always was.)
                if let Some(c) = cors {
                    let before = if rule.is_empty() {
                        ",null,null".to_string()
                    } else if guards.guards.contains_key(name) {
                        rule.clone()
                    } else {
                        format!("{rule},null")
                    };
                    rule = format!("{before},{c}");
                }
                routes.push(format!(
                    "[{},{},${name}{rule}]",
                    crate::diag::json_str(&method),
                    crate::diag::json_str(&path)
                ));
                names.push(format!("{method} {path}"));
                if !back_paths.contains(&path) {
                    back_paths.push(path);
                }
            }
        }
        if !routes.is_empty() {
            s.u("RTE");
        }
        // `body=4096` on a route or a fn: what each may be sent, read no further (part BCAP), and
        // the runtime's own `if BODYCAP` settled for it. (None says it: the bytes they were.)
        let caps = crate::routes::body_caps(&body, &mut Vec::new());
        if !caps.is_empty() {
            s.u("BCAP");
            let caps: Vec<String> = caps.iter().map(|(k, n)| format!("{}:{n}", crate::diag::json_str(k))).collect();
            code.push_str(&format!("\nBCAPS({{{}}});", caps.join(",")));
            ASKED.with(|a| a.borrow_mut().push('B'));
        }
        let mut work = String::new();
        if !starts.is_empty() || !everys.is_empty() || !stops.is_empty() {
            s.u("BG");
            work = format!("BG([{}],[{}],[{}]);\n", starts.join(","), everys.join(","), stops.join(","));
        }
        // The secrets the back end must be given: it says which are missing, all at once, and does not start.
        if s.used.contains("SEC") {
            let mut keys: Vec<String> = Vec::new();
            // (Those that may be unset, `secret("KEY", "")`: not needed to start, and hidden all the same.)
            let mut maybe: Vec<String> = Vec::new();
            crate::ast::walk_body(&body, &mut |e| {
                if let Expr::Call(f, args) = e {
                    if let (Expr::Id(n, _), [Expr::Str(key)]) = (&**f, &args[..]) {
                        if n == "secret" && !keys.contains(key) {
                            keys.push(key.clone());
                        }
                    }
                    if let (Expr::Id(n, _), [Expr::Str(key), Expr::Str(_)]) = (&**f, &args[..]) {
                        if n == "secret" && !maybe.contains(key) {
                            maybe.push(key.clone());
                        }
                    }
                }
            });
            let keys: Vec<String> = keys.iter().map(|k| crate::diag::json_str(k)).collect();
            let maybe: Vec<String> = maybe.iter().map(|k| crate::diag::json_str(k)).collect();
            code = format!("SECS([{}],[{}]);\n{code}", keys.join(","), maybe.join(","));
        }
        // What guards a call beyond one word: the rules' tests, and the limits (guard.mote).
        if !guards.guards.is_empty() {
            s.u("GRD");
            code.push_str(&format!("\nGRDR({{{}}});", guards.rules));
            if !guards.signed.is_empty() {
                s.u("AUTH");
            }
        }
        if g.auth || s.auth {
            s.u("AUTH");
        }
        if testing {
            s.u("TEST");
            s.u("AUTH");
        }
        // (What the program is called: an acting holds in the app that began it.)
        if s.used.contains("AUTH") {
            code.push_str(&format!("\nAUAP({});", crate::diag::json_str(&title)));
        }
        // The back end's words for an admin page (runtime/server/zz_admin.mote). A model chosen at run
        // time is described with what each field was declared as; `app.info()` says what the build
        // is called and which settings it reads. (The build's own name and the access report are
        // known only once everything is written: they are put in where these marks stand, below.)
        if s.used.contains("MDG") {
            let words: Vec<String> = schema
                .models
                .iter()
                .filter(|m| !m.local)
                .map(|m| {
                    let fields: Vec<String> = m
                        .fields
                        .iter()
                        .map(|f| format!("{}:{}", f.name, crate::diag::json_str(&crate::access::ty(&f.ty))))
                        .collect();
                    format!("{}:{{{}}}", m.name, fields.join(","))
                })
                .collect();
            code.push_str(&format!("\nMDGT({{{}}});", words.join(",")));
        }
        if s.used.contains("INFO") {
            let keys = |all: Vec<(String, Vec<String>)>| {
                all.iter().map(|(k, _)| crate::diag::json_str(k)).collect::<Vec<_>>().join(",")
            };
            code.push_str(&format!(
                "\nINFS({{name:{},build:\"{BUILD_MARK}\",env:[{}],secrets:[{}]}}{});",
                crate::diag::json_str(&title),
                keys(crate::ops::env_keys(&body, &sources)),
                keys(crate::ops::secret_keys(&body, &sources)),
                if s.e3_access { format!(",{ACCESS_MARK}") } else { String::new() }
            ));
        }
        // (With usage on, a page's line is also how what it saw reaches here, and how long it is here.)
        if g.live || (g.on_events && (!remote_servers.is_empty() || native_all.is_empty())) || s.live || s.usage.on() {
            s.u("LIVE");
        }
        // Calls: rooms and their signalling, on the open line; and the program's word on who may be in one
        // (with none, every room is refused).
        if g.rtc {
            s.u("LIVE");
            s.u("RTS");
            // (With models, which may be kept in Postgres, the rooms may be shared by several back
            // ends at that database: part RTSQ, which does nothing until MOTE_SQL says postgres.)
            if s.used.contains("MD") {
                s.u("RTSQ");
            }
            if body.items.iter().any(|it| matches!(it, Item::Func { thread: 9, .. })) {
                code.push_str("\nRTSG($call$guard);");
            }
            // A ring goes to devices too where the pages show rings and the program notifies
            // (part RTSP), and a device turns it down with a call of the runtime's own.
            if g.rings && (g.notes || s.notes) {
                s.u("RTSP");
                table.push("\"rtc.decline\":[RTSD,[\"s\"],[\"id\"],\"signedIn\"]".to_string());
            }
        }
        if g.notes || s.notes {
            s.u("NOTE");
        }
        // What it keeps on its own disk, said as it starts where that disk may not last (part DATA's DISKW).
        // (A back end that keeps nothing there is as it was: no part, no line.)
        let kept_parts: Vec<&'static str> =
            ["AUTH", "NOTE", "FILE", "LIVE", "RTS", "PEER", "UG"].into_iter().filter(|p| s.used.contains(p)).collect();
        let kept_on_disk = crate::access::survey(
            &crate::access::Program {
                body: body.clone(),
                kit,
                needs: server_needs.clone(),
                only: server_only.clone(),
                parts: kept_parts,
            },
            &schema,
            &sources,
            shown,
        )
        .disk_runtime();
        if kept_on_disk != "[]" {
            s.u("DATA");
            code.push_str(&format!("\nDISKW({kept_on_disk});"));
        }
        if s.used.contains("FILE") && !schema.models.iter().any(|m| m.fields.iter().any(|f| f.file)) {
            let msg = "`files` keeps what a model's `file` field holds, and no model has one";
            s.errs.push(Diag::new(first, "H110", msg).fix("give a model a field of type `file`: `photo: file?`"));
        }
        // What a shared link shows, written by the back end into each page it serves: the page's
        // whole address, and a route's own tags at its path (runtime/server/share.mote).
        if ahead {
            s.u("AHD");
        }
        if mode == Mode::Pwa {
            if let Some(call) = share.for_back_end(&title) {
                s.u("SHP");
                code.push_str(&format!("\n{call}"));
            }
        }
        // (`re` on the back end: its engine is carried, and made when a pattern is first run.)
        if s.used.contains("RE") {
            s.u("REI");
        }
        // (The mover: part MOVE and what it needs, with the stores of the program's that it moves,
        // and nothing else the program uses: no part that asks for a setting of its own as it loads.)
        let mover = MOVING.get() && !testing;
        let carried: BTreeSet<&'static str> = if mover {
            let mut parts: BTreeSet<&'static str> = BTreeSet::from(["MOVE"]);
            parts.extend(["NOTE", "FILE", "AUTH", "ST"].into_iter().filter(|p| s.used.contains(p)));
            parts
        } else {
            s.used.clone()
        };
        let (rt, missing) = server_runtime(&carried);
        doors =
            ["AUTH", "NOTE", "FILE", "LIVE", "RTS", "PEER", "UG"].into_iter().filter(|p| s.used.contains(p)).collect();
        // Where people sign in, a `server fn` that does not say who may call it is said (a
        // warning, for a time: it will be an error).
        if s.used.contains("AUTH") {
            warnings.extend(crate::guard::unguarded(&body, kit));
        }
        if !missing.is_empty() {
            let msg = format!("a `server fn` uses something only a page has (runtime `{}`)", missing.join("`, `"));
            s.errs.push(
                Diag::new(first, "H091", &msg)
                    .fix("the back end has sql, fs, net, proc, env and crypto; do the rest in the page"),
            );
        }
        errs.append(&mut s.errs);
        // A battery the back end uses: its wasm, deflated, as base64, for the back end's own loader.
        for (name, f, wasm) in [
            ("search", "SE", SEARCH),
            ("syntax", "SY", SYNTAX),
            ("font", "FT", FONT),
            ("zip", "ZP", ZIP),
            ("img", "IM", IMG),
            ("xlsx", "XL", XLSX),
            ("pdf", "PB", PDF),
            ("argon2", "A2", ARGON2),
            ("mlkem", "KEM", MLKEM),
            ("pow", "POW", POW),
            ("html", "HT", HTMLB),
        ] {
            if s.batteries.contains(name) {
                code = format!("const {f}W=\"{}\";\n{code}", pwa::base64(&crate::flate::deflate(wasm, 9)));
            }
        }
        if s.batteries.contains("grammar") || (s.batteries.contains("syntax") && GRAMMARS.get()) {
            code = format!("const GRW=\"{}\";\n{code}", pwa::base64(&crate::flate::deflate(GRAMMAR, 9)));
        }
        // The thread that draws pages ahead: its own script (parts DOM and AHW, and `AHW()`), as a
        // text the back end begins a worker with (runtime/server/ahead.mote).
        if s.used.contains("AHD") {
            let (thread, _) = crate::srcmap::strip(&server_runtime(&BTreeSet::from(["AHW"])).0);
            code = format!("const AHWS={};\n{code}", crate::diag::json_str(&format!("{thread}AHW();\n")));
        }
        // Off-thread worker script for `server off fn`s (runtime/server/off.mote).
        if s.used.contains("SOFF") && !remote_off_fns.is_empty() {
            let mut wg = Gen::new();
            wg.shape_tys = s.shape_tys.clone();
            wg.outside = s.outside.clone();
            wg.kit = kit;
            wg.schema = s.schema.clone();
            wg.server_mode = true;
            wg.js_rets = js_rets.clone();
            wg.js = crate::js::server_loads(&body, matches!(mode, Mode::Dev | Mode::Test));
            wg.server_fns = remote_servers.clone();
            wg.server_only = server_only.clone();
            wg.server_needs = server_needs.clone();
            wg.async_fns = g.async_fns.clone();
            wg.kit_async = g.kit_async.clone();
            wg.waits = method_waits.clone();
            wg.index_fors = g.index_fors.clone();
            let mut wcode = String::new();
            let w_fns: Vec<Item> = body
                .items
                .iter()
                .filter(|it| matches!(it, Item::Func { name, thread, .. } if server_needs.contains(name) && matches!(*thread, 0..=4 | 11 | 12 | SERVER_OFF)))
                .cloned()
                .collect();
            if let Some(m) = wasm
                .as_ref()
                .filter(|m| w_fns.iter().any(|it| matches!(it, Item::Func { name, .. } if m.roots.contains(name))))
            {
                crate::wasm::set_roots(Some(m));
                wcode.push_str(&m.loader());
                wcode.push_str("WSL();\n");
            }
            for it in &body.items {
                if let Item::Derive { name, expr, .. } = it {
                    if crate::ast::constant(expr) {
                        wg.constant(name, expr, &mut wcode);
                    }
                }
            }
            wg.items(&w_fns, &mut wcode);
            crate::wasm::set_roots(None);
            if wg.used.contains("RE") {
                wg.u("REI");
            }
            // Strip parts that only belong on the main server thread (`SOFF` and `LIVE` are bridged via postMessage).
            let mut wparts = wg.used.clone();
            wparts.remove("SOFF");
            wparts.remove("LIVE");
            wparts.remove("SRV");
            let (wrt, _) = server_runtime(&wparts);
            let mut wbats = String::new();
            for (name, f, wasm) in [
                ("search", "SE", SEARCH),
                ("syntax", "SY", SYNTAX),
                ("font", "FT", FONT),
                ("zip", "ZP", ZIP),
                ("img", "IM", IMG),
                ("xlsx", "XL", XLSX),
                ("pdf", "PB", PDF),
                ("argon2", "A2", ARGON2),
                ("mlkem", "KEM", MLKEM),
                ("pow", "POW", POW),
                ("html", "HT", HTMLB),
            ] {
                if wg.batteries.contains(name) {
                    wbats.push_str(&format!("const {f}W=\"{}\";\n", pwa::base64(&crate::flate::deflate(wasm, 9))));
                }
            }
            let mut off_entries: Vec<String> =
                remote_off_fns.iter().map(|n| format!("{}:${n}", crate::diag::json_str(n))).collect();
            off_entries.sort();
            let harness = format!(
                concat!(
                    "let _cf=null;\n",
                    "function SOFFP(v){{postMessage({{t:\"p\",v}});}}\n",
                    "function SOFFC(){{return _cf?Atomics.load(_cf,0)!==0:false;}}\n",
                    "function EMIT(n,v){{postMessage({{t:\"e\",n,v}});}}\n",
                    "const _FNS={{{entries}}};\n",
                    "self.onmessage=async(ev)=>{{const d=ev.data;if(!d||d.t==\"c\")return;_cf=d.sab?new Int32Array(d.sab):null;",
                    "try{{const r=await _FNS[d.fn](...(d.args||[]));postMessage({{t:\"r\",v:r}});}}",
                    "catch(e){{postMessage({{t:\"x\",m:e?.message??String(e),k:e?.sort??e?.kind,d:e?.more??e?.data,s:!!e?.said}});}}",
                    "finally{{_cf=null;}}}};\n"
                ),
                entries = off_entries.join(",")
            );
            let (wscript, _) = crate::srcmap::strip(&format!("{wrt}{wbats}{wcode}\n{harness}"));
            code = format!("const SOWS={};\n{code}", crate::diag::json_str(&wscript));
        }
        let hides: Vec<String> = door.shapes.iter().map(|(n, p)| format!("{}:{p}", crate::diag::json_str(n))).collect();
        let mut kept: Vec<String> = server_only.difference(&limbo).cloned().collect();
        kept.sort();
        let (table, defs, hides, routes) = (table.join(","), defs.join(","), hides.join(","), routes.join(","));
        // (With usage on, each call answered is told: the table's fns are wrapped, usage.rs.)
        let table = if s.usage.on() { format!("...UGW({{{table}}})") } else { table };
        let paged_tests = testing
            && body
                .items
                .iter()
                .any(|it| matches!(it, Item::Func { name, thread: crate::c3::TEST, .. } if crate::c3::paged(name)));
        let module = if testing {
            // Each test is run in a back end of its own: the whole module is a fn, called once a
            // test (and once more, first, to run them: runtime/server/test.mote).
            // (With a test of the page among them, the listener is there too, begun by the harness
            // for each such test; `TPAGE` says so to `mote test`, which then builds the page.)
            let listens = if paged_tests {
                format!("()=>SRV({{{table}}},{{{defs}}},{{{hides}}},[{routes}])")
            } else {
                "0".to_string()
            };
            let mark = if paged_tests { crate::c3::PAGE_MARK } else { "" };
            format!("// Made by mote test: do not edit.\n{HARDEN}\nasync function MOTE$(T$){{const TESTM=1;{mark}\n{rt}{code}\n{work}return TEST([{}],{{{table}}},{{{defs}}},{{{hides}}},MOTE$,T$,{listens});\n}}\nMOTE$();\n", tests.join(","))
        } else if mover {
            format!(
                "// Made by mote migrate --to postgres: do not edit.\n{HARDEN}\n{rt}MOVE({},{});\n",
                moving.as_deref().unwrap_or("null,null"),
                moving_streams.as_deref().unwrap_or("null")
            )
        } else {
            format!("// Made by mote: do not edit. Run with `bun server/main.js --port 4870`.\n{HARDEN}\n{rt}{code}\nSRV({{{table}}},{{{defs}}},{{{hides}}},[{routes}]);\n{work}")
        };
        let (module, segs) = crate::srcmap::strip(&module);
        // (Read back, as the page's script is: `written_wrong`.)
        if errs.is_empty() {
            let mine = if mover {
                String::new()
            } else {
                format!("{code}\n{work}\n({{{table}}});({{{defs}}});({{{hides}}});[{routes}];")
            };
            errs.extend(written_wrong("the back end", &module, &mine, &carried, true));
        }
        server_segs = segs;
        server = Some((module, names, kept));
    }
    // The desktop local host: `native fn`, `native live fn`, `native off fn`, `native start`, `native stop`.
    // Reuses the full server runtime (`fs`, `proc`, `sql`, `net`, `crypto`, `off fn` workers, `live`, batteries)
    // bound strictly to 127.0.0.1 with per-launch `MOTE_DESKTOP_TOKEN` verification.
    if !native_all.is_empty() {
        let mut d = Gen::new();
        d.shape_tys = shape_tys(&body);
        d.outside = g.outside.clone();
        d.kit = kit;
        d.schema = g.schema.clone();
        d.server_mode = true;
        d.js_rets = js_rets.clone();
        d.js = crate::js::server_loads(&body, matches!(mode, Mode::Dev | Mode::Test));
        d.server_fns = native_fns.clone();
        d.server_off_fns = native_off_fns.clone();
        d.server_only = server_only.clone();
        d.server_needs = server_needs.clone();
        d.async_fns = g.async_fns.clone();
        d.kit_async = g.kit_async.clone();
        d.waits = method_waits.clone();
        d.index_fors = g.index_fors.clone();
        let dfns: Vec<Item> = body
            .items
            .iter()
            .filter(|it| {
                matches!(
                    it,
                    Item::Func { name, thread, .. }
                        if server_needs.contains(name)
                            && (matches!(*thread, 0..=2 | 11 | 12) || is_native_thread(*thread))
                )
            })
            .cloned()
            .collect();
        let shapes: HashSet<String> = body
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Shape { name, .. } => Some(name.clone()),
                Item::Model(m) => Some(m.name.clone()),
                _ => None,
            })
            .collect();
        let mut dcode = String::new();
        if let Some(m) = wasm
            .as_ref()
            .filter(|m| dfns.iter().any(|it| matches!(it, Item::Func { name, .. } if m.roots.contains(name))))
        {
            crate::wasm::set_roots(Some(m));
            dcode.push_str(&m.loader());
            dcode.push_str("WSL();");
        }
        let mut dnamed: HashSet<String> = HashSet::new();
        for it in &dfns {
            if let Item::Func { body, .. } = it {
                crate::ast::walk_stmts(body, &mut |x| {
                    if let Expr::Id(n, _) = x {
                        dnamed.insert(n.clone());
                    }
                });
            }
        }
        for it in &body.items {
            if let Item::Derive { name, expr, .. } = it {
                if dnamed.contains(name) && crate::ast::constant(expr) {
                    d.constant(name, expr, &mut dcode);
                }
            }
        }
        d.items(&dfns, &mut dcode);
        crate::wasm::set_roots(None);
        if server_js.is_none() {
            server_js = Some(d.js.clone());
        }
        let mut dtable = Vec::new();
        let mut dnames = Vec::new();
        let mut dfirst = (1, 1);
        for it in &body.items {
            if let Item::Func { name, params, types, thread: t @ (NATIVE_FN | NATIVE_LIVE | NATIVE_OFF), pos, .. } = it
            {
                dfirst = *pos;
                let ts: Vec<String> =
                    types.iter().map(|t| t.as_ref().map(|t| wire(t, &shapes)).unwrap_or("\"j\"".into())).collect();
                let ps: Vec<String> = params.iter().map(|p| crate::diag::json_str(p)).collect();
                let is_off = *t == NATIVE_OFF;
                let rule = if is_off {
                    d.u("SOFF");
                    ",null,null,null,4"
                } else {
                    ""
                };
                dtable.push(format!(
                    "{}:[${name},[{}],[{}]{rule}]",
                    crate::diag::json_str(name),
                    ts.join(","),
                    ps.join(",")
                ));
                dnames.push(name.clone());
            }
        }
        let mut ddefs: Vec<String> = body
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Shape { name, fields, .. } => {
                    Some(format!("{}:{}", crate::diag::json_str(name), wire(&Ty::Record(fields.clone()), &shapes)))
                }
                _ => None,
            })
            .collect();
        for m in &schema.models {
            ddefs.push(format!("{}:{}", crate::diag::json_str(&m.name), wire(&crate::model::row_type(m), &shapes)));
        }
        d.u("SRV");
        if door.bytes {
            d.u("WB");
        }
        if g.native_live || g.on_events || d.live {
            d.u("LIVE");
        }
        let mut dstarts = Vec::new();
        let mut dstops = Vec::new();
        for it in &body.items {
            if let Item::Func { name, thread: thread @ (NATIVE_START | NATIVE_STOP), pos, .. } = it {
                let file = sources
                    .get((pos.0 / FILE_LINES) as usize)
                    .and_then(|f| f.file_name())
                    .map(|f| format!("{}:", f.to_string_lossy()))
                    .unwrap_or_else(|| "line ".into());
                let word = if *thread == NATIVE_START { "start" } else { "stop" };
                let label = crate::diag::json_str(&format!("native {word} ({file}{})", pos.0 % FILE_LINES));
                if *thread == NATIVE_STOP {
                    dstops.push(format!("[{label},${name}]"));
                } else {
                    dstarts.push(format!("[{label},${name}]"));
                }
            }
        }
        let mut dwork = String::new();
        if !dstarts.is_empty() || !dstops.is_empty() {
            d.u("BG");
            dwork = format!("BG([{}],[],[{}]);\n", dstarts.join(","), dstops.join(","));
        }
        if d.used.contains("RE") {
            d.u("REI");
        }
        let dcarried = d.used.clone();
        let (drt, dmissing) = server_runtime(&dcarried);
        if !dmissing.is_empty() {
            let msg = format!("a `native fn` uses something only a page has (runtime `{}`)", dmissing.join("`, `"));
            d.errs.push(
                Diag::new(dfirst, "H091", &msg)
                    .fix("a `native fn` has sql, fs, net, proc, env and crypto; do the rest in the page"),
            );
        }
        errs.append(&mut d.errs);
        for (name, f, wasm) in [
            ("search", "SE", SEARCH),
            ("syntax", "SY", SYNTAX),
            ("font", "FT", FONT),
            ("zip", "ZP", ZIP),
            ("img", "IM", IMG),
            ("xlsx", "XL", XLSX),
            ("pdf", "PB", PDF),
            ("argon2", "A2", ARGON2),
            ("mlkem", "KEM", MLKEM),
            ("pow", "POW", POW),
            ("html", "HT", HTMLB),
        ] {
            if d.batteries.contains(name) {
                dcode = format!("const {f}W=\"{}\";\n{dcode}", pwa::base64(&crate::flate::deflate(wasm, 9)));
            }
        }
        if d.batteries.contains("grammar") || (d.batteries.contains("syntax") && GRAMMARS.get()) {
            dcode = format!("const GRW=\"{}\";\n{dcode}", pwa::base64(&crate::flate::deflate(GRAMMAR, 9)));
        }
        if d.used.contains("SOFF") && !native_off_fns.is_empty() {
            let mut wg = Gen::new();
            wg.shape_tys = d.shape_tys.clone();
            wg.outside = d.outside.clone();
            wg.kit = kit;
            wg.schema = d.schema.clone();
            wg.server_mode = true;
            wg.js_rets = js_rets.clone();
            wg.js = crate::js::server_loads(&body, matches!(mode, Mode::Dev | Mode::Test));
            wg.server_fns = native_fns.clone();
            wg.server_only = server_only.clone();
            wg.server_needs = server_needs.clone();
            wg.async_fns = g.async_fns.clone();
            wg.kit_async = g.kit_async.clone();
            wg.waits = method_waits.clone();
            wg.index_fors = g.index_fors.clone();
            let mut wcode = String::new();
            let w_fns: Vec<Item> = body
                .items
                .iter()
                .filter(|it| {
                    matches!(
                        it,
                        Item::Func { name, thread, .. }
                            if server_needs.contains(name)
                                && (matches!(*thread, 0..=2 | 11 | 12) || is_native_callable(*thread))
                    )
                })
                .cloned()
                .collect();
            if let Some(m) = wasm
                .as_ref()
                .filter(|m| w_fns.iter().any(|it| matches!(it, Item::Func { name, .. } if m.roots.contains(name))))
            {
                crate::wasm::set_roots(Some(m));
                wcode.push_str(&m.loader());
                wcode.push_str("WSL();\n");
            }
            for it in &body.items {
                if let Item::Derive { name, expr, .. } = it {
                    if crate::ast::constant(expr) {
                        wg.constant(name, expr, &mut wcode);
                    }
                }
            }
            wg.items(&w_fns, &mut wcode);
            crate::wasm::set_roots(None);
            if wg.used.contains("RE") {
                wg.u("REI");
            }
            let mut wparts = wg.used.clone();
            wparts.remove("SOFF");
            wparts.remove("LIVE");
            wparts.remove("SRV");
            let (wrt, _) = server_runtime(&wparts);
            let mut wbats = String::new();
            for (name, f, wasm) in [
                ("search", "SE", SEARCH),
                ("syntax", "SY", SYNTAX),
                ("font", "FT", FONT),
                ("zip", "ZP", ZIP),
                ("img", "IM", IMG),
                ("xlsx", "XL", XLSX),
                ("pdf", "PB", PDF),
                ("argon2", "A2", ARGON2),
                ("mlkem", "KEM", MLKEM),
                ("pow", "POW", POW),
                ("html", "HT", HTMLB),
            ] {
                if wg.batteries.contains(name) {
                    wbats.push_str(&format!("const {f}W=\"{}\";\n", pwa::base64(&crate::flate::deflate(wasm, 9))));
                }
            }
            let mut off_entries: Vec<String> =
                native_off_fns.iter().map(|n| format!("{}:${n}", crate::diag::json_str(n))).collect();
            off_entries.sort();
            let harness = format!(
                concat!(
                    "let _cf=null;\n",
                    "function SOFFP(v){{postMessage({{t:\"p\",v}});}}\n",
                    "function SOFFC(){{return _cf?Atomics.load(_cf,0)!==0:false;}}\n",
                    "function EMIT(n,v){{postMessage({{t:\"e\",n,v}});}}\n",
                    "const _FNS={{{entries}}};\n",
                    "self.onmessage=async(ev)=>{{const d=ev.data;if(!d||d.t==\"c\")return;_cf=d.sab?new Int32Array(d.sab):null;",
                    "try{{const r=await _FNS[d.fn](...(d.args||[]));postMessage({{t:\"r\",v:r}});}}",
                    "catch(e){{postMessage({{t:\"x\",m:e?.message??String(e),k:e?.sort??e?.kind,d:e?.more??e?.data,s:!!e?.said}});}}",
                    "finally{{_cf=null;}}}};\n"
                ),
                entries = off_entries.join(",")
            );
            let (wscript, _) = crate::srcmap::strip(&format!("{wrt}{wbats}{wcode}\n{harness}"));
            dcode = format!("const SOWS={};\n{dcode}", crate::diag::json_str(&wscript));
        }
        let dhides: Vec<String> =
            door.shapes.iter().map(|(n, p)| format!("{}:{p}", crate::diag::json_str(n))).collect();
        let (dtable, ddefs, dhides) = (dtable.join(","), ddefs.join(","), dhides.join(","));
        let dmodule = format!(
            "// Made by mote: desktop local host. Do not edit.\n{HARDEN}\n{drt}{dcode}\nSRV({{{dtable}}},{{{ddefs}}},{{{dhides}}},[]);\n{dwork}"
        );
        let (dmodule, dsegs) = crate::srcmap::strip(&dmodule);
        if errs.is_empty() {
            let dmine = format!("{dcode}\n{dwork}\n({{{dtable}}});({{{ddefs}}});({{{dhides}}});[];");
            errs.extend(written_wrong("the desktop host", &dmodule, &dmine, &dcarried, true));
        }
        desktop_segs = dsegs;
        desktop_host = Some((dmodule, dnames));
    }
    // A plain fn that does what only the back end can, and is the page's because something of the
    // page calls it: the message says what calls it, and what would make it the back end's.
    if errs.iter().any(|d| matches!(d.id, "H092" | "H112" | "H122")) {
        let mut tops: Vec<(Pos, Option<&String>)> = body
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Func { name, pos, pure: true, thread: 0..=2, .. } if !server_only.contains(name) => {
                    Some((*pos, Some(name)))
                }
                Item::Func { pos, .. }
                | Item::State { pos, .. }
                | Item::Derive { pos, .. }
                | Item::Resource { pos, .. }
                | Item::Component { pos, .. }
                | Item::Shape { pos, .. } => Some((*pos, None)),
                Item::Model(m) => Some((m.pos, None)),
                _ => None,
            })
            .collect();
        tops.sort();
        for d in errs.iter_mut().filter(|d| d.file.is_empty() && matches!(d.id, "H092" | "H112" | "H122")) {
            let at = (d.line, d.col);
            let inside = tops.iter().rev().find(|(p, _)| *p <= at && p.0 / FILE_LINES == at.0 / FILE_LINES);
            if let Some((_, Some(name))) = inside {
                if let Some(who) = crate::emit::who_on_page(&body, name) {
                    let was = d.fix.take().map(|f| format!("{f}; ")).unwrap_or_default();
                    d.fix = Some(format!("{was}`{name}` is a plain fn that {who} calls, so it is the page's too: a fn is the back end's when only `server fn`s call it (or nothing does yet). Call it from a `server fn` alone, or make it one"));
                }
            }
        }
    }
    // A position's line says which source it is in (`Parser::in_file`).
    for d in errs.iter_mut().chain(notes.iter_mut()).chain(warnings.iter_mut()).filter(|d| d.file.is_empty()) {
        let file = (d.line / FILE_LINES) as usize;
        // (As far as the part that starts there goes, by the tree.)
        if let Some(end) = crate::tree::end_of(&body.tree, (d.line, d.col)).filter(|_| d.end == (0, 0)) {
            d.end = (end.0 % FILE_LINES, end.1);
        } else if d.end != (0, 0) {
            // (Its own end, said where it was made: a place inside a pattern, types/re.rs.)
            d.end.0 %= FILE_LINES;
        }
        d.line %= FILE_LINES;
        d.file = sources.get(file).map(|p| p.display().to_string()).unwrap_or_else(|| shown.to_string());
    }
    if !errs.is_empty() {
        errs.sort();
        errs.dedup();
        // (A name declared twice is said once, by the line that names both places.)
        let full: Vec<(String, u32, u32)> = errs
            .iter()
            .filter(|d| d.id == "H022" && d.fix.is_some())
            .map(|d| (d.file.clone(), d.line, d.col))
            .collect();
        errs.retain(|d| d.id != "H022" || d.fix.is_some() || !full.contains(&(d.file.clone(), d.line, d.col)));
        // (Nor is a second `let` in a block also told that it reads itself.)
        let again: Vec<(String, u32, u32)> = errs
            .iter()
            .filter(|d| d.id == "H022" && d.msg.ends_with("twice in this block"))
            .map(|d| (d.file.clone(), d.line, d.col))
            .collect();
        errs.retain(|d| {
            !(d.id == "H022" && d.msg.starts_with("this `let ") && again.contains(&(d.file.clone(), d.line, d.col)))
        });
        // (Nor is a call of such a name told how many arguments "it" takes.)
        errs.retain(|d| d.id != "H064" || !declared_twice.iter().any(|n| d.msg.starts_with(&format!("`{n}` takes "))));
        return Err(errs);
    }

    // (The runtime's `toast` reads where its notes stand off the root element.)
    let toast_centre = toasts.as_deref().is_some_and(|t| !t.contains("left") && !t.contains("right"));
    let mut placed = toasts.map(|t| format!(" data-toasts=\"{t}\"")).unwrap_or_default();
    if g.paths {
        placed.push_str(" data-routes=paths");
    }
    let mut o = match &scheme {
        Some(s) => format!("<!doctype html><html lang={lang} data-scheme={s}{placed}><meta charset=utf-8>"),
        None => format!("<!doctype html><html lang={lang}{placed}><meta charset=utf-8>"),
    };
    // A page that takes what its address has after `#` (`route.takeFragment()`): the first script
    // of the page takes it out of the address and the history, before any other script runs and
    // before the page asks for anything more; and again whenever one arrives while the page is
    // open (an address pasted over this one). Part `RTT` (runtime/page/routes.mote) hands it over.
    // (A page opened from a file has its routes after `#`: nothing is taken there.)
    if g.used.contains("RTT") {
        o.push_str(TAKE_FRAGMENT);
    }
    // A scheme chosen with `scheme(…)` on an earlier visit, before anything is drawn.
    if g.used.contains("SC") && g.css.schemed {
        o.push_str("<script>try{const s=localStorage.getItem(\"mote:scheme\");s&&(document.documentElement.dataset.scheme=s)}catch{}</script>");
    }
    // (Where routes are paths, every file the page names is found from its root, at any depth.)
    if g.paths {
        o.push_str(&format!("<base href=\"{}\">", base.as_deref().unwrap_or("/")));
    }
    let cover = if edges { ",viewport-fit=cover" } else { "" };
    o.push_str(&format!("<meta name=viewport content=\"width=device-width,initial-scale=1{cover}\">"));
    // (The page's start waits for `re`'s engine: it is asked for as the page arrives, not after.)
    for (waits, name) in [(re_waits, "re"), (cs_waits, "charsets")] {
        if waits {
            let at = batteries().iter().find(|b| b.name == name).map(|b| b.path.as_str()).unwrap_or("");
            // (Written as the back end writes the ones a page drawn ahead used, which looks for this one: ahead.mote.)
            o.push_str(&format!("<link rel=preload as=fetch crossorigin href=\"{at}\">"));
        }
    }
    // Another site's scripts, by their exact addresses (`extern script`, js.rs).
    o.push_str(&scripts);
    if let Some(t) = &theme {
        o.push_str(&format!("<meta name=theme-color content=\"{t}\">"));
    }
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut icons = Vec::new();
    if mode == Mode::Pwa {
        // The app's own icon, if a file sits beside the entry; else one is made.
        let own = |name: &str| dir.and_then(|d| std::fs::read(d.join(name)).ok());
        let accent = theme.clone().unwrap_or_else(|| "#0a6cff".into());
        if let Some(bytes) = own("icon.svg") {
            icons.push(pwa::Icon { src: "icon.svg".into(), sizes: "any".into(), mime: "image/svg+xml" });
            files.push(("icon.svg".into(), bytes));
            // (An icon.png beside it as well is the picture for what takes no SVG: a phone's home screen.)
            if let Some(png) = own("icon.png") {
                let (w, h) = pwa::png_size(&png).unwrap_or((512, 512));
                icons.push(pwa::Icon { src: "icon.png".into(), sizes: format!("{w}x{h}"), mime: "image/png" });
                files.push(("icon.png".into(), png));
            }
        } else if let Some(bytes) = own("icon.png") {
            let (w, h) = pwa::png_size(&bytes).unwrap_or((512, 512));
            icons.push(pwa::Icon { src: "icon.png".into(), sizes: format!("{w}x{h}"), mime: "image/png" });
            files.push(("icon.png".into(), bytes));
        } else {
            for size in [192, 512] {
                let name = format!("icon-{size}.png");
                icons.push(pwa::Icon { src: name.clone(), sizes: format!("{size}x{size}"), mime: "image/png" });
                files.push((name, pwa::icon(size, &title, &accent)));
            }
        }
        files.push((
            "manifest.webmanifest".into(),
            pwa::manifest_with(&title, &accent, &icons, &installed).into_bytes(),
        ));
        // The files in `assets/` that the page names.
        files.append(&mut g.assets.files);
        // The batteries the page can use, each a file fetched when it is first needed. (They
        // are in the service worker's list with the rest, so an installed app has them offline.)
        files.extend(carry.written());
        // Everything under `public/` beside the entry ships as it is.
        if let Some(d) = dir {
            public_files(&d.join("public"), "", &mut files);
        }
        // And a shared link's picture that is beside the entry (`share.png`).
        for (name, bytes) in std::mem::take(&mut share.ship) {
            if !files.iter().any(|f| f.0 == name) {
                files.push((name, bytes));
            }
        }
        o.push_str(&format!(
            "<link rel=manifest href=manifest.webmanifest><link rel=icon href={0}><link rel=apple-touch-icon href={1}>",
            icons[0].src,
            icons.iter().find(|i| i.mime == "image/png").unwrap_or(&icons[0]).src
        ));
    }
    // Split route ES module chunks: shipped as hashed files under `assets/r.<slug>.<hash>.js`.
    // Preload the home (`/`) route chunk in `<head>` so first paint starts fetching immediately.
    for (name, chunk_js, is_home) in &route_chunks {
        files.push((name.clone(), chunk_js.as_bytes().to_vec()));
        if *is_home && mode == Mode::Pwa {
            o.push_str(&format!("<link rel=modulepreload href=\"{name}\">"));
        }
    }
    // The `extern js` files a stub was written for: beside the page, and beside the back end (js.rs).
    if mode != Mode::Dev && mode != Mode::Test {
        files.extend(crate::js::ship(&g.js, server_js.as_ref(), mode == Mode::Pwa));
    }
    // (The name under the icon, on a phone's home screen.)
    o.push_str(&format!("<meta name=apple-mobile-web-app-title content=\"{}\">", esc(&title, true)));
    // The title, and what a shared link shows (share.rs): a back end that serves the page writes
    // its whole address in, and a route's own tags at that route's path.
    o.push_str(&share.page(&title));
    o.push_str(&format!("<style>{BASE_CSS}"));
    if g.css.schemed || g.css.has_scheme_rules() {
        o.push_str(":root[data-scheme=dark]{color-scheme:dark}:root[data-scheme=light]{color-scheme:light}");
    }
    // Less motion, where the system asks for it (unless the page says `root motion="full"`) or the
    // page does (`root motion="less"`): what moves arrives at once. Only in a page that has something that moves.
    if g.css.moves() || g.root_motion || g.used.contains("TS") {
        let calm = "animation-duration:.01ms!important;animation-iteration-count:1!important;transition-duration:.01ms!important;scroll-behavior:auto!important";
        o.push_str(&format!(
            "@media(prefers-reduced-motion:reduce){{:root:not([data-motion=full]) *{{{calm}}}}}:root[data-motion=less] *{{{calm}}}"
        ));
    }
    if g.controls {
        o.push_str("button,input,select,textarea{font:inherit}");
        // Checkboxes, radios, sliders and progress bars take the app's colour.
        if let Some(a) = &theme {
            o.push_str(&format!(":root{{accent-color:{a}}}"));
        }
    }
    // (The notes of `toast(…)` are the runtime's own, placed by its styles: in the centre, between margins.)
    if edges && g.used.contains("TS") {
        let sides = if toast_centre {
            ""
        } else {
            ";margin-inline:env(safe-area-inset-left) env(safe-area-inset-right)!important"
        };
        o.push_str(&format!("body>div[popover=manual][role=status]{{margin-block:env(safe-area-inset-top) env(safe-area-inset-bottom)!important{sides}}}"));
    }
    if g.dialogs {
        o.push_str("dialog::backdrop{background:#00000066;backdrop-filter:blur(3px)}");
    }
    o.push_str(&g.css.render());
    o.push_str("</style><body>");
    // What an agent can do here, as data in the page and (for a built app) beside it.
    if !agents_off && !crate::agents::empty(&survey, &agent_notes, &marks) {
        let (json, prose) = crate::agents::describe(&title, &survey, &agent_notes, &marks);
        o.push_str(&format!(
            "<script type=\"application/json\" id=\"mote-agent\">{}</script>",
            json.replace('<', "\\u003c")
        ));
        // The page as an agent or a test meets it (`self.mote`, runtime/page/agent.mote). It is
        // made when something first asks for it (a driver that says `self.MOTE_AGENT` before the
        // page loads has it from the start), so a page nobody drives runs none of it: a built
        // app serves it beside the page, as `mote.js`; a page that is one file carries it.
        let whole: BTreeSet<&'static str> = ["AG"].into_iter().collect();
        let surface = crate::srcmap::strip(&runtime(&whole)).0;
        if mode == Mode::Pwa {
            files.push(("agent.json".into(), json.into_bytes()));
            files.push(("llms.txt".into(), prose.into_bytes()));
            files.push(("mote.js".into(), surface.into_bytes()));
            o.push_str(&AGENT_STUB.replace("LOAD", "import(\"./mote.js\")"));
        } else if dir.is_some() {
            // (A program with a file behind it: text compiled for a unit test has none of it.)
            o.push_str(&AGENT_STUB.replace("LOAD", &format!("(d||(d=1,(()=>{{{surface}}})()),Promise.resolve())")));
        }
    }
    o.push_str(&html);
    // Each source by its number, as a map names it: a path from the entry's folder; the kit is Mote's own.
    let name_of = |f: u32| -> String {
        if kit != 0 && f == kit {
            return "mote:kit".into();
        }
        // (Both as written, `.` and `..` worked out: `./parts/a.mote`, `../core/dim.mote` from a package.)
        fn plain(p: &Path) -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            let whole =
                if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
            for c in whole.components() {
                match c {
                    std::path::Component::CurDir => {}
                    std::path::Component::ParentDir if out.last().is_some_and(|l| l != "..") => {
                        out.pop();
                    }
                    c => out.push(c.as_os_str().to_string_lossy().into_owned()),
                }
            }
            out
        }
        match sources.get(f as usize) {
            Some(p) => {
                let (from, to) = (plain(dir.unwrap_or(Path::new(""))), plain(p));
                let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
                let mut rel: Vec<String> = vec!["..".to_string(); from.len() - same];
                rel.extend(to[same..].iter().cloned());
                rel.join("/")
            }
            None => shown.to_string(),
        }
    };
    let content_of = |f: u32| -> Option<String> {
        if kit != 0 && f == kit {
            return None;
        }
        sources.get(f as usize).and_then(|p| std::fs::read_to_string(p).ok())
    };
    let mut page_map = None;
    // (Where the page's script begins in the page: its map is written once the page's head is whole.)
    let mut module_at = None;
    let parts = |n: &str| part_place(n, false);
    if !js.is_empty() {
        o.push_str("<script type=module>");
        o.push_str(HARDEN);
        module_at = Some(o.len());
        o.push_str(&js);
        // Under `mote dev` the browser's own tools are given the map too, inline: they show `.mote` lines.
        if mode == Mode::Dev {
            let inline = crate::srcmap::write("page.js", &page_segs, (0, 0), &name_of, &parts, Some(&content_of));
            o.push_str(&format!(
                "\n//# sourceMappingURL=data:application/json;base64,{}",
                pwa::base64(inline.as_bytes())
            ));
        }
        o.push_str("</script>");
    }
    // The strict policy (`policy=strict`, policy.rs): made from the page as it now stands, each
    // inline script and style by its hash, and carried by the page itself in a `<meta>` at the
    // top of its head. `policy`: the words of it, and of `Permissions-Policy`, for whatever
    // serves the page to say as headers.
    let mut policy: Option<(String, String)> = None;
    let extra_chunk_scripts: Vec<&str> = route_chunks.iter().map(|(_, js, _)| js.as_str()).collect();
    let mut strict = |o: &mut String, files: &[(String, Vec<u8>)], worker: bool| {
        if !said.strict {
            return 0;
        }
        let needs = crate::policy::Needs {
            own_scripts: files.iter().any(|f| {
                f.0.ends_with(".js")
                    && !f.0.starts_with("server/")
                    && (!f.0.starts_with("assets/") || f.0.starts_with("assets/r."))
            }),
            scripts: body.scripts.iter().map(|s| s.0.clone()).collect(),
            worker,
            base: g.paths,
        };
        let csp = crate::policy::csp_with(o, &extra_chunk_scripts, &said, &needs);
        let meta = crate::policy::meta(&csp);
        policy = Some((csp, crate::policy::permissions_with(o, &extra_chunk_scripts)));
        let at = o.find("<meta charset=utf-8>").map(|i| i + "<meta charset=utf-8>".len()).unwrap_or(0);
        o.insert_str(at, &meta);
        meta.len()
    };
    let mut moved = 0;
    match mode {
        Mode::Dev => o.push_str(RELOAD),
        Mode::Pwa => {
            if let Some(p) = &push_js {
                files.push((crate::sw::FILE.into(), p.clone().into_bytes()));
            }
            if offline {
                o.push_str("<script>navigator.serviceWorker?.register(\"sw.js\")</script>");
            } else {
                o.push_str("<script>navigator.serviceWorker?.getRegistrations?.().then(r=>r.forEach(w=>w.unregister()))</script>");
            }
            moved = strict(&mut o, &files, true);
            let mut parts: Vec<&[u8]> = vec![o.as_bytes()];
            parts.extend(files.iter().map(|f| f.1.as_slice()));
            let build = pwa::hash(&parts);
            // (A shared link's picture is fetched by the site showing the link, never by the page: not kept.)
            let pictures = share.pictures();
            // (Nor is what is beside the back end: never served.)
            let mut names: Vec<String> = files
                .iter()
                .map(|f| f.0.clone())
                .filter(|f| !pictures.contains(f) && !f.starts_with("server/") && f != "mote.js")
                .collect();
            // (A page that says `app.build()` is given the list of the build it came from: kept with it.)
            if g.build_asked {
                names.push(crate::policy::BUILD_FILE.into());
            }
            // A host that only serves files is told the headers in a file of its own (`_headers`).
            if let (Some((csp, permissions)), false) = (&policy, own_back_end) {
                files.push((
                    crate::policy::HEADERS_FILE.into(),
                    crate::policy::headers_file(csp, permissions).into_bytes(),
                ));
            }
            let more = pwa::More {
                handler: push_js.is_some(),
                actions: g.used.contains("NTSO"),
                share: installed.share.is_some(),
                rings: g.rings && g.notes,
            };
            files.push((
                "sw.js".into(),
                if !offline {
                    pwa::service_worker_off(&title).into_bytes()
                } else if said.ask {
                    pwa::service_worker_ask(&title, g.used.contains("NT") || more.handler, &back_paths, &more)
                        .into_bytes()
                } else {
                    pwa::service_worker(&title, &build, &names, g.used.contains("NT") || more.handler, ahead, &more)
                        .into_bytes()
                },
            ));
            // (A static host that answers an address it has no file for with `404.html` shows the
            // page there, and the page reads its route from the path: GitHub Pages, and most others.)
            if g.paths {
                files.push(("404.html".into(), o.clone().into_bytes()));
            }
        }
        Mode::Single => moved = strict(&mut o, &files, false),
        Mode::Test => {}
    }
    let server_map = server
        .as_ref()
        .map(|_| crate::srcmap::write("main.js", &server_segs, (0, 0), &name_of, &|n: &str| part_place(n, true), None));
    let desktop_map = desktop_host.as_ref().map(|_| {
        crate::srcmap::write("host.js", &desktop_segs, (0, 0), &name_of, &|n: &str| part_place(n, true), None)
    });
    if let Some(at) = module_at {
        let shift = crate::srcmap::place(&o, at + moved);
        page_map = Some(crate::srcmap::write("index.html", &page_segs, shift, &name_of, &parts, None));
    }
    notes.sort();
    notes.dedup();
    let models = (!schema.models.is_empty() || lock_path.is_some()).then(|| Models {
        lock: lock_path.filter(|_| lock_was.as_deref() != Some(lock.text().as_str())).map(|p| (p, lock.text())),
        pending,
        version: lock.version,
        table: crate::model::table(&schema),
        schema: schema.clone(),
    });
    // The back end, described (`server/api.json`). What names the build: the page and the back end, hashed.
    let build = server.as_ref().map(|(code, _, _)| pwa::hash(&[o.as_bytes(), code.as_bytes()]));
    let api =
        build.as_ref().map(|build| crate::api::describe(&body, &schema, &door, kit, &sources, &server_needs, build));
    let env = crate::ops::env_keys(&body, &sources);
    let secrets = crate::ops::secret_keys(&body, &sources);
    let program = server.is_some().then(|| crate::access::Program {
        body,
        kit,
        needs: server_needs,
        only: server_only,
        parts: doors,
    });
    // A back end that says `app.info()` is told the build's name (the one `api.json` has: the page
    // and the back end as they were before this, hashed), and one that says `app.access()` is given
    // what `mote check --access --json` prints for the program.
    if let (Some((code, _, _)), Some(build)) = (server.as_mut(), &build) {
        if code.contains(BUILD_MARK) {
            *code = code.replace(BUILD_MARK, build);
        }
        if code.contains(POLICY_MARK) {
            let (csp, permissions) = policy.clone().unwrap_or_default();
            let given =
                format!("{{csp:{},permissions:{}}}", crate::diag::json_str(&csp), crate::diag::json_str(&permissions));
            *code = code.replace(POLICY_MARK, &given);
        }
        if code.contains(ACCESS_MARK) {
            let report = program
                .as_ref()
                // (Named by its file alone: the folder it was built in, and how the command line said
                // it, are not the program's, and a build is the same bytes wherever it is made.)
                .map(|p| {
                    let entry = Path::new(shown).file_name().map(|n| n.to_string_lossy().into_owned());
                    crate::access::survey(p, &schema, &sources, entry.as_deref().unwrap_or(shown)).json(None)
                })
                .unwrap_or_else(|| "null".into());
            // (Line by line without what it is indented by: a string of JSON holds no line end of its own.)
            let report: String = report.lines().map(str::trim_start).collect();
            *code = code.replace(ACCESS_MARK, &report);
        }
    }
    Ok(Output {
        title,
        html: o,
        js: js.len(),
        sources,
        js_files,
        files,
        notes,
        warnings,
        edge,
        drawn: if ahead && !own_back_end && mode == Mode::Pwa {
            let mut paths = vec!["/".to_string()];
            for r in survey.route_paths() {
                if r.starts_with('/') && r != "/" && !r.contains(':') && !r.contains('*') && !paths.contains(r) {
                    paths.push(r.clone());
                }
            }
            paths
        } else {
            Vec::new()
        },
        placed: fn_places,
        server,
        models,
        api,
        env,
        program,
        secrets,
        page_map,
        server_map,
        desktop_host,
        desktop_map,
    })
}

/// A language tag as `<html lang>` takes it (BCP 47, in its common shape): a language of two
/// or three letters, then parts of letters and digits after `-` (`pt-BR`, `zh-Hant-TW`, `de-CH-1996`).
fn language_tag(s: &str) -> bool {
    let mut parts = s.split('-');
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|p| (1..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// The comments that say what a shape, each of its fields, and a fn are for, as `schema`
/// writes them into a schema's `description`s (types/schema.rs): "shape:Recipe", "Recipe.steps",
/// "fn:weatherIn". A field's are the comment lines right above it, inside the shape.
fn schema_docs(body: &Body, sources: &[PathBuf]) -> HashMap<String, String> {
    let mut texts = HashMap::new();
    let mut out = HashMap::new();
    for it in &body.items {
        match it {
            Item::Shape { name, fields, pos } => {
                if let Some(d) = crate::api::doc(sources, &mut texts, *pos) {
                    out.insert(format!("shape:{name}"), d);
                }
                let file = (pos.0 / crate::parse::FILE_LINES) as usize;
                let line = (pos.0 % crate::parse::FILE_LINES) as usize;
                let Some(text) = sources.get(file).and_then(|p| std::fs::read_to_string(p).ok()) else { continue };
                let lines: Vec<&str> = text.lines().collect();
                let mut said: Vec<&str> = Vec::new();
                for l in lines.iter().skip(line) {
                    let t = l.trim();
                    if !l.starts_with(' ') && !l.starts_with('\t') && !t.is_empty() {
                        break;
                    }
                    if let Some(words) = t.strip_prefix("//") {
                        said.push(words.trim());
                        continue;
                    }
                    if let Some((k, _)) = t.split_once(':') {
                        let all = said.join(" ").trim().to_string();
                        if fields.iter().any(|f| f.0 == k.trim()) && !all.is_empty() && !all.starts_with('(') {
                            out.insert(format!("{name}.{}", k.trim()), all);
                        }
                    }
                    said.clear();
                }
            }
            Item::Func { name, pos, .. } => {
                if let Some(d) = crate::api::doc(sources, &mut texts, *pos) {
                    out.insert(format!("fn:{name}"), d);
                }
            }
            _ => {}
        }
    }
    out
}
