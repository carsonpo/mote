//! `server route POST "/hooks/:token"(req)`: an address of the back end's own,
//! for another service to call. What is checked here is what can be seen
//! before anything runs: the method, the pattern, and that a route does not
//! stand in front of what the back end already answers (its calls, its open
//! line, its files, the page, the page's own routes, a file that ships).
//!
//! A route is an `Item::Func` with `thread: 8`, named `route$METHOD$line_col`,
//! whose pattern is the text in `every`. The runtime's half is part `RTE` of
//! `runtime/server/serve.mote`.

use crate::ast::*;
use crate::diag::Diag;

pub const METHODS: &[&str] = &["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];
/// What the back end answers itself, before any route: a route cannot start with these.
pub const OWN: &[&str] = &["rpc", "live", "file", "server"];

/// The method and the pattern of a route, from the item it was parsed into.
pub fn of(name: &str, every: &Option<Expr>) -> (String, String) {
    let method = name.split('$').nth(1).unwrap_or("").to_string();
    let pattern = match every {
        Some(Expr::Str(s)) => s.clone(),
        _ => String::new(),
    };
    (method, pattern)
}

/// The `:name` parts of a pattern, in order.
pub fn params(pattern: &str) -> Vec<String> {
    pattern.split('/').filter_map(|s| s.strip_prefix(':')).map(|s| s.to_string()).collect()
}

/// Whether some path is of both patterns (a page's `*` is every path).
fn overlap(a: &str, b: &str) -> bool {
    if a == "*" || b == "*" {
        return true;
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
    a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x == y || x.starts_with(':') || y.starts_with(':'))
}

fn page_routes(ns: &[Node], out: &mut Vec<String>) {
    for n in ns {
        match n {
            Node::Route { pattern, body, .. } => {
                out.push(pattern.clone());
                page_routes(body, out);
            }
            Node::El(el) => page_routes(&el.children, out),
            Node::If(_, then, other, _) => {
                page_routes(then, out);
                page_routes(other, out);
            }
            Node::For { body, .. } => page_routes(body, out),
            _ => {}
        }
    }
}

/// Every route of the program, checked. `files` are the paths that ship beside the page
/// (`public/…`, and what the build itself writes), each without its leading `/`.
pub fn check(body: &Body, files: &[String], errs: &mut Vec<Diag>) {
    let mut pages = Vec::new();
    page_routes(&body.view, &mut pages);
    for it in &body.items {
        if let Item::Component { body, .. } = it {
            page_routes(&body.view, &mut pages);
        }
    }
    let mut seen: Vec<(String, String, u32)> = Vec::new();
    for it in &body.items {
        let Item::Func { name, thread: 8, every, params: ps, guard, pos, .. } = it else { continue };
        let (method, pattern) = of(name, every);
        if let Some((said, at)) = guard.as_ref().and_then(|g| g.cors.as_ref()) {
            if let Err((msg, fix)) = cors_plan(said, &method) {
                errs.push(Diag::new(*at, "H356", &msg).fix(fix));
            }
        }
        let mut bad = |msg: String, fix: &str| errs.push(Diag::new(*pos, "H120", &msg).fix(fix));
        if !METHODS.contains(&method.as_str()) {
            bad(
                format!("`{method}` is not a method a route answers"),
                "GET, HEAD, POST, PUT, PATCH, DELETE or OPTIONS, in capitals (a `GET` route answers `HEAD` too, with no body)",
            );
            continue;
        }
        if ps.len() != 1 {
            bad(
                "a route takes one thing: the request".into(),
                "`server route POST \"/hooks/:token\"(req)`, then `req.params.token`, `req.query(\"n\")`, `req.header(\"x-key\")`, `req.text()?`, `req.json()?`, `req.bytes()?`",
            );
        }
        let segments: Vec<&str> = pattern.split('/').collect();
        let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c));
        let name_ok = |s: &str| {
            s.strip_prefix(':').is_some_and(|n| {
                n.starts_with(|c: char| c.is_ascii_alphabetic())
                    && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
        };
        let shaped = pattern == "/"
            || (segments.len() > 1
                && segments[0].is_empty()
                && segments[1..].iter().all(|s| (word(s) && *s != "." && *s != "..") || name_ok(s)));
        if !shaped {
            bad(
                format!("`{pattern}` is not a path a route can have"),
                "it starts with `/`; each part between slashes is a word (letters, digits, `-`, `.`, `_`, `~`) or `:name`: `\"/hooks/:token\"`",
            );
            continue;
        }
        let names = params(&pattern);
        if let Some(twice) = names.iter().enumerate().find(|(i, n)| names[..*i].contains(n)) {
            bad(format!("`{pattern}` names `:{}` twice", twice.1), "give each part a name of its own");
        }
        // What the back end answers itself comes first, always: a route there would never run.
        if OWN.contains(&segments[1]) {
            let what = match segments[1] {
                "rpc" => "`/rpc/…` is where the page's calls go",
                "live" => "`/live` is the page's open line",
                "file" => "`/file/…` is where a model's files are sent to and served from",
                _ => "nothing under `/server` is ever served",
            };
            bad(
                format!("{what}: a route cannot be there (`{pattern}`)"),
                "give it another first part: `\"/api/…\"`, `\"/hooks/…\"`",
            );
            continue;
        }
        if let Some((_, _, line)) = seen.iter().find(|(m, p, _)| *m == method && same_shape(p, &pattern)) {
            let fix =
                "the first route whose path matches answers: take one away, or tell them apart by a part of the path";
            bad(
                format!(
                    "`{method} {pattern}` is already answered by the route at line {}",
                    line % crate::parse::FILE_LINES
                ),
                fix,
            );
        }
        seen.push((method.clone(), pattern.clone(), pos.0));
        // A GET is also how a browser asks for the page and for a file (and a HEAD asks after one).
        if method == "GET" || method == "HEAD" {
            let mine = pattern.trim_start_matches('/');
            if pattern == "/" || mine == "index.html" {
                bad(
                    format!("`{method} {pattern}` is the page itself"),
                    "give the route a path of its own: `\"/api/…\"`",
                );
            } else if let Some(f) = files.iter().find(|f| overlap(&format!("/{f}"), &pattern)) {
                let fix = "a route is asked before a file is looked for, so the file would never be served: give the route a first part of its own (`\"/api/:name\"`)";
                bad(
                    format!("`{method} {pattern}` would stand in front of the file `/{f}`, which ships with the page"),
                    fix,
                );
            } else if let Some(p) = pages.iter().find(|p| p.as_str() != "*" && overlap(p, &pattern)) {
                let fix = "someone who opens that address would be given the route's answer and not the page: give the route a first part of its own (`\"/api/…\"`)";
                bad(format!("`{method} {pattern}` is also an address of the page (`route \"{p}\"`)"), fix);
            }
        }
    }
}

/// Whether two patterns match exactly the same paths.
fn same_shape(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
    a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x == y || (x.starts_with(':') && y.starts_with(':')))
}

