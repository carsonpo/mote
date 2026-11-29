//! The mp4 battery: `core.rs` behind a wasm interface. Built by the
//! compiler's build script with `rustc` alone: `core` and `alloc`, no crate
//! and no `std`. `../rt.rs` is the allocator and how data crosses.
#![no_std]

extern crate alloc;

#[path = "core.rs"]
mod mp4;

include!("../rt.rs");

/// `op` 0: the index of the `moov` box whose body is at `ptr`. `op` 1: the
/// head of a new file and the order of its samples, for the tracks described
/// at `ptr`. `mp4::index` and `mp4::plan` say how each is laid out. Returns
/// 0, or an `mp4::Error`.
#[no_mangle]
pub unsafe extern "C" fn run(op: u32, ptr: *const u8, len: usize) -> u32 {
    let data = core::slice::from_raw_parts(ptr, len);
    match if op == 0 { mp4::index(data) } else { mp4::plan(data) } {
        Ok(v) => {
            give(v);
            0
        }
        Err(e) => e as u32,
    }
}
