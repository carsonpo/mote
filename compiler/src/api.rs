//! A back end described for the outside: `dist/server/api.json`, and what is made from it.
//!
//! `mote build` writes `api.json` whenever there is a back end: its calls (name, parameters,
//! return type, who may call), the calls it makes to other back ends (`extern server fn`), its
//! models and what a page may do with each, its shapes, events, routes, and the settings it
//! reads. `mote build --api` also writes `openapi.json` (OpenAPI 3.1) and `client.ts` (a typed
//! client), both made from `api.json` and from nothing else. `mote check --against` reads
//! another program's `api.json` and says where this one's `extern server fn`s differ from it.
//!
//! The format is documented in docs/back-end.md, "Describing the back end". Types are written
//! as `types::api_type` writes them.

use crate::ast::{Body, Expr, Item, Stmt};
use crate::types::Door;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

/// A JSON value. An object keeps its keys in the order given: what is written is the same
/// from one build to the next.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

/// A text as JSON writes one. (Not `diag::json_str`, which writes `<` in a way only JavaScript reads.)
fn json_str(text: &str) -> String {
    let mut o = String::with_capacity(text.len() + 2);
    o.push('"');
    for c in text.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn s(text: &str) -> Json {
    Json::Str(text.to_string())
}

fn obj(fields: Vec<(&str, Json)>) -> Json {
    Json::Obj(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

impl Json {
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Json::Obj(fs) => fs.iter().find(|f| f.0 == key).map(|f| &f.1).unwrap_or(&Json::Null),
            _ => &Json::Null,
        }
    }
    pub fn str(&self) -> &str {
        match self {
            Json::Str(s) => s,
            _ => "",
        }
    }
    pub fn arr(&self) -> &[Json] {
        match self {
            Json::Arr(a) => a,
            _ => &[],
        }
    }
    pub fn fields(&self) -> &[(String, Json)] {
        match self {
            Json::Obj(fs) => fs,
            _ => &[],
        }
    }
    pub fn compact(&self) -> String {
        match self {
            Json::Null => "null".into(),
            Json::Bool(b) => b.to_string(),
            Json::Num(n) => n.clone(),
            Json::Str(s) => json_str(s),
            Json::Arr(a) => format!("[{}]", a.iter().map(|v| v.compact()).collect::<Vec<_>>().join(", ")),
            Json::Obj(fs) => {
                let all: Vec<String> = fs.iter().map(|(k, v)| format!("{}: {}", json_str(k), v.compact())).collect();
                format!("{{{}}}", all.join(", "))
            }
        }
    }
    /// Over lines, two spaces a level; a value that fits in a line is written on one.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(0, &mut out);
        out.push('\n');
        out
    }
    fn write(&self, depth: usize, out: &mut String) {
        let flat = self.compact();
        let empty = matches!(self, Json::Arr(a) if a.is_empty()) || matches!(self, Json::Obj(o) if o.is_empty());
        if depth > 0 && (flat.len() + depth * 2 <= 100 || empty) || !matches!(self, Json::Arr(_) | Json::Obj(_)) {
            out.push_str(&flat);
            return;
        }
        let pad = "  ".repeat(depth + 1);
        match self {
            Json::Arr(a) => {
                out.push_str("[\n");
                for (i, v) in a.iter().enumerate() {
                    out.push_str(&pad);
                    v.write(depth + 1, out);
                    out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(depth));
                out.push(']');
            }
            Json::Obj(fs) => {
                out.push_str("{\n");
                for (i, (k, v)) in fs.iter().enumerate() {
                    out.push_str(&format!("{pad}{}: ", json_str(k)));
                    v.write(depth + 1, out);
                    out.push_str(if i + 1 < fs.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(depth));
                out.push('}');
            }
            _ => {}
        }
    }
}

/// Reads JSON. (What is read is a file a build wrote, or one a person points `--against` at:
/// what is wrong with it is said with where.)
pub fn parse(text: &str) -> Result<Json, String> {
    struct P<'a> {
        b: &'a [u8],
        i: usize,
    }
    impl P<'_> {
        fn ws(&mut self) {
            while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
        }
        fn fail<T>(&self, what: &str) -> Result<T, String> {
            Err(format!("{what} at byte {}", self.i))
        }
        fn value(&mut self, depth: u32) -> Result<Json, String> {
            self.ws();
            if depth > 200 {
                return self.fail("too deep");
            }
            match self.b.get(self.i) {
                Some(b'{') => {
                    self.i += 1;
                    let mut fs = Vec::new();
                    loop {
                        self.ws();
                        if self.b.get(self.i) == Some(&b'}') {
                            self.i += 1;
                            return Ok(Json::Obj(fs));
                        }
                        if !fs.is_empty() {
                            if self.b.get(self.i) != Some(&b',') {
                                return self.fail("expected `,` or `}`");
                            }
                            self.i += 1;
                            self.ws();
                        }
                        let Json::Str(k) = self.string()? else { unreachable!() };
                        self.ws();
                        if self.b.get(self.i) != Some(&b':') {
                            return self.fail("expected `:`");
                        }
                        self.i += 1;
                        fs.push((k, self.value(depth + 1)?));
                    }
                }
                Some(b'[') => {
                    self.i += 1;
                    let mut all = Vec::new();
                    loop {
                        self.ws();
                        if self.b.get(self.i) == Some(&b']') {
                            self.i += 1;
                            return Ok(Json::Arr(all));
                        }
                        if !all.is_empty() {
                            if self.b.get(self.i) != Some(&b',') {
                                return self.fail("expected `,` or `]`");
                            }
                            self.i += 1;
                        }
                        all.push(self.value(depth + 1)?);
                    }
                }
                Some(b'"') => self.string(),
                Some(c) if c.is_ascii_digit() || *c == b'-' => {
                    let from = self.i;
                    while self.i < self.b.len()
                        && matches!(self.b[self.i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                    {
                        self.i += 1;
                    }
                    Ok(Json::Num(String::from_utf8_lossy(&self.b[from..self.i]).into_owned()))
                }
                _ => {
                    for (word, v) in [("null", Json::Null), ("true", Json::Bool(true)), ("false", Json::Bool(false))] {
                        if self.b[self.i.min(self.b.len())..].starts_with(word.as_bytes()) {
                            self.i += word.len();
                            return Ok(v);
                        }
                    }
                    self.fail("expected a value")
                }
            }
        }
        fn string(&mut self) -> Result<Json, String> {
            if self.b.get(self.i) != Some(&b'"') {
                return self.fail("expected a text in quotes");
            }
            self.i += 1;
            let mut out: Vec<u8> = Vec::new();
            loop {
                match self.b.get(self.i) {
                    None => return self.fail("a text is not closed"),
                    Some(b'"') => {
                        self.i += 1;
                        return Ok(Json::Str(String::from_utf8_lossy(&out).into_owned()));
                    }
                    Some(b'\\') => {
                        self.i += 1;
                        let c = *self.b.get(self.i).unwrap_or(&b'"');
                        self.i += 1;
                        match c {
                            b'n' => out.push(b'\n'),
                            b't' => out.push(b'\t'),
                            b'r' => out.push(b'\r'),
                            b'b' => out.push(8),
                            b'f' => out.push(12),
                            b'u' => {
                                let hex = self.b.get(self.i..self.i + 4).unwrap_or(b"fffd");
                                let n = u32::from_str_radix(&String::from_utf8_lossy(hex), 16).unwrap_or(0xfffd);
                                self.i += 4;
                                let mut buf = [0u8; 4];
                                // (A half of a pair stands as the mark for what cannot be read: nothing a build writes has one.)
                                out.extend(char::from_u32(n).unwrap_or('\u{fffd}').encode_utf8(&mut buf).as_bytes());
                            }
                            c => out.push(c),
                        }
                    }
                    Some(c) => {
                        out.push(*c);
                        self.i += 1;
                    }
                }
            }
        }
    }
    let mut p = P { b: text.as_bytes(), i: 0 };
    let v = p.value(0)?;
    p.ws();
    if p.i < p.b.len() {
        return p.fail("something follows the value");
    }
    Ok(v)
}

/// A type the checker wrote (`types::api_type`), as a value.
fn ty(text: &str) -> Json {
    parse(text).unwrap_or(Json::Str("json".into()))
}

/// The comment lines right above a declaration, as one line of words: what it is for.
pub(crate) fn doc(sources: &[PathBuf], texts: &mut HashMap<usize, Vec<String>>, pos: (u32, u32)) -> Option<String> {
    let file = (pos.0 / crate::parse::FILE_LINES) as usize;
    let line = (pos.0 % crate::parse::FILE_LINES) as usize;
    let lines = texts.entry(file).or_insert_with(|| {
        let text = sources.get(file).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        text.lines().map(|l| l.to_string()).collect()
    });
    let mut said: Vec<&str> = Vec::new();
    let mut at = line.checked_sub(1)?;
    while at > 0 {
        let Some(words) = lines.get(at - 1).and_then(|l| l.trim().strip_prefix("//")) else { break };
        said.push(words.trim());
        at -= 1;
    }
    said.reverse();
    let all = said.join(" ").trim().to_string();
    // (A comment in brackets is an aside to whoever reads the source, not what the thing is for.)
    (!all.is_empty() && !all.starts_with('(')).then_some(all)
}

/// The `let at$ = …` or `let timeout$ = …` of an `extern server fn`'s body.
pub fn extern_part<'a>(body: &'a [Stmt], which: &str) -> Option<&'a Expr> {
    body.iter().find_map(|st| match st {
        Stmt::Let(n, Expr::Typed(e, _), _) if n == which => Some(&**e),
        _ => None,
    })
}

