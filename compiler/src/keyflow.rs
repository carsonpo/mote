//! Key bytes where they would be kept or seen (`H460`): what the program derives, agrees,
//! decapsulates or is given as a key, followed from where it is made to where it would leave
//! the program's hands in the clear: a `persist` state, `store.set`, `db.set`, `log`, `toast`,
//! `fail`'s words, the text of the page, and the arguments of a `server fn` a page calls.
//!
//! What is followed (a "label" on a value):
//! - `k:…`: key bytes from a call that makes them: `crypto.hkdf` (with no `as`), `crypto.pbkdf2`,
//!   `crypto.argon2id(…, {bytes: true})`, `crypto.x25519.shared`, `crypto.mlkem768.decaps`, the
//!   `shared` of `crypto.mlkem768.encaps`, the `private` of an X25519 or Ed25519 key pair, the
//!   `decaps` and `seed` of an ML-KEM one, a passkey's `prf.first` and `prf.second`;
//! - `r:…`: random bytes (`crypto.randomBytes`, `crypto.random`), one label for each place they
//!   are made. Random bytes are a nonce, a salt or an id as often as a key, so they count only
//!   where the program itself uses them as a key somewhere (`crypto.aes.seal(k, …)`,
//!   `crypto.hkdf(k, …)`, …): no name is guessed from;
//! - `p:i`: a fn's own parameter `i`, while its body is read, so that what it gives back can be
//!   said of each call by what that call hands it.
//!
//! A value made from a labelled one keeps the labels: text made of it, bytes joined with it, a
//! slice, a method's answer (`key.hex()`), a record or list holding it. What a call of the host
//! made from it is not it (`crypto.aes.seal(key, …)` is a ciphertext, `crypto.hash(key)` a hash);
//! `x.length` is a number. A record keeps its fields apart, so a key pair's `public` is free while
//! its `private` is not. `crypto.reveal(x)` says the program means it, and is `x` with no label.
//!
//! Across fns: what a fn returns is followed through each call (by what that call hands it);
//! a parameter that some call hands key bytes is key bytes all through that fn, for every call
//! (one answer for all of them: conservative); a parameter used as a key makes the random bytes
//! handed to it keys. A component's props are its parameters. Not followed: a value kept in a
//! model's row, `db` or a file and read back; what crosses to the back end and back; fns and
//! components of the kit; a value put in a list or record and then changed through it
//! (`xs[0] = key`: the list is labelled, not what is read back from another name for it).
//! `test` blocks are not read: they are not shipped, and what they hand a fn is their own.

use crate::ast::{Body, El, Expr, Item, Node, Pos, Stmt, TplE};
use crate::diag::Diag;
use std::collections::{BTreeSet, HashMap, HashSet};

type Labels = BTreeSet<String>;

/// What a value may hold: labels on all of it, and labels on some of its fields only.
#[derive(Clone, Default, PartialEq, Debug)]
struct T {
    all: Labels,
    fields: Vec<(String, Labels)>,
}

impl T {
    fn of(label: String) -> T {
        T { all: Labels::from([label]), fields: Vec::new() }
    }
    fn field(name: &str, label: String) -> (String, Labels) {
        (name.to_string(), Labels::from([label]))
    }
    /// Every label, on all of it or on a field.
    fn flat(&self) -> Labels {
        let mut out = self.all.clone();
        for (_, l) in &self.fields {
            out.extend(l.iter().cloned());
        }
        out
    }
    fn whole(labels: Labels) -> T {
        T { all: labels, fields: Vec::new() }
    }
    fn join(&mut self, o: &T) {
        self.all.extend(o.all.iter().cloned());
        for (k, l) in &o.fields {
            match self.fields.iter_mut().find(|f| f.0 == *k) {
                Some(f) => f.1.extend(l.iter().cloned()),
                None => {
                    let at = self.fields.partition_point(|f| f.0 < *k);
                    self.fields.insert(at, (k.clone(), l.clone()));
                }
            }
        }
    }
    fn is_empty(&self) -> bool {
        self.all.is_empty() && self.fields.iter().all(|f| f.1.is_empty())
    }
}

