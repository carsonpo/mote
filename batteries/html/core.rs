//! HTML read as a browser reads it, and made safe to show: the `html` battery's core.
//!
//! Three parts, in this file and the two it takes in:
//!   - this one: the tokenizer and the tree builder of the HTML standard
//!     (https://html.spec.whatwg.org/#parsing), followed closely: every state of
//!     the tokenizer but the few that only report errors, the named character
//!     references, every insertion mode, the list of active formatting elements and
//!     the adoption agency, foster parenting, and foreign content (SVG and MathML) as
//!     far as where it ends. A document's tree is made the way a browser makes it, so
//!     what is kept of a message is what its reader would have seen.
//!   - `clean.rs`: the tree held to an allow-list (elements, attributes, addresses,
//!     CSS properties and values), and written out again from the tree, never from the
//!     text it came from; and the tree as plain text.
//!   - `css.rs`: CSS read into tokens and written out again from them.
//!
//! No `std`: `core` and `alloc` only, so the same code is the battery's wasm and is
//! compiled into the compiler's tests.

use alloc::collections::VecDeque;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[allow(clippy::all)]
mod entities {
    include!("entities.rs");
}
#[path = "clean.rs"]
pub mod clean;
#[path = "css.rs"]
pub mod css;

// ---------------------------------------------------------------------------------------------
// Tokens

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Doctype { name: Option<String>, public: Option<String>, system: Option<String>, quirks: bool },
    Start { name: String, attrs: Vec<(String, String)>, selfclose: bool },
    End { name: String },
    Comment(String),
    Chars(String),
    Eof,
}

/// The tokenizer's content state, which the tree builder sets after some start tags.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Content {
    Data,
    Rcdata,
    Rawtext,
    Script,
    Plaintext,
}

fn ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0C' | ' ')
}

/// Code points 0x80 to 0x9F as a numeric reference: what windows-1252 has there.
const C1: [u32; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D,
    0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D,
    0x017E, 0x0178,
];

pub struct Tokenizer {
    s: Vec<char>,
    at: usize,
    pub content: Content,
    /// The name of the last start tag, for the end tag that ends RCDATA, RAWTEXT or a script.
    pub last_start: String,
    /// Whether `<![CDATA[` opens a section (the adjusted current node is not HTML).
    pub cdata: bool,
    queue: VecDeque<Tok>,
}

impl Tokenizer {
    pub fn new(text: &str) -> Tokenizer {
        // Newlines normalised: CR LF and CR alone are LF.
        let mut s = Vec::with_capacity(text.len());
        let mut cs = text.chars().peekable();
        while let Some(c) = cs.next() {
            if c == '\r' {
                if cs.peek() == Some(&'\n') {
                    cs.next();
                }
                s.push('\n');
            } else {
                s.push(c);
            }
        }
        Tokenizer { s, at: 0, content: Content::Data, last_start: String::new(), cdata: false, queue: VecDeque::new() }
    }

    fn peek(&self, k: usize) -> Option<char> {
        self.s.get(self.at + k).copied()
    }

    /// Whether the input here starts with `word`, in any case of ASCII letters.
    fn starts_ci(&self, word: &str) -> bool {
        let mut i = self.at;
        for w in word.chars() {
            match self.s.get(i) {
                Some(c) if c.to_ascii_lowercase() == w.to_ascii_lowercase() => i += 1,
                _ => return false,
            }
        }
        true
    }

    fn starts(&self, word: &str) -> bool {
        let mut i = self.at;
        for w in word.chars() {
            if self.s.get(i) != Some(&w) {
                return false;
            }
            i += 1;
        }
        true
    }

    pub fn next(&mut self) -> Tok {
        if let Some(t) = self.queue.pop_front() {
            return t;
        }
        let mut text = String::new();
        let tok = match self.content {
            Content::Data => self.data(&mut text),
            Content::Rcdata => self.raw(&mut text, true),
            Content::Rawtext => self.raw(&mut text, false),
            Content::Script => self.script(&mut text),
            Content::Plaintext => {
                while let Some(c) = self.peek(0) {
                    self.at += 1;
                    text.push(if c == '\0' { '\u{FFFD}' } else { c });
                }
                Tok::Eof
            }
        };
        if text.is_empty() {
            tok
        } else {
            self.queue.push_back(tok);
            Tok::Chars(text)
        }
    }

    /// The data state: text up to the next tag, comment or doctype, which is returned.
    fn data(&mut self, text: &mut String) -> Tok {
        loop {
            let Some(c) = self.peek(0) else { return Tok::Eof };
            match c {
                '&' => {
                    self.at += 1;
                    self.charref(text, None);
                }
                '<' => {
                    if let Some(t) = self.tag_open(text) {
                        return t;
                    }
                }
                // (A NUL in the data state is a parse error, and the tree builder drops it.)
                '\0' => self.at += 1,
                _ => {
                    self.at += 1;
                    text.push(c);
                }
            }
        }
    }

    /// At a `<` in the data state: a token, or None when it was text (then pushed).
    fn tag_open(&mut self, text: &mut String) -> Option<Tok> {
        self.at += 1;
        match self.peek(0) {
            Some('!') => {
                self.at += 1;
                if self.starts("--") {
                    self.at += 2;
                    return Some(self.comment());
                }
                if self.starts_ci("doctype") {
                    self.at += 7;
                    return Some(self.doctype());
                }
                if self.cdata && self.starts("[CDATA[") {
                    self.at += 7;
                    while self.at < self.s.len() {
                        if self.starts("]]>") {
                            self.at += 3;
                            return None;
                        }
                        text.push(self.s[self.at]);
                        self.at += 1;
                    }
                    return None;
                }
                Some(self.bogus())
            }
            Some('/') => {
                self.at += 1;
                match self.peek(0) {
                    Some(c) if c.is_ascii_alphabetic() => self.tag(true),
                    Some('>') => {
                        self.at += 1;
                        None
                    }
                    None => {
                        text.push_str("</");
                        None
                    }
                    _ => Some(self.bogus()),
                }
            }
            Some(c) if c.is_ascii_alphabetic() => self.tag(false),
            Some('?') => Some(self.bogus()),
            _ => {
                text.push('<');
                None
            }
        }
    }

    /// A bogus comment: up to the next `>`.
    fn bogus(&mut self) -> Tok {
        let mut c = String::new();
        while let Some(ch) = self.peek(0) {
            self.at += 1;
            if ch == '>' {
                break;
            }
            c.push(if ch == '\0' { '\u{FFFD}' } else { ch });
        }
        Tok::Comment(c)
    }

    /// After `<!--`: the comment, ended by `-->`, `--!>`, `<!-->`-like starts, or the end.
    fn comment(&mut self) -> Tok {
        // `<!-->` and `<!--->` are empty comments.
        if self.starts(">") {
            self.at += 1;
            return Tok::Comment(String::new());
        }
        if self.starts("->") {
            self.at += 2;
            return Tok::Comment(String::new());
        }
        let mut c = String::new();
        while self.at < self.s.len() {
            if self.starts("-->") {
                self.at += 3;
                return Tok::Comment(c);
            }
            if self.starts("--!>") {
                self.at += 4;
                return Tok::Comment(c);
            }
            let ch = self.s[self.at];
            c.push(if ch == '\0' { '\u{FFFD}' } else { ch });
            self.at += 1;
        }
        Tok::Comment(c)
    }

    /// After `<!DOCTYPE`: up to the next `>`, read loosely for the name and identifiers.
    fn doctype(&mut self) -> Tok {
        let mut body = String::new();
        let mut closed = false;
        while let Some(ch) = self.peek(0) {
            self.at += 1;
            if ch == '>' {
                closed = true;
                break;
            }
            body.push(ch);
        }
        let mut quirks = !closed;
        let mut words = Vec::new();
        let b: Vec<char> = body.chars().collect();
        let mut i = 0;
        while i < b.len() {
            if ws(b[i]) {
                i += 1;
            } else if b[i] == '"' || b[i] == '\'' {
                let q = b[i];
                let mut w = String::new();
                i += 1;
                while i < b.len() && b[i] != q {
                    w.push(b[i]);
                    i += 1;
                }
                if i >= b.len() {
                    quirks = true;
                }
                i += 1;
                words.push((w, true));
            } else {
                let mut w = String::new();
                while i < b.len() && !ws(b[i]) && b[i] != '"' && b[i] != '\'' {
                    w.push(b[i].to_ascii_lowercase());
                    i += 1;
                }
                words.push((w, false));
            }
        }
        let name = words.first().filter(|w| !w.1).map(|w| w.0.clone());
        if name.is_none() {
            quirks = true;
        }
        let (mut public, mut system) = (None, None);
        if let Some((k, false)) = words.get(1) {
            match k.as_str() {
                "public" => {
                    public = words.get(2).filter(|w| w.1).map(|w| w.0.clone());
                    if public.is_none() {
                        quirks = true;
                    }
                    system = words.get(3).filter(|w| w.1).map(|w| w.0.clone());
                }
                "system" => {
                    system = words.get(2).filter(|w| w.1).map(|w| w.0.clone());
                    if system.is_none() {
                        quirks = true;
                    }
                }
                _ => quirks = true,
            }
        }
        Tok::Doctype { name, public, system, quirks }
    }

    /// A tag's name and attributes, after `<` or `</` (at its first letter). None when the
    /// input ends inside it (then nothing is emitted).
    fn tag(&mut self, end: bool) -> Option<Tok> {
        let mut name = String::new();
        loop {
            match self.peek(0) {
                None => {
                    self.at = self.s.len();
                    return Some(Tok::Eof);
                }
                Some(c) if ws(c) || c == '/' || c == '>' => break,
                Some(c) => {
                    self.at += 1;
                    name.push(if c == '\0' { '\u{FFFD}' } else { c.to_ascii_lowercase() });
                }
            }
        }
        self.attrs_then(name, end)
    }

