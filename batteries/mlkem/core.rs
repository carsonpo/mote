// ML-KEM-768 (FIPS 203) over SHA-3 and SHAKE (FIPS 202), on `core` alone: no allocation, no
// crate. This file is included by the wasm battery (`lib.rs`) and by the compiler's tests, which
// hold it to NIST's ACVP vectors and to vectors made with Go's `crypto/mlkem`.
//
// Timing. Nothing here branches on a secret, indexes memory by one, or divides by one:
// - every reduction modulo q is a multiplication and a shift (`red`, `csub`), and so is the
//   division by q in Compress (the leak known as KyberSlash is an integer division there);
// - a message bit becomes a coefficient by multiplication, not by a choice;
// - decapsulation compares the two ciphertexts over their whole length and takes one of the two
//   keys with a mask.
// The one loop whose length depends on data is SampleNTT's rejection sampling, which FIPS 203
// runs on the public seed rho. What the compiler and the machine that runs the wasm make of this
// is theirs: the source gives them nothing secret to branch on, and no more can be promised.

pub const EK: usize = 1184;
pub const DK: usize = 2400;
pub const CT: usize = 1088;

const Q: u32 = 3329;
const K: usize = 3;
const DU: u32 = 10;
const DV: u32 = 4;

// ── SHA-3 and SHAKE ─────────────────────────────────────────────────────────────────────────

const RC: [u64; 24] = [
    0x0000000000000001,
    0x0000000000008082,
    0x800000000000808a,
    0x8000000080008000,
    0x000000000000808b,
    0x0000000080000001,
    0x8000000080008081,
    0x8000000000008009,
    0x000000000000008a,
    0x0000000000000088,
    0x0000000080008009,
    0x000000008000000a,
    0x000000008000808b,
    0x800000000000008b,
    0x8000000000008089,
    0x8000000000008003,
    0x8000000000008002,
    0x8000000000000080,
    0x000000000000800a,
    0x800000008000000a,
    0x8000000080008081,
    0x8000000000008080,
    0x0000000080000001,
    0x8000000080008008,
];
const ROTC: [u32; 24] = [1, 3, 6, 10, 15, 21, 28, 36, 45, 55, 2, 14, 27, 41, 56, 8, 25, 43, 62, 18, 39, 61, 20, 44];
const PILN: [usize; 24] = [10, 7, 11, 17, 18, 3, 5, 16, 8, 21, 24, 4, 15, 23, 19, 13, 12, 2, 20, 14, 22, 9, 6, 1];

fn keccak(st: &mut [u64; 25]) {
    for rc in RC {
        let mut bc = [0u64; 5];
        for i in 0..5 {
            bc[i] = st[i] ^ st[i + 5] ^ st[i + 10] ^ st[i + 15] ^ st[i + 20];
        }
        for i in 0..5 {
            let t = bc[(i + 4) % 5] ^ bc[(i + 1) % 5].rotate_left(1);
            for j in 0..5 {
                st[j * 5 + i] ^= t;
            }
        }
        let mut t = st[1];
        for i in 0..24 {
            let j = PILN[i];
            let b = st[j];
            st[j] = t.rotate_left(ROTC[i]);
            t = b;
        }
        for j in 0..5 {
            for i in 0..5 {
                bc[i] = st[j * 5 + i];
            }
            for i in 0..5 {
                st[j * 5 + i] ^= !bc[(i + 1) % 5] & bc[(i + 2) % 5];
            }
        }
        st[0] ^= rc;
    }
}

/// A sponge: bytes go in with `absorb`, and after `finish` come out with `squeeze`.
pub struct Sponge {
    st: [u64; 25],
    rate: usize,
    at: usize,
    suffix: u8,
}