/// `api.json`: the program's back end, described. `kit` is the source that holds the built-in
/// components (what is declared there is not the program's); `needs` every fn the back end
/// holds; `build` what names this build.
pub fn describe(
    body: &Body,
    schema: &crate::model::Schema,
    door: &Door,
    kit: u32,
    sources: &[PathBuf],
    needs: &HashSet<String>,
    build: &str,
) -> String {
    let own = |pos: &(u32, u32)| kit == 0 || pos.0 / crate::parse::FILE_LINES != kit;
    let mut texts = HashMap::new();
    let params = |names: &[String], types: &[String], skip: Option<&String>| {
        Json::Arr(
            names
                .iter()
                .zip(types)
                .filter(|(n, _)| Some(*n) != skip)
                .map(|(n, t)| obj(vec![("name", s(n)), ("type", ty(t))]))
                .collect(),
        )
    };
    let (mut calls, mut externs, mut routes) = (Vec::new(), Vec::new(), Vec::new());
    let mut events: std::collections::BTreeMap<String, Json> =
        door.api_events.iter().map(|(n, t)| (n.clone(), ty(t))).collect();
    // (What the rules read is a setting too: `setting("KEY")`.)
    let mut env: BTreeSet<String> = crate::guard::settings_read(body).into_iter().map(|(k, _)| k).collect();
    let mut secrets = BTreeSet::new();
    for it in &body.items {
        let Item::Func { name, params: ps, body: stmts, thread, requires, every, guard, pos, .. } = it else {
            continue;
        };
        // (`limit 5 per minute by ip`, where one is written: how many, in how long, and by what.)
        let limit = guard.as_ref().and_then(|g| g.limit.as_ref()).map(|l| {
            obj(vec![
                ("count", Json::Num(l.count.to_string())),
                ("per", s(&l.per)),
                ("by", l.by.as_ref().map(|b| s(b)).unwrap_or(Json::Null)),
            ])
        });
        if needs.contains(name) {
            crate::ast::walk_stmts(stmts, &mut |e| {
                if let Expr::Call(c, args) = e {
                    match (&**c, args.as_slice()) {
                        (Expr::Id(f, _), [Expr::Str(key)] | [Expr::Str(key), Expr::Str(_)])
                            if f == "env" || (f == "secret" && args.len() == 2) =>
                        {
                            env.insert(key.clone());
                        }
                        (Expr::Id(f, _), [Expr::Str(key)]) if f == "secret" && !crate::guard::own(body, "secret") => {
                            secrets.insert(key.clone());
                        }
                        (Expr::Id(f, _), [Expr::Str(ev), ..]) if f == "emit" => {
                            events.entry(ev.clone()).or_insert(s("json"));
                        }
                        (Expr::Id(f, _), [_, Expr::Str(ev), ..]) if f == "emitTo" => {
                            events.entry(ev.clone()).or_insert(s("json"));
                        }
                        _ => {}
                    }
                }
            });
        }
        let said = doc(sources, &mut texts, *pos);
        let with_doc = |mut fields: Vec<(&str, Json)>| {
            if let Some(d) = &said {
                fields.push(("doc", s(d)));
            }
            obj(fields)
        };
        match *thread {
            3 | 4 | crate::ast::SERVER_OFF => {
                let Some((types, ret)) = door.api.get(name) else { continue };
                let mut fields = vec![
                    ("name", s(name)),
                    ("live", Json::Bool(*thread == 4)),
                    ("requires", requires.as_ref().map(|r| s(r)).unwrap_or(Json::Null)),
                ];
                if let Some(l) = limit {
                    fields.push(("limit", l));
                }
                fields.push(("params", params(ps, types, None)));
                fields.push(("returns", ty(ret)));
                calls.push(with_doc(fields));
            }
            10 => {
                let Some((types, ret)) = door.api.get(name) else { continue };
                let at = extern_part(stmts, "at$");
                // (An address that is one of its parameters is the caller's to give, and is not sent.)
                let given = match at {
                    Some(Expr::Id(n, _)) if ps.contains(n) => Some(n),
                    _ => None,
                };
                let mut ms = Json::Num("30000".into());
                if let Some(e) = extern_part(stmts, "timeout$") {
                    ms = match e {
                        Expr::Num(n) => Json::Num(n.clone()),
                        e => s(&crate::model::show(e)),
                    };
                }
                externs.push(with_doc(vec![
                    ("name", s(name)),
                    ("at", at.map(|e| s(&crate::model::show(e))).unwrap_or(Json::Null)),
                    ("as", requires.as_ref().map(|r| s(r)).unwrap_or(Json::Null)),
                    ("timeout", ms),
                    ("params", params(ps, types, given)),
                    ("returns", ty(ret)),
                ]));
            }
            8 => {
                let (method, path) = crate::routes::of(name, every);
                let mut fields = vec![
                    ("method", s(&method)),
                    ("path", s(&path)),
                    ("requires", requires.as_ref().map(|r| s(r)).unwrap_or(Json::Null)),
                ];
                if let Some(l) = limit {
                    fields.push(("limit", l));
                }
                routes.push(with_doc(fields));
            }
            _ => {}
        }
    }
    let record_fields = |t: &Json| -> Vec<(String, Json)> { t.get("record").fields().to_vec() };
    let mut shapes = Vec::new();
    for it in &body.items {
        if let Item::Shape { name, pos, .. } = it {
            let Some(t) = door.api_shapes.get(name).filter(|_| own(pos)) else { continue };
            let fields: Vec<Json> =
                record_fields(&ty(t)).into_iter().map(|(k, t)| obj(vec![("name", s(&k)), ("type", t)])).collect();
            shapes.push(obj(vec![("name", s(name)), ("fields", Json::Arr(fields))]));
        }
    }
    let mut models = Vec::new();
    for m in schema.models.iter().filter(|m| !m.local) {
        let Some(t) = door.api_shapes.get(&m.name) else { continue };
        let fields: Vec<Json> = record_fields(&ty(t))
            .into_iter()
            .map(|(k, t)| {
                let mut all = vec![("name", s(&k)), ("type", t)];
                // (What a page is never given, and what only the person it names is.)
                if m.field(&k).is_some_and(|f| f.hidden) {
                    all.push(("hidden", Json::Bool(true)));
                }
                if m.field(&k).is_some_and(|f| f.private) {
                    all.push(("private", Json::Bool(true)));
                }
                obj(all)
            })
            .collect();
        let open: Vec<(String, Json)> = ["read", "add", "change", "remove"]
            .into_iter()
            // (`readonly Name`: this program has no write of it for a page to ask for.)
            .filter(|op| !m.readonly || *op == "read")
            .filter_map(|op| m.rules.get(op).map(|(_, text)| (op.to_string(), s(text))))
            .collect();
        let mut all = vec![("name", s(&m.name)), ("key", s(&m.key)), ("fields", Json::Arr(fields))];
        if m.readonly {
            all.push(("readonly", Json::Bool(true)));
        }
        all.push(("page", Json::Obj(open)));
        models.push(obj(all));
    }
    let events: Vec<Json> = events.into_iter().map(|(n, t)| obj(vec![("name", s(&n)), ("payload", t)])).collect();
    // The `rule`s, as declared: a `requires` and a model's line name them.
    let rules: Vec<Json> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Rule { name, params: ps, types, body, pos } if own(pos) => Some(obj(vec![
                ("name", s(name)),
                (
                    "params",
                    Json::Arr(
                        ps.iter()
                            .zip(types)
                            .map(|(n, t)| {
                                let said = match t {
                                    Some(crate::ast::Ty::Name(t, _)) => t.as_str(),
                                    _ => "json",
                                };
                                obj(vec![("name", s(n)), ("type", s(said))])
                            })
                            .collect(),
                    ),
                ),
                ("test", s(&crate::model::show(body))),
            ])),
            _ => None,
        })
        .collect();
    let mut all = vec![
        ("mote", s(env!("CARGO_PKG_VERSION"))),
        ("build", s(build)),
        ("calls", Json::Arr(calls)),
        ("externs", Json::Arr(externs)),
        ("models", Json::Arr(models)),
        ("shapes", Json::Arr(shapes)),
        ("events", Json::Arr(events)),
        ("routes", Json::Arr(routes)),
        ("rules", Json::Arr(rules)),
        ("env", Json::Arr(env.iter().map(|k| s(k)).collect())),
        ("secrets", Json::Arr(secrets.iter().map(|k| s(k)).collect())),
    ];
    // Whether what people do in the program is gathered (`app … usage=`): said only where it is,
    // so that a program with none is described as it always was. (The door a page sends it
    // through, `usage.send`, is the runtime's own, and is not among the calls.)
    match crate::usage::of(body).0.mode {
        1 => all.push(("usage", s("on"))),
        2 => all.push(("usage", s("signed in"))),
        _ => {}
    }
    obj(all).pretty()
}

