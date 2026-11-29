//! What a file says about its picture, without decoding it: its kind, size
//! and depth, its colour space, and what the camera wrote (Exif). The answer
//! is JSON, for the page to read.

use super::tiff::{self, Tiff};
use super::{bmp, color, format, gif, jpeg, png, webp, Error, Format, Meta};
use alloc::vec::Vec;

/// A JSON object, written field by field.
struct Json {
    out: Vec<u8>,
}

impl Json {
    fn key(&mut self, k: &str) {
        if self.out.last() != Some(&b'{') {
            self.out.push(b',');
        }
        self.out.push(b'"');
        self.out.extend_from_slice(k.as_bytes());
        self.out.extend_from_slice(b"\":");
    }

    fn raw(&mut self, k: &str, v: &str) {
        self.key(k);
        self.out.extend_from_slice(v.as_bytes());
    }

    fn flag(&mut self, k: &str, v: bool) {
        self.raw(k, if v { "true" } else { "false" });
    }

    /// Text: what can be shown of it, without the zeros and spaces files pad with.
    fn text(&mut self, k: &str, v: &[u8]) {
        self.key(k);
        self.out.push(b'"');
        let end = v.iter().position(|&b| b == 0).unwrap_or(v.len());
        let shown = match core::str::from_utf8(&v[..end]) {
            Ok(s) => s.trim(),
            Err(_) => "",
        };
        for c in shown.chars().filter(|c| !c.is_control()) {
            if c == '"' || c == '\\' {
                self.out.push(b'\\');
            }
            let mut b = [0; 4];
            self.out.extend_from_slice(c.encode_utf8(&mut b).as_bytes());
        }
        // (Not UTF-8: the plain letters of it.)
        if shown.is_empty() {
            self.out.extend(v[..end].iter().filter(|b| (32..127).contains(*b) && **b != b'"' && **b != b'\\'));
            while self.out.last() == Some(&b' ') {
                self.out.pop();
            }
        }
        self.out.push(b'"');
    }

    /// A number, with up to nine places after the point.
    fn num(&mut self, k: &str, v: f64) {
        self.key(k);
        let v = if v.is_finite() { v } else { 0.0 };
        if v < 0.0 {
            self.out.push(b'-');
        }
        let v = if v < 0.0 { -v } else { v }.min(1e15);
        let mut whole = v as u64;
        let mut part = ((v - whole as f64) * 1e9 + 0.5) as u64;
        if part >= 1_000_000_000 {
            (whole, part) = (whole + 1, 0);
        }
        let digits = |out: &mut Vec<u8>, mut n: u64, least: usize| {
            let mut b = [b'0'; 20];
            let mut i = 20;
            while n > 0 || 20 - i < least {
                i -= 1;
                b[i] = b'0' + (n % 10) as u8;
                n /= 10;
            }
            out.extend_from_slice(&b[i..]);
        };
        digits(&mut self.out, whole, 1);
        if part > 0 {
            self.out.push(b'.');
            digits(&mut self.out, part, 9);
            while self.out.last() == Some(&b'0') {
                self.out.pop();
            }
        }
    }
}

