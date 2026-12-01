//! The search battery: full-text search ranked by BM25, behind a wasm
//! interface. Built with `rustc` alone: `core` and `alloc`, no crate and no
//! `std`. `../rt.rs` is the allocator and how data crosses.
//!
//! An index is made of segments. A segment is made once from documents (an
//! id and a few named fields of text each) and is a block of bytes the page
//! keeps, stores, seals; segments are searched together, and joined into one
//! by `merge`. Nothing of a call stays in this module after it but what the
//! page left below its mark (`mark`, `back_to`): a page that keeps segments
//! loaded writes them there once, and each query works above them.
//!
//! Words. A text is cut wherever a character is neither a letter, a digit nor
//! a mark. Each character is folded first (`fold.rs`, written by `fold.mjs`
//! from Unicode's own tables): its compatibility decomposition (NFKD) less
//! the marks that are accents, lower-cased, so "Ünïcödé", "UNICODE" and
//! "ｕｎｉｃｏｄｅ" are one word, "ﬁ" is "fi", "①" is "1"; and a few letters
//! that Unicode does not decompose are read as plain ones: ß and ẞ "ss", ı
//! "i", ø "o", ł "l", đ and ð "d", æ "ae", œ "oe", þ "th". There are no rules
//! of one language: İ and I are both "i". A word over 64 bytes is cut there.
//! Han, hiragana, katakana and Hangul are written without spaces between
//! words: a run of them is indexed as its overlapping pairs of characters
//! (東京都 is 東京 and 京都), and its last character alone, so that one
//! character is found too. Other scripts written without spaces (Thai, Lao,
//! Khmer, Burmese) are not cut: a run of them is one word.
//! There is no stemming and no list of words to ignore: BM25's own weighting
//! makes common words count for little.
//!
//! Ranking: BM25 (Robertson and Spärck Jones, k1 = 1.2, b = 0.75) over
//! weighted fields (BM25F): for each term of a query in a document,
//!   tf' = Σ over fields of weight × tf / (1 − b + b × length / average length)
//!   idf × tf' × (k1 + 1) / (tf' + k1),  idf = ln(1 + (N − df + 0.5) / (df + 0.5))
//! summed over the terms. N, df and the average lengths are of all the
//! segments searched together, so a document's score does not depend on how
//! the documents were split into segments. (A document that is removed still
//! counts in them until a merge leaves it out, as in Lucene.)
//!
//! A query: words; "a phrase" in quotes, its words in that order; a word
//! ending in `*`, any word that starts with it; `field:word` (or
//! `field:"a phrase"`), in that field only, where a segment has a field of
//! that name. A word that is cut into several (don't, ada@example.com,
//! 東京都) is a phrase of them. A run of CJK characters is a phrase of its
//! pairs; one character alone is the prefix of the pairs it begins.
//!
//! A segment, little-endian ("MSE1": format 1):
//!   0  "MSE1"  4 documents N  8 terms T  12 fields F
//!   16 where each table starts: ids, id text, lengths, ids sorted, term
//!      directory, term text, postings, fields (8 × u32)
//!   ids: N + 1 offsets (u32) into the id text
//!   lengths: N × F words (u16, at most 65535)
//!   ids sorted: N document numbers, in the order of their ids' bytes
//!   term directory: T + 1 offsets (u32) into the term text; terms in order
//!   postings: T offsets (u32) of each term's record:
//!     df, the documents' length in bytes (varints); the documents: each its
//!     number less the one before, then which fields hold the term and how
//!     often: one field (0 to 6) 1 to 15 times is one byte, field × 16 +
//!     count; else 0x80 + a bit for each field (0 to 6, not all seven), or 0xff and a byte
//!     of them, then the count in each; then the positions: for each
//!     document and each of its fields, the positions less the one before
//!   fields: F × (name length u8, name, total of their lengths u64)
#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

include!("../rt.rs");
include!("fold.rs");

const K1: f64 = 1.2;
const B: f64 = 0.75;
const MAGIC: &[u8; 4] = b"MSE1";
const HEAD: usize = 48;
/// A segment has eight fields at most (which of them hold a term is a byte).
const MOST_FIELDS: usize = 8;

/// The natural logarithm, for x > 0 (there is no `std` to ask): x is
/// m × 2^e with m in [1, 2), and ln m = 2 atanh((m − 1) / (m + 1)).
fn ln(x: f64) -> f64 {
    let bits = x.to_bits();
    let e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    let y = (m - 1.0) / (m + 1.0);
    let y2 = y * y;
    let (mut term, mut sum, mut k) = (y, 0.0, 1.0);
    while k < 40.0 {
        sum += term / k;
        term *= y2;
        k += 2.0;
    }
    e as f64 * core::f64::consts::LN_2 + 2.0 * sum
}

// ---- characters and words ----

fn in_ranges(t: &[(u32, u32)], c: u32) -> bool {
    match t.binary_search_by(|r| {
        if r.1 < c {
            core::cmp::Ordering::Less
        } else if r.0 > c {
            core::cmp::Ordering::Greater
        } else {
            core::cmp::Ordering::Equal
        }
    }) {
        Ok(_) => true,
        Err(_) => false,
    }
}

