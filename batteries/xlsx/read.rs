//! Reading a workbook (ECMA-376, SpreadsheetML): its sheets in order, and a
//! sheet's cells as JSON, written as the sheet's XML is read, row by row.
//!
//! What goes back, for `mode`:
//! - `"list"`: each sheet's name, whether it is hidden, its range as written.
//! - `"values"`: rows of values (a number, a text, true or false, none; a
//!   date as a stamp, `2026-11-12` or `2026-11-12T14:22:05`, or `14:22:05`
//!   for a time of day; an error as its text, `#DIV/0!`).
//! - `"shown"`: rows of the text Excel shows (number formats applied).
//! - `"cells"`: rows of cells, each `{kind, value, text, format, formula?}`.
//!
//! Row `i` of what is given is the sheet's row `i + 1`, and cell `j` its
//! column `j + 1`; blank rows and cells at the ends are left out.

use super::json::{self, Json};
use super::numfmt;
use super::pkg::{self, Error, Package};
use super::xml::{self, attr, attr_num, attr_text, attr_yes, Ev, Reader};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    List,
    Values,
    Shown,
    Cells,
}

/// A number format as the reader uses it.
struct Fmt {
    code: String,
    date: bool,
    time_only: bool,
}

struct Book {
    date1904: bool,
    strings: Vec<String>,
    /// For each cell style (`s=`): which entry of `fmts`.
    xfs: Vec<usize>,
    fmts: Vec<Fmt>,
}

struct SheetRef {
    name: String,
    state: u8,
    part: String,
}

/// A column's letters: 1 is `A`, 27 `AA`.
pub fn col_name(mut c: u32, out: &mut String) {
    let mut b = [0u8; 4];
    let mut n = 0;
    while c > 0 && n < 4 {
        let r = (c - 1) % 26;
        b[n] = b'A' + r as u8;
        n += 1;
        c = (c - 1) / 26;
    }
    for i in (0..n).rev() {
        out.push(b[i] as char);
    }
}

/// A cell's address, `B3`, as a column and a row (both from 1); `None` if it is not one.
pub fn cell_ref(r: &[u8]) -> Option<(u32, u32)> {
    let mut i = 0;
    let mut col = 0u32;
    while i < r.len() && r[i].is_ascii_alphabetic() {
        col = col.checked_mul(26)?.checked_add((r[i].to_ascii_uppercase() - b'A') as u32 + 1)?;
        i += 1;
    }
    let mut row = 0u32;
    let digits = i;
    while i < r.len() && r[i].is_ascii_digit() {
        row = row.checked_mul(10)?.checked_add((r[i] - b'0') as u32)?;
        i += 1;
    }
    (col > 0 && i == r.len() && i > digits).then_some((col, row))
}

fn rels(p: &Package, of: &str) -> Result<Vec<(String, String, String)>, Error> {
    // (id, the type's last word, the target in the package)
    let mut out = Vec::new();
    let Some(d) = p.part(&pkg::rels_of(of))? else { return Ok(out) };
    let mut r = Reader::new(&d);
    while let Some(e) = r.next() {
        if let Ev::Open { name: b"Relationship", attrs, .. } = e {
            let id = attr_text(attrs, b"Id").unwrap_or_default();
            let ty = attr_text(attrs, b"Type").unwrap_or_default();
            let target = attr_text(attrs, b"Target").unwrap_or_default();
            let external = attr_text(attrs, b"TargetMode").is_some_and(|m| m == "External");
            let kind = ty.rsplit('/').next().unwrap_or("").to_string();
            let at = if external { target } else { pkg::resolve(of, &target) };
            out.push((id, kind, at));
        }
    }
    Ok(out)
}

