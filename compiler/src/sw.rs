//! The program's own code in the service worker: `on push.received(p)`, which a push is handed
//! to with no page open. It is written into a file of the build of its own, `push.js`, which
//! the worker loads (`pwa.rs`): the handler, the fns it calls, and the parts of the runtime
//! they use (each written as it stands in a service worker: `if SWORKER` in the runtime). The
//! page carries none of it.
//!
//! What it may use is what a service worker has: `db` (the page's own store), `crypto` (but the
//! batteries), `notify.show`, `bytes`, the program's plain fns and its `server fn`s. Everything
//! that needs a page is refused here, each with the way to do it instead.

use crate::ast::{walk_stmts, Body, Expr, Item};
use crate::diag::Diag;
use std::collections::{BTreeSet, HashSet};

/// The name a handler is given by the parser (and its place after it).
pub const HANDLER: &str = "on$push$received$";

/// `push.js`: the file of the build the worker loads, and the name it reads it by.
pub const FILE: &str = "push.js";

/// The program's `on push.received`, if it has one.
pub fn handler(body: &Body) -> Option<&Item> {
    body.items.iter().find(|it| matches!(it, Item::Func { name, .. } if name.starts_with(HANDLER)))
}

/// The names of the page's own world, each with what it is for: refused in the worker.
fn page_only(n: &str) -> Option<&'static str> {
    Some(match n {
        "toast" => "a note on the page",
        "route" | "go" => "the page's address",
        "focus" | "scroll" => "the page's elements",
        "copy" | "clipboard" => "the clipboard, which only a page in front may touch",
        "fs" => "files the page picks or keeps",
        "share" => "the page's share sheet",
        "persist" | "store" => "the page's kept state",
        "speech" | "mic" | "cam" | "scan" | "screen" | "keys" | "rtc" | "img" | "sql" | "zip" | "search" | "pdf" => {
            "something only a page has"
        }
        "push" => "this device's subscription, which the page asks for",
        "emit" | "emitTo" | "env" | "secret" => "the back end",
        "net" => "the page's way to other sites: here the back end is reached through its `server fn`s",
        "app" | "auth" | "files" | "log" | "asset" | "changed" | "pending" | "failure" => "the page's own machinery",
        _ => return None,
    })
}

/// What a push handler and the fns it calls may name freely.
fn allowed(n: &str) -> bool {
    crate::tables::GLOBALS.contains(&n)
        || matches!(
            n,
            "db" | "crypto" | "notify" | "bytes" | "now" | "uid" | "fail" | "cbor" | "none" | "true" | "false"
        )
}

