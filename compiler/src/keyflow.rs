//! Key bytes where they would be kept or seen (`H460`): what the program derives, agrees,
//! decapsulates or is given as a key, followed from where it is made to where it would leave
//! the program's hands in the clear: a `persist` state, `store.set`, `db.set`, `log`, `toast`,
//! `fail`'s words, the text of the page, and the arguments of a `server fn` a page calls.
//!
//! What is followed (a "label" on a value):
//! - `k:<pos>|…`: key bytes from a call that makes them: `crypto.hkdf` (with no `as`),
//!   `crypto.pbkdf2`, `crypto.argon2id(…, {bytes: true})`, `crypto.x25519.shared`,
//!   `crypto.mlkem768.decaps`, the `shared` of `crypto.mlkem768.encaps`, the `private` of an X25519
//!   or Ed25519 key pair, the `decaps` and `seed` of an ML-KEM one, a passkey's `prf.first` and
//!   `prf.second`;
//! - `r:<pos>|<id>`: random bytes (`crypto.randomBytes`, `crypto.random`), one label for each
//!   place they are made, and for each call that gives them back (`…@<call>`): random bytes are a
//!   nonce, a salt or an id as often as a key, so they count only where the program itself uses
//!   them (that call's, or the place's every call's) as a key (`crypto.aes.seal(k, …)`,
//!   `crypto.hkdf(k, …)`, …): no name is guessed from;
//! - `p:i`, `p:i.f`, `p:i*`: a fn's own parameter `i` as it is, its field `f`, or all of it mashed
//!   into one value, while its body is read, so that what it gives back can be said of each call
//!   by what that call hands it.
//!
//! A value made from a labelled one keeps the labels: text made of it, bytes joined with it, a
//! slice, a method's answer (`key.hex()`), a record or list holding it. What a call of the host
//! made from it is not it (`crypto.aes.seal(key, …)` is a ciphertext, `crypto.hash(key)` a hash);
//! `x.length` is a number. A record keeps its fields apart, so a key pair's `public` is free while
//! its `private` is not; so does a parameter (`keys.loginId` is the `loginId` of what each call
//! hands). `crypto.reveal(x)` says the program means it, and is `x` with no label.
//!
//! Across fns: what a fn gives back is a summary in its parameters' terms (`p:…`), said of each
//! call by what that call hands it, so a helper handed a key in one call and public pieces in
//! another gives key bytes back only in the first, and a fn that seals or signs with a key gives
//! back a ciphertext or a signature. (A fn that calls itself, directly or through others, is
//! read until its summary stops growing.) Inside a fn, a parameter that some call hands key bytes
//! is key bytes for every call (field by field): what the body shows or keeps of it is said. A
//! parameter used as a key makes the random bytes handed to it keys. A component's props are its
//! parameters. Not followed: a value kept in a model's row, `db` or a file and read back; what
//! crosses to the back end and back; fns and components of the kit; a value put in a list or
//! record and then changed through it (`xs[0] = key`: the list is labelled, not what is read back
//! from another name for it). `test` blocks are not read: they are not shipped, and what they
//! hand a fn is their own.
//!
//! What is said names the way the bytes went: where they were made, the names and calls they
//! passed through, and the argument (and field) of the place they reach.

use crate::ast::{Body, El, Expr, Item, Node, Pos, Stmt, TplE};
use crate::diag::Diag;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

type Labels = BTreeSet<String>;

/// What a value may hold: labels on all of it, and labels on some of its fields only (a field
/// being a value of its own, with fields of its own).
#[derive(Clone, Default, PartialEq, Debug)]
struct T {
    all: Labels,
    fields: Vec<(String, T)>,
}

/// How deep fields are kept apart (`a.b.c`); deeper, all of it is one value.
const DEPTH: usize = 4;

/// A `p:` label: the parameter, the path of fields into it, and whether it is all of that mashed
/// into one value (`p:0.keys.loc`, `p:1*`).
fn param(l: &str) -> Option<(usize, Vec<&str>, bool)> {
    let rest = l.strip_prefix("p:")?;
    let (rest, mashed) = match rest.strip_suffix('*') {
        Some(r) => (r, true),
        None => (rest, false),
    };
    let mut parts = rest.split('.');
    let i = parts.next()?.parse().ok()?;
    Some((i, parts.collect(), mashed))
}

