//! Barcodes of bars and spaces, read along lines through a picture: EAN-13
//! (UPC-A is EAN-13 with a leading 0), EAN-8, Code 128, Code 39 and
//! Interleaved 2 of 5. A line is turned into runs of light and dark, and
//! each kind is looked for among the runs, forwards and backwards. The
//! kinds with a check digit are believed from one line; Code 39 and ITF,
//! which have none, need two lines to agree.

use alloc::string::String;
use alloc::vec::Vec;

/// How far `runs` are from `pattern` (widths in modules, `modules` in all):
/// the worst single difference and the mean, both in modules.
fn misfit(runs: &[u32], pattern: &[u8], modules: u32) -> (f64, f64) {
    let unit = runs.iter().sum::<u32>() as f64 / modules as f64;
    let (mut worst, mut sum) = (0f64, 0f64);
    for (r, p) in runs.iter().zip(pattern) {
        let d = *r as f64 / unit - *p as f64;
        let d = if d < 0.0 { -d } else { d };
        worst = worst.max(d);
        sum += d;
    }
    (worst, sum / pattern.len() as f64)
}

/// The pattern that `runs` fit best, if they fit one well.
fn best<const N: usize>(runs: &[u32], patterns: &[[u8; N]], modules: u32) -> Option<usize> {
    let mut found = None;
    let mut least = 0.3;
    for (i, p) in patterns.iter().enumerate() {
        let (worst, mean) = misfit(runs, p, modules);
        if worst < 0.75 && mean < least {
            least = mean;
            found = Some(i);
        }
    }
    found
}

/// Whether the light run before index `i` is wide enough to be the margin
/// of a code whose module is `unit` pixels.
fn quiet(runs: &[u32], i: usize, unit: f64) -> bool {
    i == 0 || runs[i - 1] as f64 >= 3.0 * unit || i == 1
}

// ---------------------------------------------------------------- EAN, UPC

/// The left-hand "odd" digits as space, bar, space, bar; the "even" ones are
/// these backwards, and the right-hand ones are these starting with a bar.
const EAN: [[u8; 4]; 10] = [
    [3, 2, 1, 1],
    [2, 2, 2, 1],
    [2, 1, 2, 2],
    [1, 4, 1, 1],
    [1, 1, 3, 2],
    [1, 2, 3, 1],
    [1, 1, 1, 4],
    [1, 3, 1, 2],
    [1, 2, 1, 3],
    [3, 1, 1, 2],
];
/// Which left-hand digits of an EAN-13 are "even", as bits, for each first digit.
const FIRST: [u8; 10] =
    [0b000000, 0b001011, 0b001101, 0b001110, 0b010011, 0b011001, 0b011100, 0b010101, 0b010110, 0b011010];

fn ean_digit(runs: &[u32], even: bool) -> Option<u8> {
    let r: [u32; 4] = if even { [runs[3], runs[2], runs[1], runs[0]] } else { [runs[0], runs[1], runs[2], runs[3]] };
    best(&r, &EAN, 7).map(|d| d as u8)
}

fn ean(runs: &[u32], i: usize, half: usize) -> Option<String> {
    let need = 3 + 4 * half + 5 + 4 * half + 3;
    let all = runs.get(i..i + need)?;
    let unit = all.iter().sum::<u32>() as f64 / (7 * 2 * half + 11) as f64;
    if !quiet(runs, i, unit) || misfit(&all[..3], &[1, 1, 1], 3).0 > 0.6 {
        return None;
    }
    let mid = 3 + 4 * half;
    if misfit(&all[mid..mid + 5], &[1, 1, 1, 1, 1], 5).0 > 0.6 || misfit(&all[need - 3..], &[1, 1, 1], 3).0 > 0.6 {
        return None;
    }
    let mut digits: Vec<u8> = Vec::new();
    let mut parity = 0u8;
    for k in 0..half {
        let r = &all[3 + 4 * k..7 + 4 * k];
        match (ean_digit(r, false), ean_digit(r, true)) {
            (Some(d), None) => digits.push(d),
            (None, Some(d)) if half == 6 => {
                digits.push(d);
                parity |= 1 << (5 - k);
            }
            // A digit that fits both ways is the one that fits better.
            (Some(a), Some(b)) if half == 6 => {
                let back = [r[3], r[2], r[1], r[0]];
                if misfit(r, &EAN[a as usize], 7).1 <= misfit(&back, &EAN[b as usize], 7).1 {
                    digits.push(a)
                } else {
                    digits.push(b);
                    parity |= 1 << (5 - k);
                }
            }
            (Some(d), Some(_)) => digits.push(d),
            _ => return None,
        }
    }
    for k in 0..half {
        digits.push(ean_digit(&all[mid + 5 + 4 * k..mid + 9 + 4 * k], false)?);
    }
    if half == 6 {
        digits.insert(0, FIRST.iter().position(|p| *p == parity)? as u8);
    }
    // From the right, every other digit counts three times; the sum ends in 0.
    let sum: u32 = digits.iter().rev().enumerate().map(|(k, d)| *d as u32 * if k % 2 == 1 { 3 } else { 1 }).sum();
    (sum % 10 == 0).then(|| digits.iter().map(|d| (b'0' + d) as char).collect())
}

