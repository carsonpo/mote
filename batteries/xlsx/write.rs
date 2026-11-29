//! Writing a workbook: sheets of cells into SpreadsheetML parts, zipped.
//!
//! What comes in is JSON the page's driver made (`runtime/shared/batteries.mote`,
//! part `SH`): `{"sheets": [{name, rows, cols, freeze, filter, merge}], "formulas"}`.
//! A row is a list of cells; a cell is none (blank), a number, a text, true or
//! false, or `{"v", "t", "f", "s", "link"}`: a value, its kind (`d` a date as
//! milliseconds since 1970, `f` a formula, `e` an error), a formula's text, a
//! style (`{format, bold, italic, underline, color, fill, align, valign,
//! wrap, border, size, font}`), a link. A column is `{width, hidden, s}`:
//! `width` in characters (none: fitted to what is in it), `s` the style of
//! its cells that have none.
//!
//! The parts are the fewest a workbook needs (ECMA-376 part 1, 18): content
//! types, the package's and the workbook's relationships, the workbook, a
//! sheet each, styles, shared strings, and `docProps/app.xml`.

use super::json::{self, Json};
use super::numfmt;
use super::pkg::Error;
use super::read::col_name;
use super::xml::escape;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// A format's code, from one of its names or as it is written.
pub fn format_code(f: &str) -> String {
    match f {
        "general" | "" => "General",
        "integer" => "#,##0",
        "decimal" => "#,##0.00",
        "currency" => "\"$\"#,##0.00",
        "percent" => "0%",
        "date" => "yyyy-mm-dd",
        "time" => "hh:mm:ss",
        "datetime" => "yyyy-mm-dd hh:mm:ss",
        "text" => "@",
        other => other,
    }
    .into()
}

/// The text a value shows, near enough to size a column by.
fn shown_len(v: &Json, s: &Json) -> usize {
    let code = s.get("format").str().map(format_code).unwrap_or_default();
    let text = match v {
        Json::Num(n, _) if !code.is_empty() => numfmt::format(*n, &code, false),
        Json::Num(n, _) => {
            let mut t = String::new();
            numfmt::general(*n, &mut t);
            t
        }
        Json::Str(t) => t.clone(),
        Json::Bool(b) => (if *b { "TRUE" } else { "FALSE" }).into(),
        _ => String::new(),
    };
    text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0)
}

/// A colour as Excel writes it: `FFRRGGBB`, from `#rgb`, `#rrggbb` or `#rrggbbaa`.
fn argb(c: &str) -> Option<String> {
    let h = c.trim_start_matches('#');
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let up = h.to_ascii_uppercase();
    Some(match up.len() {
        3 => {
            let b = up.as_bytes();
            let mut s = String::from("FF");
            for &x in b {
                s.push(x as char);
                s.push(x as char);
            }
            s
        }
        6 => alloc::format!("FF{up}"),
        8 => alloc::format!("{}{}", &up[6..8], &up[..6]),
        _ => return None,
    })
}

/// The styles of a workbook as they are written: each list holds what is in it once.
#[derive(Default)]
struct Styles {
    fmts: Vec<String>,
    fonts: Vec<String>,
    fills: Vec<String>,
    borders: Vec<String>,
    xfs: Vec<String>,
    /// A style's JSON text, and whether text is quoted: the xf it became.
    seen: BTreeMap<(String, bool), usize>,
}

fn intern(list: &mut Vec<String>, item: String) -> usize {
    match list.iter().position(|x| *x == item) {
        Some(i) => i,
        None => {
            list.push(item);
            list.len() - 1
        }
    }
}

impl Styles {
    fn new() -> Styles {
        let mut s = Styles::default();
        s.fonts.push("<font><sz val=\"11\"/><name val=\"Calibri\"/><family val=\"2\"/></font>".into());
        s.fills.push("<fill><patternFill patternType=\"none\"/></fill>".into());
        s.fills.push("<fill><patternFill patternType=\"gray125\"/></fill>".into());
        s.borders.push("<border><left/><right/><top/><bottom/><diagonal/></border>".into());
        s.xfs.push("<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>".into());
        s
    }

