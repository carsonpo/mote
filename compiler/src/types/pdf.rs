//! What the checker knows of `pdf` (batteries/pdf, docs/pdf.md): the parts a
//! document is made of, which are made at once, and the calls that make,
//! read and change PDF files, which wait and can fail. Its ids are H270 to
//! H279.

use super::*;

/// The parts, in no order; each is a record the battery reads.
pub const PARTS: &[&str] = &[
    "heading",
    "text",
    "list",
    "table",
    "image",
    "space",
    "rule",
    "pageBreak",
    "rect",
    "line",
    "circle",
    "path",
    "group",
    "link",
    "bookmark",
];

/// The calls that wait, in the battery's order (`call` in batteries/pdf/core.rs).
pub const CALLS: &[&str] = &[
    "make", "measure", "info", "read", "words", "images", "fields", "fill", "flatten", "merge", "pages", "rotate",
    "stamp",
];

const ALL: &str = "pdf has make, measure, info, read, words, images, fields, fill, flatten, merge, pages, rotate, stamp; and the parts heading, text, list, table, image, space, rule, pageBreak, rect, line, circle, path, group, link, bookmark";

/// What a document is made of.
pub fn part() -> Type {
    Y::Rec(vec![("pdf".into(), Y::Str)])
}

fn parts() -> Type {
    Y::Array(Box::new(part()))
}

/// A field that may be left out (one of any type too: `opt` leaves `json` as it is).
fn o(k: &str, t: Type) -> (String, Type) {
    (k.to_string(), if t == Y::Unknown { Y::Opt(Box::new(Y::Unknown)) } else { opt(t) })
}

fn nums() -> Type {
    Y::Array(Box::new(Y::Num))
}

fn strs() -> Type {
    Y::Array(Box::new(Y::Str))
}

/// How text is set: a paragraph's, a heading's, a list's, a run's.
fn text_style(more: Vec<(String, Type)>) -> Type {
    let mut fs = vec![
        o("font", Y::Str),
        o("size", Y::Num),
        o("bold", Y::Bool),
        o("italic", Y::Bool),
        o("color", Y::Str),
        o("link", Y::Str),
        o("underline", Y::Bool),
        o("align", Y::Str),
        o("lineHeight", Y::Num),
        o("at", nums()),
        o("width", Y::Num),
        o("indent", Y::Num),
        o("spaceBefore", Y::Num),
        o("spaceAfter", Y::Num),
        o("opacity", Y::Num),
        o("rotate", Y::Num),
        o("baseline", Y::Bool),
        o("scaleX", Y::Num),
        o("scaleY", Y::Num),
        o("skew", Y::Num),
    ];
    fs.extend(more);
    Y::Rec(fs)
}

/// How a shape is drawn.
fn shape_style(more: Vec<(String, Type)>) -> Type {
    let gradient =
        Y::Rec(vec![("colors".into(), strs()), o("stops", nums()), o("angle", Y::Num), o("radial", Y::Bool)]);
    let mut fs = vec![
        o("fill", Y::Str),
        o("stroke", Y::Str),
        o("lineWidth", Y::Num),
        o("dash", nums()),
        o("cap", Y::Str),
        o("join", Y::Str),
        o("opacity", Y::Num),
        o("gradient", gradient),
        o("link", Y::Str),
        o("rule", Y::Str),
    ];
    fs.extend(more);
    Y::Rec(fs)
}

fn document() -> Type {
    Y::Rec(vec![
        o("title", Y::Str),
        o("author", Y::Str),
        o("subject", Y::Str),
        o("keywords", Y::Str),
        o("creator", Y::Str),
        o("lang", Y::Str),
        o("size", Y::Unknown),
        o("landscape", Y::Bool),
        o("margin", Y::Unknown),
        o("font", Y::Str),
        o("fontSize", Y::Num),
        o("color", Y::Str),
        o("lineHeight", Y::Num),
        o("fonts", Y::Unknown),
        o("header", parts()),
        o("footer", parts()),
        o("outline", Y::Bool),
        o("trim", nums()),
        o("bleed", nums()),
    ])
}

