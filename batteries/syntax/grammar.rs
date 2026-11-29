//! A language of one's own: a grammar written as text, and text parsed by it into a whole tree.
//!
//! The grammar is a parsing expression grammar (PEG): rules by name, each a choice (`|`, the
//! first that matches wins) of sequences of parts; a part is a text in quotes, a set of
//! characters `[a-z]`, any character `.`, a regular expression between slashes (`/[0-9]+/`, the
//! `re` engine's, tried at the place it stands), another rule's name, or a group in brackets, with
//! `*` `+` `?` after it, `&` or `!` before it (what must, or must not, come next, taking
//! nothing), and a `label:` before it. A rule that says `token` matches characters with
//! nothing skipped between them and is one leaf of the tree; every other rule skips what the
//! rule `skip` matches (spaces, comments) before each text and each token. A rule whose name
//! begins with `_` leaves no node of its own: what it holds stands in its place. A rule may
//! begin with itself (`expr = expr "+" term | term`): operators are written the plain way.
//!
//! It is `core` and `alloc` alone, so the battery (wasm) and the compiler (which checks a
//! grammar where it is built) are the one code.

extern crate alloc;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::regex::Regex;

/// A pattern written in a grammar (`/[0-9]+/`): its text as written, and the `re` engine's reading.
pub struct Pattern {
    pub said: String,
    re: Regex,
}

impl core::fmt::Debug for Pattern {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.said)
    }
}

#[derive(Clone, Debug)]
pub enum E {
    /// A regular expression, tried at the place it stands.
    Re(Rc<Pattern>),
    Lit(String),
    /// Ranges of characters; `true`: any character but these.
    Class(Vec<(char, char)>, bool),
    Any,
    Rule(usize),
    Seq(Vec<E>),
    Alt(Vec<E>),
    Star(Box<E>),
    Plus(Box<E>),
    Opt(Box<E>),
    And(Box<E>),
    Not(Box<E>),
    Label(String, Box<E>),
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub name: String,
    pub expr: E,
    /// One leaf: characters, with nothing skipped inside.
    pub token: bool,
    /// What it is to be coloured as (`@keyword`), if it says.
    pub colour: String,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct Grammar {
    pub rules: Vec<Rule>,
    skip: Option<usize>,
    /// The grammar's own words (`"let"`, `"print"`): a token is never one of them, so a name
    /// cannot be mistaken for a word of the language.
    words: Vec<String>,
    /// Each rule that may begin with itself.
    left: Vec<bool>,
}

/// What is wrong with a grammar, and where in its text (from 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong {
    pub line: u32,
    pub col: u32,
    pub message: String,
}

// ---- reading a grammar ----

#[derive(Clone, Debug, PartialEq)]
enum T {
    Name(String),
    Lit(String),
    Class(Vec<(char, char)>, bool),
    /// A pattern between slashes, and its flags.
    Re(String, String),
    /// One of `= | ( ) * + ? & ! . : @`
    P(char),
}

struct Tok {
    t: T,
    line: u32,
    col: u32,
    /// The first on its line, and how far in it stands.
    first: Option<u32>,
}

fn escape(c: &[char], i: &mut usize, line: u32, col: u32) -> Result<char, Wrong> {
    let wrong = |m: &str| Wrong { line, col, message: m.to_string() };
    *i += 1;
    let Some(&e) = c.get(*i) else {
        return Err(wrong("a `\\` with nothing after it"));
    };
    *i += 1;
    Ok(match e {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        'u' => {
            // \u{1F600}
            if c.get(*i) != Some(&'{') {
                return Err(wrong("`\\u` is written `\\u{…}`, with the character's number in sixteens"));
            }
            let mut n = 0u32;
            *i += 1;
            while let Some(d) = c.get(*i).and_then(|d| d.to_digit(16)) {
                n = n * 16 + d;
                *i += 1;
            }
            if c.get(*i) != Some(&'}') {
                return Err(wrong("`\\u{` is not closed"));
            }
            *i += 1;
            char::from_u32(n).ok_or_else(|| wrong("no character has that number"))?
        }
        other => other,
    })
}

