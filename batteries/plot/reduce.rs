//! Fewer points than the data has, drawn the same.
//!
//! - **A line** keeps, in each pixel column, the first and last point and the least and most
//!   (the "M4" reduction: Jugel et al., "M4: a visualization-oriented time series data
//!   aggregation", VLDB 2014): at that width the line drawn through them covers exactly the
//!   pixels the whole line would. The least and most come from the column's pyramid, so a view
//!   costs a few steps a pixel whatever the rows.
//! - **Largest triangle, three buckets** (Steinarsson, "Downsampling time series for visual
//!   representation", 2013), when asked: a set number of points, kept for the shape they make.
//! - **A scatter**, when too many points are in view to draw one by one, is counted into cells
//!   of a few pixels and drawn as a density.
//! - **A heat map** is drawn from the grid whose cells are nearest a pixel (`data::Heat`).

use super::data::{Frame, Heat};
use super::m;
use super::scale::Scale;
use alloc::vec;
use alloc::vec::Vec;

/// The rows of a line in view: those whose x is in the domain, and one more each side, so the
/// line runs off the edges.
pub fn rows_in_view(f: &Frame, xc: usize, sx: &Scale) -> (usize, usize) {
    let a = f.lower(xc, sx.lo());
    let mut b = f.lower(xc, sx.hi());
    while b < f.len && f.at(xc, b) <= sx.hi() {
        b += 1;
    }
    (a.saturating_sub(1), (b + 1).min(f.len))
}

/// The points of a line through rows `a..b` (x rising), as pixels `[x, y, …]`; a NaN y breaks it.
/// Past four points a pixel column, only each column's first, least, most and last are kept.
pub fn line(f: &mut Frame, xc: usize, yc: usize, a: usize, b: usize, sx: &Scale, sy: &Scale) -> Vec<f64> {
    let mut out = Vec::new();
    let width = m::abs(sx.r1 - sx.r0).max(1.0);
    let n = b.saturating_sub(a);
    let put = |out: &mut Vec<f64>, x: f64, y: f64| {
        if y.is_nan() || x.is_nan() {
            if out.len() >= 2 && !out[out.len() - 1].is_nan() {
                out.push(f64::NAN);
                out.push(f64::NAN);
            }
            return;
        }
        out.push(sx.map(x));
        out.push(sy.map(y));
    };
    if (n as f64) <= width * 4.0 {
        for i in a..b {
            put(&mut out, f.at(xc, i), f.at(yc, i));
        }
        return trim(out);
    }
    // Column by column: the rows whose x falls in it.
    let mut i = a;
    let left = sx.map(f.at(xc, a));
    let mut col = m::floor(left.min(sx.r0.min(sx.r1)));
    let flip = sx.r1 < sx.r0;
    while i < b {
        // The x where this pixel column ends.
        let edge = sx.invert(if flip { col } else { col + 1.0 });
        let mut j = f.lower(xc, edge).max(i + 1).min(b);
        if j <= i {
            j = i + 1;
        }
        let (lo, li, hi, hj, nan) = f.minmax(yc, i, j);
        let first = i;
        let last = j - 1;
        let mut keep = [first, li, hj, last];
        if lo.is_nan() {
            // Nothing but gaps here.
            put(&mut out, f64::NAN, f64::NAN);
        } else {
            if keep[1] > keep[2] {
                keep.swap(1, 2);
            }
            let mut prev = usize::MAX;
            for k in keep {
                if k != prev {
                    put(&mut out, f.at(xc, k), f.at(yc, k));
                    prev = k;
                }
            }
            let _ = (nan, hi);
        }
        i = j;
        col += 1.0;
        // (Jump over empty columns at once.)
        if i < b {
            let next = m::floor(sx.map(f.at(xc, i)));
            if next > col {
                col = next;
            }
        }
    }
    trim(out)
}

fn trim(mut out: Vec<f64>) -> Vec<f64> {
    while out.len() >= 2 && out[out.len() - 1].is_nan() {
        out.truncate(out.len() - 2);
    }
    out
}

/// Largest-triangle-three-buckets over rows `a..b`: `keep` rows (or all, if there are fewer).
pub fn lttb(f: &Frame, xc: usize, yc: usize, a: usize, b: usize, keep: usize) -> Vec<usize> {
    let n = b.saturating_sub(a);
    if keep >= n || keep < 3 {
        return (a..b).collect();
    }
    let mut out = Vec::with_capacity(keep);
    out.push(a);
    let every = (n - 2) as f64 / (keep - 2) as f64;
    let mut chosen = a;
    for k in 0..keep - 2 {
        let lo = a + 1 + m::floor(k as f64 * every) as usize;
        let hi = (a + 1 + m::floor((k + 1) as f64 * every) as usize).min(b - 1);
        // The mean of the next bucket (or the last point).
        let (nlo, nhi) = (hi, (a + 1 + m::floor((k + 2) as f64 * every) as usize).min(b - 1));
        let (mut mx, mut my, mut c) = (0.0, 0.0, 0.0);
        for r in nlo..nhi.max(nlo + 1).min(b) {
            let (x, y) = (f.at(xc, r), f.at(yc, r));
            if !y.is_nan() {
                mx += x;
                my += y;
                c += 1.0;
            }
        }
        if c == 0.0 {
            mx = f.at(xc, b - 1);
            my = f.at(yc, b - 1);
        } else {
            mx /= c;
            my /= c;
        }
        let (ax, ay) = (f.at(xc, chosen), f.at(yc, chosen));
        let mut best = lo;
        let mut area = -1.0;
        for r in lo..hi.max(lo + 1) {
            let (x, y) = (f.at(xc, r), f.at(yc, r));
            if y.is_nan() {
                continue;
            }
            let s = m::abs((ax - mx) * (y - ay) - (ax - x) * (my - ay));
            if s > area {
                area = s;
                best = r;
            }
        }
        out.push(best);
        chosen = best;
    }
    out.push(b - 1);
    out
}