// ---- `mote check --against`

/// Every shape of a description by name: its `shapes`, and its models' rows.
fn shape_table(api: &Json) -> HashMap<String, Json> {
    let mut out = HashMap::new();
    for group in ["shapes", "models"] {
        for sh in api.get(group).arr() {
            let fields: Vec<(String, Json)> = sh
                .get("fields")
                .arr()
                .iter()
                .map(|f| (f.get("name").str().to_string(), f.get("type").clone()))
                .collect();
            out.insert(sh.get("name").str().to_string(), Json::Obj(vec![("record".into(), Json::Obj(fields))]));
        }
    }
    out
}

/// A type with its shapes written out and each record's fields in the order of their names:
/// two that are the same on the wire read the same, whatever each program calls its shapes.
fn spelled(t: &Json, shapes: &HashMap<String, Json>, inside: &mut Vec<String>) -> String {
    match t {
        Json::Str(name) => name.clone(),
        Json::Obj(fs) if fs.len() == 1 => {
            let (kind, of) = &fs[0];
            match kind.as_str() {
                "list" => format!("{}[]", spelled(of, shapes, inside)),
                "optional" => {
                    let inner = spelled(of, shapes, inside);
                    if inner.ends_with('?') {
                        inner
                    } else {
                        format!("{inner}?")
                    }
                }
                "record" => {
                    let mut all: Vec<String> =
                        of.fields().iter().map(|(k, t)| format!("{k}: {}", spelled(t, shapes, inside))).collect();
                    all.sort();
                    format!("{{{}}}", all.join(", "))
                }
                "shape" => {
                    let name = of.str().to_string();
                    // (A shape that holds itself is written once, and named where it comes round.)
                    match shapes.get(&name) {
                        Some(rec) if !inside.contains(&name) => {
                            inside.push(name);
                            let out = spelled(rec, shapes, inside);
                            inside.pop();
                            out
                        }
                        _ => name,
                    }
                }
                _ => "json".into(),
            }
        }
        _ => "json".into(),
    }
}

