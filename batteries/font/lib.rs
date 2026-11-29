//! The font battery: reads a TrueType or OpenType font file and says what is
//! in it, behind a wasm interface. Built with `rustc` alone: `core` and
//! `alloc`, no crate and no `std`. `../rt.rs` is the allocator and how data
//! crosses; `../flate/core.rs` (the zip battery's own) inflates a WOFF.
//!
//! Nothing stays in this module between calls: every call is handed the
//! font's bytes again, so it does not matter which worker answers.
//!
//! What is read:
//!   the container: a bare font (TrueType `00010000` or `true`, OpenType
//!     `OTTO`), a collection (`ttcf`: the face asked for by its number is
//!     taken out as a plain font of its own), and WOFF 1 (each table
//!     inflated and the plain font put together again: `sfnt.rs`).
//!     WOFF 2 is refused: it is packed with Brotli, which is not here.
//!   facts: `head`, `hhea`, `maxp`, `OS/2`, `post`, `name`
//!   characters to glyphs: `cmap` formats 0, 4, 6, 12 and 13
//!   advances: `hmtx`
//!   outlines: `glyf` with `loca` (simple and composite glyphs), and `CFF `
//!     (Type 2 charstrings, with subroutines and CID-keyed fonts: `cff.rs`).
//!     Quadratic curves are raised to cubics, so every outline is lines and
//!     cubic curves. A variable font gives its default instance (`gvar`,
//!     `HVAR` and `CFF2` are not read).
//!   kerning: `GPOS` pair adjustments (lookup type 2, both formats, and
//!     through type 9) of the `kern` feature; when the font has no such
//!     feature, the `kern` table's format 0 (`otl.rs`)
//!   ligatures: `GSUB` type 4 (and single substitutions, type 1; both also
//!     through type 7) of the `liga` feature. Ligatures a font makes by
//!     context (type 6) are not made.
//!   Apple's own layout tables (`kerx`, `morx`) are not read, nor is anything
//!   that shapes a script whose letters join or reorder: text is laid out one
//!   glyph per character, left to right.
//!
//! All numbers that cross are little-endian, and lengths are in the font's
//! own units; the page does the scaling.
#![no_std]

extern crate alloc;

#[path = "../flate/core.rs"]
mod flate;

#[path = "cff.rs"]
mod cff;
#[path = "face.rs"]
mod face;
#[path = "otl.rs"]
mod otl;
#[path = "sfnt.rs"]
mod sfnt;
pub use face::*;

use alloc::vec::Vec;

include!("../rt.rs");

