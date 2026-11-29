//! GIF, read only: both versions, global and local colour tables, interlaced
//! frames, transparency, and every frame of a moving one, each laid over the
//! ones before as its disposal says. Also the LZW that TIFF shares.

use super::{bytes, sized, Error, Image, MAX_PIXELS};
use alloc::vec::Vec;

pub fn is(d: &[u8]) -> bool {
    d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a")
}

/// LZW: codes that start one bit wider than a literal (`lit` bits) and grow
/// to twelve. A GIF packs them low bit first; a TIFF high bit first, and
/// widens one code early. Stops at the end code, at `limit` bytes, or when
/// the data runs out.
pub fn lzw(src: &[u8], lit: u32, tiff: bool, out: &mut Vec<u8>, limit: usize) -> Result<(), Error> {
    const NONE: usize = usize::MAX;
    let clear = 1usize << lit;
    let end = clear + 1;
    // Each code is the code before it and one more byte.
    let mut prefix = [0u16; 4096];
    let mut suffix = [0u8; 4096];
    let mut length = [0u16; 4096];
    for i in 0..clear {
        suffix[i] = i as u8;
        length[i] = 1;
    }
    let (mut width, mut next, mut prev) = (lit + 1, end + 1, NONE);
    let (mut acc, mut n, mut at) = (0u32, 0u32, 0usize);
    while out.len() < limit {
        while n < width {
            let Some(&b) = src.get(at) else { return Ok(()) };
            at += 1;
            acc = if tiff { acc << 8 | b as u32 } else { acc | (b as u32) << n };
            n += 8;
        }
        let code = if tiff {
            (acc >> (n - width)) & ((1 << width) - 1)
        } else {
            let c = acc & ((1 << width) - 1);
            acc >>= width;
            c
        } as usize;
        n -= width;
        if tiff {
            acc &= (1 << n) - 1;
        }
        if code == clear {
            (width, next, prev) = (lit + 1, end + 1, NONE);
            continue;
        }
        if code == end {
            break;
        }
        if prev == NONE {
            if code >= clear {
                return Err(Error::Damaged);
            }
            out.push(code as u8);
            prev = code;
            continue;
        }
        // A code not yet in the table is the last string and its own first byte.
        let (known, more) = if code < next {
            (code, 0)
        } else if code == next {
            (prev, 1)
        } else {
            return Err(Error::Damaged);
        };
        let len = length[known] as usize;
        let start = out.len();
        out.resize(start + len + more, 0);
        let (mut c, mut i) = (known, start + len);
        while i > start {
            i -= 1;
            out[i] = suffix[c];
            c = prefix[c] as usize;
        }
        let first = out[start];
        if more == 1 {
            out[start + len] = first;
        }
        if next < 4096 {
            prefix[next] = prev as u16;
            suffix[next] = first;
            length[next] = length[prev] + 1;
            next += 1;
            if next + tiff as usize == 1 << width && width < 12 {
                width += 1;
            }
        }
        prev = code;
    }
    Ok(())
}

/// The first frame.
pub fn decode(d: &[u8]) -> Result<Image, Error> {
    let mut first = None;
    walk(d, true, &mut |im, _| {
        first = Some(Image { w: im.w, h: im.h, data: im.data.clone() });
        false
    })?;
    first.ok_or(Error::Damaged)
}

/// Every frame as the whole picture at that moment, one after another, and
/// how long each stays, in milliseconds as the file says (0 if it does not).
pub fn frames(d: &[u8]) -> Result<(Image, Vec<u32>), Error> {
    let mut all = Image { w: 0, h: 0, data: Vec::new() };
    let mut delays = Vec::new();
    let mut failed = None;
    walk(d, true, &mut |im, delay| {
        (all.w, all.h) = (im.w, im.h);
        if (delays.len() + 1) * im.w * im.h > MAX_PIXELS {
            failed = Some(Error::TooLarge);
        } else if all.data.try_reserve(im.data.len()).is_err() {
            failed = Some(Error::Memory);
        } else {
            all.data.extend_from_slice(&im.data);
            delays.push(delay);
        }
        failed.is_none()
    })?;
    match failed {
        Some(e) => Err(e),
        None if delays.is_empty() => Err(Error::Damaged),
        None => Ok((all, delays)),
    }
}

/// Its size, how many frames it has, and whether any pixel can be clear.
pub fn info(d: &[u8]) -> Result<(usize, usize, usize, bool), Error> {
    let (mut frames, mut size) = (0, (0, 0));
    let clear = walk(d, false, &mut |im, _| {
        frames += 1;
        size = (im.w, im.h);
        true
    })?;
    Ok((size.0, size.1, frames, clear))
}

