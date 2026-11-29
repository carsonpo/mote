//! What the checker knows of `job fn`, `jobs.…`, `server on jobFailed` and the lines of a
//! `test` (`crate::c3`, `parse/c3.rs`).

use super::*;

/// What the checker carries for these: the program's `job fn`s by name, whether a `test` is
/// being checked, and whether the value being read stands in an `expect` (where a call that
/// can fail needs no `?`: its failure fails the test).
#[derive(Clone, Default)]
pub struct Facts {
    pub jobs: std::rc::Rc<std::collections::HashSet<String>>,
    pub testing: bool,
    /// In a `test "…" page`: `page` is the browser the test has.
    pub paged: bool,
    pub expecting: u32,
}

/// A job as `jobs.list`, `queued(…)` and `server on jobFailed` give it.
pub fn job_row() -> Type {
    Y::Rec(vec![
        ("id".into(), Y::Str),
        ("name".into(), Y::Str),
        ("args".into(), Y::Array(Box::new(Y::Unknown))),
        ("state".into(), Y::Str),
        ("due".into(), Y::Num),
        ("tries".into(), Y::Num),
        ("words".into(), Y::Str),
        ("kind".into(), Y::Str),
        ("at".into(), Y::Num),
    ])
}

const UNITS: &[&str] =
    &["ms", "second", "seconds", "minute", "minutes", "hour", "hours", "day", "days", "week", "weeks"];

impl Checker {
    fn is_job(&self, n: &str) -> bool {
        self.c3.jobs.contains(n) && matches!(self.lookup(n).map(|v| &v.declared), Some(Y::Fn(..)))
    }

    /// A `job fn`'s parameters: each is kept as JSON until the job runs.
    pub(super) fn c3_job(&mut self, name: &str, params: &[String], types: &[Option<Ty>], pos: Pos) {
        for (p, t) in params.iter().zip(types) {
            let Some(t) = t else { continue };
            let handle = match t {
                Ty::Name(n, _) if !self.shapes.contains_key(n) => {
                    ["folder", "child", "stream", "request"].into_iter().find(|h| h == n)
                }
                _ => None,
            };
            let t = self.resolve(t);
            if self.holds_bytes(&t, &mut Vec::new()) {
                let msg =
                    format!("`job fn {name}`: `{p}` holds bytes, and a job's arguments are kept as JSON until it runs");
                let fix =
                    "keep the bytes first (`files.keep(data, name)`, or a row) and pass the file's id or the row's";
                self.err(pos, "H140", &msg, Some(fix));
            } else if let Some(h) = handle {
                let msg = format!("`job fn {name}`: `{p}` is a `{h}`, which does not outlive the call that made it");
                self.err(pos, "H140", &msg, Some("pass what names it (a path, an id), and make the handle in the job"));
            }
        }
    }

