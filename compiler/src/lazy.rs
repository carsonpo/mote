//! When a page needs `re`'s engine, where that engine is a file of the build (`mote build`,
//! `mote dev`: build.rs, `Carry`) and not inside the page.
//!
//! A pattern runs where it is called, on the page, in a derive or a binding where nothing may
//! wait. So the engine has to be there before any code that can run one does, and the page should
//! not wait for it, nor fetch it, when no such code is about to run. What runs a pattern is
//! reached in one of two ways, and each has its answer:
//!
//! - From the page's own lines: a top-level `state`, `derive` or `resource`, a model's `check`,
//!   the markup outside every component, a fn nothing here is seen to call. These run when the
//!   page starts, or whenever they like. The page then waits for the engine before it starts
//!   (`start`): its head asks for the file as the page arrives, and its script goes on when it
//!   is here.
//! - From inside a component: its own declarations, its markup, its handlers, and the fns those
//!   call. Such a component is drawn under the engine's arrival (`gate`): wherever one is
//!   written, it is drawn as `if REQ()` draws, at once when the engine is here and the moment it
//!   arrives when not, and asking for it is what fetches it. Nothing of the component runs
//!   before. A component that only draws such components (`warm`) asks for the engine as it is
//!   drawn itself, so that it is on its way before the inner one needs it.
//!
//! That is sound because code runs only by being named: whatever runs a pattern was reached, name
//! by name, from the page's own lines (the page waited) or from a gated component's (it was
//! drawn after). A value that carries such a fn elsewhere was made by code that named it, which
//! had the engine by then; and the engine, once here, stays. Everything is read by name alone,
//! never by scope, so a local that shadows `re` or a fn only makes the answer more careful.
//! What cannot be placed (a fn that runs patterns and that nothing is seen to call) makes the
//! page wait.
//!
//! An `off fn` that runs a pattern has its worker make the engine before it is called, from the
//! module the page hands it (`re_fns`, and build.rs). The page reads it as any fn here: that it
//! is called through a worker is not seen, so a page whose patterns are all in `off fn`s waits
//! for the engine too, and the worker is handed the one the page fetched.

//!
//! The charsets battery (a `b.text` that reads a legacy multi-byte character set: Shift_JIS,
//! GBK, Big5, …) is placed the same way (`charsets`), as such a call cannot wait either: what
//! "runs one" is then a `.text(label)` whose label is not written out as one of the others'.

use crate::ast::*;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

/// What is looked for: `re`'s engine, or the charsets battery.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Re,
    Charsets,
}

thread_local! {
    static LOOK: Cell<Look> = const { Cell::new(Look::Re) };
}

/// Whether `b.text(label)` can be given a legacy multi-byte set's label: any label not written
/// out as a text (it is known when it runs), and one written out that names one of them.
pub fn label_may_be_multibyte(label: &Expr) -> bool {
    match label {
        Expr::Str(s) => crate::charset_labels::MULTI_BYTE_LABELS.contains(&s.trim().to_ascii_lowercase().as_str()),
        _ => true,
    }
}

/// Whether `x` reads bytes in a character set that may be a multi-byte one: `b.text(label)`
/// (not a namespace's `text`: `net.text(url)`, `fs.text(path)`, `pdf.text(…)`, `clipboard.text()`).
fn decodes(x: &Expr) -> bool {
    let Expr::Call(callee, args) = x else { return false };
    let Expr::Member(recv, m, _) = &**callee else { return false };
    m == "text"
        && args.len() == 1
        && !matches!(&**recv, Expr::Id(n, _) if matches!(n.as_str(), "net" | "fs" | "pdf" | "clipboard"))
        && label_may_be_multibyte(&args[0])
}

#[derive(Default, Debug)]
pub struct Lazy {
    /// The page's start waits for the engine.
    pub start: bool,
    /// The components drawn only once it is here.
    pub gate: HashSet<String>,
    /// The components that ask for it as they are drawn.
    pub warm: HashSet<String>,
}

/// What a stretch of code says: whether it runs a pattern itself, and every name in it.
#[derive(Default)]
struct Said {
    re: bool,
    ids: HashSet<String>,
}