    /// The cell style (`s=`) of a style, or 0 for none.
    fn of(&mut self, st: &Json, quote: bool) -> usize {
        if matches!(st, Json::Null) && !quote {
            return 0;
        }
        let mut key = String::new();
        if let Json::Obj(fs) = st {
            for (k, v) in fs {
                key.push_str(k);
                key.push('=');
                match v {
                    Json::Str(s) => key.push_str(s),
                    Json::Num(n, _) => json::number(*n, &mut key),
                    Json::Bool(b) => key.push_str(if *b { "1" } else { "0" }),
                    _ => {}
                }
                key.push(';');
            }
        }
        if let Some(&i) = self.seen.get(&(key.clone(), quote)) {
            return i;
        }
        // The number format: a built-in one by its number, else one of the workbook's own from 164.
        let code = st.get("format").str().map(format_code);
        let fmt_id = match code.as_deref() {
            None | Some("General") => 0,
            Some(c) => match (0..50).find(|&i| numfmt::builtin(i) == Some(c)) {
                Some(i) => i as usize,
                None => 164 + intern(&mut self.fmts, c.into()),
            },
        };
        let mut font = String::from("<font>");
        if st.get("bold").yes() {
            font.push_str("<b/>");
        }
        if st.get("italic").yes() {
            font.push_str("<i/>");
        }
        if st.get("underline").yes() {
            font.push_str("<u/>");
        }
        let size = st.get("size").num().filter(|n| *n > 0.0 && *n < 410.0).unwrap_or(11.0);
        font.push_str("<sz val=\"");
        json::number(size, &mut font);
        font.push_str("\"/>");
        if let Some(c) = st.get("color").str().and_then(argb) {
            let _ = write!(font, "<color rgb=\"{c}\"/>");
        }
        font.push_str("<name val=\"");
        escape(st.get("font").str().unwrap_or("Calibri"), &mut font, false);
        font.push_str("\"/><family val=\"2\"/></font>");
        let font_id = intern(&mut self.fonts, font);
        let fill_id = match st.get("fill").str().and_then(argb) {
            Some(c) => intern(
                &mut self.fills,
                alloc::format!("<fill><patternFill patternType=\"solid\"><fgColor rgb=\"{c}\"/><bgColor indexed=\"64\"/></patternFill></fill>"),
            ),
            None => 0,
        };
        let line = match st.get("border") {
            Json::Bool(true) => Some("thin"),
            Json::Str(s)
                if matches!(s.as_str(), "thin" | "medium" | "thick" | "dashed" | "dotted" | "double" | "hair") =>
            {
                Some(s.as_str())
            }
            _ => None,
        };
        let border_id = match line {
            Some(l) => {
                let mut b = String::from("<border>");
                for side in ["left", "right", "top", "bottom"] {
                    let _ = write!(b, "<{side} style=\"{l}\"><color auto=\"1\"/></{side}>");
                }
                b.push_str("<diagonal/></border>");
                intern(&mut self.borders, b)
            }
            None => 0,
        };
        let mut align = String::new();
        if let Some(h) =
            st.get("align").str().filter(|h| matches!(*h, "left" | "center" | "right" | "fill" | "justify"))
        {
            let _ = write!(align, " horizontal=\"{h}\"");
        }
        if let Some(v) = st.get("valign").str() {
            let v = match v {
                "middle" | "center" => "center",
                "top" => "top",
                _ => "bottom",
            };
            let _ = write!(align, " vertical=\"{v}\"");
        }
        if st.get("wrap").yes() {
            align.push_str(" wrapText=\"1\"");
        }
        let mut xf = alloc::format!(
            "<xf numFmtId=\"{fmt_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\""
        );
        if fmt_id != 0 {
            xf.push_str(" applyNumberFormat=\"1\"");
        }
        if font_id != 0 {
            xf.push_str(" applyFont=\"1\"");
        }
        if fill_id != 0 {
            xf.push_str(" applyFill=\"1\"");
        }
        if border_id != 0 {
            xf.push_str(" applyBorder=\"1\"");
        }
        if quote {
            xf.push_str(" quotePrefix=\"1\"");
        }
        if align.is_empty() {
            xf.push_str("/>");
        } else {
            let _ = write!(xf, " applyAlignment=\"1\"><alignment{align}/></xf>");
        }
        let i = intern(&mut self.xfs, xf);
        self.seen.insert((key, quote), i);
        i
    }

