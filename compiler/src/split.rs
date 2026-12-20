//! Route-level code splitting for pages (`Mode::Pwa` and `Mode::Dev`).
//!
//! Each non-trivial top-level `route` arm is emitted into its own hashed ES module
//! (`assets/r.<slug>.<hash>.js`) carrying:
//! - any top-level `component`s and `fn`/`action`s reachable only from that route,
//! - any page runtime parts (e.g. `CH`, `ED`, `RX`, `TM`, `TH`) used only by that route, and
//! - the route's own view builder.
//!
//! Shared shell state, derives, resources, functions, components, and runtime helpers stay in
//! `index.html` and are passed into each route module once via `__M`.

use crate::ast::{Body, Expr, Item, Node, Pos, Stmt, TplE};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct RouteSplit {
    pub slug: String,
    pub owned_items: BTreeSet<String>,
    pub is_home: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub routes: Vec<RouteSplit>,
    /// `Node::Route.pos` -> index in `routes`.
    pub by_pos: HashMap<Pos, usize>,
    /// Top-level `Item::Component` / `Item::Func` name -> owning route index.
    pub owned_by: HashMap<String, usize>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }
}

/// Chunk draft captured by `Gen` while emitting a split `Node::Route` arm.
#[derive(Clone, Debug)]
pub struct ChunkDraft {
    pub slug: String,
    pub is_home: bool,
    pub owned_code: String,
    pub params_js: String,
    pub shown_js: String,
    pub body_js: String,
    /// Runtime parts used while emitting this route's owned items and view body.
    pub used: BTreeSet<&'static str>,
}

const HEAVY_TAGS: &[&str] = &[
    "chart", "editor", "richtext", "terminal", "map", "canvas", "table", "form", "calendar", "video", "audio",
    "camera", "graph", "three", "pdf", "files", "kanban", "sheet", "board", "chat", "code", "markdown", "timeline",
    "tree", "virtual", "draw", "paint",
];

fn slug_of(pattern: &str, seen: &mut HashSet<String>) -> String {
    let base = if pattern == "/" {
        "home".to_string()
    } else if pattern == "*" {
        "any".to_string()
    } else {
        let mut s = String::new();
        for ch in pattern.chars() {
            if ch.is_ascii_alphanumeric() {
                s.push(ch.to_ascii_lowercase());
            } else if !s.ends_with('_') && !s.is_empty() {
                s.push('_');
            }
        }
        let s = s.trim_matches('_').to_string();
        if s.is_empty() {
            "route".to_string()
        } else {
            s
        }
    };
    let base = if base.len() > 24 { base[..24].to_string() } else { base };
    if seen.insert(base.clone()) {
        return base;
    }
    for n in 2.. {
        let cand = format!("{base}_{n}");
        if seen.insert(cand.clone()) {
            return cand;
        }
    }
    unreachable!()
}

fn collect_refs_expr(e: &Expr, out: &mut BTreeSet<String>) {
    match e {
        Expr::Id(n, _) => {
            out.insert(n.clone());
        }
        Expr::Member(o, _, _) | Expr::Unary(_, o) | Expr::Spread(o) | Expr::Typed(o, _) | Expr::Try(o) => {
            collect_refs_expr(o, out)
        }
        Expr::Index(o, i) | Expr::Bin(_, o, i) | Expr::Else(o, i) => {
            collect_refs_expr(o, out);
            collect_refs_expr(i, out);
        }
        Expr::Call(c, args) => {
            collect_refs_expr(c, out);
            for a in args {
                collect_refs_expr(a, out);
            }
        }
        Expr::Cond(c, a, b) => {
            collect_refs_expr(c, out);
            collect_refs_expr(a, out);
            collect_refs_expr(b, out);
        }
        Expr::Array(xs) => {
            for x in xs {
                collect_refs_expr(x, out);
            }
        }
        Expr::Object(fs) => {
            for (_, x) in fs {
                collect_refs_expr(x, out);
            }
        }
        Expr::Tpl(ps) => {
            for p in ps {
                if let TplE::Code(c) = p {
                    collect_refs_expr(c, out);
                }
            }
        }
        Expr::Lambda(_, _, _, b) => collect_refs_expr(b, out),
        Expr::Block(ss) => collect_refs_stmts(ss, out),
        _ => {}
    }
}

