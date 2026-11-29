//! Dates and number formats: what a cell's number means when its format is
//! a date's, and the text Excel shows for a number in a format.
//!
//! Dates are numbers of days. In the 1900 system day 1 is 1900-01-01 and
//! day 60 is 1900-02-29, a day that never was (Lotus 1-2-3 took 1900 for a
//! leap year and Excel kept it), so from day 61 (1900-03-01) on the count is
//! one more than the days since 1899-12-31. In the 1904 system (old Mac
//! workbooks, `date1904`) day 0 is 1904-01-01. The part after the point is
//! the time of day.
//!
//! Formats handled: General; digits with `0 # ?`, a point, thousands
//! commas and commas that divide by 1000; `%`; `E+`; fractions (`# ?/?`,
//! `?/8`); up to four sections (positive; negative; zero; text) and
//! conditions (`[>=100]`); colours (dropped: no colour in text); currency
//! (`[$€-407]` gives `€`); quoted and `\` literals; `_x` (a space) and `*x`
//! (dropped); dates and times (`y m d h s`, `AM/PM`, `A/P`, `[h]` `[m]` `[s]`
//! elapsed, `.000` of a second); `@`. Not handled, read as General or as
//! written: other calendars (`B2`), East Asian built-in formats (27 to 36,
//! 50 to 81), locale codes beyond the currency symbol, `[DBNum]`.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// `trunc`, `floor` and `round` of a float (`core` has none: they are `std`'s).
pub fn trunc(x: f64) -> f64 {
    if x.is_finite() && x.abs() < 4.5e15 {
        x as i64 as f64
    } else {
        x
    }
}

pub fn floor(x: f64) -> f64 {
    let t = trunc(x);
    if t > x {
        t - 1.0
    } else {
        t
    }
}

/// Half away from zero, as Excel rounds.
pub fn round(x: f64) -> f64 {
    if x < 0.0 {
        -floor(-x + 0.5)
    } else {
        floor(x + 0.5)
    }
}

/// The formats that have a number and no code in the file (ECMA-376 part 1, 18.8.30),
/// as Excel shows them in an English (US) system.
pub fn builtin(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 => "\"$\"#,##0_);(\"$\"#,##0)",
        6 => "\"$\"#,##0_);[Red](\"$\"#,##0)",
        7 => "\"$\"#,##0.00_);(\"$\"#,##0.00)",
        8 => "\"$\"#,##0.00_);[Red](\"$\"#,##0.00)",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "m/d/yyyy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yyyy h:mm",
        37 => "#,##0_);(#,##0)",
        38 => "#,##0_);[Red](#,##0)",
        39 => "#,##0.00_);(#,##0.00)",
        40 => "#,##0.00_);[Red](#,##0.00)",
        41 => "_(* #,##0_);_(* \\(#,##0\\);_(* \"-\"_);_(@_)",
        42 => "_(\"$\"* #,##0_);_(\"$\"* \\(#,##0\\);_(\"$\"* \"-\"_);_(@_)",
        43 => "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)",
        44 => "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

/// Whether a format shows a date or a time: a `y m d h s` outside quotes,
/// brackets (bar the elapsed `[h]`) and escapes, in its first section.
pub fn is_date(code: &str) -> bool {
    let b = code.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b';' => return false,
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += 1;
                }
            }
            b'\\' | b'_' | b'*' => i += 1,
            b'[' => {
                let end = b[i..].iter().position(|&c| c == b']').map(|e| i + e).unwrap_or(b.len());
                let inner = &b[i + 1..end];
                // (`[h]:mm` is a length of time, not a moment: read as the number it is.)
                if !inner.is_empty() && inner.iter().all(|c| matches!(c.to_ascii_lowercase(), b'h' | b'm' | b's')) {
                    return false;
                }
                i = end;
            }
            c if matches!(c.to_ascii_lowercase(), b'y' | b'm' | b'd' | b'h' | b's') => {
                // (`General` has no date in it, though it has an `e` and an `l`.)
                if b[i..].len() >= 7 && b[i..i + 7].eq_ignore_ascii_case(b"general") {
                    i += 7;
                    continue;
                }
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Whether a date format shows a time of day and no day (`h:mm AM/PM`).
pub fn time_only(code: &str) -> bool {
    let secs = sections(code);
    !secs[0].toks.iter().any(|t| matches!(t, Tok::Date(b'y' | b'm' | b'd', _)))
}

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The date of a count of days since 1970-01-01.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// A date and a time of day, as a cell's number means them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct When {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    /// Milliseconds into the day.
    pub ms: u32,
    /// 0 Sunday to 6 Saturday.
    pub weekday: u32,
}

