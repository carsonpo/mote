//! PDF files, written from ISO 32000 (PDF 1.7 and 2.0): made from parts
//! (text in the 14 standard fonts or in embedded TrueType and OpenType
//! fonts, pictures, drawing, tables, links, an outline), read (pages,
//! metadata, the outline, text with where it is, pictures, form fields), and
//! changed (forms filled and flattened, files merged, pages picked, turned and
//! stamped). `core` and `alloc` only, so it runs the same natively (the
//! compiler's tests) and as wasm (`lib.rs`).
//!
//! What crosses between the page and this module is JSON (`json.rs`) beside
//! a list of byte strings (files, pictures, fonts), which the JSON names by
//! number: `{"$": 0}`.

use alloc::string::String;
use alloc::vec::Vec;

// The font battery's reading of font files, shared: subsetting keeps every
// glyph's number, so a PDF names glyphs as the font itself does.
#[path = "../font/cff.rs"]
pub mod cff;
#[path = "../font/face.rs"]
pub mod face;
#[path = "../font/otl.rs"]
pub mod otl;
#[path = "../font/sfnt.rs"]
pub mod sfnt;
pub(crate) use crate::flate;
pub use face::*;

#[path = "crypt.rs"]
pub mod crypt;
#[path = "edit.rs"]
pub mod edit;
#[path = "enc.rs"]
pub mod enc;
#[path = "file.rs"]
pub mod file;
#[path = "filter.rs"]
pub mod filter;
#[path = "fonts.rs"]
pub mod fonts;
#[path = "form.rs"]
pub mod form;
#[path = "image.rs"]
pub mod image;
#[path = "json.rs"]
pub mod json;
#[path = "layout.rs"]
pub mod layout;
#[path = "obj.rs"]
pub mod obj;
#[path = "read.rs"]
pub mod read;
#[path = "std14.rs"]
pub mod std14;
#[path = "write.rs"]
pub mod write;

/// Why a call did not give what was asked: a sentence for the person, which
/// the page puts after the call's name (`pdf.info: …`).
#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);

pub type Result<T> = core::result::Result<T, Error>;

/// A failure with these words.
pub fn fail<T>(words: &str) -> Result<T> {
    Err(Error(String::from(words)))
}

/// The JSON and the byte strings of a call's input: the JSON's length and
/// text, how many strings, then each with its length first (all lengths
/// four bytes, little-endian).
pub fn unpack(d: &[u8]) -> Result<(json::J, Vec<&[u8]>)> {
    let word = |at: usize| -> Result<usize> {
        match d.get(at..at + 4) {
            Some(b) => Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize),
            None => fail("the call's data is cut short"),
        }
    };
    let n = word(0)?;
    let Some(text) = d.get(4..4 + n) else { return fail("the call's data is cut short") };
    let Some(j) = json::parse(text) else { return fail("the call's data is not JSON") };
    let count = word(4 + n)?;
    let mut at = 8 + n;
    let mut blobs = Vec::with_capacity(count);
    for _ in 0..count {
        let len = word(at)?;
        let Some(b) = d.get(at + 4..at + 4 + len) else { return fail("the call's data is cut short") };
        blobs.push(b);
        at += 4 + len;
    }
    Ok((j, blobs))
}

/// An answer: the byte strings first, then the JSON, then each string's
/// length, the JSON's, and how many strings there are, so that the last
/// string made (a whole PDF) need not be copied to be answered with.
pub fn pack(json: &[u8], mut blobs: Vec<Vec<u8>>) -> Vec<u8> {
    let lens: Vec<usize> = blobs.iter().map(|b| b.len()).collect();
    let mut out = if blobs.len() == 1 { blobs.pop().unwrap_or_default() } else { Vec::new() };
    for b in &blobs {
        out.extend_from_slice(b);
    }
    out.extend_from_slice(json);
    for l in &lens {
        out.extend_from_slice(&(*l as u32).to_le_bytes());
    }
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&(lens.len() as u32).to_le_bytes());
    out
}

/// A call by its number (`runtime/shared/batteries.mote`, part `PD`, names them).
pub fn call(op: u32, input: &[u8]) -> Result<Vec<u8>> {
    let (j, blobs) = unpack(input)?;
    let file = || -> Result<file::Doc> {
        match blobs.first() {
            Some(b) => file::Doc::open(b),
            None => fail("this takes a PDF file's bytes"),
        }
    };
    let (json, out): (Vec<u8>, Vec<Vec<u8>>) = match op {
        0 => {
            let m = layout::Maker::new(j.get("options"), &blobs)?;
            let pdf = m.make(j.get("parts").arr(), j.get("options"), j.n("now", 0.0))?;
            (b"{}".to_vec(), alloc::vec![pdf])
        }
        1 => (layout::measure(&j, &blobs)?, Vec::new()),
        2 => (read::info(&file()?), Vec::new()),
        3 => (read::text(&file()?, &j, false), Vec::new()),
        4 => (read::text(&file()?, &j, true), Vec::new()),
        5 => read::images(&file()?, &j),
        6 => (form::fields(&file()?), Vec::new()),
        7 => (b"{}".to_vec(), alloc::vec![form::fill(&file()?, &j)?]),
        8 => (b"{}".to_vec(), alloc::vec![form::flatten(&file()?)?]),
        9 => {
            let mut docs = Vec::new();
            for (i, b) in blobs.iter().enumerate() {
                docs.push(
                    file::Doc::open(b).map_err(|e| Error(alloc::format!("the file {} of the list: {}", i + 1, e.0)))?,
                );
            }
            (b"{}".to_vec(), alloc::vec![edit::merge(&docs, &j)?])
        }
        10 => (b"{}".to_vec(), alloc::vec![edit::pages(&file()?, &j)?]),
        11 => (b"{}".to_vec(), alloc::vec![edit::rotate(&file()?, &j)?]),
        12 => (b"{}".to_vec(), alloc::vec![edit::stamp(&file()?, &j, &blobs)?]),
        _ => return fail("this is not a call the pdf battery has"),
    };
    Ok(pack(&json, out))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