fn styles(p: &Package, part: &str) -> Result<(Vec<usize>, Vec<Fmt>), Error> {
    let mut fmts: Vec<Fmt> = Vec::new();
    let mut by_id: Vec<(u32, usize)> = Vec::new();
    let mut xfs = Vec::new();
    let add = |fmts: &mut Vec<Fmt>, id: u32, code: String| {
        let date = numfmt::is_date(&code) || (27..=36).contains(&id) || (50..=58).contains(&id);
        let code = if !numfmt::is_date(&code) && date { "m/d/yyyy".into() } else { code };
        let time_only = date && numfmt::time_only(&code);
        fmts.push(Fmt { code, date, time_only });
        fmts.len() - 1
    };
    fmts.push(Fmt { code: "General".into(), date: false, time_only: false });
    let Some(d) = p.part(part)? else { return Ok((xfs, fmts)) };
    let mut r = Reader::new(&d);
    let mut in_xfs = false;
    while let Some(e) = r.next() {
        match e {
            Ev::Open { name: b"numFmt", attrs, .. } => {
                if let (Some(id), Some(code)) = (attr_num(attrs, b"numFmtId"), attr_text(attrs, b"formatCode")) {
                    let at = add(&mut fmts, id, code);
                    by_id.push((id, at));
                }
            }
            Ev::Open { name: b"cellXfs", empty, .. } => in_xfs = !empty,
            Ev::Close(b"cellXfs") => in_xfs = false,
            Ev::Open { name: b"xf", attrs, .. } if in_xfs => {
                let id = attr_num(attrs, b"numFmtId").unwrap_or(0);
                let at = match by_id.iter().find(|(i, _)| *i == id) {
                    Some((_, at)) => *at,
                    None => match numfmt::builtin(id) {
                        Some(code) => {
                            let at = add(&mut fmts, id, code.into());
                            by_id.push((id, at));
                            at
                        }
                        None if (27..=36).contains(&id) || (50..=58).contains(&id) => {
                            let at = add(&mut fmts, id, "m/d/yyyy".into());
                            by_id.push((id, at));
                            at
                        }
                        None => 0,
                    },
                };
                xfs.push(at);
            }
            _ => {}
        }
    }
    Ok((xfs, fmts))
}

fn shared_strings(p: &Package, part: &str) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    let Some(d) = p.part(part)? else { return Ok(out) };
    let mut r = Reader::new(&d);
    while let Some(e) = r.next() {
        if let Ev::Open { name: b"si", empty, .. } = e {
            out.push(if empty { String::new() } else { r.text(b"rPh", true) });
        }
    }
    Ok(out)
}

/// A formula of a shared group, moved from its first cell to another: each
/// relative reference (`A1`, not `$A$1`) moves with it. Text in quotes, and
/// names that are a function's (`LOG10(`), are left as they are.
pub fn shift(f: &str, dr: i64, dc: i64) -> String {
    let b = f.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let end = b[i + 1..].iter().position(|&x| x == c).map(|e| i + 2 + e).unwrap_or(b.len());
            out.push_str(&f[i..end]);
            i = end;
            continue;
        }
        let prev_word = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'.');
        if !prev_word && (c == b'$' || c.is_ascii_alphabetic()) {
            // [$]letters[$]digits, then not a letter, a digit, `(` or `!`.
            let mut j = i;
            let col_abs = b[j] == b'$';
            if col_abs {
                j += 1;
            }
            let ls = j;
            while j < b.len() && b[j].is_ascii_alphabetic() {
                j += 1;
            }
            let le = j;
            let row_abs = j < b.len() && b[j] == b'$';
            if row_abs {
                j += 1;
            }
            let ds = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let ok = le > ls
                && le - ls <= 3
                && j > ds
                && (j >= b.len() || !(b[j].is_ascii_alphanumeric() || b[j] == b'(' || b[j] == b'_' || b[j] == b'!'));
            if ok {
                if let Some((col, row)) = cell_ref(&[&b[ls..le], &b[ds..j]].concat()) {
                    let col = if col_abs { col as i64 } else { col as i64 + dc };
                    let row = if row_abs { row as i64 } else { row as i64 + dr };
                    if col >= 1 && row >= 1 {
                        if col_abs {
                            out.push('$');
                        }
                        col_name(col as u32, &mut out);
                        if row_abs {
                            out.push('$');
                        }
                        out.push_str(&row.to_string());
                        i = j;
                        continue;
                    }
                    out.push_str("#REF!");
                    i = j;
                    continue;
                }
            }
            // A word that is not a reference: copied whole.
            let mut k = i + 1;
            while k < b.len() && (b[k].is_ascii_alphanumeric() || b[k] == b'_' || b[k] == b'.') {
                k += 1;
            }
            out.push_str(&f[i..k]);
            i = k;
            continue;
        }
        let ch = f[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// What is in a workbook that is not read: each in a word, for the page to say.
fn ignored(p: &Package) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut has = |prefix: &str, word: &'static str| {
        if p.entries.iter().any(|e| e.name.to_ascii_lowercase().starts_with(prefix)) && !out.contains(&word) {
            out.push(word);
        }
    };
    has("xl/vbaproject.bin", "macros");
    has("xl/charts/", "charts");
    has("xl/chartsheets/", "chart sheets");
    has("xl/pivottables/", "pivot tables");
    has("xl/pivotcache/", "pivot tables");
    has("xl/media/", "images");
    has("xl/comments", "comments");
    has("xl/threadedcomments/", "comments");
    has("xl/externallinks/", "links to other workbooks");
    has("xl/connections.xml", "data connections");
    has("xl/slicers/", "slicers");
    out
}

