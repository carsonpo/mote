//! Sound as samples: making it longer or shorter without changing its pitch
//! (`stretch`), and playing it faster or slower, which changes both
//! (`resample`). One after the other changes the pitch and keeps the length.
//! Channels are separate, each a run of samples from -1 to 1.

use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;

/// A sine good to about one part in 10⁹: `core` has none without `std`.
fn sin(x: f64) -> f64 {
    let turns = x / (2.0 * PI);
    let mut x = (turns - (turns as i64) as f64) * 2.0 * PI;
    if x > PI {
        x -= 2.0 * PI
    } else if x < -PI {
        x += 2.0 * PI
    }
    if x > PI / 2.0 {
        x = PI - x
    } else if x < -PI / 2.0 {
        x = -PI - x
    }
    let s = x * x;
    let mut term = 1.0;
    for k in [210.0, 156.0, 110.0, 72.0, 42.0, 20.0, 6.0] {
        term = 1.0 - s / k * term;
    }
    x * term
}

/// The length of each piece laid down, the step between pieces, and how far
/// either side of the ideal place a piece may be taken from.
const WINDOW: usize = 1536;
const HOP: usize = WINDOW / 2;
const SEEK: usize = 512;
/// Every `STRIDE`th sample is enough to tell which place matches best.
const STRIDE: usize = 4;

/// `chans` made `factor` times as long, at the same pitch. This is WSOLA:
/// the result is built from overlapping windowed pieces of the input, each
/// taken from near where it ideally belongs but nudged to where it best
/// continues the piece before, so that waves line up instead of beating.
/// The nudge is found on the channels' sum and used for all of them, which
/// keeps them in step with each other.
pub fn stretch(chans: &[Vec<f32>], factor: f64) -> Vec<Vec<f32>> {
    let n = chans.first().map_or(0, |c| c.len());
    if n < 2 * WINDOW || !(0.05..=20.0).contains(&factor) || (factor - 1.0).abs() < 1e-9 {
        return chans.to_vec();
    }
    let len = (n as f64 * factor + 0.5) as usize;
    let mono: Vec<f32> = (0..n).map(|i| chans.iter().map(|c| c[i]).sum()).collect();
    // A raised cosine: two of them half a window apart add up to one.
    let window: Vec<f32> =
        (0..WINDOW).map(|i| (0.5 - 0.5 * sin(2.0 * PI * i as f64 / WINDOW as f64 + PI / 2.0)) as f32).collect();
    let mut out: Vec<Vec<f32>> = chans.iter().map(|_| vec![0.0; len + WINDOW]).collect();
    let last = n - WINDOW;
    let mut pos = 0;
    let mut k = 0;
    while k * HOP < len {
        if k > 0 {
            let ideal = ((k * HOP) as f64 / factor + 0.5) as usize;
            // What would follow the last piece if nothing were changed.
            let natural = pos + HOP;
            pos = ideal.min(last);
            if natural <= last {
                let (lo, hi) = (ideal.saturating_sub(SEEK).min(last), (ideal + SEEK).min(last));
                if (lo..=hi).contains(&natural) {
                    pos = natural;
                } else {
                    let want = &mono[natural..natural + WINDOW];
                    let mut best = -1.0f32;
                    for at in lo..=hi {
                        let have = &mono[at..at + WINDOW];
                        let (mut dot, mut power) = (0.0f32, 1e-9f32);
                        for i in (0..WINDOW).step_by(STRIDE) {
                            dot += want[i] * have[i];
                            power += have[i] * have[i];
                        }
                        // The likeness squared, so that no root is needed.
                        let score = if dot > 0.0 { dot * dot / power } else { 0.0 };
                        if score > best {
                            (best, pos) = (score, at);
                        }
                    }
                }
            }
        }
        for (o, c) in out.iter_mut().zip(chans) {
            for i in 0..WINDOW {
                // The first piece starts whole: there is none before it to add to.
                let w = if k == 0 && i < HOP { 1.0 } else { window[i] };
                o[k * HOP + i] += c[pos + i] * w;
            }
        }
        k += 1;
    }
    out.iter_mut().for_each(|o| o.truncate(len));
    out
}

/// `chans` played `ratio` times as fast: shorter and higher for a ratio
/// over one. What would be too high to keep is filtered out first.
pub fn resample(chans: &[Vec<f32>], ratio: f64) -> Vec<Vec<f32>> {
    if !(0.05..=20.0).contains(&ratio) || (ratio - 1.0).abs() < 1e-9 {
        return chans.to_vec();
    }
    // A low-pass filter: a windowed sinc that passes up to 0.45 / ratio of
    // the sample rate.
    const TAPS: usize = 63;
    let mut filter = [0f32; TAPS];
    if ratio > 1.0 {
        let cut = 0.9 / ratio;
        let mut sum = 0.0;
        for (i, f) in filter.iter_mut().enumerate() {
            let x = i as f64 - (TAPS / 2) as f64;
            let sinc = if x == 0.0 { cut } else { sin(PI * cut * x) / (PI * x) };
            let hann = 0.5 - 0.5 * sin(2.0 * PI * (i as f64 + 0.5) / TAPS as f64 + PI / 2.0);
            *f = (sinc * hann) as f32;
            sum += *f;
        }
        filter.iter_mut().for_each(|f| *f /= sum);
    }
    chans
        .iter()
        .map(|c| {
            let n = c.len();
            let low: Vec<f32>;
            let c: &[f32] = if ratio > 1.0 {
                low = (0..n)
                    .map(|i| {
                        let mut v = 0.0;
                        for (k, f) in filter.iter().enumerate() {
                            if let Some(x) = (i + k).checked_sub(TAPS / 2).and_then(|j| c.get(j)) {
                                v += x * f;
                            }
                        }
                        v
                    })
                    .collect();
                &low
            } else {
                c
            };
            let at = |i: isize| c[i.clamp(0, n as isize - 1) as usize];
            let len = if n == 0 { 0 } else { (n as f64 / ratio + 0.5) as usize };
            (0..len)
                .map(|i| {
                    // A curve through the four samples around the place.
                    let p = i as f64 * ratio;
                    let (j, t) = (p as isize, (p - (p as isize) as f64) as f32);
                    let (a, b, c, d) = (at(j - 1), at(j), at(j + 1), at(j + 2));
                    let (c1, c2, c3) = (0.5 * (c - a), a - 2.5 * b + 2.0 * c - 0.5 * d, 0.5 * (d - a) + 1.5 * (b - c));
                    ((c3 * t + c2) * t + c1) * t + b
                })
                .collect()
        })
        .collect()
}

/// Stretched by `factor`, then played `ratio` times as fast. For a pitch
/// `p` times higher at `speed` times the pace: `process(c, p / speed, p)`.
pub fn process(chans: &[Vec<f32>], factor: f64, ratio: f64) -> Vec<Vec<f32>> {
    resample(&stretch(chans, factor), ratio)
}
