//! The charsets battery: `core.rs` (the WHATWG Encoding Standard's multi-byte decoders) behind
//! a wasm interface, for `b.text(label)` on the back end, where the host's TextDecoder may not
//! read these sets, or not as a browser does. Built with `rustc` alone: `core` and `alloc`, no
//! crate and no `std`. `../rt.rs` is the allocator and how data crosses.
//!
//! The caller calls `reset`, writes the bytes at `alloc(n)`, and calls `decode(encoding, at, n)`
//! (the numbers are core.rs's: 0 Shift_JIS, 1 EUC-JP, 2 ISO-2022-JP, 3 GBK, 4 gb18030, 5 Big5,
//! 6 EUC-KR): 1, and the text as UTF-16 (little-endian) at `out_ptr()` for `out_len()` bytes; or
//! 0 when there is not memory for it. An index is written out of its runs the first time an
//! encoding that reads it is asked for, into memory of its own that `reset` leaves alone.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;

include!("../rt.rs");

#[allow(dead_code)]
#[path = "core.rs"]
mod core_;

use core_::*;

static mut I_JIS0208: [u32; JIS0208_SIZE] = [0; JIS0208_SIZE];
static mut I_JIS0212: [u32; JIS0212_SIZE] = [0; JIS0212_SIZE];
static mut I_GB18030: [u32; GB18030_SIZE] = [0; GB18030_SIZE];
static mut I_BIG5: [u32; BIG5_SIZE] = [0; BIG5_SIZE];
static mut I_EUC_KR: [u32; EUC_KR_SIZE] = [0; EUC_KR_SIZE];
static mut READY: [bool; 5] = [false; 5];

/// One of the indexes, written out on first use.
unsafe fn index(k: usize, want: bool) -> &'static [u32] {
    if !want {
        return &[];
    }
    let (runs, table): (&[u8], &mut [u32]) = match k {
        0 => (&JIS0208, &mut *core::ptr::addr_of_mut!(I_JIS0208)),
        1 => (&JIS0212, &mut *core::ptr::addr_of_mut!(I_JIS0212)),
        2 => (&GB18030, &mut *core::ptr::addr_of_mut!(I_GB18030)),
        3 => (&BIG5, &mut *core::ptr::addr_of_mut!(I_BIG5)),
        _ => (&EUC_KR, &mut *core::ptr::addr_of_mut!(I_EUC_KR)),
    };
    let ready = &mut *core::ptr::addr_of_mut!(READY);
    if !ready[k] {
        expand(runs, table);
        ready[k] = true;
    }
    table
}

#[no_mangle]
pub unsafe extern "C" fn decode(encoding: u32, at: usize, n: usize) -> u32 {
    let input = core::slice::from_raw_parts(at as *const u8, n);
    let need = needs(encoding);
    let ix = Indexes {
        jis0208: index(0, need[0]),
        jis0212: index(1, need[1]),
        gb18030: index(2, need[2]),
        big5: index(3, need[3]),
        euc_kr: index(4, need[4]),
    };
    // A byte is at most two UTF-16 units (a lead and the byte after it put back are two; a pair
    // of bytes at most two), and the end of the input at most one more.
    let mut text: Vec<u16> = Vec::new();
    if text.try_reserve_exact(2 * n + 2).is_err() {
        return 0;
    }
    decode_into(encoding, input, &ix, &mut text);
    OUT = (text.as_ptr() as usize, text.len() * 2);
    core::mem::forget(text);
    1
}

fn decode_into(encoding: u32, input: &[u8], ix: &Indexes, text: &mut Vec<u16>) {
    core_::decode(encoding, input, ix, &mut |cp: u32| {
        if cp > 0xFFFF {
            let c = cp - 0x10000;
            text.push(0xD800 + (c >> 10) as u16);
            text.push(0xDC00 + (c & 0x3FF) as u16);
        } else {
            text.push(cp as u16);
        }
    });
}
