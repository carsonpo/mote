//! What is declared where, for an editor: every name a program's files declare, with the line
//! that declares it, the comment written above it, and how far it is known; and from a place in
//! a file, the declaration that place means. It reads tokens (`toks.rs`), not the syntax tree:
//! a file that does not parse yet still answers. Types come from the checker when the program
//! compiles (`types::SEEN`); nothing here needs them.

use crate::toks::{scan, Tok, K};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    State,
    Derive,
    Resource,
    Let,
    Param,
    Fn,
    Action,
    Rule,
    Component,
    Shape,
    Model,
    Field,
    Test,
    /// A part of the runtime's own dialect (`part NAME`), and a name it gives (`fn x() as NAME`).
    Part,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::State => "state",
            Kind::Derive => "derive",
            Kind::Resource => "resource",
            Kind::Let => "let",
            Kind::Param => "parameter",
            Kind::Fn => "fn",
            Kind::Action => "action",
            Kind::Rule => "rule",
            Kind::Component => "component",
            Kind::Shape => "shape",
            Kind::Model => "model",
            Kind::Field => "field",
            Kind::Test => "test",
            Kind::Part => "part",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Decl {
    pub name: String,
    pub kind: Kind,
    pub file: usize,
    pub line: u32,
    pub col: u32,
    /// The words before `fn` and the like: "server", "server live", "off", "local"…
    pub said: String,
    /// The declaration as it is written, on one line: `server fn save(note: Note): id requires signedIn`.
    pub detail: String,
    /// The comment lines directly above it (and the one after it on its line), without their slashes.
    pub doc: String,
    /// The lines it is known in, of its own file (both ends included); none: the whole program.
    pub within: Option<(u32, u32)>,
    /// A field's shape or model, a parameter's fn or component.
    pub of: String,
    /// For what holds others (a fn's body, a shape's fields): the last line of it.
    pub end: u32,
}

/// One line of a program: where its tokens are, and how far it is indented.
#[derive(Clone, Debug)]
struct Line {
    line: u32,
    indent: u32,
    from: usize,
    to: usize,
}

pub struct File {
    pub path: String,
    pub text: String,
    pub toks: Vec<Tok>,
    lines: Vec<Line>,
}

#[derive(Default)]
pub struct Index {
    pub files: Vec<File>,
    pub decls: Vec<Decl>,
}

const BEFORE: &[&str] = &["off", "main", "server", "live", "extern", "local", "job", "wasm", "rust", "wants", "pure"];

/// The words that begin a line and are not names: for colouring, and so that a name is not looked up.
pub const WORDS: &[&str] = &[
    "state",
    "derive",
    "resource",
    "live",
    "let",
    "fn",
    "action",
    "rule",
    "component",
    "shape",
    "model",
    "task",
    "watch",
    "every",
    "after",
    "if",
    "else",
    "for",
    "in",
    "while",
    "return",
    "break",
    "continue",
    "match",
    "use",
    "app",
    "route",
    "server",
    "off",
    "main",
    "extern",
    "local",
    "job",
    "wasm",
    "rust",
    "wants",
    "atomic",
    "test",
    "expect",
    "given",
    "migrate",
    "persist",
    "requires",
    "limit",
    "per",
    "by",
    "newest",
    "confirmed",
    "readonly",
    "dropped",
    "index",
    "unique",
    "check",
    "read",
    "add",
    "change",
    "remove",
    "key",
    "hidden",
    "private",
    "was",
    "shortcut",
    "fill",
    "slot",
    "try",
    "on",
    "start",
    "stop",
    "before",
    "fns",
    "part",
    "needs",
    "uses",
    "host",
    "short",
    "as",
    "wait",
    "catch",
    "finally",
    "new",
    "typeof",
    "true",
    "false",
    "none",
    "and",
    "or",
    "not",
    "fail",
    "always",
    "then",
    "anyone",
    "at",
    "call",
    "from",
    "battery",
];