fn collect_refs_stmts(ss: &[Stmt], out: &mut BTreeSet<String>) {
    for s in ss {
        match s {
            Stmt::Let(_, e, _) | Stmt::Expr(e, _) | Stmt::Return(Some(e)) => collect_refs_expr(e, out),
            Stmt::Assign(a, _, b, _) => {
                collect_refs_expr(a, out);
                collect_refs_expr(b, out);
            }
            Stmt::If(c, t, e) => {
                collect_refs_expr(c, out);
                collect_refs_stmts(t, out);
                if let Some(e) = e {
                    collect_refs_stmts(e, out);
                }
            }
            Stmt::For(_, it, b, _) | Stmt::While(it, b) => {
                collect_refs_expr(it, out);
                collect_refs_stmts(b, out);
            }
            Stmt::Atomic(b, _) => collect_refs_stmts(b, out),
            _ => {}
        }
    }
}

fn collect_refs_nodes(ns: &[Node], skip_routes: Option<&HashSet<Pos>>, out: &mut BTreeSet<String>) {
    for n in ns {
        match n {
            Node::Route { body, pos, .. } => {
                if skip_routes.is_some_and(|s| s.contains(pos)) {
                    continue;
                }
                collect_refs_nodes(body, skip_routes, out);
            }
            Node::El(el) => {
                out.insert(el.tag.clone());
                if let Some(t) = &el.text {
                    collect_refs_expr(t, out);
                }
                for a in el.attrs.iter().chain(el.pseudo.iter().flat_map(|p| p.1.iter())) {
                    collect_refs_expr(&a.val, out);
                }
                collect_refs_nodes(&el.children, skip_routes, out);
            }
            Node::Task(ss, _) => collect_refs_stmts(ss, out),
            Node::Timer { ms, body, .. } | Node::Watch { on: ms, body, .. } => {
                collect_refs_expr(ms, out);
                collect_refs_stmts(body, out);
            }
            Node::Shortcut { act, .. } => collect_refs_expr(act, out),
            Node::Let(_, e, _) => collect_refs_expr(e, out),
            Node::If(c, a, b, _) => {
                collect_refs_expr(c, out);
                collect_refs_nodes(a, skip_routes, out);
                collect_refs_nodes(b, skip_routes, out);
            }
            Node::For { iter, key, virt, body, .. } => {
                collect_refs_expr(iter, out);
                if let Some(k) = key {
                    collect_refs_expr(k, out);
                }
                for e in virt.iter().flat_map(|v| v.size.iter().chain(&v.sticky)) {
                    collect_refs_expr(e, out);
                }
                collect_refs_nodes(body, skip_routes, out);
            }
            Node::Start(_) => {}
        }
    }
}

fn collect_refs_body(b: &Body, skip_routes: Option<&HashSet<Pos>>, out: &mut BTreeSet<String>) {
    for it in &b.items {
        match it {
            Item::State { init: e, .. } | Item::Derive { expr: e, .. } | Item::Resource { expr: e, .. } => {
                collect_refs_expr(e, out);
            }
            Item::Func { body, .. } => collect_refs_stmts(body, out),
            Item::Component { body, .. } => collect_refs_body(body, None, out),
            _ => {}
        }
    }
    collect_refs_nodes(&b.view, skip_routes, out);
}

fn count_nodes_and_heavy(ns: &[Node]) -> (usize, bool) {
    let mut count = 0usize;
    let mut heavy = false;
    for n in ns {
        count += 1;
        match n {
            Node::El(el) => {
                if HEAVY_TAGS.contains(&el.tag.as_str()) {
                    heavy = true;
                }
                let (c, h) = count_nodes_and_heavy(&el.children);
                count += c;
                heavy |= h;
            }
            Node::If(_, a, b, _) => {
                let (c1, h1) = count_nodes_and_heavy(a);
                let (c2, h2) = count_nodes_and_heavy(b);
                count += c1 + c2;
                heavy |= h1 || h2;
            }
            Node::For { body, .. } | Node::Route { body, .. } => {
                let (c, h) = count_nodes_and_heavy(body);
                count += c;
                heavy |= h;
            }
            _ => {}
        }
    }
    (count, heavy)
}

