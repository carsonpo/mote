//! `mote check --access`: who may do what.
//!
//! Every door into a program's back end, with its rule, in words: each model's operations
//! as a page may ask for them (`read`, `add`, `change`, `remove`), each `server fn` with
//! its `requires` and the models it reads and writes, each `server route`, the guard of
//! the call rooms, and the doors the runtime keeps itself (`auth.*`, `notify.*`, files).
//! Then a list, "Worth a look": facts a reader would want to see side by side, such as a
//! model a page may write directly that a `server fn` also writes. Each is a fact about
//! the source, never a verdict: whether a rule is the right one is a person's to say.
//!
//! It only reads: `survey` is given the program as the build left it and makes a `Report`;
//! `text` and `json` write one out. Nothing here changes what a program compiles to.

use crate::api::Json;
use crate::ast::*;
use crate::model::{show, Info, Schema, READS, WRITES};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

/// A program as its build left it, kept for this report.
pub struct Program {
    pub body: Body,
    /// The source that holds the built-in components (0: none).
    pub kit: u32,
    /// Every fn the back end holds, and those of them the page does not.
    pub needs: HashSet<String>,
    pub only: HashSet<String>,
    /// The parts of the runtime the back end carries that open doors of their own:
    /// `AUTH`, `NOTE`, `FILE`, `LIVE`, `RTS`, `PEER`.
    pub parts: Vec<&'static str>,
}

// ---- A rule, read

/// One side of a comparison in a rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Val {
    Me,
    Field(String),
    /// `channel.workspace`: a field of the row a reference points at.
    Ref(String, String),
    /// A value written out, as it was written.
    Lit(String),
}

/// A rule's test, by what each part of it asks.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Who {
    Anyone,
    Nobody,
    /// `me != none` (true), `me == none` (false).
    Signed(bool),
    /// `owner == me`, `channel.owner == me`.
    Own(Val),
    /// `exists(Model, {field: values…})`. Tests of one model that differ in one written-out
    /// value are one test with several values (`role: "owner" or "admin"`).
    Exists(String, Vec<(String, Vec<Val>)>),
    /// `field == value`: of the row alone.
    Is(String, String),
    /// `me.email == …`, `me.email in …`: whose address is one of these (in words: "in the
    /// setting SHOP_ADMINS", "\"ada@shop.example\"").
    Address(String),
    /// Anything else of the row alone, as written.
    Row(String),
    And(Vec<Who>),
    Or(Vec<Who>),
    Not(Box<Who>),
}

fn is_me(e: &Expr) -> bool {
    matches!(e, Expr::Id(n, _) if n == "me")
}

fn val(e: &Expr) -> Val {
    match e {
        Expr::Id(n, _) if n == "me" => Val::Me,
        Expr::Id(n, _) => Val::Field(n.clone()),
        Expr::Member(o, f, false) if matches!(&**o, Expr::Id(..)) => match &**o {
            Expr::Id(r, _) => Val::Ref(r.clone(), f.clone()),
            _ => Val::Lit(show(e)),
        },
        e => Val::Lit(show(e)),
    }
}

fn literal(e: &Expr) -> bool {
    matches!(e, Expr::Num(_) | Expr::Str(_) | Expr::Bool(_) | Expr::None | Expr::Unary("-", _))
}

fn and(parts: Vec<Who>) -> Who {
    let mut all: Vec<Who> = Vec::new();
    for p in parts {
        match p {
            Who::And(xs) => xs.into_iter().for_each(|x| {
                if !all.contains(&x) {
                    all.push(x)
                }
            }),
            Who::Anyone => {}
            Who::Nobody => return Who::Nobody,
            p => {
                if !all.contains(&p) {
                    all.push(p)
                }
            }
        }
    }
    match all.len() {
        0 => Who::Anyone,
        1 => all.remove(0),
        _ => Who::And(all),
    }
}

fn or(parts: Vec<Who>) -> Who {
    let mut all: Vec<Who> = Vec::new();
    for p in parts {
        match p {
            Who::Or(xs) => all.extend(xs),
            Who::Nobody => {}
            Who::Anyone => return Who::Anyone,
            p => all.push(p),
        }
    }
    // Two tests of one model that differ in one value written out are one test.
    let mut i = 0;
    while i < all.len() {
        let mut j = i + 1;
        while j < all.len() {
            let merged = match (&all[i], &all[j]) {
                (Who::Exists(ma, pa), Who::Exists(mb, pb)) if ma == mb && pa.len() == pb.len() => {
                    let differ: Vec<&(String, Vec<Val>)> = pa.iter().filter(|p| !pb.iter().any(|q| q == *p)).collect();
                    let other = differ.first().and_then(|d| pb.iter().find(|q| q.0 == d.0));
                    match (differ.len(), other) {
                        (0, _) => Some(all[i].clone()),
                        (1, Some(o)) if differ[0].1.iter().chain(&o.1).all(|v| matches!(v, Val::Lit(_))) => {
                            let key = differ[0].0.clone();
                            let mut pairs = pa.clone();
                            for p in pairs.iter_mut().filter(|p| p.0 == key) {
                                for v in &o.1 {
                                    if !p.1.contains(v) {
                                        p.1.push(v.clone());
                                    }
                                }
                            }
                            Some(Who::Exists(ma.clone(), pairs))
                        }
                        _ => None,
                    }
                }
                (a, b) if a == b => Some(a.clone()),
                _ => None,
            };
            match merged {
                Some(m) => {
                    all[i] = m;
                    all.remove(j);
                }
                None => j += 1,
            }
        }
        i += 1;
    }
    match all.len() {
        0 => Who::Nobody,
        1 => all.remove(0),
        _ => Who::Or(all),
    }
}

fn not(w: Who) -> Who {
    match w {
        Who::Anyone => Who::Nobody,
        Who::Nobody => Who::Anyone,
        Who::Signed(b) => Who::Signed(!b),
        Who::Not(x) => *x,
        w => Who::Not(Box::new(w)),
    }
}

/// A rule's test, read. (`model::rule` has already refused what a rule cannot say.)
/// What `me.email` is compared with, in words.
fn address_words(e: &Expr) -> String {
    match e {
        Expr::Call(c, args) => match (&**c, &args[..]) {
            (Expr::Id(n, _), [Expr::Str(k)]) if n == "setting" => format!("the setting {k}"),
            (Expr::Member(..), [Expr::Str(k)]) => format!("in the setting {k}"),
            _ => show(e),
        },
        Expr::Array(xs) => format!("one of {}", xs.iter().map(show).collect::<Vec<_>>().join(", ")),
        e => show(e),
    }
}

fn who(e: &Expr) -> Who {
    match e {
        Expr::Bin(op @ ("==" | "!="), a, b) if crate::guard::is_email(a) || crate::guard::is_email(b) => {
            let other = if crate::guard::is_email(a) { b } else { a };
            let w = Who::Address(address_words(other));
            if *op == "!=" {
                not(w)
            } else {
                w
            }
        }
        Expr::Bin("in", a, b) if crate::guard::is_email(a) => Who::Address(address_words(b)),
        Expr::Bin("&&", a, b) => and(vec![who(a), who(b)]),
        Expr::Bin("||", a, b) => or(vec![who(a), who(b)]),
        Expr::Unary("!", a) => not(who(a)),
        Expr::Bin(op @ ("==" | "!="), a, b) => {
            let (x, y) = if is_me(a) { (&**b, &**a) } else { (&**a, &**b) };
            let w = if is_me(y) {
                match x {
                    Expr::None => Who::Signed(false),
                    Expr::Id(n, _) if n == "me" => Who::Anyone,
                    x => match val(x) {
                        v @ (Val::Field(_) | Val::Ref(..)) => Who::Own(v),
                        _ => Who::Row(show(e)),
                    },
                }
            } else {
                match (x, y) {
                    (Expr::Id(f, _), l) | (l, Expr::Id(f, _)) if literal(l) => Who::Is(f.clone(), show(l)),
                    _ if *op == "==" => Who::Row(show(e)),
                    _ => return Who::Row(show(e)),
                }
            };
            if *op == "!=" {
                not(w)
            } else {
                w
            }
        }
        Expr::Call(c, args) if matches!(&**c, Expr::Id(n, _) if n == "exists") => match (args.first(), args.get(1)) {
            (Some(Expr::Id(m, _)), Some(Expr::Object(fs))) => {
                Who::Exists(m.clone(), fs.iter().map(|(k, v)| (k.clone(), vec![val(v)])).collect())
            }
            _ => Who::Row(show(e)),
        },
        Expr::Bool(true) => Who::Anyone,
        Expr::Bool(false) => Who::Nobody,
        e => Who::Row(show(e)),
    }
}

/// Whether a test asks about who is calling (and not only about the data).
fn person(w: &Who) -> bool {
    match w {
        Who::Signed(_) | Who::Own(_) | Who::Address(_) => true,
        Who::Exists(_, pairs) => pairs.iter().any(|p| p.1.contains(&Val::Me)),
        Who::And(xs) | Who::Or(xs) => xs.iter().any(person),
        Who::Not(x) => person(x),
        _ => false,
    }
}

/// One part of a test and whether it is to hold (true) or not to.
type Lit = (Who, bool);
/// A test as alternatives, each a set of parts that must all hold.
type Dnf = Vec<BTreeSet<Lit>>;

const MOST: usize = 200;

