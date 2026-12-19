//! Models: what the `model` declarations of a program mean.
//!
//! `read` turns the declarations into a `Schema` and refuses what is wrong in
//! them; the checker types the operations from it, the emitter writes it out
//! as the data the runtime's engine reads (`runtime/shared/model.mote`), and
//! `plan` compares it with `schema.lock` to say what SQL a database needs to
//! follow the source, or what change needs a word from a person first.
//!
//! A model is one SQLite table named for it. Kinds to columns: `s` TEXT
//! (string, id, a reference), `n` REAL (number), `i` INTEGER (int, time), `b`
//! INTEGER (bool), `j` TEXT holding JSON (lists, records, json), `y` BLOB
//! (bytes). Whether a field may be none, and what a reference points at, are
//! the engine's to keep, not the table's: so no change to them needs a table
//! made again.

use crate::ast::*;
use crate::diag::{json_str, Diag};
use std::collections::BTreeMap;

pub const READS: &[&str] = &["get", "one", "find", "count", "has", "search", "searchCount", "sum", "min", "max"];
/// The reads that take rows together (`count` with `{by}` too): the back end's alone.
pub const GROUPS: &[&str] = &["sum", "min", "max"];
/// The reads a model has only with a full-text index (`index text fulltext`).
pub const SEARCHES: &[&str] = &["search", "searchCount"];
pub const WRITES: &[&str] = &["add", "addAll", "set", "setAll", "del", "take", "put"];
/// The words of a filter that compare: `{at: after(t)}`.
pub const WORDS: &[&str] = &["after", "before", "between", "startsWith"];

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub kind: char,
    pub opt: bool,
    /// The type as written, without its `?`.
    pub ty: Ty,
    /// A default that is a value, as JSON.
    pub lit: Option<String>,
    /// A default the engine makes: `uid`, `now`, `me`.
    pub fill: Option<&'static str>,
    pub always: bool,
    pub unique: bool,
    pub hidden: bool,
    /// `= me private`: the page of the person it names is given it; anyone else's is given none,
    /// and can neither filter nor order by it.
    pub private: bool,
    /// A `file`: kept as {id, name, type, size}, its bytes in the data folder.
    pub file: bool,
    /// The model a reference points at, and what happens to this row when
    /// that one goes: `restrict`, `cascade`, `clear`.
    pub refm: Option<String>,
    pub gone: &'static str,
    pub was: Option<String>,
    pub pos: Pos,
}

impl Field {
    /// Whether adding a row may leave it out.
    pub fn optional(&self) -> bool {
        self.opt || self.lit.is_some() || self.fill.is_some()
    }
    /// Whether a filter, an order or an index may name it.
    pub fn plain(&self) -> bool {
        !matches!(self.kind, 'j' | 'y')
    }
}

#[derive(Clone, Debug)]
pub struct Info {
    pub name: String,
    pub local: bool,
    pub key: String,
    pub fields: Vec<Field>,
    pub uniques: Vec<Vec<String>>,
    pub indexes: Vec<Vec<String>>,
    /// `index text, title fulltext`: the fields its full-text index is kept over (none: no index).
    pub fulltext: Vec<String>,
    /// Each operation the page may ask for (`read`, `add`, `change`, `remove`), with its
    /// rule as the engine reads it and as it was written; `then` is `change`'s second test.
    /// `change` may have several rules, each for the fields it names: its data is the list
    /// `[[fields or 0, test, then-test or 0]…]`.
    pub rules: BTreeMap<String, (String, String)>,
    /// The fields a page may change, when every `change` rule names its fields (None: any).
    pub changes: Option<Vec<String>>,
    /// The models the `read` rule looks into (`exists(Other, …)`), each with the field of
    /// that model every such test matches with `me`, if there is one: a row of it then
    /// matters only to the person it names.
    pub near: Vec<(String, Option<String>)>,
    /// The test, what to tell the person, and the fields the test reads.
    pub checks: Vec<(Expr, String, Vec<String>)>,
    pub was: Option<String>,
    pub dropped: Vec<String>,
    /// `readonly Name` in this program: it reads the model and never writes it.
    pub readonly: bool,
    /// `confirmed`: a write of it from the page waits for the back end before it shows.
    pub confirmed: bool,
    pub pos: Pos,
}

