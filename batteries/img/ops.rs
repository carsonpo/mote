//! What can be done to a picture: resize, crop, quarter turns, mirrors, blur,
//! and colour adjustments. Each takes the picture and gives one back; those
//! that keep its size work in place.

use super::{bytes, sized, Error, Image};
use alloc::vec;
use alloc::vec::Vec;

/// For each output position along one axis: the first input position it
/// draws on, and its weights (which sum to `1 << 14`).
struct Taps {
    first: Vec<u32>,
    count: usize,
    weights: Vec<i32>,
}

/// Catmull-Rom, the cubic that passes through its samples.
fn cubic(x: f32) -> f32 {
    let x = if x < 0.0 { -x } else { x };
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

/// `from` input positions to `to` outputs, over the first `span` of the input
/// (all of it, or a little less where the last position is only partly picture).
fn taps(from: usize, span: f32, to: usize) -> Taps {
    let ratio = span / to as f32;
    // Shrinking widens the filter, so every input pixel counts.
    let wide = if ratio > 1.0 { ratio } else { 1.0 };
    let count = ((4.0 * wide) as usize + 2).min(from);
    let mut t = Taps { first: Vec::with_capacity(to), count, weights: vec![0; to * count] };
    let mut w = vec![0f32; count];
    for i in 0..to {
        let centre = (i as f32 + 0.5) * ratio - 0.5;
        let lo = centre - 2.0 * wide;
        let first = (if lo < 0.0 { 0 } else { lo as usize + 1 }).min(from - count);
        let mut sum = 0.0;
        for (k, w) in w.iter_mut().enumerate() {
            *w = cubic(((first + k) as f32 - centre) / wide);
            sum += *w;
        }
        // To fixed point, with the rounding error given to the largest weight.
        let o = &mut t.weights[i * count..(i + 1) * count];
        let (mut total, mut top) = (0, 0);
        for k in 0..count {
            let v = w[k] / sum * 16384.0;
            o[k] = (v + if v < 0.0 { -0.5 } else { 0.5 }) as i32;
            total += o[k];
            if o[k] > o[top] {
                top = k;
            }
        }
        o[top] += 16384 - total;
        t.first.push(first as u32);
    }
    t
}

/// The size of the largest picture of `w` × `h`'s shape inside `bw` × `bh`, never enlarged.
pub fn fitted(w: usize, h: usize, bw: usize, bh: usize) -> (usize, usize) {
    if w <= bw && h <= bh {
        return (w, h);
    }
    let scale = (bw as f64 / w as f64).min(bh as f64 / h as f64);
    (((w as f64 * scale + 0.5) as usize).max(1), ((h as f64 * scale + 0.5) as usize).max(1))
}

/// A resize that takes its picture a row at a time and gives each row of the
/// result as soon as it is settled: a cubic filter, across and then down.
/// Colour is weighted by alpha, so a transparent pixel's colour does not bleed
/// into its neighbours. It holds only the output rows under way.
pub struct Resize {
    tx: Taps,
    ty: Taps,
    to: (usize, usize),
    /// 4 bytes a pixel, or 8.
    px: usize,
    /// The row last put in, across: `to.0` pixels, alpha premultiplied.
    mid: Vec<i32>,
    /// The output rows under way: row `o` in place `o % live`. Deep ones need 64 bits.
    live: usize,
    sums: Vec<i32>,
    wide: Vec<i64>,
    /// The next row to come in, and the next to be settled.
    y: usize,
    next: usize,
    out: Vec<u8>,
}

impl Resize {
    /// From rows `from.0` wide, `from.1` of them, of which `span` is picture, to `to`.
    pub fn new(from: (usize, usize), span: (f32, f32), to: (usize, usize), deep: bool) -> Result<Resize, Error> {
        if to.0 == 0 || to.1 == 0 {
            return Err(Error::Argument);
        }
        sized(to.0, to.1)?;
        let (tx, ty) = (taps(from.0, span.0, to.0), taps(from.1, span.1, to.1));
        // The most output rows that any one input row is part of.
        let (mut live, mut lo) = (1, 0);
        for o in 0..to.1 {
            while ty.first[lo] as usize + ty.count <= ty.first[o] as usize {
                lo += 1;
            }
            live = live.max(o - lo + 1);
        }
        let line = to.0 * 4;
        let mut r = Resize {
            tx,
            ty,
            to,
            px: if deep { 8 } else { 4 },
            mid: Vec::new(),
            live,
            sums: Vec::new(),
            wide: Vec::new(),
            y: 0,
            next: 0,
            out: bytes(to.0 * if deep { 8 } else { 4 })?,
        };
        r.mid.try_reserve_exact(line).map_err(|_| Error::Memory)?;
        r.mid.resize(line, 0);
        if deep {
            r.wide.try_reserve_exact(line * live).map_err(|_| Error::Memory)?;
            r.wide.resize(line * live, 8192);
        } else {
            r.sums.try_reserve_exact(line * live).map_err(|_| Error::Memory)?;
            r.sums.resize(line * live, 8192);
        }
        Ok(r)
    }

    /// The next row of the picture; `give` is handed each row of the result that it settles.
    pub fn row(&mut self, src: &[u8], give: &mut dyn FnMut(&[u8])) {
        if self.px == 8 {
            self.across_deep(src);
        } else {
            self.across(src);
        }
        let (line, y) = (self.to.0 * 4, self.y);
        self.y += 1;
        let mut o = self.next;
        while o < self.to.1 && self.ty.first[o] as usize <= y {
            let k = y - self.ty.first[o] as usize;
            if k < self.ty.count {
                let weight = self.ty.weights[o * self.ty.count + k];
                let at = o % self.live * line;
                if self.px == 8 {
                    for (s, &v) in self.wide[at..at + line].iter_mut().zip(&self.mid) {
                        *s += weight as i64 * v as i64;
                    }
                } else {
                    for (s, &v) in self.sums[at..at + line].iter_mut().zip(&self.mid) {
                        *s += weight * v;
                    }
                }
            }
            o += 1;
        }
        while self.next < self.to.1 && self.ty.first[self.next] as usize + self.ty.count == self.y {
            let at = self.next % self.live * line;
            if self.px == 8 {
                settle_deep(&self.wide[at..at + line], &mut self.out);
                self.wide[at..at + line].fill(8192);
            } else {
                settle(&self.sums[at..at + line], &mut self.out);
                self.sums[at..at + line].fill(8192);
            }
            give(&self.out);
            self.next += 1;
        }
    }

    fn across(&mut self, src: &[u8]) {
        let tx = &self.tx;
        let opaque = src.chunks_exact(4).all(|p| p[3] == 255);
        for (x, o) in self.mid.chunks_exact_mut(4).enumerate() {
            let ws = &tx.weights[x * tx.count..(x + 1) * tx.count];
            let near = src[tx.first[x] as usize * 4..].chunks_exact(4).zip(ws);
            if opaque {
                // The common case, in 32 bits.
                let (mut r, mut g, mut b) = (8192i32, 8192i32, 8192i32);
                for (p, &k) in near {
                    r += k * p[0] as i32;
                    g += k * p[1] as i32;
                    b += k * p[2] as i32;
                }
                o[0] = (r >> 14).clamp(0, 255);
                o[1] = (g >> 14).clamp(0, 255);
                o[2] = (b >> 14).clamp(0, 255);
                o[3] = 255;
                continue;
            }
            let (mut r, mut g, mut b, mut a) = (0i64, 0i64, 0i64, 0i64);
            for (p, &k) in near {
                let ka = (k * p[3] as i32) as i64;
                r += ka * p[0] as i64;
                g += ka * p[1] as i64;
                b += ka * p[2] as i64;
                a += k as i64 * p[3] as i64;
            }
            for (o, v) in o.iter_mut().zip([r / 255, g / 255, b / 255, a]) {
                *o = ((v as i32 + 8192) >> 14).clamp(0, 255);
            }
        }
    }

    /// The same on 16-bit samples: plain sums in 64 bits, always weighted by alpha.
    fn across_deep(&mut self, src: &[u8]) {
        let tx = &self.tx;
        let at = |i: usize| u16::from_le_bytes([src[2 * i], src[2 * i + 1]]) as i64;
        for (x, o) in self.mid.chunks_exact_mut(4).enumerate() {
            let ws = &tx.weights[x * tx.count..(x + 1) * tx.count];
            let mut s = [0i64; 4];
            for (k, &wk) in ws.iter().enumerate() {
                let i = (tx.first[x] as usize + k) * 4;
                let a = at(i + 3);
                for c in 0..3 {
                    s[c] += wk as i64 * a * at(i + c);
                }
                s[3] += wk as i64 * a;
            }
            for c in 0..3 {
                o[c] = ((s[c] / 65535 + 8192) >> 14).clamp(0, 65535) as i32;
            }
            o[3] = ((s[3] + 8192) >> 14).clamp(0, 65535) as i32;
        }
    }
}

/// A settled row's sums as pixels, alpha divided back out.
fn settle(sums: &[i32], out: &mut [u8]) {
    for (o, s) in out.chunks_exact_mut(4).zip(sums.chunks_exact(4)) {
        let a = (s[3] >> 14).clamp(0, 255);
        for c in 0..3 {
            let v = (s[c] >> 14).clamp(0, 255);
            o[c] = if a == 255 {
                v as u8
            } else if a == 0 {
                0
            } else {
                ((v * 255 + a / 2) / a).min(255) as u8
            };
        }
        o[3] = a as u8;
    }
}

fn settle_deep(sums: &[i64], out: &mut [u8]) {
    for (o, s) in out.chunks_exact_mut(8).zip(sums.chunks_exact(4)) {
        let a = (s[3] >> 14).clamp(0, 65535);
        for c in 0..3 {
            let v = (s[c] >> 14).clamp(0, 65535);
            let v = if a == 65535 {
                v
            } else if a == 0 {
                0
            } else {
                ((v * 65535 + a / 2) / a).min(65535)
            };
            o[2 * c..2 * c + 2].copy_from_slice(&(v as u16).to_le_bytes());
        }
        o[6..8].copy_from_slice(&(a as u16).to_le_bytes());
    }
}

/// To `w` × `h`.
pub fn resize(im: &Image, w: usize, h: usize) -> Result<Image, Error> {
    let mut r = Resize::new((im.w, im.h), (im.w as f32, im.h as f32), (w, h), im.deep())?;
    let mut out = im.like(w, h)?;
    let px = im.px();
    let mut rows = out.data.chunks_exact_mut(w * px);
    for src in im.data.chunks_exact(im.w * px) {
        r.row(src, &mut |row| {
            if let Some(o) = rows.next() {
                o.copy_from_slice(row);
            }
        });
    }
    Ok(out)
}

/// Where a decoder puts its rows, top to bottom as they are stored: shrunk to
/// fit if that was asked, and turned upright, as they come, so that only the
/// result is ever whole in memory.
pub struct Sink {
    out: Image,
    turn: u8,
    shrink: Option<Resize>,
    /// Rows kept so far, and how many there will be, as stored.
    y: usize,
    size: (usize, usize),
}

impl Sink {
    /// For a picture of `w` × `h`, 4 bytes a pixel or (`deep`) 8. `fit`: the most
    /// either side of the result may have (0: no limit); `turn`: the Exif
    /// orientation to undo (1: none).
    pub fn new(w: usize, h: usize, deep: bool, fit: usize, turn: u8) -> Result<Sink, Error> {
        Sink::scaled((w, h), (w as f32, h as f32), (w, h), deep, fit, turn)
    }

    /// The same, for one whose decoder scales it: rows of `rows.0`, `rows.1` of
    /// them, of which `span` is picture, stand for `w` × `h`.
    pub fn scaled(
        rows: (usize, usize),
        span: (f32, f32),
        (w, h): (usize, usize),
        deep: bool,
        fit: usize,
        turn: u8,
    ) -> Result<Sink, Error> {
        let fit = if fit == 0 { usize::MAX } else { fit };
        let size = fitted(w, h, fit, fit);
        let exact = rows == size && span == (size.0 as f32, size.1 as f32);
        let shrink = if exact { None } else { Some(Resize::new(rows, span, size, deep)?) };
        let (ow, oh) = if turn >= 5 { (size.1, size.0) } else { size };
        let out = if deep { Image::new_deep(ow, oh)? } else { Image::new(ow, oh)? };
        Ok(Sink { out, turn, shrink, y: 0, size })
    }

    pub fn row(&mut self, src: &[u8]) {
        let Sink { out, turn, shrink, y, size } = self;
        let mut keep = |row: &[u8]| {
            keep(out, *turn, *size, *y, row);
            *y += 1;
        };
        match shrink {
            Some(r) => r.row(src, &mut keep),
            None => keep(src),
        }
    }

    pub fn done(self) -> Image {
        self.out
    }
}

/// Puts row `y` of a picture stored `size` big where orientation `turn` says it stands.
fn keep(out: &mut Image, turn: u8, (w, h): (usize, usize), y: usize, row: &[u8]) {
    if y >= h {
        return;
    }
    let (px, across) = (out.px(), out.w);
    if turn <= 1 || turn == 4 || turn > 8 {
        let y = if turn == 4 { h - 1 - y } else { y };
        out.data[y * w * px..(y + 1) * w * px].copy_from_slice(row);
        return;
    }
    for (x, p) in row.chunks_exact(px).enumerate() {
        // (As `upright` would have moved it.)
        let (nx, ny) = match turn {
            2 => (w - 1 - x, y),
            3 => (w - 1 - x, h - 1 - y),
            5 => (y, x),
            6 => (h - 1 - y, x),
            7 => (h - 1 - y, w - 1 - x),
            _ => (y, w - 1 - x),
        };
        let at = (ny * across + nx) * px;
        out.data[at..at + px].copy_from_slice(p);
    }
}

/// A whole picture, put through a `Sink`.
pub fn through(im: Image, fit: usize, turn: u8) -> Result<Image, Error> {
    if fit == 0 || (im.w <= fit && im.h <= fit) {
        return super::upright(im, turn);
    }
    let mut sink = Sink::new(im.w, im.h, im.deep(), fit, turn)?;
    let line = im.w * im.px();
    im.data.chunks_exact(line).for_each(|row| sink.row(row));
    Ok(sink.done())
}

pub fn crop(im: &Image, x: usize, y: usize, w: usize, h: usize) -> Result<Image, Error> {
    if w == 0 || h == 0 || x + w > im.w || y + h > im.h {
        return Err(Error::Argument);
    }
    let px = im.px();
    let mut out = im.like(w, h)?;
    for r in 0..h {
        let from = ((y + r) * im.w + x) * px;
        out.data[r * w * px..(r + 1) * w * px].copy_from_slice(&im.data[from..from + w * px]);
    }
    Ok(out)
}

/// Left to right.
pub fn mirror(mut im: Image) -> Image {
    let px = im.px();
    for row in im.data.chunks_exact_mut(im.w * px) {
        for x in 0..im.w / 2 {
            let (a, b) = row.split_at_mut((im.w - 1 - x) * px);
            a[x * px..x * px + px].swap_with_slice(&mut b[..px]);
        }
    }
    im
}

/// Top to bottom.
pub fn flip(mut im: Image) -> Image {
    let stride = im.w * im.px();
    for y in 0..im.h / 2 {
        let (a, b) = im.data.split_at_mut((im.h - 1 - y) * stride);
        a[y * stride..(y + 1) * stride].swap_with_slice(&mut b[..stride]);
    }
    im
}

/// `quarters` quarter turns clockwise.
pub fn rotate(im: Image, quarters: u32) -> Result<Image, Error> {
    match quarters % 4 {
        0 => Ok(im),
        2 => Ok(flip(mirror(im))),
        q => {
            let mut out = im.like(im.h, im.w)?;
            if im.deep() {
                for y in 0..im.h {
                    for x in 0..im.w {
                        let (nx, ny) = if q == 1 { (im.h - 1 - y, x) } else { (y, im.w - 1 - x) };
                        let (from, to) = ((y * im.w + x) * 8, (ny * im.h + nx) * 8);
                        out.data[to..to + 8].copy_from_slice(&im.data[from..from + 8]);
                    }
                }
                return Ok(out);
            }
            for y in 0..im.h {
                for x in 0..im.w {
                    // Clockwise, (x, y) lands at (h − 1 − y, x).
                    let (nx, ny) = if q == 1 { (im.h - 1 - y, x) } else { (y, im.w - 1 - x) };
                    let (from, to) = ((y * im.w + x) * 4, (ny * im.h + nx) * 4);
                    out.data[to..to + 4].copy_from_slice(&im.data[from..from + 4]);
                }
            }
            Ok(out)
        }
    }
}

/// One box blur along lines of `n` pixels that start at `at` and step by
/// `step`; the edge pixel stands in for what is past it.
fn box_line(src: &[u8], dst: &mut [u8], at: usize, step: usize, n: usize, r: usize) {
    let width = 2 * r + 1;
    let inv = ((1u64 << 24) / width as u64) + 1;
    for c in 0..4 {
        let px = |i: isize| src[at + (i.clamp(0, n as isize - 1) as usize) * step + c] as u64;
        let mut sum: u64 = (-(r as isize)..=r as isize).map(px).sum();
        for i in 0..n {
            dst[at + i * step + c] = (((sum + width as u64 / 2) * inv) >> 24).min(255) as u8;
            sum = sum + px(i as isize + r as isize + 1) - px(i as isize - r as isize);
        }
    }
}

/// A Gaussian blur of standard deviation `sigma` pixels (as CSS's `blur()`
/// counts it), made of three box blurs each way.
pub fn blur(mut im: Image, sigma: f32) -> Result<Image, Error> {
    if sigma.is_nan() || !(0.0..=1000.0).contains(&sigma) {
        return Err(Error::Argument);
    }
    if im.deep() {
        return Err(Error::Deep);
    }
    if sigma < 0.1 {
        return Ok(im);
    }
    // Three box widths whose variances add up to sigma².
    let ideal = sqrt(12.0 * sigma * sigma / 3.0 + 1.0);
    let mut lo = ideal as usize;
    if lo % 2 == 0 {
        lo -= 1;
    }
    let lo = lo.max(1);
    let m = ((12.0 * sigma * sigma - (3 * lo * lo + 12 * lo + 9) as f32) / (-4.0 * lo as f32 - 4.0) + 0.5) as usize;
    // Colour weighted by alpha while it is blurred.
    let opaque = im.data.chunks_exact(4).all(|p| p[3] == 255);
    if !opaque {
        for p in im.data.chunks_exact_mut(4) {
            for c in 0..3 {
                p[c] = ((p[c] as u32 * p[3] as u32 + 127) / 255) as u8;
            }
        }
    }
    let mut other = bytes(im.data.len())?;
    for pass in 0..3 {
        let r = (if pass < m { lo } else { lo + 2 }) / 2;
        for y in 0..im.h {
            box_line(&im.data, &mut other, y * im.w * 4, 4, im.w, r);
        }
        for x in 0..im.w {
            box_line(&other, &mut im.data, x * 4, im.w * 4, im.h, r);
        }
    }
    if !opaque {
        for p in im.data.chunks_exact_mut(4) {
            if p[3] > 0 {
                for c in 0..3 {
                    p[c] = ((p[c] as u32 * 255 + p[3] as u32 / 2) / p[3] as u32).min(255) as u8;
                }
            }
        }
    }
    Ok(im)
}

/// `core` has no square root: Newton's method, which a few rounds settle.
fn sqrt(v: f32) -> f32 {
    let mut x = if v > 1.0 { v } else { 1.0 };
    for _ in 0..40 {
        x = 0.5 * (x + v / x);
    }
    x
}

pub fn invert(mut im: Image) -> Image {
    if im.deep() {
        for p in im.data.chunks_exact_mut(8) {
            for v in &mut p[..6] {
                *v = 255 - *v;
            }
        }
        return im;
    }
    for p in im.data.chunks_exact_mut(4) {
        for c in 0..3 {
            p[c] = 255 - p[c];
        }
    }
    im
}

/// The paint bucket: every pixel joined to (x, y) through pixels whose
/// colour is within `tolerance` of the one there (the largest difference in
/// any of the four channels) becomes `rgba`.
pub fn fill(mut im: Image, x: usize, y: usize, rgba: [u8; 4], tolerance: u8) -> Result<Image, Error> {
    if x >= im.w || y >= im.h {
        return Err(Error::Argument);
    }
    if im.deep() {
        return Err(Error::Deep);
    }
    let (w, h) = (im.w, im.h);
    let at = |d: &[u8], i: usize| [d[4 * i], d[4 * i + 1], d[4 * i + 2], d[4 * i + 3]];
    let from = at(&im.data, y * w + x);
    let near = |p: [u8; 4]| (0..4).all(|c| p[c].abs_diff(from[c]) <= tolerance);
    let mut seen = bytes(w * h)?;
    let mut todo = Vec::new();
    todo.push(y * w + x);
    seen[y * w + x] = 1;
    while let Some(i) = todo.pop() {
        im.data[4 * i..4 * i + 4].copy_from_slice(&rgba);
        let (px, py) = (i % w, i / w);
        let mut go = |j: usize, todo: &mut Vec<usize>| {
            if seen[j] == 0 && near(at(&im.data, j)) {
                seen[j] = 1;
                todo.push(j);
            }
        };
        if px > 0 {
            go(i - 1, &mut todo);
        }
        if px + 1 < w {
            go(i + 1, &mut todo);
        }
        if py > 0 {
            go(i - w, &mut todo);
        }
        if py + 1 < h {
            go(i + w, &mut todo);
        }
    }
    Ok(im)
}

/// Each from -1 to 1, 0 leaving the picture as it is: brightness adds,
/// contrast stretches around mid-grey, saturation moves each pixel towards
/// or away from its own grey (-1 is greyscale).
pub fn adjust(mut im: Image, brightness: f32, contrast: f32, saturation: f32) -> Image {
    let (b, c, s) = (brightness.clamp(-1.0, 1.0) * 255.0, contrast.clamp(-1.0, 1.0), saturation.clamp(-1.0, 1.0) + 1.0);
    // Contrast as a slope: 0 at -1, 1 at 0, steep towards 1.
    let slope = if c < 0.0 { 1.0 + c } else { 1.0 / (1.0 - c).max(1.0 / 255.0) };
    if im.deep() {
        // The same sums, with every level 257 times as fine.
        for p in im.data.chunks_exact_mut(8) {
            let at = |i: usize| u16::from_le_bytes([p[2 * i], p[2 * i + 1]]) as f32 / 257.0;
            let (r, g, bl) = (at(0), at(1), at(2));
            let grey = 0.299 * r + 0.587 * g + 0.114 * bl;
            for (i, v) in [r, g, bl].into_iter().enumerate() {
                let x = grey + (v - grey) * s;
                let x = (x - 127.5) * slope + 127.5 + b;
                p[2 * i..2 * i + 2].copy_from_slice(&((x * 257.0 + 0.5).clamp(0.0, 65535.0) as u16).to_le_bytes());
            }
        }
        return im;
    }
    for p in im.data.chunks_exact_mut(4) {
        let grey = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        for v in &mut p[..3] {
            let x = grey + (*v as f32 - grey) * s;
            let x = (x - 127.5) * slope + 127.5 + b;
            *v = (x + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    im
}