    fn xml(&self) -> String {
        let mut o = String::from(HEAD);
        let _ = write!(o, "<styleSheet xmlns=\"{MAIN}\">");
        if !self.fmts.is_empty() {
            let _ = write!(o, "<numFmts count=\"{}\">", self.fmts.len());
            for (i, f) in self.fmts.iter().enumerate() {
                let _ = write!(o, "<numFmt numFmtId=\"{}\" formatCode=\"", 164 + i);
                escape(f, &mut o, false);
                o.push_str("\"/>");
            }
            o.push_str("</numFmts>");
        }
        for (tag, list) in [("fonts", &self.fonts), ("fills", &self.fills), ("borders", &self.borders)] {
            let _ = write!(o, "<{tag} count=\"{}\">", list.len());
            for x in list {
                o.push_str(x);
            }
            let _ = write!(o, "</{tag}>");
        }
        o.push_str(
            "<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>",
        );
        let _ = write!(o, "<cellXfs count=\"{}\">", self.xfs.len());
        for x in &self.xfs {
            o.push_str(x);
        }
        o.push_str(
            "</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>",
        );
        o.push_str("<dxfs count=\"0\"/><tableStyles count=\"0\"/></styleSheet>");
        o
    }
}

/// A sheet's name as Excel allows it: none of `[ ] : * ? / \`, no `'` at
/// either end, 31 characters at most, not `History`, and unlike the others
/// (whatever the case).
pub fn sheet_name(want: &str, n: usize, taken: &[String]) -> String {
    let mut s: String =
        want.chars().map(|c| if "[]:*?/\\".contains(c) || (c as u32) < 0x20 { '-' } else { c }).collect();
    s = s.trim().trim_matches('\'').trim().into();
    if s.is_empty() {
        s = alloc::format!("Sheet{n}");
    }
    if s.eq_ignore_ascii_case("history") {
        s.push_str(" 1");
    }
    let cut = |s: &str, k: usize| -> String { s.chars().take(k).collect() };
    s = cut(&s, 31);
    let mut out = s.clone();
    let mut k = 2;
    while taken.iter().any(|t| t.to_lowercase() == out.to_lowercase()) {
        let tail = alloc::format!(" ({k})");
        out = cut(&s, 31 - tail.chars().count()) + &tail;
        k += 1;
    }
    out
}

/// `A1:C3` as its corners (column, row), or `None`.
fn range(r: &str) -> Option<((u32, u32), (u32, u32))> {
    let (a, b) = r.split_once(':').unwrap_or((r, r));
    let a = super::read::cell_ref(a.replace('$', "").as_bytes())?;
    let b = super::read::cell_ref(b.replace('$', "").as_bytes())?;
    Some(((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))))
}

fn addr(col: u32, row: u32, out: &mut String) {
    col_name(col, out);
    let _ = write!(out, "{row}");
}

