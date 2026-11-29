//! Reading codes from a picture: QR codes (`qr.rs`) and barcodes (`bars.rs`).
//! The picture comes as RGBA; everything else is worked out here.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[path = "bars.rs"]
pub mod bars;
#[path = "qr.rs"]
pub mod qr;

/// A picture of dark (1) and light (0).
pub struct Img {
    pub bits: Vec<u8>,
    pub w: usize,
    pub h: usize,
}

impl Img {
    /// 1 for dark, 0 for light, -1 outside the picture.
    pub fn at(&self, x: isize, y: isize) -> i8 {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            -1
        } else {
            self.bits[y as usize * self.w + x as usize] as i8
        }
    }
}

/// The whole number at or below `x`.
pub fn fl(x: f64) -> f64 {
    let i = x as i64 as f64;
    if i > x {
        i - 1.0
    } else {
        i
    }
}

/// A square root, by Newton's method (`core` has none without `std`).
pub fn sqrt(x: f64) -> f64 {
    if x.is_nan() || x <= 0.0 {
        return 0.0;
    }
    let mut r = if x > 1.0 { x / 2.0 } else { 1.0 };
    for _ in 0..40 {
        let next = (r + x / r) / 2.0;
        if next == r {
            break;
        }
        r = next;
    }
    r
}

/// Brightness 0–255, with anything clear laid over white.
pub fn luminance(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    rgba.chunks_exact(4)
        .take(w * h)
        .map(|p| {
            let (a, y) = (p[3] as u32, (p[0] as u32 + 2 * p[1] as u32 + p[2] as u32) >> 2);
            ((y * a + 255 * (255 - a)) / 255) as u8
        })
        .collect()
}

const BLOCK: usize = 8;

/// Dark where a pixel is darker than its surroundings: thresholds from 8 × 8
/// blocks averaged over a 5 × 5 neighbourhood (ZXing's HybridBinarizer).
fn hybrid(lum: &[u8], w: usize, h: usize) -> Vec<u8> {
    if w < BLOCK * 5 || h < BLOCK * 5 {
        return otsu(lum);
    }
    let (bw, bh) = (w.div_ceil(BLOCK), h.div_ceil(BLOCK));
    let mut black = vec![0f64; bw * bh];
    for by in 0..bh {
        let y0 = (by * BLOCK).min(h - BLOCK);
        for bx in 0..bw {
            let x0 = (bx * BLOCK).min(w - BLOCK);
            let (mut sum, mut min, mut max) = (0u32, 255u8, 0u8);
            for y in y0..y0 + BLOCK {
                for &v in &lum[y * w + x0..y * w + x0 + BLOCK] {
                    sum += v as u32;
                    min = min.min(v);
                    max = max.max(v);
                }
            }
            let mut t = sum as f64 / (BLOCK * BLOCK) as f64;
            if max - min <= 24 {
                // A flat block is background unless its neighbours say otherwise.
                t = min as f64 / 2.0;
                if by > 0 && bx > 0 {
                    let near =
                        (black[(by - 1) * bw + bx] + 2.0 * black[by * bw + bx - 1] + black[(by - 1) * bw + bx - 1])
                            / 4.0;
                    if (min as f64) < near {
                        t = near;
                    }
                }
            }
            black[by * bw + bx] = t;
        }
    }
    let mut bits = vec![0u8; w * h];
    for by in 0..bh {
        let (y0, cy) = ((by * BLOCK).min(h - BLOCK), by.clamp(2, bh - 3));
        for bx in 0..bw {
            let (x0, cx) = ((bx * BLOCK).min(w - BLOCK), bx.clamp(2, bw - 3));
            let mut sum = 0.0;
            for dy in 0..5 {
                for dx in 0..5 {
                    sum += black[(cy + dy - 2) * bw + cx + dx - 2];
                }
            }
            let t = sum / 25.0;
            for y in y0..y0 + BLOCK {
                for i in y * w + x0..y * w + x0 + BLOCK {
                    bits[i] = (lum[i] as f64 <= t) as u8;
                }
            }
        }
    }
    bits
}

/// Dark below one threshold for the whole picture (Otsu's method), for
/// small or evenly lit ones.
fn otsu(lum: &[u8]) -> Vec<u8> {
    let mut hist = [0f64; 256];
    for &v in lum {
        hist[v as usize] += 1.0;
    }
    let total: f64 = (0..256).map(|i| i as f64 * hist[i]).sum();
    let (mut best, mut t, mut sum_b, mut w_b) = (0.0, 127usize, 0.0, 0.0);
    for i in 0..256 {
        w_b += hist[i];
        if w_b == 0.0 {
            continue;
        }
        let w_f = lum.len() as f64 - w_b;
        if w_f == 0.0 {
            break;
        }
        sum_b += i as f64 * hist[i];
        let d = sum_b / w_b - (total - sum_b) / w_f;
        let between = w_b * w_f * d * d;
        if between > best {
            best = between;
            t = i;
        }
    }
    lum.iter().map(|&v| (v as usize <= t) as u8).collect()
}

/// A code found in a picture: what kind (as the browser's BarcodeDetector
/// names them: `qr_code`, `ean_13`, `ean_8`, `code_128`, `code_39`, `itf`)
/// and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Code {
    pub format: &'static str,
    pub text: String,
}

/// The codes in an RGBA picture: a QR code if there is one, and a barcode
/// if there is one.
pub fn scan(rgba: &[u8], w: usize, h: usize) -> Vec<Code> {
    let mut out = Vec::new();
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return out;
    }
    let lum = luminance(rgba, w, h);
    'qr: for pass in 0..2 {
        let bits = if pass == 0 { hybrid(&lum, w, h) } else { otsu(&lum) };
        let mut img = Img { bits, w, h };
        for inverted in [false, true] {
            if inverted {
                img.bits.iter_mut().for_each(|b| *b ^= 1);
            }
            if let Some(text) = qr::locate(&img) {
                out.push(Code { format: "qr_code", text });
                break 'qr;
            }
        }
    }
    if let Some((format, text)) = bars::scan(&lum, w, h) {
        out.push(Code { format, text });
    }
    out
}

/// `scan`, laid flat for the page: a u32 count, then for each code a u32
/// length and its kind, a u32 length and its text (UTF-8). Little-endian.
pub fn scan_flat(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let codes = scan(rgba, w, h);
    let mut o = Vec::new();
    o.extend((codes.len() as u32).to_le_bytes());
    for c in &codes {
        for s in [c.format.as_bytes(), c.text.as_bytes()] {
            o.extend((s.len() as u32).to_le_bytes());
            o.extend(s);
        }
    }
    o
}
