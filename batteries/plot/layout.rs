//! Where the parts of a chart that is not on two axes go: the slices of a pie, the rings of a
//! radial chart, the points of a radar, the stages of a funnel, the lanes of a timeline and the
//! days of a calendar. Angles are radians clockwise from twelve o'clock.

use super::m;
use super::scale::{self, Zone, DAY};
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;

/// A pie's slices, in the rows' order (or largest first): each one's start and end angle. A
/// value that is not above zero has no slice (its two angles are equal).
pub fn pie(values: &[f64], start: f64, end: f64, sort: bool) -> Vec<(f64, f64)> {
    let total: f64 = values.iter().filter(|v| **v > 0.0).sum();
    let mut order: Vec<usize> = (0..values.len()).collect();
    if sort {
        m::order(&mut order, &|i| -values[i]);
    }
    let mut out = vec![(start, start); values.len()];
    let mut at = start;
    for i in order {
        let v = values[i];
        let sweep = if total > 0.0 && v > 0.0 { v / total * (end - start) } else { 0.0 };
        out[i] = (at, at + sweep);
        at += sweep;
    }
    out
}

/// A point at `r` from the centre, at `a` clockwise from twelve o'clock.
pub fn polar(cx: f64, cy: f64, r: f64, a: f64) -> (f64, f64) {
    let (s, c) = m::sincos(a);
    (cx + r * s, cy - r * c)
}

/// The angle of a point about the centre, clockwise from twelve o'clock, 0 to 2π.
pub fn angle(cx: f64, cy: f64, x: f64, y: f64) -> f64 {
    let a = m::atan2(x - cx, cy - y);
    if a < 0.0 {
        a + 2.0 * PI
    } else {
        a
    }
}

/// The spokes of a radar: spoke `i` of `n`.
pub fn spoke(i: usize, n: usize) -> f64 {
    if n == 0 {
        0.0
    } else {
        i as f64 / n as f64 * 2.0 * PI
    }
}

/// A funnel's stages: each one's width as a share of the widest, at its top and at its bottom
/// (the next stage's).
pub fn funnel(values: &[f64]) -> Vec<(f64, f64)> {
    let most = values.iter().copied().fold(0.0f64, |a, b| if b > a { b } else { a });
    let share = |v: f64| if most > 0.0 && v > 0.0 { v / most } else { 0.0 };
    (0..values.len())
        .map(|i| {
            let top = share(values[i]);
            let bottom = if i + 1 < values.len() { share(values[i + 1]) } else { top };
            (top, bottom)
        })
        .collect()
}

/// Lanes for spans of time, so that none overlaps another in its lane: each span in the first
/// lane free when it starts, taken in order of start. The lane of each, and how many lanes.
pub fn lanes(starts: &[f64], ends: &[f64]) -> (Vec<usize>, usize) {
    let mut order: Vec<usize> = (0..starts.len()).collect();
    m::order(&mut order, &|i| starts[i]);
    let mut free_at: Vec<f64> = Vec::new();
    let mut lane = vec![0; starts.len()];
    for i in order {
        let k = free_at.iter().position(|t| *t <= starts[i]).unwrap_or(free_at.len());
        if k == free_at.len() {
            free_at.push(ends[i]);
        } else {
            free_at[k] = ends[i];
        }
        lane[i] = k;
    }
    (lane, free_at.len())
}

/// A calendar's grid: for each day (a moment in it), its year's block, week and weekday row (from
/// the week's first day), as the zone's clocks read. And the first year.
pub fn calendar(days: &[f64], zone: &Zone, week: i64) -> (Vec<(i64, i64, i64)>, i64) {
    let mut first_year = i64::MAX;
    let cells: Vec<(i64, i64, i64, i64)> = days
        .iter()
        .map(|t| {
            if t.is_nan() {
                return (0, -1, -1, 0);
            }
            let f = scale::fields(zone.local(*t));
            let day = scale::days_from_civil(f.y, f.mo, f.d);
            let jan1 = scale::days_from_civil(f.y, 1, 1);
            let jan1_wd = (jan1 + 4).rem_euclid(7);
            let lead = (jan1_wd - week).rem_euclid(7);
            let col = (day - jan1 + lead) / 7;
            let row = (f.wd - week).rem_euclid(7);
            first_year = first_year.min(f.y);
            (f.y, col, row, 0)
        })
        .collect();
    if first_year == i64::MAX {
        first_year = 0;
    }
    (cells.iter().map(|c| (c.0 - first_year, c.1, c.2)).collect(), first_year)
}

/// Where each month of a year begins in its calendar: the week column of its 1st.
pub fn month_starts(year: i64, week: i64) -> Vec<i64> {
    let jan1 = scale::days_from_civil(year, 1, 1);
    let lead = ((jan1 + 4).rem_euclid(7) - week).rem_euclid(7);
    (1..=12).map(|mo| (scale::days_from_civil(year, mo, 1) - jan1 + lead) / 7).collect()
}

/// Days between two moments' local midnights.
pub fn days_between(a: f64, b: f64) -> f64 {
    m::floor(b / DAY) - m::floor(a / DAY)
}
