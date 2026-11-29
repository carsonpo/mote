//! JPEG. Reads baseline and progressive, 8-bit, Huffman-coded files, grey or
//! YCbCr (or RGB), with any sampling factors and restart intervals, and turns
//! the picture the way its EXIF orientation says. Writes baseline YCbCr with
//! Huffman tables made for the picture.
//!
//! Not read: CMYK, arithmetic coding, 12-bit and lossless files.

use super::{bytes, ops, sized, Error, How, Image, Meta};
use crate::flate;
use alloc::vec;
use alloc::vec::Vec;

pub fn is(d: &[u8]) -> bool {
    d.starts_with(&[0xff, 0xd8])
}

/// Where the `k`th coefficient of a block sits in its 8×8 grid.
const fn zigzag() -> [u8; 64] {
    let mut z = [0u8; 64];
    let (mut x, mut y, mut k) = (0i32, 0i32, 0);
    while k < 64 {
        z[k] = (y * 8 + x) as u8;
        k += 1;
        if (x + y) % 2 == 0 {
            // Up and to the right.
            if x == 7 {
                y += 1;
            } else if y == 0 {
                x += 1;
            } else {
                x += 1;
                y -= 1;
            }
        } else if y == 7 {
            x += 1;
        } else if x == 0 {
            y += 1;
        } else {
            x -= 1;
            y += 1;
        }
    }
    z
}
static ZIG: [u8; 64] = zigzag();

// ---- decoding ----

struct Huff {
    /// The next 9 bits to `length << 8 | value`, for codes that short.
    fast: [u16; 512],
    /// For each length, one past its largest code, left-aligned in 16 bits.
    max: [u32; 18],
    /// For each length, what to add to a code to find its value.
    delta: [i32; 17],
    vals: [u8; 256],
}

impl Huff {
    fn new(counts: &[u8], vals: &[u8]) -> Result<Huff, Error> {
        let mut h = Huff { fast: [0; 512], max: [u32::MAX; 18], delta: [0; 17], vals: [0; 256] };
        h.vals[..vals.len()].copy_from_slice(vals);
        let (mut code, mut k) = (0u32, 0usize);
        for len in 1..=16 {
            h.delta[len] = k as i32 - code as i32;
            for _ in 0..counts[len - 1] {
                if len <= 9 {
                    let first = (code << (9 - len)) as usize;
                    h.fast[first..first + (1 << (9 - len))].fill((len as u16) << 8 | vals[k] as u16);
                }
                code += 1;
                k += 1;
            }
            if code > 1 << len {
                return Err(Error::Damaged);
            }
            h.max[len] = code << (16 - len);
            code <<= 1;
        }
        Ok(h)
    }
}

/// The entropy-coded bits of a scan, most significant first. A marker ends
/// them; past it, and past the end of the file, the bits are zeros.
struct Bits<'a> {
    d: &'a [u8],
    at: usize,
    acc: u32,
    n: u32,
    /// The marker that ended the data, and where its 0xFF is.
    marker: Option<(u8, usize)>,
}

impl Bits<'_> {
    fn fill(&mut self) {
        while self.n <= 24 {
            let mut b = 0;
            if self.marker.is_none() && self.at < self.d.len() {
                b = self.d[self.at];
                self.at += 1;
                if b == 0xff {
                    let start = self.at - 1;
                    let mut c = *self.d.get(self.at).unwrap_or(&0xd9);
                    self.at += 1;
                    while c == 0xff {
                        c = *self.d.get(self.at).unwrap_or(&0xd9);
                        self.at += 1;
                    }
                    if c != 0 {
                        self.marker = Some((c, start));
                        b = 0;
                    }
                }
            }
            self.acc |= (b as u32) << (24 - self.n);
            self.n += 8;
        }
    }
    fn take(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if self.n < n {
            self.fill();
        }
        let v = self.acc >> (32 - n);
        self.acc <<= n;
        self.n -= n;
        v
    }
    /// `n` bits as the signed value JPEG stores in them.
    fn value(&mut self, n: u32) -> i32 {
        let v = self.take(n) as i32;
        if n > 0 && v < 1 << (n - 1) {
            v - (1 << n) + 1
        } else {
            v
        }
    }
    fn symbol(&mut self, h: &Huff) -> Result<u8, Error> {
        if self.n < 16 {
            self.fill();
        }
        let e = h.fast[(self.acc >> 23) as usize];
        if e != 0 {
            self.acc <<= e >> 8;
            self.n -= (e >> 8) as u32;
            return Ok(e as u8);
        }
        let top = self.acc >> 16;
        let mut len = 10;
        while top >= h.max[len] {
            len += 1;
        }
        if len > 16 {
            return Err(Error::Damaged);
        }
        let i = (self.acc >> (32 - len)) as i32 + h.delta[len];
        self.acc <<= len;
        self.n -= len as u32;
        h.vals.get(i as usize).copied().ok_or(Error::Damaged)
    }
}

