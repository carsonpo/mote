//! A document made from parts: what flows down the page (headings,
//! paragraphs, lists, tables, pictures, space, rules, page breaks) is laid
//! out between the margins and onto as many pages as it takes; what is
//! placed (anything with `at`, and drawing: rectangles, lines, circles,
//! paths, groups, links) goes where it says on the page the flow is on.
//! Headers and footers are set on every page afterwards, when the number of
//! pages is known (`{page}`, `{pages}`).
//!
//! Lengths are points (72 to the inch), from the page's top left corner, y
//! downwards; this module turns them into PDF's space (y upwards) as it
//! writes.

use super::fonts::{Fonts, Glyph};
use super::image::{self, Xobj};
use super::json::J;
use super::obj::{Dict, Obj, W};
use super::write::{self, Pdf};
use super::{Error, Result};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

fn err<T>(s: String) -> Result<T> {
    Err(Error(s))
}

/// A page size by its name, in points (portrait).
pub fn paper(name: &str) -> Option<(f64, f64)> {
    let mm = |w: f64, h: f64| Some((w * 72.0 / 25.4, h * 72.0 / 25.4));
    match name.to_ascii_lowercase().as_str() {
        "a3" => mm(297.0, 420.0),
        "a4" => mm(210.0, 297.0),
        "a5" => mm(148.0, 210.0),
        "a6" => mm(105.0, 148.0),
        "b5" => mm(176.0, 250.0),
        "letter" => Some((612.0, 792.0)),
        "legal" => Some((612.0, 1008.0)),
        "tabloid" => Some((792.0, 1224.0)),
        "executive" => Some((522.0, 756.0)),
        _ => None,
    }
}

/// A colour: RGB, or CMYK for print (each 0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    v: [f64; 4],
    cmyk: bool,
}

impl Ink {
    pub const BLACK: Ink = Ink { v: [0.0; 4], cmyk: false };
    pub fn gray(g: f64) -> Ink {
        Ink { v: [g, g, g, 0.0], cmyk: false }
    }
    pub fn rgb(r: f64, g: f64, b: f64) -> Ink {
        Ink { v: [r, g, b, 0.0], cmyk: false }
    }
    /// Its numbers, as many as its operator takes.
    pub fn parts(&self) -> &[f64] {
        if self.cmyk {
            &self.v
        } else {
            &self.v[..3]
        }
    }
    /// As RGB (a gradient's colours are).
    pub fn as_rgb(&self) -> [f64; 3] {
        if self.cmyk {
            let k = 1.0 - self.v[3];
            [(1.0 - self.v[0]) * k, (1.0 - self.v[1]) * k, (1.0 - self.v[2]) * k]
        } else {
            [self.v[0], self.v[1], self.v[2]]
        }
    }
}

/// A colour: `#rgb`, `#rrggbb`, `cmyk(c, m, y, k)` in percent, a few names,
/// or "none" (`Some(None)`).
pub fn color(s: &str) -> Option<Option<Ink>> {
    let hex = |h: &str| u32::from_str_radix(h, 16).ok();
    let rgb = |v: u32| {
        Some(Some(Ink::rgb((v >> 16 & 255) as f64 / 255.0, (v >> 8 & 255) as f64 / 255.0, (v & 255) as f64 / 255.0)))
    };
    let s = s.trim();
    if let Some(inner) = s.strip_prefix("cmyk(").and_then(|r| r.strip_suffix(')')) {
        let v: Vec<f64> =
            inner.split(',').filter_map(|p| super::json::number(p.trim().trim_end_matches('%'))).collect();
        if v.len() != 4 || v.iter().any(|c| !(0.0..=100.0).contains(c)) {
            return None;
        }
        return Some(Some(Ink { v: [v[0] / 100.0, v[1] / 100.0, v[2] / 100.0, v[3] / 100.0], cmyk: true }));
    }
    if let Some(h) = s.strip_prefix('#') {
        return match h.len() {
            3 => {
                let v = hex(h)?;
                rgb((v >> 8 & 15) * 0x110000 + (v >> 4 & 15) * 0x1100 + (v & 15) * 0x11)
            }
            6 | 8 => rgb(hex(&h[..6])?),
            _ => None,
        };
    }
    let v = match s.to_ascii_lowercase().as_str() {
        "none" | "transparent" | "" => return Some(None),
        "black" => 0,
        "white" => 0xffffff,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "purple" => 0x800080,
        "navy" => 0x000080,
        "teal" => 0x008080,
        "maroon" => 0x800000,
        _ => return None,
    };
    rgb(v)
}

type Mat = [f64; 6];

fn mul(a: &Mat, b: &Mat) -> Mat {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

/// A piece of a path, in the page's own space (y down).
#[derive(Clone, Copy, Debug)]
pub enum Seg {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Z,
}

/// An SVG path's `d` (M L H V C S Q T A Z, each also relative) as pieces.
pub fn svg_path(d: &str) -> Option<Vec<Seg>> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0);
    let mut cmd = b'M';
    // The last control point, for S and T.
    let mut last_c: Option<(f64, f64)> = None;
    let mut last_q: Option<(f64, f64)> = None;
    let skip = |i: &mut usize| {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',' || b[*i] == b'\n' || b[*i] == b'\t' || b[*i] == b'\r') {
            *i += 1;
        }
    };
    let num = |i: &mut usize| -> Option<f64> {
        skip(i);
        let start = *i;
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
            *i += 1;
        }
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'.' && !dot)) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        if *i < b.len() && (b[*i] == b'e' || b[*i] == b'E') {
            *i += 1;
            if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
                *i += 1;
            }
            while *i < b.len() && b[*i].is_ascii_digit() {
                *i += 1;
            }
        }
        super::json::number(core::str::from_utf8(&b[start..*i]).ok()?)
    };
    let flag = |i: &mut usize| -> Option<bool> {
        skip(i);
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    };
    loop {
        skip(&mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if cmd == b'Z' || cmd == b'z' {
                out.push(Seg::Z);
                x = sx;
                y = sy;
                last_c = None;
                last_q = None;
                continue;
            }
        } else if cmd == b'Z' || cmd == b'z' {
            return None;
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                x = ox + num(&mut i)?;
                y = oy + num(&mut i)?;
                out.push(Seg::M(x, y));
                sx = x;
                sy = y;
                // (Numbers after a move are lines.)
                cmd = if rel { b'l' } else { b'L' };
                last_c = None;
                last_q = None;
            }
            b'L' => {
                x = ox + num(&mut i)?;
                y = oy + num(&mut i)?;
                out.push(Seg::L(x, y));
                last_c = None;
                last_q = None;
            }
            b'H' => {
                x = ox + num(&mut i)?;
                out.push(Seg::L(x, y));
                last_c = None;
                last_q = None;
            }
            b'V' => {
                y = oy + num(&mut i)?;
                out.push(Seg::L(x, y));
                last_c = None;
                last_q = None;
            }
            b'C' | b'S' => {
                let (x1, y1) = if cmd.to_ascii_uppercase() == b'C' {
                    (ox + num(&mut i)?, oy + num(&mut i)?)
                } else {
                    match last_c {
                        Some((cx, cy)) => (2.0 * x - cx, 2.0 * y - cy),
                        None => (x, y),
                    }
                };
                let (x2, y2) = (ox + num(&mut i)?, oy + num(&mut i)?);
                let (ex, ey) = (ox + num(&mut i)?, oy + num(&mut i)?);
                out.push(Seg::C(x1, y1, x2, y2, ex, ey));
                last_c = Some((x2, y2));
                last_q = None;
                x = ex;
                y = ey;
            }
            b'Q' | b'T' => {
                let (qx, qy) = if cmd.to_ascii_uppercase() == b'Q' {
                    (ox + num(&mut i)?, oy + num(&mut i)?)
                } else {
                    match last_q {
                        Some((cx, cy)) => (2.0 * x - cx, 2.0 * y - cy),
                        None => (x, y),
                    }
                };
                let (ex, ey) = (ox + num(&mut i)?, oy + num(&mut i)?);
                out.push(Seg::C(
                    x + (qx - x) * 2.0 / 3.0,
                    y + (qy - y) * 2.0 / 3.0,
                    ex + (qx - ex) * 2.0 / 3.0,
                    ey + (qy - ey) * 2.0 / 3.0,
                    ex,
                    ey,
                ));
                last_q = Some((qx, qy));
                last_c = None;
                x = ex;
                y = ey;
            }
            b'A' => {
                let (rx, ry, rot) = (num(&mut i)?, num(&mut i)?, num(&mut i)?);
                let (large, sweep) = (flag(&mut i)?, flag(&mut i)?);
                let (ex, ey) = (ox + num(&mut i)?, oy + num(&mut i)?);
                arc(&mut out, (x, y), (rx, ry), rot, large, sweep, (ex, ey));
                x = ex;
                y = ey;
                last_c = None;
                last_q = None;
            }
            _ => return None,
        }
    }
    Some(out)
}