/// The Exif fields of a TIFF block, as one object. Text that is not there is
/// "", a number 0; a place is `null` unless the file gives one.
fn exif(j: &mut Json, block: Option<&[u8]>) {
    j.key("exif");
    j.out.push(b'{');
    let opened = block.and_then(Tiff::open);
    let t = opened.map(|o| o.0);
    let first = opened.map(|o| t.unwrap().entries(o.1).0).unwrap_or_default();
    let find = |es: &[tiff::Entry], tag: u16| es.iter().find(|e| e.tag == tag).copied();
    // The camera's own directory, and the one for where it was.
    let sub = |tag: u16| -> Vec<tiff::Entry> {
        match (t, find(&first, tag)) {
            (Some(t), Some(e)) => t.entries(t.int(&e, 0)).0,
            _ => Vec::new(),
        }
    };
    let (cam, gps) = (sub(34665), sub(34853));
    let text = |j: &mut Json, k: &str, es: &[tiff::Entry], tag: u16| {
        let v = find(es, tag).filter(|e| e.kind == 2).map(|e| t.unwrap().raw(&e)).unwrap_or(&[]);
        j.text(k, v);
    };
    let num = |es: &[tiff::Entry], tag: u16, i: usize| find(es, tag).map(|e| t.unwrap().num(&e, i)).unwrap_or(0.0);
    text(j, "make", &first, 271);
    text(j, "model", &first, 272);
    text(j, "lens", &cam, 42036);
    text(j, "software", &first, 305);
    text(j, "artist", &first, 315);
    text(j, "copyright", &first, 33432);
    // When it was taken, or failing that when the file was written: "2024:05:17 14:03:22".
    let taken = if find(&cam, 36867).is_some() { (&cam, 36867) } else { (&first, 306) };
    text(j, "taken", taken.0, taken.1);
    j.num("iso", num(&cam, 34855, 0));
    j.num("exposure", num(&cam, 33434, 0));
    j.num("aperture", num(&cam, 33437, 0));
    j.num("focal", num(&cam, 37386, 0));
    j.num("focal35", num(&cam, 41989, 0));
    j.num("bias", num(&cam, 37380, 0));
    j.flag("flash", num(&cam, 37385, 0) as u32 & 1 == 1);
    // Degrees, minutes and seconds, and which side of the line.
    let place = |tag: u16, side: u16, minus: u8| -> Option<f64> {
        let e = find(&gps, tag).filter(|e| e.count >= 3)?;
        let t = t?;
        let v = t.num(&e, 0) + t.num(&e, 1) / 60.0 + t.num(&e, 2) / 3600.0;
        let south = find(&gps, side).is_some_and(|e| t.raw(&e).first() == Some(&minus));
        Some(if south { -v } else { v })
    };
    match (place(2, 1, b'S'), place(4, 3, b'W')) {
        (Some(lat), Some(lon)) => {
            j.num("lat", lat);
            j.num("lon", lon);
        }
        _ => {
            j.raw("lat", "null");
            j.raw("lon", "null");
        }
    }
    match find(&gps, 6) {
        Some(_) => j.num("alt", num(&gps, 6, 0) * if num(&gps, 5, 0) == 1.0 { -1.0 } else { 1.0 }),
        None => j.raw("alt", "null"),
    }
    j.out.push(b'}');
}

/// The size of the largest picture an AVIF or HEIC says it holds (`ispe`), and which of the two it is.
fn heif(d: &[u8]) -> Option<(&'static str, usize, usize)> {
    if d.get(4..8)? != b"ftyp" {
        return None;
    }
    let brands = d.get(8..(u32::from_be_bytes([d[0], d[1], d[2], d[3]]) as usize).min(d.len()))?;
    let has = |b: &[u8; 4]| brands.chunks_exact(4).any(|c| c == b);
    let kind = if has(b"avif") || has(b"avis") {
        "avif"
    } else if has(b"heic") || has(b"heix") || has(b"mif1") || has(b"msf1") || has(b"hevc") {
        "heic"
    } else {
        return None;
    };
    let mut best = (0, 0);
    for at in 0..d.len().min(1 << 20).saturating_sub(16) {
        if &d[at..at + 4] == b"ispe" {
            let v = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as usize;
            let (w, h) = (v(at + 8), v(at + 12));
            if w * h > best.0 * best.1 {
                best = (w, h);
            }
        }
    }
    // A clean aperture says how much of that is the picture: width and height as fractions.
    if let Some(at) = (0..d.len().min(1 << 20).saturating_sub(24)).find(|&at| &d[at..at + 4] == b"clap") {
        let v = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as usize;
        let (w, h) = (v(at + 4) / v(at + 8).max(1), v(at + 12) / v(at + 16).max(1));
        if w > 0 && h > 0 && w <= best.0 && h <= best.1 {
            best = (w, h);
        }
    }
    Some((kind, best.0, best.1))
}