/// The date and time a serial number is, or `None` outside the days a
/// workbook can hold (before its first, after 9999-12-31).
pub fn when(serial: f64, d1904: bool) -> Option<When> {
    if !serial.is_finite() || serial < 0.0 || serial >= 2958466.0 {
        return None;
    }
    let mut whole = floor(serial) as i64;
    let mut ms = round((serial - floor(serial)) * 86_400_000.0) as i64;
    if ms >= 86_400_000 {
        ms -= 86_400_000;
        whole += 1;
    }
    let ms = ms as u32;
    if d1904 {
        let z = days_from_civil(1904, 1, 1) + whole;
        let (year, month, day) = civil_from_days(z);
        return Some(When { year, month, day, ms, weekday: ((z % 7 + 11) % 7) as u32 });
    }
    // The day that never was: Excel says it is a Wednesday, after Tuesday the 28th.
    if whole == 60 {
        return Some(When { year: 1900, month: 2, day: 29, ms, weekday: 3 });
    }
    let z = if whole < 60 { days_from_civil(1899, 12, 31) + whole } else { days_from_civil(1899, 12, 30) + whole };
    let (year, month, day) = civil_from_days(z);
    // (1970-01-01 was a Thursday. Before the day that never was, Excel's weekdays are a day
    // behind the calendar's: it takes 1900-01-01, a Monday, for a Sunday.)
    let weekday = ((z % 7 + 11) % 7) as u32;
    Some(When { year, month, day, ms, weekday: if whole < 60 { (weekday + 6) % 7 } else { weekday } })
}

/// A serial number of the 1900 system for a moment, in milliseconds since
/// 1970 (read as the clock in UTC). Before 1900-03-01 the count has the
/// missing day in it too.
pub fn serial_of(ms: f64) -> f64 {
    let days = ms / 86_400_000.0;
    let s = days + 25569.0;
    if s < 61.0 {
        s - 1.0
    } else {
        s
    }
}