/// Checks the handler and every fn it reaches; gives those fns (not the handler), in the
/// order the program declares them. `servers`: the program's `server fn`s, which the worker
/// calls as the page does (over `/rpc/`, with the browser's own cookie).
pub fn check(body: &Body, servers: &HashSet<String>, errs: &mut Vec<Diag>) -> Vec<String> {
    let handlers: Vec<&Item> =
        body.items.iter().filter(|it| matches!(it, Item::Func { name, .. } if name.starts_with(HANDLER))).collect();
    for extra in handlers.iter().skip(1) {
        if let Item::Func { pos, .. } = extra {
            errs.push(
                Diag::new(*pos, "H429", "`on push.received` is said twice: a push is handed to one handler").fix(
                    "keep one, and decide in it what each push is (a field of what the back end sends: `p.data.why`)",
                ),
            );
        }
    }
    let Some(Item::Func { name: first, .. }) = handlers.first() else { return Vec::new() };
    let mut needed: BTreeSet<String> = BTreeSet::new();
    let mut todo = vec![first.clone()];
    let mut seen: HashSet<String> = HashSet::new();
    while let Some(f) = todo.pop() {
        if !seen.insert(f.clone()) {
            continue;
        }
        let Some(Item::Func { params, body: stmts, pos, .. }) =
            body.items.iter().find(|it| matches!(it, Item::Func { name, .. } if *name == f))
        else {
            continue;
        };
        let own = crate::emit::declared(params, stmts);
        let mut names: Vec<(String, crate::ast::Pos)> = Vec::new();
        let mut members: Vec<(String, String)> = Vec::new();
        walk_stmts(stmts, &mut |e| match e {
            Expr::Id(n, p) if !own.contains(n) => names.push((n.clone(), *p)),
            Expr::Member(o, m, _) => {
                if let Expr::Id(n, _) = &**o {
                    if !own.contains(n) {
                        members.push((n.clone(), m.clone()));
                    }
                }
            }
            _ => {}
        });
        let at = |p: crate::ast::Pos| if p.0 == 0 && p.1 == 0 { *pos } else { p };
        let whose = if f == *first {
            "`on push.received`".to_string()
        } else {
            format!("`{f}`, which `on push.received` calls,")
        };
        let mut said: HashSet<String> = HashSet::new();
        for (n, p) in names {
            if !said.insert(n.clone()) {
                continue;
            }
            let item = body.items.iter().find(|it| match it {
                Item::State { name, .. }
                | Item::Derive { name, .. }
                | Item::Resource { name, .. }
                | Item::Func { name, .. }
                | Item::Component { name, .. } => *name == n,
                _ => false,
            });
            match item {
                Some(Item::State { .. } | Item::Derive { .. } | Item::Resource { .. }) => errs.push(
                    Diag::new(at(p), "H426", &format!("{whose} runs in the service worker, where there is no page, and reads `{n}`, which is the page's"))
                        .fix(&format!("keep what it needs in `db` (`db.set(\"{n}\", {n})?` in the page, `db.get(\"{n}\")?` here), or have the back end send it in the push")),
                ),
                Some(Item::Func { .. }) if servers.contains(&n) => {}
                Some(Item::Func { pure: true, body: b, .. }) => {
                    if crate::js::of(b).is_some() {
                        errs.push(
                            Diag::new(at(p), "H427", &format!("{whose} runs in the service worker, and `{n}` is of an `extern js` file, which the worker does not load"))
                                .fix("write it in Mote, or do it in the page when the notification is pressed (`on notify.opened`)"),
                        );
                    } else {
                        needed.insert(n.clone());
                        todo.push(n.clone());
                    }
                }
                Some(Item::Func { .. }) => errs.push(
                    Diag::new(at(p), "H427", &format!("{whose} runs in the service worker, where there is no page, and `{n}` is an action of the page's"))
                        .fix("do what it needs with plain fns, `db` and `server fn`s; what is for the page, do in `on notify.opened` once the person presses the notification"),
                ),
                Some(Item::Component { .. }) => errs.push(
                    Diag::new(at(p), "H427", &format!("{whose} runs in the service worker, where nothing is drawn, and names the component `{n}`"))
                        .fix("show a notification instead: notify.show(title, body)"),
                ),
                _ if allowed(&n) => {}
                // (A model, or anything else of the page's: by its name.)
                _ => {
                    let what = page_only(&n).unwrap_or("something the worker does not have");
                    errs.push(
                        Diag::new(at(p), "H427", &format!("{whose} runs in the service worker, where there is no page, and `{n}` is {what}"))
                            .fix("it may use `db`, `crypto`, `notify.show`, `bytes`, plain fns and `server fn`s; what needs the page, do in `on notify.opened` once the person presses the notification"),
                    );
                }
            }
        }
        for (ns, m) in members {
            let bad = match (ns.as_str(), m.as_str()) {
                ("notify", "show") => None,
                ("notify", _) => Some((
                    "H427",
                    format!("{whose} runs in the service worker, and `notify.{m}` is the page's: it asks or tells the person at a page"),
                    "in the worker, `notify.show(title, body, {actions, data})` is the one call of `notify`".to_string(),
                )),
                ("crypto", "argon2id" | "mlkem768" | "pow") => Some((
                    "H428",
                    format!("{whose} runs in the service worker, and `crypto.{m}` is a battery, which the worker does not carry"),
                    "open what a push carries with what the browser has: `crypto.aes` (a key, or a handle kept in `db`), `crypto.x25519`, `crypto.hkdf`; do the rest in the page".to_string(),
                )),
                _ => None,
            };
            if let Some((id, msg, fix)) = bad {
                if said.insert(format!("{ns}.{m}")) {
                    errs.push(Diag::new(*pos, id, &msg).fix(&fix));
                }
            }
        }
    }
    // In the order the program declares them.
    body.items
        .iter()
        .filter_map(|it| match it {
            Item::Func { name, .. } if needed.contains(name) => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// `push.js`: the runtime's parts and the program's code, inside one fn the worker calls once
/// (so none of their names meets one of the worker's own), which gives the handler. The worker
/// holds the text of that fn (`self.MPF`) against the copy of `push.js` its build keeps, where
/// the app says `update=ask`: a handler of another build is never run.
pub fn file(js: &str, handler: &str) -> String {
    format!("self.MPF=function(){{\"use strict\";{js}return ${handler}}};")
}
