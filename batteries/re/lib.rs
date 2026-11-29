//! The re battery: `core.rs` behind a wasm interface, for `re.*`. Built with
//! `rustc` alone: `core` and `alloc`, no crate and no `std`.
//!
//! Unlike the other batteries it is called synchronously, on the page's main
//! thread as well as in workers and on the back end (a pattern is used in a
//! derive or a binding), and what it holds lasts between calls: the compiled
//! patterns, and the last text, so a tokeniser's loop over one text does not
//! copy it in again each step. So it has an allocator that gives memory back
//! (not `../rt.rs`, which frees everything at once).
//!
//! The page:
//!   - writes a pattern and its flags at `buf(n)` and calls `compile`: a
//!     handle, or 0 and the reason at `out_ptr()` for `out_len()` bytes;
//!   - writes a text (UTF-8) at `text(n)` and calls `set_text(n)`: 1 if it is
//!     all ASCII (then a byte is a UTF-16 unit), else 0, and the two maps
//!     between UTF-8 bytes and UTF-16 units are at `b2u()` and `u2b()`;
//!   - calls `exec(handle, start, how)` with a byte offset: 1 for a match, its
//!     slots (start and end of the whole and of each group; u32::MAX for none)
//!     at `slots()`;
//!   - `groups(handle)`, `names(handle)` (at `out_ptr()`: each name, a 0, its
//!     group's number as a u32), `release(handle)`.
#![no_std]

extern crate alloc;

#[path = "core.rs"]
mod re;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

extern "C" {
    static __heap_base: u8;
}

/// Blocks of a power of two bytes, 16 at least, each size kept on a list of its own when given back.
struct Heap;
static mut TOP: usize = 0;
static mut FREE: [usize; 33] = [0; 33];

fn class(l: &Layout) -> usize {
    let n = l.size().max(l.align()).max(16);
    (usize::BITS - (n - 1).leading_zeros()) as usize
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let k = class(&l);
        if FREE[k] != 0 {
            let p = FREE[k];
            FREE[k] = *(p as *const usize);
            return p as *mut u8;
        }
        if TOP == 0 {
            TOP = core::ptr::addr_of!(__heap_base) as usize;
        }
        let size = 1usize << k;
        let align = l.align().max(16);
        let start = (TOP + align - 1) & !(align - 1);
        let Some(end) = start.checked_add(size) else { return core::ptr::null_mut() };
        let have = core::arch::wasm32::memory_size(0) * 65536;
        if end > have && core::arch::wasm32::memory_grow(0, (end - have).div_ceil(65536)) == usize::MAX {
            return core::ptr::null_mut();
        }
        TOP = end;
        start as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let k = class(&l);
        *(p as *mut usize) = FREE[k];
        FREE[k] = p as usize;
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let to = Layout::from_size_align_unchecked(size, l.align());
        if class(&to) == class(&l) {
            return p;
        }
        let q = self.alloc(to);
        if !q.is_null() {
            core::ptr::copy_nonoverlapping(p, q, l.size().min(size));
            self.dealloc(p, l);
        }
        q
    }
}

#[global_allocator]
static HEAP: Heap = Heap;

static mut PATTERNS: Vec<Option<Box<re::Regex>>> = Vec::new();
static mut BUF: Vec<u8> = Vec::new();
static mut OUT: Vec<u8> = Vec::new();
static mut TEXT: Vec<u8> = Vec::new();
static mut LEN: usize = 0;
static mut B2U: Vec<u32> = Vec::new();
static mut U2B: Vec<u32> = Vec::new();
static mut SLOTS: Vec<usize> = Vec::new();
static mut SLOTS32: Vec<u32> = Vec::new();

#[allow(static_mut_refs)]
unsafe fn pattern(h: u32) -> Option<&'static re::Regex> {
    PATTERNS.get(h as usize - 1)?.as_deref()
}

fn room(v: &mut Vec<u8>, n: usize) -> usize {
    if v.len() < n {
        v.resize(n, 0);
    }
    v.as_mut_ptr() as usize
}

/// `n` bytes to write a pattern and its flags into.
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn buf(n: usize) -> usize {
    room(&mut BUF, n)
}

