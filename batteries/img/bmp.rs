//! BMP. Reads 1, 4, 8, 16, 24 and 32 bits a pixel, with a palette, bit
//! masks or run-length coding (RLE4, RLE8), bottom-up or top-down, under any
//! of the headers from OS/2's to version 5. Writes 24 bits, or 32 with an
//! alpha mask when a pixel is not opaque.

use super::{bytes, ops, sized, Error, How, Image};
use alloc::vec::Vec;

pub fn is(d: &[u8]) -> bool {
    d.len() > 26 && d.starts_with(b"BM") && matches!(d[14], 12 | 40 | 52 | 56 | 64 | 108 | 124) && d[15] == 0
}

fn le16(d: &[u8], at: usize) -> Result<usize, Error> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or(Error::Short)
}

fn le32(d: &[u8], at: usize) -> Result<usize, Error> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or(Error::Short)
}

/// What the headers say: width, height, top-down, bits, compression, where
/// the palette is and how wide its entries are, and the four masks.
struct Head {
    w: usize,
    h: usize,
    down: bool,
    bits: usize,
    comp: usize,
    palette: usize,
    entry: usize,
    colours: usize,
    masks: [u32; 4],
}

fn head(d: &[u8]) -> Result<Head, Error> {
    let size = le32(d, 14)?;
    let mut hd =
        Head { w: 0, h: 0, down: false, bits: 0, comp: 0, palette: 14 + size, entry: 4, colours: 0, masks: [0; 4] };
    if size == 12 {
        (hd.w, hd.h, hd.bits, hd.entry) = (le16(d, 18)?, le16(d, 20)?, le16(d, 24)?, 3);
    } else {
        let (w, h) = (le32(d, 18)? as u32 as i32, le32(d, 22)? as u32 as i32);
        if w <= 0 || h == 0 || h == i32::MIN {
            return Err(Error::Damaged);
        }
        (hd.w, hd.h, hd.down) = (w as usize, h.unsigned_abs() as usize, h < 0);
        (hd.bits, hd.comp, hd.colours) = (le16(d, 28)?, le32(d, 30)?, le32(d, 46)?);
        // The masks: after a 40-byte header when it says so, in a longer one always.
        if size >= 52 || matches!(hd.comp, 3 | 6) {
            for (i, m) in hd.masks.iter_mut().enumerate().take(if size >= 56 || hd.comp == 6 { 4 } else { 3 }) {
                *m = le32(d, 54 + 4 * i)? as u32;
            }
            if size == 40 {
                hd.palette += if hd.comp == 6 { 16 } else { 12 };
            }
        }
    }
    sized(hd.w, hd.h)?;
    Ok(hd)
}

/// Width, height, and whether it has an alpha mask.
pub fn info(d: &[u8]) -> Result<(usize, usize, bool), Error> {
    let h = head(d)?;
    Ok((h.w, h.h, h.masks[3] != 0))
}

