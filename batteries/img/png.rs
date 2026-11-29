//! PNG. Reads every colour type and bit depth, palettes, `tRNS` and Adam7
//! interlacing; writes 8-bit or 16-bit RGB or RGBA with a filter chosen per
//! row. A colour profile (`iCCP`), `sRGB`, or `gAMA` with `cHRM` is read and
//! kept beside the pixels, never applied; `eXIf` gives the orientation.

use super::{bytes, color, ops, sized, tiff, Error, How, Image, Meta};
use crate::flate;
use alloc::vec;
use alloc::vec::Vec;

const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

pub fn is(d: &[u8]) -> bool {
    d.starts_with(&SIG)
}

fn be32(d: &[u8], at: usize) -> Result<usize, Error> {
    d.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or(Error::Short)
}

fn be16(d: &[u8], at: usize) -> Result<u16, Error> {
    d.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or(Error::Damaged)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (a as i32, b as i32, c as i32);
    let p = ia + ib - ic;
    let (pa, pb, pc) = ((p - ia).abs(), (p - ib).abs(), (p - ic).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// What the chunks say: the header's fields, the palette, the colour that
/// is clear, the picture's deflated bytes, and the Exif block.
pub struct Head<'a> {
    pub w: usize,
    pub h: usize,
    pub depth: u8,
    kind: u8,
    lace: u8,
    pal: Vec<[u8; 4]>,
    key: Option<[u16; 3]>,
    z: Vec<u8>,
    pub alpha: bool,
    pub exif: Option<&'a [u8]>,
}

/// The file's header and what it says of its colour, without its pixels.
pub fn head<'a>(d: &'a [u8], meta: &mut Meta) -> Result<Head<'a>, Error> {
    chunks(d, meta, false)
}

impl Head<'_> {
    fn bits(&self) -> usize {
        [1, 0, 3, 1, 2, 0, 4][self.kind as usize] * self.depth as usize
    }

    /// Undoes a row's filter, where `prev` is the row above it, undone.
    fn unfilter(&self, filter: u8, cur: &mut [u8], prev: &[u8]) -> Result<(), Error> {
        let step = (self.bits() / 8).max(1);
        for i in 0..cur.len() {
            let a = if i >= step { cur[i - step] } else { 0 };
            let (b, c) = (prev[i], if i >= step { prev[i - step] } else { 0 });
            cur[i] = cur[i].wrapping_add(match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => paeth(a, b, c),
                _ => return Err(Error::Damaged),
            });
        }
        Ok(())
    }

    /// A row's pixels: `put` is handed each one's place in the row and its
    /// bytes, 4 of them, or 8 if `deep`.
    fn pixels(&self, cur: &[u8], pw: usize, deep: bool, mut put: impl FnMut(usize, &[u8])) -> Result<(), Error> {
        let (depth, kind, key) = (self.depth, self.kind, self.key);
        // The `i`th sample of the row, as stored.
        let sample = |i: usize| -> u16 {
            match depth {
                8 => cur[i] as u16,
                16 => (cur[2 * i] as u16) << 8 | cur[2 * i + 1] as u16,
                d => {
                    let bit = i * d as usize;
                    ((cur[bit / 8] >> (8 - d as usize - bit % 8)) & ((1 << d) - 1)) as u16
                }
            }
        };
        // A sample as 8 bits.
        let wide = |v: u16| -> u8 {
            match depth {
                8 => v as u8,
                16 => (v >> 8) as u8,
                d => (v as u32 * 255 / ((1 << d) - 1)) as u8,
            }
        };
        if deep {
            // Sixteen bits kept: grey spread to three, alpha full where the file has none.
            let key = |v: [u16; 3]| if key == Some(v) { 0 } else { 0xffff };
            for i in 0..pw {
                let px = match kind {
                    0 => {
                        let v = sample(i);
                        [v, v, v, key([v; 3])]
                    }
                    2 => {
                        let v = [sample(3 * i), sample(3 * i + 1), sample(3 * i + 2)];
                        [v[0], v[1], v[2], key(v)]
                    }
                    4 => {
                        let v = sample(2 * i);
                        [v, v, v, sample(2 * i + 1)]
                    }
                    _ => [sample(4 * i), sample(4 * i + 1), sample(4 * i + 2), sample(4 * i + 3)],
                };
                let mut o = [0; 8];
                for c in 0..4 {
                    o[2 * c..2 * c + 2].copy_from_slice(&px[c].to_le_bytes());
                }
                put(i, &o);
            }
            return Ok(());
        }
        for i in 0..pw {
            let px = match kind {
                0 => {
                    let v = sample(i);
                    let g = wide(v);
                    [g, g, g, if key == Some([v; 3]) { 0 } else { 255 }]
                }
                2 => {
                    let v = [sample(3 * i), sample(3 * i + 1), sample(3 * i + 2)];
                    [wide(v[0]), wide(v[1]), wide(v[2]), if key == Some(v) { 0 } else { 255 }]
                }
                3 => *self.pal.get(sample(i) as usize).ok_or(Error::Damaged)?,
                4 => {
                    let g = wide(sample(2 * i));
                    [g, g, g, wide(sample(2 * i + 1))]
                }
                _ => [wide(sample(4 * i)), wide(sample(4 * i + 1)), wide(sample(4 * i + 2)), wide(sample(4 * i + 3))],
            };
            put(i, &px);
        }
        Ok(())
    }
}

