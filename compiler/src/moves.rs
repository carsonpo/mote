//! Which named values are moved to a worker instead of copied.
//!
//! Bytes and pictures handed to a worker are copied unless nothing on the
//! page can use them again. A value written right where it is passed
//! (`img.png(img.decode(b)?)`) is plainly so, and `emit` moves those on its
//! own. This finds the named ones: a `let` that
//!
//! - is only ever given values that are new (the result of a battery, of a
//!   fn that runs in a worker, of `net.bytes`, `fs.bytes` or `bytes(…)`), so
//!   nothing else holds what it holds;
//! - is only ever passed to worker calls, or asked its `width`, `height` or
//!   `length`, so it is never stored, returned, captured or handed on (bytes
//!   that the body made itself, with `bytes(…)` or `bytes.new` and the like,
//!   may also be read and written a byte or a run at a time: `b[i] = v`,
//!   `b.set(other, at)`, `b.write(…)`: numbers go in and come out, and no
//!   one else comes to hold the bytes by it);
//! - and, at the call in question, is not read again before it is given a
//!   new value: the call is its last use.
//!
//! Names are matched by spelling within one fn, action, handler, task or
//! timer body. Two `let`s of one name are treated as one variable, which can
//! only make this copy where it might have moved.

use crate::ast::*;
use std::collections::HashSet;

#[derive(Default)]
pub struct Moves {
    /// The arguments (each an `Expr::Id`, by its position) that are moved.
    pub moved: HashSet<Pos>,
    /// Named arguments to worker calls that are copied: where, the name,
    /// what is called, and which argument it is.
    pub copied: Vec<(Pos, String, String, usize)>,
}

type Names = HashSet<String>;

struct Pass<'a> {
    off: &'a HashSet<String>,
    /// The `let`s that may be moved at their last use.
    owned: Names,
    /// The `let`s that only ever hold bytes made right there (`bytes.new(n)` …).
    bytes: Names,
    out: &'a mut Moves,
}

/// The battery namespaces whose calls run in a worker and keep nothing.
fn battery(ns: &str) -> bool {
    matches!(ns, "img" | "zip" | "xlsx")
}