fn info() -> Type {
    let s = |k: &str| (k.to_string(), Y::Str);
    let page = Y::Rec(vec![("width".into(), Y::Num), ("height".into(), Y::Num), ("rotate".into(), Y::Num)]);
    let entry = Y::Rec(vec![s("title"), ("page".into(), Y::Num), ("level".into(), Y::Num)]);
    Y::Rec(vec![
        s("version"),
        ("pages".into(), Y::Array(Box::new(page))),
        s("title"),
        s("author"),
        s("subject"),
        s("keywords"),
        s("creator"),
        s("producer"),
        s("created"),
        s("modified"),
        ("outline".into(), Y::Array(Box::new(entry))),
        ("form".into(), Y::Bool),
        ("tagged".into(), Y::Bool),
        ("repaired".into(), Y::Bool),
        ("encrypted".into(), Y::Bool),
    ])
}

fn boxed(mut fs: Vec<(String, Type)>) -> Type {
    for k in ["x", "y", "width", "height"] {
        fs.push((k.into(), Y::Num));
    }
    Y::Rec(fs)
}

fn field() -> Type {
    let b = |k: &str| (k.to_string(), Y::Bool);
    boxed(vec![
        ("name".into(), Y::Str),
        ("kind".into(), Y::Str),
        ("value".into(), Y::Str),
        b("checked"),
        ("options".into(), strs()),
        ("page".into(), Y::Num),
        b("readOnly"),
        b("required"),
        b("multiline"),
        b("multiple"),
        ("maxLength".into(), Y::Num),
    ])
}

/// What a call says to write instead of a name pdf does not have.
fn habit(m: &str) -> &'static str {
    match m {
        "create" | "document" | "write" | "save" | "build" | "render" | "new" => {
            "write `pdf.make(parts, options)`: the file's bytes"
        }
        "open" | "load" | "parse" | "metadata" | "pageCount" => "write `pdf.info(b)`: its pages, metadata and outline",
        "extract" | "extractText" | "getText" | "textContent" | "content" => {
            "write `pdf.read(b)`: the text of each page; `pdf.words(b)` with where each word is"
        }
        "split" | "extractPages" | "select" | "pick" | "reorder" | "remove" | "copy" => {
            "write `pdf.pages(b, [0, 2])`: a new file of those pages, in that order"
        }
        "combine" | "concat" | "join" | "append" | "addPage" => "write `pdf.merge([a, b])`",
        "watermark" | "overlay" | "sign" | "draw" | "annotate" | "header" | "footer" | "number" => {
            "write `pdf.stamp(b, parts, {pages})`: parts drawn over pages that are there"
        }
        "form" | "getFields" | "getForm" | "formFields" => "write `pdf.fields(b)`",
        "setFields" | "setField" | "fillForm" => "write `pdf.fill(b, {Name: \"Ada\"})`",
        "page" | "newPage" | "pagebreak" | "break" => "write `pdf.pageBreak()`",
        "paragraph" | "p" | "span" => "write `pdf.text(\"…\", {…})`",
        "img" | "picture" | "photo" => "write `pdf.image(bytes, {width})`",
        "h1" | "title" => "write `pdf.heading(\"…\", {level: 1})`",
        "hr" | "divider" | "separator" => "write `pdf.rule()`",
        "spacer" | "gap" => "write `pdf.space(12)`",
        "rectangle" | "box" => "write `pdf.rect(x, y, width, height, {fill})`",
        "ellipse" | "dot" => "write `pdf.circle(x, y, r, {ry})`",
        "svg" | "shape" | "polygon" => "write `pdf.path(\"M 0 0 L 10 10 Z\", {fill})`",
        "width" | "textWidth" | "wrap" => {
            "write `pdf.measure(text, {size, width})`: its width, and its lines in a width"
        }
        "pictures" | "extractImages" => "write `pdf.images(b)`",
        "turn" => "write `pdf.rotate(b, 90)`",
        _ => ALL,
    }
}

