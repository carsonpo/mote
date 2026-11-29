//! Source maps (version 3): which `.mote` line each statement of the emitted JavaScript
//! came from.
//!
//! The emitter builds strings and keeps no output offsets. So it leaves a mark in the string
//! where a statement, a declaration or a node of markup begins (`at`), and the runtime's
//! assembly one where each part begins (`part`): a private-use character, what the mark says,
//! another private-use character. `strip` takes every mark out of the finished text, so what
//! ships is byte for byte what it was before marks existed, and says where each one stood:
//! a line and a column (in UTF-16 units, as a browser and Bun count them). `write` makes the
//! map's JSON of that.

use crate::ast::Pos;
use crate::parse::FILE_LINES;

const OPEN: char = '\u{E000}';
const SHUT: char = '\u{E001}';

/// A mark for a position in the program's sources.
pub fn at(pos: Pos) -> String {
    format!("{OPEN}{}:{}{SHUT}", pos.0, pos.1)
}

/// A mark for where a part of the runtime begins.
pub fn part(name: &str) -> String {
    format!("{OPEN}r{name}{SHUT}")
}

/// What a mark said, and where in the text without marks it stood (0-based line and column).
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub line: u32,
    pub col: u32,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Pos(Pos),
    Part(String),
}

/// The text with its marks taken out, and the marks.
pub fn strip(text: &str) -> (String, Vec<Seg>) {
    let mut out = String::with_capacity(text.len());
    let mut segs = Vec::new();
    let (mut line, mut col) = (0u32, 0u32);
    let mut rest = text;
    while let Some(i) = rest.find(OPEN) {
        let (before, after) = rest.split_at(i);
        for c in before.chars() {
            if c == '\n' {
                line += 1;
                col = 0;
            } else {
                col += c.len_utf16() as u32;
            }
        }
        out.push_str(before);
        let body = &after[OPEN.len_utf8()..];
        let what = body.find(SHUT).filter(|n| *n < 80).and_then(|n| {
            let said = &body[..n];
            let what = if let Some(name) = said.strip_prefix('r') {
                Some(What::Part(name.to_string()))
            } else {
                said.split_once(':').and_then(|(l, c)| Some(What::Pos((l.parse().ok()?, c.parse().ok()?))))
            };
            what.map(|w| (w, n))
        });
        match what {
            Some((w, n)) => {
                // (Two marks at one place: the later, inner one says more.)
                if segs.last().is_some_and(|s: &Seg| s.line == line && s.col == col) {
                    segs.pop();
                }
                segs.push(Seg { line, col, what: w });
                rest = &body[n + SHUT.len_utf8()..];
            }
            // (Not a mark after all: the character is the text's own.)
            None => {
                out.push(OPEN);
                col += 1;
                rest = body;
            }
        }
    }
    out.push_str(rest);
    (out, segs)
}

/// Where the runtime's parts are written: a part's name to its file (under `runtime/`) and line.
pub type Parts<'a> = &'a dyn Fn(&str) -> Option<(String, u32)>;