/// The inverse DCT of one block (after libjpeg's `jidctint`), written as
/// 8×8 samples at `out[at..]` with rows `stride` apart.
fn idct(d: &[i32; 64], out: &mut [u8], at: usize, stride: usize) {
    const fn f(x: f64) -> i32 {
        (x * 4096.0 + 0.5) as i32
    }
    // One dimension: eight inputs to the eight sums and differences the
    // caller scales and stores.
    #[inline(always)]
    fn pass(s: [i32; 8]) -> ([i32; 4], [i32; 4]) {
        let p1 = (s[2] + s[6]) * f(0.5411961);
        let t2 = p1 + s[6] * -f(1.847759065);
        let t3 = p1 + s[2] * f(0.765366865);
        let t0 = (s[0] + s[4]) << 12;
        let t1 = (s[0] - s[4]) << 12;
        let x = [t0 + t3, t1 + t2, t1 - t2, t0 - t3];
        let (mut t0, mut t1, mut t2, mut t3) = (s[7], s[5], s[3], s[1]);
        let p3 = t0 + t2;
        let p4 = t1 + t3;
        let p1 = t0 + t3;
        let p2 = t1 + t2;
        let p5 = (p3 + p4) * f(1.175875602);
        t0 *= f(0.298631336);
        t1 *= f(2.053119869);
        t2 *= f(3.072711026);
        t3 *= f(1.501321110);
        let p1 = p5 + p1 * -f(0.899976223);
        let p2 = p5 + p2 * -f(2.562915447);
        let p3 = p3 * -f(1.961570560);
        let p4 = p4 * -f(0.390180644);
        (x, [t3 + p1 + p4, t2 + p2 + p3, t1 + p2 + p4, t0 + p1 + p3])
    }
    let mut v = [0i32; 64];
    for c in 0..8 {
        // (Clamped so that no file, however damaged, overflows the sums.)
        let (x, t) = pass([c, c + 8, c + 16, c + 24, c + 32, c + 40, c + 48, c + 56].map(|i| d[i].clamp(-4095, 4095)));
        for i in 0..4 {
            v[c + 8 * i] = (x[i] + 512 + t[i]) >> 10;
            v[c + 8 * (7 - i)] = (x[i] + 512 - t[i]) >> 10;
        }
    }
    for r in 0..8 {
        let s = &v[r * 8..r * 8 + 8];
        let (x, t) = pass([0, 1, 2, 3, 4, 5, 6, 7].map(|i| s[i].clamp(-32767, 32767)));
        let o = &mut out[at + r * stride..at + r * stride + 8];
        // Back to 8 bits, and from -128..127 to 0..255.
        let round = 65536 + (128 << 17);
        for i in 0..4 {
            o[i] = ((x[i] + round + t[i]) >> 17).clamp(0, 255) as u8;
            o[7 - i] = ((x[i] + round - t[i]) >> 17).clamp(0, 255) as u8;
        }
    }
}

/// The same at half, a quarter or an eighth of the size: the block's `n` × `n`
/// lowest frequencies (`n` is 4, 2 or 1) as that many samples.
fn idct_small(n: usize, d: &[i32; 64], out: &mut [u8], at: usize, stride: usize) {
    let c = |i: usize| d[i].clamp(-4095, 4095);
    match n {
        1 => out[at] = ((c(0) + 4 + (128 << 3)) >> 3).clamp(0, 255) as u8,
        2 => {
            let (a, b, e, f) = (c(0) + 4 + (128 << 3), c(1), c(8), c(9));
            let v = [a + b + e + f, a - b + e - f, a + b - e - f, a - b - e + f];
            for (i, v) in v.into_iter().enumerate() {
                out[at + i / 2 * stride + i % 2] = (v >> 3).clamp(0, 255) as u8;
            }
        }
        _ => {
            // √2 cos π/8 and √2 cos 3π/8.
            const C1: i32 = (1.306562965 * 4096.0 + 0.5) as i32;
            const C3: i32 = (0.541196100 * 4096.0 + 0.5) as i32;
            let pass = |s: [i32; 4]| {
                let (p, q) = ((s[0] + s[2]) << 12, (s[0] - s[2]) << 12);
                let (t, u) = (s[1] * C1 + s[3] * C3, s[1] * C3 - s[3] * C1);
                [p + t, q + u, q - u, p - t]
            };
            let mut v = [0i32; 16];
            for x in 0..4 {
                for (y, s) in pass([c(x), c(8 + x), c(16 + x), c(24 + x)]).into_iter().enumerate() {
                    v[4 * y + x] = ((s + 512) >> 10).clamp(-32767, 32767);
                }
            }
            for y in 0..4 {
                let round = 65536 + (128 << 17);
                for (x, s) in pass([v[4 * y], v[4 * y + 1], v[4 * y + 2], v[4 * y + 3]]).into_iter().enumerate() {
                    out[at + y * stride + x] = ((s + round) >> 17).clamp(0, 255) as u8;
                }
            }
        }
    }
}

#[derive(Default)]
struct Comp {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    /// A block's side in samples: 8, or fewer when the picture is made smaller as it is read.
    n: usize,
    /// How many samples it has across and down to the fullest component's `hmax` and `vmax`
    /// (`h` and `v`, but for one whose blocks are shrunk less than the others').
    across: usize,
    down: usize,
    /// Blocks across and down that hold picture, for a scan of this component alone.
    bw: usize,
    bh: usize,
    /// Blocks across in the plane, which is padded to whole MCUs; and samples.
    pw: usize,
    stride: usize,
    /// The rows of samples that have been read and are still wanted, the first being row `base`.
    plane: Vec<u8>,
    base: usize,
    /// Progressive: every block's `n` × `n` lowest coefficients, kept until the last scan, and
    /// (where those are not all of them) which of its 64 have been said to be more than zero.
    coefs: Vec<i16>,
    said: Vec<u64>,
    pred: i32,
}

impl Comp {
    /// Where coefficient `at` of the 64 is among those kept, if it is.
    fn kept(&self, at: usize) -> Option<usize> {
        if at / 8 < self.n && at % 8 < self.n {
            Some(at / 8 * self.n + at % 8)
        } else {
            None
        }
    }

    /// Room for `rows` more rows of samples, all zero.
    fn grow(&mut self, rows: usize) -> Result<(), Error> {
        let n = self.plane.len() + rows * self.stride;
        self.plane.try_reserve_exact(n - self.plane.len()).map_err(|_| Error::Memory)?;
        self.plane.resize(n, 0);
        Ok(())
    }

    /// A block's samples into the plane: block `bx`, whose first row is row `y`.
    fn block(&mut self, data: &[i32; 64], bx: usize, y: usize) {
        let at = (y - self.base) * self.stride + bx * self.n;
        match self.n {
            8 => idct(data, &mut self.plane, at, self.stride),
            n => idct_small(n, data, &mut self.plane, at, self.stride),
        }
    }
}

