//! What is worked out from the data before it is drawn: stacks, bins, quartiles, densities,
//! moving means, fitted lines, running sums and ranks.

use super::m;
use super::scale;
use alloc::vec;
use alloc::vec::Vec;

/// How stacked layers are laid on one another.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Offset {
    /// From zero: what is above zero up, what is below down.
    Zero,
    /// Each column made to add up to one (100%).
    Expand,
    /// About the middle (a silhouette).
    Center,
    /// About a middle that moves as little as it can: a stream graph (Byron and Wattenberg,
    /// "Stacked Graphs: Geometry & Aesthetics", 2008, the baseline that least wiggles).
    Wiggle,
}

impl Offset {
    pub fn of(s: &str) -> Offset {
        match s {
            "expand" | "percent" | "100%" => Offset::Expand,
            "center" | "silhouette" => Offset::Center,
            "wiggle" | "stream" => Offset::Wiggle,
            _ => Offset::Zero,
        }
    }
}

/// Layers' bottoms and tops: `values[s][i]` is layer `s` at column `i` (NaN is nothing).
pub fn stack(values: &[Vec<f64>], offset: Offset) -> Vec<(Vec<f64>, Vec<f64>)> {
    let layers = values.len();
    let n = values.first().map_or(0, |v| v.len());
    let mut out: Vec<(Vec<f64>, Vec<f64>)> = (0..layers).map(|_| (vec![0.0; n], vec![0.0; n])).collect();
    let v = |s: usize, i: usize| {
        let x = values[s][i];
        if x.is_nan() {
            0.0
        } else {
            x
        }
    };
    if offset == Offset::Zero {
        for i in 0..n {
            let (mut up, mut down) = (0.0, 0.0);
            for s in 0..layers {
                let x = v(s, i);
                if x >= 0.0 {
                    out[s].0[i] = up;
                    up += x;
                    out[s].1[i] = up;
                } else {
                    out[s].0[i] = down;
                    down += x;
                    out[s].1[i] = down;
                }
            }
        }
        return out;
    }
    // The others stack magnitudes from a baseline of their own.
    let total: Vec<f64> = (0..n).map(|i| (0..layers).map(|s| m::abs(v(s, i))).sum()).collect();
    let mut base = vec![0.0; n];
    match offset {
        Offset::Center => {
            for i in 0..n {
                base[i] = -total[i] / 2.0;
            }
        }
        Offset::Wiggle => {
            if n > 0 {
                // g0' = -1/(L+1) Σ (L - s) f_s', summed over the columns.
                for i in 1..n {
                    let mut d = 0.0;
                    for s in 0..layers {
                        d += (layers - s) as f64 * (m::abs(v(s, i)) - m::abs(v(s, i - 1)));
                    }
                    base[i] = base[i - 1] - d / (layers + 1) as f64;
                }
                // Then the whole moved so that its middle rides on zero, on average.
                let mean: f64 = (0..n).map(|i| base[i] + total[i] / 2.0).sum::<f64>() / n as f64;
                for b in &mut base {
                    *b -= mean;
                }
            }
        }
        _ => {}
    }
    for i in 0..n {
        let mut at = base[i];
        let k = if offset == Offset::Expand && total[i] > 0.0 { 1.0 / total[i] } else { 1.0 };
        for s in 0..layers {
            out[s].0[i] = at;
            at += m::abs(v(s, i)) * k;
            out[s].1[i] = at;
        }
    }
    out
}

/// A rule for the width of a histogram's bins.
#[derive(Clone, Copy, Debug)]
pub enum Bins {
    /// ⌈log₂ n⌉ + 1 bins (Sturges, 1926).
    Sturges,
    /// Width 2·IQR·n^(-1/3) (Freedman and Diaconis, 1981).
    Fd,
    Width(f64),
    Count(usize),
}

