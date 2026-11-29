//! Outlines of an OpenType font whose glyphs are in a `CFF ` table: each is a
//! Type 2 charstring, a small program for a stack machine that moves a pen.
//! Hints are counted (their masks have to be stepped over) and otherwise
//! ignored; widths are too (`hmtx` has the advances).

use super::{u16_at, u8_at, Seg};
use alloc::vec::Vec;

/// A list of byte strings: how many, how wide each offset is, the offsets
/// (from 1), then the strings end to end.
#[derive(Clone, Copy)]
struct Index<'a> {
    d: &'a [u8],
    count: usize,
    size: usize,
}

impl<'a> Index<'a> {
    /// The list that starts at `at`, and where what follows it starts.
    fn read(d: &'a [u8], at: usize) -> Option<(Index<'a>, usize)> {
        let count = u16_at(d, at)?;
        if count == 0 {
            return Some((Index { d: &[], count: 0, size: 1 }, at + 2));
        }
        let size = u8_at(d, at + 2)?;
        if !(1..=4).contains(&size) {
            return None;
        }
        let ix = Index { d: d.get(at + 3..)?, count, size };
        let end = at + 3 + (count + 1) * size + ix.offset(count)? - 1;
        Some((ix, end))
    }

    fn offset(&self, i: usize) -> Option<usize> {
        let mut v = 0;
        for k in 0..self.size {
            v = v << 8 | u8_at(self.d, i * self.size + k)?;
        }
        Some(v)
    }

    fn get(&self, i: usize) -> Option<&'a [u8]> {
        if i >= self.count {
            return None;
        }
        let base = (self.count + 1) * self.size - 1;
        self.d.get(base + self.offset(i)?..base + self.offset(i + 1)?)
    }
}

/// The numbers before operator `wanted` in a dictionary (an operator of two
/// bytes, 12 then n, is asked for as 1200 + n).
fn entry(d: &[u8], wanted: usize) -> Option<Vec<f64>> {
    let mut stack: Vec<f64> = Vec::new();
    let mut at = 0;
    while at < d.len() {
        let b = d[at] as usize;
        at += 1;
        match b {
            0..=21 => {
                let op = if b == 12 {
                    at += 1;
                    1200 + u8_at(d, at - 1)?
                } else {
                    b
                };
                if op == wanted {
                    return Some(stack);
                }
                stack.clear();
            }
            28 => {
                stack.push(super::i16_at(d, at)? as f64);
                at += 2;
            }
            29 => {
                stack.push(super::u32_at(d, at)? as u32 as i32 as f64);
                at += 4;
            }
            // A real number, a digit to each half byte: its value is never
            // needed here, only its length.
            30 => {
                while at < d.len() {
                    let v = d[at];
                    at += 1;
                    if v & 15 == 15 || v >> 4 == 15 {
                        break;
                    }
                }
                stack.push(0.0);
            }
            32..=246 => stack.push(b as f64 - 139.0),
            247..=250 => {
                stack.push(((b - 247) * 256 + u8_at(d, at)? + 108) as f64);
                at += 1;
            }
            251..=254 => {
                stack.push(-(((b - 251) * 256 + u8_at(d, at)? + 108) as f64));
                at += 1;
            }
            _ => return None,
        }
    }
    None
}

/// The subroutines a private dictionary (at `at`, `len` long) names.
fn local_subrs(t: &[u8], len: usize, at: usize) -> Option<Index<'_>> {
    let private = t.get(at..at.checked_add(len)?)?;
    let offset = entry(private, 19)?;
    Some(Index::read(t, at + *offset.first()? as usize)?.0)
}

struct Machine<'a> {
    global: Index<'a>,
    local: Option<Index<'a>>,
    stack: Vec<f32>,
    stems: usize,
    x: f32,
    y: f32,
    open: bool,
    steps: usize,
    done: bool,
}

