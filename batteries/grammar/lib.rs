//! A language of one's own, as a battery: a grammar written as text is read, and a text is
//! parsed by it into a whole tree (`../syntax/grammar.rs`, which the compiler also holds, to
//! check a grammar where the program is built). It is apart from the `syntax` battery because a
//! grammar may hold patterns (`/[0-9]+/`), and so carries the `re` engine: only a program with a
//! grammar of its own pays for that.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;

include!("../rt.rs");

#[path = "../syntax/grammar.rs"]
mod grammar;
#[path = "../re/core.rs"]
#[allow(dead_code)]
mod regex;

/// Reads a grammar of the program's own (`grammar.rs`). The answer is JSON: `{"rules": […]}`, or
/// `{"error": {line, col, message}}` when it is wrong (and 3 is given).
#[no_mangle]
pub unsafe extern "C" fn gcheck(g: *const u8, len: usize) -> u32 {
    let Ok(src) = core::str::from_utf8(core::slice::from_raw_parts(g, len)) else { return 2 };
    match grammar::compile(src) {
        Ok(read) => {
            give(alloc::format!("{{\"rules\":{}}}", grammar::rules_json(&read)).into_bytes());
            0
        }
        Err(w) => {
            give(wrong(&w));
            3
        }
    }
}

fn wrong(w: &grammar::Wrong) -> Vec<u8> {
    let mut m = alloc::string::String::new();
    for c in w.message.chars() {
        match c {
            '"' => m.push_str("\\\""),
            '\\' => m.push_str("\\\\"),
            '\n' => m.push_str("\\n"),
            c => m.push(c),
        }
    }
    alloc::format!("{{\"error\":{{\"line\":{},\"col\":{},\"message\":\"{m}\"}}}}", w.line, w.col).into_bytes()
}

/// Parses `text` by a grammar of the program's own. The answer is JSON: the tree
/// (`grammar::tree_json`), or the grammar's `error`. `flags`: 1, a text that goes wrong is read
/// on from the next line.
#[no_mangle]
pub unsafe extern "C" fn gparse(text: *const u8, len: usize, g: *const u8, g_len: usize, flags: u32) -> u32 {
    let Ok(t) = core::str::from_utf8(core::slice::from_raw_parts(text, len)) else { return 2 };
    let Ok(src) = core::str::from_utf8(core::slice::from_raw_parts(g, g_len)) else { return 2 };
    match grammar::compile(src) {
        Ok(read) => {
            let (nodes, misses) = grammar::parse(&read, t, flags & 1 == 1);
            give(grammar::tree_json(&read, t, &nodes, &misses).into_bytes());
            0
        }
        Err(w) => {
            give(wrong(&w));
            3
        }
    }
}
