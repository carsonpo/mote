//! A font file as read: its tables, characters to glyphs, advances,
//! outlines, and a line of text as glyphs. The font battery's calls are
//! made of these, and the pdf battery measures and embeds fonts with them.

use super::{cff, otl};
use alloc::string::String;
use alloc::vec::Vec;

// A font's numbers are big-endian. Each read is checked: a font is a file
// from anywhere.
pub fn u8_at(d: &[u8], at: usize) -> Option<usize> {
    d.get(at).map(|b| *b as usize)
}
pub fn u16_at(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes(d.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize)
}
pub fn i16_at(d: &[u8], at: usize) -> Option<i32> {
    Some(i16::from_be_bytes(d.get(at..at.checked_add(2)?)?.try_into().ok()?) as i32)
}
pub fn u32_at(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}
/// The rest of a table from `at`, or nothing when `at` is outside it.
pub fn from(d: &[u8], at: usize) -> Option<&[u8]> {
    d.get(at..)
}

/// What a call answers with, written little-endian.
#[derive(Default)]
pub struct Out(pub Vec<u8>);
impl Out {
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn text(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
    }
}

/// A piece of an outline. A `Move` starts a contour; every contour is closed.
#[derive(Clone, Copy)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Curve(f32, f32, f32, f32, f32, f32),
}

/// One face of a font file: the file, and where its tables are.
pub struct Font<'a> {
    pub d: &'a [u8],
    /// Each table's tag, where it starts in the file and how long it is.
    pub tables: Vec<([u8; 4], usize, usize)>,
    pub faces: usize,
    /// Where this face's directory of tables is in the file.
    pub base: usize,
    pub units: usize,
    pub glyphs: usize,
    long_loca: bool,
    hmetrics: usize,
    /// The chosen `cmap` subtable, its format, and whether it is a symbol
    /// font's (whose characters sit at U+F000 and up).
    cmap: (&'a [u8], usize, bool),
}

impl<'a> Font<'a> {
    /// Opens face `index` of a plain font or a collection (not a WOFF: see `sfnt::unwoff`).
    pub fn open(d: &'a [u8], index: usize) -> Result<Font<'a>, u32> {
        let magic = d.get(0..4).ok_or(1u32)?;
        let (base, faces) = if magic == b"ttcf" {
            let n = u32_at(d, 8).ok_or(2u32)?;
            if index >= n {
                return Err(4);
            }
            (u32_at(d, 12 + index * 4).ok_or(2u32)?, n)
        } else {
            if index > 0 {
                return Err(4);
            }
            (0, 1)
        };
        let magic = d.get(base..base + 4).ok_or(2u32)?;
        if magic != [0, 1, 0, 0] && magic != b"OTTO" && magic != b"true" {
            return Err(if base == 0 { 1 } else { 2 });
        }
        let n = u16_at(d, base + 4).ok_or(2u32)?;
        let mut tables = Vec::with_capacity(n);
        for i in 0..n {
            let r = base + 12 + i * 16;
            let tag: [u8; 4] = d.get(r..r + 4).ok_or(2u32)?.try_into().map_err(|_| 2u32)?;
            let (at, len) = (u32_at(d, r + 8).ok_or(2u32)?, u32_at(d, r + 12).ok_or(2u32)?);
            if at.checked_add(len).map_or(true, |end| end > d.len()) {
                return Err(2);
            }
            tables.push((tag, at, len));
        }
        let mut f =
            Font { d, tables, faces, base, units: 0, glyphs: 0, long_loca: false, hmetrics: 0, cmap: (&[], 0, false) };
        let head = f.table(b"head").ok_or(2u32)?;
        f.units = u16_at(head, 18).ok_or(2u32)?;
        f.long_loca = i16_at(head, 50).ok_or(2u32)? != 0;
        f.glyphs = u16_at(f.table(b"maxp").ok_or(2u32)?, 4).ok_or(2u32)?;
        f.hmetrics = f.table(b"hhea").and_then(|t| u16_at(t, 34)).ok_or(2u32)?;
        if f.units == 0 || f.table(b"hmtx").is_none() {
            return Err(2);
        }
        f.cmap = f.pick_cmap().ok_or(2u32)?;
        Ok(f)
    }

    pub fn table(&self, tag: &[u8; 4]) -> Option<&'a [u8]> {
        let t = self.tables.iter().find(|t| &t.0 == tag)?;
        self.d.get(t.1..t.1 + t.2)
    }