/// A fn, an action or a component: something with parameters that the program calls.
struct Unit<'a> {
    params: &'a [String],
    body: Option<&'a [Stmt]>,
    view: Option<&'a [Node]>,
    /// Where it runs: true for the back end's (`server fn`, a route, a job…).
    back: bool,
    /// A `server fn` a page calls: what it is handed is sent.
    door: bool,
    /// Tests are not shipped: nothing in them is said.
    test: bool,
    pos: Pos,
}

#[derive(Default, Clone, PartialEq)]
struct Facts {
    /// What each unit gives back, in its parameters' labels.
    gives: HashMap<String, T>,
    /// The random bytes used as a key somewhere.
    keys: HashSet<String>,
    /// The parameters each unit uses as a key.
    key_params: HashMap<String, BTreeSet<usize>>,
    /// The parameters some call hands key bytes.
    secret_params: HashMap<String, BTreeSet<usize>>,
    /// States, derives and resources.
    globals: HashMap<String, T>,
}

struct Run<'a, 'b> {
    units: &'b HashMap<String, Unit<'a>>,
    components: &'b HashSet<String>,
    kit_components: &'b HashSet<String>,
    persist: &'b HashSet<String>,
    facts: &'b mut Facts,
    /// The unit being read, and its locals.
    me: String,
    back: bool,
    env: Vec<HashMap<String, T>>,
    ret: T,
    at: Pos,
    /// Errors are said only on the last pass.
    say: Option<&'b mut Vec<Diag>>,
}

const FIX: &str = "seal it first (crypto.aes.seal(key, nonce, it)?) and keep or send what that gives; keep a key as a handle the host keeps (crypto.aes.key(raw)?, crypto.hkdf(…, {as: \"aes\"})?), which db.set keeps whole; or, where it is meant to be seen or kept as it is (a recovery key shown once), say so: crypto.reveal(it)";

/// The crypto calls whose arguments at these places are keys.
fn key_args(group: Option<&str>, m: &str) -> &'static [usize] {
    match (group, m) {
        (None, "hkdf" | "hmac" | "seal" | "open" | "sign" | "decrypt") => &[0],
        (Some("aes"), "seal" | "open" | "key") => &[0],
        (Some("x25519" | "ed25519" | "mlkem768"), "keyPair") => &[0],
        (Some("x25519"), "shared") | (Some("ed25519"), "sign") | (Some("mlkem768"), "decaps") => &[0],
        (Some("hkdf"), "key") => &[0],
        _ => &[],
    }
}

fn options_say<'e>(args: &'e [Expr], i: usize, word: &str) -> Option<&'e Expr> {
    match args.get(i) {
        Some(Expr::Object(fs)) => fs.iter().find(|f| f.0 == word).map(|f| &f.1),
        _ => None,
    }
}

/// What a crypto call gives, by its labels: `crypto.<m>` (group none) or `crypto.<group>.<m>`.
fn crypto_gives(group: Option<&str>, m: &str, args: &[Expr], e: &Expr) -> T {
    let k = |what: &str| format!("k:what `{what}` gave");
    match (group, m) {
        (None, "hkdf") if options_say(args, 1, "as").is_none() => T::of(k("crypto.hkdf")),
        (None, "pbkdf2") => T::of(k("crypto.pbkdf2")),
        (None, "argon2id") if matches!(options_say(args, 2, "bytes"), Some(Expr::Bool(true))) => {
            T::of(k("crypto.argon2id(…, {bytes: true})"))
        }
        (None, "randomBytes" | "random") => T::of(format!("r:{:p}", e as *const Expr)),
        (Some("x25519"), "shared") => T::of(k("crypto.x25519.shared")),
        (Some("mlkem768"), "decaps") => T::of(k("crypto.mlkem768.decaps")),
        (Some("mlkem768"), "encaps") => T {
            all: Labels::new(),
            fields: vec![T::field("shared", "k:the `shared` of `crypto.mlkem768.encaps`".into())],
        },
        (Some(g @ ("x25519" | "ed25519")), "keyPair") => T {
            all: Labels::new(),
            fields: vec![T::field("private", format!("k:the `private` key of `crypto.{g}.keyPair`"))],
        },
        (Some("mlkem768"), "keyPair") => T {
            all: Labels::new(),
            fields: vec![
                T::field("decaps", "k:the `decaps` key of `crypto.mlkem768.keyPair`".into()),
                T::field("seed", "k:the `seed` of `crypto.mlkem768.keyPair`".into()),
            ],
        },
        _ => T::default(),
    }
}

