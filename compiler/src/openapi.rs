//! `api Pets from "./pets.json" only ["listPets", "getPet"]`: a service described by an
//! OpenAPI 3 file kept beside the program, made into Mote as the program is built.
//!
//! The file is read here (never fetched), its `$ref`s followed, and for each operation named
//! (every one, without `only`) a fn is written: `petsListPets(…)`, its path and required
//! parameters in order, then the body, then a record of the optional ones. Only the shapes
//! those reach are written, each named after the api (`PetsPet`). `oneOf` and `anyOf` of
//! more than one kind are `json`; `allOf` is its parts' fields together. Every fn goes
//! through one fn of the api's own (`petsCall`): the base address, the auth, the fixed
//! headers, retries on a GET (which honour `Retry-After`), a failure with a kind for each
//! status and the words of the service's own error.
//!
//! What is written is Mote source text: `build.rs` parses it as though a file of it were
//! used, and `mote api expand` prints it, to start a hand-written extension from.

use crate::api::Json;
use crate::ast::Pos;
use crate::diag::Diag;
use std::collections::{HashMap, HashSet, VecDeque};

/// What an `api` declaration says, besides its file.
pub struct Said {
    pub name: String,
    pub pos: Pos,
    pub only: Option<Vec<String>>,
    /// Its lines (`base …`, `auth …`, `header …`), each with where it is.
    pub lines: Vec<(Pos, String)>,
}

const METHODS: &[&str] = &["get", "put", "post", "delete", "patch", "head", "options"];

/// Names a parameter may not take: Mote's words, and the namespaces the fn itself calls.
const TAKEN: &[&str] = &[
    "if", "else", "for", "in", "while", "let", "fn", "return", "match", "true", "false", "none", "and", "or", "not",
    "state", "derive", "action", "shape", "model", "url", "net", "env", "secret", "fail", "log", "json", "options",
    "body", "re", "time", "crypto", "bytes", "break", "continue", "atomic",
];