/// The picture. A row at a time, unless it is interlaced: then whole, and shrunk after.
pub fn decode_as(d: &[u8], how: &How, meta: &mut Meta) -> Result<Image, Error> {
    let mut hd = chunks(d, meta, true)?;
    let (w, h) = (hd.w, hd.h);
    let z = core::mem::take(&mut hd.z);
    let deep = how.deep && hd.depth == 16;
    let px = if deep { 8 } else { 4 };
    if hd.lace == 0 {
        let stride = (w * hd.bits()).div_ceil(8);
        let mut sink = ops::Sink::new(w, h, deep, how.fit, how.turn(meta.turn))?;
        // The row that is arriving, its filter first; the one above it; and its pixels.
        let mut line = bytes(1 + stride)?;
        let mut prev = bytes(stride)?;
        let mut out = bytes(w * px)?;
        let (mut have, mut y) = (0, 0);
        let mut row = |line: &mut [u8]| -> Result<(), Error> {
            let (filter, cur) = (line[0], &mut line[1..]);
            hd.unfilter(filter, cur, &prev)?;
            hd.pixels(cur, w, deep, |i, p| out[i * px..i * px + px].copy_from_slice(p))?;
            sink.row(&out);
            prev.copy_from_slice(cur);
            Ok(())
        };
        let mut failed = Ok(());
        flate::unzlib_through(&z, |mut piece| {
            while y < h && !piece.is_empty() {
                let n = piece.len().min(1 + stride - have);
                line[have..have + n].copy_from_slice(&piece[..n]);
                piece = &piece[n..];
                have += n;
                if have == 1 + stride {
                    failed = row(&mut line);
                    if failed.is_err() {
                        return false;
                    }
                    have = 0;
                    y += 1;
                }
            }
            true
        })?;
        failed?;
        return if y < h { Err(Error::Short) } else { Ok(sink.done()) };
    }
    let mut raw = flate::unzlib(&z)?;
    drop(z);
    let bits = hd.bits();
    let mut out = if deep { Image::new_deep(w, h)? } else { Image::new(w, h)? };
    // Adam7's seven passes: (first x, first y, x step, y step).
    let adam = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
    let mut at = 0;
    for (x0, y0, dx, dy) in adam {
        if w <= x0 || h <= y0 {
            continue;
        }
        let (pw, ph) = ((w - x0).div_ceil(dx), (h - y0).div_ceil(dy));
        let stride = (pw * bits).div_ceil(8);
        let mut prev = vec![0u8; stride];
        for r in 0..ph {
            let line = raw.get_mut(at..at + 1 + stride).ok_or(Error::Short)?;
            at += 1 + stride;
            let (filter, cur) = (line[0], &mut line[1..]);
            hd.unfilter(filter, cur, &prev)?;
            hd.pixels(cur, pw, deep, |i, p| {
                let o = ((y0 + r * dy) * w + x0 + i * dx) * px;
                out.data[o..o + px].copy_from_slice(p);
            })?;
            prev.copy_from_slice(cur);
        }
    }
    ops::through(out, how.fit, how.turn(meta.turn))
}

