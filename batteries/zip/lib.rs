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
/// date and time), 5 unpack, 6 zlib, 7 unzlib, 8 inflate a piece of a stream
/// (`more`). Returns 0, or an error's number (`zip::Error`).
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
        8 => more(data),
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

/// One step of a raw DEFLATE stream inflated a piece at a time (`flate::inflate_more`). In:
/// the most to give (u32), the state's length (u32), the state, then the piece. Out: how much
/// of the piece was used (u32), whether the stream ended (u32), the CRC-32 of all it has given
/// (u32), how many bytes that is (u32 low, u32 high), the new state's length (u32), the state,
/// then what it gave.
fn more(data: &[u8]) -> Result<Vec<u8>, zip::Error> {
    let word = |at: usize| -> Result<usize, zip::Error> {
        let w = data.get(at..at + 4).ok_or(zip::Error::Damaged)?;
        Ok(u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize)
    };
    let (max, n) = (word(0)?, word(4)?);
    let state = data.get(8..8 + n).ok_or(zip::Error::Damaged)?;
    let step = flate::inflate_more(state, &data[8 + n..], max)?;
    let mut out = Vec::new();
    out.try_reserve(24 + step.state.len() + step.out.len()).map_err(|_| zip::Error::Memory)?;
    for v in [step.used as u32, step.done as u32, step.crc, step.total as u32, (step.total >> 32) as u32, step.state.len() as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&step.state);
    out.extend_from_slice(&step.out);
    Ok(out)
}