impl Info {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }
    pub fn key_field(&self) -> &Field {
        self.field(&self.key).expect("a model has its key")
    }
    /// The rule an operation answers to, when the page asks.
    pub fn rule_of(op: &str) -> &'static str {
        match op {
            "add" | "addAll" => "add",
            "set" | "setAll" | "take" | "put" => "change",
            "del" => "remove",
            _ => "read",
        }
    }
    /// Whether any of these fields is hidden from the page.
    pub fn hides(&self, fields: &[String]) -> bool {
        fields.iter().any(|n| self.field(n).is_some_and(|f| f.hidden))
    }
    pub fn open(&self, op: &str) -> bool {
        // (`put` is an add where the row is not there, a change where it is: the page needs both.)
        self.local || (self.rules.contains_key(Info::rule_of(op)) && (op != "put" || self.rules.contains_key("add")))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Schema {
    pub models: Vec<Info>,
    /// `dropped Name` lines: removed models whose data may go.
    pub dropped: Vec<String>,
    /// `log` and `fact` declarations (`stream.rs`): not models, and in nothing that lists them.
    pub streams: Vec<crate::stream::Stream>,
}

impl Schema {
    /// A log or a fact, by name.
    pub fn stream(&self, name: &str) -> Option<&crate::stream::Stream> {
        self.streams.iter().find(|s| s.name() == name)
    }
    pub fn get(&self, name: &str) -> Option<&Info> {
        self.models.iter().find(|m| m.name == name)
    }
    pub fn any(&self, local: bool) -> bool {
        self.models.iter().any(|m| m.local == local)
    }
    /// Whether anything asks who is signed in.
    pub fn uses_me(&self) -> bool {
        self.models.iter().any(|m| {
            m.fields.iter().any(|f| f.fill == Some("me")) || m.rules.values().any(|r| r.0.contains("[\"me\"]"))
        })
    }
}

/// How tightly a binary operator binds, as the parser has it (`parse.rs`, `BIN`; `in` is a rule's).
fn binds(op: &str) -> u8 {
    match op {
        "??" => 1,
        "||" => 2,
        "&&" => 3,
        "==" | "!=" | "in" => 4,
        "<" | "<=" | ">" | ">=" => 5,
        "|" => 6,
        "^" => 7,
        "&" => 8,
        "<<" | ">>" | ">>>" => 9,
        "+" | "-" => 10,
        _ => 11,
    }
}

/// An expression as it was written, near enough, for messages and the build's table of rules.
/// The tree keeps no parentheses, so they are written back wherever reading the text again
/// would otherwise give another tree: `!(who == me)`, `(a || b) && c`, `a - (b - c)`.
/// A type as it is written.
pub fn ty_text(t: &Ty) -> String {
    match t {
        Ty::Name(n, _) => n.clone(),
        Ty::Array(t) => format!("{}[]", ty_text(t)),
        Ty::Opt(t) => format!("{}?", ty_text(t)),
        Ty::Record(fs) => {
            format!("{{{}}}", fs.iter().map(|(k, t)| format!("{k}: {}", ty_text(t))).collect::<Vec<_>>().join(", "))
        }
        Ty::Unknown => "…".into(),
    }
}

pub fn show(e: &Expr) -> String {
    // What stands before a `.`, a `[` or a `(`, and after a `!` or a `-`: anything looser is put in parentheses.
    let tight = |x: &Expr| match x {
        Expr::Bin(..) | Expr::Cond(..) | Expr::Lambda(..) | Expr::Else(..) => format!("({})", show(x)),
        _ => show(x),
    };
    let before = |x: &Expr| match x {
        Expr::Unary(..) => format!("({})", show(x)),
        _ => tight(x),
    };
    match e {
        Expr::Num(n) => n.clone(),
        Expr::Str(s) => json_str(s),
        Expr::Bool(b) => b.to_string(),
        Expr::None => "none".into(),
        Expr::Id(n, _) => n.clone(),
        Expr::Member(o, f, opt) => format!("{}{}{f}", before(o), if *opt { "?." } else { "." }),
        Expr::Index(o, i) => format!("{}[{}]", before(o), show(i)),
        Expr::Call(c, args) => format!("{}({})", before(c), args.iter().map(show).collect::<Vec<_>>().join(", ")),
        Expr::Unary(op, a) => format!("{op}{}", tight(a)),
        Expr::Bin(op, a, b) => {
            // (The parser takes operators of one strength from the left: `a - b - c` is `(a - b) - c`.
            // `&&` beside `||` is written with parentheses either way, for whoever reads it.)
            let side = |x: &Expr, right: bool| match x {
                Expr::Bin(o, ..) if matches!(*o, "&&" | "||") && o != op => format!("({})", show(x)),
                Expr::Bin(o, ..) if binds(o) < binds(op) || (right && binds(o) == binds(op)) => {
                    format!("({})", show(x))
                }
                Expr::Cond(..) | Expr::Lambda(..) | Expr::Else(..) => format!("({})", show(x)),
                _ => show(x),
            };
            format!("{} {op} {}", side(a, false), side(b, true))
        }
        Expr::Cond(c, a, b) => {
            let c = match &**c {
                Expr::Cond(..) | Expr::Lambda(..) | Expr::Else(..) => format!("({})", show(c)),
                c => show(c),
            };
            format!("{c} ? {} : {}", show(a), show(b))
        }
        Expr::Array(xs) => format!("[{}]", xs.iter().map(show).collect::<Vec<_>>().join(", ")),
        Expr::Object(fs) => {
            format!("{{{}}}", fs.iter().map(|(k, v)| format!("{k}: {}", show(v))).collect::<Vec<_>>().join(", "))
        }
        Expr::Lambda(ps, _, _, b) => format!("{} => {}", ps.join(", "), show(b)),
        Expr::Tpl(_) => "`…`".into(),
        _ => "…".into(),
    }
}

/// A literal as JSON, if it is one: numbers, strings, bools, none, and lists and records of those.
pub fn literal(e: &Expr) -> Option<String> {
    Some(match e {
        Expr::Num(n) => n.clone(),
        Expr::Str(s) => json_str(s),
        Expr::Bool(b) => b.to_string(),
        Expr::None => "null".into(),
        Expr::Unary("-", a) => match &**a {
            Expr::Num(n) => format!("-{n}"),
            _ => return None,
        },
        Expr::Array(xs) => format!("[{}]", xs.iter().map(literal).collect::<Option<Vec<_>>>()?.join(",")),
        Expr::Object(fs) => {
            let all: Option<Vec<String>> = fs
                .iter()
                .map(|(k, v)| if k.is_empty() { None } else { literal(v).map(|v| format!("{}:{v}", json_str(k))) })
                .collect();
            format!("{{{}}}", all?.join(","))
        }
        _ => return None,
    })
}

/// `e` with each name `f` gives something for put in its place (a name a `=>` takes is left alone).
pub fn rename(e: &Expr, f: &dyn Fn(&str) -> Option<Expr>) -> Expr {
    let r = |x: &Expr| Box::new(rename(x, f));
    match e {
        Expr::Id(n, _) => f(n).unwrap_or_else(|| e.clone()),
        Expr::Tpl(ps) => Expr::Tpl(
            ps.iter()
                .map(|p| match p {
                    TplE::Code(c) => TplE::Code(rename(c, f)),
                    t => t.clone(),
                })
                .collect(),
        ),
        Expr::Member(o, n, opt) => Expr::Member(r(o), n.clone(), *opt),
        Expr::Index(a, b) => Expr::Index(r(a), r(b)),
        Expr::Call(c, args) => Expr::Call(r(c), args.iter().map(|a| rename(a, f)).collect()),
        Expr::Lambda(ps, pts, ret, b) => {
            let inner = |n: &str| if ps.iter().any(|p| p == n) { None } else { f(n) };
            Expr::Lambda(ps.clone(), pts.clone(), ret.clone(), Box::new(rename(b, &inner)))
        }
        Expr::Unary(op, a) => Expr::Unary(op, r(a)),
        Expr::Bin(op, a, b) => Expr::Bin(op, r(a), r(b)),
        Expr::Cond(c, a, b) => Expr::Cond(r(c), r(a), r(b)),
        Expr::Array(xs) => Expr::Array(xs.iter().map(|x| rename(x, f)).collect()),
        Expr::Object(fs) => Expr::Object(fs.iter().map(|(k, v)| (k.clone(), rename(v, f))).collect()),
        Expr::Spread(a) => Expr::Spread(r(a)),
        e => e.clone(),
    }
}

fn bad(errs: &mut Vec<Diag>, pos: Pos, id: &'static str, msg: &str, fix: &str) {
    errs.push(Diag::new(pos, id, msg).fix(fix));
}

const RULE_FIX: &str = "a rule may use the row's fields, a field of the row a reference points at (`channel.workspace`), `me`, `me.email`, `setting(\"KEY\")`, values written out, == != && || !, `in [list]` and `exists(Other, {field: value})`; anything richer is a `server fn`";

/// What one side of a comparison in a rule is, as the engine reads it, and its kind (`?`: any).
fn operand(
    e: &Expr,
    m: &Info,
    all: &[Info],
    near: &mut Vec<(String, Option<String>)>,
    errs: &mut Vec<Diag>,
    pos: Pos,
    lower: bool,
) -> (String, char) {
    if let Some(w) = crate::guard::word(e, lower) {
        return match w {
            Ok(t) => (t, 's'),
            Err((msg, fix)) => {
                bad(errs, pos, "H163", &msg, &fix);
                ("[\"v\",null]".into(), '?')
            }
        };
    }
    match e {
        Expr::Id(n, _) if n == "me" => ("[\"me\"]".into(), 's'),
        // `channel.workspace`: a field of the row a reference of this row points at. One step.
        Expr::Member(o, field, false) if matches!(&**o, Expr::Id(r, _) if m.field(r).is_some_and(|f| f.refm.is_some())) =>
        {
            let Expr::Id(r, _) = &**o else { unreachable!() };
            let other = m.field(r).and_then(|f| f.refm.as_ref()).and_then(|n| all.iter().find(|o| &o.name == n));
            match other.and_then(|o| o.field(field).filter(|f| f.plain()).map(|f| (o, f))) {
                Some((o, f)) => {
                    // (What the rule says of this row now depends on that model's rows too.)
                    match near.iter_mut().find(|n| n.0 == o.name) {
                        Some(n) => n.1 = None,
                        None => near.push((o.name.clone(), None)),
                    }
                    (format!("[\"r\",{},{}]", json_str(r), json_str(field)), f.kind)
                }
                None => {
                    let have: Vec<&str> = other
                        .map(|o| o.fields.iter().filter(|f| f.plain()).map(|f| f.name.as_str()).collect())
                        .unwrap_or_default();
                    let msg = format!(
                        "a rule of `{}` reads `{r}.{field}`, and the row `{r}` points at has no such field",
                        m.name
                    );
                    bad(errs, pos, "H111", &msg, &format!("it has: {}", have.join(", ")));
                    ("[\"v\",null]".into(), '?')
                }
            }
        }
        Expr::Id(n, _) => match m.field(n) {
            Some(f) => (format!("[\"f\",{}]", json_str(n)), f.kind),
            None => {
                let have: Vec<&str> = m.fields.iter().map(|f| f.name.as_str()).collect();
                bad(
                    errs,
                    pos,
                    "H111",
                    &format!("a rule of `{}` reads `{n}`, which is not one of its fields", m.name),
                    &format!("it has: {}, and `me`", have.join(", ")),
                );
                ("[\"v\",null]".into(), '?')
            }
        },
        Expr::Num(_) | Expr::Unary("-", _) | Expr::Str(_) | Expr::Bool(_) | Expr::None => match literal(e) {
            Some(j) => {
                let kind = match e {
                    Expr::Str(_) => 's',
                    Expr::Bool(_) => 'b',
                    Expr::None => '?',
                    _ => 'n',
                };
                (format!("[\"v\",{j}]"), kind)
            }
            None => {
                bad(errs, pos, "H111", &format!("a rule cannot say `{}`", show(e)), RULE_FIX);
                ("[\"v\",null]".into(), '?')
            }
        },
        _ => {
            bad(errs, pos, "H111", &format!("a rule cannot say `{}`", show(e)), RULE_FIX);
            ("[\"v\",null]".into(), '?')
        }
    }
}

fn same_kind(a: char, b: char) -> bool {
    let class = |k: char| if k == 'i' { 'n' } else { k };
    a == '?' || b == '?' || class(a) == class(b)
}

/// A rule's test as the engine reads it (it becomes SQL there). `near` gathers the models it looks into.
fn rule(
    e: &Expr,
    m: &Info,
    all: &[Info],
    near: &mut Vec<(String, Option<String>)>,
    errs: &mut Vec<Diag>,
    pos: Pos,
) -> String {
    match e {
        Expr::Bin(op @ ("&&" | "||"), a, b) => format!(
            "[\"{}\",{},{}]",
            if *op == "&&" { "and" } else { "or" },
            rule(a, m, all, near, errs, pos),
            rule(b, m, all, near, errs, pos)
        ),
        Expr::Unary("!", a) => format!("[\"not\",{}]", rule(a, m, all, near, errs, pos)),
        Expr::Bin(op @ ("==" | "!="), a, b) => {
            let lower = crate::guard::is_email(a) || crate::guard::is_email(b);
            if let Some((msg, fix)) = crate::guard::email_case(a, b) {
                bad(errs, pos, "H163", &msg, &fix);
            }
            let (ja, ka) = operand(a, m, all, near, errs, pos, lower);
            let (jb, kb) = operand(b, m, all, near, errs, pos, lower);
            if !same_kind(ka, kb) {
                let msg = format!("`{}` compares two different kinds of value: it is always the same answer", show(e));
                bad(errs, pos, "H111", &msg, "compare a field with a value of its own type, or with `me` (an id)");
            }
            format!("[\"{op}\",{ja},{jb}]")
        }
        Expr::Bin("in", a, b) => {
            let lower = crate::guard::is_email(a);
            if let Some((msg, fix)) = crate::guard::email_case(a, b) {
                bad(errs, pos, "H163", &msg, &fix);
            }
            let (ja, ka) = operand(a, m, all, near, errs, pos, false);
            if let Some(list) = crate::guard::word_list(b, lower) {
                return match list {
                    Ok(t) => format!("[\"in\",{ja},{t}]"),
                    Err((msg, fix)) => {
                        bad(errs, pos, "H163", &msg, &fix);
                        "[\"v\",false]".into()
                    }
                };
            }
            let items = match &**b {
                Expr::Array(xs) => xs
                    .iter()
                    .map(|x| {
                        let (j, k) = operand(x, m, all, near, errs, pos, false);
                        if !same_kind(ka, k) {
                            let msg = format!("`{}` is not the kind of value `{}` holds", show(x), show(a));
                            bad(errs, pos, "H111", &msg, "list values of the field's own type");
                        }
                        j
                    })
                    .collect::<Vec<_>>(),
                _ => {
                    bad(errs, pos, "H111", "`in` takes a list written out", "`state in [\"open\", \"held\"]`");
                    Vec::new()
                }
            };
            format!("[\"in\",{ja},[{}]]", items.join(","))
        }
        Expr::Call(c, args) if matches!(&**c, Expr::Id(n, _) if n == "exists") => {
            let other = match args.first() {
                Some(Expr::Id(n, _)) => all.iter().find(|o| &o.name == n && !o.local),
                _ => None,
            };
            let (Some(other), Some(Expr::Object(fs))) = (other, args.get(1)) else {
                let fix = "`exists(Member, {room: room, user: me})`: a model kept on the back end, and its fields against this row's";
                bad(errs, pos, "H111", "`exists` takes a model and a record of its fields", fix);
                return "[\"v\",false]".into();
            };
            // (Whose row it asks for, when it asks for the caller's own: `exists(Seat, {…, who: me})`.)
            let pin = fs.iter().find(|(_, v)| matches!(v, Expr::Id(n, _) if n == "me")).map(|(k, _)| k.clone());
            match near.iter_mut().find(|n| n.0 == other.name) {
                Some(n) if n.1 != pin => n.1 = None,
                Some(_) => {}
                None => near.push((other.name.clone(), pin)),
            }
            let mut pairs = Vec::new();
            for (k, v) in fs {
                let (j, kind) = operand(v, m, all, near, errs, pos, false);
                match other.field(k) {
                    Some(f) if f.plain() => {
                        if !same_kind(f.kind, kind) {
                            let msg = format!("`{}.{k}` and `{}` are different kinds of value", other.name, show(v));
                            bad(errs, pos, "H111", &msg, "match a field with a value of its own type");
                        }
                    }
                    _ => {
                        let have: Vec<&str> =
                            other.fields.iter().filter(|f| f.plain()).map(|f| f.name.as_str()).collect();
                        let msg = format!("`{}` has no field `{k}` to match on", other.name);
                        bad(errs, pos, "H111", &msg, &format!("it has: {}", have.join(", ")));
                    }
                }
                pairs.push(format!("[{},{j}]", json_str(k)));
            }
            format!("[\"exists\",{},[{}]]", json_str(&other.name), pairs.join(","))
        }
        // A bool field on its own, or `true`.
        Expr::Id(n, _) if m.field(n).is_some_and(|f| f.kind == 'b') => format!("[\"f\",{}]", json_str(n)),
        Expr::Bool(b) => format!("[\"v\",{b}]"),
        _ => {
            bad(errs, pos, "H111", &format!("a rule cannot say `{}`", show(e)), RULE_FIX);
            "[\"v\",false]".into()
        }
    }
}

/// The kind a written type is kept as, whether it may be none, and the model it points at.
fn kind_of(t: &Ty, models: &[String]) -> (char, bool, Option<String>) {
    match t {
        Ty::Opt(t) => {
            let (k, _, r) = kind_of(t, models);
            (k, true, r)
        }
        Ty::Name(n, _) => match n.as_str() {
            "string" | "id" => ('s', false, None),
            "number" => ('n', false, None),
            "int" | "time" => ('i', false, None),
            "bool" => ('b', false, None),
            "bytes" => ('y', false, None),
            n if models.iter().any(|m| m == n) => ('s', false, Some(n.to_string())),
            _ => ('j', false, None),
        },
        _ => ('j', false, None),
    }
}

/// Every `model` of the program, checked.
pub fn read(body: &Body, errs: &mut Vec<Diag>) -> Schema {
    let decls: Vec<&Model> =
        body.items.iter().filter_map(|it| if let Item::Model(m) = it { Some(m) } else { None }).collect();
    let dropped = body.items.iter().filter_map(|it| if let Item::Dropped(n, _) = it { Some(n.clone()) } else { None });
    let mut schema = Schema { models: Vec::new(), dropped: dropped.collect(), streams: Vec::new() };
    // The program's `rule`s: a model's line may name one (`guard.rs`).
    let named = crate::guard::Rules::of(body);
    let names: Vec<String> = decls.iter().map(|m| m.name.clone()).collect();
    let shapes: Vec<&str> = body
        .items
        .iter()
        .filter_map(|it| if let Item::Shape { name, .. } = it { Some(name.as_str()) } else { None })
        .collect();
    // (Whether a type holds a `file` somewhere inside it.)
    fn inside(t: &Ty) -> bool {
        match t {
            Ty::Name(n, _) => n == "file",
            Ty::Array(t) | Ty::Opt(t) => inside(t),
            Ty::Record(fs) => fs.iter().any(|(_, t)| inside(t)),
            Ty::Unknown => false,
        }
    }
    // (A `dropped` line is the word for something that is gone: not for what is still declared.)
    for it in &body.items {
        if let Item::Dropped(n, pos) = it {
            if names.contains(n) {
                let msg = format!("`dropped {n}` lets a removed model's rows go, and `{n}` is still declared");
                bad(errs, *pos, "H110", &msg, "take one of the two away");
            }
        }
    }
    // `readonly Name`: a model of the back end that this program declares.
    let mut readonly: Vec<&String> = Vec::new();
    for it in &body.items {
        if let Item::Readonly(list, pos) = it {
            for n in list {
                match decls.iter().find(|d| &d.name == n) {
                    None => {
                        let msg = format!("`readonly {n}`: there is no model `{n}` in this program");
                        let fix = crate::types::near(n, names.iter().map(|s| s.as_str())).unwrap_or_else(|| {
                            "name a `model` this program declares or takes from a package with `use`".into()
                        });
                        bad(errs, *pos, "H118", &msg, &fix);
                    }
                    Some(d) if d.local => {
                        let msg = format!("`readonly {n}`: `{n}` is a `local model`, kept in this browser, which no other app reaches");
                        bad(errs, *pos, "H118", &msg, "`readonly` is for a `model` several apps keep in one database");
                    }
                    Some(_) if readonly.contains(&n) => {
                        bad(errs, *pos, "H118", &format!("`readonly {n}` is said twice"), "take one of the two away");
                    }
                    Some(_) => readonly.push(n),
                }
            }
        }
    }
    for d in &decls {
        if let Some(n) = d.dropped.iter().find(|n| d.fields.iter().any(|f| &f.name == *n)) {
            let msg = format!("`dropped {n}` lets a removed field's data go, and `{}.{n}` is still declared", d.name);
            bad(errs, d.pos, "H110", &msg, "take one of the two away");
        }
    }
    for d in &decls {
        // (A model's name met twice, or a shape's: `build.rs` `twice` says so, with both places.)
        if !d.name.starts_with(char::is_uppercase) || !d.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            let msg = format!("a model's name is a word that starts with a capital, and `{}` is not", d.name);
            bad(errs, d.pos, "H110", &msg, "`model Message`");
        }
        // (`Date.now()` must stay the language's own.)
        if crate::tables::GLOBALS.contains(&d.name.as_str()) {
            let msg = format!("`{}` is a name the language already has: a model cannot take it", d.name);
            bad(errs, d.pos, "H110", &msg, "give the model a name of its own");
        }
        let mut m = Info {
            name: d.name.clone(),
            local: d.local,
            key: String::new(),
            fields: Vec::new(),
            uniques: Vec::new(),
            indexes: Vec::new(),
            fulltext: Vec::new(),
            rules: BTreeMap::new(),
            changes: None,
            near: Vec::new(),
            checks: Vec::new(),
            was: d.was.clone(),
            dropped: d.dropped.clone(),
            readonly: readonly.iter().any(|n| *n == &d.name),
            confirmed: !d.confirmed.is_empty(),
            pos: d.pos,
        };
        // `confirmed` is about the page's writes to a model the back end keeps.
        if let Some(p) = d.confirmed.first().filter(|_| d.local) {
            let msg = format!("`confirmed` in `local model {}`: a local model is kept in this browser, and its writes are not sent anywhere to be confirmed", d.name);
            bad(errs, *p, "H126", &msg, "take the line away; `confirmed` is for a `model` the back end keeps");
        }
        if let Some(p) = d.confirmed.get(1) {
            bad(errs, *p, "H126", &format!("`confirmed` is said twice in `{}`", d.name), "take one of the two away");
        }
        for f in &d.fields {
            if m.fields.iter().any(|o| o.name == f.name) {
                bad(
                    errs,
                    f.pos,
                    "H110",
                    &format!("`{}` has two fields called `{}`", d.name, f.name),
                    "give one another name",
                );
                continue;
            }
            if f.name == "me"
                || f.name == "rowid"
                || f.name.starts_with("__")
                || f.name.starts_with("mote_")
                || !f.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                let msg = format!("`{}` cannot be a field's name", f.name);
                bad(
                    errs,
                    f.pos,
                    "H110",
                    &msg,
                    "letters, digits and `_`, not starting with `__` or `mote_`; `me` is who is signed in",
                );
                continue;
            }
            let (kind, opt, refm) = kind_of(&f.ty, &names);
            let inner = match &f.ty {
                Ty::Opt(t) => (**t).clone(),
                t => t.clone(),
            };
            let is_file = !shapes.contains(&"file") && matches!(&inner, Ty::Name(n, _) if n == "file");
            let mut out = Field {
                name: f.name.clone(),
                kind,
                opt,
                ty: inner,
                lit: None,
                fill: None,
                always: f.always,
                unique: f.unique,
                hidden: f.hidden,
                private: f.private,
                file: is_file,
                refm,
                gone: match f.gone {
                    2 => "cascade",
                    3 => "clear",
                    _ => "restrict",
                },
                was: f.was.clone(),
                pos: f.pos,
            };
            match &f.default {
                None => {}
                Some(Expr::Id(n, _)) if n == "now" => {
                    if matches!(kind, 'i' | 'n') && out.refm.is_none() {
                        out.fill = Some("now");
                    } else {
                        let msg = format!("`= now` is a moment, and `{}` is not a `time`", f.name);
                        bad(errs, f.pos, "H110", &msg, &format!("`{}: time = now`", f.name));
                    }
                }
                Some(Expr::Id(n, _)) if n == "me" => {
                    if d.local {
                        let msg = "a `local model` belongs to the browser, whoever is signed in: it has no `me`";
                        bad(errs, f.pos, "H110", msg, "keep who it is in a `model` on the back end");
                    } else if kind != 's' {
                        let msg = format!("`= me` is the id of who is signed in, and `{}` is not text", f.name);
                        bad(
                            errs,
                            f.pos,
                            "H110",
                            &msg,
                            &format!("`{}: id = me`, or a reference: `{0}: User = me`", f.name),
                        );
                    } else {
                        out.fill = Some("me");
                    }
                }
                Some(Expr::None) => out.opt = true,
                Some(e) => match literal(e) {
                    Some(j) => {
                        let fits = match e {
                            Expr::Str(_) => kind == 's',
                            Expr::Bool(_) => kind == 'b',
                            Expr::Num(_) | Expr::Unary(..) => matches!(kind, 'n' | 'i'),
                            _ => kind == 'j',
                        } && out.refm.is_none();
                        if fits {
                            out.lit = Some(j);
                        } else {
                            let msg = format!("the default `{}` is not what `{}` holds", show(e), f.name);
                            bad(errs, f.pos, "H110", &msg, "a default is a value of the field's own type");
                        }
                    }
                    None => {
                        let msg = format!(
                            "a default is a value written out, `now` or `me`, and `{}` is none of them",
                            show(e)
                        );
                        bad(errs, f.pos, "H110", &msg, "`= \"\"`, `= 0`, `= false`, `= []`, `= now`, `= me`; anything worked out is a hook: `server before T.add(m)`");
                    }
                },
            }
            if f.always && out.fill != Some("now") {
                bad(
                    errs,
                    f.pos,
                    "H110",
                    "`always` goes with `= now`: the moment of every change",
                    &format!("`{}: time = now always`", f.name),
                );
            }
            if f.gone != 0 && out.refm.is_none() {
                let msg =
                    format!("`{}` is for a reference to another model's row, and `{}` is not one", out.gone, f.name);
                bad(errs, f.pos, "H110", &msg, &format!("`{}: Room cascade`", f.name));
            }
            if f.gone == 3 && !out.opt {
                let msg = format!("`clear` sets `{}` to none when its row goes, so it must be able to be none", f.name);
                bad(errs, f.pos, "H110", &msg, "write the type with `?`");
            }
            if out.file && d.local {
                let msg = format!("a `file` is kept by the back end (`{}`): a `local model` has none", f.name);
                bad(errs, f.pos, "H110", &msg, "keep `bytes` here, or make it a `model`");
            } else if out.file && f.default.is_some() {
                let msg = format!("a `file` has no default (`{}`)", f.name);
                bad(errs, f.pos, "H110", &msg, &format!("`{}: file?` for a row that may have none", f.name));
            } else if !out.file && !shapes.contains(&"file") && inside(&out.ty) {
                let msg =
                    format!("a `file` is a field of its own, and `{}` holds one inside a list or a record", f.name);
                let fix = "for several files a row, a model of their own that points at it: `model Attachment` with `message: Message cascade` and `file: file`";
                bad(errs, f.pos, "H110", &msg, fix);
            }
            if f.private {
                let fix = format!("`{}: Member = me private`: who it is, kept from everyone else", f.name);
                if out.fill != Some("me") {
                    let msg =
                        format!("`private` is for a field that says whose the row is, and `{}` is not `= me`", f.name);
                    bad(errs, f.pos, "H110", &msg, &fix);
                } else if f.hidden || f.key {
                    let msg = format!(
                        "`{}` is `private` and also {}: one of the two",
                        f.name,
                        if f.key { "the key" } else { "`hidden`" }
                    );
                    bad(errs, f.pos, "H110", &msg, "hidden: no page ever has it; private: the page of the person it names has it; the key is every reader's");
                }
            }
            if f.hidden && d.local {
                let msg = "a `local model` is the page's own: nothing in it is hidden from the page";
                bad(errs, f.pos, "H110", msg, "take `hidden` away, or keep the field in a `model` on the back end");
            }
            if (f.unique || f.key) && !out.plain() {
                let msg = format!("`{}` is kept as JSON or bytes, and cannot be a key or unique", f.name);
                bad(
                    errs,
                    f.pos,
                    "H110",
                    &msg,
                    "a key or a unique field is text, a number, a bool, a time or a reference",
                );
            }
            m.fields.push(out);
        }
        // The key: the field that says so, else `id`, else an `id: id` of its own.
        let keys: Vec<&ModelField> = d.fields.iter().filter(|f| f.key).collect();
        if keys.len() > 1 {
            bad(
                errs,
                keys[1].pos,
                "H110",
                &format!("`{}` has two keys", d.name),
                "one field is the key; for a pair that must not repeat, write `unique a, b`",
            );
        }
        m.key = match keys.first() {
            Some(k) => k.name.clone(),
            None => {
                if m.field("id").is_none() {
                    let ty = Ty::Name("id".into(), d.pos);
                    let id = Field {
                        name: "id".into(),
                        kind: 's',
                        opt: false,
                        ty,
                        lit: None,
                        fill: None,
                        always: false,
                        unique: false,
                        hidden: false,
                        private: false,
                        file: false,
                        refm: None,
                        gone: "restrict",
                        was: None,
                        pos: d.pos,
                    };
                    m.fields.insert(0, id);
                }
                "id".into()
            }
        };
        let key = m.fields.iter_mut().find(|f| f.name == m.key).expect("the key was just put there");
        let key_pos = key.pos;
        if key.opt
            || key.hidden
            || key.refm.is_some()
            || !matches!(key.kind, 's' | 'n' | 'i')
            || key.fill == Some("now")
        {
            let msg =
                format!("`{}`, the key of `{}`, is to be text or a number that is always there", key.name, d.name);
            bad(
                errs,
                key_pos,
                "H110",
                &msg,
                "`id: id` (made for you), `slug: string key`, or `id: id = me` for one row a person",
            );
        }
        // An `id` that is the key is made when a row is added without one.
        if matches!(&key.ty, Ty::Name(n, _) if n == "id") && key.fill.is_none() && key.lit.is_none() {
            key.fill = Some("uid");
        }
        key.unique = false;
        for (list, unique) in d.uniques.iter().map(|u| (u, true)).chain(d.indexes.iter().map(|x| (x, false))) {
            let mut ok = true;
            for n in &list.0 {
                if !m.field(n).is_some_and(|f| f.plain()) {
                    let have: Vec<&str> = m.fields.iter().filter(|f| f.plain()).map(|f| f.name.as_str()).collect();
                    let msg =
                        format!("`{}` has no field `{n}` to {}", d.name, if unique { "keep unique" } else { "index" });
                    bad(errs, list.1, "H110", &msg, &format!("it has: {}", have.join(", ")));
                    ok = false;
                }
            }
            if ok && unique {
                m.uniques.push(list.0.clone());
            } else if ok {
                m.indexes.push(list.0.clone());
            }
        }
        // `index text, title fulltext`: one a model, over text every reader of the row may read.
        for (i, (list, pos)) in d.fulltext.iter().enumerate() {
            if i > 0 {
                let msg = format!("`{}` has two full-text indexes", d.name);
                bad(errs, *pos, "H110", &msg, "one a model, over every field to search: `index text, title fulltext`");
                continue;
            }
            let mut ok = true;
            for (at, n) in list.iter().enumerate() {
                let fix = "index `string` fields that every reader of the row may read; what is hidden is searched in a `server fn`, with `sql.run`";
                let why = match m.field(n) {
                    None => {
                        let have: Vec<&str> = m.fields.iter().filter(|f| f.plain()).map(|f| f.name.as_str()).collect();
                        let msg = format!("`{}` has no field `{n}` to index", d.name);
                        bad(errs, *pos, "H110", &msg, &format!("it has: {}", have.join(", ")));
                        ok = false;
                        continue;
                    }
                    Some(_) if list[..at].contains(n) => {
                        Some(format!("the full-text index of `{}` names `{n}` twice", d.name))
                    }
                    Some(f) if f.hidden || f.private => Some(format!(
                        "`{}.{n}` is {}, and what a search finds and quotes is read by the page: it cannot be in the full-text index",
                        d.name,
                        if f.hidden { "`hidden`" } else { "`private`" }
                    )),
                    Some(f) if f.name == m.key => Some(format!(
                        "`{}.{n}` is the key: a full-text index is of the words in a row, not of its name",
                        d.name
                    )),
                    Some(f) if !matches!(&f.ty, Ty::Name(t, _) if t == "string") || f.refm.is_some() => {
                        Some(format!("a full-text index is of text, and `{}.{n}` is not a `string`", d.name))
                    }
                    Some(_) => None,
                };
                if let Some(msg) = why {
                    bad(errs, *pos, "H110", &msg, fix);
                    ok = false;
                }
            }
            if let Some(f) = m.fields.iter().find(|f| f.name == "rank" || f.name == "snippet") {
                let msg = format!(
                    "`{}.search` gives each row a `rank` and a `snippet`, and `{0}` has a field called `{}`",
                    d.name, f.name
                );
                bad(errs, f.pos, "H110", &msg, "give the field another name");
                ok = false;
            }
            if names.iter().any(|o| *o == format!("{}_fts", d.name)) {
                let msg = format!(
                    "the full-text index of `{}` is kept in a table called `{0}_fts`, and a model has that name",
                    d.name
                );
                bad(errs, *pos, "H110", &msg, "give that model another name");
                ok = false;
            }
            if ok && !list.is_empty() {
                m.fulltext = list.clone();
            }
        }
        schema.models.push(m);
    }
    // References, rules and checks, now that every model is known.
    let all = schema.models.clone();
    for (m, d) in schema.models.iter_mut().zip(&decls) {
        for f in m.fields.iter_mut() {
            let Some(target) = f.refm.as_ref().and_then(|r| all.iter().find(|o| &o.name == r)) else { continue };
            if target.local != d.local {
                let (a, b) = if d.local {
                    ("in this browser", "on the back end")
                } else {
                    ("on the back end", "in this browser")
                };
                let msg = format!(
                    "`{}.{}` points at `{}`, but one is kept {a} and the other {b}",
                    d.name, f.name, target.name
                );
                bad(errs, f.pos, "H110", &msg, "keep the other's key as a `string`: the two never meet in one query");
            }
            f.kind = target.key_field().kind;
        }
        let this = m.clone();
        if d.local && !d.rules.is_empty() {
            let msg =
                "a `local model` has no rules: its data is the browser's own, and the page is already the program";
            bad(errs, d.rules[0].pos, "H110", msg, "take the rule away, or keep it on the back end: `model`");
        }
        // Each `change` rule: the fields it names (none: any), its test, its `then`, as data and as written.
        let mut changes: Vec<(Vec<String>, String, Option<String>, String)> = Vec::new();
        for r in d.rules.iter().filter(|_| !d.local) {
            let mut ops: Vec<&str> = Vec::new();
            for op in &r.ops {
                match op.as_str() {
                    "write" => ops.extend(["add", "change", "remove"]),
                    "read" | "add" | "change" | "remove" => ops.push(op),
                    _ => {
                        let msg = format!("`{op}` is not something a rule is for");
                        bad(errs, r.pos, "H110", &msg, "read, add, change, remove, or write (the last three)");
                    }
                }
            }
            let mut near = Vec::new();
            // (A rule the line names, `read if member(channel)`, is written out in its place first.)
            let own: Vec<&str> = this.fields.iter().map(|f| f.name.as_str()).collect();
            let (json, text) = match &r.cond {
                Some(c) => (
                    rule(&named.expand(c, &own, errs, r.pos), &this, &all, &mut near, errs, r.pos),
                    format!("if {}", show(c)),
                ),
                None => ("[\"v\",true]".into(), "anyone".into()),
            };
            for name in &r.fields {
                let fix = match this.field(name) {
                    None => {
                        let have: Vec<&str> = this.fields.iter().map(|f| f.name.as_str()).collect();
                        Some((format!("`{}` has no field `{name}` for a rule to name", d.name), format!("it has: {}", have.join(", "))))
                    }
                    Some(f) if f.name == this.key || f.hidden || f.fill == Some("me") || f.always => Some((
                        format!("`{}.{name}` is never the page's to change: a `change` rule cannot name it", d.name),
                        "a rule names fields a page gives: not the key, a hidden field, one `= me`, or one `= now always`".to_string(),
                    )),
                    Some(_) => None,
                };
                if let Some((msg, fix)) = fix {
                    bad(errs, r.pos, "H110", &msg, &fix);
                }
            }
            for op in ops {
                if op == "change" {
                    if r.fields.is_empty() && changes.iter().any(|c| c.0.is_empty()) {
                        let msg = format!("`{}` has two rules for `change` that name no fields", d.name);
                        let fix = "join the tests with `&&` or `||`, or say which fields each is for: `change text if from == me`";
                        bad(errs, r.pos, "H110", &msg, fix);
                        continue;
                    }
                    let then = r
                        .then
                        .as_ref()
                        .map(|t| rule(&named.expand(t, &own, errs, r.pos), &this, &all, &mut Vec::new(), errs, r.pos));
                    let mut said = text.clone();
                    if let Some(t) = &r.then {
                        said = format!("{said} then {}", show(t));
                    }
                    if !r.fields.is_empty() {
                        said = format!("{} {said}", r.fields.join(", "));
                    }
                    changes.push((r.fields.clone(), json.clone(), then, said));
                    continue;
                }
                if m.rules.contains_key(op) {
                    let msg = format!("`{}` has two rules for `{op}`", d.name);
                    bad(errs, r.pos, "H110", &msg, "one rule an operation: join the tests with `&&` or `||`");
                    continue;
                }
                if op == "read" {
                    m.near = near.clone();
                }
                m.rules.insert(op.to_string(), (json.clone(), text.clone()));
            }
            if r.then.is_some() && !r.ops.iter().any(|o| o == "change" || o == "write") {
                bad(
                    errs,
                    r.pos,
                    "H110",
                    "`then` is the second test of a `change` rule: what the row may become",
                    "`change if owner == me then owner == me`",
                );
            }
        }
        if !changes.is_empty() {
            let json: Vec<String> = changes
                .iter()
                .map(|(fields, test, then, _)| {
                    let names: Vec<String> = fields.iter().map(|n| json_str(n)).collect();
                    let fields = if names.is_empty() { "0".to_string() } else { format!("[{}]", names.join(",")) };
                    format!("[{fields},{test},{}]", then.as_deref().unwrap_or("0"))
                })
                .collect();
            let said: Vec<&str> = changes.iter().map(|c| c.3.as_str()).collect();
            m.rules.insert("change".into(), (format!("[{}]", json.join(",")), said.join(" · change ")));
            if changes.iter().all(|c| !c.0.is_empty()) {
                let mut named: Vec<String> = Vec::new();
                for n in changes.iter().flat_map(|c| &c.0) {
                    if !named.contains(n) {
                        named.push(n.clone());
                    }
                }
                m.changes = Some(named);
            }
        }
        if m.rules.contains_key("add") {
            for f in m.fields.iter().filter(|f| f.hidden && !f.optional()) {
                let msg = format!(
                    "the page may add a `{}`, but can never give the hidden `{}`, which has no default",
                    d.name, f.name
                );
                bad(
                    errs,
                    f.pos,
                    "H110",
                    &msg,
                    "give it a default, make it `?`, or fill it in a hook: `server before T.add(m)`",
                );
            }
        }
        for (e, why, _) in &d.checks {
            let mut reads = Vec::new();
            walk(e, &mut |x| {
                if let Expr::Id(n, _) = x {
                    if this.field(n).is_some() && !reads.contains(n) {
                        reads.push(n.clone());
                    }
                }
            });
            let why = why.clone().unwrap_or_else(|| format!("{}: this must hold: {}", d.name, show(e)));
            m.checks.push((e.clone(), why, reads));
        }
    }
    // Logs and facts: their fields read as a model's are, and kept apart from the models.
    schema.streams = crate::stream::read(body, errs);
    schema
}

