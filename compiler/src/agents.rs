//! Pages that agents can use. The compiler knows every action, field, route
//! and call by name, so it says so in what it builds:
//!
//! - anything with a handler or a binding carries `data-mote="name"`: the
//!   action a press runs (`add`), the state a field writes (`draft`), or
//!   `set-open` for a handler that only assigns;
//! - the page holds one block, `<script type="application/json"
//!   id="mote-agent">`, that lists the routes, actions (with their
//!   parameters), state, the marked controls and the back end's calls;
//! - a built app has the same as `agent.json`, and as prose in `llms.txt`.
//!
//! `agents.mote` beside the entry is the author's word on top of that:
//!
//! ```text
//! about "A todo list: add items, tick them off, clear the done ones."
//! action add "Adds what is in `draft` as a new item. Type into draft first."
//! action wipe hidden                  left out of what agents are told
//! state draft "The title being typed."
//! route "/about" "Who made this."
//! server quote "Prices a job; slow, call it once."
//! model Message "What was said in a room; newest last."
//! note "Nothing here is destructive except `clear`."
//! flow "Add a todo"
//!   "type the title into draft"
//!   "press add"
//! ```
//!
//! Each name is checked against the program, so the notes cannot drift from it.
//! `app "Name" agents=off` leaves all of it out.

use crate::ast::*;
use crate::diag::Diag;

/// A JSON string. `diag::json_str` writes `<` as `\x3c`, which JavaScript reads and JSON does not:
/// what is written here is read by `JSON.parse` (the page's block has its `<` made `\u003c` in build.rs).
fn json_str(s: &str) -> String {
    crate::diag::json_plain(s)
}
use std::path::Path;

/// What the program itself says, read before the kit is added to it.
#[derive(Default)]
pub struct Survey {
    routes: Vec<String>,
    /// Name, parameters (name and type), and for a `server fn`: what it gives, who may call it, whether it is live.
    actions: Vec<(String, Vec<(String, String)>)>,
    server: Vec<(String, Vec<(String, String)>, String, Option<String>, bool)>,
    /// Name, type, whether it is kept.
    state: Vec<(String, String, bool)>,
    models: Vec<ModelSaid>,
    /// `shortcut` lines: the chords, the action they run (none: a block), and whether they are
    /// heard while a field has the caret.
    shortcuts: Vec<(String, Option<String>, bool)>,
}

/// A model, as an agent is told of it: its fields (what the page may see of them), and
/// each operation the page may ask for with what it takes, gives, and who may.
struct ModelSaid {
    name: String,
    local: bool,
    fields: Vec<(String, String)>,
    calls: Vec<(&'static str, &'static str, String, String)>,
}

/// The author's notes (`agents.mote`).
#[derive(Default)]
pub struct Notes {
    about: Option<String>,
    /// Kind, name, what is said of it, whether it is hidden.
    said: Vec<(String, String, Option<String>, bool)>,
    notes: Vec<String>,
    flows: Vec<(String, Vec<String>)>,
}

pub fn ty(t: &Ty) -> String {
    match t {
        Ty::Name(n, _) => n.clone(),
        Ty::Array(t) => format!("{}[]", ty(t)),
        Ty::Opt(t) => format!("{}?", ty(t)),
        Ty::Record(fs) => {
            format!("{{{}}}", fs.iter().map(|(k, t)| format!("{k}: {}", ty(t))).collect::<Vec<_>>().join(", "))
        }
        Ty::Unknown => "json".into(),
    }
}

/// The type a first value shows, where none is written.
fn guess(e: &Expr) -> String {
    match e {
        Expr::Num(_) => "number".into(),
        Expr::Str(_) | Expr::Tpl(_) => "string".into(),
        Expr::Bool(_) => "bool".into(),
        Expr::Typed(_, t) => ty(t),
        Expr::Array(_) => "list".into(),
        Expr::Object(_) => "record".into(),
        _ => "json".into(),
    }
}

