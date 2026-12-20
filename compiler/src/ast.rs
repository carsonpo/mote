//! The syntax tree.

use std::collections::HashMap;

pub type Pos = (u32, u32);

/// `server off fn`: runs on the back end in a dedicated Worker thread with progress & cancellation.
pub const SERVER_OFF: u8 = 15;
/// `native fn`: runs on the local machine in the desktop native host.
pub const NATIVE_FN: u8 = 40;
/// `native live fn`: reactive subscription pushed from the local desktop native host.
pub const NATIVE_LIVE: u8 = 41;
/// `native off fn`: runs on a Worker thread in the local desktop native host with progress & cancel.
pub const NATIVE_OFF: u8 = 42;
/// `native start`: runs when the desktop native host starts up.
pub const NATIVE_START: u8 = 43;
/// `native stop`: runs when the desktop native host shuts down.
pub const NATIVE_STOP: u8 = 44;

pub fn is_native_thread(t: u8) -> bool {
    matches!(t, NATIVE_FN | NATIVE_LIVE | NATIVE_OFF | NATIVE_START | NATIVE_STOP)
}

pub fn is_native_callable(t: u8) -> bool {
    matches!(t, NATIVE_FN | NATIVE_LIVE | NATIVE_OFF)
}

/// One part of a program as it is written: what it is, its name if it has one (a declaration's,
/// a tag's, an operator), and where it starts and ends (the column just past it). The parser
/// notes one for every declaration, statement, node of markup, attribute, parameter, type and
/// expression: together they are the whole tree, each inside the one that holds it (`tree.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub kind: &'static str,
    pub name: String,
    pub start: Pos,
    pub end: Pos,
}

/// Element kind of a fixed-type numeric list (`f64[]`, `i32[]`, `f32[]`, `u32[]`),
/// compiled to a JavaScript TypedArray (`Float64Array`, `Int32Array`, `Float32Array`, `Uint32Array`)
/// and packed linear memory in WebAssembly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypedKind {
    F64,
    I32,
    F32,
    U32,
}

impl TypedKind {
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "f64" => Some(Self::F64),
            "i32" => Some(Self::I32),
            "f32" => Some(Self::F32),
            "u32" => Some(Self::U32),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::F64 => "f64",
            Self::I32 => "i32",
            Self::F32 => "f32",
            Self::U32 => "u32",
        }
    }
    pub fn js_ctor(self) -> &'static str {
        match self {
            Self::F64 => "Float64Array",
            Self::I32 => "Int32Array",
            Self::F32 => "Float32Array",
            Self::U32 => "Uint32Array",
        }
    }
    pub fn elem_shift(self) -> i32 {
        match self {
            Self::F64 => 3,
            Self::I32 | Self::F32 | Self::U32 => 2,
        }
    }
}

/// A type as written: `string`, `Todo[]`, `number?`, `{x: number}`.
#[derive(Clone, Debug)]
pub enum Ty {
    Name(String, Pos),
    Array(Box<Ty>),
    Opt(Box<Ty>),
    Record(Vec<(String, Ty)>),
    /// A form the checker does not model yet (function types, generics).
    Unknown,
}

#[derive(Clone, Debug)]
pub enum TplE {
    Text(String),
    Code(Expr),
}

