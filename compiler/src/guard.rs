//! Rules, `requires` and `limit`: what guards a call before its body runs.
//!
//! A `rule` is a named test in the language a model's rules already use (`model.rs`):
//! `rule member(channel: id) = exists(Member, {channel: channel, who: me})`. Two places
//! may name it:
//!
//! - a model's line (`read if member(channel)`): `expand` writes the rule's test in the
//!   call's place, its parameters replaced by what the line gave, so that everything a
//!   model's rule is (SQL in the engine, `near`, a `live` value's re-runs) is as if the test
//!   had been written there;
//! - a `server fn`'s or a route's `requires` (`requires admin && member(channel)`): `plan`
//!   turns the test into the small tree the runtime reads (`runtime/server/guard.mote`),
//!   over the fn's own parameters. A rule stays a call there (`["call", name, [x…]]`), so
//!   that its answer for given arguments is worked out once in a call.
//!
//! The trees: `["and", a, b]`, `["or", a, b]`, `["not", a]`, `["==", x, y]`, `["!=", x, y]`,
//! `["in", x, [y…]]`, `["exists", Model, [[field, x]…]]`, `["call", rule, [x…]]`,
//! `["signedIn"]`, and a value alone (a bool). A value `x`: `["a", i]` the fn's (or the
//! rule's) `i`th argument, `["a", i, field]` a field of it, `["p", name]` a part of a
//! route's path, `["me"]`, `["v", value]`.

use crate::ast::*;
use crate::diag::{json_str, Diag};
use crate::model::{literal, rename, show, Schema};
use std::collections::HashMap;

/// A `rule` as declared.
#[derive(Clone, Debug)]
pub struct Decl {
    pub name: String,
    pub params: Vec<String>,
    pub types: Vec<Option<Ty>>,
    pub body: Expr,
    pub pos: Pos,
}

/// Every `rule` of a program.
#[derive(Clone, Debug, Default)]
pub struct Rules(pub Vec<Decl>);

/// The words `requires` has of its own: no rule may take one, nor the names a test reads.
const TAKEN: &[&str] =
    &["signedIn", "anyone", "peer", "me", "exists", "none", "true", "false", "secondFactor", "scope", "apiCall"];

/// The words of `requires` that are about the call, not about rows: a second factor shown, a
/// bearer's scopes. A model's line cannot ask them (a row is read with no call), so a rule cannot.
const CALL_WORDS: &[&str] = &["secondFactor", "scope", "apiCall"];

/// Whether a test names a bearer's word (`scope(…)`, `apiCall`): only such a call takes a bearer.
pub fn takes_bearer(e: &Expr) -> bool {
    let mut found = false;
    walk(e, &mut |x| {
        if matches!(x, Expr::Id(n, _) if n == "scope" || n == "apiCall") {
            found = true;
        }
    });
    found
}

const TEST_FIX: &str = "a rule's test may use its parameters, `me`, `me.email`, `setting(\"KEY\")`, values written out, == != && || !, `in [list]`, `exists(Model, {field: value})`, `signedIn` and other rules; anything richer is checked in the fn's body";

impl Rules {
    pub fn of(body: &Body) -> Rules {
        Rules(
            body.items
                .iter()
                .filter_map(|it| match it {
                    Item::Rule { name, params, types, body, pos } => Some(Decl {
                        name: name.clone(),
                        params: params.clone(),
                        types: types.clone(),
                        body: body.clone(),
                        pos: *pos,
                    }),
                    _ => None,
                })
                .collect(),
        )
    }

    pub fn get(&self, name: &str) -> Option<&Decl> {
        self.0.iter().find(|r| r.name == name)
    }

    /// The rule a call or a bare name in a test stands for, and what it was handed.
    fn called<'a>(&'a self, e: &'a Expr) -> Option<(&'a Decl, &'a [Expr])> {
        match e {
            Expr::Call(c, args) => match &**c {
                Expr::Id(n, _) => self.get(n).map(|r| (r, &args[..])),
                _ => None,
            },
            Expr::Id(n, _) => self.get(n).map(|r| (r, &[][..])),
            _ => None,
        }
    }

    /// The rules a rule's test calls, by name.
    fn calls(&self, e: &Expr) -> Vec<String> {
        let mut out = Vec::new();
        walk(e, &mut |x| {
            if let Some((r, _)) = self.called(x) {
                if !out.contains(&r.name) {
                    out.push(r.name.clone());
                }
            }
        });
        out
    }

    /// Whether a rule reaches itself: such a rule has no test to write out.
    fn loops(&self, name: &str) -> bool {
        let mut seen: Vec<String> = Vec::new();
        let mut todo = self.get(name).map(|r| self.calls(&r.body)).unwrap_or_default();
        while let Some(n) = todo.pop() {
            if n == name {
                return true;
            }
            if seen.contains(&n) {
                continue;
            }
            if let Some(r) = self.get(&n) {
                todo.extend(self.calls(&r.body));
            }
            seen.push(n);
        }
        false
    }

    /// A model's test with every rule it names written out in place. `fields`: the model's
    /// own field names, which a bare word means first (a model with a field `admin` reads
    /// its field; `admin()` is always the rule).
    pub fn expand(&self, e: &Expr, fields: &[&str], errs: &mut Vec<Diag>, pos: Pos) -> Expr {
        self.expand_in(e, fields, errs, pos, 0)
    }

    fn expand_in(&self, e: &Expr, fields: &[&str], errs: &mut Vec<Diag>, pos: Pos, depth: usize) -> Expr {
        if self.0.is_empty() {
            return e.clone();
        }
        let again = |x: &Expr, errs: &mut Vec<Diag>| Box::new(self.expand_in(x, fields, errs, pos, depth));
        match e {
            Expr::Bin(op @ ("&&" | "||"), a, b) => Expr::Bin(op, again(a, errs), again(b, errs)),
            Expr::Unary("!", a) => Expr::Unary("!", again(a, errs)),
            Expr::Id(n, _) if fields.contains(&n.as_str()) => e.clone(),
            _ => match self.called(e) {
                Some((r, args)) => {
                    // (A rule that reaches itself was refused where it is declared.)
                    if depth > 32 || self.loops(&r.name) {
                        return Expr::Bool(false);
                    }
                    if args.len() != r.params.len() {
                        errs.push(Diag::new(pos, "H130", &wrong_count(r, args.len())).fix(&said(r)));
                        return Expr::Bool(false);
                    }
                    // The rule's own test, its parameters replaced by what was given; `signedIn`
                    // in it is `me != none`. The rules it names in turn are written out too.
                    let given: HashMap<&str, &Expr> = r.params.iter().map(|p| p.as_str()).zip(args).collect();
                    let body = rename(&r.body, &|n| match given.get(n) {
                        Some(x) => Some((*x).clone()),
                        None if n == "signedIn" => {
                            Some(Expr::Bin("!=", Box::new(Expr::Id("me".into(), pos)), Box::new(Expr::None)))
                        }
                        None => None,
                    });
                    // (Inside a rule a bare word is the rule's own: never a field of the model that named it.)
                    self.expand_in(&body, &[], errs, pos, depth + 1)
                }
                None => e.clone(),
            },
        }
    }

    /// Whether a test asks who is signed in, here or in a rule it names.
    pub fn asks_me(&self, e: &Expr) -> bool {
        let mut found = false;
        let mut seen: Vec<String> = Vec::new();
        let mut todo = vec![e.clone()];
        while let Some(x) = todo.pop() {
            walk(&x, &mut |y| {
                if matches!(y, Expr::Id(n, _) if n == "me" || n == "signedIn" || CALL_WORDS.contains(&n.as_str())) {
                    found = true;
                }
                if let Some((r, _)) = self.called(y) {
                    if !seen.contains(&r.name) {
                        seen.push(r.name.clone());
                        todo.push(r.body.clone());
                    }
                }
            });
        }
        found
    }

    /// A `requires` test with every rule written out, for a reader (`mote check --access`).
    pub fn written_out(&self, e: &Expr) -> Expr {
        self.expand_in(e, &[], &mut Vec::new(), (0, 0), 0)
    }
}

