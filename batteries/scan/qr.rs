//! QR codes (ISO/IEC 18004), read from a picture of dark and light:
//!
//!   find the three finder patterns → the alignment pattern → sample the
//!   grid of modules through a perspective transform → format and version
//!   information → unmask → de-interleave → Reed–Solomon → segments → text
//!
//! Detection follows ZXing's detector; the tables are as in Project Nayuki's
//! generator.

use super::{fl, sqrt, Img};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy)]
struct Pt {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy)]
struct Finder {
    x: f64,
    y: f64,
    size: f64,
    count: f64,
}

/// Why a grid did not decode; `Dim` is the size its version information
/// says it has, when that is not the size it was sampled at.
pub enum Fail {
    Bad,
    Dim(usize),
}

fn abs(v: f64) -> f64 {
    if v < 0.0 {
        -v
    } else {
        v
    }
}

fn dist2(a: Pt, b: Pt) -> f64 {
    (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)
}

/// Whether five run lengths look like 1:1:3:1:1, within `tol` of a module.
fn finder_ratio(s: &[usize; 5], tol: f64) -> bool {
    let total: usize = s.iter().sum();
    if total < 7 {
        return false;
    }
    let m = total as f64 / 7.0;
    let v = m * tol;
    abs(m - s[0] as f64) < v
        && abs(m - s[1] as f64) < v
        && abs(3.0 * m - s[2] as f64) < 3.0 * v
        && abs(m - s[3] as f64) < v
        && abs(m - s[4] as f64) < v
}

/// Re-measures a candidate along the line through (x0, y0) in direction
/// (dx, dy): the offset of the pattern's centre along that line, if it is
/// one. `total`, when not zero, is the length the first measurement found.
fn cross(img: &Img, x0: isize, y0: isize, dx: isize, dy: isize, max: usize, total: usize, tol: f64) -> Option<f64> {
    let at = |k: isize| img.at(x0 + dx * k, y0 + dy * k);
    let mut s = [0usize; 5];
    let mut k = 0;
    while at(k) == 1 {
        s[2] += 1;
        k -= 1;
    }
    if at(k) < 0 {
        return None;
    }
    while at(k) == 0 && s[1] <= max {
        s[1] += 1;
        k -= 1;
    }
    if at(k) < 0 || s[1] > max {
        return None;
    }
    while at(k) == 1 && s[0] <= max {
        s[0] += 1;
        k -= 1;
    }
    if s[0] > max {
        return None;
    }
    k = 1;
    while at(k) == 1 {
        s[2] += 1;
        k += 1;
    }
    if at(k) < 0 {
        return None;
    }
    while at(k) == 0 && s[3] <= max {
        s[3] += 1;
        k += 1;
    }
    if at(k) < 0 || s[3] > max {
        return None;
    }
    while at(k) == 1 && s[4] <= max {
        s[4] += 1;
        k += 1;
    }
    if s[4] > max {
        return None;
    }
    let t: usize = s.iter().sum();
    if total != 0 && 5 * t.abs_diff(total) >= 2 * total {
        return None;
    }
    finder_ratio(&s, tol).then(|| k as f64 - s[4] as f64 - s[3] as f64 - s[2] as f64 / 2.0)
}

/// Candidate finder pattern centres, each with its module size and how
/// many rows saw it.
fn find_finders(img: &Img) -> Vec<Finder> {
    let (w, h) = (img.w, img.h);
    let mut found: Vec<Finder> = Vec::new();
    let mut confirm = |s: &[usize; 5], end_x: usize, y: usize| -> bool {
        let total: usize = s.iter().sum();
        let mut cx = end_x as f64 - s[4] as f64 - s[3] as f64 - s[2] as f64 / 2.0;
        let Some(oy) = cross(img, fl(cx) as isize, y as isize, 0, 1, s[2], total, 0.5) else { return false };
        let cy = y as f64 + oy;
        let Some(ox) = cross(img, fl(cx) as isize, fl(cy) as isize, 1, 0, s[2], total, 0.5) else { return false };
        cx = fl(cx) + ox;
        if cross(img, fl(cx) as isize, fl(cy) as isize, 1, 1, usize::MAX / 4, 0, 0.75).is_none() {
            return false;
        }
        let size = total as f64 / 7.0;
        for c in found.iter_mut() {
            if abs(cy - c.y) <= size
                && abs(cx - c.x) <= size
                && (abs(size - c.size) <= 1.0 || abs(size - c.size) <= c.size)
            {
                let n = c.count + 1.0;
                c.x = (c.count * c.x + cx) / n;
                c.y = (c.count * c.y + cy) / n;
                c.size = (c.count * c.size + size) / n;
                c.count = n;
                return true;
            }
        }
        found.push(Finder { x: cx, y: cy, size, count: 1.0 });
        true
    };
    let skip = if h < 400 { 1 } else { 2 };
    let mut y = skip - 1;
    while y < h {
        let mut s = [0usize; 5];
        let mut state = 0;
        for x in 0..w {
            if img.bits[y * w + x] != 0 {
                if state & 1 == 1 {
                    state += 1;
                }
                s[state] += 1;
            } else if state & 1 == 1 {
                s[state] += 1;
            } else if state == 4 {
                if finder_ratio(&s, 0.5) && confirm(&s, x, y) {
                    s = [0; 5];
                    state = 0;
                    continue;
                }
                s = [s[2], s[3], s[4], 1, 0];
                state = 3;
            } else {
                state += 1;
                s[state] += 1;
            }
        }
        if state == 4 && finder_ratio(&s, 0.5) {
            confirm(&s, w, y);
        }
        y += skip;
    }
    found
}

