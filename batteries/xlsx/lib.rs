//! The xlsx battery: workbooks read and written, behind a wasm interface.
//! Built by the compiler's build script with `rustc` alone: `core` and
//! `alloc`, no crate and no `std`. `../rt.rs` is the allocator and how data
//! crosses; the zip container and `flate` are `batteries/zip`'s own.
#![no_std]

extern crate alloc;

#[path = "../flate/core.rs"]
mod flate;
#[path = "../zip/core.rs"]
mod zip;

#[path = "dec.rs"]
mod dec;
#[path = "json.rs"]
mod json;
#[path = "numfmt.rs"]
mod numfmt;
#[path = "ods.rs"]
mod ods;
#[path = "pkg.rs"]
mod pkg;
#[path = "read.rs"]
mod read;
#[path = "write.rs"]
mod write;
#[path = "xml.rs"]
mod xml;

use alloc::vec::Vec;

include!("../rt.rs");

/// `op` 0: read the workbook at `ptr` (`len` bytes) with the choices at
/// `arg_ptr` (JSON), giving JSON (`read.rs`). `op` 1: write the workbook
/// described at `ptr` (JSON), `arg_ptr` being the MS-DOS date and time its
/// files carry, giving a `.xlsx`. Returns 0, or an error's number
/// (`pkg::Error`).
#[no_mangle]
pub unsafe extern "C" fn run(op: u32, ptr: *const u8, len: usize, arg_ptr: *const u8, arg_len: usize) -> u32 {
    let data = core::slice::from_raw_parts(ptr, len);
    let done: Result<Vec<u8>, pkg::Error> = if op == 0 {
        let opts = core::slice::from_raw_parts(arg_ptr, arg_len);
        let opts = json::parse(opts).unwrap_or(json::Json::Null);
        read::read(data, &opts).map(|s| s.into_bytes())
    } else {
        write::write(data, arg_ptr as usize as u32)
    };
    match done {
        Ok(v) => {
            give(v);
            0
        }
        Err(e) => e as u32,
    }
}