pub fn read(file: &[u8], opts: &Json) -> Result<String, Error> {
    let p = Package::open(file)?;
    if p.has("xl/workbook.bin") {
        return Err(Error::Binary);
    }
    let mode = match opts.get("mode").str() {
        Some("list") => Mode::List,
        Some("shown") => Mode::Shown,
        Some("cells") => Mode::Cells,
        _ => Mode::Values,
    };
    if let Some(m) = p.part("mimetype")? {
        if m.starts_with(b"application/vnd.oasis.opendocument.spreadsheet") {
            return super::ods::read(&p, opts, mode);
        }
        if m.starts_with(b"application/vnd.oasis.opendocument") {
            return Err(Error::Ods);
        }
    }
    // The workbook: where the package's relationships say it is.
    let top = rels(&p, "")?;
    let wb_part = top
        .iter()
        .find(|(_, k, _)| k == "officeDocument")
        .map(|(_, _, t)| t.clone())
        .unwrap_or_else(|| "xl/workbook.xml".into());
    let Some(wb) = p.part(&wb_part)? else { return Err(Error::NotWorkbook) };
    let wb_rels = rels(&p, &wb_part)?;
    let mut sheets: Vec<SheetRef> = Vec::new();
    let mut date1904 = false;
    let mut r = Reader::new(&wb);
    while let Some(e) = r.next() {
        match e {
            Ev::Open { name: b"workbookPr", attrs, .. } => date1904 = attr_yes(attrs, b"date1904"),
            Ev::Open { name: b"sheet", attrs, .. } => {
                let name = attr_text(attrs, b"name").unwrap_or_default();
                let state = match attr(attrs, b"state") {
                    Some(b"hidden") => 1,
                    Some(b"veryHidden") => 2,
                    _ => 0,
                };
                let id = attr_text(attrs, b"r:id").or_else(|| attr_text(attrs, b"id")).unwrap_or_default();
                // (A chart sheet has no cells: it is among what is not read.)
                if let Some((_, kind, target)) = wb_rels.iter().find(|(i, _, _)| *i == id) {
                    if kind == "worksheet" {
                        sheets.push(SheetRef { name, state, part: target.clone() });
                    }
                }
            }
            _ => {}
        }
    }
    let part_of = |kind: &str, or: &str| {
        wb_rels.iter().find(|(_, k, _)| k == kind).map(|(_, _, t)| t.clone()).unwrap_or_else(|| or.into())
    };
    let mut out = String::new();
    out.push_str("{\"date1904\":");
    out.push_str(if date1904 { "true" } else { "false" });
    out.push_str(",\"ignored\":[");
    for (i, w) in ignored(&p).iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json::string(w, &mut out);
    }
    out.push_str("],\"sheets\":[");
    if mode == Mode::List {
        for (i, s) in sheets.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            head(&s.name, s.state, &mut out);
            out.push_str(",\"range\":");
            let range = match p.part(&s.part)? {
                Some(d) => dimension(&d),
                None => String::new(),
            };
            json::string(&range, &mut out);
            out.push('}');
        }
        out.push_str("]}");
        return Ok(out);
    }
    let (xfs, fmts) = styles(&p, &part_of("styles", "xl/styles.xml"))?;
    let strings = shared_strings(&p, &part_of("sharedStrings", "xl/sharedStrings.xml"))?;
    let book = Book { date1904, strings, xfs, fmts };
    // Which sheets: one by its name or place, or all.
    let wanted: Vec<usize> = match opts.get("sheet") {
        Json::Str(n) => match sheets.iter().position(|s| s.name == *n) {
            Some(i) => alloc::vec![i],
            None => return Err(Error::NoSheet),
        },
        Json::Num(n, _) => {
            let i = *n as usize;
            if *n < 0.0 || i >= sheets.len() {
                return Err(Error::NoSheet);
            }
            alloc::vec![i]
        }
        _ if mode == Mode::Cells => (0..sheets.len()).collect(),
        // Rows are of one sheet: the first that is not hidden.
        _ => match sheets.iter().position(|s| s.state == 0).or(if sheets.is_empty() { None } else { Some(0) }) {
            Some(i) => alloc::vec![i],
            None => Vec::new(),
        },
    };
    for (k, &i) in wanted.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        let s = &sheets[i];
        head(&s.name, s.state, &mut out);
        let links = rels(&p, &s.part)?;
        match p.part(&s.part)? {
            Some(d) => sheet(&d, &book, mode, &links, &mut out),
            None => out
                .push_str(",\"rows\":[],\"range\":\"\",\"merged\":[],\"hiddenRows\":[],\"hiddenCols\":[],\"links\":[]"),
        }
        out.push('}');
    }
    out.push_str("]}");
    Ok(out)
}