/// A test as alternatives (None: too many to say).
fn dnf(w: &Who, yes: bool) -> Option<Dnf> {
    let product = |all: Vec<Dnf>| -> Option<Dnf> {
        let mut out: Dnf = vec![BTreeSet::new()];
        for d in all {
            let mut next = Vec::new();
            for a in &out {
                for b in &d {
                    let mut c = a.clone();
                    c.extend(b.iter().cloned());
                    if !impossible(&c) && !next.contains(&c) {
                        next.push(c);
                    }
                }
            }
            if next.len() > MOST {
                return None;
            }
            out = next;
        }
        Some(out)
    };
    let union = |all: Vec<Dnf>| -> Option<Dnf> {
        let mut out: Dnf = Vec::new();
        for d in all {
            for c in d {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
        (out.len() <= MOST).then_some(out)
    };
    let each = |xs: &[Who], yes: bool| xs.iter().map(|x| dnf(x, yes)).collect::<Option<Vec<Dnf>>>();
    match w {
        Who::Anyone => Some(if yes { vec![BTreeSet::new()] } else { Vec::new() }),
        Who::Nobody => Some(if yes { Vec::new() } else { vec![BTreeSet::new()] }),
        Who::And(xs) if yes => product(each(xs, true)?),
        Who::And(xs) => union(each(xs, false)?),
        Who::Or(xs) if yes => union(each(xs, true)?),
        Who::Or(xs) => product(each(xs, false)?),
        Who::Not(x) => dnf(x, !yes),
        Who::Signed(b) => Some(vec![BTreeSet::from([(Who::Signed(true), *b == yes)])]),
        atom => Some(vec![BTreeSet::from([(atom.clone(), yes)])]),
    }
}

/// Parts that cannot hold together: a part and its opposite, or one field equal to two values.
fn impossible(c: &BTreeSet<Lit>) -> bool {
    c.iter().any(|(a, yes)| {
        c.contains(&(a.clone(), !*yes))
            || matches!(a, Who::Is(f, v) if *yes && c.iter().any(|(b, y)| *y && matches!(b, Who::Is(g, u) if g == f && u != v)))
    })
}

/// The alternatives with only what they ask of the person: what they ask of the data is
/// taken as met. (So two rules are compared by who they admit, whatever the row.)
fn people(d: &Dnf) -> Dnf {
    let mut out: Dnf = Vec::new();
    for c in d {
        let kept: BTreeSet<Lit> = c.iter().filter(|(a, _)| person(a)).cloned().collect();
        if !out.contains(&kept) {
            out.push(kept);
        }
    }
    out
}

/// Whether part `a` holding means part `b` holds.
fn implies(a: &Lit, b: &Lit) -> bool {
    if a == b {
        return true;
    }
    if !a.1 || !b.1 {
        return false;
    }
    match (&a.0, &b.0) {
        // (Whoever a row names, or has a row of their own, is signed in.)
        (x, Who::Signed(true)) => person(x),
        (Who::Exists(ma, pa), Who::Exists(mb, pb)) => {
            ma == mb && pb.iter().all(|(k, vb)| pa.iter().any(|(j, va)| j == k && va.iter().all(|v| vb.contains(v))))
        }
        _ => false,
    }
}

/// Whether everyone `a` admits, `b` admits too.
fn within(a: &Dnf, b: &Dnf) -> bool {
    a.iter().all(|ca| b.iter().any(|cb| cb.iter().all(|lb| ca.iter().any(|la| implies(la, lb)))))
}

// ---- A rule, in words

fn val_words(key: &str, v: &Val) -> String {
    match v {
        Val::Me => "me".into(),
        Val::Field(f) if f == key => "this row's".into(),
        Val::Field(f) => format!("this row's {f}"),
        Val::Ref(r, f) => format!("this row's {r}.{f}"),
        Val::Lit(l) => l.clone(),
    }
}

/// The fields of each model that some rule of the program tests against a written-out value
/// in an `exists`: what a test of that model that leaves one out does not ask.
type Tested = BTreeMap<String, BTreeSet<String>>;

fn gather_tested(w: &Who, out: &mut Tested) {
    match w {
        Who::Exists(m, pairs) => {
            for (k, vs) in pairs {
                if vs.iter().all(|v| matches!(v, Val::Lit(_))) {
                    out.entry(m.clone()).or_default().insert(k.clone());
                }
            }
        }
        Who::And(xs) | Who::Or(xs) => xs.iter().for_each(|x| gather_tested(x, out)),
        Who::Not(x) => gather_tested(x, out),
        _ => {}
    }
}

fn exists_words(m: &str, pairs: &[(String, Vec<Val>)], tested: &Tested) -> String {
    let pin: Vec<&str> = pairs.iter().filter(|p| p.1.contains(&Val::Me)).map(|p| p.0.as_str()).collect();
    let rest: Vec<String> = pairs
        .iter()
        .filter(|p| !p.1.contains(&Val::Me))
        .map(|(k, vs)| format!("{k}: {}", vs.iter().map(|v| val_words(k, v)).collect::<Vec<_>>().join(" or ")))
        .collect();
    let with = if rest.is_empty() { String::new() } else { format!(" with {}", rest.join(", ")) };
    if pin.is_empty() {
        return format!("a row of `{m}` exists{with}");
    }
    let missing: Vec<&str> = tested
        .get(m)
        .map(|t| t.iter().filter(|f| !pairs.iter().any(|p| &p.0 == *f)).map(|f| f.as_str()).collect())
        .unwrap_or_default();
    let not = if missing.is_empty() { String::new() } else { format!(" [not tested here: {}]", missing.join(", ")) };
    format!("whoever has a `{m}` row ({}: me){with}{not}", pin.join(", "))
}

fn simple(text: &str) -> bool {
    text.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
}

/// One alternative of a test: who, and then what of the row.
fn part_words(w: &Who, tested: &Tested) -> String {
    let parts: Vec<&Who> = match w {
        Who::And(xs) => xs.iter().collect(),
        w => vec![w],
    };
    let one = |w: &Who| -> String {
        match w {
            Who::Anyone => "anyone, signed in or not".into(),
            Who::Nobody => "nobody".into(),
            Who::Signed(true) => "anyone signed in".into(),
            Who::Signed(false) => "only someone not signed in".into(),
            Who::Own(Val::Ref(r, f)) => format!("the `{f}` of the row's `{r}`"),
            Who::Own(v) => format!("the row's own `{}`", val_words("", v).replace("this row's ", "")),
            Who::Exists(m, pairs) => exists_words(m, pairs, tested),
            Who::Is(f, v) => format!("{f} == {v}"),
            Who::Address(w) => format!("whoever's address is {w}"),
            Who::Row(t) => t.clone(),
            Who::Not(x) => match &**x {
                Who::Own(Val::Ref(r, f)) => format!("anyone but the `{f}` of the row's `{r}`"),
                Who::Own(v) => format!("anyone but the row's own `{}`", val_words("", v).replace("this row's ", "")),
                Who::Is(f, v) => format!("{f} != {v}"),
                Who::Address(w) => format!("anyone signed in whose address is not {w}"),
                Who::Row(t) if simple(t) => format!("!{t}"),
                Who::Row(t) => format!("!({t})"),
                Who::Exists(m, pairs) => format!("not: {}", exists_words(m, pairs, tested)),
                x => format!("not ({})", words(x, tested).join(" or ")),
            },
            Who::Or(xs) => format!("({})", xs.iter().map(|x| part_words(x, tested)).collect::<Vec<_>>().join(" or ")),
            Who::And(_) => part_words(w, tested),
        }
    };
    let (asked, data): (Vec<&Who>, Vec<&Who>) = parts.into_iter().partition(|p| person(p));
    let mut said = if asked.is_empty() {
        match w {
            Who::Anyone | Who::Nobody => return one(w),
            _ => "anyone (nothing here asks who)".to_string(),
        }
    } else {
        asked.iter().map(|p| one(p)).collect::<Vec<_>>().join(" and ")
    };
    if !data.is_empty() {
        said.push_str(&format!(", when {}", data.iter().map(|p| one(p)).collect::<Vec<_>>().join(" and ")));
    }
    said
}

/// A test in words: one line for each alternative.
fn words(w: &Who, tested: &Tested) -> Vec<String> {
    match w {
        Who::Or(xs) => xs.iter().map(|x| part_words(x, tested)).collect(),
        w => vec![part_words(w, tested)],
    }
}

// ---- What the report holds

#[derive(Clone)]
struct Rule {
    op: &'static str,
    /// `change text, edited if …`: the fields it is for (none named: any).
    fields: Vec<String>,
    /// As written: `anyone`, or `if …`.
    text: String,
    who: Who,
    /// `change if a then b`: the second test, as written and read.
    then: Option<(String, Who)>,
    /// The test with every `rule` it names written out, when it names one.
    out: Option<String>,
    at: String,
}

struct FieldRow {
    name: String,
    ty: String,
    marks: Vec<String>,
}

struct Hook {
    when: String,
    op: String,
    at: String,
    refuses: bool,
}

/// A model operation the back end's own code makes: the fn it is in, the operation, and
/// whether it asked as the caller (`T.as(me)`: under the rules).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Use {
    by: String,
    op: String,
    as_me: bool,
}

struct ModelRow {
    name: String,
    at: String,
    readonly: bool,
    fields: Vec<FieldRow>,
    rules: Vec<Rule>,
    closed: Vec<&'static str>,
    /// What a page's `add` may not give.
    kept: Vec<String>,
    /// Which of read, add, change, remove some page code of the program asks for.
    asked: BTreeSet<&'static str>,
    hooks: Vec<Hook>,
    writes: Vec<Use>,
    reads: Vec<Use>,
    /// `file` fields: where each is served.
    files: Vec<(String, String)>,
}

/// What a piece of the back end's code does, with everything it reaches.
#[derive(Clone, Default)]
struct Does {
    /// Model, operation, asked as the caller.
    ops: BTreeSet<(String, String, bool)>,
    fails: usize,
    asks: bool,
    effects: BTreeSet<String>,
    emits: BTreeSet<String>,
    /// A row found by one field, with a value that came from a parameter: model, field.
    lookups: BTreeSet<(String, String)>,
    calls: BTreeSet<String>,
    /// What it keeps on the back end's own disk (`mote check --disk`): `fs`, `sql`, `net-to`,
    /// `files-path`, `route-file`.
    disk: BTreeSet<&'static str>,
}

struct Door {
    /// `fn`, `live fn`, `route`, `room`, `start`, `every`, `hook`.
    kind: &'static str,
    name: String,
    params: Vec<(String, String)>,
    returns: String,
    requires: Option<String>,
    /// No `requires`, in a program where people sign in.
    open: bool,
    at: String,
    does: Does,
    /// A `requires` that names rules, with each written out; and its `limit`, as written.
    out: Option<String>,
    limit: Option<String>,
}

struct Extern {
    name: String,
    address: String,
    as_me: bool,
    at: String,
    callers: Vec<String>,
}

pub struct Look {
    pub kind: &'static str,
    /// The models and calls it is about (`--access Name` shows those that name it).
    pub about: Vec<String>,
    pub head: String,
    pub lines: Vec<String>,
    /// For a look that is a list of models' operations: each, said in one line together.
    /// (`--access Name` keeps those of that name.)
    pub parts: Vec<String>,
}

pub struct Report {
    entry: String,
    auth: bool,
    models: Vec<ModelRow>,
    local: Vec<String>,
    doors: Vec<Door>,
    externs: Vec<Extern>,
    /// The runtime's own doors: what, and who.
    runtime: Vec<(String, String)>,
    pub looks: Vec<Look>,
    tested: Tested,
    /// The program's `rule`s: as declared, its test, where, and what names it.
    rules: Vec<(String, String, String, Vec<String>)>,
    /// What it keeps on the back end's own disk (`mote check --disk`).
    disk: Vec<DiskUse>,
}

/// One thing a back end keeps in its data folder: a disk that goes with the machine (a container
/// with no volume) loses it.
pub struct DiskUse {
    /// `models`, `accounts`, `notify`, `vapid`, `files`, `files-cache`, `logs`, `facts`, `fs`,
    /// `sql`, `net-to`, `route-file`: what the back end's warning at start goes by.
    pub key: &'static str,
    pub place: &'static str,
    pub what: String,
    /// What keeps it elsewhere, or that nothing does yet.
    pub elsewhere: String,
    /// The doors whose code writes it, where that is the program's own doing.
    pub by: Vec<String>,
}

// ---- Reading the program

pub fn ty(t: &Ty) -> String {
    match t {
        Ty::Name(n, _) => n.clone(),
        Ty::Array(t) => format!("{}[]", ty(t)),
        Ty::Opt(t) => format!("{}?", ty(t)),
        Ty::Record(fs) => {
            format!("{{{}}}", fs.iter().map(|(k, t)| format!("{k}: {}", ty(t))).collect::<Vec<_>>().join(", "))
        }
        Ty::Unknown => "…".into(),
    }
}

fn place(sources: &[PathBuf], pos: Pos) -> String {
    let file = (pos.0 / crate::parse::FILE_LINES) as usize;
    let line = pos.0 % crate::parse::FILE_LINES;
    match sources.get(file).and_then(|p| p.file_name()) {
        Some(f) => format!("{}:{line}", f.to_string_lossy()),
        None => format!("line {line}"),
    }
}

/// The rule an operation answers to.
fn rule_of(op: &str) -> &'static str {
    match Info::rule_of(op) {
        "add" => "add",
        "change" => "change",
        "remove" => "remove",
        _ => "read",
    }
}

/// What these statements do themselves (not what the fns they call do).
fn direct(params: &[String], body: &[Stmt], schema: &Schema, fns: &HashSet<&str>, externs: &HashSet<&str>) -> Does {
    let mut does = Does::default();
    let kept = |n: &str| schema.get(n).is_some_and(|m| !m.local);
    // What came from a parameter: the parameters, and each `let` made from one.
    let mut given: HashSet<String> = params.iter().cloned().collect();
    for _ in 0..4 {
        let mut more = Vec::new();
        fn lets(ss: &[Stmt], given: &HashSet<String>, more: &mut Vec<String>) {
            for s in ss {
                match s {
                    Stmt::Let(n, e, _) if !given.contains(n) => {
                        let mut hit = false;
                        walk(e, &mut |x| hit |= matches!(x, Expr::Id(i, _) if given.contains(i)));
                        if hit {
                            more.push(n.clone());
                        }
                    }
                    Stmt::If(_, a, b) => {
                        lets(a, given, more);
                        if let Some(b) = b {
                            lets(b, given, more);
                        }
                    }
                    Stmt::For(_, _, b, _) | Stmt::While(_, b) | Stmt::Atomic(b, _) => lets(b, given, more),
                    _ => {}
                }
            }
        }
        lets(body, &given, &mut more);
        if more.is_empty() {
            break;
        }
        given.extend(more);
    }
    walk_stmts(body, &mut |e| match e {
        Expr::Id(n, _) if fns.contains(n.as_str()) => {
            does.calls.insert(n.clone());
        }
        Expr::Id(n, _) if externs.contains(n.as_str()) => {
            does.effects.insert(format!("calls `{n}` on another back end"));
        }
        Expr::Call(c, args) => match &**c {
            Expr::Id(f, _) if f == "fail" => does.fails += 1,
            Expr::Id(f, _) if f == "emit" || f == "emitTo" => {
                let name = args.get(if f == "emit" { 0 } else { 1 });
                if let Some(Expr::Str(ev)) = name {
                    does.emits.insert(format!("{f} \"{ev}\""));
                }
                does.effects.insert(f.clone());
            }
            Expr::Member(o, op, _) => match &**o {
                Expr::Id(t, _) if kept(t) && (READS.contains(&op.as_str()) || WRITES.contains(&op.as_str())) => {
                    does.ops.insert((t.clone(), op.clone(), false));
                    if let ("one", Some(Expr::Object(fs))) = (op.as_str(), args.first()) {
                        if let [(k, v)] = fs.as_slice() {
                            let mut hit = false;
                            walk(v, &mut |x| hit |= matches!(x, Expr::Id(i, _) if given.contains(i)));
                            if hit && !k.is_empty() {
                                does.lookups.insert((t.clone(), k.clone()));
                            }
                        }
                    }
                }
                Expr::Call(c2, _) => {
                    if let Expr::Member(t, word, _) = &**c2 {
                        if let (Expr::Id(t, _), "as") = (&**t, word.as_str()) {
                            if kept(t) {
                                does.ops.insert((t.clone(), op.clone(), true));
                                does.asks = true;
                            }
                        }
                        // `models.of(name).find(…)`, `models.of(name).as(me).set(…)`: a model chosen
                        // as the program runs. Which one cannot be read here: it is said as it is.
                        let of = |e: &Expr| matches!(e, Expr::Member(m, w, _) if w == "of" && matches!(&**m, Expr::Id(n, _) if n == "models"));
                        let as_me = word == "as" && matches!(&**t, Expr::Call(c3, _) if of(c3));
                        if op != "as" && (as_me || of(c2)) {
                            let how = if WRITES.contains(&op.as_str()) { "writes" } else { "reads" };
                            let rules = if as_me { "under its rules, as me" } else { "with no rule asked" };
                            does.effects.insert(format!("{how} any model, chosen as it runs (`models.of`), {rules}"));
                            does.asks |= as_me;
                        }
                    }
                }
                Expr::Id(ns, _) => match (ns.as_str(), op.as_str()) {
                    ("auth", "me") => does.asks = true,
                    (
                        "auth",
                        "setPassword" | "signInAs" | "signOutAll" | "signUp" | "signIn" | "signOut" | "as" | "create"
                        | "setEmail" | "setVerified" | "secondFactor" | "secondPassed" | "keyMake" | "keyRevoke"
                        | "token" | "rotateKeys" | "importUsers",
                    ) => {
                        does.effects.insert(format!("auth.{op}"));
                    }
                    // (The accounts there are, and what the back end stands on: read, and worth knowing who may.)
                    ("auth", "list" | "sessions") | ("app", "info" | "access") | ("models", "list") => {
                        does.effects.insert(format!("{ns}.{op}"));
                    }
                    // (A program it may run is named: the command's first word where it is written
                    // out, and said to be chosen as it runs where it is not.)
                    ("proc", "run" | "start") => {
                        does.effects.insert(format!("proc.{op} {}", program_of(args.first())));
                    }
                    // (A connection it may open is named the same way: the host and port where they are written out.)
                    ("tcp", "open") => {
                        does.effects.insert(format!("tcp.open {}", target_of(args, true)));
                    }
                    ("ws", "open") => {
                        does.effects.insert(format!("ws.open {}", target_of(args, false)));
                    }
                    ("net", _) | ("proc", _) => {
                        does.effects.insert(format!("{ns}.{op}"));
                    }
                    ("notify", "send") | ("sql", "run" | "batch") | ("files", "keep" | "derive") => {
                        does.effects.insert(format!("{ns}.{op}"));
                    }
                    ("fs", "write" | "append" | "del" | "move" | "mkdir") => {
                        does.effects.insert(format!("fs.{op}"));
                    }
                    _ => {}
                },
                _ => {}
            },
            _ => {}
        },
        _ => {}
    });
    // What it keeps on the back end's own disk.
    walk_stmts(body, &mut |e| {
        let Expr::Call(c, args) = e else { return };
        let Expr::Member(o, op, _) = &**c else { return };
        let Expr::Id(ns, _) = &**o else { return };
        let to = args.iter().any(|a| matches!(a, Expr::Object(fs) if fs.iter().any(|(k, _)| k == "to")));
        let kind = match (ns.as_str(), op.as_str()) {
            (
                "fs",
                "write" | "append" | "writer" | "move" | "mkdir" | "folder" | "text" | "bytes" | "open" | "list"
                | "entries" | "exists" | "info" | "del",
            ) => "fs",
            ("sql", "open") => "sql",
            ("files", "path") => "files-path",
            ("net", _) if to => "net-to",
            _ => return,
        };
        does.disk.insert(kind);
    });
    // A route that answers a file of the data folder (`{file: …}`, not a `folder`'s).
    fn answers_file(ss: &[Stmt]) -> bool {
        ss.iter().any(|s| match s {
            Stmt::Return(Some(Expr::Object(fs))) => {
                fs.iter().any(|(k, _)| k == "file") && !fs.iter().any(|(k, _)| k == "folder")
            }
            Stmt::If(_, a, b) => answers_file(a) || b.as_deref().is_some_and(answers_file),
            Stmt::For(_, _, b, _) | Stmt::While(_, b) | Stmt::Atomic(b, _) => answers_file(b),
            _ => false,
        })
    }
    if answers_file(body) {
        does.disk.insert("route-file");
    }
    does
}