/// `2026-11-12`, or `2026-11-12T14:22:05` with a time, or `…05.250` with
/// part of a second; with `time_only`, `14:22:05` (a time and no day).
pub fn stamp(w: When, time_only: bool, out: &mut String) {
    let (h, m, s, ms) = (w.ms / 3_600_000, w.ms / 60_000 % 60, w.ms / 1000 % 60, w.ms % 1000);
    if !time_only {
        let _ = write!(out, "{:04}-{:02}-{:02}", w.year, w.month, w.day);
        if w.ms == 0 {
            return;
        }
        out.push('T');
    }
    let _ = write!(out, "{h:02}:{m:02}:{s:02}");
    if ms != 0 {
        let _ = write!(out, ".{ms:03}");
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Lit(String),
    /// A digit's place: `0`, `#` or `?`.
    Digit(u8),
    Point,
    Comma,
    Percent,
    /// `E+` or `E-`.
    Exp(bool),
    Slash,
    At,
    /// A part of a date: its letter (`y m d h n s`, `n` a minute) and how many.
    Date(u8, usize),
    /// `[h]`, `[m]`, `[s]`: all the hours (or minutes, seconds), not those of a day.
    Elapsed(u8, usize),
    /// `.0`, `.00`, `.000` after seconds.
    Sub(usize),
    /// `AM/PM` (true) or `A/P`, and whether it was written in small letters.
    AmPm(bool, bool),
}

struct Section {
    toks: Vec<Tok>,
    cond: Option<(u8, f64)>,
    date: bool,
}

fn sections(code: &str) -> Vec<Section> {
    let mut out = Vec::new();
    let c: Vec<char> = code.chars().collect();
    let mut i = 0;
    let mut toks: Vec<Tok> = Vec::new();
    let mut cond = None;
    let lit = |toks: &mut Vec<Tok>, s: &str| {
        if let Some(Tok::Lit(l)) = toks.last_mut() {
            l.push_str(s);
        } else {
            toks.push(Tok::Lit(s.into()));
        }
    };
    while i < c.len() {
        let ch = c[i];
        let lower = ch.to_ascii_lowercase();
        let run = |at: usize, of: char| c[at..].iter().take_while(|x| x.to_ascii_lowercase() == of).count();
        match ch {
            ';' => {
                out.push(Section {
                    date: toks.iter().any(|t| matches!(t, Tok::Date(..) | Tok::Elapsed(..))),
                    toks,
                    cond,
                });
                toks = Vec::new();
                cond = None;
                i += 1;
            }
            '"' => {
                let end = c[i + 1..].iter().position(|&x| x == '"').map(|e| i + 1 + e).unwrap_or(c.len());
                let s: String = c[i + 1..end].iter().collect();
                lit(&mut toks, &s);
                i = end + 1;
            }
            '\\' => {
                if let Some(&n) = c.get(i + 1) {
                    lit(&mut toks, n.encode_utf8(&mut [0; 4]));
                }
                i += 2;
            }
            '_' => {
                lit(&mut toks, " ");
                i += 2;
            }
            '*' => i += 2,
            '[' => {
                let end = c[i..].iter().position(|&x| x == ']').map(|e| i + e).unwrap_or(c.len());
                let inner: String = c[i + 1..end].iter().collect();
                let low = inner.to_ascii_lowercase();
                if !low.is_empty() && low.chars().all(|x| x == 'h') {
                    toks.push(Tok::Elapsed(b'h', low.len()));
                } else if !low.is_empty() && low.chars().all(|x| x == 'm') {
                    toks.push(Tok::Elapsed(b'n', low.len()));
                } else if !low.is_empty() && low.chars().all(|x| x == 's') {
                    toks.push(Tok::Elapsed(b's', low.len()));
                } else if let Some(cur) = inner.strip_prefix('$') {
                    let sym = cur.split('-').next().unwrap_or("");
                    lit(&mut toks, sym);
                } else if let Some(first) = inner.chars().next().filter(|x| matches!(x, '<' | '>' | '=')) {
                    let rest = &inner[first.len_utf8()..];
                    let (op, rest) = match (first, rest.chars().next()) {
                        ('<', Some('=')) => (b'l', &rest[1..]),
                        ('>', Some('=')) => (b'g', &rest[1..]),
                        ('<', Some('>')) => (b'!', &rest[1..]),
                        ('<', _) => (b'<', rest),
                        ('>', _) => (b'>', rest),
                        _ => (b'=', rest),
                    };
                    if let Some(n) = super::dec::parse(rest) {
                        cond = Some((op, n));
                    }
                }
                // (A colour, `[Red]` or `[Color 10]`, and anything else in brackets: no text.)
                i = end + 1;
            }
            '0' | '#' | '?' => {
                toks.push(Tok::Digit(ch as u8));
                i += 1;
            }
            '.' => {
                // After seconds, `.00` is part of a second.
                let after_s = toks
                    .iter()
                    .rev()
                    .find(|t| !matches!(t, Tok::Lit(_)))
                    .is_some_and(|t| matches!(t, Tok::Date(b's', _) | Tok::Elapsed(b's', _)));
                let zeros = c[i + 1..].iter().take_while(|&&x| x == '0').count();
                if after_s && zeros > 0 {
                    toks.push(Tok::Sub(zeros));
                    i += 1 + zeros;
                } else {
                    toks.push(Tok::Point);
                    i += 1;
                }
            }
            ',' => {
                toks.push(Tok::Comma);
                i += 1;
            }
            '%' => {
                toks.push(Tok::Percent);
                lit(&mut toks, "");
                i += 1;
            }
            '/' if toks.iter().any(|t| matches!(t, Tok::Digit(_)))
                && !toks.iter().any(|t| matches!(t, Tok::Date(..))) =>
            {
                toks.push(Tok::Slash);
                i += 1;
            }
            '@' => {
                toks.push(Tok::At);
                i += 1;
            }
            'E' | 'e' if matches!(c.get(i + 1), Some('+') | Some('-')) => {
                toks.push(Tok::Exp(c[i + 1] == '+'));
                i += 2;
            }
            _ if c[i..].iter().take(5).collect::<String>().eq_ignore_ascii_case("am/pm") => {
                toks.push(Tok::AmPm(true, ch == 'a'));
                i += 5;
            }
            _ if c[i..].iter().take(3).collect::<String>().eq_ignore_ascii_case("a/p") => {
                toks.push(Tok::AmPm(false, ch == 'a'));
                i += 3;
            }
            _ if c[i..].iter().take(7).collect::<String>().eq_ignore_ascii_case("general") => {
                toks.push(Tok::Lit("\u{0}G".into()));
                toks.push(Tok::Lit(String::new()));
                i += 7;
            }
            _ if matches!(lower, 'y' | 'm' | 'd' | 'h' | 's' | 'e') => {
                let n = run(i, lower);
                let letter = if lower == 'e' { b'y' } else { lower as u8 };
                toks.push(Tok::Date(letter, if lower == 'e' { 4 } else { n }));
                i += n;
            }
            _ => {
                lit(&mut toks, ch.encode_utf8(&mut [0; 4]));
                i += 1;
            }
        }
    }
    out.push(Section { date: toks.iter().any(|t| matches!(t, Tok::Date(..) | Tok::Elapsed(..))), toks, cond });
    // An `m` is a minute after an hour or before a second, else a month.
    for s in &mut out {
        let n = s.toks.len();
        for i in 0..n {
            if let Tok::Date(b'm', k) = s.toks[i] {
                if k > 2 {
                    continue;
                }
                let before = s.toks[..i].iter().rev().find(|t| matches!(t, Tok::Date(..) | Tok::Elapsed(..)));
                let after = s.toks[i + 1..].iter().find(|t| matches!(t, Tok::Date(..) | Tok::Elapsed(..)));
                let minute = matches!(before, Some(Tok::Date(b'h', _)) | Some(Tok::Elapsed(b'h', _)))
                    || matches!(after, Some(Tok::Date(b's', _)) | Some(Tok::Elapsed(b's', _)));
                if minute {
                    s.toks[i] = Tok::Date(b'n', k);
                }
            }
        }
    }
    out
}

/// Excel's General: up to eleven characters, then a power of ten.
pub fn general(v: f64, out: &mut String) {
    if v == 0.0 || !v.is_finite() {
        out.push('0');
        return;
    }
    let a = v.abs();
    if (1e-9..1e11).contains(&a) {
        for d in (0..=10).rev() {
            let mut s = super::dec::fixed(a, d);
            if s.contains('.') {
                while s.ends_with('0') {
                    s.pop();
                }
                if s.ends_with('.') {
                    s.pop();
                }
            }
            if s.len() <= 11 || d == 0 {
                if s != "0" {
                    if v < 0.0 {
                        out.push('-');
                    }
                    out.push_str(&s);
                    return;
                }
                break;
            }
        }
    }
    // A power of ten, with as many digits as fit: 1.23457E+11.
    let (mut m, e) = super::dec::sci(a, 5);
    if m.contains('.') {
        while m.ends_with('0') {
            m.pop();
        }
        if m.ends_with('.') {
            m.pop();
        }
    }
    if v < 0.0 {
        out.push('-');
    }
    let _ = write!(out, "{m}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
}

fn pick(secs: &[Section], v: f64) -> (usize, bool) {
    // With conditions, the first section whose condition holds; the one after
    // the conditional ones takes the rest.
    if secs.iter().any(|s| s.cond.is_some()) {
        for (i, s) in secs.iter().enumerate() {
            let hold = match s.cond {
                Some((b'<', n)) => v < n,
                Some((b'>', n)) => v > n,
                Some((b'l', n)) => v <= n,
                Some((b'g', n)) => v >= n,
                Some((b'!', n)) => v != n,
                Some((_, n)) => v == n,
                None => !secs[i].toks.iter().any(|t| matches!(t, Tok::At)),
            };
            if hold {
                return (i, false);
            }
        }
        return (0, false);
    }
    // Numbers have up to three sections (the fourth is for text).
    let nums = secs.iter().filter(|s| !s.toks.iter().any(|t| matches!(t, Tok::At))).count().max(1);
    if v < 0.0 && nums >= 2 {
        (1, true)
    } else if v == 0.0 && nums >= 3 {
        (2, false)
    } else {
        (0, false)
    }
}

/// The text a number shows in a format.
pub fn format(v: f64, code: &str, d1904: bool) -> String {
    let mut out = String::new();
    let secs = sections(code);
    let (i, abs) = pick(&secs, v);
    let s = &secs[i.min(secs.len() - 1)];
    let v = if abs { v.abs() } else { v };
    if s.toks.iter().any(|t| matches!(t, Tok::Lit(l) if l == "\u{0}G")) || s.toks.is_empty() {
        // General, perhaps with words around it.
        for t in &s.toks {
            match t {
                Tok::Lit(l) if l == "\u{0}G" => general(v, &mut out),
                Tok::Lit(l) => out.push_str(l),
                _ => {}
            }
        }
        if s.toks.is_empty() {
            general(v, &mut out);
        }
        return out;
    }
    if s.date {
        match when(v, d1904) {
            Some(w) => date(&s.toks, v, w, &mut out),
            None => out.push_str("########"),
        }
        return out;
    }
    number(&s.toks, v, &mut out);
    out
}

/// The text a text cell shows in a format: its fourth section, or one with `@`.
pub fn format_text(t: &str, code: &str) -> String {
    let secs = sections(code);
    let Some(s) = secs.iter().find(|s| s.toks.iter().any(|t| matches!(t, Tok::At))) else { return t.into() };
    let mut out = String::new();
    for k in &s.toks {
        match k {
            Tok::At => out.push_str(t),
            Tok::Lit(l) => out.push_str(l),
            _ => {}
        }
    }
    out
}

fn date(toks: &[Tok], v: f64, w: When, out: &mut String) {
    let sub = toks.iter().find_map(|t| if let Tok::Sub(n) = t { Some(*n) } else { None }).unwrap_or(0);
    // Shown to the second (or to the part of one written), rounded there.
    let step = [1000u32, 100, 10, 1][sub.min(3)];
    let mut w = w;
    let mut ms = (w.ms + step / 2) / step * step;
    if ms >= 86_400_000 {
        ms -= 86_400_000;
        if let Some(n) = when(floor(v) + 1.0, false) {
            w = When { ms, ..n };
        }
    }
    w.ms = ms;
    let ampm = toks.iter().any(|t| matches!(t, Tok::AmPm(..)));
    let total_ms = floor(v * 86_400_000.0 + step as f64 / 2.0);
    let pad = |out: &mut String, n: i64, k: usize| {
        let _ = write!(out, "{:0width$}", n, width = k.min(2));
    };
    for t in toks {
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::Date(b'y', k) => {
                if *k <= 2 {
                    let _ = write!(out, "{:02}", w.year.rem_euclid(100));
                } else {
                    let _ = write!(out, "{:04}", w.year);
                }
            }
            Tok::Date(b'm', k) => match k {
                1 | 2 => pad(out, w.month as i64, *k),
                3 => out.push_str(&MONTHS[w.month as usize - 1][..3]),
                4 => out.push_str(MONTHS[w.month as usize - 1]),
                _ => out.push_str(&MONTHS[w.month as usize - 1][..1]),
            },
            Tok::Date(b'd', k) => match k {
                1 | 2 => pad(out, w.day as i64, *k),
                3 => out.push_str(&DAYS[w.weekday as usize][..3]),
                _ => out.push_str(DAYS[w.weekday as usize]),
            },
            Tok::Date(b'h', k) => {
                let mut h = (w.ms / 3_600_000) as i64;
                if ampm {
                    h %= 12;
                    if h == 0 {
                        h = 12;
                    }
                }
                pad(out, h, *k);
            }
            Tok::Date(b'n', k) => pad(out, (w.ms / 60_000 % 60) as i64, *k),
            Tok::Date(b's', k) => pad(out, (w.ms / 1000 % 60) as i64, *k),
            Tok::Date(_, _) => {}
            Tok::Elapsed(u, k) => {
                let n = floor(match u {
                    b'h' => total_ms / 3_600_000.0,
                    b'n' => total_ms / 60_000.0,
                    _ => total_ms / 1000.0,
                }) as i64;
                let _ = write!(out, "{:0width$}", n, width = *k);
            }
            Tok::Sub(n) => {
                let _ = write!(out, ".{:03}", w.ms % 1000);
                out.truncate(out.len() - (3 - n.min(&3)));
            }
            Tok::AmPm(long, small) => {
                let pm = w.ms >= 43_200_000;
                let s = match (long, pm) {
                    (true, false) => "AM",
                    (true, true) => "PM",
                    (false, false) => "A",
                    (false, true) => "P",
                };
                if *small {
                    out.push_str(&s.to_ascii_lowercase());
                } else {
                    out.push_str(s);
                }
            }
            // (In a date these are what they look like.)
            Tok::Comma => out.push(','),
            Tok::Point => out.push('.'),
            Tok::Percent => out.push('%'),
            Tok::Slash => out.push('/'),
            Tok::Digit(_) | Tok::Exp(_) | Tok::At => {}
        }
    }
}

/// Puts `digits` (the whole part, most significant first) into the places
/// `places` (`0`, `#`, `?`), right to left, the first place taking whatever
/// is left over; with `group`, a comma between each three. Each place's
/// text, in order.
fn fill_whole(digits: &[u8], places: &[u8], group: bool) -> Vec<String> {
    let mut out = alloc::vec![String::new(); places.len()];
    let mut di = digits.len();
    let mut k = 0usize; // digits written so far, for the commas
    let push = |s: &mut String, c: char, k: &mut usize, real: bool| {
        if group && real && *k > 0 && *k % 3 == 0 {
            s.insert(0, ',');
        }
        s.insert(0, c);
        if real {
            *k += 1;
        }
    };
    for pi in (0..places.len()).rev() {
        let mut s = String::new();
        if di > 0 {
            di -= 1;
            push(&mut s, digits[di] as char, &mut k, true);
        } else {
            match places[pi] {
                b'0' => push(&mut s, '0', &mut k, true),
                b'?' => s.insert(0, ' '),
                _ => {}
            }
        }
        if pi == 0 {
            while di > 0 {
                di -= 1;
                push(&mut s, digits[di] as char, &mut k, true);
            }
        }
        out[pi] = s;
    }
    out
}

fn number(toks: &[Tok], v: f64, out: &mut String) {
    let neg = v < 0.0;
    let mut a = v.abs();
    // Where the number's parts are: the whole part's places, the point, the fraction's.
    let point = toks.iter().position(|t| *t == Tok::Point);
    let exp = toks.iter().position(|t| matches!(t, Tok::Exp(_)));
    let slash = toks.iter().position(|t| *t == Tok::Slash);
    let percent = toks.iter().filter(|t| **t == Tok::Percent).count();
    for _ in 0..percent {
        a *= 100.0;
    }
    let mantissa_end = exp.unwrap_or(toks.len());
    let whole_end = point.unwrap_or(mantissa_end);
    // A comma right after the last whole place (before the point or the end) divides by 1000;
    // one between places groups the thousands.
    let digit_at: Vec<usize> = (0..whole_end).filter(|&i| matches!(toks[i], Tok::Digit(_))).collect();
    let (first_d, last_d) = (digit_at.first().copied(), digit_at.last().copied());
    let mut group = false;
    if let (Some(f), Some(l)) = (first_d, last_d) {
        group = toks[f..l].iter().any(|t| *t == Tok::Comma);
    }
    // Commas right after the number's last place (`0,` or `0.0,,`) divide it by a thousand each.
    if let Some(last) = (0..mantissa_end).rev().find(|&i| matches!(toks[i], Tok::Digit(_))) {
        let mut j = last + 1;
        while j < mantissa_end && toks[j] == Tok::Comma {
            a /= 1000.0;
            j += 1;
        }
    }
    if let Some(si) = slash {
        fraction(toks, si, a, neg, out);
        return;
    }
    let frac_places: Vec<u8> = match point {
        Some(p) => toks[p + 1..mantissa_end]
            .iter()
            .filter_map(|t| if let Tok::Digit(d) = t { Some(*d) } else { None })
            .collect(),
        None => Vec::new(),
    };
    let mut e10 = 0i32;
    if let Some(ei) = exp {
        // Engineering-style formats (`##0.0E+0`) keep the power a multiple of the whole places.
        let whole_places = digit_at.len().max(1) as i32;
        if a != 0.0 {
            let mut p = libm_floor_log10(a);
            if whole_places > 1 && toks[..whole_end].iter().any(|t| *t == Tok::Digit(b'#')) {
                p = p.div_euclid(whole_places) * whole_places;
            } else {
                p -= digit_at.iter().filter(|&&i| toks[i] == Tok::Digit(b'0')).count().max(1) as i32 - 1;
            }
            e10 = p;
            a /= pow10(p);
        }
        let _ = ei;
    }
    let mut s = super::dec::fixed(a, frac_places.len());
    // (Rounding may carry into a new power of ten: 9.99 at one place is 10.0.)
    if exp.is_some() && a != 0.0 {
        let whole: f64 = super::dec::parse(&s).unwrap_or(a);
        if whole >= pow10(digit_at.len().max(1) as i32) {
            e10 += 1;
            a /= 10.0;
            s = super::dec::fixed(a, frac_places.len());
        }
    }
    let (w, f) = s.split_once('.').unwrap_or((&s, ""));
    let w = w.trim_start_matches('0');
    let places: Vec<u8> = digit_at.iter().map(|&i| if let Tok::Digit(d) = toks[i] { d } else { b'#' }).collect();
    let whole_texts = fill_whole(w.as_bytes(), &places, group);
    // The fraction: digits left to right; a `#` at the end shows no zero, a `?` a space.
    let mut frac: Vec<String> = Vec::new();
    let fb = f.as_bytes();
    let last_real = fb.iter().rposition(|&c| c != b'0');
    for (i, &p) in frac_places.iter().enumerate() {
        let d = fb.get(i).copied().unwrap_or(b'0');
        let trailing = last_real.is_none_or(|l| i > l);
        frac.push(match (p, trailing) {
            (b'#', true) => String::new(),
            (b'?', true) => " ".into(),
            _ => (d as char).into(),
        });
    }
    let shows_digits = !whole_texts.iter().all(|s| s.trim().is_empty()) || frac.iter().any(|s| !s.trim().is_empty());
    let zero = !s.bytes().any(|c| c.is_ascii_digit() && c != b'0');
    if neg && !zero && (shows_digits || !frac.is_empty()) {
        out.push('-');
    }
    let (mut wi, mut fi) = (0, 0);
    let mut in_frac = false;
    for (i, t) in toks.iter().enumerate() {
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::Digit(_) if i < whole_end => {
                if let Some(t) = whole_texts.get(wi) {
                    out.push_str(t);
                }
                wi += 1;
            }
            Tok::Digit(_) if i < mantissa_end && in_frac => {
                if let Some(t) = frac.get(fi) {
                    out.push_str(t);
                }
                fi += 1;
            }
            Tok::Point => {
                out.push('.');
                in_frac = true;
            }
            Tok::Percent => out.push('%'),
            Tok::Exp(plus) => {
                out.push('E');
                if e10 < 0 {
                    out.push('-');
                } else if *plus {
                    out.push('+');
                }
                let places: Vec<u8> =
                    toks[i + 1..].iter().filter_map(|t| if let Tok::Digit(d) = t { Some(*d) } else { None }).collect();
                let mut d = String::new();
                let _ = write!(d, "{}", e10.abs());
                let texts = fill_whole(d.as_bytes(), &places, false);
                out.push_str(&texts.concat());
                // (The power's places are written here; those tokens are passed over below.)
                for t in &toks[i + 1..] {
                    if let Tok::Lit(l) = t {
                        out.push_str(l);
                    }
                }
                return;
            }
            _ => {}
        }
    }
}