fn head(name: &str, state: u8, out: &mut String) {
    out.push_str("{\"name\":");
    json::string(name, out);
    out.push_str(",\"hidden\":");
    out.push_str(if state > 0 { "true" } else { "false" });
}

/// The range a sheet says it has (`<dimension ref="A1:D20"/>`), read no further than its cells.
fn dimension(d: &[u8]) -> String {
    let mut r = Reader::new(d);
    while let Some(e) = r.next() {
        match e {
            Ev::Open { name: b"dimension", attrs, .. } => return attr_text(attrs, b"ref").unwrap_or_default(),
            Ev::Open { name: b"sheetData", .. } => break,
            _ => {}
        }
    }
    String::new()
}

/// A cell as it is read, before it is written out.
#[derive(Default)]
struct Cell {
    col: u32,
    /// b blank, n number, s text, b bool, e error, d date
    kind: u8,
    num: f64,
    text: String,
    formula: Option<String>,
    fmt: usize,
}

fn sheet(d: &[u8], book: &Book, mode: Mode, links: &[(String, String, String)], out: &mut String) {
    let mut r = Reader::new(d);
    let mut hidden_rows: Vec<u32> = Vec::new();
    let mut hidden_cols: Vec<(u32, u32)> = Vec::new();
    let mut merged: Vec<String> = Vec::new();
    let mut hyper: Vec<(String, String)> = Vec::new();
    // Shared formulas: their number, the cell they were written in, their text.
    let mut shared: Vec<(u32, u32, u32, String)> = Vec::new();
    let (mut min_r, mut max_r, mut min_c, mut max_c) = (u32::MAX, 0u32, u32::MAX, 0u32);
    let mut next_row = 1u32; // the next row to write out
    let mut row_no = 0u32;
    let mut cells: Vec<Cell> = Vec::new();
    out.push_str(",\"rows\":[");
    let mut first_row = true;
    let flush = |row: u32, cells: &mut Vec<Cell>, next_row: &mut u32, first_row: &mut bool, out: &mut String| {
        // Blank cells at the end of a row, and rows with nothing, are not written.
        while cells.last().is_some_and(|c| c.kind == b'_') {
            cells.pop();
        }
        if cells.is_empty() || row < *next_row {
            cells.clear();
            return;
        }
        while *next_row < row {
            if !*first_row {
                out.push(',');
            }
            *first_row = false;
            out.push_str("[]");
            *next_row += 1;
        }
        if !*first_row {
            out.push(',');
        }
        *first_row = false;
        out.push('[');
        let mut col = 1;
        for c in cells.iter() {
            if c.col < col {
                continue;
            }
            while col < c.col {
                if col > 1 {
                    out.push(',');
                }
                blank(mode, out);
                col += 1;
            }
            if col > 1 {
                out.push(',');
            }
            write_cell(c, book, mode, out);
            col += 1;
        }
        out.push(']');
        *next_row = row + 1;
        cells.clear();
    };
    while let Some(e) = r.next() {
        match e {
            Ev::Open { name: b"col", attrs, .. } => {
                if attr_yes(attrs, b"hidden") {
                    let a = attr_num(attrs, b"min").unwrap_or(1);
                    let b = attr_num(attrs, b"max").unwrap_or(a);
                    hidden_cols.push((a, b.min(16384)));
                }
            }
            Ev::Open { name: b"row", attrs, empty } => {
                let n = attr_num(attrs, b"r").unwrap_or(row_no + 1);
                row_no = n;
                if attr_yes(attrs, b"hidden") {
                    hidden_rows.push(n);
                }
                if empty {
                    continue;
                }
            }
            Ev::Close(b"row") => {
                flush(row_no, &mut cells, &mut next_row, &mut first_row, out);
            }
            Ev::Open { name: b"c", attrs, empty } => {
                let (col, row) = attr(attrs, b"r")
                    .and_then(cell_ref)
                    .unwrap_or((cells.last().map(|c| c.col + 1).unwrap_or(1), row_no.max(1)));
                if row != row_no {
                    // (A cell whose row was not opened: its row is where it says.)
                    flush(row_no, &mut cells, &mut next_row, &mut first_row, out);
                    row_no = row;
                }
                let t = attr(attrs, b"t").unwrap_or(b"n");
                let s = attr_num(attrs, b"s").unwrap_or(0) as usize;
                let fmt = book.xfs.get(s).copied().unwrap_or(0);
                let mut c = Cell { col, kind: b'_', fmt, ..Default::default() };
                let mut v: Option<String> = None;
                if !empty {
                    let mut depth = 1;
                    while depth > 0 {
                        let Some(e) = r.next() else { break };
                        match e {
                            Ev::Open { name: b"v", empty: false, .. } => v = Some(r.text(b"", false)),
                            Ev::Open { name: b"f", attrs, empty } => {
                                let text = if empty { String::new() } else { r.text(b"", false) };
                                let si = attr_num(attrs, b"si");
                                let is_shared = attr(attrs, b"t") == Some(b"shared");
                                c.formula = Some(match (is_shared, si) {
                                    (true, Some(si)) if text.is_empty() => match shared.iter().find(|x| x.0 == si) {
                                        Some((_, r0, c0, f)) => {
                                            shift(f, row as i64 - *r0 as i64, col as i64 - *c0 as i64)
                                        }
                                        None => String::new(),
                                    },
                                    (true, Some(si)) => {
                                        shared.push((si, row, col, text.clone()));
                                        text
                                    }
                                    _ => text,
                                });
                            }
                            Ev::Open { name: b"is", empty: false, .. } => {
                                c.text = r.text(b"rPh", true);
                                c.kind = b's';
                            }
                            Ev::Open { empty: false, .. } => depth += 1,
                            Ev::Close(_) => depth -= 1,
                            _ => {}
                        }
                    }
                }
                match (t, v) {
                    (b"inlineStr", _) => {}
                    (b"s", Some(v)) => {
                        let i: usize = v.trim().parse().unwrap_or(usize::MAX);
                        c.text = book.strings.get(i).cloned().unwrap_or_default();
                        c.kind = b's';
                    }
                    (b"str", Some(v)) => {
                        c.text = v;
                        c.kind = b's';
                    }
                    (b"b", Some(v)) => {
                        c.kind = b'b';
                        c.num = if v.trim() == "1" || v.trim() == "true" { 1.0 } else { 0.0 };
                    }
                    (b"e", Some(v)) => {
                        c.kind = b'e';
                        c.text = v;
                    }
                    (b"d", Some(v)) => {
                        // An ISO 8601 date in the cell itself (strict files): kept as its stamp.
                        c.kind = b'D';
                        c.text = v.trim().trim_end_matches('Z').into();
                    }
                    (_, Some(v)) => match super::dec::parse(&v) {
                        Some(n) if n.is_finite() => {
                            c.num = n;
                            c.text = v;
                            c.kind = if book.fmts[fmt].date && numfmt::when(n, book.date1904).is_some() {
                                b'd'
                            } else {
                                b'n'
                            };
                        }
                        _ => {
                            c.kind = b's';
                            c.text = v;
                        }
                    },
                    // A formula with no value kept: its text is all there is.
                    (_, None) => {}
                }
                if c.kind == b'_' && c.formula.is_some() {
                    c.kind = b'f';
                }
                if c.kind != b'_' {
                    min_r = min_r.min(row);
                    max_r = max_r.max(row);
                    min_c = min_c.min(col);
                    max_c = max_c.max(col);
                }
                cells.push(c);
            }
            Ev::Close(b"sheetData") => {
                flush(row_no, &mut cells, &mut next_row, &mut first_row, out);
            }
            Ev::Open { name: b"mergeCell", attrs, .. } => {
                if let Some(m) = attr_text(attrs, b"ref") {
                    merged.push(m);
                }
            }
            Ev::Open { name: b"hyperlink", attrs, .. } => {
                let at = attr_text(attrs, b"ref").unwrap_or_default();
                let id = attr_text(attrs, b"r:id").or_else(|| attr_text(attrs, b"id"));
                let mut url = id
                    .and_then(|id| links.iter().find(|(i, _, _)| *i == id).map(|(_, _, t)| t.clone()))
                    .unwrap_or_default();
                if let Some(loc) = attr_text(attrs, b"location") {
                    url.push('#');
                    url.push_str(&loc);
                }
                hyper.push((at, url));
            }
            _ => {}
        }
    }
    out.push_str("],\"range\":");
    let mut range = String::new();
    if max_r > 0 {
        col_name(min_c, &mut range);
        range.push_str(&min_r.to_string());
        range.push(':');
        col_name(max_c, &mut range);
        range.push_str(&max_r.to_string());
    }
    json::string(&range, out);
    out.push_str(",\"merged\":[");
    for (i, m) in merged.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json::string(m, out);
    }
    out.push_str("],\"hiddenRows\":[");
    for (i, n) in hidden_rows.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&n.to_string());
    }
    out.push_str("],\"hiddenCols\":[");
    let mut first = true;
    let top = max_c.max(1);
    for (a, b) in hidden_cols {
        for c in a..=b.min(top) {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&c.to_string());
        }
    }
    out.push_str("],\"links\":[");
    for (i, (at, url)) in hyper.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"cell\":");
        json::string(at, out);
        out.push_str(",\"url\":");
        json::string(url, out);
        out.push('}');
    }
    out.push(']');
}