impl File {
    pub fn new(path: &str, text: &str) -> File {
        let toks = scan(text);
        let mut lines: Vec<Line> = Vec::new();
        for (i, t) in toks.iter().enumerate() {
            if t.first {
                if let Some(l) = lines.last_mut() {
                    l.to = i;
                }
                lines.push(Line { line: t.line, indent: t.col - 1, from: i, to: toks.len() });
            }
        }
        File { path: path.to_string(), text: text.to_string(), toks, lines }
    }

    /// The token at a place (a column just past its end counts: the caret after a word is on it).
    pub fn at(&self, line: u32, col: u32) -> Option<usize> {
        let on = |t: &&Tok| t.line == line && t.col <= col && col <= t.col + t.len;
        let found: Vec<&Tok> = self.toks.iter().filter(on).collect();
        let best = found
            .iter()
            .find(|t| t.k == K::Id && col < t.col + t.len)
            .or(found.iter().find(|t| t.k == K::Id))
            .or(found.first())?;
        self.toks.iter().position(|t| std::ptr::eq(t, *best))
    }

    fn line_of(&self, line: u32) -> Option<usize> {
        self.lines.iter().rposition(|l| l.line <= line)
    }

    /// The last line of what is written under line `i` (itself, if nothing is).
    fn under(&self, i: usize) -> u32 {
        let mut end = self.lines[i].line;
        for l in &self.lines[i + 1..] {
            if l.indent <= self.lines[i].indent {
                break;
            }
            end = l.line;
        }
        // (A line's own tokens may run over several lines, inside brackets.)
        let last = self.lines.iter().find(|l| l.line > end).map(|l| l.from).unwrap_or(self.toks.len());
        self.toks[..last].last().map(|t| t.line.max(end)).unwrap_or(end)
    }

    /// The last line of the block line `i` stands in.
    fn block_end(&self, i: usize) -> u32 {
        let indent = self.lines[i].indent;
        match self.lines[..i].iter().rposition(|l| l.indent < indent) {
            Some(p) => self.under(p),
            None => self.toks.last().map(|t| t.line).unwrap_or(1),
        }
    }

    /// The comment written for the line at `i`: the lines of `//` directly above it, as far as
    /// a line that is not a comment, and what follows it on its own line.
    fn doc(&self, i: usize) -> String {
        let l = &self.lines[i];
        let mut above: Vec<String> = Vec::new();
        let mut want = l.line;
        for t in self.toks[..l.from].iter().rev() {
            if t.k != K::Comment || t.line + 1 != want || t.col - 1 != l.indent {
                break;
            }
            // (A comment after code on its line is that line's, not the next one's.)
            if self.toks.iter().any(|o| o.line == t.line && o.k != K::Comment) {
                break;
            }
            above.push(strip(&t.text));
            want = t.line;
        }
        above.reverse();
        if let Some(t) = self.toks[l.from..l.to].iter().find(|t| t.k == K::Comment && t.line == l.line) {
            above.push(strip(&t.text));
        }
        // (A rule drawn with dashes is not words.)
        above.retain(|a| !a.chars().all(|c| "-=*~ ".contains(c)) || a.is_empty());
        above.join("\n").trim().to_string()
    }

    /// The line as written, its comment aside, on one line.
    fn written(&self, i: usize) -> String {
        let l = &self.lines[i];
        let src: Vec<&str> = self.text.lines().collect();
        let mut out = String::new();
        let last =
            self.toks[l.from..l.to].iter().filter(|t| t.k != K::Comment).last().map(|t| t.line).unwrap_or(l.line);
        for n in l.line..=last.min(l.line + 6) {
            let mut text = src.get(n as usize - 1).copied().unwrap_or("");
            if let Some(c) = self.toks.iter().find(|t| t.line == n && t.k == K::Comment) {
                let cut: usize = text.char_indices().nth(c.col as usize - 1).map(|x| x.0).unwrap_or(text.len());
                text = &text[..cut];
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(text.trim());
        }
        if out.chars().count() > 240 {
            out = out.chars().take(237).collect::<String>() + "…";
        }
        out
    }
}

fn strip(comment: &str) -> String {
    let c = comment.trim_start_matches('/');
    c.strip_prefix(' ').unwrap_or(c).trim_end().to_string()
}

impl Index {
    pub fn new(files: Vec<(String, String)>) -> Index {
        let mut ix = Index { files: files.iter().map(|(p, t)| File::new(p, t)).collect(), decls: Vec::new() };
        for f in 0..ix.files.len() {
            let found = declared(&ix.files[f], f);
            ix.decls.extend(found);
        }
        ix
    }