    /// From the before-attribute-name state to the end of the tag.
    fn attrs_then(&mut self, name: String, end: bool) -> Option<Tok> {
        let mut attrs: Vec<(String, String)> = Vec::new();
        let mut selfclose = false;
        loop {
            // Before an attribute's name.
            while self.peek(0).is_some_and(ws) {
                self.at += 1;
            }
            let Some(c) = self.peek(0) else { return Some(Tok::Eof) };
            if c == '>' {
                self.at += 1;
                break;
            }
            if c == '/' {
                self.at += 1;
                if self.peek(0) == Some('>') {
                    self.at += 1;
                    selfclose = true;
                    break;
                }
                continue;
            }
            // The name (a first `=` is part of it).
            let mut an = String::new();
            if c == '=' {
                an.push('=');
                self.at += 1;
            }
            loop {
                match self.peek(0) {
                    None => return Some(Tok::Eof),
                    Some(c) if ws(c) || c == '/' || c == '>' || c == '=' => break,
                    Some(c) => {
                        self.at += 1;
                        an.push(if c == '\0' { '\u{FFFD}' } else { c.to_ascii_lowercase() });
                    }
                }
            }
            // After the name.
            while self.peek(0).is_some_and(ws) {
                self.at += 1;
            }
            let mut value = String::new();
            if self.peek(0) == Some('=') {
                self.at += 1;
                while self.peek(0).is_some_and(ws) {
                    self.at += 1;
                }
                match self.peek(0) {
                    None => return Some(Tok::Eof),
                    Some(q @ ('"' | '\'')) => {
                        self.at += 1;
                        loop {
                            match self.peek(0) {
                                None => return Some(Tok::Eof),
                                Some(c) if c == q => {
                                    self.at += 1;
                                    break;
                                }
                                Some('&') => {
                                    self.at += 1;
                                    self.charref(&mut value, Some(q));
                                }
                                Some(c) => {
                                    self.at += 1;
                                    value.push(if c == '\0' { '\u{FFFD}' } else { c });
                                }
                            }
                        }
                        // After a quoted value: a space, `/` or `>`; anything else begins the next name.
                    }
                    Some('>') => {}
                    Some(_) => loop {
                        match self.peek(0) {
                            None => return Some(Tok::Eof),
                            Some(c) if ws(c) || c == '>' => break,
                            Some('&') => {
                                self.at += 1;
                                self.charref(&mut value, Some('>'));
                            }
                            Some(c) => {
                                self.at += 1;
                                value.push(if c == '\0' { '\u{FFFD}' } else { c });
                            }
                        }
                    },
                }
            }
            if !attrs.iter().any(|a| a.0 == an) {
                attrs.push((an, value));
            }
        }
        Some(if end { Tok::End { name } } else { Tok::Start { name, attrs, selfclose } })
    }

    /// After `&`: a character reference, put into `out` (or the `&` itself). `attr` is
    /// Some in an attribute's value, where `&name` followed by `=` or a letter or digit
    /// and not ended by `;` is left as it is.
    fn charref(&mut self, out: &mut String, attr: Option<char>) {
        match self.peek(0) {
            Some('#') => {
                let start = self.at;
                self.at += 1;
                let hex = matches!(self.peek(0), Some('x' | 'X'));
                if hex {
                    self.at += 1;
                }
                let mut n: u32 = 0;
                let mut digits = 0;
                while let Some(c) = self.peek(0) {
                    let d = if hex { c.to_digit(16) } else { c.to_digit(10) };
                    let Some(d) = d else { break };
                    n = n.saturating_mul(if hex { 16 } else { 10 }).saturating_add(d);
                    digits += 1;
                    self.at += 1;
                }
                if digits == 0 {
                    self.at = start;
                    out.push('&');
                    return;
                }
                if self.peek(0) == Some(';') {
                    self.at += 1;
                }
                let n = match n {
                    0 => 0xFFFD,
                    0x80..=0x9F => C1[(n - 0x80) as usize],
                    0xD800..=0xDFFF => 0xFFFD,
                    n if n > 0x10FFFF => 0xFFFD,
                    n => n,
                };
                out.push(char::from_u32(n).unwrap_or('\u{FFFD}'));
            }
            Some(c) if c.is_ascii_alphanumeric() => {
                // The longest name that the input starts with.
                let mut name = String::new();
                let mut best: Option<(usize, &'static str)> = None;
                let mut i = self.at;
                while i < self.s.len() && name.len() < 33 {
                    let c = self.s[i];
                    if !(c.is_ascii_alphanumeric() || c == ';') {
                        break;
                    }
                    name.push(c);
                    i += 1;
                    if let Ok(k) = entities::ENTITIES.binary_search_by(|e| e.0.cmp(name.as_str())) {
                        best = Some((name.len(), entities::ENTITIES[k].1));
                    }
                    if c == ';' {
                        break;
                    }
                }
                match best {
                    Some((len, value)) => {
                        let ended = self.s[self.at + len - 1] == ';';
                        let after = self.s.get(self.at + len).copied();
                        if attr.is_some() && !ended && after.is_some_and(|c| c == '=' || c.is_ascii_alphanumeric()) {
                            out.push('&');
                            return;
                        }
                        self.at += len;
                        out.push_str(value);
                    }
                    None => out.push('&'),
                }
            }
            _ => out.push('&'),
        }
    }

    /// Whether `</name` at `at` is the end tag of the last start tag (followed by a space, `/` or `>`).
    fn appropriate(&self, at: usize) -> bool {
        if self.s.get(at) != Some(&'<') || self.s.get(at + 1) != Some(&'/') {
            return false;
        }
        let mut i = at + 2;
        for w in self.last_start.chars() {
            match self.s.get(i) {
                Some(c) if c.to_ascii_lowercase() == w => i += 1,
                _ => return false,
            }
        }
        matches!(self.s.get(i), Some(c) if ws(*c) || *c == '/' || *c == '>')
    }

    /// The end tag found by `appropriate`, read through.
    fn take_end(&mut self) -> Tok {
        self.at += 2 + self.last_start.chars().count();
        let name = self.last_start.clone();
        self.content = Content::Data;
        self.attrs_then(name, true).unwrap_or(Tok::Eof)
    }

    /// RCDATA (with character references) or RAWTEXT, up to the end tag.
    fn raw(&mut self, text: &mut String, refs: bool) -> Tok {
        loop {
            let Some(c) = self.peek(0) else { return Tok::Eof };
            if c == '<' && self.appropriate(self.at) {
                return self.take_end();
            }
            self.at += 1;
            if c == '&' && refs {
                self.charref(text, None);
            } else {
                text.push(if c == '\0' { '\u{FFFD}' } else { c });
            }
        }
    }

    /// A script's text, with the standard's escaped and double-escaped states (which say
    /// whether a `</script>` inside `<!-- <script> … -->` ends it), up to its end tag.
    fn script(&mut self, text: &mut String) -> Tok {
        #[derive(PartialEq)]
        enum S {
            Plain,
            Escaped,
            Double,
        }
        let mut st = S::Plain;
        loop {
            let Some(c) = self.peek(0) else { return Tok::Eof };
            match st {
                S::Plain => {
                    if c == '<' && self.appropriate(self.at) {
                        return self.take_end();
                    }
                    if self.starts("<!--") {
                        // `<!--` then, as `-->` may follow at once, still escaped.
                        text.push_str("<!--");
                        self.at += 4;
                        st = S::Escaped;
                        // (`<!-->`: the `>` after the dashes ends the escape again.)
                        if self.peek(0) == Some('>') {
                            st = S::Plain;
                        }
                        continue;
                    }
                }
                S::Escaped => {
                    if c == '<' && self.appropriate(self.at) {
                        return self.take_end();
                    }
                    if self.starts("-->") {
                        text.push_str("-->");
                        self.at += 3;
                        st = S::Plain;
                        continue;
                    }
                    if c == '<' && self.word_is_script(self.at + 1) {
                        st = S::Double;
                        let n = 1 + 6;
                        for _ in 0..n {
                            text.push(self.s[self.at]);
                            self.at += 1;
                        }
                        continue;
                    }
                }
                S::Double => {
                    if self.starts("-->") {
                        text.push_str("-->");
                        self.at += 3;
                        st = S::Plain;
                        continue;
                    }
                    if c == '<' && self.s.get(self.at + 1) == Some(&'/') && self.word_is_script(self.at + 2) {
                        st = S::Escaped;
                        for _ in 0..8 {
                            text.push(self.s[self.at]);
                            self.at += 1;
                        }
                        continue;
                    }
                }
            }
            self.at += 1;
            text.push(if c == '\0' { '\u{FFFD}' } else { c });
        }
    }

    /// Whether the word `script` (any case) stands at `at`, followed by a space, `/` or `>`.
    fn word_is_script(&self, at: usize) -> bool {
        for (k, w) in "script".chars().enumerate() {
            match self.s.get(at + k) {
                Some(c) if c.to_ascii_lowercase() == w => {}
                _ => return false,
            }
        }
        matches!(self.s.get(at + 6), Some(c) if ws(*c) || *c == '/' || *c == '>')
    }
}

// ---------------------------------------------------------------------------------------------
// The tree

pub const HTML: u8 = 0;
pub const SVG: u8 = 1;
pub const MATH: u8 = 2;
const NONE: usize = usize::MAX;

#[derive(Clone, Debug)]
pub enum Kind {
    Doc,
    El { name: String, ns: u8, attrs: Vec<(String, String)> },
    Text(String),
    Comment(String),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: usize,
    pub kids: Vec<usize>,
}

/// A document: node 0 is the document itself.
pub struct Tree {
    pub nodes: Vec<Node>,
    pub quirks: bool,
}

impl Tree {
    pub fn name(&self, n: usize) -> &str {
        match &self.nodes[n].kind {
            Kind::El { name, .. } => name,
            _ => "",
        }
    }
    pub fn ns(&self, n: usize) -> u8 {
        match &self.nodes[n].kind {
            Kind::El { ns, .. } => *ns,
            _ => 255,
        }
    }
    pub fn attr(&self, n: usize, a: &str) -> Option<&str> {
        match &self.nodes[n].kind {
            Kind::El { attrs, .. } => attrs.iter().find(|x| x.0 == a).map(|x| x.1.as_str()),
            _ => None,
        }
    }
    fn is(&self, n: usize, tag: &str) -> bool {
        self.ns(n) == HTML && self.name(n) == tag
    }
    fn is_in(&self, n: usize, tags: &[&str]) -> bool {
        self.ns(n) == HTML && tags.contains(&self.name(n))
    }
    fn detach(&mut self, n: usize) {
        let p = self.nodes[n].parent;
        if p != NONE {
            self.nodes[p].kids.retain(|&k| k != n);
            self.nodes[n].parent = NONE;
        }
    }
    fn append(&mut self, parent: usize, n: usize) {
        self.detach(n);
        self.nodes[n].parent = parent;
        self.nodes[parent].kids.push(n);
    }
    fn insert_before(&mut self, parent: usize, before: usize, n: usize) {
        self.detach(n);
        self.nodes[n].parent = parent;
        let at = self.nodes[parent].kids.iter().position(|&k| k == before).unwrap_or(self.nodes[parent].kids.len());
        self.nodes[parent].kids.insert(at, n);
    }
    fn add(&mut self, kind: Kind) -> usize {
        self.nodes.push(Node { kind, parent: NONE, kids: Vec::new() });
        self.nodes.len() - 1
    }
    /// The first element child of the document's `html` named `tag`.
    pub fn part(&self, tag: &str) -> Option<usize> {
        let html = self.nodes[0].kids.iter().copied().find(|&k| self.is(k, "html"))?;
        self.nodes[html].kids.iter().copied().find(|&k| self.is(k, tag))
    }
}

const SPECIAL: &[&str] = &[
    "address",
    "applet",
    "area",
    "article",
    "aside",
    "base",
    "basefont",
    "bgsound",
    "blockquote",
    "body",
    "br",
    "button",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dir",
    "div",
    "dl",
    "dt",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "iframe",
    "img",
    "input",
    "keygen",
    "li",
    "link",
    "listing",
    "main",
    "marquee",
    "menu",
    "meta",
    "nav",
    "noembed",
    "noframes",
    "noscript",
    "object",
    "ol",
    "p",
    "param",
    "plaintext",
    "pre",
    "script",
    "search",
    "section",
    "select",
    "source",
    "style",
    "summary",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
    "wbr",
    "xmp",
];
const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
const FORMATTING: &[&str] =
    &["a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u"];
const IMPLIED: &[&str] = &["dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc"];
const IMPLIED_ALL: &[&str] = &[
    "caption", "colgroup", "dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc", "tbody", "td",
    "tfoot", "th", "thead", "tr",
];
/// Start tags that end foreign content.
const BREAKOUT: &[&str] = &[
    "b",
    "big",
    "blockquote",
    "body",
    "br",
    "center",
    "code",
    "dd",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "i",
    "img",
    "li",
    "listing",
    "menu",
    "meta",
    "nobr",
    "ol",
    "p",
    "pre",
    "ruby",
    "s",
    "small",
    "span",
    "strong",
    "strike",
    "sub",
    "sup",
    "table",
    "tt",
    "u",
    "ul",
    "var",
];
/// The browsers' limit on how deep the parser nests elements (Chromium's, and WebKit's).
const DEEPEST: usize = 512;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    AfterHead,
    InBody,
    Text,
    InTable,
    InTableText,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InSelect,
    InSelectInTable,
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

#[derive(Clone, Copy, PartialEq)]
enum Fmt {
    Marker,
    El(usize),
}

struct Builder {
    t: Tree,
    tk: Tokenizer,
    open: Vec<usize>,
    afe: Vec<Fmt>,
    head: usize,
    form: usize,
    mode: Mode,
    orig: Mode,
    templates: Vec<Mode>,
    frameset_ok: bool,
    foster: bool,
    table_text: Vec<String>,
    skip_lf: bool,
    done: bool,
}

/// Reads a whole document, as a browser reads one it is given as text (with scripting on,
/// so `noscript` holds text).
pub fn parse(text: &str) -> Tree {
    let mut b = Builder {
        t: Tree { nodes: Vec::new(), quirks: false },
        tk: Tokenizer::new(text),
        open: Vec::new(),
        afe: Vec::new(),
        head: NONE,
        form: NONE,
        mode: Mode::Initial,
        orig: Mode::Initial,
        templates: Vec::new(),
        frameset_ok: true,
        foster: false,
        table_text: Vec::new(),
        skip_lf: false,
        done: false,
    };
    b.t.add(Kind::Doc);
    while !b.done {
        b.tk.cdata = b.open.last().is_some_and(|&n| b.t.ns(n) != HTML);
        let mut tok = b.tk.next();
        if b.skip_lf {
            b.skip_lf = false;
            if let Tok::Chars(s) = &mut tok {
                if s.starts_with('\n') {
                    s.remove(0);
                    if s.is_empty() {
                        continue;
                    }
                }
            }
        }
        b.dispatch(tok);
    }
    b.t
}

fn is_ws_text(s: &str) -> bool {
    s.chars().all(ws)
}

/// Splits leading whitespace off a text: (the whitespace, the rest).
fn split_ws(s: &str) -> (String, String) {
    let n = s.chars().take_while(|&c| ws(c)).map(|c| c.len_utf8()).sum();
    (s[..n].into(), s[n..].into())
}

impl Builder {
    fn cur(&self) -> usize {
        *self.open.last().unwrap_or(&0)
    }
    fn cur_is(&self, tag: &str) -> bool {
        !self.open.is_empty() && self.t.is(self.cur(), tag)
    }

