//! Scales: a domain of data to a range of pixels, and the ticks along one.
//!
//! - linear, log (base 10), symlog (`sign(v)·ln(1 + |v|/c)`), power (`sign(v)·|v|^k`);
//! - time, in the page's own zone or in UTC: ticks at calendar boundaries, each with the level of
//!   the coarsest boundary it falls on (a tick at midnight is a day's, on the 1st a month's), so a
//!   label says only what changed;
//! - band and point, for categories: a linear scale over the categories' indices, band `i`
//!   standing on `[i, i + 1)`, so zooming along one is zooming a linear scale.
//!
//! Nice numbers are 1, 2 or 5 times a power of ten (Heckbert, "Nice numbers for graph labels",
//! Graphics Gems, 1990): a domain made nice reaches out to whole steps.

use super::m;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Linear,
    Log,
    Symlog,
    Pow,
    Time,
    Band,
    Point,
}

impl Kind {
    pub fn of(s: &str) -> Kind {
        match s {
            "log" => Kind::Log,
            "symlog" => Kind::Symlog,
            "pow" | "sqrt" => Kind::Pow,
            "time" | "utc" => Kind::Time,
            "band" => Kind::Band,
            "point" => Kind::Point,
            _ => Kind::Linear,
        }
    }
}

/// A time zone as the page saw it: the moments its offset changed (UTC milliseconds, and the
/// offset from then, in milliseconds), oldest first. None at all is UTC.
#[derive(Clone, Debug, Default)]
pub struct Zone {
    pub at: Vec<(f64, f64)>,
}

pub const SEC: f64 = 1000.0;
pub const MIN: f64 = 60000.0;
pub const HOUR: f64 = 3600000.0;
pub const DAY: f64 = 86400000.0;

impl Zone {
    pub fn utc() -> Zone {
        Zone { at: Vec::new() }
    }
    /// The offset in force at a moment.
    pub fn offset(&self, t: f64) -> f64 {
        let mut o = self.at.first().map_or(0.0, |p| p.1);
        for &(when, off) in &self.at {
            if when <= t {
                o = off;
            } else {
                break;
            }
        }
        o
    }
    pub fn local(&self, t: f64) -> f64 {
        t + self.offset(t)
    }
    /// The moment a clock here reads `local`. A time the clocks skipped is the moment they
    /// jumped; a time they read twice, the first.
    pub fn utc_of(&self, local: f64) -> f64 {
        let a = local - self.offset(local - self.offset(local));
        if self.local(a) == local {
            // (Read twice: the earlier of the two, if that one reads so too.)
            let b = local - self.offset(a - 2.0 * HOUR);
            if b < a && self.local(b) == local {
                return b;
            }
            return a;
        }
        let b = local - self.offset(a);
        if self.local(b) == local {
            return b;
        }
        // Skipped: where the offset changes between the two.
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        for &(when, _) in &self.at {
            if when > lo && when <= hi {
                return when;
            }
        }
        a.max(b)
    }
}

/// Days since 1970-01-01 of a date (proleptic Gregorian), from the published civil-days algorithm.
pub fn days_from_civil(y: i64, mo: i64, d: i64) -> i64 {
    let y = if mo <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The date of a count of days since 1970-01-01: (year, month 1–12, day 1–31).
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    (if mo <= 2 { y + 1 } else { y }, mo, d)
}

/// A clock's reading: year, month (1–12), day, hour, minute, second, millisecond, weekday (0 Sunday).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fields {
    pub y: i64,
    pub mo: i64,
    pub d: i64,
    pub h: i64,
    pub mi: i64,
    pub s: i64,
    pub ms: i64,
    pub wd: i64,
}

pub fn fields(local: f64) -> Fields {
    let days = m::floor(local / DAY) as i64;
    let mut rest = (local - days as f64 * DAY) as i64;
    let (y, mo, d) = civil_from_days(days);
    let h = rest / 3600000;
    rest -= h * 3600000;
    let mi = rest / 60000;
    rest -= mi * 60000;
    let s = rest / 1000;
    Fields { y, mo, d, h, mi, s, ms: rest - s * 1000, wd: (days + 4).rem_euclid(7) }
}

