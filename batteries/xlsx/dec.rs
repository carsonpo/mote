//! Numbers as decimal text, both ways, without `core`'s float formatting and
//! parsing (which would be most of this battery's size).
//!
//! Text to a number is near enough for a format or a date (within a unit in
//! the last place); a value that goes back to the page goes as the text it
//! was written in, which the host reads exactly. A number to text works
//! from its first 15 significant digits, rounded half away from zero, which
//! is what Excel shows (it keeps 15).

use alloc::string::String;

const EXACT: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20,
    1e21, 1e22,
];

pub fn pow10(p: i32) -> f64 {
    let mut r = 1.0;
    let mut k = p.unsigned_abs();
    while k > 22 {
        r *= 1e22;
        k -= 22;
    }
    r *= EXACT[k as usize];
    if p < 0 {
        1.0 / r
    } else {
        r
    }
}

fn scale(m: f64, p: i32) -> f64 {
    // (Dividing by an exact power is closer than multiplying by an inexact one.)
    if p < 0 && p >= -22 {
        m / EXACT[(-p) as usize]
    } else if p < -22 {
        m / pow10(-p)
    } else {
        m * pow10(p)
    }
}

/// A decimal number as text (`-12.5`, `1.5E-3`, `.5`, `+3`), or `None`.
pub fn parse(s: &str) -> Option<f64> {
    let b = s.trim().as_bytes();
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
    let mut m: u64 = 0;
    let mut exp: i32 = 0;
    let mut digits = 0;
    let mut any = false;
    while i < b.len() && b[i].is_ascii_digit() {
        any = true;
        if digits < 19 {
            m = m * 10 + (b[i] - b'0') as u64;
            if m > 0 {
                digits += 1;
            }
        } else {
            exp += 1;
        }
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            any = true;
            if digits < 19 {
                m = m * 10 + (b[i] - b'0') as u64;
                if m > 0 {
                    digits += 1;
                }
                exp -= 1;
            }
            i += 1;
        }
    }
    if !any {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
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
        let mut e: i32 = 0;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            e = e.saturating_mul(10).saturating_add((b[i] - b'0') as i32);
            i += 1;
        }
        if i == start {
            return None;
        }
        exp = exp.saturating_add(if eneg { -e } else { e });
    }
    if i != b.len() {
        return None;
    }
    let v = if m == 0 { 0.0 } else { scale(m as f64, exp.clamp(-400, 400)) };
    Some(if neg { -v } else { v })
}

/// The text of a cell's number as JSON has it (`.5` is `0.5`, `+1` is `1`),
/// or `None` if it is not a finite number.
pub fn json_text(s: &str, out: &mut String) -> bool {
    let t = s.trim();
    let v = match parse(t) {
        Some(v) if v.is_finite() => v,
        _ => return false,
    };
    let _ = v;
    let t = t.strip_prefix('+').unwrap_or(t);
    let (sign, body) = match t.strip_prefix('-') {
        Some(b) => ("-", b),
        None => ("", t),
    };
    out.push_str(sign);
    let (mant, exp) = match body.find(['e', 'E']) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    let (w, f) = mant.split_once('.').unwrap_or((mant, ""));
    let w = w.trim_start_matches('0');
    out.push_str(if w.is_empty() { "0" } else { w });
    if !f.is_empty() {
        out.push('.');
        out.push_str(f);
    }
    if let Some(e) = exp {
        out.push('e');
        out.push_str(e.strip_prefix('+').unwrap_or(e));
    }
    true
}

/// `|v|` as 15 significant digits `m` and a power: `|v|` is about `m × 10^(e - 14)`.
fn digits(v: f64) -> (u64, i32) {
    let a = v.abs();
    if a == 0.0 || !a.is_finite() {
        return (0, 0);
    }
    let mut e = 0i32;
    let mut x = a;
    while x >= 1e22 {
        x /= 1e22;
        e += 22;
    }
    while x >= 10.0 {
        x /= 10.0;
        e += 1;
    }
    while x < 1e-22 {
        x *= 1e22;
        e -= 22;
    }
    while x < 1.0 {
        x *= 10.0;
        e -= 1;
    }
    let mut m = super::numfmt::round(scale(a, 14 - e)) as u64;
    if m >= 1_000_000_000_000_000 {
        m = (m + 5) / 10;
        e += 1;
    }
    if m < 100_000_000_000_000 {
        m *= 10;
        e -= 1;
    }
    (m, e)
}

/// `|v|` with `places` digits after the point, rounded half away from zero
/// (`fixed(2.345, 2)` is `2.35`), without a sign.
pub fn fixed(v: f64, places: usize) -> String {
    let (m, e) = digits(v);
    let mut out = String::new();
    if m == 0 {
        out.push('0');
        if places > 0 {
            out.push('.');
            for _ in 0..places {
                out.push('0');
            }
        }
        return out;
    }
    // The digits, with the point after the `e + 1`-th (which may be before them all).
    let mut ds: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
    let mut k = m;
    while k > 0 {
        ds.push((k % 10) as u8);
        k /= 10;
    }
    ds.reverse();
    // `ds` is 15 digits, worth d.dddd × 10^e. Whole digits: e + 1.
    let whole = e + 1;
    // Pad so the point falls inside or at the edge, then cut at `places` after the point.
    let mut lead = 0;
    if whole <= 0 {
        lead = (-whole + 1) as usize;
        let mut z = alloc::vec![0u8; lead];
        z.extend(&ds);
        ds = z;
    }
    let point = (whole + lead as i32) as usize;
    while ds.len() < point + places + 1 {
        ds.push(0);
    }
    let keep = point + places;
    let up = ds[keep] >= 5;
    ds.truncate(keep);
    if up {
        let mut i = keep;
        loop {
            if i == 0 {
                ds.insert(0, 1);
                break;
            }
            i -= 1;
            if ds[i] == 9 {
                ds[i] = 0;
            } else {
                ds[i] += 1;
                break;
            }
        }
    }
    let point = ds.len() - places;
    let w = &ds[..point];
    let first = w.iter().position(|&d| d != 0).unwrap_or(w.len());
    if first == w.len() {
        out.push('0');
    } else {
        for &d in &w[first..] {
            out.push((b'0' + d) as char);
        }
    }
    if places > 0 {
        out.push('.');
        for &d in &ds[point..] {
            out.push((b'0' + d) as char);
        }
    }
    out
}

/// `|v|` as a mantissa with `places` digits after the point and a power of
/// ten: `(1.23, 4)` for 12345 at two places.
pub fn sci(v: f64, places: usize) -> (String, i32) {
    let (m, e) = digits(v);
    if m == 0 {
        return (fixed(0.0, places), 0);
    }
    let mant = super::numfmt::trunc(m as f64) / 1e14;
    let s = fixed(mant, places);
    if s.starts_with("10") {
        return (fixed(mant / 10.0, places), e + 1);
    }
    (s, e)
}

/// A number worked out here (a date's serial number), as text: up to 15 significant digits.
pub fn text(v: f64, out: &mut String) {
    if !v.is_finite() {
        out.push('0');
        return;
    }
    if v < 0.0 {
        out.push('-');
    }
    let (m, e) = digits(v);
    if m == 0 {
        out.push('0');
        return;
    }
    if (-7..15).contains(&e) {
        let places = (14 - e).max(0) as usize;
        let mut s = fixed(v, places);
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        out.push_str(&s);
    } else {
        let (mut s, e) = sci(v, 14);
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        out.push_str(&s);
        out.push('e');
        let _ = core::fmt::Write::write_fmt(out, format_args!("{e}"));
    }
}