fn lex(src: &str) -> Result<Vec<Tok>, Wrong> {
    let c: Vec<char> = src.chars().collect();
    let (mut i, mut line, mut col0) = (0usize, 1u32, 0usize);
    let mut out: Vec<Tok> = Vec::new();
    let mut fresh = true;
    while i < c.len() {
        let ch = c[i];
        if ch == '\n' {
            i += 1;
            line += 1;
            col0 = i;
            fresh = true;
            continue;
        }
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '#' || (ch == '/' && c.get(i + 1) == Some(&'/')) {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let col = (i - col0) as u32 + 1;
        let wrong = |m: &str| Wrong { line, col, message: m.to_string() };
        let t = if ch.is_alphabetic() || ch == '_' {
            let s = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            T::Name(c[s..i].iter().collect())
        } else if ch == '"' || ch == '\'' {
            i += 1;
            let mut s = String::new();
            loop {
                match c.get(i) {
                    None | Some('\n') => return Err(wrong("this text is not closed")),
                    Some(&q) if q == ch => {
                        i += 1;
                        break;
                    }
                    Some('\\') => s.push(escape(&c, &mut i, line, col)?),
                    Some(&x) => {
                        s.push(x);
                        i += 1;
                    }
                }
            }
            if s.is_empty() {
                return Err(wrong("an empty text matches nothing: leave it out, or write what is meant"));
            }
            T::Lit(s)
        } else if ch == '[' {
            i += 1;
            let not = c.get(i) == Some(&'^');
            if not {
                i += 1;
            }
            let mut ranges = Vec::new();
            loop {
                let one = |i: &mut usize| -> Result<char, Wrong> {
                    match c.get(*i) {
                        None | Some('\n') => Err(wrong("this set of characters is not closed with `]`")),
                        Some('\\') => escape(&c, i, line, col),
                        Some(&x) => {
                            *i += 1;
                            Ok(x)
                        }
                    }
                };
                if c.get(i) == Some(&']') {
                    i += 1;
                    break;
                }
                let a = one(&mut i)?;
                let b = if c.get(i) == Some(&'-') && c.get(i + 1) != Some(&']') {
                    i += 1;
                    one(&mut i)?
                } else {
                    a
                };
                if b < a {
                    return Err(wrong(&format!("`{a}-{b}` runs backwards: write `{b}-{a}`")));
                }
                ranges.push((a, b));
            }
            if ranges.is_empty() && !not {
                return Err(wrong("an empty set `[]` matches nothing"));
            }
            T::Class(ranges, not)
        } else if ch == '/' {
            // A pattern runs to the next `/` that is not after a `\` nor inside a `[…]`.
            i += 1;
            let s = i;
            let mut set = false;
            loop {
                match c.get(i) {
                    None | Some('\n') => {
                        return Err(wrong("this pattern is not closed with `/` (a `/` inside one is written `\\/`)"))
                    }
                    Some('\\') => i += 1,
                    Some('[') => set = true,
                    Some(']') => set = false,
                    Some('/') if !set => break,
                    _ => {}
                }
                i += 1;
            }
            let body: String = c[s..i.min(c.len())].iter().collect();
            i += 1;
            let f = i;
            while i < c.len() && c[i].is_alphabetic() {
                i += 1;
            }
            T::Re(body, c[f..i].iter().collect())
        } else if "=|()*+?&!.:@".contains(ch) {
            i += 1;
            T::P(ch)
        } else {
            return Err(wrong(&format!("`{ch}` means nothing in a grammar (a text goes in quotes)")));
        };
        out.push(Tok { t, line, col, first: fresh.then_some(col - 1) });
        fresh = false;
    }
    Ok(out)
}

struct Reader<'a> {
    t: &'a [Tok],
    i: usize,
    /// Rule names in the order declared.
    names: Vec<String>,
    /// Where the rule that is being read ends.
    end: usize,
}

