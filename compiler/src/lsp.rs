//! `mote lsp`: the language server an editor talks to (the Language Server Protocol, over
//! standard input and output). What is wrong as it is typed, with the fix; what a name is, its
//! type and the comment written above its declaration, on hover; where it is declared and
//! used; renaming; the names known at a place; colours by meaning; and types beside a `let`.
//!
//! The diagnostics are the compiler's own (`build::compile` of the program the file is part of,
//! read as the editor's windows have it, saved or not). Everything else is answered from the
//! tokens (`index.rs`), so a file that does not compile yet still answers.

use crate::api::Json;
use crate::build::{compile, Mode, READ, UNSAVED};
use crate::diag::{json_plain as q, Diag};
use crate::index::{Decl, Index, Kind, WORDS};
use crate::parse::FILE_LINES;
use crate::toks::K;
use crate::types::{Seen, SEEN};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// A program as last read: what is declared in it, and what the checker said.
#[derive(Default)]
struct Program {
    entry: PathBuf,
    index: Index,
    seen: Seen,
    /// Errors, then warnings.
    said: Vec<(Diag, bool)>,
}

#[derive(Default)]
struct Server {
    /// The files open in the editor, by path: their text as it stands there.
    open: HashMap<PathBuf, String>,
    /// Each open file's program, by the file's path.
    programs: HashMap<PathBuf, std::rc::Rc<Program>>,
    /// The files something was last said of, so that it can be unsaid.
    told: Vec<PathBuf>,
}

// ---- the line: messages in, messages out ----

fn send(body: &str) {
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "Content-Length: {}\r\n\r\n{}", body.len(), body);
    let _ = out.flush();
}

fn answer(id: &Json, result: &str) {
    send(&format!("{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{result}}}", id.compact()));
}

fn read_message(input: &mut impl BufRead) -> Option<Json> {
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().ok()?;
        }
    }
    let mut body = vec![0u8; length];
    input.read_exact(&mut body).ok()?;
    crate::api::parse(&String::from_utf8_lossy(&body)).ok()
}

fn num(j: &Json) -> u32 {
    match j {
        Json::Num(n) => n.parse::<f64>().unwrap_or(0.0) as u32,
        _ => 0,
    }
}

// ---- places: an editor counts lines from 0 and columns in UTF-16 units; the compiler lines
// from 1 and columns in characters ----

fn path_of(uri: &str) -> PathBuf {
    let rest = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = rest.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let p = PathBuf::from(String::from_utf8_lossy(&out).to_string());
    p.canonicalize().unwrap_or(p)
}

