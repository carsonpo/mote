//! What is written for `job fn`, `jobs.…` and the lines of a `test` (`crate::c3`).
//!
//! A `job fn welcome(user: id)` is two fns on the back end: `$welcome`, which a caller's
//! `welcome(id)` reaches and which queues the job (`JOBQ`, runtime/server/jobs.mote), and
//! `$job$welcome`, its work, which a worker runs. A `test` is a fn the harness runs
//! (runtime/server/test.mote); in it, a call of a `server fn` and an operation of a model go
//! through the door a page's would (`TCALL`), unless they stand in a `trusted` block.

use super::*;

/// What the emitter carries for these.
#[derive(Default)]
pub struct State {
    /// The program's `job fn`s.
    pub jobs: HashSet<String>,
    /// The `server fn`s a page may call: in a test, a call of one goes through the door.
    pub callable: HashSet<String>,
    /// `mote test` is building: the `test` blocks are written, and the harness stands in for the listener.
    pub test: bool,
    /// Inside a `test`, outside any `trusted` block: calls go through the door, as a page's.
    pub door: bool,
    /// Each line of the sources that holds an `expect`, by its position's line: what a failure prints.
    pub lines: HashMap<u32, String>,
    /// A `test` is being written: each of its lines says which it is as it begins (`TLN`).
    in_test: bool,
    /// The statement about to be written has had its line said already.
    said: bool,
}

impl Gen {
    fn c3_is_job(&self, n: &str) -> bool {
        self.c3.jobs.contains(n) && matches!(self.lookup(n), Some(K::Func))
    }

    /// Where a line of a test is, and what it says: the first two arguments of what it calls.
    fn c3_line(&self) -> String {
        let line = self.pos.0;
        let text = self.c3.lines.get(&line).cloned().unwrap_or_default();
        format!("{},{}", line % crate::parse::FILE_LINES, json_str(text.trim()))
    }

    /// A `job fn`'s name, as the fn that queues it. True when `it` was written here.
    pub(super) fn c3_item(&mut self, it: &Item, out: &mut String) -> bool {
        match it {
            Item::Func { name, params, thread: crate::c3::JOB, .. } if self.server_mode => {
                self.u("JOB");
                self.u("CLK");
                let ps: Vec<String> = params.iter().map(|p| format!("${p}")).collect();
                let ps = ps.join(",");
                let q = json_str(name);
                out.push_str(&format!(
                    "async function ${name}({ps}){{return JOBQ({q},[{ps}])}}${name}.at=(w,...a)=>JOBQ({q},a,w);${name}.in=(m,...a)=>JOBQ({q},a,NOW()+m);"
                ));
                true
            }
            // (A test is in no build but `mote test`'s.)
            Item::Func { thread: crate::c3::TEST, .. } if !self.c3.test || !self.server_mode => true,
            _ => false,
        }
    }

    /// The body of a fn is about to be written, and has been: a `test`'s lines are a test's.
    pub(super) fn c3_body(&mut self, thread: u8, begins: bool) {
        if thread == crate::c3::TEST {
            (self.c3.door, self.c3.in_test) = (begins, begins);
        }
    }

    /// `trusted` + a block, in a test: its lines are the back end's own.
    pub(super) fn c3_stmt(&mut self, s: &Stmt) -> Option<String> {
        if !self.c3.in_test || std::mem::take(&mut self.c3.said) {
            return None;
        }
        if let Stmt::If(Expr::Call(c, _), body, None) = s {
            if matches!(&**c, Expr::Id(n, _) if n == "trusted$") {
                let door = std::mem::replace(&mut self.c3.door, false);
                let b = self.stmts(body);
                self.c3.door = door;
                return Some(format!("{{{b}}}"));
            }
        }
        // A line of a test says which line it is before it runs: a `?` that fails is told with it.
        let pos = match s {
            Stmt::Let(_, _, p) | Stmt::Assign(_, _, _, p) | Stmt::Expr(_, p) | Stmt::Atomic(_, p) => Some(*p),
            Stmt::If(c, _, _) | Stmt::While(c, _) | Stmt::For(_, c, _, _) | Stmt::Return(Some(c)) => {
                crate::types::leftmost(c)
            }
            _ => None,
        }?;
        self.c3.said = true;
        let js = self.stmt(s);
        self.c3.said = false;
        let text = self.c3.lines.get(&pos.0).map(|l| l.trim()).unwrap_or_default();
        Some(format!("TLN({},{});{js}", pos.0 % crate::parse::FILE_LINES, json_str(text)))
    }