impl Sponge {
    fn new(rate: usize, suffix: u8) -> Sponge {
        Sponge { st: [0; 25], rate, at: 0, suffix }
    }
    pub fn sha3_256() -> Sponge {
        Sponge::new(136, 0x06)
    }
    pub fn sha3_512() -> Sponge {
        Sponge::new(72, 0x06)
    }
    pub fn shake128() -> Sponge {
        Sponge::new(168, 0x1f)
    }
    pub fn shake256() -> Sponge {
        Sponge::new(136, 0x1f)
    }
    pub fn absorb(&mut self, data: &[u8]) {
        for &b in data {
            self.st[self.at >> 3] ^= (b as u64) << (8 * (self.at & 7));
            self.at += 1;
            if self.at == self.rate {
                keccak(&mut self.st);
                self.at = 0;
            }
        }
    }
    pub fn finish(&mut self) {
        self.st[self.at >> 3] ^= (self.suffix as u64) << (8 * (self.at & 7));
        self.st[(self.rate - 1) >> 3] ^= 0x80u64 << (8 * ((self.rate - 1) & 7));
        keccak(&mut self.st);
        self.at = 0;
    }
    pub fn squeeze(&mut self, out: &mut [u8]) {
        for o in out {
            if self.at == self.rate {
                keccak(&mut self.st);
                self.at = 0;
            }
            *o = (self.st[self.at >> 3] >> (8 * (self.at & 7))) as u8;
            self.at += 1;
        }
    }
}

/// One hash of the pieces end to end: `kind` 0 SHA3-256, 1 SHA3-512, 2 SHAKE128, 3 SHAKE256.
pub fn hash(kind: u32, parts: &[&[u8]], out: &mut [u8]) {
    let mut s = match kind {
        0 => Sponge::sha3_256(),
        1 => Sponge::sha3_512(),
        2 => Sponge::shake128(),
        _ => Sponge::shake256(),
    };
    for p in parts {
        s.absorb(p);
    }
    s.finish();
    s.squeeze(out);
}

// ── Arithmetic modulo q ─────────────────────────────────────────────────────────────────────

type Poly = [u16; 256];

/// `x - q` where `x >= q`, else `x`, for `x < 2q`: by a mask, not a branch.
#[inline(always)]
fn csub(x: u32) -> u32 {
    let below = x.wrapping_sub(Q) >> 31;
    x.wrapping_sub(Q & below.wrapping_sub(1))
}

/// `x mod q` for any `x`: Barrett's reduction (1290167 is the whole part of 2^32 / q, so the
/// quotient it gives is the true one or one less).
#[inline(always)]
pub fn red(x: u32) -> u32 {
    let t = ((x as u64 * 1290167) >> 32) as u32;
    csub(x - t * Q)
}

const fn power(e: u32) -> u16 {
    let mut r = 1u32;
    let mut i = 0;
    while i < e {
        r = r * 17 % Q;
        i += 1;
    }
    r as u16
}

const fn bitrev7(i: u32) -> u32 {
    let mut r = 0;
    let mut b = 0;
    while b < 7 {
        r |= ((i >> b) & 1) << (6 - b);
        b += 1;
    }
    r
}

const fn table(odd: bool) -> [u16; 128] {
    let mut t = [0u16; 128];
    let mut i = 0;
    while i < 128 {
        t[i] = if odd { power(2 * bitrev7(i as u32) + 1) } else { power(bitrev7(i as u32)) };
        i += 1;
    }
    t
}

// 17^BitRev7(i) for the transform, and 17^(2 BitRev7(i) + 1) for the products of its pairs.
static ZETAS: [u16; 128] = table(false);
static GAMMAS: [u16; 128] = table(true);

// FIPS 203 Algorithm 9.
fn ntt(a: &mut Poly) {
    let mut i = 1;
    let mut len = 128;
    while len >= 2 {
        let mut start = 0;
        while start < 256 {
            let zeta = ZETAS[i] as u32;
            i += 1;
            for j in start..start + len {
                let t = red(zeta * a[j + len] as u32);
                a[j + len] = csub(a[j] as u32 + Q - t) as u16;
                a[j] = csub(a[j] as u32 + t) as u16;
            }
            start += 2 * len;
        }
        len >>= 1;
    }
}