    pub fn file(&self, path: &str) -> Option<usize> {
        self.files.iter().position(|f| f.path == path)
    }

    /// The declaration the word at token `t` of `file` means. `type_of`: the type the checker
    /// gave the name at a place (as text), if it has one.
    pub fn resolve(&self, file: usize, t: usize, type_of: &dyn Fn(usize, u32, u32) -> Option<String>) -> Option<&Decl> {
        let f = &self.files[file];
        let tok = &f.toks[t];
        if tok.k != K::Id {
            return None;
        }
        let prev = t.checked_sub(1).map(|p| &f.toks[p]).filter(|p| p.line == tok.line || p.depth > 0);
        // `a.b`: a field of what `a` is.
        if let Some(dot) = prev.filter(|p| p.k == K::P && (p.text == "." || p.text == "?.")) {
            let _ = dot;
            let base = f.toks.get(t.wrapping_sub(2))?;
            let ty = if base.k == K::Id { type_of(file, base.line, base.col) } else { None };
            let ty = ty.or_else(|| {
                // (Not compiled yet: what the name's own declaration says its type is.)
                let b = self.resolve(file, t - 2, type_of)?;
                b.detail.split_once(':').map(|(_, t)| t.split(['=', ')', ',']).next().unwrap_or("").trim().to_string())
            })?;
            let name = ty.trim_end_matches(['?', ']', '[']).to_string();
            return self.decls.iter().find(|d| d.kind == Kind::Field && d.of == name && d.name == tok.text);
        }
        let li = f.line_of(tok.line)?;
        let l = &f.lines[li];
        let head = &f.toks[l.from];
        let next = f.toks.get(t + 1);
        // `Card title="x"`: a parameter of the component the line begins with.
        if next.is_some_and(|n| n.k == K::P && n.text == "=" && n.col == tok.col + tok.len)
            && t > l.from
            && tok.depth == 0
        {
            if head.text.starts_with(char::is_uppercase) {
                return self.decls.iter().find(|d| d.kind == Kind::Param && d.of == head.text && d.name == tok.text);
            }
            return None;
        }
        // The name where it is declared is itself.
        if let Some(d) = self.decls.iter().find(|d| d.file == file && d.line == tok.line && d.col == tok.col) {
            return Some(d);
        }
        // What is known here by that name: the nearest block's, the latest before this place;
        // else the program's.
        let near = self
            .decls
            .iter()
            .filter(|d| d.name == tok.text && d.file == file && d.kind != Kind::Field)
            .filter(|d| d.within.is_some_and(|(a, b)| a <= tok.line && tok.line <= b))
            .filter(|d| d.kind != Kind::Let || (d.line, d.col) <= (tok.line, tok.col))
            .max_by_key(|d| (d.within.map(|w| w.0).unwrap_or(0), d.line, d.col));
        if near.is_some() {
            return near;
        }
        let whole = self.decls.iter().filter(|d| d.name == tok.text && d.within.is_none() && d.kind != Kind::Field);
        let mut whole: Vec<&Decl> = whole.collect();
        whole.sort_by_key(|d| d.file != file);
        whole.first().copied()
    }