fn uri_of(path: &Path) -> String {
    let mut o = String::from("file://");
    for b in path.display().to_string().bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// A column of the compiler's as an editor's, on that line of the text.
fn out_col(text: &str, line: u32, col: u32) -> u32 {
    let l = text.lines().nth(line as usize - 1).unwrap_or("");
    l.chars().take(col as usize - 1).map(|c| c.len_utf16() as u32).sum()
}

/// An editor's column as the compiler's.
fn in_col(text: &str, line0: u32, character: u32) -> u32 {
    let l = text.lines().nth(line0 as usize).unwrap_or("");
    let (mut units, mut col) = (0, 1);
    for c in l.chars() {
        if units >= character {
            break;
        }
        units += c.len_utf16() as u32;
        col += 1;
    }
    col
}

fn range(text: &str, line: u32, col: u32, len: u32) -> String {
    let (a, b) = (out_col(text, line, col), out_col(text, line, col + len));
    format!(
        "{{\"start\":{{\"line\":{},\"character\":{a}}},\"end\":{{\"line\":{},\"character\":{b}}}}}",
        line - 1,
        line - 1
    )
}

// ---- reading a program ----

/// Whether the text is the runtime's own dialect (`part NAME`), which is not a program.
fn dialect(text: &str) -> bool {
    text.lines().any(|l| l.starts_with("part ") || l.starts_with("host "))
}

impl Server {
    fn text(&self, path: &Path) -> String {
        self.open.get(path).cloned().or_else(|| std::fs::read_to_string(path).ok()).unwrap_or_default()
    }

    /// Compiles the program `entry` begins, as the editor has its files.
    fn read(&self, entry: &Path) -> Program {
        UNSAVED.with(|u| *u.borrow_mut() = self.open.clone());
        SEEN.with(|s| *s.borrow_mut() = Some(Seen::default()));
        READ.with(|r| r.borrow_mut().clear());
        let mut said = Vec::new();
        if !dialect(&self.text(entry)) {
            // (The compiler says what it finds; that it could fall over on a half-typed line
            // is no reason for the editor to lose its server.)
            let quiet = std::panic::take_hook();
            std::panic::set_hook(Box::new(|_| {}));
            let done = std::panic::catch_unwind(|| compile(entry, Mode::Single));
            std::panic::set_hook(quiet);
            match done {
                Ok(Ok(o)) => said.extend(o.warnings.into_iter().map(|d| (d, true))),
                Ok(Err(errs)) => said.extend(errs.into_iter().map(|d| (d, false))),
                Err(_) => {}
            }
        }
        let seen = SEEN.with(|s| s.borrow_mut().take()).unwrap_or_default();
        let mut sources: Vec<PathBuf> = READ.with(|r| r.borrow().clone());
        if sources.is_empty() {
            sources.push(entry.to_path_buf());
        }
        let files = sources
            .iter()
            .map(|p| {
                let real = p.canonicalize().unwrap_or(p.clone());
                (real.display().to_string(), self.text(&real))
            })
            .collect();
        Program { entry: entry.to_path_buf(), index: Index::new(files), seen, said }
    }

    /// The program a file is part of: the nearest `app.mote` at or above it that reads it;
    /// else the file alone.
    fn program_of(&mut self, path: &Path) -> std::rc::Rc<Program> {
        if let Some(p) = self.programs.get(path) {
            return p.clone();
        }
        let shown = path.display().to_string();
        let mut found = None;
        let mut dir = path.parent();
        for _ in 0..6 {
            let Some(d) = dir else { break };
            let app = d.join("app.mote");
            if app.exists() && app != path {
                let p = self.read(&app);
                if p.index.file(&shown).is_some() {
                    found = Some(p);
                    break;
                }
            }
            if d.join("mote.toml").exists() || d.join(".git").exists() {
                break;
            }
            dir = d.parent();
        }
        let p = std::rc::Rc::new(found.unwrap_or_else(|| self.read(path)));
        // (Every open file of the same program is answered from the one reading.)
        let paths: Vec<PathBuf> = p.index.files.iter().map(|f| PathBuf::from(&f.path)).collect();
        for f in paths {
            self.programs.insert(f, p.clone());
        }
        self.programs.insert(path.to_path_buf(), p.clone());
        p
    }

    /// What changed is read again, and what is wrong is told: each file's, and none for a file
    /// that is now right.
    fn check(&mut self) {
        self.programs.clear();
        let open: Vec<PathBuf> = self.open.keys().cloned().collect();
        let mut by_file: HashMap<PathBuf, Vec<String>> = HashMap::new();
        let mut done: Vec<PathBuf> = Vec::new();
        for path in &open {
            let p = self.program_of(path);
            by_file.entry(path.clone()).or_default();
            if done.contains(&p.entry) {
                continue;
            }
            done.push(p.entry.clone());
            for (d, warning) in &p.said {
                let file = PathBuf::from(&d.file);
                let file = file.canonicalize().unwrap_or(file);
                let text = self.text(&file);
                // As far as the part it is about goes (the tree's word); else the word it points at.
                let word = || {
                    let f = crate::index::File::new("", &text);
                    f.at(d.line, d.col)
                        .map(|t| f.toks[t].len.saturating_sub(d.col.saturating_sub(f.toks[t].col)))
                        .unwrap_or(1)
                        .max(1)
                };
                let len = if d.end.0 == d.line && d.end.1 > d.col { d.end.1 - d.col } else { word() };
                let mut message = d.msg.clone();
                if let Some(fix) = &d.fix {
                    message.push_str("\nFix: ");
                    message.push_str(fix);
                }
                by_file.entry(file).or_default().push(format!(
                    "{{\"range\":{},\"severity\":{},\"code\":{},\"source\":\"mote\",\"message\":{}}}",
                    range(&text, d.line.max(1), d.col.max(1), len),
                    if *warning { 2 } else { 1 },
                    q(d.id),
                    q(&message)
                ));
            }
        }
        for gone in std::mem::take(&mut self.told) {
            by_file.entry(gone).or_default();
        }
        for (file, list) in &by_file {
            send(&format!(
                "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[{}]}}}}",
                q(&uri_of(file)),
                list.join(",")
            ));
            if !list.is_empty() {
                self.told.push(file.clone());
            }
        }
    }
}

impl Program {
    fn type_at(&self, file: usize, line: u32, col: u32) -> Option<String> {
        self.seen.read.get(&(file as u32 * FILE_LINES + line, col)).cloned()
    }
    fn declared_type(&self, d: &Decl) -> Option<String> {
        self.seen.declared.get(&(d.file as u32 * FILE_LINES + d.line, d.name.clone())).cloned()
    }
    /// The declaration at a place of an open file, with the file's number and the token.
    fn at(&self, path: &Path, line: u32, col: u32) -> Option<(usize, usize, Option<&Decl>)> {
        let file = self.index.file(&path.display().to_string())?;
        let t = self.index.files[file].at(line, col)?;
        Some((file, t, self.index.resolve(file, t, &|f, l, c| self.type_at(f, l, c))))
    }
}

// ---- what is answered ----

/// What the card says of a word of the language's own (`fs`, `img`, `state`…): its lines.
fn card(word: &str) -> Option<String> {
    let card = include_str!("../../docs/card.md");
    let mut found: Vec<&str> = Vec::new();
    let mut taking = false;
    for line in card.lines() {
        let first = line.split_whitespace().next().unwrap_or("");
        if !line.starts_with(' ') && first == word {
            taking = true;
            found.push(line);
        } else if taking && line.starts_with("   ") {
            found.push(line);
        } else {
            taking = false;
        }
    }
    (!found.is_empty()).then(|| found.join("\n"))
}

fn hover(p: &Program, path: &Path, line: u32, col: u32) -> String {
    let Some((file, t, decl)) = p.at(path, line, col) else { return "null".into() };
    let f = &p.index.files[file];
    let tok = &f.toks[t];
    if tok.k != K::Id {
        return "null".into();
    }
    let mut md = String::new();
    match decl {
        Some(d) => {
            md.push_str(&format!("```mote\n{}\n```\n", d.detail));
            let ty = p.type_at(file, tok.line, tok.col).or_else(|| p.declared_type(d));
            // (Its type, where the line that declares it does not say it.)
            if let Some(ty) = ty.filter(|t| {
                t != "json"
                    && !d.detail.contains(&format!("{}: ", d.name))
                    && !matches!(d.kind, Kind::Shape | Kind::Model | Kind::Component)
            }) {
                md.push_str(&format!("```mote\n{}: {ty}\n```\n", d.name));
            }
            if !d.doc.is_empty() {
                md.push_str(&format!("\n{}\n", d.doc));
            }
            let home = &p.index.files[d.file].path;
            let short = Path::new(home).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let of = if d.of.is_empty() { String::new() } else { format!(" of `{}`", d.of) };
            let said = if d.said.is_empty() { String::new() } else { format!("{} ", d.said) };
            md.push_str(&format!("\n*{said}{}{of} · {short}:{}*", d.kind.word(), d.line));
        }
        None => {
            if let Some(ty) = p.type_at(file, tok.line, tok.col) {
                md.push_str(&format!("```mote\n{}: {ty}\n```\n", tok.text));
            }
            let dotted = t > 0 && matches!(f.toks[t - 1].text.as_str(), "." | "?.");
            if !dotted {
                if let Some(lines) = card(&tok.text) {
                    md.push_str(&format!("```text\n{lines}\n```\n*Mote's own · `mote card`*"));
                }
            }
        }
    }
    if md.is_empty() {
        return "null".into();
    }
    format!(
        "{{\"contents\":{{\"kind\":\"markdown\",\"value\":{}}},\"range\":{}}}",
        q(&md),
        range(&f.text, tok.line, tok.col, tok.len)
    )
}

fn location(p: &Program, file: usize, line: u32, col: u32, len: u32) -> String {
    let f = &p.index.files[file];
    format!("{{\"uri\":{},\"range\":{}}}", q(&uri_of(Path::new(&f.path))), range(&f.text, line, col, len))
}

fn definition(p: &Program, path: &Path, line: u32, col: u32) -> String {
    match p.at(path, line, col) {
        Some((_, _, Some(d))) if Path::new(&p.index.files[d.file].path).exists() => {
            location(p, d.file, d.line, d.col, d.name.chars().count() as u32)
        }
        _ => "null".into(),
    }
}

fn uses(p: &Program, path: &Path, line: u32, col: u32) -> Vec<(usize, u32, u32, u32)> {
    match p.at(path, line, col) {
        Some((_, _, Some(d))) => p.index.uses(d, &|f, l, c| p.type_at(f, l, c)),
        _ => Vec::new(),
    }
}

fn symbol_kind(k: Kind) -> u32 {
    match k {
        Kind::Fn | Kind::Action | Kind::Rule | Kind::Test => 12,
        Kind::Component => 5,
        Kind::Shape | Kind::Model => 23,
        Kind::Field => 8,
        Kind::Part => 2,
        _ => 13,
    }
}

fn symbols(p: &Program, path: &Path) -> String {
    let Some(file) = p.index.file(&path.display().to_string()) else { return "[]".into() };
    let f = &p.index.files[file];
    let mine = |d: &&Decl| d.file == file && !matches!(d.kind, Kind::Param | Kind::Let);
    // What stands at the margin, each with what is declared under it.
    let all: Vec<&Decl> = p.index.decls.iter().filter(mine).collect();
    fn one(d: &Decl, all: &[&Decl], f: &crate::index::File) -> String {
        let kids: Vec<String> = all
            .iter()
            .filter(|k| k.line > d.line && k.line <= d.end && !std::ptr::eq(**k, d))
            .filter(|k| !all.iter().any(|o| o.line > d.line && o.line < k.line && o.end >= k.line && o.end <= d.end))
            .map(|k| one(k, all, f))
            .collect();
        let len = d.name.chars().count() as u32;
        let last = f.text.lines().nth(d.end as usize - 1).map(|l| l.chars().count() as u32).unwrap_or(0);
        format!(
            "{{\"name\":{},\"detail\":{},\"kind\":{},\"range\":{{\"start\":{{\"line\":{},\"character\":0}},\"end\":{{\"line\":{},\"character\":{}}}}},\"selectionRange\":{},\"children\":[{}]}}",
            q(&d.name),
            q(&if d.said.is_empty() { d.kind.word().to_string() } else { format!("{} {}", d.said, d.kind.word()) }),
            symbol_kind(d.kind),
            d.line - 1,
            d.end.max(d.line) - 1,
            last,
            range(&f.text, d.line, d.col, len),
            kids.join(",")
        )
    }
    let tops: Vec<String> = all
        .iter()
        .filter(|d| !all.iter().any(|o| o.line < d.line && o.end >= d.line))
        .map(|d| one(d, &all, f))
        .collect();
    format!("[{}]", tops.join(","))
}

fn completion(p: &Program, path: &Path, line: u32, col: u32) -> String {
    let Some(file) = p.index.file(&path.display().to_string()) else { return "[]".into() };
    let f = &p.index.files[file];
    let mut items: Vec<String> = Vec::new();
    let item = |label: &str, kind: u32, detail: &str, doc: &str| {
        format!(
            "{{\"label\":{},\"kind\":{kind},\"detail\":{},\"documentation\":{{\"kind\":\"markdown\",\"value\":{}}}}}",
            q(label),
            q(detail),
            q(doc)
        )
    };
    // After a dot: the fields of what stands before it.
    let before: Vec<&crate::toks::Tok> = f.toks.iter().filter(|t| t.line == line && t.col < col).collect();
    let dot = before
        .iter()
        .rposition(|t| t.text == "." || t.text == "?.")
        .filter(|d| before[*d + 1..].iter().all(|t| t.k == K::Id) && before.len() - d <= 2);
    if let Some(d) = dot {
        // (`notes[0].`: what stands before the brackets.)
        let mut b = d.checked_sub(1);
        while let Some(i) = b.filter(|i| before[*i].text == "]") {
            b = before[..i]
                .iter()
                .rposition(|t| t.text == "[" && t.depth == before[i].depth)
                .and_then(|o| o.checked_sub(1));
        }
        if let Some(base) = b.map(|b| before[b]).filter(|b| b.k == K::Id) {
            let ty = p.type_at(file, base.line, base.col).or_else(|| {
                let t = f.at(base.line, base.col)?;
                let decl = p.index.resolve(file, t, &|f, l, c| p.type_at(f, l, c))?;
                p.declared_type(decl).or_else(|| {
                    decl.detail
                        .split_once(':')
                        .map(|x| x.1.split(['=', ')', ',']).next().unwrap_or("").trim().to_string())
                })
            });
            if let Some(ty) = ty {
                let name = ty.trim_end_matches(['?', ']', '[', '!']);
                for fd in p.index.decls.iter().filter(|x| x.kind == Kind::Field && x.of == name) {
                    items.push(item(&fd.name, 5, &fd.detail, &fd.doc));
                }
                // (A record written out: `{x: number, y: number}`.)
                if let Some(inner) = name.strip_prefix('{').and_then(|n| n.strip_suffix('}')) {
                    for part in inner.split(", ") {
                        if let Some((k, t)) = part.split_once(": ") {
                            items.push(item(k, 5, t, ""));
                        }
                    }
                }
            }
        }
        return format!("[{}]", items.join(","));
    }
    for d in p.index.known(file, line) {
        let kind = match d.kind {
            Kind::Fn | Kind::Action | Kind::Rule => 3,
            Kind::Component => 7,
            Kind::Shape | Kind::Model => 22,
            _ => 6,
        };
        items.push(item(&d.name, kind, &d.detail, &d.doc));
    }
    for w in WORDS {
        items.push(item(w, 14, "", ""));
    }
    format!("[{}]", items.join(","))
}

/// The kinds a token is coloured as, in the order the editor is told them.
const TYPES: &[&str] = &[
    "keyword",
    "function",
    "variable",
    "parameter",
    "property",
    "type",
    "class",
    "string",
    "number",
    "comment",
    "namespace",
    "method",
    "enumMember",
    "macro",
];
const MODS: &[&str] = &["declaration", "readonly", "defaultLibrary", "async", "modification", "static"];
const ALWAYS: &[&str] = &[
    "if", "else", "for", "in", "while", "return", "break", "continue", "true", "false", "none", "fn", "let", "wait",
    "new", "typeof", "try", "catch", "requires", "persist", "newest", "match", "atomic", "use", "as",
];
const BUILT_TYPES: &[&str] =
    &["string", "number", "bool", "json", "bytes", "id", "time", "int", "file", "picked", "user"];

fn tokens(p: &Program, path: &Path) -> String {
    let Some(file) = p.index.file(&path.display().to_string()) else { return "{\"data\":[]}".into() };
    let f = &p.index.files[file];
    let mut data: Vec<u32> = Vec::new();
    let (mut last_line, mut last_start) = (0u32, 0u32);
    let mut line_head: Option<&crate::toks::Tok> = None;
    for (i, t) in f.toks.iter().enumerate() {
        if t.first {
            line_head = Some(t);
        }
        let next = f.toks.get(i + 1).filter(|n| n.line == t.line);
        let prev = i.checked_sub(1).map(|p| &f.toks[p]).filter(|p| p.line == t.line);
        let glued = |n: &crate::toks::Tok| n.col == t.col + t.len;
        let (ty, mods): (usize, u32) = match t.k {
            K::Comment => (9, 0),
            K::Str => (7, 0),
            K::Num | K::Color => (8, 0),
            K::P => continue,
            K::Id => {
                let word = t.text.as_str();
                let dotted = prev.is_some_and(|p| p.text == "." || p.text == "?.");
                let called = next.is_some_and(|n| n.text == "(" && glued(n));
                let decl = p.index.resolve(file, i, &|f, l, c| p.type_at(f, l, c));
                let here = decl.is_some_and(|d| d.file == file && d.line == t.line && d.col == t.col) as u32;
                match decl {
                    Some(d) => {
                        let server = (d.said.contains("server") as u32) << 3;
                        match d.kind {
                            Kind::Fn | Kind::Action | Kind::Rule => (1, here | server),
                            Kind::Component => (6, here),
                            Kind::Shape | Kind::Model => (5, here),
                            Kind::State => (2, here | 16),
                            Kind::Derive | Kind::Resource => (2, here | 2),
                            Kind::Let => (2, here),
                            Kind::Param => (3, here),
                            Kind::Field => (4, here),
                            Kind::Test => (7, 0),
                            Kind::Part => (13, here),
                        }
                    }
                    None if dotted => (if called { 11 } else { 4 }, 0),
                    None if t.first && word.starts_with(char::is_uppercase) => (6, 0),
                    // An attribute of a line of markup: `gap=12`.
                    None if !t.first
                        && t.depth == 0
                        && next.is_some_and(|n| n.text == "=" && glued(n))
                        && line_head.is_some_and(|h| {
                            !WORDS.contains(&h.text.as_str()) || h.text == "app" || h.text == "route"
                        }) =>
                    {
                        (4, 0)
                    }
                    None if ALWAYS.contains(&word)
                        || (WORDS.contains(&word)
                            && (t.first
                                || prev
                                    .is_some_and(|p| p.k == K::Id && WORDS.contains(&p.text.as_str()) && p.first))) =>
                    {
                        (0, 0)
                    }
                    None if BUILT_TYPES.contains(&word) && prev.is_some_and(|p| p.text == ":") => (5, 4),
                    None if next.is_some_and(|n| n.text == "." && glued(n)) && card(word).is_some() => (10, 4),
                    None if called => (1, 4),
                    // A tag: the word a line of markup begins with.
                    None if t.first
                        && !next.is_some_and(|n| {
                            matches!(n.text.as_str(), "=" | "+=" | "-=" | "*=" | "/=" | "." | "[" | "?." | ":")
                        }) =>
                    {
                        (5, 4)
                    }
                    None if word.starts_with(char::is_uppercase) => (5, 0),
                    None => continue,
                }
            }
        };
        let start = out_col(&f.text, t.line, t.col);
        let len = out_col(&f.text, t.line, t.col + t.len) - start;
        let line = t.line - 1;
        data.extend([
            line - last_line,
            if line == last_line { start - last_start } else { start },
            len,
            ty as u32,
            mods,
        ]);
        (last_line, last_start) = (line, start);
    }
    let data: Vec<String> = data.iter().map(|n| n.to_string()).collect();
    format!("{{\"data\":[{}]}}", data.join(","))
}

/// A type beside each name whose declaration does not say one: `let total` ` : number`.
fn hints(p: &Program, path: &Path, from: u32, to: u32) -> String {
    let Some(file) = p.index.file(&path.display().to_string()) else { return "[]".into() };
    let f = &p.index.files[file];
    let mut out = Vec::new();
    for d in p.index.decls.iter().filter(|d| d.file == file && d.line >= from && d.line <= to) {
        if !matches!(d.kind, Kind::Let | Kind::State | Kind::Derive | Kind::Resource) {
            continue;
        }
        let Some(ty) = p.declared_type(d).filter(|t| t != "json" && t != "none") else { continue };
        let len = d.name.chars().count() as u32;
        // (It says its type itself.)
        if f.at(d.line, d.col).and_then(|t| f.toks.get(t + 1)).is_some_and(|n| n.text == ":") {
            continue;
        }
        let ty = if ty.chars().count() > 48 { ty.chars().take(47).collect::<String>() + "…" } else { ty };
        out.push(format!(
            "{{\"position\":{{\"line\":{},\"character\":{}}},\"label\":{},\"kind\":1,\"paddingLeft\":false}}",
            d.line - 1,
            out_col(&f.text, d.line, d.col + len),
            q(&format!(": {ty}"))
        ));
    }
    format!("[{}]", out.join(","))
}

fn capabilities() -> String {
    let list = |xs: &[&str]| xs.iter().map(|x| q(x)).collect::<Vec<_>>().join(",");
    format!(
        "{{\"capabilities\":{{\"textDocumentSync\":{{\"openClose\":true,\"change\":1,\"save\":true}},\"hoverProvider\":true,\"definitionProvider\":true,\"referencesProvider\":true,\"documentHighlightProvider\":true,\"documentSymbolProvider\":true,\"renameProvider\":{{\"prepareProvider\":true}},\"inlayHintProvider\":true,\"completionProvider\":{{\"triggerCharacters\":[\".\"]}},\"semanticTokensProvider\":{{\"legend\":{{\"tokenTypes\":[{}],\"tokenModifiers\":[{}]}},\"full\":true}}}},\"serverInfo\":{{\"name\":\"mote\",\"version\":{}}}}}",
        list(TYPES),
        list(MODS),
        q(env!("CARGO_PKG_VERSION"))
    )
}

pub fn serve() -> std::process::ExitCode {
    // Messages are read on a thread of their own, so that a run of changes (a word being
    // typed) is checked once, when it pauses.
    let (tx, rx) = std::sync::mpsc::channel::<Json>();
    std::thread::spawn(move || {
        let mut input = std::io::BufReader::new(std::io::stdin());
        while let Some(m) = read_message(&mut input) {
            if tx.send(m).is_err() {
                break;
            }
        }
    });
    let mut s = Server::default();
    let mut stale = false;
    loop {
        let m = if stale {
            match rx.recv_timeout(std::time::Duration::from_millis(250)) {
                Ok(m) => m,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    stale = false;
                    s.check();
                    continue;
                }
                Err(_) => break,
            }
        } else {
            match rx.recv() {
                Ok(m) => m,
                Err(_) => break,
            }
        };
        let method = m.get("method").str().to_string();
        let id = m.get("id");
        let params = m.get("params");
        let doc = params.get("textDocument");
        let path = path_of(doc.get("uri").str());
        // (A question is answered of the text as it now is.)
        let asks = *id != Json::Null && method.starts_with("textDocument/");
        if asks && stale {
            stale = false;
            s.check();
        }
        let place = |s: &Server| {
            let pos = params.get("position");
            let line0 = num(pos.get("line"));
            (line0 + 1, in_col(&s.text(&path), line0, num(pos.get("character"))))
        };
        match method.as_str() {
            "initialize" => answer(id, &capabilities()),
            "shutdown" => answer(id, "null"),
            "exit" => break,
            "textDocument/didOpen" => {
                s.open.insert(path, doc.get("text").str().to_string());
                stale = true;
            }
            "textDocument/didChange" => {
                if let Some(change) = params.get("contentChanges").arr().last() {
                    s.open.insert(path, change.get("text").str().to_string());
                    stale = true;
                }
            }
            "textDocument/didSave" => stale = true,
            "textDocument/didClose" => {
                s.open.remove(&path);
                stale = true;
            }
            "textDocument/hover" => {
                let (line, col) = place(&s);
                let p = s.program_of(&path);
                answer(id, &hover(&p, &path, line, col));
            }
            "textDocument/definition" => {
                let (line, col) = place(&s);
                let p = s.program_of(&path);
                answer(id, &definition(&p, &path, line, col));
            }
            "textDocument/references" | "textDocument/documentHighlight" => {
                let (line, col) = place(&s);
                let p = s.program_of(&path);
                let here = p.index.file(&path.display().to_string());
                let found: Vec<String> = uses(&p, &path, line, col)
                    .into_iter()
                    .filter(|u| method.ends_with("references") || Some(u.0) == here)
                    .map(|(f, l, c, n)| {
                        if method.ends_with("references") {
                            location(&p, f, l, c, n)
                        } else {
                            format!("{{\"range\":{}}}", range(&p.index.files[f].text, l, c, n))
                        }
                    })
                    .collect();
                answer(id, &format!("[{}]", found.join(",")));
            }
            "textDocument/prepareRename" => {
                let (line, col) = place(&s);
                let p = s.program_of(&path);
                let found = p.at(&path, line, col).and_then(|(file, t, d)| {
                    let f = &p.index.files[file];
                    let tok = &f.toks[t];
                    // (A name of the kit's, or of nothing that is declared, is not this program's to rename.)
                    d.filter(|d| Path::new(&p.index.files[d.file].path).exists())
                        .map(|_| range(&f.text, tok.line, tok.col, tok.len))
                });
                answer(id, &found.unwrap_or("null".into()));
            }
            "textDocument/rename" => {
                let (line, col) = place(&s);
                let p = s.program_of(&path);
                let to = params.get("newName").str();
                let mut by_file: Vec<(usize, Vec<String>)> = Vec::new();
                for (f, l, c, n) in uses(&p, &path, line, col) {
                    let edit =
                        format!("{{\"range\":{},\"newText\":{}}}", range(&p.index.files[f].text, l, c, n), q(to));
                    match by_file.iter_mut().find(|x| x.0 == f) {
                        Some(x) => x.1.push(edit),
                        None => by_file.push((f, vec![edit])),
                    }
                }
                let changes: Vec<String> = by_file
                    .iter()
                    .map(|(f, edits)| {
                        format!("{}:[{}]", q(&uri_of(Path::new(&p.index.files[*f].path))), edits.join(","))
                    })
                    .collect();
                answer(id, &format!("{{\"changes\":{{{}}}}}", changes.join(",")));
            }
            "textDocument/documentSymbol" => {
                let p = s.program_of(&path);
                answer(id, &symbols(&p, &path));
            }
            "textDocument/completion" => {
                let (line, col) = place(&s);
                let p = s.program_of(&path);
                answer(id, &completion(&p, &path, line, col));
            }
            "textDocument/semanticTokens/full" => {
                let p = s.program_of(&path);
                answer(id, &tokens(&p, &path));
            }
            "textDocument/inlayHint" => {
                let r = params.get("range");
                let p = s.program_of(&path);
                answer(id, &hints(&p, &path, num(r.get("start").get("line")) + 1, num(r.get("end").get("line")) + 1));
            }
            // (Anything else that wants an answer is told there is none.)
            _ if *id != Json::Null && !method.is_empty() => {
                send(&format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":-32601,\"message\":\"mote lsp does not answer {}\"}}}}",
                    id.compact(),
                    method.replace('"', "")
                ));
            }
            _ => {}
        }
    }
    std::process::ExitCode::SUCCESS
}