const CORS_FIX: &str = "cors=\"*\" (any origin), cors=\"https://app.example\", cors=[\"https://a.example\", \"https://b.example\"], cors=setting.list(\"APP_ORIGINS\") (a setting's list, read as the back end starts), or a record: cors={origins: …, headers: [\"content-type\"], expose: [\"etag\"], maxAge: 600, credentials: true}";

/// One origin written out: `*`, or a scheme, a host and perhaps a port, and nothing after.
fn origin_ok(o: &str) -> bool {
    if o == "*" {
        return true;
    }
    let Some((scheme, rest)) = o.split_once("://") else { return false };
    !scheme.is_empty()
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c))
}

/// A header's name: a token of HTTP.
fn header_ok(h: &str) -> bool {
    !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
}

/// A list of texts written out (`["a", "b"]`), each passing `ok`.
fn texts(e: &Expr, ok: fn(&str) -> bool) -> Option<Vec<String>> {
    let Expr::Array(items) = e else { return None };
    items
        .iter()
        .map(|i| match i {
            Expr::Str(s) if ok(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

/// The origins of a `cors=`: `(their JSON, whether `*` is written among them)`.
fn cors_origins(e: &Expr) -> Result<(String, bool), (String, &'static str)> {
    let bad = |o: &str| {
        (
            format!("`{o}` is not an origin: a scheme, a host and perhaps a port, with no path (`https://app.example`), or `*`"),
            CORS_FIX,
        )
    };
    match e {
        Expr::Str(o) => {
            if !origin_ok(o) {
                return Err(bad(o));
            }
            Ok((format!("[{}]", crate::diag::json_str(o)), o == "*"))
        }
        Expr::Array(items) => {
            let mut out = Vec::new();
            for i in items {
                match i {
                    Expr::Str(o) if origin_ok(o) => out.push(crate::diag::json_str(o)),
                    Expr::Str(o) => return Err(bad(o)),
                    _ => return Err(("the origins of `cors=` are written out, each in quotes".into(), CORS_FIX)),
                }
            }
            let any = items.iter().any(|i| matches!(i, Expr::Str(o) if o == "*"));
            Ok((format!("[{}]", out.join(",")), any))
        }
        // `setting.list("APP_ORIGINS")`: read as the back end starts, as a rule reads one.
        Expr::Call(c, args) if matches!(&**c, Expr::Member(o, f, false) if f == "list" && matches!(&**o, Expr::Id(n, _) if n == "setting")) => {
            match args.as_slice() {
                [Expr::Str(key)] if !key.is_empty() => Ok((format!("{{\"s\":{}}}", crate::diag::json_str(key)), false)),
                _ => Err(("`setting.list` takes a setting's name written out".into(), CORS_FIX)),
            }
        }
        _ => Err(("`cors=` says which origins may ask: written out, or a setting's list".into(), CORS_FIX)),
    }
}

/// What a route's `cors=` says, as the runtime reads it (part `RTE` of `runtime/server/serve.mote`):
/// `{"o": origins, "h": headers a request may carry, "x": headers a script may read, "a": seconds
/// a preflight's answer is kept, "c": 1 with the cookie}`. Or what is wrong with it, and the fix.
pub fn cors_plan(said: &Expr, method: &str) -> Result<String, (String, &'static str)> {
    if method == "OPTIONS" {
        return Err((
            "an `OPTIONS` route answers the preflight itself: `cors=` goes on the routes it is asked about".into(),
            "take `cors=` off this route (its answer's headers are its own), or take the route away: a path whose routes say `cors=` answers `OPTIONS` by itself",
        ));
    }
    let Expr::Object(fields) = said else {
        let (o, _) = cors_origins(said)?;
        return Ok(format!("{{\"o\":{o}}}"));
    };
    let mut parts = Vec::new();
    let (mut any, mut cookie, mut origins) = (false, false, false);
    for (k, v) in fields {
        match (k.as_str(), v) {
            ("origins", v) => {
                let (o, star) = cors_origins(v)?;
                any = star;
                origins = true;
                parts.push(format!("\"o\":{o}"));
            }
            ("headers" | "expose", v) => {
                let Some(names) = texts(v, header_ok) else {
                    return Err((format!("`{k}` of `cors=` is a list of headers' names, written out"), CORS_FIX));
                };
                let names: Vec<String> = names.iter().map(|n| crate::diag::json_str(&n.to_ascii_lowercase())).collect();
                parts.push(format!("\"{}\":[{}]", if k == "headers" { "h" } else { "x" }, names.join(",")));
            }
            ("maxAge", Expr::Num(n))
                if n.parse::<f64>().is_ok_and(|n| n >= 0.0 && n.fract() == 0.0 && n <= 86400.0) =>
            {
                parts.push(format!("\"a\":{n}"));
            }
            ("maxAge", _) => {
                return Err((
                    "`maxAge` of `cors=` is how many seconds a browser may keep a preflight's answer: a whole number, 86400 at most".into(),
                    CORS_FIX,
                ));
            }
            ("credentials", Expr::Bool(b)) => {
                cookie = *b;
                if *b {
                    parts.push("\"c\":1".into());
                }
            }
            ("credentials", _) => return Err(("`credentials` of `cors=` is `true` or `false`".into(), CORS_FIX)),
            _ => {
                return Err((
                    format!("`cors=` has no `{k}`: it has origins, headers, expose, maxAge and credentials"),
                    CORS_FIX,
                ))
            }
        }
    }
    if !origins {
        return Err(("`cors=` says which origins may ask: `origins` is missing".into(), CORS_FIX));
    }
    if any && cookie {
        return Err((
            "`cors=` with `credentials: true` names its origins: a browser refuses the cookie's answer to `*`, and any site's page could ask as the person signed in".into(),
            "name the origins that may ask as the person signed in: origins: [\"https://app.example\"], or a setting's list",
        ));
    }
    Ok(format!("{{{}}}", parts.join(",")))
}

/// The most bytes a `server route` or a `server fn` may be sent, where it says `body=4096`:
/// `(what the runtime knows it by, the bytes)`. A route is known by its method and its path
/// (`"PUT /v1/:id"`), a fn by its name. What cannot be one is said (`H480`).
pub fn body_caps(body: &Body, errs: &mut Vec<Diag>) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for it in &body.items {
        let Item::Func { name, thread, every, guard: Some(g), .. } = it else { continue };
        let Some((said, at)) = &g.body else { continue };
        let fix = "`body=4096`: a whole number of bytes, written out, from 1 to 2147483647; on a `server route` or a `server fn`";
        if !matches!(*thread, 3 | 8) {
            let msg = "`body=` is for a `server route` or a `server fn`: it says how many bytes it may be sent";
            errs.push(Diag::new(*at, "H480", msg).fix(fix));
            continue;
        }
        let n = match said {
            Expr::Num(n) => n.replace('_', "").parse::<u64>().ok().filter(|n| (1..=2147483647).contains(n)),
            _ => None,
        };
        let Some(n) = n else {
            let msg = "`body=` is how many bytes may be sent: a whole number, written out";
            errs.push(Diag::new(*at, "H480", msg).fix(fix));
            continue;
        };
        let key = if *thread == 8 {
            let (method, path) = of(name, every);
            if method == "GET" || method == "HEAD" || method == "OPTIONS" {
                let msg = format!("`body=` on `{method} {path}`: a {method} is sent no body");
                errs.push(Diag::new(*at, "H480", &msg).fix(fix));
                continue;
            }
            format!("{method} {path}")
        } else {
            name.clone()
        };
        out.push((key, n));
    }
    out
}
