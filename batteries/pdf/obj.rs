//! PDF's objects (ISO 32000-1, 7.3): read from bytes and written as bytes.
//! The reading is lenient, as a reader must be (a missing `endobj`, a
//! stray token, a name with a bad escape still read as well as they can be);
//! the writing is strict.

use alloc::vec::Vec;

#[derive(Debug, Clone, PartialEq)]
pub enum Obj {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(Vec<u8>),
    Name(Vec<u8>),
    Arr(Vec<Obj>),
    Dict(Dict),
    Stream(Stream),
    Ref(u32, u16),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dict(pub Vec<(Vec<u8>, Obj)>);

#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub dict: Dict,
    pub data: Data,
}

/// A stream's bytes, as they are in the file (still encoded by its filters).
#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    /// Where they are in the file: start and length.
    File(usize, usize),
    Own(Vec<u8>),
}

static NULL: Obj = Obj::Null;

impl Dict {
    pub fn get(&self, k: &[u8]) -> &Obj {
        self.0.iter().rev().find(|e| e.0 == k).map(|e| &e.1).unwrap_or(&NULL)
    }
    pub fn has(&self, k: &[u8]) -> bool {
        !matches!(self.get(k), Obj::Null)
    }
    pub fn set(&mut self, k: &[u8], v: Obj) {
        match self.0.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1 = v,
            None => self.0.push((k.to_vec(), v)),
        }
    }
    pub fn remove(&mut self, k: &[u8]) {
        self.0.retain(|e| e.0 != k);
    }
    pub fn with(mut self, k: &[u8], v: Obj) -> Dict {
        self.set(k, v);
        self
    }
}