impl Checker {
    pub(super) fn pdf_call(&mut self, e: &Expr, callee: &Expr, args: &[Expr]) -> Option<Type> {
        let Expr::Member(base, m, _) = callee else { return None };
        let Expr::Id(ns, _) = &**base else { return None };
        if ns != "pdf" || self.lookup(ns).is_some() {
            return None;
        }
        let p = self.at(e);
        let n = |k: &str| o(k, Y::Num);
        let (takes, least, out, form): (Vec<Type>, usize, Type, &str) = match m.as_str() {
            "heading" => (
                vec![Y::Str, text_style(vec![n("level"), o("id", Y::Str), o("bookmark", Y::Bool)])],
                1,
                part(),
                "pdf.heading(\"Invoice\", {level: 1})",
            ),
            "text" => (vec![Y::Unknown, text_style(vec![])], 1, part(), "pdf.text(\"…\", {size, bold, align})"),
            "list" => (
                vec![Y::Array(Box::new(Y::Unknown)), text_style(vec![o("ordered", Y::Bool), n("start")])],
                1,
                part(),
                "pdf.list([\"one\", \"two\"], {ordered: true})",
            ),
            "table" => {
                let options = text_style(vec![
                    n("head"),
                    o("widths", nums()),
                    o("align", strs()),
                    n("padding"),
                    n("border"),
                    o("borderColor", Y::Str),
                    o("lines", Y::Str),
                    o("headFill", Y::Str),
                    o("headColor", Y::Str),
                    o("stripe", Y::Str),
                ]);
                // (`align` is a list here: one for each column.)
                let options = match options {
                    Y::Rec(mut fs) => {
                        fs.retain(|f| f.0 != "align" || matches!(&f.1, Y::Opt(t) if matches!(**t, Y::Array(_))));
                        Y::Rec(fs)
                    }
                    t => t,
                };
                (
                    vec![Y::Array(Box::new(Y::Unknown)), options],
                    1,
                    part(),
                    "pdf.table(rows, {head: 1, widths: [3, 1, 1], align: [\"left\", \"right\", \"right\"]})",
                )
            }
            "image" => (
                vec![
                    Y::Unknown,
                    Y::Rec(vec![
                        n("width"),
                        n("height"),
                        o("align", Y::Str),
                        o("at", nums()),
                        o("link", Y::Str),
                        n("opacity"),
                        n("rotate"),
                        n("spaceAfter"),
                    ]),
                ],
                1,
                part(),
                "pdf.image(bytes, {width: 120}): a JPEG's or PNG's bytes, or an image",
            ),
            "space" => (vec![Y::Num], 1, part(), "pdf.space(12): that many points down the page"),
            "rule" => (
                vec![Y::Rec(vec![n("lineWidth"), o("color", Y::Str), n("space"), o("at", nums()), n("length")])],
                0,
                part(),
                "pdf.rule({color: \"#ccc\"})",
            ),
            "pageBreak" => (
                vec![Y::Rec(vec![
                    o("size", Y::Unknown),
                    o("landscape", Y::Bool),
                    o("margin", Y::Unknown),
                    o("trim", nums()),
                    o("bleed", nums()),
                ])],
                0,
                part(),
                "pdf.pageBreak(), or pdf.pageBreak({size: \"A4\", landscape: true})",
            ),
            "rect" => (
                vec![Y::Num, Y::Num, Y::Num, Y::Num, shape_style(vec![n("radius")])],
                4,
                part(),
                "pdf.rect(x, y, width, height, {fill, stroke, radius})",
            ),
            "line" => (
                vec![Y::Num, Y::Num, Y::Num, Y::Num, shape_style(vec![])],
                4,
                part(),
                "pdf.line(x1, y1, x2, y2, {stroke, lineWidth, dash})",
            ),
            "circle" => {
                (vec![Y::Num, Y::Num, Y::Num, shape_style(vec![n("ry")])], 3, part(), "pdf.circle(x, y, r, {fill})")
            }
            "path" => (vec![Y::Str, shape_style(vec![])], 1, part(), "pdf.path(\"M 10 10 L 90 10 L 50 80 Z\", {fill})"),
            "group" => (
                vec![
                    parts(),
                    Y::Rec(vec![
                        o("translate", nums()),
                        n("rotate"),
                        o("scale", Y::Unknown),
                        o("clip", Y::Unknown),
                        n("opacity"),
                    ]),
                ],
                1,
                part(),
                "pdf.group(parts, {translate: [x, y], rotate, scale, clip, opacity})",
            ),
            "link" => (vec![Y::Str, Y::Num, Y::Num, Y::Num, Y::Num], 5, part(), "pdf.link(url, x, y, width, height)"),
            "bookmark" => (vec![Y::Str, Y::Num], 1, part(), "pdf.bookmark(\"Chapter 2\", 1)"),
            "make" => (
                vec![parts(), document()],
                1,
                Y::Fail(Box::new(Y::Bytes)),
                "pdf.make(parts, {title, size, margin, header, footer, fonts})",
            ),
            "measure" => {
                let style = Y::Rec(vec![
                    o("font", Y::Str),
                    n("size"),
                    o("bold", Y::Bool),
                    o("italic", Y::Bool),
                    n("width"),
                    o("fonts", Y::Unknown),
                ]);
                let line = Y::Rec(vec![("text".into(), Y::Str), ("width".into(), Y::Num)]);
                let out = Y::Rec(vec![
                    ("width".into(), Y::Num),
                    ("ascent".into(), Y::Num),
                    ("descent".into(), Y::Num),
                    ("has".into(), Y::Bool),
                    ("lines".into(), Y::Array(Box::new(line))),
                ]);
                (vec![Y::Unknown, style], 1, Y::Fail(Box::new(out)), "pdf.measure(\"words\", {size: 11, width: 200})")
            }
            "info" => (vec![Y::Bytes], 1, Y::Fail(Box::new(info())), "pdf.info(b): its pages, metadata and outline"),
            "read" => (
                vec![Y::Bytes, Y::Unknown],
                1,
                Y::Fail(Box::new(strs())),
                "pdf.read(b): the text of each page; pdf.read(b, [0]) of the first",
            ),
            "words" => (
                vec![Y::Bytes, Y::Unknown],
                1,
                Y::Fail(Box::new(Y::Array(Box::new(boxed(vec![("text".into(), Y::Str), ("page".into(), Y::Num)]))))),
                "pdf.words(b, 0): each word of page 0 with its box",
            ),
            "images" => {
                let place = boxed(vec![]);
                let pic = Y::Rec(vec![
                    ("page".into(), Y::Num),
                    ("format".into(), Y::Str),
                    ("width".into(), Y::Num),
                    ("height".into(), Y::Num),
                    ("place".into(), place),
                    ("data".into(), Y::Bytes),
                ]);
                (
                    vec![Y::Bytes, Y::Unknown],
                    1,
                    Y::Fail(Box::new(Y::Array(Box::new(pic)))),
                    "pdf.images(b, 0): the pictures page 0 draws",
                )
            }
            "fields" => {
                (vec![Y::Bytes], 1, Y::Fail(Box::new(Y::Array(Box::new(field())))), "pdf.fields(b): the form's fields")
            }
            "fill" => (
                vec![Y::Bytes, Y::Unknown, Y::Rec(vec![o("flatten", Y::Bool)])],
                2,
                Y::Fail(Box::new(Y::Bytes)),
                "pdf.fill(b, {Name: \"Ada\", Agree: true}, {flatten: true})",
            ),
            "flatten" => (vec![Y::Bytes], 1, Y::Fail(Box::new(Y::Bytes)), "pdf.flatten(b)"),
            "merge" => (vec![Y::Array(Box::new(Y::Bytes))], 1, Y::Fail(Box::new(Y::Bytes)), "pdf.merge([a, b])"),
            "pages" => (
                vec![Y::Bytes, nums()],
                2,
                Y::Fail(Box::new(Y::Bytes)),
                "pdf.pages(b, [2, 0, 1]): those pages, in that order",
            ),
            "rotate" => (
                vec![Y::Bytes, Y::Num, nums()],
                2,
                Y::Fail(Box::new(Y::Bytes)),
                "pdf.rotate(b, 90), or pdf.rotate(b, 90, [0, 2])",
            ),
            "stamp" => (
                vec![Y::Bytes, parts(), Y::Rec(vec![o("pages", nums()), o("under", Y::Bool), o("fonts", Y::Unknown)])],
                2,
                Y::Fail(Box::new(Y::Bytes)),
                "pdf.stamp(b, [pdf.text(\"DRAFT\", {at: [100, 400]})], {pages: [0]})",
            ),
            _ => {
                self.each(args);
                self.err(p, "H270", &format!("pdf has no `{m}`"), Some(habit(m)));
                return Some(Y::Unknown);
            }
        };
        if args.len() < least || args.len() > takes.len() {
            self.err(p, "H271", &format!("`pdf.{m}` is called another way"), Some(form));
        }
        for (a, t) in args.iter().zip(&takes) {
            if *t == Y::Unknown {
                let got = self.infer(a, None);
                // A picture named by its file's name has not been read.
                if m == "image" && got == Y::Str {
                    let fix = "give its bytes: `net.bytes(\"logo.png\")?`, a file picked, or an image";
                    self.err(
                        self.at(a),
                        "H275",
                        "`pdf.image` takes a picture's bytes or an image, not a text",
                        Some(fix),
                    );
                }
                continue;
            }
            self.fit(a, t, &format!("what `pdf.{m}` takes"));
        }
        for a in args {
            self.pdf_literals(a);
        }
        if m == "rotate" {
            let angle = match args.get(1) {
                Some(Expr::Num(v)) => v.parse::<f64>().ok(),
                Some(Expr::Unary("-", v)) => match &**v {
                    Expr::Num(v) => v.parse::<f64>().ok(),
                    _ => None,
                },
                _ => None,
            };
            if let Some(v) = angle {
                if v % 90.0 != 0.0 {
                    self.err(
                        self.at(&args[1]),
                        "H273",
                        "a page turns by a multiple of 90 degrees",
                        Some("90, 180, 270, or -90"),
                    );
                }
            }
        }
        Some(out)
    }