/// What a character folds to (see the top), handed out one character at a time.
fn fold(c: char, mut each: impl FnMut(char)) {
    if c.is_ascii() {
        each(c.to_ascii_lowercase());
        return;
    }
    if let Ok(i) = FOLD_FROM.binary_search(&(c as u32)) {
        for x in FOLD_TO[FOLD_AT[i] as usize..FOLD_AT[i + 1] as usize].chars() {
            each(x);
        }
        return;
    }
    for l in c.to_lowercase() {
        each(l);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A word of letters and digits.
    Word,
    /// Two CJK characters.
    Pair,
    /// The last CJK character of a run of two or more (where the run ends, so that it is found).
    Last,
    /// A CJK character with none beside it.
    Lone,
}

const MOST_WORD: usize = 64;

/// The words of a text, folded, in order: each with its kind, its position
/// (counted in words), and where it is in the text in UTF-16 units (from, to).
fn words(text: &str, mut each: impl FnMut(&str, Kind, u32, u32, u32)) {
    let mut word = String::new();
    let mut wfrom = 0u32;
    let mut wto = 0u32;
    // The run of CJK characters: each one folded, where it is.
    let mut run: Vec<(String, u32, u32)> = Vec::new();
    let mut pos = 0u32;
    let mut at = 0u32;
    let mut pair = String::new();
    let end_word =
        |word: &mut String, from: u32, to: u32, pos: &mut u32, each: &mut dyn FnMut(&str, Kind, u32, u32, u32)| {
            if !word.is_empty() {
                each(word, Kind::Word, *pos, from, to);
                *pos += 1;
                word.clear();
            }
        };
    let end_run = |run: &mut Vec<(String, u32, u32)>,
                   pos: &mut u32,
                   pair: &mut String,
                   each: &mut dyn FnMut(&str, Kind, u32, u32, u32)| {
        if run.len() == 1 {
            each(&run[0].0, Kind::Lone, *pos, run[0].1, run[0].2);
            *pos += 1;
        } else if run.len() > 1 {
            for i in 0..run.len() - 1 {
                pair.clear();
                pair.push_str(&run[i].0);
                pair.push_str(&run[i + 1].0);
                each(pair, Kind::Pair, *pos, run[i].1, run[i + 1].2);
                *pos += 1;
            }
            let last = &run[run.len() - 1];
            each(&last.0, Kind::Last, *pos, last.1, last.2);
            *pos += 1;
        }
        run.clear();
    };
    let each: &mut dyn FnMut(&str, Kind, u32, u32, u32) = &mut each;
    for c in text.chars() {
        let from = at;
        at += c.len_utf16() as u32;
        let to = at;
        fold(c, |x| {
            let xc = x as u32;
            if xc >= 0x80 && in_ranges(&CJK, xc) {
                end_word(&mut word, wfrom, wto, &mut pos, each);
                let mut s = String::new();
                s.push(x);
                run.push((s, from, to));
            } else if xc >= 0x80 && in_ranges(&MARKS, xc) {
                // A mark belongs to what it follows.
                if let Some(last) = run.last_mut() {
                    last.0.push(x);
                    last.2 = to;
                } else if !word.is_empty() {
                    if word.len() + x.len_utf8() <= MOST_WORD {
                        word.push(x);
                    }
                    wto = to;
                }
            } else if x.is_alphanumeric() {
                end_run(&mut run, &mut pos, &mut pair, each);
                if word.is_empty() {
                    wfrom = from;
                }
                if word.len() + x.len_utf8() <= MOST_WORD {
                    word.push(x);
                }
                wto = to;
            } else {
                end_word(&mut word, wfrom, wto, &mut pos, each);
                end_run(&mut run, &mut pos, &mut pair, each);
            }
        });
    }
    end_word(&mut word, wfrom, wto, &mut pos, each);
    end_run(&mut run, &mut pos, &mut pair, each);
}

// ---- reading bytes ----

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn put_var(o: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        o.push(v as u8 | 0x80);
        v >>= 7;
    }
    o.push(v as u8);
}

/// A varint at `*at`, which moves past it. (A broken one ends as 0.)
#[inline(always)]
fn var(d: &[u8], at: &mut usize) -> u32 {
    let mut v = 0u32;
    let mut shift = 0;
    while let Some(&b) = d.get(*at) {
        *at += 1;
        v |= ((b & 0x7f) as u32) << (shift & 31);
        if b < 0x80 {
            return v;
        }
        shift += 7;
    }
    v
}

// ---- making a segment ----

/// One term's occurrences while a segment is made: per document, per field, its positions.
#[derive(Default)]
struct Occ {
    /// (document, field, position), in that order.
    at: Vec<(u32, u8, u32)>,
}

struct Made<'a> {
    ids: Vec<&'a [u8]>,
    fields: Vec<(&'a [u8], u64)>,
    lengths: Vec<u16>,
    terms: BTreeMap<Vec<u8>, Occ>,
}

/// Writes a segment from its parts. `post` writes each term's record; terms are in order.
fn write_segment(
    ids: &[&[u8]],
    fields: &[(&[u8], u64)],
    lengths: &[u16],
    terms: &mut dyn Iterator<Item = (Vec<u8>, Vec<u8>)>,
) -> Vec<u8> {
    let n = ids.len();
    let f = fields.len();
    let mut o = vec![0u8; HEAD];
    o[0..4].copy_from_slice(MAGIC);
    o[4..8].copy_from_slice(&(n as u32).to_le_bytes());
    o[12..16].copy_from_slice(&(f as u32).to_le_bytes());
    let set = |o: &mut Vec<u8>, slot: usize| {
        let at = o.len() as u32;
        o[16 + slot * 4..20 + slot * 4].copy_from_slice(&at.to_le_bytes());
    };
    set(&mut o, 0);
    let mut off = 0u32;
    for id in ids {
        o.extend_from_slice(&off.to_le_bytes());
        off += id.len() as u32;
    }
    o.extend_from_slice(&off.to_le_bytes());
    set(&mut o, 1);
    for id in ids {
        o.extend_from_slice(id);
    }
    set(&mut o, 2);
    for l in lengths {
        o.extend_from_slice(&l.to_le_bytes());
    }
    set(&mut o, 3);
    let mut sorted: Vec<u32> = (0..n as u32).collect();
    sorted.sort_by(|a, b| ids[*a as usize].cmp(ids[*b as usize]).then(a.cmp(b)));
    for d in sorted {
        o.extend_from_slice(&d.to_le_bytes());
    }
    let terms: Vec<(Vec<u8>, Vec<u8>)> = terms.collect();
    o[8..12].copy_from_slice(&(terms.len() as u32).to_le_bytes());
    set(&mut o, 4);
    let mut off = 0u32;
    for (t, _) in &terms {
        o.extend_from_slice(&off.to_le_bytes());
        off += t.len() as u32;
    }
    o.extend_from_slice(&off.to_le_bytes());
    set(&mut o, 5);
    for (t, _) in &terms {
        o.extend_from_slice(t);
    }
    set(&mut o, 6);
    let table = o.len();
    o.resize(table + terms.len() * 4, 0);
    for (i, (_, record)) in terms.iter().enumerate() {
        let at = o.len() as u32;
        o[table + i * 4..table + i * 4 + 4].copy_from_slice(&at.to_le_bytes());
        o.extend_from_slice(record);
    }
    set(&mut o, 7);
    for (name, total) in fields {
        o.push(name.len() as u8);
        o.extend_from_slice(name);
        o.extend_from_slice(&total.to_le_bytes());
    }
    o
}

