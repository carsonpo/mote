//! `server listen smtp(c) port=2525 …` + a block: connections the back end accepts below
//! HTTP, each handed to the block as a `socket` (runtime/server/socket.mote, part `LSN`).
//!
//! Parsed in `parse/listen.rs` into an `Item::Func` with `thread: LISTEN`; its record of
//! what was said is checked in `types/sockets.rs` (`listen_block`), its `limit` here, and it
//! is written out for the runtime by `build.rs` (`LSN([…])`).

use crate::ast::*;
use crate::diag::Diag;

/// The thread of a `server listen` block.
pub const LISTEN: u8 = 28;

/// What may be said after `server listen name(c)`, beside `tls` and `limit`.
pub const ATTRS: &[&str] = &["port", "host", "cert", "key", "timeout", "max", "maxIp", "refuse"];

pub const FIX: &str = "server listen smtp(c) port=2525 cert=\"tls/cert.pem\" key=\"tls/key.pem\" limit 20 per minute by ip: also `tls` (TLS from the first byte), host=, timeout=, max=, maxIp=, refuse=";

/// The name a block was given (`listen$smtp$12_1` is `smtp`).
pub fn name_of(fn_name: &str) -> &str {
    fn_name.split('$').nth(1).unwrap_or("")
}

/// A `limit` of a `server listen`, as the runtime reads it (`[count, seconds]`), or what is wrong.
pub fn limit(name: &str, l: &Limit) -> Result<String, Diag> {
    let fix = "`limit 20 per minute by ip`: also `per second`, `per hour`, `per day`; a connection is counted once, as it is accepted, by the address it comes from";
    let seconds = match l.per.as_str() {
        "second" => 1,
        "minute" => 60,
        "hour" => 3600,
        "day" => 86400,
        _ => 0,
    };
    if seconds == 0 || l.count < 1.0 || l.count.fract() != 0.0 || l.count > 1e9 {
        let msg = format!(
            "`limit` of `server listen {name}` is a whole number of connections per second, minute, hour or day"
        );
        return Err(Diag::new(l.pos, "H391", &msg).fix(fix));
    }
    if let Some(by) = l.by.as_deref().filter(|b| *b != "ip") {
        let msg = format!(
            "`limit … by {by}` of `server listen {name}`: a connection is counted by the address it comes from, `by ip`; nobody is signed in on it and it has no parameters"
        );
        return Err(Diag::new(l.pos, "H391", &msg).fix(fix));
    }
    Ok(format!("[{},{seconds}]", l.count))
}