impl Reader<'_> {
    fn wrong<R>(&self, message: &str) -> Result<R, Wrong> {
        let at = self.t.get(self.i.min(self.t.len().saturating_sub(1)));
        Err(Wrong {
            line: at.map(|t| t.line).unwrap_or(1),
            col: at.map(|t| t.col).unwrap_or(1),
            message: message.to_string(),
        })
    }
    fn peek(&self) -> Option<&T> {
        if self.i < self.end {
            Some(&self.t[self.i].t)
        } else {
            None
        }
    }
    fn alt(&mut self) -> Result<E, Wrong> {
        let mut all = vec![self.seq()?];
        while self.peek() == Some(&T::P('|')) {
            self.i += 1;
            all.push(self.seq()?);
        }
        Ok(if all.len() == 1 { all.pop().unwrap() } else { E::Alt(all) })
    }
    fn seq(&mut self) -> Result<E, Wrong> {
        let mut all = Vec::new();
        while !matches!(self.peek(), None | Some(T::P('|' | ')'))) {
            all.push(self.part()?);
        }
        match all.len() {
            0 => self.wrong(
                "something is wanted here: a text in quotes, a set `[a-z]`, a pattern `/…/`, a rule's name, or a group in brackets",
            ),
            1 => Ok(all.pop().unwrap()),
            _ => Ok(E::Seq(all)),
        }
    }
    fn part(&mut self) -> Result<E, Wrong> {
        // `label:` before a part.
        if let (Some(T::Name(n)), Some(T::P(':'))) =
            (self.peek().cloned(), self.t.get(self.i + 1).filter(|_| self.i + 1 < self.end).map(|t| &t.t))
        {
            self.i += 2;
            return Ok(E::Label(n, Box::new(self.part()?)));
        }
        if let Some(T::P(p @ ('&' | '!'))) = self.peek().cloned() {
            self.i += 1;
            let inner = Box::new(self.part()?);
            return Ok(if p == '&' { E::And(inner) } else { E::Not(inner) });
        }
        let mut e = match self.peek().cloned() {
            Some(T::Lit(s)) => {
                self.i += 1;
                E::Lit(s)
            }
            Some(T::Class(r, n)) => {
                self.i += 1;
                E::Class(r, n)
            }
            Some(T::P('.')) => {
                self.i += 1;
                E::Any
            }
            Some(T::Re(body, flags)) => {
                let at = &self.t[self.i];
                let (line, col) = (at.line, at.col);
                let wrong = |by: u32, message: String| Wrong { line, col: col + by, message };
                // Past the first `/`, and each character of the pattern is one column.
                let within = |n: usize| 1 + body.get(..n).map_or(n, |s| s.chars().count()) as u32;
                if let Some(f) = flags.chars().find(|f| !"imsu".contains(*f)) {
                    let why = if f == 'g' || f == 'y' {
                        format!("the flag `{f}` means nothing in a grammar: a pattern is tried where it stands, once")
                    } else {
                        format!("`{f}` is not a flag of a pattern in a grammar: they are i (any case), m (`^` and `$` at each line), s (`.` takes a line end) and u (whole Unicode); a rule's name after a pattern is set off with a space")
                    };
                    return Err(wrong(within(body.len()) + 1, why));
                }
                let re = Regex::compile(&body, &flags).map_err(|e| {
                    let by = if e.in_flags { within(body.len()) + 1 + e.at as u32 } else { within(e.at) };
                    wrong(by, format!("in the pattern: {}", e.what))
                })?;
                self.i += 1;
                E::Re(Rc::new(Pattern { said: format!("/{body}/{flags}"), re }))
            }
            Some(T::P('(')) => {
                self.i += 1;
                let inner = self.alt()?;
                if self.peek() != Some(&T::P(')')) {
                    return self.wrong("a `(` is not closed with `)`");
                }
                self.i += 1;
                inner
            }
            Some(T::Name(n)) => match self.names.iter().position(|x| *x == n) {
                Some(r) => {
                    self.i += 1;
                    E::Rule(r)
                }
                None => {
                    let near = self.names.iter().find(|x| {
                        x.to_lowercase() == n.to_lowercase()
                            || (x.len() > 2 && (x.starts_with(&n) || n.starts_with(x.as_str())))
                    });
                    let hint = near.map(|x| format!(" (did you mean `{x}`?)")).unwrap_or_default();
                    return self.wrong(&format!("there is no rule `{n}`{hint}: a text is written in quotes, and a rule is declared `{n} = …` on a line of its own"));
                }
            },
            _ => {
                return self.wrong(
                    "something is wanted here: a text in quotes, a set `[a-z]`, a pattern `/…/`, a rule's name, or a group in brackets",
                )
            }
        };
        while let Some(T::P(p @ ('*' | '+' | '?'))) = self.peek().cloned() {
            self.i += 1;
            e = match p {
                '*' => E::Star(Box::new(e)),
                '+' => E::Plus(Box::new(e)),
                _ => E::Opt(Box::new(e)),
            };
        }
        Ok(e)
    }
}

