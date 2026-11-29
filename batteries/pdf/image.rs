//! Pictures in a PDF (8.9): a JPEG goes in as its own bytes (DCTDecode), a
//! PNG with no transparency and no interlacing as its own compressed data
//! (FlateDecode with PNG's predictors), and any other picture as pixels
//! (what the img battery decoded), deflated, its alpha as a soft mask.
//! Out again: a JPEG as it is, a JPEG 2000 as it is, anything else as a PNG.

use super::obj::{Dict, Obj};
use alloc::vec::Vec;

/// A picture ready to be an image XObject: its dictionary and data, and
/// its soft mask's, if any.
pub struct Xobj {
    pub width: u32,
    pub height: u32,
    pub dict: Dict,
    pub data: Vec<u8>,
    pub mask: Option<(Dict, Vec<u8>)>,
}

fn be16(d: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]) as u32)
}
fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// A JPEG's size and number of components, from its frame header; and
/// whether Adobe's marker is there (its CMYK is then stored inverted).
pub fn jpeg_info(d: &[u8]) -> Option<(u32, u32, u32, bool)> {
    if d.get(0..2) != Some(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2;
    let mut adobe = false;
    while at + 4 <= d.len() {
        if d[at] != 0xff {
            at += 1;
            continue;
        }
        let marker = d[at + 1];
        if marker == 0xff {
            at += 1;
            continue;
        }
        if marker == 0xd8 || (0xd0..=0xd7).contains(&marker) || marker == 0x01 {
            at += 2;
            continue;
        }
        let len = be16(d, at + 2)? as usize;
        if marker == 0xee && d.get(at + 4..at + 9) == Some(b"Adobe") {
            adobe = true;
        }
        // A frame header: any of c0 to cf but DHT (c4), JPG (c8) and DAC (cc).
        if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let h = be16(d, at + 5)?;
            let w = be16(d, at + 7)?;
            let n = *d.get(at + 9)? as u32;
            return Some((w, h, n, adobe));
        }
        if marker == 0xda {
            return None;
        }
        at += 2 + len;
    }
    None
}

pub fn is_png(d: &[u8]) -> bool {
    d.get(0..8) == Some(&[0x89, b'P', b'N', b'G', 13, 10, 26, 10])
}

/// A picture file's size, without decoding it (JPEG or PNG), for laying it out.
pub fn size_of(d: &[u8]) -> Option<(u32, u32)> {
    if let Some((w, h, _, _)) = jpeg_info(d) {
        return Some((w, h));
    }
    if is_png(d) {
        return Some((be32(d, 16)?, be32(d, 20)?));
    }
    None
}

/// A JPEG as an image XObject, its bytes as they are.
pub fn from_jpeg(d: &[u8]) -> Option<Xobj> {
    let (w, h, n, adobe) = jpeg_info(d)?;
    let space = match n {
        1 => "DeviceGray",
        3 => "DeviceRGB",
        4 => "DeviceCMYK",
        _ => return None,
    };
    let mut dict = Dict::default()
        .with(b"Type", Obj::name("XObject"))
        .with(b"Subtype", Obj::name("Image"))
        .with(b"Width", Obj::Int(w as i64))
        .with(b"Height", Obj::Int(h as i64))
        .with(b"ColorSpace", Obj::name(space))
        .with(b"BitsPerComponent", Obj::Int(8))
        .with(b"Filter", Obj::name("DCTDecode"));
    if n == 4 && adobe {
        dict.set(b"Decode", Obj::Arr((0..4).flat_map(|_| [Obj::Int(1), Obj::Int(0)]).collect()));
    }
    Some(Xobj { width: w, height: h, dict, data: d.to_vec(), mask: None })
}