    /// `page.<m>(…)` in a test: what the browser is asked, and what it gives.
    fn c3_page(&mut self, p: Pos, m: &str, args: &[Expr]) -> Type {
        if !self.c3.paged {
            self.each(args);
            let msg = "`page` is the browser of a test of the page, and this test has none";
            self.err(p, "H336", msg, Some("say so on its first line: `test \"a thing is added\" page`"));
            return Y::Unknown;
        }
        // What each takes: `t` a thing on the page (its number, its name, its words, or {name, text, nth, within}),
        // `s` words, `n` a number, `b` a yes or no, `o` options; after `|`, what need not be said.
        let (takes, gives) = match m {
            "open" | "go" => ("s|o", Y::Str),
            "reload" | "back" => ("|o", Y::Str),
            "read" => ("|o", Y::Str),
            "changed" | "path" | "title" => ("", Y::Str),
            "has" => ("s", Y::Bool),
            "see" => ("s|o", Y::Str),
            "press" | "tap" | "hover" => ("t|o", Y::Str),
            "type" => ("ts|o", Y::Str),
            "key" => ("s|to", Y::Str),
            "check" => ("tb|o", Y::Str),
            "pick" => ("tt|o", Y::Str),
            "hold" => ("t|no", Y::Str),
            "swipe" | "drag" | "scroll" => ("tt|o", Y::Str),
            "pinch" => ("t|no", Y::Str),
            "size" => ("nn|o", Y::Str),
            "scheme" => ("s", Y::Str),
            "shot" => ("s", Y::Str),
            "eval" => ("s", Y::Unknown),
            "errors" => ("", Y::Array(Box::new(Y::Str))),
            _ => {
                self.each(args);
                let fix = "page has open(path), go(path), reload(), back(), read(), changed(), has(words), see(words), path(), title(), press(t), tap(t), hover(t), type(t, text), key(chord), check(t, on), pick(t, option), hold(t, ms), swipe(t, way), drag(t, onto), pinch(t, scale), scroll(t, to), size(w, h), scheme(\"dark\"), shot(file), eval(js), errors()";
                self.err(p, "H063", &format!("page has no `{m}`"), Some(fix));
                return Y::Unknown;
            }
        };
        let (must, may) = takes.split_once('|').unwrap_or((takes, ""));
        if args.len() < must.len() || args.len() > must.len() + may.len() {
            let n = must.len();
            let msg = format!(
                "`page.{m}` takes {n} value{}{}",
                if n == 1 { "" } else { "s" },
                if may.is_empty() { "" } else { ", and may take more" }
            );
            self.err(p, "H064", &msg, None);
        }
        for (a, kind) in args.iter().zip(must.chars().chain(may.chars())) {
            match kind {
                's' => self.fit(a, &Y::Str, &format!("what `page.{m}` takes")),
                'n' => self.fit(a, &Y::Num, &format!("what `page.{m}` takes")),
                'b' => self.fit(a, &Y::Bool, &format!("what `page.{m}` takes")),
                _ => self.infer(a, None),
            };
        }
        for a in args.iter().skip(must.len() + may.len()) {
            self.infer(a, None);
        }
        gives
    }

