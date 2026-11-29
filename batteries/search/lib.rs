//! The search battery: full-text search ranked by BM25, behind a wasm
//! interface. Built with `rustc` alone: `core` and `alloc`, no crate and no
//! `std`. `../rt.rs` is the allocator and how data crosses.
//!
//! An index is made once from documents (an id and a text each) and is a
//! block of bytes the page keeps; a query is run against those bytes. Nothing
//! stays in this module between calls, so it does not matter which worker
//! answers.
//!
//! Words: a text is cut wherever a character is neither a letter nor a
//! digit, and lower-cased. There is no stemming and no list of words to
//! ignore: BM25's own weighting makes common words count for little.
//!
//! Ranking (Robertson and Spärck Jones's BM25, k1 = 1.2, b = 0.75): for each
//! query word in a document,
//!   idf × tf × (k1 + 1) / (tf + k1 × (1 − b + b × length / average length))
//! with idf = ln(1 + (N − df + 0.5) / (df + 0.5)), summed over the words.
//!
//! The index, little-endian:
//!   "HSB1", documents N (u32), average length (f64), words W (u32),
//!   where the word directory starts (u32)
//!   N times: length in words (u32), id length (u16), id
//!   W times, in order: word length (u8), word, df (u32), df × (document u32, tf u16)
//!   the directory: W × where each word's record starts (u32)
#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

include!("../rt.rs");

const K1: f64 = 1.2;
const B: f64 = 0.75;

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