/// Plausible (top-left, top-right, bottom-left) triples, best first.
fn triples(found: &[Finder]) -> Vec<(Pt, Pt, Pt)> {
    let mut c: Vec<Finder> = found.iter().filter(|p| p.count >= 2.0).cloned().collect();
    if c.len() < 3 {
        c = found.to_vec();
    }
    c.sort_by(|a, b| b.count.partial_cmp(&a.count).unwrap_or(core::cmp::Ordering::Equal));
    c.truncate(12);
    let mut out: Vec<(f64, Pt, Pt, Pt)> = Vec::new();
    for i in 0..c.len() {
        for j in i + 1..c.len() {
            for k in j + 1..c.len() {
                let p = [c[i], c[j], c[k]];
                let pt = |f: Finder| Pt { x: f.x, y: f.y };
                let big = p.iter().map(|q| q.size).fold(0.0, f64::max);
                let small = p.iter().map(|q| q.size).fold(f64::MAX, f64::min);
                let size_ratio = big / small;
                if size_ratio > 2.5 {
                    continue;
                }
                // The corner is opposite the longest side.
                let d = [dist2(pt(p[1]), pt(p[2])), dist2(pt(p[0]), pt(p[2])), dist2(pt(p[0]), pt(p[1]))];
                let v = (0..3).fold(0, |m, n| if d[n] > d[m] { n } else { m });
                let tl = pt(p[v]);
                let (mut a, mut b) = (pt(p[(v + 1) % 3]), pt(p[(v + 2) % 3]));
                if v == 1 {
                    (a, b) = (pt(p[0]), pt(p[2]));
                }
                let (l1, l2) = (sqrt(dist2(tl, a)), sqrt(dist2(tl, b)));
                let ms = (p[0].size + p[1].size + p[2].size) / 3.0;
                if l1.min(l2) < 8.0 * ms {
                    continue;
                }
                let cos = ((a.x - tl.x) * (b.x - tl.x) + (a.y - tl.y) * (b.y - tl.y)) / (l1 * l2);
                let leg_ratio = l1.max(l2) / l1.min(l2);
                if abs(cos) > 0.5 || leg_ratio > 2.0 {
                    continue;
                }
                // Bottom-left is clockwise from top-right around the corner (y points down).
                if (b.x - tl.x) * (a.y - tl.y) - (b.y - tl.y) * (a.x - tl.x) < 0.0 {
                    (a, b) = (b, a);
                }
                out.push((abs(cos) + (leg_ratio - 1.0) + (size_ratio - 1.0), tl, b, a));
            }
        }
    }
    out.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(core::cmp::Ordering::Equal));
    out.truncate(10);
    out.into_iter().map(|t| (t.1, t.2, t.3)).collect()
}

/// Length in pixels of the black–white–black run from (fx, fy) toward
/// (tx, ty): from a finder's centre that is 3.5 modules.
fn bwb_run(img: &Img, mut fx: isize, mut fy: isize, mut tx: isize, mut ty: isize) -> Option<f64> {
    let steep = (ty - fy).abs() > (tx - fx).abs();
    if steep {
        (fx, fy, tx, ty) = (fy, fx, ty, tx);
    }
    let (dx, dy) = ((tx - fx).abs(), (ty - fy).abs());
    let mut err = -dx / 2;
    let (xs, ys) = (if fx < tx { 1 } else { -1 }, if fy < ty { 1 } else { -1 });
    let hyp = |a: isize, b: isize| sqrt((a * a + b * b) as f64);
    let mut state = 0;
    let (mut x, mut y) = (fx, fy);
    while x != tx + xs {
        let (rx, ry) = if steep { (y, x) } else { (x, y) };
        if (state == 1) == (img.at(rx, ry) == 1) {
            if state == 2 {
                return Some(hyp(x - fx, y - fy));
            }
            state += 1;
        }
        err += dy;
        if err > 0 {
            if y == ty {
                break;
            }
            y += ys;
            err -= dx;
        }
        x += xs;
    }
    (state == 2).then(|| hyp(tx + xs - fx, ty - fy))
}