    /// The best of the `cmap`'s subtables: all of Unicode before the first
    /// 65,536 characters, those before a symbol font's or an old Mac's.
    fn pick_cmap(&self) -> Option<(&'a [u8], usize, bool)> {
        let t = self.table(b"cmap")?;
        let mut best: Option<(usize, &[u8], usize, bool)> = None;
        for i in 0..u16_at(t, 2)? {
            let r = 4 + i * 8;
            let (platform, encoding) = (u16_at(t, r)?, u16_at(t, r + 2)?);
            let Some(sub) = from(t, u32_at(t, r + 4)?) else { continue };
            let Some(format) = u16_at(sub, 0) else { continue };
            if !matches!(format, 0 | 4 | 6 | 12 | 13) {
                continue;
            }
            let score = match (platform, encoding) {
                (3, 10) | (0, 4) | (0, 6) => 6,
                (3, 1) => 5,
                (0, _) => 4,
                (3, 0) => 3,
                (1, 0) => 2,
                _ => 1,
            };
            if best.map_or(true, |b| score > b.0) {
                best = Some((score, sub, format, platform == 3 && encoding == 0));
            }
        }
        best.map(|b| (b.1, b.2, b.3))
    }

    /// The glyph for a character; 0 (the font's "no such glyph") if it has none.
    pub fn glyph(&self, c: u32) -> usize {
        let (t, format, symbol) = self.cmap;
        let g = self.mapped(t, format, c as usize).unwrap_or(0);
        if g == 0 && symbol && c < 256 {
            return self.mapped(t, format, c as usize + 0xf000).unwrap_or(0);
        }
        if g < self.glyphs {
            g
        } else {
            0
        }
    }

