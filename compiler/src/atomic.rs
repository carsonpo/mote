//! Inside `atomic`, on the back end, nothing waits but the data.
//!
//! An `atomic` block holds the models' one write turn (`BEGIN IMMEDIATE`) from its first line
//! to its last: every other write, in this back end and in any other at the same database,
//! waits for it. A request to another machine in the block holds them all for as long as that
//! machine takes; so does a program that is run, a battery's work, a call to another back end.
//! This pass finds them: written in the block itself, or in a fn the block calls (however far
//! down), and says which call it is and what to do instead. `detach` in a block is refused
//! with them: what it begins is outside the block, and is not undone with it, which a `job fn`
//! queued in the block is.

use crate::ast::*;
use crate::diag::Diag;
use std::collections::{HashMap, HashSet};

/// The batteries and doors whose calls wait on something that is not the data.
fn outside(ns: &str, m: &str) -> bool {
    match ns {
        "net" => m != "public",
        "proc" | "zip" | "img" | "font" | "syntax" | "xlsx" | "ws" => true,
        "tcp" => m != "pools",
        "csv" => m != "write",
        "pdf" => !crate::types::PDF_PARTS.contains(&m),
        _ => false,
    }
}

/// The names a body declares for itself: one of these is a value, not the battery of that name.
fn locals(params: &[String], body: &[Stmt]) -> HashSet<String> {
    fn stmts(ss: &[Stmt], out: &mut HashSet<String>) {
        for s in ss {
            match s {
                Stmt::Let(n, _, _) => {
                    out.insert(n.clone());
                }
                Stmt::If(_, t, e) => {
                    stmts(t, out);
                    if let Some(e) = e {
                        stmts(e, out)
                    }
                }
                Stmt::For(v, _, b, _) => {
                    out.insert(v.clone());
                    stmts(b, out)
                }
                Stmt::While(_, b) | Stmt::Atomic(b, _) => stmts(b, out),
                _ => {}
            }
        }
    }
    let mut out: HashSet<String> = params.iter().cloned().collect();
    stmts(body, &mut out);
    walk_stmts(body, &mut |e| {
        if let Expr::Lambda(ps, _, _, _) = e {
            out.extend(ps.iter().cloned());
        }
    });
    out
}

/// What a call waits on, if it is one this rule is about: how to say it (`net.send`).
fn waits_outside(
    e: &Expr,
    own: &HashSet<String>,
    externs: &HashSet<&str>,
    reach: &HashMap<&str, String>,
) -> Option<(String, String)> {
    let Expr::Call(c, args) = e else { return None };
    match &**c {
        Expr::Member(r, m, _) => match &**r {
            Expr::Id(ns, _) if !own.contains(ns) && outside(ns, m) => Some((format!("{ns}.{m}"), String::new())),
            _ => None,
        },
        Expr::Id(n, _) if own.contains(n) => None,
        Expr::Id(n, _) if n == "detach" => {
            let what = match args.first() {
                Some(Expr::Call(f, _)) => match &**f {
                    Expr::Id(f, _) => format!("detach {f}(…)"),
                    _ => "detach".into(),
                },
                _ => "detach".into(),
            };
            Some((what, "detach".into()))
        }
        Expr::Id(n, _) if externs.contains(n.as_str()) => {
            Some((format!("{n}(…)"), "another back end answers it".into()))
        }
        Expr::Id(n, _) => reach.get(n.as_str()).map(|why| (format!("{n}(…)"), why.clone())),
        _ => None,
    }
}