// ---- The schema as the runtime reads it.

/// One model for `MDS`, without its checks (which are code: the emitter adds them).
pub fn data(m: &Info, checks: &str) -> String {
    let mut fields = Vec::new();
    for f in &m.fields {
        let mut one = vec![format!("kind:\"{}\"", f.kind)];
        if f.opt {
            one.push("opt:1".into());
        }
        if let Some(l) = &f.lit {
            one.push(format!("def:{l}"));
        }
        if let Some(fill) = f.fill {
            one.push(format!("fill:\"{fill}\""));
        }
        if f.always {
            one.push("always:1".into());
        }
        if f.hidden {
            one.push("hide:1".into());
        }
        if f.private {
            one.push("priv:1".into());
        }
        if f.file {
            one.push("file:1".into());
        }
        if let Some(r) = &f.refm {
            one.push(format!("ref:{},gone:\"{}\"", json_str(r), f.gone));
        }
        fields.push(format!("{}:{{{}}}", f.name, one.join(",")));
    }
    let lists = |ls: &[Vec<String>]| {
        ls.iter()
            .map(|l| format!("[{}]", l.iter().map(|n| json_str(n)).collect::<Vec<_>>().join(",")))
            .collect::<Vec<_>>()
            .join(",")
    };
    // What may not repeat: each unique field alone, and each `unique a, b`.
    let mut unique: Vec<Vec<String>> = m.fields.iter().filter(|f| f.unique).map(|f| vec![f.name.clone()]).collect();
    unique.extend(m.uniques.iter().cloned());
    let rules: Vec<String> = m.rules.iter().map(|(op, r)| format!("{op}:{}", r.0)).collect();
    // (`ro`: this program only reads it: the engine refuses its writes, and the door has none.)
    let ro = if m.readonly { ",ro:1" } else { "" };
    // (`fts`: the fields of its full-text index, in the order the index has them.)
    let fts = if m.fulltext.is_empty() {
        String::new()
    } else {
        format!(",fts:{}", lists(std::slice::from_ref(&m.fulltext)))
    };
    format!(
        "{}:{{local:{},key:{},fields:{{{}}},unique:[{}],checks:[{checks}],rules:{{{}}},near:[{}]{fts}{ro}}}",
        m.name,
        m.local as u8,
        json_str(&m.key),
        fields.join(","),
        lists(&unique),
        rules.join(","),
        m.near
            .iter()
            .map(|(n, pin)| format!("[{},{}]", json_str(n), pin.as_ref().map(|p| json_str(p)).unwrap_or("0".into())))
            .collect::<Vec<_>>()
            .join(",")
    )
}