/// Finds top-level `Node::Route` arms that have no enclosing local bindings (`Node::Let` or `Node::For`).
fn find_eligible_routes<'a>(ns: &'a [Node], out: &mut Vec<(&'a str, Pos, &'a [Node])>) {
    let mut saw_let = false;
    for n in ns {
        match n {
            Node::Let(..) => saw_let = true,
            Node::Route { pattern, body, pos, .. } if !saw_let => {
                out.push((pattern.as_str(), *pos, body.as_slice()));
            }
            Node::El(el) if !saw_let => find_eligible_routes(&el.children, out),
            Node::If(_, a, b, _) if !saw_let => {
                find_eligible_routes(a, out);
                find_eligible_routes(b, out);
            }
            _ => {}
        }
    }
}

/// Collects names declared locally inside a component (`params` + local `items`).
fn comp_locals(params: &[String], cbody: &Body) -> HashSet<String> {
    let mut locals: HashSet<String> = params.iter().cloned().collect();
    for it in &cbody.items {
        match it {
            Item::State { name, .. }
            | Item::Derive { name, .. }
            | Item::Resource { name, .. }
            | Item::Func { name, .. }
            | Item::Component { name, .. } => {
                locals.insert(name.clone());
            }
            _ => {}
        }
    }
    locals
}