fn bwb_both_ways(img: &Img, fx: isize, fy: isize, tx: isize, ty: isize) -> Option<f64> {
    let (w, h) = (img.w as f64, img.h as f64);
    let (fxf, fyf) = (fx as f64, fy as f64);
    let r = bwb_run(img, fx, fy, tx, ty);
    let mut scale = 1.0;
    let mut ox = fxf - (tx - fx) as f64;
    if ox < 0.0 {
        scale = fxf / (fxf - ox);
        ox = 0.0;
    } else if ox >= w {
        scale = (w - 1.0 - fxf) / (ox - fxf);
        ox = w - 1.0;
    }
    let mut oy = fl(fyf - (ty - fy) as f64 * scale);
    scale = 1.0;
    if oy < 0.0 {
        scale = fyf / (fyf - oy);
        oy = 0.0;
    } else if oy >= h {
        scale = (h - 1.0 - fyf) / (oy - fyf);
        oy = h - 1.0;
    }
    ox = fl(fxf + (ox - fxf) * scale);
    Some(r? + bwb_run(img, fx, fy, ox as isize, oy as isize)? - 1.0)
}

/// Module size measured along the line between two finder patterns.
fn module_size_along(img: &Img, a: Pt, b: Pt) -> Option<f64> {
    let (ax, ay, bx, by) = (fl(a.x) as isize, fl(a.y) as isize, fl(b.x) as isize, fl(b.y) as isize);
    match (bwb_both_ways(img, ax, ay, bx, by), bwb_both_ways(img, bx, by, ax, ay)) {
        (None, Some(s)) | (Some(s), None) => Some(s / 7.0),
        (Some(s1), Some(s2)) => Some((s1 + s2) / 14.0),
        (None, None) => None,
    }
}

/// Candidate grid sizes (21, 25, … 177) from the finder spacing.
fn dimensions(tl: Pt, tr: Pt, bl: Pt, ms: f64) -> Vec<usize> {
    let round = |v: f64| fl(v + 0.5) as isize;
    let dim = ((round(sqrt(dist2(tl, tr)) / ms) + round(sqrt(dist2(tl, bl)) / ms)) >> 1) + 7;
    let dims: Vec<isize> = match dim & 3 {
        1 => vec![dim],
        0 => vec![dim + 1, dim - 3],
        2 => vec![dim - 1, dim + 3],
        _ => vec![dim + 2, dim - 2],
    };
    dims.into_iter().filter(|d| (21..=177).contains(d)).map(|d| d as usize).collect()
}

/// Along the line through (x, y) in direction (dx, dy): a dark run with a
/// light run and then dark on either side, the three in 1:1:1, as through
/// the middle of an alignment pattern. Gives the centre's offset along the
/// line and the run size.
fn ring(img: &Img, x: isize, y: isize, dx: isize, dy: isize, m_min: f64, m_max: f64) -> Option<(f64, f64)> {
    let at = |k: isize| img.at(x + dx * k, y + dy * k);
    if at(0) != 1 {
        return None;
    }
    let (mut lo, mut hi) = (0isize, 0isize);
    while at(lo - 1) == 1 && ((hi - lo) as f64) < 2.0 * m_max {
        lo -= 1;
    }
    while at(hi + 1) == 1 && ((hi - lo) as f64) < 2.0 * m_max {
        hi += 1;
    }
    let c = (hi - lo + 1) as f64;
    let (mut a, mut k) = (0.0, lo - 1);
    while at(k) == 0 && a <= 2.0 * m_max {
        a += 1.0;
        k -= 1;
    }
    if at(k) != 1 {
        return None;
    }
    let mut b = 0.0;
    k = hi + 1;
    while at(k) == 0 && b <= 2.0 * m_max {
        b += 1.0;
        k += 1;
    }
    if at(k) != 1 {
        return None;
    }
    let m = (a + b + c) / 3.0;
    if m < m_min || m > m_max || abs(a - m) >= m / 2.0 || abs(b - m) >= m / 2.0 || abs(c - m) >= m / 2.0 {
        return None;
    }
    Some(((lo + hi) as f64 / 2.0, m))
}