/// Which program a `proc.run` / `proc.start` runs, as the access report says it: `"git"` for
/// `["git", …]`, else that it is chosen as the back end runs.
fn program_of(cmd: Option<&Expr>) -> String {
    match cmd {
        Some(Expr::Array(parts)) => match parts.first() {
            Some(Expr::Str(p)) => format!("\"{p}\""),
            _ => PROGRAM_CHOSEN.to_string(),
        },
        _ => PROGRAM_CHOSEN.to_string(),
    }
}

const PROGRAM_CHOSEN: &str = "(a program chosen as it runs)";

/// Where a `tcp.open` (host and port) or a `ws.open` (an address) goes, as the access report
/// says it: written out, read from a setting (`env("PG_HOST")`), or chosen as it runs.
fn target_of(args: &[Expr], tcp: bool) -> String {
    let what = if tcp { "a host" } else { "an address" };
    let place = match args.first() {
        Some(Expr::Str(h)) => h.clone(),
        Some(Expr::Call(f, a)) if matches!(&**f, Expr::Id(n, _) if n == "env" || n == "secret") => match a.first() {
            Some(Expr::Str(k)) => format!("(the {} in {k})", &what[what.find(' ').unwrap_or(0) + 1..]),
            _ => format!("({what} chosen as it runs)"),
        },
        _ => format!("({what} chosen as it runs)"),
    };
    if !tcp {
        return place;
    }
    let port = match args.get(1) {
        Some(Expr::Num(n)) => n.clone(),
        _ => "(a port chosen as it runs)".to_string(),
    };
    let tls = matches!(args.get(2), Some(Expr::Object(fs)) if fs.iter().any(|(k, v)| k == "tls" && matches!(v, Expr::Bool(true))));
    format!("{place}:{port}{}", if tls { " (TLS)" } else { "" })
}

/// Every program the back end may run, with what runs it: from the `proc.…` effects of the doors.
fn programs(doors: &[Door]) -> Vec<(String, Vec<String>)> {
    reached(doors, &["proc.run ", "proc.start "])
}

/// Every host and port the back end may connect to (`tcp.open`), and every WebSocket it may open.
fn connections(doors: &[Door]) -> Vec<(String, Vec<String>)> {
    let mut found = reached(doors, &["tcp.open "]);
    found.extend(reached(doors, &["ws.open "]));
    found
}

/// What the effects of the doors that begin with one of `prefixes` name, each with the doors that reach it.
fn reached(doors: &[Door], prefixes: &[&str]) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    for d in doors {
        for e in &d.does.effects {
            let Some(rest) = prefixes.iter().find_map(|p| e.strip_prefix(p)) else { continue };
            let by = match d.kind {
                "fn" | "live fn" => format!("{}() ({})", d.name, d.at),
                _ => format!("{} ({})", d.name, d.at),
            };
            match found.iter_mut().find(|(p, _)| p == rest) {
                Some((_, bys)) if !bys.contains(&by) => bys.push(by),
                Some(_) => {}
                None => found.push((rest.to_string(), vec![by])),
            }
        }
    }
    found.sort();
    found
}

fn join(into: &mut Does, more: &Does) {
    into.ops.extend(more.ops.iter().cloned());
    into.fails += more.fails;
    into.asks |= more.asks;
    into.effects.extend(more.effects.iter().cloned());
    into.emits.extend(more.emits.iter().cloned());
    into.lookups.extend(more.lookups.iter().cloned());
    into.disk.extend(more.disk.iter().copied());
}

/// The words of a name: `tokenHash` is token, hash.
fn name_words(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for c in name.chars() {
        if c == '_' || (c.is_uppercase() && !out.last().is_some_and(|w| w.is_empty())) {
            out.push(String::new());
        }
        if c != '_' {
            out.last_mut().expect("a word").push(c.to_ascii_lowercase());
        }
    }
    out
}

/// A fn that writes this many models besides the one asked about is not that model's keeper.
const MANY: usize = 6;

/// Words that say a secret in a field's or a parameter's name; and those that say one only
/// beside another word (`apiKey`, `inviteCode`; a `key` or a `code` alone is anything).
const SECRETS: &[&str] = &["token", "secret", "password"];
const SECRETS_BESIDE: &[&str] = &["key", "code", "hash"];

fn says_secret(name: &str) -> bool {
    let words = name_words(name);
    words.iter().any(|w| SECRETS.contains(&w.as_str()))
        || (words.len() > 1 && words.iter().any(|w| SECRETS_BESIDE.contains(&w.as_str())))
}

fn list(names: &[String], most: usize) -> String {
    if names.len() <= most {
        names.join(", ")
    } else {
        format!("{} +{} more", names[..most].join(", "), names.len() - most)
    }
}

fn ticks(names: &[String]) -> Vec<String> {
    names.iter().map(|n| format!("`{n}`")).collect()
}

fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(most - 1).collect::<String>())
    }
}