/// Every `atomic` block of the back end's (`needs`: the fns its module holds), looked through:
/// what is found there is a warning (programs written before the rule do it, and are built).
/// A `migrate` block is a turn from its first line to its last, held while the back end
/// starts: what waits on something else in one is refused. Gives (the warnings, the refusals).
pub fn check(body: &Body, needs: &HashSet<String>) -> (Vec<Diag>, Vec<Diag>) {
    let mut fns: Vec<(&str, &[String], &[Stmt])> = Vec::new();
    let mut migrations: Vec<&[Stmt]> = Vec::new();
    let mut externs: HashSet<&str> = HashSet::new();
    for it in &body.items {
        match it {
            Item::Func { name, thread: 10, .. } => {
                externs.insert(name);
            }
            // (A `job fn`'s name queues it: that is the data's own work. Its body is the item after it.)
            Item::Func { thread: crate::c3::JOB, .. } => {}
            Item::Func { name, params, body, thread, .. } if needs.contains(name) => {
                fns.push((name, params, body));
                if *thread == crate::c3::MIGRATE {
                    migrations.push(body);
                }
            }
            _ => {}
        }
    }
    // Which fns wait on something outside, themselves or through a fn they call: and on what.
    let mut reach: HashMap<&str, String> = HashMap::new();
    loop {
        let before = reach.len();
        for (name, params, stmts) in &fns {
            if reach.contains_key(name) {
                continue;
            }
            let own = locals(params, stmts);
            let mut found = None;
            walk_stmts(stmts, &mut |e| {
                if found.is_some() {
                    return;
                }
                if let Some((what, why)) = waits_outside(e, &own, &externs, &reach) {
                    // (`detach` in a fn that is called from a block begins its work outside the fn's
                    // caller too; that is `detach`'s own meaning, and only said of one written in a block.)
                    if why != "detach" {
                        found = Some(if why.is_empty() || why == "another back end answers it" {
                            format!("it calls `{what}`")
                        } else {
                            format!("it calls `{what}`, and {why}")
                        });
                    }
                }
            });
            if let Some(why) = found {
                reach.insert(name, why);
            }
        }
        if reach.len() == before {
            break;
        }
    }
    let mut errs = Vec::new();
    let mut refused = Vec::new();
    fn blocks<'a>(ss: &'a [Stmt], inside: bool, out: &mut Vec<&'a [Stmt]>) {
        for s in ss {
            match s {
                Stmt::Atomic(b, _) => {
                    if !inside {
                        out.push(b);
                    }
                    blocks(b, true, out);
                }
                Stmt::If(_, t, e) => {
                    blocks(t, inside, out);
                    if let Some(e) = e {
                        blocks(e, inside, out)
                    }
                }
                Stmt::For(_, _, b, _) | Stmt::While(_, b) => blocks(b, inside, out),
                _ => {}
            }
        }
    }
    for (_, params, stmts) in &fns {
        let own = locals(params, stmts);
        let mut found = Vec::new();
        blocks(stmts, false, &mut found);
        let whole = migrations.iter().any(|m| std::ptr::eq(*m, *stmts));
        if whole {
            found = vec![stmts];
        }
        for block in found {
            // (Where each statement is, for a call that has no place of its own.)
            fn each<'a>(ss: &'a [Stmt], at: Pos, f: &mut dyn FnMut(&'a Expr, Pos)) {
                for s in ss {
                    match s {
                        Stmt::Let(_, e, p) | Stmt::Expr(e, p) => f(e, *p),
                        Stmt::Assign(a, _, b, p) => {
                            f(a, *p);
                            f(b, *p)
                        }
                        Stmt::If(c, t, e) => {
                            let p = crate::types::leftmost(c).unwrap_or(at);
                            f(c, p);
                            each(t, p, f);
                            if let Some(e) = e {
                                each(e, p, f)
                            }
                        }
                        Stmt::For(_, c, b, _) | Stmt::While(c, b) => {
                            let p = crate::types::leftmost(c).unwrap_or(at);
                            f(c, p);
                            each(b, p, f)
                        }
                        Stmt::Return(Some(e)) => f(e, crate::types::leftmost(e).unwrap_or(at)),
                        Stmt::Atomic(b, p) => each(b, *p, f),
                        _ => {}
                    }
                }
            }
            each(block, (0, 0), &mut |top, at| {
                walk(top, &mut |e| {
                    let Some((what, why)) = waits_outside(e, &own, &externs, &reach) else { return };
                    let pos = crate::types::leftmost(e).filter(|p| p.0 != 0).unwrap_or(at);
                    if whole {
                        let through =
                            if why.is_empty() || why == "detach" { String::new() } else { format!(" ({why})") };
                        let msg = format!("a `migrate` block changes the data and waits on nothing else, and `{what}` does{through}: every start would wait on it, holding every write");
                        let fix = "fetch what it needs before (a `server start` block that keeps it in a row), or do the rest after, in a `job fn` queued in the block";
                        refused.push(Diag::new(pos, "H145", &msg).fix(fix));
                        return;
                    }
                    let (msg, fix) = if why == "detach" {
                        (
                            format!("`{what}` inside `atomic` begins its work outside the block: what it writes waits for the block, and is not undone if the block fails"),
                            "detach after the block; or make the work a `job fn` and queue it inside: a job queued in the block runs only if the block is kept",
                        )
                    } else {
                        let through = if why.is_empty() { String::new() } else { format!(" ({why})") };
                        (
                            format!("inside `atomic` nothing waits but the data, and `{what}` waits on something else{through}: every other write would wait with it"),
                            "do it before or after the block, or queue a `job fn` inside it: a job queued in the block runs only if the block is kept",
                        )
                    };
                    errs.push(Diag::new(pos, "H144", &msg).fix(fix));
                });
            });
        }
    }
    (errs, refused)
}