    /// Every place the declaration is meant, its own included: (file, line, col, length).
    pub fn uses(&self, d: &Decl, type_of: &dyn Fn(usize, u32, u32) -> Option<String>) -> Vec<(usize, u32, u32, u32)> {
        let mut out = Vec::new();
        for (fi, f) in self.files.iter().enumerate() {
            if d.within.is_some() && fi != d.file {
                continue;
            }
            for (ti, t) in f.toks.iter().enumerate() {
                if t.k == K::Id && t.text == d.name {
                    if let Some(found) = self.resolve(fi, ti, type_of) {
                        if std::ptr::eq(found, d) {
                            out.push((fi, t.line, t.col, t.len));
                        }
                    }
                }
            }
        }
        out
    }

    /// The names known at a place, for an editor to offer: the nearest first.
    pub fn known(&self, file: usize, line: u32) -> Vec<&Decl> {
        let mut out: Vec<&Decl> = self
            .decls
            .iter()
            .filter(|d| d.kind != Kind::Field && d.kind != Kind::Test)
            .filter(|d| match d.within {
                Some((a, b)) => d.file == file && a <= line && line <= b && (d.kind != Kind::Let || d.line <= line),
                None => true,
            })
            .collect();
        out.sort_by_key(|d| (d.within.is_none(), d.file != file, std::cmp::Reverse(d.line)));
        let mut seen = std::collections::HashSet::new();
        out.retain(|d| seen.insert(d.name.clone()));
        out
    }
}

/// The parameters written between the brackets that open at token `open`: (token, `name: type`).
fn params(f: &File, open: usize, to: usize) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let depth = f.toks[open].depth + 1;
    let mut i = open + 1;
    let mut fresh = true;
    while i < to {
        let t = &f.toks[i];
        if t.depth < depth {
            break;
        }
        if t.depth == depth && t.k == K::P && t.text == "," {
            fresh = true;
        } else if fresh && t.depth == depth && t.k == K::Id {
            let mut j = i + 1;
            while j < to && !(f.toks[j].depth < depth || (f.toks[j].depth == depth && f.toks[j].text == ",")) {
                j += 1;
            }
            let text: Vec<&str> = f.toks[i..j].iter().map(|t| t.text.as_str()).collect();
            out.push((i, join(&text)));
            fresh = false;
        } else if t.k != K::Comment {
            fresh = false;
        }
        i += 1;
    }
    out
}

/// Tokens as one would write them: `note : Note [ ]` is `note: Note[]`.
fn join(words: &[&str]) -> String {
    let mut o = String::new();
    for (i, w) in words.iter().enumerate() {
        let tight = matches!(*w, ":" | "," | ")" | "]" | "?" | "." | "[" | "(") || i == 0;
        let after_open = i > 0 && matches!(words[i - 1], "(" | "[" | "." | "{");
        if !tight && !after_open {
            o.push(' ');
        }
        o.push_str(w);
    }
    o
}

