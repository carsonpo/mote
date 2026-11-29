//! Reading an OpenDocument spreadsheet (`.ods`, OASIS ODF 1.2 part 1, 9):
//! `content.xml`'s tables, row by row, into the same JSON as a workbook's
//! (`read.rs`). A cell keeps its value (`office:value`, `office:date-value`
//! …) and the text it shows (`text:p`), so `shown` needs no formats here.
//!
//! Not read: which sheets, rows and columns are hidden (that is in styles),
//! and formats' codes (`format` is ""). Rows and cells said to repeat
//! (`number-rows-repeated`, a thousand blank columns at a row's end) are
//! written out only up to the last that has something in it.

use super::json;
use super::pkg::{Error, Package};
use super::read::{col_name, Mode};
use super::xml::{attr_num, attr_text, unescape, Ev, Reader};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// A cell: its kind (`n` number, `s` text, `b` bool, `d` date, `t` time, `e` error, `_` blank),
/// its value as written, the text it shows, its formula.
struct Cell {
    kind: u8,
    value: String,
    text: String,
    formula: Option<String>,
}

/// `PT14H30M05S` (a time) as `14:30:05`.
fn duration(v: &str) -> String {
    let mut h = 0u64;
    let mut m = 0u64;
    let mut s = String::new();
    let mut n = String::new();
    for c in v.trim_start_matches('-').trim_start_matches('P').chars() {
        match c {
            '0'..='9' | '.' => n.push(c),
            'D' => {
                h += n.parse::<u64>().unwrap_or(0) * 24;
                n.clear();
            }
            'H' => {
                h += n.parse::<u64>().unwrap_or(0);
                n.clear();
            }
            'M' => {
                m = n.parse().unwrap_or(0);
                n.clear();
            }
            'S' => {
                s = core::mem::take(&mut n);
            }
            _ => n.clear(),
        }
    }
    let (whole, part) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = alloc::format!("{h:02}:{m:02}:{:02}", whole.parse::<u64>().unwrap_or(0));
    let part = part.trim_end_matches('0');
    if !part.is_empty() {
        out.push('.');
        out.push_str(&part[..part.len().min(3)]);
    }
    out
}

/// The text of a `text:p`: spaces said by count (`text:s`), tabs, line breaks, spans.
fn paragraph(r: &mut Reader, out: &mut String) {
    let mut depth = 1;
    while let Some(e) = r.next() {
        match e {
            Ev::Open { name, attrs, empty } => {
                match name {
                    b"s" => {
                        for _ in 0..attr_num(attrs, b"c").unwrap_or(1).min(1000) {
                            out.push(' ');
                        }
                    }
                    b"tab" => out.push('\t'),
                    b"line-break" => out.push('\n'),
                    _ => {}
                }
                if !empty {
                    // (A note on a cell is not its text.)
                    if name == b"annotation" {
                        r.skip();
                    } else {
                        depth += 1;
                    }
                }
            }
            Ev::Close(_) => {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
            Ev::Text(t) => unescape(t, out, false),
            Ev::Raw(t) => out.push_str(&String::from_utf8_lossy(t)),
        }
    }
}

/// A formula as OpenFormula writes its references (`[.A1]`, `[Sheet2.B2:.C3]`) as Excel does
/// (`A1`, `Sheet2!B2:C3`). Text in quotes is left as it is.
fn of_formula(f: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut in_ref = false;
    for c in f.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                out.push(c);
            }
            '[' if !quoted => in_ref = true,
            ']' if !quoted && in_ref => in_ref = false,
            '.' if in_ref => {
                // `.A1` is on this sheet; `Sheet2.A1` on that one; `:.B2` the range's end.
                if !(out.is_empty()
                    || out.ends_with(|x: char| !(x.is_alphanumeric() || x == '_' || x == '\'' || x == '$')))
                {
                    out.push('!');
                }
            }
            c => out.push(c),
        }
    }
    out
}