/// Candidates for the bottom-right alignment pattern, nearest first to
/// where the finder patterns put it. Data can mimic one, so decoding picks.
fn find_alignment(img: &Img, tl: Pt, tr: Pt, bl: Pt, dim: usize) -> Vec<Pt> {
    let n = dim as f64 - 7.0;
    let (ex, ey) =
        (Pt { x: (tr.x - tl.x) / n, y: (tr.y - tl.y) / n }, Pt { x: (bl.x - tl.x) / n, y: (bl.y - tl.y) / n });
    let far = dim as f64 - 10.0;
    let (px, py) = (tl.x + far * (ex.x + ey.x), tl.y + far * (ex.y + ey.y));
    let ms = sqrt((ex.x * ex.x + ex.y * ex.y + ey.x * ey.x + ey.y * ey.y) / 2.0);
    let (m_min, m_max) = ((ms * 0.3).max(0.6), ms * 2.0);
    let r = 16.0 * ms;
    let (w, h) = (img.w as isize, img.h as isize);
    let (x0, x1) = ((fl(px - r) as isize).max(0), (fl(px + r) as isize + 1).min(w));
    let (y0, y1) = ((fl(py - r) as isize).max(0), (fl(py + r) as isize + 1).min(h));
    let mut hits: Vec<(f64, Pt)> = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            // Once per dark run.
            if img.at(x, y) != 1 || (x > x0 && img.at(x - 1, y) == 1) {
                continue;
            }
            let Some(hz) = ring(img, x, y, 1, 0, m_min, m_max) else { continue };
            let cx = fl(x as f64 + hz.0) as isize;
            let Some(vt) = ring(img, cx, y, 0, 1, m_min, m_max) else { continue };
            if abs(vt.1 - hz.1) > hz.1 / 2.0 {
                continue;
            }
            let cy = fl(y as f64 + vt.0) as isize;
            let Some(h2) = ring(img, cx, cy, 1, 0, m_min, m_max) else { continue };
            // One diagonal too (at a few pixels a module the other can clip a corner).
            let mid = fl(cx as f64 + h2.0) as isize;
            if ring(img, mid, cy, 1, 1, m_min * 0.7, m_max).is_none()
                && ring(img, mid, cy, 1, -1, m_min * 0.7, m_max).is_none()
            {
                continue;
            }
            let (ax, ay) = (cx as f64 + h2.0 + 0.5, cy as f64 + 0.5);
            if !hits.iter().any(|p| abs(p.1.x - ax) < ms && abs(p.1.y - ay) < ms) {
                hits.push(((ax - px) * (ax - px) + (ay - py) * (ay - py), Pt { x: ax, y: ay }));
            }
        }
    }
    hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
    hits.truncate(6);
    hits.into_iter().map(|h| h.1).collect()
}

/// The projective map taking four points to four others, as the eight
/// numbers of [a b c; d e f; g h 1].
fn homography(src: [(f64, f64); 4], dst: [Pt; 4]) -> Option<[f64; 8]> {
    let mut m = [[0f64; 9]; 8];
    for i in 0..4 {
        let ((x, y), (u, v)) = (src[i], (dst[i].x, dst[i].y));
        m[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -x * u, -y * u, u];
        m[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -x * v, -y * v, v];
    }
    for c in 0..8 {
        let mut p = c;
        for r in c + 1..8 {
            if abs(m[r][c]) > abs(m[p][c]) {
                p = r;
            }
        }
        if abs(m[p][c]) < 1e-12 {
            return None;
        }
        m.swap(c, p);
        for r in 0..8 {
            if r != c {
                let f = m[r][c] / m[c][c];
                for k in c..9 {
                    m[r][k] -= f * m[c][k];
                }
            }
        }
    }
    let mut out = [0f64; 8];
    for i in 0..8 {
        out[i] = m[i][8] / m[i][i];
    }
    Some(out)
}

/// A `dim` × `dim` grid of modules (1 is dark), each read at its centre.
fn sample(img: &Img, map: &[f64; 8], dim: usize) -> Option<Vec<u8>> {
    let mut grid = vec![0u8; dim * dim];
    let mut outside = 0;
    for y in 0..dim {
        for x in 0..dim {
            let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
            let z = map[6] * fx + map[7] * fy + 1.0;
            let (px, py) = ((map[0] * fx + map[1] * fy + map[2]) / z, (map[3] * fx + map[4] * fy + map[5]) / z);
            match img.at(fl(px) as isize, fl(py) as isize) {
                -1 => outside += 1,
                v => grid[y * dim + x] = v as u8,
            }
        }
    }
    (outside <= dim).then_some(grid)
}

