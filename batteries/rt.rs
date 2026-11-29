// What every battery that allocates shares, `include!`d into its `lib.rs`:
// the panic handler, the allocator, and the calls the page makes to hand
// data in and take a result out.
//
// The page writes its input into memory from `alloc`, calls the battery's
// `run`, and reads the result at `out_ptr()` for `out_len()` bytes. `reset`
// frees everything at once.

use core::alloc::{GlobalAlloc, Layout};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

extern "C" {
    static __heap_base: u8;
}

/// Memory is handed out upwards and given back all at once by `reset`. The
/// newest block can grow where it is, which is what a growing result does.
struct Bump;
static mut TOP: usize = 0;

unsafe fn take(n: usize, align: usize) -> usize {
    if TOP == 0 {
        TOP = core::ptr::addr_of!(__heap_base) as usize;
    }
    let start = (TOP + align - 1) & !(align - 1);
    let Some(end) = start.checked_add(n) else { return 0 };
    let have = core::arch::wasm32::memory_size(0) * 65536;
    if end > have && core::arch::wasm32::memory_grow(0, (end - have).div_ceil(65536)) == usize::MAX {
        return 0;
    }
    TOP = end;
    start
}

unsafe impl GlobalAlloc for Bump {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        take(l.size(), l.align()) as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if p as usize + l.size() == TOP {
            TOP = p as usize;
        }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        if p as usize + l.size() == TOP {
            TOP = p as usize;
            if take(size, 1) == 0 {
                TOP = p as usize + l.size();
                return core::ptr::null_mut();
            }
            return p;
        }
        let q = take(size, l.align()) as *mut u8;
        if !q.is_null() {
            core::ptr::copy_nonoverlapping(p, q, l.size().min(size));
        }
        q
    }
}

#[global_allocator]
static HEAP: Bump = Bump;

static mut OUT: (usize, usize) = (0, 0);

#[no_mangle]
pub unsafe extern "C" fn reset() {
    TOP = core::ptr::addr_of!(__heap_base) as usize;
    OUT = (0, 0);
}

/// `n` bytes for the page to write into, or 0 when there is no more memory.
#[no_mangle]
pub unsafe extern "C" fn alloc(n: usize) -> usize {
    take(n, 8)
}

#[no_mangle]
pub unsafe extern "C" fn out_ptr() -> usize {
    OUT.0
}

#[no_mangle]
pub unsafe extern "C" fn out_len() -> usize {
    OUT.1
}

/// Leaves `v` where the page can read it.
unsafe fn give(v: alloc::vec::Vec<u8>) {
    OUT = (v.as_ptr() as usize, v.len());
    core::mem::forget(v);
}