/// The samples of every component to rows of pixels, as soon as all that a row
/// needs has been read. Each component is brought to the full size (smaller
/// ones stretched, sample centres aligned, as libjpeg's "fancy upsampling"
/// does), then the three to RGB.
struct Rows {
    sink: ops::Sink,
    w: usize,
    h: usize,
    hmax: usize,
    vmax: usize,
    rgb: bool,
    /// Each component's row, stretched; and the pixels.
    rows: Vec<Vec<u8>>,
    line: Vec<u8>,
    /// For each component, for each x: the left sample's index and the right one's weight in 16ths.
    xs: Vec<Vec<(u32, u32)>>,
    /// The next row.
    y: usize,
}

impl Rows {
    fn new(
        sink: ops::Sink,
        (w, h): (usize, usize),
        (hmax, vmax): (usize, usize),
        comps: &[Comp],
        rgb: bool,
    ) -> Result<Rows, Error> {
        let mut xs: Vec<Vec<(u32, u32)>> = Vec::new();
        let mut rows = Vec::new();
        for c in comps {
            let cw = (w * c.across).div_ceil(hmax);
            xs.push(
                (0..w)
                    .map(|x| {
                        // (x + ½) · across/hmax − ½, in 16ths, kept inside the samples.
                        let p = (((2 * x + 1) * c.across * 16) / (2 * hmax)).saturating_sub(8).min((cw - 1) * 16);
                        ((p / 16) as u32, (p % 16) as u32)
                    })
                    .collect(),
            );
            rows.push(bytes(w)?);
        }
        Ok(Rows { sink, w, h, hmax, vmax, rgb, rows, line: bytes(w * 4)?, xs, y: 0 })
    }

    /// The first row of `c` that row `y` draws on, the one after it, and the weight of that in 16ths.
    fn above(&self, c: &Comp, y: usize) -> (usize, usize, u32) {
        if c.across == self.hmax && c.down == self.vmax {
            return (y, y, 0);
        }
        let ch = (self.h * c.down).div_ceil(self.vmax);
        let p = (((2 * y + 1) * c.down * 16) / (2 * self.vmax)).saturating_sub(8).min((ch - 1) * 16);
        (p / 16, (p / 16 + 1).min(ch - 1), (p % 16) as u32)
    }

    /// Every row that can be made of what has been read; then the samples no later row needs go.
    fn advance(&mut self, comps: &mut [Comp]) {
        while self.y < self.h
            && comps.iter().all(|c| (self.above(c, self.y).1 - c.base) < c.plane.len() / c.stride.max(1))
        {
            self.row(comps);
            self.y += 1;
        }
        for c in comps.iter_mut() {
            let first = if self.y < self.h { self.above(c, self.y).0 } else { c.base };
            let gone = (first - c.base).min(c.plane.len() / c.stride.max(1));
            c.plane.drain(..gone * c.stride);
            c.base += gone;
        }
    }

    fn row(&mut self, comps: &[Comp]) {
        let (w, n) = (self.w, comps.len());
        for (i, c) in comps.iter().enumerate() {
            let (y0, y1, fy) = self.above(c, self.y);
            let top = &c.plane[(y0 - c.base) * c.stride..];
            let row = &mut self.rows[i];
            if c.across == self.hmax && c.down == self.vmax {
                row.copy_from_slice(&top[..w]);
                continue;
            }
            let cw = (w * c.across).div_ceil(self.hmax);
            let top = &top[..cw];
            let bottom = &c.plane[(y1 - c.base) * c.stride..][..cw];
            for (o, &(x0, fx)) in row.iter_mut().zip(&self.xs[i]) {
                let (a, b) = (x0 as usize, (x0 as usize + 1).min(cw - 1));
                let t = top[a] as u32 * (16 - fx) + top[b] as u32 * fx;
                let u = bottom[a] as u32 * (16 - fx) + bottom[b] as u32 * fx;
                *o = ((t * (16 - fy) + u * fy + 128) >> 8) as u8;
            }
        }
        let rows = &self.rows;
        for (x, o) in self.line.chunks_exact_mut(4).enumerate() {
            let px = if n == 1 {
                [rows[0][x]; 3]
            } else if self.rgb {
                [rows[0][x], rows[1][x], rows[2][x]]
            } else {
                let (l, cb, cr) = (rows[0][x] as i32, rows[1][x] as i32 - 128, rows[2][x] as i32 - 128);
                [
                    (l + ((91881 * cr + 32768) >> 16)).clamp(0, 255) as u8,
                    (l - ((22554 * cb + 46802 * cr + 32768) >> 16)).clamp(0, 255) as u8,
                    (l + ((116130 * cb + 32768) >> 16)).clamp(0, 255) as u8,
                ]
            };
            o[..3].copy_from_slice(&px);
            o[3] = 255;
        }
        self.sink.row(&self.line);
    }
}

/// A profile's pieces, put together in the order they number themselves.
fn joined(parts: &[(u8, &[u8])]) -> Option<Vec<u8>> {
    if parts.is_empty() {
        return None;
    }
    let mut whole = Vec::new();
    for n in 0..=255 {
        for p in parts.iter().filter(|p| p.0 == n) {
            whole.extend_from_slice(p.1);
        }
    }
    Some(whole)
}

/// What the segments before the picture say, without decoding it: its
/// width and height as stored, and its Exif block; the orientation and the
/// colour profile go in `meta`.
pub fn info<'a>(d: &'a [u8], meta: &mut Meta) -> Result<(usize, usize, Option<&'a [u8]>), Error> {
    let mut icc: Vec<(u8, &[u8])> = Vec::new();
    let (mut size, mut exif) = (None, None);
    let mut at = 2;
    while size.is_none() {
        while at + 1 < d.len() && !(d[at] == 0xff && d[at + 1] != 0 && d[at + 1] != 0xff) {
            at += 1;
        }
        let m = *d.get(at + 1).ok_or(Error::Short)?;
        at += 2;
        if matches!(m, 0xd0..=0xd9 | 0x01) {
            continue;
        }
        let len = d.get(at..at + 2).map(|b| (b[0] as usize) << 8 | b[1] as usize).ok_or(Error::Short)?;
        let body = d.get(at + 2..at + len).ok_or(Error::Short)?;
        at += len;
        match m {
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf if body.len() >= 5 => {
                size = Some(((body[3] as usize) << 8 | body[4] as usize, (body[1] as usize) << 8 | body[2] as usize));
            }
            0xe1 if body.starts_with(b"Exif\0\0") => {
                exif = Some(&body[6..]);
                meta.turn = super::tiff::orientation(&body[6..]).unwrap_or(1);
            }
            0xe2 if body.starts_with(b"ICC_PROFILE\0") && body.len() > 14 => icc.push((body[12], &body[14..])),
            0xda => return Err(Error::Damaged),
            _ => {}
        }
    }
    meta.icc = joined(&icc);
    let (w, h) = size.ok_or(Error::Damaged)?;
    Ok((w, h, exif))
}