/// A type as a program writes it: `Kitchen[]`, `{id: string, at: number}?`.
fn written(t: &Json) -> String {
    match t {
        Json::Str(name) => name.clone(),
        Json::Obj(fs) if fs.len() == 1 => {
            let (kind, of) = &fs[0];
            match kind.as_str() {
                "list" => format!("{}[]", written(of)),
                "optional" => format!("{}?", written(of)),
                "record" => {
                    let all: Vec<String> = of.fields().iter().map(|(k, t)| format!("{k}: {}", written(t))).collect();
                    format!("{{{}}}", all.join(", "))
                }
                _ => of.str().to_string(),
            }
        }
        _ => "json".into(),
    }
}

/// Where this program's `extern server fn`s differ from the back end that `theirs` describes:
/// a line for each that is not there, takes other parameters, gives something else, or is
/// open to pages. Nothing when they agree.
pub fn against(mine: &Json, all: &[Json]) -> Vec<String> {
    let ours = shape_table(mine);
    let mut out = Vec::new();
    for ext in mine.get("externs").arr() {
        let name = ext.get("name").str();
        // (With several back ends given, the one that has a fn of this name; a `requires peer` one first.)
        let has = |api: &&Json, peer: bool| {
            let found = api.get("calls").arr().iter().find(|c| c.get("name").str() == name);
            found.is_some_and(|c| !peer || c.get("requires").str() == "peer")
        };
        let theirs = all.iter().find(|a| has(a, true)).or_else(|| all.iter().find(|a| has(a, false)));
        let Some(theirs) = theirs else {
            let near: Vec<&str> = all
                .iter()
                .flat_map(|a| a.get("calls").arr())
                .filter(|c| c.get("requires").str() == "peer")
                .map(|c| c.get("name").str())
                .collect();
            let there = if near.is_empty() {
                "it has no `requires peer` fn at all".to_string()
            } else {
                format!("its `requires peer` fns are: {}", near.join(", "))
            };
            out.push(format!("`{name}`: the other back end has no `server fn {name}` ({there})"));
            continue;
        };
        let others = shape_table(theirs);
        let Some(call) = theirs.get("calls").arr().iter().find(|c| c.get("name").str() == name) else { continue };
        let sig = |c: &Json| {
            let ps: Vec<String> = c
                .get("params")
                .arr()
                .iter()
                .map(|p| format!("{}: {}", p.get("name").str(), written(p.get("type"))))
                .collect();
            format!("({}): {}", ps.join(", "), written(c.get("returns")))
        };
        let (here, there) = (ext.get("params").arr(), call.get("params").arr());
        let mut wrong = Vec::new();
        if here.len() != there.len() {
            wrong.push(format!("it takes {} there, and {} here", count(there.len()), count(here.len())));
        } else {
            for (i, (a, b)) in here.iter().zip(there).enumerate() {
                let (x, y) =
                    (spelled(a.get("type"), &ours, &mut Vec::new()), spelled(b.get("type"), &others, &mut Vec::new()));
                if x != y {
                    wrong.push(format!(
                        "parameter {} (`{}`) is `{}` there, and `{}` here{}",
                        i + 1,
                        b.get("name").str(),
                        written(b.get("type")),
                        written(a.get("type")),
                        differ(&x, &y)
                    ));
                }
            }
        }
        let (x, y) = (
            spelled(ext.get("returns"), &ours, &mut Vec::new()),
            spelled(call.get("returns"), &others, &mut Vec::new()),
        );
        if x != y {
            wrong.push(format!(
                "it returns `{}` there, and `{}` here{}",
                written(call.get("returns")),
                written(ext.get("returns")),
                differ(&x, &y)
            ));
        }
        if !wrong.is_empty() {
            out.push(format!(
                "`{name}`: {}. There: `server fn {name}{}`; here: `extern server fn {name}{}`",
                wrong.join("; "),
                sig(call),
                sig(ext)
            ));
        }
        if call.get("requires").str() != "peer" {
            let rule = match call.get("requires").str() {
                "" => "anyone, any page included, may call it".to_string(),
                r => format!("it says `requires {r}`, so pages call it"),
            };
            out.push(format!("`{name}`: the other back end does not mark it `requires peer`: {rule}, and the call from here is not checked to be a back end's"));
        }
    }
    out
}