/// A scatter's points in view, counted into cells of `cell` pixels: `(columns, rows, counts,
/// how many in view)`. Rows are from the top.
pub fn density(
    f: &Frame,
    grid: &super::data::Grid,
    xc: usize,
    yc: usize,
    sx: &Scale,
    sy: &Scale,
    cell: f64,
    only: Option<(usize, f64)>,
) -> (usize, usize, Vec<f64>, usize) {
    let (w, h) = (m::abs(sx.r1 - sx.r0), m::abs(sy.r1 - sy.r0));
    let cols = (m::ceil(w / cell) as usize).max(1);
    let rows = (m::ceil(h / cell) as usize).max(1);
    let mut counts = vec![0.0; cols * rows];
    let (left, top) = (sx.r0.min(sx.r1), sy.r0.min(sy.r1));
    let mut seen = 0;
    each_in_view(f, grid, xc, yc, sx, sy, |i, x, y| {
        if let Some((c, code)) = only {
            if f.at(c, i) != code {
                return;
            }
        }
        let px = sx.map(x) - left;
        let py = sy.map(y) - top;
        if px < 0.0 || py < 0.0 || px > w || py > h {
            return;
        }
        let c = ((px / cell) as usize).min(cols - 1);
        let r = ((py / cell) as usize).min(rows - 1);
        counts[r * cols + c] += 1.0;
        seen += 1;
    });
    (cols, rows, counts, seen)
}

/// Each point of a scatter whose cell is in view (some a little outside it): row, x, y.
pub fn each_in_view(
    f: &Frame,
    g: &super::data::Grid,
    xc: usize,
    yc: usize,
    sx: &Scale,
    sy: &Scale,
    mut each: impl FnMut(usize, f64, f64),
) {
    if g.x != xc || g.y != yc {
        return;
    }
    let (c0, c1) = (g.col_of(sx.lo()), g.col_of(sx.hi()));
    let (r0, r1) = (g.row_of(sy.lo()), g.row_of(sy.hi()));
    for r in r0..=r1 {
        for c in c0..=c1 {
            for &i in g.cell(c, r) {
                let i = i as usize;
                let (x, y) = (f.at(xc, i), f.at(yc, i));
                if x >= sx.lo() && x <= sx.hi() && y >= sy.lo() && y <= sy.hi() {
                    each(i, x, y);
                }
            }
        }
    }
}

/// The grid to draw a heat map's view from: the level whose cells are nearest a pixel, the cells
/// of it in view, and the rectangle they fill. `(level, c0, r0, cols, rows, rect)`.
pub fn heat_view(h: &Heat, sx: &Scale, sy: &Scale) -> (usize, usize, usize, usize, usize, [f64; 4]) {
    let w = m::abs(sx.r1 - sx.r0).max(1.0);
    let hh = m::abs(sy.r1 - sy.r0).max(1.0);
    let span_x = (sx.hi() - sx.lo()).max(1e-9);
    let span_y = (sy.hi() - sy.lo()).max(1e-9);
    let mut level = 0;
    while level + 1 < h.levels.len() {
        let k = (1usize << level) as f64;
        if span_x / k > w * 1.5 || span_y / k > hh * 1.5 {
            level += 1;
        } else {
            break;
        }
    }
    let k = (1usize << level) as f64;
    let (cx, cy) = (h.levels[level].0, h.levels[level].1);
    let c0 = (m::floor(sx.lo().max(0.0) / k) as usize).min(cx.saturating_sub(1));
    let c1 = (m::ceil(sx.hi().max(0.0) / k) as usize).clamp(c0 + 1, cx.max(c0 + 1));
    let r0 = (m::floor(sy.lo().max(0.0) / k) as usize).min(cy.saturating_sub(1));
    let r1 = (m::ceil(sy.hi().max(0.0) / k) as usize).clamp(r0 + 1, cy.max(r0 + 1));
    let xa = sx.map(c0 as f64 * k);
    let xb = sx.map((c1 as f64 * k).min(h.nx as f64));
    let ya = sy.map(r0 as f64 * k);
    let yb = sy.map((r1 as f64 * k).min(h.ny as f64));
    (level, c0, r0, c1 - c0, r1 - r0, [xa.min(xb), ya.min(yb), m::abs(xb - xa), m::abs(yb - ya)])
}