/// A term's record from its occurrences, in order of document, field, position.
fn record(at: &[(u32, u8, u32)]) -> Vec<u8> {
    let mut docs = Vec::new();
    let mut pos = Vec::new();
    let mut df = 0u32;
    let mut i = 0;
    let mut prev = 0u32;
    while i < at.len() {
        let d = at[i].0;
        let mut j = i;
        while j < at.len() && at[j].0 == d {
            j += 1;
        }
        df += 1;
        put_var(&mut docs, d - prev);
        prev = d;
        let mut mask = 0u8;
        for k in i..j {
            mask |= 1 << at[k].1;
        }
        // Its fields and counts: one field, counted 1 to 15 times, is one byte (the field
        // above the count); else 0x80 and the fields below it (fields 0 to 6), or 0xff and
        // a byte of fields (any); then the count in each.
        let one = mask.count_ones() == 1;
        if one && j - i <= 15 && at[i].1 < 7 {
            docs.push((at[i].1 << 4) | (j - i) as u8);
        } else {
            if mask & 0x80 == 0 && mask != 0x7f {
                docs.push(0x80 | mask);
            } else {
                docs.push(0xff);
                docs.push(mask);
            }
        }
        let mut k = i;
        while k < j {
            let f = at[k].1;
            let mut m = k;
            let mut last = 0u32;
            while m < j && at[m].1 == f {
                put_var(&mut pos, at[m].2 - last);
                last = at[m].2;
                m += 1;
            }
            if !(one && j - i <= 15 && at[i].1 < 7) {
                put_var(&mut docs, (m - k) as u32);
            }
            k = m;
        }
        i = j;
    }
    let mut o = Vec::with_capacity(docs.len() + pos.len() + 10);
    put_var(&mut o, df);
    put_var(&mut o, docs.len() as u32);
    o.extend_from_slice(&docs);
    o.extend_from_slice(&pos);
    o
}

/// Documents in: fields F (u32), each name (u32 length, bytes); documents N
/// (u32), each its id (u32 length, bytes) and F texts (u32 length, bytes).
/// A segment out.
fn build(data: &[u8]) -> Option<Vec<u8>> {
    fn take<'a>(data: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
        let l = u32_at(data, *at)? as usize;
        let s = data.get(*at + 4..*at + 4 + l)?;
        *at += 4 + l;
        Some(s)
    }
    let mut at = 0;
    let f = u32_at(data, at)? as usize;
    at += 4;
    if f > MOST_FIELDS {
        return None;
    }
    let mut m = Made { ids: Vec::new(), fields: Vec::new(), lengths: Vec::new(), terms: BTreeMap::new() };
    for _ in 0..f {
        let name = take(data, &mut at)?;
        m.fields.push((&name[..name.len().min(255)], 0));
    }
    let n = u32_at(data, at)? as usize;
    at += 4;
    let mut key: Vec<u8> = Vec::new();
    for d in 0..n {
        m.ids.push(take(data, &mut at)?);
        for fi in 0..f {
            let text = core::str::from_utf8(take(data, &mut at)?).ok()?;
            let mut len = 0u32;
            words(text, |w, _, p, _, _| {
                len = p + 1;
                key.clear();
                key.extend_from_slice(w.as_bytes());
                let occ = match m.terms.get_mut(&key) {
                    Some(o) => o,
                    None => m.terms.entry(key.clone()).or_default(),
                };
                occ.at.push((d as u32, fi as u8, p));
            });
            let len = len.min(65535) as u16;
            m.lengths.push(len);
            m.fields[fi].1 += len as u64;
        }
    }
    let terms = core::mem::take(&mut m.terms);
    Some(write_segment(
        &m.ids,
        &m.fields,
        &m.lengths,
        &mut terms.into_iter().map(|(t, occ)| {
            let r = record(&occ.at);
            (t, r)
        }),
    ))
}

// ---- reading a segment ----

#[derive(Clone, Copy)]
struct Seg<'a> {
    d: &'a [u8],
    n: usize,
    t: usize,
    f: usize,
    ids: usize,
    id_text: usize,
    lengths: usize,
    sorted: usize,
    dir: usize,
    term_text: usize,
    post: usize,
}

impl<'a> Seg<'a> {
    fn read(d: &'a [u8]) -> Option<Seg<'a>> {
        if d.get(0..4)? != MAGIC {
            return None;
        }
        let o = |i: usize| u32_at(d, 16 + i * 4).map(|v| v as usize);
        let s = Seg {
            d,
            n: u32_at(d, 4)? as usize,
            t: u32_at(d, 8)? as usize,
            f: u32_at(d, 12)? as usize,
            ids: o(0)?,
            id_text: o(1)?,
            lengths: o(2)?,
            sorted: o(3)?,
            dir: o(4)?,
            term_text: o(5)?,
            post: o(6)?,
        };
        // (What is read later is read with care; this is what a broken one is told by.)
        let ok = s.f <= MOST_FIELDS
            && s.ids + (s.n + 1) * 4 <= d.len()
            && s.lengths + s.n * s.f * 2 <= d.len()
            && s.sorted + s.n * 4 <= d.len()
            && s.dir + (s.t + 1) * 4 <= d.len()
            && s.post + s.t * 4 <= d.len()
            && o(7)? <= d.len();
        // (The fields' table, last, ends where the segment does.)
        let mut at = o(7)?;
        for _ in 0..s.f {
            at += 9 + *d.get(at)? as usize;
        }
        let ok = ok && at == d.len() && s.id_text <= s.lengths && s.term_text <= s.post;
        if ok {
            Some(s)
        } else {
            None
        }
    }
    fn fields(&self) -> Vec<(&'a [u8], u64)> {
        let mut at = u32_at(self.d, 16 + 7 * 4).unwrap_or(0) as usize;
        let mut out = Vec::new();
        for _ in 0..self.f {
            let Some(&l) = self.d.get(at) else { break };
            let name = self.d.get(at + 1..at + 1 + l as usize).unwrap_or(&[]);
            let total = self
                .d
                .get(at + 1 + l as usize..at + 9 + l as usize)
                .and_then(|b| b.try_into().ok())
                .map(u64::from_le_bytes)
                .unwrap_or(0);
            out.push((name, total));
            at += 9 + l as usize;
        }
        out
    }
    fn id(&self, doc: usize) -> &'a [u8] {
        let a = u32_at(self.d, self.ids + doc * 4).unwrap_or(0) as usize;
        let b = u32_at(self.d, self.ids + doc * 4 + 4).unwrap_or(0) as usize;
        self.d.get(self.id_text + a..self.id_text + b).unwrap_or(&[])
    }
    #[inline(always)]
    fn length(&self, doc: usize, field: usize) -> u32 {
        u16_at(self.d, self.lengths + (doc * self.f + field) * 2).unwrap_or(0) as u32
    }
    fn term(&self, i: usize) -> &'a [u8] {
        let a = u32_at(self.d, self.dir + i * 4).unwrap_or(0) as usize;
        let b = u32_at(self.d, self.dir + i * 4 + 4).unwrap_or(0) as usize;
        self.d.get(self.term_text + a..self.term_text + b).unwrap_or(&[])
    }
    /// The first term that is not before `t`.
    fn seek(&self, t: &[u8]) -> usize {
        let (mut lo, mut hi) = (0usize, self.t);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.term(mid) < t {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
    fn find(&self, t: &[u8]) -> Option<usize> {
        let i = self.seek(t);
        if i < self.t && self.term(i) == t {
            Some(i)
        } else {
            None
        }
    }
    /// The terms that start with `p`: a range of them.
    fn starting(&self, p: &[u8]) -> (usize, usize) {
        let a = self.seek(p);
        let mut b = a;
        while b < self.t && self.term(b).starts_with(p) {
            b += 1;
        }
        (a, b)
    }
    fn cursor(&self, term: usize) -> Cursor<'a> {
        let mut at = u32_at(self.d, self.post + term * 4).unwrap_or(u32::MAX) as usize;
        let df = var(self.d, &mut at);
        let len = var(self.d, &mut at) as usize;
        Cursor {
            d: self.d,
            at,
            end: at + len,
            pos: at + len,
            left: df,
            doc: 0,
            started: false,
            mask: 0,
            tf: [0; MOST_FIELDS],
            positions_read: true,
            done: false,
            f: self.f.min(MOST_FIELDS),
        }
    }
    /// Whether a document with this id is in the segment.
    fn has(&self, id: &[u8]) -> bool {
        let (mut lo, mut hi) = (0usize, self.n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let d = u32_at(self.d, self.sorted + mid * 4).unwrap_or(0) as usize;
            match self.id(d).cmp(id) {
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
                core::cmp::Ordering::Equal => return true,
            }
        }
        false
    }
}

