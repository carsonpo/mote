//! TIFF. Reads baseline files and the common extensions: uncompressed,
//! PackBits, LZW, Deflate and JPEG-compressed data, in strips or tiles, chunky
//! or one plane a sample, either byte order, with the horizontal predictor;
//! grey (1 to 16 bits), palette, RGB and RGBA at 8 or 16 bits, and 32-bit
//! float samples. Writes 8-bit or 16-bit RGB or RGBA in one strip, deflated
//! with the predictor or as it is.
//!
//! A camera's raw file is a TIFF in shape (DNG, CR2, NEF, ARW, …). Its sensor
//! data is not read; `preview` gives the JPEG the camera put beside it.
//!
//! Not read: CMYK, Lab and YCbCr outside JPEG, CCITT fax, BigTIFF, old-style
//! JPEG in pieces, 64-bit and half-float samples.

use super::{bytes, gif, jpeg, ops, sized, Error, How, Image, Meta};
use crate::flate;
use alloc::vec::Vec;

pub fn is(d: &[u8]) -> bool {
    d.starts_with(b"II*\0") || d.starts_with(b"MM\0*")
}

/// Bytes a value of each type takes (1 BYTE … 13 IFD).
const SIZES: [usize; 14] = [0, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8, 4];

/// A TIFF's bytes and their byte order.
#[derive(Clone, Copy)]
pub struct Tiff<'a> {
    pub d: &'a [u8],
    pub le: bool,
}

/// One entry of a directory: its tag, its type, how many values, and where they are.
#[derive(Clone, Copy)]
pub struct Entry {
    pub tag: u16,
    pub kind: u16,
    pub count: usize,
    pub at: usize,
}

impl<'a> Tiff<'a> {
    /// The file and where its first directory is. Olympus's and Panasonic's
    /// raw files are TIFFs with another number where 42 should be.
    pub fn open(d: &'a [u8]) -> Option<(Tiff<'a>, usize)> {
        let le = match d.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let t = Tiff { d, le };
        if !matches!(t.u16(2)?, 42 | 0x4f52 | 0x5352 | 0x55) {
            return None;
        }
        Some((t, t.u32(4)?))
    }

    pub fn u16(&self, at: usize) -> Option<u16> {
        let b = self.d.get(at..at.checked_add(2)?)?;
        Some(if self.le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    }

    pub fn u32(&self, at: usize) -> Option<usize> {
        let b = self.d.get(at..at.checked_add(4)?)?;
        let b = [b[0], b[1], b[2], b[3]];
        Some(if self.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize)
    }

    /// A directory's entries, and where the next directory is (0 if none).
    pub fn entries(&self, ifd: usize) -> (Vec<Entry>, usize) {
        let mut all = Vec::new();
        let n = self.u16(ifd).unwrap_or(0) as usize;
        for i in 0..n {
            let e = ifd + 2 + i * 12;
            let (Some(tag), Some(kind), Some(count)) = (self.u16(e), self.u16(e + 2), self.u32(e + 4)) else { break };
            let size = SIZES.get(kind as usize).copied().unwrap_or(0);
            // In the entry if it fits in four bytes, else where the entry points.
            let at = if count.saturating_mul(size) <= 4 { e + 8 } else { self.u32(e + 8).unwrap_or(0) };
            if size > 0 && at.checked_add(count.saturating_mul(size)).is_some_and(|end| end <= self.d.len()) {
                all.push(Entry { tag, kind, count, at });
            }
        }
        (all, self.u32(ifd + 2 + n * 12).unwrap_or(0))
    }

    /// The `i`th value of an entry as a number, whatever its type.
    pub fn num(&self, e: &Entry, i: usize) -> f64 {
        if i >= e.count {
            return 0.0;
        }
        let at = e.at + i * SIZES[e.kind as usize];
        let u32_at = |at| self.u32(at).unwrap_or(0) as u32;
        match e.kind {
            1 | 2 | 7 => self.d[at] as f64,
            6 => self.d[at] as i8 as f64,
            3 => self.u16(at).unwrap_or(0) as f64,
            8 => self.u16(at).unwrap_or(0) as i16 as f64,
            4 | 13 => u32_at(at) as f64,
            9 => u32_at(at) as i32 as f64,
            5 => match u32_at(at + 4) {
                0 => 0.0,
                den => u32_at(at) as f64 / den as f64,
            },
            10 => match u32_at(at + 4) as i32 {
                0 => 0.0,
                den => u32_at(at) as i32 as f64 / den as f64,
            },
            11 => f32::from_bits(u32_at(at)) as f64,
            12 => {
                let (a, b) = (u32_at(at) as u64, u32_at(at + 4) as u64);
                f64::from_bits(if self.le { b << 32 | a } else { a << 32 | b })
            }
            _ => 0.0,
        }
    }

    pub fn int(&self, e: &Entry, i: usize) -> usize {
        let v = self.num(e, i);
        if v > 0.0 {
            v as usize
        } else {
            0
        }
    }

    /// An entry's values as the bytes they are.
    pub fn raw(&self, e: &Entry) -> &'a [u8] {
        &self.d[e.at..e.at + e.count * SIZES[e.kind as usize]]
    }
}

