//! The runtime dialect: Mote's own runtime (`runtime/*.mote`) is written in
//! Mote's logic syntax with the host within reach, and compiled here to the
//! JavaScript a page (or the back end) carries.
//!
//! A runtime file:
//!
//! ```text
//! host document, queueMicrotask        names of the host this file touches
//! short observers o, sources s         field names that ship short: `.observers` is written `.o`
//! part core                            a section: emitted only when a program needs it
//!   let current as cur = none          `as` is the name it ships under (what compiled pages call)
//!   fn signal(v) as S
//!     …
//! part D needs core                    what must come with it; `uses X` names a part it
//!   fn derive(f) as D                  reaches into that whoever asks for it also asks for
//! ```
//!
//! The logic is Mote's (`let`, `if`/`else`, `for x in xs`, `while`, `match`,
//! `return`, `x => e`, templates, `none`, strict `==`), and adds what a
//! runtime needs and a page does not: `new X(…)`, `typeof`, `in`,
//! `instanceof`, `delete`, the bit operators, `**`, `try`/`catch`/`finally`,
//! `throw`, `wait e` (a fn that waits is async), fns inside fns, a lambda
//! whose body is a block (`=>` at the end of a line, the block indented under
//! it), `for i in 0..n` (`..=` to include the end, `by -1` to step), `for
//! wait x in stream`, destructuring in `let`, parameters and `for`, default
//! and rest parameters, `get`/`set` fields in an object, computed keys.
//! Comparing with `none` is loose (`x == none` is true of both of
//! JavaScript's nothings); `undefined` is there by name.
//!
//! Nothing here is typed. Names are checked: a name is a local, something a
//! part declares, or a host name the file says it uses. Locals ship under
//! short names; what a part declares ships under its own name or its `as`.

use std::collections::{BTreeSet, HashMap, HashSet};

// ---- tokens ----

