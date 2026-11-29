//! Colour spaces of the kind photographs are kept in: three primaries, a
//! white point, and a curve for each channel. Reads an ICC profile of that
//! kind (a matrix and three curves; or grey with one), writes one, and takes
//! a picture from one space to another through linear light.
//!
//! Profiles that are tables of colours (printers, CMYK, Lab) are kept and
//! passed on as bytes, and not converted.

use super::{Error, Image};
use alloc::vec;
use alloc::vec::Vec;

// `core` has no logarithm and no power.

/// The natural logarithm of a positive number.
#[inline(never)]
pub fn ln(x: f64) -> f64 {
    let bits = x.to_bits();
    let mut e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    // The mantissa, taken to between √½ and √2, where the series is quick.
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > core::f64::consts::SQRT_2 {
        m *= 0.5;
        e += 1;
    }
    let t = (m - 1.0) / (m + 1.0);
    let (mut sum, mut term, mut k) = (0.0, t, 1.0);
    for _ in 0..24 {
        sum += term / k;
        term *= t * t;
        k += 2.0;
    }
    2.0 * sum + e as f64 * core::f64::consts::LN_2
}

#[inline(never)]
pub fn exp(x: f64) -> f64 {
    let k = (x / core::f64::consts::LN_2 + if x < 0.0 { -0.5 } else { 0.5 }) as i64;
    if k < -1000 {
        return 0.0;
    }
    let r = x - k as f64 * core::f64::consts::LN_2;
    let (mut sum, mut term) = (1.0, 1.0);
    for i in 1..24 {
        term *= r / i as f64;
        sum += term;
    }
    sum * f64::from_bits(((k.min(1000) + 1023) as u64) << 52)
}

#[inline(never)]
pub fn pow(x: f64, y: f64) -> f64 {
    if x <= 0.0 {
        0.0
    } else if y == 1.0 {
        x
    } else {
        exp(y * ln(x))
    }
}

type Matrix = [[f64; 3]; 3];

#[inline(never)]
fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

#[inline(never)]
fn apply(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

#[inline(never)]
fn invert(m: &Matrix) -> Matrix {
    let c = |i: usize, j: usize| {
        m[(i + 1) % 3][(j + 1) % 3] * m[(i + 2) % 3][(j + 2) % 3]
            - m[(i + 1) % 3][(j + 2) % 3] * m[(i + 2) % 3][(j + 1) % 3]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = c(j, i) / det;
        }
    }
    out
}

/// What a stored value is in light. `Para` is ICC's parametric curve at its
/// fullest: (a·x + b)^g + e at and above d, c·x + f below it.
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Para {
        g: f64,
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        e: f64,
        f: f64,
    },
    /// Evenly spaced from 0 to 1.
    Table(Vec<u16>),
}

impl Curve {
    #[inline(never)]
    pub fn gamma(g: f64) -> Curve {
        Curve::Para { g, a: 1.0, b: 0.0, c: 0.0, d: 0.0, e: 0.0, f: 0.0 }
    }

    /// sRGB's: a straight toe, then a power of 2.4.
    #[inline(never)]
    pub fn srgb() -> Curve {
        Curve::Para { g: 2.4, a: 1.0 / 1.055, b: 0.055 / 1.055, c: 1.0 / 12.92, d: 0.04045, e: 0.0, f: 0.0 }
    }

    /// Stored (0 to 1) to light.
    #[inline(never)]
    pub fn light(&self, x: f64) -> f64 {
        match self {
            Curve::Para { g, a, b, c, d, e, f } => {
                if x >= *d {
                    pow(a * x + b, *g) + e
                } else {
                    c * x + f
                }
            }
            Curve::Table(t) => {
                let at = x.clamp(0.0, 1.0) * (t.len() - 1) as f64;
                let i = (at as usize).min(t.len() - 2);
                (t[i] as f64 + (t[i + 1] as f64 - t[i] as f64) * (at - i as f64)) / 65535.0
            }
        }
    }