/// An elliptical arc as cubic curves (SVG's endpoint form, turned into its centre form).
fn arc(out: &mut Vec<Seg>, from: (f64, f64), r: (f64, f64), rot: f64, large: bool, sweep: bool, to: (f64, f64)) {
    let (mut rx, mut ry) = (r.0.abs(), r.1.abs());
    if rx == 0.0 || ry == 0.0 || (from.0 == to.0 && from.1 == to.1) {
        out.push(Seg::L(to.0, to.1));
        return;
    }
    let phi = rot.to_radians();
    let (cs, sn) = (cos(phi), sin(phi));
    let dx = (from.0 - to.0) / 2.0;
    let dy = (from.1 - to.1) / 2.0;
    let x1 = cs * dx + sn * dy;
    let y1 = -sn * dx + cs * dy;
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1.0 {
        let s = sqrt(lambda);
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = sqrt((num / den).max(0.0));
    if large == sweep {
        co = -co;
    }
    let cx1 = co * rx * y1 / ry;
    let cy1 = -co * ry * x1 / rx;
    let cx = cs * cx1 - sn * cy1 + (from.0 + to.0) / 2.0;
    let cy = sn * cx1 + cs * cy1 + (from.1 + to.1) / 2.0;
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let a = atan2(ux * vy - uy * vx, ux * vx + uy * vy);
        a
    };
    let t1 = angle(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = angle((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let tau = core::f64::consts::PI * 2.0;
    if !sweep && dt > 0.0 {
        dt -= tau;
    } else if sweep && dt < 0.0 {
        dt += tau;
    }
    let n = super::obj::ceil(dt.abs() / (core::f64::consts::PI / 2.0)).max(1.0) as usize;
    let step = dt / n as f64;
    let k = 4.0 / 3.0 * tan(step / 4.0);
    let point = |t: f64| {
        let (x, y) = (rx * cos(t), ry * sin(t));
        (cs * x - sn * y + cx, sn * x + cs * y + cy)
    };
    let deriv = |t: f64| {
        let (x, y) = (-rx * sin(t), ry * cos(t));
        (cs * x - sn * y, sn * x + cs * y)
    };
    let mut t = t1;
    for _ in 0..n {
        let (p0, d0) = (point(t), deriv(t));
        let t2 = t + step;
        let (p3, d3) = (point(t2), deriv(t2));
        out.push(Seg::C(p0.0 + k * d0.0, p0.1 + k * d0.1, p3.0 - k * d3.0, p3.1 - k * d3.1, p3.0, p3.1));
        t = t2;
    }
}

// Trigonometry without `std`: enough for drawing.
pub fn sin(x: f64) -> f64 {
    let tau = core::f64::consts::PI * 2.0;
    let mut x = x % tau;
    if x > core::f64::consts::PI {
        x -= tau;
    } else if x < -core::f64::consts::PI {
        x += tau;
    }
    // (Folded to within a quarter turn, then a series.)
    let half = core::f64::consts::FRAC_PI_2;
    if x > half {
        x = core::f64::consts::PI - x;
    } else if x < -half {
        x = -core::f64::consts::PI - x;
    }
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    for k in 1..12 {
        term *= -x2 / ((2 * k) as f64 * (2 * k + 1) as f64);
        sum += term;
    }
    sum
}
pub fn cos(x: f64) -> f64 {
    sin(x + core::f64::consts::FRAC_PI_2)
}
fn tan(x: f64) -> f64 {
    sin(x) / cos(x)
}
pub fn sqrt(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut r = if x > 1.0 { x / 2.0 } else { 1.0 };
    for _ in 0..60 {
        let next = 0.5 * (r + x / r);
        if (next - r).abs() <= 1e-15 * r {
            return next;
        }
        r = next;
    }
    r
}
fn atan(x: f64) -> f64 {
    // atan x = 2 atan(x / (1 + sqrt(1 + x²))), halved until small, then a series.
    let mut x = x;
    let mut scale = 1.0;
    while x.abs() > 0.1 {
        x /= 1.0 + sqrt(1.0 + x * x);
        scale *= 2.0;
    }
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    for k in 1..12 {
        term *= -x2;
        sum += term / (2 * k + 1) as f64;
    }
    sum * scale
}
pub fn atan2(y: f64, x: f64) -> f64 {
    let pi = core::f64::consts::PI;
    if x > 0.0 {
        atan(y / x)
    } else if x < 0.0 {
        atan(y / x) + if y >= 0.0 { pi } else { -pi }
    } else if y > 0.0 {
        pi / 2.0
    } else if y < 0.0 {
        -pi / 2.0
    } else {
        0.0
    }
}

/// The style of a run of text.
#[derive(Clone, Debug)]
struct Style {
    /// The family asked for, and whether bold and italic were.
    fam: String,
    want_bold: bool,
    want_italic: bool,
    face: usize,
    /// Bold and italic made by hand (the family has no such face).
    bold: bool,
    italic: bool,
    size: f64,
    color: Ink,
    link: Option<String>,
    underline: bool,
    /// Wider or narrower (1 is as the font is), taller or shorter, and slanted (degrees).
    sx: f64,
    sy: f64,
    skew: f64,
}

impl PartialEq for Style {
    fn eq(&self, o: &Style) -> bool {
        self.face == o.face
            && self.fam == o.fam
            && self.want_bold == o.want_bold
            && self.want_italic == o.want_italic
            && self.bold == o.bold
            && self.italic == o.italic
            && self.size == o.size
            && self.color == o.color
            && self.link == o.link
            && self.underline == o.underline
            && self.sx == o.sx
            && self.sy == o.sy
            && self.skew == o.skew
    }
}

/// A piece of a paragraph: a word, a space, or a line break.
#[derive(Clone, Debug)]
enum Piece {
    Word { text: String, style: usize, width: f64, glue: bool },
    Space { style: usize, width: f64 },
    Break,
}

/// A line laid out: its pieces, how wide they are, and whether a break in
/// the text ended it (a justified paragraph leaves that one as it is).
struct Line {
    pieces: Vec<Piece>,
    width: f64,
    hard: bool,
}

#[derive(Clone, Copy)]
struct Frame {
    x0: f64,
    x1: f64,
    /// Where the flow must stop on the page, and whether it may go on to a new one.
    bottom: f64,
    breaks: bool,
}

enum Annot {
    Uri([f64; 4], String),
    Named([f64; 4], String),
}

struct PageOut {
    w: f64,
    h: f64,
    /// Where it is cut (a printer's trim) and how far its bleed reaches: x, y, width, height.
    trim: Option<[f64; 4]>,
    bleed: Option<[f64; 4]>,
    content: W,
    annots: Vec<Annot>,
}

pub struct Maker<'a> {
    blobs: &'a [&'a [u8]],
    pub fonts: Fonts<'a>,
    pages: Vec<PageOut>,
    /// Pictures by the byte string they came from.
    images: Vec<(usize, Xobj)>,
    /// Opacities in hundredths, each a graphics state.
    alphas: Vec<u32>,
    shadings: Vec<Dict>,
    outline: Vec<(String, usize, usize, f64)>,
    dests: Vec<(String, usize, f64)>,
    // What a part leaves unsaid.
    font: String,
    size: f64,
    color: Ink,
    leading: f64,
    // The page's shape.
    w: f64,
    h: f64,
    margin: [f64; 4],
    trim: Option<[f64; 4]>,
    bleed: Option<[f64; 4]>,
    // Where the flow is.
    y: f64,
    page: usize,
    /// While headers and footers are set: this page's number and how many there are.
    numbers: Option<(usize, usize)>,
    outline_on: bool,
    /// Put before the names of resources (a stamp's must not be the page's own).
    prefix: String,
}

/// What a JSON value says as a length list `[a, b, …]`.
fn nums(j: &J) -> Vec<f64> {
    j.arr().iter().filter_map(|v| v.num()).collect()
}

impl<'a> Maker<'a> {
    pub fn new(options: &J, blobs: &'a [&'a [u8]]) -> Result<Maker<'a>> {
        let mut m = Maker {
            blobs,
            fonts: Fonts::new(),
            pages: Vec::new(),
            images: Vec::new(),
            alphas: Vec::new(),
            shadings: Vec::new(),
            outline: Vec::new(),
            dests: Vec::new(),
            font: String::from("Helvetica"),
            size: 11.0,
            color: Ink::BLACK,
            leading: 1.3,
            w: 595.276,
            h: 841.89,
            margin: [56.0; 4],
            trim: None,
            bleed: None,
            y: 0.0,
            page: 0,
            numbers: None,
            outline_on: options.b("outline", true),
            prefix: String::new(),
        };
        for (name, v) in options.get("fonts").fields() {
            let data =
                m.blob(v).ok_or_else(|| Error(alloc::format!("the font `{name}` is not a font file's bytes")))?;
            m.fonts.add(name, data).map_err(|e| Error(alloc::format!("the font `{name}` {e}")))?;
        }
        if let Some(f) = options.get("font").str() {
            if m.fonts.pick(f, false, false).is_none() {
                return err(m.no_font(f));
            }
            m.font = String::from(f);
        }
        m.size = options.n("fontSize", 11.0).clamp(1.0, 500.0);
        if let Some(c) = options.get("color").str() {
            m.color = m.ink(c)?.unwrap_or(Ink::BLACK);
        }
        m.leading = options.n("lineHeight", 1.3).clamp(0.5, 5.0);
        m.set_page(options)?;
        Ok(m)
    }

    fn no_font(&self, f: &str) -> String {
        let mut own: Vec<&str> = self.fonts.named.iter().map(|n| n.0.as_str()).collect();
        own.extend(["Helvetica", "Times", "Courier", "Symbol", "ZapfDingbats"]);
        alloc::format!(
            "there is no font `{f}`: the fonts are {} (give a font file in `fonts` to use another)",
            own.join(", ")
        )
    }

    fn blob(&self, v: &J) -> Option<&'a [u8]> {
        match v {
            J::Blob(i) => self.blobs.get(*i).copied(),
            J::Obj(_) => match v.get("data") {
                J::Blob(i) => self.blobs.get(*i).copied(),
                _ => None,
            },
            _ => None,
        }
    }

    fn ink(&self, s: &str) -> Result<Option<Ink>> {
        color(s).ok_or_else(|| {
            Error(alloc::format!("`{s}` is not a colour: write #rgb, #rrggbb, a name such as black, or none"))
        })
    }

    /// The page's size and margins, from options (or a page break's).
    fn set_page(&mut self, o: &J) -> Result<()> {
        match o.get("size") {
            J::Str(s) => match paper(s) {
                Some((w, h)) => {
                    self.w = w;
                    self.h = h;
                }
                None => {
                    return err(alloc::format!(
                        "`{s}` is not a page size: write A4, A5, A3, letter, legal, or [width, height] in points"
                    ))
                }
            },
            J::Arr(_) => {
                let v = nums(o.get("size"));
                if v.len() != 2 || v[0] < 1.0 || v[1] < 1.0 || v[0] > 14400.0 || v[1] > 14400.0 {
                    return err(String::from("a page size is [width, height] in points, each 1 to 14400"));
                }
                self.w = v[0];
                self.h = v[1];
            }
            _ => {}
        }
        if let Some(l) = o.get("landscape").bool() {
            let (a, b) = (self.w.min(self.h), self.w.max(self.h));
            (self.w, self.h) = if l { (b, a) } else { (a, b) };
        }
        match o.get("margin") {
            J::Num(n) => self.margin = [*n; 4],
            J::Arr(_) => {
                let v = nums(o.get("margin"));
                self.margin = match v.len() {
                    1 => [v[0]; 4],
                    2 => [v[0], v[1], v[0], v[1]],
                    4 => [v[0], v[1], v[2], v[3]],
                    _ => {
                        return err(String::from(
                            "`margin` is a number, or [top and bottom, sides], or [top, right, bottom, left]",
                        ))
                    }
                };
            }
            _ => {}
        }
        for (k, slot) in [("trim", &mut self.trim), ("bleed", &mut self.bleed)] {
            match o.get(k) {
                J::Null => {}
                v => {
                    let b = nums(v);
                    if b.len() != 4 || b[2] <= 0.0 || b[3] <= 0.0 {
                        return err(alloc::format!(
                            "`{k}` is [x, y, width, height] in points, from the page's top left"
                        ));
                    }
                    *slot = Some([b[0], b[1], b[2], b[3]]);
                }
            }
        }
        if self.margin[1] + self.margin[3] >= self.w - 10.0 || self.margin[0] + self.margin[2] >= self.h - 10.0 {
            return err(String::from("the margins leave no room on the page"));
        }
        Ok(())
    }

    fn new_page(&mut self) {
        self.pages.push(PageOut {
            w: self.w,
            h: self.h,
            trim: self.trim,
            bleed: self.bleed,
            content: W::default(),
            annots: Vec::new(),
        });
        self.page = self.pages.len() - 1;
        self.y = self.margin[0];
    }

    fn frame(&self) -> Frame {
        Frame { x0: self.margin[3], x1: self.w - self.margin[1], bottom: self.h - self.margin[2], breaks: true }
    }

    fn out(&mut self) -> &mut W {
        &mut self.pages[self.page].content
    }

    fn ph(&self) -> f64 {
        self.pages[self.page].h
    }

    /// Lays every part out; the file's bytes.
    pub fn make(mut self, parts: &[J], options: &J, now: f64) -> Result<Vec<u8>> {
        self.new_page();
        let f = self.frame();
        for p in parts {
            self.part(p, f)?;
        }
        let header = options.get("header").arr();
        let footer = options.get("footer").arr();
        let n = self.pages.len();
        if !header.is_empty() || !footer.is_empty() {
            for i in 0..n {
                self.page = i;
                self.numbers = Some((i + 1, n));
                let (w, h) = (self.pages[i].w, self.pages[i].h);
                let f = Frame { x0: self.margin[3], x1: w - self.margin[1], bottom: h, breaks: false };
                // The header goes before the page's own content, so it is read first.
                let body = core::mem::take(&mut self.pages[i].content);
                if !header.is_empty() {
                    let tall = self.measure(header, f)?;
                    self.y = ((self.margin[0] - tall) / 2.0).max(4.0);
                    for p in header {
                        self.part(p, f)?;
                    }
                }
                let head = core::mem::replace(&mut self.pages[i].content, body);
                let mut all = head;
                all.b(&self.pages[i].content.0);
                self.pages[i].content = all;
                if !footer.is_empty() {
                    let tall = self.measure(footer, f)?;
                    self.y = h - self.margin[2] + ((self.margin[2] - tall) / 2.0).max(0.0);
                    for p in footer {
                        self.part(p, f)?;
                    }
                }
            }
            self.numbers = None;
        }
        self.assemble(options, now)
    }

    /// How tall some parts are when laid out in a frame (nothing is kept).
    fn measure(&mut self, parts: &[J], f: Frame) -> Result<f64> {
        let (at, annots, y) = (self.pages[self.page].content.0.len(), self.pages[self.page].annots.len(), self.y);
        let (outline, dests) = (self.outline.len(), self.dests.len());
        self.y = 0.0;
        for p in parts {
            self.part(p, f)?;
        }
        let tall = self.y;
        self.pages[self.page].content.0.truncate(at);
        self.pages[self.page].annots.truncate(annots);
        self.outline.truncate(outline);
        self.dests.truncate(dests);
        self.y = y;
        Ok(tall)
    }

    /// Room for `need` more points down the page, or a new page.
    fn room(&mut self, need: f64, f: Frame) {
        if f.breaks && self.y + need > f.bottom && self.y > self.margin[0] + 0.01 {
            self.new_page();
        }
    }

    fn part(&mut self, p: &J, f: Frame) -> Result<()> {
        let kind = p.s("pdf", "");
        let placed = p.has("at");
        let alpha = p.get("opacity").num();
        let turn = p.get("rotate").num();
        // A placed part may be turned (about where it is placed) and made see-through.
        let wrapped = (alpha.is_some_and(|a| a < 1.0) || (placed && turn.is_some_and(|t| t != 0.0))) && kind != "group";
        if wrapped {
            self.out().s("q\n");
            if let Some(a) = alpha {
                self.alpha(a);
            }
            if let (true, Some(t)) = (placed, turn) {
                let at = nums(p.get("at"));
                let (x, y) = (at.first().copied().unwrap_or(0.0), at.get(1).copied().unwrap_or(0.0));
                let r = t.to_radians();
                let m = mul(
                    &mul(&[1.0, 0.0, 0.0, 1.0, x, y], &[cos(r), sin(r), -sin(r), cos(r), 0.0, 0.0]),
                    &[1.0, 0.0, 0.0, 1.0, -x, -y],
                );
                self.cm(&m);
            }
        }
        let y0 = self.y;
        let done = match kind {
            "text" | "heading" | "list" => self.text_part(p, f, kind),
            "table" => self.table(p, f),
            "image" => self.picture(p, f),
            "space" => {
                self.y += p.n("height", self.size);
                if f.breaks && self.y > f.bottom {
                    self.new_page();
                }
                Ok(())
            }
            "rule" => self.rule(p, f),
            "page" => {
                self.set_page(p)?;
                self.new_page();
                Ok(())
            }
            "rect" | "line" | "circle" | "path" => self.shape(p, kind),
            "group" => self.group(p),
            "link" => {
                let v = nums(&J::Arr(alloc::vec![
                    p.get("x").clone(),
                    p.get("y").clone(),
                    p.get("width").clone(),
                    p.get("height").clone()
                ]));
                if v.len() == 4 {
                    let to = p.s("url", "");
                    self.link([v[0], v[1], v[0] + v[2], v[1] + v[3]], to);
                }
                Ok(())
            }
            "bookmark" => {
                let title = p.s("title", "").to_string();
                let level = p.n("level", 1.0).clamp(1.0, 9.0) as usize;
                self.outline.push((title, level, self.page, self.y));
                Ok(())
            }
            "" => {
                err(String::from("a part is not one that pdf makes: use pdf.text, pdf.heading, pdf.table, pdf.image …"))
            }
            k => err(alloc::format!("pdf has no part `{k}`")),
        };
        done?;
        if placed && kind != "group" {
            // A placed part leaves the flow where it was.
            self.y = y0;
        }
        if wrapped {
            self.out().s("Q\n");
        }
        Ok(())
    }

    /// Writes a matrix of the page's space (y down) as PDF's `cm`.
    fn cm(&mut self, m: &Mat) {
        let h = self.ph();
        let flip: Mat = [1.0, 0.0, 0.0, -1.0, 0.0, h];
        let c = mul(&mul(&flip, m), &flip);
        let o = self.out();
        for v in c {
            o.n(v);
        }
        o.s("cm\n");
    }

    /// Makes what is drawn next this opaque (0 to 1).
    fn alpha(&mut self, a: f64) {
        let k = super::obj::round(a.clamp(0.0, 1.0) * 100.0) as u32;
        if !self.alphas.contains(&k) {
            self.alphas.push(k);
        }
        let g = alloc::format!("/{}GS{k} gs\n", self.prefix);
        self.out().s(&g);
    }

    /// A link over a rectangle of the page's space (x0, y0, x1, y1).
    fn link(&mut self, r: [f64; 4], to: &str) {
        if to.is_empty() {
            return;
        }
        let h = self.ph();
        let rect = [r[0], h - r[3], r[2], h - r[1]];
        let a = match to.strip_prefix('#') {
            Some(name) => Annot::Named(rect, String::from(name)),
            None => Annot::Uri(rect, String::from(to)),
        };
        self.pages[self.page].annots.push(a);
    }

    fn style_of(&mut self, p: &J, base: &Style) -> Result<Style> {
        let mut s = base.clone();
        let fam = p.get("font").str();
        let bold = p.get("bold").bool();
        let italic = p.get("italic").bool();
        if fam.is_some() || bold.is_some() || italic.is_some() {
            s.fam = String::from(fam.unwrap_or(&base.fam));
            s.want_bold = bold.unwrap_or(base.want_bold);
            s.want_italic = italic.unwrap_or(base.want_italic);
            self.face_of(&mut s)?;
        }
        if let Some(z) = p.get("size").num() {
            s.size = z.clamp(0.5, 1000.0);
        }
        if let Some(c) = p.get("color").str() {
            s.color = self.ink(c)?.unwrap_or(Ink::gray(1.0));
        }
        if let Some(l) = p.get("link").str() {
            s.link = Some(String::from(l));
        }
        if let Some(v) = p.get("scaleX").num() {
            s.sx = v.clamp(0.01, 100.0);
        }
        if let Some(v) = p.get("scaleY").num() {
            s.sy = v.clamp(0.01, 100.0);
        }
        if let Some(v) = p.get("skew").num() {
            s.skew = v.clamp(-80.0, 80.0);
        }
        if let Some(u) = p.get("underline").bool() {
            s.underline = u;
        }
        Ok(s)
    }

    fn base_style(&mut self) -> Style {
        let mut s = Style {
            fam: self.font.clone(),
            want_bold: false,
            want_italic: false,
            face: 0,
            bold: false,
            italic: false,
            size: self.size,
            color: self.color,
            link: None,
            underline: false,
            sx: 1.0,
            sy: 1.0,
            skew: 0.0,
        };
        let _ = self.face_of(&mut s);
        s
    }

    /// The face for a style's family, bold and italic.
    fn face_of(&mut self, s: &mut Style) -> Result<()> {
        match self.fonts.pick(&s.fam, s.want_bold, s.want_italic) {
            Some((face, b, i)) => {
                s.face = face;
                s.bold = b;
                s.italic = i;
                Ok(())
            }
            None => err(self.no_font(&s.fam)),
        }
    }

    /// A paragraph's runs as pieces. `styles` gets each run's style.
    fn pieces(&mut self, text: &J, style: &Style, styles: &mut Vec<Style>) -> Result<Vec<Piece>> {
        let mut runs: Vec<(String, Style)> = Vec::new();
        match text {
            J::Str(s) => runs.push((self.number_words(s), style.clone())),
            J::Num(n) => runs.push((super::obj::fmt_num(*n, 4), style.clone())),
            J::Arr(xs) => {
                for x in xs {
                    match x {
                        J::Str(s) => runs.push((self.number_words(s), style.clone())),
                        J::Num(n) => runs.push((super::obj::fmt_num(*n, 4), style.clone())),
                        J::Obj(_) => {
                            let st = self.style_of(x, style)?;
                            let t = self.number_words(x.s("text", ""));
                            runs.push((t, st));
                        }
                        _ => {}
                    }
                }
            }
            J::Null => {}
            _ => return err(String::from("a text is a string, or a list of strings and {text, bold, …}")),
        }
        let mut out = Vec::new();
        for (t, st) in runs {
            let si = match styles.iter().position(|s| *s == st) {
                Some(i) => i,
                None => {
                    styles.push(st.clone());
                    styles.len() - 1
                }
            };
            let mut word = String::new();
            let flush = |word: &mut String, out: &mut Vec<Piece>, fonts: &mut Fonts, glue: bool| {
                if !word.is_empty() {
                    let width = fonts.width(st.face, word, st.size) * st.sx;
                    out.push(Piece::Word { text: core::mem::take(word), style: si, width, glue });
                }
            };
            for c in t.chars() {
                match c {
                    '\n' => {
                        flush(&mut word, &mut out, &mut self.fonts, false);
                        out.push(Piece::Break);
                    }
                    ' ' | '\t' => {
                        flush(&mut word, &mut out, &mut self.fonts, false);
                        let width = self.fonts.width(st.face, " ", st.size) * st.sx;
                        out.push(Piece::Space { style: si, width });
                    }
                    '-' | '/' | '\u{2014}' | '\u{2013}' => {
                        // A line may break after a dash, the word going on below.
                        word.push(c);
                        flush(&mut word, &mut out, &mut self.fonts, true);
                    }
                    c => word.push(c),
                }
            }
            flush(&mut word, &mut out, &mut self.fonts, false);
        }
        Ok(out)
    }

    /// `{page}` and `{pages}` in a header's or footer's text.
    fn number_words(&self, s: &str) -> String {
        match self.numbers {
            Some((n, of)) if s.contains('{') => s.replace("{pages}", &of.to_string()).replace("{page}", &n.to_string()),
            _ => String::from(s),
        }
    }

    /// Pieces broken into lines no wider than `width`.
    fn lines(&mut self, pieces: Vec<Piece>, width: f64, styles: &[Style]) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut cur: Vec<Piece> = Vec::new();
        let mut cur_w = 0.0;
        let trim = |cur: &mut Vec<Piece>, w: &mut f64| {
            while let Some(Piece::Space { width, .. }) = cur.last() {
                *w -= *width;
                cur.pop();
            }
        };
        for p in pieces {
            match p {
                Piece::Break => {
                    trim(&mut cur, &mut cur_w);
                    lines.push(Line { pieces: core::mem::take(&mut cur), width: cur_w, hard: true });
                    cur_w = 0.0;
                }
                Piece::Space { width: w, .. } => {
                    if !cur.is_empty() {
                        cur.push(p);
                        cur_w += w;
                    }
                }
                Piece::Word { ref text, style, width: w, glue } => {
                    if cur_w + w <= width + 0.01 || cur.iter().all(|p| matches!(p, Piece::Space { .. })) && w <= width {
                        cur.push(p);
                        cur_w += w;
                        continue;
                    }
                    // Glue: the word before may go down with this one when there is no space between.
                    let has_word = cur.iter().any(|p| matches!(p, Piece::Word { .. }));
                    if has_word {
                        // Carry over the glued words at the end (a word broken after a dash stays broken there).
                        trim(&mut cur, &mut cur_w);
                        lines.push(Line { pieces: core::mem::take(&mut cur), width: cur_w, hard: false });
                        cur_w = 0.0;
                    }
                    if w <= width {
                        cur.push(p);
                        cur_w += w;
                        continue;
                    }
                    // A word wider than the line is broken where it must be.
                    let st = &styles[style];
                    let chars: Vec<char> = text.chars().collect();
                    let mut start = 0;
                    while start < chars.len() {
                        let mut end = start + 1;
                        while end < chars.len() {
                            let piece: String = chars[start..=end].iter().collect();
                            if self.fonts.width(st.face, &piece, st.size) * st.sx > width {
                                break;
                            }
                            end += 1;
                        }
                        let piece: String = chars[start..end].iter().collect();
                        let pw = self.fonts.width(st.face, &piece, st.size) * st.sx;
                        let last = end >= chars.len();
                        if last {
                            cur.push(Piece::Word { text: piece, style, width: pw, glue });
                            cur_w += pw;
                        } else {
                            lines.push(Line {
                                pieces: alloc::vec![Piece::Word { text: piece, style, width: pw, glue: true }],
                                width: pw,
                                hard: false,
                            });
                        }
                        start = end;
                    }
                }
            }
        }
        trim(&mut cur, &mut cur_w);
        if !cur.is_empty() || lines.is_empty() {
            lines.push(Line { pieces: cur, width: cur_w, hard: true });
        } else if let Some(l) = lines.last_mut() {
            l.hard = true;
        }
        lines
    }

    /// The height of a line, and where its baseline is below its top.
    fn line_metrics(&self, line: &Line, styles: &[Style], fallback: &Style, leading: f64) -> (f64, f64) {
        let mut big = fallback;
        for p in &line.pieces {
            if let Piece::Word { style, .. } | Piece::Space { style, .. } = p {
                if styles[*style].size > big.size {
                    big = &styles[*style];
                }
            }
        }
        let (asc, desc) = self.fonts.line(big.face);
        let tall = big.size * leading;
        let base = (tall - (asc - desc) * big.size) / 2.0 + asc * big.size;
        (tall, base)
    }

    /// Writes one line: its top at `top`, from `x`, `extra` added at each space.
    fn draw_line(&mut self, line: &Line, styles: &[Style], x: f64, baseline: f64, extra: f64) {
        let h = self.ph();
        let mut pen = x;
        let mut i = 0;
        let ps = &line.pieces;
        while i < ps.len() {
            let si = match &ps[i] {
                Piece::Word { style, .. } | Piece::Space { style, .. } => *style,
                Piece::Break => {
                    i += 1;
                    continue;
                }
            };
            // A run of pieces in one style.
            let mut text = String::new();
            let start = pen;
            let mut j = i;
            while j < ps.len() {
                match &ps[j] {
                    Piece::Word { text: t, style, width, .. } if *style == si => {
                        text.push_str(t);
                        pen += width;
                    }
                    Piece::Space { style, width } if *style == si => {
                        text.push(' ');
                        pen += width + extra;
                    }
                    _ => break,
                }
                j += 1;
            }
            i = j;
            let st = styles[si].clone();
            if text.trim().is_empty() {
                continue;
            }
            let (glyphs, _) = self.fonts.shape(st.face, &text, true);
            let tag = self.font_tag(st.face);
            let size = st.size;
            // The slant asked for, and a made italic's; the text matrix carries the scaling.
            let skew = tan(st.skew.to_radians()) + if st.italic { 0.21 } else { 0.0 };
            let c = st.color;
            let mut w = W::default();
            // (A made bold strokes its glyphs: that, and the line's width, end with its run.)
            if st.bold {
                w.s("q\n");
            }
            w.s("BT\n/").s(&tag).s(" ").n(size).s("Tf\n");
            w.color(c.parts(), false).s("\n");
            if st.bold {
                w.color(c.parts(), true).s("\n2 Tr ").n(size / 30.0).s("w\n");
            }
            w.n(st.sx).s("0 ").n(skew * st.sy).n(st.sy).n(start).n(h - baseline).s("Tm\n[");
            self.fonts.show(st.face, &glyphs, extra / st.sx, size, &mut w);
            w.s("] TJ\nET\n");
            if st.bold {
                w.s("Q\n");
            }
            if st.underline {
                let t = (size / 18.0).max(0.4);
                w.color(c.parts(), true)
                    .s(" ")
                    .n(t)
                    .s("w ")
                    .n(start)
                    .n(h - baseline - size * 0.12)
                    .s("m ")
                    .n(pen - if extra > 0.0 { extra } else { 0.0 })
                    .n(h - baseline - size * 0.12)
                    .s("l S\n");
            }
            self.out().b(&w.0);
            if let Some(l) = st.link.clone() {
                self.link([start, baseline - size * 0.8, pen, baseline + size * 0.25], &l);
            }
        }
    }

    fn font_tag(&mut self, face: usize) -> String {
        alloc::format!("{}F{face}", self.prefix)
    }

    /// A paragraph, a heading or a list.
    fn text_part(&mut self, p: &J, f: Frame, kind: &str) -> Result<()> {
        let mut base = self.base_style();
        let level = p.n("level", 1.0).clamp(1.0, 6.0) as usize;
        if kind == "heading" {
            base.size = self.size * [2.0, 1.6, 1.3, 1.15, 1.0, 0.9][level - 1];
            base.want_bold = true;
            self.face_of(&mut base)?;
        }
        let style = self.style_of(p, &base)?;
        let leading = p.n("lineHeight", if kind == "heading" { 1.15 } else { self.leading });
        let placed = nums(p.get("at"));
        let align = p.s("align", "left");
        if !matches!(align, "left" | "right" | "center" | "justify") {
            return err(alloc::format!("`{align}` is not an alignment: write left, right, center or justify"));
        }
        // Where it goes across.
        let (mut x0, mut x1) = (f.x0, f.x1);
        let mut frame = f;
        if placed.len() >= 2 {
            x0 = placed[0];
            self.y = placed[1];
            frame.breaks = false;
            frame.bottom = f64::INFINITY;
            x1 = match p.get("width").num() {
                Some(w) => x0 + w,
                None => f64::INFINITY,
            };
        } else if let Some(w) = p.get("width").num() {
            x1 = (x0 + w).min(x1);
        }
        let indent = p.n("indent", 0.0);
        x0 += indent;
        let space_before = p.n("spaceBefore", if kind == "heading" { style.size * 0.6 } else { 0.0 });
        let space_after = p.n("spaceAfter", if kind == "heading" { style.size * 0.35 } else { style.size * 0.6 });
        if placed.is_empty() && self.y > self.margin[0] + 0.01 {
            self.y += space_before;
        }
        let items: Vec<J> =
            if kind == "list" { p.get("items").arr().to_vec() } else { alloc::vec![p.get("text").clone()] };
        let ordered = p.b("ordered", false);
        let first_number = p.n("start", 1.0) as i64;
        let marker_room = if kind == "list" { style.size * 1.5 } else { 0.0 };
        for (k, item) in items.iter().enumerate() {
            let mut styles: Vec<Style> = Vec::new();
            let pieces = self.pieces(item, &style, &mut styles)?;
            let width = if x1.is_finite() { (x1 - x0 - marker_room).max(1.0) } else { f64::INFINITY };
            let lines = self.lines(pieces, width, &styles);
            // Placed by its baseline: the first line's baseline is where `at` says.
            if k == 0 && placed.len() >= 2 && p.b("baseline", false) {
                let (_, base_at) = self.line_metrics(&lines[0], &styles, &style, leading);
                self.y = placed[1] - base_at;
            }
            if kind == "heading" && placed.is_empty() && frame.breaks {
                // A heading is kept with what follows it.
                let (tall, _) = self.line_metrics(&lines[0], &styles, &style, leading);
                self.room(tall * lines.len() as f64 + self.size * self.leading * 3.0, frame);
                let id = p.s("id", "");
                if !id.is_empty() {
                    self.dests.push((String::from(id), self.page, self.y));
                }
                if self.outline_on && p.b("bookmark", true) && self.numbers.is_none() {
                    let title = plain(p.get("text"));
                    self.outline.push((title, level, self.page, self.y));
                }
            } else if !placed.is_empty() && kind == "heading" {
                let id = p.s("id", "");
                if !id.is_empty() {
                    self.dests.push((String::from(id), self.page, self.y));
                }
            }
            for (li, line) in lines.iter().enumerate() {
                let (tall, base_at) = self.line_metrics(line, &styles, &style, leading);
                self.room(tall, frame);
                let top = self.y;
                let room = if x1.is_finite() { x1 - x0 - marker_room } else { line.width };
                let mut x = x0 + marker_room;
                let mut extra = 0.0;
                match align {
                    "right" if x1.is_finite() => x += room - line.width,
                    "right" => x -= line.width,
                    "center" if x1.is_finite() => x += (room - line.width) / 2.0,
                    "center" => x -= line.width / 2.0,
                    "justify" if !line.hard => {
                        let spaces = line.pieces.iter().filter(|p| matches!(p, Piece::Space { .. })).count();
                        if spaces > 0 {
                            extra = (room - line.width) / spaces as f64;
                        }
                    }
                    _ => {}
                }
                if kind == "list" && li == 0 {
                    let mark =
                        if ordered { alloc::format!("{}.", first_number + k as i64) } else { String::from("\u{2022}") };
                    let mw = self.fonts.width(style.face, &mark, style.size);
                    let ml = Line {
                        pieces: alloc::vec![Piece::Word { text: mark, style: 0, width: mw, glue: false }],
                        width: mw,
                        hard: true,
                    };
                    let ms = alloc::vec![Style { link: None, underline: false, ..style.clone() }];
                    let mx = if ordered { x0 + marker_room - mw - style.size * 0.4 } else { x0 + style.size * 0.3 };
                    self.draw_line(&ml, &ms, mx, top + base_at, 0.0);
                }
                self.draw_line(line, &styles, x, top + base_at, extra);
                self.y = top + tall;
            }
            if kind == "list" && k + 1 < items.len() {
                self.y += style.size * 0.25;
            }
        }
        if placed.is_empty() {
            self.y += space_after;
        }
        Ok(())
    }

    /// A horizontal line across the frame.
    fn rule(&mut self, p: &J, f: Frame) -> Result<()> {
        let width = p.n("lineWidth", 0.5);
        let c = self.ink(p.s("color", "#999999"))?.unwrap_or(Ink::gray(0.6));
        let space = p.n("space", 6.0);
        let placed = nums(p.get("at"));
        let (x0, x1, y) = if placed.len() >= 2 {
            (placed[0], placed[0] + p.n("length", f.x1 - f.x0), placed[1])
        } else {
            self.room(space * 2.0 + width, f);
            self.y += space;
            (f.x0, f.x1, self.y + width / 2.0)
        };
        let h = self.ph();
        let mut w = W::default();
        w.s("q ").color(c.parts(), true).s(" ").n(width).s("w ").n(x0).n(h - y).s("m ").n(x1).n(h - y).s("l S Q\n");
        self.out().b(&w.0);
        if placed.is_empty() {
            self.y += width + space;
        }
        Ok(())
    }

    /// A picture: its resource name and its size in pixels.
    fn image_res(&mut self, src: &J) -> Result<(usize, u32, u32)> {
        let key = match src {
            J::Blob(i) => *i,
            J::Obj(_) => match src.get("data") {
                J::Blob(i) => *i + 1_000_000,
                _ => {
                    return err(String::from(
                        "a picture is a file's bytes (JPEG or PNG), or an image {width, height, data}",
                    ))
                }
            },
            _ => {
                return err(String::from(
                    "a picture is a file's bytes (JPEG or PNG), or an image {width, height, data}",
                ))
            }
        };
        if let Some(i) = self.images.iter().position(|e| e.0 == key) {
            return Ok((i, self.images[i].1.width, self.images[i].1.height));
        }
        let x = match src {
            J::Blob(i) => {
                let d = self.blobs.get(*i).copied().unwrap_or(&[]);
                image::from_jpeg(d).or_else(|| image::from_png(d))
            }
            _ => {
                let d = self.blob(src).unwrap_or(&[]);
                let (w, h) = (src.n("width", 0.0) as u32, src.n("height", 0.0) as u32);
                image::from_pixels(w, h, d, src.n("depth", 8.0) == 16.0)
            }
        };
        let Some(x) = x else {
            return err(String::from(
                "a picture could not be read: give a JPEG, a PNG, or an image that img.decode made",
            ));
        };
        let (w, h) = (x.width, x.height);
        self.images.push((key, x));
        Ok((self.images.len() - 1, w, h))
    }

    fn picture(&mut self, p: &J, f: Frame) -> Result<()> {
        let (i, pw, ph) = self.image_res(p.get("src"))?;
        let aspect = ph as f64 / pw.max(1) as f64;
        let placed = nums(p.get("at"));
        let room_w = if placed.is_empty() { f.x1 - f.x0 } else { f64::INFINITY };
        let (mut w, mut h) = match (p.get("width").num(), p.get("height").num()) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, w * aspect),
            (None, Some(h)) => (h / aspect, h),
            // (A pixel is a CSS pixel: three quarters of a point.)
            (None, None) => (pw as f64 * 0.75, ph as f64 * 0.75),
        };
        if w > room_w {
            h *= room_w / w;
            w = room_w;
        }
        let tallest = f.bottom - self.margin[0];
        if placed.is_empty() && f.breaks && h > tallest {
            w *= tallest / h;
            h = tallest;
        }
        let (x, y) = if placed.len() >= 2 {
            (placed[0], placed[1])
        } else {
            self.room(h, f);
            let x = match p.s("align", "left") {
                "center" => f.x0 + (f.x1 - f.x0 - w) / 2.0,
                "right" => f.x1 - w,
                _ => f.x0,
            };
            (x, self.y)
        };
        let hh = self.ph();
        let mut o = W::default();
        o.s("q ").n(w).s("0 0 ").n(h).n(x).n(hh - y - h).s("cm /").s(&self.prefix).s("Im").i(i as i64).s("Do Q\n");
        self.out().b(&o.0);
        if let Some(l) = p.get("link").str() {
            let l = String::from(l);
            self.link([x, y, x + w, y + h], &l);
        }
        if placed.is_empty() {
            self.y = y + h + p.n("spaceAfter", self.size * 0.6);
        }
        Ok(())
    }

    /// A path in the page's space as PDF's operators.
    fn path_ops(&self, segs: &[Seg], w: &mut W) {
        let h = self.ph();
        for s in segs {
            match *s {
                Seg::M(x, y) => w.n(x).n(h - y).s("m\n"),
                Seg::L(x, y) => w.n(x).n(h - y).s("l\n"),
                Seg::C(a, b, c, d, x, y) => w.n(a).n(h - b).n(c).n(h - d).n(x).n(h - y).s("c\n"),
                Seg::Z => w.s("h\n"),
            };
        }
    }

    fn shape_segs(&self, p: &J, kind: &str) -> Result<Vec<Seg>> {
        let k = 0.5522847498;
        Ok(match kind {
            "rect" => {
                let (x, y, w, h) = (p.n("x", 0.0), p.n("y", 0.0), p.n("width", 0.0), p.n("height", 0.0));
                let r = p.n("radius", 0.0).min(w.abs() / 2.0).min(h.abs() / 2.0).max(0.0);
                if r == 0.0 {
                    alloc::vec![Seg::M(x, y), Seg::L(x + w, y), Seg::L(x + w, y + h), Seg::L(x, y + h), Seg::Z]
                } else {
                    let c = r * (1.0 - k);
                    alloc::vec![
                        Seg::M(x + r, y),
                        Seg::L(x + w - r, y),
                        Seg::C(x + w - c, y, x + w, y + c, x + w, y + r),
                        Seg::L(x + w, y + h - r),
                        Seg::C(x + w, y + h - c, x + w - c, y + h, x + w - r, y + h),
                        Seg::L(x + r, y + h),
                        Seg::C(x + c, y + h, x, y + h - c, x, y + h - r),
                        Seg::L(x, y + r),
                        Seg::C(x, y + c, x + c, y, x + r, y),
                        Seg::Z,
                    ]
                }
            }
            "line" => alloc::vec![Seg::M(p.n("x1", 0.0), p.n("y1", 0.0)), Seg::L(p.n("x2", 0.0), p.n("y2", 0.0))],
            "circle" => {
                let (cx, cy, rx) = (p.n("x", 0.0), p.n("y", 0.0), p.n("r", 0.0));
                let ry = p.n("ry", rx);
                let (a, b) = (rx * k, ry * k);
                alloc::vec![
                    Seg::M(cx + rx, cy),
                    Seg::C(cx + rx, cy + b, cx + a, cy + ry, cx, cy + ry),
                    Seg::C(cx - a, cy + ry, cx - rx, cy + b, cx - rx, cy),
                    Seg::C(cx - rx, cy - b, cx - a, cy - ry, cx, cy - ry),
                    Seg::C(cx + a, cy - ry, cx + rx, cy - b, cx + rx, cy),
                    Seg::Z,
                ]
            }
            _ => {
                let d = p.s("d", "");
                svg_path(d).ok_or_else(|| {
                    Error(alloc::format!("`{}` is not a path: write it as SVG does (M 10 10 L 90 10 Z)", short(d)))
                })?
            }
        })
    }

    /// A rectangle, a line, a circle or a path, filled and stroked as it says.
    fn shape(&mut self, p: &J, kind: &str) -> Result<()> {
        let segs = self.shape_segs(p, kind)?;
        let stroke = match p.get("stroke").str() {
            Some(s) => self.ink(s)?,
            None if kind == "line" => Some(Ink::BLACK),
            None => None,
        };
        let fill = match p.get("fill").str() {
            Some(s) => self.ink(s)?,
            None if stroke.is_none() && kind != "line" && !p.has("gradient") => Some(Ink::BLACK),
            None => None,
        };
        let mut w = W::default();
        w.s("q\n");
        let stroke = if p.has("lineWidth") && stroke.is_none() { Some(Ink::BLACK) } else { stroke };
        if let Some(c) = stroke {
            w.color(c.parts(), true).s(" ").n(p.n("lineWidth", 1.0)).s("w\n");
            let dash = nums(p.get("dash"));
            if !dash.is_empty() {
                w.s("[");
                for d in &dash {
                    w.n(*d);
                }
                w.s("] 0 d\n");
            }
            match p.s("cap", "butt") {
                "round" => w.s("1 J\n"),
                "square" => w.s("2 J\n"),
                _ => &mut w,
            };
            match p.s("join", "miter") {
                "round" => w.s("1 j\n"),
                "bevel" => w.s("2 j\n"),
                _ => &mut w,
            };
        }
        if let Some(c) = fill {
            w.color(c.parts(), false).s("\n");
        }
        let even_odd = p.s("rule", "nonzero") == "evenodd";
        if p.has("gradient") {
            let sh = self.gradient(p.get("gradient"), &segs)?;
            self.path_ops(&segs, &mut w);
            w.s(if even_odd { "W* n\n" } else { "W n\n" });
            w.s(&alloc::format!("/{}Sh{sh} sh\n", self.prefix));
            if stroke.is_some() {
                w.s("Q q\n");
                if let Some(c) = stroke {
                    w.color(c.parts(), true).s(" ").n(p.n("lineWidth", 1.0)).s("w\n");
                }
                self.path_ops(&segs, &mut w);
                w.s("S\n");
            }
        } else {
            self.path_ops(&segs, &mut w);
            w.s(match (fill.is_some(), stroke.is_some(), even_odd) {
                (true, true, false) => "B\n",
                (true, true, true) => "B*\n",
                (true, false, false) => "f\n",
                (true, false, true) => "f*\n",
                (false, true, _) => "S\n",
                _ => "n\n",
            });
        }
        w.s("Q\n");
        self.out().b(&w.0);
        if let Some(l) = p.get("link").str() {
            let l = String::from(l);
            let b = bounds(&segs);
            self.link(b, &l);
        }
        Ok(())
    }

    /// A gradient over a shape's bounds (a shading, 8.7.4.5): `{colors,
    /// angle, radial}`. Its resource's number.
    fn gradient(&mut self, g: &J, segs: &[Seg]) -> Result<usize> {
        let mut colors = Vec::new();
        for c in g.get("colors").arr() {
            colors.push(self.ink(c.str().unwrap_or("?"))?.unwrap_or(Ink::gray(1.0)).as_rgb());
        }
        if colors.len() < 2 {
            return err(String::from("a gradient has two colours or more: {colors: [\"#fff\", \"#000\"], angle: 90}"));
        }
        // Where each colour is, from 0 to 1 (evenly, unless `stops` says).
        let stops = nums(g.get("stops"));
        if !stops.is_empty() && (stops.len() != colors.len() || stops.windows(2).any(|w| w[1] < w[0])) {
            return err(String::from("a gradient's `stops` are one for each colour, from 0 to 1, in order"));
        }
        let b = bounds(segs);
        let h = self.ph();
        // In PDF's space.
        let (x0, y0, x1, y1) = (b[0], h - b[3], b[2], h - b[1]);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let radial = g.b("radial", false);
        let coords: Vec<f64> = if radial {
            let r = ((x1 - x0).max(y1 - y0)) / 2.0;
            alloc::vec![cx, cy, 0.0, cx, cy, r]
        } else {
            // 0: left to right; 90: top to bottom.
            let a = g.n("angle", 0.0).to_radians();
            let (dx, dy) = (cos(a), -sin(a));
            let half = ((x1 - x0) * dx.abs() + (y1 - y0) * dy.abs()) / 2.0;
            alloc::vec![cx - dx * half, cy - dy * half, cx + dx * half, cy + dy * half]
        };
        let f2 = |a: [f64; 3], b: [f64; 3]| {
            Obj::Dict(
                Dict::default()
                    .with(b"FunctionType", Obj::Int(2))
                    .with(b"Domain", Obj::Arr(alloc::vec![Obj::Int(0), Obj::Int(1)]))
                    .with(b"C0", Obj::Arr(a.iter().map(|v| Obj::num(*v)).collect()))
                    .with(b"C1", Obj::Arr(b.iter().map(|v| Obj::num(*v)).collect()))
                    .with(b"N", Obj::Int(1)),
            )
        };
        let function = if colors.len() == 2 {
            f2(colors[0], colors[1])
        } else {
            let n = colors.len() - 1;
            Obj::Dict(
                Dict::default()
                    .with(b"FunctionType", Obj::Int(3))
                    .with(b"Domain", Obj::Arr(alloc::vec![Obj::Int(0), Obj::Int(1)]))
                    .with(b"Functions", Obj::Arr((0..n).map(|i| f2(colors[i], colors[i + 1])).collect()))
                    .with(
                        b"Bounds",
                        Obj::Arr(
                            (1..n).map(|i| Obj::num(stops.get(i).copied().unwrap_or(i as f64 / n as f64))).collect(),
                        ),
                    )
                    .with(b"Encode", Obj::Arr((0..n).flat_map(|_| [Obj::Int(0), Obj::Int(1)]).collect())),
            )
        };
        let d = Dict::default()
            .with(b"ShadingType", Obj::Int(if radial { 3 } else { 2 }))
            .with(b"ColorSpace", Obj::name("DeviceRGB"))
            .with(b"Coords", Obj::Arr(coords.iter().map(|v| Obj::num(*v)).collect()))
            .with(b"Function", function)
            .with(b"Extend", Obj::Arr(alloc::vec![Obj::Bool(true), Obj::Bool(true)]));
        self.shadings.push(d);
        Ok(self.shadings.len() - 1)
    }

    /// Parts drawn moved, turned, scaled, clipped or see-through, together.
    fn group(&mut self, p: &J) -> Result<()> {
        self.out().s("q\n");
        let t = nums(p.get("translate"));
        let mut m: Mat = [1.0, 0.0, 0.0, 1.0, t.first().copied().unwrap_or(0.0), t.get(1).copied().unwrap_or(0.0)];
        if let Some(r) = p.get("rotate").num() {
            let r = r.to_radians();
            m = mul(&m, &[cos(r), sin(r), -sin(r), cos(r), 0.0, 0.0]);
        }
        let s = match p.get("scale") {
            J::Num(n) => [*n, *n],
            v => {
                let v = nums(v);
                [v.first().copied().unwrap_or(1.0), v.get(1).copied().unwrap_or(v.first().copied().unwrap_or(1.0))]
            }
        };
        m = mul(&m, &[s[0], 0.0, 0.0, s[1], 0.0, 0.0]);
        if m != [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] {
            self.cm(&m);
        }
        if let Some(a) = p.get("opacity").num().filter(|a| *a < 1.0) {
            self.alpha(a);
        }
        let clip = match p.get("clip") {
            J::Str(d) => {
                Some(svg_path(d).ok_or_else(|| Error(alloc::format!("`{}` is not a path to clip to", short(d))))?)
            }
            J::Arr(_) => {
                let v = nums(p.get("clip"));
                if v.len() != 4 {
                    return err(String::from("a clip is [x, y, width, height], or a path"));
                }
                Some(alloc::vec![
                    Seg::M(v[0], v[1]),
                    Seg::L(v[0] + v[2], v[1]),
                    Seg::L(v[0] + v[2], v[1] + v[3]),
                    Seg::L(v[0], v[1] + v[3]),
                    Seg::Z
                ])
            }
            _ => None,
        };
        if let Some(c) = clip {
            let mut w = W::default();
            self.path_ops(&c, &mut w);
            w.s("W n\n");
            self.out().b(&w.0);
        }
        let f = Frame { x0: 0.0, x1: f64::INFINITY, bottom: f64::INFINITY, breaks: false };
        let y = self.y;
        for part in p.get("parts").arr() {
            self.y = 0.0;
            if !part.has("at") && matches!(part.s("pdf", ""), "text" | "heading" | "list" | "table" | "image") {
                let mut moved = part.clone();
                if let J::Obj(fs) = &mut moved {
                    fs.push((String::from("at"), J::Arr(alloc::vec![J::Num(0.0), J::Num(0.0)])));
                }
                self.part(&moved, f)?;
            } else {
                self.part(part, f)?;
            }
        }
        self.y = y;
        self.out().s("Q\n");
        Ok(())
    }

    /// A table: rows of cells (texts, numbers, or {text, bold, color, fill,
    /// align}), the first `head` rows a header repeated on each page.
    fn table(&mut self, p: &J, f: Frame) -> Result<()> {
        let rows = p.get("rows").arr();
        if rows.is_empty() {
            return Ok(());
        }
        let cols = rows.iter().map(|r| r.arr().len()).max().unwrap_or(0);
        if cols == 0 {
            return Ok(());
        }
        let head = p.n("head", 1.0).max(0.0) as usize;
        let pad = p.n("padding", 4.0);
        let base = self.base_style();
        let mut style = self.style_of(p, &base)?;
        if p.get("size").num().is_none() {
            style.size = self.size * 0.95;
        }
        let mut head_style = style.clone();
        head_style.want_bold = true;
        self.face_of(&mut head_style)?;
        if let Some(c) = p.get("headColor").str() {
            head_style.color = self.ink(c)?.unwrap_or(Ink::BLACK);
        }
        let leading = p.n("lineHeight", 1.25);
        let placed = nums(p.get("at"));
        let mut frame = f;
        let x0 = if placed.len() >= 2 {
            self.y = placed[1];
            frame.breaks = false;
            frame.bottom = f64::INFINITY;
            placed[0]
        } else {
            f.x0
        };
        let avail = if placed.len() >= 2 {
            p.n("width", self.w - x0 - self.margin[1])
        } else {
            p.get("width").num().unwrap_or(f.x1 - f.x0).min(f.x1 - f.x0)
        };
        let aligns: Vec<&str> = p.get("align").arr().iter().map(|a| a.str().unwrap_or("left")).collect();
        let cell_text = |c: &J| -> J {
            match c {
                J::Obj(_) => c.get("text").clone(),
                c => c.clone(),
            }
        };
        // Widths: as given (shares of the table), or by what the cells hold.
        let given = nums(p.get("widths"));
        let widths: Vec<f64> = if given.len() == cols {
            let sum: f64 = given.iter().sum();
            given.iter().map(|g| g / sum.max(1e-9) * avail).collect()
        } else {
            let mut natural = alloc::vec![0.0f64; cols];
            for (ri, r) in rows.iter().enumerate() {
                let st = if ri < head { &head_style } else { &style };
                for (ci, c) in r.arr().iter().enumerate() {
                    let t = plain(&cell_text(c));
                    let w = t.split('\n').map(|l| self.fonts.width(st.face, l, st.size)).fold(0.0, f64::max);
                    natural[ci] = natural[ci].max(w + pad * 2.0);
                }
            }
            let total: f64 = natural.iter().sum();
            if total <= avail {
                natural.iter().map(|n| n / total.max(1e-9) * avail).collect()
            } else {
                // Each column its natural width up to an even share; what is left goes to those that want more.
                let even = avail / cols as f64;
                let mut w: Vec<f64> = natural.iter().map(|n| n.min(even)).collect();
                let left = avail - w.iter().sum::<f64>();
                let want: f64 = natural.iter().zip(&w).map(|(n, g)| n - g).sum();
                for (i, n) in natural.iter().enumerate() {
                    w[i] += if want > 0.0 { (n - w[i]) / want * left } else { 0.0 };
                }
                w
            }
        };
        let border = p.n("border", 0.5);
        let border_color = self.ink(p.s("borderColor", "#999999"))?.unwrap_or(Ink::gray(0.6));
        let lines_kind = p.s("lines", "rows");
        if !matches!(lines_kind, "rows" | "grid" | "none") {
            return err(alloc::format!("`{lines_kind}` is not a kind of table lines: write rows, grid or none"));
        }
        let head_fill = match p.get("headFill").str() {
            Some(c) => self.ink(c)?,
            None => Some(Ink::gray(0.93)),
        };
        let stripe = match p.get("stripe").str() {
            Some(c) => self.ink(c)?,
            None => None,
        };
        // Each row laid out: its cells' lines and its height.
        struct Row {
            cells: Vec<(Vec<Line>, Vec<Style>, String, Option<Ink>)>,
            height: f64,
        }
        let mut laid: Vec<Row> = Vec::new();
        for (ri, r) in rows.iter().enumerate() {
            let st = if ri < head { head_style.clone() } else { style.clone() };
            let mut cells = Vec::new();
            let mut height: f64 = 0.0;
            for ci in 0..cols {
                let c = r.arr().get(ci).cloned().unwrap_or(J::Str(String::new()));
                let cst = if matches!(c, J::Obj(_)) { self.style_of(&c, &st)? } else { st.clone() };
                let mut styles = Vec::new();
                let pieces = self.pieces(&cell_text(&c), &cst, &mut styles)?;
                let lines = self.lines(pieces, (widths[ci] - pad * 2.0).max(1.0), &styles);
                let mut tall = 0.0;
                for l in &lines {
                    tall += self.line_metrics(l, &styles, &cst, leading).0;
                }
                height = height.max(tall + pad * 2.0);
                let align = match &c {
                    J::Obj(_) if c.has("align") => c.s("align", "left").to_string(),
                    _ => aligns.get(ci).copied().unwrap_or("left").to_string(),
                };
                let fill = match c.get("fill").str() {
                    Some(fc) => self.ink(fc)?,
                    None => None,
                };
                if styles.is_empty() {
                    styles.push(cst);
                }
                cells.push((lines, styles, align, fill));
            }
            laid.push(Row { cells, height });
        }
        if placed.is_empty() && self.y > self.margin[0] + 0.01 {
            self.y += p.n("spaceBefore", 0.0);
        }
        let total_w: f64 = widths.iter().sum();
        let mut page_top = self.y;
        let mut drawn_on_page = 0usize;
        let mut ri = 0;
        while ri < laid.len() {
            let height = laid[ri].height;
            if frame.breaks && self.y + height > frame.bottom && drawn_on_page > 0 {
                self.table_lines(x0, &widths, page_top, self.y, lines_kind, border, border_color);
                self.new_page();
                page_top = self.y;
                drawn_on_page = 0;
                // The header again.
                if ri >= head {
                    for hi in 0..head.min(laid.len()) {
                        self.table_row(
                            &laid[hi].cells,
                            laid[hi].height,
                            x0,
                            &widths,
                            pad,
                            leading,
                            head_fill,
                            true,
                            lines_kind,
                            border,
                            border_color,
                        )?;
                    }
                }
            }
            let is_head = ri < head;
            let fill = if is_head {
                head_fill
            } else if stripe.is_some() && (ri - head) % 2 == 1 {
                stripe
            } else {
                None
            };
            let cells = core::mem::take(&mut laid[ri].cells);
            self.table_row(
                &cells,
                height,
                x0,
                &widths,
                pad,
                leading,
                fill,
                is_head && ri + 1 == head,
                lines_kind,
                border,
                border_color,
            )?;
            laid[ri].cells = cells;
            drawn_on_page += 1;
            ri += 1;
        }
        self.table_lines(x0, &widths, page_top, self.y, lines_kind, border, border_color);
        let _ = total_w;
        if placed.is_empty() {
            self.y += p.n("spaceAfter", self.size * 0.8);
        } else {
            self.y = placed[1];
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn table_row(
        &mut self,
        cells: &[(Vec<Line>, Vec<Style>, String, Option<Ink>)],
        height: f64,
        x0: f64,
        widths: &[f64],
        pad: f64,
        leading: f64,
        fill: Option<Ink>,
        last_head: bool,
        lines_kind: &str,
        border: f64,
        border_color: Ink,
    ) -> Result<()> {
        let h = self.ph();
        let top = self.y;
        let mut x = x0;
        if let Some(c) = fill {
            let total: f64 = widths.iter().sum();
            let mut o = W::default();
            o.s("q ").color(c.parts(), false).s(" ").n(x0).n(h - top - height).n(total).n(height).s("re f Q\n");
            self.out().b(&o.0);
        }
        for (ci, (lines, styles, align, own_fill)) in cells.iter().enumerate() {
            let w = widths[ci];
            if let Some(c) = own_fill {
                let mut o = W::default();
                o.s("q ").color(c.parts(), false).s(" ").n(x).n(h - top - height).n(w).n(height).s("re f Q\n");
                self.out().b(&o.0);
            }
            let mut y = top + pad;
            for l in lines {
                let (tall, base) = self.line_metrics(l, styles, &styles[0], leading);
                let lx = match align.as_str() {
                    "right" => x + w - pad - l.width,
                    "center" => x + (w - l.width) / 2.0,
                    _ => x + pad,
                };
                self.draw_line(l, styles, lx, y + base, 0.0);
                y += tall;
            }
            x += w;
        }
        self.y = top + height;
        if lines_kind != "none" && border > 0.0 {
            let c = border_color;
            let mut o = W::default();
            let wt = if last_head { border * 2.0 } else { border };
            o.s("q ")
                .color(c.parts(), true)
                .s(" ")
                .n(wt)
                .s("w ")
                .n(x0)
                .n(h - self.y)
                .s("m ")
                .n(x)
                .n(h - self.y)
                .s("l S Q\n");
            self.out().b(&o.0);
        }
        Ok(())
    }

    /// The lines of a table's stretch on one page: across its top, and for a grid, its sides and between its columns.
    #[allow(clippy::too_many_arguments)]
    fn table_lines(&mut self, x0: f64, widths: &[f64], top: f64, bottom: f64, kind: &str, border: f64, c: Ink) {
        if kind == "none" || border <= 0.0 || bottom <= top {
            return;
        }
        let h = self.ph();
        let total: f64 = widths.iter().sum();
        let mut o = W::default();
        o.s("q ").color(c.parts(), true).s(" ").n(border).s("w ");
        o.n(x0).n(h - top).s("m ").n(x0 + total).n(h - top).s("l S\n");
        if kind == "grid" {
            let mut x = x0;
            for k in 0..=widths.len() {
                o.n(x).n(h - top).s("m ").n(x).n(h - bottom).s("l S\n");
                if k < widths.len() {
                    x += widths[k];
                }
            }
        }
        o.s("Q\n");
        self.out().b(&o.0);
    }

    /// The whole file.
    fn assemble(mut self, options: &J, now: f64) -> Result<Vec<u8>> {
        let mut pdf = Pdf::new();
        let catalog = pdf.alloc();
        let tree = pdf.alloc();
        let resources = pdf.alloc();
        let page_nums: Vec<u32> = (0..self.pages.len()).map(|_| pdf.alloc()).collect();
        // Fonts.
        let mut font_res = Dict::default();
        let fonts = self.fonts.objects(&mut || pdf.alloc());
        for (face, n, objs) in fonts {
            font_res.set(alloc::format!("F{face}").as_bytes(), Obj::Ref(n, 0));
            for (num, o, data) in objs {
                match (o, data) {
                    (Obj::Dict(d), Some(data)) => pdf.stream(num, d, &data, true),
                    (o, _) => pdf.put(num, &o),
                }
            }
        }
        // Pictures.
        let mut xobj = Dict::default();
        let images = core::mem::take(&mut self.images);
        for (i, (_, x)) in images.into_iter().enumerate() {
            let n = pdf.alloc();
            let mut dict = x.dict;
            if let Some((md, data)) = x.mask {
                let m = pdf.alloc();
                pdf.stream(m, md, &data, false);
                dict.set(b"SMask", Obj::Ref(m, 0));
            }
            pdf.stream(n, dict, &x.data, false);
            xobj.set(alloc::format!("Im{i}").as_bytes(), Obj::Ref(n, 0));
        }
        let mut gs = Dict::default();
        for a in &self.alphas {
            let v = Obj::num(*a as f64 / 100.0);
            gs.set(
                alloc::format!("GS{a}").as_bytes(),
                Obj::Dict(Dict::default().with(b"Type", Obj::name("ExtGState")).with(b"ca", v.clone()).with(b"CA", v)),
            );
        }
        let mut shades = Dict::default();
        for (i, s) in core::mem::take(&mut self.shadings).into_iter().enumerate() {
            let n = pdf.alloc();
            pdf.put(n, &Obj::Dict(s));
            shades.set(alloc::format!("Sh{i}").as_bytes(), Obj::Ref(n, 0));
        }
        let mut res = Dict::default();
        res.set(b"ProcSet", Obj::Arr(["PDF", "Text", "ImageB", "ImageC"].iter().map(|n| Obj::name(n)).collect()));
        if !font_res.0.is_empty() {
            res.set(b"Font", Obj::Dict(font_res));
        }
        if !xobj.0.is_empty() {
            res.set(b"XObject", Obj::Dict(xobj));
        }
        if !gs.0.is_empty() {
            res.set(b"ExtGState", Obj::Dict(gs));
        }
        if !shades.0.is_empty() {
            res.set(b"Shading", Obj::Dict(shades));
        }
        pdf.put(resources, &Obj::Dict(res));
        // Named destinations, for links within the document.
        let dest = |page: usize, y: f64, pages: &[PageOut]| -> Obj {
            let h = pages[page].h;
            Obj::Arr(alloc::vec![
                Obj::Ref(page_nums[page], 0),
                Obj::name("XYZ"),
                Obj::Int(0),
                Obj::num((h - y + 4.0).min(h)),
                Obj::Null
            ])
        };
        // Pages.
        let pages = core::mem::take(&mut self.pages);
        for (i, pg) in pages.iter().enumerate() {
            let content = pdf.alloc();
            pdf.stream(content, Dict::default(), &pg.content.0, true);
            let mut annots = Vec::new();
            for a in &pg.annots {
                let (r, action) = match a {
                    Annot::Uri(r, u) => {
                        (r, Dict::default().with(b"S", Obj::name("URI")).with(b"URI", Obj::str(u.as_bytes())))
                    }
                    Annot::Named(r, n) => (
                        r,
                        Dict::default().with(b"S", Obj::name("GoTo")).with(b"D", Obj::Str(super::obj::text_string(n))),
                    ),
                };
                let n = pdf.alloc();
                let d = Dict::default()
                    .with(b"Type", Obj::name("Annot"))
                    .with(b"Subtype", Obj::name("Link"))
                    .with(b"Rect", Obj::Arr(r.iter().map(|v| Obj::num(*v)).collect()))
                    .with(b"Border", Obj::Arr(alloc::vec![Obj::Int(0), Obj::Int(0), Obj::Int(0)]))
                    .with(b"A", Obj::Dict(action));
                pdf.put(n, &Obj::Dict(d));
                annots.push(Obj::Ref(n, 0));
            }
            let mut d = Dict::default()
                .with(b"Type", Obj::name("Page"))
                .with(b"Parent", Obj::Ref(tree, 0))
                .with(b"MediaBox", Obj::Arr(alloc::vec![Obj::Int(0), Obj::Int(0), Obj::num(pg.w), Obj::num(pg.h)]))
                .with(b"Resources", Obj::Ref(resources, 0))
                .with(b"Contents", Obj::Ref(content, 0));
            if !annots.is_empty() {
                d.set(b"Annots", Obj::Arr(annots));
            }
            for (key, b) in [(&b"TrimBox"[..], pg.trim), (b"BleedBox", pg.bleed)] {
                if let Some(b) = b {
                    let r = [b[0], pg.h - b[1] - b[3], b[0] + b[2], pg.h - b[1]];
                    d.set(key, Obj::Arr(r.iter().map(|v| Obj::num(*v)).collect()));
                }
            }
            pdf.put(page_nums[i], &Obj::Dict(d));
        }
        pdf.put(
            tree,
            &Obj::Dict(
                Dict::default()
                    .with(b"Type", Obj::name("Pages"))
                    .with(b"Kids", Obj::Arr(page_nums.iter().map(|n| Obj::Ref(*n, 0)).collect()))
                    .with(b"Count", Obj::Int(page_nums.len() as i64)),
            ),
        );
        let mut cat = Dict::default().with(b"Type", Obj::name("Catalog")).with(b"Pages", Obj::Ref(tree, 0));
        // The outline.
        let entries: Vec<(String, usize, Obj)> =
            self.outline.iter().map(|(t, l, p, y)| (t.clone(), *l, dest(*p, *y, &pages))).collect();
        if !entries.is_empty() {
            let root = write_outline(&mut pdf, &entries);
            cat.set(b"Outlines", Obj::Ref(root, 0));
            cat.set(b"PageMode", Obj::name("UseOutlines"));
        }
        if !self.dests.is_empty() {
            let mut ds: Vec<(String, Obj)> =
                self.dests.iter().map(|(n, p, y)| (n.clone(), dest(*p, *y, &pages))).collect();
            ds.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            ds.dedup_by(|a, b| a.0 == b.0);
            let names: Vec<Obj> =
                ds.into_iter().flat_map(|(n, d)| [Obj::Str(super::obj::text_string(&n)), d]).collect();
            let tree_n = pdf.alloc();
            pdf.put(tree_n, &Obj::Dict(Dict::default().with(b"Names", Obj::Arr(names))));
            cat.set(b"Names", Obj::Dict(Dict::default().with(b"Dests", Obj::Ref(tree_n, 0))));
        }
        if let Some(lang) = options.get("lang").str() {
            cat.set(b"Lang", Obj::Str(super::obj::text_string(lang)));
        }
        // What it says of itself.
        let mut info = Dict::default();
        for (k, key) in [
            ("title", "Title"),
            ("author", "Author"),
            ("subject", "Subject"),
            ("keywords", "Keywords"),
            ("creator", "Creator"),
        ] {
            if let Some(v) = options.get(k).str() {
                info.set(key.as_bytes(), Obj::Str(super::obj::text_string(v)));
            }
        }
        if options.has("title") {
            cat.set(b"ViewerPreferences", Obj::Dict(Dict::default().with(b"DisplayDocTitle", Obj::Bool(true))));
        }
        info.set(b"Producer", Obj::str(b"Mote"));
        if now > 0.0 {
            let d = write::date(now);
            info.set(b"CreationDate", Obj::Str(d.clone()));
            info.set(b"ModDate", Obj::Str(d));
        }
        let info_n = pdf.alloc();
        pdf.put(info_n, &Obj::Dict(info));
        pdf.put(catalog, &Obj::Dict(cat));
        let seed_len = pdf.out.0.len().min(4096);
        let id = write::file_id(&pdf.out.0[pdf.out.0.len() - seed_len..]);
        Ok(pdf.finish(
            Dict::default().with(b"Root", Obj::Ref(catalog, 0)).with(b"Info", Obj::Ref(info_n, 0)).with(b"ID", id),
        ))
    }
}

/// A part's text as plain text (its runs' words joined).
fn plain(t: &J) -> String {
    match t {
        J::Str(s) => s.clone(),
        J::Num(n) => super::obj::fmt_num(*n, 4),
        J::Arr(xs) => {
            xs.iter().map(|x| if let J::Obj(_) = x { x.s("text", "").to_string() } else { plain(x) }).collect()
        }
        J::Obj(_) => t.s("text", "").to_string(),
        _ => String::new(),
    }
}

fn short(s: &str) -> String {
    let mut out: String = s.chars().take(30).collect();
    if s.chars().count() > 30 {
        out.push('…');
    }
    out
}

/// The box around a path's points (control points too): x0, y0, x1, y1.
fn bounds(segs: &[Seg]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut add = |x: f64, y: f64| {
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x);
        b[3] = b[3].max(y);
    };
    for s in segs {
        match *s {
            Seg::M(x, y) | Seg::L(x, y) => add(x, y),
            Seg::C(a, c, d, e, x, y) => {
                add(a, c);
                add(d, e);
                add(x, y);
            }
            Seg::Z => {}
        }
    }
    if !b[0].is_finite() {
        return [0.0; 4];
    }
    b
}