fn blank(mode: Mode, out: &mut String) {
    match mode {
        Mode::Cells => out.push_str("{\"kind\":\"blank\",\"value\":null,\"text\":\"\",\"format\":\"General\"}"),
        Mode::Shown => out.push_str("\"\""),
        _ => out.push_str("null"),
    }
}

/// The text a cell shows.
fn shown(c: &Cell, book: &Book) -> String {
    let fmt = &book.fmts[c.fmt];
    match c.kind {
        b'n' | b'd' => numfmt::format(c.num, &fmt.code, book.date1904),
        b'b' => (if c.num != 0.0 { "TRUE" } else { "FALSE" }).into(),
        b's' => {
            if fmt.code.contains('@') {
                numfmt::format_text(&c.text, &fmt.code)
            } else {
                c.text.clone()
            }
        }
        b'e' | b'D' => c.text.clone(),
        _ => String::new(),
    }
}

fn value(c: &Cell, book: &Book, out: &mut String) {
    match c.kind {
        b'n' => {
            if !super::dec::json_text(&c.text, out) {
                json::number(c.num, out);
            }
        }
        b'd' => {
            let mut s = String::new();
            let f = &book.fmts[c.fmt];
            if let Some(w) = numfmt::when(c.num, book.date1904) {
                numfmt::stamp(w, f.time_only && c.num < 1.0, &mut s);
            }
            json::string(&s, out);
        }
        b'b' => out.push_str(if c.num != 0.0 { "true" } else { "false" }),
        b's' | b'e' | b'D' => json::string(&c.text, out),
        _ => out.push_str("null"),
    }
}

fn write_cell(c: &Cell, book: &Book, mode: Mode, out: &mut String) {
    match mode {
        Mode::Values | Mode::List => value(c, book, out),
        Mode::Shown => json::string(&shown(c, book), out),
        Mode::Cells => {
            let kind = match c.kind {
                b'n' => "number",
                b'd' | b'D' => "date",
                b's' => "text",
                b'b' => "bool",
                b'e' => "error",
                _ => "blank",
            };
            out.push_str("{\"kind\":\"");
            out.push_str(kind);
            out.push_str("\",\"value\":");
            value(c, book, out);
            out.push_str(",\"text\":");
            json::string(&shown(c, book), out);
            out.push_str(",\"format\":");
            json::string(&book.fmts[c.fmt].code, out);
            if c.kind == b'd' {
                out.push_str(",\"serial\":");
                json::number(c.num, out);
            }
            if let Some(f) = &c.formula {
                out.push_str(",\"formula\":");
                json::string(f, out);
            }
            out.push('}');
        }
    }
}

/// The local name, for tests that read XML back.
pub fn _local(n: &[u8]) -> &[u8] {
    xml::local(n)
}
