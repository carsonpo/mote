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
/// 3 there is not enough memory, 4 the tag is under 4 bytes. `key` is Argon2's secret value K
/// and `ad` its associated data X (RFC 9106 section 3.1): each may be of no bytes.
#[no_mangle]
pub unsafe extern "C" fn hash(
    pwd: *const u8,
    pwd_len: usize,
    salt: *const u8,
    salt_len: usize,
    t: u32,
    m: u32,
    p: u32,
    out: *mut u8,
    out_len: usize,
    key: *const u8,
    key_len: usize,
    ad: *const u8,
    ad_len: usize,
) -> i32 {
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
        core::slice::from_raw_parts(key, key_len),
        core::slice::from_raw_parts(ad, ad_len),
        t,
        m,
        p,
        core::slice::from_raw_parts_mut(mem as *mut u64, words),
        core::slice::from_raw_parts_mut(out, out_len),
    );
    0
}

/// BLAKE2b (RFC 7693) of `data`, `out_len` bytes of it (1 to 64), with a key of 0 to 64 bytes.
/// 0, or 1 where a length is out of range.
#[no_mangle]
pub unsafe extern "C" fn blake2b(
    data: *const u8,
    len: usize,
    key: *const u8,
    key_len: usize,
    out: *mut u8,
    out_len: usize,
) -> i32 {
    if out_len < 1 || out_len > 64 || key_len > 64 {
        return 1;
    }
    let mut b = Blake2b::keyed(out_len, core::slice::from_raw_parts(key, key_len));
    b.update(core::slice::from_raw_parts(data, len));
    b.finish(core::slice::from_raw_parts_mut(out, out_len));
    0
}
