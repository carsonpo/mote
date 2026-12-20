//! Tokens to syntax tree. Two grammars share the expression parser: logic
//! (statements, one per line) and markup (`tag text? name=value…`, children
//! indented).

use crate::ast::*;
use crate::diag::Diag;
use crate::lex::{lex, Part, Tok, T};

mod c3;
mod js;
mod listen;
mod words;

pub struct Parser {
    t: Vec<Tok>,
    i: usize,
    /// Every part read so far, with where it starts and ends (`ast::Span`).
    pub tree: Vec<Span>,
    /// Depth of `{…}` handler blocks, where `;` or `}` ends a statement.
    inl: u32,
    /// Inside the one-line form `if c stmt else stmt`, where an `else` belongs
    /// to the `if` and not to the expression before it.
    no_else: u32,
    /// An `off` or `main` just read, for the `fn` that follows it.
    thread: u8,
    /// Where this file's plain fns run unless one says: 0 as the compiler finds, 1 `fns off`,
    /// 2 `fns main` (the file's own line, or its package's or project's in mote.toml).
    pub fns: u8,
    /// How deep in components the parser is, and whether a fn has been read at the top:
    /// `fns …` is a line of the file itself, before its first fn.
    depth: u32,
    fn_seen: bool,
    /// Inside a model's rule, where `in` is an operator (`state in ["open", "held"]`).
    rules: u32,
    /// Inside a `test` block, where `expect`, `as`, `clock`, `run jobs`, `given` and `trusted` begin a line (`parse/c3.rs`).
    testing: u32,
    pub errs: Vec<Diag>,
}

const BIN: &[(&str, u8)] = &[
    ("??", 1),
    ("||", 2),
    ("&&", 3),
    ("==", 4),
    ("!=", 4),
    ("<", 5),
    ("<=", 5),
    (">", 5),
    (">=", 5),
    // The bit operators bind tighter than a comparison (`x & 1 == 0` is `(x & 1) == 0`, as one
    // reads it, and not JavaScript's `x & (1 == 0)`), and looser than arithmetic.
    ("|", 6),
    ("^", 7),
    ("&", 8),
    ("<<", 9),
    (">>", 9),
    (">>>", 9),
    ("+", 10),
    ("-", 10),
    ("*", 11),
    ("/", 11),
    ("%", 11),
];
const ASSIGN: &[&str] = &["=", "+=", "-=", "*=", "/="];

/// A check's `a in [x, y]` as the call it stands for: `[x, y].includes(a)`.
fn in_as_includes(e: Expr) -> Expr {
    let f = |e: Box<Expr>| Box::new(in_as_includes(*e));
    match e {
        Expr::Bin("in", a, b) => {
            Expr::Call(Box::new(Expr::Member(f(b), "includes".into(), false)), vec![in_as_includes(*a)])
        }
        Expr::Bin(op, a, b) => Expr::Bin(op, f(a), f(b)),
        Expr::Unary(op, a) => Expr::Unary(op, f(a)),
        Expr::Cond(c, a, b) => Expr::Cond(f(c), f(a), f(b)),
        e => e,
    }
}
pub const FILE_LINES: u32 = 1_000_000;
/// Words that start a line of styles for one condition: a state of the
/// element, a width of the window, or a colour scheme.
pub const PSEUDO: &[&str] = &[
    "hover", "active", "focus", "disabled", "checked", "phone", "tablet", "desktop", "dark", "light", "over",
    "dragging", "print", "still",
];
/// Tags with no text content: a lone word after them is a boolean attribute.
const NO_TEXT: &[&str] = &["input", "textarea", "select", "hr", "br", "video", "audio", "dialog", "details", "form"];