// ---- What a test may read besides rows and parameters: `me.email` and the settings

const SETTING_FIX: &str = "a test reads `me.email` (the signed-in account's address, in lower case), `setting(\"KEY\")` (a setting's text) and `setting.list(\"KEY\")` (its items, split at commas, after `in`); a setting is read once, as the back end starts";

/// `me.email`, `setting("KEY")` and the rest of that family, as one side of a comparison in a
/// test: the tree the engine reads, or (id, message, fix) for a misuse. None: not one of them.
/// `lower`: the other side is `me.email`, so a setting is compared in lower case.
pub fn word(e: &Expr, lower: bool) -> Option<Result<String, (String, String)>> {
    match e {
        Expr::Member(o, f, opt) if matches!(&**o, Expr::Id(n, _) if n == "me") => Some(if f == "email" && !opt {
            Ok("[\"email\"]".into())
        } else {
            Err((
                format!("a test cannot say `{}`: of `me` it reads the id itself and `me.email`", show(e)),
                SETTING_FIX.into(),
            ))
        }),
        Expr::Call(c, args) => {
            let (setting, list) = match &**c {
                Expr::Id(n, _) if n == "setting" => (true, false),
                Expr::Id(n, _) if n == "secret" => {
                    return Some(Err((
                        format!("a rule cannot read `{}`: a rule's text is printed by `mote check --access` and in api.json, and a secret is never shown", show(e)),
                        "a setting that may be read is `setting(\"KEY\")` (`env` in a fn); a test that needs a secret is a `server fn`'s own body".into(),
                    )))
                }
                Expr::Id(n, _) if n == "env" => {
                    return Some(Err((
                        format!("a test reads a setting as `setting(\"KEY\")`, not `{}`", show(e)),
                        SETTING_FIX.into(),
                    )))
                }
                Expr::Member(o, f, false) if f == "list" && matches!(&**o, Expr::Id(n, _) if n == "setting") => {
                    (true, true)
                }
                _ => return None,
            };
            if !setting {
                return None;
            }
            let key = match &args[..] {
                [Expr::Str(k)] if !k.is_empty() => k.clone(),
                _ => {
                    return Some(Err((
                        format!("`{}` takes a setting's name written out", show(e)),
                        "`setting(\"SHOP_MODE\")`, `setting.list(\"SHOP_ADMINS\")`".into(),
                    )))
                }
            };
            if list {
                return Some(Err((
                    format!("`{}` is a list: it stands after `in`", show(e)),
                    "`me.email in setting.list(\"SHOP_ADMINS\")`; one value is `setting(\"KEY\")`".into(),
                )));
            }
            Some(Ok(format!("[\"set\",{}{}]", json_str(&key), if lower { ",1" } else { "" })))
        }
        _ => None,
    }
}

/// `setting.list("KEY")` after `in`: the tree of its items. None: something else.
pub fn word_list(e: &Expr, lower: bool) -> Option<Result<String, (String, String)>> {
    let Expr::Call(c, args) = e else { return None };
    let Expr::Member(o, f, false) = &**c else { return None };
    if f != "list" || !matches!(&**o, Expr::Id(n, _) if n == "setting") {
        return None;
    }
    Some(match &args[..] {
        [Expr::Str(k)] if !k.is_empty() => Ok(format!("[\"setl\",{}{}]", json_str(k), if lower { ",1" } else { "" })),
        _ => {
            Err((format!("`{}` takes a setting's name written out", show(e)), "`setting.list(\"SHOP_ADMINS\")`".into()))
        }
    })
}

/// Whether one side of a comparison is `me.email`.
pub fn is_email(e: &Expr) -> bool {
    matches!(e, Expr::Member(o, f, false) if f == "email" && matches!(&**o, Expr::Id(n, _) if n == "me"))
}

/// An address written out against `me.email` with a capital in it: it would never match.
pub fn email_case(a: &Expr, b: &Expr) -> Option<(String, String)> {
    let (other, _) = if is_email(a) {
        (b, a)
    } else if is_email(b) {
        (a, b)
    } else {
        return None;
    };
    let check = |x: &Expr| match x {
        Expr::Str(s) if s.chars().any(|c| c.is_uppercase()) => Some((
            format!("`{}` has a capital letter, and `me.email` is always in lower case: it never matches", json_str(s)),
            format!("write it `{}`", json_str(&s.to_lowercase())),
        )),
        _ => None,
    };
    match other {
        Expr::Array(xs) => xs.iter().find_map(check),
        x => check(x),
    }
}

/// Every setting a rule or a model's rule reads (`setting("KEY")`, `setting.list("KEY")`), with where.
pub fn settings_read(body: &Body) -> Vec<(String, Pos)> {
    let mut out: Vec<(String, Pos)> = Vec::new();
    let mut look = |e: &Expr, pos: Pos| {
        walk(e, &mut |x| {
            let Expr::Call(c, args) = x else { return };
            let named = match &**c {
                Expr::Id(n, _) => n == "setting",
                Expr::Member(o, f, false) => f == "list" && matches!(&**o, Expr::Id(n, _) if n == "setting"),
                _ => false,
            };
            if let (true, [Expr::Str(k)]) = (named, &args[..]) {
                if !out.iter().any(|(o, _)| o == k) {
                    out.push((k.clone(), pos));
                }
            }
        })
    };
    for it in &body.items {
        match it {
            Item::Rule { body, pos, .. } => look(body, *pos),
            Item::Model(m) => {
                for r in &m.rules {
                    for e in r.cond.iter().chain(&r.then) {
                        look(e, r.pos);
                    }
                }
            }
            Item::Func { guard: Some(g), pos, .. } => {
                if let Some(t) = &g.test {
                    look(t, *pos);
                }
                // (A route's `cors=setting.list("APP_ORIGINS")` reads one too.)
                if let Some((c, at)) = &g.cors {
                    look(c, *at);
                }
            }
            _ => {}
        }
    }
    out
}

