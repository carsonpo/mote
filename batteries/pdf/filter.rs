//! The filters a stream's data is encoded with (ISO 32000-1, 7.4): Flate,
//! LZW, ASCII85, ASCIIHex and RunLength, with the predictors of Flate and
//! LZW. A picture's own codecs (DCT, JPX, CCITTFax, JBIG2) are left as they
//! are: a picture is handed out in its own format.

use super::obj::{Dict, Obj};
use alloc::vec::Vec;

/// What was decoded, and the filter it stopped at (a picture's codec), if any.
pub struct Decoded {
    pub data: Vec<u8>,
    pub stopped: Option<(Vec<u8>, Dict)>,
}

/// Decodes `data` through each filter in turn: (its name, its parameters).
/// A filter that breaks off gives what it read up to there, as readers do.
pub fn decode(data: &[u8], filters: &[(Vec<u8>, Dict)]) -> Result<Decoded, &'static str> {
    let mut cur: Option<Vec<u8>> = None;
    for (i, (name, parms)) in filters.iter().enumerate() {
        let input: &[u8] = cur.as_deref().unwrap_or(data);
        let out = match name.as_slice() {
            b"FlateDecode" | b"Fl" => predict(flate(input), parms)?,
            b"LZWDecode" | b"LZW" => {
                let early = parms.get(b"EarlyChange").as_int().unwrap_or(1) != 0;
                predict(lzw(input, early), parms)?
            }
            b"ASCII85Decode" | b"A85" => ascii85(input),
            b"ASCIIHexDecode" | b"AHx" => ascii_hex(input),
            b"RunLengthDecode" | b"RL" => run_length(input),
            b"Crypt" => input.to_vec(),
            b"DCTDecode" | b"DCT" | b"JPXDecode" | b"CCITTFaxDecode" | b"CCF" | b"JBIG2Decode" => {
                let _ = i;
                return Ok(Decoded {
                    data: cur.unwrap_or_else(|| data.to_vec()),
                    stopped: Some((name.clone(), parms.clone())),
                });
            }
            _ => return Err("a stream is encoded with a filter that is not one of PDF's"),
        };
        cur = Some(out);
    }
    Ok(Decoded { data: cur.unwrap_or_else(|| data.to_vec()), stopped: None })
}

/// The filters of a stream's dictionary, with their parameters (both may be
/// one or a list). `resolve` follows references.
pub fn filters_of(d: &Dict, resolve: &dyn Fn(&Obj) -> Obj) -> Vec<(Vec<u8>, Dict)> {
    let f = resolve(d.get(b"Filter"));
    let p = resolve(d.get(b"DecodeParms"));
    let p = if matches!(p, Obj::Null) { resolve(d.get(b"DP")) } else { p };
    let names: Vec<Vec<u8>> = match &f {
        Obj::Name(n) => alloc::vec![n.clone()],
        Obj::Arr(xs) => xs.iter().filter_map(|x| resolve(x).as_name().map(|n| n.to_vec())).collect(),
        _ => Vec::new(),
    };
    names
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            let parms = match &p {
                Obj::Dict(d) if i == 0 => d.clone(),
                Obj::Arr(xs) => match xs.get(i).map(resolve) {
                    Some(Obj::Dict(d)) => d,
                    _ => Dict::default(),
                },
                _ => Dict::default(),
            };
            (n, parms)
        })
        .collect()
}

/// Inflates, with or without zlib's wrapper; what a damaged stream gives
/// before it breaks is kept.
pub fn flate(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let wrapped = d.len() >= 2 && d[0] & 15 == 8 && (d[0] as u32 * 256 + d[1] as u32) % 31 == 0;
    let _ = super::flate::inflate_into(if wrapped { &d[2..] } else { d }, &mut out);
    if out.is_empty() && wrapped {
        let _ = super::flate::inflate_into(d, &mut out);
    }
    out
}

/// LZW (7.4.4) with codes of 9 to 12 bits. `early`: the code grows one code
/// early, as is the default.
pub fn lzw(d: &[u8], early: bool) -> Vec<u8> {
    let mut out = Vec::new();
    // Each code's string, as (the code before it, its last byte, where it starts in `out`, length).
    let mut table: Vec<(usize, usize)> = Vec::with_capacity(4096);
    let reset = |t: &mut Vec<(usize, usize)>| {
        t.clear();
        for _ in 0..258 {
            t.push((0, 0));
        }
    };
    reset(&mut table);
    let mut width = 9;
    let (mut bits, mut n) = (0u32, 0u32);
    let mut prev: Option<(usize, usize)> = None;
    let mut at = 0;
    loop {
        while n < width && at < d.len() {
            bits = bits << 8 | d[at] as u32;
            n += 8;
            at += 1;
        }
        if n < width {
            break;
        }
        let code = ((bits >> (n - width)) & ((1 << width) - 1)) as usize;
        n -= width;
        if code == 256 {
            reset(&mut table);
            width = 9;
            prev = None;
            continue;
        }
        if code == 257 {
            break;
        }
        let start = out.len();
        if code < 256 {
            out.push(code as u8);
        } else if code < table.len() {
            let (s, l) = table[code];
            for k in 0..l {
                let b = out[s + k];
                out.push(b);
            }
        } else if let Some((s, l)) = prev {
            // The code being made: the last string and its own first byte.
            for k in 0..l {
                let b = out[s + k];
                out.push(b);
            }
            let b = out[s];
            out.push(b);
        } else {
            break;
        }
        if let Some((s, l)) = prev {
            if table.len() < 4096 {
                // (The previous string, and this one's first byte, are next to each other in `out`.)
                let _ = s;
                table.push((start - l, l + 1));
            }
        }
        prev = Some((start, out.len() - start));
        let grow = table.len() + early as usize;
        width = if grow >= 2048 {
            12
        } else if grow >= 1024 {
            11
        } else if grow >= 512 {
            10
        } else {
            9
        };
    }
    out
}