/// The orientation (1 to 8) a TIFF block's first directory gives.
pub fn orientation(d: &[u8]) -> Option<u8> {
    let (t, first) = Tiff::open(d)?;
    let e = t.entries(first).0.into_iter().find(|e| e.tag == 274)?;
    Some(t.int(&e, 0) as u8).filter(|o| (1..=8).contains(o))
}

/// What a directory says of the picture it holds.
#[derive(Default)]
pub struct Dir<'a> {
    pub w: usize,
    pub h: usize,
    pub bits: usize,
    /// Samples a pixel.
    pub spp: usize,
    pub comp: usize,
    pub photo: usize,
    planar: bool,
    predictor: usize,
    /// What the first sample past the colour is: 1 alpha multiplied in, 2 alpha, 0 nothing said.
    extra: Option<usize>,
    /// 1 whole numbers, 3 floating point.
    kind: usize,
    fill: usize,
    rows: usize,
    tile: Option<(usize, usize)>,
    offsets: Vec<usize>,
    counts: Vec<usize>,
    map: Option<Entry>,
    /// A JPEG file inside (old-style: where and how long).
    jpeg: (usize, usize),
    tables: Option<&'a [u8]>,
    pub icc: Option<&'a [u8]>,
    pub turn: u8,
    subs: Vec<usize>,
    /// Panasonic's "JPEG from raw".
    inner: Option<&'a [u8]>,
    pub dng: bool,
}

impl Dir<'_> {
    pub fn alpha(&self) -> bool {
        let base = if self.photo == 2 { 3 } else { 1 };
        self.photo != 3 && self.spp > base && self.extra != Some(0)
    }
}

pub fn dir<'a>(t: &Tiff<'a>, ifd: usize) -> (Dir<'a>, usize) {
    let (entries, next) = t.entries(ifd);
    let mut d =
        Dir { bits: 1, spp: 1, comp: 1, planar: false, predictor: 1, kind: 1, fill: 1, turn: 1, ..Dir::default() };
    let list = |e: &Entry| (0..e.count.min(1 << 20)).map(|i| t.int(e, i)).collect::<Vec<usize>>();
    let mut tile = (0, 0);
    for e in &entries {
        let v = t.int(e, 0);
        match e.tag {
            256 => d.w = v,
            257 => d.h = v,
            258 => {
                d.bits = v;
                // Samples of different sizes are not read.
                if (1..e.count).any(|i| t.int(e, i) != v) {
                    d.bits = 0;
                }
            }
            259 => d.comp = v,
            262 => d.photo = v,
            266 => d.fill = v,
            273 | 324 => d.offsets = list(e),
            274 => d.turn = if (1..=8).contains(&v) { v as u8 } else { 1 },
            277 => d.spp = v,
            278 => d.rows = v,
            279 | 325 => d.counts = list(e),
            284 => d.planar = v == 2,
            317 => d.predictor = v,
            320 => d.map = Some(*e),
            322 => tile.0 = v,
            323 => tile.1 = v,
            330 => d.subs = list(e),
            338 => d.extra = Some(v),
            339 => d.kind = v,
            347 => d.tables = Some(t.raw(e)),
            513 => d.jpeg.0 = v,
            514 => d.jpeg.1 = v,
            34675 => d.icc = Some(t.raw(e)).filter(|p| p.len() >= 128),
            0x2e if e.kind == 7 => d.inner = Some(t.raw(e)),
            50706 => d.dng = true,
            _ => {}
        }
    }
    if tile.0 > 0 && tile.1 > 0 {
        d.tile = Some(tile);
    }
    (d, next)
}

