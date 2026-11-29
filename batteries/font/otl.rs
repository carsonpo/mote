//! What a font says of glyphs side by side: kerning (`GPOS` pair
//! adjustments, or the older `kern` table) and ligatures (`GSUB`).

use super::{from, i16_at, u16_at, u32_at, Font, Placed};
use alloc::vec::Vec;

/// The lookups of a feature (`kern`, `liga`) in `GPOS` or `GSUB`, in the
/// order they are applied. `script`: 1 Latin, 2 Greek, 3 Cyrillic, 0 unknown;
/// the font's lookups for that script are taken, else its default's, else
/// Latin's, else its first script's.
pub fn lookups(f: &Font, table: &[u8; 4], feature: &[u8; 4], script: usize) -> Vec<usize> {
    let mut found = Vec::new();
    (|| {
        let t = f.table(table)?;
        let scripts = from(t, u16_at(t, 4)?)?;
        let features = from(t, u16_at(t, 6)?)?;
        let n = u16_at(scripts, 0)?;
        let wanted: [&[u8]; 3] = [[b"DFLT", b"latn", b"grek", b"cyrl"][script.min(3)], b"DFLT", b"latn"];
        let mut at = None;
        for tag in wanted {
            for i in 0..n {
                if scripts.get(2 + i * 6..6 + i * 6)? == tag {
                    at = at.or(u16_at(scripts, 6 + i * 6));
                }
            }
        }
        let one = from(scripts, at.or(if n > 0 { u16_at(scripts, 6) } else { None })?)?;
        // The script's default language, or its first when it has no default.
        let language = match u16_at(one, 0)? {
            0 if u16_at(one, 2)? > 0 => u16_at(one, 8)?,
            0 => return None,
            at => at,
        };
        let language = from(one, language)?;
        for i in 0..u16_at(language, 4)? {
            let which = u16_at(language, 6 + i * 2)?;
            let r = 2 + which * 6;
            if features.get(r..r + 4)? != feature {
                continue;
            }
            let one = from(features, u16_at(features, r + 4)?)?;
            for k in 0..u16_at(one, 2)? {
                found.push(u16_at(one, 4 + k * 2)?);
            }
        }
        Some(())
    })();
    found.sort_unstable();
    found.dedup();
    found
}

/// The subtables of lookup `which`, each with its type; one that is only a
/// way to reach further (`through`: 9 in `GPOS`, 7 in `GSUB`) is followed.
fn subtables<'a>(t: &'a [u8], which: usize, through: usize) -> Vec<(usize, &'a [u8])> {
    let mut found = Vec::new();
    (|| {
        let list = from(t, u16_at(t, 8)?)?;
        if which >= u16_at(list, 0)? {
            return None;
        }
        let lookup = from(list, u16_at(list, 2 + which * 2)?)?;
        let kind = u16_at(lookup, 0)?;
        for i in 0..u16_at(lookup, 4)? {
            let sub = from(lookup, u16_at(lookup, 6 + i * 2)?)?;
            if kind == through {
                if u16_at(sub, 0)? == 1 {
                    found.push((u16_at(sub, 2)?, from(sub, u32_at(sub, 4)?)?));
                }
            } else {
                found.push((kind, sub));
            }
        }
        Some(())
    })();
    found
}