/// Whether `e` can match taking nothing.
fn empty(e: &E, rules: &[Rule], seen: &mut Vec<usize>) -> bool {
    match e {
        E::Lit(_) | E::Class(..) | E::Any => false,
        E::Re(p) => p.re.match_at("", 0).is_some(),
        E::Rule(r) => {
            if seen.contains(r) {
                return false;
            }
            seen.push(*r);
            let y = empty(&rules[*r].expr, rules, seen);
            seen.pop();
            y
        }
        E::Seq(xs) => xs.iter().all(|x| empty(x, rules, seen)),
        E::Alt(xs) => xs.iter().any(|x| empty(x, rules, seen)),
        E::Star(_) | E::Opt(_) | E::And(_) | E::Not(_) => true,
        E::Plus(x) | E::Label(_, x) => empty(x, rules, seen),
    }
}

/// The rules `e` may begin with (before anything is taken).
fn firsts(e: &E, rules: &[Rule], out: &mut Vec<usize>) {
    match e {
        E::Rule(r) => {
            if !out.contains(r) {
                out.push(*r);
                firsts(&rules[*r].expr, rules, out);
            }
        }
        E::Seq(xs) => {
            for x in xs {
                firsts(x, rules, out);
                if !empty(x, rules, &mut Vec::new()) {
                    break;
                }
            }
        }
        E::Alt(xs) => xs.iter().for_each(|x| firsts(x, rules, out)),
        E::Star(x) | E::Plus(x) | E::Opt(x) | E::Label(_, x) => firsts(x, rules, out),
        E::Lit(_) | E::Class(..) | E::Any | E::Re(_) | E::And(_) | E::Not(_) => {}
    }
}

