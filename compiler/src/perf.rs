//! `mote check --perf`: what crosses to workers, and what it costs.
//!
//! Two parts. From the source alone: the named values that are copied to a
//! worker on every call, because the page may use them again (`moves.rs`).
//! From a run: `mote dev` pages time every worker call and post the totals
//! back; the dev server keeps them in a file that this reads. A fn whose
//! messaging costs more than its work is better kept on the page.

use crate::diag::{json_strict, Diag};
use std::path::{Path, PathBuf};

/// Where the dev server keeps what the pages of `entry` measured.
pub fn path(entry: &Path) -> PathBuf {
    let full = std::fs::canonicalize(entry).unwrap_or_else(|_| entry.to_path_buf());
    let name = format!("mote-perf-{}.txt", crate::pwa::hash(&[full.display().to_string().as_bytes()]));
    std::env::temp_dir().join(name)
}

/// One kind of worker call, as measured: how many, and in milliseconds the
/// time from sending to answer, the time the worker spent on the work, and
/// the largest gap between the two in one call.
pub struct Call {
    pub name: String,
    pub calls: u32,
    pub total: f64,
    pub work: f64,
    pub worst: f64,
}

impl Call {
    /// What the page calls it.
    pub fn shown(&self) -> String {
        match self.name.as_str() {
            "IM" => "img".into(),
            "ZP" => "zip".into(),
            "SH" => "csv and xlsx".into(),
            "PB" => "pdf".into(),
            "HT" => "html".into(),
            "A2" => "crypto.argon2id".into(),
            "KEM" => "crypto.mlkem768".into(),
            "POW" => "crypto.pow".into(),
            "MP" => "vid (reading and writing MP4)".into(),
            n => format!("fn {}", n.trim_start_matches('$')),
        }
    }

    /// Milliseconds of work per call.
    pub fn each(&self) -> f64 {
        self.work / self.calls.max(1) as f64
    }

    /// Milliseconds of messaging per call. The costliest call is left out
    /// when there are others: it is the one that started the worker.
    pub fn messaging(&self) -> f64 {
        let over = (self.total - self.work).max(0.0);
        if self.calls > 1 {
            (over - self.worst).max(0.0) / (self.calls - 1) as f64
        } else {
            over
        }
    }

    /// A fn of the page's own, called enough to judge, that costs more to
    /// reach than to run.
    pub fn dominated(&self) -> bool {
        self.name.starts_with('$') && self.calls >= 5 && self.messaging() > self.each()
    }
}

/// The measurements in `text`: a line for each kind of call, `name calls
/// total work worst`.
pub fn parse(text: &str) -> Vec<Call> {
    let mut out: Vec<Call> = text
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let name = w.next()?.to_string();
            let mut n = || w.next()?.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
            Some(Call { name, calls: n()? as u32, total: n()?, work: n()?, worst: n()? })
        })
        .collect();
    out.sort_by(|a, b| b.total.total_cmp(&a.total));
    out
}

fn ms(v: f64) -> String {
    if v < 10.0 {
        format!("{v:.2} ms")
    } else {
        format!("{v:.0} ms")
    }
}