// Algorithm 10.
fn inv_ntt(a: &mut Poly) {
    let mut i = 127;
    let mut len = 2;
    while len <= 128 {
        let mut start = 0;
        while start < 256 {
            let zeta = ZETAS[i] as u32;
            i -= 1;
            for j in start..start + len {
                let t = a[j] as u32;
                a[j] = csub(t + a[j + len] as u32) as u16;
                a[j + len] = red(zeta * (a[j + len] as u32 + Q - t)) as u16;
            }
            start += 2 * len;
        }
        len <<= 1;
    }
    for x in a.iter_mut() {
        *x = red(*x as u32 * 3303) as u16;
    }
}

/// `acc += f * g`, all three in the transform's domain (Algorithms 11 and 12).
fn mul_add(acc: &mut Poly, f: &Poly, g: &Poly) {
    for i in 0..128 {
        let (a0, a1, b0, b1) = (f[2 * i] as u32, f[2 * i + 1] as u32, g[2 * i] as u32, g[2 * i + 1] as u32);
        let c0 = red(a0 * b0 + red(a1 * b1) * GAMMAS[i] as u32);
        let c1 = red(a0 * b1 + a1 * b0);
        acc[2 * i] = csub(acc[2 * i] as u32 + c0) as u16;
        acc[2 * i + 1] = csub(acc[2 * i + 1] as u32 + c1) as u16;
    }
}

fn add(f: &mut Poly, g: &Poly) {
    for i in 0..256 {
        f[i] = csub(f[i] as u32 + g[i] as u32) as u16;
    }
}

// ── Sampling ────────────────────────────────────────────────────────────────────────────────

/// Algorithm 7: a polynomial of the matrix, from the public seed. (The only loop here whose
/// length depends on what it reads, which is public.)
fn sample_ntt(rho: &[u8], j: u8, i: u8) -> Poly {
    let mut x = Sponge::shake128();
    x.absorb(rho);
    x.absorb(&[j, i]);
    x.finish();
    let mut a = [0u16; 256];
    let mut n = 0;
    while n < 256 {
        let mut b = [0u8; 3];
        x.squeeze(&mut b);
        let d1 = b[0] as u32 | ((b[1] as u32 & 0x0f) << 8);
        let d2 = (b[1] as u32 >> 4) | ((b[2] as u32) << 4);
        if d1 < Q {
            a[n] = d1 as u16;
            n += 1;
        }
        if d2 < Q && n < 256 {
            a[n] = d2 as u16;
            n += 1;
        }
    }
    a
}

/// Algorithm 8 with eta 2, of PRF(seed, n): two coefficients from the two halves of each byte.
fn sample_cbd(seed: &[u8], n: u8) -> Poly {
    let mut bytes = [0u8; 128];
    hash(3, &[seed, &[n]], &mut bytes);
    let mut f = [0u16; 256];
    for i in 0..128 {
        for h in 0..2 {
            let nib = (bytes[i] >> (4 * h)) as u32;
            let x = (nib & 1) + ((nib >> 1) & 1);
            let y = ((nib >> 2) & 1) + ((nib >> 3) & 1);
            f[2 * i + h] = csub(x + Q - y) as u16;
        }
    }
    f
}

// ── Encoding and compression ────────────────────────────────────────────────────────────────

/// Algorithm 5: each coefficient as `d` bits, the low ones first.
fn encode(f: &Poly, d: u32, out: &mut [u8]) {
    let (mut acc, mut bits, mut o) = (0u32, 0u32, 0);
    for &c in f.iter() {
        acc |= (c as u32) << bits;
        bits += d;
        while bits >= 8 {
            out[o] = acc as u8;
            o += 1;
            acc >>= 8;
            bits -= 8;
        }
    }
}

/// Algorithm 6. With 12 bits a value from q to 4095 is taken modulo q (by `csub`: a decapsulation
/// key's are secret).
fn decode(bytes: &[u8], d: u32) -> Poly {
    let mut f = [0u16; 256];
    let mask = (1u32 << d) - 1;
    let (mut acc, mut bits, mut p) = (0u32, 0u32, 0);
    for c in f.iter_mut() {
        while bits < d {
            acc |= (bytes[p] as u32) << bits;
            p += 1;
            bits += 8;
        }
        let v = acc & mask;
        *c = if d == 12 { csub(v) as u16 } else { v as u16 };
        acc >>= d;
        bits -= d;
    }
    f
}

