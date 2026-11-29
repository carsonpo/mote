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

pub const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];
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
        let Item::Func { name, thread: 8, every, params: ps, pos, .. } = it else { continue };
        let (method, pattern) = of(name, every);
        let mut bad = |msg: String, fix: &str| errs.push(Diag::new(*pos, "H120", &msg).fix(fix));
        if !METHODS.contains(&method.as_str()) {
            bad(
                format!("`{method}` is not a method a route answers"),
                "GET, POST, PUT, PATCH, DELETE or OPTIONS, in capitals",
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
        // A GET is also how a browser asks for the page and for a file.
        if method == "GET" {
            let mine = pattern.trim_start_matches('/');
            if pattern == "/" || mine == "index.html" {
                bad(format!("`GET {pattern}` is the page itself"), "give the route a path of its own: `\"/api/…\"`");
            } else if let Some(f) = files.iter().find(|f| overlap(&format!("/{f}"), &pattern)) {
                let fix = "a route is asked before a file is looked for, so the file would never be served: give the route a first part of its own (`\"/api/:name\"`)";
                bad(format!("`GET {pattern}` would stand in front of the file `/{f}`, which ships with the page"), fix);
            } else if let Some(p) = pages.iter().find(|p| p.as_str() != "*" && overlap(p, &pattern)) {
                let fix = "someone who opens that address would be given the route's answer and not the page: give the route a first part of its own (`\"/api/…\"`)";
                bad(format!("`GET {pattern}` is also an address of the page (`route \"{p}\"`)"), fix);
            }
        }
    }
}

/// Whether two patterns match exactly the same paths.
fn same_shape(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
    a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x == y || (x.starts_with(':') && y.starts_with(':')))
}
