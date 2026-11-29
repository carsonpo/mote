//! Writing a font file: the plain font inside a WOFF, and a font cut down to
//! the glyphs a text needs.

use super::{flate, otl, u16_at, u32_at, Font};
use alloc::vec;
use alloc::vec::Vec;

/// A font file from its tables. Each table's sum goes in the directory, and
/// the whole file's in `head`, as the format asks.
fn pack(kind: &[u8], mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    let n = tables.len();
    let sum = |d: &[u8]| {
        let mut s = 0u32;
        for c in d.chunks(4) {
            let mut w = [0u8; 4];
            w[..c.len()].copy_from_slice(c);
            s = s.wrapping_add(u32::from_be_bytes(w));
        }
        s
    };
    let mut o = Vec::new();
    o.extend_from_slice(kind);
    // How many tables, and three numbers a binary search of them may use.
    let mut power = 1;
    let mut log = 0;
    while power * 2 <= n {
        power *= 2;
        log += 1;
    }
    for v in [n, power * 16, log, n * 16 - power * 16] {
        o.extend_from_slice(&(v as u16).to_be_bytes());
    }
    let mut at = 12 + n * 16;
    let mut head = 0;
    for (tag, data) in tables.iter_mut() {
        if tag == b"head" && data.len() >= 12 {
            data[8..12].fill(0);
            head = at;
        }
        o.extend_from_slice(tag);
        for v in [sum(data), at as u32, data.len() as u32] {
            o.extend_from_slice(&v.to_be_bytes());
        }
        at += (data.len() + 3) & !3;
    }
    for (_, data) in &tables {
        o.extend_from_slice(data);
        o.resize((o.len() + 3) & !3, 0);
    }
    if head > 0 {
        let whole = 0xb1b0afbau32.wrapping_sub(sum(&o));
        o[head + 8..head + 12].copy_from_slice(&whole.to_be_bytes());
    }
    o
}

/// The plain font a WOFF (version 1) holds: its tables, each inflated if it
/// was deflated (with zlib's wrapper around it).
pub fn unwoff(d: &[u8]) -> Option<Vec<u8>> {
    let n = u16_at(d, 12)?;
    // (What it says it holds: nothing sensible is over 256 MB.)
    if u32_at(d, 16)? > 1 << 28 {
        return None;
    }
    let mut tables = Vec::with_capacity(n);
    let mut total = 0usize;
    for i in 0..n {
        let r = 44 + i * 20;
        let tag: [u8; 4] = d.get(r..r + 4)?.try_into().ok()?;
        let (at, packed, len) = (u32_at(d, r + 4)?, u32_at(d, r + 8)?, u32_at(d, r + 12)?);
        let raw = d.get(at..at.checked_add(packed)?)?;
        total = total.checked_add(len)?;
        if total > 1 << 28 {
            return None;
        }
        let data = if packed < len { flate::unzlib(raw).ok()? } else { raw.to_vec() };
        if data.len() != len {
            return None;
        }
        tables.push((tag, data));
    }
    Some(pack(d.get(4..8)?, tables))
}

/// One face of a collection as a font file of its own.
pub fn alone(f: &Font) -> Option<Vec<u8>> {
    let dir = f.d.get(f.base..f.base + 4)?;
    let tables = f.tables.iter().filter_map(|t| Some((t.0, f.d.get(t.1..t.1 + t.2)?.to_vec()))).collect();
    Some(pack(dir, tables))
}