fn count(n: usize) -> String {
    format!("{n} parameter{}", if n == 1 { "" } else { "s" })
}

/// When two types are written alike and are not (two shapes of one name), what each is.
fn differ(here: &str, there: &str) -> String {
    format!(" (written out: `{there}` there, `{here}` here)")
}

// ---- openapi.json

/// A type as a JSON Schema.
fn schema_of(t: &Json) -> Json {
    match t {
        Json::Str(name) => match name.as_str() {
            "string" => obj(vec![("type", s("string"))]),
            "number" => obj(vec![("type", s("number"))]),
            "bool" => obj(vec![("type", s("boolean"))]),
            "none" => obj(vec![("type", s("null"))]),
            "bytes" => obj(vec![
                ("type", s("string")),
                ("format", s("binary")),
                ("description", s("bytes: a call that carries any is sent as one application/x-mote-bytes body")),
            ]),
            _ => obj(vec![]),
        },
        Json::Obj(fs) if fs.len() == 1 => {
            let (kind, of) = &fs[0];
            match kind.as_str() {
                "list" => obj(vec![("type", s("array")), ("items", schema_of(of))]),
                "optional" => obj(vec![("anyOf", Json::Arr(vec![schema_of(of), obj(vec![("type", s("null"))])]))]),
                "record" => record_schema(of.fields()),
                "shape" => obj(vec![("$ref", s(&format!("#/components/schemas/{}", of.str())))]),
                _ => obj(vec![]),
            }
        }
        _ => obj(vec![]),
    }
}

fn optional(t: &Json) -> bool {
    matches!(t, Json::Obj(fs) if fs.len() == 1 && fs[0].0 == "optional") || t.str() == "json" || t.str() == "none"
}

fn record_schema(fields: &[(String, Json)]) -> Json {
    let props: Vec<(String, Json)> = fields.iter().map(|(k, t)| (k.clone(), schema_of(t))).collect();
    let required: Vec<Json> = fields.iter().filter(|(_, t)| !optional(t)).map(|(k, _)| s(k)).collect();
    let mut all = vec![("type", s("object")), ("properties", Json::Obj(props))];
    if !required.is_empty() {
        all.push(("required", Json::Arr(required)));
    }
    obj(all)
}

