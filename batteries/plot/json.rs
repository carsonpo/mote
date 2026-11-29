//! A reader of JSON for what a chart asks: the marks, the scales and the view. Small and
//! forgiving of nothing: what is not JSON is `None`.

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

static NULL: J = J::Null;

impl J {
    /// A field of an object (`Null` for none, or for what is not an object).
    pub fn get(&self, k: &str) -> &J {
        if let J::Obj(fs) = self {
            for (n, v) in fs {
                if n == k {
                    return v;
                }
            }
        }
        &NULL
    }
    pub fn has(&self, k: &str) -> bool {
        !matches!(self.get(k), J::Null)
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            J::Num(n) => Some(*n),
            J::Bool(b) => Some(*b as u8 as f64),
            _ => None,
        }
    }
    pub fn f(&self, k: &str, or: f64) -> f64 {
        self.get(k).num().unwrap_or(or)
    }
    pub fn b(&self, k: &str) -> bool {
        match self.get(k) {
            J::Bool(b) => *b,
            J::Num(n) => *n != 0.0,
            _ => false,
        }
    }
    pub fn str(&self) -> &str {
        match self {
            J::Str(s) => s,
            _ => "",
        }
    }
    pub fn s(&self, k: &str) -> &str {
        self.get(k).str()
    }
    pub fn arr(&self) -> &[J] {
        match self {
            J::Arr(a) => a,
            _ => &[],
        }
    }
    pub fn a(&self, k: &str) -> &[J] {
        self.get(k).arr()
    }
    /// A pair of numbers `[a, b]`, if that is what it is.
    pub fn pair(&self, k: &str) -> Option<(f64, f64)> {
        let a = self.a(k);
        if a.len() == 2 {
            if let (Some(x), Some(y)) = (a[0].num(), a[1].num()) {
                return Some((x, y));
            }
        }
        None
    }
    pub fn nums(&self, k: &str) -> Vec<f64> {
        self.a(k).iter().map(|v| v.num().unwrap_or(f64::NAN)).collect()
    }
}

pub fn parse(s: &str) -> Option<J> {
    let mut p = P { b: s.as_bytes(), i: 0 };
    let v = p.value()?;
    p.ws();
    if p.i == p.b.len() {
        Some(v)
    } else {
        None
    }
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.b.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn word(&mut self, w: &str) -> bool {
        if self.b[self.i..].starts_with(w.as_bytes()) {
            self.i += w.len();
            true
        } else {
            false
        }
    }
    fn value(&mut self) -> Option<J> {
        self.ws();
        match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut fs = Vec::new();
                if self.eat(b'}') {
                    return Some(J::Obj(fs));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    fs.push((k, self.value()?));
                    if self.eat(b',') {
                        continue;
                    }
                    return if self.eat(b'}') { Some(J::Obj(fs)) } else { None };
                }
            }
            b'[' => {
                self.i += 1;
                let mut xs = Vec::new();
                if self.eat(b']') {
                    return Some(J::Arr(xs));
                }
                loop {
                    xs.push(self.value()?);
                    if self.eat(b',') {
                        continue;
                    }
                    return if self.eat(b']') { Some(J::Arr(xs)) } else { None };
                }
            }
            b'"' => self.string().map(J::Str),
            b't' if self.word("true") => Some(J::Bool(true)),
            b'f' if self.word("false") => Some(J::Bool(false)),
            b'n' if self.word("null") => Some(J::Null),
            _ => {
                let start = self.i;
                while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    self.i += 1;
                }
                number(&self.b[start..self.i]).map(J::Num)
            }
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex = core::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            self.i += 4;
                            let mut cp = u32::from_str_radix(hex, 16).ok()?;
                            // A pair of surrogates is one character.
                            if (0xd800..0xdc00).contains(&cp) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                let lo = core::str::from_utf8(self.b.get(self.i + 2..self.i + 6)?).ok()?;
                                let lo = u32::from_str_radix(lo, 16).ok()?;
                                self.i += 6;
                                cp = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00);
                            }
                            let ch = char::from_u32(cp).unwrap_or('\u{fffd}');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                c => out.push(c),
            }
        }
    }
}

/// A JSON number. Whole numbers of up to 15 digits and decimals with a short mantissa are exact
/// (a time in milliseconds, 0.1); longer ones are within a unit or two of the last place, which
/// is more than a chart can show. (Not `str::parse`: its exact algorithm is most of a battery's
/// size, for digits no chart draws.)
fn number(b: &[u8]) -> Option<f64> {
    let mut i = 0;
    let neg = b.first() == Some(&b'-');
    if neg {
        i += 1;
    }
    let (mut mant, mut digits, mut exp10) = (0u64, 0, 0i32);
    let mut any = false;
    while i < b.len() && b[i].is_ascii_digit() {
        any = true;
        if digits < 19 {
            mant = mant * 10 + (b[i] - b'0') as u64;
            if mant > 0 {
                digits += 1;
            }
        } else {
            exp10 += 1;
        }
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            any = true;
            if digits < 19 {
                mant = mant * 10 + (b[i] - b'0') as u64;
                if mant > 0 {
                    digits += 1;
                }
                exp10 -= 1;
            }
            i += 1;
        }
    }
    if !any {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        let sign = match b.get(i) {
            Some(b'-') => {
                i += 1;
                -1
            }
            Some(b'+') => {
                i += 1;
                1
            }
            _ => 1,
        };
        let mut e = 0i32;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            e = (e * 10 + (b[i] - b'0') as i32).min(10000);
            i += 1;
        }
        if i == start {
            return None;
        }
        exp10 += sign * e;
    }
    if i != b.len() {
        return None;
    }
    let mut v = mant as f64;
    // Powers of ten up to 22 are exact, so one step with them is correctly rounded.
    while exp10 > 0 {
        let k = exp10.min(22);
        v *= super::m::pow10(k);
        exp10 -= k;
    }
    while exp10 < 0 {
        let k = (-exp10).min(22);
        v /= super::m::pow10(k);
        exp10 += k;
    }
    Some(if neg { -v } else { v })
}