/// Reads a grammar. The first rule is the one a text is parsed as.
pub fn compile(src: &str) -> Result<Grammar, Wrong> {
    let toks = lex(src)?;
    // A rule begins at a line whose words are `[token] name [@colour] =`.
    let mut heads: Vec<(usize, usize, bool, String, String)> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if toks[i].first.is_some() {
            let mut j = i;
            let token = matches!(&toks[j].t, T::Name(n) if n == "token")
                && matches!(toks.get(j + 1).map(|t| &t.t), Some(T::Name(_)));
            if token {
                j += 1;
            }
            if let Some(T::Name(name)) = toks.get(j).map(|t| &t.t) {
                let mut k = j + 1;
                let mut colour = String::new();
                if let (Some(T::P('@')), Some(T::Name(c))) = (toks.get(k).map(|t| &t.t), toks.get(k + 1).map(|t| &t.t))
                {
                    colour = c.clone();
                    k += 2;
                }
                if toks.get(k).map(|t| &t.t) == Some(&T::P('=')) {
                    heads.push((i, k + 1, token, name.clone(), colour));
                }
            }
        }
        i += 1;
    }
    let Some(first) = heads.first() else {
        return Err(Wrong {
            line: 1,
            col: 1,
            message: "a grammar is rules, each `name = …` on a line of its own: this has none".to_string(),
        });
    };
    if first.0 != 0 {
        return Err(Wrong {
            line: toks[0].line,
            col: toks[0].col,
            message: "a grammar begins with a rule: `name = …`".to_string(),
        });
    }
    let names: Vec<String> = heads.iter().map(|h| h.3.clone()).collect();
    for (n, h) in heads.iter().enumerate() {
        if names[..n].contains(&h.3) {
            let at = &toks[h.0];
            return Err(Wrong {
                line: at.line,
                col: at.col,
                message: format!("`{}` is declared twice: join the two with `|`", h.3),
            });
        }
    }
    let mut rules = Vec::new();
    for (n, h) in heads.iter().enumerate() {
        let end = heads.get(n + 1).map(|x| x.0).unwrap_or(toks.len());
        let mut r = Reader { t: &toks, i: h.1, names: names.clone(), end };
        let expr = r.alt()?;
        if r.i < end {
            return r.wrong("this does not belong here (a `)` with no `(`?)");
        }
        rules.push(Rule { name: h.3.clone(), expr, token: h.2, colour: h.4.clone(), line: toks[h.0].line });
    }
    // A rule that begins with itself is fine; one that begins with another that begins with it
    // is not (the order of the two cannot be told).
    let mut left = vec![false; rules.len()];
    for r in 0..rules.len() {
        let mut f = Vec::new();
        firsts(&rules[r].expr, &rules, &mut f);
        if f.contains(&r) {
            left[r] = true;
            let mut direct = Vec::new();
            direct_firsts(&rules[r].expr, &rules, &mut direct);
            if !direct.contains(&r) {
                let through = f.iter().find(|x| **x != r).map(|x| rules[*x].name.clone()).unwrap_or_default();
                return Err(Wrong { line: rules[r].line, col: 1, message: format!("`{}` begins with `{through}`, which begins with `{}` again: write the repeat in one rule (`{} = {} … | …`)", rules[r].name, rules[r].name, rules[r].name, rules[r].name) });
            }
        }
        if rules[r].token && left[r] {
            return Err(Wrong {
                line: rules[r].line,
                col: 1,
                message: format!(
                    "the token `{}` begins with itself: a token is characters; repeat with `*` or `+`",
                    rules[r].name
                ),
            });
        }
    }
    let skip = names.iter().position(|n| n == "skip");
    if let Some(s) = skip {
        if empty(&rules[s].expr, &rules, &mut Vec::new()) {
            return Err(Wrong { line: rules[s].line, col: 1, message: "`skip` can match nothing at all, so it would never end: make it take at least one character (`[ \\t\\n]+`)".to_string() });
        }
    }
    let mut words = Vec::new();
    fn said(e: &E, out: &mut Vec<String>) {
        match e {
            E::Lit(s) if s.chars().all(word) && !out.contains(s) => out.push(s.clone()),
            E::Seq(xs) | E::Alt(xs) => xs.iter().for_each(|x| said(x, out)),
            E::Star(x) | E::Plus(x) | E::Opt(x) | E::And(x) | E::Not(x) | E::Label(_, x) => said(x, out),
            _ => {}
        }
    }
    for r in rules.iter().filter(|r| !r.token && Some(r.name.as_str()) != Some("skip")) {
        said(&r.expr, &mut words);
    }
    Ok(Grammar { rules, skip, words, left })
}

/// The rules `e` begins with by name, not looking inside them.
fn direct_firsts(e: &E, rules: &[Rule], out: &mut Vec<usize>) {
    match e {
        E::Rule(r) => out.push(*r),
        E::Seq(xs) => {
            for x in xs {
                direct_firsts(x, rules, out);
                if !empty(x, rules, &mut Vec::new()) {
                    break;
                }
            }
        }
        E::Alt(xs) => xs.iter().for_each(|x| direct_firsts(x, rules, out)),
        E::Star(x) | E::Plus(x) | E::Opt(x) | E::Label(_, x) => direct_firsts(x, rules, out),
        _ => {}
    }
}

// ---- parsing a text ----

/// A node of the tree: a rule's (its number), or a text of the grammar's found in the text
/// (`lit`). `from` and `to` are bytes of the text.
#[derive(Clone, Debug)]
pub struct N {
    pub rule: usize,
    pub lit: bool,
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub kids: Vec<N>,
}

