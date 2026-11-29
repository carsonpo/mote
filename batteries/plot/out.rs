//! What a chart is drawn from: a list of operations, each eight words, and the numbers they
//! draw, as floats. Nothing here is text: a label is a number (a value, a category's code, an
//! annotation's index) that the page writes out in its own words, and measures.
//!
//! An operation is `[code, paint, flags, n, at, p1, p2, p3]`: `at` is where its numbers start
//! among the floats, `n` how many items it has. `paint` is a series (0, 1, …) or one of the
//! page's roles below; the page turns it into a colour of its own, light or dark.
//!
//! | code | what | each item's floats | flags | p1 p2 p3 |
//! |---|---|---|---|---|
//! | PATH | a line or a shape; NaN breaks it | x y (CUBIC: x y, then c1 c2 end per piece) | STROKE FILL CLOSED CUBIC, dash << 8 | width ×100, fill opacity ×1000, stroke opacity ×1000 |
//! | RECTS | rectangles | x y w h c | radius << 8, STROKE | opacity ×1000 |
//! | ARCS | ring sectors, angles clockwise from 12 o'clock in radians | cx cy r0 r1 a0 a1 c | STROKE | opacity ×1000, pad ×1000 |
//! | MARKS | markers | x y r c | shape << 8, STROKE | opacity ×1000 |
//! | LINES | straight lines | x0 y0 x1 y1 | dash << 8 | width ×100, opacity ×1000 |
//! | TEXT | labels | x y value room | align, baseline << 2, BOLD, kind << 8, size << 16 | column (kind CAT), format |
//! | RASTER | a grid of values, drawn into a rectangle | x y w h, then cols × rows values | ramp | cols, rows, how |
//! | CLIP | from here, only inside x y w h; POP ends it | x y w h | POP | |
//! | TICKS | an axis's ticks, for the page to label | pos value level | axis | decimals, unit, of |
//! | SCALE | how an axis maps (for zooming, and charts that share one) | d0 d1 r0 r1 k, the whole domain lo hi | axis | kind |
//!
//! `c` in an item is NaN for the operation's own paint, else a value 0 to 1 along `paint`'s ramp
//! (RAMP, DIVERGE), or a series' number (BY).

use alloc::vec::Vec;

pub const PATH: u32 = 1;
pub const RECTS: u32 = 2;
pub const ARCS: u32 = 3;
pub const MARKS: u32 = 4;
pub const LINES: u32 = 5;
pub const TEXT: u32 = 6;
pub const RASTER: u32 = 7;
pub const CLIP: u32 = 8;
pub const TICKS: u32 = 9;
pub const SCALE: u32 = 10;

pub const STROKE: u32 = 1;
pub const FILL: u32 = 2;
pub const CLOSED: u32 = 4;
pub const CUBIC: u32 = 8;
pub const BOLD: u32 = 16;
pub const POP: u32 = 1;

// Roles, as paints.
pub const GRID: i32 = -1;
pub const DIM: i32 = -2;
pub const FG: i32 = -3;
pub const BG: i32 = -4;
pub const ACCENT: i32 = -5;
pub const UP: i32 = -6;
pub const DOWN: i32 = -7;
pub const RAMP: i32 = -8;
pub const DIVERGE: i32 = -9;
pub const TRACK: i32 = -10;
pub const BY: i32 = -11;
pub const LINE: i32 = -12;

// What a TEXT item's value is.
pub const T_NUM: u32 = 0;
pub const T_CAT: u32 = 1;
pub const T_NOTE: u32 = 2;
pub const T_TIME: u32 = 3;
pub const T_PCT: u32 = 4;

// Text alignment.
pub const LEFT: u32 = 0;
pub const CENTER: u32 = 1;
pub const RIGHT: u32 = 2;
pub const TOP: u32 = 0;
pub const MIDDLE: u32 = 1;
pub const BOTTOM: u32 = 2;

// Marker shapes: the second channel beside colour.
pub const SHAPES: u32 = 5;

#[derive(Default)]
pub struct Out {
    pub ops: Vec<u32>,
    pub f: Vec<f32>,
}