impl Obj {
    pub fn name(s: &str) -> Obj {
        Obj::Name(s.as_bytes().to_vec())
    }
    pub fn str(s: &[u8]) -> Obj {
        Obj::Str(s.to_vec())
    }
    pub fn num(v: f64) -> Obj {
        if v == (v as i64) as f64 && v.abs() < 1e15 {
            Obj::Int(v as i64)
        } else {
            Obj::Real(v)
        }
    }
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) => Some(d),
            Obj::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }
    pub fn as_num(&self) -> Option<f64> {
        match self {
            Obj::Int(i) => Some(*i as f64),
            Obj::Real(r) => Some(*r),
            _ => None,
        }
    }
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Obj::Int(i) => Some(*i),
            Obj::Real(r) => Some(*r as i64),
            _ => None,
        }
    }
    pub fn as_name(&self) -> Option<&[u8]> {
        match self {
            Obj::Name(n) => Some(n),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&[u8]> {
        match self {
            Obj::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Obj]> {
        match self {
            Obj::Arr(a) => Some(a),
            _ => None,
        }
    }
    pub fn is(&self, name: &[u8]) -> bool {
        self.as_name() == Some(name)
    }
}

// ---- reading ----

pub fn white(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}

pub fn delim(c: u8) -> bool {
    matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tok<'a> {
    Int(i64),
    Real(f64),
    Str(Vec<u8>),
    Name(Vec<u8>),
    /// A word that is none of those: `obj`, `R`, `true`, an operator.
    Word(&'a [u8]),
    Open,
    Close,
    DictOpen,
    DictClose,
    End,
}

pub struct Lex<'a> {
    pub d: &'a [u8],
    pub at: usize,
}

fn hexval(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

impl<'a> Lex<'a> {
    pub fn new(d: &'a [u8], at: usize) -> Lex<'a> {
        Lex { d, at }
    }

    /// Steps over white space and comments.
    pub fn space(&mut self) {
        while let Some(&c) = self.d.get(self.at) {
            if white(c) {
                self.at += 1;
            } else if c == b'%' {
                while let Some(&c) = self.d.get(self.at) {
                    if c == b'\n' || c == b'\r' {
                        break;
                    }
                    self.at += 1;
                }
            } else {
                break;
            }
        }
    }

    pub fn tok(&mut self) -> Tok<'a> {
        self.space();
        let Some(&c) = self.d.get(self.at) else { return Tok::End };
        match c {
            b'[' => {
                self.at += 1;
                Tok::Open
            }
            b']' => {
                self.at += 1;
                Tok::Close
            }
            b'<' if self.d.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                Tok::DictOpen
            }
            b'>' if self.d.get(self.at + 1) == Some(&b'>') => {
                self.at += 2;
                Tok::DictClose
            }
            b'<' => {
                self.at += 1;
                let mut out = Vec::new();
                let mut half: Option<u8> = None;
                while let Some(&c) = self.d.get(self.at) {
                    self.at += 1;
                    if c == b'>' {
                        break;
                    }
                    if let Some(v) = hexval(c) {
                        match half.take() {
                            Some(h) => out.push(h << 4 | v),
                            None => half = Some(v),
                        }
                    }
                }
                // (An odd last digit is followed by a 0.)
                if let Some(h) = half {
                    out.push(h << 4);
                }
                Tok::Str(out)
            }
            b'(' => {
                self.at += 1;
                Tok::Str(self.literal())
            }
            b'/' => {
                self.at += 1;
                let mut out = Vec::new();
                while let Some(&c) = self.d.get(self.at) {
                    if white(c) || delim(c) {
                        break;
                    }
                    self.at += 1;
                    if c == b'#' {
                        if let (Some(a), Some(b)) = (
                            self.d.get(self.at).and_then(|c| hexval(*c)),
                            self.d.get(self.at + 1).and_then(|c| hexval(*c)),
                        ) {
                            out.push(a << 4 | b);
                            self.at += 2;
                            continue;
                        }
                    }
                    out.push(c);
                }
                Tok::Name(out)
            }
            b'{' | b'}' | b')' | b'>' => {
                self.at += 1;
                Tok::Word(&self.d[self.at - 1..self.at])
            }
            _ => {
                let start = self.at;
                while let Some(&c) = self.d.get(self.at) {
                    if white(c) || delim(c) {
                        break;
                    }
                    self.at += 1;
                }
                let w = &self.d[start..self.at];
                number(w).unwrap_or(Tok::Word(w))
            }
        }
    }

    /// A string in parentheses, after the `(`: balanced parentheses, and
    /// the escapes of 7.3.4.2.
    fn literal(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut depth = 1;
        while let Some(&c) = self.d.get(self.at) {
            self.at += 1;
            match c {
                b'(' => {
                    depth += 1;
                    out.push(c);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                }
                b'\\' => {
                    let Some(&e) = self.d.get(self.at) else { break };
                    self.at += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut v = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.d.get(self.at) {
                                    Some(&d @ b'0'..=b'7') => {
                                        v = v * 8 + (d - b'0') as u32;
                                        self.at += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(v as u8);
                        }
                        // A line end after the backslash is no part of the string.
                        b'\r' => {
                            if self.d.get(self.at) == Some(&b'\n') {
                                self.at += 1;
                            }
                        }
                        b'\n' => {}
                        e => out.push(e),
                    }
                }
                // A line end in the string is a newline, whichever it was.
                b'\r' => {
                    if self.d.get(self.at) == Some(&b'\n') {
                        self.at += 1;
                    }
                    out.push(b'\n');
                }
                c => out.push(c),
            }
        }
        out
    }

    /// The next object; an `n g R` is a reference. `None` at an end, or at
    /// what is no object (a keyword such as `endobj`, an operator).
    pub fn obj(&mut self) -> Option<Obj> {
        self.obj_in(0)
    }

    fn obj_in(&mut self, depth: usize) -> Option<Obj> {
        if depth > 100 {
            return None;
        }
        let start = self.at;
        match self.tok() {
            Tok::Int(n) => {
                // `n g R`?
                let back = self.at;
                if let Tok::Int(g) = self.tok() {
                    if let Tok::Word(b"R") = self.tok() {
                        if n >= 0 && n < u32::MAX as i64 && (0..=65535).contains(&g) {
                            return Some(Obj::Ref(n as u32, g as u16));
                        }
                    }
                }
                self.at = back;
                Some(Obj::Int(n))
            }
            Tok::Real(r) => Some(Obj::Real(r)),
            Tok::Str(s) => Some(Obj::Str(s)),
            Tok::Name(n) => Some(Obj::Name(n)),
            Tok::Word(b"true") => Some(Obj::Bool(true)),
            Tok::Word(b"false") => Some(Obj::Bool(false)),
            Tok::Word(b"null") => Some(Obj::Null),
            Tok::Open => {
                let mut xs = Vec::new();
                loop {
                    let here = self.at;
                    match self.tok() {
                        Tok::Close | Tok::End => break,
                        _ => {
                            self.at = here;
                            match self.obj_in(depth + 1) {
                                Some(o) => xs.push(o),
                                // (Something that is no object: stepped over.)
                                None => {
                                    if self.at == here {
                                        self.tok();
                                    }
                                }
                            }
                        }
                    }
                }
                Some(Obj::Arr(xs))
            }
            Tok::DictOpen => {
                let mut d = Dict::default();
                loop {
                    match self.tok() {
                        Tok::DictClose | Tok::End => break,
                        Tok::Name(k) => {
                            let here = self.at;
                            match self.tok() {
                                Tok::DictClose => {
                                    d.0.push((k, Obj::Null));
                                    break;
                                }
                                _ => self.at = here,
                            }
                            let v = self.obj_in(depth + 1).unwrap_or(Obj::Null);
                            if !matches!(v, Obj::Null) {
                                d.0.push((k, v));
                            }
                        }
                        // (A stray token where a key should be: stepped over.)
                        _ => {}
                    }
                }
                Some(Obj::Dict(d))
            }
            _ => {
                self.at = start;
                None
            }
        }
    }
}

fn number(w: &[u8]) -> Option<Tok<'_>> {
    let first = *w.first()?;
    if !(first.is_ascii_digit() || first == b'-' || first == b'+' || first == b'.') {
        return None;
    }
    let mut i = 0;
    let mut neg = false;
    // (Some writers put two signs: `--5`. Each one turns it.)
    while i < w.len() && (w[i] == b'-' || w[i] == b'+') {
        neg ^= w[i] == b'-';
        i += 1;
    }
    let mut int: i64 = 0;
    let mut real = false;
    let mut frac = 0f64;
    let mut scale = 1f64;
    let mut digits = 0;
    while i < w.len() {
        let c = w[i];
        match c {
            b'0'..=b'9' if !real => {
                int = int.saturating_mul(10).saturating_add((c - b'0') as i64);
                digits += 1;
            }
            b'0'..=b'9' => {
                scale /= 10.0;
                frac += (c - b'0') as f64 * scale;
                digits += 1;
            }
            b'.' if !real => real = true,
            // (`1.2.3`, `4-5`: the reading stops at what no number has.)
            _ => break,
        }
        i += 1;
    }
    if digits == 0 {
        return if i == w.len() { Some(Tok::Int(0)) } else { None };
    }
    if i != w.len() {
        return None;
    }
    Some(if real {
        let v = int as f64 + frac;
        Tok::Real(if neg { -v } else { v })
    } else {
        Tok::Int(if neg { -int } else { int })
    })
}

/// Parses one object from bytes (an object stream's, a dictionary in a
/// content stream).
pub fn parse(d: &[u8]) -> Option<Obj> {
    Lex::new(d, 0).obj()
}

// ---- numbers, without `std` ----

pub fn floor(x: f64) -> f64 {
    let i = x as i64 as f64;
    if i > x {
        i - 1.0
    } else {
        i
    }
}

pub fn ceil(x: f64) -> f64 {
    -floor(-x)
}

pub fn round(x: f64) -> f64 {
    floor(x + 0.5)
}

// ---- writing ----

/// A number as a PDF writes it: at most `digits` places after the point,
/// no exponent, no `-0`.
pub fn fmt_num(v: f64, digits: u32) -> alloc::string::String {
    let mut s = alloc::string::String::new();
    if !v.is_finite() {
        s.push('0');
        return s;
    }
    let scale = [1.0, 10.0, 100.0, 1000.0, 10000.0, 100000.0][digits.min(5) as usize];
    let r = v * scale;
    let r = if r < 0.0 { -((-r + 0.5) as i64 as f64) } else { (r + 0.5) as i64 as f64 };
    let n = r.abs() as i64;
    if r < 0.0 && n != 0 {
        s.push('-');
    }
    let whole = n / scale as i64;
    let mut part = n % scale as i64;
    push_int(&mut s, whole);
    if part != 0 {
        s.push('.');
        let mut places = digits;
        let mut div = scale as i64 / 10;
        while part != 0 && places > 0 {
            s.push((b'0' + (part / div) as u8) as char);
            part %= div;
            div /= 10;
            places -= 1;
        }
    }
    s
}

fn push_int(s: &mut alloc::string::String, mut v: i64) {
    let mut b = [0u8; 20];
    let mut i = b.len();
    if v == 0 {
        s.push('0');
        return;
    }
    while v > 0 {
        i -= 1;
        b[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    s.push_str(core::str::from_utf8(&b[i..]).unwrap_or("0"));
}

/// Bytes being written: objects, operators, numbers.
#[derive(Default)]
pub struct W(pub Vec<u8>);

impl W {
    pub fn b(&mut self, s: &[u8]) -> &mut Self {
        self.0.extend_from_slice(s);
        self
    }
    pub fn s(&mut self, s: &str) -> &mut Self {
        self.0.extend_from_slice(s.as_bytes());
        self
    }
    /// A number and a space.
    pub fn n(&mut self, v: f64) -> &mut Self {
        self.s(&fmt_num(v, 3));
        self.0.push(b' ');
        self
    }
    /// A whole number and a space.
    pub fn i(&mut self, v: i64) -> &mut Self {
        if v < 0 {
            self.0.push(b'-');
        }
        let mut s = alloc::string::String::new();
        push_int(&mut s, v.unsigned_abs() as i64);
        self.s(&s);
        self.0.push(b' ');
        self
    }
    /// A colour as the operator that sets it: gray (`g`), RGB (`rg`) or
    /// CMYK (`k`) by how many numbers it has; `stroke` sets the stroking one.
    pub fn color(&mut self, v: &[f64], stroke: bool) -> &mut Self {
        for c in v {
            self.n(*c);
        }
        let op: &[u8] = match (v.len(), stroke) {
            (1, false) => b"g",
            (1, true) => b"G",
            (4, false) => b"k",
            (4, true) => b"K",
            (_, false) => b"rg",
            (_, true) => b"RG",
        };
        self.b(op)
    }

    pub fn name(&mut self, n: &[u8]) -> &mut Self {
        self.0.push(b'/');
        for &c in n {
            if c <= 32 || c >= 127 || delim(c) || c == b'#' {
                let h = b"0123456789ABCDEF";
                self.0.push(b'#');
                self.0.push(h[(c >> 4) as usize]);
                self.0.push(h[(c & 15) as usize]);
            } else {
                self.0.push(c);
            }
        }
        self
    }
    /// A string: in parentheses with what must be escaped, or in hex when
    /// most of it is not text.
    pub fn string(&mut self, s: &[u8]) -> &mut Self {
        let odd = s.iter().filter(|c| **c < 32 || **c > 126).count();
        if odd * 3 > s.len() {
            let h = b"0123456789ABCDEF";
            self.0.push(b'<');
            for &c in s {
                self.0.push(h[(c >> 4) as usize]);
                self.0.push(h[(c & 15) as usize]);
            }
            self.0.push(b'>');
            return self;
        }
        self.0.push(b'(');
        for &c in s {
            match c {
                b'(' | b')' | b'\\' => {
                    self.0.push(b'\\');
                    self.0.push(c);
                }
                b'\r' => self.0.extend_from_slice(b"\\r"),
                b'\n' => self.0.extend_from_slice(b"\\n"),
                c if c < 32 || c > 126 => {
                    self.0.push(b'\\');
                    self.0.push(b'0' + (c >> 6));
                    self.0.push(b'0' + ((c >> 3) & 7));
                    self.0.push(b'0' + (c & 7));
                }
                c => self.0.push(c),
            }
        }
        self.0.push(b')');
        self
    }
    /// An object. A stream's dictionary is written with its `Length`, and
    /// its data after it (a `Data::File` stream is written by whoever holds
    /// the file: see `obj_with`).
    pub fn obj(&mut self, o: &Obj) -> &mut Self {
        self.obj_with(o, &[], &mut |r| r)
    }

    /// An object whose streams in the file are read from `file`, and whose
    /// references are renumbered by `map`.
    pub fn obj_with(&mut self, o: &Obj, file: &[u8], map: &mut dyn FnMut((u32, u16)) -> (u32, u16)) -> &mut Self {
        match o {
            Obj::Null => self.s("null"),
            Obj::Bool(b) => self.s(if *b { "true" } else { "false" }),
            Obj::Int(i) => {
                self.i(*i);
                self.0.pop();
                self
            }
            Obj::Real(r) => self.s(&fmt_num(*r, 5)),
            Obj::Str(s) => self.string(s),
            Obj::Name(n) => self.name(n),
            Obj::Arr(xs) => {
                self.0.push(b'[');
                for (i, x) in xs.iter().enumerate() {
                    if i > 0 {
                        self.0.push(b' ');
                    }
                    self.obj_with(x, file, map);
                }
                self.0.push(b']');
                self
            }
            Obj::Dict(d) => self.dict_with(d, file, map),
            Obj::Stream(s) => {
                let data: &[u8] = match &s.data {
                    Data::Own(v) => v,
                    Data::File(at, len) => file.get(*at..at + len).unwrap_or(&[]),
                };
                let mut d = s.dict.clone();
                d.set(b"Length", Obj::Int(data.len() as i64));
                self.dict_with(&d, file, map);
                self.s("\nstream\n");
                self.b(data);
                self.s("\nendstream")
            }
            Obj::Ref(n, g) => {
                let (n, g) = map((*n, *g));
                self.i(n as i64).i(g as i64).s("R")
            }
        }
    }

    pub fn dict_with(&mut self, d: &Dict, file: &[u8], map: &mut dyn FnMut((u32, u16)) -> (u32, u16)) -> &mut Self {
        self.s("<<");
        for (k, v) in &d.0 {
            self.name(k);
            self.0.push(b' ');
            self.obj_with(v, file, map);
            self.0.push(b' ');
        }
        self.s(">>")
    }
}

/// A text as a PDF text string (7.9.2.2): PDFDocEncoding (here: ASCII)
/// when it can be, else UTF-16BE after its byte order mark.
pub fn text_string(s: &str) -> Vec<u8> {
    if s.bytes().all(|c| (32..127).contains(&c) || c == b'\n' || c == b'\t') {
        return s.as_bytes().to_vec();
    }
    let mut out = alloc::vec![0xfe, 0xff];
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_be_bytes());
    }
    out
}

/// A PDF text string as text: UTF-16BE (or LE) after a byte order mark,
/// UTF-8 after its mark (PDF 2.0), else PDFDocEncoding.
pub fn text_of(s: &[u8]) -> alloc::string::String {
    if s.len() >= 2 && (s[0] == 0xfe && s[1] == 0xff || s[0] == 0xff && s[1] == 0xfe) {
        let le = s[0] == 0xff;
        let units = s[2..].chunks_exact(2).map(|c| {
            if le {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        });
        // (A language mark, ESC lang ESC, is no part of the text.)
        let mut out = alloc::string::String::new();
        let mut skip = false;
        for c in char::decode_utf16(units) {
            let c = c.unwrap_or('\u{fffd}');
            if c == '\u{1b}' {
                skip = !skip;
                continue;
            }
            if !skip {
                out.push(c);
            }
        }
        return out;
    }
    if s.len() >= 3 && s[..3] == [0xef, 0xbb, 0xbf] {
        return alloc::string::String::from_utf8_lossy(&s[3..]).into_owned();
    }
    s.iter().map(|&c| super::enc::pdfdoc(c)).collect()
}