    // --- Where a node goes ---------------------------------------------------------------

    /// The appropriate place for inserting a node: (parent, before or NONE).
    fn place(&self, over: Option<usize>) -> (usize, usize) {
        let target = over.unwrap_or(self.cur());
        if self.foster && self.t.is_in(target, &["table", "tbody", "tfoot", "thead", "tr"]) {
            let last_template = self.open.iter().rposition(|&n| self.t.is(n, "template"));
            let last_table = self.open.iter().rposition(|&n| self.t.is(n, "table"));
            if let Some(tp) = last_template {
                if last_table.is_none_or(|tb| tp > tb) {
                    return (self.open[tp], NONE);
                }
            }
            let Some(tb) = last_table else { return (self.open[0], NONE) };
            let table = self.open[tb];
            let p = self.t.nodes[table].parent;
            if p != NONE {
                return (p, table);
            }
            return (self.open[tb - 1], NONE);
        }
        (target, NONE)
    }

    fn put(&mut self, (parent, before): (usize, usize), n: usize) {
        if before == NONE {
            self.t.append(parent, n);
        } else {
            self.t.insert_before(parent, before, n);
        }
    }

    fn insert_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let (parent, before) = self.place(None);
        if parent == 0 {
            return;
        }
        // Next to a text node, the text joins it.
        let kids = &self.t.nodes[parent].kids;
        let prev = if before == NONE {
            kids.last().copied()
        } else {
            kids.iter().position(|&k| k == before).and_then(|i| i.checked_sub(1)).map(|i| kids[i])
        };
        if let Some(p) = prev {
            if let Kind::Text(t) = &mut self.t.nodes[p].kind {
                t.push_str(s);
                return;
            }
        }
        let n = self.t.add(Kind::Text(s.into()));
        self.put((parent, before), n);
    }

    fn insert_comment(&mut self, s: String, parent: Option<usize>) {
        let n = self.t.add(Kind::Comment(s));
        match parent {
            Some(p) => self.t.append(p, n),
            None => {
                let at = self.place(None);
                self.put(at, n);
            }
        }
    }

    fn element(&mut self, name: &str, ns: u8, attrs: Vec<(String, String)>) -> usize {
        self.t.add(Kind::El { name: name.into(), ns, attrs })
    }

    /// Inserts an element for a start tag, and pushes it onto the stack.
    fn insert(&mut self, name: &str, ns: u8, attrs: Vec<(String, String)>) -> usize {
        let n = self.element(name, ns, attrs);
        let mut at = self.place(None);
        // Past the browsers' depth, an element is put beside the one it would be in.
        if self.open.len() >= DEEPEST && at.1 == NONE && at.0 != 0 {
            let p = self.t.nodes[at.0].parent;
            if p != NONE && p != 0 {
                at = (p, NONE);
            }
        }
        self.put(at, n);
        if name == "form" && ns == HTML {
            // (The form pointer is set by the caller.)
        }
        self.open.push(n);
        n
    }

    fn insert_void(&mut self, name: &str, attrs: Vec<(String, String)>) {
        self.insert(name, HTML, attrs);
        self.open.pop();
    }

    // --- The stack ------------------------------------------------------------------------