fn said(r: &Decl) -> String {
    let ps: Vec<String> = r
        .params
        .iter()
        .zip(&r.types)
        .map(|(p, t)| format!("{p}: {}", t.as_ref().map(ty_text).unwrap_or_else(|| "id".into())))
        .collect();
    if ps.is_empty() {
        format!("it is declared `rule {} = {}`", r.name, show(&r.body))
    } else {
        format!("it is declared `rule {}({}) = {}`", r.name, ps.join(", "), show(&r.body))
    }
}

fn wrong_count(r: &Decl, given: usize) -> String {
    format!("the rule `{}` takes {} value{}, and is given {given}", r.name, r.params.len(), plural(r.params.len()))
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

pub fn ty_text(t: &Ty) -> String {
    match t {
        Ty::Name(n, _) => n.clone(),
        Ty::Array(t) => format!("{}[]", ty_text(t)),
        Ty::Opt(t) => format!("{}?", ty_text(t)),
        Ty::Record(_) => "{…}".into(),
        Ty::Unknown => "…".into(),
    }
}

/// The kind of value a rule can compare: `s` a text or an id, `n` a number, `b` a bool.
fn kind(t: &Ty) -> Option<char> {
    match t {
        Ty::Name(n, _) => match n.as_str() {
            "string" | "id" => Some('s'),
            "number" | "int" | "time" => Some('n'),
            "bool" => Some('b'),
            _ => None,
        },
        _ => None,
    }
}

fn same(a: char, b: char) -> bool {
    a == '?' || b == '?' || a == b
}

/// What a test may read by name: the parameters of the fn (or the rule) it guards.
struct Scope<'a> {
    /// What the test is: "the rule `admin`", "`requires` of `purge`".
    what: String,
    params: &'a [String],
    types: &'a [Option<Ty>],
    /// A route: the `:name` parts of its path (texts), and the name of its request.
    path: Vec<String>,
    request: Option<&'a str>,
    shapes: &'a HashMap<String, Vec<(String, Ty)>>,
    schema: &'a Schema,
    rules: &'a Rules,
    /// Whether `anyone` and `peer` may stand here (a `requires`, alone), for the message.
    requires: bool,
    pos: Pos,
}