/// The program's doors, and what is worth a look among them.
pub fn survey(p: &Program, schema: &Schema, sources: &[PathBuf], entry: &str) -> Report {
    let own = |pos: &Pos| p.kit == 0 || pos.0 / crate::parse::FILE_LINES != p.kit;
    let auth = p.parts.contains(&"AUTH");
    // The fns a piece of back-end code may reach: plain fns and server fns, by name.
    let mut table: HashMap<&str, (&[String], &[Stmt])> = HashMap::new();
    let mut externs: HashSet<&str> = HashSet::new();
    for it in &p.body.items {
        match it {
            Item::Func { name, thread: 10, .. } => {
                externs.insert(name);
            }
            Item::Func { name, params, body, pure: true, thread: 0..=4, pos, .. } if own(pos) => {
                table.insert(name, (params, body));
            }
            _ => {}
        }
    }
    let names: HashSet<&str> = table.keys().copied().collect();
    let directs: HashMap<&str, Does> =
        table.iter().map(|(n, (ps, body))| (*n, direct(ps, body, schema, &names, &externs))).collect();
    // Everything a piece of code does: itself, and each fn it reaches.
    let whole = |first: Does| -> Does {
        let mut all = first.clone();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut todo: Vec<String> = first.calls.iter().cloned().collect();
        while let Some(n) = todo.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            if let Some(d) = directs.get(n.as_str()) {
                join(&mut all, d);
                todo.extend(d.calls.iter().cloned());
            }
        }
        all.calls = seen;
        all
    };

    // The doors the program declares, and the back end's own work (which writes too).
    let mut doors: Vec<Door> = Vec::new();
    let mut outs: Vec<Extern> = Vec::new();
    let mut hooks: Vec<(String, Hook, Does)> = Vec::new();
    for it in &p.body.items {
        let Item::Func { name, params, types, ret, body, thread, requires, every, guard, pos, .. } = it else {
            continue;
        };
        if !own(pos) {
            continue;
        }
        let rules_of = crate::guard::Rules::of(&p.body);
        let out: Option<String> = guard
            .as_ref()
            .and_then(|g| g.test.as_ref())
            .map(|t| (show(t), show(&rules_of.written_out(t))))
            .filter(|(a, b)| a != b)
            .map(|(_, b)| b);
        let limit: Option<String> = guard.as_ref().and_then(|g| g.limit.as_ref()).map(|l| {
            format!("{} per {}{}", l.count, l.per, l.by.as_ref().map(|b| format!(" by {b}")).unwrap_or_default())
        });
        let at = place(sources, *pos);
        let typed: Vec<(String, String)> =
            params.iter().zip(types).map(|(n, t)| (n.clone(), t.as_ref().map(ty).unwrap_or_default())).collect();
        let does = || whole(direct(params, body, schema, &names, &externs));
        let returns = ret.as_ref().map(ty).unwrap_or_default();
        match *thread {
            3 | 4 | SERVER_OFF => doors.push(Door {
                kind: if *thread == 4 { "live fn" } else { "fn" },
                name: name.clone(),
                params: typed,
                returns,
                open: requires.is_none() && auth,
                requires: requires.clone(),
                at,
                does: does(),
                out: out.clone(),
                limit: limit.clone(),
            }),
            5 => {
                let parts: Vec<&str> = name.split('$').collect();
                let d = does();
                let hook = Hook {
                    when: parts.get(1).unwrap_or(&"").to_string(),
                    op: parts.get(3).unwrap_or(&"").to_string(),
                    at: at.clone(),
                    refuses: d.fails > 0,
                };
                let model = parts.get(2).unwrap_or(&"").to_string();
                doors.push(Door {
                    kind: "hook",
                    name: format!("{} {model}.{}", hook.when, hook.op),
                    params: Vec::new(),
                    returns: String::new(),
                    requires: None,
                    open: false,
                    at,
                    does: d.clone(),
                    out: None,
                    limit: None,
                });
                hooks.push((model, hook, d));
            }
            // (And work that is done later, at a time of day, or once for a database: `c3.rs`.)
            // A `server listen`: a door below HTTP, which anyone who reaches its port may open.
            crate::listen::LISTEN => {
                let said = |k: &str| match every {
                    Some(Expr::Object(fs)) => fs.iter().find(|(n, _)| n == k).map(|(_, v)| show(v)),
                    _ => None,
                };
                let mut name =
                    format!("server listen {} port={}", crate::listen::name_of(name), said("port").unwrap_or_default());
                if said("tls").is_some() {
                    name.push_str(" (TLS)");
                } else if said("cert").is_some() {
                    name.push_str(" (STARTTLS may be had)");
                }
                doors.push(Door {
                    kind: "listen",
                    name,
                    params: Vec::new(),
                    returns: String::new(),
                    requires: None,
                    open: false,
                    at,
                    does: does(),
                    out: None,
                    limit: limit.clone(),
                })
            }
            6 | 7 | crate::c3::JOB_RUN | crate::c3::AT | crate::c3::MIGRATE => doors.push(Door {
                kind: match *thread {
                    6 => "start",
                    7 => "every",
                    crate::c3::JOB_RUN => "job",
                    crate::c3::AT => "at",
                    _ => "migrate",
                },
                name: match (*thread, every) {
                    (crate::c3::JOB_RUN, _) => format!("job fn {}", name.trim_start_matches("job$")),
                    (crate::c3::AT, Some(Expr::Str(said))) => {
                        let (spec, zone) = said.split_once('|').unwrap_or((said, ""));
                        let zone = if zone.is_empty() { String::new() } else { format!(" zone=\"{zone}\"") };
                        format!("server at \"{spec}\"{zone}")
                    }
                    (crate::c3::MIGRATE, Some(Expr::Str(said))) => format!("migrate \"{said}\""),
                    (_, Some(ms)) => format!("server every {}", show(ms)),
                    (_, None) => "server start".into(),
                },
                params: Vec::new(),
                returns: String::new(),
                requires: None,
                open: false,
                at,
                does: does(),
                out: out.clone(),
                limit: limit.clone(),
            }),
            8 => {
                let (method, path) = crate::routes::of(name, every);
                doors.push(Door {
                    kind: "route",
                    name: format!("{method} {path}"),
                    params: Vec::new(),
                    returns: String::new(),
                    requires: requires.clone(),
                    open: false,
                    at,
                    does: does(),
                    out: out.clone(),
                    limit: limit.clone(),
                });
            }
            9 => doors.push(Door {
                kind: "room",
                name: "server call".into(),
                params: typed,
                returns,
                requires: None,
                open: false,
                at,
                does: does(),
                out: out.clone(),
                limit: limit.clone(),
            }),
            10 => outs.push(Extern {
                name: name.clone(),
                address: crate::api::extern_part(body, "at$").map(show).unwrap_or_default(),
                as_me: requires.is_some(),
                at,
                callers: Vec::new(),
            }),
            _ => {}
        }
    }
    for x in &mut outs {
        let said = format!("calls `{}` on another back end", x.name);
        x.callers = doors.iter().filter(|d| d.does.effects.contains(&said)).map(|d| d.name.clone()).collect();
    }

    // What the page's own code asks of the models, and the fields it reads by name.
    let mut page = p.body.clone();
    page.items.retain(|it| match it {
        Item::Func { name, thread, .. } => *thread < 3 && !p.only.contains(name),
        _ => true,
    });
    let mut asked: BTreeSet<(String, &'static str)> = BTreeSet::new();
    let mut page_fields: HashMap<String, usize> = HashMap::new();
    walk_body(&page, &mut |e| match e {
        Expr::Member(_, f, _) => *page_fields.entry(f.clone()).or_default() += 1,
        Expr::Call(c, args) => {
            let Expr::Member(o, op, _) = &**c else { return };
            let Expr::Id(t, _) = &**o else { return };
            let Some(m) = schema.get(t).filter(|m| !m.local) else { return };
            if !READS.contains(&op.as_str()) && !WRITES.contains(&op.as_str()) {
                return;
            }
            asked.insert((t.clone(), rule_of(op)));
            // (`with: ["from"]` reads the rows a reference points at, under their own rule.)
            for a in args {
                walk(a, &mut |x| {
                    if let Expr::Object(fs) = x {
                        for (k, v) in fs {
                            if let ("with", Expr::Array(names)) = (k.as_str(), v) {
                                for n in names {
                                    let Expr::Str(n) = n else { continue };
                                    if let Some(r) = m.field(n).and_then(|f| f.refm.clone()) {
                                        asked.insert((r, "read"));
                                    }
                                }
                            }
                        }
                    }
                });
            }
        }
        _ => {}
    });

    // The models.
    let named = crate::guard::Rules::of(&p.body);
    let mut tested = Tested::new();
    let mut models: Vec<ModelRow> = Vec::new();
    for it in &p.body.items {
        let Item::Model(d) = it else { continue };
        let Some(m) = schema.get(&d.name).filter(|m| !m.local) else { continue };
        let mut rules: Vec<Rule> = Vec::new();
        for r in &d.rules {
            let ops: Vec<&'static str> = r
                .ops
                .iter()
                .flat_map(|op| match op.as_str() {
                    "read" => vec!["read"],
                    "add" => vec!["add"],
                    "change" => vec!["change"],
                    "remove" => vec!["remove"],
                    "write" => vec!["add", "change", "remove"],
                    _ => Vec::new(),
                })
                .collect();
            // (A `rule` the line names is read as what it stands for: `guard.rs`.)
            let own: Vec<&str> = m.fields.iter().map(|f| f.name.as_str()).collect();
            let full = |e: &Expr| named.expand(e, &own, &mut Vec::new(), r.pos);
            let cond = r.cond.as_ref().map(&full);
            let then = r.then.as_ref().map(&full);
            let mut written: Vec<String> = Vec::new();
            for (was, now) in [(&r.cond, &cond), (&r.then, &then)] {
                if let (Some(a), Some(b)) = (was, now) {
                    if show(a) != show(b) {
                        written.push(show(b));
                    }
                }
            }
            for op in ops {
                let w = cond.as_ref().map(who).unwrap_or(Who::Anyone);
                gather_tested(&w, &mut tested);
                rules.push(Rule {
                    op,
                    fields: if op == "change" { r.fields.clone() } else { Vec::new() },
                    text: r.cond.as_ref().map(|c| format!("if {}", show(c))).unwrap_or_else(|| "anyone".into()),
                    who: w,
                    then: r
                        .then
                        .as_ref()
                        .zip(then.as_ref())
                        .filter(|_| op == "change")
                        .map(|(t, full)| (show(t), who(full))),
                    out: (!written.is_empty()).then(|| written.join(" then ")),
                    at: place(sources, r.pos),
                });
            }
        }
        if m.readonly {
            rules.retain(|r| r.op == "read");
        }
        let order = |op: &str| ["read", "add", "change", "remove"].iter().position(|o| *o == op).unwrap_or(9);
        rules.sort_by_key(|r| order(r.op));
        let closed: Vec<&'static str> =
            ["read", "add", "change", "remove"].into_iter().filter(|op| !rules.iter().any(|r| r.op == *op)).collect();
        let fields: Vec<FieldRow> = m
            .fields
            .iter()
            .map(|f| {
                let mut marks = Vec::new();
                if f.name == m.key {
                    marks.push("key".to_string());
                }
                if let Some(r) = &f.refm {
                    marks.push(format!("→ {r}"));
                }
                if f.fill == Some("me") {
                    marks.push("= me".into());
                }
                if f.private {
                    marks.push("private".into());
                }
                if f.hidden {
                    marks.push("hidden".into());
                }
                if f.file {
                    marks.push("file".into());
                }
                FieldRow { name: f.name.clone(), ty: format!("{}{}", ty(&f.ty), if f.opt { "?" } else { "" }), marks }
            })
            .collect();
        let read = rules.iter().any(|r| r.op == "read");
        let files: Vec<(String, String)> = m
            .fields
            .iter()
            .filter(|f| f.file && !f.hidden && read)
            .map(|f| (f.name.clone(), format!("GET /file/{}/<{}>/{}", m.name, m.key, f.name)))
            .collect();
        let mut row = ModelRow {
            name: m.name.clone(),
            at: place(sources, m.pos),
            readonly: m.readonly,
            fields,
            rules,
            closed,
            kept: m.fields.iter().filter(|f| f.hidden || f.fill == Some("me")).map(|f| f.name.clone()).collect(),
            asked: asked.iter().filter(|a| a.0 == m.name).map(|a| a.1).collect(),
            hooks: Vec::new(),
            writes: Vec::new(),
            reads: Vec::new(),
            files,
        };
        for d in &doors {
            for (t, op, as_me) in &d.does.ops {
                if t == &m.name {
                    let u = Use { by: d.name.clone(), op: op.clone(), as_me: *as_me };
                    if WRITES.contains(&op.as_str()) {
                        row.writes.push(u);
                    } else {
                        row.reads.push(u);
                    }
                }
            }
        }
        models.push(row);
    }
    for (model, hook, _) in hooks {
        if let Some(m) = models.iter_mut().find(|m| m.name == model) {
            m.hooks.push(hook);
        }
    }
    for m in &mut models {
        for r in &m.rules {
            if let Some((_, t)) = &r.then {
                gather_tested(t, &mut tested);
            }
        }
    }
    let local: Vec<String> = schema.models.iter().filter(|m| m.local).map(|m| m.name.clone()).collect();

    // The runtime's own doors.
    let mut runtime: Vec<(String, String)> = Vec::new();
    if !models.is_empty() {
        runtime.push((
            "POST /rpc/<Model>.<operation>".into(),
            "the models above: each operation under its rule, a closed one not there (404)".into(),
        ));
    }
    if auth {
        runtime.push((
            "auth.signUp(email, password) · auth.signIn(email, password) · auth.signOut() · auth.me()".into(),
            "anyone: whoever reaches the back end may make an account, and sign in to one".into(),
        ));
        runtime.push(("auth.changePassword(old, new)".into(), "who is signed in, for their own account".into()));
    }
    if p.parts.contains(&"NOTE") {
        runtime.push(("notify.key()".into(), "anyone: the key a browser needs to be sent a push".into()));
        runtime.push((
            "notify.register · notify.devices · notify.forget · notify.inbox · notify.read".into(),
            "who is signed in, for their own devices and their own notes; nothing a page calls sends one".into(),
        ));
    }
    if p.parts.contains(&"FILE") {
        runtime.push((
            "POST /file".into(),
            if auth {
                "who is signed in: a file is kept until a row takes it (unclaimed ones are swept)".into()
            } else {
                "anyone (nobody signs in here): a file is kept until a row takes it (unclaimed ones are swept)".into()
            },
        ));
        for m in &models {
            for (_, path) in &m.files {
                runtime.push((
                    path.clone(),
                    format!("whoever may read the `{}` row (its `read` rule); 404 otherwise", m.name),
                ));
            }
        }
    }
    if p.parts.contains(&"UG") {
        runtime.push((
            "usage.send(batch)".into(),
            "anyone: what a page saw of its own use (screens, actions, `track`), about whoever the session says is signed in, or a visitor's random id; held to 300 events a minute a person; it reads nothing".into(),
        ));
    }
    if p.parts.contains(&"LIVE") {
        let mut emits: BTreeSet<String> = BTreeSet::new();
        doors.iter().for_each(|d| emits.extend(d.does.emits.iter().cloned()));
        let (all, one): (Vec<String>, Vec<String>) = emits.into_iter().partition(|e| e.starts_with("emit "));
        let mut said =
            "anyone may open it. A `live` value on it answers under its fn's `requires`, or its model's `read` rule"
                .to_string();
        if !all.is_empty() {
            let names: Vec<String> = all.iter().map(|e| e.replace("emit ", "")).collect();
            said.push_str(&format!("; every open page, signed in or not, hears: {}", list(&names, 12)));
        }
        if !one.is_empty() {
            let names: Vec<String> = one.iter().map(|e| e.replace("emitTo ", "")).collect();
            said.push_str(&format!("; one person's pages hear: {}", list(&names, 12)));
        }
        runtime.push(("the open line (/live)".into(), said));
    }
    if p.parts.contains(&"RTS") {
        let said = match doors.iter().find(|d| d.kind == "room") {
            Some(g) => {
                format!("a call's room: `server call` ({}) says who may be in one, asked again every half minute", g.at)
            }
            None => "a call's room: no `server call` is declared, so every room is refused".into(),
        };
        runtime.push(("rtc.join(room)".into(), said));
    }
    if p.parts.contains(&"PEER") {
        runtime.push((
            "a `requires peer` fn".into(),
            "only a back end that signs with MOTE_PEER_SECRET; to anyone else it is not there (404)".into(),
        ));
    }
    runtime
        .push(("GET the built page and what ships beside it".into(), "anyone; nothing under /server is served".into()));

    // The rules, each with what names it: a model's operations, a call, a route, another rule.
    let mut rules = Vec::new();
    for r in &named.0 {
        let calls = |e: &Expr| {
            let mut found = false;
            walk(e, &mut |x| {
                found |= matches!(x, Expr::Id(n, _) if *n == r.name)
                    || matches!(x, Expr::Call(c, _) if matches!(&**c, Expr::Id(n, _) if *n == r.name));
            });
            found
        };
        let mut users: Vec<String> = Vec::new();
        for it in &p.body.items {
            match it {
                Item::Model(d) => {
                    // (A model's own field of that name is the field, not the rule.)
                    if d.fields.iter().any(|f| f.name == r.name) {
                        continue;
                    }
                    let ops: Vec<&str> = d
                        .rules
                        .iter()
                        .filter(|l| l.cond.as_ref().is_some_and(&calls) || l.then.as_ref().is_some_and(&calls))
                        .flat_map(|l| l.ops.iter().map(|o| o.as_str()))
                        .collect();
                    if !ops.is_empty() {
                        users.push(format!("{} ({})", d.name, ops.join(", ")));
                    }
                }
                Item::Func { name, thread, every, guard: Some(g), .. } if g.test.as_ref().is_some_and(&calls) => {
                    users.push(if *thread == 8 {
                        let (method, path) = crate::routes::of(name, every);
                        format!("{method} {path}")
                    } else {
                        name.clone()
                    });
                }
                Item::Rule { name, body, .. } if *name != r.name && calls(body) => users.push(format!("rule {name}")),
                _ => {}
            }
        }
        let ps: Vec<String> = r
            .params
            .iter()
            .zip(&r.types)
            .map(|(n, t)| format!("{n}: {}", t.as_ref().map(ty).unwrap_or_default()))
            .collect();
        let sig = if ps.is_empty() { r.name.clone() } else { format!("{}({})", r.name, ps.join(", ")) };
        rules.push((sig, show(&r.body), place(sources, r.pos), users));
    }
    let disk = disk_uses(p, schema, &doors);
    let mut report = Report {
        entry: entry.to_string(),
        auth,
        models,
        local,
        doors,
        externs: outs,
        runtime,
        looks: Vec::new(),
        tested,
        rules,
        disk,
    };
    report.looks = looks(&report, schema, &page_fields);
    report
}

