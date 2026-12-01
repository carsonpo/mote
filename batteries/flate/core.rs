//! DEFLATE (RFC 1951) both ways, with the zlib (RFC 1950) and gzip (RFC 1952)
//! wrappers and their checksums. `core` and `alloc` only: the compiler uses it
//! natively (icons, the wasm it embeds) and the `zip` battery carries it to
//! the browser.
//!
//! The compressor is LZ77 over a 32 KiB window (hash chains, one step of lazy
//! matching) with a Huffman code built per block; each block goes out stored,
//! fixed or dynamic, whichever is smallest.

use alloc::vec;
use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Error {
    /// The stream breaks a rule of the format.
    Damaged = 1,
    /// The stream stops before it is finished.
    Short = 2,
    /// There is no memory for the result.
    Memory = 3,
    /// A stored checksum or size is not that of the data.
    Checksum = 6,
}

// ---- checksums ----

const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
}
static CRC: [u32; 256] = crc_table();

pub fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c = CRC[((c ^ b as u32) & 255) as usize] ^ (c >> 8);
    }
    !c
}

pub fn adler32(data: &[u8]) -> u32 {
    let (a, b) = adler32_more((1, 0), data);
    b << 16 | a
}

/// The checksum's two sums, carried on over more data.
fn adler32_more((mut a, mut b): (u32, u32), data: &[u8]) -> (u32, u32) {
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (a, b)
}

// ---- the tables both directions share ----

const LEN_BASE: [u16; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// The order code-length code lengths are sent in.
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

const fn len_codes() -> [u8; 259] {
    let mut t = [0u8; 259];
    let mut c = 0;
    while c < 29 {
        let mut l = LEN_BASE[c] as usize;
        let end = if c == 28 { 259 } else { LEN_BASE[c + 1] as usize };
        while l < end {
            t[l] = c as u8;
            l += 1;
        }
        c += 1;
    }
    // 258 has its own code (28); 227..=257 are code 27.
    t[258] = 28;
    t
}
static LEN_CODE: [u8; 259] = len_codes();

fn dist_code(d: u32) -> usize {
    if d <= 2 {
        return d as usize - 1;
    }
    let n = 31 - (d - 1).leading_zeros();
    (2 * n + (((d - 1) >> (n - 1)) & 1)) as usize
}

fn fixed_lens() -> ([u8; 288], [u8; 30]) {
    let mut l = [8u8; 288];
    l[144..256].fill(9);
    l[256..280].fill(7);
    (l, [5u8; 30])
}

fn reverse(code: u32, len: u8) -> u32 {
    code.reverse_bits() >> (32 - len as u32)
}

/// The canonical code for each symbol, already reversed for an LSB-first stream.
fn codes(lens: &[u8]) -> Vec<u16> {
    let mut all = vec![0; lens.len()];
    each_code(lens, |s, code| all[s] = code);
    all
}

/// The same, one symbol at a time (those that have a code).
fn each_code(lens: &[u8], mut f: impl FnMut(usize, u16)) {
    let mut count = [0u32; 16];
    for &l in lens {
        count[l as usize] += 1;
    }
    count[0] = 0;
    let mut next = [0u32; 16];
    let mut code = 0;
    for b in 1..16 {
        code = (code + count[b - 1]) << 1;
        next[b] = code;
    }
    for (s, &l) in lens.iter().enumerate() {
        if l > 0 {
            f(s, reverse(next[l as usize], l) as u16);
            next[l as usize] += 1;
        }
    }
}

// ---- compressing ----

struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, n: u32) {
        self.acc |= (v as u64) << self.n;
        self.n += n;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    fn align(&mut self) {
        if self.n > 0 {
            self.out.push(self.acc as u8);
            self.acc = 0;
            self.n = 0;
        }
    }
}

