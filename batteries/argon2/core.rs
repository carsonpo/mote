// Argon2id (RFC 9106, version 0x13) over BLAKE2b (RFC 7693), on `core` alone.
// This file is included by the wasm battery (`lib.rs`) and by the compiler's
// tests, which hold it to the RFC's test vector.

const IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

const SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

/// BLAKE2b, for a digest of 1 to 64 bytes (`new`: with no key, as Argon2id asks; `keyed`: with one).
pub struct Blake2b {
    h: [u64; 8],
    buf: [u8; 128],
    n: usize,
    t: u128,
    out: usize,
}

#[inline(always)]
fn mix(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

fn compress(h: &mut [u64; 8], block: &[u8; 128], t: u128, last: bool) {
    let mut m = [0u64; 16];
    for (i, w) in m.iter_mut().enumerate() {
        let mut b = [0u8; 8];
        b.copy_from_slice(&block[8 * i..8 * i + 8]);
        *w = u64::from_le_bytes(b);
    }
    let mut v = [0u64; 16];
    v[..8].copy_from_slice(h);
    v[8..].copy_from_slice(&IV);
    v[12] ^= t as u64;
    v[13] ^= (t >> 64) as u64;
    if last {
        v[14] = !v[14];
    }
    for r in 0..12 {
        let s = &SIGMA[r % 10];
        mix(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
        mix(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
        mix(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
        mix(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
        mix(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
        mix(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
        mix(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
        mix(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
    }
    for i in 0..8 {
        h[i] ^= v[i] ^ v[i + 8];
    }
}

impl Blake2b {
    pub fn new(out: usize) -> Blake2b {
        let mut h = IV;
        h[0] ^= 0x0101_0000 ^ out as u64;
        Blake2b { h, buf: [0; 128], n: 0, t: 0, out }
    }

    /// With a key of 64 bytes at most (RFC 7693 section 3.3): the key, filled out with zeros, is
    /// the first block.
    pub fn keyed(out: usize, key: &[u8]) -> Blake2b {
        let mut b = Blake2b::new(out);
        if !key.is_empty() {
            b.h[0] ^= (key.len() as u64) << 8;
            b.buf[..key.len()].copy_from_slice(key);
            b.n = 128;
        }
        b
    }

    pub fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            // A full buffer is compressed only once more input is known to
            // follow: the last block is compressed by `finish`.
            if self.n == 128 {
                self.t += 128;
                compress(&mut self.h, &self.buf, self.t, false);
                self.n = 0;
            }
            let k = (128 - self.n).min(data.len());
            self.buf[self.n..self.n + k].copy_from_slice(&data[..k]);
            self.n += k;
            data = &data[k..];
        }
    }

    pub fn finish(mut self, out: &mut [u8]) {
        self.t += self.n as u128;
        self.buf[self.n..].fill(0);
        compress(&mut self.h, &self.buf, self.t, true);
        for (i, o) in out.iter_mut().enumerate().take(self.out) {
            *o = (self.h[i / 8] >> (8 * (i % 8))) as u8;
        }
    }
}

/// H′ (RFC 9106 §3.3): a hash of any length, of the concatenation of `parts`.
fn long_hash(out: &mut [u8], parts: &[&[u8]]) {
    let t = out.len();
    let len = (t as u32).to_le_bytes();
    if t <= 64 {
        let mut b = Blake2b::new(t);
        b.update(&len);
        parts.iter().for_each(|p| b.update(p));
        return b.finish(out);
    }
    let r = t.div_ceil(32) - 2;
    let mut v = [0u8; 64];
    let mut b = Blake2b::new(64);
    b.update(&len);
    parts.iter().for_each(|p| b.update(p));
    b.finish(&mut v);
    out[..32].copy_from_slice(&v[..32]);
    for i in 1..r {
        let mut b = Blake2b::new(64);
        b.update(&v);
        b.finish(&mut v);
        out[32 * i..32 * i + 32].copy_from_slice(&v[..32]);
    }
    let mut b = Blake2b::new(t - 32 * r);
    b.update(&v);
    b.finish(&mut out[32 * r..]);
}

type Block = [u64; 128];

#[inline(always)]
fn mix_mul(v: &mut Block, a: usize, b: usize, c: usize, d: usize) {
    #[inline(always)]
    fn f(x: u64, y: u64) -> u64 {
        x.wrapping_add(y).wrapping_add(2u64.wrapping_mul((x as u32 as u64).wrapping_mul(y as u32 as u64)))
    }
    v[a] = f(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = f(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = f(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = f(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

/// The permutation P on sixteen words of a block, given their positions.
#[inline(always)]
fn permute(v: &mut Block, i: [usize; 16]) {
    mix_mul(v, i[0], i[4], i[8], i[12]);
    mix_mul(v, i[1], i[5], i[9], i[13]);
    mix_mul(v, i[2], i[6], i[10], i[14]);
    mix_mul(v, i[3], i[7], i[11], i[15]);
    mix_mul(v, i[0], i[5], i[10], i[15]);
    mix_mul(v, i[1], i[6], i[11], i[12]);
    mix_mul(v, i[2], i[7], i[8], i[13]);
    mix_mul(v, i[3], i[4], i[9], i[14]);
}

/// The compression function G (RFC 9106 §3.5).
fn compress_block(x: &[u64], y: &[u64]) -> Block {
    let mut r = [0u64; 128];
    for i in 0..128 {
        r[i] = x[i] ^ y[i];
    }
    let mut z = r;
    for row in 0..8 {
        let mut i = [0usize; 16];
        for (k, p) in i.iter_mut().enumerate() {
            *p = 16 * row + k;
        }
        permute(&mut z, i);
    }
    for col in 0..8 {
        let mut i = [0usize; 16];
        for (k, p) in i.iter_mut().enumerate() {
            *p = 2 * col + 16 * (k / 2) + k % 2;
        }
        permute(&mut z, i);
    }
    for i in 0..128 {
        z[i] ^= r[i];
    }
    z
}

/// The number of 1024-byte blocks Argon2 uses for `m` KiB and `p` lanes.
pub fn blocks(m: u32, p: u32) -> usize {
    (4 * p * (m / (4 * p))) as usize
}

/// Argon2id. `mem` is the working memory, `blocks(m, p) * 128` words; `out`
/// is the tag, of any length from 4 bytes. The caller checks the parameters
/// (`p >= 1`, `t >= 1`, `m >= 8 * p`).
#[allow(clippy::too_many_arguments)]
pub fn argon2id(
    pwd: &[u8],
    salt: &[u8],
    key: &[u8],
    ad: &[u8],
    t: u32,
    m: u32,
    p: u32,
    mem: &mut [u64],
    out: &mut [u8],
) {
    let total = blocks(m, p);
    let q = total / p as usize;
    let seg = q / 4;
    let le = |n: usize| (n as u32).to_le_bytes();

    let mut h0 = [0u8; 64];
    let mut b = Blake2b::new(64);
    for n in [p, out.len() as u32, m, t, 0x13, 2] {
        b.update(&n.to_le_bytes());
    }
    for part in [pwd, salt, key, ad] {
        b.update(&le(part.len()));
        b.update(part);
    }
    b.finish(&mut h0);

    let at = |lane: usize, col: usize| (lane * q + col) * 128;
    let mut bytes = [0u8; 1024];
    for lane in 0..p as usize {
        for col in 0..2 {
            long_hash(&mut bytes, &[&h0, &le(col), &le(lane)]);
            let a = at(lane, col);
            for i in 0..128 {
                let mut w = [0u8; 8];
                w.copy_from_slice(&bytes[8 * i..8 * i + 8]);
                mem[a + i] = u64::from_le_bytes(w);
            }
        }
    }

    let zero = [0u64; 128];
    for pass in 0..t as usize {
        for slice in 0..4 {
            for lane in 0..p as usize {
                // Argon2id: the first half of the first pass picks its
                // references from a counter (as Argon2i), the rest from the
                // data (as Argon2d).
                let independent = pass == 0 && slice < 2;
                let mut input = [0u64; 128];
                let mut addresses = [0u64; 128];
                if independent {
                    let fields = [pass, lane, slice, total, t as usize, 2];
                    for (i, f) in fields.iter().enumerate() {
                        input[i] = *f as u64;
                    }
                }
                let next = |input: &mut Block, addresses: &mut Block| {
                    input[6] += 1;
                    *addresses = compress_block(&zero, &compress_block(&zero, input));
                };
                let first = if pass == 0 && slice == 0 { 2 } else { 0 };
                if independent && first == 2 {
                    next(&mut input, &mut addresses);
                }
                for i in first..seg {
                    let col = slice * seg + i;
                    let prev = if col == 0 { q - 1 } else { col - 1 };
                    let rand = if independent {
                        if i % 128 == 0 {
                            next(&mut input, &mut addresses);
                        }
                        addresses[i % 128]
                    } else {
                        mem[at(lane, prev)]
                    };
                    let (j1, j2) = (rand & 0xffff_ffff, (rand >> 32) as usize);
                    let ref_lane = if pass == 0 && slice == 0 { lane } else { j2 % p as usize };
                    let same = ref_lane == lane;
                    // How many blocks may be referenced (RFC 9106 §3.4.1.2).
                    let area = match (pass == 0, same) {
                        (true, _) if slice == 0 => i - 1,
                        (true, true) => slice * seg + i - 1,
                        (true, false) => slice * seg - (i == 0) as usize,
                        (false, true) => q - seg + i - 1,
                        (false, false) => q - seg - (i == 0) as usize,
                    };
                    let x = (j1 * j1) >> 32;
                    let rel = area - 1 - ((area as u64 * x) >> 32) as usize;
                    let start = if pass != 0 && slice != 3 { (slice + 1) * seg } else { 0 };
                    let ref_col = (start + rel) % q;

                    let (a, r, c) = (at(lane, prev), at(ref_lane, ref_col), at(lane, col));
                    let new = compress_block(&mem[a..a + 128], &mem[r..r + 128]);
                    if pass == 0 {
                        mem[c..c + 128].copy_from_slice(&new);
                    } else {
                        for k in 0..128 {
                            mem[c + k] ^= new[k];
                        }
                    }
                }
            }
        }
    }

    let mut last = [0u64; 128];
    for lane in 0..p as usize {
        let a = at(lane, q - 1);
        for k in 0..128 {
            last[k] ^= mem[a + k];
        }
    }
    for (i, w) in last.iter().enumerate() {
        bytes[8 * i..8 * i + 8].copy_from_slice(&w.to_le_bytes());
    }
    long_hash(out, &[&bytes]);
}
