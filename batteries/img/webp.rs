//! WebP, the lossless kind (VP8L), read only: every transform (predictor,
//! cross-colour, subtract-green, colour indexing), the colour cache, and
//! prefix codes chosen by place. The lossy kind (VP8) is a video codec's key
//! frame and is not read here, nor is a moving WebP.

use super::{bytes, ops, sized, tiff, Error, How, Image, Meta};
use alloc::vec;
use alloc::vec::Vec;

pub fn is(d: &[u8]) -> bool {
    d.len() >= 16 && d.starts_with(b"RIFF") && &d[8..12] == b"WEBP"
}

/// What the container holds.
#[derive(Default)]
pub struct Parts<'a> {
    pub w: usize,
    pub h: usize,
    pub alpha: bool,
    pub lossless: Option<&'a [u8]>,
    pub lossy: bool,
    pub moving: bool,
    pub icc: Option<&'a [u8]>,
    pub exif: Option<&'a [u8]>,
}

/// The chunks of the file: a four-letter name, a length, and the bytes (padded to an even count).
pub fn parts(d: &[u8]) -> Result<Parts<'_>, Error> {
    let mut p = Parts::default();
    let mut at = 12;
    while at + 8 <= d.len() {
        let len = u32::from_le_bytes([d[at + 4], d[at + 5], d[at + 6], d[at + 7]]) as usize;
        let body = d.get(at + 8..at + 8 + len).ok_or(Error::Short)?;
        let le24 = |o: usize| body.get(o..o + 3).map(|b| b[0] as usize | (b[1] as usize) << 8 | (b[2] as usize) << 16);
        match &d[at..at + 4] {
            b"VP8X" => {
                (p.w, p.h) = (le24(4).ok_or(Error::Short)? + 1, le24(7).ok_or(Error::Short)? + 1);
                p.alpha = body[0] & 0x10 != 0;
                p.moving = body[0] & 2 != 0;
            }
            b"VP8L" if body.len() >= 5 && body[0] == 0x2f => {
                p.lossless = Some(body);
                if p.w == 0 {
                    let v = u32::from_le_bytes([body[1], body[2], body[3], body[4]]);
                    (p.w, p.h) = ((v & 0x3fff) as usize + 1, ((v >> 14) & 0x3fff) as usize + 1);
                    p.alpha = v & (1 << 28) != 0;
                }
            }
            // A key frame: three bytes, a start code, then 14 bits each of width and height.
            b"VP8 " => {
                p.lossy = true;
                if p.w == 0 && body.len() >= 10 && body[3..6] == [0x9d, 0x01, 0x2a] {
                    p.w = (body[6] as usize | (body[7] as usize) << 8) & 0x3fff;
                    p.h = (body[8] as usize | (body[9] as usize) << 8) & 0x3fff;
                }
            }
            b"ICCP" if body.len() >= 128 => p.icc = Some(body),
            b"EXIF" => p.exif = Some(body.strip_prefix(b"Exif\0\0").unwrap_or(body)),
            _ => {}
        }
        at += 8 + len + len % 2;
    }
    Ok(p)
}

pub fn decode_as(d: &[u8], how: &How, meta: &mut Meta) -> Result<Image, Error> {
    let p = parts(d)?;
    let data = p.lossless.filter(|_| !p.moving).ok_or(Error::Unsupported)?;
    meta.icc = p.icc.map(|i| i.to_vec());
    meta.turn = p.exif.and_then(tiff::orientation).unwrap_or(1);
    let mut b = Bits { d: &data[1..], at: 0, acc: 0, n: 0 };
    let (w, h) = (b.take(14) as usize + 1, b.take(14) as usize + 1);
    b.take(1);
    if b.take(3) != 0 {
        return Err(Error::Damaged);
    }
    sized(w, h)?;
    let argb = stream(&mut b, w, h, true)?;
    let mut sink = ops::Sink::new(w, h, false, how.fit, how.turn(meta.turn))?;
    let mut line = bytes(w * 4)?;
    for row in argb.chunks_exact(w) {
        for (o, &c) in line.chunks_exact_mut(4).zip(row) {
            o.copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]);
        }
        sink.row(&line);
    }
    Ok(sink.done())
}

/// The file's bits, lowest first. Past the end they are zeros.
struct Bits<'a> {
    d: &'a [u8],
    at: usize,
    acc: u64,
    n: u32,
}