/// Bins over the values: their edges (a nice step), and how many values fall in each.
pub fn bin(xs: &[f64], rule: Bins) -> (Vec<f64>, Vec<f64>) {
    let mut v: Vec<f64> = xs.iter().copied().filter(|x| !x.is_nan()).collect();
    m::sort(&mut v);
    let n = v.len();
    if n == 0 {
        return (Vec::new(), Vec::new());
    }
    let (lo, hi) = (v[0], v[n - 1]);
    if lo == hi {
        return (vec![lo - 0.5, lo + 0.5], vec![n as f64]);
    }
    let width = match rule {
        Bins::Width(w) if w > 0.0 => w,
        Bins::Fd => {
            let iqr = quantile(&v, 0.75) - quantile(&v, 0.25);
            if iqr > 0.0 {
                2.0 * iqr / m::pow(n as f64, 1.0 / 3.0)
            } else {
                (hi - lo) / sturges(n) as f64
            }
        }
        Bins::Count(k) => (hi - lo) / k.max(1) as f64,
        _ => (hi - lo) / sturges(n) as f64,
    };
    // A nice step near that width.
    let count = ((hi - lo) / width).max(1.0) as usize;
    let (mm, e) = match rule {
        Bins::Width(_) => (0, 0),
        _ => scale::step(lo, hi, count).unwrap_or((1, 0)),
    };
    let st = if mm == 0 { width } else { scale::value(1, mm, e) };
    let first = m::floor(lo / st);
    let last = m::floor(hi / st) + 1.0;
    let k = (last - first) as usize;
    let edges: Vec<f64> = (0..=k)
        .map(|i| if mm == 0 { (first + i as f64) * st } else { scale::value(first as i64 + i as i64, mm, e) })
        .collect();
    let mut counts = vec![0.0; k];
    for x in &v {
        let b = (((x - edges[0]) / st) as usize).min(k - 1);
        counts[b] += 1.0;
    }
    (edges, counts)
}

fn sturges(n: usize) -> usize {
    (m::ceil(m::ln(n as f64) / core::f64::consts::LN_2) as usize + 1).max(1)
}

/// The `p`-quantile of sorted values, between the two nearest (the "type 7" of Hyndman and Fan).
pub fn quantile(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return f64::NAN;
    }
    let h = (n - 1) as f64 * m::clamp(p, 0.0, 1.0);
    let lo = m::floor(h) as usize;
    let hi = (lo + 1).min(n - 1);
    sorted[lo] + (h - lo as f64) * (sorted[hi] - sorted[lo])
}

/// A box plot's numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Boxed {
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    /// The whiskers: the furthest values within 1.5 IQR of the box.
    pub lo: f64,
    pub hi: f64,
    pub outliers: Vec<f64>,
    pub mean: f64,
    pub n: usize,
}

pub fn boxed(xs: &[f64]) -> Boxed {
    let mut v: Vec<f64> = xs.iter().copied().filter(|x| !x.is_nan()).collect();
    m::sort(&mut v);
    let q1 = quantile(&v, 0.25);
    let median = quantile(&v, 0.5);
    let q3 = quantile(&v, 0.75);
    let iqr = q3 - q1;
    let (fl, fh) = (q1 - 1.5 * iqr, q3 + 1.5 * iqr);
    let lo = v.iter().copied().find(|x| *x >= fl).unwrap_or(q1);
    let hi = v.iter().rev().copied().find(|x| *x <= fh).unwrap_or(q3);
    let outliers = v.iter().copied().filter(|x| *x < fl || *x > fh).collect();
    let mean = if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 };
    Boxed { q1, median, q3, lo, hi, outliers, mean, n: v.len() }
}

/// A kernel density (Gaussian), at `points` places from the least value to the most: (places,
/// densities). The bandwidth is Silverman's rule unless given. Values are first counted into 512
/// fine bins, so a large sample costs no more than a small one.
pub fn density(xs: &[f64], points: usize, bandwidth: Option<f64>) -> (Vec<f64>, Vec<f64>) {
    let mut v: Vec<f64> = xs.iter().copied().filter(|x| !x.is_nan()).collect();
    m::sort(&mut v);
    let n = v.len();
    if n == 0 || points < 2 {
        return (Vec::new(), Vec::new());
    }
    let mean = v.iter().sum::<f64>() / n as f64;
    let sd = m::sqrt(v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n.max(2) - 1) as f64);
    let iqr = quantile(&v, 0.75) - quantile(&v, 0.25);
    let spread = if iqr > 0.0 { sd.min(iqr / 1.34) } else { sd };
    let h = bandwidth.unwrap_or_else(|| {
        let b = 0.9 * spread * m::pow(n as f64, -0.2);
        if b > 0.0 {
            b
        } else {
            1.0
        }
    });
    let (lo, hi) = (v[0], v[n - 1]);
    let (lo, hi) = if lo == hi { (lo - h, hi + h) } else { (lo, hi) };
    const FINE: usize = 512;
    let w = (hi - lo) / (FINE - 1) as f64;
    let mut counts = vec![0.0; FINE];
    for x in &v {
        // (Linear binning: a value shares itself between its two nearest bins.)
        let p = (x - lo) / w;
        let k = (m::floor(p) as usize).min(FINE - 2);
        let t = p - k as f64;
        counts[k] += 1.0 - t;
        counts[k + 1] += t;
    }
    let places: Vec<f64> = (0..points).map(|i| lo + (hi - lo) * i as f64 / (points - 1) as f64).collect();
    let norm = 1.0 / (n as f64 * h * m::sqrt(2.0 * core::f64::consts::PI));
    let reach = (4.0 * h / w) as i64 + 1;
    let dens = places
        .iter()
        .map(|x| {
            let c = ((x - lo) / w) as i64;
            let mut s = 0.0;
            for k in (c - reach).max(0)..=(c + reach).min(FINE as i64 - 1) {
                let at = lo + k as f64 * w;
                let u = (x - at) / h;
                s += counts[k as usize] * m::exp(-0.5 * u * u);
            }
            s * norm
        })
        .collect();
    (places, dens)
}

