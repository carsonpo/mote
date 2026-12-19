//! `csv` and `xlsx`: tables read and written (`runtime/shared/sheets.mote`,
//! part `SH`; `batteries/xlsx`). A typed read names a shape as its second
//! argument (`csv.records(data, Row)`), and gives that shape's rows.

use super::{handle_of, near, opt, Checker, Type, Y};
use crate::ast::{Expr, Pos};

pub(super) const READER_HAS: &str = "a reader has header, rows, next() and stop()";
const CSV_HAS: &str = "csv has read, records, write, open";
const XLSX_HAS: &str = "xlsx has sheets, rows, records, read, write";

/// What `csv.open` gives: the rows of a large file, a batch at a time. `$of` is what a batch is.
pub(super) fn reader(of: Type) -> Type {
    Y::Rec(vec![
        ("header".into(), Y::Array(Box::new(Y::Str))),
        ("rows".into(), Y::Num),
        ("$reader".into(), Y::Num),
        ("$of".into(), of),
    ])
}

/// What a batch of a reader is.
pub(super) fn reader_of(t: &Type) -> Type {
    match t {
        Y::Rec(fs) => fs.iter().find(|(k, _)| k == "$of").map(|(_, t)| t.clone()).unwrap_or(Y::Unknown),
        _ => Y::Unknown,
    }
}

/// A field that may be left out; `json` too (which `opt` leaves as it is, as `json` holds none).
fn may(t: Type) -> Type {
    match t {
        Y::Unknown => Y::Opt(Box::new(Y::Unknown)),
        t => opt(t),
    }
}

fn o(fields: &[(&str, Type)]) -> Type {
    Y::Rec(fields.iter().map(|(k, t)| (k.to_string(), may(t.clone()))).collect())
}

fn texts() -> Type {
    Y::Array(Box::new(Y::Str))
}

/// What a read of CSV may be told.
fn csv_read_opts() -> Type {
    o(&[
        ("delimiter", Y::Str),
        ("header", Y::Bool),
        ("skip", Y::Num),
        ("encoding", Y::Str),
        ("decimal", Y::Str),
        ("thousands", Y::Str),
        ("dates", Y::Str),
    ])
}

fn csv_write_opts() -> Type {
    o(&[
        ("delimiter", Y::Str),
        ("lineEnd", Y::Str),
        ("bom", Y::Bool),
        ("header", Y::Bool),
        ("columns", texts()),
        ("decimal", Y::Str),
        ("formulas", Y::Bool),
    ])
}

/// A cell of `xlsx.read`.
fn cell() -> Type {
    Y::Rec(vec![
        ("kind".into(), Y::Str),
        ("value".into(), Y::Unknown),
        ("text".into(), Y::Str),
        ("format".into(), Y::Str),
        ("formula".into(), opt(Y::Str)),
        ("link".into(), opt(Y::Str)),
        ("serial".into(), opt(Y::Num)),
    ])
}

fn book() -> Type {
    let sheet = Y::Rec(vec![
        ("name".into(), Y::Str),
        ("hidden".into(), Y::Bool),
        ("range".into(), Y::Str),
        ("merged".into(), texts()),
        ("hiddenRows".into(), Y::Array(Box::new(Y::Num))),
        ("hiddenCols".into(), Y::Array(Box::new(Y::Num))),
        ("rows".into(), Y::Array(Box::new(Y::Array(Box::new(cell()))))),
    ]);
    Y::Rec(vec![
        ("date1904".into(), Y::Bool),
        ("ignored".into(), texts()),
        ("sheets".into(), Y::Array(Box::new(sheet))),
    ])
}

/// The look of a cell or a column, as `xlsx.write` takes it.
fn style_fields() -> Vec<(&'static str, Type)> {
    vec![
        ("format", Y::Str),
        ("bold", Y::Bool),
        ("italic", Y::Bool),
        ("underline", Y::Bool),
        ("color", Y::Str),
        ("fill", Y::Str),
        ("align", Y::Str),
        ("valign", Y::Str),
        ("wrap", Y::Bool),
        ("border", Y::Unknown),
        ("size", Y::Num),
        ("font", Y::Str),
    ]
}

fn sheet_to_write() -> Type {
    let mut column = vec![("key", Y::Str), ("title", Y::Str), ("width", Y::Num), ("hidden", Y::Bool)];
    column.extend(style_fields());
    Y::Rec(vec![
        ("name".into(), opt(Y::Str)),
        ("rows".into(), Y::Unknown),
        ("columns".into(), opt(Y::Array(Box::new(o(&column))))),
        ("widths".into(), opt(Y::Array(Box::new(Y::Num)))),
        ("header".into(), opt(Y::Bool)),
        ("freeze".into(), may(Y::Unknown)),
        ("filter".into(), may(Y::Unknown)),
        ("merge".into(), opt(texts())),
    ])
}