/// The fix of `H246`, said of a name refused here and of the host's names that run text as code
/// (`eval`, `Function`, …: emit.rs `ident`): what the honest need is written as, and the last resort.
pub const SEALED_FIX: &str = "write what it is for in Mote's own words: a copy of a record is `{...x}`, its keys `Object.keys(x)`; for what the browser has and Mote does not, as a last resort, a file of your own: `extern js \"./glue.js\"` and the fns it exports (docs/js.md)";
/// Names refused as a field or a key written out: see `Parser::reflective`.
pub const REFLECTIVE: &[&str] = &[
    "constructor",
    "prototype",
    "__proto__",
    "getPrototypeOf",
    "setPrototypeOf",
    "getOwnPropertyDescriptor",
    "getOwnPropertyDescriptors",
    "defineProperty",
    "defineProperties",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

impl Parser {
    pub fn new(src: &str) -> Parser {
        Parser::in_file(src, 0)
    }

    /// Positions in the `file`th source carry `file * FILE_LINES` in their
    /// line, so one tree can hold several files and a diagnostic can name its own.
    pub fn in_file(src: &str, file: u32) -> Parser {
        let mut errs = Vec::new();
        let t = lex(src, file * FILE_LINES + 1, 1, false, &mut errs);
        Parser {
            t,
            i: 0,
            tree: Vec::new(),
            inl: 0,
            no_else: 0,
            thread: 0,
            fns: 0,
            depth: 0,
            fn_seen: false,
            rules: 0,
            testing: 0,
            errs,
        }
    }

    fn at(&self, k: usize) -> &Tok {
        &self.t[(self.i + k).min(self.t.len() - 1)]
    }
    fn peek(&self) -> &T {
        &self.at(0).t
    }
    /// Notes a part that began at token `from` and ends with the token before this one.
    fn note(&mut self, kind: &'static str, name: &str, from: usize) {
        let mut last = self.i.min(self.t.len());
        while last > from && matches!(self.t[last - 1].t, T::Nl | T::Indent | T::Dedent | T::Eof) {
            last -= 1;
        }
        if last <= from {
            return;
        }
        let (a, z) = (&self.t[from], &self.t[last - 1]);
        let span = Span { kind, name: name.to_string(), start: (a.line, a.col), end: z.end };
        // (The same part read through two fns of the parser is one part.)
        if self.tree.last() != Some(&span) {
            self.tree.push(span);
        }
    }

    fn note_expr(&mut self, e: &Expr, from: usize) {
        let (kind, name): (&'static str, &str) = match e {
            Expr::Num(n) => ("number", n),
            Expr::Str(_) => ("text", ""),
            Expr::Tpl(_) => ("template", ""),
            Expr::Color(c) => ("colour", c),
            Expr::Dim(d) => ("length", d),
            Expr::Bare(w) => ("word", w),
            Expr::Bool(_) => ("bool", ""),
            Expr::None => ("none", ""),
            Expr::Id(n, _) => ("name", n),
            Expr::Member(_, n, _) => ("member", n),
            Expr::Index(..) => ("index", ""),
            Expr::Call(c, _) => ("call", if let Expr::Id(n, _) = &**c { n } else { "" }),
            Expr::Lambda(..) => ("fn", ""),
            Expr::Unary(op, _) => ("unary", op),
            Expr::Bin(op, ..) => ("binary", op),
            Expr::Cond(..) => ("choice", ""),
            Expr::Array(_) => ("list", ""),
            Expr::Object(_) => ("record", ""),
            Expr::Spread(_) => ("spread", ""),
            Expr::Else(..) => ("else", ""),
            Expr::Typed(..) => ("typed", ""),
            Expr::Try(_) => ("try", ""),
            Expr::Block(_) => ("block", ""),
            Expr::Raw(_) => return,
        };
        self.note(kind, name, from);
    }

    /// The declarations one turn of `body` made (most turns make one).
    fn note_items(&mut self, items: &[Item], from: usize) {
        for it in items {
            let (kind, name): (&'static str, &str) = match it {
                Item::Model(m) => ("model", &m.name),
                Item::Stream(m, d) => (if d.fact { "fact" } else { "log" }, &m.name),
                Item::Dropped(n, _) => ("dropped", n),
                Item::Readonly(..) => ("readonly", ""),
                Item::State { name, .. } => ("state", name),
                Item::Derive { name, .. } => ("derive", name),
                Item::Func { name, pure, .. } => (if *pure { "fn" } else { "action" }, name),
                Item::Rule { name, .. } => ("rule", name),
                Item::Component { name, .. } => ("component", name),
                Item::Shape { name, .. } => ("shape", name),
                Item::Resource { name, live, .. } => (if *live { "live" } else { "resource" }, name),
                Item::Use(path, _) => ("use", path),
                Item::App { name, .. } => ("app", name),
            };
            self.note(kind, name, from);
        }
    }

    fn pos(&self) -> Pos {
        (self.at(0).line, self.at(0).col)
    }
    fn bump(&mut self) -> Tok {
        let t = self.at(0).clone();
        if self.i < self.t.len() - 1 {
            self.i += 1;
        }
        t
    }
    fn is_p(&self, p: &str) -> bool {
        matches!(self.peek(), T::P(q) if *q == p)
    }
    fn eat_p(&mut self, p: &str) -> bool {
        let y = self.is_p(p);
        if y {
            self.bump();
        }
        y
    }
    fn expect_p(&mut self, p: &str) {
        if !self.eat_p(p) {
            self.err("H010", &format!("expected `{p}`"));
        }
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), T::Id(q) if q == k)
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        let y = self.is_kw(k);
        if y {
            self.bump();
        }
        y
    }
    fn err(&mut self, id: &'static str, msg: &str) {
        let p = self.pos();
        self.errs.push(Diag::new(p, id, msg));
    }
    /// What reaches past the language to the host's own machinery: a value's
    /// constructor (and from any constructor, `Function`, which runs text as code),
    /// its prototype, and the fns that read or change those. Refused wherever it is
    /// written, as a field (`x.constructor`) or as a key written out (`x["constructor"]`).
    fn reflective(&mut self, at: (u32, u32), name: &str) {
        if REFLECTIVE.contains(&name) {
            let msg = format!("`{name}` is not a field a program may name: it reaches the host's own machinery, where any text can be run as code, past every check");
            self.errs.push(Diag::new(at, "H246", &msg).fix(SEALED_FIX));
        }
    }
    fn ident(&mut self, what: &str) -> String {
        if let T::Id(s) = self.peek().clone() {
            self.bump();
            s
        } else {
            self.err("H011", &format!("expected {what}"));
            String::new()
        }
    }
    fn at_end(&self) -> bool {
        matches!(self.peek(), T::Nl | T::Eof | T::Dedent)
            || (self.inl > 0
                && (self.is_p(";") || self.is_p("}") || (self.i > 0 && self.at(0).line > self.t[self.i - 1].line)))
    }
    /// Skips the rest of the line and any block indented under it.
    fn sync(&mut self) {
        while !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
            self.bump();
        }
        if matches!(self.peek(), T::Nl) {
            self.bump();
        }
        if matches!(self.peek(), T::Indent) {
            let mut d = 0;
            loop {
                match self.peek() {
                    T::Indent => d += 1,
                    T::Dedent => d -= 1,
                    T::Eof => break,
                    _ => {}
                }
                self.bump();
                if d == 0 {
                    break;
                }
            }
        }
    }
    fn end_line(&mut self) {
        match self.peek() {
            T::Nl => {
                self.bump();
            }
            T::Eof | T::Dedent => {}
            // `if c stmt else stmt` on one line: the `else` ends the first statement.
            T::Id(k) if k == "else" && self.no_else > 0 => {}
            _ => {
                self.err("H012", "expected the end of the line");
                self.sync();
            }
        }
    }
    fn end_stmt(&mut self) {
        if self.inl > 0 {
            let nl = self.i > 0 && self.at(0).line > self.t[self.i - 1].line;
            if !self.eat_p(";") && !self.is_p("}") && !nl {
                self.err("H012", "expected `;` or `}`");
                while !self.is_p("}") && !matches!(self.peek(), T::Eof) {
                    self.bump();
                }
            }
        } else {
            self.end_line();
        }
    }

    // ---- items ----

    pub fn body(&mut self) -> Body {
        let mut b = Body::default();
        // (What each turn of the loop declared is noted as the next begins, and after the last.)
        let mut turn: Option<(usize, usize)> = None;
        while !matches!(self.peek(), T::Dedent | T::Eof) {
            if let Some((from, had)) = turn.replace((self.i, b.items.len())) {
                self.note_items(&b.items[had.min(b.items.len())..], from);
            }
            let start = self.i;
            let pos = self.pos();
            let named = matches!(self.at(1).t, T::Id(_));
            let kw = match self.peek() {
                T::Id(k) => k.clone(),
                _ => String::new(),
            };
            // (`job fn`, `server at`, `server on jobFailed`, `migrate`, `test`: parse/c3.rs.)
            if self.depth == 0 && self.c3_item(&mut b, &kw, pos) {
                continue;
            }
            // (`server listen smtp(c) port=2525`: parse/listen.rs.)
            if self.depth == 0 && self.listen_item(&mut b, &kw, pos) {
                continue;
            }
            match kw.as_str() {
                "state" if named => {
                    self.bump();
                    let name = self.ident("a name");
                    let ty = if self.eat_p(":") { Some(self.ty()) } else { None };
                    self.expect_p("=");
                    let init = self.expr();
                    let persist = self.eat_kw("persist");
                    self.end_line();
                    b.items.push(Item::State { name, ty, init, persist, pos });
                }
                // What a peer in a call sent (`call.send`): `on rtc.message(m: {room: string, from: string, data: json})`.
                // (And a notification that was pressed: `on notify.opened(n: {title: string, url: string, data: json})`.)
                // (And Answer pressed on a ring's notification: `on rtc.answer(r: {id: string, room: string, from: string, name: string})`.)
                "on" if (matches!(&self.at(1).t, T::Id(k) if k == "rtc")
                    && matches!(&self.at(3).t, T::Id(k) if k == "message" || k == "answer")
                    || matches!(&self.at(1).t, T::Id(k) if k == "notify")
                        && matches!(&self.at(3).t, T::Id(k) if k == "opened")
                    || matches!(&self.at(1).t, T::Id(k) if k == "app")
                        && matches!(&self.at(3).t, T::Id(k) if k == "update" || k == "handed")
                    || matches!(&self.at(1).t, T::Id(k) if k == "push")
                        && matches!(&self.at(3).t, T::Id(k) if k == "received"))
                    && matches!(self.at(2).t, T::P("."))
                    && matches!(self.at(4).t, T::P("(")) =>
                {
                    // (And a newer build that waits, where the app says `update=ask`: `on app.update(u: {build: string, forced: bool})`.)
                    // (What was handed to the app from outside, a share, a link or a file:
                    // `on app.handed(h: {how: string, …})`. And a push, in the service worker:
                    // `on push.received(p: {…})`, sw.rs.)
                    let what = match (&self.at(1).t, &self.at(3).t) {
                        (T::Id(k), T::Id(e)) if k == "rtc" && e == "answer" => "rtc$answer",
                        (T::Id(k), _) if k == "rtc" => "rtc$message",
                        (T::Id(k), T::Id(e)) if k == "app" && e == "handed" => "app$handed",
                        (T::Id(k), _) if k == "app" => "app$update",
                        (T::Id(k), _) if k == "push" => "push$received",
                        _ => "notify$opened",
                    };
                    for _ in 0..4 {
                        self.bump();
                    }
                    let (params, types) = self.typed_params();
                    let body = self.block();
                    b.items.push(Item::Func {
                        name: format!("on${what}${}_{}", pos.0, pos.1),
                        params,
                        types,
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: false,
                        thread: 0,
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                // An event from the back end: `on shipped(o: Order)` and what to do then.
                "on" if named && matches!(self.at(2).t, T::P("(")) => {
                    self.bump();
                    let mut name = format!("on${}", self.ident("the event's name"));
                    let (params, mut types) = self.typed_params();
                    // (`on failure(f)`: the page's last resort. What it is handed is a `Failure`, written or not.
                    // There may be several: each is named by where it is.)
                    if name == "on$failure" {
                        name = format!("on$failure${}_{}", pos.0, pos.1);
                        types = types.into_iter().map(|t| t.or(Some(Ty::Name("Failure".into(), pos)))).collect();
                    }
                    let body = self.block();
                    b.items.push(Item::Func {
                        name,
                        params,
                        types,
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: false,
                        thread: 0,
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                "resource" | "live" if named => {
                    self.bump();
                    let name = self.ident("a name");
                    let ty = if self.eat_p(":") { Some(self.ty()) } else { None };
                    self.expect_p("=");
                    let expr = self.expr();
                    self.end_line();
                    b.items.push(Item::Resource { name, ty, expr, live: kw == "live", pos });
                }
                // `grammar Calc from "./calc.grammar"`: a grammar of the program's own, read and
                // checked as the program is built (`build.rs`); `Calc` is what `syntax.parse` takes.
                "grammar"
                    if named
                        && matches!(&self.at(2).t, T::Id(k) if k == "from")
                        && matches!(self.at(3).t, T::Str(_)) =>
                {
                    self.bump();
                    let name = self.ident("a name");
                    self.bump();
                    let from = match self.bump().t {
                        T::Str(s) => s,
                        _ => String::new(),
                    };
                    self.end_line();
                    let read = Expr::Call(Box::new(Expr::Id("grammar$from".into(), pos)), vec![Expr::Str(from)]);
                    b.items.push(Item::Derive { name, expr: read, pos });
                }
                // `data prices from "./prices.json"`, `data styles: Style[] from "./styles.json"`: a
                // JSON file beside the program, read as the program is built (`build.rs`); the name
                // is what the file holds, written out, for the page and the back end alike.
                "data"
                    if named
                        && (matches!(&self.at(2).t, T::Id(k) if k == "from") && matches!(self.at(3).t, T::Str(_))
                            || matches!(self.at(2).t, T::P(":"))) =>
                {
                    self.bump();
                    let name = self.ident("a name");
                    let ty = if self.eat_p(":") { Some(self.ty()) } else { None };
                    let from = if self.eat_kw("from") {
                        match self.bump().t {
                            T::Str(s) => s,
                            _ => String::new(),
                        }
                    } else {
                        String::new()
                    };
                    if from.is_empty() {
                        self.errs.push(Diag::new(pos, "H333", "`data` names a JSON file beside the program").fix("data prices from \"./prices.json\", or with its type: data styles: Style[] from \"./styles.json\""));
                    }
                    self.end_line();
                    let read = Expr::Call(Box::new(Expr::Id("data$from".into(), pos)), vec![Expr::Str(from)]);
                    let expr = match ty {
                        Some(t) => Expr::Typed(Box::new(read), t),
                        None => read,
                    };
                    b.items.push(Item::Derive { name, expr, pos });
                }
                // `api Pets from "./pets.json" only ["listPets", "getPet"]` + lines of `base`, `auth`,
                // `header`: a service described by an OpenAPI file, made into shapes and fns as the
                // program is built (`build.rs`, `openapi.rs`). Its lines are read there, by their numbers.
                "api"
                    if named
                        && matches!(&self.at(2).t, T::Id(k) if k == "from")
                        && matches!(self.at(3).t, T::Str(_)) =>
                {
                    self.bump();
                    let name = self.ident("a name");
                    self.bump();
                    let from = match self.bump().t {
                        T::Str(s) => s,
                        _ => String::new(),
                    };
                    let only = if self.eat_kw("only") { self.expr() } else { Expr::None };
                    self.end_line();
                    let mut lines = Vec::new();
                    if matches!(self.peek(), T::Indent) {
                        self.bump();
                        let mut depth = 1;
                        loop {
                            match self.peek() {
                                T::Indent => depth += 1,
                                T::Dedent => {
                                    depth -= 1;
                                    if depth == 0 {
                                        self.bump();
                                        break;
                                    }
                                }
                                T::Eof => break,
                                T::Nl => {}
                                _ => {
                                    let line = self.at(0).line;
                                    if lines.last() != Some(&line) {
                                        lines.push(line);
                                    }
                                }
                            }
                            self.bump();
                        }
                    }
                    let lines = lines.into_iter().map(|l| Expr::Num(l.to_string())).collect();
                    let read = Expr::Call(
                        Box::new(Expr::Id("api$from".into(), pos)),
                        vec![Expr::Str(from), only, Expr::Array(lines)],
                    );
                    b.items.push(Item::Derive { name, expr: read, pos });
                }
                "derive" if named => {
                    self.bump();
                    let name = self.ident("a name");
                    // `derive first: string? = xs.at(0)`: the type it is, as a `let` says one.
                    let ty = if self.eat_p(":") { Some(self.ty()) } else { None };
                    self.expect_p("=");
                    let expr = self.expr();
                    self.end_line();
                    let expr = match ty {
                        Some(t) => Expr::Typed(Box::new(expr), t),
                        None => expr,
                    };
                    b.items.push(Item::Derive { name, expr, pos });
                }
                // (The word comes after the name.)
                "newest" if matches!(&self.at(1).t, T::Id(k) if matches!(k.as_str(), "action" | "task" | "fn" | "off" | "main" | "server" | "resource" | "live" | "watch" | "on" | "derive" | "state")) =>
                {
                    let what = match &self.at(1).t {
                        T::Id(k) => k.clone(),
                        _ => String::new(),
                    };
                    let name = match &self.at(2).t {
                        T::Id(k) => k.clone(),
                        _ => "load".to_string(),
                    };
                    let (msg, fix) = match what.as_str() {
                        "action" | "task" => {
                            (format!("`newest` comes after the name of the {what}"), format!("`{what} {name} newest`"))
                        }
                        "resource" | "live" => (
                            format!("`newest` is said of an action; a `{what}` value is always its newest answer"),
                            "drop the word".to_string(),
                        ),
                        "watch" | "on" => (
                            format!("`newest` is said of an action, and a `{what}` is none"),
                            "do what waits in an action, and call it there: `action preview newest`".to_string(),
                        ),
                        _ => (
                            format!("`newest` is said of an action, and this is a `{what}`"),
                            "say it on the action that waits for it: `action preview newest`".to_string(),
                        ),
                    };
                    self.errs.push(Diag::new(pos, "H191", &msg).fix(&fix));
                    self.bump();
                }
                // A named task is an action that also runs when the page opens.
                "task"
                    if named
                        && (matches!(self.at(2).t, T::Nl)
                            || matches!(&self.at(2).t, T::Id(k) if k == "newest") && matches!(self.at(3).t, T::Nl)) =>
                {
                    self.bump();
                    let name = self.ident("a name");
                    let newest = self.eat_kw("newest");
                    let body = self.block();
                    b.view.push(Node::Start(name.clone()));
                    b.items.push(Item::Func {
                        name,
                        params: Vec::new(),
                        types: Vec::new(),
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: false,
                        thread: 0,
                        requires: None,
                        guard: None,
                        every: None,
                        newest,
                        pos,
                    });
                }
                // `log Events`: the event log; `fact Event`: an analytics table (stream.rs).
                "log" | "fact"
                    if self.depth == 0
                        && matches!(&self.at(1).t, T::Id(n) if n.starts_with(char::is_uppercase))
                        && matches!(self.at(2).t, T::Nl | T::Eof | T::Indent) =>
                {
                    self.bump();
                    let mut st = StreamDecl { fact: kw == "fact", ..Default::default() };
                    let m = self.model_in(false, pos, Some(&mut st));
                    b.items.push(Item::Stream(m, st));
                }
                // `model Name`: kept on the back end; `local model Name`: kept in this browser.
                "model" if named => {
                    self.bump();
                    let m = self.model(false, pos);
                    b.items.push(Item::Model(m));
                }
                "local" | "synced"
                    if matches!(&self.at(1).t, T::Id(k) if k == "model") && matches!(self.at(2).t, T::Id(_)) =>
                {
                    if kw == "synced" {
                        let d = Diag::new(pos, "H110", "`synced model` is reserved, and not there yet");
                        self.errs.push(d.fix("`model` (kept on the back end) or `local model` (kept in this browser)"));
                    }
                    self.bump();
                    self.bump();
                    let m = self.model(true, pos);
                    b.items.push(Item::Model(m));
                }
                // `dropped Name`: a removed model's data may go.
                "dropped" if named && matches!(self.at(2).t, T::Nl | T::Eof) => {
                    self.bump();
                    let name = self.ident("a model's name");
                    self.end_line();
                    b.items.push(Item::Dropped(name, pos));
                }
                // `readonly Order, Customer`: models this program only reads.
                "readonly" if named && matches!(self.at(2).t, T::Nl | T::Eof | T::P(",")) => {
                    self.bump();
                    let names = self.names("a model's name");
                    self.end_line();
                    b.items.push(Item::Readonly(names, pos));
                }
                // A hook: `server before Message.add(m)`, `server after Message.change(was, now)`.
                "server"
                    if matches!(&self.at(1).t, T::Id(k) if k == "before" || k == "after")
                        && matches!(self.at(2).t, T::Id(_))
                        && matches!(self.at(3).t, T::P(".")) =>
                {
                    self.bump();
                    let when = self.ident("before or after");
                    let model = self.ident("a model's name");
                    self.bump();
                    let op = self.ident("add, change or remove");
                    let (mut params, _) = self.typed_params();
                    let body = self.block();
                    let mut types: Vec<Option<Ty>> =
                        params.iter().map(|_| Some(Ty::Name(model.clone(), pos))).collect();
                    // `caller`: who asked for the write (`caller.page`), given to every hook after its rows.
                    if !params.iter().any(|p| p == "caller") {
                        params.push("caller".into());
                        types.push(Some(Ty::Record(vec![("page".into(), Ty::Name("bool".into(), pos))])));
                    }
                    b.items.push(Item::Func {
                        name: format!("hook${when}${model}${op}${}_{}", pos.0, pos.1),
                        params,
                        types,
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: true,
                        thread: 5,
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                // An address of the back end's own: `server route POST "/hooks/:token"(req)`.
                "server"
                    if matches!(&self.at(1).t, T::Id(k) if k == "route")
                        && matches!(self.at(2).t, T::Id(_))
                        && matches!(self.at(3).t, T::Str(_)) =>
                {
                    self.bump();
                    self.bump();
                    let method = self.ident("a method: GET, POST, …");
                    let path = match self.bump().t {
                        T::Str(s) => s,
                        _ => String::new(),
                    };
                    let (params, _) = self.typed_params();
                    let (requires, mut guard) = self.guard();
                    // `cors=…`: the other origins whose pages may ask this route (`routes.rs`).
                    if matches!(&self.at(0).t, T::Id(k) if k == "cors") && matches!(self.at(1).t, T::P("=")) {
                        let at = self.pos();
                        self.bump();
                        self.bump();
                        let said = self.bin(1);
                        guard.get_or_insert_with(Default::default).cors = Some((said, at));
                    }
                    // (`body=` may come after `cors=` too.)
                    if matches!(&self.at(0).t, T::Id(k) if k == "body") && matches!(self.at(1).t, T::P("=")) {
                        let g = guard.get_or_insert_with(Default::default);
                        if g.body.is_none() {
                            self.body_cap(g);
                        }
                    }
                    let body = self.block();
                    let types = params.iter().map(|_| Some(Ty::Name("request".into(), pos))).collect();
                    b.items.push(Item::Func {
                        name: format!("route${method}${}_{}", pos.0, pos.1),
                        params,
                        types,
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: true,
                        thread: 8,
                        requires,
                        guard,
                        every: Some(Expr::Str(path)),
                        newest: false,
                        pos,
                    });
                }
                // Who may be in a call: `server call(room: string): bool`, asked before anyone joins a room.
                "server" if matches!(&self.at(1).t, T::Id(k) if k == "call") && matches!(self.at(2).t, T::P("(")) => {
                    self.bump();
                    self.bump();
                    let (params, types) = self.typed_params();
                    let ret = if self.eat_p(":") { Some(self.ty()) } else { None };
                    let body = if self.eat_p("=") {
                        let e = self.expr();
                        self.end_line();
                        vec![Stmt::Return(Some(e))]
                    } else {
                        self.block()
                    };
                    b.items.push(Item::Func {
                        name: "call$guard".into(),
                        params,
                        types,
                        muts: Vec::new(),
                        ret,
                        body,
                        pure: true,
                        thread: 9,
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                // `server on Events(batch) as warehouse`: a consumer of a `log` (stream.rs), thread 27.
                "server"
                    if matches!(&self.at(1).t, T::Id(k) if k == "on")
                        && matches!(&self.at(2).t, T::Id(k) if k.starts_with(char::is_uppercase))
                        && matches!(self.at(3).t, T::P("(")) =>
                {
                    self.bump();
                    self.bump();
                    let log = self.ident("a log's name");
                    let (params, types) = self.typed_params();
                    let handed = Ty::Array(Box::new(Ty::Name(log.clone(), pos)));
                    let types = types.into_iter().map(|t| t.or(Some(handed.clone()))).collect();
                    let consumer = if self.eat_kw("as") { self.ident("the consumer's name") } else { "main".into() };
                    let body = self.block();
                    b.items.push(Item::Func {
                        name: format!("onlog${log}${consumer}${}_{}", pos.0, pos.1),
                        params,
                        types,
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: true,
                        thread: crate::stream::ON_LOG,
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                // `server on failure(f)`: hears every fault the back end had (thread 13).
                // `server stop`: run once, when the back end is asked to stop (thread 14).
                "server"
                    if (matches!(&self.at(1).t, T::Id(k) if k == "on")
                        && matches!(&self.at(2).t, T::Id(k) if k == "failure" || k == "usage")
                        && matches!(self.at(3).t, T::P("(")))
                        || (matches!(&self.at(1).t, T::Id(k) if k == "stop") && matches!(self.at(2).t, T::Nl)) =>
                {
                    self.bump();
                    let hears = self.ident("on or stop") == "on";
                    // `server on usage(batch)`: handed what people did, a few seconds' worth at a time (usage.rs).
                    let usage = hears && matches!(&self.peek(), T::Id(k) if k == "usage");
                    // (What it is handed needs no type written: a fault, `Fault`; or a list of `UsageEvent`.)
                    let (params, types) = if hears {
                        self.bump();
                        let (ps, ts) = self.typed_params();
                        let handed = if usage {
                            Ty::Array(Box::new(Ty::Name("UsageEvent".into(), pos)))
                        } else {
                            Ty::Name("Fault".into(), pos)
                        };
                        (ps, ts.into_iter().map(|t| t.or(Some(handed.clone()))).collect())
                    } else {
                        (Vec::new(), Vec::new())
                    };
                    let body = self.block();
                    let (word, thread) = match (usage, hears) {
                        (true, _) => ("onusage", crate::usage::ON_USAGE),
                        (_, true) => ("onfail", 13),
                        _ => ("stop", 14),
                    };
                    b.items.push(Item::Func {
                        name: format!("{word}${}_{}", pos.0, pos.1),
                        params,
                        types,
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: true,
                        thread,
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                // Work of the back end's own: `server start` runs once it is up, `server every 60000` on a timer.
                "server"
                    if (matches!(&self.at(1).t, T::Id(k) if k == "start") && matches!(self.at(2).t, T::Nl))
                        || (matches!(&self.at(1).t, T::Id(k) if k == "every")
                            && !matches!(self.at(2).t, T::Nl | T::P("=") | T::P("("))) =>
                {
                    self.bump();
                    let word = self.ident("start or every");
                    let every = if word == "every" { Some(self.expr()) } else { None };
                    // `server every 60000 once`: of the back ends that share the models' database, one runs it.
                    let once = every.is_some() && matches!(&self.peek(), T::Id(k) if k == "once");
                    if once {
                        self.bump();
                    }
                    let body = self.block();
                    b.items.push(Item::Func {
                        name: format!("{word}${}_{}{}", pos.0, pos.1, if once { "$once" } else { "" }),
                        params: Vec::new(),
                        types: Vec::new(),
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: true,
                        thread: if word == "start" { 6 } else { 7 },
                        requires: None,
                        guard: None,
                        every,
                        newest: false,
                        pos,
                    });
                }
                "server"
                    if matches!(&self.at(1).t, T::Id(k) if k == "off")
                        && matches!(&self.at(2).t, T::Id(k) if k == "fn") =>
                {
                    self.bump();
                    self.bump();
                    self.thread = SERVER_OFF;
                }
                "server"
                    if matches!(&self.at(1).t, T::Id(k) if k == "live")
                        && matches!(&self.at(2).t, T::Id(k) if k == "fn") =>
                {
                    // `server live fn`: a `server fn` whose answer the back end can keep current.
                    self.bump();
                    self.bump();
                    self.thread = 4;
                }
                // Local desktop native host lifecycle: `native start` / `native stop`.
                "native"
                    if matches!(&self.at(1).t, T::Id(k) if k == "start" || k == "stop")
                        && matches!(self.at(2).t, T::Nl) =>
                {
                    self.bump();
                    let word = self.ident("start or stop");
                    let body = self.block();
                    b.items.push(Item::Func {
                        name: format!("native_{word}${}_{}", pos.0, pos.1),
                        params: Vec::new(),
                        types: Vec::new(),
                        muts: Vec::new(),
                        ret: None,
                        body,
                        pure: true,
                        thread: if word == "start" { crate::ast::NATIVE_START } else { crate::ast::NATIVE_STOP },
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                "native"
                    if matches!(&self.at(1).t, T::Id(k) if k == "off")
                        && matches!(&self.at(2).t, T::Id(k) if k == "fn") =>
                {
                    self.bump();
                    self.bump();
                    self.thread = crate::ast::NATIVE_OFF;
                }
                "native"
                    if matches!(&self.at(1).t, T::Id(k) if k == "live")
                        && matches!(&self.at(2).t, T::Id(k) if k == "fn") =>
                {
                    self.bump();
                    self.bump();
                    self.thread = crate::ast::NATIVE_LIVE;
                }
                // `fns main` (or `off`, `auto`): where the plain fns below it in this file run.
                "fns" if self.depth == 0 && matches!(self.at(1).t, T::Id(_) | T::Nl | T::Eof) => {
                    self.bump();
                    let word = match self.peek().clone() {
                        T::Id(w) => {
                            self.bump();
                            w
                        }
                        _ => String::new(),
                    };
                    match word.as_str() {
                        "auto" | "off" | "main" if self.fn_seen => {
                            let d = Diag::new(pos, "H102", &format!("`fns {word}` comes before the file's first fn"));
                            self.errs.push(d.fix("move the line to the top of the file; one fn that differs says so itself: `main fn`, `off fn`"));
                        }
                        "auto" => self.fns = 0,
                        "off" => self.fns = 1,
                        "main" => self.fns = 2,
                        w => {
                            let msg = match w {
                                "" => "`fns` needs a word: where this file's fns run".to_string(),
                                w => format!("`fns {w}`: `{w}` is not a place fns run"),
                            };
                            self.errs.push(Diag::new(pos, "H102", &msg).fix(
                                "`fns main` (on the page), `fns off` (in a worker, each that can go) or `fns auto` (as the compiler finds)",
                            ));
                        }
                    }
                    self.end_line();
                }
                // The app's own strings in a language (`words "de"`, and under it `key = "text {name}"`):
                // words.rs.
                "words" if matches!(&self.at(1).t, T::Str(_)) => {
                    self.words(&mut b, pos);
                }
                // JavaScript of the program's own (`extern js "./glue.js"`, and under it the fns the file
                // exports, typed), and a script of another site's (`extern script "https://…"`): js.rs.
                "extern" if matches!(&self.at(1).t, T::Id(k) if k == "js" || k == "script") => {
                    self.extern_js(&mut b, pos);
                }
                // A call another back end answers: `extern server fn price(job: Job): Quote at env("PRICING_URL")`.
                // No body. Where it is (`at`), how long it may take (`timeout=`) and whether it is made as
                // who is signed in (`as me`) are kept as its body's two `let`s and its `requires`.
                "extern"
                    if matches!(&self.at(1).t, T::Id(k) if k == "server")
                        && matches!(&self.at(2).t, T::Id(k) if k == "fn")
                        && matches!(self.at(3).t, T::Id(_)) =>
                {
                    for _ in 0..3 {
                        self.bump();
                    }
                    let name = self.ident("a name");
                    let (params, types) = self.typed_params();
                    let ret = if self.eat_p(":") { Some(self.ty()) } else { None };
                    let named = |n: &str| Ty::Name(n.into(), pos);
                    let mut body = Vec::new();
                    if self.eat_kw("at") {
                        let at = self.expr();
                        body.push(Stmt::Let("at$".into(), Expr::Typed(Box::new(at), named("string")), pos));
                    } else {
                        let d = Diag::new(pos, "H121", &format!("`extern server fn {name}` does not say where it is"));
                        self.errs.push(d.fix(&format!(
                            "end the line with the other back end's address: `extern server fn {name}(…): … at env(\"OTHER_URL\")`"
                        )));
                    }
                    let mut me = None;
                    loop {
                        if self.is_kw("timeout") && matches!(self.at(1).t, T::P("=")) {
                            self.bump();
                            self.bump();
                            let ms = self.expr();
                            body.push(Stmt::Let("timeout$".into(), Expr::Typed(Box::new(ms), named("number")), pos));
                        } else if self.is_kw("as") && matches!(&self.at(1).t, T::Id(k) if k == "me") {
                            self.bump();
                            self.bump();
                            me = Some("me".to_string());
                        } else {
                            break;
                        }
                    }
                    let no_body = "an `extern server fn` has no body: another back end answers it";
                    if !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                        let d = Diag::new(self.pos(), "H121", no_body);
                        self.errs.push(d.fix(
                            "after `at <address>` come only `timeout=<ms>` and `as me`; what it does is written in the other program",
                        ));
                        while !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                            self.bump();
                        }
                    }
                    self.end_line();
                    if matches!(self.peek(), T::Indent) {
                        let d = Diag::new(self.pos(), "H121", no_body);
                        self.errs.push(d.fix("take the lines under it away, or drop `extern` to answer it here"));
                        // (What is under it is read past, and nothing more is said of it.)
                        let mark = self.errs.len();
                        self.bump();
                        let mut depth = 1;
                        while depth > 0 && !matches!(self.peek(), T::Eof) {
                            match self.bump().t {
                                T::Indent => depth += 1,
                                T::Dedent => depth -= 1,
                                _ => {}
                            }
                        }
                        self.errs.truncate(mark);
                    }
                    b.items.push(Item::Func {
                        name,
                        params,
                        types,
                        muts: Vec::new(),
                        ret,
                        body,
                        pure: true,
                        thread: 10,
                        requires: me,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                // `wasm fn`: it, and the plain fns it reaches, are compiled to WebAssembly (`wasm.rs`).
                "wasm" if matches!(&self.at(1).t, T::Id(k) if k == "fn") && matches!(self.at(2).t, T::Id(_)) => {
                    if let T::Id(name) = &self.at(2).t {
                        b.wasm.push(name.clone());
                    }
                    self.bump();
                }
                "off" | "main" | "server" | "native"
                    if matches!(&self.at(1).t, T::Id(k) if k == "fn") && matches!(self.at(2).t, T::Id(_)) =>
                {
                    self.bump();
                    self.thread = match kw.as_str() {
                        "off" => 1,
                        "main" => 2,
                        "native" => crate::ast::NATIVE_FN,
                        // `server fn`: it runs on the back end, and the page calls it.
                        _ => 3,
                    };
                }
                // `wants fn usageMay(): bool`: a fn this file asks of the program that takes it;
                // `= expr` or a block after it is what it is where the program declares none.
                "wants" if matches!(&self.at(1).t, T::Id(k) if k == "fn") && matches!(self.at(2).t, T::Id(_)) => {
                    self.bump();
                    self.bump();
                    let name = self.ident("a name");
                    let (params, types) = self.typed_params();
                    let ret = if self.eat_p(":") { Some(self.ty()) } else { None };
                    if ret.is_none() || types.iter().any(|t| t.is_none()) {
                        let d = Diag::new(pos, "H166", "a `wants fn` says the types of what it is given and of what it gives: the program's fn is checked against them");
                        self.errs.push(
                            d.fix("`wants fn usageMay(): bool`, `wants fn googleMay(who: GoogleProfile): bool = true`"),
                        );
                    }
                    let (thread, body) = if self.eat_p("=") {
                        let e = self.expr();
                        self.end_line();
                        (crate::build::WANTS_SAID, vec![Stmt::Return(Some(e))])
                    } else if matches!(self.at(1).t, T::Indent) && matches!(self.peek(), T::Nl) {
                        (crate::build::WANTS_SAID, self.block())
                    } else {
                        self.end_line();
                        (crate::build::WANTS, Vec::new())
                    };
                    b.items.push(Item::Func {
                        name,
                        params,
                        types,
                        muts: Vec::new(),
                        ret,
                        body,
                        pure: true,
                        thread,
                        requires: None,
                        guard: None,
                        every: None,
                        newest: false,
                        pos,
                    });
                }
                "action" | "fn" if named => {
                    self.bump();
                    let name = self.ident("a name");
                    let (params, types, muts) = self.typed_params_mut();
                    let ret = if self.eat_p(":") { Some(self.ty()) } else { None };
                    let (requires, guard) = self.guard();
                    let word = self.pos();
                    let mut newest = self.eat_kw("newest");
                    if newest && kw == "fn" {
                        newest = false;
                        let d = Diag::new(word, "H191", "`newest` is said of an action, and this is a fn: it is the action that is run again, with all it waits for");
                        self.errs.push(d.fix("say it on the action that calls this: `action preview newest`"));
                    }
                    let body = if self.eat_p("=") {
                        let e = self.expr();
                        self.end_line();
                        vec![Stmt::Return(Some(e))]
                    } else {
                        self.block()
                    };
                    let thread = std::mem::take(&mut self.thread);
                    if kw == "fn" && self.depth == 0 {
                        self.fn_seen = true;
                        // (A fn that says nothing of its own takes what its file says.)
                        if thread == 0 && self.fns != 0 {
                            b.fns.insert(name.clone(), self.fns);
                        }
                    }
                    b.items.push(Item::Func {
                        name,
                        params,
                        types,
                        muts,
                        ret,
                        body,
                        pure: kw == "fn",
                        thread,
                        requires,
                        guard,
                        every: None,
                        newest,
                        pos,
                    });
                }
                // A named test: `rule member(channel: id) = exists(Member, {channel: channel, who: me})`.
                "rule" if named && matches!(self.at(2).t, T::P("(") | T::P("=")) => {
                    self.bump();
                    let name = self.ident("a name");
                    let (params, types) = if self.is_p("(") { self.typed_params() } else { (Vec::new(), Vec::new()) };
                    self.expect_p("=");
                    self.rules += 1;
                    let body = self.bin(1);
                    self.rules -= 1;
                    self.end_line();
                    b.items.push(Item::Rule { name, params, types, body, pos });
                }
                "shape" if named => {
                    self.bump();
                    let name = self.ident("a name");
                    self.end_line();
                    let mut fields = Vec::new();
                    if matches!(self.peek(), T::Indent) {
                        self.bump();
                        while !matches!(self.peek(), T::Dedent | T::Eof) {
                            let f = self.ident("a field name");
                            self.expect_p(":");
                            fields.push((f, self.ty()));
                            self.end_line();
                        }
                        self.bump();
                    }
                    b.items.push(Item::Shape { name, fields, pos });
                }
                "component" if named => {
                    self.bump();
                    let name = self.ident("a name");
                    let (params, types) = self.typed_params();
                    self.end_line();
                    let mut body = Body::default();
                    if matches!(self.peek(), T::Indent) {
                        self.bump();
                        self.depth += 1;
                        body = self.body();
                        self.depth -= 1;
                        self.bump();
                    }
                    b.items.push(Item::Component { name, params, types, body, pos });
                }
                // `fill "name"(props)`: markup for wherever `slot "name"` is written, in any file.
                "fill" if matches!(self.at(1).t, T::Str(_)) => {
                    self.bump();
                    let slot = match self.bump().t {
                        T::Str(s) => s,
                        _ => String::new(),
                    };
                    let (params, types) = self.typed_params();
                    self.end_line();
                    let mut body = Body::default();
                    if matches!(self.peek(), T::Indent) {
                        self.bump();
                        self.depth += 1;
                        body = self.body();
                        self.depth -= 1;
                        self.bump();
                    }
                    let name = format!("Fill_{}_{}", pos.0, pos.1);
                    b.fills.push((slot, name.clone(), pos));
                    b.items.push(Item::Component { name, params, types, body, pos });
                }
                "use" if matches!(self.at(1).t, T::Str(_)) => {
                    self.bump();
                    if let T::Str(s) = self.bump().t {
                        b.items.push(Item::Use(s, pos));
                    }
                    self.end_line();
                }
                "app" if matches!(self.at(1).t, T::Str(_)) => {
                    self.bump();
                    let name = match self.bump().t {
                        T::Str(s) => s,
                        _ => String::new(),
                    };
                    let mut attrs = Vec::new();
                    // `app "Shop" "Cabinets drawn by you"`: a second string is its description.
                    if let T::Str(s) = self.peek().clone() {
                        let pos = self.pos();
                        self.bump();
                        attrs.push(Attr { name: "description".into(), pos, val: Expr::Str(s) });
                    }
                    while let Some((name, n)) = self.attr_ahead() {
                        let pos = self.pos();
                        self.i += n;
                        attrs.push(Attr { name, pos, val: self.attr_value() });
                    }
                    self.end_line();
                    b.items.push(Item::App { name, attrs });
                }
                _ => {
                    if let Some(n) = self.node() {
                        b.view.push(n);
                    }
                }
            }
            if self.i == start {
                self.bump();
            }
        }
        if let Some((from, had)) = turn {
            self.note_items(&b.items[had.min(b.items.len())..], from);
        }
        b
    }

    /// Names separated by commas: `room, at`.
    /// What may stand after a `server fn`'s parameters and type, or a route's: `requires
    /// <test>` and `limit 5 per minute by ip`. The one word of a `requires` (or the test as
    /// written) is kept as text; the test itself, and the limit, in a `Guard`.
    fn guard(&mut self) -> (Option<String>, Option<Box<Guard>>) {
        let mut requires = None;
        let mut guard = Guard::default();
        if self.is_kw("requires") {
            self.bump();
            if self.at_end() {
                self.err("H011", "expected who may call it: `signedIn`, `anyone`, `peer`, or a rule");
            } else {
                self.rules += 1;
                let e = self.bin(1);
                self.rules -= 1;
                requires = Some(crate::model::show(&e));
                // (One of the three words of the runtime's own is kept as the word alone.)
                if !matches!(&e, Expr::Id(n, _) if matches!(n.as_str(), "signedIn" | "anyone" | "peer")) {
                    guard.test = Some(e);
                }
            }
        }
        if self.is_kw("limit") && matches!(self.at(1).t, T::Num(_)) {
            let pos = self.pos();
            self.bump();
            let count = match self.bump().t {
                T::Num(n) => n.parse().unwrap_or(0.0),
                _ => 0.0,
            };
            let mut per = String::new();
            if self.eat_kw("per") {
                per = self.ident("second, minute, hour or day");
            }
            let by = if self.eat_kw("by") { Some(self.ident("me, ip, or a parameter")) } else { None };
            guard.limit = Some(Limit { count, per, by, pos });
        }
        self.body_cap(&mut guard);
        let any = guard.test.is_some() || guard.limit.is_some() || guard.body.is_some();
        (requires, any.then(|| Box::new(guard)))
    }

    /// `body=4096`: the most bytes a `server route` or a `server fn` may be sent (`routes.rs`).
    fn body_cap(&mut self, guard: &mut Guard) {
        if matches!(&self.at(0).t, T::Id(k) if k == "body") && matches!(self.at(1).t, T::P("=")) {
            let at = self.pos();
            self.bump();
            self.bump();
            let said = self.bin(1);
            guard.body = Some((said, at));
        }
    }

    fn names(&mut self, what: &str) -> Vec<String> {
        let mut out = vec![self.ident(what)];
        while self.eat_p(",") {
            out.push(self.ident(what));
        }
        out
    }

    /// A model, after its word: the name, then its fields, keys, checks and rules, indented.
    fn model(&mut self, local: bool, pos: Pos) -> Model {
        self.model_in(local, pos, None)
    }

    /// A line of a `log` or a `fact` that a model has not: `keep`, `capture`, `order`,
    /// `partition`, `rollup` (stream.rs says what each means and what is wrong with it).
    fn stream_line(&mut self, word: &str, pos: Pos, st: &mut StreamDecl) {
        self.bump();
        match word {
            "keep" => {
                let n = match self.peek().clone() {
                    T::Num(n) => {
                        self.bump();
                        n.parse::<f64>().unwrap_or(0.0)
                    }
                    _ => {
                        self.err("H200", "`keep` is how long, or how much: `keep 30 days`, `keep 2 GB`");
                        self.sync();
                        return;
                    }
                };
                let unit = self.ident("days, weeks, months, years, or MB, GB");
                let days = match unit.as_str() {
                    "day" | "days" => Some(1.0),
                    "week" | "weeks" => Some(7.0),
                    "month" | "months" => Some(30.0),
                    "year" | "years" => Some(365.0),
                    _ => None,
                };
                let bytes = match unit.as_str() {
                    "KB" => Some(1e3),
                    "MB" => Some(1e6),
                    "GB" => Some(1e9),
                    "TB" => Some(1e12),
                    _ => None,
                };
                match (days, bytes) {
                    (Some(d), _) => st.keep_days = Some((n * d, pos)),
                    (_, Some(b)) => st.keep_bytes = Some((n * b, pos)),
                    _ => {
                        let d = Diag::new(pos, "H200", &format!("`{unit}` is not how long or how much `keep` keeps"));
                        self.errs.push(d.fix(
                            "`keep 30 days` (days, weeks, months, years), or for a log `keep 2 GB` (KB, MB, GB, TB)",
                        ));
                    }
                }
            }
            "capture" => st.capture = Some(pos),
            "order" => {
                self.eat_kw("by");
                st.order = Some((self.names("a field's name"), pos));
            }
            "partition" => {
                self.eat_kw("by");
                st.partition = Some((self.ident("month, day or none"), pos));
            }
            _ => {
                // `rollup daily by name, day count, uniq(who) as people`
                let name = self.ident("the rollup's name");
                let mut r = Rollup { name, by: Vec::new(), measures: Vec::new(), pos };
                if !self.eat_kw("by") {
                    let d = Diag::new(pos, "H203", "a rollup says what it is counted by");
                    self.errs.push(d.fix("`rollup daily by name, day count, uniq(who)`"));
                    self.sync();
                    return;
                }
                while let T::Id(w) = self.peek().clone() {
                    self.bump();
                    let measure = matches!(w.as_str(), "count" | "uniq" | "sum" | "min" | "max" | "avg");
                    if measure && (w == "count" || self.is_p("(")) {
                        let mut field = String::new();
                        if self.eat_p("(") {
                            field = self.ident("a field's name");
                            self.expect_p(")");
                        }
                        let mut cap = field.clone();
                        if let Some(c) = cap.get(0..1) {
                            cap = c.to_uppercase() + &field[1..];
                        }
                        let mut named = if field.is_empty() { w.clone() } else { format!("{w}{cap}") };
                        if self.eat_kw("as") {
                            named = self.ident("the measure's name");
                        }
                        r.measures.push((w, field, named));
                    } else {
                        r.by.push(w);
                    }
                    self.eat_p(",");
                }
                st.rollups.push(r);
            }
        }
        self.end_line();
    }

    fn model_in(&mut self, local: bool, pos: Pos, mut st: Option<&mut StreamDecl>) -> Model {
        let name = self.ident("a model's name");
        let mut m = Model {
            name,
            local,
            was: None,
            fields: Vec::new(),
            uniques: Vec::new(),
            indexes: Vec::new(),
            fulltext: Vec::new(),
            checks: Vec::new(),
            rules: Vec::new(),
            dropped: Vec::new(),
            confirmed: Vec::new(),
            pos,
        };
        if self.eat_kw("was") {
            m.was = Some(self.ident("the name it had"));
        }
        self.end_line();
        if !matches!(self.peek(), T::Indent) {
            return m;
        }
        self.bump();
        while !matches!(self.peek(), T::Dedent | T::Eof) {
            let start = self.i;
            let pos = self.pos();
            let word = match self.peek() {
                T::Id(k) => k.clone(),
                _ => String::new(),
            };
            let field = matches!(self.at(1).t, T::P(":"));
            match word.as_str() {
                "keep" | "capture" | "order" | "partition" | "rollup" if !field && st.is_some() => {
                    if let Some(st) = st.as_deref_mut() {
                        self.stream_line(&word, pos, st);
                    }
                }
                _ if field => {
                    self.bump();
                    self.bump();
                    let ty = self.ty();
                    let mut f = ModelField {
                        name: word,
                        ty,
                        default: None,
                        always: false,
                        key: false,
                        unique: false,
                        hidden: false,
                        private: false,
                        gone: 0,
                        was: None,
                        pos,
                    };
                    if self.eat_p("=") {
                        f.default = Some(self.bin(1));
                    }
                    while let T::Id(w) = self.peek().clone() {
                        self.bump();
                        match w.as_str() {
                            "key" => f.key = true,
                            "unique" => f.unique = true,
                            "hidden" => f.hidden = true,
                            "private" => f.private = true,
                            "always" => f.always = true,
                            "restrict" => f.gone = 1,
                            "cascade" => f.gone = 2,
                            "clear" => f.gone = 3,
                            "was" => f.was = Some(self.ident("the name it had")),
                            _ => {
                                let d = Diag::new(pos, "H110", &format!("`{w}` is not a word a model's field takes"));
                                self.errs.push(d.fix("after the type: `= default`, key, unique, hidden, private, always, cascade, restrict, clear, `was oldName`"));
                            }
                        }
                    }
                    m.fields.push(f);
                    self.end_line();
                }
                "unique" | "index" => {
                    self.bump();
                    let names = self.names("a field's name");
                    if word == "unique" {
                        m.uniques.push((names, pos));
                    } else if self.eat_kw("fulltext") {
                        // `index text, title fulltext`: an index of the words in them.
                        m.fulltext.push((names, pos));
                    } else {
                        m.indexes.push((names, pos));
                    }
                    self.end_line();
                }
                "was" => {
                    self.bump();
                    m.was = Some(self.ident("the name it had"));
                    self.end_line();
                }
                "dropped" => {
                    self.bump();
                    m.dropped.extend(self.names("a field's name"));
                    self.end_line();
                }
                // `confirmed`: a write of this model from the page waits for the back end before it shows.
                "confirmed" if matches!(self.at(1).t, T::Nl | T::Eof | T::Dedent) => {
                    self.bump();
                    m.confirmed.push(pos);
                    self.end_line();
                }
                "check" => {
                    self.bump();
                    // (`kind in ["a", "b"]`, as a rule has it: here it is `["a", "b"].includes(kind)`.)
                    self.rules += 1;
                    let e = self.expr_no_else();
                    self.rules -= 1;
                    let e = in_as_includes(e);
                    let why = if self.eat_kw("else") {
                        match self.bump().t {
                            T::Str(s) => Some(s),
                            _ => {
                                self.err("H110", "after a check's `else` comes what to tell the person, in quotes");
                                None
                            }
                        }
                    } else {
                        None
                    };
                    m.checks.push((e, why, pos));
                    self.end_line();
                }
                "read" | "add" | "change" | "remove" | "write" => {
                    // `change, remove if …` names operations; `change text, edited if …` the fields
                    // the page may change: what follows `change` with no comma between says which.
                    let mut ops = vec![self.ident("read, add, change, remove or write")];
                    let mut fields = Vec::new();
                    if ops[0] == "change" && matches!(self.peek(), T::Id(k) if k != "if" && k != "anyone") {
                        fields = self.names("a field's name");
                    } else {
                        while self.eat_p(",") {
                            ops.push(self.ident("read, add, change, remove or write"));
                        }
                    }
                    let mut rule = ModelRule { ops, fields, cond: None, then: None, pos };
                    if self.eat_kw("if") {
                        self.rules += 1;
                        rule.cond = Some(self.bin(1));
                        if self.eat_kw("then") {
                            rule.then = Some(self.bin(1));
                        }
                        self.rules -= 1;
                    } else if !self.eat_kw("anyone") {
                        let d = Diag::new(pos, "H110", "a rule says who: `anyone`, or `if` and a test");
                        self.errs.push(d.fix("`read anyone`, `add if me != none`, `change, remove if owner == me`"));
                        self.sync();
                        continue;
                    }
                    m.rules.push(rule);
                    self.end_line();
                }
                _ => {
                    let d = Diag::new(pos, "H110", "this is not a line of a model");
                    self.errs.push(d.fix("a field (`title: string`), `unique a, b`, `index a, b`, `check test`, or a rule (`read anyone`, `change if owner == me`)"));
                    self.sync();
                }
            }
            if self.i == start {
                self.bump();
            }
        }
        self.bump();
        m
    }

    /// A type: a name, `{field: T}`, then any number of `[]` and `?`.
    fn ty(&mut self) -> Ty {
        let from = self.i;
        let t = self.ty_raw();
        self.note("type", "", from);
        t
    }

    fn ty_raw(&mut self) -> Ty {
        let pos = self.pos();
        let mut t = match self.peek().clone() {
            T::Id(n) => {
                self.bump();
                if self.is_p("<") {
                    // Generics are not modelled yet.
                    let mut d = 0;
                    loop {
                        match self.peek() {
                            T::P("<") => d += 1,
                            T::P(">") => d -= 1,
                            T::Nl | T::Eof => break,
                            _ => {}
                        }
                        self.bump();
                        if d == 0 {
                            break;
                        }
                    }
                    Ty::Unknown
                } else {
                    Ty::Name(n, pos)
                }
            }
            T::P("{") => {
                self.bump();
                let mut fs = Vec::new();
                while !self.is_p("}") && !matches!(self.peek(), T::Eof) {
                    let f = self.ident("a field name");
                    self.expect_p(":");
                    fs.push((f, self.ty()));
                    if !self.eat_p(",") {
                        break;
                    }
                }
                self.expect_p("}");
                Ty::Record(fs)
            }
            T::P("(") => {
                // A function type: `(a: T) => R`. Read, not modelled.
                let mut d = 0;
                loop {
                    match self.peek() {
                        T::P("(") => d += 1,
                        T::P(")") => d -= 1,
                        T::Nl | T::Eof => break,
                        _ => {}
                    }
                    self.bump();
                    if d == 0 {
                        break;
                    }
                }
                if self.eat_p("=>") {
                    self.ty();
                }
                Ty::Unknown
            }
            _ => {
                self.err("H019", "expected a type");
                Ty::Unknown
            }
        };
        loop {
            if self.is_p("[") && matches!(self.at(1).t, T::P("]")) {
                self.i += 2;
                t = Ty::Array(Box::new(t));
            } else if self.is_p("?") {
                self.bump();
                t = Ty::Opt(Box::new(t));
            } else {
                return t;
            }
        }
    }

    fn typed_params(&mut self) -> (Vec<String>, Vec<Option<Ty>>) {
        let (ps, ts, _) = self.typed_params_mut();
        (ps, ts)
    }

    fn typed_params_mut(&mut self) -> (Vec<String>, Vec<Option<Ty>>, Vec<bool>) {
        let (mut ps, mut ts, mut ms) = (Vec::new(), Vec::new(), Vec::new());
        if !self.eat_p("(") {
            return (ps, ts, ms);
        }
        while !self.is_p(")") && !matches!(self.peek(), T::Eof | T::Nl) {
            let from = self.i;
            let is_mut = self.is_kw("mut") && matches!(self.at(1).t, T::Id(_));
            if is_mut {
                self.bump();
            }
            ps.push(self.ident("a parameter name"));
            ts.push(if self.eat_p(":") { Some(self.ty()) } else { None });
            ms.push(is_mut);
            let name = ps.last().cloned().unwrap_or_default();
            self.note("parameter", &name, from);
            if !self.eat_p(",") {
                break;
            }
        }
        self.expect_p(")");
        (ps, ts, ms)
    }

    // ---- statements ----

    fn block(&mut self) -> Vec<Stmt> {
        let mut out = Vec::new();
        self.end_line();
        if !matches!(self.peek(), T::Indent) {
            return out;
        }
        self.bump();
        while !matches!(self.peek(), T::Dedent | T::Eof) {
            let start = self.i;
            if let Some(s) = self.stmt() {
                out.push(s);
            }
            if self.i == start {
                self.bump();
            }
        }
        self.bump();
        out
    }

    fn brace_block(&mut self) -> Vec<Stmt> {
        self.expect_p("{");
        self.inl += 1;
        let mut ss = Vec::new();
        while !self.is_p("}") && !matches!(self.peek(), T::Eof) {
            if self.eat_p(";") {
                continue;
            }
            let start = self.i;
            if let Some(s) = self.stmt() {
                ss.push(s);
            }
            if self.i == start {
                self.bump();
            }
        }
        self.inl -= 1;
        self.expect_p("}");
        ss
    }

    fn is_object_brace(&self) -> bool {
        if !self.is_p("{") {
            return false;
        }
        match &self.at(1).t {
            T::P("}") | T::P("...") => true,
            T::Id(k) => {
                if matches!(self.at(2).t, T::P(":")) {
                    return true;
                }
                if matches!(
                    k.as_str(),
                    "let" | "if" | "for" | "while" | "return" | "break" | "continue" | "match" | "atomic"
                ) {
                    return false;
                }
                matches!(self.at(2).t, T::P(",") | T::P("}"))
            }
            T::Str(_) | T::Num(_) => matches!(self.at(2).t, T::P(":")),
            _ => false,
        }
    }

    fn block_or_inline(&mut self) -> Vec<Stmt> {
        if self.inl == 0 && matches!(self.peek(), T::Nl) {
            self.block()
        } else if self.inl > 0 && self.is_p("{") {
            self.brace_block()
        } else {
            self.stmt().into_iter().collect()
        }
    }

    fn stmt(&mut self) -> Option<Stmt> {
        let from = self.i;
        let s = self.stmt_raw();
        if let Some(s) = &s {
            let (kind, name) = match s {
                Stmt::Let(n, ..) => ("let", n.as_str()),
                Stmt::Assign(_, op, ..) => ("write", *op),
                Stmt::Expr(..) => ("statement", ""),
                Stmt::If(..) => ("if", ""),
                Stmt::For(v, ..) => ("for", v.as_str()),
                Stmt::While(..) => ("while", ""),
                Stmt::Return(..) => ("return", ""),
                Stmt::Break => ("break", ""),
                Stmt::Continue => ("continue", ""),
                Stmt::Atomic(..) => ("atomic", ""),
            };
            self.note(kind, name, from);
        }
        s
    }

    fn stmt_raw(&mut self) -> Option<Stmt> {
        let pos = self.pos();
        if self.testing > 0 {
            if let Some(s) = self.c3_stmt(pos) {
                return Some(s);
            }
        }
        if self.eat_kw("let") {
            let name = self.ident("a name");
            let ty = if self.eat_p(":") { Some(self.ty()) } else { None };
            self.expect_p("=");
            let e = self.expr();
            let e = match ty {
                Some(t) => Expr::Typed(Box::new(e), t),
                None => e,
            };
            self.end_stmt();
            return Some(Stmt::Let(name, e, pos));
        }
        if self.match_ahead() {
            let arms = self.match_arms(|p| p.block_or_inline());
            // The arms become an `if` chain, last arm innermost.
            let mut rest: Option<Vec<Stmt>> = None;
            for (cond, body) in arms.into_iter().rev() {
                rest = Some(match cond {
                    Some(c) => vec![Stmt::If(c, body, rest)],
                    None => body,
                });
            }
            return rest.and_then(
                |mut r| {
                    if r.len() == 1 {
                        r.pop()
                    } else {
                        Some(Stmt::If(Expr::Bool(true), r, None))
                    }
                },
            );
        }
        if self.eat_kw("if") {
            let c = self.expr();
            let then = if self.inl == 0 && matches!(self.peek(), T::Nl) {
                self.block()
            } else {
                self.no_else += 1;
                let s = self.stmt().into_iter().collect();
                self.no_else -= 1;
                s
            };
            let els = if self.eat_kw("else") {
                Some(if self.is_kw("if") { self.stmt().into_iter().collect() } else { self.block_or_inline() })
            } else {
                None
            };
            return Some(Stmt::If(c, then, els));
        }
        if self.is_kw("for") && matches!(self.at(1).t, T::Id(_)) {
            self.bump();
            let pos = self.pos();
            let v = self.ident("a name");
            // `for x, i in xs`: `i` counts the turns from 0, as in markup.
            let index = if self.eat_p(",") { Some(self.ident("a name for the index")) } else { None };
            if !self.eat_kw("in") {
                self.err("H013", "expected `in`");
            }
            let it = self.expr();
            let mut body = if self.inl > 0 && self.is_p("{") { self.brace_block() } else { self.block() };
            let Some(index) = index else { return Some(Stmt::For(v, it, body, pos)) };
            // (A counter of no name beside the loop, and `let i` of it as each turn's first line: so
            // `continue` counts too, and `i` is each turn's own.)
            let counter = format!("{index}${}_{}", pos.0, pos.1);
            let at = || Expr::Id(counter.clone(), pos);
            body.insert(0, Stmt::Assign(at(), "+=", Expr::Num("1".into()), pos));
            body.insert(1, Stmt::Let(index, at(), pos));
            let start = Stmt::Let(counter.clone(), Expr::Unary("-", Box::new(Expr::Num("1".into()))), pos);
            return Some(Stmt::If(Expr::Bool(true), vec![start, Stmt::For(v, it, body, pos)], None));
        }
        if self.eat_kw("while") {
            let c = self.expr();
            let body = if self.inl > 0 && self.is_p("{") { self.brace_block() } else { self.block() };
            return Some(Stmt::While(c, body));
        }
        // `detach f(x)`: the call goes on by itself; this fn does not wait for it.
        if self.is_kw("detach") && self.at(1).sp && matches!(self.at(1).t, T::Id(_)) {
            self.bump();
            let e = self.expr();
            self.end_stmt();
            return Some(Stmt::Expr(Expr::Call(Box::new(Expr::Id("detach".into(), pos)), vec![e]), pos));
        }
        // `assume` + a block of assignments: made at once, and taken back if the action fails
        // after them (a `server fn` it then calls says no). Each is written here as what it is
        // made of: the value before, the assignment, the value after, and how to take it back,
        // handed to the action (`assume$`, emit.rs).
        if self.is_kw("assume") && matches!(self.at(1).t, T::Nl) {
            self.bump();
            let body = self.block();
            let mut made = Vec::new();
            for (n, st) in body.into_iter().enumerate() {
                let Stmt::Assign(place, op, value, at) = st else {
                    self.errs.push(Diag::new(pos, "H326", "an `assume` block holds assignments only (`liked = true`, `count += 1`): what else it did could not be taken back").fix("assume\n  liked = true\n  count += 1\nlike(post.id)?"));
                    continue;
                };
                let id = |s: &str| format!("assume${s}${}${}${n}", pos.0, pos.1);
                let name = |s: &str| Expr::Id(id(s), at);
                made.push(Stmt::Let(id("was"), place.clone(), at));
                made.push(Stmt::Assign(place.clone(), op, value, at));
                made.push(Stmt::Let(id("set"), place.clone(), at));
                let parts = vec![place, name("was"), name("set"), Expr::Bool(matches!(op, "+=" | "-="))];
                made.push(Stmt::Expr(Expr::Call(Box::new(Expr::Id("assume$".into(), at)), parts), at));
            }
            return Some(Stmt::If(Expr::Bool(true), made, None));
        }
        // `atomic` + a block: the model operations inside are one.
        if self.is_kw("atomic") && matches!(self.at(1).t, T::Nl) {
            self.bump();
            return Some(Stmt::Atomic(self.block(), pos));
        }
        if self.eat_kw("return") {
            let bare = self.at_end() || (self.no_else > 0 && self.is_kw("else"));
            let e = if bare { None } else { Some(self.expr()) };
            self.end_stmt();
            return Some(Stmt::Return(e));
        }
        if self.eat_kw("break") {
            self.end_stmt();
            return Some(Stmt::Break);
        }
        if self.eat_kw("continue") {
            self.end_stmt();
            return Some(Stmt::Continue);
        }
        let e = self.expr();
        let op = match self.peek() {
            T::P(p) => ASSIGN.iter().find(|a| *a == p).copied(),
            _ => None,
        };
        let s = if let Some(op) = op {
            self.bump();
            let v = self.expr();
            Stmt::Assign(e, op, v, pos)
        } else if self.inl == 0 && lock_call(&e) && matches!(self.peek(), T::Nl) && matches!(self.at(1).t, T::Indent) {
            // `lock(name, {for: ms})` + a block: the block, by one run at a time (emit/outside.rs).
            let Expr::Call(_, args) = e else { unreachable!() };
            let body = self.block();
            return Some(Stmt::If(Expr::Call(Box::new(Expr::Id("lock$".into(), pos)), args), body, None));
        } else if self.inl == 0 && once_call(&e) && matches!(self.peek(), T::Nl) && matches!(self.at(1).t, T::Indent) {
            // `webhook.once(id)` + a block: the block, the first time that id is seen; the id
            // written down in the block's own turn, so both are kept or neither is.
            let body = self.block();
            return Some(Stmt::Atomic(vec![Stmt::If(Expr::Try(Box::new(e)), body, None)], pos));
        } else {
            Stmt::Expr(e, pos)
        };
        self.end_stmt();
        Some(s)
    }

    // ---- expressions ----

    pub fn expr(&mut self) -> Expr {
        let from = self.i;
        let e = self.expr_raw();
        self.note_expr(&e, from);
        e
    }

    fn expr_raw(&mut self) -> Expr {
        let mut e = self.expr_no_else();
        while self.no_else == 0 && self.is_kw("else") {
            self.bump();
            let b = self.expr_no_else();
            e = Expr::Else(Box::new(e), Box::new(b));
        }
        e
    }

    fn expr_no_else(&mut self) -> Expr {
        let from = self.i;
        let e = self.expr_no_else_raw();
        self.note_expr(&e, from);
        e
    }

    fn expr_no_else_raw(&mut self) -> Expr {
        if let Some(l) = self.lambda() {
            return l;
        }
        let c = self.bin(1);
        if self.eat_p("?") {
            let a = self.expr();
            self.expect_p(":");
            let b = self.expr();
            return Expr::Cond(Box::new(c), Box::new(a), Box::new(b));
        }
        c
    }

    fn lambda(&mut self) -> Option<Expr> {
        let mut ps = Vec::new();
        let mut pts = Vec::new();
        let mut ret = None;
        if let (T::Id(a), T::P("=>")) = (self.peek().clone(), &self.at(1).t) {
            ps.push(a);
            pts.push(None);
            self.i += 2;
        } else if self.is_p("(") {
            let mut k = 1;
            let mut d = 1;
            while d > 0 {
                match &self.at(k).t {
                    T::P("(") => d += 1,
                    T::P(")") => d -= 1,
                    T::Eof | T::Nl => return None,
                    _ => {}
                }
                k += 1;
            }
            let has_ret = if matches!(self.at(k).t, T::P("=>")) {
                false
            } else if matches!(self.at(k).t, T::P(":")) {
                // Scan past the return type annotation to confirm `=>` follows.
                let mut j = k + 1;
                let mut td = 0i32;
                loop {
                    match &self.at(j).t {
                        T::P("(") | T::P("[") | T::P("{") => td += 1,
                        T::P(")") | T::P("]") | T::P("}") if td > 0 => td -= 1,
                        T::P("=>") if td == 0 => break true,
                        T::Eof | T::Nl | T::P(";") | T::P(",") | T::P(")") | T::P("]") | T::P("}") | T::P("=")
                            if td == 0 =>
                        {
                            break false;
                        }
                        T::Eof => break false,
                        _ => {}
                    }
                    j += 1;
                }
            } else {
                return None;
            };
            if !has_ret && !matches!(self.at(k).t, T::P("=>")) {
                return None;
            }
            let (p, t) = self.typed_params();
            ps = p;
            pts = t;
            if has_ret && self.eat_p(":") {
                ret = Some(self.ty());
            }
            self.expect_p("=>");
        } else {
            return None;
        }
        let body =
            if self.is_p("{") && !self.is_object_brace() { Expr::Block(self.brace_block()) } else { self.expr() };
        Some(Expr::Lambda(ps, pts, ret, Box::new(body)))
    }

    fn bin(&mut self, min: u8) -> Expr {
        let from = self.i;
        let mut l = self.unary();
        loop {
            let op = match self.peek() {
                T::P(p) => BIN.iter().find(|(o, pr)| o == p && *pr >= min).copied(),
                _ => None,
            };
            // In a model's rule, `in` is one too: `state in ["open", "held"]`.
            let op = match op {
                None if self.rules > 0 && self.is_kw("in") && min <= 4 => Some(("in", 4)),
                op => op,
            };
            let Some((op, pr)) = op else { return l };
            self.bump();
            let r = self.bin(pr + 1);
            l = Expr::Bin(op, Box::new(l), Box::new(r));
            self.note_expr(&l, from);
        }
    }

    fn unary(&mut self) -> Expr {
        let from = self.i;
        let e = self.unary_raw();
        self.note_expr(&e, from);
        e
    }

    fn unary_raw(&mut self) -> Expr {
        // `confirmed Order.add(row)`: this write of a model waits for the back end before it shows.
        if self.is_kw("confirmed")
            && self.at(1).sp
            && matches!(&self.at(1).t, T::Id(n) if n.starts_with(char::is_uppercase))
            && matches!(self.at(2).t, T::P("."))
        {
            let pos = self.pos();
            self.bump();
            let e = self.unary();
            return Expr::Call(Box::new(Expr::Id("confirmed".into(), pos)), vec![e]);
        }
        for op in ["!", "-", "~"] {
            if self.eat_p(op) {
                return Expr::Unary(op, Box::new(self.unary()));
            }
        }
        self.postfix(false)
    }

    /// `adjacent`: in an attribute value a space ends the expression, so
    /// `.`, `(` and `[` continue it only when they touch what came before.
    fn postfix(&mut self, adjacent: bool) -> Expr {
        let from = self.i;
        let mut e = self.primary();
        loop {
            self.note_expr(&e, from);
            if adjacent && self.at(0).sp {
                return e;
            }
            if self.is_p(".") || self.is_p("?.") {
                let opt = self.is_p("?.");
                self.bump();
                let at = self.pos();
                let name = self.ident("a field name");
                self.reflective(at, &name);
                e = Expr::Member(Box::new(e), name, opt);
            } else if self.eat_p("(") {
                let args = self.list(")");
                e = Expr::Call(Box::new(e), args);
            } else if self.eat_p("[") {
                let at = self.pos();
                let ix = self.expr();
                if let Expr::Str(k) = &ix {
                    self.reflective(at, k);
                }
                self.expect_p("]");
                e = Expr::Index(Box::new(e), Box::new(ix));
            } else if self.is_p("?") && self.try_ahead() {
                self.bump();
                e = Expr::Try(Box::new(e));
            } else {
                return e;
            }
        }
    }

    /// A `?` that ends a value (`f()?`), not one that starts `? a : b`.
    fn try_ahead(&self) -> bool {
        match &self.at(1).t {
            T::Nl | T::Eof | T::Dedent => true,
            // (Nor can `? a : b` begin with an operator that needs a left side: `count({})? == 0`.)
            // (`c ? a()? : b()?`: a `?` just before the `:` of a `? :` is the first branch's own.)
            T::P(p) => matches!(
                *p,
                ")" | ","
                    | ":"
                    | ";"
                    | "}"
                    | "]"
                    | "."
                    | "??"
                    | "=="
                    | "!="
                    | "<"
                    | "<="
                    | ">"
                    | ">="
                    | "+"
                    | "*"
                    | "/"
                    | "%"
                    | "&&"
                    | "||"
                    | "|"
                    | "^"
                    | "&"
                    | "<<"
                    | ">>"
                    | ">>>"
            ),
            T::Id(k) if k == "else" || k == "persist" => true,
            // Anything else could begin the first arm of `? a : b`. It is one only if its `:`
            // follows before the value ends; with none, the `?` ends the value and what
            // follows is the next thing on the line: `if Room.has({name})? return`.
            _ => {
                let mut depth = 0usize;
                let mut i = 1;
                loop {
                    match &self.at(i).t {
                        T::Nl | T::Eof | T::Dedent => return true,
                        T::P(p) => match *p {
                            "(" | "[" | "{" => depth += 1,
                            ")" | "]" | "}" if depth == 0 => return true,
                            ")" | "]" | "}" => depth -= 1,
                            "," | ";" if depth == 0 => return true,
                            ":" if depth == 0 => return false,
                            _ => {}
                        },
                        _ => {}
                    }
                    i += 1;
                }
            }
        }
    }

    fn list(&mut self, close: &'static str) -> Vec<Expr> {
        let mut xs = Vec::new();
        while !self.is_p(close) && !matches!(self.peek(), T::Eof) {
            if self.eat_p("...") {
                xs.push(Expr::Spread(Box::new(self.expr())));
            } else {
                xs.push(self.expr());
            }
            if !self.eat_p(",") {
                break;
            }
        }
        self.expect_p(close);
        xs
    }

    fn primary(&mut self) -> Expr {
        let from = self.i;
        let e = self.primary_raw();
        self.note_expr(&e, from);
        e
    }

    fn primary_raw(&mut self) -> Expr {
        let pos = self.pos();
        match self.peek().clone() {
            T::Num(n) => {
                self.bump();
                Expr::Num(n)
            }
            T::Str(s) => {
                self.bump();
                Expr::Str(s)
            }
            T::Color(s) => {
                self.bump();
                Expr::Color(s)
            }
            T::Tpl(parts) => {
                self.bump();
                let mut out = Vec::new();
                for p in parts {
                    match p {
                        Part::Text(s) => out.push(TplE::Text(s)),
                        Part::Code(src, l, c) => {
                            let mut errs = Vec::new();
                            let t = lex(&src, l, c, true, &mut errs);
                            let mut sub = Parser {
                                t,
                                i: 0,
                                tree: Vec::new(),
                                inl: 0,
                                no_else: 0,
                                thread: 0,
                                fns: 0,
                                depth: 0,
                                fn_seen: false,
                                rules: 0,
                                testing: 0,
                                errs,
                            };
                            let e = sub.expr();
                            if !matches!(sub.peek(), T::Eof) {
                                sub.err("H014", "unexpected text in `${…}`");
                            }
                            self.errs.append(&mut sub.errs);
                            self.tree.append(&mut sub.tree);
                            out.push(TplE::Code(e));
                        }
                    }
                }
                Expr::Tpl(out)
            }
            T::Id(s) => {
                self.bump();
                match s.as_str() {
                    "true" => Expr::Bool(true),
                    "false" => Expr::Bool(false),
                    "none" => Expr::None,
                    _ => Expr::Id(s, pos),
                }
            }
            T::P("(") => {
                self.bump();
                let saved = std::mem::take(&mut self.no_else);
                let e = self.expr();
                self.no_else = saved;
                self.expect_p(")");
                e
            }
            T::P("[") => {
                self.bump();
                Expr::Array(self.list("]"))
            }
            T::P("{") => {
                self.bump();
                let mut fs = Vec::new();
                while !self.is_p("}") && !matches!(self.peek(), T::Eof) {
                    if self.eat_p("...") {
                        fs.push((String::new(), Expr::Spread(Box::new(self.expr()))));
                    } else {
                        let kpos = self.pos();
                        let k = match self.bump().t {
                            T::Id(k) | T::Str(k) => k,
                            _ => {
                                self.err("H015", "expected a field name");
                                break;
                            }
                        };
                        if k == "__proto__" {
                            self.reflective(kpos, &k);
                        }
                        let v = if self.eat_p(":") { self.expr() } else { Expr::Id(k.clone(), kpos) };
                        fs.push((k, v));
                    }
                    if !self.eat_p(",") {
                        break;
                    }
                }
                self.expect_p("}");
                Expr::Object(fs)
            }
            _ => {
                self.err("H016", "expected a value");
                if !self.at_end() {
                    self.bump();
                }
                Expr::None
            }
        }
    }

    // ---- markup ----

    /// `name=` or `hy-phen-ated=` at the cursor: the name and its token count,
    /// `=` included.
    fn attr_ahead(&self) -> Option<(String, usize)> {
        // (`-webkit-line-clamp=2`: a property of one browser's own begins with a hyphen.)
        let dashed = matches!(self.at(0).t, T::P("-")) && self.at(0).sp && !self.at(1).sp;
        let lead = if dashed { 1 } else { 0 };
        let T::Id(first) = &self.at(lead).t else {
            return None;
        };
        let mut name = if dashed { format!("-{first}") } else { first.clone() };
        let mut j = lead + 1;
        loop {
            let (a, b) = (self.at(j), self.at(j + 1));
            match (&a.t, &b.t) {
                (T::P("-"), T::Id(s)) if !a.sp && !b.sp => {
                    name.push('-');
                    name.push_str(s);
                    j += 2;
                }
                _ => break,
            }
        }
        let eq = self.at(j);
        (matches!(eq.t, T::P("=")) && !eq.sp).then_some((name, j + 1))
    }

    /// One attribute value: a literal, a bare keyword, a name with its
    /// `.field`/`(call)` chain, `(any expression)`, or `{a handler block}`.
    fn attr_value(&mut self) -> Expr {
        if self.is_p("{") {
            self.bump();
            self.inl += 1;
            let mut ss = Vec::new();
            while !self.is_p("}") && !matches!(self.peek(), T::Eof) {
                let start = self.i;
                if let Some(s) = self.stmt() {
                    ss.push(s);
                }
                if self.i == start {
                    self.bump();
                }
            }
            self.inl -= 1;
            self.expect_p("}");
            return Expr::Block(ss);
        }
        if self.is_p("!") {
            self.bump();
            return Expr::Unary("!", Box::new(self.attr_value()));
        }
        let neg = self.is_p("-") && matches!(self.at(1).t, T::Num(_)) && !self.at(1).sp;
        if neg {
            self.bump();
        }
        if let T::Num(n) = self.peek().clone() {
            self.bump();
            let n = if neg { format!("-{n}") } else { n };
            let unit = match &self.at(0).t {
                T::Id(u) if !self.at(0).sp => Some(u.clone()),
                T::P("%") if !self.at(0).sp => Some("%".to_string()),
                _ => None,
            };
            return match unit {
                Some(u) => {
                    self.bump();
                    Expr::Dim(format!("{n}{u}"))
                }
                None if neg => Expr::Unary("-", Box::new(Expr::Num(n[1..].to_string()))),
                None => Expr::Num(n),
            };
        }
        if let T::Id(first) = self.peek().clone() {
            let mut word = first;
            let mut j = 1;
            loop {
                let (a, b) = (self.at(j), self.at(j + 1));
                match (&a.t, &b.t) {
                    (T::P("-"), T::Id(s)) if !a.sp && !b.sp => {
                        word.push('-');
                        word.push_str(s);
                        j += 2;
                    }
                    _ => break,
                }
            }
            if j > 1 {
                self.i += j;
                return Expr::Bare(word);
            }
        }
        self.postfix(true)
    }

    /// `in root[density=compact]`, `in root[contrast]` ahead: styles while the page's root says so
    /// (`root density=…` sets it). Gives the condition (`root:density=compact`) and how many tokens it is.
    fn root_cond(&self) -> Option<(String, usize)> {
        let word = |t: &T| match t {
            T::Id(s) | T::Num(s) | T::Str(s) => Some(s.clone()),
            _ => None,
        };
        if !matches!((&self.at(0).t, &self.at(1).t, &self.at(2).t), (T::Id(a), T::Id(b), T::P("[")) if a == "in" && b == "root")
            || self.at(2).sp
        {
            return None;
        }
        // A name (with its hyphens), then `=` and a value (a word, a number, a string), then `]`.
        let mut j = 3;
        let mut name = word(&self.at(j).t)?;
        j += 1;
        while let (T::P("-"), Some(more)) = (&self.at(j).t, word(&self.at(j + 1).t)) {
            name = format!("{name}-{more}");
            j += 2;
        }
        let mut cond = format!("root:{name}");
        if matches!(self.at(j).t, T::P("=")) {
            let mut value = word(&self.at(j + 1).t)?;
            j += 2;
            while let (T::P("-" | "."), Some(more)) = (&self.at(j).t, word(&self.at(j + 1).t)) {
                let between = if matches!(self.at(j).t, T::P(".")) { "." } else { "-" };
                value = format!("{value}{between}{more}");
                j += 2;
            }
            cond = format!("{cond}={value}");
        }
        matches!(self.at(j).t, T::P("]")).then_some((cond, j + 1))
    }

    fn children(&mut self, mut pseudo: Option<&mut Vec<(String, Vec<Attr>)>>) -> Vec<Node> {
        let mut out = Vec::new();
        self.end_line();
        if !matches!(self.peek(), T::Indent) {
            return out;
        }
        self.bump();
        while !matches!(self.peek(), T::Dedent | T::Eof) {
            let start = self.i;
            // `in hover …`, `in card hover …`: styles while an element above this one (one
            // marked `group`, or `group="card"`) is in that state.
            let state = |t: &T| matches!(t, T::Id(k) if matches!(k.as_str(), "hover" | "active" | "focus" | "checked" | "disabled"));
            let within = match (self.peek(), &self.at(1).t, &self.at(2).t) {
                (T::Id(k), s, _) if k == "in" && state(s) => Some((String::new(), 1)),
                (T::Id(k), T::Id(g), s) if k == "in" && state(s) => Some((g.clone(), 2)),
                _ => None,
            };
            // `over top …` (bottom, left, right): while what is carried is over that half of it.
            // (`over top=4` is the style `top`, not the half.)
            let half = match (self.peek(), &self.at(1).t, &self.at(2).t) {
                (T::Id(k), T::Id(h), next)
                    if k == "over"
                        && matches!(h.as_str(), "top" | "bottom" | "left" | "right")
                        && !matches!(next, T::P("=")) =>
                {
                    Some(h.clone())
                }
                _ => None,
            };
            let rooted = self.root_cond();
            let ps = match (self.peek(), &within) {
                _ if rooted.is_some() => rooted.as_ref().map(|r| r.0.clone()),
                (_, Some((g, n))) => match &self.at(*n).t {
                    T::Id(s) => Some(format!("in:{g}:{s}")),
                    _ => None,
                },
                _ if half.is_some() => half.as_ref().map(|h| format!("over:{h}")),
                (T::Id(k), None) if PSEUDO.contains(&k.as_str()) => Some(k.clone()),
                _ => None,
            };
            if let (Some(ps), Some(list)) = (ps, pseudo.as_deref_mut()) {
                self.bump();
                if let Some((_, n)) = &rooted {
                    self.i += n - 1;
                } else if let Some((_, n)) = &within {
                    self.i += n;
                }
                if half.is_some() && rooted.is_none() {
                    self.bump();
                }
                if self.attr_ahead().is_some() {
                    let mut attrs = Vec::new();
                    while let Some((name, n)) = self.attr_ahead() {
                        let pos = self.pos();
                        self.i += n;
                        attrs.push(Attr { name, pos, val: self.attr_value() });
                    }
                    self.end_line();
                    list.push((ps, attrs));
                    continue;
                }
                self.i = start;
            }
            if let Some(n) = self.node() {
                out.push(n);
            }
            if self.i == start {
                self.bump();
            }
        }
        self.bump();
        out
    }

    /// `match subject` at the cursor (and not a name that happens to be `match`).
    fn match_ahead(&self) -> bool {
        let next = self.at(1);
        let starts_value = matches!(next.t, T::Id(_) | T::Num(_) | T::Str(_) | T::Tpl(_))
            || matches!(next.t, T::P("(" | "[" | "!" | "-"));
        self.is_kw("match") && next.sp && starts_value
    }

    /// `match subject`, then one arm per indented line: values separated by
    /// commas, or `else`. Each arm is returned as the test it stands for.
    fn match_arms<B>(&mut self, mut body: impl FnMut(&mut Self) -> B) -> Vec<(Option<Expr>, B)> {
        self.bump();
        let subject = self.expr();
        self.end_line();
        let mut arms = Vec::new();
        if !matches!(self.peek(), T::Indent) {
            self.err("H023", "`match` needs its arms indented under it");
            return arms;
        }
        self.bump();
        while !matches!(self.peek(), T::Dedent | T::Eof) {
            let start = self.i;
            if self.eat_kw("else") {
                arms.push((None, body(self)));
            } else {
                let mut cond: Option<Expr> = None;
                loop {
                    let test = Expr::Bin("==", Box::new(subject.clone()), Box::new(self.bin(1)));
                    cond = Some(match cond {
                        Some(c) => Expr::Bin("||", Box::new(c), Box::new(test)),
                        None => test,
                    });
                    if !self.eat_p(",") {
                        break;
                    }
                }
                arms.push((cond, body(self)));
            }
            if self.i == start {
                self.bump();
            }
        }
        self.bump();
        arms
    }

    fn node(&mut self) -> Option<Node> {
        let from = self.i;
        let n = self.node_raw();
        if let Some(n) = &n {
            let (kind, name) = match n {
                Node::El(el) => ("element", el.tag.as_str()),
                Node::Task(..) => ("task", ""),
                Node::Timer { every, .. } => (if *every { "every" } else { "after" }, ""),
                Node::Watch { .. } => ("watch", ""),
                Node::Shortcut { chords, .. } => ("shortcut", chords.as_str()),
                Node::Start(n) => ("start", n.as_str()),
                Node::Let(n, ..) => ("let", n.as_str()),
                Node::Route { pattern, .. } => ("route", pattern.as_str()),
                Node::If(..) => ("if", ""),
                Node::For { var, .. } => ("for", var.as_str()),
            };
            self.note(kind, name, from);
        }
        n
    }

    fn node_raw(&mut self) -> Option<Node> {
        let pos = self.pos();
        if self.match_ahead() {
            let arms = self.match_arms(|p| p.children(None));
            let mut rest: Vec<Node> = Vec::new();
            for (cond, body) in arms.into_iter().rev() {
                rest = match cond {
                    Some(c) => vec![Node::If(c, body, rest, pos)],
                    None => body,
                };
            }
            return match rest.len() {
                1 => rest.pop(),
                _ => Some(Node::If(Expr::Bool(true), rest, Vec::new(), pos)),
            };
        }
        if self.is_kw("task") && matches!(self.at(1).t, T::Nl) {
            self.bump();
            return Some(Node::Task(self.block(), pos));
        }
        if (self.is_kw("every") || self.is_kw("after")) && self.at(1).sp && !matches!(self.at(1).t, T::Nl | T::P("=")) {
            let every = self.is_kw("every");
            self.bump();
            let ms = self.expr();
            return Some(Node::Timer { every, ms, body: self.block(), pos });
        }
        // `shortcut "mod+k" openSearch`, `shortcut "mod+s" save fields`, `shortcut "escape" {open = false}`,
        // or the statements indented under it.
        if self.is_kw("shortcut") && !matches!(self.at(1).t, T::P("=" | "." | "(")) {
            self.bump();
            let example = "the keys in quotes, then what they run: shortcut \"mod+k\" openSearch";
            let chords = match self.peek().clone() {
                T::Str(s) => {
                    let at = self.pos();
                    self.bump();
                    if let Some((msg, fix)) = crate::tables::chord_error(&s) {
                        self.errs.push(Diag::new(at, "H101", &msg).fix(&fix));
                    }
                    s
                }
                _ => {
                    self.errs.push(Diag::new(pos, "H101", "`shortcut` needs its chord").fix(example));
                    self.sync();
                    return None;
                }
            };
            // (`fields` is the line's last word; alone before a block it is the word too.)
            let word = |p: &Self, k: usize| {
                matches!(&p.at(k).t, T::Id(w) if w == "fields") && matches!(p.at(k + 1).t, T::Nl | T::Eof | T::Dedent)
            };
            let mut fields = word(self, 0);
            if fields {
                self.bump();
            }
            let act = if matches!(self.peek(), T::Nl) && matches!(self.at(1).t, T::Indent) {
                Expr::Block(self.block())
            } else if matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                let d = Diag::new(pos, "H101", "a `shortcut` needs what it runs");
                self.errs.push(d.fix("an action, a call or a block: shortcut \"mod+k\" openSearch · shortcut \"mod+1\" pick(1) · shortcut \"escape\" {open = false}"));
                self.end_line();
                return None;
            } else {
                let act = self.attr_value();
                if word(self, 0) {
                    fields = true;
                    self.bump();
                }
                self.end_line();
                act
            };
            return Some(Node::Shortcut { chords, act, fields, pos });
        }
        if self.is_kw("watch") && self.at(1).sp && !matches!(self.at(1).t, T::Nl | T::P("=")) {
            self.bump();
            let on = self.expr();
            return Some(Node::Watch { on, body: self.block(), pos });
        }
        // `let p = e`, or with its type, as in logic: `let options: string[] = m.data.options ?? []`.
        if self.is_kw("let") && matches!(self.at(1).t, T::Id(_)) && matches!(self.at(2).t, T::P("=" | ":")) {
            self.bump();
            let name = self.ident("a name");
            let ty = if self.eat_p(":") { Some(self.ty()) } else { None };
            self.expect_p("=");
            let e = self.expr();
            let e = match ty {
                Some(t) => Expr::Typed(Box::new(e), t),
                None => e,
            };
            self.end_line();
            return Some(Node::Let(name, e, pos));
        }
        if self.is_kw("route") && matches!(self.at(1).t, T::Str(_)) {
            self.bump();
            let pattern = match self.bump().t {
                T::Str(s) => s,
                _ => String::new(),
            };
            let mut attrs = Vec::new();
            while let Some((name, n)) = self.attr_ahead() {
                let pos = self.pos();
                self.i += n;
                attrs.push(Attr { name, pos, val: self.attr_value() });
            }
            let body = self.children(None);
            return Some(Node::Route { pattern, attrs, body, pos });
        }
        // `try` + what it guards, then `else err` + what stands there instead when building or
        // updating it fails. It is an `if` whose test is `try$("err")`, as `trusted` in a test is an
        // `if` on `trusted$`: every pass that walks both sides of an `if` walks both of these.
        // (`view.rs` and `types.rs` read it as itself.)
        if self.is_kw("try") && matches!(self.at(1).t, T::Nl | T::Eof) {
            self.bump();
            let body = self.children(None);
            let mut name = String::new();
            let els = if self.eat_kw("else") {
                if let (T::Id(n), T::Nl | T::Eof) = (self.peek().clone(), &self.at(1).t) {
                    self.bump();
                    name = n;
                }
                self.children(None)
            } else {
                Vec::new()
            };
            if body.is_empty() {
                let d = Diag::new(pos, "H170", "`try` guards nothing: what it guards is indented under it");
                self.errs.push(d.fix("try\n  Chart rows=sales\nelse err\n  text err.words"));
            }
            let test = Expr::Call(Box::new(Expr::Id("try$".into(), pos)), vec![Expr::Str(name)]);
            return Some(Node::If(test, body, els, pos));
        }
        if self.is_kw("else") {
            let d = Diag::new(pos, "H170", "this `else` follows no `if` or `try`");
            self.errs.push(
                d.fix("put it straight after the block of the `if` or `try` it belongs to, at that line's indent"),
            );
            self.sync();
            return None;
        }
        if self.eat_kw("if") {
            let c = self.expr();
            let then = self.children(None);
            let els = if self.eat_kw("else") {
                if self.is_kw("if") {
                    self.node().into_iter().collect()
                } else {
                    self.children(None)
                }
            } else {
                Vec::new()
            };
            return Some(Node::If(c, then, els, pos));
        }
        if self.is_kw("for") && matches!(self.at(1).t, T::Id(_)) {
            self.bump();
            let var = self.ident("a name");
            let idx = if self.eat_p(",") { Some(self.ident("an index name")) } else { None };
            if !self.eat_kw("in") {
                self.err("H013", "expected `in`");
            }
            let iter = self.expr();
            // `key=`, then (for a long list) `virtual`, `virtual=32` and `sticky=`, in any order.
            let mut key = None;
            let mut virt: Option<Box<Virtual>> = None;
            let mut sticky = None;
            loop {
                let at = self.pos();
                if let Some((n, k)) = self.attr_ahead() {
                    self.i += k;
                    let v = self.attr_value();
                    match n.as_str() {
                        "key" => key = Some(v),
                        "virtual" => virt = Some(Box::new(Virtual { size: Some(v), sticky: None, pos: at })),
                        "sticky" => sticky = Some((v, at)),
                        _ => {
                            let msg = format!(
                                "a `for` line takes `key=`, `virtual` and `sticky=`, and `{n}` is none of them"
                            );
                            let d = Diag::new(at, "H218", &msg);
                            self.errs.push(d.fix(
                                "for r in rows key=r.id virtual: a style or an event goes on the element the row draws",
                            ));
                        }
                    }
                } else if self.is_kw("virtual") {
                    self.bump();
                    virt = Some(Box::new(Virtual { size: None, sticky: None, pos: at }));
                } else {
                    break;
                }
            }
            if let Some((s, at)) = sticky {
                match virt.as_mut() {
                    Some(v) => v.sticky = Some(s),
                    None => {
                        let d = Diag::new(
                            at,
                            "H216",
                            "`sticky=` says which rows of a virtual list head a group, and this `for` is not virtual",
                        );
                        self.errs.push(d.fix("for c in contacts key=c.id virtual sticky=c.head (a plain `for` draws every row: `position=sticky` on the row is enough)"));
                    }
                }
            }
            let body = self.children(None);
            return Some(Node::For { var, idx, iter, key, virt, body, pos });
        }
        let T::Id(tag) = self.peek().clone() else {
            self.err("H017", "expected a tag or a declaration");
            self.sync();
            return None;
        };
        self.bump();
        let mut el = El { tag, pos, text: None, attrs: Vec::new(), pseudo: Vec::new(), children: Vec::new() };
        while !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
            let apos = self.pos();
            if let Some((name, n)) = self.attr_ahead() {
                self.i += n;
                let val = self.attr_value();
                el.attrs.push(Attr { name, pos: apos, val });
                continue;
            }
            let lone = matches!(self.peek(), T::Id(_))
                && (self.at(1).sp || matches!(self.at(1).t, T::Nl | T::Eof))
                && !matches!(self.at(1).t, T::P("="));
            if el.text.is_none() && el.attrs.is_empty() && !(lone && NO_TEXT.contains(&el.tag.as_str())) {
                el.text = Some(self.attr_value());
            } else if lone {
                let name = self.ident("an attribute");
                el.attrs.push(Attr { name, pos: apos, val: Expr::Bool(true) });
            } else {
                let p = self.pos();
                let d = Diag::new(p, "H018", "expected `name=value`");
                self.errs.push(d.fix("a space ends a value: put an expression with operators in parentheses"));
                self.sync();
                return Some(Node::El(el));
            }
        }
        let mut pseudo = Vec::new();
        el.children = self.children(Some(&mut pseudo));
        el.pseudo = pseudo;
        Some(Node::El(el))
    }
}

/// `webhook.once(id)`, which may have a block under it.
fn once_call(e: &Expr) -> bool {
    matches!(e, Expr::Call(c, args) if args.len() == 1
        && matches!(&**c, Expr::Member(o, m, _) if m == "once" && matches!(&**o, Expr::Id(n, _) if n == "webhook")))
}

/// `lock(name, …)`, which has a block under it.
fn lock_call(e: &Expr) -> bool {
    matches!(e, Expr::Call(c, args) if !args.is_empty() && matches!(&**c, Expr::Id(n, _) if n == "lock"))
}
