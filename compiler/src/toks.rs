//! Source text to the tokens an editor wants: every word, string, number and comment with
//! where it stands and how long it is. Unlike `lex.rs` it keeps comments, never refuses
//! anything, and makes no layout tokens: a file half typed still gives what it can.
//! (`index.rs` finds the declarations in these; `lsp.rs` colours by them.)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K {
    Id,
    Num,
    /// A string, or one stretch of a template's text (its `${…}` holes are tokens of their own).
    Str,
    /// `#0a84ff`
    Color,
    Comment,
    P,
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub k: K,
    /// From 1, as the compiler counts: a line, and a column in characters.
    pub line: u32,
    pub col: u32,
    /// In characters. A string that runs over lines is a token for each line.
    pub len: u32,
    pub text: String,
    /// How deep in brackets it stands (a template's hole counts as one).
    pub depth: u32,
    /// The first token of a line that is not inside brackets: a line of the program begins here.
    pub first: bool,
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

struct S<'a> {
    c: &'a [char],
    i: usize,
    line: u32,
    col: u32,
    depth: u32,
    /// Nothing but spaces has been seen on this line.
    fresh: bool,
    out: Vec<Tok>,
}

impl S<'_> {
    fn push(&mut self, k: K, line: u32, col: u32, text: String) {
        let first = self.fresh && self.depth == 0 && k != K::Comment;
        if k != K::Comment {
            self.fresh = false;
        }
        let len = text.chars().count() as u32;
        self.out.push(Tok { k, line, col, len, text, depth: self.depth, first });
    }
    fn step(&mut self) {
        if self.c[self.i] == '\n' {
            self.line += 1;
            self.col = 1;
            self.fresh = true;
        } else {
            self.col += 1;
        }
        self.i += 1;
    }
    /// A string from its opening quote: a token for each line it covers. In a template, each
    /// `${…}` is scanned as code.
    fn string(&mut self, quote: char, raw: bool) {
        let (mut l0, mut c0, mut text) = (self.line, self.col, String::new());
        if raw {
            text.push('r');
            self.step();
        }
        text.push(quote);
        self.step();
        while self.i < self.c.len() {
            let ch = self.c[self.i];
            if ch == '\n' {
                if quote != '`' {
                    break;
                }
                self.push(K::Str, l0, c0, std::mem::take(&mut text));
                self.step();
                self.fresh = false;
                (l0, c0) = (self.line, self.col);
                continue;
            }
            if ch == '\\' && !raw && self.i + 1 < self.c.len() && self.c[self.i + 1] != '\n' {
                text.push(ch);
                text.push(self.c[self.i + 1]);
                self.step();
                self.step();
                continue;
            }
            if quote == '`' && ch == '$' && self.c.get(self.i + 1) == Some(&'{') {
                if !text.is_empty() {
                    self.push(K::Str, l0, c0, std::mem::take(&mut text));
                }
                let (l, c) = (self.line, self.col);
                self.step();
                self.step();
                self.push(K::P, l, c, "${".into());
                self.depth += 1;
                self.code(true);
                self.depth -= 1;
                if self.i < self.c.len() && self.c[self.i] == '}' {
                    let (l, c) = (self.line, self.col);
                    self.step();
                    self.push(K::P, l, c, "}".into());
                }
                (l0, c0) = (self.line, self.col);
                continue;
            }
            text.push(ch);
            self.step();
            if ch == quote {
                break;
            }
        }
        if !text.is_empty() {
            self.push(K::Str, l0, c0, text);
        }
    }
    /// `hole`: inside a template's `${…}`, until the brace that closes it.
    fn code(&mut self, hole: bool) {
        let mut braces = 0u32;
        while self.i < self.c.len() {
            let ch = self.c[self.i];
            if ch == '\n' || ch.is_whitespace() {
                self.step();
                continue;
            }
            let (l0, c0, start) = (self.line, self.col, self.i);
            if ch == '/' && self.c.get(self.i + 1) == Some(&'/') {
                while self.i < self.c.len() && self.c[self.i] != '\n' {
                    self.step();
                }
                self.push(K::Comment, l0, c0, self.c[start..self.i].iter().collect());
                continue;
            }
            if ch == 'r' && self.c.get(self.i + 1) == Some(&'"') {
                self.string('"', true);
                continue;
            }
            if ch == '"' || ch == '\'' || ch == '`' {
                self.string(ch, false);
                continue;
            }
            if id_start(ch) {
                while self.i < self.c.len() && id_char(self.c[self.i]) {
                    self.step();
                }
                self.push(K::Id, l0, c0, self.c[start..self.i].iter().collect());
                continue;
            }
            if ch.is_ascii_digit() {
                while self.i < self.c.len() && (self.c[self.i].is_ascii_alphanumeric() || self.c[self.i] == '%') {
                    self.step();
                }
                if self.c.get(self.i) == Some(&'.') && self.c.get(self.i + 1).is_some_and(|d| d.is_ascii_digit()) {
                    self.step();
                    while self.i < self.c.len() && (self.c[self.i].is_ascii_alphanumeric() || self.c[self.i] == '%') {
                        self.step();
                    }
                }
                self.push(K::Num, l0, c0, self.c[start..self.i].iter().collect());
                continue;
            }
            if ch == '#' && self.c.get(self.i + 1).is_some_and(|d| d.is_ascii_hexdigit()) {
                self.step();
                while self.i < self.c.len() && self.c[self.i].is_ascii_hexdigit() {
                    self.step();
                }
                self.push(K::Color, l0, c0, self.c[start..self.i].iter().collect());
                continue;
            }
            if hole && ch == '}' && braces == 0 {
                return;
            }
            let rest: String = self.c[self.i..(self.i + 3).min(self.c.len())].iter().collect();
            let p = PUNCT.iter().find(|p| rest.starts_with(**p)).copied().unwrap_or("");
            if p.is_empty() {
                self.step();
                self.push(K::P, l0, c0, ch.to_string());
                continue;
            }
            for _ in 0..p.len() {
                self.step();
            }
            if matches!(p, ")" | "]" | "}") {
                self.depth = self.depth.saturating_sub(1);
                if p == "}" {
                    braces = braces.saturating_sub(1);
                }
            }
            self.push(K::P, l0, c0, p.to_string());
            if matches!(p, "(" | "[" | "{") {
                self.depth += 1;
                if p == "{" {
                    braces += 1;
                }
            }
        }
    }
}

