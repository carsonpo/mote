//! Fonts for writing: the 14 standard ones (named, never embedded: every
//! reader has them) and TrueType or OpenType files embedded, cut down to the
//! glyphs used. Text is measured here, and turned into the codes a page's
//! content shows.
//!
//! A standard font is written in WinAnsiEncoding (Symbol and ZapfDingbats in
//! their own): a character outside it is shown as `?`. An embedded font is a
//! Type 0 font of glyphs by number (Identity-H), with the font's own kerning
//! and ligatures, and a ToUnicode map, so its text is copied and searched as
//! it was written.

use super::obj::{fmt_num, Dict, Obj, W};
use super::std14;
use super::{sfnt, Font};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// The standard fonts' names, in the order of `std14::WIN`, then Symbol and ZapfDingbats.
pub const STANDARD: [&str; 14] = [
    "Helvetica",
    "Helvetica-Bold",
    "Helvetica-Oblique",
    "Helvetica-BoldOblique",
    "Times-Roman",
    "Times-Bold",
    "Times-Italic",
    "Times-BoldItalic",
    "Courier",
    "Courier-Bold",
    "Courier-Oblique",
    "Courier-BoldOblique",
    "Symbol",
    "ZapfDingbats",
];

/// Ascent and descent (below the line, negative), in thousandths of an em:
/// Helvetica's, Times', Courier's, and the two of symbols.
const STD_LINE: [(f64, f64); 4] = [(718.0, -207.0), (683.0, -217.0), (629.0, -157.0), (800.0, -200.0)];

/// A glyph to show: its code in the font's encoding (one byte, or two for
/// an embedded font's glyph), and where the next one goes.
#[derive(Clone, Debug)]
pub struct Glyph {
    /// `u16::MAX`: no glyph, only a move (`kern`).
    pub code: u16,
    /// The glyph's own width, in thousandths of an em (what the font's widths say).
    pub width: f64,
    /// How much further on the next glyph starts than `width` says (kerning), in thousandths of an em.
    pub kern: f64,
    /// A space: a justified line puts its extra room here.
    pub space: bool,
}

pub struct Embedded<'a> {
    pub font: Font<'a>,
    pub name: String,
    pub units: f64,
    pub ascent: f64,
    pub descent: f64,
    pub cap: f64,
    pub bbox: [f64; 4],
    pub italic_angle: f64,
    pub fixed: bool,
    pub cff: bool,
    /// Every glyph shown, and the text it stands for.
    pub used: BTreeMap<u16, String>,
    /// Every character shown, for the subset.
    pub chars: String,
}

pub enum Face<'a> {
    /// One of the 14, by its place in `STANDARD`.
    Std(usize),
    Emb(alloc::boxed::Box<Embedded<'a>>),
}

/// The fonts of a document being written.
pub struct Fonts<'a> {
    pub faces: Vec<Face<'a>>,
    /// The program's own names for its fonts, and their face.
    pub named: Vec<(String, usize)>,
    pub used: Vec<bool>,
}