/// Walks one term's documents in order; their positions on asking.
struct Cursor<'a> {
    d: &'a [u8],
    at: usize,
    end: usize,
    pos: usize,
    left: u32,
    doc: u32,
    started: bool,
    mask: u8,
    tf: [u32; MOST_FIELDS],
    positions_read: bool,
    done: bool,
    /// How many fields the segment has.
    f: usize,
}

impl<'a> Cursor<'a> {
    /// The next document, or false when there are no more.
    #[inline(always)]
    fn next(&mut self) -> bool {
        if !self.positions_read {
            self.skip_positions();
        }
        if self.left == 0 || self.at >= self.end {
            self.left = 0;
            self.done = true;
            return false;
        }
        self.left -= 1;
        let delta = var(self.d, &mut self.at);
        self.doc = if self.started { self.doc + delta } else { delta };
        self.started = true;
        let b = *self.d.get(self.at).unwrap_or(&0);
        self.at += 1;
        for i in 0..self.f {
            self.tf[i] = 0;
        }
        if b < 0x80 {
            let f = (b >> 4) as usize;
            self.mask = 1 << f;
            self.tf[f & 7] = (b & 15) as u32;
        } else {
            self.mask = if b == 0xff {
                self.at += 1;
                *self.d.get(self.at - 1).unwrap_or(&0)
            } else {
                b & 0x7f
            };
            let mut m = self.mask;
            let mut i = 0;
            while m != 0 {
                if m & 1 != 0 {
                    self.tf[i] = var(self.d, &mut self.at);
                }
                m >>= 1;
                i += 1;
            }
        }
        self.positions_read = false;
        true
    }
    /// Moves to the first document at or after `doc`, or says there is none.
    fn to(&mut self, doc: u32) -> bool {
        if self.done {
            return false;
        }
        if self.started && self.doc >= doc {
            return true;
        }
        while self.next() {
            if self.doc >= doc {
                return true;
            }
        }
        false
    }
    fn skip_positions(&mut self) {
        let mut count: u32 = self.tf.iter().sum();
        while count > 0 {
            while *self.d.get(self.pos).unwrap_or(&0) >= 0x80 {
                self.pos += 1;
            }
            self.pos += 1;
            count -= 1;
        }
        self.positions_read = true;
    }
    /// This document's positions in each of its fields: `out[field]`.
    fn positions(&mut self, out: &mut [Vec<u32>; MOST_FIELDS]) {
        for v in out.iter_mut() {
            v.clear();
        }
        if self.positions_read {
            return;
        }
        for f in 0..MOST_FIELDS {
            let mut p = 0u32;
            for _ in 0..self.tf[f] {
                p += var(self.d, &mut self.pos);
                out[f].push(p);
            }
        }
        self.positions_read = true;
    }
}

// ---- a query ----

#[derive(Clone, PartialEq)]
enum What {
    Word(Vec<u8>),
    Prefix(Vec<u8>),
    /// Its words with their places in the query: (word, place).
    Phrase(Vec<(Vec<u8>, u32)>),
}

#[derive(Clone, PartialEq)]
struct Clause {
    what: What,
    /// In this field only.
    field: Option<Vec<u8>>,
}