// ---------------------------------------------------------------- Code 128

/// Each symbol as bar, space, bar, space, bar, space: 11 modules. The last
/// three are the starts for sets A, B and C; the stop is 2331112.
const C128: [[u8; 6]; 106] = [
    [2, 1, 2, 2, 2, 2],
    [2, 2, 2, 1, 2, 2],
    [2, 2, 2, 2, 2, 1],
    [1, 2, 1, 2, 2, 3],
    [1, 2, 1, 3, 2, 2],
    [1, 3, 1, 2, 2, 2],
    [1, 2, 2, 2, 1, 3],
    [1, 2, 2, 3, 1, 2],
    [1, 3, 2, 2, 1, 2],
    [2, 2, 1, 2, 1, 3],
    [2, 2, 1, 3, 1, 2],
    [2, 3, 1, 2, 1, 2],
    [1, 1, 2, 2, 3, 2],
    [1, 2, 2, 1, 3, 2],
    [1, 2, 2, 2, 3, 1],
    [1, 1, 3, 2, 2, 2],
    [1, 2, 3, 1, 2, 2],
    [1, 2, 3, 2, 2, 1],
    [2, 2, 3, 2, 1, 1],
    [2, 2, 1, 1, 3, 2],
    [2, 2, 1, 2, 3, 1],
    [2, 1, 3, 2, 1, 2],
    [2, 2, 3, 1, 1, 2],
    [3, 1, 2, 1, 3, 1],
    [3, 1, 1, 2, 2, 2],
    [3, 2, 1, 1, 2, 2],
    [3, 2, 1, 2, 2, 1],
    [3, 1, 2, 2, 1, 2],
    [3, 2, 2, 1, 1, 2],
    [3, 2, 2, 2, 1, 1],
    [2, 1, 2, 1, 2, 3],
    [2, 1, 2, 3, 2, 1],
    [2, 3, 2, 1, 2, 1],
    [1, 1, 1, 3, 2, 3],
    [1, 3, 1, 1, 2, 3],
    [1, 3, 1, 3, 2, 1],
    [1, 1, 2, 3, 1, 3],
    [1, 3, 2, 1, 1, 3],
    [1, 3, 2, 3, 1, 1],
    [2, 1, 1, 3, 1, 3],
    [2, 3, 1, 1, 1, 3],
    [2, 3, 1, 3, 1, 1],
    [1, 1, 2, 1, 3, 3],
    [1, 1, 2, 3, 3, 1],
    [1, 3, 2, 1, 3, 1],
    [1, 1, 3, 1, 2, 3],
    [1, 1, 3, 3, 2, 1],
    [1, 3, 3, 1, 2, 1],
    [3, 1, 3, 1, 2, 1],
    [2, 1, 1, 3, 3, 1],
    [2, 3, 1, 1, 3, 1],
    [2, 1, 3, 1, 1, 3],
    [2, 1, 3, 3, 1, 1],
    [2, 1, 3, 1, 3, 1],
    [3, 1, 1, 1, 2, 3],
    [3, 1, 1, 3, 2, 1],
    [3, 3, 1, 1, 2, 1],
    [3, 1, 2, 1, 1, 3],
    [3, 1, 2, 3, 1, 1],
    [3, 3, 2, 1, 1, 1],
    [3, 1, 4, 1, 1, 1],
    [2, 2, 1, 4, 1, 1],
    [4, 3, 1, 1, 1, 1],
    [1, 1, 1, 2, 2, 4],
    [1, 1, 1, 4, 2, 2],
    [1, 2, 1, 1, 2, 4],
    [1, 2, 1, 4, 2, 1],
    [1, 4, 1, 1, 2, 2],
    [1, 4, 1, 2, 2, 1],
    [1, 1, 2, 2, 1, 4],
    [1, 1, 2, 4, 1, 2],
    [1, 2, 2, 1, 1, 4],
    [1, 2, 2, 4, 1, 1],
    [1, 4, 2, 1, 1, 2],
    [1, 4, 2, 2, 1, 1],
    [2, 4, 1, 2, 1, 1],
    [2, 2, 1, 1, 1, 4],
    [4, 1, 3, 1, 1, 1],
    [2, 4, 1, 1, 1, 2],
    [1, 3, 4, 1, 1, 1],
    [1, 1, 1, 2, 4, 2],
    [1, 2, 1, 1, 4, 2],
    [1, 2, 1, 2, 4, 1],
    [1, 1, 4, 2, 1, 2],
    [1, 2, 4, 1, 1, 2],
    [1, 2, 4, 2, 1, 1],
    [4, 1, 1, 2, 1, 2],
    [4, 2, 1, 1, 1, 2],
    [4, 2, 1, 2, 1, 1],
    [2, 1, 2, 1, 4, 1],
    [2, 1, 4, 1, 2, 1],
    [4, 1, 2, 1, 2, 1],
    [1, 1, 1, 1, 4, 3],
    [1, 1, 1, 3, 4, 1],
    [1, 3, 1, 1, 4, 1],
    [1, 1, 4, 1, 1, 3],
    [1, 1, 4, 3, 1, 1],
    [4, 1, 1, 1, 1, 3],
    [4, 1, 1, 3, 1, 1],
    [1, 1, 3, 1, 4, 1],
    [1, 1, 4, 1, 3, 1],
    [3, 1, 1, 1, 4, 1],
    [4, 1, 1, 1, 3, 1],
    [2, 1, 1, 4, 1, 2],
    [2, 1, 1, 2, 1, 4],
    [2, 1, 1, 2, 3, 2],
];

