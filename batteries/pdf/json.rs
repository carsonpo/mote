//! JSON, both ways: what the page hands over (a document's parts, the
//! values to fill a form with) and what is handed back (what a file says).
//! A byte string beside the JSON is named in it as `{"$": n}`.

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
    /// The byte string of that number beside the JSON.
    Blob(usize),
}

static NULL: J = J::Null;

impl J {
    /// A field of an object (`Null` when it has none, or this is no object).
    pub fn get(&self, k: &str) -> &J {
        match self {
            J::Obj(fs) => fs.iter().find(|f| f.0 == k).map(|f| &f.1).unwrap_or(&NULL),
            _ => &NULL,
        }
    }
    pub fn has(&self, k: &str) -> bool {
        !matches!(self.get(k), J::Null)
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            J::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn bool(&self) -> Option<bool> {
        match self {
            J::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn arr(&self) -> &[J] {
        match self {
            J::Arr(xs) => xs,
            _ => &[],
        }
    }
    pub fn is_arr(&self) -> bool {
        matches!(self, J::Arr(_))
    }
    pub fn fields(&self) -> &[(String, J)] {
        match self {
            J::Obj(fs) => fs,
            _ => &[],
        }
    }
    pub fn n(&self, k: &str, or: f64) -> f64 {
        self.get(k).num().unwrap_or(or)
    }
    pub fn s<'a>(&'a self, k: &str, or: &'a str) -> &'a str {
        self.get(k).str().unwrap_or(or)
    }
    pub fn b(&self, k: &str, or: bool) -> bool {
        self.get(k).bool().unwrap_or(or)
    }
}

/// Reads JSON text. `None` when it is not JSON.
pub fn parse(text: &[u8]) -> Option<J> {
    let mut p = Parser { d: text, at: 0 };
    let v = p.value(0)?;
    p.space();
    if p.at == p.d.len() {
        Some(v)
    } else {
        None
    }
}

struct Parser<'a> {
    d: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while matches!(self.d.get(self.at), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.at += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        if self.d.get(self.at) == Some(&c) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn word(&mut self, w: &[u8]) -> Option<()> {
        if self.d.get(self.at..self.at + w.len())? == w {
            self.at += w.len();
            Some(())
        } else {
            None
        }
    }
    fn value(&mut self, depth: usize) -> Option<J> {
        if depth > 200 {
            return None;
        }
        self.space();
        match *self.d.get(self.at)? {
            b'{' => {
                self.at += 1;
                let mut fs = Vec::new();
                if !self.eat(b'}') {
                    loop {
                        self.space();
                        let k = self.string()?;
                        if !self.eat(b':') {
                            return None;
                        }
                        fs.push((k, self.value(depth + 1)?));
                        if self.eat(b'}') {
                            break;
                        }
                        if !self.eat(b',') {
                            return None;
                        }
                    }
                }
                if fs.len() == 1 && fs[0].0 == "$" {
                    if let J::Num(n) = fs[0].1 {
                        return Some(J::Blob(n as usize));
                    }
                }
                Some(J::Obj(fs))
            }
            b'[' => {
                self.at += 1;
                let mut xs = Vec::new();
                if !self.eat(b']') {
                    loop {
                        xs.push(self.value(depth + 1)?);
                        if self.eat(b']') {
                            break;
                        }
                        if !self.eat(b',') {
                            return None;
                        }
                    }
                }
                Some(J::Arr(xs))
            }
            b'"' => Some(J::Str(self.string()?)),
            b't' => self.word(b"true").map(|_| J::Bool(true)),
            b'f' => self.word(b"false").map(|_| J::Bool(false)),
            b'n' => self.word(b"null").map(|_| J::Null),
            _ => {
                let start = self.at;
                while matches!(self.d.get(self.at), Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.at += 1;
                }
                number(core::str::from_utf8(&self.d[start..self.at]).ok()?).map(J::Num)
            }
        }
    }
    fn hex4(&mut self) -> Option<u32> {
        let h = core::str::from_utf8(self.d.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(h, 16).ok()
    }
    fn string(&mut self) -> Option<String> {
        if self.d.get(self.at) != Some(&b'"') {
            return None;
        }
        self.at += 1;
        let mut out = Vec::new();
        loop {
            let c = *self.d.get(self.at)?;
            self.at += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.d.get(self.at)?;
                    self.at += 1;
                    let ch = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let mut u = self.hex4()?;
                            if (0xd800..0xdc00).contains(&u) && self.d.get(self.at..self.at + 2) == Some(b"\\u") {
                                self.at += 2;
                                let lo = self.hex4()?;
                                u = 0x10000 + ((u - 0xd800) << 10) + (lo.wrapping_sub(0xdc00) & 0x3ff);
                            }
                            char::from_u32(u).unwrap_or('\u{fffd}')
                        }
                        c => c as char,
                    };
                    let mut b = [0; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut b).as_bytes());
                }
                c => out.push(c),
            }
        }
        String::from_utf8(out).ok()
    }
}

