//! What a PDF says: its pages and their sizes, its metadata, its outline,
//! the text on each page with where it is, and the pictures a page holds.
//!
//! Text is read by running each page's content (9.4): every glyph shown
//! goes where the text and graphics state put it, and becomes text through
//! its font (9.10): the font's ToUnicode map when it has one; else, for a
//! simple font, its encoding (a base encoding and its Differences, glyph
//! names read as `names.rs` and `uniXXXX` say); else, for a font of glyphs
//! by number embedded as TrueType, the font file's own map read backwards.
//! A font with none of those (a CID font in a CMap of Adobe's other than
//! Identity or Unicode, with no ToUnicode; a Type 3 font with made-up names)
//! gives U+FFFD (�) for what it cannot say. Glyphs are joined into words
//! (a space, or a gap of a quarter of the size) and lines (the same baseline
//! and direction), in the order the page draws them.

use super::enc::{self, Base};
use super::file::{Doc, Page};
use super::json::{Out, J};
use super::obj::{Dict, Lex, Obj, Tok};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

type Mat = [f64; 6];
const ID: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `a` then `b`: a point goes through `a` first.
fn then(a: &Mat, b: &Mat) -> Mat {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn apply(m: &Mat, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn mat_of(ops: &[Obj]) -> Option<Mat> {
    if ops.len() < 6 {
        return None;
    }
    let mut m = [0.0; 6];
    for (i, o) in ops[ops.len() - 6..].iter().enumerate() {
        m[i] = o.as_num()?;
    }
    Some(m)
}

/// A font as text is read through it.
pub struct FontInfo {
    /// Codes are of two bytes (a Type 0 font), or as the CMap's ranges say: (bytes, low, high).
    pub ranges: Vec<(usize, u32, u32)>,
    pub unicode: BTreeMap<u32, String>,
    /// A simple font's codes as text, from its encoding.
    pub simple: Vec<Option<String>>,
    /// Widths in text space (thousandths of an em are a thousandth here).
    pub widths: BTreeMap<u32, f64>,
    pub default_width: f64,
    pub type0: bool,
    /// A CID font: each code's CID, when its CMap is not Identity.
    pub cids: BTreeMap<u32, u32>,
    /// For a CID font that names no text: each CID's glyph's character, from the font file.
    pub by_glyph: BTreeMap<u32, char>,
    /// Whether the codes are Unicode themselves (a `Uni…-UCS2` or `UTF16` CMap).
    pub unicode_codes: bool,
}

impl FontInfo {
    /// The codes of a string, each with its byte length.
    fn codes(&self, s: &[u8]) -> Vec<(u32, usize)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < s.len() {
            if !self.type0 {
                out.push((s[i] as u32, 1));
                i += 1;
                continue;
            }
            let mut took = None;
            for n in 1..=4 {
                if i + n > s.len() {
                    break;
                }
                let v = s[i..i + n].iter().fold(0u32, |v, b| v << 8 | *b as u32);
                if self.ranges.iter().any(|r| r.0 == n && v >= r.1 && v <= r.2) {
                    took = Some((v, n));
                    break;
                }
            }
            let (v, n) = took.unwrap_or_else(|| {
                let n = 2.min(s.len() - i);
                (s[i..i + n].iter().fold(0u32, |v, b| v << 8 | *b as u32), n)
            });
            out.push((v, n));
            i += n;
        }
        out
    }

    fn text(&self, code: u32) -> String {
        if let Some(t) = self.unicode.get(&code) {
            return t.clone();
        }
        if !self.type0 {
            if let Some(Some(t)) = self.simple.get(code as usize) {
                return t.clone();
            }
        } else {
            if self.unicode_codes {
                if let Some(c) = char::from_u32(code) {
                    return String::from(c);
                }
            }
            let cid = self.cids.get(&code).copied().unwrap_or(code);
            if let Some(c) = self.by_glyph.get(&cid) {
                return String::from(*c);
            }
        }
        String::from('\u{fffd}')
    }

    fn width(&self, code: u32) -> f64 {
        let key = if self.type0 { self.cids.get(&code).copied().unwrap_or(code) } else { code };
        self.widths.get(&key).copied().unwrap_or(self.default_width)
    }
}

/// A ToUnicode map or an embedded CMap (9.10.3, 9.7.5): its code ranges,
/// codes to text, and codes to CIDs.
fn cmap(d: &[u8], info: &mut FontInfo, text: bool) {
    let mut lex = Lex::new(d, 0);
    let mut ops: Vec<Obj> = Vec::new();
    let utf16 = |s: &[u8]| -> String {
        let units = s.chunks(2).map(|c| if c.len() == 2 { u16::from_be_bytes([c[0], c[1]]) } else { c[0] as u16 });
        char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect()
    };
    let num = |s: &[u8]| s.iter().fold(0u32, |v, b| v << 8 | *b as u32);
    let mut mode = 0;
    loop {
        let here = lex.at;
        match lex.obj() {
            Some(o) => {
                ops.push(o);
                // A range's or a pair's operands are taken as they come.
                match mode {
                    1 if ops.len() == 2 => {
                        if let (Some(a), Some(b)) = (ops[0].as_str(), ops[1].as_str()) {
                            info.ranges.push((a.len().max(1), num(a), num(b)));
                        }
                        ops.clear();
                    }
                    2 if ops.len() == 2 => {
                        if let Some(a) = ops[0].as_str() {
                            let t = match &ops[1] {
                                Obj::Str(s) => Some(utf16(s)),
                                Obj::Name(n) => {
                                    let mut t = String::new();
                                    enc::glyph_text(n, &mut t).then_some(t)
                                }
                                _ => None,
                            };
                            if let (Some(t), true) = (t, text) {
                                info.unicode.insert(num(a), t);
                            }
                        }
                        ops.clear();
                    }
                    3 if ops.len() == 3 => {
                        if let (Some(a), Some(b)) = (ops[0].as_str(), ops[1].as_str()) {
                            let (lo, hi) = (num(a), num(b));
                            if hi >= lo && hi - lo < 65536 && text {
                                match &ops[2] {
                                    Obj::Str(s) => {
                                        let base = utf16(s);
                                        let mut chars: Vec<char> = base.chars().collect();
                                        for c in lo..=hi {
                                            info.unicode.insert(c, chars.iter().collect());
                                            if let Some(last) = chars.last_mut() {
                                                *last = char::from_u32(*last as u32 + 1).unwrap_or('\u{fffd}');
                                            }
                                        }
                                    }
                                    Obj::Arr(xs) => {
                                        for (k, x) in xs.iter().enumerate() {
                                            if let Some(s) = x.as_str() {
                                                info.unicode.insert(lo + k as u32, utf16(s));
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        ops.clear();
                    }
                    4 if ops.len() == 2 => {
                        if let (Some(a), Some(c)) = (ops[0].as_str(), ops[1].as_int()) {
                            info.cids.insert(num(a), c as u32);
                        }
                        ops.clear();
                    }
                    5 if ops.len() == 3 => {
                        if let (Some(a), Some(b), Some(c)) = (ops[0].as_str(), ops[1].as_str(), ops[2].as_int()) {
                            let (lo, hi) = (num(a), num(b));
                            if hi >= lo && hi - lo < 65536 {
                                for k in lo..=hi {
                                    info.cids.insert(k, c as u32 + (k - lo));
                                }
                            }
                        }
                        ops.clear();
                    }
                    _ => {}
                }
            }
            None => {
                lex.at = here;
                match lex.tok() {
                    Tok::End => break,
                    Tok::Word(w) => {
                        mode = match w {
                            b"begincodespacerange" => 1,
                            b"beginbfchar" => 2,
                            b"beginbfrange" => 3,
                            b"begincidchar" => 4,
                            b"begincidrange" => 5,
                            _ => 0,
                        };
                        ops.clear();
                    }
                    _ => {}
                }
            }
        }
    }
}

/// The built-in encoding of a Type 1 font program: its `dup code /name put` lines.
fn type1_encoding(prog: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    let Some(at) = prog.windows(9).position(|w| w == b"/Encoding") else { return out };
    let end = prog[at..].windows(4).position(|w| w == b"def ").map(|p| p + at).unwrap_or(prog.len()).min(at + 40000);
    let mut lex = Lex::new(&prog[..end], at + 9);
    let mut last: Vec<Obj> = Vec::new();
    loop {
        match lex.tok() {
            Tok::End => break,
            Tok::Word(b"put") => {
                if let [Obj::Int(c), Obj::Name(n)] = &last[..] {
                    if (0..256).contains(c) {
                        out.push((*c as u8, n.clone()));
                    }
                }
                last.clear();
            }
            Tok::Word(b"dup") => last.clear(),
            Tok::Int(i) => last.push(Obj::Int(i)),
            Tok::Name(n) => last.push(Obj::Name(n)),
            Tok::Word(b"readonly") | Tok::Word(b"def") => break,
            _ => {}
        }
    }
    out
}

pub fn font_info(doc: &Doc, f: &Dict) -> FontInfo {
    let mut info = FontInfo {
        ranges: Vec::new(),
        unicode: BTreeMap::new(),
        simple: Vec::new(),
        widths: BTreeMap::new(),
        default_width: 0.0,
        type0: f.get(b"Subtype").is(b"Type0"),
        cids: BTreeMap::new(),
        by_glyph: BTreeMap::new(),
        unicode_codes: false,
    };
    if let Obj::Stream(s) = doc.res(f.get(b"ToUnicode")) {
        if let Ok(d) = doc.decode(&s) {
            cmap(&d.data, &mut info, true);
        }
    }
    if info.type0 {
        info.default_width = 1.0;
        match doc.res(f.get(b"Encoding")) {
            Obj::Name(n) => {
                let n = String::from_utf8_lossy(&n).into_owned();
                if n.starts_with("Uni") && (n.contains("UCS2") || n.contains("UTF16")) {
                    info.unicode_codes = true;
                }
                if !n.starts_with("Identity") && !info.unicode_codes {
                    // (A CMap of Adobe's own, which is not here: its codes are taken as two bytes.)
                }
            }
            Obj::Stream(s) => {
                if let Ok(d) = doc.decode(&s) {
                    info.ranges.clear();
                    cmap(&d.data, &mut info, false);
                }
            }
            _ => {}
        }
        if info.ranges.is_empty() {
            info.ranges.push((2, 0, 0xffff));
        }
        let Some(desc) = doc.res(f.get(b"DescendantFonts")).as_arr().and_then(|a| a.first().cloned()) else {
            return info;
        };
        let Some(cid) = doc.dict(&desc) else { return info };
        info.default_width = doc.num(cid.get(b"DW")).unwrap_or(1000.0) / 1000.0;
        let w = doc.res(cid.get(b"W"));
        let w = w.as_arr().unwrap_or(&[]);
        let mut i = 0;
        while i + 1 < w.len() {
            let first = doc.num(&w[i]).unwrap_or(0.0) as u32;
            match doc.res(&w[i + 1]) {
                Obj::Arr(ws) => {
                    for (k, v) in ws.iter().enumerate() {
                        info.widths.insert(first + k as u32, doc.num(v).unwrap_or(0.0) / 1000.0);
                    }
                    i += 2;
                }
                _ => {
                    if i + 2 >= w.len() {
                        break;
                    }
                    let last = doc.num(&w[i + 1]).unwrap_or(0.0) as u32;
                    let v = doc.num(&w[i + 2]).unwrap_or(0.0) / 1000.0;
                    if last >= first && last - first < 65536 {
                        for c in first..=last {
                            info.widths.insert(c, v);
                        }
                    }
                    i += 3;
                }
            }
        }
        // With nothing that says what its glyphs are, a TrueType font's own map, read backwards.
        if info.unicode.is_empty() && !info.unicode_codes {
            if let Some(fd) = doc.dict(cid.get(b"FontDescriptor")) {
                if let Obj::Stream(s) = doc.res(fd.get(b"FontFile2")) {
                    if let Ok(d) = doc.decode(&s) {
                        if let Ok(font) = super::Font::open(&d.data, 0) {
                            let mut glyph_char: BTreeMap<u32, char> = BTreeMap::new();
                            for c in (0x20u32..0xd800).chain(0xe000..0x10000) {
                                let g = font.glyph(c);
                                if g != 0 {
                                    glyph_char.entry(g as u32).or_insert(char::from_u32(c).unwrap_or('\u{fffd}'));
                                }
                            }
                            // CIDs to glyphs: Identity, or the map's two bytes a CID.
                            let map = match doc.res(cid.get(b"CIDToGIDMap")) {
                                Obj::Stream(m) => doc.decode(&m).ok().map(|d| d.data),
                                _ => None,
                            };
                            match map {
                                Some(m) => {
                                    for (c, g) in m.chunks_exact(2).enumerate() {
                                        let g = u16::from_be_bytes([g[0], g[1]]) as u32;
                                        if let Some(ch) = glyph_char.get(&g) {
                                            info.by_glyph.insert(c as u32, *ch);
                                        }
                                    }
                                }
                                None => info.by_glyph = glyph_char,
                            }
                        }
                    }
                }
            }
        }
        return info;
    }
    // A simple font: its widths, then its encoding.
    let fm = doc.res(f.get(b"FontMatrix"));
    let scale = match fm.as_arr() {
        Some(a) if f.get(b"Subtype").is(b"Type3") && !a.is_empty() => doc.num(&a[0]).unwrap_or(0.001),
        _ => 0.001,
    };
    let first = doc.num(f.get(b"FirstChar")).unwrap_or(0.0) as u32;
    let ws = doc.res(f.get(b"Widths"));
    let fd = doc.dict(f.get(b"FontDescriptor"));
    info.default_width = fd.as_ref().and_then(|d| doc.num(d.get(b"MissingWidth"))).unwrap_or(0.0) * scale;
    let base_font =
        doc.res(f.get(b"BaseFont")).as_name().map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
    let plain_name = String::from(base_font.split('+').next_back().unwrap_or(""));
    let std = super::fonts::STANDARD.iter().position(|s| *s == plain_name).or(match plain_name.as_str() {
        "Arial" | "ArialMT" => Some(0),
        "Arial,Bold" | "Arial-BoldMT" => Some(1),
        "TimesNewRoman" | "TimesNewRomanPSMT" => Some(4),
        "CourierNew" | "CourierNewPSMT" => Some(8),
        _ => None,
    });
    if let Some(a) = ws.as_arr() {
        for (k, v) in a.iter().enumerate() {
            info.widths.insert(first + k as u32, doc.num(v).unwrap_or(0.0) * scale);
        }
    }
    let symbolic = fd.as_ref().and_then(|d| doc.num(d.get(b"Flags"))).map(|f| (f as u32) & 4 != 0).unwrap_or(false);
    let mut base = match std {
        Some(12) => Base::Symbol,
        Some(13) => Base::Dingbats,
        _ if f.get(b"Subtype").is(b"TrueType") && !symbolic => Base::Win,
        _ => Base::Standard,
    };
    let mut diffs: Vec<(u8, Vec<u8>)> = Vec::new();
    match doc.res(f.get(b"Encoding")) {
        Obj::Name(n) => base = base_named(&n).unwrap_or(base),
        Obj::Dict(d) => {
            if let Some(n) = doc.res(d.get(b"BaseEncoding")).as_name() {
                base = base_named(n).unwrap_or(base);
            }
            let mut code = 0i64;
            for x in doc.res(d.get(b"Differences")).as_arr().unwrap_or(&[]) {
                match doc.res(x) {
                    Obj::Int(c) => code = c,
                    Obj::Name(n) => {
                        if (0..256).contains(&code) {
                            diffs.push((code as u8, n));
                        }
                        code += 1;
                    }
                    _ => {}
                }
            }
        }
        _ => {
            // No encoding said: an embedded Type 1 font's own.
            if let Some(fd) = &fd {
                if let Obj::Stream(s) = doc.res(fd.get(b"FontFile")) {
                    if let Ok(d) = doc.decode(&s) {
                        diffs = type1_encoding(&d.data);
                    }
                }
            }
        }
    }
    info.simple = (0..256u32).map(|c| enc::char_of(base, c as u8).map(String::from)).collect();
    for (code, name) in diffs {
        let mut t = String::new();
        if enc::glyph_text(&name, &mut t) {
            info.simple[code as usize] = Some(t);
        }
    }
    // The standard fonts' widths, when the font gives none.
    if info.widths.is_empty() {
        if let Some(s) = std {
            for c in 32..256u32 {
                let w = match s {
                    12 => super::std14::SYMBOL[(c - 32) as usize],
                    13 => super::std14::DINGBATS[(c - 32) as usize],
                    s => info.simple[c as usize]
                        .as_ref()
                        .and_then(|t| t.chars().next())
                        .and_then(enc::win_code)
                        .filter(|w| *w >= 32)
                        .map(|w| super::std14::WIN[s][(w - 32) as usize])
                        .unwrap_or(0),
                };
                if w > 0 {
                    info.widths.insert(c, w as f64 / 1000.0);
                }
            }
        }
        if info.default_width == 0.0 {
            info.default_width = 0.5;
        }
    }
    info
}

fn base_named(n: &[u8]) -> Option<Base> {
    match n {
        b"WinAnsiEncoding" => Some(Base::Win),
        b"MacRomanEncoding" => Some(Base::Mac),
        b"StandardEncoding" | b"MacExpertEncoding" | b"PDFDocEncoding" => Some(Base::Standard),
        _ => None,
    }
}

/// A glyph as it was shown: its text, its origin and where the next one
/// starts (in the page's default space), and its size there.
#[derive(Clone, Debug)]
pub struct Shown {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub size: f64,
}

/// A picture as it was drawn: its object (or none for an inline one) and
/// where the unit square went.
pub struct Drawn {
    pub obj: Option<u32>,
    pub stream: Option<super::obj::Stream>,
    pub m: Mat,
}

pub struct Run<'d, 'a> {
    doc: &'d Doc<'a>,
    pub glyphs: Vec<Shown>,
    pub images: Vec<Drawn>,
    want_images: bool,
    fonts: BTreeMap<u32, Rc<FontInfo>>,
}

#[derive(Clone)]
struct State {
    ctm: Mat,
    font: Option<Rc<FontInfo>>,
    size: f64,
    tc: f64,
    tw: f64,
    th: f64,
    tl: f64,
    rise: f64,
}

impl<'d, 'a> Run<'d, 'a> {
    pub fn new(doc: &'d Doc<'a>, want_images: bool) -> Run<'d, 'a> {
        Run { doc, glyphs: Vec::new(), images: Vec::new(), want_images, fonts: BTreeMap::new() }
    }

    fn font(&mut self, res: &Dict, name: &[u8]) -> Option<Rc<FontInfo>> {
        let fonts = self.doc.dict(res.get(b"Font"))?;
        let r = fonts.get(name);
        if let Obj::Ref(n, _) = r {
            if let Some(f) = self.fonts.get(n) {
                return Some(f.clone());
            }
        }
        let d = self.doc.dict(r)?;
        let info = Rc::new(font_info(self.doc, &d));
        if let Obj::Ref(n, _) = r {
            self.fonts.insert(*n, info.clone());
        }
        Some(info)
    }

    /// Runs a content stream with its resources, from a matrix.
    pub fn content(&mut self, data: &[u8], res: &Dict, ctm: Mat, depth: usize) {
        if depth > 12 {
            return;
        }
        let mut lex = Lex::new(data, 0);
        let mut ops: Vec<Obj> = Vec::new();
        let mut st = State { ctm, font: None, size: 0.0, tc: 0.0, tw: 0.0, th: 1.0, tl: 0.0, rise: 0.0 };
        let mut stack: Vec<State> = Vec::new();
        let mut tm = ID;
        let mut tlm = ID;
        let mut steps = 0usize;
        loop {
            steps += 1;
            if steps > 20_000_000 {
                break;
            }
            let here = lex.at;
            if let Some(o) = lex.obj() {
                if ops.len() < 64 {
                    ops.push(o);
                }
                continue;
            }
            lex.at = here;
            let op = match lex.tok() {
                Tok::End => break,
                Tok::Word(w) => w,
                // (A `}` or `)` out of place.)
                _ => {
                    ops.clear();
                    continue;
                }
            };
            let n = |i: usize| ops.get(i).and_then(|o| o.as_num()).unwrap_or(0.0);
            match op {
                b"q" => {
                    if stack.len() < 256 {
                        stack.push(st.clone());
                    }
                }
                b"Q" => {
                    if let Some(s) = stack.pop() {
                        st = s;
                    }
                }
                b"cm" => {
                    if let Some(m) = mat_of(&ops) {
                        st.ctm = then(&m, &st.ctm);
                    }
                }
                b"BT" => {
                    tm = ID;
                    tlm = ID;
                }
                b"Tf" => {
                    if let Some(name) = ops.first().and_then(|o| o.as_name()) {
                        let name = name.to_vec();
                        st.font = self.font(res, &name);
                    }
                    st.size = n(1);
                }
                b"Tc" => st.tc = n(0),
                b"Tw" => st.tw = n(0),
                b"Tz" => st.th = n(0) / 100.0,
                b"TL" => st.tl = n(0),
                b"Ts" => st.rise = n(0),
                b"Td" | b"TD" => {
                    if op == b"TD" {
                        st.tl = -n(1);
                    }
                    tlm = then(&[1.0, 0.0, 0.0, 1.0, n(0), n(1)], &tlm);
                    tm = tlm;
                }
                b"Tm" => {
                    if let Some(m) = mat_of(&ops) {
                        tlm = m;
                        tm = m;
                    }
                }
                b"T*" => {
                    tlm = then(&[1.0, 0.0, 0.0, 1.0, 0.0, -st.tl], &tlm);
                    tm = tlm;
                }
                b"Tj" | b"'" | b"\"" | b"TJ" => {
                    if op == b"\"" {
                        st.tw = n(0);
                        st.tc = n(1);
                    }
                    if op == b"'" || op == b"\"" {
                        tlm = then(&[1.0, 0.0, 0.0, 1.0, 0.0, -st.tl], &tlm);
                        tm = tlm;
                    }
                    let parts: Vec<Obj> = match ops.last() {
                        Some(Obj::Arr(xs)) if op == b"TJ" => xs.clone(),
                        Some(o @ Obj::Str(_)) => alloc::vec![o.clone()],
                        _ => Vec::new(),
                    };
                    for part in parts {
                        match part {
                            Obj::Str(s) => self.show(&s, &st, &mut tm),
                            o => {
                                if let Some(v) = o.as_num() {
                                    let tx = -v / 1000.0 * st.size * st.th;
                                    tm = then(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], &tm);
                                }
                            }
                        }
                    }
                }
                b"Do" => {
                    if let Some(name) = ops.first().and_then(|o| o.as_name()) {
                        let name = name.to_vec();
                        self.xobject(res, &name, &st.ctm, depth);
                    }
                }
                b"BI" => {
                    // An inline picture: its entries up to `ID`, its data up to `EI`.
                    let mut d = Dict::default();
                    loop {
                        let here = lex.at;
                        match lex.tok() {
                            Tok::Name(k) => {
                                let v = lex.obj().unwrap_or(Obj::Null);
                                d.0.push((k, v));
                            }
                            Tok::Word(b"ID") => break,
                            Tok::End => break,
                            _ => {
                                if lex.at == here {
                                    break;
                                }
                            }
                        }
                    }
                    let start = lex.at + 1;
                    let mut end = start;
                    while end + 2 <= data.len() {
                        if data[end] == b'E'
                            && data[end + 1] == b'I'
                            && end > 0
                            && super::obj::white(data[end - 1])
                            && data.get(end + 2).is_none_or(|c| super::obj::white(*c))
                        {
                            break;
                        }
                        end += 1;
                    }
                    if self.want_images && start <= end.min(data.len()) {
                        let mut full = Dict::default();
                        for (k, v) in d.0 {
                            let k = match k.as_slice() {
                                b"W" => b"Width".to_vec(),
                                b"H" => b"Height".to_vec(),
                                b"BPC" => b"BitsPerComponent".to_vec(),
                                b"CS" => b"ColorSpace".to_vec(),
                                b"F" => b"Filter".to_vec(),
                                b"DP" => b"DecodeParms".to_vec(),
                                b"IM" => b"ImageMask".to_vec(),
                                b"D" => b"Decode".to_vec(),
                                k => k.to_vec(),
                            };
                            let v = match v {
                                Obj::Name(n) => Obj::Name(match n.as_slice() {
                                    b"G" => b"DeviceGray".to_vec(),
                                    b"RGB" => b"DeviceRGB".to_vec(),
                                    b"CMYK" => b"DeviceCMYK".to_vec(),
                                    b"I" => b"Indexed".to_vec(),
                                    b"AHx" => b"ASCIIHexDecode".to_vec(),
                                    b"A85" => b"ASCII85Decode".to_vec(),
                                    b"Fl" => b"FlateDecode".to_vec(),
                                    b"DCT" => b"DCTDecode".to_vec(),
                                    b"RL" => b"RunLengthDecode".to_vec(),
                                    b"LZW" => b"LZWDecode".to_vec(),
                                    b"CCF" => b"CCITTFaxDecode".to_vec(),
                                    _ => n,
                                }),
                                v => v,
                            };
                            full.0.push((k, v));
                        }
                        // (An inline picture's colour space may be a name in the page's resources.)
                        if let Some(cs) = full.get(b"ColorSpace").as_name() {
                            if !cs.starts_with(b"Device") && cs != b"Indexed" {
                                if let Some(spaces) = self.doc.dict(res.get(b"ColorSpace")) {
                                    let v = spaces.get(cs).clone();
                                    full.set(b"ColorSpace", v);
                                }
                            }
                        }
                        let raw = data[start.min(data.len())..end.min(data.len())].to_vec();
                        let s = super::obj::Stream { dict: full, data: super::obj::Data::Own(raw) };
                        self.images.push(Drawn { obj: None, stream: Some(s), m: st.ctm });
                    }
                    lex.at = (end + 2).min(data.len());
                }
                _ => {}
            }
            ops.clear();
        }
    }

    fn xobject(&mut self, res: &Dict, name: &[u8], ctm: &Mat, depth: usize) {
        let Some(xs) = self.doc.dict(res.get(b"XObject")) else { return };
        let r = xs.get(name).clone();
        let Obj::Stream(s) = self.doc.res(&r) else { return };
        let sub = self.doc.res(s.dict.get(b"Subtype"));
        if sub.is(b"Image") {
            if self.want_images {
                let obj = if let Obj::Ref(n, _) = r { Some(n) } else { None };
                self.images.push(Drawn { obj, stream: None, m: *ctm });
            }
            return;
        }
        if !sub.is(b"Form") {
            return;
        }
        let m = s.dict.get(b"Matrix");
        let m = self.doc.res(m);
        let m = m.as_arr().and_then(mat_of).unwrap_or(ID);
        let inner = self.doc.dict(s.dict.get(b"Resources")).unwrap_or_else(|| res.clone());
        let data = self.doc.decode(&s).map(|d| d.data).unwrap_or_default();
        self.content(&data, &inner, then(&m, ctm), depth + 1);
    }

    fn show(&mut self, s: &[u8], st: &State, tm: &mut Mat) {
        let Some(font) = st.font.clone() else { return };
        for (code, len) in font.codes(s) {
            let w0 = font.width(code);
            let trm = then(&[st.size * st.th, 0.0, 0.0, st.size, 0.0, st.rise], &then(tm, &st.ctm));
            let (x, y) = apply(&trm, 0.0, 0.0);
            let space = len == 1 && code == 32;
            let tx = (w0 * st.size + st.tc + if space { st.tw } else { 0.0 }) * st.th;
            *tm = then(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], tm);
            let (ex, ey) = apply(&then(&[1.0, 0.0, 0.0, 1.0, 0.0, st.rise], &then(tm, &st.ctm)), 0.0, 0.0);
            let size = super::layout::sqrt(trm[2] * trm[2] + trm[3] * trm[3]);
            let text = font.text(code);
            self.glyphs.push(Shown { text, x, y, end_x: ex, end_y: ey, size });
        }
    }
}

/// A word on a page: its text and box (in the page as it is shown: points
/// from its top left corner, y downwards).
pub struct Word {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Whether a new line begins after it.
    pub line_end: bool,
}

/// From the page's own space to how it is shown: from its top left, y down, turned as it says.
pub fn viewer(doc: &Doc, p: &Page) -> impl Fn(f64, f64) -> (f64, f64) {
    let b = doc.page_box(p);
    let r = doc.rotate(p);
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    move |x: f64, y: f64| {
        let (px, py) = (x - b[0], b[3] - y);
        match r {
            90 => (h - py, px),
            180 => (w - px, h - py),
            270 => (py, w - px),
            _ => (px, py),
        }
    }
}

/// The glyphs of a page joined into words.
pub fn words(doc: &Doc, p: &Page, glyphs: &[Shown]) -> Vec<Word> {
    let view = viewer(doc, p);
    let mut out: Vec<Word> = Vec::new();
    let mut cur: Option<(String, Vec<(f64, f64)>, f64)> = None;
    let mut prev: Option<&Shown> = None;
    let finish = |cur: &mut Option<(String, Vec<(f64, f64)>, f64)>, out: &mut Vec<Word>, line_end: bool| {
        if let Some((text, pts, size)) = cur.take() {
            let t = text.trim();
            if !t.is_empty() {
                let (mut x0, mut y0, mut x1, mut y1) =
                    (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
                for (x, y) in pts {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
                let _ = size;
                out.push(Word {
                    text: String::from(t),
                    x: x0,
                    y: y0,
                    w: (x1 - x0).max(0.0),
                    h: (y1 - y0).max(0.0),
                    line_end,
                });
            } else if line_end {
                if let Some(last) = out.last_mut() {
                    last.line_end = true;
                }
            }
        } else if line_end {
            if let Some(last) = out.last_mut() {
                last.line_end = true;
            }
        }
    };
    for g in glyphs {
        let (dx, dy) = (g.end_x - g.x, g.end_y - g.y);
        let len = super::layout::sqrt(dx * dx + dy * dy).max(1e-9);
        let (ux, uy) = if len > 1e-6 { (dx / len, dy / len) } else { (1.0, 0.0) };
        // Is this on the line the last glyph was on, and how far from it?
        let mut new_line = false;
        let mut gap = 0.0;
        if let Some(q) = prev {
            let (rx, ry) = (g.x - q.end_x, g.y - q.end_y);
            let along = rx * ux + ry * uy;
            let across = -rx * uy + ry * ux;
            let size = g.size.max(q.size).max(0.1);
            if across.abs() > size * 0.5 || along < -size * 1.5 {
                new_line = true;
            } else {
                gap = along / size;
            }
        }
        if new_line {
            finish(&mut cur, &mut out, true);
        } else if gap > 0.18 && cur.is_some() {
            finish(&mut cur, &mut out, false);
        }
        let is_space = g.text.chars().all(|c| c.is_whitespace());
        if is_space {
            finish(&mut cur, &mut out, false);
            prev = Some(g);
            continue;
        }
        // The glyph's box: from its baseline to most of its size above, along its line.
        let (nx, ny) = (-uy * g.size, ux * g.size);
        let corners = [
            (g.x - nx * 0.2, g.y - ny * 0.2),
            (g.end_x - nx * 0.2, g.end_y - ny * 0.2),
            (g.x + nx * 0.8, g.y + ny * 0.8),
            (g.end_x + nx * 0.8, g.end_y + ny * 0.8),
        ];
        let entry = cur.get_or_insert_with(|| (String::new(), Vec::new(), g.size));
        // A ligature is read as its letters, so a search for "fi" finds it.
        for c in g.text.chars() {
            match c {
                '\u{fb00}' => entry.0.push_str("ff"),
                '\u{fb01}' => entry.0.push_str("fi"),
                '\u{fb02}' => entry.0.push_str("fl"),
                '\u{fb03}' => entry.0.push_str("ffi"),
                '\u{fb04}' => entry.0.push_str("ffl"),
                '\u{fb05}' | '\u{fb06}' => entry.0.push_str("st"),
                c => entry.0.push(c),
            }
        }
        for (x, y) in corners {
            entry.1.push(view(x, y));
        }
        prev = Some(g);
    }
    finish(&mut cur, &mut out, true);
    out
}

/// Which pages a call is for: `pages` given (numbers from 0), else all.
fn chosen(j: &J, count: usize) -> Vec<usize> {
    match j.get("pages") {
        J::Arr(xs) => xs
            .iter()
            .filter_map(|x| x.num())
            .filter(|n| *n >= 0.0 && (*n as usize) < count)
            .map(|n| n as usize)
            .collect(),
        J::Num(n) if *n >= 0.0 && (*n as usize) < count => alloc::vec![*n as usize],
        _ => (0..count).collect(),
    }
}

pub fn page_run<'d, 'a>(doc: &'d Doc<'a>, p: &Page, images: bool) -> Run<'d, 'a> {
    let mut run = Run::new(doc, images);
    let data = doc.content(p.dict.get(b"Contents"));
    let res = doc.dict(p.dict.get(b"Resources")).unwrap_or_default();
    run.content(&data, &res, ID, 0);
    run
}

/// The text of pages (`words`: each word with its box) as JSON.
pub fn text(doc: &Doc, j: &J, with_boxes: bool) -> Vec<u8> {
    let pages = doc.pages();
    let mut o = Out::default();
    o.raw("[");
    for i in chosen(j, pages.len()) {
        let p = &pages[i];
        let run = page_run(doc, p, false);
        let ws = words(doc, p, &run.glyphs);
        if with_boxes {
            for w in &ws {
                o.next().raw("{").key("text").str(&w.text).key("page").num(i as f64);
                o.key("x").num(w.x).key("y").num(w.y).key("width").num(w.w).key("height").num(w.h).raw("}");
            }
        } else {
            let mut t = String::new();
            let mut fresh = true;
            for w in &ws {
                if !fresh {
                    t.push(' ');
                }
                t.push_str(&w.text);
                fresh = w.line_end;
                if w.line_end {
                    t.push('\n');
                }
            }
            o.next().str(t.trim_end());
        }
    }
    o.raw("]");
    o.0
}

/// A PDF date (`D:20261127143000+01'00'`) as ISO 8601 (`2026-11-27T14:30:00+01:00`).
pub fn iso_date(s: &str) -> String {
    let s = s.strip_prefix("D:").unwrap_or(s);
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() < 4 {
        return String::from(s);
    }
    let part = |a: usize, b: usize, or: &str| String::from(digits.get(a..b).unwrap_or(or));
    let mut out = alloc::format!(
        "{}-{}-{}T{}:{}:{}",
        part(0, 4, "0000"),
        part(4, 6, "01"),
        part(6, 8, "01"),
        part(8, 10, "00"),
        part(10, 12, "00"),
        part(12, 14, "00")
    );
    let rest = &s[digits.len()..];
    match rest.chars().next() {
        Some('Z') | None => out.push('Z'),
        Some(c @ ('+' | '-')) => {
            let z: String = rest[1..].chars().filter(|c| c.is_ascii_digit()).collect();
            out.push(c);
            out.push_str(z.get(0..2).unwrap_or("00"));
            out.push(':');
            out.push_str(z.get(2..4).unwrap_or("00"));
        }
        _ => {}
    }
    out
}

/// The page a destination is on (an explicit one, a name of one, or an
/// action that goes to one), as a number from 0.
pub fn dest_page(doc: &Doc, d: &Obj, pages: &[Page], names: &mut Option<Vec<(Vec<u8>, Obj)>>) -> Option<usize> {
    let d = doc.res(d);
    match &d {
        Obj::Arr(a) => {
            let first = a.first()?;
            match first {
                Obj::Ref(n, _) => pages.iter().position(|p| p.r.0 == *n),
                // (A destination in another file names its page by number.)
                Obj::Int(i) => Some(*i as usize).filter(|i| *i < pages.len()),
                _ => None,
            }
        }
        Obj::Str(s) | Obj::Name(s) => {
            let all = names.get_or_insert_with(|| named_dests(doc));
            let target = all.iter().find(|e| &e.0 == s)?.1.clone();
            let target = match doc.res(&target) {
                Obj::Dict(dd) => dd.get(b"D").clone(),
                t => t,
            };
            if matches!(doc.res(&target), Obj::Str(_) | Obj::Name(_)) {
                return None;
            }
            dest_page(doc, &target, pages, names)
        }
        Obj::Dict(a) => {
            if a.has(b"D") {
                dest_page(doc, a.get(b"D"), pages, names)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Every named destination: the catalog's `Dests` and its `Names` tree's.
fn named_dests(doc: &Doc) -> Vec<(Vec<u8>, Obj)> {
    let mut out = Vec::new();
    let Some(cat) = doc.catalog() else { return out };
    if let Some(d) = doc.dict(cat.get(b"Dests")) {
        for (k, v) in d.0 {
            out.push((k, v));
        }
    }
    if let Some(names) = doc.dict(cat.get(b"Names")) {
        name_tree(doc, names.get(b"Dests"), &mut out, 0);
    }
    out
}

pub fn name_tree(doc: &Doc, node: &Obj, out: &mut Vec<(Vec<u8>, Obj)>, depth: usize) {
    if depth > 32 {
        return;
    }
    let Some(d) = doc.dict(node) else { return };
    if let Some(ns) = doc.res(d.get(b"Names")).as_arr() {
        for pair in ns.chunks(2) {
            if let (Some(k), Some(v)) = (doc.res(&pair[0]).as_str(), pair.get(1)) {
                out.push((k.to_vec(), v.clone()));
            }
        }
    }
    if let Some(kids) = doc.res(d.get(b"Kids")).as_arr() {
        for k in kids {
            name_tree(doc, k, out, depth + 1);
        }
    }
}

/// The outline, in order: (title, page or none, level from 1).
pub fn outline(doc: &Doc, pages: &[Page]) -> Vec<(String, Option<usize>, usize)> {
    let mut out = Vec::new();
    let Some(cat) = doc.catalog() else { return out };
    let Some(root) = doc.dict(cat.get(b"Outlines")) else { return out };
    let mut names = None;
    let mut seen: Vec<u32> = Vec::new();
    fn walk(
        doc: &Doc,
        first: &Obj,
        level: usize,
        pages: &[Page],
        names: &mut Option<Vec<(Vec<u8>, Obj)>>,
        seen: &mut Vec<u32>,
        out: &mut Vec<(String, Option<usize>, usize)>,
    ) {
        let mut cur = first.clone();
        while let Obj::Ref(n, _) = cur {
            if seen.contains(&n) || seen.len() > 100_000 || level > 32 {
                return;
            }
            seen.push(n);
            let Some(d) = doc.dict(&cur) else { return };
            let title = doc.res(d.get(b"Title")).as_str().map(super::obj::text_of).unwrap_or_default();
            let page = if d.has(b"Dest") {
                dest_page(doc, d.get(b"Dest"), pages, names)
            } else {
                doc.dict(d.get(b"A")).and_then(|a| {
                    if a.get(b"S").is(b"GoTo") {
                        dest_page(doc, a.get(b"D"), pages, names)
                    } else {
                        None
                    }
                })
            };
            out.push((title, page, level));
            walk(doc, d.get(b"First"), level + 1, pages, names, seen, out);
            cur = d.get(b"Next").clone();
        }
    }
    walk(doc, root.get(b"First"), 1, pages, &mut names, &mut seen, &mut out);
    out
}

/// What a file says of itself: its pages, metadata and outline, as JSON.
pub fn info(doc: &Doc) -> Vec<u8> {
    let pages = doc.pages();
    let mut o = Out::default();
    o.raw("{").key("version").str(&doc.version);
    o.key("pages").raw("[");
    for p in &pages {
        let b = doc.page_box(p);
        let r = doc.rotate(p);
        let (w, h) = if r == 90 || r == 270 { (b[3] - b[1], b[2] - b[0]) } else { (b[2] - b[0], b[3] - b[1]) };
        o.next().raw("{").key("width").num(w).key("height").num(h).key("rotate").num(r as f64).raw("}");
    }
    o.raw("]");
    let meta = doc.dict(doc.trailer.get(b"Info")).unwrap_or_default();
    for (k, key) in [
        ("title", &b"Title"[..]),
        ("author", b"Author"),
        ("subject", b"Subject"),
        ("keywords", b"Keywords"),
        ("creator", b"Creator"),
        ("producer", b"Producer"),
    ] {
        let v = doc.res(meta.get(key)).as_str().map(super::obj::text_of).unwrap_or_default();
        o.key(k).str(&v);
    }
    for (k, key) in [("created", &b"CreationDate"[..]), ("modified", b"ModDate")] {
        let v = doc.res(meta.get(key)).as_str().map(super::obj::text_of).map(|s| iso_date(&s)).unwrap_or_default();
        o.key(k).str(&v);
    }
    o.key("outline").raw("[");
    for (title, page, level) in outline(doc, &pages) {
        o.next().raw("{").key("title").str(&title).key("page").num(page.map(|p| p as f64).unwrap_or(-1.0));
        o.key("level").num(level as f64).raw("}");
    }
    o.raw("]");
    let cat = doc.catalog().unwrap_or_default();
    let fields = doc
        .dict(cat.get(b"AcroForm"))
        .map(|a| doc.res(a.get(b"Fields")).as_arr().map(|f| !f.is_empty()).unwrap_or(false))
        .unwrap_or(false);
    o.key("form").raw(if fields { "true" } else { "false" });
    let tagged =
        doc.dict(cat.get(b"MarkInfo")).map(|m| matches!(doc.res(m.get(b"Marked")), Obj::Bool(true))).unwrap_or(false);
    o.key("tagged").raw(if tagged { "true" } else { "false" });
    o.key("repaired").raw(if doc.repaired { "true" } else { "false" });
    o.key("encrypted").raw(if doc.crypt.is_some() { "true" } else { "false" });
    o.raw("}");
    o.0
}

/// The pictures pages draw: each as a file (a JPEG as it is, a JPEG 2000 as
/// it is, any other as a PNG made here) with its size in pixels and where
/// on the page it was drawn.
pub fn images(doc: &Doc, j: &J) -> (Vec<u8>, Vec<Vec<u8>>) {
    let pages = doc.pages();
    let mut o = Out::default();
    let mut blobs: Vec<Vec<u8>> = Vec::new();
    o.raw("[");
    for i in chosen(j, pages.len()) {
        let p = &pages[i];
        let run = page_run(doc, p, true);
        let view = viewer(doc, p);
        let mut done: Vec<u32> = Vec::new();
        for d in &run.images {
            let s = match (&d.stream, d.obj) {
                (Some(s), _) => s.clone(),
                (None, Some(n)) => {
                    if done.contains(&n) {
                        continue;
                    }
                    done.push(n);
                    match doc.get(n).map(|o| (*o).clone()) {
                        Some(Obj::Stream(s)) => s,
                        _ => continue,
                    }
                }
                _ => continue,
            };
            let Some((format, w, h, data)) = picture(doc, &s) else { continue };
            let corners = [apply(&d.m, 0.0, 0.0), apply(&d.m, 1.0, 0.0), apply(&d.m, 0.0, 1.0), apply(&d.m, 1.0, 1.0)];
            let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for (x, y) in corners {
                let (vx, vy) = view(x, y);
                x0 = x0.min(vx);
                y0 = y0.min(vy);
                x1 = x1.max(vx);
                y1 = y1.max(vy);
            }
            o.next().raw("{").key("page").num(i as f64).key("format").str(format);
            o.key("width").num(w as f64).key("height").num(h as f64);
            o.key("place")
                .raw("{")
                .key("x")
                .num(x0)
                .key("y")
                .num(y0)
                .key("width")
                .num(x1 - x0)
                .key("height")
                .num(y1 - y0)
                .raw("}");
            o.key("data").raw("{\"$\":").num(blobs.len() as f64).raw("}").raw("}");
            blobs.push(data);
        }
    }
    o.raw("]");
    (o.0, blobs)
}

/// A picture's samples as a file: (format, width, height, bytes).
fn picture(doc: &Doc, s: &super::obj::Stream) -> Option<(&'static str, u32, u32, Vec<u8>)> {
    let d = &s.dict;
    let w = doc.num(d.get(b"Width")).or_else(|| doc.num(d.get(b"W")))? as u32;
    let h = doc.num(d.get(b"Height")).or_else(|| doc.num(d.get(b"H")))? as u32;
    if w == 0 || h == 0 || (w as u64) * (h as u64) > 100_000_000 {
        return None;
    }
    let decoded = doc.decode(s).ok()?;
    if let Some((f, _)) = &decoded.stopped {
        return match f.as_slice() {
            b"DCTDecode" | b"DCT" => Some(("jpeg", w, h, decoded.data)),
            b"JPXDecode" => Some(("jp2", w, h, decoded.data)),
            b"CCITTFaxDecode" | b"CCF" => Some(("ccitt", w, h, decoded.data)),
            _ => Some(("jbig2", w, h, decoded.data)),
        };
    }
    let mask = matches!(doc.res(d.get(b"ImageMask")), Obj::Bool(true));
    let bpc = if mask { 1 } else { doc.num(d.get(b"BitsPerComponent")).unwrap_or(8.0) as u32 };
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    // The colour space: how many components, and how each sample becomes RGB.
    let cs = doc.res(d.get(b"ColorSpace"));
    let space = Space::of(doc, &cs, 0);
    let comps = if mask { 1 } else { space.comps() };
    let decode: Vec<f64> =
        doc.res(d.get(b"Decode")).as_arr().map(|a| a.iter().filter_map(|x| doc.num(x)).collect()).unwrap_or_default();
    let row = (w as usize * comps * bpc as usize).div_ceil(8);
    let data = &decoded.data;
    let max = ((1u32 << bpc) - 1) as f64;
    let sample = |r: usize, i: usize| -> f64 {
        let bit = i * bpc as usize;
        let at = r * row + bit / 8;
        let v = match bpc {
            8 => *data.get(at).unwrap_or(&0) as u32,
            16 => u16::from_be_bytes([*data.get(at).unwrap_or(&0), *data.get(at + 1).unwrap_or(&0)]) as u32,
            _ => (*data.get(at).unwrap_or(&0) as u32 >> (8 - bpc as usize - bit % 8)) & ((1 << bpc) - 1),
        };
        v as f64
    };
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    for r in 0..h as usize {
        for x in 0..w as usize {
            let mut c = [0.0f64; 4];
            for k in 0..comps.min(4) {
                let v = sample(r, x * comps + k);
                c[k] = match (decode.get(2 * k), decode.get(2 * k + 1)) {
                    (Some(lo), Some(hi)) if !matches!(space, Space::Indexed(..)) => lo + v / max * (hi - lo),
                    _ if matches!(space, Space::Indexed(..)) => v,
                    _ => v / max,
                };
            }
            let px = if mask {
                // A stencil: 0 is painted (black) unless Decode turns it.
                let painted = if decode.first() == Some(&1.0) { c[0] > 0.5 } else { c[0] < 0.5 };
                if painted {
                    [0, 0, 0]
                } else {
                    [255, 255, 255]
                }
            } else {
                space.rgb(&c)
            };
            rgb.extend_from_slice(&px);
        }
    }
    // A soft mask, when it is the same size: the alpha.
    if let Obj::Stream(sm) = doc.res(d.get(b"SMask")) {
        if let Some(("png", mw, mh, _)) = Some((
            "png",
            doc.num(sm.dict.get(b"Width")).unwrap_or(0.0) as u32,
            doc.num(sm.dict.get(b"Height")).unwrap_or(0.0) as u32,
            (),
        )) {
            if mw == w && mh == h {
                if let Ok(md) = doc.decode(&sm) {
                    let mbpc = doc.num(sm.dict.get(b"BitsPerComponent")).unwrap_or(8.0) as usize;
                    if mbpc == 8 && md.stopped.is_none() {
                        let mut rgba = Vec::with_capacity(rgb.len() / 3 * 4);
                        for (i, px) in rgb.chunks_exact(3).enumerate() {
                            rgba.extend_from_slice(px);
                            rgba.push(*md.data.get(i).unwrap_or(&255));
                        }
                        return Some(("png", w, h, super::image::png(w, h, 4, &rgba)));
                    }
                }
            }
        }
    }
    let gray = rgb.chunks_exact(3).all(|p| p[0] == p[1] && p[1] == p[2]);
    if gray {
        let g: Vec<u8> = rgb.chunks_exact(3).map(|p| p[0]).collect();
        return Some(("png", w, h, super::image::png(w, h, 1, &g)));
    }
    Some(("png", w, h, super::image::png(w, h, 3, &rgb)))
}

/// A colour space, as far as a picture's samples need it.
enum Space {
    Gray,
    Rgb,
    Cmyk,
    /// The base space, and its table.
    Indexed(alloc::boxed::Box<Space>, Vec<u8>),
    /// One ink (a separation): 1 is all of it.
    Ink(usize),
}

impl Space {
    fn of(doc: &Doc, o: &Obj, depth: usize) -> Space {
        if depth > 4 {
            return Space::Rgb;
        }
        match doc.res(o) {
            Obj::Name(n) => match n.as_slice() {
                b"DeviceGray" | b"CalGray" | b"G" => Space::Gray,
                b"DeviceCMYK" | b"CMYK" => Space::Cmyk,
                _ => Space::Rgb,
            },
            Obj::Arr(a) => {
                let kind = a.first().and_then(|k| doc.res(k).as_name().map(|n| n.to_vec())).unwrap_or_default();
                match kind.as_slice() {
                    b"ICCBased" => {
                        let n = a.get(1).and_then(|s| doc.dict(s)).and_then(|d| doc.num(d.get(b"N"))).unwrap_or(3.0);
                        match n as usize {
                            1 => Space::Gray,
                            4 => Space::Cmyk,
                            _ => Space::Rgb,
                        }
                    }
                    b"CalGray" => Space::Gray,
                    b"Indexed" | b"I" => {
                        let base = a.get(1).map(|b| Space::of(doc, b, depth + 1)).unwrap_or(Space::Rgb);
                        let table = match a.get(3).map(|t| doc.res(t)) {
                            Some(Obj::Str(s)) => s,
                            Some(Obj::Stream(s)) => doc.decode(&s).map(|d| d.data).unwrap_or_default(),
                            _ => Vec::new(),
                        };
                        Space::Indexed(alloc::boxed::Box::new(base), table)
                    }
                    b"Separation" => Space::Ink(1),
                    b"DeviceN" => Space::Ink(a.get(1).and_then(|n| doc.res(n).as_arr().map(|x| x.len())).unwrap_or(1)),
                    _ => Space::Rgb,
                }
            }
            _ => Space::Rgb,
        }
    }
    fn comps(&self) -> usize {
        match self {
            Space::Gray | Space::Indexed(..) => 1,
            Space::Rgb => 3,
            Space::Cmyk => 4,
            Space::Ink(n) => (*n).clamp(1, 4),
        }
    }
    fn rgb(&self, c: &[f64; 4]) -> [u8; 3] {
        let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        match self {
            Space::Gray => [b(c[0]); 3],
            Space::Rgb => [b(c[0]), b(c[1]), b(c[2])],
            Space::Cmyk => {
                let k = 1.0 - c[3];
                [b((1.0 - c[0]) * k), b((1.0 - c[1]) * k), b((1.0 - c[2]) * k)]
            }
            Space::Ink(_) => [b(1.0 - c[0]); 3],
            Space::Indexed(base, table) => {
                let n = base.comps();
                let i = c[0] as usize * n;
                let mut v = [0.0; 4];
                for k in 0..n.min(4) {
                    v[k] = *table.get(i + k).unwrap_or(&0) as f64 / 255.0;
                }
                base.rgb(&v)
            }
        }
    }
}