/// A trailing mean over `window` values (fewer at the start; NaN passed over).
pub fn moving_mean(xs: &[f64], window: usize) -> Vec<f64> {
    let w = window.max(1);
    let mut out = Vec::with_capacity(xs.len());
    let (mut sum, mut count) = (0.0, 0usize);
    for i in 0..xs.len() {
        if !xs[i].is_nan() {
            sum += xs[i];
            count += 1;
        }
        if i >= w && !xs[i - w].is_nan() {
            sum -= xs[i - w];
            count -= 1;
        }
        out.push(if count > 0 { sum / count as f64 } else { f64::NAN });
    }
    out
}

/// Student's t at 97.5% for so many degrees of freedom: a 95% interval.
pub fn t975(df: usize) -> f64 {
    const T: [f64; 30] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160, 2.145, 2.131,
        2.120, 2.110, 2.101, 2.093, 2.086, 2.080, 2.074, 2.069, 2.064, 2.060, 2.056, 2.052, 2.048, 2.045, 2.042,
    ];
    if df == 0 {
        f64::NAN
    } else if df <= 30 {
        T[df - 1]
    } else {
        1.96 + 2.4 / df as f64
    }
}

/// A straight line by least squares, and the 95% band for its mean: (slope, intercept, places,
/// fitted, low, high), the places `points` evenly from the least x to the most.
pub fn linear_fit(xs: &[f64], ys: &[f64], points: usize) -> Option<(f64, f64, Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>)> {
    let pairs: Vec<(f64, f64)> =
        xs.iter().zip(ys).filter(|(x, y)| !x.is_nan() && !y.is_nan()).map(|(x, y)| (*x, *y)).collect();
    let n = pairs.len();
    if n < 2 {
        return None;
    }
    let mx = pairs.iter().map(|p| p.0).sum::<f64>() / n as f64;
    let my = pairs.iter().map(|p| p.1).sum::<f64>() / n as f64;
    let sxx: f64 = pairs.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    let sxy: f64 = pairs.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    if sxx == 0.0 {
        return None;
    }
    let slope = sxy / sxx;
    let icpt = my - slope * mx;
    let sse: f64 = pairs.iter().map(|p| (p.1 - icpt - slope * p.0) * (p.1 - icpt - slope * p.0)).sum();
    let s = if n > 2 { m::sqrt(sse / (n - 2) as f64) } else { 0.0 };
    let t = if n > 2 { t975(n - 2) } else { 0.0 };
    let (lo, hi) = m::extent(pairs.iter().map(|p| p.0));
    let mut places = Vec::new();
    let (mut fit, mut low, mut high) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..points.max(2) {
        let x = lo + (hi - lo) * i as f64 / (points.max(2) - 1) as f64;
        let y = icpt + slope * x;
        let half = t * s * m::sqrt(1.0 / n as f64 + (x - mx) * (x - mx) / sxx);
        places.push(x);
        fit.push(y);
        low.push(y - half);
        high.push(y + half);
    }
    Some((slope, icpt, places, fit, low, high))
}

