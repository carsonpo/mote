// The charsets battery's core: the decoders of the WHATWG Encoding Standard's seven multi-byte
// encodings (Shift_JIS, EUC-JP, ISO-2022-JP, GBK, gb18030, Big5, EUC-KR), step for step as the
// standard writes them, with its error mode "replacement" (an error is U+FFFD), as a browser's
// `TextDecoder(label).decode(bytes)` reads a whole buffer. No `std`, no allocation: the indexes
// are expanded into slices the caller holds (`expand`), and code points are handed to a closure.
// Also compiled into the compiler's unit tests (`#[path]` in main.rs).
//
// The tables (tables.rs) are written by tools/charset-tables.mjs from the standard's own index
// files at a pinned commit.

/// Base64 read back when the battery is compiled: what tables.rs writes its indexes in.
const fn unbase64<const N: usize>(s: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    let (mut i, mut o, mut acc, mut bits) = (0, 0, 0u32, 0);
    while i < s.len() {
        let c = s[i];
        i += 1;
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out[o] = (acc >> bits) as u8;
            o += 1;
            acc &= (1 << bits) - 1;
        }
    }
    out
}

include!("tables.rs");

/// The encodings, by the number a caller names them with.
pub const SHIFT_JIS: u32 = 0;
pub const EUC_JP: u32 = 1;
pub const ISO_2022_JP: u32 = 2;
pub const GBK: u32 = 3;
pub const GB18030_ENC: u32 = 4;
pub const BIG5_ENC: u32 = 5;
pub const EUC_KR_ENC: u32 = 6;

/// An index's runs (tables.rs) written out into `out`, one code point a pointer (0: none; no
/// index maps a pointer to U+0000). `out` is the index's SIZE long, and all 0 to begin with.
pub fn expand(runs: &[u8], out: &mut [u32]) {
    let mut at = 0;
    let mut next = || {
        let (mut n, mut shift) = (0u64, 0);
        while at < runs.len() {
            let b = runs[at];
            at += 1;
            n |= ((b & 127) as u64) << shift;
            shift += 7;
            if b < 128 {
                break;
            }
        }
        n
    };
    let (mut pointer, mut cp) = (0usize, 0i64);
    loop {
        let gap = next() as usize;
        let step = next() as i64;
        let len = next() as usize + 1;
        pointer += gap;
        cp += if step & 1 == 1 { -(step + 1) / 2 } else { step / 2 };
        if pointer + len > out.len() {
            break;
        }
        for k in 0..len {
            out[pointer + k] = (cp + k as i64) as u32;
        }
        pointer += len;
        cp += len as i64;
        if pointer == out.len() {
            break;
        }
    }
}

/// The expanded indexes an encoding needs (the others may be empty).
pub struct Indexes<'a> {
    pub jis0208: &'a [u32],
    pub jis0212: &'a [u32],
    pub gb18030: &'a [u32],
    pub big5: &'a [u32],
    pub euc_kr: &'a [u32],
}

/// Which indexes an encoding reads: jis0208, jis0212, gb18030, big5, euc-kr.
pub fn needs(encoding: u32) -> [bool; 5] {
    match encoding {
        SHIFT_JIS | ISO_2022_JP => [true, false, false, false, false],
        EUC_JP => [true, true, false, false, false],
        GBK | GB18030_ENC => [false, false, true, false, false],
        BIG5_ENC => [false, false, false, true, false],
        _ => [false, false, false, false, true],
    }
}

/// The index code point for `pointer`, or none.
fn at(index: &[u32], pointer: usize) -> Option<u32> {
    match index.get(pointer) {
        Some(&cp) if cp != 0 => Some(cp),
        _ => None,
    }
}