fn code128(runs: &[u32], i: usize) -> Option<String> {
    let first = runs.get(i..i + 6)?;
    let start = (103..106).find(|&s| {
        let (worst, mean) = misfit(first, &C128[s], 11);
        worst < 0.75 && mean < 0.3
    })?;
    if !quiet(runs, i, first.iter().sum::<u32>() as f64 / 11.0) {
        return None;
    }
    let mut codes: Vec<usize> = Vec::new();
    let mut at = i + 6;
    loop {
        // The stop is seven runs, 13 modules.
        if let Some(stop) = runs.get(at..at + 7) {
            let (worst, mean) = misfit(stop, &[2, 3, 3, 1, 1, 1, 2], 13);
            if worst < 0.75 && mean < 0.3 {
                break;
            }
        }
        codes.push(best(runs.get(at..at + 6)?, &C128, 11)?);
        at += 6;
    }
    let check = codes.pop()?;
    let sum: usize = start + codes.iter().enumerate().map(|(k, c)| (k + 1) * c).sum::<usize>();
    if sum % 103 != check || codes.is_empty() {
        return None;
    }
    // The sets: A is capitals and controls, B is capitals and small letters, C is pairs of digits.
    let mut out = String::new();
    let mut set = start - 103;
    let mut once = None;
    for &c in &codes {
        let now = once.take().unwrap_or(set);
        match (now, c) {
            (2, 0..=99) => {
                out.push((b'0' + (c / 10) as u8) as char);
                out.push((b'0' + (c % 10) as u8) as char);
            }
            (2, 100) => set = 1,
            (2, 101) => set = 0,
            (0 | 1, 0..=63) => out.push((c as u8 + 32) as char),
            (0, 64..=95) => out.push((c as u8 - 64) as char),
            (1, 64..=95) => out.push((c as u8 + 32) as char),
            (0, 98) => once = Some(1),
            (1, 98) => once = Some(0),
            (0 | 1, 99) => set = 2,
            (0, 100) => set = 1,
            (1, 101) => set = 0,
            // The function codes say nothing here.
            _ => {}
        }
    }
    Some(out)
}

// ----------------------------------------------------------------- Code 39