/// Plans which `route` arms (at top level or inside root-mounted shell components) to split into
/// lazy ES module chunks, and which top-level `component` / `fn` / `action` declarations each chunk
/// exclusively owns.
pub fn plan(
    body: &Body,
    server_only: &HashSet<String>,
    worker_fns: &HashSet<String>,
    wasm_roots: &HashSet<String>,
) -> Plan {
    let mut eligible = Vec::new();
    find_eligible_routes(&body.view, &mut eligible);

    // Also find eligible `route` arms inside top-level shell components reachable from `body.view`
    // (outside any top-level `route`), provided each route arm does not reference any local param
    // or local item of its enclosing component.
    let top_route_pos: HashSet<Pos> = eligible.iter().map(|(_, p, _)| *p).collect();
    let mut top_view_refs = BTreeSet::new();
    collect_refs_nodes(&body.view, Some(&top_route_pos), &mut top_view_refs);
    let comp_map: HashMap<&str, (&[String], &Body)> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Component { name, params, body: cbody, .. } => Some((name.as_str(), (params.as_slice(), cbody))),
            _ => None,
        })
        .collect();
    let mut shell_comps: HashSet<String> = HashSet::new();
    let mut work: Vec<String> = top_view_refs.into_iter().filter(|n| comp_map.contains_key(n.as_str())).collect();
    while let Some(cname) = work.pop() {
        if !shell_comps.insert(cname.clone()) {
            continue;
        }
        if let Some(&(params, cbody)) = comp_map.get(cname.as_str()) {
            let locals = comp_locals(params, cbody);
            let mut found = Vec::new();
            find_eligible_routes(&cbody.view, &mut found);
            let mut found_pos = HashSet::new();
            for (pat, pos, rbody) in found {
                let mut rrefs = BTreeSet::new();
                collect_refs_nodes(rbody, None, &mut rrefs);
                // Safe to split only if the route body captures no local param/item and uses no slot.
                if rrefs.iter().all(|r| !locals.contains(r) && r != "slot") {
                    found_pos.insert(pos);
                    eligible.push((pat, pos, rbody));
                }
            }
            let mut child_refs = BTreeSet::new();
            collect_refs_nodes(&cbody.view, Some(&found_pos), &mut child_refs);
            for r in child_refs {
                if comp_map.contains_key(r.as_str()) && !shell_comps.contains(&r) {
                    work.push(r);
                }
            }
        }
    }

    if eligible.is_empty() {
        return Plan::default();
    }
    let all_route_pos: HashSet<Pos> = eligible.iter().map(|(_, p, _)| *p).collect();
    // Candidate splittable top-level items: components and client-side fns/actions.
    // Keep shell components (that host routes) and server/worker/wasm/push-handler/lifecycle items in the shell.
    let mut movable: BTreeSet<String> = BTreeSet::new();
    let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for it in &body.items {
        match it {
            Item::Component { name, body: cbody, .. } => {
                let is_shell_host = shell_comps.contains(name);
                if !is_shell_host {
                    movable.insert(name.clone());
                }
                let mut refs = BTreeSet::new();
                collect_refs_body(cbody, is_shell_host.then_some(&all_route_pos), &mut refs);
                deps.insert(name.clone(), refs);
            }
            Item::Func { name, body: fbody, thread, .. }
                if !server_only.contains(name)
                    && !worker_fns.contains(name)
                    && !wasm_roots.contains(name)
                    && !name.starts_with("on$")
                    && matches!(*thread, 0..=2 | 11 | 12) =>
            {
                movable.insert(name.clone());
                let mut refs = BTreeSet::new();
                collect_refs_stmts(fbody, &mut refs);
                deps.insert(name.clone(), refs);
            }
            _ => {}
        }
    }
    let closure = |seeds: &BTreeSet<String>| -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<String> = seeds.iter().filter(|n| movable.contains(*n)).cloned().collect();
        while let Some(n) = stack.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            if let Some(ds) = deps.get(&n) {
                for d in ds {
                    if movable.contains(d) && !seen.contains(d) {
                        stack.push(d.clone());
                    }
                }
            }
        }
        seen
    };
    // Shell roots: all non-route view nodes + all non-movable top-level items (state, derive, resource, shell comps, etc.).
    let mut shell_seeds = BTreeSet::new();
    collect_refs_nodes(&body.view, Some(&all_route_pos), &mut shell_seeds);
    for it in &body.items {
        match it {
            Item::State { init: e, .. } | Item::Derive { expr: e, .. } | Item::Resource { expr: e, .. } => {
                collect_refs_expr(e, &mut shell_seeds);
            }
            Item::Func { name, body: fbody, .. } if !movable.contains(name) => {
                collect_refs_stmts(fbody, &mut shell_seeds);
            }
            Item::Component { name, .. } if !movable.contains(name) => {
                if let Some(ds) = deps.get(name) {
                    shell_seeds.extend(ds.iter().cloned());
                }
            }
            _ => {}
        }
    }
    let shell_reach = closure(&shell_seeds);
    // Per-route transitive reachability.
    let mut route_reach: Vec<BTreeSet<String>> = Vec::with_capacity(eligible.len());
    for (_, _, rbody) in &eligible {
        let mut seeds = BTreeSet::new();
        collect_refs_nodes(rbody, None, &mut seeds);
        route_reach.push(closure(&seeds));
    }
    // An item is owned by route `k` iff not in `shell_reach` and reachable from ONLY route `k`.
    let mut per_route_owned: Vec<BTreeSet<String>> = vec![BTreeSet::new(); eligible.len()];
    for name in &movable {
        if shell_reach.contains(name) {
            continue;
        }
        let mut owner: Option<usize> = None;
        let mut shared = false;
        for (k, r) in route_reach.iter().enumerate() {
            if r.contains(name) {
                if owner.is_some() {
                    shared = true;
                    break;
                }
                owner = Some(k);
            }
        }
        if let (Some(k), false) = (owner, shared) {
            per_route_owned[k].insert(name.clone());
        }
    }
    // Filter to routes worth splitting: owns >= 1 exclusive component (or >= 1 exclusive fn + >= 4 nodes),
    // or >= 8 AST nodes, or uses a heavy widget. Only activate splitting when at least one non-home
    // route (or >= 2 routes total) qualifies, so a tiny app with only `/` doesn't pay an extra fetch.
    let comp_stats: HashMap<String, (usize, bool)> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Component { name, body: cbody, .. } => Some((name.clone(), count_nodes_and_heavy(&cbody.view))),
            _ => None,
        })
        .collect();
    let single_route = eligible.len() == 1;
    let mut candidates = Vec::new();
    for ((pattern, pos, rbody), owned) in eligible.into_iter().zip(per_route_owned) {
        let (mut node_count, mut heavy) = count_nodes_and_heavy(rbody);
        let mut owns_comp = false;
        for n in &owned {
            if let Some(&(c, h)) = comp_stats.get(n) {
                owns_comp = true;
                node_count += c;
                heavy |= h;
            }
        }
        let worth = if single_route {
            heavy || node_count >= 8
        } else {
            owns_comp || heavy || node_count >= 8 || (!owned.is_empty() && node_count >= 6)
        };
        if !worth {
            continue;
        }
        candidates.push((pattern, pos, owned));
    }
    let has_non_home = candidates.iter().any(|(pat, _, _)| *pat != "/");
    if candidates.is_empty() || (!has_non_home && candidates.len() < 2) {
        return Plan::default();
    }
    let mut plan = Plan::default();
    let mut seen_slugs = HashSet::new();
    for (pattern, pos, owned) in candidates {
        let idx = plan.routes.len();
        for name in &owned {
            plan.owned_by.insert(name.clone(), idx);
        }
        plan.by_pos.insert(pos, idx);
        plan.routes.push(RouteSplit {
            slug: slug_of(pattern, &mut seen_slugs),
            owned_items: owned,
            is_home: pattern == "/",
        });
    }
    plan
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_ident_cont(b: u8) -> bool {
    is_ident_start(b) || b.is_ascii_digit()
}

