//! A chart's picture from what it asks (`spec`, JSON) and its data (`Frame`): the draw list
//! (`out.rs`) and an index of what was drawn where, to answer the pointer from.
//!
//! The spec:
//!
//! ```text
//! {kind: "xy" | "pie" | "polar" | "radial" | "gauge" | "radar" | "funnel" | "calendar" | "cohort" | "gantt",
//!  plot: [x, y, w, h],                     where the marks go, in CSS pixels
//!  x: {col, type, domain, view, nice, inner, outer, ticks, sort},
//!  y: {type, domain, view, zero, nice, ticks}, y2: {…}  (a right axis),
//!  flip: true                             (categories down the side: horizontal bars),
//!  grid: "y" | "x" | "both" | "none",
//!  zone: [[utc ms, offset ms], …] (none: UTC), week: 1 (weeks start Monday),
//!  marks: [{kind, x, y, y0, y1, …, series}], hidden: [series …],
//!  facet: {col, codes: [code …], panels: [[x, y, w, h] …]}}
//! ```
//!
//! A mark's `kind`: line, area, bar, point, rule, band, errorbar, box, violin, hist, candle,
//! ohlc, heat, lollipop, dumbbell, waterfall, fit, text, bullet; and for the other kinds, the
//! one mark that says their fields.

use super::data::{Frame, Grid, Heat};
use super::json::J;
use super::layout;
use super::m;
use super::out::{self, Out};
use super::reduce;
use super::scale::{Kind, Scale, Zone};
use super::stats;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;

/// What was drawn where, for the pointer.
#[derive(Clone, Debug)]
pub enum Hit {
    /// A line or an area through rows `a..b` (`top`: the stacked tops of those rows).
    Line {
        mark: usize,
        series: i32,
        xc: usize,
        yc: usize,
        rows: Option<Vec<usize>>,
        a: usize,
        b: usize,
        top: Option<Vec<f64>>,
        right: bool,
    },
    /// A bar: its box, and the whole band it stands in (for a tooltip shared along x).
    Bar {
        r: [f64; 4],
        band: [f64; 2],
        mark: usize,
        series: i32,
        row: usize,
        v: [f64; 4],
    },
    /// Something with a box: a cell, a candle, a node.
    Rect {
        r: [f64; 4],
        mark: usize,
        series: i32,
        row: usize,
        v: [f64; 4],
    },
    Point {
        x: f64,
        y: f64,
        r: f64,
        mark: usize,
        series: i32,
        row: usize,
    },
    /// A scatter too thick to keep each point: found again from the data's grid.
    Scatter {
        mark: usize,
        series: i32,
        xc: usize,
        yc: usize,
        by: Option<(usize, f64)>,
    },
    Arc {
        c: [f64; 6],
        mark: usize,
        series: i32,
        row: usize,
        v: f64,
    },
    /// A Sankey link: from (x0, y0) to (x1, y1), its top edge, `w` thick.
    Ribbon {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        w: f64,
        row: usize,
        v: [f64; 4],
    },
}

/// What a picture was drawn with, kept for the pointer.
pub struct Drawn {
    pub sx: Option<Scale>,
    pub sy: Option<Scale>,
    pub sy2: Option<Scale>,
    pub flip: bool,
    pub hits: Vec<Hit>,
    pub plot: [f64; 4],
    /// The x domain in force, and the whole of it (for a view to be kept within).
    pub full: (f64, f64),
}

impl Default for Drawn {
    fn default() -> Drawn {
        Drawn { sx: None, sy: None, sy2: None, flip: false, hits: Vec::new(), plot: [0.0; 4], full: (0.0, 0.0) }
    }
}

struct Ctx<'a> {
    f: &'a mut Frame,
    o: Out,
    hits: Vec<Hit>,
    hidden: Vec<i32>,
    zone: Zone,
    week: i64,
    flip: bool,
    /// Band axis: categories in the order they stand (none: by code).
    order: Option<Vec<usize>>,
}

impl Ctx<'_> {
    fn col(&self, mark: &J, key: &str) -> Option<usize> {
        match mark.get(key) {
            J::Str(s) if !s.is_empty() => self.f.col(s),
            _ => None,
        }
    }
    fn shown(&self, series: i32) -> bool {
        !self.hidden.contains(&series)
    }
    /// A place on the plot from (along the x axis, along the y axis): turned for `flip`.
    fn pt(&self, a: f64, b: f64) -> (f64, f64) {
        if self.flip {
            (b, a)
        } else {
            (a, b)
        }
    }
    fn rect(&self, a: f64, aw: f64, b0: f64, b1: f64) -> [f64; 4] {
        let (lo, hi) = (b0.min(b1), b0.max(b1));
        if self.flip {
            [lo, a, hi - lo, aw]
        } else {
            [a, lo, aw, hi - lo]
        }
    }
    /// The place along a band axis of category `code`.
    fn index_of(&self, code: f64) -> f64 {
        match &self.order {
            Some(o) => o.iter().position(|c| *c as f64 == code).map_or(f64::NAN, |i| i as f64),
            None => code,
        }
    }
}

/// The rows a panel draws: all of them, or those whose `col` is `code`.
fn rows_of(f: &Frame, by: Option<(usize, f64)>) -> Option<Vec<usize>> {
    by.map(|(c, code)| (0..f.len).filter(|i| f.at(c, *i) == code).collect())
}