    /// An operation of a model in a test: asked through the door, as a page asks.
    pub(super) fn c3_model(&mut self, name: &str, op: &str, args: &[Expr]) -> Option<String> {
        if !self.c3.door || !self.server_mode {
            return None;
        }
        self.u("MD");
        let parts = self.args(args);
        Some(self.wait(format!("TCALL({},[{parts}])", json_str(&format!("{name}.{op}")))))
    }

    /// A call that is one of these, written; `None` for any other.
    pub(super) fn c3_call(&mut self, callee: &Expr, args: &[Expr]) -> Option<String> {
        if !self.server_mode {
            // (`jobs.…` in the page: the checker has said so.)
            let jobs = |e: &Expr| matches!(e, Expr::Id(ns, _) if ns == "jobs" && self.lookup(ns).is_none());
            return matches!(callee, Expr::Member(o, _, _) if jobs(o)).then(|| "0".to_string());
        }
        match callee {
            Expr::Id(n, _) if self.lookup(n).is_none() => match n.as_str() {
                "expect$" => {
                    let at = self.c3_line();
                    const OPS: &[&str] = &["==", "!=", "<", "<=", ">", ">="];
                    Some(match args.first() {
                        Some(Expr::Bin(op, a, b)) if OPS.contains(op) => {
                            let (a, b) = (self.expr(a), self.expr(b));
                            format!("TEXP({at},{},{a},{b})", json_str(op))
                        }
                        Some(e) => format!("TEXP({at},\"\",{})", self.expr(e)),
                        None => "0".into(),
                    })
                }
                "fails$" => {
                    let at = self.c3_line();
                    let (c, a) = (self.can_await, self.awaited);
                    self.can_await = true;
                    let inner = args.first().map(|e| self.expr(e)).unwrap_or("0".into());
                    (self.can_await, self.awaited) = (c, a);
                    let rest = self.args(args.get(1..).unwrap_or(&[]));
                    Some(self.wait(format!("TFAIL({at},async()=>{inner},{rest})")))
                }
                "as$" => {
                    self.u("AUTH");
                    self.auth = true;
                    let a = self.args(args);
                    Some(self.wait(format!("TASP({a})")))
                }
                "clock$" => {
                    let at = self.c3_line();
                    let a = self.args(args);
                    Some(self.wait(format!("TCLK({at},{a})")))
                }
                "run$jobs" => Some(self.wait("TRUN()".into())),
                // (Set before the test's back end starts: the runner reads them from the tests' table.)
                "given$env" => Some("0".into()),
                "given$" => Some(format!("TGIVEN({})", self.args(args))),
                "queued" if self.c3.in_test => {
                    let name = match args.first() {
                        Some(Expr::Id(job, _)) => json_str(job),
                        _ => "null".into(),
                    };
                    Some(self.wait(format!("TQ({name})")))
                }
                "sent" if self.c3.in_test => {
                    let what = match args.first() {
                        Some(Expr::Id(w, _)) => json_str(w),
                        _ => "\"\"".into(),
                    };
                    Some(format!("TSENT({what})"))
                }
                _ => None,
            },
            // A `server fn`, called in a test: through the door, as the page calls it.
            Expr::Id(n, _)
                if self.c3.door && self.c3.callable.contains(n) && matches!(self.lookup(n), Some(K::Func)) =>
            {
                let a = self.args(args);
                Some(self.wait(format!("TCALL({},[{a}])", json_str(n))))
            }
            Expr::Member(o, m, _) => match &**o {
                // (The back end's one clock, whichever way the program asks the time.)
                Expr::Id(n, _) if n == "Date" && m == "now" && args.is_empty() && self.lookup(n).is_none() => {
                    self.u("CLK");
                    Some("NOW()".into())
                }
                // `page.press("Add")` in a test of the page: asked of its browser (`TPG`, test.mote).
                Expr::Id(n, _) if n == "page" && self.c3.in_test && self.lookup(n).is_none() => {
                    let at = self.c3_line();
                    let a = self.args(args);
                    Some(self.wait(format!("TPG({at},{},[{a}])", json_str(m))))
                }
                Expr::Id(n, _) if self.c3_is_job(n) && (m == "at" || m == "in") => {
                    let a = self.args(args);
                    Some(self.wait(format!("${n}.{m}({a})")))
                }
                Expr::Id(ns, _) if ns == "jobs" && self.lookup(ns).is_none() => {
                    let f = match m.as_str() {
                        "list" => "JOBL",
                        "cancel" => "JOBC",
                        "retry" => "JOBR",
                        _ => return Some("0".into()),
                    };
                    self.u("JOB");
                    let a = self.args(args);
                    Some(self.wait(format!("{f}({a})")))
                }
                _ => None,
            },
            _ => None,
        }
    }
}
