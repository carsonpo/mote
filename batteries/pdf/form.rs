//! Interactive forms (12.7): their fields read, filled and flattened.
//!
//! Filling sets each field's value and makes its look again: a text field
//! or a choice gets a new appearance stream (in the font its default
//! appearance names, when that is a simple font whose encoding has every
//! character, else in Helvetica), and a check box or radio button is turned
//! to the state asked for, whose look the form already has. A value with a
//! character Helvetica's encoding lacks is drawn as `?` and the form is
//! marked `NeedAppearances`, so a viewer that can draws it again itself. A
//! form also described in XFA has that description taken out, so that every
//! viewer shows the fields as filled. Flattening draws each widget's look
//! into its page and takes the fields away.

use super::edit::{self, Changes};
use super::file::{Doc, Page};
use super::json::{Out, J};
use super::obj::{Dict, Obj, W};
use super::{fail, Error, Result};
use alloc::string::String;
use alloc::vec::Vec;

/// A field with a value: its full name, its dictionary's number, what it
/// inherits, and its widgets.
pub struct Field {
    pub name: String,
    pub r: u32,
    pub kind: Vec<u8>,
    pub flags: u32,
    pub value: Obj,
    pub options: Vec<(String, String)>,
    pub da: String,
    pub q: i64,
    pub max_len: Option<i64>,
    pub widgets: Vec<u32>,
}

/// Every field that holds a value, in the order of the form's tree.
pub fn all(doc: &Doc, ch: Option<&Changes>) -> Vec<Field> {
    let mut out = Vec::new();
    let get = |o: &Obj| -> Option<Dict> {
        match (ch, o) {
            (Some(c), o) => c.dict(doc, o),
            (None, o) => doc.dict(o),
        }
    };
    let Some(cat) = doc.catalog() else { return out };
    let Some(form) = get(cat.get(b"AcroForm")) else { return out };
    let default_da =
        doc.res(form.get(b"DA")).as_str().map(|s| String::from_utf8_lossy(s).into_owned()).unwrap_or_default();
    let mut seen = Vec::new();
    #[allow(clippy::too_many_arguments)]
    fn walk(
        doc: &Doc,
        get: &dyn Fn(&Obj) -> Option<Dict>,
        node: &Obj,
        prefix: &str,
        inherited: (Vec<u8>, u32, Obj, String, i64),
        seen: &mut Vec<u32>,
        out: &mut Vec<Field>,
        depth: usize,
    ) {
        let Obj::Ref(n, _) = node else { return };
        if seen.contains(n) || depth > 32 {
            return;
        }
        seen.push(*n);
        let Some(d) = get(node) else { return };
        let t = doc.res(d.get(b"T")).as_str().map(super::obj::text_of);
        let name = match &t {
            Some(t) if prefix.is_empty() => t.clone(),
            Some(t) => alloc::format!("{prefix}.{t}"),
            None => String::from(prefix),
        };
        let kind = doc.res(d.get(b"FT")).as_name().map(|v| v.to_vec()).unwrap_or(inherited.0.clone());
        let flags = doc.num(d.get(b"Ff")).map(|v| v as u32).unwrap_or(inherited.1);
        let value = if d.has(b"V") { doc.res(d.get(b"V")) } else { inherited.2.clone() };
        let da = doc
            .res(d.get(b"DA"))
            .as_str()
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .unwrap_or(inherited.3.clone());
        let q = doc.num(d.get(b"Q")).map(|v| v as i64).unwrap_or(inherited.4);
        let kids: Vec<Obj> = doc.res(d.get(b"Kids")).as_arr().map(|k| k.to_vec()).unwrap_or_default();
        // Kids with names are fields; kids without are this field's widgets.
        let named: Vec<&Obj> = kids.iter().filter(|k| get(k).is_some_and(|kd| kd.has(b"T"))).collect();
        if !named.is_empty() {
            for k in named {
                walk(doc, get, k, &name, (kind.clone(), flags, value.clone(), da.clone(), q), seen, out, depth + 1);
            }
            return;
        }
        let mut widgets = Vec::new();
        if kids.is_empty() {
            widgets.push(*n);
        } else {
            for k in &kids {
                if let Obj::Ref(kn, _) = k {
                    widgets.push(*kn);
                }
            }
        }
        let mut options = Vec::new();
        for o in doc.res(d.get(b"Opt")).as_arr().unwrap_or(&[]) {
            match doc.res(o) {
                Obj::Str(s) => {
                    let t = super::obj::text_of(&s);
                    options.push((t.clone(), t));
                }
                Obj::Arr(pair) if pair.len() >= 2 => {
                    let e = doc.res(&pair[0]).as_str().map(super::obj::text_of).unwrap_or_default();
                    let shown = doc.res(&pair[1]).as_str().map(super::obj::text_of).unwrap_or_default();
                    options.push((e, shown));
                }
                _ => {}
            }
        }
        let max_len = doc.num(d.get(b"MaxLen")).map(|v| v as i64);
        out.push(Field { name, r: *n, kind, flags, value, options, da, q, max_len, widgets });
    }
    for f in doc.res(form.get(b"Fields")).as_arr().unwrap_or(&[]) {
        walk(doc, &get, f, "", (Vec::new(), 0, Obj::Null, default_da.clone(), 0), &mut seen, &mut out, 0);
    }
    out
}