/// Code lengths for `freq`, none over `limit` bits. Two symbols always get a
/// code, so no decoder meets an empty or one-leaf tree.
pub fn lengths(freq: &[u32], limit: usize) -> Vec<u8> {
    let mut leaves: Vec<(u32, usize)> = freq.iter().enumerate().filter(|(_, &f)| f > 0).map(|(i, &f)| (f, i)).collect();
    let mut spare = 0;
    while leaves.len() < 2 {
        if !leaves.iter().any(|&(_, s)| s == spare) {
            leaves.push((1, spare));
        }
        spare += 1;
    }
    // Sorted by hand (a shell sort): the library's sort is several kilobytes of wasm.
    let mut gap = leaves.len() / 2;
    while gap > 0 {
        for i in gap..leaves.len() {
            let x = leaves[i];
            let mut j = i;
            while j >= gap && leaves[j - gap] > x {
                leaves[j] = leaves[j - gap];
                j -= gap;
            }
            leaves[j] = x;
        }
        gap /= 2;
    }
    let n = leaves.len();
    // Huffman by two queues: the sorted leaves, and the nodes made so far
    // (which come out in rising weight).
    let mut weight: Vec<u64> = leaves.iter().map(|&(f, _)| f as u64).collect();
    weight.resize(2 * n - 1, 0);
    let mut parent = vec![0usize; 2 * n - 1];
    let (mut a, mut b) = (0, n);
    for k in n..2 * n - 1 {
        for _ in 0..2 {
            let x = if a < n && (b >= k || weight[a] <= weight[b]) {
                a += 1;
                a - 1
            } else {
                b += 1;
                b - 1
            };
            weight[k] += weight[x];
            parent[x] = k;
        }
    }
    let mut depth = vec![0usize; 2 * n - 1];
    for k in (0..2 * n - 2).rev() {
        depth[k] = depth[parent[k]] + 1;
    }
    // How many codes of each length, with the over-long ones folded into
    // `limit` and the code made whole again (as zlib and miniz do).
    let mut num = vec![0u32; limit + 1];
    for &d in &depth[..n] {
        num[d.min(limit)] += 1;
    }
    let mut total: u64 = (1..=limit).map(|i| (num[i] as u64) << (limit - i)).sum();
    while total > 1 << limit {
        num[limit] -= 1;
        for i in (1..limit).rev() {
            if num[i] > 0 {
                num[i] -= 1;
                num[i + 1] += 2;
                break;
            }
        }
        total -= 1;
    }
    // The rarest symbols take the longest codes.
    let mut lens = vec![0u8; freq.len()];
    let mut at = 0;
    for l in (1..=limit).rev() {
        for _ in 0..num[l] {
            lens[leaves[at].1] = l as u8;
            at += 1;
        }
    }
    lens
}

/// A literal is its byte; a match is `1 << 31 | length << 16 | distance - 1`.
const MATCH: u32 = 1 << 31;
const WINDOW: usize = 32768;
const HASH_BITS: u32 = 15;
const NONE: u32 = u32::MAX;
/// Symbols per block.
const BLOCK: usize = 1 << 16;

struct Finder<'a> {
    d: &'a [u8],
    head: Vec<u32>,
    prev: Vec<u32>,
    chain: usize,
}

impl Finder<'_> {
    fn hash(&self, i: usize) -> usize {
        let v = (self.d[i] as u32) << 16 | (self.d[i + 1] as u32) << 8 | self.d[i + 2] as u32;
        (v.wrapping_mul(0x9e37_79b1) >> (32 - HASH_BITS)) as usize
    }
    fn insert(&mut self, i: usize) {
        if i + 3 <= self.d.len() {
            let h = self.hash(i);
            self.prev[i & (WINDOW - 1)] = self.head[h];
            self.head[h] = i as u32;
        }
    }
    /// The longest earlier copy of what starts at `i`: (length, distance).
    fn find(&self, i: usize) -> (usize, usize) {
        let d = self.d;
        if i + 3 > d.len() {
            return (0, 0);
        }
        let max = (d.len() - i).min(258);
        let (mut best, mut dist) = (2, 0);
        let mut c = self.head[self.hash(i)];
        let mut left = self.chain;
        while c != NONE && left > 0 {
            let at = c as usize;
            if at >= i || i - at > WINDOW {
                break;
            }
            if d[at + best] == d[i + best] && d[at] == d[i] {
                let mut l = 0;
                while l < max && d[at + l] == d[i + l] {
                    l += 1;
                }
                if l > best {
                    best = l;
                    dist = i - at;
                    if l == max {
                        break;
                    }
                }
            }
            let next = self.prev[at & (WINDOW - 1)];
            if next != NONE && next >= c {
                break;
            }
            c = next;
            left -= 1;
        }
        // A three-byte match from far away costs more than three literals.
        if dist == 0 || (best == 3 && dist > 4096) {
            (0, 0)
        } else {
            (best, dist)
        }
    }
}

