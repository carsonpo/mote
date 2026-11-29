//! The aud battery: `core.rs` behind a wasm interface. Built by the
//! compiler's build script with `rustc` alone: `core` and `alloc`, no crate
//! and no `std`. `../rt.rs` is the allocator and how data crosses.
#![no_std]

extern crate alloc;

#[path = "core.rs"]
mod aud;

use alloc::vec::Vec;

include!("../rt.rs");

/// The `chans` channels of `frames` samples each at `ptr` (32-bit floats,
/// one channel after another), stretched by `factor` and then played
/// `ratio` times as fast (`aud::process`). The result is laid out the same
/// way; its length in bytes over four and over `chans` is its frames.
#[no_mangle]
pub unsafe extern "C" fn run(ptr: *const f32, frames: usize, chans: usize, factor: f64, ratio: f64) -> u32 {
    let all = core::slice::from_raw_parts(ptr, frames * chans);
    let input: Vec<Vec<f32>> = all.chunks_exact(frames.max(1)).map(|c| c.to_vec()).collect();
    let done = aud::process(&input, factor, ratio);
    let mut out: Vec<u8> = Vec::new();
    for c in &done {
        for v in c {
            out.extend(v.to_le_bytes());
        }
    }
    give(out);
    0
}