struct P<'a> {
    g: &'a Grammar,
    t: &'a str,
    /// What each rule gave at each place it was tried: where it ended and its nodes, or that it failed.
    memo: BTreeMap<(usize, usize), Option<(usize, Vec<N>)>>,
    /// The furthest place something was wanted and not found, and what was wanted there.
    far: usize,
    wanted: Vec<String>,
    /// Inside a `!` or `&`, what is not found is not a mistake.
    quiet: u32,
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl P<'_> {
    fn miss(&mut self, at: usize, what: &dyn Fn() -> String) {
        if self.quiet > 0 || at < self.far {
            return;
        }
        if at > self.far {
            self.far = at;
            self.wanted.clear();
        }
        let w = what();
        if !self.wanted.contains(&w) && self.wanted.len() < 12 {
            self.wanted.push(w);
        }
    }

    fn skip(&mut self, mut at: usize) -> usize {
        let Some(s) = self.g.skip else { return at };
        let e = &self.g.rules[s].expr;
        self.quiet += 1;
        while let Some(end) = self.m(e, at, &mut Vec::new(), true) {
            if end == at {
                break;
            }
            at = end;
        }
        self.quiet -= 1;
        at
    }

    /// `e` at `at`: where it ends. Its nodes are added to `out` (none inside a token).
    fn m(&mut self, e: &E, at: usize, out: &mut Vec<N>, token: bool) -> Option<usize> {
        match e {
            E::Lit(s) => {
                let at = if token { at } else { self.skip(at) };
                let rest = &self.t[at..];
                // (A word is not the start of a longer word: `in` is not found in `index`.)
                let whole = !s.chars().last().is_some_and(word)
                    || !rest[s.len().min(rest.len())..].chars().next().is_some_and(word);
                if rest.starts_with(s.as_str()) && (token || whole) {
                    if !token {
                        out.push(N {
                            rule: usize::MAX,
                            lit: true,
                            from: at,
                            to: at + s.len(),
                            label: String::new(),
                            kids: Vec::new(),
                        });
                    }
                    return Some(at + s.len());
                }
                if !token {
                    self.miss(at, &|| format!("`{s}`"));
                }
                None
            }
            E::Class(ranges, not) => {
                let at = if token { at } else { self.skip(at) };
                match self.t[at..].chars().next() {
                    Some(c) if ranges.iter().any(|(a, b)| *a <= c && c <= *b) != *not => Some(at + c.len_utf8()),
                    _ => {
                        if !token {
                            self.miss(at, &|| "a character of a set".to_string());
                        }
                        None
                    }
                }
            }
            E::Any => {
                let at = if token { at } else { self.skip(at) };
                match self.t[at..].chars().next() {
                    Some(c) => Some(at + c.len_utf8()),
                    None => {
                        if !token {
                            self.miss(at, &|| "a character".to_string());
                        }
                        None
                    }
                }
            }
            // (It leaves no node of its own: the rule it is in says what was found.)
            E::Re(p) => {
                let at = if token { at } else { self.skip(at) };
                let end = p.re.match_at(self.t, at);
                if end.is_none() && !token {
                    self.miss(at, &|| format!("text like `{}`", p.said));
                }
                end
            }
            E::Rule(r) => self.rule(*r, at, out, token),
            E::Seq(xs) => {
                let (had, mut p) = (out.len(), at);
                for x in xs {
                    match self.m(x, p, out, token) {
                        Some(end) => p = end,
                        None => {
                            out.truncate(had);
                            return None;
                        }
                    }
                }
                Some(p)
            }
            E::Alt(xs) => {
                let had = out.len();
                for x in xs {
                    if let Some(end) = self.m(x, at, out, token) {
                        return Some(end);
                    }
                    out.truncate(had);
                }
                None
            }
            E::Star(x) | E::Plus(x) => {
                let had = out.len();
                let mut p = at;
                let mut times = 0;
                loop {
                    let before = out.len();
                    match self.m(x, p, out, token) {
                        // (One that took nothing would be found again for ever.)
                        Some(end) if end > p => p = end,
                        Some(_) => {
                            times += 1;
                            break;
                        }
                        None => {
                            out.truncate(before);
                            break;
                        }
                    }
                    times += 1;
                }
                if matches!(e, E::Plus(_)) && times == 0 {
                    out.truncate(had);
                    return None;
                }
                Some(p)
            }
            E::Opt(x) => {
                let had = out.len();
                Some(self.m(x, at, out, token).unwrap_or_else(|| {
                    out.truncate(had);
                    at
                }))
            }
            E::And(x) | E::Not(x) => {
                self.quiet += 1;
                let found = self.m(x, at, &mut Vec::new(), token).is_some();
                self.quiet -= 1;
                (found == matches!(e, E::And(_))).then_some(at)
            }
            E::Label(name, x) => {
                let had = out.len();
                let end = self.m(x, at, out, token)?;
                for n in &mut out[had..] {
                    if n.label.is_empty() {
                        n.label = name.clone();
                    }
                }
                Some(end)
            }
        }
    }

    fn rule(&mut self, r: usize, at: usize, out: &mut Vec<N>, token: bool) -> Option<usize> {
        let g = self.g;
        let rule = &g.rules[r];
        // (A token inside a token is its characters; outside, what is skipped goes first.)
        let at = if rule.token && !token { self.skip(at) } else { at };
        let inner = token || rule.token;
        if let Some(known) = self.memo.get(&(r, at)) {
            let (end, nodes) = known.clone()?;
            if !token {
                out.extend(nodes);
            }
            return Some(end);
        }
        let run = |p: &mut Self| -> Option<(usize, Vec<N>)> {
            let mut kids = Vec::new();
            let end = p.m(&rule.expr, at, &mut kids, inner)?;
            // (A token that is one of the grammar's own words is that word, not the token.)
            if rule.token && !token && p.g.words.iter().any(|w| *w == p.t[at..end]) {
                return None;
            }
            // A rule whose name begins with `_` leaves what it holds in its place.
            let nodes = if rule.name.starts_with('_') {
                kids
            } else {
                // (A node begins at its first part, past what was skipped before that; a pattern
                // leaves no node, so it is where the skipping ends, not the first node's place.)
                let from = if inner {
                    at
                } else {
                    let past = p.skip(at);
                    if end > past {
                        past
                    } else {
                        kids.first().map(|k| k.from).unwrap_or(end)
                    }
                };
                vec![N { rule: r, lit: false, from, to: end, label: String::new(), kids }]
            };
            Some((end, nodes))
        };
        let got = if g.left[r] {
            // A rule that begins with itself: first as if that failed, then again and again with
            // what was found last time in its place, for as long as it reaches further.
            self.memo.insert((r, at), None);
            let mut best: Option<(usize, Vec<N>)> = None;
            loop {
                let next = run(self);
                match (&best, next) {
                    (None, Some(n)) => best = Some(n),
                    (Some(b), Some(n)) if n.0 > b.0 => best = Some(n),
                    _ => break,
                }
                self.memo.insert((r, at), best.clone());
            }
            best
        } else {
            run(self)
        };
        if got.is_none() && (rule.token || !rule.colour.is_empty()) {
            let name = rule.name.clone();
            self.miss(at, &|| name.clone());
        }
        self.memo.insert((r, at), got.clone());
        let (end, nodes) = got?;
        if !token {
            out.extend(nodes);
        }
        Some(end)
    }
}