/// A query's clauses. `fields` are the names a `name:` may say; `prefix`:
/// the last word is a prefix (searching as you type).
fn parse(q: &str, fields: &[Vec<u8>], prefix: bool) -> Vec<Clause> {
    let mut out: Vec<Clause> = Vec::new();
    // Pieces: (text, quoted, field), cut at spaces outside quotes.
    let mut pieces: Vec<(String, bool, Option<Vec<u8>>, bool)> = Vec::new();
    let chars: Vec<char> = q.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        // `name:` before a word or a quote, where `name` is a field's.
        let mut field = None;
        let mut j = i;
        while j < chars.len() && chars[j].is_alphanumeric() {
            j += 1;
        }
        if j > i && j + 1 < chars.len() && chars[j] == ':' && !chars[j + 1].is_whitespace() {
            let name: String = chars[i..j].iter().collect();
            if let Some(f) = fields.iter().find(|f| f.eq_ignore_ascii_case(name.as_bytes())) {
                field = Some(f.clone());
                i = j + 1;
            }
        }
        if chars[i] == '"' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '"' {
                j += 1;
            }
            pieces.push((chars[i + 1..j].iter().collect(), true, field, false));
            i = j + 1;
        } else {
            let mut j = i;
            while j < chars.len() && !chars[j].is_whitespace() && chars[j] != '"' {
                j += 1;
            }
            let mut text: String = chars[i..j].iter().collect();
            let star = text.ends_with('*');
            if star {
                text.pop();
            }
            pieces.push((text, false, field, star));
            i = j;
        }
    }
    let last = pieces.len().wrapping_sub(1);
    for (k, (text, quoted, field, star)) in pieces.into_iter().enumerate() {
        let mut ws: Vec<(Vec<u8>, Kind, u32)> = Vec::new();
        words(&text, |w, kind, p, _, _| {
            if kind != Kind::Last {
                ws.push((w.as_bytes().to_vec(), kind, p));
            }
        });
        let open = star || (prefix && k == last && !quoted);
        let what = match ws.len() {
            0 => continue,
            1 if ws[0].1 == Kind::Lone || open => What::Prefix(ws.remove(0).0),
            1 => What::Word(ws.remove(0).0),
            _ => What::Phrase(ws.into_iter().map(|(w, _, p)| (w, p)).collect()),
        };
        let c = Clause { what, field };
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// The options of a find, read from what the page sent.
struct Options {
    limit: usize,
    prefix: bool,
    all: bool,
    /// (field name, weight)
    weights: Vec<(Vec<u8>, f64)>,
}

fn options(d: &[u8]) -> Option<Options> {
    let limit = u32_at(d, 0)? as usize;
    let prefix = *d.get(4)? != 0;
    let all = *d.get(5)? != 0;
    let nw = *d.get(6)? as usize;
    let mut at = 7;
    let mut weights = Vec::new();
    for _ in 0..nw {
        let l = *d.get(at)? as usize;
        let name = d.get(at + 1..at + 1 + l)?.to_vec();
        let w = f64::from_le_bytes(d.get(at + 1 + l..at + 9 + l)?.try_into().ok()?);
        weights.push((name, w));
        at += 9 + l;
    }
    Some(Options { limit, prefix, all, weights })
}

/// The segments of a set: `table` holds (where, length) of each, in memory.
unsafe fn segments<'a>(table: *const u32, n: usize) -> Option<Vec<Seg<'a>>> {
    let t = core::slice::from_raw_parts(table, n * 2);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        out.push(Seg::read(core::slice::from_raw_parts(t[i * 2] as usize as *const u8, t[i * 2 + 1] as usize))?);
    }
    Some(out)
}

/// The removed ids: count (u32), then each (u32 length, bytes). Sorted here.
fn removed_ids(d: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let Some(n) = u32_at(d, 0) else { return out };
    let mut at = 4;
    for _ in 0..n {
        let Some(l) = u32_at(d, at) else { break };
        let Some(id) = d.get(at + 4..at + 4 + l as usize) else {
            break;
        };
        out.push(id);
        at += 4 + l as usize;
    }
    out.sort_unstable();
    out
}

/// The fields of all the segments, by name, in the order first seen; and for
/// each segment, where each of its fields is in that list.
fn field_union<'a>(segs: &[Seg<'a>]) -> (Vec<(Vec<u8>, u64)>, Vec<Vec<usize>>) {
    let mut names: Vec<(Vec<u8>, u64)> = Vec::new();
    let mut maps = Vec::new();
    for s in segs {
        let mut map = Vec::new();
        for (name, total) in s.fields() {
            let i = match names.iter().position(|n| n.0.as_slice() == name) {
                Some(i) => i,
                None => {
                    names.push((name.to_vec(), 0));
                    names.len() - 1
                }
            };
            names[i].1 += total;
            map.push(i);
        }
        maps.push(map);
    }
    (names, maps)
}

/// Whether a document is gone: its id removed, or in a later segment too.
fn gone(segs: &[Seg], si: usize, doc: usize, removed: &[&[u8]]) -> bool {
    let id = segs[si].id(doc);
    removed.binary_search(&id).is_ok() || segs[si + 1..].iter().any(|s| s.has(id))
}

/// The documents of one segment that a clause finds, each with how many
/// times in each field (a phrase: how many times it is there whole).
/// `each(doc, tf per field)`.
fn matches(
    s: &Seg,
    c: &Clause,
    fmap: &[usize],
    names: &[(Vec<u8>, u64)],
    scratch: &mut Vec<u32>,
    mut each: impl FnMut(u32, &[u32; MOST_FIELDS]),
) {
    // Which of the segment's fields count.
    let mut keep = [true; MOST_FIELDS];
    if let Some(f) = &c.field {
        for (i, g) in fmap.iter().enumerate() {
            keep[i] = names[*g].0 == *f;
        }
    }
    let mut tf = [0u32; MOST_FIELDS];
    match &c.what {
        What::Word(w) => {
            let Some(t) = s.find(w) else { return };
            let mut cur = s.cursor(t);
            while cur.next() {
                let mut any = false;
                for i in 0..s.f {
                    tf[i] = if keep[i] { cur.tf[i] } else { 0 };
                    any |= tf[i] > 0;
                }
                cur.positions_read = true;
                if any {
                    each(cur.doc, &tf);
                }
            }
        }
        What::Prefix(p) => {
            let (a, b) = s.starting(p);
            if a == b {
                return;
            }
            if b - a == 1 {
                let mut cur = s.cursor(a);
                while cur.next() {
                    let mut any = false;
                    for i in 0..s.f {
                        tf[i] = if keep[i] { cur.tf[i] } else { 0 };
                        any |= tf[i] > 0;
                    }
                    cur.positions_read = true;
                    if any {
                        each(cur.doc, &tf);
                    }
                }
                return;
            }
            // Several terms: their counts added, document by document.
            scratch.clear();
            scratch.resize(s.n * s.f, 0);
            let mut seen: Vec<u32> = Vec::new();
            for t in a..b {
                let mut cur = s.cursor(t);
                while cur.next() {
                    cur.positions_read = true;
                    let base = cur.doc as usize * s.f;
                    let mut fresh = true;
                    for i in 0..s.f {
                        if scratch.get(base + i).copied().unwrap_or(0) != 0 {
                            fresh = false;
                        }
                    }
                    let mut any = false;
                    for i in 0..s.f {
                        if keep[i] && cur.tf[i] > 0 {
                            if let Some(x) = scratch.get_mut(base + i) {
                                *x += cur.tf[i];
                                any = true;
                            }
                        }
                    }
                    if fresh && any {
                        seen.push(cur.doc);
                    }
                }
            }
            seen.sort_unstable();
            for d in seen {
                let base = d as usize * s.f;
                for i in 0..s.f {
                    tf[i] = scratch[base + i];
                }
                each(d, &tf);
            }
        }
        What::Phrase(ws) => {
            let mut curs = Vec::with_capacity(ws.len());
            for (w, _) in ws {
                let Some(t) = s.find(w) else { return };
                curs.push(s.cursor(t));
            }
            // The rarest first would be quicker; in order is simpler, and a phrase is short.
            let mut lists: Vec<[Vec<u32>; MOST_FIELDS]> = (0..ws.len()).map(|_| Default::default()).collect();
            let mut doc = 0u32;
            'docs: loop {
                // All the cursors on one document.
                let mut k = 0;
                while k < curs.len() {
                    if !curs[k].to(doc) {
                        break 'docs;
                    }
                    if curs[k].doc > doc {
                        doc = curs[k].doc;
                        k = 0;
                        continue;
                    }
                    k += 1;
                }
                // Fields that hold every word.
                let mut any = false;
                for i in 0..s.f {
                    tf[i] = 0;
                }
                let both = curs.iter().fold(0xffu8, |m, c| m & c.mask);
                if both != 0 {
                    for (k, c) in curs.iter_mut().enumerate() {
                        c.positions(&mut lists[k]);
                    }
                    for i in 0..s.f {
                        if both & (1 << i) == 0 || !keep[i] {
                            continue;
                        }
                        let base = ws[0].1;
                        let mut count = 0;
                        for &p in &lists[0][i] {
                            if ws.iter().enumerate().skip(1).all(|(k, (_, q))| {
                                let want = p as i64 + (*q as i64 - base as i64);
                                want >= 0 && lists[k][i].binary_search(&(want as u32)).is_ok()
                            }) {
                                count += 1;
                            }
                        }
                        tf[i] = count;
                        any |= count > 0;
                    }
                }
                if any {
                    each(doc, &tf);
                }
                doc += 1;
            }
        }
    }
}

