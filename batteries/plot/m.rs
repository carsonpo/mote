//! The arithmetic `core` lacks without `std`: floor and the rest, roots, logarithms, powers and
//! the circle's functions. Compiled into the compiler's tests (with `std`) the rounding and the
//! root are the standard library's.

use core::f64::consts::{FRAC_PI_2, LN_10, LN_2, PI};

#[cfg(not(test))]
pub fn floor(x: f64) -> f64 {
    // (Past 2^52 every float is whole already.)
    if !(abs(x) < 4503599627370496.0) {
        return x;
    }
    let t = x as i64 as f64;
    if t > x {
        t - 1.0
    } else {
        t
    }
}
#[cfg(not(test))]
pub fn ceil(x: f64) -> f64 {
    -floor(-x)
}
#[cfg(not(test))]
pub fn trunc(x: f64) -> f64 {
    if !(abs(x) < 4503599627370496.0) {
        return x;
    }
    x as i64 as f64
}
/// A square root: a first guess from the exponent, then Newton's method.
#[cfg(not(test))]
pub fn sqrt(x: f64) -> f64 {
    if !(x > 0.0) || x.is_infinite() {
        return if x == 0.0 || x.is_infinite() { x } else { f64::NAN };
    }
    let mut r = f64::from_bits((x.to_bits() >> 1) + (1023u64 << 51));
    for _ in 0..6 {
        r = 0.5 * (r + x / r);
    }
    r
}
#[cfg(test)]
pub fn floor(x: f64) -> f64 {
    x.floor()
}
#[cfg(test)]
pub fn ceil(x: f64) -> f64 {
    x.ceil()
}
#[cfg(test)]
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}
#[cfg(test)]
pub fn trunc(x: f64) -> f64 {
    x.trunc()
}

/// Half away from zero.
pub fn round(x: f64) -> f64 {
    if x < 0.0 {
        -floor(-x + 0.5)
    } else {
        floor(x + 0.5)
    }
}

pub fn abs(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & !(1u64 << 63))
}

pub fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}

/// The natural logarithm (NaN for a number below zero, minus infinity at zero).
pub fn ln(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_infinite() {
        return x;
    }
    let mut bits = x.to_bits();
    let mut e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    // (A number too small to have an exponent of its own is taken up first.)
    if e == -1023 {
        bits = (x * 4503599627370496.0).to_bits();
        e = ((bits >> 52) & 0x7ff) as i64 - 1023 - 52;
    }
    // The mantissa, taken to between √½ and √2, where the series is quick.
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > core::f64::consts::SQRT_2 {
        m *= 0.5;
        e += 1;
    }
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let (mut sum, mut term, mut k) = (0.0, t, 1.0);
    for _ in 0..30 {
        sum += term / k;
        term *= t2;
        k += 2.0;
    }
    2.0 * sum + e as f64 * LN_2
}

pub fn log10(x: f64) -> f64 {
    let v = ln(x) / LN_10;
    // (Powers of ten come out whole.)
    let r = round(v);
    if abs(v - r) < 1e-12 {
        r
    } else {
        v
    }
}

pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.0 {
        return f64::INFINITY;
    }
    if x < -745.0 {
        return 0.0;
    }
    let k = round(x / LN_2);
    let r = x - k * LN_2;
    let (mut sum, mut term) = (1.0, 1.0);
    for i in 1..28 {
        term *= r / i as f64;
        sum += term;
    }
    // 2^k, in two steps where it would leave the exponent's range.
    let k = k as i64;
    if k < -1020 {
        return sum * f64::from_bits(((k + 1023 + 60) as u64) << 52) * f64::from_bits(((1023 - 60) as u64) << 52);
    }
    sum * f64::from_bits(((k + 1023) as u64) << 52)
}

/// `x` to the power `y`; a negative `x` only to a whole power.
pub fn pow(x: f64, y: f64) -> f64 {
    if y == 0.0 {
        return 1.0;
    }
    if y == 1.0 {
        return x;
    }
    if x == 0.0 {
        return if y > 0.0 { 0.0 } else { f64::INFINITY };
    }
    if x < 0.0 {
        if y == trunc(y) {
            let v = exp(y * ln(-x));
            return if (y as i64) % 2 == 0 { v } else { -v };
        }
        return f64::NAN;
    }
    // Whole powers of ten stay exact.
    if x == 10.0 && y == trunc(y) && abs(y) <= 22.0 {
        let mut v = 1.0;
        for _ in 0..(abs(y) as i32) {
            v *= 10.0;
        }
        return if y < 0.0 { 1.0 / v } else { v };
    }
    exp(y * ln(x))
}

/// Ten to a whole power, exactly where a float can hold it.
pub fn pow10(k: i32) -> f64 {
    pow(10.0, k as f64)
}

