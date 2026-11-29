//! A pull reader of XML, enough for the parts of a spreadsheet: tags, their
//! attributes and the text between, one at a time, with nothing kept. No DOM
//! is built: a sheet of a million cells is read in one pass, and what is not
//! wanted is skipped. Namespaces are dropped (`x:c` is `c`), as the parts of
//! a workbook use one vocabulary each; a DTD is skipped, never followed.

use alloc::string::String;

pub enum Ev<'a> {
    /// `<name attrs>`, or `<name attrs/>` when `empty`.
    Open {
        name: &'a [u8],
        attrs: &'a [u8],
        empty: bool,
    },
    Close(&'a [u8]),
    /// Text as it stands, entities and all (`unescape` reads it).
    Text(&'a [u8]),
    /// `<![CDATA[…]]>`: text with nothing to unescape.
    Raw(&'a [u8]),
}

pub struct Reader<'a> {
    d: &'a [u8],
    at: usize,
}

/// A name without its prefix: `x:sheetData` is `sheetData`.
pub fn local(name: &[u8]) -> &[u8] {
    match name.iter().position(|&b| b == b':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn find(d: &[u8], from: usize, what: &[u8]) -> Option<usize> {
    if what.is_empty() || d.len() < what.len() {
        return None;
    }
    let first = what[0];
    let mut i = from;
    while i + what.len() <= d.len() {
        match d[i..].iter().position(|&b| b == first) {
            Some(j) => {
                i += j;
                if i + what.len() <= d.len() && &d[i..i + what.len()] == what {
                    return Some(i);
                }
                i += 1;
            }
            None => return None,
        }
    }
    None
}

impl<'a> Reader<'a> {
    pub fn new(d: &'a [u8]) -> Reader<'a> {
        // A byte-order mark is not text.
        let at = if d.starts_with(&[0xef, 0xbb, 0xbf]) { 3 } else { 0 };
        Reader { d, at }
    }

    /// The next thing, or `None` at the end (or where the text stops making sense).
    pub fn next(&mut self) -> Option<Ev<'a>> {
        let d = self.d;
        loop {
            if self.at >= d.len() {
                return None;
            }
            if d[self.at] != b'<' {
                let end = d[self.at..].iter().position(|&b| b == b'<').map(|i| self.at + i).unwrap_or(d.len());
                let text = &d[self.at..end];
                self.at = end;
                return Some(Ev::Text(text));
            }
            let rest = &d[self.at..];
            if rest.starts_with(b"<?") {
                self.at = find(d, self.at, b"?>")? + 2;
                continue;
            }
            if rest.starts_with(b"<!--") {
                self.at = find(d, self.at, b"-->")? + 3;
                continue;
            }
            if rest.starts_with(b"<![CDATA[") {
                let end = find(d, self.at + 9, b"]]>")?;
                let text = &d[self.at + 9..end];
                self.at = end + 3;
                return Some(Ev::Raw(text));
            }
            if rest.starts_with(b"<!") {
                // A DOCTYPE, perhaps with an internal subset in brackets: skipped whole.
                let mut depth = 0i32;
                let mut i = self.at + 2;
                while i < d.len() {
                    match d[i] {
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        b'>' if depth <= 0 => break,
                        _ => {}
                    }
                    i += 1;
                }
                self.at = i + 1;
                continue;
            }
            if rest.starts_with(b"</") {
                let end = self.at + rest.iter().position(|&b| b == b'>')?;
                let name = trim(&d[self.at + 2..end]);
                self.at = end + 1;
                return Some(Ev::Close(local(name)));
            }
            // A start tag: its end is the first `>` outside quotes.
            let mut i = self.at + 1;
            let mut quote = 0u8;
            while i < d.len() {
                let b = d[i];
                if quote != 0 {
                    if b == quote {
                        quote = 0;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = b;
                } else if b == b'>' {
                    break;
                }
                i += 1;
            }
            if i >= d.len() {
                return None;
            }
            let empty = d[i - 1] == b'/';
            let inner = &d[self.at + 1..if empty { i - 1 } else { i }];
            let cut = inner.iter().position(|b| b.is_ascii_whitespace()).unwrap_or(inner.len());
            self.at = i + 1;
            return Some(Ev::Open { name: local(&inner[..cut]), attrs: &inner[cut..], empty });
        }
    }

    /// Skips to the end of the element just opened (not an empty one).
    pub fn skip(&mut self) {
        let mut depth = 1;
        while let Some(e) = self.next() {
            match e {
                Ev::Open { empty: false, .. } => depth += 1,
                Ev::Close(_) => {
                    depth -= 1;
                    if depth == 0 {
                        return;
                    }
                }
                _ => {}
            }
        }
    }

    /// The text inside the element just opened, to its end, with what is in
    /// elements under it (`<t>a<x/>b</t>` is `ab`) unless it is in an element
    /// named `but` (a run's phonetic reading, `rPh`, is not the text).
    pub fn text(&mut self, but: &[u8], ooxml: bool) -> String {
        let mut out = String::new();
        let mut depth = 1;
        let mut quiet = 0;
        while let Some(e) = self.next() {
            match e {
                Ev::Open { name, empty, .. } => {
                    if !empty {
                        depth += 1;
                        if quiet > 0 || name == but {
                            quiet += 1;
                        }
                    }
                }
                Ev::Close(_) => {
                    depth -= 1;
                    if quiet > 0 {
                        quiet -= 1;
                    }
                    if depth == 0 {
                        break;
                    }
                }
                Ev::Text(t) if quiet == 0 => unescape(t, &mut out, ooxml),
                Ev::Raw(t) if quiet == 0 => out.push_str(&String::from_utf8_lossy(t)),
                _ => {}
            }
        }
        out
    }
}

fn trim(s: &[u8]) -> &[u8] {
    let a = s.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(s.len());
    let b = s.iter().rposition(|b| !b.is_ascii_whitespace()).map(|i| i + 1).unwrap_or(a);
    &s[a..b.max(a)]
}

/// An attribute's value as it is written (entities not yet read), by its
/// local name: `r:id` is found as `id` too, but a name asked with its prefix
/// must match whole.
pub fn attr<'a>(attrs: &'a [u8], want: &[u8]) -> Option<&'a [u8]> {
    let mut i = 0;
    let d = attrs;
    while i < d.len() {
        while i < d.len() && (d[i].is_ascii_whitespace() || d[i] == b'/') {
            i += 1;
        }
        let start = i;
        while i < d.len() && d[i] != b'=' && !d[i].is_ascii_whitespace() {
            i += 1;
        }
        let name = &d[start..i];
        while i < d.len() && d[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= d.len() || d[i] != b'=' {
            return None;
        }
        i += 1;
        while i < d.len() && d[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= d.len() {
            return None;
        }
        let q = d[i];
        if q != b'"' && q != b'\'' {
            return None;
        }
        let vs = i + 1;
        let ve = vs + d[vs..].iter().position(|&b| b == q)?;
        i = ve + 1;
        let matches = if want.contains(&b':') { name == want } else { local(name) == want };
        if matches {
            return Some(&d[vs..ve]);
        }
    }
    None
}

/// An attribute's value as text.
pub fn attr_text(attrs: &[u8], want: &[u8]) -> Option<String> {
    attr(attrs, want).map(|v| {
        let mut s = String::new();
        unescape(v, &mut s, false);
        s
    })
}

/// An attribute's value as a whole number.
pub fn attr_num(attrs: &[u8], want: &[u8]) -> Option<u32> {
    let v = attr(attrs, want)?;
    let mut n: u32 = 0;
    if v.is_empty() {
        return None;
    }
    for &b in v {
        if !b.is_ascii_digit() {
            return None;
        }
        n = n.checked_mul(10)?.checked_add((b - b'0') as u32)?;
    }
    Some(n)
}

/// Whether an attribute says yes (`1` or `true`).
pub fn attr_yes(attrs: &[u8], want: &[u8]) -> bool {
    matches!(attr(attrs, want), Some(b"1") | Some(b"true"))
}

fn hex(b: u8) -> Option<u32> {
    match b {
        b'0'..=b'9' => Some((b - b'0') as u32),
        b'a'..=b'f' => Some((b - b'a' + 10) as u32),
        b'A'..=b'F' => Some((b - b'A' + 10) as u32),
        _ => None,
    }
}

/// Text with its entities read (`&amp;`, `&#233;`, `&#xe9;`), added to
/// `out`. With `ooxml`, also the spreadsheet's own escape, `_xHHHH_`: a
/// character XML cannot hold (`_x000D_` is a carriage return).
pub fn unescape(t: &[u8], out: &mut String, ooxml: bool) {
    let mut run = 0;
    let mut i = 0;
    let flush = |out: &mut String, from: usize, to: usize| {
        if from < to {
            out.push_str(&String::from_utf8_lossy(&t[from..to]));
        }
    };
    while i < t.len() {
        let b = t[i];
        if b == b'&' {
            if let Some(len) = t[i..].iter().take(12).position(|&c| c == b';') {
                let name = &t[i + 1..i + len];
                let c = match name {
                    b"lt" => Some('<'),
                    b"gt" => Some('>'),
                    b"amp" => Some('&'),
                    b"quot" => Some('"'),
                    b"apos" => Some('\''),
                    _ if name.first() == Some(&b'#') => {
                        let (digits, base) = if name.get(1) == Some(&b'x') || name.get(1) == Some(&b'X') {
                            (&name[2..], 16)
                        } else {
                            (&name[1..], 10)
                        };
                        let mut n: u32 = 0;
                        let mut ok = !digits.is_empty();
                        for &d in digits {
                            match hex(d).filter(|v| *v < base) {
                                Some(v) => n = n.saturating_mul(base).saturating_add(v),
                                None => ok = false,
                            }
                        }
                        if ok {
                            char::from_u32(n)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(c) = c {
                    flush(out, run, i);
                    out.push(c);
                    i += len + 1;
                    run = i;
                    continue;
                }
            }
        } else if ooxml && b == b'_' && i + 6 < t.len() && t[i + 1] == b'x' && t[i + 6] == b'_' {
            let mut n = 0u32;
            let mut ok = true;
            for &d in &t[i + 2..i + 6] {
                match hex(d) {
                    Some(v) => n = n * 16 + v,
                    None => ok = false,
                }
            }
            if ok {
                if let Some(c) = char::from_u32(n) {
                    flush(out, run, i);
                    out.push(c);
                    i += 7;
                    run = i;
                    continue;
                }
            }
        }
        i += 1;
    }
    flush(out, run, t.len());
}

/// Text written into XML: `<`, `>`, `&` and quotes as entities, and with
/// `ooxml` a character XML cannot hold as `_xHHHH_` (and a `_x` that would
/// read as one, so that it does not).
pub fn escape(s: &str, out: &mut String, ooxml: bool) {
    let b = s.as_bytes();
    for (i, c) in s.char_indices() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' => out.push(c),
            '\r' if ooxml => out.push_str("_x000D_"),
            '_' if ooxml
                && b.len() >= i + 7
                && b[i + 1] == b'x'
                && b[i + 6] == b'_'
                && b[i + 2..i + 6].iter().all(|d| hex(*d).is_some()) =>
            {
                out.push_str("_x005F_")
            }
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {
                if ooxml {
                    out.push_str(&alloc::format!("_x{:04X}_", c as u32));
                }
            }
            c => out.push(c),
        }
    }
}