fn chunks<'a>(d: &'a [u8], meta: &mut Meta, pixels: bool) -> Result<Head<'a>, Error> {
    let mut exif = None;
    let mut alpha = false;
    let (mut gamma, mut chrm): (Option<u32>, Option<[u32; 8]>) = (None, None);
    let (mut w, mut h, mut depth, mut kind, mut lace) = (0, 0, 0u8, 0u8, 0u8);
    let mut pal: Vec<[u8; 4]> = Vec::new();
    let mut key: Option<[u16; 3]> = None;
    let mut z: Vec<u8> = Vec::new();
    let mut at = 8;
    loop {
        let len = be32(d, at)?;
        let name = d.get(at + 4..at + 8).ok_or(Error::Short)?;
        let body = d.get(at + 8..at + 8 + len).ok_or(Error::Short)?;
        at += 12 + len;
        match name {
            b"IHDR" => {
                if len < 13 {
                    return Err(Error::Damaged);
                }
                (w, h) = (be32(body, 0)?, be32(body, 4)?);
                (depth, kind, lace) = (body[8], body[9], body[12]);
                let ok = match kind {
                    0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
                    3 => matches!(depth, 1 | 2 | 4 | 8),
                    2 | 4 | 6 => matches!(depth, 8 | 16),
                    _ => false,
                };
                if !ok || body[10] != 0 || body[11] != 0 || lace > 1 {
                    return Err(Error::Damaged);
                }
                sized(w, h)?;
            }
            b"PLTE" => pal = body.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect(),
            b"tRNS" => {
                alpha = true;
                match kind {
                    3 => pal.iter_mut().zip(body).for_each(|(p, a)| p[3] = *a),
                    0 => key = Some([be16(body, 0)?; 3]),
                    2 => key = Some([be16(body, 0)?, be16(body, 2)?, be16(body, 4)?]),
                    _ => {}
                }
            }
            b"IDAT" if !pixels => {}
            b"IDAT" => {
                z.try_reserve(len).map_err(|_| Error::Memory)?;
                z.extend_from_slice(body);
            }
            b"IEND" => break,
            // A name, a zero, the method (0), and the profile deflated.
            b"iCCP" => {
                let z = body.iter().position(|&b| b == 0).map(|n| &body[(n + 2).min(body.len())..]);
                meta.icc = z.and_then(|z| flate::unzlib(z).ok()).filter(|p| p.len() >= 128);
            }
            b"sRGB" => meta.space = "srgb",
            b"gAMA" if len >= 4 => gamma = Some(be32(body, 0)? as u32),
            b"cHRM" if len >= 32 => {
                let mut c = [0u32; 8];
                for (i, c) in c.iter_mut().enumerate() {
                    *c = be32(body, i * 4)? as u32;
                }
                chrm = Some(c);
            }
            b"eXIf" => {
                meta.turn = tiff::orientation(body).unwrap_or(1);
                exif = Some(body);
            }
            _ => {}
        }
    }
    if w == 0 {
        return Err(Error::Damaged);
    }
    // With no profile and no `sRGB`, a gamma (and primaries) is a profile's worth.
    if meta.icc.is_none() && meta.space.is_empty() {
        if let Some(g) = gamma.filter(|&g| g > 0) {
            let c = chrm.unwrap_or([31270, 32900, 64000, 33000, 30000, 60000, 15000, 6000]).map(|v| v as f64 / 1e5);
            let space = color::Space::from_png(100000.0 / g as f64, c);
            match space.name() {
                Some(name) => meta.space = name,
                None => meta.icc = Some(space.icc("PNG gAMA and cHRM")),
            }
        }
    }
    Ok(Head { w, h, depth, kind, lace, pal, key, z, alpha: alpha || matches!(kind, 4 | 6), exif })
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = flate::crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