/// The namespaces whose calls give a value made of what they are handed.
const MAKES_OF: &[&str] = &["bytes", "JSON", "json", "text", "Array", "Object", "String", "base64", "hex"];

impl<'a, 'b> Run<'a, 'b> {
    fn local(&self, n: &str) -> Option<&T> {
        self.env.iter().rev().find_map(|s| s.get(n))
    }

    fn is_local(&self, n: &str) -> bool {
        self.local(n).is_some()
    }

    /// Whether these labels hold key bytes, here.
    fn secret(&self, t: &T) -> Option<String> {
        let mut why = None;
        for l in t.flat() {
            let said = if let Some(w) = l.strip_prefix("k:") {
                Some(w.to_string())
            } else if l.starts_with("r:") && self.facts.keys.contains(&l) {
                Some("random bytes that this program uses as a key".to_string())
            } else if let Some(i) = l.strip_prefix("p:").and_then(|i| i.parse::<usize>().ok()) {
                let handed = self.facts.secret_params.get(&self.me).is_some_and(|s| s.contains(&i));
                handed.then(|| {
                    let name = self.units.get(&self.me).and_then(|u| u.params.get(i)).cloned().unwrap_or_default();
                    format!("`{name}`, which is handed key bytes where `{}` is called", self.me)
                })
            } else {
                None
            };
            // (A label of the source itself is the clearest to name.)
            if said.is_some() && (why.is_none() || l.starts_with("k:")) {
                why = said;
                if l.starts_with("k:") {
                    break;
                }
            }
        }
        why
    }

    fn sink(&mut self, t: &T, what: &str) {
        if self.say.is_none() {
            return;
        }
        if let Some(why) = self.secret(t) {
            let msg = format!("{what} key bytes: {why}");
            let at = self.at;
            if let Some(errs) = self.say.as_deref_mut() {
                errs.push(Diag::new(at, "H460", &msg).fix(FIX));
            }
        }
    }

    /// The labels of `t` that are random bytes or this unit's parameters, used as a key.
    fn keyed(&mut self, t: &T) {
        for l in t.flat() {
            if l.starts_with("r:") {
                self.facts.keys.insert(l);
            } else if let Some(i) = l.strip_prefix("p:").and_then(|i| i.parse::<usize>().ok()) {
                self.facts.key_params.entry(self.me.clone()).or_default().insert(i);
            }
        }
    }

    /// A state written: what it now may hold, and a `persist` one said.
    fn written(&mut self, state: &str, t: &T) {
        self.facts.globals.entry(state.to_string()).or_default().join(t);
        if self.persist.contains(state) {
            self.sink(t, &format!("the `persist` state `{state}` would keep, in the clear,"));
        }
    }

    /// The state a target names, where it is one (`s`, `s.f`, `s[i]`), and not a local.
    fn state_of(&self, e: &Expr) -> Option<String> {
        match e {
            Expr::Id(n, _) if !self.is_local(n) && self.facts.globals.contains_key(n) => Some(n.clone()),
            Expr::Member(o, _, _) | Expr::Index(o, _) => self.state_of(o),
            _ => None,
        }
    }

    /// A call of a unit of the program: what it gives, in this call's terms.
    fn call_unit(&mut self, name: &str, args: &[T]) -> T {
        let door = self.units.get(name).is_some_and(|u| u.door);
        for (i, a) in args.iter().enumerate() {
            if door && !self.back {
                self.sink(a, &format!("`{name}` is a `server fn`: this call would send to the back end"));
                continue;
            }
            if self.secret(a).is_some() && !self.facts.secret_params.get(name).is_some_and(|s| s.contains(&i)) {
                self.facts.secret_params.entry(name.to_string()).or_default().insert(i);
            }
            if self.facts.key_params.get(name).is_some_and(|s| s.contains(&i)) {
                self.keyed(a);
            }
        }
        let Some(gives) = self.facts.gives.get(name).cloned() else { return T::default() };
        let swap = |ls: &Labels| -> Labels {
            let mut out = Labels::new();
            for l in ls {
                match l.strip_prefix("p:").and_then(|i| i.parse::<usize>().ok()) {
                    Some(i) => out.extend(args.get(i).map(|a| a.flat()).unwrap_or_default()),
                    None => {
                        out.insert(l.clone());
                    }
                }
            }
            out
        };
        T { all: swap(&gives.all), fields: gives.fields.iter().map(|(k, l)| (k.clone(), swap(l))).collect() }
    }