/// Where a glyph is in a coverage table (the order the rest of a subtable
/// goes by), or nothing when it is not covered.
fn covered(c: &[u8], g: usize) -> Option<usize> {
    let n = u16_at(c, 2)?;
    let (mut lo, mut hi) = (0, n);
    match u16_at(c, 0)? {
        1 => {
            while lo < hi {
                let mid = (lo + hi) / 2;
                let v = u16_at(c, 4 + mid * 2)?;
                if v == g {
                    return Some(mid);
                }
                if v < g {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            None
        }
        2 => {
            while lo < hi {
                let mid = (lo + hi) / 2;
                let r = 4 + mid * 6;
                if u16_at(c, r + 2)? < g {
                    lo = mid + 1;
                } else if u16_at(c, r)? > g {
                    hi = mid;
                } else {
                    return Some(u16_at(c, r + 4)? + g - u16_at(c, r)?);
                }
            }
            None
        }
        _ => None,
    }
}

/// A glyph's class (0 when the table does not say).
fn class(c: &[u8], g: usize) -> usize {
    (|| match u16_at(c, 0)? {
        1 => {
            let first = u16_at(c, 2)?;
            if g < first || g - first >= u16_at(c, 4)? {
                return None;
            }
            u16_at(c, 6 + (g - first) * 2)
        }
        2 => {
            let (mut lo, mut hi) = (0, u16_at(c, 2)?);
            while lo < hi {
                let mid = (lo + hi) / 2;
                let r = 4 + mid * 6;
                if u16_at(c, r + 2)? < g {
                    lo = mid + 1;
                } else if u16_at(c, r)? > g {
                    hi = mid;
                } else {
                    return u16_at(c, r + 4);
                }
            }
            None
        }
        _ => None,
    })()
    .unwrap_or(0)
}

/// A value record's (x placement, y placement, x advance): `format` says
/// which of its numbers are there, each two bytes.
fn value(d: &[u8], mut at: usize, format: usize) -> Option<(i32, i32, i32)> {
    let mut v = [0; 3];
    for (bit, slot) in v.iter_mut().enumerate() {
        if format & (1 << bit) != 0 {
            *slot = i16_at(d, at)?;
            at += 2;
        }
    }
    Some((v[0], v[1], v[2]))
}

/// What one pair-adjustment subtable does to glyphs `a` then `b`: the first
/// one's and the second one's (x placement, y placement, x advance).
type Pair = ((i32, i32, i32), (i32, i32, i32));
fn pair(sub: &[u8], a: usize, b: usize) -> Option<Pair> {
    let at = covered(from(sub, u16_at(sub, 2)?)?, a)?;
    let (f1, f2) = (u16_at(sub, 4)?, u16_at(sub, 6)?);
    let (s1, s2) = (f1.count_ones() as usize * 2, f2.count_ones() as usize * 2);
    match u16_at(sub, 0)? {
        // By glyph: the second glyphs that follow this first one, in order.
        1 => {
            if at >= u16_at(sub, 8)? {
                return None;
            }
            let set = from(sub, u16_at(sub, 10 + at * 2)?)?;
            let size = 2 + s1 + s2;
            let (mut lo, mut hi) = (0, u16_at(set, 0)?);
            while lo < hi {
                let mid = (lo + hi) / 2;
                let r = 2 + mid * size;
                let second = u16_at(set, r)?;
                if second == b {
                    return Some((value(set, r + 2, f1)?, value(set, r + 2 + s1, f2)?));
                }
                if second < b {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            None
        }
        // By class: a table of every first class against every second.
        2 => {
            let c1 = class(from(sub, u16_at(sub, 8)?)?, a);
            let c2 = class(from(sub, u16_at(sub, 10)?)?, b);
            let (n1, n2) = (u16_at(sub, 12)?, u16_at(sub, 14)?);
            if c1 >= n1 || c2 >= n2 {
                return None;
            }
            let r = 16 + (c1 * n2 + c2) * (s1 + s2);
            Some((value(sub, r, f1)?, value(sub, r + s1, f2)?))
        }
        _ => None,
    }
}

/// How much the old `kern` table puts between two glyphs.
fn old_kern(t: &[u8], a: usize, b: usize) -> i32 {
    let find = |pairs: &[u8], n: usize| -> Option<i32> {
        let key = a << 16 | b;
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let k = u32_at(pairs, mid * 6)?;
            if k == key {
                return i16_at(pairs, mid * 6 + 4);
            }
            if k < key {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        None
    };
    let mut total = 0;
    (|| {
        if u16_at(t, 0)? == 0 {
            // Microsoft's: version, how many subtables; each with its
            // version, length, and what it covers (format 0, across).
            let mut at = 4;
            for _ in 0..u16_at(t, 2)? {
                let (len, coverage) = (u16_at(t, at + 2)?, u16_at(t, at + 4)?);
                let n = u16_at(t, at + 6)?;
                if coverage >> 8 == 0 && coverage & 7 == 1 {
                    total += find(from(t, at + 14)?, n).unwrap_or(0);
                }
                // (A long table's length does not fit its two bytes: go by its pairs.)
                at += len.max(14 + n * 6);
            }
        } else {
            // Apple's: version 1.0, how many (four bytes); each with a
            // length of four bytes, flags and format.
            let mut at = 8;
            for _ in 0..u32_at(t, 4)? {
                let (len, coverage) = (u32_at(t, at)?, u16_at(t, at + 4)?);
                if coverage & 0xe0ff == 0 {
                    total += find(from(t, at + 16)?, u16_at(t, at + 8)?).unwrap_or(0);
                }
                at += len.max(8);
            }
        }
        Some(())
    })();
    total
}

/// The font's way of kerning, found once for a run.
pub struct Kerner<'a> {
    gpos: Vec<Vec<&'a [u8]>>,
    kern: Option<&'a [u8]>,
}

impl<'a> Kerner<'a> {
    pub fn new(f: &Font<'a>, script: usize) -> Kerner<'a> {
        let mut gpos = Vec::new();
        if let Some(t) = f.table(b"GPOS") {
            for which in lookups(f, b"GPOS", b"kern", script) {
                gpos.push(subtables(t, which, 9).into_iter().filter(|s| s.0 == 2).map(|s| s.1).collect());
            }
        }
        // (A font with both means the `kern` table for programs that cannot read the other.)
        let kern = if gpos.is_empty() { f.table(b"kern") } else { None };
        Kerner { gpos, kern }
    }

    /// What is done to `a` and to `b` when they stand side by side.
    pub fn between(&self, a: usize, b: usize) -> Pair {
        let mut all: Pair = ((0, 0, 0), (0, 0, 0));
        // Every lookup has its say; in one lookup, the first subtable that knows the pair.
        for lookup in &self.gpos {
            if let Some((v1, v2)) = lookup.iter().find_map(|sub| pair(sub, a, b)) {
                all.0 = (all.0 .0 + v1.0, all.0 .1 + v1.1, all.0 .2 + v1.2);
                all.1 = (all.1 .0 + v2.0, all.1 .1 + v2.1, all.1 .2 + v2.2);
            }
        }
        if let Some(t) = self.kern {
            all.0 .2 += old_kern(t, a, b);
        }
        all
    }
}

/// Moves the glyphs of a run as the font's kerning says.
pub fn kern(f: &Font, run: &mut [Placed], script: usize) {
    let k = Kerner::new(f, script);
    for i in 1..run.len() {
        let (v1, v2) = k.between(run[i - 1].id, run[i].id);
        run[i - 1].dx += v1.0;
        run[i - 1].dy += v1.1;
        run[i - 1].advance += v1.2;
        run[i].dx += v2.0;
        run[i].dy += v2.1;
        run[i].advance += v2.2;
    }
}

/// How much nearer every two of some glyphs sit than their advances say:
/// (first, second, what is added to the two advances, the one glyph the two
/// become or 0), where it is not nothing. That is their kerning, and what a
/// ligature of the two saves.
pub fn pairs(f: &Font, ids: &[usize]) -> Vec<(usize, usize, i32, usize)> {
    let k = Kerner::new(f, 1);
    let joins = ligatures(f, 1);
    let mut found = Vec::new();
    if k.gpos.is_empty() && k.kern.is_none() && joins.is_empty() {
        return found;
    }
    // Whether a glyph may start a ligature or be replaced (so that the rest need not be asked).
    let starts =
        |g: usize| joins.iter().flatten().any(|(_, sub)| (|| covered(from(sub, u16_at(sub, 2)?)?, g))().is_some());
    for (i, a) in ids.iter().enumerate() {
        let joining = *a != 0 && starts(*a);
        for (j, b) in ids.iter().enumerate() {
            if *a == 0 || *b == 0 {
                continue;
            }
            let (mut first, mut second) = (*a, Some(*b));
            if joining || starts(*b) {
                let glyph = |id: usize| Placed { id, at: 0, chars: 1, advance: 0, dx: 0, dy: 0 };
                let mut run = alloc::vec![glyph(*a), glyph(*b)];
                ligate_with(&joins, &mut run);
                first = run[0].id;
                second = run.get(1).map(|g| g.id);
            }
            let by = match second {
                Some(second) => {
                    let (v1, v2) = k.between(first, second);
                    f.advance(first) + f.advance(second) + v1.2 + v2.2
                }
                None => f.advance(first),
            } - f.advance(*a)
                - f.advance(*b);
            let joined = if second.is_none() { first } else { 0 };
            if by != 0 || joined != 0 {
                found.push((i, j, by, joined));
            }
        }
    }
    found
}

/// The ligature subtables (type 4) and single substitutions (type 1) of the
/// `liga` feature, lookup by lookup.
pub fn ligatures<'a>(f: &Font<'a>, script: usize) -> Vec<Vec<(usize, &'a [u8])>> {
    let Some(t) = f.table(b"GSUB") else { return Vec::new() };
    lookups(f, b"GSUB", b"liga", script).into_iter().map(|which| subtables(t, which, 7)).collect()
}

/// Calls `each` with every ligature of a subtable: the glyph it starts
/// with, the glyphs that follow (two bytes each), and the glyph it makes.
pub fn each_ligature(sub: &[u8], mut each: impl FnMut(usize, &[u8], usize)) -> Option<()> {
    let coverage = from(sub, u16_at(sub, 2)?)?;
    // The first glyphs, in the coverage's order.
    let mut firsts = Vec::new();
    match u16_at(coverage, 0)? {
        1 => {
            for i in 0..u16_at(coverage, 2)? {
                firsts.push(u16_at(coverage, 4 + i * 2)?);
            }
        }
        _ => {
            for i in 0..u16_at(coverage, 2)? {
                for g in u16_at(coverage, 4 + i * 6)?..=u16_at(coverage, 6 + i * 6)? {
                    firsts.push(g);
                }
            }
        }
    }
    for (i, first) in firsts.iter().enumerate().take(u16_at(sub, 4)?) {
        let set = from(sub, u16_at(sub, 6 + i * 2)?)?;
        for k in 0..u16_at(set, 0)? {
            let one = from(set, u16_at(set, 2 + k * 2)?)?;
            let n = u16_at(one, 2)?;
            each(*first, one.get(4..4 + n.checked_sub(1)? * 2)?, u16_at(one, 0)?);
        }
    }
    Some(())
}

/// Puts the font's standard ligatures into a run.
pub fn ligate(f: &Font, run: &mut Vec<Placed>, script: usize) {
    ligate_with(&ligatures(f, script), run);
}

/// The same, with the lookups already found.
pub fn ligate_with(lookups: &[Vec<(usize, &[u8])>], run: &mut Vec<Placed>) {
    for lookup in lookups {
        let mut i = 0;
        while i < run.len() {
            for (kind, sub) in lookup {
                let done = (|| {
                    let at = covered(from(sub, u16_at(sub, 2)?)?, run[i].id)?;
                    if *kind == 1 {
                        // One glyph for another: by a step, or from a list.
                        run[i].id = match u16_at(sub, 0)? {
                            1 => (run[i].id + u16_at(sub, 4)?) & 0xffff,
                            _ => u16_at(sub, 6 + at * 2)?,
                        };
                        return Some(());
                    }
                    if *kind != 4 || at >= u16_at(sub, 4)? {
                        return None;
                    }
                    let set = from(sub, u16_at(sub, 6 + at * 2)?)?;
                    for k in 0..u16_at(set, 0)? {
                        let one = from(set, u16_at(set, 2 + k * 2)?)?;
                        let n = u16_at(one, 2)?;
                        if n == 0 || i + n > run.len() {
                            continue;
                        }
                        if (1..n).all(|c| u16_at(one, 2 + c * 2) == Some(run[i + c].id)) {
                            run[i].id = u16_at(one, 0)?;
                            run[i].chars = run[i..i + n].iter().map(|g| g.chars).sum();
                            run.drain(i + 1..i + n);
                            return Some(());
                        }
                    }
                    None
                })();
                if done.is_some() {
                    break;
                }
            }
            i += 1;
        }
    }
}
