//! Source text to tokens. Indentation becomes `Indent`/`Dedent`; newlines inside
//! brackets are whitespace.

use crate::diag::Diag;

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Text(String),
    /// Source of a `${…}` hole and where it starts.
    Code(String, u32, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Id(String),
    Num(String),
    Str(String),
    Tpl(Vec<Part>),
    /// `#0a84ff`
    Color(String),
    P(&'static str),
    Nl,
    Indent,
    Dedent,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub t: T,
    pub line: u32,
    pub col: u32,
    /// Whitespace came before this token.
    pub sp: bool,
    /// Where it ends: the line, and the column just past it.
    pub end: (u32, u32),
}

const PUNCT: &[&str] = &[
    "...", ">>>", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "+=", "-=", "*=", "/=", "<<", ">>", "(", ")",
    "[", "]", "{", "}", ",", ".", ":", ";", "?", "!", "+", "-", "*", "/", "%", "<", ">", "=", "&", "|", "^", "~",
];

fn id_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}
fn id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// `nested` lexes the inside of a template hole: no layout tokens.
pub fn lex(src: &str, line0: u32, col0: u32, nested: bool, errs: &mut Vec<Diag>) -> Vec<Tok> {
    let c: Vec<char> = src.chars().collect();
    let (mut i, mut line, mut col) = (0usize, line0, col0);
    let mut depth = if nested { 1 } else { 0 };
    let mut indents = vec![0u32];
    let mut bol = !nested;
    let mut sp = true;
    let mut out: Vec<Tok> = Vec::new();

    while i < c.len() {
        if bol {
            let (mut n, mut j) = (0u32, i);
            while j < c.len() && (c[j] == ' ' || c[j] == '\t' || c[j] == '\r') {
                if c[j] == '\t' {
                    errs.push(Diag::new((line, n + 1), "H001", "tab in indentation").fix("indent with spaces"));
                }
                n += 1;
                j += 1;
            }
            if j >= c.len() {
                break;
            }
            let comment = c[j] == '/' && c.get(j + 1) == Some(&'/');
            if c[j] == '\n' || comment {
                while j < c.len() && c[j] != '\n' {
                    j += 1;
                }
                i = j + 1;
                line += 1;
                continue;
            }
            i = j;
            col = n + 1;
            bol = false;
            sp = true;
            if n > *indents.last().unwrap() {
                indents.push(n);
                out.push(Tok { t: T::Indent, line, col, sp: true, end: (line, col) });
            } else {
                while n < *indents.last().unwrap() {
                    indents.pop();
                    out.push(Tok { t: T::Dedent, line, col, sp: true, end: (line, col) });
                }
                if n != *indents.last().unwrap() {
                    errs.push(Diag::new((line, col), "H002", "indentation matches no enclosing block"));
                    indents.push(n);
                }
            }
            continue;
        }
        let ch = c[i];
        if ch == '\n' {
            if depth == 0 {
                if !matches!(out.last().map(|t| &t.t), Some(T::Nl) | None) {
                    out.push(Tok { t: T::Nl, line, col, sp: false, end: (line, col) });
                }
                bol = true;
            }
            i += 1;
            line += 1;
            col = 1;
            sp = true;
            continue;
        }
        if ch.is_whitespace() {
            i += 1;
            col += 1;
            sp = true;
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let (l0, c0, start) = (line, col, i);
        let t = if ch == 'r' && i + 1 < c.len() && c[i + 1] == '"' {
            // A raw string, `r"\d+"`: nothing in it is an escape (a pattern's backslashes stay as written).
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
                errs.push(Diag::new((l0, c0), "H003", "string is not closed"));
            }
            T::Str(s)
        } else if id_start(ch) {
            while i < c.len() && id_char(c[i]) {
                i += 1;
            }
            T::Id(c[start..i].iter().collect())
        } else if ch == '0'
            && matches!(c.get(i + 1), Some('x' | 'X'))
            && c.get(i + 2).is_some_and(|d| d.is_ascii_hexdigit())
        {
            // `0xff`: a number written in sixteens (it is kept as the number it is).
            i += 2;
            while i < c.len() && c[i].is_ascii_hexdigit() {
                i += 1;
            }
            let digits: String = c[start + 2..i].iter().collect();
            match u64::from_str_radix(&digits, 16) {
                Ok(n) if n <= (1 << 53) => T::Num(n.to_string()),
                _ => {
                    errs.push(Diag::new((l0, c0), "H004", "this number is too large to be exact"));
                    T::Num("0".into())
                }
            }
        } else if ch.is_ascii_digit() {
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
                    let e = c[i];
                    i += 1;
                    s.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        o => o,
                    });
                } else {
                    s.push(d);
                }
            }
            if !closed {
                errs.push(Diag::new((l0, c0), "H003", "string is not closed"));
            }
            T::Str(s)
        } else if ch == '`' {
            i += 1;
            let mut parts = Vec::new();
            let mut s = String::new();
            let mut closed = false;
            let (mut tl, mut tc) = (line, col + 1);
            while i < c.len() {
                let d = c[i];
                if d == '`' {
                    i += 1;
                    closed = true;
                    break;
                }
                if d == '\\' && i + 1 < c.len() {
                    s.push(match c[i + 1] {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        o => o,
                    });
                    i += 2;
                    tc += 2;
                    continue;
                }
                if d == '$' && c.get(i + 1) == Some(&'{') {
                    if !s.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut s)));
                    }
                    let (cs, mut br) = (i + 2, 1);
                    let mut j = cs;
                    while j < c.len() {
                        match c[j] {
                            '{' => br += 1,
                            '}' => {
                                br -= 1;
                                if br == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    parts.push(Part::Code(c[cs..j.min(c.len())].iter().collect(), tl, tc + 2));
                    tc += (j + 1 - i) as u32;
                    i = j + 1;
                    continue;
                }
                if d == '\n' {
                    tl += 1;
                    tc = 0;
                }
                s.push(d);
                i += 1;
                tc += 1;
            }
            if !closed {
                errs.push(Diag::new((l0, c0), "H003", "template string is not closed"));
            }
            if !s.is_empty() {
                parts.push(Part::Text(s));
            }
            line = tl;
            T::Tpl(parts)
        } else if ch == '#' && {
            let mut j = i + 1;
            while j < c.len() && c[j].is_ascii_hexdigit() {
                j += 1;
            }
            let n = j - i - 1;
            matches!(n, 3 | 4 | 6 | 8) && !c.get(j).is_some_and(|d| id_char(*d))
        } {
            i += 1;
            while i < c.len() && c[i].is_ascii_hexdigit() {
                i += 1;
            }
            T::Color(c[start..i].iter().collect())
        } else if let Some(p) = PUNCT.iter().find(|p| {
            let pc: Vec<char> = p.chars().collect();
            c[i..].starts_with(&pc)
        }) {
            i += p.len();
            match *p {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" if depth > 0 => depth -= 1,
                _ => {}
            }
            T::P(p)
        } else {
            errs.push(Diag::new((l0, c0), "H004", &format!("unexpected character `{ch}`")));
            i += 1;
            col += 1;
            continue;
        };
        col = c0 + (i - start) as u32;
        out.push(Tok { t, line: l0, col: c0, sp, end: (line, col) });
        sp = false;
    }
    if !nested {
        if !matches!(out.last().map(|t| &t.t), Some(T::Nl) | None) {
            out.push(Tok { t: T::Nl, line, col, sp: false, end: (line, col) });
        }
        while indents.len() > 1 {
            indents.pop();
            out.push(Tok { t: T::Dedent, line, col, sp: true, end: (line, col) });
        }
    }
    out.push(Tok { t: T::Eof, line, col, sp: true, end: (line, col) });
    out
}
