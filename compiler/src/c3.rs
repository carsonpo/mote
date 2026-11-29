//! Later, durably, and tested: what the compiler knows of `job fn`, `server on
//! jobFailed`, `server at`, `migrate` and `test` (parsed in `parse/c3.rs`).
//!
//! Each is an `Item::Func` told apart by its `thread`:

use crate::ast::*;
use crate::diag::Diag;
use std::collections::{HashMap, HashSet};

/// `job fn name(…)`: the name a caller writes. Calling it queues the job. It has no body
/// of its own; its `every` is the record of its options (`retries`, `timeout`, `unique`, `me`).
pub const JOB: u8 = 20;
/// The work of a `job fn`, named `job$name`: what a worker runs.
pub const JOB_RUN: u8 = 21;
/// `server on jobFailed(j)`.
pub const ON_JOB: u8 = 22;
/// `test "name"`: its `every` is the name. Compiled only by `mote test`.
pub const TEST: u8 = 23;
/// How the fn of a `test "name" page` is called (`testpage$L_C`): a test that has a browser too.
pub const PAGED: &str = "testpage";
/// What a module `mote test` made says first when a test of the page is in it.
pub const PAGE_MARK: &str = "const TPAGE=1;";
/// Whether a test's fn is a test of the page.
pub fn paged(name: &str) -> bool {
    name.starts_with("testpage$")
}
/// `server at "03:00" zone="…"`: its `every` is `"<spec>|<zone>"`.
pub const AT: u8 = 24;
/// `migrate "name"`: its `every` is the name.
pub const MIGRATE: u8 = 25;

/// The names of the program's `job fn`s.
pub fn jobs(body: &Body) -> HashSet<String> {
    body.items
        .iter()
        .filter_map(|it| match it {
            Item::Func { name, thread: JOB, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The program without its `test` blocks: what `build`, `dev` and `check` make.
pub fn without_tests(body: &mut Body) {
    body.items.retain(|it| !matches!(it, Item::Func { thread: TEST, .. }));
}

/// `"mon,thu 09:00"` as (the weekdays, 0 Sunday to 6; none: every day), the hour and the minute.
pub fn at_spec(spec: &str) -> Result<(Vec<u8>, u8, u8), String> {
    let words: Vec<&str> = spec.split_whitespace().collect();
    let (days, clock) = match words.as_slice() {
        [clock] => ("", *clock),
        [days, clock] => (*days, *clock),
        _ => return Err("it is a time of day, with the days before it if not every day".into()),
    };
    let mut out = Vec::new();
    for day in days.split(',').filter(|d| !d.is_empty()) {
        let names = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
        match names.iter().position(|n| *n == day.to_lowercase()) {
            Some(i) if !out.contains(&(i as u8)) => out.push(i as u8),
            Some(_) => {}
            None => return Err(format!("`{day}` is not a day: there are sun, mon, tue, wed, thu, fri, sat")),
        }
    }
    let Some((h, m)) = clock.split_once(':') else { return Err(format!("`{clock}` is not a time of day")) };
    let two = |t: &str, most: u8| match t.parse::<u8>() {
        Ok(n) if t.len() == 2 && n <= most => Some(n),
        _ => None,
    };
    match (two(h, 23), two(m, 59)) {
        (Some(h), Some(m)) => Ok((out, h, m)),
        _ => Err(format!("`{clock}` is not a time of day: two digits, a colon, two digits, from 00:00 to 23:59")),
    }
}

/// What may not be written twice, and what a declaration here must say: the checks that need
/// only the tree. (`migrate` and `test` names are a program's own; two of one name are refused.)
pub fn check(body: &Body, errs: &mut Vec<Diag>) {
    let mut seen: HashMap<(u8, String), Pos> = HashMap::new();
    for it in &body.items {
        let Item::Func { thread, every, pos, .. } = it else { continue };
        match *thread {
            AT => {
                let Some(Expr::Str(s)) = every else { continue };
                let (spec, zone) = s.split_once('|').unwrap_or((s, ""));
                if let Err(why) = at_spec(spec) {
                    let msg = format!("`server at \"{spec}\"`: {why}");
                    let fix = "server at \"03:00\", server at \"mon 09:00\", server at \"mon,thu 18:30\" zone=\"America/New_York\"";
                    errs.push(Diag::new(*pos, "H141", &msg).fix(fix));
                }
                let known = zone.is_empty()
                    || zone == "UTC"
                    || (zone.contains('/') && zone.chars().all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c)));
                if !known {
                    let msg = format!("`zone=\"{zone}\"` is not a zone's name");
                    errs.push(
                        Diag::new(*pos, "H141", &msg)
                            .fix("a name like \"Europe/Paris\" or \"America/New_York\"; unsaid, it is UTC"),
                    );
                }
            }
            MIGRATE | TEST => {
                let Some(Expr::Str(s)) = every else { continue };
                let what = if *thread == TEST { "test" } else { "migrate" };
                if s.trim().is_empty() {
                    let msg = format!("a `{what}` has a name");
                    errs.push(Diag::new(*pos, if *thread == TEST { "H143" } else { "H145" }, &msg));
                }
                if let Some(first) = seen.insert((*thread, s.clone()), *pos) {
                    let line = first.0 % crate::parse::FILE_LINES;
                    let msg = format!("`{what} \"{s}\"` is written twice (the other is at line {line})");
                    let fix = if *thread == TEST {
                        "give each test a name of its own: it is how a failure is told, and how `mote test app.mote <words>` picks one"
                    } else {
                        "a migration's name is how a database knows it has been run: give each its own, and never change one that has run"
                    };
                    errs.push(Diag::new(*pos, if *thread == TEST { "H143" } else { "H145" }, &msg).fix(fix));
                }
            }
            _ => {}
        }
    }
}