impl T {
    fn of(label: String) -> T {
        T { all: Labels::from([label]), fields: Vec::new() }
    }
    fn field(name: &str, label: String) -> (String, T) {
        (name.to_string(), T::of(label))
    }
    /// Every label, on all of it or on a field.
    fn flat(&self) -> Labels {
        let mut out = self.all.clone();
        for (_, t) in &self.fields {
            out.extend(t.flat());
        }
        out
    }
    /// Every label, as of one value made of all of it (a parameter as it is becomes all of it).
    fn mash(&self) -> Labels {
        self.flat()
            .into_iter()
            .map(|l| match param(&l) {
                Some((_, _, false)) => format!("{l}*"),
                _ => l,
            })
            .collect()
    }
    fn mashed(&self) -> T {
        T::whole(self.mash())
    }
    fn whole(labels: Labels) -> T {
        T { all: labels, fields: Vec::new() }
    }
    /// Its field `f`. (`[]` is a list's element: what is in any of it, where it is not a list.)
    fn member(&self, f: &str) -> T {
        let mut out = self.fields.iter().find(|x| x.0 == f).map(|x| x.1.clone()).unwrap_or_default();
        for l in &self.all {
            match param(l) {
                Some((_, path, false)) if path.len() < DEPTH => out.all.insert(format!("{l}.{f}")),
                Some((_, _, false)) => out.all.insert(format!("{l}*")),
                _ => out.all.insert(l.clone()),
            };
        }
        if f == "[]" {
            for (k, t) in &self.fields {
                if k != "[]" {
                    out.all.extend(t.mash());
                }
            }
        }
        out
    }
    /// A list of these.
    fn list(of: T) -> T {
        if of.is_empty() {
            return T::default();
        }
        T { all: Labels::new(), fields: vec![("[]".to_string(), of)] }
    }
    fn join(&mut self, o: &T) {
        self.all.extend(o.all.iter().cloned());
        for (k, t) in &o.fields {
            match self.fields.iter_mut().find(|f| f.0 == *k) {
                Some(f) => f.1.join(t),
                None => {
                    let at = self.fields.partition_point(|f| f.0 < *k);
                    self.fields.insert(at, (k.clone(), t.clone()));
                }
            }
        }
    }
    fn is_empty(&self) -> bool {
        self.all.is_empty() && self.fields.iter().all(|f| f.1.is_empty())
    }
    /// The same, with fields deeper than `DEPTH` made one value each.
    fn capped(&self, depth: usize) -> T {
        if depth >= DEPTH {
            return self.mashed();
        }
        T { all: self.all.clone(), fields: self.fields.iter().map(|(k, t)| (k.clone(), t.capped(depth + 1))).collect() }
    }
    /// Each label put through `f`: what it stands for (`Some`), or itself.
    fn swap(&self, f: &mut dyn FnMut(&String) -> Option<T>) -> T {
        let mut out = T::default();
        for l in &self.all {
            match f(l) {
                Some(t) => out.join(&t),
                None => {
                    out.all.insert(l.clone());
                }
            }
        }
        for (k, t) in &self.fields {
            let got = t.swap(f);
            if !got.is_empty() {
                out.join(&T { all: Labels::new(), fields: vec![(k.clone(), got)] });
            }
        }
        out
    }
}

/// What a `p:` label stands for, of what is handed for that parameter.
fn part_of(handed: &T, path: &[&str], mashed: bool) -> T {
    let mut t = handed.clone();
    for f in path {
        t = t.member(f);
    }
    if mashed {
        t.mashed()
    } else {
        t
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
    /// The random bytes used as a key somewhere (a label, or one of a call of it).
    keys: HashSet<String>,
    /// What of its parameters each unit uses as a key: `p:i` (all of it) or `p:i.f`.
    key_params: HashMap<String, BTreeSet<String>>,
    /// What the calls of each unit hand each parameter, of key bytes and random bytes.
    handed: HashMap<String, BTreeMap<usize, T>>,
    /// Where a parameter is first handed key bytes: the line, and what they are there.
    handed_at: HashMap<(String, usize), (Pos, String)>,
    /// The unit each place random bytes are made, and each call they are given back by, is in.
    owners: HashMap<String, String>,
    /// States, derives and resources.
    globals: HashMap<String, T>,
}

/// A step of the way key bytes went: where they were made (or the parameter they came in by),
/// or a name or a call they passed through.
struct Step {
    text: String,
    head: bool,
}

type Scope<'a> = HashMap<String, (T, Option<&'a Expr>)>;