    fn eval(&mut self, e: &Expr) -> T {
        match e {
            Expr::Id(n, _) => {
                if let Some(t) = self.local(n) {
                    return t.clone();
                }
                self.facts.globals.get(n).cloned().unwrap_or_default()
            }
            Expr::Tpl(ps) => {
                let mut out = T::default();
                for p in ps {
                    if let TplE::Code(c) = p {
                        out.all.extend(self.eval(c).flat());
                    }
                }
                out
            }
            Expr::Member(o, f, _) => {
                let t = self.eval(o);
                let mut out = T::default();
                if f != "length" {
                    out.all = t.all.clone();
                }
                if let Some((_, l)) = t.fields.iter().find(|x| x.0 == *f) {
                    out.all.extend(l.iter().cloned());
                }
                // (A passkey's PRF output: `made.prf.first`.)
                if matches!(f.as_str(), "first" | "second") && matches!(&**o, Expr::Member(_, p, _) if p == "prf") {
                    out.all.insert(format!("k:a passkey's PRF output (`prf.{f}`)"));
                }
                out
            }
            Expr::Index(a, i) => {
                self.eval(i);
                T::whole(self.eval(a).flat())
            }
            Expr::Call(c, args) => self.call(e, c, args),
            Expr::Lambda(ps, body) => {
                let mut scope = HashMap::new();
                for p in ps {
                    scope.insert(p.clone(), T::default());
                }
                self.env.push(scope);
                let t = self.eval(body);
                self.env.pop();
                T::whole(t.flat())
            }
            Expr::Unary(op, a) => {
                let t = self.eval(a);
                if *op == "!" {
                    T::default()
                } else {
                    t
                }
            }
            Expr::Bin(op, a, b) => {
                let (x, y) = (self.eval(a), self.eval(b));
                if matches!(*op, "==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||" | "in" | "is") {
                    return T::default();
                }
                let mut out = x;
                out.join(&y);
                if *op != "??" {
                    out = T::whole(out.flat());
                }
                out
            }
            Expr::Cond(c, a, b) => {
                self.eval(c);
                let mut out = self.eval(a);
                out.join(&self.eval(b));
                out
            }
            Expr::Else(a, b) => {
                let mut out = self.eval(a);
                out.join(&self.eval(b));
                out
            }
            Expr::Array(xs) => {
                let mut out = T::default();
                for x in xs {
                    out.all.extend(self.eval(x).flat());
                }
                out
            }
            Expr::Object(fs) => {
                let mut out = T::default();
                for (k, v) in fs {
                    let t = self.eval(v);
                    if k.is_empty() {
                        // (`{...other}`: its fields, and whatever is on all of it.)
                        out.join(&t);
                    } else {
                        let l = t.flat();
                        if !l.is_empty() {
                            out.join(&T { all: Labels::new(), fields: vec![(k.clone(), l)] });
                        }
                    }
                }
                out
            }
            Expr::Spread(a) | Expr::Typed(a, _) | Expr::Try(a) => self.eval(a),
            Expr::Block(ss) => {
                self.env.push(HashMap::new());
                self.stmts(ss);
                self.env.pop();
                T::default()
            }
            _ => T::default(),
        }
    }