/// One model as the page needs it to show a write at once (`MWS`): its key, and of each field
/// the page is given: what fills it when it is left out, whether it may be none, whether it is
/// set on every change, a file, private, and the model (and that model's key) a reference points at.
pub fn page_data(m: &Info, schema: &Schema) -> String {
    let mut fields = Vec::new();
    for f in m.fields.iter().filter(|f| !f.hidden) {
        let mut one = Vec::new();
        if f.opt {
            one.push("opt:1".to_string());
        }
        if let Some(l) = &f.lit {
            one.push(format!("def:{l}"));
        }
        if let Some(fill) = f.fill {
            one.push(format!("fill:\"{fill}\""));
        }
        if f.always {
            one.push("always:1".into());
        }
        if f.private {
            one.push("priv:1".into());
        }
        if f.file {
            one.push("file:1".into());
        }
        if let Some(other) = f.refm.as_ref().and_then(|r| schema.get(r)) {
            one.push(format!("ref:[{},{}]", json_str(&other.name), json_str(&other.key)));
        }
        fields.push(format!("{}:{{{}}}", f.name, one.join(",")));
    }
    format!("{}:{{key:{},fields:{{{}}}}}", m.name, json_str(&m.key), fields.join(","))
}

/// A model's row as a type the back end checks an argument against: a reference is its key.
pub fn row_type(m: &Info) -> Ty {
    let fields = m
        .fields
        .iter()
        .map(|f| {
            let t = match (&f.refm, &f.ty) {
                (Some(_), _) => Ty::Name(if f.kind == 's' { "string" } else { "number" }.into(), f.pos),
                (None, Ty::Name(n, p)) if n == "id" => Ty::Name("string".into(), *p),
                (None, Ty::Name(n, p)) if n == "time" || n == "int" => Ty::Name("number".into(), *p),
                (None, t) => t.clone(),
            };
            (f.name.clone(), if f.opt || f.hidden || f.private { Ty::Opt(Box::new(t)) } else { t })
        })
        .collect();
    Ty::Record(fields)
}