struct Run<'a, 'b> {
    units: &'b HashMap<String, Unit<'a>>,
    components: &'b HashSet<String>,
    kit_components: &'b HashSet<String>,
    persist: &'b HashSet<String>,
    sources: &'b [PathBuf],
    facts: &'b mut Facts,
    /// The unit being read, and its locals (with what each was made of, to say the way).
    me: String,
    back: bool,
    env: Vec<Scope<'a>>,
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
/// `at` is where it is, `random` the label of random bytes made there.
fn crypto_gives(group: Option<&str>, m: &str, args: &[Expr], at: Pos, random: &str) -> T {
    let k = |what: &str| format!("k:{}|what `{what}` gave", at.0);
    let kf = |what: String| format!("k:{}|{what}", at.0);
    match (group, m) {
        (None, "hkdf") if options_say(args, 1, "as").is_none() => T::of(k("crypto.hkdf")),
        (None, "pbkdf2") => T::of(k("crypto.pbkdf2")),
        (None, "argon2id") if matches!(options_say(args, 2, "bytes"), Some(Expr::Bool(true))) => {
            T::of(k("crypto.argon2id(…, {bytes: true})"))
        }
        (None, "randomBytes" | "random") => T::of(random.to_string()),
        (Some("x25519"), "shared") => T::of(k("crypto.x25519.shared")),
        (Some("mlkem768"), "decaps") => T::of(k("crypto.mlkem768.decaps")),
        (Some("mlkem768"), "encaps") => T {
            all: Labels::new(),
            fields: vec![T::field("shared", kf("the `shared` of `crypto.mlkem768.encaps`".into()))],
        },
        (Some(g @ ("x25519" | "ed25519")), "keyPair") => T {
            all: Labels::new(),
            fields: vec![T::field("private", kf(format!("the `private` key of `crypto.{g}.keyPair`")))],
        },
        (Some("mlkem768"), "keyPair") => T {
            all: Labels::new(),
            fields: vec![
                T::field("decaps", kf("the `decaps` key of `crypto.mlkem768.keyPair`".into())),
                T::field("seed", kf("the `seed` of `crypto.mlkem768.keyPair`".into())),
            ],
        },
        _ => T::default(),
    }
}

/// The namespaces whose calls give a value made of what they are handed.
const MAKES_OF: &[&str] = &["bytes", "JSON", "json", "text", "Array", "Object", "String", "base64", "hex"];

/// The last place or call in a random label's name: `r:<pos>|<id>@<call>@<call>`.
fn last_mark(l: &str) -> &str {
    match l.rfind('@') {
        Some(at) => &l[at + 1..],
        None => l.split_once('|').map(|x| x.1).unwrap_or(l),
    }
}

/// The parts of an expression a value of it may be made of.
fn kids(e: &Expr) -> Vec<&Expr> {
    match e {
        Expr::Tpl(ps) => ps
            .iter()
            .filter_map(|p| match p {
                TplE::Code(c) => Some(c),
                _ => None,
            })
            .collect(),
        Expr::Member(o, _, _) => vec![&**o],
        Expr::Index(a, _) => vec![&**a],
        Expr::Call(c, args) => {
            let mut v: Vec<&Expr> = Vec::new();
            if let Expr::Member(o, _, _) = &**c {
                v.push(&**o);
            }
            v.extend(args.iter());
            v
        }
        Expr::Lambda(_, _, _, b) => vec![&**b],
        Expr::Unary(_, a) | Expr::Spread(a) | Expr::Typed(a, _) | Expr::Try(a) => vec![&**a],
        Expr::Bin(_, a, b) | Expr::Cond(_, a, b) | Expr::Else(a, b) => vec![&**a, &**b],
        Expr::Array(xs) => xs.iter().collect(),
        Expr::Object(fs) => fs.iter().map(|f| &f.1).collect(),
        _ => Vec::new(),
    }
}

impl<'a, 'b> Run<'a, 'b> {
    fn local(&self, n: &str) -> Option<&(T, Option<&'a Expr>)> {
        self.env.iter().rev().find_map(|s| s.get(n))
    }