impl Machine<'_> {
    fn line(&mut self, path: &mut Vec<Seg>, dx: f32, dy: f32) {
        self.x += dx;
        self.y += dy;
        path.push(Seg::Line(self.x, self.y));
    }

    /// A curve by three steps: to each control point, then to its end.
    fn curve(&mut self, path: &mut Vec<Seg>, d: [f32; 6]) {
        let (ax, ay) = (self.x + d[0], self.y + d[1]);
        let (bx, by) = (ax + d[2], ay + d[3]);
        self.x = bx + d[4];
        self.y = by + d[5];
        path.push(Seg::Curve(ax, ay, bx, by, self.x, self.y));
    }

    fn move_to(&mut self, path: &mut Vec<Seg>, dx: f32, dy: f32) {
        self.x += dx;
        self.y += dy;
        path.push(Seg::Move(self.x, self.y));
        self.open = true;
    }

    fn run(&mut self, code: &[u8], depth: usize, path: &mut Vec<Seg>) -> Option<()> {
        let mut at = 0;
        while at < code.len() && !self.done {
            self.steps += 1;
            if self.steps > 200_000 || self.stack.len() > 96 {
                return None;
            }
            let b = code[at] as usize;
            at += 1;
            let n = self.stack.len();
            // (A copy of the numbers, so the pen can move while they are read.)
            let mut held = [0f32; 96];
            held[..n].copy_from_slice(&self.stack);
            let s = |i: usize| -> f32 { held.get(i).copied().unwrap_or(0.0) };
            match b {
                // Hints: two numbers each (and perhaps the width before them).
                1 | 3 | 18 | 23 => {
                    self.stems += n / 2;
                    self.stack.clear();
                }
                19 | 20 => {
                    self.stems += n / 2;
                    self.stack.clear();
                    at += self.stems.div_ceil(8);
                }
                // The moves take their numbers from the end: a width may come first.
                21 if n >= 2 => {
                    let (dx, dy) = (s(n - 2), s(n - 1));
                    self.move_to(path, dx, dy);
                    self.stack.clear();
                }
                22 if n >= 1 => {
                    let dx = s(n - 1);
                    self.move_to(path, dx, 0.0);
                    self.stack.clear();
                }
                4 if n >= 1 => {
                    let dy = s(n - 1);
                    self.move_to(path, 0.0, dy);
                    self.stack.clear();
                }
                5 => {
                    for k in 0..n / 2 {
                        let (dx, dy) = (s(k * 2), s(k * 2 + 1));
                        self.line(path, dx, dy);
                    }
                    self.stack.clear();
                }
                // Lines across and up by turns.
                6 | 7 => {
                    for k in 0..n {
                        let d = s(k);
                        if (k % 2 == 0) == (b == 6) {
                            self.line(path, d, 0.0);
                        } else {
                            self.line(path, 0.0, d);
                        }
                    }
                    self.stack.clear();
                }
                8 => {
                    for k in 0..n / 6 {
                        let d = [s(k * 6), s(k * 6 + 1), s(k * 6 + 2), s(k * 6 + 3), s(k * 6 + 4), s(k * 6 + 5)];
                        self.curve(path, d);
                    }
                    self.stack.clear();
                }
                // Curves and then a line; lines and then a curve.
                24 if n >= 8 => {
                    let curves = (n - 2) / 6;
                    for k in 0..curves {
                        let d = [s(k * 6), s(k * 6 + 1), s(k * 6 + 2), s(k * 6 + 3), s(k * 6 + 4), s(k * 6 + 5)];
                        self.curve(path, d);
                    }
                    let (dx, dy) = (s(curves * 6), s(curves * 6 + 1));
                    self.line(path, dx, dy);
                    self.stack.clear();
                }
                25 if n >= 8 => {
                    let lines = (n - 6) / 2;
                    for k in 0..lines {
                        let (dx, dy) = (s(k * 2), s(k * 2 + 1));
                        self.line(path, dx, dy);
                    }
                    let k = lines * 2;
                    let d = [s(k), s(k + 1), s(k + 2), s(k + 3), s(k + 4), s(k + 5)];
                    self.curve(path, d);
                    self.stack.clear();
                }
                // Curves that start and end going up (26) or across (27); an
                // odd number first is the one sideways step.
                26 | 27 => {
                    let mut k = n % 4;
                    let mut side = if k != 0 { s(0) } else { 0.0 };
                    k = if k != 0 { 1 } else { 0 };
                    while k + 4 <= n {
                        let d = if b == 26 {
                            [side, s(k), s(k + 1), s(k + 2), 0.0, s(k + 3)]
                        } else {
                            [s(k), side, s(k + 1), s(k + 2), s(k + 3), 0.0]
                        };
                        self.curve(path, d);
                        side = 0.0;
                        k += 4;
                    }
                    self.stack.clear();
                }
                // Curves that start across and end up, and the other way, by
                // turns; a fifth number at the end bends the last one's end.
                30 | 31 => {
                    let mut across = b == 31;
                    let mut k = 0;
                    while k + 4 <= n {
                        let last = if n - k == 5 { s(k + 4) } else { 0.0 };
                        let d = if across {
                            [s(k), 0.0, s(k + 1), s(k + 2), last, s(k + 3)]
                        } else {
                            [0.0, s(k), s(k + 1), s(k + 2), s(k + 3), last]
                        };
                        self.curve(path, d);
                        across = !across;
                        k += 4;
                    }
                    self.stack.clear();
                }
                10 | 29 => {
                    let list = (if b == 10 { self.local } else { Some(self.global) })?;
                    let bias = if list.count < 1240 {
                        107
                    } else if list.count < 33900 {
                        1131
                    } else {
                        32768
                    };
                    let which = self.stack.pop()? as i32 + bias;
                    if depth > 10 || which < 0 {
                        return None;
                    }
                    self.run(list.get(which as usize)?, depth + 1, path)?;
                }
                11 => return Some(()),
                14 => {
                    self.done = true;
                    return Some(());
                }
                28 => {
                    self.stack.push(super::i16_at(code, at)? as f32);
                    at += 2;
                }
                32..=246 => self.stack.push(b as f32 - 139.0),
                247..=250 => {
                    self.stack.push(((b - 247) * 256 + u8_at(code, at)? + 108) as f32);
                    at += 1;
                }
                251..=254 => {
                    self.stack.push(-(((b - 251) * 256 + u8_at(code, at)? + 108) as f32));
                    at += 1;
                }
                255 => {
                    self.stack.push(super::u32_at(code, at)? as u32 as i32 as f32 / 65536.0);
                    at += 4;
                }
                12 => {
                    let op = u8_at(code, at)?;
                    at += 1;
                    match op {
                        // The flexes: two curves that a rasteriser may draw as a line.
                        34 if n >= 7 => {
                            let y0 = self.y;
                            self.curve(path, [s(0), 0.0, s(1), s(2), s(3), 0.0]);
                            let back = y0 - self.y;
                            self.curve(path, [s(4), 0.0, s(5), back, s(6), 0.0]);
                            self.stack.clear();
                        }
                        35 if n >= 12 => {
                            self.curve(path, [s(0), s(1), s(2), s(3), s(4), s(5)]);
                            self.curve(path, [s(6), s(7), s(8), s(9), s(10), s(11)]);
                            self.stack.clear();
                        }
                        36 if n >= 9 => {
                            let y0 = self.y;
                            self.curve(path, [s(0), s(1), s(2), s(3), s(4), 0.0]);
                            let back = y0 - (self.y + s(7));
                            self.curve(path, [s(5), 0.0, s(6), s(7), s(8), back]);
                            self.stack.clear();
                        }
                        37 if n >= 11 => {
                            let (x0, y0) = (self.x, self.y);
                            self.curve(path, [s(0), s(1), s(2), s(3), s(4), s(5)]);
                            let (dx, dy) = (s(0) + s(2) + s(4) + s(6) + s(8), s(1) + s(3) + s(5) + s(7) + s(9));
                            // The last step goes the way the whole went most, and
                            // comes back to the start's line the other way.
                            let end = if dx.abs() > dy.abs() {
                                (self.x + s(6) + s(8) + s(10), y0)
                            } else {
                                (x0, self.y + s(7) + s(9) + s(10))
                            };
                            let (cx, cy) = (self.x + s(6) + s(8), self.y + s(7) + s(9));
                            self.curve(path, [s(6), s(7), s(8), s(9), end.0 - cx, end.1 - cy]);
                            self.stack.clear();
                        }
                        // The sums a charstring may do (rare).
                        9 if n >= 1 => self.stack[n - 1] = s(n - 1).abs(),
                        14 if n >= 1 => self.stack[n - 1] = -s(n - 1),
                        10 | 11 | 12 | 24 if n >= 2 => {
                            let (a, b2) = (s(n - 2), s(n - 1));
                            self.stack.truncate(n - 2);
                            self.stack.push(match op {
                                10 => a + b2,
                                11 => a - b2,
                                12 if b2 != 0.0 => a / b2,
                                12 => 0.0,
                                _ => a * b2,
                            });
                        }
                        18 if n >= 1 => {
                            self.stack.pop();
                        }
                        27 if n >= 1 => self.stack.push(s(n - 1)),
                        28 if n >= 2 => self.stack.swap(n - 1, n - 2),
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
        Some(())
    }
}

/// Adds glyph `g`'s outline to `path`. Nothing when the table or the glyph cannot be read.
pub fn outline(t: &[u8], g: usize, path: &mut Vec<Seg>) -> Option<()> {
    // The header, the fonts' names, their top dictionaries, the strings, the
    // subroutines every glyph may call.
    let (_, at) = Index::read(t, u8_at(t, 2)?)?;
    let (tops, at) = Index::read(t, at)?;
    let (_, at) = Index::read(t, at)?;
    let (global, _) = Index::read(t, at)?;
    let top = tops.get(0)?;
    if entry(top, 1206).and_then(|v| v.first().copied()).unwrap_or(2.0) != 2.0 {
        return None;
    }
    let (strings, _) = Index::read(t, *entry(top, 17)?.first()? as usize)?;
    let code = strings.get(g)?;
    // The glyph's own subroutines: the font's, or (in a font keyed by CID)
    // those of the font dictionary the glyph is in.
    let local = if let Some(fonts) = entry(top, 1236) {
        let (fonts, _) = Index::read(t, *fonts.first()? as usize)?;
        let select = *entry(top, 1237)?.first()? as usize;
        let which = match u8_at(t, select)? {
            0 => u8_at(t, select + 1 + g)?,
            3 => {
                let n = u16_at(t, select + 1)?;
                let mut found = None;
                for i in 0..n {
                    let r = select + 3 + i * 3;
                    if u16_at(t, r)? <= g && g < u16_at(t, r + 3)? {
                        found = u8_at(t, r + 2);
                        break;
                    }
                }
                found?
            }
            _ => return None,
        };
        entry(fonts.get(which)?, 18).and_then(|p| local_subrs(t, *p.first()? as usize, *p.get(1)? as usize))
    } else {
        entry(top, 18).and_then(|p| local_subrs(t, *p.first()? as usize, *p.get(1)? as usize))
    };
    let mut m =
        Machine { global, local, stack: Vec::new(), stems: 0, x: 0.0, y: 0.0, open: false, steps: 0, done: false };
    m.run(code, 0, path)
}