impl Scope<'_> {
    fn bad(&self, errs: &mut Vec<Diag>, id: &'static str, msg: &str, fix: &str) {
        errs.push(Diag::new(self.pos, id, msg).fix(fix));
    }

    /// One side of a comparison whose other side may be `me.email` (`lower`).
    fn side(&self, e: &Expr, lower: bool, errs: &mut Vec<Diag>) -> (String, char) {
        match word(e, lower) {
            Some(Ok(t)) => (t, 's'),
            Some(Err((msg, fix))) => {
                self.bad(errs, "H163", &msg, &fix);
                ("[\"v\",null]".to_string(), '?')
            }
            None => self.value(e, errs),
        }
    }

    /// One side of a comparison: the tree, and its kind (`?`: any).
    fn value(&self, e: &Expr, errs: &mut Vec<Diag>) -> (String, char) {
        let none = ("[\"v\",null]".to_string(), '?');
        if word(e, false).is_some() {
            return self.side(e, false, errs);
        }
        match e {
            Expr::Id(n, _) if n == "me" => ("[\"me\"]".into(), 's'),
            Expr::Id(n, _) => {
                if let Some(i) = self.params.iter().position(|p| p == n).filter(|_| self.request != Some(n.as_str())) {
                    return match self.types[i].as_ref().map(|t| (t, kind(t))) {
                        Some((_, Some(k))) => (format!("[\"a\",{i}]"), k),
                        Some((t, None)) => {
                            let msg = format!(
                                "{} reads `{n}`, which is `{}`: a rule compares an id, a text, a number or a bool",
                                self.what,
                                ty_text(t)
                            );
                            let fix = match t {
                                Ty::Opt(_) => "a value that may be none is not one a rule can match a row on: make the parameter one that is always there, or check this in the fn's body",
                                _ => "pass the id as its own parameter (`server fn purge(channel: id, …) requires member(channel)`), or name a field of it (`o.channel`) where it is a shape",
                            };
                            self.bad(errs, "H132", &msg, fix);
                            none
                        }
                        None => {
                            let msg = format!("{} reads `{n}`, which has no type", self.what);
                            self.bad(errs, "H132", &msg, &format!("say what it is: `{n}: id`"));
                            none
                        }
                    };
                }
                if self.path.contains(n) {
                    return (format!("[\"p\",{}]", json_str(n)), 's');
                }
                let mut have: Vec<String> = self
                    .params
                    .iter()
                    .filter(|p| self.request != Some(p.as_str()))
                    .chain(&self.path)
                    .map(|p| format!("`{p}`"))
                    .collect();
                have.push("`me`".into());
                let msg = format!("{} reads `{n}`, which is not one of its parameters", self.what);
                self.bad(errs, "H132", &msg, &format!("it may read: {}, and values written out", have.join(", ")));
                none
            }
            // `req.params.id` in a route; `o.channel`, a field of a parameter that is a shape.
            Expr::Member(o, field, false) => {
                if let (Expr::Member(r, word, false), Some(req)) = (&**o, self.request) {
                    if word == "params" && matches!(&**r, Expr::Id(n, _) if n == req) && self.path.contains(field) {
                        return (format!("[\"p\",{}]", json_str(field)), 's');
                    }
                }
                let found = match &**o {
                    Expr::Id(n, _) => self.params.iter().position(|p| p == n).and_then(|i| match &self.types[i] {
                        Some(Ty::Name(shape, _)) => self.shapes.get(shape).map(|fs| (i, fs.as_slice())),
                        Some(Ty::Record(fs)) => Some((i, fs.as_slice())),
                        _ => None,
                    }),
                    _ => None,
                };
                match found
                    .and_then(|(i, fs)| fs.iter().find(|f| &f.0 == field).and_then(|f| kind(&f.1)).map(|k| (i, k)))
                {
                    Some((i, k)) => (format!("[\"a\",{i},{}]", json_str(field)), k),
                    None => {
                        let msg = format!(
                            "{} reads `{}`, which is not an id, a text, a number or a bool of one of its parameters",
                            self.what,
                            show(e)
                        );
                        self.bad(errs, "H132", &msg, "pass the id as its own parameter");
                        none
                    }
                }
            }
            Expr::Num(_) | Expr::Unary("-", _) | Expr::Str(_) | Expr::Bool(_) | Expr::None => match literal(e) {
                Some(j) => {
                    let k = match e {
                        Expr::Str(_) => 's',
                        Expr::Bool(_) => 'b',
                        Expr::None => '?',
                        _ => 'n',
                    };
                    (format!("[\"v\",{j}]"), k)
                }
                None => {
                    self.bad(errs, "H132", &format!("{} cannot say `{}`", self.what, show(e)), TEST_FIX);
                    none
                }
            },
            _ => {
                self.bad(errs, "H132", &format!("{} cannot say `{}`", self.what, show(e)), TEST_FIX);
                none
            }
        }
    }

    fn test(&self, e: &Expr, errs: &mut Vec<Diag>) -> String {
        match e {
            Expr::Bin(op @ ("&&" | "||"), a, b) => format!(
                "[\"{}\",{},{}]",
                if *op == "&&" { "and" } else { "or" },
                self.test(a, errs),
                self.test(b, errs)
            ),
            Expr::Unary("!", a) => format!("[\"not\",{}]", self.test(a, errs)),
            Expr::Bin(op @ ("==" | "!="), a, b) => {
                let lower = is_email(a) || is_email(b);
                if let Some((msg, fix)) = email_case(a, b) {
                    self.bad(errs, "H163", &msg, &fix);
                }
                let (ja, ka) = self.side(a, lower, errs);
                let (jb, kb) = self.side(b, lower, errs);
                if !same(ka, kb) {
                    let msg =
                        format!("`{}` compares two different kinds of value: it is always the same answer", show(e));
                    self.bad(
                        errs,
                        "H132",
                        &msg,
                        "compare a parameter with a value of its own type, or with `me` (an id)",
                    );
                }
                format!("[\"{op}\",{ja},{jb}]")
            }
            Expr::Bin("in", a, b) => {
                let lower = is_email(a);
                if let Some((msg, fix)) = email_case(a, b) {
                    self.bad(errs, "H163", &msg, &fix);
                }
                let (ja, ka) = self.side(a, false, errs);
                if let Some(list) = word_list(b, lower) {
                    return match list {
                        Ok(t) => format!("[\"in\",{ja},{t}]"),
                        Err((msg, fix)) => {
                            self.bad(errs, "H163", &msg, &fix);
                            "[\"v\",false]".into()
                        }
                    };
                }
                let items = match &**b {
                    Expr::Array(xs) => xs
                        .iter()
                        .map(|x| {
                            let (j, k) = self.value(x, errs);
                            if !same(ka, k) {
                                let msg = format!("`{}` is not the kind of value `{}` holds", show(x), show(a));
                                self.bad(errs, "H132", &msg, "list values of the parameter's own type");
                            }
                            j
                        })
                        .collect::<Vec<_>>(),
                    _ => {
                        self.bad(errs, "H132", "`in` takes a list written out", "`role in [\"owner\", \"admin\"]`");
                        Vec::new()
                    }
                };
                format!("[\"in\",{ja},[{}]]", items.join(","))
            }
            Expr::Call(c, args) if matches!(&**c, Expr::Id(n, _) if n == "exists") => {
                let other = match args.first() {
                    Some(Expr::Id(n, _)) => self.schema.models.iter().find(|o| &o.name == n && !o.local),
                    _ => None,
                };
                let (Some(other), Some(Expr::Object(fs))) = (other, args.get(1)) else {
                    let fix = "`exists(Member, {channel: channel, who: me})`: a model kept on the back end, and its fields against values";
                    self.bad(errs, "H132", "`exists` takes a model and a record of its fields", fix);
                    return "[\"v\",false]".into();
                };
                let mut pairs = Vec::new();
                for (k, v) in fs {
                    let (j, vk) = self.value(v, errs);
                    match other.field(k) {
                        Some(f) if f.plain() => {
                            let fk = if f.kind == 'i' { 'n' } else { f.kind };
                            if !same(fk, vk) {
                                let msg =
                                    format!("`{}.{k}` and `{}` are different kinds of value", other.name, show(v));
                                self.bad(errs, "H132", &msg, "match a field with a value of its own type");
                            }
                        }
                        _ => {
                            let have: Vec<&str> =
                                other.fields.iter().filter(|f| f.plain()).map(|f| f.name.as_str()).collect();
                            let msg = format!("`{}` has no field `{k}` to match on", other.name);
                            self.bad(errs, "H132", &msg, &format!("it has: {}", have.join(", ")));
                        }
                    }
                    pairs.push(format!("[{},{j}]", json_str(k)));
                }
                format!("[\"exists\",{},[{}]]", json_str(&other.name), pairs.join(","))
            }
            Expr::Bool(b) => format!("[\"v\",{b}]"),
            Expr::Id(n, _) if n == "signedIn" => "[\"signedIn\"]".into(),
            // A second factor shown in the session (in the last so many minutes); a bearer's scope; a bearer at all.
            Expr::Id(..) | Expr::Call(..) if CALL_WORDS.contains(&n_of(e)) => self.call_word(e, errs),
            Expr::Id(n, _) if n == "anyone" || n == "peer" => {
                let msg = if self.requires {
                    format!("`{n}` stands alone after `requires`: it is not joined to other tests")
                } else {
                    format!("`{n}` is a word of `requires`, not something a rule tests")
                };
                let fix = if n == "anyone" {
                    "`requires anyone` says the fn is open to everyone, on purpose; with a rule beside it there is nothing left for the rule to refuse"
                } else {
                    "`requires peer` is for a fn only other back ends call; a fn people call too is a second fn, which calls the first"
                };
                self.bad(errs, "H131", &msg, fix);
                "[\"v\",false]".into()
            }
            // A bool parameter on its own.
            Expr::Id(n, _)
                if self
                    .params
                    .iter()
                    .position(|p| p == n)
                    .is_some_and(|i| self.types[i].as_ref().and_then(kind) == Some('b')) =>
            {
                self.value(e, errs).0
            }
            _ => match self.rules.called(e) {
                Some((r, args)) => {
                    if args.len() != r.params.len() {
                        self.bad(errs, "H130", &wrong_count(r, args.len()), &said(r));
                        return "[\"v\",false]".into();
                    }
                    let mut given = Vec::new();
                    for (i, a) in args.iter().enumerate() {
                        let (j, k) = self.value(a, errs);
                        let want = r.types[i].as_ref().and_then(kind).unwrap_or('?');
                        if !same(want, k) {
                            let msg = format!(
                                "the rule `{}` takes `{}: {}`, and `{}` is another kind of value",
                                r.name,
                                r.params[i],
                                r.types[i].as_ref().map(ty_text).unwrap_or_default(),
                                show(a)
                            );
                            self.bad(errs, "H130", &msg, &said(r));
                        }
                        given.push(j);
                    }
                    format!("[\"call\",{},[{}]]", json_str(&r.name), given.join(","))
                }
                None => {
                    let named = match e {
                        Expr::Id(n, _) => Some(n),
                        Expr::Call(c, _) => match &**c {
                            Expr::Id(n, _) => Some(n),
                            _ => None,
                        },
                        _ => None,
                    };
                    match named {
                        Some(n) => {
                            let have: Vec<String> = self.rules.0.iter().map(|r| format!("`{}`", r.name)).collect();
                            let msg = format!("{}: there is no rule `{n}`", self.what);
                            let fix = if have.is_empty() {
                                format!("declare it: `rule {n} = exists(Member, {{who: me, role: \"admin\"}})`; the words there always are: `signedIn`, `anyone`, `peer`")
                            } else {
                                format!("the rules are: {}; and `signedIn`, `anyone`, `peer`", have.join(", "))
                            };
                            self.bad(errs, "H131", &msg, &fix);
                        }
                        None => self.bad(errs, "H132", &format!("{} cannot say `{}`", self.what, show(e)), TEST_FIX),
                    }
                    "[\"v\",false]".into()
                }
            },
        }
    }
}