// ---- The tables, and what changes them.

fn column(kind: char) -> &'static str {
    match kind {
        'n' => "REAL",
        'i' | 'b' => "INTEGER",
        'y' => "BLOB",
        _ => "TEXT",
    }
}

fn q(name: &str) -> String {
    format!("\"{name}\"")
}

/// A model's indexes: (name, unique, fields). Every reference gets one, for the lookups that follow it.
fn indexes(m: &Info) -> Vec<(String, bool, Vec<String>)> {
    let mut out: Vec<(String, bool, Vec<String>)> = Vec::new();
    for f in m.fields.iter().filter(|f| f.unique) {
        out.push((format!("{}_u_{}", m.name, f.name), true, vec![f.name.clone()]));
    }
    for u in &m.uniques {
        out.push((format!("{}_u_{}", m.name, u.join("_")), true, u.clone()));
    }
    for x in &m.indexes {
        out.push((format!("{}_x_{}", m.name, x.join("_")), false, x.clone()));
    }
    for f in m.fields.iter().filter(|f| f.refm.is_some() && !f.unique) {
        out.push((format!("{}_r_{}", m.name, f.name), false, vec![f.name.clone()]));
    }
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

fn index_sql(table: &str, name: &str, unique: bool, fields: &[String]) -> String {
    format!(
        "CREATE {}INDEX IF NOT EXISTS {} ON {}({})",
        if unique { "UNIQUE " } else { "" },
        q(name),
        q(table),
        fields.iter().map(|f| q(f)).collect::<Vec<_>>().join(",")
    )
}

/// The statements that make a model's table and indexes where there are none.
pub fn create(m: &Info) -> Vec<String> {
    let cols: Vec<String> = m
        .fields
        .iter()
        .map(|f| {
            // (On the back end a default that is a value is the column's own too, as it is for a
            // column added later: where several programs keep one database, a row written by one
            // that does not declare the field gets it. The engine fills its own rows in itself.)
            let default = match sql_value(f) {
                Some(v) if f.name != m.key && !m.local => format!(" DEFAULT {v}"),
                _ => String::new(),
            };
            format!("{} {}{}{default}", q(&f.name), column(f.kind), if f.name == m.key { " PRIMARY KEY" } else { "" })
        })
        .collect();
    let mut out = vec![format!("CREATE TABLE IF NOT EXISTS {} ({})", q(&m.name), cols.join(", "))];
    out.extend(indexes(m).iter().map(|(n, u, fs)| index_sql(&m.name, n, *u, fs)));
    if !m.fulltext.is_empty() {
        out.extend(fulltext_sql(&m.name, &m.fulltext));
    }
    out
}

/// The statements that make a model's full-text index: an FTS5 table that keeps only the
/// index (the words are read from the model's own table, row by rowid), three triggers by
/// which SQLite itself keeps it current with every write to that table, whoever makes it,
/// and the index built from the rows already there.
pub fn fulltext_sql(table: &str, fields: &[String]) -> Vec<String> {
    let fts = q(&format!("{table}_fts"));
    let cols = fields.iter().map(|f| q(f)).collect::<Vec<_>>().join(", ");
    let of = |row: &str| fields.iter().map(|f| format!("{row}.{}", q(f))).collect::<Vec<_>>().join(", ");
    let put = format!("INSERT INTO {fts}(rowid, {cols}) VALUES (new.rowid, {})", of("new"));
    let take = format!("INSERT INTO {fts}({fts}, rowid, {cols}) VALUES ('delete', old.rowid, {})", of("old"));
    let trigger = |end: &str| q(&format!("{table}_fts_{end}"));
    let t = q(table);
    vec![
        format!("CREATE VIRTUAL TABLE IF NOT EXISTS {fts} USING fts5({cols}, content={t}, content_rowid=\"rowid\", tokenize=\"unicode61 remove_diacritics 2\")"),
        format!("CREATE TRIGGER IF NOT EXISTS {} AFTER INSERT ON {t} BEGIN {put}; END", trigger("ai")),
        format!("CREATE TRIGGER IF NOT EXISTS {} AFTER DELETE ON {t} BEGIN {take}; END", trigger("ad")),
        format!("CREATE TRIGGER IF NOT EXISTS {} AFTER UPDATE OF {cols} ON {t} BEGIN {take}; {put}; END", trigger("au")),
        format!("INSERT INTO {fts}({fts}) VALUES ('rebuild')"),
    ]
}

/// The statements that take a model's full-text index away (the rows stay as they are).
fn fulltext_drop(table: &str) -> Vec<String> {
    let mut out: Vec<String> = ["ai", "ad", "au"]
        .iter()
        .map(|end| format!("DROP TRIGGER IF EXISTS {}", q(&format!("{table}_fts_{end}"))))
        .collect();
    out.push(format!("DROP TABLE IF EXISTS {}", q(&format!("{table}_fts"))));
    out
}

/// A default as SQL, for the rows a new column finds already there.
fn sql_value(f: &Field) -> Option<String> {
    let l = f.lit.as_ref()?;
    Some(match f.kind {
        'b' => {
            if l == "true" {
                "1".into()
            } else {
                "0".into()
            }
        }
        'n' | 'i' => l.clone(),
        // (Text, and JSON as text: a quote is doubled.)
        's' => {
            let text = unjson(l);
            format!("'{}'", text.replace('\'', "''"))
        }
        _ => format!("'{}'", l.replace('\'', "''")),
    })
}

/// The text a string literal made by `json_str` stands for.
fn unjson(l: &str) -> String {
    let mut out = String::new();
    let mut cs = l.trim_matches('"').chars();
    while let Some(c) = cs.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match cs.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(k @ ('x' | 'u')) => {
                let hex: String = cs.by_ref().take(if k == 'x' { 2 } else { 4 }).collect();
                out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

/// What `schema.lock` remembers of a model: its fields (name, kind, whether it may be none) and indexes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub name: String,
    pub local: bool,
    pub key: String,
    pub fields: Vec<(String, char, bool)>,
    pub indexes: Vec<(String, bool, Vec<String>)>,
    /// The fields of its full-text index (none: no index).
    pub fulltext: Vec<String>,
}

/// `schema.lock`: the schema the last build made, and every step that led to it.
#[derive(Clone, Debug, Default)]
pub struct Lock {
    pub version: u32,
    pub models: Vec<Kept>,
    /// (version, local, statement), in order.
    pub steps: Vec<(u32, bool, String)>,
}

fn keep(m: &Info) -> Kept {
    Kept {
        name: m.name.clone(),
        local: m.local,
        key: m.key.clone(),
        fields: m.fields.iter().map(|f| (f.name.clone(), f.kind, f.opt)).collect(),
        indexes: indexes(m),
        fulltext: m.fulltext.clone(),
    }
}

impl Lock {
    pub fn parse(text: &str) -> Lock {
        let mut lock = Lock::default();
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["mote", "schema", v, ..] => lock.version = v.parse().unwrap_or(0),
                ["model", name, "key", key] | ["local", "model", name, "key", key] => lock.models.push(Kept {
                    name: name.to_string(),
                    local: words[0] == "local",
                    key: key.to_string(),
                    ..Default::default()
                }),
                ["field", name, kind, may] if line.starts_with(' ') => {
                    if let Some(m) = lock.models.last_mut() {
                        m.fields.push((name.to_string(), kind.chars().next().unwrap_or('s'), *may == "opt"));
                    }
                }
                ["index", name, how, fields @ ..] if line.starts_with(' ') => {
                    if let Some(m) = lock.models.last_mut() {
                        m.indexes.push((
                            name.to_string(),
                            *how == "unique",
                            fields.iter().map(|f| f.to_string()).collect(),
                        ));
                    }
                }
                ["fulltext", fields @ ..] if line.starts_with(' ') => {
                    if let Some(m) = lock.models.last_mut() {
                        m.fulltext = fields.iter().map(|f| f.to_string()).collect();
                    }
                }
                ["step", v, side, ..] => {
                    let at = line.find(side).map(|i| i + side.len() + 1).unwrap_or(line.len());
                    lock.steps.push((v.parse().unwrap_or(0), *side == "local", line[at.min(line.len())..].to_string()));
                }
                _ => {}
            }
        }
        lock
    }

    pub fn text(&self) -> String {
        let mut o = format!("mote schema {}\n", self.version);
        o.push_str("# Written by mote; keep it with the source. It is what the last build made of the models,\n");
        o.push_str("# and every step a database takes to get there. Do not edit it: change the models.\n");
        for m in &self.models {
            o.push_str(&format!("{}model {} key {}\n", if m.local { "local " } else { "" }, m.name, m.key));
            for (name, kind, opt) in &m.fields {
                o.push_str(&format!("  field {name} {kind} {}\n", if *opt { "opt" } else { "must" }));
            }
            for (name, unique, fields) in &m.indexes {
                o.push_str(&format!(
                    "  index {name} {} {}\n",
                    if *unique { "unique" } else { "plain" },
                    fields.join(" ")
                ));
            }
            if !m.fulltext.is_empty() {
                o.push_str(&format!("  fulltext {}\n", m.fulltext.join(" ")));
            }
        }
        for (v, local, sql) in &self.steps {
            o.push_str(&format!("step {v} {} {sql}\n", if *local { "local" } else { "server" }));
        }
        o
    }

    /// The oldest version of the schema a build may be at and still use a database at this one:
    /// after the last step that changed or took away what was there (a rename, a drop, a field
    /// filled in, a unique index), every step only added to it (a model, a field that may be none
    /// or has a default, a plain index, a full-text index), which a build that does not know of
    /// them works beside unharmed. 1 where every step since the first only added.
    pub fn reads(&self, local: bool) -> u32 {
        self.steps.iter().filter(|s| s.1 == local && !adds_only(&s.2)).map(|s| s.0).max().unwrap_or(1).max(1)
    }

    /// What a database of one side runs: `{version, reads, create, steps}` for `MDS`.
    pub fn plan(&self, schema: &Schema, local: bool) -> String {
        let create: Vec<String> =
            schema.models.iter().filter(|m| m.local == local).flat_map(create).map(|s| json_str(&s)).collect();
        let mut steps: Vec<String> = Vec::new();
        for v in 2..=self.version {
            let sql: Vec<String> =
                self.steps.iter().filter(|s| s.0 == v && s.1 == local).map(|s| json_str(&s.2)).collect();
            if !sql.is_empty() {
                steps.push(format!("[{v},[{}]]", sql.join(",")));
            }
        }
        format!(
            "{{version:{},reads:{},create:[{}],steps:[{}]}}",
            self.version,
            self.reads(local),
            create.join(","),
            steps.join(",")
        )
    }
}