impl Said {
    fn expr(&mut self, e: &Expr) {
        walk(e, &mut |x| self.one(x));
    }
    fn stmts(&mut self, ss: &[Stmt]) {
        walk_stmts(ss, &mut |x| self.one(x));
    }
    fn one(&mut self, x: &Expr) {
        match x {
            Expr::Member(o, _, _) if LOOK.get() == Look::Re && matches!(&**o, Expr::Id(n, _) if n == "re") => {
                self.re = true
            }
            Expr::Call(..) if LOOK.get() == Look::Charsets && decodes(x) => self.re = true,
            Expr::Id(n, _) => {
                self.ids.insert(n.clone());
            }
            _ => {}
        }
    }
    /// The markup's own code, and the components it draws: (name, whether it is always drawn
    /// when this markup is: not under an `if`, a `for` or a `route`).
    fn nodes(&mut self, ns: &[Node], always: bool, drawn: &mut Vec<(String, bool)>) {
        for n in ns {
            match n {
                Node::El(el) => {
                    if el.tag.starts_with(char::is_uppercase) {
                        drawn.push((el.tag.clone(), always));
                    }
                    if let Some(t) = &el.text {
                        self.expr(t);
                    }
                    for a in el.attrs.iter().chain(el.pseudo.iter().flat_map(|p| p.1.iter())) {
                        self.expr(&a.val);
                    }
                    self.nodes(&el.children, always, drawn);
                }
                Node::Task(ss, _) => self.stmts(ss),
                Node::Timer { ms, body, .. } | Node::Watch { on: ms, body, .. } => {
                    self.expr(ms);
                    self.stmts(body);
                }
                Node::Shortcut { act, .. } => self.expr(act),
                Node::Start(name) => {
                    self.ids.insert(name.clone());
                }
                Node::Let(_, e, _) => self.expr(e),
                Node::Route { attrs, body, .. } => {
                    for a in attrs {
                        self.expr(&a.val);
                    }
                    self.nodes(body, false, drawn);
                }
                Node::If(c, a, b, _) => {
                    self.expr(c);
                    self.nodes(a, false, drawn);
                    self.nodes(b, false, drawn);
                }
                Node::For { iter, key, virt, body, .. } => {
                    self.expr(iter);
                    if let Some(k) = key {
                        self.expr(k);
                    }
                    for e in virt.iter().flat_map(|v| v.size.iter().chain(&v.sticky)) {
                        self.expr(e);
                    }
                    self.nodes(body, false, drawn);
                }
            }
        }
    }
}

/// A component: what its own code says (its declarations, its markup, the components declared
/// inside it), and the components it draws.
#[derive(Default)]
struct Comp {
    said: Said,
    drawn: Vec<(String, bool)>,
}

/// Whether a fn is the page's: not the back end's by its own word (`server fn` and the rest,
/// `Item::Func::thread`), and not one only the back end reaches (`back`).
fn pages(name: &str, thread: u8, back: &HashSet<String>) -> bool {
    matches!(thread, 0..=2 | 11 | 12) && !back.contains(name)
}

/// Everything a component's body says, the components declared inside it too (they are drawn
/// only by it, so what they run is its own to wait for); each is also noted under its own name.
fn component(name: &str, body: &Body, back: &HashSet<String>, all: &mut HashMap<String, Comp>) {
    let mut c = Comp::default();
    for it in &body.items {
        match it {
            Item::State { init: e, .. } | Item::Derive { expr: e, .. } | Item::Resource { expr: e, .. } => {
                c.said.expr(e)
            }
            Item::Func { name, body, thread, .. } if pages(name, *thread, back) => c.said.stmts(body),
            Item::Component { name: inner, body, .. } => {
                component(inner, body, back, all);
                // (Its code is counted as this one's too.)
                c.drawn.push((inner.clone(), true));
            }
            _ => {}
        }
    }
    let mut drawn = Vec::new();
    c.said.nodes(&body.view, true, &mut drawn);
    c.drawn.extend(drawn);
    // (A name two components share, the kit's and the program's: what either says, both do.)
    let had = all.entry(name.to_string()).or_default();
    had.said.re |= c.said.re;
    had.said.ids.extend(c.said.ids);
    had.drawn.extend(c.drawn);
}

/// Where `re`'s engine must be before the page's code runs, for a program whose page uses it.
pub fn re(body: &Body, back: &HashSet<String>) -> Lazy {
    LOOK.set(Look::Re);
    place(body, back)
}

/// Where the charsets battery must be before the page's code runs, for a program whose page can
/// read a legacy multi-byte character set.
pub fn charsets(body: &Body, back: &HashSet<String>) -> Lazy {
    LOOK.set(Look::Charsets);
    let lazy = place(body, back);
    LOOK.set(Look::Re);
    lazy
}

/// The fns that can read a legacy multi-byte character set, themselves or by a fn they name:
/// a call the page makes of an `off fn` among them asks for the charsets battery first (`CSR`).
pub fn charsets_fns(body: &Body) -> HashSet<String> {
    LOOK.set(Look::Charsets);
    let mut fns: HashMap<String, Said> = HashMap::new();
    for it in &body.items {
        if let Item::Func { name, body, .. } = it {
            fns.entry(name.clone()).or_default().stmts(body);
        }
    }
    LOOK.set(Look::Re);
    reaching(&fns)
}