/// The index gb18030 ranges code point for `pointer`.
fn ranges_code_point(pointer: u32) -> Option<u32> {
    if (pointer > 39419 && pointer < 189000) || pointer > 1237575 {
        return None;
    }
    if pointer == 7457 {
        return Some(0xE7C7);
    }
    // The last pointer in the ranges that is not more than `pointer`.
    let i = GB18030_RANGES.partition_point(|&(p, _)| p <= pointer);
    let (offset, cp) = GB18030_RANGES[i - 1];
    Some(cp + pointer - offset)
}

const FFFD: u32 = 0xFFFD;

/// `input` decoded in `encoding`, each code point handed to `out` (U+FFFD for an error). Unknown
/// numbers are EUC-KR's: the caller names only these seven.
pub fn decode(encoding: u32, input: &[u8], ix: &Indexes, out: &mut impl FnMut(u32)) {
    match encoding {
        SHIFT_JIS => shift_jis(input, ix.jis0208, out),
        EUC_JP => euc_jp(input, ix.jis0208, ix.jis0212, out),
        ISO_2022_JP => iso_2022_jp(input, ix.jis0208, out),
        GBK | GB18030_ENC => gb18030(input, ix.gb18030, out),
        BIG5_ENC => big5(input, ix.big5, out),
        _ => euc_kr(input, ix.euc_kr, out),
    }
}

// In each decoder `i` is the I/O queue's head: "restore n bytes to the queue" is `i -= n`, as the
// bytes restored are always the ones just read, in their order.

fn shift_jis(input: &[u8], jis0208: &[u32], out: &mut impl FnMut(u32)) {
    let mut leading = 0u8;
    let mut i = 0;
    loop {
        let Some(&byte) = input.get(i) else {
            if leading != 0 {
                out(FFFD);
            }
            return;
        };
        i += 1;
        if leading != 0 {
            let lead = leading as usize;
            leading = 0;
            let b = byte as usize;
            let offset = if byte < 0x7F { 0x40 } else { 0x41 };
            let lead_offset = if lead < 0xA0 { 0x81 } else { 0xC1 };
            let pointer = if (0x40..=0x7E).contains(&byte) || (0x80..=0xFC).contains(&byte) {
                Some((lead - lead_offset) * 188 + b - offset)
            } else {
                None
            };
            if let Some(p) = pointer {
                if (8836..=10715).contains(&p) {
                    out((0xE000 - 8836 + p) as u32);
                    continue;
                }
            }
            match pointer.and_then(|p| at(jis0208, p)) {
                Some(cp) => out(cp),
                None => {
                    if byte < 0x80 {
                        i -= 1;
                    }
                    out(FFFD);
                }
            }
            continue;
        }
        match byte {
            0x00..=0x80 => out(byte as u32),
            0xA1..=0xDF => out(0xFF61 - 0xA1 + byte as u32),
            0x81..=0x9F | 0xE0..=0xFC => leading = byte,
            _ => out(FFFD),
        }
    }
}

