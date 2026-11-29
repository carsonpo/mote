//! Usage: what people do in a program, handed to the program's own code.
//!
//! The runtime already sees a screen shown, an action run, a call answered, a sign-in, a
//! job's run. With `app "Shop" usage=on` and a `server on usage(batch)` block somewhere in
//! the program (an extension's, by habit: `use "pkg:usage/usage.mote"`), those are gathered
//! and handed to the block a few seconds' worth at a time, with what the program's own
//! `track("checkout", {plan})` lines add. Without both, nothing is gathered and nothing of
//! this is written into the page or the back end: a `track(…)` line is then nothing at all.
//!
//! What is written when it is on (`runtime/page/usage.mote`, `runtime/server/usage.mote`):
//! in the page, each action goes through `UGA`, each route says it is shown with `UGS`, and
//! `UG(…)` starts the gathering; on the back end the table of calls is wrapped by `UGW`,
//! the jobs by `UGJ`, the door a page posts to is `...UGD()`, each block is told with `UGH`,
//! and the handing over is one more `server every`.

use crate::ast::*;
use crate::diag::Diag;

/// `server on usage(batch)`.
pub const ON_USAGE: u8 = 26;

/// What `app` says of usage.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Usage {
    /// 0: off (unsaid). 1: `usage=on`. 2: `usage="signed in"`: only people who are signed in.
    pub mode: u8,
    /// `dnt=ignore`: a browser that asks not to be tracked is counted all the same.
    pub dnt: bool,
    /// `visitors=kept`: someone signed out is the same visitor the next time they come.
    pub kept: bool,
    /// `paths=full`: a screen's address is sent as it is; unsaid, with its `:name` parts and
    /// whatever looks like an id put back as names (`/job/:id`).
    pub full: bool,
    /// 0: `geo=off`. 1: `geo=country` (unsaid). 2: `geo=city`: a region and a city as well, where
    /// a proxy in front says them (`MOTE_GEO_REGION_HEADER`, `MOTE_GEO_CITY_HEADER`).
    pub geo: u8,
    /// How the page's load is measured (Web Vitals): 1 in `vitals` page loads; 0: `vitals=off`.
    pub vitals: u32,
    /// `autocapture=on`: the page notes presses on its controls, fields changed (never what
    /// they hold), rage clicks and dead clicks, with no line written for them.
    pub auto: bool,
}

impl Default for Usage {
    fn default() -> Self {
        Usage { mode: 0, dnt: false, kept: false, full: false, geo: 1, vitals: 10, auto: false }
    }
}

impl Usage {
    pub fn on(&self) -> bool {
        self.mode != 0
    }
}

const FIX: &str = "usage=on (everyone), usage=\"signed in\" (only people who are signed in), usage=off (unsaid: off)";