/// What the back end does that costs more than it looks, from the source alone: a model's
/// operation or `sql.run` inside a loop of a back-end fn (`P003`: one query a turn, where one
/// query for them all would do), and a `server live fn` that reads `me` (`P004`: what it gives
/// is each reader's own, so it is run once for each of them, never once for all who keep it).
pub fn back_end_notes(
    body: &crate::ast::Body,
    schema: &crate::model::Schema,
    back: &std::collections::HashSet<String>,
) -> Vec<Diag> {
    use crate::ast::{walk, walk_stmts, Expr, Item, Stmt};
    let mut out = Vec::new();
    // A call that is a model's operation (`Order.get(…)`) or `sql.run(…)`, by what it is called.
    let query = |e: &Expr| -> Option<String> {
        let Expr::Call(c, _) = e else { return None };
        let Expr::Member(recv, op, _) = &**c else { return None };
        let Expr::Id(n, _) = &**recv else { return None };
        let model = schema.get(n).is_some_and(|m| !m.local);
        (model || (n == "sql" && op == "run")).then(|| format!("{n}.{op}"))
    };
    // Every query inside a loop: a `for`, a `while`, and a fn handed to `map`, `forEach` and their like.
    fn inside(
        ss: &[Stmt],
        looped: bool,
        found: &mut Vec<(crate::ast::Pos, String)>,
        query: &dyn Fn(&Expr) -> Option<String>,
    ) {
        let exprs = |e: &Expr, looped: bool, found: &mut Vec<(crate::ast::Pos, String)>| {
            walk(e, &mut |x| {
                if let Expr::Call(c, args) = x {
                    if let Expr::Member(_, m, _) = &**c {
                        let each = ["map", "forEach", "filter", "flatMap", "some", "every", "find", "reduce"];
                        if each.contains(&m.as_str()) {
                            for a in args {
                                if let Expr::Lambda(_, _, _, b) = a {
                                    walk(b, &mut |y| {
                                        if let Some(q) = query(y) {
                                            found.push((crate::types::leftmost(y).unwrap_or((0, 0)), q));
                                        }
                                    });
                                }
                            }
                        }
                    }
                }
                if looped {
                    if let Some(q) = query(x) {
                        found.push((crate::types::leftmost(x).unwrap_or((0, 0)), q));
                    }
                }
            })
        };
        for s in ss {
            match s {
                Stmt::Let(_, e, _) | Stmt::Expr(e, _) | Stmt::Return(Some(e)) => exprs(e, looped, found),
                Stmt::Assign(a, _, b, _) => {
                    exprs(a, looped, found);
                    exprs(b, looped, found);
                }
                Stmt::If(c, t, e) => {
                    exprs(c, looped, found);
                    inside(t, looped, found, query);
                    if let Some(e) = e {
                        inside(e, looped, found, query);
                    }
                }
                Stmt::For(_, e, b, _) | Stmt::While(e, b) => {
                    exprs(e, looped, found);
                    inside(b, true, found, query);
                }
                Stmt::Atomic(b, _) => inside(b, looped, found, query),
                _ => {}
            }
        }
    }
    for it in &body.items {
        let Item::Func { name, body: ss, thread, pos, .. } = it else { continue };
        // (The back end's: its own fns and blocks, and the plain fns only it reaches.)
        if matches!(thread, 10..=12) || (*thread < 3 && !back.contains(name)) {
            continue;
        }
        let mut found = Vec::new();
        inside(ss, false, &mut found, &query);
        found.sort();
        found.dedup();
        // (A block's fn is named for what it is: `$hook$after$Member$add$28000033_1` is "hook after Member add".)
        let place = |p: &&str| p.split('_').all(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()));
        let shown = name.split('$').filter(|p| !p.is_empty() && !place(p)).collect::<Vec<_>>().join(" ");
        for (at, q) in found {
            let at = if at == (0, 0) { *pos } else { at };
            out.push(Diag::new(at, "P003", &format!("`{q}(…)` in a loop, in `{shown}`: one query a turn")));
        }
        // (`me` read anywhere in a `server live fn`: what it gives is the reader's own.)
        if *thread == 4 {
            let mut me = false;
            walk_stmts(ss, &mut |e| {
                me |= matches!(e, Expr::Id(n, _) if n == "me")
                    || matches!(e, Expr::Member(o, m, _) if m == "me" && matches!(&**o, Expr::Id(a, _) if a == "auth"))
            });
            if me {
                out.push(Diag::new(
                    *pos,
                    "P004",
                    &format!("`server live fn {name}` reads who is asking (`me`, `auth.me()`)"),
                ));
            }
        }
    }
    out
}