fn kind_of(f: &Field) -> &'static str {
    match f.kind.as_slice() {
        b"Tx" => "text",
        b"Btn" if f.flags & (1 << 16) != 0 => "button",
        b"Btn" if f.flags & (1 << 15) != 0 => "radio",
        b"Btn" => "check",
        b"Ch" => "choice",
        b"Sig" => "signature",
        _ => "other",
    }
}

/// A widget's states other than Off (a check box's or radio button's "on" names).
fn states(doc: &Doc, w: &Dict) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if let Some(ap) = doc.dict(w.get(b"AP")) {
        for k in [&b"N"[..], b"D"] {
            if let Some(n) = doc.dict(ap.get(k)) {
                for (name, _) in &n.0 {
                    if name != b"Off" && !out.contains(name) {
                        out.push(name.clone());
                    }
                }
            }
        }
    }
    out
}

fn value_text(doc: &Doc, v: &Obj) -> String {
    match doc.res(v) {
        Obj::Str(s) => super::obj::text_of(&s),
        Obj::Name(n) => String::from_utf8_lossy(&n).into_owned(),
        Obj::Arr(xs) => xs.iter().map(|x| value_text(doc, x)).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

/// The page each widget is on, by the widget's number.
fn widget_pages(doc: &Doc, pages: &[Page]) -> alloc::collections::BTreeMap<u32, usize> {
    let mut at = alloc::collections::BTreeMap::new();
    for (i, p) in pages.iter().enumerate() {
        for a in doc.res(p.dict.get(b"Annots")).as_arr().unwrap_or(&[]) {
            if let Obj::Ref(n, _) = a {
                at.insert(*n, i);
            }
        }
    }
    at
}

/// The fields, as JSON.
pub fn fields(doc: &Doc) -> Vec<u8> {
    let pages = doc.pages();
    let on_page = widget_pages(doc, &pages);
    let mut o = Out::default();
    o.raw("[");
    for f in all(doc, None) {
        let kind = kind_of(&f);
        let first = f.widgets.first().and_then(|w| doc.dict(&Obj::Ref(*w, 0))).unwrap_or_default();
        let mut options: Vec<String> = f.options.iter().map(|e| e.0.clone()).collect();
        let mut checked = false;
        let mut value = value_text(doc, &f.value);
        if kind == "check" || kind == "radio" {
            for w in &f.widgets {
                if let Some(wd) = doc.dict(&Obj::Ref(*w, 0)) {
                    for s in states(doc, &wd) {
                        let s = String::from_utf8_lossy(&s).into_owned();
                        if !options.contains(&s) {
                            options.push(s);
                        }
                    }
                }
            }
            if value == "Off" {
                value = String::new();
            }
            checked = !value.is_empty();
        }
        let page = f.widgets.iter().find_map(|w| on_page.get(w).copied());
        o.next().raw("{").key("name").str(&f.name).key("kind").str(kind).key("value").str(&value);
        o.key("checked").raw(if checked { "true" } else { "false" });
        o.key("options").raw("[");
        for opt in &options {
            o.next().str(opt);
        }
        o.raw("]");
        o.key("page").num(page.map(|p| p as f64).unwrap_or(-1.0));
        // Where its first widget is, as the page is shown.
        let (mut x, mut y, mut w, mut h) = (0.0, 0.0, 0.0, 0.0);
        if let (Some(r), Some(pi)) = (doc.rect(first.get(b"Rect")), page) {
            let view = super::read::viewer(doc, &pages[pi]);
            let (ax, ay) = view(r[0], r[1]);
            let (bx, by) = view(r[2], r[3]);
            x = ax.min(bx);
            y = ay.min(by);
            w = (ax - bx).abs();
            h = (ay - by).abs();
        }
        o.key("x").num(x).key("y").num(y).key("width").num(w).key("height").num(h);
        o.key("readOnly").raw(if f.flags & 1 != 0 { "true" } else { "false" });
        o.key("required").raw(if f.flags & 2 != 0 { "true" } else { "false" });
        o.key("multiline").raw(if kind == "text" && f.flags & (1 << 12) != 0 { "true" } else { "false" });
        o.key("multiple").raw(if kind == "choice" && f.flags & (1 << 21) != 0 { "true" } else { "false" });
        o.key("maxLength").num(f.max_len.unwrap_or(0) as f64);
        o.raw("}");
    }
    o.raw("]");
    o.0
}

/// The font, size and colour a default appearance (`/Helv 12 Tf 0 g`) says.
fn parse_da(da: &str) -> (Vec<u8>, f64, String) {
    let mut lex = super::obj::Lex::new(da.as_bytes(), 0);
    let mut ops: Vec<Obj> = Vec::new();
    let (mut font, mut size, mut color) = (Vec::new(), 0.0, String::from("0 g"));
    loop {
        let here = lex.at;
        if let Some(o) = lex.obj() {
            ops.push(o);
            continue;
        }
        lex.at = here;
        match lex.tok() {
            super::obj::Tok::End => break,
            super::obj::Tok::Word(w) => {
                match w {
                    b"Tf" if ops.len() >= 2 => {
                        font = ops[ops.len() - 2].as_name().map(|n| n.to_vec()).unwrap_or_default();
                        size = ops[ops.len() - 1].as_num().unwrap_or(0.0);
                    }
                    b"g" | b"rg" | b"k" => {
                        let mut c = W::default();
                        for o in &ops {
                            if let Some(v) = o.as_num() {
                                c.n(v);
                            }
                        }
                        c.b(w);
                        color = String::from_utf8_lossy(&c.0).into_owned();
                    }
                    _ => {}
                }
                ops.clear();
            }
            _ => {}
        }
    }
    (font, size, color)
}

/// How text is set in a field's appearance: through which font, its codes
/// for each character, and widths.
struct Pen {
    name: Vec<u8>,
    /// The font's object, when it is the form's own; else Helvetica is added.
    font: Option<Obj>,
    info: Option<super::read::FontInfo>,
}

impl Pen {
    fn code(&self, c: char) -> Option<u8> {
        match &self.info {
            Some(i) => i
                .simple
                .iter()
                .position(|t| t.as_deref().is_some_and(|t| t.chars().eq(core::iter::once(c))))
                .map(|p| p as u8),
            None => super::enc::win_code(c),
        }
    }
    fn width(&self, code: u8) -> f64 {
        match &self.info {
            Some(i) => {
                let w = i.widths.get(&(code as u32)).copied().unwrap_or(i.default_width);
                if w > 0.0 {
                    w
                } else {
                    0.5
                }
            }
            None => {
                if code >= 32 {
                    super::std14::WIN[0][(code - 32) as usize] as f64 / 1000.0
                } else {
                    0.0
                }
            }
        }
    }
    /// A text's codes, and whether every character had one.
    fn encode(&self, t: &str) -> (Vec<u8>, bool) {
        let mut all = true;
        let codes = t
            .chars()
            .map(|c| {
                self.code(c).unwrap_or_else(|| {
                    all = false;
                    b'?'
                })
            })
            .collect();
        (codes, all)
    }
    fn measure(&self, codes: &[u8]) -> f64 {
        codes.iter().map(|c| self.width(*c)).sum()
    }
}

/// The pen for a field: the form's font its appearance names, when that is
/// a simple font (one byte a character), else Helvetica.
fn pen_for(doc: &Doc, ch: &Changes, font_name: &[u8]) -> Pen {
    let form = doc.catalog().and_then(|c| ch.dict(doc, c.get(b"AcroForm"))).unwrap_or_default();
    let dr_fonts = ch.dict(doc, form.get(b"DR")).and_then(|dr| ch.dict(doc, dr.get(b"Font")));
    if let Some(fonts) = dr_fonts {
        let r = fonts.get(font_name).clone();
        if let Some(fd) = ch.dict(doc, &r) {
            if !fd.get(b"Subtype").is(b"Type0") {
                return Pen { name: font_name.to_vec(), font: Some(r), info: Some(super::read::font_info(doc, &fd)) };
            }
        }
    }
    Pen { name: b"MoteHelv".to_vec(), font: None, info: None }
}

fn helvetica() -> Obj {
    Obj::Dict(
        Dict::default()
            .with(b"Type", Obj::name("Font"))
            .with(b"Subtype", Obj::name("Type1"))
            .with(b"BaseFont", Obj::name("Helvetica"))
            .with(b"Encoding", Obj::name("WinAnsiEncoding")),
    )
}

/// A new look for a text field or a choice: its lines, set in its box.
#[allow(clippy::too_many_arguments)]
fn appearance(
    doc: &Doc,
    ch: &mut Changes,
    widget: &Dict,
    field: &Field,
    lines: &[String],
    selected: &[usize],
    list: bool,
    needs: &mut bool,
) -> Option<u32> {
    let r = doc.rect(widget.get(b"Rect"))?;
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    let mk = ch.dict(doc, widget.get(b"MK")).unwrap_or_default();
    // A widget turned by 90 or 270 has its box the other way round.
    let turn = doc.num(mk.get(b"R")).unwrap_or(0.0) as i64;
    let (bw, bh) = if turn == 90 || turn == 270 { (h, w) } else { (w, h) };
    let (font_name, size, color) = parse_da(&field.da);
    let pen = pen_for(doc, ch, &font_name);
    let mut size = size;
    let multiline = field.flags & (1 << 12) != 0 || list;
    let mut o = W::default();
    let colour = |o: &Obj| -> Option<String> {
        let a = doc.res(o);
        let v: Vec<f64> = a.as_arr()?.iter().filter_map(|x| doc.num(x)).collect();
        Some(match v.len() {
            1 => alloc::format!("{} g", super::obj::fmt_num(v[0], 3)),
            3 => alloc::format!(
                "{} {} {} rg",
                super::obj::fmt_num(v[0], 3),
                super::obj::fmt_num(v[1], 3),
                super::obj::fmt_num(v[2], 3)
            ),
            4 => alloc::format!(
                "{} {} {} {} k",
                super::obj::fmt_num(v[0], 3),
                super::obj::fmt_num(v[1], 3),
                super::obj::fmt_num(v[2], 3),
                super::obj::fmt_num(v[3], 3)
            ),
            _ => return None,
        })
    };
    if let Some(bg) = colour(mk.get(b"BG")) {
        o.s(&bg).s(" 0 0 ").n(bw).n(bh).s("re f\n");
    }
    if let Some(bc) = colour(mk.get(b"BC")) {
        o.s(&bc.replace(" g", " G").replace(" rg", " RG").replace(" k", " K"))
            .s(" 1 w 0.5 0.5 ")
            .n(bw - 1.0)
            .n(bh - 1.0)
            .s("re S\n");
    }
    o.s("/Tx BMC\nq\n1 1 ").n(bw - 2.0).n(bh - 2.0).s("re W n\n");
    let encoded: Vec<(Vec<u8>, bool)> = lines.iter().map(|l| pen.encode(l)).collect();
    if encoded.iter().any(|e| !e.1) {
        *needs = true;
    }
    if size <= 0.0 {
        // Auto: as large as fits, at most 12.
        size = if multiline { 10.0 } else { ((bh - 4.0) / 1.15).clamp(4.0, 12.0) };
        if !multiline {
            if let Some((codes, _)) = encoded.first() {
                let wide = pen.measure(codes);
                if wide > 0.0 {
                    size = size.min((bw - 4.0) / wide).max(4.0);
                }
            }
        }
    }
    let leading = size * 1.15;
    o.s("BT\n/").b(&pen.name).s(" ").n(size).s("Tf\n").s(&color).s("\n");
    // The lines a multiline field breaks its text into.
    let mut shown: Vec<(Vec<u8>, usize)> = Vec::new();
    for (k, (codes, _)) in encoded.iter().enumerate() {
        if !multiline || list {
            shown.push((codes.clone(), k));
            continue;
        }
        let mut line: Vec<u8> = Vec::new();
        let mut words = codes.split(|c| *c == b' ').peekable();
        while let Some(wd) = words.next() {
            let mut tried = line.clone();
            if !tried.is_empty() {
                tried.push(b' ');
            }
            tried.extend_from_slice(wd);
            if !line.is_empty() && pen.measure(&tried) * size > bw - 4.0 {
                shown.push((core::mem::take(&mut line), k));
                line.extend_from_slice(wd);
            } else {
                line = tried;
            }
            let _ = words.peek();
        }
        shown.push((line, k));
    }
    let mut y = if multiline { bh - 2.0 - size } else { (bh - size * 0.75) / 2.0 };
    for (codes, k) in &shown {
        let wide = pen.measure(codes) * size;
        let x = match field.q {
            1 => (bw - wide) / 2.0,
            2 => bw - 2.0 - wide,
            _ => 2.0,
        };
        if list && selected.contains(k) {
            o.s("ET\n0.6 0.75 0.95 rg 1 ")
                .n(y - size * 0.25)
                .n(bw - 2.0)
                .n(leading)
                .s("re f\n")
                .s(&color)
                .s("\nBT\n/")
                .b(&pen.name)
                .s(" ")
                .n(size)
                .s("Tf\n");
        }
        o.s("1 0 0 1 ").n(x).n(y).s("Tm ").string(codes).s(" Tj\n");
        y -= leading;
    }
    o.s("ET\nQ\nEMC\n");
    let font_ref = match pen.font {
        Some(f) => f,
        None => {
            let n = ch.alloc();
            ch.set(n, helvetica(), None);
            Obj::Ref(n, 0)
        }
    };
    let mut fonts = Dict::default();
    fonts.set(&pen.name, font_ref);
    let matrix = match turn {
        90 => alloc::vec![0, 1, -1, 0, 0, 0],
        180 => alloc::vec![-1, 0, 0, -1, 0, 0],
        270 => alloc::vec![0, -1, 1, 0, 0, 0],
        _ => alloc::vec![1, 0, 0, 1, 0, 0],
    };
    let mut d = Dict::default()
        .with(b"Type", Obj::name("XObject"))
        .with(b"Subtype", Obj::name("Form"))
        .with(b"BBox", Obj::Arr(alloc::vec![Obj::Int(0), Obj::Int(0), Obj::num(bw), Obj::num(bh)]))
        .with(b"Resources", Obj::Dict(Dict::default().with(b"Font", Obj::Dict(fonts))));
    if turn != 0 {
        let mut m: Vec<Obj> = matrix.into_iter().map(Obj::Int).collect();
        // (Turned back into the widget's box.)
        match turn {
            90 => m[4] = Obj::num(w),
            180 => {
                m[4] = Obj::num(w);
                m[5] = Obj::num(h);
            }
            270 => m[5] = Obj::num(h),
            _ => {}
        }
        d.set(b"Matrix", Obj::Arr(m));
    }
    let n = ch.alloc();
    ch.set(n, Obj::Dict(d), Some(o.0));
    Some(n)
}

/// Fills fields by name: a text for a text field or a choice (a list of
/// texts for one that takes several), true or false (or the name of its
/// state) for a check box, the option for a radio button.
pub fn fill(doc: &Doc, j: &J) -> Result<Vec<u8>> {
    let mut ch = Changes::new(doc);
    let fields = all(doc, None);
    if fields.is_empty() {
        return fail("this PDF has no form fields to fill");
    }
    let mut needs = false;
    for (name, v) in j.get("values").fields() {
        let Some(f) = fields.iter().find(|f| f.name == *name) else {
            let mut names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
            let more = names.len() > 12;
            names.truncate(12);
            return Err(Error(alloc::format!(
                "the form has no field `{name}`: it has {}{}",
                names.join(", "),
                if more { " …" } else { "" }
            )));
        };
        let kind = kind_of(f);
        let mut fd = ch.dict(doc, &Obj::Ref(f.r, 0)).unwrap_or_default();
        match kind {
            "text" | "choice" => {
                let texts: Vec<String> = match v {
                    J::Str(s) => alloc::vec![s.clone()],
                    J::Num(n) => alloc::vec![super::obj::fmt_num(*n, 6)],
                    J::Arr(xs) if kind == "choice" => xs.iter().filter_map(|x| x.str().map(String::from)).collect(),
                    J::Null => alloc::vec![String::new()],
                    _ => return Err(Error(alloc::format!("the field `{name}` takes a text"))),
                };
                let mut text = texts.first().cloned().unwrap_or_default();
                if let (Some(max), "text") = (f.max_len, kind) {
                    if max > 0 {
                        text = text.chars().take(max as usize).collect();
                    }
                }
                let list = kind == "choice" && f.flags & (1 << 17) == 0;
                let mut selected = Vec::new();
                if kind == "choice" {
                    for t in &texts {
                        match f.options.iter().position(|o| o.0 == *t || o.1 == *t) {
                            Some(i) => selected.push(i),
                            // A combo box that can be edited takes any text.
                            None if f.flags & (1 << 18) != 0 => {}
                            None => {
                                let opts: Vec<&str> = f.options.iter().map(|o| o.0.as_str()).collect();
                                return Err(Error(alloc::format!(
                                    "the field `{name}` has no option `{t}`: it has {}",
                                    opts.join(", ")
                                )));
                            }
                        }
                    }
                    let exports: Vec<Obj> = texts
                        .iter()
                        .map(|t| {
                            let e = f
                                .options
                                .iter()
                                .find(|o| o.0 == *t || o.1 == *t)
                                .map(|o| o.0.clone())
                                .unwrap_or(t.clone());
                            Obj::Str(super::obj::text_string(&e))
                        })
                        .collect();
                    fd.set(b"V", if exports.len() == 1 { exports[0].clone() } else { Obj::Arr(exports) });
                    if !selected.is_empty() {
                        fd.set(b"I", Obj::Arr(selected.iter().map(|i| Obj::Int(*i as i64)).collect()));
                    } else {
                        fd.remove(b"I");
                    }
                } else {
                    fd.set(b"V", Obj::Str(super::obj::text_string(&text)));
                }
                ch.set(f.r, Obj::Dict(fd.clone()), None);
                // What is shown: a list box all its options; anything else its value.
                let shown: Vec<String> = if list {
                    f.options.iter().map(|o| o.1.clone()).collect()
                } else if kind == "choice" {
                    alloc::vec![f
                        .options
                        .iter()
                        .find(|o| o.0 == text || o.1 == text)
                        .map(|o| o.1.clone())
                        .unwrap_or(text.clone())]
                } else if f.flags & (1 << 13) != 0 {
                    // A password field shows dots.
                    alloc::vec![text.chars().map(|_| '*').collect()]
                } else {
                    text.split('\n').map(String::from).collect()
                };
                for w in &f.widgets {
                    let wd = if *w == f.r { fd.clone() } else { ch.dict(doc, &Obj::Ref(*w, 0)).unwrap_or_default() };
                    if let Some(ap) = appearance(doc, &mut ch, &wd, f, &shown, &selected, list, &mut needs) {
                        let mut wd = if *w == f.r { ch.dict(doc, &Obj::Ref(f.r, 0)).unwrap_or_default() } else { wd };
                        wd.set(b"AP", Obj::Dict(Dict::default().with(b"N", Obj::Ref(ap, 0))));
                        ch.set(*w, Obj::Dict(wd), None);
                    }
                }
            }
            "check" | "radio" => {
                let want: Option<Vec<u8>> = match v {
                    J::Bool(false) | J::Null => None,
                    J::Bool(true) => {
                        if kind == "radio" {
                            return Err(Error(alloc::format!(
                                "the radio buttons `{name}` take the name of the one to choose"
                            )));
                        }
                        let first = f.widgets.first().and_then(|w| ch.dict(doc, &Obj::Ref(*w, 0))).unwrap_or_default();
                        Some(states(doc, &first).into_iter().next().unwrap_or(b"Yes".to_vec()))
                    }
                    J::Str(s) if s.is_empty() || s == "Off" => None,
                    J::Str(s) => Some(s.as_bytes().to_vec()),
                    _ => {
                        return Err(Error(alloc::format!(
                            "the field `{name}` takes true or false, or the name of a state"
                        )))
                    }
                };
                let mut any = false;
                for w in &f.widgets {
                    let mut wd =
                        if *w == f.r { fd.clone() } else { ch.dict(doc, &Obj::Ref(*w, 0)).unwrap_or_default() };
                    let has = want.as_ref().is_some_and(|s| states(doc, &wd).contains(s));
                    any |= has;
                    wd.set(b"AS", Obj::Name(if has { want.clone().unwrap_or_default() } else { b"Off".to_vec() }));
                    if *w == f.r {
                        fd = wd.clone();
                    }
                    ch.set(*w, Obj::Dict(wd), None);
                }
                if let (Some(s), false) = (&want, any) {
                    let mut opts: Vec<String> = Vec::new();
                    for w in &f.widgets {
                        if let Some(wd) = doc.dict(&Obj::Ref(*w, 0)) {
                            opts.extend(states(doc, &wd).iter().map(|s| String::from_utf8_lossy(s).into_owned()));
                        }
                    }
                    return Err(Error(alloc::format!(
                        "the field `{name}` has no state `{}`: it has {}",
                        String::from_utf8_lossy(s),
                        opts.join(", ")
                    )));
                }
                fd = ch.dict(doc, &Obj::Ref(f.r, 0)).unwrap_or(fd);
                fd.set(b"V", Obj::Name(want.unwrap_or(b"Off".to_vec())));
                ch.set(f.r, Obj::Dict(fd), None);
            }
            "signature" => {
                return Err(Error(alloc::format!(
                    "the field `{name}` is for a signature, which pdf.fill does not make"
                )))
            }
            _ => return Err(Error(alloc::format!("the field `{name}` is a button, which holds no value"))),
        }
    }
    // The form: no XFA beside it, and NeedAppearances when a look could not be made right.
    if let Some(cat) = doc.catalog() {
        if let Obj::Ref(n, _) = cat.get(b"AcroForm") {
            if let Some(mut af) = ch.dict(doc, cat.get(b"AcroForm")) {
                af.remove(b"XFA");
                if needs {
                    af.set(b"NeedAppearances", Obj::Bool(true));
                }
                ch.set(*n, Obj::Dict(af), None);
            }
        } else if let Some(mut af) = doc.dict(cat.get(b"AcroForm")) {
            af.remove(b"XFA");
            if needs {
                af.set(b"NeedAppearances", Obj::Bool(true));
            }
            if let Obj::Ref(cn, _) = doc.trailer.get(b"Root") {
                let mut c = cat.clone();
                c.set(b"AcroForm", Obj::Dict(af));
                ch.set(*cn, Obj::Dict(c), None);
            }
        }
    }
    let out = edit::save(doc, ch);
    if j.b("flatten", false) {
        let again = Doc::open(&out)?;
        return flatten(&again);
    }
    Ok(out)
}

/// Each widget's look drawn into its page, and the form taken away.
pub fn flatten(doc: &Doc) -> Result<Vec<u8>> {
    let mut ch = Changes::new(doc);
    let pages = doc.pages();
    let mut any = false;
    for p in &pages {
        let annots: Vec<Obj> = doc.res(p.dict.get(b"Annots")).as_arr().map(|a| a.to_vec()).unwrap_or_default();
        let mut kept = Vec::new();
        let mut draw = W::default();
        let mut xobjects = Dict::default();
        let mut k = 0;
        for a in &annots {
            let Some(ad) = doc.dict(a) else { continue };
            if !ad.get(b"Subtype").is(b"Widget") {
                kept.push(a.clone());
                continue;
            }
            any = true;
            let flags = doc.num(ad.get(b"F")).unwrap_or(0.0) as u32;
            // Hidden (2) or not to be seen (32): dropped with nothing drawn.
            if flags & (2 | 32) != 0 {
                continue;
            }
            let Some(ap) = doc.dict(ad.get(b"AP")) else { continue };
            let n = ap.get(b"N");
            let look = match doc.res(n) {
                Obj::Stream(_) => n.clone(),
                Obj::Dict(states) => {
                    let st = doc.res(ad.get(b"AS"));
                    match st.as_name() {
                        Some(s) => states.get(s).clone(),
                        None => continue,
                    }
                }
                _ => continue,
            };
            let Obj::Ref(ln, _) = look else { continue };
            let Some(Obj::Stream(s)) = doc.get(ln).map(|o| (*o).clone()) else { continue };
            let Some(r) = doc.rect(ad.get(b"Rect")) else { continue };
            let bbox = doc.rect(s.dict.get(b"BBox")).unwrap_or([0.0, 0.0, r[2] - r[0], r[3] - r[1]]);
            let m: Vec<f64> = doc
                .res(s.dict.get(b"Matrix"))
                .as_arr()
                .map(|a| a.iter().filter_map(|x| doc.num(x)).collect())
                .unwrap_or_default();
            let m = if m.len() == 6 { [m[0], m[1], m[2], m[3], m[4], m[5]] } else { [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
            // The box as its matrix turns it, then fitted to the widget's rectangle (12.5.5).
            let pts = [(bbox[0], bbox[1]), (bbox[2], bbox[1]), (bbox[0], bbox[3]), (bbox[2], bbox[3])];
            let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for (x, y) in pts {
                let (tx, ty) = (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
                x0 = x0.min(tx);
                y0 = y0.min(ty);
                x1 = x1.max(tx);
                y1 = y1.max(ty);
            }
            if x1 - x0 <= 0.0 || y1 - y0 <= 0.0 {
                continue;
            }
            let sx = (r[2] - r[0]) / (x1 - x0);
            let sy = (r[3] - r[1]) / (y1 - y0);
            // (A look with no Subtype cannot be drawn with Do: it is written again as a form.)
            if !s.dict.get(b"Subtype").is(b"Form") {
                let mut d = s.dict.clone();
                d.set(b"Type", Obj::name("XObject"));
                d.set(b"Subtype", Obj::name("Form"));
                ch.set(ln, Obj::Stream(super::obj::Stream { dict: d, data: s.data.clone() }), None);
            }
            let name = alloc::format!("MoteW{k}");
            k += 1;
            xobjects.set(name.as_bytes(), Obj::Ref(ln, 0));
            draw.s("q ").n(sx).s("0 0 ").n(sy).n(r[0] - x0 * sx).n(r[1] - y0 * sy).s("cm /").s(&name).s(" Do Q\n");
        }
        if k == 0 && kept.len() == annots.len() {
            continue;
        }
        let Some(mut d) = ch.dict(doc, &Obj::Ref(p.r.0, p.r.1)) else { continue };
        if k > 0 {
            let base = Dict(d.0.clone()).with(b"Resources", p.dict.get(b"Resources").clone());
            let mut res = ch.dict(doc, base.get(b"Resources")).unwrap_or_default();
            let mut xs = ch.dict(doc, res.get(b"XObject")).unwrap_or_default();
            for (name, v) in xobjects.0 {
                xs.set(&name, v);
            }
            res.set(b"XObject", Obj::Dict(xs));
            d.set(b"Resources", Obj::Dict(res));
            let sn = ch.alloc();
            ch.set(sn, Obj::Dict(Dict::default()), Some(draw.0));
            let mut list: Vec<Obj> = Vec::new();
            let q = ch.alloc();
            ch.set(q, Obj::Dict(Dict::default()), Some(b"q\n".to_vec()));
            list.push(Obj::Ref(q, 0));
            match d.get(b"Contents") {
                Obj::Arr(xs) => list.extend(xs.iter().cloned()),
                Obj::Null => {}
                o => match doc.res(o) {
                    Obj::Arr(xs) => list.extend(xs.iter().cloned()),
                    _ => list.push(o.clone()),
                },
            }
            let close = ch.alloc();
            ch.set(close, Obj::Dict(Dict::default()), Some(b"\nQ\n".to_vec()));
            list.push(Obj::Ref(close, 0));
            list.push(Obj::Ref(sn, 0));
            d.set(b"Contents", Obj::Arr(list));
        }
        if kept.is_empty() {
            d.remove(b"Annots");
        } else {
            d.set(b"Annots", Obj::Arr(kept));
        }
        ch.set(p.r.0, Obj::Dict(d), None);
    }
    if let Some(mut cat) = doc.catalog() {
        if cat.has(b"AcroForm") || any {
            cat.remove(b"AcroForm");
            if let Obj::Ref(n, _) = doc.trailer.get(b"Root") {
                ch.set(*n, Obj::Dict(cat), None);
            }
        }
    }
    Ok(edit::save(doc, ch))
}