impl Checker {
    /// The data a read takes: text (CSV only), bytes, or a file picked and not read.
    fn table_data(&mut self, a: Option<&Expr>, ns: &str, m: &str, text: bool, p: Pos) {
        let what = if text { "text, bytes or a picked file" } else { "a file's bytes, or a picked file" };
        let Some(a) = a else {
            self.err(p, "H064", &format!("`{ns}.{m}` takes {what}"), None);
            return;
        };
        let t = self.infer(a, None);
        let fits = matches!(t, Y::Bytes | Y::Unknown) || (text && t == Y::Str) || handle_of(&t) == Some("picked");
        if !fits {
            let msg = format!("`{ns}.{m}` takes {what}, and this is {}", self.show(&t));
            let fix = if !text && t == Y::Str {
                Some("a workbook is bytes: fs.bytes(path)?, or the data of a picked file")
            } else {
                None
            };
            self.err(self.at(a), "H064", &msg, fix);
        }
    }

    /// When `a` names a shape (and not a value), the shape's name; a name that is neither is `H280`.
    fn row_shape(&mut self, a: Option<&Expr>, ns: &str, m: &str) -> Option<String> {
        let Some(Expr::Id(n, at)) = a else { return None };
        if self.lookup(n).is_some() {
            return None;
        }
        if !self.shapes.contains_key(n) {
            let msg =
                format!("`{n}` is not a shape: `{ns}.{m}(data, Row)` takes the name of the shape each row is to be");
            let fix = near(n, self.shapes.keys().map(|s| s.as_str()))
                .map(|s| format!("write `{s}`"))
                .unwrap_or_else(|| format!("declare it: `shape {n}`, a field for each column"));
            self.err(*at, "H280", &msg, Some(&fix));
            return None;
        }
        // Each field is what a cell holds: one value.
        let fields = self.shapes.get(n).cloned().unwrap_or_default();
        for (k, t) in &fields {
            let base = match t {
                Y::Opt(t) => &**t,
                t => t,
            };
            if !matches!(base, Y::Str | Y::Num | Y::Bool | Y::Unknown) {
                let msg = format!("`{n}.{k}` is {}: a cell holds one value", self.show(t));
                let fix =
                    "give the field string, number, bool, time (a date) or json, each with `?` if it may be empty";
                self.err(*at, "H281", &msg, Some(fix));
            }
        }
        Some(n.clone())
    }

    fn table_opts(&mut self, a: Option<&Expr>, want: &Type, what: &str) {
        if let Some(a) = a {
            self.fit(a, want, what);
        }
    }

    pub(super) fn csv_call(&mut self, m: &str, args: &[Expr], p: Pos) -> Type {
        let rows = |shape: &Option<String>| match shape {
            Some(n) => Y::Array(Box::new(Y::Shape(n.clone()))),
            None => Y::Array(Box::new(Y::Unknown)),
        };
        match m {
            "read" => {
                self.table_data(args.first(), "csv", m, true, p);
                self.table_opts(args.get(1), &csv_read_opts(), "the choices of `csv.read`");
                self.too_many(args, 2, "csv.read(data, {delimiter, skip, encoding})", p);
                Y::Fail(Box::new(Y::Array(Box::new(texts()))))
            }
            "records" => {
                self.table_data(args.first(), "csv", m, true, p);
                let shape = self.row_shape(args.get(1), "csv", m);
                let at = if shape.is_some() { 2 } else { 1 };
                self.table_opts(args.get(at), &csv_read_opts(), "the choices of `csv.records`");
                self.too_many(
                    args,
                    at + 1,
                    "csv.records(data, Row, {delimiter, header, decimal, thousands, dates})",
                    p,
                );
                Y::Fail(Box::new(rows(&shape)))
            }
            "open" => {
                if let Some(a) = args.first() {
                    let t = self.infer(a, None);
                    let fits =
                        matches!(t, Y::Bytes | Y::Unknown | Y::Str | Y::Rec(_)) || handle_of(&t) == Some("picked");
                    if !fits {
                        let msg = format!(
                            "`csv.open` takes text, bytes, a picked file or {{path}}, and this is {}",
                            self.show(&t)
                        );
                        self.err(self.at(a), "H064", &msg, None);
                    }
                } else {
                    self.err(p, "H064", "`csv.open` takes a picked file, bytes, text, or {path} on the back end", None);
                }
                let shape = self.row_shape(args.get(1), "csv", m);
                let at = if shape.is_some() { 2 } else { 1 };
                self.table_opts(args.get(at), &csv_read_opts(), "the choices of `csv.open`");
                self.too_many(args, at + 1, "csv.open(file, Row, {delimiter, header})", p);
                let of = match &shape {
                    Some(_) => rows(&shape),
                    None => Y::Array(Box::new(texts())),
                };
                Y::Fail(Box::new(reader(of)))
            }
            "write" => {
                match args.first() {
                    Some(a) => {
                        let t = self.infer(a, None);
                        if !matches!(t, Y::Array(_) | Y::Unknown) {
                            let msg = format!(
                                "`csv.write` takes a list of rows (lists or records), and this is {}",
                                self.show(&t)
                            );
                            self.err(self.at(a), "H064", &msg, None);
                        }
                    }
                    None => self.err(p, "H064", "`csv.write` takes a list of rows (lists or records)", None),
                }
                self.table_opts(args.get(1), &csv_write_opts(), "the choices of `csv.write`");
                self.too_many(args, 2, "csv.write(rows, {delimiter, lineEnd, bom, columns, formulas})", p);
                Y::Str
            }
            _ => {
                let fix = match m {
                    "parse" | "load" | "rows" => "write `csv.read` (lists) or `csv.records` (records by the header)",
                    "stringify" | "format" | "save" => "write `csv.write`, then fs.save(text, \"a.csv\")",
                    "stream" => "write `csv.open`",
                    _ => CSV_HAS,
                };
                self.err(p, "H063", &format!("csv has no `{m}`"), Some(fix));
                Y::Unknown
            }
        }
    }