/// Compress_d (section 4.2.1): the nearest whole number to x 2^d / q, modulo 2^d.
#[inline(always)]
pub fn compress(x: u16, d: u32) -> u16 {
    let n = ((x as u32) << d) + 1664;
    let t = ((n as u64 * 1290167) >> 32) as u32;
    // (Barrett's quotient is the true one or one less: one more where what is left is q or over.)
    let over = 1 - ((n - t * Q).wrapping_sub(Q) >> 31);
    ((t + over) & ((1 << d) - 1)) as u16
}

#[inline(always)]
fn decompress(y: u16, d: u32) -> u16 {
    ((y as u32 * Q + (1 << (d - 1))) >> d) as u16
}

// ── K-PKE (Algorithms 13 to 15) ─────────────────────────────────────────────────────────────

fn pke_keygen(d: &[u8], ek: &mut [u8], dk: &mut [u8]) {
    let mut g = [0u8; 64];
    hash(1, &[d, &[K as u8]], &mut g);
    let (rho, sigma) = g.split_at(32);
    let mut s = [[0u16; 256]; K];
    for (n, p) in s.iter_mut().enumerate() {
        *p = sample_cbd(sigma, n as u8);
        ntt(p);
    }
    for i in 0..K {
        let mut t = sample_cbd(sigma, (K + i) as u8);
        ntt(&mut t);
        for (j, sj) in s.iter().enumerate() {
            mul_add(&mut t, &sample_ntt(rho, j as u8, i as u8), sj);
        }
        encode(&t, 12, &mut ek[384 * i..384 * (i + 1)]);
    }
    ek[384 * K..].copy_from_slice(rho);
    for i in 0..K {
        encode(&s[i], 12, &mut dk[384 * i..384 * (i + 1)]);
    }
}

fn pke_encrypt(ek: &[u8], m: &[u8], r: &[u8], ct: &mut [u8]) {
    let rho = &ek[384 * K..];
    let mut y = [[0u16; 256]; K];
    for (n, p) in y.iter_mut().enumerate() {
        *p = sample_cbd(r, n as u8);
        ntt(p);
    }
    for i in 0..K {
        let mut u = [0u16; 256];
        for (j, yj) in y.iter().enumerate() {
            mul_add(&mut u, &sample_ntt(rho, i as u8, j as u8), yj);
        }
        inv_ntt(&mut u);
        add(&mut u, &sample_cbd(r, (K + i) as u8));
        for c in u.iter_mut() {
            *c = compress(*c, DU);
        }
        encode(&u, DU, &mut ct[320 * i..320 * (i + 1)]);
    }
    let mut v = [0u16; 256];
    for (j, yj) in y.iter().enumerate() {
        mul_add(&mut v, &decode(&ek[384 * j..384 * (j + 1)], 12), yj);
    }
    inv_ntt(&mut v);
    add(&mut v, &sample_cbd(r, 2 * K as u8));
    // (A bit of the message is 0 or 1665, by multiplication.)
    let mut mu = decode(m, 1);
    for c in mu.iter_mut() {
        *c *= 1665;
    }
    add(&mut v, &mu);
    for c in v.iter_mut() {
        *c = compress(*c, DV);
    }
    encode(&v, DV, &mut ct[320 * K..]);
}

fn pke_decrypt(dk: &[u8], ct: &[u8], m: &mut [u8]) {
    let mut v = decode(&ct[320 * K..], DV);
    for c in v.iter_mut() {
        *c = decompress(*c, DV);
    }
    let mut w = [0u16; 256];
    for j in 0..K {
        let mut u = decode(&ct[320 * j..320 * (j + 1)], DU);
        for c in u.iter_mut() {
            *c = decompress(*c, DU);
        }
        ntt(&mut u);
        let s = decode(&dk[384 * j..384 * (j + 1)], 12);
        mul_add(&mut w, &s, &u);
    }
    inv_ntt(&mut w);
    for i in 0..256 {
        w[i] = compress(csub(v[i] as u32 + Q - w[i] as u32) as u16, 1);
    }
    encode(&w, 1, m);
}