pub fn local_of(f: &Fields) -> f64 {
    days_from_civil(f.y, f.mo, f.d) as f64 * DAY
        + f.h as f64 * HOUR
        + f.mi as f64 * MIN
        + f.s as f64 * SEC
        + f.ms as f64
}

// Time units, coarser as the number grows (a TICKS operation's `unit`, a tick's `level`).
pub const MS: u32 = 0;
pub const U_SEC: u32 = 1;
pub const U_MIN: u32 = 2;
pub const U_HOUR: u32 = 3;
pub const U_DAY: u32 = 4;
pub const U_WEEK: u32 = 5;
pub const U_MONTH: u32 = 6;
pub const U_YEAR: u32 = 7;

/// The steps time ticks are taken at, finest first: a unit and how many of it.
const STEPS: &[(u32, i64, f64)] = &[
    (MS, 1, 1.0),
    (MS, 2, 2.0),
    (MS, 5, 5.0),
    (MS, 10, 10.0),
    (MS, 20, 20.0),
    (MS, 50, 50.0),
    (MS, 100, 100.0),
    (MS, 200, 200.0),
    (MS, 500, 500.0),
    (U_SEC, 1, SEC),
    (U_SEC, 5, 5.0 * SEC),
    (U_SEC, 15, 15.0 * SEC),
    (U_SEC, 30, 30.0 * SEC),
    (U_MIN, 1, MIN),
    (U_MIN, 5, 5.0 * MIN),
    (U_MIN, 15, 15.0 * MIN),
    (U_MIN, 30, 30.0 * MIN),
    (U_HOUR, 1, HOUR),
    (U_HOUR, 3, 3.0 * HOUR),
    (U_HOUR, 6, 6.0 * HOUR),
    (U_HOUR, 12, 12.0 * HOUR),
    (U_DAY, 1, DAY),
    (U_DAY, 2, 2.0 * DAY),
    (U_WEEK, 1, 7.0 * DAY),
    (U_MONTH, 1, 30.0 * DAY),
    (U_MONTH, 3, 91.0 * DAY),
    (U_YEAR, 1, 365.25 * DAY),
];

/// A tick: where its value is, and (time) the coarsest boundary it is at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    pub v: f64,
    pub level: u32,
}

#[derive(Clone, Debug)]
pub struct Scale {
    pub kind: Kind,
    pub d0: f64,
    pub d1: f64,
    pub r0: f64,
    pub r1: f64,
    /// Log: base 10. Symlog: the constant. Power: the exponent.
    pub k: f64,
    /// Band: the share of each band left empty between bars.
    pub inner: f64,
    /// Band and point: how many categories.
    pub n: usize,
    pub zone: Zone,
    /// The first day of a week for week ticks: 0 Sunday, 1 Monday.
    pub week: i64,
}

impl Scale {
    pub fn new(kind: Kind, d0: f64, d1: f64, r0: f64, r1: f64) -> Scale {
        let k = match kind {
            Kind::Pow => 0.5,
            _ => 1.0,
        };
        Scale { kind, d0, d1, r0, r1, k, inner: 0.2, n: 0, zone: Zone::utc(), week: 1 }
    }
    /// Categories `0..n`, each a band, with `outer` bands' room at each end.
    pub fn band(n: usize, r0: f64, r1: f64, inner: f64, outer: f64) -> Scale {
        let mut s = Scale::new(Kind::Band, -outer, n as f64 + outer, r0, r1);
        s.n = n;
        s.inner = inner;
        s
    }
    pub fn point(n: usize, r0: f64, r1: f64, outer: f64) -> Scale {
        let mut s = Scale::new(Kind::Point, -outer, (n as f64 - 1.0).max(0.0) + outer, r0, r1);
        s.n = n;
        s.inner = 0.0;
        s
    }