/// What could not be read: the byte it is at, and what was wanted there.
#[derive(Clone, Debug)]
pub struct Miss {
    pub at: usize,
    pub wanted: Vec<String>,
}

/// Parses `text` as the grammar's first rule. The nodes found; and, if the text is not all of
/// it, where it stopped and what was wanted there. With `recover`, a text that goes wrong is
/// read on from the next line: what is right is in the tree, and each wrong stretch is said.
pub fn parse(g: &Grammar, text: &str, recover: bool) -> (Vec<N>, Vec<Miss>) {
    let mut p = P { g, t: text, memo: BTreeMap::new(), far: 0, wanted: Vec::new(), quiet: 0 };
    let mut nodes = Vec::new();
    let mut misses = Vec::new();
    let mut at = 0;
    loop {
        let mut found = Vec::new();
        let end = p.m(&E::Rule(0), at, &mut found, false).map(|e| p.skip(e));
        if let Some(end) = end {
            if end == text.len() {
                nodes.extend(found);
                break;
            }
            // (It read something and then stopped: what it wanted next is what is wrong.)
            if p.far < end {
                p.far = end;
                p.wanted = vec!["the end of the text".to_string()];
            }
        }
        misses.push(Miss { at: p.far.min(text.len()), wanted: core::mem::take(&mut p.wanted) });
        if !recover {
            break;
        }
        if let Some(end) = end.filter(|e| *e > at) {
            nodes.extend(found);
            at = end;
        }
        // On from the line after the one that went wrong.
        let from = p.far.max(at);
        match text[from.min(text.len())..].find('\n') {
            Some(n) => at = from + n + 1,
            None => break,
        }
        if at >= text.len() {
            break;
        }
        p.far = at;
        p.memo.clear();
    }
    (nodes, misses)
}