/// Raw DEFLATE. `level` 1 is fastest and 9 smallest; 6 is the usual middle.
pub fn deflate(data: &[u8], level: u32) -> Vec<u8> {
    let mut w = Bits { out: Vec::with_capacity(data.len() / 2 + 64), acc: 0, n: 0 };
    let chain = [4, 4, 8, 16, 32, 64, 128, 256, 1024, 4096][level.min(9) as usize];
    let lazy = if level >= 4 { 258 } else { 0 };
    let mut f = Finder { d: data, head: vec![NONE; 1 << HASH_BITS], prev: vec![NONE; WINDOW], chain };
    let mut syms: Vec<u32> = Vec::with_capacity(BLOCK.min(data.len() + 1));
    let (mut i, mut start) = (0, 0);
    let mut found: Option<(usize, usize)> = None;
    while i < data.len() {
        if syms.len() >= BLOCK {
            block(&mut w, &syms, &data[start..i], false);
            syms.clear();
            start = i;
        }
        let (len, dist) = found.take().unwrap_or_else(|| f.find(i));
        f.insert(i);
        if len < 3 {
            syms.push(data[i] as u32);
            i += 1;
            continue;
        }
        if len < lazy && i + 1 < data.len() {
            let next = f.find(i + 1);
            if next.0 > len {
                syms.push(data[i] as u32);
                i += 1;
                found = Some(next);
                continue;
            }
        }
        syms.push(MATCH | (len as u32) << 16 | (dist as u32 - 1));
        for k in 1..len {
            f.insert(i + k);
        }
        i += len;
    }
    block(&mut w, &syms, &data[start..], true);
    w.align();
    w.out
}

/// One block: its symbols in whichever of the three forms is smallest.
fn block(w: &mut Bits, syms: &[u32], raw: &[u8], last: bool) {
    let mut lf = [0u32; 286];
    let mut df = [0u32; 30];
    let mut extra = 0u64;
    for &s in syms {
        if s & MATCH == 0 {
            lf[s as usize] += 1;
        } else {
            let lc = LEN_CODE[(s >> 16 & 0x1ff) as usize] as usize;
            let dc = dist_code((s & 0xffff) + 1);
            lf[257 + lc] += 1;
            df[dc] += 1;
            extra += LEN_EXTRA[lc] as u64 + DIST_EXTRA[dc] as u64;
        }
    }
    lf[256] = 1;
    let ll = lengths(&lf, 15);
    let dl = lengths(&df, 15);
    let cost = |ll: &[u8], dl: &[u8]| -> u64 {
        let a: u64 = lf.iter().zip(ll).map(|(&f, &l)| f as u64 * l as u64).sum();
        let b: u64 = df.iter().zip(dl).map(|(&f, &l)| f as u64 * l as u64).sum();
        a + b + extra
    };
    // The dynamic header: both sets of lengths, run-length coded, then coded again.
    let nl = (257..=286).rev().find(|&n| ll[n - 1] != 0).unwrap_or(257);
    let nd = (1..=30).rev().find(|&n| dl[n - 1] != 0).unwrap_or(1);
    let all: Vec<u8> = ll[..nl].iter().chain(&dl[..nd]).copied().collect();
    let mut runs: Vec<(u8, u8)> = Vec::new(); // (code, extra bits' value)
    let mut k = 0;
    while k < all.len() {
        let v = all[k];
        let mut n = 1;
        while k + n < all.len() && all[k + n] == v {
            n += 1;
        }
        k += n;
        if v == 0 {
            while n >= 11 {
                let m = n.min(138);
                runs.push((18, (m - 11) as u8));
                n -= m;
            }
            if n >= 3 {
                runs.push((17, (n - 3) as u8));
                n = 0;
            }
        } else {
            runs.push((v, 0));
            n -= 1;
            while n >= 3 {
                let m = n.min(6);
                runs.push((16, (m - 3) as u8));
                n -= m;
            }
        }
        for _ in 0..n {
            runs.push((v, 0));
        }
    }
    let mut cf = [0u32; 19];
    for &(c, _) in &runs {
        cf[c as usize] += 1;
    }
    let cl = lengths(&cf, 7);
    let nc = (4..=19).rev().find(|&n| cl[ORDER[n - 1]] != 0).unwrap_or(4);
    let head: u64 = 14
        + 3 * nc as u64
        + runs
            .iter()
            .map(|&(c, _)| cl[c as usize] as u64 + [2, 3, 7][(c as usize).saturating_sub(16).min(2)] * (c >= 16) as u64)
            .sum::<u64>();
    let dynamic = head + cost(&ll, &dl);
    let (fl, fd) = fixed_lens();
    let fixed = cost(&fl[..286], &fd);
    let stored = (raw.len() as u64 + 5 * raw.len().div_ceil(65535).max(1) as u64) * 8;

    if stored < dynamic.min(fixed) {
        let mut chunks = raw.chunks(65535).peekable();
        if raw.is_empty() {
            w.put(last as u32, 3);
            w.align();
            w.out.extend([0, 0, 255, 255]);
        }
        while let Some(c) = chunks.next() {
            w.put((last && chunks.peek().is_none()) as u32, 3);
            w.align();
            w.out.extend((c.len() as u16).to_le_bytes());
            w.out.extend((!(c.len() as u16)).to_le_bytes());
            w.out.extend_from_slice(c);
        }
        return;
    }
    let (ll, dl): (Vec<u8>, Vec<u8>) = if fixed <= dynamic {
        w.put(last as u32 | 1 << 1, 3);
        (fl.to_vec(), fd.to_vec())
    } else {
        w.put(last as u32 | 2 << 1, 3);
        w.put(nl as u32 - 257, 5);
        w.put(nd as u32 - 1, 5);
        w.put(nc as u32 - 4, 4);
        for &o in &ORDER[..nc] {
            w.put(cl[o] as u32, 3);
        }
        let cc = codes(&cl);
        for &(c, x) in &runs {
            w.put(cc[c as usize] as u32, cl[c as usize] as u32);
            match c {
                16 => w.put(x as u32, 2),
                17 => w.put(x as u32, 3),
                18 => w.put(x as u32, 7),
                _ => {}
            }
        }
        (ll, dl)
    };
    let (lc, dc) = (codes(&ll), codes(&dl));
    for &s in syms {
        if s & MATCH == 0 {
            w.put(lc[s as usize] as u32, ll[s as usize] as u32);
        } else {
            let len = s >> 16 & 0x1ff;
            let dist = (s & 0xffff) + 1;
            let c = LEN_CODE[len as usize] as usize;
            w.put(lc[257 + c] as u32, ll[257 + c] as u32);
            w.put(len - LEN_BASE[c] as u32, LEN_EXTRA[c] as u32);
            let c = dist_code(dist);
            w.put(dc[c] as u32, dl[c] as u32);
            w.put(dist - DIST_BASE[c] as u32, DIST_EXTRA[c] as u32);
        }
    }
    w.put(lc[256] as u32, ll[256] as u32);
}