/// Each character's nine elements (bar first), a bit set where one is wide.
const C39: [(u8, u16); 44] = [
    (b'0', 0b000110100),
    (b'1', 0b100100001),
    (b'2', 0b001100001),
    (b'3', 0b101100000),
    (b'4', 0b000110001),
    (b'5', 0b100110000),
    (b'6', 0b001110000),
    (b'7', 0b000100101),
    (b'8', 0b100100100),
    (b'9', 0b001100100),
    (b'A', 0b100001001),
    (b'B', 0b001001001),
    (b'C', 0b101001000),
    (b'D', 0b000011001),
    (b'E', 0b100011000),
    (b'F', 0b001011000),
    (b'G', 0b000001101),
    (b'H', 0b100001100),
    (b'I', 0b001001100),
    (b'J', 0b000011100),
    (b'K', 0b100000011),
    (b'L', 0b001000011),
    (b'M', 0b101000010),
    (b'N', 0b000010011),
    (b'O', 0b100010010),
    (b'P', 0b001010010),
    (b'Q', 0b000000111),
    (b'R', 0b100000110),
    (b'S', 0b001000110),
    (b'T', 0b000010110),
    (b'U', 0b110000001),
    (b'V', 0b011000001),
    (b'W', 0b111000000),
    (b'X', 0b010010001),
    (b'Y', 0b110010000),
    (b'Z', 0b011010000),
    (b'-', 0b010000101),
    (b'.', 0b110000100),
    (b' ', 0b011000100),
    (b'*', 0b010010100),
    (b'$', 0b010101000),
    (b'/', 0b010100010),
    (b'+', 0b010001010),
    (b'%', 0b000101010),
];

/// Which of `n` runs are wide, as bits (the first run highest), when wide
/// and narrow are told apart cleanly; and the narrow width.
fn wide(runs: &[u32]) -> Option<(u16, f64)> {
    let (lo, hi) = (*runs.iter().min()?, *runs.iter().max()?);
    let cut = (lo + hi) as f64 / 2.0;
    let mut bits = 0u16;
    let (mut narrow, mut n, mut broad, mut b) = (0u32, 0u32, 0u32, 0u32);
    for &r in runs {
        bits <<= 1;
        if r as f64 > cut {
            bits |= 1;
            broad += r;
            b += 1;
        } else {
            narrow += r;
            n += 1;
        }
    }
    if n == 0 || b == 0 {
        return Some((bits, lo as f64));
    }
    let ratio = (broad as f64 / b as f64) / (narrow as f64 / n as f64);
    (1.6..=4.0).contains(&ratio).then_some((bits, narrow as f64 / n as f64))
}

fn code39(runs: &[u32], i: usize) -> Option<String> {
    let mut out = String::new();
    let mut at = i;
    loop {
        let (bits, narrow) = wide(runs.get(at..at + 9)?)?;
        let c = C39.iter().find(|c| c.1 == bits)?.0;
        if at == i {
            if c != b'*' || !quiet(runs, i, narrow) {
                return None;
            }
        } else if c == b'*' {
            // Margin after the stop, or the end of the line.
            let after = runs.get(at + 9).map_or(true, |r| *r as f64 >= 3.0 * narrow);
            return (after && !out.is_empty()).then_some(out);
        } else {
            out.push(c as char);
        }
        // The gap between characters is a narrow space.
        if *runs.get(at + 9)? as f64 > 3.0 * narrow {
            return None;
        }
        at += 10;
    }
}

// ------------------------------------------------------- Interleaved 2 of 5

/// Each digit's five elements, a bit set where one is wide.
const ITF: [u8; 10] = [0b00110, 0b10001, 0b01001, 0b11000, 0b00101, 0b10100, 0b01100, 0b00011, 0b10010, 0b01010];

