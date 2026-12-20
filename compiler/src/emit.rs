//! Logic to JavaScript: names, expressions, statements, declarations.
//!
//! State lives in signals (`runtime/page/core.mote`). A read is `$x.v`; assigning the
//! state itself goes through the signal's setter; a write *into* it
//! (`todos.push(x)`, `t.done = true`) is followed by `$todos.n()`, which the
//! emitter places by tracing the written value back to the state it came from.

use crate::ast::*;
use crate::diag::{json_str, Diag};
use crate::tables;
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Clone, Debug)]
pub enum K {
    State,
    /// A derived value and the states it reads.
    Derive(Vec<String>),
    /// A `for` row's item in markup: a signal, with the states it came from.
    Item(Vec<String>),
    /// A `let`, loop or lambda variable, with the states it may alias.
    Local(Vec<String>),
    /// A parameter; `true` when reactive `state` or a component `prop` can flow into it.
    Param(bool),
    /// A parameter explicitly marked `mut`: the fn may write into it in place.
    MutParam,
    Prop,
    Func,
    Comp(Vec<String>),
}

/// A state or a prop, by its name and the scope that declares it.
type Bid = (String, u32);

/// What a body may write: for telling whether `watch`es could set each other off.
#[derive(Default, Clone)]
struct Summary {
    writes: BTreeSet<Bid>,
    /// It writes into what it was handed (a parameter).
    param: bool,
    /// The actions it calls, with what the arguments may be part of, and
    /// whether any is one of its own parameters.
    calls: Vec<(Bid, BTreeSet<Bid>, bool)>,
}

struct Watch {
    pos: Pos,
    on: BTreeSet<Bid>,
    sum: Summary,
}

/// What `Gen::kept` holds of what the build carries (see there).
struct Kept {
    used: BTreeSet<&'static str>,
    batteries: BTreeSet<&'static str>,
    flags: [bool; 14],
    notify: BTreeSet<String>,
    icons: BTreeSet<String>,
    js_used: BTreeSet<String>,
    page_writes: BTreeSet<String>,
    page_checks: BTreeSet<String>,
    windowed: HashSet<String>,
    unbounded: usize,
}

#[derive(Default)]
pub struct Css {
    rules: Vec<(String, String, String)>,
    pub roles: BTreeSet<String>,
    /// The built-in animations the page names (`tables::keyframes`).
    pub frames: BTreeSet<String>,
    pub accent: Option<String>,
    /// The page names a colour scheme: with a `dark` or `light` line, the
    /// app's `scheme=`, or `scheme(…)`.
    pub schemed: bool,
}

/// The name of the i-th atomic class: `_a`, `_b`, … `_aa`. The underscore
/// keeps them clear of the words a page gives its own classes (`tx`, `tab`)
/// and of the runtime's (`hk`): bare letters ran into both.
fn class_name(mut i: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'a' + (i % 26) as u8);
        i /= 26;
        if i == 0 {
            break;
        }
        i -= 1;
    }
    s.push(b'_');
    s.reverse();
    String::from_utf8(s).unwrap()
}

impl Css {
    /// Whether anything is animated or eased.
    pub fn moves(&self) -> bool {
        !self.frames.is_empty()
            || self.rules.iter().any(|r| r.1.starts_with("transition") || r.1.starts_with("animation"))
    }

    /// Whether any rule is for `dark` or `light`.
    pub fn has_scheme_rules(&self) -> bool {
        self.rules.iter().any(|r| r.0 == "dark" || r.0 == "light")
    }

    /// The atomic class for one declaration, made on first use.
    pub fn cls(&mut self, pseudo: &str, prop: &str, val: &str) -> String {
        let key = (pseudo.to_string(), prop.to_string(), val.to_string());
        let i = self.rules.iter().position(|r| *r == key).unwrap_or_else(|| {
            self.rules.push(key);
            self.rules.len() - 1
        });
        class_name(i)
    }

    pub fn render(&self) -> String {
        let mut o = String::new();
        if !self.roles.is_empty() {
            o.push_str(":root{");
            let vars: Vec<String> = self
                .roles
                .iter()
                .map(|r| {
                    let v = match (&self.accent, r.as_str()) {
                        (Some(a), "accent") => a.as_str(),
                        _ => tables::role(r).unwrap_or(""),
                    };
                    format!("--{r}:{v}")
                })
                .collect();
            o.push_str(&vars.join(";"));
            o.push('}');
        }
        for f in &self.frames {
            o.push_str(&format!("@keyframes {f}{{{}}}", tables::keyframes(f).unwrap_or("")));
        }
        let mut order: Vec<usize> = (0..self.rules.len()).collect();
        // Plain rules, then states, then widths and schemes: a later rule
        // of the same weight wins.
        let rank = |ps: &str| match ps {
            "" => 0,
            "phone" | "tablet" | "desktop" | "dark" | "light" | "still" => 2,
            ps if ps.starts_with("root:") => 2,
            "print" => 3,
            _ => 1,
        };
        // The state an element above is in: `in:<group>:<state>`, on the element marked `group`.
        let above = |ps: &str| -> Option<String> {
            let mut w = ps.strip_prefix("in:")?.splitn(2, ':');
            let (g, s) = (w.next()?, w.next()?);
            let mark = if g.is_empty() { "hg".to_string() } else { format!("hg-{g}") };
            Some(format!(
                ".{mark}:{}",
                match s {
                    "focus" => "focus-within",
                    s => s,
                }
            ))
        };
        order.sort_by_key(|&i| (rank(&self.rules[i].0), tables::shorthand_rank(&self.rules[i].1), i));
        for i in order {
            let (ps, prop, val) = &self.rules[i];
            let c = class_name(i);
            let rule = format!(".{c}{{{prop}:{val}}}");
            o.push_str(&match ps.as_str() {
                "" => rule,
                ps if ps.starts_with("in:") => format!("{} .{c}{{{prop}:{val}}}", above(ps).unwrap_or_default()),
                // What the page's root says (`root density="compact"`): `in root[density=compact] …`.
                ps if ps.starts_with("root:") => {
                    let cond = &ps[5..];
                    let sel = match cond.split_once('=') {
                        Some((name, value)) => format!("[data-{name}={}]", json_str(value)),
                        None => format!("[data-{cond}]"),
                    };
                    format!(":root{sel} {rule}")
                }
                // Less motion: the system's wish, unless the page said otherwise; or the page's own.
                "still" => format!(
                    "@media(prefers-reduced-motion:reduce){{:root:not([data-motion=full]) {rule}}}:root[data-motion=less] {rule}"
                ),
                "focus" => format!(".{c}:focus-visible{{{prop}:{val}}}"),
                "hover" | "active" | "disabled" | "checked" => format!(".{c}:{ps}{{{prop}:{val}}}"),
                // While something carried is over it (the runtime says so, and which half), or while it is carried.
                "over" => format!(".{c}[data-over]{{{prop}:{val}}}"),
                "dragging" => format!(".{c}[data-dragging]{{{prop}:{val}}}"),
                ps if ps.starts_with("over:") => format!(".{c}[data-over~={}]{{{prop}:{val}}}", &ps[5..]),
                "phone" => format!("@media(max-width:639px){{{rule}}}"),
                "tablet" => format!("@media(min-width:640px) and (max-width:1023px){{{rule}}}"),
                "desktop" => format!("@media(min-width:1024px){{{rule}}}"),
                // On paper it wins over everything, a computed value of the same property too.
                "print" => format!("@media print{{.{c}{{{prop}:{val}!important}}}}"),
                // The system's scheme, unless the page has been told one.
                scheme => {
                    let other = if scheme == "dark" { "light" } else { "dark" };
                    format!(
                        "@media(prefers-color-scheme:{scheme}){{:root:not([data-scheme={other}]) {rule}}}:root[data-scheme={scheme}] {rule}"
                    )
                }
            });
        }
        o
    }
}

pub mod c3;
mod e3;
mod outside;
mod sheets;
mod stream;
mod usage;

pub struct Gen {
    /// `job fn`s, and the lines of a `test` (`emit/c3.rs`).
    pub c3: c3::State,
    /// The program asks for `app.access()`: the build keeps the access report in the back end.
    pub e3_access: bool,
    /// The app says `update=ask` (`app.check()`, `app.update()` and `on app.update` are its words);
    /// and the page says `app.build()`: the service worker then keeps the build's list too.
    pub ask_said: bool,
    pub build_asked: bool,
    pub errs: Vec<Diag>,
    scopes: Vec<HashMap<String, K>>,
    /// A number for each scope, never given twice.
    serials: Vec<u32>,
    serial: u32,
    /// What the body being written writes and calls; each action's; each `watch`.
    cur: Summary,
    sums: HashMap<Bid, Summary>,
    watches: Vec<Watch>,
    /// Runtime sections the program needs.
    pub used: BTreeSet<&'static str>,
    pub css: Css,
    /// The page has form controls, which need `font: inherit`.
    pub controls: bool,
    /// The page has a `dialog` that opens, which needs its backdrop drawn.
    pub dialogs: bool,
    n: usize,
    notify: BTreeSet<String>,
    write_ok: bool,
    pure: bool,
    pub pos: Pos,
    /// How many `component` bodies enclose what is being emitted.
    pub in_comp: u32,
    /// The program uses `route`, so in-app links and `go` use `#/…` addresses.
    pub routed: bool,
    /// `app … routes=paths`: a route is the address's own path (History API), not what stands
    /// after `#` (runtime/page/routes.mote, part RTP). And whether `root unsaved=` is said: `go`
    /// then asks first (part UNS).
    pub paths: bool,
    pub unsaved: bool,
    /// The program has `words "…"`: `t(…)` says them, and `time` without a `lang` follows their language.
    pub words: bool,
    /// The actions and fns that wait, of the program's own (`find_async`).
    pub async_fns: Waiting,
    /// The names of the program's actions, outside components.
    pub actions: HashSet<String>,
    /// The fns and actions of the components around what is being emitted, innermost last.
    own_fns: Vec<Own>,
    /// The icons named with `icon("…")`: what an `icon` whose name is a value can draw. And
    /// whether any `icon` is one (then the table of them is in the page).
    pub icons: BTreeSet<String>,
    pub icon_table: bool,
    /// A `chart` names one of the rarer layouts (treemap, sunburst, sankey), or a kind worked
    /// out as it runs: the page carries the layouts battery beside the plot battery.
    pub chart_layouts: bool,
    /// The program says `map` or `sides` as a field's name: a page with a 3D canvas then
    /// carries what draws pictures on materials (runtime/page/pictures.mote).
    pub dress_said: bool,
    /// The plain fns nothing reaches yet (`find_server`).
    pub limbo: HashSet<String>,
    /// Writing a fn of `limbo`'s, to be checked and thrown away: what it was handed is no
    /// page's state, as no page reaches it.
    unreached: bool,
    /// Where an `el.…` call is given an id, not an element (`types::Door::ids`).
    pub el_ids: std::rc::Rc<HashSet<Pos>>,
    /// A `root motion=…` line: the page has a say about motion.
    pub root_motion: bool,
    /// The same among the kit's components, which see none of the program's names.
    pub kit_async: Waiting,
    /// Inside a built-in component.
    in_kit: bool,
    /// The calls of a handle's method that wait, as the type checker found them (`types::call_key`).
    pub waits: std::rc::Rc<crate::types::Waits>,
    /// The states no write into a handed value can reach (`types::Door::plain`), by where declared;
    /// and those of them in scope, by scope and name.
    pub plain: std::rc::Rc<HashSet<Pos>>,
    plain_here: HashSet<(usize, String)>,
    /// `for x in xs` loops whose iterable is a known array, typed array, or bytes (`types::Door::index_fors`).
    pub index_fors: std::rc::Rc<HashSet<Pos>>,
    /// For each fn name, which parameter positions are marked `mut`.
    pub fn_muts: HashMap<String, Vec<bool>>,
    /// `(fn_name, param_index)` pairs that a non-plain `state` or component `prop` can flow into.
    pub tainted_params: HashSet<(String, usize)>,
    /// Route-level code splitting plan (empty when disabled, e.g. `--single` or `Mode::Test`).
    pub split_plan: crate::split::Plan,
    /// Top-level `Item::Func` / `Item::Component` owned by split routes, emitted into their chunks.
    pub split_items: Vec<Item>,
    /// Drafts of split route chunks captured while emitting `Node::Route` arms.
    pub split_chunks: Vec<crate::split::ChunkDraft>,
    /// The components that write into some value where it stands (`ast::writes_in_place`): one
    /// of these is handed, with each prop, the way to tell the states the prop came from.
    pub writers: HashSet<String>,
    /// Whether code here may wait, and whether it did.
    can_await: bool,
    awaited: bool,
    /// The names `else err => …` gave a failure, innermost last, and whether a field of it
    /// (`err.kind`) was read: then the failure itself is kept beside its words.
    pub(crate) fail_vars: Vec<(String, bool)>,
    /// The fns that run in a worker when called from where that is possible.
    pub off_fns: HashSet<String>,
    /// What is being written is the service worker's `push.js` (sw.rs): the program's
    /// `on push.received`, and the fns it calls.
    pub sw: bool,
    /// Every fn whose text is sent to the workers (the `off` ones, and what they call).
    pub worker_fns: HashSet<String>,
    /// The `server fn`s: a call from the page is sent to the back end.
    pub server_fns: HashSet<String>,
    /// The `server off fn`s: run in a Worker thread on the back end with streaming progress & cancellation.
    pub server_off_fns: HashSet<String>,
    /// `native fn` / `native live fn` / `native off fn`: routes to the local desktop host.
    pub native_fns: HashSet<String>,
    pub native_live: bool,
    pub on_events: bool,
    /// The fns the page may not call at all: an `extern server fn` (another back end answers
    /// it) and a `server fn … requires peer` (only another back end calls it).
    pub peer_fns: HashSet<String>,
    /// Each `extern server fn`'s answer as the runtime checks it (`build.rs`, `wire`), by name.
    pub extern_rets: HashMap<String, String>,
    /// `extern js` files: what each side loads each by, and which were written (js.rs); and
    /// what each of their fns is to give, as the runtime checks it, by name.
    pub js: crate::js::Files,
    pub js_rets: HashMap<String, String>,
    /// Fns only the back end uses: they are not in the page at all.
    pub server_only: HashSet<String>,
    /// Every fn the back end's module holds: the `server fn`s and all they reach.
    pub server_needs: HashSet<String>,
    /// This is the back end's module being written, not the page.
    pub server_mode: bool,
    /// What `app` says of usage (`crate::usage`): with it on, actions, routes and `track` say what was done.
    pub usage: crate::usage::Usage,
    /// The page has an `on failure` block: a task or a handler that fails tells it.
    pub hears: bool,
    /// The program has a `try` in its markup: its derives keep their failure (part DT), and its
    /// resources and `live` values with no `else` throw theirs where a `try` reads them (TRV).
    pub tries: bool,
    /// This is `mote dev`: a failure a `try` caught is written on the console.
    pub dev: bool,
    /// The program signs people in (`auth.…`): the back end keeps accounts.
    pub auth: bool,
    /// The page keeps `live` values or hears events: the back end holds a socket open.
    pub live: bool,
    /// The page joins calls (`rtc.join`): the back end lets people into rooms and passes their signalling.
    pub rtc: bool,
    /// Notifications go through the back end (`notify.send`, `notify.enable`, the inbox).
    pub notes: bool,
    /// The page shows the calls offered to its person (`rtc.rings()`): with `notes`, a ring is
    /// pushed to their devices too (rtc.mote, RTSP; pwa.rs, RING).
    pub rings: bool,
    /// Which source holds the built-in components (0: none is used), and
    /// the scope below which their bodies cannot see.
    pub kit: u32,
    wall: usize,
    /// The files in `assets/` the page names.
    pub assets: crate::assets::Assets,
    /// Named arguments that are moved to a worker, not copied (`moves.rs`).
    pub moves: HashSet<Pos>,
    /// Whether code here may hand a call to a worker: an action, a handler,
    /// a task, a resource. A `fn` and a binding call the fn directly.
    can_off: bool,
    /// The names `let` gives among the markup of the page, or of the component being
    /// written: an action that says one is told what it is, not just that it is unknown.
    pub markup_lets: HashSet<String>,
    in_decls_of_comp: bool,
    /// In a resource or a fn one may call: `this` is the run's token, which
    /// goes along to every fn that waits and every worker call, so that a
    /// run that has been overtaken can be called off (the runtime's `RC`).
    tok: bool,
    pub off_used: bool,
    /// The wasm batteries the program calls, by name.
    pub batteries: BTreeSet<&'static str>,
    /// Where `re`'s engine is a file of the build (`lazy.rs`): the components drawn only once it
    /// is here, those that ask for it as they are drawn, and (set for the one element about to
    /// be written) that the component now being written is already under its `if REQ()`.
    pub re_gate: std::rc::Rc<HashSet<String>>,
    pub re_warm: std::rc::Rc<HashSet<String>>,
    /// The same for the charsets battery (a `b.text` that can read a legacy multi-byte set).
    pub cs_gate: std::rc::Rc<HashSet<String>>,
    pub cs_warm: std::rc::Rc<HashSet<String>>,
    /// The fns that can read a legacy multi-byte set: a call of an `off fn` among them asks for
    /// the charsets battery first, in its worker (`CSR`, build.rs).
    pub cs_fns: std::rc::Rc<HashSet<String>>,
    pub(crate) re_open: bool,
    /// The program's shapes as written, for what a typed read of a table is told (`emit/sheets.rs`).
    pub shape_tys: HashMap<String, Vec<(String, Ty)>>,
    /// `check(value, Shape)` and `schema(Shape)`: the shape described, by where the fn's name
    /// stands (`types::Door::outside`).
    pub outside: std::rc::Rc<HashMap<Pos, String>>,
    /// Every name some code declares for itself (`local_names`).
    pub locals: HashSet<String>,
    /// The program's models.
    pub schema: std::rc::Rc<crate::model::Schema>,
    /// Some action of the program says `newest`; and what is being written: 1 the body of one
    /// (`this` is its run's token, and each wait is where it may stop), 2 a fn such a run may
    /// call (`this` is a token if it did), 0 anything else.
    pub any_newest: bool,
    newest: u8,
    /// The `atomic` block being written: the name its turn's token has.
    atomic: Option<String>,
    /// The page reads or writes a local model; it asks the back end for one kept there.
    pub local_models: bool,
    pub remote_models: bool,
    /// The `live` values kept on a `find` that names no `limit` and no `last` (`mote check --perf`).
    pub unbounded: Vec<(Pos, String)>,
    /// The `live` values kept a window at a time (`window:`): a `for … virtual` over one tells it
    /// which rows it draws.
    pub windowed: std::collections::HashSet<String>,
    /// The models kept on the back end whose checks the page tries first.
    pub page_checks: BTreeSet<String>,
    /// The models kept on the back end whose writes the page shows at once: it is told their fields.
    pub page_writes: BTreeSet<String>,
    /// `app … writes=confirmed`: every write from the page waits for the back end.
    pub writes_confirmed: bool,
    /// The app's own title and description, as a route that says nothing of itself puts them back
    /// (`{t:"Shop",d:"…"}`, runtime/page/routes.mote `RTH`): the page as served may begin with a route's.
    pub app_head: String,
    /// Under `confirmed`, at a call.
    confirmed_here: bool,
    /// The action being written (for a write that is refused after the action has gone on).
    cur_action: Option<String>,
    /// In a `fn`: what fails in it is its caller's to settle.
    in_fn: bool,
    /// The models with a `server before T.add` hook, as (model, "add"), and with a
    /// `server before T.change` hook, as (model, "set"): the back end may keep another row than
    /// the one the page gave.
    pub before_hooks: BTreeSet<(String, String)>,
    /// The statement being written is a model's write and nothing more: what it gives is not used.
    bare: bool,
    /// What the `else` of the write being written does, as a fn of the failure: run when a write
    /// that showed at once is refused.
    late_else: Option<String>,
}

impl Gen {
    pub fn new() -> Gen {
        Gen {
            c3: Default::default(),
            e3_access: false,
            ask_said: false,
            build_asked: false,
            errs: Vec::new(),
            scopes: vec![HashMap::new()],
            serials: vec![0],
            serial: 0,
            cur: Summary::default(),
            sums: HashMap::new(),
            watches: Vec::new(),
            used: BTreeSet::new(),
            css: Css::default(),
            controls: false,
            dialogs: false,
            n: 0,
            notify: BTreeSet::new(),
            write_ok: false,
            pure: false,
            pos: (1, 1),
            in_comp: 0,
            routed: false,
            paths: false,
            unsaved: false,
            words: false,
            async_fns: Waiting::default(),
            own_fns: Vec::new(),
            actions: HashSet::new(),
            icons: BTreeSet::new(),
            icon_table: false,
            chart_layouts: false,
            dress_said: false,
            limbo: HashSet::new(),
            unreached: false,
            el_ids: Default::default(),
            plain: Default::default(),
            plain_here: Default::default(),
            index_fors: Default::default(),
            fn_muts: HashMap::new(),
            tainted_params: HashSet::new(),
            split_plan: crate::split::Plan::default(),
            split_items: Vec::new(),
            split_chunks: Vec::new(),
            writers: Default::default(),
            root_motion: false,
            kit_async: Waiting::default(),
            in_kit: false,
            waits: Default::default(),
            can_await: false,
            awaited: false,
            fail_vars: Vec::new(),
            off_fns: HashSet::new(),
            sw: false,
            worker_fns: HashSet::new(),
            server_fns: HashSet::new(),
            server_off_fns: HashSet::new(),
            native_fns: HashSet::new(),
            native_live: false,
            on_events: false,
            peer_fns: HashSet::new(),
            extern_rets: HashMap::new(),
            js: Default::default(),
            js_rets: HashMap::new(),
            server_only: HashSet::new(),
            server_needs: HashSet::new(),
            server_mode: false,
            usage: Default::default(),
            hears: false,
            tries: false,
            dev: false,
            auth: false,
            live: false,
            rtc: false,
            notes: false,
            rings: false,
            assets: Default::default(),
            kit: 0,
            wall: 0,
            moves: HashSet::new(),
            can_off: false,
            markup_lets: HashSet::new(),
            in_decls_of_comp: false,
            tok: false,
            off_used: false,
            batteries: BTreeSet::new(),
            re_gate: Default::default(),
            re_warm: Default::default(),
            cs_gate: Default::default(),
            cs_warm: Default::default(),
            cs_fns: Default::default(),
            re_open: false,
            shape_tys: HashMap::new(),
            outside: Default::default(),
            locals: HashSet::new(),
            schema: Default::default(),
            atomic: None,
            local_models: false,
            remote_models: false,
            unbounded: Vec::new(),
            windowed: Default::default(),
            page_checks: BTreeSet::new(),
            page_writes: BTreeSet::new(),
            writes_confirmed: false,
            app_head: String::new(),
            confirmed_here: false,
            cur_action: None,
            in_fn: false,
            before_hooks: BTreeSet::new(),
            bare: false,
            late_else: None,
            any_newest: false,
            newest: 0,
        }
    }