impl<'a> Default for Fonts<'a> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Fonts<'a> {
    pub fn new() -> Fonts<'a> {
        let mut f = Fonts { faces: Vec::new(), named: Vec::new(), used: Vec::new() };
        for i in 0..14 {
            f.faces.push(Face::Std(i));
            f.used.push(false);
        }
        f
    }

    /// Adds a font file under a name; the error says what is wrong with it.
    pub fn add(&mut self, name: &str, data: &'a [u8]) -> Result<usize, &'static str> {
        let font = Font::open(data, 0).map_err(|e| match e {
            1 => "is not a font file (give a .ttf or .otf, or what font.open made)",
            _ => "is damaged, or of a kind that is not read",
        })?;
        let t = |tag: &[u8; 4]| font.table(tag).unwrap_or(&[]);
        let (head, hhea, os2, post) = (t(b"head"), t(b"hhea"), t(b"OS/2"), t(b"post"));
        let units = font.units as f64;
        let em = |v: i32| v as f64 * 1000.0 / units;
        let i16_at = |d: &[u8], at: usize| super::i16_at(d, at).unwrap_or(0);
        let selection = super::u16_at(os2, 62).unwrap_or(0);
        let mut line = (i16_at(hhea, 4), i16_at(hhea, 6));
        if os2.len() >= 78 && (selection & 0x80 != 0 || (line.0 == 0 && line.1 == 0)) {
            line = (i16_at(os2, 68), i16_at(os2, 70));
        }
        let cap = if super::u16_at(os2, 0).unwrap_or(0) >= 2 && os2.len() >= 90 { i16_at(os2, 88) } else { 0 };
        let angle = super::u32_at(post, 4).unwrap_or(0) as u32 as i32 as f64 / 65536.0;
        let mut ps: String =
            font.name(6).chars().filter(|c| c.is_ascii_graphic() && !"()<>[]{}/%#".contains(*c)).collect();
        if ps.is_empty() {
            ps = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        }
        if ps.is_empty() {
            ps = String::from("Font");
        }
        let e = Embedded {
            name: ps,
            units,
            ascent: em(line.0),
            descent: em(line.1.min(0)),
            cap: if cap > 0 { em(cap) } else { em(line.0) * 0.7 },
            bbox: [em(i16_at(head, 36)), em(i16_at(head, 38)), em(i16_at(head, 40)), em(i16_at(head, 42))],
            italic_angle: angle,
            fixed: super::u32_at(post, 12).unwrap_or(0) != 0,
            cff: font.table(b"glyf").is_none(),
            font,
            used: BTreeMap::new(),
            chars: String::new(),
        };
        self.faces.push(Face::Emb(alloc::boxed::Box::new(e)));
        self.used.push(false);
        let i = self.faces.len() - 1;
        self.named.push((String::from(name), i));
        Ok(i)
    }

    /// The face a part asks for: one of the program's fonts by its name
    /// (with " Bold", " Italic", " Bold Italic" tried first when it asks for
    /// those), or a standard family (Helvetica, Times, Courier, and sans,
    /// serif, mono), or a standard font by its full name. With it, what must
    /// be made by hand because the program has no such face: bold, italic.
    pub fn pick(&self, family: &str, bold: bool, italic: bool) -> Option<(usize, bool, bool)> {
        let own = |n: &str| self.named.iter().find(|e| e.0 == n).map(|e| e.1);
        if !self.named.is_empty() {
            let mut tries: Vec<(String, bool, bool)> = Vec::new();
            match (bold, italic) {
                (true, true) => {
                    tries.push((alloc::format!("{family} Bold Italic"), false, false));
                    tries.push((alloc::format!("{family} Bold"), false, true));
                    tries.push((alloc::format!("{family} Italic"), true, false));
                }
                (true, false) => tries.push((alloc::format!("{family} Bold"), false, false)),
                (false, true) => tries.push((alloc::format!("{family} Italic"), false, false)),
                _ => {}
            }
            tries.push((String::from(family), bold, italic));
            for (n, b, i) in tries {
                if let Some(f) = own(&n) {
                    return Some((f, b, i));
                }
            }
        }
        let lower: String = family.chars().map(|c| c.to_ascii_lowercase()).collect();
        let base = match lower.as_str() {
            "helvetica" | "sans" | "sans-serif" | "arial" => 0,
            "times" | "times-roman" | "times new roman" | "serif" => 4,
            "courier" | "mono" | "monospace" | "courier new" => 8,
            "symbol" => return Some((12, false, false)),
            "zapfdingbats" | "dingbats" => return Some((13, false, false)),
            _ => return STANDARD.iter().position(|s| *s == family).map(|i| (i, false, false)),
        };
        Some((base + bold as usize + 2 * italic as usize, false, false))
    }

    /// Ascent and descent (negative), in ems.
    pub fn line(&self, face: usize) -> (f64, f64) {
        match &self.faces[face] {
            Face::Std(i) => {
                let l = STD_LINE[(*i / 4).min(3)];
                (l.0 / 1000.0, l.1 / 1000.0)
            }
            Face::Emb(e) => (e.ascent / 1000.0, e.descent / 1000.0),
        }
    }

    /// A text as glyphs in a face, and its width in thousandths of an em.
    /// `mark`: the glyphs are to be shown, so an embedded font keeps them.
    pub fn shape(&mut self, face: usize, text: &str, mark: bool) -> (Vec<Glyph>, f64) {
        let mut out = Vec::new();
        let mut width = 0.0;
        match &mut self.faces[face] {
            Face::Std(i) => {
                let i = *i;
                for c in text.chars() {
                    let c = match c {
                        '\t' | '\u{a0}' => ' ',
                        '\u{2011}' => '-',
                        c => c,
                    };
                    let (code, w) = std_code(i, c);
                    width += w;
                    out.push(Glyph { code: code as u16, width: w, kern: 0.0, space: c == ' ' });
                }
            }
            Face::Emb(e) => {
                let run = super::shape(&e.font, text, true, true);
                let units: Vec<u16> = text.encode_utf16().collect();
                let k = 1000.0 / e.units;
                if let Some(first) = run.first() {
                    if first.dx != 0 {
                        // (A first glyph moved from its place: the move goes before it.)
                        out.push(Glyph { code: u16::MAX, width: 0.0, kern: first.dx as f64 * k, space: false });
                        width += first.dx as f64 * k;
                    }
                }
                for (n, p) in run.iter().enumerate() {
                    let natural = e.font.advance(p.id) as f64 * k;
                    let next_dx = run.get(n + 1).map(|q| q.dx).unwrap_or(0) as f64 * k;
                    let kern = p.advance as f64 * k + next_dx - p.dx as f64 * k - natural;
                    let from = p.at.min(units.len());
                    let to = (p.at + p.chars).min(units.len());
                    let said: String =
                        char::decode_utf16(units[from..to].iter().cloned()).map(|c| c.unwrap_or('\u{fffd}')).collect();
                    let space = said == " ";
                    if mark {
                        if p.id != 0 {
                            e.used.entry(p.id as u16).or_insert_with(|| said.clone());
                        }
                        e.chars.push_str(&said);
                    }
                    width += natural + kern;
                    out.push(Glyph { code: p.id as u16, width: natural, kern, space });
                }
            }
        }
        if mark {
            self.used[face] = true;
        }
        (out, width)
    }

    /// How wide a text is in a face at a size, in points.
    pub fn width(&mut self, face: usize, text: &str, size: f64) -> f64 {
        self.shape(face, text, false).1 * size / 1000.0
    }

    /// Whether the face has a glyph for every character of the text.
    pub fn has(&self, face: usize, text: &str) -> bool {
        match &self.faces[face] {
            Face::Std(i) => text.chars().all(|c| c == ' ' || std_has(*i, c)),
            Face::Emb(e) => text.chars().all(|c| c.is_whitespace() || e.font.glyph(c as u32) != 0),
        }
    }

    pub fn two_byte(&self, face: usize) -> bool {
        matches!(self.faces[face], Face::Emb(_))
    }

    /// Writes glyphs as a `TJ` array's contents (without the brackets).
    /// `extra`: points added after each space (a justified line); `size`
    /// turns those into thousandths of an em.
    pub fn show(&self, face: usize, glyphs: &[Glyph], extra: f64, size: f64, w: &mut W) {
        let two = self.two_byte(face);
        let hex = b"0123456789ABCDEF";
        let mut open = false;
        let mut pending: f64 = 0.0;
        for g in glyphs {
            if g.code != u16::MAX {
                if pending.abs() > 0.001 {
                    if open {
                        w.b(if two { b">" } else { b")" });
                        open = false;
                    }
                    w.s(&fmt_num(-pending, 2));
                    pending = 0.0;
                }
                if !open {
                    w.b(if two { b"<" } else { b"(" });
                    open = true;
                }
                if two {
                    for k in [12, 8, 4, 0] {
                        w.0.push(hex[((g.code >> k) & 15) as usize]);
                    }
                } else {
                    let c = g.code as u8;
                    match c {
                        b'(' | b')' | b'\\' => {
                            w.0.push(b'\\');
                            w.0.push(c);
                        }
                        32..=126 => w.0.push(c),
                        c => {
                            w.0.push(b'\\');
                            w.0.push(b'0' + (c >> 6));
                            w.0.push(b'0' + ((c >> 3) & 7));
                            w.0.push(b'0' + (c & 7));
                        }
                    }
                }
            }
            pending += g.kern;
            if g.space && extra != 0.0 && size > 0.0 {
                pending += extra * 1000.0 / size;
            }
        }
        if open {
            w.b(if two { b">" } else { b")" });
        }
    }

    /// The objects of each font used: (its face, the font's own object, and
    /// every object that makes it: number, dictionary, and a stream's data).
    /// `alloc` gives object numbers.
    #[allow(clippy::type_complexity)]
    pub fn objects(&mut self, alloc: &mut dyn FnMut() -> u32) -> Vec<(usize, u32, Vec<(u32, Obj, Option<Vec<u8>>)>)> {
        let mut out = Vec::new();
        for i in 0..self.faces.len() {
            if !self.used[i] {
                continue;
            }
            let n = alloc();
            let mut objs: Vec<(u32, Obj, Option<Vec<u8>>)> = Vec::new();
            match &self.faces[i] {
                Face::Std(s) => {
                    let mut d = Dict::default()
                        .with(b"Type", Obj::name("Font"))
                        .with(b"Subtype", Obj::name("Type1"))
                        .with(b"BaseFont", Obj::name(STANDARD[*s]))
                        .with(b"FirstChar", Obj::Int(32))
                        .with(b"LastChar", Obj::Int(255));
                    let ws: &[u16] = match s {
                        12 => &std14::SYMBOL,
                        13 => &std14::DINGBATS,
                        s => &std14::WIN[*s],
                    };
                    d.set(b"Widths", Obj::Arr(ws.iter().map(|w| Obj::Int(*w as i64)).collect()));
                    if *s < 12 {
                        d.set(b"Encoding", Obj::name("WinAnsiEncoding"));
                    }
                    objs.push((n, Obj::Dict(d), None));
                }
                Face::Emb(e) => {
                    let (cid, desc, file, map) = (alloc(), alloc(), alloc(), alloc());
                    // Six capitals before the name say the font is a subset (9.6.4).
                    let mut h: u32 = 2166136261;
                    for g in e.used.keys() {
                        h = (h ^ *g as u32).wrapping_mul(16777619);
                    }
                    for b in e.name.bytes() {
                        h = (h ^ b as u32).wrapping_mul(16777619);
                    }
                    let tag: String = (0..6).map(|k| (b'A' + ((h >> (k * 5)) % 26) as u8) as char).collect();
                    let base = alloc::format!("{tag}+{}", e.name);
                    let program = sfnt::subset(&e.font, &e.chars).unwrap_or_else(|| e.font.d.to_vec());
                    let mut flags = 4;
                    if e.fixed {
                        flags |= 1;
                    }
                    if e.italic_angle != 0.0 {
                        flags |= 64;
                    }
                    let fd = Dict::default()
                        .with(b"Type", Obj::name("FontDescriptor"))
                        .with(b"FontName", Obj::Name(base.as_bytes().to_vec()))
                        .with(b"Flags", Obj::Int(flags))
                        .with(b"FontBBox", Obj::Arr(e.bbox.iter().map(|v| Obj::num(super::obj::round(*v))).collect()))
                        .with(b"ItalicAngle", Obj::num(e.italic_angle))
                        .with(b"Ascent", Obj::num(super::obj::round(e.ascent)))
                        .with(b"Descent", Obj::num(super::obj::round(e.descent)))
                        .with(b"CapHeight", Obj::num(super::obj::round(e.cap)))
                        .with(b"StemV", Obj::Int(80))
                        .with(if e.cff { b"FontFile3" } else { b"FontFile2" }, Obj::Ref(file, 0));
                    // Widths: runs of glyphs whose numbers follow on, each run with its widths.
                    let k = 1000.0 / e.units;
                    let mut wa: Vec<Obj> = Vec::new();
                    let mut run: Option<(u16, Vec<Obj>)> = None;
                    for g in e.used.keys() {
                        let wv = Obj::num(super::obj::round(e.font.advance(*g as usize) as f64 * k));
                        match &mut run {
                            Some((start, ws)) if *start as usize + ws.len() == *g as usize => ws.push(wv),
                            _ => {
                                if let Some((start, ws)) = run.take() {
                                    wa.push(Obj::Int(start as i64));
                                    wa.push(Obj::Arr(ws));
                                }
                                run = Some((*g, alloc::vec![wv]));
                            }
                        }
                    }
                    if let Some((start, ws)) = run.take() {
                        wa.push(Obj::Int(start as i64));
                        wa.push(Obj::Arr(ws));
                    }
                    let info = Dict::default()
                        .with(b"Registry", Obj::str(b"Adobe"))
                        .with(b"Ordering", Obj::str(b"Identity"))
                        .with(b"Supplement", Obj::Int(0));
                    let mut cd = Dict::default()
                        .with(b"Type", Obj::name("Font"))
                        .with(b"Subtype", Obj::name(if e.cff { "CIDFontType0" } else { "CIDFontType2" }))
                        .with(b"BaseFont", Obj::Name(base.as_bytes().to_vec()))
                        .with(b"CIDSystemInfo", Obj::Dict(info))
                        .with(b"FontDescriptor", Obj::Ref(desc, 0))
                        .with(b"DW", Obj::Int(1000))
                        .with(b"W", Obj::Arr(wa));
                    if !e.cff {
                        cd.set(b"CIDToGIDMap", Obj::name("Identity"));
                    }
                    let top = Dict::default()
                        .with(b"Type", Obj::name("Font"))
                        .with(b"Subtype", Obj::name("Type0"))
                        .with(b"BaseFont", Obj::Name(base.as_bytes().to_vec()))
                        .with(b"Encoding", Obj::name("Identity-H"))
                        .with(b"DescendantFonts", Obj::Arr(alloc::vec![Obj::Ref(cid, 0)]))
                        .with(b"ToUnicode", Obj::Ref(map, 0));
                    objs.push((n, Obj::Dict(top), None));
                    objs.push((cid, Obj::Dict(cd), None));
                    objs.push((desc, Obj::Dict(fd), None));
                    let mut ff = Dict::default();
                    if e.cff {
                        ff.set(b"Subtype", Obj::name("OpenType"));
                    } else {
                        ff.set(b"Length1", Obj::Int(program.len() as i64));
                    }
                    objs.push((file, Obj::Dict(ff), Some(program)));
                    objs.push((map, Obj::Dict(Dict::default()), Some(to_unicode(&e.used))));
                }
            }
            out.push((i, n, objs));
        }
        out
    }
}