    /// The words that must be one of a few, and colours, where they are written out.
    fn pdf_literals(&mut self, e: &Expr) {
        let Expr::Object(fs) = e else { return };
        for (k, v) in fs {
            let Expr::Str(s) = v else {
                if let Expr::Object(_) = v {
                    self.pdf_literals(v);
                }
                continue;
            };
            let p = self.at(v);
            let among: Option<&[&str]> = match k.as_str() {
                "align" => Some(&["left", "right", "center", "justify"]),
                "lines" => Some(&["rows", "grid", "none"]),
                "cap" => Some(&["butt", "round", "square"]),
                "join" => Some(&["miter", "round", "bevel"]),
                "rule" => Some(&["nonzero", "evenodd"]),
                "size" => Some(&["A3", "A4", "A5", "A6", "B5", "letter", "legal", "tabloid", "executive"]),
                _ => None,
            };
            if let Some(words) = among {
                let found = if k == "size" {
                    words.iter().any(|w| w.eq_ignore_ascii_case(s))
                } else {
                    words.contains(&s.as_str())
                };
                if !found {
                    let msg = format!("`{s}` is not a `{k}`");
                    let fix = if k == "size" {
                        format!("{}, or [width, height] in points", words.join(", "))
                    } else {
                        words.join(", ")
                    };
                    self.err(p, "H272", &msg, Some(&fix));
                }
            }
            if matches!(k.as_str(), "color" | "fill" | "stroke" | "borderColor" | "headFill" | "headColor" | "stripe")
                && !pdf_colour(s)
            {
                let msg = format!("`{s}` is not a colour");
                self.err(p, "H274", &msg, Some("#rgb, #rrggbb, a name such as black or navy, or none"));
            }
        }
    }
}

/// The colours the battery reads (`color` in batteries/pdf/layout.rs).
fn pdf_colour(s: &str) -> bool {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        return matches!(h.len(), 3 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit());
    }
    matches!(
        s.to_ascii_lowercase().as_str(),
        "none"
            | "transparent"
            | "black"
            | "white"
            | "gray"
            | "grey"
            | "silver"
            | "red"
            | "green"
            | "blue"
            | "yellow"
            | "orange"
            | "purple"
            | "navy"
            | "teal"
            | "maroon"
    )
}