    /// A call that is one of these, and its type; `None` for any other call.
    pub(super) fn c3_call(&mut self, e: &Expr, callee: &Expr, args: &[Expr]) -> Option<Type> {
        let p = self.at(e);
        match callee {
            Expr::Id(n, _) if self.lookup(n).is_none() => {
                match n.as_str() {
                    "expect$" => {
                        self.c3.expecting += 1;
                        let t = args.first().map(|a| self.infer(a, Some(&Y::Bool))).unwrap_or(Y::Unknown);
                        self.c3.expecting -= 1;
                        if !matches!(t, Y::Bool | Y::Unknown) {
                            let msg = "`expect` takes what is to be true: a comparison, or a yes or no";
                            self.err(p, "H143", msg, Some("expect Message.count({channel: c.id}) == 1; for a call that is to fail: expect post(…) fails \"why\""));
                        }
                        Some(Y::None)
                    }
                    "fails$" => {
                        if let Some(a) = args.first() {
                            let t = self.infer_raw(a, None);
                            if !matches!(t, Y::Fail(_) | Y::Unknown) {
                                let msg = "`expect … fails` takes a call that can fail, and this cannot";
                                self.err(p, "H143", msg, Some("expect Message.add({…}) fails \"you are muted here\", or expect what it gives: expect f(x) == 1"));
                            }
                        }
                        for (a, what) in
                            args.iter().skip(1).zip(["the words a failure is to have", "the kind a failure is to have"])
                        {
                            if !matches!(a, Expr::None) {
                                self.fit(a, &Y::Str, what);
                            }
                        }
                        Some(Y::None)
                    }
                    "as$" => {
                        if let Some(a) = args.first().filter(|a| !matches!(a, Expr::None)) {
                            self.fit(a, &Y::Str, "who a test's lines are run as (an email)");
                        }
                        Some(Y::None)
                    }
                    "clock$" => {
                        match args {
                            [Expr::Num(_), Expr::Str(unit)] => {
                                if !UNITS.contains(&unit.as_str()) {
                                    let msg = format!("`clock +… {unit}`: `{unit}` is not a span of time");
                                    self.err(
                                        p,
                                        "H143",
                                        &msg,
                                        Some("clock +500 ms, +30 seconds, +90 minutes, +2 hours, +1 day, +1 week"),
                                    );
                                }
                            }
                            [at, zone] => {
                                self.fit(at, &Y::Str, "what a test's clock is set to");
                                if !matches!(zone, Expr::None) {
                                    self.fit(zone, &Y::Str, "the zone a test's clock is read in");
                                }
                            }
                            _ => {}
                        }
                        Some(Y::None)
                    }
                    "run$jobs" => Some(Y::None),
                    // `given env "KEY" is "value"`: both written out (they are read before the test runs).
                    "given$env" => {
                        if !matches!(args.get(2), Some(Expr::Str(_)))
                            || !matches!(args.get(1), Some(Expr::Str(k)) if !k.is_empty())
                        {
                            let msg = "`given env` names a setting and its value, both written out: the test's back end starts with them, before any of its lines";
                            self.err(p, "H167", msg, Some("`given env \"USAGE_KEEP_DAYS\" is \"30\"`; for a secret, `given secret \"PAY_KEY\" is \"sk-test\"`"));
                        }
                        Some(Y::None)
                    }
                    "trusted$" => Some(Y::Bool),
                    "given$" => {
                        let what = match args.first() {
                            Some(Expr::Str(w)) => w.as_str(),
                            _ => "",
                        };
                        if what != "net" && what != "proc" && what != "dns" {
                            let msg = format!("`given {what}`: a test stands in for `net`, `proc` and `dns`");
                            self.err(p, "H143", &msg, Some("given net \"https://mail.example/*\" answers {status: 200, json: {ok: true}}; given proc \"git *\" answers {code: 0, out: \"\"}; given dns \"example.com TXT\" answers {records: [\"v=spf1 -all\"]}"));
                        }
                        if let Some(a) = args.get(1) {
                            self.fit(a, &Y::Str, "what a `given` matches (`*` stands for anything)");
                        }
                        if let Some(a) = args.get(2) {
                            let answer = if what == "dns" {
                                Y::Rec(vec![
                                    ("records".into(), Y::Opt(Box::new(Y::Unknown))),
                                    ("kind".into(), opt(Y::Str)),
                                    ("words".into(), opt(Y::Str)),
                                ])
                            } else if what == "proc" {
                                Y::Rec(vec![
                                    ("code".into(), opt(Y::Num)),
                                    ("out".into(), opt(Y::Str)),
                                    ("err".into(), opt(Y::Str)),
                                ])
                            } else {
                                Y::Rec(vec![
                                    ("status".into(), opt(Y::Num)),
                                    ("json".into(), Y::Opt(Box::new(Y::Unknown))),
                                    ("text".into(), opt(Y::Str)),
                                    ("headers".into(), Y::Opt(Box::new(Y::Unknown))),
                                ])
                            };
                            self.fit(a, &answer, "what a `given` answers");
                        }
                        Some(Y::None)
                    }
                    "queued" if self.c3.testing => {
                        match args {
                            [Expr::Id(job, _)] if self.is_job(job) => {}
                            [] => {}
                            _ => {
                                let msg = "`queued` takes a `job fn`'s name: the jobs of that name that are waiting";
                                self.err(
                                    p,
                                    "H143",
                                    msg,
                                    Some("expect queued(welcome).length == 1; `queued()` is every job that is waiting"),
                                );
                            }
                        }
                        Some(Y::Array(Box::new(job_row())))
                    }
                    "sent" if self.c3.testing => {
                        let what = match args {
                            [Expr::Id(w, _)] => w.as_str(),
                            _ => "",
                        };
                        let json = Y::Unknown;
                        let row = match what {
                            "net" => vec![
                                ("method".into(), Y::Str),
                                ("url".into(), Y::Str),
                                ("headers".into(), json.clone()),
                                ("body".into(), json.clone()),
                                ("text".into(), Y::Str),
                            ],
                            "notify" => vec![
                                ("to".into(), Y::Str),
                                ("title".into(), Y::Str),
                                ("body".into(), Y::Str),
                                ("url".into(), Y::Str),
                                ("data".into(), json.clone()),
                            ],
                            "emit" => vec![
                                ("name".into(), Y::Str),
                                ("value".into(), json.clone()),
                                ("to".into(), opt(Y::Str)),
                            ],
                            "proc" => vec![("cmd".into(), Y::Array(Box::new(Y::Str)))],
                            "dns" => vec![("name".into(), Y::Str), ("kind".into(), Y::Str)],
                            _ => {
                                let msg = "`sent` takes what was sent through: net, notify, emit, proc or dns";
                                self.err(p, "H143", msg, Some("expect sent(net).length == 1 && sent(net)[0].url.startsWith(\"https://mail.\")"));
                                Vec::new()
                            }
                        };
                        Some(Y::Array(Box::new(Y::Rec(row))))
                    }
                    _ => None,
                }
            }
            // A `job fn` called by its name: the page cannot (the rest is a call like any other).
            Expr::Id(n, _) if self.is_job(n) => {
                self.c3_job_place(n, p);
                None
            }
            Expr::Member(o, m, _) => match &**o {
                // `welcome.at(when, user)`, `welcome.in(60000, user)`: queued for a moment to come.
                Expr::Id(n, _) if self.is_job(n) => {
                    self.c3_job_place(n, p);
                    let pt = match self.lookup(n).map(|v| v.declared.clone()) {
                        Some(Y::Fn(pt, _)) => pt,
                        _ => Vec::new(),
                    };
                    if m != "at" && m != "in" {
                        self.each(args);
                        let msg = format!("a `job fn` has no `{m}`");
                        let fix = format!("`{n}(…)` queues it for now, `{n}.at(when, …)` for a moment (a time), `{n}.in(ms, …)` for that long from now");
                        self.err(p, "H140", &msg, Some(&fix));
                        return Some(Y::Str);
                    }
                    let what = if m == "at" {
                        "when the job is due (a time)"
                    } else {
                        "how long until the job is due, in milliseconds,"
                    };
                    match args.first() {
                        Some(a) => {
                            self.fit(a, &Y::Num, what);
                        }
                        None => {
                            let msg = format!("`{n}.{m}` takes {what} and then what `{n}` takes");
                            self.err(p, "H064", &msg, None);
                        }
                    }
                    let rest = args.get(1..).unwrap_or(&[]);
                    if rest.len() > pt.len() {
                        let msg = format!(
                            "`{n}` takes {} value{}, and after the first this gives {}",
                            pt.len(),
                            if pt.len() == 1 { "" } else { "s" },
                            rest.len()
                        );
                        self.err(p, "H064", &msg, None);
                    }
                    for (i, a) in rest.iter().enumerate() {
                        match pt.get(i) {
                            Some(t) => {
                                self.fit(a, t, &format!("what `{n}` takes"));
                            }
                            None => {
                                self.infer(a, None);
                            }
                        }
                    }
                    Some(Y::Str)
                }
                // `page.press("Add")`, in a test of the page: the browser the test has.
                Expr::Id(ns, _) if ns == "page" && self.c3.testing && self.lookup(ns).is_none() => {
                    Some(self.c3_page(p, m, args))
                }
                Expr::Id(ns, _) if ns == "jobs" && self.lookup(ns).is_none() => {
                    if !self.server {
                        self.each(args);
                        let msg = "`jobs` is the back end's: a page cannot list, cancel or retry a job";
                        self.err(
                            p,
                            "H142",
                            msg,
                            Some("call it in a `server fn` with a `requires`, and return what the page may know"),
                        );
                        return Some(Y::Unknown);
                    }
                    match m.as_str() {
                        "list" => {
                            if let Some(a) = args.first() {
                                self.fit(
                                    a,
                                    &Y::Rec(vec![("name".into(), opt(Y::Str)), ("state".into(), opt(Y::Str))]),
                                    "which jobs `jobs.list` gives",
                                );
                            }
                            Some(Y::Fail(Box::new(Y::Array(Box::new(job_row())))))
                        }
                        "cancel" | "retry" => {
                            match args {
                                [a] => {
                                    self.fit(a, &Y::Str, "a job's id");
                                }
                                _ => {
                                    self.each(args);
                                    self.err(p, "H064", &format!("`jobs.{m}` takes a job's id"), None);
                                }
                            }
                            Some(Y::Fail(Box::new(Y::Bool)))
                        }
                        _ => {
                            self.each(args);
                            let fix = "jobs has list({name, state}), cancel(id), retry(id)";
                            self.err(p, "H063", &format!("jobs has no `{m}`"), Some(fix));
                            Some(Y::Unknown)
                        }
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// A `job fn` is queued by the back end's own code.
    fn c3_job_place(&mut self, n: &str, p: Pos) {
        if !self.server {
            let msg = format!("`{n}` is a `job fn`: the back end queues it, and a page cannot");
            let fix = format!("queue it in a `server fn` the page may call, which says who may: `server fn ask(…) requires signedIn` with `{n}(…)` in it");
            self.err(p, "H142", &msg, Some(&fix));
        }
    }
}