/// The name a bare word or a call is of ("" for anything else).
fn n_of(e: &Expr) -> &str {
    match e {
        Expr::Id(n, _) => n,
        Expr::Call(c, _) => match &**c {
            Expr::Id(n, _) => n,
            _ => "",
        },
        _ => "",
    }
}

impl Scope<'_> {
    /// `secondFactor`, `secondFactor(minutes)`, `scope("words")`, `apiCall`, as the runtime reads them.
    fn call_word(&self, e: &Expr, errs: &mut Vec<Diag>) -> String {
        let n = n_of(e);
        if !self.requires {
            let msg = format!(
                "{} cannot say `{n}`: it is about the call, and a model's line reads rows with no call",
                self.what
            );
            self.bad(errs, "H295", &msg, &format!("say it after `requires` itself: `requires signedIn && {n}…`"));
            return "[\"v\",false]".into();
        }
        let args: &[Expr] = match e {
            Expr::Call(_, a) => a,
            _ => &[],
        };
        match (n, args) {
            ("secondFactor", []) => "[\"second\",0]".into(),
            ("secondFactor", [Expr::Num(m)]) if m.parse::<f64>().is_ok_and(|v| v > 0.0 && v <= 43200.0) => {
                format!("[\"second\",{}]", (m.parse::<f64>().unwrap_or(0.0) * 60.0).round())
            }
            ("secondFactor", _) => {
                self.bad(errs, "H295", "`secondFactor` takes how many minutes ago it may have been shown, written out", "`requires secondFactor(10)`: shown in this session in the last ten minutes; `requires secondFactor`: at all");
                "[\"v\",false]".into()
            }
            ("scope", [Expr::Str(w)])
                if !w.is_empty()
                    && w.len() <= 64
                    && w.chars().all(|c| c.is_ascii_alphanumeric() || "_.:*/-".contains(c)) =>
            {
                format!("[\"scope\",{}]", json_str(w))
            }
            ("scope", _) => {
                self.bad(
                    errs,
                    "H295",
                    "`scope` takes one scope, written out: letters, digits and _ . : * / -",
                    "`requires scope(\"orders:read\")`",
                );
                "[\"v\",false]".into()
            }
            ("apiCall", []) => "[\"api\"]".into(),
            _ => {
                self.bad(
                    errs,
                    "H295",
                    "`apiCall` takes nothing",
                    "`requires apiCall && scope(\"orders:read\")`: only an API key or a token",
                );
                "[\"v\",false]".into()
            }
        }
    }
}

fn shapes_of(body: &Body) -> HashMap<String, Vec<(String, Ty)>> {
    body.items
        .iter()
        .filter_map(|it| match it {
            Item::Shape { name, fields, .. } => Some((name.clone(), fields.clone())),
            _ => None,
        })
        .collect()
}

/// What the back end is given to guard its calls with.
#[derive(Default)]
pub struct Plan {
    /// `{name: [how many values it takes, its test]}`, as JavaScript, for `GRDR(…)`; "" with no rule.
    pub rules: String,
    /// For each `server fn` (by name) and route (by its fn's name) that has more than a word
    /// after `requires`, or a `limit`: the guard as the runtime reads it, `{t: test, l: [count,
    /// seconds, by]}`.
    pub guards: HashMap<String, String>,
    /// Those of them whose test asks who is signed in: nobody signed in is "sign in first".
    pub signed: Vec<String>,
}

fn seconds(per: &str) -> Option<u32> {
    Some(match per {
        "second" => 1,
        "minute" => 60,
        "hour" => 3600,
        "day" => 86400,
        _ => return None,
    })
}