/// The sine and the cosine together, the angle first brought within a quarter turn.
pub fn sincos(x: f64) -> (f64, f64) {
    if !x.is_finite() {
        return (f64::NAN, f64::NAN);
    }
    let q = round(x / FRAC_PI_2);
    let r = x - q * FRAC_PI_2;
    let r2 = r * r;
    let (mut s, mut c, mut ts, mut tc) = (r, 1.0, r, 1.0);
    for i in 1..12 {
        let n = (2 * i) as f64;
        ts *= -r2 / (n * (n + 1.0));
        tc *= -r2 / ((n - 1.0) * n);
        s += ts;
        c += tc;
    }
    match (q as i64).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

pub fn sin(x: f64) -> f64 {
    sincos(x).0
}
pub fn cos(x: f64) -> f64 {
    sincos(x).1
}

/// The arc tangent, from the series near zero after halving the angle twice.
pub fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x < 0.0 {
        return -atan(-x);
    }
    if x > 1.0 {
        return FRAC_PI_2 - atan(1.0 / x);
    }
    // atan(x) = 2 atan(x / (1 + √(1 + x²))), twice: the argument is then under 0.2.
    let mut y = x;
    for _ in 0..2 {
        y /= 1.0 + sqrt(1.0 + y * y);
    }
    let y2 = y * y;
    let (mut sum, mut term, mut k) = (0.0, y, 1.0);
    for _ in 0..16 {
        sum += term / k;
        term *= -y2;
        k += 2.0;
    }
    4.0 * sum
}

pub fn atan2(y: f64, x: f64) -> f64 {
    if x > 0.0 {
        atan(y / x)
    } else if x < 0.0 {
        if y >= 0.0 {
            atan(y / x) + PI
        } else {
            atan(y / x) - PI
        }
    } else if y > 0.0 {
        FRAC_PI_2
    } else if y < 0.0 {
        -FRAC_PI_2
    } else {
        0.0
    }
}

/// The least and the most of numbers, NaN passed over; (NaN, NaN) for none.
pub fn extent(xs: impl Iterator<Item = f64>) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::NAN, f64::NAN);
    for v in xs {
        if v.is_nan() {
            continue;
        }
        if !(v >= lo) {
            lo = v;
        }
        if !(v <= hi) {
            hi = v;
        }
    }
    (lo, hi)
}

/// `a` before `b`: rising, NaN last.
fn before(a: f64, b: f64) -> bool {
    a <= b || b.is_nan()
}

/// Sorts numbers rising (NaN last), stably. One sort for the whole battery, so that the code of a
/// sort is not made again for every kind of thing sorted.
pub fn sort(v: &mut [f64]) {
    let n = v.len();
    let mut tmp = alloc::vec![0.0; n];
    let mut w = 1;
    while w < n {
        let mut i = 0;
        while i < n {
            let (mid, end) = ((i + w).min(n), (i + 2 * w).min(n));
            let (mut a, mut b, mut k) = (i, mid, i);
            while a < mid && b < end {
                if before(v[a], v[b]) {
                    tmp[k] = v[a];
                    a += 1;
                } else {
                    tmp[k] = v[b];
                    b += 1;
                }
                k += 1;
            }
            tmp[k..k + mid - a].copy_from_slice(&v[a..mid]);
            k += mid - a;
            tmp[k..k + end - b].copy_from_slice(&v[b..end]);
            i = end;
        }
        v.copy_from_slice(&tmp);
        w *= 2;
    }
}

/// Sorts places by a number each has, rising (NaN last), stably.
pub fn order(idx: &mut [usize], key: &dyn Fn(usize) -> f64) {
    let keys: alloc::vec::Vec<f64> = idx.iter().map(|i| key(*i)).collect();
    let mut pos: alloc::vec::Vec<usize> = (0..idx.len()).collect();
    let n = pos.len();
    let mut tmp = alloc::vec![0usize; n];
    let mut w = 1;
    while w < n {
        let mut i = 0;
        while i < n {
            let (mid, end) = ((i + w).min(n), (i + 2 * w).min(n));
            let (mut a, mut b, mut k) = (i, mid, i);
            while a < mid && b < end {
                if before(keys[pos[a]], keys[pos[b]]) {
                    tmp[k] = pos[a];
                    a += 1;
                } else {
                    tmp[k] = pos[b];
                    b += 1;
                }
                k += 1;
            }
            tmp[k..k + mid - a].copy_from_slice(&pos[a..mid]);
            k += mid - a;
            tmp[k..k + end - b].copy_from_slice(&pos[b..end]);
            i = end;
        }
        pos.copy_from_slice(&tmp);
        w *= 2;
    }
    let was: alloc::vec::Vec<usize> = idx.to_vec();
    for (k, p) in pos.iter().enumerate() {
        idx[k] = was[*p];
    }
}
