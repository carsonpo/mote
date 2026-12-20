//! The type checker: static, structural, inferred.
//!
//! Annotations are required only where nothing can be inferred: `shape`
//! fields, parameters, and empty or `none` initialisers. A value whose type is
//! not known (a JavaScript global's result, `json`) is `Unknown`, which fits
//! anything; the checker reports only what it can prove is wrong.
//!
//! There are no union types. `T?` is the one sum, and it narrows through
//! `if x`, `x != none`, `x == none` followed by a `return`, `&&`, `||`, `?:`.

use crate::ast::*;
use crate::diag::Diag;
use crate::tables;
use std::collections::HashMap;

mod c3;
mod e3;
mod files;
pub mod keys;
mod outside;
mod pdf;
mod picks;
mod re;
mod schema;
mod sheets;
mod sockets;
pub use e3::GENERIC;
pub use outside::file_body;
mod stream;
pub use pdf::{CALLS as PDF_CALLS, PARTS as PDF_PARTS};
mod usage;
mod words;

#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    Unknown,
    Num,
    Str,
    Bool,
    None,
    /// A `Uint8Array`.
    Bytes,
    /// A fixed-type numeric list (`f64[]`, `i32[]`, `f32[]`, `u32[]`).
    TypedArray(TypedKind),
    Array(Box<Type>),
    Rec(Vec<(String, Type)>),
    /// A `shape` by name; its fields are looked up, so shapes may be recursive.
    Shape(String),
    Opt(Box<Type>),
    Fn(Vec<Type>, Box<Type>),
    /// `T!`: a `T`, or a failure. It must meet an `else` or a `?` at once.
    Fail(Box<Type>),
}
use Type as Y;

#[derive(Clone)]
struct Var {
    declared: Type,
    /// The declared type, or what a test has narrowed it to here.
    now: Type,
}

type Narrow = Vec<(String, Type)>;

thread_local! {
    /// For an editor (`lsp.rs`): when there, the type of each name where it is read, by its
    /// place, and of each `let`, state and fn where it is declared, by its line and name.
    pub static SEEN: std::cell::RefCell<Option<Seen>> = const { std::cell::RefCell::new(None) };
}

#[derive(Default)]
pub struct Seen {
    pub read: HashMap<Pos, String>,
    pub declared: HashMap<(u32, String), String>,
}

pub struct Checker {
    /// The program as written, part by part (`Body::tree`): where a literal is, for a
    /// diagnostic about a place inside it (a pattern's, types/re.rs).
    tree: std::rc::Rc<Vec<Span>>,
    errs: Vec<Diag>,
    scopes: Vec<HashMap<String, Var>>,
    /// Which source holds the built-in components (0: none is used).
    kit: u32,
    shapes: HashMap<String, Vec<(String, Type)>>,
    comps: HashMap<String, (Vec<String>, Vec<Type>)>,
    /// Each component's first element (what is not a prop goes on it), and
    /// where it gives a prop to an element as an event's handler: (prop,
    /// element, event). The elements are kept without their children.
    shells: HashMap<String, (Option<El>, Vec<(String, El, String)>)>,
    /// A function's return type, by where it is declared; kept between the
    /// two passes so a call can precede the declaration.
    rets: HashMap<Pos, Type>,
    /// The functions being checked: the declared return type and the types
    /// returned so far.
    /// The third field: a `?` in the body passes a failure out.
    fns: Vec<(Option<Type>, Vec<Type>, bool)>,
    pos: Pos,
    /// The program's models, and each one's fields as a row really holds them.
    schema: std::rc::Rc<crate::model::Schema>,
    mtypes: HashMap<String, Vec<(String, Type)>>,
    /// The fns only the back end has; and whether what is being checked runs there.
    back: std::rc::Rc<std::collections::HashSet<String>>,
    /// The plain fns nothing reaches yet: neither the page's nor the back end's. Each is checked
    /// as the page's, and if that finds fault, as the back end's: what is right on one side is right.
    limbo: std::rc::Rc<std::collections::HashSet<String>>,
    server: bool,
    /// Whether a `server fn` takes bytes (see `Door::bytes`).
    crossing: bool,
    /// See `Door::ids`.
    ids: std::rc::Rc<std::cell::RefCell<std::collections::HashSet<Pos>>>,
    /// The states that hold nothing which can be written into where it stands (`Door::plain`).
    plain: std::rc::Rc<std::cell::RefCell<std::collections::HashSet<Pos>>>,
    /// See `Door::outside`.
    outside: std::rc::Rc<std::cell::RefCell<HashMap<Pos, String>>>,
    /// See `Door::index_fors`.
    index_fors: std::rc::Rc<std::cell::RefCell<std::collections::HashSet<Pos>>>,
    /// How many `component`s enclose what is being checked.
    depth: u32,
    /// The calls of a handle's method that wait (`repo.text(p)`, `run.line()`), by
    /// `call_key` of what stands before the dot: the emitter writes them awaited.
    waits: std::rc::Rc<std::cell::RefCell<Waits>>,
    /// The statement being checked is the one statement of a one-line `if … else …`: a call
    /// there that can fail was likely meant to have that `else` for its own.
    inline_else: bool,
    /// The call being checked is a `live` value's own read: only there may a `find` say `window`.
    live_top: bool,
    /// The names `else err => …` gave a failure, where one is being read: `err.kind` is a field of it.
    fail_vars: Vec<String>,
    /// The names each open block of statements has declared itself (a fn's parameters are its
    /// body's): a second `let` of one is refused, since the JavaScript written would not load.
    lets: Vec<Vec<String>>,
    /// `job fn`s, and the lines of a `test` (`types/c3.rs`).
    c3: c3::Facts,
    /// Which package each source file is of (`Body::packages`), and where each fn of the
    /// program is declared: see `outside`.
    homes: std::rc::Rc<(Vec<u32>, HashMap<String, Pos>)>,
    /// For `schema(X)` (types/schema.rs): the comments that describe shapes, their fields and
    /// fns (`build.rs`, `schema_docs`); and each fn's parameters' names.
    docs: std::rc::Rc<HashMap<String, String>>,
    /// Each fn's parameters, and whether each is of a fn's type (which a JSON Schema leaves out).
    fparams: std::rc::Rc<HashMap<String, Vec<(String, bool)>>>,
}

/// What the checker tells the back end's door about each `server fn`.
#[derive(Default, Clone, Debug)]
pub struct Door {
    /// Where a model's hidden fields stand in what a `server fn` returns, by the fn's
    /// name: the plan `SHW` of the runtime follows to leave them out (`hide_plan`).
    pub hides: std::collections::BTreeMap<String, String>,
    /// The same for each shape those plans name.
    pub shapes: std::collections::BTreeMap<String, String>,
    /// Whether any call the page makes can carry bytes, either way (a `server fn`'s
    /// parameter or answer, a model's field): then both sides have part `WB`.
    pub bytes: bool,
    /// The same of the calls it makes to other back ends (`extern server fn`).
    pub peer_bytes: bool,
    /// Where an `el.…` call is given an id (a text) and not an element: the emitter looks it up there.
    pub ids: std::collections::HashSet<Pos>,
    /// The states, by where each is declared, whose type holds nothing that can be written into
    /// where it stands (a number, a text, a bool, or one of those or none): a write into a value
    /// that was handed in cannot be a write into one of these, so they are not told of it.
    pub plain: std::collections::HashSet<Pos>,
    /// What `check(value, Shape)` and `schema(Shape)` are written with, by where the name of the
    /// fn stands: the shape described (types/outside.rs).
    pub outside: HashMap<Pos, String>,
    /// Each `server fn` and `extern server fn` as `api.json` describes it, by name: the
    /// type of each parameter and of what it returns (`api_type`).
    pub api: std::collections::BTreeMap<String, (Vec<String>, String)>,
    /// Each shape, and each model's row, the same way; and what each event a page hears carries.
    pub api_shapes: std::collections::BTreeMap<String, String>,
    pub api_events: std::collections::BTreeMap<String, String>,
    /// `for x in xs` loops whose iterable is a known array, typed array, or bytes: emitted as
    /// indexed `for` loops instead of `for..of`.
    pub index_fors: std::collections::HashSet<Pos>,
}

/// A type as `api.json` writes it (docs/back-end.md, "Describing the back end"): "string",
/// "number", "bool", "bytes", "none", "json" (anything), {"list": T}, {"optional": T},
/// {"record": {field: T}} with the fields in the order written, {"shape": "Name"}.
pub fn api_type(t: &Type) -> String {
    match t {
        Y::Num => "\"number\"".into(),
        Y::Str => "\"string\"".into(),
        Y::Bool => "\"bool\"".into(),
        Y::None => "\"none\"".into(),
        Y::Bytes => "\"bytes\"".into(),
        Y::TypedArray(_) => "{\"list\":\"number\"}".into(),
        Y::Unknown | Y::Fn(..) => "\"json\"".into(),
        Y::Array(t) => format!("{{\"list\":{}}}", api_type(t)),
        Y::Opt(t) => format!("{{\"optional\":{}}}", api_type(t)),
        Y::Fail(t) => api_type(t),
        Y::Shape(n) => format!("{{\"shape\":{}}}", crate::diag::json_str(n)),
        Y::Rec(fs) => {
            let all: Vec<String> =
                fs.iter().map(|(k, t)| format!("{}:{}", crate::diag::json_str(k), api_type(t))).collect();
            format!("{{\"record\":{{{}}}}}", all.join(","))
        }
    }
}

/// See `call_key`.
pub type Waits = std::collections::HashSet<(Pos, u32)>;

/// What names a method call for the emitter, which has no types: where the chain it
/// ends begins, and how many links (`.`, `[…]`, `(…)`, `?`) stand between. None for a
/// receiver that is not a chain from a name.
pub fn call_key(recv: &Expr) -> Option<(Pos, u32)> {
    match recv {
        Expr::Id(_, p) => Some((*p, 0)),
        Expr::Member(o, _, _) | Expr::Index(o, _) | Expr::Call(o, _) | Expr::Try(o) => {
            call_key(o).map(|(p, n)| (p, n + 1))
        }
        _ => None,
    }
}

const BOOL_ATTRS: &[&str] = &[
    "disabled",
    "checked",
    "hidden",
    "readonly",
    "required",
    "open",
    "selected",
    "autofocus",
    "multiple",
    "inert",
    "controls",
    "autoplay",
    "loop",
    "muted",
    "allowfullscreen",
];

pub fn check(
    body: &Body,
    kit: u32,
    schema: &crate::model::Schema,
    back: &std::collections::HashSet<String>,
    limbo: &std::collections::HashSet<String>,
    docs: &HashMap<String, String>,
) -> (Vec<Diag>, Waits, Door) {
    let mut c = Checker {
        docs: std::rc::Rc::new(docs.clone()),
        fparams: std::rc::Rc::new(
            body.items
                .iter()
                .filter_map(|it| match it {
                    Item::Func { name, params, types, .. } => Some((
                        name.clone(),
                        params
                            .iter()
                            .enumerate()
                            .map(|(i, p)| (p.clone(), matches!(types.get(i), Some(Some(Ty::Unknown)))))
                            .collect(),
                    )),
                    _ => None,
                })
                .collect(),
        ),
        tree: std::rc::Rc::new(body.tree.clone()),
        waits: Default::default(),
        schema: std::rc::Rc::new(schema.clone()),
        mtypes: HashMap::new(),
        back: std::rc::Rc::new(back.clone()),
        limbo: std::rc::Rc::new(limbo.clone()),
        server: false,
        crossing: false,
        ids: Default::default(),
        plain: Default::default(),
        outside: Default::default(),
        index_fors: Default::default(),
        depth: 0,
        kit,
        errs: Vec::new(),
        scopes: vec![HashMap::new()],
        shapes: HashMap::new(),
        comps: HashMap::new(),
        shells: HashMap::new(),
        rets: HashMap::new(),
        fns: Vec::new(),
        pos: (1, 1),
        inline_else: false,
        live_top: false,
        fail_vars: Vec::new(),
        lets: Vec::new(),
        c3: Default::default(),
        homes: std::rc::Rc::new((
            body.packages.clone(),
            body.items
                .iter()
                .filter_map(|it| match it {
                    // (A fn a package wants is the taker's, wherever its default is written.)
                    // (Marked by a place no source has: see `outside`.)
                    Item::Func { name, .. } if body.wanted.contains(name) => Some((name.clone(), (0, 0))),
                    Item::Func { name, pos, .. } => Some((name.clone(), *pos)),
                    _ => None,
                })
                .collect(),
        )),
    };
    c.c3.jobs = std::rc::Rc::new(crate::c3::jobs(body));
    // Passes that learn every function's return type, until none changes
    // (a function may call one declared after it); then the pass that reports.
    for _ in 0..6 {
        let before = c.rets.clone();
        c.scopes = vec![HashMap::new()];
        c.body(body);
        if c.rets == before {
            break;
        }
    }
    c.errs.clear();
    c.scopes = vec![HashMap::new()];
    c.body(body);
    let waits = c.waits.borrow().clone();
    let mut door = Door::default();
    for it in &body.items {
        if let Item::Func {
            name,
            thread: thread @ (3 | 4 | 10 | SERVER_OFF | NATIVE_FN | NATIVE_LIVE | NATIVE_OFF),
            types,
            pos,
            ..
        } = it
        {
            let t = c.rets.get(pos).cloned().unwrap_or(Y::Unknown);
            // (What another back end answers is not this one's to hide anything in.)
            if *thread != 10 {
                if let Some(plan) = c.hide_plan(&t, &mut door.shapes) {
                    door.hides.insert(name.clone(), plan);
                }
            }
            let mut quiet = Checker { errs: Vec::new(), ..c.shallow() };
            let pt: Vec<Type> =
                types.iter().map(|t| t.as_ref().map(|t| quiet.resolve(t)).unwrap_or(Y::Unknown)).collect();
            // (Bytes to or from another back end are the back end's alone to pack: the page carries nothing for them.)
            if *thread == 10 {
                door.peer_bytes |= c.holds_bytes(&t, &mut Vec::new());
                door.peer_bytes |= pt.iter().any(|t| c.holds_bytes(t, &mut Vec::new()));
            } else {
                door.bytes |= c.holds_bytes(&t, &mut Vec::new());
            }
            let ps: Vec<String> = pt.iter().map(api_type).collect();
            door.api.insert(name.clone(), (ps, api_type(&t)));
        }
        // (The shapes and what the events carry, for the same description.)
        let mut quiet = Checker { errs: Vec::new(), ..c.shallow() };
        match it {
            Item::Shape { name, fields, .. } => {
                let t = quiet.resolve(&Ty::Record(fields.clone()));
                door.api_shapes.insert(name.clone(), api_type(&t));
            }
            Item::Func { name, types, .. } if name.starts_with("on$") && name.matches('$').count() == 1 => {
                let t = types.first().and_then(|t| t.as_ref()).map(|t| quiet.resolve(t)).unwrap_or(Y::Unknown);
                door.api_events.insert(name[3..].to_string(), api_type(&t));
            }
            _ => {}
        }
    }
    for m in schema.models.iter().filter(|m| !m.local) {
        let mut quiet = Checker { errs: Vec::new(), ..c.shallow() };
        let t = quiet.resolve(&crate::model::row_type(m));
        door.api_shapes.insert(m.name.clone(), api_type(&t));
    }
    door.bytes |= c.crossing;
    door.ids = c.ids.borrow().clone();
    door.plain = c.plain.borrow().clone();
    door.outside = c.outside.borrow().clone();
    door.index_fors = c.index_fors.borrow().clone();
    door.bytes |= schema.models.iter().any(|m| !m.local && m.fields.iter().any(|f| f.kind == 'y'));
    (c.errs, waits, door)
}

/// A folder of the machine the back end runs on (`fs.folder`): its whole path, and
/// (the field no program can write) that it is one.
fn folder() -> Type {
    Y::Rec(vec![("path".into(), Y::Str), ("$folder".into(), Y::Num)])
}

/// A program the back end started (`proc.start`).
fn child() -> Type {
    Y::Rec(vec![("pid".into(), Y::Num), ("$child".into(), Y::Num)])
}

/// An answer whose body is still arriving (`net.stream`).
fn stream() -> Type {
    Y::Rec(vec![
        ("status".into(), Y::Num),
        ("ok".into(), Y::Bool),
        ("url".into(), Y::Str),
        ("headers".into(), Y::Unknown),
        ("$stream".into(), Y::Num),
    ])
}

/// A model's `file` field: what is kept of a file, and (in a row that was read) where it is served.
fn kept_file() -> Type {
    Y::Rec(vec![
        ("id".into(), Y::Str),
        ("name".into(), Y::Str),
        ("type".into(), Y::Str),
        ("size".into(), Y::Num),
        ("url".into(), Y::Str),
    ])
}

/// What a `server route` is given: the call as it arrived. `params` are the `:name`
/// parts of its path (None: a request some fn takes, whose route is not known there).
fn request(params: Option<&[String]>) -> Type {
    let params = match params {
        Some(ps) => Y::Rec(ps.iter().map(|p| (p.clone(), Y::Str)).collect()),
        None => Y::Unknown,
    };
    Y::Rec(vec![
        ("method".into(), Y::Str),
        ("path".into(), Y::Str),
        ("url".into(), Y::Str),
        ("params".into(), params),
        ("lastEventId".into(), Y::Str),
        ("$request".into(), Y::Num),
    ])
}

/// What `req.form()` gives: the text fields (`json`: a name sent twice is a list), and the files.
fn form_sent() -> Type {
    Y::Rec(vec![
        ("fields".into(), Y::Unknown),
        (
            "files".into(),
            Y::Array(Box::new(Y::Rec(vec![
                ("field".into(), Y::Str),
                ("name".into(), Y::Str),
                ("type".into(), Y::Str),
                ("data".into(), Y::Bytes),
            ]))),
        ),
    ])
}

/// What a `server route` returns: every part may be left out.
fn response() -> Type {
    let maybe = |t: Type| Y::Opt(Box::new(t));
    Y::Rec(vec![
        ("status".into(), maybe(Y::Num)),
        ("headers".into(), maybe(Y::Unknown)),
        ("text".into(), maybe(Y::Str)),
        ("json".into(), maybe(Y::Unknown)),
        ("bytes".into(), maybe(Y::Bytes)),
        ("stream".into(), maybe(stream())),
        ("file".into(), maybe(Y::Str)),
        ("folder".into(), maybe(folder())),
    ])
}

/// Someone in a call (one of `call.peers`, or `call.me`): who they are, what they
/// have on, how loud they are and how the connection to them stands.
fn peer() -> Type {
    Y::Rec(vec![
        ("id".into(), Y::Str),
        ("user".into(), opt(Y::Str)),
        ("name".into(), Y::Str),
        ("me".into(), Y::Bool),
        ("audio".into(), Y::Bool),
        ("video".into(), Y::Bool),
        ("screen".into(), Y::Bool),
        ("level".into(), Y::Num),
        ("speaking".into(), Y::Bool),
        ("state".into(), Y::Str),
        // Whether it proved it holds the call's `verify` key; why it was refused; the
        // fingerprints of the connection to it (this page's, and theirs).
        ("verified".into(), Y::Bool),
        ("error".into(), opt(Y::Str)),
        ("fingerprints".into(), Y::Rec(vec![("local".into(), Y::Str), ("remote".into(), Y::Str)])),
        ("$peer".into(), Y::Num),
    ])
}

/// A call this page is in (`rtc.join`).
fn call() -> Type {
    Y::Rec(vec![
        ("room".into(), Y::Str),
        ("peers".into(), Y::Array(Box::new(peer()))),
        ("me".into(), peer()),
        ("state".into(), Y::Str),
        ("error".into(), opt(Y::Str)),
        // Where each ring this call made stands (`call.ring`).
        (
            "rings".into(),
            Y::Array(Box::new(Y::Rec(vec![("user".into(), Y::Str), ("state".into(), Y::Str), ("at".into(), Y::Num)]))),
        ),
        ("$call".into(), Y::Num),
    ])
}

fn call_options() -> Type {
    Y::Rec(vec![
        ("audio".into(), opt(Y::Bool)),
        ("video".into(), opt(Y::Bool)),
        ("name".into(), opt(Y::Str)),
        ("levels".into(), opt(Y::Bool)),
        ("mic".into(), opt(Y::Str)),
        ("camera".into(), opt(Y::Str)),
        ("speaker".into(), opt(Y::Str)),
        ("verify".into(), opt(Y::Bytes)),
        ("relay".into(), opt(Y::Bool)),
    ])
}

/// What a peer sent with `call.send`, as `on rtc.message` is handed it.
/// A failure, whole: what `err.kind`, `failure(save)?.kind` and `on failure(f)` read.
fn failure_whole() -> Type {
    Y::Rec(vec![
        ("words".into(), Y::Str),
        ("kind".into(), Y::Str),
        ("id".into(), Y::Str),
        ("data".into(), Y::Unknown),
        ("where".into(), Y::Str),
        // Where a fault of the page's own code was written (`app.mote:12`), when that is known.
        ("at".into(), opt(Y::Str)),
    ])
}

/// The fields of a failure: `FAILURE_HAS` says them in a message.
const FAILURE_FIELDS: &[&str] = &["words", "kind", "id", "data", "where", "at"];
const FAILURE_HAS: &str = "a failure has words, kind, id, data, where and at; written into text it is its words; and, under `else err =>`, `err.log`: what `fail` said for the log";

/// What `server on failure(f)` is handed: a fault of the back end's.
fn server_fault() -> Type {
    Y::Rec(vec![
        ("where".into(), Y::Str),
        ("words".into(), Y::Str),
        ("stack".into(), Y::Str),
        // Where the program's first frame of it was written (`app.mote:12`), when the build's map says.
        ("at".into(), opt(Y::Str)),
        ("kind".into(), Y::Str),
        ("call".into(), opt(Y::Str)),
        ("user".into(), opt(Y::Str)),
        ("id".into(), Y::Str),
    ])
}

fn call_message() -> Type {
    Y::Rec(vec![("room".into(), Y::Str), ("from".into(), Y::Str), ("data".into(), Y::Unknown)])
}

/// A ring answered from its notification, as `on rtc.answer` is handed it.
fn ring_answered() -> Type {
    Y::Rec(vec![("id".into(), Y::Str), ("room".into(), Y::Str), ("from".into(), Y::Str), ("name".into(), Y::Str)])
}

const CALL_HAS: &str = "a call has room, peers, me, state, error, mute, camera, share, use, send, stats, leave";

/// A microphone being recorded (`mic.record`): how loud it is now, how long it has run, how it stands.
fn recording() -> Type {
    Y::Rec(vec![
        ("level".into(), Y::Num),
        ("time".into(), Y::Num),
        ("state".into(), Y::Str),
        ("$recording".into(), Y::Num),
    ])
}

/// What a recording's `stop()` gives: the sound, its kind, its seconds, and how loud each twentieth of a second was.
fn recorded() -> Type {
    Y::Rec(vec![
        ("bytes".into(), Y::Bytes),
        ("type".into(), Y::Str),
        ("length".into(), Y::Num),
        ("peaks".into(), Y::Array(Box::new(Y::Num))),
    ])
}

/// A microphone listened to and not kept (`mic.meter`).
fn meter() -> Type {
    Y::Rec(vec![("level".into(), Y::Num), ("$meter".into(), Y::Num)])
}

/// A file on its way to the back end (`files.sending()`, given to `files.upload` as `{into}`).
fn sending() -> Type {
    Y::Rec(vec![("sent".into(), Y::Num), ("state".into(), Y::Str), ("$sending".into(), Y::Num)])
}

const SENDING_HAS: &str = "a sending has sent, state, cancel()";
/// The tones `sound.play` makes itself (runtime/page/media.mote, `tones`).
const SOUNDS: &[&str] = &["ping", "pop", "ring", "error", "join", "leave"];
const SOUND_HAS: &str = "sound has play(source, {volume, loop, id}), stop(id), `sound.ready` and `sound.error`";
const RECORDING_HAS: &str = "a recording has level, time, state, pause(), resume(), stop(), cancel()";
const METER_HAS: &str = "a meter has level, stop()";

/// Which handle a type is, by the field that marks it.
fn handle_of(t: &Type) -> Option<&'static str> {
    let Y::Rec(fs) = t else { return None };
    fs.iter().find_map(|(k, _)| match k.as_str() {
        "$folder" => Some("folder"),
        "$child" => Some("child"),
        "$socket" => Some("socket"),
        "$websocket" => Some("websocket"),
        "$buffer" => Some("buffer"),
        "$stream" => Some("stream"),
        "$request" => Some("request"),
        "$call" => Some("call"),
        "$peer" => Some("peer"),
        "$recording" => Some("recording"),
        "$meter" => Some("meter"),
        "$sending" => Some("sending"),
        "$picked" => Some("picked"),
        "$reader" => Some("reader"),
        "$opened" => Some("opened"),
        "$writer" => Some("writer"),
        "$tar" => Some("tar"),
        _ => None,
    })
}

/// How a program that ended went (`proc.run`, a child's `done()`).
fn proc_result() -> Type {
    Y::Rec(vec![
        ("code".into(), Y::Num),
        ("out".into(), Y::Str),
        ("err".into(), Y::Str),
        ("cut".into(), Y::Bool),
        ("bytes".into(), Y::Bytes),
    ])
}

fn proc_options() -> Type {
    Y::Rec(vec![
        ("cwd".into(), opt(Y::Str)),
        ("env".into(), Y::Opt(Box::new(Y::Unknown))),
        // Text, or bytes as they are.
        ("input".into(), Y::Opt(Box::new(Y::Unknown))),
        ("timeout".into(), opt(Y::Num)),
        ("max".into(), opt(Y::Num)),
        // What it prints kept as bytes (`r.bytes`), not as text.
        ("bytes".into(), opt(Y::Bool)),
    ])
}

/// What `fs.info` says of a path; with `name`, one of a folder's `entries`.
fn file_info(named: bool) -> Type {
    let mut fs = vec![("size".into(), Y::Num), ("changed".into(), Y::Num), ("folder".into(), Y::Bool)];
    if named {
        fs.insert(0, ("name".into(), Y::Str));
    }
    Y::Rec(fs)
}

fn net_options(bytes: bool) -> Type {
    let mut fs = vec![
        ("headers".into(), Y::Opt(Box::new(Y::Unknown))),
        ("body".into(), Y::Opt(Box::new(Y::Unknown))),
        ("timeout".into(), opt(Y::Num)),
        // "follow", "manual" (a 3xx is the answer) or "error".
        ("redirect".into(), opt(Y::Str)),
        // The back end's: refuse any address that is not a public one, at every step; and who is let through.
        ("public".into(), opt(Y::Bool)),
        ("allow".into(), opt(Y::Array(Box::new(Y::Str)))),
        // A body as a form (bracket keys for what is inside) or as parts; who is asking; tries.
        ("form".into(), Y::Opt(Box::new(Y::Unknown))),
        ("multipart".into(), Y::Opt(Box::new(Y::Unknown))),
        ("auth".into(), Y::Opt(Box::new(Y::Unknown))),
        ("idempotency".into(), opt(Y::Str)),
        ("retries".into(), opt(Y::Num)),
        ("retryWait".into(), opt(Y::Num)),
        // The back end's: over HTTP/2 (a service that speaks nothing else: Apple's push service).
        ("http2".into(), opt(Y::Bool)),
        ("retryOn".into(), opt(Y::Array(Box::new(Y::Num)))),
        // The page's: told (sent, total) as the body goes out.
        ("progress".into(), opt(Y::Fn(vec![Y::Num, Y::Num], Box::new(Y::Unknown)))),
    ];
    if bytes {
        fs.push(("bytes".into(), opt(Y::Bool)));
        fs.push(("max".into(), opt(Y::Num)));
        // The back end's: the answer written to a file as it arrives (runtime/server/net.mote, NFL).
        fs.push(("to".into(), Y::Opt(Box::new(outside::to_file()))));
    }
    Y::Rec(fs)
}

/// An XML element, as `xml.parse` gives it (the elements inside are `json`: of the same shape).
fn xml_node() -> Type {
    Y::Rec(vec![
        ("name".into(), Y::Str),
        ("local".into(), Y::Str),
        ("ns".into(), Y::Str),
        ("attrs".into(), Y::Unknown),
        ("children".into(), Y::Array(Box::new(Y::Unknown))),
        ("text".into(), Y::Str),
    ])
}

/// What `net.send` gives: any status is an answer.
fn net_answer() -> Type {
    Y::Rec(vec![
        ("status".into(), Y::Num),
        ("ok".into(), Y::Bool),
        ("url".into(), Y::Str),
        ("location".into(), Y::Str),
        ("headers".into(), Y::Unknown),
        ("text".into(), Y::Str),
        ("json".into(), Y::Unknown),
        ("bytes".into(), Y::Bytes),
        ("tries".into(), Y::Num),
        // With `to`: the bytes written to the file now, and its size after.
        ("written".into(), Y::Num),
        ("size".into(), Y::Num),
    ])
}

const FOLDER_HAS: &str = "a folder has path, text, bytes, write, append, del, list, entries, exists, info, move, mkdir";
const CHILD_HAS: &str = "a child has pid, line, stop, done";
const STREAM_HAS: &str = "a stream has status, ok, url, headers, chunk, chunkBytes, event, rest, stop";
const REQUEST_HAS: &str = "a request has method, path, url, params, query(name), header(name), text(), json(), bytes(), form(), event(name?, data), write, head, closed";

/// A picture: RGBA, rows top to bottom, 8 bits a sample unless `depth` is
/// 16. `space` names its colour space and `profile` is its ICC profile, when
/// the file it came from gave one.
fn image() -> Type {
    Y::Rec(vec![
        ("width".into(), Y::Num),
        ("height".into(), Y::Num),
        ("data".into(), Y::Bytes),
        ("depth".into(), opt(Y::Num)),
        ("space".into(), opt(Y::Str)),
        ("profile".into(), opt(Y::Bytes)),
    ])
}

/// What `img.info` says of a file.
fn image_info() -> Type {
    let t = |k: &str| (k.to_string(), Y::Str);
    let n = |k: &str| (k.to_string(), Y::Num);
    let b = |k: &str| (k.to_string(), Y::Bool);
    let place = |k: &str| (k.to_string(), opt(Y::Num));
    let exif = Y::Rec(vec![
        t("make"),
        t("model"),
        t("lens"),
        t("software"),
        t("artist"),
        t("copyright"),
        t("taken"),
        n("iso"),
        n("exposure"),
        n("aperture"),
        n("focal"),
        n("focal35"),
        n("bias"),
        b("flash"),
        place("lat"),
        place("lon"),
        place("alt"),
    ]);
    Y::Rec(vec![
        t("format"),
        n("width"),
        n("height"),
        n("depth"),
        b("alpha"),
        n("frames"),
        t("space"),
        n("orientation"),
        b("own"),
        b("preview"),
        ("exif".to_string(), exif),
    ])
}

/// A file from outside: one the reader chose, dropped or pasted. Its path is
/// its name, or where it is in the folder that was chosen or dropped.
/// What a widget's handler (a prop of kind `h`) is handed.
fn widget_payload(tag: &str, name: &str) -> Option<Type> {
    match (tag, name) {
        // The operations of one edit, as records (runtime/shared/richtext.mote).
        ("richtext", "edit") => Some(Y::Array(Box::new(Y::Unknown))),
        // A unit of edits to store in the list `log=` reads: {by, n, parent, ops}.
        ("richtext", "send") => Some(Y::Unknown),
        // A picture put in as a file: the ref its block was given, and the file.
        ("richtext", "picture") => Some(Y::Rec(vec![
            ("ref".into(), Y::Str),
            ("name".into(), Y::Str),
            ("type".into(), Y::Str),
            ("data".into(), Y::Bytes),
        ])),
        _ => None,
    }
}

fn file() -> Type {
    Y::Rec(vec![("name".into(), Y::Str), ("path".into(), Y::Str), ("data".into(), Y::Bytes)])
}

/// A picture that is drawn on (`paint.new`).
fn sheet() -> Type {
    Y::Rec(vec![("id".into(), Y::Num), ("width".into(), Y::Num), ("height".into(), Y::Num)])
}

/// A sheet in a stack, as `canvas layers=` and `paint.flat` take it.
fn ply() -> Type {
    let n = |k: &str| (k.to_string(), opt(Y::Num));
    Y::Rec(vec![
        ("sheet".into(), opt(sheet())),
        n("opacity"),
        ("blend".into(), opt(Y::Str)),
        ("hidden".into(), opt(Y::Bool)),
        n("x"),
        n("y"),
        ("mask".into(), opt(sheet())),
        ("clip".into(), opt(Y::Bool)),
        ("filter".into(), opt(Y::Str)),
        n("scale"),
        n("turn"),
    ])
}

/// A code read from a picture: what kind, and what it says.
fn code() -> Type {
    Y::Rec(vec![("format".into(), Y::Str), ("text".into(), Y::Str)])
}

/// A video that `vid.open` has read the index of.
fn video() -> Type {
    let n = |k: &str| (k.to_string(), Y::Num);
    Y::Rec(vec![n("id"), n("width"), n("height"), n("duration"), n("fps"), n("frames"), ("audio".into(), Y::Bool)])
}

/// A colour transform a clip or a layer carries: lift, gamma and gain per
/// channel, a 4 x 5 matrix, curves as tables, a LUT as numbers.
fn grade() -> Type {
    let l = |k: &str| (k.to_string(), opt(Y::Array(Box::new(Y::Num))));
    let curve = Y::Rec(vec![l("all"), l("r"), l("g"), l("b")]);
    let lut = Y::Rec(vec![("size".into(), Y::Num), ("data".into(), Y::Array(Box::new(Y::Num)))]);
    Y::Rec(vec![l("lift"), l("gamma"), l("gain"), l("matrix"), ("curve".into(), opt(curve)), ("lut".into(), opt(lut))])
}

/// What of a clip, a layer or a sound may change over its length: its own
/// values are where it starts, `end` where it finishes, and `keys` the points
/// between, each `at` seconds in with an `ease`.
fn moving(what: Vec<(String, Type)>) -> Vec<(String, Type)> {
    let ease = ("ease".to_string(), opt(Y::Str));
    let mut end = what.clone();
    end.push(ease.clone());
    let mut key = vec![("at".to_string(), Y::Num), ease];
    key.extend(what.clone());
    let mut all = what;
    all.extend([("end".into(), opt(Y::Rec(end))), ("keys".into(), opt(Y::Array(Box::new(Y::Rec(key)))))]);
    all
}

/// Where a clip or a layer sits and how it shows, every part optional; with
/// `more`, what else of it may move.
fn placing(more: &[&str]) -> Vec<(String, Type)> {
    let n = |k: &str| (k.to_string(), opt(Y::Num));
    let crop = Y::Rec(vec![n("left"), n("right"), n("top"), n("bottom"), n("round")]);
    let mut place = vec![n("x"), n("y"), n("scale"), n("rotate"), n("opacity")];
    place.extend([("crop".into(), opt(crop)), ("grade".into(), opt(grade()))]);
    place.extend(more.iter().map(|k| n(k)));
    let mut all = moving(place);
    all.extend([n("fadeIn"), n("fadeOut"), n("track"), ("filter".into(), opt(Y::Str)), ("blend".into(), opt(Y::Str))]);
    all.extend([("mirror".into(), opt(Y::Bool)), ("flip".into(), opt(Y::Bool))]);
    all
}

/// A stretch of a video, as `reel` and `vid.export` take it.
fn clip() -> Type {
    let n = |k: &str| (k.to_string(), opt(Y::Num));
    let b = |k: &str| (k.to_string(), opt(Y::Bool));
    let mut fs = vec![("src".into(), video()), ("from".into(), Y::Num), ("to".into(), Y::Num)];
    fs.extend([n("speed"), n("pitch"), n("dissolve"), n("at"), n("bus")]);
    fs.extend([("wipe".into(), opt(Y::Str)), b("reverse"), b("hold")]);
    fs.extend(placing(&["volume", "pan"]));
    Y::Rec(fs)
}

/// How loud a film is: `peak` and `rms`, each [left, right] and then the
/// same pair for every bus.
fn levels() -> Type {
    let l = |k: &str| (k.to_string(), Y::Array(Box::new(Y::Num)));
    Y::Rec(vec![l("peak"), l("rms")])
}

/// A sound that `aud.open` has decoded.
fn database() -> Type {
    Y::Rec(vec![("id".into(), Y::Num)])
}

/// Segments of a full-text index loaded once (`search.open`), where it was opened.
fn searcher() -> Type {
    Y::Rec(vec![("id".into(), Y::Num)])
}

/// A font file that has been read (`font.open`): its facts, lengths in ems, and the file.
fn font() -> Type {
    let s = |k: &str| (k.to_string(), Y::Str);
    let n = |k: &str| (k.to_string(), Y::Num);
    let b = |k: &str| (k.to_string(), Y::Bool);
    Y::Rec(vec![
        s("family"),
        s("style"),
        s("name"),
        s("postscript"),
        n("weight"),
        b("italic"),
        b("fixed"),
        b("variable"),
        b("kerning"),
        b("ligatures"),
        s("outlines"),
        n("units"),
        n("ascent"),
        n("descent"),
        n("lineGap"),
        n("capHeight"),
        n("xHeight"),
        ("box".into(), Y::Array(Box::new(Y::Num))),
        n("underline"),
        n("underlineSize"),
        n("angle"),
        n("glyphs"),
        n("faces"),
        ("data".into(), Y::Bytes),
    ])
}

/// A glyph of a line `font.layout` laid out; `font.outline` adds its `contours`.
fn glyph(contours: bool) -> Type {
    let n = |k: &str| (k.to_string(), Y::Num);
    let mut fields = vec![n("id"), n("at"), n("chars"), n("x"), n("y"), n("advance")];
    if contours {
        fields.push(("contours".into(), Y::Array(Box::new(Y::Array(Box::new(Y::Array(Box::new(Y::Num))))))));
    }
    Y::Rec(fields)
}

fn sound() -> Type {
    Y::Rec(vec![("id".into(), Y::Num), ("duration".into(), Y::Num)])
}

/// A stretch of a sound under the film, from `at` in the film's time.
fn track() -> Type {
    let n = |k: &str| (k.to_string(), opt(Y::Num));
    let mut fs = vec![("src".into(), sound()), ("at".into(), Y::Num), n("from"), n("to"), n("fadeIn"), n("fadeOut")];
    fs.extend([n("speed"), n("pitch"), n("bus"), ("reverse".into(), opt(Y::Bool))]);
    fs.extend(moving(vec![n("volume"), n("pan")]));
    Y::Rec(fs)
}

/// A picture or a text over the clips, for a stretch of the film.
fn layer() -> Type {
    let n = |k: &str| (k.to_string(), opt(Y::Num));
    let t = |k: &str| (k.to_string(), opt(Y::Str));
    let mut fs = vec![("at".into(), Y::Num), ("len".into(), Y::Num), ("image".into(), opt(image()))];
    fs.extend([t("text"), n("size"), t("color"), n("weight"), t("font"), t("background")]);
    fs.extend([t("align"), t("stroke"), n("strokeWidth"), n("spacing")]);
    fs.extend([("italic".into(), opt(Y::Bool)), ("shadow".into(), opt(Y::Bool))]);
    fs.extend(placing(&[]));
    Y::Rec(fs)
}

/// An API key as `auth.keyMake` gives it (`whole`: with the key itself, shown that once) and `auth.keys` lists it.
fn api_key(whole: bool) -> Type {
    let mut fs = vec![
        ("id".into(), Type::Str),
        ("name".into(), Type::Str),
        ("prefix".into(), Type::Str),
        ("scopes".into(), Type::Array(Box::new(Type::Str))),
        ("made".into(), Type::Num),
        ("last".into(), Type::Num),
        ("until".into(), Type::Num),
    ];
    if whole {
        fs.push(("key".into(), Type::Str));
    }
    Type::Rec(fs)
}

/// What `crypto.cert(pem)` gives: a certificate read whole (runtime/server/sign.mote, X509).
fn cert_type() -> Type {
    let strs = || Y::Array(Box::new(Y::Str));
    let list = || {
        Y::Rec(vec![
            ("purposes".into(), Y::Array(Box::new(Y::Num))),
            ("origin".into(), opt(Y::Num)),
            ("allApplications".into(), Y::Bool),
        ])
    };
    Y::Rec(vec![
        ("publicKey".into(), Y::Str),
        ("jwk".into(), Y::Unknown),
        ("subject".into(), Y::Str),
        ("issuer".into(), Y::Str),
        ("subjectDer".into(), Y::Bytes),
        ("issuerDer".into(), Y::Bytes),
        ("notBefore".into(), Y::Num),
        ("notAfter".into(), Y::Num),
        ("serial".into(), Y::Str),
        ("sha1".into(), Y::Str),
        ("sha256".into(), Y::Str),
        ("version".into(), Y::Num),
        ("der".into(), Y::Bytes),
        ("pem".into(), Y::Str),
        ("tbs".into(), Y::Bytes),
        ("sigAlg".into(), Y::Str),
        ("signature".into(), Y::Bytes),
        ("ca".into(), Y::Bool),
        ("pathLen".into(), Y::Num),
        ("keyUsage".into(), strs()),
        ("extKeyUsage".into(), strs()),
        ("altNames".into(), strs()),
        ("aaguid".into(), Y::Str),
        ("transports".into(), strs()),
        (
            "android".into(),
            opt(Y::Rec(vec![
                ("version".into(), Y::Num),
                ("securityLevel".into(), Y::Num),
                ("challenge".into(), Y::Bytes),
                ("software".into(), list()),
                ("tee".into(), list()),
            ])),
        ),
        ("appleNonce".into(), opt(Y::Bytes)),
        (
            "extensions".into(),
            Y::Array(Box::new(Y::Rec(vec![
                ("oid".into(), Y::Str),
                ("critical".into(), Y::Bool),
                ("value".into(), Y::Bytes),
            ]))),
        ),
    ])
}

fn opt(t: Type) -> Type {
    match t {
        Y::Opt(_) | Y::Unknown | Y::None => t,
        t => Y::Opt(Box::new(t)),
    }
}

fn strip(t: &Type) -> Type {
    match t {
        Y::Opt(t) => (**t).clone(),
        t => t.clone(),
    }
}

/// Source text of a name or a `.field`/`[i]` chain, for messages.
fn text(e: &Expr) -> String {
    match e {
        Expr::Id(n, _) => n.clone(),
        Expr::Member(o, f, opt) => format!("{}{}{f}", text(o), if *opt { "?." } else { "." }),
        Expr::Index(o, _) => format!("{}[…]", text(o)),
        Expr::Call(c, _) => format!("{}(…)", text(c)),
        _ => "this value".into(),
    }
}

pub fn leftmost(e: &Expr) -> Option<Pos> {
    match e {
        Expr::Id(_, p) => Some(*p),
        Expr::Member(o, _, _) | Expr::Index(o, _) | Expr::Call(o, _) | Expr::Bin(_, o, _) | Expr::Cond(o, _, _) => {
            leftmost(o)
        }
        _ => None,
    }
}

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cur = row[j];
            row[j] = (prev + (a[i - 1] != b[j - 1]) as usize).min(row[j] + 1).min(row[j - 1] + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

pub fn near<'a>(name: &str, among: impl Iterator<Item = &'a str>) -> Option<String> {
    among
        .map(|c| (distance(&name.to_lowercase(), &c.to_lowercase()), c))
        .filter(|(d, c)| *d <= 2 && *d < c.len())
        .min()
        .map(|(_, c)| format!("did you mean `{c}`?"))
}

/// What an author coming from another language calls a method, and Mote's name.
fn method_habit(m: &str) -> Option<&'static str> {
    Some(match m {
        "contains" | "has" => "`includes`",
        "len" | "size" | "count" => "`.length`",
        "append" | "add" | "insert" => "`push`",
        "upper" | "toUpper" | "uppercase" => "`toUpperCase`",
        "lower" | "toLower" | "lowercase" => "`toLowerCase`",
        "strip" => "`trim`",
        "first" => "`[0]` or `.at(0)`",
        "last" => "`.at(-1)`",
        "empty" | "is_empty" => "`isEmpty`",
        "removeAt" => "`splice(i, 1)`",
        "each" => "`forEach`, or a `for` loop",
        "sorted" => "`toSorted`",
        "reversed" => "`toReversed`",
        "substr" => "`slice`",
        _ => return None,
    })
}

const STR_METHODS: &[&str] = &[
    "trim",
    "trimStart",
    "trimEnd",
    "toUpperCase",
    "toLowerCase",
    "padStart",
    "padEnd",
    "repeat",
    "replace",
    "replaceAll",
    "slice",
    "substring",
    "charAt",
    "normalize",
    "concat",
    "toString",
    "split",
    "includes",
    "startsWith",
    "endsWith",
    "isEmpty",
    "indexOf",
    "lastIndexOf",
    "charCodeAt",
    "codePointAt",
    "localeCompare",
    "at",
    "match",
    "matchAll",
];
const FOLDER_CALLS: &[&str] =
    &["text", "bytes", "write", "append", "del", "list", "entries", "exists", "info", "move", "mkdir"];
const BYTES_METHODS: &[&str] = &[
    "text",
    "hex",
    "base64",
    "base32",
    "base64url",
    "url",
    "slice",
    "subarray",
    "at",
    "indexOf",
    "lastIndexOf",
    "includes",
    "set",
    "fill",
    "read",
    "write",
];
const TYPED_ARRAY_METHODS: &[&str] = &[
    "set",
    "fill",
    "slice",
    "subarray",
    "copyWithin",
    "sort",
    "reverse",
    "toSorted",
    "toReversed",
    "at",
    "indexOf",
    "lastIndexOf",
    "includes",
    "every",
    "some",
    "find",
    "findIndex",
    "forEach",
    "map",
    "filter",
    "reduce",
    "join",
    "toArray",
];
/// The numbers `b.read(at, kind)` and `b.write(at, kind, v)` know: little-endian, or with `be` big-endian.
pub const BYTES_KINDS: &[&str] =
    &["i8", "u16", "i16", "u32", "i32", "f32", "f64", "u16be", "i16be", "u32be", "i32be", "f32be", "f64be"];
const ARRAY_METHODS: &[&str] = &[
    "push",
    "unshift",
    "pop",
    "shift",
    "filter",
    "map",
    "flatMap",
    "forEach",
    "find",
    "findLast",
    "findIndex",
    "findLastIndex",
    "indexOf",
    "lastIndexOf",
    "includes",
    "some",
    "every",
    "join",
    "slice",
    "toSorted",
    "toReversed",
    "reverse",
    "sort",
    "toSpliced",
    "splice",
    "fill",
    "concat",
    "with",
    "flat",
    "at",
    "remove",
    "isEmpty",
    "reduce",
    "reduceRight",
    "keys",
    "entries",
    "values",
    "toString",
];

impl Checker {
    fn err(&mut self, pos: Pos, id: &'static str, msg: &str, fix: Option<&str>) {
        let mut d = Diag::new(pos, id, msg);
        d.fix = fix.map(|f| f.to_string());
        self.errs.push(d);
    }
    fn at(&self, e: &Expr) -> Pos {
        leftmost(e).unwrap_or(self.pos)
    }
    /// A material written out (`three.material({…})`, a mesh's `sides: {…}`): what it says of
    /// its picture. Only what can be seen to be wrong where it is written is said.
    fn material_said(&mut self, fs: &[(String, Expr)]) {
        let whole = |xs: &[Expr]| !xs.iter().any(|x| matches!(x, Expr::Spread(_)));
        // A number written out that is not above 0.
        let not_above = |x: &Expr| match x {
            Expr::Num(n) => n.parse::<f64>().is_ok_and(|v| v <= 0.0),
            Expr::Unary("-", _) => true,
            _ => false,
        };
        for (k, v) in fs {
            match (k.as_str(), v) {
                ("map", Expr::Num(_) | Expr::Bool(_) | Expr::Array(_) | Expr::Lambda(..)) => {
                    let msg = "a material's `map` is a picture: its address, its bytes, or one decoded";
                    let fix = "map: asset(\"oak.jpg\"), a \"data:\" address, a stored file's address, a file's bytes, or img.decode(bytes)?";
                    self.err(self.at(v), "H296", msg, Some(fix));
                }
                ("mapSize", Expr::Array(xs))
                    if whole(xs)
                        && (xs.len() != 2
                            || xs.iter().any(|x| {
                                not_above(x) || matches!(x, Expr::Str(_) | Expr::Bool(_) | Expr::Array(_))
                            })) =>
                {
                    let msg = "`mapSize` is how much of the scene one copy of the picture covers: two numbers above 0";
                    self.err(
                        self.at(v),
                        "H297",
                        msg,
                        Some("mapSize: [600, 600]; leave it out and one copy covers each face"),
                    );
                }
                ("mapSize", Expr::Num(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Object(_)) => {
                    let msg = "`mapSize` is how much of the scene one copy of the picture covers: two numbers above 0";
                    self.err(
                        self.at(v),
                        "H297",
                        msg,
                        Some("mapSize: [600, 600]; leave it out and one copy covers each face"),
                    );
                }
                ("mapOffset", Expr::Array(xs))
                    if whole(xs)
                        && (xs.len() != 2
                            || xs.iter().any(|x| matches!(x, Expr::Str(_) | Expr::Bool(_) | Expr::Array(_)))) =>
                {
                    let msg = "`mapOffset` is how far the picture is moved: two numbers";
                    self.err(
                        self.at(v),
                        "H297",
                        msg,
                        Some("mapOffset: [150, 0], in the scene's units (parts of a face with no mapSize)"),
                    );
                }
                ("mapOffset", Expr::Num(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Object(_)) => {
                    let msg = "`mapOffset` is how far the picture is moved: two numbers";
                    self.err(
                        self.at(v),
                        "H297",
                        msg,
                        Some("mapOffset: [150, 0], in the scene's units (parts of a face with no mapSize)"),
                    );
                }
                ("mapTurn", Expr::Str(_) | Expr::Bool(_) | Expr::Array(_) | Expr::Object(_)) => {
                    let msg = "`mapTurn` is how far the picture is turned, in degrees";
                    self.err(self.at(v), "H297", msg, Some("mapTurn: 90"));
                }
                _ => {}
            }
        }
    }
    /// Whether `e` is a call, written in a package's file, of a fn declared outside that
    /// package (in the program that takes it, or in another package): a fn the package asks
    /// its taker to declare. Whether that one can fail is the taker's to say, so the package
    /// may write `else` or `?` after the call either way (no H080).
    fn outside(&self, e: &Expr) -> bool {
        let Expr::Call(f, _) = e else { return false };
        let Expr::Id(name, at) = &**f else { return false };
        let Some(home) = self.homes.1.get(name) else { return false };
        // (A fn some file `wants`: the taker's to say, wherever its default is written.)
        if *home == (0, 0) {
            return true;
        }
        let of = |p: &Pos| self.homes.0.get((p.0 / crate::parse::FILE_LINES) as usize).copied().unwrap_or(0);
        of(at) != 0 && of(at) != of(home)
    }
    fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }
    fn pop(&mut self) {
        self.scopes.pop();
    }
    fn bind(&mut self, name: &str, t: Type) {
        // (Said where it is declared: `self.pos` is the declaration's when it is bound.)
        SEEN.with(|seen| {
            if let Some(seen) = seen.borrow_mut().as_mut() {
                seen.declared.insert((self.pos.0, name.to_string()), self.show(&t));
            }
        });
        self.scopes.last_mut().unwrap().insert(name.to_string(), Var { declared: t.clone(), now: t });
    }
    fn lookup(&self, name: &str) -> Option<&Var> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }
    fn narrow_here(&mut self, ns: &Narrow) {
        for (n, t) in ns {
            if let Some(v) = self.lookup(n).cloned() {
                self.scopes.last_mut().unwrap().insert(n.clone(), Var { declared: v.declared, now: t.clone() });
            }
        }
    }
    fn with<R>(&mut self, ns: &Narrow, f: impl FnOnce(&mut Self) -> R) -> R {
        self.push();
        self.narrow_here(ns);
        let r = f(self);
        self.pop();
        r
    }

    #[allow(clippy::only_used_in_recursion)]
    fn show(&self, t: &Type) -> String {
        if let Some(handle) = handle_of(t) {
            return handle.into();
        }
        match t {
            Y::Unknown => "json".into(),
            Y::Num => "number".into(),
            Y::Str => "string".into(),
            Y::Bool => "bool".into(),
            Y::None => "none".into(),
            Y::Bytes => "bytes".into(),
            Y::TypedArray(k) => format!("{}[]", k.name()),
            Y::Array(t) => format!("{}[]", self.show(t)),
            Y::Opt(t) => format!("{}?", self.show(t)),
            Y::Shape(n) => n.clone(),
            Y::Rec(fs) => {
                let fs: Vec<String> = fs.iter().map(|(k, t)| format!("{k}: {}", self.show(t))).collect();
                format!("{{{}}}", fs.join(", "))
            }
            Y::Fail(t) => format!("{}!", self.show(t)),
            Y::Fn(ps, r) => {
                let ps: Vec<String> = ps.iter().map(|p| self.show(p)).collect();
                format!("({}) => {}", ps.join(", "), self.show(r))
            }
        }
    }

    fn fields(&self, t: &Type) -> Option<Vec<(String, Type)>> {
        match t {
            Y::Rec(fs) => Some(fs.clone()),
            Y::Shape(n) => self.shapes.get(n).cloned(),
            _ => None,
        }
    }

    fn fits(&self, from: &Type, to: &Type) -> bool {
        match (from, to) {
            (Y::Unknown, _) | (_, Y::Unknown) => true,
            (a, b) if a == b => true,
            (Y::None, Y::Opt(_)) => true,
            (Y::Opt(a), Y::Opt(b)) => self.fits(a, b),
            (a, Y::Opt(b)) => self.fits(a, b),
            (Y::Array(a), Y::Array(b)) => self.fits(a, b),
            (Y::Fn(..), Y::Fn(..)) => true,
            (Y::Rec(_) | Y::Shape(_), Y::Rec(_) | Y::Shape(_)) => {
                let (Some(f), Some(t)) = (self.fields(from), self.fields(to)) else {
                    return true;
                };
                t.iter().all(|(k, tt)| match f.iter().find(|(fk, _)| fk == k) {
                    Some((_, ft)) => self.fits(ft, tt),
                    None => matches!(tt, Y::Opt(_)),
                })
            }
            _ => false,
        }
    }

    /// The one type two branches share, or `Unknown` when they share none.
    fn join(&self, a: Type, b: Type) -> Type {
        match (&a, &b) {
            _ if a == b => a,
            (Y::Unknown, _) | (_, Y::Unknown) => Y::Unknown,
            (Y::None, _) => opt(b),
            (_, Y::None) => opt(a),
            _ if self.fits(&a, &b) => b,
            _ if self.fits(&b, &a) => a,
            _ => Y::Unknown,
        }
    }

    fn resolve(&mut self, t: &Ty) -> Type {
        match t {
            Ty::Unknown => Y::Unknown,
            Ty::Array(inner) => match &**inner {
                Ty::Name(n, _) => match TypedKind::from_name(n) {
                    Some(k) => Y::TypedArray(k),
                    None => Y::Array(Box::new(self.resolve(inner))),
                },
                _ => Y::Array(Box::new(self.resolve(inner))),
            },
            Ty::Opt(t) => opt(self.resolve(t)),
            Ty::Record(fs) => Y::Rec(fs.iter().map(|(k, t)| (k.clone(), self.resolve(t))).collect()),
            Ty::Name(n, pos) => match n.as_str() {
                "string" => Y::Str,
                "number" | "int" | "i32" | "u32" | "f64" | "f32" => Y::Num,
                "bool" => Y::Bool,
                "none" => Y::None,
                "bytes" => Y::Bytes,
                "image" => image(),
                "video" => video(),
                "sound" => sound(),
                "font" => font(),
                "database" => database(),
                "searcher" if !self.shapes.contains_key(n) => searcher(),
                // The back end's handles: a folder (`fs.folder`), a started program (`proc.start`),
                // an answer still arriving (`net.stream`).
                "folder" if !self.shapes.contains_key(n) => folder(),
                "child" if !self.shapes.contains_key(n) => child(),
                // A connection of the back end's own (`tcp.open`, `ws.open`), and bytes that grow.
                "socket" if !self.shapes.contains_key(n) => sockets::socket(),
                "websocket" if !self.shapes.contains_key(n) => sockets::websocket(),
                "buffer" if !self.shapes.contains_key(n) => sockets::buffer(),
                "stream" if !self.shapes.contains_key(n) => stream(),
                "request" if !self.shapes.contains_key(n) => request(None),
                // What `on failure(f: Failure)` is handed.
                "Failure" if !self.shapes.contains_key(n) => failure_whole(),
                // What `server on failure(f: Fault)` is handed.
                "Fault" if !self.shapes.contains_key(n) => server_fault(),
                "FailedJob" if !self.shapes.contains_key(n) => c3::job_row(),
                // What `server on usage(batch)` is handed a list of.
                "UsageEvent" if !self.shapes.contains_key(n) => usage::event(),
                "UsageClient" if !self.shapes.contains_key(n) => usage::client(),
                "file" if !self.shapes.contains_key(n) => kept_file(),
                // A call the page is in (`rtc.join`), and someone in one.
                "call" if !self.shapes.contains_key(n) => call(),
                "peer" if !self.shapes.contains_key(n) => peer(),
                // A microphone being recorded (`mic.record`), or only listened to (`mic.meter`).
                "recording" if !self.shapes.contains_key(n) => recording(),
                "meter" if !self.shapes.contains_key(n) => meter(),
                // A file on its way to the back end (`files.sending()`).
                "sending" if !self.shapes.contains_key(n) => sending(),
                // A file chosen and not yet read (`fs.pickMany(kinds, {read: false})`).
                "picked" if !self.shapes.contains_key(n) => picks::picked(),
                // A file read a piece at a time (`fs.open`, `zip.open`), and one written as it is made.
                "reader" if !self.shapes.contains_key(n) => files::reader(),
                "writer" if !self.shapes.contains_key(n) => files::writer(),
                // An element of the page, held through `ref=`.
                "element" => Y::Rec(vec![("element".into(), Y::Num)]),
                // What a `surface`'s draw fn draws with.
                "pen" => Y::Rec(vec![("pen".into(), Y::Num)]),
                "sheet" => sheet(),
                "json" => Y::Unknown,
                _ if self.shapes.contains_key(n) => Y::Shape(n.clone()),
                // In a model: a key made for you, and a moment in milliseconds.
                "id" => Y::Str,
                "time" => Y::Num,
                _ => {
                    let fix = match n.as_str() {
                        "any" | "unknown" | "object" | "Object" => Some("write `json`".to_string()),
                        "boolean" | "Boolean" => Some("write `bool`".to_string()),
                        "String" | "str" => Some("write `string`".to_string()),
                        "Number" | "num" | "float" => Some("write `number`".to_string()),
                        "null" | "undefined" | "void" => Some("write `none`".to_string()),
                        _ => near(n, self.shapes.keys().map(|s| s.as_str())),
                    };
                    self.err(*pos, "H073", &format!("unknown type `{n}`"), fix.as_deref());
                    Y::Unknown
                }
            },
        }
    }

    // ---- narrowing ----

    /// What a condition proves when it holds, and when it does not.
    fn narrow(&self, c: &Expr) -> (Narrow, Narrow) {
        let opt_var = |e: &Expr| match e {
            Expr::Id(n, _) => match self.lookup(n).map(|v| &v.now) {
                Some(Y::Opt(t)) => Some((n.clone(), (**t).clone())),
                _ => None,
            },
            _ => None,
        };
        match c {
            Expr::Id(..) => (opt_var(c).into_iter().collect(), Vec::new()),
            Expr::Unary("!", a) => {
                let (t, e) = self.narrow(a);
                (e, t)
            }
            Expr::Bin(op @ ("==" | "!="), a, b) => {
                let v = match (&**a, &**b) {
                    (x, Expr::None) | (Expr::None, x) => opt_var(x),
                    _ => None,
                };
                let v: Narrow = v.into_iter().collect();
                if *op == "!=" {
                    (v, Vec::new())
                } else {
                    (Vec::new(), v)
                }
            }
            Expr::Bin("&&", a, b) => {
                let (mut t, _) = self.narrow(a);
                t.extend(self.narrow(b).0);
                (t, Vec::new())
            }
            Expr::Bin("||", a, b) => {
                let (_, mut e) = self.narrow(a);
                e.extend(self.narrow(b).1);
                (Vec::new(), e)
            }
            _ => (Vec::new(), Vec::new()),
        }
    }

    // ---- expressions ----

    /// Checks `e` against the type it must have. A literal is checked field
    /// by field, so a misspelt or missing field is named.
    fn fit(&mut self, e: &Expr, want: &Type, what: &str) -> Type {
        let p = self.at(e);
        let inner = strip(want);
        match e {
            Expr::Object(fs) if fs.iter().all(|(k, _)| !k.is_empty()) => {
                if let Some(wf) = self.fields(&inner) {
                    for (k, v) in fs {
                        match wf.iter().find(|(wk, _)| wk == k) {
                            Some((_, t)) => {
                                self.fit(v, t, &format!("`{k}`"));
                            }
                            None => {
                                let fix = near(k, wf.iter().map(|(k, _)| k.as_str()));
                                let msg = format!("{} has no field `{k}`", self.show(&inner));
                                self.err(self.at(v), "H063", &msg, fix.as_deref());
                                self.infer(v, None);
                            }
                        }
                    }
                    // (A field of `json`, or `json?`, may be left out: it is then `none`, which a json may be.)
                    let missing: Vec<&str> = wf
                        .iter()
                        .filter(|(k, t)| {
                            !matches!(t, Y::Opt(_) | Y::Unknown | Y::None) && !fs.iter().any(|(fk, _)| fk == k)
                        })
                        .map(|(k, _)| k.as_str())
                        .collect();
                    if !missing.is_empty() {
                        let msg =
                            format!("{what} is {}, and this is missing `{}`", self.show(&inner), missing.join("`, `"));
                        self.err(p, "H067", &msg, None);
                    }
                    return want.clone();
                }
            }
            Expr::Array(xs) => {
                if let Y::Array(el) = &inner {
                    for x in xs {
                        match x {
                            Expr::Spread(s) => self.fit(s, &inner, "a spread list"),
                            x => self.fit(x, el, "a list item"),
                        };
                    }
                    return want.clone();
                }
            }
            _ => {}
        }
        let got = self.infer(e, Some(want));
        if !self.fits(&got, want) {
            let fix = match &got {
                Y::Opt(g) if self.fits(g, want) => Some("it may be none: write `?? default`, or check `!= none` first"),
                Y::Num if *want == Y::Str => Some("write it in a template: `${…}`"),
                Y::Str if *want == Y::Num => Some("convert it: `Number(…)`"),
                _ => None,
            };
            let msg = format!("{what} is {}, not {}", self.show(want), self.show(&got));
            self.err(p, "H067", &msg, fix);
        }
        got
    }

    /// The type under a `.` or `[`: reports a value that may be `none`.
    fn deopt(&mut self, t: Type, safe: bool, obj: &Expr, p: Pos) -> Type {
        match t {
            Y::Opt(inner) => {
                if !safe {
                    let msg = format!("`{}` may be none", text(obj));
                    self.err(p, "H062", &msg, Some("write `?.`, or check `!= none` first"));
                }
                *inner
            }
            Y::None if !safe => {
                self.err(p, "H062", &format!("`{}` is none", text(obj)), None);
                Y::Unknown
            }
            t => t,
        }
    }

    fn no_member(&mut self, base: &Type, name: &str, p: Pos, called: bool) -> Type {
        let (kind, among): (String, Vec<String>) = match base {
            Y::Str => ("a string".into(), STR_METHODS.iter().map(|s| s.to_string()).collect()),
            Y::Array(_) => ("a list".into(), ARRAY_METHODS.iter().map(|s| s.to_string()).collect()),
            Y::Bytes => ("bytes".into(), BYTES_METHODS.iter().map(|s| s.to_string()).collect()),
            Y::TypedArray(k) => {
                (format!("{}[]", k.name()), TYPED_ARRAY_METHODS.iter().map(|s| s.to_string()).collect())
            }
            Y::Rec(_) | Y::Shape(_) => {
                (self.show(base), self.fields(base).unwrap_or_default().into_iter().map(|(k, _)| k).collect())
            }
            t => (self.show(t), Vec::new()),
        };
        let what = if called && !matches!(base, Y::Rec(_) | Y::Shape(_)) { "method" } else { "field" };
        let fix = match method_habit(name) {
            Some(h) if matches!(base, Y::Str | Y::Array(_)) => Some(format!("write {h}")),
            _ => near(name, among.iter().map(|s| s.as_str()).chain(["length"])),
        };
        self.err(p, "H063", &format!("{kind} has no {what} `{name}`"), fix.as_deref());
        Y::Unknown
    }

    fn member(&mut self, base: &Type, name: &str, p: Pos) -> Type {
        match base {
            Y::Unknown => Y::Unknown,
            Y::Str | Y::Array(_) | Y::Bytes | Y::TypedArray(_) if name == "length" => Y::Num,
            Y::Bytes if BYTES_METHODS.contains(&name) => Y::Unknown,
            Y::TypedArray(_) if TYPED_ARRAY_METHODS.contains(&name) => Y::Unknown,
            Y::Str if STR_METHODS.contains(&name) => Y::Unknown,
            Y::Array(_) if ARRAY_METHODS.contains(&name) => Y::Unknown,
            Y::Rec(_) | Y::Shape(_) => match self.fields(base).and_then(|fs| fs.into_iter().find(|(k, _)| k == name)) {
                Some((_, t)) => t,
                None => self.no_member(base, name, p, false),
            },
            _ => self.no_member(base, name, p, false),
        }
    }

    /// The type of what stands before a `.` or a `?.`. After a call that can fail, `?.` is
    /// its `?` and then the `.`: `Note.add(row)?.id` passes the failure on and reads the id.
    /// The second result says the value is surely there, so that `?.` adds no "or none".
    fn under(&mut self, o: &Expr, safe: bool) -> (Type, bool) {
        match self.infer_raw(o, None) {
            Y::Fail(t) if safe => {
                match self.fns.last_mut() {
                    Some(f) => f.2 = true,
                    None => {
                        let msg = "`?` passes a failure to the action or fn it is in, and this is in neither";
                        self.err(self.at(o), "H081", msg, Some("write `else fallback`"));
                    }
                }
                let sure = !matches!(*t, Y::Opt(_) | Y::None | Y::Unknown);
                (*t, sure)
            }
            Y::Fail(t) if self.c3.expecting > 0 => (*t, false),
            Y::Fail(t) => {
                let msg = format!("`{}` can fail", text(o));
                let fix = "add `else fallback`, or `?` to pass the failure to the action or fn this is in";
                self.err(self.at(o), "H081", &msg, Some(fix));
                (*t, false)
            }
            t => (t, false),
        }
    }

    /// The type of `e` where a plain value is needed: a `T!` is reported.
    fn infer(&mut self, e: &Expr, want: Option<&Type>) -> Type {
        match self.infer_raw(e, want) {
            // (In a test's `expect`, a call that fails fails the test: it needs no `?`.)
            Y::Fail(t) if self.c3.expecting > 0 => *t,
            Y::Fail(t) => {
                let msg = format!("`{}` can fail", text(e));
                let fix = if std::mem::take(&mut self.inline_else) {
                    "the `else` on this line is the `if`'s, not the call's: put the call, with its own `else fallback` (or `?`), on a line of its own under the `if`"
                } else {
                    "add `else fallback`, or `?` to pass the failure to the action or fn this is in"
                };
                self.err(self.at(e), "H081", &msg, Some(fix));
                *t
            }
            t => t,
        }
    }

    fn infer_raw(&mut self, e: &Expr, want: Option<&Type>) -> Type {
        match e {
            Expr::Num(_) => Y::Num,
            Expr::Str(_) | Expr::Color(_) | Expr::Dim(_) | Expr::Bare(_) => Y::Str,
            Expr::Bool(_) => Y::Bool,
            Expr::None => Y::None,
            Expr::Raw(_) | Expr::Block(_) => Y::Unknown,
            Expr::Tpl(ps) => {
                for p in ps {
                    if let TplE::Code(c) = p {
                        let t = self.infer(c, None);
                        self.showable(c, &t, "a template");
                    }
                }
                Y::Str
            }
            Expr::Id(n, p) => {
                self.pos = *p;
                let t = self.lookup(n).map(|v| v.now.clone()).unwrap_or(Y::Unknown);
                if t != Y::Unknown {
                    SEEN.with(|seen| {
                        if let Some(seen) = seen.borrow_mut().as_mut() {
                            seen.read.insert(*p, self.show(&t));
                        }
                    });
                }
                t
            }
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "route" && self.lookup(r).is_none()) => {
                match name.as_str() {
                    "path" | "url" | "fragment" if self.server => {
                        let fix = "the back end has `route.origin` (where the caller reached it); pass the rest as an argument";
                        self.err(
                            self.at(e),
                            "H092",
                            &format!("`route.{name}` is the page's: a `server fn` has none"),
                            Some(fix),
                        );
                    }
                    "path" | "url" | "origin" | "fragment" => {}
                    _ => {
                        let fix = "route has path, url, origin, fragment, link(path), query(name), setQuery({name: value}), setFragment(text) and takeFragment()";
                        self.err(self.at(e), "H063", &format!("route has no field `{name}`"), Some(fix));
                    }
                }
                Y::Str
            }
            // `err.kind` under `else err => …`: a field of the failure.
            Expr::Member(o, name, _)
                if (FAILURE_FIELDS.contains(&name.as_str()) || name == "log")
                    && matches!(&**o, Expr::Id(r, _) if self.fail_vars.contains(r)) =>
            {
                match name.as_str() {
                    "data" => Y::Unknown,
                    "at" => opt(Y::Str),
                    _ => Y::Str,
                }
            }
            // `failure(save)?.kind`: a field of an action's failure, none while it has none.
            Expr::Member(o, name, _) if matches!(&**o, Expr::Call(f, _) if matches!(&**f, Expr::Id(n, _) if n == "failure" && self.lookup(n).is_none())) =>
            {
                self.infer(o, None);
                if !FAILURE_FIELDS.contains(&name.as_str()) {
                    let msg = format!("a failure has no `{name}`");
                    self.err(self.at(e), "H124", &msg, Some(FAILURE_HAS));
                }
                if name == "data" {
                    Y::Unknown
                } else {
                    opt(Y::Str)
                }
            }
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "cam" && self.lookup(r).is_none()) => {
                if name != "error" {
                    self.err(
                        self.at(e),
                        "H063",
                        &format!("cam has no `{name}`"),
                        Some("cam has shot() and `cam.error`"),
                    );
                }
                opt(Y::Str)
            }
            // `auth.acting`: none, or who this browser is acting as, by whom, whether only to look, until when.
            Expr::Member(o, name, _)
                if name == "acting" && matches!(&**o, Expr::Id(r, _) if r == "auth" && self.lookup(r).is_none()) =>
            {
                if self.server {
                    let fix = "on the back end, `auth.actor()` is who is really calling (none when nobody is acting), and `auth.me()` who they act as";
                    self.err(self.at(e), "H092", "`auth.acting` is the page's: what it shows of an acting", Some(fix));
                }
                let person = || Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)]);
                opt(Y::Rec(vec![
                    ("as".into(), person()),
                    ("by".into(), person()),
                    ("look".into(), Y::Bool),
                    ("until".into(), Y::Num),
                ]))
            }
            Expr::Member(o, name, _)
                if name == "online" && matches!(&**o, Expr::Id(r, _) if r == "net" && self.lookup(r).is_none()) =>
            {
                if self.server {
                    let fix = "it is the page's to ask: read it there";
                    self.err(
                        self.at(e),
                        "H092",
                        "`net.online` is the page's: whether it can reach the back end",
                        Some(fix),
                    );
                }
                Y::Bool
            }
            Expr::Member(o, name, _)
                if name == "desktop" && matches!(&**o, Expr::Id(r, _) if r == "app" && self.lookup(r).is_none()) =>
            {
                Y::Bool
            }
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "desktop" && self.lookup(r).is_none()) => {
                match name.as_str() {
                    "platform" => Y::Str,
                    _ => {
                        let fix = "desktop has platform, openFile(), openFolder(), saveFile(), setTitle(t), setBadge(t), reveal(path), openExternal(url)";
                        self.err(self.at(e), "H063", &format!("desktop has no `{name}`"), Some(fix));
                        Y::Unknown
                    }
                }
            }
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "screen" && self.lookup(r).is_none()) => {
                match name.as_str() {
                    "phone" | "tablet" | "desktop" | "dark" | "full" | "visible" | "focused" | "still"
                    | "filesOver" => Y::Bool,
                    "width" | "height" | "keyboard" => Y::Num,
                    "scheme" | "lang" => Y::Str,
                    "langs" => Y::Array(Box::new(Y::Str)),
                    _ => {
                        let fix = "screen has phone, tablet, desktop, dark, still, width, height, keyboard, scheme, lang, langs, full, visible, focused, filesOver, and idle(ms)";
                        self.err(self.at(e), "H063", &format!("screen has no `{name}`"), Some(fix));
                        Y::Unknown
                    }
                }
            }
            // `words.lang`: the language the app's own words are shown in; `words.langs`: those it has.
            Expr::Member(o, name, _)
                if matches!(&**o, Expr::Id(r, _) if r == "words" && self.lookup(r).is_none())
                    && crate::words::TABLE.with(|t| t.borrow().is_some()) =>
            {
                match name.as_str() {
                    "lang" => Y::Str,
                    "langs" => Y::Array(Box::new(Y::Str)),
                    _ => {
                        let fix = "words has lang (shown now), langs (those the app has) and choose(lang)";
                        self.err(self.at(e), "H063", &format!("words has no `{name}`"), Some(fix));
                        Y::Unknown
                    }
                }
            }
            // `keys`: the modifier keys held now.
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "keys" && self.lookup(r).is_none()) => {
                if !matches!(name.as_str(), "shift" | "alt" | "ctrl" | "meta" | "mod") {
                    let fix = "keys has shift, alt, ctrl, meta, and mod (⌘ on Apple's machines, Ctrl elsewhere)";
                    self.err(self.at(e), "H063", &format!("keys has no `{name}`"), Some(fix));
                }
                Y::Bool
            }
            // `files.progress`: how much of the file being sent has gone, 0 to 1.
            Expr::Member(o, name, _)
                if name == "progress" && matches!(&**o, Expr::Id(r, _) if r == "files" && self.lookup(r).is_none()) =>
            {
                Y::Num
            }
            // `sound.ready`: whether the browser lets the page sound yet; `sound.error`: why the last one did not play.
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "sound" && self.lookup(r).is_none()) => {
                match name.as_str() {
                    "ready" => Y::Bool,
                    "error" => opt(Y::Str),
                    _ => {
                        self.err(self.at(e), "H063", &format!("sound has no `{name}`"), Some(SOUND_HAS));
                        Y::Unknown
                    }
                }
            }
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "vid" && self.lookup(r).is_none()) => {
                if name == "levels" {
                    return levels();
                }
                if name != "progress" {
                    let fix = "vid has open, frame, strip, wave, export, close, `vid.progress` and `vid.levels`";
                    self.err(self.at(e), "H063", &format!("vid has no `{name}`"), Some(fix));
                }
                Y::Num
            }
            Expr::Member(o, name, safe) => {
                let p = self.at(e);
                let (t, sure) = self.under(o, *safe);
                let base = self.deopt(t, *safe, o, p);
                let r = self.member(&base, name, p);
                if *safe && !sure {
                    opt(r)
                } else {
                    r
                }
            }
            Expr::Index(o, i) => {
                let p = self.at(e);
                let t = self.infer(o, None);
                self.infer(i, None);
                match self.deopt(t, false, o, p) {
                    Y::Array(el) => *el,
                    Y::Str => Y::Str,
                    Y::Bytes | Y::TypedArray(_) => Y::Num,
                    _ => Y::Unknown,
                }
            }
            Expr::Call(c, args) => self.call(e, c, args),
            Expr::Lambda(ps, pts, ret, body) => {
                let pt: Vec<Type> = match want.map(strip) {
                    Some(Y::Fn(pt, _)) => pt,
                    _ => Vec::new(),
                };
                let want_ret = ret.as_ref().map(|t| self.resolve(t));
                self.push();
                let mut types = Vec::new();
                for (i, p) in ps.iter().enumerate() {
                    let t = match pts.get(i).and_then(|t| t.as_ref()) {
                        Some(ty) => self.resolve(ty),
                        None => pt.get(i).cloned().unwrap_or(Y::Unknown),
                    };
                    self.bind(p, t.clone());
                    types.push(t);
                }
                let r = match &**body {
                    Expr::Block(ss) => {
                        self.fns.push((want_ret.clone(), Vec::new(), false));
                        self.block_of(ss, ps.clone());
                        let (_, gave, fails) = self.fns.pop().unwrap();
                        let inferred = gave
                            .into_iter()
                            .reduce(|a, b| self.join(a, b))
                            .unwrap_or_else(|| want_ret.clone().unwrap_or(Y::None));
                        let out = want_ret.unwrap_or(inferred);
                        if fails {
                            Y::Fail(Box::new(out))
                        } else {
                            out
                        }
                    }
                    _ => match want_ret {
                        Some(wr) => self.fit(body, &wr, "the value this function returns"),
                        None => self.infer(body, None),
                    },
                };
                self.pop();
                Y::Fn(types, Box::new(r))
            }
            Expr::Unary(op, a) => {
                let t = self.infer(a, None);
                if *op == "-" || *op == "~" {
                    if !matches!(t, Y::Num | Y::Unknown) {
                        let msg = format!("`-` needs a number, not {}", self.show(&t));
                        self.err(self.at(a), "H065", &msg, None);
                    }
                    Y::Num
                } else {
                    Y::Bool
                }
            }
            Expr::Bin(op, a, b) => self.bin(op, a, b),
            Expr::Cond(c, a, b) => {
                self.infer(c, None);
                let (th, el) = self.narrow(c);
                let ta = self.with(&th, |s| s.infer(a, want));
                let tb = self.with(&el, |s| s.infer(b, want));
                self.join(ta, tb)
            }
            Expr::Array(xs) => {
                let el_want = match want.map(strip) {
                    Some(Y::Array(el)) => Some(*el),
                    _ => None,
                };
                let mut el: Option<Type> = None;
                for x in xs {
                    let t = match x {
                        Expr::Spread(s) => match self.infer(s, None) {
                            Y::Array(t) => *t,
                            _ => Y::Unknown,
                        },
                        x => self.infer(x, el_want.as_ref()),
                    };
                    el = Some(match el {
                        Some(prev) => self.join(prev, t),
                        None => t,
                    });
                }
                Y::Array(Box::new(el.or(el_want).unwrap_or(Y::Unknown)))
            }
            Expr::Object(fs) => {
                let wf = want.and_then(|w| self.fields(&strip(w))).unwrap_or_default();
                let mut out = Vec::new();
                let mut open = false;
                for (k, v) in fs {
                    let w = wf.iter().find(|(wk, _)| wk == k).map(|(_, t)| t.clone());
                    let t = self.infer(v, w.as_ref());
                    open |= k.is_empty();
                    out.push((k.clone(), t));
                }
                if open {
                    Y::Unknown
                } else {
                    Y::Rec(out)
                }
            }
            Expr::Spread(a) => self.infer(a, None),
            Expr::Else(a, b) => {
                let inner = match self.infer_raw(a, want) {
                    Y::Fail(t) => *t,
                    Y::Unknown => Y::Unknown,
                    t => {
                        if !self.outside(a) {
                            self.err(self.at(a), "H080", "`else` is for a value that can fail, and this cannot", None);
                        }
                        t
                    }
                };
                let tb = match &**b {
                    // `else err => …`: the handler gets the failure's message.
                    // (It reads as its words, a string; `err.kind`, `err.id`, `err.data`, `err.where`
                    // and `err.words` are the failure's own.)
                    Expr::Lambda(ps, _, _, _) => {
                        let held = self.fail_vars.len();
                        self.fail_vars.extend(ps.first().cloned());
                        let t = self.infer(b, Some(&Y::Fn(vec![Y::Str], Box::new(Y::Unknown))));
                        self.fail_vars.truncate(held);
                        match t {
                            Y::Fn(_, r) => *r,
                            _ => Y::Unknown,
                        }
                    }
                    b => self.infer(b, Some(&inner)),
                };
                // (`else err => fail(…)?` gives nothing in place: what is there is what `a` gives, a
                // handle and all, so that its methods are known and waited for.)
                // (`else err => err?` too: the failure passed on as it came.)
                let fails = |e: &Expr| {
                    matches!(e, Expr::Try(c) if matches!(&**c, Expr::Call(f, _) if matches!(&**f, Expr::Id(n, _) if n == "fail")))
                        || matches!(e, Expr::Try(c) if matches!(&**c, Expr::Id(n, _) if matches!(&**b, Expr::Lambda(ps, _, _, _) if ps.first() == Some(n))))
                };
                let gives_nothing = match &**b {
                    Expr::Lambda(_, _, _, body) => fails(body),
                    b => fails(b),
                };
                if gives_nothing {
                    return inner;
                }
                self.join(inner, tb)
            }
            Expr::Typed(a, ty) => {
                let t = self.resolve(ty);
                self.fit(a, &t, "this value");
                t
            }
            // `err?` under `else err => …`: the failure itself passed on, as it came (its kind,
            // its data, its id; a fault stays a fault). It gives no value.
            Expr::Try(a) if matches!(&**a, Expr::Id(n, _) if self.fail_vars.contains(n)) => {
                match self.fns.last_mut() {
                    Some(f) => f.2 = true,
                    None => {
                        let msg = "`?` passes a failure to the action or fn it is in, and this is in neither";
                        self.err(self.at(a), "H081", msg, Some("write `else fallback`"));
                    }
                }
                Y::Unknown
            }
            Expr::Try(a) => {
                let t = self.infer_raw(a, want);
                match self.fns.last_mut() {
                    Some(f) => f.2 = true,
                    None => {
                        let msg = "`?` passes a failure to the action or fn it is in, and this is in neither";
                        self.err(self.at(a), "H081", msg, Some("write `else fallback`"));
                    }
                }
                match t {
                    Y::Fail(t) => *t,
                    Y::Unknown => Y::Unknown,
                    t => {
                        if !self.outside(a) {
                            self.err(self.at(a), "H080", "`?` is for a value that can fail, and this cannot", None);
                        }
                        t
                    }
                }
            }
        }
    }

    fn showable(&mut self, e: &Expr, t: &Type, place: &str) {
        // A picture is pixels, not an address: an `image` tag (or text) cannot show it as it is.
        if strip(t) == image() {
            let fix = "show it as a file: `image img.png(p)?.url(\"image/png\")` (in an action or a resource), or draw it: `canvas layers=[{sheet: paint.from(p)}]`";
            self.err(self.at(e), "H069", &format!("{place} can't show a picture's pixels"), Some(fix));
            return;
        }
        let fix = match strip(t) {
            Y::Array(_) | Y::TypedArray(_) => "use `for`, or `.join(\", \")`",
            Y::Rec(_) | Y::Shape(_) => "show one of its fields",
            Y::Bytes => "show it as `.hex()`, `.base64()` or `.text()`",
            Y::Fn(..) => "call it",
            _ => return,
        };
        let msg = format!("{place} can't show {}", self.show(t));
        self.err(self.at(e), "H069", &msg, Some(fix));
    }

    fn bin(&mut self, op: &str, a: &Expr, b: &Expr) -> Type {
        let p = self.at(a);
        match op {
            "&&" => {
                let ta = self.infer(a, None);
                let th = self.narrow(a).0;
                let tb = self.with(&th, |s| s.infer(b, None));
                if ta == Y::Bool && tb == Y::Bool {
                    Y::Bool
                } else {
                    Y::Unknown
                }
            }
            "||" => {
                let ta = self.infer(a, None);
                let el = self.narrow(a).1;
                let tb = self.with(&el, |s| s.infer(b, None));
                self.join(strip(&ta), tb)
            }
            "??" => {
                let ta = strip(&self.infer(a, None));
                let tb = self.infer(b, Some(&ta));
                if ta == Y::None {
                    tb
                } else {
                    self.join(ta, tb)
                }
            }
            "+" => {
                let (ta, tb) = (self.infer(a, None), self.infer(b, None));
                let texty = |t: &Type| matches!(t, Y::Str | Y::Num | Y::Bool | Y::Unknown);
                match (&ta, &tb) {
                    (Y::Num, Y::Num) => Y::Num,
                    (Y::Str, o) | (o, Y::Str) if texty(o) => Y::Str,
                    (Y::Unknown, o) | (o, Y::Unknown) if texty(o) => Y::Unknown,
                    _ => {
                        let msg =
                            format!("`+` needs numbers or strings, not {} and {}", self.show(&ta), self.show(&tb));
                        let fix = matches!(ta, Y::Opt(_)) || matches!(tb, Y::Opt(_));
                        self.err(p, "H065", &msg, fix.then_some("one side may be none: write `?? default`"));
                        Y::Unknown
                    }
                }
            }
            "-" | "*" | "/" | "%" | "|" | "^" | "&" | "<<" | ">>" | ">>>" => {
                for x in [a, b] {
                    let t = self.infer(x, None);
                    if !matches!(t, Y::Num | Y::Unknown) {
                        let msg = format!("`{op}` needs numbers, not {}", self.show(&t));
                        let fix = match t {
                            Y::Str => Some("convert it: `Number(…)`"),
                            Y::Opt(_) => Some("it may be none: write `?? default`"),
                            _ => None,
                        };
                        self.err(self.at(x), "H065", &msg, fix);
                    }
                }
                Y::Num
            }
            "<" | "<=" | ">" | ">=" => {
                let (ta, tb) = (self.infer(a, None), self.infer(b, None));
                let ok = matches!((&ta, &tb), (Y::Num, Y::Num) | (Y::Str, Y::Str) | (Y::Unknown, _) | (_, Y::Unknown));
                if !ok {
                    let msg = format!("`{op}` can't order {} and {}", self.show(&ta), self.show(&tb));
                    self.err(p, "H065", &msg, None);
                }
                Y::Bool
            }
            _ => {
                let (ta, tb) = (self.infer(a, None), self.infer(b, None));
                let (sa, sb) = (strip(&ta), strip(&tb));
                let nones = matches!(ta, Y::None) || matches!(tb, Y::None);
                if !nones && !self.fits(&sa, &sb) && !self.fits(&sb, &sa) {
                    let always = if op == "==" { "false" } else { "true" };
                    let msg = format!("`{op}` between {} and {} is always {always}", self.show(&ta), self.show(&tb));
                    self.err(p, "H066", &msg, None);
                }
                Y::Bool
            }
        }
    }

    fn args(&mut self, name: &str, params: &[Type], args: &[Expr], p: Pos) {
        if args.iter().any(|a| matches!(a, Expr::Spread(_))) {
            args.iter().for_each(|a| {
                self.infer(a, None);
            });
            return;
        }
        // (A parameter that may be none, `app: string?`, may be left out at the end: it is none.)
        let fewer = args.len() < params.len()
            && params[args.len()..].iter().all(|t| matches!(t, Y::Opt(_) | Y::None | Y::Unknown));
        if args.len() != params.len() && !fewer {
            let n = params.len();
            let must = params.iter().rposition(|t| !matches!(t, Y::Opt(_) | Y::None | Y::Unknown)).map_or(0, |i| i + 1);
            let msg = if must < n && args.len() < must {
                format!("`{name}` takes {must} to {n} arguments, not {}", args.len())
            } else {
                format!("`{name}` takes {n} argument{}, not {}", if n == 1 { "" } else { "s" }, args.len())
            };
            let fix = (must < n).then_some(
                "the parameters at the end that may be none (`T?`) may be left out; the others are given in order",
            );
            self.err(p, "H064", &msg, fix);
        }
        for (i, a) in args.iter().enumerate() {
            match params.get(i) {
                Some(t) => self.fit(a, t, &format!("argument {} of `{name}`", i + 1)),
                None => self.infer(a, None),
            };
        }
    }

    fn each(&mut self, args: &[Expr]) {
        for a in args {
            self.infer(a, None);
        }
    }

    fn call(&mut self, e: &Expr, callee: &Expr, args: &[Expr]) -> Type {
        let p = self.at(e);
        // (A `job fn`, `jobs.…`, and what only a `test` says: types/c3.rs.)
        if let Some(t) = self.c3_call(e, callee, args) {
            return t;
        }
        // (`models.…`, `auth.list`, `app.info()`: the back end's words for an admin page, types/e3.rs.)
        if let Some(t) = self.e3_call(e, callee, args) {
            return t;
        }
        // (`webhook.…`, and the back end's other means for outside services: types/outside.rs.)
        if let Some(t) = self.outside_call(e, callee, args) {
            return t;
        }
        // (`pdf.…`: the parts of a document, and PDF files made, read and changed: types/pdf.rs.)
        if let Some(t) = self.pdf_call(e, callee, args) {
            return t;
        }
        if let Expr::Id(n, _) = callee {
            // `track("checkout", {plan})`: a measure of the program's own (types/usage.rs).
            if n == "track" && self.lookup(n).is_none() {
                return self.track(args, p);
            }
            // `t("hello", {name})`: the app's own words (types/words.rs).
            if n == "t" && self.lookup(n).is_none() {
                return self.words_say(args, p);
            }
            // `detach f(x)`: the call is checked as a call; whether it fails is not this fn's to hear.
            if n == "detach" && self.lookup(n).is_none() {
                let is_fn = |c: &Checker, callee: &Expr| matches!(callee, Expr::Id(f, _) if matches!(c.lookup(f).map(|v| &v.declared), Some(Y::Fn(..))));
                match args {
                    [call @ Expr::Call(c, _)] if is_fn(self, c) => {
                        self.infer_raw(call, None);
                    }
                    _ => {
                        self.each(args);
                        let fix = "`detach index(repo)`: the fn's name and its arguments";
                        self.err(p, "H064", "`detach` takes a call of a fn, which then goes on by itself", Some(fix));
                    }
                }
                return Y::None;
            }
            // `confirmed T.add(row)`: the write is typed as it is; the word only says it waits.
            if n == "confirmed" && self.lookup(n).is_none() && args.len() == 1 {
                let mut inner = &args[0];
                while let Expr::Try(a) = inner {
                    inner = a;
                }
                let model = match inner {
                    Expr::Call(c, _) => match &**c {
                        Expr::Member(recv, op, _) if crate::model::WRITES.contains(&op.as_str()) => {
                            self.model_recv(recv).map(|(g, _)| g)
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let fix = "`confirmed Order.add(row)?`: before `add`, `set`, `del` (or `addAll`, `setAll`, `take`) of a `model`";
                match model.as_ref().and_then(|g| self.schema.get(g)).map(|m| m.local) {
                    None => self.err(p, "H126", "`confirmed` stands before a write of a model: the write then waits for the back end before it shows", Some(fix)),
                    Some(true) => {
                        let g = model.unwrap_or_default();
                        let msg = format!("`confirmed` before a write of `{g}`, a `local model`: it is kept in this browser, and there is nothing to wait for");
                        self.err(p, "H126", &msg, Some("take the word away"));
                    }
                    Some(false) if self.server => {
                        self.err(p, "H126", "`confirmed` is the page's word: on the back end a write has happened when its line is passed", Some("take the word away"));
                    }
                    Some(false) => {}
                }
                return self.infer_raw(&args[0], None);
            }
            if self.lookup(n).is_none() {
                self.each(args);
                return match n.as_str() {
                    "uid" | "String" | "asset" | "icon" => Y::Str,
                    // A setting of the back end's surroundings: "" when it is not set.
                    "env" => Y::Str,
                    // A setting the back end does not start without: its key is written out, so that
                    // every one a program needs is known before it runs.
                    "secret" => {
                        // (`secret("KEY", "")`: one that may be left unset, "" then, and still never logged.)
                        if !matches!(args, [Expr::Str(k)] | [Expr::Str(k), Expr::Str(_)] if !k.is_empty())
                            || matches!(args, [_, Expr::Str(d)] if !d.is_empty())
                        {
                            let fix = "secret(\"PAY_KEY\"): the key in quotes; secret(\"PAY_KEY\", \"\") for one that may be left unset (\"\" then). A setting whose name is worked out is `env(name)`";
                            self.err(
                                p,
                                "H135",
                                "`secret` takes one key, written out (and `\"\"` after it, for one that may be unset)",
                                Some(fix),
                            );
                        }
                        Y::Str
                    }
                    // The back end telling pages: a `live` value's source changed; an event.
                    // (An event cannot be called `failure`: `on failure(f)` is the page hearing its own failures.)
                    "emit" | "emitTo" if matches!(args.get((n == "emitTo") as usize), Some(Expr::Str(s)) if s == "failure") =>
                    {
                        let msg = "an event cannot be called `failure`: `on failure(f)` hears the page's own failures";
                        self.err(p, "H124", msg, Some("give the event another name: emit(\"failed\", …)"));
                        Y::None
                    }
                    "changed" | "emit" | "emitTo" => Y::None,
                    // (An `assume` block's parts, parse.rs: the value put back is the place's own.)
                    "assume$" => {
                        self.each(args);
                        Y::None
                    }
                    // A failure made on purpose: `fail("out of stock")?` hands it to the caller.
                    "fail" => {
                        let fix = "fail(\"out of stock\", {kind: \"stock\", data: {sku}})?: the words, then its kind and data if it has them (and `log`: what the back end's log is told of it, never the caller)";
                        match args.get(1) {
                            Some(Expr::Object(fs)) => {
                                for (k, v) in fs {
                                    match k.as_str() {
                                        "kind" => {
                                            self.fit(v, &Y::Str, "a failure's kind");
                                        }
                                        "data" => {}
                                        // What the back end's log is told of it, and the caller never is.
                                        "log" => {
                                            self.fit(v, &Y::Str, "a failure's log");
                                        }
                                        _ => {
                                            let msg =
                                                format!("`fail` takes `kind`, `data` and `log`, and this gives `{k}`");
                                            self.err(p, "H124", &msg, Some(fix));
                                        }
                                    }
                                }
                            }
                            Some(_) => {
                                let msg = "what follows a failure's words is written out: `{kind: …, data: …, log: …}`";
                                self.err(p, "H124", msg, Some(fix));
                            }
                            None => {}
                        }
                        if args.len() > 2 {
                            self.err(p, "H124", "`fail` takes the words, and then its kind, data and log", Some(fix));
                        }
                        Y::Fail(Box::new(Y::Unknown))
                    }
                    "inc" => {
                        let fix = "it stands as a field's value in the changes of a model's write: `Counter.set(key, {n: inc(1)})`, `T.setAll(filter, {left: inc(-1)})`, `T.put(row, {n: inc(1)})`";
                        self.err(
                            p,
                            "H164",
                            "`inc(…)` is what to add to a number in a model's change, and this is not one",
                            Some(fix),
                        );
                        Y::Num
                    }
                    "after" | "before" | "between" | "startsWith" => {
                        let fix = format!("it stands as a value in a filter: `Message.find({{at: {n}(…)}})`");
                        self.err(
                            p,
                            "H064",
                            &format!("`{n}(…)` is a word of a model's filter, and this is not one"),
                            Some(&fix),
                        );
                        Y::Unknown
                    }
                    "now" | "Number" | "parseInt" | "parseFloat" | "int" | "i32" | "u32" | "f64" | "f32" => Y::Num,
                    "data$bytes" => Y::Bytes,
                    "Boolean" | "isNaN" => Y::Bool,
                    "log" | "back" | "forward" | "refresh" | "drawn" => Y::None,
                    // `wait(p)`: what a promise a `json` value holds comes to (json); a promise that is
                    // refused is a failure. Anything that is not a promise is itself.
                    "wait" => {
                        if args.len() != 1 {
                            let fix = "let answer = wait(win.navigator.clipboard.readText())?";
                            self.err(p, "H064", "`wait` takes one value: what is waited for", Some(fix));
                        }
                        Y::Fail(Box::new(Y::Unknown))
                    }
                    // `close()`: the popover or the dialog the reader is in; `close("card")`: the one with that id.
                    "close" => {
                        if args.len() > 1 {
                            self.err(p, "H064", "`close` takes an id, or nothing", Some("close(): the popover or dialog this was pressed in; close(\"card\"): the one with that id (or around it)"));
                        }
                        if let Some(a) = args.first() {
                            self.fit(a, &Y::Str, "the id `close` takes");
                        }
                        Y::None
                    }
                    // The page's title (what its tab says), and the number on the app's icon.
                    "title" | "badge" => {
                        let (want, what, fix) = if n == "title" {
                            (
                                Y::Str,
                                "the page's title",
                                "title(\"(3) Slick\"); title(\"\") puts back the one the app was built with",
                            )
                        } else {
                            (Y::Num, "the number on the app's icon", "badge(3); badge(0) takes it away")
                        };
                        match args {
                            [a] => {
                                self.fit(a, &want, what);
                            }
                            _ => self.err(p, "H064", &format!("`{n}` takes one thing: {what}"), Some(fix)),
                        }
                        Y::None
                    }
                    // `share()`: the system's share sheet with this page (its title, description and
                    // address), or `share({title, text, url, files})`; gives how it went.
                    "share" => {
                        let fix = "share() shares this page; share({title: \"Oak table\", text: \"…\", url: route.link(\"/t/7\"), files: [picked]}) says any of it itself";
                        if self.server {
                            self.err(p, "H173", "`share` opens the share sheet of the person's device: it is the page's, and the back end has none", Some("call it in an action or a handler of the page: button \"Share\" press=share()"));
                        }
                        match args {
                            [] => {}
                            [a] => {
                                let files = Y::Array(Box::new(Y::Rec(vec![
                                    ("name".into(), Y::Str),
                                    ("data".into(), Y::Bytes),
                                ])));
                                let how = Y::Rec(vec![
                                    ("title".into(), opt(Y::Str)),
                                    ("text".into(), opt(Y::Str)),
                                    ("url".into(), opt(Y::Str)),
                                    ("files".into(), opt(files)),
                                ]);
                                if let Expr::Object(fs) = a {
                                    for (k, _) in fs {
                                        if !matches!(k.as_str(), "" | "title" | "text" | "url" | "files") {
                                            self.err(
                                                p,
                                                "H173",
                                                &format!(
                                                    "`share` is told a title, text, a url and files, and not `{k}`"
                                                ),
                                                Some(fix),
                                            );
                                        }
                                    }
                                }
                                self.fit(a, &how, "what `share` shares");
                            }
                            _ => self.err(
                                p,
                                "H173",
                                "`share` takes what it shares, as one record, or nothing",
                                Some(fix),
                            ),
                        }
                        Y::Str
                    }
                    "toast" => {
                        if args.is_empty() || args.len() > 3 {
                            let fix = "toast(\"Saved\"), toast(\"Saved\", \"All changes are on disk.\"), toast(\"No\", \"…\", \"error\")";
                            self.err(
                                p,
                                "H064",
                                "`toast` takes a line, and if wanted a second and \"error\"",
                                Some(fix),
                            );
                        }
                        for a in args {
                            self.fit(a, &Y::Str, "what `toast` says");
                        }
                        Y::None
                    }
                    // copy("text") to the clipboard; focus("id") puts the caret in
                    // that element; scroll("id", "end") moves what it holds.
                    "copy" | "focus" => {
                        // (`focus("search", true)` also selects a field's words.)
                        let select = match args {
                            [_, s] if n == "focus" => Some(s),
                            _ => None,
                        };
                        if args.len() != 1 && select.is_none() {
                            self.err(
                                p,
                                "H064",
                                &format!("`{n}` takes one thing"),
                                Some(if n == "copy" {
                                    "copy(text): the text goes to the clipboard"
                                } else {
                                    "focus(\"search\"): the element with that id; focus(\"search\", true) selects its words too"
                                }),
                            );
                        }
                        for a in args.iter().take(if select.is_some() { 1 } else { args.len() }) {
                            if n == "copy" {
                                self.fit(a, &Y::Str, "what `copy` copies");
                            } else {
                                self.target(a, "what `focus` puts the keyboard in");
                            }
                        }
                        if let Some(s) = select {
                            self.fit(s, &Y::Bool, "whether `focus` selects the field's words");
                        }
                        Y::None
                    }
                    "scroll" => {
                        let fix = "scroll(\"msg-42\", {inside: \"list\", block: \"center\", behavior: \"instant\"}): that element into view; or scroll(\"list\", \"end\"): start, end, next, prev (a screenful)";
                        if args.len() < 2 || args.len() > 3 {
                            self.err(p, "H064", "`scroll` takes an element (or its id) and where to", Some(fix));
                        }
                        let how = |more: &[&str]| {
                            let mut fs = vec![("behavior".to_string(), opt(Y::Str))];
                            fs.extend(more.iter().map(|n| (n.to_string(), Y::Opt(Box::new(Y::Unknown)))));
                            Y::Rec(fs)
                        };
                        let mut words: Vec<(&str, &Expr)> = Vec::new();
                        if let Some(a) = args.first() {
                            self.target(a, "what `scroll` moves or brings into view");
                        }
                        match args.get(1) {
                            // Into view: `{inside, behavior, block}`.
                            Some(Expr::Object(fs)) => {
                                self.fit(
                                    &args[1],
                                    &how(&["inside", "block", "row", "index"]),
                                    "how `scroll` brings it into view",
                                );
                                let row = fs.iter().any(|(k, _)| k == "row" || k == "index");
                                if row && fs.iter().any(|(k, _)| k == "inside") {
                                    let fix = "scroll(\"list\", {row: m.id}): the list's own scroller moves; `inside` is for an element that is drawn";
                                    self.err(p, "H282", "`row:` and `index:` bring a row of a virtual list into view, by its list: `inside` is not said with them", Some(fix));
                                }
                                if fs.iter().any(|(k, _)| k == "row") && fs.iter().any(|(k, _)| k == "index") {
                                    let fix = "scroll(\"list\", {row: m.id}) by key, or scroll(\"list\", {index: 5000}) by place";
                                    self.err(
                                        p,
                                        "H282",
                                        "`scroll` takes a row by its key or by its place, not both",
                                        Some(fix),
                                    );
                                }
                                for (k, v) in fs {
                                    match k.as_str() {
                                        "index" => {
                                            self.fit(v, &Y::Num, "`index`, the row's place in the list");
                                        }
                                        "inside" => self.target(v, "the scroller `scroll` moves (`inside`)"),
                                        "block" => {
                                            self.fit(v, &Y::Str, "`block`");
                                        }
                                        _ => {}
                                    }
                                    words.push((k.as_str(), v));
                                }
                                if args.len() > 2 {
                                    self.err(p, "H064", "`scroll` with `{…}` takes nothing after it", Some(fix));
                                }
                            }
                            Some(a) => {
                                self.fit(a, &Y::Str, "where `scroll` scrolls to");
                            }
                            None => {}
                        }
                        if let Some(o) = args.get(2) {
                            self.fit(o, &how(&[]), "how `scroll` moves");
                            if let Expr::Object(fs) = o {
                                words.extend(fs.iter().map(|(k, v)| (k.as_str(), v)));
                            }
                        }
                        for (k, v) in words {
                            match (k, v) {
                                ("behavior", Expr::Str(s)) if s != "smooth" && s != "instant" => {
                                    let msg = format!("`behavior: \"{s}\"` is not a way to scroll");
                                    self.err(p, "H064", &msg, Some("behavior: \"smooth\" (unsaid: it glides, unless less motion is wanted) or \"instant\""));
                                }
                                ("block", Expr::Str(s))
                                    if !["start", "center", "end", "nearest"].contains(&s.as_str()) =>
                                {
                                    let msg = format!("`block: \"{s}\"` is not a place in the view");
                                    self.err(p, "H064", &msg, Some("block: \"start\", \"center\", \"end\", or \"nearest\" (unsaid: no further than needed)"));
                                }
                                _ => {}
                            }
                        }
                        Y::None
                    }
                    "pending" | "failed" => Y::Bool,
                    "failure" => opt(Y::Str),
                    "progress" => {
                        if self.server {
                            Y::None
                        } else {
                            Y::Unknown
                        }
                    }
                    "cancelled" => Y::Bool,
                    "cancel" => Y::None,
                    "go" => {
                        if let Some(a) = args.first() {
                            self.fit(a, &Y::Str, "the address `go` takes");
                        }
                        Y::None
                    }
                    "scheme" => {
                        match args.first() {
                            Some(Expr::Str(s)) if !matches!(s.as_str(), "dark" | "light" | "auto") => {
                                self.err(p, "H064", "`scheme` takes \"dark\", \"light\" or \"auto\"", None)
                            }
                            Some(a) => {
                                self.fit(a, &Y::Str, "the scheme");
                            }
                            None => self.err(p, "H064", "`scheme` takes \"dark\", \"light\" or \"auto\"", None),
                        }
                        Y::None
                    }
                    "bytes" => {
                        match args.first() {
                            Some(a) => {
                                self.fit(a, &Y::Str, "the text `bytes` takes");
                            }
                            None => {
                                self.err(p, "H064", "`bytes` takes a text", Some("its UTF-8 bytes: `bytes(\"hi\")`"))
                            }
                        }
                        Y::Bytes
                    }
                    _ => Y::Unknown,
                };
            }
        }
        if let Expr::Member(recv, m, safe) = callee {
            if let Some(s) = self.stream_recv(recv) {
                return self.stream_call(&s, m, args, p);
            }
            if let Some((model, as_me)) = self.model_recv(recv) {
                return self.model_call(&model, m, args, p, as_me);
            }
            // `crypto.aes.seal(…)`, `crypto.x25519.shared(…)`, `crypto.ed25519.sign(…)`,
            // `crypto.mlkem768.encaps(…)`: types/keys.rs.
            if let Expr::Member(top, group, _) = &**recv {
                if keys::GROUPS.contains(&group.as_str())
                    && matches!(&**top, Expr::Id(n, _) if n == "crypto" && self.lookup(n).is_none())
                {
                    return self.keys_call(group, m, args, p);
                }
            }
            // `crypto.cert.chain(leaf, intermediates, roots, {at})`: a certificate's chain checked up to a root.
            if matches!(&**recv, Expr::Member(top, word, _) if word == "cert" && matches!(&**top, Expr::Id(n, _) if n == "crypto" && self.lookup(n).is_none()))
            {
                let fix = "crypto.cert.chain(leaf, intermediates, roots, {at})? is {root, rootSubject, path}: each a certificate in PEM or DER bytes (or a list of them)";
                for a in args.iter().take(3) {
                    self.infer(a, None);
                }
                if m != "chain" {
                    self.err(p, "H063", &format!("crypto.cert has no `{m}`"), Some(fix));
                    return Y::Unknown;
                }
                if args.len() < 3 || args.len() > 4 {
                    self.err(
                        p,
                        "H064",
                        "`crypto.cert.chain` takes the leaf, the intermediates, the roots, and perhaps {at}",
                        Some(fix),
                    );
                }
                if let Some(a) = args.get(3) {
                    self.fit(a, &Y::Rec(vec![("at".into(), opt(Y::Num))]), "the options of `crypto.cert.chain`");
                }
                return Y::Fail(Box::new(Y::Rec(vec![
                    ("root".into(), Y::Str),
                    ("rootSubject".into(), Y::Str),
                    ("path".into(), Y::Array(Box::new(Y::Str))),
                ])));
            }
            // `crypto.jwt.read(token)`, `crypto.jwt.verify(token, keys, {aud, iss, leeway})`: a token another
            // service signed, taken apart (nothing checked), or checked and then its payload.
            if matches!(&**recv, Expr::Member(top, word, _) if word == "jwt" && matches!(&**top, Expr::Id(n, _) if n == "crypto" && self.lookup(n).is_none()))
            {
                let fix = "crypto.jwt.verify(token, keys, {aud, iss})?: its payload, once its signature and its claims hold · crypto.jwt.read(token)?: {header, payload, signed, signature}, with nothing checked · crypto.jwt.sign(privateKey, claims, {alg})?: a token";
                if let Some(a) = args.first() {
                    if m == "sign" {
                        self.infer(a, None);
                    } else {
                        self.fit(a, &Y::Str, "the token");
                    }
                }
                for a in args.iter().skip(1) {
                    self.infer(a, None);
                }
                return match m.as_str() {
                    "read" => {
                        if args.len() != 1 {
                            self.err(p, "H064", "`crypto.jwt.read` takes a token", Some(fix));
                        }
                        Y::Fail(Box::new(Y::Rec(vec![
                            ("header".into(), Y::Unknown),
                            ("payload".into(), Y::Unknown),
                            ("signed".into(), Y::Str),
                            ("signature".into(), Y::Bytes),
                        ])))
                    }
                    "verify" => {
                        if args.len() < 2 || args.len() > 3 {
                            let msg = "`crypto.jwt.verify` takes a token, the keys it may be signed with, and perhaps what to ask of it";
                            self.err(p, "H064", msg, Some(fix));
                        }
                        if let Some(a) = args.get(2) {
                            self.fit(
                                a,
                                &Y::Rec(vec![
                                    ("aud".into(), Y::Opt(Box::new(Y::Unknown))),
                                    ("iss".into(), Y::Opt(Box::new(Y::Unknown))),
                                    ("leeway".into(), opt(Y::Num)),
                                    ("algs".into(), opt(Y::Array(Box::new(Y::Str)))),
                                    ("maxAge".into(), opt(Y::Num)),
                                ]),
                                "the options of `crypto.jwt.verify`",
                            );
                        }
                        Y::Fail(Box::new(Y::Unknown))
                    }
                    // A token this back end signs: `crypto.jwt.sign(privateKey, claims, {alg, kid})`.
                    "sign" => {
                        let fix = "crypto.jwt.sign(privateKey, {sub, exp, …}, {alg: \"ES256\", kid})? is the token; HS256 takes {secret: secret(\"KEY\")} as its key";
                        if args.len() != 3 {
                            self.err(
                                p,
                                "H064",
                                "`crypto.jwt.sign` takes a private key, the claims, and {alg}",
                                Some(fix),
                            );
                        }
                        if let Some(a) = args.get(2) {
                            self.fit(
                                a,
                                &Y::Rec(vec![
                                    ("alg".into(), Y::Str),
                                    ("kid".into(), opt(Y::Str)),
                                    ("typ".into(), opt(Y::Str)),
                                ]),
                                "the options of `crypto.jwt.sign`",
                            );
                            self.sign_alg(a, "crypto.jwt.sign", true, fix, p);
                        }
                        Y::Fail(Box::new(Y::Str))
                    }
                    _ => {
                        self.err(p, "H063", &format!("crypto.jwt has no `{m}`"), Some(fix));
                        Y::Unknown
                    }
                };
            }
            if let Expr::Id(g, _) = &**recv {
                if self.lookup(g).is_none() {
                    self.each(args);
                    // Where something is, in the program's own terms: its id, its `for` row's key, its `data-*`.
                    // A virtual list's rows in view: whether one is, and which places show.
                    if g == "el" && matches!(m.as_str(), "inView" | "shown") {
                        let (n, fix) = if m == "inView" {
                            (2, "el.inView(\"list\", m.id): whether the row with that key shows now, in the virtual `for` drawn in that element")
                        } else {
                            (1, "el.shown(\"list\"): {first, last, count}, the places of the rows that show now, in the virtual `for` drawn in that element")
                        };
                        if args.len() != n {
                            let msg = if m == "inView" {
                                "`el.inView` takes the element a virtual `for` is drawn in (or its scroller), and a row's key"
                            } else {
                                "`el.shown` takes the element a virtual `for` is drawn in, or its scroller"
                            };
                            self.err(p, "H283", msg, Some(fix));
                        }
                        if let Some(a) = args.first() {
                            self.target(a, &format!("the element `el.{m}` looks in"));
                        }
                        return if m == "inView" {
                            Y::Bool
                        } else {
                            Y::Rec(["first", "last", "count"].iter().map(|k| (k.to_string(), Y::Num)).collect())
                        };
                    }
                    if g == "el" && matches!(m.as_str(), "from" | "at" | "row") {
                        let place =
                            Y::Rec(vec![("id".into(), Y::Str), ("row".into(), Y::Str), ("data".into(), Y::Unknown)]);
                        return match m.as_str() {
                            "from" => {
                                if !args.is_empty() {
                                    let fix = "el.from(): {id, row, data} of where the event being handled happened";
                                    self.err(p, "H064", "`el.from` takes nothing", Some(fix));
                                }
                                place
                            }
                            "at" => {
                                if args.len() != 2 {
                                    let fix =
                                        "el.at(x, y): {id, row, data} of what is drawn at that point of the window";
                                    self.err(p, "H064", "`el.at` takes a point of the window: x and y", Some(fix));
                                }
                                for a in args {
                                    self.fit(a, &Y::Num, "what `el.at` takes");
                                }
                                place
                            }
                            _ => {
                                if args.len() != 2 {
                                    let fix = "el.row(\"list\", m.id): the first element of the row with that key, in the `for` drawn in that element";
                                    self.err(
                                        p,
                                        "H064",
                                        "`el.row` takes the element the `for` is drawn in, and a row's key",
                                        Some(fix),
                                    );
                                }
                                if let Some(a) = args.first() {
                                    self.target(a, "the element `el.row` looks in");
                                }
                                opt(Y::Rec(vec![("element".into(), Y::Num)]))
                            }
                        };
                    }
                    // An element: held through `ref=`, or the id of one anywhere on the page.
                    if g == "el" {
                        match args.first() {
                            Some(a) => self.target(a, &format!("the element `el.{m}` is asked about")),
                            None => {
                                let fix = "el.rect(box) with `state box: element? = none` and `ref=box`; or el.rect(\"composer\"), by id";
                                self.err(p, "H064", &format!("`el.{m}` takes an element, or the id of one"), Some(fix));
                            }
                        }
                        if m == "rect" {
                            if let Some(inside) = args.get(1) {
                                self.target(inside, "the scroller `el.rect` measures in");
                            }
                            if args.len() > 2 {
                                self.err(
                                    p,
                                    "H064",
                                    "`el.rect` takes an element, and the scroller to measure in if wanted",
                                    None,
                                );
                            }
                        }
                    }
                    if let Some(t) = self.sockets_call(g, m, args, p) {
                        return t;
                    }
                    if let Some(t) = self.files_call(g, m, args, p) {
                        return t;
                    }
                    return match (g.as_str(), m.as_str()) {
                        ("Math", _) | ("Date", "now") | ("performance", "now") => Y::Num,
                        // A line of the log: the message, and fields if there are any.
                        ("log", "debug" | "info" | "warn" | "error") => {
                            let fix = format!(
                                "log.{m}(\"order placed\", {{order: o.id}}): a message, then what to keep with it"
                            );
                            if args.is_empty() || args.len() > 2 {
                                self.err(
                                    p,
                                    "H125",
                                    &format!("`log.{m}` takes a message, and fields if there are any"),
                                    Some(&fix),
                                );
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, &format!("the message `log.{m}` takes"));
                            }
                            if let Some(a) = args.get(1) {
                                if !matches!(self.infer(a, None), Y::Rec(_) | Y::Shape(_) | Y::Unknown) {
                                    let msg =
                                        format!("the fields `log.{m}` takes are a record: each a name and its value");
                                    self.err(p, "H125", &msg, Some(&fix));
                                }
                            }
                            Y::None
                        }
                        ("log", _) => {
                            let fix = "log has debug, info, warn and error; `log(x)` is `log.info`";
                            self.err(p, "H125", &format!("log has no `{m}`"), Some(fix));
                            Y::Unknown
                        }
                        ("JSON", "stringify") => Y::Str,
                        // Who is signed in. The back end keeps the accounts and the session.
                        ("auth", "signIn" | "signUp") => {
                            for a in args.iter().take(2) {
                                self.fit(a, &Y::Str, "an email and a password");
                            }
                            Y::Fail(Box::new(Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)])))
                        }
                        ("auth", "me") => {
                            Y::Fail(Box::new(opt(Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)]))))
                        }
                        ("auth", "signOut") => Y::Fail(Box::new(Y::None)),
                        // The signed-in person's own password: the old one, then the new.
                        ("auth", "changePassword") => {
                            self.auth_texts(
                                args,
                                2,
                                "`auth.changePassword` takes the password as it is, then as it is to be",
                                "auth.changePassword(old, new), for whoever is signed in",
                                p,
                            );
                            Y::Fail(Box::new(Y::None))
                        }
                        // The account for an address. (This and the three below are the back end's alone:
                        // they ask nothing of who is calling. In a page, emit refuses them.)
                        ("auth", "find") => {
                            self.auth_texts(
                                args,
                                1,
                                "`auth.find` takes an email",
                                "auth.find(email): {id, email}, or none",
                                p,
                            );
                            Y::Fail(Box::new(opt(Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)]))))
                        }
                        ("auth", "setPassword") => {
                            let fix = "auth.setPassword(userId, password), or with {keepSessions: true} to leave them signed in elsewhere";
                            if args.len() < 2 || args.len() > 3 {
                                self.err(
                                    p,
                                    "H064",
                                    "`auth.setPassword` takes someone's id, a password, and perhaps options",
                                    Some(fix),
                                );
                            }
                            for a in args.iter().take(2) {
                                self.fit(a, &Y::Str, "what `auth.setPassword` takes");
                            }
                            if let Some(a) = args.get(2) {
                                self.fit(
                                    a,
                                    &Y::Rec(vec![("keepSessions".into(), opt(Y::Bool))]),
                                    "the options of `auth.setPassword`",
                                );
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        ("auth", "signInAs") => {
                            let fix = "auth.signInAs(userId): who made this call is now that person; auth.signInAs(userId, {second: true}) when the way they came was two factors itself (a passkey)";
                            if args.is_empty() || args.len() > 2 {
                                self.err(
                                    p,
                                    "H064",
                                    "`auth.signInAs` takes someone's id, and perhaps {second}",
                                    Some(fix),
                                );
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "what `auth.signInAs` takes");
                            }
                            if let Some(a) = args.get(1) {
                                self.fit(
                                    a,
                                    &Y::Rec(vec![("second".into(), opt(Y::Bool))]),
                                    "the options of `auth.signInAs`",
                                );
                            }
                            Y::Fail(Box::new(Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)])))
                        }
                        // Second factors: whether an account has one; who owes theirs; that it was shown.
                        ("auth", "secondFactor") => {
                            let fix = "auth.secondFactor(userId, \"totp\", true): from now on a password alone does not sign them in; false takes that kind back";
                            if args.len() != 3 {
                                self.err(
                                    p,
                                    "H064",
                                    "`auth.secondFactor` takes someone's id, the factor's kind, and yes or no",
                                    Some(fix),
                                );
                            }
                            for a in args.iter().take(2) {
                                self.fit(a, &Y::Str, "what `auth.secondFactor` takes");
                            }
                            if let Some(a) = args.get(2) {
                                self.fit(a, &Y::Bool, "whether they have a second factor of that kind");
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        ("auth", "hasSecondFactor") => {
                            self.auth_texts(
                                args,
                                1,
                                "`auth.hasSecondFactor` takes someone's id",
                                "auth.hasSecondFactor(userId): whether a password alone is not enough for them",
                                p,
                            );
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("auth", "owed" | "secondPassed" | "bearer" | "jwks" | "rotateKeys" | "secondAt") => {
                            if !args.is_empty() {
                                self.err(p, "H064", &format!("`auth.{m}` takes nothing"), None);
                            }
                            let who = Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)]);
                            Y::Fail(Box::new(match m.as_str() {
                                "owed" => opt(who),
                                "secondPassed" => who,
                                "secondAt" => Y::Num,
                                "rotateKeys" => Y::Str,
                                "jwks" => Y::Rec(vec![("keys".into(), Y::Array(Box::new(Y::Unknown)))]),
                                _ => opt(Y::Rec(vec![
                                    ("key".into(), Y::Str),
                                    ("token".into(), Y::Str),
                                    ("scopes".into(), Y::Array(Box::new(Y::Str))),
                                ])),
                            }))
                        }
                        // API keys and tokens for a program's public API.
                        ("auth", "keyMake" | "token") => {
                            let fix = if m == "keyMake" {
                                "auth.keyMake(userId, {name: \"CI\", scopes: [\"orders:read\"], days: 90})? is {id, key, prefix, …}: show `key` once"
                            } else {
                                "auth.token(userId, {scopes: [\"orders:read\"], minutes: 15})? is a token (ES256) for `Authorization: Bearer`"
                            };
                            if args.is_empty() || args.len() > 2 {
                                self.err(
                                    p,
                                    "H064",
                                    &format!("`auth.{m}` takes someone's id, and perhaps options"),
                                    Some(fix),
                                );
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, &format!("what `auth.{m}` takes"));
                            }
                            if let Some(a) = args.get(1) {
                                let opts = if m == "keyMake" {
                                    vec![
                                        ("name".into(), opt(Y::Str)),
                                        ("scopes".into(), opt(Y::Array(Box::new(Y::Str)))),
                                        ("days".into(), opt(Y::Num)),
                                    ]
                                } else {
                                    vec![
                                        ("scopes".into(), opt(Y::Array(Box::new(Y::Str)))),
                                        ("minutes".into(), opt(Y::Num)),
                                        ("aud".into(), opt(Y::Str)),
                                    ]
                                };
                                self.fit(a, &Y::Rec(opts), &format!("the options of `auth.{m}`"));
                            }
                            Y::Fail(Box::new(if m == "token" { Y::Str } else { api_key(true) }))
                        }
                        // Accounts from another system, their passwords' hashes as it kept them.
                        ("auth", "importUsers") => {
                            let fix = "auth.importUsers([{email, hash}], {verified: true})? (bcrypt, Django's pbkdf2_sha256$…; Firebase's scrypt with {email, hash, salt} and {firebase: {signerKey, saltSeparator, rounds, memCost}})";
                            if args.is_empty() || args.len() > 2 {
                                self.err(
                                    p,
                                    "H064",
                                    "`auth.importUsers` takes the people, and perhaps options",
                                    Some(fix),
                                );
                            }
                            self.each(args);
                            Y::Fail(Box::new(Y::Rec(vec![
                                ("made".into(), Y::Num),
                                (
                                    "left".into(),
                                    Y::Array(Box::new(Y::Rec(vec![("email".into(), Y::Str), ("why".into(), Y::Str)]))),
                                ),
                            ])))
                        }
                        ("auth", "keys") => {
                            self.auth_texts(
                                args,
                                1,
                                "`auth.keys` takes someone's id",
                                "auth.keys(userId): their API keys, without the secrets",
                                p,
                            );
                            Y::Fail(Box::new(Y::Array(Box::new(api_key(false)))))
                        }
                        ("auth", "keyRevoke") => {
                            self.auth_texts(
                                args,
                                2,
                                "`auth.keyRevoke` takes someone's id and the key's id",
                                "auth.keyRevoke(userId, keyId): the key is no longer good",
                                p,
                            );
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("auth", "signOutAll") => {
                            self.auth_texts(
                                args,
                                1,
                                "`auth.signOutAll` takes someone's id",
                                "auth.signOutAll(userId): every session of theirs ends",
                                p,
                            );
                            Y::Fail(Box::new(Y::None))
                        }
                        // An account with no password, made by the back end's own code; its address
                        // changed; whether that address was shown to be theirs. The back end's alone.
                        ("auth", "create") => {
                            // (`auth.create()`: an account with no address either.)
                            if !args.is_empty() {
                                self.auth_texts(
                                    args,
                                    1,
                                    "`auth.create` takes an email, or nothing",
                                    "auth.create(email): a new account with no password, {id, email}; nobody is signed in by it. auth.create(): one with no address either",
                                    p,
                                );
                            }
                            Y::Fail(Box::new(Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)])))
                        }
                        ("auth", "setEmail") => {
                            // (`auth.setEmail(userId, none)`: no address at all.)
                            let fix = "auth.setEmail(userId, email): the account's address is now that one; auth.setEmail(userId, none): it has none";
                            if args.len() != 2 {
                                self.err(p, "H064", "`auth.setEmail` takes someone's id and an email", Some(fix));
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "what an `auth` call takes");
                            }
                            if let Some(a) = args.get(1) {
                                self.fit(a, &opt(Y::Str), "what an `auth` call takes");
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        // A try at a sign-in of the program's own, counted as `auth.signIn` counts its own.
                        ("auth", "limit") => {
                            self.auth_texts(
                                args,
                                1,
                                "`auth.limit` takes what the try is for",
                                "auth.limit(key)?: a try at signing in is counted, by the caller's address and by `key` (an address, a sign-in name), as auth.signIn counts its own; over the limit it fails with kind \"limited\"",
                                p,
                            );
                            Y::Fail(Box::new(Y::None))
                        }
                        ("auth", "verified") => {
                            self.auth_texts(
                                args,
                                1,
                                "`auth.verified` takes someone's id",
                                "auth.verified(userId): whether their address was shown to be theirs",
                                p,
                            );
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("auth", "setVerified") => {
                            let fix = "auth.setVerified(userId): their address was shown to be theirs; auth.setVerified(userId, false) takes it back";
                            if args.is_empty() || args.len() > 2 {
                                self.err(
                                    p,
                                    "H064",
                                    "`auth.setVerified` takes someone's id, and perhaps yes or no",
                                    Some(fix),
                                );
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "what `auth.setVerified` takes");
                            }
                            if let Some(a) = args.get(1) {
                                self.fit(a, &Y::Bool, "whether the address is theirs");
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        // Acting as someone: `auth.as(userId, {look, minutes})` begins it (a `server fn`
                        // that says who may: `guard.rs`), `auth.asEnd()` ends it, `auth.actor()` is who is really there.
                        ("auth", "as") => {
                            let fix = "auth.as(userId): only to look, for 30 minutes; auth.as(userId, {look: false, minutes: 10}) to act";
                            if args.is_empty() || args.len() > 2 {
                                self.err(p, "H064", "`auth.as` takes someone's id, and perhaps options", Some(fix));
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "what `auth.as` takes");
                            }
                            if let Some(a) = args.get(1) {
                                self.fit(
                                    a,
                                    &Y::Rec(vec![("look".into(), opt(Y::Bool)), ("minutes".into(), opt(Y::Num))]),
                                    "the options of `auth.as`",
                                );
                            }
                            Y::Fail(Box::new(Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)])))
                        }
                        ("auth", "asEnd") => {
                            if !args.is_empty() {
                                self.err(
                                    p,
                                    "H064",
                                    "`auth.asEnd` takes nothing",
                                    Some("auth.asEnd(): back to one's own session"),
                                );
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        ("auth", "actor") => {
                            if !args.is_empty() {
                                self.err(p, "H064", "`auth.actor` takes nothing", Some("auth.actor(): who is really calling, while they act as someone; none otherwise"));
                            }
                            Y::Fail(Box::new(opt(Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)]))))
                        }
                        ("auth", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("auth has no `{m}`"),
                                Some("auth has signUp, signIn, signOut, me, owed, changePassword; and in a `server fn` find, setPassword, signInAs, signOutAll, create, setEmail, verified, setVerified, limit, secondFactor, hasSecondFactor, secondPassed, secondAt, keyMake, keys, keyRevoke, token, jwks, rotateKeys, bearer, importUsers; and for acting as someone `auth.as` and `auth.actor` there, `auth.asEnd` and `auth.acting` in a page"),
                            );
                            Y::Unknown
                        }
                        // Everything that leaves the page can fail.
                        // A record as a form: `a[b]=…` for what is inside it. Cannot fail.
                        ("net", "form") => {
                            match args {
                                [a] => {
                                    self.infer(a, None);
                                }
                                _ => {
                                    let fix = "net.form({customer: id, items: [{price: p, quantity: 1}]}) gives customer=…&items%5B0%5D%5Bprice%5D=…";
                                    self.err(p, "H064", "`net.form` takes one record", Some(fix));
                                }
                            }
                            Y::Str
                        }
                        ("net", "text") => Y::Fail(Box::new(Y::Str)),
                        ("net", "bytes") => Y::Fail(Box::new(Y::Bytes)),
                        ("fs", "text" | "bytes") => {
                            self.path_or_picked(m, args, p);
                            Y::Fail(Box::new(if m == "text" { Y::Str } else { Y::Bytes }))
                        }
                        // A file the user chooses, or none if they choose nothing.
                        ("fs", "pick" | "pickMany" | "pickFolder") => self.pick(m, args, p),
                        // The system's clipboard: the browser may say no to any of these.
                        ("clipboard", "text") => Y::Fail(Box::new(Y::Str)),
                        ("clipboard", "image") => Y::Fail(Box::new(opt(image()))),
                        ("clipboard", "put") => {
                            match args.first() {
                                Some(a) => {
                                    let t = self.infer(a, None);
                                    if !matches!(t, Y::Str | Y::Unknown) && !self.fits(&t, &image()) {
                                        let msg = format!(
                                            "`clipboard.put` takes text or a picture, and this is {}",
                                            self.show(&t)
                                        );
                                        let fix = "a sheet's picture is `paint.image(sheet)`; a file's is `img.decode(bytes)?`";
                                        self.err(self.at(a), "H064", &msg, Some(fix));
                                    }
                                }
                                None => self.err(p, "H064", "`clipboard.put` takes text or a picture", None),
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        ("clipboard", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("clipboard has no `{m}`"),
                                Some("clipboard has text, image, put"),
                            );
                            Y::Unknown
                        }
                        // Open a URL in a new tab/window (`screen.open(url): bool`) or close this tab (`screen.close()`).
                        ("screen", "open") => {
                            match args {
                                [u] => {
                                    self.fit(u, &Y::Str, "the address to open in a new tab");
                                }
                                _ => self.err(
                                    p,
                                    "H064",
                                    "`screen.open` takes one address",
                                    Some("screen.open(\"https://example.com\")"),
                                ),
                            }
                            Y::Bool
                        }
                        ("screen", "close") => {
                            if !args.is_empty() {
                                self.err(p, "H064", "`screen.close` takes no arguments", Some("screen.close()"));
                            }
                            Y::None
                        }
                        // The print dialog, and filling the screen: for the page, or for one element.
                        ("screen", "print" | "fullscreen") => {
                            if m == "fullscreen" {
                                match args.first() {
                                    Some(a) => {
                                        self.fit(a, &Y::Bool, "whether to fill the screen");
                                    }
                                    None => self.err(
                                        p,
                                        "H064",
                                        "`screen.fullscreen` takes true or false",
                                        Some(
                                            "screen.fullscreen(true), or screen.fullscreen(true, box) for one element",
                                        ),
                                    ),
                                }
                            }
                            Y::None
                        }
                        // Whether nobody has moved the pointer or pressed a key for so long.
                        ("screen", "idle") => {
                            match args {
                                [ms] => {
                                    self.fit(ms, &Y::Num, "how long, in milliseconds");
                                }
                                _ => self.err(
                                    p,
                                    "H064",
                                    "`screen.idle` takes how long, in milliseconds",
                                    Some("screen.idle(60000): true once nobody has touched the page for a minute"),
                                ),
                            }
                            Y::Bool
                        }
                        // The whole address of a path of this page.
                        ("route", "link") => {
                            match args {
                                [path] => {
                                    self.fit(path, &Y::Str, "a path of the page");
                                }
                                _ => self.err(
                                    p,
                                    "H064",
                                    "`route.link` takes a path of the page",
                                    Some("route.link(\"/join/abc\"): the address someone else opens to arrive there"),
                                ),
                            }
                            if self.server {
                                let fix = "build it from `route.origin`, which the back end has";
                                self.err(p, "H092", "`route.link` is the page's: a `server fn` has none", Some(fix));
                            }
                            Y::Str
                        }
                        // A value of the address's query, followed (`?q=oak`), and the query changed where it stands.
                        ("route", "query" | "setQuery") => {
                            let (want, what, fix) = if m == "query" {
                                (
                                    Y::Str,
                                    "the name of a value of the query",
                                    "route.query(\"q\"): the `q` of `?q=oak`, or none",
                                )
                            } else {
                                (
                                    Y::Unknown,
                                    "the values to change",
                                    "route.setQuery({q: text, page: none}): none (or \"\") takes a value away",
                                )
                            };
                            match args {
                                [a] => {
                                    if m == "setQuery"
                                        && !matches!(self.infer(a, None), Y::Rec(_) | Y::Unknown | Y::Shape(_))
                                    {
                                        self.err(
                                            p,
                                            "H064",
                                            "`route.setQuery` takes a record of the values to change",
                                            Some(fix),
                                        );
                                    } else {
                                        self.fit(a, &want, what);
                                    }
                                }
                                _ => self.err(p, "H064", &format!("`route.{m}` takes one thing: {what}"), Some(fix)),
                            }
                            if self.server {
                                let fix = "pass it in as an argument: a `server fn` has no address of a page";
                                self.err(
                                    p,
                                    "H092",
                                    &format!("`route.{m}` is the page's: a `server fn` has none"),
                                    Some(fix),
                                );
                            }
                            if m == "query" {
                                opt(Y::Str)
                            } else {
                                Y::None
                            }
                        }
                        // What stands after `#` in the address: put there (`setFragment`), or read and
                        // taken out of the address in one step (`takeFragment`).
                        ("route", "setFragment" | "takeFragment") => {
                            let fix = if m == "setFragment" {
                                "route.setFragment(\"plans\"), or route.setFragment(\"\") to take it away: the entry of the history is changed where it stands"
                            } else {
                                "let key = route.takeFragment(): what the address had after `#`, which the page took out of it as it opened; \"\" when there was none"
                            };
                            match (m.as_str(), args) {
                                ("setFragment", [a]) => {
                                    self.fit(a, &Y::Str, "the text to stand after `#`");
                                }
                                ("takeFragment", []) => {}
                                ("setFragment", _) => self.err(
                                    p,
                                    "H064",
                                    "`route.setFragment` takes one thing: the text to stand after `#`",
                                    Some(fix),
                                ),
                                _ => self.err(p, "H064", "`route.takeFragment` takes nothing", Some(fix)),
                            }
                            if self.server {
                                let fix = "what stands after `#` never reaches a back end: read it in the page, and pass on what the back end may know";
                                self.err(
                                    p,
                                    "H092",
                                    &format!("`route.{m}` is the page's: a `server fn` has none"),
                                    Some(fix),
                                );
                            }
                            if m == "setFragment" {
                                Y::None
                            } else {
                                Y::Str
                            }
                        }
                        ("route", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("route has no `{m}` to call"),
                                Some("route has link(path), query(name), setQuery({name: value}), setFragment(text), takeFragment(), and the values path, url, origin, fragment"),
                            );
                            Y::Unknown
                        }
                        ("screen", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("screen has no `{m}` to call"),
                                Some("screen has print(), fullscreen(on), idle(ms), awake(on)"),
                            );
                            Y::Unknown
                        }
                        ("desktop", "openFile") => {
                            self.each(args);
                            Y::Fail(Box::new(opt(Y::Array(Box::new(Y::Str)))))
                        }
                        ("desktop", "openFolder" | "saveFile") => {
                            self.each(args);
                            Y::Fail(Box::new(opt(Y::Str)))
                        }
                        ("desktop", "setTitle" | "setBadge" | "reveal" | "openExternal") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, &format!("what `desktop.{m}` takes"));
                            }
                            Y::None
                        }
                        ("desktop", "secretGet") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the key `desktop.secretGet` takes");
                            }
                            Y::Fail(Box::new(opt(Y::Str)))
                        }
                        ("desktop", "secretSet") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the key `desktop.secretSet` takes");
                            }
                            if let Some(b) = args.get(1) {
                                self.fit(b, &Y::Str, "the value `desktop.secretSet` takes");
                            }
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("desktop", "secretDel") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the key `desktop.secretDel` takes");
                            }
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("desktop", "tray") => {
                            self.each(args);
                            Y::None
                        }
                        ("desktop", "menu") => {
                            self.each(args);
                            Y::Fail(Box::new(opt(Y::Str)))
                        }
                        ("desktop", "hotkey") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the id `desktop.hotkey` takes");
                            }
                            if let Some(b) = args.get(1) {
                                self.fit(b, &Y::Str, "the shortcut `desktop.hotkey` takes");
                            }
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("desktop", "openWindow") => {
                            self.each(args);
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("desktop", "webView") => {
                            self.each(args);
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("desktop", "on") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the event name `desktop.on` takes");
                            }
                            if let Some(h) = args.get(1) {
                                self.infer(h, Some(&Y::Fn(vec![Y::Unknown], Box::new(Y::None))));
                            }
                            Y::None
                        }
                        ("desktop", "checkUpdate") => {
                            self.each(args);
                            Y::Fail(Box::new(opt(Y::Unknown)))
                        }
                        ("desktop", "installUpdate") => {
                            self.each(args);
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("desktop", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("desktop has no `{m}` to call"),
                                Some("desktop has openFile, openFolder, saveFile, setTitle, setBadge, reveal, openExternal, secretGet, secretSet, secretDel, tray, menu, hotkey, openWindow, webView, on, checkUpdate, installUpdate"),
                            );
                            Y::Unknown
                        }
                        ("bytes", "hex" | "base64" | "base32" | "base64url") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the text this reads");
                            }
                            Y::Fail(Box::new(Y::Bytes))
                        }
                        // New bytes: so many zeros, a list of numbers, or others end to end.
                        ("bytes", "new") => {
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &Y::Num, "the length `bytes.new` takes");
                                }
                                None => self.err(
                                    p,
                                    "H064",
                                    "`bytes.new` takes a length",
                                    Some("bytes.new(1024): that many zeros"),
                                ),
                            }
                            Y::Bytes
                        }
                        ("bytes", "of") => {
                            match args.first() {
                                Some(a) => {
                                    let fix = "bytes.of([72, 105]); so many zeros is `bytes.new(n)`";
                                    match self.infer(a, None) {
                                        Y::Array(el) if matches!(*el, Y::Num | Y::Unknown) => {}
                                        Y::Unknown => {}
                                        t => {
                                            let msg = format!(
                                                "`bytes.of` takes a list of numbers, and this is {}",
                                                self.show(&t)
                                            );
                                            self.err(self.at(a), "H064", &msg, Some(fix));
                                        }
                                    }
                                }
                                None => self.err(
                                    p,
                                    "H064",
                                    "`bytes.of` takes a list of numbers",
                                    Some("bytes.of([72, 105])"),
                                ),
                            }
                            Y::Bytes
                        }
                        ("bytes", "join") => {
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &Y::Array(Box::new(Y::Bytes)), "the list `bytes.join` takes");
                                }
                                None => self.err(
                                    p,
                                    "H064",
                                    "`bytes.join` takes a list of bytes",
                                    Some("bytes.join([head, body])"),
                                ),
                            }
                            Y::Bytes
                        }
                        // Typed numeric lists: `f64.new(n)`, `f64.of([...])`, `f64.shared(n)` (and i32, f32, u32).
                        (ns @ ("f64" | "i32" | "f32" | "u32"), "new" | "shared") => {
                            let kind = TypedKind::from_name(ns).unwrap();
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &Y::Num, &format!("the length `{ns}.{m}` takes"));
                                }
                                None => self.err(
                                    p,
                                    "H064",
                                    &format!("`{ns}.{m}` takes a length"),
                                    Some(&format!("{ns}.{m}(1024): that many zeros")),
                                ),
                            }
                            Y::TypedArray(kind)
                        }
                        (ns @ ("f64" | "i32" | "f32" | "u32"), "of") => {
                            let kind = TypedKind::from_name(ns).unwrap();
                            match args.first() {
                                Some(a) => {
                                    let fix = format!("{ns}.of([1, 2, 3]); so many zeros is `{ns}.new(n)`");
                                    match self.infer(a, None) {
                                        Y::Array(el) if matches!(*el, Y::Num | Y::Unknown) => {}
                                        Y::TypedArray(_) | Y::Bytes | Y::Unknown => {}
                                        t => {
                                            let msg = format!(
                                                "`{ns}.of` takes a list of numbers, and this is {}",
                                                self.show(&t)
                                            );
                                            self.err(self.at(a), "H064", &msg, Some(&fix));
                                        }
                                    }
                                }
                                None => self.err(
                                    p,
                                    "H064",
                                    &format!("`{ns}.of` takes a list of numbers"),
                                    Some(&format!("{ns}.of([1, 2, 3])")),
                                ),
                            }
                            Y::TypedArray(kind)
                        }
                        (ns @ ("f64" | "i32" | "f32" | "u32"), _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("`{ns}` has no `{m}`"),
                                Some(&format!("{ns} has `new(n)`, `of(list)`, `shared(n)`")),
                            );
                            Y::Unknown
                        }
                        // CBOR (RFC 8949), both ways: a value is `json`; `read` says how many bytes it took.
                        ("cbor", "decode" | "read" | "encode") => {
                            let fix = "cbor.decode(b)? is the value (json); cbor.read(b)? is {value, length}, for one at the front of more; cbor.encode(value)? is bytes";
                            if args.len() != 1 {
                                self.err(p, "H064", &format!("`cbor.{m}` takes one value"), Some(fix));
                            }
                            match args.first() {
                                Some(a) if m != "encode" => {
                                    self.fit(a, &Y::Bytes, "what `cbor` reads");
                                }
                                Some(a) => {
                                    self.infer(a, None);
                                }
                                None => {}
                            }
                            Y::Fail(Box::new(match m.as_str() {
                                "encode" => Y::Bytes,
                                "read" => Y::Rec(vec![("value".into(), Y::Unknown), ("length".into(), Y::Num)]),
                                _ => Y::Unknown,
                            }))
                        }
                        // Passkeys in the page: made, used, and whether there are any.
                        ("passkey", "create" | "get") => {
                            let fix = "passkey.create(options)? with the options a `server fn` made (passkeyRegisterBegin) or the page's own; passkey.get(options)? likewise (passkeySignInBegin)";
                            if args.len() != 1 {
                                self.err(
                                    p,
                                    "H064",
                                    &format!("`passkey.{m}` takes its options, and nothing else"),
                                    Some(fix),
                                );
                            }
                            self.each(args);
                            // (What the PRF extension gave: bytes, or none where it was not asked or not had.)
                            let prf = |made: bool| {
                                let mut fields =
                                    vec![("first".to_string(), opt(Y::Bytes)), ("second".to_string(), opt(Y::Bytes))];
                                if made {
                                    fields.insert(0, ("enabled".into(), Y::Bool));
                                }
                                ("prf".to_string(), Y::Rec(fields))
                            };
                            Y::Fail(Box::new(if m == "create" {
                                Y::Rec(vec![
                                    ("id".into(), Y::Str),
                                    ("clientData".into(), Y::Str),
                                    ("attestation".into(), Y::Str),
                                    ("transports".into(), Y::Array(Box::new(Y::Str))),
                                    ("authenticator".into(), Y::Str),
                                    ("aaguid".into(), Y::Str),
                                    ("attachment".into(), Y::Str),
                                    prf(true),
                                ])
                            } else {
                                Y::Rec(vec![
                                    ("id".into(), Y::Str),
                                    ("clientData".into(), Y::Str),
                                    ("authenticator".into(), Y::Str),
                                    ("signature".into(), Y::Str),
                                    ("userHandle".into(), Y::Str),
                                    ("attachment".into(), Y::Str),
                                    prf(false),
                                ])
                            }))
                        }
                        ("passkey", "prfSupported") => {
                            if !args.is_empty() {
                                self.err(p, "H064", "`passkey.prfSupported` takes nothing", None);
                            }
                            Y::Fail(Box::new(Y::Bool))
                        }
                        ("passkey", "supported") => {
                            if !args.is_empty() {
                                self.err(p, "H064", "`passkey.supported` takes nothing", None);
                            }
                            Y::Bool
                        }
                        ("passkey", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("passkey has no `{m}`"),
                                Some("passkey has create, get, supported, prfSupported"),
                            );
                            Y::Unknown
                        }
                        ("cbor", _) => {
                            self.err(p, "H063", &format!("cbor has no `{m}`"), Some("cbor has decode, read, encode"));
                            Y::Unknown
                        }
                        ("bytes", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("bytes has no `{m}`"),
                                Some("bytes has new, of, join, hex, base64, base32, base64url"),
                            );
                            Y::Unknown
                        }
                        ("img", "draw") => {
                            if args.len() < 3 || args.len() > 4 {
                                self.err(
                                    p,
                                    "H064",
                                    "`img.draw` takes width, height, ops, and an optional assets record",
                                    Some("img.draw(1200, 630, [{kind: \"fill\", color: \"#0f172a\"}, {kind: \"text\", text: \"Hi\", x: 64, y: 120, size: 64, color: \"#fff\"}], {sans})"),
                                );
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Num, "the width for `img.draw`");
                            }
                            if let Some(a) = args.get(1) {
                                self.fit(a, &Y::Num, "the height for `img.draw`");
                            }
                            if let Some(a) = args.get(2) {
                                self.infer(a, None);
                            }
                            if let Some(a) = args.get(3) {
                                self.infer(a, None);
                            }
                            return Y::Fail(Box::new(image()));
                        }
                        ("img", _) => {
                            // After the picture (or, for decode, the file): numbers.
                            let (most, least, out) = match m.as_str() {
                                "decode" => (1, 0, image()),
                                "png" | "bmp" => (0, 0, Y::Bytes),
                                "tiff" => (1, 0, Y::Bytes),
                                "info" => (0, 0, image_info()),
                                "frames" => {
                                    let Y::Rec(mut frame) = image() else { unreachable!() };
                                    frame.push(("delay".into(), Y::Num));
                                    (0, 0, Y::Array(Box::new(Y::Rec(frame))))
                                }
                                "convert" | "depth" => (1, 1, image()),
                                "jpeg" => (1, 0, Y::Bytes),
                                "resize" | "fit" => (2, 1, image()),
                                "crop" => (4, 4, image()),
                                "rotate" | "blur" => (1, 1, image()),
                                "mirror" | "flip" | "gray" | "invert" => (0, 0, image()),
                                "adjust" => (1, 1, image()),
                                "fill" => (4, 3, image()),
                                _ => {
                                    let fix = match m.as_str() {
                                        "grey" | "grayscale" | "greyscale" => "write `img.gray`",
                                        "scale" | "fit" => "write `img.resize`",
                                        "encode" => "write `img.png`, `img.jpeg`, `img.tiff` or `img.bmp`",
                                        "exif" | "meta" | "metadata" => "write `img.info`",
                                        "preview" | "raw" => "write `img.decode`: a raw file gives its preview",
                                        "gif" | "webp" => "img writes png, jpeg, tiff and bmp",
                                        _ => "img has decode, info, frames, png, jpeg, tiff, bmp, resize, fit, crop, rotate, mirror, flip, blur, gray, invert, adjust, fill, convert, depth, draw",
                                    };
                                    self.err(p, "H063", &format!("img has no `{m}`"), Some(fix));
                                    return Y::Unknown;
                                }
                            };
                            let first =
                                if matches!(m.as_str(), "decode" | "info" | "frames") { Y::Bytes } else { image() };
                            match args.first() {
                                Some(a) if first == Y::Bytes => {
                                    self.bytes_or_picked(a, &format!("what `img.{m}` takes"));
                                }
                                Some(a) => {
                                    self.fit(a, &first, &format!("what `img.{m}` takes"));
                                }
                                None => self.err(p, "H064", &format!("`img.{m}` takes {}", self.show(&first)), None),
                            }
                            if args.len() > 1 + most || args.len() < 1 + least {
                                let fix = match m.as_str() {
                                    "jpeg" => "img.jpeg(picture, quality): quality is 1 to 100 and may be left out (85)",
                                    "resize" => "img.resize(picture, width, height): leave one out, or give 0, to keep the shape",
                                    "fit" => "img.fit(picture, width, height): the largest that fits inside, never enlarged",
                                    "crop" => "img.crop(picture, x, y, width, height)",
                                    "rotate" => "img.rotate(picture, degrees): a multiple of 90, clockwise",
                                    "blur" => "img.blur(picture, radius)",
                                    "adjust" => "img.adjust(picture, {brightness, contrast, saturation}): each -1 to 1",
                                    "fill" => "img.fill(picture, x, y, \"#rrggbb\", tolerance): tolerance 0 to 255, 0 if left out",
                                    "decode" => "img.decode(bytes, {deep, orient, native, fit}): the choices may be left out",
                                    "tiff" => "img.tiff(picture, compress): `false` leaves it uncompressed",
                                    "convert" => "img.convert(picture, \"display-p3\"): srgb, display-p3, adobe-rgb, prophoto, or one after linear-",
                                    "depth" => "img.depth(picture, 16): 8 or 16",
                                    "info" | "frames" => "it takes the bytes of a file and nothing else",
                                    _ => "it takes the picture and nothing else",
                                };
                                self.err(
                                    p,
                                    "H064",
                                    &format!("`img.{m}` does not take {} values", args.len()),
                                    Some(fix),
                                );
                            }
                            let knobs = Y::Rec(
                                ["brightness", "contrast", "saturation"]
                                    .iter()
                                    .map(|k| (k.to_string(), opt(Y::Num)))
                                    .collect(),
                            );
                            let mut choices: Vec<(String, Type)> =
                                ["deep", "orient", "native"].iter().map(|k| (k.to_string(), opt(Y::Bool))).collect();
                            choices.push(("fit".into(), opt(Y::Num)));
                            let choices = Y::Rec(choices);
                            if let (Some(Expr::Object(fs)), "decode") = (args.get(1), m.as_str()) {
                                let zero = fs.iter().any(|(k, v)| {
                                    k == "fit"
                                        && match v {
                                            Expr::Num(n) => n.parse::<f64>().is_ok_and(|n| n < 1.0),
                                            Expr::Unary("-", _) => true,
                                            _ => false,
                                        }
                                });
                                if zero {
                                    self.err(
                                        p,
                                        "H187",
                                        "`fit` is the most pixels the picture's long side may have: 1 or more",
                                        Some("img.decode(b, {fit: 2560}); leave it out for every pixel there is"),
                                    );
                                }
                            }
                            for (i, a) in args.iter().enumerate().skip(1) {
                                self.fit(
                                    a,
                                    if m == "adjust" {
                                        &knobs
                                    } else if m == "decode" {
                                        &choices
                                    } else if m == "tiff" {
                                        &Y::Bool
                                    } else if m == "convert" || (m == "fill" && i == 3) {
                                        &Y::Str
                                    } else {
                                        &Y::Num
                                    },
                                    &format!("what `img.{m}` takes"),
                                );
                            }
                            Y::Fail(Box::new(out))
                        }
                        ("paint", _) => {
                            let n = |k: &str| (k.to_string(), opt(Y::Num));
                            let t = |k: &str| (k.to_string(), opt(Y::Str));
                            let clip = (
                                "clip".to_string(),
                                opt(Y::Rec(
                                    ["x", "y", "width", "height"].iter().map(|k| (k.to_string(), Y::Num)).collect(),
                                )),
                            );
                            let flag = |k: &str| (k.to_string(), opt(Y::Bool));
                            // How a drawing meets what is there.
                            let meets = || vec![n("opacity"), flag("erase"), t("blend"), clip.clone()];
                            let with = |own: Vec<(String, Type)>| Y::Rec(own.into_iter().chain(meets()).collect());
                            // A run of dabs: what each is cut from, and how they are laid.
                            let dabs = || vec![n("size"), n("turn"), n("round"), t("color")];
                            let brush = with(
                                vec![
                                    n("soft"),
                                    ("tip".to_string(), Y::Opt(Box::new(Y::Unknown))),
                                    n("spacing"),
                                    n("scatter"),
                                    flag("follow"),
                                ]
                                .into_iter()
                                .chain(dabs())
                                .collect(),
                            );
                            let dab = with(dabs());
                            let type_ = || {
                                vec![n("size"), n("weight"), t("font"), flag("italic"), n("spacing"), n("lineHeight")]
                            };
                            let words =
                                with(type_().into_iter().chain([t("color"), t("align"), t("baseline")]).collect());
                            let shape = with(vec![t("color"), n("size"), flag("fill"), n("radius")]);
                            let outline = with(vec![t("color"), n("size"), flag("fill"), flag("closed"), t("rule")]);
                            let part =
                                Y::Rec(["x", "y", "width", "height"].iter().map(|k| (k.to_string(), Y::Num)).collect());
                            let over = with(vec![
                                n("width"),
                                n("height"),
                                n("turn"),
                                flag("smooth"),
                                ("from".to_string(), opt(part)),
                            ]);
                            let wash = Y::Rec(vec![n("opacity"), clip.clone()]);
                            let room = Y::Rec(
                                ["width", "height", "ascent", "descent"]
                                    .iter()
                                    .map(|k| (k.to_string(), Y::Num))
                                    .collect(),
                            );
                            let stack = Y::Array(Box::new(ply()));
                            let (takes, least, out, form): (Vec<Type>, usize, Type, &str) = match m.as_str() {
                                "new" => (vec![Y::Num, Y::Num, Y::Str], 2, sheet(), "paint.new(width, height, colour): a sheet, clear unless a colour is given"),
                                "from" => (vec![image()], 1, sheet(), "paint.from(picture)"),
                                "image" => (
                                    vec![sheet(), Y::Num, Y::Num, Y::Num, Y::Num],
                                    1,
                                    image(),
                                    "paint.image(sheet): its pixels; paint.image(sheet, x, y, width, height): a part of it",
                                ),
                                "clear" => (vec![sheet(), Y::Num, Y::Num, Y::Num, Y::Num], 1, Y::None, "paint.clear(sheet), or paint.clear(sheet, x, y, width, height)"),
                                "shape" => (
                                    vec![sheet(), Y::Str, Y::Num, Y::Num, Y::Num, Y::Num, shape],
                                    6,
                                    Y::None,
                                    "paint.shape(sheet, \"rect\" | \"ellipse\" | \"line\", x0, y0, x1, y1, {color, size, fill, opacity, radius})",
                                ),
                                "gradient" => (
                                    vec![sheet(), Y::Num, Y::Num, Y::Num, Y::Num, Y::Str, Y::Str, wash],
                                    7,
                                    Y::None,
                                    "paint.gradient(sheet, x0, y0, x1, y1, \"#from\", \"#to\")",
                                ),
                                "copy" => (vec![sheet()], 1, sheet(), "paint.copy(sheet)"),
                                "put" => (
                                    vec![sheet(), Y::Unknown, Y::Num, Y::Num],
                                    2,
                                    Y::None,
                                    "paint.put(sheet, picture or sheet): replaces what is on it; with x, y: only where it lands",
                                ),
                                "drop" => (vec![sheet()], 1, Y::None, "paint.drop(sheet)"),
                                "line" => (
                                    vec![sheet(), Y::Num, Y::Num, Y::Num, Y::Num, brush],
                                    5,
                                    Y::None,
                                    "paint.line(sheet, x0, y0, x1, y1, {color, size, soft, opacity, erase, tip, spacing})",
                                ),
                                "text" => (vec![sheet(), Y::Str, Y::Num, Y::Num, words], 4, Y::None, "paint.text(sheet, words, x, y, {color, size, weight, font, italic, align})"),
                                "path" => (
                                    vec![sheet(), Y::Unknown, outline],
                                    2,
                                    Y::None,
                                    "paint.path(sheet, [[x, y], [x, y], [c1x, c1y, c2x, c2y, x, y] …], {color, size, fill, closed, opacity})",
                                ),
                                "draw" => (
                                    vec![sheet(), Y::Unknown, Y::Num, Y::Num, over],
                                    2,
                                    Y::None,
                                    "paint.draw(sheet, picture or sheet or layers, x, y, {width, height, turn, opacity, blend}): drawn over what is there",
                                ),
                                "stamp" => (
                                    vec![sheet(), Y::Unknown, Y::Num, Y::Num, dab],
                                    4,
                                    Y::None,
                                    "paint.stamp(sheet, tip, x, y, {size, turn, round, color, opacity, erase}): one dab of a picture or a sheet",
                                ),
                                "measure" => (vec![Y::Str, Y::Rec(type_())], 1, room, "paint.measure(words, {size, weight, font, italic, spacing, lineHeight}): their {width, height, ascent, descent}"),
                                "flat" => (vec![stack, Y::Num, Y::Num], 3, image(), "paint.flat(layers, width, height): the layers as one picture"),
                                "color" => (vec![stack, Y::Num, Y::Num], 3, Y::Str, "paint.color(layers, x, y): \"#rrggbb\" there"),
                                _ => {
                                    let fix = "paint has new, from, image, copy, put, draw, clear, drop, line, stamp, shape, path, gradient, text, measure, flat, color";
                                    self.err(p, "H063", &format!("paint has no `{m}`"), Some(fix));
                                    return Y::Unknown;
                                }
                            };
                            if args.len() < least || args.len() > takes.len() {
                                self.err(
                                    p,
                                    "H064",
                                    &format!("`paint.{m}` does not take {} values", args.len()),
                                    Some(form),
                                );
                            }
                            for (a, t) in args.iter().zip(&takes) {
                                self.fit(a, t, &format!("what `paint.{m}` takes"));
                            }
                            out
                        }
                        // Waits that long, and does nothing else: a poll's pause between two asks.
                        ("time", "sleep") => {
                            match args {
                                [a] => {
                                    self.fit(a, &Y::Num, "how long `time.sleep` waits, in milliseconds");
                                }
                                _ => self.err(
                                    p,
                                    "H064",
                                    "`time.sleep` takes how long, in milliseconds",
                                    Some("time.sleep(2000)"),
                                ),
                            }
                            Y::None
                        }
                        ("time", _) => self.time_call(m, args, p),
                        ("fmt", _) => self.fmt_call(m, args, p),
                        ("words", "choose") => {
                            match args {
                                [a] => {
                                    self.fit(a, &Y::Str, "the language to show the app's words in");
                                }
                                _ => {
                                    self.err(p, "H248", "`words.choose` takes the language: words.choose(\"de\")", None)
                                }
                            }
                            if crate::words::TABLE.with(|t| t.borrow().is_none()) {
                                self.err(
                                    p,
                                    "H248",
                                    "`words.choose` chooses among the app's own words, and it has none",
                                    Some("words \"en\" … words \"de\" …"),
                                );
                            }
                            if self.server {
                                self.err(p, "H248", "`words.choose` is the page's: the language is the reader's", None);
                            }
                            Y::None
                        }
                        ("notify", "ask") => Y::Fail(Box::new(Y::Bool)),
                        // With a back end: this device signed up for the signed-in person's notifications.
                        // (`{kind: "phone"}` says what this device is, where the page knows better than the browser.)
                        ("notify", "enable") => {
                            let fix = "notify.enable(): the device is a \"phone\" or a \"desk\" by what its browser says; notify.enable({kind: \"phone\"}) says so itself";
                            if args.len() > 1 {
                                self.err(p, "H064", "`notify.enable` takes nothing, or what this device is", Some(fix));
                            }
                            if let Some(a) = args.first() {
                                self.fit(
                                    a,
                                    &Y::Rec(vec![("kind".into(), opt(Y::Str))]),
                                    "what `notify.enable` is told",
                                );
                                if let Expr::Object(fs) = a {
                                    for (k, v) in fs {
                                        if let ("kind", Expr::Str(s)) = (k.as_str(), v) {
                                            if s != "desk" && s != "phone" {
                                                let msg =
                                                    format!("`kind: \"{s}\"`: a device is a \"desk\" or a \"phone\"");
                                                self.err(p, "H064", &msg, Some(fix));
                                            }
                                        }
                                    }
                                }
                            }
                            Y::Fail(Box::new(Y::Bool))
                        }
                        // What the browser holds ("granted", "denied", "default"), followed; and what this device is.
                        ("notify", "allowed" | "kind") => {
                            if !args.is_empty() {
                                self.err(p, "H064", &format!("`notify.{m}` takes nothing"), None);
                            }
                            Y::Str
                        }
                        // The signed-in person's devices (in a `server fn`: anyone's, by their id).
                        ("notify", "devices") => {
                            if args.len() > usize::from(self.server) {
                                let msg = if self.server {
                                    "`notify.devices` takes whose they are (their id), or nothing: the caller's"
                                } else {
                                    "in the page `notify.devices` takes nothing: they are the signed-in person's"
                                };
                                self.err(p, "H064", msg, None);
                            }
                            Y::Fail(Box::new(Y::Array(Box::new(Y::Rec(vec![
                                ("id".into(), Y::Str),
                                ("kind".into(), Y::Str),
                                ("here".into(), Y::Bool),
                            ])))))
                        }
                        ("notify", "disable") => {
                            if !args.is_empty() {
                                self.err(
                                    p,
                                    "H064",
                                    "`notify.disable` takes nothing: it is this device that is signed off",
                                    None,
                                );
                            }
                            Y::Fail(Box::new(Y::Bool))
                        }
                        // The back end's: a notification to a person, by their id.
                        ("notify", "send") => {
                            let fix = "notify.send(userId, {title, body, url}, {data: {why: \"mention\"}, only: \"desk\", tag: \"dm-7\", silent: true, renotify: true})";
                            if args.len() < 2 || args.len() > 3 {
                                self.err(
                                    p,
                                    "H064",
                                    "`notify.send` takes who it is for (their id) and {title, body, url}",
                                    Some(fix),
                                );
                            }
                            if let Some(a) = args.get(2) {
                                let how = Y::Rec(vec![
                                    ("data".into(), Y::Opt(Box::new(Y::Unknown))),
                                    ("only".into(), Y::Opt(Box::new(Y::Unknown))),
                                    ("tag".into(), opt(Y::Str)),
                                    ("silent".into(), opt(Y::Bool)),
                                    ("renotify".into(), opt(Y::Bool)),
                                ]);
                                self.fit(a, &how, "how `notify.send` sends");
                                if let Expr::Object(fs) = a {
                                    for (k, v) in fs {
                                        if k != "only" {
                                            continue;
                                        }
                                        // Which devices: the desks, the phones, or these (by their ids).
                                        let only = self.infer(v, None);
                                        let named = matches!(v, Expr::Str(s) if s == "desk" || s == "phone");
                                        let fits = match &only {
                                            Y::Str => named || !matches!(v, Expr::Str(_)),
                                            Y::Array(of) => matches!(**of, Y::Str | Y::Unknown),
                                            Y::Unknown => true,
                                            _ => false,
                                        };
                                        if !fits {
                                            let msg = "`only` is \"desk\", \"phone\", or a list of device ids (as `notify.devices` gives them)";
                                            self.err(self.at(v), "H064", msg, Some(fix));
                                        }
                                    }
                                }
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        ("notify", "inbox") => Y::Fail(Box::new(Y::Array(Box::new(Y::Rec(vec![
                            ("id".into(), Y::Num),
                            ("title".into(), Y::Str),
                            ("body".into(), Y::Str),
                            ("url".into(), Y::Str),
                            ("at".into(), Y::Num),
                            ("read".into(), Y::Bool),
                            ("data".into(), Y::Unknown),
                        ]))))),
                        ("notify", "read") => Y::Fail(Box::new(Y::None)),
                        ("notify", "show") => {
                            if args.is_empty() || args.len() > 3 {
                                self.err(p, "H064", "`notify.show` takes a title, and a line under it if wanted", Some("notify.show(\"Ada\", \"lunch?\"), and how it is shown: notify.show(\"Ada\", \"calling\", {actions: [{id: \"answer\", title: \"Answer\"}], data: {room: \"r1\"}, tag: \"call\"})"));
                            }
                            for a in args.iter().take(2) {
                                self.fit(a, &Y::Str, "what `notify.show` says");
                            }
                            // How it is shown, and what a press on it hands `on notify.opened`.
                            if let Some(a) = args.get(2) {
                                let how = Y::Rec(vec![
                                    ("id".into(), opt(Y::Num)),
                                    ("url".into(), opt(Y::Str)),
                                    ("data".into(), Y::Opt(Box::new(Y::Unknown))),
                                    ("tag".into(), opt(Y::Str)),
                                    ("silent".into(), opt(Y::Bool)),
                                    ("renotify".into(), opt(Y::Bool)),
                                    ("sticky".into(), opt(Y::Bool)),
                                    (
                                        "actions".into(),
                                        opt(Y::Array(Box::new(Y::Rec(vec![
                                            ("id".into(), Y::Str),
                                            ("title".into(), Y::Str),
                                        ])))),
                                    ),
                                ]);
                                self.fit(a, &how, "how `notify.show` shows it");
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        ("push", "subscribe") => {
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &Y::Str, "the server's public key (VAPID, base64url)");
                                }
                                None => self.err(p, "H064", "`push.subscribe` takes the server's public key", Some("push.subscribe(key): what comes back is what the server needs to send to this device")),
                            }
                            Y::Fail(Box::new(Y::Unknown))
                        }
                        ("push", "unsubscribe") => Y::Fail(Box::new(Y::None)),
                        // Speech and the microphones (the browser's own).
                        ("speech", "listen") => {
                            for a in args {
                                self.fit(a, &Y::Str, "the language `speech.listen` hears, as \"en-US\"");
                            }
                            Y::Fail(Box::new(Y::Str))
                        }
                        ("speech", "say") => {
                            for a in args {
                                self.fit(a, &Y::Str, "what `speech.say` says");
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        ("mic", "list") => Y::Fail(Box::new(Y::Array(Box::new(Y::Unknown)))),
                        // The microphone recorded into bytes, or only measured.
                        ("mic", "record" | "meter") => {
                            let takes = if m == "record" {
                                Y::Rec(vec![
                                    ("levels".into(), opt(Y::Bool)),
                                    ("mime".into(), opt(Y::Str)),
                                    ("mic".into(), opt(Y::Str)),
                                ])
                            } else {
                                Y::Rec(vec![("mic".into(), opt(Y::Str))])
                            };
                            if args.len() > 1 {
                                let fix = if m == "record" {
                                    "mic.record({levels: true})?: then `.pause()`, `.resume()`, and `.stop()?` for {bytes, type, length, peaks}"
                                } else {
                                    "mic.meter()?: its `.level` follows the microphone until `.stop()`"
                                };
                                self.err(p, "H064", &format!("`mic.{m}` takes its options, or nothing"), Some(fix));
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &takes, &format!("the options of `mic.{m}`"));
                            }
                            Y::Fail(Box::new(if m == "record" { recording() } else { meter() }))
                        }
                        // Calls: a room joined, and the devices there are to choose from.
                        ("rtc", "join") => {
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &Y::Str, "the room `rtc.join` joins");
                                }
                                None => {
                                    let fix = "rtc.join(room, {audio: true, video: false})?";
                                    self.err(p, "H064", "`rtc.join` takes a room, and what to bring", Some(fix));
                                }
                            }
                            if let Some(a) = args.get(1) {
                                self.fit(a, &call_options(), "what `rtc.join` brings");
                            }
                            Y::Fail(Box::new(call()))
                        }
                        ("rtc", "devices") => {
                            let some =
                                || Y::Array(Box::new(Y::Rec(vec![("id".into(), Y::Str), ("label".into(), Y::Str)])));
                            let all =
                                vec![("mics".into(), some()), ("cameras".into(), some()), ("speakers".into(), some())];
                            Y::Fail(Box::new(Y::Rec(all)))
                        }
                        // The calls offered to this page's person, and one turned down.
                        ("rtc", "rings") => {
                            if !args.is_empty() {
                                self.err(p, "H064", "`rtc.rings()` takes nothing", Some("rtc.rings()"));
                            }
                            let one = vec![
                                ("id".into(), Y::Str),
                                ("room".into(), Y::Str),
                                ("from".into(), opt(Y::Str)),
                                ("name".into(), Y::Str),
                                ("at".into(), Y::Num),
                            ];
                            Y::Array(Box::new(Y::Rec(one)))
                        }
                        ("rtc", "decline") => {
                            match args.first() {
                                Some(a) if args.len() == 1 => {
                                    self.fit(a, &Y::Str, "the ring `rtc.decline` turns down");
                                }
                                _ => {
                                    self.err(
                                        p,
                                        "H064",
                                        "`rtc.decline` takes the id of a ring",
                                        Some("rtc.decline(r.id)"),
                                    );
                                }
                            }
                            Y::None
                        }
                        ("rtc", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("rtc has no `{m}`"),
                                Some("rtc has join, devices, rings, decline"),
                            );
                            Y::Unknown
                        }
                        // A sound with no element: bytes, an address, or one of the tones.
                        ("sound", "play") => {
                            let fix = "sound.play(\"ping\"), sound.play(clip.bytes, {volume: 0.5}), sound.play(\"ring\", {loop: true, id: \"call\"}): {played, why}";
                            match args.first() {
                                Some(a) => {
                                    let t = self.infer(a, None);
                                    if !matches!(strip(&t), Y::Str | Y::Bytes | Y::Unknown) {
                                        let msg = format!(
                                            "`sound.play` takes bytes, an address or a tone's name, and this is {}",
                                            self.show(&t)
                                        );
                                        self.err(self.at(a), "H064", &msg, Some(fix));
                                    }
                                    // (A word that is no address is one of the tones.)
                                    if let Expr::Str(s) = a {
                                        if !s.contains(['/', '.', ':']) && !SOUNDS.contains(&s.as_str()) {
                                            let msg = format!("there is no tone `{s}`");
                                            let near = near(s, SOUNDS.iter().copied());
                                            let has = format!(
                                                "the tones are {}; anything else is an address: asset(\"{s}.mp3\")",
                                                SOUNDS.join(", ")
                                            );
                                            self.err(self.at(a), "H064", &msg, near.as_deref().or(Some(&has)));
                                        }
                                    }
                                }
                                None => self.err(p, "H064", "`sound.play` takes what to play", Some(fix)),
                            }
                            if let Some(a) = args.get(1) {
                                let how = Y::Rec(vec![
                                    ("volume".into(), opt(Y::Num)),
                                    ("loop".into(), opt(Y::Bool)),
                                    ("id".into(), opt(Y::Str)),
                                ]);
                                self.fit(a, &how, "the options of `sound.play`");
                            }
                            if args.len() > 2 {
                                self.err(p, "H064", "`sound.play` takes what to play, and its options", Some(fix));
                            }
                            Y::Rec(vec![("played".into(), Y::Bool), ("why".into(), Y::Str)])
                        }
                        ("sound", "stop") => {
                            if args.len() > 1 {
                                self.err(
                                    p,
                                    "H064",
                                    "`sound.stop` takes an id, or nothing",
                                    Some("sound.stop(\"call\"): the one played with that id; sound.stop(): every one"),
                                );
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the id `sound.stop` takes");
                            }
                            Y::None
                        }
                        ("sound", _) => {
                            self.err(p, "H063", &format!("sound has no `{m}`"), Some(SOUND_HAS));
                            Y::Unknown
                        }
                        ("speech" | "mic", _) => {
                            let fix =
                                if g == "speech" { "speech has listen, say" } else { "mic has list, record, meter" };
                            self.err(p, "H063", &format!("{g} has no `{m}`"), Some(fix));
                            Y::Unknown
                        }
                        ("notify" | "push", _) => {
                            let fix = if g == "notify" {
                                "notify has ask, show, allowed, kind; with a back end enable, disable, devices, inbox, read, and send in a `server fn`"
                            } else {
                                "push has subscribe, unsubscribe"
                            };
                            self.err(p, "H063", &format!("{g} has no `{m}`"), Some(fix));
                            Y::Unknown
                        }
                        ("scan", "read") => {
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &image(), "the picture `scan.read` takes");
                                }
                                None => self.err(
                                    p,
                                    "H064",
                                    "`scan.read` takes a picture",
                                    Some("scan.read(cam.shot()?) or scan.read(img.decode(bytes)?)"),
                                ),
                            }
                            if let Some(a) = args.get(1) {
                                self.fit(a, &Y::Rec(vec![("native".into(), opt(Y::Bool))]), "how `scan.read` reads");
                            }
                            Y::Fail(Box::new(Y::Array(Box::new(code()))))
                        }
                        ("scan", _) => {
                            self.err(p, "H063", &format!("scan has no `{m}`"), Some("scan has read"));
                            Y::Unknown
                        }
                        ("cam", "shot") => Y::Fail(Box::new(image())),
                        ("cam", _) => {
                            self.err(p, "H063", &format!("cam has no `{m}`"), Some("cam has shot() and `cam.error`"));
                            Y::Unknown
                        }
                        ("sql", _) => {
                            let (takes, out, form): (Vec<Type>, Type, &str) = match m.as_str() {
                                "open" => (
                                    vec![Y::Str],
                                    database(),
                                    "sql.open(\"name\"): the database of that name, kept in the site's private files",
                                ),
                                "load" => (
                                    vec![Y::Bytes],
                                    database(),
                                    "sql.load(bytes): a database from a .sqlite file's bytes, in memory",
                                ),
                                "run" => (
                                    vec![database(), Y::Str, Y::Unknown],
                                    Y::Unknown,
                                    "sql.run(db, \"select …\", [values]): its rows",
                                ),
                                "batch" => (
                                    vec![database(), Y::Unknown],
                                    Y::Unknown,
                                    "sql.batch(db, [[\"insert …\", [values]], …]): all of them, or none",
                                ),
                                "bytes" => (vec![database()], Y::Bytes, "sql.bytes(db): it as a .sqlite file"),
                                "close" => (vec![database()], Y::None, "sql.close(db)"),
                                "version" => (vec![], Y::Str, "sql.version()"),
                                _ => {
                                    self.err(
                                        p,
                                        "H063",
                                        &format!("sql has no `{m}`"),
                                        Some("sql has open, load, run, batch, bytes, close, version"),
                                    );
                                    return Y::Unknown;
                                }
                            };
                            let least = if m == "run" { 2 } else { takes.len() };
                            if args.len() < least || args.len() > takes.len() {
                                self.err(p, "H064", &format!("`sql.{m}` is called another way"), Some(form));
                            }
                            for (a, t) in args.iter().zip(takes) {
                                if !matches!(t, Y::Unknown) {
                                    self.fit(a, &t, "what this takes");
                                }
                            }
                            Y::Fail(Box::new(out))
                        }
                        ("aud", "open") => {
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &Y::Bytes, "the file `aud.open` takes");
                                }
                                None => self.err(p, "H064", "`aud.open` takes the bytes of a sound file", None),
                            }
                            Y::Fail(Box::new(sound()))
                        }
                        ("aud", "wave") => {
                            if args.len() != 3 {
                                self.err(
                                    p,
                                    "H064",
                                    "`aud.wave` takes a sound, a width and a height",
                                    Some("aud.wave(sound, width, height): it drawn white on clear"),
                                );
                            }
                            for (a, t) in args.iter().zip([sound(), Y::Num, Y::Num]) {
                                self.fit(a, &t, "what `aud.wave` takes");
                            }
                            Y::Fail(Box::new(image()))
                        }
                        ("aud", _) => {
                            self.err(p, "H063", &format!("aud has no `{m}`"), Some("aud has open, wave"));
                            Y::Unknown
                        }
                        ("vid", _) => {
                            let (first, rest, least, out, form): (Type, Vec<Type>, usize, Type, &str) = match m.as_str() {
                                "open" => (Y::Bytes, vec![], 0, video(), "vid.open(bytes): an MP4 or MOV file"),
                                "frame" => (
                                    video(),
                                    vec![Y::Num, Y::Num],
                                    1,
                                    image(),
                                    "vid.frame(video, seconds, width): the picture then; leave width out for full size",
                                ),
                                "strip" => (
                                    video(),
                                    vec![Y::Num, Y::Num],
                                    2,
                                    image(),
                                    "vid.strip(video, count, height): that many pictures side by side, the key frame nearest before each even step",
                                ),
                                "wave" => (
                                    video(),
                                    vec![Y::Num, Y::Num],
                                    2,
                                    image(),
                                    "vid.wave(video, width, height): its sound, drawn white on clear",
                                ),
                                "export" => {
                                    let n = |k: &str| (k.to_string(), opt(Y::Num));
                                    let over = ("layers".to_string(), opt(Y::Array(Box::new(layer()))));
                                    let under = ("sounds".to_string(), opt(Y::Array(Box::new(track()))));
                                    let how = Y::Rec(vec![n("width"), n("height"), n("fps"), n("bitrate"), over, under]);
                                    (
                                        Y::Array(Box::new(clip())),
                                        vec![how],
                                        0,
                                        Y::Bytes,
                                        "vid.export(clips, {layers, width, height, fps, bitrate}): clips are {src, from, to}; an MP4",
                                    )
                                }
                                "close" => (video(), vec![], 0, Y::None, "vid.close(video)"),
                                _ => {
                                    let fix = match m.as_str() {
                                        "load" | "decode" | "read" => "write `vid.open`",
                                        "thumbnail" | "thumb" | "poster" => "write `vid.frame`",
                                        "render" | "encode" | "save" => "write `vid.export`",
                                        _ => "vid has open, frame, strip, wave, export, close, `vid.progress` and `vid.levels`",
                                    };
                                    self.err(p, "H063", &format!("vid has no `{m}`"), Some(fix));
                                    return Y::Unknown;
                                }
                            };
                            if args.is_empty() || args.len() > 1 + rest.len() || args.len() < 1 + least {
                                let msg = format!(
                                    "`vid.{m}` does not take {} value{}",
                                    args.len(),
                                    if args.len() == 1 { "" } else { "s" }
                                );
                                self.err(p, "H064", &msg, Some(form));
                            }
                            for (a, t) in args.iter().zip(std::iter::once(&first).chain(&rest)) {
                                self.fit(a, t, &format!("what `vid.{m}` takes"));
                            }
                            if m == "close" {
                                Y::None
                            } else {
                                Y::Fail(Box::new(out))
                            }
                        }
                        ("csv", _) => self.csv_call(m, args, p),
                        ("xlsx", _) => self.xlsx_call(m, args, p),
                        ("zip", "gzip" | "deflate" | "zlib") => {
                            self.data_arg(args.first(), &format!("`zip.{m}`"), p);
                            Y::Fail(Box::new(Y::Bytes))
                        }
                        ("zip", "gunzip" | "inflate" | "unzlib" | "unpack") => {
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &Y::Bytes, &format!("what `zip.{m}` takes"));
                                }
                                None => self.err(p, "H064", &format!("`zip.{m}` takes bytes"), None),
                            }
                            let file = Y::Rec(vec![("name".into(), Y::Str), ("data".into(), Y::Bytes)]);
                            Y::Fail(Box::new(if m == "unpack" { Y::Array(Box::new(file)) } else { Y::Bytes }))
                        }
                        ("zip", "pack") => {
                            // `data` is text or bytes: the one place a field takes either.
                            let file = Y::Rec(vec![("name".into(), Y::Str), ("data".into(), Y::Unknown)]);
                            match args.first() {
                                Some(a) => {
                                    self.fit(a, &Y::Array(Box::new(file)), "the files `zip.pack` takes");
                                }
                                None => self.err(p, "H064", "`zip.pack` takes a list of {name, data}", None),
                            }
                            Y::Fail(Box::new(Y::Bytes))
                        }
                        ("zip", _) => {
                            let fix = "zip has gzip, gunzip, deflate, inflate, zlib, unzlib, pack, unpack; and for large files entries, open, gunzipStream";
                            self.err(p, "H063", &format!("zip has no `{m}`"), Some(fix));
                            Y::Unknown
                        }
                        ("db", "keys") | ("fs", "list") => Y::Fail(Box::new(Y::Array(Box::new(Y::Str)))),
                        ("net", "get" | "post" | "put" | "del") | ("db", "get" | "all") => {
                            Y::Fail(Box::new(Y::Unknown))
                        }
                        ("db", "persist" | "persisted" | "room") => {
                            if !args.is_empty() {
                                self.err(p, "H064", &format!("`db.{m}` takes nothing"), None);
                            }
                            Y::Fail(Box::new(if m == "room" {
                                Y::Rec(vec![("used".into(), Y::Num), ("left".into(), Y::Num)])
                            } else {
                                Y::Bool
                            }))
                        }
                        ("db", "set" | "del") | ("fs", "write" | "del" | "save") => Y::Fail(Box::new(Y::None)),
                        ("crypto", "argon2id" | "hash") => {
                            for a in args.iter().take(if m == "hash" { 1 } else { 2 }) {
                                self.data_arg(Some(a), &format!("`crypto.{m}`"), p);
                            }
                            let need = if m == "hash" { 1 } else { 2 };
                            if args.len() < need {
                                let msg = format!(
                                    "`crypto.{m}` takes {}",
                                    if need == 1 { "a text" } else { "a password and a salt" }
                                );
                                self.err(p, "H064", &msg, None);
                            }
                            if m == "hash" {
                                self.hash_kind(args.get(1), "crypto.hash(data, \"sha512\")", p, true);
                                // (A SHAKE's length, BLAKE2b's length and key: only where that hash is written out.)
                                let more = matches!(args.get(1), Some(Expr::Str(k)) if matches!(k.as_str(), "shake128" | "shake256" | "blake2b"));
                                if let (true, Some(how)) = (more, args.get(2)) {
                                    let t = Y::Rec(vec![
                                        ("length".into(), opt(Y::Num)),
                                        ("key".into(), Y::Opt(Box::new(Y::Unknown))),
                                    ]);
                                    self.fit(how, &t, "how `crypto.hash` is made");
                                }
                                if args.len() > if more { 3 } else { 2 } {
                                    self.err(p, "H064", "`crypto.hash` takes a text or bytes, and which hash", None);
                                }
                                Y::Fail(Box::new(Y::Str))
                            } else {
                                // (Hex, or bytes where its options say `bytes: true`: types/keys.rs.)
                                Y::Fail(Box::new(self.argon2_gives(args.get(2), p)))
                            }
                        }
                        // A keyed hash (RFC 2104), as bytes: `.hex()` writes it out.
                        ("crypto", "hmac") => {
                            let fix = "crypto.hmac(key, data)?.hex(): SHA-256 unless a third value says \"sha1\", \"sha384\" or \"sha512\"";
                            if args.len() < 2 || args.len() > 3 {
                                self.err(p, "H064", "`crypto.hmac` takes a key and what to sign", Some(fix));
                            }
                            for a in args.iter().take(2) {
                                self.data_arg(Some(a), "`crypto.hmac`", p);
                            }
                            self.hash_kind(args.get(2), fix, p, false);
                            Y::Fail(Box::new(Y::Bytes))
                        }
                        // The same or not, in a time that does not say where they differ.
                        ("crypto", "equal") => {
                            if args.len() != 2 {
                                let fix = "crypto.equal(sent, crypto.hmac(secret, body)?.hex())";
                                self.err(p, "H064", "`crypto.equal` takes two texts, or two byte arrays", Some(fix));
                            }
                            for a in args.iter().take(2) {
                                self.data_arg(Some(a), "`crypto.equal`", p);
                            }
                            Y::Bool
                        }
                        // A signature with a key pair: `crypto.sign(privateKey, data, {alg})` is bytes,
                        // `crypto.verify(publicKey, data, signature, {alg})` a bool. A key is PEM text or a JWK.
                        ("crypto", "sign" | "verify") => {
                            let fix = "crypto.sign(privateKey, data, {alg: \"ES256\"})? is the signature's bytes; crypto.verify(publicKey, data, signature, {alg: \"ES256\"})? is a bool. alg: \"RS256\", \"RS384\", \"RS512\", \"PS256\", \"ES256\", \"ES384\", \"EdDSA\", or \"RS1\" to check only; {der: true} for an ECDSA signature in DER";
                            let n = if m == "sign" { 3 } else { 4 };
                            if args.len() != n {
                                let msg = if m == "sign" {
                                    "`crypto.sign` takes a private key, what to sign, and {alg}"
                                } else {
                                    "`crypto.verify` takes a public key, what was signed, the signature, and {alg}"
                                };
                                self.err(p, "H064", msg, Some(fix));
                            }
                            for a in args.iter().skip(1).take(n - 2) {
                                self.data_arg(Some(a), &format!("`crypto.{m}`"), p);
                            }
                            if let Some(a) = args.get(n - 1) {
                                self.fit(
                                    a,
                                    &Y::Rec(vec![("alg".into(), Y::Str), ("der".into(), opt(Y::Bool))]),
                                    &format!("the options of `crypto.{m}`"),
                                );
                                self.sign_alg(a, &format!("crypto.{m}"), false, fix, p);
                            }
                            Y::Fail(Box::new(if m == "sign" { Y::Bytes } else { Y::Bool }))
                        }
                        // A new key pair, as two JWKs with the public one's thumbprint for a `kid`.
                        ("crypto", "keyPair") => {
                            let fix = "crypto.keyPair(\"ES256\")? is {private, public, kid}: keep `private` in a secret or a sealed row, publish `public`";
                            if args.len() != 1 {
                                self.err(p, "H064", "`crypto.keyPair` takes the alg the pair is for", Some(fix));
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the alg");
                                if let Expr::Str(alg) = a {
                                    if !matches!(
                                        alg.as_str(),
                                        "RS256" | "RS384" | "RS512" | "PS256" | "ES256" | "ES384" | "EdDSA"
                                    ) {
                                        self.err(
                                            p,
                                            "H064",
                                            &format!("`crypto.keyPair` has no alg \"{alg}\""),
                                            Some(fix),
                                        );
                                    }
                                }
                            }
                            Y::Fail(Box::new(Y::Rec(vec![
                                ("private".into(), Y::Unknown),
                                ("public".into(), Y::Unknown),
                                ("kid".into(), Y::Str),
                            ])))
                        }
                        // A certificate read (X.509), whole: nothing about it is checked
                        // (`crypto.cert.chain` checks one up to a root).
                        ("crypto", "cert") => {
                            if args.len() != 1 {
                                self.err(p, "H064", "`crypto.cert` takes a certificate in PEM, or its DER", Some("crypto.cert(pem)? is {publicKey, subject, issuer, notBefore, notAfter, serial, sha1, sha256, tbs, signature, sigAlg, ca, pathLen, keyUsage, aaguid, …}"));
                            }
                            if let Some(a) = args.first() {
                                let t = self.infer(a, None);
                                if !matches!(t, Y::Str | Y::Bytes | Y::Unknown) {
                                    self.fit(a, &Y::Str, "the certificate");
                                }
                            }
                            Y::Fail(Box::new(cert_type()))
                        }
                        ("crypto", "thumbprint") => {
                            if args.len() != 1 {
                                self.err(
                                    p,
                                    "H064",
                                    "`crypto.thumbprint` takes a public key, as a JWK",
                                    Some("crypto.thumbprint(jwk)? is its RFC 7638 thumbprint, in base64url"),
                                );
                            }
                            self.each(args);
                            Y::Fail(Box::new(Y::Str))
                        }
                        // Sealed with a key the back end keeps (AES-256-GCM): what is kept and must not be read.
                        ("crypto", "seal" | "open") => {
                            let fix = "crypto.seal(secret(\"KEY\"), text, {aad: row})? is bytes; crypto.open(secret(\"KEY\"), sealed, {aad: row})? the bytes that were sealed (.text() for a text)";
                            if args.len() < 2 || args.len() > 3 {
                                self.err(
                                    p,
                                    "H064",
                                    &format!(
                                        "`crypto.{m}` takes a key, {}, and perhaps {{aad}}",
                                        if m == "seal" { "what to seal" } else { "what was sealed" }
                                    ),
                                    Some(fix),
                                );
                            }
                            for a in args.iter().take(2) {
                                self.data_arg(Some(a), &format!("`crypto.{m}`"), p);
                            }
                            if let Some(a) = args.get(2) {
                                self.fit(
                                    a,
                                    &Y::Rec(vec![("aad".into(), opt(Y::Str))]),
                                    &format!("the options of `crypto.{m}`"),
                                );
                            }
                            Y::Fail(Box::new(Y::Bytes))
                        }
                        ("crypto", "crc32") => {
                            if args.len() != 1 {
                                self.err(p, "H064", "`crypto.crc32` takes bytes or a text", None);
                            }
                            self.data_arg(args.first(), "`crypto.crc32`", p);
                            Y::Num
                        }
                        ("crypto", "random") => Y::Str,
                        ("crypto", "randomBytes" | "pow") => self.keys_plain(m, args, p),
                        ("crypto", "hkdf") => self.hkdf_call(args, p),
                        ("crypto", "reveal") => self.reveal_call(args, p),
                        // An element held through `ref=`: where it is scrolled to, how big it and its content are.
                        // Text to a tree: {kind, value, from, to, text, children}, or its leaves in order.
                        ("syntax", "parse" | "grammar") => Y::Fail(Box::new(Y::Unknown)),
                        ("syntax", "tokens") => Y::Fail(Box::new(Y::Array(Box::new(Y::Rec(vec![
                            ("kind".into(), Y::Str),
                            ("text".into(), Y::Str),
                        ]))))),
                        ("syntax", "lines") => Y::Fail(Box::new(Y::Array(Box::new(Y::Array(Box::new(Y::Rec(vec![
                            ("kind".into(), Y::Str),
                            ("text".into(), Y::Str),
                        ]))))))),
                        ("syntax", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("syntax has no `{m}`"),
                                Some("syntax has parse, tokens, lines, grammar"),
                            );
                            Y::Unknown
                        }
                        // A font file: its facts, a line of text laid out, outlines, what a writer embeds.
                        ("font", _) => {
                            let on = |k: &str, t: Type| (k.to_string(), opt(t));
                            let how = Y::Rec(vec![
                                on("size", Y::Num),
                                on("tracking", Y::Num),
                                on("kerning", Y::Bool),
                                on("ligatures", Y::Bool),
                                on("x", Y::Num),
                                on("y", Y::Num),
                            ]);
                            let (takes, least, out, form): (Vec<Type>, usize, Type, &str) = match m.as_str() {
                                "open" => (
                                    vec![Y::Bytes, Y::Num],
                                    1,
                                    font(),
                                    "font.open(bytes): a .ttf, .otf, .ttc or .woff; font.open(bytes, 1): a collection's second face",
                                ),
                                "layout" => (
                                    vec![font(), Y::Str, how],
                                    2,
                                    Y::Rec(vec![("width".into(), Y::Num), ("glyphs".into(), Y::Array(Box::new(glyph(false))))]),
                                    "font.layout(f, \"words\", {size, tracking, kerning, ligatures, x, y}): {width, glyphs}",
                                ),
                                "outline" => (
                                    vec![font(), Y::Str, how],
                                    2,
                                    Y::Array(Box::new(glyph(true))),
                                    "font.outline(f, \"words\", {size, x, y, tracking, kerning, ligatures}): the glyphs, each with contours",
                                ),
                                "metrics" => (
                                    vec![font(), Y::Str],
                                    1,
                                    Y::Rec(vec![
                                        ("advance".into(), Y::Unknown),
                                        ("kern".into(), Y::Unknown),
                                        ("glyph".into(), Y::Unknown),
                                        ("ligature".into(), Y::Unknown),
                                    ]),
                                    "font.metrics(f, \"the characters\"): {advance, kern, glyph, ligature}, lengths in ems",
                                ),
                                "subset" => (vec![font(), Y::Str], 2, Y::Bytes, "font.subset(f, \"the text it must draw\"): a font file"),
                                "table" => (vec![font(), Y::Str], 2, Y::Bytes, "font.table(f, \"CFF \"): that table's bytes"),
                                "has" => (vec![font(), Y::Str], 2, Y::Bool, "font.has(f, \"é\")"),
                                "use" => (
                                    vec![font(), Y::Str],
                                    1,
                                    Y::Str,
                                    "font.use(f, \"Name\"): the family name markup and draw.text may then say",
                                ),
                                _ => {
                                    let fix = match m.as_str() {
                                        "load" | "read" | "parse" | "decode" => "write `font.open`",
                                        "path" | "paths" | "outlines" | "glyph" => "write `font.outline`",
                                        "measure" | "width" | "shape" => "write `font.layout`",
                                        "info" | "facts" => "the font itself has them: f.family, f.ascent …",
                                        "bytes" | "embed" => "f.data is the file; font.subset(f, text) a smaller one",
                                        "register" | "face" | "add" => "write `font.use`",
                                        _ => "font has open, layout, outline, metrics, has, subset, table, use",
                                    };
                                    self.err(p, "H063", &format!("font has no `{m}`"), Some(fix));
                                    return Y::Unknown;
                                }
                            };
                            if args.len() < least || args.len() > takes.len() {
                                self.err(p, "H064", &format!("`font.{m}` is called another way"), Some(form));
                            }
                            for (a, t) in args.iter().zip(takes) {
                                self.fit(a, &t, &format!("what `font.{m}` takes"));
                            }
                            Y::Fail(Box::new(out))
                        }
                        // HTML read as a browser reads it: held to an allow-list, or as plain text (batteries/html).
                        ("html", "clean" | "text") => {
                            let clean = m == "clean";
                            let form = if clean {
                                "html.clean(text) or html.clean(text, {images: \"block\", proxy, cid, styles})"
                            } else {
                                "html.text(text) or html.text(text, {links: false})"
                            };
                            if args.is_empty() || args.len() > 2 {
                                self.err(p, "H064", &format!("`html.{m}` is called another way"), Some(form));
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, &format!("the HTML `html.{m}` takes"));
                            }
                            if let Some(o) = args.get(1) {
                                self.html_options(o, clean);
                            }
                            Y::Fail(Box::new(if clean {
                                Y::Rec(vec![
                                    ("html".into(), Y::Str),
                                    ("images".into(), Y::Array(Box::new(Y::Str))),
                                    ("links".into(), Y::Array(Box::new(Y::Str))),
                                    ("removed".into(), Y::Array(Box::new(Y::Str))),
                                    ("trackers".into(), Y::Num),
                                ])
                            } else {
                                Y::Str
                            }))
                        }
                        ("html", _) => {
                            self.err(p, "H063", &format!("html has no `{m}`"), Some("html has clean, text"));
                            Y::Unknown
                        }
                        // Full-text search: segments made from documents, searched together (as bytes, or
                        // loaded once in a searcher), merged, and where a query's words are in a text.
                        ("search", _) => {
                            let hits = Y::Array(Box::new(Y::Rec(vec![
                                ("id".into(), Y::Str),
                                ("score".into(), Y::Num),
                                (
                                    "matches".into(),
                                    Y::Array(Box::new(Y::Rec(vec![
                                        ("field".into(), Y::Str),
                                        ("words".into(), Y::Array(Box::new(Y::Num))),
                                    ]))),
                                ),
                            ])));
                            let marks =
                                Y::Array(Box::new(Y::Rec(vec![("from".into(), Y::Num), ("to".into(), Y::Num)])));
                            let segs = Y::Array(Box::new(Y::Bytes));
                            // (What `find` and `count` search is a segment, a list of them or a searcher:
                            // the run time tells which.)
                            let (least, takes, out, form): (usize, Vec<Type>, Type, &str) = match m.as_str() {
                                "index" => (1, vec![Y::Unknown], Y::Bytes, "search.index([{id, text}]) or search.index([{id, fields: {subject, body}}]): a segment"),
                                "find" => (2, vec![Y::Unknown, Y::Str, Y::Unknown], hits, "search.find(segments or a searcher, \"words\", {limit, prefix, all, weights, removed})"),
                                "merge" => (1, vec![segs.clone(), Y::Unknown], Y::Bytes, "search.merge([a, b], {removed: [ids]}): one segment"),
                                "open" => (1, vec![segs, Y::Unknown], searcher(), "search.open([a, b], {removed: [ids]}): a searcher, its segments loaded once"),
                                "add" => (2, vec![searcher(), Y::Bytes], Y::None, "search.add(searcher, segment)"),
                                "remove" => (2, vec![searcher(), Y::Array(Box::new(Y::Str))], Y::None, "search.remove(searcher, [ids])"),
                                "close" => (1, vec![searcher()], Y::None, "search.close(searcher)"),
                                "marks" => (2, vec![Y::Str, Y::Str, Y::Unknown], marks, "search.marks(text, \"words\", {field, prefix}): where the words are, as {from, to}"),
                                "count" => (1, vec![Y::Unknown], Y::Num, "search.count(segments or a searcher): how many documents"),
                                _ => {
                                    self.err(
                                        p,
                                        "H063",
                                        &format!("search has no `{m}`"),
                                        Some("search has index, find, merge, open, add, remove, close, marks, count"),
                                    );
                                    return Y::Unknown;
                                }
                            };
                            if args.len() < least || args.len() > takes.len() {
                                self.err(p, "H064", &format!("`search.{m}` is called another way"), Some(form));
                            }
                            for (a, t) in args.iter().zip(takes) {
                                if !matches!(t, Y::Unknown) {
                                    self.fit(a, &t, &format!("what `search.{m}` takes"));
                                }
                            }
                            Y::Fail(Box::new(out))
                        }
                        // Records for `canvas scene=`.
                        (
                            "three",
                            "box" | "sphere" | "cylinder" | "plane" | "group" | "scene" | "sun" | "sky" | "perspective"
                            | "orthographic",
                        ) => Y::Unknown,
                        // A material's picture, and how a mesh wears it: what is written out is checked.
                        ("three", "material") => {
                            if let Some(Expr::Object(fs)) = args.first() {
                                self.material_said(fs);
                            }
                            Y::Unknown
                        }
                        ("three", "mesh") => {
                            if let Some(Expr::Object(fs)) = args.get(1) {
                                self.material_said(fs);
                            }
                            if let Some(Expr::Object(fs)) = args.get(2) {
                                for (k, v) in fs {
                                    let lit = matches!(v, Expr::Num(_) | Expr::Bool(_) | Expr::Array(_) | Expr::Str(_));
                                    match (k.as_str(), v) {
                                        ("grain" | "faces", Expr::Str(axis))
                                            if matches!(axis.as_str(), "x" | "y" | "z") => {}
                                        ("grain", _) if lit => {
                                            let msg =
                                                "`grain` is the axis of the mesh that the picture's up runs along";
                                            self.err(
                                                self.at(v),
                                                "H298",
                                                msg,
                                                Some("grain: \"x\", \"y\" or \"z\" (it is z when not said)"),
                                            );
                                        }
                                        ("faces", _) if lit => {
                                            let msg = "`faces` is the axis a box's two faces look along; the other four are its sides";
                                            let fix = "faces: \"x\", \"y\" or \"z\" (the thinnest way through the box when not said)";
                                            self.err(self.at(v), "H298", msg, Some(fix));
                                        }
                                        ("sides", Expr::Object(fs)) => self.material_said(fs),
                                        ("sides", _) if lit => {
                                            let msg =
                                                "`sides` is a material: what the mesh's sides wear in place of its own";
                                            let fix =
                                                "sides: three.material({color: \"#f2efe8\"}), or one with a `map`";
                                            self.err(self.at(v), "H298", msg, Some(fix));
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            Y::Unknown
                        }
                        // An outline pushed up: the points and the height are checked, and what can be seen to draw nothing is said.
                        ("three", "extrude") => {
                            let form = "three.extrude([[0, 0], [60, 0], [60, 30], [0, 30]], 72), or with {holes: [[[x, y], …]]} after";
                            let ring = Y::Array(Box::new(Y::Array(Box::new(Y::Num))));
                            let more = Y::Rec(vec![("holes".into(), opt(Y::Array(Box::new(ring.clone()))))]);
                            if args.len() < 2 || args.len() > 3 {
                                self.err(p, "H064", "`three.extrude` takes an outline and a height", Some(form));
                            }
                            for (a, t) in args.iter().zip([ring, Y::Num, more]) {
                                self.fit(a, &t, "what `three.extrude` takes");
                            }
                            let whole = |e: &Expr| matches!(e, Expr::Array(xs) if !xs.iter().any(|x| matches!(x, Expr::Spread(_))));
                            let mut rings: Vec<&Expr> = args.iter().take(1).collect();
                            if let Some(Expr::Object(fs)) = args.get(2) {
                                for (k, v) in fs {
                                    if let (true, Expr::Array(hs)) = (k == "holes" && whole(v), v) {
                                        rings.extend(hs.iter());
                                    }
                                }
                            }
                            for r in rings {
                                let Expr::Array(ps) = r else { continue };
                                // (Numbers where points go: that is said already.)
                                if !whole(r) || ps.iter().any(|x| matches!(x, Expr::Num(_))) {
                                    continue;
                                }
                                if ps.len() < 3 {
                                    let msg = "an outline needs at least three points: this one draws nothing";
                                    self.err(self.at(r), "H064", msg, Some(form));
                                }
                                for pt in ps.iter().filter(|pt| whole(pt)) {
                                    if matches!(pt, Expr::Array(xy) if xy.len() != 2) {
                                        self.err(self.at(pt), "H064", "a point of an outline is [x, y]", Some(form));
                                    }
                                }
                            }
                            if matches!(args.get(1), Some(Expr::Num(n)) if n.parse::<f64>() == Ok(0.0)) {
                                let msg = "an extrusion of no height draws nothing";
                                self.err(self.at(&args[1]), "H064", msg, Some("give it a height, or use three.plane"));
                            }
                            Y::Unknown
                        }
                        ("three", _) => {
                            let fix = "three has box, sphere, cylinder, plane, extrude, material, mesh, group, scene, sun, sky, perspective, orthographic";
                            self.err(p, "H063", &format!("three has no `{m}`"), Some(fix));
                            Y::Unknown
                        }
                        // Patterns: regular expressions, as text (a raw string keeps its backslashes).
                        ("re", m) => self.re_call(p, m, args),
                        // Addresses: percent-encoding, and an address as its parts.
                        ("url", "encode" | "decode" | "parse" | "query" | "build" | "form") => {
                            let parts = |all: bool| {
                                let o = |t: Type| if all { t } else { opt(t) };
                                Y::Rec(vec![
                                    ("scheme".into(), o(Y::Str)),
                                    ("host".into(), Y::Str),
                                    ("port".into(), o(Y::Num)),
                                    ("path".into(), o(Y::Str)),
                                    ("query".into(), if all { Y::Unknown } else { Y::Opt(Box::new(Y::Unknown)) }),
                                    ("hash".into(), o(Y::Str)),
                                ])
                            };
                            let (takes, form) = match m.as_str() {
                                "encode" => (Y::Str, "url.encode(\"a b&c\"): \"a%20b%26c\""),
                                "decode" => {
                                    (Y::Str, "url.decode(\"a%20b\")?: \"a b\"; it fails on what is not percent-encoded")
                                }
                                "parse" => (Y::Str, "url.parse(text)?: {scheme, host, port, path, query, hash}"),
                                "query" => (Y::Str, "url.query(\"a=1&b=x+y\"): {a: \"1\", b: \"x y\"}"),
                                "build" => (
                                    parts(false),
                                    "url.build({host: \"example.com\", path: \"/find\", query: {q: \"oak door\"}})",
                                ),
                                _ => (Y::Unknown, "url.form({q: \"oak door\", page: 2}): \"q=oak+door&page=2\""),
                            };
                            if args.len() != 1 {
                                self.err(p, "H064", &format!("`url.{m}` takes one value"), Some(form));
                            }
                            if let Some(a) = args.first() {
                                self.fit(a, &takes, &format!("what `url.{m}` takes"));
                            }
                            match m.as_str() {
                                "decode" => Y::Fail(Box::new(Y::Str)),
                                "parse" => Y::Fail(Box::new(parts(true))),
                                "query" => Y::Unknown,
                                _ => Y::Str,
                            }
                        }
                        // A rich text document (runtime/shared/richtext.mote), as mail-safe HTML or
                        // plain text, from plain text, with operations applied, quoted.
                        ("richtext", _) => {
                            let (takes, out, form): (Vec<Type>, Type, &str) = match m.as_str() {
                                "html" => (
                                    vec![Y::Unknown, opt(Y::Unknown)],
                                    Y::Str,
                                    "richtext.html(doc), or richtext.html(doc, {pictures: {ref: \"cid:…\"}})",
                                ),
                                "text" => (vec![Y::Unknown], Y::Str, "richtext.text(doc)"),
                                "from" => (vec![Y::Str], Y::Unknown, "richtext.from(\"Plain text\\n> quoted\")"),
                                "apply" => (vec![Y::Unknown, Y::Unknown], Y::Unknown, "richtext.apply(doc, ops)"),
                                "pictures" => (vec![Y::Unknown], Y::Array(Box::new(Y::Str)), "richtext.pictures(doc)"),
                                "quote" => (vec![Y::Unknown], Y::Unknown, "richtext.quote(doc)"),
                                // Edits made at once by several people, merged
                                // (runtime/shared/richmerge.mote).
                                "transform" => {
                                    (vec![Y::Unknown, Y::Unknown], Y::Unknown, "richtext.transform(mine, theirs)")
                                }
                                "copy" => (
                                    vec![opt(Y::Unknown)],
                                    Y::Unknown,
                                    "richtext.copy(doc), or richtext.copy() to begin with the list's first entry",
                                ),
                                "edit" => (vec![Y::Unknown, Y::Unknown], Y::Unknown, "richtext.edit(copy, ops)"),
                                "take" => (vec![Y::Unknown, Y::Unknown], Y::Unknown, "richtext.take(copy, entries)"),
                                "snapshot" => (vec![Y::Unknown], Y::Unknown, "richtext.snapshot(copy)"),
                                _ => {
                                    let fix = "richtext has html, text, from, apply, pictures, quote, transform, copy, edit, take, snapshot";
                                    self.err(p, "H063", &format!("richtext has no `{m}`"), Some(fix));
                                    return Y::Unknown;
                                }
                            };
                            let least = if m == "html" {
                                1
                            } else if m == "copy" {
                                0
                            } else {
                                takes.len()
                            };
                            if args.len() < least || args.len() > takes.len() {
                                let msg = format!(
                                    "`richtext.{m}` does not take {} value{}",
                                    args.len(),
                                    if args.len() == 1 { "" } else { "s" }
                                );
                                self.err(p, "H064", &msg, Some(form));
                            }
                            for (a, t) in args.iter().zip(&takes) {
                                self.fit(a, t, &format!("what `richtext.{m}` takes"));
                            }
                            out
                        }
                        // XML, read and written (runtime/shared/xml.mote): a node is
                        // {name, local, ns, attrs, children, text}.
                        ("xml", _) => {
                            let node = xml_node();
                            let (least, most, form): (usize, usize, &str) = match m.as_str() {
                                "parse" => (1, 2, "xml.parse(text)?, or xml.parse(text, {depth: 100, size: 10000000})?"),
                                "find" | "all" | "text" => (2, 2, "xml.find(doc, \"Error/Code\"), xml.all(doc, \"Contents\"), xml.text(doc, \"Error/Code\")"),
                                "attr" => (2, 2, "xml.attr(node, \"id\")"),
                                "write" => (1, 2, "xml.write(node), or xml.write(node, true) with the declaration"),
                                "of" => (2, 3, "xml.of(\"Delete\", {Object: [{Key: \"a\"}], Quiet: true}, {xmlns: \"…\"})"),
                                "escape" => (1, 1, "xml.escape(text)"),
                                _ => {
                                    let fix = "xml has parse, find, all, text, attr, write, of, escape";
                                    self.err(p, "H063", &format!("xml has no `{m}`"), Some(fix));
                                    self.each(args);
                                    return Y::Unknown;
                                }
                            };
                            if args.len() < least || args.len() > most {
                                self.err(
                                    p,
                                    "H064",
                                    &format!(
                                        "`xml.{m}` takes {least}{}",
                                        if most > least {
                                            format!(" or {most} values")
                                        } else if least == 1 {
                                            " value".into()
                                        } else {
                                            " values".into()
                                        }
                                    ),
                                    Some(form),
                                );
                            }
                            self.each(args);
                            match m.as_str() {
                                "parse" | "of" => Y::Fail(Box::new(node)),
                                "find" => opt(node),
                                "all" => Y::Array(Box::new(node)),
                                _ => Y::Str,
                            }
                        }
                        ("url", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("url has no `{m}`"),
                                Some("url has encode, decode, parse, build, query, form"),
                            );
                            Y::Unknown
                        }
                        // Drawing on a `surface gl`.
                        ("gl", "clear" | "draw" | "target") => Y::None,
                        ("gl", "pixel") => Y::Array(Box::new(Y::Num)),
                        // What was drawn, read back; a pen that is not on the page; a picture through a shader.
                        ("gl", "image" | "filter") => image(),
                        ("gl", "floats") => Y::Rec(vec![
                            ("width".into(), Y::Num),
                            ("height".into(), Y::Num),
                            ("data".into(), Y::Array(Box::new(Y::Num))),
                            ("float".into(), Y::Bool),
                        ]),
                        ("gl", "pen") => Y::Rec(vec![("pen".into(), Y::Num)]),
                        ("gl", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("gl has no `{m}`"),
                                Some("gl has clear, draw, target, pixel, image, floats, pen, filter"),
                            );
                            Y::Unknown
                        }
                        // Drawing on a `surface`, with the pen its draw fn is handed.
                        ("draw", "measure") => Y::Rec(
                            ["width", "height", "ascent", "descent"].iter().map(|k| (k.to_string(), Y::Num)).collect(),
                        ),
                        // What is drawn, as a picture: read off a pen or a surface, or drawn where no one sees it.
                        ("draw", "read" | "picture") => image(),
                        (
                            "draw",
                            "clear" | "rect" | "line" | "path" | "circle" | "text" | "image" | "push" | "pop" | "move"
                            | "scale" | "turn" | "clip" | "layer" | "transform",
                        ) => Y::None,
                        ("draw", _) => {
                            self.err(p, "H063", &format!("draw has no `{m}`"), Some("draw has clear, rect, line, path, circle, text, measure, image, push, pop, layer, move, scale, turn, transform, clip, read, picture"));
                            Y::Unknown
                        }
                        ("el", "scrollTop" | "scrollLeft" | "scrollHeight" | "scrollWidth" | "width" | "height") => {
                            Y::Num
                        }
                        ("el", "rect") => Y::Rec(vec![
                            ("x".into(), Y::Num),
                            ("y".into(), Y::Num),
                            ("width".into(), Y::Num),
                            ("height".into(), Y::Num),
                        ]),
                        // Where it is drawn against where it is laid out, at this moment.
                        ("el", "transform") => {
                            if args.len() > 1 {
                                self.err(p, "H064", "`el.transform` takes an element, or the id of one", None);
                            }
                            Y::Rec(["tx", "ty", "sx", "sy"].iter().map(|k| (k.to_string(), Y::Num)).collect())
                        }
                        ("el", "scrollTo" | "focus" | "blur") => Y::None,
                        // A field's caret and selection.
                        ("el", "selection" | "select" | "replace" | "caret") => {
                            let (takes, form): (&[Type], &str) = match m.as_str() {
                                "selection" => (&[], "el.selection(field): {start, end, text}"),
                                "select" => (
                                    &[Y::Num, Y::Num],
                                    "el.select(field, start, end): `end` may be left out, for the caret alone",
                                ),
                                "replace" => (&[Y::Num, Y::Num, Y::Str], "el.replace(field, start, end, words)"),
                                _ => {
                                    (&[Y::Num], "el.caret(field) or el.caret(field, at): {x, y, height} in the window")
                                }
                            };
                            let least = match m.as_str() {
                                "select" => 2,
                                "replace" => 4,
                                _ => 1,
                            };
                            if args.len() < least || args.len() > 1 + takes.len() {
                                self.err(
                                    p,
                                    "H064",
                                    &format!(
                                        "`el.{m}` does not take {} value{}",
                                        args.len(),
                                        if args.len() == 1 { "" } else { "s" }
                                    ),
                                    Some(form),
                                );
                            }
                            for (a, t) in args.iter().skip(1).zip(takes) {
                                self.fit(a, t, &format!("what `el.{m}` takes"));
                            }
                            match m.as_str() {
                                "selection" => Y::Rec(vec![
                                    ("start".into(), Y::Num),
                                    ("end".into(), Y::Num),
                                    ("text".into(), Y::Str),
                                ]),
                                "caret" => {
                                    Y::Rec(vec![("x".into(), Y::Num), ("y".into(), Y::Num), ("height".into(), Y::Num)])
                                }
                                _ => Y::None,
                            }
                        }
                        ("el", _) => {
                            self.err(p, "H063", &format!("el has no `{m}`"), Some("el has scrollTop, scrollLeft, scrollHeight, scrollWidth, width, height, rect, transform, scrollTo, focus, blur, selection, select, replace, caret, from, at, row, inView, shown"));
                            Y::Unknown
                        }
                        ("crypto", _) => {
                            self.err(
                                p,
                                "H063",
                                &format!("crypto has no `{m}`"),
                                Some("crypto has argon2id, hash, hmac, equal, crc32, random, randomBytes, pbkdf2, hkdf, pow, aes.seal, aes.open, aes.key, hkdf.key, reveal, x25519.keyPair, x25519.shared, ed25519.keyPair, ed25519.sign, ed25519.verify, mlkem768.keyPair, mlkem768.encaps, mlkem768.decaps; and on the back end sign, verify, keyPair, thumbprint, cert, cert.chain, seal, open, encrypt, decrypt, and jwt.read, jwt.verify, jwt.sign"),
                            );
                            Y::Unknown
                        }
                        // Another program, run by the back end. The command is a list: nothing reads it as a shell would.
                        ("proc", "run" | "start") => {
                            let fix = format!("proc.{m}([\"git\", \"status\"], {{cwd: repo.path}}); for a shell's line, say so: [\"sh\", \"-c\", line]");
                            match args.first() {
                                Some(Expr::Str(_) | Expr::Tpl(_)) => {
                                    let msg = format!("`proc.{m}` takes a command as a list, the program first: a line of text is not split for you");
                                    self.err(p, "H064", &msg, Some(&fix));
                                }
                                Some(a) => {
                                    self.fit(a, &Y::Array(Box::new(Y::Str)), &format!("the command `proc.{m}` takes"));
                                }
                                None => {
                                    let msg = format!("`proc.{m}` takes a command: a list, the program first");
                                    self.err(p, "H064", &msg, Some(&fix));
                                }
                            }
                            if let Some(a) = args.get(1) {
                                self.fit(a, &proc_options(), &format!("the options of `proc.{m}`"));
                            }
                            if args.len() > 2 {
                                self.err(p, "H064", &format!("`proc.{m}` takes a command and its options"), Some(&fix));
                            }
                            Y::Fail(Box::new(if m == "run" { proc_result() } else { child() }))
                        }
                        // Files a model's `file` field keeps: sent from the page, or kept by the back end's own code.
                        // One upload's own progress: `let up = files.sending()`, then `files.upload(f, {into: up})`.
                        ("files", "sending") => {
                            if !args.is_empty() {
                                let fix = "let up = files.sending(), then files.upload(picked, {into: up})?: `up.sent` goes from 0 to 1, `up.cancel()` stops it";
                                self.err(p, "H064", "`files.sending` takes nothing", Some(fix));
                            }
                            sending()
                        }
                        ("files", "upload" | "keep") => {
                            // (The page's `upload` may end with `{into: a sending}`: that upload's own progress.)
                            let into = Y::Rec(vec![("into".into(), opt(sending()))]);
                            let named =
                                |c: &mut Self, a: &Expr| matches!(strip(&c.infer(a, None)), Y::Str | Y::Unknown);
                            let args = match args {
                                [first @ .., last] if m == "upload" && args.len() == 3 => {
                                    self.fit(last, &into, "how `files.upload` sends: `{into: files.sending()}`");
                                    first
                                }
                                [first @ .., last] if m == "upload" && args.len() == 2 && !named(self, last) => {
                                    self.fit(last, &into, "how `files.upload` sends: `{into: files.sending()}`");
                                    first
                                }
                                _ => args,
                            };
                            match args {
                                [data, name] => {
                                    self.data_arg(Some(data), &format!("`files.{m}`"), p);
                                    self.fit(name, &Y::Str, "the file's name");
                                }
                                // (What a picker, a drop or a paste gave: its bytes and its name.)
                                [picked] if m == "upload" => {
                                    if handle_of(&self.infer(picked, None)) != Some("picked") {
                                        self.fit(picked, &file(), "a file that was picked");
                                    }
                                }
                                _ => {
                                    let fix = format!("files.{m}(picked.data, picked.name)?, then give what comes back to a row's `file` field");
                                    self.err(
                                        p,
                                        "H064",
                                        &format!("`files.{m}` takes the bytes and the file's name"),
                                        Some(&fix),
                                    );
                                }
                            }
                            Y::Fail(Box::new(kept_file()))
                        }
                        ("files", "bytes" | "path") => {
                            match args {
                                [f] => {
                                    self.fit(f, &kept_file(), "a file");
                                }
                                _ => self.err(
                                    p,
                                    "H064",
                                    &format!("`files.{m}` takes a file: what a row's `file` field holds"),
                                    None,
                                ),
                            }
                            Y::Fail(Box::new(if m == "bytes" { Y::Bytes } else { Y::Str }))
                        }
                        // A picture made from a file, kept beside it: served at the file's `url` + "/thumb".
                        ("files", "derive") => {
                            let fix = "files.derive(row.photo, \"thumb\", small)?: then `row.photo.url + \"/thumb\"` shows it";
                            match args {
                                [f, kind, data] => {
                                    self.fit(f, &kept_file(), "a file");
                                    self.fit(kind, &Y::Str, "which picture of it this is");
                                    self.fit(data, &Y::Bytes, "the picture's bytes");
                                    if let Expr::Str(k) = kind {
                                        if !["thumb", "preview", "poster"].contains(&k.as_str()) {
                                            let msg = format!(
                                                "`\"{k}\"` is not a picture a file keeps: there are thumb, preview and poster"
                                            );
                                            self.err(p, "H064", &msg, Some(fix));
                                        }
                                    }
                                }
                                _ => self.err(
                                    p,
                                    "H064",
                                    "`files.derive` takes a file, which picture of it (\"thumb\"), and the picture's bytes",
                                    Some(fix),
                                ),
                            }
                            Y::Fail(Box::new(Y::None))
                        }
                        ("files", _) => {
                            let fix = "files has upload(data, name), sending() and `files.progress` in the page; keep(data, name), bytes(file), path(file), derive(file, \"thumb\", bytes) in a `server fn`";
                            self.err(p, "H063", &format!("files has no `{m}`"), Some(fix));
                            Y::Unknown
                        }
                        ("proc", _) => {
                            self.err(p, "H063", &format!("proc has no `{m}`"), Some("proc has run, start"));
                            Y::Unknown
                        }
                        // A folder outside the data folder, by its path on the back end's machine.
                        ("fs", "folder") => {
                            self.texts(
                                args,
                                1,
                                1,
                                "`fs.folder`",
                                "fs.folder(\"/srv/checkout\"): a path on the back end's machine",
                                p,
                            );
                            Y::Fail(Box::new(folder()))
                        }
                        ("fs", "watch") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the folder path `fs.watch` takes");
                            }
                            if let Some(h) = args.get(1) {
                                let ev = Y::Rec(vec![("kind".into(), Y::Str), ("path".into(), Y::Str)]);
                                self.infer(h, Some(&Y::Fn(vec![ev], Box::new(Y::None))));
                            }
                            Y::Fail(Box::new(Y::Str))
                        }
                        ("fs", "unwatch") => {
                            if let Some(a) = args.first() {
                                self.fit(a, &Y::Str, "the watch id `fs.unwatch` takes");
                            }
                            Y::Bool
                        }
                        ("fs", "append" | "exists" | "info" | "entries" | "move" | "mkdir") => {
                            self.folder_call(m, args, p, "fs")
                        }
                        // Any status is an answer: `net.send("POST", url, {headers, body, timeout})`.
                        ("net", "send" | "stream") => {
                            let fix = format!("net.{m}(\"POST\", url, {{headers: {{authorization: key}}, body: {{…}}, timeout: 30000}})");
                            if args.len() < 2 || args.len() > 3 {
                                let msg = format!("`net.{m}` takes a method, an address, and options if wanted");
                                self.err(p, "H064", &msg, Some(&fix));
                            }
                            for (i, a) in args.iter().take(2).enumerate() {
                                let what = if i == 0 { "method" } else { "address" };
                                self.fit(a, &Y::Str, &format!("the {what} `net.{m}` takes"));
                            }
                            if let Some(a) = args.get(2) {
                                self.fit(a, &net_options(m == "send"), &format!("the options of `net.{m}`"));
                                if let Expr::Object(fs) = a {
                                    // (A POST tried again is done again, unless the service is told it is the same one.)
                                    let has = |n: &str| fs.iter().any(|(k, _)| k == n);
                                    // (Nor is one the service refused before doing anything: `retryOn: [429, 529]`.)
                                    let refusals = fs.iter().any(|(k, v)| k == "retryOn" && matches!(v, Expr::Array(xs) if !xs.is_empty() && xs.iter().all(|x| matches!(x, Expr::Num(n) if n == "429" || n == "529"))));
                                    let keyed = has("idempotency")
                                        || refusals
                                        || fs.iter().any(|(k, v)| k == "headers" && matches!(v, Expr::Object(hs) if hs.iter().any(|(h, _)| h.eq_ignore_ascii_case("idempotency-key"))));
                                    if let (Some(Expr::Str(verb)), true, false) = (args.first(), has("retries"), keyed)
                                    {
                                        if verb.eq_ignore_ascii_case("POST") || verb.eq_ignore_ascii_case("PATCH") {
                                            let msg = format!("a {verb} with `retries` may be done twice: tried again, it is sent again, and the service cannot tell it is the same one");
                                            self.err(p, "H290", &msg, Some("give it a key the service keeps (`idempotency: key`, the same key each time it is for the same thing), or no `retries`"));
                                        }
                                    }
                                    for (k, v) in fs {
                                        match (k.as_str(), v) {
                                            ("redirect", Expr::Str(s))
                                                if !["follow", "manual", "error"].contains(&s.as_str()) =>
                                            {
                                                let msg =
                                                    format!("`redirect: \"{s}\"` is not a way to meet a redirect");
                                                self.err(p, "H064", &msg, Some("redirect: \"follow\" (unsaid), \"manual\" (the 3xx is the answer, with its `location`) or \"error\""));
                                            }
                                            ("to", _) if !self.server => {
                                                let msg =
                                                    "`to` is the back end's: a page writes no file of the machine's";
                                                self.err(p, "H320", msg, Some("make the request in a `server fn`, and give the page what it needs of the file"));
                                            }
                                            ("body", Expr::Object(bs)) if outside::file_body(bs) => {
                                                // (In a page the file is a private file's path, or one picked unread.)
                                                let picked = !self.server
                                                    && bs.iter().any(|(k, f)| {
                                                        k == "file" && picks::is_picked(&self.infer(f, None))
                                                    });
                                                if picked {
                                                    for (k, f) in bs.iter().filter(|(k, _)| k != "file") {
                                                        let want = if k == "type" { Y::Str } else { Y::Num };
                                                        self.fit(
                                                            f,
                                                            &want,
                                                            &format!("the `{k}` of a file sent as the body"),
                                                        );
                                                    }
                                                } else {
                                                    self.fit(v, &outside::file_sent(), "a file sent as the body");
                                                }
                                                if !self.server && bs.iter().any(|(k, _)| k == "folder") {
                                                    let msg = "`folder` is the back end's: a page sends a private file by its path, or a file picked unread";
                                                    self.err(
                                                        p,
                                                        "H320",
                                                        msg,
                                                        Some("body: {file: picked, from, length}"),
                                                    );
                                                }
                                            }
                                            ("progress", _) if self.server || m == "stream" => {
                                                let msg = "`progress` is the page's `net.send`'s: it tells how much of the body the browser has sent";
                                                self.err(p, "H412", msg, Some("send from the page with {body: {file: f}, progress: (sent, total) => …}, or count the pieces you send"));
                                            }
                                            ("public" | "allow", _) if !self.server => {
                                                let msg = format!("`{k}` is the back end's: a page's requests are made by the browser, which decides where they may go");
                                                self.err(p, "H092", &msg, Some("make the request in a `server fn`: `net.send(\"GET\", url, {public: true})`"));
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            Y::Fail(Box::new(if m == "send" { net_answer() } else { stream() }))
                        }
                        // `net.lookup(host)`: the addresses a name has; `net.public(address)`: whether one is of the open internet.
                        // A name's records of one kind: a typed list (runtime/server/net.mote, part NRC).
                        ("net", "lookup") if args.len() > 1 => outside::records(self, args, p),
                        ("net", "lookup" | "public") => {
                            let what = if m == "lookup" { "a host's name" } else { "an address" };
                            match args {
                                [a] => {
                                    self.fit(a, &Y::Str, &format!("what `net.{m}` takes ({what})"));
                                }
                                _ => {
                                    let fix = "net.lookup(\"example.com\") gives its addresses; net.public(address) says whether one is public";
                                    self.err(p, "H064", &format!("`net.{m}` takes {what}"), Some(fix));
                                }
                            }
                            if m == "lookup" {
                                Y::Fail(Box::new(Y::Array(Box::new(Y::Str))))
                            } else {
                                Y::Bool
                            }
                        }
                        ("net" | "db" | "fs", _) => {
                            let fix = match g.as_str() {
                                "net" => "net has get, text, bytes, post, put, del, send, stream, form; and on the back end lookup, public",
                                "db" => "db has get, set, del, keys, all, persist, persisted, room",
                                _ => "fs has text, bytes, write, del, list, append, exists, info, entries, move, mkdir, open, writer, save, pick, pickMany, pickFolder; and on the back end folder",
                            };
                            self.err(p, "H063", &format!("{g} has no `{m}`"), Some(fix));
                            Y::Unknown
                        }
                        ("Array", "isArray") => Y::Bool,
                        _ => Y::Unknown,
                    };
                }
            }
            let (rt, sure) = self.under(recv, *safe);
            let base = self.deopt(rt, *safe, recv, p);
            if let Some(handle) = handle_of(&base).filter(|h| *h != "peer") {
                if handle != "call" {
                    self.each(args);
                }
                let (r, waits) = match handle {
                    "call" => self.call_says(m, args, p),
                    "folder" if FOLDER_CALLS.contains(&m.as_str()) => {
                        (self.folder_call(m, args, p, "a folder's"), true)
                    }
                    "socket" | "websocket" | "buffer" => self.socket_method(handle, m, args, p),
                    "opened" | "writer" | "tar" => self.files_method(handle, m, args, p),
                    "child" => match m.as_str() {
                        "line" => (opt(Y::Str), true),
                        "done" => (Y::Fail(Box::new(proc_result())), true),
                        "stop" => (Y::None, false),
                        _ => (Y::Unknown, false),
                    },
                    "stream" => match m.as_str() {
                        "chunk" => (Y::Fail(Box::new(opt(Y::Str))), true),
                        "chunkBytes" => (Y::Fail(Box::new(opt(Y::Bytes))), true),
                        "event" => {
                            let event = vec![("event".into(), Y::Str), ("data".into(), Y::Str), ("id".into(), Y::Str)];
                            (Y::Fail(Box::new(opt(Y::Rec(event)))), true)
                        }
                        "rest" => (Y::Fail(Box::new(Y::Str)), true),
                        "stop" => (Y::None, false),
                        _ => (Y::Unknown, false),
                    },
                    "reader" => match m.as_str() {
                        "next" => (Y::Fail(Box::new(opt(sheets::reader_of(&base)))), true),
                        "stop" => (Y::None, false),
                        _ => (Y::Unknown, false),
                    },
                    "recording" => match m.as_str() {
                        "pause" | "resume" | "cancel" => (Y::None, false),
                        "stop" => (Y::Fail(Box::new(recorded())), true),
                        _ => (Y::Unknown, false),
                    },
                    "meter" => match m.as_str() {
                        "stop" => (Y::None, false),
                        _ => (Y::Unknown, false),
                    },
                    "sending" => match m.as_str() {
                        "cancel" => (Y::None, false),
                        _ => (Y::Unknown, false),
                    },
                    "request" => match m.as_str() {
                        "query" | "header" => {
                            match args {
                                [a] => {
                                    self.fit(a, &Y::Str, "the name");
                                }
                                _ => self.err(p, "H064", &format!("a request's `{m}` takes a name"), None),
                            }
                            (opt(Y::Str), false)
                        }
                        "text" => (Y::Fail(Box::new(Y::Str)), true),
                        "bytes" => (Y::Fail(Box::new(Y::Bytes)), true),
                        "json" => (Y::Fail(Box::new(Y::Unknown)), true),
                        // `req.event(data)`, `req.event("delta", data)`, `req.event("delta", data, id)`:
                        // the answer is server-sent events from the first one on; whether the one
                        // asking is still there.
                        "event" => {
                            match args {
                                [_] => {}
                                [name, _] => {
                                    self.fit(name, &Y::Str, "the event's name");
                                }
                                [name, _, id] => {
                                    self.fit(name, &Y::Str, "the event's name");
                                    self.fit(id, &Y::Str, "the event's id");
                                }
                                _ => {
                                    let fix = "req.event(data), req.event(\"delta\", data), or req.event(\"delta\", data, id): data a text, or anything else, sent as JSON";
                                    self.err(
                                        p,
                                        "H064",
                                        "a request's `event` takes the data, or an event's name and the data, and an id",
                                        Some(fix),
                                    );
                                }
                            }
                            (Y::Bool, false)
                        }
                        // `req.write(piece)`: the answer's body in pieces, a text or bytes each.
                        "write" => {
                            match args {
                                [a] => self.data_arg(Some(a), "a request's `write`", p),
                                _ => {
                                    let fix = "req.write(piece): one piece, a text or bytes";
                                    self.err(p, "H064", "a request's `write` takes one piece", Some(fix));
                                }
                            }
                            (Y::Bool, false)
                        }
                        "closed" => {
                            if !args.is_empty() {
                                self.err(p, "H064", "a request's `closed` takes nothing", Some("req.closed()"));
                            }
                            (Y::Bool, false)
                        }
                        // `req.head({status, headers})`: the head of an answer that goes in pieces.
                        "head" => {
                            let said = Y::Rec(vec![
                                ("status".into(), Y::Opt(Box::new(Y::Num))),
                                ("headers".into(), Y::Opt(Box::new(Y::Unknown))),
                            ]);
                            match args {
                                [a] => {
                                    self.fit(a, &said, "the head");
                                }
                                _ => {
                                    let fix = "req.head({status: 200, headers: {\"content-type\": \"application/x-ndjson\"}})";
                                    self.err(
                                        p,
                                        "H064",
                                        "a request's `head` takes a record of its status and headers",
                                        Some(fix),
                                    );
                                }
                            }
                            (Y::None, false)
                        }
                        // A form's fields and files (serve.mote, `routeForm`).
                        "form" => {
                            match args {
                                [] => {}
                                [o] => {
                                    let want = Y::Rec(vec![("file".into(), opt(Y::Num)), ("files".into(), opt(Y::Num))]);
                                    self.fit(o, &want, "the options of `req.form`");
                                }
                                _ => self.err(
                                    p,
                                    "H064",
                                    "a request's `form` takes its options, or nothing",
                                    Some("req.form({file: 5000000, files: 4})?: the most bytes a file may be, and how many there may be"),
                                ),
                            }
                            (Y::Fail(Box::new(form_sent())), true)
                        }
                        _ => (Y::Unknown, false),
                    },
                    _ => (Y::Unknown, false),
                };
                let named = handle == "request"
                    && matches!(m.as_str(), "query" | "header" | "event" | "write" | "closed" | "head" | "form");
                if r == Y::Unknown {
                    let has = match handle {
                        "folder" => FOLDER_HAS,
                        "child" => CHILD_HAS,
                        "socket" => sockets::SOCKET_HAS,
                        "websocket" => sockets::WEBSOCKET_HAS,
                        "buffer" => sockets::BUFFER_HAS,
                        "request" => REQUEST_HAS,
                        "call" => CALL_HAS,
                        "recording" => RECORDING_HAS,
                        "meter" => METER_HAS,
                        "sending" => SENDING_HAS,
                        "picked" => picks::PICKED_HAS,
                        "reader" => sheets::READER_HAS,
                        "opened" => files::READER_HAS,
                        "writer" => files::WRITER_HAS,
                        "tar" => files::TAR_HAS,
                        _ => STREAM_HAS,
                    };
                    let what = match handle {
                        "opened" => "reader",
                        "tar" => "tar list",
                        h => h,
                    };
                    self.err(p, "H063", &format!("a {what} has no `{m}`"), Some(has));
                } else if !matches!(
                    handle,
                    "folder" | "call" | "socket" | "websocket" | "buffer" | "opened" | "writer" | "tar"
                ) && !args.is_empty()
                    && !named
                {
                    self.err(p, "H064", &format!("a {handle}'s `{m}` takes nothing"), None);
                }
                if waits {
                    match call_key(recv) {
                        Some(key) => {
                            self.waits.borrow_mut().insert(key);
                        }
                        None => {
                            let fix = format!("give it a name first: `let it = …`, then `it.{m}(…)`");
                            self.err(
                                p,
                                "H064",
                                &format!("`{m}` waits, and what it is called on here has no name"),
                                Some(&fix),
                            );
                        }
                    }
                }
                return if *safe && !sure { opt(r) } else { r };
            }
            let r = self.method(&base, m, args, p);
            return if *safe && !sure { opt(r) } else { r };
        }
        match self.infer(callee, None) {
            Y::Fn(ps, r) => {
                self.args(&text(callee), &ps, args, p);
                *r
            }
            Y::Unknown => {
                self.each(args);
                Y::Unknown
            }
            t => {
                let msg = format!("`{}` is {}, not a function", text(callee), self.show(&t));
                self.err(p, "H064", &msg, None);
                self.each(args);
                Y::Unknown
            }
        }
    }

    /// An element where one is asked for: a `ref=`'s `element?`, or a text (the id of one, wherever it was drawn).
    fn target(&mut self, a: &Expr, what: &str) {
        let quiet = self.infer(a, None);
        let t = strip(&quiet);
        if let (Y::Str, Some(at)) = (&t, leftmost(a)) {
            self.ids.borrow_mut().insert(at);
        }
        let element = Y::Rec(vec![("element".into(), Y::Num)]);
        if !matches!(t, Y::Str | Y::Unknown | Y::None) && t != element {
            let msg = format!("{what} is an element (`ref=`) or the id of one, not {}", self.show(&quiet));
            let fix = "state box: element? = none, with `ref=box` on the element; or its id: \"composer\"";
            self.err(self.at(a), "H065", &msg, Some(fix));
        }
    }

    /// `time.…`: a moment in a zone and a language (`runtime/shared/time.mote`).
    fn time_call(&mut self, m: &str, args: &[Expr], p: Pos) -> Type {
        let num = |n: &str| (n.to_string(), Y::Num);
        let parts = || {
            Y::Rec(
                ["year", "month", "day", "hour", "minute", "second", "weekday", "offset"]
                    .iter()
                    .map(|n| num(n))
                    .collect(),
            )
        };
        // What `time.of` takes: a date, and of the rest what is wanted (so `{...time.parts(at), hour: 9}` fits).
        let fields = || {
            let mut fs: Vec<(String, Type)> = ["year", "month", "day"].iter().map(|n| num(n)).collect();
            fs.extend(["hour", "minute", "second", "weekday", "offset"].iter().map(|n| (n.to_string(), opt(Y::Num))));
            Y::Rec(fs)
        };
        let options = |more: &[(&str, Type)]| {
            let mut fs = vec![("zone".to_string(), opt(Y::Str)), ("lang".to_string(), opt(Y::Str))];
            fs.extend(more.iter().map(|(n, t)| (n.to_string(), opt(t.clone()))));
            Y::Rec(fs)
        };
        const UNITS: [&str; 6] = ["minute", "hour", "day", "week", "month", "year"];
        const STYLES: [&str; 8] = ["short", "medium", "long", "full", "numeric", "month", "weekday", "iso"];
        // (what it takes after the moment, what it gives, how it is written, where a zone goes: 1 an option, 2 an argument)
        let (takes, gives, fix, zone): (Vec<Type>, Type, &str, u8) = match m {
            "clock" => (
                vec![Y::Num, options(&[("hours", Y::Num), ("seconds", Y::Bool)])],
                Y::Str,
                "time.clock(at, {zone: \"Asia/Tokyo\", lang: \"de\", hours: 24})",
                1,
            ),
            "date" => (
                vec![Y::Num, options(&[("style", Y::Str), ("year", Y::Bool)])],
                Y::Str,
                "time.date(at, {zone: \"Asia/Tokyo\", lang: \"de\", style: \"long\"})",
                1,
            ),
            "words" => (
                vec![Y::Num, options(&[("from", Y::Num), ("style", Y::Str)])],
                Y::Str,
                "time.words(at, {from: tick, lang: \"de\"}): \"in 20 minutes\", \"yesterday\"",
                0,
            ),
            "parts" => (vec![Y::Num, Y::Str], parts(), "time.parts(at, \"Europe/Berlin\")", 2),
            "stamp" => (vec![Y::Num, Y::Str], Y::Str, "time.stamp(at, \"Europe/Berlin\"): \"2026-11-12T14:22\"", 2),
            "read" => (vec![Y::Str, Y::Str], opt(Y::Num), "time.read(\"2026-11-12T14:22\", \"Europe/Berlin\")", 2),
            "of" => (
                vec![fields(), Y::Str],
                Y::Num,
                "time.of({year: 2026, month: 11, day: 12, hour: 9}, \"Europe/Berlin\")",
                2,
            ),
            "add" => (
                vec![
                    Y::Num,
                    Y::Rec(
                        ["years", "months", "weeks", "days", "hours", "minutes", "seconds"]
                            .iter()
                            .map(|n| (n.to_string(), opt(Y::Num)))
                            .collect(),
                    ),
                    Y::Str,
                ],
                Y::Num,
                "time.add(at, {days: 1}, \"Europe/Berlin\")",
                3,
            ),
            "startOf" | "endOf" => (
                vec![Y::Num, Y::Str, options(&[("first", Y::Num)])],
                Y::Num,
                if m == "startOf" {
                    "time.startOf(at, \"day\", {zone: \"Europe/Berlin\"}): the unit is minute, hour, day, week, month or year"
                } else {
                    "time.endOf(at, \"week\", {zone: \"Europe/Berlin\", first: 1}): the unit is minute, hour, day, week, month or year"
                },
                4,
            ),
            "next" => (
                vec![
                    Y::Rec(vec![num("hour"), ("minute".to_string(), opt(Y::Num)), ("weekday".to_string(), opt(Y::Num))]),
                    Y::Str,
                    Y::Num,
                ],
                Y::Num,
                "time.next({hour: 9, minute: 0}, \"Europe/Berlin\", from): the next moment a clock there reads 09:00 (`weekday: 1`: on a Monday)",
                2,
            ),
            "zone" => (vec![], Y::Str, "time.zone(): this device's zone, \"Europe/Berlin\"", 0),
            "zones" => (vec![], Y::Array(Box::new(Y::Str)), "time.zones(): every zone there is", 0),
            "weekStart" => (vec![Y::Str], Y::Num, "time.weekStart(\"en-GB\"): 0 (Sunday) to 6", 0),
            _ => {
                let has =
                    "time has clock, date, words, parts, of, add, next, startOf, endOf, stamp, read, zone, zones, weekStart";
                self.err(p, "H063", &format!("time has no `{m}`"), Some(has));
                return Y::Unknown;
            }
        };
        // How many it must be given: the moment (or the fields, or the text), and a unit.
        let least = match m {
            "zone" | "zones" | "weekStart" => 0,
            "add" | "startOf" | "endOf" => 2,
            _ => 1,
        };
        if args.len() < least || args.len() > takes.len() {
            self.err(p, "H064", &format!("`time.{m}` is written {fix}"), None);
        }
        for (i, (a, t)) in args.iter().zip(&takes).enumerate() {
            let what = match (i, m) {
                (0, "of") => "the date and time `time.of` takes".to_string(),
                (0, "read") => "the stamp `time.read` takes".to_string(),
                (0, "next") => "the hour and minute `time.next` looks for".to_string(),
                (2, "next") => "the moment `time.next` looks on from".to_string(),
                (0, "weekStart") => "the language".to_string(),
                (0, _) => "the moment, in milliseconds,".to_string(),
                (1, "startOf" | "endOf") => "the unit".to_string(),
                (1, "add") => format!("what `time.{m}` adds"),
                (_, _) if *t == Y::Str => "the zone".to_string(),
                _ => format!("the options of `time.{m}`"),
            };
            self.fit(a, t, &what);
            // A word that is one of a few, where it is written out.
            match (a, i, m) {
                (Expr::Str(u), 1, "startOf" | "endOf") if !UNITS.contains(&u.as_str()) => {
                    self.err(p, "H064", &format!("`\"{u}\"` is not a unit of time"), Some(fix));
                }
                (Expr::Object(fs), _, _) => {
                    for (k, v) in fs {
                        match (k.as_str(), v) {
                            ("hour" | "minute" | "weekday", Expr::Num(n)) if m == "next" => {
                                let most = match k.as_str() {
                                    "hour" => 23.0,
                                    "minute" => 59.0,
                                    _ => 6.0,
                                };
                                if !n.parse::<f64>().is_ok_and(|v| v >= 0.0 && v <= most && v.fract() == 0.0) {
                                    let msg = format!("`{k}: {n}`: {k} is a whole number from 0 to {most}");
                                    self.err(p, "H064", &msg, Some(fix));
                                }
                            }
                            ("hours", Expr::Num(n)) if n != "12" && n != "24" => {
                                self.err(
                                    p,
                                    "H064",
                                    &format!("`hours: {n}`: a clock has 12 hours or 24"),
                                    Some("hours: 12 or hours: 24; left out, as the language has it"),
                                );
                            }
                            ("style", Expr::Str(s)) if m == "date" && !STYLES.contains(&s.as_str()) => {
                                let msg = format!("`style: \"{s}\"` is not a way to write a date");
                                self.err(p, "H064", &msg, Some("short (Nov 12), medium (Thu, Nov 12: unsaid), long (November 12, 2026), full, numeric, month, weekday, iso (2026-11-12)"));
                            }
                            ("style", Expr::Str(s))
                                if m == "words" && !["long", "short", "narrow"].contains(&s.as_str()) =>
                            {
                                let msg = format!("`style: \"{s}\"` is not a way to say how long");
                                self.err(
                                    p,
                                    "H064",
                                    &msg,
                                    Some("long (in 20 minutes: unsaid), short (in 20 min.), narrow"),
                                );
                            }
                            ("first", Expr::Num(n)) if !["0", "1", "2", "3", "4", "5", "6"].contains(&n.as_str()) => {
                                self.err(
                                    p,
                                    "H064",
                                    &format!("`first: {n}`: a week starts on day 0 (Sunday) to 6"),
                                    None,
                                );
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        // The back end has no reader: there the zone is said (what is unsaid would be UTC).
        if self.server {
            let said = match zone {
                1 | 4 => match args.get(if zone == 1 { 1 } else { 2 }) {
                    Some(Expr::Object(fs)) => fs.iter().any(|(k, _)| k == "zone" || k.is_empty()),
                    Some(_) => true,
                    None => false,
                },
                2 => args.len() > 1,
                3 => args.len() > 2,
                _ => true,
            };
            if !said {
                let msg =
                    format!("on the back end `time.{m}` needs its zone: there is no reader whose zone it could be");
                let how = format!("{fix} (keep each person's `time.zone()` in their row and pass it; \"UTC\" where that is what is meant)");
                self.err(p, "H064", &msg, Some(&how));
            }
            if m == "zone" {
                let msg = "`time.zone()` is the reader's device's: the back end has none";
                self.err(
                    p,
                    "H092",
                    msg,
                    Some("read it in the page and keep it in the person's row; pass that to `time.clock(at, {zone})`"),
                );
            }
        }
        gives
    }

    // ---- models ----

    /// `Model`, or `Model.as(me)`, before an operation's name: the model, and whether it is asked as the page asks.
    fn model_recv(&mut self, recv: &Expr) -> Option<(String, bool)> {
        let is_model = |s: &Self, e: &Expr| match e {
            Expr::Id(g, _) if s.lookup(g).is_none() && s.schema.get(g).is_some() => Some(g.clone()),
            _ => None,
        };
        if let Some(g) = is_model(self, recv) {
            return Some((g, false));
        }
        let Expr::Call(c, args) = recv else { return None };
        let Expr::Member(o, m, _) = &**c else { return None };
        let g = is_model(self, o)?;
        if m != "as" {
            return None;
        }
        // (`me` here is the word, whatever the page may have called so.)
        if !matches!(args.as_slice(), [Expr::Id(n, _)] if n == "me") {
            let p = self.at(recv);
            let fix = format!("`{g}.as(me).find(…)`: with the rules of whoever made this call");
            self.err(p, "H064", &format!("`{g}.as` takes `me`, and nothing else"), Some(&fix));
        }
        Some((g, true))
    }

    /// A field's type as a row holds it (a reference is the key it points at).
    fn model_field(&self, model: &str, field: &str) -> Type {
        self.mtypes
            .get(model)
            .and_then(|fs| fs.iter().find(|f| f.0 == field))
            .map(|f| f.1.clone())
            .unwrap_or(Y::Unknown)
    }

    /// One value of a filter: the field's own type, a list of them (any of), none, or a word that compares.
    fn filter_value(&mut self, v: &Expr, t: &Type, k: &str) {
        match v {
            Expr::None => {}
            Expr::Call(c, args) if matches!(&**c, Expr::Id(w, _) if crate::model::WORDS.contains(&w.as_str()) && self.lookup(w).is_none()) =>
            {
                let Expr::Id(w, p) = &**c else { return };
                let texty = w == "startsWith";
                if (texty && *t != Y::Str) || !matches!(t, Y::Num | Y::Str | Y::Unknown) {
                    let msg = if texty {
                        format!("`startsWith` is for text, and `{k}` is {}", self.show(t))
                    } else {
                        format!("`{w}` compares numbers, times and text, and `{k}` is {}", self.show(t))
                    };
                    self.err(
                        *p,
                        "H064",
                        &msg,
                        Some("for this field: its value, a list of values (any of them), or none"),
                    );
                }
                let n = if w == "between" { 2 } else { 1 };
                if args.len() != n {
                    let fix = "after(t), before(t), between(a, b), startsWith(\"ab\")";
                    self.err(*p, "H064", &format!("`{w}` takes {n} value{}", if n == 1 { "" } else { "s" }), Some(fix));
                }
                for a in args {
                    self.fit(a, t, &format!("what `{w}` compares `{k}` with"));
                }
            }
            Expr::Array(xs) if xs.iter().all(|x| !matches!(x, Expr::Spread(_))) => {
                for x in xs {
                    self.fit(x, t, &format!("`{k}`"));
                }
            }
            _ => {
                let got = self.infer(v, Some(t));
                let list = matches!(&got, Y::Array(el) if self.fits(el, t));
                if !list && !self.fits(&strip(&got), t) {
                    let msg = format!("`{k}` is {}, not {}", self.show(t), self.show(&got));
                    let fix = "a filter's value is the field's own type, a list of them (any of), none, or after(…), before(…), between(a, b), startsWith(…)";
                    self.err(self.at(v), "H067", &msg, Some(fix));
                }
            }
        }
    }

    fn model_filter(&mut self, m: &crate::model::Info, e: &Expr, door: bool) {
        let have = |m: &crate::model::Info| {
            let all: Vec<&str> =
                m.fields.iter().filter(|f| f.plain() && !(door && f.hidden)).map(|f| f.name.as_str()).collect();
            format!("a filter of `{}` may name: {}", m.name, all.join(", "))
        };
        let pairs: Vec<(String, Option<&Expr>, Option<Type>, Pos)> = match e {
            Expr::Object(fs) if fs.iter().all(|(k, _)| !k.is_empty()) => {
                fs.iter().map(|(k, v)| (k.clone(), Some(v), None, self.at(v))).collect()
            }
            _ => {
                let p = self.at(e);
                let got = self.infer(e, None);
                match (self.fields(&got), &got) {
                    (Some(fs), _) => fs.into_iter().map(|(k, t)| (k, None, Some(t), p)).collect(),
                    (None, Y::Unknown) => Vec::new(),
                    _ => {
                        let msg = format!("a filter is a record of `{}`'s fields, not {}", m.name, self.show(&got));
                        self.err(p, "H067", &msg, Some("`{room: id}`, or `{}` for every row"));
                        Vec::new()
                    }
                }
            }
        };
        for (k, v, got, p) in pairs {
            // `any: [filter, filter]`: a row that passes one of them. (In a model with a
            // field called `any`, the word is that field.)
            if k == "any" && m.field("any").is_none() {
                match v {
                    Some(Expr::Array(alts)) if alts.iter().all(|a| matches!(a, Expr::Object(_))) => {
                        for a in alts {
                            if matches!(a, Expr::Object(fs) if fs.iter().any(|(k, _)| k == "any")) {
                                let fix = "one level: `{room: id, any: [{from: me}, {to: me}]}`; for more, two finds";
                                self.err(self.at(a), "H064", "an `any` does not hold another `any`", Some(fix));
                            } else {
                                self.model_filter(m, a, door);
                            }
                        }
                    }
                    _ => {
                        let fix =
                            "`{room: id, any: [{thread: none}, {shown: true}]}`: the rows of the room that pass either";
                        self.err(p, "H064", "`any` in a filter is a list of filters, written out", Some(fix));
                        if let Some(v) = v {
                            self.infer(v, None);
                        }
                    }
                }
                continue;
            }
            let Some(f) = m.field(&k) else {
                let fix = near(&k, m.fields.iter().map(|f| f.name.as_str())).unwrap_or_else(|| have(m));
                self.err(p, "H063", &format!("{} has no field `{k}`", m.name), Some(&fix));
                if let Some(v) = v {
                    self.infer(v, None);
                }
                continue;
            };
            if !f.plain() {
                let msg = format!(
                    "`{k}` is kept as {}: a filter cannot look inside it",
                    if f.kind == 'y' { "bytes" } else { "JSON" }
                );
                self.err(
                    p,
                    "H064",
                    &msg,
                    Some("filter on a plain field, and narrow the rest with `.filter(…)` on what comes back"),
                );
            } else if door && f.hidden {
                let msg = format!("`{}.{k}` is hidden from the page: it cannot filter on it", m.name);
                self.err(p, "H112", &msg, Some("filter on it in a `server fn`"));
            }
            let t = strip(&self.model_field(&m.name, &k));
            match (v, got) {
                (Some(v), _) => self.filter_value(v, &t, &k),
                (None, Some(got)) => {
                    let list = matches!(&got, Y::Array(el) if self.fits(el, &t));
                    if !list && !self.fits(&strip(&got), &t) {
                        let msg = format!("`{k}` is {}, not {}", self.show(&t), self.show(&got));
                        self.err(p, "H067", &msg, None);
                    }
                }
                _ => {}
            }
        }
    }

    /// The options of a `find`; what comes back is the fields `with` follows.
    fn model_options(&mut self, m: &crate::model::Info, e: &Expr, door: bool) -> Vec<String> {
        let mut with = Vec::new();
        let Expr::Object(fs) = e else {
            let want = Y::Rec(vec![
                ("order".into(), opt(Y::Str)),
                ("limit".into(), opt(Y::Num)),
                ("last".into(), opt(Y::Num)),
            ]);
            self.fit(e, &want, "the options of `find`");
            return with;
        };
        // (Through the door, a private field can be neither followed nor ordered by: either would tell.)
        let refs: Vec<&str> = m
            .fields
            .iter()
            .filter(|f| f.refm.is_some() && !(door && (f.hidden || f.private)))
            .map(|f| f.name.as_str())
            .collect();
        for (k, v) in fs {
            let p = self.at(v);
            match k.as_str() {
                "order" => {
                    self.fit(v, &Y::Str, "`order`");
                    if let Expr::Str(s) = v {
                        let words: Vec<&str> = s.split_whitespace().collect();
                        let field = words
                            .first()
                            .and_then(|w| m.field(w))
                            .filter(|f| f.plain() && !(door && (f.hidden || f.private)));
                        let way = matches!(words.get(1), None | Some(&"asc") | Some(&"desc")) && words.len() <= 2;
                        if field.is_none() || !way {
                            let names: Vec<&str> = m
                                .fields
                                .iter()
                                .filter(|f| f.plain() && !(door && (f.hidden || f.private)))
                                .map(|f| f.name.as_str())
                                .collect();
                            let fix = words.first().and_then(|w| near(w, names.iter().copied())).unwrap_or_else(|| {
                                format!(
                                    "a field, then `desc` if wanted: \"{} desc\"; the fields: {}",
                                    names.first().unwrap_or(&"at"),
                                    names.join(", ")
                                )
                            });
                            self.err(
                                p,
                                "H064",
                                &format!("`order: \"{s}\"` does not name a field of {}", m.name),
                                Some(&fix),
                            );
                        }
                    }
                }
                "limit" | "last" | "window" => {
                    self.fit(v, &Y::Num, &format!("`{k}`"));
                }
                "after" => {
                    let got = strip(&self.infer(v, None));
                    let key = self.model_field(&m.name, &m.key);
                    if !self.fits(&got, &key) && !self.fits(&got, &Y::Shape(m.name.clone())) {
                        let msg =
                            format!("`after` is the last row you have, or its key, and this is {}", self.show(&got));
                        self.err(p, "H067", &msg, Some("`{limit: 20, after: rows.at(-1)}`"));
                    }
                }
                "with" => match v {
                    Expr::Array(xs) if xs.iter().all(|x| matches!(x, Expr::Str(_))) => {
                        for x in xs {
                            let Expr::Str(n) = x else { continue };
                            if refs.contains(&n.as_str()) {
                                with.push(n.clone());
                            } else {
                                let fix = if refs.is_empty() {
                                    format!("{} has no field that points at another model", m.name)
                                } else {
                                    format!("the references of {}: {}", m.name, refs.join(", "))
                                };
                                self.err(
                                    p,
                                    "H063",
                                    &format!("`with` follows a reference, and `{n}` is not one"),
                                    Some(&fix),
                                );
                            }
                        }
                    }
                    _ => self.err(
                        p,
                        "H064",
                        "`with` is a list of field names, written out",
                        Some("`with: [\"from\"]`: the type of what comes back depends on it"),
                    ),
                },
                _ => {
                    let fix = near(k, ["order", "limit", "last", "after", "with", "window"].into_iter())
                        .unwrap_or_else(|| "the options: order, limit, last, after, with, window".into());
                    self.err(p, "H063", &format!("`find` has no option `{k}`"), Some(&fix));
                    self.infer(v, None);
                }
            }
        }
        with
    }

    /// `T.find(filter, {order, window: n})`: what a list kept a window at a time needs
    /// (docs/models.md#a-long-list-a-window-at-a-time). `live`: it is a `live` value's own read.
    fn window_checks(
        &mut self,
        m: &crate::model::Info,
        filter: Option<&Expr>,
        options: &Expr,
        w: &Expr,
        live: bool,
        p: Pos,
    ) {
        let at = self.at(w);
        let Expr::Object(fs) = options else { return };
        if !live {
            let msg = "`window` keeps a list a window at a time, and only a `live` value is kept: this read is read once, whole";
            let fix = format!("`live rows = {}.find({{…}}, {{order: \"at desc\", window: 200}}) else []`; or `limit` and `after` here", m.name);
            self.err(at, "H327", msg, Some(&fix));
            return;
        }
        if m.local {
            let msg = format!(
                "`{}` is a `local model`: its rows are in the page already, and are not sent a window at a time",
                m.name
            );
            self.err(
                at,
                "H329",
                &msg,
                Some("take `window` out, and draw the list with `for … virtual`: it draws only the rows in view"),
            );
            return;
        }
        if let Some((k, v)) = fs.iter().find(|(k, _)| matches!(k.as_str(), "limit" | "last" | "after" | "with")) {
            let msg = format!("a list kept a window at a time has no `{k}`");
            let fix = match k.as_str() {
                "with" => "take `with` out: a window does not follow references (read the row they point at where the row is drawn, `Customer.get(o.customer)`)",
                _ => "take it out: the list is as long as the read's count, and the rows come a window at a time as they are scrolled to",
            };
            self.err(self.at(v), "H330", &msg, Some(fix));
        }
        if let Expr::Num(n) = w {
            let ok = n.parse::<f64>().is_ok_and(|n| n.fract() == 0.0 && (10.0..=1000.0).contains(&n));
            if !ok {
                let msg = format!("`window: {n}`: a window is a whole number of rows from 10 to 1000");
                self.err(
                    at,
                    "H331",
                    &msg,
                    Some("`window: 200`: some screenfuls, so that a scroll seldom waits for one"),
                );
            }
        }
        let order = fs.iter().find(|(k, _)| k == "order").map(|(_, v)| v);
        let field = match order {
            Some(Expr::Str(s)) => s.split_whitespace().next().map(str::to_string),
            Some(v) => {
                let msg = "the order of a list kept a window at a time is written out";
                self.err(self.at(v), "H328", msg, Some("`order: \"placed desc\"`: a field, then `desc` if wanted"));
                return;
            }
            None => {
                let msg = "a list kept a window at a time is kept in an order, and this read says none";
                let fix = format!(
                    "`{{order: \"{} desc\", window: …}}`: a field, then `desc` if wanted; rows that are equal in it come by their key",
                    m.fields.iter().find(|f| f.name != m.key && f.plain()).map(|f| f.name.as_str()).unwrap_or("at")
                );
                self.err(p, "H328", &msg, Some(&fix));
                return;
            }
        };
        // Each window's first row is found along an index of its order: one that puts the rows in
        // it, after any of the filter's fields (or the key, which has its own).
        let Some(field) = field.filter(|f| m.field(f).is_some()) else { return };
        let named: Vec<&str> = match filter {
            Some(Expr::Object(fs)) => fs.iter().map(|(k, _)| k.as_str()).collect(),
            _ => Vec::new(),
        };
        let served = field == m.key
            || m.field(&field).is_some_and(|f| f.unique)
            || m.indexes.iter().chain(m.uniques.iter()).any(|ix| {
                ix.iter()
                    .position(|x| *x == field)
                    .is_some_and(|at| ix[..at].iter().all(|x| named.contains(&x.as_str())))
            });
        if !served {
            let msg = format!("no index of `{}` is in the order of `{field}`: each window's first row would be looked for along the whole table", m.name);
            let fix = format!("in the model: `index {field}` (or the filter's fields first: `index shop, {field}`)");
            self.err(self.at(order.unwrap()), "H332", &msg, Some(&fix));
        }
    }

    /// The options of a `search`: `order` ("rank", or a field as `find` has it), `limit`,
    /// `after`, and `snippet: {field, around, mark}`.
    fn search_options(&mut self, m: &crate::model::Info, e: &Expr, door: bool) {
        let Expr::Object(fs) = e else {
            let want = Y::Rec(vec![("order".into(), opt(Y::Str)), ("limit".into(), opt(Y::Num))]);
            self.fit(e, &want, "the options of `search`");
            return;
        };
        // (What `find` has too is checked as `find`'s.)
        let mut shared = Vec::new();
        for (k, v) in fs {
            let p = self.at(v);
            match k.as_str() {
                "order" if matches!(v, Expr::Str(s) if s.trim() == "rank") => {}
                "order" | "limit" | "after" => shared.push((k.clone(), v.clone())),
                "snippet" => {
                    let Expr::Object(parts) = v else {
                        let want = Y::Rec(vec![
                            ("field".into(), opt(Y::Str)),
                            ("around".into(), opt(Y::Num)),
                            ("mark".into(), opt(Y::Str)),
                        ]);
                        self.fit(v, &want, "`snippet`");
                        continue;
                    };
                    for (k, v) in parts {
                        let p = self.at(v);
                        match k.as_str() {
                            "field" => {
                                self.fit(v, &Y::Str, "`snippet.field`");
                                if let Expr::Str(n) = v {
                                    if !m.fulltext.contains(n) {
                                        let msg = format!(
                                            "a snippet is of a field in the full-text index, and `{n}` is not in {}'s",
                                            m.name
                                        );
                                        let fix = format!("the index has: {}", m.fulltext.join(", "));
                                        self.err(p, "H063", &msg, Some(&fix));
                                    }
                                }
                            }
                            "around" => {
                                self.fit(v, &Y::Num, "`snippet.around`");
                                if let Expr::Num(n) = v {
                                    if !n.parse::<f64>().is_ok_and(|x| x.fract() == 0.0 && (1.0..=64.0).contains(&x)) {
                                        let msg = format!("`around: {n}` is not a number of words from 1 to 64");
                                        self.err(
                                            p,
                                            "H064",
                                            &msg,
                                            Some("`snippet: {around: 12}`: about twelve words of the text"),
                                        );
                                    }
                                }
                            }
                            "mark" => {
                                self.fit(v, &Y::Str, "`snippet.mark`");
                            }
                            _ => {
                                let fix = near(k, ["field", "around", "mark"].into_iter())
                                    .unwrap_or_else(|| "a snippet has: field, around, mark".into());
                                self.err(p, "H063", &format!("`snippet` has no `{k}`"), Some(&fix));
                                self.infer(v, None);
                            }
                        }
                    }
                }
                _ => {
                    let fix = near(k, ["order", "limit", "after", "snippet"].into_iter())
                        .unwrap_or_else(|| "the options: order, limit, after, snippet".into());
                    self.err(p, "H063", &format!("`search` has no option `{k}`"), Some(&fix));
                    self.infer(v, None);
                }
            }
        }
        if !shared.is_empty() {
            self.model_options(m, &Expr::Object(shared), door);
        }
    }

    /// `T.count(filter, {by})`, `T.sum(filter, field or [fields], {by, order, limit})`, `min`, `max`:
    /// what it gives. With `by` (or several fields), a list of records: the fields grouped by,
    /// and `count` or each field taken; else one number (`sum`) or the field's value (`min`, `max`).
    fn model_groups(&mut self, m: &crate::model::Info, op: &str, args: &[Expr], door: bool, call: &str) -> Type {
        let counting = op == "count";
        let names = |s: &mut Self, e: &Expr, what: &str| -> Option<Vec<String>> {
            match e {
                Expr::Str(n) => Some(vec![n.clone()]),
                Expr::Array(xs) if xs.iter().all(|x| matches!(x, Expr::Str(_))) => {
                    Some(xs.iter().map(|x| if let Expr::Str(n) = x { n.clone() } else { String::new() }).collect())
                }
                e => {
                    let msg = format!("`{call}` names {what} written out, as a text or a list of texts");
                    let fix = format!("`{}.{op}({{}}, \"total\", {{by: [\"day\"]}})`", m.name);
                    s.err(s.at(e), "H165", &msg, Some(&fix));
                    None
                }
            }
        };
        let mut by: Vec<String> = Vec::new();
        let mut said_by = false;
        let options = if counting { args.get(1) } else { args.get(2) };
        if let Some(o) = options {
            match o {
                Expr::Object(fs) => {
                    for (k, v) in fs {
                        match k.as_str() {
                            "by" => {
                                said_by = true;
                                by = names(self, v, "the fields it groups by").unwrap_or_default();
                            }
                            "limit" => {
                                self.fit(v, &Y::Num, "`limit`");
                            }
                            "order" => {
                                self.fit(v, &Y::Str, "`order`");
                            }
                            _ => {
                                let msg = format!("`{call}` has no option `{k}`");
                                self.err(self.at(v), "H165", &msg, Some("it has `by` (the fields to group by), `order` (\"count desc\") and `limit` (1000 groups unless said; 10000 at most)"));
                            }
                        }
                    }
                }
                e => {
                    let msg = format!("the options of `{call}` are a record");
                    self.err(self.at(e), "H165", &msg, Some("`{by: [\"kind\"], order: \"count desc\", limit: 10}`"));
                }
            }
        }
        let taken = if counting { Vec::new() } else { names(self, &args[1], "the field it takes").unwrap_or_default() };
        let several = !counting && matches!(&args[1], Expr::Array(_));
        let mut fields: Vec<(String, Type)> = Vec::new();
        let at = self.at(&args[0]);
        let check = |s: &mut Self, name: &str, adding: bool| -> Type {
            let Some(f) = m.field(name) else {
                let fix =
                    format!("it has: {}", m.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", "));
                s.err(at, "H165", &format!("{} has no field `{name}`", m.name), Some(&fix));
                return Y::Unknown;
            };
            if !f.plain() || (door && (f.hidden || f.private)) {
                let msg = format!(
                    "`{}.{name}` cannot be taken together here: it is {}",
                    m.name,
                    if f.plain() { "kept from the page" } else { "a record or bytes" }
                );
                s.err(
                    at,
                    "H165",
                    &msg,
                    Some("group by, and take, fields of a value that compares: a text, a number, a bool, a reference"),
                );
            }
            let t = strip(&s.model_field(&m.name, name));
            if adding && op == "sum" && !matches!(t, Y::Num) {
                let msg = format!("`{}.{name}` is not a number, and `sum` adds numbers", m.name);
                s.err(at, "H165", &msg, Some("`min` and `max` take a text or a time too"));
            }
            if adding && op != "sum" && matches!(t, Y::Bool) {
                s.err(at, "H165", &format!("`{}.{name}` is a bool: `{op}` takes a number or a text", m.name), None);
            }
            t
        };
        for name in &by {
            let t = check(self, name, false);
            let t = if m.field(name).is_some_and(|f| f.opt) { opt(t) } else { t };
            fields.push((name.clone(), t));
        }
        if counting {
            if by.iter().any(|n| n == "count") {
                let msg = format!("`{call}` gives each group's `count`, and groups by a field of that name");
                self.err(
                    at,
                    "H165",
                    &msg,
                    Some("take it with `sum` (`T.sum(filter, \"count\", {by})`), or group by another field"),
                );
            }
            fields.push(("count".into(), Y::Num));
        } else {
            for name in &taken {
                let t = check(self, name, true);
                if by.contains(name) {
                    let msg = format!("`{call}` groups by `{name}` and takes it too");
                    self.err(
                        at,
                        "H165",
                        &msg,
                        Some("a field is either what the rows are grouped by or what is taken of them"),
                    );
                }
                fields.push((name.clone(), if op == "sum" { Y::Num } else { opt(t) }));
            }
        }
        if !said_by && !several {
            return match op {
                "count" => Y::Num,
                "sum" => Y::Num,
                _ => fields.pop().map(|f| f.1).unwrap_or(Y::Unknown),
            };
        }
        Y::Array(Box::new(Y::Rec(fields)))
    }

    /// A row to add (`adding`), or the changes to one.
    fn model_row(&mut self, m: &crate::model::Info, e: &Expr, door: bool, adding: bool, call: &str) {
        // What the page may not give: a hidden field, and one filled from who is signed in.
        let kept_back = |f: &crate::model::Field| door && (f.hidden || f.fill == Some("me"));
        let real = |s: &Self, f: &crate::model::Field| {
            let t = strip(&s.model_field(&m.name, &f.name));
            if f.opt {
                opt(t)
            } else {
                t
            }
        };
        match e {
            Expr::Object(fs) if fs.iter().all(|(k, _)| !k.is_empty()) => {
                for (k, v) in fs {
                    let p = self.at(v);
                    let Some(f) = m.field(k) else {
                        let fix = near(k, m.fields.iter().map(|f| f.name.as_str())).unwrap_or_else(|| {
                            format!(
                                "it has: {}",
                                m.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")
                            )
                        });
                        self.err(p, "H063", &format!("{} has no field `{k}`", m.name), Some(&fix));
                        self.infer(v, None);
                        continue;
                    };
                    if door && f.fill == Some("me") {
                        let msg = format!("`{}.{k}` is filled from who is signed in: the page cannot give it", m.name);
                        self.err(p, "H112", &msg, Some("leave it out; the back end puts it there"));
                    } else if door && f.hidden {
                        let msg = format!("`{}.{k}` is hidden from the page: it cannot be given there", m.name);
                        self.err(
                            p,
                            "H112",
                            &msg,
                            Some("set it in a `server fn`, or in a hook: `server before T.add(m)`"),
                        );
                    } else if door && !adding && m.changes.as_ref().is_some_and(|named| !named.contains(k)) {
                        let named = m.changes.clone().unwrap_or_default();
                        let msg = format!("no `change` rule of `{}` names `{k}`: the page may not change it", m.name);
                        let fix = format!(
                            "the page may change: {}; name `{k}` in a rule (`change {k} if …`), or change it in a `server fn`",
                            named.join(", ")
                        );
                        self.err(p, "H112", &msg, Some(&fix));
                    } else if !adding && *k == m.key {
                        let fix =
                            format!("`{}.set(key, {{…}})`: the key goes first; another key is another row", m.name);
                        self.err(
                            p,
                            "H064",
                            &format!("`{k}` is the key of {}, and a row's key does not change", m.name),
                            Some(&fix),
                        );
                    }
                    // `inc(n)`: what to add to a number, in a change.
                    if let Expr::Call(c, xs) = v {
                        if matches!(&**c, Expr::Id(n, _) if n == "inc" && self.lookup("inc").is_none()) {
                            let number =
                                matches!(&f.ty, Ty::Name(t, _) if matches!(t.as_str(), "number" | "int" | "time"));
                            if adding || !number || f.refm.is_some() {
                                let msg = if adding {
                                    format!("`inc(…)` adds to a field a row has: in `{call}`'s row `{k}` is given its first value")
                                } else {
                                    format!("`{}.{k}` is not a number, and `inc(…)` adds to a number", m.name)
                                };
                                let fix = if adding {
                                    format!("give the value itself here (`{k}: 1`); `inc(1)` belongs in the changes: `{}.put(row, {{{k}: inc(1)}})`", m.name)
                                } else {
                                    "`inc(n)` is for a `number`, `int` or `time` field; give this one its value"
                                        .to_string()
                                };
                                self.err(p, "H164", &msg, Some(&fix));
                            }
                            match &xs[..] {
                                [x] => {
                                    self.fit(x, &Y::Num, "what `inc` adds");
                                }
                                _ => self.err(
                                    p,
                                    "H164",
                                    "`inc` takes one number: what to add",
                                    Some("`inc(1)`, `inc(-1)`, `inc(c.count)`"),
                                ),
                            }
                            continue;
                        }
                    }
                    let t = real(self, f);
                    self.fit(v, &t, &format!("`{k}`"));
                }
                if adding {
                    let missing: Vec<&str> = m
                        .fields
                        .iter()
                        .filter(|f| !f.optional() && !kept_back(f) && !fs.iter().any(|(k, _)| *k == f.name))
                        .map(|f| f.name.as_str())
                        .collect();
                    if !missing.is_empty() {
                        let msg = format!("`{call}` needs `{}`", missing.join("`, `"));
                        self.err(
                            self.at(e),
                            "H067",
                            &msg,
                            Some(
                                "a field with a default, or one that may be none, may be left out; the rest are given",
                            ),
                        );
                    }
                }
            }
            _ => {
                let fields: Vec<(String, Type)> = m
                    .fields
                    .iter()
                    .filter(|f| !kept_back(f) && (adding || f.name != m.key))
                    .map(|f| {
                        let t = real(self, f);
                        (f.name.clone(), if adding && !f.optional() { t } else { opt(t) })
                    })
                    .collect();
                self.fit(e, &Y::Rec(fields), &format!("what `{call}` takes"));
            }
        }
    }

    /// An operation of a model: `Message.find({room: id}, {order: "at"})`.
    fn model_call(&mut self, name: &str, op: &str, args: &[Expr], p: Pos, as_me: bool) -> Type {
        // (Only the read a `live` value is: not one inside its arguments.)
        let live_top = std::mem::take(&mut self.live_top);
        let Some(m) = self.schema.get(name).cloned() else { return Y::Unknown };
        let row = Y::Shape(name.to_string());
        let call = format!("{name}.{op}");
        if m.local && self.server {
            let msg = format!("`{name}` is a `local model`, kept in the browser: the back end cannot reach it");
            self.err(p, "H113", &msg, Some("make it a `model`, or hand the back end what it needs as an argument"));
        }
        if as_me && (!self.server || m.local) {
            let msg =
                format!("`{name}.as(me)` is for a `server fn`: there it asks with the rules of whoever is calling");
            self.err(
                p,
                "H113",
                &msg,
                Some("in the page, a model on the back end is always asked that way: write the operation alone"),
            );
        }
        let door = !m.local && (!self.server || as_me);
        let known = crate::model::READS.contains(&op) || crate::model::WRITES.contains(&op);
        if !known {
            self.each(args);
            let all = crate::model::READS.iter().chain(crate::model::WRITES).copied();
            let fix = if op == "as" {
                format!("`{name}.as(me).find(…)`: `as` goes before an operation")
            } else {
                near(op, all).unwrap_or_else(|| {
                    "a model has get, one, find, count, has, add, addAll, set, setAll, take, del".into()
                })
            };
            self.err(p, "H063", &format!("a model has no `{op}`"), Some(&fix));
            return Y::Unknown;
        }
        // (`readonly T`: this program reads the model, and another app writes it.)
        if m.readonly && crate::model::WRITES.contains(&op) {
            self.each(args);
            let msg = format!("this program only reads `{name}` (`readonly {name}`), and `{call}` writes it");
            let fix = format!("write it in the app that owns `{name}`; or take `{name}` off the `readonly` line");
            self.err(p, "H118", &msg, Some(&fix));
            return Y::Fail(Box::new(Y::Unknown));
        }
        // (`search`, `searchCount`: only a model with a full-text index has them.)
        if crate::model::SEARCHES.contains(&op) && m.fulltext.is_empty() {
            self.each(args);
            let msg = format!("`{name}` has no full-text index, so there is nothing for `{call}` to look in");
            let texts: Vec<&str> = m
                .fields
                .iter()
                .filter(|f| matches!(&f.ty, Ty::Name(t, _) if t == "string") && f.refm.is_none())
                .filter(|f| !f.hidden && !f.private && f.name != m.key)
                .map(|f| f.name.as_str())
                .collect();
            let fix = format!(
                "in the model: `index {} fulltext` (its `string` fields that are neither hidden nor private)",
                if texts.is_empty() { "text".to_string() } else { texts.join(", ") }
            );
            self.err(p, "H110", &msg, Some(&fix));
            return Y::Fail(Box::new(Y::Unknown));
        }
        if door && !m.open(op) {
            let rule = if op == "put" && !m.local && !m.rules.contains_key("add") {
                "add"
            } else {
                crate::model::Info::rule_of(op)
            };
            let who = if as_me { "nobody may through `.as(me)`" } else { "the page may not" };
            let msg = format!("`{name}` has no `{rule}` rule, so {who}: `{call}` is closed");
            let fix = format!("say who may, in the model: `{rule} anyone`, `{rule} if me != none`, `{rule} if owner == me`; or do it in a `server fn`");
            self.err(p, "H112", &msg, Some(&fix));
        }
        // Rows taken together: the back end's own code, or a `server fn`'s `T.as(me)`.
        let grouping = crate::model::GROUPS.contains(&op) || (op == "count" && args.len() > 1);
        if grouping && door && !as_me {
            self.each(args);
            let msg = format!("`{call}` takes rows together, and that is the back end's to ask: the page reads rows");
            let fix = format!("ask it in a `server fn` and return what the page may know; there `{name}.as(me).{op}(…)` asks it under the rules, as this page would");
            self.err(p, "H165", &msg, Some(&fix));
            return Y::Fail(Box::new(Y::Unknown));
        }
        let (least, most, form) = match op {
            "get" => (1, 1, "(key)"),
            "count" => (0, 2, "(filter, {by, order, limit})"),
            "sum" | "min" | "max" => (2, 3, "(filter, field, {by, order, limit})"),
            "one" | "has" => (0, 1, "(filter)"),
            "find" => (0, 2, "(filter, options)"),
            "search" => (1, 3, "(words, filter, options)"),
            "searchCount" => (1, 2, "(words, filter)"),
            "add" => (1, 1, "(row)"),
            "addAll" => (1, 1, "(rows)"),
            "set" => (2, 2, "(key, changes)"),
            "setAll" => (2, 2, "(filter, changes)"),
            "take" => (2, 3, "(filter, changes, {order})"),
            "put" => (1, 2, "(row, changes)"),
            _ => (1, 1, "(key or filter)"),
        };
        if args.len() < least || args.len() > most || args.iter().any(|a| matches!(a, Expr::Spread(_))) {
            self.each(args);
            self.err(p, "H064", &format!("`{call}` takes {form}"), Some(&format!("`{call}{form}`")));
            return Y::Fail(Box::new(Y::Unknown));
        }
        let key = self.model_field(name, &m.key);
        let out = match op {
            "get" => {
                self.fit(&args[0], &key, &format!("the key `{call}` takes"));
                opt(row)
            }
            "count" | "sum" | "min" | "max" if grouping => {
                self.model_filter(&m, &args[0], door);
                self.model_groups(&m, op, args, door, &call)
            }
            "one" | "count" | "has" => {
                if let Some(f) = args.first() {
                    self.model_filter(&m, f, door);
                }
                match op {
                    "one" => opt(row),
                    "count" => Y::Num,
                    _ => Y::Bool,
                }
            }
            "find" => {
                if let Some(f) = args.first() {
                    self.model_filter(&m, f, door);
                }
                let with = match args.get(1) {
                    Some(o) => self.model_options(&m, o, door),
                    None => Vec::new(),
                };
                // `window: n`: a list as long as the read's count, a place not come yet none.
                let window = match args.get(1) {
                    Some(Expr::Object(fs)) => fs.iter().find(|(k, _)| k == "window").map(|(_, v)| v.clone()),
                    _ => None,
                };
                if let Some(w) = window {
                    self.window_checks(&m, args.first(), &args[1], &w, live_top && !as_me, p);
                    Y::Array(Box::new(opt(row)))
                } else if with.is_empty() {
                    Y::Array(Box::new(row))
                } else {
                    // The rows with each reference followed: the row it points at, as far as it may be read.
                    let mut fields = self.shapes.get(name).cloned().unwrap_or_default();
                    for (k, t) in fields.iter_mut() {
                        if let Some(target) = m.field(k).filter(|_| with.contains(k)).and_then(|f| f.refm.clone()) {
                            *t = opt(Y::Shape(target));
                        }
                    }
                    Y::Array(Box::new(Y::Rec(fields)))
                }
            }
            // Full-text search: the rows that hold the words, each with how well it matches
            // and a piece of its text; or how many there are.
            "search" | "searchCount" => {
                self.fit(&args[0], &Y::Str, &format!("the words `{call}` looks for"));
                if let Some(f) = args.get(1) {
                    self.model_filter(&m, f, door);
                }
                if op == "searchCount" {
                    Y::Num
                } else {
                    if let Some(o) = args.get(2) {
                        self.search_options(&m, o, door);
                    }
                    let mut fields = self.shapes.get(name).cloned().unwrap_or_default();
                    fields.push(("rank".into(), Y::Num));
                    fields.push(("snippet".into(), Y::Str));
                    Y::Array(Box::new(Y::Rec(fields)))
                }
            }
            "add" => {
                self.model_row(&m, &args[0], door, true, &call);
                row
            }
            "addAll" => {
                match &args[0] {
                    Expr::Array(xs) if xs.iter().all(|x| !matches!(x, Expr::Spread(_))) => {
                        for x in xs {
                            self.model_row(&m, x, door, true, &call);
                        }
                    }
                    a => match self.infer(a, None) {
                        Y::Array(_) | Y::Unknown => {}
                        t => {
                            let msg = format!("`{call}` takes a list of rows, and this is {}", self.show(&t));
                            self.err(self.at(a), "H067", &msg, Some("one row is `add`"));
                        }
                    },
                }
                Y::Array(Box::new(row))
            }
            "set" => {
                self.fit(&args[0], &key, &format!("the key `{call}` takes"));
                self.model_row(&m, &args[1], door, false, &call);
                row
            }
            // The row by its key or a set that may not repeat: changed if it is there, else added.
            "put" => {
                self.model_row(&m, &args[0], door, true, &call);
                if let Expr::Object(fs) = &args[0] {
                    // (What the row will hold once added counts: `= me`, a default; never a key made anew.)
                    let given = |n: &str| {
                        fs.iter().any(|(k, v)| k == n && !matches!(v, Expr::None))
                            || m.field(n).is_some_and(|f| f.fill == Some("me") || (f.lit.is_some() && n != m.key))
                    };
                    let mut sets: Vec<Vec<String>> = vec![vec![m.key.clone()]];
                    sets.extend(m.fields.iter().filter(|f| f.unique).map(|f| vec![f.name.clone()]));
                    sets.extend(m.uniques.iter().cloned());
                    if !sets.iter().any(|s| s.iter().all(|n| given(n))) {
                        let said: Vec<String> = sets.iter().map(|s| format!("`{}`", s.join("`, `"))).collect();
                        let msg = format!("`{call}` finds its row by the key or by a set that may not repeat, and this row gives none of them whole");
                        let fix = format!("give {}; a field that may not repeat is said in the model (`slug: string unique`, or a line `unique day, name`)", said.join(", or "));
                        self.err(self.at(&args[0]), "H164", &msg, Some(&fix));
                    }
                }
                if let Some(c) = args.get(1) {
                    self.model_row(&m, c, door, false, &call);
                }
                row
            }
            "setAll" => {
                self.model_filter(&m, &args[0], door);
                self.model_row(&m, &args[1], door, false, &call);
                Y::Num
            }
            // The first row the filter finds, changed: or none.
            "take" => {
                self.model_filter(&m, &args[0], door);
                self.model_row(&m, &args[1], door, false, &call);
                if let Some(o) = args.get(2) {
                    let other = match o {
                        Expr::Object(fs) => fs.iter().find(|(k, _)| k != "order").map(|(k, v)| (k.clone(), self.at(v))),
                        _ => None,
                    };
                    match other {
                        Some((k, at)) => {
                            let msg = format!("`{call}` has no option `{k}`");
                            let fix = format!("it has `order`: `{call}(filter, changes, {{order: \"at\"}})`; one row is taken, the first in that order");
                            self.err(at, "H064", &msg, Some(&fix));
                        }
                        None => {
                            self.model_options(&m, o, door);
                        }
                    }
                }
                opt(row)
            }
            _ => {
                // A key, or a filter.
                match &args[0] {
                    f @ Expr::Object(_) => self.model_filter(&m, f, door),
                    a => {
                        let got = strip(&self.infer(a, None));
                        if self.fields(&got).is_some() {
                            self.model_filter(&m, a, door);
                        } else if !self.fits(&got, &key) {
                            let msg = format!(
                                "`{call}` takes a key ({}) or a filter, and this is {}",
                                self.show(&key),
                                self.show(&got)
                            );
                            self.err(
                                self.at(a),
                                "H067",
                                &msg,
                                Some("`del(id)`, or `del({room: id})` for every row that matches"),
                            );
                        }
                    }
                }
                Y::Num
            }
        };
        Y::Fail(Box::new(out))
    }

    /// The model whose row `t` is, if that model hides anything from the page: a row by
    /// name, or a record of exactly a model's fields (what `find` with `with:` gives, and
    /// `search`, which adds `rank` and `snippet`).
    fn hiding(&self, t: &Type) -> Option<&crate::model::Info> {
        let hides = |m: &&crate::model::Info| !m.local && m.fields.iter().any(|f| f.hidden || f.private);
        match t {
            Y::Shape(n) => self.schema.get(n).filter(hides),
            Y::Rec(fs) => self.schema.models.iter().filter(hides).find(|m| {
                // (Or those fields and then `rank` and `snippet`: what `search` gives.)
                let n = m.fields.len();
                let found = fs.len() == n + 2 && fs[n].0 == "rank" && fs[n + 1].0 == "snippet";
                (fs.len() == n || found) && m.fields.iter().zip(fs).all(|(f, (k, _))| &f.name == k)
            }),
            _ => None,
        }
    }

    /// Whether a value of this type can hold bytes.
    fn holds_bytes(&self, t: &Type, seen: &mut Vec<String>) -> bool {
        match t {
            Y::Bytes => true,
            Y::Array(t) | Y::Opt(t) | Y::Fail(t) => self.holds_bytes(t, seen),
            Y::Rec(fs) => fs.iter().any(|(_, t)| self.holds_bytes(t, seen)),
            Y::Shape(n) if !seen.contains(n) => {
                seen.push(n.clone());
                let fs = self.mtypes.get(n).or_else(|| self.shapes.get(n));
                fs.is_some_and(|fs| fs.iter().any(|(_, t)| self.holds_bytes(t, seen)))
            }
            _ => false,
        }
    }

    /// Whether a value of this type can hold a row of a model that hides a field.
    fn holds_hidden(&self, t: &Type, seen: &mut Vec<String>) -> bool {
        match t {
            Y::Array(t) | Y::Opt(t) | Y::Fail(t) => self.holds_hidden(t, seen),
            _ if self.hiding(t).is_some() => true,
            Y::Rec(fs) => fs.iter().any(|(_, t)| self.holds_hidden(t, seen)),
            Y::Shape(n) if !seen.contains(n) => {
                seen.push(n.clone());
                self.shapes.get(n).is_some_and(|fs| fs.iter().any(|(_, t)| self.holds_hidden(t, seen)))
            }
            _ => false,
        }
    }

    /// Where the hidden fields stand in a value of type `t`, for the door to leave them
    /// out of what a `server fn` returns: `["a", plan]` each item of a list, `["m",
    /// [hidden…], {field: plan}]` a record (a model's row, when it names hidden fields),
    /// `["$", shape]` a shape, whose own plan goes into `shapes`. None: nothing to leave out.
    fn hide_plan(&self, t: &Type, shapes: &mut std::collections::BTreeMap<String, String>) -> Option<String> {
        if !self.holds_hidden(t, &mut Vec::new()) {
            return None;
        }
        match t {
            Y::Array(t) => self.hide_plan(t, shapes).map(|p| format!("[\"a\",{p}]")),
            Y::Opt(t) | Y::Fail(t) => self.hide_plan(t, shapes),
            Y::Shape(n) if self.schema.get(n).is_none() => {
                if !shapes.contains_key(n) {
                    shapes.insert(n.clone(), String::new());
                    let fs = self.shapes.get(n).cloned().unwrap_or_default();
                    let plan = self.hide_record(&[], &fs, shapes);
                    shapes.insert(n.clone(), plan);
                }
                Some(format!("[\"$\",{}]", crate::diag::json_str(n)))
            }
            Y::Shape(_) | Y::Rec(_) => {
                // (A private field is written `?name`: left in for the person it names, taken out for anyone else.)
                let marked: Vec<String> = match self.hiding(t) {
                    Some(m) => m
                        .fields
                        .iter()
                        .filter(|f| f.hidden || f.private)
                        .map(|f| if f.private { format!("?{}", f.name) } else { f.name.clone() })
                        .collect(),
                    None => Vec::new(),
                };
                let hidden: Vec<&str> = marked.iter().map(|s| s.as_str()).collect();
                let fs = match t {
                    Y::Rec(fs) => fs.clone(),
                    _ => Vec::new(),
                };
                Some(self.hide_record(&hidden, &fs, shapes))
            }
            _ => None,
        }
    }

    fn hide_record(
        &self,
        hidden: &[&str],
        fs: &[(String, Type)],
        shapes: &mut std::collections::BTreeMap<String, String>,
    ) -> String {
        let inner: Vec<String> = fs
            .iter()
            .filter(|(k, _)| !hidden.contains(&k.as_str()))
            .filter_map(|(k, t)| self.hide_plan(t, shapes).map(|p| format!("{}:{p}", crate::diag::json_str(k))))
            .collect();
        let hidden: Vec<String> = hidden.iter().map(|h| crate::diag::json_str(h)).collect();
        format!("[\"m\",[{}],{{{}}}]", hidden.join(","), inner.join(","))
    }

    /// The models as types: each is a shape of its fields (a reference is the key it points at;
    /// a hidden field may be none, since the page never has it), and its checks are tests of a row.
    fn models(&mut self) {
        let schema = self.schema.clone();
        for m in &schema.models {
            self.shapes.entry(m.name.clone()).or_default();
        }
        for m in &schema.models {
            let mut real = Vec::new();
            for f in &m.fields {
                let t = match (&f.refm, &f.ty) {
                    (Some(r), _) => match schema.get(r).map(|o| o.key_field().kind) {
                        Some('s') | None => Y::Str,
                        _ => Y::Num,
                    },
                    (None, Ty::Name(n, _)) if n == "id" => Y::Str,
                    (None, Ty::Name(n, _)) if n == "time" => Y::Num,
                    (None, t) => self.resolve(t),
                };
                let why = format!(
                    "`{}.{}` is kept as data, and a picked file is a hold on a file, for this visit",
                    m.name, f.name
                );
                self.no_picked(
                    &t,
                    m.pos,
                    &why,
                    "file: file, given what files.upload(f)? gives; or bytes, fs.bytes(f)?",
                );
                real.push((f.name.clone(), if f.opt { opt(t) } else { t }));
            }
            let shown = real
                .iter()
                .zip(&m.fields)
                .map(|((k, t), f)| (k.clone(), if f.hidden || f.private { opt(t.clone()) } else { t.clone() }))
                .collect();
            self.shapes.insert(m.name.clone(), shown);
            self.mtypes.insert(m.name.clone(), real);
        }
        for m in &schema.models {
            for (e, _, _) in &m.checks {
                self.push();
                for (k, t) in self.mtypes.get(&m.name).cloned().unwrap_or_default() {
                    self.bind(&k, t);
                }
                let t = self.infer(e, None);
                if !matches!(t, Y::Bool | Y::Unknown) {
                    let msg = format!("a check is a test, and `{}` is {}", crate::model::show(e), self.show(&t));
                    self.err(
                        m.pos,
                        "H110",
                        &msg,
                        Some("`check text.trim() != \"\"`, `check qty > 0 else \"at least one\"`"),
                    );
                }
                self.pop();
            }
        }
    }

    /// The alg of a signature or a token, where it is written out: one there is. (`token`: a
    /// token's, which may also be HS256, signed with a shared secret.)
    fn sign_alg(&mut self, a: &Expr, what: &str, token: bool, fix: &str, p: Pos) {
        if let Expr::Object(fs) = a {
            if let Some((_, Expr::Str(alg))) = fs.iter().find(|f| f.0 == "alg") {
                if !matches!(alg.as_str(), "RS256" | "RS384" | "RS512" | "PS256" | "ES256" | "ES384" | "EdDSA" | "RS1")
                    && !(token && alg == "HS256")
                {
                    self.err(p, "H064", &format!("`{what}` has no alg \"{alg}\""), Some(fix));
                }
            }
        }
    }

    /// An argument that may be text or bytes.
    /// Which hash a `crypto` call asks for, where it says: a text, and one of the four if written out.
    /// Which hash, where it is written out; `md5` (for a protocol that asks for it) only for `crypto.hash`.
    fn hash_kind(&mut self, a: Option<&Expr>, fix: &str, p: Pos, md5: bool) {
        let Some(a) = a else { return };
        self.fit(a, &Y::Str, "which hash");
        if let Expr::Str(k) = a {
            if k == "md5" && !md5 {
                let msg = "MD5 is only `crypto.hash`'s, for a protocol that still asks for it: it is broken for anything that is signed";
                self.err(p, "H064", msg, Some(fix));
            } else if md5 && crate::types::keys::WRITTEN_HASHES.contains(&k.as_str()) {
                // (SHA-3, SHAKE and BLAKE2b: `crypto.hash`'s, where they are written out. types/keys.rs)
            } else if k != "md5" && !["sha1", "sha256", "sha384", "sha512"].contains(&k.as_str()) {
                let msg = format!(
                    "`\"{k}\"` is not a hash: there are sha1, sha256, sha384 and sha512{}",
                    if md5 {
                        ", and for crypto.hash sha3-256, sha3-512, shake128, shake256, blake2b and md5"
                    } else {
                        ""
                    }
                );
                self.err(p, "H064", &msg, Some(fix));
            }
        }
    }

    fn data_arg(&mut self, a: Option<&Expr>, what: &str, p: Pos) {
        match a {
            Some(a) => {
                let t = self.infer(a, None);
                if !matches!(t, Y::Str | Y::Bytes | Y::Unknown) {
                    let msg = format!("{what} takes text or bytes, and this is {}", self.show(&t));
                    self.err(self.at(a), "H064", &msg, None);
                }
            }
            None => self.err(p, "H064", &format!("{what} takes text or bytes"), None),
        }
    }

    /// `at least`..=`at most` arguments, each a text.
    /// The arguments of an `auth` call that takes `n` texts; `takes` says what they are.
    fn auth_texts(&mut self, args: &[Expr], n: usize, takes: &str, fix: &str, p: Pos) {
        if args.len() != n {
            self.err(p, "H064", takes, Some(fix));
        }
        for a in args.iter().take(n) {
            self.fit(a, &Y::Str, "what an `auth` call takes");
        }
    }

    fn texts(&mut self, args: &[Expr], least: usize, most: usize, what: &str, fix: &str, p: Pos) {
        if args.len() < least || args.len() > most {
            let n = if least == most { format!("{least}") } else { format!("{least} or {most}") };
            let msg = format!(
                "{what} takes {n} path{}, not {} argument{}",
                if most == 1 { "" } else { "s" },
                args.len(),
                if args.len() == 1 { "" } else { "s" }
            );
            self.err(p, "H064", &msg, Some(fix));
        }
        for a in args.iter().take(most) {
            self.fit(a, &Y::Str, &format!("the path {what} takes"));
        }
    }

    /// A call on files that the data folder (`fs.append(…)`) and a folder (`repo.append(…)`) both have.
    fn folder_call(&mut self, m: &str, args: &[Expr], p: Pos, whose: &str) -> Type {
        let what = format!("{whose} `{m}`");
        match m {
            "text" | "bytes" | "del" | "exists" | "info" | "mkdir" => {
                self.texts(args, 1, 1, &what, "a path inside the folder: \"notes/today.md\"", p)
            }
            "list" | "entries" => {
                self.texts(args, 0, 1, &what, "a path inside the folder, or nothing for the folder itself", p)
            }
            "move" => self.texts(args, 2, 2, &what, "move(\"draft.md\", \"done/draft.md\"): from, to", p),
            _ => {
                self.texts(
                    &args[..args.len().min(1)],
                    1,
                    1,
                    &what,
                    "a path inside the folder, then what to put there",
                    p,
                );
                if m == "append" {
                    match args.get(1) {
                        Some(a) => {
                            self.fit(a, &Y::Str, &format!("the text {what} adds"));
                        }
                        None => self.err(p, "H064", &format!("{what} takes a path and the text to add"), None),
                    }
                } else {
                    self.data_arg(args.get(1), &what, p);
                }
                if args.len() > 2 {
                    self.err(p, "H064", &format!("{what} takes a path and what to put there"), None);
                }
            }
        }
        Y::Fail(Box::new(match m {
            "text" => Y::Str,
            "bytes" => Y::Bytes,
            "list" => Y::Array(Box::new(Y::Str)),
            "entries" => Y::Array(Box::new(file_info(true))),
            "exists" => Y::Bool,
            "info" => file_info(false),
            _ => Y::None,
        }))
    }

    /// The return type of the callback at `args[i]`, checked with `params`.
    fn callback(&mut self, args: &[Expr], i: usize, params: Vec<Type>) -> Type {
        let want = Y::Fn(params, Box::new(Y::Unknown));
        match args.get(i).map(|a| self.infer(a, Some(&want))) {
            Some(Y::Fn(_, r)) => *r,
            _ => Y::Unknown,
        }
    }

    fn method(&mut self, base: &Type, m: &str, args: &[Expr], p: Pos) -> Type {
        match base {
            Y::Unknown => {
                self.each(args);
                Y::Unknown
            }
            Y::Array(el) => self.array_method(el, m, args, p),
            Y::Str => {
                self.each(args);
                match m {
                    "split" => Y::Array(Box::new(Y::Str)),
                    "includes" | "startsWith" | "endsWith" | "isEmpty" => Y::Bool,
                    "indexOf" | "lastIndexOf" | "charCodeAt" | "codePointAt" | "localeCompare" => Y::Num,
                    "at" => opt(Y::Str),
                    "match" | "matchAll" => Y::Unknown,
                    "length" => self.length_called(p),
                    _ if STR_METHODS.contains(&m) => Y::Str,
                    _ => self.no_member(base, m, p, true),
                }
            }
            Y::TypedArray(kind) => {
                let k = *kind;
                match m {
                    "set" => {
                        match args.first().map(|a| (self.at(a), self.infer(a, None))) {
                            Some((_, Y::TypedArray(_) | Y::Bytes | Y::Unknown)) => {}
                            Some((_, Y::Array(el))) if matches!(*el, Y::Num | Y::Unknown) => {}
                            Some((at, t)) => {
                                let msg = format!(
                                    "`set` writes numbers from a list or typed array, and this is {}",
                                    self.show(&t)
                                );
                                self.err(at, "H064", &msg, Some("xs.set(other, at); one element is `xs[i] = v`"));
                            }
                            None => self.err(
                                p,
                                "H064",
                                "`set` takes a list of numbers to copy in",
                                Some("xs.set(other, at)"),
                            ),
                        }
                        if let Some(a) = args.get(1) {
                            self.fit(a, &Y::Num, "where `set` writes");
                        }
                        Y::None
                    }
                    "fill" | "copyWithin" => {
                        for a in args.iter().take(3) {
                            self.fit(a, &Y::Num, &format!("what `{m}` takes"));
                        }
                        Y::TypedArray(k)
                    }
                    "slice" | "subarray" | "reverse" | "toReversed" => {
                        self.each(args);
                        Y::TypedArray(k)
                    }
                    "sort" | "toSorted" => {
                        if !args.is_empty() {
                            self.callback(args, 0, vec![Y::Num, Y::Num]);
                        }
                        Y::TypedArray(k)
                    }
                    "at" => {
                        self.each(args);
                        opt(Y::Num)
                    }
                    "indexOf" | "lastIndexOf" => {
                        self.each(args);
                        Y::Num
                    }
                    "includes" => {
                        self.each(args);
                        Y::Bool
                    }
                    "every" | "some" => {
                        self.callback(args, 0, vec![Y::Num, Y::Num]);
                        Y::Bool
                    }
                    "find" => {
                        self.callback(args, 0, vec![Y::Num, Y::Num]);
                        opt(Y::Num)
                    }
                    "findIndex" => {
                        self.callback(args, 0, vec![Y::Num, Y::Num]);
                        Y::Num
                    }
                    "forEach" => {
                        self.callback(args, 0, vec![Y::Num, Y::Num]);
                        Y::None
                    }
                    "map" | "filter" => {
                        self.callback(args, 0, vec![Y::Num, Y::Num]);
                        Y::TypedArray(k)
                    }
                    "reduce" => {
                        let acc = args.get(1).map(|a| self.infer(a, None)).unwrap_or(Y::Num);
                        let r = self.callback(args, 0, vec![acc.clone(), Y::Num, Y::Num]);
                        if matches!(r, Y::Unknown) {
                            acc
                        } else {
                            r
                        }
                    }
                    "join" => {
                        self.each(args);
                        Y::Str
                    }
                    "toArray" => {
                        self.each(args);
                        Y::Array(Box::new(Y::Num))
                    }
                    "length" => self.length_called(p),
                    _ => {
                        self.each(args);
                        self.no_member(base, m, p, true)
                    }
                }
            }
            Y::Bytes => {
                self.each(args);
                match m {
                    // Writing into them: a run of bytes (or numbers) at a place, or one value throughout.
                    "set" => {
                        match args.first().map(|a| (self.at(a), self.infer(a, None))) {
                            Some((_, Y::Bytes | Y::Unknown)) => {}
                            Some((_, Y::Array(el))) if matches!(*el, Y::Num | Y::Unknown) => {}
                            Some((at, t)) => {
                                let msg =
                                    format!("`set` writes bytes or a list of numbers, and this is {}", self.show(&t));
                                self.err(at, "H064", &msg, Some("b.set(other, at); one byte is `b[i] = v`"));
                            }
                            None => self.err(
                                p,
                                "H064",
                                "`set` takes the bytes to write and where",
                                Some("b.set(other, at)"),
                            ),
                        }
                        if let Some(a) = args.get(1) {
                            self.fit(a, &Y::Num, "where `set` writes");
                        }
                        Y::None
                    }
                    "fill" => {
                        for a in args.iter().take(3) {
                            self.fit(a, &Y::Num, "what `fill` takes");
                        }
                        Y::Bytes
                    }
                    "read" | "write" => {
                        let fix = if m == "read" { "b.read(at, \"u32\")" } else { "b.write(at, \"u32\", v)" };
                        if args.len() != if m == "read" { 2 } else { 3 } {
                            self.err(
                                p,
                                "H064",
                                &format!(
                                    "`{m}` takes where, the kind of number{}",
                                    if m == "read" { "" } else { " and the number" }
                                ),
                                Some(fix),
                            );
                        }
                        if let Some(a) = args.first() {
                            self.fit(a, &Y::Num, &format!("where `{m}` looks"));
                        }
                        match args.get(1) {
                            Some(Expr::Str(k)) if BYTES_KINDS.contains(&k.as_str()) => {}
                            Some(a) => {
                                let fix = "written out: i8 u16 i16 u32 i32 f32 f64 (little-endian), or u16be … for big-endian";
                                self.err(self.at(a), "H064", "this is not a kind of number bytes hold", Some(fix));
                            }
                            None => {}
                        }
                        if let Some(a) = args.get(2) {
                            self.fit(a, &Y::Num, "the number `write` writes");
                        }
                        if m == "read" {
                            Y::Num
                        } else {
                            Y::None
                        }
                    }
                    // `b.text("windows-1251")`: in a character set by its WHATWG label, which can
                    // fail ("unsupported": a label it does not know, or cannot read where it runs).
                    "text" if !args.is_empty() => {
                        self.fit(&args[0], &Y::Str, "the character set `text` reads them in");
                        Y::Fail(Box::new(Y::Str))
                    }
                    "text" | "hex" | "base64" | "base32" | "base64url" | "url" => Y::Str,
                    // `a.dot(b)`: two runs of 32-bit floats (a vector each, as `write(at, "f32", v)`
                    // lays one), multiplied number by number and added up.
                    "dot" => {
                        match args {
                            [a] => {
                                self.fit(a, &Y::Bytes, "what `dot` multiplies by");
                            }
                            _ => self.err(
                                p,
                                "H064",
                                "`dot` takes the other vector's bytes",
                                Some("a.dot(b): both of 32-bit floats, of one length"),
                            ),
                        }
                        Y::Num
                    }
                    "slice" | "subarray" => Y::Bytes,
                    "at" => opt(Y::Num),
                    "indexOf" | "lastIndexOf" => Y::Num,
                    "includes" => Y::Bool,
                    "length" => self.length_called(p),
                    _ => self.no_member(base, m, p, true),
                }
            }
            Y::Num => {
                self.each(args);
                match m {
                    "toFixed" | "toString" | "toPrecision" | "toExponential" | "toLocaleString" => Y::Str,
                    _ => self.no_member(base, m, p, true),
                }
            }
            Y::Rec(_) | Y::Shape(_) => match self.fields(base).and_then(|fs| fs.into_iter().find(|(k, _)| k == m)) {
                Some((_, Y::Fn(ps, r))) => {
                    self.args(m, &ps, args, p);
                    *r
                }
                Some((_, Y::Unknown)) => {
                    self.each(args);
                    Y::Unknown
                }
                Some((_, t)) => {
                    let msg = format!("`{m}` is {}, not a function", self.show(&t));
                    self.err(p, "H064", &msg, None);
                    Y::Unknown
                }
                None => {
                    self.each(args);
                    self.no_member(base, m, p, true)
                }
            },
            _ => {
                self.each(args);
                if m == "toString" {
                    Y::Str
                } else {
                    self.no_member(base, m, p, true)
                }
            }
        }
    }

    fn length_called(&mut self, p: Pos) -> Type {
        self.err(p, "H063", "`length` is a value, not a call", Some("write `.length`"));
        Y::Num
    }

    fn array_method(&mut self, el: &Type, m: &str, args: &[Expr], p: Pos) -> Type {
        let t = el.clone();
        let list = || Y::Array(Box::new(el.clone()));
        match m {
            "push" | "unshift" => {
                for a in args {
                    match a {
                        Expr::Spread(s) => self.fit(s, &list(), "a spread list"),
                        a => self.fit(a, &t, "a list item"),
                    };
                }
                Y::Num
            }
            "pop" | "shift" => opt(t),
            "at" => {
                self.each(args);
                opt(t)
            }
            "filter" => {
                self.callback(args, 0, vec![t, Y::Num]);
                list()
            }
            "map" => Y::Array(Box::new(self.callback(args, 0, vec![t, Y::Num]))),
            "flatMap" => match self.callback(args, 0, vec![t, Y::Num]) {
                Y::Array(x) => Y::Array(x),
                o => Y::Array(Box::new(o)),
            },
            "forEach" => {
                self.callback(args, 0, vec![t, Y::Num]);
                Y::None
            }
            "find" | "findLast" => {
                self.callback(args, 0, vec![t.clone(), Y::Num]);
                opt(t)
            }
            "findIndex" | "findLastIndex" => {
                self.callback(args, 0, vec![t, Y::Num]);
                Y::Num
            }
            "some" | "every" => {
                self.callback(args, 0, vec![t, Y::Num]);
                Y::Bool
            }
            "indexOf" | "lastIndexOf" => {
                self.each(args);
                Y::Num
            }
            "includes" => {
                if let Some(a) = args.first() {
                    self.fit(a, &t, "what `includes` looks for");
                }
                Y::Bool
            }
            "remove" => {
                if let Some(a) = args.first() {
                    self.fit(a, &t, "what `remove` takes out");
                }
                Y::None
            }
            "join" | "toString" => {
                self.each(args);
                Y::Str
            }
            "isEmpty" => Y::Bool,
            "sort" | "toSorted" => {
                self.callback(args, 0, vec![t.clone(), t]);
                list()
            }
            "slice" | "toReversed" | "reverse" | "toSpliced" | "splice" | "fill" | "concat" | "with" => {
                self.each(args);
                list()
            }
            "flat" => match t {
                Y::Array(x) => Y::Array(x),
                _ => list(),
            },
            "reduce" | "reduceRight" => {
                let init = match args.get(1) {
                    Some(a) => self.infer(a, None),
                    None => t.clone(),
                };
                self.callback(args, 0, vec![init.clone(), t, Y::Num]);
                init
            }
            "keys" | "entries" | "values" => Y::Unknown,
            "length" => self.length_called(p),
            _ => {
                self.each(args);
                self.no_member(&list(), m, p, true)
            }
        }
    }

    // ---- statements ----

    fn block(&mut self, ss: &[Stmt]) {
        self.block_of(ss, Vec::new());
    }

    /// A block whose own names begin with `own` (a loop's variable).
    fn block_of(&mut self, ss: &[Stmt], own: Vec<String>) {
        self.push();
        self.lets.push(own);
        for s in ss {
            self.stmt(s);
        }
        self.lets.pop();
        self.pop();
    }

    /// Whether a block always leaves where it stands: it ends in `return`, `break`, `continue`,
    /// `fail(…)?`, or an `if` both of whose branches do.
    fn leaves(ss: &[Stmt]) -> bool {
        match ss.last() {
            Some(Stmt::Return(_) | Stmt::Break | Stmt::Continue) => true,
            Some(Stmt::Expr(Expr::Try(c), _)) => {
                matches!(&**c, Expr::Call(f, _) if matches!(&**f, Expr::Id(n, _) if n == "fail"))
            }
            Some(Stmt::If(_, a, Some(b))) => Self::leaves(a) && Self::leaves(b),
            _ => false,
        }
    }

    fn elem(&mut self, t: Type, e: &Expr) -> Type {
        let p = self.at(e);
        match self.deopt(t, false, e, p) {
            Y::Array(el) => *el,
            Y::Str => Y::Str,
            Y::Bytes | Y::TypedArray(_) => Y::Num,
            Y::Unknown => Y::Unknown,
            t => {
                let msg = format!("can't loop over {}", self.show(&t));
                let fix = (t == Y::Num).then_some("count with `Array(n).keys()`");
                self.err(p, "H068", &msg, fix);
                Y::Unknown
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let(n, e, p) => {
                self.pos = *p;
                // (What JavaScript would refuse when the page or the back end loads is refused here.)
                if self.lets.last().is_some_and(|l| l.contains(n)) {
                    let msg = format!("`{n}` is declared twice in this block");
                    let fix = format!("to change it write `{n} = …`, with no `let`; or give the second another name");
                    self.err(*p, "H022", &msg, Some(&fix));
                }
                let t = match self.infer(e, None) {
                    Y::None => Y::Unknown,
                    t => t,
                };
                self.bind(n, t);
                if let Some(l) = self.lets.last_mut() {
                    l.push(n.clone());
                }
            }
            Stmt::Assign(target, op, val, p) => {
                self.pos = *p;
                let tt = match target {
                    Expr::Id(n, _) => self.lookup(n).map(|v| v.declared.clone()).unwrap_or(Y::Unknown),
                    t => self.infer(t, None),
                };
                if *op == "=" {
                    let got = self.fit(val, &tt, &format!("`{}`", text(target)));
                    if let Expr::Id(n, _) = target {
                        // An assignment replaces whatever a test had proved.
                        let now = if matches!(got, Y::None | Y::Opt(_) | Y::Unknown) { tt.clone() } else { strip(&tt) };
                        self.narrow_here(&vec![(n.clone(), now)]);
                    }
                } else {
                    let vt = self.infer(val, None);
                    let ok = match (&tt, &vt) {
                        (Y::Unknown, _) | (_, Y::Unknown) | (Y::Num, Y::Num) => true,
                        (Y::Str, Y::Str | Y::Num) => *op == "+=",
                        _ => false,
                    };
                    if !ok {
                        let msg = format!("`{op}` can't change {} by {}", self.show(&tt), self.show(&vt));
                        self.err(self.at(target), "H065", &msg, None);
                    }
                }
            }
            Stmt::Expr(e, p) => {
                self.pos = *p;
                self.infer(e, None);
            }
            Stmt::If(c, then, els) => {
                self.infer(c, None);
                let (th, el) = self.narrow(c);
                // (`if p call(…) else p`: on one line the `else` is the `if`'s.)
                self.inline_else =
                    els.is_some() && matches!(then.as_slice(), [Stmt::Expr(Expr::Call(..) | Expr::Typed(..), _)]);
                self.with(&th, |s| s.block(then));
                self.inline_else = false;
                if let Some(e) = els {
                    self.with(&el, |s| s.block(e));
                }
                if Self::leaves(then) {
                    self.narrow_here(&el);
                }
                if els.as_ref().is_some_and(|e| Self::leaves(e)) {
                    self.narrow_here(&th);
                }
            }
            Stmt::For(v, it, body, pos) => {
                let t = self.infer(it, None);
                if matches!(strip(&t), Y::Array(_) | Y::TypedArray(_) | Y::Bytes) {
                    self.index_fors.borrow_mut().insert(*pos);
                }
                let et = self.elem(t, it);
                self.push();
                self.bind(v, et);
                self.block_of(body, vec![v.clone()]);
                self.pop();
            }
            Stmt::While(c, body) => {
                self.infer(c, None);
                let th = self.narrow(c).0;
                self.with(&th, |s| s.block(body));
            }
            Stmt::Return(e) => {
                let want = self.fns.last().and_then(|f| f.0.clone());
                let want = want.map(|w| match w {
                    Y::Fail(t) => *t,
                    w => w,
                });
                let t = match (e, &want) {
                    (Some(e), Some(w)) => {
                        self.fit(e, w, "the return value");
                        w.clone()
                    }
                    (Some(e), None) => self.infer(e, None),
                    (None, _) => Y::None,
                };
                if let Some(f) = self.fns.last_mut() {
                    f.1.push(t);
                }
            }
            Stmt::Break | Stmt::Continue => {}
            Stmt::Atomic(body, p) => {
                self.pos = *p;
                if self.fns.is_empty() {
                    let fix = "put it in an action, a `server fn`, a task or a handler";
                    self.err(
                        *p,
                        "H114",
                        "`atomic` is several model operations as one, where something can wait",
                        Some(fix),
                    );
                }
                self.block(body);
            }
        }
    }

    // ---- declarations ----

    fn params(&mut self, params: &[String], types: &[Option<Ty>], pos: Pos) -> Vec<Type> {
        params
            .iter()
            .zip(types)
            .map(|(p, t)| match t {
                Some(t) => self.resolve(t),
                None => {
                    let fix = format!("write `{p}: string`, or another type");
                    self.err(pos, "H060", &format!("parameter `{p}` needs a type"), Some(&fix));
                    Y::Unknown
                }
            })
            .collect()
    }

    fn body(&mut self, b: &Body) {
        if self.depth == 0 {
            let schema = self.schema.clone();
            for m in &schema.models {
                self.shapes.entry(m.name.clone()).or_default();
            }
        }
        for it in &b.items {
            if let (Item::Model(m), true) = (it, self.depth > 0) {
                let msg = format!("`{}` is declared inside a component: a model is the whole program's", m.name);
                self.err(m.pos, "H110", &msg, Some("move it out, to the top of a file"));
            }
        }
        let mut seen: Vec<&str> = Vec::new();
        for it in &b.items {
            if let Item::Shape { name, pos, .. } = it {
                if seen.contains(&name.as_str()) {
                    self.err(*pos, "H022", &format!("`{name}` is declared twice"), None);
                }
                seen.push(name);
                self.shapes.entry(name.clone()).or_default();
            }
        }
        // Two fns of one name (often in two used files): said here, before the
        // calls to the one that lost are reported as wrong.
        let mut fns: Vec<&str> = Vec::new();
        for it in &b.items {
            if let Item::Func { name, pos, .. } = it {
                if fns.contains(&name.as_str()) {
                    self.err(*pos, "H022", &format!("`{name}` is declared twice"), None);
                }
                fns.push(name);
            }
        }
        for it in &b.items {
            match it {
                Item::Shape { name, fields, .. } => {
                    let fs = fields.iter().map(|(k, t)| (k.clone(), self.resolve(t))).collect();
                    self.shapes.insert(name.clone(), fs);
                }
                Item::Func { name, params, types, ret, pos, .. } => {
                    let pt = self.params(params, types, *pos);
                    self.pos = *pos;
                    // What the passes learned (which includes "can fail") over what is declared.
                    let declared = ret.as_ref().map(|t| self.resolve(t));
                    let r = self.rets.get(pos).cloned().or(declared).unwrap_or(Y::Unknown);
                    self.bind(name, Y::Fn(pt, Box::new(r)));
                }
                Item::Component { name, params, types, body, pos } => {
                    let pt = self.params(params, types, *pos);
                    self.comps.insert(name.clone(), (params.clone(), pt));
                    self.shells.insert(name.clone(), shell(body, params));
                }
                _ => {}
            }
        }
        if self.depth == 0 {
            self.models();
            self.stream_shapes();
        }
        for it in &b.items {
            if let Item::State { name, ty, init, pos, persist } = it {
                self.pos = *pos;
                let t = match ty {
                    Some(t) => {
                        let t = self.resolve(t);
                        self.fit(init, &t, &format!("`{name}`"));
                        t
                    }
                    None => {
                        let t = self.infer(init, None);
                        let example = match &t {
                            Y::Array(el) if **el == Y::Unknown && matches!(init, Expr::Array(xs) if xs.is_empty()) => {
                                Some("string[]")
                            }
                            Y::None => Some("string?"),
                            _ => None,
                        };
                        if let Some(ex) = example {
                            let fix = format!("write `state {name}: {ex} = …`, with its own type");
                            self.err(
                                *pos,
                                "H061",
                                &format!("`{name}` needs a type: its first value says too little"),
                                Some(&fix),
                            );
                        }
                        t
                    }
                };
                if *persist {
                    let why = format!("`{name}` is kept between visits as text, and a picked file is not text: it is a hold on a file, for this visit");
                    let fix = "keep its name and its bytes: db.set(f.name, fs.bytes(f)?)?";
                    self.no_picked(&t, *pos, &why, fix);
                }
                fn plain(t: &Type) -> bool {
                    match t {
                        Y::Num | Y::Str | Y::Bool | Y::None => true,
                        Y::Opt(t) => plain(t),
                        _ => false,
                    }
                }
                if plain(&t) {
                    self.plain.borrow_mut().insert(*pos);
                }
                self.bind(name, t);
            }
        }
        for it in &b.items {
            if let Item::Derive { name, expr, pos } = it {
                self.pos = *pos;
                let t = self.infer(expr, None);
                self.bind(name, t);
            }
            if let Item::Resource { name, ty, expr, pos, live } = it {
                self.pos = *pos;
                let (main, fallback) = match expr {
                    Expr::Else(a, b) => (&**a, Some(&**b)),
                    e => (e, None),
                };
                // A resource holds its own failure, so its call needs no `else`.
                // (So a `?` inside it has somewhere to go.)
                self.fns.push((None, Vec::new(), false));
                self.live_top = *live;
                let got = match self.infer_raw(main, None) {
                    Y::Fail(t) => *t,
                    t => t,
                };
                self.live_top = false;
                self.fns.pop();
                if *live && self.holds_bytes(&got, &mut Vec::new()) {
                    let fix = "keep the bytes out of what is kept current: a `file` field's address, or a call the page makes when it wants them";
                    self.err(*pos, "H096", "a `live` value cannot hold bytes: the open line carries JSON", Some(fix));
                }
                let t = match ty {
                    Some(t) => {
                        let t = self.resolve(t);
                        if !self.fits(&got, &t) {
                            let msg = format!("`{name}` is {}, not {}", self.show(&t), self.show(&got));
                            self.err(*pos, "H067", &msg, None);
                        }
                        t
                    }
                    None => got,
                };
                let t = match fallback {
                    Some(b) => {
                        self.fit(b, &t, "the fallback");
                        t
                    }
                    // With no fallback it is none until it loads.
                    None => opt(t),
                };
                self.bind(name, t);
            }
        }
        let mut guards = 0;
        let mut listen_ports = Vec::new();
        for it in &b.items {
            match it {
                Item::Func {
                    name,
                    params,
                    types,
                    muts,
                    ret,
                    body,
                    pos,
                    pure,
                    thread,
                    requires,
                    every,
                    guard,
                    newest: _,
                } => {
                    self.pos = *pos;
                    if matches!(*thread, 3 | 4 | 10 | SERVER_OFF | NATIVE_FN | NATIVE_LIVE | NATIVE_OFF)
                        && muts.iter().any(|&m| m)
                    {
                        self.err(
                            *pos,
                            "H030",
                            &format!("`{name}` runs on the back end, so its parameters cannot be `mut`"),
                            Some("remove `mut` and return the changed value instead"),
                        );
                    }
                    // A fn of an `extern js` file: its types are what is checked (js.rs).
                    if crate::js::of(body).is_some() {
                        self.errs.extend(crate::js::declared(name, params, types, ret.as_ref(), *pos));
                        for t in types.iter().flatten() {
                            self.resolve(t);
                        }
                        let r = ret.as_ref().map(|t| self.resolve(t)).unwrap_or(Y::Unknown);
                        self.rets.insert(*pos, Y::Fail(Box::new(r)));
                        continue;
                    }
                    // (A kit component's fn is the page's, whatever a fn of the back end is called.)
                    let built_in = self.kit != 0 && pos.0 / crate::parse::FILE_LINES == self.kit;
                    self.server = *thread >= 3 || (!built_in && self.back.contains(name));
                    // A `job fn`'s name queues it and gives the job's id; its work is the item after it.
                    if *thread == crate::c3::JOB {
                        self.c3_job(name, params, types, *pos);
                        self.rets.insert(*pos, Y::Str);
                        self.server = false;
                        continue;
                    }
                    self.c3.testing = *thread == crate::c3::TEST;
                    self.c3.paged = self.c3.testing && crate::c3::paged(name);
                    if let Some(ms) = every.as_ref().filter(|_| *thread == 7) {
                        self.fit(ms, &Y::Num, "how often a `server every` runs, in milliseconds,");
                    }
                    if *thread == 5 {
                        // (Its last parameter is `caller`, which the parser gave it: not one of its rows.)
                        let given = matches!(types.last(), Some(Some(Ty::Record(_))));
                        self.hook(name, &params[..params.len() - given as usize], *pos);
                    }
                    if *thread == 9 {
                        guards += 1;
                        let string = |t: &Option<Ty>, n: &str| matches!(t, Some(Ty::Name(k, _)) if k == n);
                        let fix = "server call(room: string): bool, and in it who may: `return auth.me()? != none`";
                        if guards > 1 {
                            self.err(*pos, "H116", "there is one `server call`: it is asked for every room", Some(fix));
                        } else if params.len() != 1 || !string(&types[0], "string") || !string(ret, "bool") {
                            let msg = "`server call` takes the room (a string) and says whether who is asking may be in it (a bool)";
                            self.err(*pos, "H116", msg, Some(fix));
                        }
                    }
                    if name.starts_with("on$rtc$message$") {
                        let quiet = Checker { errs: Vec::new(), ..self.shallow() }.params(params, types, *pos);
                        if quiet.len() != 1 || !self.fits(&call_message(), &quiet[0]) {
                            let msg = "`on rtc.message` is handed what a peer sent, and who: one value";
                            let fix = "on rtc.message(m: {room: string, from: string, data: json})";
                            self.err(*pos, "H116", msg, Some(fix));
                        }
                    }
                    if name.starts_with("on$rtc$answer$") {
                        let quiet = Checker { errs: Vec::new(), ..self.shallow() }.params(params, types, *pos);
                        if quiet.len() != 1 || !self.fits(&ring_answered(), &quiet[0]) {
                            let msg = "`on rtc.answer` is handed the ring that was answered: one value";
                            let fix = "on rtc.answer(r: {id: string, room: string, from: string, name: string})";
                            self.err(*pos, "H116", msg, Some(fix));
                        }
                    }
                    if name.starts_with("on$app$update$") {
                        let quiet = Checker { errs: Vec::new(), ..self.shallow() }.params(params, types, *pos);
                        let heard = Y::Rec(vec![("build".into(), Y::Str), ("forced".into(), Y::Bool)]);
                        if quiet.len() != 1 || !self.fits(&heard, &quiet[0]) {
                            let msg = "`on app.update` is handed the build that waits: one value";
                            let fix = "on app.update(u: {build: string, forced: bool})";
                            self.err(*pos, "H369", msg, Some(fix));
                        }
                    }
                    if name.starts_with("on$push$received$") && params.len() != 1 {
                        let msg = "`on push.received` is handed what the push carries: one value";
                        let fix = "on push.received(p: {id: number, title: string, body: string, url: string, data: {sealed: string}})";
                        self.err(*pos, "H425", msg, Some(fix));
                    }
                    if name.starts_with("on$app$handed$") {
                        let quiet = Checker { errs: Vec::new(), ..self.shallow() }.params(params, types, *pos);
                        let heard = Y::Rec(vec![
                            ("how".into(), Y::Str),
                            ("title".into(), Y::Str),
                            ("text".into(), Y::Str),
                            ("url".into(), Y::Str),
                            ("files".into(), Y::Array(Box::new(picks::picked()))),
                        ]);
                        if quiet.len() != 1 || !self.fits(&heard, &quiet[0]) {
                            let msg = "`on app.handed` is handed what was given to the app (a share, a link, files): one value";
                            let fix = "on app.handed(h: {how: string, title: string, text: string, url: string, files: picked[]})";
                            self.err(*pos, "H432", msg, Some(fix));
                        }
                    }
                    if name.starts_with("on$notify$opened$") && params.len() != 1 {
                        let msg = "`on notify.opened` is handed the notification that was pressed: one value";
                        let fix =
                            "on notify.opened(n: {id: number, title: string, body: string, url: string, data: json})";
                        self.err(*pos, "H116", msg, Some(fix));
                    }
                    if let Some(r) = requires.as_ref().filter(|_| *thread != 10) {
                        if !matches!(*thread, 3 | 4 | 8 | SERVER_OFF) {
                            self.err(*pos, "H094", "`requires` is for a `server fn`: it says who may call it", None);
                        } else if r == "peer" && *thread != 3 {
                            // (A page keeps a `live` value, and a route is an address of its own: neither is a call between back ends.)
                            let what = if *thread == 4 { "`server live fn`" } else { "`server route`" };
                            self.err(
                                *pos,
                                "H094",
                                &format!("`requires peer` is for a plain `server fn`: a {what} is not what another back end calls"),
                                Some("make it a `server fn … requires peer`, which the other program declares with `extern server fn`"),
                            );
                        }
                        // (Any other word is a `rule` of the program's: `guard.rs` says when there is none.)
                    }
                    // A call another back end answers: every type is said, for both sides check against them.
                    if *thread == 10 {
                        if let Some(p) = params.iter().zip(types).find(|(_, t)| t.is_none()).map(|(p, _)| p) {
                            let msg = format!("`extern server fn {name}`: `{p}` has no type");
                            let fix = format!("say what it is, as the other back end declares it: `{p}: string`");
                            self.err(*pos, "H121", &msg, Some(&fix));
                        }
                        if ret.is_none() {
                            let msg = format!("`extern server fn {name}` does not say what it returns");
                            let fix = "say it after the parameters, as the other back end declares it: `(…): string at …` (what comes back is checked against it)";
                            self.err(*pos, "H121", &msg, Some(fix));
                        }
                    }
                    // What crosses to the back end is checked there against its type, so each needs one.
                    if matches!(*thread, 3 | 4 | 10 | SERVER_OFF | NATIVE_FN | NATIVE_LIVE | NATIVE_OFF) {
                        // (A handle is the back end's own: a folder, a started program, an answer still arriving.)
                        let handle = |t: Option<&Ty>| match t {
                            Some(Ty::Name(n, _)) if !self.shapes.contains_key(n) => {
                                ["folder", "child", "stream", "request", "socket", "websocket"]
                                    .into_iter()
                                    .find(|h| h == n)
                            }
                            _ => None,
                        };
                        let crossing = params.iter().zip(types).map(|(p, t)| (format!("take one (`{p}`)"), t.as_ref()));
                        let crossing: Vec<(String, Option<&Ty>)> =
                            crossing.chain([("return one".to_string(), ret.as_ref())]).collect();
                        let held: Vec<(String, &str)> =
                            crossing.into_iter().filter_map(|(how, t)| handle(t).map(|h| (how, h))).collect();
                        for (how, h) in held {
                            let msg = format!("a `{h}` stays on the back end: a `server fn` cannot {how}");
                            let fix = "pass what names it (a path, an id), and make the handle in the fn";
                            self.err(*pos, "H093", &msg, Some(fix));
                        }
                        // (Bytes it takes go as a binary body.)
                        for t in types.iter().flatten().filter(|_| *thread != 10) {
                            let t = self.resolve(t);
                            self.crossing |= self.holds_bytes(&t, &mut Vec::new());
                        }
                    }
                    let mut quiet = Checker { errs: Vec::new(), ..self.shallow() };
                    let mut pt = quiet.params(params, types, *pos);
                    let mut declared = ret.as_ref().map(|t| self.resolve(t));
                    if matches!(
                        *thread,
                        3 | 4 | 10 | SERVER_OFF | NATIVE_FN | NATIVE_LIVE | NATIVE_OFF | crate::c3::JOB
                    ) {
                        for t in pt.iter().chain(&declared) {
                            let why = format!(
                                "`{name}` runs on the back end, and a picked file is a hold on a file of the person's own machine"
                            );
                            let fix = "send the file with files.upload(f)?, or its bytes: fs.bytes(f)?";
                            self.no_picked(t, *pos, &why, fix);
                        }
                    }
                    // A route: its one parameter is the request, with the `:name` parts of its
                    // path as fields; what it returns is a status, headers and a body.
                    if *thread == 8 {
                        let names = crate::routes::params(&crate::routes::of(name, every).1);
                        pt = params.iter().map(|_| request(Some(&names))).collect();
                        declared = Some(response());
                    }
                    // `server on failure(f)` and the page's `on failure(f)`: each is handed the failure.
                    if *thread == 13 || name.starts_with("on$failure$") {
                        let back = *thread == 13;
                        if params.len() != 1 {
                            let (msg, fix) = if back {
                                (
                                    "`server on failure` is handed the fault: one value",
                                    "server on failure(f), and in it f.where, f.words, f.stack, f.kind, f.call, f.user, f.id",
                                )
                            } else {
                                (
                                    "`on failure` is handed the failure: one value",
                                    "on failure(f), and in it f.words, f.kind, f.id, f.data, f.where",
                                )
                            };
                            self.err(*pos, "H124", msg, Some(fix));
                        }
                        pt = params.iter().map(|_| if back { server_fault() } else { failure_whole() }).collect();
                    }
                    // `server on jobFailed(j)`: handed the job that was given up on.
                    if *thread == crate::c3::ON_JOB {
                        if params.len() != 1 {
                            let fix =
                                "server on jobFailed(j), and in it j.name, j.args, j.tries, j.words, j.kind, j.id";
                            self.err(*pos, "H140", "`server on jobFailed` is handed the job: one value", Some(fix));
                        }
                        pt = params.iter().map(|_| c3::job_row()).collect();
                    }
                    // `server on usage(batch)`: handed what was gathered.
                    if *thread == crate::usage::ON_USAGE {
                        pt = self.usage_block(params, *pos);
                    }
                    // `server listen smtp(c) port=…`: handed each connection it accepts.
                    if *thread == crate::listen::LISTEN {
                        pt = self.listen_block(name, params, every.as_ref(), guard.as_deref(), &mut listen_ports, *pos);
                    }
                    let limbo = self.depth == 0 && *thread < 3 && *pure && self.limbo.contains(name);
                    let mark = self.errs.len();
                    let mut as_page: Option<Vec<Diag>> = None;
                    let (mut rs, fails) = loop {
                        self.push();
                        for (p, t) in params.iter().zip(pt.clone()) {
                            self.bind(p, t);
                        }
                        self.fns.push((declared.clone(), Vec::new(), false));
                        self.lets.push(params.clone());
                        for s in body {
                            self.stmt(s);
                        }
                        self.lets.pop();
                        let (_, rs, fails) = self.fns.pop().unwrap();
                        self.pop();
                        // (Nothing reaches it yet: if the page's rules fault it, the back end's are tried.)
                        if limbo && as_page.is_none() && self.errs.len() > mark {
                            as_page = Some(self.errs.split_off(mark));
                            self.server = true;
                            continue;
                        }
                        break (rs, fails);
                    };
                    if let Some(page) = as_page {
                        let back = self.errs.split_off(mark);
                        if !back.is_empty() {
                            let same = |a: &Diag, b: &Diag| a.line == b.line && a.col == b.col && a.id == b.id;
                            let both: Vec<Diag> =
                                page.iter().filter(|d| back.iter().any(|e| same(d, e))).cloned().collect();
                            self.errs.extend(if both.is_empty() { page } else { both });
                        }
                    }
                    self.server = false;
                    self.c3.testing = false;
                    if !matches!(body.last(), Some(Stmt::Return(_))) {
                        rs.push(Y::None);
                    }
                    let inferred = rs.into_iter().reduce(|a, b| self.join(a, b)).unwrap_or(Y::None);
                    let ret = declared.unwrap_or(inferred);
                    // A fn that used `?` can fail; an action keeps the failure
                    // (`failure(name)`), so calling one cannot.
                    // A call to the back end leaves the page: it can always fail.
                    let ret = if (fails && *pure) || (*thread >= 3 && !matches!(ret, Y::Fail(_))) {
                        Y::Fail(Box::new(ret))
                    } else {
                        ret
                    };
                    // (A `job fn`'s work is written where its name is, and what the name gives is the job's id.)
                    if *thread != crate::c3::JOB_RUN {
                        self.rets.insert(*pos, ret);
                    }
                }
                Item::Component { params, types, body, pos, .. } => {
                    let mut quiet = Checker { errs: Vec::new(), ..self.shallow() };
                    let pt = quiet.params(params, types, *pos);
                    // A built-in component sees none of the page's names.
                    let built_in = self.kit != 0 && pos.0 / crate::parse::FILE_LINES == self.kit;
                    let outer = built_in.then(|| std::mem::replace(&mut self.scopes, vec![HashMap::new()]));
                    self.push();
                    for (p, t) in params.iter().zip(pt) {
                        self.bind(p, t);
                    }
                    self.depth += 1;
                    self.body(body);
                    self.depth -= 1;
                    self.pop();
                    if let Some(outer) = outer {
                        self.scopes = outer;
                    }
                }
                _ => {}
            }
        }
        self.part(&b.view);
    }

    /// A hook's line: `server before Message.add(m)`, `server after Message.change(was, now)`.
    /// What a call's method takes and gives, and whether it waits (None of it known: `Unknown`).
    fn call_says(&mut self, m: &str, args: &[Expr], p: Pos) -> (Type, bool) {
        let takes = |c: &mut Self, wants: &[(Type, &str)], least: usize| {
            if args.len() < least || args.len() > wants.len() {
                let n = if least == wants.len() { format!("{least}") } else { format!("{least} to {}", wants.len()) };
                let msg = format!("a call's `{m}` takes {n} value{}", if wants.len() == 1 { "" } else { "s" });
                c.err(p, "H064", &msg, None);
            }
            for (i, a) in args.iter().enumerate() {
                match wants.get(i) {
                    Some((t, what)) => {
                        c.fit(a, t, what);
                    }
                    None => {
                        c.infer(a, None);
                    }
                }
            }
        };
        let done = Y::Fail(Box::new(Y::None));
        match m {
            "mute" => {
                takes(self, &[(Y::Bool, "whether a call's microphone is muted")], 0);
                (done, true)
            }
            "camera" | "share" => {
                let what = if m == "camera" { "whether a call's camera is on" } else { "whether the screen is shared" };
                takes(self, &[(Y::Bool, what)], 0);
                (done, true)
            }
            "use" => {
                let s = |k: &str| (k.to_string(), opt(Y::Str));
                let chosen = Y::Rec(vec![s("mic"), s("camera"), s("speaker")]);
                takes(self, &[(chosen, "the devices a call is to use, by id,")], 1);
                (done, true)
            }
            "send" => {
                takes(self, &[(Y::Unknown, "what is sent"), (Y::Str, "the id of the one peer it is for")], 1);
                (Y::None, false)
            }
            "stats" => {
                takes(self, &[], 0);
                let n = |k: &str| (k.to_string(), Y::Num);
                let one =
                    vec![("id".into(), Y::Str), n("audio"), n("video"), n("sent"), n("rtt"), ("relay".into(), Y::Bool)];
                (Y::Fail(Box::new(Y::Array(Box::new(Y::Rec(one))))), true)
            }
            "leave" => {
                takes(self, &[], 0);
                (Y::None, false)
            }
            "ring" => {
                let how = Y::Rec(vec![("url".into(), opt(Y::Str))]);
                takes(
                    self,
                    &[
                        (Y::Array(Box::new(Y::Str)), "the accounts a call is offered to"),
                        (how, "how it is offered: {url}"),
                    ],
                    1,
                );
                (Y::None, false)
            }
            _ => {
                self.each(args);
                (Y::Unknown, false)
            }
        }
    }

    fn hook(&mut self, name: &str, params: &[String], pos: Pos) {
        let parts: Vec<&str> = name.split('$').collect();
        let (when, model, op) = (parts[1], parts[2], parts[3]);
        let fix = "`server before T.add(m)`, `server before T.change(was, now)`, `server before T.remove(was)`, and the same three with `after`";
        match self.schema.get(model) {
            None => {
                let near = near(model, self.schema.models.iter().map(|m| m.name.as_str()));
                self.err(
                    pos,
                    "H110",
                    &format!("a hook is on a model, and `{model}` is not one"),
                    near.as_deref().or(Some(fix)),
                );
            }
            Some(m) if m.local => {
                let msg = format!("`{model}` is a `local model`: it has no hooks, the page is already the program");
                self.err(pos, "H113", &msg, Some("do it in the action that writes the row"));
            }
            Some(m) if m.readonly => {
                let msg = format!("this program only reads `{model}` (`readonly {model}`), so a hook on it would never run: a hook runs in the app that makes the write");
                self.err(pos, "H118", &msg, Some("put the hook in the app that writes the model; to follow its rows here, keep a `live` value on them"));
            }
            Some(_) => {
                let takes = match (when, op) {
                    ("before" | "after", "add" | "remove") => 1,
                    ("before" | "after", "change") => 2,
                    _ => 0,
                };
                if takes == 0 {
                    self.err(pos, "H110", &format!("there is no hook `{when} {model}.{op}`"), Some(fix));
                } else if params.len() != takes {
                    let msg = format!(
                        "`{when} {model}.{op}` takes {takes} row{}",
                        if takes == 1 { "" } else { "s: as it was, and as it is now" }
                    );
                    self.err(pos, "H110", &msg, Some(fix));
                }
            }
        }
    }

    /// A copy that can resolve types; what it reports is thrown away.
    fn shallow(&self) -> Checker {
        Checker {
            tree: self.tree.clone(),
            schema: self.schema.clone(),
            mtypes: self.mtypes.clone(),
            back: self.back.clone(),
            limbo: self.limbo.clone(),
            server: self.server,
            crossing: false,
            ids: self.ids.clone(),
            plain: self.plain.clone(),
            outside: self.outside.clone(),
            index_fors: self.index_fors.clone(),
            depth: self.depth,
            kit: self.kit,
            errs: Vec::new(),
            scopes: vec![HashMap::new()],
            shapes: self.shapes.clone(),
            comps: HashMap::new(),
            shells: HashMap::new(),
            rets: HashMap::new(),
            fns: Vec::new(),
            pos: self.pos,
            waits: self.waits.clone(),
            inline_else: false,
            live_top: false,
            fail_vars: self.fail_vars.clone(),
            lets: Vec::new(),
            c3: self.c3.clone(),
            homes: self.homes.clone(),
            docs: self.docs.clone(),
            fparams: self.fparams.clone(),
        }
    }

    // ---- markup ----

    /// Nodes that are a scope of their own for `let` (see `Node::Let`).
    fn part(&mut self, ns: &[Node]) {
        self.lets.push(Vec::new());
        self.nodes(ns);
        self.lets.pop();
    }

    fn nodes(&mut self, ns: &[Node]) {
        for n in ns {
            match n {
                Node::El(el) => self.el(el),
                Node::Task(body, pos) => {
                    self.pos = *pos;
                    self.handler_block(body, None);
                }
                Node::Timer { ms, body, pos, .. } => {
                    self.pos = *pos;
                    self.fit(ms, &Y::Num, "the interval, in milliseconds,");
                    self.handler_block(body, None);
                }
                Node::Watch { on, body, pos } => {
                    self.pos = *pos;
                    self.infer(on, None);
                    self.handler_block(body, None);
                }
                Node::Shortcut { act, pos, .. } => {
                    self.pos = *pos;
                    match act {
                        // (Nothing is handed over: an action that takes arguments is called with them.)
                        Expr::Id(n, _) if matches!(self.lookup(n).map(|v| v.now.clone()), Some(Y::Fn(ps, _)) if !ps.is_empty()) =>
                        {
                            let msg = format!("`{n}` takes arguments, and a `shortcut` hands it none");
                            let fix = format!("pass them: `shortcut \"…\" {n}(…)`");
                            self.err(*pos, "H071", &msg, Some(&fix));
                        }
                        _ => self.handler(None, &Attr { name: "shortcut".into(), pos: *pos, val: act.clone() }),
                    }
                }
                Node::Start(..) => {}
                Node::Let(name, e, pos) => {
                    self.pos = *pos;
                    // (Markup's `let`s are one JavaScript scope from an `if`, a `for`, a route or a
                    // component's body down, whatever element each is written under.)
                    if self.lets.last().is_some_and(|l| l.contains(name)) {
                        let msg = format!("`{name}` is declared twice in this part of the markup");
                        let fix = "a `let` is seen from its line to the end of the `if`, `for` or component it is in: give the second another name";
                        self.err(*pos, "H022", &msg, Some(fix));
                    }
                    let t = self.infer(e, None);
                    self.bind(name, t);
                    if let Some(l) = self.lets.last_mut() {
                        l.push(name.clone());
                    }
                }
                Node::Route { pattern, body, pos, .. } => {
                    self.pos = *pos;
                    if !pattern.starts_with('/') && pattern != "*" {
                        self.err(*pos, "H074", "a route is an address from `/`, or `*` for anything else", None);
                    }
                    self.push();
                    for name in crate::view::route_params(pattern) {
                        self.bind(name, Y::Str);
                    }
                    self.part(body);
                    self.pop();
                }
                // `try` … `else err` …: in the `else`, `err` is the failure (its words, and `err.kind` and
                // the rest), and `again` is the action that builds what is under `try` again.
                Node::If(Expr::Call(f, args), then, els, pos) if matches!(&**f, Expr::Id(n, _) if n == "try$") => {
                    self.pos = *pos;
                    self.part(then);
                    self.push();
                    if let Some(Expr::Str(name)) = args.first().filter(|_| !els.is_empty()) {
                        if !name.is_empty() {
                            self.bind(name, Y::Str);
                            self.fail_vars.push(name.clone());
                        }
                    }
                    self.bind("again", Y::Fn(Vec::new(), Box::new(Y::Unknown)));
                    self.part(els);
                    if let Some(Expr::Str(name)) = args.first().filter(|_| !els.is_empty()) {
                        if !name.is_empty() {
                            self.fail_vars.pop();
                        }
                    }
                    self.pop();
                }
                Node::If(c, then, els, pos) => {
                    self.pos = *pos;
                    self.infer(c, None);
                    let (th, el) = self.narrow(c);
                    self.with(&th, |s| s.part(then));
                    self.with(&el, |s| s.part(els));
                }
                Node::For { var, idx, iter, key, virt, body, pos } => {
                    self.pos = *pos;
                    let t = self.infer(iter, None);
                    let et = self.elem(t, iter);
                    // `virtual=32`: the size of one row, outside the row (it is the list's).
                    if let Some(size) = virt.as_ref().and_then(|v| v.size.as_ref()) {
                        let got = self.infer(size, None);
                        if !self.fits(&got, &Y::Num) {
                            let msg = format!(
                                "`virtual=` is the size of every row, in pixels, and this is {}",
                                self.show(&got)
                            );
                            let fix = "virtual=32 (rows all 32 px high, or wide across), or `virtual` alone: each row is measured";
                            self.err(self.at(size), "H217", &msg, Some(fix));
                        }
                    }
                    self.push();
                    self.bind(var, et);
                    if let Some(i) = idx {
                        self.bind(i, Y::Num);
                    }
                    if let Some(k) = key {
                        self.infer(k, None);
                    }
                    if let Some(s) = virt.as_ref().and_then(|v| v.sticky.as_ref()) {
                        self.infer(s, None);
                    }
                    self.part(body);
                    self.pop();
                }
            }
        }
    }

    fn el(&mut self, el: &El) {
        self.pos = el.pos;
        if el.tag.starts_with(char::is_uppercase) {
            let Some((names, types)) = self.comps.get(&el.tag).cloned() else {
                return;
            };
            let first = self.shells.get(&el.tag).and_then(|s| s.0.clone());
            self.swiped(el, first.as_ref(), &names);
            for a in &el.attrs {
                self.pos = a.pos;
                let event = tables::event(&a.name).is_some();
                match (&a.val, names.iter().position(|n| *n == a.name)) {
                    // In a block on an event's name, `it` is what the component (or its first element) hands over.
                    (Expr::Block(ss), _) => {
                        let it = if event { self.handed(&el.tag, &a.name, 0) } else { None };
                        self.handler_block(ss, it);
                    }
                    // An event that is not a prop goes on the first element, and is checked as it is there.
                    (_, None) if event => {
                        let payload = self.handed(&el.tag, &a.name, 0);
                        self.handler(payload, a);
                    }
                    (v, Some(i)) => {
                        self.fit(v, &types[i], &format!("prop `{}`", a.name));
                    }
                    (v, None) => {
                        self.infer(v, None);
                    }
                }
            }
            let missing: Vec<&str> = names
                .iter()
                .zip(&types)
                .filter(|(n, t)| !matches!(t, Y::Opt(_) | Y::Unknown) && !el.attrs.iter().any(|a| a.name == **n))
                .map(|(n, _)| n.as_str())
                .collect();
            if !missing.is_empty() {
                let msg = format!("`{}` needs `{}`", el.tag, missing.join("`, `"));
                self.err(el.pos, "H072", &msg, Some("pass it, or make the prop optional: `T?`"));
            }
            if let Some(t) = &el.text {
                let ty = self.infer(t, None);
                self.showable(t, &ty, "text");
            }
            self.push();
            self.part(&el.children);
            self.pop();
            return;
        }
        if let Some(t) = &el.text {
            let ty = self.infer(t, None);
            // (An `image` takes an address; anything else that cannot be shown as words is refused.)
            if !matches!(el.tag.as_str(), "image" | "img") || strip(&ty) == image() {
                self.showable(t, &ty, if el.tag == "image" { "an `image`" } else { "text" });
            }
        }
        self.swiped(el, None, &[]);
        for a in &el.attrs {
            self.pos = a.pos;
            let name = a.name.as_str();
            // `root title=… badge=…`: the page's title and the number on the app's icon, kept current.
            // `root unsaved=(dirty)`: work that is not saved (a bool, or the words to ask with).
            if el.tag == "root" && name == "unsaved" {
                let t = self.infer(&a.val, None);
                if !matches!(strip(&t), Y::Bool | Y::Str | Y::Unknown) {
                    let msg = "`root unsaved=` says whether the page has work that is not saved: a bool, or the words to ask with";
                    self.err(a.pos, "H253", msg, Some("root unsaved=(draft != saved), or root unsaved=(dirty ? \"Your note is not saved\" : \"\")"));
                }
                continue;
            }
            if el.tag == "root" && matches!(name, "title" | "badge" | "description" | "image") {
                if name == "title" {
                    self.fit(&a.val, &opt(Y::Str), "the page's title, on `root`,");
                } else if name == "description" {
                    self.fit(&a.val, &opt(Y::Str), "what the page says of itself, on `root`,");
                } else if name == "image" {
                    self.fit(&a.val, &opt(Y::Str), "the shared link's picture, on `root`,");
                } else {
                    self.fit(&a.val, &opt(Y::Num), "the number on the app's icon, on `root`,");
                }
                continue;
            }
            if tables::event(name).is_some()
                || (el.tag == "camera" && name == "scan")
                || (el.tag == "surface" && (name == "typed" || name == "composing"))
                || (matches!(el.tag.as_str(), "audio" | "video") && name == "ended")
            {
                let payload = self.payload(el, name);
                self.handler(payload, a);
                continue;
            }
            if name == "swipes" && el.attrs.iter().any(|b| b.name == "swipe") {
                let what = "the way a swipe goes, as a word: `swipes=\"y\"` (none: no swipe now),";
                self.fit(&a.val, &opt(Y::Str), what);
                continue;
            }
            if name == "seen-margin" && el.attrs.iter().any(|b| b.name == "seen") {
                let got = self.infer(&a.val, None);
                if !self.fits(&got, &Y::Num) && !self.fits(&got, &Y::Str) {
                    let msg = format!(
                        "`seen-margin=` is how far outside the view counts as in it, and this is {}",
                        self.show(&got)
                    );
                    self.err(self.at(&a.val), "H219", &msg, Some("seen-margin=400 (pixels on every side), or as CSS says a margin: seen-margin=\"600px 0px\""));
                }
                continue;
            }
            if name == "wheels" && el.attrs.iter().any(|b| b.name == "wheel") {
                let what = "the way of the wheel it takes, as a word: `wheels=\"x\"` (none: not now),";
                self.fit(&a.val, &opt(Y::Str), what);
                continue;
            }
            // What is carried may be anything; its kind, and the kinds a receiver takes, are words.
            if name == "drag" {
                self.infer(&a.val, None);
                continue;
            }
            if (name == "kind" && el.attrs.iter().any(|b| b.name == "drag"))
                || (name == "takes" && el.attrs.iter().any(|b| b.name == "dropped" || b.name == "over"))
            {
                let what = if name == "kind" {
                    "what kind of thing is carried, as a word: `drag=p.id kind=\"photo\"`,"
                } else {
                    "the kinds it receives, as words: `takes=\"photo clip\"`,"
                };
                self.fit(&a.val, &Y::Str, what);
                continue;
            }
            // Where a surface that takes typing draws its caret.
            if el.tag == "surface" && name == "caret" {
                let place = Y::Rec(vec![("x".into(), Y::Num), ("y".into(), Y::Num), ("height".into(), opt(Y::Num))]);
                self.fit(&a.val, &place, "where the caret is drawn, `{x, y, height}`,");
                continue;
            }
            if el.tag == "canvas" && (name == "boxes" || name == "scene") {
                self.infer(&a.val, None);
                continue;
            }
            if el.tag == "canvas" && name == "camera" && el.attrs.iter().any(|a| a.name == "boxes" || a.name == "scene")
            {
                self.infer(&a.val, None);
                continue;
            }
            if el.tag == "surface" && (name == "draw" || name == "animate" || name == "gl") {
                self.infer(&a.val, None);
                continue;
            }
            // `keys="mod+s tab"`: the chords a `key` handler takes from the browser.
            if name == "keys" && el.attrs.iter().any(|b| b.name == "key" || b.name == "keyup") {
                self.fit(&a.val, &Y::Str, "the chords it takes, as text: `keys=\"mod+s mod+d tab\"` (or \"all\"),");
                continue;
            }
            if name == "ref" {
                self.fit(
                    &a.val,
                    &opt(Y::Rec(vec![("element".into(), Y::Num)])),
                    "what `ref` fills: a state declared `state box: element? = none`,",
                );
                continue;
            }
            if let Some((_, kind)) = tables::widget(&el.tag).and_then(|w| w.props.iter().find(|(n, _)| *n == name)) {
                let what = format!("`{}` on a `{}`", name, el.tag);
                match kind {
                    // (none is "not said": a kit component passes its own optional prop on.)
                    's' => {
                        self.fit(&a.val, &opt(Y::Str), &what);
                    }
                    'n' => {
                        self.fit(&a.val, &opt(Y::Num), &what);
                    }
                    'b' => {
                        self.fit(&a.val, &opt(Y::Bool), &what);
                    }
                    'h' => {
                        let payload = widget_payload(&el.tag, name);
                        self.handler(payload, a);
                    }
                    _ => {
                        self.infer(&a.val, None);
                    }
                }
                continue;
            }
            if el.tag == "popover" && name == "on" {
                continue;
            }
            if el.tag == "canvas" && name == "tool" && el.attrs.iter().any(|a| a.name == "boxes" || a.name == "scene") {
                self.fit(&a.val, &Y::Str, "what the pointer does on a `canvas` of boxes: \"orbit\", or a tool's name,");
                continue;
            }
            if el.tag == "canvas"
                && (name == "render" || name == "sun")
                && el.attrs.iter().any(|a| a.name == "boxes" || a.name == "scene")
            {
                self.fit(
                    &a.val,
                    &Y::Str,
                    if name == "render" {
                        "how a `canvas` of boxes is drawn: \"plain\", \"still\" (a saved picture is lit) or \"real\","
                    } else {
                        "the sun on a `canvas` of boxes, as \"turn,height,strength\" in degrees,"
                    },
                );
                continue;
            }
            if el.tag == "canvas"
                && (name == "samples" || name == "exposure")
                && el.attrs.iter().any(|a| a.name == "boxes" || a.name == "scene")
            {
                self.fit(&a.val, &Y::Num, "a number for the lit picture of a `canvas` of boxes");
                continue;
            }
            if el.tag == "canvas" && name == "view" && el.attrs.iter().any(|a| a.name == "boxes" || a.name == "scene") {
                self.fit(
                    &a.val,
                    &Y::Str,
                    "which way a `canvas` of boxes is seen: \"iso\", \"front\", \"left\", \"plan\",",
                );
                continue;
            }
            if el.tag == "canvas" && name == "layers" {
                self.fit(&a.val, &Y::Array(Box::new(ply())), "the layers a `canvas` shows, each {sheet},");
                continue;
            }
            // `video of=peer`: someone in a call; `screen`: what they share, not their camera.
            if el.tag == "video" && el.attrs.iter().any(|b| b.name == "of") && matches!(name, "of" | "screen") {
                if name == "of" {
                    self.fit(&a.val, &opt(peer()), "who a `video of=` shows (one of `call.peers`, or `call.me`)");
                } else if !matches!(a.val, Expr::Bool(_)) {
                    let fix = "`video of=p screen`: the word alone";
                    self.err(
                        a.pos,
                        "H067",
                        "`screen` on a `video of=` is written alone: it shows what they share",
                        Some(fix),
                    );
                }
                continue;
            }
            // An `audio` or a `video` led from the page: whether it plays, where it is, how fast, how loud.
            if matches!(el.tag.as_str(), "audio" | "video")
                && !el.attrs.iter().any(|b| b.name == "of")
                && matches!(name, "playing" | "at" | "rate" | "volume" | "duration")
            {
                let tag = &el.tag;
                let (want, what) = match name {
                    "playing" => {
                        (Y::Bool, format!("whether {} `{tag}` is playing", if tag == "audio" { "an" } else { "a" }))
                    }
                    "at" => (Y::Num, format!("where the `{tag}` is, in seconds,")),
                    "rate" => (Y::Num, format!("how fast the `{tag}` plays (1 is as it was made)")),
                    "volume" => (Y::Num, format!("how loud the `{tag}` is, 0 to 1,")),
                    _ => (Y::Num, format!("what the `{tag}` writes its length to, in seconds,")),
                };
                self.fit(&a.val, &want, &what);
                continue;
            }
            if el.tag == "camera" && matches!(name, "on" | "facing") {
                let (want, what) = if name == "on" {
                    (Y::Bool, "whether a `camera` is on")
                } else {
                    (Y::Str, "which way a `camera` faces: \"back\" or \"front\",")
                };
                self.fit(&a.val, &want, what);
                continue;
            }
            if matches!(a.val, Expr::Block(_)) {
                continue;
            }
            if el.tag == "reel" && matches!(name, "clips" | "layers" | "sounds" | "at" | "playing" | "levels" | "frame")
            {
                let n = |k: &str| (k.to_string(), Y::Num);
                let (want, what) = match name {
                    "levels" => {
                        (levels(), "what a `reel` writes how loud it is to, {peak, rms} (each a list of numbers),")
                    }
                    "frame" => {
                        (Y::Rec(vec![n("width"), n("height")]), "the shape of a `reel`'s film, {width, height},")
                    }
                    "clips" => (Y::Array(Box::new(clip())), "the clips a `reel` plays, each {src, from, to},"),
                    "layers" => (
                        Y::Array(Box::new(layer())),
                        "the layers over a `reel`, each {at, len} with an image or a text,",
                    ),
                    "sounds" => (Y::Array(Box::new(track())), "the sounds under a `reel`, each {src, at},"),
                    "at" => (Y::Num, "where a `reel` is, in seconds,"),
                    _ => (Y::Bool, "whether a `reel` is playing"),
                };
                self.fit(&a.val, &want, what);
                continue;
            }
            // Where HTML has its own words for the attribute (`type=search`), a bare word is that word, an
            // action or fn of the same name notwithstanding: view.rs writes it so.
            if matches!(&a.val, Expr::Id(w, _) if tables::keyword(name, w)) {
                continue;
            }
            let t = self.infer(&a.val, None);
            if BOOL_ATTRS.contains(&name) && tables::is_html_attr(&el.tag, name) {
                if !matches!(strip(&t), Y::Bool | Y::Unknown) {
                    let msg = format!("`{name}` is bool, not {}", self.show(&t));
                    let fix = match strip(&t) {
                        Y::Num => Some("compare it: `n > 0`"),
                        Y::Str => Some("test it: `s.isEmpty()` or `s != \"\"`"),
                        Y::Array(_) => Some("test it: `xs.isEmpty()`"),
                        _ => None,
                    };
                    self.err(self.at(&a.val), "H067", &msg, fix);
                }
            } else if matches!(strip(&t), Y::Array(_) | Y::Rec(_) | Y::Shape(_) | Y::Fn(..)) {
                // (On a style, a bare word that names a fn is the style's own word: `flex-wrap=wrap`.)
                let word = matches!(a.val, Expr::Id(..)) && matches!(t, Y::Fn(..));
                if !(word && tables::is_css(name) && !tables::is_html_attr(&el.tag, name)) {
                    let msg = format!("`{name}` can't take {}", self.show(&t));
                    self.err(self.at(&a.val), "H069", &msg, None);
                }
            }
        }
        // `hover …`, `phone …` lines: their values are styles too, and may be worked out.
        for a in el.pseudo.iter().flat_map(|(_, attrs)| attrs) {
            self.pos = a.pos;
            if matches!(a.val, Expr::Block(_)) {
                continue;
            }
            let t = self.infer(&a.val, None);
            let word = matches!(a.val, Expr::Id(..)) && matches!(t, Y::Fn(..));
            if !word && matches!(strip(&t), Y::Array(_) | Y::Rec(_) | Y::Shape(_) | Y::Fn(..)) {
                let msg = format!("`{}` can't take {}", a.name, self.show(&t));
                self.err(self.at(&a.val), "H069", &msg, None);
            }
        }
        self.push();
        self.nodes(&el.children);
        self.pop();
    }

    /// `swipe=` (and `wheels=`) on an element, or on a component (whose first element is `first`): what it
    /// stands beside.
    fn swiped(&mut self, el: &El, first: Option<&El>, props: &[String]) {
        let said = |n: &str| el.attrs.iter().find(|a| a.name == n && !props.contains(&a.name));
        if let (Some(_), Some(Attr { val: Expr::Str(s) | Expr::Id(s, _), pos, .. })) = (said("wheel"), said("wheels")) {
            let written = matches!(said("wheels").map(|a| &a.val), Some(Expr::Str(_)));
            if !matches!(s.as_str(), "x" | "y") && (written || self.lookup(s).is_none()) {
                let msg = format!("`{s}` is not a way a wheel turns");
                let fix = "wheels=\"x\" (to either side: a trackpad's two fingers, Shift and a wheel) or \"y\" (up and down); without it, every way";
                self.err(*pos, "H196", &msg, Some(fix));
            }
        }
        let Some(swipe) = said("swipe") else { return };
        let inner = |n: &str| first.is_some_and(|f| f.attrs.iter().any(|a| a.name == n));
        if said("pointermove").is_some() || inner("pointermove") {
            let msg = "`swipe=` and `pointermove=` are on the same element: each would take the pointer from the other";
            let fix = "use `swipe=` alone (it hands over dx, dy and the speed on every move), or put one of the two on an element around the other: a drag inside keeps its pointer, and the swipe starts everywhere else";
            self.err(swipe.pos, "H180", msg, Some(fix));
        }
        let tag = first.map_or(el.tag.as_str(), |f| f.tag.as_str());
        let space = |n: &str| el.attrs.iter().any(|a| a.name == n) || inner(n);
        let own = match tag {
            "input" | "textarea" | "select" => Some("a drag there is the field's own (its words, its thumb)"),
            "editor" | "terminal" | "flow" | "chart" | "htmlframe" | "richtext" => {
                Some("a drag there is its own (words are chosen, the view is moved)")
            }
            "canvas" if space("boxes") || space("scene") => Some("a drag there turns the view"),
            _ => None,
        };
        if let Some(why) = own {
            let msg = format!("`swipe=` on `{tag}` would never be heard: {why}");
            self.err(swipe.pos, "H183", &msg, Some("put `swipe=` on an element around it"));
        }
        if let Some(Attr { val: Expr::Str(s) | Expr::Id(s, _), pos, .. }) = said("swipes") {
            let word = matches!(s.as_str(), "x" | "y" | "left" | "right" | "up" | "down");
            let held = self.lookup(s).is_some();
            let written = matches!(said("swipes").map(|a| &a.val), Some(Expr::Str(_)));
            if !word && (written || !held) {
                let msg = format!("`{s}` is not a way to swipe");
                let fix = "swipes=\"x\" (either way across, unsaid), \"y\" (up or down), or one way only: \"left\", \"right\", \"up\", \"down\"";
                self.err(*pos, "H182", &msg, Some(fix));
            }
        }
    }

    /// A `{…}` handler: like an action's body, a `?` in it may fail. `it` is
    /// what the event hands over, unless the page has an `it` of its own.
    fn handler_block(&mut self, ss: &[Stmt], it: Option<Type>) {
        self.fns.push((None, Vec::new(), false));
        match it.filter(|_| self.lookup("it").is_none()) {
            Some(t) => {
                self.push();
                self.bind("it", t);
                self.block(ss);
                self.pop();
            }
            None => self.block(ss),
        }
        self.fns.pop();
    }

    /// What a handler written on a component under an event's name is handed:
    /// what the component hands that prop, or, for what is not a prop, what
    /// the event hands on the component's first element.
    fn handed(&self, comp: &str, event: &str, depth: u8) -> Option<Type> {
        let through = |el: &El, ev: &str| {
            if !el.tag.starts_with(char::is_uppercase) {
                self.payload(el, ev)
            } else if depth < 4 {
                self.handed(&el.tag, ev, depth + 1)
            } else {
                Some(Y::Unknown)
            }
        };
        let (names, _) = self.comps.get(comp)?;
        let (first, hands) = self.shells.get(comp)?;
        if names.iter().any(|n| n == event) {
            // (One it calls in its own code may be handed anything.)
            match hands.iter().find(|(p, _, _)| p == event) {
                Some((_, el, ev)) => through(el, ev),
                None => Some(Y::Unknown),
            }
        } else {
            match first {
                Some(el) => through(el, event),
                None => through(&bare("view", &[]), event),
            }
        }
    }

    /// What an event hands its handler after the captured arguments.
    /// The options of `html.clean` (`clean`) or `html.text`, where they are written out: the
    /// names it takes, and the words `images` takes (H395).
    fn html_options(&mut self, o: &Expr, clean: bool) {
        let Expr::Object(fields) = o else {
            self.infer(o, None);
            return;
        };
        let names: &[&str] = if clean { &["images", "proxy", "cid", "styles"] } else { &["links"] };
        let p = self.at(o);
        for (k, v) in fields {
            if !names.contains(&k.as_str()) {
                let fix = if clean {
                    "it takes images (\"block\", \"proxy\" or \"allow\"), proxy, cid and styles"
                } else {
                    "it takes links"
                };
                self.err(
                    p,
                    "H395",
                    &format!("`html.{}` takes no `{k}`", if clean { "clean" } else { "text" }),
                    Some(fix),
                );
                continue;
            }
            match k.as_str() {
                "images" => {
                    if let Expr::Str(w) = v {
                        if !matches!(w.as_str(), "block" | "proxy" | "allow") {
                            let msg = format!("`images` is \"block\", \"proxy\" or \"allow\", not \"{w}\"");
                            self.err(p, "H395", &msg, Some("images: \"block\" leaves remote pictures out"));
                        } else if w == "proxy" && !fields.iter().any(|f| f.0 == "proxy") {
                            self.err(
                                p,
                                "H395",
                                "`images: \"proxy\"` needs the proxy's address",
                                Some("proxy: \"https://img.example.com/?u={url}\""),
                            );
                        }
                    } else {
                        self.fit(v, &Y::Str, "`images`");
                    }
                }
                "proxy" => {
                    self.fit(v, &Y::Str, "`proxy` (an address with {url} in it)");
                }
                "styles" | "links" => {
                    self.fit(v, &Y::Bool, &format!("`{k}`"));
                }
                _ => {
                    self.infer(v, None);
                }
            }
        }
    }

    fn payload(&self, el: &El, event: &str) -> Option<Type> {
        match event {
            "key" | "keyup" => Some(Y::Str),
            "drop" => Some(file()),
            // What was carried (anything: json), its kind, and where it was let go.
            "dropped" | "over" => {
                let n = |k: &str| (k.to_string(), Y::Num);
                let mut fs = vec![("value".into(), Y::Unknown), ("kind".into(), Y::Str)];
                fs.extend([n("x"), n("y"), n("width"), n("height")]);
                for k in ["shift", "alt", "ctrl", "meta"] {
                    fs.push((k.into(), Y::Bool));
                }
                // (While it is held over: none once it has left.)
                Some(if event == "over" { opt(Y::Rec(fs)) } else { Y::Rec(fs) })
            }
            "paste" | "pastefiles" => {
                Some(Y::Rec(vec![("text".into(), Y::Str), ("files".into(), Y::Array(Box::new(file())))]))
            }
            "resized" => Some(Y::Rec(vec![("width".into(), Y::Num), ("height".into(), Y::Num)])),
            // An `htmlframe`'s: the address of a link pressed in the letter, and what cleaning it found.
            "link" if el.tag == "htmlframe" => Some(Y::Str),
            "cleaned" if el.tag == "htmlframe" => Some(Y::Rec(vec![
                ("html".into(), Y::Str),
                ("images".into(), Y::Array(Box::new(Y::Str))),
                ("links".into(), Y::Array(Box::new(Y::Str))),
                ("removed".into(), Y::Array(Box::new(Y::Str))),
                ("trackers".into(), Y::Num),
            ])),
            // Whether it is in view now, and how much of it shows (0 to 1).
            "seen" => Some(Y::Rec(vec![("visible".into(), Y::Bool), ("ratio".into(), Y::Num)])),
            "pinch" => Some(Y::Rec(vec![
                ("scale".into(), Y::Num),
                ("x".into(), Y::Num),
                ("y".into(), Y::Num),
                ("done".into(), Y::Bool),
            ])),
            "scan" => Some(code()),
            // What was typed, composed or pasted on a surface.
            "typed" | "composing" => Some(Y::Str),
            "swipe" => {
                let mut fs: Vec<(String, Type)> =
                    ["dx", "dy", "vx", "vy"].iter().map(|k| (k.to_string(), Y::Num)).collect();
                fs.push(("phase".into(), Y::Str));
                fs.extend(["tx", "ty", "width", "height"].iter().map(|k| (k.to_string(), Y::Num)));
                fs.push(("type".into(), Y::Str));
                Some(Y::Rec(fs))
            }
            "pointerdown" | "pointerup" | "pointermove" | "pointercancel" | "wheel" | "contextmenu" | "dblclick" => {
                let n = |k: &str| (k.to_string(), Y::Num);
                let mut fs = vec![n("x"), n("y"), n("width"), n("height")];
                // Which keys are held, which button, how hard a pen presses.
                for k in ["shift", "alt", "ctrl", "meta"] {
                    fs.push((k.into(), Y::Bool));
                }
                fs.extend([n("button"), n("pressure")]);
                // Which pointer (a finger keeps its number from down to up), of what kind, and whether the first down.
                fs.extend([n("id"), ("type".into(), Y::Str), ("primary".into(), Y::Bool)]);
                if event == "wheel" {
                    fs.extend([n("dx"), n("dy"), ("pinch".into(), Y::Bool)]);
                }
                Some(Y::Rec(fs))
            }
            "input" | "change" => Some(match el.tag.as_str() {
                "select" | "textarea" => Y::Str,
                "input" => match el.attrs.iter().find(|a| a.name == "type").map(|a| &a.val) {
                    None => Y::Str,
                    Some(Expr::Id(t, _) | Expr::Str(t)) => match t.as_str() {
                        "checkbox" | "radio" => Y::Bool,
                        "number" | "range" => Y::Num,
                        _ => Y::Str,
                    },
                    Some(_) => Y::Unknown,
                },
                _ => Y::Unknown,
            }),
            _ => None,
        }
    }

    fn handler(&mut self, payload: Option<Type>, a: &Attr) {
        let p = self.at(&a.val);
        let func = |s: &Self, e: &Expr| match e {
            Expr::Id(n, _) => s.lookup(n).map(|v| v.now.clone()),
            _ => None,
        };
        match &a.val {
            Expr::Block(ss) => self.handler_block(ss, payload),
            v @ Expr::Id(n, _) => match func(self, v) {
                Some(Y::Fn(ps, _)) => {
                    if ps.len() > payload.is_some() as usize {
                        let msg = format!("`{n}` takes {} argument{}", ps.len(), if ps.len() == 1 { "" } else { "s" });
                        let fix = format!("pass them: `{}={n}(…)`", a.name);
                        self.err(p, "H071", &msg, Some(&fix));
                    } else if let (Some(pt), Some(want)) = (&payload, ps.first()) {
                        if !self.fits(pt, want) {
                            let msg = format!(
                                "`{}` hands `{n}` a {}, and it takes {}",
                                a.name,
                                self.show(pt),
                                self.show(want)
                            );
                            self.err(p, "H067", &msg, None);
                        }
                    }
                }
                Some(Y::Unknown) | None => {}
                Some(t) => {
                    let msg = format!("`{n}` is {}, not an action", self.show(&t));
                    let fix = match a.name.as_str() {
                        "shortcut" => "write a block: `shortcut \"…\" {…}`".to_string(),
                        name => format!("write a block: `{name}={{…}}`"),
                    };
                    self.err(p, "H070", &msg, Some(&fix));
                }
            },
            Expr::Call(callee, args) => match (func(self, callee), &payload) {
                // The payload fills the last parameter.
                (Some(Y::Fn(ps, _)), Some(pt)) if args.len() + 1 == ps.len() => {
                    self.args(&text(callee), &ps[..args.len()], args, p);
                    if !self.fits(pt, &ps[args.len()]) {
                        let msg = format!(
                            "`{}` hands `{}` a {}, and it takes {}",
                            a.name,
                            text(callee),
                            self.show(pt),
                            self.show(&ps[args.len()])
                        );
                        self.err(p, "H067", &msg, None);
                    }
                }
                _ => {
                    self.infer(&a.val, None);
                }
            },
            v => {
                self.infer(v, None);
            }
        }
    }
}

/// An element without its children.
fn bare(tag: &str, attrs: &[Attr]) -> El {
    El { tag: tag.into(), pos: (1, 1), text: None, attrs: attrs.to_vec(), pseudo: Vec::new(), children: Vec::new() }
}

/// A component's first element, and where it gives a prop to an element as an event's handler.
fn shell(body: &Body, params: &[String]) -> (Option<El>, Vec<(String, El, String)>) {
    fn hands(ns: &[Node], params: &[String], out: &mut Vec<(String, El, String)>) {
        for n in ns {
            match n {
                Node::El(el) => {
                    for a in &el.attrs {
                        match &a.val {
                            Expr::Id(p, _) if tables::event(&a.name).is_some() && params.contains(p) => {
                                out.push((p.clone(), bare(&el.tag, &el.attrs), a.name.clone()))
                            }
                            _ => {}
                        }
                    }
                    hands(&el.children, params, out);
                }
                Node::Route { body, .. } | Node::For { body, .. } => hands(body, params, out),
                Node::If(_, a, b, _) => {
                    hands(a, params, out);
                    hands(b, params, out);
                }
                _ => {}
            }
        }
    }
    let first = body.view.iter().find_map(|n| match n {
        Node::El(el) => Some(Some(bare(&el.tag, &el.attrs))),
        Node::If(..) | Node::For { .. } | Node::Route { .. } => Some(None),
        _ => None,
    });
    let mut out = Vec::new();
    hands(&body.view, params, &mut out);
    (first.flatten(), out)
}