fn cell(r: &mut Reader, attrs: &[u8], empty: bool) -> Cell {
    let ty = attr_text(attrs, b"value-type").unwrap_or_default();
    let mut c = Cell { kind: b'_', value: String::new(), text: String::new(), formula: None };
    match ty.as_str() {
        "float" | "percentage" | "currency" => {
            c.kind = b'n';
            c.value = attr_text(attrs, b"value").unwrap_or_default();
        }
        "date" => {
            c.kind = b'd';
            c.value = attr_text(attrs, b"date-value").unwrap_or_default();
            // (A date at midnight is written as the day alone.)
            if let Some(v) = c.value.strip_suffix("T00:00:00") {
                c.value = v.into();
            }
        }
        "time" => {
            c.kind = b't';
            c.value = duration(&attr_text(attrs, b"time-value").unwrap_or_default());
        }
        "boolean" => {
            c.kind = b'b';
            c.value = attr_text(attrs, b"boolean-value").unwrap_or_default();
        }
        "string" => c.kind = b's',
        _ => {}
    }
    if let Some(f) = attr_text(attrs, b"formula") {
        // `of:=[.A1]*2`: the namespace and the `=` dropped, references as Excel writes them.
        let f = f.split_once(":=").map(|(_, f)| f.to_string()).unwrap_or_else(|| f.trim_start_matches('=').into());
        c.formula = Some(of_formula(&f));
    }
    if !empty {
        let mut depth = 1;
        let mut first = true;
        while let Some(e) = r.next() {
            match e {
                Ev::Open { name: b"p", empty: false, .. } => {
                    if !first {
                        c.text.push('\n');
                    }
                    first = false;
                    paragraph(r, &mut c.text);
                }
                Ev::Open { name: b"annotation", empty: false, .. } => r.skip(),
                Ev::Open { empty: false, .. } => depth += 1,
                Ev::Close(_) => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    if c.kind == b's' && c.text.is_empty() {
        c.text = attr_text(attrs, b"string-value").unwrap_or_default();
    }
    // An error shows as its text with no value (`#DIV/0!`, `Err:502`).
    if c.kind == b'_' && !c.text.is_empty() {
        c.kind =
            if c.formula.is_some() && (c.text.starts_with('#') || c.text.starts_with("Err:")) { b'e' } else { b's' };
    }
    c
}

fn write_cell(c: &Cell, mode: Mode, out: &mut String) {
    let value = |out: &mut String| match c.kind {
        b'n' => {
            if !super::dec::json_text(&c.value, out) {
                out.push_str("null");
            }
        }
        b'b' => out.push_str(if c.value == "true" { "true" } else { "false" }),
        b'd' | b't' => json::string(&c.value, out),
        b's' | b'e' => json::string(&c.text, out),
        _ => out.push_str("null"),
    };
    match mode {
        Mode::Shown => json::string(&c.text, out),
        Mode::Cells => {
            let kind = match c.kind {
                b'n' => "number",
                b'd' | b't' => "date",
                b's' => "text",
                b'b' => "bool",
                b'e' => "error",
                _ => "blank",
            };
            out.push_str("{\"kind\":\"");
            out.push_str(kind);
            out.push_str("\",\"value\":");
            value(out);
            out.push_str(",\"text\":");
            json::string(&c.text, out);
            out.push_str(",\"format\":\"\"");
            if let Some(f) = &c.formula {
                out.push_str(",\"formula\":");
                json::string(f, out);
            }
            out.push('}');
        }
        _ => value(out),
    }
}

fn blank(mode: Mode, out: &mut String) {
    match mode {
        Mode::Cells => out.push_str("{\"kind\":\"blank\",\"value\":null,\"text\":\"\",\"format\":\"\"}"),
        Mode::Shown => out.push_str("\"\""),
        _ => out.push_str("null"),
    }
}

/// The most rows a repeated row is written out as, and the most cells a repeated cell.
const ROWS: u32 = 1_048_576;
const COLS: u32 = 16_384;

pub fn read(p: &Package, opts: &json::Json, mode: Mode) -> Result<String, Error> {
    let Some(d) = p.part("content.xml")? else { return Err(Error::NotWorkbook) };
    let want = opts.get("sheet");
    let mut r = Reader::new(&d);
    let mut out = String::from("{\"date1904\":false,\"ignored\":[");
    let mut ignored: Vec<&str> = Vec::new();
    if p.entries.iter().any(|e| e.name.starts_with("Object ")) {
        ignored.push("charts");
    }
    if p.entries.iter().any(|e| e.name.starts_with("Pictures/")) {
        ignored.push("images");
    }
    if p.entries.iter().any(|e| e.name.starts_with("Basic/") || e.name.starts_with("Scripts/")) {
        ignored.push("macros");
    }
    for (i, w) in ignored.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json::string(w, &mut out);
    }
    out.push_str("],\"sheets\":[");
    let mut index = 0usize;
    let mut written = 0usize;
    let mut first_shown: Option<usize> = None;
    let mut found = false;
    while let Some(e) = r.next() {
        let Ev::Open { name: b"table", attrs, empty } = e else { continue };
        let name = attr_text(attrs, b"name").unwrap_or_default();
        let this = index;
        index += 1;
        let take = match (&want, mode) {
            (_, Mode::List) => true,
            (json::Json::Str(n), _) => *n == name,
            (json::Json::Num(n, _), _) => *n as usize == this,
            (_, Mode::Cells) => true,
            _ => first_shown.is_none(),
        };
        if !take || empty {
            if !empty {
                r.skip();
            }
            continue;
        }
        first_shown.get_or_insert(this);
        found = true;
        if written > 0 {
            out.push(',');
        }
        written += 1;
        out.push_str("{\"name\":");
        json::string(&name, &mut out);
        out.push_str(",\"hidden\":false");
        if mode == Mode::List {
            out.push_str(",\"range\":\"\"}");
            r.skip();
            continue;
        }
        sheet(&mut r, mode, &mut out);
        out.push('}');
    }
    if !found && mode != Mode::List && !matches!(want, json::Json::Null) {
        return Err(Error::NoSheet);
    }
    out.push_str("]}");
    Ok(out)
}

fn sheet(r: &mut Reader, mode: Mode, out: &mut String) {
    out.push_str(",\"rows\":[");
    let mut row_no = 0u32; // rows read so far
    let mut written_rows = 0u32; // rows written out (blank ones only when something follows)
    let mut merged: Vec<String> = Vec::new();
    let mut max_c = 0u32;
    let mut depth = 1;
    while let Some(e) = r.next() {
        match e {
            Ev::Open { name: b"table-row", attrs, empty } => {
                let times = attr_num(attrs, b"number-rows-repeated").unwrap_or(1).max(1);
                let mut cells: Vec<(Cell, u32)> = Vec::new();
                // Merges that start in this row: column, columns, rows.
                let mut spans: Vec<(u32, u32, u32)> = Vec::new();
                if !empty {
                    let mut d = 1;
                    while let Some(e) = r.next() {
                        match e {
                            Ev::Open { name, attrs, empty }
                                if name == b"table-cell" || name == b"covered-table-cell" =>
                            {
                                let n = attr_num(attrs, b"number-columns-repeated").unwrap_or(1).max(1);
                                let c = cell(r, attrs, empty);
                                let span_c = attr_num(attrs, b"number-columns-spanned").unwrap_or(1);
                                let span_r = attr_num(attrs, b"number-rows-spanned").unwrap_or(1);
                                if span_c > 1 || span_r > 1 {
                                    spans.push((cells.iter().map(|(_, n)| n).sum::<u32>() + 1, span_c, span_r));
                                }
                                cells.push((c, n));
                            }
                            Ev::Open { empty: false, .. } => d += 1,
                            Ev::Close(_) => {
                                d -= 1;
                                if d == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                // Blank cells at the end are not written.
                while cells.last().is_some_and(|(c, _)| c.kind == b'_') {
                    cells.pop();
                }
                if !cells.is_empty() {
                    while written_rows < row_no {
                        if written_rows > 0 {
                            out.push(',');
                        }
                        out.push_str("[]");
                        written_rows += 1;
                    }
                    for k in 0..times.min(ROWS - row_no.min(ROWS)) {
                        for (col, sc, sr) in &spans {
                            let mut m = String::new();
                            col_name(*col, &mut m);
                            m.push_str(&(row_no + k + 1).to_string());
                            m.push(':');
                            col_name(col + sc - 1, &mut m);
                            m.push_str(&(row_no + k + sr).to_string());
                            merged.push(m);
                        }
                        if written_rows > 0 {
                            out.push(',');
                        }
                        out.push('[');
                        let mut col = 0u32;
                        for (c, n) in &cells {
                            for _ in 0..(*n).min(COLS - col.min(COLS)) {
                                if col > 0 {
                                    out.push(',');
                                }
                                if c.kind == b'_' {
                                    blank(mode, out);
                                } else {
                                    write_cell(c, mode, out);
                                }
                                col += 1;
                            }
                        }
                        max_c = max_c.max(col);
                        out.push(']');
                        written_rows += 1;
                    }
                }
                row_no = row_no.saturating_add(times);
            }
            Ev::Open { empty: false, .. } => depth += 1,
            Ev::Close(_) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
    }
    out.push_str("],\"range\":");
    let mut range = String::new();
    if written_rows > 0 {
        range.push_str("A1:");
        col_name(max_c.max(1), &mut range);
        range.push_str(&written_rows.to_string());
    }
    json::string(&range, out);
    out.push_str(",\"merged\":[");
    for (i, m) in merged.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json::string(m, out);
    }
    out.push_str("],\"hiddenRows\":[],\"hiddenCols\":[],\"links\":[]");
}