/// Goes through the file, handing `each` the picture after every frame and
/// that frame's delay, until it says stop. Without `pixels` nothing is
/// decoded: the frames are only counted. Says whether a frame had a clear colour.
fn walk(d: &[u8], pixels: bool, each: &mut dyn FnMut(&Image, u32) -> bool) -> Result<bool, Error> {
    let byte = |at: usize| d.get(at).copied().ok_or(Error::Short);
    let le16 = |at: usize| d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or(Error::Short);
    let table = |at: usize, n: usize| d.get(at..at + 3 * n).ok_or(Error::Short);
    let (w, h, flags) = (le16(6)?, le16(8)?, byte(10)?);
    sized(w, h)?;
    let mut at = 13;
    let mut global: &[u8] = &[];
    if flags & 0x80 != 0 {
        let n = 2 << (flags & 7);
        global = table(at, n)?;
        at += 3 * n;
    }
    let mut canvas = Image { w, h, data: if pixels { bytes(w * h * 4)? } else { Vec::new() } };
    let mut before: Vec<u8> = Vec::new();
    let mut indices: Vec<u8> = Vec::new();
    let mut packed: Vec<u8> = Vec::new();
    // What the graphic control before a frame said: disposal, delay, the clear index.
    let (mut dispose, mut delay, mut key) = (0u8, 0u32, None);
    let (mut any, mut clear) = (false, false);
    loop {
        // (A file that just stops after a frame is taken as ended.)
        let Some(&kind) = d.get(at) else { break };
        at += 1;
        match kind {
            0x3b => break,
            0x21 => {
                let label = byte(at)?;
                at += 1;
                if label == 0xf9 && byte(at)? >= 4 {
                    let f = byte(at + 1)?;
                    dispose = (f >> 2) & 7;
                    delay = le16(at + 2)? as u32 * 10;
                    key = if f & 1 != 0 { Some(byte(at + 4)?) } else { None };
                }
                // Its sub-blocks, to the empty one.
                loop {
                    let n = byte(at)? as usize;
                    at += 1 + n;
                    if n == 0 {
                        break;
                    }
                }
            }
            0x2c => {
                let (x0, y0, fw, fh, f) = (le16(at)?, le16(at + 2)?, le16(at + 4)?, le16(at + 6)?, byte(at + 8)?);
                at += 9;
                let mut colours = global;
                if f & 0x80 != 0 {
                    let n = 2 << (f & 7);
                    colours = table(at, n)?;
                    at += 3 * n;
                }
                let lit = byte(at)? as u32;
                at += 1;
                packed.clear();
                loop {
                    let n = byte(at)? as usize;
                    at += 1;
                    if n == 0 {
                        break;
                    }
                    if pixels {
                        packed.extend_from_slice(d.get(at..at + n).ok_or(Error::Short)?);
                    }
                    at += n;
                }
                clear |= key.is_some();
                if pixels {
                    if !(2..=8).contains(&lit) {
                        return Err(Error::Damaged);
                    }
                    indices.clear();
                    lzw(&packed, lit, false, &mut indices, fw * fh)?;
                    indices.resize(fw * fh, key.unwrap_or(0));
                    if dispose == 3 {
                        before.clear();
                        before.extend_from_slice(&canvas.data);
                    }
                    // An interlaced frame's rows come in four passes.
                    let mut row = 0;
                    let passes: &[(usize, usize)] =
                        if f & 0x40 != 0 { &[(0, 8), (4, 8), (2, 4), (1, 2)] } else { &[(0, 1)] };
                    for &(from, step) in passes {
                        for y in (from..fh).step_by(step) {
                            let line = &indices[row * fw..(row + 1) * fw];
                            row += 1;
                            if y0 + y >= h {
                                continue;
                            }
                            for (x, &i) in line.iter().enumerate().take(w.saturating_sub(x0)) {
                                if Some(i) == key {
                                    continue;
                                }
                                let c = colours.get(3 * i as usize..3 * i as usize + 3).unwrap_or(&[0, 0, 0]);
                                let o = ((y0 + y) * w + x0 + x) * 4;
                                canvas.data[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                            }
                        }
                    }
                }
                any = true;
                let go = each(&canvas, delay);
                if !go {
                    break;
                }
                if pixels {
                    // What becomes of this frame before the next: left, cleared, or taken back.
                    if dispose == 2 {
                        for y in y0..(y0 + fh).min(h) {
                            canvas.data[(y * w + x0.min(w)) * 4..(y * w + (x0 + fw).min(w)) * 4].fill(0);
                        }
                    } else if dispose == 3 {
                        canvas.data.copy_from_slice(&before);
                    }
                }
                (dispose, delay, key) = (0, 0, None);
            }
            _ => return Err(Error::Damaged),
        }
    }
    if !any {
        return Err(Error::Damaged);
    }
    Ok(clear)
}