    fn call(&mut self, e: &Expr, c: &Expr, args: &[Expr]) -> T {
        let ts: Vec<T> = args.iter().map(|a| self.eval(a)).collect();
        let all_of = |ts: &[T]| {
            let mut l = Labels::new();
            for t in ts {
                l.extend(t.flat());
            }
            T::whole(l)
        };
        match c {
            Expr::Id(n, _) if !self.is_local(n) => {
                match n.as_str() {
                    "log" => {
                        for t in &ts {
                            self.sink(t, "`log` would write out");
                        }
                    }
                    "toast" => {
                        for t in &ts {
                            self.sink(t, "`toast` would show");
                        }
                    }
                    "fail" => {
                        for t in &ts {
                            self.sink(t, "`fail` would say, in its words or its data,");
                        }
                    }
                    "String" => return all_of(&ts),
                    _ => {}
                }
                if self.units.contains_key(n) && !self.components.contains(n) {
                    return self.call_unit(n, &ts);
                }
                T::default()
            }
            Expr::Member(o, m, _) => {
                // `crypto.<m>(…)` and `crypto.<group>.<m>(…)`.
                let crypto = |x: &Expr, me: &Self| matches!(x, Expr::Id(n, _) if n == "crypto" && !me.is_local(n));
                let group = match &**o {
                    x if crypto(x, self) => Some(None),
                    Expr::Member(top, g, _) if crypto(top, self) => Some(Some(g.as_str())),
                    _ => None,
                };
                if let Some(group) = group {
                    if group.is_none() && m == "reveal" {
                        return T::default();
                    }
                    for &i in key_args(group, m) {
                        if let Some(t) = ts.get(i) {
                            let t = t.clone();
                            self.keyed(&t);
                        }
                    }
                    return crypto_gives(group, m, args, e);
                }
                if let Expr::Id(ns, _) = &**o {
                    if !self.is_local(ns) && !self.facts.globals.contains_key(ns) {
                        match (ns.as_str(), m.as_str()) {
                            ("log", _) => {
                                for t in &ts {
                                    self.sink(t, &format!("`log.{m}` would write out"));
                                }
                                return T::default();
                            }
                            ("store" | "db", "set") => {
                                if let Some(t) = ts.get(1) {
                                    let t = t.clone();
                                    self.sink(&t, &format!("`{ns}.set` would keep, in the clear,"));
                                }
                                return T::default();
                            }
                            (ns, _) if MAKES_OF.contains(&ns) => return all_of(&ts),
                            _ => return T::default(),
                        }
                    }
                }
                // A method of a value: made of it (`key.hex()`, `key.slice(0, 16)`), and of what it
                // is handed. One of a state changes the state (`kept.push(key)`).
                let mut out = T::whole(self.eval(o).flat());
                out.all.extend(all_of(&ts).all);
                if let Some(s) = self.state_of(o) {
                    let handed = all_of(&ts);
                    if !handed.is_empty() {
                        self.written(&s, &handed);
                    }
                }
                out
            }
            _ => {
                self.eval(c);
                T::default()
            }
        }
    }

    fn stmts(&mut self, ss: &[Stmt]) {
        for s in ss {
            match s {
                Stmt::Let(n, e, pos) => {
                    self.at = *pos;
                    let t = self.eval(e);
                    if let Some(scope) = self.env.last_mut() {
                        scope.insert(n.clone(), t);
                    }
                }
                Stmt::Assign(target, _, e, pos) => {
                    self.at = *pos;
                    let t = self.eval(e);
                    if let Expr::Id(n, _) = target {
                        if let Some(scope) = self.env.iter_mut().rev().find(|s| s.contains_key(n)) {
                            scope.get_mut(n).unwrap().join(&t);
                            continue;
                        }
                    }
                    if let Some(state) = self.state_of(target) {
                        let t = if matches!(target, Expr::Id(..)) { t } else { T::whole(t.flat()) };
                        self.written(&state, &t);
                    } else {
                        self.eval(target);
                    }
                }
                Stmt::Expr(e, pos) => {
                    self.at = *pos;
                    self.eval(e);
                }
                Stmt::If(c, a, b) => {
                    self.eval(c);
                    self.block(a);
                    if let Some(b) = b {
                        self.block(b);
                    }
                }
                Stmt::For(v, e, b) => {
                    let t = T::whole(self.eval(e).flat());
                    // (Twice: what a turn of the loop leaves is there for the next.)
                    for _ in 0..2 {
                        self.env.push(HashMap::from([(v.clone(), t.clone())]));
                        self.stmts(b);
                        self.env.pop();
                    }
                }
                Stmt::While(e, b) => {
                    for _ in 0..2 {
                        self.eval(e);
                        self.block(b);
                    }
                }
                Stmt::Atomic(b, _) => self.block(b),
                Stmt::Return(Some(e)) => {
                    let t = self.eval(e);
                    self.ret.join(&t);
                }
                _ => {}
            }
        }
    }

    fn block(&mut self, ss: &[Stmt]) {
        self.env.push(HashMap::new());
        self.stmts(ss);
        self.env.pop();
    }