#[derive(Clone, Debug, PartialEq)]
enum T {
    Id(String),
    Num(String),
    Str(String),
    Tpl(Vec<TP>),
    P(&'static str),
    Nl,
    Indent,
    Dedent,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
enum TP {
    Text(String),
    Code(Vec<Tok>),
}

#[derive(Clone, Debug, PartialEq)]
struct Tok {
    t: T,
    line: u32,
}

const PUNCT: &[&str] = &[
    ">>>=", "...", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "..=", "=>", "==", "!=", "<=", ">=", "&&", "||",
    "??", "?.", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "**", "<<", ">>", "..", "(", ")", "[", "]", "{", "}",
    ",", ".", ":", ";", "?", "!", "+", "-", "*", "/", "%", "<", ">", "=", "&", "|", "^", "~",
];

fn id_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}
fn id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// One layout: the brackets open in it and the indentation of its blocks. A
/// lambda's block opens a layout of its own inside whatever brackets it is in.
struct Frame {
    depth: u32,
    indents: Vec<u32>,
}

/// Where a `${…}` hole that starts at `i` (just past the `{`) ends: the index of its `}`.
fn hole_end(c: &[char], mut i: usize) -> usize {
    let mut depth = 1;
    while i < c.len() {
        match c[i] {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            '"' | '\'' => {
                let q = c[i];
                i += 1;
                while i < c.len() && c[i] != q && c[i] != '\n' {
                    if c[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            '`' => {
                i += 1;
                while i < c.len() && c[i] != '`' {
                    if c[i] == '\\' {
                        i += 1;
                    } else if c[i] == '$' && c.get(i + 1) == Some(&'{') {
                        i = hole_end(c, i + 2);
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    i
}

fn escape(c: &[char], i: &mut usize, s: &mut String) {
    let e = c[*i];
    *i += 1;
    let hex = |c: &[char], from: usize, n: usize| -> Option<char> {
        let t: String = c.get(from..from + n)?.iter().collect();
        char::from_u32(u32::from_str_radix(&t, 16).ok()?)
    };
    match e {
        'n' => s.push('\n'),
        't' => s.push('\t'),
        'r' => s.push('\r'),
        '0' => s.push('\0'),
        'b' => s.push('\u{8}'),
        'f' => s.push('\u{c}'),
        'v' => s.push('\u{b}'),
        'x' => match hex(c, *i, 2) {
            Some(ch) => {
                s.push(ch);
                *i += 2;
            }
            None => s.push('x'),
        },
        'u' if c.get(*i) == Some(&'{') => {
            let mut j = *i + 1;
            while j < c.len() && c[j] != '}' {
                j += 1;
            }
            if let Some(ch) = hex(c, *i + 1, j - *i - 1) {
                s.push(ch);
            }
            *i = j + 1;
        }
        'u' => match hex(c, *i, 4) {
            Some(ch) => {
                s.push(ch);
                *i += 4;
            }
            None => s.push('u'),
        },
        o => s.push(o),
    }
}

fn lex(src: &str, line0: u32, nested: bool, errs: &mut Vec<(u32, String)>) -> Vec<Tok> {
    let c: Vec<char> = src.chars().collect();
    let (mut i, mut line) = (0usize, line0);
    let mut frames = vec![Frame { depth: if nested { 1 } else { 0 }, indents: vec![0] }];
    let mut bol = !nested;
    // The indentation of the line being read.
    let mut line_indent = 0u32;
    let mut out: Vec<Tok> = Vec::new();
    while i < c.len() {
        if bol {
            let (mut n, mut j) = (0u32, i);
            while j < c.len() && (c[j] == ' ' || c[j] == '\t' || c[j] == '\r') {
                if c[j] == '\t' {
                    errs.push((line, "tab in indentation: indent with spaces".into()));
                }
                n += 1;
                j += 1;
            }
            if j >= c.len() {
                break;
            }
            if c[j] == '\n' || (c[j] == '/' && c.get(j + 1) == Some(&'/')) {
                while j < c.len() && c[j] != '\n' {
                    j += 1;
                }
                i = j + 1;
                line += 1;
                continue;
            }
            i = j;
            line_indent = n;
            // A line at or left of where a lambda's block began ends that block.
            while frames.len() > 1 && n <= frames.last().unwrap().indents[0] {
                let f = frames.pop().unwrap();
                if f.indents.len() == 1 && matches!(out.last().map(|t| &t.t), Some(T::Nl)) {
                    out.pop();
                }
                for _ in 1..f.indents.len() {
                    out.push(Tok { t: T::Dedent, line });
                }
                if frames.last().unwrap().depth == 0 && !matches!(out.last().map(|t| &t.t), Some(T::Nl)) {
                    out.push(Tok { t: T::Nl, line });
                }
            }
            bol = false;
            let f = frames.last_mut().unwrap();
            if f.depth == 0 {
                if n > *f.indents.last().unwrap() {
                    f.indents.push(n);
                    out.push(Tok { t: T::Indent, line });
                } else {
                    while n < *f.indents.last().unwrap() {
                        f.indents.pop();
                        out.push(Tok { t: T::Dedent, line });
                    }
                    if n != *f.indents.last().unwrap() {
                        errs.push((line, "indentation matches no enclosing block".into()));
                        f.indents.push(n);
                    }
                }
            }
            continue;
        }
        let ch = c[i];
        if ch == '\n' {
            if frames.last().unwrap().depth == 0 {
                if !matches!(out.last().map(|t| &t.t), Some(T::Nl) | None) {
                    out.push(Tok { t: T::Nl, line });
                }
                bol = true;
            } else if !nested {
                // Inside brackets a line end is space, but a lambda's block
                // may still end on the next line: look at its indentation.
                let (mut n, mut j) = (0u32, i + 1);
                while j < c.len() && (c[j] == ' ' || c[j] == '\r') {
                    n += 1;
                    j += 1;
                }
                if j < c.len() && c[j] != '\n' && !(c[j] == '/' && c.get(j + 1) == Some(&'/')) {
                    line_indent = n;
                }
            }
            i += 1;
            line += 1;
            continue;
        }
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let (l0, start) = (line, i);
        let t = if ch == 'r' && c.get(i + 1) == Some(&'#') && c.get(i + 2) == Some(&'"') {
            // r#"…"#: raw, and it may hold quotes and line ends (a pattern, a shader).
            i += 3;
            let mut s = String::new();
            let mut closed = false;
            while i < c.len() {
                if c[i] == '"' && c.get(i + 1) == Some(&'#') {
                    closed = true;
                    i += 2;
                    break;
                }
                if c[i] == '\n' {
                    line += 1;
                }
                s.push(c[i]);
                i += 1;
            }
            if !closed {
                errs.push((l0, "string is not closed".into()));
            }
            T::Str(s)
        } else if ch == 'r' && c.get(i + 1) == Some(&'"') {
            i += 2;
            let mut s = String::new();
            let mut closed = false;
            while i < c.len() && c[i] != '\n' {
                if c[i] == '"' {
                    closed = true;
                    i += 1;
                    break;
                }
                s.push(c[i]);
                i += 1;
            }
            if !closed {
                errs.push((l0, "string is not closed".into()));
            }
            T::Str(s)
        } else if id_start(ch) {
            while i < c.len() && id_char(c[i]) {
                i += 1;
            }
            T::Id(c[start..i].iter().collect())
        } else if ch.is_ascii_digit() {
            if ch == '0' && matches!(c.get(i + 1), Some('x' | 'X' | 'b' | 'B' | 'o' | 'O')) {
                i += 2;
                while i < c.len() && c[i].is_ascii_hexdigit() {
                    i += 1;
                }
            } else {
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1;
                }
                if c.get(i) == Some(&'.') && c.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
                    i += 1;
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                if matches!(c.get(i), Some('e' | 'E')) {
                    let mut j = i + 1;
                    if matches!(c.get(j), Some('+' | '-')) {
                        j += 1;
                    }
                    if c.get(j).is_some_and(|d| d.is_ascii_digit()) {
                        while j < c.len() && c[j].is_ascii_digit() {
                            j += 1;
                        }
                        i = j;
                    }
                }
            }
            // `12n`: a whole number of any size.
            if c.get(i) == Some(&'n') && !c.get(i + 1).is_some_and(|d| id_char(*d)) {
                i += 1;
            }
            T::Num(c[start..i].iter().collect())
        } else if ch == '"' || ch == '\'' {
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < c.len() {
                let d = c[i];
                i += 1;
                if d == ch {
                    closed = true;
                    break;
                }
                if d == '\n' {
                    break;
                }
                if d == '\\' && i < c.len() {
                    escape(&c, &mut i, &mut s);
                } else {
                    s.push(d);
                }
            }
            if !closed {
                errs.push((l0, "string is not closed".into()));
            }
            T::Str(s)
        } else if ch == '`' {
            i += 1;
            let mut parts = Vec::new();
            let mut s = String::new();
            let mut closed = false;
            while i < c.len() {
                let d = c[i];
                if d == '`' {
                    i += 1;
                    closed = true;
                    break;
                }
                if d == '\\' && i + 1 < c.len() {
                    i += 1;
                    escape(&c, &mut i, &mut s);
                    continue;
                }
                if d == '$' && c.get(i + 1) == Some(&'{') {
                    if !s.is_empty() {
                        parts.push(TP::Text(std::mem::take(&mut s)));
                    }
                    let end = hole_end(&c, i + 2);
                    let code: String = c[i + 2..end.min(c.len())].iter().collect();
                    line += code.matches('\n').count() as u32;
                    parts.push(TP::Code(lex(&code, line, true, errs)));
                    i = end + 1;
                    continue;
                }
                if d == '\n' {
                    line += 1;
                }
                s.push(d);
                i += 1;
            }
            if !closed {
                errs.push((l0, "template string is not closed".into()));
            }
            if !s.is_empty() {
                parts.push(TP::Text(s));
            }
            T::Tpl(parts)
        } else if let Some(p) = PUNCT.iter().find(|p| {
            let pc: Vec<char> = p.chars().collect();
            c[i..].starts_with(&pc)
        }) {
            i += p.len();
            let f = frames.last_mut().unwrap();
            match *p {
                "(" | "[" | "{" => f.depth += 1,
                ")" | "]" | "}" if f.depth > 0 => f.depth -= 1,
                _ => {}
            }
            T::P(p)
        } else {
            errs.push((l0, format!("unexpected character `{ch}`")));
            i += 1;
            continue;
        };
        let arrow = t == T::P("=>");
        out.push(Tok { t, line: l0 });
        if arrow && !nested {
            // `=>` at the end of a line: its block is indented under this line.
            let mut j = i;
            while j < c.len() && (c[j] == ' ' || c[j] == '\r') {
                j += 1;
            }
            if j >= c.len() || c[j] == '\n' || (c[j] == '/' && c.get(j + 1) == Some(&'/')) {
                frames.push(Frame { depth: 0, indents: vec![line_indent] });
            }
        }
    }
    if !nested {
        if !matches!(out.last().map(|t| &t.t), Some(T::Nl) | None) {
            out.push(Tok { t: T::Nl, line });
        }
        while let Some(f) = frames.pop() {
            for _ in 1..f.indents.len() {
                out.push(Tok { t: T::Dedent, line });
            }
            if !frames.is_empty() && !matches!(out.last().map(|t| &t.t), Some(T::Nl)) {
                out.push(Tok { t: T::Nl, line });
            }
        }
    }
    out.push(Tok { t: T::Eof, line });
    out
}

// ---- the tree ----

#[derive(Clone, Debug)]
enum Pat {
    Name(String, u32),
    Arr(Vec<Pat>),
    /// Key and what it is bound to; a key of "..." is the rest.
    Obj(Vec<(String, Pat)>),
    Def(Box<Pat>, Box<E>),
    Rest(Box<Pat>),
}

#[derive(Clone, Debug)]
enum TE {
    Text(String),
    Code(E),
}

#[derive(Clone, Debug)]
enum Key {
    Name(String),
    Str(String),
    Computed(E),
}

#[derive(Clone, Debug)]
enum Prop {
    Field(Key, E),
    Short(String, u32),
    Spread(E),
    Get(Key, Body),
    Set(Key, Pat, Body),
}

#[derive(Clone, Debug)]
enum Body {
    Expr(Box<E>),
    Block(Vec<S>),
}

#[derive(Clone, Debug)]
enum E {
    Num(String),
    Str(String),
    Tpl(Vec<TE>),
    Bool(bool),
    Null,
    Id(String, u32),
    Member(Box<E>, String, bool),
    Index(Box<E>, Box<E>, bool),
    Call(Box<E>, Vec<E>, bool),
    New(Box<E>, Vec<E>),
    /// Parameters, body, and whether it is `async` by its own word (a `wait` inside makes it so too).
    Fn(Vec<Pat>, Body, bool),
    Unary(&'static str, Box<E>),
    Bin(&'static str, Box<E>, Box<E>),
    Cond(Box<E>, Box<E>, Box<E>),
    Array(Vec<E>),
    Object(Vec<Prop>),
    Spread(Box<E>),
}

#[derive(Clone, Debug)]
enum S {
    Let(Pat, Option<E>),
    Assign(E, &'static str, E),
    Expr(E),
    If(E, Vec<S>, Option<Vec<S>>),
    /// How it goes over the value: 0 its items, 1 its items as they arrive (`for wait`), 2 its keys (`for key`).
    ForOf(Pat, E, Vec<S>, u8),
    ForRange {
        var: String,
        line: u32,
        from: E,
        to: E,
        incl: bool,
        by: Option<E>,
        body: Vec<S>,
    },
    While(E, Vec<S>),
    Return(Option<E>),
    Break,
    Continue,
    Throw(E),
    Try(Vec<S>, Option<(Option<Pat>, Vec<S>)>, Option<Vec<S>>),
    Fn(String, u32, Vec<Pat>, Body, bool),
    Block(Vec<S>),
}

struct PartSrc {
    name: String,
    line: u32,
    needs: Vec<String>,
    uses: Vec<String>,
    body: Vec<S>,
    /// What a declared name ships as (`as`).
    alias: HashMap<String, String>,
}

struct FileSrc {
    hosts: HashSet<String>,
    short: HashMap<String, String>,
    parts: Vec<PartSrc>,
}

// ---- parsing ----

/// Binary operators and how tightly they bind (JavaScript's own order).
const BIN: &[(&str, u8)] = &[
    ("??", 1),
    ("||", 2),
    ("&&", 3),
    ("|", 4),
    ("^", 5),
    ("&", 6),
    ("==", 7),
    ("!=", 7),
    ("<", 8),
    ("<=", 8),
    (">", 8),
    (">=", 8),
    ("in", 8),
    ("instanceof", 8),
    ("<<", 9),
    (">>", 9),
    (">>>", 9),
    ("+", 10),
    ("-", 10),
    ("*", 11),
    ("/", 11),
    ("%", 11),
    ("**", 12),
];
const ASSIGN: &[&str] =
    &["=", "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=", "&&=", "||=", "??="];

struct Parser {
    t: Vec<Tok>,
    i: usize,
    errs: Vec<(u32, String)>,
    /// `for x in …`: an `in` here is the loop's, not an operator.
    no_in: u32,
    tmp: u32,
    /// Inside a list, an object or arguments, where a line end may stand for a comma: there a
    /// line that starts with `-`, `+`, `(` or `[` starts the next item and does not go on with
    /// the one above.
    rows: u32,
}

impl Parser {
    fn at(&self, k: usize) -> &Tok {
        &self.t[(self.i + k).min(self.t.len() - 1)]
    }
    fn peek(&self) -> &T {
        &self.at(0).t
    }
    fn line(&self) -> u32 {
        self.at(0).line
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
            self.err(&format!("expected `{p}`"));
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
    fn err(&mut self, msg: &str) {
        let l = self.line();
        // One complaint a line: what follows a mistake is mostly noise.
        if self.errs.last().map(|e| e.0) != Some(l) {
            self.errs.push((l, msg.to_string()));
        }
    }
    fn ident(&mut self, what: &str) -> String {
        if let T::Id(s) = self.peek().clone() {
            self.bump();
            s
        } else {
            self.err(&format!("expected {what}"));
            String::new()
        }
    }
    fn sync(&mut self) {
        while !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
            self.bump();
        }
    }
    /// The end of a statement: the line's end, a `;`, or whatever closes what it is inside.
    fn end_stmt(&mut self) {
        match self.peek() {
            T::Nl => {
                self.bump();
            }
            T::P(";") => {
                self.bump();
                if matches!(self.peek(), T::Nl) {
                    self.bump();
                }
            }
            T::Eof | T::Dedent | T::P(")" | "]" | "}" | ",") => {}
            T::Id(k) if k == "else" => {}
            _ => {
                self.err("expected the end of the line");
                self.sync();
                if matches!(self.peek(), T::Nl) {
                    self.bump();
                }
            }
        }
    }

    fn file(&mut self) -> FileSrc {
        let mut f = FileSrc { hosts: HashSet::new(), short: HashMap::new(), parts: Vec::new() };
        while !matches!(self.peek(), T::Eof) {
            let start = self.i;
            if self.eat_kw("host") {
                loop {
                    let n = self.ident("a host name");
                    f.hosts.insert(n);
                    if !self.eat_p(",") {
                        break;
                    }
                }
                self.end_stmt();
            } else if self.eat_kw("short") {
                loop {
                    let long = self.ident("a field's name");
                    let short = match self.peek().clone() {
                        T::Id(s) => {
                            self.bump();
                            s
                        }
                        _ => {
                            self.err("expected the short name");
                            String::new()
                        }
                    };
                    // A name the host uses too would be rewritten where the host reads it
                    // (`{attributes: true}` handed to an observer). (`value` is let through: it is
                    // the signal's, in files that read no field's value.)
                    const HOSTS: &[&str] = &[
                        "children",
                        "length",
                        "name",
                        "type",
                        "id",
                        "data",
                        "style",
                        "target",
                        "key",
                        "width",
                        "height",
                        "attributes",
                        "childList",
                        "subtree",
                        "characterData",
                        "status",
                        "body",
                        "headers",
                        "method",
                        "url",
                        "message",
                        "src",
                        "href",
                        "passive",
                        "capture",
                        "once",
                        "bubbles",
                    ];
                    if HOSTS.contains(&long.as_str()) && long != short {
                        self.err(&format!("`{long}` is a name the host uses: a `short` for it would rewrite the host's own field. Pick another name"));
                    }
                    f.short.insert(long, short);
                    if !self.eat_p(",") {
                        break;
                    }
                }
                self.end_stmt();
            } else if self.eat_kw("part") {
                let line = self.line();
                let name = self.ident("the part's name");
                let (mut needs, mut uses) = (Vec::new(), Vec::new());
                let mut to = 0;
                while let T::Id(w) = self.peek().clone() {
                    self.bump();
                    match w.as_str() {
                        "needs" => to = 1,
                        "uses" => to = 2,
                        _ if to == 1 => needs.push(w),
                        _ if to == 2 => uses.push(w),
                        _ => self.err("expected `needs` or `uses`"),
                    }
                }
                let mut alias = HashMap::new();
                let body = self.block(Some(&mut alias));
                f.parts.push(PartSrc { name, line, needs, uses, body, alias });
            } else {
                self.err("expected `part`, `host` or `short`");
                self.sync();
                self.bump();
            }
            if self.i == start {
                self.bump();
            }
        }
        f
    }

    /// The indented block under the line that just ended.
    fn block(&mut self, mut alias: Option<&mut HashMap<String, String>>) -> Vec<S> {
        let mut out = Vec::new();
        if matches!(self.peek(), T::Nl) {
            self.bump();
        }
        if !matches!(self.peek(), T::Indent) {
            return out;
        }
        self.bump();
        while !matches!(self.peek(), T::Dedent | T::Eof) {
            let start = self.i;
            self.stmt(&mut out, alias.as_deref_mut());
            if self.i == start {
                self.bump();
            }
        }
        self.bump();
        out
    }

    /// A block under this line, or one statement on it.
    fn block_or_inline(&mut self) -> Vec<S> {
        if matches!(self.peek(), T::Nl) {
            self.block(None)
        } else {
            let mut out = Vec::new();
            self.stmt(&mut out, None);
            out
        }
    }

    /// `default`: whether an `=` after it is its default (in a `let` the `=` is the `let`'s).
    fn pattern(&mut self, default: bool) -> Pat {
        let line = self.line();
        let p = if self.eat_p("...") {
            return Pat::Rest(Box::new(self.pattern(false)));
        } else if self.eat_p("[") {
            let mut ps = Vec::new();
            while !self.is_p("]") && !matches!(self.peek(), T::Eof) {
                ps.push(self.pattern(true));
                if !self.eat_p(",") {
                    break;
                }
            }
            self.expect_p("]");
            Pat::Arr(ps)
        } else if self.eat_p("{") {
            let mut fs = Vec::new();
            while !self.is_p("}") && !matches!(self.peek(), T::Eof) {
                if self.eat_p("...") {
                    fs.push(("...".to_string(), self.pattern(false)));
                } else {
                    let kl = self.line();
                    let k = match self.bump().t {
                        T::Id(k) | T::Str(k) => k,
                        _ => {
                            self.err("expected a field name");
                            break;
                        }
                    };
                    let p = if self.eat_p(":") {
                        self.pattern(true)
                    } else if self.eat_p("=") {
                        Pat::Def(Box::new(Pat::Name(k.clone(), kl)), Box::new(self.expr()))
                    } else {
                        Pat::Name(k.clone(), kl)
                    };
                    fs.push((k, p));
                }
                if !self.eat_p(",") {
                    break;
                }
            }
            self.expect_p("}");
            Pat::Obj(fs)
        } else {
            Pat::Name(self.ident("a name"), line)
        };
        if default && self.eat_p("=") {
            return Pat::Def(Box::new(p), Box::new(self.expr()));
        }
        p
    }

    fn params(&mut self) -> Vec<Pat> {
        let mut ps = Vec::new();
        self.expect_p("(");
        while !self.is_p(")") && !matches!(self.peek(), T::Eof) {
            ps.push(self.pattern(true));
            if !self.eat_p(",") {
                break;
            }
        }
        self.expect_p(")");
        ps
    }

    /// What follows `=>` or a fn's head: a block under the line, or a value, or one statement.
    fn fn_body(&mut self) -> Body {
        if matches!(self.peek(), T::Nl) && matches!(self.at(1).t, T::Indent) {
            return Body::Block(self.block(None));
        }
        if matches!(self.peek(), T::Nl | T::Eof | T::Dedent | T::P(")" | "]" | "}" | ",")) {
            return Body::Block(Vec::new());
        }
        for k in ["return", "if", "throw", "for", "while", "try", "let"] {
            if self.is_kw(k) {
                let mut out = Vec::new();
                self.stmt(&mut out, None);
                return Body::Block(out);
            }
        }
        let e = self.expr();
        if let T::P(p) = self.peek() {
            if let Some(op) = ASSIGN.iter().find(|a| *a == p).copied() {
                self.bump();
                let v = self.expr();
                return Body::Block(vec![S::Assign(e, op, v)]);
            }
        }
        Body::Expr(Box::new(e))
    }

    fn stmt(&mut self, out: &mut Vec<S>, alias: Option<&mut HashMap<String, String>>) {
        let line = self.line();
        if self.is_kw("let") && !matches!(self.at(1).t, T::P("=" | "." | "(")) {
            self.bump();
            let p = self.pattern(false);
            if let (Some(al), true) = (alias, self.is_kw("as")) {
                self.bump();
                let short = self.ident("the name it ships as");
                if let Pat::Name(n, _) = &p {
                    al.insert(n.clone(), short);
                }
            }
            let e = if self.eat_p("=") { Some(self.expr()) } else { None };
            self.end_stmt();
            out.push(S::Let(p, e));
            return;
        }
        let asynch =
            self.is_kw("async") && matches!(&self.at(1).t, T::Id(k) if k == "fn") && matches!(self.at(2).t, T::Id(_));
        if asynch {
            self.bump();
        }
        if self.is_kw("fn") && matches!(self.at(1).t, T::Id(_)) {
            self.bump();
            let name = self.ident("a name");
            let ps = self.params();
            if let (Some(al), true) = (alias, self.is_kw("as")) {
                self.bump();
                let short = self.ident("the name it ships as");
                al.insert(name.clone(), short);
            }
            let body = if self.eat_p("=") {
                let e = self.expr();
                self.end_stmt();
                Body::Expr(Box::new(e))
            } else {
                Body::Block(self.block(None))
            };
            out.push(S::Fn(name, line, ps, body, asynch));
            return;
        }
        if self.is_kw("match") && !matches!(self.at(1).t, T::P("=" | "." | "(" | ")" | ",") | T::Nl) {
            self.bump();
            let subject = self.expr();
            if matches!(self.peek(), T::Nl) {
                self.bump();
            }
            // A subject that is more than a name is worked out once.
            let (subject, pre) = match &subject {
                E::Id(..) => (subject, None),
                _ => {
                    self.tmp += 1;
                    let n = format!("match${}", self.tmp);
                    (E::Id(n.clone(), line), Some(S::Let(Pat::Name(n, line), Some(subject))))
                }
            };
            let mut arms: Vec<(Option<E>, Vec<S>)> = Vec::new();
            if matches!(self.peek(), T::Indent) {
                self.bump();
                while !matches!(self.peek(), T::Dedent | T::Eof) {
                    let start = self.i;
                    if self.eat_kw("else") {
                        arms.push((None, self.block_or_inline()));
                    } else {
                        let mut cond: Option<E> = None;
                        loop {
                            let test = E::Bin("==", Box::new(subject.clone()), Box::new(self.bin(1)));
                            cond = Some(match cond {
                                Some(c) => E::Bin("||", Box::new(c), Box::new(test)),
                                None => test,
                            });
                            if !self.eat_p(",") {
                                break;
                            }
                        }
                        arms.push((cond, self.block_or_inline()));
                    }
                    if self.i == start {
                        self.bump();
                    }
                }
                self.bump();
            } else {
                self.err("`match` needs its arms indented under it");
            }
            let mut rest: Option<Vec<S>> = None;
            for (cond, body) in arms.into_iter().rev() {
                rest = Some(match cond {
                    Some(c) => vec![S::If(c, body, rest)],
                    None => body,
                });
            }
            let mut all: Vec<S> = pre.into_iter().collect();
            all.extend(rest.unwrap_or_default());
            out.push(if all.len() == 1 { all.pop().unwrap() } else { S::Block(all) });
            return;
        }
        if self.eat_kw("if") {
            let c = self.expr();
            let then = self.block_or_inline();
            let els = if self.eat_kw("else") {
                Some(if self.is_kw("if") {
                    let mut o = Vec::new();
                    self.stmt(&mut o, None);
                    o
                } else {
                    self.block_or_inline()
                })
            } else {
                None
            };
            out.push(S::If(c, then, els));
            return;
        }
        if self.is_kw("for") && !matches!(self.at(1).t, T::P("=" | "." | "(")) {
            self.bump();
            let over = |p: &Self, w: &str| p.is_kw(w) && matches!(&p.at(1).t, T::Id(k) if k != "in");
            let wait = if over(self, "wait") {
                1
            } else if over(self, "key") {
                2
            } else {
                0
            };
            if wait > 0 {
                self.bump();
            }
            let p = self.pattern(false);
            if !self.eat_kw("in") {
                self.err("expected `in`");
            }
            let from = self.expr();
            if self.is_p("..") || self.is_p("..=") {
                let incl = self.is_p("..=");
                self.bump();
                let to = self.expr();
                let by = if self.eat_kw("by") { Some(self.expr()) } else { None };
                let (var, line) = match p {
                    Pat::Name(n, l) => (n, l),
                    _ => {
                        self.err("a range counts with one name");
                        (String::new(), line)
                    }
                };
                let body = self.block(None);
                out.push(S::ForRange { var, line, from, to, incl, by, body });
            } else {
                let body = self.block(None);
                out.push(S::ForOf(p, from, body, wait));
            }
            return;
        }
        if self.is_kw("while") && !matches!(self.at(1).t, T::P("=" | ".")) {
            self.bump();
            let c = self.expr();
            let body = self.block(None);
            out.push(S::While(c, body));
            return;
        }
        if self.is_kw("try") && matches!(self.at(1).t, T::Nl) {
            self.bump();
            let body = self.block(None);
            let catch = if self.eat_kw("catch") {
                let p = if matches!(self.peek(), T::Nl) { None } else { Some(self.pattern(false)) };
                Some((p, self.block(None)))
            } else {
                None
            };
            let fin = if self.is_kw("finally") && matches!(self.at(1).t, T::Nl) {
                self.bump();
                Some(self.block(None))
            } else {
                None
            };
            if catch.is_none() && fin.is_none() {
                self.err("`try` needs a `catch` or a `finally`");
            }
            out.push(S::Try(body, catch, fin));
            return;
        }
        if self.is_kw("return") && !matches!(self.at(1).t, T::P("=" | ".")) {
            self.bump();
            let e = if matches!(self.peek(), T::Nl | T::Eof | T::Dedent | T::P(";" | ")" | "]" | "}" | ","))
                || self.is_kw("else")
            {
                None
            } else {
                Some(self.expr())
            };
            self.end_stmt();
            out.push(S::Return(e));
            return;
        }
        if self.is_kw("throw") && !matches!(self.at(1).t, T::P("=" | ".")) {
            self.bump();
            let e = self.expr();
            self.end_stmt();
            out.push(S::Throw(e));
            return;
        }
        if self.is_kw("break") && !matches!(self.at(1).t, T::P("=" | ".")) {
            self.bump();
            self.end_stmt();
            out.push(S::Break);
            return;
        }
        if self.is_kw("continue") && !matches!(self.at(1).t, T::P("=" | ".")) {
            self.bump();
            self.end_stmt();
            out.push(S::Continue);
            return;
        }
        let e = self.expr();
        let op = match self.peek() {
            T::P(p) => ASSIGN.iter().find(|a| *a == p).copied(),
            _ => None,
        };
        let s = if let Some(op) = op {
            self.bump();
            let v = self.expr();
            S::Assign(e, op, v)
        } else {
            S::Expr(e)
        };
        self.end_stmt();
        out.push(s);
    }

    fn expr(&mut self) -> E {
        if let Some(l) = self.lambda() {
            return l;
        }
        let c = self.bin(1);
        if self.eat_p("?") {
            let saved = std::mem::take(&mut self.no_in);
            let a = self.expr();
            self.no_in = saved;
            self.expect_p(":");
            let b = self.expr();
            return E::Cond(Box::new(c), Box::new(a), Box::new(b));
        }
        c
    }

    fn lambda(&mut self) -> Option<E> {
        if self.is_kw("async") && matches!(self.at(1).t, T::Id(_) | T::P("(")) {
            let save = self.i;
            self.bump();
            match self.lambda() {
                Some(E::Fn(ps, body, _)) => return Some(E::Fn(ps, body, true)),
                _ => self.i = save,
            }
        }
        if let (T::Id(a), T::P("=>")) = (self.peek().clone(), &self.at(1).t) {
            let line = self.line();
            self.i += 2;
            let saved = std::mem::take(&mut self.no_in);
            let body = self.fn_body();
            self.no_in = saved;
            return Some(E::Fn(vec![Pat::Name(a, line)], body, false));
        }
        if !self.is_p("(") {
            return None;
        }
        let (mut k, mut d) = (1, 1);
        while d > 0 {
            match &self.at(k).t {
                T::P("(" | "[" | "{") => d += 1,
                T::P(")" | "]" | "}") => d -= 1,
                T::Eof | T::Nl => return None,
                _ => {}
            }
            k += 1;
        }
        if !matches!(self.at(k).t, T::P("=>")) {
            return None;
        }
        let saved = std::mem::take(&mut self.no_in);
        let ps = self.params();
        self.bump();
        let body = self.fn_body();
        self.no_in = saved;
        Some(E::Fn(ps, body, false))
    }

    /// Whether the token at the cursor starts a line inside a list.
    fn new_row(&self) -> bool {
        self.rows > 0 && self.i > 0 && self.t[self.i - 1].line < self.line()
    }

    fn bin(&mut self, min: u8) -> E {
        let mut l = self.unary();
        loop {
            if (self.is_p("-") || self.is_p("+")) && self.new_row() {
                return l;
            }
            let op = match self.peek() {
                T::P(p) => BIN.iter().find(|(o, pr)| o == p && *pr >= min).copied(),
                T::Id(k) if (k == "in" && self.no_in == 0) || k == "instanceof" => {
                    BIN.iter().find(|(o, pr)| o == k && *pr >= min).copied()
                }
                _ => None,
            };
            let Some((op, pr)) = op else { return l };
            self.bump();
            // `**` groups from the right.
            let r = self.bin(if op == "**" { pr } else { pr + 1 });
            l = E::Bin(op, Box::new(l), Box::new(r));
        }
    }

    fn unary(&mut self) -> E {
        for op in ["!", "-", "+", "~"] {
            if self.eat_p(op) {
                return E::Unary(op, Box::new(self.unary()));
            }
        }
        for op in ["typeof", "delete", "wait"] {
            // A word of these is the operator when a value follows it.
            let value = matches!(
                self.at(1).t,
                T::Id(_) | T::Num(_) | T::Str(_) | T::Tpl(_) | T::P("(" | "[" | "{" | "!" | "-")
            );
            if self.is_kw(op) && value {
                self.bump();
                return E::Unary(op, Box::new(self.unary()));
            }
        }
        self.postfix()
    }

    fn postfix(&mut self) -> E {
        let mut e = self.primary();
        loop {
            if self.is_p(".") || self.is_p("?.") {
                let opt = self.is_p("?.");
                self.bump();
                if opt && self.eat_p("(") {
                    let args = self.list(")");
                    e = E::Call(Box::new(e), args, true);
                } else if opt && self.eat_p("[") {
                    let ix = self.in_brackets();
                    e = E::Index(Box::new(e), Box::new(ix), true);
                } else {
                    let name = self.ident("a field name");
                    e = E::Member(Box::new(e), name, opt);
                }
            } else if (self.is_p("(") || self.is_p("[")) && self.new_row() {
                return e;
            } else if self.eat_p("(") {
                let args = self.list(")");
                e = E::Call(Box::new(e), args, false);
            } else if self.eat_p("[") {
                let ix = self.in_brackets();
                e = E::Index(Box::new(e), Box::new(ix), false);
            } else {
                return e;
            }
        }
    }

    fn in_brackets(&mut self) -> E {
        let saved = std::mem::take(&mut self.no_in);
        let e = self.expr();
        self.no_in = saved;
        self.expect_p("]");
        e
    }

    /// Values up to `close`, separated by commas or by line ends.
    fn list(&mut self, close: &'static str) -> Vec<E> {
        let saved = std::mem::take(&mut self.no_in);
        let rows = std::mem::replace(&mut self.rows, 1);
        let mut xs = Vec::new();
        while !self.is_p(close) && !matches!(self.peek(), T::Eof) {
            let line = self.line();
            if self.eat_p("...") {
                xs.push(E::Spread(Box::new(self.expr())));
            } else {
                xs.push(self.expr());
            }
            if !self.eat_p(",") && self.line() == line {
                break;
            }
        }
        self.expect_p(close);
        self.no_in = saved;
        self.rows = rows;
        xs
    }

    fn key(&mut self) -> Option<Key> {
        match self.peek().clone() {
            T::Id(k) => {
                self.bump();
                Some(Key::Name(k))
            }
            T::Str(k) => {
                self.bump();
                Some(Key::Str(k))
            }
            T::Num(k) => {
                self.bump();
                Some(Key::Str(k))
            }
            T::P("[") => {
                self.bump();
                Some(Key::Computed(self.in_brackets()))
            }
            _ => {
                self.err("expected a field name");
                None
            }
        }
    }

    fn primary(&mut self) -> E {
        let line = self.line();
        match self.peek().clone() {
            T::Num(n) => {
                self.bump();
                E::Num(n)
            }
            T::Str(s) => {
                self.bump();
                E::Str(s)
            }
            T::Tpl(parts) => {
                self.bump();
                let mut out = Vec::new();
                for p in parts {
                    match p {
                        TP::Text(s) => out.push(TE::Text(s)),
                        TP::Code(t) => {
                            let mut sub = Parser { t, i: 0, errs: Vec::new(), no_in: 0, tmp: 0, rows: 0 };
                            let e = sub.expr();
                            if !matches!(sub.peek(), T::Eof) {
                                sub.err("unexpected text in `${…}`");
                            }
                            self.errs.append(&mut sub.errs);
                            out.push(TE::Code(e));
                        }
                    }
                }
                E::Tpl(out)
            }
            T::Id(s) => {
                self.bump();
                match s.as_str() {
                    "true" => E::Bool(true),
                    "false" => E::Bool(false),
                    "none" => E::Null,
                    "new" if self.is_p("(") => {
                        // `new (expr)(args)`: what to make is worked out first.
                        self.bump();
                        let callee = self.expr();
                        self.expect_p(")");
                        let args = if self.eat_p("(") { self.list(")") } else { Vec::new() };
                        E::New(Box::new(callee), args)
                    }
                    "new" if matches!(self.peek(), T::Id(_)) => {
                        // `new a.b.C(args)`: the path, then its arguments if any.
                        let l = self.line();
                        let mut callee = E::Id(self.ident("what to make"), l);
                        while self.eat_p(".") {
                            let n = self.ident("a field name");
                            callee = E::Member(Box::new(callee), n, false);
                        }
                        let args = if self.eat_p("(") { self.list(")") } else { Vec::new() };
                        E::New(Box::new(callee), args)
                    }
                    _ => E::Id(s, line),
                }
            }
            T::P("(") => {
                self.bump();
                let saved = std::mem::take(&mut self.no_in);
                let rows = std::mem::take(&mut self.rows);
                let e = self.expr();
                self.no_in = saved;
                self.rows = rows;
                self.expect_p(")");
                e
            }
            T::P("[") => {
                self.bump();
                E::Array(self.list("]"))
            }
            T::P("{") => {
                self.bump();
                let saved = std::mem::take(&mut self.no_in);
                let rows = std::mem::replace(&mut self.rows, 1);
                let mut fs = Vec::new();
                while !self.is_p("}") && !matches!(self.peek(), T::Eof) {
                    let line = self.line();
                    if self.eat_p("...") {
                        fs.push(Prop::Spread(self.expr()));
                    } else if (self.is_kw("get") || self.is_kw("set"))
                        && matches!(self.at(1).t, T::Id(_) | T::Str(_) | T::P("["))
                    {
                        let get = self.is_kw("get");
                        self.bump();
                        let Some(k) = self.key() else { break };
                        let mut ps = self.params();
                        self.expect_p("=>");
                        let body = self.fn_body();
                        if get {
                            fs.push(Prop::Get(k, body));
                        } else {
                            let p = if ps.is_empty() { Pat::Name("_".into(), line) } else { ps.remove(0) };
                            fs.push(Prop::Set(k, p, body));
                        }
                    } else {
                        let Some(k) = self.key() else { break };
                        if self.eat_p(":") {
                            fs.push(Prop::Field(k, self.expr()));
                        } else if let Key::Name(n) = k {
                            fs.push(Prop::Short(n, line));
                        } else {
                            self.err("expected `:`");
                        }
                    }
                    if !self.eat_p(",") && self.line() == line {
                        break;
                    }
                }
                self.expect_p("}");
                self.no_in = saved;
                self.rows = rows;
                E::Object(fs)
            }
            _ => {
                self.err("expected a value");
                if !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                    self.bump();
                }
                E::Null
            }
        }
    }
}

// ---- emitting ----

/// The names an `if` may test that are settled when a program is built, and the letter each is
/// marked with in a part's JavaScript.
const SWITCHES: &[(&str, char)] = &[
    ("STRICT", 'S'),
    ("ASK", 'A'),
    ("SWORKER", 'W'),
    ("BODYCAP", 'B'),
    ("PAGELESS", 'N'),
    ("CHARSETS", 'C'),
    ("TOGETHER", 'T'),
    ("PASSKEY", 'P'),
    ("LOGGED", 'L'),
];
const SWITCH_OPEN: char = '\u{1}';
const SWITCH_ELSE: char = '\u{2}';
const SWITCH_SHUT: char = '\u{3}';

/// A part's JavaScript with each `if STRICT` / `if ASK` settled: the side kept, the marks gone.
/// `on` holds the letters of what the program asked for.
pub fn pick(js: &str, on: &str) -> String {
    if !js.contains(SWITCH_OPEN) {
        return js.to_string();
    }
    let mut out = String::with_capacity(js.len());
    let mut rest = js;
    while let Some(open) = rest.find(SWITCH_OPEN) {
        out.push_str(&rest[..open]);
        let body = &rest[open + 1..];
        let flag = body.chars().next().unwrap_or('S');
        let (Some(mid), Some(shut)) = (body.find(SWITCH_ELSE), body.find(SWITCH_SHUT)) else { break };
        out.push_str(if on.contains(flag) { &body[flag.len_utf8()..mid] } else { &body[mid + 1..shut] });
        rest = &body[shut + 1..];
        // (A block's last line ends with no `;`, as `stmts` leaves it.)
        if rest.starts_with('}') && out.ends_with(';') {
            out.pop();
        }
    }
    out.push_str(rest);
    out
}

/// A compiled part: its name, the parts that must come with it, and its JavaScript.
pub struct Part {
    pub name: String,
    pub needs: Vec<String>,
    pub js: String,
    /// The runtime file it is written in (`server/log.mote`) and the line its `part` stands on:
    /// what a source map names for it (`srcmap.rs`).
    pub file: String,
    pub line: u32,
    /// The names it ships (each `let` and `fn` of the part, as its `as` says): what code the
    /// compiler writes may call it by.
    pub defines: Vec<String>,
}

/// Names every file may use without saying so: the language's own.
const BUILTIN: &[&str] = &[
    "undefined",
    "NaN",
    "Infinity",
    "globalThis",
    "self",
    "console",
    "Math",
    "JSON",
    "Object",
    "Array",
    "Map",
    "Set",
    "WeakMap",
    "WeakSet",
    "WeakRef",
    "Promise",
    "Date",
    "Error",
    "TypeError",
    "RangeError",
    "Number",
    "String",
    "Boolean",
    "Symbol",
    "RegExp",
    "BigInt",
    "Function",
    "Reflect",
    "parseInt",
    "parseFloat",
    "isNaN",
    "isFinite",
    "ArrayBuffer",
    "DataView",
    "Uint8Array",
    "Uint8ClampedArray",
    "Int8Array",
    "Uint16Array",
    "Int16Array",
    "Uint32Array",
    "Int32Array",
    "Float32Array",
    "Float64Array",
    "BigInt64Array",
    "BigUint64Array",
    "encodeURIComponent",
    "decodeURIComponent",
    "encodeURI",
    "decodeURI",
    "setTimeout",
    "clearTimeout",
    "setInterval",
    "clearInterval",
    "queueMicrotask",
    "structuredClone",
    "TextEncoder",
    "TextDecoder",
    "URL",
    "URLSearchParams",
    "AbortController",
    "atob",
    "btoa",
    "crypto",
    "performance",
    "fetch",
    "Response",
    "Request",
    "Headers",
    "Blob",
    "WebAssembly",
    "Intl",
];

const RESERVED: &[&str] = &[
    "do", "if", "in", "of", "as", "for", "let", "new", "try", "var", "get", "set", "case", "else", "enum", "eval",
    "null", "this", "true", "void", "with", "await", "break", "catch", "class", "const", "false", "super", "throw",
    "while", "yield", "delete", "export", "import", "public", "return", "static", "switch", "typeof", "async",
];

fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(id_start) && c.all(id_char)
}

/// A string as JavaScript writes it. `</` is broken up: the runtime ships inside a `<script>`.
fn js_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    let mut prev = ' ';
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '/' if prev == '<' => o.push_str("\\/"),
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            c if (c as u32) < 32 || c as u32 == 127 => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
        prev = ch;
    }
    o.push('"');
    o
}

fn tpl_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut prev = ' ';
    let cs: Vec<char> = s.chars().collect();
    for (i, &ch) in cs.iter().enumerate() {
        match ch {
            '`' => o.push_str("\\`"),
            '\\' => o.push_str("\\\\"),
            '$' if cs.get(i + 1) == Some(&'{') => o.push_str("\\$"),
            '/' if prev == '<' => o.push_str("\\/"),
            '\r' => o.push_str("\\r"),
            // (A part ships as one line: the map of a built program gives each line to one part,
            // and a fault's stack names the part by its line.)
            '\n' => o.push_str("\\n"),
            c if ((c as u32) < 32 && c != '\t') || c as u32 == 127 => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
        prev = ch;
    }
    o
}

/// `word` then `rest`, with a space between only if they would run together.
fn kw(word: &str, rest: &str) -> String {
    if rest.chars().next().is_some_and(id_char) {
        format!("{word} {rest}")
    } else {
        format!("{word}{rest}")
    }
}

struct Global {
    ships: String,
    part: usize,
    file: usize,
}

struct Gen<'a> {
    /// What the parts declare, by the name written: several files may use one name.
    globals: &'a HashMap<String, Vec<Global>>,
    /// The same, by the name each ships under (which only one may have).
    shipped: &'a HashMap<String, usize>,
    file: usize,
    hosts: &'a HashSet<String>,
    short: &'a HashMap<String, String>,
    /// Short names for locals, in the order they are handed out.
    names: &'a [String],
    scopes: Vec<HashMap<String, String>>,
    /// Where the function being written began taking names, and how many it takes.
    base: usize,
    count: usize,
    next: usize,
    /// Parts whose names this one reads, with a name read from each.
    refs: BTreeSet<(usize, String)>,
    errs: Vec<(u32, String)>,
    /// Whether the function being written waits.
    waits: bool,
}

/// How many local names `ss` declares, not counting inside the fns it holds.
fn count_stmts(ss: &[S]) -> usize {
    ss.iter()
        .map(|s| match s {
            S::Let(p, _) => count_pat(p),
            S::If(_, a, b) => count_stmts(a) + b.as_ref().map_or(0, |b| count_stmts(b)),
            S::ForOf(p, _, b, _) => count_pat(p) + count_stmts(b),
            S::ForRange { body, .. } => 1 + count_stmts(body),
            S::While(_, b) | S::Block(b) => count_stmts(b),
            S::Try(a, c, f) => {
                count_stmts(a)
                    + c.as_ref().map_or(0, |(p, b)| p.as_ref().map_or(0, count_pat) + count_stmts(b))
                    + f.as_ref().map_or(0, |f| count_stmts(f))
            }
            S::Fn(..) => 1,
            _ => 0,
        })
        .sum()
}

fn g_or_first<'a>(mine: Option<&'a Global>, all: &'a [Global]) -> &'a Global {
    mine.unwrap_or(&all[0])
}

fn count_pat(p: &Pat) -> usize {
    match p {
        Pat::Name(..) => 1,
        Pat::Arr(ps) => ps.iter().map(count_pat).sum(),
        Pat::Obj(fs) => fs.iter().map(|(_, p)| count_pat(p)).sum(),
        Pat::Def(p, _) | Pat::Rest(p) => count_pat(p),
    }
}

fn pat_names(p: &Pat, out: &mut Vec<(String, u32)>) {
    match p {
        Pat::Name(n, l) => out.push((n.clone(), *l)),
        Pat::Arr(ps) => ps.iter().for_each(|p| pat_names(p, out)),
        Pat::Obj(fs) => fs.iter().for_each(|(_, p)| pat_names(p, out)),
        Pat::Def(p, _) | Pat::Rest(p) => pat_names(p, out),
    }
}

// How tightly each form binds when written out.
const P_LOW: u8 = 1; // a lambda, an assignment's value
const P_COND: u8 = 2;
const P_BIN: u8 = 2; // + the operator's own level (1 to 12)
const P_UNARY: u8 = 20;
const P_POST: u8 = 22;

impl Gen<'_> {
    fn declare(&mut self, name: &str) -> String {
        let short = match self.names.get(self.next) {
            Some(s) => s.clone(),
            None => format!("_{}", self.next),
        };
        self.next += 1;
        debug_assert!(self.next <= self.base + self.count, "a local was not counted: {name}");
        self.scopes.last_mut().unwrap().insert(name.to_string(), short.clone());
        short
    }

    fn name(&mut self, name: &str, line: u32) -> String {
        for s in self.scopes.iter().rev() {
            if let Some(n) = s.get(name) {
                return n.clone();
            }
        }
        // A part's name: this file's own first, then another file's if only one has it,
        // then the name something ships under.
        if let Some(gs) = self.globals.get(name) {
            let mine = gs.iter().find(|g| g.file == self.file);
            if mine.is_some() || gs.len() == 1 {
                let g = g_or_first(mine, gs);
                self.refs.insert((g.part, name.to_string()));
                return g.ships.clone();
            }
            self.errs.push((
                line,
                format!("`{name}` is declared in {} other files: use the name the one you mean ships under", gs.len()),
            ));
            return name.to_string();
        }
        // (A name on the file's `host` line is taken as it is, even when a part ships under it.)
        if self.hosts.contains(name) || BUILTIN.contains(&name) {
            return name.to_string();
        }
        if let Some(part) = self.shipped.get(name) {
            self.refs.insert((*part, name.to_string()));
            return name.to_string();
        }
        self.errs.push((
            line,
            format!("unknown name `{name}`: not a local, not declared by a part, and not in this file's `host` line"),
        ));
        name.to_string()
    }

    fn field(&self, name: &str) -> String {
        self.short.get(name).cloned().unwrap_or_else(|| name.to_string())
    }

    fn key(&mut self, k: &Key) -> String {
        match k {
            Key::Name(n) => {
                let n = self.field(n);
                if is_ident(&n) {
                    n
                } else {
                    js_str(&n)
                }
            }
            Key::Str(s) => {
                if is_ident(s)
                    || (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) && !(s.len() > 1 && s.starts_with('0')))
                {
                    s.clone()
                } else {
                    js_str(s)
                }
            }
            Key::Computed(e) => format!("[{}]", self.expr(e, P_LOW)),
        }
    }

    /// A pattern whose names are already declared in the scope on top.
    fn pat(&mut self, p: &Pat) -> String {
        match p {
            Pat::Name(n, l) => self.name(n, *l),
            Pat::Arr(ps) => format!("[{}]", ps.iter().map(|p| self.pat(p)).collect::<Vec<_>>().join(",")),
            Pat::Obj(fs) => {
                let all: Vec<String> = fs
                    .iter()
                    .map(|(k, p)| {
                        if k == "..." {
                            return format!("...{}", self.pat(p));
                        }
                        let key = self.field(k);
                        let key = if is_ident(&key) { key } else { js_str(&key) };
                        let to = self.pat(p);
                        if to == key {
                            key
                        } else {
                            format!("{key}:{to}")
                        }
                    })
                    .collect();
                format!("{{{}}}", all.join(","))
            }
            Pat::Def(p, e) => {
                let e = self.expr(e, P_LOW);
                format!("{}={e}", self.pat(p))
            }
            Pat::Rest(p) => format!("...{}", self.pat(p)),
        }
    }

    fn declare_pat(&mut self, p: &Pat) {
        let mut names = Vec::new();
        pat_names(p, &mut names);
        for (n, _) in names {
            self.declare(&n);
        }
    }

    /// A function: its parameters and body, written out, and whether it waits.
    fn func(&mut self, params: &[Pat], body: &Body) -> (String, String, bool) {
        let count = params.iter().map(count_pat).sum::<usize>()
            + match body {
                Body::Block(ss) => count_stmts(ss),
                Body::Expr(_) => 0,
            };
        let saved = (self.base, self.count, self.next, std::mem::replace(&mut self.waits, false));
        self.base += self.count;
        self.count = count;
        self.next = self.base;
        self.scopes.push(HashMap::new());
        for p in params {
            self.declare_pat(p);
        }
        let ps: Vec<String> = params.iter().map(|p| self.pat(p)).collect();
        let lone = params.len() == 1 && matches!(params[0], Pat::Name(..));
        let ps = if lone { ps[0].clone() } else { format!("({})", ps.join(",")) };
        let b = match body {
            Body::Expr(e) => {
                let s = self.expr(e, P_LOW);
                if s.starts_with('{') {
                    format!("({s})")
                } else {
                    s
                }
            }
            Body::Block(ss) => format!("{{{}}}", self.stmts(ss, false)),
        };
        self.scopes.pop();
        let waits = self.waits;
        (self.base, self.count, self.next, self.waits) = saved;
        (ps, b, waits)
    }

    fn arrow(&mut self, params: &[Pat], body: &Body, asynch: bool) -> String {
        let (ps, b, waits) = self.func(params, body);
        if waits || asynch {
            format!("{}=>{b}", kw("async", &ps))
        } else {
            format!("{ps}=>{b}")
        }
    }

    /// A getter's or setter's body, in braces.
    fn method_body(&mut self, params: &[Pat], body: &Body) -> (String, String) {
        let (ps, b, _) = self.func(params, body);
        let ps = if ps.starts_with('(') { ps } else { format!("({ps})") };
        let b = match body {
            Body::Expr(_) => format!("{{{}}}", kw("return", &b)),
            Body::Block(_) => b,
        };
        (ps, b)
    }

    fn args(&mut self, xs: &[E]) -> String {
        xs.iter().map(|x| self.expr(x, P_LOW)).collect::<Vec<_>>().join(",")
    }

    /// `e` written out, in parentheses if it binds less tightly than `min`.
    fn expr(&mut self, e: &E, min: u8) -> String {
        // `STRICT ? a : b` (and `ASK ? a : b`): both written between marks, each as it would
        // stand here alone, and one kept when a program's runtime is put together (`pick`).
        if let E::Cond(c, a, b) = e {
            if let E::Id(flag, _) = &**c {
                if let Some(mark) = SWITCHES.iter().find(|s| s.0 == flag).map(|s| s.1) {
                    let (yes, no) = (self.expr(a, min), self.expr(b, min));
                    return format!("{SWITCH_OPEN}{mark}{yes}{SWITCH_ELSE}{no}{SWITCH_SHUT}");
                }
            }
        }
        let (s, p) = self.expr_p(e);
        if p < min {
            format!("({s})")
        } else {
            s
        }
    }

    fn expr_p(&mut self, e: &E) -> (String, u8) {
        match e {
            E::Num(n) => (n.clone(), P_POST + 1),
            E::Str(s) => (js_str(s), P_POST + 1),
            E::Bool(b) => ((if *b { "true" } else { "false" }).into(), P_POST + 1),
            E::Null => ("null".into(), P_POST + 1),
            E::Id(n, l) => (self.name(n, *l), P_POST + 1),
            E::Tpl(parts) => {
                let mut o = String::from("`");
                for p in parts {
                    match p {
                        TE::Text(t) => o.push_str(&tpl_text(t)),
                        TE::Code(c) => {
                            let c = self.expr(c, P_LOW);
                            o.push_str(&format!("${{{c}}}"));
                        }
                    }
                }
                o.push('`');
                (o, P_POST + 1)
            }
            E::Member(a, f, opt) => {
                let mut o = self.expr(a, P_POST);
                if matches!(**a, E::Num(_)) {
                    o = format!("({o})");
                }
                let f = self.field(f);
                (format!("{o}{}{f}", if *opt { "?." } else { "." }), P_POST)
            }
            E::Index(a, i, opt) => {
                let o = self.expr(a, P_POST);
                let i = self.expr(i, P_LOW);
                (format!("{o}{}[{i}]", if *opt { "?." } else { "" }), P_POST)
            }
            // `loose(a, b)`: JavaScript's `==`, for the few places that mean it (a field's
            // text against a number).
            E::Call(f, args, false)
                if args.len() == 2
                    && matches!(&**f, E::Id(n, _) if n == "loose" && !self.scopes.iter().any(|s| s.contains_key(n)) && !self.globals.contains_key(n)) =>
            {
                let own = P_BIN + 7;
                let l = self.expr(&args[0], own);
                let r = self.expr(&args[1], own + 1);
                (format!("{l}=={r}"), own)
            }
            E::Call(f, args, opt) => {
                let o = self.expr(f, P_POST);
                let a = self.args(args);
                (format!("{o}{}({a})", if *opt { "?." } else { "" }), P_POST)
            }
            E::New(c, args) => {
                // (A call in what is made would be read as the making's own: it is wrapped.)
                fn path(e: &E) -> bool {
                    match e {
                        E::Id(..) => true,
                        E::Member(a, _, false) => path(a),
                        _ => false,
                    }
                }
                let o = if path(c) { self.expr(c, P_POST) } else { format!("({})", self.expr(c, P_LOW)) };
                let a = self.args(args);
                (format!("new {o}({a})"), P_POST)
            }
            E::Fn(ps, body, asynch) => (self.arrow(ps, body, *asynch), P_LOW),
            E::Unary(op, a) => {
                let x = self.expr(a, P_UNARY);
                let s = match *op {
                    "typeof" | "delete" => kw(op, &x),
                    "wait" => {
                        self.waits = true;
                        kw("await", &x)
                    }
                    // `- -x` and `+ +x` are not `--x` and `++x`.
                    "-" | "+" if x.starts_with(op) => format!("{op} {x}"),
                    _ => format!("{op}{x}"),
                };
                (s, P_UNARY)
            }
            E::Bin(op, a, b) => {
                let lvl = BIN.iter().find(|(o, _)| o == op).map_or(1, |(_, p)| *p);
                let own = P_BIN + lvl;
                // Comparing with `none` is loose: it takes in `undefined` too.
                let loose = matches!(**a, E::Null) || matches!(**b, E::Null);
                let js = match *op {
                    "==" if !loose => "===",
                    "!=" if !loose => "!==",
                    o => o,
                };
                let mixes = |x: &E| match x {
                    E::Bin(o, ..) => (*op == "??") != (*o == "??") && matches!(*o, "??" | "||" | "&&"),
                    _ => false,
                };
                let wrap = |g: &mut Self, x: &E, min: u8| {
                    if matches!(*op, "??" | "||" | "&&") && mixes(x) {
                        format!("({})", g.expr(x, P_LOW))
                    } else {
                        g.expr(x, min)
                    }
                };
                let (l, r) = if *op == "**" {
                    (wrap(self, a, own + 1), wrap(self, b, own))
                } else {
                    (wrap(self, a, own), wrap(self, b, own + 1))
                };
                // `2 ** -x` is fine, `-x ** 2` is not: a unary on the left is wrapped.
                let l = if *op == "**" && matches!(**a, E::Unary(..)) { format!("({l})") } else { l };
                let s = if matches!(*op, "in" | "instanceof") {
                    let left = if l.chars().last().is_some_and(id_char) { format!("{l} ") } else { l };
                    format!("{left}{}", kw(js, &r))
                } else if (matches!(*op, "+" | "-") && r.starts_with(op)) || (js == "<" && r.starts_with("!--")) {
                    format!("{l}{js} {r}")
                } else {
                    format!("{l}{js}{r}")
                };
                (s, own)
            }
            E::Cond(c, a, b) => {
                let c = self.expr(c, P_COND + 1);
                let a = self.expr(a, P_LOW);
                let b = self.expr(b, P_LOW);
                (format!("{c}?{a}:{b}"), P_COND)
            }
            E::Array(xs) => (format!("[{}]", self.args(xs)), P_POST + 1),
            E::Spread(x) => (format!("...{}", self.expr(x, P_LOW)), P_LOW),
            E::Object(fs) => {
                let mut all = Vec::new();
                for f in fs {
                    all.push(match f {
                        Prop::Field(k, v) => {
                            let k = self.key(k);
                            format!("{k}:{}", self.expr(v, P_LOW))
                        }
                        Prop::Short(n, l) => {
                            let k = self.field(n);
                            let v = self.name(n, *l);
                            if k == v {
                                k
                            } else {
                                format!("{k}:{v}")
                            }
                        }
                        Prop::Spread(x) => format!("...{}", self.expr(x, P_LOW)),
                        Prop::Get(k, body) => {
                            let k = self.key(k);
                            let (_, b) = self.method_body(&[], body);
                            format!("{}(){b}", kw("get", &k))
                        }
                        Prop::Set(k, p, body) => {
                            let k = self.key(k);
                            let (ps, b) = self.method_body(std::slice::from_ref(p), body);
                            format!("{}{ps}{b}", kw("set", &k))
                        }
                    });
                }
                (format!("{{{}}}", all.join(",")), P_POST + 1)
            }
        }
    }

    /// Statements in a scope of their own. `top`: a part's own lines, whose
    /// `let` and `fn` names are the part's (not locals).
    fn stmts(&mut self, ss: &[S], top: bool) -> String {
        self.scopes.push(HashMap::new());
        if !top {
            // A block's names are known throughout it: a fn may be called above where it is written.
            for s in ss {
                match s {
                    S::Let(p, _) => self.declare_pat(p),
                    S::Fn(n, ..) => {
                        self.declare(n);
                    }
                    _ => {}
                }
            }
        }
        let mut o = String::new();
        // Fns first, whatever the order they were written in.
        let mut lets: Vec<String> = Vec::new();
        for s in ss {
            if let S::Fn(n, l, ps, body, asynch) = s {
                let name = self.name(n, *l);
                let f = self.arrow(ps, body, *asynch);
                lets.push(format!("{name}={f}"));
            }
        }
        let flush = |lets: &mut Vec<String>, o: &mut String| {
            if !lets.is_empty() {
                o.push_str(&format!("let {};", lets.join(",")));
                lets.clear();
            }
        };
        for s in ss {
            match s {
                S::Fn(..) => {}
                S::Let(p, e) => {
                    let v = e.as_ref().map(|e| self.expr(e, P_LOW));
                    let p = self.pat(p);
                    lets.push(match v {
                        Some(v) => format!("{p}={v}"),
                        None => p,
                    });
                }
                s => {
                    flush(&mut lets, &mut o);
                    o.push_str(&self.stmt(s));
                }
            }
        }
        flush(&mut lets, &mut o);
        self.scopes.pop();
        if !top && o.ends_with(';') {
            o.pop();
        }
        o
    }

    fn body(&mut self, ss: &[S]) -> String {
        format!("{{{}}}", self.stmts(ss, false))
    }

    fn stmt(&mut self, s: &S) -> String {
        match s {
            S::Let(..) | S::Fn(..) => unreachable!(),
            // `node.strictHTML = text`: `node.innerHTML = text`, and under the strict policy the
            // part CSP's way of doing the same (which a `style=` or a `<style>` in the text survives).
            S::Assign(E::Member(node, field, false), "=", text) if field == "strictHTML" => {
                let plain =
                    self.stmt(&S::Assign(E::Member(node.clone(), "innerHTML".into(), false), "=", text.clone()));
                let node = self.expr(node, P_LOW);
                let text = self.expr(text, P_LOW);
                let helper = self.name("CSPH", 0);
                format!("{SWITCH_OPEN}S{helper}({node},{text});{SWITCH_ELSE}{plain}{SWITCH_SHUT}")
            }
            S::Assign(t, op, v) => {
                let t = match t {
                    // `[a, b] = …` and `{a, b} = …` take a value apart.
                    E::Array(_) | E::Object(_) => self.expr(t, P_LOW),
                    _ => self.expr(t, P_POST),
                };
                let v = self.expr(v, P_LOW);
                if t.starts_with('{') {
                    format!("({t}{op}{v});")
                } else {
                    format!("{t}{op}{v};")
                }
            }
            S::Expr(e) => {
                let x = self.expr(e, P_LOW);
                if x.starts_with('{') {
                    format!("({x});")
                } else {
                    format!("{x};")
                }
            }
            // What a build that asked for something carries, and no other: `if STRICT` (the app says
            // `policy=strict`) and `if ASK` (`update=ask`). Both sides are written, between marks,
            // and `pick` keeps one when a program's runtime is put together: so a page that asked
            // for neither is the bytes it was before there was anything to ask for. (The lines of
            // either side are written where the `if` stands, in no block of their own: a `let` or
            // a `fn` there would be the enclosing block's, and is refused.)
            S::If(E::Id(flag, line), then, els) if SWITCHES.iter().any(|s| s.0 == flag) => {
                let mark = SWITCHES.iter().find(|s| s.0 == flag).map(|s| s.1).unwrap_or('S');
                let side = |g: &mut Self, ss: &[S]| -> String {
                    let mut o = String::new();
                    for s in ss {
                        if matches!(s, S::Let(..) | S::Fn(..)) {
                            g.errs.push((
                                *line,
                                format!("a `let` or a `fn` under `if {flag}`: give it a fn of its own in a part"),
                            ));
                            continue;
                        }
                        o.push_str(&g.stmt(s));
                    }
                    o
                };
                let yes = side(self, then);
                let no = side(self, els.as_deref().unwrap_or(&[]));
                format!("{SWITCH_OPEN}{mark}{yes}{SWITCH_ELSE}{no}{SWITCH_SHUT}")
            }
            S::If(c, then, els) => {
                let c = self.expr(c, P_LOW);
                let t = self.body(then);
                match els {
                    None => format!("if({c}){t}"),
                    Some(e) => {
                        // `else if` stays flat.
                        if let [S::If(..)] = e.as_slice() {
                            format!("if({c}){t}else {}", self.stmt(&e[0]))
                        } else {
                            format!("if({c}){t}else{}", self.body(e))
                        }
                    }
                }
            }
            S::ForOf(p, it, body, wait) => {
                let it = self.expr(it, P_LOW);
                self.scopes.push(HashMap::new());
                self.declare_pat(p);
                let p = self.pat(p);
                let b = self.body(body);
                self.scopes.pop();
                if *wait == 1 {
                    self.waits = true;
                }
                let head = if p.chars().last().is_some_and(id_char) { format!("{p} ") } else { p };
                format!(
                    "for{}(let {head}{}){b}",
                    if *wait == 1 { " await" } else { "" },
                    kw(if *wait == 2 { "in" } else { "of" }, &it)
                )
            }
            S::ForRange { var, line, from, to, incl, by, body } => {
                let from = self.expr(from, P_LOW);
                let to = self.expr(to, P_BIN + 9);
                let by = by.as_ref().map(|b| self.expr(b, P_LOW));
                self.scopes.push(HashMap::new());
                self.declare(var);
                let v = self.name(var, *line);
                let b = self.body(body);
                self.scopes.pop();
                let down = by.as_ref().is_some_and(|b| b.starts_with('-'));
                let cmp = match (down, incl) {
                    (false, false) => "<",
                    (false, true) => "<=",
                    (true, false) => ">",
                    (true, true) => ">=",
                };
                let step = match by.as_deref() {
                    None | Some("1") => format!("{v}++"),
                    Some("-1") => format!("{v}--"),
                    Some(b) => format!("{v}+={b}"),
                };
                format!("for(let {v}={from};{v}{cmp}{to};{step}){b}")
            }
            S::While(c, body) => {
                let c = self.expr(c, P_LOW);
                let b = self.body(body);
                if c == "true" {
                    format!("for(;;){b}")
                } else {
                    format!("while({c}){b}")
                }
            }
            S::Return(None) => "return;".into(),
            S::Return(Some(e)) => format!("{};", kw("return", &self.expr(e, P_LOW))),
            S::Break => "break;".into(),
            S::Continue => "continue;".into(),
            S::Throw(e) => format!("{};", kw("throw", &self.expr(e, P_LOW))),
            S::Try(body, catch, fin) => {
                let mut o = format!("try{}", self.body(body));
                if let Some((p, b)) = catch {
                    self.scopes.push(HashMap::new());
                    let head = match p {
                        Some(p) => {
                            self.declare_pat(p);
                            format!("({})", self.pat(p))
                        }
                        None => String::new(),
                    };
                    o.push_str(&format!("catch{head}{}", self.body(b)));
                    self.scopes.pop();
                }
                if let Some(f) = fin {
                    o.push_str(&format!("finally{}", self.body(f)));
                }
                o
            }
            S::Block(ss) => self.body(ss),
        }
    }
}

/// The short names locals take, in order, leaving out `taken`.
fn short_names(taken: &HashSet<String>, n: usize) -> Vec<String> {
    const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut out = Vec::with_capacity(n);
    let mut k = 0usize;
    while out.len() < n {
        let mut s = String::new();
        let mut v = k;
        s.push(FIRST[v % 52] as char);
        v /= 52;
        while v > 0 {
            v -= 1;
            s.push(FIRST[v % 52] as char);
            v /= 52;
        }
        k += 1;
        if !taken.contains(&s) && !RESERVED.contains(&s.as_str()) {
            out.push(s);
        }
    }
    out
}

/// Compiles runtime files (a name for messages, and the text of each) to
/// their parts, in the order written. On failure: every complaint, as
/// `file:line: what`.
/// `elsewhere`: parts that exist though not in these files (sections still in JavaScript),
/// which a part may name after `needs`.
pub fn compile(files: &[(String, String)], elsewhere: &[String]) -> Result<Vec<Part>, Vec<String>> {
    let mut errs: Vec<String> = Vec::new();
    let mut parsed: Vec<FileSrc> = Vec::new();
    for (name, src) in files {
        let mut le = Vec::new();
        let t = lex(src, 1, false, &mut le);
        let mut p = Parser { t, i: 0, errs: le, no_in: 0, tmp: 0, rows: 0 };
        let f = p.file();
        for (l, m) in p.errs {
            errs.push(format!("{name}:{l}: {m}"));
        }
        parsed.push(f);
    }
    // What every part declares, and the name each ships under.
    let mut globals: HashMap<String, Vec<Global>> = HashMap::new();
    let mut shipped: HashMap<String, usize> = HashMap::new();
    let mut ships: HashMap<String, String> = HashMap::new();
    let mut part_names: Vec<String> = Vec::new();
    for (fi, f) in parsed.iter().enumerate() {
        for p in &f.parts {
            let pi = part_names.len();
            if part_names.contains(&p.name) {
                errs.push(format!("{}:{}: there are two parts named `{}`", files[fi].0, p.line, p.name));
            }
            part_names.push(p.name.clone());
            let mut names = Vec::new();
            for s in &p.body {
                match s {
                    S::Let(pat, _) => pat_names(pat, &mut names),
                    S::Fn(n, l, ..) => names.push((n.clone(), *l)),
                    _ => {}
                }
            }
            for (n, l) in names {
                let short = p.alias.get(&n).cloned().unwrap_or_else(|| n.clone());
                if let Some(other) = ships.insert(short.clone(), n.clone()) {
                    errs.push(format!(
                        "{}:{l}: `{n}` ships as `{short}`, and so does `{other}`: one of them needs another `as`",
                        files[fi].0
                    ));
                }
                shipped.insert(short.clone(), pi);
                let all = globals.entry(n.clone()).or_default();
                if all.iter().any(|g| g.file == fi) {
                    errs.push(format!("{}:{l}: `{n}` is declared twice in this file", files[fi].0));
                }
                all.push(Global { ships: short, part: pi, file: fi });
            }
        }
    }
    let mut out = Vec::new();
    let mut pi = 0;
    let mut all_refs: Vec<(usize, usize, BTreeSet<(usize, String)>)> = Vec::new();
    for (fi, f) in parsed.iter().enumerate() {
        let mut taken: HashSet<String> = ships.keys().cloned().collect();
        taken.extend(f.hosts.iter().cloned());
        taken.extend(BUILTIN.iter().map(|s| s.to_string()));
        let names = short_names(&taken, 4000);
        for p in &f.parts {
            let mut g = Gen {
                globals: &globals,
                shipped: &shipped,
                file: fi,
                hosts: &f.hosts,
                short: &f.short,
                names: &names,
                scopes: Vec::new(),
                base: 0,
                // (A part's own `let` and `fn` names are not locals.)
                count: count_stmts(&p.body)
                    - p.body
                        .iter()
                        .map(|s| match s {
                            S::Let(p, _) => count_pat(p),
                            S::Fn(..) => 1,
                            _ => 0,
                        })
                        .sum::<usize>(),
                next: 0,
                refs: BTreeSet::new(),
                errs: Vec::new(),
                waits: false,
            };
            let js = g.stmts(&p.body, true);
            if g.waits {
                g.errs.push((p.line, format!("part `{}` waits outside any fn", p.name)));
            }
            for (l, m) in g.errs {
                errs.push(format!("{}:{l}: {m}", files[fi].0));
            }
            for n in p.needs.iter().chain(&p.uses) {
                if !part_names.contains(n) && !elsewhere.contains(n) {
                    errs.push(format!(
                        "{}:{}: part `{}` names `{n}`, and there is no such part",
                        files[fi].0, p.line, p.name
                    ));
                }
            }
            all_refs.push((fi, pi, g.refs));
            out.push(Part {
                name: p.name.clone(),
                needs: p.needs.clone(),
                js,
                file: files[fi].0.clone(),
                line: p.line,
                defines: Vec::new(),
            });
            pi += 1;
        }
    }
    for (short, pi) in &shipped {
        if let Some(p) = out.get_mut(*pi) {
            p.defines.push(short.clone());
        }
    }
    for p in &mut out {
        p.defines.sort();
    }
    // A part may read only what comes with it: itself, what it `needs` (and
    // what those need), and what it says it `uses`.
    let srcs: Vec<&PartSrc> = parsed.iter().flat_map(|f| f.parts.iter()).collect();
    for (fi, pi, refs) in all_refs {
        let mut reach: HashSet<&str> = HashSet::new();
        reach.insert(&srcs[pi].name);
        reach.extend(srcs[pi].needs.iter().map(|s| s.as_str()));
        reach.extend(srcs[pi].uses.iter().map(|s| s.as_str()));
        loop {
            let n = reach.len();
            for s in &srcs {
                if reach.contains(s.name.as_str()) {
                    reach.extend(s.needs.iter().map(|x| x.as_str()));
                }
            }
            if reach.len() == n {
                break;
            }
        }
        let mut told: HashSet<usize> = HashSet::new();
        for (other, name) in refs {
            if !reach.contains(srcs[other].name.as_str()) && told.insert(other) {
                errs.push(format!(
                    "{}:{}: part `{}` reads `{name}` of part `{}`: say `needs {}` (or `uses {}` if whoever asks for this part asks for that one too)",
                    files[fi].0, srcs[pi].line, srcs[pi].name, srcs[other].name, srcs[other].name, srcs[other].name
                ));
            }
        }
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(errs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(src: &str) -> String {
        match compile(&[("t.mote".into(), src.into())], &[]) {
            Ok(ps) => ps.into_iter().map(|p| p.js).collect::<Vec<_>>().join("|"),
            Err(e) => format!("ERR {}", e.join(" / ")),
        }
    }

    #[test]
    fn the_core_of_it() {
        let js = one("host document\npart core\n  let current as cur = none\n  fn text(s) as tx = document.createTextNode(s)\n  fn set(node, value)\n    let v = value == none ? \"\" : \"\" + value\n    if node.data != v\n      node.data = v\n");
        assert_eq!(js, "let tx=a=>document.createTextNode(a),set=(a,b)=>{let c=b==null?\"\":\"\"+b;if(a.data!==c){a.data=c}},cur=null;");
    }

    #[test]
    fn a_lambda_with_a_block_inside_a_call() {
        let js = one("part a\n  fn each(xs, f)\n    xs.forEach((x, i) =>\n      if x\n        f(x, i)\n    )\n    return xs.map(x => x * 2)\n");
        assert_eq!(js, "let each=(a,b)=>{a.forEach((c,d)=>{if(c){b(c,d)}});return a.map(c=>c*2)};");
    }

    #[test]
    fn waiting_makes_a_fn_async_and_ranges_count() {
        let js = one("part a\n  fn load(url)\n    let r = wait fetch(url)\n    for i in 0..r.length\n      r[i] = i ** 2\n    for i in 3..=0 by -1\n      r.push(i)\n    try\n      return wait r.json()\n    catch e\n      throw new Error(`no: ${e}`)\n    finally\n      r.done = true\n");
        assert_eq!(js, "let load=async a=>{let b=await fetch(a);for(let c=0;c<b.length;c++){b[c]=c**2}for(let d=3;d>=0;d--){b.push(d)}try{return await b.json()}catch(e){throw new Error(`no: ${e}`)}finally{b.done=true}};");
    }

    #[test]
    fn objects_with_getters_and_short_fields() {
        let js = one("short observers o\npart a\n  fn signal(v) as S\n    let s = {\n      _: v\n      observers: new Set()\n      get v() =>\n        return s._\n      set v(x) => s._ = x\n      n: () => s.observers.size\n    }\n    return s\n");
        assert_eq!(
            js,
            "let S=a=>{let b={_:a,o:new Set(),get v(){return b._},set v(c){b._=c},n:()=>b.o.size};return b};"
        );
    }

    #[test]
    fn names_are_checked_and_parts_must_say_what_they_need() {
        assert!(one("part a\n  fn f() = nope\n").contains("unknown name `nope`"));
        assert!(one("part a\n  let x = 1\npart b\n  fn f() = x\n").contains("needs a"));
        assert_eq!(one("part a\n  let x = 1\npart b needs a\n  fn f() = x\n"), "let x=1;|let f=()=>x;");
    }

    #[test]
    fn operators_keep_their_order() {
        let js = one("part a\n  fn f(a, b, c)\n    let x = (a + b) * c - -a\n    let y = (a ?? b) || c\n    let z = typeof a == \"string\" && !(b in c) && a instanceof Map\n    let w = (a | b) & 255 >>> 2\n    match a.kind\n      1, 2 return x\n      else return y ? z : w\n");
        assert_eq!(js, "let f=(a,b,c)=>{let d=(a+b)*c- -a,e=(a??b)||c,g=typeof a===\"string\"&&!(b in c)&&a instanceof Map,h=(a|b)&255>>>2;{let i=a.kind;if(i===1||i===2){return d}else{return e?g:h}}};");
    }
}