// ---- What it keeps on its own disk

fn disk_uses(p: &Program, schema: &Schema, doors: &[Door]) -> Vec<DiskUse> {
    let mut out = Vec::new();
    let models = schema.models.iter().any(|m| !m.local);
    let by = |kind: &str| -> Vec<String> {
        doors
            .iter()
            .filter(|d| d.does.disk.contains(kind) && (kind != "route-file" || d.kind == "route"))
            .map(|d| d.name.clone())
            .collect()
    };
    let without = "nothing yet: a program with no models keeps them in SQLite, whatever MOTE_SQL says";
    let mut one = |key, place, what: &str, elsewhere: &str, by: Vec<String>| {
        out.push(DiskUse { key, place, what: what.to_string(), elsewhere: elsewhere.to_string(), by })
    };
    if models {
        one("models", "app.sqlite", "the models' rows", "MOTE_SQL=postgres://…", Vec::new());
    }
    if p.parts.contains(&"AUTH") {
        let to = if models { "MOTE_SQL=postgres://…" } else { without };
        one("accounts", "mote_auth.sqlite", "accounts and sessions (or in MOTE_ACCOUNTS's folder)", to, Vec::new());
    }
    if p.parts.contains(&"NOTE") {
        let to = if models { "MOTE_SQL=postgres://…" } else { without };
        one("notify", "mote_notify.sqlite", "the notifications' inbox and devices", to, Vec::new());
        let to = if models { "MOTE_VAPID, or MOTE_SQL=postgres://…" } else { "MOTE_VAPID" };
        one("vapid", "vapid.json", "the key devices were signed up for notifications with", to, Vec::new());
    }
    if p.parts.contains(&"FILE") {
        one("files", "files/", "the stored files of `file` fields", "MOTE_FILES=s3://…", Vec::new());
        let path = by("files-path");
        if !path.is_empty() {
            one(
                "files-cache",
                "files-cache/",
                "what `files.path` brought from the store",
                "nothing needed: brought again when asked",
                path,
            );
        }
    }
    let names = |fact: bool| -> Vec<String> {
        schema.streams.iter().filter(|s| s.fact() == fact).map(|s| format!("`{}`", s.name())).collect()
    };
    let logs = names(false);
    if !logs.is_empty() {
        one(
            "logs",
            "log.sqlite",
            &format!("the logs {}", logs.join(", ")),
            if models {
                "MOTE_SQL=postgres://… (with MOTE_LOG_FILE unset)"
            } else {
                "nothing: a program with no models keeps them in SQLite, whatever MOTE_SQL says (MOTE_LOG_FILE, a file elsewhere)"
            },
            Vec::new(),
        );
    }
    let facts = names(true);
    if !facts.is_empty() {
        one(
            "facts",
            "analytics.sqlite",
            &format!("the facts {}", facts.join(", ")),
            if models {
                "MOTE_SQL=postgres://… (with MOTE_ANALYTICS unset), or MOTE_ANALYTICS=clickhouse://…"
            } else {
                "MOTE_ANALYTICS=clickhouse://…"
            },
            Vec::new(),
        );
    }
    let mut own = |key, place, what: &str, elsewhere: &str| {
        let who = by(key);
        if !who.is_empty() {
            out.push(DiskUse { key, place, what: what.to_string(), elsewhere: elsewhere.to_string(), by: who })
        }
    };
    own(
        "fs",
        "the data folder",
        "what it writes and reads with `fs` (and `fs.folder`'s folders)",
        "nothing: the program's own; a model, or `files.keep`, for what must last",
    );
    own(
        "sql",
        "<name>.sqlite",
        "the databases it opens by name (`sql.open`)",
        "nothing: the program's own; a model, for what must last",
    );
    own(
        "net-to",
        "the data folder",
        "answers written to a file (`net.send(…, {to})`)",
        "nothing: the program's own; `files.keep` what must last",
    );
    own(
        "route-file",
        "the data folder",
        "the files its routes answer with (`{file}`)",
        "nothing: what is written there first must be on a disk that lasts",
    );
    out
}

impl Report {
    /// `mote check --disk`: what the back end keeps on its own disk.
    pub fn disk_text(&self) -> String {
        let mut out = format!("{}: what the back end keeps on its own disk (the data folder, MOTE_DATA)\n", self.entry);
        if self.disk.is_empty() {
            out.push_str("  nothing: a disk that goes with the machine loses nothing of it\n");
            return out;
        }
        out.push_str("  (A container's disk that goes with it loses each of these; set what is after `elsewhere` to keep it elsewhere.)\n");
        for d in &self.disk {
            wrap("  ", &format!("{}: {}", d.place, d.what), &mut out);
            wrap("      elsewhere: ", &d.elsewhere, &mut out);
            if !d.by.is_empty() {
                wrap("      by: ", &list(&d.by, 6), &mut out);
            }
        }
        out
    }

    pub fn disk_json(&self) -> String {
        let s = |t: &str| Json::Str(t.to_string());
        let all = self
            .disk
            .iter()
            .map(|d| {
                Json::Obj(vec![
                    ("key".into(), s(d.key)),
                    ("place".into(), s(d.place)),
                    ("what".into(), s(&d.what)),
                    ("elsewhere".into(), s(&d.elsewhere)),
                    ("by".into(), Json::Arr(d.by.iter().map(|b| s(b)).collect())),
                ])
            })
            .collect();
        Json::Obj(vec![("entry".into(), s(&self.entry)), ("disk".into(), Json::Arr(all))]).pretty()
    }

    /// What the back end's warning at start is given: `[[key, "place: what (elsewhere)"], …]`.
    pub fn disk_runtime(&self) -> String {
        let one = |d: &DiskUse| {
            format!(
                "[{},{}]",
                crate::diag::json_str(d.key),
                crate::diag::json_str(&format!("{}: {} ({})", d.place, d.what, d.elsewhere))
            )
        };
        format!("[{}]", self.disk.iter().map(one).collect::<Vec<_>>().join(","))
    }
}

// ---- Worth a look

/// A test of the caller's own row in another model, without what scopes it to this row:
/// the model, the fields that name the caller, and the values written out.
type Shape = (String, Vec<String>, BTreeMap<String, Vec<Val>>);

fn shape(w: &Who) -> Option<Shape> {
    let Who::Exists(m, pairs) = w else { return None };
    let pin: Vec<String> = pairs.iter().filter(|p| p.1.contains(&Val::Me)).map(|p| p.0.clone()).collect();
    if pin.is_empty() {
        return None;
    }
    let lits = pairs
        .iter()
        .filter(|p| p.1.iter().all(|v| matches!(v, Val::Lit(_))))
        .map(|p| (p.0.clone(), p.1.clone()))
        .collect();
    Some((m.clone(), pin, lits))
}

fn shape_words(s: &Shape) -> String {
    let mut pairs: Vec<String> = s.1.iter().map(|k| format!("{k}: me")).collect();
    pairs.push("…".into());
    pairs.extend(
        s.2.iter()
            .map(|(k, vs)| format!("{k}: {}", vs.iter().map(|v| val_words(k, v)).collect::<Vec<_>>().join(" or "))),
    );
    format!("exists({}, {{{}}})", s.0, pairs.join(", "))
}

fn op_name(m: &ModelRow, r: &Rule) -> String {
    if r.fields.is_empty() {
        format!("{}.{}", m.name, r.op)
    } else {
        format!("{}.{} ({})", m.name, r.op, r.fields.join(", "))
    }
}