    fn t(&self, v: f64) -> f64 {
        match self.kind {
            Kind::Log => {
                if v > 0.0 {
                    m::log10(v)
                } else {
                    f64::NAN
                }
            }
            Kind::Symlog => {
                let s = if v < 0.0 { -1.0 } else { 1.0 };
                s * m::ln(1.0 + m::abs(v) / self.k)
            }
            Kind::Pow => {
                let s = if v < 0.0 { -1.0 } else { 1.0 };
                s * m::pow(m::abs(v), self.k)
            }
            _ => v,
        }
    }
    fn untie(&self, t: f64) -> f64 {
        match self.kind {
            Kind::Log => m::pow(10.0, t),
            Kind::Symlog => {
                let s = if t < 0.0 { -1.0 } else { 1.0 };
                s * (m::exp(m::abs(t)) - 1.0) * self.k
            }
            Kind::Pow => {
                let s = if t < 0.0 { -1.0 } else { 1.0 };
                s * m::pow(m::abs(t), 1.0 / self.k)
            }
            _ => t,
        }
    }
    /// A value's place. (Band: the start of band `v`; `mid` is its middle.)
    pub fn map(&self, v: f64) -> f64 {
        let (a, b) = (self.t(self.d0), self.t(self.d1));
        if b == a {
            return (self.r0 + self.r1) / 2.0;
        }
        self.r0 + (self.t(v) - a) / (b - a) * (self.r1 - self.r0)
    }
    /// A place's value.
    pub fn invert(&self, px: f64) -> f64 {
        let (a, b) = (self.t(self.d0), self.t(self.d1));
        if self.r1 == self.r0 {
            return self.d0;
        }
        self.untie(a + (px - self.r0) / (self.r1 - self.r0) * (b - a))
    }
    /// Band: where a band's bar starts, and how wide it is (in pixels, with the room between).
    pub fn bar(&self, i: f64) -> (f64, f64) {
        let a = self.map(i + self.inner / 2.0);
        let b = self.map(i + 1.0 - self.inner / 2.0);
        (a.min(b), m::abs(b - a))
    }
    pub fn mid(&self, i: f64) -> f64 {
        match self.kind {
            Kind::Band => self.map(i + 0.5),
            _ => self.map(i),
        }
    }
    /// Pixels a whole band (or one step of a point scale) takes.
    pub fn step(&self) -> f64 {
        m::abs(self.map(1.0) - self.map(0.0))
    }
    pub fn categorical(&self) -> bool {
        matches!(self.kind, Kind::Band | Kind::Point)
    }
    pub fn lo(&self) -> f64 {
        self.d0.min(self.d1)
    }
    pub fn hi(&self) -> f64 {
        self.d0.max(self.d1)
    }
    /// The categories in view, a whole band or part of one: first and last index.
    pub fn shown(&self) -> (usize, usize) {
        if self.n == 0 {
            return (0, 0);
        }
        let a = m::floor(self.lo()).max(0.0) as usize;
        let b = (m::ceil(self.hi()) as i64).clamp(0, self.n as i64) as usize;
        (a.min(self.n), b.max(a.min(self.n)))
    }

