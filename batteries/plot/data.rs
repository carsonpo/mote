//! A chart's data, kept between calls: columns of numbers (a category is its code, a moment its
//! milliseconds), and what is worked out once from them so that a view of a million points
//! costs little: the least and most of every run of a column (`Pyramid`), and where the points
//! of a scatter lie (`Grid`).
//!
//! A frame may be a rolling window: `cap` rows at most, kept in a ring, the oldest written over
//! as rows are added. Row `i` is always the `i`-th oldest kept.

use super::m;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub struct Col {
    pub v: Vec<f64>,
    /// How many categories, for a column of codes (0: numbers).
    pub cats: u32,
    pub pyr: Option<Pyramid>,
}

pub struct Frame {
    pub names: Vec<String>,
    pub cols: Vec<Col>,
    /// The ring: where the oldest row is, how many rows there are, and how many there may be
    /// (0: as many as are given).
    pub start: usize,
    pub len: usize,
    pub cap: usize,
    pub grid: Option<Grid>,
    pub heat: Option<Heat>,
    /// Counts every change, so that what was worked out from an older one is known.
    pub version: u32,
    /// How many columns came with the data; any after them were worked out from those (a moving
    /// mean) and go when the rows change.
    pub base: usize,
}

impl Frame {
    pub fn new(names: Vec<String>, cols: Vec<Vec<f64>>, cats: Vec<u32>, cap: usize) -> Frame {
        let len = cols.first().map_or(0, |c| c.len());
        let mut f = Frame {
            names,
            cols: cols.into_iter().zip(cats).map(|(v, cats)| Col { v, cats, pyr: None }).collect(),
            start: 0,
            len,
            cap: 0,
            grid: None,
            heat: None,
            version: 0,
            base: 0,
        };
        f.base = f.cols.len();
        if cap > 0 && len > cap {
            // Only the newest `cap` are kept.
            for c in &mut f.cols {
                c.v.drain(..len - cap);
            }
            f.len = cap;
        }
        if cap > 0 {
            for c in &mut f.cols {
                c.v.reserve(cap.saturating_sub(c.v.len()));
            }
        }
        f.cap = cap;
        f
    }
    pub fn col(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }
    /// The columns worked out from the others let go (the rows are about to change).
    fn forget(&mut self) {
        self.cols.truncate(self.base);
        self.names.truncate(self.base);
    }
    /// A column worked out from column `c`, in row order, kept by `name` until the rows change.
    pub fn derived(&mut self, name: &str, c: usize, make: impl Fn(&[f64]) -> Vec<f64>) -> usize {
        if let Some(k) = self.col(name) {
            return k;
        }
        let rows: Vec<f64> = (0..self.len).map(|i| self.at(c, i)).collect();
        let mut v = make(&rows);
        v.resize(self.len, f64::NAN);
        // (Laid out as the ring is, so that row `i` is where the others' is.)
        if self.cap > 0 && self.cols.first().is_some_and(|c| c.v.len() == self.cap) {
            let mut ring = alloc::vec![f64::NAN; self.cap];
            for (i, x) in v.iter().enumerate() {
                ring[(self.start + i) % self.cap] = *x;
            }
            v = ring;
        }
        self.cols.push(Col { v, cats: 0, pyr: None });
        self.names.push(String::from(name));
        self.cols.len() - 1
    }
    fn phys(&self, i: usize) -> usize {
        if self.cap > 0 && self.cols.first().is_some_and(|c| c.v.len() == self.cap) {
            (self.start + i) % self.cap
        } else {
            i
        }
    }
    /// Row `i` of column `c`.
    pub fn at(&self, c: usize, i: usize) -> f64 {
        self.cols[c].v[self.phys(i)]
    }
    /// Rows added at the end (a column each, all as long); with a `cap`, the oldest go.
    pub fn append(&mut self, tail: &[Vec<f64>]) {
        self.forget();
        let n = tail.first().map_or(0, |t| t.len());
        for k in 0..n {
            for (c, t) in tail.iter().enumerate().take(self.cols.len()) {
                let v = t[k];
                let full = self.cap > 0 && self.cols[c].v.len() == self.cap;
                let p = if full { (self.start + self.len) % self.cap } else { self.cols[c].v.len() };
                if full {
                    self.cols[c].v[p] = v;
                } else {
                    self.cols[c].v.push(v);
                }
                let col = &mut self.cols[c];
                if let Some(py) = &mut col.pyr {
                    py.set(&col.v, p);
                }
            }
            if self.cap > 0 && self.len == self.cap {
                self.start = (self.start + 1) % self.cap;
            } else {
                self.len += 1;
            }
        }
        self.grid = None;
        self.heat = None;
        self.version += 1;
    }
    /// The oldest `n` rows dropped (a window the page keeps by time).
    pub fn drop_front(&mut self, n: usize) {
        self.forget();
        let n = n.min(self.len);
        if n == 0 {
            return;
        }
        if self.cap > 0 {
            // (In a ring the rows stay where they are; the start moves on.)
            let full = self.cols.first().is_some_and(|c| c.v.len() == self.cap);
            if full {
                self.start = (self.start + n) % self.cap;
                self.len -= n;
                // (A ring with room in it is laid out again from its start: simplest.)
                for c in &mut self.cols {
                    let mut v = Vec::with_capacity(self.cap);
                    for i in 0..self.len {
                        v.push(c.v[(self.start + i) % self.cap]);
                    }
                    c.v = v;
                    c.pyr = None;
                }
                self.start = 0;
            } else {
                for c in &mut self.cols {
                    c.v.drain(..n);
                    c.pyr = None;
                }
                self.len -= n;
            }
        } else {
            for c in &mut self.cols {
                c.v.drain(..n);
                c.pyr = None;
            }
            self.len -= n;
        }
        self.grid = None;
        self.heat = None;
        self.version += 1;
    }
    /// The first row whose value in `c` (sorted, rising) is at least `v`.
    pub fn lower(&self, c: usize, v: f64) -> usize {
        let (mut lo, mut hi) = (0, self.len);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.at(c, mid) < v {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
    /// Whether column `c` never falls (NaN passed over).
    pub fn rising(&self, c: usize) -> bool {
        let mut last = f64::NEG_INFINITY;
        for i in 0..self.len {
            let v = self.at(c, i);
            if v.is_nan() {
                continue;
            }
            if v < last {
                return false;
            }
            last = v;
        }
        true
    }
    /// The least and most of rows `a..b` of column `c`, and the rows they are at: (lo, lo row,
    /// hi, hi row, a NaN among them). Uses the column's pyramid, made the first time.
    pub fn minmax(&mut self, c: usize, a: usize, b: usize) -> (f64, usize, f64, usize, bool) {
        if self.cols[c].pyr.is_none() {
            let p = Pyramid::new(&self.cols[c].v);
            self.cols[c].pyr = Some(p);
        }
        let mut acc = Acc::new();
        if b <= a {
            return acc.done();
        }
        let col = &self.cols[c];
        let py = col.pyr.as_ref().unwrap();
        let full = self.cap > 0 && col.v.len() == self.cap;
        let p0 = self.phys(a);
        if !full || p0 + (b - a) <= col.v.len() {
            py.query(&col.v, p0, p0 + (b - a), &mut acc);
        } else {
            let first = col.v.len() - p0;
            py.query(&col.v, p0, col.v.len(), &mut acc);
            py.query(&col.v, 0, b - a - first, &mut acc);
        }
        // Rows, not places in the ring.
        let (lo, li, hi, hj, nan) = acc.done();
        (lo, self.row_of(li), hi, self.row_of(hj), nan)
    }
    fn row_of(&self, p: usize) -> usize {
        if self.cap > 0 && self.cols.first().is_some_and(|c| c.v.len() == self.cap) {
            (p + self.cap - self.start) % self.cap
        } else {
            p
        }
    }
}

/// The least and the most met so far.
pub struct Acc {
    lo: f64,
    li: usize,
    hi: f64,
    hj: usize,
    nan: bool,
}

impl Acc {
    fn new() -> Acc {
        Acc { lo: f64::NAN, li: 0, hi: f64::NAN, hj: 0, nan: false }
    }
    fn take(&mut self, v: f64, i: usize) {
        if v.is_nan() {
            self.nan = true;
            return;
        }
        if !(v >= self.lo) {
            self.lo = v;
            self.li = i;
        }
        if !(v <= self.hi) {
            self.hi = v;
            self.hj = i;
        }
    }
    fn node(&mut self, n: &Node) {
        self.nan |= n.nan;
        if n.lo.is_nan() {
            return;
        }
        if !(n.lo >= self.lo) {
            self.lo = n.lo;
            self.li = n.li as usize;
        }
        if !(n.hi <= self.hi) {
            self.hi = n.hi;
            self.hj = n.hj as usize;
        }
    }
    fn done(&self) -> (f64, usize, f64, usize, bool) {
        (self.lo, self.li, self.hi, self.hj, self.nan)
    }
}

#[derive(Clone, Copy)]
pub struct Node {
    lo: f64,
    hi: f64,
    li: u32,
    hj: u32,
    nan: bool,
}

const BLOCK: usize = 16;

/// The least and most of each block of 16 values, then of each two blocks, and so on up: any
/// run's least and most from a few nodes and the loose ends.
pub struct Pyramid {
    levels: Vec<Vec<Node>>,
}

impl Pyramid {
    pub fn new(v: &[f64]) -> Pyramid {
        let mut p = Pyramid { levels: vec![Vec::new()] };
        for b in 0..v.len().div_ceil(BLOCK) {
            let n = block(v, b);
            p.levels[0].push(n);
        }
        while p.levels.last().unwrap().len() > 1 {
            let below = p.levels.last().unwrap();
            let mut up = Vec::with_capacity(below.len().div_ceil(2));
            for j in 0..below.len().div_ceil(2) {
                up.push(join(&below[2 * j], below.get(2 * j + 1)));
            }
            p.levels.push(up);
        }
        p
    }
    /// Place `p` has a new value (or has just been added at the end).
    pub fn set(&mut self, v: &[f64], p: usize) {
        let b = p / BLOCK;
        let n = block(v, b);
        if b < self.levels[0].len() {
            self.levels[0][b] = n;
        } else {
            self.levels[0].push(n);
        }
        let mut j = b;
        let mut l = 0;
        loop {
            let len = self.levels[l].len();
            if len <= 1 && l + 1 >= self.levels.len() {
                break;
            }
            let parent = j / 2;
            let n = join(&self.levels[l][2 * parent], self.levels[l].get(2 * parent + 1));
            if l + 1 == self.levels.len() {
                self.levels.push(Vec::new());
            }
            if parent < self.levels[l + 1].len() {
                self.levels[l + 1][parent] = n;
            } else {
                self.levels[l + 1].push(n);
            }
            j = parent;
            l += 1;
        }
    }
    fn query(&self, v: &[f64], a: usize, b: usize, acc: &mut Acc) {
        let (mut ba, mut bb) = (a.div_ceil(BLOCK), b / BLOCK);
        if ba >= bb {
            for (i, x) in v.iter().enumerate().take(b).skip(a) {
                acc.take(*x, i);
            }
            return;
        }
        for (i, x) in v.iter().enumerate().take(ba * BLOCK).skip(a) {
            acc.take(*x, i);
        }
        for (i, x) in v.iter().enumerate().take(b).skip(bb * BLOCK) {
            acc.take(*x, i);
        }
        let mut l = 0;
        while ba < bb && l < self.levels.len() {
            if ba & 1 == 1 {
                acc.node(&self.levels[l][ba]);
                ba += 1;
            }
            if bb & 1 == 1 {
                bb -= 1;
                acc.node(&self.levels[l][bb]);
            }
            ba /= 2;
            bb /= 2;
            l += 1;
        }
    }
}

fn block(v: &[f64], b: usize) -> Node {
    let mut acc = Acc::new();
    for i in b * BLOCK..((b + 1) * BLOCK).min(v.len()) {
        acc.take(v[i], i);
    }
    Node { lo: acc.lo, hi: acc.hi, li: acc.li as u32, hj: acc.hj as u32, nan: acc.nan }
}

fn join(a: &Node, b: Option<&Node>) -> Node {
    let mut acc = Acc { lo: a.lo, li: a.li as usize, hi: a.hi, hj: a.hj as usize, nan: a.nan };
    if let Some(b) = b {
        acc.node(b);
    }
    Node { lo: acc.lo, hi: acc.hi, li: acc.li as u32, hj: acc.hj as u32, nan: acc.nan }
}

/// Where the points of a scatter lie: a square grid over their extent, and the rows in each cell
/// (all the rows, cell by cell, and where each cell's begin).
pub struct Grid {
    pub x: usize,
    pub y: usize,
    pub side: usize,
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub starts: Vec<u32>,
    pub rows: Vec<u32>,
}

impl Grid {
    pub fn new(f: &Frame, xc: usize, yc: usize) -> Grid {
        let n = f.len;
        let (x0, x1) = m::extent((0..n).map(|i| f.at(xc, i)));
        let (y0, y1) = m::extent((0..n).map(|i| f.at(yc, i)));
        let side = (m::sqrt(n as f64 / 8.0) as usize).clamp(1, 1024);
        let mut g = Grid { x: xc, y: yc, side, x0, x1, y0, y1, starts: vec![0; side * side + 1], rows: vec![0; n] };
        let mut cell = vec![u32::MAX; n];
        for (i, c) in cell.iter_mut().enumerate() {
            if let Some(k) = g.cell_of(f.at(xc, i), f.at(yc, i)) {
                *c = k as u32;
                g.starts[k + 1] += 1;
            }
        }
        for k in 0..side * side {
            g.starts[k + 1] += g.starts[k];
        }
        let mut fill = g.starts.clone();
        for (i, c) in cell.iter().enumerate() {
            if *c != u32::MAX {
                let k = *c as usize;
                g.rows[fill[k] as usize] = i as u32;
                fill[k] += 1;
            }
        }
        g.rows.truncate(g.starts[side * side] as usize);
        g
    }
    pub fn col_of(&self, x: f64) -> usize {
        let w = self.x1 - self.x0;
        if !(w > 0.0) {
            return 0;
        }
        (((x - self.x0) / w * self.side as f64) as i64).clamp(0, self.side as i64 - 1) as usize
    }
    pub fn row_of(&self, y: f64) -> usize {
        let h = self.y1 - self.y0;
        if !(h > 0.0) {
            return 0;
        }
        (((y - self.y0) / h * self.side as f64) as i64).clamp(0, self.side as i64 - 1) as usize
    }
    pub fn cell_of(&self, x: f64, y: f64) -> Option<usize> {
        if x.is_nan() || y.is_nan() {
            return None;
        }
        Some(self.row_of(y) * self.side + self.col_of(x))
    }
    pub fn cell(&self, c: usize, r: usize) -> &[u32] {
        let k = r * self.side + c;
        &self.rows[self.starts[k] as usize..self.starts[k + 1] as usize]
    }
}

/// A heat map's cells as a grid of `nx` by `ny` values (NaN where there is none), and coarser
/// grids each a quarter the size, every value the mean of the four below it: a view shows the
/// grid whose cells are nearest a pixel.
pub struct Heat {
    pub nx: usize,
    pub ny: usize,
    /// (columns, rows, values, how many cells below each) per level, the finest first.
    pub levels: Vec<(usize, usize, Vec<f64>, Vec<f32>)>,
    pub lo: f64,
    pub hi: f64,
}

impl Heat {
    pub fn new(f: &Frame, xc: usize, yc: usize, vc: usize) -> Heat {
        let nx =
            (0..f.len).map(|i| f.at(xc, i)).fold(0.0f64, |a, b| a.max(b + 1.0)).max(f.cols[xc].cats as f64) as usize;
        let ny =
            (0..f.len).map(|i| f.at(yc, i)).fold(0.0f64, |a, b| a.max(b + 1.0)).max(f.cols[yc].cats as f64) as usize;
        let mut v = vec![f64::NAN; nx * ny];
        let mut w = vec![0.0f32; nx * ny];
        for i in 0..f.len {
            let (x, y, val) = (f.at(xc, i), f.at(yc, i), f.at(vc, i));
            if x.is_nan() || y.is_nan() || val.is_nan() || x < 0.0 || y < 0.0 {
                continue;
            }
            let k = y as usize * nx + x as usize;
            v[k] = if w[k] == 0.0 { val } else { v[k] + val };
            w[k] += 1.0;
        }
        for k in 0..v.len() {
            if w[k] > 1.0 {
                v[k] /= w[k] as f64;
                w[k] = 1.0;
            }
        }
        let (lo, hi) = m::extent(v.iter().copied());
        let mut levels = vec![(nx, ny, v, w)];
        while levels.last().is_some_and(|l| l.0 > 1 || l.1 > 1) {
            let (cx, cy, cv, cw) = levels.last().unwrap();
            let (ux, uy) = (cx.div_ceil(2), cy.div_ceil(2));
            let mut uv = vec![f64::NAN; ux * uy];
            let mut uw = vec![0.0f32; ux * uy];
            for r in 0..*cy {
                for c in 0..*cx {
                    let k = r * cx + c;
                    if cw[k] == 0.0 {
                        continue;
                    }
                    let u = (r / 2) * ux + c / 2;
                    let sum = if uw[u] == 0.0 { 0.0 } else { uv[u] * uw[u] as f64 };
                    uw[u] += cw[k];
                    uv[u] = (sum + cv[k] * cw[k] as f64) / uw[u] as f64;
                }
            }
            levels.push((ux, uy, uv, uw));
        }
        Heat { nx, ny, levels, lo, hi }
    }
}
