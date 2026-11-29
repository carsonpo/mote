//! Mote's regular expressions: JavaScript's syntax and its leftmost-first
//! answers, run in time linear in the text. `core` and `alloc` only, so it is
//! the same code in the `re` battery (wasm, behind `re.*`), in another battery
//! that includes this file (`#[path = "../re/core.rs"] mod re;`), and in the
//! compiler, which reads written-out patterns with it to report a wrong one
//! where it is written.
//!
//! A pattern is parsed to a tree, compiled to a small program, and run as a
//! Pike VM (Thompson's simulation of the automaton, with capture slots): every
//! thread of the program steps over the text together, one character at a
//! time, and two threads at the same instruction are one (the one that came
//! first in the pattern's order of preference wins), so a text of n characters
//! takes at most n × (the program's size) steps whatever the pattern. Before
//! it: a literal prefix or the set of bytes a match can begin with, to skip
//! where no match can start.
//!
//! What JavaScript does that this does too, so the answers are the same:
//! greedy and lazy repetition, alternation tried in order, a repetition's
//! groups cleared at each pass, a pass that matches nothing after the
//! repetition's minimum refused (so `(a*)*` on "b" leaves the group unset),
//! `$` only at the very end without "m", `\b` and `\w` by ASCII (and ſ, K
//! with "iu"), `\s` by JavaScript's white space, case folding by toUpperCase
//! without "u" and by simple case folding with it, Annex B's leniency without
//! "u" (`\-`, a lone `]` or `{`, `\8`, octal escapes).
//!
//! What is different: a character is always whole. Text is UTF-8 here, so
//! `.` and a class take a character beyond U+FFFF as one even without "u"
//! (JavaScript takes half of it then). And what makes a pattern
//! non-linear is refused with a sentence that says what to write instead:
//! backreferences (`\1`, `\k<name>`), lookahead (`(?=`, `(?!`) and
//! lookbehind (`(?<=`, `(?<!`).
//!
//! Offsets are byte offsets in the UTF-8 text.

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

#[path = "tables.rs"]
mod tables;

/// The Unicode version of the tables.
pub const UNICODE: &str = tables::UNICODE;

/// Why a pattern was refused, and where: `at..end` are byte offsets in the
/// pattern (in the flags, if `in_flags`).
#[derive(Debug, Clone, PartialEq)]
pub struct PatternError {
    pub at: usize,
    pub end: usize,
    pub in_flags: bool,
    /// It is a pattern JavaScript would run, refused on purpose (a backreference, a lookahead or a
    /// lookbehind: what makes matching non-linear; flags inside a pattern; the flag `v`).
    pub refused: bool,
    /// What is wrong and what to write instead, in a sentence: the wrong, a colon, the fix.
    pub what: String,
}

impl PatternError {
    /// The sentence with where it is: "at character 4 of the pattern: …".
    pub fn message(&self, pattern: &str) -> String {
        if self.in_flags {
            return alloc::format!("in the flags: {}", self.what);
        }
        let col = pattern.get(..self.at).map_or(self.at, |s| s.chars().count()) + 1;
        alloc::format!("at character {col} of the pattern: {}", self.what)
    }
}

/// The flags, as JavaScript's letters: i any case, m `^` and `$` at each
/// line, s `.` takes a line end, u whole Unicode (strict syntax, `\p{…}`),
/// g every match (for the caller: it changes nothing here), y a match only
/// where the search starts.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Flags {
    pub i: bool,
    pub m: bool,
    pub s: bool,
    pub u: bool,
    pub g: bool,
    pub y: bool,
}

impl Flags {
    pub fn parse(flags: &str) -> Result<Flags, PatternError> {
        let mut f = Flags::default();
        for (at, c) in flags.char_indices() {
            let end = at + c.len_utf8();
            let e = |what: String| PatternError { at, end, in_flags: true, refused: false, what };
            let slot = match c {
                'i' => &mut f.i,
                'm' => &mut f.m,
                's' => &mut f.s,
                'u' => &mut f.u,
                'g' => &mut f.g,
                'y' => &mut f.y,
                // (Indices: every match here has them.)
                'd' => continue,
                'v' => {
                    return Err(PatternError { refused: true, ..e("the flag `v` is not supported: write `u`".into()) })
                }
                _ => return Err(e(alloc::format!("`{c}` is not a flag: the flags are i, m, s, u, g and y"))),
            };
            if *slot {
                return Err(e(alloc::format!("the flag `{c}` is given twice: give it once")));
            }
            *slot = true;
        }
        Ok(f)
    }
}

// ---------------------------------------------------------------- classes

/// Sorted, disjoint, not touching: inclusive ranges of code points.
type Ranges = Vec<(u32, u32)>;

const MAX: u32 = 0x10FFFF;