    fn in_scope_with(&self, test: impl Fn(&Tree, usize) -> bool, extra: &[&str]) -> bool {
        for &n in self.open.iter().rev() {
            if test(&self.t, n) {
                return true;
            }
            let name = self.t.name(n);
            let boundary = match self.t.ns(n) {
                HTML => {
                    matches!(
                        name,
                        "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "template"
                    ) || extra.contains(&name)
                }
                MATH => matches!(name, "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
                SVG => matches!(name, "foreignobject" | "desc" | "title"),
                _ => false,
            };
            if boundary {
                return false;
            }
        }
        false
    }
    fn in_scope(&self, tag: &str) -> bool {
        self.in_scope_with(|t, n| t.is(n, tag), &[])
    }
    fn in_button_scope(&self, tag: &str) -> bool {
        self.in_scope_with(|t, n| t.is(n, tag), &["button"])
    }
    fn in_list_scope(&self, tag: &str) -> bool {
        self.in_scope_with(|t, n| t.is(n, tag), &["ol", "ul"])
    }
    fn in_table_scope(&self, tag: &str) -> bool {
        for &n in self.open.iter().rev() {
            if self.t.is(n, tag) {
                return true;
            }
            if self.t.is_in(n, &["html", "table", "template"]) {
                return false;
            }
        }
        false
    }
    fn in_select_scope(&self, tag: &str) -> bool {
        for &n in self.open.iter().rev() {
            if self.t.is(n, tag) {
                return true;
            }
            if !self.t.is_in(n, &["optgroup", "option"]) {
                return false;
            }
        }
        false
    }

    fn pop_until(&mut self, tags: &[&str]) {
        while let Some(n) = self.open.pop() {
            if self.t.is_in(n, tags) {
                break;
            }
        }
    }
    fn pop_until_node(&mut self, node: usize) {
        while let Some(n) = self.open.pop() {
            if n == node {
                break;
            }
        }
    }
    fn implied(&mut self, except: &str) {
        while !self.open.is_empty() {
            let c = self.cur();
            if self.t.is_in(c, IMPLIED) && self.t.name(c) != except {
                self.open.pop();
            } else {
                break;
            }
        }
    }
    fn implied_all(&mut self) {
        while !self.open.is_empty() && self.t.is_in(self.cur(), IMPLIED_ALL) {
            self.open.pop();
        }
    }
    fn close_p(&mut self) {
        self.implied("p");
        self.pop_until(&["p"]);
    }
    fn close_p_in_button_scope(&mut self) {
        if self.in_button_scope("p") {
            self.close_p();
        }
    }
    fn clear_to(&mut self, tags: &[&str]) {
        while !self.open.is_empty() && !self.t.is_in(self.cur(), tags) {
            self.open.pop();
        }
    }
    fn has_template(&self) -> bool {
        self.open.iter().any(|&n| self.t.is(n, "template"))
    }

    fn reset_mode(&mut self) {
        for i in (0..self.open.len()).rev() {
            let n = self.open[i];
            let last = i == 0;
            if self.t.ns(n) != HTML {
                if last {
                    self.mode = Mode::InBody;
                    return;
                }
                continue;
            }
            match self.t.name(n) {
                "select" => {
                    if !last {
                        for j in (0..i).rev() {
                            let a = self.open[j];
                            if self.t.is(a, "template") {
                                break;
                            }
                            if self.t.is(a, "table") {
                                self.mode = Mode::InSelectInTable;
                                return;
                            }
                        }
                    }
                    self.mode = Mode::InSelect;
                    return;
                }
                "td" | "th" if !last => {
                    self.mode = Mode::InCell;
                    return;
                }
                "tr" => {
                    self.mode = Mode::InRow;
                    return;
                }
                "tbody" | "thead" | "tfoot" => {
                    self.mode = Mode::InTableBody;
                    return;
                }
                "caption" => {
                    self.mode = Mode::InCaption;
                    return;
                }
                "colgroup" => {
                    self.mode = Mode::InColumnGroup;
                    return;
                }
                "table" => {
                    self.mode = Mode::InTable;
                    return;
                }
                "template" => {
                    self.mode = *self.templates.last().unwrap_or(&Mode::InBody);
                    return;
                }
                "head" if !last => {
                    self.mode = Mode::InHead;
                    return;
                }
                "body" => {
                    self.mode = Mode::InBody;
                    return;
                }
                "frameset" => {
                    self.mode = Mode::InFrameset;
                    return;
                }
                "html" => {
                    self.mode = if self.head == NONE { Mode::BeforeHead } else { Mode::AfterHead };
                    return;
                }
                _ => {}
            }
            if last {
                self.mode = Mode::InBody;
                return;
            }
        }
        self.mode = Mode::InBody;
    }

    // --- Active formatting elements ---------------------------------------------------------

    fn same_el(&self, a: usize, b: usize) -> bool {
        match (&self.t.nodes[a].kind, &self.t.nodes[b].kind) {
            (Kind::El { name: n1, ns: s1, attrs: a1 }, Kind::El { name: n2, ns: s2, attrs: a2 }) => {
                n1 == n2 && s1 == s2 && a1.len() == a2.len() && a1.iter().all(|x| a2.contains(x))
            }
            _ => false,
        }
    }

    fn push_afe(&mut self, n: usize) {
        // Noah's Ark: at most three of the same since the last marker.
        let mut same = Vec::new();
        for (i, f) in self.afe.iter().enumerate().rev() {
            match f {
                Fmt::Marker => break,
                Fmt::El(e) => {
                    if self.same_el(*e, n) {
                        same.push(i);
                    }
                }
            }
        }
        if same.len() >= 3 {
            self.afe.remove(*same.last().unwrap());
        }
        self.afe.push(Fmt::El(n));
    }

    fn reconstruct(&mut self) {
        let Some(&last) = self.afe.last() else { return };
        match last {
            Fmt::Marker => return,
            Fmt::El(e) if self.open.contains(&e) => return,
            _ => {}
        }
        let mut i = self.afe.len() - 1;
        while i > 0 {
            match self.afe[i - 1] {
                Fmt::Marker => break,
                Fmt::El(e) if self.open.contains(&e) => break,
                _ => i -= 1,
            }
        }
        while i < self.afe.len() {
            let Fmt::El(e) = self.afe[i] else { break };
            let (name, attrs) = match &self.t.nodes[e].kind {
                Kind::El { name, attrs, .. } => (name.clone(), attrs.clone()),
                _ => break,
            };
            let n = self.insert(&name, HTML, attrs);
            self.afe[i] = Fmt::El(n);
            i += 1;
        }
    }

    fn clear_afe_to_marker(&mut self) {
        while let Some(f) = self.afe.pop() {
            if f == Fmt::Marker {
                break;
            }
        }
    }

    fn afe_pos(&self, n: usize) -> Option<usize> {
        self.afe.iter().position(|f| *f == Fmt::El(n))
    }

    /// The adoption agency algorithm, for an end tag (or a start `a` or `nobr`). False when it
    /// says to act as for any other end tag.
    fn adoption(&mut self, subject: &str) -> bool {
        let c = self.cur();
        if self.t.is(c, subject) && self.afe_pos(c).is_none() {
            self.open.pop();
            return true;
        }
        for _ in 0..8 {
            // The formatting element: the last of this name since the last marker.
            let mut fe = None;
            for f in self.afe.iter().rev() {
                match f {
                    Fmt::Marker => break,
                    Fmt::El(e) if self.t.is(*e, subject) => {
                        fe = Some(*e);
                        break;
                    }
                    _ => {}
                }
            }
            let Some(fe) = fe else { return false };
            let Some(fe_at) = self.open.iter().position(|&n| n == fe) else {
                let p = self.afe_pos(fe).unwrap();
                self.afe.remove(p);
                return true;
            };
            if !self.in_scope_with(|_, n| n == fe, &[]) {
                return true;
            }
            // The furthest block: the first special element below it on the stack.
            let fb_at = (fe_at + 1..self.open.len()).find(|&i| {
                let n = self.open[i];
                match self.t.ns(n) {
                    HTML => SPECIAL.contains(&self.t.name(n)),
                    MATH => matches!(self.t.name(n), "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
                    SVG => matches!(self.t.name(n), "foreignobject" | "desc" | "title"),
                    _ => false,
                }
            });
            let Some(fb_at) = fb_at else {
                self.open.truncate(fe_at);
                let p = self.afe_pos(fe).unwrap();
                self.afe.remove(p);
                return true;
            };
            let fb = self.open[fb_at];
            let common = self.open[fe_at - 1];
            let mut bookmark = self.afe_pos(fe).unwrap();
            let mut node_at = fb_at;
            let mut last = fb;
            let mut inner = 0;
            loop {
                inner += 1;
                node_at -= 1;
                let node = self.open[node_at];
                if node == fe {
                    break;
                }
                if inner > 3 {
                    if let Some(p) = self.afe_pos(node) {
                        self.afe.remove(p);
                        if p < bookmark {
                            bookmark -= 1;
                        }
                    }
                }
                let Some(p) = self.afe_pos(node) else {
                    self.open.remove(node_at);
                    continue;
                };
                // A copy of the node takes its place in both lists.
                let (name, attrs) = match &self.t.nodes[node].kind {
                    Kind::El { name, attrs, .. } => (name.clone(), attrs.clone()),
                    _ => unreachable!(),
                };
                let copy = self.element(&name, HTML, attrs);
                self.afe[p] = Fmt::El(copy);
                self.open[node_at] = copy;
                if last == fb {
                    bookmark = p + 1;
                }
                self.t.append(copy, last);
                last = copy;
            }
            // The last node goes where it belongs under the common ancestor.
            let saved = self.foster;
            self.foster = true;
            let at = if self.t.is_in(common, &["table", "tbody", "tfoot", "thead", "tr"]) {
                self.place(Some(common))
            } else {
                (common, NONE)
            };
            self.foster = saved;
            self.t.detach(last);
            self.put(at, last);
            // A new formatting element takes the furthest block's children.
            let (name, attrs) = match &self.t.nodes[fe].kind {
                Kind::El { name, attrs, .. } => (name.clone(), attrs.clone()),
                _ => unreachable!(),
            };
            let copy = self.element(&name, HTML, attrs);
            let kids = core::mem::take(&mut self.t.nodes[fb].kids);
            for k in &kids {
                self.t.nodes[*k].parent = copy;
            }
            self.t.nodes[copy].kids = kids;
            self.t.append(fb, copy);
            let p = self.afe_pos(fe).unwrap();
            self.afe.remove(p);
            if p < bookmark {
                bookmark -= 1;
            }
            self.afe.insert(bookmark.min(self.afe.len()), Fmt::El(copy));
            let fe_at = self.open.iter().position(|&n| n == fe).unwrap();
            self.open.remove(fe_at);
            let fb_at = self.open.iter().position(|&n| n == fb).unwrap();
            self.open.insert(fb_at + 1, copy);
        }
        true
    }

    // --- Dispatch ---------------------------------------------------------------------------

    fn dispatch(&mut self, tok: Tok) {
        if self.foreign_rules(&tok) {
            self.foreign(tok);
        } else {
            self.step(self.mode, tok);
        }
    }

    /// Whether a token goes by the rules for foreign content.
    fn foreign_rules(&self, tok: &Tok) -> bool {
        if self.open.is_empty() {
            return false;
        }
        let n = self.cur();
        let ns = self.t.ns(n);
        if ns == HTML {
            return false;
        }
        let name = self.t.name(n);
        let math_text = ns == MATH && matches!(name, "mi" | "mo" | "mn" | "ms" | "mtext");
        let html_point = (ns == SVG && matches!(name, "foreignobject" | "desc" | "title"))
            || (ns == MATH
                && name == "annotation-xml"
                && self.t.attr(n, "encoding").is_some_and(|e| {
                    e.eq_ignore_ascii_case("text/html") || e.eq_ignore_ascii_case("application/xhtml+xml")
                }));
        match tok {
            Tok::Start { name: t, .. } => {
                if math_text && t != "mglyph" && t != "malignmark" {
                    return false;
                }
                if ns == MATH && name == "annotation-xml" && t == "svg" {
                    return false;
                }
                !html_point
            }
            Tok::Chars(_) => !(math_text || html_point),
            Tok::Eof => false,
            _ => true,
        }
    }

    fn foreign(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                let s: String = s.chars().map(|c| if c == '\0' { '\u{FFFD}' } else { c }).collect();
                if !is_ws_text(&s) {
                    self.frameset_ok = false;
                }
                self.insert_text(&s);
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype { .. } => {}
            Tok::Start { ref name, ref attrs, selfclose } => {
                let breaks = BREAKOUT.contains(&name.as_str())
                    || (name == "font" && attrs.iter().any(|a| matches!(a.0.as_str(), "color" | "face" | "size")));
                if breaks {
                    self.pop_foreign();
                    self.dispatch(tok);
                    return;
                }
                let ns = self.t.ns(self.cur());
                self.insert(name, ns, attrs.clone());
                if selfclose {
                    self.open.pop();
                }
            }
            Tok::End { ref name } => {
                if name == "br" || name == "p" {
                    self.pop_foreign();
                    self.dispatch(tok);
                    return;
                }
                let mut i = self.open.len() - 1;
                loop {
                    if i == 0 {
                        return;
                    }
                    let n = self.open[i];
                    if self.t.name(n).eq_ignore_ascii_case(name) {
                        self.open.truncate(i);
                        return;
                    }
                    i -= 1;
                    if self.t.ns(self.open[i]) == HTML {
                        self.step(self.mode, tok);
                        return;
                    }
                }
            }
            Tok::Eof => self.step(self.mode, Tok::Eof),
        }
    }

    /// Pops until the current node is HTML or an integration point.
    fn pop_foreign(&mut self) {
        while self.open.len() > 1 {
            let n = self.cur();
            let ns = self.t.ns(n);
            let name = self.t.name(n);
            if ns == HTML
                || (ns == MATH && matches!(name, "mi" | "mo" | "mn" | "ms" | "mtext"))
                || (ns == SVG && matches!(name, "foreignobject" | "desc" | "title"))
                || (ns == MATH
                    && name == "annotation-xml"
                    && self.t.attr(n, "encoding").is_some_and(|e| {
                        e.eq_ignore_ascii_case("text/html") || e.eq_ignore_ascii_case("application/xhtml+xml")
                    }))
            {
                break;
            }
            self.open.pop();
        }
    }

    fn step(&mut self, mode: Mode, tok: Tok) {
        match mode {
            Mode::Initial => self.initial(tok),
            Mode::BeforeHtml => self.before_html(tok),
            Mode::BeforeHead => self.before_head(tok),
            Mode::InHead => self.in_head(tok),
            Mode::AfterHead => self.after_head(tok),
            Mode::InBody => self.in_body(tok),
            Mode::Text => self.text(tok),
            Mode::InTable => self.in_table(tok),
            Mode::InTableText => self.in_table_text(tok),
            Mode::InCaption => self.in_caption(tok),
            Mode::InColumnGroup => self.in_column_group(tok),
            Mode::InTableBody => self.in_table_body(tok),
            Mode::InRow => self.in_row(tok),
            Mode::InCell => self.in_cell(tok),
            Mode::InSelect => self.in_select(tok),
            Mode::InSelectInTable => self.in_select_in_table(tok),
            Mode::InTemplate => self.in_template(tok),
            Mode::AfterBody => self.after_body(tok),
            Mode::InFrameset => self.in_frameset(tok),
            Mode::AfterFrameset => self.after_frameset(tok),
            Mode::AfterAfterBody => self.after_after_body(tok),
            Mode::AfterAfterFrameset => self.after_after_frameset(tok),
        }
    }

    /// Whitespace at the head of a text is handled one way and the rest another: this splits
    /// it, handles the whitespace with `f`, and gives back the rest (None when there is none).
    fn lead_ws(&mut self, s: &str, f: impl FnOnce(&mut Self, &str)) -> Option<String> {
        let (w, rest) = split_ws(s);
        if !w.is_empty() {
            f(self, &w);
        }
        if rest.is_empty() {
            None
        } else {
            Some(rest)
        }
    }

    fn initial(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                if let Some(rest) = self.lead_ws(&s, |_, _| {}) {
                    self.t.quirks = true;
                    self.mode = Mode::BeforeHtml;
                    self.dispatch(Tok::Chars(rest));
                }
            }
            Tok::Comment(c) => self.insert_comment(c, Some(0)),
            Tok::Doctype { name, public, system, quirks } => {
                self.t.quirks =
                    quirks || name.as_deref() != Some("html") || quirky(public.as_deref(), system.as_deref());
                self.mode = Mode::BeforeHtml;
            }
            t => {
                self.t.quirks = true;
                self.mode = Mode::BeforeHtml;
                self.dispatch(t);
            }
        }
    }

    fn before_html(&mut self, tok: Tok) {
        match tok {
            Tok::Doctype { .. } => {}
            Tok::Comment(c) => self.insert_comment(c, Some(0)),
            Tok::Chars(s) => {
                if let Some(rest) = self.lead_ws(&s, |_, _| {}) {
                    self.html_then(Tok::Chars(rest));
                }
            }
            Tok::Start { ref name, ref attrs, .. } if name == "html" => {
                let n = self.element("html", HTML, attrs.clone());
                self.t.append(0, n);
                self.open.push(n);
                self.mode = Mode::BeforeHead;
            }
            Tok::End { ref name } if !matches!(name.as_str(), "head" | "body" | "html" | "br") => {}
            t => self.html_then(t),
        }
    }
    fn html_then(&mut self, t: Tok) {
        let n = self.element("html", HTML, Vec::new());
        self.t.append(0, n);
        self.open.push(n);
        self.mode = Mode::BeforeHead;
        self.dispatch(t);
    }

    fn before_head(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                if let Some(rest) = self.lead_ws(&s, |_, _| {}) {
                    self.head_then(Tok::Chars(rest));
                }
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype { .. } => {}
            Tok::Start { ref name, .. } if name == "html" => self.in_body(tok),
            Tok::Start { ref name, ref attrs, .. } if name == "head" => {
                self.head = self.insert("head", HTML, attrs.clone());
                self.mode = Mode::InHead;
            }
            Tok::End { ref name } if !matches!(name.as_str(), "head" | "body" | "html" | "br") => {}
            t => self.head_then(t),
        }
    }
    fn head_then(&mut self, t: Tok) {
        self.head = self.insert("head", HTML, Vec::new());
        self.mode = Mode::InHead;
        self.dispatch(t);
    }

    /// The generic RCDATA and raw text element parsing algorithms.
    fn raw_text(&mut self, name: &str, attrs: Vec<(String, String)>, content: Content) {
        self.insert(name, HTML, attrs);
        self.tk.content = content;
        self.tk.last_start = name.into();
        self.orig = self.mode;
        self.mode = Mode::Text;
    }

    fn in_head(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                if let Some(rest) = self.lead_ws(&s, |b, w| b.insert_text(w)) {
                    self.head_done(Tok::Chars(rest));
                }
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype { .. } => {}
            Tok::Start { name, attrs, selfclose } => match name.as_str() {
                "html" => self.in_body(Tok::Start { name, attrs, selfclose }),
                "base" | "basefont" | "bgsound" | "link" | "meta" => self.insert_void(&name, attrs),
                "title" => self.raw_text(&name, attrs, Content::Rcdata),
                "noframes" | "style" | "noscript" => self.raw_text(&name, attrs, Content::Rawtext),
                "script" => self.raw_text(&name, attrs, Content::Script),
                "template" => {
                    self.insert("template", HTML, attrs);
                    self.afe.push(Fmt::Marker);
                    self.frameset_ok = false;
                    self.mode = Mode::InTemplate;
                    self.templates.push(Mode::InTemplate);
                }
                "head" => {}
                _ => self.head_done(Tok::Start { name, attrs, selfclose }),
            },
            Tok::End { name } => match name.as_str() {
                "head" => {
                    self.open.pop();
                    self.mode = Mode::AfterHead;
                }
                "body" | "html" | "br" => self.head_done(Tok::End { name }),
                "template" => self.end_template(),
                _ => {}
            },
            Tok::Eof => self.head_done(Tok::Eof),
        }
    }
    fn head_done(&mut self, t: Tok) {
        self.open.pop();
        self.mode = Mode::AfterHead;
        self.dispatch(t);
    }
    fn end_template(&mut self) {
        if !self.has_template() {
            return;
        }
        self.implied_all();
        self.pop_until(&["template"]);
        self.clear_afe_to_marker();
        self.templates.pop();
        self.reset_mode();
    }

    fn after_head(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                if let Some(rest) = self.lead_ws(&s, |b, w| b.insert_text(w)) {
                    self.body_then(Tok::Chars(rest));
                }
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype { .. } => {}
            Tok::Start { name, attrs, selfclose } => match name.as_str() {
                "html" => self.in_body(Tok::Start { name, attrs, selfclose }),
                "body" => {
                    self.insert("body", HTML, attrs);
                    self.frameset_ok = false;
                    self.mode = Mode::InBody;
                }
                "frameset" => {
                    self.insert("frameset", HTML, attrs);
                    self.mode = Mode::InFrameset;
                }
                "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template"
                | "title" => {
                    let head = self.head;
                    self.open.push(head);
                    self.in_head(Tok::Start { name, attrs, selfclose });
                    if let Some(p) = self.open.iter().position(|&n| n == head) {
                        self.open.remove(p);
                    }
                }
                "head" => {}
                _ => self.body_then(Tok::Start { name, attrs, selfclose }),
            },
            Tok::End { name } => match name.as_str() {
                "template" => self.in_head(Tok::End { name }),
                "body" | "html" | "br" => self.body_then(Tok::End { name }),
                _ => {}
            },
            Tok::Eof => self.body_then(Tok::Eof),
        }
    }
    fn body_then(&mut self, t: Tok) {
        self.insert("body", HTML, Vec::new());
        self.mode = Mode::InBody;
        self.dispatch(t);
    }

    fn body_el(&self) -> Option<usize> {
        self.open.get(1).copied().filter(|&n| self.t.is(n, "body"))
    }

    fn in_body(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                let s: String = s.chars().filter(|&c| c != '\0').collect();
                if s.is_empty() {
                    return;
                }
                self.reconstruct();
                if !is_ws_text(&s) {
                    self.frameset_ok = false;
                }
                self.insert_text(&s);
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype { .. } => {}
            Tok::Start { name, attrs, selfclose } => self.body_start(name, attrs, selfclose),
            Tok::End { name } => self.body_end(name),
            Tok::Eof => {
                if !self.templates.is_empty() {
                    self.in_template(Tok::Eof);
                } else {
                    self.done = true;
                }
            }
        }
    }

    fn add_missing(&mut self, n: usize, attrs: Vec<(String, String)>) {
        if let Kind::El { attrs: have, .. } = &mut self.t.nodes[n].kind {
            for a in attrs {
                if !have.iter().any(|h| h.0 == a.0) {
                    have.push(a);
                }
            }
        }
    }

    fn body_start(&mut self, name: String, attrs: Vec<(String, String)>, selfclose: bool) {
        match name.as_str() {
            "html" => {
                if !self.has_template() {
                    let h = self.open[0];
                    self.add_missing(h, attrs);
                }
            }
            "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template"
            | "title" => self.in_head(Tok::Start { name, attrs, selfclose }),
            "body" => {
                if let Some(b) = self.body_el() {
                    if !self.has_template() {
                        self.frameset_ok = false;
                        self.add_missing(b, attrs);
                    }
                }
            }
            "frameset" => {
                if let Some(b) = self.body_el() {
                    if self.frameset_ok {
                        self.t.detach(b);
                        self.open.truncate(1);
                        self.insert("frameset", HTML, attrs);
                        self.mode = Mode::InFrameset;
                    }
                }
            }
            "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div" | "dl"
            | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "main" | "menu" | "nav"
            | "ol" | "p" | "search" | "section" | "summary" | "ul" => {
                self.close_p_in_button_scope();
                self.insert(&name, HTML, attrs);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.close_p_in_button_scope();
                if self.t.is_in(self.cur(), HEADINGS) {
                    self.open.pop();
                }
                self.insert(&name, HTML, attrs);
            }
            "pre" | "listing" => {
                self.close_p_in_button_scope();
                self.insert(&name, HTML, attrs);
                self.skip_lf = true;
                self.frameset_ok = false;
            }
            "form" => {
                let t = self.has_template();
                if self.form != NONE && !t {
                    return;
                }
                self.close_p_in_button_scope();
                let n = self.insert("form", HTML, attrs);
                if !t {
                    self.form = n;
                }
            }
            "li" | "dd" | "dt" => {
                self.frameset_ok = false;
                let stops: &[&str] = if name == "li" { &["li"] } else { &["dd", "dt"] };
                for i in (0..self.open.len()).rev() {
                    let n = self.open[i];
                    if self.t.is_in(n, stops) {
                        let tag = self.t.name(n).to_string();
                        self.implied(&tag);
                        self.pop_until(&[tag.as_str()]);
                        break;
                    }
                    let special = self.t.ns(n) == HTML && SPECIAL.contains(&self.t.name(n));
                    if special && !self.t.is_in(n, &["address", "div", "p"]) {
                        break;
                    }
                }
                self.close_p_in_button_scope();
                self.insert(&name, HTML, attrs);
            }
            "plaintext" => {
                self.close_p_in_button_scope();
                self.insert(&name, HTML, attrs);
                self.tk.content = Content::Plaintext;
            }
            "button" => {
                if self.in_scope("button") {
                    self.implied("");
                    self.pop_until(&["button"]);
                }
                self.reconstruct();
                self.insert(&name, HTML, attrs);
                self.frameset_ok = false;
            }
            "a" => {
                let mut found = None;
                for f in self.afe.iter().rev() {
                    match f {
                        Fmt::Marker => break,
                        Fmt::El(e) if self.t.is(*e, "a") => {
                            found = Some(*e);
                            break;
                        }
                        _ => {}
                    }
                }
                if let Some(e) = found {
                    if !self.adoption("a") {
                        self.any_other_end("a");
                    }
                    if let Some(p) = self.afe_pos(e) {
                        self.afe.remove(p);
                    }
                    if let Some(p) = self.open.iter().position(|&n| n == e) {
                        self.open.remove(p);
                    }
                }
                self.reconstruct();
                let n = self.insert(&name, HTML, attrs);
                self.push_afe(n);
            }
            "b" | "big" | "code" | "em" | "font" | "i" | "s" | "small" | "strike" | "strong" | "tt" | "u" => {
                self.reconstruct();
                let n = self.insert(&name, HTML, attrs);
                self.push_afe(n);
            }
            "nobr" => {
                self.reconstruct();
                if self.in_scope("nobr") {
                    if !self.adoption("nobr") {
                        self.any_other_end("nobr");
                    }
                    self.reconstruct();
                }
                let n = self.insert(&name, HTML, attrs);
                self.push_afe(n);
            }
            "applet" | "marquee" | "object" => {
                self.reconstruct();
                self.insert(&name, HTML, attrs);
                self.afe.push(Fmt::Marker);
                self.frameset_ok = false;
            }
            "table" => {
                if !self.t.quirks {
                    self.close_p_in_button_scope();
                }
                self.insert(&name, HTML, attrs);
                self.frameset_ok = false;
                self.mode = Mode::InTable;
            }
            "area" | "br" | "embed" | "img" | "keygen" | "wbr" => {
                self.reconstruct();
                self.insert_void(&name, attrs);
                self.frameset_ok = false;
            }
            "input" => {
                self.reconstruct();
                let hidden = attrs.iter().any(|a| a.0 == "type" && a.1.eq_ignore_ascii_case("hidden"));
                self.insert_void(&name, attrs);
                if !hidden {
                    self.frameset_ok = false;
                }
            }
            "param" | "source" | "track" => self.insert_void(&name, attrs),
            "hr" => {
                self.close_p_in_button_scope();
                self.insert_void(&name, attrs);
                self.frameset_ok = false;
            }
            "image" => self.body_start("img".into(), attrs, selfclose),
            "textarea" => {
                self.insert(&name, HTML, attrs);
                self.skip_lf = true;
                self.tk.content = Content::Rcdata;
                self.tk.last_start = name;
                self.orig = self.mode;
                self.frameset_ok = false;
                self.mode = Mode::Text;
            }
            "xmp" => {
                self.close_p_in_button_scope();
                self.reconstruct();
                self.frameset_ok = false;
                self.raw_text(&name, attrs, Content::Rawtext);
            }
            "iframe" => {
                self.frameset_ok = false;
                self.raw_text(&name, attrs, Content::Rawtext);
            }
            "noembed" | "noscript" => self.raw_text(&name, attrs, Content::Rawtext),
            "select" => {
                self.reconstruct();
                self.insert(&name, HTML, attrs);
                self.frameset_ok = false;
                self.mode = match self.mode {
                    Mode::InTable | Mode::InCaption | Mode::InTableBody | Mode::InRow | Mode::InCell => {
                        Mode::InSelectInTable
                    }
                    _ => Mode::InSelect,
                };
            }
            "optgroup" | "option" => {
                if self.cur_is("option") {
                    self.open.pop();
                }
                self.reconstruct();
                self.insert(&name, HTML, attrs);
            }
            "rb" | "rtc" => {
                if self.in_scope("ruby") {
                    self.implied("");
                }
                self.insert(&name, HTML, attrs);
            }
            "rp" | "rt" => {
                if self.in_scope("ruby") {
                    self.implied("rtc");
                }
                self.insert(&name, HTML, attrs);
            }
            "math" | "svg" => {
                self.reconstruct();
                self.insert(&name, if name == "math" { MATH } else { SVG }, attrs);
                if selfclose {
                    self.open.pop();
                }
            }
            "caption" | "col" | "colgroup" | "frame" | "head" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {}
            _ => {
                self.reconstruct();
                self.insert(&name, HTML, attrs);
            }
        }
    }

    fn body_end(&mut self, name: String) {
        match name.as_str() {
            "template" => self.in_head(Tok::End { name }),
            "body" => {
                if self.in_scope("body") {
                    self.mode = Mode::AfterBody;
                }
            }
            "html" => {
                if self.in_scope("body") {
                    self.mode = Mode::AfterBody;
                    self.dispatch(Tok::End { name });
                }
            }
            "address" | "article" | "aside" | "blockquote" | "button" | "center" | "details" | "dialog" | "dir"
            | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "listing"
            | "main" | "menu" | "nav" | "ol" | "pre" | "search" | "section" | "summary" | "ul" => {
                if self.in_scope(&name) {
                    self.implied("");
                    self.pop_until(&[name.as_str()]);
                }
            }
            "form" => {
                if !self.has_template() {
                    let node = self.form;
                    self.form = NONE;
                    if node == NONE || !self.in_scope_with(|_, n| n == node, &[]) {
                        return;
                    }
                    self.implied("");
                    if let Some(p) = self.open.iter().position(|&n| n == node) {
                        self.open.remove(p);
                    }
                } else if self.in_scope("form") {
                    self.implied("");
                    self.pop_until(&["form"]);
                }
            }
            "p" => {
                if !self.in_button_scope("p") {
                    self.insert("p", HTML, Vec::new());
                }
                self.close_p();
            }
            "li" => {
                if self.in_list_scope("li") {
                    self.implied("li");
                    self.pop_until(&["li"]);
                }
            }
            "dd" | "dt" => {
                if self.in_scope(&name) {
                    self.implied(&name);
                    self.pop_until(&[name.as_str()]);
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if self.in_scope_with(|t, n| t.is_in(n, HEADINGS), &[]) {
                    self.implied("");
                    self.pop_until(HEADINGS);
                }
            }
            "a" | "b" | "big" | "code" | "em" | "font" | "i" | "nobr" | "s" | "small" | "strike" | "strong" | "tt"
            | "u" => {
                if !self.adoption(&name) {
                    self.any_other_end(&name);
                }
            }
            "applet" | "marquee" | "object" => {
                if self.in_scope(&name) {
                    self.implied("");
                    self.pop_until(&[name.as_str()]);
                    self.clear_afe_to_marker();
                }
            }
            "br" => self.body_start("br".into(), Vec::new(), false),
            _ => self.any_other_end(&name),
        }
    }

    fn any_other_end(&mut self, name: &str) {
        for i in (0..self.open.len()).rev() {
            let n = self.open[i];
            if self.t.is(n, name) {
                self.implied(name);
                self.open.truncate(i);
                return;
            }
            let special = match self.t.ns(n) {
                HTML => SPECIAL.contains(&self.t.name(n)),
                MATH => matches!(self.t.name(n), "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
                SVG => matches!(self.t.name(n), "foreignobject" | "desc" | "title"),
                _ => false,
            };
            if special {
                return;
            }
        }
    }

    fn text(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => self.insert_text(&s),
            Tok::Eof => {
                self.open.pop();
                self.mode = self.orig;
                self.dispatch(Tok::Eof);
            }
            Tok::End { .. } => {
                self.open.pop();
                self.mode = self.orig;
            }
            _ => {}
        }
    }

    fn in_table(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) if self.t.is_in(self.cur(), &["table", "tbody", "template", "tfoot", "thead", "tr"]) => {
                self.table_text.clear();
                self.orig = self.mode;
                self.mode = Mode::InTableText;
                self.in_table_text(Tok::Chars(s));
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype { .. } => {}
            Tok::Start { name, attrs, selfclose } => match name.as_str() {
                "caption" => {
                    self.clear_to(&["table", "template", "html"]);
                    self.afe.push(Fmt::Marker);
                    self.insert(&name, HTML, attrs);
                    self.mode = Mode::InCaption;
                }
                "colgroup" => {
                    self.clear_to(&["table", "template", "html"]);
                    self.insert(&name, HTML, attrs);
                    self.mode = Mode::InColumnGroup;
                }
                "col" => {
                    self.clear_to(&["table", "template", "html"]);
                    self.insert("colgroup", HTML, Vec::new());
                    self.mode = Mode::InColumnGroup;
                    self.dispatch(Tok::Start { name, attrs, selfclose });
                }
                "tbody" | "tfoot" | "thead" => {
                    self.clear_to(&["table", "template", "html"]);
                    self.insert(&name, HTML, attrs);
                    self.mode = Mode::InTableBody;
                }
                "td" | "th" | "tr" => {
                    self.clear_to(&["table", "template", "html"]);
                    self.insert("tbody", HTML, Vec::new());
                    self.mode = Mode::InTableBody;
                    self.dispatch(Tok::Start { name, attrs, selfclose });
                }
                "table" => {
                    if self.in_table_scope("table") {
                        self.pop_until(&["table"]);
                        self.reset_mode();
                        self.dispatch(Tok::Start { name, attrs, selfclose });
                    }
                }
                "style" | "script" | "template" => self.in_head(Tok::Start { name, attrs, selfclose }),
                "input" if attrs.iter().any(|a| a.0 == "type" && a.1.eq_ignore_ascii_case("hidden")) => {
                    self.insert_void(&name, attrs);
                }
                "form" => {
                    if self.has_template() || self.form != NONE {
                        return;
                    }
                    let n = self.insert(&name, HTML, attrs);
                    self.form = n;
                    self.open.pop();
                }
                _ => self.fostered(Tok::Start { name, attrs, selfclose }),
            },
            Tok::End { name } => match name.as_str() {
                "table" => {
                    if self.in_table_scope("table") {
                        self.pop_until(&["table"]);
                        self.reset_mode();
                    }
                }
                "body" | "caption" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {
                }
                "template" => self.in_head(Tok::End { name }),
                _ => self.fostered(Tok::End { name }),
            },
            Tok::Eof => self.in_body(Tok::Eof),
            t => self.fostered(t),
        }
    }

    fn fostered(&mut self, t: Tok) {
        self.foster = true;
        self.in_body(t);
        self.foster = false;
    }

    fn in_table_text(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                let s: String = s.chars().filter(|&c| c != '\0').collect();
                self.table_text.push(s);
            }
            t => {
                let all: String = core::mem::take(&mut self.table_text).concat();
                if !is_ws_text(&all) {
                    self.foster = true;
                    self.reconstruct();
                    self.frameset_ok = false;
                    self.insert_text(&all);
                    self.foster = false;
                } else {
                    self.insert_text(&all);
                }
                self.mode = self.orig;
                self.dispatch(t);
            }
        }
    }

    fn close_caption(&mut self) -> bool {
        if !self.in_table_scope("caption") {
            return false;
        }
        self.implied("");
        self.pop_until(&["caption"]);
        self.clear_afe_to_marker();
        self.mode = Mode::InTable;
        true
    }

    fn in_caption(&mut self, tok: Tok) {
        match &tok {
            Tok::End { name } if name == "caption" => {
                self.close_caption();
            }
            Tok::Start { name, .. }
                if matches!(
                    name.as_str(),
                    "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"
                ) =>
            {
                if self.close_caption() {
                    self.dispatch(tok);
                }
            }
            Tok::End { name } if name == "table" => {
                if self.close_caption() {
                    self.dispatch(tok);
                }
            }
            Tok::End { name }
                if matches!(
                    name.as_str(),
                    "body" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"
                ) => {}
            _ => self.in_body(tok),
        }
    }

    fn in_column_group(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                if let Some(rest) = self.lead_ws(&s, |b, w| b.insert_text(w)) {
                    self.colgroup_done(Tok::Chars(rest));
                }
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype { .. } => {}
            Tok::Start { ref name, .. } if name == "html" => self.in_body(tok),
            Tok::Start { ref name, ref attrs, .. } if name == "col" => self.insert_void("col", attrs.clone()),
            Tok::End { ref name } if name == "colgroup" => {
                if self.cur_is("colgroup") {
                    self.open.pop();
                    self.mode = Mode::InTable;
                }
            }
            Tok::End { ref name } if name == "col" => {}
            Tok::Start { ref name, .. } | Tok::End { ref name } if name == "template" => self.in_head(tok),
            Tok::Eof => self.in_body(tok),
            t => self.colgroup_done(t),
        }
    }
    fn colgroup_done(&mut self, t: Tok) {
        if self.cur_is("colgroup") {
            self.open.pop();
            self.mode = Mode::InTable;
            self.dispatch(t);
        }
    }

    fn in_table_body(&mut self, tok: Tok) {
        match tok {
            Tok::Start { ref name, ref attrs, .. } if name == "tr" => {
                self.clear_to(&["tbody", "tfoot", "thead", "template", "html"]);
                self.insert("tr", HTML, attrs.clone());
                self.mode = Mode::InRow;
            }
            Tok::Start { ref name, .. } if name == "th" || name == "td" => {
                self.clear_to(&["tbody", "tfoot", "thead", "template", "html"]);
                self.insert("tr", HTML, Vec::new());
                self.mode = Mode::InRow;
                self.dispatch(tok);
            }
            Tok::End { ref name } if matches!(name.as_str(), "tbody" | "tfoot" | "thead") => {
                if self.in_table_scope(name) {
                    self.clear_to(&["tbody", "tfoot", "thead", "template", "html"]);
                    self.open.pop();
                    self.mode = Mode::InTable;
                }
            }
            Tok::Start { ref name, .. }
                if matches!(name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead") =>
            {
                self.table_body_done(tok)
            }
            Tok::End { ref name } if name == "table" => self.table_body_done(tok),
            Tok::End { ref name }
                if matches!(name.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" | "tr") => {}
            t => self.in_table(t),
        }
    }
    fn table_body_done(&mut self, t: Tok) {
        if !(self.in_table_scope("tbody") || self.in_table_scope("thead") || self.in_table_scope("tfoot")) {
            return;
        }
        self.clear_to(&["tbody", "tfoot", "thead", "template", "html"]);
        self.open.pop();
        self.mode = Mode::InTable;
        self.dispatch(t);
    }

    fn in_row(&mut self, tok: Tok) {
        match tok {
            Tok::Start { ref name, ref attrs, .. } if name == "th" || name == "td" => {
                self.clear_to(&["tr", "template", "html"]);
                self.insert(name, HTML, attrs.clone());
                self.mode = Mode::InCell;
                self.afe.push(Fmt::Marker);
            }
            Tok::End { ref name } if name == "tr" => {
                if self.in_table_scope("tr") {
                    self.clear_to(&["tr", "template", "html"]);
                    self.open.pop();
                    self.mode = Mode::InTableBody;
                }
            }
            Tok::Start { ref name, .. }
                if matches!(name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr") =>
            {
                self.row_done(tok)
            }
            Tok::End { ref name } if name == "table" => self.row_done(tok),
            Tok::End { ref name } if matches!(name.as_str(), "tbody" | "tfoot" | "thead") => {
                if self.in_table_scope(name) {
                    self.row_done(tok);
                }
            }
            Tok::End { ref name }
                if matches!(name.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th") => {}
            t => self.in_table(t),
        }
    }
    fn row_done(&mut self, t: Tok) {
        if !self.in_table_scope("tr") {
            return;
        }
        self.clear_to(&["tr", "template", "html"]);
        self.open.pop();
        self.mode = Mode::InTableBody;
        self.dispatch(t);
    }

    fn close_cell(&mut self) {
        self.implied("");
        self.pop_until(&["td", "th"]);
        self.clear_afe_to_marker();
        self.mode = Mode::InRow;
    }

    fn in_cell(&mut self, tok: Tok) {
        match tok {
            Tok::End { ref name } if name == "td" || name == "th" => {
                if self.in_table_scope(name) {
                    self.implied("");
                    self.pop_until(&[name.as_str()]);
                    self.clear_afe_to_marker();
                    self.mode = Mode::InRow;
                }
            }
            Tok::Start { ref name, .. }
                if matches!(
                    name.as_str(),
                    "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"
                ) =>
            {
                if self.in_table_scope("td") || self.in_table_scope("th") {
                    self.close_cell();
                    self.dispatch(tok);
                }
            }
            Tok::End { ref name } if matches!(name.as_str(), "body" | "caption" | "col" | "colgroup" | "html") => {}
            Tok::End { ref name } if matches!(name.as_str(), "table" | "tbody" | "tfoot" | "thead" | "tr") => {
                if self.in_table_scope(name) {
                    self.close_cell();
                    self.dispatch(tok);
                }
            }
            t => self.in_body(t),
        }
    }

    fn in_select(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                let s: String = s.chars().filter(|&c| c != '\0').collect();
                self.insert_text(&s);
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype { .. } => {}
            Tok::Start { name, attrs, selfclose } => match name.as_str() {
                "html" => self.in_body(Tok::Start { name, attrs, selfclose }),
                "option" => {
                    if self.cur_is("option") {
                        self.open.pop();
                    }
                    self.insert(&name, HTML, attrs);
                }
                "optgroup" | "hr" => {
                    if self.cur_is("option") {
                        self.open.pop();
                    }
                    if self.cur_is("optgroup") {
                        self.open.pop();
                    }
                    self.insert(&name, HTML, attrs);
                    if name == "hr" {
                        self.open.pop();
                    }
                }
                "select" => {
                    if self.in_select_scope("select") {
                        self.pop_until(&["select"]);
                        self.reset_mode();
                    }
                }
                "input" | "keygen" | "textarea" => {
                    if self.in_select_scope("select") {
                        self.pop_until(&["select"]);
                        self.reset_mode();
                        self.dispatch(Tok::Start { name, attrs, selfclose });
                    }
                }
                "script" | "template" => self.in_head(Tok::Start { name, attrs, selfclose }),
                _ => {}
            },
            Tok::End { name } => match name.as_str() {
                "optgroup" => {
                    let n = self.open.len();
                    if self.cur_is("option") && n >= 2 && self.t.is(self.open[n - 2], "optgroup") {
                        self.open.pop();
                    }
                    if self.cur_is("optgroup") {
                        self.open.pop();
                    }
                }
                "option" => {
                    if self.cur_is("option") {
                        self.open.pop();
                    }
                }
                "select" => {
                    if self.in_select_scope("select") {
                        self.pop_until(&["select"]);
                        self.reset_mode();
                    }
                }
                "template" => self.in_head(Tok::End { name }),
                _ => {}
            },
            Tok::Eof => self.in_body(Tok::Eof),
        }
    }

    fn in_select_in_table(&mut self, tok: Tok) {
        const T: &[&str] = &["caption", "table", "tbody", "tfoot", "thead", "tr", "td", "th"];
        match &tok {
            Tok::Start { name, .. } if T.contains(&name.as_str()) => {
                self.pop_until(&["select"]);
                self.reset_mode();
                self.dispatch(tok);
            }
            Tok::End { name } if T.contains(&name.as_str()) => {
                if self.in_table_scope(name) {
                    self.pop_until(&["select"]);
                    self.reset_mode();
                    self.dispatch(tok);
                }
            }
            _ => self.in_select(tok),
        }
    }

    fn in_template(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(_) | Tok::Comment(_) | Tok::Doctype { .. } => self.in_body(tok),
            Tok::Start { ref name, .. } => {
                let next = match name.as_str() {
                    "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style"
                    | "template" | "title" => {
                        self.in_head(tok);
                        return;
                    }
                    "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => Mode::InTable,
                    "col" => Mode::InColumnGroup,
                    "tr" => Mode::InTableBody,
                    "td" | "th" => Mode::InRow,
                    _ => Mode::InBody,
                };
                self.templates.pop();
                self.templates.push(next);
                self.mode = next;
                self.dispatch(tok);
            }
            Tok::End { ref name } => {
                if name == "template" {
                    self.in_head(tok);
                }
            }
            Tok::Eof => {
                if !self.has_template() {
                    self.done = true;
                    return;
                }
                self.pop_until(&["template"]);
                self.clear_afe_to_marker();
                self.templates.pop();
                self.reset_mode();
                self.dispatch(Tok::Eof);
            }
        }
    }

    fn after_body(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(ref s) if is_ws_text(s) => self.in_body(tok),
            Tok::Comment(c) => {
                let h = self.open[0];
                self.insert_comment(c, Some(h));
            }
            Tok::Doctype { .. } => {}
            Tok::Start { ref name, .. } if name == "html" => self.in_body(tok),
            Tok::End { ref name } if name == "html" => self.mode = Mode::AfterAfterBody,
            Tok::Eof => self.done = true,
            t => {
                self.mode = Mode::InBody;
                self.dispatch(t);
            }
        }
    }

    fn in_frameset(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                let w: String = s.chars().filter(|&c| ws(c)).collect();
                self.insert_text(&w);
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Start { name, attrs, selfclose } => match name.as_str() {
                "html" => self.in_body(Tok::Start { name, attrs, selfclose }),
                "frameset" => {
                    self.insert(&name, HTML, attrs);
                }
                "frame" => self.insert_void(&name, attrs),
                "noframes" => self.in_head(Tok::Start { name, attrs, selfclose }),
                _ => {}
            },
            Tok::End { name } if name == "frameset" => {
                if self.open.len() > 1 {
                    self.open.pop();
                    if !self.cur_is("frameset") {
                        self.mode = Mode::AfterFrameset;
                    }
                }
            }
            Tok::Eof => self.done = true,
            _ => {}
        }
    }

    fn after_frameset(&mut self, tok: Tok) {
        match tok {
            Tok::Chars(s) => {
                let w: String = s.chars().filter(|&c| ws(c)).collect();
                self.insert_text(&w);
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Start { ref name, .. } if name == "html" => self.in_body(tok),
            Tok::Start { ref name, .. } if name == "noframes" => self.in_head(tok),
            Tok::End { ref name } if name == "html" => self.mode = Mode::AfterAfterFrameset,
            Tok::Eof => self.done = true,
            _ => {}
        }
    }

    fn after_after_body(&mut self, tok: Tok) {
        match tok {
            Tok::Comment(c) => self.insert_comment(c, Some(0)),
            Tok::Doctype { .. } => self.in_body(tok),
            Tok::Chars(ref s) if is_ws_text(s) => self.in_body(tok),
            Tok::Start { ref name, .. } if name == "html" => self.in_body(tok),
            Tok::Eof => self.done = true,
            t => {
                self.mode = Mode::InBody;
                self.dispatch(t);
            }
        }
    }

    fn after_after_frameset(&mut self, tok: Tok) {
        match tok {
            Tok::Comment(c) => self.insert_comment(c, Some(0)),
            Tok::Chars(ref s) if is_ws_text(s) => self.in_body(tok),
            Tok::Start { ref name, .. } if name == "html" => self.in_body(tok),
            Tok::Start { ref name, .. } if name == "noframes" => self.in_head(tok),
            Tok::Eof => self.done = true,
            _ => {}
        }
    }
}