fn sample_and_decode(img: &Img, tl: Pt, tr: Pt, bl: Pt, dim: usize, retry: bool) -> Option<String> {
    let far = dim as f64 - 3.5;
    let mut maps: Vec<Option<[f64; 8]>> = Vec::new();
    if dim > 21 {
        for a in find_alignment(img, tl, tr, bl, dim) {
            maps.push(homography([(3.5, 3.5), (far, 3.5), (far - 3.0, far - 3.0), (3.5, far)], [tl, tr, a, bl]));
        }
    }
    // Without an alignment pattern, take it for a parallelogram.
    let corner = Pt { x: tr.x + bl.x - tl.x, y: tr.y + bl.y - tl.y };
    maps.push(homography([(3.5, 3.5), (far, 3.5), (far, far), (3.5, far)], [tl, tr, corner, bl]));
    let mut other = 0;
    for map in maps.iter().flatten() {
        let Some(grid) = sample(img, map, dim) else { continue };
        match decode_grid(&grid, dim) {
            Ok(text) => return Some(text),
            Err(Fail::Dim(d)) => other = d,
            Err(Fail::Bad) => {}
        }
    }
    // Version information can put right a misjudged size.
    if retry && other != 0 && other != dim {
        return sample_and_decode(img, tl, tr, bl, other, false);
    }
    None
}

/// The text of a QR code in `img`, if one is found and reads.
pub fn locate(img: &Img) -> Option<String> {
    let found = find_finders(img);
    if found.len() < 3 {
        return None;
    }
    for (tl, tr, bl) in triples(&found) {
        let (Some(a), Some(b)) = (module_size_along(img, tl, tr), module_size_along(img, tl, bl)) else { continue };
        let ms = (a + b) / 2.0;
        if ms.is_nan() || ms <= 0.0 {
            continue;
        }
        for dim in dimensions(tl, tr, bl, ms) {
            if let Some(text) = sample_and_decode(img, tl, tr, bl, dim, true) {
                return Some(text);
            }
        }
    }
    None
}

// ---------------------------------------------------------------- structure