/// The fns that can run a pattern, themselves or by a fn they name: a call the page makes of an
/// `off fn` among them has the worker make `re`'s engine first (build.rs), as a pattern cannot
/// wait where it is run.
pub fn re_fns(body: &Body) -> HashSet<String> {
    LOOK.set(Look::Re);
    let mut fns: HashMap<String, Said> = HashMap::new();
    for it in &body.items {
        if let Item::Func { name, body, .. } = it {
            fns.entry(name.clone()).or_default().stmts(body);
        }
    }
    reaching(&fns)
}

/// The fns that hit, themselves or by a fn they name.
fn reaching(fns: &HashMap<String, Said>) -> HashSet<String> {
    let mut runs: HashSet<String> = fns.iter().filter(|(_, s)| s.re).map(|(n, _)| n.clone()).collect();
    loop {
        let before = runs.len();
        for (name, said) in fns {
            if said.ids.iter().any(|n| runs.contains(n)) {
                runs.insert(name.clone());
            }
        }
        if runs.len() == before {
            break;
        }
    }
    runs
}

fn place(body: &Body, back: &HashSet<String>) -> Lazy {
    // The page's fns, by name: what each says.
    let mut fns: HashMap<String, Said> = HashMap::new();
    let mut comps: HashMap<String, Comp> = HashMap::new();
    // The page's own lines: what runs with no component around it.
    let mut own = Said::default();
    for it in &body.items {
        match it {
            Item::Func { name, body, thread, .. } if pages(name, *thread, back) => {
                fns.entry(name.clone()).or_default().stmts(body)
            }
            Item::Component { name, body, .. } => component(name, body, back, &mut comps),
            Item::State { init: e, .. } | Item::Derive { expr: e, .. } | Item::Resource { expr: e, .. } => own.expr(e),
            // (A model's checks are tried on the page before a row is sent, and what fills a field in.)
            Item::Model(m) | Item::Stream(m, _) => {
                for (e, _, _) in &m.checks {
                    own.expr(e);
                }
                for e in m.fields.iter().filter_map(|f| f.default.as_ref()) {
                    own.expr(e);
                }
            }
            Item::App { attrs, .. } => attrs.iter().for_each(|a| own.expr(&a.val)),
            _ => {}
        }
    }
    let mut drawn = Vec::new();
    own.nodes(&body.view, true, &mut drawn);
    // The fns that run a pattern, themselves or by a fn they name.
    let runs = reaching(&fns);
    let hits = |s: &Said| s.re || s.ids.iter().any(|n| runs.contains(n));
    // The components whose own code runs one; and those that draw such a component, however deep.
    let gate: HashSet<String> = comps.iter().filter(|(_, c)| hits(&c.said)).map(|(n, _)| n.clone()).collect();
    let mut reach = gate.clone();
    // (And those that are sure to, when drawn: the page waits at its start for one written where it is always drawn.)
    let mut sure = gate.clone();
    loop {
        let before = (reach.len(), sure.len());
        for (name, c) in &comps {
            // (A component named as a value is drawn by whoever is handed it.)
            if c.drawn.iter().any(|(d, _)| reach.contains(d)) || c.said.ids.iter().any(|n| reach.contains(n)) {
                reach.insert(name.clone());
            }
            if c.drawn.iter().any(|(d, always)| *always && sure.contains(d)) {
                sure.insert(name.clone());
            }
        }
        if (reach.len(), sure.len()) == before {
            break;
        }
    }
    // The page waits at its start: its own lines run a pattern; or a fn that does is one nothing
    // here is seen to call (it is called some other way: a failure heard, an agent, a name this
    // does not know of); or a component that does is always drawn, or is named as a value by the
    // page's own lines. (A `fill` is a component drawn where its slot stands: build.rs has put
    // it there by now, and it is read as any other.)
    let mut named: HashSet<&String> = own.ids.iter().collect();
    for (name, said) in &fns {
        named.extend(said.ids.iter().filter(|n| *n != name));
    }
    for c in comps.values() {
        named.extend(c.said.ids.iter());
    }
    let start = hits(&own)
        || runs.iter().any(|n| !named.contains(n))
        || own.ids.iter().any(|n| reach.contains(n))
        || drawn.iter().any(|(d, always)| *always && sure.contains(d));
    if start {
        return Lazy { start, ..Lazy::default() };
    }
    let warm = reach.difference(&gate).cloned().collect();
    Lazy { start, gate, warm }
}