/// RGB when every pixel is opaque, RGBA otherwise; 16 bits a sample for a
/// deep picture. Each row takes the filter whose output is smallest in sum,
/// which is the usual guess at what deflates best.
pub fn encode(im: &Image) -> Result<Vec<u8>, Error> {
    encode_with(im, None, "")
}

/// The same, with a colour profile (`iCCP`), or `sRGB` if `space` is "srgb".
pub fn encode_with(im: &Image, icc: Option<&[u8]>, space: &str) -> Result<Vec<u8>, Error> {
    let (deep, px) = (im.deep(), im.px());
    let wide = px / 4;
    let opaque = if deep {
        im.data.chunks_exact(8).all(|p| p[6] == 255 && p[7] == 255)
    } else {
        im.data.chunks_exact(4).all(|p| p[3] == 255)
    };
    let ch = if opaque { 3 } else { 4 } * wide;
    let stride = im.w * ch;
    let mut raw = bytes((stride + 1) * im.h)?;
    let mut prev = vec![0u8; stride];
    let mut cur = vec![0u8; stride];
    let mut tries = vec![vec![0u8; stride]; 5];
    for y in 0..im.h {
        let row = &im.data[y * im.w * px..(y + 1) * im.w * px];
        if deep {
            // A PNG's samples are high byte first.
            for (o, p) in cur.chunks_exact_mut(ch).zip(row.chunks_exact(8)) {
                for (o, p) in o.chunks_exact_mut(2).zip(p.chunks_exact(2)) {
                    (o[0], o[1]) = (p[1], p[0]);
                }
            }
        } else {
            for (o, p) in cur.chunks_exact_mut(ch).zip(row.chunks_exact(4)) {
                o.copy_from_slice(&p[..ch]);
            }
        }
        for i in 0..stride {
            let a = if i >= ch { cur[i - ch] } else { 0 };
            let (b, c) = (prev[i], if i >= ch { prev[i - ch] } else { 0 });
            let v = cur[i];
            tries[0][i] = v;
            tries[1][i] = v.wrapping_sub(a);
            tries[2][i] = v.wrapping_sub(b);
            tries[3][i] = v.wrapping_sub(((a as u16 + b as u16) / 2) as u8);
            tries[4][i] = v.wrapping_sub(paeth(a, b, c));
        }
        let cost = |t: &Vec<u8>| -> u64 { t.iter().map(|&v| (v as i8).unsigned_abs() as u64).sum() };
        let best = (0..5).min_by_key(|&f| cost(&tries[f])).unwrap_or(0);
        let o = y * (stride + 1);
        raw[o] = best as u8;
        raw[o + 1..o + 1 + stride].copy_from_slice(&tries[best]);
        core::mem::swap(&mut prev, &mut cur);
    }
    let mut out = Vec::new();
    out.extend(SIG);
    let mut head = Vec::new();
    head.extend((im.w as u32).to_be_bytes());
    head.extend((im.h as u32).to_be_bytes());
    head.extend([if deep { 16 } else { 8 }, if opaque { 2 } else { 6 }, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    if let Some(icc) = icc {
        let mut body = b"icc\0\0".to_vec();
        body.extend(flate::zlib(icc, 6));
        chunk(&mut out, b"iCCP", &body);
    } else if space == "srgb" {
        chunk(&mut out, b"sRGB", &[0]);
    }
    chunk(&mut out, b"IDAT", &flate::zlib(&raw, 6));
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}
