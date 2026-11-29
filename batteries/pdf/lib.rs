//! The pdf battery: `core.rs` and its parts behind a wasm interface. Built
//! with `rustc` alone: `core` and `alloc`, no crate and no `std`.
//! `../flate/core.rs` (the zip battery's own) inflates and deflates.
//!
//! Unlike the other batteries this one does not take `../rt.rs`'s
//! allocator, which hands memory out upwards and takes it back only all at
//! once: reading a long PDF decodes each page's content and drops it, and
//! with that allocator every page's would be kept to the end. Here a block
//! given back is used again (blocks are in sizes of powers of two, each size
//! with its list of free ones). The calls that carry data in and out are
//! rt.rs's.
//!
//! A call: `run(op, ptr, len)`, where the input is a JSON text and byte
//! strings beside it (each length first, little-endian: the JSON's, then how
//! many strings, then each); the answer, at `out_ptr()` for `out_len()`,
//! is laid out the same. 0: done; 1: refused, and the answer is the
//! sentence that says why.
#![no_std]

extern crate alloc;

#[path = "../flate/core.rs"]
mod flate;
#[path = "core.rs"]
mod pdf;

use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

extern "C" {
    static __heap_base: u8;
}

struct Heap;
static mut TOP: usize = 0;
/// The first free block of each size (2^k bytes), each holding the next.
static mut FREE: [usize; 33] = [0; 33];

fn class(n: usize) -> usize {
    n.max(16).next_power_of_two().trailing_zeros() as usize
}

unsafe fn take(k: usize) -> usize {
    if FREE[k] != 0 {
        let at = FREE[k];
        FREE[k] = *(at as *const usize);
        return at;
    }
    if TOP == 0 {
        TOP = core::ptr::addr_of!(__heap_base) as usize;
    }
    let size = 1usize << k;
    let start = (TOP + 15) & !15;
    let Some(end) = start.checked_add(size) else { return 0 };
    let have = core::arch::wasm32::memory_size(0) * 65536;
    if end > have && core::arch::wasm32::memory_grow(0, (end - have).div_ceil(65536)) == usize::MAX {
        return 0;
    }
    TOP = end;
    start
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.size() > 1 << 31 {
            return core::ptr::null_mut();
        }
        take(class(l.size().max(l.align()))) as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let k = class(l.size().max(l.align()));
        *(p as *mut usize) = FREE[k];
        FREE[k] = p as usize;
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let (old, new) = (class(l.size().max(l.align())), class(size.max(l.align())));
        if old == new {
            return p;
        }
        if size > 1 << 31 {
            return core::ptr::null_mut();
        }
        let q = take(new) as *mut u8;
        if !q.is_null() {
            core::ptr::copy_nonoverlapping(p, q, l.size().min(size));
            self.dealloc(p, l);
        }
        q
    }
}

#[global_allocator]
static HEAP: Heap = Heap;

static mut OUT: (usize, usize) = (0, 0);

#[no_mangle]
pub unsafe extern "C" fn reset() {
    TOP = core::ptr::addr_of!(__heap_base) as usize;
    FREE = [0; 33];
    OUT = (0, 0);
}

/// `n` bytes for the page to write into, or 0 when there is no more memory.
#[no_mangle]
pub unsafe extern "C" fn alloc(n: usize) -> usize {
    take(class(n.max(1)))
}

#[no_mangle]
pub unsafe extern "C" fn out_ptr() -> usize {
    OUT.0
}

#[no_mangle]
pub unsafe extern "C" fn out_len() -> usize {
    OUT.1
}

unsafe fn give(v: Vec<u8>) {
    OUT = (v.as_ptr() as usize, v.len());
    core::mem::forget(v);
}

#[no_mangle]
pub unsafe extern "C" fn run(op: u32, ptr: *const u8, len: usize) -> u32 {
    let input = core::slice::from_raw_parts(ptr, len);
    match pdf::call(op, input) {
        Ok(v) => {
            give(v);
            0
        }
        Err(e) => {
            give(e.0.into_bytes());
            1
        }
    }
}