/// `notes`: what is copied to a worker (`P001`), and the `live` lists kept with no bound (`P002`).
/// `placed`: the fns that run in a worker when an action calls them, and those that would and
/// are kept on the page by a word (`main fn`; `fns main` in the file; `fns = "main"` in mote.toml).
pub fn report(notes: &[Diag], placed: &(Vec<String>, Vec<String>), calls: Option<&[Call]>, json: bool) -> String {
    // (`P002`: a `live` list with no bound; the rest are what is copied.)
    let lists: Vec<&Diag> = notes.iter().filter(|d| d.id == "P002").collect();
    // (`P003`, `P004`: what the back end does that costs more than it looks.)
    let back: Vec<&Diag> = notes.iter().filter(|d| d.id == "P003" || d.id == "P004").collect();
    let notes: Vec<&Diag> = notes.iter().filter(|d| d.id == "P001").collect();
    if json {
        let lists: Vec<String> = lists.iter().map(|d| d.json()).collect();
        let back: Vec<String> = back.iter().map(|d| d.json()).collect();
        let notes: Vec<String> = notes.iter().map(|d| d.json()).collect();
        let calls: Vec<String> = calls
            .unwrap_or(&[])
            .iter()
            .map(|c| {
                format!(
                    "{{\"name\":{},\"calls\":{},\"work_ms\":{:.3},\"messaging_ms\":{:.3},\"messaging_dominates\":{}}}",
                    json_strict(&c.shown()),
                    c.calls,
                    c.each(),
                    c.messaging(),
                    c.dominated()
                )
            })
            .collect();
        let names = |fs: &[String]| fs.iter().map(|f| json_strict(f)).collect::<Vec<String>>().join(",");
        return format!(
            "{{\"copied\":[{}],\"live_lists_with_no_bound\":[{}],\"back_end\":[{}],\"in_a_worker\":[{}],\"kept_on_the_page\":[{}],\"measured\":{}}}\n",
            notes.join(","),
            lists.join(","),
            back.join(","),
            names(&placed.0),
            names(&placed.1),
            if calls.is_empty() { "null".to_string() } else { format!("[{}]", calls.join(",")) }
        );
    }
    let mut o = String::new();
    if notes.is_empty() {
        o.push_str(
            "copied to a worker: nothing with a name. Every value passed is moved, or made where it is passed.\n",
        );
    } else {
        o.push_str("copied to a worker on every call (the page could use them again):\n");
        for d in notes {
            o.push_str(&format!("  {}:{}:{}: {}\n", d.file, d.line, d.col, d.msg));
        }
        o.push_str("  A value is moved, not copied, when it is a `let` that only ever holds what a\n  battery, a worker fn, `net.bytes` or `fs.bytes` just made, and this is its last use.\n");
    }
    // Where the page's own fns run. (A long list is counted, and its first few named.)
    let listed = |fs: &[String]| {
        let shown: Vec<&str> = fs.iter().take(8).map(|f| f.as_str()).collect();
        let more =
            if fs.len() > shown.len() { format!(", and {} more", fs.len() - shown.len()) } else { String::new() };
        format!("{}{more}", shown.join(", "))
    };
    match placed.0.len() {
        0 => o.push_str("in a worker: no fn of the page's own.\n"),
        n => o.push_str(&format!(
            "in a worker when an action calls {}: {}\n",
            if n == 1 { "it" } else { "them" },
            listed(&placed.0)
        )),
    }
    if !placed.1.is_empty() {
        o.push_str(&format!(
            "kept on the page by `main fn`, or by `fns main` said once for a file or a package (else in a worker): {}\n",
            listed(&placed.1)
        ));
    }
    // What the back end sends whole. (Said only where there is one: a line more for no program that has none.)
    if !lists.is_empty() {
        o.push_str("live lists with no bound (sent whole when a page first asks, a thousand rows at most; after that, row by row):\n");
        for d in &lists {
            o.push_str(&format!("  {}:{}:{}: {}\n", d.file, d.line, d.col, d.msg));
        }
        o.push_str(
            "  `last: 50` (the newest in the order) or `limit: 50` keeps what is sent, and held, to what is shown.\n",
        );
    }
    // The back end's. (Said only where there is something to say.)
    let loops: Vec<&&Diag> = back.iter().filter(|d| d.id == "P003").collect();
    if !loops.is_empty() {
        o.push_str("the back end asks its database in a loop (a query each turn, where one would do):\n");
        for d in &loops {
            o.push_str(&format!("  {}:{}:{}: {}\n", d.file, d.line, d.col, d.msg));
        }
        o.push_str("  Ask once for them all, before the loop: `Order.find({customer: id})`, or one `sql.run` with `in (…)`;\n  or put the loop's writes in one `atomic` block, which is one turn of the database.\n");
    }
    let mine: Vec<&&Diag> = back.iter().filter(|d| d.id == "P004").collect();
    if !mine.is_empty() {
        o.push_str(
            "live values each reader is sent alone (the fn reads `me`, so what it gives is that reader's own):\n",
        );
        for d in &mine {
            o.push_str(&format!("  {}:{}:{}: {}\n", d.file, d.line, d.col, d.msg));
        }
        o.push_str("  It runs again for every page that keeps it, after every write it reads. A value that is the same\n  for everyone (`server live fn messages(room)`, its rows filtered by a rule) is worked out once for all.\n");
    }
    match calls {
        Some(calls) if !calls.is_empty() => {
            o.push_str("measured in `mote dev`, for each call:\n");
            let wide = calls.iter().map(|c| c.shown().len()).max().unwrap_or(0);
            for c in calls {
                let advice = if c.dominated() {
                    format!("  messaging dominates: `main {}` keeps it on the page", c.shown())
                } else {
                    String::new()
                };
                o.push_str(&format!(
                    "  {:wide$}  {:>5} {}  work {:>9}  messaging {:>9}{advice}\n",
                    c.shown(),
                    c.calls,
                    if c.calls == 1 { "call " } else { "calls" },
                    ms(c.each()),
                    ms(c.messaging()),
                ));
            }
        }
        _ => o.push_str("measured: nothing yet. Run `mote dev` on this entry and use the page; then ask again.\n"),
    }
    o
}