fn looks(r: &Report, schema: &Schema, page_fields: &HashMap<String, usize>) -> Vec<Look> {
    let mut out: Vec<Look> = Vec::new();
    let calls: Vec<&Door> = r.doors.iter().filter(|d| matches!(d.kind, "fn" | "live fn")).collect();
    let pages: Vec<&Door> = calls.iter().copied().filter(|d| d.requires.as_deref() != Some("peer")).collect();
    let around = |d: &Door, model: &str| -> String {
        let mut said = Vec::new();
        if d.does.fails > 0 {
            said.push(format!("{} `fail` check{}", d.does.fails, if d.does.fails == 1 { "" } else { "s" }));
        }
        let wrote: BTreeSet<&str> = d
            .does
            .ops
            .iter()
            .filter(|o| o.0 != model && WRITES.contains(&o.1.as_str()))
            .map(|o| o.0.as_str())
            .collect();
        if !wrote.is_empty() {
            let names: Vec<String> = wrote.iter().map(|n| n.to_string()).collect();
            said.push(format!("writes {}", list(&names, 5)));
        }
        let effects: Vec<String> = d.does.effects.iter().cloned().collect();
        if !effects.is_empty() {
            said.push(list(&effects, 4));
        }
        if said.is_empty() {
            "nothing else".into()
        } else {
            said.join("; ")
        }
    };

    // a. A model a page may write directly that a `server fn` writes too.
    let mut both: Vec<String> = Vec::new();
    for m in r.models.iter().filter(|m| !m.readonly) {
        let mut lines = Vec::new();
        let mut about = vec![m.name.clone()];
        let mut mixed: Vec<String> = Vec::new();
        let mut past: Vec<String> = Vec::new();
        for op in ["add", "change", "remove"] {
            // (A rule for one's own rows is left out: what a fn does to them is a clean-up.)
            let own = |x: &Rule| {
                dnf(&x.who, true).is_some_and(|d| {
                    !d.is_empty() && d.iter().all(|c| c.iter().any(|(a, y)| *y && matches!(a, Who::Own(_))))
                })
            };
            let rules: Vec<&Rule> = m.rules.iter().filter(|x| x.op == op && !own(x)).collect();
            if rules.is_empty() {
                continue;
            }
            let by: Vec<&Door> = pages
                .iter()
                .copied()
                .filter(|d| {
                    d.does
                        .ops
                        .iter()
                        .any(|o| o.0 == m.name && !o.2 && rule_of(&o.1) == op && WRITES.contains(&o.1.as_str()))
                })
                // (A fn that writes many models is seeding or clearing up, not keeping this one.)
                .filter(|d| {
                    let others: BTreeSet<&str> = d
                        .does
                        .ops
                        .iter()
                        .filter(|o| o.0 != m.name && WRITES.contains(&o.1.as_str()))
                        .map(|o| o.0.as_str())
                        .collect();
                    others.len() < MANY
                })
                .collect();
            if by.is_empty() {
                continue;
            }
            if m.asked.contains(op) {
                let names: Vec<String> = by.iter().map(|d| d.name.clone()).collect();
                mixed.push(format!("{}.{op} ({})", m.name, list(&names, 3)));
                continue;
            }
            for x in &rules {
                let fields = if x.fields.is_empty() { String::new() } else { format!(" {}", x.fields.join(", ")) };
                lines.push(format!("{op}{fields}: open to a page under `{}` ({})", clip(&x.text, 90), x.at));
            }
            for d in by.iter().take(4) {
                let needs =
                    d.requires.as_ref().map(|q| format!("requires {q}")).unwrap_or_else(|| "no requires".into());
                lines.push(format!(
                    "  `{}` ({needs}, {}) does it for the page, and around the write: {}",
                    d.name,
                    d.at,
                    around(d, &m.name)
                ));
                if !about.contains(&d.name) {
                    about.push(d.name.clone());
                }
            }
            if by.len() > 4 {
                lines.push(format!("  and {} more", by.len() - 4));
            }
            past.push(format!("`{}.{op}`", m.name));
        }
        if !lines.is_empty() {
            lines.push(format!("no page code of this program asks for {} itself", past.join(", ")));
        }
        if !lines.is_empty() {
            let hooks: Vec<String> = m
                .hooks
                .iter()
                .filter(|h| h.when == "before")
                .map(|h| format!("before {} ({}{})", h.op, h.at, if h.refuses { ", can refuse" } else { "" }))
                .collect();
            lines.push(if hooks.is_empty() {
                format!(
                    "`{}` has no `before` hook: a direct write meets the rule (and `check`s) and nothing else",
                    m.name
                )
            } else {
                format!("a direct write does meet `{}`'s hooks: {}", m.name, hooks.join(", "))
            });
            out.push(Look {
                parts: Vec::new(),
                kind: "past-a-fn",
                about,
                head: format!("`{}`: a page may write it directly, past the `server fn` that writes it", m.name),
                lines,
            });
        }
        both.extend(mixed);
    }

    // b. A field that works as a secret, sent to more people than may write the row.
    let mut proof: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for d in r.doors.iter().filter(|d| matches!(d.kind, "fn" | "live fn" | "route")) {
        for l in &d.does.lookups {
            proof.entry(l.clone()).or_default().push(d.name.clone());
        }
    }
    for m in &r.models {
        let Some(read) = m.rules.iter().find(|x| x.op == "read") else { continue };
        let Some(readers) = dnf(&read.who, true).map(|d| people(&d)) else { continue };
        // (Rows that are each their reader's own: nobody is sent another's.)
        if !readers.is_empty() && readers.iter().all(|c| c.iter().any(|(a, yes)| *yes && matches!(a, Who::Own(_)))) {
            continue;
        }
        let writers: Vec<Dnf> =
            m.rules.iter().filter(|x| x.op != "read").filter_map(|x| dnf(&x.who, true).map(|d| people(&d))).collect();
        if writers.iter().any(|w| within(&readers, w)) {
            continue;
        }
        let Some(info) = schema.get(&m.name) else { continue };
        for f in info.fields.iter().filter(|f| !f.hidden && !f.private && f.name != info.key && f.refm.is_none()) {
            let used = proof.get(&(m.name.clone(), f.name.clone()));
            let named = f.kind == 's' && says_secret(&f.name);
            if used.is_none() && !named {
                continue;
            }
            let mut lines = vec![format!("read `{}` ({})", clip(&read.text, 150), read.at)];
            lines.extend(
                words(&read.who, &r.tested)
                    .iter()
                    .enumerate()
                    .map(|(i, w)| format!("  {}{w}", if i == 0 { "= " } else { "or " })),
            );
            let mut about = vec![m.name.clone()];
            if let Some(fns) = used {
                lines.push(format!(
                    "{} find{} the `{}` row by `{}` alone, from a value the caller sends: whoever knows it is taken at its word",
                    ticks(fns).join(", "),
                    if fns.len() == 1 { "s" } else { "" },
                    m.name,
                    f.name
                ));
                about.extend(fns.iter().cloned());
            } else {
                lines.push(format!("its name says a secret (`{}`); nothing here finds a row by it", f.name));
            }
            let writes: Vec<String> = m.rules.iter().filter(|x| x.op != "read").map(|x| op_name(m, x)).collect();
            if !writes.is_empty() {
                lines.push(format!("none of its write rules ({}) admits all of those readers", writes.join(", ")));
            }
            lines.push(match page_fields.get(&f.name) {
                Some(n) => format!(
                    "page code reads a `.{}` in {n} place{} (of this model or another)",
                    f.name,
                    if *n == 1 { "" } else { "s" }
                ),
                None => format!(
                    "no page code of this program reads a `.{}`: `hidden` would keep it from every page",
                    f.name
                ),
            });
            out.push(Look {
                parts: Vec::new(),
                kind: "secret",
                about,
                head: format!("`{}.{}` is sent to everyone who may read the row", m.name, f.name),
                lines,
            });
        }
    }

    // f. A test of membership that stands alone on a write, and is joined by more elsewhere.
    // (`said`: the operations such a look names. They are not said again below, as wider than an add.)
    let mut said: BTreeSet<String> = BTreeSet::new();
    struct Seen {
        name: String,
        write: bool,
        shapes: Vec<Shape>,
        own: bool,
    }
    let mut seen: Vec<Seen> = Vec::new();
    for m in &r.models {
        let owned =
            schema.get(&m.name).is_some_and(|i| i.fields.iter().any(|f| f.fill == Some("me") && f.name != i.key));
        for x in &m.rules {
            let Some(d) = dnf(&x.who, true) else { continue };
            for c in people(&d) {
                let shapes: Vec<Shape> = c.iter().filter(|(_, yes)| *yes).filter_map(|(a, _)| shape(a)).collect();
                let own = c.iter().any(|(a, yes)| *yes && matches!(a, Who::Own(_)));
                let write = matches!(x.op, "change" | "remove") || (x.op == "add" && !owned);
                let name = op_name(m, x);
                if !seen.iter().any(|s| s.name == name && s.shapes == shapes && s.own == own) {
                    seen.push(Seen { name, write, shapes, own });
                }
            }
        }
    }
    // What every test of a model's rows asks: `active: true`. A test that asks more is narrowed.
    let mut floor: BTreeMap<String, BTreeMap<String, Vec<Val>>> = BTreeMap::new();
    for sh in seen.iter().flat_map(|s| &s.shapes) {
        match floor.get_mut(&sh.0) {
            Some(f) => f.retain(|k, vs| sh.2.get(k) == Some(vs)),
            None => {
                floor.insert(sh.0.clone(), sh.2.clone());
            }
        }
    }
    let beyond = |sh: &Shape, than: &BTreeMap<String, Vec<Val>>| -> Vec<(String, String)> {
        sh.2.iter()
            .filter(|(k, vs)| than.get(*k) != Some(vs))
            .map(|(k, vs)| (k.clone(), vs.iter().map(|v| val_words(k, v)).collect::<Vec<_>>().join(" or ")))
            .collect()
    };
    let mut bases: Vec<Shape> = Vec::new();
    for s in &seen {
        if s.write && !s.own && s.shapes.len() == 1 && !bases.contains(&s.shapes[0]) {
            bases.push(s.shapes[0].clone());
        }
    }
    for base in &bases {
        let alone: Vec<String> = seen
            .iter()
            .filter(|s| s.write && !s.own && s.shapes.len() == 1 && &s.shapes[0] == base)
            .map(|s| s.name.clone())
            .collect();
        // What joins it elsewhere: more of the same row (`guest: false`), or a second row that is narrowed.
        let mut more: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut unasked: BTreeSet<String> = BTreeSet::new();
        for s in &seen {
            for sh in &s.shapes {
                let narrower = sh.0 == base.0
                    && sh.1 == base.1
                    && sh != base
                    && base.2.iter().all(|(k, vs)| sh.2.get(k).is_some_and(|ws| ws.iter().all(|w| vs.contains(w))));
                if narrower {
                    let extra = beyond(sh, &base.2);
                    unasked.extend(extra.iter().map(|e| format!("{}.{}", sh.0, e.0)));
                    let said: Vec<String> = extra.iter().map(|(k, v)| format!("{k}: {v}")).collect();
                    let names = more.entry(format!("the same row with {}", said.join(", "))).or_default();
                    if !names.contains(&s.name) {
                        names.push(s.name.clone());
                    }
                }
            }
            if s.shapes.contains(base) && s.shapes.len() > 1 {
                for other in s.shapes.iter().filter(|o| o.0 != base.0) {
                    let extra = beyond(other, floor.get(&other.0).unwrap_or(&BTreeMap::new()));
                    if extra.is_empty() {
                        continue;
                    }
                    unasked.extend(extra.iter().map(|e| format!("{}.{}", other.0, e.0)));
                    let names = more.entry(format!("and {}", shape_words(other))).or_default();
                    if !names.contains(&s.name) {
                        names.push(s.name.clone());
                    }
                }
            }
        }
        if more.is_empty() {
            continue;
        }
        let mut lines = vec![format!("it is all that is asked of who, for: {}", alone.join(" · "))];
        lines.push("elsewhere the same test comes with more:".into());
        for (extra, names) in &more {
            lines.push(format!("  {extra}: {}", list(names, 6)));
        }
        let unasked: Vec<String> = unasked.into_iter().collect();
        lines.push(format!(
            "so the first group never asks about {}: whoever has such a `{}` row passes, whatever {} say{}",
            ticks(&unasked).join(", "),
            base.0,
            if unasked.len() == 1 { "it" } else { "they" },
            if unasked.len() == 1 { "s" } else { "" }
        ));
        said.extend(alone.iter().cloned());
        let mut about: Vec<String> = alone.iter().map(|n| n.split('.').next().unwrap_or("").to_string()).collect();
        about.dedup();
        // (Rows that say who made them, in a field no rule of the group reads.)
        let made: Vec<String> = about
            .iter()
            .filter_map(|n| {
                let i = schema.get(n)?;
                let f = i.fields.iter().find(|f| f.fill == Some("me") && f.name != i.key)?;
                Some(format!("`{n}.{}`", f.name))
            })
            .collect();
        if !made.is_empty() {
            lines.push(format!(
                "nor about who made the row, which it says ({}): one such person may change or remove another's",
                made.join(", ")
            ));
        }
        out.push(Look {
            parts: Vec::new(),
            kind: "membership",
            about,
            head: format!("`{}` alone decides some writes, and not others", shape_words(base)),
            lines,
        });
    }

    // c. A change or a removal open to more people than an add.
    for m in &r.models {
        let Some(add) = m.rules.iter().find(|x| x.op == "add") else { continue };
        let Some(adders) = dnf(&add.who, true).map(|d| people(&d)) else { continue };
        for x in m.rules.iter().filter(|x| matches!(x.op, "change" | "remove")) {
            let Some(these) = dnf(&x.who, true).map(|d| people(&d)) else { continue };
            if within(&adders, &these) && !within(&these, &adders) && !said.contains(&op_name(m, x)) {
                let mut lines = vec![format!("add `{}` ({})", clip(&add.text, 150), add.at)];
                lines.push(format!("{} `{}` ({})", x.op, clip(&x.text, 150), x.at));
                lines.push(format!("  = {}", words(&x.who, &r.tested).join(" or ")));
                out.push(Look {
                    parts: Vec::new(),
                    kind: "wider-write",
                    about: vec![m.name.clone()],
                    head: format!("`{}`: more people may {} a row than may add one", op_name(m, x), x.op),
                    lines,
                });
            }
        }
    }

    // d. A rule that is always the same answer.
    for m in &r.models {
        for x in &m.rules {
            let Some(d) = dnf(&x.who, true) else { continue };
            let always = d.iter().any(|c| c.is_empty())
                || d.iter().any(|c| {
                    c.len() == 1
                        && d.iter().any(|o| o.len() == 1 && c.iter().all(|(a, y)| o.contains(&(a.clone(), !*y))))
                });
            let said = if d.is_empty() {
                "can never pass: its tests cannot hold together, so it is closed to the page"
            } else if always && x.op != "read" {
                "passes for anyone, signed in or not"
            } else if always && x.text != "anyone" {
                "passes for anyone, though it is written as a test"
            } else {
                continue;
            };
            out.push(Look {
                parts: Vec::new(),
                kind: "constant",
                about: vec![m.name.clone()],
                head: format!("`{}` {said}", op_name(m, x)),
                lines: vec![format!("`{}` ({})", clip(&x.text, 150), x.at)],
            });
        }
    }

    // e. Calls anyone may make, where people sign in; and routes that write.
    let open: Vec<&Door> = calls.iter().copied().filter(|d| d.open).collect();
    if !open.is_empty() {
        let secret = |d: &Door| {
            d.params.iter().find(|p| says_secret(&p.0) || p.0 == "key" || p.0 == "code").map(|p| p.0.clone())
        };
        let mut lines = Vec::new();
        let (plain, rest): (Vec<&Door>, Vec<&Door>) =
            open.iter().copied().partition(|d| !d.does.asks && secret(d).is_none());
        if !plain.is_empty() {
            lines.push("these never ask who is calling, and take nothing named as a secret:".into());
            for d in &plain {
                let mut did =
                    vec![touches_some(&d.does, 4), list(&d.does.effects.iter().cloned().collect::<Vec<_>>(), 4)];
                did.retain(|x| !x.is_empty());
                let params: Vec<&str> = d.params.iter().map(|p| p.0.as_str()).collect();
                lines.push(format!(
                    "  `{}({})` ({}){}",
                    d.name,
                    params.join(", "),
                    d.at,
                    if did.is_empty() { ": touches no model".into() } else { format!(": {}", did.join(" · ")) }
                ));
            }
        }
        let asking: Vec<String> =
            rest.iter().filter(|d| d.does.asks).map(|d| format!("`{}` ({})", d.name, d.at)).collect();
        if !asking.is_empty() {
            lines.push(format!(
                "these ask who is calling in their own body (`auth.me`, `T.as(me)`): {}",
                asking.join(", ")
            ));
        }
        let keyed: Vec<String> = rest
            .iter()
            .filter(|d| !d.does.asks)
            .map(|d| format!("`{}` (`{}`, {})", d.name, secret(d).unwrap_or_default(), d.at))
            .collect();
        if !keyed.is_empty() {
            lines.push(format!(
                "these take a parameter named as a secret, and what they do with it is in their body: {}",
                keyed.join(", ")
            ));
            lines.push("  (a fn that only another back end calls can say `requires peer`: the runtime then checks a signature)".into());
        }
        lines.push("each answers whoever reaches the back end, signed in or not; `requires signedIn` (or a rule: `requires admin`) on the line refuses the rest at the door, and `requires anyone` says it is meant to be open".into());
        out.push(Look {
            parts: Vec::new(),
            kind: "open-call",
            about: open.iter().map(|d| d.name.clone()).collect(),
            head: format!(
                "{} `server fn`{} with no `requires`, in a program where people sign in",
                open.len(),
                if open.len() == 1 { "" } else { "s" }
            ),
            lines,
        });
    }
    for d in r.doors.iter().filter(|d| d.kind == "route") {
        let wrote: BTreeSet<&str> =
            d.does.ops.iter().filter(|o| WRITES.contains(&o.1.as_str())).map(|o| o.0.as_str()).collect();
        if wrote.is_empty() || d.requires.is_some() {
            continue;
        }
        let names: Vec<String> = wrote.iter().map(|n| n.to_string()).collect();
        out.push(Look {
            parts: Vec::new(),
            kind: "route-writes",
            about: vec![d.name.clone()],
            head: format!("the route `{}` writes {} and assumes no session", d.name, list(&names, 6)),
            lines: vec![format!(
                "{}: anyone who can reach the address runs it; what it checks is in its body ({} `fail`{})",
                d.at,
                d.does.fails,
                if d.does.lookups.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; it finds a row by {}",
                        d.does.lookups.iter().map(|l| format!("`{}.{}`", l.0, l.1)).collect::<Vec<_>>().join(", ")
                    )
                }
            )],
        });
    }

    // An event sent to every open page, where people sign in.
    if r.auth {
        let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for d in &r.doors {
            for e in d.does.emits.iter().filter(|e| e.starts_with("emit ")) {
                by.entry(e.replace("emit ", "")).or_default().push(d.name.clone());
            }
        }
        if !by.is_empty() {
            let lines: Vec<String> =
                by.iter().map(|(e, fns)| format!("{e}: sent by {}", list(&ticks(fns), 4))).collect();
            out.push(Look {
                parts: Vec::new(),
                kind: "emit",
                about: by.values().flatten().cloned().collect(),
                head: "`emit` reaches every open page, signed in or not".into(),
                lines: [lines, vec!["`emitTo(userId, …)` sends to one person's pages".into()]].concat(),
            });
        }
    }

    // The rest of (a), in a line: written both ways, and the page does ask directly.
    if !both.is_empty() {
        out.push(Look {
            parts: both.clone(),
            kind: "both-ways",
            about: both.iter().map(|b| b.split('.').next().unwrap_or("").to_string()).collect(),
            head: "written by a page directly and by `server fn`s too (the fn's own checks are not the rule's)".into(),
            lines: Vec::new(),
        });
    }

    // Doors no page code of the program uses.
    let mut unused: Vec<String> = Vec::new();
    for m in &r.models {
        // (A row a page's write points at must be one it may read: that uses `read` too.)
        let pointed = r.models.iter().any(|o| {
            o.rules.iter().any(|x| x.op != "read")
                && schema.get(&o.name).is_some_and(|i| i.fields.iter().any(|f| f.refm.as_deref() == Some(&m.name)))
        });
        let mut ops: Vec<&str> = Vec::new();
        for op in ["read", "add", "change", "remove"] {
            // (`T.as(me)` in a `server fn` asks as a page would: that uses the rule too.)
            let as_me = r.doors.iter().any(|d| d.does.ops.iter().any(|o| o.0 == m.name && o.2 && rule_of(&o.1) == op));
            if !m.rules.iter().any(|x| x.op == op) || m.asked.contains(op) || as_me {
                continue;
            }
            if op == "read" && (pointed || !m.files.is_empty() || m.rules.iter().any(|x| x.op != "read")) {
                continue;
            }
            ops.push(op);
        }
        if !ops.is_empty() {
            unused.push(format!("{}: {}", m.name, ops.join(", ")));
        }
    }
    if !unused.is_empty() {
        out.push(Look {
            parts: unused.clone(),
            kind: "unused",
            about: unused.iter().map(|u| u.split(':').next().unwrap_or("").to_string()).collect(),
            head: "open to a page by a rule, and asked for by no page code of this program".into(),
            lines: vec!["(an agent, a script or another client may still ask: the rule is the door)".into()],
        });
    }
    out
}