pub fn write(input: &[u8], time: u32) -> Result<Vec<u8>, Error> {
    let doc = json::parse(input).ok_or(Error::BadInput)?;
    let formulas = doc.get("formulas").yes();
    let mut styles = Styles::new();
    let mut strings: Vec<String> = Vec::new();
    let mut string_at: BTreeMap<String, usize> = BTreeMap::new();
    let mut string_uses = 0usize;
    let mut names: Vec<String> = Vec::new();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut defined = String::new();
    let mut any_formula = false;
    let sheets = doc.get("sheets").arr();
    if sheets.is_empty() {
        return Err(Error::BadInput);
    }
    for (si, sh) in sheets.iter().enumerate() {
        let name = sheet_name(sh.get("name").str().unwrap_or(""), si + 1, &names);
        names.push(name.clone());
        let rows = sh.get("rows").arr();
        let cols = sh.get("cols").arr();
        if rows.len() > 1_048_576 {
            return Err(Error::TooLarge);
        }
        let mut widths: Vec<usize> = Vec::new();
        let mut data = String::new();
        let mut links: Vec<(u32, u32, String)> = Vec::new();
        let (mut max_r, mut max_c) = (0u32, 0u32);
        for (ri, row) in rows.iter().enumerate() {
            let r = ri as u32 + 1;
            let cells = row.arr();
            if cells.len() > 16_384 {
                return Err(Error::TooLarge);
            }
            if cells.iter().all(|c| matches!(c, Json::Null)) {
                continue;
            }
            let _ = write!(data, "<row r=\"{r}\">");
            for (ci, cell) in cells.iter().enumerate() {
                let c = ci as u32 + 1;
                let col = cols.get(ci).unwrap_or(&Json::Null);
                let (mut v, kind, formula, own_style, link) = match cell {
                    Json::Obj(_) => (
                        cell.get("v").clone(),
                        cell.get("t").str().unwrap_or(""),
                        cell.get("f").str(),
                        cell.get("s"),
                        cell.get("link").str(),
                    ),
                    other => (other.clone(), "", None, &Json::Null, None),
                };
                let style = if matches!(own_style, Json::Null) { col.get("s") } else { own_style };
                if matches!(v, Json::Null) && formula.is_none() && matches!(style, Json::Null) {
                    continue;
                }
                // A text that would be taken for a formula is kept as text, and marked so that
                // Excel keeps it so when it is edited; or, when formulas are allowed, made one.
                let mut formula = formula.map(|f| f.trim_start_matches('=').to_string());
                let mut quote = false;
                if let Json::Str(t) = &v {
                    if t.chars().count() > 32_767 {
                        return Err(Error::LongText);
                    }
                    let risky = t.starts_with(['=', '+', '-', '@', '\t', '\r']);
                    if risky && formulas && t.starts_with('=') && formula.is_none() {
                        formula = Some(t[1..].into());
                        v = Json::Null;
                    } else if risky {
                        quote = true;
                    }
                }
                // A date without a format of its own is shown as one.
                let mut date_style;
                if kind == "d" {
                    if let Json::Num(ms, _) = v {
                        if !matches!(style.get("format"), Json::Str(_)) {
                            let f = if ms - numfmt::floor(ms / 86_400_000.0) * 86_400_000.0 == 0.0 {
                                "date"
                            } else {
                                "datetime"
                            };
                            date_style = match style {
                                Json::Obj(fs) => fs.clone(),
                                _ => Vec::new(),
                            };
                            date_style.push(("format".into(), Json::Str(f.into())));
                            let owned = Json::Obj(date_style);
                            let s = styles.of(&owned, false);
                            let len = 19;
                            if widths.len() < c as usize {
                                widths.resize(c as usize, 0);
                            }
                            widths[ci] = widths[ci].max(if f == "date" { 10 } else { len });
                            let serial = numfmt::serial_of(ms);
                            let _ = write!(data, "<c r=\"");
                            addr(c, r, &mut data);
                            let _ = write!(data, "\" s=\"{s}\"><v>");
                            json::number(serial, &mut data);
                            data.push_str("</v></c>");
                            max_r = max_r.max(r);
                            max_c = max_c.max(c);
                            if let Some(l) = link {
                                links.push((c, r, l.into()));
                            }
                            continue;
                        }
                        v = Json::Num(numfmt::serial_of(ms), String::new());
                    }
                }
                let s = styles.of(style, quote);
                if widths.len() < c as usize {
                    widths.resize(c as usize, 0);
                }
                widths[ci] = widths[ci].max(shown_len(&v, style));
                max_r = max_r.max(r);
                max_c = max_c.max(c);
                data.push_str("<c r=\"");
                addr(c, r, &mut data);
                data.push('"');
                if s != 0 {
                    let _ = write!(data, " s=\"{s}\"");
                }
                let t = match (&v, kind) {
                    (_, "e") => " t=\"e\"",
                    (Json::Str(_), _) if formula.is_some() => " t=\"str\"",
                    (Json::Str(_), _) => " t=\"s\"",
                    (Json::Bool(_), _) => " t=\"b\"",
                    _ => "",
                };
                data.push_str(t);
                data.push('>');
                if let Some(f) = &formula {
                    any_formula = true;
                    data.push_str("<f>");
                    escape(f, &mut data, false);
                    data.push_str("</f>");
                }
                match &v {
                    Json::Num(n, raw) if n.is_finite() => {
                        // (As the page wrote it, which keeps every digit; else worked out here.)
                        data.push_str("<v>");
                        if raw.is_empty() || !super::dec::json_text(raw, &mut data) {
                            json::number(*n, &mut data);
                        }
                        data.push_str("</v>");
                    }
                    Json::Bool(b) => data.push_str(if *b { "<v>1</v>" } else { "<v>0</v>" }),
                    Json::Str(t) if kind == "e" || formula.is_some() => {
                        data.push_str("<v>");
                        escape(t, &mut data, true);
                        data.push_str("</v>");
                    }
                    Json::Str(t) => {
                        string_uses += 1;
                        let i = match string_at.get(t) {
                            Some(&i) => i,
                            None => {
                                strings.push(t.clone());
                                string_at.insert(t.clone(), strings.len() - 1);
                                strings.len() - 1
                            }
                        };
                        let _ = write!(data, "<v>{i}</v>");
                    }
                    _ => {}
                }
                data.push_str("</c>");
                if let Some(l) = link {
                    links.push((c, r, l.into()));
                }
            }
            data.push_str("</row>");
        }
        // The sheet, its parts in the order the schema has them.
        let mut x = String::from(HEAD);
        let _ = write!(x, "<worksheet xmlns=\"{MAIN}\" xmlns:r=\"{REL}\">");
        x.push_str("<dimension ref=\"");
        addr(1, 1, &mut x);
        if max_r > 0 {
            x.push(':');
            addr(max_c, max_r, &mut x);
        }
        x.push_str("\"/><sheetViews><sheetView workbookViewId=\"0\"");
        if si == 0 {
            x.push_str(" tabSelected=\"1\"");
        }
        let fr = sh.get("freeze").arr();
        let (fy, fx) = (
            fr.first().and_then(|v| v.num()).unwrap_or(0.0) as u32,
            fr.get(1).and_then(|v| v.num()).unwrap_or(0.0) as u32,
        );
        if fy > 0 || fx > 0 {
            let pane = match (fy > 0, fx > 0) {
                (true, true) => "bottomRight",
                (true, false) => "bottomLeft",
                _ => "topRight",
            };
            x.push('>');
            x.push_str("<pane");
            if fx > 0 {
                let _ = write!(x, " xSplit=\"{fx}\"");
            }
            if fy > 0 {
                let _ = write!(x, " ySplit=\"{fy}\"");
            }
            x.push_str(" topLeftCell=\"");
            addr(fx + 1, fy + 1, &mut x);
            let _ = write!(x, "\" activePane=\"{pane}\" state=\"frozen\"/><selection pane=\"{pane}\"/></sheetView>");
        } else {
            x.push_str("/>");
        }
        x.push_str("</sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>");
        let ncols = widths.len().max(cols.len());
        let mut colx = String::new();
        for i in 0..ncols {
            let col = cols.get(i).unwrap_or(&Json::Null);
            let given = col.get("width").num().filter(|w| *w > 0.0);
            let hidden = col.get("hidden").yes();
            let fit = widths.get(i).copied().unwrap_or(0);
            if given.is_none() && !hidden && fit == 0 && matches!(col.get("s"), Json::Null) {
                continue;
            }
            // Fitted: the longest text and room either side; 6 to 60 characters.
            let w = given.unwrap_or((fit as f64 + 2.0).clamp(6.0, 60.0));
            let _ = write!(colx, "<col min=\"{0}\" max=\"{0}\" width=\"", i + 1);
            json::number(numfmt::round(w * 256.0) / 256.0, &mut colx);
            colx.push_str("\" customWidth=\"1\"");
            if hidden {
                colx.push_str(" hidden=\"1\"");
            }
            let cs = col.get("s");
            if !matches!(cs, Json::Null) {
                let _ = write!(colx, " style=\"{}\"", styles.of(cs, false));
            }
            colx.push_str("/>");
        }
        if !colx.is_empty() {
            let _ = write!(x, "<cols>{colx}</cols>");
        }
        x.push_str("<sheetData>");
        x.push_str(&data);
        x.push_str("</sheetData>");
        let filter = match sh.get("filter") {
            Json::Str(r) => range(r),
            Json::Bool(true) if max_r > 0 => Some(((1, fy.max(1)), (max_c, max_r))),
            _ => None,
        };
        if let Some(((c0, r0), (c1, r1))) = filter {
            x.push_str("<autoFilter ref=\"");
            let mut rf = String::new();
            addr(c0, r0, &mut rf);
            rf.push(':');
            addr(c1, r1, &mut rf);
            x.push_str(&rf);
            x.push_str("\"/>");
            let mut abs = String::from("'");
            abs.push_str(&name.replace('\'', "''"));
            abs.push_str("'!$");
            col_name(c0, &mut abs);
            let _ = write!(abs, "${r0}:$");
            col_name(c1, &mut abs);
            let _ = write!(abs, "${r1}");
            let _ = write!(defined, "<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"{si}\" hidden=\"1\">");
            escape(&abs, &mut defined, false);
            defined.push_str("</definedName>");
        }
        let mut merges: Vec<((u32, u32), (u32, u32))> = Vec::new();
        for m in sh.get("merge").arr() {
            let Some(r) = m.str().and_then(range) else { return Err(Error::BadMerge) };
            if r.0 == r.1 {
                continue;
            }
            let overlaps = |a: &((u32, u32), (u32, u32)), b: &((u32, u32), (u32, u32))| {
                a.0 .0 <= b.1 .0 && b.0 .0 <= a.1 .0 && a.0 .1 <= b.1 .1 && b.0 .1 <= a.1 .1
            };
            if merges.iter().any(|o| overlaps(o, &r)) {
                return Err(Error::BadMerge);
            }
            merges.push(r);
        }
        if !merges.is_empty() {
            let _ = write!(x, "<mergeCells count=\"{}\">", merges.len());
            for ((c0, r0), (c1, r1)) in &merges {
                x.push_str("<mergeCell ref=\"");
                addr(*c0, *r0, &mut x);
                x.push(':');
                addr(*c1, *r1, &mut x);
                x.push_str("\"/>");
            }
            x.push_str("</mergeCells>");
        }
        let mut rels = String::new();
        if !links.is_empty() {
            x.push_str("<hyperlinks>");
            let mut n = 0;
            for (c, r, url) in &links {
                x.push_str("<hyperlink ref=\"");
                addr(*c, *r, &mut x);
                x.push('"');
                if let Some(loc) = url.strip_prefix('#') {
                    x.push_str(" location=\"");
                    escape(loc, &mut x, false);
                    x.push('"');
                } else {
                    n += 1;
                    let _ = write!(x, " r:id=\"rId{n}\"");
                    let _ = write!(rels, "<Relationship Id=\"rId{n}\" Type=\"{REL}/hyperlink\" Target=\"");
                    escape(url, &mut rels, false);
                    rels.push_str("\" TargetMode=\"External\"/>");
                }
                x.push_str("/>");
            }
            x.push_str("</hyperlinks>");
        }
        x.push_str("<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/></worksheet>");
        parts.push((alloc::format!("xl/worksheets/sheet{}.xml", si + 1), x.into_bytes()));
        if !rels.is_empty() {
            let r = alloc::format!("{HEAD}<Relationships xmlns=\"{PKG_REL}\">{rels}</Relationships>");
            parts.push((alloc::format!("xl/worksheets/_rels/sheet{}.xml.rels", si + 1), r.into_bytes()));
        }
    }
    let n = sheets.len();
    // The workbook and what it points to.
    let mut wb = alloc::format!("{HEAD}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{REL}\"><workbookPr/><bookViews><workbookView/></bookViews><sheets>");
    for (i, name) in names.iter().enumerate() {
        wb.push_str("<sheet name=\"");
        escape(name, &mut wb, false);
        let _ = write!(wb, "\" sheetId=\"{0}\" r:id=\"rId{0}\"/>", i + 1);
    }
    wb.push_str("</sheets>");
    if !defined.is_empty() {
        let _ = write!(wb, "<definedNames>{defined}</definedNames>");
    }
    if any_formula {
        wb.push_str("<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/>");
    }
    wb.push_str("</workbook>");
    let mut wr = alloc::format!("{HEAD}<Relationships xmlns=\"{PKG_REL}\">");
    for i in 1..=n {
        let _ = write!(wr, "<Relationship Id=\"rId{i}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>");
    }
    let _ = write!(wr, "<Relationship Id=\"rId{}\" Type=\"{REL}/styles\" Target=\"styles.xml\"/>", n + 1);
    let _ = write!(wr, "<Relationship Id=\"rId{}\" Type=\"{REL}/sharedStrings\" Target=\"sharedStrings.xml\"/>", n + 2);
    wr.push_str("</Relationships>");
    let mut ss =
        alloc::format!("{HEAD}<sst xmlns=\"{MAIN}\" count=\"{string_uses}\" uniqueCount=\"{}\">", strings.len());
    for s in &strings {
        let edge =
            s.starts_with(|c: char| c.is_whitespace()) || s.ends_with(|c: char| c.is_whitespace()) || s.contains('\n');
        ss.push_str(if edge { "<si><t xml:space=\"preserve\">" } else { "<si><t>" });
        escape(s, &mut ss, true);
        ss.push_str("</t></si>");
    }
    ss.push_str("</sst>");
    let mut types = alloc::format!(
        "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>"
    );
    for i in 1..=n {
        let _ = write!(types, "<Override PartName=\"/xl/worksheets/sheet{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>");
    }
    types.push_str("<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
    types.push_str("<Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/>");
    types.push_str("<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>");
    types.push_str("</Types>");
    let top = alloc::format!(
        "{HEAD}<Relationships xmlns=\"{PKG_REL}\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/>\
<Relationship Id=\"rId2\" Type=\"{REL}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
    );
    let app = alloc::format!(
        "{HEAD}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Mote</Application></Properties>"
    );
    let mut all: Vec<(String, Vec<u8>)> = alloc::vec![
        ("[Content_Types].xml".to_string(), types.into_bytes()),
        ("_rels/.rels".into(), top.into_bytes()),
        ("docProps/app.xml".into(), app.into_bytes()),
        ("xl/workbook.xml".into(), wb.into_bytes()),
        ("xl/_rels/workbook.xml.rels".into(), wr.into_bytes()),
        ("xl/styles.xml".into(), styles.xml().into_bytes()),
        ("xl/sharedStrings.xml".into(), ss.into_bytes()),
    ];
    all.extend(parts);
    pack(&all, time)
}

/// Files zipped with `batteries/zip`.
pub fn pack(files: &[(String, Vec<u8>)], time: u32) -> Result<Vec<u8>, Error> {
    let mut frame: Vec<u8> = Vec::new();
    frame.extend((files.len() as u32).to_le_bytes());
    for (name, data) in files {
        frame.extend((name.len() as u32).to_le_bytes());
        frame.extend(name.as_bytes());
        frame.extend((data.len() as u32).to_le_bytes());
        frame.extend(data);
    }
    crate::zip::pack(&frame, time, 6).map_err(|_| Error::TooLarge)
}