    fn el(&mut self, el: &El) {
        self.at = el.pos;
        let user = self.components.contains(&el.tag);
        let kit = self.kit_components.contains(&el.tag);
        let shown = |me: &mut Self, t: &T, what: &str| me.sink(t, what);
        if let Some(t) = &el.text {
            let t = self.eval(t);
            shown(self, &t, &format!("`{}` would show", el.tag));
        }
        let params: Vec<String> = if user { self.units[&el.tag].params.to_vec() } else { Vec::new() };
        let mut handed: Vec<T> = vec![T::default(); params.len()];
        for a in el.attrs.iter().chain(el.pseudo.iter().flat_map(|p| p.1.iter())) {
            if matches!(a.val, Expr::Lambda(..)) {
                self.eval(&a.val);
                continue;
            }
            let t = self.eval(&a.val);
            if matches!(a.val, Expr::Block(_)) {
                continue;
            }
            match params.iter().position(|p| *p == a.name) {
                Some(i) => handed[i] = t,
                None => {
                    let what = if kit {
                        format!("`{}` would show", el.tag)
                    } else {
                        format!("`{}={}` would show", el.tag, a.name)
                    };
                    shown(self, &t, &what)
                }
            }
        }
        if user {
            self.call_unit(&el.tag, &handed);
        }
        self.nodes(&el.children);
    }

    fn nodes(&mut self, ns: &[Node]) {
        self.env.push(HashMap::new());
        for n in ns {
            match n {
                Node::El(el) => self.el(el),
                Node::Task(ss, pos) | Node::Timer { body: ss, pos, .. } => {
                    self.at = *pos;
                    self.block(ss);
                }
                Node::Watch { on, body, pos } => {
                    self.at = *pos;
                    self.eval(on);
                    self.block(body);
                }
                Node::Shortcut { act, pos, .. } => {
                    self.at = *pos;
                    self.eval(act);
                }
                Node::Start(_) => {}
                Node::Let(name, e, pos) => {
                    self.at = *pos;
                    let t = self.eval(e);
                    if let Some(scope) = self.env.last_mut() {
                        scope.insert(name.clone(), t);
                    }
                }
                Node::Route { body, .. } => self.nodes(body),
                Node::If(c, a, b, pos) => {
                    self.at = *pos;
                    self.eval(c);
                    self.nodes(a);
                    self.nodes(b);
                }
                Node::For { var, idx, iter, key, body, pos, .. } => {
                    self.at = *pos;
                    let t = T::whole(self.eval(iter).flat());
                    let mut scope = HashMap::from([(var.clone(), t)]);
                    if let Some(i) = idx {
                        scope.insert(i.clone(), T::default());
                    }
                    self.env.push(scope);
                    if let Some(k) = key {
                        self.eval(k);
                    }
                    self.nodes(body);
                    self.env.pop();
                }
            }
        }
        self.env.pop();
    }
}