pub fn build(f: &mut Frame, spec: &J, drawn: &mut Drawn) -> Out {
    // A mark with `mean: k` draws the trailing mean of k rows of its `y` (a column worked out
    // once, kept until the rows change).
    let mut spec = spec.clone();
    if let J::Obj(fields) = &mut spec {
        for (k, v) in fields.iter_mut() {
            if k != "marks" {
                continue;
            }
            if let J::Arr(marks) = v {
                for mk in marks.iter_mut() {
                    let window = mk.f("mean", 0.0);
                    let y = String::from(mk.s("y"));
                    if window >= 2.0 && !y.is_empty() {
                        if let Some(c) = f.col(&y) {
                            let mut name = y.clone();
                            name.push_str("\u{0}mean");
                            name.push(char::from_u32(window as u32 + 48).unwrap_or('#'));
                            let w = window as usize;
                            f.derived(&name, c, |rows| stats::moving_mean(rows, w));
                            if let J::Obj(mf) = mk {
                                for (mk_k, mk_v) in mf.iter_mut() {
                                    if mk_k == "y" {
                                        *mk_v = J::Str(name.clone());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let spec = &spec;
    let mut c = Ctx {
        f,
        o: Out::default(),
        hits: Vec::new(),
        hidden: spec.nums("hidden").iter().map(|v| *v as i32).collect(),
        zone: Zone {
            at: spec.a("zone").iter().filter_map(|p| Some((p.arr().first()?.num()?, p.arr().get(1)?.num()?))).collect(),
        },
        week: spec.f("week", 1.0) as i64,
        flip: spec.b("flip"),
        order: None,
    };
    let plot = rect_of(spec.get("plot"));
    *drawn = Drawn { plot, flip: c.flip, ..Drawn::default() };
    match spec.s("kind") {
        #[cfg(any(rare, test))]
        "pie" | "donut" => pie(&mut c, spec, plot, false),
        #[cfg(any(rare, test))]
        "polar" => pie(&mut c, spec, plot, true),
        #[cfg(any(rare, test))]
        "radial" => radial(&mut c, spec, plot),
        #[cfg(any(rare, test))]
        "gauge" => gauge(&mut c, spec, plot),
        #[cfg(any(rare, test))]
        "radar" => radar(&mut c, spec, plot),
        #[cfg(any(rare, test))]
        "funnel" => funnel(&mut c, spec, plot),
        #[cfg(any(rare, test))]
        "calendar" => calendar(&mut c, spec, plot),
        _ => {
            let facet = spec.get("facet");
            let fc = match facet.get("col") {
                J::Str(s) => c.f.col(s),
                _ => None,
            };
            match fc {
                Some(fc) => {
                    let codes = facet.nums("codes");
                    let panels: Vec<[f64; 4]> = facet.a("panels").iter().map(rect_of).collect();
                    // Shared scales: worked out over every panel's rows, then each drawn alone.
                    for (k, r) in panels.iter().enumerate() {
                        let code = codes.get(k).copied().unwrap_or(k as f64);
                        xy(&mut c, spec, *r, Some((fc, code)), drawn, k == 0);
                    }
                }
                None => xy(&mut c, spec, plot, None, drawn, true),
            }
        }
    }
    drawn.hits = core::mem::take(&mut c.hits);
    c.o
}

pub fn rect_of(j: &J) -> [f64; 4] {
    let a = j.arr();
    let g = |i: usize| a.get(i).and_then(|v| v.num()).unwrap_or(0.0);
    [g(0), g(1), g(2), g(3)]
}

fn series_of(mark: &J) -> i32 {
    mark.f("series", 0.0) as i32
}

// ---------------------------------------------------------------------------------------------
// Two axes.

/// The x and y ranges every mark needs, worked out before any is drawn.
struct Extent {
    x: (f64, f64),
    y: (f64, f64),
    y2: (f64, f64),
    zero: bool,
    zero2: bool,
}

fn grow(e: &mut (f64, f64), v: f64) {
    if v.is_nan() || v.is_infinite() {
        return;
    }
    if !(v >= e.0) {
        e.0 = v;
    }
    if !(v <= e.1) {
        e.1 = v;
    }
}

fn xy(c: &mut Ctx, spec: &J, plot: [f64; 4], panel: Option<(usize, f64)>, drawn: &mut Drawn, first: bool) {
    let marks = spec.a("marks");
    let xs = spec.get("x");
    let flip = c.flip;
    let xc = match xs.get("col") {
        J::Str(s) => c.f.col(s),
        _ => None,
    };
    // Panels (small multiples) share their scales: what is in them is worked out over every
    // row, and each draws its own (`panel_rows`, below).
    let panel_rows = rows_of(c.f, panel);
    let rows: Option<Vec<usize>> = None;
    let nrows = c.f.len;
    let at_row = |k: usize| rows.as_ref().map_or(k, |r| r[k]);
    // The category axis and the value axis, as ranges of pixels.
    let (along, across) = if flip {
        ((plot[1], plot[1] + plot[3]), (plot[0], plot[0] + plot[2]))
    } else {
        ((plot[0], plot[0] + plot[2]), (plot[1] + plot[3], plot[1]))
    };
    let kind = Kind::of(xs.s("type"));
    let band = matches!(kind, Kind::Band | Kind::Point);
    // Histograms and other marks that make their numbers first.
    let mut bins: Vec<Option<(Vec<f64>, Vec<f64>)>> = vec![None; marks.len()];
    let mut stacks: Vec<Option<(Vec<f64>, Vec<f64>)>> = vec![None; marks.len()];
    let mut ext = Extent {
        x: (f64::NAN, f64::NAN),
        y: (f64::NAN, f64::NAN),
        y2: (f64::NAN, f64::NAN),
        zero: false,
        zero2: false,
    };

    // ---- the x scale ----
    let ncat = xc.map_or(nrows as u32, |x| c.f.cols[x].cats.max(if band { max_code(c.f, x) } else { 0 })) as usize;
    if band && xs.s("sort") != "" {
        // Categories by the first bar's value.
        if let Some(m0) = marks.iter().find(|mk| matches!(mk.s("kind"), "bar" | "lollipop" | "waterfall")) {
            if let (Some(x), Some(y)) = (xc, c.col(m0, "y")) {
                let mut sums = vec![0.0; ncat];
                for k in 0..nrows {
                    let i = at_row(k);
                    let code = c.f.at(x, i);
                    if code >= 0.0 && (code as usize) < ncat && !c.f.at(y, i).is_nan() {
                        sums[code as usize] += c.f.at(y, i);
                    }
                }
                let mut o: Vec<usize> = (0..ncat).collect();
                let desc = xs.s("sort") != "asc";
                m::order(&mut o, &|i| if desc { -sums[i] } else { sums[i] });
                c.order = Some(o);
            }
        }
    }
    for (k, mk) in marks.iter().enumerate() {
        #[cfg(any(rare, test))]
        if mk.s("kind") == "hist" {
            if let Some(v) = c.col(mk, "x").or(c.col(mk, "y")) {
                let vals: Vec<f64> = (0..nrows).map(|r| c.f.at(v, at_row(r))).collect();
                let rule = match mk.get("bins") {
                    J::Num(n) => stats::Bins::Width(*n),
                    J::Str(s) if s == "fd" => stats::Bins::Fd,
                    J::Str(s) if s.starts_with("count:") => stats::Bins::Count(s[6..].parse().unwrap_or(10)),
                    _ => stats::Bins::Sturges,
                };
                let (edges, counts) = stats::bin(&vals, rule);
                if let (Some(a), Some(b)) = (edges.first(), edges.last()) {
                    grow(&mut ext.x, *a);
                    grow(&mut ext.x, *b);
                }
                for n in &counts {
                    grow(&mut ext.y, *n);
                }
                ext.zero = true;
                bins[k] = Some((edges, counts));
            }
        }
    }
    let mut sx = if band {
        let inner = xs.f(
            "inner",
            if marks
                .iter()
                .any(|mk| matches!(mk.s("kind"), "bar" | "box" | "violin" | "waterfall" | "candle" | "ohlc" | "bullet"))
            {
                0.2
            } else {
                0.0
            },
        );
        let outer = xs.f("outer", if kind == Kind::Point { 0.2 } else { inner / 2.0 });
        let mut s = if kind == Kind::Point {
            Scale::point(ncat, along.0, along.1, outer)
        } else {
            Scale::band(ncat, along.0, along.1, inner, outer)
        };
        if let Some((a, b)) = xs.pair("view") {
            s.d0 = a;
            s.d1 = b;
        }
        s
    } else {
        // Over every mark's x.
        for mk in marks {
            if mk.s("kind") == "hist" || mk.s("kind") == "rule" && mk.s("at") != "x" {
                continue;
            }
            if mk.s("kind") == "rule" {
                grow(&mut ext.x, mk.f("value", f64::NAN));
                continue;
            }
            let x = c.col(mk, "x").or(xc);
            if let Some(x) = x {
                if rows.is_none() && c.f.rising(x) && c.f.len > 0 {
                    // (Sorted: the first and last.)
                    let (mut a, mut b) = (0, c.f.len - 1);
                    while a < b && c.f.at(x, a).is_nan() {
                        a += 1;
                    }
                    while b > a && c.f.at(x, b).is_nan() {
                        b -= 1;
                    }
                    grow(&mut ext.x, c.f.at(x, a));
                    grow(&mut ext.x, c.f.at(x, b));
                } else {
                    for k in 0..nrows {
                        grow(&mut ext.x, c.f.at(x, at_row(k)));
                    }
                }
                if mk.s("kind") == "gantt" {
                    if let Some(e) = c.col(mk, "x1") {
                        for k in 0..nrows {
                            grow(&mut ext.x, c.f.at(e, at_row(k)));
                        }
                    }
                }
            }
        }
        if let Some((a, b)) = xs.pair("domain") {
            ext.x = (a, b);
        }
        let (mut a, mut b) = ext.x;
        if a.is_nan() {
            (a, b) = (0.0, 1.0);
        }
        if a == b {
            let d = if kind == Kind::Time {
                43200000.0
            } else if a == 0.0 {
                1.0
            } else {
                m::abs(a) * 0.1
            };
            (a, b) = (a - d, b + d);
        }
        let mut s = Scale::new(kind, a, b, along.0, along.1);
        s.zone = if xs.s("type") == "utc" { Zone::utc() } else { c.zone.clone() };
        s.week = c.week;
        if xs.s("type") == "sqrt" {
            s.k = 0.5;
        }
        // Bars on a continuous axis need half a bar's room each end.
        if marks.iter().any(|mk| matches!(mk.s("kind"), "bar" | "candle" | "ohlc")) {
            if let Some(x) = c.col(&marks[0], "x").or(xc) {
                let gap = least_gap(c.f, x, &rows);
                if gap > 0.0 {
                    s.d0 -= gap * 0.6;
                    s.d1 += gap * 0.6;
                }
            }
        }
        if xs.b("nice") {
            s.nice(ticks_for(xs, along));
        }
        if let Some((va, vb)) = xs.pair("view") {
            s.d0 = va;
            s.d1 = vb;
        }
        s
    };
    if first {
        drawn.full = if band { (0.0, ncat as f64) } else { (ext.x.0, ext.x.1) };
    }
    sx.r0 = along.0;
    sx.r1 = along.1;

    // ---- stacks, and the y extent over what is in view ----
    let groups = stack_groups(marks);
    for (key, members) in &groups {
        let _ = key;
        let offset = stats::Offset::of(marks[members[0]].s("offset"));
        // Values by category (a band axis) or by row (rows that share their x).
        let n = if band { ncat } else { nrows };
        let mut values: Vec<Vec<f64>> = Vec::new();
        for &k in members {
            let mk = &marks[k];
            let mut v = vec![f64::NAN; n];
            if let Some(y) = c.col(mk, "y") {
                if !c.shown(series_of(mk)) {
                    values.push(vec![0.0; n]);
                    continue;
                }
                for r in 0..nrows {
                    let i = at_row(r);
                    if band {
                        if let Some(x) = c.col(mk, "x").or(xc) {
                            let code = c.f.at(x, i);
                            if code >= 0.0 && (code as usize) < n {
                                let cur = v[code as usize];
                                let add = c.f.at(y, i);
                                if !add.is_nan() {
                                    v[code as usize] = if cur.is_nan() { add } else { cur + add };
                                }
                            }
                        }
                    } else {
                        v[r] = c.f.at(y, i);
                    }
                }
            }
            values.push(v);
        }
        let st = stats::stack(&values, offset);
        for (j, &k) in members.iter().enumerate() {
            stacks[k] = Some(st[j].clone());
        }
    }
    let view_rows = |c: &Ctx, x: Option<usize>| -> (usize, usize) {
        match (x, &rows) {
            (Some(x), None) if !band && c.f.rising(x) => reduce::rows_in_view(c.f, x, &sx),
            _ => (0, nrows),
        }
    };
    for (k, mk) in marks.iter().enumerate() {
        let right = mk.s("axis") == "right";
        let kindm = mk.s("kind");
        if !c.shown(series_of(mk)) && !matches!(kindm, "rule" | "text") {
            continue;
        }
        if matches!(kindm, "bar" | "area" | "lollipop" | "waterfall" | "hist") {
            if right {
                ext.zero2 = true;
            } else {
                ext.zero = true;
            }
        }
        let e = if right { &mut ext.y2 } else { &mut ext.y };
        let _ = e;
        match kindm {
            "rule" if mk.s("at") != "x" => grow(if right { &mut ext.y2 } else { &mut ext.y }, mk.f("value", f64::NAN)),
            "rule" | "text" | "hist" => {}
            "bullet" => {
                for key in ["value", "target"] {
                    if let Some(col) = c.col(mk, key) {
                        for r in 0..nrows {
                            grow(&mut ext.y, c.f.at(col, at_row(r)));
                        }
                    }
                }
                for rc in mk.a("ranges") {
                    if let Some(col) = c.f.col(rc.str()) {
                        for r in 0..nrows {
                            grow(&mut ext.y, c.f.at(col, at_row(r)));
                        }
                    }
                }
                ext.zero = true;
            }
            "box" | "violin" => {
                if let Some(y) = c.col(mk, "y") {
                    for r in 0..nrows {
                        grow(&mut ext.y, c.f.at(y, at_row(r)));
                    }
                    if kindm == "violin" {
                        // (The density's tails reach past the data a little.)
                        let (a, b) = ext.y;
                        let d = (b - a) * 0.05;
                        grow(&mut ext.y, a - d);
                        grow(&mut ext.y, b + d);
                    }
                }
            }
            "waterfall" => {
                if let Some(y) = c.col(mk, "y") {
                    let vals: Vec<f64> = (0..nrows).map(|r| c.f.at(y, at_row(r))).collect();
                    let tot: Vec<bool> = c
                        .col(mk, "total")
                        .map_or(Vec::new(), |t| (0..nrows).map(|r| c.f.at(t, at_row(r)) > 0.0).collect());
                    for (a, b) in stats::running(&vals, &tot) {
                        grow(&mut ext.y, a);
                        grow(&mut ext.y, b);
                    }
                }
            }
            _ => {
                if let Some(st) = &stacks[k] {
                    let x = c.col(mk, "x").or(xc);
                    let (a, b) = if band {
                        let (a, b) = sx.shown();
                        (a, b)
                    } else {
                        view_rows(c, x)
                    };
                    let e = if right { &mut ext.y2 } else { &mut ext.y };
                    for i in a..b.min(st.0.len()) {
                        let code = if band { c.order.as_ref().map_or(i, |o| o[i]) } else { i };
                        if code < st.0.len() {
                            grow(e, st.0[code]);
                            grow(e, st.1[code]);
                        }
                    }
                    continue;
                }
                let x = c.col(mk, "x").or(xc);
                let ycols: Vec<usize> =
                    ["y", "y0", "y1", "high", "low", "open", "close"].iter().filter_map(|k| c.col(mk, k)).collect();
                let (a, b) = view_rows(c, x);
                for y in ycols {
                    if rows.is_none() && !band && b - a > 64 {
                        let (lo, _, hi, _, _) = c.f.minmax(y, a, b);
                        let e = if right { &mut ext.y2 } else { &mut ext.y };
                        grow(e, lo);
                        grow(e, hi);
                    } else {
                        for r in a..b {
                            let i = at_row(r);
                            let xv = x.map_or(0.0, |x| c.f.at(x, i));
                            if !band && x.is_some() && (xv < sx.lo() || xv > sx.hi()) && rows.is_some() {
                                continue;
                            }
                            let v = c.f.at(y, i);
                            let e = if right { &mut ext.y2 } else { &mut ext.y };
                            grow(e, v);
                        }
                    }
                }
                if kindm == "fit" {
                    // (Its band reaches past the points.)
                    let e = if right { &mut ext.y2 } else { &mut ext.y };
                    let (lo, hi) = *e;
                    let d = (hi - lo) * 0.1;
                    grow(e, lo - d);
                    grow(e, hi + d);
                }
            }
        }
    }
    let ys = spec.get("y");
    let mut sy = value_scale(ys, ext.y, ext.zero, across, &c.zone);
    let has_right = !matches!(spec.get("y2"), J::Null) || marks.iter().any(|mk| mk.s("axis") == "right");
    let mut sy2 = if has_right { Some(value_scale(spec.get("y2"), ext.y2, ext.zero2, across, &c.zone)) } else { None };
    if let Some(s2) = &mut sy2 {
        // The right axis's ticks fall on the left's grid lines where they can.
        let n = sy.ticks(ticks_for(ys, across)).len();
        if n > 1 && spec.get("y2").get("domain").arr().is_empty() {
            s2.nice(n.saturating_sub(1).max(1));
        }
    }
    sy.r0 = across.0;
    sy.r1 = across.1;

    // ---- axes and grid ----
    if first || panel.is_some() {
        let xt = sx.ticks(if flip && band {
            ((m::abs(along.1 - along.0) / 12.0) as usize).clamp(1, 400)
        } else {
            ticks_for(xs, along)
        });
        let mut items = Vec::new();
        for t in &xt {
            let code = t.v;
            let pos = if band {
                let i = if c.order.is_some() { t.v } else { code };
                sx.mid(i)
            } else {
                sx.map(t.v)
            };
            let v = if band {
                c.order.as_ref().map_or(code, |o| o.get(code as usize).map_or(code, |x| *x as f64))
            } else {
                t.v
            };
            items.extend_from_slice(&[pos, v, t.level as f64]);
        }
        let xaxis = if flip { 1 } else { 0 };
        let unit =
            if kind == Kind::Time { super::scale::time_step(sx.lo(), sx.hi(), ticks_for(xs, along)).0 } else { 0 };
        let of = if band { xc.map_or(u32::MAX, |x| x as u32) } else { u32::MAX };
        c.o.ticks(
            xaxis | ((panel.is_some() as u32) << 4),
            &items,
            if band { 0 } else { sx.decimals(ticks_for(xs, along)) as i32 },
            unit,
            of,
        );
        // (A heat map's rows are its own axis: `heat_mark` says them.)
        let heat = marks.iter().any(|mk| matches!(mk.s("kind"), "heat" | "gantt" | "bullet"));
        let yt = if heat { Vec::new() } else { sy.ticks(ticks_for(ys, across)) };
        let mut items = Vec::new();
        for t in &yt {
            items.extend_from_slice(&[sy.map(t.v), t.v, t.level as f64]);
        }
        let yunit =
            if sy.kind == Kind::Time { super::scale::time_step(sy.lo(), sy.hi(), ticks_for(ys, across)).0 } else { 0 };
        if !heat {
            c.o.ticks(
                if flip { 0 } else { 1 } | ((panel.is_some() as u32) << 4),
                &items,
                sy.decimals(ticks_for(ys, across)) as i32,
                yunit,
                u32::MAX,
            );
        }
        if let Some(s2) = &mut sy2 {
            s2.r0 = across.0;
            s2.r1 = across.1;
            let t2 = s2.ticks(ticks_for(spec.get("y2"), across));
            let mut items = Vec::new();
            for t in &t2 {
                items.extend_from_slice(&[s2.map(t.v), t.v, t.level as f64]);
            }
            c.o.ticks(
                if flip { 3 } else { 2 },
                &items,
                s2.decimals(ticks_for(spec.get("y2"), across)) as i32,
                0,
                u32::MAX,
            );
        }
        let grid = spec.s("grid");
        let mut lines = Vec::new();
        if grid != "none" && grid != "x" && !heat {
            for t in &yt {
                let p = m::round(sy.map(t.v)) + 0.5;
                if flip {
                    lines.extend_from_slice(&[p - 0.5, plot[1], p - 0.5, plot[1] + plot[3]]);
                } else {
                    lines.extend_from_slice(&[plot[0], p - 0.5, plot[0] + plot[2], p - 0.5]);
                }
            }
        }
        if grid == "x" || grid == "both" {
            for t in &xt {
                let p = m::round(if band { sx.mid(t.v) } else { sx.map(t.v) });
                if flip {
                    lines.extend_from_slice(&[plot[0], p + 0.5, plot[0] + plot[2], p + 0.5]);
                } else {
                    lines.extend_from_slice(&[p + 0.5, plot[1], p + 0.5, plot[1] + plot[3]]);
                }
            }
        }
        c.o.lines(out::GRID, 0, &lines, 1.0, 1.0);
    }

    // ---- the marks ----
    let rows = panel_rows;
    c.o.clip(plot[0], plot[1], plot[2], plot[3]);
    let units = bar_units(marks, &groups);
    for (k, mk) in marks.iter().enumerate() {
        let series = series_of(mk);
        let kindm = mk.s("kind");
        if !c.shown(series) && !matches!(kindm, "rule" | "text") {
            continue;
        }
        let right = mk.s("axis") == "right";
        let syk = if right { sy2.as_ref().unwrap_or(&sy).clone() } else { sy.clone() };
        let x = c.col(mk, "x").or(xc);
        match kindm {
            "line" | "area" => line_mark(c, mk, k, &sx, &syk, x, &rows, stacks[k].as_ref(), band, right),
            "bar" | "lollipop" => {
                bar_mark(c, mk, k, &sx, &syk, x, &rows, stacks[k].as_ref(), band, units.get(&k).copied(), right)
            }
            "point" => point_mark(c, mk, k, &sx, &syk, x, &rows, band),
            "rule" => rule_mark(c, mk, k, &sx, &syk, plot),
            "text" => {
                let (px, py) =
                    c.pt(if band { sx.mid(mk.f("x", 0.0)) } else { sx.map(mk.f("x", 0.0)) }, syk.map(mk.f("y", 0.0)));
                c.o.text(
                    out::FG,
                    out::T_NOTE,
                    out::CENTER,
                    out::BOTTOM,
                    12,
                    false,
                    &[px, py - 4.0, mk.f("note", 0.0), 0.0],
                    0,
                    0,
                );
            }
            "band" | "errorbar" | "dumbbell" => range_mark(c, mk, k, &sx, &syk, x, &rows, band),
            #[cfg(any(rare, test))]
            "box" | "violin" => box_mark(c, mk, k, &sx, &syk, x, &rows),
            #[cfg(any(rare, test))]
            "hist" => {
                if let Some((edges, counts)) = &bins[k] {
                    let mut items = Vec::new();
                    for (i, n) in counts.iter().enumerate() {
                        let (a, b) = (sx.map(edges[i]), sx.map(edges[i + 1]));
                        let r = c.rect(a.min(b) + 0.5, m::abs(b - a) - 1.0, syk.map(0.0), syk.map(*n));
                        items.extend_from_slice(&[r[0], r[1], r[2], r[3], f64::NAN]);
                        c.hits.push(Hit::Rect { r, mark: k, series, row: i, v: [edges[i], edges[i + 1], *n, 0.0] });
                    }
                    c.o.rects(series, 2 << 8, &items, 1.0);
                }
            }
            #[cfg(any(rare, test))]
            "candle" | "ohlc" => candle_mark(c, mk, k, &sx, &syk, x, &rows, band),
            #[cfg(any(rare, test))]
            "heat" => heat_mark(c, mk, k, &sx, spec, plot),
            #[cfg(any(rare, test))]
            "waterfall" => waterfall_mark(c, mk, k, &sx, &syk, x, &rows),
            #[cfg(any(rare, test))]
            "fit" => fit_mark(c, mk, k, &sx, &syk, x, &rows),
            #[cfg(any(rare, test))]
            "bullet" => bullet_mark(c, mk, k, &sx, &syk, x, &rows),
            #[cfg(any(rare, test))]
            "gantt" => gantt_mark(c, mk, k, &sx, &syk, plot, &rows),
            _ => {}
        }
    }
    c.o.unclip();
    if first {
        c.o.scale(if flip { 1 } else { 0 }, &sx, drawn.full);
        if !marks.iter().any(|mk| matches!(mk.s("kind"), "heat" | "gantt")) {
            c.o.scale(if flip { 0 } else { 1 }, &sy, (ext.y.0, ext.y.1));
        }
        if let Some(s2) = &sy2 {
            c.o.scale(if flip { 3 } else { 2 }, s2, (ext.y2.0, ext.y2.1));
        }
        drawn.sx = Some(sx);
        drawn.sy = Some(sy);
        drawn.sy2 = sy2;
    }
}

fn max_code(f: &Frame, x: usize) -> u32 {
    let mut n = 0.0f64;
    for i in 0..f.len {
        let v = f.at(x, i);
        if v + 1.0 > n {
            n = v + 1.0;
        }
    }
    n as u32
}

fn least_gap(f: &Frame, x: usize, rows: &Option<Vec<usize>>) -> f64 {
    let mut vs: Vec<f64> = match rows {
        Some(r) => r.iter().map(|i| f.at(x, *i)).collect(),
        None => (0..f.len.min(100_000)).map(|i| f.at(x, i)).collect(),
    };
    vs.retain(|v| !v.is_nan());
    m::sort(&mut vs);
    let mut gap = f64::INFINITY;
    for w in vs.windows(2) {
        let d = w[1] - w[0];
        if d > 0.0 && d < gap {
            gap = d;
        }
    }
    if gap.is_finite() {
        gap
    } else {
        0.0
    }
}

fn ticks_for(axis: &J, range: (f64, f64)) -> usize {
    let n = axis.f("ticks", 0.0);
    if n > 0.0 {
        return n as usize;
    }
    // Categories: as many as could be written, the page thins them by their words' widths.
    if matches!(axis.s("type"), "band" | "point") {
        let px = m::abs(range.1 - range.0);
        return ((px / if range.0 > range.1 || axis.b("down") { 12.0 } else { 6.0 }) as usize).clamp(1, 400);
    }
    let px = m::abs(range.1 - range.0);
    // About one every 50 pixels up the side, 80 along the bottom.
    ((px / if range.0 > range.1 { 50.0 } else { 80.0 }) as usize).clamp(2, 10)
}

fn value_scale(ys: &J, e: (f64, f64), zero: bool, across: (f64, f64), zone: &Zone) -> Scale {
    let kind = Kind::of(ys.s("type"));
    let (mut a, mut b) = e;
    if a.is_nan() {
        (a, b) = (0.0, 1.0);
    }
    if (zero || ys.b("zero")) && kind != Kind::Log {
        a = a.min(0.0);
        b = b.max(0.0);
    }
    if a == b {
        if a == 0.0 {
            b = 1.0;
        } else if a > 0.0 && kind != Kind::Log {
            a = 0.0;
        } else {
            let d = m::abs(a) * 0.1;
            a -= d;
            b += d;
        }
    }
    if let Some((da, db)) = ys.pair("domain") {
        a = if da.is_nan() { a } else { da };
        b = if db.is_nan() { b } else { db };
    }
    if kind == Kind::Log && a <= 0.0 {
        a = (b / 1000.0).max(1e-9);
    }
    let mut s = Scale::new(kind, a, b, across.0, across.1);
    s.zone = if ys.s("type") == "utc" { Zone::utc() } else { zone.clone() };
    if ys.has("exponent") {
        s.k = ys.f("exponent", 0.5);
    }
    if !matches!(ys.get("nice"), J::Bool(false)) && ys.pair("domain").is_none() {
        s.nice(ticks_for(ys, across));
    }
    if let Some((va, vb)) = ys.pair("view") {
        s.d0 = va;
        s.d1 = vb;
    }
    s
}

/// Marks that stack together, by the name they share: (name, the marks).
fn stack_groups(marks: &[J]) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for (k, mk) in marks.iter().enumerate() {
        let key = mk.s("stack");
        if key.is_empty() || !matches!(mk.s("kind"), "bar" | "area" | "line") {
            continue;
        }
        let mut name = String::from(mk.s("axis"));
        name.push(':');
        name.push_str(key);
        match out.iter_mut().find(|g| g.0 == name) {
            Some(g) => g.1.push(k),
            None => out.push((name, vec![k])),
        }
    }
    out
}

/// Bars side by side in a band: each bar mark's slot and how many slots (a stack is one).
fn bar_units(marks: &[J], groups: &[(String, Vec<usize>)]) -> alloc::collections::BTreeMap<usize, (usize, usize)> {
    let mut slot = alloc::collections::BTreeMap::new();
    let mut n = 0;
    let mut seen: Vec<String> = Vec::new();
    for (k, mk) in marks.iter().enumerate() {
        if !matches!(mk.s("kind"), "bar" | "lollipop") {
            continue;
        }
        let g = groups.iter().find(|g| g.1.contains(&k)).map(|g| g.0.clone());
        match g {
            Some(name) => {
                let at = match seen.iter().position(|s| *s == name) {
                    Some(p) => p,
                    None => {
                        seen.push(name);
                        n += 1;
                        n - 1
                    }
                };
                slot.insert(k, (at, 0));
            }
            None => {
                seen.push(String::from(char::from_u32(0xe000 + k as u32).unwrap_or('#')));
                n += 1;
                slot.insert(k, (n - 1, 0));
            }
        }
    }
    for v in slot.values_mut() {
        v.1 = n;
    }
    slot
}

#[allow(clippy::too_many_arguments)]
fn line_mark(
    c: &mut Ctx,
    mk: &J,
    k: usize,
    sx: &Scale,
    sy: &Scale,
    x: Option<usize>,
    rows: &Option<Vec<usize>>,
    st: Option<&(Vec<f64>, Vec<f64>)>,
    band: bool,
    right: bool,
) {
    let series = series_of(mk);
    let Some(yc) = c.col(mk, "y") else { return };
    let area = mk.s("kind") == "area";
    let curve = mk.s("curve");
    let width = mk.f("width", 2.0);
    let dash = mk.f("dash", 0.0) as u32;
    let flip = c.flip;
    // The rows, as places: reduced when there are many more than pixels.
    let (mut top, mut low): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    let mut few = true;
    let place = |c: &Ctx, along: f64, v: f64| -> (f64, f64) { c.pt(along, sy.map(v)) };
    let xpos = |c: &Ctx, i: usize| -> f64 {
        match x {
            Some(x) if band => sx.mid(c.index_of(c.f.at(x, i))),
            Some(x) => sx.map(c.f.at(x, i)),
            None => sx.mid(i as f64),
        }
    };
    let (mut ha, mut hb) = (0, 0);
    match (st, rows) {
        (None, None) if !band && x.is_some() && c.f.rising(x.unwrap()) && !flip => {
            let x = x.unwrap();
            let (a, b) = reduce::rows_in_view(c.f, x, sx);
            (ha, hb) = (a, b);
            let width_px = m::abs(sx.r1 - sx.r0);
            let how = mk.s("reduce");
            if how == "lttb" && (b - a) as f64 > width_px * 2.0 {
                for i in reduce::lttb(c.f, x, yc, a, b, (width_px * 2.0) as usize) {
                    let (px, py) = place(c, sx.map(c.f.at(x, i)), c.f.at(yc, i));
                    top.extend_from_slice(&[px, if c.f.at(yc, i).is_nan() { f64::NAN } else { py }]);
                }
                few = false;
            } else if how == "none" || (b - a) as f64 <= width_px * 4.0 {
                for i in a..b {
                    let v = c.f.at(yc, i);
                    let (px, py) = place(c, sx.map(c.f.at(x, i)), v);
                    top.extend_from_slice(&[px, if v.is_nan() { f64::NAN } else { py }]);
                }
            } else {
                top = reduce::line(c.f, x, yc, a, b, sx, sy);
                few = false;
            }
            if area {
                let base = sy.map(if sy.lo() > 0.0 {
                    sy.lo()
                } else if sy.hi() < 0.0 {
                    sy.hi()
                } else {
                    0.0
                });
                low = top.chunks(2).flat_map(|p| [p[0], if p[1].is_nan() { f64::NAN } else { base }]).collect();
            }
            c.hits.push(Hit::Line { mark: k, series, xc: x, yc, rows: None, a, b, top: None, right });
        }
        _ => {
            // A stack, a panel's rows, or a band axis: row by row (stacks by category or row).
            let n = rows.as_ref().map_or(c.f.len, |r| r.len());
            let mut tops = Vec::new();
            let mut rows_used = Vec::new();
            let (ia, ib) = if band { sx.shown() } else { (0, n) };
            let count = if band && st.is_some() { ib.min(st.unwrap().0.len()) } else { n };
            let start = if band && st.is_some() { ia } else { 0 };
            for r in start..count {
                let (along, hi, lo, row) = if let (true, Some(s)) = (band, st) {
                    let code = c.order.as_ref().map_or(r, |o| o[r]);
                    (sx.mid(r as f64), s.1[code], s.0[code], code)
                } else {
                    let i = rows.as_ref().map_or(r, |rs| rs[r]);
                    let along = xpos(c, i);
                    match st {
                        Some(s) => (along, s.1[r], s.0[r], i),
                        None => {
                            let v = c.f.at(yc, i);
                            let base = if sy.lo() > 0.0 {
                                sy.lo()
                            } else if sy.hi() < 0.0 {
                                sy.hi()
                            } else {
                                0.0
                            };
                            (along, v, if v.is_nan() { f64::NAN } else { base }, i)
                        }
                    }
                };
                let (px, py) = place(c, along, hi);
                let (qx, qy) = place(c, along, lo);
                top.extend_from_slice(&[px, if hi.is_nan() { f64::NAN } else { py }]);
                low.extend_from_slice(&[qx, if lo.is_nan() { f64::NAN } else { qy }]);
                tops.push(hi);
                rows_used.push(row);
            }
            let rs = if rows.is_some() || band { Some(rows_used) } else { None };
            let n2 = tops.len();
            c.hits.push(Hit::Line {
                mark: k,
                series,
                xc: x.unwrap_or(usize::MAX),
                yc,
                rows: rs,
                a: 0,
                b: n2,
                top: if st.is_some() { Some(tops) } else { None },
                right,
            });
            // (A long stack is drawn reduced too: every point is still worked out.)
            few = top.len() / 2 <= (m::abs(sx.r1 - sx.r0) * 4.0) as usize;
        }
    }
    let _ = (ha, hb);
    let smooth = curve == "smooth" && few;
    let step = curve == "step" && few;
    let shaped = |pts: &[f64]| -> (Vec<f64>, bool) {
        if step {
            (stepped(pts, flip), false)
        } else if smooth {
            (monotone(pts, flip), true)
        } else {
            (pts.to_vec(), false)
        }
    };
    let (line, cubic) = shaped(&top);
    if area {
        // The top, then the bottom back: a run between gaps at a time.
        let (bottom, _) = shaped(&low);
        let fill = filled(&line, &bottom, cubic);
        let grad = if mk.b("gradient") { 1 << 16 } else { 0 };
        c.o.path(
            series,
            out::FILL | out::CLOSED | grad | if cubic { out::CUBIC } else { 0 },
            &fill,
            0.0,
            mk.f("opacity", 0.4),
            0.0,
        );
    }
    c.o.path(series, out::STROKE | (dash << 8) | if cubic { out::CUBIC } else { 0 }, &line, width, 0.0, 1.0);
    if mk.b("dots") && few && top.len() / 2 <= 400 {
        let mut items = Vec::new();
        for p in top.chunks(2) {
            if !p[1].is_nan() {
                items.extend_from_slice(&[p[0], p[1], 3.5, f64::NAN]);
            }
        }
        c.o.marks(series, mk.f("shape", series as f64).max(0.0) as u32 % out::SHAPES, 0, &items, 1.0);
    }
    if mk.b("labels") && few && top.len() / 2 <= 200 {
        let mut items = Vec::new();
        let rows_n = top.len() / 2;
        for i in 0..rows_n {
            let (px, py) = (top[2 * i], top[2 * i + 1]);
            if py.is_nan() {
                continue;
            }
            let v = sy.invert(if flip { px } else { py });
            items.extend_from_slice(&[px, py - 8.0, v, 0.0]);
        }
        c.o.text(out::FG, out::T_NUM, out::CENTER, out::BOTTOM, 11, false, &items, 0, mk.f("format", 0.0) as u32);
    }
}

/// The closed outline of an area: each run of the top, and of the bottom back, between gaps.
fn filled(top: &[f64], bottom: &[f64], cubic: bool) -> Vec<f64> {
    let mut out = Vec::new();
    if cubic {
        // (A curve's numbers are its own: the top, a straight drop, the bottom back.)
        let n = top.len();
        if n < 2 || bottom.len() < 2 {
            return out;
        }
        out.extend_from_slice(top);
        let (bx, by) = (bottom[bottom.len() - 2], bottom[bottom.len() - 1]);
        let (tx, ty) = (top[n - 2], top[n - 1]);
        out.extend_from_slice(&[tx, ty, bx, by, bx, by]);
        let back = reverse_cubic(bottom);
        out.extend_from_slice(&back[2..]);
        let (fx, fy) = (top[0], top[1]);
        let (lx, ly) = (back[back.len() - 2], back[back.len() - 1]);
        out.extend_from_slice(&[lx, ly, fx, fy, fx, fy]);
        return out;
    }
    let n = top.len() / 2;
    let mut i = 0;
    while i < n {
        while i < n && (top[2 * i + 1].is_nan() || bottom.get(2 * i + 1).is_none_or(|v| v.is_nan())) {
            i += 1;
        }
        let a = i;
        while i < n && !top[2 * i + 1].is_nan() && !bottom.get(2 * i + 1).is_none_or(|v| v.is_nan()) {
            i += 1;
        }
        if i > a + 1 {
            if !out.is_empty() {
                out.extend_from_slice(&[f64::NAN, f64::NAN]);
            }
            out.extend_from_slice(&top[2 * a..2 * i]);
            for j in (a..i).rev() {
                out.extend_from_slice(&bottom[2 * j..2 * j + 2]);
            }
        }
    }
    out
}

fn reverse_cubic(p: &[f64]) -> Vec<f64> {
    // [p0, (c1 c2 p1), (c1 c2 p2) …] reversed: [pn, (c2 c1 pn-1) …].
    let pieces = (p.len() / 2 - 1) / 3;
    let mut out = Vec::with_capacity(p.len());
    let pt = |i: usize| [p[2 * i], p[2 * i + 1]];
    out.extend_from_slice(&pt(pieces * 3));
    for k in (0..pieces).rev() {
        let b = 1 + k * 3;
        out.extend_from_slice(&pt(b + 1));
        out.extend_from_slice(&pt(b));
        out.extend_from_slice(&pt(b - 1));
    }
    out
}

/// A line that steps half way between its points.
fn stepped(p: &[f64], flip: bool) -> Vec<f64> {
    let n = p.len() / 2;
    let mut out = Vec::new();
    for i in 0..n {
        let (x, y) = (p[2 * i], p[2 * i + 1]);
        if i > 0 {
            let (px, py) = (p[2 * i - 2], p[2 * i - 1]);
            if y.is_nan() || py.is_nan() {
                out.extend_from_slice(&[x, y]);
                continue;
            }
            if flip {
                let mid = (py + y) / 2.0;
                out.extend_from_slice(&[px, mid, x, mid]);
            } else {
                let mid = (px + x) / 2.0;
                out.extend_from_slice(&[mid, py, mid, y]);
            }
        }
        out.extend_from_slice(&[x, y]);
    }
    out
}

/// A curve through the points that never overshoots them (monotone cubic: Fritsch and Carlson,
/// 1980, the tangents of Steffen, 1990): the first point, then each piece's two controls and end.
/// It stops at a gap (NaN): the points before are a curve, and a straight line goes on.
fn monotone(p: &[f64], flip: bool) -> Vec<f64> {
    let n = p.len() / 2;
    if n < 3 || p.iter().any(|v| v.is_nan()) {
        // (A curve with gaps is drawn straight: its numbers would need a break the curve has not.)
        return cubic_lines(p);
    }
    let (xs, ys): (Vec<f64>, Vec<f64>) =
        (0..n).map(|i| if flip { (p[2 * i + 1], p[2 * i]) } else { (p[2 * i], p[2 * i + 1]) }).unzip();
    let mut slope = vec![0.0; n - 1];
    for i in 0..n - 1 {
        let h = xs[i + 1] - xs[i];
        slope[i] = if h != 0.0 { (ys[i + 1] - ys[i]) / h } else { 0.0 };
    }
    let mut t = vec![0.0; n];
    t[0] = slope[0];
    t[n - 1] = slope[n - 2];
    for i in 1..n - 1 {
        let (h0, h1) = (xs[i] - xs[i - 1], xs[i + 1] - xs[i]);
        if slope[i - 1] * slope[i] <= 0.0 || h0 + h1 == 0.0 {
            t[i] = 0.0;
        } else {
            let pp = (slope[i - 1] * h1 + slope[i] * h0) / (h0 + h1);
            let s = if slope[i - 1] > 0.0 { 1.0 } else { -1.0 };
            t[i] = s * (2.0 * m::abs(slope[i - 1])).min(2.0 * m::abs(slope[i])).min(m::abs(pp));
        }
    }
    let put = |out: &mut Vec<f64>, x: f64, y: f64| {
        if flip {
            out.extend_from_slice(&[y, x]);
        } else {
            out.extend_from_slice(&[x, y]);
        }
    };
    let mut out = Vec::with_capacity(n * 6);
    put(&mut out, xs[0], ys[0]);
    for i in 0..n - 1 {
        let h = (xs[i + 1] - xs[i]) / 3.0;
        put(&mut out, xs[i] + h, ys[i] + t[i] * h);
        put(&mut out, xs[i + 1] - h, ys[i + 1] - t[i + 1] * h);
        put(&mut out, xs[i + 1], ys[i + 1]);
    }
    out
}

/// Straight pieces written as curves (for a shape that must be all one kind).
fn cubic_lines(p: &[f64]) -> Vec<f64> {
    let n = p.len() / 2;
    let mut out = Vec::new();
    if n == 0 {
        return out;
    }
    out.extend_from_slice(&p[0..2]);
    for i in 1..n {
        out.extend_from_slice(&p[2 * i - 2..2 * i]);
        out.extend_from_slice(&p[2 * i..2 * i + 2]);
        out.extend_from_slice(&p[2 * i..2 * i + 2]);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn bar_mark(
    c: &mut Ctx,
    mk: &J,
    k: usize,
    sx: &Scale,
    sy: &Scale,
    x: Option<usize>,
    rows: &Option<Vec<usize>>,
    st: Option<&(Vec<f64>, Vec<f64>)>,
    band: bool,
    unit: Option<(usize, usize)>,
    right: bool,
) {
    let series = series_of(mk);
    let Some(yc) = c.col(mk, "y") else { return };
    let lollipop = mk.s("kind") == "lollipop";
    let (slot, slots) = unit.unwrap_or((0, 1));
    let base = if sy.lo() > 0.0 {
        sy.lo()
    } else if sy.hi() < 0.0 {
        sy.hi()
    } else {
        0.0
    };
    let mut items = Vec::new();
    let mut stems = Vec::new();
    let mut heads = Vec::new();
    let mut labels = Vec::new();
    let radius = mk.f("radius", 4.0);
    let _ = right;
    // Each bar: its place along, its width, from and to.
    let (bw, sub) = if band {
        let bw = sx.bar(0.0).1;
        (bw, bw / slots as f64)
    } else {
        (0.0, 0.0)
    };
    let mut put = |c: &mut Ctx, along: f64, w: f64, v0: f64, v1: f64, row: usize, cat: f64| {
        if v1.is_nan() {
            return;
        }
        let (p0, p1) = (sy.map(v0), sy.map(v1));
        if lollipop {
            let mid = along + w / 2.0;
            let (ax, ay) = c.pt(mid, p0);
            let (bx, by) = c.pt(mid, p1);
            stems.extend_from_slice(&[ax, ay, bx, by]);
            heads.extend_from_slice(&[bx, by, 5.0, f64::NAN]);
        } else {
            let r = c.rect(along + 0.5, (w - 1.0).max(0.5), p0, p1);
            items.extend_from_slice(&[r[0], r[1], r[2], r[3], f64::NAN]);
        }
        let r = c.rect(along, w, p0, p1);
        let band =
            if bw > 0.0 { [along - sub * slot as f64, along - sub * slot as f64 + bw] } else { [along, along + w] };
        c.hits.push(Hit::Bar { r, band, mark: k, series, row, v: [v1 - v0, cat, v0, v1] });
        if mk.b("labels") {
            let (lx, ly) = c.pt(along + w / 2.0, p1);
            // (A little off the bar's end, so the number does not touch it.)
            let (lx, ly) = if c.flip { (lx + 5.0, ly) } else { (lx, ly - 2.0) };
            labels.extend_from_slice(&[lx, ly, v1 - v0, w]);
        }
    };
    if band {
        let (a, b) = sx.shown();
        // Narrower than a pixel: each pixel's most, from the bars in it.
        let thin = sub < 1.0 && st.is_none() && rows.is_none();
        if thin {
            let mut col = f64::NEG_INFINITY;
            let mut best: (f64, usize) = (f64::NAN, 0);
            let mut flush = |c: &mut Ctx, col: f64, best: (f64, usize)| {
                if best.0.is_nan() || !col.is_finite() {
                    return;
                }
                let r = c.rect(col, 1.0, sy.map(base), sy.map(best.0));
                items.extend_from_slice(&[r[0], r[1], r[2], r[3], f64::NAN]);
                c.hits.push(Hit::Rect { r, mark: k, series, row: best.1, v: [best.0, best.1 as f64, base, best.0] });
            };
            // (Rows are the categories, in order, when each row is one.)
            let xcol = x.unwrap_or(usize::MAX);
            let direct = x.is_none()
                || (c.order.is_none() && c.f.len == sx.n && (0..c.f.len.min(64)).all(|i| c.f.at(xcol, i) == i as f64));
            for i in a..b {
                let code = c.order.as_ref().map_or(i, |o| o[i]);
                let row = if direct {
                    code
                } else {
                    (0..c.f.len).find(|r| c.f.at(xcol, *r) == code as f64).unwrap_or(usize::MAX)
                };
                if row >= c.f.len {
                    continue;
                }
                let v = c.f.at(yc, row);
                let px = m::floor(sx.map(i as f64 + 0.5));
                if px != col {
                    flush(c, col, best);
                    col = px;
                    best = (f64::NAN, 0);
                }
                if !v.is_nan() && (best.0.is_nan() || m::abs(v - base) > m::abs(best.0 - base)) {
                    best = (v, row);
                }
            }
            flush(c, col, best);
        } else if let Some(s) = st {
            for i in a..b {
                let code = c.order.as_ref().map_or(i, |o| o[i]);
                if code >= s.0.len() {
                    continue;
                }
                let (start, _) = sx.bar(i as f64);
                put(c, start + sub * slot as f64, sub, s.0[code], s.1[code], code, code as f64);
            }
        } else {
            let n = rows.as_ref().map_or(c.f.len, |r| r.len());
            for r in 0..n {
                let i = rows.as_ref().map_or(r, |rs| rs[r]);
                let code = x.map_or(i as f64, |x| c.f.at(x, i));
                let at = c.index_of(code);
                if at.is_nan() || at + 1.0 < sx.lo() || at > sx.hi() {
                    continue;
                }
                let (start, _) = sx.bar(at);
                put(c, start + sub * slot as f64, sub, base, c.f.at(yc, i), i, code);
            }
        }
    } else {
        // A continuous axis: bars as wide as most of the least gap between two.
        let Some(xcol) = x else { return };
        let gap = least_gap(c.f, xcol, rows);
        let w = if gap > 0.0 { m::abs(sx.map(sx.lo() + gap) - sx.map(sx.lo())) * 0.8 } else { 8.0 };
        let sub = w.max(1.0) / slots as f64;
        let n = rows.as_ref().map_or(c.f.len, |r| r.len());
        let (a, b) = if rows.is_none() && c.f.rising(xcol) { reduce::rows_in_view(c.f, xcol, sx) } else { (0, n) };
        for r in a..b {
            let i = rows.as_ref().map_or(r, |rs| rs[r]);
            let along = sx.map(c.f.at(xcol, i)) - w / 2.0 + sub * slot as f64;
            match st {
                Some(s) => put(c, along, sub, s.0[r], s.1[r], i, c.f.at(xcol, i)),
                None => put(c, along, sub, base, c.f.at(yc, i), i, c.f.at(xcol, i)),
            }
        }
    }
    let flags = ((radius.clamp(0.0, 40.0) as u32) << 8) | if st.is_some() { 1 << 20 } else { 0 };
    if mk.s("color") == "sign" {
        // Up or down only (a win-loss sparkline): the up ones the page's "ok", the rest "danger".
        let (mut up, mut down) = (Vec::new(), Vec::new());
        for r in items.chunks(5) {
            let above = if c.flip { r[0] + r[2] > sy.map(base) + 0.5 } else { r[1] < sy.map(base) - 0.5 };
            if above {
                up.extend_from_slice(r)
            } else {
                down.extend_from_slice(r)
            }
        }
        c.o.rects(out::UP, flags, &up, 1.0);
        c.o.rects(out::DOWN, flags, &down, 1.0);
        items.clear();
    }
    c.o.rects(series, flags, &items, mk.f("opacity", 1.0));
    c.o.lines(series, 0, &stems, 2.0, 1.0);
    c.o.marks(series, 0, 0, &heads, 1.0);
    if !labels.is_empty() {
        let flip = c.flip;
        c.o.text(
            out::FG,
            out::T_NUM,
            if flip { out::LEFT } else { out::CENTER },
            if flip { out::MIDDLE } else { out::BOTTOM },
            11,
            false,
            &labels,
            0,
            mk.f("format", 0.0) as u32,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn point_mark(
    c: &mut Ctx,
    mk: &J,
    k: usize,
    sx: &Scale,
    sy: &Scale,
    x: Option<usize>,
    rows: &Option<Vec<usize>>,
    band: bool,
) {
    let series = series_of(mk);
    let (Some(xc), Some(yc)) = (x, c.col(mk, "y")) else { return };
    let size = c.col(mk, "size");
    let by = c.col(mk, "by");
    let shape = mk.f("shape", series as f64).max(0.0) as u32 % out::SHAPES;
    let base_r = mk.f("radius", 3.5);
    // Bubbles: the area follows the value.
    let smax = size.map_or(1.0, |s| {
        let (_, hi) = m::extent((0..c.f.len).map(|i| c.f.at(s, i)));
        if hi > 0.0 {
            hi
        } else {
            1.0
        }
    });
    let radius = |c: &Ctx, i: usize| -> f64 {
        match size {
            Some(s) => {
                let v = c.f.at(s, i);
                if v > 0.0 {
                    2.0 + m::sqrt(v / smax) * mk.f("max", 14.0)
                } else {
                    2.0
                }
            }
            None => base_r,
        }
    };
    let xpos = |c: &Ctx, i: usize| if band { sx.mid(c.index_of(c.f.at(xc, i))) } else { sx.map(c.f.at(xc, i)) };
    let big = rows.is_none() && c.f.len > 5000 && !band;
    if big {
        if c.f.grid.as_ref().is_none_or(|g| g.x != xc || g.y != yc) {
            c.f.grid = Some(Grid::new(c.f, xc, yc));
        }
        let grid = c.f.grid.take().unwrap();
        // How many are in view: drawn each, or as a density.
        let mut count = 0;
        reduce::each_in_view(c.f, &grid, xc, yc, sx, sy, |_, _, _| count += 1);
        if count > 5000 {
            let codes: Vec<Option<(usize, f64)>> = match by {
                Some(b) => (0..c.f.cols[b].cats.max(1)).map(|code| Some((b, code as f64))).collect(),
                None => vec![None],
            };
            for (n, only) in codes.iter().enumerate() {
                let s = series + if by.is_some() { n as i32 } else { 0 };
                if !c.shown(s) {
                    continue;
                }
                let cell = 2.0;
                let (cols, rws, counts, _) = reduce::density(c.f, &grid, xc, yc, sx, sy, cell, *only);
                let rect = [sx.r0.min(sx.r1), sy.r0.min(sy.r1), cols as f64 * cell, rws as f64 * cell];
                c.o.raster(s, rect, cols, rws, &counts, 1);
                c.hits.push(Hit::Scatter { mark: k, series: s, xc, yc, by: *only });
            }
            c.f.grid = Some(grid);
            return;
        }
        let mut items: Vec<Vec<f64>> = vec![Vec::new(); by.map_or(1, |b| c.f.cols[b].cats.max(1) as usize)];
        let mut found = Vec::new();
        reduce::each_in_view(c.f, &grid, xc, yc, sx, sy, |i, _, _| found.push(i));
        for i in found {
            let g = by.map_or(0, |b| c.f.at(b, i).max(0.0) as usize).min(items.len() - 1);
            if !c.shown(series + g as i32) {
                continue;
            }
            let (px, py) = c.pt(xpos(c, i), sy.map(c.f.at(yc, i)));
            let r = radius(c, i);
            items[g].extend_from_slice(&[px, py, r, f64::NAN]);
            c.hits.push(Hit::Point { x: px, y: py, r, mark: k, series: series + g as i32, row: i });
        }
        for (g, it) in items.iter().enumerate() {
            c.o.marks(series + g as i32, (shape + g as u32) % out::SHAPES, 0, it, mk.f("opacity", 0.8));
        }
        c.f.grid = Some(grid);
        return;
    }
    let n = rows.as_ref().map_or(c.f.len, |r| r.len());
    let groups = by.map_or(1, |b| c.f.cols[b].cats.max(1) as usize);
    let mut items: Vec<Vec<f64>> = vec![Vec::new(); groups];
    let mut path: Vec<Vec<f64>> = vec![Vec::new(); groups];
    // Largest first, so a small bubble is not hidden under a large one.
    let mut order: Vec<usize> = (0..n).map(|r| rows.as_ref().map_or(r, |rs| rs[r])).collect();
    if size.is_some() {
        m::order(&mut order, &|i| -radius(c, i));
    }
    for &i in &order {
        let (xv, yv) = (c.f.at(xc, i), c.f.at(yc, i));
        let g = by.map_or(0, |b| c.f.at(b, i).max(0.0) as usize).min(groups - 1);
        if xv.is_nan() || yv.is_nan() || !c.shown(series + g as i32) {
            continue;
        }
        let (px, py) = c.pt(xpos(c, i), sy.map(yv));
        let r = radius(c, i);
        items[g].extend_from_slice(&[px, py, r, f64::NAN]);
        c.hits.push(Hit::Point { x: px, y: py, r, mark: k, series: series + g as i32, row: i });
    }
    if mk.b("connect") {
        for r in 0..n {
            let i = rows.as_ref().map_or(r, |rs| rs[r]);
            let g = by.map_or(0, |b| c.f.at(b, i).max(0.0) as usize).min(groups - 1);
            let (px, py) = c.pt(xpos(c, i), sy.map(c.f.at(yc, i)));
            path[g].extend_from_slice(&[px, py]);
        }
        for (g, p) in path.iter().enumerate() {
            if c.shown(series + g as i32) {
                c.o.path(series + g as i32, out::STROKE, p, 1.5, 0.0, 0.7);
            }
        }
    }
    for (g, it) in items.iter().enumerate() {
        let flags = if size.is_some() { out::STROKE } else { 0 };
        c.o.marks(
            series + g as i32,
            (shape + g as u32) % out::SHAPES,
            flags,
            it,
            mk.f("opacity", if size.is_some() { 0.6 } else { 0.85 }),
        );
    }
}

fn rule_mark(c: &mut Ctx, mk: &J, k: usize, sx: &Scale, sy: &Scale, plot: [f64; 4]) {
    let v = mk.f("value", f64::NAN);
    if v.is_nan() {
        return;
    }
    let vertical = (mk.s("at") == "x") != c.flip;
    let p = if mk.s("at") == "x" {
        if sx.categorical() {
            sx.mid(v)
        } else {
            sx.map(v)
        }
    } else {
        sy.map(v)
    };
    let p = m::round(p) + 0.5;
    let line = if vertical { [p, plot[1], p, plot[1] + plot[3]] } else { [plot[0], p, plot[0] + plot[2], p] };
    let paint = if mk.has("series") { series_of(mk) } else { out::DIM };
    c.o.lines(paint, mk.f("dash", 2.0) as u32, &line, mk.f("width", 1.5), 1.0);
    if mk.has("note") {
        let (x, y, align, base) = if vertical {
            (p + 4.0, plot[1] + 2.0, out::LEFT, out::TOP)
        } else {
            (plot[0] + plot[2] - 4.0, p - 3.0, out::RIGHT, out::BOTTOM)
        };
        c.o.text(paint, out::T_NOTE, align, base, 11, true, &[x, y, mk.f("note", 0.0), 0.0], 0, 0);
    }
    let _ = k;
}

/// A band between two columns (a confidence band), error bars, or a dumbbell.
#[allow(clippy::too_many_arguments)]
fn range_mark(
    c: &mut Ctx,
    mk: &J,
    k: usize,
    sx: &Scale,
    sy: &Scale,
    x: Option<usize>,
    rows: &Option<Vec<usize>>,
    band: bool,
) {
    let series = series_of(mk);
    let (Some(a), Some(b)) = (c.col(mk, "y0"), c.col(mk, "y1")) else { return };
    let mid = c.col(mk, "y");
    let n = rows.as_ref().map_or(c.f.len, |r| r.len());
    let along = |c: &Ctx, i: usize| -> f64 {
        match x {
            Some(x) if band => sx.mid(c.index_of(c.f.at(x, i))),
            Some(x) => sx.map(c.f.at(x, i)),
            None => sx.mid(i as f64),
        }
    };
    let kind = mk.s("kind");
    if kind == "band" {
        let (mut top, mut low) = (Vec::new(), Vec::new());
        for r in 0..n {
            let i = rows.as_ref().map_or(r, |rs| rs[r]);
            let (px, py) = c.pt(along(c, i), sy.map(c.f.at(b, i)));
            let (qx, qy) = c.pt(along(c, i), sy.map(c.f.at(a, i)));
            top.extend_from_slice(&[px, if c.f.at(b, i).is_nan() { f64::NAN } else { py }]);
            low.extend_from_slice(&[qx, if c.f.at(a, i).is_nan() { f64::NAN } else { qy }]);
        }
        let fill = filled(&top, &low, false);
        c.o.path(series, out::FILL | out::CLOSED, &fill, 0.0, mk.f("opacity", 0.18), 0.0);
        return;
    }
    let cap = if band { (sx.bar(0.0).1 * 0.3).clamp(3.0, 12.0) } else { 5.0 };
    let mut lines = Vec::new();
    let mut dots0 = Vec::new();
    let mut dots1 = Vec::new();
    for r in 0..n {
        let i = rows.as_ref().map_or(r, |rs| rs[r]);
        let (v0, v1) = (c.f.at(a, i), c.f.at(b, i));
        if v0.is_nan() || v1.is_nan() {
            continue;
        }
        let p = along(c, i);
        let (x0, y0) = c.pt(p, sy.map(v0));
        let (x1, y1) = c.pt(p, sy.map(v1));
        lines.extend_from_slice(&[x0, y0, x1, y1]);
        if kind == "errorbar" {
            for (cx, cy) in [(x0, y0), (x1, y1)] {
                if c.flip {
                    lines.extend_from_slice(&[cx, cy - cap, cx, cy + cap]);
                } else {
                    lines.extend_from_slice(&[cx - cap, cy, cx + cap, cy]);
                }
            }
            if let Some(mc) = mid {
                let (mx, my) = c.pt(p, sy.map(c.f.at(mc, i)));
                dots0.extend_from_slice(&[mx, my, 3.5, f64::NAN]);
            }
        } else {
            dots0.extend_from_slice(&[x0, y0, 6.0, f64::NAN]);
            dots1.extend_from_slice(&[x1, y1, 6.0, f64::NAN]);
        }
        let r = [x0.min(x1) - cap, y0.min(y1) - cap, m::abs(x1 - x0) + 2.0 * cap, m::abs(y1 - y0) + 2.0 * cap];
        c.hits.push(Hit::Rect {
            r,
            mark: k,
            series,
            row: i,
            v: [v0, v1, mid.map_or(f64::NAN, |mc| c.f.at(mc, i)), 0.0],
        });
    }
    if kind == "errorbar" {
        c.o.lines(series, 0, &lines, 1.5, 1.0);
        c.o.marks(series, 0, 0, &dots0, 1.0);
    } else {
        c.o.lines(out::LINE, 0, &lines, 3.0, 1.0);
        c.o.marks(series, 0, 0, &dots0, 1.0);
        c.o.marks(series + 1, 1, 0, &dots1, 1.0);
    }
}

/// Box plots or violins: one for each category of `x`, from the values in `y`.
#[allow(clippy::too_many_arguments)]
#[cfg(any(rare, test))]
fn box_mark(c: &mut Ctx, mk: &J, k: usize, sx: &Scale, sy: &Scale, x: Option<usize>, rows: &Option<Vec<usize>>) {
    let series = series_of(mk);
    let Some(yc) = c.col(mk, "y") else { return };
    let violin = mk.s("kind") == "violin";
    let groups = x.map_or(1, |x| sx.n.max(c.f.cols[x].cats as usize).max(1));
    let mut vals: Vec<Vec<f64>> = vec![Vec::new(); groups];
    let n = rows.as_ref().map_or(c.f.len, |r| r.len());
    for r in 0..n {
        let i = rows.as_ref().map_or(r, |rs| rs[r]);
        let g = x.map_or(0.0, |x| c.f.at(x, i));
        if g >= 0.0 && (g as usize) < groups {
            vals[g as usize].push(c.f.at(yc, i));
        }
    }
    let (mut boxes, mut lines, mut dots, mut shapes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (g, v) in vals.iter().enumerate() {
        if v.is_empty() {
            continue;
        }
        let at = c.index_of(g as f64);
        let (start, w) = sx.bar(at);
        let midp = start + w / 2.0;
        let b = stats::boxed(v);
        if violin {
            let (places, dens) = stats::density(v, 48, None);
            let most = dens.iter().copied().fold(0.0f64, f64::max);
            if most > 0.0 {
                let mut outline = Vec::new();
                for (p, d) in places.iter().zip(&dens) {
                    let (px, py) = c.pt(midp + d / most * w / 2.0, sy.map(*p));
                    outline.extend_from_slice(&[px, py]);
                }
                for (p, d) in places.iter().zip(&dens).rev() {
                    let (px, py) = c.pt(midp - d / most * w / 2.0, sy.map(*p));
                    outline.extend_from_slice(&[px, py]);
                }
                shapes.push(outline);
            }
            // Inside: the box, thin, and the median as a dot.
            let r = c.rect(midp - 3.0, 6.0, sy.map(b.q1), sy.map(b.q3));
            boxes.extend_from_slice(&[r[0], r[1], r[2], r[3], f64::NAN]);
            let (dx, dy) = c.pt(midp, sy.map(b.median));
            dots.extend_from_slice(&[dx, dy, 3.0, f64::NAN]);
        } else {
            let bw = w * 0.7;
            let r = c.rect(midp - bw / 2.0, bw, sy.map(b.q1), sy.map(b.q3));
            boxes.extend_from_slice(&[r[0], r[1], r[2], r[3], f64::NAN]);
            let (a0, a1) = (c.pt(midp - bw / 2.0, sy.map(b.median)), c.pt(midp + bw / 2.0, sy.map(b.median)));
            lines.extend_from_slice(&[a0.0, a0.1, a1.0, a1.1]);
            for (from, to) in [(b.q1, b.lo), (b.q3, b.hi)] {
                let (p0, p1) = (c.pt(midp, sy.map(from)), c.pt(midp, sy.map(to)));
                lines.extend_from_slice(&[p0.0, p0.1, p1.0, p1.1]);
                let (e0, e1) = (c.pt(midp - bw / 4.0, sy.map(to)), c.pt(midp + bw / 4.0, sy.map(to)));
                lines.extend_from_slice(&[e0.0, e0.1, e1.0, e1.1]);
            }
            for o in &b.outliers {
                let (px, py) = c.pt(midp, sy.map(*o));
                dots.extend_from_slice(&[px, py, 3.0, f64::NAN]);
            }
        }
        let r = c.rect(start, w, sy.map(b.lo.min(b.q1)), sy.map(b.hi.max(b.q3)));
        c.hits.push(Hit::Rect { r, mark: k, series, row: g, v: [b.q1, b.median, b.q3, b.n as f64] });
        // (The whiskers and the mean, for the tooltip.)
        c.hits.push(Hit::Rect {
            r: [0.0; 4],
            mark: k,
            series,
            row: g,
            v: [b.lo, b.hi, b.mean, b.outliers.len() as f64],
        });
    }
    for s in &shapes {
        c.o.path(series, out::FILL | out::STROKE | out::CLOSED, s, 1.0, 0.35, 1.0);
    }
    c.o.rects(series, if violin { 0 } else { 2 << 8 }, &boxes, if violin { 1.0 } else { 0.25 });
    if !violin {
        c.o.rects(series, (2 << 8) | out::STROKE, &boxes, 1.0);
    }
    c.o.lines(series, 0, &lines, 1.5, 1.0);
    c.o.marks(if violin { out::BG } else { series }, 0, if violin { 0 } else { out::STROKE }, &dots, 1.0);
}

/// Candles (a body from open to close, a wick from low to high) or open-high-low-close ticks.
#[allow(clippy::too_many_arguments)]
#[cfg(any(rare, test))]
fn candle_mark(
    c: &mut Ctx,
    mk: &J,
    k: usize,
    sx: &Scale,
    sy: &Scale,
    x: Option<usize>,
    rows: &Option<Vec<usize>>,
    band: bool,
) {
    let (Some(o), Some(h), Some(l), Some(cl)) =
        (c.col(mk, "open"), c.col(mk, "high"), c.col(mk, "low"), c.col(mk, "close"))
    else {
        return;
    };
    let Some(xc) = x else { return };
    let ohlc = mk.s("kind") == "ohlc";
    let n = rows.as_ref().map_or(c.f.len, |r| r.len());
    let w = if band {
        sx.bar(0.0).1
    } else {
        let gap = least_gap(c.f, xc, rows);
        if gap > 0.0 {
            m::abs(sx.map(sx.lo() + gap) - sx.map(sx.lo())) * 0.7
        } else {
            6.0
        }
    }
    .max(1.0);
    let (a, b) = if rows.is_none() && !band && c.f.rising(xc) { reduce::rows_in_view(c.f, xc, sx) } else { (0, n) };
    let (mut up_r, mut down_r, mut up_l, mut down_l) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for r in a..b {
        let i = rows.as_ref().map_or(r, |rs| rs[r]);
        let (ov, hv, lv, cv) = (c.f.at(o, i), c.f.at(h, i), c.f.at(l, i), c.f.at(cl, i));
        if ov.is_nan() || cv.is_nan() {
            continue;
        }
        let mid = if band { sx.mid(c.index_of(c.f.at(xc, i))) } else { sx.map(c.f.at(xc, i)) };
        let rising = cv >= ov;
        let (rects, lines) = if rising { (&mut up_r, &mut up_l) } else { (&mut down_r, &mut down_l) };
        let px = m::round(mid) + 0.5;
        lines.extend_from_slice(&[px, sy.map(hv), px, sy.map(lv)]);
        if ohlc {
            lines.extend_from_slice(&[
                px - w / 2.0,
                sy.map(ov),
                px,
                sy.map(ov),
                px,
                sy.map(cv),
                px + w / 2.0,
                sy.map(cv),
            ]);
        } else {
            let (p0, p1) = (sy.map(ov), sy.map(cv));
            let top = p0.min(p1);
            let hgt = m::abs(p1 - p0).max(1.0);
            rects.extend_from_slice(&[mid - w / 2.0, top, w, hgt, f64::NAN]);
        }
        c.hits.push(Hit::Rect {
            r: [mid - w / 2.0, sy.map(hv).min(sy.map(lv)), w, m::abs(sy.map(hv) - sy.map(lv))],
            mark: k,
            series: if rising { 0 } else { 1 },
            row: i,
            v: [ov, hv, lv, cv],
        });
    }
    c.o.lines(out::UP, 0, &up_l, 1.0, 1.0);
    c.o.lines(out::DOWN, 0, &down_l, 1.0, 1.0);
    c.o.rects(out::UP, 0, &up_r, 1.0);
    c.o.rects(out::DOWN, 0, &down_r, 1.0);
}

/// A heat map: x and y are categories (codes), `value` is coloured along the ramp. Drawn from
/// the grid whose cells are nearest a pixel; cells big enough are drawn apart, with their values.
#[cfg(any(rare, test))]
fn heat_mark(c: &mut Ctx, mk: &J, k: usize, sx: &Scale, spec: &J, plot: [f64; 4]) {
    let (Some(xc), Some(yc), Some(vc)) = (c.col(mk, "x"), c.col(mk, "y"), c.col(mk, "value")) else { return };
    if c.f.heat.is_none() {
        c.f.heat = Some(Heat::new(c.f, xc, yc, vc));
    }
    let h = c.f.heat.take().unwrap();
    let ys = spec.get("y");
    let ny = h.ny;
    // Rows from the top: category 0 first.
    let mut sy = Scale::band(ny, plot[1], plot[1] + plot[3], 0.0, 0.0);
    if let Some((a, b)) = ys.pair("view") {
        sy.d0 = a;
        sy.d1 = b;
    }
    let mut sxh = sx.clone();
    sxh.inner = 0.0;
    if let Some((a, b)) = spec.get("x").pair("view") {
        sxh.d0 = a;
        sxh.d1 = b;
    } else {
        sxh.d0 = 0.0;
        sxh.d1 = h.nx as f64;
    }
    let (lo, hi) = match mk.pair("domain") {
        Some(d) => d,
        None => (h.lo, h.hi),
    };
    let diverge = mk.s("ramp") == "diverge";
    let t = |v: f64| if v.is_nan() || hi == lo { f64::NAN } else { m::clamp((v - lo) / (hi - lo), 0.0, 1.0) };
    let (level, c0, r0, cols, rows, rect) = reduce::heat_view(&h, &sxh, &sy);
    let cell = rect[2] / cols.max(1) as f64;
    let (lx, _ly, lv, _) = &h.levels[level];
    let paint = if diverge { out::DIVERGE } else { out::RAMP };
    if level == 0 && cell >= 12.0 && cols * rows <= 4000 {
        let mut items = Vec::new();
        let mut labels = Vec::new();
        let ch = rect[3] / rows.max(1) as f64;
        for r in 0..rows {
            for col in 0..cols {
                let v = lv[(r0 + r) * lx + c0 + col];
                if v.is_nan() {
                    continue;
                }
                let x = rect[0] + col as f64 * cell;
                let y = rect[1] + r as f64 * ch;
                items.extend_from_slice(&[x + 0.5, y + 0.5, cell - 1.0, ch - 1.0, t(v)]);
                if mk.b("labels") && cell >= 32.0 && ch >= 16.0 {
                    labels.extend_from_slice(&[x + cell / 2.0, y + ch / 2.0, v, cell - 4.0]);
                }
            }
        }
        c.o.rects(paint, 2 << 8, &items, 1.0);
        c.o.text(out::FG, out::T_NUM, out::CENTER, out::MIDDLE, 11, false, &labels, 0, mk.f("format", 0.0) as u32);
    } else {
        let mut vals = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            for col in 0..cols {
                vals.push(t(lv[(r0 + r) * lx + c0 + col]));
            }
        }
        c.o.raster(paint, rect, cols, rows, &vals, 0);
    }
    c.f.heat = Some(h);
    // The y axis is the heat map's own (rows from the top).
    let yt = sy.ticks(((plot[3] / 20.0) as usize).clamp(2, 40));
    let items: Vec<f64> = yt.iter().flat_map(|t| [sy.mid(t.v), t.v, 0.0]).collect();
    c.o.ticks(1, &items, 0, 0, yc as u32);
    c.o.scale(1, &sy, (0.0, ny as f64));
    c.hits.push(Hit::Rect { r: plot, mark: k, series: -1, row: usize::MAX, v: [sxh.d0, sxh.d1, sy.d0, sy.d1] });
}

#[allow(clippy::too_many_arguments)]
#[cfg(any(rare, test))]
fn waterfall_mark(c: &mut Ctx, mk: &J, k: usize, sx: &Scale, sy: &Scale, x: Option<usize>, rows: &Option<Vec<usize>>) {
    let Some(yc) = c.col(mk, "y") else { return };
    let n = rows.as_ref().map_or(c.f.len, |r| r.len());
    let idx: Vec<usize> = (0..n).map(|r| rows.as_ref().map_or(r, |rs| rs[r])).collect();
    let vals: Vec<f64> = idx.iter().map(|i| c.f.at(yc, *i)).collect();
    let tot: Vec<bool> = c.col(mk, "total").map_or(Vec::new(), |t| idx.iter().map(|i| c.f.at(t, *i) > 0.0).collect());
    let steps = stats::running(&vals, &tot);
    let (mut up, mut down, mut total, mut links, mut labels) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut last: Option<(f64, f64)> = None;
    for (r, (a, b)) in steps.iter().enumerate() {
        let code = x.map_or(r as f64, |x| c.f.at(x, idx[r]));
        let at = c.index_of(code);
        if at.is_nan() {
            continue;
        }
        let (start, w) = sx.bar(at);
        let rr = c.rect(start, w, sy.map(*a), sy.map(*b));
        let item = [rr[0], rr[1], rr[2], rr[3].max(1.0), f64::NAN];
        if tot.get(r).copied().unwrap_or(false) {
            total.extend_from_slice(&item);
        } else if b >= a {
            up.extend_from_slice(&item);
        } else {
            down.extend_from_slice(&item);
        }
        if let Some((end, y)) = last {
            let (p0, p1) = (c.pt(end, y), c.pt(start, y));
            links.extend_from_slice(&[p0.0, p0.1, p1.0, p1.1]);
        }
        last = Some((start + w, sy.map(*b)));
        let (lx, ly) = c.pt(start + w / 2.0, sy.map(a.max(*b)));
        labels.extend_from_slice(&[lx, ly, b - a, w]);
        c.hits.push(Hit::Rect { r: rr, mark: k, series: 0, row: idx[r], v: [b - a, code, *a, *b] });
    }
    c.o.rects(out::UP, 2 << 8, &up, 1.0);
    c.o.rects(out::DOWN, 2 << 8, &down, 1.0);
    c.o.rects(out::ACCENT, 2 << 8, &total, 1.0);
    c.o.lines(out::DIM, 2, &links, 1.0, 1.0);
    if mk.b("labels") {
        c.o.text(out::FG, out::T_NUM, out::CENTER, out::BOTTOM, 11, false, &labels, 0, mk.f("format", 0.0) as u32);
    }
}

/// A fitted line through a scatter's points, and its band.
#[allow(clippy::too_many_arguments)]
#[cfg(any(rare, test))]
fn fit_mark(c: &mut Ctx, mk: &J, k: usize, sx: &Scale, sy: &Scale, x: Option<usize>, rows: &Option<Vec<usize>>) {
    let series = series_of(mk);
    let (Some(xc), Some(yc)) = (x, c.col(mk, "y")) else { return };
    let n = rows.as_ref().map_or(c.f.len, |r| r.len());
    let xs: Vec<f64> = (0..n).map(|r| c.f.at(xc, rows.as_ref().map_or(r, |rs| rs[r]))).collect();
    let ys: Vec<f64> = (0..n).map(|r| c.f.at(yc, rows.as_ref().map_or(r, |rs| rs[r]))).collect();
    let (places, fit, low, high) = if mk.s("method") == "loess" {
        stats::loess(&xs, &ys, mk.f("span", 0.5), 64)
    } else if let Some((_, _, p, f, l, h)) = stats::linear_fit(&xs, &ys, 32) {
        (p, f, l, h)
    } else {
        return;
    };
    let mut line = Vec::new();
    let mut top = Vec::new();
    let mut bot = Vec::new();
    for i in 0..places.len() {
        let px = sx.map(places[i]);
        let a = c.pt(px, sy.map(fit[i]));
        let b = c.pt(px, sy.map(high[i]));
        let d = c.pt(px, sy.map(low[i]));
        line.extend_from_slice(&[a.0, a.1]);
        top.extend_from_slice(&[b.0, b.1]);
        bot.extend_from_slice(&[d.0, d.1]);
    }
    if !mk.b("noband") {
        c.o.path(series, out::FILL | out::CLOSED, &filled(&top, &bot, false), 0.0, 0.15, 0.0);
    }
    c.o.path(series, out::STROKE, &line, 2.0, 0.0, 1.0);
    let _ = k;
}

/// Bullets: a bar for the value over shaded ranges, a tick at the target. Each row is on a scale
/// of its own (its ranges, value and target), from zero: the measures of a bullet chart are rarely
/// in one unit. The value is written at the bar's end.
#[allow(clippy::too_many_arguments)]
#[cfg(any(rare, test))]
fn bullet_mark(c: &mut Ctx, mk: &J, k: usize, sx: &Scale, sy: &Scale, x: Option<usize>, rows: &Option<Vec<usize>>) {
    let Some(vc) = c.col(mk, "value") else { return };
    let target = c.col(mk, "target");
    let ranges: Vec<usize> = mk.a("ranges").iter().filter_map(|r| c.f.col(r.str())).collect();
    let n = rows.as_ref().map_or(c.f.len, |r| r.len());
    let (mut back, mut bars, mut ticks, mut labels) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (a0, a1) = (sy.r0, sy.r1);
    for r in 0..n {
        let i = rows.as_ref().map_or(r, |rs| rs[r]);
        let code = x.map_or(r as f64, |x| c.f.at(x, i));
        let at = c.index_of(code);
        let (start, w) = sx.bar(at);
        let v = c.f.at(vc, i);
        let tv = target.map_or(f64::NAN, |t| c.f.at(t, i));
        let mut rs: Vec<f64> = ranges.iter().map(|rc| c.f.at(*rc, i)).filter(|v| !v.is_nan()).collect();
        let most = rs.iter().copied().fold(v.max(if tv.is_nan() { 0.0 } else { tv }), f64::max);
        let mut own = Scale::new(Kind::Linear, 0.0, if most > 0.0 { most } else { 1.0 }, a0, a1);
        own.nice(4);
        // (Room at the end for the value's words.)
        own.r1 = a0 + (a1 - a0) * 0.88;
        m::sort(&mut rs);
        rs.reverse();
        for (j, rv) in rs.iter().enumerate() {
            let rr = c.rect(start, w, own.map(0.0), own.map(*rv));
            back.extend_from_slice(&[rr[0], rr[1], rr[2], rr[3], 0.15 + 0.2 * j as f64 / rs.len().max(1) as f64]);
        }
        let rr = c.rect(start + w * 0.35, w * 0.3, own.map(0.0), own.map(v));
        bars.extend_from_slice(&[rr[0], rr[1], rr[2], rr[3], f64::NAN]);
        if !tv.is_nan() {
            let (a, b) = (c.pt(start + w * 0.15, own.map(tv)), c.pt(start + w * 0.85, own.map(tv)));
            ticks.extend_from_slice(&[a.0, a.1, b.0, b.1]);
        }
        let end = own.map(rs.first().copied().unwrap_or(v).max(v)).max(own.map(v));
        let (lx, ly) = c.pt(start + w / 2.0, end + 6.0);
        labels.extend_from_slice(&[lx, ly, v, 0.0]);
        c.hits.push(Hit::Rect {
            r: c.rect(start, w, own.map(0.0), own.map(v)),
            mark: k,
            series: 0,
            row: i,
            v: [v, tv, code, 0.0],
        });
    }
    c.o.rects(out::RAMP, 0, &back, 1.0);
    c.o.rects(series_of(mk), 0, &bars, 1.0);
    c.o.lines(out::FG, 0, &ticks, 3.0, 1.0);
    c.o.text(out::FG, out::T_NUM, out::LEFT, out::MIDDLE, 12, true, &labels, 0, mk.f("format", 0.0) as u32);
}

/// A timeline: each row a bar from `x` to `x1` in its lane (`y`, a category), or in the first
/// lane free when it starts.
#[cfg(any(rare, test))]
fn gantt_mark(c: &mut Ctx, mk: &J, k: usize, sx: &Scale, sy: &Scale, plot: [f64; 4], rows: &Option<Vec<usize>>) {
    let (Some(xc), Some(ec)) = (c.col(mk, "x"), c.col(mk, "x1")) else { return };
    let lane_col = c.col(mk, "y");
    let label = c.col(mk, "name");
    let by = c.col(mk, "by");
    let n = rows.as_ref().map_or(c.f.len, |r| r.len());
    let idx: Vec<usize> = (0..n).map(|r| rows.as_ref().map_or(r, |rs| rs[r])).collect();
    let starts: Vec<f64> = idx.iter().map(|i| c.f.at(xc, *i)).collect();
    let ends: Vec<f64> = idx.iter().map(|i| c.f.at(ec, *i)).collect();
    let (lanes, count) = match lane_col {
        Some(l) => {
            let ls: Vec<usize> = idx.iter().map(|i| c.f.at(l, *i).max(0.0) as usize).collect();
            let count = c.f.cols[l].cats.max(ls.iter().copied().max().map_or(0, |v| v as u32 + 1)) as usize;
            (ls, count)
        }
        None => layout::lanes(&starts, &ends),
    };
    let lane = Scale::band(count.max(1), plot[1], plot[1] + plot[3], 0.25, 0.1);
    let _ = sy;
    let mut by_series: Vec<Vec<f64>> = Vec::new();
    let mut labels = Vec::new();
    for (r, &i) in idx.iter().enumerate() {
        if starts[r].is_nan() || ends[r].is_nan() {
            continue;
        }
        let s = by.map_or(0, |b| c.f.at(b, i).max(0.0) as usize);
        if by_series.len() <= s {
            by_series.resize(s + 1, Vec::new());
        }
        let (y, h) = lane.bar(lanes[r] as f64);
        let (x0, x1) = (sx.map(starts[r]), sx.map(ends[r]));
        let rr = [x0.min(x1), y, m::abs(x1 - x0).max(2.0), h];
        by_series[s].extend_from_slice(&[rr[0], rr[1], rr[2], rr[3], f64::NAN]);
        if let Some(lc) = label {
            labels.extend_from_slice(&[rr[0] + 6.0, y + h / 2.0, c.f.at(lc, i), rr[2] - 10.0]);
        }
        c.hits.push(Hit::Rect {
            r: rr,
            mark: k,
            series: s as i32,
            row: i,
            v: [starts[r], ends[r], lanes[r] as f64, 0.0],
        });
    }
    for (s, items) in by_series.iter().enumerate() {
        c.o.rects(series_of(mk) + s as i32, 4 << 8, items, 0.9);
    }
    if let Some(lc) = label {
        c.o.text(out::BG, out::T_CAT, out::LEFT, out::MIDDLE, 11, true, &labels, lc as u32, 0);
    }
    if lane_col.is_some() {
        let items: Vec<f64> = (0..count).flat_map(|i| [lane.mid(i as f64), i as f64, 0.0]).collect();
        c.o.ticks(1, &items, 0, 0, lane_col.unwrap() as u32);
    }
}

// ---------------------------------------------------------------------------------------------
// Round charts and others.

#[cfg(any(rare, test))]
fn square(plot: [f64; 4]) -> (f64, f64, f64) {
    let r = plot[2].min(plot[3]) / 2.0;
    (plot[0] + plot[2] / 2.0, plot[1] + plot[3] / 2.0, r)
}

/// A pie (or donut), or a polar area chart: one slice a row of `value`, named by `name`.
#[cfg(any(rare, test))]
fn pie(c: &mut Ctx, spec: &J, plot: [f64; 4], polar: bool) {
    let mk = spec.a("marks").first().cloned().unwrap_or(J::Null);
    let Some(vc) = c.col(&mk, "value") else { return };
    let (cx, cy, r) = square(plot);
    let n = c.f.len;
    let vals: Vec<f64> = (0..n).map(|i| if c.shown(i as i32) { c.f.at(vc, i) } else { 0.0 }).collect();
    let inner = mk.f("inner", 0.0) * r;
    let start = mk.f("start", 0.0) * PI / 180.0;
    let end = mk.f("end", 360.0) * PI / 180.0;
    let pad = if n > 1 { mk.f("pad", 0.6) * PI / 180.0 } else { 0.0 };
    let mut items = Vec::new();
    let mut labels = Vec::new();
    let most = vals.iter().copied().fold(0.0f64, f64::max);
    let total: f64 = vals.iter().filter(|v| **v > 0.0).sum();
    let angles: Vec<(f64, f64)> = if polar {
        let shown: Vec<usize> = (0..n).filter(|i| vals[*i] > 0.0 || c.shown(*i as i32)).collect();
        let step = (end - start) / shown.len().max(1) as f64;
        let mut a = vec![(start, start); n];
        for (k, i) in shown.iter().enumerate() {
            a[*i] = (start + k as f64 * step, start + (k + 1) as f64 * step);
        }
        a
    } else {
        layout::pie(&vals, start, end, mk.b("sort"))
    };
    for i in 0..n {
        let (a0, a1) = angles[i];
        let v = vals[i];
        if a1 <= a0 || (polar && !(v > 0.0)) {
            continue;
        }
        let ro = if polar && most > 0.0 { inner + (r - inner) * m::sqrt(v / most) } else { r };
        items.extend_from_slice(&[cx, cy, inner, ro, a0, a1, i as f64]);
        c.hits.push(Hit::Arc { c: [cx, cy, inner, ro, a0, a1], mark: 0, series: i as i32, row: i, v });
        if (mk.b("labels") || !mk.s("labels").is_empty()) && (a1 - a0) > 0.3 {
            let (lx, ly) = layout::polar(cx, cy, (inner + ro) / 2.0, (a0 + a1) / 2.0);
            let room = ((a1 - a0) * (inner + ro) / 2.0).min(ro - inner);
            let shown = if mk.s("labels") == "percent" { v / total } else { v };
            labels.extend_from_slice(&[lx, ly, shown, room]);
        }
    }
    c.o.arcs(out::BY, 0, &items, 1.0, pad);
    let kind = if mk.s("labels") == "percent" { out::T_PCT } else { out::T_NUM };
    c.o.text(out::BG, kind, out::CENTER, out::MIDDLE, 12, true, &labels, 0, mk.f("format", 0.0) as u32);
    if polar {
        // Rings at a few values, under the slices.
        let mut s = Scale::new(Kind::Linear, 0.0, most.max(1.0), 0.0, 1.0);
        s.nice(4);
        let _ = s;
    }
}

/// A ring a row, the outermost first, as long as its value is of `max` (the largest, unsaid).
#[cfg(any(rare, test))]
fn radial(c: &mut Ctx, spec: &J, plot: [f64; 4]) {
    let mk = spec.a("marks").first().cloned().unwrap_or(J::Null);
    let Some(vc) = c.col(&mk, "value") else { return };
    let (cx, cy, r) = square(plot);
    let n = c.f.len;
    let inner = mk.f("inner", 0.3) * r;
    let full = mk.get("max").num().unwrap_or_else(|| (0..n).map(|i| c.f.at(vc, i)).fold(0.0f64, f64::max).max(1e-12));
    let band = (r - inner) / n.max(1) as f64;
    let (mut track, mut items) = (Vec::new(), Vec::new());
    for i in 0..n {
        let r1 = r - band * i as f64 - band * 0.1;
        let r0 = r1 - band * 0.8;
        if !mk.has("track") || mk.b("track") {
            track.extend_from_slice(&[cx, cy, r0, r1, 0.0, 2.0 * PI - 1e-6, f64::NAN]);
        }
        let v = c.f.at(vc, i);
        if c.shown(i as i32) && v > 0.0 {
            let a1 = (v / full).min(1.0) * 2.0 * PI;
            items.extend_from_slice(&[cx, cy, r0, r1, 0.0, a1, i as f64]);
        }
        c.hits.push(Hit::Arc { c: [cx, cy, r0, r1, 0.0, 2.0 * PI], mark: 0, series: i as i32, row: i, v });
    }
    c.o.arcs(out::TRACK, 0, &track, 1.0, 0.0);
    c.o.arcs(out::BY, 1 << 8, &items, 1.0, 0.0);
}

/// A gauge: one value along an arc from `min` to `max`, with bands of colour if given.
#[cfg(any(rare, test))]
fn gauge(c: &mut Ctx, spec: &J, plot: [f64; 4]) {
    let mk = spec.a("marks").first().cloned().unwrap_or(J::Null);
    let v = match c.col(&mk, "value") {
        Some(vc) if c.f.len > 0 => c.f.at(vc, 0),
        _ => mk.f("v", 0.0),
    };
    let (lo, hi) = (mk.f("min", 0.0), mk.f("max", 100.0));
    let sweep = mk.f("sweep", 240.0) * PI / 180.0;
    let start = -sweep / 2.0;
    // The arc's middle sits a little low, so a half circle fills the box.
    let r = (plot[2] / 2.0).min((plot[3] - 24.0).max(10.0) / (1.0 + m::cos(PI - sweep / 2.0).max(0.0)));
    let cx = plot[0] + plot[2] / 2.0;
    let cy = plot[1] + r + 2.0;
    let thick = r * mk.f("thickness", 0.18);
    let t = m::clamp((v - lo) / (hi - lo).max(1e-12), 0.0, 1.0);
    c.o.arcs(out::TRACK, 0, &[cx, cy, r - thick, r, start, start + sweep, f64::NAN], 1.0, 0.0);
    let bands = mk.nums("bands");
    if !bands.is_empty() {
        let mut items = Vec::new();
        let mut from = lo;
        for (i, b) in bands.iter().enumerate() {
            let (a0, a1) = ((from - lo) / (hi - lo), (b - lo) / (hi - lo));
            items.extend_from_slice(&[
                cx,
                cy,
                r + 3.0,
                r + 7.0,
                start + sweep * a0,
                start + sweep * a1.min(1.0),
                i as f64,
            ]);
            from = *b;
        }
        c.o.arcs(out::BY, 0, &items, 0.6, 0.0);
    }
    c.o.arcs(series_of(&mk), 1 << 8, &[cx, cy, r - thick, r, start, start + sweep * t, f64::NAN], 1.0, 0.0);
    c.o.text(
        out::FG,
        out::T_NUM,
        out::CENTER,
        out::MIDDLE,
        28,
        true,
        &[cx, cy - r * 0.08, v, r * 1.4],
        0,
        mk.f("format", 0.0) as u32,
    );
    let (ax, ay) = layout::polar(cx, cy, r - thick / 2.0, start);
    let (bx, by) = layout::polar(cx, cy, r - thick / 2.0, start + sweep);
    c.o.text(
        out::DIM,
        out::T_NUM,
        out::CENTER,
        out::TOP,
        11,
        false,
        &[ax, ay + thick / 2.0 + 4.0, lo, 0.0, bx, by + thick / 2.0 + 4.0, hi, 0.0],
        0,
        mk.f("format", 0.0) as u32,
    );
    c.hits.push(Hit::Arc { c: [cx, cy, r - thick, r, start, start + sweep], mark: 0, series: 0, row: 0, v });
}

/// A radar: a spoke a row (named by `x`), a shape a mark (its `y`).
#[cfg(any(rare, test))]
fn radar(c: &mut Ctx, spec: &J, plot: [f64; 4]) {
    let marks = spec.a("marks");
    let xc = match spec.get("x").get("col") {
        J::Str(s) => c.f.col(s),
        _ => None,
    };
    let (cx, cy, r) = square(plot);
    let r = r * 0.78;
    let n = c.f.len;
    let mut most: f64 = 0.0;
    for mk in marks {
        if let Some(y) = c.col(mk, "y") {
            for i in 0..n {
                most = most.max(c.f.at(y, i));
            }
        }
    }
    let mut s = Scale::new(Kind::Linear, 0.0, if most > 0.0 { most } else { 1.0 }, 0.0, r);
    s.nice(4);
    let rings = s.ticks(4);
    let round = spec.s("grid") == "circle";
    let mut grid = Vec::new();
    for t in rings.iter().skip(1) {
        let rr = s.map(t.v);
        let mut ring = Vec::new();
        let sides = if round { 64 } else { n };
        for k in 0..=sides {
            let (x, y) = layout::polar(cx, cy, rr, layout::spoke(k % sides.max(1), sides.max(1)));
            ring.extend_from_slice(&[x, y]);
        }
        grid.push(ring);
    }
    for ring in &grid {
        c.o.path(out::GRID, out::STROKE, ring, 1.0, 0.0, 1.0);
    }
    let mut spokes = Vec::new();
    let mut labels = Vec::new();
    for k in 0..n {
        let a = layout::spoke(k, n);
        let (x, y) = layout::polar(cx, cy, r, a);
        spokes.extend_from_slice(&[cx, cy, x, y]);
        let (lx, ly) = layout::polar(cx, cy, r + 14.0, a);
        labels.extend_from_slice(&[lx, ly, xc.map_or(k as f64, |x| c.f.at(x, k)), 0.0]);
    }
    c.o.lines(out::GRID, 0, &spokes, 1.0, 1.0);
    c.o.text(out::DIM, out::T_CAT, out::CENTER, out::MIDDLE, 12, false, &labels, xc.map_or(u32::MAX, |x| x as u32), 0);
    for (mi, mk) in marks.iter().enumerate() {
        let series = series_of(mk);
        let Some(y) = c.col(mk, "y") else { continue };
        if !c.shown(series) {
            continue;
        }
        let mut shape = Vec::new();
        let mut dots = Vec::new();
        for k in 0..n {
            let v = c.f.at(y, k);
            let (x, py) = layout::polar(cx, cy, s.map(if v.is_nan() { 0.0 } else { v }), layout::spoke(k, n));
            shape.extend_from_slice(&[x, py]);
            dots.extend_from_slice(&[x, py, 3.0, f64::NAN]);
            c.hits.push(Hit::Point { x, y: py, r: 4.0, mark: mi, series, row: k });
        }
        c.o.path(series, out::FILL | out::STROKE | out::CLOSED, &shape, 1.5, mk.f("opacity", 0.3), 1.0);
        if mk.b("dots") {
            c.o.marks(series, series as u32 % out::SHAPES, 0, &dots, 1.0);
        }
    }
    // The ring values along the first spoke.
    let items: Vec<f64> = rings.iter().skip(1).flat_map(|t| [s.map(t.v), t.v, 0.0]).collect();
    c.o.ticks(5, &items, s.decimals(4) as i32, 0, u32::MAX);
}

/// A funnel: a stage a row, as wide as its value is of the first's, narrowing to the next.
#[cfg(any(rare, test))]
fn funnel(c: &mut Ctx, spec: &J, plot: [f64; 4]) {
    let mk = spec.a("marks").first().cloned().unwrap_or(J::Null);
    let Some(vc) = c.col(&mk, "value") else { return };
    let name = c.col(&mk, "name");
    let n = c.f.len;
    let vals: Vec<f64> = (0..n).map(|i| c.f.at(vc, i)).collect();
    let shares = layout::funnel(&vals);
    let gap = 2.0;
    let h = (plot[3] - gap * (n as f64 - 1.0).max(0.0)) / n.max(1) as f64;
    let cx = plot[0] + plot[2] / 2.0;
    let mut labels = Vec::new();
    let mut names = Vec::new();
    let first = vals.first().copied().unwrap_or(0.0);
    for i in 0..n {
        let (t, b) = shares[i];
        let y = plot[1] + i as f64 * (h + gap);
        let (wt, wb) = (plot[2] * t, plot[2] * b);
        let shape = [cx - wt / 2.0, y, cx + wt / 2.0, y, cx + wb / 2.0, y + h, cx - wb / 2.0, y + h];
        c.o.path(
            series_of(&mk) + if mk.b("each") { i as i32 } else { 0 },
            out::FILL | out::CLOSED,
            &shape,
            0.0,
            1.0 - 0.6 * i as f64 / n.max(1) as f64,
            0.0,
        );
        labels.extend_from_slice(&[cx, y + h / 2.0, vals[i], wt.max(wb)]);
        if let Some(nc) = name {
            names.extend_from_slice(&[plot[0], y + h / 2.0, c.f.at(nc, i), (plot[2] - wt) / 2.0 - 8.0]);
        }
        c.hits.push(Hit::Rect {
            r: [cx - wt / 2.0, y, wt, h],
            mark: 0,
            series: 0,
            row: i,
            v: [
                vals[i],
                if first > 0.0 { vals[i] / first } else { 0.0 },
                if i > 0 && vals[i - 1] > 0.0 { vals[i] / vals[i - 1] } else { 1.0 },
                0.0,
            ],
        });
    }
    c.o.text(out::BG, out::T_NUM, out::CENTER, out::MIDDLE, 12, true, &labels, 0, mk.f("format", 0.0) as u32);
    if let Some(nc) = name {
        c.o.text(out::FG, out::T_CAT, out::LEFT, out::MIDDLE, 12, false, &names, nc as u32, 0);
    }
}

/// A calendar heat map: a cell a day, weeks across, the days of the week down, a block a year.
#[cfg(any(rare, test))]
fn calendar(c: &mut Ctx, spec: &J, plot: [f64; 4]) {
    let mk = spec.a("marks").first().cloned().unwrap_or(J::Null);
    let (Some(dc), Some(vc)) = (c.col(&mk, "x"), c.col(&mk, "value")) else { return };
    let n = c.f.len;
    let days: Vec<f64> = (0..n).map(|i| c.f.at(dc, i)).collect();
    let (cells, first_year) = layout::calendar(&days, &c.zone, c.week);
    let years = cells.iter().map(|c| c.0).max().map_or(1, |y| y + 1) as usize;
    let weeks = cells.iter().map(|c| c.1).max().map_or(53, |w| w + 1).max(53) as f64;
    let left = 28.0;
    let size = ((plot[2] - left) / weeks).min((plot[3] - 16.0 * years as f64) / (7.0 * years as f64)).max(2.0);
    let (lo, hi) = m::extent((0..n).map(|i| c.f.at(vc, i)));
    let (lo, hi) = mk.pair("domain").unwrap_or((lo.min(0.0), hi));
    let mut items = Vec::new();
    for (i, (y, col, row)) in cells.iter().enumerate() {
        if *col < 0 {
            continue;
        }
        let x = plot[0] + left + *col as f64 * size;
        let top = plot[1] + 16.0 + *y as f64 * (7.0 * size + 16.0) + *row as f64 * size;
        let v = c.f.at(vc, i);
        let t = if v.is_nan() || hi <= lo { 0.0 } else { m::clamp((v - lo) / (hi - lo), 0.0, 1.0) };
        items.extend_from_slice(&[x + 1.0, top + 1.0, size - 2.0, size - 2.0, if v.is_nan() { f64::NAN } else { t }]);
        c.hits.push(Hit::Rect { r: [x, top, size, size], mark: 0, series: 0, row: i, v: [days[i], v, 0.0, 0.0] });
    }
    c.o.rects(out::RAMP, ((size / 5.0).min(3.0) as u32) << 8, &items, 1.0);
    // Month names over their first week, weekday names down the side, a year's number.
    let mut labels = Vec::new();
    let mut side = Vec::new();
    let mut heads = Vec::new();
    for y in 0..years {
        let year = first_year + y as i64;
        let top = plot[1] + y as f64 * (7.0 * size + 16.0);
        for (mo, col) in layout::month_starts(year, c.week).iter().enumerate() {
            let t = c.zone.utc_of(super::scale::days_from_civil(year, mo as i64 + 1, 1) as f64 * super::scale::DAY);
            labels.extend_from_slice(&[plot[0] + left + *col as f64 * size, top + 12.0, t, t - (t as f32) as f64]);
        }
        if years > 1 {
            let t = c.zone.utc_of(super::scale::days_from_civil(year, 1, 1) as f64 * super::scale::DAY);
            heads.extend_from_slice(&[plot[0], top + 12.0, t, t - (t as f32) as f64]);
        }
        for d in [1i64, 3, 5] {
            // A moment on that weekday (1970-01-04 was a Sunday).
            let wd = (c.week + d) % 7;
            let t = (3 + wd) as f64 * super::scale::DAY + super::scale::DAY / 2.0;
            side.extend_from_slice(&[plot[0], top + 16.0 + d as f64 * size + size / 2.0, t, t - (t as f32) as f64]);
        }
    }
    c.o.text(out::DIM, out::T_TIME, out::LEFT, out::BOTTOM, 11, false, &labels, 0, super::scale::U_MONTH);
    c.o.text(out::DIM, out::T_TIME, out::LEFT, out::MIDDLE, 10, false, &side, 0, 8);
    c.o.text(out::FG, out::T_TIME, out::LEFT, out::BOTTOM, 11, true, &heads, 0, super::scale::U_YEAR);
}