fn pow10(p: i32) -> f64 {
    let mut r = 1.0;
    if p >= 0 {
        for _ in 0..p {
            r *= 10.0;
        }
    } else {
        for _ in 0..-p {
            r /= 10.0;
        }
    }
    r
}

fn libm_floor_log10(a: f64) -> i32 {
    let mut p = 0;
    let mut x = a;
    while x >= 10.0 {
        x /= 10.0;
        p += 1;
    }
    while x < 1.0 {
        x *= 10.0;
        p -= 1;
    }
    p
}

/// `# ?/?`, `# ??/??`, `?/8`: a whole number (if there is a place for one)
/// and the nearest fraction with a denominator of that many digits, or that
/// denominator.
fn fraction(toks: &[Tok], slash: usize, a: f64, neg: bool, out: &mut String) {
    // The numerator's places are the digits just before the slash; places before them,
    // across a literal, are the whole number's.
    let mut num_start = slash;
    while num_start > 0 && matches!(toks[num_start - 1], Tok::Digit(_)) {
        num_start -= 1;
    }
    let has_whole = toks[..num_start].iter().any(|t| matches!(t, Tok::Digit(_)));
    let after: Vec<&Tok> = toks[slash + 1..].iter().collect();
    let den_places = after.iter().take_while(|t| matches!(t, Tok::Digit(_))).count();
    let fixed: Option<u64> = match after.first() {
        Some(Tok::Lit(l)) => l.trim().parse().ok(),
        _ => None,
    };
    let (whole, rest) = if has_whole { (floor(a), a - floor(a)) } else { (0.0, a) };
    let (mut n, d) = match fixed {
        Some(d) if d > 0 => ((round(rest * d as f64)) as u64, d),
        _ => best(rest, pow10(den_places.max(1) as i32) as u64 - 1),
    };
    let mut whole = whole as u64;
    if has_whole && n == d {
        whole += 1;
        n = 0;
    }
    if neg && (whole > 0 || n > 0) {
        out.push('-');
    }
    for t in &toks[..num_start] {
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::Digit(_) => {}
            _ => {}
        }
        if matches!(t, Tok::Digit(_)) && !out.ends_with(|c: char| c.is_ascii_digit()) {
            if whole > 0 || n == 0 {
                let _ = write!(out, "{whole}");
            }
        }
    }
    if n == 0 && has_whole {
        // (A whole number shows no `0/1`.)
        return;
    }
    let _ = write!(out, "{n}/{d}");
    if let Some(Tok::Lit(_)) = after.first() {
        if fixed.is_none() {
            for t in &after {
                if let Tok::Lit(l) = t {
                    out.push_str(l);
                }
            }
        }
    }
}

/// The fraction nearest `x` (0 to 1) whose denominator is at most `max`.
fn best(x: f64, max: u64) -> (u64, u64) {
    let (mut bn, mut bd, mut be) = (0u64, 1u64, x);
    for d in 1..=max.max(1) {
        let n = round(x * d as f64) as u64;
        let e = (x - n as f64 / d as f64).abs();
        if e < be - 1e-12 {
            (bn, bd, be) = (n, d, e);
        }
    }
    (bn, bd)
}
