// SHA-256 (FIPS 180-4) and the search a proof of work is: the last four bytes of a message
// counted up until its hash begins with enough zero bits. On `core` alone. This file is included
// by the wasm battery (`lib.rs`) and by the compiler's tests.
//
// Nothing here is secret (a proof of work is sent with the request it is for), so nothing here is
// written to take the same time whatever it reads.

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

const START: [u32; 8] =
    [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];

/// One block of 64 bytes into the state.
#[inline(always)]
fn compress(h: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
        *x = x.wrapping_add(y);
    }
}

/// The state after the whole blocks of `msg` that end before its last four bytes, and what is
/// left of it with SHA-256's padding: one block or two, in `tail`. Gives how many, and where in
/// `tail` the last four bytes of the message stand.
fn prepare(msg: &[u8], tail: &mut [u8; 128]) -> ([u32; 8], usize, usize) {
    let whole = (msg.len() - 4) / 64;
    let mut h = START;
    for i in 0..whole {
        compress(&mut h, &msg[64 * i..64 * i + 64]);
    }
    let rest = &msg[64 * whole..];
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 0x80;
    let blocks = if rest.len() + 9 <= 64 { 1 } else { 2 };
    tail[64 * blocks - 8..64 * blocks].copy_from_slice(&(msg.len() as u64 * 8).to_be_bytes());
    (h, blocks, rest.len() - 4)
}

/// SHA-256 of a message of four bytes or more (what the search hashes, for the tests).
pub fn sha256(msg: &[u8]) -> [u8; 32] {
    let mut tail = [0u8; 128];
    let (mut h, blocks, _) = prepare(msg, &mut tail);
    for b in 0..blocks {
        compress(&mut h, &tail[64 * b..64 * b + 64]);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

/// The first count from `from`, among `tries` of them, that written (the big end first) over the
/// last four bytes of `msg` gives it a SHA-256 beginning with `bits` zero bits (64 at most); it is
/// left written there. None where no count of those does.
pub fn search(msg: &mut [u8], bits: u32, from: u32, tries: u64) -> Option<u32> {
    if msg.len() < 4 {
        return None;
    }
    let mut tail = [0u8; 128];
    let (mid, blocks, at) = prepare(msg, &mut tail);
    let bits = bits.min(64);
    let mut count = from;
    for _ in 0..tries {
        tail[at..at + 4].copy_from_slice(&count.to_be_bytes());
        let mut h = mid;
        compress(&mut h, &tail[..64]);
        if blocks == 2 {
            compress(&mut h, &tail[64..]);
        }
        let front = ((h[0] as u64) << 32) | h[1] as u64;
        if bits == 0 || front >> (64 - bits) == 0 {
            let n = msg.len();
            msg[n - 4..].copy_from_slice(&count.to_be_bytes());
            return Some(count);
        }
        count = count.wrapping_add(1);
        if count == 0 {
            return None;
        }
    }
    None
}
