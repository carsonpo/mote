//! The proof-of-work battery: `core.rs` behind a wasm interface. Built by the compiler's build
//! script with `rustc` alone; it uses no crate, no `std` and no allocator.
//!
//! The page writes the message (what the hash begins with, then the nonce) at `buffer()`, which
//! has room for `ROOM` bytes, and calls `search`.
#![no_std]

include!("core.rs");

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

const ROOM: usize = 65536;
static mut MESSAGE: [u8; ROOM] = [0; ROOM];

/// Where the message is written.
#[no_mangle]
pub unsafe extern "C" fn buffer() -> *mut u8 {
    core::ptr::addr_of_mut!(MESSAGE) as *mut u8
}

/// How long a message may be.
#[no_mangle]
pub extern "C" fn room() -> usize {
    ROOM
}

/// 1 where one of `tries` counts from `from`, written over the last four bytes of the `len` bytes
/// at `buffer()`, gives a hash that begins with `bits` zero bits (it is left written there);
/// 0 where none does.
#[no_mangle]
pub unsafe extern "C" fn find(len: usize, bits: u32, from: u32, tries: u32) -> u32 {
    if len > ROOM {
        return 0;
    }
    let msg = core::slice::from_raw_parts_mut(buffer(), len);
    search(msg, bits, from, tries as u64).is_some() as u32
}