impl Out {
    pub fn op(&mut self, code: u32, paint: i32, flags: u32, n: usize, at: usize, p: [u32; 3]) {
        self.ops.extend_from_slice(&[code, paint as u32, flags, n as u32, at as u32, p[0], p[1], p[2]]);
    }
    pub fn at(&self) -> usize {
        self.f.len()
    }
    pub fn push(&mut self, v: f64) {
        self.f.push(v as f32);
    }
    pub fn push_all(&mut self, vs: &[f64]) {
        for v in vs {
            self.f.push(*v as f32);
        }
    }
    /// A path of points `[x, y, x, y …]` (NaN between two runs breaks it).
    pub fn path(&mut self, paint: i32, flags: u32, pts: &[f64], width: f64, fill: f64, stroke: f64) {
        if pts.len() < 4 {
            return;
        }
        let at = self.at();
        self.push_all(pts);
        let n = if flags & CUBIC != 0 { 1 + (pts.len() / 2 - 1) / 3 } else { pts.len() / 2 };
        self.op(PATH, paint, flags, n, at, [(width * 100.0) as u32, (fill * 1000.0) as u32, (stroke * 1000.0) as u32]);
    }
    pub fn rects(&mut self, paint: i32, flags: u32, items: &[f64], opacity: f64) {
        if items.is_empty() {
            return;
        }
        let at = self.at();
        self.push_all(items);
        self.op(RECTS, paint, flags, items.len() / 5, at, [(opacity * 1000.0) as u32, 0, 0]);
    }
    pub fn arcs(&mut self, paint: i32, flags: u32, items: &[f64], opacity: f64, pad: f64) {
        if items.is_empty() {
            return;
        }
        let at = self.at();
        self.push_all(items);
        self.op(ARCS, paint, flags, items.len() / 7, at, [(opacity * 1000.0) as u32, (pad * 1000.0) as u32, 0]);
    }
    pub fn marks(&mut self, paint: i32, shape: u32, flags: u32, items: &[f64], opacity: f64) {
        if items.is_empty() {
            return;
        }
        let at = self.at();
        self.push_all(items);
        self.op(MARKS, paint, flags | (shape << 8), items.len() / 4, at, [(opacity * 1000.0) as u32, 0, 0]);
    }
    pub fn lines(&mut self, paint: i32, dash: u32, items: &[f64], width: f64, opacity: f64) {
        if items.is_empty() {
            return;
        }
        let at = self.at();
        self.push_all(items);
        self.op(LINES, paint, dash << 8, items.len() / 4, at, [(width * 100.0) as u32, (opacity * 1000.0) as u32, 0]);
    }
    /// Labels: `x y value room` each; `room` is the most width it may take (0: any).
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        paint: i32,
        kind: u32,
        align: u32,
        base: u32,
        size: u32,
        bold: bool,
        items: &[f64],
        p1: u32,
        p2: u32,
    ) {
        if items.is_empty() {
            return;
        }
        let at = self.at();
        self.push_all(items);
        let flags = align | (base << 2) | if bold { BOLD } else { 0 } | (kind << 8) | (size << 16);
        self.op(TEXT, paint, flags, items.len() / 4, at, [p1, p2, 0]);
    }
    pub fn raster(&mut self, paint: i32, rect: [f64; 4], cols: usize, rows: usize, values: &[f64], how: u32) {
        let at = self.at();
        self.push_all(&rect);
        self.push_all(values);
        self.op(RASTER, paint, 0, values.len(), at, [cols as u32, rows as u32, how]);
    }
    pub fn clip(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let at = self.at();
        self.push_all(&[x, y, w, h]);
        self.op(CLIP, 0, 0, 1, at, [0, 0, 0]);
    }
    pub fn unclip(&mut self) {
        self.op(CLIP, 0, POP, 0, self.at(), [0, 0, 0]);
    }
    /// An axis's ticks: `pos value level` each. `step` is the exponent of ten of the step (for
    /// how many decimals), `unit` a time tick's unit, `of` a column for a category axis.
    pub fn ticks(&mut self, axis: u32, items: &[f64], step: i32, unit: u32, of: u32) {
        let at = self.at();
        self.push_all(items);
        self.op(TICKS, 0, axis, items.len() / 3, at, [step as u32, unit, of]);
    }

    /// How an axis maps: kind 0 linear, 1 log, 2 symlog, 3 power, 4 time, 5 band, 6 point.
    pub fn scale(&mut self, axis: u32, s: &super::scale::Scale, full: (f64, f64)) {
        use super::scale::Kind;
        let kind = match s.kind {
            Kind::Linear => 0,
            Kind::Log => 1,
            Kind::Symlog => 2,
            Kind::Pow => 3,
            Kind::Time => 4,
            Kind::Band => 5,
            Kind::Point => 6,
        };
        let at = self.at();
        // (In doubles' worth of precision: a time is 13 digits, more than a float holds; so two floats each, high and low.)
        for v in [s.d0, s.d1, s.r0, s.r1, s.k, full.0, full.1] {
            let hi = v as f32;
            self.f.push(hi);
            self.f.push((v - hi as f64) as f32);
        }
        self.op(SCALE, 0, axis, 1, at, [kind, s.n as u32, 0]);
    }

    /// The whole, as bytes: how many words of operations, how many floats, then both.
    pub fn bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(8 + self.ops.len() * 4 + self.f.len() * 4);
        b.extend_from_slice(&(self.ops.len() as u32).to_le_bytes());
        b.extend_from_slice(&(self.f.len() as u32).to_le_bytes());
        for w in &self.ops {
            b.extend_from_slice(&w.to_le_bytes());
        }
        for v in &self.f {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }
}