fn routes(ns: &[Node], out: &mut Vec<String>) {
    for n in ns {
        match n {
            Node::Route { pattern, body, .. } => {
                if !out.contains(pattern) {
                    out.push(pattern.clone());
                }
                routes(body, out);
            }
            Node::El(el) => routes(&el.children, out),
            Node::If(_, a, b, _) => {
                routes(a, out);
                routes(b, out);
            }
            Node::For { body, .. } => routes(body, out),
            _ => {}
        }
    }
}

/// The `shortcut` lines of these nodes and under them, each said once.
fn shortcuts(ns: &[Node], out: &mut Vec<(String, Option<String>, bool)>) {
    for n in ns {
        match n {
            Node::Shortcut { chords, act, fields, .. } => {
                let runs = match act {
                    Expr::Id(a, _) => Some(a.clone()),
                    Expr::Call(c, _) => match &**c {
                        Expr::Id(a, _) => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                let one = (chords.to_lowercase(), runs, *fields);
                if !out.contains(&one) {
                    out.push(one);
                }
            }
            Node::El(el) => shortcuts(&el.children, out),
            Node::If(_, a, b, _) => {
                shortcuts(a, out);
                shortcuts(b, out);
            }
            Node::Route { body, .. } | Node::For { body, .. } => shortcuts(body, out),
            _ => {}
        }
    }
}

impl Survey {
    /// The paths of the page's `route` blocks, as written.
    pub fn route_paths(&self) -> &[String] {
        &self.routes
    }
}

pub fn survey(body: &Body, schema: &crate::model::Schema) -> Survey {
    let mut s = Survey::default();
    routes(&body.view, &mut s.routes);
    shortcuts(&body.view, &mut s.shortcuts);
    for m in &schema.models {
        let fields = m
            .fields
            .iter()
            .filter(|f| !f.hidden)
            .map(|f| (f.name.clone(), format!("{}{}", ty(&f.ty), if f.opt { "?" } else { "" })))
            .collect();
        let n = &m.name;
        let calls = [
            ("get", "[key]", format!("{n}?")),
            ("one", "[filter]", format!("{n}?")),
            ("find", "[filter, {order, limit, last, after, with}]", format!("{n}[]")),
            ("count", "[filter]", "number".to_string()),
            ("has", "[filter]", "bool".to_string()),
            (
                "search",
                "[words, filter, {order, limit, after, snippet: {field, around, mark}}]",
                format!("({n} & {{rank: number, snippet: string}})[]"),
            ),
            ("searchCount", "[words, filter]", "number".to_string()),
            ("add", "[row]", n.clone()),
            ("addAll", "[rows]", format!("{n}[]")),
            ("set", "[key, changes]", n.clone()),
            ("setAll", "[filter, changes]", "number".to_string()),
            ("take", "[filter, changes, {order}]", format!("{n}?")),
            ("put", "[row, changes]", n.clone()),
            ("del", "[key or filter]", "number".to_string()),
        ]
        .into_iter()
        .filter(|c| m.open(c.0) && !(crate::model::SEARCHES.contains(&c.0) && m.fulltext.is_empty()))
        .map(|(op, takes, gives)| {
            let who = m.rules.get(crate::model::Info::rule_of(op)).map(|r| r.1.clone()).unwrap_or_default();
            (op, takes, gives, who)
        })
        .collect();
        s.models.push(ModelSaid { name: m.name.clone(), local: m.local, fields, calls });
    }
    for it in &body.items {
        match it {
            Item::State { name, ty: t, init, persist, .. } => {
                s.state.push((name.clone(), t.as_ref().map(ty).unwrap_or_else(|| guess(init)), *persist))
            }
            Item::Func { name, params, types, ret, pure, thread, requires, .. } => {
                let ps: Vec<(String, String)> = params
                    .iter()
                    .zip(types)
                    .map(|(p, t)| (p.clone(), t.as_ref().map(ty).unwrap_or_else(|| "json".into())))
                    .collect();
                if *thread >= 5 || requires.as_deref() == Some("peer") {
                    // (A model's hook, a `server start`, a `server every`: the back end's own, and nothing a page or an agent calls.)
                } else if *thread >= 3 {
                    let gives = ret.as_ref().map(ty).unwrap_or_else(|| "json".into());
                    s.server.push((name.clone(), ps, gives, requires.clone(), *thread == 4));
                } else if !*pure && !name.starts_with("on$") {
                    s.actions.push((name.clone(), ps));
                }
            }
            Item::Component { body, .. } => {
                routes(&body.view, &mut s.routes);
                shortcuts(&body.view, &mut s.shortcuts);
            }
            _ => {}
        }
    }
    s
}

/// What a control is named for: the action its press runs, or the state it writes.
fn name_of(el: &El, params: &[String]) -> Option<(String, &'static str)> {
    let own = |n: &String| !params.contains(n);
    // A field is named for the state it writes, whatever else it does (Enter in it may run an action).
    for b in ["value", "checked"] {
        let Some(a) = el.attrs.iter().find(|a| a.name == b) else { continue };
        match &a.val {
            Expr::Id(n, _) if own(n) => return Some((n.clone(), "field")),
            Expr::Member(o, f, false) => {
                if let Expr::Id(n, _) = &**o {
                    if own(n) {
                        return Some((format!("{n}.{f}"), "field"));
                    }
                }
            }
            _ => {}
        }
    }
    for ev in ["press", "submit", "change", "input"] {
        let Some(a) = el.attrs.iter().find(|a| a.name == ev) else { continue };
        match &a.val {
            Expr::Id(n, _) if own(n) => return Some((n.clone(), "press")),
            Expr::Call(f, _) => {
                if let Expr::Id(n, _) = &**f {
                    if own(n) {
                        return Some((n.clone(), "press"));
                    }
                }
            }
            Expr::Block(ss) => {
                if let [Stmt::Assign(Expr::Id(n, _), ..)] = ss.as_slice() {
                    if own(n) {
                        return Some((format!("set-{n}"), "press"));
                    }
                }
            }
            _ => {}
        }
    }
    for b in ["on", "open"] {
        let Some(a) = el.attrs.iter().find(|a| a.name == b) else { continue };
        match &a.val {
            Expr::Id(n, _) if own(n) => return Some((n.clone(), "field")),
            Expr::Member(o, f, false) => {
                if let Expr::Id(n, _) = &**o {
                    if own(n) {
                        return Some((format!("{n}.{f}"), "field"));
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn mark_nodes(ns: &mut [Node], params: &[String], marks: &mut Vec<(String, &'static str)>) {
    for n in ns {
        match n {
            Node::El(el) => {
                if !el.attrs.iter().any(|a| a.name == "data-mote") {
                    if let Some((name, kind)) = name_of(el, params) {
                        if !marks.iter().any(|m| m.0 == name && m.1 == kind) {
                            marks.push((name.clone(), kind));
                        }
                        el.attrs.push(Attr { name: "data-mote".into(), pos: el.pos, val: Expr::Str(name) });
                    }
                }
                mark_nodes(&mut el.children, params, marks);
            }
            Node::Route { body, .. } | Node::For { body, .. } => mark_nodes(body, params, marks),
            Node::If(_, a, b, _) => {
                mark_nodes(a, params, marks);
                mark_nodes(b, params, marks);
            }
            _ => {}
        }
    }
}

/// Names every control in the program (`data-mote`), and says which names were given.
pub fn mark(body: &mut Body) -> Vec<(String, &'static str)> {
    let mut marks = Vec::new();
    mark_nodes(&mut body.view, &[], &mut marks);
    for it in &mut body.items {
        if let Item::Component { params, body, .. } = it {
            // (Inside a component a handler that is one of its own props says nothing:
            // the name is given where the component is used.)
            let mut inner = Vec::new();
            mark_nodes(&mut body.view, params, &mut inner);
            for m in inner {
                if !marks.contains(&m) {
                    marks.push(m);
                }
            }
        }
    }
    marks
}

/// The words of a line: bare words, and strings in double quotes.
fn words(line: &str) -> Option<Vec<(bool, String)>> {
    let c: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_whitespace() {
            i += 1;
        } else if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            break;
        } else if c[i] == '"' {
            let mut s = String::new();
            i += 1;
            loop {
                match c.get(i) {
                    None => return None,
                    Some('"') => break,
                    Some('\\') if i + 1 < c.len() => {
                        s.push(if c[i + 1] == 'n' { '\n' } else { c[i + 1] });
                        i += 1;
                    }
                    Some(ch) => s.push(*ch),
                }
                i += 1;
            }
            i += 1;
            out.push((true, s));
        } else {
            let mut s = String::new();
            while i < c.len() && !c[i].is_whitespace() {
                s.push(c[i]);
                i += 1;
            }
            out.push((false, s));
        }
    }
    Some(out)
}

/// Reads `agents.mote` beside the entry, if there is one, and checks its names against the program.
pub fn read(dir: Option<&Path>, s: &Survey, errs: &mut Vec<Diag>, sources: &mut Vec<std::path::PathBuf>) -> Notes {
    let mut n = Notes::default();
    let Some(path) = dir.map(|d| d.join("agents.mote")) else { return n };
    let Ok(text) = std::fs::read_to_string(&path) else { return n };
    sources.push(path.clone());
    let mut bad = |line: usize, msg: &str, fix: &str| {
        let mut d = Diag::new((line as u32 + 1, 1), "H099", msg).fix(fix);
        d.file = path.display().to_string();
        errs.push(d);
    };
    for (i, line) in text.lines().enumerate() {
        let Some(ws) = words(line) else {
            bad(i, "a string is not closed", "close it with \"");
            continue;
        };
        if ws.is_empty() {
            continue;
        }
        let indented = line.starts_with(' ');
        let text_at = |k: usize| ws.get(k).filter(|w| w.0).map(|w| w.1.clone());
        if indented {
            match (n.flows.last_mut(), text_at(0)) {
                (Some(f), Some(step)) => f.1.push(step),
                _ => bad(
                    i,
                    "an indented line is a step of the `flow` above it, as a string",
                    "flow \"Name\", then each step as \"…\" indented under it",
                ),
            }
            continue;
        }
        let kind = ws[0].1.as_str();
        match kind {
            "about" | "note" | "flow" => match text_at(1) {
                Some(t) if kind == "about" => n.about = Some(t),
                Some(t) if kind == "note" => n.notes.push(t),
                Some(t) => n.flows.push((t, Vec::new())),
                None => bad(i, &format!("`{kind}` takes a string"), &format!("{kind} \"…\"")),
            },
            "action" | "state" | "server" | "route" | "model" => {
                let Some((quoted, name)) = ws.get(1).cloned() else {
                    bad(i, &format!("`{kind}` needs a name"), &format!("{kind} name \"what it is for\""));
                    continue;
                };
                let known = match kind {
                    "action" => s.actions.iter().any(|a| a.0 == name),
                    "state" => s.state.iter().any(|a| a.0 == name),
                    "server" => s.server.iter().any(|a| a.0 == name),
                    "model" => s.models.iter().any(|m| m.name == name),
                    _ => quoted && s.routes.contains(&name),
                };
                if !known {
                    let have: Vec<&str> = match kind {
                        "action" => s.actions.iter().map(|a| a.0.as_str()).collect(),
                        "state" => s.state.iter().map(|a| a.0.as_str()).collect(),
                        "server" => s.server.iter().map(|a| a.0.as_str()).collect(),
                        "model" => s.models.iter().map(|m| m.name.as_str()).collect(),
                        _ => s.routes.iter().map(|a| a.as_str()).collect(),
                    };
                    bad(i, &format!("the program has no {kind} `{name}`"), &format!("it has: {}", have.join(" ")));
                    continue;
                }
                let hidden = ws.iter().skip(2).any(|w| !w.0 && w.1 == "hidden");
                n.said.push((kind.to_string(), name, text_at(2), hidden));
            }
            _ => bad(
                i,
                &format!("`{kind}` is not a line of agents.mote"),
                "lines: about, note, flow, action, state, server, model, route",
            ),
        }
    }
    n
}

fn said<'a>(n: &'a Notes, kind: &str, name: &str) -> (Option<&'a str>, bool) {
    n.said.iter().find(|s| s.0 == kind && s.1 == name).map(|s| (s.2.as_deref(), s.3)).unwrap_or((None, false))
}

fn params_json(ps: &[(String, String)]) -> String {
    let all: Vec<String> =
        ps.iter().map(|(n, t)| format!("{{\"name\":{},\"type\":{}}}", json_str(n), json_str(t))).collect();
    format!("[{}]", all.join(","))
}

const HOW: &str = "Every control carries data-mote: the action a press runs, the state a field writes, or set-NAME for a press that sets that state. Select with [data-mote=\"NAME\"]. Routes are addresses after #. In the page, `mote` drives it without a picture: `await mote.read()` is the page as a few lines of text, `await mote.press(\"add\")` and `mote.type(\"draft\", \"milk\")` act and come back when the page is at rest, with what changed; `mote.help()` lists the rest.";

/// Whether there is anything to tell: a page that only shows things says nothing.
pub fn empty(s: &Survey, n: &Notes, marks: &[(String, &'static str)]) -> bool {
    s.routes.is_empty()
        && s.actions.is_empty()
        && s.server.is_empty()
        && s.models.is_empty()
        && s.state.is_empty()
        && s.shortcuts.is_empty()
        && marks.is_empty()
        && n.about.is_none()
        && n.notes.is_empty()
        && n.flows.is_empty()
}

/// The block's JSON, and the same as prose (`llms.txt`).
pub fn describe(title: &str, s: &Survey, n: &Notes, marks: &[(String, &'static str)]) -> (String, String) {
    let note = |v: Option<&str>| v.map(|t| format!(",\"note\":{}", json_str(t))).unwrap_or_default();
    let mut j = format!("{{\"mote\":1,\"app\":{}", json_str(title));
    let mut t = format!("# {title}\n\n");
    if let Some(a) = &n.about {
        j.push_str(&format!(",\"about\":{}", json_str(a)));
        t.push_str(&format!("> {a}\n\n"));
    }
    j.push_str(&format!(",\"how\":{}", json_str(HOW)));
    t.push_str(&format!(
        "{HOW} The same as data: the `<script id=\"mote-agent\">` block in the page, and `agent.json` beside it.\n"
    ));
    for x in &n.notes {
        t.push_str(&format!("\n{x}\n"));
    }

    let mut all = Vec::new();
    let mut sec = String::new();
    for r in &s.routes {
        let (what, hidden) = said(n, "route", r);
        if !hidden {
            all.push(format!("{{\"path\":{}{}}}", json_str(r), note(what)));
            sec.push_str(&format!("- `#{r}`{}\n", what.map(|w| format!(": {w}")).unwrap_or_default()));
        }
    }
    if !all.is_empty() {
        j.push_str(&format!(",\"routes\":[{}]", all.join(",")));
        t.push_str(&format!("\n## Pages\n\n{sec}"));
    }

    let (mut all, mut sec) = (Vec::new(), String::new());
    for (name, ps) in &s.actions {
        let (what, hidden) = said(n, "action", name);
        if !hidden {
            let on_page = marks.iter().any(|m| m.0 == *name);
            all.push(format!(
                "{{\"name\":{},\"params\":{},\"control\":{on_page}{}}}",
                json_str(name),
                params_json(ps),
                note(what)
            ));
            let sig: Vec<String> = ps.iter().map(|(p, ty)| format!("{p}: {ty}")).collect();
            sec.push_str(&format!(
                "- `{name}({})`{}{}\n",
                sig.join(", "),
                if on_page { format!(" — press `[data-mote=\"{name}\"]`") } else { String::new() },
                what.map(|w| format!(": {w}")).unwrap_or_default()
            ));
        }
    }
    if !all.is_empty() {
        j.push_str(&format!(",\"actions\":[{}]", all.join(",")));
        t.push_str(&format!("\n## Actions\n\n{sec}"));
    }

    // The page's shortcuts: a chord a person presses, and an agent may too (or run the action).
    let (mut all, mut sec) = (Vec::new(), String::new());
    for (chords, runs, fields) in &s.shortcuts {
        if runs.as_ref().is_some_and(|a| said(n, "action", a).1) {
            continue;
        }
        all.push(format!(
            "{{\"keys\":{}{},\"fields\":{fields}}}",
            json_str(chords),
            runs.as_ref().map(|a| format!(",\"runs\":{}", json_str(a))).unwrap_or_default()
        ));
        sec.push_str(&format!(
            "- `{chords}`{}{}\n",
            runs.as_ref().map(|a| format!(": runs `{a}`")).unwrap_or_default(),
            if *fields { " (also while a field has the caret)" } else { "" }
        ));
    }
    if !all.is_empty() {
        j.push_str(&format!(",\"shortcuts\":[{}]", all.join(",")));
        t.push_str(&format!("\n## Shortcuts\n\nKeys the whole page hears while what declares them is shown; `mod` is the command key on Apple's machines and Ctrl elsewhere. In a field only Escape is heard, but for those marked.\n\n{sec}"));
    }

    let (mut all, mut sec) = (Vec::new(), String::new());
    for (name, ty, kept) in &s.state {
        let (what, hidden) = said(n, "state", name);
        if !hidden {
            let field = marks.iter().any(|m| m.1 == "field" && (m.0 == *name || m.0.starts_with(&format!("{name}."))));
            all.push(format!(
                "{{\"name\":{},\"type\":{},\"kept\":{kept},\"field\":{field}{}}}",
                json_str(name),
                json_str(ty),
                note(what)
            ));
            sec.push_str(&format!(
                "- `{name}`: {ty}{}{}{}\n",
                if *kept { ", kept between visits" } else { "" },
                if field { format!(" — a field, `[data-mote=\"{name}\"]`") } else { String::new() },
                what.map(|w| format!(": {w}")).unwrap_or_default()
            ));
        }
    }
    if !all.is_empty() {
        j.push_str(&format!(",\"state\":[{}]", all.join(",")));
        t.push_str(&format!("\n## State\n\n{sec}"));
    }

    let controls: Vec<String> = marks
        .iter()
        .filter(|m| !said(n, if m.1 == "field" { "state" } else { "action" }, m.0.trim_start_matches("set-")).1)
        .map(|m| format!("{{\"name\":{},\"is\":\"{}\"}}", json_str(&m.0), m.1))
        .collect();
    if !controls.is_empty() {
        j.push_str(&format!(",\"controls\":[{}]", controls.join(",")));
    }

    let (mut all, mut sec) = (Vec::new(), String::new());
    for (name, ps, gives, requires, live) in &s.server {
        let (what, hidden) = said(n, "server", name);
        if !hidden {
            all.push(format!(
                "{{\"name\":{},\"params\":{},\"gives\":{},\"call\":{}{}{}{}}}",
                json_str(name),
                params_json(ps),
                json_str(gives),
                json_str(&format!("POST /rpc/{name} with a JSON array of the arguments")),
                requires.as_ref().map(|r| format!(",\"requires\":{}", json_str(r))).unwrap_or_default(),
                if *live { ",\"live\":true" } else { "" },
                note(what)
            ));
            let sig: Vec<String> = ps.iter().map(|(p, ty)| format!("{p}: {ty}")).collect();
            sec.push_str(&format!(
                "- `POST /rpc/{name}` with `[{}]` gives {gives}{}{}\n",
                sig.join(", "),
                requires.as_ref().map(|r| format!(" (requires {r})")).unwrap_or_default(),
                what.map(|w| format!(": {w}")).unwrap_or_default()
            ));
        }
    }
    if !all.is_empty() {
        j.push_str(&format!(",\"server\":[{}]", all.join(",")));
        t.push_str(&format!("\n## The back end's calls\n\nThe body is a JSON array of the arguments; the answer is JSON. A call that fails answers 422 with why.\n\n{sec}"));
    }

    // The models: what is kept, and the operations the page (and so an agent) may ask for.
    let (mut all, mut sec) = (Vec::new(), String::new());
    for m in &s.models {
        let (what, hidden) = said(n, "model", &m.name);
        if hidden {
            continue;
        }
        let calls: Vec<String> = m
            .calls
            .iter()
            .map(|(op, takes, gives, who)| {
                let how = if m.local {
                    String::new()
                } else {
                    format!(
                        ",\"call\":{},\"may\":{}",
                        json_str(&format!("POST /rpc/{}.{op} with a JSON array of the arguments", m.name)),
                        json_str(who)
                    )
                };
                format!(
                    "{{\"name\":{},\"takes\":{},\"gives\":{}{how}}}",
                    json_str(op),
                    json_str(takes),
                    json_str(gives)
                )
            })
            .collect();
        all.push(format!(
            "{{\"name\":{},\"kept\":\"{}\",\"fields\":{},\"calls\":[{}]{}}}",
            json_str(&m.name),
            if m.local { "this browser" } else { "the back end" },
            params_json(&m.fields),
            calls.join(","),
            note(what)
        ));
        let fields: Vec<String> = m.fields.iter().map(|(f, t)| format!("{f}: {t}")).collect();
        sec.push_str(&format!(
            "\n**{}**, kept {}{}. Its fields: {}\n\n",
            m.name,
            if m.local { "in this browser (the page reads and writes it itself)" } else { "on the back end" },
            what.map(|w| format!(". {}", w.trim_end_matches('.'))).unwrap_or_default(),
            fields.join(", ")
        ));
        if !m.local && m.calls.is_empty() {
            sec.push_str("- closed to the page: only the back end's own code reaches it\n");
        }
        for (op, takes, gives, who) in m.calls.iter().filter(|_| !m.local) {
            sec.push_str(&format!("- `POST /rpc/{}.{op}` with `{takes}` gives {gives} ({who})\n", m.name));
        }
    }
    if !all.is_empty() {
        j.push_str(&format!(",\"models\":[{}]", all.join(",")));
        t.push_str(&format!("\n## Models\n\nA filter is a record of fields: a value, a list of values (any of them), null, or one of {{\"after\": v}}, {{\"before\": v}}, {{\"between\": [a, b]}}, {{\"startsWith\": text}}. A call the rules refuse answers 422 with why.\n{sec}"));
    }

    if !n.flows.is_empty() {
        let all: Vec<String> = n
            .flows
            .iter()
            .map(|(name, steps)| {
                format!(
                    "{{\"name\":{},\"steps\":[{}]}}",
                    json_str(name),
                    steps.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(",")
                )
            })
            .collect();
        j.push_str(&format!(",\"flows\":[{}]", all.join(",")));
        t.push_str("\n## How to\n");
        for (name, steps) in &n.flows {
            t.push_str(&format!("\n**{name}**\n\n"));
            for (i, s) in steps.iter().enumerate() {
                t.push_str(&format!("{}. {s}\n", i + 1));
            }
        }
    }
    if !n.notes.is_empty() {
        j.push_str(&format!(",\"notes\":[{}]", n.notes.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(",")));
    }
    j.push('}');
    (j, t)
}