/// A PNG whose compressed data a PDF takes as it is: not interlaced, with
/// no alpha (gray, RGB or a palette, and no `tRNS`). `None` otherwise: it
/// is then decoded to pixels first.
pub fn from_png(d: &[u8]) -> Option<Xobj> {
    if !is_png(d) {
        return None;
    }
    let mut at = 8;
    let (mut w, mut h, mut depth, mut kind) = (0, 0, 0, 0);
    let mut palette: Option<&[u8]> = None;
    let mut idat = Vec::new();
    while at + 8 <= d.len() {
        let len = be32(d, at)? as usize;
        let tag = d.get(at + 4..at + 8)?;
        let body = d.get(at + 8..at + 8 + len)?;
        match tag {
            b"IHDR" => {
                w = be32(body, 0)?;
                h = be32(body, 4)?;
                depth = *body.get(8)? as u32;
                kind = *body.get(9)?;
                if *body.get(12)? != 0 {
                    return None;
                }
            }
            b"PLTE" => palette = Some(body),
            b"tRNS" => return None,
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    let (space, colors) = match kind {
        0 => (Obj::name("DeviceGray"), 1),
        2 => (Obj::name("DeviceRGB"), 3),
        3 => {
            let p = palette?;
            let n = (p.len() / 3).clamp(1, 256);
            let table = Obj::Str(p[..n * 3].to_vec());
            (Obj::Arr(alloc::vec![Obj::name("Indexed"), Obj::name("DeviceRGB"), Obj::Int(n as i64 - 1), table]), 1)
        }
        _ => return None,
    };
    if w == 0 || h == 0 || idat.is_empty() || (kind == 2 && depth < 8) {
        return None;
    }
    let parms = Dict::default()
        .with(b"Predictor", Obj::Int(15))
        .with(b"Colors", Obj::Int(colors))
        .with(b"BitsPerComponent", Obj::Int(depth as i64))
        .with(b"Columns", Obj::Int(w as i64));
    let dict = Dict::default()
        .with(b"Type", Obj::name("XObject"))
        .with(b"Subtype", Obj::name("Image"))
        .with(b"Width", Obj::Int(w as i64))
        .with(b"Height", Obj::Int(h as i64))
        .with(b"ColorSpace", space)
        .with(b"BitsPerComponent", Obj::Int(depth as i64))
        .with(b"Filter", Obj::name("FlateDecode"))
        .with(b"DecodeParms", Obj::Dict(parms));
    Some(Xobj { width: w, height: h, dict, data: idat, mask: None })
}

/// Pixels (8-bit RGBA, or 16-bit with `deep`, low byte first) as an image
/// XObject: RGB, and its alpha as a soft mask when any pixel is not opaque.
pub fn from_pixels(w: u32, h: u32, px: &[u8], deep: bool) -> Option<Xobj> {
    let step = if deep { 8 } else { 4 };
    let n = w as usize * h as usize;
    if w == 0 || h == 0 || px.len() < n * step {
        return None;
    }
    let mut rgb = Vec::with_capacity(n * 3);
    let mut alpha = Vec::with_capacity(n);
    let mut clear = false;
    for p in px.chunks_exact(step).take(n) {
        let a = if deep {
            rgb.extend_from_slice(&[p[1], p[3], p[5]]);
            p[7]
        } else {
            rgb.extend_from_slice(&p[..3]);
            p[3]
        };
        alpha.push(a);
        clear |= a != 255;
    }
    let base = |space: &str| {
        Dict::default()
            .with(b"Type", Obj::name("XObject"))
            .with(b"Subtype", Obj::name("Image"))
            .with(b"Width", Obj::Int(w as i64))
            .with(b"Height", Obj::Int(h as i64))
            .with(b"ColorSpace", Obj::name(space))
            .with(b"BitsPerComponent", Obj::Int(8))
            .with(b"Filter", Obj::name("FlateDecode"))
    };
    let mask = if clear { Some((base("DeviceGray"), super::flate::zlib(&alpha, 6))) } else { None };
    Some(Xobj { width: w, height: h, dict: base("DeviceRGB"), data: super::flate::zlib(&rgb, 6), mask })
}

/// A PNG file of 8-bit samples: gray, gray and alpha, RGB or RGBA (`channels` 1 to 4).
pub fn png(w: u32, h: u32, channels: u8, samples: &[u8]) -> Vec<u8> {
    let row = w as usize * channels as usize;
    let mut raw = Vec::with_capacity((row + 1) * h as usize);
    for r in 0..h as usize {
        raw.push(0);
        let from = (r * row).min(samples.len());
        let to = (from + row).min(samples.len());
        raw.extend_from_slice(&samples[from..to]);
        raw.resize(raw.len() + row - (to - from), 0);
    }
    let mut out = alloc::vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let mut chunk = |tag: &[u8], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        let crc = super::flate::crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    };
    let kind = [0u8, 0, 4, 2, 6][channels.clamp(1, 4) as usize];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, kind, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &super::flate::zlib(&raw, 6));
    chunk(b"IEND", &[]);
    out
}
