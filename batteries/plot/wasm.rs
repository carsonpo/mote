// What both chart batteries (`plot/lib.rs`, `layouts/lib.rs`) are as wasm, `include!`d by each:
// an allocator that gives memory back (charts are kept between calls), the charts by number, and
// the calls the page's worker makes. Each lib.rs says `fn draw`, the picture it makes.
//
// The worker writes its input at `buf(n)` and calls:
//   - `load(id, n)`: a whole frame (wire.rs) for chart `id`, replacing what it had;
//   - `append(id, n)`: rows added (and the oldest dropped);
//   - `scene(id, n)`: the spec, as JSON; the draw list is at `out_ptr()` for `out_len()` bytes;
//   - `hit(id, x, y, shared, reach)`: what is there, as numbers at `out_ptr()` (hit.rs, `bytes`);
//   - `summary(id)`: the frame's numbers in brief (hit.rs, `summary`);
//   - `free(id)`.
// Each gives 0, or 1 for a chart it does not have, 2 for input it could not read.

use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

extern "C" {
    static __heap_base: u8;
}

/// Blocks of a power of two bytes, 16 at least, each size kept on a list of its own when given back.
struct Heap;
static mut TOP: usize = 0;
static mut FREE: [usize; 40] = [0; 40];

fn class(l: &Layout) -> usize {
    let n = l.size().max(l.align()).max(16);
    (usize::BITS - (n - 1).leading_zeros()) as usize
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let k = class(&l);
        if FREE[k] != 0 {
            let p = FREE[k];
            FREE[k] = *(p as *const usize);
            return p as *mut u8;
        }
        if TOP == 0 {
            TOP = core::ptr::addr_of!(__heap_base) as usize;
        }
        let size = 1usize << k;
        let align = l.align().max(16);
        let start = (TOP + align - 1) & !(align - 1);
        let Some(end) = start.checked_add(size) else { return core::ptr::null_mut() };
        let have = core::arch::wasm32::memory_size(0) * 65536;
        if end > have && core::arch::wasm32::memory_grow(0, (end - have).div_ceil(65536)) == usize::MAX {
            return core::ptr::null_mut();
        }
        TOP = end;
        start as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let k = class(&l);
        *(p as *mut usize) = FREE[k];
        FREE[k] = p as usize;
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let to = Layout::from_size_align_unchecked(size, l.align());
        if class(&to) == class(&l) {
            return p;
        }
        let q = self.alloc(to);
        if !q.is_null() {
            core::ptr::copy_nonoverlapping(p, q, l.size().min(size));
            self.dealloc(p, l);
        }
        q
    }
}

#[global_allocator]
static HEAP: Heap = Heap;

static mut CHARTS: Vec<wire::Chart> = Vec::new();
static mut BUF: Vec<u8> = Vec::new();
static mut OUT: Vec<u8> = Vec::new();

#[allow(static_mut_refs)]
unsafe fn chart(id: u32) -> Option<&'static mut wire::Chart> {
    CHARTS.iter_mut().find(|c| c.id == id)
}

#[allow(static_mut_refs)]
unsafe fn input(n: usize) -> &'static [u8] {
    &BUF[..n.min(BUF.len())]
}

#[allow(static_mut_refs)]
unsafe fn give(v: Vec<u8>) {
    OUT = v;
}

/// `n` bytes to write into.
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn buf(n: usize) -> usize {
    if BUF.len() < n {
        BUF = Vec::new();
        BUF.resize(n, 0);
    }
    BUF.as_mut_ptr() as usize
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn out_ptr() -> usize {
    OUT.as_ptr() as usize
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn out_len() -> usize {
    OUT.len()
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn load(id: u32, n: usize) -> u32 {
    let Some(frame) = wire::frame(input(n)) else { return 2 };
    // (The input is let go of: a frame of a million rows should not be kept twice.)
    if n > 1 << 20 {
        BUF = Vec::new();
    }
    match chart(id) {
        Some(c) => {
            c.frame = frame;
            c.drawn = scene::Drawn::default();
        }
        None => CHARTS.push(wire::Chart { id, frame, drawn: scene::Drawn::default() }),
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn append(id: u32, n: usize) -> u32 {
    let Some(c) = chart(id) else { return 1 };
    match wire::append(&mut c.frame, input(n)) {
        Some(()) => 0,
        None => 2,
    }
}

#[no_mangle]
pub unsafe extern "C" fn scene(id: u32, n: usize) -> u32 {
    let Some(c) = chart(id) else { return 1 };
    let Some(spec) = core::str::from_utf8(input(n)).ok().and_then(json::parse) else { return 2 };
    let out = draw(&mut c.frame, &spec, &mut c.drawn);
    give(out.bytes());
    0
}

#[no_mangle]
pub unsafe extern "C" fn hit(id: u32, x: f64, y: f64, shared: u32, reach: f64) -> u32 {
    let Some(c) = chart(id) else { return 1 };
    let (found, at) = hit::find(&c.drawn, &c.frame, x, y, shared == 1, reach);
    give(hit::bytes(&found, at));
    0
}

#[no_mangle]
pub unsafe extern "C" fn summary(id: u32) -> u32 {
    let Some(c) = chart(id) else { return 1 };
    give(hit::summary(&c.frame));
    0
}

#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn free(id: u32) -> u32 {
    CHARTS.retain(|c| c.id != id);
    if CHARTS.is_empty() {
        OUT = Vec::new();
        BUF = Vec::new();
    }
    0
}