/// The map's JSON. `file` is what it maps (`main.js`, `index.html`); `shift` is where the text
/// the marks were in begins inside that file (a page's script inside its HTML); `name_of` names
/// a source file by its number; `content`, when given, is each source's text (for `mote dev`).
pub fn write(
    file: &str,
    segs: &[Seg],
    shift: (u32, u32),
    name_of: &dyn Fn(u32) -> String,
    parts: Parts,
    content: Option<&dyn Fn(u32) -> Option<String>>,
) -> String {
    let mut sources: Vec<String> = Vec::new();
    let mut numbers: Vec<Option<u32>> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut source = |name: String, number: Option<u32>| match sources.iter().position(|s| *s == name) {
        Some(i) => i,
        None => {
            sources.push(name);
            numbers.push(number);
            sources.len() - 1
        }
    };
    // Each segment: generated line and column, source, line and column (0-based), and a name.
    let mut rows: Vec<(u32, u32, usize, u32, u32, Option<usize>)> = Vec::new();
    for s in segs {
        let (line, col) = if s.line == 0 { (shift.0, shift.1 + s.col) } else { (shift.0 + s.line, s.col) };
        match &s.what {
            What::Pos(p) => {
                let f = p.0 / FILE_LINES;
                let i = source(name_of(f), Some(f));
                rows.push((line, col, i, (p.0 % FILE_LINES).saturating_sub(1), p.1.saturating_sub(1), None));
            }
            What::Part(name) => {
                let Some((rt, at)) = parts(name) else { continue };
                let i = source(format!("mote:runtime/{rt}"), None);
                let n = match names.iter().position(|x| x == name) {
                    Some(n) => n,
                    None => {
                        names.push(name.clone());
                        names.len() - 1
                    }
                };
                rows.push((line, col, i, at.saturating_sub(1), 0, Some(n)));
            }
        }
    }
    rows.sort_by_key(|r| (r.0, r.1));
    let mut m = String::new();
    let (mut gl, mut pc, mut ps, mut pl, mut pcol, mut pn) = (0u32, 0i64, 0i64, 0i64, 0i64, 0i64);
    let mut first = true;
    for (line, col, src, sl, sc, name) in rows {
        while gl < line {
            m.push(';');
            gl += 1;
            pc = 0;
            first = true;
        }
        if !first {
            m.push(',');
        }
        first = false;
        vlq(&mut m, col as i64 - pc);
        vlq(&mut m, src as i64 - ps);
        vlq(&mut m, sl as i64 - pl);
        vlq(&mut m, sc as i64 - pcol);
        (pc, ps, pl, pcol) = (col as i64, src as i64, sl as i64, sc as i64);
        if let Some(n) = name {
            vlq(&mut m, n as i64 - pn);
            pn = n as i64;
        }
    }
    let list = |xs: &[String]| xs.iter().map(|x| crate::diag::json_plain(x)).collect::<Vec<_>>().join(",");
    let mut json = format!(
        "{{\"version\":3,\"file\":{},\"sources\":[{}],\"names\":[{}],\"mappings\":\"{m}\"",
        crate::diag::json_plain(file),
        list(&sources),
        list(&names)
    );
    if let Some(content) = content {
        let all: Vec<String> = numbers
            .iter()
            .map(|n| n.and_then(content).map(|t| crate::diag::json_plain(&t)).unwrap_or("null".into()))
            .collect();
        json.push_str(&format!(",\"sourcesContent\":[{}]", all.join(",")));
    }
    json.push('}');
    json
}

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// A number as base-64 VLQ: the sign in the lowest bit, then five bits a digit, lowest first.
fn vlq(out: &mut String, n: i64) {
    let mut v = if n < 0 { ((-n) << 1) | 1 } else { n << 1 } as u64;
    loop {
        let mut digit = (v & 31) as usize;
        v >>= 5;
        if v > 0 {
            digit |= 32;
        }
        out.push(B64[digit] as char);
        if v == 0 {
            break;
        }
    }
}

/// The line and column (0-based) where `at` (a byte offset) stands in `text`, in UTF-16 units.
pub fn place(text: &str, at: usize) -> (u32, u32) {
    let before = &text[..at.min(text.len())];
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
    (line, before[start..].encode_utf16().count() as u32)
}

/// A map read back: each segment as (generated line, generated column, source, line, column),
/// all 0-based, and its name if it has one. For tests: what `write` made, decoded independently.
#[cfg(test)]
pub fn decode(json: &str) -> Vec<(u32, u32, String, u32, u32, Option<String>)> {
    fn strings(json: &str, key: &str) -> Vec<String> {
        let Some(i) = json.find(&format!("\"{key}\":[")) else { return Vec::new() };
        let body = &json[i + key.len() + 4..];
        let end = body.find(']').unwrap();
        body[..end].split(',').filter(|s| !s.is_empty()).map(|s| s.trim_matches('"').to_string()).collect()
    }
    let sources = strings(json, "sources");
    let names = strings(json, "names");
    let i = json.find("\"mappings\":\"").unwrap() + 12;
    let mappings = &json[i..i + json[i..].find('"').unwrap()];
    let mut out = Vec::new();
    let (mut s, mut l, mut c, mut n) = (0i64, 0i64, 0i64, 0i64);
    for (gl, line) in mappings.split(';').enumerate() {
        let mut gc = 0i64;
        for seg in line.split(',').filter(|x| !x.is_empty()) {
            let mut vals = Vec::new();
            let (mut v, mut shift) = (0i64, 0);
            for ch in seg.bytes() {
                let d = B64.iter().position(|b| *b == ch).unwrap() as i64;
                v += (d & 31) << shift;
                if d & 32 != 0 {
                    shift += 5;
                } else {
                    vals.push(if v & 1 == 1 { -(v >> 1) } else { v >> 1 });
                    v = 0;
                    shift = 0;
                }
            }
            gc += vals[0];
            s += vals[1];
            l += vals[2];
            c += vals[3];
            let name = vals.get(4).map(|d| {
                n += d;
                names[n as usize].clone()
            });
            out.push((gl as u32, gc as u32, sources[s as usize].clone(), l as u32, c as u32, name));
        }
    }
    out
}

/// The segment a generated place (0-based) falls in: the last at or before it on its line.
#[cfg(test)]
pub fn find(
    segs: &[(u32, u32, String, u32, u32, Option<String>)],
    line: u32,
    col: u32,
) -> Option<&(u32, u32, String, u32, u32, Option<String>)> {
    segs.iter().filter(|s| s.0 == line && s.1 <= col).last()
}