fn norm(mut v: Ranges) -> Ranges {
    v.sort_unstable();
    let mut out: Ranges = Vec::with_capacity(v.len());
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

fn negate(v: &Ranges) -> Ranges {
    let mut out = Vec::with_capacity(v.len() + 1);
    let mut next = 0u32;
    for &(a, b) in v {
        if a > next {
            out.push((next, a - 1));
        }
        next = b + 1;
    }
    if next <= MAX {
        out.push((next, MAX));
    }
    out
}

fn contains(v: &[(u32, u32)], c: u32) -> bool {
    let (mut lo, mut hi) = (0, v.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if c < v[mid].0 {
            hi = mid;
        } else if c > v[mid].1 {
            lo = mid + 1;
        } else {
            return true;
        }
    }
    false
}

fn leb(t: &[u8], i: &mut usize) -> u32 {
    let (mut n, mut shift) = (0u32, 0);
    loop {
        let b = t[*i];
        *i += 1;
        n |= ((b & 127) as u32) << shift;
        if b < 128 {
            return n;
        }
        shift += 7;
    }
}

fn unpack(t: &[u8]) -> Ranges {
    let (mut i, mut end, mut out) = (0, 0u32, Vec::new());
    while i < t.len() {
        let a = end + leb(t, &mut i);
        let b = a + leb(t, &mut i);
        out.push((a, b));
        end = b + 1;
    }
    out
}

/// The case classes: each character with others of its case, and the next
/// of them (the last points back at the first).
fn fold_table(u: bool) -> Vec<(u32, u32)> {
    let (t, n) = if u { (tables::FOLD_U, tables::FOLD_U_LEN) } else { (tables::FOLD_LEGACY, tables::FOLD_LEGACY_LEN) };
    let (mut i, mut prev, mut out) = (0, 0u32, Vec::with_capacity(n));
    while i < t.len() {
        let c = prev + leb(t, &mut i);
        let z = leb(t, &mut i);
        let d = if z & 1 == 1 { -(((z + 1) / 2) as i64) } else { (z / 2) as i64 };
        out.push((c, (c as i64 + d) as u32));
        prev = c;
    }
    out
}

/// The class and every character that matches one of it in any case.
fn close_case(v: Ranges, fold: &[(u32, u32)]) -> Ranges {
    let mut add = Vec::new();
    for &(a, b) in &v {
        let mut k = fold.partition_point(|e| e.0 < a);
        while k < fold.len() && fold[k].0 <= b {
            let start = fold[k].0;
            let mut c = fold[k].1;
            while c != start {
                add.push((c, c));
                let j = fold.partition_point(|e| e.0 < c);
                if j >= fold.len() || fold[j].0 != c {
                    break;
                }
                c = fold[j].1;
            }
            k += 1;
        }
    }
    if add.is_empty() {
        return v;
    }
    add.extend(v);
    norm(add)
}

fn digits() -> Ranges {
    vec![(b'0' as u32, b'9' as u32)]
}

fn words(ext: bool) -> Ranges {
    let mut v = vec![(48, 57), (65, 90), (95, 95), (97, 122)];
    if ext {
        v.push((0x17F, 0x17F));
        v.push((0x212A, 0x212A));
        v = norm(v);
    }
    v
}

fn spaces() -> Ranges {
    vec![
        (9, 13),
        (32, 32),
        (0xA0, 0xA0),
        (0x1680, 0x1680),
        (0x2000, 0x200A),
        (0x2028, 0x2029),
        (0x202F, 0x202F),
        (0x205F, 0x205F),
        (0x3000, 0x3000),
        (0xFEFF, 0xFEFF),
    ]
}

fn line_ends() -> Ranges {
    vec![(10, 10), (13, 13), (0x2028, 0x2029)]
}

fn is_line_end(c: u32) -> bool {
    c == 10 || c == 13 || c == 0x2028 || c == 0x2029
}

fn gc(short: &str) -> Option<Ranges> {
    let one = |n: &str| tables::GC.iter().find(|e| e.0 == n).map(|e| unpack(e.1));
    let many = |ns: &[&str]| norm(ns.iter().flat_map(|n| one(n).unwrap_or_default()).collect());
    let all: Vec<&str> = tables::GC.iter().map(|e| e.0).collect();
    Some(match short {
        "L" => many(&["Lu", "Ll", "Lt", "Lm", "Lo"]),
        "LC" => many(&["Lu", "Ll", "Lt"]),
        "M" => many(&["Mn", "Mc", "Me"]),
        "N" => many(&["Nd", "Nl", "No"]),
        "P" => many(&["Pc", "Pd", "Ps", "Pe", "Pi", "Pf", "Po"]),
        "S" => many(&["Sm", "Sc", "Sk", "So"]),
        "Z" => many(&["Zs", "Zl", "Zp"]),
        "Cn" => negate(&many(&all)),
        "C" => {
            let mut v = many(&["Cc", "Cf", "Cs", "Co"]);
            v.extend(negate(&many(&all)));
            norm(v)
        }
        n => one(n)?,
    })
}

/// What `\p{name}` means, or none.
fn property(name: &str) -> Option<Ranges> {
    if let Some((key, value)) = name.split_once('=') {
        let short = |names: &[(&str, &'static str)]| names.iter().find(|e| e.0 == value).map(|e| e.1);
        return match key {
            "General_Category" | "gc" => gc(short(tables::GC_NAMES)?),
            "Script" | "sc" | "Script_Extensions" | "scx" => {
                let s = short(tables::SCRIPT_NAMES)?;
                let t = if key.len() > 6 || key == "scx" { tables::SCX } else { tables::SC };
                Some(unpack(t.iter().find(|e| e.0 == s)?.1))
            }
            _ => None,
        };
    }
    if let Some(e) = tables::GC_NAMES.iter().find(|e| e.0 == name) {
        return gc(e.1);
    }
    match name {
        "Any" => return Some(vec![(0, MAX)]),
        "ASCII" => return Some(vec![(0, 127)]),
        "Assigned" => return Some(negate(&gc("Cn")?)),
        _ => {}
    }
    tables::BINARY.iter().find(|e| e.0.contains(&name)).map(|e| unpack(e.1))
}

// ---------------------------------------------------------------- the tree

#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    Start,
    End,
    LineStart,
    LineEnd,
    Word,
    NotWord,
}

#[derive(Debug, Clone)]
enum Node {
    Empty,
    Char(u32),
    Class(Ranges),
    Look(Look),
    /// A capturing group: its number (1 for the first).
    Cap(u32, Box<Node>),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    /// `max` is u32::MAX for none; `at` is where its quantifier is in the pattern.
    Rep {
        node: Box<Node>,
        min: u32,
        max: u32,
        greedy: bool,
        at: usize,
    },
}

struct Parser<'a> {
    src: &'a str,
    /// Each character and where it starts.
    cs: Vec<(usize, char)>,
    i: usize,
    f: Flags,
    /// The number of capturing groups in the whole pattern (for `\1` without "u").
    total: u32,
    has_names: bool,
    caps: u32,
    names: Vec<(String, u32)>,
    fold: Option<Vec<(u32, u32)>>,
}

type R<T> = Result<T, PatternError>;

impl<'a> Parser<'a> {
    fn new(src: &'a str, f: Flags) -> Parser<'a> {
        let cs: Vec<(usize, char)> = src.char_indices().collect();
        // Count the groups first: without "u", `\3` is a backreference only if there are three.
        let (mut total, mut has_names, mut k, mut class) = (0, false, 0, false);
        while k < cs.len() {
            match cs[k].1 {
                '\\' => k += 1,
                '[' => class = true,
                ']' => class = false,
                '(' if !class => {
                    let next = |j: usize| cs.get(k + j).map(|e| e.1);
                    if next(1) != Some('?') {
                        total += 1;
                    } else if next(2) == Some('<') && !matches!(next(3), Some('=' | '!')) {
                        total += 1;
                        has_names = true;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        let fold = if f.i { Some(fold_table(f.u)) } else { None };
        Parser { src, cs, i: 0, f, total, has_names, caps: 0, names: Vec::new(), fold }
    }

    fn peek(&self) -> Option<char> {
        self.cs.get(self.i).map(|e| e.1)
    }
    fn peek_at(&self, k: usize) -> Option<char> {
        self.cs.get(self.i + k).map(|e| e.1)
    }
    fn pos(&self, k: usize) -> usize {
        self.cs.get(k).map_or(self.src.len(), |e| e.0)
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            return true;
        }
        false
    }
    fn err<T>(&self, from: usize, what: &str) -> R<T> {
        Err(PatternError {
            at: self.pos(from),
            end: self.pos(self.i.max(from + 1)),
            in_flags: false,
            refused: false,
            what: what.into(),
        })
    }
    /// As `err`, for what JavaScript runs and this engine refuses on purpose.
    fn refuse<T>(&self, from: usize, what: &str) -> R<T> {
        self.err(from, what).map_err(|e| PatternError { refused: true, ..e })
    }
    fn text(&self, from: usize) -> &str {
        &self.src[self.pos(from)..self.pos(self.i)]
    }

    fn char_node(&self, c: u32) -> Node {
        if let Some(fold) = &self.fold {
            let v = close_case(vec![(c, c)], fold);
            if v.len() > 1 || v[0].0 != v[0].1 {
                return Node::Class(v);
            }
        }
        Node::Char(c)
    }
    fn class_node(&self, v: Ranges, negated: bool) -> Node {
        let v = match &self.fold {
            Some(fold) => close_case(v, fold),
            None => v,
        };
        Node::Class(if negated { negate(&v) } else { v })
    }

    fn parse(&mut self) -> R<Node> {
        let n = self.alt()?;
        if self.peek() == Some(')') {
            self.i += 1;
            return self.err(self.i - 1, "a `)` with no `(` before it: remove it, or write `\\)` for the character");
        }
        Ok(n)
    }

    fn alt(&mut self) -> R<Node> {
        let mut alts = vec![self.seq()?];
        while self.eat('|') {
            alts.push(self.seq()?);
        }
        Ok(if alts.len() == 1 { alts.pop().unwrap() } else { Node::Alt(alts) })
    }

    fn seq(&mut self) -> R<Node> {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let at = self.i;
            let (atom, can_repeat) = self.atom()?;
            let q = self.i;
            if let Some((min, max, greedy)) = self.quantifier()? {
                if !can_repeat {
                    let what = alloc::format!(
                        "`{}` cannot be repeated: it matches a place, not a character",
                        self.text(at).trim_end_matches(['*', '+', '?'])
                    );
                    return self.err(at, &what);
                }
                items.push(Node::Rep { node: Box::new(atom), min, max, greedy, at: self.pos(q) });
            } else {
                items.push(atom);
            }
        }
        Ok(match items.len() {
            0 => Node::Empty,
            1 => items.pop().unwrap(),
            _ => Node::Cat(items),
        })
    }

    /// `{m}`, `{m,}`, `{m,n}` at the current place, without moving: its numbers and length.
    fn braces(&self) -> Option<(u32, u32, usize)> {
        let mut k = self.i + 1;
        let num = |k: &mut usize| -> Option<u32> {
            let start = *k;
            let mut n: u64 = 0;
            while let Some(d) = self.cs.get(*k).and_then(|e| e.1.to_digit(10)) {
                n = (n * 10 + d as u64).min(u32::MAX as u64 - 1);
                *k += 1;
            }
            if *k == start {
                None
            } else {
                Some(n as u32)
            }
        };
        let min = num(&mut k)?;
        let mut max = min;
        if self.cs.get(k).map(|e| e.1) == Some(',') {
            k += 1;
            max = if self.cs.get(k).map(|e| e.1) == Some('}') { u32::MAX } else { num(&mut k)? };
        }
        if self.cs.get(k).map(|e| e.1) != Some('}') {
            return None;
        }
        Some((min, max, k + 1 - self.i))
    }

    fn quantifier(&mut self) -> R<Option<(u32, u32, bool)>> {
        let at = self.i;
        let (min, max) = match self.peek() {
            Some('*') => (0, u32::MAX),
            Some('+') => (1, u32::MAX),
            Some('?') => (0, 1),
            Some('{') => {
                match self.braces() {
                    Some((min, max, len)) => {
                        self.i += len - 1;
                        if min > max {
                            self.i += 1;
                            let what = alloc::format!("the repetition `{}` asks for more at least than at most: write the smaller number first", self.text(at));
                            return self.err(at, &what);
                        }
                        (min, max)
                    }
                    None => return Ok(None),
                }
            }
            _ => return Ok(None),
        };
        self.i += 1;
        let greedy = !self.eat('?');
        Ok(Some((min, max, greedy)))
    }

    fn atom(&mut self) -> R<(Node, bool)> {
        let at = self.i;
        let c = self.peek().unwrap();
        self.i += 1;
        let node = match c {
            '^' => return Ok((Node::Look(if self.f.m { Look::LineStart } else { Look::Start }), false)),
            '$' => return Ok((Node::Look(if self.f.m { Look::LineEnd } else { Look::End }), false)),
            '.' => {
                let v = if self.f.s { vec![(0, MAX)] } else { negate(&line_ends()) };
                Node::Class(v)
            }
            '(' => return Ok((self.group(at)?, true)),
            '[' => self.class(at)?,
            '\\' => return self.escape(at),
            '*' | '+' | '?' => {
                let what = alloc::format!("`{c}` has nothing before it to repeat: write `\\{c}` for the character");
                return self.err(at, &what);
            }
            '{' => {
                self.i -= 1;
                let q = self.braces();
                self.i += 1;
                if q.is_some() {
                    return self
                        .err(at, "a repetition `{…}` has nothing before it to repeat: write `\\{` for the character");
                }
                if self.f.u {
                    return self
                        .err(at, "a `{` that is not a repetition such as `{2,5}`: write `\\{` for the character");
                }
                self.char_node('{' as u32)
            }
            '}' | ']' if self.f.u => {
                let what = alloc::format!("a `{c}` with nothing it closes: write `\\{c}` for the character");
                return self.err(at, &what);
            }
            c => self.char_node(c as u32),
        };
        Ok((node, true))
    }

    fn group(&mut self, at: usize) -> R<Node> {
        let mut name = None;
        if self.eat('?') {
            match self.peek() {
                Some(':') => self.i += 1,
                Some('=') => {
                    self.i += 1;
                    return self.refuse(at, "a lookahead `(?=…)` is not supported (it can make matching slow): match what must follow in a group of its own and read the group, or test it with a second pattern");
                }
                Some('!') => {
                    self.i += 1;
                    return self.refuse(at, "a negative lookahead `(?!…)` is not supported (it can make matching slow): test the text with a second pattern, or write what may not follow as a class `[^…]`");
                }
                Some('<') if matches!(self.peek_at(1), Some('=')) => {
                    self.i += 2;
                    return self.refuse(at, "a lookbehind `(?<=…)` is not supported: match what must come before in the pattern and read the part after it from a group");
                }
                Some('<') if matches!(self.peek_at(1), Some('!')) => {
                    self.i += 2;
                    return self.refuse(at, "a negative lookbehind `(?<!…)` is not supported: match `(?:^|[^…])` before it and read the part after it from a group, or use `\\b`");
                }
                Some('<') => {
                    self.i += 1;
                    let start = self.i;
                    let n = self.group_name()?;
                    if self.names.iter().any(|e| e.0 == n) {
                        let what = alloc::format!("the group name `{n}` is given twice: name each group differently");
                        return self.err(start, &what);
                    }
                    name = Some(n);
                }
                _ => {
                    if matches!(self.peek(), Some('i' | 'm' | 's' | '-')) {
                        return self.refuse(
                            at,
                            "flags inside a pattern, `(?i:…)`, are not supported: give the flag for the whole pattern",
                        );
                    }
                    return self.err(at, "`(?` begins no kind of group: write `(?:` for a group that does not capture, `(?<name>` for a named one, or `\\(?` for the characters");
                }
            }
        } else {
            self.caps += 1;
            let n = self.caps;
            let inner = self.alt()?;
            return self.close(at).map(|_| Node::Cap(n, Box::new(inner)));
        }
        let n = if let Some(name) = name {
            self.caps += 1;
            self.names.push((name, self.caps));
            Some(self.caps)
        } else {
            None
        };
        let inner = self.alt()?;
        self.close(at)?;
        Ok(match n {
            Some(n) => Node::Cap(n, Box::new(inner)),
            None => inner,
        })
    }

    fn close(&mut self, at: usize) -> R<()> {
        if !self.eat(')') {
            let end = self.i;
            self.i = at + 1;
            let e = self.err(at, "a `(` that is never closed: add `)`, or write `\\(` for the character");
            self.i = end;
            return e;
        }
        Ok(())
    }

    fn group_name(&mut self) -> R<String> {
        let start = self.i;
        let mut name = String::new();
        loop {
            match self.peek() {
                Some('>') => {
                    self.i += 1;
                    break;
                }
                Some(c) if c == '$' || c == '_' || c.is_alphabetic() || (!name.is_empty() && c.is_alphanumeric()) => {
                    name.push(c);
                    self.i += 1;
                }
                _ => {
                    return self.err(
                        start,
                        "a group's name is a letter, then letters, digits and `_`, then `>`: `(?<year>\\d+)`",
                    )
                }
            }
        }
        if name.is_empty() {
            return self
                .err(start, "a group's name is a letter, then letters, digits and `_`, then `>`: `(?<year>\\d+)`");
        }
        Ok(name)
    }

    fn hex(&mut self, n: usize) -> Option<u32> {
        let mut v = 0;
        for k in 0..n {
            v = v * 16 + self.peek_at(k)?.to_digit(16)?;
        }
        self.i += n;
        Some(v)
    }

    /// `\u` and what follows, past the `u`: one character (a pair of surrogates written as two
    /// `\u` is the one character they make), or none if it is not one.
    fn unicode_escape(&mut self) -> R<Option<u32>> {
        if self.f.u && self.peek() == Some('{') {
            let start = self.i - 2;
            self.i += 1;
            let mut v: u32 = 0;
            let mut n = 0;
            while let Some(d) = self.peek().and_then(|c| c.to_digit(16)) {
                v = v.saturating_mul(16).saturating_add(d);
                self.i += 1;
                n += 1;
            }
            if n == 0 || !self.eat('}') || v > MAX {
                return self.err(start, "`\\u{…}` is a character's number in hex, at most 10FFFF: `\\u{1F600}`");
            }
            return Ok(Some(v));
        }
        let Some(hi) = self.hex(4) else { return Ok(None) };
        if (0xD800..0xDC00).contains(&hi) && self.peek() == Some('\\') && self.peek_at(1) == Some('u') {
            let back = self.i;
            self.i += 2;
            match self.hex(4) {
                Some(lo) if (0xDC00..0xE000).contains(&lo) => {
                    return Ok(Some(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)))
                }
                _ => self.i = back,
            }
        }
        Ok(Some(hi))
    }

    /// Without "u": an octal escape (`\0`, `\12`, `\377`), the first digit not yet read.
    fn octal(&mut self) -> u32 {
        let first = self.peek().and_then(|c| c.to_digit(8)).unwrap();
        self.i += 1;
        let mut v = first;
        for _ in 0..(if first <= 3 { 2 } else { 1 }) {
            match self.peek().and_then(|c| c.to_digit(8)) {
                Some(d) => {
                    v = v * 8 + d;
                    self.i += 1;
                }
                None => break,
            }
        }
        v
    }

    /// What an escape that stands for one character means, past the `\` (in a class or not);
    /// none if it is not one.
    fn char_escape(&mut self, at: usize, in_class: bool) -> R<Option<u32>> {
        let Some(c) = self.peek() else {
            return self.err(at, "the pattern ends with a `\\`: write `\\\\` for a backslash");
        };
        self.i += 1;
        let v = match c {
            't' => 9,
            'n' => 10,
            'v' => 11,
            'f' => 12,
            'r' => 13,
            'b' if in_class => 8,
            '0' if !self.peek().is_some_and(|d| d.is_ascii_digit()) => 0,
            '0' if self.f.u => {
                return self
                    .err(at, "`\\0` is the character 0 only with no digit after it: write `\\x00` and then the digit")
            }
            '0'..='7' if !self.f.u && (in_class || c == '0') => {
                self.i -= 1;
                self.octal()
            }
            'c' => match self.peek() {
                Some(l) if l.is_ascii_alphabetic() => {
                    self.i += 1;
                    l as u32 % 32
                }
                Some(l) if in_class && !self.f.u && (l.is_ascii_digit() || l == '_') => {
                    self.i += 1;
                    l as u32 % 32
                }
                _ if self.f.u => return self.err(
                    at,
                    "`\\c` is a control character with a letter after it, as `\\cJ`: write `\\\\c` for the characters",
                ),
                _ => {
                    // (Annex B: a backslash, and the `c` is read as itself next.)
                    self.i -= 1;
                    '\\' as u32
                }
            },
            'x' => match self.hex(2) {
                Some(v) => v,
                None if self.f.u => return self.err(at, "`\\x` is a character's number in two hex digits, as `\\x41`"),
                None => 'x' as u32,
            },
            'u' => match self.unicode_escape()? {
                Some(v) => v,
                None if self.f.u => {
                    return self
                        .err(at, "`\\u` is a character's number in four hex digits, as `\\u00e9`, or `\\u{1F600}`")
                }
                None => 'u' as u32,
            },
            '^' | '$' | '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '/' => c as u32,
            '-' if in_class || !self.f.u => '-' as u32,
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => {
                self.i -= 1;
                return Ok(None);
            }
            'p' | 'P' if self.f.u => {
                self.i -= 1;
                return Ok(None);
            }
            'k' if self.f.u || self.has_names => {
                self.i -= 1;
                return Ok(None);
            }
            '1'..='9' => {
                self.i -= 1;
                return Ok(None);
            }
            _ if self.f.u => {
                let what = if c == '-' {
                    "`\\-` is an escape only inside `[…]` with \"u\" (or with `\\p{…}`, which implies it): write `-`"
                        .to_string()
                } else {
                    alloc::format!(
                        "`\\{c}` is not an escape with \"u\" (or with `\\p{{…}}`, which implies it): write `{c}`"
                    )
                };
                return self.err(at, &what);
            }
            // (Annex B: any other character escaped is itself.)
            _ => c as u32,
        };
        Ok(Some(v))
    }

    /// `\d` and the like, `\p{…}`, past the `\`: the class, or none if it is not one.
    fn class_escape(&mut self, at: usize) -> R<Option<Ranges>> {
        let ext = self.f.u && self.f.i;
        let v = match self.peek() {
            Some('d') => digits(),
            Some('D') => negate(&digits()),
            Some('s') => spaces(),
            Some('S') => negate(&spaces()),
            Some('w') => words(ext),
            Some('W') => negate(&words(ext)),
            Some(p @ ('p' | 'P')) if self.f.u => {
                self.i += 1;
                if !self.eat('{') {
                    return self.err(at, "`\\p` is a property in braces, as `\\p{L}` for a letter");
                }
                let start = self.i;
                while self.peek().is_some_and(|c| c != '}') {
                    self.i += 1;
                }
                let name = self.text(start).to_string();
                if !self.eat('}') {
                    return self.err(at, "`\\p{` is never closed: add `}`");
                }
                let Some(v) = property(&name) else {
                    let what = alloc::format!("`\\{p}{{{name}}}` is not a property this engine knows: write a general category (`L`, `Lu`, `N`, `P`, …), `sc=` or `scx=` and a script (`sc=Greek`), or a binary property (`Alphabetic`, `White_Space`, `Emoji`, …)");
                    return self.err(at, &what);
                };
                return Ok(Some(if p == 'P' { negate(&v) } else { v }));
            }
            _ => return Ok(None),
        };
        self.i += 1;
        Ok(Some(v))
    }

    fn escape(&mut self, at: usize) -> R<(Node, bool)> {
        match self.peek() {
            Some('b') => {
                self.i += 1;
                return Ok((Node::Look(Look::Word), false));
            }
            Some('B') => {
                self.i += 1;
                return Ok((Node::Look(Look::NotWord), false));
            }
            _ => {}
        }
        if let Some(v) = self.class_escape(at)? {
            return Ok((self.class_node(v, false), true));
        }
        if let Some(c) = self.char_escape(at, false)? {
            return Ok((self.char_node(c), true));
        }
        // What is left: `\1`… and `\k`.
        match self.peek() {
            Some('k') => {
                self.i += 1;
                if self.eat('<') {
                    while self.peek().is_some_and(|c| c != '>') {
                        self.i += 1;
                    }
                    self.eat('>');
                    return self.refuse(at, "a backreference `\\k<name>` is not supported (it can make matching take very long): repeat the group's pattern instead, or compare the groups after the match");
                }
                self.refuse(at, "`\\k` is a backreference to a named group, as `\\k<name>`, which is not supported: write `k` for the letter")
            }
            Some(_) => {
                let start = self.i;
                let mut n: u64 = 0;
                while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) {
                    n = (n * 10 + d as u64).min(1 << 40);
                    self.i += 1;
                }
                if n <= self.total as u64 {
                    let what = alloc::format!("`\\{n}` is a backreference, which is not supported (it can make matching take very long): repeat the group's pattern instead, or compare the groups after the match");
                    return self.refuse(at, &what);
                }
                if self.f.u {
                    let what = alloc::format!("`\\{n}` is not an escape with \"u\" (there is no group {n}, and a backreference is not supported): for a character by its number write `\\x…` or `\\u{{…}}`");
                    return self.err(at, &what);
                }
                // Annex B: `\8` and `\9` are themselves; other digits an octal escape.
                self.i = start;
                let c = if matches!(self.peek(), Some('8' | '9')) {
                    self.i += 1;
                    self.cs[start].1 as u32
                } else {
                    self.octal()
                };
                Ok((self.char_node(c), true))
            }
            None => unreachable!(),
        }
    }

    fn class(&mut self, at: usize) -> R<Node> {
        let negated = self.eat('^');
        let mut v: Ranges = Vec::new();
        loop {
            let Some(c) = self.peek() else {
                self.i = at + 1;
                return self.err(at, "a `[` that is never closed: add `]`, or write `\\[` for the character");
            };
            if c == ']' {
                self.i += 1;
                break;
            }
            let a_at = self.i;
            let a = self.class_atom()?;
            if self.peek() == Some('-') && self.peek_at(1).is_some_and(|c| c != ']') {
                self.i += 1;
                let b = self.class_atom()?;
                match (a, b) {
                    (Ok(x), Ok(y)) => {
                        if x > y {
                            let what = alloc::format!(
                                "the range `{}` goes backwards: write the smaller character first",
                                self.text(a_at)
                            );
                            return self.err(a_at, &what);
                        }
                        v.push((x, y));
                    }
                    (a, b) => {
                        if self.f.u {
                            let what = alloc::format!("`{}` is a range between a class and something else: a range is between two characters; write `\\-` for the dash", self.text(a_at));
                            return self.err(a_at, &what);
                        }
                        for x in [a, Ok('-' as u32), b] {
                            match x {
                                Ok(c) => v.push((c, c)),
                                Err(r) => v.extend(r),
                            }
                        }
                    }
                }
            } else {
                match a {
                    Ok(c) => v.push((c, c)),
                    Err(r) => v.extend(r),
                }
            }
        }
        Ok(self.class_node(norm(v), negated))
    }

    /// One character (Ok) or a class (Err) inside `[…]`.
    fn class_atom(&mut self) -> R<Result<u32, Ranges>> {
        let at = self.i;
        let c = self.peek().unwrap();
        self.i += 1;
        if c != '\\' {
            return Ok(Ok(c as u32));
        }
        if let Some(v) = self.class_escape(at)? {
            return Ok(Err(v));
        }
        if let Some(c) = self.char_escape(at, true)? {
            return Ok(Ok(c));
        }
        let c = self.peek().unwrap();
        if self.f.u {
            let what = alloc::format!("`\\{c}` is not an escape inside `[…]`: write `{c}`");
            self.i += 1;
            return self.err(at, &what);
        }
        self.i += 1;
        if c.is_ascii_digit() {
            // `\8`, `\9`: themselves (the octal ones were read above).
            return Ok(Ok(c as u32));
        }
        Ok(Ok(c as u32))
    }
}

// ---------------------------------------------------------------- the program

#[derive(Debug, Clone, Copy)]
enum Inst {
    Char(u32),
    Class(u32),
    Match,
    /// Try the first, then the second.
    Split(u32, u32),
    Jmp(u32),
    Save(u32),
    /// Unset the capture slots from..to (a repetition's groups, at each pass).
    Clear(u32, u32),
    /// Where this pass of a repetition began (a progress slot).
    Mark(u32),
    /// The end of a pass that must not be empty: dies if nothing was taken since its Mark.
    Check(u32),
    Look(Look),
}

struct Class {
    ranges: Vec<(u32, u32)>,
    ascii: [u64; 2],
}

impl Class {
    fn new(ranges: Vec<(u32, u32)>) -> Class {
        let mut ascii = [0u64; 2];
        for &(a, b) in &ranges {
            for c in a..=b.min(127) {
                ascii[c as usize / 64] |= 1 << (c % 64);
            }
        }
        Class { ranges, ascii }
    }
    #[inline]
    fn has(&self, c: u32) -> bool {
        if c < 128 {
            return self.ascii[c as usize / 64] >> (c % 64) & 1 == 1;
        }
        contains(&self.ranges, c)
    }
}

/// The largest program a pattern may make.
const LIMIT: usize = 200_000;

struct Compiler {
    insts: Vec<Inst>,
    classes: Vec<Class>,
    progress: u32,
}

fn has_caps(n: &Node, lo: &mut u32, hi: &mut u32) {
    match n {
        Node::Cap(k, inner) => {
            *lo = (*lo).min(*k);
            *hi = (*hi).max(*k);
            has_caps(inner, lo, hi);
        }
        Node::Cat(v) | Node::Alt(v) => v.iter().for_each(|x| has_caps(x, lo, hi)),
        Node::Rep { node, .. } => has_caps(node, lo, hi),
        _ => {}
    }
}

fn nullable(n: &Node) -> bool {
    match n {
        Node::Empty | Node::Look(_) => true,
        Node::Char(_) | Node::Class(_) => false,
        Node::Cap(_, x) => nullable(x),
        Node::Cat(v) => v.iter().all(nullable),
        Node::Alt(v) => v.iter().any(nullable),
        Node::Rep { node, min, .. } => *min == 0 || nullable(node),
    }
}

impl Compiler {
    fn push(&mut self, i: Inst) -> R<u32> {
        if self.insts.len() >= LIMIT {
            return Err(PatternError { at: 0, end: 0, in_flags: false, refused: false, what: String::new() });
        }
        self.insts.push(i);
        Ok(self.insts.len() as u32 - 1)
    }
    fn here(&self) -> u32 {
        self.insts.len() as u32
    }
    fn patch(&mut self, at: u32, to: u32, second: bool) {
        match &mut self.insts[at as usize] {
            Inst::Split(a, b) => {
                if second {
                    *b = to
                } else {
                    *a = to
                }
            }
            Inst::Jmp(a) => *a = to,
            _ => {}
        }
    }

    fn node(&mut self, n: &Node) -> R<()> {
        match n {
            Node::Empty => {}
            Node::Char(c) => {
                self.push(Inst::Char(*c))?;
            }
            Node::Class(v) => {
                if v.len() == 1 && v[0].0 == v[0].1 {
                    self.push(Inst::Char(v[0].0))?;
                } else {
                    self.classes.push(Class::new(v.clone()));
                    self.push(Inst::Class(self.classes.len() as u32 - 1))?;
                }
            }
            Node::Look(l) => {
                self.push(Inst::Look(*l))?;
            }
            Node::Cap(k, inner) => {
                self.push(Inst::Save(2 * k))?;
                self.node(inner)?;
                self.push(Inst::Save(2 * k + 1))?;
            }
            Node::Cat(v) => {
                for x in v {
                    self.node(x)?;
                }
            }
            Node::Alt(v) => {
                let mut ends = Vec::new();
                for (k, x) in v.iter().enumerate() {
                    if k + 1 < v.len() {
                        let split = self.push(Inst::Split(0, 0))?;
                        self.patch(split, split + 1, false);
                        self.node(x)?;
                        ends.push(self.push(Inst::Jmp(0))?);
                        let next = self.here();
                        self.patch(split, next, true);
                    } else {
                        self.node(x)?;
                    }
                }
                let end = self.here();
                for e in ends {
                    self.patch(e, end, false);
                }
            }
            Node::Rep { node, min, max, greedy, .. } => self.rep(node, *min, *max, *greedy)?,
        }
        Ok(())
    }

    /// One pass of a repetition: its groups cleared first, and (when `check`) refused if it took nothing.
    fn pass(&mut self, x: &Node, caps: Option<(u32, u32)>, check: bool) -> R<()> {
        let slot = self.progress;
        if check {
            self.progress += 1;
            self.push(Inst::Mark(slot))?;
        }
        if let Some((lo, hi)) = caps {
            self.push(Inst::Clear(2 * lo, 2 * hi + 2))?;
        }
        self.node(x)?;
        if check {
            self.push(Inst::Check(slot))?;
        }
        Ok(())
    }

    fn rep(&mut self, x: &Node, min: u32, max: u32, greedy: bool) -> R<()> {
        let (mut lo, mut hi) = (u32::MAX, 0);
        has_caps(x, &mut lo, &mut hi);
        let caps = if lo <= hi { Some((lo, hi)) } else { None };
        let check = nullable(x);
        for _ in 0..min {
            self.pass(x, caps, false)?;
        }
        if max == u32::MAX {
            let split = self.push(Inst::Split(0, 0))?;
            self.pass(x, caps, check)?;
            self.push(Inst::Jmp(split))?;
            let out = self.here();
            let (a, b) = if greedy { (split + 1, out) } else { (out, split + 1) };
            self.insts[split as usize] = Inst::Split(a, b);
        } else {
            let mut splits = Vec::new();
            for _ in min..max {
                let split = self.push(Inst::Split(0, 0))?;
                splits.push(split);
                self.pass(x, caps, check)?;
            }
            let out = self.here();
            for split in splits {
                let (a, b) = if greedy { (split + 1, out) } else { (out, split + 1) };
                self.insts[split as usize] = Inst::Split(a, b);
            }
        }
        Ok(())
    }
}

/// A rough count of the instructions a tree makes, to refuse one too large before making it.
fn size(n: &Node) -> u64 {
    match n {
        Node::Empty => 0,
        Node::Char(_) | Node::Class(_) | Node::Look(_) => 1,
        Node::Cap(_, x) => size(x) + 2,
        Node::Cat(v) => v.iter().map(size).sum(),
        Node::Alt(v) => v.iter().map(|x| size(x) + 2).sum(),
        Node::Rep { node, min, max, .. } => {
            let one = size(node) + 4;
            let times = if *max == u32::MAX { *min as u64 + 1 } else { *max as u64 };
            one.saturating_mul(times.max(1))
        }
    }
}

/// The first repetition, depth first, that makes the tree too large: where its quantifier is.
fn too_large(n: &Node) -> Option<usize> {
    match n {
        Node::Cap(_, x) => too_large(x),
        Node::Cat(v) | Node::Alt(v) => v.iter().find_map(too_large),
        Node::Rep { node, at, .. } => too_large(node).or(if size(n) > LIMIT as u64 { Some(*at) } else { None }),
        _ => None,
    }
}

// ---------------------------------------------------------------- the machine

#[derive(Clone, Copy)]
enum Frame {
    Explore(u32),
    Restore(u32, usize),
}

const NONE: usize = usize::MAX;

/// The threads at one place in the text, in their order of preference, each with its slots; and
/// the states already reached there (a state is an instruction, and for a Split or a Jmp inside
/// passes of repetitions that may be empty, which of those passes began at this very place).
struct Threads {
    sparse: Vec<u32>,
    dense: Vec<u32>,
    seen: usize,
    pcs: Vec<u32>,
    len: usize,
    slots: Vec<usize>,
}

impl Threads {
    fn new(n: usize, keys: usize, stride: usize) -> Threads {
        Threads {
            sparse: vec![0; keys],
            dense: vec![0; keys],
            seen: 0,
            pcs: vec![0; n],
            len: 0,
            slots: vec![NONE; n * stride],
        }
    }
    fn clear(&mut self) {
        self.seen = 0;
        self.len = 0;
    }
    /// Whether the state was reached already; it is from now on.
    #[inline]
    fn reached(&mut self, key: u32) -> bool {
        let k = self.sparse[key as usize] as usize;
        if k < self.seen && self.dense[k] == key {
            return true;
        }
        self.sparse[key as usize] = self.seen as u32;
        self.dense[self.seen] = key;
        self.seen += 1;
        false
    }
}

/// What a search keeps between calls, so a call allocates nothing.
struct Cache {
    stride: usize,
    clist: Threads,
    nlist: Threads,
    stack: Vec<Frame>,
    cur: Vec<usize>,
    best: Vec<usize>,
}

impl Cache {
    fn new(prog: &Prog, stride: usize) -> Cache {
        let n = prog.insts.len();
        Cache {
            stride,
            clist: Threads::new(n, prog.keys, stride),
            nlist: Threads::new(n, prog.keys, stride),
            stack: Vec::with_capacity(16),
            cur: vec![NONE; stride],
            best: vec![NONE; stride],
        }
    }
}

struct Prog {
    insts: Vec<Inst>,
    classes: Vec<Class>,
    /// Capture slots: two for the whole match and two for each group.
    caps: usize,
    progress: usize,
    /// Every path begins with `^` (without "m"): a match can only begin at 0.
    anchored: bool,
    /// The bytes a match can begin with, if not every byte (and not an empty match).
    first: Option<[bool; 256]>,
    /// The UTF-8 text every match begins with, if any.
    prefix: Vec<u8>,
    /// `\b`'s word characters: with "iu", ſ and K too.
    word_ext: bool,
    /// The states: each instruction's first, and for a Split or a Jmp, the progress slots of the
    /// passes it is inside (`inside[pc]`: where they start in `slots_in` and how many).
    base: Vec<u32>,
    inside: Vec<(u32, u32)>,
    slots_in: Vec<u32>,
    keys: usize,
}

#[inline]
fn decode(t: &[u8], i: usize) -> Option<(u32, usize)> {
    let b = *t.get(i)? as u32;
    if b < 0x80 {
        return Some((b, 1));
    }
    let c = |k: usize| (t[i + k] & 0x3F) as u32;
    Some(if b < 0xE0 {
        (((b & 0x1F) << 6) | c(1), 2)
    } else if b < 0xF0 {
        (((b & 0x0F) << 12) | (c(1) << 6) | c(2), 3)
    } else {
        (((b & 0x07) << 18) | (c(1) << 12) | (c(2) << 6) | c(3), 4)
    })
}

/// The character that ends just before `i`.
#[inline]
fn before(t: &[u8], i: usize) -> Option<u32> {
    if i == 0 {
        return None;
    }
    let mut k = i - 1;
    while k > 0 && t[k] & 0xC0 == 0x80 {
        k -= 1;
    }
    decode(t, k).map(|x| x.0)
}

fn utf8(c: u32, out: &mut Vec<u8>) {
    let mut b = [0u8; 4];
    if let Some(ch) = char::from_u32(c) {
        out.extend_from_slice(ch.encode_utf8(&mut b).as_bytes());
    }
}

/// The first byte of a character's UTF-8 (0xED for a lone surrogate, which no text holds).
fn lead(c: u32) -> u8 {
    match c {
        0..=0x7F => c as u8,
        0x80..=0x7FF => 0xC0 | (c >> 6) as u8,
        0x800..=0xFFFF => 0xE0 | (c >> 12) as u8,
        _ => 0xF0 | (c >> 18) as u8,
    }
}

impl Prog {
    fn is_word(&self, c: Option<u32>) -> bool {
        match c {
            Some(c) if c < 128 => (c as u8).is_ascii_alphanumeric() || c == 95,
            Some(0x17F | 0x212A) => self.word_ext,
            _ => false,
        }
    }

    fn look(&self, l: Look, t: &[u8], at: usize) -> bool {
        match l {
            Look::Start => at == 0,
            Look::End => at == t.len(),
            Look::LineStart => at == 0 || before(t, at).is_some_and(is_line_end),
            Look::LineEnd => at == t.len() || decode(t, at).is_some_and(|x| is_line_end(x.0)),
            Look::Word | Look::NotWord => {
                let w = self.is_word(before(t, at)) != self.is_word(decode(t, at).map(|x| x.0));
                w == (l == Look::Word)
            }
        }
    }

    /// The states each instruction can be in (see `Threads`). Passes nest, so the passes an
    /// instruction is inside are those whose Mark is open where it is.
    fn states(&mut self) -> Result<(), ()> {
        let mut open: Vec<u32> = Vec::new();
        let mut keys: usize = 0;
        for inst in &self.insts {
            self.base.push(keys as u32);
            let mut n = 0;
            match *inst {
                Inst::Mark(k) => open.push(k),
                Inst::Check(_) => {
                    open.pop();
                }
                Inst::Split(..) | Inst::Jmp(_) if !open.is_empty() => {
                    // (More than 12 nested is a pattern no one writes: refused as too large.)
                    if open.len() > 12 {
                        return Err(());
                    }
                    n = open.len();
                }
                _ => {}
            }
            self.inside.push((self.slots_in.len() as u32, n as u32));
            self.slots_in.extend_from_slice(&open[open.len() - n..]);
            keys += 1 << n;
            if keys > LIMIT * 8 {
                return Err(());
            }
        }
        self.keys = keys;
        Ok(())
    }

    /// What the program can do first, looked at without the text: the bytes a match begins with
    /// and the literal it begins with. (A place, `^` or `\b`, is taken to hold: that only finds more.)
    fn starts(&mut self) {
        let n = self.insts.len();
        let mut seen = vec![false; n];
        let mut stack = vec![0u32];
        let mut set = [false; 256];
        let mut ok = true;
        while let Some(pc) = stack.pop() {
            if seen[pc as usize] {
                continue;
            }
            seen[pc as usize] = true;
            match self.insts[pc as usize] {
                Inst::Char(c) => {
                    set[lead(c) as usize] = true;
                }
                Inst::Class(k) => {
                    for &(a, b) in &self.classes[k as usize].ranges {
                        for x in lead(a)..=lead(b) {
                            set[x as usize] = true;
                        }
                    }
                }
                Inst::Match => ok = false,
                Inst::Split(a, b) => {
                    stack.push(b);
                    stack.push(a);
                }
                Inst::Jmp(a) => stack.push(a),
                Inst::Save(_) | Inst::Look(_) | Inst::Clear(..) | Inst::Mark(_) | Inst::Check(_) => stack.push(pc + 1),
            }
        }
        // Anchored: every way from the start meets `^` before anything else.
        let mut anchored = true;
        {
            let mut seen = vec![false; n];
            let mut stack = vec![0u32];
            while let Some(pc) = stack.pop() {
                if core::mem::replace(&mut seen[pc as usize], true) {
                    continue;
                }
                match self.insts[pc as usize] {
                    Inst::Look(Look::Start) => {}
                    Inst::Split(a, b) => {
                        stack.push(a);
                        stack.push(b);
                    }
                    Inst::Jmp(a) => stack.push(a),
                    Inst::Save(_) | Inst::Clear(..) | Inst::Mark(_) | Inst::Check(_) | Inst::Look(_) => {
                        stack.push(pc + 1)
                    }
                    _ => anchored = false,
                }
            }
        }
        self.anchored = anchored;
        // (A byte inside a character never begins one.)
        set[0x80..0xC0].fill(false);
        if ok && set.iter().any(|b| !b) {
            self.first = Some(set);
        }
        let mut pc = 0;
        let mut prefix = Vec::new();
        loop {
            match self.insts[pc] {
                Inst::Save(_) | Inst::Clear(..) => pc += 1,
                Inst::Char(c) => {
                    utf8(c, &mut prefix);
                    pc += 1;
                }
                _ => break,
            }
        }
        if prefix.len() > 1 {
            self.prefix = prefix;
        }
    }

    /// The next place at or after `at` where a match could begin, or none.
    #[inline]
    fn skip(&self, t: &[u8], at: usize) -> Option<usize> {
        if !self.prefix.is_empty() {
            let p = &self.prefix;
            let mut i = at;
            while i + p.len() <= t.len() {
                match t[i..t.len() - p.len() + 1].iter().position(|&b| b == p[0]) {
                    Some(k) => i += k,
                    None => return None,
                }
                if &t[i..i + p.len()] == p.as_slice() {
                    return Some(i);
                }
                i += 1;
            }
            return None;
        }
        if let Some(set) = &self.first {
            return t[at..].iter().position(|&b| set[b as usize]).map(|k| at + k);
        }
        Some(at)
    }

    /// Every thread that `pc` leads to at `at` without taking a character, in order, into `list`.
    #[inline]
    fn add(
        &self,
        list: &mut Threads,
        stack: &mut Vec<Frame>,
        cur: &mut [usize],
        stride: usize,
        pc: u32,
        t: &[u8],
        at: usize,
    ) {
        let caps = stride - self.progress;
        stack.push(Frame::Explore(pc));
        while let Some(f) = stack.pop() {
            let mut pc = match f {
                Frame::Explore(pc) => pc,
                Frame::Restore(s, v) => {
                    cur[s as usize] = v;
                    continue;
                }
            };
            loop {
                match self.insts[pc as usize] {
                    Inst::Save(s) => {
                        if (s as usize) < caps {
                            stack.push(Frame::Restore(s, cur[s as usize]));
                            cur[s as usize] = at;
                        }
                        pc += 1;
                    }
                    Inst::Clear(a, b) => {
                        for s in a as usize..(b as usize).min(caps) {
                            if cur[s] != NONE {
                                stack.push(Frame::Restore(s as u32, cur[s]));
                                cur[s] = NONE;
                            }
                        }
                        pc += 1;
                    }
                    Inst::Mark(k) => {
                        let s = caps + k as usize;
                        stack.push(Frame::Restore(s as u32, cur[s]));
                        cur[s] = at;
                        pc += 1;
                    }
                    Inst::Check(k) => {
                        if cur[caps + k as usize] == at {
                            break;
                        }
                        pc += 1;
                    }
                    Inst::Look(l) => {
                        if !self.look(l, t, at) {
                            break;
                        }
                        pc += 1;
                    }
                    _ => {
                        // Two threads in the same state have the same future: the first is kept.
                        // (Inside a pass that may be empty, whether it began here is part of the
                        // state: a pass begun here may not end here, one begun before may.)
                        let mut key = self.base[pc as usize];
                        let (from, n) = self.inside[pc as usize];
                        for (bit, &s) in self.slots_in[from as usize..(from + n) as usize].iter().enumerate() {
                            if cur[caps + s as usize] == at {
                                key += 1 << bit;
                            }
                        }
                        if list.reached(key) {
                            break;
                        }
                        match self.insts[pc as usize] {
                            Inst::Jmp(a) => pc = a,
                            Inst::Split(a, b) => {
                                stack.push(Frame::Explore(b));
                                pc = a;
                            }
                            _ => {
                                let k = pc as usize * stride;
                                list.slots[k..k + stride].copy_from_slice(cur);
                                list.pcs[list.len] = pc;
                                list.len += 1;
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    /// The leftmost-first match at or after `start` (exactly at it, if `anchored`): true, with its
    /// slots in `cache.best`. `quick`: any match will do (for a yes or no).
    fn run(&self, cache: &mut Cache, t: &[u8], start: usize, anchored: bool, quick: bool) -> bool {
        if start > t.len() {
            return false;
        }
        let anchored = anchored || self.anchored;
        if self.anchored && start > 0 {
            return false;
        }
        let stride = cache.stride;
        let Cache { clist, nlist, stack, cur, best, .. } = cache;
        clist.clear();
        let mut matched = false;
        let mut at = start;
        loop {
            if !matched && (at == start || !anchored) {
                if clist.len == 0 {
                    // (A fresh start: what was reached at another place does not count here.)
                    clist.clear();
                    if !anchored {
                        match self.skip(t, at) {
                            Some(k) => at = k,
                            None => break,
                        }
                    }
                }
                cur.fill(NONE);
                cur[0] = at;
                self.add(clist, stack, cur, stride, 0, t, at);
            }
            if clist.len == 0 {
                // Nothing began here: on to the next character, if a match may begin there.
                if matched || anchored || at >= t.len() {
                    break;
                }
                at += decode(t, at).map_or(1, |x| x.1);
                continue;
            }
            let ch = decode(t, at);
            nlist.clear();
            for i in 0..clist.len {
                let pc = clist.pcs[i];
                let k = pc as usize * stride;
                let take = match self.insts[pc as usize] {
                    Inst::Match => {
                        best.copy_from_slice(&clist.slots[k..k + stride]);
                        best[1] = at;
                        matched = true;
                        if quick {
                            return true;
                        }
                        break;
                    }
                    Inst::Char(c) => ch.is_some_and(|x| x.0 == c),
                    Inst::Class(n) => ch.is_some_and(|x| self.classes[n as usize].has(x.0)),
                    _ => false,
                };
                if take {
                    let next = at + ch.unwrap().1;
                    cur.copy_from_slice(&clist.slots[k..k + stride]);
                    self.add(nlist, stack, cur, stride, pc + 1, t, next);
                }
            }
            core::mem::swap(clist, nlist);
            match ch {
                Some((_, n)) => at += n,
                None => break,
            }
        }
        matched
    }
}

// ---------------------------------------------------------------- the lazy DFA

/// The Pike VM's threads at a place, in their order, as one state, made the first time it is
/// reached and kept, with its step on each kind of character: so a match's end (without its
/// groups) costs a table lookup a character. For a program with no pass that may be empty (no
/// Mark or Check: what threads there are is then all their future); the others run on the VM.
///
/// A state is the threads before their closure (the instructions they stand at after taking a
/// character) and what the character before was (the text's start, a word character, a line's
/// end), so a place such as `\b`, which needs the character after it too, is decided on the step,
/// when that character is known. Characters are grouped into kinds that no instruction tells
/// apart. A state also says whether a match has been seen: after one, no new thread starts.
struct Dfa {
    /// The intervals of code points (each begins at `bounds[k]`) and the kind of each.
    bounds: Vec<u32>,
    kind_of: Vec<u16>,
    ascii: [u16; 128],
    kinds: usize,
    /// For each instruction that takes a character, the kinds it takes, as bits.
    takes: Vec<u64>,
    words: usize,
    word: Vec<bool>,
    line_end: Vec<bool>,
    /// A thread begins at every place until a match is seen (a search), or only at the first.
    restart: bool,
    /// Each state's threads and context (as its key: the context first, then the threads).
    ids: Ids,
    /// For each state and kind (and one more: the text's end), 0 for not yet known, else the
    /// next state plus one, with the top bit set if a match ends before the character.
    table: Vec<u32>,
    resets: u32,
    seen: Vec<bool>,
    /// The state a search begins in, by context, once known.
    starts: [u32; 16],
}

/// Keys (runs of numbers) to the numbers 0, 1, 2… in the order they were first seen: open
/// addressing, FNV. (A `BTreeMap` would do, at twice the size of the module.)
struct Ids {
    keys: Vec<Vec<u32>>,
    slots: Vec<u32>,
}

impl Ids {
    fn new() -> Ids {
        Ids { keys: Vec::new(), slots: vec![u32::MAX; 64] }
    }
    fn hash(key: &[u32]) -> usize {
        let mut h: u32 = 0x811c9dc5;
        for &k in key {
            h = (h ^ k).wrapping_mul(0x01000193);
        }
        h as usize
    }
    fn find(&self, key: &[u32]) -> (usize, Option<u32>) {
        let mask = self.slots.len() - 1;
        let mut i = Ids::hash(key) & mask;
        loop {
            match self.slots[i] {
                u32::MAX => return (i, None),
                id if self.keys[id as usize] == key => return (i, Some(id)),
                _ => i = (i + 1) & mask,
            }
        }
    }
    /// The key's number, and whether it is new.
    fn get_or_add(&mut self, key: &[u32]) -> (u32, bool) {
        let (i, found) = self.find(key);
        if let Some(id) = found {
            return (id, false);
        }
        let id = self.keys.len() as u32;
        self.keys.push(key.to_vec());
        self.slots[i] = id;
        if self.keys.len() * 2 > self.slots.len() {
            let n = self.slots.len() * 2;
            self.slots = vec![u32::MAX; n];
            for (id, k) in self.keys.iter().enumerate() {
                let mut i = Ids::hash(k) & (n - 1);
                while self.slots[i] != u32::MAX {
                    i = (i + 1) & (n - 1);
                }
                self.slots[i] = id as u32;
            }
        }
        (id, true)
    }
    fn clear(&mut self) {
        *self = Ids::new();
    }
}

const DEAD: u32 = u32::MAX >> 1;
const MATCHED: u32 = 1 << 31;
/// The character before: the text's start, a word character, a line's end; and a match seen.
const AT_START: u8 = 1;
const AFTER_WORD: u8 = 2;
const AFTER_LINE: u8 = 4;
const SEEN: u8 = 8;

impl Dfa {
    fn new(prog: &Prog, restart: bool) -> Option<Dfa> {
        if prog.progress > 0 {
            return None;
        }
        // The intervals: every range of every instruction, and the word characters and line ends.
        let mut cuts: Vec<u32> = vec![0, MAX + 1];
        let mut add = |v: &[(u32, u32)]| {
            for &(a, b) in v {
                cuts.push(a);
                cuts.push(b + 1);
            }
        };
        for inst in &prog.insts {
            match *inst {
                Inst::Char(c) => add(&[(c, c)]),
                Inst::Class(k) => add(&prog.classes[k as usize].ranges),
                _ => {}
            }
        }
        add(&words(prog.word_ext));
        add(&line_ends());
        cuts.sort_unstable();
        cuts.dedup();
        cuts.pop();
        // Intervals that every instruction treats alike are one kind.
        let takers: Vec<usize> =
            (0..prog.insts.len()).filter(|&pc| matches!(prog.insts[pc], Inst::Char(_) | Inst::Class(_))).collect();
        let word = words(prog.word_ext);
        let ends = line_ends();
        let mut sigs = Ids::new();
        let mut kind_of = Vec::with_capacity(cuts.len());
        for &c in &cuts {
            let mut sig = vec![0u32; takers.len().div_ceil(32) + 1];
            for (k, &pc) in takers.iter().enumerate() {
                let yes = match prog.insts[pc] {
                    Inst::Char(x) => x == c,
                    Inst::Class(n) => prog.classes[n as usize].has(c),
                    _ => false,
                };
                if yes {
                    sig[k / 32] |= 1 << (k % 32);
                }
            }
            let last = sig.len() - 1;
            sig[last] = contains(&word, c) as u32 | (contains(&ends, c) as u32) << 1;
            kind_of.push(sigs.get_or_add(&sig).0 as u16);
            if sigs.keys.len() > 1000 {
                return None;
            }
        }
        let kinds_sig = sigs.keys;
        let kinds = kinds_sig.len();
        let words_per = kinds.div_ceil(64);
        let mut takes = vec![0u64; prog.insts.len() * words_per];
        let (mut is_word, mut is_end) = (vec![false; kinds], vec![false; kinds]);
        for (id, sig) in kinds_sig.iter().enumerate() {
            for (k, &pc) in takers.iter().enumerate() {
                if sig[k / 32] >> (k % 32) & 1 == 1 {
                    takes[pc * words_per + id / 64] |= 1 << (id % 64);
                }
            }
            let flags = sig[sig.len() - 1];
            is_word[id] = flags & 1 == 1;
            is_end[id] = flags & 2 == 2;
        }
        let mut ascii = [0u16; 128];
        for c in 0..128u32 {
            ascii[c as usize] = kind_of[cuts.partition_point(|&b| b <= c) - 1];
        }
        Some(Dfa {
            bounds: cuts,
            kind_of,
            ascii,
            kinds,
            takes,
            words: words_per,
            word: is_word,
            line_end: is_end,
            restart,
            ids: Ids::new(),
            table: Vec::new(),
            resets: 0,
            seen: vec![false; prog.insts.len()],
            starts: [u32::MAX; 16],
        })
    }

    #[inline]
    fn kind(&self, c: u32) -> usize {
        if c < 128 {
            return self.ascii[c as usize] as usize;
        }
        self.kind_of[self.bounds.partition_point(|&b| b <= c) - 1] as usize
    }

    fn state(&mut self, key: &[u32]) -> u32 {
        if key.len() < 2 {
            return DEAD;
        }
        let (id, new) = self.ids.get_or_add(key);
        if new {
            self.table.resize(self.ids.keys.len() * (self.kinds + 1), 0);
        }
        id
    }

    /// The state a search begins in, in a context (kept: a tokeniser's step asks for it each time).
    fn start(&mut self, ctx: u8) -> u32 {
        if self.starts[ctx as usize] == u32::MAX {
            self.starts[ctx as usize] = self.state(&[ctx as u32, 0]);
        }
        self.starts[ctx as usize]
    }

    /// What the character before `at` makes the context.
    fn context(prog: &Prog, t: &[u8], at: usize) -> u8 {
        match before(t, at) {
            None => AT_START,
            Some(c) => {
                let mut x = 0;
                if prog.is_word(Some(c)) {
                    x |= AFTER_WORD;
                }
                if is_line_end(c) {
                    x |= AFTER_LINE;
                }
                x
            }
        }
    }

    /// The step from state `s` on a character of kind `k` (`kinds` for the text's end), worked out.
    fn step(&mut self, prog: &Prog, s: u32, k: usize) -> u32 {
        let key = self.ids.keys[s as usize].clone();
        let (ctx, pcs) = (key[0] as u8, &key[1..]);
        let end = k == self.kinds;
        let holds = |l: Look| match l {
            Look::Start => ctx & AT_START != 0,
            Look::End => end,
            Look::LineStart => ctx & (AT_START | AFTER_LINE) != 0,
            Look::LineEnd => end || self.line_end[k],
            Look::Word | Look::NotWord => {
                let w = (ctx & AFTER_WORD != 0) != (!end && self.word[k]);
                w == (l == Look::Word)
            }
        };
        // The closure, in order; at a Match, the threads after it are cut (as the VM does).
        self.seen.fill(false);
        let mut out: Vec<u32> = Vec::new();
        let mut matched = false;
        let mut stack: Vec<u32> = Vec::new();
        'all: for &start in pcs {
            stack.push(start);
            while let Some(mut pc) = stack.pop() {
                loop {
                    if core::mem::replace(&mut self.seen[pc as usize], true) {
                        break;
                    }
                    match prog.insts[pc as usize] {
                        Inst::Save(_) | Inst::Clear(..) => pc += 1,
                        Inst::Look(l) => {
                            if !holds(l) {
                                break;
                            }
                            pc += 1;
                        }
                        Inst::Jmp(a) => pc = a,
                        Inst::Split(a, b) => {
                            stack.push(b);
                            pc = a;
                        }
                        Inst::Char(_) | Inst::Class(_) => {
                            out.push(pc);
                            break;
                        }
                        Inst::Match => {
                            matched = true;
                            break 'all;
                        }
                        Inst::Mark(_) | Inst::Check(_) => unreachable!(),
                    }
                }
            }
        }
        let next = if end {
            DEAD
        } else {
            self.seen.fill(false);
            // (The key: the context, then the threads.)
            let mut pcs: Vec<u32> = Vec::with_capacity(out.len() + 2);
            pcs.push(0);
            for pc in out {
                if self.takes[pc as usize * self.words + k / 64] >> (k % 64) & 1 == 1 && !self.seen[pc as usize + 1] {
                    self.seen[pc as usize + 1] = true;
                    pcs.push(pc + 1);
                }
            }
            let seen = ctx & SEEN != 0 || matched;
            if self.restart && !seen && !self.seen[0] {
                pcs.push(0);
            }
            let mut c = if seen { SEEN } else { 0 };
            if self.word[k] {
                c |= AFTER_WORD;
            }
            if self.line_end[k] {
                c |= AFTER_LINE;
            }
            pcs[0] = c as u32;
            self.state(&pcs)
        };
        let v = if next == DEAD { DEAD } else { next + 1 } | if matched { MATCHED } else { 0 };
        let row = s as usize * (self.kinds + 1) + k;
        self.table[row] = v;
        v
    }

    /// Too many states: they are made again as they are reached. Too often, and the VM is better.
    fn full(&mut self) -> bool {
        self.ids.keys.len() > 4000 || self.table.len() > 1 << 21
    }

    /// The end of the leftmost-first match that begins at `start` (anchored), or with `quick` the
    /// place where any match ends first (a search: is there one). Outer none: this DFA gave up.
    fn run(&mut self, prog: &Prog, t: &[u8], start: usize, quick: bool) -> Option<Option<usize>> {
        let mut at = start;
        let fresh = |d: &mut Dfa, at: usize| d.start(Dfa::context(prog, t, at));
        if self.restart && quick {
            at = match prog.skip(t, at) {
                Some(k) => k,
                None => return Some(None),
            };
        }
        let mut s = fresh(self, at);
        let mut last = None;
        loop {
            let (k, len) = match decode(t, at) {
                Some((c, n)) => (self.kind(c), n),
                None => (self.kinds, 0),
            };
            let row = s as usize * (self.kinds + 1) + k;
            let mut v = self.table[row];
            if v == 0 {
                if self.full() {
                    self.resets += 1;
                    if self.resets > 16 {
                        return None;
                    }
                    let key = self.ids.keys[s as usize].clone();
                    self.ids.clear();
                    self.table.clear();
                    self.starts = [u32::MAX; 16];
                    s = self.state(&key);
                }
                v = self.step(prog, s, k);
            }
            if v & MATCHED != 0 {
                last = Some(at);
                if quick {
                    return Some(last);
                }
            }
            let next = v & !MATCHED;
            if next == DEAD || len == 0 {
                return Some(last);
            }
            s = next - 1;
            at += len;
            // (In a search, where only a fresh start is left, skip to where a match can begin.)
            if self.restart && quick && self.ids.keys[s as usize][1..] == [0] {
                at = match prog.skip(t, at) {
                    Some(k) => k,
                    None => return Some(None),
                };
                s = fresh(self, at);
            }
        }
    }
}

// ---------------------------------------------------------------- the surface

/// A compiled pattern.
pub struct Regex {
    prog: Prog,
    flags: Flags,
    groups: usize,
    names: Vec<(String, usize)>,
    /// For a match's bounds alone, and for every group: made on first use, then kept.
    quick: RefCell<Option<Cache>>,
    full: RefCell<Option<Cache>>,
    /// The lazy DFAs, anchored and searching, made on first use (none if the program has passes
    /// that may be empty, or gives up).
    dfas: RefCell<[Option<Option<Dfa>>; 2]>,
}

/// A match's groups: `groups[0]` is the whole match, `groups[k]` the k-th group (none if it took
/// no part), as byte ranges.
#[derive(Debug, Clone, PartialEq)]
pub struct Captures {
    pub groups: Vec<Option<(usize, usize)>>,
}

impl Captures {
    pub fn start(&self) -> usize {
        self.groups[0].unwrap().0
    }
    pub fn end(&self) -> usize {
        self.groups[0].unwrap().1
    }
}

impl Regex {
    /// The pattern compiled, or why not as a sentence that says where ("at character 4 of the
    /// pattern: …"). `flags` are JavaScript's letters (`Flags`).
    pub fn new(pattern: &str, flags: &str) -> Result<Regex, String> {
        Regex::compile(pattern, flags).map_err(|e| e.message(pattern))
    }

    /// As `new`, with the error's place as numbers (for a caret under it).
    pub fn compile(pattern: &str, flags: &str) -> Result<Regex, PatternError> {
        let mut f = Flags::parse(flags)?;
        // (`\p{…}`, `\P{…}` and `\u{…}` mean what they say only with "u", so they imply it: without
        // it JavaScript would read `\p{L}` as the letters `p{L}` and say nothing.)
        if !f.u && (pattern.contains("\\p{") || pattern.contains("\\P{") || pattern.contains("\\u{")) {
            f.u = true;
        }
        let mut p = Parser::new(pattern, f);
        let tree = p.parse()?;
        let groups = p.caps as usize;
        let names = p.names.iter().map(|(n, k)| (n.clone(), *k as usize)).collect();
        let big = |at: usize| {
            PatternError {
            at,
            end: pattern[at..].chars().next().map_or(at, |c| at + c.len_utf8()),
            in_flags: false, refused: false,
            what: "this pattern is too large to run (a repetition such as `{1000}` over a long part makes it so): repeat fewer times, or repeat with `*` or `+`".into(),
        }
        };
        if let Some(at) = too_large(&tree) {
            return Err(big(at));
        }
        let mut c = Compiler { insts: Vec::new(), classes: Vec::new(), progress: 0 };
        c.push(Inst::Save(0)).map_err(|_| big(0))?;
        c.node(&tree).map_err(|_| big(0))?;
        c.push(Inst::Save(1)).map_err(|_| big(0))?;
        c.push(Inst::Match).map_err(|_| big(0))?;
        let mut prog = Prog {
            insts: c.insts,
            classes: c.classes,
            caps: 2 * groups + 2,
            progress: c.progress as usize,
            anchored: false,
            first: None,
            prefix: Vec::new(),
            word_ext: f.u && f.i,
            base: Vec::new(),
            inside: Vec::new(),
            slots_in: Vec::new(),
            keys: 0,
        };
        prog.states().map_err(|_| big(0))?;
        prog.starts();
        Ok(Regex {
            prog,
            flags: f,
            groups,
            names,
            quick: RefCell::new(None),
            full: RefCell::new(None),
            dfas: RefCell::new([None, None]),
        })
    }

    /// The flags it was compiled with (with "u" when the pattern implied it).
    pub fn flags(&self) -> Flags {
        self.flags
    }

    /// How many capturing groups the pattern has (not counting the whole match).
    pub fn group_count(&self) -> usize {
        self.groups
    }

    /// The named groups: each name and its group's number.
    pub fn group_names(&self) -> &[(String, usize)] {
        &self.names
    }

    /// The number of the group called `name`.
    pub fn group_index(&self, name: &str) -> Option<usize> {
        self.names.iter().find(|e| e.0 == name).map(|e| e.1)
    }

    fn with<T>(&self, full: bool, f: impl FnOnce(&Prog, &mut Cache) -> T) -> T {
        let cell = if full { &self.full } else { &self.quick };
        let stride = if full { self.prog.caps } else { 2 } + self.prog.progress;
        match cell.try_borrow_mut() {
            Ok(mut slot) => {
                let cache = slot.get_or_insert_with(|| Cache::new(&self.prog, stride));
                f(&self.prog, cache)
            }
            // (Called again from inside a call: a cache of its own.)
            Err(_) => f(&self.prog, &mut Cache::new(&self.prog, stride)),
        }
    }

    /// Whether it matches anywhere (with "y", at the start).
    pub fn is_match(&self, text: &str) -> bool {
        self.is_match_at(text, 0)
    }

    /// Whether it matches at or after byte `start` (with "y", at `start`).
    pub fn is_match_at(&self, text: &str, start: usize) -> bool {
        let Some(start) = boundary(text, start) else { return false };
        let y = self.flags.y;
        if y {
            return self.match_at(text, start).is_some();
        }
        if let Some(found) = self.dfa(true, text, start, true) {
            return found.is_some();
        }
        self.with(false, |p, c| p.run(c, text.as_bytes(), start, false, true))
    }

    /// The lazy DFA's answer (see `Dfa::run`), or none if there is no DFA for this program.
    fn dfa(&self, search: bool, text: &str, start: usize, quick: bool) -> Option<Option<usize>> {
        let mut all = self.dfas.try_borrow_mut().ok()?;
        let slot = &mut all[search as usize];
        let dfa = slot.get_or_insert_with(|| Dfa::new(&self.prog, search)).as_mut()?;
        let found = dfa.run(&self.prog, text.as_bytes(), start, quick);
        if found.is_none() {
            // (It gave up: the VM from now on.)
            *slot = Some(None);
        }
        found
    }

    /// The leftmost match at or after byte `start` (with "y", only one that begins there): its
    /// start and end.
    pub fn find_at(&self, text: &str, start: usize) -> Option<(usize, usize)> {
        let start = boundary(text, start)?;
        let y = self.flags.y;
        self.with(
            false,
            |p, c| if p.run(c, text.as_bytes(), start, y, false) { Some((c.best[0], c.best[1])) } else { None },
        )
    }

    /// A match that begins exactly at byte `at`: its end. Allocates nothing after the first call.
    pub fn match_at(&self, text: &str, at: usize) -> Option<usize> {
        if at > text.len() || !text.is_char_boundary(at) {
            return None;
        }
        if let Some(end) = self.dfa(false, text, at, false) {
            return end;
        }
        self.with(false, |p, c| if p.run(c, text.as_bytes(), at, true, false) { Some(c.best[1]) } else { None })
    }

    /// The leftmost match at or after byte `start` (with "y", only one that begins there), with its groups.
    pub fn captures_at(&self, text: &str, start: usize) -> Option<Captures> {
        let start = boundary(text, start)?;
        self.captures(text, start, self.flags.y)
    }

    /// A match that begins exactly at byte `at`, with its groups.
    pub fn captures_exactly_at(&self, text: &str, at: usize) -> Option<Captures> {
        if at > text.len() || !text.is_char_boundary(at) {
            return None;
        }
        self.captures(text, at, true)
    }

    fn captures(&self, text: &str, start: usize, anchored: bool) -> Option<Captures> {
        let mut out = vec![NONE; self.prog.caps];
        if !self.slots(text, start, anchored, &mut out) {
            return None;
        }
        let groups =
            out.chunks(2).map(|s| if s[0] == NONE || s[1] == NONE { None } else { Some((s[0], s[1])) }).collect();
        Some(Captures { groups })
    }

    /// The leftmost match at or after `start` (exactly at it, if `anchored`), its slots written to
    /// `out` (two for the whole match, then two for each group; usize::MAX for a group that took no
    /// part). Allocates nothing after the first call: what the battery calls.
    pub fn slots(&self, text: &str, start: usize, anchored: bool, out: &mut [usize]) -> bool {
        let n = self.prog.caps.min(out.len());
        self.with(true, |p, c| {
            if !p.run(c, text.as_bytes(), start, anchored, false) {
                return false;
            }
            out[..n].copy_from_slice(&c.best[..n]);
            true
        })
    }
}

/// `at`, or the next character's start if it is inside one; none past the end.
fn boundary(text: &str, mut at: usize) -> Option<usize> {
    if at > text.len() {
        return None;
    }
    while !text.is_char_boundary(at) {
        at += 1;
    }
    Some(at)
}

/// Whether a pattern compiles: none, or why not with where.
pub fn check(pattern: &str, flags: &str) -> Option<PatternError> {
    Regex::compile(pattern, flags).err()
}

/// The text as a pattern that matches it exactly (what JavaScript's escaping of a pattern
/// escapes: `. * + ? ^ $ { } ( ) | [ ] \`).
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\^$.*+?()[]{}|".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