/// A `cmap` for the characters kept: (character, glyph), in order.
fn cmap(chars: &[(u32, usize)]) -> Vec<u8> {
    // Runs of characters whose glyphs go up with them: (first, last, first glyph).
    let mut runs: Vec<(u32, u32, usize)> = Vec::new();
    for &(c, g) in chars {
        match runs.last_mut() {
            Some(r) if r.1 + 1 == c && r.2 + (c - r.0) as usize == g => r.1 = c,
            _ => runs.push((c, c, g)),
        }
    }
    let wide = chars.iter().any(|c| c.0 > 0xffff);
    let push16 = |o: &mut Vec<u8>, v: usize| o.extend_from_slice(&(v as u16).to_be_bytes());
    let push32 = |o: &mut Vec<u8>, v: usize| o.extend_from_slice(&(v as u32).to_be_bytes());
    // Format 4, for the first 65,536: each run's end, start, and what to
    // add to a character to get its glyph; a last run at 0xFFFF ends it.
    let mut four = Vec::new();
    let small: Vec<&(u32, u32, usize)> = runs.iter().filter(|r| r.1 < 0xffff).collect();
    let n = small.len() + 1;
    let mut power = 1;
    let mut log = 0;
    while power * 2 <= n {
        power *= 2;
        log += 1;
    }
    for v in [4, 16 + n * 8, 0, n * 2, power * 2, log, n * 2 - power * 2] {
        push16(&mut four, v);
    }
    for r in &small {
        push16(&mut four, r.1 as usize);
    }
    push16(&mut four, 0xffff);
    push16(&mut four, 0);
    for r in &small {
        push16(&mut four, r.0 as usize);
    }
    push16(&mut four, 0xffff);
    for r in &small {
        push16(&mut four, r.2.wrapping_sub(r.0 as usize) & 0xffff);
    }
    push16(&mut four, 1);
    four.resize(four.len() + n * 2, 0);
    // Format 12, for everything, when a character is beyond those.
    let mut twelve = Vec::new();
    if wide {
        push16(&mut twelve, 12);
        push16(&mut twelve, 0);
        push32(&mut twelve, 16 + runs.len() * 12);
        push32(&mut twelve, 0);
        push32(&mut twelve, runs.len());
        for r in &runs {
            push32(&mut twelve, r.0 as usize);
            push32(&mut twelve, r.1 as usize);
            push32(&mut twelve, r.2);
        }
    }
    // The directory: Unicode's and Windows' names for each.
    let mut o = Vec::new();
    let records: &[(usize, usize, bool)] = if wide {
        &[(0, 3, false), (0, 4, true), (3, 1, false), (3, 10, true)]
    } else {
        &[(0, 3, false), (3, 1, false)]
    };
    push16(&mut o, 0);
    push16(&mut o, records.len());
    let first = 4 + records.len() * 8;
    for &(platform, encoding, big) in records {
        push16(&mut o, platform);
        push16(&mut o, encoding);
        push32(&mut o, if big { first + four.len() } else { first });
    }
    o.extend_from_slice(&four);
    o.extend_from_slice(&twelve);
    o
}

/// A font with the outlines of only the glyphs `text` needs (its
/// characters' glyphs, the ligatures they can make, and the parts those are
/// composed of). Every glyph keeps its number, so a layout made with the
/// whole font is right for this one; the others are empty. What positions
/// and replaces glyphs (`GPOS`, `GSUB`, `kern`) and what varies them is left
/// out. A font of `CFF ` outlines keeps that table whole.
pub fn subset(f: &Font, text: &str) -> Option<Vec<u8>> {
    let mut keep = vec![false; f.glyphs];
    *keep.get_mut(0)? = true;
    let mut chars: Vec<(u32, usize)> = Vec::new();
    for c in text.chars() {
        let g = f.glyph(c as u32);
        if g != 0 {
            keep[g] = true;
            chars.push((c as u32, g));
        }
    }
    chars.sort_unstable();
    chars.dedup();
    // Ligatures all of whose glyphs are kept, until no more turn up.
    let ligatures = otl::ligatures(f, 1);
    for _ in 0..4 {
        let mut more = false;
        for (kind, sub) in ligatures.iter().flatten() {
            if *kind != 4 {
                continue;
            }
            otl::each_ligature(sub, |first, rest, made| {
                let all =
                    rest.chunks_exact(2).all(|c| keep.get(u16::from_be_bytes([c[0], c[1]]) as usize) == Some(&true));
                if keep.get(first) == Some(&true) && all && keep.get(made) == Some(&false) {
                    keep[made] = true;
                    more = true;
                }
            });
        }
        if !more {
            break;
        }
    }
    let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    let glyf = f.table(b"glyf").is_some();
    if glyf {
        // The parts of composite glyphs, and theirs.
        let mut todo: Vec<usize> = (0..f.glyphs).filter(|g| keep[*g]).collect();
        while let Some(g) = todo.pop() {
            for part in f.parts(g) {
                if keep.get(part) == Some(&false) {
                    keep[part] = true;
                    todo.push(part);
                }
            }
        }
        let mut out = Vec::new();
        let mut loca = Vec::with_capacity(f.glyphs * 4 + 4);
        for (g, kept) in keep.iter().enumerate() {
            loca.extend_from_slice(&(out.len() as u32).to_be_bytes());
            if let (true, Some(d)) = (*kept, f.glyf(g)) {
                out.extend_from_slice(d);
                out.resize((out.len() + 3) & !3, 0);
            }
        }
        loca.extend_from_slice(&(out.len() as u32).to_be_bytes());
        tables.push((*b"glyf", out));
        tables.push((*b"loca", loca));
    }
    for tag in
        [b"head", b"hhea", b"maxp", b"hmtx", b"OS/2", b"name", b"post", b"cvt ", b"fpgm", b"prep", b"gasp", b"CFF "]
    {
        let Some(t) = f.table(tag) else { continue };
        let mut t = t.to_vec();
        if tag == b"head" && glyf {
            // (The new `loca` has four bytes for each glyph.)
            *t.get_mut(51)? = 1;
        }
        if tag == b"post" {
            // Version 3: no names of glyphs.
            t.truncate(32);
            t.get_mut(0..4)?.copy_from_slice(&[0, 3, 0, 0]);
        }
        tables.push((*tag, t));
    }
    tables.push((*b"cmap", cmap(&chars)));
    Some(pack(if glyf { &[0, 1, 0, 0] } else { b"OTTO" }, tables))
}
