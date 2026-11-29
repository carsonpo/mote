//! The `.zip` container, over `flate`. Files cross the wasm boundary as one
//! buffer: a u32 count, then for each file a u32 name length, the name
//! (UTF-8), a u32 data length, the data. All integers little-endian.

use crate::flate::{self, Error as Flate};
use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Error {
    Damaged = 1,
    Short = 2,
    Memory = 3,
    /// No end-of-archive record: this is something else.
    NotZip = 4,
    /// Encryption, zip64, several disks, or a method other than store and deflate.
    Unsupported = 5,
    Checksum = 6,
    /// Over 65,535 files or 4 GiB: that needs zip64, which is not written.
    TooLarge = 7,
}

impl From<Flate> for Error {
    fn from(e: Flate) -> Error {
        match e {
            Flate::Damaged => Error::Damaged,
            Flate::Short => Error::Short,
            Flate::Memory => Error::Memory,
            Flate::Checksum => Error::Checksum,
        }
    }
}

fn u16_at(d: &[u8], at: usize) -> Result<usize, Error> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or(Error::Short)
}

fn u32_at(d: &[u8], at: usize) -> Result<usize, Error> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or(Error::Short)
}

/// A file in a frame: its name and its data.
type Entry<'a> = (&'a [u8], &'a [u8]);

fn frame(d: &[u8]) -> Result<Vec<Entry<'_>>, Error> {
    let n = u32_at(d, 0)?;
    let mut at = 4;
    let mut out = Vec::new();
    for _ in 0..n {
        let len = u32_at(d, at)?;
        let name = d.get(at + 4..at + 4 + len).ok_or(Error::Short)?;
        at += 4 + len;
        let len = u32_at(d, at)?;
        let data = d.get(at + 4..at + 4 + len).ok_or(Error::Short)?;
        at += 4 + len;
        out.push((name, data));
    }
    Ok(out)
}

/// A zip of the files in `files` (a frame). `time` is the MS-DOS date and
/// time every entry carries: date in the high 16 bits.
pub fn pack(files: &[u8], time: u32, level: u32) -> Result<Vec<u8>, Error> {
    let files = frame(files)?;
    if files.len() > 0xffff {
        return Err(Error::TooLarge);
    }
    let mut out: Vec<u8> = Vec::new();
    let mut dir: Vec<u8> = Vec::new();
    for (name, data) in &files {
        let packed = flate::deflate(data, level);
        let (method, body): (u16, &[u8]) = if packed.len() < data.len() { (8, &packed) } else { (0, data) };
        let at = out.len();
        if name.len() > 0xffff || data.len() > 0xffff_fffe || at + body.len() > 0xffff_fffe {
            return Err(Error::TooLarge);
        }
        // What the local header and the directory entry share: version
        // needed, flags (bit 11: the name is UTF-8), method, time, date,
        // CRC, both sizes, name length, extra length.
        let mut head: Vec<u8> = Vec::with_capacity(26);
        head.extend([20, 0, 0, 8]);
        head.extend(method.to_le_bytes());
        head.extend(time.to_le_bytes());
        head.extend(flate::crc32(data).to_le_bytes());
        head.extend((body.len() as u32).to_le_bytes());
        head.extend((data.len() as u32).to_le_bytes());
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(*name);
        out.extend(body);
        dir.extend(b"PK\x01\x02");
        dir.extend([20, 0]);
        dir.extend(&head);
        // No comment, disk 0, no attributes, then where the entry starts.
        dir.extend([0; 10]);
        dir.extend((at as u32).to_le_bytes());
        dir.extend(*name);
    }
    let at = out.len();
    if at + dir.len() > 0xffff_fffe {
        return Err(Error::TooLarge);
    }
    out.extend(&dir);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((dir.len() as u32).to_le_bytes());
    out.extend((at as u32).to_le_bytes());
    out.extend([0, 0]);
    Ok(out)
}

/// The files of a zip, as a frame. Directories are left out; every file's
/// CRC is checked.
pub fn unpack(zip: &[u8]) -> Result<Vec<u8>, Error> {
    // The end record is the last thing in the file, bar a comment of up to 64 KiB.
    let floor = zip.len().saturating_sub(22 + 0xffff);
    let end = (floor..=zip.len().saturating_sub(22))
        .rev()
        .find(|&i| zip.len() >= 22 && &zip[i..i + 4] == b"PK\x05\x06")
        .ok_or(Error::NotZip)?;
    let count = u16_at(zip, end + 10)?;
    let mut at = u32_at(zip, end + 16)?;
    if u16_at(zip, end + 4)? != 0 || count == 0xffff || at == 0xffff_ffff {
        return Err(Error::Unsupported);
    }
    let mut out: Vec<u8> = Vec::new();
    out.extend([0; 4]);
    let mut kept = 0u32;
    for _ in 0..count {
        if zip.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(Error::Damaged);
        }
        let flags = u16_at(zip, at + 8)?;
        let method = u16_at(zip, at + 10)?;
        let crc = u32_at(zip, at + 16)?;
        let (packed, size) = (u32_at(zip, at + 20)?, u32_at(zip, at + 24)?);
        let (nl, xl, cl) = (u16_at(zip, at + 28)?, u16_at(zip, at + 30)?, u16_at(zip, at + 32)?);
        let local = u32_at(zip, at + 42)?;
        let name = zip.get(at + 46..at + 46 + nl).ok_or(Error::Short)?;
        at += 46 + nl + xl + cl;
        if flags & 1 != 0 || packed == 0xffff_ffff || size == 0xffff_ffff || local == 0xffff_ffff {
            return Err(Error::Unsupported);
        }
        if name.last() == Some(&b'/') {
            continue;
        }
        // The local header has its own name and extra lengths; the data follows them.
        if zip.get(local..local + 4) != Some(b"PK\x03\x04") {
            return Err(Error::Damaged);
        }
        let from = local + 30 + u16_at(zip, local + 26)? + u16_at(zip, local + 28)?;
        let body = zip.get(from..from + packed).ok_or(Error::Short)?;
        out.try_reserve(8 + name.len() + size).map_err(|_| Error::Memory)?;
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name);
        out.extend((size as u32).to_le_bytes());
        let start = out.len();
        match method {
            0 => out.extend(body),
            8 => {
                flate::inflate_into(body, &mut out)?;
            }
            _ => return Err(Error::Unsupported),
        }
        if out.len() - start != size || flate::crc32(&out[start..]) as usize != crc {
            return Err(Error::Checksum);
        }
        kept += 1;
    }
    out[..4].copy_from_slice(&kept.to_le_bytes());
    Ok(out)
}