    /// Light to stored: the curve backwards.
    #[inline(never)]
    pub fn stored(&self, y: f64) -> f64 {
        match self {
            Curve::Para { g, a, b, c, d, e, f } => {
                let x = if *d <= 0.0 || y >= pow(a * d + b, *g) + e {
                    (pow(y - e, 1.0 / g) - b) / a
                } else if *c != 0.0 {
                    (y - f) / c
                } else {
                    0.0
                };
                x.clamp(0.0, 1.0)
            }
            // A table is searched: it only ever rises.
            Curve::Table(_) => {
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..24 {
                    let mid = (lo + hi) / 2.0;
                    if self.light(mid) < y {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                (lo + hi) / 2.0
            }
        }
    }
}

/// A colour space: its primaries as XYZ under D50 (a column each for red,
/// green and blue: what an ICC profile stores), and a curve for each.
#[derive(Clone, Debug)]
pub struct Space {
    pub to_xyz: Matrix,
    pub curves: [Curve; 3],
    /// What takes its own white to D50.
    adapt: Matrix,
}

/// D50 as ICC profiles write it.
const D50: [f64; 3] = [0.964202880859375, 1.0, 0.8249053955078125];
const D65: [f64; 2] = [0.3127, 0.3290];
const BRADFORD: Matrix = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];

/// The spaces with names: red, green, blue and white as x and y; the power of
/// the curve (0: sRGB's own); what its profile calls itself.
const NAMED: [(&str, [f64; 8], f64, &str); 4] = [
    ("srgb", [0.64, 0.33, 0.30, 0.60, 0.15, 0.06, D65[0], D65[1]], 0.0, "sRGB"),
    ("display-p3", [0.68, 0.32, 0.265, 0.69, 0.15, 0.06, D65[0], D65[1]], 0.0, "Display P3"),
    (
        "adobe-rgb",
        [0.64, 0.33, 0.21, 0.71, 0.15, 0.06, D65[0], D65[1]],
        563.0 / 256.0,
        "Compatible with Adobe RGB (1998)",
    ),
    ("prophoto", [0.7347, 0.2653, 0.1596, 0.8404, 0.0366, 0.0001, 0.3457, 0.3585], 1.8, "ProPhoto RGB"),
];
const LINEAR: [&str; 4] = ["linear-srgb", "linear-display-p3", "linear-adobe-rgb", "linear-prophoto"];

impl Space {
    /// From primaries and a white point (x and y each), with one curve for all three.
    #[inline(never)]
    pub fn from_xy(c: [f64; 8], curve: Curve) -> Space {
        let xyz = |x: f64, y: f64| [x / y, 1.0, (1.0 - x - y) / y];
        let (r, g, b, white) = (xyz(c[0], c[1]), xyz(c[2], c[3]), xyz(c[4], c[5]), xyz(c[6], c[7]));
        let mut m = [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]];
        // Each primary as bright as makes the three add up to white.
        let scale = apply(&invert(&m), white);
        for row in &mut m {
            for (v, s) in row.iter_mut().zip(scale) {
                *v *= s;
            }
        }
        // Bradford's adaptation from its white to D50.
        let (from, to) = (apply(&BRADFORD, white), apply(&BRADFORD, D50));
        let mut gain = [[0.0; 3]; 3];
        for i in 0..3 {
            gain[i][i] = to[i] / from[i];
        }
        let adapt = mul(&invert(&BRADFORD), &mul(&gain, &BRADFORD));
        Space { to_xyz: mul(&adapt, &m), curves: [curve.clone(), curve.clone(), curve], adapt }
    }

    /// "srgb", "display-p3", "adobe-rgb", "prophoto", or one of them after "linear-".
    #[inline(never)]
    pub fn named(name: &str) -> Option<Space> {
        let (base, linear) = match name.strip_prefix("linear-") {
            Some(b) => (b, true),
            None => (name, false),
        };
        let (_, xy, power, _) = NAMED.iter().find(|n| n.0 == base)?;
        let curve = if linear {
            Curve::gamma(1.0)
        } else if *power == 0.0 {
            Curve::srgb()
        } else {
            Curve::gamma(*power)
        };
        Some(Space::from_xy(*xy, curve))
    }

    /// What a PNG's gAMA (as the power that takes stored to light) and cHRM
    /// (white, red, green, blue) describe.
    #[inline(never)]
    pub fn from_png(power: f64, c: [f64; 8]) -> Space {
        // 1/2.2 (45455) is how sRGB is written when only a gamma can be.
        let curve = if (power - 2.2).abs() < 0.0001 { Curve::srgb() } else { Curve::gamma(power) };
        Space::from_xy([c[2], c[3], c[4], c[5], c[6], c[7], c[0], c[1]], curve)
    }