/// Whether a doctype's identifiers put the document in quirks mode (the standard's list, by
/// its prefixes; limited quirks is no-quirks here, as it differs only in line heights of
/// images in tables).
fn quirky(public: Option<&str>, system: Option<&str>) -> bool {
    let p = public.map(|p| p.to_ascii_lowercase());
    let s = system.map(|s| s.to_ascii_lowercase());
    if let Some(p) = &p {
        const EXACT: &[&str] = &["-//w3o//dtd w3 html strict 3.0//en//", "-/w3c/dtd html 4.0 transitional/en", "html"];
        if EXACT.contains(&p.as_str()) {
            return true;
        }
        const PREFIX: &[&str] = &[
            "+//silmaril//dtd html pro v0r11 19970101//",
            "-//as//dtd html 3.0 aswedit + extensions//",
            "-//advasoft ltd//dtd html 3.0 aswedit + extensions//",
            "-//ietf//dtd html 2.0",
            "-//ietf//dtd html 2.1e//",
            "-//ietf//dtd html 3.0//",
            "-//ietf//dtd html 3.2",
            "-//ietf//dtd html level",
            "-//ietf//dtd html strict",
            "-//ietf//dtd html//",
            "-//metrius//dtd metrius presentational//",
            "-//microsoft//dtd internet explorer",
            "-//netscape comm. corp.//dtd",
            "-//o'reilly and associates//dtd html",
            "-//softquad",
            "-//spyglass//dtd html 2.0 extended//",
            "-//sq//dtd html 2.0 hotmetal + extensions//",
            "-//sun microsystems corp.//dtd hotjava html//",
            "-//sun microsystems corp.//dtd hotjava strict html//",
            "-//w3c//dtd html 3",
            "-//w3c//dtd html 4.0 frameset//",
            "-//w3c//dtd html 4.0 transitional//",
            "-//w3c//dtd html experimental",
            "-//w3c//dtd w3 html//",
            "-//w3o//dtd w3 html 3.0//",
            "-//webtechs//dtd mozilla html",
        ];
        if PREFIX.iter().any(|x| p.starts_with(x)) {
            return true;
        }
        if s.is_none()
            && (p.starts_with("-//w3c//dtd html 4.01 frameset//")
                || p.starts_with("-//w3c//dtd html 4.01 transitional//"))
        {
            return true;
        }
    }
    s.as_deref() == Some("http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd")
}