/// The outline (12.3.3) from (title, level, destination) in the order they
/// come: each entry under the last one of a lower level. Its root's number.
pub fn write_outline(pdf: &mut Pdf, entries: &[(String, usize, Obj)]) -> u32 {
    let root = pdf.alloc();
    let nums: Vec<u32> = entries.iter().map(|_| pdf.alloc()).collect();
    // Each entry's parent (None: the root).
    let mut parent: Vec<Option<usize>> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        while let Some(&top) = stack.last() {
            if entries[top].1 >= e.1 {
                stack.pop();
            } else {
                break;
            }
        }
        parent.push(stack.last().copied());
        stack.push(i);
    }
    let kids_of = |p: Option<usize>| -> Vec<usize> { (0..entries.len()).filter(|i| parent[*i] == p).collect() };
    let count_all = |p: Option<usize>| -> usize {
        // Every entry below (all are shown open).
        let mut n = 0;
        let mut todo = kids_of(p);
        while let Some(k) = todo.pop() {
            n += 1;
            todo.extend(kids_of(Some(k)));
        }
        n
    };
    let top = kids_of(None);
    let mut rd = Dict::default().with(b"Type", Obj::name("Outlines"));
    if let (Some(f), Some(l)) = (top.first(), top.last()) {
        rd.set(b"First", Obj::Ref(nums[*f], 0));
        rd.set(b"Last", Obj::Ref(nums[*l], 0));
        rd.set(b"Count", Obj::Int(count_all(None) as i64));
    }
    pdf.put(root, &Obj::Dict(rd));
    for (i, e) in entries.iter().enumerate() {
        let siblings = kids_of(parent[i]);
        let at = siblings.iter().position(|s| *s == i).unwrap_or(0);
        let mut d = Dict::default()
            .with(b"Title", Obj::Str(super::obj::text_string(&e.0)))
            .with(b"Parent", Obj::Ref(parent[i].map(|p| nums[p]).unwrap_or(root), 0))
            .with(b"Dest", e.2.clone());
        if at > 0 {
            d.set(b"Prev", Obj::Ref(nums[siblings[at - 1]], 0));
        }
        if at + 1 < siblings.len() {
            d.set(b"Next", Obj::Ref(nums[siblings[at + 1]], 0));
        }
        let kids = kids_of(Some(i));
        if let (Some(f), Some(l)) = (kids.first(), kids.last()) {
            d.set(b"First", Obj::Ref(nums[*f], 0));
            d.set(b"Last", Obj::Ref(nums[*l], 0));
            d.set(b"Count", Obj::Int(count_all(Some(i)) as i64));
        }
        pdf.put(nums[i], &Obj::Dict(d));
    }
    root
}