// ---- decompressing ----

struct Reader<'a> {
    d: &'a [u8],
    at: usize,
    acc: u64,
    n: u32,
}

impl Reader<'_> {
    fn fill(&mut self) {
        while self.n <= 56 && self.at < self.d.len() {
            self.acc |= (self.d[self.at] as u64) << self.n;
            self.at += 1;
            self.n += 8;
        }
    }
    fn bits(&mut self, n: u32) -> Result<u32, Error> {
        if n == 0 {
            return Ok(0);
        }
        self.fill();
        if self.n < n {
            return Err(Error::Short);
        }
        let v = (self.acc & ((1u64 << n) - 1)) as u32;
        self.acc >>= n;
        self.n -= n;
        Ok(v)
    }
    /// The next symbol of a code: one look into its table.
    fn sym(&mut self, t: &Table) -> Result<usize, Error> {
        self.fill();
        let e = t.at[(self.acc & ((1u64 << t.bits) - 1)) as usize];
        let len = (e & 15) as u32;
        if len == 0 {
            return Err(if self.n < t.bits { Error::Short } else { Error::Damaged });
        }
        if self.n < len {
            return Err(Error::Short);
        }
        self.acc >>= len;
        self.n -= len;
        Ok((e >> 4) as usize)
    }
}

/// A code as a table from the next `bits` bits to `symbol << 4 | length`.
struct Table {
    at: Vec<u16>,
    bits: u32,
}

/// Made anew in the place of the one before: a stream has one for each of its
/// blocks, and memory is only given back when a call is over.
fn table(lens: &[u8], t: &mut Table) -> Result<(), Error> {
    let bits = lens.iter().copied().max().unwrap_or(0).max(1) as u32;
    let mut count = [0u32; 16];
    for &l in lens {
        count[l as usize] += 1;
    }
    count[0] = 0;
    // More codes than the lengths have room for is damage; fewer is allowed
    // (a lone distance code), and the unused patterns stay empty.
    let mut left = 1i64;
    for c in &count[1..] {
        left = (left << 1) - *c as i64;
        if left < 0 {
            return Err(Error::Damaged);
        }
    }
    t.bits = bits;
    t.at.clear();
    t.at.resize(1 << bits, 0);
    each_code(lens, |s, code| {
        let mut i = code as usize;
        while i < t.at.len() {
            t.at[i] = (s as u16) << 4 | lens[s] as u16;
            i += 1 << lens[s];
        }
    });
    Ok(())
}

/// Inflates the raw DEFLATE stream at the front of `data` onto `out`, and
/// says how many bytes of `data` it was.
pub fn inflate_into(data: &[u8], out: &mut Vec<u8>) -> Result<usize, Error> {
    inflate_by(data, out, |out, need| {
        out.try_reserve(if need > 258 { need } else { out.len().max(1 << 16) }).map_err(|_| Error::Memory)
    })
}