    /// Takes the domain out to whole steps of its ticks.
    pub fn nice(&mut self, count: usize) {
        match self.kind {
            Kind::Linear | Kind::Pow | Kind::Symlog => {
                for _ in 0..3 {
                    let Some((m10, e)) = step(self.lo(), self.hi(), count) else { return };
                    let st = value(1, m10, e);
                    let (lo, hi) = (m::floor(self.lo() / st) * st, m::ceil(self.hi() / st) * st);
                    let (lo, hi) = (tidy(lo, m10, e), tidy(hi, m10, e));
                    let flip = self.d0 > self.d1;
                    if (lo, hi) == (self.lo(), self.hi()) {
                        return;
                    }
                    (self.d0, self.d1) = if flip { (hi, lo) } else { (lo, hi) };
                }
            }
            Kind::Log => {
                if self.lo() > 0.0 {
                    let lo = m::pow10(m::floor(m::log10(self.lo())) as i32);
                    let hi = m::pow10(m::ceil(m::log10(self.hi())) as i32);
                    (self.d0, self.d1) = if self.d0 > self.d1 { (hi, lo) } else { (lo, hi) };
                }
            }
            Kind::Time => {
                let ts = self.ticks(count);
                if let (Some(_), Some(_)) = (ts.first(), ts.last()) {
                    let (unit, n, _) = time_step(self.lo(), self.hi(), count);
                    let lo = self.floor_time(self.lo(), unit, n);
                    let mut hi = self.floor_time(self.hi(), unit, n);
                    if hi < self.hi() {
                        hi = self.next_time(hi, unit, n);
                    }
                    (self.d0, self.d1) = if self.d0 > self.d1 { (hi, lo) } else { (lo, hi) };
                }
            }
            _ => {}
        }
    }

    /// About `count` ticks inside the domain.
    pub fn ticks(&self, count: usize) -> Vec<Tick> {
        let (lo, hi) = (self.lo(), self.hi());
        let mut out = Vec::new();
        if !(lo.is_finite() && hi.is_finite()) {
            return out;
        }
        match self.kind {
            Kind::Linear | Kind::Pow => {
                let Some((m10, e)) = step(lo, hi, count) else {
                    out.push(Tick { v: lo, level: 0 });
                    return out;
                };
                let st = value(1, m10, e);
                let first = m::ceil(lo / st - 1e-9) as i64;
                let last = m::floor(hi / st + 1e-9) as i64;
                for k in first..=last.min(first + 1000) {
                    out.push(Tick { v: value(k, m10, e), level: 0 });
                }
            }
            Kind::Log => {
                if lo <= 0.0 {
                    return out;
                }
                let (a, b) = (m::floor(m::log10(lo)) as i32, m::ceil(m::log10(hi)) as i32);
                let decades = (b - a).max(1) as usize;
                let mults: &[i64] = if decades * 3 <= count {
                    &[1, 2, 3, 4, 5, 6, 7, 8, 9]
                } else if decades * 2 <= count {
                    &[1, 2, 5]
                } else {
                    &[1]
                };
                let every = decades.div_ceil(count.max(1)).max(1) as i32;
                let mut k = a;
                while k <= b {
                    if (k - a) % every == 0 || mults.len() > 1 {
                        for &mm in mults {
                            let v = if k >= 0 { mm as f64 * m::pow10(k) } else { mm as f64 / m::pow10(-k) };
                            if v >= lo * (1.0 - 1e-12) && v <= hi * (1.0 + 1e-12) {
                                out.push(Tick { v, level: (mm == 1) as u32 });
                            }
                        }
                    }
                    k += 1;
                }
            }
            Kind::Symlog => {
                // Zero, and the powers of ten either side of it, thinned to about `count`.
                let mut vs = Vec::new();
                if lo <= 0.0 && hi >= 0.0 {
                    vs.push(0.0);
                }
                for side in [1.0, -1.0] {
                    let top = if side > 0.0 { hi } else { -lo };
                    if top <= 0.0 {
                        continue;
                    }
                    let bottom = if side > 0.0 { lo.max(0.0) } else { (-hi).max(0.0) };
                    let mut k = if bottom > 0.0 { m::ceil(m::log10(bottom)) as i32 } else { 0 };
                    while k as f64 <= m::log10(top) + 1e-9 {
                        vs.push(side * m::pow10(k));
                        k += 1;
                    }
                }
                m::sort(&mut vs);
                let every = vs.len().div_ceil(count.max(1) + 1).max(1);
                let zero = vs.iter().position(|v| *v == 0.0).unwrap_or(0);
                for (i, v) in vs.iter().enumerate() {
                    if (i as i64 - zero as i64).rem_euclid(every as i64) == 0 {
                        out.push(Tick { v: *v, level: 0 });
                    }
                }
            }
            Kind::Time => {
                let (unit, n, _) = time_step(lo, hi, count);
                let mut t = self.floor_time(lo, unit, n);
                if t < lo {
                    t = self.next_time(t, unit, n);
                }
                let mut guard = 0;
                while t <= hi && guard < 2000 {
                    if out.last().is_none_or(|p: &Tick| p.v < t) {
                        out.push(Tick { v: t, level: self.level(t) });
                    }
                    let next = self.next_time(t, unit, n);
                    if next <= t {
                        break;
                    }
                    t = next;
                    guard += 1;
                }
            }
            Kind::Band | Kind::Point => {
                let (a, b) = self.shown();
                let count = count.max(1);
                let every = (b - a).div_ceil(count).max(1);
                let first = a.div_ceil(every) * every;
                let mut i = first;
                while i < b {
                    out.push(Tick { v: i as f64, level: 0 });
                    i += every;
                }
            }
        }
        out
    }