/// Checks every `rule`, `requires` and `limit` of a program, and writes them for the runtime.
pub fn plan(body: &Body, schema: &Schema, errs: &mut Vec<Diag>) -> Plan {
    let rules = Rules::of(body);
    let shapes = shapes_of(body);
    let mut out = Plan::default();
    let mut table = Vec::new();
    for (i, r) in rules.0.iter().enumerate() {
        let what = format!("the rule `{}`", r.name);
        if TAKEN.contains(&r.name.as_str()) {
            let msg = format!("a rule cannot be called `{}`: that word is already one a test has", r.name);
            errs.push(Diag::new(r.pos, "H130", &msg).fix("give it a name of its own: `rule staff = …`"));
        } else if rules.0[..i].iter().any(|o| o.name == r.name) {
            let msg = format!("there are two rules called `{}`", r.name);
            errs.push(
                Diag::new(r.pos, "H130", &msg).fix("one rule a name: join the tests with `||`, or name the second"),
            );
        } else if schema.get(&r.name).is_some() {
            let msg = format!("`{}` is a model, and cannot be a rule's name too", r.name);
            errs.push(Diag::new(r.pos, "H130", &msg).fix("give the rule a name of its own"));
        }
        for (p, t) in r.params.iter().zip(&r.types) {
            if t.as_ref().and_then(kind).is_none() {
                let msg = match t {
                    Some(t) => format!(
                        "the rule `{}` takes `{p}: {}`: a rule's parameter is an id, a text, a number or a bool",
                        r.name,
                        ty_text(t)
                    ),
                    None => format!("the rule `{}`: its parameter `{p}` has no type", r.name),
                };
                let fix = format!("`rule {}({p}: id) = …`: hand a rule the id, not the row", r.name);
                errs.push(Diag::new(r.pos, "H130", &msg).fix(&fix));
            }
        }
        if rules.loops(&r.name) {
            let msg = format!(
                "the rule `{}` names itself, directly or through another rule: it has no test to write out",
                r.name
            );
            errs.push(
                Diag::new(r.pos, "H130", &msg).fix("a rule may name other rules, never one that leads back to it"),
            );
            continue;
        }
        let scope = Scope {
            what,
            params: &r.params,
            types: &r.types,
            path: Vec::new(),
            request: None,
            shapes: &shapes,
            schema,
            rules: &rules,
            requires: false,
            pos: r.pos,
        };
        let test = scope.test(&r.body, errs);
        table.push(format!("{}:[{},{test}]", json_str(&r.name), r.params.len()));
    }
    out.rules = table.join(",");
    for it in &body.items {
        let Item::Func { name, params, types, thread, every, guard, pos, .. } = it else { continue };
        let Some(g) = guard else { continue };
        // (A `server listen`'s `limit` is its own: listen.rs.)
        if *thread == crate::listen::LISTEN {
            continue;
        }
        if !matches!(*thread, 3 | 4 | 8 | SERVER_OFF) {
            // (`requires` on anything else is said by the checker, H094; a `limit` is said here.)
            if g.limit.is_some() {
                let msg = "`limit` is for a `server fn` or a `server route`: it says how often it may be called";
                errs.push(Diag::new(*pos, "H133", msg));
            }
            continue;
        }
        let shown = if *thread == 8 {
            let (method, path) = crate::routes::of(name, every);
            format!("{method} {path}")
        } else {
            name.clone()
        };
        let path: Vec<String> = match (*thread, every) {
            (8, Some(Expr::Str(p))) => p.split('/').filter_map(|s| s.strip_prefix(':')).map(String::from).collect(),
            _ => Vec::new(),
        };
        let scope = Scope {
            what: format!("`requires` of `{shown}`"),
            params,
            types,
            path,
            request: if *thread == 8 { params.first().map(|p| p.as_str()) } else { None },
            shapes: &shapes,
            schema,
            rules: &rules,
            requires: true,
            pos: *pos,
        };
        let mut parts = Vec::new();
        if let Some(t) = &g.test {
            parts.push(format!("t:{}", scope.test(t, errs)));
            if rules.asks_me(t) {
                out.signed.push(name.clone());
            }
            if takes_bearer(t) {
                parts.push("b:1".into());
            }
        }
        if let Some(l) = &g.limit {
            let per = seconds(&l.per);
            let fix = "`limit 5 per minute`, also `per second`, `per hour`, `per day`; then, if it is not by who is signed in (else by address): `by me`, `by ip`, or `by` a parameter";
            if per.is_none() || l.count < 1.0 || l.count.fract() != 0.0 || l.count > 1e9 {
                let msg = format!("`limit` of `{shown}` is a whole number of calls per second, minute, hour or day");
                errs.push(Diag::new(l.pos, "H133", &msg).fix(fix));
            }
            let by = match l.by.as_deref() {
                None => "0".to_string(),
                Some("me") => "\"me\"".into(),
                Some("ip") => "\"ip\"".into(),
                Some(p) => {
                    let found =
                        params.iter().position(|q| q == p).filter(|i| types[*i].as_ref().and_then(kind).is_some());
                    match (found, scope.path.iter().any(|q| q == p)) {
                        (Some(i), _) if *thread != 8 => format!("[\"a\",{i}]"),
                        (_, true) => format!("[\"p\",{}]", json_str(p)),
                        _ => {
                            let msg = format!("`limit … by {p}` of `{shown}`: `{p}` is not `me`, `ip`, or a parameter of it that is an id, a text, a number or a bool");
                            errs.push(Diag::new(l.pos, "H133", &msg).fix(fix));
                            "0".into()
                        }
                    }
                }
            };
            parts.push(format!("l:[{},{},{by}]", l.count, per.unwrap_or(60)));
        }
        // (A route that says only `cors=` has nothing at its door: `routes.rs` reads that.)
        if parts.is_empty() {
            continue;
        }
        out.guards.insert(name.clone(), format!("{{{}}}", parts.join(",")));
    }
    out
}

/// A `server fn` (or `server live fn`) with no `requires`, in a program where people sign
/// in: it answers anyone who reaches the back end. A warning for now; an error later.
pub fn unguarded(body: &Body, kit: u32) -> Vec<Diag> {
    let mut out = Vec::new();
    for it in &body.items {
        let Item::Func { name, thread: 3 | 4 | SERVER_OFF, requires: None, pos, .. } = it else { continue };
        if kit != 0 && pos.0 / crate::parse::FILE_LINES == kit {
            continue;
        }
        let msg = format!("`{name}` has no `requires`: anyone who reaches the back end may call it, signed in or not");
        let fix = "say who may: `requires signedIn` (or a rule: `requires admin`), `requires anyone` if it is meant to be open, or `requires peer` for a fn only other back ends call. This will be an error";
        out.push(Diag::new(*pos, "H134", &msg).fix(fix));
    }
    out
}

/// The warnings of `unguarded` as one line, for a build (`mote check` says each, with its fix).
pub fn unguarded_said(warnings: &[Diag]) -> Option<String> {
    let names: Vec<&str> = warnings.iter().filter(|d| d.id == "H134").filter_map(|d| d.msg.split('`').nth(1)).collect();
    if names.is_empty() {
        return None;
    }
    let n = names.len();
    let shown = if n <= 8 { names.join(", ") } else { format!("{}, and {} more", names[..8].join(", "), n - 8) };
    Some(format!(
        "mote: warning[H134]: {n} `server fn`{} with no `requires`, in a program where people sign in: {shown}. Anyone who reaches the back end may call {}. `mote check` says each and the fix; this will be an error",
        plural(n),
        if n == 1 { "it" } else { "them" }
    ))
}

// ---- A secret that would leave the back end

/// Whether the program has a fn, a state or a component of its own by this name: the
/// built-in of that name (`secret`) is then not what a call of it means.
pub fn own(body: &Body, name: &str) -> bool {
    body.items.iter().any(|it| match it {
        Item::Func { name: n, .. }
        | Item::State { name: n, .. }
        | Item::Derive { name: n, .. }
        | Item::Resource { name: n, .. }
        | Item::Component { name: n, .. } => n == name,
        _ => false,
    })
}