pub fn ascii85(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = [0u32; 5];
    let mut k = 0;
    let mut i = 0;
    // (A `<~` at the start is the format's own opening.)
    if d.starts_with(b"<~") {
        i = 2;
    }
    while i < d.len() {
        let c = d[i];
        i += 1;
        match c {
            b'~' => break,
            b'z' if k == 0 => out.extend_from_slice(&[0; 4]),
            b'!'..=b'u' => {
                group[k] = (c - b'!') as u32;
                k += 1;
                if k == 5 {
                    let v = group.iter().fold(0u32, |v, g| v.wrapping_mul(85).wrapping_add(*g));
                    out.extend_from_slice(&v.to_be_bytes());
                    k = 0;
                }
            }
            _ => {}
        }
    }
    if k > 1 {
        for g in group.iter_mut().skip(k) {
            *g = 84;
        }
        let v = group.iter().fold(0u32, |v, g| v.wrapping_mul(85).wrapping_add(*g));
        out.extend_from_slice(&v.to_be_bytes()[..k - 1]);
    }
    out
}

pub fn ascii_hex(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut half: Option<u8> = None;
    for &c in d {
        let v = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            b'>' => break,
            _ => continue,
        };
        match half.take() {
            Some(h) => out.push(h << 4 | v),
            None => half = Some(v),
        }
    }
    if let Some(h) = half {
        out.push(h << 4);
    }
    out
}

pub fn run_length(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let n = d[i] as usize;
        i += 1;
        if n == 128 {
            break;
        }
        if n < 128 {
            let end = (i + n + 1).min(d.len());
            out.extend_from_slice(&d[i..end]);
            i = end;
        } else if i < d.len() {
            for _ in 0..257 - n {
                out.push(d[i]);
            }
            i += 1;
        }
    }
    out
}

/// Undoes a predictor (7.4.4.4): 2 is TIFF's, 10 and up are PNG's (each row
/// says its own).
fn predict(d: Vec<u8>, p: &Dict) -> Result<Vec<u8>, &'static str> {
    let predictor = p.get(b"Predictor").as_int().unwrap_or(1);
    if predictor <= 1 {
        return Ok(d);
    }
    let colors = p.get(b"Colors").as_int().unwrap_or(1).clamp(1, 32) as usize;
    let bpc = p.get(b"BitsPerComponent").as_int().unwrap_or(8).clamp(1, 16) as usize;
    let columns = p.get(b"Columns").as_int().unwrap_or(1).clamp(1, 1 << 20) as usize;
    let bpp = (colors * bpc).div_ceil(8);
    let row = (colors * bpc * columns).div_ceil(8);
    if predictor == 2 {
        let mut d = d;
        if bpc == 8 {
            for r in d.chunks_mut(row) {
                for i in bpp..r.len() {
                    r[i] = r[i].wrapping_add(r[i - bpp]);
                }
            }
        } else if bpc == 16 {
            for r in d.chunks_mut(row) {
                let mut i = bpp;
                while i + 1 < r.len() {
                    let v = u16::from_be_bytes([r[i], r[i + 1]])
                        .wrapping_add(u16::from_be_bytes([r[i - bpp], r[i + 1 - bpp]]));
                    r[i..i + 2].copy_from_slice(&v.to_be_bytes());
                    i += 2;
                }
            }
        }
        return Ok(d);
    }
    let mut out = Vec::with_capacity(d.len());
    let mut prior = alloc::vec![0u8; row];
    for chunk in d.chunks(row + 1) {
        if chunk.len() < 2 {
            break;
        }
        let kind = chunk[0];
        let mut cur = chunk[1..].to_vec();
        cur.resize(row, 0);
        for i in 0..row {
            let a = if i >= bpp { cur[i - bpp] } else { 0 } as i32;
            let b = prior[i] as i32;
            let c = if i >= bpp { prior[i - bpp] } else { 0 } as i32;
            let add = match kind {
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => 0,
            };
            cur[i] = (cur[i] as i32 + add) as u8;
        }
        out.extend_from_slice(&cur);
        prior = cur;
    }
    Ok(out)
}