impl Pass<'_> {
    /// The arguments of `e` when it is a call that runs in a worker.
    fn worker_call<'e>(&self, e: &'e Expr) -> Option<&'e [Expr]> {
        self.worker(e).map(|c| c.0)
    }

    /// The same, and whether it is a battery (whose first argument is the
    /// data; a fn's may be any).
    fn worker<'e>(&self, e: &'e Expr) -> Option<(&'e [Expr], bool)> {
        self.named_worker(e).map(|c| (c.0, c.1))
    }

    /// The same, and the call's name as the source writes it.
    fn named_worker<'e>(&self, e: &'e Expr) -> Option<(&'e [Expr], bool, String)> {
        let Expr::Call(callee, args) = e else { return None };
        match &**callee {
            Expr::Member(r, m, _) => match &**r {
                // (Not what reads a large file: it is handed a file or a reader, and runs in place.)
                Expr::Id(ns, _) if ns == "zip" && matches!(m.as_str(), "entries" | "open" | "gunzipStream") => None,
                Expr::Id(ns, _) if battery(ns) => Some((args.as_slice(), true, format!("{ns}.{m}"))),
                _ => None,
            },
            Expr::Id(n, _) if self.off.contains(n) => Some((args.as_slice(), false, n.clone())),
            _ => None,
        }
    }

    /// Whether `e` always makes a value that nothing else holds.
    fn fresh(&self, e: &Expr) -> bool {
        match e {
            Expr::Try(a) => self.fresh(a),
            Expr::Call(c, _) => match &**c {
                Expr::Id(n, _) => n == "bytes" || self.off.contains(n),
                Expr::Member(r, m, _) => match &**r {
                    Expr::Id(ns, _) => match ns.as_str() {
                        "zip" => !matches!(m.as_str(), "entries" | "open" | "gunzipStream"),
                        "img" | "bytes" | "f64" | "i32" | "f32" | "u32" => true,
                        "xlsx" => m == "write",
                        "vid" => m != "open",
                        "paint" => m == "image" || m == "flat",
                        "gl" => m == "image" || m == "filter",
                        "net" | "fs" => m == "bytes",
                        _ => false,
                    },
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        }
    }

    /// Whether `e` is a call that makes bytes: `bytes("…")`, `bytes.new(n)` and the rest.
    fn made_bytes(e: &Expr) -> bool {
        match e {
            Expr::Try(a) => Self::made_bytes(a),
            Expr::Call(c, _) => match &**c {
                Expr::Id(n, _) => n == "bytes",
                Expr::Member(r, _, _) => {
                    matches!(&**r, Expr::Id(ns, _) if matches!(ns.as_str(), "bytes" | "f64" | "i32" | "f32" | "u32"))
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Strikes from `names` every one that `e` uses in a way that could keep
    /// or share its value.
    fn strike(&self, e: &Expr, lambda: bool, names: &mut Names) {
        match e {
            Expr::Id(n, _) => {
                names.remove(n);
            }
            // A byte of bytes made here, read or written: a number, which shares nothing.
            Expr::Index(o, i) if !lambda && matches!(&**o, Expr::Id(n, _) if self.bytes.contains(n)) => {
                self.strike(i, lambda, names);
            }
            // The same a run at a time. (`fill` and `subarray` give the bytes themselves back.)
            Expr::Call(callee, args)
                if !lambda
                    && matches!(&**callee, Expr::Member(o, m, _)
                        if matches!(&**o, Expr::Id(n, _) if self.bytes.contains(n))
                            && matches!(m.as_str(), "set" | "read" | "write" | "text" | "hex" | "base64" | "slice" | "at" | "indexOf" | "includes")) =>
            {
                for a in args {
                    self.strike(a, lambda, names);
                }
            }
            Expr::Lambda(_, _, _, body) => self.strike(body, true, names),
            Expr::Member(o, field, _) if matches!(field.as_str(), "width" | "height" | "length") && !lambda => {
                if !matches!(&**o, Expr::Id(..)) {
                    self.strike(o, lambda, names);
                }
            }
            Expr::Call(callee, args) => {
                let worker = self.worker_call(e).is_some() && !lambda;
                self.strike(callee, lambda, names);
                for a in args {
                    if !(worker && matches!(a, Expr::Id(..))) {
                        self.strike(a, lambda, names);
                    }
                }
            }
            Expr::Block(ss) => self.strike_stmts(ss, lambda, names),
            _ => each_child(e, &mut |c| self.strike(c, lambda, names)),
        }
    }

    fn strike_stmts(&self, ss: &[Stmt], lambda: bool, names: &mut Names) {
        for s in ss {
            match s {
                Stmt::Let(n, e, _) => {
                    if !self.fresh(e) {
                        names.remove(n);
                    }
                    self.strike(e, lambda, names);
                }
                Stmt::Assign(t, op, e, _) => {
                    match t {
                        Expr::Id(n, _) if *op == "=" && self.fresh(e) => {
                            let _ = n;
                        }
                        t => self.strike(t, lambda, names),
                    }
                    self.strike(e, lambda, names);
                }
                Stmt::Expr(e, _) => self.strike(e, lambda, names),
                Stmt::If(c, a, b) => {
                    self.strike(c, lambda, names);
                    self.strike_stmts(a, lambda, names);
                    self.strike_stmts(b.as_deref().unwrap_or(&[]), lambda, names);
                }
                Stmt::For(v, it, body, _) => {
                    names.remove(v);
                    self.strike(it, lambda, names);
                    self.strike_stmts(body, lambda, names);
                }
                Stmt::While(c, body) => {
                    self.strike(c, lambda, names);
                    self.strike_stmts(body, lambda, names);
                }
                Stmt::Atomic(body, _) => self.strike_stmts(body, lambda, names),
                Stmt::Return(e) => {
                    if let Some(e) = e {
                        self.strike(e, lambda, names);
                    }
                }
                Stmt::Break | Stmt::Continue => {}
            }
        }
    }

    /// The owned names `e` reads.
    fn uses(&self, e: &Expr) -> Names {
        let mut out = Names::new();
        walk(e, &mut |x| {
            if let Expr::Id(n, _) = x {
                if self.owned.contains(n) {
                    out.insert(n.clone());
                }
            }
        });
        out
    }

    /// `e` is evaluated, and after it `live` are still to be read (`sets`
    /// names the one it then assigns). Marks what it may move, and gives
    /// what is live before it.
    fn eval(&mut self, e: &Expr, live: &Names, sets: Option<&str>, mark: bool) -> Names {
        let used = self.uses(e);
        if mark {
            let mut count: Vec<(String, usize)> = Vec::new();
            walk(e, &mut |x| {
                if let Expr::Id(n, _) = x {
                    match count.iter_mut().find(|c| c.0 == *n) {
                        Some(c) => c.1 += 1,
                        None => count.push((n.clone(), 1)),
                    }
                }
            });
            // Each named argument of a worker call: where, its name, and
            // whether it is where the data goes.
            let mut named: Vec<(Pos, String, bool, String, usize)> = Vec::new();
            walk(e, &mut |x| {
                if let Some((args, battery, callee)) = self.named_worker(x) {
                    for (i, a) in args.iter().enumerate() {
                        if let Expr::Id(n, pos) = a {
                            named.push((*pos, n.clone(), !battery || i == 0, callee.clone(), i));
                        }
                    }
                }
            });
            for (pos, n, data, callee, i) in named {
                let once = count.iter().any(|c| c.0 == n && c.1 == 1);
                let dead = !live.contains(&n) || sets == Some(n.as_str());
                if self.owned.contains(&n) && once && dead {
                    self.out.moved.insert(pos);
                } else if data {
                    self.out.copied.push((pos, n, callee, i));
                }
            }
        }
        let mut before = live.clone();
        if let Some(n) = sets {
            before.remove(n);
        }
        before.extend(used);
        before
    }

    /// Walks `ss` backwards from `live` (what is read after them); `brk` and
    /// `cont` are what is read after a `break` and a `continue`.
    fn block(&mut self, ss: &[Stmt], live: &Names, brk: &Names, cont: &Names, mark: bool) -> Names {
        let mut live = live.clone();
        for s in ss.iter().rev() {
            live = match s {
                Stmt::Let(n, e, _) => self.eval(e, &live, Some(n), mark),
                Stmt::Assign(Expr::Id(n, _), "=", e, _) => self.eval(e, &live, Some(n), mark),
                Stmt::Assign(t, _, e, _) => {
                    let after = self.eval(t, &live, None, mark);
                    self.eval(e, &after, None, mark)
                }
                Stmt::Expr(e, _) => self.eval(e, &live, None, mark),
                Stmt::Return(e) => match e {
                    Some(e) => self.eval(e, &Names::new(), None, mark),
                    None => Names::new(),
                },
                Stmt::Break => brk.clone(),
                Stmt::Continue => cont.clone(),
                Stmt::If(c, a, b) => {
                    let mut after = self.block(a, &live, brk, cont, mark);
                    after.extend(self.block(b.as_deref().unwrap_or(&[]), &live, brk, cont, mark));
                    self.eval(c, &after, None, mark)
                }
                Stmt::While(c, body) => self.repeat(c, body, &live, mark, true),
                Stmt::For(_, it, body, _) => self.repeat(it, body, &live, mark, false),
                Stmt::Atomic(body, _) => self.block(body, &live, brk, cont, mark),
            };
        }
        live
    }

    /// A loop: what its body reads on a later turn is live on this one, so
    /// the set is grown until it holds, and only then is anything marked.
    /// `again` says the head (`c`) is evaluated every turn, as a `while`'s
    /// test is; a `for`'s list is evaluated once.
    fn repeat(&mut self, c: &Expr, body: &[Stmt], after: &Names, mark: bool, again: bool) -> Names {
        let mut head = after.clone();
        loop {
            let top = if again { self.eval(c, &head, None, false) } else { head.clone() };
            let mut next = self.block(body, &top, after, &top, false);
            next.extend(after.iter().cloned());
            next.extend(head.iter().cloned());
            if next == head {
                break;
            }
            head = next;
        }
        if again {
            let top = self.eval(c, &head, None, mark);
            self.block(body, &top, after, &top, mark);
            top
        } else {
            self.block(body, &head, after, &head, mark);
            self.eval(c, &head, None, mark)
        }
    }
}

/// The direct children of `e` (not `e` itself).
fn each_child(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    match e {
        Expr::Tpl(ps) => ps.iter().for_each(|p| {
            if let TplE::Code(c) = p {
                f(c)
            }
        }),
        Expr::Member(a, _, _)
        | Expr::Unary(_, a)
        | Expr::Spread(a)
        | Expr::Lambda(_, _, _, a)
        | Expr::Try(a)
        | Expr::Typed(a, _) => f(a),
        Expr::Index(a, b) | Expr::Bin(_, a, b) | Expr::Else(a, b) => {
            f(a);
            f(b)
        }
        Expr::Call(c, args) => {
            f(c);
            args.iter().for_each(f)
        }
        Expr::Cond(a, b, c) => {
            f(a);
            f(b);
            f(c)
        }
        Expr::Array(xs) => xs.iter().for_each(f),
        Expr::Object(fs) => fs.iter().for_each(|(_, x)| f(x)),
        _ => {}
    }
}

/// One body of statements: a fn's, an action's, a handler's, a task's.
fn body(ss: &[Stmt], params: &[String], off: &HashSet<String>, out: &mut Moves) {
    let mut pass = Pass { off, owned: Names::new(), bytes: Names::new(), out };
    // The names that are only ever given bytes made right there.
    fn given(ss: &[Stmt], yes: &mut Names, no: &mut Names) {
        for s in ss {
            match s {
                Stmt::Let(n, e, _) | Stmt::Assign(Expr::Id(n, _), "=", e, _) => {
                    if Pass::made_bytes(e) {
                        yes.insert(n.clone())
                    } else {
                        no.insert(n.clone())
                    };
                }
                Stmt::Assign(Expr::Id(n, _), _, _, _) => {
                    no.insert(n.clone());
                }
                Stmt::If(_, a, b) => {
                    given(a, yes, no);
                    given(b.as_deref().unwrap_or(&[]), yes, no);
                }
                Stmt::For(v, _, b, _) => {
                    no.insert(v.clone());
                    given(b, yes, no);
                }
                Stmt::While(_, b) | Stmt::Atomic(b, _) => given(b, yes, no),
                _ => {}
            }
        }
    }
    let (mut yes, mut no) = (Names::new(), Names::new());
    given(ss, &mut yes, &mut no);
    no.extend(params.iter().cloned());
    pass.bytes = yes.difference(&no).cloned().collect();
    // Every `let` to begin with; then those that are given something not
    // new, or used in a way that could keep the value, are struck.
    let mut names = Names::new();
    fn lets(ss: &[Stmt], names: &mut Names) {
        for s in ss {
            match s {
                Stmt::Let(n, _, _) => {
                    names.insert(n.clone());
                }
                Stmt::If(_, a, b) => {
                    lets(a, names);
                    lets(b.as_deref().unwrap_or(&[]), names);
                }
                Stmt::For(_, _, b, _) | Stmt::While(_, b) | Stmt::Atomic(b, _) => lets(b, names),
                _ => {}
            }
        }
    }
    lets(ss, &mut names);
    for p in params {
        names.remove(p);
    }
    pass.strike_stmts(ss, false, &mut names);
    pass.owned = names;
    let none = Names::new();
    pass.block(ss, &none, &none, &none, true);
}

fn nodes(ns: &[Node], off: &HashSet<String>, out: &mut Moves) {
    for n in ns {
        match n {
            Node::El(el) => {
                for a in &el.attrs {
                    if let Expr::Block(ss) = &a.val {
                        body(ss, &[], off, out);
                    }
                }
                nodes(&el.children, off, out);
            }
            Node::Task(ss, _) | Node::Timer { body: ss, .. } | Node::Watch { body: ss, .. } => body(ss, &[], off, out),
            Node::Route { body: b, .. } | Node::For { body: b, .. } => nodes(b, off, out),
            Node::If(_, a, b, _) => {
                nodes(a, off, out);
                nodes(b, off, out);
            }
            Node::Shortcut { act, .. } => {
                if let Expr::Block(ss) = act {
                    body(ss, &[], off, out);
                }
            }
            Node::Start(_) | Node::Let(..) => {}
        }
    }
}

/// Every named argument to a worker call in `b`: moved, or copied.
pub fn find(b: &Body, off: &HashSet<String>, out: &mut Moves) {
    for it in &b.items {
        match it {
            Item::Func { params, body: ss, .. } => body(ss, params, off, out),
            Item::Component { body: inner, .. } => find(inner, off, out),
            _ => {}
        }
    }
    nodes(&b.view, off, out);
}
