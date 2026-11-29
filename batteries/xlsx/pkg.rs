//! The package: a workbook is a zip of XML parts. Its directory is read
//! once, and each part is inflated only when it is wanted, so a workbook's
//! other sheets (and its pictures) are never inflated for the one that is
//! read. (`batteries/zip` inflates every file of an archive; this reads the
//! same records one at a time, with the same `flate`.)

use crate::flate;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Error {
    /// Not a zip, or a zip that is damaged.
    Damaged = 1,
    Memory = 3,
    /// An Office file in the old binary format (`.xls`): a compound file.
    OldBinary = 4,
    /// A compound file holding an encrypted package: a workbook with a password.
    Encrypted = 5,
    /// A zip that is not a workbook (no `xl/workbook.xml` or the like).
    NotWorkbook = 6,
    /// An Excel binary workbook (`.xlsb`).
    Binary = 7,
    /// An OpenDocument file that is not a spreadsheet (a text, a drawing).
    Ods = 8,
    /// A part that needs zip64, another method than deflate, or encryption.
    Unsupported = 9,
    Checksum = 10,
    /// No sheet of that name, or at that place.
    NoSheet = 11,
    /// What was handed in to write is not a workbook (the driver's mistake, not the program's).
    BadInput = 12,
    /// Over 1,048,576 rows or 16,384 columns, or over 4 GiB.
    TooLarge = 13,
    /// A text over 32,767 characters, the most a cell holds.
    LongText = 14,
    /// A merge that is not a range (`A1:C1`), or that overlaps another.
    BadMerge = 15,
}

impl From<flate::Error> for Error {
    fn from(e: flate::Error) -> Error {
        match e {
            flate::Error::Memory => Error::Memory,
            flate::Error::Checksum => Error::Checksum,
            _ => Error::Damaged,
        }
    }
}

pub struct Entry {
    pub name: String,
    method: u16,
    flags: u16,
    crc: u32,
    packed: usize,
    size: usize,
    local: usize,
}

pub struct Package<'a> {
    zip: &'a [u8],
    pub entries: Vec<Entry>,
}

fn u16_at(d: &[u8], at: usize) -> Result<usize, Error> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or(Error::Damaged)
}

fn u32_at(d: &[u8], at: usize) -> Result<usize, Error> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or(Error::Damaged)
}

/// Whether `d` holds `what` (as UTF-16 little-endian, as a compound file's directory names its streams).
fn has_utf16(d: &[u8], what: &str) -> bool {
    let w: Vec<u8> = what.bytes().flat_map(|b| [b, 0]).collect();
    d.windows(w.len()).any(|x| x == w.as_slice())
}

impl<'a> Package<'a> {
    pub fn open(zip: &'a [u8]) -> Result<Package<'a>, Error> {
        if zip.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
            // A compound file: Excel 97-2003, or a newer workbook with a password, which Excel
            // keeps as an encrypted package inside one.
            return Err(if has_utf16(zip, "EncryptedPackage") { Error::Encrypted } else { Error::OldBinary });
        }
        if zip.len() < 22 {
            return Err(Error::Damaged);
        }
        let floor = zip.len().saturating_sub(22 + 0xffff);
        let end = (floor..=zip.len() - 22).rev().find(|&i| &zip[i..i + 4] == b"PK\x05\x06").ok_or(Error::Damaged)?;
        let count = u16_at(zip, end + 10)?;
        let mut at = u32_at(zip, end + 16)?;
        if count == 0xffff || at == 0xffff_ffff {
            return Err(Error::Unsupported);
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            if zip.get(at..at + 4) != Some(b"PK\x01\x02") {
                return Err(Error::Damaged);
            }
            let flags = u16_at(zip, at + 8)? as u16;
            let method = u16_at(zip, at + 10)? as u16;
            let crc = u32_at(zip, at + 16)? as u32;
            let (packed, size) = (u32_at(zip, at + 20)?, u32_at(zip, at + 24)?);
            let (nl, xl, cl) = (u16_at(zip, at + 28)?, u16_at(zip, at + 30)?, u16_at(zip, at + 32)?);
            let local = u32_at(zip, at + 42)?;
            let name = zip.get(at + 46..at + 46 + nl).ok_or(Error::Damaged)?;
            at += 46 + nl + xl + cl;
            entries.push(Entry {
                name: String::from_utf8_lossy(name).into_owned(),
                method,
                flags,
                crc,
                packed,
                size,
                local,
            });
        }
        Ok(Package { zip, entries })
    }

    /// The entry of a part, by its name in the package (`xl/workbook.xml`). Names are
    /// compared without regard to case, as Office does (and `\` is `/`).
    pub fn find(&self, name: &str) -> Option<&Entry> {
        let name = name.trim_start_matches('/');
        self.entries.iter().find(|e| {
            let n = e.name.as_bytes();
            n.len() == name.len()
                && n.iter().zip(name.bytes()).all(|(a, b)| {
                    let a = if *a == b'\\' { b'/' } else { *a };
                    a.eq_ignore_ascii_case(&b)
                })
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// A part's bytes, inflated, or `None` if there is no such part.
    pub fn part(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        let Some(e) = self.find(name) else { return Ok(None) };
        let zip = self.zip;
        if e.flags & 1 != 0 || e.packed == 0xffff_ffff || e.size == 0xffff_ffff {
            return Err(Error::Unsupported);
        }
        if zip.get(e.local..e.local + 4) != Some(b"PK\x03\x04") {
            return Err(Error::Damaged);
        }
        let from = e.local + 30 + u16_at(zip, e.local + 26)? + u16_at(zip, e.local + 28)?;
        let body = zip.get(from..from + e.packed).ok_or(Error::Damaged)?;
        let mut out: Vec<u8> = Vec::new();
        out.try_reserve(e.size).map_err(|_| Error::Memory)?;
        match e.method {
            0 => out.extend_from_slice(body),
            8 => {
                flate::inflate_into(body, &mut out)?;
            }
            _ => return Err(Error::Unsupported),
        }
        if out.len() != e.size || flate::crc32(&out) != e.crc {
            return Err(Error::Checksum);
        }
        Ok(Some(out))
    }
}

/// Where a relationship's target is in the package, from the part that has it:
/// `worksheets/sheet1.xml` from `xl/workbook.xml` is `xl/worksheets/sheet1.xml`,
/// `/xl/a.xml` is from the top, `../media/x.png` goes up one.
pub fn resolve(from_part: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') {
        return t.into();
    }
    let mut parts: Vec<&str> = from_part.split('/').collect();
    parts.pop();
    for seg in target.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// The relationships part of a part: `xl/_rels/workbook.xml.rels` for `xl/workbook.xml`.
pub fn rels_of(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((dir, file)) => alloc::format!("{dir}/_rels/{file}.rels"),
        None => alloc::format!("_rels/{part}.rels"),
    }
}