    fn is_local(&self, n: &str) -> bool {
        self.local(n).is_some()
    }

    fn bind(&mut self, n: &str, t: T, def: Option<&'a Expr>) {
        if let Some(scope) = self.env.last_mut() {
            scope.insert(n.to_string(), (t, def));
        }
    }

    /// Where a position is, said from where the error is: `line 12`, or `file.mote:12`.
    fn line(&self, p: u32) -> String {
        let file = p / crate::parse::FILE_LINES;
        let line = p % crate::parse::FILE_LINES;
        if file == self.at.0 / crate::parse::FILE_LINES {
            return format!("line {line}");
        }
        match self.sources.get(file as usize).and_then(|f| f.file_name()) {
            Some(name) => format!("{}:{line}", name.to_string_lossy()),
            None => format!("line {line}"),
        }
    }

    /// Whether random bytes of this label are used as a key: these, or every call's of them.
    fn is_key(&self, l: &str) -> bool {
        let mut s = l;
        loop {
            if self.facts.keys.contains(s) {
                return true;
            }
            match s.rfind('@') {
                Some(at) => s = &s[..at],
                None => return false,
            }
        }
    }

    /// The labels of `t` with this unit's parameters put as what its calls hand them.
    fn concrete(&self, t: &T) -> T {
        let handed = self.facts.handed.get(&self.me);
        t.swap(&mut |l| {
            let (i, path, mashed) = param(l)?;
            Some(handed.and_then(|h| h.get(&i)).map(|h| part_of(h, &path, mashed)).unwrap_or_default())
        })
    }

    /// What a label says, where it is key bytes here.
    fn label_why(&self, l: &str) -> Option<String> {
        if let Some(w) = l.strip_prefix("k:") {
            let (p, what) = w.split_once('|')?;
            return Some(format!("{what} ({})", self.line(p.parse().ok()?)));
        }
        if l.starts_with("r:") && self.is_key(l) {
            let p: u32 = l[2..].split_once('|')?.0.parse().ok()?;
            return Some(format!("random bytes that this program uses as a key ({})", self.line(p)));
        }
        None
    }

    /// What the parameter `i` of this unit is, where some call hands it key bytes.
    fn param_why(&self, i: usize) -> String {
        let name = self.units.get(&self.me).and_then(|u| u.params.get(i)).cloned().unwrap_or_default();
        let at = match self.facts.handed_at.get(&(self.me.clone(), i)) {
            Some((p, what)) => format!(" ({}: {what})", self.line(p.0)),
            None => String::new(),
        };
        format!("`{name}`, which is handed key bytes where `{}` is called{at}", self.me)
    }

    /// Whether these labels hold key bytes, here, and the clearest thing to say of them.
    fn why(&self, t: &T) -> Option<String> {
        let flat = t.flat();
        // (A label of the source itself is the clearest to name.)
        for l in &flat {
            if l.starts_with("k:") {
                return self.label_why(l);
            }
        }
        for l in &flat {
            if let Some(w) = self.label_why(l) {
                return Some(w);
            }
        }
        for l in &flat {
            if let Some((i, _, _)) = param(l) {
                let c = self.concrete(&T::of(l.clone()));
                if c.flat().iter().any(|x| self.label_why(x).is_some()) {
                    return Some(self.param_why(i));
                }
            }
        }
        None
    }