impl Bits<'_> {
    #[inline]
    fn fill(&mut self) {
        while self.n <= 56 {
            self.acc |= (self.d.get(self.at).copied().unwrap_or(0) as u64) << self.n;
            self.at += 1;
            self.n += 8;
        }
    }

    #[inline]
    fn take(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if self.n < n {
            self.fill();
        }
        let v = (self.acc & ((1u64 << n) - 1)) as u32;
        self.acc >>= n;
        self.n -= n;
        v
    }

    fn over(&self) -> bool {
        self.at > self.d.len() + 8
    }
}

/// A prefix code: symbols by the first 8 bits of their codes where those
/// are enough, and counts by length for the longer ones.
struct Code {
    /// (symbol, length) for each 8 bits that might come next; length 0 where the code is longer.
    quick: Vec<(u16, u8)>,
    count: [u16; 16],
    symbols: Vec<u16>,
    /// The one symbol of a code with no bits.
    only: Option<u16>,
}

impl Code {
    fn new(lengths: &[u8]) -> Result<Code, Error> {
        let mut c = Code { quick: Vec::new(), count: [0; 16], symbols: Vec::new(), only: None };
        for &l in lengths {
            c.count[l as usize] += 1;
        }
        let used = lengths.len() - c.count[0] as usize;
        c.count[0] = 0;
        if used == 0 {
            c.only = Some(0);
            return Ok(c);
        }
        if used == 1 {
            c.only = lengths.iter().position(|&l| l != 0).map(|s| s as u16);
            return Ok(c);
        }
        // The lengths must make a whole code: no more, no fewer.
        let mut left = 1i32;
        for len in 1..16 {
            left = (left << 1) - c.count[len] as i32;
            if left < 0 {
                return Err(Error::Damaged);
            }
        }
        if left != 0 {
            return Err(Error::Damaged);
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + c.count[len];
        }
        c.symbols = vec![0; used];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                c.symbols[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        // Codes are numbered in order of length, then symbol; their bits arrive highest first.
        c.quick = vec![(0, 0); 256];
        let (mut code, mut index) = (0u32, 0usize);
        for len in 1..=8u32 {
            for _ in 0..c.count[len as usize] {
                let turned = (code.reverse_bits() >> (32 - len)) as usize;
                for k in (turned..256).step_by(1 << len) {
                    c.quick[k] = (c.symbols[index], len as u8);
                }
                code += 1;
                index += 1;
            }
            code <<= 1;
        }
        Ok(c)
    }

    #[inline]
    fn read(&self, b: &mut Bits) -> u16 {
        if let Some(s) = self.only {
            return s;
        }
        if b.n < 16 {
            b.fill();
        }
        let (s, len) = self.quick[(b.acc & 255) as usize];
        if len != 0 {
            b.acc >>= len;
            b.n -= len as u32;
            return s;
        }
        self.long(b)
    }

    /// A code longer than 8 bits, a bit at a time.
    #[inline(never)]
    fn long(&self, b: &mut Bits) -> u16 {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= (b.acc & 1) as i32;
            b.acc >>= 1;
            b.n -= 1;
            let count = self.count[len] as i32;
            if code - count < first {
                return self.symbols[(index + code - first) as usize];
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        0
    }
}

/// A prefix code as the file writes it: one or two symbols outright, or
/// every symbol's length, themselves coded.
fn code(b: &mut Bits, alphabet: usize) -> Result<Code, Error> {
    let mut lengths = vec![0u8; alphabet];
    if b.take(1) == 1 {
        let two = b.take(1) == 1;
        let wide = b.take(1) == 1;
        let first = b.take(if wide { 8 } else { 1 }) as usize;
        *lengths.get_mut(first).ok_or(Error::Damaged)? = 1;
        if two {
            *lengths.get_mut(b.take(8) as usize).ok_or(Error::Damaged)? = 1;
        }
        return Code::new(&lengths);
    }
    const ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let mut meta = [0u8; 19];
    for &o in ORDER.iter().take(4 + b.take(4) as usize) {
        meta[o] = b.take(3) as u8;
    }
    let meta = Code::new(&meta)?;
    // How many length symbols follow, if not one for every symbol.
    let mut left = if b.take(1) == 1 {
        let bits = 2 + 2 * b.take(3);
        2 + b.take(bits) as usize
    } else {
        alphabet
    };
    let (mut at, mut last) = (0, 8u8);
    while at < alphabet && left > 0 {
        left -= 1;
        let s = meta.read(b);
        let (n, v) = match s {
            0..=15 => {
                if s != 0 {
                    last = s as u8;
                }
                (1, s as u8)
            }
            16 => (3 + b.take(2) as usize, last),
            17 => (3 + b.take(3) as usize, 0),
            _ => (11 + b.take(7) as usize, 0),
        };
        if at + n > alphabet || b.over() {
            return Err(Error::Damaged);
        }
        lengths[at..at + n].fill(v);
        at += n;
    }
    Code::new(&lengths)
}

/// A length or a distance: small ones as they are, larger ones a range and bits within it.
#[inline]
fn spread(b: &mut Bits, symbol: u32) -> usize {
    if symbol < 4 {
        return symbol as usize + 1;
    }
    let extra = (symbol - 2) >> 1;
    let offset = (2 + (symbol & 1)) << extra;
    (offset + b.take(extra)) as usize + 1
}

/// The nearest 120 places a copy may come from, nearest first: (across, up).
const NEAR: [(i8, i8); 120] = [
    (0, 1),
    (1, 0),
    (1, 1),
    (-1, 1),
    (0, 2),
    (2, 0),
    (1, 2),
    (-1, 2),
    (2, 1),
    (-2, 1),
    (2, 2),
    (-2, 2),
    (0, 3),
    (3, 0),
    (1, 3),
    (-1, 3),
    (3, 1),
    (-3, 1),
    (2, 3),
    (-2, 3),
    (3, 2),
    (-3, 2),
    (0, 4),
    (4, 0),
    (1, 4),
    (-1, 4),
    (4, 1),
    (-4, 1),
    (3, 3),
    (-3, 3),
    (2, 4),
    (-2, 4),
    (4, 2),
    (-4, 2),
    (0, 5),
    (3, 4),
    (-3, 4),
    (4, 3),
    (-4, 3),
    (5, 0),
    (1, 5),
    (-1, 5),
    (5, 1),
    (-5, 1),
    (2, 5),
    (-2, 5),
    (5, 2),
    (-5, 2),
    (4, 4),
    (-4, 4),
    (3, 5),
    (-3, 5),
    (5, 3),
    (-5, 3),
    (0, 6),
    (6, 0),
    (1, 6),
    (-1, 6),
    (6, 1),
    (-6, 1),
    (2, 6),
    (-2, 6),
    (6, 2),
    (-6, 2),
    (4, 5),
    (-4, 5),
    (5, 4),
    (-5, 4),
    (3, 6),
    (-3, 6),
    (6, 3),
    (-6, 3),
    (0, 7),
    (7, 0),
    (1, 7),
    (-1, 7),
    (5, 5),
    (-5, 5),
    (7, 1),
    (-7, 1),
    (4, 6),
    (-4, 6),
    (6, 4),
    (-6, 4),
    (2, 7),
    (-2, 7),
    (7, 2),
    (-7, 2),
    (3, 7),
    (-3, 7),
    (7, 3),
    (-7, 3),
    (5, 6),
    (-5, 6),
    (6, 5),
    (-6, 5),
    (8, 0),
    (4, 7),
    (-4, 7),
    (7, 4),
    (-7, 4),
    (8, 1),
    (8, 2),
    (6, 6),
    (-6, 6),
    (8, 3),
    (5, 7),
    (-5, 7),
    (7, 5),
    (-7, 5),
    (8, 4),
    (6, 7),
    (-6, 7),
    (7, 6),
    (-7, 6),
    (8, 5),
    (7, 7),
    (-7, 7),
    (8, 6),
    (8, 7),
];

/// The five codes that are used together: green with lengths and cache
/// places, red, blue, alpha, and distances.
struct Group {
    codes: [Code; 5],
}

/// One picture's worth of ARGB pixels: the main picture (with its
/// transforms), or one of the small pictures a transform or the choice of
/// codes is stored as.
fn stream(b: &mut Bits, w: usize, h: usize, main: bool) -> Result<Vec<u32>, Error> {
    // The transforms, in the order they were applied; undone in reverse.
    enum Undo {
        Predict(u32, Vec<u32>),
        Cross(u32, Vec<u32>),
        Green,
        Index(u32, Vec<u32>),
    }
    let mut undo: Vec<(Undo, usize)> = Vec::new();
    let mut width = w;
    let mut seen = [false; 4];
    while main && b.take(1) == 1 {
        let kind = b.take(2) as usize;
        if core::mem::replace(&mut seen[kind], true) {
            return Err(Error::Damaged);
        }
        match kind {
            0 | 1 => {
                let bits = b.take(3) + 2;
                let sub = stream(b, width.div_ceil(1 << bits), h.div_ceil(1 << bits), false)?;
                undo.push((if kind == 0 { Undo::Predict(bits, sub) } else { Undo::Cross(bits, sub) }, width));
            }
            2 => undo.push((Undo::Green, width)),
            _ => {
                let n = b.take(8) as usize + 1;
                let mut table = stream(b, n, 1, false)?;
                // Each colour is stored as its difference from the one before.
                for i in 1..n {
                    table[i] = add(table[i], table[i - 1]);
                }
                let bits = match n {
                    0..=2 => 3,
                    3..=4 => 2,
                    5..=16 => 1,
                    _ => 0,
                };
                undo.push((Undo::Index(bits, table), width));
                width = width.div_ceil(1 << bits);
            }
        }
    }
    let w = width;
    // The colour cache: the last pixels seen, by a hash of their colour.
    let cache_bits = if b.take(1) == 1 { b.take(4) } else { 0 };
    if cache_bits > 11 {
        return Err(Error::Damaged);
    }
    let mut cache = vec![0u32; if cache_bits > 0 { 1 << cache_bits } else { 0 }];
    // Which group of codes each block of the picture uses.
    let (mut choose_bits, mut choose) = (0, Vec::new());
    let mut groups = 1;
    if main && b.take(1) == 1 {
        choose_bits = b.take(3) + 2;
        choose = stream(b, w.div_ceil(1 << choose_bits), h.div_ceil(1 << choose_bits), false)?;
        for c in &mut choose {
            *c = (*c >> 8) & 0xffff;
            groups = groups.max(*c as usize + 1);
        }
    }
    let mut all: Vec<Group> = Vec::new();
    for _ in 0..groups {
        all.push(Group {
            codes: [code(b, 256 + 24 + cache.len())?, code(b, 256)?, code(b, 256)?, code(b, 256)?, code(b, 40)?],
        });
        if b.over() {
            return Err(Error::Short);
        }
    }
    let total = w * h;
    let mut px: Vec<u32> = Vec::new();
    px.try_reserve_exact(total).map_err(|_| Error::Memory)?;
    let across = w.div_ceil(1 << choose_bits);
    let hash = |c: u32| (c.wrapping_mul(0x1e35a7bd) >> (32 - cache_bits)) as usize;
    while px.len() < total {
        let at = px.len();
        let g = if choose.is_empty() {
            &all[0]
        } else {
            let (x, y) = (at % w, at / w);
            &all[choose[(y >> choose_bits) * across + (x >> choose_bits)] as usize]
        };
        let s = g.codes[0].read(b) as usize;
        if s < 256 {
            let (r, bl, a) = (g.codes[1].read(b) as u32, g.codes[2].read(b) as u32, g.codes[3].read(b) as u32);
            let c = a << 24 | r << 16 | (s as u32) << 8 | bl;
            px.push(c);
            if cache_bits > 0 {
                cache[hash(c)] = c;
            }
        } else if s < 280 {
            let len = spread(b, s as u32 - 256);
            let far = g.codes[4].read(b) as u32;
            let far = spread(b, far);
            let back = if far > 120 {
                far - 120
            } else {
                let (dx, dy) = NEAR[far - 1];
                (dx as isize + dy as isize * w as isize).max(1) as usize
            };
            if back > at || at + len > total {
                return Err(Error::Damaged);
            }
            for i in at..at + len {
                let c = px[i - back];
                px.push(c);
                if cache_bits > 0 {
                    cache[hash(c)] = c;
                }
            }
        } else {
            px.push(*cache.get(s - 280).ok_or(Error::Damaged)?);
        }
        if b.over() {
            return Err(Error::Short);
        }
    }
    for (step, w) in undo.into_iter().rev() {
        match step {
            Undo::Green => {
                for c in &mut px {
                    let g = (*c >> 8) & 0xff;
                    *c = (*c & 0xff00ff00) | ((*c & 0x00ff00ff) + (g << 16 | g)) & 0x00ff00ff;
                }
            }
            Undo::Cross(bits, sub) => {
                let across = w.div_ceil(1 << bits);
                let delta = |t: u32, c: u32| ((t as u8 as i8 as i32 * c as u8 as i8 as i32) >> 5) as u32;
                for (i, c) in px.iter_mut().enumerate() {
                    let e = sub[((i / w) >> bits) * across + ((i % w) >> bits)];
                    let (g, mut r, mut bl) = (*c >> 8, *c >> 16, *c);
                    r = r.wrapping_add(delta(e, g));
                    bl = bl.wrapping_add(delta(e >> 8, g)).wrapping_add(delta(e >> 16, r));
                    *c = (*c & 0xff00ff00) | (r & 0xff) << 16 | (bl & 0xff);
                }
            }
            Undo::Predict(bits, sub) => {
                let across = w.div_ceil(1 << bits);
                for i in 0..px.len() {
                    let (x, y) = (i % w, i / w);
                    let guess = if y == 0 {
                        if x == 0 {
                            0xff000000
                        } else {
                            px[i - 1]
                        }
                    } else if x == 0 {
                        px[i - w]
                    } else {
                        let (l, t, tl, tr) = (px[i - 1], px[i - w], px[i - w - 1], px[i - w + 1]);
                        match (sub[(y >> bits) * across + (x >> bits)] >> 8) & 15 {
                            0 => 0xff000000,
                            1 => l,
                            2 => t,
                            3 => tr,
                            4 => tl,
                            5 => mean(mean(l, tr), t),
                            6 => mean(l, tl),
                            7 => mean(l, t),
                            8 => mean(tl, t),
                            9 => mean(t, tr),
                            10 => mean(mean(l, tl), mean(t, tr)),
                            11 => {
                                // Whichever of left and top is nearer to left + top − top-left.
                                let far = |a: u32, b: u32| {
                                    (0..4)
                                        .map(|k| ((a >> (8 * k)) as u8).abs_diff((b >> (8 * k)) as u8) as u32)
                                        .sum::<u32>()
                                };
                                if far(t, tl) < far(l, tl) {
                                    l
                                } else {
                                    t
                                }
                            }
                            12 => each(|k| (ch(l, k) + ch(t, k) - ch(tl, k)).clamp(0, 255)),
                            13 => each(|k| {
                                let m = (ch(l, k) + ch(t, k)) / 2;
                                (m + (m - ch(tl, k)) / 2).clamp(0, 255)
                            }),
                            _ => 0xff000000,
                        }
                    };
                    px[i] = add(px[i], guess);
                }
            }
            Undo::Index(bits, table) => {
                // Each stored pixel's green holds one index, or several packed low bits first.
                let stored = w.div_ceil(1 << bits);
                let each_bits = 8 >> bits;
                let mut out = Vec::new();
                out.try_reserve_exact(w * h).map_err(|_| Error::Memory)?;
                for y in 0..h {
                    for x in 0..w {
                        let packed = (px[y * stored + (x >> bits)] >> 8) & 0xff;
                        let i = (packed >> ((x & ((1 << bits) - 1)) as u32 * each_bits)) & ((1 << each_bits) - 1);
                        out.push(table.get(i as usize).copied().unwrap_or(0));
                    }
                }
                px = out;
            }
        }
    }
    Ok(px)
}

/// One channel of a pixel (0 blue … 3 alpha) as a number that can go negative.
#[inline]
fn ch(c: u32, k: u32) -> i32 {
    ((c >> (8 * k)) & 0xff) as i32
}

/// A pixel from what `f` gives for each channel.
#[inline]
fn each(f: impl Fn(u32) -> i32) -> u32 {
    (0..4).fold(0, |c, k| c | (f(k) as u32 & 0xff) << (8 * k))
}

/// Channel by channel, wrapping.
#[inline]
fn add(a: u32, b: u32) -> u32 {
    let low = (a & 0x00ff00ff) + (b & 0x00ff00ff);
    let high = (a & 0xff00ff00) as u64 + (b & 0xff00ff00) as u64;
    (low & 0x00ff00ff) | (high as u32 & 0xff00ff00)
}

/// Channel by channel, rounded down.
#[inline]
fn mean(a: u32, b: u32) -> u32 {
    (((a ^ b) & 0xfefefefe) >> 1) + (a & b)
}