    fn mapped(&self, t: &[u8], format: usize, c: usize) -> Option<usize> {
        match format {
            0 => {
                if c < 256 {
                    u8_at(t, 6 + c)
                } else {
                    None
                }
            }
            4 => {
                if c > 0xffff {
                    return None;
                }
                let n = u16_at(t, 6)? / 2;
                let (ends, starts) = (14, 16 + n * 2);
                let (deltas, ranges) = (starts + n * 2, starts + n * 4);
                // The first segment that ends at or after `c`.
                let (mut lo, mut hi) = (0, n);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if u16_at(t, ends + mid * 2)? < c {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if lo == n {
                    return None;
                }
                let start = u16_at(t, starts + lo * 2)?;
                if c < start {
                    return None;
                }
                let delta = u16_at(t, deltas + lo * 2)?;
                let range = u16_at(t, ranges + lo * 2)?;
                if range == 0 {
                    return Some((c + delta) & 0xffff);
                }
                let g = u16_at(t, ranges + lo * 2 + range + (c - start) * 2)?;
                Some(if g == 0 { 0 } else { (g + delta) & 0xffff })
            }
            6 => {
                let first = u16_at(t, 6)?;
                if c < first || c - first >= u16_at(t, 8)? {
                    return None;
                }
                u16_at(t, 10 + (c - first) * 2)
            }
            _ => {
                let n = u32_at(t, 12)?;
                let (mut lo, mut hi) = (0, n);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if u32_at(t, 16 + mid * 12 + 4)? < c {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if lo == n {
                    return None;
                }
                let start = u32_at(t, 16 + lo * 12)?;
                if c < start {
                    return None;
                }
                let g = u32_at(t, 16 + lo * 12 + 8)?;
                // Format 13 gives one glyph to the whole range.
                Some(if format == 13 { g } else { g + (c - start) })
            }
        }
    }

    /// How far the pen moves after a glyph.
    pub fn advance(&self, g: usize) -> i32 {
        let Some(t) = self.table(b"hmtx") else { return 0 };
        let at = g.min(self.hmetrics.saturating_sub(1)) * 4;
        u16_at(t, at).unwrap_or(0) as i32
    }

    /// Where a glyph's record is in `glyf`, or nothing when it is empty.
    pub fn glyf(&self, g: usize) -> Option<&'a [u8]> {
        let (loca, glyf) = (self.table(b"loca")?, self.table(b"glyf")?);
        if g >= self.glyphs {
            return None;
        }
        let (a, b) = if self.long_loca {
            (u32_at(loca, g * 4)?, u32_at(loca, g * 4 + 4)?)
        } else {
            (u16_at(loca, g * 2)? * 2, u16_at(loca, g * 2 + 2)? * 2)
        };
        if b <= a {
            return None;
        }
        glyf.get(a..b)
    }

    /// The glyphs a composite glyph is made of (nothing for a simple one).
    pub fn parts(&self, g: usize) -> Vec<usize> {
        let mut found = Vec::new();
        let Some(d) = self.glyf(g) else { return found };
        if i16_at(d, 0).unwrap_or(0) >= 0 {
            return found;
        }
        let mut at = 10;
        while let (Some(flags), Some(part)) = (u16_at(d, at), u16_at(d, at + 2)) {
            found.push(part);
            at += 4 + if flags & 1 != 0 { 4 } else { 2 };
            at += if flags & 8 != 0 {
                2
            } else if flags & 0x40 != 0 {
                4
            } else if flags & 0x80 != 0 {
                8
            } else {
                0
            };
            if flags & 0x20 == 0 {
                break;
            }
        }
        found
    }

    /// A glyph's outline in the font's units, y upwards.
    pub fn outline(&self, g: usize) -> Vec<Seg> {
        let mut path = Vec::new();
        if self.table(b"glyf").is_some() {
            self.glyf_outline(g, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, &mut path);
        } else if let Some(t) = self.table(b"CFF ") {
            if cff::outline(t, g, &mut path).is_none() {
                path.clear();
            }
        }
        path
    }

    /// Adds a `glyf` glyph's outline to `path`, each point put through `m`
    /// (x' = m0 x + m2 y + m4, y' = m1 x + m3 y + m5).
    fn glyf_outline(&self, g: usize, m: [f32; 6], depth: usize, path: &mut Vec<Seg>) -> Option<()> {
        let d = self.glyf(g)?;
        let contours = i16_at(d, 0)?;
        if contours < 0 {
            if depth > 8 {
                return None;
            }
            let mut at = 10;
            loop {
                let flags = u16_at(d, at)?;
                let part = u16_at(d, at + 2)?;
                at += 4;
                // Where the part goes: two numbers, or (rarely) two points to
                // lay on each other, which is taken as no offset.
                let (dx, dy) = if flags & 1 != 0 {
                    let v = (i16_at(d, at)?, i16_at(d, at + 2)?);
                    at += 4;
                    v
                } else {
                    let v = (*d.get(at)? as i8 as i32, *d.get(at + 1)? as i8 as i32);
                    at += 2;
                    v
                };
                let (dx, dy) = if flags & 2 != 0 { (dx as f32, dy as f32) } else { (0.0, 0.0) };
                let f = |at: usize| Some(i16_at(d, at)? as f32 / 16384.0);
                let mut t = [1.0, 0.0, 0.0, 1.0];
                if flags & 8 != 0 {
                    t = [f(at)?, 0.0, 0.0, f(at)?];
                    at += 2;
                } else if flags & 0x40 != 0 {
                    t = [f(at)?, 0.0, 0.0, f(at + 2)?];
                    at += 4;
                } else if flags & 0x80 != 0 {
                    t = [f(at)?, f(at + 2)?, f(at + 4)?, f(at + 6)?];
                    at += 8;
                }
                // The part's own matrix, then this glyph's.
                let inner = [
                    m[0] * t[0] + m[2] * t[1],
                    m[1] * t[0] + m[3] * t[1],
                    m[0] * t[2] + m[2] * t[3],
                    m[1] * t[2] + m[3] * t[3],
                    m[0] * dx + m[2] * dy + m[4],
                    m[1] * dx + m[3] * dy + m[5],
                ];
                self.glyf_outline(part, inner, depth + 1, path);
                if flags & 0x20 == 0 {
                    break;
                }
            }
            return Some(());
        }
        let contours = contours as usize;
        let mut ends = Vec::with_capacity(contours);
        for i in 0..contours {
            ends.push(u16_at(d, 10 + i * 2)?);
        }
        let points = match ends.last() {
            Some(last) => last + 1,
            None => return Some(()),
        };
        let mut at = 10 + contours * 2;
        at += 2 + u16_at(d, at)?;
        // Each point's flags (a flag may say how often it repeats), then
        // every x, then every y, each a step from the point before.
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let f = *d.get(at)?;
            at += 1;
            flags.push(f);
            if f & 8 != 0 {
                for _ in 0..*d.get(at)? {
                    flags.push(f);
                }
                at += 1;
            }
        }
        flags.truncate(points);
        let mut read = |short: u8, same: u8| -> Option<Vec<i32>> {
            let mut all = Vec::with_capacity(points);
            let mut v = 0;
            for f in &flags {
                if f & short != 0 {
                    let step = *d.get(at)? as i32;
                    at += 1;
                    v += if f & same != 0 { step } else { -step };
                } else if f & same == 0 {
                    v += i16_at(d, at)?;
                    at += 2;
                }
                all.push(v);
            }
            Some(all)
        };
        let xs = read(2, 16)?;
        let ys = read(4, 32)?;
        let point = |i: usize| {
            let (x, y) = (xs[i] as f32, ys[i] as f32);
            (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5], flags[i] & 1 != 0)
        };
        let mut first = 0;
        for &end in &ends {
            if end < first || end >= points {
                return None;
            }
            let n = end - first + 1;
            let base = first;
            let p = |k: usize| point(base + k % n);
            first = end + 1;
            if n < 2 {
                continue;
            }
            // Start on a point of the curve: the first, or the last, or
            // (when neither is one) half way between them. `count` points
            // follow it from `from`, and then the start again.
            let (start, from, count) = if p(0).2 {
                ((p(0).0, p(0).1), 1, n - 1)
            } else if p(n - 1).2 {
                ((p(n - 1).0, p(n - 1).1), 0, n - 1)
            } else {
                (((p(0).0 + p(n - 1).0) / 2.0, (p(0).1 + p(n - 1).1) / 2.0), 0, n)
            };
            path.push(Seg::Move(start.0, start.1));
            let mut now = start;
            // A point off the curve bends towards the next point on it; two
            // in a row have a point on the curve half way between them.
            let mut bend: Option<(f32, f32)> = None;
            let quad = |path: &mut Vec<Seg>, now: &mut (f32, f32), c: (f32, f32), to: (f32, f32)| {
                path.push(Seg::Curve(
                    now.0 + (c.0 - now.0) * 2.0 / 3.0,
                    now.1 + (c.1 - now.1) * 2.0 / 3.0,
                    to.0 + (c.0 - to.0) * 2.0 / 3.0,
                    to.1 + (c.1 - to.1) * 2.0 / 3.0,
                    to.0,
                    to.1,
                ));
                *now = to;
            };
            for k in 0..=count {
                let closing = k == count;
                let (x, y, on) = if closing { (start.0, start.1, true) } else { p(from + k) };
                if on {
                    match bend.take() {
                        Some(c) => quad(path, &mut now, c, (x, y)),
                        // (A straight way back to the start is the closing itself.)
                        None if closing => {}
                        None => {
                            path.push(Seg::Line(x, y));
                            now = (x, y);
                        }
                    }
                } else {
                    if let Some(c) = bend {
                        quad(path, &mut now, c, ((c.0 + x) / 2.0, (c.1 + y) / 2.0));
                    }
                    bend = Some((x, y));
                }
            }
        }
        Some(())
    }

    /// A name from the `name` table: Windows' English first, then any
    /// Windows or Unicode one, then the Mac's.
    pub fn name(&self, id: usize) -> String {
        let Some(t) = self.table(b"name") else { return String::new() };
        let mut best: Option<(usize, usize, usize, bool)> = None;
        let (n, strings) = (u16_at(t, 2).unwrap_or(0), u16_at(t, 4).unwrap_or(0));
        for i in 0..n {
            let r = 6 + i * 12;
            let (Some(platform), Some(language), Some(which)) = (u16_at(t, r), u16_at(t, r + 4), u16_at(t, r + 6))
            else {
                break;
            };
            if which != id {
                continue;
            }
            let score = match (platform, language) {
                (3, 0x409) => 4,
                (3, _) => 3,
                (0, _) => 2,
                (1, 0) => 1,
                _ => continue,
            };
            if best.map_or(true, |b| score > b.0) {
                let (Some(len), Some(at)) = (u16_at(t, r + 8), u16_at(t, r + 10)) else { break };
                best = Some((score, strings + at, len, platform == 1));
            }
        }
        let Some((_, at, len, mac)) = best else { return String::new() };
        let Some(raw) = t.get(at..at + len) else { return String::new() };
        if mac {
            return raw.iter().map(|b| if *b < 128 { *b as char } else { '?' }).collect();
        }
        let units = raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]));
        char::decode_utf16(units).map(|c| c.unwrap_or('?')).collect()
    }
}