/// Every directory of a file: the chain from the first, and under each the
/// ones it lists as its own (where a raw file keeps its sensor data and its
/// previews).
fn dirs<'a>(t: &Tiff<'a>, first: usize) -> Vec<Dir<'a>> {
    let mut all = Vec::new();
    let mut todo = alloc::vec![first];
    let mut seen: Vec<usize> = Vec::new();
    while let Some(at) = todo.pop() {
        if at == 0 || seen.contains(&at) || seen.len() >= 32 {
            continue;
        }
        seen.push(at);
        let (d, next) = dir(t, at);
        todo.push(next);
        todo.extend(d.subs.iter().copied());
        all.push(d);
    }
    all
}

/// A raw file from a camera: Fuji's own container, a TIFF under another
/// number (Olympus, Panasonic), Canon's CR2, a DNG, or a TIFF with a
/// directory of sensor data (a colour filter array, or DNG's linear raw).
pub fn is_raw(d: &[u8]) -> bool {
    if d.starts_with(b"FUJIFILMCCD-RAW") {
        return true;
    }
    let Some((t, first)) = Tiff::open(d) else { return false };
    if !is(d) || d.get(8..11) == Some(b"CR\x02") {
        return true;
    }
    dirs(&t, first).iter().any(|d| d.dng || matches!(d.photo, 32803 | 34892))
}

/// The largest JPEG a raw file carries, where it is; or failing that the
/// largest plain picture in it.
pub fn preview_of(d: &[u8]) -> Result<Result<&[u8], Dir<'_>>, Error> {
    if d.starts_with(b"FUJIFILMCCD-RAW") {
        let at = |o: usize| d.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let (from, len) = (at(84).ok_or(Error::Short)?, at(88).ok_or(Error::Short)?);
        return d.get(from..from.saturating_add(len)).filter(|j| jpeg::is(j)).map(Ok).ok_or(Error::NoPreview);
    }
    let (t, first) = Tiff::open(d).ok_or(Error::Unknown)?;
    let mut best: (usize, Option<Result<&[u8], Dir>>) = (0, None);
    for dir in dirs(&t, first) {
        let mut files: Vec<&[u8]> = Vec::new();
        files.extend(d.get(dir.jpeg.0..dir.jpeg.0.saturating_add(dir.jpeg.1)));
        if matches!(dir.comp, 6 | 7) && dir.offsets.len() == 1 && dir.counts.len() == 1 {
            files.extend(d.get(dir.offsets[0]..dir.offsets[0].saturating_add(dir.counts[0])));
        }
        files.extend(dir.inner);
        for f in files {
            let size = jpeg::size(f).map(|(w, h)| w * h).unwrap_or(0);
            if size > best.0 {
                best = (size, Some(Ok(f)));
            }
        }
        let plain = matches!(dir.comp, 1 | 5 | 8 | 32946 | 32773) && dir.photo <= 3;
        if plain && dir.w * dir.h > best.0 && dir.w.max(dir.h) <= 65535 {
            best = (dir.w * dir.h, Some(Err(dir)));
        }
    }
    best.1.ok_or(Error::NoPreview)
}

/// A raw file's preview: a picture the camera developed, not its sensor data.
pub fn preview(d: &[u8], how: &How, meta: &mut Meta) -> Result<Image, Error> {
    // The preview is stored as the sensor saw it; the file's first directory says which way is up.
    let whole = Tiff::open(d).map(|(t, first)| dir(&t, first).0.turn).unwrap_or(1);
    match preview_of(d)? {
        Ok(file) => jpeg::decode_as(file, how, whole, meta),
        Err(dir) => {
            meta.icc = dir.icc.map(|p| p.to_vec());
            meta.turn = whole;
            let im = read(&Tiff::open(d).ok_or(Error::Unknown)?.0, &dir, false)?;
            ops::through(im, how.fit, how.turn(whole))
        }
    }
}