/// The same; `room` is asked for `need` bytes of spare capacity whenever there
/// may be less. (It may take bytes away from the front of `out`, but for the
/// last 32 KiB, which what follows may still repeat.)
fn inflate_by(
    data: &[u8],
    out: &mut Vec<u8>,
    mut room: impl FnMut(&mut Vec<u8>, usize) -> Result<(), Error>,
) -> Result<usize, Error> {
    let mut r = Reader { d: data, at: 0, acc: 0, n: 0 };
    let base = out.len();
    // The block's two codes, and the one their lengths are written in.
    let mut ct = Table { at: Vec::new(), bits: 0 };
    let mut lt = Table { at: Vec::new(), bits: 0 };
    let mut dt = Table { at: Vec::new(), bits: 0 };
    loop {
        let last = r.bits(1)? == 1;
        match r.bits(2)? {
            0 => {
                // Stored: back to a byte boundary, then length and its complement.
                r.at -= (r.n / 8) as usize;
                r.acc = 0;
                r.n = 0;
                let h = data.get(r.at..r.at + 4).ok_or(Error::Short)?;
                let len = u16::from_le_bytes([h[0], h[1]]);
                if len != !u16::from_le_bytes([h[2], h[3]]) {
                    return Err(Error::Damaged);
                }
                let body = data.get(r.at + 4..r.at + 4 + len as usize).ok_or(Error::Short)?;
                if out.capacity() - out.len() < body.len() {
                    room(out, body.len())?;
                }
                out.extend_from_slice(body);
                r.at += 4 + len as usize;
                if last {
                    break;
                }
                continue;
            }
            1 => {
                let (l, d) = fixed_lens();
                table(&l, &mut lt)?;
                table(&d, &mut dt)?;
            }
            2 => {
                let nl = r.bits(5)? as usize + 257;
                let nd = r.bits(5)? as usize + 1;
                let nc = r.bits(4)? as usize + 4;
                if nl > 286 || nd > 30 {
                    return Err(Error::Damaged);
                }
                let mut cl = [0u8; 19];
                for &o in &ORDER[..nc] {
                    cl[o] = r.bits(3)? as u8;
                }
                table(&cl, &mut ct)?;
                let mut lens = [0u8; 286 + 30];
                let mut k = 0;
                while k < nl + nd {
                    let (v, n) = match r.sym(&ct)? {
                        s @ 0..=15 => (s as u8, 1),
                        16 => {
                            if k == 0 {
                                return Err(Error::Damaged);
                            }
                            (lens[k - 1], 3 + r.bits(2)? as usize)
                        }
                        17 => (0, 3 + r.bits(3)? as usize),
                        _ => (0, 11 + r.bits(7)? as usize),
                    };
                    if k + n > nl + nd {
                        return Err(Error::Damaged);
                    }
                    lens[k..k + n].fill(v);
                    k += n;
                }
                if lens[256] == 0 {
                    return Err(Error::Damaged);
                }
                table(&lens[..nl], &mut lt)?;
                table(&lens[nl..nl + nd], &mut dt)?;
            }
            _ => return Err(Error::Damaged),
        }
        loop {
            if out.capacity() - out.len() < 258 {
                room(out, 258)?;
            }
            let s = r.sym(&lt)?;
            if s < 256 {
                out.push(s as u8);
            } else if s == 256 {
                break;
            } else {
                let c = s - 257;
                if c >= 29 {
                    return Err(Error::Damaged);
                }
                let len = LEN_BASE[c] as usize + r.bits(LEN_EXTRA[c] as u32)? as usize;
                let c = r.sym(&dt)?;
                if c >= 30 {
                    return Err(Error::Damaged);
                }
                let dist = DIST_BASE[c] as usize + r.bits(DIST_EXTRA[c] as u32)? as usize;
                if dist > out.len() - base {
                    return Err(Error::Damaged);
                }
                let from = out.len() - dist;
                if dist >= len {
                    out.extend_from_within(from..from + len);
                } else {
                    for k in 0..len {
                        let b = out[from + k];
                        out.push(b);
                    }
                }
            }
        }
        if last {
            break;
        }
    }
    // Whole bytes read ahead but not used belong to whatever follows.
    Ok(r.at - (r.n / 8) as usize)
}

pub fn inflate(data: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    inflate_into(data, &mut out)?;
    Ok(out)
}

// ---- decompressing a piece at a time ----

