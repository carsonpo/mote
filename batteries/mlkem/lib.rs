//! The ML-KEM-768 battery: `core.rs` behind a wasm interface. Built by the compiler's build
//! script with `rustc` alone; it uses no crate, no `std` and no allocator.
//!
//! The page writes what a call takes at `buffer()` and reads what it gives from there too:
//! where each thing stands is said at each call. Its driver wipes the whole memory after a call
//! and starts the module afresh for the next, so nothing of a key stays in it.
#![no_std]

include!("core.rs");

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

const ROOM: usize = 65536;
static mut ROOM_BYTES: [u8; ROOM] = [0; ROOM];

#[no_mangle]
pub unsafe extern "C" fn buffer() -> *mut u8 {
    core::ptr::addr_of_mut!(ROOM_BYTES) as *mut u8
}

unsafe fn at<const N: usize>(from: usize) -> &'static mut [u8; N] {
    &mut *(buffer().add(from) as *mut [u8; N])
}

/// The seed (d then z, 64 bytes) at 0: the encapsulation key is written at 64 (1184 bytes) and
/// the decapsulation key at 1248 (2400 bytes).
#[no_mangle]
pub unsafe extern "C" fn pair() {
    keygen(at::<64>(0), at::<EK>(64), at::<DK>(1248));
}

/// The encapsulation key at 0 and the 32 random bytes at 1184: the ciphertext is written at
/// 1216 (1088 bytes) and the shared key at 2304 (32 bytes). 0 for a key that fails its check.
#[no_mangle]
pub unsafe extern "C" fn seal() -> u32 {
    encaps(at::<EK>(0), at::<32>(1184), at::<CT>(1216), at::<32>(2304)) as u32
}

/// The decapsulation key at 0 and the ciphertext at 2400: the shared key is written at 3488
/// (32 bytes). 0 for a key that fails its check.
#[no_mangle]
pub unsafe extern "C" fn open() -> u32 {
    decaps(at::<DK>(0), at::<CT>(2400), at::<32>(3488)) as u32
}

extern "C" {
    static __heap_base: u8;
}

/// Where what is hashed is written: past everything the module itself keeps. The page grows the
/// memory to hold it and the hash after it.
#[no_mangle]
pub unsafe extern "C" fn heap() -> *mut u8 {
    core::ptr::addr_of!(__heap_base) as *mut u8
}

/// A hash of the `len` bytes at `heap()`, `out` bytes of it written after them: `kind` 0 SHA3-256,
/// 1 SHA3-512, 2 SHAKE128, 3 SHAKE256.
#[no_mangle]
pub unsafe extern "C" fn digest(kind: u32, len: usize, out: usize) {
    let (data, rest) = core::slice::from_raw_parts_mut(heap(), len + out).split_at_mut(len);
    hash(kind, &[data], rest);
}