// Indexed [level][version - 1] for levels L, M, Q, H.
const ECC_PER_BLOCK: [[u8; 40]; 4] = [
    [
        7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28,
        28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    ],
    [
        13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
];
const NUM_BLOCKS: [[u8; 40]; 4] = [
    [
        1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18,
        19, 19, 20, 21, 22, 24, 25,
    ],
    [
        1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31,
        33, 35, 37, 38, 40, 43, 45, 47, 49,
    ],
    [
        1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40,
        43, 45, 48, 51, 53, 56, 59, 62, 65, 68,
    ],
    [
        1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48,
        51, 54, 57, 60, 63, 66, 70, 74, 77, 81,
    ],
];
/// Format information spells L, M, Q, H as 1, 0, 3, 2.
const LEVEL_FROM_FORMAT: [usize; 4] = [1, 0, 3, 2];

fn raw_data_modules(ver: usize) -> usize {
    let mut n = (16 * ver + 128) * ver + 64;
    if ver >= 2 {
        let a = ver / 7 + 2;
        n -= (25 * a - 10) * a - 55;
        if ver >= 7 {
            n -= 36;
        }
    }
    n
}

fn alignment_positions(ver: usize) -> Vec<usize> {
    if ver == 1 {
        return Vec::new();
    }
    let n = ver / 7 + 2;
    let step = (ver * 8 + n * 3 + 5) / (n * 4 - 4) * 2;
    let mut out = vec![6];
    let mut pos = ver * 4 + 17 - 7;
    while out.len() < n {
        out.insert(1, pos);
        pos = pos.saturating_sub(step);
    }
    out
}

/// The 15-bit format word for (level bits << 3 | mask), BCH-coded and masked.
fn format_word(data: u32) -> u32 {
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    ((data << 10) | rem) ^ 0x5412
}

/// The 18-bit version word, BCH-coded.
fn version_word(v: u32) -> u32 {
    let mut rem = v;
    for _ in 0..12 {
        rem = (rem << 1) ^ ((rem >> 11) * 0x1f25);
    }
    (v << 12) | rem
}

fn mask(n: usize, x: usize, y: usize) -> bool {
    match n {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (x / 3 + y / 2) % 2 == 0,
        5 => (x * y) % 2 + (x * y) % 3 == 0,
        6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
        _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
    }
}

/// Where format bits 0–14 are, as (x, y), for both copies.
fn format_positions(size: usize) -> [Vec<(usize, usize)>; 2] {
    let mut a: Vec<(usize, usize)> = (0..=5).map(|i| (8, i)).collect();
    a.extend([(8, 7), (8, 8), (7, 8)]);
    a.extend((9..15).map(|i| (14 - i, 8)));
    let mut b: Vec<(usize, usize)> = (0..8).map(|i| (size - 1 - i, 8)).collect();
    b.extend((8..15).map(|i| (8, size - 15 + i)));
    [a, b]
}

/// Where version bits 0–17 are, for both copies.
fn version_positions(size: usize) -> [Vec<(usize, usize)>; 2] {
    let a: Vec<(usize, usize)> = (0..18).map(|i| (size - 11 + i % 3, i / 3)).collect();
    let b = a.iter().map(|&(p, q)| (q, p)).collect();
    [a, b]
}

/// Which modules are function patterns (not data), indexed y * size + x.
fn function_modules(ver: usize) -> Vec<u8> {
    let size = ver * 4 + 17;
    let mut f = vec![0u8; size * size];
    let mut mark = |x: isize, y: isize| {
        if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
            f[y as usize * size + x as usize] = 1;
        }
    };
    for i in 0..size as isize {
        mark(6, i);
        mark(i, 6);
    }
    let s = size as isize;
    for (cx, cy) in [(3, 3), (s - 4, 3), (3, s - 4)] {
        for dy in -4..=4 {
            for dx in -4..=4 {
                mark(cx + dx, cy + dy);
            }
        }
    }
    let al = alignment_positions(ver);
    let n = al.len();
    for i in 0..n {
        for j in 0..n {
            if (i == 0 && j == 0) || (i == 0 && j == n - 1) || (i == n - 1 && j == 0) {
                continue;
            }
            for dy in -2..=2 {
                for dx in -2..=2 {
                    mark(al[i] as isize + dx, al[j] as isize + dy);
                }
            }
        }
    }
    for copy in format_positions(size) {
        for (x, y) in copy {
            mark(x as isize, y as isize);
        }
    }
    mark(8, s - 8);
    if ver >= 7 {
        for copy in version_positions(size) {
            for (x, y) in copy {
                mark(x as isize, y as isize);
            }
        }
    }
    f
}

/// The closest valid word to any of `reads`, if within 3 bit errors.
fn nearest(words: &[u32], reads: [u32; 2]) -> Option<usize> {
    let mut best = None;
    let mut best_d = 4;
    for r in reads {
        for (i, w) in words.iter().enumerate() {
            let d = (w ^ r).count_ones();
            if d < best_d {
                best_d = d;
                best = Some(i);
            }
        }
    }
    best
}

/// The text of a sampled grid of modules (1 is dark, indexed y * size + x).
/// The mirror image is tried too.
pub fn decode_grid(grid: &[u8], size: usize) -> Result<String, Fail> {
    if size < 21 || size > 177 || (size - 17) % 4 != 0 || grid.len() != size * size {
        return Err(Fail::Bad);
    }
    // The timing patterns are a cheap test that this is a QR code at all.
    let mut wrong = 0;
    for i in 8..size - 8 {
        let want = (i & 1 == 0) as u8;
        wrong += (grid[6 * size + i] ^ want) as usize + (grid[i * size + 6] ^ want) as usize;
    }
    if wrong > (size - 16) / 2 {
        return Err(Fail::Bad);
    }
    decode_oriented(grid, size).or_else(|e| {
        let mut t = vec![0u8; grid.len()];
        for y in 0..size {
            for x in 0..size {
                t[x * size + y] = grid[y * size + x];
            }
        }
        decode_oriented(&t, size).map_err(|_| e)
    })
}