/// One step of a raw DEFLATE stream inflated a piece at a time
/// (`inflate_more`): what it must remember for the next piece, as bytes (so
/// that its caller holds it, may hand it to any worker, and may keep it to go
/// on from later), how much of the piece it used, and what it gave.
pub struct Step {
    pub state: Vec<u8>,
    pub used: usize,
    pub out: Vec<u8>,
    /// The stream's last block has ended: what follows it in the piece is not the stream's.
    pub done: bool,
    /// The CRC-32 of everything the stream has given so far, and how many bytes that is.
    pub crc: u32,
    pub total: u64,
}

// The state's bytes: stage, last, bits held, kind of code; the bits (u32); what is
// left of a stored block (u32); the total (u64); the running CRC (u32); how many
// length and distance codes (u16 each); their lengths (316); then the history, the
// last 32 KiB given, which what follows may repeat.
const HEAD: usize = 28;
const LENS: usize = 286 + 30;
const HISTORY: usize = 1 << 15;
// Where in a stream it is: before a block's header, in a stored block, in a coded one, past the end.
const AT_HEADER: u8 = 0;
const AT_STORED: u8 = 1;
const AT_CODES: u8 = 2;
const AT_END: u8 = 3;

/// Goes on from `state` (empty: the start of a stream) over `data`, giving at
/// most about `max` bytes (a match may go 258 past). A piece may end anywhere,
/// inside a code or a block's header: what was begun there and not finished is
/// not used, and is to be handed over again with more after it.
pub fn inflate_more(state: &[u8], data: &[u8], max: usize) -> Result<Step, Error> {
    let fresh = state.is_empty();
    if !fresh && state.len() < HEAD + LENS {
        return Err(Error::Damaged);
    }
    let get32 = |at: usize| u32::from_le_bytes([state[at], state[at + 1], state[at + 2], state[at + 3]]);
    let (mut stage, mut last, held, mut kind, acc, mut stored, mut total, mut crc, mut nl, mut nd) = if fresh {
        (AT_HEADER, false, 0u32, 0u8, 0u64, 0usize, 0u64, !0u32, 0usize, 0usize)
    } else {
        let mut t = [0u8; 8];
        t.copy_from_slice(&state[12..20]);
        (
            state[0],
            state[1] != 0,
            state[2] as u32,
            state[3],
            get32(4) as u64,
            get32(8) as usize,
            u64::from_le_bytes(t),
            get32(20),
            u16::from_le_bytes([state[24], state[25]]) as usize,
            u16::from_le_bytes([state[26], state[27]]) as usize,
        )
    };
    if held > 7 || stage > AT_END || nl > 286 || nd > 30 || (stage == AT_CODES && kind == 2 && nl < 257) {
        return Err(Error::Damaged);
    }
    let mut lens = [0u8; LENS];
    if !fresh {
        lens.copy_from_slice(&state[HEAD..HEAD + LENS]);
    }
    // The output, after the history it may reach back into.
    let history = if fresh { &[][..] } else { &state[HEAD + LENS..] };
    let mut out = Vec::new();
    out.try_reserve(history.len() + max.min(1 << 26) + 258).map_err(|_| Error::Memory)?;
    out.extend_from_slice(history);
    let base = history.len();
    let mut r = Reader { d: data, at: 0, acc, n: held };
    let mut lt = Table { at: Vec::new(), bits: 0 };
    let mut dt = Table { at: Vec::new(), bits: 0 };
    let mut ct = Table { at: Vec::new(), bits: 0 };
    if stage == AT_CODES {
        if kind == 1 {
            let (l, d) = fixed_lens();
            table(&l, &mut lt)?;
            table(&d, &mut dt)?;
        } else {
            table(&lens[..nl], &mut lt)?;
            table(&lens[nl..nl + nd], &mut dt)?;
        }
    }
    'pieces: while stage != AT_END && out.len() - base < max {
        match stage {
            AT_HEADER => {
                let kept = (r.at, r.acc, r.n);
                let header = (|| -> Result<(), Error> {
                    last = r.bits(1)? == 1;
                    match r.bits(2)? {
                        0 => {
                            // Stored: back to a byte boundary, then its length and that length's complement.
                            r.at -= (r.n / 8) as usize;
                            r.acc = 0;
                            r.n = 0;
                            let h = data.get(r.at..r.at + 4).ok_or(Error::Short)?;
                            let len = u16::from_le_bytes([h[0], h[1]]);
                            if len != !u16::from_le_bytes([h[2], h[3]]) {
                                return Err(Error::Damaged);
                            }
                            r.at += 4;
                            stored = len as usize;
                            stage = AT_STORED;
                        }
                        1 => {
                            let (l, d) = fixed_lens();
                            table(&l, &mut lt)?;
                            table(&d, &mut dt)?;
                            kind = 1;
                            stage = AT_CODES;
                        }
                        2 => {
                            let l = r.bits(5)? as usize + 257;
                            let d = r.bits(5)? as usize + 1;
                            let nc = r.bits(4)? as usize + 4;
                            if l > 286 || d > 30 {
                                return Err(Error::Damaged);
                            }
                            let mut cl = [0u8; 19];
                            for &o in &ORDER[..nc] {
                                cl[o] = r.bits(3)? as u8;
                            }
                            table(&cl, &mut ct)?;
                            let mut ls = [0u8; LENS];
                            let mut k = 0;
                            while k < l + d {
                                let (v, n) = match r.sym(&ct)? {
                                    s @ 0..=15 => (s as u8, 1),
                                    16 => {
                                        if k == 0 {
                                            return Err(Error::Damaged);
                                        }
                                        (ls[k - 1], 3 + r.bits(2)? as usize)
                                    }
                                    17 => (0, 3 + r.bits(3)? as usize),
                                    _ => (0, 11 + r.bits(7)? as usize),
                                };
                                if k + n > l + d {
                                    return Err(Error::Damaged);
                                }
                                ls[k..k + n].fill(v);
                                k += n;
                            }
                            if ls[256] == 0 {
                                return Err(Error::Damaged);
                            }
                            table(&ls[..l], &mut lt)?;
                            table(&ls[l..l + d], &mut dt)?;
                            lens = ls;
                            nl = l;
                            nd = d;
                            kind = 2;
                            stage = AT_CODES;
                        }
                        _ => return Err(Error::Damaged),
                    }
                    Ok(())
                })();
                match header {
                    Ok(()) => {}
                    Err(Error::Short) => {
                        (r.at, r.acc, r.n) = kept;
                        break 'pieces;
                    }
                    Err(e) => return Err(e),
                }
            }
            AT_STORED => {
                if stored == 0 {
                    stage = if last { AT_END } else { AT_HEADER };
                    continue;
                }
                let k = stored.min(data.len() - r.at).min(max - (out.len() - base));
                if k == 0 {
                    break 'pieces;
                }
                out.extend_from_slice(&data[r.at..r.at + k]);
                r.at += k;
                stored -= k;
            }
            _ => loop {
                if out.len() - base >= max {
                    break 'pieces;
                }
                let kept = (r.at, r.acc, r.n);
                // A literal (`(byte, 0)`), a match (`(length, distance)`), or the block's end (None).
                let step = (|| -> Result<Option<(usize, usize)>, Error> {
                    let s = r.sym(&lt)?;
                    if s < 256 {
                        return Ok(Some((s, 0)));
                    }
                    if s == 256 {
                        return Ok(None);
                    }
                    let c = s - 257;
                    if c >= 29 {
                        return Err(Error::Damaged);
                    }
                    let len = LEN_BASE[c] as usize + r.bits(LEN_EXTRA[c] as u32)? as usize;
                    let c = r.sym(&dt)?;
                    if c >= 30 {
                        return Err(Error::Damaged);
                    }
                    Ok(Some((len, DIST_BASE[c] as usize + r.bits(DIST_EXTRA[c] as u32)? as usize)))
                })();
                match step {
                    Ok(Some((byte, 0))) => out.push(byte as u8),
                    Ok(Some((len, dist))) => {
                        // (The history is the last 32 KiB given, or all of it: nothing reaches before.)
                        if dist > out.len() {
                            return Err(Error::Damaged);
                        }
                        let from = out.len() - dist;
                        if dist >= len {
                            out.extend_from_within(from..from + len);
                        } else {
                            for k in 0..len {
                                let b = out[from + k];
                                out.push(b);
                            }
                        }
                    }
                    Ok(None) => {
                        stage = if last { AT_END } else { AT_HEADER };
                        break;
                    }
                    Err(Error::Short) => {
                        (r.at, r.acc, r.n) = kept;
                        break 'pieces;
                    }
                    Err(e) => return Err(e),
                }
            },
        }
    }
    // Whole bytes read ahead are not used; a stream that goes on keeps the bits of the byte
    // it has begun (and one that ended has none it needs).
    let used = r.at - (r.n / 8) as usize;
    let held = if stage == AT_END { 0 } else { r.n % 8 };
    let bits = (r.acc & ((1u64 << held) - 1)) as u32;
    for &b in &out[base..] {
        crc = CRC[((crc ^ b as u32) & 255) as usize] ^ (crc >> 8);
    }
    total += (out.len() - base) as u64;
    let keep = out.len().min(HISTORY);
    let mut s = Vec::new();
    s.try_reserve(HEAD + LENS + keep).map_err(|_| Error::Memory)?;
    s.extend_from_slice(&[stage, last as u8, held as u8, kind]);
    s.extend_from_slice(&bits.to_le_bytes());
    s.extend_from_slice(&(stored as u32).to_le_bytes());
    s.extend_from_slice(&total.to_le_bytes());
    s.extend_from_slice(&crc.to_le_bytes());
    s.extend_from_slice(&(nl as u16).to_le_bytes());
    s.extend_from_slice(&(nd as u16).to_le_bytes());
    s.extend_from_slice(&lens);
    s.extend_from_slice(&out[out.len() - keep..]);
    let out = out.split_off(base);
    Ok(Step { state: s, used, out, done: stage == AT_END, crc: !crc, total })
}