fn itf(runs: &[u32], i: usize) -> Option<String> {
    // Four narrow elements start it.
    let start = runs.get(i..i + 4)?;
    let narrow = start.iter().sum::<u32>() as f64 / 4.0;
    if misfit(start, &[1, 1, 1, 1], 4).0 > 0.5 || !quiet(runs, i, narrow * 2.0) {
        return None;
    }
    let mut out = String::new();
    let mut at = i + 4;
    loop {
        // A wide bar, a narrow space and a narrow bar stop it, with margin after.
        if out.len() >= 6 {
            if let Some(stop) = runs.get(at..at + 3) {
                let after = runs.get(at + 3).map_or(true, |r| *r as f64 >= 5.0 * narrow);
                let fits =
                    stop[0] as f64 > 1.6 * narrow && (stop[1] as f64) < 1.6 * narrow && (stop[2] as f64) < 1.6 * narrow;
                if after && fits {
                    return Some(out);
                }
            }
        }
        let pair = runs.get(at..at + 10)?;
        let (bits, _) = wide(pair)?;
        // The bars are one digit and the spaces between them the next.
        let (mut bars, mut spaces) = (0u8, 0u8);
        for k in 0..5 {
            bars = bars << 1 | (bits >> (9 - 2 * k) & 1) as u8;
            spaces = spaces << 1 | (bits >> (8 - 2 * k) & 1) as u8;
        }
        out.push((b'0' + ITF.iter().position(|p| *p == bars)? as u8) as char);
        out.push((b'0' + ITF.iter().position(|p| *p == spaces)? as u8) as char);
        at += 10;
    }
}

// ------------------------------------------------------------------- lines

/// A line of brightness as runs of light and dark, light first (the first
/// may be empty). Each pixel is judged against the lightest and darkest
/// near it, so a shadow across the code does not hide it.
fn runs_of(line: &[u8]) -> Vec<u32> {
    let n = line.len();
    let reach = (n / 12).max(8);
    let mut runs = Vec::new();
    let (mut dark, mut len) = (false, 0u32);
    // The lightest and darkest in a window, kept by stepping in blocks.
    let block = reach;
    let blocks: Vec<(u8, u8)> =
        line.chunks(block).map(|c| (*c.iter().min().unwrap_or(&0), *c.iter().max().unwrap_or(&0))).collect();
    for (i, &v) in line.iter().enumerate() {
        let b = i / block;
        let (mut lo, mut hi) = (255u8, 0u8);
        for k in b.saturating_sub(1)..(b + 2).min(blocks.len()) {
            lo = lo.min(blocks[k].0);
            hi = hi.max(blocks[k].1);
        }
        let now = hi - lo > 40 && (v as u32) < (lo as u32 + hi as u32) / 2;
        if now != dark {
            runs.push(len);
            len = 0;
            dark = now;
        }
        len += 1;
    }
    runs.push(len);
    runs
}

fn in_runs(runs: &[u32]) -> Option<(&'static str, String)> {
    // Every dark run may be where a code starts.
    for i in (1..runs.len()).step_by(2) {
        if let Some(t) = ean(runs, i, 6) {
            return Some(("ean_13", t));
        }
        if let Some(t) = ean(runs, i, 4) {
            return Some(("ean_8", t));
        }
        if let Some(t) = code128(runs, i) {
            return Some(("code_128", t));
        }
        if let Some(t) = code39(runs, i) {
            return Some(("code_39", t));
        }
        if let Some(t) = itf(runs, i) {
            return Some(("itf", t));
        }
    }
    None
}

/// The barcode on some line across `lum` (`w` × `h` of brightness), level
/// or upright.
pub fn scan(lum: &[u8], w: usize, h: usize) -> Option<(&'static str, String)> {
    let mut seen: Vec<(&'static str, String)> = Vec::new();
    // Lines from the middle outwards, each the mean of three neighbours.
    let order = [8usize, 6, 10, 4, 12, 7, 9, 5, 11, 3, 13, 2, 14, 1, 15];
    for upright in [false, true] {
        let (long, across) = if upright { (h, w) } else { (w, h) };
        if across < 3 || long < 20 {
            continue;
        }
        for k in order {
            let c = (across * k / 16).clamp(1, across - 2);
            let line: Vec<u8> = (0..long)
                .map(|i| {
                    let at = |c: usize| if upright { lum[i * w + c] } else { lum[c * w + i] } as u32;
                    ((at(c - 1) + at(c) + at(c + 1)) / 3) as u8
                })
                .collect();
            let mut runs = runs_of(&line);
            for _ in 0..2 {
                if let Some(found) = in_runs(&runs) {
                    let checked = matches!(found.0, "ean_13" | "ean_8" | "code_128");
                    if checked || seen.contains(&found) {
                        return Some(found);
                    }
                    seen.push(found);
                }
                // The same line read from its other end. The runs must
                // still start with a light one.
                runs.reverse();
                if runs.len() % 2 == 0 {
                    runs.insert(0, 0);
                }
            }
        }
    }
    None
}