/// Whether a step's statement only adds to what is there, so that a build that knows nothing
/// of it reads and writes the rest as before: a table, a column that is none or its default
/// where that build adds a row without it, a plain index, a full-text index and its triggers
/// (which SQLite keeps current with that build's writes too). Not a rename, a drop, an
/// `UPDATE` (a field filled in: the older build would add rows without it), nor a unique index
/// (it would refuse writes that build cannot explain).
fn adds_only(sql: &str) -> bool {
    ["CREATE TABLE ", "CREATE INDEX ", "CREATE VIRTUAL TABLE ", "CREATE TRIGGER "].iter().any(|p| sql.starts_with(p))
        || (sql.starts_with("ALTER TABLE ") && sql.contains(" ADD COLUMN "))
        || (sql.starts_with("INSERT INTO ") && sql.ends_with(" VALUES ('rebuild')"))
}

/// The lock that follows `old` for this schema, and the statements that are new in it. A change
/// that could lose data is refused (`H115`) unless a person has said so: `dropped` in the source,
/// or a name in `drops` (`mote migrate --drop Name.field`).
pub fn plan(
    old: Option<&Lock>,
    schema: &Schema,
    drops: &[String],
    errs: &mut Vec<Diag>,
) -> (Lock, Vec<(bool, String)>) {
    let kept: Vec<Kept> = schema.models.iter().map(keep).collect();
    let Some(old) = old else {
        return (Lock { version: 1, models: kept, steps: Vec::new() }, Vec::new());
    };
    let mut sql: Vec<(bool, String)> = Vec::new();
    let mut used: Vec<usize> = Vec::new();
    let before = errs.len();
    for m in &schema.models {
        let side = m.local;
        let same = old.models.iter().position(|o| o.name == m.name && o.local == side);
        let renamed = || {
            let was = m.was.as_ref()?;
            old.models.iter().position(|o| &o.name == was && o.local == side && schema.get(was).is_none())
        };
        let Some(i) = same.or_else(renamed) else {
            sql.extend(create(m).into_iter().map(|s| (side, s)));
            continue;
        };
        used.push(i);
        let o = &old.models[i];
        let table = q(&m.name);
        // A full-text index that is to change (its fields, or the names it was made under: the
        // model's, an indexed field's) is taken away before anything else is done to the table,
        // and made again, from the rows as they then are, once the rest is done.
        let reindex = o.fulltext != m.fulltext || (o.name != m.name && !m.fulltext.is_empty());
        if reindex && !o.fulltext.is_empty() {
            sql.extend(fulltext_drop(&o.name).into_iter().map(|s| (side, s)));
        }
        if o.name != m.name {
            sql.push((side, format!("ALTER TABLE {} RENAME TO {table}", q(&o.name))));
        }
        if o.key != m.key && !m.field(&m.key).is_some_and(|k| k.was.as_ref() == Some(&o.key)) {
            let msg = format!(
                "the key of `{}` was `{}` and is now `{}`: every row is known by its key",
                m.name, o.key, m.key
            );
            bad(
                errs,
                m.pos,
                "H115",
                &msg,
                "keep the key; or make a new model, move the rows in a `server fn`, and drop the old one",
            );
        }
        let mut seen: Vec<&str> = Vec::new();
        let (mut renames, mut adds) = (Vec::new(), Vec::new());
        for f in &m.fields {
            let had = o.fields.iter().find(|x| x.0 == f.name).or_else(|| {
                let was = f.was.as_ref()?;
                o.fields.iter().find(|x| &x.0 == was && m.field(was).is_none())
            });
            match had {
                Some((name, kind, opt)) => {
                    seen.push(name);
                    if name != &f.name {
                        renames.push(format!("ALTER TABLE {table} RENAME COLUMN {} TO {}", q(name), q(&f.name)));
                    }
                    if *kind != f.kind {
                        let msg = format!(
                            "`{}.{}` was kept as {} and is now {}: what is kept would not read back",
                            m.name,
                            f.name,
                            column(*kind),
                            column(f.kind)
                        );
                        let fix = format!("add a field of the new type beside it, fill it in a `server fn`, then remove the old one (`mote migrate --drop {}.{}`)", m.name, f.name);
                        bad(errs, f.pos, "H115", &msg, &fix);
                    }
                    if *opt && !f.opt {
                        match (sql_value(f), f.fill) {
                            (Some(v), _) => adds.push(format!("UPDATE {table} SET {} = {v} WHERE {0} IS NULL", q(&f.name))),
                            (None, Some("now")) => adds.push(format!("UPDATE {table} SET {} = CAST(strftime('%s','now') AS INTEGER) * 1000 WHERE {0} IS NULL", q(&f.name))),
                            _ => {
                                let msg = format!("`{}.{}` could be none and now must be there: the rows that have none have nothing to put", m.name, f.name);
                                bad(errs, f.pos, "H115", &msg, "give it a default (`= \"\"`, `= 0`, `= now`), or keep the `?`");
                            }
                        }
                    }
                }
                None => {
                    let col = format!("ALTER TABLE {table} ADD COLUMN {} {}", q(&f.name), column(f.kind));
                    match (sql_value(f), f.fill, f.opt) {
                        (Some(v), _, _) => adds.push(format!("{col} DEFAULT {v}")),
                        (None, Some("now"), _) => {
                            adds.push(col);
                            adds.push(format!(
                                "UPDATE {table} SET {} = CAST(strftime('%s','now') AS INTEGER) * 1000",
                                q(&f.name)
                            ));
                        }
                        (None, _, true) => adds.push(col),
                        _ => {
                            let msg = format!(
                                "`{}.{}` is new and must be there, and the rows already kept have nothing for it",
                                m.name, f.name
                            );
                            let eg = match f.kind {
                                's' => "\"\"",
                                'n' | 'i' => "0",
                                'b' => "false",
                                _ => "[]",
                            };
                            let fix = format!("give it a default (`{0}: … = {eg}`), or let it be none (`?`); if it is an old field under a new name: `{0}: … was oldName`", f.name);
                            bad(errs, f.pos, "H115", &msg, &fix);
                        }
                    }
                }
            }
        }
        let now = indexes(m);
        for (name, ..) in o.indexes.iter().filter(|x| !now.iter().any(|n| n.0 == x.0 && n.2 == x.2 && n.1 == x.1)) {
            sql.push((side, format!("DROP INDEX IF EXISTS {}", q(name))));
        }
        sql.extend(renames.into_iter().map(|s| (side, s)));
        for (name, ..) in o.fields.iter().filter(|x| !seen.contains(&x.0.as_str())) {
            let full = format!("{}.{name}", m.name);
            if m.dropped.contains(name) || drops.contains(&full) {
                sql.push((side, format!("ALTER TABLE {table} DROP COLUMN {}", q(name))));
            } else {
                let msg =
                    format!("`{full}` was kept and is not in the source any more: removing a field loses what it held");
                let fix = format!("renamed? `newName: type was {name}`. To let it go: `mote migrate --drop {full}`, or the line `dropped {name}` in the model, once");
                bad(errs, m.pos, "H115", &msg, &fix);
            }
        }
        sql.extend(adds.into_iter().map(|s| (side, s)));
        for (name, unique, fields) in
            now.iter().filter(|n| !o.indexes.iter().any(|x| n.0 == x.0 && n.2 == x.2 && n.1 == x.1))
        {
            sql.push((side, index_sql(&m.name, name, *unique, fields)));
        }
        if reindex && !m.fulltext.is_empty() {
            sql.extend(fulltext_sql(&m.name, &m.fulltext).into_iter().map(|s| (side, s)));
        }
    }
    for (i, o) in old.models.iter().enumerate().filter(|(i, _)| !used.contains(i)) {
        let _ = i;
        if schema.dropped.contains(&o.name) || drops.contains(&o.name) {
            if !o.fulltext.is_empty() {
                sql.extend(fulltext_drop(&o.name).into_iter().map(|s| (o.local, s)));
            }
            sql.push((o.local, format!("DROP TABLE IF EXISTS {}", q(&o.name))));
        } else {
            let moved = schema.get(&o.name).is_some();
            let msg = if moved {
                format!(
                    "`{}` was kept {} and is now kept {}: its rows do not move by themselves",
                    o.name,
                    if o.local { "in the browser" } else { "on the back end" },
                    if o.local { "on the back end" } else { "in the browser" }
                )
            } else {
                format!("the model `{}` was kept and is not in the source any more: removing it loses its rows", o.name)
            };
            let fix = format!("renamed? `model NewName was {0}`. To let its rows go: `mote migrate --drop {0}`, or the line `dropped {0}`, once", o.name);
            let pos = schema.get(&o.name).map(|m| m.pos).unwrap_or((1, 1));
            bad(errs, pos, "H115", &msg, &fix);
        }
    }
    if errs.len() > before {
        return (old.clone(), Vec::new());
    }
    let mut lock = Lock { version: old.version, models: kept, steps: old.steps.clone() };
    if !sql.is_empty() {
        lock.version += 1;
        lock.steps.extend(sql.iter().map(|(local, s)| (lock.version, *local, s.clone())));
    }
    (lock, sql)
}