/// The models a piece of code writes and reads, in a line.
fn touches(d: &Does) -> String {
    touches_some(d, usize::MAX)
}

fn touches_some(d: &Does, most: usize) -> String {
    let mut parts = Vec::new();
    for (word, writes) in [("writes", true), ("reads", false)] {
        let mut names: Vec<String> = Vec::new();
        for (t, op, as_me) in &d.ops {
            if WRITES.contains(&op.as_str()) != writes {
                continue;
            }
            // (`as me`: asked as the caller, so under the model's rules.)
            let plain = d.ops.iter().any(|o| &o.0 == t && WRITES.contains(&o.1.as_str()) == writes && !o.2);
            let name = if *as_me && !plain { format!("{t} (as me)") } else { t.clone() };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if !names.is_empty() {
            parts.push(format!("{word} {}", list(&names, most.min(names.len()))));
        }
    }
    parts.join(" · ")
}

// ---- Written out

const WIDE: usize = 108;

/// `text` over lines no wider than WIDE: the first after `head`, the rest under where it began.
fn wrap(head: &str, text: &str, out: &mut String) {
    hang(head, head.chars().count(), text, out)
}

/// The same, with the later lines `indent` in.
fn hang(head: &str, indent: usize, text: &str, out: &mut String) {
    let pad = " ".repeat(indent);
    let mut line = head.to_string();
    let mut empty = true;
    for word in text.split(' ') {
        if !empty && line.chars().count() + 1 + word.chars().count() > WIDE {
            out.push_str(line.trim_end());
            out.push('\n');
            line = pad.clone();
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line.push_str(word);
        empty = false;
    }
    out.push_str(line.trim_end());
    out.push('\n');
}

fn model_text(m: &ModelRow, tested: &Tested, whole: bool, out: &mut String) {
    out.push_str(&format!(
        "\n{}  ({}){}\n",
        m.name,
        m.at,
        if m.readonly { "  readonly: this program only reads it" } else { "" }
    ));
    let fields: Vec<String> = m
        .fields
        .iter()
        .map(|f| if f.marks.is_empty() { f.name.clone() } else { format!("{} ({})", f.name, f.marks.join(", ")) })
        .collect();
    wrap("  fields  ", &fields.join(" · "), out);
    // Operations that share a rule share a line: `read, remove  if user == me`.
    let mut shown: Vec<(Vec<&str>, &Rule)> = Vec::new();
    for r in &m.rules {
        match shown
            .iter_mut()
            .find(|s| s.1.text == r.text && s.1.fields == r.fields && s.1.then.is_none() && r.then.is_none())
        {
            Some(s) => s.0.push(r.op),
            None => shown.push((vec![r.op], r)),
        }
    }
    // (What no `change` rule names is said under the last of them.)
    let named: Vec<&Rule> = m.rules.iter().filter(|r| r.op == "change").collect();
    let free: Vec<&str> = m
        .fields
        .iter()
        .filter(|_| !named.is_empty() && named.iter().all(|r| !r.fields.is_empty()))
        .filter(|f| !named.iter().any(|r| r.fields.contains(&f.name)) && !f.marks.iter().any(|k| k == "key"))
        .map(|f| f.name.as_str())
        .collect();
    let last = shown.iter().rposition(|s| s.0.contains(&"change"));
    for (at, (ops, r)) in shown.iter().enumerate() {
        let then = r.then.as_ref().map(|t| format!(" then {}", t.0)).unwrap_or_default();
        let head = format!("  {:<7} ", ops.join(", "));
        if r.fields.is_empty() {
            hang(&head, 10, &format!("{}{then}", r.text), out);
        } else {
            // (The fields a `change` rule is for, then its test under them.)
            hang(&head, 10, &r.fields.join(", "), out);
            hang("          ", 10, &format!("{}{then}", r.text), out);
        }
        if let Some(full) = &r.out {
            wrap("            written out: ", full, out);
        }
        if r.text != "anyone" {
            for (i, w) in words(&r.who, tested).iter().enumerate() {
                wrap(if i == 0 { "            = " } else { "           or " }, w, out);
            }
        } else {
            out.push_str("            = anyone, signed in or not\n");
        }
        if let Some((_, t)) = &r.then {
            wrap("            and the row as it would become: ", &words(t, tested).join(" or "), out);
        }
        if ops.contains(&"add") && !m.kept.is_empty() {
            wrap("            a page's add gives any field but: ", &m.kept.join(", "), out);
        }
        if Some(at) == last && !free.is_empty() {
            wrap("            no rule names (so no page changes): ", &free.join(", "), out);
        }
    }
    if !m.closed.is_empty() {
        let why = if m.readonly { "not this program's to do, or closed to the page" } else { "closed to the page" };
        out.push_str(&format!("  {}: {why}\n", m.closed.join(", ")));
    }
    for (field, path) in &m.files {
        out.push_str(&format!("  file    {field}: {path}, for whoever may read the row\n"));
    }
    if !m.hooks.is_empty() {
        let all: Vec<String> = m
            .hooks
            .iter()
            .map(|h| format!("{} {} ({}{})", h.when, h.op, h.at, if h.refuses { ", can refuse" } else { "" }))
            .collect();
        wrap("  hooks   ", &all.join(" · "), out);
    }
    for (word, uses) in [("written", &m.writes), ("read", &m.reads)] {
        if uses.is_empty() {
            continue;
        }
        let mut by: Vec<String> = Vec::new();
        for u in uses.iter() {
            let name = if u.as_me { format!("{} (as me)", u.by) } else { u.by.clone() };
            if !by.contains(&name) {
                by.push(name);
            }
        }
        let most = if whole { by.len() } else { 8 };
        hang(&format!("  {:<10} ", format!("{word} by")), 13, &list(&by, most), out);
    }
}

fn door_text(d: &Door, auth: bool, out: &mut String) {
    let params: Vec<String> =
        d.params.iter().map(|(n, t)| if t.is_empty() { n.clone() } else { format!("{n}: {t}") }).collect();
    let sig = match d.kind {
        "fn" | "live fn" => format!(
            "{}{}({}){}",
            if d.kind == "live fn" { "live " } else { "" },
            d.name,
            params.join(", "),
            if d.returns.is_empty() { String::new() } else { format!(": {}", d.returns) }
        ),
        _ => d.name.clone(),
    };
    let needs = match (&d.requires, d.kind) {
        (Some(r), _) if r == "peer" => "requires peer: other back ends only".to_string(),
        (Some(r), _) if r == "anyone" => "requires anyone: open to anyone on the internet, and says so".to_string(),
        (Some(r), _) => format!("requires {r}"),
        (None, "fn" | "live fn") if d.open => "no requires: OPEN TO ANYONE ON THE INTERNET".to_string(),
        (None, "fn" | "live fn") => "no requires".to_string(),
        (None, "route") => "no session assumed: anyone who reaches the address".to_string(),
        (None, _) => String::new(),
    };
    let _ = auth;
    let needs = match &d.limit {
        Some(l) => format!("{needs}{}limit {l}", if needs.is_empty() { "" } else { " · " }),
        None => needs,
    };
    hang("  ", 6, &format!("{sig}   {needs}   ({})", d.at).replace("      ", "   "), out);
    if let Some(full) = &d.out {
        wrap("      requires, written out: ", full, out);
    }
    let mut said = Vec::new();
    let touched = touches(&d.does);
    if !touched.is_empty() {
        said.push(touched);
    }
    if d.does.fails > 0 {
        said.push(format!("{} `fail`", d.does.fails));
    }
    if !d.does.effects.is_empty() {
        said.push(d.does.effects.iter().cloned().collect::<Vec<_>>().join(", "));
    }
    if matches!(d.kind, "fn" | "live fn" | "route") && d.requires.is_none() {
        said.push(if d.does.asks {
            "asks who is calling (auth.me)".into()
        } else {
            "never asks who is calling".to_string()
        });
    }
    if !said.is_empty() {
        wrap("      ", &said.join(" · "), out);
    }
}

/// The model a part of a look is about: `Invite.remove (…)`, `Place: remove`.
fn part_of(part: &str) -> &str {
    part.split(['.', ':']).next().unwrap_or("")
}

fn look_text(i: usize, l: &Look, only: Option<&str>, out: &mut String) {
    wrap(&format!("{:>3}. ", i + 1), &l.head, out);
    let parts: Vec<&str> =
        l.parts.iter().filter(|p| only.is_none_or(|o| part_of(p) == o)).map(|p| p.as_str()).collect();
    if !parts.is_empty() {
        wrap("     ", &parts.join(" · "), out);
    }
    for line in &l.lines {
        let inner = line.len() - line.trim_start().len();
        wrap(&format!("     {}", " ".repeat(inner)), line.trim_start(), out);
    }
}

impl Report {
    fn calls(&self) -> impl Iterator<Item = &Door> {
        self.doors.iter().filter(|d| matches!(d.kind, "fn" | "live fn"))
    }

    /// The calls anyone on the internet may make, where people sign in: those that say nothing of
    /// who may, and those that say anyone may; and how many of them say it.
    fn open_calls(&self) -> (usize, usize) {
        let said = self.calls().filter(|d| self.says_anyone(d)).count();
        (self.calls().filter(|d| d.open).count() + said, said)
    }

    fn says_anyone(&self, d: &Door) -> bool {
        self.auth && d.requires.as_deref() == Some("anyone")
    }

    /// Whether the program has a model, a call, a route or a room of this name.
    pub fn has(&self, name: &str) -> bool {
        self.models.iter().any(|m| m.name == name) || self.doors.iter().any(|d| d.name == name)
    }

    /// The report as a person reads it. `only`: one model or one call, with what is worth a look about it.
    pub fn text(&self, only: Option<&str>) -> String {
        let mut out = String::new();
        if let Some(name) = only {
            for m in self.models.iter().filter(|m| m.name == name) {
                model_text(m, &self.tested, true, &mut out);
            }
            for d in self.doors.iter().filter(|d| d.name == name) {
                out.push('\n');
                door_text(d, self.auth, &mut out);
            }
            let about: Vec<&Look> = self.looks.iter().filter(|l| l.about.iter().any(|a| a == name)).collect();
            if !about.is_empty() {
                out.push_str(&format!("\nWorth a look ({})\n", about.len()));
                for (i, l) in about.iter().enumerate() {
                    look_text(i, l, only, &mut out);
                }
            }
            return out.trim_start_matches('\n').to_string();
        }
        let (open, said) = self.open_calls();
        let routes = self.doors.iter().filter(|d| d.kind == "route").count();
        out.push_str(&format!("Who may do what: {}\n", self.entry));
        let mut counts = vec![
            format!("{} model{}", self.models.len(), if self.models.len() == 1 { "" } else { "s" }),
            format!("{} call{}", self.calls().count(), if self.calls().count() == 1 { "" } else { "s" }),
        ];
        if self.auth {
            let by_word = match said {
                0 => String::new(),
                n if n == open => format!(" (by `requires anyone`)"),
                n => format!(" ({n} by `requires anyone`)"),
            };
            counts.push(format!("{open} open to anyone on the internet{by_word}"));
        }
        counts.push(format!("{routes} route{}", if routes == 1 { "" } else { "s" }));
        counts.push(format!("{} worth a look", self.looks.len()));
        out.push_str(&format!("  {}\n", counts.join(" · ")));
        wrap(
            "  ",
            if self.auth {
                "People sign in here: `me` is who is signed in on the call, or none."
            } else {
                "Nobody signs in here (the program does not use `auth`): every caller is anyone."
            },
            &mut out,
        );
        wrap("  ", "A rule is for what a page asks, and for anyone who sends what a page would. The back end's own code (a `server fn`, a hook, a route, `server start`, `server every`) is not under the rules unless it asks `T.as(me)`.", &mut out);
        if !self.models.is_empty() {
            out.push_str("\nMODELS\n");
            wrap("  ", "= me: filled with who is signed in, never a page's to give · hidden: never sent to a page · private: sent only to the person it names · `this row` in an add is the row as it would be kept · written by, read by: the back end's own code that does, with no rule asked (as me: under the rules)", &mut out);
            for m in &self.models {
                model_text(m, &self.tested, false, &mut out);
            }
        }
        if !self.local.is_empty() {
            wrap("\n  kept in each browser, the page's own (no rules): ", &self.local.join(", "), &mut out);
        }
        if !self.rules.is_empty() {
            out.push_str("\nRULES  (a named test: a model's line and a `requires` may both name it)\n");
            for (sig, test, at, users) in &self.rules {
                hang("  ", 6, &format!("{sig} = {test}   ({at})"), &mut out);
                let by = if users.is_empty() {
                    "named by nothing".to_string()
                } else {
                    format!("named by {}", list(users, 12))
                };
                wrap("      ", &by, &mut out);
            }
        }
        if self.calls().count() > 0 {
            out.push_str("\nCALLS  (POST /rpc/<name>; a `server fn` reads and writes models with no rule asked, unless marked `as me`)\n");
            for d in self.calls() {
                door_text(d, self.auth, &mut out);
            }
        }
        if !self.externs.is_empty() {
            out.push_str("\nCALLS OUT  (`extern server fn`: another back end answers; never a page's to call)\n");
            for x in &self.externs {
                let who = if x.as_me { ", as who is signed in" } else { "" };
                let by = if x.callers.is_empty() {
                    "nothing calls it".into()
                } else {
                    format!("called by {}", list(&x.callers, 6))
                };
                wrap("  ", &format!("{} at {}{who}   {by}   ({})", x.name, x.address, x.at), &mut out);
            }
        }
        if routes > 0 {
            out.push_str("\nROUTES\n");
            for d in self.doors.iter().filter(|d| d.kind == "route") {
                door_text(d, self.auth, &mut out);
            }
        }
        if let Some(g) = self.doors.iter().find(|d| d.kind == "room") {
            out.push_str("\nCALL ROOMS\n");
            door_text(g, self.auth, &mut out);
        }
        let listens: Vec<&Door> = self.doors.iter().filter(|d| d.kind == "listen").collect();
        if !listens.is_empty() {
            out.push_str(
                "\nCONNECTIONS IT ACCEPTS  (`server listen`, below HTTP: anyone who reaches the port may connect)\n",
            );
            for d in listens {
                door_text(d, self.auth, &mut out);
            }
        }
        let work: Vec<&Door> =
            self.doors.iter().filter(|d| matches!(d.kind, "start" | "every" | "job" | "at" | "migrate")).collect();
        if !work.is_empty() {
            out.push_str("\nTHE BACK END'S OWN WORK  (no door: nobody calls these)\n");
            for d in work {
                door_text(d, self.auth, &mut out);
            }
        }
        let run = programs(&self.doors);
        if !run.is_empty() {
            out.push_str("\nPROGRAMS IT MAY RUN  (`proc.run`, `proc.start`: each is a list, never a shell's line, unless it says `sh`)\n");
            for (program, by) in &run {
                wrap("  ", &format!("{program}   run by {}", list(by, 6)), &mut out);
            }
        }
        let open = connections(&self.doors);
        if !open.is_empty() {
            out.push_str("\nCONNECTIONS IT MAY OPEN  (`tcp.open` host:port, `ws.open` address)\n");
            for (to, by) in &open {
                wrap("  ", &format!("{to}   opened by {}", list(by, 6)), &mut out);
            }
        }
        out.push_str("\nTHE RUNTIME'S OWN DOORS\n");
        for (door, said) in &self.runtime {
            wrap("  ", door, &mut out);
            wrap("      ", said, &mut out);
        }
        out.push_str(&format!("\nWORTH A LOOK ({})\n", self.looks.len()));
        if self.looks.is_empty() {
            out.push_str("  nothing stands out. That is not a verdict either: the table above is what to read.\n");
        } else {
            wrap("  ", "Facts about the rules, set side by side; none is a verdict. Whether a rule is the right one is yours to say.", &mut out);
            for (i, l) in self.looks.iter().enumerate() {
                look_text(i, l, None, &mut out);
            }
        }
        out
    }

    /// The report as data (`--json`): the shape is in docs/back-end.md, "Who may do what".
    pub fn json(&self, only: Option<&str>) -> String {
        let s = |t: &str| Json::Str(t.to_string());
        let strs = |ts: &[String]| Json::Arr(ts.iter().map(|t| s(t)).collect());
        let obj = |fs: Vec<(&str, Json)>| Json::Obj(fs.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
        let num = |n: usize| Json::Num(n.to_string());
        let keep = |name: &str| only.is_none_or(|o| o == name);
        let uses = |us: &[Use]| {
            Json::Arr(
                us.iter()
                    .map(|u| obj(vec![("by", s(&u.by)), ("op", s(&u.op)), ("as_me", Json::Bool(u.as_me))]))
                    .collect(),
            )
        };
        let does = |d: &Does| {
            let ops = |writes: bool| {
                Json::Arr(
                    d.ops
                        .iter()
                        .filter(|o| WRITES.contains(&o.1.as_str()) == writes)
                        .map(|o| obj(vec![("model", s(&o.0)), ("op", s(&o.1)), ("as_me", Json::Bool(o.2))]))
                        .collect(),
                )
            };
            vec![
                ("writes", ops(true)),
                ("reads", ops(false)),
                ("fails", num(d.fails)),
                ("asks_who", Json::Bool(d.asks)),
                ("effects", strs(&d.effects.iter().cloned().collect::<Vec<_>>())),
                ("reaches", strs(&d.calls.iter().cloned().collect::<Vec<_>>())),
            ]
        };
        let models: Vec<Json> = self
            .models
            .iter()
            .filter(|m| keep(&m.name))
            .map(|m| {
                let fields = m
                    .fields
                    .iter()
                    .map(|f| obj(vec![("name", s(&f.name)), ("type", s(&f.ty)), ("marks", strs(&f.marks))]))
                    .collect();
                let rules = m
                    .rules
                    .iter()
                    .map(|r| {
                        let mut all = vec![
                            ("op", s(r.op)),
                            ("fields", strs(&r.fields)),
                            ("rule", s(&r.text)),
                            ("admits", strs(&words(&r.who, &self.tested))),
                            ("at", s(&r.at)),
                            ("asked_by_page", Json::Bool(m.asked.contains(r.op))),
                        ];
                        if let Some((text, w)) = &r.then {
                            all.push(("then", s(text)));
                            all.push(("then_admits", strs(&words(w, &self.tested))));
                        }
                        if let Some(full) = &r.out {
                            all.push(("written_out", s(full)));
                        }
                        obj(all)
                    })
                    .collect();
                let hooks = m
                    .hooks
                    .iter()
                    .map(|h| {
                        obj(vec![
                            ("when", s(&h.when)),
                            ("op", s(&h.op)),
                            ("at", s(&h.at)),
                            ("can_refuse", Json::Bool(h.refuses)),
                        ])
                    })
                    .collect();
                let files = m.files.iter().map(|(f, p)| obj(vec![("field", s(f)), ("path", s(p))])).collect();
                obj(vec![
                    ("name", s(&m.name)),
                    ("at", s(&m.at)),
                    ("readonly", Json::Bool(m.readonly)),
                    ("fields", Json::Arr(fields)),
                    ("rules", Json::Arr(rules)),
                    ("closed", Json::Arr(m.closed.iter().map(|c| s(c)).collect())),
                    ("add_never_gives", strs(&m.kept)),
                    ("hooks", Json::Arr(hooks)),
                    ("files", Json::Arr(files)),
                    ("written_by", uses(&m.writes)),
                    ("read_by", uses(&m.reads)),
                ])
            })
            .collect();
        let door = |d: &Door| {
            let params = d.params.iter().map(|(n, t)| obj(vec![("name", s(n)), ("type", s(t))])).collect();
            let mut all = vec![
                ("name", s(&d.name)),
                ("kind", s(d.kind)),
                ("requires", d.requires.as_ref().map(|r| s(r)).unwrap_or(Json::Null)),
                ("requires_written_out", d.out.as_ref().map(|r| s(r)).unwrap_or(Json::Null)),
                ("limit", d.limit.as_ref().map(|r| s(r)).unwrap_or(Json::Null)),
                ("open", Json::Bool(d.open || self.says_anyone(d))),
                ("params", Json::Arr(params)),
                ("returns", s(&d.returns)),
                ("at", s(&d.at)),
            ];
            all.extend(does(&d.does));
            obj(all)
        };
        let of = |kinds: &[&str]| -> Json {
            Json::Arr(self.doors.iter().filter(|d| kinds.contains(&d.kind) && keep(&d.name)).map(door).collect())
        };
        let externs = self
            .externs
            .iter()
            .filter(|x| keep(&x.name))
            .map(|x| {
                obj(vec![
                    ("name", s(&x.name)),
                    ("at_address", s(&x.address)),
                    ("as_me", Json::Bool(x.as_me)),
                    ("at", s(&x.at)),
                    ("called_by", strs(&x.callers)),
                ])
            })
            .collect();
        let looks = self
            .looks
            .iter()
            .filter(|l| only.is_none_or(|o| l.about.iter().any(|a| a == o)))
            .map(|l| {
                obj(vec![
                    ("kind", s(l.kind)),
                    ("about", strs(&l.about)),
                    ("head", s(&l.head)),
                    ("lines", strs(&l.lines)),
                    (
                        "parts",
                        strs(
                            &l.parts
                                .iter()
                                .filter(|p| only.is_none_or(|o| part_of(p) == o))
                                .cloned()
                                .collect::<Vec<_>>(),
                        ),
                    ),
                ])
            })
            .collect();
        let runtime = self.runtime.iter().map(|(d, w)| obj(vec![("door", s(d)), ("who", s(w))])).collect();
        let mut whole = obj(vec![
            ("program", s(&self.entry)),
            ("auth", Json::Bool(self.auth)),
            ("open_calls", num(self.open_calls().0)),
            ("models", Json::Arr(models)),
            ("local_models", strs(&self.local)),
            (
                "rules",
                Json::Arr(
                    self.rules
                        .iter()
                        .map(|(sig, test, at, users)| {
                            obj(vec![("rule", s(sig)), ("test", s(test)), ("at", s(at)), ("named_by", strs(users))])
                        })
                        .collect(),
                ),
            ),
            ("calls", of(&["fn", "live fn"])),
            ("externs", Json::Arr(externs)),
            ("routes", of(&["route"])),
            ("rooms", of(&["room"])),
            ("hooks", of(&["hook"])),
            ("work", of(&["start", "every", "job", "at", "migrate"])),
            (
                "programs",
                Json::Arr(
                    programs(&self.doors)
                        .iter()
                        .map(|(p, by)| obj(vec![("program", s(p.trim_matches('"'))), ("run_by", strs(by))]))
                        .collect(),
                ),
            ),
            (
                "connections",
                Json::Arr(
                    connections(&self.doors)
                        .iter()
                        .map(|(to, by)| obj(vec![("to", s(to)), ("opened_by", strs(by))]))
                        .collect(),
                ),
            ),
            ("runtime", Json::Arr(runtime)),
            ("worth_a_look", Json::Arr(looks)),
        ]);
        // (`listens` is there only for a program that has a `server listen`.)
        if let (Json::Obj(fs), true) = (&mut whole, self.doors.iter().any(|d| d.kind == "listen")) {
            fs.push(("listens".into(), of(&["listen"])));
        }
        whole.pretty()
    }
}