/// Whether an expression may hold what `secret("KEY")` gave: the call itself, a name it was
/// kept under, or text made from either. What a fn was handed and gave back is not it
/// (`crypto.hmac(key, body)` is a signature, not the key); a method of the value is
/// (`key.trim()`).
fn holds_secret(e: &Expr, kept: &[String]) -> bool {
    let h = |x: &Expr| holds_secret(x, kept);
    match e {
        Expr::Id(n, _) => kept.contains(n),
        Expr::Call(c, args) => match &**c {
            Expr::Id(n, _) => n == "secret" || (n == "String" && args.iter().any(h)),
            Expr::Member(o, _, _) => h(o),
            _ => false,
        },
        Expr::Tpl(ps) => ps.iter().any(|p| matches!(p, TplE::Code(c) if h(c))),
        Expr::Member(o, _, _) => h(o),
        Expr::Index(a, _) | Expr::Unary(_, a) | Expr::Spread(a) | Expr::Try(a) | Expr::Typed(a, _) => h(a),
        Expr::Bin(op, a, b) => !matches!(*op, "==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||") && (h(a) || h(b)),
        Expr::Else(a, b) => h(a) || h(b),
        Expr::Cond(_, a, b) => h(a) || h(b),
        Expr::Array(xs) => xs.iter().any(h),
        Expr::Object(fs) => fs.iter().any(|(_, v)| h(v)),
        _ => false,
    }
}

/// Where a `secret("KEY")` would leave the back end, as far as one fn shows it: returned by
/// a `server fn`, sent with `emit` or `emitTo`, written into a model's row, or said in
/// `fail`'s words. A best effort: the value is followed through the `let`s of the fn it
/// was read in, and not into the fns that fn calls.
pub fn secrets_leaving(body: &Body, schema: &Schema, errs: &mut Vec<Diag>) {
    if own(body, "secret") {
        return;
    }
    const FIX: &str = "use the secret where it was read (sign with it, send it to the service it is for) and give back what a page may know. A value a page may read is a setting: `env`. (This check follows a value inside one fn.)";
    fn stmts(
        ss: &[Stmt],
        kept: &mut Vec<String>,
        door: Option<&str>,
        schema: &Schema,
        errs: &mut Vec<Diag>,
        at: &mut Pos,
    ) {
        for s in ss {
            match s {
                Stmt::Let(n, e, pos) => {
                    *at = *pos;
                    look(e, kept, schema, errs, *at);
                    if holds_secret(e, kept) && !kept.contains(n) {
                        kept.push(n.clone());
                    }
                }
                Stmt::Assign(target, _, e, pos) => {
                    *at = *pos;
                    look(e, kept, schema, errs, *at);
                    if let (Expr::Id(n, _), true) = (target, holds_secret(e, kept)) {
                        if !kept.contains(n) {
                            kept.push(n.clone());
                        }
                    }
                }
                Stmt::Expr(e, pos) => {
                    *at = *pos;
                    look(e, kept, schema, errs, *at);
                }
                Stmt::If(c, a, b) => {
                    look(c, kept, schema, errs, *at);
                    stmts(a, kept, door, schema, errs, at);
                    if let Some(b) = b {
                        stmts(b, kept, door, schema, errs, at);
                    }
                }
                Stmt::For(_, e, b, _) | Stmt::While(e, b) => {
                    look(e, kept, schema, errs, *at);
                    stmts(b, kept, door, schema, errs, at);
                }
                Stmt::Atomic(b, _) => stmts(b, kept, door, schema, errs, at),
                Stmt::Return(Some(e)) => {
                    look(e, kept, schema, errs, *at);
                    if let (Some(name), true) = (door, holds_secret(e, kept)) {
                        let msg = format!("`{name}` returns what `secret(…)` gave: a `server fn` answers a page, and a secret never leaves the back end");
                        errs.push(Diag::new(*at, "H136", &msg).fix(FIX));
                    }
                }
                _ => {}
            }
        }
    }
    /// The calls inside `e` that send what they are given out of the back end.
    fn look(e: &Expr, kept: &[String], schema: &Schema, errs: &mut Vec<Diag>, at: Pos) {
        walk(e, &mut |x| {
            let Expr::Call(c, args) = x else { return };
            let out = match &**c {
                Expr::Id(n, _) if matches!(n.as_str(), "emit" | "emitTo") => Some(format!("`{n}` sends it to pages")),
                Expr::Id(n, _) if n == "fail" => Some("`fail`'s words are what the page is told".to_string()),
                Expr::Member(o, op, _) if crate::model::WRITES.contains(&op.as_str()) => {
                    let model = match &**o {
                        Expr::Id(m, _) => Some(m),
                        // (`Message.as(me).add(…)`.)
                        Expr::Call(inner, _) => match &**inner {
                            Expr::Member(m, word, _) if word == "as" => match &**m {
                                Expr::Id(m, _) => Some(m),
                                _ => None,
                            },
                            _ => None,
                        },
                        _ => None,
                    };
                    model
                        .filter(|m| schema.get(m).is_some())
                        .map(|m| format!("`{m}.{op}` keeps it in a row, which pages read"))
                }
                _ => None,
            };
            if let Some(why) = out {
                if args.iter().any(|a| holds_secret(a, kept)) {
                    let msg = format!("what `secret(…)` gave would leave the back end: {why}");
                    errs.push(Diag::new(at, "H136", &msg).fix(FIX));
                }
            }
        });
    }
    for it in &body.items {
        let Item::Func { name, body: ss, thread, pos, .. } = it else { continue };
        let mut kept = Vec::new();
        let mut at = *pos;
        let door = matches!(*thread, 3 | 4 | SERVER_OFF).then_some(name.as_str());
        stmts(ss, &mut kept, door, schema, errs, &mut at);
    }
}

// ---- Acting as someone

/// Whether a program calls `auth.as` anywhere: its pages then carry the banner.
pub fn acts(body: &Body) -> bool {
    let mut found = false;
    walk_body(body, &mut |e| found |= is_act(e));
    found
}

fn is_act(e: &Expr) -> bool {
    matches!(e, Expr::Call(c, _) if matches!(&**c, Expr::Member(o, m, _) if m == "as" && matches!(&**o, Expr::Id(n, _) if n == "auth")))
}

/// `auth.as` stands in a `server fn` that says who may call it: the fn's `requires` is the
/// check there is on who may act as whom, so one with none (or `anyone`) is refused.
pub fn acting_guarded(body: &Body, errs: &mut Vec<Diag>) {
    const FIX: &str = "call it in a `server fn` whose `requires` says who may: `rule support = exists(Staff, {who: me, support: true})`, then `server fn actAs(u: id): string requires support` with `return (auth.as(u)?).email` in it";
    for it in &body.items {
        let Item::Func { name, body: ss, thread, requires, pos, .. } = it else { continue };
        let mut found = false;
        walk_stmts(ss, &mut |e| found |= is_act(e));
        if !found {
            continue;
        }
        let msg = match (*thread, requires.as_deref()) {
            (3, Some("anyone")) => format!("`{name}` calls `auth.as` and says `requires anyone`: anyone could then act as anyone"),
            (3, Some("peer")) => format!("`{name}` calls `auth.as` and is for other back ends (`requires peer`): there is no session of a person's to act from"),
            (3, Some(_)) => continue,
            (3, None) => format!("`{name}` calls `auth.as` and has no `requires`: anyone could then act as anyone"),
            _ => "`auth.as` is called in a `server fn` that says who may, and this is not one".to_string(),
        };
        errs.push(Diag::new(*pos, "H137", &msg).fix(FIX));
    }
}