/// A JPEG's width and height as stored, if that is what this is.
pub fn size(d: &[u8]) -> Option<(usize, usize)> {
    if !is(d) {
        return None;
    }
    info(d, &mut Meta::default()).ok().map(|r| (r.0, r.1))
}

/// The picture, upright.
pub fn decode(d: &[u8]) -> Result<Image, Error> {
    let mut meta = Meta::default();
    let im = decode_with(d, &mut meta)?;
    super::upright(im, meta.turn)
}

/// The picture as it is stored.
pub fn decode_with(d: &[u8], meta: &mut Meta) -> Result<Image, Error> {
    decode_as(d, &How::STORED, 1, meta)
}

/// The picture, with its Exif orientation and its colour profile (APP2
/// segments, in the order they number themselves) in `meta`; `other` is the
/// orientation of a file that gives none of its own. To `fit`, it is read at
/// the smallest of 1/8, 1/4, 1/2 and 1 of its size that is no smaller than
/// that, and resized from there. Baseline files whose one scan has every
/// component (all but a few) are decoded and handed on a row of blocks at a
/// time.
pub fn decode_as(d: &[u8], how: &How, other: u8, meta: &mut Meta) -> Result<Image, Error> {
    let mut icc: Vec<(u8, &[u8])> = Vec::new();
    let mut quant = [[0u16; 64]; 4];
    let mut dc: [Option<Huff>; 4] = [None, None, None, None];
    let mut ac: [Option<Huff>; 4] = [None, None, None, None];
    let mut comps: Vec<Comp> = Vec::new();
    let (mut w, mut h, mut hmax, mut vmax) = (0, 0, 1, 1);
    let mut progressive = false;
    let mut restart = 0usize;
    let mut turn = 1;
    // Samples a block's side is read as, of 8; and once all is known that the first row needs, where they go.
    let mut scale = 8;
    let mut rows: Option<Rows> = None;
    let mut adobe: Option<u8> = None;
    let mut at = 2;
    loop {
        // The next marker: 0xFF, then a byte that is neither 0x00 nor 0xFF.
        while at + 1 < d.len() && !(d[at] == 0xff && d[at + 1] != 0 && d[at + 1] != 0xff) {
            at += 1;
        }
        let Some(&m) = d.get(at + 1) else { break };
        at += 2;
        if m == 0xd9 {
            break;
        }
        if matches!(m, 0xd0..=0xd8 | 0x01) {
            continue;
        }
        let len = d.get(at..at + 2).map(|b| (b[0] as usize) << 8 | b[1] as usize).ok_or(Error::Short)?;
        let body = d.get(at + 2..at + len).ok_or(Error::Short)?;
        at += len;
        match m {
            0xdb => {
                let mut b = body;
                while !b.is_empty() {
                    let (wide, t) = (b[0] >> 4, (b[0] & 15) as usize);
                    let n = if wide == 0 { 64 } else { 128 };
                    if t > 3 || b.len() < 1 + n {
                        return Err(Error::Damaged);
                    }
                    for k in 0..64 {
                        quant[t][k] =
                            if wide == 0 { b[1 + k] as u16 } else { (b[1 + 2 * k] as u16) << 8 | b[2 + 2 * k] as u16 };
                    }
                    b = &b[1 + n..];
                }
            }
            0xc4 => {
                let mut b = body;
                while !b.is_empty() {
                    if b.len() < 17 {
                        return Err(Error::Damaged);
                    }
                    let (class, t) = (b[0] >> 4, (b[0] & 15) as usize);
                    let n: usize = b[1..17].iter().map(|&c| c as usize).sum();
                    if t > 3 || class > 1 || n > 256 || b.len() < 17 + n {
                        return Err(Error::Damaged);
                    }
                    let table = Some(Huff::new(&b[1..17], &b[17..17 + n])?);
                    if class == 0 {
                        dc[t] = table;
                    } else {
                        ac[t] = table;
                    }
                    b = &b[17 + n..];
                }
            }
            0xc0..=0xc2 => {
                if body.len() < 6 || !comps.is_empty() {
                    return Err(Error::Damaged);
                }
                if body[0] != 8 {
                    return Err(Error::Unsupported);
                }
                progressive = m == 0xc2;
                h = (body[1] as usize) << 8 | body[2] as usize;
                w = (body[3] as usize) << 8 | body[4] as usize;
                sized(w, h)?;
                let n = body[5] as usize;
                if n == 4 {
                    return Err(Error::Unsupported);
                }
                if (n != 1 && n != 3) || body.len() < 6 + 3 * n {
                    return Err(Error::Damaged);
                }
                for c in body[6..6 + 3 * n].chunks_exact(3) {
                    let (ch, cv, tq) = ((c[1] >> 4) as usize, (c[1] & 15) as usize, c[2] as usize);
                    if !(1..=4).contains(&ch) || !(1..=4).contains(&cv) || tq > 3 {
                        return Err(Error::Damaged);
                    }
                    comps.push(Comp { id: c[0], h: ch, v: cv, tq, ..Comp::default() });
                    (hmax, vmax) = (hmax.max(ch), vmax.max(cv));
                }
                if how.fit > 0 {
                    while scale > 1 && w.max(h) * scale / 2 >= how.fit * 8 {
                        scale /= 2;
                    }
                }
                let (mx, my) = (w.div_ceil(8 * hmax), h.div_ceil(8 * vmax));
                for c in &mut comps {
                    // A component with half the samples each way is shrunk half as much.
                    let more = if hmax == 2 * c.h && vmax == 2 * c.v && scale < 8 { 2 } else { 1 };
                    (c.n, c.across, c.down) = (scale * more, c.h * more, c.v * more);
                    c.bw = (w * c.h).div_ceil(hmax).div_ceil(8);
                    c.bh = (h * c.v).div_ceil(vmax).div_ceil(8);
                    c.pw = mx * c.h;
                    c.stride = c.pw * c.n;
                    if progressive {
                        let blocks = c.pw * my * c.v;
                        let n = blocks * c.n * c.n;
                        c.coefs.try_reserve_exact(n).map_err(|_| Error::Memory)?;
                        c.coefs.resize(n, 0);
                        if c.n < 8 {
                            c.said.try_reserve_exact(blocks).map_err(|_| Error::Memory)?;
                            c.said.resize(blocks, 0);
                        }
                    }
                }
            }
            0xc3 | 0xc5..=0xcf => return Err(Error::Unsupported),
            0xdd => restart = body.get(..2).map(|b| (b[0] as usize) << 8 | b[1] as usize).ok_or(Error::Damaged)?,
            0xe1 => turn = body.strip_prefix(b"Exif\0\0").and_then(super::tiff::orientation).unwrap_or(turn),
            0xe2 if body.starts_with(b"ICC_PROFILE\0") && body.len() > 14 => icc.push((body[12], &body[14..])),
            0xee if body.starts_with(b"Adobe") && body.len() >= 12 => adobe = Some(body[11]),
            0xda => {
                let n = *body.first().ok_or(Error::Damaged)? as usize;
                if comps.is_empty() || n == 0 || n > comps.len() || body.len() < 4 + 2 * n {
                    return Err(Error::Damaged);
                }
                // Which components, and which tables each uses.
                let mut which = Vec::new();
                for s in body[1..1 + 2 * n].chunks_exact(2) {
                    let i = comps.iter().position(|c| c.id == s[0]).ok_or(Error::Damaged)?;
                    which.push((i, (s[1] >> 4) as usize & 3, (s[1] & 15) as usize & 3));
                }
                let (ss, se) = (body[1 + 2 * n] as usize, body[2 + 2 * n] as usize);
                let (ah, al) = (body[3 + 2 * n] >> 4, (body[3 + 2 * n] & 15) as u32);
                if progressive && (ss > se || se > 63 || (ss == 0 && se != 0) || (ss > 0 && n != 1) || al > 13) {
                    return Err(Error::Damaged);
                }
                let mut r = Bits { d, at, acc: 0, n: 0, marker: None };
                for c in &mut comps {
                    c.pred = 0;
                }
                let mut eobrun = 0u32;
                // A scan of one component walks its own blocks; a scan of
                // several walks MCUs, each holding h × v blocks of each.
                let (units, across) = if n == 1 {
                    let c = &comps[which[0].0];
                    (c.bw * c.bh, c.bw)
                } else {
                    (w.div_ceil(8 * hmax) * h.div_ceil(8 * vmax), w.div_ceil(8 * hmax))
                };
                // One scan of everything: each row of it goes on as it is done. Else (a baseline
                // file with a scan for each component) the planes are whole.
                let flows = !progressive && n == comps.len() && comps[0].plane.is_empty();
                if flows {
                    rows = Some(begin(&comps, (w, h), (hmax, vmax), scale, how, turn_of(turn, other), adobe)?);
                    // (What a row cannot use yet, the row of blocks after it, and no more.)
                    for c in &mut comps {
                        let most = 3 * if n == 1 { 1 } else { c.v } * c.n * c.stride;
                        c.plane.try_reserve_exact(most).map_err(|_| Error::Memory)?;
                    }
                } else if !progressive {
                    let my = h.div_ceil(8 * vmax);
                    for c in comps.iter_mut().filter(|c| c.plane.is_empty()) {
                        c.grow(my * c.v * c.n)?;
                    }
                }
                let mut left = restart;
                'scan: for u in 0..units {
                    if flows && u % across == 0 {
                        if let Some(rows) = &mut rows {
                            rows.advance(&mut comps);
                        }
                        for c in &mut comps {
                            c.grow(if n == 1 { 1 } else { c.v } * c.n)?;
                        }
                    }
                    for &(ci, td, ta) in &which {
                        let (bh, bv) = if n == 1 { (1, 1) } else { (comps[ci].h, comps[ci].v) };
                        for b in 0..bh * bv {
                            let c = &mut comps[ci];
                            let bx = if n == 1 { u % across } else { (u % across) * bh + b % bh };
                            let by = if n == 1 { u / across } else { (u / across) * bv + b / bh };
                            let q = &quant[c.tq];
                            if !progressive {
                                let (hd, ha) =
                                    (dc[td].as_ref().ok_or(Error::Damaged)?, ac[ta].as_ref().ok_or(Error::Damaged)?);
                                let mut data = [0i32; 64];
                                let t = r.symbol(hd)? as u32;
                                if t > 16 {
                                    return Err(Error::Damaged);
                                }
                                c.pred = c.pred.wrapping_add(r.value(t));
                                data[0] = c.pred.wrapping_mul(q[0] as i32);
                                let mut k = 1;
                                while k < 64 {
                                    let rs = r.symbol(ha)?;
                                    let (run, size) = ((rs >> 4) as usize, (rs & 15) as u32);
                                    if size == 0 {
                                        if rs != 0xf0 {
                                            break;
                                        }
                                        k += 16;
                                    } else {
                                        k += run;
                                        if k > 63 {
                                            return Err(Error::Damaged);
                                        }
                                        data[ZIG[k] as usize] = r.value(size).wrapping_mul(q[k] as i32);
                                        k += 1;
                                    }
                                }
                                c.block(&data, bx, by * c.n);
                                continue;
                            }
                            let nn = c.n;
                            let bi = by * c.pw + bx;
                            let block = &mut c.coefs[bi * nn * nn..][..nn * nn];
                            let mut none = 0;
                            let said = c.said.get_mut(bi).unwrap_or(&mut none);
                            // Where the `k`th coefficient is kept, if it is.
                            let kept = |k: usize| {
                                let at = ZIG[k] as usize;
                                if at / 8 < nn && at % 8 < nn {
                                    Some(at / 8 * nn + at % 8)
                                } else {
                                    None
                                }
                            };
                            if ss == 0 {
                                // DC: the first scan has the value, later ones a bit each.
                                if ah == 0 {
                                    let t = r.symbol(dc[td].as_ref().ok_or(Error::Damaged)?)? as u32;
                                    if t > 16 {
                                        return Err(Error::Damaged);
                                    }
                                    c.pred = c.pred.wrapping_add(r.value(t));
                                    block[0] = (c.pred << al) as i16;
                                } else if r.take(1) == 1 {
                                    block[0] |= 1 << al;
                                }
                                continue;
                            }
                            let ha = ac[ta].as_ref().ok_or(Error::Damaged)?;
                            if ah == 0 {
                                // AC, first pass over this band of coefficients.
                                if eobrun > 0 {
                                    eobrun -= 1;
                                    continue;
                                }
                                let mut k = ss;
                                while k <= se {
                                    let rs = r.symbol(ha)?;
                                    let (run, size) = ((rs >> 4) as usize, (rs & 15) as u32);
                                    if size == 0 {
                                        if run < 15 {
                                            eobrun = (1 << run) - 1 + r.take(run as u32);
                                            break;
                                        }
                                        k += 16;
                                    } else {
                                        k += run;
                                        if k > 63 {
                                            return Err(Error::Damaged);
                                        }
                                        let v = (r.value(size) << al) as i16;
                                        if let Some(at) = kept(k) {
                                            block[at] = v;
                                        }
                                        *said |= 1 << k;
                                        k += 1;
                                    }
                                }
                                continue;
                            }
                            // AC, a refining pass: one more bit for every
                            // coefficient already non-zero, and new ones of ±1.
                            let bit = 1i16 << al;
                            let refine = |r: &mut Bits, p: &mut i16| {
                                if r.take(1) == 1 && *p & bit == 0 {
                                    *p = p.wrapping_add(if *p > 0 { bit } else { -bit });
                                }
                            };
                            // (One that is not kept has its bit read all the same.)
                            let mut dropped = 0;
                            if eobrun > 0 {
                                eobrun -= 1;
                                for k in ss..=se {
                                    match kept(k) {
                                        Some(at) if block[at] != 0 => refine(&mut r, &mut block[at]),
                                        None if *said >> k & 1 == 1 => refine(&mut r, &mut dropped),
                                        _ => {}
                                    }
                                }
                                continue;
                            }
                            let mut k = ss;
                            while k <= se {
                                let rs = r.symbol(ha)?;
                                let (mut run, size) = ((rs >> 4) as usize, rs & 15);
                                let mut new = 0;
                                if size == 0 {
                                    if run < 15 {
                                        eobrun = (1 << run) - 1 + r.take(run as u32);
                                        // The rest of the block is refinement only.
                                        run = 64;
                                    }
                                } else if size == 1 {
                                    new = if r.take(1) == 1 { bit } else { -bit };
                                } else {
                                    return Err(Error::Damaged);
                                }
                                while k <= se {
                                    let at = kept(k);
                                    let here = match at {
                                        Some(at) => block[at] != 0,
                                        None => *said >> k & 1 == 1,
                                    };
                                    k += 1;
                                    if here {
                                        refine(&mut r, at.map_or(&mut dropped, |at| &mut block[at]));
                                    } else if run == 0 {
                                        if let Some(at) = at {
                                            block[at] = new;
                                        }
                                        if new != 0 {
                                            *said |= 1 << (k - 1);
                                        }
                                        break;
                                    } else {
                                        run -= 1;
                                    }
                                }
                            }
                        }
                    }
                    // A restart marker every `restart` units: the bits start
                    // on a byte again and the predictions from zero.
                    if restart > 0 {
                        left -= 1;
                        if left == 0 && u + 1 < units {
                            r.n = 0;
                            r.acc = 0;
                            r.fill();
                            match r.marker {
                                Some((0xd0..=0xd7, _)) => {
                                    r.marker = None;
                                    r.acc = 0;
                                    r.n = 0;
                                }
                                _ => break 'scan,
                            }
                            for c in &mut comps {
                                c.pred = 0;
                            }
                            eobrun = 0;
                            left = restart;
                        }
                    }
                }
                at = r.marker.map(|m| m.1).unwrap_or(r.at);
                if flows {
                    break;
                }
            }
            _ => {}
        }
    }
    if comps.is_empty() {
        return Err(Error::Short);
    }
    let mut rows = match rows {
        Some(rows) => rows,
        None => begin(&comps, (w, h), (hmax, vmax), scale, how, turn_of(turn, other), adobe)?,
    };
    // Progressive: the coefficients are all there now, a row of blocks at a time. And whatever
    // rows the file stopped short of are there too, as zeros.
    let mcus = h.div_ceil(8 * vmax);
    let mut data = [0i32; 64];
    for v in 0..mcus {
        rows.advance(&mut comps);
        for c in &mut comps {
            let end = (v + 1) * c.v * c.n;
            let have = c.base + c.plane.len() / c.stride.max(1);
            if have >= end {
                continue;
            }
            c.grow(end - have)?;
            if progressive {
                let (q, nn) = (&quant[c.tq], c.n);
                for b in v * c.v * c.pw..(v + 1) * c.v * c.pw {
                    for k in 0..64 {
                        let at = ZIG[k] as usize;
                        data[at] = match c.kept(at) {
                            Some(i) => (c.coefs[b * nn * nn + i] as i32).wrapping_mul(q[k] as i32),
                            None => 0,
                        };
                    }
                    c.block(&data, b % c.pw, b / c.pw * nn);
                }
            }
        }
    }
    rows.advance(&mut comps);
    meta.turn = turn_of(turn, other);
    meta.icc = joined(&icc);
    Ok(rows.sink.done())
}