/// Two programs that are to keep their models in one database (`MOTE_SQL`): where they
/// disagree about a model both declare, a line each; and the models both declare. It is what
/// the later of the two would be refused for as it starts (`runtime/server/shared.mote`),
/// said before either is deployed. `a` and `b` are what to call the programs.
pub fn against(ours: &Schema, theirs: &Schema, a: &str, b: &str) -> (Vec<String>, Vec<String>) {
    let said = |f: &Field| {
        let default = if f.lit.is_some() || f.fill.is_some() { " with a default" } else { "" };
        format!("`{}{}`{default}", crate::agents::ty(&f.ty), if f.opt { "?" } else { "" })
    };
    let (mut wrong, mut both) = (Vec::new(), Vec::new());
    for m in ours.models.iter().filter(|m| !m.local) {
        let Some(o) = theirs.models.iter().find(|o| o.name == m.name && !o.local) else { continue };
        both.push(m.name.clone());
        if m.key != o.key {
            wrong.push(format!("`{}`: the key is `{}` in {a} and `{}` in {b}", m.name, m.key, o.key));
        }
        let mut names: Vec<&String> = m.fields.iter().map(|f| &f.name).collect();
        names.extend(o.fields.iter().map(|f| &f.name).filter(|n| m.field(n).is_none()));
        for name in names {
            let full = format!("`{}.{name}`", m.name);
            match (m.field(name), o.field(name)) {
                (Some(x), Some(y)) => {
                    if x.kind != y.kind {
                        wrong.push(format!(
                            "{full}: {} in {a}, {} in {b}: the two keep it differently",
                            said(x),
                            said(y)
                        ));
                    } else if x.opt != y.opt && !(if x.opt { m.readonly } else { o.readonly }) {
                        let (may, must) = if x.opt { (a, b) } else { (b, a) };
                        wrong.push(format!("{full}: may be none in {may} and must be there in {must}: {may} could add a row {must} cannot read (or say `readonly {}` in {may})", m.name));
                    }
                }
                (x, y) => {
                    // A field one of them does not know: that one adds rows without it, so it
                    // may be none, or has a default that is a value: the column has it too
                    // (`create`, and a column added later), so the database fills it in.
                    let f = x.or(y).expect("one of them has it");
                    let (knows, lacks, writes) = if x.is_some() { (a, b, !o.readonly) } else { (b, a, !m.readonly) };
                    if !f.opt && writes && f.lit.is_none() {
                        wrong.push(format!(
                            "{full}: {} in {knows}, and not declared in {lacks}, which adds `{}` rows: declare it in {lacks} too, let it be none (`?`), or say `readonly {}` in {lacks}",
                            said(f),
                            m.name,
                            m.name
                        ));
                    }
                }
            }
        }
    }
    (wrong, both)
}