/// The facts of a font: see `runtime/shared/batteries.mote` (part `FT`) for
/// the order they are read in.
fn facts(d: &[u8], repacked: bool, faces: usize) -> Result<Vec<u8>, u32> {
    let f = Font::open(d, 0)?;
    let head = f.table(b"head").ok_or(2u32)?;
    let hhea = f.table(b"hhea").ok_or(2u32)?;
    let os2 = f.table(b"OS/2").unwrap_or(&[]);
    let post = f.table(b"post").unwrap_or(&[]);
    let selection = u16_at(os2, 62).unwrap_or(0);
    let mac_style = u16_at(head, 44).unwrap_or(0);
    let angle = u32_at(post, 4).unwrap_or(0) as u32 as i32 as f64 / 65536.0;
    let italic = selection & 0x201 != 0 || mac_style & 2 != 0 || angle != 0.0;
    let has_kerning = !otl::lookups(&f, b"GPOS", b"kern", 0).is_empty() || f.table(b"kern").is_some();
    let has_ligatures = !otl::lookups(&f, b"GSUB", b"liga", 0).is_empty();
    let mut o = Out::default();
    o.u32(
        repacked as u32
            | (italic as u32) << 1
            | ((u32_at(post, 12).unwrap_or(0) != 0) as u32) << 2
            | (f.table(b"glyf").is_none() as u32) << 3
            | (f.table(b"fvar").is_some() as u32) << 4
            | (has_kerning as u32) << 5
            | (has_ligatures as u32) << 6,
    );
    o.u32(faces as u32);
    o.u32(f.glyphs as u32);
    o.u32(f.units as u32);
    // The line's measures: `hhea`'s, unless the font says to use `OS/2`'s
    // typographic ones or `hhea` has none.
    let mut line = (i16_at(hhea, 4).unwrap_or(0), -i16_at(hhea, 6).unwrap_or(0), i16_at(hhea, 8).unwrap_or(0));
    if os2.len() >= 78 && (selection & 0x80 != 0 || (line.0 == 0 && line.1 == 0)) {
        line = (i16_at(os2, 68).unwrap_or(0), -i16_at(os2, 70).unwrap_or(0), i16_at(os2, 72).unwrap_or(0));
        if line.0 == 0 && line.1 == 0 {
            line = (u16_at(os2, 74).unwrap_or(0) as i32, u16_at(os2, 76).unwrap_or(0) as i32, 0);
        }
    }
    o.i32(line.0);
    o.i32(line.1);
    o.i32(line.2);
    // The heights of capitals and of small letters: said by `OS/2` from its
    // version 2, else measured on H and x.
    let top = |c: char| {
        let mut top = 0f32;
        for s in f.outline(f.glyph(c as u32)) {
            let y = match s {
                Seg::Move(_, y) | Seg::Line(_, y) | Seg::Curve(_, _, _, _, _, y) => y,
            };
            top = top.max(y);
        }
        top as i32
    };
    let said = u16_at(os2, 0).unwrap_or(0) >= 2 && os2.len() >= 90;
    let cap = if said { i16_at(os2, 88).unwrap_or(0) } else { 0 };
    let x = if said { i16_at(os2, 86).unwrap_or(0) } else { 0 };
    o.i32(if cap > 0 { cap } else { top('H') });
    o.i32(if x > 0 { x } else { top('x') });
    o.i32(u16_at(os2, 4).filter(|w| *w > 0).unwrap_or(if mac_style & 1 != 0 { 700 } else { 400 }) as i32);
    for k in 0..4 {
        o.i32(i16_at(head, 36 + k * 2).unwrap_or(0));
    }
    o.i32(i16_at(post, 8).unwrap_or(0));
    o.i32(i16_at(post, 10).unwrap_or(0));
    o.f64(angle);
    let family = f.name(16);
    o.text(&if family.is_empty() { f.name(1) } else { family });
    let style = f.name(17);
    o.text(&if style.is_empty() { f.name(2) } else { style });
    o.text(&f.name(4));
    o.text(&f.name(6));
    if repacked {
        o.u32(d.len() as u32);
        o.0.extend_from_slice(d);
    }
    Ok(o.0)
}

fn text_of<'a>(ptr: *const u8, len: usize) -> Result<&'a str, u32> {
    core::str::from_utf8(unsafe { core::slice::from_raw_parts(ptr, len) }).map_err(|_| 2u32)
}

unsafe fn answer(r: Result<Vec<u8>, u32>) -> u32 {
    match r {
        Ok(v) => {
            give(v);
            0
        }
        Err(e) => e,
    }
}

/// A font's facts. 0, or: 1 this is not a font file, 2 it is damaged (or has
/// no outlines this reads), 3 it is a WOFF 2, 4 there is no face of that
/// number. A WOFF, and a face of a collection, is answered with the plain
/// font it holds as well, which is what every other call is then given.
#[no_mangle]
pub unsafe extern "C" fn open(ptr: *const u8, len: usize, index: usize) -> u32 {
    let d = core::slice::from_raw_parts(ptr, len);
    answer(match d.get(0..4) {
        Some(b"wOF2") => Err(3),
        Some(b"wOFF") if index > 0 => Err(4),
        Some(b"wOFF") => sfnt::unwoff(d).ok_or(2).and_then(|plain| facts(&plain, true, 1)),
        Some(b"ttcf") => Font::open(d, index).and_then(|f| facts(&sfnt::alone(&f).ok_or(2u32)?, true, f.faces)),
        _ if index > 0 => Err(4),
        _ => facts(d, false, 1),
    })
}