/// `n` bytes to write a text into.
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn text(n: usize) -> usize {
    room(&mut TEXT, n)
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn out_ptr() -> usize {
    OUT.as_ptr() as usize
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn out_len() -> usize {
    OUT.len()
}

/// The pattern (the first `n` bytes at `buf`) with its flags (the `m` after): a handle, or 0
/// with the reason at `out_ptr()`, and where in the pattern as UTF-16 units at `slots()`.
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn compile(n: usize, m: usize) -> u32 {
    let p = core::str::from_utf8_unchecked(&BUF[..n]);
    let f = core::str::from_utf8_unchecked(&BUF[n..n + m]);
    match re::Regex::compile(p, f) {
        Ok(r) => {
            OUT.clear();
            let free = PATTERNS.iter().position(|x| x.is_none());
            let k = match free {
                Some(k) => {
                    PATTERNS[k] = Some(Box::new(r));
                    k
                }
                None => {
                    PATTERNS.push(Some(Box::new(r)));
                    PATTERNS.len() - 1
                }
            };
            k as u32 + 1
        }
        Err(e) => {
            OUT.clear();
            OUT.extend_from_slice(e.message(p).as_bytes());
            let units = |b: usize| p.get(..b).map_or(b, |s| s.encode_utf16().count()) as u32;
            SLOTS32.clear();
            SLOTS32.push(if e.in_flags { u32::MAX } else { units(e.at) });
            SLOTS32.push(if e.in_flags { u32::MAX } else { units(e.end) });
            0
        }
    }
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn release(h: u32) {
    if let Some(slot) = PATTERNS.get_mut(h as usize - 1) {
        *slot = None;
    }
}

/// The text is the first `n` bytes at `text`: 1 if it is all ASCII; else 0, and the maps made.
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn set_text(n: usize) -> u32 {
    LEN = n;
    let t = &TEXT[..n];
    if t.is_ascii() {
        return 1;
    }
    B2U.clear();
    U2B.clear();
    B2U.resize(n + 1, 0);
    let s = core::str::from_utf8_unchecked(t);
    let mut u = 0u32;
    for (b, c) in s.char_indices() {
        let w = c.len_utf16() as u32;
        for k in 0..c.len_utf8() {
            B2U[b + k] = u;
        }
        U2B.push(b as u32);
        if w == 2 {
            // (The second unit of a pair: its character's start.)
            U2B.push(b as u32);
        }
        u += w;
    }
    B2U[n] = u;
    U2B.push(n as u32);
    0
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn b2u() -> usize {
    B2U.as_ptr() as usize
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn u2b() -> usize {
    U2B.as_ptr() as usize
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn slots() -> usize {
    SLOTS32.as_ptr() as usize
}

/// A search in the text from byte `start`. `how`: 0 whether it matches anywhere (with "y", at
/// `start`), 1 the leftmost match at or after `start` (with "y", only one that begins there),
/// 2 a match that begins exactly at `start`; 3 and 4 as 1 and 2 with every group. 1 if found,
/// its slots at `slots()` (bytes; for 0, none).
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn exec(h: u32, start: usize, how: u32) -> u32 {
    let Some(r) = pattern(h) else { return 0 };
    let t = core::str::from_utf8_unchecked(&TEXT[..LEN]);
    let sticky = r.flags().y;
    SLOTS32.clear();
    // (With no groups, the whole match's bounds are all there is: the quicker search finds them.)
    let how = if how >= 3 && r.group_count() == 0 { how - 2 } else { how };
    let found = match how {
        0 => r.is_match_at(t, start),
        1 | 2 => {
            let m = if how == 2 || sticky { r.match_at(t, start).map(|e| (start, e)) } else { r.find_at(t, start) };
            match m {
                Some((a, b)) => {
                    SLOTS32.push(a as u32);
                    SLOTS32.push(b as u32);
                    true
                }
                None => false,
            }
        }
        _ => {
            let n = 2 * r.group_count() + 2;
            SLOTS.clear();
            SLOTS.resize(n, usize::MAX);
            let ok = r.slots(t, start, how == 4 || sticky, &mut SLOTS);
            if ok {
                SLOTS32.extend(SLOTS.iter().map(|&s| if s == usize::MAX { u32::MAX } else { s as u32 }));
            }
            ok
        }
    };
    found as u32
}

/// Every match from byte `start` on, as `exec` with 3 finds them one after another (after an
/// empty match, a character later), at most `most` of them: how many, their slots one after
/// another at `slots()`. The page asks again from the last one's end if there were `most`.
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn all(h: u32, start: usize, most: usize) -> u32 {
    let Some(r) = pattern(h) else { return 0 };
    let t = core::str::from_utf8_unchecked(&TEXT[..LEN]);
    let n = 2 * r.group_count() + 2;
    SLOTS32.clear();
    SLOTS.clear();
    SLOTS.resize(n, usize::MAX);
    let mut at = start;
    let mut found = 0;
    while found < most && at <= t.len() {
        let ok = if n == 2 {
            match r.find_at(t, at) {
                Some((a, b)) => {
                    SLOTS[0] = a;
                    SLOTS[1] = b;
                    true
                }
                None => false,
            }
        } else {
            r.slots(t, at, r.flags().y, &mut SLOTS)
        };
        if !ok {
            break;
        }
        SLOTS32.extend(SLOTS.iter().map(|&s| if s == usize::MAX { u32::MAX } else { s as u32 }));
        found += 1;
        let (a, b) = (SLOTS[0], SLOTS[1]);
        at = if b > a { b } else { b + t[b..].chars().next().map_or(1, |c| c.len_utf8()) };
    }
    found as u32
}

/// How many groups the pattern has.
#[no_mangle]
pub unsafe extern "C" fn groups(h: u32) -> u32 {
    pattern(h).map_or(0, |r| r.group_count() as u32)
}

/// Its named groups at `out_ptr()`: each name, a 0, its group's number (u32, little-endian).
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn names(h: u32) -> usize {
    OUT.clear();
    let Some(r) = pattern(h) else { return 0 };
    for (name, k) in r.group_names() {
        OUT.extend_from_slice(name.as_bytes());
        OUT.push(0);
        OUT.extend_from_slice(&(*k as u32).to_le_bytes());
    }
    OUT.len()
}