pub fn decode_as(d: &[u8], how: &How) -> Result<Image, Error> {
    let hd = head(d)?;
    let (w, h, bits) = (hd.w, hd.h, hd.bits);
    let at = le32(d, 10)?;
    let data = d.get(at..).ok_or(Error::Short)?;
    let mut sink = ops::Sink::new(w, h, false, how.fit, 1)?;
    let mut out = bytes(w * 4)?;
    // Rows are stored bottom-up unless the height is negative.
    let line = |y: usize| if hd.down { y } else { h - 1 - y };
    if bits <= 8 {
        if !matches!(bits, 1 | 4 | 8) || !matches!((hd.comp, bits), (0, _) | (1, 8) | (2, 4)) {
            return Err(Error::Unsupported);
        }
        let n = if hd.colours == 0 { 1 << bits } else { hd.colours.min(256) };
        let table = d.get(hd.palette..).ok_or(Error::Short)?;
        let pal: Vec<[u8; 4]> = table.chunks_exact(hd.entry).take(n).map(|c| [c[2], c[1], c[0], 255]).collect();
        let stride = (w * bits).div_ceil(32) * 4;
        if hd.comp == 0 && data.len() / stride < h {
            return Err(Error::Short);
        }
        let colour = |i: u8| pal.get(i as usize).unwrap_or(&[0, 0, 0, 255]);
        if hd.comp == 0 {
            for y in 0..h {
                let row = data.get(line(y) * stride..(line(y) + 1) * stride).ok_or(Error::Short)?;
                for (x, o) in out.chunks_exact_mut(4).enumerate() {
                    let bit = x * bits;
                    o.copy_from_slice(colour((row[bit / 8] >> (8 - bits - bit % 8)) & ((1u16 << bits) - 1) as u8));
                }
                sink.row(&out);
            }
        } else {
            let mut idx = bytes(w * h)?;
            // Runs: a count and a value; or 0 and then: 0 end of line, 1 end of
            // picture, 2 a jump, n ≥ 3 that many values as they are (padded to 16 bits).
            let (mut x, mut y, mut i) = (0usize, 0usize, 0usize);
            let mut set = |x: usize, y: usize, v: u8| {
                if x < w && y < h {
                    idx[line(y) * w + x] = v;
                }
            };
            while i + 1 < data.len() && y < h {
                let (n, v) = (data[i] as usize, data[i + 1]);
                i += 2;
                if n > 0 {
                    for k in 0..n {
                        set(
                            x,
                            y,
                            if bits == 8 {
                                v
                            } else if k % 2 == 0 {
                                v >> 4
                            } else {
                                v & 15
                            },
                        );
                        x += 1;
                    }
                    continue;
                }
                match v {
                    0 => (x, y) = (0, y + 1),
                    1 => break,
                    2 => {
                        let (Some(&dx), Some(&dy)) = (data.get(i), data.get(i + 1)) else { break };
                        (x, y, i) = (x + dx as usize, y + dy as usize, i + 2);
                    }
                    n => {
                        let n = n as usize;
                        let took = if bits == 8 { n } else { n.div_ceil(2) };
                        let run = data.get(i..i + took).ok_or(Error::Short)?;
                        for k in 0..n {
                            let b = run[if bits == 8 { k } else { k / 2 }];
                            set(
                                x,
                                y,
                                if bits == 8 {
                                    b
                                } else if k % 2 == 0 {
                                    b >> 4
                                } else {
                                    b & 15
                                },
                            );
                            x += 1;
                        }
                        i += took + took % 2;
                    }
                }
            }
            for row in idx.chunks_exact(w) {
                for (o, &i) in out.chunks_exact_mut(4).zip(row) {
                    o.copy_from_slice(colour(i));
                }
                sink.row(&out);
            }
        }
        return Ok(sink.done());
    }
    if !matches!(bits, 16 | 24 | 32) || !matches!(hd.comp, 0 | 3 | 6) || (bits == 24 && hd.comp != 0) {
        return Err(Error::Unsupported);
    }
    // Without masks: 5 bits each of 16, or a byte each.
    let masks = match (hd.comp, bits) {
        (0, 16) => [0x7c00, 0x03e0, 0x001f, 0],
        (0, _) => [0xff0000, 0xff00, 0xff, 0],
        _ => hd.masks,
    };
    // A mask's field as 8 bits: shifted down, then spread over the byte (to the nearest level).
    let field = |v: u32, m: u32| -> u8 {
        if m == 0 {
            return 0;
        }
        let (shift, width) = (m.trailing_zeros(), (m >> m.trailing_zeros()).trailing_ones());
        let f = (v & m) >> shift;
        if width >= 8 {
            (f >> (width - 8)) as u8
        } else {
            let top = (1 << width) - 1;
            ((f * 255 + top / 2) / top) as u8
        }
    };
    let step = bits / 8;
    let stride = (w * bits).div_ceil(32) * 4;
    if data.len() < (h - 1) * stride + w * step {
        return Err(Error::Short);
    }
    let plain = masks == [0xff0000, 0xff00, 0xff, 0];
    for y in 0..h {
        let row = data.get(line(y) * stride..line(y) * stride + w * step).ok_or(Error::Short)?;
        for (o, p) in out.chunks_exact_mut(4).zip(row.chunks_exact(step)) {
            if plain {
                o.copy_from_slice(&[p[2], p[1], p[0], 255]);
                continue;
            }
            let v = match step {
                2 => u16::from_le_bytes([p[0], p[1]]) as u32,
                3 => u32::from_le_bytes([p[0], p[1], p[2], 0]),
                _ => u32::from_le_bytes([p[0], p[1], p[2], p[3]]),
            };
            o.copy_from_slice(&[
                field(v, masks[0]),
                field(v, masks[1]),
                field(v, masks[2]),
                if masks[3] == 0 { 255 } else { field(v, masks[3]) },
            ]);
        }
        sink.row(&out);
    }
    Ok(sink.done())
}

/// 24 bits a pixel when every pixel is opaque; else 32 under a version 4
/// header whose masks say where alpha is.
pub fn encode(im: &Image) -> Result<Vec<u8>, Error> {
    let (w, h) = (im.w, im.h);
    let opaque = im.data.chunks_exact(4).all(|p| p[3] == 255);
    let (step, head) = if opaque { (3, 40) } else { (4, 108) };
    let stride = (w * step).next_multiple_of(4);
    let at = 14 + head;
    let mut out = bytes(at + stride * h)?;
    out[..2].copy_from_slice(b"BM");
    let total = out.len() as u32;
    let mut put = |o: usize, v: u32| out[o..o + 4].copy_from_slice(&v.to_le_bytes());
    put(2, total);
    put(10, at as u32);
    put(14, head as u32);
    put(18, w as u32);
    put(22, h as u32);
    // One plane; the bits a pixel; compression (3: masks).
    put(26, 1 | (step as u32 * 8) << 16);
    put(30, if opaque { 0 } else { 3 });
    put(34, (stride * h) as u32);
    // 72 dots an inch, in dots a metre.
    put(38, 2835);
    put(42, 2835);
    if !opaque {
        put(54, 0x00ff0000);
        put(58, 0x0000ff00);
        put(62, 0x000000ff);
        put(66, 0xff000000);
        put(70, u32::from_be_bytes(*b"sRGB"));
    }
    for y in 0..h {
        let row = &im.data[(h - 1 - y) * w * 4..][..w * 4];
        for (o, p) in out[at + y * stride..].chunks_exact_mut(step).zip(row.chunks_exact(4)) {
            o[..3].copy_from_slice(&[p[2], p[1], p[0]]);
            if step == 4 {
                o[3] = p[3];
            }
        }
    }
    Ok(out)
}