fn quoted(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A grammar's rules as JSON: `[{name, token, colour}]`.
pub fn rules_json(g: &Grammar) -> String {
    let mut o = String::from("[");
    for (i, r) in g.rules.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str("{\"name\":");
        quoted(&r.name, &mut o);
        o.push_str(&format!(",\"token\":{},\"colour\":", r.token));
        quoted(&r.colour, &mut o);
        o.push('}');
    }
    o.push(']');
    o
}

/// The tree as JSON, places counted as a page counts its text (UTF-16 units):
/// `{kind, from, to, text?, label?, colour?, children}`; a leaf says its text.
pub fn tree_json(g: &Grammar, text: &str, nodes: &[N], misses: &[Miss]) -> String {
    // Where each byte is, in units.
    let mut units: Vec<u32> = Vec::with_capacity(text.len() + 1);
    let mut seen = 0u32;
    for c in text.chars() {
        for _ in 0..c.len_utf8() {
            units.push(seen);
        }
        seen += c.len_utf16() as u32;
    }
    units.push(seen);
    fn one(g: &Grammar, text: &str, units: &[u32], n: &N, o: &mut String) {
        o.push_str("{\"kind\":");
        let slice = &text[n.from..n.to];
        if n.lit {
            quoted(slice, o);
        } else {
            quoted(&g.rules[n.rule].name, o);
        }
        o.push_str(&format!(",\"from\":{},\"to\":{}", units[n.from], units[n.to]));
        if !n.label.is_empty() {
            o.push_str(",\"label\":");
            quoted(&n.label, o);
        }
        if !n.lit && !g.rules[n.rule].colour.is_empty() {
            o.push_str(",\"colour\":");
            quoted(&g.rules[n.rule].colour, o);
        }
        if n.kids.is_empty() {
            o.push_str(",\"text\":");
            quoted(slice, o);
        }
        o.push_str(",\"children\":[");
        for (i, k) in n.kids.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            one(g, text, units, k, o);
        }
        o.push_str("]}");
    }
    let mut o = format!("{{\"kind\":\"root\",\"from\":0,\"to\":{seen},\"children\":[");
    for (i, n) in nodes.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        one(g, text, &units, n, &mut o);
    }
    o.push_str("],\"errors\":[");
    for (i, m) in misses.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        let before = &text[..m.at];
        let line = before.matches('\n').count() + 1;
        let col = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        let found = match text[m.at..].chars().next() {
            Some('\n') => "the end of the line".to_string(),
            Some(_) => {
                let w: String = text[m.at..].chars().take_while(|c| !c.is_whitespace()).take(24).collect();
                format!("`{w}`")
            }
            None => "the end of the text".to_string(),
        };
        let wanted = match m.wanted.len() {
            0 => "something else".to_string(),
            1 => m.wanted[0].clone(),
            n => format!("{} or {}", m.wanted[..n - 1].join(", "), m.wanted[n - 1]),
        };
        o.push_str(&format!("{{\"at\":{},\"line\":{line},\"col\":{col},\"message\":", units[m.at]));
        quoted(&format!("line {line}, column {col}: {wanted} was wanted here, and there is {found}"), &mut o);
        o.push_str(",\"wanted\":[");
        for (j, w) in m.wanted.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            quoted(w, &mut o);
        }
        o.push_str("]}");
    }
    o.push_str("]}");
    o
}