/// Collects every non-property identifier token in JS source (skipping strings, comments, and `.prop`).
pub fn referenced_idents(js: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bs = js.as_bytes();
    let n = bs.len();
    let mut i = 0;
    let mut prev: u8 = 0;
    while i < n {
        let b = bs[i];
        if b == b'"' || b == b'\'' {
            i += 1;
            while i < n && bs[i] != b {
                if bs[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            if i < n {
                i += 1;
            }
            prev = b;
            continue;
        }
        if b == b'`' {
            i += 1;
            let mut depth = 0usize;
            while i < n {
                if bs[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if depth == 0 && bs[i] == b'`' {
                    i += 1;
                    break;
                }
                if bs[i] == b'$' && i + 1 < n && bs[i + 1] == b'{' {
                    depth += 1;
                    i += 2;
                    // Collect idents inside template interpolation conservatively by continuing.
                    let start = i;
                    let mut brace = 1usize;
                    while i < n && brace > 0 {
                        if bs[i] == b'\\' {
                            i += 2;
                            continue;
                        }
                        if bs[i] == b'"' || bs[i] == b'\'' {
                            let q = bs[i];
                            i += 1;
                            while i < n && bs[i] != q {
                                if bs[i] == b'\\' {
                                    i += 1;
                                }
                                i += 1;
                            }
                            if i < n {
                                i += 1;
                            }
                            continue;
                        }
                        if bs[i] == b'{' {
                            brace += 1;
                        } else if bs[i] == b'}' {
                            brace -= 1;
                        }
                        i += 1;
                    }
                    let inner = &js[start..i.saturating_sub(1)];
                    out.extend(referenced_idents(inner));
                    depth -= 1;
                    continue;
                }
                i += 1;
            }
            prev = b'`';
            continue;
        }
        if b == b'/' && i + 1 < n && bs[i + 1] == b'/' {
            i += 2;
            while i < n && bs[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < n && bs[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(bs[i] == b'*' && bs[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
            continue;
        }
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < n && is_ident_cont(bs[i]) {
                i += 1;
            }
            if prev != b'.' {
                out.insert(js[start..i].to_string());
            }
            prev = b'a';
            continue;
        }
        if !b.is_ascii_whitespace() {
            prev = b;
        }
        i += 1;
    }
    out
}

/// Rewrites standalone identifier reads of `own` and `cur` (reactive core's live mutable globals)
/// inside chunk-exclusive runtime parts to `__M.own` and `__M.cur`.
pub fn rewrite_core_live(js: &str) -> String {
    if !js.contains("own") && !js.contains("cur") {
        return js.to_string();
    }
    let mut out = String::with_capacity(js.len() + 32);
    let bs = js.as_bytes();
    let n = bs.len();
    let mut i = 0;
    let mut prev: u8 = 0;
    while i < n {
        let b = bs[i];
        if b == b'"' || b == b'\'' || b == b'`' {
            let start = i;
            i += 1;
            while i < n && bs[i] != b {
                if bs[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            if i < n {
                i += 1;
            }
            out.push_str(&js[start..i]);
            prev = b;
            continue;
        }
        if b == b'/' && i + 1 < n && bs[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < n && bs[i] != b'\n' {
                i += 1;
            }
            out.push_str(&js[start..i]);
            continue;
        }
        if b == b'/' && i + 1 < n && bs[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < n && !(bs[i] == b'*' && bs[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
            out.push_str(&js[start..i]);
            continue;
        }
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < n && is_ident_cont(bs[i]) {
                i += 1;
            }
            let word = &js[start..i];
            // Check next non-whitespace char: if `:`, it's an object key (`{own: ...}`), not a read.
            let mut j = i;
            while j < n && bs[j].is_ascii_whitespace() {
                j += 1;
            }
            let is_obj_key = j < n && bs[j] == b':' && (j + 1 >= n || bs[j + 1] != b':');
            if prev != b'.' && !is_obj_key && (word == "own" || word == "cur") {
                out.push_str("__M.");
                out.push_str(word);
            } else {
                out.push_str(word);
            }
            prev = b'a';
            continue;
        }
        let ch = js[i..].chars().next().unwrap();
        out.push(ch);
        if !b.is_ascii_whitespace() {
            prev = b;
        }
        i += ch.len_utf8();
    }
    out
}

/// Extracts top-level declared JS identifiers (`let a=...`, `const a=...`, `function a(...)`)
/// from a shell runtime or program script so `__M` only exports names that actually exist.
pub fn top_level_decls(js: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bs = js.as_bytes();
    let n = bs.len();
    let mut i = 0;
    let mut depth: i32 = 0;
    while i < n {
        let b = bs[i];
        if b == b'"' || b == b'\'' || b == b'`' {
            i += 1;
            while i < n && bs[i] != b {
                if bs[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            if i < n {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < n && bs[i + 1] == b'/' {
            i += 2;
            while i < n && bs[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < n && bs[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(bs[i] == b'*' && bs[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
            continue;
        }
        if b == b'{' || b == b'(' || b == b'[' {
            depth += 1;
            i += 1;
            continue;
        }
        if b == b'}' || b == b')' || b == b']' {
            depth -= 1;
            i += 1;
            continue;
        }
        if depth == 0 && is_ident_start(b) {
            let start = i;
            i += 1;
            while i < n && is_ident_cont(bs[i]) {
                i += 1;
            }
            let kw = &js[start..i];
            if matches!(kw, "const" | "let" | "var" | "function" | "async") {
                if kw == "async" {
                    while i < n && bs[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    let s2 = i;
                    while i < n && is_ident_cont(bs[i]) {
                        i += 1;
                    }
                    if &js[s2..i] != "function" {
                        continue;
                    }
                }
                // Parse one or more comma-separated bindings (for `let a=...,b=...;` in runtime!).
                loop {
                    while i < n && bs[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if i < n && is_ident_start(bs[i]) {
                        let ns = i;
                        i += 1;
                        while i < n && is_ident_cont(bs[i]) {
                            i += 1;
                        }
                        out.insert(js[ns..i].to_string());
                    }
                    if kw == "function" || kw == "async" {
                        break;
                    }
                    // Advance past initializer at depth 0 until `,` or `;` or `\n`.
                    let mut d = 0i32;
                    while i < n {
                        let c = bs[i];
                        if c == b'"' || c == b'\'' || c == b'`' {
                            i += 1;
                            while i < n && bs[i] != c {
                                if bs[i] == b'\\' {
                                    i += 1;
                                }
                                i += 1;
                            }
                            if i < n {
                                i += 1;
                            }
                            continue;
                        }
                        if c == b'{' || c == b'(' || c == b'[' {
                            d += 1;
                        } else if c == b'}' || c == b')' || c == b']' {
                            d -= 1;
                        } else if d == 0 && (c == b',' || c == b';' || c == b'\n') {
                            break;
                        }
                        i += 1;
                    }
                    if i < n && bs[i] == b',' {
                        i += 1;
                        continue;
                    }
                    break;
                }
            }
            continue;
        }
        i += 1;
    }
    out
}
