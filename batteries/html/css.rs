//! CSS read into tokens (CSS Syntax Level 3, https://www.w3.org/TR/css-syntax-3/), held to an
//! allow-list, and written out again from the tokens: what is written is what was checked,
//! whatever the text it came from looked like (escapes, comments, odd spacing).

use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Ident(String),
    Func(String),
    At(String),
    Hash(String),
    Str(String),
    Url(String),
    Bad,
    Delim(char),
    Num(String),
    Pct(String),
    Dim(String, String),
    Ws,
    Colon,
    Semi,
    Comma,
    LBr,
    RBr,
    LPar,
    RPar,
    LBrace,
    RBrace,
}

fn name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c as u32 >= 0x80
}
fn name_char(c: char) -> bool {
    name_start(c) || c.is_ascii_digit() || c == '-'
}
fn nl(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\x0C')
}
fn white(c: char) -> bool {
    nl(c) || c == ' ' || c == '\t'
}

struct Lexer {
    s: Vec<char>,
    i: usize,
}

impl Lexer {
    fn at(&self, k: usize) -> Option<char> {
        self.s.get(self.i + k).copied()
    }
    fn valid_escape(&self, k: usize) -> bool {
        self.at(k) == Some('\\') && self.at(k + 1).is_some_and(|c| !nl(c))
    }
    fn starts_ident(&self, k: usize) -> bool {
        match self.at(k) {
            Some('-') => self.at(k + 1).is_some_and(|c| name_start(c) || c == '-') || self.valid_escape(k + 1),
            Some(c) if name_start(c) => true,
            Some('\\') => self.valid_escape(k),
            _ => false,
        }
    }
    fn starts_number(&self) -> bool {
        match self.at(0) {
            Some('+' | '-') => {
                self.at(1).is_some_and(|c| c.is_ascii_digit())
                    || (self.at(1) == Some('.') && self.at(2).is_some_and(|c| c.is_ascii_digit()))
            }
            Some('.') => self.at(1).is_some_and(|c| c.is_ascii_digit()),
            Some(c) => c.is_ascii_digit(),
            None => false,
        }
    }
    /// After a `\` that is a valid escape: the character it stands for.
    fn escape(&mut self) -> char {
        self.i += 1;
        let Some(c) = self.at(0) else { return '\u{FFFD}' };
        if c.is_ascii_hexdigit() {
            let mut n = 0u32;
            let mut k = 0;
            while k < 6 && self.at(0).is_some_and(|c| c.is_ascii_hexdigit()) {
                n = n * 16 + self.at(0).unwrap().to_digit(16).unwrap();
                self.i += 1;
                k += 1;
            }
            if self.at(0).is_some_and(white) {
                self.i += 1;
            }
            if n == 0 || (0xD800..=0xDFFF).contains(&n) || n > 0x10FFFF {
                return '\u{FFFD}';
            }
            return char::from_u32(n).unwrap_or('\u{FFFD}');
        }
        self.i += 1;
        c
    }
    fn name(&mut self) -> String {
        let mut out = String::new();
        loop {
            match self.at(0) {
                Some(c) if name_char(c) => {
                    out.push(c);
                    self.i += 1;
                }
                Some('\\') if self.valid_escape(0) => out.push(self.escape()),
                _ => return out,
            }
        }
    }
    fn number(&mut self) -> String {
        let mut out = String::new();
        if matches!(self.at(0), Some('+' | '-')) {
            out.push(self.at(0).unwrap());
            self.i += 1;
        }
        while self.at(0).is_some_and(|c| c.is_ascii_digit()) {
            out.push(self.at(0).unwrap());
            self.i += 1;
        }
        if self.at(0) == Some('.') && self.at(1).is_some_and(|c| c.is_ascii_digit()) {
            out.push('.');
            self.i += 1;
            while self.at(0).is_some_and(|c| c.is_ascii_digit()) {
                out.push(self.at(0).unwrap());
                self.i += 1;
            }
        }
        if matches!(self.at(0), Some('e' | 'E'))
            && (self.at(1).is_some_and(|c| c.is_ascii_digit())
                || (matches!(self.at(1), Some('+' | '-')) && self.at(2).is_some_and(|c| c.is_ascii_digit())))
        {
            out.push('e');
            self.i += 1;
            if matches!(self.at(0), Some('+' | '-')) {
                out.push(self.at(0).unwrap());
                self.i += 1;
            }
            while self.at(0).is_some_and(|c| c.is_ascii_digit()) {
                out.push(self.at(0).unwrap());
                self.i += 1;
            }
        }
        out
    }
    fn string(&mut self, q: char) -> T {
        self.i += 1;
        let mut out = String::new();
        loop {
            match self.at(0) {
                None => return T::Str(out),
                Some(c) if c == q => {
                    self.i += 1;
                    return T::Str(out);
                }
                Some(c) if nl(c) => return T::Bad,
                Some('\\') => match self.at(1) {
                    None => self.i += 1,
                    Some(c) if nl(c) => self.i += 2,
                    _ => out.push(self.escape()),
                },
                Some(c) => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }
    /// After `url(` with no quote: the address up to `)`.
    fn url(&mut self) -> T {
        while self.at(0).is_some_and(white) {
            self.i += 1;
        }
        let mut out = String::new();
        loop {
            match self.at(0) {
                None => return T::Url(out),
                Some(')') => {
                    self.i += 1;
                    return T::Url(out);
                }
                Some(c) if white(c) => {
                    while self.at(0).is_some_and(white) {
                        self.i += 1;
                    }
                    if self.at(0) == Some(')') {
                        self.i += 1;
                        return T::Url(out);
                    }
                    self.bad_url();
                    return T::Bad;
                }
                Some('"' | '\'' | '(') => {
                    self.bad_url();
                    return T::Bad;
                }
                Some(c) if (c as u32) < 0x20 || c == '\x7F' => {
                    self.bad_url();
                    return T::Bad;
                }
                Some('\\') => {
                    if self.valid_escape(0) {
                        out.push(self.escape());
                    } else {
                        self.bad_url();
                        return T::Bad;
                    }
                }
                Some(c) => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }
    fn bad_url(&mut self) {
        while let Some(c) = self.at(0) {
            self.i += 1;
            if c == ')' {
                return;
            }
            if c == '\\' && self.at(0).is_some() {
                self.i += 1;
            }
        }
    }

    fn next(&mut self) -> Option<T> {
        // Comments are nothing.
        while self.at(0) == Some('/') && self.at(1) == Some('*') {
            self.i += 2;
            while self.at(0).is_some() && !(self.at(0) == Some('*') && self.at(1) == Some('/')) {
                self.i += 1;
            }
            self.i = (self.i + 2).min(self.s.len());
        }
        let c = self.at(0)?;
        if white(c) {
            while self.at(0).is_some_and(white) {
                self.i += 1;
            }
            return Some(T::Ws);
        }
        if c == '"' || c == '\'' {
            return Some(self.string(c));
        }
        if self.starts_number() {
            let n = self.number();
            if self.starts_ident(0) {
                let u = self.name();
                return Some(T::Dim(n, u));
            }
            if self.at(0) == Some('%') {
                self.i += 1;
                return Some(T::Pct(n));
            }
            return Some(T::Num(n));
        }
        if self.starts_ident(0) {
            let n = self.name();
            if self.at(0) == Some('(') {
                self.i += 1;
                if n.eq_ignore_ascii_case("url") {
                    let mut k = 0;
                    while self.at(k).is_some_and(white) {
                        k += 1;
                    }
                    if matches!(self.at(k), Some('"' | '\'')) {
                        return Some(T::Func(n));
                    }
                    return Some(self.url());
                }
                return Some(T::Func(n));
            }
            return Some(T::Ident(n));
        }
        self.i += 1;
        Some(match c {
            '#' => {
                if self.at(0).is_some_and(name_char) || self.valid_escape(0) {
                    T::Hash(self.name())
                } else {
                    T::Delim('#')
                }
            }
            '@' => {
                if self.starts_ident(0) {
                    T::At(self.name())
                } else {
                    T::Delim('@')
                }
            }
            '(' => T::LPar,
            ')' => T::RPar,
            '[' => T::LBr,
            ']' => T::RBr,
            '{' => T::LBrace,
            '}' => T::RBrace,
            ':' => T::Colon,
            ';' => T::Semi,
            ',' => T::Comma,
            '<' if self.at(0) == Some('!') && self.at(1) == Some('-') && self.at(2) == Some('-') => {
                self.i += 3;
                T::Ws
            }
            '-' if self.at(0) == Some('-') && self.at(1) == Some('>') => {
                self.i += 2;
                T::Ws
            }
            c => T::Delim(c),
        })
    }
}

pub fn tokens(text: &str) -> Vec<T> {
    let mut l = Lexer { s: text.chars().collect(), i: 0 };
    let mut out = Vec::new();
    while let Some(t) = l.next() {
        out.push(t);
    }
    out
}

/// A rule of a sheet, as read: a prelude and a block (None for an at-rule ended by `;`).
pub struct Rule {
    pub at: Option<String>,
    pub prelude: Vec<T>,
    pub block: Option<Vec<T>>,
}

/// Where the block that opens at `i` (just after its `{`, `(` or `[`) ends: the index of its close.
fn close_of(ts: &[T], mut i: usize, open: &T) -> usize {
    let close = match open {
        T::LBrace => T::RBrace,
        T::LBr => T::RBr,
        _ => T::RPar,
    };
    let mut stack: Vec<T> = alloc::vec![close];
    while i < ts.len() {
        match &ts[i] {
            T::LBrace => stack.push(T::RBrace),
            T::LBr => stack.push(T::RBr),
            T::LPar | T::Func(_) => stack.push(T::RPar),
            t if Some(t) == stack.last() => {
                stack.pop();
                if stack.is_empty() {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    ts.len()
}

/// A sheet's (or an at-rule block's) list of rules.
pub fn rules(ts: &[T]) -> Vec<Rule> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < ts.len() {
        match &ts[i] {
            T::Ws | T::Semi => i += 1,
            T::At(name) => {
                let name = name.to_ascii_lowercase();
                let mut j = i + 1;
                let mut prelude = Vec::new();
                let mut block = None;
                while j < ts.len() {
                    match &ts[j] {
                        T::Semi => {
                            j += 1;
                            break;
                        }
                        T::LBrace => {
                            let end = close_of(ts, j + 1, &T::LBrace);
                            block = Some(ts[j + 1..end].to_vec());
                            j = end + 1;
                            break;
                        }
                        t @ (T::LPar | T::LBr | T::Func(_)) => {
                            let end = close_of(ts, j + 1, if matches!(t, T::LBr) { &T::LBr } else { &T::LPar });
                            prelude.extend_from_slice(&ts[j..(end + 1).min(ts.len())]);
                            j = end + 1;
                        }
                        t => {
                            prelude.push(t.clone());
                            j += 1;
                        }
                    }
                }
                out.push(Rule { at: Some(name), prelude, block });
                i = j;
            }
            _ => {
                let mut j = i;
                let mut prelude = Vec::new();
                let mut block = None;
                while j < ts.len() {
                    match &ts[j] {
                        T::LBrace => {
                            let end = close_of(ts, j + 1, &T::LBrace);
                            block = Some(ts[j + 1..end.min(ts.len())].to_vec());
                            j = end + 1;
                            break;
                        }
                        t @ (T::LPar | T::LBr | T::Func(_)) => {
                            let end = close_of(ts, j + 1, if matches!(t, T::LBr) { &T::LBr } else { &T::LPar });
                            prelude.extend_from_slice(&ts[j..(end + 1).min(ts.len())]);
                            j = end + 1;
                        }
                        t => {
                            prelude.push(t.clone());
                            j += 1;
                        }
                    }
                }
                // (A rule with no block at the end of the sheet is dropped, as a browser drops it.)
                if block.is_some() {
                    out.push(Rule { at: None, prelude, block });
                }
                i = j;
            }
        }
    }
    out
}

/// A list of declarations: (property, lower-cased; the value's tokens; important).
pub fn declarations(ts: &[T]) -> Vec<(String, Vec<T>, bool)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < ts.len() {
        // One declaration runs to the next `;` outside brackets.
        let mut j = i;
        while j < ts.len() && ts[j] != T::Semi {
            match &ts[j] {
                T::LBrace => j = close_of(ts, j + 1, &T::LBrace) + 1,
                T::LBr => j = close_of(ts, j + 1, &T::LBr) + 1,
                T::LPar | T::Func(_) => j = close_of(ts, j + 1, &T::LPar) + 1,
                _ => j += 1,
            }
        }
        let one = &ts[i..j.min(ts.len())];
        i = j + 1;
        let mut k = 0;
        while k < one.len() && one[k] == T::Ws {
            k += 1;
        }
        let Some(T::Ident(name)) = one.get(k) else { continue };
        k += 1;
        while k < one.len() && one[k] == T::Ws {
            k += 1;
        }
        if one.get(k) != Some(&T::Colon) {
            continue;
        }
        let mut value: Vec<T> = one[k + 1..].to_vec();
        while value.last() == Some(&T::Ws) {
            value.pop();
        }
        // `! important` at the end.
        let mut important = false;
        if let Some(T::Ident(w)) = value.last() {
            if w.eq_ignore_ascii_case("important") {
                let mut e = value.len() - 1;
                while e > 0 && value[e - 1] == T::Ws {
                    e -= 1;
                }
                if e > 0 && value[e - 1] == T::Delim('!') {
                    value.truncate(e - 1);
                    important = true;
                    while value.last() == Some(&T::Ws) {
                        value.pop();
                    }
                }
            }
        }
        while value.first() == Some(&T::Ws) {
            value.remove(0);
        }
        out.push((name.to_ascii_lowercase(), value, important));
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Written out again

/// Whether a name can be written as it is: letters, digits, `-` and `_`, after at most two
/// `-` and not starting with a digit.
fn plain_name(s: &str) -> bool {
    let body = s.strip_prefix("--").or_else(|| s.strip_prefix('-')).unwrap_or(s);
    !body.is_empty()
        && body.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !body.starts_with(|c: char| c.is_ascii_digit() || c == '-')
}

/// A string, quoted, with everything that could reach past it escaped: quotes, backslashes,
/// line breaks, and `<` and `>` (so `</style>` can never be written by a sheet).
pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' | '<' | '>' | '\n' | '\r' | '\x0C' => {
                out.push_str(&alloc::format!("\\{:x} ", c as u32));
            }
            c if (c as u32) < 0x20 || c == '\x7F' => {
                out.push_str(&alloc::format!("\\{:x} ", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Tokens written out. None when one of them cannot be written safely (a name with odd
/// characters in it, a bad string or address).
pub fn write(ts: &[T]) -> Option<String> {
    let mut out = String::new();
    let mut prev: Option<&T> = None;
    for t in ts {
        // Two tokens that would run together are kept apart.
        if let Some(p) = prev {
            let word_end = matches!(p, T::Ident(_) | T::Num(_) | T::Dim(..) | T::Hash(_) | T::At(_) | T::Pct(_));
            let word_start = matches!(t, T::Ident(_) | T::Num(_) | T::Dim(..) | T::Pct(_) | T::Func(_) | T::Url(_));
            if word_end && word_start {
                out.push(' ');
            }
        }
        match t {
            T::Ident(s) => {
                if !plain_name(s) {
                    return None;
                }
                out.push_str(s);
            }
            T::Func(s) => {
                if !plain_name(s) {
                    return None;
                }
                out.push_str(s);
                out.push('(');
            }
            T::At(s) => {
                if !plain_name(s) {
                    return None;
                }
                out.push('@');
                out.push_str(s);
            }
            T::Hash(s) => {
                if !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || s.is_empty() {
                    return None;
                }
                out.push('#');
                out.push_str(s);
            }
            T::Str(s) => out.push_str(&quote(s)),
            T::Url(s) => {
                out.push_str("url(");
                out.push_str(&quote(s));
                out.push(')');
            }
            T::Bad => return None,
            T::Delim(c) => {
                if matches!(c, '\\' | '<' | '!' | '@' | '#' | '"' | '\'' | ';' | '{' | '}') {
                    return None;
                }
                if *c == '/' && matches!(prev, Some(T::Delim('*'))) {
                    return None;
                }
                out.push(*c);
            }
            T::Num(n) => out.push_str(n),
            T::Pct(n) => {
                out.push_str(n);
                out.push('%');
            }
            T::Dim(n, u) => {
                if !u.chars().all(|c| c.is_ascii_alphabetic()) {
                    return None;
                }
                out.push_str(n);
                out.push_str(u);
            }
            T::Ws => out.push(' '),
            T::Colon => out.push(':'),
            T::Semi => out.push(';'),
            T::Comma => out.push(','),
            T::LBr => out.push('['),
            T::RBr => out.push(']'),
            T::LPar => out.push('('),
            T::RPar => out.push(')'),
            T::LBrace => out.push('{'),
            T::RBrace => out.push('}'),
        }
        prev = Some(t);
    }
    // (`/` and `*` side by side would open a comment.)
    if out.contains("/*") || out.contains("*/") {
        return None;
    }
    Some(out.trim().to_string())
}