/// `openapi.json` (OpenAPI 3.1), from `api.json`: each call a `POST /rpc/<name>` whose body is
/// the list of its arguments; each route; the shapes and models' rows as schemas.
pub fn openapi(api: &Json) -> String {
    let json_body =
        |schema: Json| obj(vec![("content", obj(vec![("application/json", obj(vec![("schema", schema)]))]))]);
    let failure = |what: &str| {
        let mut r = json_body(obj(vec![("$ref", s("#/components/schemas/Failure"))]));
        if let Json::Obj(fs) = &mut r {
            fs.insert(0, ("description".into(), s(what)));
        }
        r
    };
    let mut paths: Vec<(String, Json)> = Vec::new();
    for call in api.get("calls").arr() {
        let ps = call.get("params").arr();
        let items: Vec<Json> = ps
            .iter()
            .map(|p| {
                let mut sch = schema_of(p.get("type"));
                if let Json::Obj(fs) = &mut sch {
                    fs.insert(0, ("title".into(), s(p.get("name").str())));
                }
                sch
            })
            .collect();
        // (An argument left out is none: the ones at the end that may be none need not be sent.)
        let needed = ps.iter().rposition(|p| !optional(p.get("type"))).map(|i| i + 1).unwrap_or(0);
        let mut body = vec![("type", s("array"))];
        if !items.is_empty() {
            body.push(("prefixItems", Json::Arr(items)));
        }
        body.push(("items", Json::Bool(false)));
        body.push(("minItems", Json::Num(needed.to_string())));
        body.push(("maxItems", Json::Num(ps.len().to_string())));
        let mut request = json_body(obj(body));
        if let Json::Obj(fs) = &mut request {
            fs.insert(0, ("required".into(), Json::Bool(true)));
        }
        let ok = obj(vec![("type", s("object")), ("properties", obj(vec![("v", schema_of(call.get("returns")))]))]);
        let mut ok = json_body(ok);
        if let Json::Obj(fs) = &mut ok {
            fs.insert(0, ("description".into(), s("what it gave, as `v`")));
        }
        let mut responses = vec![("200", ok), ("400", failure("the arguments are not what it takes"))];
        let rule = call.get("requires").str();
        if !matches!(rule, "" | "anyone" | "peer") {
            responses.push(("401", failure("nobody is signed in")));
        }
        if !matches!(rule, "" | "anyone" | "peer" | "signedIn") {
            responses.push(("403", failure("the rule it requires says no")));
        }
        if !matches!(call.get("limit"), Json::Null) {
            responses.push(("429", failure("called too often: `retry-after` says when to come back")));
        }
        if rule == "peer" {
            responses.push(("404", failure("not signed by a back end that holds the secret")));
        }
        responses.push(("422", failure("the program refused, in its own words")));
        responses.push(("500", failure("it could not be done")));
        let mut op = vec![("operationId", s(call.get("name").str()))];
        if !call.get("doc").str().is_empty() {
            op.push(("description", s(call.get("doc").str())));
        }
        match rule {
            "peer" => op.push(("security", Json::Arr(vec![obj(vec![("peer", Json::Arr(vec![]))])]))),
            "" | "anyone" => {}
            // (`signedIn`, or a rule: both are asked of the session.)
            _ => op.push(("security", Json::Arr(vec![obj(vec![("session", Json::Arr(vec![]))])]))),
        }
        op.push(("requestBody", request));
        op.push(("responses", obj(responses)));
        paths.push((format!("/rpc/{}", call.get("name").str()), obj(vec![("post", obj(op))])));
    }
    // The program's own addresses: what each takes and gives is the program's business.
    let mut routed: Vec<(String, Vec<(String, Json)>)> = Vec::new();
    for route in api.get("routes").arr() {
        let path: Vec<String> = route
            .get("path")
            .str()
            .split('/')
            .map(|part| part.strip_prefix(':').map(|n| format!("{{{n}}}")).unwrap_or(part.to_string()))
            .collect();
        let names: Vec<Json> = crate::routes::params(route.get("path").str())
            .iter()
            .map(|n| {
                obj(vec![
                    ("name", s(n)),
                    ("in", s("path")),
                    ("required", Json::Bool(true)),
                    ("schema", obj(vec![("type", s("string"))])),
                ])
            })
            .collect();
        let mut op = Vec::new();
        if !route.get("doc").str().is_empty() {
            op.push(("description", s(route.get("doc").str())));
        }
        if !names.is_empty() {
            op.push(("parameters", Json::Arr(names)));
        }
        if !matches!(route.get("requires").str(), "" | "anyone") {
            op.push(("security", Json::Arr(vec![obj(vec![("session", Json::Arr(vec![]))])])));
        }
        op.push(("responses", obj(vec![("default", obj(vec![("description", s("what the route answers"))]))])));
        let path = path.join("/");
        let method = route.get("method").str().to_lowercase();
        match routed.iter_mut().find(|r| r.0 == path) {
            Some(r) => r.1.push((method, obj(op))),
            None => routed.push((path, vec![(method, obj(op))])),
        }
    }
    paths.extend(routed.into_iter().map(|(p, ops)| (p, Json::Obj(ops))));
    let mut schemas: Vec<(String, Json)> = Vec::new();
    for group in ["shapes", "models"] {
        for sh in api.get(group).arr() {
            let fields: Vec<(String, Json)> = sh
                .get("fields")
                .arr()
                .iter()
                .map(|f| (f.get("name").str().to_string(), f.get("type").clone()))
                .collect();
            schemas.push((sh.get("name").str().to_string(), record_schema(&fields)));
        }
    }
    schemas.push((
        "Failure".into(),
        obj(vec![
            ("type", s("object")),
            ("properties", obj(vec![("e", obj(vec![("type", s("string")), ("description", s("why"))]))])),
            ("required", Json::Arr(vec![s("e")])),
        ]),
    ));
    let security = obj(vec![
        (
            "session",
            obj(vec![
                ("type", s("apiKey")),
                ("in", s("cookie")),
                ("name", s("mote_sid")),
                ("description", s("the session's cookie, set by POST /rpc/auth.signIn and /rpc/auth.signUp")),
            ]),
        ),
        (
            "peer",
            obj(vec![
                ("type", s("apiKey")),
                ("in", s("header")),
                ("name", s("x-mote-peer")),
                ("description", s("a back end's signature of the request under the shared secret (MOTE_PEER_SECRET): v1;t=<ms>;n=<nonce>;u=<who>;s=<HMAC-SHA256, hex>")),
            ]),
        ),
    ]);
    obj(vec![
        ("openapi", s("3.1.0")),
        ("info", obj(vec![("title", s("A Mote back end")), ("version", s(api.get("build").str()))])),
        ("paths", Json::Obj(paths)),
        ("components", obj(vec![("schemas", Json::Obj(schemas)), ("securitySchemes", security)])),
    ])
    .pretty()
}