/// A standard font's code for a character, and its width.
fn std_code(font: usize, c: char) -> (u8, f64) {
    let (code, table): (Option<u8>, &[u16; 224]) = match font {
        12 => (codes_of(&std14::SYMBOL_CODES, c), &std14::SYMBOL),
        13 => (codes_of(&std14::DINGBATS_CODES, c), &std14::DINGBATS),
        f => (super::enc::win_code(c), &std14::WIN[f]),
    };
    let code = match code {
        Some(c) if c >= 32 && table[(c - 32) as usize] > 0 => c,
        _ => match font {
            12 | 13 => 32,
            _ => b'?',
        },
    };
    (code, table[(code - 32) as usize] as f64)
}

fn std_has(font: usize, c: char) -> bool {
    let (code, table): (Option<u8>, &[u16; 224]) = match font {
        12 => (codes_of(&std14::SYMBOL_CODES, c), &std14::SYMBOL),
        13 => (codes_of(&std14::DINGBATS_CODES, c), &std14::DINGBATS),
        f => (super::enc::win_code(c), &std14::WIN[f]),
    };
    matches!(code, Some(c) if c >= 32 && table[(c - 32) as usize] > 0)
}

fn codes_of(t: &[(u32, u8)], c: char) -> Option<u8> {
    t.binary_search_by(|e| e.0.cmp(&(c as u32))).ok().map(|i| t[i].1)
}

/// The ToUnicode map of an embedded font (9.10.3): each glyph and its text.
fn to_unicode(used: &BTreeMap<u16, String>) -> Vec<u8> {
    let mut w = W::default();
    w.s("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n");
    w.s("/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n");
    w.s(
        "/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let rows: Vec<(&u16, &String)> = used.iter().filter(|e| !e.1.is_empty()).collect();
    let hex = b"0123456789ABCDEF";
    for chunk in rows.chunks(100) {
        w.i(chunk.len() as i64).s("beginbfchar\n");
        for (g, t) in chunk {
            w.b(b"<");
            for k in [12, 8, 4, 0] {
                w.0.push(hex[((**g >> k) & 15) as usize]);
            }
            w.b(b"> <");
            for u in t.encode_utf16() {
                for k in [12, 8, 4, 0] {
                    w.0.push(hex[((u >> k) & 15) as usize]);
                }
            }
            w.b(b">\n");
        }
        w.s("endbfchar\n");
    }
    w.s("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    w.0
}
