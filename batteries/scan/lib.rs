//! The scan battery: `core.rs` behind a wasm interface. Built by the
//! compiler's build script with `rustc` alone: `core` and `alloc`, no crate
//! and no `std`. `../rt.rs` is the allocator and how data crosses.
#![no_std]

extern crate alloc;

#[path = "core.rs"]
mod scan;

include!("../rt.rs");

/// The codes in the `w` × `h` RGBA picture at `ptr` (`scan::scan_flat` says
/// how they are laid out).
#[no_mangle]
pub unsafe extern "C" fn run(ptr: *const u8, w: usize, h: usize) -> u32 {
    give(scan::scan_flat(core::slice::from_raw_parts(ptr, w * h * 4), w, h));
    0
}