/// A text as a Mote string literal.
fn lit(text: &str) -> String {
    let mut o = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The words of a name, for writing it again: `list_events`, `ListEvents`, `X-Request-Id`.
fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_ascii_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if c.is_ascii_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn upper_first(w: &str) -> String {
    let mut cs = w.chars();
    match cs.next() {
        Some(c) => c.to_ascii_uppercase().to_string() + cs.as_str(),
        None => String::new(),
    }
}

/// `list_events` → `ListEvents`.
fn pascal(name: &str) -> String {
    let p: String = words(name).iter().map(|w| upper_first(w)).collect();
    if p.is_empty() || p.starts_with(|c: char| c.is_ascii_digit()) {
        format!("N{p}")
    } else {
        p
    }
}

/// `X-Request-Id` → `xRequestId`, never one of Mote's words.
fn camel(name: &str) -> String {
    let p = pascal(name);
    let mut cs = p.chars();
    let first = cs.next().map(|c| c.to_ascii_lowercase().to_string()).unwrap_or_default();
    let c = first + cs.as_str();
    if TAKEN.contains(&c.as_str()) {
        format!("{c}Value")
    } else {
        c
    }
}

/// Whether a field's name can be written as it is in a shape.
fn plain(name: &str) -> bool {
    let mut cs = name.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// One parameter of an operation, as the fn takes it.
struct Param {
    wire: String,
    ident: String,
    within: String,
    ty: String,
    required: bool,
    about: String,
}

pub struct Maker<'a> {
    spec: &'a Json,
    api: String,
    pos: Pos,
    /// Shapes written, in order: (name, text).
    shapes: Vec<(String, String)>,
    /// Which schema of `components/schemas` each shape name stands for.
    named: HashMap<String, String>,
    taken: HashSet<String>,
    queue: VecDeque<(String, &'a Json)>,
    pub errs: Vec<Diag>,
}

impl<'a> Maker<'a> {
    fn err(&mut self, id: &'static str, msg: String, fix: &str) {
        self.errs.push(Diag::new(self.pos, id, &msg).fix(fix));
    }

    /// What a `$ref` within the file points at.
    fn resolve(&mut self, r: &str) -> Option<&'a Json> {
        let Some(path) = r.strip_prefix("#/") else {
            self.err(
                "H324",
                format!("`$ref: {r}` points into another file, and only this one is read"),
                "copy what it points at into the file's own components, and point at `#/components/…`",
            );
            return None;
        };
        let mut at = self.spec;
        for part in path.split('/') {
            let key = part.replace("~1", "/").replace("~0", "~");
            let next = match at {
                Json::Obj(_) => at.get(&key),
                Json::Arr(a) => key.parse::<usize>().ok().and_then(|i| a.get(i)).unwrap_or(&Json::Null),
                _ => &Json::Null,
            };
            if *next == Json::Null {
                self.err(
                    "H324",
                    format!("`$ref: {r}` points at nothing in the file"),
                    "point at something the file has: `#/components/schemas/<Name>`",
                );
                return None;
            }
            at = next;
        }
        Some(at)
    }

    /// A value that may be a `$ref`, followed to what it is (up to 32 steps).
    fn deref(&mut self, v: &'a Json) -> &'a Json {
        let mut at = v;
        for _ in 0..32 {
            match at.get("$ref") {
                Json::Str(r) => match self.resolve(&r.clone()) {
                    Some(next) => at = next,
                    None => return &Json::Null,
                },
                _ => return at,
            }
        }
        self.err("H324", "a `$ref` leads round in a circle".into(), "point it at a schema itself");
        &Json::Null
    }

    /// Whether a schema is a record with fields of its own (or made of such, by `allOf`).
    fn recordlike(&mut self, s: &'a Json) -> bool {
        let s = self.deref(s);
        if !s.get("allOf").arr().is_empty() {
            let parts = s.get("allOf").arr();
            return parts.iter().all(|p| self.recordlike(p));
        }
        !s.get("properties").fields().is_empty()
    }

    /// The fields of a record-like schema: (name, schema, required), `allOf`'s parts together.
    fn fields_of(&mut self, s: &'a Json, out: &mut Vec<(String, &'a Json, bool)>) {
        let s = self.deref(s);
        for p in s.get("allOf").arr() {
            self.fields_of(p, out);
        }
        let required: Vec<&str> = s.get("required").arr().iter().map(|r| r.str()).collect();
        for (k, v) in s.get("properties").fields() {
            let req = required.contains(&k.as_str());
            match out.iter_mut().find(|f| f.0 == *k) {
                Some(f) => {
                    f.1 = v;
                    f.2 |= req;
                }
                None => out.push((k.clone(), v, req)),
            }
        }
        // (`required` in one part may name a field another part has.)
        for f in out.iter_mut() {
            if required.contains(&f.0.as_str()) {
                f.2 = true;
            }
        }
    }

    fn fresh(&mut self, want: &str) -> String {
        let mut name = want.to_string();
        let mut n = 2;
        while self.taken.contains(&name) {
            name = format!("{want}{n}");
            n += 1;
        }
        self.taken.insert(name.clone());
        name
    }

    /// Whether a schema may be null.
    fn nullable(s: &Json) -> bool {
        s.get("nullable") == &Json::Bool(true) || s.get("type").arr().iter().any(|t| t.str() == "null")
    }

    /// The Mote type of a schema; `hint` names a shape made for one written in place.
    fn ty(&mut self, s: &'a Json, hint: &str) -> String {
        let null = Self::nullable(s);
        let t = self.ty_of(s, hint);
        if null && t != "json" && !t.ends_with('?') {
            format!("{t}?")
        } else {
            t
        }
    }

    fn ty_of(&mut self, s: &'a Json, hint: &str) -> String {
        if let Json::Str(r) = s.get("$ref") {
            let r = r.clone();
            let target = self.deref(s);
            if *target == Json::Null {
                return "json".into();
            }
            if let Some(name) = r.strip_prefix("#/components/schemas/") {
                if self.recordlike(target) {
                    return self.shape_for(name, target);
                }
                return self.ty(target, &format!("{}{}", self.api, pascal(name)));
            }
            return self.ty(target, hint);
        }
        let all = s.get("allOf").arr();
        if !all.is_empty() {
            if all.len() == 1 {
                return self.ty(&all[0], hint);
            }
            if self.recordlike(s) {
                return self.shape_inline(hint, s);
            }
            return "json".into();
        }
        for which in ["oneOf", "anyOf"] {
            let some = s.get(which).arr();
            if !some.is_empty() {
                // (One kind and null is that kind, or none; anything else is `json`.)
                let kinds: Vec<&Json> =
                    some.iter().filter(|k| k.get("type").str() != "null" && **k != Json::Null).collect();
                if kinds.len() == 1 && kinds.len() < some.len() {
                    let t = self.ty(kinds[0], hint);
                    return if t == "json" || t.ends_with('?') { t } else { format!("{t}?") };
                }
                if kinds.len() == 1 {
                    return self.ty(kinds[0], hint);
                }
                return "json".into();
            }
        }
        let kind = match s.get("type") {
            Json::Str(k) => k.clone(),
            Json::Arr(ks) => ks.iter().map(|k| k.str()).find(|k| *k != "null").unwrap_or("").to_string(),
            _ => String::new(),
        };
        match kind.as_str() {
            "string" => "string".into(),
            "integer" | "number" => "number".into(),
            "boolean" => "bool".into(),
            "array" => {
                let item = self.ty(s.get("items"), &format!("{hint}Item"));
                let item = if item.ends_with('?') { "json".to_string() } else { item };
                format!("{item}[]")
            }
            _ if !s.get("properties").fields().is_empty() => self.shape_inline(hint, s),
            _ => "json".into(),
        }
    }

    /// The shape for `components/schemas/<name>`, queued to be written once.
    fn shape_for(&mut self, name: &str, s: &'a Json) -> String {
        if let Some(made) = self.named.get(name) {
            return made.clone();
        }
        let shape = self.fresh(&format!("{}{}", self.api, pascal(name)));
        self.named.insert(name.to_string(), shape.clone());
        self.queue.push_back((shape.clone(), s));
        shape
    }

    fn shape_inline(&mut self, hint: &str, s: &'a Json) -> String {
        let shape = self.fresh(hint);
        self.queue.push_back((shape.clone(), s));
        shape
    }

    /// Writes the shapes queued, and those they reach.
    fn write_shapes(&mut self) {
        while let Some((name, s)) = self.queue.pop_front() {
            let mut fields = Vec::new();
            self.fields_of(s, &mut fields);
            let mut text = String::new();
            if let Some(d) = s.get("description").str().lines().next().filter(|d| !d.is_empty()) {
                text.push_str(&format!("// {d}\n"));
            }
            text.push_str(&format!("shape {name}\n"));
            if fields.is_empty() {
                text.push_str("  // (no fields in the file)\n  data: json?\n");
            }
            for (k, v, required) in fields {
                if !plain(&k) {
                    text.push_str(&format!(
                        "  // ({} is in the answer as `json`, its name not one a shape can hold)\n",
                        lit(&k)
                    ));
                    continue;
                }
                let t = self.ty(v, &format!("{name}{}", pascal(&k)));
                let t = if !required && t != "json" && !t.ends_with('?') { format!("{t}?") } else { t };
                let about = v.get("description").str().lines().next().unwrap_or("").to_string();
                let v = self.deref(v);
                let enums: Vec<String> = v.get("enum").arr().iter().map(|e| e.compact()).collect();
                if let Some(d) = Some(about.as_str()).filter(|d| !d.is_empty()) {
                    text.push_str(&format!("  // {d}\n"));
                }
                if !enums.is_empty() {
                    text.push_str(&format!("  // one of {}\n", enums.join(", ")));
                }
                text.push_str(&format!("  {k}: {t}\n"));
            }
            self.shapes.push((name, text));
        }
    }
}

/// The base address the file names: its first server, its variables at their defaults.
fn server_of(spec: &Json) -> Option<String> {
    let first = spec.get("servers").arr().first()?;
    let mut url = first.get("url").str().to_string();
    for (k, v) in first.get("variables").fields() {
        url = url.replace(&format!("{{{k}}}"), &v.get("default").compact().trim_matches('"').to_string());
    }
    (!url.is_empty()).then_some(url)
}

/// The Mote source for one `api`, and what is wrong (where something is, what can be made
/// is made all the same: so a name left out of `only` by mistake is said once, and not again
/// at every call of the others).
pub fn make(said: &Said, text: &str) -> (String, Vec<Diag>) {
    let spec = match crate::api::parse(text) {
        Ok(j) => j,
        Err(e) => {
            let d = Diag::new(said.pos, "H322", &format!("the OpenAPI file is not JSON: {e}"))
                .fix("an OpenAPI 3 file in JSON (a YAML one: write it out as JSON first)");
            return (String::new(), vec![d]);
        }
    };
    if !spec.get("openapi").str().starts_with('3') {
        let d = Diag::new(said.pos, "H322", "that file is not OpenAPI 3 (it has no `\"openapi\": \"3.…\"`)")
            .fix("an OpenAPI 3.0 or 3.1 file; a Swagger 2.0 one can be converted to 3 first");
        return (String::new(), vec![d]);
    }
    let spec = &spec;
    let api = said.name.clone();
    let mut lower = api.clone();
    if let Some(c) = lower.get_mut(0..1) {
        c.make_ascii_lowercase();
    }
    let mut m = Maker {
        spec,
        api: api.clone(),
        pos: said.pos,
        shapes: Vec::new(),
        named: HashMap::new(),
        taken: HashSet::new(),
        queue: VecDeque::new(),
        errs: Vec::new(),
    };

    // ---- Its lines: base, auth, header.
    let mut base: Option<String> = None;
    let mut auth: Option<String> = None;
    let mut fixed: Vec<(String, String)> = Vec::new();
    let mut auth_query: Option<(String, String)> = None;
    let lines_fix = "an api's lines: base \"https://…\" · auth bearer secret(\"KEY\") · auth basic {user, password} · auth header \"x-api-key\" secret(\"KEY\") · auth query \"api_key\" secret(\"KEY\") · header \"x-version\" \"2024-06-01\"";
    // A quoted name and what follows it: `"x-api-key" secret("K")`.
    let quoted = |rest: &str| -> Option<(String, String)> {
        let rest = rest.trim_start();
        let inner = rest.strip_prefix('"')?;
        let end = inner.find('"')?;
        let after = inner[end + 1..].trim().to_string();
        (!after.is_empty()).then(|| (inner[..end].to_string(), after))
    };
    for (pos, line) in &said.lines {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let bad = |what: &str| Diag::new(*pos, "H325", &format!("in `api {api}`, {what}")).fix(lines_fix);
        match word {
            "base" if !rest.is_empty() => base = Some(rest.to_string()),
            "auth" => {
                let (how, value) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                match how {
                    "bearer" if !value.trim().is_empty() => auth = Some(format!("{{bearer: {}}}", value.trim())),
                    "basic" if !value.trim().is_empty() => auth = Some(value.trim().to_string()),
                    "header" => match quoted(value) {
                        Some((h, v)) => fixed.push((h.to_lowercase(), v)),
                        None => m.errs.push(bad("`auth header` takes a header's name in quotes, then its value")),
                    },
                    "query" => match quoted(value) {
                        Some(q) => auth_query = Some(q),
                        None => m.errs.push(bad("`auth query` takes a parameter's name in quotes, then its value")),
                    },
                    _ => m
                        .errs
                        .push(bad(&format!("`auth {how}` is not a way to sign in: bearer, basic, header or query"))),
                }
            }
            "header" => match quoted(rest) {
                Some((h, v)) => fixed.push((h.to_lowercase(), v)),
                None => m.errs.push(bad("`header` takes a header's name in quotes, then its value")),
            },
            _ => m.errs.push(bad(&format!("`{line}` is not a line an api has"))),
        }
    }
    let base = match base.or_else(|| server_of(spec).map(|u| lit(&u))) {
        Some(b) => b,
        None => {
            m.err(
                "H325",
                format!("`api {api}`: the file names no server, and no `base` line says where it is"),
                lines_fix,
            );
            "\"\"".into()
        }
    };

    // ---- The operations, as the file has them.
    struct Op<'a> {
        id: String,
        method: String,
        path: String,
        op: &'a Json,
        shared: &'a [Json],
    }
    let mut ops: Vec<Op> = Vec::new();
    for (path, item) in spec.get("paths").fields() {
        for (method, op) in item.fields() {
            if !METHODS.contains(&method.as_str()) {
                continue;
            }
            let id = match op.get("operationId") {
                Json::Str(id) if !id.is_empty() => id.clone(),
                _ => camel(&format!("{method} {path}")),
            };
            ops.push(Op {
                id,
                method: method.to_uppercase(),
                path: path.clone(),
                op,
                shared: item.get("parameters").arr(),
            });
        }
    }
    let chosen: Vec<&Op> = match &said.only {
        None => ops.iter().collect(),
        Some(names) => {
            let mut out = Vec::new();
            for n in names {
                match ops.iter().find(|o| o.id == *n) {
                    Some(o) => out.push(o),
                    None => {
                        let near = crate::types::near(n, ops.iter().map(|o| o.id.as_str()));
                        let some: Vec<&str> = ops.iter().take(12).map(|o| o.id.as_str()).collect();
                        let fix = near.unwrap_or_else(|| format!("the file's operations: {}", some.join(", ")));
                        m.err("H323", format!("the OpenAPI file of `api {api}` has no operation `{n}`"), &fix);
                    }
                }
            }
            out
        }
    };

    // ---- The service's error, as the file describes it: the words to give a failure.
    let mut said_words: Vec<String> = Vec::new();
    for o in &chosen {
        for (status, r) in o.op.get("responses").fields() {
            if !(status.starts_with('4') || status.starts_with('5') || status == "default") {
                continue;
            }
            let r = m.deref(r);
            let Some(schema) =
                r.get("content").fields().iter().find(|(t, _)| t.contains("json")).map(|(_, c)| c.get("schema"))
            else {
                continue;
            };
            let mut fs = Vec::new();
            m.fields_of(schema, &mut fs);
            for (k, v, _) in &fs {
                let v = m.deref(v);
                let path = match (k.as_str(), v.get("type").str()) {
                    ("message" | "detail" | "error_description" | "title", "string") => format!("a.json?.{k}"),
                    ("error", "string") => "a.json?.error".into(),
                    ("error", _) if *v.get("properties").get("message") != Json::Null => {
                        "a.json?.error?.message".into()
                    }
                    _ => continue,
                };
                if !said_words.contains(&path) {
                    said_words.push(path);
                }
            }
        }
    }
    if said_words.is_empty() {
        said_words = vec![
            "a.json?.message".into(),
            "a.json?.error?.message".into(),
            "a.json?.error".into(),
            "a.json?.detail".into(),
        ];
    }

    // ---- The fns.
    let mut fns = String::new();
    for o in &chosen {
        let fname = format!("{lower}{}", pascal(&o.id));
        let mut params: Vec<Param> = Vec::new();
        for p in o.shared.iter().chain(o.op.get("parameters").arr()) {
            let p = m.deref(p);
            let wire = p.get("name").str().to_string();
            let within = p.get("in").str().to_string();
            if wire.is_empty() || !matches!(within.as_str(), "path" | "query" | "header" | "cookie") {
                m.err(
                    "H324",
                    format!(
                        "`{}` has a parameter that is not one (no name, or `in` not path, query, header or cookie)",
                        o.id
                    ),
                    "each parameter has a `name` and an `in`",
                );
                continue;
            }
            let ty = m.ty(p.get("schema"), &format!("{api}{}{}", pascal(&o.id), pascal(&wire)));
            let ty = if ty.ends_with("[]") || ty == "string" || ty == "number" || ty == "bool" || ty.ends_with('?') {
                ty
            } else {
                "json".into()
            };
            let param = Param {
                ident: camel(&wire),
                required: within == "path" || p.get("required") == &Json::Bool(true),
                about: p.get("description").str().lines().next().unwrap_or("").to_string(),
                wire,
                within,
                ty: ty.trim_end_matches('?').to_string(),
            };
            // (One the operation gives again stands for the path's.)
            params.retain(|q| !(q.wire == param.wire && q.within == param.within));
            params.push(param);
        }
        // (Path parameters in the order the path has them, then the rest as the file gives them.)
        params.sort_by_key(|p| {
            if p.within == "path" {
                o.path.find(&format!("{{{}}}", p.wire)).unwrap_or(0)
            } else {
                usize::MAX
            }
        });
        let mut cookies = Vec::new();
        params.retain(|p| {
            if p.within == "cookie" {
                cookies.push(p.wire.clone());
            }
            p.within != "cookie"
        });
        // The body: JSON, a form, or parts.
        let mut body: Option<(String, String, bool)> = None;
        let rb = m.deref(o.op.get("requestBody"));
        if *rb != Json::Null {
            let content = rb.get("content").fields();
            let pick = content
                .iter()
                .find(|(t, _)| t.contains("json"))
                .map(|c| ("json", c))
                .or_else(|| {
                    content
                        .iter()
                        .find(|(t, _)| t.starts_with("application/x-www-form-urlencoded"))
                        .map(|c| ("form", c))
                })
                .or_else(|| content.iter().find(|(t, _)| t.starts_with("multipart/")).map(|c| ("multipart", c)));
            match pick {
                Some((how, (_, c))) => {
                    // (Parts are a record of texts, bytes and files: `{photo: {data, name, type}}`.)
                    let t = if how == "multipart" {
                        "json".into()
                    } else {
                        m.ty(c.get("schema"), &format!("{api}{}Body", pascal(&o.id)))
                    };
                    body = Some((
                        how.to_string(),
                        t.trim_end_matches('?').to_string(),
                        rb.get("required") == &Json::Bool(true),
                    ));
                }
                None => m.err(
                    "H324",
                    format!(
                        "`{}` takes a body of a kind not read here ({})",
                        o.id,
                        content.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(", ")
                    ),
                    "JSON, a form or multipart parts; leave this operation out of `only`, and write its fn by hand",
                ),
            }
        }
        // What it answers: the first 2xx.
        let mut answer: Option<String> = None;
        let responses = o.op.get("responses").fields();
        let ok = responses
            .iter()
            .find(|(s, _)| s.starts_with('2'))
            .or_else(|| responses.iter().find(|(s, _)| s == "default"));
        if let Some((_, r)) = ok {
            let r = m.deref(r);
            let content = r.get("content").fields();
            if let Some((_, c)) = content.iter().find(|(t, _)| t.contains("json")) {
                answer = Some(m.ty(c.get("schema"), &format!("{api}{}Answer", pascal(&o.id))));
            } else if !content.is_empty() {
                answer = Some("string".into());
            }
        }
        let optional: Vec<&Param> = params.iter().filter(|p| !p.required).collect();
        let options_shape = if optional.is_empty() {
            None
        } else {
            let name = m.fresh(&format!("{api}{}Options", pascal(&o.id)));
            let mut text = format!("// What `{fname}` may be given besides.\nshape {name}\n");
            for p in &optional {
                if !p.about.is_empty() {
                    text.push_str(&format!("  // {}\n", p.about));
                }
                text.push_str(&format!("  {}: {}?\n", p.ident, p.ty));
            }
            m.shapes.push((name.clone(), text));
            Some(name)
        };
        // The fn's parameters, and how each is reached in its body.
        let mut sig: Vec<String> = Vec::new();
        for p in params.iter().filter(|p| p.required) {
            sig.push(format!("{}: {}", p.ident, p.ty));
        }
        if let Some((_, t, required)) = &body {
            sig.push(format!("body: {t}{}", if *required { "" } else { "?" }));
        }
        if let Some(s) = &options_shape {
            sig.push(format!("options: {s}"));
        }
        let reach = |p: &Param| if p.required { p.ident.clone() } else { format!("options.{}", p.ident) };
        // The path, with its parameters put in, each percent-encoded.
        let mut path = String::new();
        let mut rest = o.path.as_str();
        while let Some(open) = rest.find('{') {
            path.push_str(&rest[..open].replace('`', "").replace("${", "$ {"));
            let Some(close) = rest[open..].find('}') else { break };
            let wire = &rest[open + 1..open + close];
            match params.iter().find(|p| p.within == "path" && p.wire == wire) {
                Some(p) => path.push_str(&format!("${{url.encode(`${{{}}}`)}}", reach(p))),
                None => {
                    m.err(
                        "H324",
                        format!("`{}`'s path names `{{{wire}}}`, and no parameter of it is called that", o.id),
                        "give the operation (or its path) a parameter `in: path` of that name",
                    );
                }
            }
            rest = &rest[open + close + 1..];
        }
        path.push_str(&rest.replace('`', ""));
        let record = |within: &str| -> String {
            let fs: Vec<String> = params
                .iter()
                .filter(|p| p.within == within)
                .map(|p| format!("{}: {}", lit(&p.wire), reach(p)))
                .collect();
            format!("{{{}}}", fs.join(", "))
        };
        let summary = o.op.get("summary").str();
        let about =
            if summary.is_empty() { o.op.get("description").str().lines().next().unwrap_or("") } else { summary };
        fns.push_str(&format!(
            "// {} {}{}\n",
            o.method,
            o.path,
            if about.is_empty() { String::new() } else { format!(": {about}") }
        ));
        if !cookies.is_empty() {
            fns.push_str(&format!("// (Not sent: the cookie {}.)\n", cookies.join(", ")));
        }
        let ret = answer.as_ref().map(|t| format!(": {t}")).unwrap_or_default();
        fns.push_str(&format!("fn {fname}({}){ret}\n", sig.join(", ")));
        let (how, b) = match &body {
            Some((how, _, _)) => (how.as_str(), "body"),
            None => ("json", "none"),
        };
        let call = format!(
            "{lower}Call({}, `{path}`, {}, {}, {}, {})?",
            lit(&o.method),
            record("query"),
            record("header"),
            lit(how),
            b
        );
        if let Some(t) = &answer {
            // (What comes back is held to the type the file says, as it runs: `check`.)
            match held(t) {
                Some(shape) => fns.push_str(&format!("  return check({call}, {shape})?\n\n")),
                None => fns.push_str(&format!("  return {call}\n\n")),
            }
        } else {
            fns.push_str(&format!("  {call}\n\n"));
        }
    }
    m.write_shapes();

    // ---- The whole.
    let upper = words(&api).iter().map(|w| w.to_uppercase()).collect::<Vec<_>>().join("_");
    let title = spec.get("info").get("title").str();
    let version = spec.get("info").get("version").str();
    let mut out = format!(
        "// {api}: made from an OpenAPI file{} by `api {api} from …` (`mote api expand` writes it out).\n\n",
        if title.is_empty() {
            String::new()
        } else {
            format!(" ({title}{})", if version.is_empty() { String::new() } else { format!(", {version}") })
        }
    );
    out.push_str(&format!(
        "// Where {api} is: {upper}_API, else the address the api says.\nfn {lower}Base(): string = env(\"{upper}_API\") != \"\" ? env(\"{upper}_API\") : {base}\n\n"
    ));
    let mut headers = String::new();
    for (h, v) in &fixed {
        headers.push_str(&format!("  sent[{}] = {v}\n", lit(h)));
    }
    let query_auth = match &auth_query {
        Some((q, v)) => format!("  query[{}] = {v}\n", lit(q)),
        None => String::new(),
    };
    let auth_opt = auth.map(|a| format!(", auth: {a}")).unwrap_or_default();
    let words_said = said_words.join(" ?? ");
    let kind_5xx = lower.to_lowercase();
    out.push_str(&format!(
        r#"// The one place that talks to {api}: the address and its query (a part that is none is left out),
// the headers (the same), the body as JSON, a form or parts, retries on a GET (after what
// Retry-After says), and a refusal as {api}'s own words with a kind: "auth" (401), "refused"
// (403), "missing" (404), "conflict" (409), "invalid" (400, 422, …), "limited" (429),
// "{kind_5xx}" (5xx), "offline" (no answer).
fn {lower}Call(method: string, path: string, query: json, headers: json, how: string, body: json): json
{query_auth}  let q = url.form(query)
  let address = `${{{lower}Base()}}${{path}}${{q == "" ? "" : "?" + q}}`
  let sent: json = {{}}
  for name in Object.keys(headers)
    if headers[name] != none
      sent[name] = `${{headers[name]}}`
{headers}  let how2: json = how == "form" ? {{form: body}} : how == "multipart" ? {{multipart: body}} : body == none ? {{}} : {{body}}
  let a = net.send(method, address, {{...how2, headers: sent{auth_opt}, retries: method == "GET" ? 2 : 0, timeout: 30000}}) else err => fail("{api} did not answer.", {{kind: "offline"}})?
  if a.ok return a.json ?? a.text
  let kind = a.status == 401 ? "auth" : a.status == 403 ? "refused" : a.status == 404 ? "missing" : a.status == 409 ? "conflict" : a.status == 429 ? "limited" : a.status >= 500 ? "{kind_5xx}" : "invalid"
  let said = {words_said}
  fail(`{api}: ${{said ?? `it answered ${{a.status}}`}}`, {{kind, data: {{status: a.status, body: a.json}}}})?
  return none

"#
    ));
    for (_, text) in &m.shapes {
        out.push_str(text);
        out.push('\n');
    }
    out.push_str(&fns);
    (out.trim_end().to_string() + "\n", m.errs)
}

/// A type written as `check` takes it: `Boat[]` is `[Boat]`. None for what is not checked: `json`,
/// and a type that may be none (`Boat?`), which `check` has no way to write.
fn held(t: &str) -> Option<String> {
    let mut base = t;
    let mut lists = 0;
    while let Some(b) = base.strip_suffix("[]") {
        base = b;
        lists += 1;
    }
    if base == "json" || base.contains(['?', '{', ' ', '(']) {
        return None;
    }
    Some(format!("{}{base}{}", "[".repeat(lists), "]".repeat(lists)))
}
