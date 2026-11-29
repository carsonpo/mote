//! JSON, both ways: what the page hands in (a workbook to write, the
//! choices of a read) and what goes back (what was read). JSON because the
//! host reads it faster than anything written by hand could be.

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// A number, and the text it was written as (which goes on as it is).
    Num(f64, String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, k: &str) -> &Json {
        match self {
            Json::Obj(fs) => fs.iter().find(|(n, _)| n == k).map(|(_, v)| v).unwrap_or(&Json::Null),
            _ => &Json::Null,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Json::Num(n, _) => Some(*n),
            _ => None,
        }
    }
    pub fn yes(&self) -> bool {
        matches!(self, Json::Bool(true))
    }
    pub fn arr(&self) -> &[Json] {
        match self {
            Json::Arr(a) => a,
            _ => &[],
        }
    }
}

pub fn parse(t: &[u8]) -> Option<Json> {
    let mut p = Parser { t, at: 0 };
    let v = p.value(0)?;
    p.space();
    (p.at == t.len()).then_some(v)
}

struct Parser<'a> {
    t: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.at < self.t.len() && matches!(self.t[self.at], b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
        }
    }
    fn eat(&mut self, w: &[u8]) -> bool {
        if self.t[self.at..].starts_with(w) {
            self.at += w.len();
            true
        } else {
            false
        }
    }
    fn value(&mut self, depth: u32) -> Option<Json> {
        if depth > 64 {
            return None;
        }
        self.space();
        let b = *self.t.get(self.at)?;
        match b {
            b'n' if self.eat(b"null") => Some(Json::Null),
            b't' if self.eat(b"true") => Some(Json::Bool(true)),
            b'f' if self.eat(b"false") => Some(Json::Bool(false)),
            b'"' => self.string().map(Json::Str),
            b'[' => {
                self.at += 1;
                let mut a = Vec::new();
                self.space();
                if self.eat(b"]") {
                    return Some(Json::Arr(a));
                }
                loop {
                    a.push(self.value(depth + 1)?);
                    self.space();
                    if self.eat(b",") {
                        continue;
                    }
                    if self.eat(b"]") {
                        return Some(Json::Arr(a));
                    }
                    return None;
                }
            }
            b'{' => {
                self.at += 1;
                let mut o = Vec::new();
                self.space();
                if self.eat(b"}") {
                    return Some(Json::Obj(o));
                }
                loop {
                    self.space();
                    let k = self.string()?;
                    self.space();
                    if !self.eat(b":") {
                        return None;
                    }
                    let v = self.value(depth + 1)?;
                    o.push((k, v));
                    self.space();
                    if self.eat(b",") {
                        continue;
                    }
                    if self.eat(b"}") {
                        return Some(Json::Obj(o));
                    }
                    return None;
                }
            }
            _ => {
                let start = self.at;
                while self.at < self.t.len()
                    && matches!(self.t[self.at], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    self.at += 1;
                }
                let t = core::str::from_utf8(&self.t[start..self.at]).ok()?;
                super::dec::parse(t).map(|n| Json::Num(n, t.into()))
            }
        }
    }
    fn string(&mut self) -> Option<String> {
        if !self.eat(b"\"") {
            return None;
        }
        let mut out = String::new();
        let mut run = self.at;
        loop {
            let b = *self.t.get(self.at)?;
            match b {
                b'"' => {
                    out.push_str(core::str::from_utf8(&self.t[run..self.at]).ok()?);
                    self.at += 1;
                    return Some(out);
                }
                b'\\' => {
                    out.push_str(core::str::from_utf8(&self.t[run..self.at]).ok()?);
                    let e = *self.t.get(self.at + 1)?;
                    self.at += 2;
                    match e {
                        b'n' => out.push('\n'),
                        b't' => out.push('\t'),
                        b'r' => out.push('\r'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'u' => {
                            let mut c = self.hex4()?;
                            if (0xd800..0xdc00).contains(&c) && self.t[self.at..].starts_with(b"\\u") {
                                self.at += 2;
                                let low = self.hex4()?;
                                c = 0x10000 + ((c - 0xd800) << 10) + (low.wrapping_sub(0xdc00) & 0x3ff);
                            }
                            out.push(char::from_u32(c).unwrap_or('\u{fffd}'));
                        }
                        other => out.push(other as char),
                    }
                    run = self.at;
                }
                _ => self.at += 1,
            }
        }
    }
    fn hex4(&mut self) -> Option<u32> {
        let h = self.t.get(self.at..self.at + 4)?;
        self.at += 4;
        u32::from_str_radix(core::str::from_utf8(h).ok()?, 16).ok()
    }
}

/// A text as a JSON string, added to `out`.
pub fn string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&alloc::format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A number worked out here, as JSON (15 significant digits, as Excel keeps).
pub fn number(n: f64, out: &mut String) {
    if !n.is_finite() {
        out.push_str("null");
    } else {
        super::dec::text(n, out);
    }
}