/// The file's own orientation, or the `other` if it has none.
fn turn_of(turn: u8, other: u8) -> u8 {
    if turn <= 1 {
        other
    } else {
        turn
    }
}

/// Where the rows of a picture of `size`, read at `scale` eighths, go.
fn begin(
    comps: &[Comp],
    (w, h): (usize, usize),
    most: (usize, usize),
    scale: usize,
    how: &How,
    turn: u8,
    adobe: Option<u8>,
) -> Result<Rows, Error> {
    let rgb =
        comps.len() == 3 && (adobe == Some(0) || (comps[0].id == b'R' && comps[1].id == b'G' && comps[2].id == b'B'));
    let small = ((w * scale).div_ceil(8), (h * scale).div_ceil(8));
    let span = (w as f32 * scale as f32 / 8.0, h as f32 * scale as f32 / 8.0);
    let sink = ops::Sink::scaled(small, span, (w, h), false, how.fit, how.turn(turn))?;
    Rows::new(sink, small, most, comps, rgb)
}

// ---- encoding ----

const LUMA: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51,
    87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101,
    72, 92, 95, 98, 112, 100, 103, 99,
];
const CHROMA: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99,
];

/// The forward DCT of one block in place (the AAN method, as in libjpeg's
/// `jfdctflt`). Each output is scaled by `AAN[row] * AAN[col] * 8`.
pub fn fdct(d: &mut [f32; 64]) {
    #[inline(always)]
    fn pass(v: [f32; 8]) -> [f32; 8] {
        let (t0, t7, t1, t6) = (v[0] + v[7], v[0] - v[7], v[1] + v[6], v[1] - v[6]);
        let (t2, t5, t3, t4) = (v[2] + v[5], v[2] - v[5], v[3] + v[4], v[3] - v[4]);
        let (t10, t13, t11, t12) = (t0 + t3, t0 - t3, t1 + t2, t1 - t2);
        let z1 = (t12 + t13) * 0.707_106_77;
        let (a, b, c) = (t4 + t5, t5 + t6, t6 + t7);
        let z5 = (a - c) * 0.382_683_43;
        let z2 = 0.541_196_1 * a + z5;
        let z4 = 1.306_563 * c + z5;
        let z3 = b * 0.707_106_77;
        let (z11, z13) = (t7 + z3, t7 - z3);
        [t10 + t11, z11 + z4, t13 + z1, z13 - z2, t10 - t11, z13 + z2, t13 - z1, z11 - z4]
    }
    for r in 0..8 {
        let o = pass([
            d[r * 8],
            d[r * 8 + 1],
            d[r * 8 + 2],
            d[r * 8 + 3],
            d[r * 8 + 4],
            d[r * 8 + 5],
            d[r * 8 + 6],
            d[r * 8 + 7],
        ]);
        d[r * 8..r * 8 + 8].copy_from_slice(&o);
    }
    for c in 0..8 {
        let o = pass([d[c], d[c + 8], d[c + 16], d[c + 24], d[c + 32], d[c + 40], d[c + 48], d[c + 56]]);
        for (r, v) in o.iter().enumerate() {
            d[c + 8 * r] = *v;
        }
    }
}
pub const AAN: [f32; 8] = [1.0, 1.387_039_8, 1.306_563, 1.175_875_6, 1.0, 0.785_694_96, 0.541_196_1, 0.275_899_38];