fn declared(f: &File, file: usize) -> Vec<Decl> {
    let mut out: Vec<Decl> = Vec::new();
    // The fn, component, shape or model each deeper line is in: (indent, kind, name).
    let mut inside: Vec<(u32, Kind, String)> = Vec::new();
    for (i, l) in f.lines.iter().enumerate() {
        while inside.last().is_some_and(|(indent, _, _)| *indent >= l.indent) {
            inside.pop();
        }
        let toks = &f.toks[l.from..l.to];
        let mut k = 0;
        let mut said: Vec<&str> = Vec::new();
        while k < toks.len()
            && toks[k].k == K::Id
            && BEFORE.contains(&toks[k].text.as_str())
            && toks.get(k + 1).is_some_and(|n| n.k == K::Id)
        {
            // (`live count = …` is a declaration of its own, not a word before one.)
            if toks[k].text == "live" && !matches!(toks[k + 1].text.as_str(), "fn") {
                break;
            }
            said.push(&toks[k].text);
            k += 1;
        }
        let Some(word) = toks.get(k).filter(|t| t.k == K::Id) else { continue };
        let name = toks.get(k + 1);
        let under = f.under(i);
        let top = l.indent == 0;
        // Known in the block it is written in; a declaration at a file's margin, in the whole program.
        let block = if top {
            None
        } else {
            Some((
                f.lines[..i].iter().rposition(|p| p.indent < l.indent).map(|p| f.lines[p].line).unwrap_or(1),
                f.block_end(i),
            ))
        };
        let mut decl = |kind: Kind, t: &Tok, within: Option<(u32, u32)>, detail: String, of: &str, doc: String| {
            out.push(Decl {
                name: t.text.clone(),
                kind,
                file,
                line: t.line,
                col: t.col,
                said: said.join(" "),
                detail,
                doc,
                within,
                of: of.to_string(),
                end: under,
            });
        };
        // `x => …`, `(a, b) => …`, `else err => …`: known to the end of the line and what is under it.
        for (j, t) in toks.iter().enumerate() {
            if t.text != "=>" || j == 0 {
                continue;
            }
            let before = &toks[j - 1];
            if before.k == K::Id {
                decl(
                    Kind::Let,
                    before,
                    Some((before.line, under.max(before.line))),
                    format!("{} (handed to this fn)", before.text),
                    "",
                    String::new(),
                );
            } else if before.text == ")" {
                if let Some(open) = toks[..j - 1].iter().rposition(|o| o.text == "(" && o.depth == before.depth) {
                    for (p, text) in params(f, l.from + open, l.from + j) {
                        decl(
                            Kind::Let,
                            &f.toks[p],
                            Some((f.toks[p].line, under.max(f.toks[p].line))),
                            format!("{text} (handed to this fn)"),
                            "",
                            String::new(),
                        );
                    }
                }
            }
        }
        let kind = match (word.text.as_str(), said.last().copied()) {
            ("state", _) => Some(Kind::State),
            ("derive", _) => Some(Kind::Derive),
            ("resource" | "live", _) => Some(Kind::Resource),
            ("fn", _) => Some(Kind::Fn),
            ("action", _) => Some(Kind::Action),
            ("task", _) if name.is_some_and(|n| n.k == K::Id && n.line == word.line) => Some(Kind::Action),
            ("rule", _) => Some(Kind::Rule),
            ("component", _) => Some(Kind::Component),
            ("shape", _) => Some(Kind::Shape),
            ("model", _) => Some(Kind::Model),
            ("part", _) if top => Some(Kind::Part),
            _ => None,
        };
        if let (Some(kind), Some(name)) = (kind, name.filter(|n| n.k == K::Id && n.line == word.line)) {
            decl(kind, name, block, f.written(i), "", f.doc(i));
            // Its parameters, known in what is written under it (and on its own line).
            if let Some(open) = toks.get(k + 2).filter(|t| t.text == "(") {
                let at = l.from + k + 2;
                let _ = open;
                for (p, text) in params(f, at, l.to) {
                    decl(Kind::Param, &f.toks[p], Some((l.line, under)), text, &name.text, String::new());
                }
            }
            if matches!(kind, Kind::Fn | Kind::Action | Kind::Component | Kind::Shape | Kind::Model | Kind::Rule) {
                inside.push((l.indent, kind, name.text.clone()));
            }
            // (The runtime's dialect: `fn hold(node) as PH` gives the part's name to the fn.)
            if let Some(a) = toks.iter().position(|t| t.k == K::Id && t.text == "as") {
                if let Some(alias) = toks
                    .get(a + 1)
                    .filter(|t| t.k == K::Id && inside.iter().any(|x| x.1 == Kind::Part) || top && kind == Kind::Part)
                {
                    decl(Kind::Part, alias, None, f.written(i), "", f.doc(i));
                }
            }
            if kind == Kind::Part {
                inside.push((l.indent, kind, name.text.clone()));
            }
            continue;
        }
        match word.text.as_str() {
            // `server before Note.add(n)`, `server route POST "/x"(req)`, `server on usage(batch)`: what it is handed.
            _ if said.first() == Some(&"server") || word.text == "migrate" => {
                if let Some(open) = toks.iter().position(|t| t.text == "(" && t.depth == 0) {
                    for (p, text) in params(f, l.from + open, l.to) {
                        decl(Kind::Param, &f.toks[p], Some((l.line, under)), text, "", String::new());
                    }
                }
            }
            "let" => {
                if let Some(n) = name.filter(|n| n.k == K::Id) {
                    // (At a file's margin, among markup: known to the end of the file.)
                    let within = block.or(Some((l.line, u32::MAX)));
                    decl(Kind::Let, n, within, f.written(i), "", f.doc(i));
                }
            }
            "for" => {
                let mut j = k + 1;
                while let Some(t) = toks.get(j).filter(|t| t.text != "in") {
                    if t.k == K::Id {
                        decl(Kind::Let, t, Some((l.line, under)), f.written(i), "", String::new());
                    }
                    j += 1;
                }
            }
            "test" => {
                if let Some(n) = name.filter(|n| n.k == K::Str) {
                    decl(Kind::Test, n, None, f.written(i), "", f.doc(i));
                }
            }
            // A field of the shape or model this line is directly under: `title: string`.
            _ if toks.get(k + 1).is_some_and(|t| t.text == ":") && k == 0 => {
                if let Some((_, Kind::Shape | Kind::Model, of)) = inside.last() {
                    let of = of.clone();
                    decl(Kind::Field, word, None, f.written(i), &of, f.doc(i));
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ix(src: &str) -> Index {
        Index::new(vec![("a.mote".into(), src.into())])
    }
    fn means(ix: &Index, line: u32, col: u32) -> String {
        let t = ix.files[0].at(line, col).unwrap();
        ix.resolve(0, t, &|_, _, _| None)
            .map(|d| format!("{} {} at {}:{}", d.kind.word(), d.name, d.line, d.col))
            .unwrap_or("nothing".into())
    }

    #[test]
    fn a_name_means_the_nearest_declaration() {
        let src = "// How many there are.\n// Kept between visits.\nstate n = 0 persist\n\nfn double(n: number): number\n  let m = n * 2\n  return m\n\ntext `${n} ${double(n)}`\n";
        let ix = ix(src);
        assert_eq!(means(&ix, 6, 11), "parameter n at 5:11");
        assert_eq!(means(&ix, 7, 10), "let m at 6:7");
        assert_eq!(means(&ix, 9, 9), "state n at 3:7");
        assert_eq!(means(&ix, 9, 14), "fn double at 5:4");
        let n = ix.decls.iter().find(|d| d.kind == Kind::State).unwrap();
        assert_eq!(n.doc, "How many there are.\nKept between visits.");
        assert_eq!(n.detail, "state n = 0 persist");
        assert_eq!(ix.uses(n, &|_, _, _| None).len(), 3);
    }

    #[test]
    fn fields_parameters_of_components_and_fns_handed_in() {
        let src = "shape Note\n  // What it says.\n  title: string\n\ncomponent Card(note: Note, wide: bool)\n  text note.title\n\nstate all: Note[] = []\nfor one in all\n  Card note=one wide=true\ntext all.map(x => x.title).join(\", \")\n";
        let ix = ix(src);
        assert_eq!(means(&ix, 6, 13), "field title at 3:3");
        assert_eq!(means(&ix, 10, 3), "component Card at 5:11");
        assert_eq!(means(&ix, 10, 8), "parameter note at 5:16");
        assert_eq!(means(&ix, 10, 13), "let one at 9:5");
        assert_eq!(means(&ix, 11, 19), "let x at 11:14");
        let f = ix.decls.iter().find(|d| d.kind == Kind::Field).unwrap();
        assert_eq!((f.doc.as_str(), f.of.as_str()), ("What it says.", "Note"));
    }

    #[test]
    fn what_a_component_declares_is_its_own() {
        let src = "component A\n  state open = false\n  text `${open}`\n\ncomponent B\n  text `${open}`\n";
        let ix = ix(src);
        assert_eq!(means(&ix, 3, 12), "state open at 2:9");
        assert_eq!(means(&ix, 6, 12), "nothing");
    }
}
