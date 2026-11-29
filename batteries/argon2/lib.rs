//! The argon2id battery: `core.rs` behind a wasm interface. Built by the
//! compiler's build script with `rustc` alone; it uses no crate and no `std`.
//!
//! The page writes the password and salt into memory it gets from `alloc`,
//! calls `hash`, and reads the tag back. `reset` frees everything at once.
#![no_std]

include!("core.rs");

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

extern "C" {
    static __heap_base: u8;
}

static mut TOP: usize = 0;

#[no_mangle]
pub unsafe extern "C" fn reset() {
    TOP = core::ptr::addr_of!(__heap_base) as usize;
}

/// `n` bytes, 8-aligned, or 0 when the browser will not give more memory.
#[no_mangle]
pub unsafe extern "C" fn alloc(n: usize) -> usize {
    if TOP == 0 {
        reset();
    }
    let start = (TOP + 7) & !7;
    let end = start + n;
    let have = core::arch::wasm32::memory_size(0) * 65536;
    if end > have && core::arch::wasm32::memory_grow(0, (end - have).div_ceil(65536)) == usize::MAX {
        return 0;
    }
    TOP = end;
    start
}

/// 0, or why not: 1 the salt is under 8 bytes, 2 a parameter is out of range,
/// 3 there is not enough memory, 4 the tag is under 4 bytes.
#[no_mangle]
pub unsafe extern "C" fn hash(pwd: *const u8, pwd_len: usize, salt: *const u8, salt_len: usize, t: u32, m: u32, p: u32, out: *mut u8, out_len: usize) -> i32 {
    if salt_len < 8 {
        return 1;
    }
    if p < 1 || p > 64 || t < 1 || m < 8 * p {
        return 2;
    }
    if out_len < 4 {
        return 4;
    }
    let words = blocks(m, p) * 128;
    let mem = alloc(words * 8);
    if mem == 0 {
        return 3;
    }
    argon2id(
        core::slice::from_raw_parts(pwd, pwd_len),
        core::slice::from_raw_parts(salt, salt_len),
        &[],
        &[],
        t,
        m,
        p,
        core::slice::from_raw_parts_mut(mem as *mut u64, words),
        core::slice::from_raw_parts_mut(out, out_len),
    );
    0
}