    /// Decimals a tick of this scale needs.
    pub fn decimals(&self, count: usize) -> u32 {
        match self.kind {
            Kind::Linear | Kind::Pow => step(self.lo(), self.hi(), count).map_or(0, |(_, e)| (-e).max(0) as u32),
            Kind::Log | Kind::Symlog => {
                let small =
                    self.ticks(count).iter().map(|t| m::abs(t.v)).filter(|v| *v > 0.0).fold(f64::INFINITY, f64::min);
                if small.is_finite() && small < 1.0 {
                    (-m::floor(m::log10(small))) as u32
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    // ---- time ----

    fn fields_at(&self, t: f64) -> Fields {
        fields(self.zone.local(t))
    }
    /// The coarsest boundary a moment is at.
    pub fn level(&self, t: f64) -> u32 {
        let f = self.fields_at(t);
        if f.ms != 0 {
            MS
        } else if f.s != 0 {
            U_SEC
        } else if f.mi != 0 {
            U_MIN
        } else if f.h != 0 {
            U_HOUR
        } else if f.d != 1 {
            U_DAY
        } else if f.mo != 1 {
            U_MONTH
        } else {
            U_YEAR
        }
    }
    fn at_local(&self, f: Fields) -> f64 {
        self.zone.utc_of(local_of(&f))
    }
    /// The last boundary of `n` units at or before `t`.
    pub fn floor_time(&self, t: f64, unit: u32, n: i64) -> f64 {
        if unit == MS {
            return m::floor(t / n as f64) * n as f64;
        }
        let mut f = self.fields_at(t);
        f.ms = 0;
        match unit {
            U_SEC => f.s -= f.s % n,
            U_MIN => {
                f.s = 0;
                f.mi -= f.mi % n;
            }
            U_HOUR => {
                f.s = 0;
                f.mi = 0;
                f.h -= f.h % n;
            }
            U_DAY => {
                f.s = 0;
                f.mi = 0;
                f.h = 0;
                f.d -= (f.d - 1) % n;
            }
            U_WEEK => {
                f.s = 0;
                f.mi = 0;
                f.h = 0;
                let back = (f.wd - self.week).rem_euclid(7);
                let days = days_from_civil(f.y, f.mo, f.d) - back;
                let (y, mo, d) = civil_from_days(days);
                (f.y, f.mo, f.d) = (y, mo, d);
            }
            U_MONTH => {
                f.s = 0;
                f.mi = 0;
                f.h = 0;
                f.d = 1;
                f.mo -= (f.mo - 1) % n;
            }
            _ => {
                f.s = 0;
                f.mi = 0;
                f.h = 0;
                f.d = 1;
                f.mo = 1;
                f.y -= f.y.rem_euclid(n);
            }
        }
        let u = self.at_local(f);
        // (A boundary the clocks skipped can come out after `t`: the one before it, then.)
        if u > t && unit >= U_HOUR {
            return self.floor_time(t - HOUR, unit, n).min(u);
        }
        u
    }
    /// The next boundary of `n` units after a boundary.
    pub fn next_time(&self, t: f64, unit: u32, n: i64) -> f64 {
        match unit {
            MS => t + n as f64,
            U_SEC => t + n as f64 * SEC,
            U_MIN => t + n as f64 * MIN,
            _ => {
                let mut f = self.fields_at(t);
                f.ms = 0;
                f.s = 0;
                f.mi = 0;
                match unit {
                    U_HOUR => {
                        f.h -= f.h % n;
                        f.h += n;
                        if f.h >= 24 {
                            f.h = 0;
                            let (y, mo, d) = civil_from_days(days_from_civil(f.y, f.mo, f.d) + 1);
                            (f.y, f.mo, f.d) = (y, mo, d);
                        }
                    }
                    U_DAY | U_WEEK => {
                        f.h = 0;
                        let step = if unit == U_WEEK { 7 * n } else { n };
                        let mut days = days_from_civil(f.y, f.mo, f.d) + step;
                        if unit == U_DAY && n > 1 {
                            // Every n days counted from the 1st of each month.
                            let (_, _, d) = civil_from_days(days);
                            if d <= n && d != 1 {
                                days -= d - 1;
                            }
                        }
                        let (y, mo, d) = civil_from_days(days);
                        (f.y, f.mo, f.d) = (y, mo, d);
                    }
                    U_MONTH => {
                        f.h = 0;
                        f.d = 1;
                        let k = f.y * 12 + f.mo - 1 + n;
                        f.y = k.div_euclid(12);
                        f.mo = k.rem_euclid(12) + 1;
                    }
                    _ => {
                        f.h = 0;
                        f.d = 1;
                        f.mo = 1;
                        f.y += n;
                    }
                }
                let u = self.at_local(f);
                if u <= t {
                    // (Where the clocks went back over this boundary.)
                    return self.next_time(t + HOUR, unit, n);
                }
                u
            }
        }
    }
}

/// The step of about `count` ticks over `lo..hi`: a nice mantissa (1, 2 or 5) and an exponent.
pub fn step(lo: f64, hi: f64, count: usize) -> Option<(i64, i32)> {
    let span = hi - lo;
    if !(span > 0.0) || !span.is_finite() {
        return None;
    }
    let raw = span / count.max(1) as f64;
    let e = m::floor(m::log10(raw)) as i32;
    let f = raw / m::pow10(e);
    let (mm, e) = if f < 1.5 {
        (1, e)
    } else if f < 3.0 {
        (2, e)
    } else if f < 7.0 {
        (5, e)
    } else {
        (1, e + 1)
    };
    Some((mm, e))
}

/// `k` steps of `mm × 10^e`, worked out so that 0.1 + 0.2 is never 0.30000000000000004.
pub fn value(k: i64, mm: i64, e: i32) -> f64 {
    if e >= 0 {
        (k * mm) as f64 * m::pow10(e)
    } else {
        (k * mm) as f64 / m::pow10(-e)
    }
}

fn tidy(v: f64, mm: i64, e: i32) -> f64 {
    let st = value(1, mm, e);
    value(m::round(v / st) as i64, mm, e)
}

/// The unit and count of time ticks nearest `count` over the span.
pub fn time_step(lo: f64, hi: f64, count: usize) -> (u32, i64, f64) {
    let target = (hi - lo) / count.max(1) as f64;
    let mut best = STEPS[0];
    let mut miss = f64::INFINITY;
    for s in STEPS {
        let d = m::abs(m::ln(s.2 / target));
        if d < miss {
            miss = d;
            best = *s;
        }
    }
    // Past a year a tick: whole years by nice steps.
    if target > 365.25 * DAY * 1.5 {
        if let Some((mm, e)) = step(0.0, (hi - lo) / (365.25 * DAY), count) {
            let years = value(1, mm, e).max(1.0) as i64;
            return (U_YEAR, years, years as f64 * 365.25 * DAY);
        }
    }
    best
}