struct Out {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Out {
    fn put(&mut self, v: u32, n: u32) {
        if n == 0 {
            return;
        }
        self.acc |= (v & ((1 << n) - 1)) << (32 - self.n - n);
        self.n += n;
        while self.n >= 8 {
            let b = (self.acc >> 24) as u8;
            self.out.push(b);
            if b == 0xff {
                self.out.push(0);
            }
            self.acc <<= 8;
            self.n -= 8;
        }
    }
    fn segment(&mut self, marker: u8, body: &[u8]) {
        self.out.extend([0xff, marker]);
        self.out.extend(((body.len() + 2) as u16).to_be_bytes());
        self.out.extend(body);
    }
}

/// How many bits `v` needs, and those bits as JPEG stores a signed value.
fn sized_bits(v: i32) -> (u32, u32) {
    let n = 32 - v.unsigned_abs().leading_zeros();
    (n, if v < 0 { (v - 1) as u32 } else { v as u32 })
}

/// A Huffman table for `freq`: how many codes of each length, the values in
/// code order, and each value's (code, length). No code is all ones, which
/// JPEG forbids: a stand-in symbol takes a code and is then left out.
fn table(freq: &[u32; 256]) -> ([u8; 16], Vec<u8>, Vec<(u32, u32)>) {
    let mut f = [0u32; 257];
    f[..256].copy_from_slice(freq);
    f[256] = 1;
    let lens = flate::lengths(&f, 16);
    let mut counts = [0u8; 16];
    let mut vals = Vec::new();
    let mut codes = vec![(0, 0); 256];
    let mut code = 0;
    for len in 1..=16 {
        for s in 0..256 {
            if lens[s] as usize == len {
                counts[len - 1] += 1;
                vals.push(s as u8);
                codes[s] = (code, len as u32);
                code += 1;
            }
        }
        code <<= 1;
    }
    (counts, vals, codes)
}

/// Baseline YCbCr at `quality` 1..=100; colour at half resolution below 90,
/// full from there up. Transparent pixels are laid over white.
pub fn encode(im: &Image, quality: u32) -> Result<Vec<u8>, Error> {
    encode_with(im, quality, None)
}

/// The same, with a colour profile in APP2 segments.
pub fn encode_with(im: &Image, quality: u32, icc: Option<&[u8]>) -> Result<Vec<u8>, Error> {
    let quality = quality.clamp(1, 100);
    let scale = if quality < 50 { 5000 / quality } else { 200 - 2 * quality };
    let mut quant = [[0u8; 64]; 2];
    // What a coefficient is multiplied by to quantise it, in zigzag order.
    let mut recip = [[0f32; 64]; 2];
    for t in 0..2 {
        for k in 0..64 {
            let at = ZIG[k] as usize;
            let q = (([LUMA, CHROMA][t][at] as u32 * scale + 50) / 100).clamp(1, 255);
            quant[t][k] = q as u8;
            recip[t][k] = 1.0 / (q as f32 * AAN[at / 8] * AAN[at % 8] * 8.0);
        }
    }
    let sub = if quality < 90 { 2 } else { 1 };
    let mcu = 8 * sub;
    let (mx, my) = (im.w.div_ceil(mcu), im.h.div_ceil(mcu));
    let per = sub * sub + 2;
    let mut coefs: Vec<i16> = Vec::new();
    coefs.try_reserve_exact(mx * my * per * 64).map_err(|_| Error::Memory)?;

    // Pass one: every block's quantised coefficients, in zigzag order.
    let mut ycc = [[0f32; 256]; 3];
    for v in 0..my {
        for u in 0..mx {
            for y in 0..mcu {
                let row = (v * mcu + y).min(im.h - 1) * im.w;
                for x in 0..mcu {
                    let p = &im.data[(row + (u * mcu + x).min(im.w - 1)) * 4..][..4];
                    // Over white.
                    let a = p[3] as f32 / 255.0;
                    let (r, g, b) = (
                        255.0 + (p[0] as f32 - 255.0) * a,
                        255.0 + (p[1] as f32 - 255.0) * a,
                        255.0 + (p[2] as f32 - 255.0) * a,
                    );
                    let i = y * mcu + x;
                    ycc[0][i] = 0.299 * r + 0.587 * g + 0.114 * b - 128.0;
                    ycc[1][i] = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
                    ycc[2][i] = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
                }
            }
            let block = |d: &mut [f32; 64], t: usize, coefs: &mut Vec<i16>| {
                fdct(d);
                for k in 0..64 {
                    let v = d[ZIG[k] as usize] * recip[t][k];
                    coefs.push((v + if v < 0.0 { -0.5 } else { 0.5 }) as i16);
                }
            };
            let mut d = [0f32; 64];
            for b in 0..sub * sub {
                let (bx, by) = (b % sub * 8, b / sub * 8);
                for i in 0..64 {
                    d[i] = ycc[0][(by + i / 8) * mcu + bx + i % 8];
                }
                block(&mut d, 0, &mut coefs);
            }
            for c in 1..3 {
                for i in 0..64 {
                    let (x, y) = (i % 8 * sub, i / 8 * sub);
                    let mut s = 0.0;
                    for j in 0..sub * sub {
                        s += ycc[c][(y + j / sub) * mcu + x + j % sub];
                    }
                    d[i] = s / (sub * sub) as f32;
                }
                block(&mut d, 1, &mut coefs);
            }
        }
    }

    // Every symbol the picture needs, in order: counted first to build the
    // tables, then written with them. Tables: 0 DC luma, 1 AC luma, 2 DC
    // chroma, 3 AC chroma.
    let walk = |emit: &mut dyn FnMut(usize, u8, u32, u32)| {
        let mut pred = [0i32; 3];
        for (i, b) in coefs.chunks_exact(64).enumerate() {
            let c = (i % per).saturating_sub(sub * sub - 1);
            let t = if c == 0 { 0 } else { 2 };
            let (n, bits) = sized_bits(b[0] as i32 - pred[c]);
            pred[c] = b[0] as i32;
            emit(t, n as u8, bits, n);
            let last = (1..64).rev().find(|&k| b[k] != 0).unwrap_or(0);
            let mut run = 0;
            for &v in &b[1..=last] {
                if v == 0 {
                    run += 1;
                    continue;
                }
                while run > 15 {
                    emit(t + 1, 0xf0, 0, 0);
                    run -= 16;
                }
                let (n, bits) = sized_bits(v as i32);
                emit(t + 1, (run << 4) as u8 | n as u8, bits, n);
                run = 0;
            }
            if last < 63 {
                emit(t + 1, 0, 0, 0);
            }
        }
    };
    let mut freq = [[0u32; 256]; 4];
    walk(&mut |t, s, _, _| freq[t][s as usize] += 1);
    let tables: Vec<_> = freq.iter().map(table).collect();

    let mut o = Out { out: Vec::new(), acc: 0, n: 0 };
    o.out.try_reserve(coefs.len() / 4 + 1024).map_err(|_| Error::Memory)?;
    o.out.extend([0xff, 0xd8]);
    o.segment(0xe0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    if let Some(icc) = icc {
        // In pieces that fit a segment, each saying which it is and of how many.
        let parts = icc.chunks(65519);
        let n = parts.len() as u8;
        for (i, part) in parts.enumerate() {
            let mut b = b"ICC_PROFILE\0".to_vec();
            b.extend([i as u8 + 1, n]);
            b.extend(part);
            o.segment(0xe2, &b);
        }
    }
    for t in 0..2 {
        let mut b = vec![t as u8];
        b.extend(quant[t]);
        o.segment(0xdb, &b);
    }
    let s = (sub as u8) << 4 | sub as u8;
    let (hi, wi) = ((im.h as u16).to_be_bytes(), (im.w as u16).to_be_bytes());
    o.segment(0xc0, &[8, hi[0], hi[1], wi[0], wi[1], 3, 1, s, 0, 2, 0x11, 1, 3, 0x11, 1]);
    for (t, (counts, vals, _)) in tables.iter().enumerate() {
        let mut b = vec![(((t % 2) << 4) | (t / 2)) as u8];
        b.extend(counts);
        b.extend(vals);
        o.segment(0xc4, &b);
    }
    o.segment(0xda, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
    walk(&mut |t, s, bits, n| {
        let (code, len) = tables[t].2[s as usize];
        o.put(code, len);
        o.put(bits, n);
    });
    // Whatever is left of the last byte is filled with ones.
    if o.n > 0 {
        let pad = 8 - o.n;
        o.put((1 << pad) - 1, pad);
    }
    o.out.extend([0xff, 0xd9]);
    Ok(o.out)
}