fn decode_oriented(grid: &[u8], size: usize) -> Result<String, Fail> {
    let ver = (size - 17) / 4;
    let at = |x: usize, y: usize| grid[y * size + x] as u32;
    let read = |ps: &[(usize, usize)]| ps.iter().enumerate().fold(0u32, |n, (i, &(x, y))| n | at(x, y) << i);
    if ver >= 7 {
        let [a, b] = version_positions(size);
        let words: Vec<u32> = (7..=40).map(version_word).collect();
        if let Some(v) = nearest(&words, [read(&a), read(&b)]) {
            if v + 7 != ver {
                return Err(Fail::Dim((v + 7) * 4 + 17));
            }
        }
    }
    let [fa, fb] = format_positions(size);
    let words: Vec<u32> = (0..32).map(format_word).collect();
    let fmt = nearest(&words, [read(&fa), read(&fb)]).ok_or(Fail::Bad)?;
    let (level, mask_n) = (LEVEL_FROM_FORMAT[fmt >> 3], fmt & 7);

    // How the codewords are split into blocks.
    let total = raw_data_modules(ver) / 8;
    let (blocks, ecc) = (NUM_BLOCKS[level][ver - 1] as usize, ECC_PER_BLOCK[level][ver - 1] as usize);
    let (short, short_len) = (blocks - total % blocks, total / blocks);

    // The data modules in placement order: a two-column zigzag from the bottom right.
    let f = function_modules(ver);
    let mut raw = vec![0u8; total];
    let mut i = 0;
    let mut right = size as isize - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        let upward = (right + 1) & 2 == 0;
        for v in 0..size {
            let y = if upward { size - 1 - v } else { v };
            for j in 0..2 {
                let x = (right - j) as usize;
                if f[y * size + x] == 0 && i < total * 8 {
                    if (at(x, y) == 1) != mask(mask_n, x, y) {
                        raw[i >> 3] |= 0x80 >> (i & 7);
                    }
                    i += 1;
                }
            }
        }
        right -= 2;
    }

    // De-interleave: data codewords round-robin (short blocks end one early), then the check codewords.
    let mut parts: Vec<Vec<u8>> = (0..blocks).map(|j| vec![0u8; short_len + (j >= short) as usize]).collect();
    let short_data = short_len - ecc;
    let mut k = 0;
    for n in 0..=short_len {
        for (j, part) in parts.iter_mut().enumerate() {
            if n == short_data && j < short {
                continue;
            }
            let idx = if n > short_data && j < short { n - 1 } else { n };
            if idx < part.len() && k < raw.len() {
                part[idx] = raw[k];
                k += 1;
            }
        }
    }
    let mut data = Vec::new();
    for b in parts.iter_mut() {
        if !rs_correct(b, ecc) {
            return Err(Fail::Bad);
        }
        data.extend_from_slice(&b[..b.len() - ecc]);
    }
    segments(&data, ver).ok_or(Fail::Bad)
}

// ------------------------------- Reed–Solomon over GF(256), x⁸+x⁴+x³+x²+1

struct Field {
    exp: [u8; 512],
    log: [u8; 256],
}

impl Field {
    fn new() -> Field {
        let mut f = Field { exp: [0; 512], log: [0; 256] };
        let mut x = 1u32;
        for i in 0..255 {
            f.exp[i] = x as u8;
            f.log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= 0x11d;
            }
        }
        for i in 255..512 {
            f.exp[i] = f.exp[i - 255];
        }
        f
    }
    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
        }
    }
    fn div(&self, a: u8, b: u8) -> u8 {
        if a == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + 255 - self.log[b as usize] as usize]
        }
    }
}

/// Corrects `block` (data, then `ecc` check codewords) in place; false if it can't.
pub fn rs_correct(block: &mut [u8], ecc: usize) -> bool {
    let f = Field::new();
    let n = block.len();
    let syndromes = |block: &[u8]| -> Vec<u8> {
        (0..ecc).map(|i| block.iter().fold(0u8, |s, &b| f.mul(s, f.exp[i]) ^ b)).collect()
    };
    let s = syndromes(block);
    if s.iter().all(|&v| v == 0) {
        return true;
    }
    // Berlekamp–Massey: the error locator, lowest degree first.
    let (mut c, mut b) = (vec![1u8], vec![1u8]);
    let (mut l, mut m, mut bb) = (0usize, 1usize, 1u8);
    for k in 0..ecc {
        let mut d = s[k];
        for i in 1..=l {
            d ^= f.mul(*c.get(i).unwrap_or(&0), s[k - i]);
        }
        if d == 0 {
            m += 1;
            continue;
        }
        let t = c.clone();
        let coef = f.div(d, bb);
        if c.len() < b.len() + m {
            c.resize(b.len() + m, 0);
        }
        for i in 0..b.len() {
            c[i + m] ^= f.mul(coef, b[i]);
        }
        if 2 * l <= k {
            l = k + 1 - l;
            b = t;
            bb = d;
            m = 1;
        } else {
            m += 1;
        }
    }
    if 2 * l > ecc {
        return false;
    }
    // Chien search: position p (from the end) is wrong where the locator is zero at α⁻ᵖ.
    let at = |poly: &[u8], x: u8| poly.iter().rev().fold(0u8, |v, &k| f.mul(v, x) ^ k);
    let errs: Vec<usize> = (0..n).filter(|&p| at(&c, f.exp[(255 - p % 255) % 255]) == 0).collect();
    if errs.len() != l {
        return false;
    }
    // Forney: Ω = S·Λ mod xᵉᶜᶜ; the magnitude is X·Ω(X⁻¹) / Λ'(X⁻¹).
    let mut o = vec![0u8; ecc];
    for i in 0..ecc {
        for j in 0..c.len() {
            if i + j < ecc {
                o[i + j] ^= f.mul(s[i], c[j]);
            }
        }
    }
    for &p in &errs {
        let (x, xinv) = (f.exp[p % 255], f.exp[(255 - p % 255) % 255]);
        let om = at(&o, xinv);
        let (mut dl, mut xp) = (0u8, 1u8);
        for j in 1..c.len() {
            if j & 1 == 1 {
                dl ^= f.mul(c[j], xp);
            }
            xp = f.mul(xp, xinv);
        }
        if dl == 0 {
            return false;
        }
        block[n - 1 - p] ^= f.mul(x, f.div(om, dl));
    }
    syndromes(block).iter().all(|&v| v == 0)
}