/// A decimal number as JSON (and PDF) write it.
pub fn number(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = 0;
    let neg = match b.first() {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut v = 0f64;
    let mut digits = 0;
    while let Some(c @ b'0'..=b'9') = b.get(i) {
        v = v * 10.0 + (c - b'0') as f64;
        i += 1;
        digits += 1;
    }
    if b.get(i) == Some(&b'.') {
        i += 1;
        let mut scale = 0.1;
        while let Some(c @ b'0'..=b'9') = b.get(i) {
            v += (c - b'0') as f64 * scale;
            scale /= 10.0;
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        let eneg = match b.get(i) {
            Some(b'-') => {
                i += 1;
                true
            }
            Some(b'+') => {
                i += 1;
                false
            }
            _ => false,
        };
        let mut e = 0i32;
        while let Some(c @ b'0'..=b'9') = b.get(i) {
            e = (e * 10 + (c - b'0') as i32).min(400);
            i += 1;
        }
        let mut k = 0;
        while k < e {
            if eneg {
                v /= 10.0;
            } else {
                v *= 10.0;
            }
            k += 1;
        }
    }
    if i != b.len() {
        return None;
    }
    Some(if neg { -v } else { v })
}

/// Writes JSON.
#[derive(Default)]
pub struct Out(pub Vec<u8>);

impl Out {
    pub fn raw(&mut self, s: &str) -> &mut Self {
        self.0.extend_from_slice(s.as_bytes());
        self
    }
    pub fn str(&mut self, s: &str) -> &mut Self {
        self.0.push(b'"');
        for c in s.chars() {
            match c {
                '"' => self.0.extend_from_slice(b"\\\""),
                '\\' => self.0.extend_from_slice(b"\\\\"),
                '\n' => self.0.extend_from_slice(b"\\n"),
                '\r' => self.0.extend_from_slice(b"\\r"),
                '\t' => self.0.extend_from_slice(b"\\t"),
                c if (c as u32) < 32 => {
                    self.0.extend_from_slice(b"\\u00");
                    let h = b"0123456789abcdef";
                    self.0.push(h[(c as usize) >> 4]);
                    self.0.push(h[(c as usize) & 15]);
                }
                c => {
                    let mut b = [0; 4];
                    self.0.extend_from_slice(c.encode_utf8(&mut b).as_bytes());
                }
            }
        }
        self.0.push(b'"');
        self
    }
    pub fn num(&mut self, v: f64) -> &mut Self {
        let s = super::obj::fmt_num(v, 3);
        self.0.extend_from_slice(s.as_bytes());
        self
    }
    /// `"k":` (after a comma when it is not the object's first).
    pub fn key(&mut self, k: &str) -> &mut Self {
        if !matches!(self.0.last(), Some(b'{') | Some(b'[') | None) {
            self.0.push(b',');
        }
        self.str(k);
        self.0.push(b':');
        self
    }
    /// A comma before a list's next item.
    pub fn next(&mut self) -> &mut Self {
        if !matches!(self.0.last(), Some(b'{') | Some(b'[') | None) {
            self.0.push(b',');
        }
        self
    }
    pub fn value(&mut self, v: &J) -> &mut Self {
        match v {
            J::Null => self.raw("null"),
            J::Bool(b) => self.raw(if *b { "true" } else { "false" }),
            J::Num(n) => self.num(*n),
            J::Str(s) => self.str(s),
            J::Blob(n) => {
                self.raw("{\"$\":");
                self.num(*n as f64);
                self.raw("}")
            }
            J::Arr(xs) => {
                self.raw("[");
                for x in xs {
                    self.next();
                    self.value(x);
                }
                self.raw("]")
            }
            J::Obj(fs) => {
                self.raw("{");
                for (k, x) in fs {
                    self.key(k);
                    self.value(x);
                }
                self.raw("}")
            }
        }
    }
}