/// A text's width and, given a width, its lines: what a program measures
/// before it places text itself. `j`: {text, font, size, bold, italic,
/// width, fonts}.
pub fn measure(j: &J, blobs: &[&[u8]]) -> Result<Vec<u8>> {
    let options = J::Obj(alloc::vec![(String::from("fonts"), j.get("fonts").clone())]);
    let mut m = Maker::new(&options, blobs)?;
    let base = m.base_style();
    let st = m.style_of(j, &base)?;
    let text = j.get("text");
    let mut out = super::json::Out::default();
    out.raw("{");
    let whole = plain(text);
    let width = whole.split('\n').map(|l| m.fonts.width(st.face, l, st.size) * st.sx).fold(0.0, f64::max);
    out.key("width").num(width);
    let (asc, desc) = m.fonts.line(st.face);
    out.key("ascent").num(asc * st.size).key("descent").num(-desc * st.size);
    out.key("has").raw(if m.fonts.has(st.face, &whole) { "true" } else { "false" });
    if let Some(w) = j.get("width").num() {
        let mut styles = Vec::new();
        let pieces = m.pieces(text, &st, &mut styles)?;
        let lines = m.lines(pieces, w.max(1.0), &styles);
        out.key("lines").raw("[");
        for l in &lines {
            out.next();
            let mut t = String::new();
            for p in &l.pieces {
                match p {
                    Piece::Word { text, .. } => t.push_str(text),
                    Piece::Space { .. } => t.push(' '),
                    Piece::Break => {}
                }
            }
            out.raw("{").key("text").str(&t).key("width").num(l.width).raw("}");
        }
        out.raw("]");
    }
    out.raw("}");
    Ok(out.0)
}

