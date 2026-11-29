//! The standard security handler (ISO 32000-1, 7.6.3; ISO 32000-2, 7.6.4):
//! a file encrypted with RC4 or AES whose user password is empty opens, as
//! every viewer opens it without asking. A file that needs a password is
//! refused, and so is one with a handler of another kind (a certificate's,
//! Adobe's DRM).
//!
//! MD5 (RFC 1321), RC4, AES (FIPS 197) and SHA-2 (FIPS 180-4) are written
//! here from their specifications: they are what the handler needs, and no
//! more (AES in CBC mode; SHA-384 and SHA-512 only for revision 6's hash).

use super::obj::{Dict, Obj};
use alloc::vec::Vec;

// ---- MD5 ----

pub fn md5(data: &[u8]) -> [u8; 16] {
    let s: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14,
        20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6,
        10, 15, 21,
    ];
    // K[i] is the integer part of |sin(i + 1)| × 2^32.
    let k: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501, 0x698098d8,
        0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340,
        0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87,
        0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
        0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039,
        0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92,
        0xffeff47d, 0x85845dd1, 0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_le_bytes());
    for chunk in msg.chunks_exact(64) {
        let m: Vec<u32> = chunk.chunks_exact(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(s[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (i, v) in [a0, b0, c0, d0].iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

// ---- RC4 ----

pub fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s: [u8; 256] = core::array::from_fn(|i| i as u8);
    let mut j: u8 = 0;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len().max(1)]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    data.iter()
        .map(|b| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(s[i as usize]);
            s.swap(i as usize, j as usize);
            b ^ s[s[i as usize].wrapping_add(s[j as usize]) as usize]
        })
        .collect()
}

// ---- AES ----

fn xtime(b: u8) -> u8 {
    (b << 1) ^ if b & 0x80 != 0 { 0x1b } else { 0 }
}

fn gmul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0;
    while b != 0 {
        if b & 1 != 0 {
            p ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    p
}

/// The S-box and its inverse, made from the field's inverses and the affine map.
fn sboxes() -> ([u8; 256], [u8; 256]) {
    let mut sb = [0u8; 256];
    let mut inv = [0u8; 256];
    for x in 0..256usize {
        // The multiplicative inverse (0 for 0).
        let mut y = 0u8;
        if x != 0 {
            for c in 1..=255u8 {
                if gmul(x as u8, c) == 1 {
                    y = c;
                    break;
                }
            }
        }
        let mut s = y;
        for r in 1..5 {
            s ^= y.rotate_left(r);
        }
        s ^= 0x63;
        sb[x] = s;
        inv[s as usize] = x as u8;
    }
    (sb, inv)
}

pub struct Aes {
    rounds: usize,
    keys: Vec<[u8; 16]>,
    sb: [u8; 256],
    inv: [u8; 256],
}

impl Aes {
    /// A key of 16 or 32 bytes, expanded.
    pub fn new(key: &[u8]) -> Aes {
        let (sb, inv) = sboxes();
        let nk = key.len() / 4;
        let rounds = nk + 6;
        let mut w: Vec<[u8; 4]> = key.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
        let mut rcon = 1u8;
        while w.len() < 4 * (rounds + 1) {
            let i = w.len();
            let mut t = w[i - 1];
            if i % nk == 0 {
                t = [sb[t[1] as usize] ^ rcon, sb[t[2] as usize], sb[t[3] as usize], sb[t[0] as usize]];
                rcon = xtime(rcon);
            } else if nk > 6 && i % nk == 4 {
                t = [sb[t[0] as usize], sb[t[1] as usize], sb[t[2] as usize], sb[t[3] as usize]];
            }
            let p = w[i - nk];
            w.push([p[0] ^ t[0], p[1] ^ t[1], p[2] ^ t[2], p[3] ^ t[3]]);
        }
        let keys = w
            .chunks_exact(4)
            .map(|c| {
                let mut k = [0u8; 16];
                for (j, word) in c.iter().enumerate() {
                    k[j * 4..j * 4 + 4].copy_from_slice(word);
                }
                k
            })
            .collect();
        Aes { rounds, keys, sb, inv }
    }

    /// MixColumns, by the matrix whose first row is `m` (each row the one above turned right).
    fn mix(s: &mut [u8; 16], m: [u8; 4]) {
        for c in 0..4 {
            let col = [s[c * 4], s[c * 4 + 1], s[c * 4 + 2], s[c * 4 + 3]];
            for r in 0..4 {
                s[c * 4 + r] = (0..4).fold(0, |v, j| v ^ gmul(col[j], m[(j + 4 - r) % 4]));
            }
        }
    }

    pub fn encrypt(&self, block: &mut [u8; 16]) {
        let add = |s: &mut [u8; 16], k: &[u8; 16]| s.iter_mut().zip(k).for_each(|(a, b)| *a ^= b);
        add(block, &self.keys[0]);
        for round in 1..=self.rounds {
            for b in block.iter_mut() {
                *b = self.sb[*b as usize];
            }
            // Row r moves r places left.
            let t = *block;
            for c in 0..4 {
                for r in 0..4 {
                    block[c * 4 + r] = t[((c + r) % 4) * 4 + r];
                }
            }
            if round != self.rounds {
                Self::mix(block, [2, 3, 1, 1]);
            }
            add(block, &self.keys[round]);
        }
    }

    pub fn decrypt(&self, block: &mut [u8; 16]) {
        let add = |s: &mut [u8; 16], k: &[u8; 16]| s.iter_mut().zip(k).for_each(|(a, b)| *a ^= b);
        add(block, &self.keys[self.rounds]);
        for round in (0..self.rounds).rev() {
            let t = *block;
            for c in 0..4 {
                for r in 0..4 {
                    block[((c + r) % 4) * 4 + r] = t[c * 4 + r];
                }
            }
            for b in block.iter_mut() {
                *b = self.inv[*b as usize];
            }
            add(block, &self.keys[round]);
            if round != 0 {
                Self::mix(block, [14, 11, 13, 9]);
            }
        }
    }

    /// CBC: each block after the one before (`iv` before the first).
    pub fn cbc_decrypt(&self, iv: &[u8], data: &[u8]) -> Vec<u8> {
        let mut prev: [u8; 16] = iv.try_into().unwrap_or([0; 16]);
        let mut out = Vec::with_capacity(data.len());
        for c in data.chunks_exact(16) {
            let mut b: [u8; 16] = c.try_into().unwrap_or([0; 16]);
            let cipher = b;
            self.decrypt(&mut b);
            for i in 0..16 {
                b[i] ^= prev[i];
            }
            out.extend_from_slice(&b);
            prev = cipher;
        }
        out
    }

    pub fn cbc_encrypt(&self, iv: &[u8], data: &[u8]) -> Vec<u8> {
        let mut prev: [u8; 16] = iv.try_into().unwrap_or([0; 16]);
        let mut out = Vec::with_capacity(data.len());
        for c in data.chunks_exact(16) {
            let mut b: [u8; 16] = c.try_into().unwrap_or([0; 16]);
            for i in 0..16 {
                b[i] ^= prev[i];
            }
            self.encrypt(&mut b);
            out.extend_from_slice(&b);
            prev = b;
        }
        out
    }
}

// ---- SHA-2 ----

pub fn sha256(data: &[u8]) -> [u8; 32] {
    // The first 32 bits of the fractional parts of the cube roots of the first 64 primes.
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

/// SHA-512, or SHA-384 (its other start, cut to 48 bytes).
pub fn sha512(data: &[u8], three84: bool) -> Vec<u8> {
    const K: [u64; 80] = [
        0x428a2f98d728ae22,
        0x7137449123ef65cd,
        0xb5c0fbcfec4d3b2f,
        0xe9b5dba58189dbbc,
        0x3956c25bf348b538,
        0x59f111f1b605d019,
        0x923f82a4af194f9b,
        0xab1c5ed5da6d8118,
        0xd807aa98a3030242,
        0x12835b0145706fbe,
        0x243185be4ee4b28c,
        0x550c7dc3d5ffb4e2,
        0x72be5d74f27b896f,
        0x80deb1fe3b1696b1,
        0x9bdc06a725c71235,
        0xc19bf174cf692694,
        0xe49b69c19ef14ad2,
        0xefbe4786384f25e3,
        0x0fc19dc68b8cd5b5,
        0x240ca1cc77ac9c65,
        0x2de92c6f592b0275,
        0x4a7484aa6ea6e483,
        0x5cb0a9dcbd41fbd4,
        0x76f988da831153b5,
        0x983e5152ee66dfab,
        0xa831c66d2db43210,
        0xb00327c898fb213f,
        0xbf597fc7beef0ee4,
        0xc6e00bf33da88fc2,
        0xd5a79147930aa725,
        0x06ca6351e003826f,
        0x142929670a0e6e70,
        0x27b70a8546d22ffc,
        0x2e1b21385c26c926,
        0x4d2c6dfc5ac42aed,
        0x53380d139d95b3df,
        0x650a73548baf63de,
        0x766a0abb3c77b2a8,
        0x81c2c92e47edaee6,
        0x92722c851482353b,
        0xa2bfe8a14cf10364,
        0xa81a664bbc423001,
        0xc24b8b70d0f89791,
        0xc76c51a30654be30,
        0xd192e819d6ef5218,
        0xd69906245565a910,
        0xf40e35855771202a,
        0x106aa07032bbd1b8,
        0x19a4c116b8d2d0c8,
        0x1e376c085141ab53,
        0x2748774cdf8eeb99,
        0x34b0bcb5e19b48a8,
        0x391c0cb3c5c95a63,
        0x4ed8aa4ae3418acb,
        0x5b9cca4f7763e373,
        0x682e6ff3d6b2b8a3,
        0x748f82ee5defb2fc,
        0x78a5636f43172f60,
        0x84c87814a1f0ab72,
        0x8cc702081a6439ec,
        0x90befffa23631e28,
        0xa4506cebde82bde9,
        0xbef9a3f7b2c67915,
        0xc67178f2e372532b,
        0xca273eceea26619c,
        0xd186b8c721c0c207,
        0xeada7dd6cde0eb1e,
        0xf57d4f7fee6ed178,
        0x06f067aa72176fba,
        0x0a637dc5a2c898a6,
        0x113f9804bef90dae,
        0x1b710b35131c471b,
        0x28db77f523047d84,
        0x32caab7b40c72493,
        0x3c9ebe0a15c9bebc,
        0x431d67c49c100d4c,
        0x4cc5d4becb3e42b6,
        0x597f299cfc657e2a,
        0x5fcb6fab3ad6faec,
        0x6c44198c4a475817,
    ];
    let mut h: [u64; 8] = if three84 {
        [
            0xcbbb9d5dc1059ed8,
            0x629a292a367cd507,
            0x9159015a3070dd17,
            0x152fecd8f70e5939,
            0x67332667ffc00b31,
            0x8eb44a8768581511,
            0xdb0c2e0d64f98fa7,
            0x47b5481dbefa4fa4,
        ]
    } else {
        [
            0x6a09e667f3bcc908,
            0xbb67ae8584caa73b,
            0x3c6ef372fe94f82b,
            0xa54ff53a5f1d36f1,
            0x510e527fade682d1,
            0x9b05688c2b3e6c1f,
            0x1f83d9abfb41bd6b,
            0x5be0cd19137e2179,
        ]
    };
    let mut msg = data.to_vec();
    let bits = (data.len() as u128).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 128 != 112 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks_exact(128) {
        let mut w = [0u64; 80];
        for i in 0..16 {
            w[i] = u64::from_be_bytes(chunk[i * 8..i * 8 + 8].try_into().unwrap_or([0; 8]));
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..80 {
            let s1 = v[4].rotate_right(14) ^ v[4].rotate_right(18) ^ v[4].rotate_right(41);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(28) ^ v[0].rotate_right(34) ^ v[0].rotate_right(39);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = Vec::with_capacity(64);
    for v in h {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.truncate(if three84 { 48 } else { 64 });
    out
}

// ---- the handler ----

/// The 32 bytes a password is padded with (7.6.3.3).
const PAD: [u8; 32] = [
    0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08, 0x2e, 0x2e, 0x00,
    0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a,
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Method {
    None,
    Rc4,
    Aes,
}

/// How a file's strings and streams are decrypted.
pub struct Crypt {
    key: Vec<u8>,
    /// Revision 5 and up: the file's key is each object's.
    whole: bool,
    pub strings: Method,
    pub streams: Method,
    pub metadata: bool,
}

/// The hash of revision 6 (ISO 32000-2, algorithm 2.B), or of 5 (one SHA-256).
fn hash_r6(password: &[u8], salt: &[u8], user: &[u8], r6: bool) -> Vec<u8> {
    let mut input = password.to_vec();
    input.extend_from_slice(salt);
    input.extend_from_slice(user);
    let mut k: Vec<u8> = sha256(&input).to_vec();
    if !r6 {
        return k;
    }
    let mut round = 0usize;
    loop {
        let mut k1 = Vec::with_capacity(64 * (password.len() + k.len() + user.len()));
        for _ in 0..64 {
            k1.extend_from_slice(password);
            k1.extend_from_slice(&k);
            k1.extend_from_slice(user);
        }
        let aes = Aes::new(&k[..16]);
        let e = aes.cbc_encrypt(&k[16..32], &k1);
        let sum: u32 = e[..16].iter().map(|b| *b as u32).sum();
        k = match sum % 3 {
            0 => sha256(&e).to_vec(),
            1 => sha512(&e, true),
            _ => sha512(&e, false),
        };
        round += 1;
        if round >= 64 && (*e.last().unwrap_or(&0) as usize) <= round - 32 {
            break;
        }
        if round > 2000 {
            break;
        }
    }
    k.truncate(32);
    k
}

impl Crypt {
    /// The handler of an `Encrypt` dictionary, with the empty user password.
    /// The error is what to say of a file that is refused.
    pub fn open(enc: &Dict, id: &[u8], res: &dyn Fn(&Obj) -> Obj) -> Result<Crypt, &'static str> {
        if !res(enc.get(b"Filter")).is(b"Standard") {
            return Err("this PDF is encrypted with a handler other than the standard one (a certificate's, or a publisher's): Mote reads only files that open without a password");
        }
        let v = res(enc.get(b"V")).as_int().unwrap_or(0);
        let r = res(enc.get(b"R")).as_int().unwrap_or(0);
        let o = res(enc.get(b"O")).as_str().map(|s| s.to_vec()).unwrap_or_default();
        let u = res(enc.get(b"U")).as_str().map(|s| s.to_vec()).unwrap_or_default();
        let p = res(enc.get(b"P")).as_int().unwrap_or(0) as i32;
        let metadata = !matches!(res(enc.get(b"EncryptMetadata")), Obj::Bool(false));
        let need = "this PDF needs a password to open: Mote reads only encrypted files that open without one";
        // The methods: V 1 and 2 are RC4 throughout; 4 and 5 name crypt filters.
        let filter = |name: &Obj| -> Method {
            let n = res(name);
            let Some(n) = n.as_name() else { return Method::Rc4 };
            if n == b"Identity" {
                return Method::None;
            }
            let cf = res(enc.get(b"CF"));
            let Some(cfd) = cf.as_dict().and_then(|d| res(d.get(n)).as_dict().cloned()) else { return Method::Rc4 };
            match res(cfd.get(b"CFM")).as_name() {
                Some(b"AESV2") | Some(b"AESV3") => Method::Aes,
                Some(b"None") => Method::None,
                _ => Method::Rc4,
            }
        };
        let (strings, streams) = if v >= 4 {
            (filter(enc.get(b"StrF")), filter(enc.get(b"StmF")))
        } else if (1..=3).contains(&v) {
            (Method::Rc4, Method::Rc4)
        } else {
            return Err("this PDF is encrypted in a way the standard handler does not describe");
        };
        if r >= 5 {
            // AES-256: the user password checked with its salt, the key unwrapped with it.
            if u.len() < 48 {
                return Err("this PDF's encryption is damaged");
            }
            let check = hash_r6(b"", &u[32..40], &[], r >= 6);
            if check[..32] != u[..32] {
                return Err(need);
            }
            let wrap = hash_r6(b"", &u[40..48], &[], r >= 6);
            let ue = res(enc.get(b"UE")).as_str().map(|s| s.to_vec()).unwrap_or_default();
            if ue.len() < 32 {
                return Err("this PDF's encryption is damaged");
            }
            let key = Aes::new(&wrap[..32]).cbc_decrypt(&[0; 16], &ue[..32]);
            return Ok(Crypt { key, whole: true, strings, streams, metadata });
        }
        // Revisions 2 to 4 (algorithm 2): the key from the padded password and what the file says.
        let n = if r == 2 { 5 } else { (res(enc.get(b"Length")).as_int().unwrap_or(40) as usize / 8).clamp(5, 16) };
        let mut input = PAD.to_vec();
        input.extend_from_slice(&o[..o.len().min(32)]);
        input.extend_from_slice(&p.to_le_bytes());
        input.extend_from_slice(id);
        if r >= 4 && !metadata {
            input.extend_from_slice(&[0xff; 4]);
        }
        let mut key = md5(&input).to_vec();
        if r >= 3 {
            for _ in 0..50 {
                key = md5(&key[..n]).to_vec();
            }
        }
        key.truncate(n);
        // The user password is right when it makes U again (algorithms 4 and 5).
        let ok = if r == 2 {
            rc4(&key, &PAD) == u.get(..32).unwrap_or(&[])
        } else {
            let mut h = PAD.to_vec();
            h.extend_from_slice(id);
            let mut x = rc4(&key, &md5(&h));
            for i in 1..=19u8 {
                let k: Vec<u8> = key.iter().map(|b| b ^ i).collect();
                x = rc4(&k, &x);
            }
            x[..] == *u.get(..16).unwrap_or(&[])
        };
        if !ok {
            return Err(need);
        }
        Ok(Crypt { key, whole: false, strings, streams, metadata })
    }

    /// The key of one object (algorithm 1).
    fn key_of(&self, n: u32, g: u16, aes: bool) -> Vec<u8> {
        if self.whole {
            return self.key.clone();
        }
        let mut k = self.key.clone();
        k.extend_from_slice(&n.to_le_bytes()[..3]);
        k.extend_from_slice(&g.to_le_bytes());
        if aes {
            k.extend_from_slice(b"sAlT");
        }
        let mut h = md5(&k).to_vec();
        h.truncate((self.key.len() + 5).min(16));
        h
    }

    pub fn decrypt(&self, data: &[u8], n: u32, g: u16, stream: bool) -> Vec<u8> {
        let method = if stream { self.streams } else { self.strings };
        match method {
            Method::None => data.to_vec(),
            Method::Rc4 => rc4(&self.key_of(n, g, false), data),
            Method::Aes => {
                if data.len() < 32 || data.len() % 16 != 0 {
                    return data.get(16..).map(|d| d.to_vec()).unwrap_or_default();
                }
                let key = self.key_of(n, g, true);
                let mut out = Aes::new(&key).cbc_decrypt(&data[..16], &data[16..]);
                // (The padding: as many bytes as its value.)
                let pad = *out.last().unwrap_or(&0) as usize;
                if (1..=16).contains(&pad) && out.len() >= pad {
                    out.truncate(out.len() - pad);
                }
                out
            }
        }
    }

    /// Every string in an object, decrypted.
    pub fn strings_in(&self, o: &mut Obj, n: u32, g: u16) {
        match o {
            Obj::Str(s) => *s = self.decrypt(s, n, g, false),
            Obj::Arr(xs) => xs.iter_mut().for_each(|x| self.strings_in(x, n, g)),
            Obj::Dict(d) => d.0.iter_mut().for_each(|e| self.strings_in(&mut e.1, n, g)),
            Obj::Stream(s) => s.dict.0.iter_mut().for_each(|e| self.strings_in(&mut e.1, n, g)),
            _ => {}
        }
    }
}