/// A glyph of a line of text.
pub struct Placed {
    pub id: usize,
    /// Where in the text it starts and how much of it it stands for, counted
    /// as a page counts a string (UTF-16).
    pub at: usize,
    pub chars: usize,
    pub advance: i32,
    pub dx: i32,
    pub dy: i32,
}

/// A text as glyphs in a row: a glyph per character, then the font's
/// ligatures, then its kerning.
pub fn shape(f: &Font, text: &str, kerning: bool, ligatures: bool) -> Vec<Placed> {
    let mut run: Vec<Placed> = Vec::new();
    let mut at = 0;
    let mut script = 0;
    for c in text.chars() {
        let n = c.len_utf16();
        let code = match c {
            '\t' | '\n' | '\r' | '\u{a0}' if f.glyph(c as u32) == 0 => ' ' as u32,
            _ => c as u32,
        };
        if script == 0 {
            script = match code {
                0x41..=0x24f => 1,
                0x370..=0x3ff => 2,
                0x400..=0x52f => 3,
                _ => 0,
            };
        }
        let id = f.glyph(code);
        // What is never seen (joiners, variation selectors, a soft hyphen)
        // takes no room when the font has nothing for it.
        let unseen = matches!(code, 0xad | 0x200b..=0x200f | 0x2060 | 0xfe00..=0xfe0f | 0xfeff);
        if !(id == 0 && unseen) {
            run.push(Placed { id, at, chars: n, advance: 0, dx: 0, dy: 0 });
        }
        at += n;
    }
    if ligatures {
        otl::ligate(f, &mut run, script);
    }
    for g in run.iter_mut() {
        g.advance = f.advance(g.id);
    }
    if kerning {
        otl::kern(f, &mut run, script);
    }
    run
}