// ---- the two wrappers ----

pub fn zlib(data: &[u8], level: u32) -> Vec<u8> {
    let mut out = vec![0x78, 0x9c];
    out.extend(deflate(data, level));
    out.extend(adler32(data).to_be_bytes());
    out
}

pub fn unzlib(data: &[u8]) -> Result<Vec<u8>, Error> {
    if data.len() < 6 {
        return Err(Error::Short);
    }
    if data[0] & 15 != 8 || (data[0] as u32 * 256 + data[1] as u32) % 31 != 0 || data[1] & 0x20 != 0 {
        return Err(Error::Damaged);
    }
    let mut out = Vec::new();
    let used = 2 + inflate_into(&data[2..], &mut out)?;
    let sum = data.get(used..used + 4).ok_or(Error::Short)?;
    if sum != adler32(&out).to_be_bytes() {
        return Err(Error::Checksum);
    }
    Ok(out)
}

/// `unzlib`, handed over in pieces as they come: what it holds at any one time
/// is a third of a megabyte. `each` may say that it has had enough.
pub fn unzlib_through(data: &[u8], mut each: impl FnMut(&[u8]) -> bool) -> Result<(), Error> {
    const HISTORY: usize = 1 << 15;
    if data.len() < 6 {
        return Err(Error::Short);
    }
    if data[0] & 15 != 8 || (data[0] as u32 * 256 + data[1] as u32) % 31 != 0 || data[1] & 0x20 != 0 {
        return Err(Error::Damaged);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(HISTORY + (1 << 18)).map_err(|_| Error::Memory)?;
    // How much of `out` has been handed over, and the checksum of all that has.
    let (mut sent, mut sum) = (0, (1, 0));
    let mut enough = false;
    let used = inflate_by(&data[2..], &mut out, |out, _| {
        sum = adler32_more(sum, &out[sent..]);
        enough = enough || !each(&out[sent..]);
        if out.len() > HISTORY {
            out.drain(..out.len() - HISTORY);
        }
        sent = out.len();
        Ok(())
    })?;
    sum = adler32_more(sum, &out[sent..]);
    if !enough {
        each(&out[sent..]);
    }
    if data.get(2 + used..2 + used + 4).ok_or(Error::Short)? != (sum.1 << 16 | sum.0).to_be_bytes() {
        return Err(Error::Checksum);
    }
    Ok(())
}

pub fn gzip(data: &[u8], level: u32) -> Vec<u8> {
    // No name, no time: the same bytes in give the same bytes out.
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    out.extend(deflate(data, level));
    out.extend(crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// Every member of a gzip file, one after another.
pub fn gunzip(data: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        let h = data.get(at..at + 10).ok_or(Error::Short)?;
        if h[0] != 0x1f || h[1] != 0x8b || h[2] != 8 || h[3] & 0xe0 != 0 {
            return Err(Error::Damaged);
        }
        let flags = h[3];
        at += 10;
        if flags & 4 != 0 {
            let n = data.get(at..at + 2).ok_or(Error::Short)?;
            at += 2 + u16::from_le_bytes([n[0], n[1]]) as usize;
        }
        for bit in [8, 16] {
            if flags & bit != 0 {
                let end = data.get(at..).and_then(|d| d.iter().position(|&b| b == 0)).ok_or(Error::Short)?;
                at += end + 1;
            }
        }
        if flags & 2 != 0 {
            at += 2;
        }
        let from = out.len();
        at += inflate_into(data.get(at..).ok_or(Error::Short)?, &mut out)?;
        let t = data.get(at..at + 8).ok_or(Error::Short)?;
        let member = &out[from..];
        if t[..4] != crc32(member).to_le_bytes() || t[4..] != (member.len() as u32).to_le_bytes() {
            return Err(Error::Checksum);
        }
        at += 8;
        if at >= data.len() {
            return Ok(out);
        }
    }
}