    /// The part a derive is made with: one that keeps its failure where the program has a `try`.
    pub fn derive_part(&mut self) -> &'static str {
        if self.tries {
            self.u("DT");
            "DT"
        } else {
            self.u("D");
            "D"
        }
    }

    pub fn err(&mut self, pos: Pos, id: &'static str, msg: &str, fix: Option<&str>) {
        let mut d = Diag::new(pos, id, msg);
        d.fix = fix.map(|f| f.to_string());
        self.errs.push(d);
    }
    pub fn u(&mut self, helper: &'static str) {
        self.used.insert(helper);
    }
    pub fn fresh(&mut self) -> String {
        self.n += 1;
        format!("_{}", self.n)
    }
    pub fn push(&mut self) {
        self.scopes.push(HashMap::new());
        self.serial += 1;
        self.serials.push(self.serial);
    }
    pub fn swap_top_scope(
        &mut self,
        restore: Option<(Vec<HashMap<String, K>>, Vec<u32>)>,
    ) -> (Vec<HashMap<String, K>>, Vec<u32>) {
        let (next_scopes, next_serials) =
            restore.unwrap_or_else(|| (vec![self.scopes[0].clone()], vec![self.serials[0]]));
        (std::mem::replace(&mut self.scopes, next_scopes), std::mem::replace(&mut self.serials, next_serials))
    }
    pub fn pop(&mut self) {
        self.scopes.pop();
        self.serials.pop();
    }
    /// The nearest state, prop or action of that name, as something to compare.
    fn bid(&self, name: &str, kind: fn(&K) -> bool) -> Option<Bid> {
        let i = self.scopes.iter().rposition(|s| s.get(name).is_some_and(kind))?;
        Some((name.to_string(), self.serials[i]))
    }
    /// What `srcs` gave, as states and props; and whether a parameter is among them.
    fn bids(&self, srcs: &[String]) -> (BTreeSet<Bid>, bool) {
        let mut out = BTreeSet::new();
        let mut param = false;
        for s in srcs {
            match s.strip_prefix('*') {
                Some("") => param = true,
                Some(p) => out.extend(self.bid(p, |k| matches!(k, K::Prop))),
                None => out.extend(self.bid(s, |k| matches!(k, K::State))),
            }
        }
        (out, param)
    }
    pub fn bind(&mut self, name: &str, k: K) {
        self.scopes.last_mut().unwrap().insert(name.to_string(), k);
    }
    /// The fn or action `n` of the component around this, if it has one by that name: whether it
    /// waits, and whether it is an action.
    fn own_fn(&self, n: &str) -> Option<(bool, bool)> {
        self.own_fns.iter().rev().find_map(|own| own.get(n)).copied()
    }
    /// Whether a call of the fn or action `n` waits, here: the component's own first; and in a
    /// built-in component the name is the kit's.
    fn fn_waits(&self, n: &str) -> bool {
        match self.own_fn(n) {
            Some((waits, _)) => waits,
            None if self.in_kit => self.kit_async.top.contains(n),
            None => self.async_fns.top.contains(n),
        }
    }
    /// Whether `n` is an action, here.
    fn is_action(&self, n: &str) -> bool {
        self.own_fn(n).map_or_else(|| self.actions.contains(n), |(_, action)| action)
    }
    pub fn lookup(&self, name: &str) -> Option<K> {
        let near = self.scopes[self.wall..].iter().rev().find_map(|s| s.get(name)).cloned();
        // Past the wall (inside a built-in component) only components are seen.
        near.or_else(|| {
            self.scopes[..self.wall].iter().rev().find_map(|s| s.get(name)).filter(|k| matches!(k, K::Comp(_))).cloned()
        })
    }
    /// Every state a value handed in may be part of: all but the plain ones.
    fn all_states(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .scopes
            .iter()
            .enumerate()
            .flat_map(|(i, s)| {
                s.iter()
                    .filter(move |(n, k)| matches!(k, K::State) && !self.plain_here.contains(&(i, (*n).clone())))
                    .map(|(n, _)| n.clone())
            })
            .collect();
        v.sort();
        v
    }

    /// The states a value may alias. In a `fn`, a call's result is taken to be
    /// fresh; elsewhere it may still hold the state's own objects. What was
    /// handed in may be part of any state: a parameter is `*`, a prop `*name`.
    pub fn srcs(&self, e: &Expr) -> Vec<String> {
        let mut out = BTreeSet::new();
        self.srcs_into(e, &mut out);
        out.into_iter().collect()
    }
    fn srcs_into(&self, e: &Expr, out: &mut BTreeSet<String>) {
        match e {
            Expr::Id(n, _) => match self.lookup(n) {
                Some(K::State) => {
                    out.insert(n.clone());
                }
                Some(K::Derive(s) | K::Item(s) | K::Local(s)) => out.extend(s),
                Some(K::Param(true)) => {
                    out.insert("*".into());
                }
                Some(K::Param(false)) => {}
                Some(K::Prop) => {
                    out.insert(format!("*{n}"));
                }
                _ => {}
            },
            Expr::Member(o, _, _) => self.srcs_into(o, out),
            Expr::Index(o, _) => self.srcs_into(o, out),
            Expr::Call(c, args) => {
                if !self.pure {
                    self.srcs_into(c, out);
                    args.iter().for_each(|a| self.srcs_into(a, out));
                }
            }
            Expr::Unary(_, a) | Expr::Spread(a) | Expr::Lambda(_, _, _, a) => self.srcs_into(a, out),
            // A value under the type its `let` gives it, or under `?` or `else`, is still that
            // value. (Not in a `fn`, which may not write what it was handed: a json name for a
            // parameter's bytes is how a fn fills a buffer.)
            Expr::Typed(a, _) | Expr::Try(a) => {
                if !self.pure {
                    self.srcs_into(a, out)
                }
            }
            Expr::Else(a, b) => {
                if !self.pure {
                    self.srcs_into(a, out);
                    self.srcs_into(b, out);
                }
            }
            Expr::Bin(_, a, b) => {
                self.srcs_into(a, out);
                self.srcs_into(b, out);
            }
            Expr::Cond(_, a, b) => {
                self.srcs_into(a, out);
                self.srcs_into(b, out);
            }
            Expr::Array(xs) => xs.iter().for_each(|x| self.srcs_into(x, out)),
            Expr::Object(fs) => fs.iter().for_each(|(_, x)| self.srcs_into(x, out)),
            _ => {}
        }
    }

    /// Records that `target` (an assignment's left side or a mutating call's
    /// receiver) is written, and which states must be told.
    fn write(&mut self, target: &Expr, direct: bool) {
        let mut e = target;
        let mut depth = 0;
        while let Expr::Member(o, _, _) | Expr::Index(o, _) = e {
            e = o;
            depth += 1;
        }
        let Expr::Id(name, pos) = e else { return };
        let pos = *pos;
        let set = match self.lookup(name) {
            Some(K::State) => vec![name.clone()],
            // Writing into what a derive found (`open.title = …`) writes the state it came from.
            Some(K::Derive(s)) if depth > 0 => s,
            Some(K::Derive(_)) => {
                let fix = format!("change the state `{name}` is derived from");
                self.err(pos, "H031", &format!("`{name}` is derived and can't be changed"), Some(&fix));
                return;
            }
            Some(K::Item(s) | K::Local(s)) => {
                if direct && depth == 0 {
                    return;
                }
                s
            }
            Some(K::Param(tainted)) => {
                if (direct && depth == 0) || !tainted {
                    return;
                }
                vec!["*".into()]
            }
            Some(K::MutParam) => return,
            Some(K::Prop) => {
                if direct && depth == 0 {
                    return;
                }
                vec![format!("*{name}")]
            }
            _ => return,
        };
        // What a fn was handed may be part of any state there is; what a component was handed
        // is part of the states its caller made it from, which the caller tells (`name$n`).
        let handed = set.iter().any(|s| s == "*");
        let prop = set.iter().any(|s| s.len() > 1 && s.starts_with('*'));
        let named = set.iter().any(|s| !s.starts_with('*'));
        if !named && !prop && !(handed && !self.unreached) {
            return;
        }
        if !self.write_ok {
            if self.pure && matches!(self.lookup(name), Some(K::Param(_) | K::Local(_))) {
                // What it was handed may be the page's own: state, or part of it.
                let whose = if matches!(self.lookup(name), Some(K::Param(_))) {
                    "which it was handed"
                } else {
                    "which is not its own (it holds state, or what the fn was handed)"
                };
                let msg = format!("a `fn` can't write into `{name}`, {whose}");
                let fix = "mark the parameter `mut` (`fn f(mut xs: T[])`), or write into a copy and return that: `.slice()` of bytes or a list";
                self.err(pos, "H030", &msg, Some(fix));
            } else if self.pure {
                self.err(pos, "H030", "a `fn` can't change state", Some("make it an `action`"));
            } else {
                self.err(pos, "H030", "a binding can't change state", Some("move the write into an action or a `{…}` handler; `toSorted()` and `toReversed()` return copies"));
            }
            return;
        }
        let (bids, param) = self.bids(&set);
        self.cur.writes.extend(bids);
        self.cur.param |= param;
        // Assigning the state itself goes through its setter, which notifies.
        if !(direct && depth == 0) {
            if handed {
                self.notify.extend(self.all_states());
            }
            self.notify.extend(set.into_iter().filter(|s| s != "*"));
        }
    }

    /// Whether the state `name` holds only what cannot be written into (a number, a text, a bool).
    fn is_plain(&self, name: &str) -> bool {
        let at = self.scopes.iter().rposition(|s| s.contains_key(name));
        at.is_some_and(|i| self.plain_here.contains(&(i, name.to_string())))
    }

    /// The telling of every state `e` may be part of (a prop's caller is asked to tell its own).
    pub fn tells(&self, e: &Expr) -> String {
        let mut names = BTreeSet::new();
        for s in self.srcs(e) {
            if s == "*" {
                names.extend(self.all_states());
            } else if !self.is_plain(&s) {
                names.insert(s);
            }
        }
        names
            .iter()
            .map(|s| match s.strip_prefix('*') {
                Some(p) => format!("p.{p}$n?.();"),
                None => format!("{}.n();", self.state_js(s)),
            })
            .collect()
    }

    fn drain(&mut self) -> String {
        std::mem::take(&mut self.notify)
            .iter()
            .map(|s| match s.strip_prefix('*') {
                Some(p) => format!("p.{p}$n?.();"),
                None => format!("{}.n();", self.state_js(s)),
            })
            .collect()
    }

    /// A state's signal in JavaScript, to tell it that it was written into. One whose name
    /// some code also gives a local of its own is told by a second name, which no local hides
    /// (the write may be through a record handed in, where the state's own name means the local).
    fn state_js(&self, name: &str) -> String {
        if self.locals.contains(name) {
            format!("${name}$")
        } else {
            format!("${name}")
        }
    }

    // ---- expressions ----

    fn ident(&mut self, name: &str, pos: Pos) -> String {
        match self.lookup(name) {
            Some(K::State | K::Derive(_) | K::Item(_)) => format!("${name}.v"),
            Some(K::Prop) => format!("p.{name}?.()"),
            Some(_) => format!("${name}"),
            None if tables::GLOBALS.contains(&name) => name.to_string(),
            None => {
                let fix = match name {
                    "null" | "undefined" => Some("write `none`"),
                    "document" | "window" | "navigator" => Some("the DOM is not reachable from Mote; use markup and state, or for what the browser has and Mote does not, a file of your own: `extern js \"./glue.js\"` and the fns it exports (docs/js.md)"),
                    "caller" => Some("`caller` is there in a model's hook (`server before T.add(row)`): `caller.page` says whether the page asked for the write"),
                    _ => None,
                };
                if self.markup_lets.contains(name) {
                    // A `let` among markup is for what is drawn after it, in its block.
                    let msg = format!(
                        "`{name}` is a `let` in the markup: only what is drawn after it, in its block, sees it"
                    );
                    let fix = format!(
                        "an action or a fn reads a declaration: write `derive {name} = …` above the markup{}",
                        if self.in_decls_of_comp { " (in the component)" } else { "" }
                    );
                    self.err(pos, "H020", &msg, Some(&fix));
                    return name.to_string();
                }
                if matches!(name, "eval" | "Function" | "globalThis" | "self" | "import") {
                    // (Their kin as fields, `x.constructor` and the rest, are refused as they are parsed.)
                    let msg = format!("`{name}` is not a name in Mote: it reaches the host's means of running text as code, past every check");
                    self.err(pos, "H246", &msg, Some(crate::parse::SEALED_FIX));
                    return name.to_string();
                }
                if name == "again" {
                    let msg = "`again` rebuilds what is under a `try`: it is there only in that `try`'s `else`";
                    let fix = "try\n  Chart rows=sales\nelse err\n  button \"Try again\" press=again";
                    self.err(pos, "H171", msg, Some(fix));
                    return name.to_string();
                }
                self.err(pos, "H020", &format!("unknown name `{name}`"), fix);
                name.to_string()
            }
        }
    }

    pub fn expr(&mut self, e: &Expr) -> String {
        match e {
            Expr::Num(n) => n.clone(),
            Expr::Str(s) | Expr::Color(s) | Expr::Dim(s) | Expr::Bare(s) => json_str(s),
            Expr::Bool(b) => b.to_string(),
            Expr::None => "null".into(),
            Expr::Raw(s) => s.clone(),
            Expr::Tpl(parts) => {
                let mut o = String::from("`");
                for p in parts {
                    match p {
                        TplE::Text(t) => {
                            for c in t.chars() {
                                match c {
                                    '`' | '\\' | '$' => {
                                        o.push('\\');
                                        o.push(c)
                                    }
                                    '<' => o.push_str("\\x3c"),
                                    // (A template keeps no carriage return as it is: JavaScript reads one as a line end.)
                                    '\r' => o.push_str("\\r"),
                                    '\0' => o.push_str("\\x00"),
                                    c => o.push(c),
                                }
                            }
                        }
                        TplE::Code(e) => {
                            let s = self.expr(e);
                            o.push_str(&format!("${{{s}}}"));
                        }
                    }
                }
                o.push('`');
                o
            }
            Expr::Id(n, pos) => self.ident(n, *pos),
            // `route.path`: the address the app is at, as a reactive value.
            Expr::Member(o, name, _)
                if name == "path" && matches!(&**o, Expr::Id(r, _) if r == "route" && self.lookup(r).is_none()) =>
            {
                self.u("RT");
                "RT.v".into()
            }
            // `route.fragment`: what stands after `#` in the address, followed. Where routes are after
            // `#` it is the route, and there is none.
            Expr::Member(o, name, _)
                if name == "fragment" && matches!(&**o, Expr::Id(r, _) if r == "route" && self.lookup(r).is_none()) =>
            {
                if self.server_mode {
                    return "\"\"".into();
                }
                self.u("RTF");
                "RTF.v".into()
            }
            // `route.origin`, `route.url`: where the page is. On the back end `route.origin`
            // is where the caller reached it.
            Expr::Member(o, name, _)
                if matches!(name.as_str(), "origin" | "url")
                    && matches!(&**o, Expr::Id(r, _) if r == "route" && self.lookup(r).is_none()) =>
            {
                if self.server_mode {
                    self.u("CTX");
                    return "CTXO()".into();
                }
                self.u("RTA");
                if name == "url" {
                    "RTA.v".into()
                } else {
                    "RTO()".into()
                }
            }
            // `cam.error`: why there is no camera, when there is none.
            Expr::Member(o, name, _)
                if name == "error" && matches!(&**o, Expr::Id(r, _) if r == "cam" && self.lookup(r).is_none()) =>
            {
                self.u("CM");
                "cme.v".into()
            }
            // `screen`: the window, as values the page follows.
            // `words.lang`: the language the app's own words are shown in now; `words.langs`: those it has.
            Expr::Member(o, name, _)
                if self.words && matches!(&**o, Expr::Id(r, _) if r == "words" && self.lookup(r).is_none()) =>
            {
                self.u("WD");
                if name == "langs" {
                    "[...wdt.langs]".into()
                } else {
                    "wdn.v".into()
                }
            }
            Expr::Member(o, name, _)
                if name == "desktop" && matches!(&**o, Expr::Id(r, _) if r == "app" && self.lookup(r).is_none()) =>
            {
                if self.server_mode {
                    "(!!process.env.MOTE_DESKTOP_TOKEN)".into()
                } else {
                    self.u("DSK");
                    "DSK()".into()
                }
            }
            Expr::Member(o, name, _)
                if name == "platform"
                    && matches!(&**o, Expr::Id(r, _) if r == "desktop" && self.lookup(r).is_none()) =>
            {
                if self.server_mode {
                    "(process.platform==\"darwin\"?\"macos\":process.platform==\"win32\"?\"windows\":\"linux\")".into()
                } else {
                    self.u("DSK");
                    "DSKP()".into()
                }
            }
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "screen" && self.lookup(r).is_none()) => {
                // The reader's language, as the browser says it (runtime/page/words.mote, SCL).
                if name == "lang" || name == "langs" {
                    self.u("SCL");
                    return if name == "lang" { "SCL.v".into() } else { "SCLS()".into() };
                }
                if name == "keyboard" {
                    self.u("SCK");
                    return "SCK()".into();
                }
                self.u("SC");
                // (A page that shows where files may be let go must not be left for one let go elsewhere.)
                if name == "filesOver" {
                    self.u("FG");
                }
                if name == "scheme" {
                    "(scs.v||\"auto\")".into()
                } else {
                    format!("SC.{name}")
                }
            }
            // `auth.acting`: who this browser is acting as, if anyone (`auth.as` on the back end).
            Expr::Member(o, name, _)
                if name == "acting"
                    && !self.server_mode
                    && matches!(&**o, Expr::Id(r, _) if r == "auth" && self.lookup(r).is_none()) =>
            {
                self.u("ACT");
                self.auth = true;
                "ACT()".into()
            }
            // `net.online`: whether the page can reach out (the browser's word, and the back end's line).
            Expr::Member(o, name, _)
                if name == "online"
                    && !self.server_mode
                    && matches!(&**o, Expr::Id(r, _) if r == "net" && self.lookup(r).is_none()) =>
            {
                self.u("NO");
                "NO()".into()
            }
            // `keys`: the modifier keys held now.
            Expr::Member(o, name, _) if matches!(&**o, Expr::Id(r, _) if r == "keys" && self.lookup(r).is_none()) => {
                self.u("KM");
                format!("KM.{name}")
            }
            // `vid.levels`: how loud the second of the export just mixed was.
            Expr::Member(o, name, _)
                if name == "levels" && matches!(&**o, Expr::Id(r, _) if r == "vid" && self.lookup(r).is_none()) =>
            {
                self.u("VD");
                "VLV.v".into()
            }
            // `files.progress`: how much of the file being sent has gone, 0 to 1.
            Expr::Member(o, name, _)
                if name == "progress" && matches!(&**o, Expr::Id(r, _) if r == "files" && self.lookup(r).is_none()) =>
            {
                self.u("FUP");
                "FUV.v".into()
            }
            // `sound.ready`, `sound.error`: whether the page may sound yet, and why the last sound did not play.
            Expr::Member(o, name, _)
                if matches!(name.as_str(), "ready" | "error")
                    && matches!(&**o, Expr::Id(r, _) if r == "sound" && self.lookup(r).is_none()) =>
            {
                self.u("SND");
                if name == "ready" { "SDR.v" } else { "SDE.v" }.into()
            }
            // `vid.progress`: how far the export in hand has got, 0 to 1.
            Expr::Member(o, name, _)
                if name == "progress" && matches!(&**o, Expr::Id(r, _) if r == "vid" && self.lookup(r).is_none()) =>
            {
                self.u("VD");
                "VP.v".into()
            }
            // `err.log` under `else err => …`: what `fail` said for the log (`FKL`), "" where it said nothing.
            Expr::Member(o, name, _)
                if name == "log" && matches!(&**o, Expr::Id(r, _) if self.fail_vars.iter().any(|v| &v.0 == r)) =>
            {
                let Expr::Id(r, _) = &**o else { unreachable!() };
                if let Some(v) = self.fail_vars.iter_mut().rev().find(|v| &v.0 == r) {
                    v.1 = true;
                }
                format!("(${r}$f?.forLog??\"\")")
            }
            // `err.kind` under `else err => …`: a field of the failure whose words `err` is.
            Expr::Member(o, name, _)
                if matches!(name.as_str(), "words" | "kind" | "id" | "data" | "where" | "at")
                    && matches!(&**o, Expr::Id(r, _) if self.fail_vars.iter().any(|v| &v.0 == r)) =>
            {
                let Expr::Id(r, _) = &**o else { unreachable!() };
                if let Some(v) = self.fail_vars.iter_mut().rev().find(|v| &v.0 == r) {
                    v.1 = true;
                }
                self.u("FK");
                format!("FK(${r}$f).{name}")
            }
            // `failure(save)?.kind`: a field of an action's failure.
            Expr::Member(o, name, _) if matches!(&**o, Expr::Call(f, _) if matches!(&**f, Expr::Id(n, _) if n == "failure" && self.lookup(n).is_none())) =>
            {
                let Expr::Call(_, args) = &**o else { unreachable!() };
                self.u("PD");
                self.u("FK");
                format!("FLK({})?.{name}", self.target(args))
            }
            Expr::Member(o, name, opt) => {
                format!("{}{}{name}", self.expr(o), if *opt { "?." } else { "." })
            }
            Expr::Index(o, i) => format!("{}[{}]", self.expr(o), self.expr(i)),
            Expr::Call(callee, args) => self.call(callee, args),
            Expr::Lambda(ps, _, _, body) => {
                self.push();
                for p in ps {
                    self.bind(p, K::Local(Vec::new()));
                }
                let c = std::mem::replace(&mut self.can_await, false);
                let b = if let Expr::Block(ss) = &**body {
                    format!("{{{}}}", self.stmts(ss))
                } else {
                    // `x => save(x)`, where `save` is an action that waits: the action is started and goes
                    // on by itself (it keeps its own `pending` and `failure`); the `=>` gives none at once.
                    let starts = match &**body {
                        Expr::Call(f, args) => match &**f {
                            Expr::Id(n, _)
                                if self.fn_waits(n) && self.is_action(n) && matches!(self.lookup(n), Some(K::Func)) =>
                            {
                                Some((n.clone(), args))
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    match starts {
                        Some((n, args)) => {
                            if !self.write_ok {
                                let msg = format!("a binding or a `fn` can't start the action `{n}`");
                                let fix =
                                    "start it where state may change: in an action, a handler, a task or a `watch`";
                                self.err(self.pos, "H030", &msg, Some(fix));
                            }
                            format!("{{${n}({})}}", self.args(args))
                        }
                        None => format!("({})", self.expr(body)),
                    }
                };
                self.can_await = c;
                self.pop();
                let ps: Vec<String> = ps.iter().map(|p| format!("${p}")).collect();
                format!("(({})=>{b})", ps.join(","))
            }
            Expr::Unary(op, a) => format!("({op}{})", self.expr(a)),
            Expr::Bin(op, a, b) => {
                // Against `none` the test is loose, so a JavaScript `undefined`
                // (a `find` that found nothing) counts as none too.
                let none = matches!(**a, Expr::None) || matches!(**b, Expr::None);
                let op = match *op {
                    "==" if none => "==",
                    "!=" if none => "!=",
                    "==" => "===",
                    "!=" => "!==",
                    o => o,
                };
                format!("({}{op}{})", self.expr(a), self.expr(b))
            }
            Expr::Cond(c, a, b) => format!("({}?{}:{})", self.expr(c), self.expr(a), self.expr(b)),
            Expr::Array(xs) => format!("[{}]", self.args(xs)),
            Expr::Spread(a) => format!("...{}", self.expr(a)),
            // A failure is a JavaScript exception underneath: `?` lets it go
            // on, `else` catches it.
            // `err?` under `else err => …`: the failure itself is thrown again, as it came.
            Expr::Try(a) if matches!(&**a, Expr::Id(r, _) if self.fail_vars.iter().any(|v| &v.0 == r)) => {
                let Expr::Id(r, _) = &**a else { unreachable!() };
                if let Some(v) = self.fail_vars.iter_mut().rev().find(|v| &v.0 == r) {
                    v.1 = true;
                }
                format!("(()=>{{throw ${r}$f}})()")
            }
            Expr::Try(a) | Expr::Typed(a, _) => self.expr(a),
            Expr::Else(a, b) if self.shows_at_once(a, true, !self.bare) => {
                // The handler is a fn of the failure: called here if the write fails before it is
                // sent (a check), and by the runtime if the back end refuses it later.
                self.awaited = false;
                let jb = match &**b {
                    Expr::Lambda(ps, _, _, _) => {
                        self.u("ER");
                        self.fail_vars.push((ps.first().cloned().unwrap_or_default(), false));
                        let run = self.expr(b);
                        match self.fail_vars.pop() {
                            Some((name, true)) => format!("(${name}$f=>{run}(ER(e)))(e)"),
                            _ => format!("{run}(ER(e))"),
                        }
                    }
                    b => self.expr(b),
                };
                let late = if self.awaited { "async e=>" } else { "e=>" };
                self.late_else = Some("$l".into());
                let ja = self.expr(a);
                self.late_else = None;
                self.awaited = true;
                self.stops(format!("(async()=>{{const $l={late}{jb};try{{return {ja}}}catch(e){{return $l(e)}}}})()"))
            }
            Expr::Else(a, b) => {
                let before = std::mem::replace(&mut self.awaited, false);
                let ja = self.expr(a);
                let jb = match &**b {
                    // (`err` is the failure's words. Where the handler reads a field of the failure,
                    // `err.kind`, the failure itself is held beside it, as `$err$f`.)
                    Expr::Lambda(ps, _, _, _) => {
                        self.u("ER");
                        self.fail_vars.push((ps.first().cloned().unwrap_or_default(), false));
                        let run = self.expr(b);
                        match self.fail_vars.pop() {
                            Some((name, true)) => format!("(${name}$f=>{run}(ER(e)))(e)"),
                            _ => format!("{run}(ER(e))"),
                        }
                    }
                    b => self.expr(b),
                };
                let waits = self.awaited;
                self.awaited = before || waits;
                if waits {
                    self.stops(format!("(async()=>{{try{{return {ja}}}catch(e){{return {jb}}}}})()"))
                } else {
                    format!("((()=>{{try{{return {ja}}}catch(e){{return {jb}}}}})())")
                }
            }
            Expr::Object(fs) => {
                // A chart's mark or kind of the fuller chart battery (`{kind: "box"}`): a page
                // with a chart carries that battery too.
                if fs.iter().any(|(k, v)| k == "kind" && matches!(v, Expr::Str(s) if crate::tables::chart_rare(s))) {
                    self.chart_layouts = true;
                }
                // A picture on a material, or a material for a thing's sides (`canvas scene=`, `boxes=`).
                if fs.iter().any(|(k, _)| k == "map" || k == "sides") {
                    self.dress_said = true;
                }
                let fs: Vec<String> = fs
                    .iter()
                    .map(|(k, v)| if k.is_empty() { self.expr(v) } else { format!("{}:{}", json_str(k), self.expr(v)) })
                    .collect();
                format!("{{{}}}", fs.join(","))
            }
            Expr::Block(_) => {
                self.err(self.pos, "H021", "a `{…}` block is only a handler", Some("an object value is `({…})`"));
                "null".into()
            }
        }
    }

    /// Whether `e` is bytes or a picture that only this expression holds: the
    /// result of a call that always makes new ones.
    fn made_here(&self, e: &Expr) -> bool {
        match e {
            // A name that is done with its value (`moves.rs`).
            Expr::Id(_, pos) => self.moves.contains(pos),
            Expr::Try(a) => self.made_here(a),
            Expr::Call(c, _) => match &**c {
                Expr::Id(n, _) => n == "bytes" && self.lookup(n).is_none(),
                Expr::Member(r, m, _) => match &**r {
                    Expr::Id(ns, _) if self.lookup(ns).is_none() => match ns.as_str() {
                        "zip" => !matches!(m.as_str(), "entries" | "open" | "gunzipStream"),
                        "img" | "vid" | "aud" => true,
                        "xlsx" => m == "write",
                        "paint" => m == "image" || m == "flat",
                        "gl" => m == "image" || m == "filter",
                        "net" | "fs" => m == "bytes",
                        "bytes" => true,
                        _ => false,
                    },
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        }
    }

    /// The run's token as a worker call's last argument, where there is one.
    fn token(&self, no_moves: bool) -> &'static str {
        match (self.tok, no_moves) {
            (false, _) => "",
            (true, true) => ",0,this",
            (true, false) => ",this",
        }
    }

    /// The file `assets/<name>`, or an error that says what there is.
    pub fn asset(&mut self, name: &str) -> Option<crate::assets::Found> {
        let found = self.assets.find(name);
        if found.is_none() && self.assets.dir.is_some() {
            let have = self.assets.names();
            let fix = if have.is_empty() {
                "put it in `assets/` beside the entry".to_string()
            } else {
                format!("assets/ has: {}", have.join(", "))
            };
            self.err(self.pos, "H092", &format!("no file `{name}` in assets/"), Some(&fix));
        }
        found
    }

    fn args(&mut self, xs: &[Expr]) -> String {
        xs.iter().map(|x| self.expr(x)).collect::<Vec<_>>().join(",")
    }

    /// A call that returns a promise: awaited where waiting is possible.
    fn wait(&mut self, js: String) -> String {
        if self.can_await {
            self.awaited = true;
            self.stops(js)
        } else {
            let fix = "load it with `resource name = …`, or do it in an action; inside `=>`, use a `for` loop";
            self.err(self.pos, "H082", "this waits for an answer, which a binding or a `=>` can't do", Some(fix));
            js
        }
    }

    /// The wait for a promise. A run of a `newest` action that was called off meanwhile goes no
    /// further: neither with what came (`else` is not asked) nor with anything after it. What
    /// came is kept on the token, and whether the run goes on is asked as it goes on, with nothing
    /// in between.
    fn stops(&mut self, js: String) -> String {
        match self.newest {
            _ if self.server_mode => format!("(await {js})"),
            1 => {
                self.u("NW");
                format!("(this.b=await NWB({js}),this.c&&await NWN(),NWO(this))")
            }
            2 => {
                self.u("NW");
                format!("(await NWK(this,{js}))")
            }
            _ => format!("(await {js})"),
        }
    }

    /// The token of a `newest` action's run, for a call to the back end: it is let go of when a
    /// later run calls that one off.
    fn rpc_token(&self) -> &'static str {
        if self.newest == 1 {
            ",0,this"
        } else {
            ""
        }
    }

    /// The name inside `pending(x)`, `failure(x)`, `refresh(x)`.
    fn target(&mut self, args: &[Expr]) -> String {
        match args.first() {
            Some(Expr::Id(n, _)) if self.lookup(n).is_some() => format!("${n}"),
            _ => {
                self.err(self.pos, "H083", "this takes the name of an action or a resource", None);
                "0".into()
            }
        }
    }

    fn call(&mut self, callee: &Expr, args: &[Expr]) -> String {
        // (A `job fn`, `jobs.…`, and what only a `test` says: emit/c3.rs.)
        if let Some(js) = self.c3_call(callee, args) {
            return js;
        }
        // (`models.…`, `auth.list`, `app.info()`: the back end's words for an admin page, emit/e3.rs.)
        if let Some(js) = self.e3_call(callee, args) {
            return js;
        }
        // (`webhook.…`, and the back end's other means for outside services: emit/outside.rs.)
        if let Some(js) = self.outside_call(callee, args) {
            return js;
        }
        if let Expr::Id(n, _) = callee {
            if self.lookup(n).is_none() {
                match n.as_str() {
                    // `pending(row)`: a row whose write the back end has not confirmed yet. (A name
                    // that is an action's, a resource's or a state's is handed over as it is.)
                    "pending"
                        if !self.server_mode
                            && match args.first() {
                                Some(Expr::Id(n, _)) => matches!(self.lookup(n), Some(K::Item(_) | K::Local(_))),
                                Some(_) => true,
                                None => false,
                            } =>
                    {
                        self.u("PD");
                        return format!("PD({})", self.expr(&args[0]));
                    }
                    "pending" | "failed" | "failure" => {
                        self.u("PD");
                        let t = self.target(args);
                        return match n.as_str() {
                            "pending" => format!("PD({t})"),
                            "failed" => format!("(FLR({t})!=null)"),
                            _ => format!("FLR({t})"),
                        };
                    }
                    "progress" => {
                        if self.server_mode {
                            self.u("SOFF");
                            return format!("SOFFP({})", self.args(args));
                        }
                        self.u("AC");
                        let t = self.target(args);
                        return format!("PRG({t})");
                    }
                    "cancelled" if self.server_mode => {
                        self.u("SOFF");
                        return "SOFFC()".into();
                    }
                    "cancel" if !self.server_mode => {
                        self.u("AC");
                        let t = self.target(args);
                        return format!("ACC({t})");
                    }
                    "refresh" => return format!("({}.r.v++)", self.target(args)),
                    "uid" => return "crypto.randomUUID()".into(),
                    // A measure of the program's own (emit/usage.rs).
                    "track" => return self.usage_track(args),
                    // (A whole address, `https://…`, leaves the page, as a link to one does; a path is the app's own.)
                    // The app's own words in the language now (words.rs, runtime/page/words.mote).
                    "t" if self.words && !self.server_mode => {
                        self.u("WD");
                        return format!("WDS({})", self.args(args));
                    }
                    "go" if self.paths && !self.server_mode => {
                        self.u("RTP");
                        return format!("RTPG({})", self.args(args));
                    }
                    "go" if self.unsaved && !self.server_mode => {
                        self.u("GO");
                        return format!("GO({})", self.args(args));
                    }
                    "go" => {
                        return format!(
                            "(a=>/^[a-z][a-z0-9+.-]*:\\/\\//i.test(a)?location.assign(a):(location.hash=a))({})",
                            self.args(args)
                        )
                    }
                    "back" => return "history.back()".into(),
                    "forward" => return "history.forward()".into(),
                    // `share()`: the system's share sheet with this page, or its address copied
                    // (runtime/page/share.mote). (On the back end, the checker has said so.)
                    "share" if !self.server_mode => {
                        self.u("SHR");
                        let js = format!("SHR({})", self.args(args));
                        return self.wait(js);
                    }
                    // `drawn()`: until the page shows what has been written so far.
                    "drawn" => {
                        self.u("DRW");
                        return self.wait("DRW()".into());
                    }
                    // `icon("camera")`: the name, checked here, and its drawing put in the page for an
                    // `icon` whose name is a value.
                    "icon" => {
                        return match args {
                            [Expr::Str(name)] => {
                                if crate::icons::find(name).is_some() {
                                    self.icons.insert(name.clone());
                                } else {
                                    let near = crate::icons::near(name);
                                    let fix = if near.is_empty() {
                                        "the names are Lucide's: lucide.dev/icons".to_string()
                                    } else {
                                        format!("there is: {}", near.join(", "))
                                    };
                                    self.err(self.pos, "H045", &format!("no icon is called `{name}`"), Some(&fix));
                                }
                                json_str(name)
                            }
                            _ => {
                                let fix = "icon(\"camera\"): written out, so that the build can check it and ship only what is named";
                                self.err(self.pos, "H045", "`icon(…)` takes an icon's name in quotes", Some(fix));
                                "\"\"".into()
                            }
                        };
                    }
                    // `wait(p)`: what a promise held in a `json` value comes to.
                    "wait" => {
                        let a = self.args(args);
                        return self.wait(format!("({a})"));
                    }
                    // (On the back end, the runtime's one clock: runtime/shared/clock.mote.)
                    "now" if self.server_mode => {
                        self.u("CLK");
                        return "NOW()".into();
                    }
                    "now" => return "Date.now()".into(),
                    // (On the back end a line of its log, as JSON: runtime/server/log.mote.)
                    // An `assume` block's assignment (parse.rs): how to take it back, kept by the
                    // action it stands in, which does so if it fails.
                    "assume$" => {
                        if self.cur_action.is_none() || self.server_mode {
                            let msg =
                                "`assume` is an action's: what it assigns is taken back if the action fails after it";
                            self.err(
                                self.pos,
                                "H326",
                                msg,
                                Some("write it in an `action` of the page, before the call that may fail"),
                            );
                        }
                        self.u("ASM");
                        // (Taken back by an assignment like any other, so that the page is told.)
                        let read = self.expr(&args[0]);
                        let write = self.stmts(&[Stmt::Assign(args[0].clone(), "=", Expr::Raw("v$".into()), self.pos)]);
                        let rest = self.args(&args[1..]);
                        return format!("U$.push(ASK({},{rest},()=>{read},v$=>{{{write}}}))", json_str(&read));
                    }
                    "log" if self.server_mode => {
                        self.u("LOG");
                        return format!("LOGP({})", self.args(args));
                    }
                    "log" => return format!("console.log({})", self.args(args)),
                    // The back end tells every page that keeps a `live` value on that fn with those first arguments; or sends an event.
                    "changed" | "emit" | "emitTo" => {
                        if !self.server_mode {
                            self.err(
                                self.pos,
                                "H095",
                                &format!("`{n}` is the back end's to say: call it in a `server fn`"),
                                None,
                            );
                        }
                        self.u("LIVE");
                        self.live = true;
                        let f = match n.as_str() {
                            "changed" => "CHG",
                            "emit" => "EMIT",
                            _ => "EMITTO",
                        };
                        return format!("{f}({})", self.args(args));
                    }
                    // (With a kind or data: `fail("out of stock", {kind: "stock", data: {sku}})`.)
                    // (And a `log`: `FKL`, which says it for the back end's log only.)
                    "fail" if args.len() > 1 => {
                        self.u("FK");
                        if matches!(&args[1], Expr::Object(fs) if fs.iter().any(|(k, _)| k == "log")) {
                            self.u("FKL");
                            return format!("FKL({})", self.args(args));
                        }
                        return format!("FKM({})", self.args(args));
                    }
                    "fail" => {
                        // The throw is a statement, so it is in an arrow called at once. Words
                        // that wait (`fail(f() else "…")` in an action) are worked out before
                        // the arrow, as its argument: an `await` inside it would be outside any
                        // `async` function, and the page would not load.
                        let before = std::mem::replace(&mut self.awaited, false);
                        let m = self.args(args);
                        let waits = self.awaited;
                        self.awaited |= before;
                        return if waits {
                            format!("($m=>{{throw Object.assign(Error($m),{{said:1}})}})({m})")
                        } else {
                            format!("(()=>{{throw Object.assign(Error({m}),{{said:1}})}})()")
                        };
                    }
                    // The words of a model's filter that compare: `{at: after(t)}`.
                    "after" | "before" | "startsWith" => return format!("{{{n}:{}}}", self.args(args)),
                    "between" => return format!("{{between:[{}]}}", self.args(args)),
                    // `inc(n)` in a model's change: what to add to the number there.
                    "inc" => return format!("{{\"$inc\":{}}}", self.args(args)),
                    // The back end's surroundings (a key, an address): never in the page.
                    "env" => {
                        if !self.server_mode {
                            self.err(
                                self.pos,
                                "H092",
                                "`env` is the back end's: the page has none",
                                Some("read it in a `server fn` and return what the page may know"),
                            );
                        }
                        self.u("ENV");
                        return format!("ENV({})", self.args(args));
                    }
                    // `confirmed T.add(row)`: this write waits for the back end before anything shows.
                    "confirmed" if args.len() == 1 => {
                        let before = std::mem::replace(&mut self.confirmed_here, true);
                        let js = self.expr(&args[0]);
                        self.confirmed_here = before;
                        return js;
                    }
                    // A setting that must be there, and is never written to the log: `secret("PAY_KEY")`.
                    "secret" => {
                        if !self.server_mode {
                            self.err(
                                self.pos,
                                "H092",
                                "`secret` is the back end's: the page has none, and must have none",
                                Some("read it in a `server fn`, use it there, and return what the page may know"),
                            );
                        }
                        self.u("SEC");
                        return format!("SEC({})", self.args(args));
                    }
                    // `detach f(x)`: the call is begun and not waited for; the runtime logs it if it fails.
                    "detach" => {
                        if !self.server_mode {
                            self.err(
                                self.pos,
                                "H092",
                                "`detach` is the back end's: it lets work outlive the call that began it",
                                Some("in the page, an action already goes on by itself: call it from a handler or a `task`"),
                            );
                        }
                        self.u("DET");
                        let name = match args.first() {
                            Some(Expr::Call(c, _)) => match &**c {
                                Expr::Id(f, _) => f.clone(),
                                _ => String::new(),
                            },
                            _ => String::new(),
                        };
                        let (c, a) = (self.can_await, self.awaited);
                        self.can_await = true;
                        let call = self.args(args);
                        (self.can_await, self.awaited) = (c, a);
                        return format!("DET({},async()=>{call})", json_str(&name));
                    }
                    "bytes" => {
                        self.u("BY");
                        return format!("BY({})", self.args(args));
                    }
                    "data$bytes" => {
                        self.u("BY");
                        return format!("BYB({})", self.args(args));
                    }
                    "int" if self.lookup(n).is_none() && args.len() == 1 => {
                        return format!("Math.trunc({})", self.expr(&args[0]));
                    }
                    "i32" if self.lookup(n).is_none() && args.len() == 1 => {
                        return format!("(({})|0)", self.expr(&args[0]));
                    }
                    "u32" if self.lookup(n).is_none() && args.len() == 1 => {
                        return format!("(({})>>>0)", self.expr(&args[0]));
                    }
                    "f64" if self.lookup(n).is_none() && args.len() == 1 => {
                        return format!("(+({}))", self.expr(&args[0]));
                    }
                    "f32" if self.lookup(n).is_none() && args.len() == 1 => {
                        return format!("Math.fround({})", self.expr(&args[0]));
                    }
                    // `title("(3) Inbox")`, `badge(3)`: the page's title, and the number on the app's icon.
                    "title" | "badge" => {
                        self.u("TTL");
                        return format!("{}({})", if n == "title" { "TTL" } else { "BDG" }, self.args(args));
                    }
                    // `toast("Saved")`: a note in the corner for a few seconds.
                    "toast" => {
                        self.u("TS");
                        return format!("TS({})", self.args(args));
                    }
                    // copy(text), focus(id), scroll(id, where): the runtime's `UT`.
                    // A row of a virtual list by its key or its place: drawn, then brought into view (`VLS`).
                    "scroll"
                        if self.lookup(n).is_none()
                            && matches!(args.get(1), Some(Expr::Object(fs)) if fs.iter().any(|(k, _)| k == "row" || k == "index")) =>
                    {
                        self.u("VLS");
                        return format!("VLS({})", self.args(args));
                    }
                    "copy" | "focus" | "scroll" if self.lookup(n).is_none() => {
                        self.u("UT");
                        let f = match n.as_str() {
                            "copy" => "UTC",
                            "focus" => "UTF",
                            _ => "UTS",
                        };
                        return format!("{f}({})", self.args(args));
                    }
                    // `close()`: the popover or dialog the reader is in; `close("id")`: that one.
                    "close" if self.lookup(n).is_none() && args.len() < 2 => {
                        self.u("CL");
                        return format!("CL({})", self.args(args));
                    }
                    // `asset("name")`: the address of a file in `assets/`.
                    "asset" => {
                        return match args.first() {
                            Some(Expr::Str(name)) => {
                                self.asset(name).map(|f| json_str(&f.url)).unwrap_or("\"\"".into())
                            }
                            _ => {
                                let fix = "asset(\"logo.png\"): written out, so that the build can check it and ship only what is named";
                                self.err(self.pos, "H092", "`asset` takes a file's name in quotes", Some(fix));
                                "\"\"".into()
                            }
                        };
                    }
                    // `scheme("dark")`, `"light"` or `"auto"`: kept for next time.
                    "scheme" => {
                        self.u("SC");
                        self.css.schemed = true;
                        return format!("SCH({})", self.args(args));
                    }
                    _ => {}
                }
            }
        }
        if let Expr::Member(recv, m, safe) = callee {
            // A handle's method that waits (`repo.text(p)`, `run.line()`, `answer.event()`): the handle's own.
            if crate::types::call_key(recv).is_some_and(|k| self.waits.contains(&k)) {
                let r = self.expr(recv);
                let a = self.args(args);
                return self.wait(format!("{r}{}{m}({a})", if *safe { "?." } else { "." }));
            }
            if let Some(js) = self.stream_call(recv, m, args) {
                return js;
            }
            if let Some((model, as_me)) = self.model_recv(recv) {
                return self.model_call(&model, m, args, as_me);
            }
            // `crypto.aes.…`, `crypto.x25519.…`, `crypto.ed25519.…`, `crypto.mlkem768.…`: a page's and
            // the back end's alike (runtime/shared/keys.mote). The first three are the host's, called
            // where they are written; ML-KEM is a battery.
            if let Expr::Member(top, group, _) = &**recv {
                if crate::types::keys::GROUPS.contains(&group.as_str())
                    && matches!(&**top, Expr::Id(n, _) if n == "crypto" && self.lookup(n).is_none())
                {
                    let a = self.args(args);
                    // (`crypto.hkdf.key(raw)`: HKDF's own part, told to give the handle.)
                    if group == "hkdf" {
                        self.u("HKDF");
                        return self.wait(format!("HKDF({a},0,1)"));
                    }
                    let op = |ops: &[&str]| ops.iter().position(|o| o == m).unwrap_or(0);
                    let (part, op) = match group.as_str() {
                        "aes" => ("AES", op(&["seal", "open", "key"])),
                        "x25519" => ("X25", op(&["keyPair", "shared"])),
                        "ed25519" => ("EDS", op(&["keyPair", "sign", "verify"])),
                        _ => ("KEM", op(&["keyPair", "encaps", "decaps"])),
                    };
                    self.u(part);
                    if part == "KEM" {
                        self.off_used = true;
                        self.batteries.insert("mlkem");
                        let k = self.token(true);
                        return self.wait(format!("W(\"KEM\",[{op},{a}]{k})"));
                    }
                    return self.wait(format!("{part}({op},{a})"));
                }
            }
            // `crypto.cert.chain(leaf, intermediates, roots, {at})`: the back end's (sign.mote, X509).
            if matches!(&**recv, Expr::Member(top, word, _) if word == "cert" && matches!(&**top, Expr::Id(n, _) if n == "crypto" && self.lookup(n).is_none()))
            {
                if !self.server_mode {
                    self.err(
                        self.pos,
                        "H092",
                        &format!(
                            "`crypto.cert.{m}` is the back end's: what a page checked proves nothing to the back end"
                        ),
                        Some("do it in a `server fn`, and return what the page may know"),
                    );
                    return "0".into();
                }
                self.u("X509");
                let a = self.args(args);
                return self.wait(format!("CRTC({a})"));
            }
            // `crypto.jwt.read(token)`, `crypto.jwt.verify(token, keys, {…})`: the back end's (sign.mote).
            if matches!(&**recv, Expr::Member(top, word, _) if word == "jwt" && matches!(&**top, Expr::Id(n, _) if n == "crypto" && self.lookup(n).is_none()))
            {
                if !self.server_mode {
                    self.err(
                        self.pos,
                        "H092",
                        &format!(
                            "`crypto.jwt.{m}` is the back end's: what a page checked proves nothing to the back end"
                        ),
                        Some("do it in a `server fn`, and return what the page may know"),
                    );
                    return "0".into();
                }
                self.u("SIG");
                let a = self.args(args);
                let f = match m.as_str() {
                    "read" => "JWTR",
                    "sign" => "JWTS",
                    _ => "JWTV",
                };
                return self.wait(format!("{f}({a})"));
            }
            if let Expr::Id(ns, _) = &**recv {
                if ns == "bytes" && self.lookup(ns).is_none() {
                    // (A method these namespaces lack is the type checker's to report.)
                    let a = self.args(args);
                    return match m.as_str() {
                        "new" => format!("new Uint8Array({a})"),
                        "of" => format!("Uint8Array.from({a})"),
                        "join" => {
                            self.u("BYJ");
                            format!("BYJ({a})")
                        }
                        "base32" | "base64url" => {
                            self.u("BY32");
                            format!("{}({a})", if m == "base32" { "BY32" } else { "BYU" })
                        }
                        "buffer" => {
                            self.u("BYW");
                            format!("BYW({a})")
                        }
                        "find" => {
                            self.u("BYF");
                            format!("BYF({a})")
                        }
                        _ => {
                            self.u("BY");
                            format!("{}({a})", if m == "hex" { "BYH" } else { "BYB" })
                        }
                    };
                }
                if let Some(kind) = TypedKind::from_name(ns) {
                    if self.lookup(ns).is_none() {
                        let ctor = kind.js_ctor();
                        let a = self.args(args);
                        return match m.as_str() {
                            "new" => format!("new {ctor}({a})"),
                            "of" => format!("{ctor}.from({a})"),
                            "shared" => format!(
                                "((g=>(g.__motew===undefined&&typeof WSL!=\"undefined\"&&WSL(),g.__motews?g.__motews({},{a}):new {ctor}({a})))(globalThis))",
                                json_str(kind.name())
                            ),
                            _ => format!("new {ctor}({a})"),
                        };
                    }
                }
                // Passkeys, the page's half: `navigator.credentials` (runtime/page/passkey.mote).
                if ns == "passkey" && self.lookup(ns).is_none() {
                    if self.server_mode {
                        self.err(
                            self.pos,
                            "H092",
                            &format!("`passkey.{m}` is the page's: a passkey is in the person's device, and the back end checks what it signed"),
                            Some("call it in an action, and hand what it gives to a `server fn` (extensions/passkey: passkeySignInFinish)"),
                        );
                        return "0".into();
                    }
                    self.u("PKY");
                    let a = self.args(args);
                    return match m.as_str() {
                        "supported" => "PKS()".into(),
                        "prfSupported" => self.wait("PKP()".into()),
                        "create" => self.wait(format!("PKC({a})")),
                        _ => self.wait(format!("PKG({a})")),
                    };
                }
                // CBOR (RFC 8949): what WebAuthn and COSE write (bytes.mote, part CBOR).
                if ns == "cbor" && self.lookup(ns).is_none() {
                    self.u("CBOR");
                    let a = self.args(args);
                    let f = match m.as_str() {
                        "read" => "CBR",
                        "encode" => "CBE",
                        _ => "CBD",
                    };
                    return format!("{f}({a})");
                }
                if matches!(ns.as_str(), "csv" | "xlsx") && self.lookup(ns).is_none() {
                    return self.sheets_call(ns, m, args);
                }
                // A large .zip read from its end, an entry inflated as it is read, a .gz read through
                // (runtime/shared/files.mote): what inflates calls the battery a piece at a time.
                if ns == "zip" && self.lookup(ns).is_none() && matches!(m.as_str(), "entries" | "open" | "gunzipStream")
                {
                    self.u("ZPS");
                    if m != "entries" {
                        self.u("ZP");
                        self.off_used = true;
                        self.batteries.insert("zip");
                    }
                    let f = match m.as_str() {
                        "entries" => "ZPN",
                        "open" => "ZPO",
                        _ => "ZPG",
                    };
                    let a = self.args(args);
                    return self.wait(format!("{f}({a})"));
                }
                if matches!(ns.as_str(), "zip" | "img") && self.lookup(ns).is_none() {
                    let (f, name, ops): (_, _, &[&str]) = if ns == "zip" {
                        ("ZP", "zip", &["deflate", "inflate", "gzip", "gunzip", "pack", "unpack", "zlib", "unzlib"])
                    } else {
                        let ops = &[
                            "decode", "png", "jpeg", "resize", "crop", "rotate", "mirror", "flip", "blur", "gray",
                            "invert", "adjust", "fit", "fill", "tiff", "bmp", "info", "frames", "convert", "depth",
                            "draw",
                        ];
                        ("IM", "img", ops)
                    };
                    if let Some(op) = ops.iter().position(|o| o == m) {
                        self.u(f);
                        self.off_used = true;
                        self.batteries.insert(name);
                        // Data that nothing else can hold is moved to the
                        // worker: what was made right here, by a call that
                        // makes new bytes, and a name at its last use.
                        // Anything else is copied.
                        let moved: Vec<String> = args
                            .iter()
                            .enumerate()
                            .filter(|(_, a)| self.made_here(a))
                            .map(|(i, _)| (i + 1).to_string())
                            .collect();
                        let a = self.args(args);
                        let moved = if moved.is_empty() { String::new() } else { format!(",[{}]", moved.join(",")) };
                        let k = self.token(moved.is_empty());
                        return self.wait(format!("W(\"{f}\",[{op},{a}]{moved}{k})"));
                    }
                    return "0".into();
                }
                // Pictures that are drawn on, on the page: none of these waits.
                if ns == "paint" && self.lookup(ns).is_none() {
                    let f = match m.as_str() {
                        "new" => "PAN",
                        "from" => "PAF",
                        "image" => "PAI",
                        "copy" => "PAC",
                        "put" => "PAP",
                        "drop" => "PAD",
                        "line" => "PAL",
                        "text" => "PAT",
                        "flat" => "PAFL",
                        "clear" => "PACL",
                        "shape" => "PASH",
                        "gradient" => "PAGR",
                        "color" => "PAK",
                        "path" => "PAPA",
                        "draw" => "PADR",
                        "stamp" => "PAST",
                        "measure" => "PAM",
                        _ => return "0".into(),
                    };
                    self.u("PA");
                    return format!("{f}({})", self.args(args));
                }
                // `words.choose("de")`: the language the app's words are shown in from now on.
                if ns == "words" && m == "choose" && self.lookup(ns).is_none() {
                    self.u("WD");
                    return format!("WDC({})", self.args(args));
                }
                // Numbers, money, shares, lists and counts in a language's way (runtime/shared/fmt.mote).
                if ns == "fmt" && self.lookup(ns).is_none() {
                    let f = match m.as_str() {
                        "number" => "FMN",
                        "currency" => "FMC",
                        "percent" => "FMP",
                        "list" => "FML",
                        "plural" => "FMQ",
                        _ => return "\"\"".into(),
                    };
                    self.u("FM");
                    return format!("{f}({})", self.args(args));
                }
                // A pause of that many milliseconds (none in a test: `globalThis.moteNoWait`).
                if ns == "time" && m == "sleep" && self.lookup(ns).is_none() {
                    let a = self.args(args);
                    return self.wait(format!("new Promise(r=>setTimeout(r,globalThis.moteNoWait?0:+({a})||0))"));
                }
                // A moment (milliseconds, as `now()` gives) in the reader's own words.
                if ns == "time" && self.lookup(ns).is_none() {
                    let a = self.args(args);
                    let f = match m.as_str() {
                        // (The reader's own way, with nothing asked: the browser's one line. Not where the
                        // app has words of its own: then their language.)
                        "clock" if args.len() == 1 && !self.server_mode && !self.words => {
                            return format!("new Date({a}).toLocaleTimeString([],{{hour:\"numeric\",minute:\"2-digit\"}})")
                        }
                        "date" if args.len() == 1 && !self.server_mode && !self.words => {
                            return format!(
                                "new Date({a}).toLocaleDateString([],{{weekday:\"short\",day:\"numeric\",month:\"short\"}})"
                            )
                        }
                        "clock" => "TIC",
                        "date" => "TID",
                        "words" => "TIR",
                        "parts" => "TIP",
                        "of" => "TIO",
                        "add" => "TIA",
                        "next" => "TIN",
                        "startOf" => "TIS",
                        "endOf" => "TIE",
                        "stamp" => "TSTP",
                        "read" => "TIG",
                        "zone" => "TIZ",
                        "zones" => "TIL",
                        "weekStart" => "TIW",
                        _ => return "0".into(),
                    };
                    self.u("TI");
                    return format!("{f}({a})");
                }
                // Calls: a room joined, the devices there are.
                if ns == "rtc" && self.lookup(ns).is_none() {
                    let f = match m.as_str() {
                        "join" => "RTCJ",
                        "devices" => "RTCD",
                        // (The calls offered to this page's person, and one turned down: neither waits.)
                        "rings" => "RTCR",
                        "decline" => "RTCN",
                        _ => return "0".into(),
                    };
                    self.u("RTC");
                    self.rtc = true;
                    self.rings |= m == "rings";
                    let a = self.args(args);
                    if matches!(m.as_str(), "rings" | "decline") {
                        return format!("{f}({a})");
                    }
                    return self.wait(format!("{f}({a})"));
                }
                // A sound with no element (neither waits: what comes back says whether it plays).
                if ns == "sound" && self.lookup(ns).is_none() {
                    let f = match m.as_str() {
                        "play" => "SDP",
                        "stop" => "SDS",
                        _ => return "0".into(),
                    };
                    self.u("SND");
                    return format!("{f}({})", self.args(args));
                }
                // Speech in and out, and the microphones there are.
                if matches!(ns.as_str(), "speech" | "mic") && self.lookup(ns).is_none() {
                    let f = match (ns.as_str(), m.as_str()) {
                        ("speech", "listen") => "SPL",
                        ("speech", "say") => "SPS",
                        ("mic", "list") => "MIC",
                        ("mic", "record") => "MRC",
                        ("mic", "meter") => "MMT",
                        _ => return "0".into(),
                    };
                    // (Recording and measuring a microphone are a part of their own.)
                    self.u(if f.starts_with('M') && f != "MIC" { "REC" } else { "SP" });
                    let a = self.args(args);
                    return self.wait(format!("{f}({a})"));
                }
                // Notifications, and a subscription for a server to push them to.
                // (What the browser holds, and what this device is: the page's, and neither waits.)
                if ns == "notify" && self.lookup(ns).is_none() && matches!(m.as_str(), "allowed" | "kind") {
                    if self.server_mode {
                        let msg = format!("`notify.{m}` is the page's: it is about the device a person is at");
                        self.err(self.pos, "H097", &msg, None);
                        return "0".into();
                    }
                    if m == "allowed" {
                        self.u("NT");
                        return "NTP()".into();
                    }
                    self.u("NTK");
                    return "NTKH()".into();
                }
                if ns == "notify"
                    && self.lookup(ns).is_none()
                    && matches!(m.as_str(), "send" | "enable" | "inbox" | "read" | "devices" | "disable")
                {
                    // Notifications through the back end: it keeps who has which devices and an inbox for each person.
                    let a = self.args(args);
                    self.notes = true;
                    if self.server_mode {
                        self.u("NOTE");
                        let f = match m.as_str() {
                            "send" => "NTSEND",
                            "inbox" => "NTINBOX",
                            "read" => "NTREAD",
                            "devices" => "NTDEV",
                            _ => {
                                self.err(
                                    self.pos,
                                    "H097",
                                    &format!("`notify.{m}` is the page's: it asks the person at this device"),
                                    None,
                                );
                                "NTREAD"
                            }
                        };
                        return self.wait(format!("{f}({a})"));
                    }
                    if m == "send" {
                        self.err(
                            self.pos,
                            "H097",
                            "`notify.send` is the back end's to do: call it in a `server fn`",
                            None,
                        );
                    }
                    self.u("RPC");
                    if matches!(m.as_str(), "enable" | "devices" | "disable") {
                        self.u("NT");
                        self.u("NTE");
                        return self.wait(match m.as_str() {
                            "enable" => format!("NTE({a})"),
                            // (The page asks for its own person's: it has nobody to name.)
                            "devices" => "NTD()".into(),
                            _ => "NTX()".into(),
                        });
                    }
                    return self.wait(format!("RPC(\"notify.{m}\",[{a}])"));
                }
                if matches!(ns.as_str(), "notify" | "push") && self.lookup(ns).is_none() {
                    let f = match (ns.as_str(), m.as_str()) {
                        ("notify", "ask") => "NTA",
                        // (With how it is shown, a third value: its own part, so a page that says only a title
                        // and a line carries what it did before.)
                        // (In the service worker each is this one: shown through the worker's own registration.)
                        ("notify", "show") if args.len() > 2 || self.sw => {
                            self.u("NTSO");
                            "NTSO"
                        }
                        ("notify", "show") => "NTS",
                        ("push", "subscribe") => "PSH",
                        ("push", "unsubscribe") => "PSU",
                        _ => return "0".into(),
                    };
                    self.u("NT");
                    let a = self.args(args);
                    return self.wait(format!("{f}({a})"));
                }
                // (What these have no such call for is the type checker's to say.)
                if matches!(ns.as_str(), "scan" | "cam")
                    && self.lookup(ns).is_none()
                    && !matches!((ns.as_str(), m.as_str()), ("scan", "read") | ("cam", "shot"))
                {
                    return "0".into();
                }
                if ns == "scan" && self.lookup(ns).is_none() && m == "read" {
                    // Codes in a picture: the browser's reader, or Mote's battery.
                    self.u("SR");
                    self.off_used = true;
                    self.batteries.insert("scan");
                    let a = self.args(args);
                    return self.wait(format!("SR({a})"));
                }
                if ns == "cam" && self.lookup(ns).is_none() && m == "shot" {
                    self.u("CM");
                    return self.wait("CSH()".into());
                }
                if ns == "draw" && self.lookup(ns).is_none() {
                    // Drawing on a `surface` (`runtime/page/surface.mote`). A colour may be a role (fg, accent …): it is the page's.
                    for a in args {
                        walk(a, &mut |x| {
                            if let Expr::Str(s) = x {
                                if tables::role(s).is_some() {
                                    self.css.roles.insert(s.clone());
                                }
                            }
                        });
                    }
                    self.u("SF");
                    // Layers and reading back are a part of their own: most pages draw without them.
                    if matches!(m.as_str(), "layer" | "read" | "picture") {
                        self.u("SFL");
                    }
                    return format!("DW.{m}({})", self.args(args));
                }
                if ns == "syntax" && self.lookup(ns).is_none() {
                    // Text to a tree (a battery: wasm, in the worker pool).
                    let op = match m.as_str() {
                        "parse" => 0,
                        "tokens" => 1,
                        "lines" => 2,
                        // (A grammar of the program's own, read: what `parse` then takes as the language.)
                        "grammar" => 3,
                        _ => return "0".into(),
                    };
                    self.u("SY");
                    self.off_used = true;
                    self.batteries.insert("syntax");
                    if op == 3 {
                        self.batteries.insert("grammar");
                    }
                    let a = self.args(args);
                    let k = self.token(true);
                    return self.wait(format!("W(\"SY\",[{op},{a}]{k})"));
                }
                if ns == "html" && self.lookup(ns).is_none() {
                    // HTML cleaned, or as text (a battery: wasm, in the worker pool; on the back end, in place).
                    let op = match m.as_str() {
                        "clean" => 0,
                        "text" => 1,
                        _ => return "0".into(),
                    };
                    self.u("HT");
                    self.batteries.insert("html");
                    let a = self.args(args);
                    let a = if args.len() < 2 { format!("{a},undefined") } else { a };
                    if self.server_mode {
                        return self.wait(format!("HT({op},{a})"));
                    }
                    self.off_used = true;
                    let k = self.token(true);
                    return self.wait(format!("W(\"HT\",[{op},{a}]{k})"));
                }
                if ns == "search" && self.lookup(ns).is_none() {
                    // Full-text search (a battery: wasm, in the worker pool). The index is bytes the page keeps.
                    let op = match m.as_str() {
                        "index" => 0,
                        "find" => 1,
                        "merge" => 2,
                        "open" => 3,
                        "add" => 4,
                        "remove" => 5,
                        "close" => 6,
                        "marks" => 7,
                        "count" => 8,
                        _ => return "0".into(),
                    };
                    // (`SK`: in a page, a searcher's calls go to the search worker, the rest to the
                    // pool; in a worker and on the back end, the battery is called where it is.)
                    self.u("SE");
                    self.u("SK");
                    self.off_used = true;
                    self.batteries.insert("search");
                    let a = self.args(args);
                    let k = self.token(true);
                    return self.wait(format!("SK([{op},{a}]{k})"));
                }
                // `three.*`: records for `canvas scene=`, in three.js's words.
                if ns == "three" && self.lookup(ns).is_none() {
                    self.u("TH");
                    return format!("TH.{m}({})", self.args(args));
                }
                if ns == "font" && self.lookup(ns).is_none() {
                    // A font file (a battery: wasm, in the worker pool). The font is its facts and its bytes, which the page keeps.
                    if m == "use" {
                        // (The browser is given the file under a family name: the page's own work.)
                        self.u("UFT");
                        let a = self.args(args);
                        return self.wait(format!("UFT({a})"));
                    }
                    let ops = ["open", "layout", "outline", "metrics", "subset", "table", "has"];
                    let Some(op) = ops.iter().position(|o| o == m) else { return "0".into() };
                    self.u("FT");
                    self.off_used = true;
                    self.batteries.insert("font");
                    let a = self.args(args);
                    let k = self.token(true);
                    return self.wait(format!("W(\"FT\",[{op},{a}]{k})"));
                }
                if ns == "pdf" && self.lookup(ns).is_none() {
                    // The parts of a document: records, made at once.
                    if crate::types::PDF_PARTS.contains(&m.as_str()) {
                        if m == "image" {
                            // (A picture that is neither a JPEG nor a plain PNG is decoded by img first.)
                            self.u("IM");
                            self.off_used = true;
                            self.batteries.insert("img");
                        }
                        self.u("PDP");
                        return format!("PDP.{m}({})", self.args(args));
                    }
                    // PDF files made, read and changed (a battery: wasm, in the worker pool).
                    let Some(op) = crate::types::PDF_CALLS.iter().position(|o| o == m) else { return "0".into() };
                    self.u("PDF");
                    self.off_used = true;
                    self.batteries.insert("pdf");
                    let a = self.args(args);
                    return self.wait(format!("PDF({op},\"{m}\",[{a}])"));
                }
                if ns == "re" && self.lookup(ns).is_none() {
                    self.u("RE");
                    return format!("RE.{m}({})", self.args(args));
                }
                // A rich text document, made into mail-safe HTML or text, from text, changed by
                // operations (runtime/shared/richtext.mote: one fn, whole in itself, both sides).
                if ns == "richtext" && self.lookup(ns).is_none() {
                    // (The merge of edits made at once is a part of its own, RXO, over RXM.)
                    let merge = match m.as_str() {
                        "transform" => Some(0),
                        "copy" => Some(1),
                        "edit" => Some(2),
                        "take" => Some(3),
                        "snapshot" => Some(4),
                        _ => None,
                    };
                    if let Some(op) = merge {
                        self.u("RXO");
                        self.u("RXM");
                        let a = self.args(args);
                        return if a.is_empty() { format!("RXO({op})") } else { format!("RXO({op},{a})") };
                    }
                    let op = match m.as_str() {
                        "html" => 0,
                        "text" => 1,
                        "from" => 2,
                        "apply" => 3,
                        "pictures" => 4,
                        _ => 9,
                    };
                    self.u("RXM");
                    let a = self.args(args);
                    return if a.is_empty() { format!("RXM({op})") } else { format!("RXM({op},{a})") };
                }
                if ns == "xml" && self.lookup(ns).is_none() {
                    self.u("XM");
                    return format!("XM.{m}({})", self.args(args));
                }
                if ns == "url" && self.lookup(ns).is_none() {
                    self.u("UR");
                    return format!("UR.{m}({})", self.args(args));
                }
                if ns == "gl" && self.lookup(ns).is_none() {
                    self.u("GLS");
                    let f = if m == "pen" { "away" } else { m.as_str() };
                    return format!("GLW.{f}({})", self.args(args));
                }
                // The system's clipboard: each of these waits, and may be refused.
                if ns == "clipboard" && self.lookup(ns).is_none() {
                    let f = match m.as_str() {
                        "text" => "CBT",
                        "image" => "CBI",
                        "put" => "CBP",
                        _ => return "0".into(),
                    };
                    self.u("CB");
                    let js = format!("{f}({})", self.args(args));
                    return self.wait(js);
                }
                // The print dialog and the whole screen, for the page or one element.
                // `log.info("order placed", {order: o.id})`: a line of the back end's log; in a page, the console's.
                if ns == "log" && matches!(m.as_str(), "debug" | "info" | "warn" | "error") && self.lookup(ns).is_none()
                {
                    let a = self.args(args);
                    if self.server_mode {
                        self.u("LOG");
                        return format!("LOG(\"{m}\",{a})");
                    }
                    return format!("console.{m}({a})");
                }
                // `route.link("/join/abc")`: the whole address of a path of this page.
                if ns == "route" && m == "link" && self.lookup(ns).is_none() {
                    // (The back end has no address of a page; the checker has said so.)
                    if self.server_mode {
                        return "\"\"".into();
                    }
                    if self.paths {
                        self.u("RTPL");
                        return format!("RTPL({})", self.args(args));
                    }
                    self.u("RTA");
                    return format!("RTL({})", self.args(args));
                }
                // `route.setFragment(text)`: what stands after `#`, changed where it stands;
                // `route.takeFragment()`: what the address had there, which the page took out of it
                // before anything else ran (the script `build.rs` writes first in a page that asks).
                if ns == "route" && matches!(m.as_str(), "setFragment" | "takeFragment") && self.lookup(ns).is_none() {
                    if self.server_mode {
                        return "\"\"".into();
                    }
                    let f = if m == "setFragment" { "RTFS" } else { "RTT" };
                    self.u(if m == "setFragment" { "RTF" } else { "RTT" });
                    return format!("{f}({})", self.args(args));
                }
                // `route.query("q")`: a value of the address's query, followed; `route.setQuery({q})` changes it.
                if ns == "route" && matches!(m.as_str(), "query" | "setQuery") && self.lookup(ns).is_none() {
                    if self.server_mode {
                        return "null".into();
                    }
                    self.u("RTQ");
                    let f = if m == "query" { "RTQ" } else { "RTQS" };
                    return format!("{f}({})", self.args(args));
                }
                // `screen.idle(60000)`: nobody has touched the page for that long.
                if ns == "screen" && m == "idle" && self.lookup(ns).is_none() {
                    self.u("SCI");
                    return format!("SCI({})", self.args(args));
                }
                // `screen.awake(on)`: the screen kept on while the page is in front (runtime/page/screen.mote).
                if ns == "screen" && m == "awake" && self.lookup(ns).is_none() {
                    self.u("SCW");
                    let a = self.args(args);
                    return self.wait(format!("SCW({a})"));
                }
                // `tar.entries(reader)`: an entry at a time (runtime/shared/files.mote).
                if ns == "tar" && m == "entries" && self.lookup(ns).is_none() {
                    self.u("TAR");
                    let a = self.args(args);
                    return self.wait(format!("TRE({a})"));
                }
                if ns == "screen"
                    && self.lookup(ns).is_none()
                    && matches!(m.as_str(), "print" | "fullscreen" | "open" | "close")
                {
                    let f = match m.as_str() {
                        "print" => "SCP",
                        "fullscreen" => "SCF",
                        "open" => "SCO",
                        _ => "SCC",
                    };
                    self.u(f);
                    return format!("{f}({})", self.args(args));
                }
                if ns == "desktop" && self.lookup(ns).is_none() {
                    self.u("DSK");
                    if matches!(m.as_str(), "openFile" | "openFolder" | "saveFile" | "openWindow" | "webView") {
                        let a = args.first().map(|x| self.expr(x)).unwrap_or_else(|| "{}".into());
                        return self.wait(format!("DSKI({},{a})", json_str(m)));
                    }
                    if matches!(m.as_str(), "checkUpdate" | "installUpdate") {
                        return self.wait(format!("DSKI({},{{}})", json_str(m)));
                    }
                    if m == "menu" {
                        let a = args.first().map(|x| self.expr(x)).unwrap_or_else(|| "[]".into());
                        return self.wait(format!("DSKI(\"menu\",{{items:{a}}})"));
                    }
                    if matches!(m.as_str(), "secretGet" | "secretDel") {
                        let k = args.first().map(|x| self.expr(x)).unwrap_or_else(|| "\"\"".into());
                        return self.wait(format!("DSKI({},{{key:{k}}})", json_str(m)));
                    }
                    if m == "secretSet" {
                        let k = args.first().map(|x| self.expr(x)).unwrap_or_else(|| "\"\"".into());
                        let v = args.get(1).map(|x| self.expr(x)).unwrap_or_else(|| "\"\"".into());
                        return self.wait(format!("DSKI(\"secretSet\",{{key:{k},value:{v}}})"));
                    }
                    if m == "hotkey" {
                        let id = args.first().map(|x| self.expr(x)).unwrap_or_else(|| "\"\"".into());
                        let acc = args.get(1).map(|x| self.expr(x)).unwrap_or_else(|| "\"\"".into());
                        return self.wait(format!("DSKI(\"hotkey\",{{id:{id},accelerator:{acc}}})"));
                    }
                    if m == "tray" {
                        let a = args.first().map(|x| self.expr(x)).unwrap_or_else(|| "{}".into());
                        return format!("DSKF(\"tray\",{a})");
                    }
                    if m == "on" {
                        let ev = args.first().map(|x| self.expr(x)).unwrap_or_else(|| "\"\"".into());
                        let h = args.get(1).map(|x| self.expr(x)).unwrap_or_else(|| "()=>{}".into());
                        return format!("DSKO({ev},{h})");
                    }
                    if matches!(m.as_str(), "setTitle" | "setBadge" | "reveal" | "openExternal") {
                        let a = args.first().map(|x| self.expr(x)).unwrap_or_else(|| "\"\"".into());
                        return format!("DSKF({},{{value:{a}}})", json_str(m));
                    }
                }
                if ns == "el" && self.lookup(ns).is_none() {
                    // An element held through `ref=`. Before it is on the page it is none: reads give 0, the rest do nothing.
                    let mut a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                    // Where the event being handled happened, and what is at a point: the runtime's `ELW`.
                    if matches!(m.as_str(), "from" | "at") {
                        self.u("ELW");
                        return format!("{}({})", if m == "from" { "ELW" } else { "ELA" }, a.join(","));
                    }
                    // (Or the element with that id, wherever on the page it was drawn: another component's field.)
                    // (The checker has said which: a text is an id, anything else an `element?` from a `ref=`.)
                    let by_id = match args.first() {
                        Some(Expr::Str(_) | Expr::Tpl(_)) => true,
                        Some(x) => crate::types::leftmost(x).is_some_and(|at| self.el_ids.contains(&at)),
                        None => false,
                    };
                    // What is done to an element named by its id waits for it, if the action that makes
                    // it appear has only just run (the runtime's `UTW`); what is read is read now.
                    let late = by_id && matches!(m.as_str(), "focus" | "scrollTo" | "select" | "replace");
                    let id = a.first().cloned().unwrap_or_default();
                    if late {
                        a[0] = "n".into();
                    } else if by_id {
                        a[0] = format!("document.getElementById({})", a[0]);
                    }
                    let done = |js: String| if late { format!("UTW({id},n=>{js})") } else { js };
                    if late {
                        self.u("UT");
                    }
                    // A virtual list's rows in view (`VLS`): the id is looked up there.
                    if matches!(m.as_str(), "inView" | "shown") {
                        self.u("VLS");
                        let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                        return format!("{}({})", if m == "inView" { "VRV" } else { "VLW" }, a.join(","));
                    }
                    if m == "row" {
                        self.u("ELW");
                        return format!("ELR({})", a.join(","));
                    }
                    let e = a.first().cloned().unwrap_or("null".into());
                    let arg = |i: usize| a.get(i).cloned().unwrap_or("0".into());
                    // Where it is in what a scroller holds: the runtime's `UT`.
                    if m == "rect" && args.len() > 1 {
                        self.u("UT");
                        return format!("UTR({})", a.join(","));
                    }
                    // Its translate and scale now, half way through a transition too: the runtime's `TF`.
                    if m == "transform" {
                        self.u("TF");
                        return format!("TF({e})");
                    }
                    // A field's caret and selection: the runtime's `CAR`.
                    if let Some(f) = match m.as_str() {
                        "selection" => Some("CAS"),
                        "select" => Some("CAT"),
                        "replace" => Some("CAR"),
                        "caret" => Some("CAC"),
                        _ => None,
                    } {
                        self.u("CAR");
                        return done(format!("{f}({})", a.join(",")));
                    }
                    return match m.as_str() {
                        "scrollTop" | "scrollLeft" | "scrollHeight" | "scrollWidth" => format!("({e}?.{m}??0)"),
                        "width" => format!("({e}?.clientWidth??0)"),
                        "height" => format!("({e}?.clientHeight??0)"),
                        "rect" => format!("(r=>({{x:r?.x??0,y:r?.y??0,width:r?.width??0,height:r?.height??0}}))({e}?.getBoundingClientRect())"),
                        "scrollTo" => done(format!("{e}?.scrollTo({{top:{},left:{},behavior:{}?\"smooth\":\"auto\"}})", arg(1), arg(2), arg(3))),
                        "focus" => done(format!("{e}?.focus()")),
                        "blur" => format!("{e}?.blur()"),
                        _ => "0".into(),
                    };
                }
                if ns == "auth" && self.lookup(ns).is_none() {
                    // Accounts and the session are the back end's; the page asks it.
                    let f = match m.as_str() {
                        "signUp" => "AUN",
                        "signIn" => "AUI",
                        "signOut" => "AUO",
                        "me" => "AUM",
                        "changePassword" => "AUW",
                        "find" => "AUQ",
                        "setPassword" => "AUP",
                        "signInAs" => "AUA",
                        "signOutAll" => "AUX",
                        "create" => "AUCR",
                        "setEmail" => "AUSE",
                        "limit" => "AULT",
                        "verified" => "AUVQ",
                        "setVerified" => "AUVS",
                        // Acting as someone: begun by the back end, ended by either side.
                        "as" => "AUAS",
                        "asEnd" => "AUAE",
                        "actor" => "AUAC",
                        // Second factors; API keys and tokens.
                        "secondFactor" => "AUFS",
                        "hasSecondFactor" => "AUFH",
                        "owed" => "AUOW",
                        "secondPassed" => "AUSP",
                        "secondAt" => "AUSA",
                        "keyMake" => "AUKM",
                        "keys" => "AUKL",
                        "keyRevoke" => "AUKR",
                        "token" => "AUTK",
                        "jwks" => "AUJW",
                        "rotateKeys" => "AURK",
                        "bearer" => "AUBN",
                        "importUsers" => "AUIM",
                        _ => return "0".into(),
                    };
                    // What asks nothing of who is calling is not a call a page can make.
                    if !self.server_mode
                        && matches!(
                            m.as_str(),
                            "find"
                                | "setPassword"
                                | "signInAs"
                                | "signOutAll"
                                | "as"
                                | "actor"
                                | "create"
                                | "setEmail"
                                | "limit"
                                | "verified"
                                | "setVerified"
                                | "secondFactor"
                                | "hasSecondFactor"
                                | "secondPassed"
                                | "secondAt"
                                | "keyMake"
                                | "keys"
                                | "keyRevoke"
                                | "token"
                                | "jwks"
                                | "rotateKeys"
                                | "bearer"
                                | "importUsers"
                        )
                    {
                        self.err(
                            self.pos,
                            "H092",
                            &format!("`auth.{m}` is the back end's: it does not ask who is calling"),
                            Some("call it in a `server fn` that checks who may (a reset token, a role), and return what the page may know"),
                        );
                        return "0".into();
                    }
                    self.auth = true;
                    let a = self.args(args);
                    if self.server_mode {
                        self.u("AUTH");
                        return self.wait(format!("{f}({a})"));
                    }
                    self.u("RPC");
                    return self.wait(format!("RPC(\"auth.{m}\",[{a}])"));
                }
                if ns == "sql" && self.lookup(ns).is_none() {
                    // SQLite, in a worker of its own (`runtime/page/storage.mote`).
                    if !matches!(m.as_str(), "open" | "load" | "run" | "batch" | "bytes" | "close" | "version") {
                        return "0".into();
                    }
                    self.u("SQ");
                    let a = self.args(args);
                    let sep = if a.is_empty() { "" } else { "," };
                    return self.wait(format!("SQ(\"{m}\"{sep}{a})"));
                }
                if ns == "aud" && self.lookup(ns).is_none() {
                    // Sound of its own: music, a voice.
                    let f = match m.as_str() {
                        "open" => "AO",
                        "wave" => "AW",
                        _ => return "0".into(),
                    };
                    self.u("VD");
                    self.off_used = true;
                    self.batteries.insert("mp4");
                    self.batteries.insert("aud");
                    let a = self.args(args);
                    return self.wait(format!("{f}({a})"));
                }
                if ns == "vid" && self.lookup(ns).is_none() {
                    // Video: the browser's codecs, and Mote's own MP4 reader
                    // and writer (a battery, in the worker pool).
                    let f = match m.as_str() {
                        "open" => "VO",
                        "frame" => "VF",
                        "strip" => "VT",
                        "wave" => "VW",
                        "export" => "VX",
                        "close" => "VC",
                        _ => return "0".into(),
                    };
                    self.u("VD");
                    self.off_used = true;
                    self.batteries.insert("mp4");
                    self.batteries.insert("aud");
                    let a = self.args(args);
                    let js = format!("{f}({a})");
                    return if m == "close" { js } else { self.wait(js) };
                }
                if ns == "crypto" && self.lookup(ns).is_none() {
                    let a = self.args(args);
                    match m.as_str() {
                        // A signature with a key pair: the back end's (sign.mote).
                        "sign" | "verify" => {
                            if !self.server_mode {
                                self.err(
                                    self.pos,
                                    "H092",
                                    &format!("`crypto.{m}` is the back end's: a private key is never the page's, and what the page checked proves nothing"),
                                    Some("do it in a `server fn`, and return what the page may know"),
                                );
                                return "0".into();
                            }
                            self.u("SIG");
                            return self.wait(format!("{}({a})", if m == "sign" { "SIGN" } else { "SIGV" }));
                        }
                        // A key pair made, a key's thumbprint, and sealing: the back end's too (sign.mote).
                        "keyPair" | "thumbprint" | "seal" | "open" | "cert" => {
                            if !self.server_mode {
                                self.err(
                                    self.pos,
                                    "H092",
                                    &format!("`crypto.{m}` is the back end's: a key it holds is never the page's"),
                                    Some("do it in a `server fn`, and return what the page may know"),
                                );
                                return "0".into();
                            }
                            // (A certificate read whole is a part of its own: sign.mote's X509.)
                            self.u(if m == "cert" { "X509" } else { "SIG" });
                            let f = match m.as_str() {
                                "keyPair" => "KEYP",
                                "thumbprint" => "KEYT",
                                "cert" => "CRTX",
                                "seal" => "SEAL",
                                _ => "OPEN",
                            };
                            return self.wait(format!("{f}({a})"));
                        }
                        // A battery: wasm, run in the worker pool.
                        "argon2id" => {
                            self.u("A2");
                            self.off_used = true;
                            self.batteries.insert("argon2");
                            let k = self.token(true);
                            return self.wait(format!("W(\"A2\",[{a}]{k})"));
                        }
                        "hash" => {
                            // (MD5 is a part of its own: only a program that writes it out carries it.)
                            if matches!(args.get(1), Some(Expr::Str(k)) if k == "md5") {
                                self.u("MD5");
                                let data = self.expr(&args[0]);
                                return self.wait(format!("MD5({data})"));
                            }
                            // (SHA-3, SHAKE and BLAKE2b, written out: the ML-KEM battery's and argon2id's,
                            // which are made of them. runtime/shared/keys.mote)
                            if let Some(Expr::Str(k)) = args.get(1) {
                                if let Some(which) = crate::types::keys::WRITTEN_HASHES.iter().position(|w| w == k) {
                                    let data = self.expr(&args[0]);
                                    let how = args.get(2).map(|h| self.expr(h));
                                    self.off_used = true;
                                    let t = self.token(true);
                                    if which == 4 {
                                        self.u("A2");
                                        self.batteries.insert("argon2");
                                        let how = how.unwrap_or("{}".into());
                                        return self.wait(format!("W(\"A2\",[{data},0,{{blake2b:{how}}}]{t})"));
                                    }
                                    self.u("KEM");
                                    self.batteries.insert("mlkem");
                                    let length = how.map(|h| format!(",({h}).length")).unwrap_or_default();
                                    return self.wait(format!("W(\"KEM\",[3,{data},{which}{length}]{t})"));
                                }
                            }
                            self.u("SHA");
                            return self.wait(format!("SHA({a})"));
                        }
                        "hmac" => {
                            self.u("HMAC");
                            return self.wait(format!("HMAC({a})"));
                        }
                        "pbkdf2" => {
                            self.u("PBK");
                            return self.wait(format!("PBK({a})"));
                        }
                        "hkdf" => {
                            self.u("HKDF");
                            return self.wait(format!("HKDF({a})"));
                        }
                        // The value as it is: what it says is the key check's (keyflow.rs).
                        "reveal" => return format!("({a})"),
                        // RSA-OAEP: the back end's, as a private key is.
                        "encrypt" | "decrypt" => {
                            if !self.server_mode {
                                self.err(
                                    self.pos,
                                    "H092",
                                    &format!("`crypto.{m}` is the back end's: a private key is never the page's"),
                                    Some("do it in a `server fn`, and return what the page may know"),
                                );
                                return "0".into();
                            }
                            self.u("OAEP");
                            return self.wait(format!("{}({a})", if m == "encrypt" { "ENC" } else { "DEC" }));
                        }
                        // (These two do not wait.)
                        "equal" => {
                            self.u("CEQ");
                            return format!("CEQ({a})");
                        }
                        "crc32" => {
                            self.u("CRC");
                            return format!("CRC({a})");
                        }
                        "random" => {
                            self.u("RND");
                            return format!("RND({a})");
                        }
                        "randomBytes" => {
                            self.u("RNB");
                            return format!("RNB({a})");
                        }
                        // The search a proof of work is: a battery, as argon2id is.
                        "pow" => {
                            self.u("POW");
                            self.off_used = true;
                            self.batteries.insert("pow");
                            let k = self.token(true);
                            return self.wait(format!("W(\"POW\",[{a}]{k})"));
                        }
                        _ => return "0".into(),
                    }
                }
                if ns == "files" && self.lookup(ns).is_none() {
                    // A model's files: the page sends one; the back end's own code keeps and reads them.
                    let f = match (m.as_str(), self.server_mode) {
                        // (Nothing is sent yet: it does not wait.)
                        ("sending", false) => {
                            self.u("FUP");
                            return "FUS()".into();
                        }
                        ("upload", false) => "FUP",
                        ("keep", true) => "FLK",
                        ("bytes", true) => "FLB",
                        ("path", true) => "FLP",
                        ("derive", true) => "FLV",
                        ("upload", true) => {
                            let fix = "in a `server fn`, bytes become a file with `files.keep(data, name)`";
                            self.err(
                                self.pos,
                                "H091",
                                "`files.upload` is the page's: it sends a file to the back end",
                                Some(fix),
                            );
                            return "0".into();
                        }
                        ("keep" | "bytes" | "path" | "derive", false) => {
                            let fix =
                                "the page sends a file with `files.upload(data, name)`, and shows one by its `url`";
                            self.err(
                                self.pos,
                                "H092",
                                &format!("`files.{m}` is the back end's: the files are kept there"),
                                Some(fix),
                            );
                            return "0".into();
                        }
                        _ => return "0".into(),
                    };
                    self.u(if self.server_mode { "FILE" } else { "FUP" });
                    let a = self.args(args);
                    return self.wait(format!("{f}({a})"));
                }
                if matches!(ns.as_str(), "tcp" | "ws") && self.lookup(ns).is_none() {
                    // A connection of the back end's own, below HTTP: never the page's.
                    if !self.server_mode {
                        let msg = if ns == "tcp" {
                            "`tcp` is the back end's: a page cannot open a connection to another machine of its own"
                        } else {
                            "`ws.open` is the back end's: a page that wants a line of its own to the back end has `live` values and `on` events"
                        };
                        self.err(
                            self.pos,
                            "H092",
                            msg,
                            Some("open it in a `server fn` (or a fn one calls), and return what the page may know"),
                        );
                        return "0".into();
                    }
                    let (f, part, waits) = match (ns.as_str(), m.as_str()) {
                        ("tcp", "open") => ("TCO", "TCP", true),
                        ("tcp", "take") => ("TCT", "TCP", true),
                        ("tcp", "pools") => ("TCPS", "TCP", false),
                        ("ws", "open") => ("WSO", "WSC", true),
                        _ => return "0".into(),
                    };
                    self.u(part);
                    let a = self.args(args);
                    let js = format!("{f}({a})");
                    return if waits { self.wait(js) } else { js };
                }
                if ns == "proc" && self.lookup(ns).is_none() {
                    // Another program: the back end's alone.
                    if !self.server_mode {
                        self.err(
                            self.pos,
                            "H092",
                            "`proc` is the back end's: a page cannot start a program",
                            Some("call it in a `server fn`, and return what the page may know"),
                        );
                        return "0".into();
                    }
                    let f = match m.as_str() {
                        "run" => "PRR",
                        "start" => "PRS",
                        _ => return "0".into(),
                    };
                    self.u("PROC");
                    let a = self.args(args);
                    return self.wait(format!("{f}({a})"));
                }
                if matches!(ns.as_str(), "net" | "db" | "fs") && self.lookup(ns).is_none() {
                    // The machine's own files, past the few a page is given: the back end's alone.
                    if ns == "fs" && !self.server_mode && matches!(m.as_str(), "folder" | "watch" | "unwatch") {
                        self.err(
                            self.pos,
                            "H092",
                            &format!("`fs.{m}` is the back end's: a page has its private files, and the files a person picks"),
                            Some("call it in a `server fn` or `native fn`, and return what the page may know"),
                        );
                        return "0".into();
                    }
                    // A record as a form's text: in the page and the back end alike, and it does not wait.
                    if ns == "net" && m == "form" {
                        self.u("NET");
                        let a = self.args(args);
                        return format!("NFM({a})");
                    }
                    // Looking a name up, and whether an address is public: the back end's.
                    if ns == "net" && matches!(m.as_str(), "lookup" | "public") {
                        if !self.server_mode {
                            self.err(
                                self.pos,
                                "H092",
                                &format!("`net.{m}` is the back end's: a page cannot look a host's name up"),
                                Some("call it in a `server fn`; to fetch an address a person gave, `net.send(\"GET\", url, {public: true})` there"),
                            );
                            return "0".into();
                        }
                        self.u("NETS");
                        let a = self.args(args);
                        if m == "lookup" && args.len() > 1 {
                            self.u("NRC");
                            return self.wait(format!("NRC({a})"));
                        }
                        return if m == "lookup" { self.wait(format!("NLK({a})")) } else { format!("NPB({a})") };
                    }
                    // (A file as the body, written out: read from the disk as it is sent. And `to`: the
                    // answer to a file as it arrives. The back end's: runtime/server/net.mote, NFL.)
                    let mut args = args.to_vec();
                    if ns == "net" && m == "send" && self.server_mode {
                        if let Some(Expr::Object(fs)) = args.get_mut(2) {
                            if fs.iter().any(|(k, _)| k == "to") {
                                self.u("NFL");
                            }
                            for (k, v) in fs.iter_mut() {
                                if let (true, Expr::Object(bs)) = (k == "body", &*v) {
                                    if crate::types::file_body(bs) {
                                        self.u("NFL");
                                        let spec = self.expr(v);
                                        *v = Expr::Raw(format!("NFB({spec})"));
                                    }
                                }
                            }
                        }
                    }
                    // (A page's: a private file or one picked unread, sent from the disk as it is read, and
                    // `progress`, which an XMLHttpRequest tells: runtime/page/storage.mote, NFP and NXP.)
                    let mut watched = false;
                    if ns == "net" && m == "send" && !self.server_mode {
                        if let Some(Expr::Object(fs)) = args.get_mut(2) {
                            watched = fs.iter().any(|(k, _)| k == "progress");
                            for (k, v) in fs.iter_mut() {
                                if let (true, Expr::Object(bs)) = (k == "body", &*v) {
                                    if crate::types::file_body(bs) {
                                        self.u("NFP");
                                        let spec = self.expr(v);
                                        *v = Expr::Raw(format!("await NFP({spec})"));
                                    }
                                }
                            }
                        }
                        if watched {
                            self.u("NXP");
                        }
                    }
                    let args = &args[..];
                    // A sealed file (`fs.open` and `fs.writer` with `seal` written out).
                    let sealed = ns == "fs"
                        && matches!(m.as_str(), "open" | "writer")
                        && matches!(args.get(1), Some(Expr::Object(fs)) if fs.iter().any(|f| f.0 == "seal"));
                    if sealed {
                        self.u("SLD");
                    }
                    let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                    let arg = |i: usize| a.get(i).cloned().unwrap_or("void 0".into());
                    // (The back end's own `send` and `stream`: the same, and `public: true`.)
                    // (And its `get`, `post` and the rest: within the default time allowed, where none is given.)
                    if ns == "net" && self.server_mode {
                        self.u("NETS");
                    }
                    let net = if self.server_mode { "NETH" } else { "NET" };
                    let js = match (ns.as_str(), m.as_str()) {
                        ("net", "send") if self.server_mode => format!("NSS({},{},{})", arg(0), arg(1), arg(2)),
                        ("net", "stream") if self.server_mode => format!("NTS({},{},{})", arg(0), arg(1), arg(2)),
                        ("net", "send") if watched => format!("NSD({},{},{},NXP)", arg(0), arg(1), arg(2)),
                        ("net", "send") => format!("NSD({},{},{})", arg(0), arg(1), arg(2)),
                        ("net", "stream") => format!("NST({},{},{})", arg(0), arg(1), arg(2)),
                        ("fs", "folder") => format!("FSF({})", arg(0)),
                        ("fs", "watch") => format!("FSWA({},{})", arg(0), arg(1)),
                        ("fs", "unwatch") => {
                            self.u("FS");
                            return format!("FSWU({})", arg(0));
                        }
                        ("fs", "append") => format!("FSA({},{})", arg(0), arg(1)),
                        ("fs", "exists") => format!("FSE({})", arg(0)),
                        ("fs", "info") => format!("FSI({})", arg(0)),
                        ("fs", "entries") => format!("FSX({})", arg(0)),
                        ("fs", "move") => format!("FSM({},{})", arg(0), arg(1)),
                        ("fs", "mkdir") => format!("FSN({})", arg(0)),
                        ("net", "get") => format!("{net}(\"GET\",{},void 0,{})", arg(0), arg(1)),
                        ("net", "text") => format!("{net}(\"GET\",{},void 0,{},1)", arg(0), arg(1)),
                        ("net", "bytes") => format!("{net}(\"GET\",{},void 0,{},2)", arg(0), arg(1)),
                        ("net", "del") => format!("{net}(\"DELETE\",{},void 0,{})", arg(0), arg(1)),
                        ("net", "post") => format!("{net}(\"POST\",{},{},{})", arg(0), arg(1), arg(2)),
                        ("net", "put") => format!("{net}(\"PUT\",{},{},{})", arg(0), arg(1), arg(2)),
                        ("db", "get") => format!("DB(0,\"get\",[{}])", arg(0)),
                        ("db", "set") => format!("DB(1,\"put\",[{},{}])", arg(1), arg(0)),
                        ("db", "del") => format!("DB(1,\"delete\",[{}])", arg(0)),
                        ("db", "keys") => "DB(0,\"getAllKeys\",[])".to_string(),
                        ("db", "all") => "DBA()".to_string(),
                        ("db", "persist") => "DBP()".to_string(),
                        ("db", "persisted") => "DBK()".to_string(),
                        ("db", "room") => "DBM()".to_string(),
                        ("fs", "text") => format!("FSR({})", arg(0)),
                        ("fs", "bytes") => format!("FSB({})", arg(0)),
                        ("fs", "pick") => format!("FSK({}{})", arg(0), picked_how(0, args.get(1))),
                        ("fs", "pickMany") => format!("FSK({},1{})", arg(0), picked_how(1, args.get(1))),
                        ("fs", "pickFolder") => format!("FSK({},2{})", arg(0), picked_how(1, args.get(1))),
                        ("fs", "write") => format!("FSW({},{})", arg(0), arg(1)),
                        ("fs", "del") => format!("FSD({})", arg(0)),
                        ("fs", "list") => format!("FSL({})", arg(0)),
                        ("fs", "save") => format!("FSS({},{})", arg(0), arg(1)),
                        // (A sealed file's: runtime/shared/files.mote, part SLD.)
                        ("fs", "open") if sealed => format!("SLO({},{})", arg(0), arg(1)),
                        ("fs", "writer") if sealed => format!("SLW({},{})", arg(0), arg(1)),
                        ("fs", "open") => format!("FSO({})", arg(0)),
                        ("fs", "writer") => format!("FWR({},{})", arg(0), arg(1)),
                        _ => "0".to_string(),
                    };
                    self.u(match ns.as_str() {
                        "fs" if m == "open" => "FSO",
                        "fs" if m == "writer" => "FWR",
                        "fs" if !self.server_mode
                            && matches!(m.as_str(), "append" | "exists" | "info" | "entries" | "move" | "mkdir") =>
                        {
                            "FSM"
                        }
                        "net" => "NET",
                        "db" if matches!(m.as_str(), "persisted" | "room") => "ROOM",
                        "db" => "DB",
                        _ if m.starts_with("pick") && !self.server_mode => "FSK",
                        _ => "FS",
                    });
                    return self.wait(js);
                }
                if ns == "store" && self.lookup(ns).is_none() {
                    let a = self.args(args);
                    match m.as_str() {
                        "get" => {
                            self.u("PG");
                            return format!("PG({a},null)");
                        }
                        "set" if args.len() == 2 => {
                            let (k, v) = (self.expr(&args[0]), self.expr(&args[1]));
                            return format!("localStorage.setItem({k},JSON.stringify({v}))");
                        }
                        "remove" => return format!("localStorage.removeItem({a})"),
                        _ => {}
                    }
                }
            }
            if tables::MUTATING.contains(&m.as_str()) {
                self.write(recv, false);
            }
            if m == "toArray" && args.is_empty() {
                return format!("Array.from({})", self.expr(recv));
            }
            // A number of several bytes, read from bytes or written into them.
            let kind =
                |a: Option<&Expr>| matches!(a, Some(Expr::Str(k)) if crate::types::BYTES_KINDS.contains(&k.as_str()));
            if (m == "read" && args.len() == 2 || m == "write" && args.len() == 3) && kind(args.get(1)) {
                self.u("BYN");
                if m == "write" {
                    self.write(recv, false);
                }
                let r = self.expr(recv);
                return format!("{}({r},{})", if m == "read" { "BRD" } else { "BWR" }, self.args(args));
            }
            // Two vectors of 32-bit floats, multiplied and added up.
            if m == "dot" && args.len() == 1 {
                self.u("BYD");
                let r = self.expr(recv);
                return format!("BYD({r},{})", self.expr(&args[0]));
            }
            // An address for bytes, for `image` and `link`.
            if m == "url" && args.len() <= 1 {
                self.u("BU");
                let r = self.expr(recv);
                return format!("BU({r}{}{})", if args.is_empty() { "" } else { "," }, self.args(args));
            }
            // Text in a character set of its label's (`b.text("iso-8859-2")`).
            // (Not a namespace's `text`, `net.text(url)`; a handle's that waits was written above.)
            if args.len() == 1 && m == "text" && !matches!(&**recv, Expr::Id(n, _) if self.lookup(n).is_none()) {
                self.u("TXC");
                // (One that can be given a legacy multi-byte set's label: the charsets battery.)
                // (And what it is inflated with where it is carried inside: asked for here, not
                // by its `needs`, which would move that part for programs that have it anyway.)
                if crate::lazy::label_may_be_multibyte(&args[0]) {
                    self.u("TXB");
                    self.u("INF");
                }
                let r = self.expr(recv);
                return format!("TXC({r},{})", self.expr(&args[0]));
            }
            // What `bytes` can be read as.
            if args.is_empty() && matches!(m.as_str(), "base32" | "base64url") {
                self.u("BY32");
                return format!("{}({})", if m == "base32" { "B32" } else { "B64U" }, self.expr(recv));
            }
            if args.is_empty() && matches!(m.as_str(), "text" | "hex" | "base64") {
                self.u("BY");
                let f = match m.as_str() {
                    "text" => "TX",
                    "hex" => "HX",
                    _ => "B64",
                };
                // (`b?.base64()` of bytes that may be none: none, not a fault.)
                if *safe {
                    return format!("(b=>b==null?void 0:{f}(b))({})", self.expr(recv));
                }
                return format!("{f}({})", self.expr(recv));
            }
            if m == "isEmpty" && args.is_empty() {
                return format!("(!{}.length)", self.expr(recv));
            }
            if m == "remove" && args.len() == 1 {
                self.u("rmv");
                return format!("rmv({},{})", self.expr(recv), self.expr(&args[0]));
            }
        }
        if let Expr::Id(n, _) = callee {
            let func = matches!(self.lookup(n), Some(K::Func));
            if func {
                if let Some(muts) = self.fn_muts.get(n).cloned() {
                    for (i, is_mut) in muts.into_iter().enumerate() {
                        if is_mut {
                            if let Some(arg) = args.get(i) {
                                self.write(arg, false);
                            }
                        }
                    }
                }
            }
            if let Some(f) = self.bid(n, |k| matches!(k, K::Func)).filter(|_| func) {
                let mut srcs = BTreeSet::new();
                args.iter().for_each(|a| self.srcs_into(a, &mut srcs));
                let (on, param) = self.bids(&srcs.into_iter().collect::<Vec<_>>());
                self.cur.calls.push((f, on, param));
            }
            // A call between back ends is not the page's to make: nothing of it is in the page.
            // (A component's own fn hides one of the program's by its name.)
            let func = func && self.own_fn(n).is_none();
            if func && !self.server_mode && !self.in_kit && self.peer_fns.contains(n) {
                let msg = format!("`{n}` is a call between back ends: a page cannot make it");
                let fix = format!("call it in a `server fn` the page may call: `server fn ask(…) requires signedIn` with `return {n}(…)?` in it");
                self.err(self.pos, "H122", &msg, Some(&fix));
                return "0".into();
            }
            // A `server fn` or `native fn` called from the page: its name and arguments go to the host.
            if func && !self.server_mode && !self.in_kit && self.server_fns.contains(n) {
                self.u("RPC");
                let is_native = self.native_fns.contains(n);
                let js = if self.server_off_fns.contains(n) {
                    let act = match &self.cur_action {
                        Some(a) => format!(",act:${a}"),
                        None => String::new(),
                    };
                    let nat = if is_native { ",native:1" } else { "" };
                    let tok = match (self.newest, self.tok) {
                        (1, _) => ",this",
                        (2, true) => ",this",
                        _ => "",
                    };
                    format!("RPC(\"{n}\",[{}],{{stream:1{act}{nat}}}{tok})", self.args(args))
                } else if is_native {
                    let tok = match (self.newest, self.tok) {
                        (1, _) => ",this",
                        (2, true) => ",this",
                        _ => "",
                    };
                    format!("RPC(\"{n}\",[{}],{{native:1}}{tok})", self.args(args))
                } else {
                    format!("RPC(\"{n}\",[{}]{})", self.args(args), self.rpc_token())
                };
                return self.wait(js);
            }
            // A `server off fn` called from another server-side fn runs on a Worker thread too
            // (inside a Worker itself `server_off_fns` is empty so nested calls run inline).
            if func && self.server_mode && self.server_off_fns.contains(n) && self.can_await {
                self.u("SOFF");
                let a = self.args(args);
                let js = format!("SOFFR({},[{}],null,false)", json_str(n), a);
                return self.wait(js);
            }
            if func && !self.in_kit && self.off_fns.contains(n) && self.can_off && self.can_await {
                self.off_used = true;
                self.u("WK");
                let moved: Vec<String> =
                    (0..args.len()).filter(|&i| self.made_here(&args[i])).map(|i| i.to_string()).collect();
                let moved = if moved.is_empty() { String::new() } else { format!(",[{}]", moved.join(",")) };
                let k = self.token(moved.is_empty());
                let js = format!("W(\"${n}\",[{}]{moved}{k})", self.args(args));
                return self.wait(js);
            }
        }
        let waits = matches!(callee, Expr::Id(n, _) if self.fn_waits(n) && matches!(self.lookup(n), Some(K::Func)));
        // (In the page a turn is handed to the operations written in the block, and to nothing they call.)
        if waits && self.atomic.is_some() && !self.server_mode {
            let msg = format!("inside `atomic` in the page, models are read and written in the block itself: `{}` waits, and might wait on the block it is in", crate::model::show(callee));
            self.err(
                self.pos,
                "H114",
                &msg,
                Some("call it before the block or after it, or write its operations here"),
            );
        }
        let js = if waits && self.tok {
            let comma = if args.is_empty() { "" } else { "," };
            format!("{}.call(this{comma}{})", self.expr(callee), self.args(args))
        } else {
            format!("{}({})", self.expr(callee), self.args(args))
        };
        match callee {
            Expr::Id(n, _) if self.fn_waits(n) && matches!(self.lookup(n), Some(K::Func)) => self.wait(js),
            _ => js,
        }
    }

    // ---- models ----

    /// `Model`, or `Model.as(me)`, before an operation's name.
    fn model_recv(&self, recv: &Expr) -> Option<(String, bool)> {
        // (A component of the model's name, the page's or the kit's `Command`, is a tag: it does not hide the model.)
        let is_model = |e: &Expr| match e {
            Expr::Id(g, _) if matches!(self.lookup(g), None | Some(K::Comp(_))) && self.schema.get(g).is_some() => {
                Some(g.clone())
            }
            _ => None,
        };
        if let Some(g) = is_model(recv) {
            return Some((g, false));
        }
        let Expr::Call(c, _) = recv else { return None };
        match &**c {
            Expr::Member(o, m, _) if m == "as" => is_model(o).map(|g| (g, true)),
            _ => None,
        }
    }

    /// Whether `e` is a write of a model that the page shows at once (`T.add`, `T.set`, `T.del`
    /// of a model kept on the back end, written in the page, with nothing that says `confirmed`).
    fn shows_at_once(&self, e: &Expr, settled: bool, used: bool) -> bool {
        let Expr::Call(c, _) = e else { return false };
        let Expr::Member(recv, op, _) = &**c else { return false };
        match self.model_recv(recv) {
            Some((name, _)) => self.at_once(&name, op, settled, used),
            None => false,
        }
    }

    /// The same, of a model's operation by name. Not: a model that says `confirmed`, or a program
    /// that does; a model one of whose checks the page cannot try (it reads a hidden field), or
    /// whose key the page is not given; `addAll`, `setAll`, `take` (many rows, or one the page
    /// cannot name); a write in a `fn` with no `else` of its own (`settled`), whose failure is the
    /// fn's caller's to settle: the caller is waiting for it; a write whose row the program goes
    /// on to use (`used`) where a `before` hook of the back end may have changed that row.
    ///
    /// (Someone who is only looking, acting as another (`auth.as`), is refused every write by the
    /// back end. That is known only as the page runs, so it is `MW` that decides it
    /// (runtime/page/writes.mote): while `auth.acting` says looking only, a write waits for the
    /// back end's word, as a `confirmed` one does, and nothing is shown and taken back.)
    fn at_once(&self, name: &str, op: &str, settled: bool, used: bool) -> bool {
        if self.server_mode || self.writes_confirmed || self.confirmed_here || (self.in_fn && !settled) {
            return false;
        }
        if used && self.before_hooks.contains(&(name.to_string(), op.to_string())) {
            return false;
        }
        let Some(m) = self.schema.get(name) else { return false };
        let key = m.key_field();
        matches!(op, "add" | "set" | "del")
            && !m.local
            && !m.confirmed
            && !m.readonly
            && !key.hidden
            && !key.private
            && matches!(key.kind, 's' | 'n' | 'i')
            && !m.checks.iter().any(|c| m.hides(&c.2))
    }

    /// An operation of a model. A local model's is run by the engine on the page's own
    /// SQLite; one kept on the back end is a call there from the page (checked against
    /// the model's rules), and the engine itself in a `server fn`.
    fn model_call(&mut self, name: &str, op: &str, args: &[Expr], as_me: bool) -> String {
        // (Whether what it gives is used: asked before its arguments are written, which may hold a write of their own.)
        let used = !std::mem::take(&mut self.bare);
        let Some(m) = self.schema.get(name).cloned() else { return "0".into() };
        // (An operation there is none of is the type checker's to report.)
        if !crate::model::READS.contains(&op) && !crate::model::WRITES.contains(&op) {
            return "0".into();
        }
        // (In a test: through the door, as a page asks.)
        if !m.local {
            if let Some(js) = self.c3_model(name, op, args) {
                return js;
            }
        }
        let mut parts: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
        let quoted = format!("{},{}", json_str(name), json_str(op));
        if m.local {
            if self.server_mode {
                let msg = format!("`{name}` is a `local model`, kept in the browser: the back end cannot reach it");
                self.err(
                    self.pos,
                    "H113",
                    &msg,
                    Some("make it a `model`, or hand the back end what it needs as an argument"),
                );
                return "0".into();
            }
            self.u("MD");
            self.u("SQ");
            self.local_models = true;
            let tx = self.atomic.as_ref().map(|t| format!(",0,{t}")).unwrap_or_default();
            return self.wait(format!("MD({quoted},[{}]{tx})", parts.join(",")));
        }
        if self.server_mode {
            self.u("MD");
            let tx = self.atomic.as_ref().map(|t| format!(",{t}")).unwrap_or_default();
            return self.wait(format!("MD({quoted},[{}],{}{tx})", parts.join(","), as_me as u8));
        }
        if self.atomic.is_some() {
            let msg = format!(
                "`atomic` in the page makes one of operations on local models, and `{name}` is kept on the back end"
            );
            self.err(self.pos, "H114", &msg, Some("do them together in a `server fn`, inside `atomic` there"));
        }
        self.u("RPC");
        self.remote_models = true;
        // The model's checks are tried in the page first, on the row as far as it is given.
        let row = match op {
            "add" | "addAll" => Some(0),
            "set" | "setAll" | "take" => Some(1),
            _ => None,
        };
        if let (Some(i), true) = (row.filter(|i| *i < parts.len()), m.checks.iter().any(|c| !m.hides(&c.2))) {
            self.u("MDK");
            self.page_checks.insert(name.to_string());
            parts[i] = format!("MDK({},{})", json_str(name), parts[i]);
        }
        // A write the page shows at once: the runtime puts the row it expects in the `live`
        // values it belongs in, sends the write, and takes it back if the back end refuses it.
        // It is handed the action it stands in and the `else` beside it, for a refusal that
        // comes after the action has gone on.
        if self.at_once(name, op, self.late_else.is_some(), used) {
            self.u("MW");
            self.u("LVR");
            self.page_writes.insert(name.to_string());
            let action = self.cur_action.as_ref().map(|a| format!("${a}")).unwrap_or("0".into());
            let late = self.late_else.take().unwrap_or("0".into());
            return self.wait(format!("MW({quoted},[{}],{action},{late})", parts.join(",")));
        }
        // (A read that nothing waits for any more is let go of; a write is not.)
        let token = if crate::model::READS.contains(&op) { self.rpc_token() } else { "" };
        self.wait(format!("RPC({},[{}]{token})", json_str(&format!("{name}.{op}")), parts.join(",")))
    }

    /// A model's checks as the runtime runs them: `[test, what to say, the fields it reads]`.
    /// A check reads the row's fields and nothing else of the program. `page`: those the
    /// page may try first (none that reads a hidden field).
    pub fn model_checks(&mut self, m: &crate::model::Info, page: bool) -> String {
        let wall = std::mem::replace(&mut self.wall, self.scopes.len());
        self.push();
        self.bind("row", K::Param(true));
        let mut out = Vec::new();
        for (e, why, reads) in m.checks.iter().filter(|c| !(page && m.hides(&c.2))) {
            let on_row = |n: &str| {
                m.field(n).map(|_| Expr::Member(Box::new(Expr::Id("row".into(), m.pos)), n.to_string(), false))
            };
            self.pos = m.pos;
            let test = self.read(&crate::model::rename(e, &on_row));
            let reads: Vec<String> = reads.iter().map(|r| json_str(r)).collect();
            out.push(format!("[($row)=>({test}),{},[{}]]", json_str(why), reads.join(",")));
        }
        self.pop();
        self.wall = wall;
        out.join(",")
    }

    /// An expression a binding or a `derive` reads: it may not write or wait.
    pub fn read(&mut self, e: &Expr) -> String {
        let (w, p, c) = (self.write_ok, self.pure, self.can_await);
        (self.write_ok, self.pure, self.can_await) = (false, false, false);
        let s = self.expr(e);
        (self.write_ok, self.pure, self.can_await) = (w, p, c);
        s
    }

    /// `e` read as the body of an arrow (`()=>…`): a record written out goes
    /// in parentheses, since `()=>{"a":1}` is a block, and a syntax error.
    pub fn body(&mut self, e: &Expr) -> String {
        let s = self.read(e);
        if s.starts_with('{') {
            format!("({s})")
        } else {
            s
        }
    }

    // ---- statements ----

    pub fn stmts(&mut self, ss: &[Stmt]) -> String {
        self.push();
        let s = ss.iter().map(|s| self.stmt(s)).collect();
        self.pop();
        s
    }

    /// A statement, after a mark of where it was written (`srcmap.rs`: taken out of the text again
    /// as the build is finished, and what the source maps are made of).
    pub fn stmt(&mut self, s: &Stmt) -> String {
        let pos = match s {
            Stmt::Let(_, _, p) | Stmt::Assign(_, _, _, p) | Stmt::Expr(_, p) | Stmt::Atomic(_, p) => Some(*p),
            Stmt::If(c, _, _) | Stmt::While(c, _) | Stmt::For(_, c, _, _) | Stmt::Return(Some(c)) => {
                crate::types::leftmost(c)
            }
            _ => None,
        };
        let js = self.stmt_bare(s);
        match pos {
            Some(p) => format!("{}{js}", crate::srcmap::at(p)),
            None => js,
        }
    }

    fn stmt_bare(&mut self, s: &Stmt) -> String {
        if let Some(js) = self.c3_stmt(s) {
            return js;
        }
        // (`lock(name)` + a block: emit/outside.rs.)
        if let Some(js) = self.outside_stmt(s) {
            return js;
        }
        match s {
            Stmt::Let(name, e, pos) => {
                self.pos = *pos;
                // (`let $n=$n+1` would read the new one before it has a value: JavaScript's rule. A prop is
                // read through `p`, so it may be copied into a local of its own name.)
                if self.lookup(name).is_some_and(|k| !matches!(k, K::Prop)) {
                    let mut reads = false;
                    walk(e, &mut |x| reads |= matches!(x, Expr::Id(m, _) if m == name));
                    if reads {
                        let msg = format!("this `let {name}` reads `{name}`: the new one, which has no value yet");
                        let fix =
                            format!("give the new one another name, or write `{name} = …` to change the one there is");
                        self.err(*pos, "H022", &msg, Some(&fix));
                    }
                }
                let v = self.expr(e);
                let srcs = self.srcs(e);
                self.bind(name, K::Local(srcs));
                format!("let ${name}={v};{}", self.drain())
            }
            Stmt::Assign(target, op, val, pos) => {
                self.pos = *pos;
                let v = self.expr(val);
                // Assigning a prop hands the value back to the caller.
                if let Expr::Id(n, _) = target {
                    if matches!(self.lookup(n), Some(K::Prop)) {
                        self.cur.writes.extend(self.bid(n, |k| matches!(k, K::Prop)));
                        let v = if *op == "=" { v } else { format!("p.{n}?.(){}{v}", &op[..op.len() - 1]) };
                        return format!("p.{n}$?.({v});{}", self.drain());
                    }
                }
                self.write(target, true);
                let t = match target {
                    Expr::Id(n, ipos) => match self.lookup(n) {
                        Some(K::State) => format!("${n}.v"),
                        Some(K::Local(_) | K::Param(_) | K::MutParam | K::Derive(_)) => format!("${n}"),
                        Some(_) => {
                            self.err(*ipos, "H032", &format!("`{n}` can't be assigned"), None);
                            format!("${n}")
                        }
                        None => {
                            let fix = format!("declare it: `let {n} = …` or `state {n} = …`");
                            self.err(*ipos, "H020", &format!("unknown name `{n}`"), Some(&fix));
                            n.clone()
                        }
                    },
                    // (A prop is read as `p.x?.()`, which cannot be assigned through.)
                    Expr::Member(..) | Expr::Index(..) => self.expr(target).replace("?.()", "()"),
                    _ => {
                        self.err(*pos, "H032", "this can't be assigned", None);
                        "_".into()
                    }
                };
                // The notification follows the write: with a wait in `v`, one
                // sent first would be answered before the write happened.
                format!("{t}{op}{v};{}", self.drain())
            }
            Stmt::Expr(e, pos) => {
                self.pos = *pos;
                // (A model's write that stands alone: nothing reads the row it gives.)
                let mut inner = e;
                loop {
                    inner = match inner {
                        Expr::Try(a) | Expr::Else(a, _) => a,
                        Expr::Call(c, args)
                            if args.len() == 1 && matches!(&**c, Expr::Id(n, _) if n == "confirmed") =>
                        {
                            &args[0]
                        }
                        _ => break,
                    };
                }
                self.bare = matches!(inner, Expr::Call(c, _) if matches!(&**c, Expr::Member(recv, _, _) if self.model_recv(recv).is_some()));
                let v = self.expr(e);
                self.bare = false;
                format!("{v};{}", self.drain())
            }
            Stmt::If(c, then, els) => {
                let c = self.expr(c);
                let pre = self.drain();
                let t = self.stmts(then);
                let e = els.as_ref().map(|e| format!("else{{{}}}", self.stmts(e))).unwrap_or_default();
                format!("{pre}if({c}){{{t}}}{e}")
            }
            Stmt::For(v, it, body, pos) => {
                let i = self.expr(it);
                let pre = self.drain();
                let srcs = self.srcs(it);
                self.push();
                self.bind(v, K::Local(srcs));
                let b = self.stmts(body);
                self.pop();
                if self.index_fors.contains(pos) {
                    let a = self.fresh();
                    let k = self.fresh();
                    format!("{pre}for(let {a}={i},{k}=0;{k}<{a}.length;{k}++){{const ${v}={a}[{k}];{b}}}")
                } else {
                    format!("{pre}for(const ${v} of {i}){{{b}}}")
                }
            }
            Stmt::While(c, body) => {
                let c = self.expr(c);
                let pre = self.drain();
                format!("{pre}while({c}){{{}}}", self.stmts(body))
            }
            Stmt::Return(e) => {
                let v = e.as_ref().map(|e| self.expr(e)).unwrap_or_default();
                match self.drain() {
                    n if n.is_empty() => format!("return {v};"),
                    n => format!("{{const _r={v};{n}return _r;}}"),
                }
            }
            Stmt::Break => "break;".into(),
            Stmt::Continue => "continue;".into(),
            // The operations in the block are one turn: kept if it reaches its end (or
            // returns), undone if anything in it fails.
            Stmt::Atomic(body, pos) => {
                self.pos = *pos;
                self.u("MD");
                if !self.server_mode {
                    self.u("SQ");
                    self.local_models = true;
                }
                let t = self.fresh();
                // (A run of a `newest` action that is called off is so after the block, not in it:
                // a turn that was taken is given back.)
                let newest = std::mem::replace(&mut self.newest, 0);
                let begin = self.wait(format!("MDB({})", self.atomic.clone().unwrap_or_default()));
                let outer = self.atomic.replace(t.clone());
                let b = self.stmts(body);
                self.atomic = outer;
                self.newest = newest;
                let after = match newest {
                    1 => ";this.c&&await NWN()",
                    2 => ";await NWK(this)",
                    _ => "",
                };
                format!("{{const {t}={begin};let {t}f=0;try{{{b}}}catch({t}e){{{t}f=1;throw {t}e}}finally{{await MDE({t},!{t}f){after}}}}}")
            }
        }
    }

    /// An event handler's body: an action's name, a call, or a `{…}` block.
    /// `payload` is what the event carries (a field's text, a checkbox's
    /// bool); it follows the captured arguments.
    pub fn handler(&mut self, e: &Expr, payload: Option<&str>, pos: Pos) -> String {
        let (w, p, c, a) = (self.write_ok, self.pure, self.can_await, self.awaited);
        (self.write_ok, self.pure, self.can_await, self.awaited) = (true, false, true, false);
        let o = std::mem::replace(&mut self.can_off, true);
        self.pos = pos;
        let is_func = |g: &Gen, c: &Expr| matches!(c, Expr::Id(n, _) if matches!(g.lookup(n), Some(K::Func)));
        let s = match e {
            // In a block, `it` is what the event hands over (unless the page has an `it` of its own).
            Expr::Block(ss) if payload.is_some() && self.lookup("it").is_none() && names_it(ss) => {
                self.push();
                self.bind("it", K::Param(true));
                let b = self.stmts(ss);
                self.pop();
                format!("const $it={};{b}", payload.unwrap_or(""))
            }
            Expr::Block(ss) => self.stmts(ss),
            Expr::Call(callee, args) => {
                let mut args = args.clone();
                if let (true, Some(p)) = (is_func(self, callee), payload) {
                    args.push(Expr::Raw(p.to_string()));
                }
                self.stmt(&Stmt::Expr(Expr::Call(callee.clone(), args), pos))
            }
            e if is_func(self, e) => format!("{}({});", self.expr(e), payload.unwrap_or("")),
            // A handler a component was given, if it was given one.
            Expr::Id(n, _) if matches!(self.lookup(n), Some(K::Prop)) => {
                format!("p.{n}?.()?.({});", payload.unwrap_or(""))
            }
            e => format!("({})({});", self.expr(e), payload.unwrap_or("")),
        };
        // A handler that waits runs on its own; what fails in it is logged.
        // (And `on failure`, where the page has one, hears it.)
        let s = if self.awaited {
            let tell = if self.hears && !self.server_mode {
                self.u("FH");
                ";FHT(x,\"task\")"
            } else {
                ""
            };
            format!("(async()=>{{try{{{s}}}catch(x){{console.error(x){tell}}}}})();")
        } else {
            s
        };
        (self.write_ok, self.pure, self.can_await, self.awaited) = (w, p, c, a);
        self.can_off = o;
        s
    }

    /// A `watch`: its statements run after the value changes. What it may
    /// write is kept, for `settle`.
    pub fn watch(&mut self, on: &Expr, body: &[Stmt], pos: Pos) -> String {
        self.pos = pos;
        self.u("WA");
        let read = self.body(on);
        let (watched, _) = self.bids(&self.srcs(on));
        self.cur = Summary::default();
        let b = self.handler(&Expr::Block(body.to_vec()), None, pos);
        let sum = std::mem::take(&mut self.cur);
        self.watches.push(Watch { pos, on: watched, sum });
        format!("WA(()=>{read},()=>{{{b}}});")
    }

    /// What writing code tells the build to carry: the runtime's parts, the batteries, and each
    /// other thing the page's start is written from (a worker pool, the models whose writes show
    /// at once, …). Held before a fn that is written only to be checked and thrown away, and put
    /// back after it: what that fn would have needed is not carried, and nothing the build writes
    /// calls it (a `MWS(…)` or a `WK(…)` with no part that makes it).
    fn kept(&self) -> Kept {
        Kept {
            used: self.used.clone(),
            batteries: self.batteries.clone(),
            flags: [
                self.off_used,
                self.auth,
                self.live,
                self.rtc,
                self.notes,
                self.rings,
                self.local_models,
                self.remote_models,
                self.chart_layouts,
                self.dress_said,
                self.icon_table,
                self.re_open,
                self.e3_access,
                self.build_asked,
            ],
            notify: self.notify.clone(),
            icons: self.icons.clone(),
            js_used: self.js.used.clone(),
            page_writes: self.page_writes.clone(),
            page_checks: self.page_checks.clone(),
            windowed: self.windowed.clone(),
            unbounded: self.unbounded.len(),
        }
    }

    fn keep(&mut self, k: Kept) {
        (self.used, self.batteries, self.notify, self.icons) = (k.used, k.batteries, k.notify, k.icons);
        (self.js.used, self.page_writes, self.page_checks, self.windowed) =
            (k.js_used, k.page_writes, k.page_checks, k.windowed);
        self.unbounded.truncate(k.unbounded);
        [
            self.off_used,
            self.auth,
            self.live,
            self.rtc,
            self.notes,
            self.rings,
            self.local_models,
            self.remote_models,
            self.chart_layouts,
            self.dress_said,
            self.icon_table,
            self.re_open,
            self.e3_access,
            self.build_asked,
        ] = k.flags;
    }

    /// Refuses `watch`es that could set each other off without end: one that
    /// writes what it watches, or a round of them. What an action writes is
    /// what it and the actions it calls write, and, where one writes into what
    /// it was handed, what its arguments may be part of.
    pub fn settle(&mut self) {
        let mut full: HashMap<Bid, (BTreeSet<Bid>, bool)> =
            self.sums.iter().map(|(k, s)| (k.clone(), (s.writes.clone(), s.param))).collect();
        let reach = |s: &Summary, full: &HashMap<Bid, (BTreeSet<Bid>, bool)>| {
            let (mut w, mut p) = (s.writes.clone(), s.param);
            for (g, on, handed) in &s.calls {
                if let Some((gw, gp)) = full.get(g) {
                    w.extend(gw.iter().cloned());
                    if *gp {
                        w.extend(on.iter().cloned());
                        p |= *handed;
                    }
                }
            }
            (w, p)
        };
        loop {
            let mut changed = false;
            for (k, s) in &self.sums {
                let now = reach(s, &full);
                if now != full[k] {
                    full.insert(k.clone(), now);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let writes: Vec<BTreeSet<Bid>> = self.watches.iter().map(|w| reach(&w.sum, &full).0).collect();
        let n = self.watches.len();
        // The state by which watch `i` sets off watch `j`.
        let hop = |i: usize, j: usize| writes[i].intersection(&self.watches[j].on).next().map(|b| b.0.clone());
        let mut errs = Vec::new();
        for i in 0..n {
            // The shortest way round from `i` back to itself, through later watches only
            // (so a round is reported once, at its first watch).
            let mut from: Vec<Option<usize>> = vec![None; n];
            let mut queue = std::collections::VecDeque::from([i]);
            let mut back = None;
            while let Some(a) = queue.pop_front() {
                if hop(a, i).is_some() {
                    back = Some(a);
                    break;
                }
                for b in i + 1..n {
                    if from[b].is_none() && hop(a, b).is_some() {
                        from[b] = Some(a);
                        queue.push_back(b);
                    }
                }
            }
            let Some(mut a) = back else { continue };
            let mut round = vec![a];
            while a != i {
                a = from[a].unwrap();
                round.push(a);
            }
            round.reverse();
            let line = |w: usize| self.watches[w].pos.0 % crate::parse::FILE_LINES;
            let msg = if round.len() == 1 {
                format!(
                    "this `watch` writes `{}`, which it watches: it would set itself off without end",
                    hop(i, i).unwrap()
                )
            } else {
                let mut m = String::from("this `watch`");
                for k in 0..round.len() {
                    let (a, b) = (round[k], round[(k + 1) % round.len()]);
                    let what = hop(a, b).unwrap();
                    if b == i {
                        m.push_str(&format!(
                            " writes `{what}`, which sets this one off again: they would never settle"
                        ));
                    } else {
                        m.push_str(&format!(" writes `{what}`, which sets off the `watch` on line {}, which", line(b)));
                    }
                }
                m
            };
            errs.push((self.watches[i].pos, msg));
        }
        for (pos, msg) in errs {
            let fix = "do that write in the action that makes the change, or watch something this does not write";
            self.err(pos, "H100", &msg, Some(fix));
        }
    }

    /// Whether a bound attribute's expression can be written back to.
    pub fn assignable(&self, e: &Expr) -> bool {
        let mut r = e;
        let mut depth = 0;
        while let Expr::Member(o, _, _) | Expr::Index(o, _) = r {
            // `a?.b` may be nothing at all: it cannot be written to.
            if matches!(r, Expr::Member(_, _, true)) {
                return false;
            }
            r = o;
            depth += 1;
        }
        match r {
            Expr::Id(n, _) => match self.lookup(n) {
                Some(K::State) => true,
                // A prop is written through the caller, when the caller gave
                // something that can be written (`Switch on=dark`).
                Some(K::Prop) => true,
                Some(K::Item(_) | K::Local(_) | K::Param(_) | K::MutParam | K::Derive(_)) => depth > 0,
                _ => false,
            },
            _ => false,
        }
    }

    // ---- declarations ----

    /// A derive written out whole, on the back end: the value itself, read as a derive is.
    pub fn constant(&mut self, name: &str, expr: &Expr, out: &mut String) {
        let v = self.expr(expr);
        out.push_str(&format!("const ${name}={{v:{v}}};"));
        self.bind(name, K::Derive(Vec::new()));
    }

    /// Computes interprocedural state-flow taint for top-level `fn` parameters: a parameter
    /// `(name, i)` is tainted iff a non-plain `state` or component `prop` can flow into it
    /// (directly, through derives/locals/calls, or when the fn is passed as a callback value).
    /// This keeps H030 consistent across entry points regardless of unrelated `state` declarations.
    pub fn compute_param_taint(&mut self, items: &[Item], view: &[Node]) {
        let mut non_plain: HashSet<String> = HashSet::new();
        let mut has_any_state = false;
        let mut top_fns: HashMap<String, (Vec<String>, Vec<bool>, Vec<Stmt>, bool)> = HashMap::new();
        for it in items {
            match it {
                Item::State { name, pos, .. } if !self.plain.contains(pos) => {
                    non_plain.insert(name.clone());
                    has_any_state = true;
                }
                Item::Component { body, .. } => {
                    if body.items.iter().any(|c| matches!(c, Item::State { pos, .. } if !self.plain.contains(pos))) {
                        has_any_state = true;
                    }
                }
                Item::Func { name, params, muts, body, pure, .. } => {
                    top_fns.insert(name.clone(), (params.clone(), muts.clone(), body.clone(), *pure));
                }
                _ => {}
            }
        }
        if !has_any_state {
            return;
        }
        fn expr_tainted(e: &Expr, tv: &HashSet<String>, in_fn: bool) -> bool {
            match e {
                Expr::Id(n, _) => tv.contains(n),
                Expr::Member(o, _, _)
                | Expr::Index(o, _)
                | Expr::Unary(_, o)
                | Expr::Spread(o)
                | Expr::Typed(o, _)
                | Expr::Try(o) => expr_tainted(o, tv, in_fn),
                Expr::Bin(_, a, b) | Expr::Cond(_, a, b) | Expr::Else(a, b) => {
                    expr_tainted(a, tv, in_fn) || expr_tainted(b, tv, in_fn)
                }
                Expr::Array(xs) => xs.iter().any(|x| expr_tainted(x, tv, in_fn)),
                Expr::Object(fs) => fs.iter().any(|(_, x)| expr_tainted(x, tv, in_fn)),
                Expr::Lambda(_, _, _, b) => expr_tainted(b, tv, in_fn),
                Expr::Call(c, args) => {
                    if !in_fn {
                        expr_tainted(c, tv, in_fn) || args.iter().any(|a| expr_tainted(a, tv, in_fn))
                    } else if let Expr::Member(o, m, _) = &**c {
                        matches!(m.as_str(), "find" | "filter" | "at" | "slice" | "concat" | "values" | "entries")
                            && expr_tainted(o, tv, in_fn)
                    } else {
                        false
                    }
                }
                _ => false,
            }
        }
        fn scan_expr(
            e: &Expr,
            tv: &HashSet<String>,
            in_fn: bool,
            top_fns: &HashMap<String, (Vec<String>, Vec<bool>, Vec<Stmt>, bool)>,
            tainted: &mut HashSet<(String, usize)>,
        ) {
            match e {
                Expr::Call(c, args) => {
                    if let Expr::Id(f, _) = &**c {
                        if let Some((_, muts, _, _)) = top_fns.get(f) {
                            for (i, a) in args.iter().enumerate() {
                                if !muts.get(i).copied().unwrap_or(false) && expr_tainted(a, tv, in_fn) {
                                    tainted.insert((f.clone(), i));
                                }
                            }
                            for a in args {
                                scan_expr(a, tv, in_fn, top_fns, tainted);
                            }
                            return;
                        }
                    }
                    scan_expr(c, tv, in_fn, top_fns, tainted);
                    for a in args {
                        scan_expr(a, tv, in_fn, top_fns, tainted);
                    }
                }
                Expr::Id(n, _) => {
                    // First-class fn value reference: conservatively taint all non-`mut` params.
                    if let Some((ps, muts, _, true)) = top_fns.get(n) {
                        for i in 0..ps.len() {
                            if !muts.get(i).copied().unwrap_or(false) {
                                tainted.insert((n.clone(), i));
                            }
                        }
                    }
                }
                Expr::Member(o, _, _) | Expr::Unary(_, o) | Expr::Spread(o) | Expr::Typed(o, _) | Expr::Try(o) => {
                    scan_expr(o, tv, in_fn, top_fns, tainted)
                }
                Expr::Index(o, i) | Expr::Bin(_, o, i) | Expr::Else(o, i) => {
                    scan_expr(o, tv, in_fn, top_fns, tainted);
                    scan_expr(i, tv, in_fn, top_fns, tainted);
                }
                Expr::Cond(c, a, b) => {
                    scan_expr(c, tv, in_fn, top_fns, tainted);
                    scan_expr(a, tv, in_fn, top_fns, tainted);
                    scan_expr(b, tv, in_fn, top_fns, tainted);
                }
                Expr::Array(xs) => {
                    for x in xs {
                        scan_expr(x, tv, in_fn, top_fns, tainted);
                    }
                }
                Expr::Object(fs) => {
                    for (_, x) in fs {
                        scan_expr(x, tv, in_fn, top_fns, tainted);
                    }
                }
                Expr::Tpl(parts) => {
                    for p in parts {
                        if let crate::ast::TplE::Code(x) = p {
                            scan_expr(x, tv, in_fn, top_fns, tainted);
                        }
                    }
                }
                Expr::Lambda(ps, _, _, b) => {
                    let mut inner = tv.clone();
                    for p in ps {
                        inner.remove(p);
                    }
                    scan_expr(b, &inner, in_fn, top_fns, tainted);
                }
                Expr::Block(ss) => {
                    let mut inner = tv.clone();
                    scan_stmts(ss, &mut inner, in_fn, top_fns, tainted);
                }
                _ => {}
            }
        }
        fn scan_stmts(
            ss: &[Stmt],
            tv: &mut HashSet<String>,
            in_fn: bool,
            top_fns: &HashMap<String, (Vec<String>, Vec<bool>, Vec<Stmt>, bool)>,
            tainted: &mut HashSet<(String, usize)>,
        ) {
            for s in ss {
                match s {
                    Stmt::Let(n, e, _) => {
                        scan_expr(e, tv, in_fn, top_fns, tainted);
                        if expr_tainted(e, tv, in_fn) {
                            tv.insert(n.clone());
                        } else {
                            tv.remove(n);
                        }
                    }
                    Stmt::Assign(a, _, b, _) => {
                        scan_expr(a, tv, in_fn, top_fns, tainted);
                        scan_expr(b, tv, in_fn, top_fns, tainted);
                        if let Expr::Id(n, _) = a {
                            if expr_tainted(b, tv, in_fn) {
                                tv.insert(n.clone());
                            }
                        }
                    }
                    Stmt::Expr(e, _) | Stmt::Return(Some(e)) => scan_expr(e, tv, in_fn, top_fns, tainted),
                    Stmt::If(c, t, e) => {
                        scan_expr(c, tv, in_fn, top_fns, tainted);
                        let mut tv_t = tv.clone();
                        scan_stmts(t, &mut tv_t, in_fn, top_fns, tainted);
                        if let Some(e) = e {
                            let mut tv_e = tv.clone();
                            scan_stmts(e, &mut tv_e, in_fn, top_fns, tainted);
                        }
                    }
                    Stmt::For(v, it, b, _) => {
                        scan_expr(it, tv, in_fn, top_fns, tainted);
                        let mut tv_b = tv.clone();
                        if expr_tainted(it, tv, in_fn) {
                            tv_b.insert(v.clone());
                        } else {
                            tv_b.remove(v);
                        }
                        scan_stmts(b, &mut tv_b, in_fn, top_fns, tainted);
                    }
                    Stmt::While(c, b) => {
                        scan_expr(c, tv, in_fn, top_fns, tainted);
                        let mut tv_b = tv.clone();
                        scan_stmts(b, &mut tv_b, in_fn, top_fns, tainted);
                    }
                    Stmt::Atomic(b, _) => scan_stmts(b, tv, in_fn, top_fns, tainted),
                    _ => {}
                }
            }
        }
        fn scan_nodes(
            ns: &[Node],
            tv: &HashSet<String>,
            top_fns: &HashMap<String, (Vec<String>, Vec<bool>, Vec<Stmt>, bool)>,
            tainted: &mut HashSet<(String, usize)>,
        ) {
            let mut cur = tv.clone();
            for n in ns {
                match n {
                    Node::El(el) => {
                        if let Some(t) = &el.text {
                            scan_expr(t, &cur, false, top_fns, tainted);
                        }
                        for a in el.attrs.iter().chain(el.pseudo.iter().flat_map(|p| p.1.iter())) {
                            scan_expr(&a.val, &cur, false, top_fns, tainted);
                        }
                        scan_nodes(&el.children, &cur, top_fns, tainted);
                    }
                    Node::Task(ss, _) => {
                        let mut inner = cur.clone();
                        scan_stmts(ss, &mut inner, false, top_fns, tainted);
                    }
                    Node::Timer { ms, body, .. } | Node::Watch { on: ms, body, .. } => {
                        scan_expr(ms, &cur, false, top_fns, tainted);
                        let mut inner = cur.clone();
                        scan_stmts(body, &mut inner, false, top_fns, tainted);
                    }
                    Node::Shortcut { act, .. } => scan_expr(act, &cur, false, top_fns, tainted),
                    Node::Let(name, e, _) => {
                        scan_expr(e, &cur, false, top_fns, tainted);
                        if expr_tainted(e, &cur, false) {
                            cur.insert(name.clone());
                        } else {
                            cur.remove(name);
                        }
                    }
                    Node::Route { body, .. } => scan_nodes(body, &cur, top_fns, tainted),
                    Node::If(c, a, b, _) => {
                        scan_expr(c, &cur, false, top_fns, tainted);
                        scan_nodes(a, &cur, top_fns, tainted);
                        scan_nodes(b, &cur, top_fns, tainted);
                    }
                    Node::For { var, iter, key, virt, body, .. } => {
                        scan_expr(iter, &cur, false, top_fns, tainted);
                        let mut inner = cur.clone();
                        if expr_tainted(iter, &cur, false) {
                            inner.insert(var.clone());
                        } else {
                            inner.remove(var);
                        }
                        if let Some(k) = key {
                            scan_expr(k, &inner, false, top_fns, tainted);
                        }
                        for e in virt.iter().flat_map(|v| v.size.iter().chain(&v.sticky)) {
                            scan_expr(e, &inner, false, top_fns, tainted);
                        }
                        scan_nodes(body, &inner, top_fns, tainted);
                    }
                    Node::Start(_) => {}
                }
            }
        }
        // Propagate top-level derives to fixed point.
        let mut root_tv = non_plain;
        loop {
            let before = root_tv.len();
            for it in items {
                if let Item::Derive { name, expr, .. } = it {
                    if expr_tainted(expr, &root_tv, false) {
                        root_tv.insert(name.clone());
                    }
                }
            }
            if root_tv.len() == before {
                break;
            }
        }
        let mut tainted: HashSet<(String, usize)> = HashSet::new();
        // Seed from top-level derives, resources, actions, components, and view.
        for it in items {
            match it {
                Item::State { init: e, .. } | Item::Derive { expr: e, .. } | Item::Resource { expr: e, .. } => {
                    scan_expr(e, &root_tv, false, &top_fns, &mut tainted);
                }
                Item::Func { params, body, pure: false, .. } => {
                    let mut tv = root_tv.clone();
                    for p in params {
                        tv.remove(p);
                    }
                    scan_stmts(body, &mut tv, false, &top_fns, &mut tainted);
                }
                Item::Component { params, body, .. } => {
                    let mut ctv = root_tv.clone();
                    for p in params {
                        ctv.insert(p.clone());
                    }
                    for cit in &body.items {
                        if let Item::State { name, pos, .. } = cit {
                            if !self.plain.contains(pos) {
                                ctv.insert(name.clone());
                            } else {
                                ctv.remove(name);
                            }
                        }
                    }
                    loop {
                        let before = ctv.len();
                        for cit in &body.items {
                            if let Item::Derive { name, expr, .. } = cit {
                                if expr_tainted(expr, &ctv, false) {
                                    ctv.insert(name.clone());
                                }
                            }
                        }
                        if ctv.len() == before {
                            break;
                        }
                    }
                    for cit in &body.items {
                        match cit {
                            Item::State { init: e, .. }
                            | Item::Derive { expr: e, .. }
                            | Item::Resource { expr: e, .. } => {
                                scan_expr(e, &ctv, false, &top_fns, &mut tainted);
                            }
                            Item::Func { body, pure, .. } => {
                                let mut tv = ctv.clone();
                                scan_stmts(body, &mut tv, *pure, &top_fns, &mut tainted);
                            }
                            _ => {}
                        }
                    }
                    scan_nodes(&body.view, &ctv, &top_fns, &mut tainted);
                }
                _ => {}
            }
        }
        scan_nodes(view, &root_tv, &top_fns, &mut tainted);
        // Fixed-point propagation through pure top-level fns.
        loop {
            let before = tainted.len();
            for (fname, (params, muts, body, pure)) in &top_fns {
                if !*pure {
                    continue;
                }
                let mut tv = root_tv.clone();
                for (i, p) in params.iter().enumerate() {
                    if !muts.get(i).copied().unwrap_or(false) && tainted.contains(&(fname.clone(), i)) {
                        tv.insert(p.clone());
                    } else {
                        tv.remove(p);
                    }
                }
                scan_stmts(body, &mut tv, true, &top_fns, &mut tainted);
            }
            if tainted.len() == before {
                break;
            }
        }
        self.tainted_params = tainted;
    }

    pub fn items(&mut self, items: &[Item], out: &mut String) {
        for it in items {
            let (name, k, pos) = match it {
                Item::State { name, pos, .. } => (name, K::State, *pos),
                Item::Func { name, muts, pos, .. } => {
                    if muts.iter().any(|&m| m) {
                        self.fn_muts.insert(name.clone(), muts.clone());
                    }
                    (name, K::Func, *pos)
                }
                Item::Component { name, params, pos, .. } => (name, K::Comp(params.clone()), *pos),
                Item::Derive { name, pos, .. } | Item::Resource { name, pos, .. } => {
                    if self.scopes.last().unwrap().contains_key(name) {
                        self.err(*pos, "H022", &format!("`{name}` is declared twice"), None);
                    }
                    continue;
                }
                _ => continue,
            };
            if self.scopes.last().unwrap().contains_key(name) {
                self.err(pos, "H022", &format!("`{name}` is declared twice"), None);
            }
            let at = (self.scopes.len() - 1, name.clone());
            if matches!(k, K::State) && self.plain.contains(&pos) {
                self.plain_here.insert(at);
            } else {
                self.plain_here.remove(&at);
            }
            if let Item::Component { body, .. } = it {
                if crate::ast::writes_in_place(body) {
                    self.writers.insert(name.clone());
                }
            }
            self.bind(name, k);
        }
        // (And one that hands what it was handed to such a component is one too.)
        loop {
            let more: Vec<String> = items
                .iter()
                .filter_map(|it| match it {
                    Item::Component { name, body, .. }
                        if !self.writers.contains(name) && crate::ast::draws(body, &self.writers) =>
                    {
                        Some(name.clone())
                    }
                    _ => None,
                })
                .collect();
            if more.is_empty() {
                break;
            }
            self.writers.extend(more);
        }
        for it in items {
            if let Item::State { name, init, persist, pos, .. } = it {
                self.pos = *pos;
                out.push_str(&crate::srcmap::at(*pos));
                self.u("core");
                let v = self.read(init);
                if *persist {
                    self.u("PG");
                    self.u("PW");
                    let k = json_str(name);
                    out.push_str(&format!("const ${name}=S(PG({k},{v}));E(()=>{{PW({k},${name}.v)}});"));
                } else {
                    out.push_str(&format!("const ${name}=S({v});"));
                }
                if self.locals.contains(name) {
                    out.push_str(&format!("const ${name}$=${name};"));
                }
            }
        }
        for it in items {
            if let Item::Derive { name, expr, pos } = it {
                self.pos = *pos;
                out.push_str(&crate::srcmap::at(*pos));
                let d = self.derive_part();
                let v = self.read(expr);
                // (A record on its own would be read as a block.)
                let v = if v.starts_with('{') { format!("({v})") } else { v };
                let srcs = self.srcs(expr);
                out.push_str(&format!("const ${name}={d}(()=>{v});"));
                self.bind(name, K::Derive(srcs));
            }
            if let Item::Resource { name, expr, pos, live: true, .. } = it {
                // A value the back end keeps current: the call's name and arguments are sent, and sent again when they change.
                self.pos = *pos;
                out.push_str(&crate::srcmap::at(*pos));
                let (main, fallback) = match expr {
                    Expr::Else(a, b) => (&**a, Some(&**b)),
                    e => (e, None),
                };
                let call = match main {
                    Expr::Call(c, args) => match &**c {
                        Expr::Id(n, _) if self.server_fns.contains(n) => Some((n.clone(), args)),
                        // A read of a model kept on the back end: every one of them can be kept current.
                        Expr::Member(recv, op, _) => match self.model_recv(recv) {
                            Some((g, false)) if crate::model::READS.contains(&op.as_str()) => {
                                if self.schema.get(&g).is_some_and(|m| m.local) {
                                    let msg = format!("`{g}` is a `local model`: it needs no `live`");
                                    let fix = format!("`resource {name} = {g}.{op}(…)` runs again when the page writes a row it could find");
                                    self.err(*pos, "H113", &msg, Some(&fix));
                                    continue;
                                }
                                self.remote_models = true;
                                // (Kept by its rows: what a write changed is sent, and put in the value held.)
                                self.u("LVR");
                                // (A list with no bound is sent whole when the page first asks: said by `--perf`.)
                                let bounded = match args.get(1) {
                                    None => false,
                                    Some(Expr::Object(fs)) => {
                                        fs.iter().any(|(k, _)| k == "limit" || k == "last" || k == "window")
                                    }
                                    Some(_) => true,
                                };
                                if op == "find" && !bounded {
                                    self.unbounded.push((
                                        *pos,
                                        format!("`{name}` keeps `{g}.find(…)` with no `limit` or `last`"),
                                    ));
                                }
                                Some((format!("{g}.{op}"), args))
                            }
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                };
                let Some((n, args)) = call else {
                    self.err(*pos, "H096", "a `live` value is a call to a `server live fn`, or a read of a model", Some("`live msgs: Message[] = Message.find({room: id}) else []`, or `live msgs: Message[] = messages(room) else []`, with `server live fn messages(room: string): Message[]`"));
                    continue;
                };
                self.u("LV");
                let is_native_live = self.native_fns.contains(&n);
                if is_native_live {
                    self.native_live = true;
                } else {
                    self.live = true;
                }
                // (A model's `find` that says `window`: kept a window at a time, runtime/page/window.mote.)
                let windowed = n.ends_with(".find")
                    && matches!(args.get(1), Some(Expr::Object(fs)) if fs.iter().any(|(k, _)| k == "window"));
                let maker = if windowed {
                    self.u("WV");
                    self.windowed.insert(name.clone());
                    "WV"
                } else {
                    "LV"
                };
                let a: Vec<String> = args.iter().map(|x| self.read(x)).collect();
                let f = fallback.map(|b| format!("()=>{}", self.body(b))).unwrap_or("0".into());
                let nat = if !windowed && self.native_fns.contains(&n) { ",1" } else { "" };
                let lv = format!(
                    "{maker}(()=>[{}{}{}],{f}{nat})",
                    json_str(&n),
                    if a.is_empty() { "" } else { "," },
                    a.join(",")
                );
                // (In a program with a `try`, one with no `else` throws its failure where a `try` reads it.)
                let lv = if self.tries && fallback.is_none() {
                    self.u("TRV");
                    self.u("FH");
                    format!("TRV({lv},{})", json_str(&n))
                } else {
                    lv
                };
                out.push_str(&format!("const ${name}={lv};"));
                self.bind(name, K::Derive(Vec::new()));
                continue;
            }
            if let Item::Resource { name, expr, pos, .. } = it {
                self.pos = *pos;
                out.push_str(&crate::srcmap::at(*pos));
                self.u("RC");
                let (main, fallback) = match expr {
                    Expr::Else(a, b) => (&**a, Some(&**b)),
                    e => (e, None),
                };
                let (c, a) = (self.can_await, self.awaited);
                (self.can_await, self.awaited) = (true, false);
                let o = std::mem::replace(&mut self.can_off, true);
                self.tok = true;
                let m = self.expr(main);
                self.tok = false;
                self.can_off = o;
                (self.can_await, self.awaited) = (c, a);
                let f = fallback.map(|b| format!("()=>{}", self.body(b))).unwrap_or("0".into());
                let rc = format!("RC(async function(){{return {m}}},{f})");
                let rc = if self.tries && fallback.is_none() {
                    self.u("TRV");
                    format!("TRV({rc})")
                } else {
                    rc
                };
                out.push_str(&format!("const ${name}={rc};"));
                self.bind(name, K::Derive(Vec::new()));
            }
        }
        let skip_owned = !self.server_mode && self.scopes.len() == 1 && !self.split_plan.is_empty();
        self.emit_fns_and_comps(items, skip_owned, out);
    }

    pub fn emit_fns_and_comps(&mut self, items: &[Item], skip_owned: bool, out: &mut String) {
        for it in items {
            if skip_owned {
                match it {
                    Item::Func { name, .. } | Item::Component { name, .. }
                        if self.split_plan.owned_by.contains_key(name) =>
                    {
                        continue;
                    }
                    _ => {}
                }
            }
            // A plain fn nothing reaches yet is in no page and no back end. It is written here all
            // the same, and thrown away: for what that finds wrong with it (a name there is none of,
            // a write in a fn), but not that it does what only the back end can.
            let unreached = match it {
                Item::Func { name, thread, .. } => {
                    !self.server_mode && *thread < 3 && self.scopes.len() == 1 && self.limbo.contains(name)
                }
                _ => false,
            };
            let before = unreached.then(|| (out.len(), self.errs.len(), self.kept()));
            // (A `job fn`'s name, and a `test`: emit/c3.rs.)
            if self.c3_item(it, out) {
                continue;
            }
            self.unreached = unreached;
            if let Item::Func { pos, .. } | Item::Component { pos, .. } = it {
                out.push_str(&crate::srcmap::at(*pos));
            }
            match it {
                // What runs on the back end is not written into the page.
                Item::Func { name, thread, .. }
                    if !self.server_mode && !unreached && (*thread >= 3 || self.server_only.contains(name)) => {}
                Item::Func { name, .. } if self.server_mode && !self.server_needs.contains(name) => {}
                // A fn of an `extern js` file: its export, loaded once and called; what it gives is checked (js.rs).
                Item::Func { name, params, body, .. } if crate::js::of(body).is_some() => {
                    let x = crate::js::of(body).unwrap();
                    let load = self.js.load.get(x.at).cloned().unwrap_or_else(|| "import(\"\")".into());
                    self.js.used.insert(x.at.to_string());
                    self.u("XJ");
                    if !self.server_mode {
                        self.u("XJB");
                    }
                    let ty = self.js_rets.get(name).cloned().unwrap_or("\"j\"".into());
                    let shown = std::path::Path::new(x.file)
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    out.push_str(&crate::js::stub(name, params, &shown, &load, &ty));
                }
                // A call another back end answers: the runtime sends it, signed, and checks what comes back.
                Item::Func { name, params, body, thread: 10, requires, pos, .. } => {
                    self.pos = *pos;
                    let part = |body: &[Stmt], which: &str| {
                        body.iter().find_map(|s| match s {
                            Stmt::Let(n, Expr::Typed(e, _), _) if n == which => Some((**e).clone()),
                            _ => None,
                        })
                    };
                    let (c, a) = (self.can_await, self.awaited);
                    (self.can_await, self.awaited) = (true, false);
                    self.push();
                    for p in params {
                        self.bind(p, K::Param(false));
                    }
                    let at = part(body, "at$");
                    // (An address that is one of its parameters is the caller's to give, and is not sent.)
                    let given = match &at {
                        Some(Expr::Id(n, _)) if params.contains(n) => Some(n.clone()),
                        _ => None,
                    };
                    let at = at.map(|e| self.expr(&e)).unwrap_or("\"\"".into());
                    let ms = part(body, "timeout$").map(|e| self.expr(&e)).unwrap_or("0".into());
                    self.pop();
                    (self.can_await, self.awaited) = (c, a);
                    self.u("PEER");
                    let ps: Vec<String> = params.iter().map(|p| format!("${p}")).collect();
                    let sent: Vec<String> =
                        params.iter().filter(|p| Some(*p) != given.as_ref()).map(|p| format!("${p}")).collect();
                    let ret = self.extern_rets.get(name).cloned().unwrap_or("\"j\"".into());
                    out.push_str(&format!(
                        "async function ${name}({}){{return PEER({},{at},[{}],{ret},{ms},{})}}",
                        ps.join(","),
                        json_str(name),
                        sent.join(","),
                        u8::from(requires.is_some())
                    ));
                }
                // The program's own push handler runs in the service worker, not in the page: it is
                // written into a file of its own (`push.js`, sw.rs), and the page carries none of it.
                Item::Func { name, .. } if name.starts_with("on$push$received$") && !self.sw => {}
                Item::Func { name, params, muts, body, pure, pos, thread, newest, .. } => {
                    self.pos = *pos;
                    let (w, p, c, a) = (self.write_ok, self.pure, self.can_await, self.awaited);
                    (self.write_ok, self.pure, self.can_await, self.awaited) = (!*pure, *pure, true, false);
                    let o = std::mem::replace(&mut self.can_off, !*pure);
                    self.newest = match (*newest, *pure) {
                        _ if self.server_mode || !self.any_newest => 0,
                        (true, _) => 1,
                        (_, true) => 2,
                        _ => 0,
                    };
                    self.tok = *pure || self.newest == 1;
                    // (A fn the workers are sent is the same text there, where no run of an action
                    // is: what it waits for, a `crypto` call, is waited for plainly.)
                    if self.worker_fns.contains(name) {
                        (self.newest, self.tok) = (0, false);
                    }
                    let me = self.bid(name, |k| matches!(k, K::Func));
                    self.cur = Summary::default();
                    self.push();
                    for (i, p) in params.iter().enumerate() {
                        let k = if muts.get(i).copied().unwrap_or(false) {
                            K::MutParam
                        } else if self.scopes.len() == 2 {
                            K::Param(self.tainted_params.contains(&(name.clone(), i)))
                        } else {
                            K::Param(!self.all_states().is_empty())
                        };
                        self.bind(p, k);
                    }
                    // (Inside its own body an action's name is itself: what a write that is refused
                    // later is handed, to keep the failure on.)
                    let outer = (self.cur_action.take(), self.in_fn);
                    if !*pure && !self.server_mode {
                        self.cur_action = Some(name.clone());
                    }
                    self.in_fn = *pure;
                    self.c3_body(*thread, true);
                    let mut b = self.stmts(body);
                    // (What it assumed is taken back, last first, if it fails: ASU.)
                    if b.contains("U$.push(") && self.cur_action.is_some() {
                        b = format!("const U$=[];try{{{b}}}catch(x$){{ASU(U$);throw x$}}finally{{ASD(U$)}}");
                    }
                    self.c3_body(*thread, false);
                    (self.cur_action, self.in_fn) = outer;
                    self.pop();
                    if let Some(me) = me {
                        self.sums.insert(me, std::mem::take(&mut self.cur));
                    }
                    let waits = self.awaited;
                    self.newest = 0;
                    self.tok = false;
                    if *newest && !waits && !self.server_mode {
                        let msg = format!("`{name}` waits for nothing: a run of it is over before the next can begin, and `newest` has nothing to call off");
                        let fix = "drop the word; or, where the work is heavy, do it in a fn that runs in a worker (`off fn`), which the action waits for";
                        self.err(*pos, "H190", &msg, Some(fix));
                    }
                    self.can_off = o;
                    (self.write_ok, self.pure, self.can_await, self.awaited) = (w, p, c, a);
                    let ps: Vec<String> = params.iter().map(|p| format!("${p}")).collect();
                    let ps = ps.join(",");
                    // (An action that can fail without waiting keeps its failure too: `fail("…")?` stops it there.)
                    let mut fails = false;
                    walk_stmts(body, &mut |e| fails |= matches!(e, Expr::Try(_)));
                    // (With usage on, an action's run says so: emit/usage.rs.)
                    let told = |g: &mut Gen, kept: bool, run: String| {
                        if *pure {
                            None
                        } else {
                            g.usage_action(name, kept, &run)
                        }
                    };
                    out.push_str(&match (waits, *pure) {
                        (false, false) if fails && !self.server_mode => {
                            self.u("AC");
                            let run = format!("ACS(${name},()=>{{{b}}})");
                            let run = told(self, true, format!("()=>{run}")).unwrap_or(format!("return {run}"));
                            format!("function ${name}({ps}){{{run}}}")
                        }
                        (false, _) => {
                            let run = told(self, false, format!("()=>{{{b}}}")).unwrap_or(b.clone());
                            // (A fn that says `wasm` goes into the module as soon as it is there: `wasm.rs`.)
                            let wasm = if *pure { crate::wasm::entry_js(name, params) } else { String::new() };
                            format!("function ${name}({ps}){{{wasm}{run}}}")
                        }
                        (true, true) => format!("async function ${name}({ps}){{{b}}}"),
                        // One that says `newest` runs once at a time: a later run calls this one off.
                        (true, false) if *newest && !self.server_mode => {
                            self.u("NW");
                            let run = format!("NW(${name},async function(){{{b}}})");
                            let run = told(self, true, format!("()=>{run}")).unwrap_or(format!("return {run}"));
                            format!("function ${name}({ps}){{{run}}}")
                        }
                        // An action that waits keeps `pending` and `failure` for the page.
                        (true, false) => {
                            self.u("AC");
                            let run = format!("AC(${name},async()=>{{{b}}})");
                            let run = told(self, true, format!("()=>{run}")).unwrap_or(format!("return {run}"));
                            format!("function ${name}({ps}){{{run}}}")
                        }
                    });
                    if name.starts_with("on$rtc$message$") {
                        // What a peer in a call sent: heard from the call, not from the back end.
                        self.u("RTC");
                        self.rtc = true;
                        out.push_str(&format!("RTCH(${name});"));
                    } else if name.starts_with("on$rtc$answer$") {
                        // Answer pressed on a ring's notification: heard from the service worker.
                        self.u("RTCA");
                        out.push_str(&format!("RTCA(${name});"));
                    } else if name.starts_with("on$app$update$") {
                        // A newer build waits (or the worker that keeps the build was changed): heard from the service worker.
                        self.u("APU");
                        out.push_str(&format!("APU(${name});"));
                    } else if name.starts_with("on$push$received$") {
                        // (Heard by the service worker, which calls it by its name: sw.rs.)
                    } else if name.starts_with("on$app$handed$") {
                        // A share, a link or files given to the app from outside: heard as the page opens.
                        self.u("APH");
                        out.push_str(&format!("APH(${name});"));
                    } else if name.starts_with("on$notify$opened$") {
                        // A notification pressed: heard from the service worker (which `NT` has the build carry).
                        self.u("NT");
                        self.u("NTO");
                        out.push_str(&format!("NTO(${name});"));
                    } else if name.starts_with("on$failure$") {
                        // The page's last resort: every failure nothing else heard.
                        self.u("FH");
                        out.push_str(&format!("FH(${name});"));
                    } else if let Some(ev) = name.strip_prefix("on$") {
                        self.u("LV");
                        self.on_events = true;
                        if ev == "notified" {
                            // (A note sent to some devices only is heard by the pages of those.)
                            self.live = true;
                            self.u("NTK");
                            out.push_str(&format!("ON({},NTH(${name}));", json_str(ev)));
                        } else {
                            out.push_str(&format!("ON({},${name});", json_str(ev)));
                        }
                    }
                }
                Item::Component { name, params, body, pos, .. } => {
                    let built_in = self.kit != 0 && pos.0 / crate::parse::FILE_LINES == self.kit;
                    let wall = self.wall;
                    let was_kit = std::mem::replace(&mut self.in_kit, built_in);
                    if built_in {
                        self.wall = self.scopes.len();
                    }
                    self.push();
                    for p in params {
                        self.bind(p, K::Prop);
                    }
                    let mut s = String::new();
                    let mut lets = HashSet::new();
                    crate::view::markup_lets(&body.view, &mut lets);
                    let outer = std::mem::replace(&mut self.markup_lets, lets);
                    let was = std::mem::replace(&mut self.in_decls_of_comp, true);
                    let waiting = if built_in { &self.kit_async } else { &self.async_fns };
                    self.own_fns.push(waiting.own.get(pos).cloned().unwrap_or_default());
                    self.items(&body.items, &mut s);
                    self.u("F");
                    s.push_str("const f=F();");
                    self.in_comp += 1;
                    self.nodes(&body.view, "f", &mut s);
                    self.in_comp -= 1;
                    self.own_fns.pop();
                    self.markup_lets = outer;
                    self.in_decls_of_comp = was;
                    self.pop();
                    self.wall = wall;
                    self.in_kit = was_kit;
                    // `p.$` puts on the first element what the caller wrote that is not a prop. A first
                    // element that is a form taking no room (`form display=contents`, around a button
                    // so that it closes a dialog) has no place to be pressed or found at: there it is
                    // the first element inside it.
                    let mut inner = String::new();
                    let mut at = body.view.iter().find_map(|n| if let Node::El(el) = n { Some(el) } else { None });
                    while let Some(el) = at {
                        let boxless = el.tag == "form" && el.attrs.iter().any(|a| {
                            a.name == "display"
                                && matches!(&a.val, Expr::Id(v, _) | Expr::Bare(v) | Expr::Str(v) if v == "contents")
                        });
                        if !boxless {
                            break;
                        }
                        inner.push_str("?.firstElementChild");
                        at = el.children.iter().find_map(|n| if let Node::El(el) = n { Some(el) } else { None });
                    }
                    let first = if inner.is_empty() {
                        "f.firstElementChild".to_string()
                    } else {
                        format!("(f.firstElementChild{inner}??f.firstElementChild)")
                    };
                    out.push_str(&format!("function ${name}(p){{{s}p.$&&f.firstElementChild&&p.$({first});return f}}"));
                }
                _ => {}
            }
            self.unreached = false;
            if let Some((len, errs, kept)) = before {
                out.truncate(len);
                self.keep(kept);
                let mut found = self.errs.split_off(errs);
                // (What only the back end may do: H092; `emit`, `emitTo`, `changed`: H095; `atomic`
                // over models the back end keeps: H114. Right there, and so right for now.)
                found.retain(|d| !matches!(d.id, "H092" | "H122" | "H095" | "H114"));
                self.errs.append(&mut found);
            }
        }
    }
}

/// Whether a handler block says `it`.
fn names_it(ss: &[Stmt]) -> bool {
    let mut found = false;
    walk_stmts(ss, &mut |e| found |= matches!(e, Expr::Id(n, _) if n == "it"));
    found
}

/// The fns and actions a component declares: whether each waits, and whether it is an action.
type Own = HashMap<String, (bool, bool)>;

/// The actions and fns that wait (`find_async`): those outside components, by name, and each
/// component's own, by where the component is written. A name is the component's own if it
/// declares one: what another component calls by that name says nothing of it.
#[derive(Clone, Default)]
pub struct Waiting {
    pub top: HashSet<String>,
    pub own: HashMap<Pos, Own>,
}

/// Whether an action of the program says `newest`.
pub fn any_newest(body: &Body) -> bool {
    body.items.iter().any(|it| match it {
        Item::Func { newest, .. } => *newest,
        Item::Component { body, .. } => any_newest(body),
        _ => false,
    })
}

/// The names of the program's actions, outside components.
pub fn find_actions(body: &Body, out: &mut HashSet<String>) {
    out.extend(body.items.iter().filter_map(|it| match it {
        Item::Func { name, pure: false, .. } => Some(name.clone()),
        _ => None,
    }));
}

/// The actions and fns that wait: those that call `net`, `db` or `fs`, an
/// action that calls a fn `off` the main thread, and those that call one of
/// those, to a fixed point.
///
/// `kit`: which source the kit is (0: none); `of_kit`: whether to answer for the kit's
/// components or for the program's own. The two never see each other's names.
pub fn find_async(body: &Body, off: &HashSet<String>, waits: &crate::types::Waits, kit: u32, of_kit: bool) -> Waiting {
    // (A log's or a fact's operation waits too: `stream.rs`.)
    let models: HashSet<&String> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Model(m) | Item::Stream(m, _) => Some(&m.name),
            _ => None,
        })
        .collect();
    // `Model.find(…)`, `Model.as(me).find(…)`: an operation of a model waits.
    let of_model = |r: &Expr, locals: &HashSet<String>| match r {
        Expr::Id(ns, _) => models.contains(ns) && !locals.contains(ns),
        Expr::Call(c, _) => {
            matches!(&**c, Expr::Member(o, m, _) if m == "as" && matches!(&**o, Expr::Id(ns, _) if models.contains(ns)))
        }
        _ => false,
    };
    /// A fn or an action: its scope (0: outside components), and what it is.
    struct F<'a> {
        scope: usize,
        name: &'a String,
        body: &'a Vec<Stmt>,
        pure: bool,
        params: &'a Vec<String>,
    }
    /// What a scope is in, where its component is written, and the fns it declares.
    struct Scope {
        outer: usize,
        pos: Pos,
        names: HashSet<String>,
    }
    fn funcs<'a>(b: &'a Body, scope: usize, all: &mut Vec<F<'a>>, scopes: &mut Vec<Scope>) {
        for it in &b.items {
            match it {
                Item::Func { name, body, pure, params, .. } => {
                    scopes[scope].names.insert(name.clone());
                    all.push(F { scope, name, body, pure: *pure, params });
                }
                Item::Component { body, pos, .. } => {
                    scopes.push(Scope { outer: scope, pos: *pos, names: HashSet::new() });
                    funcs(body, scopes.len() - 1, all, scopes);
                }
                _ => {}
            }
        }
    }
    let mut all: Vec<F> = Vec::new();
    let mut scopes = vec![Scope { outer: 0, pos: (0, 0), names: HashSet::new() }];
    for it in &body.items {
        match it {
            Item::Func { name, body, pure, params, .. } if !of_kit => {
                all.push(F { scope: 0, name, body, pure: *pure, params })
            }
            Item::Component { body, pos, .. } if (kit != 0 && pos.0 / crate::parse::FILE_LINES == kit) == of_kit => {
                scopes.push(Scope { outer: 0, pos: *pos, names: HashSet::new() });
                let own = scopes.len() - 1;
                funcs(body, own, &mut all, &mut scopes)
            }
            _ => {}
        }
    }
    // The component whose own `n` is meant in a scope; 0 for none's.
    let whose = |n: &String, mut scope: usize| {
        while scope != 0 && !scopes[scope].names.contains(n) {
            scope = scopes[scope].outer;
        }
        scope
    };
    // (`share()` waits for the share sheet, unless the program has a `share` of its own.)
    let own_share = body.items.iter().any(|it| {
        matches!(it, Item::Func { name, .. } | Item::State { name, .. } | Item::Derive { name, .. } if name == "share")
    });
    let mut set: HashSet<(usize, String)> = HashSet::new();
    // (A call another back end answers waits for it, though no line of its own says so.)
    if !of_kit {
        set.extend(body.items.iter().filter_map(|it| match it {
            Item::Func { name, thread: 10 | crate::c3::JOB, .. } => Some((0, name.clone())),
            // (And so does a fn of an `extern js` file: what it gives may be a promise.)
            Item::Func { name, body, .. } if crate::js::of(body).is_some() => Some((0, name.clone())),
            _ => None,
        }));
    }
    let jobs = crate::c3::jobs(body);
    let server_off: HashSet<&String> = if !of_kit {
        body.items
            .iter()
            .filter_map(|it| match it {
                Item::Func { name, thread: crate::ast::SERVER_OFF | crate::ast::NATIVE_OFF, .. } => Some(name),
                _ => None,
            })
            .collect()
    } else {
        HashSet::new()
    };
    loop {
        let before = set.len();
        for F { scope, name, body: stmts, pure, params } in &all {
            let mut hit = false;
            // (A parameter or a local of a battery's name is a value, not the battery.)
            let locals = declared(params, stmts);
            walk_stmts(stmts, &mut |e| {
                if let Expr::Call(c, _) = e {
                    match &**c {
                        Expr::Member(r, m, _) => {
                            hit |= of_model(r, &locals);
                            hit |= matches!(&**r, Expr::Id(ns, _) if !locals.contains(ns) && (ns == "jobs" || jobs.contains(ns)));
                            // (`models.list()`, `models.of(name).find(…)`, `app.info()`: emit/e3.rs.)
                            hit |= e3::waits(r, &locals);
                            hit |= outside::waits(r, &locals);
                            // (`crypto.jwt.read(…)`, `crypto.jwt.verify(…)`.)
                            hit |= matches!(&**r, Expr::Member(top, w, _) if (w == "jwt" || w == "cert" || crate::types::keys::GROUPS.contains(&w.as_str())) && matches!(&**top, Expr::Id(n, _) if n == "crypto" && !locals.contains(n)));
                            hit |= crate::types::call_key(r).is_some_and(|k| waits.contains(&k));
                            hit |= matches!(&**r, Expr::Id(ns, _) if !locals.contains(ns))
                                && matches!(&**r, Expr::Id(ns, _) if matches!(ns.as_str(), "db" | "fs" | "zip" | "img" | "proc" | "tar")
                                || (ns == "screen" && m == "awake")
                                || (ns == "desktop"
                                    && matches!(
                                        m.as_str(),
                                        "openFile"
                                            | "openFolder"
                                            | "saveFile"
                                            | "secretGet"
                                            | "secretSet"
                                            | "secretDel"
                                            | "menu"
                                            | "hotkey"
                                            | "openWindow"
                                            | "webView"
                                            | "checkUpdate"
                                            | "installUpdate"
                                    ))
                                || (ns == "files" && m != "sending")
                                || (ns == "csv" && m != "write")
                                || ns == "xlsx"
                                || (ns == "net" && m != "public")
                                || (ns == "tcp" && m != "pools")
                                || ns == "ws"
                                || (ns == "crypto" && !matches!(m.as_str(), "random" | "randomBytes" | "equal" | "crc32" | "reveal"))
                                || (ns == "vid" && m != "close")
                                || (ns == "scan" && m == "read")
                                || ns == "aud"
                                || ns == "sql"
                                || ns == "search"
                                || ns == "html"
                                || ns == "font"
                                || (ns == "pdf" && !crate::types::PDF_PARTS.contains(&m.as_str()))
                                || ns == "syntax"
                                || ns == "auth"
                                || (ns == "notify" && !matches!(m.as_str(), "allowed" | "kind"))
                                || matches!(ns.as_str(), "push" | "speech" | "mic" | "clipboard")
                                || (ns == "rtc" && !matches!(m.as_str(), "rings" | "decline"))
                                || (ns == "cam" && m == "shot")
                                || (ns == "time" && m == "sleep"))
                        }
                        Expr::Id(n, _) if !locals.contains(n) => {
                            let whose = whose(n, *scope);
                            hit |= set.contains(&(whose, n.clone()))
                                || (whose == 0
                                    && ((!*pure && off.contains(n))
                                        || (server_off.contains(n) && !server_off.contains(name))
                                        || n == "wait"
                                        || n == "lock$"
                                        || n == "drawn"
                                        || (n == "share" && !own_share)))
                        }
                        _ => {}
                    }
                }
            });
            if hit {
                set.insert((*scope, (*name).clone()));
            }
        }
        if set.len() == before {
            break;
        }
    }
    let mut own: HashMap<Pos, Own> = HashMap::new();
    for F { scope, name, pure, .. } in all.iter().filter(|f| f.scope != 0) {
        own.entry(scopes[*scope].pos)
            .or_default()
            .insert((*name).clone(), (set.contains(&(*scope, (*name).clone())), !*pure));
    }
    Waiting { top: set.into_iter().filter(|(scope, _)| *scope == 0).map(|(_, n)| n).collect(), own }
}

/// What a file chooser is told besides the kinds (`{camera, read}`, checked by then: both are
/// written out), as the arguments after the first two. `said`: the second is written already.
fn picked_how(said: usize, how: Option<&Expr>) -> String {
    let Some(Expr::Object(fs)) = how else { return String::new() };
    let of = |k: &str| fs.iter().find(|f| f.0 == k).map(|f| &f.1);
    let camera = match of("camera") {
        Some(Expr::Str(side)) if side == "front" => "\"user\"",
        Some(_) => "\"environment\"",
        None => "0",
    };
    let unread = matches!(of("read"), Some(Expr::Bool(false)));
    if camera == "0" && !unread {
        return String::new();
    }
    let one = if said == 0 { ",0" } else { "" };
    format!("{one},{camera}{}", if unread { ",1" } else { "" })
}

/// The names a body declares: parameters, `let`s, loop and `=>` variables.
pub(crate) fn declared(params: &[String], body: &[Stmt]) -> HashSet<String> {
    fn stmts(ss: &[Stmt], out: &mut HashSet<String>) {
        for s in ss {
            match s {
                Stmt::Let(n, _, _) => {
                    out.insert(n.clone());
                }
                Stmt::If(_, t, e) => {
                    stmts(t, out);
                    if let Some(e) = e {
                        stmts(e, out)
                    }
                }
                Stmt::For(v, _, b, _) => {
                    out.insert(v.clone());
                    stmts(b, out)
                }
                Stmt::While(_, b) | Stmt::Atomic(b, _) => stmts(b, out),
                _ => {}
            }
        }
    }
    let mut out: HashSet<String> = params.iter().cloned().collect();
    stmts(body, &mut out);
    walk_stmts(body, &mut |e| {
        if let Expr::Lambda(ps, _, _, _) = e {
            out.extend(ps.iter().cloned());
        }
    });
    out
}

/// Every name some code in the program declares for itself: a `let`, a
/// loop's or a `=>`'s variable, a parameter, a row's name. A state of the same
/// name is hidden from that code, in JavaScript too.
pub fn local_names(body: &Body) -> HashSet<String> {
    fn lets(ss: &[Stmt], out: &mut HashSet<String>) {
        for s in ss {
            match s {
                Stmt::Let(n, _, _) => {
                    out.insert(n.clone());
                }
                Stmt::If(_, t, e) => {
                    lets(t, out);
                    if let Some(e) = e {
                        lets(e, out)
                    }
                }
                Stmt::For(v, _, b, _) => {
                    out.insert(v.clone());
                    lets(b, out)
                }
                Stmt::While(_, b) | Stmt::Atomic(b, _) => lets(b, out),
                _ => {}
            }
        }
    }
    fn see(e: &Expr, out: &mut HashSet<String>) {
        walk(e, &mut |x| match x {
            Expr::Lambda(ps, _, _, _) => out.extend(ps.iter().cloned()),
            Expr::Block(ss) => lets(ss, out),
            _ => {}
        })
    }
    fn stmts(ss: &[Stmt], out: &mut HashSet<String>) {
        see(&Expr::Block(ss.to_vec()), out)
    }
    fn nodes(ns: &[Node], out: &mut HashSet<String>) {
        for n in ns {
            match n {
                Node::El(el) => {
                    if let Some(t) = &el.text {
                        see(t, out);
                    }
                    for a in el.attrs.iter().chain(el.pseudo.iter().flat_map(|p| p.1.iter())) {
                        see(&a.val, out);
                    }
                    nodes(&el.children, out);
                }
                Node::Task(ss, _) => stmts(ss, out),
                Node::Timer { ms, body, .. } | Node::Watch { on: ms, body, .. } => {
                    see(ms, out);
                    stmts(body, out);
                }
                Node::Shortcut { act, .. } => see(act, out),
                Node::Start(_) => {}
                Node::Let(n, e, _) => {
                    out.insert(n.clone());
                    see(e, out);
                }
                Node::Route { pattern, body, .. } => {
                    out.extend(crate::view::route_params(pattern).map(|p| p.to_string()));
                    nodes(body, out);
                }
                Node::If(c, a, b, _) => {
                    see(c, out);
                    nodes(a, out);
                    nodes(b, out);
                }
                Node::For { var, idx, iter, key, virt, body, .. } => {
                    out.insert(var.clone());
                    out.extend(idx.iter().cloned());
                    see(iter, out);
                    if let Some(k) = key {
                        see(k, out);
                    }
                    for e in virt.iter().flat_map(|v| v.size.iter().chain(&v.sticky)) {
                        see(e, out);
                    }
                    nodes(body, out);
                }
            }
        }
    }
    fn all(b: &Body, out: &mut HashSet<String>) {
        for it in &b.items {
            match it {
                Item::State { init: e, .. } | Item::Derive { expr: e, .. } | Item::Resource { expr: e, .. } => {
                    see(e, out)
                }
                Item::Func { params, body, .. } => {
                    out.extend(params.iter().cloned());
                    stmts(body, out);
                }
                Item::Component { body, .. } => all(body, out),
                _ => {}
            }
        }
        nodes(&b.view, out);
    }
    let mut out = HashSet::new();
    all(body, &mut out);
    out
}

fn loops(ss: &[Stmt]) -> bool {
    ss.iter().any(|s| match s {
        Stmt::For(..) | Stmt::While(..) => true,
        Stmt::If(_, t, e) => loops(t) || e.as_ref().is_some_and(|e| loops(e)),
        Stmt::Atomic(b, _) => loops(b),
        _ => false,
    })
}

/// Whether a fn sent to the workers calls `html`: then the battery is called from the worker
/// itself, and its `W` is the battery's driver.
pub fn worker_html(body: &Body, sent: &[String]) -> bool {
    worker_reads(body, sent, &["html"])
}

/// Whether any of the fns the workers are sent calls `crypto`: its parts go with them then.
pub fn worker_crypto(body: &Body, sent: &[String]) -> bool {
    worker_reads(body, sent, &["crypto"])
}

/// Whether any of the fns the workers are sent names `word` (a namespace) as its own.
pub fn worker_names(body: &Body, sent: &[String], word: &str) -> bool {
    worker_reads(body, sent, &[word])
}

/// Whether any of the fns the workers are sent names one of these namespaces (`fs`, `zip`,
/// `tar`: what reads and writes files goes with them then).
pub fn worker_reads(body: &Body, sent: &[String], names: &[&str]) -> bool {
    body.items.iter().any(|it| match it {
        Item::Func { name, params, body, .. } if sent.contains(name) => {
            let own = declared(params, body);
            let mut hit = false;
            walk_stmts(body, &mut |e| {
                hit |= matches!(e, Expr::Id(n, _) if names.contains(&n.as_str()) && !own.contains(n))
            });
            hit
        }
        _ => false,
    })
}

/// What the runtime has that an `off fn` may call, as the part of it that goes to the workers
/// with them (build.rs): the namespace, the parts, and the names the calls are written as.
pub const WORKER_PARTS: &[(&str, &str, &[&str])] = &[
    ("re", "RE", &["RE"]),
    ("url", "UR", &["UR"]),
    ("xml", "XM", &["XM"]),
    ("cbor", "CBOR", &["CBR", "CBE", "CBD"]),
    ("fmt", "FM", &["FMN", "FMC", "FMP", "FML", "FMQ"]),
    (
        "time",
        "TI",
        &["TIC", "TID", "TIR", "TIP", "TIO", "TIA", "TIN", "TIS", "TIE", "TSTP", "TIG", "TIZ", "TIL", "TIW"],
    ),
];

/// Why an `off fn` cannot reach `name` (shown as `shown`: `net.get`, or the name), and the fix:
/// the end of H084's message.
fn off_refusal(body: &Body, name: &str, shown: &str, words: bool) -> (String, String) {
    let pass = "pass it in as a parameter".to_string();
    let item = body.items.iter().find(|it| match it {
        Item::State { name: n, .. } | Item::Derive { name: n, .. } | Item::Resource { name: n, .. } => n == name,
        Item::Func { name: n, .. } => n == name,
        _ => false,
    });
    match item {
        Some(Item::State { .. }) => {
            return (format!("`{name}` is state of the page's, which a worker has none of"), pass)
        }
        Some(Item::Derive { .. }) => {
            return (format!("`{name}` is a derive of the page's, which a worker has none of"), pass)
        }
        Some(Item::Resource { .. }) => {
            return (format!("`{name}` is a resource of the page's, which a worker has none of"), pass)
        }
        Some(Item::Func { thread: 3..=10 | 13 | 14 | SERVER_OFF | NATIVE_FN..=NATIVE_STOP, .. }) => {
            return (
                format!("`{name}` is the back end's, and a worker does not call the back end"),
                "call it in the action, and hand the off fn what it answered".into(),
            )
        }
        Some(Item::Func { pure: false, .. }) => {
            return (
                format!("`{name}` is an action, which changes the page"),
                "have the off fn give back what the action needs, and call the action with it on the page".into(),
            )
        }
        Some(_) => {}
        None => {}
    }
    let call = shown.contains('.');
    let after = "call it in the action, and hand the off fn what it gave";
    match name {
        "fmt" | "time" if words => (
            "that call speaks the language of the app's words, which the page chooses".to_string(),
            "call it on the page, in the action, with what the off fn gave back".into(),
        ),
        "csv" | "xlsx" | "img" | "pdf" | "scan" | "syntax" | "font" | "vid" | "aud" | "gl" => (
            "that call runs in the page's worker pool, which an off fn is not handed".to_string(),
            "call it from the action (it already runs off the page) and hand the off fn what it gave".into(),
        ),
        "sql" | "proc" | "tcp" | "ws" | "jobs" | "webhook" => (
            "that call is the back end's".to_string(),
            "call it in a `server fn`, and hand the off fn what it gave".into(),
        ),
        _ if call => ("that call needs the page".to_string(), after.into()),
        _ => ("a worker has nothing of that name".into(), pass),
    }
}

/// What a worker has no window for: the file chooser, a download, keeping the screen on.
fn page_only_call(e: &Expr) -> Option<String> {
    let Expr::Call(c, _) = e else { return None };
    let Expr::Member(r, m, _) = &**c else { return None };
    let Expr::Id(ns, _) = &**r else { return None };
    let page = match ns.as_str() {
        "fs" => matches!(m.as_str(), "pick" | "pickMany" | "pickFolder" | "save"),
        _ => false,
    };
    page.then(|| format!("{ns}.{m}"))
}

/// Which fns run in a worker, and every fn the worker needs.
///
/// A fn can leave the main thread when it uses only its parameters, its own
/// variables and other such fns. It does leave when it is also heavy (it
/// loops, recurses, or calls a fn that does) or is written `off fn`; `main fn`
/// keeps it. A fn that says neither takes what its file or its package said once
/// (`body.fns`: `fns main` keeps it, `fns off` sends it if it is able, and is no
/// error if it is not). The second result lists, in source order, those fns and
/// the ones they call; the third, the fns that would have left and were kept on
/// the page by a word (`mote check --perf`). `back` are the fns only the back end
/// reaches: no page calls one, so none is sent to a worker, and what only they
/// call is not given to the workers either.
pub fn find_off(
    body: &Body,
    back: &HashSet<String>,
    errs: &mut Vec<Diag>,
) -> (HashSet<String>, Vec<String>, Vec<String>) {
    struct F<'a> {
        name: &'a String,
        free: HashSet<String>,
        loops: bool,
        thread: u8,
        pos: Pos,
        holds: bool,
        /// Where each free name is first used, and how: `validate`, or the call `re.test`.
        at: HashMap<String, (Pos, String)>,
    }
    let mut fs: Vec<F> = Vec::new();
    let said_once = &body.fns;
    // (A fn handed a reader or a writer, which hold the file where they were opened, stays where
    // it is called: an `off fn` that says it is H410.)
    let holds_file = |types: &[Option<Ty>]| {
        types.iter().flatten().any(|t| matches!(t, Ty::Name(n, _) if n == "reader" || n == "writer"))
            && !body
                .items
                .iter()
                .any(|it| matches!(it, Item::Shape { name, .. } if name == "reader" || name == "writer"))
    };
    for it in &body.items {
        if let Item::Func { name, types, thread: 1, pos, pure: true, .. } = it {
            if holds_file(types) {
                let msg = format!(
                    "`{name}` runs in a worker, and is handed a reader or a writer, which stays where it was opened"
                );
                errs.push(
                    Diag::new(*pos, "H410", &msg)
                        .fix("hand it the file (a path, or a file picked unread) and open it there: fs.open(f)?"),
                );
            }
        }
        if let Item::Func { name, params, body, pure: true, thread, pos, types, .. } = it {
            let own = declared(params, body);
            let mut free = HashSet::new();
            let mut at: HashMap<String, (Pos, String)> = HashMap::new();
            walk_stmts(body, &mut |e| match e {
                // (The call a namespace is named for: `re.test`, not `re`. A member is seen before
                // the name in it.)
                Expr::Member(o, m, _) => {
                    if let Expr::Id(n, p) = &**o {
                        if !own.contains(n) && !at.contains_key(n) {
                            at.insert(n.clone(), (*p, format!("{n}.{m}")));
                        }
                    }
                }
                Expr::Id(n, p) if !own.contains(n) => {
                    free.insert(n.clone());
                    at.entry(n.clone()).or_insert((*p, n.clone()));
                }
                _ => {}
            });
            // (Its own word, or else its file's.)
            let thread = match *thread {
                0 => said_once.get(name).map_or(0, |said| said + 10),
                t => t,
            };
            fs.push(F { name, free, loops: loops(body), thread, pos: *pos, holds: holds_file(types), at });
        }
    }
    let known = |n: &str| {
        tables::GLOBALS.contains(&n)
            || matches!(
                n,
                "uid"
                    | "now"
                    | "log"
                    | "asset"
                    | "toast"
                    | "copy"
                    | "bytes"
                    | "focus"
                    | "scroll"
                    | "fail"
                    | "env"
                    | "secret"
                    | "changed"
                    | "emit"
                    | "emitTo"
            )
    };
    // (A fn of the back end's is no worker's: a call of it from one would be made where nothing
    // reaches the back end.)
    let pages = |thread: u8| matches!(thread, 0..=2 | 11 | 12);
    // Able to leave: nothing free but globals and other able fns.
    let mut able: HashSet<String> = fs.iter().filter(|f| pages(f.thread)).map(|f| f.name.clone()).collect();
    loop {
        let before = able.len();
        for f in &fs {
            if !f.free.iter().all(|n| known(n) || able.contains(n)) {
                able.remove(f.name);
            }
        }
        if able.len() == before {
            break;
        }
    }
    // `crypto` is a worker's too, for a fn written `off fn` and for what it calls: its calls are
    // the host's own or a battery's, and none touches the page. (A fn that says nothing is not
    // sent away for it: only one that would have left before leaves by itself.)
    let own_crypto = body.items.iter().any(|it| match it {
        Item::State { name, .. }
        | Item::Derive { name, .. }
        | Item::Resource { name, .. }
        | Item::Func { name, .. } => name == "crypto",
        _ => false,
    });
    // (And what reads and writes files: `fs`, `zip`, `tar`, whose calls a worker makes as a page
    // does, the private files read in place there. Not what needs a window: H410. So is `html`,
    // a battery's, and nothing of the page's. So is `richtext`: one fn of the runtime's, whole
    // in itself, sent along. And `search`: a battery, which a worker runs where it is.)
    let own = |word: &str| {
        body.items.iter().any(|it| match it {
            Item::State { name, .. }
            | Item::Derive { name, .. }
            | Item::Resource { name, .. }
            | Item::Func { name, .. } => name == word,
            _ => false,
        })
    };
    let files: Vec<&str> = ["fs", "zip", "tar"].into_iter().filter(|n| !own(n)).collect();
    let own_html = own("html");
    let own_rich = own("richtext");
    let own_search = own("search");
    // (And what is the runtime's own and touches nothing of the page's, whose part goes with the
    // workers (build.rs, `worker_parts`): `re` (its engine made in the worker), `url`, `xml`,
    // `cbor`; `fmt` and `time` too where the app has no words of its own, whose language is the
    // page's to choose.)
    let words = !body.words.is_empty();
    let pure: Vec<&str> =
        WORKER_PARTS.iter().map(|p| p.0).filter(|n| !own(n) && !(words && matches!(*n, "fmt" | "time"))).collect();
    let known = |n: &str| {
        known(n)
            || (n == "crypto" && !own_crypto)
            || files.contains(&n)
            || (n == "html" && !own_html)
            || (n == "richtext" && !own_rich)
            || (n == "search" && !own_search)
            || pure.contains(&n)
    };
    let before_crypto = able;
    let mut able: HashSet<String> = fs.iter().filter(|f| pages(f.thread)).map(|f| f.name.clone()).collect();
    loop {
        let before = able.len();
        for f in &fs {
            if !f.free.iter().all(|n| known(n) || able.contains(n)) {
                able.remove(f.name);
            }
        }
        if able.len() == before {
            break;
        }
    }
    for it in &body.items {
        if let Item::Func { name, body: b, thread: 1, pos, pure: true, .. } = it {
            let mut said: Option<String> = None;
            walk_stmts(b, &mut |e| {
                if said.is_none() {
                    said = page_only_call(e);
                }
            });
            if let Some(call) = said {
                let msg = format!("`{name}` runs in a worker, which has no window, and `{call}` needs one");
                errs.push(Diag::new(*pos, "H410", &msg).fix("call it in an action of the page, and hand the off fn what it gave: a file picked unread goes to a worker as it is"));
            }
        }
    }
    for f in fs.iter().filter(|f| f.thread == 1 && !able.contains(f.name)) {
        let mut bad: Vec<&String> = f.free.iter().filter(|n| !known(n) && !able.contains(*n)).collect();
        bad.sort();
        // (A fn of an `extern js` file that does not say `off` is the page's: its file may touch the page.)
        let js = body.items.iter().find_map(|it| match it {
            Item::Func { name, body, .. } if name == bad[0] => crate::js::of(body).filter(|x| !x.off).map(|x| x.file),
            _ => None,
        });
        if let Some(file) = js {
            let msg = format!(
                "`{}` runs in a worker, and `{}` is of `extern js \"{file}\"`, which runs on the page",
                f.name, bad[0]
            );
            let fix = format!("if the file touches no page (no `document`, no `window`), say so: `extern js \"{file}\" off`; else make `{}` a `main fn`", f.name);
            errs.push(Diag::new(f.pos, "H244", &msg).fix(&fix));
            continue;
        }
        // What it reads, and what that reads in turn, to the name or the call no worker has.
        let mut path = String::new();
        let mut on = f;
        let mut seen: Vec<&String> = vec![f.name];
        let last = loop {
            let mut bad: Vec<&String> = on.free.iter().filter(|n| !known(n) && !able.contains(*n)).collect();
            bad.sort();
            let Some(first) = bad.first() else { break None };
            let (p, shown) = on.at.get(*first).cloned().unwrap_or((on.pos, first.to_string()));
            let next = fs.iter().find(|g| g.name == *first && pages(g.thread) && !seen.contains(&g.name));
            let a_fn = body.items.iter().any(|it| matches!(it, Item::Func { name, .. } if name == *first));
            let verb = if a_fn || shown.contains('.') { "calls" } else { "reads" };
            let which = if path.is_empty() { "" } else { ", which " };
            path.push_str(&format!("{which}{verb} `{shown}` (line {})", p.0));
            match next {
                Some(g) => {
                    seen.push(g.name);
                    on = g;
                }
                None => break Some((first.to_string(), shown)),
            }
        };
        let (msg, fix) = match &last {
            Some((name, shown)) => off_refusal(body, name, shown, words),
            None => ("it cannot be reached from a worker".to_string(), "pass it in as a parameter".to_string()),
        };
        let msg = format!("`off fn {}` {path}: {msg}", f.name);
        errs.push(Diag::new(f.pos, "H084", &msg).fix(&fix));
    }
    let mut heavy: HashSet<String> = fs
        .iter()
        .filter(|f| f.loops || matches!(f.thread, 1 | 11) || f.free.contains(f.name))
        .map(|f| f.name.clone())
        .collect();
    loop {
        let before = heavy.len();
        for f in &fs {
            if f.free.iter().any(|n| heavy.contains(n)) {
                heavy.insert(f.name.clone());
            }
        }
        if heavy.len() == before {
            break;
        }
    }
    let leaves = |f: &&F| {
        (before_crypto.contains(f.name) || (f.thread == 1 && able.contains(f.name)))
            && heavy.contains(f.name)
            && !f.holds
            && (f.thread < 3 || matches!(f.thread, 11 | 12))
            && !back.contains(f.name)
    };
    let kept: Vec<String> =
        fs.iter().filter(leaves).filter(|f| matches!(f.thread, 2 | 12)).map(|f| f.name.clone()).collect();
    let off: HashSet<String> =
        fs.iter().filter(leaves).filter(|f| !matches!(f.thread, 2 | 12)).map(|f| f.name.clone()).collect();
    let mut needed = off.clone();
    loop {
        let before = needed.len();
        let more: Vec<String> = fs
            .iter()
            .filter(|f| needed.contains(f.name))
            .flat_map(|f| f.free.iter().filter(|n| able.contains(*n)).cloned())
            .collect();
        needed.extend(more);
        if needed.len() == before {
            break;
        }
    }
    (off, fs.iter().filter(|f| needed.contains(f.name)).map(|f| f.name.clone()).collect(), kept)
}

/// Every identifier read in these nodes.
fn node_ids(ns: &[Node], out: &mut HashSet<String>) {
    let see = |e: &Expr, out: &mut HashSet<String>| {
        walk(e, &mut |x| {
            if let Expr::Id(n, _) = x {
                out.insert(n.clone());
            }
        })
    };
    for n in ns {
        match n {
            Node::El(el) => {
                // (A component is used by its tag.)
                out.insert(el.tag.clone());
                if let Some(t) = &el.text {
                    see(t, out);
                }
                for a in el.attrs.iter().chain(el.pseudo.iter().flat_map(|p| p.1.iter())) {
                    see(&a.val, out);
                }
                node_ids(&el.children, out);
            }
            Node::Task(ss, _) => walk_stmts(ss, &mut |x| {
                if let Expr::Id(n, _) = x {
                    out.insert(n.clone());
                }
            }),
            Node::Timer { ms, body, .. } | Node::Watch { on: ms, body, .. } => {
                see(ms, out);
                walk_stmts(body, &mut |x| {
                    if let Expr::Id(n, _) = x {
                        out.insert(n.clone());
                    }
                });
            }
            Node::Shortcut { act, .. } => see(act, out),
            Node::Start(n) => {
                out.insert(n.clone());
            }
            Node::Let(_, e, _) => see(e, out),
            Node::Route { body, .. } => node_ids(body, out),
            Node::If(c, a, b, _) => {
                see(c, out);
                node_ids(a, out);
                node_ids(b, out);
            }
            Node::For { iter, key, virt, body, .. } => {
                see(iter, out);
                if let Some(k) = key {
                    see(k, out);
                }
                for e in virt.iter().flat_map(|v| v.size.iter().chain(&v.sticky)) {
                    see(e, out);
                }
                node_ids(body, out);
            }
        }
    }
}

/// What is on the back end. The first result is the `server fn`s; the second
/// the fns that only they use, which therefore never reach the page; the
/// third every fn the back end holds (some of which the page has too).
///
/// A `server fn` uses its parameters, its own variables, other fns, and what
/// the back end offers (`sql`, `fs`, `net`, `env` …): the page's state is not
/// there to read. A fn is kept off the page when a `server fn` needs it and
/// nothing of the page does: not the view, an action, a component, a state's
/// first value, a derive, a resource, nor a fn any of those reaches.
///
/// The fourth result: the plain fns nothing reaches yet, from either side (a helper written
/// before its caller, in another file perhaps). They are in no page and no back end, and are
/// checked as whichever side they would be right on (`types.rs`, `limbo`).
pub fn find_server(
    body: &Body,
    errs: &mut Vec<Diag>,
) -> (HashSet<String>, HashSet<String>, HashSet<String>, HashSet<String>) {
    let mut frees: HashMap<&String, HashSet<String>> = HashMap::new();
    let mut pages: HashSet<String> = HashSet::new();
    let mut servers: HashSet<String> = HashSet::new();
    let mut plain: HashSet<&String> = HashSet::new();
    // What the page itself reads, before any fn is followed.
    let mut used: HashSet<String> = HashSet::new();
    node_ids(&body.view, &mut used);
    fn comp(b: &Body, used: &mut HashSet<String>) {
        node_ids(&b.view, used);
        for it in &b.items {
            match it {
                Item::State { init: e, .. } | Item::Derive { expr: e, .. } | Item::Resource { expr: e, .. } => {
                    walk(e, &mut |x| {
                        if let Expr::Id(n, _) = x {
                            used.insert(n.clone());
                        }
                    })
                }
                Item::Func { body, .. } => walk_stmts(body, &mut |x| {
                    if let Expr::Id(n, _) = x {
                        used.insert(n.clone());
                    }
                }),
                Item::Component { body, .. } => comp(body, used),
                _ => {}
            }
        }
    }
    for it in &body.items {
        match it {
            // (A derive written out whole, `derive LIMIT = 50` or a grammar read at the build, is
            // no reading of the page: the back end has it too.)
            Item::Derive { expr: e, .. } if crate::ast::constant(e) => {}
            Item::State { name, init: e, .. }
            | Item::Derive { name, expr: e, .. }
            | Item::Resource { name, expr: e, .. } => {
                pages.insert(name.clone());
                walk(e, &mut |x| {
                    if let Expr::Id(n, _) = x {
                        used.insert(n.clone());
                    }
                });
            }
            Item::Component { name, body, .. } => {
                pages.insert(name.clone());
                comp(body, &mut used);
            }
            Item::Func { name, params, body, pure, thread, .. } => {
                let own = declared(params, body);
                let mut free = HashSet::new();
                // (In `Model.as(me)`, `me` is the word for who is calling, not a name the page may have.)
                let mut words: HashSet<Pos> = HashSet::new();
                walk_stmts(body, &mut |e| {
                    if let Expr::Call(c, args) = e {
                        if let (Expr::Member(_, m, _), [Expr::Id(n, p)]) = (&**c, args.as_slice()) {
                            if m == "as" && n == "me" {
                                words.insert(*p);
                            }
                        }
                    }
                    if let Expr::Id(n, p) = e {
                        if !own.contains(n) && !words.contains(p) {
                            free.insert(n.clone());
                        }
                    }
                });
                if *thread >= 3 {
                    servers.insert(name.clone());
                } else if *pure {
                    plain.insert(name);
                } else {
                    // An action is the page's, and so is what it reads.
                    pages.insert(name.clone());
                    used.extend(free.iter().cloned());
                }
                frees.insert(name, free);
            }
            _ => {}
        }
    }
    // (A program with no back end at all: every fn is the page's.)
    if servers.is_empty()
        && !body.items.iter().any(|it| matches!(it, Item::Model(m) if !m.local) || matches!(it, Item::Stream(..)))
    {
        return (servers, HashSet::new(), HashSet::new(), HashSet::new());
    }
    // What the back end needs: the server fns and every plain fn they reach.
    let mut needed: HashSet<String> = servers.clone();
    loop {
        let before = needed.len();
        let more: Vec<String> = needed
            .iter()
            .filter_map(|n| frees.get(n))
            .flat_map(|f| f.iter().filter(|n| plain.contains(n)).cloned())
            .collect();
        needed.extend(more);
        if needed.len() == before {
            break;
        }
    }
    // It may not read the page.
    for it in &body.items {
        if let Item::Func { name, pos, .. } = it {
            if !needed.contains(name) {
                continue;
            }
            // (A model that has a component's name, the kit's `Command`, is the model here: a tag is not a value.)
            let model = |n: &String| body.items.iter().any(|it| matches!(it, Item::Model(m) if &m.name == n));
            let mut bad: Vec<&String> = frees[name].iter().filter(|n| pages.contains(*n) && !model(n)).collect();
            bad.sort();
            if let Some(b) = bad.first() {
                let what = if servers.contains(name) {
                    format!("a `server fn` runs on the back end, where the page's `{b}` is not")
                } else {
                    format!(
                        "`{name}` is used by a `server fn`, so it runs on the back end, where the page's `{b}` is not"
                    )
                };
                errs.push(Diag::new(*pos, "H090", &what).fix("pass it in as a parameter"));
            }
        }
    }
    // What the page reaches, fn by fn.
    loop {
        let before = used.len();
        let more: Vec<String> = plain
            .iter()
            .filter(|n| used.contains(**n))
            .filter_map(|n| frees.get(*n))
            .flat_map(|f| f.iter().cloned())
            .collect();
        used.extend(more);
        if used.len() == before {
            break;
        }
    }
    let mut only: HashSet<String> =
        needed.iter().filter(|n| !servers.contains(*n) && !used.contains(*n)).cloned().collect();
    let limbo: HashSet<String> =
        plain.iter().filter(|n| !used.contains(**n) && !needed.contains(**n)).map(|n| (*n).clone()).collect();
    only.extend(limbo.iter().cloned());
    (servers, only, needed, limbo)
}

/// What of the page calls the plain fn `f`, in words: "the action `send`", "the page's markup".
/// (For a message about a fn that does what only the back end can.)
pub fn who_on_page(body: &Body, f: &str) -> Option<String> {
    let names = |e: &Expr| {
        let mut hit = false;
        walk(e, &mut |x| hit |= matches!(x, Expr::Id(n, _) if n == f));
        hit
    };
    let in_stmts = |ss: &[Stmt]| {
        let mut hit = false;
        walk_stmts(ss, &mut |x| hit |= matches!(x, Expr::Id(n, _) if n == f));
        hit
    };
    let mut ids = HashSet::new();
    node_ids(&body.view, &mut ids);
    if ids.contains(f) {
        return Some("the page's markup".into());
    }
    let mut by_fn = None;
    for it in &body.items {
        match it {
            Item::State { name, init: e, .. }
            | Item::Derive { name, expr: e, .. }
            | Item::Resource { name, expr: e, .. }
                if names(e) =>
            {
                return Some(format!("`{name}`"));
            }
            Item::Component { name, body: inner, .. } => {
                let mut found = false;
                walk_body(inner, &mut |x| found |= matches!(x, Expr::Id(n, _) if n == f));
                if found {
                    return Some(format!("the component `{name}`"));
                }
            }
            Item::Func { name, body: ss, pure, thread, .. } if *thread < 3 && name != f && in_stmts(ss) => {
                if !*pure {
                    return Some(format!("the action `{name}`"));
                }
                by_fn = by_fn.or(Some(format!("the fn `{name}`, which the page uses")));
            }
            _ => {}
        }
    }
    by_fn
}