    /// The way key bytes went to make `e`'s value: from where they were made to `e`.
    fn trace(&mut self, e: &'a Expr, depth: usize) -> Vec<Step> {
        let t = self.eval(e);
        let Some(why) = self.why(&t) else { return Vec::new() };
        if depth > 12 {
            return Vec::new();
        }
        let head = |text: String| vec![Step { text, head: true }];
        match e {
            Expr::Id(n, _) => {
                if let Some((t, def)) = self.local(n).cloned() {
                    if def.is_none() {
                        if let Some(i) = t.all.iter().find_map(|l| param(l).map(|x| x.0)) {
                            return head(self.param_why(i));
                        }
                    }
                    let mut v = match def {
                        Some(d) if !matches!(d, Expr::Id(m, _) if m == n) => self.trace(d, depth + 1),
                        _ => Vec::new(),
                    };
                    v.push(Step { text: format!("`{n}`"), head: false });
                    return v;
                }
                vec![Step { text: format!("`{n}`"), head: false }]
            }
            Expr::Member(o, f, _) => {
                if matches!(f.as_str(), "first" | "second") && matches!(&**o, Expr::Member(_, p, _) if p == "prf") {
                    return head(why);
                }
                let mut v = self.trace(o, depth + 1);
                if v.is_empty() {
                    return head(why);
                }
                if let Some(last) = v.last_mut() {
                    if !last.head && last.text.starts_with('`') && !last.text.contains('(') {
                        last.text = format!("{}.{f}`", last.text.trim_end_matches('`'));
                    }
                }
                v
            }
            Expr::Call(c, args) => {
                let crypto = |x: &Expr, me: &Self| matches!(x, Expr::Id(n, _) if n == "crypto" && !me.is_local(n));
                match &**c {
                    Expr::Member(o, _, _)
                        if crypto(o, self) || matches!(&**o, Expr::Member(top, _, _) if crypto(top, self)) =>
                    {
                        return head(why);
                    }
                    Expr::Id(f, _) if !self.is_local(f) && self.units.contains_key(f) => {
                        let ts: Vec<T> = args.iter().map(|a| self.eval(a)).collect();
                        let gives = self.facts.gives.get(f).cloned().unwrap_or_default();
                        for (i, a) in args.iter().enumerate() {
                            let mut only = vec![T::default(); ts.len()];
                            only[i] = ts[i].clone();
                            // (What the call gives of this argument alone.)
                            let got = gives.swap(&mut |l| {
                                Some(param(l).map(|(j, path, m)| part_of(&only[j], &path, m)).unwrap_or_default())
                            });
                            if self.why(&got).is_some() {
                                let mut v = self.trace(a, depth + 1);
                                v.push(Step { text: format!("`{f}(…)` (its argument {})", i + 1), head: false });
                                return v;
                            }
                        }
                        return vec![Step { text: why, head: true }, Step { text: format!("`{f}(…)`"), head: false }];
                    }
                    _ => {}
                }
                self.first_kid(e, depth)
            }
            _ => self.first_kid(e, depth),
        }
    }

    /// The way of the first part of `e` that holds key bytes.
    fn first_kid(&mut self, e: &'a Expr, depth: usize) -> Vec<Step> {
        for k in kids(e) {
            let t = self.eval(k);
            if self.why(&t).is_some() {
                return self.trace(k, depth + 1);
            }
        }
        Vec::new()
    }

    /// Says it, where `t` holds key bytes: `what` is the place, `e` the value's expression (to say
    /// the way), and `arg` which of how many arguments it is.
    fn sink(&mut self, t: &T, what: &str, e: Option<&'a Expr>, arg: Option<(usize, usize)>) {
        if self.say.is_none() {
            return;
        }
        let Some(why) = self.why(t) else { return };
        let at = self.at;
        let said = self.say.take();
        let steps = e.map(|e| self.trace(e, 0)).unwrap_or_default();
        self.say = said;
        self.at = at;
        // (Where they were made is said of the value itself: a step's own may be another field's.)
        let mut way: Vec<String> = vec![why];
        way.extend(steps.into_iter().filter(|s| !s.head).map(|s| s.text));
        way.dedup();
        let mut msg = format!("{what} key bytes: {}", way.join(" → "));
        if let Some((i, n)) = arg.filter(|a| a.1 > 1) {
            msg.push_str(&format!(", in argument {} of {n}", i + 1));
        }
        // (Only some fields of it: which.)
        let c = self.concrete(t);
        if self.why(&T::whole(c.all.clone())).is_none() {
            let hot: Vec<String> =
                c.fields.iter().filter(|(_, t)| self.why(t).is_some()).map(|(k, _)| format!("`{k}`")).collect();
            if !hot.is_empty() {
                let s = if hot.len() == 1 { "" } else { "s" };
                msg.push_str(&format!(", in its field{s} {}", hot.join(", ")));
            }
        }
        if let Some(errs) = self.say.as_deref_mut() {
            errs.push(Diag::new(at, "H460", &msg).fix(FIX));
        }
    }