// ── ML-KEM (Algorithms 16 to 21) ────────────────────────────────────────────────────────────

/// Section 7.2's check of an encapsulation key: every coefficient written in it is under q.
pub fn check_ek(ek: &[u8]) -> bool {
    if ek.len() != EK {
        return false;
    }
    let mut same = 0u8;
    for i in 0..K {
        let mut back = [0u8; 384];
        encode(&decode(&ek[384 * i..384 * (i + 1)], 12), 12, &mut back);
        for (a, b) in back.iter().zip(&ek[384 * i..384 * (i + 1)]) {
            same |= a ^ b;
        }
    }
    same == 0
}

/// Section 7.3's check of a decapsulation key: the hash it holds is its encapsulation key's.
pub fn check_dk(dk: &[u8]) -> bool {
    if dk.len() != DK {
        return false;
    }
    let mut h = [0u8; 32];
    hash(0, &[&dk[384 * K..768 * K + 32]], &mut h);
    let mut same = 0u8;
    for (a, b) in h.iter().zip(&dk[768 * K + 32..768 * K + 64]) {
        same |= a ^ b;
    }
    same == 0
}

/// ML-KEM.KeyGen_internal(d, z): `seed` is d then z, 64 bytes.
pub fn keygen(seed: &[u8; 64], ek: &mut [u8; EK], dk: &mut [u8; DK]) {
    pke_keygen(&seed[..32], ek, &mut dk[..384 * K]);
    dk[384 * K..768 * K + 32].copy_from_slice(&ek[..]);
    let mut h = [0u8; 32];
    hash(0, &[&ek[..]], &mut h);
    dk[768 * K + 32..768 * K + 64].copy_from_slice(&h);
    dk[768 * K + 64..].copy_from_slice(&seed[32..]);
}

/// ML-KEM.Encaps_internal(ek, m). False, and nothing written, for a key that fails its check.
pub fn encaps(ek: &[u8], m: &[u8; 32], ct: &mut [u8; CT], ss: &mut [u8; 32]) -> bool {
    if !check_ek(ek) {
        return false;
    }
    let mut h = [0u8; 32];
    hash(0, &[ek], &mut h);
    let mut g = [0u8; 64];
    hash(1, &[m, &h], &mut g);
    ss.copy_from_slice(&g[..32]);
    pke_encrypt(ek, m, &g[32..], ct);
    true
}

/// ML-KEM.Decaps_internal(dk, c). False, and nothing written, for a key that fails its check.
/// A ciphertext that was not made for this key gives a key all the same (FIPS 203's implicit
/// rejection): one that nobody else can know, in the same time as the true one.
pub fn decaps(dk: &[u8], ct: &[u8; CT], ss: &mut [u8; 32]) -> bool {
    if !check_dk(dk) {
        return false;
    }
    let ek = &dk[384 * K..768 * K + 32];
    let h = &dk[768 * K + 32..768 * K + 64];
    let z = &dk[768 * K + 64..];
    let mut m = [0u8; 32];
    pke_decrypt(&dk[..384 * K], ct, &mut m);
    let mut g = [0u8; 64];
    hash(1, &[&m, h], &mut g);
    let mut bad = [0u8; 32];
    hash(3, &[z, ct], &mut bad);
    let mut again = [0u8; CT];
    pke_encrypt(ek, &m, &g[32..], &mut again);
    let mut differ = 0u8;
    for i in 0..CT {
        differ |= ct[i] ^ again[i];
    }
    // 0xff where the two are the same, 0 where they are not.
    let mask = (((differ as u32).wrapping_sub(1)) >> 8) as u8;
    for i in 0..32 {
        ss[i] = (g[i] & mask) | (bad[i] & !mask);
    }
    true
}