    /// Its name, if it is one of the named ones (as near as profiles round).
    #[inline(never)]
    pub fn name(&self) -> Option<&'static str> {
        for (i, n) in NAMED.iter().enumerate() {
            for name in [n.0, LINEAR[i]] {
                let known = Space::named(name)?;
                let near = (0..9).all(|k| (self.to_xyz[k / 3][k % 3] - known.to_xyz[k / 3][k % 3]).abs() < 0.004);
                let alike = (0..3).all(|c| {
                    [0.03, 0.1, 0.25, 0.5, 0.75, 0.9]
                        .iter()
                        .all(|&x| (self.curves[c].light(x) - known.curves[c].light(x)).abs() < 0.002)
                });
                if near && alike {
                    return Some(name);
                }
            }
        }
        None
    }

    /// The space an ICC profile describes, if it is a matrix and curves.
    #[inline(never)]
    pub fn parse(icc: &[u8]) -> Result<Space, Error> {
        let be32 = |at: usize| icc.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let fixed = |at: usize| be32(at).map(|v| v as i32 as f64 / 65536.0);
        let tag = |name: &[u8; 4]| -> Option<usize> {
            let n = be32(128)? as usize;
            (0..n.min(200))
                .map(|i| 132 + 12 * i)
                .find(|&e| icc.get(e..e + 4) == Some(name))
                .and_then(|e| be32(e + 4))
                .map(|v| v as usize)
        };
        let xyz = |name: &[u8; 4]| -> Option<[f64; 3]> {
            let at = tag(name)?;
            Some([fixed(at + 8)?, fixed(at + 12)?, fixed(at + 16)?])
        };
        let curve = |name: &[u8; 4]| -> Option<Curve> {
            let at = tag(name)?;
            match icc.get(at..at + 4)? {
                b"curv" => {
                    let n = be32(at + 8)? as usize;
                    Some(match n {
                        0 => Curve::gamma(1.0),
                        1 => Curve::gamma(icc.get(at + 12).map(|&b| b as f64)? + *icc.get(at + 13)? as f64 / 256.0),
                        _ => Curve::Table(
                            icc.get(at + 12..at + 12 + 2 * n)?
                                .chunks_exact(2)
                                .map(|b| u16::from_be_bytes([b[0], b[1]]))
                                .collect(),
                        ),
                    })
                }
                b"para" => {
                    let kind = icc.get(at + 8..at + 10).map(|b| u16::from_be_bytes([b[0], b[1]]))?;
                    let p = |i: usize| fixed(at + 12 + 4 * i);
                    let (g, mut a, mut b, mut c, mut d, mut e, mut f) = (p(0)?, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                    if kind >= 1 {
                        (a, b) = (p(1)?, p(2)?);
                        d = -b / a;
                    }
                    match kind {
                        0 | 1 => {}
                        2 => (e, f) = (p(3)?, p(3)?),
                        3 => (c, d) = (p(3)?, p(4)?),
                        4 => (c, d, e, f) = (p(3)?, p(4)?, p(5)?, p(6)?),
                        _ => return None,
                    }
                    Some(Curve::Para { g, a, b, c, d, e, f })
                }
                _ => None,
            }
        };
        let read = || -> Option<Space> {
            match icc.get(16..20)? {
                b"RGB " => {
                    let (r, g, b) = (xyz(b"rXYZ")?, xyz(b"gXYZ")?, xyz(b"bXYZ")?);
                    Some(Space {
                        to_xyz: [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]],
                        curves: [curve(b"rTRC")?, curve(b"gTRC")?, curve(b"bTRC")?],
                        adapt: [[0.0; 3]; 3],
                    })
                }
                // Grey: equal parts make its white, whatever primaries are used to say so.
                b"GRAY" => {
                    let k = curve(b"kTRC")?;
                    let mut s = Space::named("srgb")?;
                    s.curves = [k.clone(), k.clone(), k];
                    Some(s)
                }
                _ => None,
            }
        };
        read().ok_or(Error::Profile)
    }

    /// An ICC profile (version 4) that says what this space is: the smallest that is whole.
    #[inline(never)]
    pub fn icc(&self, title: &str) -> Vec<u8> {
        fn fixed(v: f64) -> [u8; 4] {
            ((v * 65536.0 + if v < 0.0 { -0.5 } else { 0.5 }) as i32).to_be_bytes()
        }
        fn text(s: &str) -> Vec<u8> {
            // One record, in English: its length in bytes and where it starts, then UTF-16.
            let mut t = b"mluc\0\0\0\0\0\0\0\x01\0\0\0\x0cenUS".to_vec();
            t.extend((2 * s.len() as u32).to_be_bytes());
            t.extend(28u32.to_be_bytes());
            t.extend(s.bytes().flat_map(|b| [0, b]));
            t
        }
        fn xyz(v: [f64; 3]) -> Vec<u8> {
            let mut t = b"XYZ \0\0\0\0".to_vec();
            v.iter().for_each(|&c| t.extend(fixed(c)));
            t
        }
        let column = |j: usize| xyz([self.to_xyz[0][j], self.to_xyz[1][j], self.to_xyz[2][j]]);
        let mut curve = b"para\0\0\0\0".to_vec();
        match &self.curves[0] {
            Curve::Para { g, a, b, c, d, .. } if *c != 0.0 || *d != 0.0 => {
                curve.extend([0, 3, 0, 0]);
                [g, a, b, c, d].iter().for_each(|&&v| curve.extend(fixed(v)));
            }
            Curve::Para { g, .. } => {
                curve.extend([0, 0, 0, 0]);
                curve.extend(fixed(*g));
            }
            Curve::Table(_) => {
                curve.extend([0, 0, 0, 0]);
                curve.extend(fixed(2.2));
            }
        }
        let mut adapt = b"sf32\0\0\0\0".to_vec();
        self.adapt.iter().flatten().for_each(|&v| adapt.extend(fixed(v)));
        let tags: [(&[u8; 4], Vec<u8>); 10] = [
            (b"desc", text(title)),
            (b"cprt", text("No copyright: use freely")),
            (b"wtpt", xyz(D50)),
            (b"chad", adapt),
            (b"rXYZ", column(0)),
            (b"gXYZ", column(1)),
            (b"bXYZ", column(2)),
            (b"rTRC", curve),
            (b"gTRC", Vec::new()),
            (b"bTRC", Vec::new()),
        ];
        let mut out = vec![0u8; 128];
        out[8..12].copy_from_slice(&[4, 0x20, 0, 0]);
        out[12..24].copy_from_slice(b"mntrRGB XYZ ");
        // A date: the first of January 2026.
        out[24..36].copy_from_slice(&[0x07, 0xea, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
        out[36..40].copy_from_slice(b"acsp");
        for (i, v) in D50.iter().enumerate() {
            out[68 + 4 * i..72 + 4 * i].copy_from_slice(&fixed(*v));
        }
        out.extend((tags.len() as u32).to_be_bytes());
        let mut at = 132 + 12 * tags.len();
        let mut body = Vec::new();
        // The three curves are one.
        let mut shared = (0u32, 0u32);
        for (name, data) in &tags {
            out.extend(*name);
            if data.is_empty() {
                out.extend(shared.0.to_be_bytes());
                out.extend(shared.1.to_be_bytes());
                continue;
            }
            shared = (at as u32, data.len() as u32);
            out.extend(shared.0.to_be_bytes());
            out.extend(shared.1.to_be_bytes());
            body.extend_from_slice(data);
            body.resize(body.len().next_multiple_of(4), 0);
            at = 132 + 12 * tags.len() + body.len();
        }
        out.extend(body);
        let size = (out.len() as u32).to_be_bytes();
        out[..4].copy_from_slice(&size);
        out
    }
}

/// The profile of a named space, and what it calls itself.
#[inline(never)]
pub fn profile(name: &str) -> Option<Vec<u8>> {
    let space = Space::named(name)?;
    let i = NAMED.iter().position(|n| name.ends_with(n.0))?;
    let mut title = alloc::string::String::from(if name.starts_with("linear-") { "Linear " } else { "" });
    title.push_str(NAMED[i].3);
    Some(space.icc(&title))
}

/// What a profile calls itself, as plain letters.
#[inline(never)]
pub fn title(icc: &[u8]) -> Vec<u8> {
    let be32 = |at: usize| icc.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let find = || -> Option<Vec<u8>> {
        let n = be32(128)?;
        let e = (0..n.min(200)).map(|i| 132 + 12 * i).find(|&e| icc.get(e..e + 4) == Some(b"desc"))?;
        let at = be32(e + 4)?;
        match icc.get(at..at + 4)? {
            b"desc" => {
                let n = be32(at + 8)?;
                Some(icc.get(at + 12..at + 12 + n)?.to_vec())
            }
            b"mluc" => {
                let (n, from) = (be32(at + 20)?, be32(at + 24)?);
                Some(
                    icc.get(at + from..at + from + n)?
                        .chunks_exact(2)
                        .map(|c| if c[0] == 0 { c[1] } else { b'?' })
                        .collect(),
                )
            }
            _ => None,
        }
    };
    let mut t = find().unwrap_or_default();
    t.retain(|&b| (32..127).contains(&b));
    t
}

/// The name a profile goes by here: one of the named spaces if that is what
/// it describes, else what it calls itself.
#[inline(never)]
pub fn name(icc: &[u8]) -> Vec<u8> {
    match Space::parse(icc).ok().and_then(|s| s.name()) {
        Some(n) => n.as_bytes().to_vec(),
        None => title(icc),
    }
}

/// What a decoded picture carries of its file's colour: the space's name,
/// and its profile. A grey profile does not suit a picture that is RGB
/// now: it becomes the named space it amounts to, or an RGB profile with its
/// curve (if the curve is a formula; a table's is dropped, and only named).
#[inline(never)]
pub fn carried(icc: Option<Vec<u8>>, space: &str) -> (Vec<u8>, Option<Vec<u8>>) {
    let Some(icc) = icc else { return (space.as_bytes().to_vec(), None) };
    let said = name(&icc);
    if icc.get(16..20) != Some(b"GRAY") {
        return (said, Some(icc));
    }
    let made = match Space::parse(&icc) {
        Ok(s) if s.name().is_none() && matches!(s.curves[0], Curve::Para { .. }) => {
            Some(s.icc(core::str::from_utf8(&said).unwrap_or("Grey")))
        }
        _ => None,
    };
    (said, made)
}

/// Takes a picture from one space to another: each sample to light by its
/// curve, the three mixed by the matrix between the two sets of primaries,
/// and back by the other curve. What the other space cannot hold is cut off
/// at its edge. Alpha is left alone.
#[inline(never)]
pub fn convert(mut im: Image, from: &Space, to: &Space) -> Image {
    let deep = im.deep();
    let levels = if deep { 65536 } else { 256 };
    let top = (levels - 1) as f64;
    // Stored to light, a table for each channel.
    let mut light: Vec<Vec<f32>> = Vec::new();
    for c in 0..3 {
        if c > 0 && from.curves[c] == from.curves[0] {
            light.push(light[0].clone());
        } else {
            light.push((0..levels).map(|i| from.curves[c].light(i as f64 / top) as f32).collect());
        }
    }
    let m = mul(&invert(&to.to_xyz), &from.to_xyz).map(|r| r.map(|v| v as f32));
    // Light to stored: a table by the bits of the light itself (its exponent
    // and the top 8 bits of its mantissa), which is fine where curves are
    // steep, near black, and coarse where they are flat.
    const LOW: u32 = (127 - 32) << 23;
    let mut stored: Vec<Vec<f32>> = Vec::new();
    for c in 0..3 {
        if c > 0 && to.curves[c] == to.curves[0] {
            stored.push(stored[0].clone());
        } else {
            let at = |i: u32| to.curves[c].stored(f32::from_bits(LOW + (i << 15)) as f64) * top;
            stored.push((0..=8192).map(|i| at(i) as f32).collect());
        }
    }
    let back = |t: &[f32], v: f32| -> f32 {
        if v >= 1.0 {
            return t[8192];
        }
        let bits = v.to_bits();
        // (Negative, or too near nothing to count.)
        if bits >= 0x8000_0000 || bits <= LOW {
            return 0.0;
        }
        let (i, f) = (((bits - LOW) >> 15) as usize, (bits & 0x7fff) as f32 * (1.0 / 32768.0));
        t[i] + (t[i + 1] - t[i]) * f
    };
    let pixel = |r: usize, g: usize, b: usize| -> [f32; 3] {
        let l = [light[0][r], light[1][g], light[2][b]];
        [0, 1, 2].map(|i| back(&stored[i], m[i][0] * l[0] + m[i][1] * l[1] + m[i][2] * l[2]) + 0.5)
    };
    if deep {
        for p in im.data.chunks_exact_mut(8) {
            let at = |i: usize| u16::from_le_bytes([p[2 * i], p[2 * i + 1]]) as usize;
            let v = pixel(at(0), at(1), at(2));
            for c in 0..3 {
                p[2 * c..2 * c + 2].copy_from_slice(&(v[c] as u16).to_le_bytes());
            }
        }
    } else {
        for p in im.data.chunks_exact_mut(4) {
            let v = pixel(p[0] as usize, p[1] as usize, p[2] as usize);
            for c in 0..3 {
                p[c] = v[c] as u8;
            }
        }
    }
    im
}