    /// The labels of `t` that are random bytes or this unit's parameters, used as a key.
    fn keyed(&mut self, t: &T) {
        for l in t.flat() {
            if l.starts_with("r:") {
                self.facts.keys.insert(l);
            } else if param(&l).is_some() {
                let p = l.trim_end_matches('*').to_string();
                self.facts.key_params.entry(self.me.clone()).or_default().insert(p);
            }
        }
    }

    /// A state written: what it now may hold, and a `persist` one said.
    fn written(&mut self, state: &str, t: &T, e: Option<&'a Expr>) {
        let c = self.concrete(t);
        self.facts.globals.entry(state.to_string()).or_default().join(&c.capped(0));
        if self.persist.contains(state) {
            self.sink(t, &format!("the `persist` state `{state}` would keep, in the clear,"), e, None);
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

    /// A call of a unit of the program: what it gives, in this call's terms. `site` names the
    /// call; `exprs` are what it hands, where they are written as arguments.
    fn call_unit(&mut self, name: &str, args: &[T], site: String, exprs: &[Option<&'a Expr>]) -> T {
        let door = self.units.get(name).is_some_and(|u| u.door);
        let n = args.len();
        for (i, a) in args.iter().enumerate() {
            if door && !self.back {
                let e = exprs.get(i).copied().flatten();
                self.sink(
                    a,
                    &format!("`{name}` is a `server fn`: this call would send to the back end"),
                    e,
                    Some((i, n)),
                );
                continue;
            }
            let c = self.concrete(a);
            if !c.is_empty() {
                self.facts.handed.entry(name.to_string()).or_default().entry(i).or_default().join(&c.capped(0));
                let k = (name.to_string(), i);
                if !self.facts.handed_at.contains_key(&k) {
                    if let Some(w) = self.why(a) {
                        self.facts.handed_at.insert(k, (self.at, w));
                    }
                }
            }
            let paths = self.facts.key_params.get(name).cloned().unwrap_or_default();
            for p in paths {
                if let Some((j, path, _)) = param(&p) {
                    if j == i {
                        let used = part_of(a, &path, false);
                        self.keyed(&used);
                    }
                }
            }
        }
        let Some(gives) = self.facts.gives.get(name).cloned() else { return T::default() };
        // Random bytes made in the fn (or by a call in it) are this call's own.
        let owners = &self.facts.owners;
        let out = gives.swap(&mut |l| {
            if let Some((i, path, mashed)) = param(l) {
                return Some(args.get(i).map(|a| part_of(a, &path, mashed)).unwrap_or_default());
            }
            let own = owners.get(last_mark(l)).is_some_and(|o| o == name);
            (l.starts_with("r:") && own && l.matches('@').count() < 4).then(|| T::of(format!("{l}@{site}")))
        });
        let me = self.me.clone();
        self.facts.owners.entry(site).or_insert(me);
        out
    }

    fn eval(&mut self, e: &'a Expr) -> T {
        match e {
            Expr::Id(n, _) => {
                if let Some((t, _)) = self.local(n) {
                    return t.clone();
                }
                self.facts.globals.get(n).cloned().unwrap_or_default()
            }
            Expr::Tpl(ps) => {
                let mut out = T::default();
                for p in ps {
                    if let TplE::Code(c) = p {
                        out.all.extend(self.eval(c).mash());
                    }
                }
                out
            }
            Expr::Member(o, f, _) => {
                let t = self.eval(o);
                if f == "length" {
                    return T::default();
                }
                let mut out = t.member(f);
                // (A passkey's PRF output: `made.prf.first`.)
                if matches!(f.as_str(), "first" | "second") && matches!(&**o, Expr::Member(_, p, _) if p == "prf") {
                    out.all.insert(format!("k:{}|a passkey's PRF output (`prf.{f}`)", self.at.0));
                }
                out
            }
            Expr::Index(a, i) => {
                self.eval(i);
                self.eval(a).member("[]")
            }
            Expr::Call(c, args) => self.call(e, c, args),
            Expr::Lambda(ps, _, _, body) => {
                let mut scope = HashMap::new();
                for p in ps {
                    scope.insert(p.clone(), (T::default(), None));
                }
                self.env.push(scope);
                let t = self.eval(body);
                self.env.pop();
                t.mashed()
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
                    out = out.mashed();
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
                // (A list keeps its elements' fields apart: `[{id, key}]`.)
                let mut el = T::default();
                for x in xs {
                    match x {
                        Expr::Spread(inner) => {
                            let t = self.eval(inner);
                            el.join(&t.member("[]"));
                        }
                        _ => {
                            let t = self.eval(x);
                            el.join(&t);
                        }
                    }
                }
                T::list(el)
            }
            Expr::Object(fs) => {
                let mut out = T::default();
                for (k, v) in fs {
                    let t = self.eval(v);
                    if k.is_empty() {
                        // (`{...other}`: its fields, and whatever is on all of it.)
                        out.join(&t);
                    } else if !t.is_empty() {
                        out.join(&T { all: Labels::new(), fields: vec![(k.clone(), t)] });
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

    fn call(&mut self, e: &'a Expr, c: &'a Expr, args: &'a [Expr]) -> T {
        let ts: Vec<T> = args.iter().map(|a| self.eval(a)).collect();
        let all_of = |ts: &[T]| {
            let mut l = Labels::new();
            for t in ts {
                l.extend(t.mash());
            }
            T::whole(l)
        };
        let n = args.len();
        match c {
            Expr::Id(name, _) if !self.is_local(name) => {
                let place = match name.as_str() {
                    "log" => Some("`log` would write out"),
                    "toast" => Some("`toast` would show"),
                    "fail" => Some("`fail` would say, in its words or its data,"),
                    _ => None,
                };
                if let Some(place) = place {
                    for (i, t) in ts.iter().enumerate() {
                        self.sink(t, place, Some(&args[i]), Some((i, n)));
                    }
                }
                if name == "String" {
                    return all_of(&ts);
                }
                if self.units.contains_key(name) && !self.components.contains(name) {
                    let exprs: Vec<Option<&'a Expr>> = args.iter().map(Some).collect();
                    return self.call_unit(name, &ts, format!("{:p}", e as *const Expr), &exprs);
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
                    let id = format!("{:p}", e as *const Expr);
                    if matches!(m.as_str(), "randomBytes" | "random") && !self.facts.owners.contains_key(&id) {
                        self.facts.owners.insert(id.clone(), self.me.clone());
                    }
                    return crypto_gives(group, m, args, self.at, &format!("r:{}|{id}", self.at.0));
                }
                if let Expr::Id(ns, _) = &**o {
                    if !self.is_local(ns) && !self.facts.globals.contains_key(ns) {
                        match (ns.as_str(), m.as_str()) {
                            ("log", _) => {
                                for (i, t) in ts.iter().enumerate() {
                                    self.sink(t, &format!("`log.{m}` would write out"), Some(&args[i]), Some((i, n)));
                                }
                                return T::default();
                            }
                            ("store" | "db", "set") => {
                                if let Some(t) = ts.get(1) {
                                    let t = t.clone();
                                    self.sink(&t, &format!("`{ns}.set` would keep, in the clear,"), args.get(1), None);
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
                let of = self.eval(o);
                let mut out = match m.as_str() {
                    // (What keeps a list a list, and what picks one of it.)
                    "filter" | "slice" | "sort" | "reverse" | "toSorted" | "toReversed" => of.clone(),
                    "concat" => {
                        let mut out = of.clone();
                        for t in &ts {
                            out.join(&T::list(t.member("[]")));
                        }
                        out
                    }
                    "find" | "findLast" | "at" | "pop" | "shift" => of.member("[]"),
                    _ => {
                        let mut out = of.mashed();
                        out.all.extend(all_of(&ts).all);
                        out
                    }
                };
                // (A lambda handed to `filter` or `sort` gives a test or an order, not an element.)
                if matches!(m.as_str(), "slice" | "at") {
                    out.all.extend(all_of(&ts).all);
                }
                if let Some(s) = self.state_of(o) {
                    let handed = all_of(&ts);
                    if !handed.is_empty() {
                        let hot = args.iter().zip(&ts).find(|(_, t)| self.why(t).is_some()).map(|x| x.0);
                        self.written(&s, &handed, hot);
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

    fn stmts(&mut self, ss: &'a [Stmt]) {
        for s in ss {
            match s {
                Stmt::Let(n, e, pos) => {
                    self.at = *pos;
                    let t = self.eval(e);
                    self.bind(n, t, Some(e));
                }
                Stmt::Assign(target, _, e, pos) => {
                    self.at = *pos;
                    let t = self.eval(e);
                    if let Expr::Id(n, _) = target {
                        if let Some(scope) = self.env.iter_mut().rev().find(|s| s.contains_key(n)) {
                            scope.get_mut(n).unwrap().0.join(&t);
                            continue;
                        }
                    }
                    if let Some(state) = self.state_of(target) {
                        let t = if matches!(target, Expr::Id(..)) { t } else { t.mashed() };
                        self.written(&state, &t, Some(e));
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
                Stmt::For(v, e, b, _) => {
                    let t = self.eval(e).member("[]");
                    // (Twice: what a turn of the loop leaves is there for the next.)
                    for _ in 0..2 {
                        self.env.push(HashMap::from([(v.clone(), (t.clone(), Some(e)))]));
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

    fn block(&mut self, ss: &'a [Stmt]) {
        self.env.push(HashMap::new());
        self.stmts(ss);
        self.env.pop();
    }

    fn el(&mut self, el: &'a El) {
        self.at = el.pos;
        let user = self.components.contains(&el.tag);
        let kit = self.kit_components.contains(&el.tag);
        if let Some(t) = &el.text {
            let v = self.eval(t);
            self.sink(&v, &format!("`{}` would show", el.tag), Some(t), None);
        }
        let params: Vec<String> = if user { self.units[&el.tag].params.to_vec() } else { Vec::new() };
        let mut handed: Vec<T> = vec![T::default(); params.len()];
        let mut exprs: Vec<Option<&'a Expr>> = vec![None; params.len()];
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
                Some(i) => {
                    handed[i] = t;
                    exprs[i] = Some(&a.val);
                }
                None => {
                    let what = if kit {
                        format!("`{}` would show", el.tag)
                    } else {
                        format!("`{}={}` would show", el.tag, a.name)
                    };
                    self.sink(&t, &what, Some(&a.val), None)
                }
            }
        }
        if user {
            let _ = self.call_unit(&el.tag, &handed, format!("{:p}", el as *const El), &exprs);
        }
        self.nodes(&el.children);
    }

    fn nodes(&mut self, ns: &'a [Node]) {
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
                    self.bind(name, t, Some(e));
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
                    let t = self.eval(iter).member("[]");
                    let mut scope = HashMap::from([(var.clone(), (t, Some(iter)))]);
                    if let Some(i) = idx {
                        scope.insert(i.clone(), (T::default(), None));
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
pub fn check(body: &Body, kit: u32, sources: &[PathBuf], errs: &mut Vec<Diag>) {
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
                            door: matches!(*thread, 3 | 4 | crate::ast::SERVER_OFF),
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
    let ctx =
        Ctx { units: &units, components: &components, kit_components: &kit_components, persist: &persist, sources };
    // Until nothing more is learned (each pass only adds), then once more to say what was found.
    for _ in 0..40 {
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
    sources: &'b [PathBuf],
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
            sources: self.sources,
            facts,
            me: me.to_string(),
            back,
            env: vec![params.iter().enumerate().map(|(i, p)| (p.clone(), (T::of(format!("p:{i}")), None))).collect()],
            ret: T::default(),
            at,
            say,
        }
    }

    /// One reading of the whole program: the states, derives and resources, each unit, the page.
    fn pass(
        &self,
        facts: &mut Facts,
        tops: &[&'a Item],
        names: &[&String],
        body: &'a Body,
        mut say: Option<&mut Vec<Diag>>,
    ) {
        for it in tops {
            let (name, e, pos) = match it {
                Item::State { name, init, pos, .. } => (name, init, *pos),
                Item::Derive { name, expr, pos } | Item::Resource { name, expr, pos, .. } => (name, expr, *pos),
                _ => continue,
            };
            let mut run = self.run(facts, "", false, &[], pos, say.as_deref_mut());
            let got = run.eval(e);
            if self.persist.contains(name.as_str()) {
                run.sink(&got, &format!("the `persist` state `{name}` would keep, in the clear,"), Some(e), None);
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
                facts.gives.entry((*name).clone()).or_default().join(&gives.capped(0));
            }
        }
        let mut run = self.run(facts, "", false, &[], (0, 0), say.as_deref_mut());
        run.nodes(&body.view);
    }
}