#[derive(Clone, Debug)]
pub enum Expr {
    Num(String),
    Str(String),
    Tpl(Vec<TplE>),
    Color(String),
    /// A number with a unit in an attribute value: `12px`, `50%`.
    Dim(String),
    /// A hyphenated keyword in an attribute value: `space-between`.
    Bare(String),
    Bool(bool),
    None,
    Id(String, Pos),
    /// Object, field, and whether the access is `?.`.
    Member(Box<Expr>, String, bool),
    Index(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    /// A lambda: `(a: T, b): R => expr` or `x => { let y = ...; return y }`.
    Lambda(Vec<String>, Vec<Option<Ty>>, Option<Ty>, Box<Expr>),
    Unary(&'static str, Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Array(Vec<Expr>),
    Object(Vec<(String, Expr)>),
    Spread(Box<Expr>),
    /// `a else b`: `a`, or `b` when `a` fails. `b` may be `err => …`.
    Else(Box<Expr>, Box<Expr>),
    /// A value with the type its `let` declares: `let xs: Post[] = …`.
    Typed(Box<Expr>, Ty),
    /// `a?`: `a`, or its failure handed to the enclosing action or fn.
    Try(Box<Expr>),
    /// A handler block in an attribute value: `press={n += 1}`.
    Block(Vec<Stmt>),
    /// JavaScript the emitter made; never parsed from source.
    Raw(String),
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Let(String, Expr, Pos),
    Assign(Expr, &'static str, Expr, Pos),
    Expr(Expr, Pos),
    If(Expr, Vec<Stmt>, Option<Vec<Stmt>>),
    For(String, Expr, Vec<Stmt>, Pos),
    While(Expr, Vec<Stmt>),
    Return(Option<Expr>),
    Break,
    Continue,
    /// `atomic` + a block: the model operations inside are one, all or none.
    Atomic(Vec<Stmt>, Pos),
}

#[derive(Clone, Debug)]
pub struct Attr {
    pub name: String,
    pub pos: Pos,
    pub val: Expr,
}

#[derive(Clone, Debug)]
pub struct El {
    pub tag: String,
    pub pos: Pos,
    /// The positional value after the tag: `text "hi"`, `image "a.png"`.
    pub text: Option<Expr>,
    pub attrs: Vec<Attr>,
    /// `hover …`, `active …`, `focus …` lines: (pseudo-class, style attributes).
    pub pseudo: Vec<(String, Vec<Attr>)>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug)]
pub enum Node {
    El(El),
    /// `task`: statements that run when this part of the page is built.
    Task(Vec<Stmt>, Pos),
    /// `every ms` / `after ms`: statements on a timer that stops when this
    /// part of the page is removed.
    Timer {
        every: bool,
        ms: Expr,
        body: Vec<Stmt>,
        pos: Pos,
    },
    /// `watch value`: statements that run after the value changes.
    Watch {
        on: Expr,
        body: Vec<Stmt>,
        pos: Pos,
    },
    /// `shortcut "mod+k" openSearch`: an action, a call or a block run when the chord is
    /// pressed, wherever the keyboard is. `fields`: also while a field has the caret.
    Shortcut {
        chords: String,
        act: Expr,
        fields: bool,
        pos: Pos,
    },
    /// A named `task`: the action of that name, started here.
    Start(String),
    /// `let x = e` among markup: a derived value for the nodes after it.
    Let(String, Expr, Pos),
    /// `route "/note/:id"`: its children show while the address matches.
    /// Routes that follow one another are one group; the first match wins.
    Route {
        pattern: String,
        /// What a shared link to this address shows, and the tab: `route "/pricing" title="Pricing"
        /// description="…" image="pricing.png"` (build.rs, `Share`).
        attrs: Vec<Attr>,
        body: Vec<Node>,
        pos: Pos,
    },
    If(Expr, Vec<Node>, Vec<Node>, Pos),
    For {
        var: String,
        idx: Option<String>,
        iter: Expr,
        key: Option<Expr>,
        /// `virtual`: only the rows in view are drawn (`runtime/page/virtual.mote`).
        virt: Option<Box<Virtual>>,
        body: Vec<Node>,
        pos: Pos,
    },
}

/// `for r in rows key=r.id virtual=32 sticky=r.head`: what a virtual `for` says beyond a plain one.
#[derive(Clone, Debug)]
pub struct Virtual {
    /// `virtual=32`: every row's size along the list's way, in pixels; none: each is measured.
    pub size: Option<Expr>,
    /// `sticky=cond`: the rows that head a group, kept drawn while the rows after them show.
    pub sticky: Option<Expr>,
    pub pos: Pos,
}

/// A field of a `model`: `owner: User = me`, `email: string unique`.
#[derive(Clone, Debug)]
pub struct ModelField {
    pub name: String,
    pub ty: Ty,
    /// `= value`: a literal, `now` or `me`.
    pub default: Option<Expr>,
    /// `= now always`: set again on every change.
    pub always: bool,
    pub key: bool,
    pub unique: bool,
    /// Never sent to the page.
    pub hidden: bool,
    /// `= me private`: sent to the page of the person it names, and to nobody else's.
    pub private: bool,
    /// A reference, when its row goes: 0 not said (`restrict`), 1 `restrict`, 2 `cascade`, 3 `clear`.
    pub gone: u8,
    /// `was oldName`: a rename.
    pub was: Option<String>,
    pub pos: Pos,
}

/// `read, add if expr` or `change if expr then expr` or `read anyone`: who may, when the page asks.
#[derive(Clone, Debug)]
pub struct ModelRule {
    pub ops: Vec<String>,
    /// `change text, edited if …`: the fields this rule lets the page change (none named: any).
    pub fields: Vec<String>,
    /// None: `anyone`.
    pub cond: Option<Expr>,
    pub then: Option<Expr>,
    pub pos: Pos,
}

/// `model Name` (kept on the back end) or `local model Name` (kept in this browser).
#[derive(Clone, Debug)]
pub struct Model {
    pub name: String,
    pub local: bool,
    pub was: Option<String>,
    pub fields: Vec<ModelField>,
    pub uniques: Vec<(Vec<String>, Pos)>,
    pub indexes: Vec<(Vec<String>, Pos)>,
    /// `index text, title fulltext`: the fields a full-text index is kept over.
    pub fulltext: Vec<(Vec<String>, Pos)>,
    /// `check expr else "why"`.
    pub checks: Vec<(Expr, Option<String>, Pos)>,
    pub rules: Vec<ModelRule>,
    /// `dropped field`: the word that lets a removed field's data go.
    pub dropped: Vec<String>,
    /// `confirmed`, as a line: where it was said. A write of this model from the page waits for the back end.
    pub confirmed: Vec<Pos>,
    pub pos: Pos,
}

/// `limit 5 per minute by ip`: how often a call may be made.
#[derive(Clone, Debug)]
pub struct Limit {
    pub count: f64,
    /// `second`, `minute`, `hour`, `day`, as written.
    pub per: String,
    /// `me`, `ip`, or a parameter's name; none: by who is signed in, else by address.
    pub by: Option<String>,
    pub pos: Pos,
}

/// What stands after a `server fn`'s parameters, beyond the one word `requires` keeps.
#[derive(Clone, Debug, Default)]
pub struct Guard {
    /// The `requires` test, when one was written.
    pub test: Option<Expr>,
    pub limit: Option<Limit>,
    /// `cors=…` on a `server route`: which other origins' pages may ask it (`routes.rs`).
    pub cors: Option<(Expr, Pos)>,
    /// `body=4096` on a `server route` or a `server fn`: the most bytes it may be sent, in
    /// place of MOTE_MAX_BODY (`routes::body_caps`).
    pub body: Option<(Expr, Pos)>,
}

/// `rollup daily by name, day count, uniq(who)`: a fact's table of counts kept as rows come in.
#[derive(Clone, Debug)]
pub struct Rollup {
    pub name: String,
    /// Fields of the fact, or `hour`, `day`, `week`, `month` (of `at`).
    pub by: Vec<String>,
    /// `(what, field, its name)`: `("count", "", "count")`, `("uniq", "who", "uniqWho")`.
    pub measures: Vec<(String, String, String)>,
    pub pos: Pos,
}

/// What a `log` or a `fact` says beyond a model's fields (`stream.rs`).
#[derive(Clone, Debug, Default)]
pub struct StreamDecl {
    /// `fact Name`: an analytics table; else `log Name`, the event log.
    pub fact: bool,
    /// `keep 30 days`, `keep 2 GB`: as days and as bytes, and where each was said.
    pub keep_days: Option<(f64, Pos)>,
    pub keep_bytes: Option<(f64, Pos)>,
    /// `capture`: the log takes events from outside, at `POST /capture`.
    pub capture: Option<Pos>,
    /// `order app, name, at`: the fact's sort keys.
    pub order: Option<(Vec<String>, Pos)>,
    /// `partition month` (or `day`, `none`).
    pub partition: Option<(String, Pos)>,
    pub rollups: Vec<Rollup>,
    /// Lines a log or a fact does not take, as (the word, where): refused in `stream.rs`.
    pub refused: Vec<(String, Pos)>,
}

#[derive(Clone, Debug)]
pub enum Item {
    Model(Model),
    /// `log Events` or `fact Event`: declared like a model, kept apart from the models (`stream.rs`).
    Stream(Model, StreamDecl),
    /// `dropped Name`: the word that lets a removed model's data go.
    Dropped(String, Pos),
    /// `readonly Order, Customer`: models this program only reads (several apps on one
    /// database: the model's declaration is shared, and this line is the app's own).
    Readonly(Vec<String>, Pos),
    State {
        name: String,
        ty: Option<Ty>,
        init: Expr,
        persist: bool,
        pos: Pos,
    },
    Derive {
        name: String,
        expr: Expr,
        pos: Pos,
    },
    /// `action` (may write state) or `fn` (pure). `types` and `muts` run parallel to `params`.
    Func {
        name: String,
        params: Vec<String>,
        types: Vec<Option<Ty>>,
        /// Parameters explicitly marked `mut`: the fn may write into them in place.
        muts: Vec<bool>,
        ret: Option<Ty>,
        body: Vec<Stmt>,
        pure: bool,
        /// Where a fn runs: 0 the compiler decides, 1 `off fn`, 2 `main fn`,
        /// 3 `server fn` (on the back end; a call from the page is sent there),
        /// 4 `server live fn` (one the page may also keep a `live` value on),
        /// 5 a model's hook (`server before T.add(m)`): the back end's, and never called by the page,
        /// 6 `server start` (run once when the back end is up), 7 `server every ms` (run on a timer),
        /// 8 `server route POST "/path"(req)` (an address of the back end's own: `routes.rs`).
        /// 9 `server call(room)`: who may be in a call's room (asked by the runtime, never called by the page).
        /// 10 `extern server fn`: a call another back end answers (`api.rs`). It has no body of its
        /// own: its body is `let at$ = <address>` and, if given, `let timeout$ = <ms>`.
        /// 13 `server on failure(f)` (hears every fault of the back end's), 14 `server stop` (run once as it stops).
        /// (11 and 12 are not used here: they are what `fns main` and `fns off` make of a plain fn where fns are placed, `emit.rs`.)
        /// 20 to 25: work done later, tests and `migrate` blocks, each named in `c3.rs`.
        thread: u8,
        /// `requires signedIn` on a `server fn`: who may call it (`peer`: other back ends only).
        /// On an `extern server fn`, "me" when it is made `as me`.
        requires: Option<String>,
        /// The milliseconds of a `server every`; the path of a `server route`.
        every: Option<Expr>,
        /// What guards a `server fn` or a route beyond one word: the `requires` test as it was
        /// written (`admin && member(channel)`), and its `limit` (`guard.rs`).
        guard: Option<Box<Guard>>,
        /// `action name newest`: a later run of it calls an earlier one off.
        newest: bool,
        pos: Pos,
    },
    /// `rule member(channel: id) = exists(Member, {channel: channel, who: me})`: a named test,
    /// in the language of a model's rules, for models' lines and `requires` alike (`guard.rs`).
    Rule {
        name: String,
        params: Vec<String>,
        types: Vec<Option<Ty>>,
        body: Expr,
        pos: Pos,
    },
    Component {
        name: String,
        params: Vec<String>,
        types: Vec<Option<Ty>>,
        body: Body,
        pos: Pos,
    },
    Shape {
        name: String,
        fields: Vec<(String, Ty)>,
        pos: Pos,
    },
    /// `resource name: T = call else fallback`: a value loaded in the
    /// background, again whenever the state its call reads changes.
    Resource {
        name: String,
        ty: Option<Ty>,
        expr: Expr,
        /// `live name = call(…)`: kept current by the back end, not asked for once.
        live: bool,
        pos: Pos,
    },
    Use(String, Pos),
    App {
        name: String,
        attrs: Vec<Attr>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct Body {
    pub items: Vec<Item>,
    pub view: Vec<Node>,
    /// `fill "name"` blocks: the slot each adds to, the component that holds what it draws, and
    /// where it is written (`build.rs`, `fill_slots`).
    pub fills: Vec<(String, String, Pos)>,
    /// Where a plain `fn` runs because its file or its package said so once (`fns main`,
    /// `fns off`; `fns = "main"` in mote.toml): its name, and 1 (a worker, if it can go)
    /// or 2 (the page). A fn written `main fn` or `off fn` is not here: its own word decides.
    pub fns: HashMap<String, u8>,
    /// Which package each source file is of, by the file's number: 0 the program's own, else
    /// one number for each package of `[packages]` (`build.rs`). A call from a package's file
    /// to a fn declared outside that package is to a fn the package cannot know (`types.rs`).
    pub packages: Vec<u32>,
    /// The name `[packages]` gives each package, by its number less one.
    pub package_names: Vec<String>,
    /// The fns some file `wants` of the program (`wants fn`): a call of one may meet `else` or
    /// `?` either way, the program's own or the default being whichever it is.
    pub wanted: Vec<String>,
    /// The fns that say `wasm fn`: each, and what it reaches, is compiled to WebAssembly (`wasm.rs`).
    pub wasm: Vec<String>,
    /// `extern script "https://…" integrity="…"`: another site's scripts, written into the head (`js.rs`).
    pub scripts: Vec<(String, Option<String>, Pos)>,
    /// `words "de"` blocks, and `words "de" from "./de.words"`: the app's own strings (`words.rs`).
    pub words: Vec<Words>,
    /// Every part of the program as written, with where it starts and ends (`Span`).
    pub tree: Vec<Span>,
}

/// One language's strings: `words "de"` and its lines (`hello = "Hallo, {name}!"`), or a file of
/// such lines (`from`, read beside the file that names it).
#[derive(Clone, Debug)]
pub struct Words {
    pub lang: String,
    pub from: Option<String>,
    pub lines: Vec<WordLine>,
    pub pos: Pos,
}

/// `cart.items = {one: "{n} item", other: "{n} items"}`: a key and its text, or its forms by the
/// plural category (`zero one two few many other`); a plain text is the one form `""`.
#[derive(Clone, Debug)]
pub struct WordLine {
    pub key: String,
    pub forms: Vec<(String, String)>,
    pub pos: Pos,
}

/// Calls `f` on `e` and on every expression inside it.
/// Whether `e` is written out whole: texts, numbers, records and lists of them, with no name
/// in it. A `derive` of one is the same on the page and on the back end.
pub fn constant(e: &Expr) -> bool {
    match e {
        Expr::Num(_) | Expr::Str(_) | Expr::Bool(_) | Expr::None => true,
        Expr::Tpl(ps) => ps.iter().all(|p| matches!(p, TplE::Text(_))),
        Expr::Array(xs) => xs.iter().all(constant),
        Expr::Object(fs) => fs.iter().all(|(k, v)| !k.is_empty() && constant(v)),
        Expr::Typed(x, _) => constant(x),
        Expr::Unary("-", x) => matches!(**x, Expr::Num(_)),
        Expr::Call(f, args)
            if matches!(&**f, Expr::Id(n, _) if n == "data$bytes") && matches!(args.as_slice(), [Expr::Str(_)]) =>
        {
            true
        }
        _ => false,
    }
}

pub fn walk(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match e {
        Expr::Tpl(ps) => ps.iter().for_each(|p| {
            if let TplE::Code(c) = p {
                walk(c, f)
            }
        }),
        Expr::Member(a, _, _)
        | Expr::Unary(_, a)
        | Expr::Spread(a)
        | Expr::Lambda(_, _, _, a)
        | Expr::Try(a)
        | Expr::Typed(a, _) => walk(a, f),
        Expr::Index(a, b) | Expr::Bin(_, a, b) | Expr::Else(a, b) => {
            walk(a, f);
            walk(b, f)
        }
        Expr::Call(c, args) => {
            walk(c, f);
            args.iter().for_each(|a| walk(a, f))
        }
        Expr::Cond(a, b, c) => {
            walk(a, f);
            walk(b, f);
            walk(c, f)
        }
        Expr::Array(xs) => xs.iter().for_each(|x| walk(x, f)),
        Expr::Object(fs) => fs.iter().for_each(|(_, x)| walk(x, f)),
        Expr::Block(ss) => walk_stmts(ss, f),
        _ => {}
    }
}

/// Calls `f` on every expression of a program: its declarations, its components', its markup.
pub fn walk_body(b: &Body, f: &mut dyn FnMut(&Expr)) {
    fn nodes(ns: &[Node], f: &mut dyn FnMut(&Expr)) {
        for n in ns {
            match n {
                Node::El(el) => {
                    if let Some(t) = &el.text {
                        walk(t, f);
                    }
                    for a in el.attrs.iter().chain(el.pseudo.iter().flat_map(|p| p.1.iter())) {
                        walk(&a.val, f);
                    }
                    nodes(&el.children, f);
                }
                Node::Task(ss, _) => walk_stmts(ss, f),
                Node::Timer { ms, body, .. } | Node::Watch { on: ms, body, .. } => {
                    walk(ms, f);
                    walk_stmts(body, f);
                }
                Node::Shortcut { act, .. } => walk(act, f),
                Node::Start(_) => {}
                Node::Let(_, e, _) => walk(e, f),
                Node::Route { body, .. } => nodes(body, f),
                Node::If(c, a, b, _) => {
                    walk(c, f);
                    nodes(a, f);
                    nodes(b, f);
                }
                Node::For { iter, key, virt, body, .. } => {
                    walk(iter, f);
                    if let Some(k) = key {
                        walk(k, f);
                    }
                    for e in virt.iter().flat_map(|v| v.size.iter().chain(&v.sticky)) {
                        walk(e, f);
                    }
                    nodes(body, f);
                }
            }
        }
    }
    for it in &b.items {
        match it {
            Item::State { init: e, .. } | Item::Derive { expr: e, .. } | Item::Resource { expr: e, .. } => walk(e, f),
            Item::Func { body, .. } => walk_stmts(body, f),
            Item::Component { body, .. } => walk_body(body, f),
            _ => {}
        }
    }
    nodes(&b.view, f);
}

/// Whether `b` draws an element by one of the names in `tags`, itself or in a component of its own.
pub fn draws(b: &Body, tags: &std::collections::HashSet<String>) -> bool {
    fn nodes(ns: &[Node], tags: &std::collections::HashSet<String>) -> bool {
        ns.iter().any(|n| match n {
            Node::El(el) => tags.contains(&el.tag) || nodes(&el.children, tags),
            Node::Route { body, .. } | Node::For { body, .. } => nodes(body, tags),
            Node::If(_, a, b, _) => nodes(a, tags) || nodes(b, tags),
            _ => false,
        })
    }
    nodes(&b.view, tags) || b.items.iter().any(|it| matches!(it, Item::Component { body, .. } if draws(body, tags)))
}

/// What `walk_stmts` hands its `f` before the target of an assignment into a value
/// (`a.b = …`, `a[i] = …`): an expression no program can write.
pub const INTO: &str = "\u{1}into";

/// Whether anything in `b` writes into a value where it stands: an assignment to a field or an
/// index, or a method that changes what it is called on. (A component that does none of it
/// cannot write into what it was handed.)
pub fn writes_in_place(b: &Body) -> bool {
    let mut hit = false;
    walk_body(b, &mut |e| match e {
        Expr::Raw(r) if r == INTO => hit = true,
        Expr::Call(c, _) => {
            if let Expr::Member(_, m, _) = &**c {
                hit |= crate::tables::MUTATING.contains(&m.as_str()) || m == "write";
            }
        }
        _ => {}
    });
    hit
}

pub fn walk_stmts(ss: &[Stmt], f: &mut dyn FnMut(&Expr)) {
    for s in ss {
        match s {
            Stmt::Let(_, e, _) | Stmt::Expr(e, _) => walk(e, f),
            Stmt::Assign(a, _, b, _) => {
                // (A write into a value, not of a name: `INTO` says so to who asks.)
                if matches!(a, Expr::Member(..) | Expr::Index(..)) {
                    f(&Expr::Raw(INTO.into()));
                }
                walk(a, f);
                walk(b, f)
            }
            Stmt::If(c, t, e) => {
                walk(c, f);
                walk_stmts(t, f);
                if let Some(e) = e {
                    walk_stmts(e, f)
                }
            }
            Stmt::For(_, e, b, _) | Stmt::While(e, b) => {
                walk(e, f);
                walk_stmts(b, f)
            }
            Stmt::Return(Some(e)) => walk(e, f),
            Stmt::Atomic(b, _) => walk_stmts(b, f),
            _ => {}
        }
    }
}