fn euc_jp(input: &[u8], jis0208: &[u32], jis0212: &[u32], out: &mut impl FnMut(u32)) {
    let mut leading = 0u8;
    let mut is_0212 = false;
    let mut i = 0;
    loop {
        let Some(&byte) = input.get(i) else {
            if leading != 0 {
                out(FFFD);
            }
            return;
        };
        i += 1;
        if leading == 0x8E && (0xA1..=0xDF).contains(&byte) {
            leading = 0;
            out(0xFF61 - 0xA1 + byte as u32);
            continue;
        }
        if leading == 0x8F && (0xA1..=0xFE).contains(&byte) {
            is_0212 = true;
            leading = byte;
            continue;
        }
        if leading != 0 {
            let lead = leading;
            leading = 0;
            let mut cp = None;
            if (0xA1..=0xFE).contains(&lead) && (0xA1..=0xFE).contains(&byte) {
                let p = (lead as usize - 0xA1) * 94 + byte as usize - 0xA1;
                cp = at(if is_0212 { jis0212 } else { jis0208 }, p);
            }
            is_0212 = false;
            match cp {
                Some(cp) => out(cp),
                None => {
                    if byte < 0x80 {
                        i -= 1;
                    }
                    out(FFFD);
                }
            }
            continue;
        }
        match byte {
            0x00..=0x7F => out(byte as u32),
            0x8E | 0x8F | 0xA1..=0xFE => leading = byte,
            _ => out(FFFD),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Jp {
    Ascii,
    Roman,
    Katakana,
    LeadByte,
    TrailByte,
    EscapeStart,
    Escape,
}

fn iso_2022_jp(input: &[u8], jis0208: &[u32], out: &mut impl FnMut(u32)) {
    let mut state = Jp::Ascii;
    let mut output_state = Jp::Ascii;
    let mut leading = 0u8;
    let mut output = false;
    let mut i = 0;
    loop {
        let byte = input.get(i).copied();
        if byte.is_some() {
            i += 1;
        }
        match state {
            Jp::Ascii | Jp::Roman | Jp::Katakana | Jp::LeadByte => match byte {
                None => return,
                Some(0x1B) => state = Jp::EscapeStart,
                Some(b) => {
                    output = false;
                    match (state, b) {
                        (Jp::Roman, 0x5C) => out(0xA5),
                        (Jp::Roman, 0x7E) => out(0x203E),
                        (Jp::Ascii | Jp::Roman, 0x00..=0x7F) if b != 0x0E && b != 0x0F => out(b as u32),
                        (Jp::Katakana, 0x21..=0x5F) => out(0xFF61 - 0x21 + b as u32),
                        (Jp::LeadByte, 0x21..=0x7E) => {
                            leading = b;
                            state = Jp::TrailByte;
                        }
                        _ => out(FFFD),
                    }
                }
            },
            Jp::TrailByte => match byte {
                Some(0x1B) => {
                    state = Jp::EscapeStart;
                    out(FFFD);
                }
                Some(b @ 0x21..=0x7E) => {
                    state = Jp::LeadByte;
                    let p = (leading as usize - 0x21) * 94 + b as usize - 0x21;
                    out(at(jis0208, p).unwrap_or(FFFD));
                }
                _ => {
                    state = Jp::LeadByte;
                    out(FFFD);
                }
            },
            Jp::EscapeStart => {
                if let Some(b @ (0x24 | 0x28)) = byte {
                    leading = b;
                    state = Jp::Escape;
                    continue;
                }
                if byte.is_some() {
                    i -= 1;
                }
                output = false;
                state = output_state;
                out(FFFD);
            }
            Jp::Escape => {
                let lead = leading;
                leading = 0;
                let next = match (lead, byte) {
                    (0x28, Some(0x42)) => Some(Jp::Ascii),
                    (0x28, Some(0x4A)) => Some(Jp::Roman),
                    (0x28, Some(0x49)) => Some(Jp::Katakana),
                    (0x24, Some(0x40 | 0x42)) => Some(Jp::LeadByte),
                    _ => None,
                };
                if let Some(s) = next {
                    state = s;
                    output_state = s;
                    let was = output;
                    output = true;
                    if was {
                        out(FFFD);
                    }
                    continue;
                }
                // Restore the leading byte (and this one) to the queue.
                i -= if byte.is_some() { 2 } else { 1 };
                output = false;
                state = output_state;
                out(FFFD);
            }
        }
    }
}

fn gb18030(input: &[u8], index: &[u32], out: &mut impl FnMut(u32)) {
    let (mut first, mut second, mut third) = (0u8, 0u8, 0u8);
    let mut i = 0;
    loop {
        let Some(&byte) = input.get(i) else {
            if first != 0 || second != 0 || third != 0 {
                out(FFFD);
            }
            return;
        };
        i += 1;
        if third != 0 {
            if !(0x30..=0x39).contains(&byte) {
                i -= 3;
                (first, second, third) = (0, 0, 0);
                out(FFFD);
                continue;
            }
            let pointer = (first as u32 - 0x81) * (10 * 126 * 10)
                + (second as u32 - 0x30) * (10 * 126)
                + (third as u32 - 0x81) * 10
                + byte as u32
                - 0x30;
            (first, second, third) = (0, 0, 0);
            out(ranges_code_point(pointer).unwrap_or(FFFD));
            continue;
        }
        if second != 0 {
            if (0x81..=0xFE).contains(&byte) {
                third = byte;
                continue;
            }
            i -= 2;
            (first, second) = (0, 0);
            out(FFFD);
            continue;
        }
        if first != 0 {
            if (0x30..=0x39).contains(&byte) {
                second = byte;
                continue;
            }
            let lead = first as usize;
            first = 0;
            let offset = if byte < 0x7F { 0x40 } else { 0x41 };
            let pointer = if (0x40..=0x7E).contains(&byte) || (0x80..=0xFE).contains(&byte) {
                Some((lead - 0x81) * 190 + byte as usize - offset)
            } else {
                None
            };
            match pointer.and_then(|p| at(index, p)) {
                Some(cp) => out(cp),
                None => {
                    if byte < 0x80 {
                        i -= 1;
                    }
                    out(FFFD);
                }
            }
            continue;
        }
        match byte {
            0x00..=0x7F => out(byte as u32),
            0x80 => out(0x20AC),
            0x81..=0xFE => first = byte,
            _ => out(FFFD),
        }
    }
}

fn big5(input: &[u8], index: &[u32], out: &mut impl FnMut(u32)) {
    let mut leading = 0u8;
    let mut i = 0;
    loop {
        let Some(&byte) = input.get(i) else {
            if leading != 0 {
                out(FFFD);
            }
            return;
        };
        i += 1;
        if leading != 0 {
            let lead = leading as usize;
            leading = 0;
            let offset = if byte < 0x7F { 0x40 } else { 0x62 };
            let pointer = if (0x40..=0x7E).contains(&byte) || (0xA1..=0xFE).contains(&byte) {
                Some((lead - 0x81) * 157 + byte as usize - offset)
            } else {
                None
            };
            // The four pointers that are two code points each.
            let two = match pointer {
                Some(1133) => Some((0x00CA, 0x0304)),
                Some(1135) => Some((0x00CA, 0x030C)),
                Some(1164) => Some((0x00EA, 0x0304)),
                Some(1166) => Some((0x00EA, 0x030C)),
                _ => None,
            };
            if let Some((a, b)) = two {
                out(a);
                out(b);
                continue;
            }
            match pointer.and_then(|p| at(index, p)) {
                Some(cp) => out(cp),
                None => {
                    if byte < 0x80 {
                        i -= 1;
                    }
                    out(FFFD);
                }
            }
            continue;
        }
        match byte {
            0x00..=0x7F => out(byte as u32),
            0x81..=0xFE => leading = byte,
            _ => out(FFFD),
        }
    }
}

fn euc_kr(input: &[u8], index: &[u32], out: &mut impl FnMut(u32)) {
    let mut leading = 0u8;
    let mut i = 0;
    loop {
        let Some(&byte) = input.get(i) else {
            if leading != 0 {
                out(FFFD);
            }
            return;
        };
        i += 1;
        if leading != 0 {
            let lead = leading as usize;
            leading = 0;
            let pointer =
                if (0x41..=0xFE).contains(&byte) { Some((lead - 0x81) * 190 + byte as usize - 0x41) } else { None };
            match pointer.and_then(|p| at(index, p)) {
                Some(cp) => out(cp),
                None => {
                    if byte < 0x80 {
                        i -= 1;
                    }
                    out(FFFD);
                }
            }
            continue;
        }
        match byte {
            0x00..=0x7F => out(byte as u32),
            0x81..=0xFE => leading = byte,
            _ => out(FFFD),
        }
    }
}
