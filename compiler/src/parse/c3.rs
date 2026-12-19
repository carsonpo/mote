//! Work that is done later, and tests in the program: `job fn`, `server on
//! jobFailed`, `server at "03:00"`, `migrate "name"`, `test "name"` and the
//! lines only a test has (`expect`, `as`, `clock`, `run jobs`, `given`, `trusted`).
//!
//! Each is an `Item::Func` with a `thread` of its own (`crate::c3`), as the back
//! end's other blocks are. A test's lines are calls of names no program can
//! write (`expect$`, `as$`, …), which the checker and the emitter know.

use super::*;
use crate::c3::{AT, JOB, JOB_RUN, MIGRATE, ON_JOB, TEST};

impl Parser {
    fn c3_func(&self, name: String, thread: u8, every: Option<Expr>, body: Vec<Stmt>, pos: Pos) -> Item {
        Item::Func {
            name,
            params: Vec::new(),
            types: Vec::new(),
            muts: Vec::new(),
            ret: None,
            body,
            pure: true,
            thread,
            requires: None,
            every,
            newest: false,
            pos,
            guard: None,
        }
    }

    /// One of this file's items, if the line begins one: true when it was read.
    pub(super) fn c3_item(&mut self, b: &mut Body, kw: &str, pos: Pos) -> bool {
        let word = |p: &Parser, k: usize, w: &str| matches!(&p.at(k).t, T::Id(x) if x == w);
        match kw {
            // `job fn welcome(user: id) retries=5 timeout=60000 unique as me`
            "job" if word(self, 1, "fn") && matches!(self.at(2).t, T::Id(_)) => {
                self.bump();
                self.bump();
                let name = self.ident("a name");
                let (params, types) = self.typed_params();
                if self.eat_p(":") {
                    let msg = format!("`job fn {name}` gives nothing back: it runs later, and nobody is waiting");
                    let d = Diag::new(pos, "H140", &msg);
                    self.errs.push(d.fix("take the type away; what it finds out, it writes (a row, a notification)"));
                    self.ty();
                }
                let mut options: Vec<(String, Expr)> = Vec::new();
                let mut me = None;
                loop {
                    if (self.is_kw("retries") || self.is_kw("timeout")) && matches!(self.at(1).t, T::P("=")) {
                        let which = if self.is_kw("retries") { "retries" } else { "timeout" };
                        self.bump();
                        self.bump();
                        let value = match self.peek().clone() {
                            T::Num(n) => {
                                self.bump();
                                Expr::Num(n)
                            }
                            _ => {
                                let msg = format!("`{which}=` of a `job fn` is a number written out");
                                let d = Diag::new(self.pos(), "H140", &msg);
                                self.errs.push(d.fix("retries=5 (how many times it is tried again), timeout=300000 (milliseconds one run may take)"));
                                self.expr()
                            }
                        };
                        options.push((which.into(), value));
                    } else if self.is_kw("unique") {
                        self.bump();
                        options.push(("unique".into(), Expr::Bool(true)));
                    } else if self.is_kw("as") && word(self, 1, "me") {
                        self.bump();
                        self.bump();
                        me = Some("me".to_string());
                        options.push(("me".into(), Expr::Bool(true)));
                    } else {
                        break;
                    }
                }
                if !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                    let msg = "after a `job fn`'s parameters come only `retries=`, `timeout=`, `unique` and `as me`";
                    let d = Diag::new(self.pos(), "H140", msg);
                    self.errs.push(d.fix(
                        "job fn welcome(user: id) retries=5 timeout=60000, and what it does on the lines under it",
                    ));
                    while !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                        self.bump();
                    }
                }
                let body = self.block();
                // The name a caller writes queues it; the work itself is under a name no caller can write.
                b.items.push(Item::Func {
                    name: name.clone(),
                    params: params.clone(),
                    types: types.clone(),
                    muts: Vec::new(),
                    ret: None,
                    body: Vec::new(),
                    pure: true,
                    thread: JOB,
                    requires: me,
                    every: Some(Expr::Object(options)),
                    newest: false,
                    pos,
                    guard: None,
                });
                b.items.push(Item::Func {
                    name: format!("job${name}"),
                    params,
                    types,
                    muts: Vec::new(),
                    ret: None,
                    body,
                    pure: true,
                    thread: JOB_RUN,
                    requires: None,
                    every: None,
                    newest: false,
                    pos,
                    guard: None,
                });
                true
            }
            // `server on jobFailed(j)`: hears every job that was given up on.
            "server" if word(self, 1, "on") && word(self, 2, "jobFailed") && matches!(self.at(3).t, T::P("(")) => {
                for _ in 0..3 {
                    self.bump();
                }
                let (params, types) = self.typed_params();
                let types = types.into_iter().map(|t| t.or(Some(Ty::Name("FailedJob".into(), pos)))).collect();
                let body = self.block();
                b.items.push(Item::Func {
                    name: format!("onjob${}_{}", pos.0, pos.1),
                    params,
                    types,
                    muts: Vec::new(),
                    ret: None,
                    body,
                    pure: true,
                    thread: ON_JOB,
                    requires: None,
                    every: None,
                    newest: false,
                    pos,
                    guard: None,
                });
                true
            }
            // `server at "03:00"`, `server at "mon,thu 09:00" zone="America/New_York"`.
            "server" if word(self, 1, "at") && matches!(self.at(2).t, T::Str(_)) => {
                self.bump();
                self.bump();
                let spec = match self.bump().t {
                    T::Str(s) => s,
                    _ => String::new(),
                };
                let mut zone = String::new();
                if self.is_kw("zone") && matches!(self.at(1).t, T::P("=")) {
                    self.bump();
                    self.bump();
                    match self.bump().t {
                        T::Str(z) => zone = z,
                        _ => {
                            let d = Diag::new(pos, "H141", "`zone=` of a `server at` is a zone's name in quotes");
                            self.errs.push(d.fix("server at \"03:00\" zone=\"America/New_York\" (unsaid: UTC)"));
                        }
                    }
                }
                let body = self.block();
                let every = Some(Expr::Str(format!("{spec}|{zone}")));
                b.items.push(self.c3_func(format!("at${}_{}", pos.0, pos.1), AT, every, body, pos));
                true
            }
            // `migrate "name"` + a block: the back end's statements that run once per database.
            "migrate" if matches!(self.at(1).t, T::Str(_)) && matches!(self.at(2).t, T::Nl) => {
                self.bump();
                let name = match self.bump().t {
                    T::Str(s) => s,
                    _ => String::new(),
                };
                let body = self.block();
                let item =
                    self.c3_func(format!("migrate${}_{}", pos.0, pos.1), MIGRATE, Some(Expr::Str(name)), body, pos);
                b.items.push(item);
                true
            }
            // `test "what is so"` + a block: compiled only by `mote test`.
            // (`test "what is so" page`: of the page too, in a browser: `page.press(…)`.)
            "test"
                if matches!(self.at(1).t, T::Str(_))
                    && (matches!(self.at(2).t, T::Nl) || (word(self, 2, "page") && matches!(self.at(3).t, T::Nl))) =>
            {
                self.bump();
                let name = match self.bump().t {
                    T::Str(s) => s,
                    _ => String::new(),
                };
                let paged = self.eat_kw("page");
                self.testing += 1;
                let body = self.block();
                self.testing -= 1;
                // (`given env` is the whole test's, said before its back end starts: at its top, not in a block.)
                let mut nested = false;
                for s in &body {
                    if let Stmt::Expr(..) = s {
                        continue;
                    }
                    crate::ast::walk_stmts(std::slice::from_ref(s), &mut |e| {
                        nested |= matches!(e, Expr::Call(c, _) if matches!(&**c, Expr::Id(n, _) if n == "given$env"));
                    });
                }
                if nested {
                    let d = Diag::new(pos, "H167", "`given env` and `given secret` are the whole test's: its back end starts with them, so they stand among the test's own lines, not inside a block");
                    self.errs
                        .push(d.fix("write them at the top of the test: `given env \"USAGE_KEEP_DAYS\" is \"30\"`"));
                }
                let called = format!("{}${}_{}", if paged { crate::c3::PAGED } else { "test" }, pos.0, pos.1);
                let item = self.c3_func(called, TEST, Some(Expr::Str(name)), body, pos);
                b.items.push(item);
                true
            }
            _ => false,
        }
    }

    /// A line only a test has, as the call it stands for.
    pub(super) fn c3_stmt(&mut self, pos: Pos) -> Option<Stmt> {
        let call =
            |name: &str, args: Vec<Expr>| Stmt::Expr(Expr::Call(Box::new(Expr::Id(name.into(), pos)), args), pos);
        let spaced = self.at(1).sp;
        // `expect a == b`, `expect f(x) fails`, `expect f(x) fails "why"`, `expect f(x) fails kind "refused"`.
        // (`expect (a + b) == c` too: with a space before it, a bracket begins what is expected.)
        if self.is_kw("expect") && spaced && !matches!(self.at(1).t, T::Nl | T::P("=") | T::P(".")) {
            self.bump();
            let e = self.expr();
            let out = if self.eat_kw("fails") {
                let mut words = Expr::None;
                let mut kind = Expr::None;
                loop {
                    if self.is_kw("kind") && matches!(self.at(1).t, T::Str(_)) {
                        self.bump();
                        kind = self.expr();
                    } else if matches!(self.peek(), T::Str(_) | T::Tpl(_)) {
                        words = self.expr();
                    } else {
                        break;
                    }
                }
                call("fails$", vec![e, words, kind])
            } else {
                call("expect$", vec![e])
            };
            self.end_stmt();
            return Some(out);
        }
        // `as "ada@example.com"`, `as none`.
        if self.is_kw("as") && spaced && matches!(self.at(1).t, T::Str(_) | T::Tpl(_) | T::Id(_) | T::Num(_)) {
            self.bump();
            let who = self.expr();
            self.end_stmt();
            return Some(call("as$", vec![who]));
        }
        // `clock "2026-03-01T09:00"`, `clock "2026-03-01T09:00" "Europe/Paris"`, `clock +1 day`, `clock +90 minutes`.
        if self.is_kw("clock")
            && spaced
            && matches!(self.at(1).t, T::Str(_) | T::Tpl(_) | T::Id(_) | T::Num(_) | T::P("+"))
        {
            self.bump();
            if self.eat_p("+") {
                let n = match self.bump().t {
                    T::Num(n) => n,
                    _ => {
                        self.err("H143", "`clock +` takes a number and a unit: `clock +1 day`, `clock +90 minutes`");
                        "0".into()
                    }
                };
                let unit = match self.peek().clone() {
                    T::Id(u) => {
                        self.bump();
                        u
                    }
                    _ => "ms".into(),
                };
                self.end_stmt();
                return Some(call("clock$", vec![Expr::Num(n), Expr::Str(unit)]));
            }
            let at = self.expr();
            let zone = if matches!(self.peek(), T::Str(_)) { self.expr() } else { Expr::None };
            self.end_stmt();
            return Some(call("clock$", vec![at, zone]));
        }
        // `run jobs`: every job that is due now is run.
        if self.is_kw("run")
            && spaced
            && matches!(&self.at(1).t, T::Id(k) if k == "jobs")
            && matches!(self.at(2).t, T::Nl | T::Eof | T::Dedent)
        {
            self.bump();
            self.bump();
            self.end_stmt();
            return Some(call("run$jobs", Vec::new()));
        }
        // `given env "USAGE_KEEP_DAYS" is "30"`, `given secret "PAY_KEY" is "sk-test"`: a setting the
        // test's back end starts with.
        if self.is_kw("given")
            && spaced
            && matches!(&self.at(1).t, T::Id(w) if w == "env" || w == "secret")
            && matches!(self.at(2).t, T::Str(_))
        {
            self.bump();
            let what = self.ident("env or secret");
            let key = self.expr();
            if !self.eat_kw("is") {
                self.err(
                    "H167",
                    "`given env` says what a setting is in this test: `given env \"USAGE_KEEP_DAYS\" is \"30\"`",
                );
            }
            let value = self.expr();
            self.end_stmt();
            return Some(call("given$env", vec![Expr::Str(what), key, value]));
        }
        // `given net "https://mail.example/*" answers {status: 200, json: {ok: true}}`.
        if self.is_kw("given") && spaced && matches!(self.at(1).t, T::Id(_)) && matches!(self.at(2).t, T::Str(_)) {
            self.bump();
            let what = self.ident("net or proc");
            let glob = self.expr();
            if !self.eat_kw("answers") {
                self.err("H143", "`given` says what a request is answered: `given net \"https://mail.example/*\" answers {status: 200, json: {ok: true}}`");
            }
            let answer = self.expr();
            self.end_stmt();
            return Some(call("given$", vec![Expr::Str(what), glob, answer]));
        }
        // `trusted` + a block: its lines are the back end's own, past the rules.
        if self.is_kw("trusted") && matches!(self.at(1).t, T::Nl) {
            self.bump();
            let body = self.block();
            let mark = Expr::Call(Box::new(Expr::Id("trusted$".into(), pos)), Vec::new());
            return Some(Stmt::If(mark, body, None));
        }
        None
    }
}