/// `{format, width, height, depth, alpha, frames, space, orientation, own,
/// preview, exif: {…}}`. Width and height are as `decode` gives them: upright.
pub fn info(d: &[u8]) -> Result<Vec<u8>, Error> {
    let mut meta = Meta { turn: 1, ..Meta::default() };
    // (name, width, height, depth, alpha, frames, read by this battery, a raw file's preview)
    let mut block: Option<&[u8]> = None;
    let (name, w, h, depth, alpha, frames, own, preview) = match format(d) {
        Some(Format::Png) => {
            let hd = png::head(d, &mut meta)?;
            block = hd.exif;
            ("png", hd.w, hd.h, if hd.depth == 16 { 16 } else { 8 }, hd.alpha, 1, true, false)
        }
        Some(Format::Jpeg) => {
            let (w, h, x) = jpeg::info(d, &mut meta)?;
            block = x;
            ("jpeg", w, h, 8, false, 1, true, false)
        }
        Some(Format::Gif) => {
            let (w, h, n, clear) = gif::info(d)?;
            ("gif", w, h, 8, clear, n, true, false)
        }
        Some(Format::Bmp) => {
            let (w, h, a) = bmp::info(d)?;
            ("bmp", w, h, 8, a, 1, true, false)
        }
        Some(Format::Webp) => {
            let p = webp::parts(d)?;
            meta.icc = p.icc.map(|i| i.to_vec());
            meta.turn = p.exif.and_then(tiff::orientation).unwrap_or(1);
            block = p.exif;
            ("webp", p.w, p.h, 8, p.alpha, 1, p.lossless.is_some() && !p.moving, false)
        }
        Some(Format::Tiff) => {
            let (t, first) = Tiff::open(d).ok_or(Error::Damaged)?;
            let dir = tiff::dir(&t, first).0;
            meta.turn = dir.turn;
            meta.icc = dir.icc.map(|p| p.to_vec());
            block = Some(d);
            ("tiff", dir.w, dir.h, if dir.bits >= 16 { 16 } else { 8 }, dir.alpha(), 1, true, false)
        }
        Some(Format::Raw) => {
            let (w, h) = match tiff::preview_of(d)? {
                Ok(file) => {
                    let (w, h, x) = jpeg::info(file, &mut meta)?;
                    block = x;
                    (w, h)
                }
                Err(dir) => {
                    meta.icc = dir.icc.map(|p| p.to_vec());
                    (dir.w, dir.h)
                }
            };
            // The file's own directories know more than its preview's.
            if let Some((t, first)) = Tiff::open(d) {
                block = Some(d);
                if meta.turn <= 1 {
                    meta.turn = tiff::dir(&t, first).0.turn;
                }
            }
            ("raw", w, h, 8, false, 1, true, true)
        }
        None => {
            let (kind, w, h) = heif(d).ok_or(Error::Unknown)?;
            (kind, w, h, 8, false, 1, false, false)
        }
    };
    let (w, h) = if meta.turn >= 5 { (h, w) } else { (w, h) };
    let mut j = Json { out: alloc::vec![b'{'] };
    j.text("format", name.as_bytes());
    j.num("width", w as f64);
    j.num("height", h as f64);
    j.num("depth", depth as f64);
    j.flag("alpha", alpha);
    j.num("frames", frames as f64);
    match &meta.icc {
        Some(icc) => j.text("space", &color::name(icc)),
        None => j.text("space", meta.space.as_bytes()),
    }
    j.num("orientation", meta.turn as f64);
    j.flag("own", own);
    j.flag("preview", preview);
    exif(&mut j, block);
    j.out.push(b'}');
    Ok(j.out)
}