pub fn scan(src: &str) -> Vec<Tok> {
    let c: Vec<char> = src.chars().collect();
    let mut s = S { c: &c, i: 0, line: 1, col: 1, depth: 0, fresh: true, out: Vec::new() };
    s.code(false);
    s.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_told_with_its_place() {
        let t = scan("state n = 0 // how many\ntext `a ${n + 1} b` color=#ff0000\n");
        let said: Vec<String> = t.iter().map(|t| format!("{:?} {}:{} {}", t.k, t.line, t.col, t.text)).collect();
        assert_eq!(said[0], "Id 1:1 state");
        assert!(said.contains(&"Comment 1:13 // how many".to_string()), "{said:?}");
        assert!(said.contains(&"Str 2:6 `a ".to_string()), "{said:?}");
        assert!(said.contains(&"Id 2:11 n".to_string()), "{said:?}");
        assert!(said.contains(&"Str 2:17  b`".to_string()), "{said:?}");
        assert!(said.contains(&"Color 2:27 #ff0000".to_string()), "{said:?}");
        assert!(t[0].first && !t[1].first);
        assert!(t.iter().find(|t| t.text == "text").unwrap().first);
    }

    #[test]
    fn a_line_inside_brackets_begins_nothing() {
        let t = scan("let xs = [\n  one,\n  two\n]\nnext\n");
        assert!(!t.iter().find(|t| t.text == "one").unwrap().first);
        assert!(t.iter().find(|t| t.text == "next").unwrap().first);
    }
}