/// Where a clause is found in one document: positions in each field (a
/// phrase: of each of its words, where it is whole).
fn where_in(
    s: &Seg,
    c: &Clause,
    doc: u32,
    fmap: &[usize],
    names: &[(Vec<u8>, u64)],
    out: &mut [Vec<u32>; MOST_FIELDS],
) {
    let mut keep = [true; MOST_FIELDS];
    if let Some(f) = &c.field {
        for (i, g) in fmap.iter().enumerate() {
            keep[i] = names[*g].0 == *f;
        }
    }
    let mut lists: [Vec<u32>; MOST_FIELDS] = Default::default();
    let add = |lists: &[Vec<u32>; MOST_FIELDS], out: &mut [Vec<u32>; MOST_FIELDS]| {
        for i in 0..s.f {
            if keep[i] {
                out[i].extend_from_slice(&lists[i]);
            }
        }
    };
    match &c.what {
        What::Word(w) => {
            if let Some(t) = s.find(w) {
                let mut cur = s.cursor(t);
                if cur.to(doc) && cur.doc == doc {
                    cur.positions(&mut lists);
                    add(&lists, out);
                }
            }
        }
        What::Prefix(p) => {
            let (a, b) = s.starting(p);
            for t in a..b {
                let mut cur = s.cursor(t);
                if cur.to(doc) && cur.doc == doc {
                    cur.positions(&mut lists);
                    add(&lists, out);
                }
            }
        }
        What::Phrase(ws) => {
            let mut each: Vec<[Vec<u32>; MOST_FIELDS]> = Vec::new();
            for (w, _) in ws {
                let Some(t) = s.find(w) else { return };
                let mut cur = s.cursor(t);
                if !(cur.to(doc) && cur.doc == doc) {
                    return;
                }
                let mut l: [Vec<u32>; MOST_FIELDS] = Default::default();
                cur.positions(&mut l);
                each.push(l);
            }
            let base = ws[0].1;
            for i in 0..s.f {
                if !keep[i] {
                    continue;
                }
                for &p in &each[0][i] {
                    let whole = ws.iter().enumerate().skip(1).all(|(k, (_, q))| {
                        let want = p as i64 + (*q as i64 - base as i64);
                        want >= 0 && each[k][i].binary_search(&(want as u32)).is_ok()
                    });
                    if whole {
                        for (_, q) in ws {
                            out[i].push((p as i64 + (*q as i64 - base as i64)) as u32);
                        }
                    }
                }
            }
        }
    }
}