/// Says each place where key bytes would be kept or seen in the clear (`H460`).
pub fn check(body: &Body, kit: u32, errs: &mut Vec<Diag>) {
    // (A program that names a fn or a namespace `crypto` of its own has none of this.)
    if crate::guard::own(body, "crypto") {
        return;
    }
    let of_kit = |pos: Pos| kit != 0 && pos.0 / crate::parse::FILE_LINES == kit;
    let mut units: HashMap<String, Unit> = HashMap::new();
    let mut components = HashSet::new();
    let mut kit_components = HashSet::new();
    let mut persist = HashSet::new();
    let mut tops: Vec<&Item> = Vec::new();
    fn gather<'a>(
        b: &'a Body,
        of_kit: &dyn Fn(Pos) -> bool,
        units: &mut HashMap<String, Unit<'a>>,
        components: &mut HashSet<String>,
        kit_components: &mut HashSet<String>,
        persist: &mut HashSet<String>,
        tops: &mut Vec<&'a Item>,
    ) {
        for it in &b.items {
            match it {
                Item::Func { name, params, body, thread, pos, .. } if !of_kit(*pos) => {
                    let back = matches!(*thread, 3..=10 | 13 | 14 | 20..=25);
                    units.insert(
                        name.clone(),
                        Unit {
                            params,
                            body: Some(body),
                            view: None,
                            back,
                            door: matches!(*thread, 3 | 4),
                            test: *thread == crate::c3::TEST,
                            pos: *pos,
                        },
                    );
                }
                Item::Component { name, pos, .. } if of_kit(*pos) => {
                    kit_components.insert(name.clone());
                }
                Item::Component { name, params, body: inner, pos, .. } => {
                    components.insert(name.clone());
                    units.insert(
                        name.clone(),
                        Unit {
                            params,
                            body: None,
                            view: Some(&inner.view),
                            back: false,
                            door: false,
                            test: false,
                            pos: *pos,
                        },
                    );
                    gather(inner, of_kit, units, components, kit_components, persist, tops);
                }
                Item::State { name, persist: p, pos, .. } if !of_kit(*pos) => {
                    if *p {
                        persist.insert(name.clone());
                    }
                    tops.push(it);
                }
                Item::Derive { pos, .. } | Item::Resource { pos, .. } if !of_kit(*pos) => tops.push(it),
                _ => {}
            }
        }
    }
    gather(body, &of_kit, &mut units, &mut components, &mut kit_components, &mut persist, &mut tops);
    let mut facts = Facts::default();
    for it in &tops {
        if let Item::State { name, .. } | Item::Derive { name, .. } | Item::Resource { name, .. } = it {
            facts.globals.insert(name.clone(), T::default());
        }
    }
    let mut names: Vec<&String> = units.keys().collect();
    names.sort();
    let ctx = Ctx { units: &units, components: &components, kit_components: &kit_components, persist: &persist };
    // Until nothing more is learned (each pass only adds), then once more to say what was found.
    for _ in 0..12 {
        let before = facts.clone();
        ctx.pass(&mut facts, &tops, &names, body, None);
        if facts == before {
            break;
        }
    }
    let mut said = Vec::new();
    ctx.pass(&mut facts, &tops, &names, body, Some(&mut said));
    said.sort_by(|a, b| (a.line, a.col, &a.msg).cmp(&(b.line, b.col, &b.msg)));
    said.dedup_by(|a, b| a.line == b.line && a.col == b.col && a.msg == b.msg);
    errs.extend(said);
}

/// What every pass reads by.
struct Ctx<'a, 'b> {
    units: &'b HashMap<String, Unit<'a>>,
    components: &'b HashSet<String>,
    kit_components: &'b HashSet<String>,
    persist: &'b HashSet<String>,
}

impl<'a, 'b> Ctx<'a, 'b> {
    fn run<'c>(
        &'c self,
        facts: &'c mut Facts,
        me: &str,
        back: bool,
        params: &[String],
        at: Pos,
        say: Option<&'c mut Vec<Diag>>,
    ) -> Run<'a, 'c>
    where
        'b: 'c,
    {
        Run {
            units: self.units,
            components: self.components,
            kit_components: self.kit_components,
            persist: self.persist,
            facts,
            me: me.to_string(),
            back,
            env: vec![params.iter().enumerate().map(|(i, p)| (p.clone(), T::of(format!("p:{i}")))).collect()],
            ret: T::default(),
            at,
            say,
        }
    }

    /// One reading of the whole program: the states, derives and resources, each unit, the page.
    fn pass(&self, facts: &mut Facts, tops: &[&Item], names: &[&String], body: &Body, mut say: Option<&mut Vec<Diag>>) {
        for it in tops {
            let (name, e, pos) = match it {
                Item::State { name, init, pos, .. } => (name, init, *pos),
                Item::Derive { name, expr, pos } | Item::Resource { name, expr, pos, .. } => (name, expr, *pos),
                _ => continue,
            };
            let mut run = self.run(facts, "", false, &[], pos, say.as_deref_mut());
            let got = run.eval(e);
            if self.persist.contains(name.as_str()) {
                run.sink(&got, &format!("the `persist` state `{name}` would keep, in the clear,"));
            }
            run.facts.globals.entry(name.clone()).or_default().join(&got);
        }
        for name in names {
            let u = &self.units[*name];
            // (A test is not shipped: what it shows, and what it hands the fns it calls, is its own.)
            if u.test {
                continue;
            }
            let mut run = self.run(facts, name, u.back, u.params, u.pos, say.as_deref_mut());
            if let Some(b) = u.body {
                run.stmts(b);
            }
            if let Some(v) = u.view {
                run.nodes(v);
            }
            let gives = run.ret;
            if !gives.is_empty() {
                facts.gives.entry((*name).clone()).or_default().join(&gives);
            }
        }
        let mut run = self.run(facts, "", false, &[], (0, 0), say.as_deref_mut());
        run.nodes(&body.view);
    }
}