/// A line of text as glyphs. `flags`: 1 with kerning, 2 with ligatures, 4
/// with each glyph's outline. The answer: how many; for each its id, where
/// in the text it starts, how many characters it stands for, its advance,
/// and how far it is moved from its place (x, y); with outlines, then how
/// many pieces, and for each a 0 (a contour starts: x, y), a 1 (a line to x,
/// y) or a 2 (a curve: two control points and where it ends), as f32.
#[no_mangle]
pub unsafe extern "C" fn layout(
    ptr: *const u8,
    len: usize,
    index: usize,
    text: *const u8,
    text_len: usize,
    flags: u32,
) -> u32 {
    let d = core::slice::from_raw_parts(ptr, len);
    answer((|| {
        let f = Font::open(d, index)?;
        let run = shape(&f, text_of(text, text_len)?, flags & 1 != 0, flags & 2 != 0);
        let mut o = Out::default();
        o.u32(run.len() as u32);
        for g in &run {
            o.u32(g.id as u32);
            o.u32(g.at as u32);
            o.u32(g.chars as u32);
            o.i32(g.advance);
            o.i32(g.dx);
            o.i32(g.dy);
            if flags & 4 != 0 {
                let path = f.outline(g.id);
                o.u32(path.len() as u32);
                for s in path {
                    match s {
                        Seg::Move(x, y) => {
                            o.u32(0);
                            o.f32(x);
                            o.f32(y);
                        }
                        Seg::Line(x, y) => {
                            o.u32(1);
                            o.f32(x);
                            o.f32(y);
                        }
                        Seg::Curve(a, b, c, d, x, y) => {
                            o.u32(2);
                            for v in [a, b, c, d, x, y] {
                                o.f32(v);
                            }
                        }
                    }
                }
            }
        }
        Ok(o.0)
    })())
}

/// The advances of some characters and how much nearer each two of them
/// sit than those say (their kerning, and what a ligature of the two saves),
/// for a page that lays text out by itself. The answer: how many characters;
/// for each its glyph and its advance; then how many pairs, and for each the
/// two characters (by their place in the text given), how much is added
/// between them, and the glyph the two are as a ligature (0: they are not one).
#[no_mangle]
pub unsafe extern "C" fn metrics(ptr: *const u8, len: usize, index: usize, text: *const u8, text_len: usize) -> u32 {
    let d = core::slice::from_raw_parts(ptr, len);
    answer((|| {
        let f = Font::open(d, index)?;
        let ids: Vec<usize> = text_of(text, text_len)?.chars().map(|c| f.glyph(c as u32)).collect();
        let mut o = Out::default();
        o.u32(ids.len() as u32);
        for id in &ids {
            o.u32(*id as u32);
            o.i32(f.advance(*id));
        }
        let pairs = otl::pairs(&f, &ids);
        o.u32(pairs.len() as u32);
        for (a, b, by, joined) in pairs {
            o.u32(a as u32);
            o.u32(b as u32);
            o.i32(by);
            o.u32(joined as u32);
        }
        Ok(o.0)
    })())
}

/// A font file with only the glyphs a text needs (`sfnt::subset`).
#[no_mangle]
pub unsafe extern "C" fn subset(ptr: *const u8, len: usize, index: usize, text: *const u8, text_len: usize) -> u32 {
    let d = core::slice::from_raw_parts(ptr, len);
    answer((|| {
        let f = Font::open(d, index)?;
        sfnt::subset(&f, text_of(text, text_len)?).ok_or(2)
    })())
}

/// One table of the font as it is in the file. 5 when it has none of that name.
#[no_mangle]
pub unsafe extern "C" fn table(ptr: *const u8, len: usize, index: usize, tag: u32) -> u32 {
    let d = core::slice::from_raw_parts(ptr, len);
    answer((|| {
        let f = Font::open(d, index)?;
        f.table(&tag.to_be_bytes()).map(|t| t.to_vec()).ok_or(5)
    })())
}
