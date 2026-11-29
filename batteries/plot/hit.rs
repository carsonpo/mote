//! What is under the pointer, from what the last picture kept (`scene::Drawn`): the marks at an
//! x (a shared tooltip), or the one mark nearest (a mark's own). A million points answer as fast
//! as ten: a line is found by its rows' x (sorted, halved), a scatter by its grid.

use super::data::Frame;
use super::layout;
use super::m;
use super::scene::{Drawn, Hit};
use alloc::vec::Vec;

pub struct Found {
    pub mark: usize,
    pub series: i32,
    pub row: usize,
    pub px: f64,
    pub py: f64,
    pub x: f64,
    pub y: f64,
    pub v: [f64; 4],
    pub d: f64,
    /// Where along x it stands, for a shared tooltip to gather what is at one x.
    pub pos: f64,
}

/// What was found, as numbers: where the crosshair stands and how many, then eleven each: mark,
/// series, row (-1: none), the place to point at (x, y), the x and y values, and four more that
/// say what the mark is (a box's quartiles, a candle's prices …).
pub fn bytes(found: &[Found], at: f64) -> Vec<u8> {
    let mut v: Vec<f64> = alloc::vec![at, found.len() as f64];
    for f in found {
        let row = if f.row == usize::MAX { -1.0 } else { f.row as f64 };
        v.extend_from_slice(&[
            f.mark as f64,
            f.series as f64,
            row,
            f.px,
            f.py,
            f.x,
            f.y,
            f.v[0],
            f.v[1],
            f.v[2],
            f.v[3],
        ]);
    }
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// `shared`: every series at the x under the pointer; else the nearest mark within `reach` px.
pub fn find(d: &Drawn, f: &Frame, px: f64, py: f64, shared: bool, reach: f64) -> (Vec<Found>, f64) {
    let mut out: Vec<Found> = Vec::new();
    let flip = d.flip;
    // Along the x axis, and along the values.
    let (along, across) = if flip { (py, px) } else { (px, py) };
    let mut at = f64::NAN;
    let Some(sx) = &d.sx else {
        return (round_hits(d, px, py), f64::NAN);
    };
    for h in &d.hits {
        match h {
            Hit::Line { mark, series, xc, yc, rows, a, b, top, right } => {
                let sy = if *right { d.sy2.as_ref().or(d.sy.as_ref()) } else { d.sy.as_ref() };
                let Some(sy) = sy else { continue };
                // The row nearest along x.
                let pick = match rows {
                    None => {
                        if *xc == usize::MAX || b <= a {
                            continue;
                        }
                        let want = sx.invert(along);
                        let i = f.lower(*xc, want).clamp(*a, b - 1);
                        let j = if i > *a && m::abs(f.at(*xc, i - 1) - want) <= m::abs(f.at(*xc, i) - want) {
                            i - 1
                        } else {
                            i
                        };
                        Some((j, f.at(*xc, j), f.at(*yc, j), f.at(*yc, j), sx.map(f.at(*xc, j))))
                    }
                    Some(rs) => {
                        let mut best: Option<(usize, f64)> = None;
                        for (k, r) in rs.iter().enumerate() {
                            let pos = if *xc == usize::MAX {
                                sx.mid(*r as f64)
                            } else if sx.categorical() {
                                sx.mid(*r as f64)
                            } else {
                                sx.map(f.at(*xc, *r))
                            };
                            let dd = m::abs(pos - along);
                            if best.is_none_or(|b| dd < b.1) {
                                best = Some((k, dd));
                            }
                        }
                        best.map(|(k, _)| {
                            let r = rs[k];
                            let pos = if sx.categorical() || *xc == usize::MAX {
                                sx.mid(r as f64)
                            } else {
                                sx.map(f.at(*xc, r))
                            };
                            // (A stack keeps its tops; a row is the category's for a band axis.)
                            let row = if sx.categorical() && *xc != usize::MAX {
                                (0..f.len).find(|i| f.at(*xc, *i) == r as f64).unwrap_or(r)
                            } else {
                                r
                            };
                            let own = if row < f.len { f.at(*yc, row) } else { f64::NAN };
                            let shown = top.as_ref().map_or(own, |t| t[k]);
                            let xv = if *xc == usize::MAX {
                                r as f64
                            } else if sx.categorical() {
                                r as f64
                            } else {
                                f.at(*xc, r)
                            };
                            (row, xv, own, shown, pos)
                        })
                    }
                };
                if let Some((row, xv, yv, shown, pos)) = pick {
                    if yv.is_nan() {
                        continue;
                    }
                    let place = sy.map(shown);
                    let (fx, fy) = if flip { (place, pos) } else { (pos, place) };
                    let dist = if shared {
                        m::abs(pos - along)
                    } else {
                        m::sqrt((fx - px) * (fx - px) + (fy - py) * (fy - py))
                    };
                    out.push(Found {
                        mark: *mark,
                        series: *series,
                        row,
                        px: fx,
                        py: fy,
                        x: xv,
                        y: yv,
                        v: [shown, 0.0, 0.0, 0.0],
                        d: dist,
                        pos: f64::NAN,
                    });
                }
            }
            Hit::Bar { r, band, mark, series, row, v } => {
                let inside_along = along >= band[0] && along <= band[1];
                let inside = px >= r[0] - 2.0 && px <= r[0] + r[2] + 2.0 && py >= r[1] - 2.0 && py <= r[1] + r[3] + 2.0;
                // Shared: every bar, by how far its band is (the nearest wins, with its fellows).
                if shared || inside {
                    let tip = if flip { (r[0] + r[2], r[1] + r[3] / 2.0) } else { (r[0] + r[2] / 2.0, r[1]) };
                    let mid = (band[0] + band[1]) / 2.0;
                    let d = if inside_along || inside { 0.0 } else { m::abs(mid - along) };
                    out.push(Found {
                        mark: *mark,
                        series: *series,
                        row: *row,
                        px: tip.0,
                        py: tip.1,
                        x: v[1],
                        y: v[0],
                        v: *v,
                        d,
                        pos: mid,
                    });
                }
            }
            Hit::Rect { r, mark, series, row, v } => {
                if r[2] == 0.0 && r[3] == 0.0 {
                    continue;
                }
                // A heat map: the cell from the scales it was drawn with.
                if *row == usize::MAX {
                    if px >= r[0] && px <= r[0] + r[2] && py >= r[1] && py <= r[1] + r[3] {
                        let cx = m::floor(v[0] + (px - r[0]) / r[2] * (v[1] - v[0]));
                        let cy = m::floor(v[2] + (py - r[1]) / r[3] * (v[3] - v[2]));
                        let mut val = f64::NAN;
                        if let Some(h) = &f.heat {
                            let (lx, ly, lv, _) = &h.levels[0];
                            if cx >= 0.0 && cy >= 0.0 && (cx as usize) < *lx && (cy as usize) < *ly {
                                val = lv[cy as usize * lx + cx as usize];
                            }
                        }
                        let cw = r[2] / (v[1] - v[0]);
                        let ch = r[3] / (v[3] - v[2]);
                        let fx = r[0] + (cx - v[0] + 0.5) * cw;
                        let fy = r[1] + (cy - v[2] + 0.5) * ch;
                        if !val.is_nan() {
                            out.push(Found {
                                mark: *mark,
                                series: *series,
                                row: usize::MAX,
                                px: fx,
                                py: fy,
                                x: cx,
                                y: cy,
                                v: [val, cw, ch, 0.0],
                                d: 0.0,
                                pos: f64::NAN,
                            });
                        }
                    }
                    continue;
                }
                let (a0, a1) = if flip { (r[1], r[1] + r[3]) } else { (r[0], r[0] + r[2]) };
                let inside_along = along >= a0 && along <= a1;
                let inside = px >= r[0] - 2.0 && px <= r[0] + r[2] + 2.0 && py >= r[1] - 2.0 && py <= r[1] + r[3] + 2.0;
                if (shared && inside_along) || (!shared && inside) {
                    let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
                    let tip = if flip { (r[0] + r[2], cy) } else { (cx, r[1]) };
                    out.push(Found {
                        mark: *mark,
                        series: *series,
                        row: *row,
                        px: tip.0,
                        py: tip.1,
                        x: v[1],
                        y: v[0],
                        v: *v,
                        d: if inside { 0.0 } else { m::abs((a0 + a1) / 2.0 - along) },
                        pos: f64::NAN,
                    });
                }
            }
            Hit::Point { x, y, r, mark, series, row } => {
                let dd = m::sqrt((x - px) * (x - px) + (y - py) * (y - py));
                if shared || dd <= r + reach {
                    let xv = sx.invert(if flip { *y } else { *x });
                    out.push(Found {
                        mark: *mark,
                        series: *series,
                        row: *row,
                        px: *x,
                        py: *y,
                        x: xv,
                        y: f64::NAN,
                        v: [0.0; 4],
                        d: if shared { m::abs(if flip { *y } else { *x } - along) } else { dd },
                        pos: f64::NAN,
                    });
                }
            }
            Hit::Scatter { mark, series, xc, yc, by } => {
                let (Some(g), Some(sy)) = (&f.grid, d.sy.as_ref()) else { continue };
                // The cells about the pointer, nearest first.
                let (wx, wy) = (sx.invert(px), sy.invert(py));
                let (c0, r0) = (g.col_of(wx), g.row_of(wy));
                let mut best: Option<(usize, f64)> = None;
                for ring in 0..3usize {
                    for r in r0.saturating_sub(ring)..=(r0 + ring).min(g.side - 1) {
                        for c in c0.saturating_sub(ring)..=(c0 + ring).min(g.side - 1) {
                            if ring > 0 && r.abs_diff(r0) < ring && c.abs_diff(c0) < ring {
                                continue;
                            }
                            for &i in g.cell(c, r) {
                                let i = i as usize;
                                if let Some((bc, code)) = by {
                                    if f.at(*bc, i) != *code {
                                        continue;
                                    }
                                }
                                let (qx, qy) = (sx.map(f.at(*xc, i)), sy.map(f.at(*yc, i)));
                                let dd = m::sqrt((qx - px) * (qx - px) + (qy - py) * (qy - py));
                                if best.is_none_or(|b| dd < b.1) {
                                    best = Some((i, dd));
                                }
                            }
                        }
                    }
                    if best.is_some_and(|b| b.1 <= reach) {
                        break;
                    }
                }
                if let Some((i, dd)) = best {
                    if dd <= reach {
                        out.push(Found {
                            mark: *mark,
                            series: *series,
                            row: i,
                            px: sx.map(f.at(*xc, i)),
                            py: sy.map(f.at(*yc, i)),
                            x: f.at(*xc, i),
                            y: f.at(*yc, i),
                            v: [0.0; 4],
                            d: dd,
                            pos: f64::NAN,
                        });
                    }
                }
            }
            Hit::Arc { .. } | Hit::Ribbon { .. } => {}
        }
    }
    if shared {
        // The x nearest the pointer, and every series there.
        if let Some(best) = out.iter().map(|o| o.d).fold(None, |a: Option<f64>, d| Some(a.map_or(d, |a| a.min(d)))) {
            let place = |o: &Found| {
                if !o.pos.is_nan() {
                    o.pos
                } else if flip {
                    o.py
                } else {
                    o.px
                }
            };
            let near: Vec<f64> = out.iter().filter(|o| o.d <= best + 0.5).map(place).collect();
            at = near.first().copied().unwrap_or(f64::NAN);
            out.retain(|o| o.d <= best + 0.5 && m::abs(place(o) - at) < 1.0);
        }
        let _ = across;
    } else {
        nearest_first(&mut out);
        out.truncate(1);
        if out.first().is_some_and(|o| o.d > reach) {
            out.clear();
        }
        at = out.first().map_or(f64::NAN, |o| if flip { o.py } else { o.px });
    }
    (out, at)
}

/// A round chart's (or a layout's) marks: the slice, ring or box under the pointer.
fn round_hits(d: &Drawn, px: f64, py: f64) -> Vec<Found> {
    let mut out = Vec::new();
    for h in &d.hits {
        match h {
            Hit::Arc { c, mark, series, row, v } => {
                let r = m::sqrt((px - c[0]) * (px - c[0]) + (py - c[1]) * (py - c[1]));
                let mut a = layout::angle(c[0], c[1], px, py);
                // (An arc that starts before twelve o'clock.)
                if c[4] < 0.0 && a > c[5] {
                    a -= 2.0 * core::f64::consts::PI;
                }
                if r >= c[2] && r <= c[3] + 2.0 && a >= c[4] && a <= c[5] {
                    let (tx, ty) = layout::polar(c[0], c[1], (c[2] + c[3]) / 2.0, (c[4] + c[5]) / 2.0);
                    out.push(Found {
                        mark: *mark,
                        series: *series,
                        row: *row,
                        px: tx,
                        py: ty,
                        x: f64::NAN,
                        y: *v,
                        v: [*v, c[4], c[5], 0.0],
                        d: 0.0,
                        pos: f64::NAN,
                    });
                }
            }
            Hit::Rect { r, mark, series, row, v } => {
                if px >= r[0] && px <= r[0] + r[2] && py >= r[1] && py <= r[1] + r[3] {
                    out.push(Found {
                        mark: *mark,
                        series: *series,
                        row: *row,
                        px: r[0] + r[2] / 2.0,
                        py: r[1],
                        x: v[0],
                        y: v[1],
                        v: *v,
                        d: r[2] * r[3],
                        pos: f64::NAN,
                    });
                }
            }
            Hit::Ribbon { x0, y0, x1, y1, w, row, v } => {
                if px >= *x0 && px <= *x1 && x1 > x0 {
                    let u = (px - x0) / (x1 - x0);
                    let top = y0 + (y1 - y0) * u * u * (3.0 - 2.0 * u);
                    if py >= top && py <= top + w.max(2.0) {
                        // (Behind any node: its area is the room left over.)
                        out.push(Found {
                            mark: 1,
                            series: v[1] as i32,
                            row: *row,
                            px,
                            py: top + w / 2.0,
                            x: v[1],
                            y: v[2],
                            v: *v,
                            d: 1e12,
                            pos: f64::NAN,
                        });
                    }
                }
            }
            Hit::Point { x, y, r, mark, series, row } => {
                let dd = m::sqrt((x - px) * (x - px) + (y - py) * (y - py));
                if dd <= r + 10.0 {
                    out.push(Found {
                        mark: *mark,
                        series: *series,
                        row: *row,
                        px: *x,
                        py: *y,
                        x: f64::NAN,
                        y: f64::NAN,
                        v: [0.0; 4],
                        d: dd,
                        pos: f64::NAN,
                    });
                }
            }
            _ => {}
        }
    }
    // The innermost box (the smallest) or the nearest point.
    nearest_first(&mut out);
    out.truncate(1);
    out
}

/// Every column of a frame in a few numbers, for a screen reader's summary: seven each, in the
/// frame's order: how many, the least, the most, the mean, the first, the last, how many categories.
pub fn summary(f: &Frame) -> Vec<u8> {
    let mut out: Vec<f64> = Vec::new();
    for c in 0..f.cols.len() {
        let (mut n, mut sum) = (0usize, 0.0);
        let (lo, hi) = m::extent((0..f.len).map(|i| f.at(c, i)));
        let (mut first, mut last) = (f64::NAN, f64::NAN);
        for i in 0..f.len {
            let v = f.at(c, i);
            if !v.is_nan() {
                n += 1;
                sum += v;
                if first.is_nan() {
                    first = v;
                }
                last = v;
            }
        }
        out.extend_from_slice(&[
            n as f64,
            lo,
            hi,
            if n > 0 { sum / n as f64 } else { f64::NAN },
            first,
            last,
            f.cols[c].cats as f64,
        ]);
    }
    out.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn nearest_first(out: &mut Vec<Found>) {
    let mut o: Vec<usize> = (0..out.len()).collect();
    m::order(&mut o, &|i| out[i].d);
    let mut taken: Vec<Option<Found>> = core::mem::take(out).into_iter().map(Some).collect();
    for i in o {
        if let Some(f) = taken[i].take() {
            out.push(f);
        }
    }
}
