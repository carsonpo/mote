//! The html battery: `core.rs` (HTML read as a browser reads it, held to an allow-list and
//! written out again, or as plain text) behind a wasm interface, for `html.clean`,
//! `html.text` and the `htmlframe` element. Built with `rustc` alone: `core` and `alloc`,
//! no crate and no `std`. `../rt.rs` is the allocator and how data crosses; nothing stays in
//! the module between calls, so it does not matter which worker answers.
//!
//! `clean(at, n)`: the input, little-endian, is
//!   images (u8: 0 block, 1 proxy, 2 allow), flags (u8: 1 styles kept, 2 the frame's tree too),
//!   the proxy (u32 length, UTF-8), the content-ids (u32 count, then each: u32 length, id,
//!   u32 length, address), the document (u32 length, UTF-8).
//! The answer is JSON: `{html, images, links, removed, trackers}`, and with the tree,
//! `mode`, `sheet`, `body` and `tree` (clean.rs, `answer`).
//!
//! `text(at, n, links)`: the document (UTF-8) as plain text (UTF-8).
#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

include!("../rt.rs");

#[allow(dead_code)]
#[path = "core.rs"]
mod html;

struct Reader<'a> {
    d: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let b = *self.d.get(self.at)?;
        self.at += 1;
        Some(b)
    }
    fn text(&mut self) -> Option<String> {
        let n = u32::from_le_bytes(self.d.get(self.at..self.at + 4)?.try_into().ok()?) as usize;
        self.at += 4;
        let s = self.d.get(self.at..self.at + n)?;
        self.at += n;
        Some(String::from_utf8_lossy(s).into_owned())
    }
    fn count(&mut self) -> Option<usize> {
        let n = u32::from_le_bytes(self.d.get(self.at..self.at + 4)?.try_into().ok()?) as usize;
        self.at += 4;
        Some(n)
    }
}

fn read_clean(d: &[u8]) -> Option<String> {
    let mut r = Reader { d, at: 0 };
    let images = r.u8()?;
    let flags = r.u8()?;
    let proxy = r.text()?;
    let n = r.count()?;
    let mut cid = Vec::new();
    for _ in 0..n {
        let k = r.text()?;
        let v = r.text()?;
        cid.push((k, v));
    }
    let doc = r.text()?;
    let o = html::clean::Opts { images, proxy, cid, styles: flags & 1 != 0 };
    let c = html::clean::clean(&doc, &o);
    Some(html::clean::answer(&c, flags & 2 != 0))
}

/// 0, and the answer at `out_ptr()`; 1 when the input could not be read.
#[no_mangle]
pub unsafe extern "C" fn clean(at: *const u8, n: usize) -> u32 {
    let d = core::slice::from_raw_parts(at, n);
    match read_clean(d) {
        Some(s) => {
            give(s.into_bytes());
            0
        }
        None => 1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn text(at: *const u8, n: usize, links: u32) -> u32 {
    let d = core::slice::from_raw_parts(at, n);
    let s = String::from_utf8_lossy(d);
    give(html::clean::text(&s, links != 0).into_bytes());
    0
}

/// The document's tree as the html5lib tests write theirs (core.rs, `dump`): what the browser
/// tests hold against the browser's own reading of the same text.
#[no_mangle]
pub unsafe extern "C" fn tree(at: *const u8, n: usize) -> u32 {
    let d = core::slice::from_raw_parts(at, n);
    let s = String::from_utf8_lossy(d);
    give(html::dump(&html::parse(&s)).into_bytes());
    0
}