// ---- A rule whose answer is always the same

/// `a && b && c` as its parts (`op` is `&&` or `||`).
fn chain<'a>(e: &'a Expr, op: &str, out: &mut Vec<&'a Expr>) {
    match e {
        Expr::Bin(o, a, b) if *o == op => {
            chain(a, op, out);
            chain(b, op, out);
        }
        e => out.push(e),
    }
}

/// `kind == "a"` (or `"a" != kind`): the name as written, the value (to compare, and as
/// written), and whether it is `==`. A name is a field, `me`, a parameter, or a field of
/// one (`channel.owner`): one thing, which has one value.
fn pinned(e: &Expr) -> Option<(String, String, String, bool)> {
    let Expr::Bin(op @ ("==" | "!="), a, b) = e else { return None };
    fn named(x: &Expr) -> bool {
        match x {
            Expr::Id(..) => true,
            Expr::Member(o, _, _) => named(o),
            _ => false,
        }
    }
    let value = |x: &Expr| match x {
        // (`1` and `1.0` are one number.)
        Expr::Num(n) => n.parse::<f64>().ok().map(|n| n.to_string()),
        x => crate::model::literal(x),
    };
    let (name, lit) = match (named(a), named(b)) {
        (true, false) => (a, b),
        (false, true) => (b, a),
        _ => return None,
    };
    Some((crate::model::show(name), value(lit)?, crate::model::show(lit), *op == "=="))
}

/// What a rule's test always answers, and why, where that can be told from what it says of
/// one name alone: `kind == "a" && kind == "b"` (never), `kind != "a" || kind != "b"`
/// (always), `kind in []` (never), and those under `!`, `&&` and `||`. None: it depends.
fn fixed(e: &Expr) -> Option<(bool, String)> {
    match e {
        Expr::Unary("!", a) => fixed(a).map(|(yes, why)| (!yes, format!("it is `!` of a test where {why}"))),
        Expr::Bin("in", _, list) if matches!(&**list, Expr::Array(xs) if xs.is_empty()) => {
            Some((false, "nothing is in an empty list".into()))
        }
        Expr::Bin(op @ ("&&" | "||"), ..) => {
            // (Under `&&`: one part that never holds, or two that cannot hold together. Under
            // `||`, the same the other way round.)
            let all = *op == "&&";
            let mut parts = Vec::new();
            chain(e, op, &mut parts);
            let known: Vec<Option<(bool, String)>> = parts.iter().map(|p| fixed(p)).collect();
            if let Some((_, why)) = known.iter().flatten().find(|k| k.0 != all) {
                return Some((!all, why.clone()));
            }
            let pins: Vec<(String, String, String, bool)> = parts.iter().filter_map(|p| pinned(p)).collect();
            for (i, (name, value, shown, eq)) in pins.iter().enumerate() {
                for (other, value2, shown2, eq2) in &pins[i + 1..] {
                    if name != other {
                        continue;
                    }
                    // `k == a && k == b`, and `k != a || k != b`.
                    if *eq == all && *eq2 == all && value != value2 {
                        return Some((
                            !all,
                            if all {
                                format!("`{name}` cannot be both {shown} and {shown2}")
                            } else {
                                format!("`{name}` is always other than {shown} or other than {shown2}")
                            },
                        ));
                    }
                    // `k == a && k != a`, and `k == a || k != a`.
                    if eq != eq2 && value == value2 {
                        return Some((
                            !all,
                            if all {
                                format!("`{name}` cannot be {shown} and not be it")
                            } else {
                                format!("`{name}` is {shown} or it is not")
                            },
                        ));
                    }
                }
            }
            let first = known.first()?.clone()?;
            known.iter().all(|k| k.is_some()).then_some(first)
        }
        _ => None,
    }
}

/// A warning for each rule whose test is the same answer for everyone and every row (`H162`):
/// a model's line that can never pass is closed to the page without saying so, and one that
/// always passes is open. Only what `fixed` can tell; `mote check --access` looks further.
pub fn constant_rules(body: &Body, kit: u32) -> Vec<Diag> {
    let mut out = Vec::new();
    let mut say = |what: String, test: &Expr, pos: Pos| {
        if kit != 0 && pos.0 / crate::parse::FILE_LINES == kit {
            return;
        }
        let Some((yes, why)) = fixed(test) else { return };
        let (msg, fix) = if yes {
            (
                format!("{what} passes for anyone, whatever the row: {why}"),
                "write `anyone` if it is meant to be open; to refuse each value, join the tests with `&&`: `kind != \"a\" && kind != \"b\"`",
            )
        } else {
            (
                format!("{what} can never pass: {why}"),
                "to pass for either value write `kind in [\"a\", \"b\"]` (or `||`); to keep it closed to the page, leave the line out",
            )
        };
        out.push(Diag::new(pos, "H162", &msg).fix(fix));
    };
    for it in &body.items {
        match it {
            Item::Model(m) => {
                for r in &m.rules {
                    if let Some(test) = &r.cond {
                        say(format!("`{}`: the rule for `{}`", m.name, r.ops.join(", ")), test, r.pos);
                    }
                }
            }
            Item::Rule { name, body, pos, .. } => say(format!("the rule `{name}`"), body, *pos),
            _ => {}
        }
    }
    out
}

/// Every warning of a build, a line for each kind that has any: what `mote build` and
/// `mote dev` say (`mote check` says each one, with where and the fix).
pub fn warned(warnings: &[Diag]) -> Vec<String> {
    let mut out: Vec<String> = unguarded_said(warnings).into_iter().collect();
    let waits = warnings.iter().filter(|d| d.id == "H144").count();
    if waits > 0 {
        out.push(format!(
            "mote: warning[H144]: {waits} place{} inside `atomic` where something waits that is not the data. `mote check` says each and the fix",
            plural(waits)
        ));
    }
    let fixed = warnings.iter().filter(|d| d.id == "H162").count();
    if fixed > 0 {
        out.push(format!(
            "mote: warning[H162]: {fixed} rule{} whose answer is the same for everyone (never, or always). `mote check` says each and the fix",
            plural(fixed)
        ));
    }
    out
}