// ---- client.ts

/// A type as TypeScript.
fn ts(t: &Json) -> String {
    match t {
        Json::Str(name) => match name.as_str() {
            "string" => "string".into(),
            "number" => "number".into(),
            "bool" => "boolean".into(),
            "none" => "null".into(),
            "bytes" => "Uint8Array".into(),
            _ => "Json".into(),
        },
        Json::Obj(fs) if fs.len() == 1 => {
            let (kind, of) = &fs[0];
            match kind.as_str() {
                "list" => {
                    let inner = ts(of);
                    if inner.contains(' ') {
                        format!("({inner})[]")
                    } else {
                        format!("{inner}[]")
                    }
                }
                "optional" => format!("{} | null", ts(of)),
                "record" => ts_record(of.fields()),
                "shape" => of.str().to_string(),
                _ => "Json".into(),
            }
        }
        _ => "Json".into(),
    }
}

fn ts_record(fields: &[(String, Json)]) -> String {
    let all: Vec<String> = fields
        .iter()
        .map(|(k, t)| {
            let key = if k.chars().all(|c| c.is_alphanumeric() || c == '_') { k.clone() } else { json_str(k) };
            format!("{key}{}: {}", if optional(t) { "?" } else { "" }, ts(t))
        })
        .collect();
    format!("{{ {} }}", all.join("; "))
}

/// `client.ts`, from `api.json`: one typed async function per call a page may make, over
/// `fetch`, with nothing else needed.
pub fn client_ts(api: &Json) -> String {
    let mut o = String::from(CLIENT_HEAD);
    for group in ["shapes", "models"] {
        for sh in api.get(group).arr() {
            let fields: Vec<(String, Json)> = sh
                .get("fields")
                .arr()
                .iter()
                .map(|f| (f.get("name").str().to_string(), f.get("type").clone()))
                .collect();
            o.push_str(&format!("export type {} = {};\n", sh.get("name").str(), ts_record(&fields)));
        }
    }
    o.push_str(CLIENT_CALL);
    for call in api.get("calls").arr().iter().filter(|c| c.get("requires").str() != "peer") {
        let name = call.get("name").str();
        let ps = call.get("params").arr();
        let needed = ps.iter().rposition(|p| !optional(p.get("type"))).map(|i| i + 1).unwrap_or(0);
        let typed: Vec<String> = ps
            .iter()
            .enumerate()
            .map(|(i, p)| {
                format!("{}{}: {}", p.get("name").str(), if i >= needed { "?" } else { "" }, ts(p.get("type")))
            })
            .collect();
        let names: Vec<&str> = ps.iter().map(|p| p.get("name").str()).collect();
        let mut said = String::new();
        let mut words = call.get("doc").str().replace("*/", "* /");
        let rule = call.get("requires").str();
        if rule == "signedIn" {
            words.push_str(if words.is_empty() {
                "For someone signed in: 401 otherwise."
            } else {
                " (For someone signed in: 401 otherwise.)"
            });
        } else if !matches!(rule, "" | "anyone" | "peer") {
            let said = format!("Requires `{}`: 401 for nobody, 403 where the rule says no.", rule.replace("*/", "* /"));
            words.push_str(&if words.is_empty() { said } else { format!(" ({said})") });
        }
        if !words.is_empty() {
            said = format!("    /** {words} */\n");
        }
        // (A fn named `call` would hide the client's own: it is reached as `call("call", […])`.)
        if name == "call" {
            continue;
        }
        let gives = ts(call.get("returns"));
        o.push_str(&format!(
            "{said}    {name}: ({}): Promise<{gives}> => call<{gives}>({}, [{}]),\n",
            typed.join(", "),
            json_str(name),
            names.join(", ")
        ));
    }
    o.push_str("  };\n}\n");
    o
}

const CLIENT_HEAD: &str = r#"// Made by mote from api.json (`mote build --api`): do not edit.
// A typed client for this back end: `const api = client("https://example.com")`, then
// `await api.someCall(…)`. It needs nothing but `fetch`.

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

/** A call that failed: the HTTP status, and why in the back end's words. A 422 is the
 * program's own refusal (`fail`, a model's rule); 401 is "sign in first".
 * `kind` says what sort of failure it is: the program's own (`fail("…", {kind: "stock"})`,
 * with `data` what it gave), else "said", "offline" (no answer), "signin", "refused",
 * "invalid", "toobig", or "fault". `id` is the call's id: the back end's log has the call
 * under it, so it is what to quote when asking what went wrong. */
export class MoteError extends Error {
  status: number;
  why: string;
  call: string;
  kind: string;
  id: string;
  data: Json;
  constructor(call: string, status: number, why: string, kind = "fault", id = "", data: Json = null) {
    super(`${call}: ${why}`);
    this.name = "MoteError";
    this.call = call;
    this.status = status;
    this.why = why;
    this.kind = kind;
    this.id = id;
    this.data = data;
  }
}

const KINDS: Record<number, string> = { 400: "invalid", 401: "signin", 403: "refused", 404: "invalid", 413: "toobig", 429: "limited" };