/// The words of a text, lower-cased; a word over 64 bytes is cut there.
fn words(text: &str, mut each: impl FnMut(&str)) {
    let mut w = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            if w.len() < 64 {
                for l in c.to_lowercase() {
                    w.push(l);
                }
            }
        } else if !w.is_empty() {
            each(&w);
            w.clear();
        }
    }
    if !w.is_empty() {
        each(&w);
    }
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// Documents in: count (u32), then for each: id length (u32), id, text
/// length (u32), text. The index out.
fn build(data: &[u8]) -> Option<Vec<u8>> {
    let n = u32_at(data, 0)? as usize;
    let mut at = 4;
    let mut docs: Vec<(&[u8], u32)> = Vec::with_capacity(n);
    let mut post: BTreeMap<String, Vec<(u32, u16)>> = BTreeMap::new();
    let mut total: u64 = 0;
    for i in 0..n {
        let il = u32_at(data, at)? as usize;
        let id = data.get(at + 4..at + 4 + il)?;
        at += 4 + il;
        let tl = u32_at(data, at)? as usize;
        let text = core::str::from_utf8(data.get(at + 4..at + 4 + tl)?).ok()?;
        at += 4 + tl;
        let mut len = 0u32;
        words(text, |w| {
            len += 1;
            let list = match post.get_mut(w) {
                Some(l) => l,
                None => post.entry(String::from(w)).or_default(),
            };
            match list.last_mut() {
                Some(last) if last.0 == i as u32 => last.1 = last.1.saturating_add(1),
                _ => list.push((i as u32, 1)),
            }
        });
        total += len as u64;
        docs.push((&id[..il.min(65535)], len));
    }
    let mut o = Vec::new();
    o.extend_from_slice(b"HSB1");
    o.extend_from_slice(&(n as u32).to_le_bytes());
    o.extend_from_slice(&(if n == 0 { 0.0 } else { total as f64 / n as f64 }).to_le_bytes());
    o.extend_from_slice(&(post.len() as u32).to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    for (id, len) in &docs {
        o.extend_from_slice(&len.to_le_bytes());
        o.extend_from_slice(&(id.len() as u16).to_le_bytes());
        o.extend_from_slice(id);
    }
    let mut dir: Vec<u32> = Vec::with_capacity(post.len());
    for (w, list) in &post {
        dir.push(o.len() as u32);
        o.push(w.len() as u8);
        o.extend_from_slice(w.as_bytes());
        o.extend_from_slice(&(list.len() as u32).to_le_bytes());
        for (d, tf) in list {
            o.extend_from_slice(&d.to_le_bytes());
            o.extend_from_slice(&tf.to_le_bytes());
        }
    }
    let start = o.len() as u32;
    o[20..24].copy_from_slice(&start.to_le_bytes());
    for d in dir {
        o.extend_from_slice(&d.to_le_bytes());
    }
    Some(o)
}

/// The word of the record at `at`, and where its postings start.
fn word_at(ix: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let l = *ix.get(at)? as usize;
    Some((ix.get(at + 1..at + 1 + l)?, at + 1 + l))
}

/// The best `limit` documents for a query: count (u32), then for each its
/// score (f64), id length (u16), id. With `prefix`, the query's last word
/// also counts for every word that starts with it (typing as you search).
fn find(ix: &[u8], query: &str, limit: usize, prefix: bool) -> Option<Vec<u8>> {
    if ix.get(0..4)? != b"HSB1" {
        return None;
    }
    let n = u32_at(ix, 4)? as usize;
    let avg = f64::from_le_bytes(ix.get(8..16)?.try_into().ok()?);
    let w = u32_at(ix, 16)? as usize;
    let dir = u32_at(ix, 20)? as usize;
    // Where each document's length and id are.
    let mut docs: Vec<(u32, usize, usize)> = Vec::with_capacity(n);
    let mut at = 24;
    for _ in 0..n {
        let len = u32_at(ix, at)?;
        let il = u16::from_le_bytes(ix.get(at + 4..at + 6)?.try_into().ok()?) as usize;
        docs.push((len, at + 6, il));
        at += 6 + il;
    }
    let mut score: Vec<f64> = alloc::vec![0.0; n];
    let mut add = |post: usize| -> Option<()> {
        let df = u32_at(ix, post)? as usize;
        let idf = ln(1.0 + (n as f64 - df as f64 + 0.5) / (df as f64 + 0.5));
        for k in 0..df {
            let p = post + 4 + k * 6;
            let d = u32_at(ix, p)? as usize;
            let tf = u16::from_le_bytes(ix.get(p + 4..p + 6)?.try_into().ok()?) as f64;
            let len = docs.get(d)?.0 as f64;
            let norm = if avg > 0.0 { 1.0 - B + B * len / avg } else { 1.0 };
            score[d] += idf * tf * (K1 + 1.0) / (tf + K1 * norm);
        }
        Some(())
    };
    let mut terms: Vec<String> = Vec::new();
    words(query, |t| {
        if !terms.iter().any(|x| x == t) {
            terms.push(String::from(t));
        }
    });
    for (i, t) in terms.iter().enumerate() {
        // The first word of the directory that is not before `t`.
        let (mut lo, mut hi) = (0usize, w);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let (word, _) = word_at(ix, u32_at(ix, dir + mid * 4)? as usize)?;
            if word < t.as_bytes() {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let widen = prefix && i == terms.len() - 1;
        let mut k = lo;
        while k < w {
            let (word, post) = word_at(ix, u32_at(ix, dir + k * 4)? as usize)?;
            if word == t.as_bytes() || (widen && word.starts_with(t.as_bytes())) {
                add(post)?;
                k += 1;
            } else {
                break;
            }
        }
    }
    let mut best: Vec<(f64, usize)> =
        score.iter().enumerate().filter(|(_, s)| **s > 0.0).map(|(d, s)| (*s, d)).collect();
    // The better first; of two as good, the one that was indexed first.
    best.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(core::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
    best.truncate(limit);
    let mut o = Vec::new();
    o.extend_from_slice(&(best.len() as u32).to_le_bytes());
    for (s, d) in best {
        let (_, id, il) = docs[d];
        o.extend_from_slice(&s.to_le_bytes());
        o.extend_from_slice(&(il as u16).to_le_bytes());
        o.extend_from_slice(ix.get(id..id + il)?);
    }
    Some(o)
}

/// Makes an index from documents. 0, or 1 when the documents cannot be read.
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

/// Runs a query. 0, or 2 when the index is not one of these.
#[no_mangle]
pub unsafe extern "C" fn query(
    ix: *const u8,
    ix_len: usize,
    q: *const u8,
    q_len: usize,
    limit: u32,
    prefix: u32,
) -> u32 {
    let text = match core::str::from_utf8(core::slice::from_raw_parts(q, q_len)) {
        Ok(t) => t,
        Err(_) => return 2,
    };
    match find(core::slice::from_raw_parts(ix, ix_len), text, limit as usize, prefix != 0) {
        Some(v) => {
            give(v);
            0
        }
        None => 2,
    }
}