/// The best `limit` documents of a set for a query. Out: count (u32), then
/// each: score (f64), id (u16 length, bytes), fields matched (u8), each: name
/// (u8 length, bytes), positions (u32 count, u32 each).
fn find(segs: &[Seg], removed: &[&[u8]], query: &str, o: &Options) -> Vec<u8> {
    let (names, maps) = field_union(segs);
    let name_list: Vec<Vec<u8>> = names.iter().map(|n| n.0.clone()).collect();
    let clauses = parse(query, &name_list, o.prefix);
    let total_n: usize = segs.iter().map(|s| s.n).sum();
    let mut base = Vec::with_capacity(segs.len());
    let mut b = 0usize;
    for s in segs {
        base.push(b);
        b += s.n;
    }
    // Each field's average length and weight, by its place in `names`.
    let avg: Vec<f64> = names.iter().map(|n| if total_n == 0 { 0.0 } else { n.1 as f64 / total_n as f64 }).collect();
    let weight: Vec<f64> = names.iter().map(|n| o.weights.iter().find(|w| w.0 == n.0).map_or(1.0, |w| w.1)).collect();
    let mut score: Vec<f64> = vec![0.0; total_n];
    let mut hits: Vec<u8> = if o.all { vec![0; total_n] } else { Vec::new() };
    let mut scratch: Vec<u32> = Vec::new();
    let mut found: Vec<(u32, f64)> = Vec::new();
    for c in &clauses {
        found.clear();
        // A word in any field: how many documents hold it is in each segment's record, and
        // its score is added as it is read. Else the documents are found first, and counted.
        let direct = match (&c.what, &c.field) {
            (What::Word(w), None) => {
                Some(segs.iter().map(|s| s.find(w).map_or(0, |t| s.cursor(t).left as usize)).sum::<usize>())
            }
            _ => None,
        };
        let idf_of = |df: usize| ln(1.0 + (total_n as f64 - df as f64 + 0.5) / (df as f64 + 0.5));
        let direct_idf = direct.map_or(0.0, idf_of);
        let mut df = 0usize;
        for (si, s) in segs.iter().enumerate() {
            let fmap = &maps[si];
            let base = base[si];
            // Per field of the segment: weight, and b / its average length.
            let mut w = [0.0f64; MOST_FIELDS];
            let mut bl = [0.0f64; MOST_FIELDS];
            for i in 0..s.f.min(MOST_FIELDS) {
                let g = fmap[i];
                w[i] = weight[g];
                bl[i] = if avg[g] > 0.0 { B / avg[g] } else { 0.0 };
            }
            let nf = s.f.min(MOST_FIELDS);
            let score = &mut score;
            let hits = &mut hits;
            let found = &mut found;
            matches(s, c, fmap, &names, &mut scratch, |doc, tf| {
                let mut t = 0.0;
                for i in 0..nf {
                    if tf[i] == 0 {
                        continue;
                    }
                    let norm = if bl[i] > 0.0 { 1.0 - B + bl[i] * s.length(doc as usize, i) as f64 } else { 1.0 };
                    t += w[i] * tf[i] as f64 / norm;
                }
                let g = t * (K1 + 1.0) / (t + K1);
                let d = base + doc as usize;
                if direct.is_some() {
                    if let Some(x) = score.get_mut(d) {
                        *x += direct_idf * g;
                    }
                    if let Some(h) = hits.get_mut(d) {
                        *h = h.saturating_add(1);
                    }
                } else {
                    df += 1;
                    found.push((d as u32, g));
                }
            });
        }
        if direct.is_some() {
            continue;
        }
        let idf = idf_of(df);
        for &(d, g) in &found {
            if let Some(x) = score.get_mut(d as usize) {
                *x += idf * g;
            }
            if let Some(h) = hits.get_mut(d as usize) {
                *h = h.saturating_add(1);
            }
        }
    }
    // The best, better first; of two as good, the one indexed first.
    let need = clauses.len().min(255) as u8;
    let mut best: Vec<(f64, u32)> = Vec::new();
    let seg_of = |d: usize| -> usize {
        match base.binary_search(&d) {
            Ok(mut i) => {
                // (A segment with no documents starts where the next does.)
                while i + 1 < base.len() && base[i + 1] == d {
                    i += 1;
                }
                i
            }
            Err(i) => i - 1,
        }
    };
    // The best by score alone, then each of them asked whether it is gone (removed, or in a later
    // segment again): those that are, are set aside and the best chosen again without them.
    let mut dead: Vec<u32> = Vec::new();
    while o.limit > 0 {
        best.clear();
        for (d, &s) in score.iter().enumerate() {
            if s <= 0.0 || (o.all && hits[d] < need) {
                continue;
            }
            if best.len() == o.limit && s <= best[best.len() - 1].0 {
                continue;
            }
            if !dead.is_empty() && dead.binary_search(&(d as u32)).is_ok() {
                continue;
            }
            // Its place: after every one as good or better.
            let at = best.partition_point(|b| b.0 >= s);
            best.insert(at, (s, d as u32));
            if best.len() > o.limit {
                best.pop();
            }
        }
        let before = dead.len();
        for &(_, d) in &best {
            let si = seg_of(d as usize);
            if gone(segs, si, d as usize - base[si], removed) {
                dead.push(d);
            }
        }
        if dead.len() == before {
            break;
        }
        dead.sort_unstable();
    }
    let mut out = Vec::new();
    out.extend_from_slice(&(best.len() as u32).to_le_bytes());
    let mut lists: [Vec<u32>; MOST_FIELDS] = Default::default();
    for (s, d) in best {
        let si = seg_of(d as usize);
        let seg = &segs[si];
        let doc = d - base[si] as u32;
        let id = seg.id(doc as usize);
        out.extend_from_slice(&s.to_le_bytes());
        out.extend_from_slice(&(id.len() as u16).to_le_bytes());
        out.extend_from_slice(id);
        for l in lists.iter_mut() {
            l.clear();
        }
        for c in &clauses {
            where_in(seg, c, doc, &maps[si], &names, &mut lists);
        }
        let had = lists.iter().take(seg.f).filter(|l| !l.is_empty()).count();
        out.push(had as u8);
        for i in 0..seg.f {
            let l = &mut lists[i];
            if l.is_empty() {
                continue;
            }
            l.sort_unstable();
            l.dedup();
            let name = &names[maps[si][i]].0;
            out.push(name.len() as u8);
            out.extend_from_slice(name);
            out.extend_from_slice(&(l.len() as u32).to_le_bytes());
            for p in l.iter() {
                out.extend_from_slice(&p.to_le_bytes());
            }
        }
    }
    out
}

/// Segments joined into one, less the removed documents and those a later
/// segment has again. Documents keep their order: the first segment's first.
fn merge(segs: &[Seg], removed: &[&[u8]]) -> Option<Vec<u8>> {
    let (names, maps) = field_union(segs);
    if names.len() > MOST_FIELDS {
        return None;
    }
    let f = names.len();
    // Each document's new number (or none), segment by segment.
    let mut renum: Vec<Vec<u32>> = Vec::new();
    let mut ids: Vec<&[u8]> = Vec::new();
    let mut lengths: Vec<u16> = Vec::new();
    let mut totals = vec![0u64; f];
    for (si, s) in segs.iter().enumerate() {
        let mut r = vec![u32::MAX; s.n];
        for d in 0..s.n {
            if gone(segs, si, d, removed) {
                continue;
            }
            r[d] = ids.len() as u32;
            ids.push(s.id(d));
            let mut ls = [0u16; MOST_FIELDS];
            for i in 0..s.f {
                ls[maps[si][i]] = s.length(d, i) as u16;
            }
            for g in 0..f {
                lengths.push(ls[g]);
                totals[g] += ls[g] as u64;
            }
        }
        renum.push(r);
    }
    // Each segment's fields in the new order: (new place, its own).
    let orders: Vec<Vec<(usize, usize)>> = segs
        .iter()
        .enumerate()
        .map(|(si, s)| {
            let mut o: Vec<(usize, usize)> = (0..s.f).map(|i| (maps[si][i], i)).collect();
            o.sort_unstable();
            o
        })
        .collect();
    // The terms of all, in order: each segment's next term, the least taken.
    let mut next: Vec<usize> = vec![0; segs.len()];
    let mut records: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut at: Vec<(u32, u8, u32)> = Vec::new();
    let mut lists: [Vec<u32>; MOST_FIELDS] = Default::default();
    loop {
        let mut least: Option<&[u8]> = None;
        for (si, s) in segs.iter().enumerate() {
            if next[si] < s.t {
                let t = s.term(next[si]);
                if least.map_or(true, |l| t < l) {
                    least = Some(t);
                }
            }
        }
        let Some(term) = least else { break };
        let term = term.to_vec();
        at.clear();
        for (si, s) in segs.iter().enumerate() {
            if next[si] < s.t && s.term(next[si]) == term.as_slice() {
                let mut cur = s.cursor(next[si]);
                while cur.next() {
                    let nd = renum[si].get(cur.doc as usize).copied().unwrap_or(u32::MAX);
                    if nd == u32::MAX {
                        continue;
                    }
                    cur.positions(&mut lists);
                    for &(g, i) in &orders[si] {
                        for &p in &lists[i] {
                            at.push((nd, g as u8, p));
                        }
                    }
                }
                next[si] += 1;
            }
        }
        if !at.is_empty() {
            records.push((term, record(&at)));
        }
    }
    let fields: Vec<(&[u8], u64)> = names.iter().zip(&totals).map(|(n, t)| (n.0.as_slice(), *t)).collect();
    Some(write_segment(&ids, &fields, &lengths, &mut records.into_iter()))
}