export type Options = {
  /** Headers every call sends (an API key, a cookie), or a function that gives them. */
  headers?: Record<string, string> | (() => Record<string, string>);
  /** The `fetch` to use, if not the global one. */
  fetch?: typeof fetch;
  /** `false`: a call that got no answer is not sent again. (It is, twice, unless this says so: the back end answers an id once.) */
  retry?: boolean;
};

"#;

const CLIENT_CALL: &str = r#"
// Bytes do not fit in JSON: a value that holds any goes as one binary body
// (application/x-mote-bytes): 4 bytes of head length, the head {"j": the value with
// null where each run of bytes stands, "b": [[path, length]…]}, then the runs end to end.
function pack(value: unknown): Uint8Array | null {
  const runs: [(string | number)[], Uint8Array][] = [];
  const walk = (v: unknown, path: (string | number)[]): unknown => {
    if (v instanceof Uint8Array) {
      runs.push([path, v]);
      return null;
    }
    if (Array.isArray(v)) return v.map((item, i) => walk(item, [...path, i]));
    if (v !== null && typeof v === "object") {
      const out: Record<string, unknown> = {};
      for (const k of Object.keys(v)) out[k] = walk((v as Record<string, unknown>)[k], [...path, k]);
      return out;
    }
    return v;
  };
  const plain = walk(value, []);
  if (!runs.length) return null;
  const head = new TextEncoder().encode(JSON.stringify({ j: plain, b: runs.map((r) => [r[0], r[1].length]) }));
  const out = new Uint8Array(4 + head.length + runs.reduce((n, r) => n + r[1].length, 0));
  new DataView(out.buffer).setUint32(0, head.length);
  out.set(head, 4);
  let at = 4 + head.length;
  for (const r of runs) {
    out.set(r[1], at);
    at += r[1].length;
  }
  return out;
}

function unpack(data: Uint8Array): unknown {
  const size = new DataView(data.buffer, data.byteOffset, data.byteLength).getUint32(0);
  const head = JSON.parse(new TextDecoder().decode(data.subarray(4, 4 + size)));
  const holder: Record<string, any> = { j: head.j };
  let at = 4 + size;
  for (const [path, length] of head.b as [(string | number)[], number][]) {
    let where: any = holder;
    let name: string | number = "j";
    for (const step of path) {
      where = where[name];
      name = step;
    }
    where[name] = data.subarray(at, at + length);
    at += length;
  }
  return holder.j;
}

/** The back end at `base` ("https://example.com", or "" for the page's own origin). */
export function client(base: string, options: Options = {}) {
  // (Outside a browser nothing keeps the session's cookie, so this does: sign in with
  // `call("auth.signIn", [email, password])` and the calls after it are that person's.)
  let session = "";
  /** Any call by name: the program's own, or the runtime's (`auth.signIn`, `Model.find`). */
  async function call<T = Json>(name: string, args: unknown[]): Promise<T> {
    const packed = pack(args);
    const given = typeof options.headers === "function" ? options.headers() : options.headers ?? {};
    // (The call's id, made here and sent: the back end's log has the call under it. One given
    // among `headers`, as `x-mote-call`, is used in its place.)
    let id = "";
    for (const byte of crypto.getRandomValues(new Uint8Array(12))) id += byte.toString(16).padStart(2, "0");
    const headers: Record<string, string> = {
      "content-type": packed ? "application/x-mote-bytes" : "application/json",
      "x-mote-call": id,
      ...(session ? { cookie: session } : {}),
      ...given,
    };
    id = headers["x-mote-call"];
    // The back end answers an id once, so a call that got no answer (the request failed, or
    // what stands in front of the back end said 502, 503 or 504) is sent again under the same
    // id: twice, after about 0.3 s and 1.2 s. (`retry: false` in the options: never.)
    let answer: Response | null = null;
    let lost = "";
    for (let tries = 0; ; tries++) {
      try {
        answer = await (options.fetch ?? fetch)(base.replace(/\/+$/, "") + "/rpc/" + name, {
          method: "POST",
          headers,
          body: packed ?? JSON.stringify(args),
        });
        if (![502, 503, 504].includes(answer.status)) break;
        lost = answer.status + " " + answer.statusText;
      } catch (x) {
        lost = String((x as Error)?.message ?? x);
      }
      answer = null;
      if (options.retry === false || tries >= 2) break;
      await new Promise((ok) => setTimeout(ok, [300, 1200][tries] * (0.75 + Math.random() / 2)));
    }
    if (!answer) throw new MoteError(name, 0, "no answer: " + lost, "offline", id);
    for (const cookie of answer.headers.getSetCookie?.() ?? []) {
      if (cookie.startsWith("mote_sid=")) session = cookie.split(";")[0] === "mote_sid=" ? "" : cookie.split(";")[0];
    }
    let reply: any = null;
    try {
      reply = (answer.headers.get("content-type") ?? "").startsWith("application/x-mote-bytes")
        ? unpack(new Uint8Array(await answer.arrayBuffer()))
        : await answer.json();
    } catch {
      reply = null;
    }
    if (!answer.ok || reply === null || reply.e !== undefined) {
      const kind = answer.status === 422 ? String(reply?.k ?? "said") : KINDS[answer.status] ?? "fault";
      const why = String(reply?.e ?? answer.status + " " + answer.statusText);
      throw new MoteError(name, answer.status, why, kind, answer.headers.get("x-mote-call") ?? id, reply?.d ?? null);
    }
    return reply.v as T;
  }
  return {
    call,
"#;
