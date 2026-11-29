//! The zip battery: `flate` and the `.zip` container behind a wasm interface.
//! Built by the compiler's build script with `rustc` alone: `core` and
//! `alloc`, no crate and no `std`. `../rt.rs` is the allocator and how data
//! crosses.
#![no_std]

extern crate alloc;

#[path = "../flate/core.rs"]
mod flate;
#[path = "core.rs"]
mod zip;

use alloc::vec::Vec;

include!("../rt.rs");

/// `op`: 0 deflate, 1 inflate, 2 gzip, 3 gunzip, 4 pack (`arg` is the DOS
/// date and time), 5 unpack, 6 zlib, 7 unzlib. Returns 0, or an error's number (`zip::Error`).
#[no_mangle]
pub unsafe extern "C" fn run(op: u32, ptr: *const u8, len: usize, arg: u32) -> u32 {
    let data = core::slice::from_raw_parts(ptr, len);
    let done: Result<Vec<u8>, zip::Error> = match op {
        0 => Ok(flate::deflate(data, 6)),
        1 => flate::inflate(data).map_err(Into::into),
        2 => Ok(flate::gzip(data, 6)),
        3 => flate::gunzip(data).map_err(Into::into),
        4 => zip::pack(data, arg, 6),
        5 => zip::unpack(data),
        6 => Ok(flate::zlib(data, 6)),
        _ => flate::unzlib(data).map_err(Into::into),
    };
    match done {
        Ok(v) => {
            give(v);
            0
        }
        Err(e) => e as u32,
    }
}