/// The tree written out as the html5lib tests write theirs (`| <p>`, `|   "text"`, attributes
/// sorted by name), for comparing it with a browser's own reading of the same text.
pub fn dump(t: &Tree) -> String {
    fn walk(t: &Tree, n: usize, depth: usize, out: &mut String) {
        for &k in &t.nodes[n].kids {
            out.push_str("| ");
            for _ in 0..depth {
                out.push_str("  ");
            }
            match &t.nodes[k].kind {
                Kind::El { name, ns, attrs } => {
                    let space = match *ns {
                        SVG => "svg ",
                        MATH => "math ",
                        _ => "",
                    };
                    out.push_str(&alloc::format!("<{space}{name}>\n"));
                    let mut a = attrs.clone();
                    a.sort();
                    for (an, av) in a {
                        out.push_str("| ");
                        for _ in 0..depth + 1 {
                            out.push_str("  ");
                        }
                        out.push_str(&alloc::format!("{an}=\"{av}\"\n"));
                    }
                    walk(t, k, depth + 1, out);
                }
                Kind::Text(s) => out.push_str(&alloc::format!("\"{s}\"\n")),
                Kind::Comment(s) => out.push_str(&alloc::format!("<!-- {s} -->\n")),
                Kind::Doc => {}
            }
        }
    }
    let mut out = String::new();
    walk(t, 0, 0, &mut out);
    out
}