// ------------------------------------------------------------------ segments

const ALNUM: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// Bytes as text: UTF-8, or Latin-1 when they are not that (or an ECI says so).
pub fn text(bytes: &[u8], latin: bool) -> String {
    match core::str::from_utf8(bytes) {
        Ok(s) if !latin => String::from(s),
        _ => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn segments(data: &[u8], ver: usize) -> Option<String> {
    let mut pos = 0;
    let total = data.len() * 8;
    let bits = |n: usize, pos: &mut usize| -> Option<usize> {
        if n > total - *pos {
            return None;
        }
        let mut v = 0;
        for _ in 0..n {
            v = v << 1 | (data[*pos >> 3] >> (7 - (*pos & 7)) & 1) as usize;
            *pos += 1;
        }
        Some(v)
    };
    let size = if ver < 10 {
        0
    } else if ver < 27 {
        1
    } else {
        2
    };
    let mut out = String::new();
    let mut eci = 0;
    let digits = |out: &mut String, v: usize, n: u32| {
        for k in (0..n).rev() {
            out.push((b'0' + (v / 10usize.pow(k) % 10) as u8) as char);
        }
    };
    while total - pos >= 4 {
        match bits(4, &mut pos)? {
            0 => break,
            1 => {
                let mut n = bits([10, 12, 14][size], &mut pos)?;
                while n >= 3 {
                    let v = bits(10, &mut pos).filter(|v| *v <= 999)?;
                    digits(&mut out, v, 3);
                    n -= 3;
                }
                if n == 2 {
                    digits(&mut out, bits(7, &mut pos).filter(|v| *v <= 99)?, 2);
                }
                if n == 1 {
                    digits(&mut out, bits(4, &mut pos).filter(|v| *v <= 9)?, 1);
                }
            }
            2 => {
                let mut n = bits([9, 11, 13][size], &mut pos)?;
                while n >= 2 {
                    let v = bits(11, &mut pos).filter(|v| *v < 45 * 45)?;
                    out.push(ALNUM[v / 45] as char);
                    out.push(ALNUM[v % 45] as char);
                    n -= 2;
                }
                if n == 1 {
                    out.push(ALNUM[bits(6, &mut pos).filter(|v| *v < 45)?] as char);
                }
            }
            4 => {
                let n = bits([8, 16, 16][size], &mut pos)?;
                let mut b = Vec::new();
                for _ in 0..n {
                    b.push(bits(8, &mut pos)? as u8);
                }
                out.push_str(&text(&b, eci == 1 || eci == 3));
            }
            7 => {
                let first = bits(8, &mut pos)?;
                eci = if first & 0x80 == 0 {
                    first
                } else if first & 0xc0 == 0x80 {
                    (first & 0x3f) << 8 | bits(8, &mut pos)?
                } else {
                    (first & 0x1f) << 16 | bits(16, &mut pos)?
                };
            }
            // Structured append: this symbol stands alone here.
            3 => {
                bits(16, &mut pos)?;
            }
            5 => {}
            9 => {
                bits(8, &mut pos)?;
            }
            // Kanji (Shift JIS) is not read.
            _ => return None,
        }
    }
    Some(out)
}