    pub(super) fn xlsx_call(&mut self, m: &str, args: &[Expr], p: Pos) -> Type {
        let sheet = || ("sheet", Y::Unknown);
        match m {
            "sheets" => {
                self.table_data(args.first(), "xlsx", m, false, p);
                self.too_many(args, 1, "xlsx.sheets(data)", p);
                let s = Y::Rec(vec![("name".into(), Y::Str), ("hidden".into(), Y::Bool), ("range".into(), Y::Str)]);
                Y::Fail(Box::new(Y::Array(Box::new(s))))
            }
            "rows" => {
                self.table_data(args.first(), "xlsx", m, false, p);
                self.table_opts(args.get(1), &o(&[sheet(), ("shown", Y::Bool)]), "the choices of `xlsx.rows`");
                self.too_many(args, 2, "xlsx.rows(data, {sheet, shown})", p);
                Y::Fail(Box::new(Y::Array(Box::new(Y::Array(Box::new(Y::Unknown))))))
            }
            "records" => {
                self.table_data(args.first(), "xlsx", m, false, p);
                let shape = self.row_shape(args.get(1), "xlsx", m);
                let at = if shape.is_some() { 2 } else { 1 };
                let opts = o(&[
                    sheet(),
                    ("header", Y::Unknown),
                    ("decimal", Y::Str),
                    ("thousands", Y::Str),
                    ("dates", Y::Str),
                ]);
                self.table_opts(args.get(at), &opts, "the choices of `xlsx.records`");
                self.too_many(args, at + 1, "xlsx.records(data, Row, {sheet, header})", p);
                Y::Fail(Box::new(match shape {
                    Some(n) => Y::Array(Box::new(Y::Shape(n))),
                    None => Y::Array(Box::new(Y::Unknown)),
                }))
            }
            "read" => {
                self.table_data(args.first(), "xlsx", m, false, p);
                self.table_opts(args.get(1), &o(&[sheet()]), "the choices of `xlsx.read`");
                self.too_many(args, 2, "xlsx.read(data, {sheet})", p);
                Y::Fail(Box::new(book()))
            }
            "write" => {
                match args.first() {
                    Some(a) => {
                        self.fit(a, &Y::Array(Box::new(sheet_to_write())), "the sheets `xlsx.write` takes");
                    }
                    None => self.err(p, "H064", "`xlsx.write` takes a list of sheets, [{name, rows}]", None),
                }
                self.table_opts(args.get(1), &o(&[("formulas", Y::Bool)]), "the choices of `xlsx.write`");
                self.too_many(args, 2, "xlsx.write([{name, rows, columns}], {formulas})", p);
                Y::Fail(Box::new(Y::Bytes))
            }
            _ => {
                let fix = match m {
                    "parse" | "load" | "open" => "write `xlsx.rows`, `xlsx.records` or `xlsx.read`",
                    "save" | "export" | "make" => "write `xlsx.write`, then fs.save(bytes, \"a.xlsx\")",
                    _ => XLSX_HAS,
                };
                self.err(p, "H063", &format!("xlsx has no `{m}`"), Some(fix));
                Y::Unknown
            }
        }
    }

    fn too_many(&mut self, args: &[Expr], most: usize, form: &str, p: Pos) {
        if args.len() > most {
            self.err(p, "H064", &format!("this takes at most {most} values"), Some(form));
        }
    }
}