/// A locally weighted line (LOESS: Cleveland, 1979): at each place, a straight line fitted to the
/// `span` share of points nearest it, weighted by the tricube of their distance. The band is the
/// fit's residual spread over the neighbourhood's effective count, at 95%. (places, fitted, low,
/// high).
pub fn loess(xs: &[f64], ys: &[f64], span: f64, points: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut pairs: Vec<(f64, f64)> =
        xs.iter().zip(ys).filter(|(x, y)| !x.is_nan() && !y.is_nan()).map(|(x, y)| (*x, *y)).collect();
    {
        let mut o: Vec<usize> = (0..pairs.len()).collect();
        m::order(&mut o, &|i| pairs[i].0);
        pairs = o.iter().map(|i| pairs[*i]).collect();
    }
    let n = pairs.len();
    let mut out = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    if n < 3 {
        return out;
    }
    let k = ((span * n as f64) as usize).clamp(3, n);
    let (lo, hi) = (pairs[0].0, pairs[n - 1].0);
    let points = points.max(2);
    let mut resid = 0.0;
    let mut fits = Vec::new();
    for i in 0..points {
        let x0 = lo + (hi - lo) * i as f64 / (points - 1) as f64;
        // The k nearest: a window slid along the sorted points.
        let mut a = pairs.partition_point(|p| p.0 < x0).saturating_sub(k / 2);
        if a + k > n {
            a = n - k;
        }
        loop {
            if a > 0 && x0 - pairs[a - 1].0 < pairs[a + k - 1].0 - x0 {
                a -= 1;
            } else if a + k < n && pairs[a + k].0 - x0 < x0 - pairs[a].0 {
                a += 1;
            } else {
                break;
            }
        }
        let far = (x0 - pairs[a].0).max(pairs[a + k - 1].0 - x0).max(1e-12) * 1.0001;
        let (mut sw, mut sx, mut sy, mut sxx, mut sxy, mut sw2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for p in &pairs[a..a + k] {
            let d = m::abs(p.0 - x0) / far;
            let w = {
                let t = 1.0 - d * d * d;
                t * t * t
            };
            sw += w;
            sw2 += w * w;
            sx += w * p.0;
            sy += w * p.1;
            sxx += w * p.0 * p.0;
            sxy += w * p.0 * p.1;
        }
        let det = sw * sxx - sx * sx;
        let y = if m::abs(det) > 1e-12 {
            let b = (sw * sxy - sx * sy) / det;
            (sy - b * sx) / sw + b * x0
        } else {
            sy / sw
        };
        let eff = sw * sw / sw2.max(1e-12);
        fits.push((x0, y, eff, a));
    }
    // The residual spread of the whole fit, at the points.
    let mut j = 0;
    for p in &pairs {
        while j + 1 < fits.len() && fits[j + 1].0 < p.0 {
            j += 1;
        }
        let (a, b) = (fits[j], fits[(j + 1).min(fits.len() - 1)]);
        let t = if b.0 > a.0 { (p.0 - a.0) / (b.0 - a.0) } else { 0.0 };
        let y = a.1 + t * (b.1 - a.1);
        resid += (p.1 - y) * (p.1 - y);
    }
    let s = m::sqrt(resid / (n - 2).max(1) as f64);
    for (x, y, eff, _) in fits {
        let half = 1.96 * s / m::sqrt(eff.max(1.0));
        out.0.push(x);
        out.1.push(y);
        out.2.push(y - half);
        out.3.push(y + half);
    }
    out
}

/// Running sums: where each step starts and ends (a waterfall's bars). A `total` row stands from
/// zero to the sum so far, and does not add to it.
pub fn running(xs: &[f64], totals: &[bool]) -> Vec<(f64, f64)> {
    let mut at = 0.0;
    xs.iter()
        .enumerate()
        .map(|(i, x)| {
            if totals.get(i).copied().unwrap_or(false) {
                (0.0, at)
            } else {
                let v = if x.is_nan() { 0.0 } else { *x };
                let from = at;
                at += v;
                (from, at)
            }
        })
        .collect()
}

/// A Pareto order: the rows by value, largest first, and the running share of the whole at each.
pub fn pareto(xs: &[f64]) -> (Vec<usize>, Vec<f64>) {
    let mut order: Vec<usize> = (0..xs.len()).collect();
    m::order(&mut order, &|i| if xs[i].is_nan() { f64::NAN } else { -xs[i] });
    let total: f64 = xs.iter().filter(|x| !x.is_nan()).sum();
    let mut at = 0.0;
    let share = order
        .iter()
        .map(|i| {
            at += if xs[*i].is_nan() { 0.0 } else { xs[*i] };
            if total != 0.0 {
                at / total
            } else {
                0.0
            }
        })
        .collect();
    (order, share)
}

/// Ranks from 1 (the least), ties sharing the mean of their places.
pub fn rank(xs: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..xs.len()).filter(|i| !xs[*i].is_nan()).collect();
    m::order(&mut order, &|i| xs[i]);
    let mut out = vec![f64::NAN; xs.len()];
    let mut i = 0;
    while i < order.len() {
        let mut j = i;
        while j + 1 < order.len() && xs[order[j + 1]] == xs[order[i]] {
            j += 1;
        }
        let r = (i + j) as f64 / 2.0 + 1.0;
        for k in &order[i..=j] {
            out[*k] = r;
        }
        i = j + 1;
    }
    out
}