/// The `app` line's `usage`, `dnt`, `visitors`, `paths`, `geo`, `vitals` and `autocapture`. True when `name` is one of them.
pub fn setting(a: &Attr, u: &mut Usage, errs: &mut Vec<Diag>) -> bool {
    let word = match &a.val {
        Expr::Id(s, _) | Expr::Str(s) => Some(s.as_str()),
        _ => None,
    };
    match a.name.as_str() {
        "usage" => match word {
            Some("on") => u.mode = 1,
            Some("signed in") | Some("signedIn") => u.mode = 2,
            Some("off") => u.mode = 0,
            _ => errs.push(Diag::new(a.pos, "H150", "`usage` is on, \"signed in\" or off").fix(FIX)),
        },
        "dnt" => match word {
            Some("ignore") => u.dnt = true,
            Some("respect") => u.dnt = false,
            _ => errs.push(Diag::new(a.pos, "H150", "`dnt` is respect or ignore").fix(
                "dnt=ignore: a browser that asks not to be tracked (Do Not Track, Global Privacy Control) is counted all the same; unsaid, its page sends nothing",
            )),
        },
        "visitors" => match word {
            Some("kept") => u.kept = true,
            Some("session") => u.kept = false,
            _ => errs.push(Diag::new(a.pos, "H150", "`visitors` is session or kept").fix(
                "visitors=kept: someone signed out is the same visitor when they come back (a random id kept for a year); unsaid, until the browser is closed",
            )),
        },
        "paths" => match word {
            Some("full") => u.full = true,
            Some("named") => u.full = false,
            _ => errs.push(Diag::new(a.pos, "H150", "`paths` is named or full").fix(
                "paths=full: a screen's address is kept as it is (`/job/42`), which can carry an id or an address; unsaid (paths=named), `/job/:id`",
            )),
        },
        "geo" => match word {
            Some("off") => u.geo = 0,
            Some("country") => u.geo = 1,
            Some("city") => u.geo = 2,
            _ => errs.push(Diag::new(a.pos, "H150", "`geo` is country, city or off").fix(
                "geo=country (unsaid): the country, from a proxy's header, a file of addresses, or the browser's time zone; geo=city: a region and a city too, where a proxy in front says them; geo=off: nothing of where",
            )),
        },
        "vitals" => match (&a.val, word) {
            (Expr::Num(n), _) if n.parse::<u32>().is_ok_and(|v| (1..=1000).contains(&v)) => u.vitals = n.parse().unwrap_or(10),
            (_, Some("off")) => u.vitals = 0,
            (_, Some("all")) => u.vitals = 1,
            _ => errs.push(Diag::new(a.pos, "H150", "`vitals` is how many page loads of each one is measured: 1 to 1000, all or off").fix(
                "vitals=10 (unsaid): one page load in ten says how fast it was (LCP, CLS, INP, TTFB); vitals=all: every one; vitals=off: none",
            )),
        },
        "autocapture" => match word {
            Some("on") => u.auto = true,
            Some("off") => u.auto = false,
            _ => errs.push(Diag::new(a.pos, "H215", "`autocapture` is on or off").fix(
                "autocapture=on: presses on controls, fields changed (never their values), rage clicks and dead clicks are noted with no line written for them; unsaid (off), only what usage notes already",
            )),
        },
        _ => return false,
    }
    true
}

/// What the program says of usage, and what is wrong with how it says it.
pub fn of(body: &Body) -> (Usage, Vec<Diag>) {
    let mut u = Usage::default();
    let mut errs = Vec::new();
    let mut said = None;
    for it in &body.items {
        if let Item::App { attrs, .. } = it {
            for a in attrs {
                if setting(a, &mut u, &mut errs) && a.name == "usage" {
                    said = Some(a.pos);
                }
            }
        }
    }
    let hears = body.items.iter().any(|it| matches!(it, Item::Func { thread: ON_USAGE, .. }));
    if let (true, false, Some(pos)) = (u.on(), hears, said) {
        errs.push(
            Diag::new(pos, "H151", "`usage` is on, and nothing in the program takes what is gathered: there is no `server on usage(batch)` block")
                .fix("take the usage extension: `use \"pkg:usage/usage.mote\"` (and `usage = \"<where Mote is>/extensions/usage\"` under [packages] in mote.toml), or write a block of your own: `server on usage(batch)` + lines"),
        );
    }
    // (A block with usage off is no error: an extension may be taken before usage is turned on.)
    if !hears {
        u.mode = 0;
    }
    // (With usage off, autocapture is nothing: there is nothing for it to be part of.)
    if !u.on() {
        u.auto = false;
    }
    (u, errs)
}

/// A name of a `track` call, or of one of its properties: a letter, then letters, digits,
/// `_`, `.`, `-`, `:` or spaces, 64 at most. (The runtime checks the same of a name that is worked out.)
pub fn name_ok(s: &str) -> bool {
    let mut cs = s.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_alphabetic())
        && s.len() <= 64
        && cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | ':' | ' '))
        && !s.ends_with(' ')
}