/// Where a query's words are in a text: (from, to) in UTF-16 units, in
/// order, those that overlap joined. `field`: the text is of that field (a
/// `field:` clause of another finds nothing in it); empty for none.
fn marks(text: &str, query: &str, field: &[u8], prefix: bool) -> Vec<u8> {
    let fields: Vec<Vec<u8>> = if field.is_empty() { Vec::new() } else { vec![field.to_vec()] };
    let clauses = parse(query, &fields, prefix);
    let mut toks: Vec<(String, Kind, u32, u32, u32)> = Vec::new();
    words(text, |w, k, p, a, b| toks.push((String::from(w), k, p, a, b)));
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for c in &clauses {
        if let Some(f) = &c.field {
            if f.as_slice() != field {
                continue;
            }
        }
        match &c.what {
            What::Word(w) => {
                for t in &toks {
                    if t.0.as_bytes() == w.as_slice() {
                        spans.push((t.3, t.4));
                    }
                }
            }
            What::Prefix(p) => {
                for t in &toks {
                    if t.0.as_bytes().starts_with(p) {
                        spans.push((t.3, t.4));
                    }
                }
            }
            What::Phrase(ws) => {
                let base = ws[0].1;
                for (i, t) in toks.iter().enumerate() {
                    if t.0.as_bytes() != ws[0].0.as_slice() {
                        continue;
                    }
                    let mut got = vec![(t.3, t.4)];
                    let whole = ws.iter().skip(1).all(|(w, q)| {
                        let want = t.2 + (q - base);
                        toks[i..].iter().find(|x| x.2 == want).is_some_and(|x| {
                            got.push((x.3, x.4));
                            x.0.as_bytes() == w.as_slice()
                        })
                    });
                    if whole {
                        spans.extend(got);
                    }
                }
            }
        }
    }
    spans.sort_unstable();
    let mut joined: Vec<(u32, u32)> = Vec::new();
    for (a, b) in spans {
        match joined.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => joined.push((a, b)),
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(&(joined.len() as u32).to_le_bytes());
    for (a, b) in joined {
        out.extend_from_slice(&a.to_le_bytes());
        out.extend_from_slice(&b.to_le_bytes());
    }
    out
}

// ---- the calls ----

/// Makes a segment from documents. 0, 1 when the documents cannot be read.
#[no_mangle]
pub unsafe extern "C" fn index(ptr: *const u8, len: usize) -> u32 {
    match build(core::slice::from_raw_parts(ptr, len)) {
        Some(v) => {
            give(v);
            0
        }
        None => 1,
    }
}

/// Whether bytes are a segment: 0, or 2.
#[no_mangle]
pub unsafe extern "C" fn check(ptr: *const u8, len: usize) -> u32 {
    let d = core::slice::from_raw_parts(ptr, len);
    match Seg::read(d) {
        Some(_) => 0,
        None => 2,
    }
}

/// How many documents a segment holds.
#[no_mangle]
pub unsafe extern "C" fn count(ptr: *const u8, len: usize) -> u32 {
    Seg::read(core::slice::from_raw_parts(ptr, len)).map_or(0, |s| s.n as u32)
}

/// Runs a query over a set of segments. 0, 2 when one is not a segment, 3 when the options are broken.
#[no_mangle]
pub unsafe extern "C" fn query(
    table: *const u32,
    n: usize,
    rm: *const u8,
    rm_len: usize,
    q: *const u8,
    q_len: usize,
    opts: *const u8,
    opts_len: usize,
) -> u32 {
    let Some(segs) = segments(table, n) else { return 2 };
    let text = core::str::from_utf8(core::slice::from_raw_parts(q, q_len)).unwrap_or("");
    let Some(o) = options(core::slice::from_raw_parts(opts, opts_len)) else {
        return 3;
    };
    let removed = removed_ids(core::slice::from_raw_parts(rm, rm_len));
    give(find(&segs, &removed, text, &o));
    0
}

/// Joins a set of segments into one. 0, 2 when one is not a segment, 4 when they have more than eight fields.
#[no_mangle]
pub unsafe extern "C" fn join(table: *const u32, n: usize, rm: *const u8, rm_len: usize) -> u32 {
    let Some(segs) = segments(table, n) else { return 2 };
    let removed = removed_ids(core::slice::from_raw_parts(rm, rm_len));
    match merge(&segs, &removed) {
        Some(v) => {
            give(v);
            0
        }
        None => 4,
    }
}

/// Where a query's words are in a text.
#[no_mangle]
pub unsafe extern "C" fn mark(
    t: *const u8,
    t_len: usize,
    q: *const u8,
    q_len: usize,
    f: *const u8,
    f_len: usize,
    prefix: u32,
) -> u32 {
    let text = core::str::from_utf8(core::slice::from_raw_parts(t, t_len)).unwrap_or("");
    let query = core::str::from_utf8(core::slice::from_raw_parts(q, q_len)).unwrap_or("");
    give(marks(text, query, core::slice::from_raw_parts(f, f_len), prefix != 0));
    0
}

/// Where memory that is handed out next begins: what is below it is kept by `back_to`.
#[no_mangle]
pub unsafe extern "C" fn top() -> usize {
    if TOP == 0 {
        TOP = core::ptr::addr_of!(__heap_base) as usize;
    }
    TOP
}

/// Frees everything above `at` (what `top` said), keeping what is below.
#[no_mangle]
pub unsafe extern "C" fn back_to(at: usize) {
    TOP = at;
    OUT = (0, 0);
}