/// Who may do what from the page, a line a model: what `mote build` prints.
pub fn table(schema: &Schema) -> Vec<String> {
    let wide = schema.models.iter().map(|m| m.name.len()).max().unwrap_or(0);
    schema
        .models
        .iter()
        .map(|m| {
            let said = if m.local {
                "kept in this browser: the page's own".to_string()
            } else if m.rules.is_empty() {
                "closed to the page: only the back end's own code reaches it".to_string()
            } else {
                // Operations that share a rule share a line's part: `change, remove if owner == me`.
                let mut parts: Vec<(Vec<&str>, &str)> = Vec::new();
                for op in ["read", "add", "change", "remove"] {
                    if let Some((_, text)) = m.rules.get(op) {
                        match parts.iter_mut().find(|p| p.1 == text) {
                            Some(p) => p.0.push(op),
                            None => parts.push((vec![op], text)),
                        }
                    }
                }
                let mut all: Vec<String> =
                    parts.iter().map(|(ops, text)| format!("{} {text}", ops.join(", "))).collect();
                let closed: Vec<&str> =
                    ["read", "add", "change", "remove"].into_iter().filter(|op| !m.rules.contains_key(*op)).collect();
                if !closed.is_empty() {
                    all.push(format!("{} closed", closed.join(", ")));
                }
                all.join(" · ")
            };
            format!("{:wide$}  {said}", m.name)
        })
        .collect()
}