pub fn decode(d: &[u8], deep: bool, meta: &mut Meta) -> Result<Image, Error> {
    let (t, first) = Tiff::open(d).ok_or(Error::Unknown)?;
    let (dir, _) = dir(&t, first);
    meta.turn = dir.turn;
    meta.icc = dir.icc.map(|p| p.to_vec());
    read(&t, &dir, deep)
}

/// PackBits: a count, then that many bytes as they are, or one byte that many times.
fn unpack(src: &[u8], out: &mut Vec<u8>, limit: usize) {
    let mut at = 0;
    while at < src.len() && out.len() < limit {
        let n = src[at] as i8;
        at += 1;
        if n >= 0 {
            let end = (at + n as usize + 1).min(src.len());
            out.extend_from_slice(&src[at..end]);
            at = end;
        } else if n != -128 {
            let Some(&b) = src.get(at) else { break };
            out.resize(out.len() + (1 - n as isize) as usize, b);
            at += 1;
        }
    }
}

/// The picture a directory holds.
pub fn read(t: &Tiff, dir: &Dir, deep: bool) -> Result<Image, Error> {
    let (w, h, bits, spp) = (dir.w, dir.h, dir.bits, dir.spp);
    sized(w, h)?;
    if matches!(dir.comp, 6 | 7) {
        return read_jpeg(t, dir);
    }
    let float = dir.kind == 3;
    let base = match dir.photo {
        0 | 1 | 3 => 1,
        2 => 3,
        _ => return Err(Error::Unsupported),
    };
    let ok = match bits {
        1 | 2 | 4 => spp == 1 && base == 1,
        8 | 16 => !(dir.photo == 3 && bits == 16),
        32 => float,
        _ => false,
    };
    let known = matches!(dir.comp, 1 | 5 | 8 | 32946 | 32773);
    if !ok || !known || (float && bits != 32) || !matches!(dir.kind, 1 | 3) || spp < base || spp > 8 || dir.fill != 1 {
        return Err(Error::Unsupported);
    }
    if !matches!(dir.predictor, 1 | 2) || (dir.predictor == 2 && !matches!(bits, 8 | 16)) {
        return Err(Error::Unsupported);
    }
    let alpha = dir.alpha();
    let deep = deep && bits >= 16;
    // The colour map: every red, then every green, then every blue, 16 bits each
    // (though some writers fill it with 8-bit values).
    let mut map: Vec<[u16; 3]> = Vec::new();
    if dir.photo == 3 {
        let e = dir.map.ok_or(Error::Damaged)?;
        let n = 1usize << bits;
        if e.count < 3 * n {
            return Err(Error::Damaged);
        }
        let small = (0..3 * n).all(|i| t.int(&e, i) < 256);
        let v = |i: usize| t.int(&e, i) as u16 * if small { 257 } else { 1 };
        map = (0..n).map(|i| [v(i), v(n + i), v(2 * n + i)]).collect();
    }
    // The pieces: tiles (all one size, the last ones hanging over the edge) or strips of whole rows.
    let (cw, ch) = dir.tile.unwrap_or((w, if dir.rows == 0 { h } else { dir.rows.min(h) }));
    if cw == 0 || ch == 0 || cw > 1 << 20 || ch > 1 << 20 {
        return Err(Error::Damaged);
    }
    let (across, down) = (w.div_ceil(cw), h.div_ceil(ch));
    let planes = if dir.planar { spp } else { 1 };
    // Samples a pixel in one piece.
    let per = if dir.planar { 1 } else { spp };
    let row_bytes = (cw * per * bits).div_ceil(8);
    if dir.offsets.len() < across * down * planes {
        return Err(Error::Damaged);
    }
    // No compression here packs more than about 1,400 to 1: a file too small for its picture is not one.
    if (w * h * spp * bits / 8) / 1400 > t.d.len() {
        return Err(Error::Short);
    }
    let mut out = if deep { Image::new_deep(w, h)? } else { Image::new(w, h)? };
    if !alpha || dir.planar {
        out.data.chunks_exact_mut(if deep { 8 } else { 4 }).for_each(|p| p[if deep { 6 } else { 3 }..].fill(255));
    }
    let px = out.px();
    let mut buf: Vec<u8> = Vec::new();
    for plane in 0..planes {
        for piece in 0..across * down {
            let (x0, y0) = (piece % across * cw, piece / across * ch);
            let rows = if dir.tile.is_some() { ch } else { ch.min(h - y0) };
            let want = rows * row_bytes;
            let i = plane * across * down + piece;
            let from = dir.offsets[i];
            // Without a count, a piece goes on to the end of the file.
            let len = dir.counts.get(i).copied().unwrap_or(usize::MAX).min(t.d.len().saturating_sub(from));
            let src = t.d.get(from..from + len).ok_or(Error::Short)?;
            buf.clear();
            buf.try_reserve(want).map_err(|_| Error::Memory)?;
            match dir.comp {
                1 => buf.extend_from_slice(&src[..want.min(src.len())]),
                32773 => unpack(src, &mut buf, want),
                5 => gif::lzw(src, 8, true, &mut buf, want)?,
                _ => buf = flate::unzlib(src)?,
            }
            if dir.comp == 1 && buf.len() < want {
                return Err(Error::Short);
            }
            buf.resize(want, 0);
            // The predictor: each sample is stored as its difference from the one before it in its row.
            if dir.predictor == 2 {
                for row in buf.chunks_exact_mut(row_bytes) {
                    if bits == 8 {
                        for i in per..row.len() {
                            row[i] = row[i].wrapping_add(row[i - per]);
                        }
                    } else {
                        let get = |r: &[u8], i: usize| {
                            if t.le {
                                u16::from_le_bytes([r[i], r[i + 1]])
                            } else {
                                u16::from_be_bytes([r[i], r[i + 1]])
                            }
                        };
                        for i in (2 * per..row.len() - 1).step_by(2) {
                            let v = get(row, i).wrapping_add(get(row, i - 2 * per));
                            let b = if t.le { v.to_le_bytes() } else { v.to_be_bytes() };
                            row[i..i + 2].copy_from_slice(&b);
                        }
                    }
                }
            }
            let top = (1u32 << bits.min(16)) - 1;
            for (r, row) in buf.chunks_exact(row_bytes).enumerate().take(h.saturating_sub(y0)) {
                // The `i`th sample of the row, as stored.
                let stored = |i: usize| -> u32 {
                    match bits {
                        8 => row[i] as u32,
                        16 if t.le => u16::from_le_bytes([row[2 * i], row[2 * i + 1]]) as u32,
                        16 => u16::from_be_bytes([row[2 * i], row[2 * i + 1]]) as u32,
                        32 => {
                            let b = [row[4 * i], row[4 * i + 1], row[4 * i + 2], row[4 * i + 3]];
                            let v = f32::from_bits(if t.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) });
                            // 0 to 1 is black to white; what is outside is cut off.
                            (if v > 0.0 { v.min(1.0) } else { 0.0 } * 65535.0 + 0.5) as u32
                        }
                        b => {
                            let bit = i * b;
                            (row[bit / 8] as u32 >> (8 - b - bit % 8)) & ((1 << b) - 1)
                        }
                    }
                };
                // And as 16 bits.
                let wide = |v: u32| -> u16 {
                    match bits {
                        8 => (v * 257) as u16,
                        16 | 32 => v as u16,
                        _ => (v * 65535 / top) as u16,
                    }
                };
                let o = ((y0 + r) * w + x0) * px;
                for x in 0..cw.min(w - x0) {
                    let mut p = [0u16, 0, 0, 0xffff];
                    // Which of the four this piece fills: all, or one plane's.
                    let (mut lo, mut hi) = (0, 4);
                    if dir.planar {
                        let v = wide(stored(x));
                        match (base, plane) {
                            (1, 0) => {
                                let v = if dir.photo == 0 { !v } else { v };
                                p = [v, v, v, 0];
                                hi = 3;
                            }
                            (3, 0..=2) => {
                                p[plane] = v;
                                (lo, hi) = (plane, plane + 1);
                            }
                            (1, 1) | (3, 3) if alpha => {
                                p[3] = v;
                                lo = 3;
                            }
                            _ => continue,
                        }
                    } else {
                        let s = x * spp;
                        match dir.photo {
                            3 => {
                                let c = map.get(stored(s) as usize).ok_or(Error::Damaged)?;
                                p = [c[0], c[1], c[2], 0xffff];
                            }
                            2 => {
                                p = [wide(stored(s)), wide(stored(s + 1)), wide(stored(s + 2)), 0xffff];
                            }
                            _ => {
                                let v = wide(stored(s));
                                let v = if dir.photo == 0 { !v } else { v };
                                p = [v, v, v, 0xffff];
                            }
                        }
                        if alpha {
                            p[3] = wide(stored(s + base));
                        }
                    }
                    let at = o + x * px;
                    for c in lo..hi {
                        if deep {
                            out.data[at + 2 * c..at + 2 * c + 2].copy_from_slice(&p[c].to_le_bytes());
                        } else {
                            out.data[at + c] = (p[c] >> 8) as u8;
                        }
                    }
                }
            }
        }
    }
    // Alpha multiplied into the colour is divided back out.
    if alpha && dir.extra == Some(1) {
        if deep {
            for p in out.data.chunks_exact_mut(8) {
                let a = u16::from_le_bytes([p[6], p[7]]) as u32;
                if a > 0 && a < 65535 {
                    for c in 0..3 {
                        let v = u16::from_le_bytes([p[2 * c], p[2 * c + 1]]) as u32;
                        p[2 * c..2 * c + 2]
                            .copy_from_slice(&(((v * 65535 + a / 2) / a).min(65535) as u16).to_le_bytes());
                    }
                }
            }
        } else {
            for p in out.data.chunks_exact_mut(4) {
                let a = p[3] as u32;
                if a > 0 && a < 255 {
                    for c in 0..3 {
                        p[c] = ((p[c] as u32 * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Pieces that are each a JPEG, with the tables they share (if they do) in a
/// file of their own that goes in front of each.
fn read_jpeg(t: &Tiff, dir: &Dir) -> Result<Image, Error> {
    let (w, h) = (dir.w, dir.h);
    // Old-style JPEG is read only when it is one whole file.
    if dir.comp == 6 {
        let file = t.d.get(dir.jpeg.0..dir.jpeg.0.saturating_add(dir.jpeg.1)).filter(|f| jpeg::is(f));
        let file = file.or_else(|| {
            let whole = dir.offsets.len() == 1 && dir.counts.len() == 1;
            t.d.get(*dir.offsets.first()?..dir.offsets[0].saturating_add(*dir.counts.first()?)).filter(|_| whole)
        });
        return jpeg::decode_with(file.ok_or(Error::Unsupported)?, &mut Meta::default());
    }
    // A JPEG takes three samples to be YCbCr unless it says otherwise, which these do not.
    if !matches!(dir.photo, 1 | 6) || dir.planar {
        return Err(Error::Unsupported);
    }
    let (cw, ch) = dir.tile.unwrap_or((w, if dir.rows == 0 { h } else { dir.rows.min(h) }));
    if cw == 0 || ch == 0 {
        return Err(Error::Damaged);
    }
    let (across, down) = (w.div_ceil(cw), h.div_ceil(ch));
    if dir.offsets.len() < across * down || dir.counts.len() < across * down {
        return Err(Error::Damaged);
    }
    let mut out = Image::new(w, h)?;
    let mut file: Vec<u8> = Vec::new();
    for piece in 0..across * down {
        let (x0, y0) = (piece % across * cw, piece / across * ch);
        let src =
            t.d.get(dir.offsets[piece]..dir.offsets[piece].saturating_add(dir.counts[piece])).ok_or(Error::Short)?;
        file.clear();
        match dir.tables {
            // The tables' file less its end mark, then the piece less its start mark.
            Some(tables) if tables.len() > 4 && src.len() > 2 => {
                file.extend_from_slice(&tables[..tables.len() - 2]);
                file.extend_from_slice(&src[2..]);
            }
            _ => file.extend_from_slice(src),
        }
        let part = jpeg::decode_with(&file, &mut Meta::default())?;
        for y in 0..part.h.min(h - y0) {
            let n = part.w.min(w - x0) * 4;
            out.data[((y0 + y) * w + x0) * 4..][..n].copy_from_slice(&part.data[y * part.w * 4..][..n]);
        }
    }
    Ok(out)
}

/// One strip, low byte first: RGB when every pixel is opaque, RGBA otherwise,
/// 16 bits a sample for a deep picture. `packed` deflates it, each sample
/// stored as its difference from the one before.
pub fn encode(im: &Image, icc: Option<&[u8]>, packed: bool) -> Result<Vec<u8>, Error> {
    let (deep, px) = (im.deep(), im.px());
    let wide = px / 4;
    let opaque = if deep {
        im.data.chunks_exact(8).all(|p| p[6] == 255 && p[7] == 255)
    } else {
        im.data.chunks_exact(4).all(|p| p[3] == 255)
    };
    let spp = if opaque { 3 } else { 4 };
    let step = spp * wide;
    let mut raw = bytes(im.w * im.h * step)?;
    for (o, p) in raw.chunks_exact_mut(step).zip(im.data.chunks_exact(px)) {
        o.copy_from_slice(&p[..step]);
    }
    if packed {
        for row in raw.chunks_exact_mut(im.w * step) {
            if deep {
                for i in (step..row.len()).step_by(2).rev() {
                    let v = u16::from_le_bytes([row[i], row[i + 1]]);
                    let before = u16::from_le_bytes([row[i - step], row[i - step + 1]]);
                    row[i..i + 2].copy_from_slice(&v.wrapping_sub(before).to_le_bytes());
                }
            } else {
                for i in (step..row.len()).rev() {
                    row[i] = row[i].wrapping_sub(row[i - step]);
                }
            }
        }
        raw = flate::zlib(&raw, 6);
    }
    let mut out = b"II*\0\0\0\0\0".to_vec();
    out.try_reserve(raw.len() + 512 + icc.map_or(0, |p| p.len())).map_err(|_| Error::Memory)?;
    out.extend_from_slice(&raw);
    out.resize(out.len().next_multiple_of(2), 0);
    // What does not fit in an entry goes before the directory.
    let depth_at = out.len();
    for _ in 0..spp {
        out.extend((8 * wide as u16).to_le_bytes());
    }
    let res_at = out.len();
    out.extend([72, 0, 0, 0, 1, 0, 0, 0]);
    let icc_at = out.len();
    if let Some(p) = icc {
        out.extend_from_slice(p);
        out.resize(out.len().next_multiple_of(2), 0);
    }
    // (tag, type, count, value)
    let mut entries: Vec<(u16, u16, u32, u32)> = alloc::vec![
        (256, 4, 1, im.w as u32),
        (257, 4, 1, im.h as u32),
        (258, 3, spp as u32, depth_at as u32),
        (259, 3, 1, if packed { 8 } else { 1 }),
        (262, 3, 1, 2),
        (273, 4, 1, 8),
        (274, 3, 1, 1),
        (277, 3, 1, spp as u32),
        (278, 4, 1, im.h as u32),
        (279, 4, 1, raw.len() as u32),
        (282, 5, 1, res_at as u32),
        (283, 5, 1, res_at as u32),
        (284, 3, 1, 1),
        (296, 3, 1, 2),
    ];
    if packed {
        entries.push((317, 3, 1, 2));
    }
    if !opaque {
        entries.push((338, 3, 1, 2));
    }
    if let Some(p) = icc {
        entries.push((34675, 7, p.len() as u32, icc_at as u32));
    }
    let ifd = out.len() as u32;
    out[4..8].copy_from_slice(&ifd.to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend(value.to_le_bytes());
    }
    out.extend([0; 4]);
    Ok(out)
}