/// What a stamp draws on a page that is already there: the content to add,
/// the resources it names, its links (action, rectangle in PDF's space), and
/// the objects those need (number, object, a stream's data), numbered by
/// `alloc`. `number`: this page's number and how many there are.
#[allow(clippy::type_complexity)]
pub fn stamp_content(
    parts: &[J],
    blobs: &[&[u8]],
    size: (f64, f64),
    number: (usize, usize),
    fonts_j: &J,
    alloc: &mut dyn FnMut() -> u32,
    prefix: &str,
) -> Result<(Vec<u8>, Dict, Vec<(Dict, [f64; 4])>, Vec<(u32, Obj, Option<Vec<u8>>)>)> {
    let options = J::Obj(alloc::vec![
        (String::from("fonts"), fonts_j.clone()),
        (String::from("size"), J::Arr(alloc::vec![J::Num(size.0), J::Num(size.1)])),
        (String::from("margin"), J::Num(1.0)),
    ]);
    let mut m = Maker::new(&options, blobs)?;
    m.new_page();
    m.numbers = Some(number);
    m.outline_on = false;
    m.prefix = String::from(prefix);
    let f = Frame { x0: 36.0, x1: size.0 - 36.0, bottom: size.1, breaks: false };
    m.y = 36.0;
    for p in parts {
        m.part(p, f)?;
    }
    let mut objs: Vec<(u32, Obj, Option<Vec<u8>>)> = Vec::new();
    let mut res = Dict::default();
    let mut font_res = Dict::default();
    for (face, n, fo) in m.fonts.objects(alloc) {
        font_res.set(alloc::format!("{prefix}F{face}").as_bytes(), Obj::Ref(n, 0));
        objs.extend(fo);
    }
    let mut xobj = Dict::default();
    for (i, (_, x)) in core::mem::take(&mut m.images).into_iter().enumerate() {
        let mut dict = x.dict;
        if let Some((md, data)) = x.mask {
            let k = alloc();
            objs.push((k, Obj::Dict(md), Some(data)));
            dict.set(b"SMask", Obj::Ref(k, 0));
        }
        let n = alloc();
        objs.push((n, Obj::Dict(dict), Some(x.data)));
        xobj.set(alloc::format!("{prefix}Im{i}").as_bytes(), Obj::Ref(n, 0));
    }
    let mut gs = Dict::default();
    for a in &m.alphas {
        let v = Obj::num(*a as f64 / 100.0);
        gs.set(
            alloc::format!("{prefix}GS{a}").as_bytes(),
            Obj::Dict(Dict::default().with(b"Type", Obj::name("ExtGState")).with(b"ca", v.clone()).with(b"CA", v)),
        );
    }
    let mut shades = Dict::default();
    for (i, sh) in core::mem::take(&mut m.shadings).into_iter().enumerate() {
        let n = alloc();
        objs.push((n, Obj::Dict(sh), None));
        shades.set(alloc::format!("{prefix}Sh{i}").as_bytes(), Obj::Ref(n, 0));
    }
    for (k, d) in [(&b"Font"[..], font_res), (b"XObject", xobj), (b"ExtGState", gs), (b"Shading", shades)] {
        if !d.0.is_empty() {
            res.set(k, Obj::Dict(d));
        }
    }
    let page = m.pages.remove(0);
    let links = page
        .annots
        .into_iter()
        .map(|a| match a {
            Annot::Uri(r, u) => (Dict::default().with(b"S", Obj::name("URI")).with(b"URI", Obj::str(u.as_bytes())), r),
            Annot::Named(r, n) => {
                (Dict::default().with(b"S", Obj::name("GoTo")).with(b"D", Obj::Str(super::obj::text_string(&n))), r)
            }
        })
        .collect();
    Ok((page.content.0, res, links, objs))
}

/// The glyphs of a text (for a caller that draws text itself).
pub fn glyphs_of(fonts: &mut Fonts, face: usize, text: &str) -> Vec<Glyph> {
    fonts.shape(face, text, true).0
}
