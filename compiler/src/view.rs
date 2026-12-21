//! Markup to DOM. A subtree with nothing dynamic in it becomes HTML text; the
//! rest becomes JavaScript that builds nodes and binds them to signals.

use crate::ast::*;
use crate::diag::json_str;
use crate::emit::{Gen, K};
use crate::tables;

/// A static attribute value.
enum SV {
    S(String),
    N(String),
    B(bool),
}

enum Dyn {
    Style(String, Expr, Pos),
    /// A style of a conditional line (`hover background=skin.hover`) worked out when the page
    /// runs: the custom property the line's rule reads, the style it is for, and the value.
    Var(String, String, Expr, Pos),
    Attr(String, Expr, Pos),
    Event(String, Expr, Pos),
    /// What a `reel` shows and where it is: `clips`, `at`, `playing`.
    Reel(String, Expr, Pos),
}

/// The names `let` gives anywhere among these nodes.
pub fn markup_lets(ns: &[Node], out: &mut std::collections::HashSet<String>) {
    for n in ns {
        match n {
            Node::Let(name, ..) => {
                out.insert(name.clone());
            }
            Node::El(el) => markup_lets(&el.children, out),
            Node::Route { body, .. } | Node::For { body, .. } => markup_lets(body, out),
            Node::If(_, a, b, _) => {
                markup_lets(a, out);
                markup_lets(b, out);
            }
            _ => {}
        }
    }
}

/// What `listen` needs to know of the element an event is written on.
struct Listen {
    /// Its HTML tag; none on a component instance, where it is whatever the component's first element is.
    tag: Option<&'static str>,
    /// An editor, a terminal or a flow: the keyboard is in a field inside it.
    widget: bool,
    /// `swipes=`: the way its `swipe=` goes.
    swipes: Option<Expr>,
    /// `wheels=`: which way of the wheel its `wheel=` takes.
    wheels: Option<Expr>,
    /// `seen-margin=`: how far outside the view its `seen=` already counts as in it.
    margin: Option<Expr>,
    /// Its `touch-action` is not `swipe=`'s to say.
    free: bool,
    /// `keys=`: the chords it takes from the browser.
    chords: Option<Expr>,
    /// `takes=`: the kinds of carried thing it receives.
    takes: Option<Expr>,
    /// Nothing is inside it but words, and the browser knows it as something pressed
    /// (a button, a link): its `press=` needs no telling apart from presses inside it.
    plain: bool,
}

/// The events that are one pointer's, from its press to its end.
const HELD: [&str; 4] = ["pointerdown", "pointermove", "pointerup", "pointercancel"];

/// `swipes=` with no `swipe=` beside it: what is wrong, and the fix.
const NO_SWIPE: (&str, &str) = (
    "`swipes=` says which way a `swipe=` goes, and there is no `swipe=` here",
    "write both on one element: `view swipe=turn swipes=\"x\"`",
);

/// The same of `wheels=` with no `wheel=`.
const NO_WHEEL: (&str, &str) = (
    "`wheels=` says which way of the wheel a `wheel=` takes, and there is no `wheel=` here",
    "write both on one element: `view wheel=turn wheels=\"x\"`",
);

/// The same of `seen-margin=` with no `seen=`.
const NO_SEEN: (&str, &str) = (
    "`seen-margin=` says how far outside the view a `seen=` already counts as in view, and there is no `seen=` here",
    "write both on one element: `image src=p.url seen=shown seen-margin=400`",
);

/// Those of an element's events that are told together, so that every press ends once: where it follows the
/// pointer (`pointerdown=` and `pointermove=`), and where it asks to hear of a press that ends with no up
/// (`pointercancel=`). None anywhere else.
fn held_pointer<'a>(evs: impl Iterator<Item = (&'a String, &'a Expr, Pos)>) -> Vec<(String, Expr, Pos)> {
    let evs: Vec<_> =
        evs.filter(|(n, ..)| HELD.contains(&n.as_str())).map(|(n, e, p)| (n.clone(), e.clone(), p)).collect();
    let has = |n: &str| evs.iter().any(|e| e.0 == n);
    if has("pointercancel") || (has("pointerdown") && has("pointermove")) {
        evs
    } else {
        Vec::new()
    }
}

/// Whether an element with `swipe=` says itself what a touch on it does (`touch-action=`, `pinch=`), or
/// scrolls along the way it is swiped: `touch-action` would stop that (the runtime then goes by the moves).
fn own_touch(attrs: &[Attr]) -> bool {
    let written = |n: &str| match attrs.iter().find(|a| a.name == n).map(|a| &a.val) {
        Some(Expr::Str(s) | Expr::Id(s, _)) => Some(s.as_str()),
        Some(_) => Some(""),
        None => None,
    };
    let scrolls = |n: &str| written(n).is_some_and(|w| !matches!(w, "hidden" | "clip" | "visible"));
    let way = written("swipes").unwrap_or("x");
    let across = matches!(way, "x" | "left" | "right");
    let upright = matches!(way, "y" | "up" | "down");
    written("touch-action").is_some()
        || written("pinch").is_some()
        || scrolls("overflow")
        || (!across && scrolls("overflow-y"))
        || (!upright && scrolls("overflow-x"))
}

/// An element split into what is known at build time and what is not.
struct Prep {
    tag: &'static str,
    class: String,
    attrs: Vec<(String, String)>,
    text: Option<String>,
    dyn_text: Option<Expr>,
    dyns: Vec<Dyn>,
    /// Markup that goes inside as it is: an icon's drawing.
    raw: Option<String>,
    /// The element is glass, with this much blur behind it (pixels).
    glass: Option<String>,
}

/// An element's opening tag, with its class and its constant attributes.
fn open_tag(p: &Prep) -> String {
    let mut o = format!("<{}", p.tag);
    if !p.class.is_empty() {
        o.push_str(&format!(" class=\"{}\"", esc(&p.class, true)));
    }
    for (k, v) in &p.attrs {
        if v.is_empty() {
            o.push_str(&format!(" {k}"));
        } else {
            o.push_str(&format!(" {k}=\"{}\"", esc(v, true)));
        }
    }
    o.push('>');
    o
}

/// The `:name` segments of a route pattern.
pub fn route_params(pattern: &str) -> impl Iterator<Item = &str> {
    pattern.split('/').filter_map(|s| s.strip_prefix(':'))
}

/// Whether the program keeps its place in the address itself: it reads `route.path`, or calls
/// `go(…)` or `back()`. (Such a program's `link href="/path"` is a link inside the app, as it is
/// in one with `route` blocks.)
pub fn reads_route(body: &Body) -> bool {
    let mut found = false;
    walk_body(body, &mut |e| match e {
        Expr::Member(o, f, _) if f == "path" && matches!(&**o, Expr::Id(r, _) if r == "route") => found = true,
        Expr::Call(c, _) if matches!(&**c, Expr::Id(n, _) if n == "go" || n == "back") => found = true,
        _ => {}
    });
    found
}

/// Whether an `href` on this element is an address inside the app, where the app routes: not one
/// that says it leaves (`download`, `target=`).
fn stays(el: &El) -> bool {
    !el.attrs.iter().any(|a| a.name == "download" || a.name == "target")
}

/// Whether a `richtext` anywhere in the markup, components' included, says `log=`: then the
/// editor's hooks for a list of edits several people make are written into the page (`if
/// TOGETHER` in runtime/page/richtext.mote), and not otherwise.
pub fn says_together(body: &Body) -> bool {
    fn nodes(ns: &[Node]) -> bool {
        ns.iter().any(|n| match n {
            Node::El(el) => (el.tag == "richtext" && el.attrs.iter().any(|a| a.name == "log")) || nodes(&el.children),
            Node::If(_, a, b, _) => nodes(a) || nodes(b),
            Node::For { body, .. } | Node::Route { body, .. } => nodes(body),
            _ => false,
        })
    }
    nodes(&body.view) || body.items.iter().any(|it| matches!(it, Item::Component { body, .. } if says_together(body)))
}

/// Whether any markup here, components included, uses `route`.
/// Whether a `root` anywhere in the markup, components' included, says `unsaved=`: then `go` asks
/// first (part UNS).
pub fn says_unsaved(body: &Body) -> bool {
    fn nodes(ns: &[Node]) -> bool {
        ns.iter().any(|n| match n {
            Node::El(el) => (el.tag == "root" && el.attrs.iter().any(|a| a.name == "unsaved")) || nodes(&el.children),
            Node::If(_, a, b, _) => nodes(a) || nodes(b),
            Node::For { body, .. } | Node::Route { body, .. } => nodes(body),
            _ => false,
        })
    }
    nodes(&body.view) || body.items.iter().any(|it| matches!(it, Item::Component { body, .. } if says_unsaved(body)))
}

/// Whether the program has a `try` in its markup, its components' included.
pub fn has_try(body: &Body) -> bool {
    fn nodes(ns: &[Node]) -> bool {
        ns.iter().any(|n| match n {
            Node::If(Expr::Call(f, _), ..) if matches!(&**f, Expr::Id(t, _) if t == "try$") => true,
            Node::El(el) => nodes(&el.children),
            Node::If(_, a, b, _) => nodes(a) || nodes(b),
            Node::For { body, .. } | Node::Route { body, .. } => nodes(body),
            _ => false,
        })
    }
    nodes(&body.view) || body.items.iter().any(|it| matches!(it, Item::Component { body, .. } if has_try(body)))
}

pub fn has_routes(body: &Body) -> bool {
    fn nodes(ns: &[Node]) -> bool {
        ns.iter().any(|n| match n {
            Node::Route { .. } => true,
            Node::Let(..)
            | Node::Task(..)
            | Node::Timer { .. }
            | Node::Watch { .. }
            | Node::Shortcut { .. }
            | Node::Start(..) => false,
            Node::El(el) => nodes(&el.children),
            Node::If(_, a, b, _) => nodes(a) || nodes(b),
            Node::For { body, .. } => nodes(body),
        })
    }
    nodes(&body.view) || body.items.iter().any(|it| matches!(it, Item::Component { body, .. } if has_routes(body)))
}

pub fn esc(s: &str, attr: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '"' if attr => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

impl Gen {
    fn sval(&self, e: &Expr) -> Option<SV> {
        Some(match e {
            Expr::Str(s) | Expr::Dim(s) | Expr::Color(s) | Expr::Bare(s) => SV::S(s.clone()),
            Expr::Num(n) => SV::N(n.clone()),
            Expr::Bool(b) => SV::B(*b),
            Expr::Unary("-", a) => match &**a {
                Expr::Num(n) => SV::N(format!("-{n}")),
                _ => return None,
            },
            Expr::Tpl(ps) => {
                let mut s = String::new();
                for p in ps {
                    match p {
                        TplE::Text(t) => s.push_str(t),
                        TplE::Code(_) => return None,
                    }
                }
                SV::S(s)
            }
            // A word that names nothing in scope is a keyword: `center`, `checkbox`.
            Expr::Id(n, _) if self.lookup(n).is_none() && !tables::GLOBALS.contains(&n.as_str()) => SV::S(n.clone()),
            _ => return None,
        })
    }

    /// A style's value that is constant. A bare word that names a fn or an action is the word
    /// itself there: a fn is no style's value, and CSS has `wrap`, `center`, `fill`, `end`.
    fn style_word(&self, e: &Expr) -> Option<SV> {
        match e {
            Expr::Id(n, _) if matches!(self.lookup(n), Some(K::Func)) => Some(SV::S(n.clone())),
            e => self.sval(e),
        }
    }

    fn style_val(&mut self, prop: &str, v: SV) -> String {
        match v {
            SV::N(n) if n == "0" || tables::unitless(prop) => n,
            SV::N(n) => format!("{n}px"),
            SV::B(b) => b.to_string(),
            SV::S(s) => {
                if prop == "animation" {
                    for word in s.split([' ', ',']).filter(|w| tables::keyframes(w).is_some()) {
                        self.css.frames.insert(word.to_string());
                    }
                }
                if tables::takes_color(prop) && tables::role(&s).is_some() {
                    self.css.roles.insert(s.clone());
                    format!("var(--{s})")
                } else {
                    s
                }
            }
        }
    }

    /// In a computed colour, a string that names a role becomes that role:
    /// `color=(done ? "dim" : "fg")`.
    /// Also, in any computed style, `none` is CSS's keyword, not the absent value.
    fn roleize(&mut self, e: &Expr, color: bool) -> Expr {
        match e {
            Expr::None => Expr::Str("none".into()),
            Expr::Str(s) if color && tables::role(s).is_some() => {
                self.css.roles.insert(s.clone());
                Expr::Str(format!("var(--{s})"))
            }
            Expr::Cond(c, a, b) => {
                Expr::Cond(c.clone(), Box::new(self.roleize(a, color)), Box::new(self.roleize(b, color)))
            }
            Expr::Bin(op @ ("??" | "||" | "&&"), a, b) => {
                Expr::Bin(op, Box::new(self.roleize(a, color)), Box::new(self.roleize(b, color)))
            }
            e => e.clone(),
        }
    }

    /// `iframe srcdoc=…`: the page it holds is text, and would run with this page's own rights
    /// (its storage, its signed-in calls) unless `sandbox` keeps it apart. So `srcdoc` needs a
    /// `sandbox` that does not give it back this page's origin while it runs scripts.
    fn iframe_held(&mut self, el: &El) {
        let Some(doc) = el.attrs.iter().find(|a| a.name == "srcdoc") else { return };
        // (`iframe sandbox srcdoc=…`: the lone word is the attribute, with nothing allowed.)
        let lone = Expr::Bool(true);
        let sandbox = el.attrs.iter().find(|a| a.name == "sandbox").map(|a| &a.val).or_else(|| {
            matches!(&el.text, Some(Expr::Id(n, _)) if n == "sandbox" && self.lookup(n).is_none()).then_some(&lone)
        });
        let words = |s: &str| -> bool {
            let w: Vec<&str> = s.split_whitespace().collect();
            w.contains(&"allow-scripts") && w.contains(&"allow-same-origin")
        };
        match sandbox {
            None | Some(Expr::Bool(false)) => self.err(
                doc.pos,
                "H232",
                "an `iframe` with `srcdoc` and no `sandbox` runs what it holds as this page itself: its storage, its calls, its signed-in person",
                Some("add `sandbox` (nothing allowed), or `sandbox=\"allow-scripts\"` for a page that runs scripts apart from this one"),
            ),
            Some(Expr::Str(s)) if words(s) => self.err(
                doc.pos,
                "H232",
                "`sandbox=\"allow-scripts allow-same-origin\"` with `srcdoc` lets what it holds take its sandbox off and run as this page",
                Some("leave out `allow-same-origin`: `sandbox=\"allow-scripts\"` runs its scripts apart from this page"),
            ),
            _ => {}
        }
    }

    fn prep(&mut self, el: &El) -> Option<Prep> {
        let Some((tag, base)) = tables::tag(&el.tag) else {
            let fix = match el.tag.as_str() {
                "View" => Some("`view`".to_string()),
                "Text" => Some("`text`".to_string()),
                "img" => Some("`image`".to_string()),
                _ => None,
            };
            self.err(el.pos, "H040", &format!("unknown tag `{}`", el.tag), fix.as_deref());
            return None;
        };
        if tag == "iframe" {
            self.iframe_held(el);
        }
        if matches!(tag, "button" | "input" | "select" | "textarea") {
            self.controls = true;
        }
        let mut p = Prep {
            tag,
            class: String::new(),
            attrs: Vec::new(),
            text: None,
            dyn_text: None,
            dyns: Vec::new(),
            raw: None,
            glass: None,
        };
        if el.tag == "icon" {
            match &el.text {
                Some(Expr::Str(name)) => match crate::icons::find(name) {
                    Some(body) => p.raw = Some(body.to_string()),
                    None => {
                        let near = crate::icons::near(name);
                        let fix = if near.is_empty() {
                            "the names are Lucide's: lucide.dev/icons".to_string()
                        } else {
                            format!("there is: {}", near.join(", "))
                        };
                        self.err(el.pos, "H045", &format!("no icon is called `{name}`"), Some(&fix));
                    }
                },
                // A name worked out when the page runs: drawn from the icons the program named with `icon("…")`.
                Some(e) => {
                    p.raw = Some(String::new());
                    p.dyns.push(Dyn::Reel("icon".into(), e.clone(), el.pos));
                }
                None => {
                    let fix = "icon \"camera\"; or a value: `icon glyph`, where the names it may be were written `icon(\"camera\")`";
                    self.err(el.pos, "H045", "an icon needs its name", Some(fix));
                }
            }
            for (k, v) in [
                ("viewBox", "0 0 24 24"),
                ("fill", "none"),
                ("stroke", "currentColor"),
                ("stroke-width", "2"),
                ("stroke-linecap", "round"),
                ("stroke-linejoin", "round"),
                ("aria-hidden", "true"),
            ] {
                p.attrs.push((k.into(), v.into()));
            }
        }
        let mut styles: Vec<(String, String)> = base.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let mut attrs: Vec<Attr> = Vec::new();

        if let Some(t) = el.text.as_ref().filter(|_| el.tag != "icon") {
            match t {
                // `button disabled`: a lone word that is an attribute, not text.
                Expr::Id(n, pos)
                    if self.lookup(n).is_none()
                        && (n == "glass"
                            || n == "group"
                            || (n == "gl" && el.tag == "surface")
                            || tables::is_html_attr(&el.tag, n)) =>
                {
                    attrs.push(Attr { name: n.clone(), pos: *pos, val: Expr::Bool(true) });
                }
                // A picture in `assets/` is checked, and brings its size, so
                // the page does not jump when it arrives.
                Expr::Str(name) if tag == "img" && self.local_picture(name) => {
                    self.pos = el.pos;
                    if let Some(f) = self.asset(name) {
                        attrs.push(Attr { name: "src".into(), pos: el.pos, val: Expr::Str(f.url) });
                        let given = |k: &str| el.attrs.iter().any(|a| a.name == k);
                        match f.size {
                            Some((w, h)) if !given("width") && !given("height") => {
                                attrs.push(Attr { name: "width".into(), pos: el.pos, val: Expr::Num(w.to_string()) });
                                attrs.push(Attr { name: "height".into(), pos: el.pos, val: Expr::Num(h.to_string()) });
                            }
                            Some((w, h)) if !given("aspect-ratio") => {
                                let val = Expr::Str(format!("{w} / {h}"));
                                attrs.push(Attr { name: "aspect-ratio".into(), pos: el.pos, val });
                            }
                            _ => {}
                        }
                    }
                }
                _ if tag == "img" => attrs.push(Attr { name: "src".into(), pos: el.pos, val: t.clone() }),
                _ if tables::VOID.contains(&tag) => {
                    self.err(el.pos, "H042", &format!("`{}` has no text", el.tag), Some("write `name=value`"));
                }
                Expr::Id(n, pos) if self.lookup(n).is_none() && !tables::GLOBALS.contains(&n.as_str()) => {
                    let fix = format!("quote it: \"{n}\"");
                    self.err(*pos, "H020", &format!("unknown name `{n}`"), Some(&fix));
                }
                _ => match self.sval(t) {
                    Some(SV::S(s) | SV::N(s)) => p.text = Some(s),
                    Some(SV::B(b)) => p.text = Some(b.to_string()),
                    None => p.dyn_text = Some(t.clone()),
                },
            }
        }
        for a in &el.attrs {
            // `lines=2`: no more than that many lines of words, the last ending in an ellipsis.
            // (An `editor`'s `lines` is its own: the gutter of line numbers.)
            let own = tables::widget(&el.tag).is_some_and(|w| w.props.iter().any(|p| p.0 == "lines"));
            if a.name == "lines" && !own && !tables::is_html_attr(&el.tag, "lines") {
                let word = |name: &str, v: &str| Attr { name: name.into(), pos: a.pos, val: Expr::Str(v.into()) };
                attrs.push(word("display", "-webkit-box"));
                attrs.push(word("-webkit-box-orient", "vertical"));
                attrs.push(word("overflow", "hidden"));
                attrs.push(Attr { name: "-webkit-line-clamp".into(), pos: a.pos, val: a.val.clone() });
                attrs.push(Attr { name: "line-clamp".into(), pos: a.pos, val: a.val.clone() });
            } else {
                attrs.push(a.clone());
            }
        }

        let mut class = String::new();
        let mut marks: Vec<String> = Vec::new();
        for a in attrs {
            // Where HTML takes one of its own words (`type=color`,
            // `role=tab`), a bare word is that word, whatever the page has
            // by the same name.
            let a = match &a.val {
                Expr::Id(w, _) if tables::keyword(&a.name, w) => Attr { val: Expr::Str(w.clone()), ..a },
                // (`preload=none`, `inputmode=none`: there `none` is HTML's word, as it is CSS's on a style.)
                Expr::None if tables::keyword(&a.name, "none") => Attr { val: Expr::Str("none".into()), ..a },
                // (`spellcheck=false` is a word HTML reads, not an attribute left off.)
                Expr::Bool(b) if a.name == "spellcheck" => Attr { val: Expr::Str(b.to_string()), ..a },
                // (`translate=false` is HTML's "no".)
                Expr::Bool(b) if a.name == "translate" => {
                    Attr { val: Expr::Str(if *b { "yes" } else { "no" }.into()), ..a }
                }
                // On a style, a word that names a fn or an action is the style's own word
                // (`flex-wrap=wrap` beside an `action wrap`): a fn is no style's value.
                Expr::Id(w, _)
                    if tables::is_css(&a.name)
                        && !tables::is_html_attr(&el.tag, &a.name)
                        && matches!(self.lookup(w), Some(K::Func)) =>
                {
                    Attr { val: Expr::Str(w.clone()), ..a }
                }
                _ => a,
            };
            let name = a.name.as_str();
            // `glass`: what is behind shows through, blurred and bent at the
            // edges. `glass=24` says how much blur; `glass=false` is none.
            // `group` marks an element whose state the ones inside it may follow (`in hover …`);
            // `group="card"` names it, for `in card hover …`.
            if name == "group" {
                match self.sval(&a.val) {
                    Some(SV::B(true)) => marks.push("hg".into()),
                    Some(SV::S(s))
                        if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
                    {
                        marks.push(format!("hg-{s}"))
                    }
                    _ => self.err(a.pos, "H043", "`group` is a lone word, or a plain name: `group=\"card\"`", None),
                }
                continue;
            }
            if name == "glass" {
                match self.sval(&a.val) {
                    Some(SV::B(false)) => {}
                    Some(SV::B(true)) => p.glass = Some("14".into()),
                    Some(SV::N(n)) => p.glass = Some(n),
                    _ => self.err(
                        a.pos,
                        "H041",
                        "`glass` is written alone, or with how much blur",
                        Some("glass, or glass=24"),
                    ),
                }
                continue;
            }
            // What opens a popover: a press (as it comes), "hover", or
            // "context" (the other mouse button, a long press).
            if el.tag == "popover" && name == "on" {
                match self.sval(&a.val) {
                    Some(SV::S(s)) if matches!(s.as_str(), "press" | "hover" | "context") => {
                        p.attrs.push(("data-on".into(), s))
                    }
                    _ => self.err(
                        a.pos,
                        "H041",
                        "this is not a way to open a popover",
                        Some("on=\"hover\" or on=\"context\"; a press opens it when nothing is said"),
                    ),
                }
                continue;
            }
            // Where a popover or a tip sits against its element.
            if matches!(el.tag.as_str(), "popover" | "tip") && name == "placement" {
                let side = match self.sval(&a.val) {
                    Some(SV::S(s)) => match s.as_str() {
                        "top" | "bottom" | "left" | "right" => Some(s),
                        "top-start" => Some("top span-right".into()),
                        "top-end" => Some("top span-left".into()),
                        "bottom-start" => Some("bottom span-right".into()),
                        "bottom-end" => Some("bottom span-left".into()),
                        "left-start" => Some("left span-bottom".into()),
                        "left-end" => Some("left span-top".into()),
                        "right-start" => Some("right span-bottom".into()),
                        "right-end" => Some("right span-top".into()),
                        _ => None,
                    },
                    _ => None,
                };
                match side {
                    Some(s) => {
                        // The gap is on the side that faces the element.
                        if s.starts_with("left") || s.starts_with("right") {
                            styles.retain(|(k, _)| k != "margin");
                            styles.push(("margin".into(), "0 6px".into()));
                        }
                        styles.retain(|(k, _)| k != "position-area");
                        styles.push(("position-area".into(), s));
                    }
                    None => {
                        let fix =
                            "placement=\"bottom-start\": top, bottom, left or right, with -start or -end if wanted";
                        self.err(a.pos, "H041", "this is not a placement", Some(fix));
                    }
                }
                continue;
            }
            // An icon's size is its width and its height; 1em if not said.
            if el.tag == "icon" && name == "size" {
                match self.sval(&a.val) {
                    Some(SV::S(s) | SV::N(s)) => {
                        p.attrs.push(("width".into(), s.clone()));
                        p.attrs.push(("height".into(), s));
                    }
                    _ => {
                        p.dyns.push(Dyn::Attr("width".into(), a.val.clone(), a.pos));
                        p.dyns.push(Dyn::Attr("height".into(), a.val, a.pos));
                    }
                }
                continue;
            }
            let own = match el.tag.as_str() {
                "camera" => matches!(name, "on" | "facing" | "scan"),
                // `video of=peer`: someone in a call (the runtime's `RTC`).
                "video" if el.attrs.iter().any(|a| a.name == "of") => matches!(name, "of" | "screen"),
                // An `audio` or a `video` led from the page (the runtime's `MEL`).
                "audio" | "video" => matches!(name, "playing" | "at" | "rate" | "volume" | "duration" | "ended"),
                // A canvas that shows layers: its size is the picture's, in pixels.
                // A canvas of boxes in space sizes itself from the page.
                "canvas" if el.attrs.iter().any(|a| a.name == "boxes" || a.name == "scene") => {
                    matches!(
                        name,
                        "boxes" | "scene" | "camera" | "view" | "tool" | "render" | "samples" | "sun" | "exposure"
                    )
                }
                "canvas" => {
                    el.attrs.iter().any(|a| a.name == "layers") && matches!(name, "layers" | "width" | "height")
                }
                "reel" => matches!(name, "clips" | "layers" | "sounds" | "at" | "playing" | "levels" | "frame"),
                "surface" => matches!(name, "draw" | "animate" | "gl" | "typed" | "composing" | "caret"),
                t => tables::widget(t).is_some_and(|w| w.props.iter().any(|(n, _)| *n == name)),
            };
            // `ref=name`: the element itself, kept in that state for `el.…` to read and move.
            let chords = name == "keys" && el.attrs.iter().any(|b| b.name == "key" || b.name == "keyup");
            // `drag=value` (and its `kind`) on what is carried; `takes` beside `dropped` on what receives.
            let said = |n: &str| el.attrs.iter().any(|b| b.name == n);
            let carried = name == "drag"
                || (name == "kind" && said("drag"))
                || (name == "takes" && (said("dropped") || said("over")))
                || (name == "swipes" && said("swipe"))
                || (name == "wheels" && said("wheel"))
                || (name == "seen-margin" && said("seen"));
            if own || name == "ref" || chords || carried {
                p.dyns.push(Dyn::Reel(a.name, a.val, a.pos));
            } else if tables::event(name).is_some() && !(name == "load" && tag != "img") {
                p.dyns.push(Dyn::Event(a.name, a.val, a.pos));
            } else if tables::is_html_attr(&el.tag, name) || tables::translate_attr(name, &a.val) {
                match self.sval(&a.val) {
                    Some(SV::B(false)) => {}
                    Some(SV::B(true)) => p.attrs.push((a.name, String::new())),
                    Some(SV::S(s) | SV::N(s)) if name == "class" => class = s,
                    // With routes, an address inside the app is a `#/…` link.
                    // (Not what the back end serves a kept file at, nor a link that says it leaves the app.)
                    Some(SV::S(s))
                        if self.routed
                            && tag == "a"
                            && name == "href"
                            && s.starts_with('/')
                            && !s.starts_with("/file/")
                            && stays(el) =>
                    {
                        // (Where routes are paths, from the page's root, its `<base href>`: `/` is `./`.)
                        let to = if self.paths {
                            let rest = s.trim_start_matches('/');
                            if rest.is_empty() || rest.starts_with(['?', '#']) {
                                format!("./{rest}")
                            } else {
                                rest.to_string()
                            }
                        } else {
                            format!("#{s}")
                        };
                        p.attrs.push((a.name, to))
                    }
                    Some(SV::S(s) | SV::N(s)) => p.attrs.push((a.name, s)),
                    None => p.dyns.push(Dyn::Attr(a.name, a.val, a.pos)),
                }
            } else if tables::is_css(name) {
                // `display=none`: on a style, `none` is the CSS keyword.
                let none = matches!(a.val, Expr::None).then(|| SV::S("none".into()));
                // (A colour role written bare is the role, even if the page has a state of that
                // name: `color=accent`. The state's own value is `color=(accent)`.)
                let role = match &a.val {
                    Expr::Id(n, _) if tables::takes_color(name) && tables::role(n).is_some() => Some(SV::S(n.clone())),
                    _ => None,
                };
                match none.or(role).or_else(|| self.sval(&a.val)) {
                    Some(v) => {
                        let v = self.style_val(name, v);
                        styles.retain(|(k, _)| k != name);
                        styles.push((a.name, v));
                    }
                    None => p.dyns.push(Dyn::Style(a.name, a.val, a.pos)),
                }
            } else if name == "swipes" {
                self.err(a.pos, "H181", NO_SWIPE.0, Some(NO_SWIPE.1));
            } else if name == "wheels" {
                self.err(a.pos, "H195", NO_WHEEL.0, Some(NO_WHEEL.1));
            } else if name == "seen-margin" {
                self.err(a.pos, "H219", NO_SEEN.0, Some(NO_SEEN.1));
            } else {
                let fix = tables::habit(name).map(|h| format!("write `{h}`"));
                self.err(a.pos, "H041", &format!("unknown attribute `{name}` on `{}`", el.tag), fix.as_deref());
            }
        }
        if let Some(blur) = &p.glass {
            // What the page did not say itself: the blur, a thin tint, a lit
            // rim and a soft shadow. This much needs no JavaScript.
            for (k, v) in [
                ("backdrop-filter", format!("blur({blur}px) saturate(1.7)")),
                ("background", "light-dark(#ffffff47,#2a2a3052)".to_string()),
                ("border", "1px solid light-dark(#ffffffa6,#ffffff2e)".to_string()),
                ("box-shadow", "inset 0 1px 0 #ffffff66,inset 0 -1px 1px #0000000f,0 10px 40px #00000029".to_string()),
            ] {
                if !styles.iter().any(|s| s.0 == k) && !p.dyns.iter().any(|d| matches!(d, Dyn::Style(n, ..) if n == k))
                {
                    styles.push((k.into(), v));
                }
            }
        }
        // A drawn widget with a handler for the keyboard takes it when pressed.
        let keyed = el.attrs.iter().any(|a| matches!(a.name.as_str(), "key" | "keyup" | "focus" | "blur"));
        let tabbed = p.attrs.iter().any(|a| a.0 == "tabindex")
            || p.dyns.iter().any(|d| matches!(d, Dyn::Attr(n, ..) if n == "tabindex"));
        if keyed && !tabbed && matches!(el.tag.as_str(), "canvas" | "surface" | "reel") {
            p.attrs.push(("tabindex".into(), "0".into()));
        }
        let mut classes: Vec<String> = styles.iter().map(|(k, v)| self.css.cls("", k, v)).collect();
        for (ps, attrs) in &el.pseudo {
            for a in attrs {
                let none = matches!(a.val, Expr::None).then(|| SV::S("none".into()));
                match (tables::is_css(&a.name), none.or_else(|| self.style_word(&a.val))) {
                    (true, Some(v)) => {
                        let v = self.style_val(&a.name, v);
                        classes.push(self.css.cls(ps, &a.name, &v));
                    }
                    // A value worked out when the page runs: the rule reads a custom property
                    // (one name for each state and style), which the element itself is given.
                    (true, None) if !matches!(a.val, Expr::Block(_)) => {
                        let words: Vec<&str> =
                            ps.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
                        let state = words.join("-");
                        let var = format!("--{state}-{}", a.name);
                        classes.push(self.css.cls(ps, &a.name, &format!("var({var})")));
                        p.dyns.push(Dyn::Var(var, a.name.clone(), a.val.clone(), a.pos));
                    }
                    _ => {
                        let fix =
                            format!("a style and its value: `{ps} background=card`, `{ps} opacity=(busy ? 0.5 : 1)`");
                        self.err(a.pos, "H043", &format!("`{ps}` takes style properties"), Some(&fix))
                    }
                }
            }
        }
        if !class.is_empty() {
            classes.push(class);
        }
        classes.append(&mut marks);
        p.class = classes.join(" ");
        let sized = |p: &Prep| {
            p.attrs.iter().any(|a| a.0 == "width")
                || p.dyns.iter().any(|d| matches!(d, Dyn::Attr(n, ..) if n == "width"))
        };
        if el.tag == "icon" && !sized(&p) {
            p.attrs.push(("width".into(), "1em".into()));
            p.attrs.push(("height".into(), "1em".into()));
        }
        // On macOS/iOS, prevent auto-capitalizing the first word by default while
        // keeping typo autocorrection active (authors can override `autocapitalize`
        // or pass `autocorrect=off spellcheck=false` for IDs / short names).
        if matches!(p.tag, "input" | "textarea") {
            let is_text_field = p.tag == "textarea"
                || !p.attrs.iter().any(|(k, v)| {
                    k == "type"
                        && matches!(
                            v.as_str(),
                            "checkbox"
                                | "radio"
                                | "range"
                                | "file"
                                | "hidden"
                                | "color"
                                | "date"
                                | "datetime-local"
                                | "month"
                                | "time"
                                | "week"
                                | "number"
                                | "submit"
                                | "reset"
                                | "button"
                                | "image"
                        )
                });
            let has_autocap = p.attrs.iter().any(|a| a.0 == "autocapitalize")
                || p.dyns.iter().any(|d| matches!(d, Dyn::Attr(n, ..) if n == "autocapitalize"));
            if is_text_field && !has_autocap {
                p.attrs.push(("autocapitalize".into(), "none".into()));
            }
        }
        Some(p)
    }

    /// The HTML of nodes that have nothing dynamic in them; `None` otherwise.
    pub fn html_nodes(&mut self, ns: &[Node]) -> Option<String> {
        let mut o = String::new();
        for n in ns {
            match n {
                Node::El(el) => o.push_str(&self.html_el(el)?),
                _ => return None,
            }
        }
        Some(o)
    }

    fn html_el(&mut self, el: &El) -> Option<String> {
        // (A `surface` is never plain HTML: it has a draw fn, or is told it needs one.)
        if el.tag.starts_with(char::is_uppercase)
            || matches!(el.tag.as_str(), "slot" | "popover" | "tip" | "camera" | "surface" | "root")
        {
            return None;
        }
        let p = self.prep(el)?;
        if !p.dyns.is_empty() || p.dyn_text.is_some() || p.glass.is_some() {
            return None;
        }
        let kids = self.html_nodes(&el.children)?;
        let mut o = open_tag(&p);
        if tables::VOID.contains(&p.tag) {
            return Some(o);
        }
        if let Some(t) = &p.text {
            o.push_str(&esc(t, false));
        }
        if let Some(r) = &p.raw {
            o.push_str(r);
        }
        o.push_str(&kids);
        o.push_str(&format!("</{}>", p.tag));
        Some(o)
    }

    fn frag(&mut self, ns: &[Node]) -> String {
        self.u("F");
        self.push();
        let mut s = String::from("()=>{const f=F();");
        self.nodes(ns, "f", &mut s);
        s.push_str("return f}");
        self.pop();
        s
    }

    pub fn nodes(&mut self, ns: &[Node], parent: &str, out: &mut String) {
        for (i, n) in ns.iter().enumerate() {
            // (Where it was written, for the source maps: `srcmap.rs`.)
            let at = match n {
                Node::El(el) => Some(el.pos),
                Node::Task(_, pos) | Node::Let(_, _, pos) | Node::If(_, _, _, pos) => Some(*pos),
                Node::Timer { pos, .. }
                | Node::Watch { pos, .. }
                | Node::Shortcut { pos, .. }
                | Node::Route { pos, .. }
                | Node::For { pos, .. } => Some(*pos),
                Node::Start(_) => None,
            };
            if let Some(p) = at {
                out.push_str(&crate::srcmap::at(p));
            }
            match n {
                Node::El(el) => self.el(el, parent, out),
                Node::Task(body, pos) => {
                    let b = self.handler(&Expr::Block(body.clone()), None, *pos);
                    out.push_str(&format!("{{{b}}}"));
                }
                Node::Timer { every, ms, body, pos } => {
                    self.pos = *pos;
                    self.u("EV");
                    let ms = self.read(ms);
                    let b = self.handler(&Expr::Block(body.clone()), None, *pos);
                    out.push_str(&format!("EV({},{ms},()=>{{{b}}});", *every as u8));
                }
                Node::Watch { on, body, pos } => {
                    let w = self.watch(on, body, *pos);
                    out.push_str(&w);
                }
                // `shortcut`: heard by the window, and placed by a mark in the page, which says
                // whether it is in a dialog or a popover (the runtime's `KS`).
                Node::Shortcut { chords, act, fields, pos } => {
                    self.u("KS");
                    let b = self.handler(act, None, *pos);
                    out.push_str(&format!("KS({parent},{},{},()=>{{{b}}});", json_str(chords), *fields as u8));
                }
                Node::Start(name) => out.push_str(&format!("${name}();")),
                Node::Let(name, e, pos) => {
                    self.pos = *pos;
                    let d = self.derive_part();
                    let v = self.read(e);
                    // (A record on its own would be read as a block.)
                    let v = if v.starts_with('{') { format!("({v})") } else { v };
                    let srcs = self.srcs(e);
                    out.push_str(&format!("const ${name}={d}(()=>{v});"));
                    self.bind(name, K::Derive(srcs));
                }
                Node::Route { .. } => {
                    // The group was emitted at its first route.
                    if i > 0 && matches!(ns[i - 1], Node::Route { .. }) {
                        continue;
                    }
                    self.u("RS");
                    self.u("F");
                    let mut arms = Vec::new();
                    // (A route that says its title or description: the tab and the page's description
                    // follow it, and `share()` shares its own address: runtime/page/routes.mote, `RTH`.)
                    let mut heads = false;
                    for r in &ns[i..] {
                        let Node::Route { pattern, attrs, body, pos } = r else { break };
                        let said = |n: &str| {
                            attrs.iter().find(|a| a.name == n).and_then(|a| match &a.val {
                                Expr::Str(s) => Some(s.clone()),
                                _ => None,
                            })
                        };
                        let head = if attrs.is_empty() {
                            String::new()
                        } else {
                            heads = true;
                            let mut h = vec!["s:1".to_string()];
                            if let Some(t) = said("title") {
                                h.push(format!("t:{}", json_str(&t)));
                            }
                            if let Some(d) = said("description") {
                                h.push(format!("d:{}", json_str(&d)));
                            }
                            format!(",{{{}}}", h.join(","))
                        };
                        let shown = self.usage_route(pattern);
                        if let Some(&route_idx) = self.split_plan.by_pos.get(pos) {
                            self.u("RSL");
                            let rinfo = self.split_plan.routes[route_idx].clone();
                            let saved_used = std::mem::take(&mut self.used);
                            let saved_in_comp = std::mem::replace(&mut self.in_comp, 0);
                            let saved_scopes = if saved_in_comp > 0 { Some(self.swap_top_scope(None)) } else { None };
                            let owned_asts: Vec<crate::ast::Item> =
                                self.split_items
                                    .iter()
                                    .filter(|it| match it {
                                        crate::ast::Item::Func { name, .. }
                                        | crate::ast::Item::Component { name, .. } => rinfo.owned_items.contains(name),
                                        _ => false,
                                    })
                                    .cloned()
                                    .collect();
                            let mut owned_code = String::new();
                            self.emit_fns_and_comps(&owned_asts, false, &mut owned_code);
                            self.pos = *pos;
                            self.push();
                            let mut params = Vec::new();
                            for name in route_params(pattern) {
                                self.bind(name, K::Local(Vec::new()));
                                params.push(format!("{name}:${name}"));
                            }
                            let mut b = String::new();
                            self.nodes(body, "f", &mut b);
                            self.pop();
                            if let Some(sc) = saved_scopes {
                                self.swap_top_scope(Some(sc));
                            }
                            self.in_comp = saved_in_comp;
                            let chunk_used = std::mem::replace(&mut self.used, saved_used);
                            let chunk_id = self.split_chunks.len();
                            self.split_chunks.push(crate::split::ChunkDraft {
                                slug: rinfo.slug,
                                is_home: rinfo.is_home,
                                owned_code,
                                params_js: format!("{{{}}}", params.join(",")),
                                shown_js: shown,
                                body_js: b,
                                used: chunk_used,
                            });
                            let head_arg = if head.is_empty() { ",0".to_string() } else { head };
                            arms.push(format!(
                                "[{},()=>RSL(\"__MOTE_CHUNK_{chunk_id}__\",__M){head_arg},1]",
                                json_str(pattern),
                            ));
                            continue;
                        }
                        self.pos = *pos;
                        self.push();
                        let mut params = Vec::new();
                        for name in route_params(pattern) {
                            self.bind(name, K::Local(Vec::new()));
                            params.push(format!("{name}:${name}"));
                        }
                        let mut b = String::new();
                        self.nodes(body, "f", &mut b);
                        self.pop();
                        arms.push(format!(
                            "[{},({{{}}})=>{{{shown}const f=F();{b}return f}}{head}]",
                            json_str(pattern),
                            params.join(",")
                        ));
                    }
                    if heads {
                        self.u("RTH");
                        let app = if self.app_head.is_empty() { "{}" } else { self.app_head.as_str() };
                        out.push_str(&format!("RS({parent},[{}],{app});", arms.join(",")));
                    } else {
                        out.push_str(&format!("RS({parent},[{}]);", arms.join(",")));
                    }
                }
                // `try` … `else err` …: built in a guard (runtime/page/try.mote). The `else` part is a fn
                // of the failure and of `again`: `err` is its words, and `err.kind` and the rest are
                // the failure's (held as `$err$f`, as `else err => …` holds it).
                Node::If(Expr::Call(f, args), then, els, pos) if matches!(&**f, Expr::Id(n, _) if n == "try$") => {
                    self.pos = *pos;
                    self.u("TRY");
                    let t = self.frag(then);
                    let e = if els.is_empty() {
                        "0".to_string()
                    } else {
                        self.u("ER");
                        self.u("F");
                        self.push();
                        let name = match args.first() {
                            Some(Expr::Str(n)) if !n.is_empty() => Some(n.clone()),
                            _ => None,
                        };
                        let mut s = String::from("(x,$again)=>{");
                        if let Some(n) = &name {
                            self.bind(n, K::Local(Vec::new()));
                            self.fail_vars.push((n.clone(), true));
                            s.push_str(&format!("const ${n}=ER(x),${n}$f=x;"));
                        }
                        self.bind("again", K::Func);
                        s.push_str("const f=F();");
                        self.nodes(els, "f", &mut s);
                        s.push_str("return f}");
                        if name.is_some() {
                            self.fail_vars.pop();
                        }
                        self.pop();
                        s
                    };
                    out.push_str(&format!("TRY({parent},{t},{e},{});", u8::from(self.dev)));
                }
                Node::If(c, then, els, pos) => {
                    self.pos = *pos;
                    self.u("I");
                    let c = self.body(c);
                    let t = self.frag(then);
                    let e = if els.is_empty() { "0".to_string() } else { self.frag(els) };
                    out.push_str(&format!("I({parent},()=>{c},{t},{e});"));
                }
                Node::For { var, idx, iter, key, virt, body, pos } => {
                    self.pos = *pos;
                    self.u(if virt.is_some() { "VR" } else { "L" });
                    self.u("F");
                    let it = self.read(iter);
                    let srcs = self.srcs(iter);
                    let ix = idx.clone().unwrap_or_else(|| "_i".into());
                    let k = match key {
                        Some(k) => {
                            self.push();
                            self.bind(var, K::Local(srcs.clone()));
                            self.bind(&ix, K::Local(Vec::new()));
                            let k = self.body(k);
                            self.pop();
                            format!("(${var},${ix})=>{k}")
                        }
                        None => "0".into(),
                    };
                    self.push();
                    self.bind(var, K::Item(srcs.clone()));
                    self.bind(&ix, K::Item(Vec::new()));
                    let mut row = String::new();
                    self.nodes(body, "f", &mut row);
                    self.pop();
                    let row = format!("(${var},${ix})=>{{const f=F();{row}return f}}");
                    match virt {
                        None => out.push_str(&format!("L({parent},()=>{it},{k},{row});")),
                        // Its size (none: measured), the rows that head a group, and its place in the source
                        // (what its place on the page is kept under, for coming back to it).
                        Some(v) => {
                            let size = match &v.size {
                                Some(e) => format!("()=>{}", self.body(e)),
                                None => "0".into(),
                            };
                            let sticky = match &v.sticky {
                                Some(e) => {
                                    self.push();
                                    self.bind(var, K::Local(srcs.clone()));
                                    self.bind(&ix, K::Local(Vec::new()));
                                    let e = self.body(e);
                                    self.pop();
                                    format!("(${var},${ix})=>{e}")
                                }
                                None => "0".into(),
                            };
                            let id = json_str(&format!("{}:{}", pos.0, pos.1));
                            // (Over a `live` value kept a window at a time: each row it draws tells the value its place.)
                            // (And a place not come yet has a key of its own.)
                            let (k, row) = match iter {
                                Expr::Id(n, _)
                                    if self.windowed.contains(n)
                                        && matches!(self.lookup(n), Some(K::Derive(s)) if s.is_empty()) =>
                                {
                                    self.u("WV");
                                    let measured = u8::from(v.size.is_none());
                                    (
                                        if k == "0" { k } else { format!("WVK(${n},{k},{measured})") },
                                        format!("WVD(${n},{row})"),
                                    )
                                }
                                _ => (k, row),
                            };
                            out.push_str(&format!("VR({parent},()=>{it},{k},{row},{size},{sticky},{id});"));
                        }
                    }
                }
            }
        }
    }

    /// `root density=density zoom=1.1 var-brand=brand motion="less"`: values of the whole page, on its
    /// root element. A CSS property is a style there; `var-name` is the custom property `--name`,
    /// which any style may read (`color="var(--brand)"`); any other name is a value that style lines
    /// in any file can ask about: `in root[density=compact] padding=2`.
    fn root(&mut self, el: &El, out: &mut String) {
        if el.text.is_some() || !el.children.is_empty() || !el.pseudo.is_empty() {
            let fix = "root density=density zoom=1.1 var-brand=brand: values only; elements read them with `in root[density=compact] …`";
            self.err(
                el.pos,
                "H043",
                "`root` sets values of the whole page: it shows nothing and has nothing under it",
                Some(fix),
            );
        }
        if self.in_comp > 0 {
            let fix = "write it at the top of a file, outside any component: it is the page's, not a part's";
            self.err(el.pos, "H043", "`root` is not written inside a component", Some(fix));
        }
        self.u("RO");
        self.u("core");
        for a in &el.attrs {
            self.pos = a.pos;
            let name = a.name.as_str();
            if tables::event(name).is_some()
                || matches!(a.val, Expr::Block(_))
                || matches!(name, "id" | "class" | "ref")
            {
                let msg = format!("`root` takes values, and `{name}` is not one");
                self.err(a.pos, "H043", &msg, Some("root density=density var-brand=brand zoom=1.1"));
                continue;
            }
            if name == "motion" {
                self.root_motion = true;
                if let Expr::Str(s) = &a.val {
                    if !matches!(s.as_str(), "less" | "full" | "system" | "") {
                        let msg = format!("`motion=\"{s}\"` is not a say about motion");
                        self.err(a.pos, "H043", &msg, Some("motion=\"less\" (nothing eases or animates), \"full\" (also where the system asks for less), \"system\" (unsaid: as the system asks)"));
                    }
                }
            }
            // Work that is not saved: asked about before the page is left (runtime/page/routes.mote, UNS).
            if name == "unsaved" {
                self.u("UNS");
                let e = self.read(&a.val);
                out.push_str(&format!("E(()=>UNS({e}));"));
                continue;
            }
            // The page's title, description, share picture, and icon badge: the runtime's `TTL`.
            if matches!(name, "title" | "badge" | "description" | "image") {
                self.u("TTL");
                let e = self.read(&a.val);
                let call = match name {
                    "title" => "TTL",
                    "badge" => "BDG",
                    "image" => "OGI",
                    _ => "DSC",
                };
                out.push_str(&format!("E(()=>{call}({e}));"));
                continue;
            }
            // The page's language, which way its words run, and whether a translator may change
            // them: HTML's own attributes on the root, not values (`root lang=locale`).
            if matches!(name, "lang" | "dir" | "translate") {
                let e = match &a.val {
                    Expr::Bool(b) if name == "translate" => json_str(if *b { "yes" } else { "no" }),
                    Expr::Id(w, _) if self.lookup(w).is_none() && tables::keyword(name, w) => json_str(w),
                    v => self.read(v),
                };
                out.push_str(&format!("E(()=>ROH({},{e}));", json_str(name)));
                continue;
            }
            if let Some(var) = name.strip_prefix("var-") {
                let color = true;
                let e = self.roleize(&a.val, color);
                let e = self.read(&e);
                out.push_str(&format!("E(()=>ROS({},{e}));", json_str(&format!("--{var}"))));
            } else if tables::is_css(name) {
                let e = self.roleize(&a.val, tables::takes_color(name));
                let e = self.read(&e);
                let val = if tables::unitless(name) {
                    e
                } else {
                    self.u("PX");
                    format!("PX({e})")
                };
                out.push_str(&format!("E(()=>ROS({},{val}));", json_str(name)));
            } else {
                let e = self.read(&a.val);
                out.push_str(&format!("E(()=>ROA({},{e}));", json_str(name)));
            }
        }
    }

    fn el(&mut self, el: &El, parent: &str, out: &mut String) {
        if el.tag.starts_with(char::is_uppercase) {
            // Where `re`'s engine is a file of the build (lazy.rs): a component whose own code
            // can run a pattern is drawn once the engine is here (at once, when it is), and one
            // that draws such a component asks for it now.
            // (The charsets battery likewise, for a `b.text` that can read a legacy multi-byte
            // set; a component that needs both is drawn once both are here.)
            let (re, cs) = (self.re_gate.contains(&el.tag), self.cs_gate.contains(&el.tag));
            if !std::mem::take(&mut self.re_open) && (re || cs) {
                self.u("I");
                let here = match (re, cs) {
                    (true, false) => {
                        self.u("REQ");
                        "REQ"
                    }
                    (false, true) => {
                        self.u("CSQ");
                        "CSQ"
                    }
                    _ => {
                        self.u("REQ");
                        self.u("CSQ");
                        "()=>REQ()&CSQ()"
                    }
                };
                self.re_open = true;
                let drawn = self.frag(&[Node::El(el.clone())]);
                self.re_open = false;
                out.push_str(&format!("I({parent},{here},{drawn},0);"));
                return;
            }
            if self.re_warm.contains(&el.tag) {
                self.u("REQ");
                out.push_str("REP();");
            }
            if self.cs_warm.contains(&el.tag) {
                self.u("CSQ");
                out.push_str("CSP();");
            }
            return self.instance(el, parent, out);
        }
        if el.tag == "root" {
            return self.root(el, out);
        }
        if el.tag == "slot" {
            // Where a component shows the children it was given.
            if self.in_comp == 0 {
                self.err(el.pos, "H048", "`slot` belongs inside a `component`: it is where the children go", None);
            }
            out.push_str(&format!("{parent}.append(p._?.()??\"\");"));
            return;
        }
        let errs = self.errs.len();
        if let Some(h) = self.html_el(el) {
            self.u("H");
            out.push_str(&format!("{parent}.append(H({}));", json_str(&h)));
            return;
        }
        // `html_el` reported this element's errors; `prep` would repeat them.
        self.errs.truncate(errs);
        let Some(p) = self.prep(el) else { return };
        let v = self.fresh();
        self.u("el");
        let attrs = if p.attrs.is_empty() {
            "0".to_string()
        } else {
            let fs: Vec<String> = p.attrs.iter().map(|(k, v)| format!("{}:{}", json_str(k), json_str(v))).collect();
            format!("{{{}}}", fs.join(","))
        };
        let mut args = vec![
            json_str(p.tag),
            if p.class.is_empty() { "0".into() } else { json_str(&p.class) },
            attrs,
            p.text.as_ref().map(|t| json_str(t)).unwrap_or("0".into()),
        ];
        while args.last().is_some_and(|a| a == "0") {
            args.pop();
        }
        match &p.raw {
            // An icon is parsed from its markup: that is what makes it an SVG.
            Some(raw) => {
                self.u("H");
                let h = format!("{}{raw}</{}>", open_tag(&p), p.tag);
                out.push_str(&format!("const {v}=H({}).firstChild;", json_str(&h)));
            }
            None => out.push_str(&format!("const {v}=el({});", args.join(","))),
        }
        if let Some(t) = &p.dyn_text {
            self.pos = el.pos;
            let tv = self.fresh();
            let e = self.read(t);
            self.u("tx");
            self.u("T");
            self.u("core");
            out.push_str(&format!("const {tv}=tx(\"\");{v}.append({tv});E(()=>T({tv},{e}));"));
        }
        // Children first: a `select`'s value needs its options to exist.
        self.push();
        self.nodes(&el.children, &v, out);
        self.pop();
        let drag = held_pointer(p.dyns.iter().filter_map(|d| match d {
            Dyn::Event(n, e, pos) => Some((n, e, *pos)),
            _ => None,
        }));
        for d in &p.dyns {
            self.u("core");
            match d {
                Dyn::Style(prop, e, pos) => {
                    self.pos = *pos;
                    let e = self.roleize(e, tables::takes_color(prop));
                    let e = self.read(&e);
                    let val = if tables::unitless(prop) {
                        e
                    } else {
                        self.u("PX");
                        format!("PX({e})")
                    };
                    out.push_str(&format!("E(()=>{{{v}.style.setProperty({},{val})}});", json_str(prop)));
                }
                // The same, into the custom property a conditional line's rule reads.
                Dyn::Var(var, prop, e, pos) => {
                    self.pos = *pos;
                    let e = self.roleize(e, tables::takes_color(prop));
                    let e = self.read(&e);
                    let val = if tables::unitless(prop) {
                        e
                    } else {
                        self.u("PX");
                        format!("PX({e})")
                    };
                    out.push_str(&format!("E(()=>{{{v}.style.setProperty({},{val})}});", json_str(var)));
                }
                Dyn::Attr(name, e, pos) => {
                    self.pos = *pos;
                    let val = self.read(e);
                    if name == "class" {
                        let pre = if p.class.is_empty() { String::new() } else { format!("{} ", p.class) };
                        out.push_str(&format!("E(()=>{{{v}.className={}+({val}??\"\")}});", json_str(&pre)));
                        continue;
                    }
                    // A `popover` may be opened by a value too, and says when it closes.
                    if el.tag == "popover" && name == "open" {
                        self.u("PO");
                        out.push_str(&format!("E(()=>PS({v},{val}));"));
                        if self.assignable(e) {
                            self.u("O");
                            let set = Stmt::Assign(e.clone(), "=", Expr::Raw("e.newState==\"open\"".into()), *pos);
                            let body = self.handler(&Expr::Block(vec![set]), None, *pos);
                            out.push_str(&format!("O({v},\"toggle\",e=>{{{body}}});"));
                        }
                        continue;
                    }
                    // A `dialog` is opened over the page, and says when it is closed.
                    if p.tag == "dialog" && name == "open" {
                        self.u("DG");
                        self.dialogs = true;
                        out.push_str(&format!("E(()=>DG({v},{val}));"));
                        if self.assignable(e) {
                            let set = Stmt::Assign(e.clone(), "=", Expr::Raw("false".into()), *pos);
                            let body = self.handler(&Expr::Block(vec![set]), None, *pos);
                            out.push_str(&format!("DGC({v},()=>{{{body}}});"));
                        }
                        continue;
                    }
                    self.u("A");
                    let val = if self.routed && p.tag == "a" && name == "href" && stays(el) && self.paths {
                        self.u("RTP");
                        format!("RTPH({val})")
                    } else if self.routed && p.tag == "a" && name == "href" && stays(el) {
                        self.u("HR");
                        format!("HR({val})")
                    } else if name == "spellcheck" {
                        format!("((v=>typeof v==\"boolean\"?String(v):v)({val}))")
                    } else {
                        val
                    };
                    out.push_str(&format!("E(()=>A({v},{},{val}));", json_str(name)));
                    let field = matches!(p.tag, "input" | "textarea" | "select");
                    if field && (name == "value" || name == "checked") && self.assignable(e) {
                        self.u("O");
                        self.u("P");
                        let ev = if name == "value" { "input" } else { "change" };
                        // A field gives text; state that holds a number gets a number.
                        self.u("CV");
                        let set = Stmt::Assign(e.clone(), "=", Expr::Raw(format!("CV({val},P({v}))")), *pos);
                        let body = self.handler(&Expr::Block(vec![set]), None, *pos);
                        out.push_str(&format!("O({v},\"{ev}\",()=>{{{body}}});"));
                    }
                }
                // The pointer from its press to its end, in one: the runtime's `PCD`.
                Dyn::Event(name, ..) if drag.iter().any(|(n, ..)| n == name) => {
                    if drag[0].0 == *name {
                        let code = self.drags(&v, &drag);
                        out.push_str(&code);
                    }
                }
                Dyn::Event(name, e, pos) => {
                    let said = |n: &str| {
                        p.dyns.iter().find_map(|d| match d {
                            Dyn::Reel(m, e, _) if m == n => Some(e.clone()),
                            _ => None,
                        })
                    };
                    let on = Listen {
                        tag: Some(p.tag),
                        // What is inside an editor, a terminal or a flow is the widget's own.
                        widget: tables::widget(&el.tag).is_some(),
                        swipes: said("swipes"),
                        wheels: said("wheels"),
                        margin: said("seen-margin"),
                        free: own_touch(&el.attrs),
                        chords: said("keys"),
                        takes: said("takes"),
                        plain: el.children.is_empty() && matches!(p.tag, "button" | "a" | "summary" | "label"),
                    };
                    let code = self.listen(&v, name, e, *pos, &on);
                    out.push_str(&code);
                }
                // `ref=name`: the element goes into that state as soon as it is made.
                Dyn::Reel(name, e, pos) if name == "ref" => {
                    let set = Stmt::Assign(e.clone(), "=", Expr::Raw(v.clone()), *pos);
                    let body = self.handler(&Expr::Block(vec![set]), None, *pos);
                    out.push_str(&format!("{body};"));
                }
                // `drag=value`: it can be picked up and carried to what says `dropped=`.
                Dyn::Reel(name, e, pos) if name == "drag" => {
                    self.pos = *pos;
                    let kind = p.dyns.iter().find_map(|d| match d {
                        Dyn::Reel(n, e, _) if n == "kind" => Some(e.clone()),
                        _ => None,
                    });
                    let code = self.carried(&v, e, kind.as_ref());
                    out.push_str(&code);
                }
                Dyn::Reel(name, e, pos) if name == "icon" => {
                    self.pos = *pos;
                    self.u("IC");
                    self.icon_table = true;
                    let name = self.read(e);
                    out.push_str(&format!("E(()=>IC({v},{name}));"));
                }
                Dyn::Reel(..) => {}
            }
        }
        if el.tag == "reel" {
            self.reel(&p, &v, el.pos, out);
        }
        // A surface: its `draw` fn is called with a pen and the size, again whenever
        // what it reads changes or the element's size does, and every frame while `animate`.
        if el.tag == "surface" {
            self.u("SF");
            let part = |g: &mut Self, name: &str| {
                let found = p.dyns.iter().find_map(|d| match d {
                    Dyn::Reel(n, e, pos) if n == name => Some((e.clone(), *pos)),
                    _ => None,
                });
                found.map(|(e, pos)| {
                    g.pos = pos;
                    g.body(&e)
                })
            };
            match part(self, "draw") {
                Some(f) => {
                    let an = part(self, "animate").map(|a| format!("()=>{a}")).unwrap_or("0".into());
                    // `surface gl`: the pen is WebGL 2 (`gl.…`), not the 2D one (`draw.…`).
                    let gl = p.dyns.iter().any(|d| matches!(d, Dyn::Reel(n, ..) if n == "gl"));
                    if gl {
                        self.u("GLS");
                    }
                    out.push_str(&format!("{}({v},{f},{an});", if gl { "GLS" } else { "SF" }));
                    // `typed=`: the surface takes the keyboard, and hands over what is typed, composed
                    // (`composing=`) or pasted; `caret=` is where the page draws its caret.
                    let hear = |g: &mut Self, name: &str| {
                        let found = p.dyns.iter().find_map(|d| match d {
                            Dyn::Reel(n, e, pos) if n == name => Some((e.clone(), *pos)),
                            _ => None,
                        });
                        found.map(|(e, pos)| format!("w=>{{{}}}", g.handler(&e, Some("w"), pos)))
                    };
                    match hear(self, "typed") {
                        Some(typed) => {
                            let composing = hear(self, "composing").unwrap_or("0".into());
                            let caret = part(self, "caret").map(|c| format!("()=>({c})")).unwrap_or("0".into());
                            self.u("SFT");
                            out.push_str(&format!("SFT({v},{typed},{composing},{caret});"));
                        }
                        None => {
                            if let Some(pos) = p.dyns.iter().find_map(|d| match d {
                                Dyn::Reel(n, _, pos) if n == "composing" || n == "caret" => Some(*pos),
                                _ => None,
                            }) {
                                self.err(pos, "H098", "`composing` and `caret` go with `typed=`: the action handed what is typed on the surface", Some("`surface draw=page typed=wrote`, with `action wrote(words: string)`"));
                            }
                        }
                    }
                }
                None => self.err(el.pos, "H098", "a `surface` needs `draw=`: the fn that draws it", Some("`surface draw=paintIt`, with `fn paintIt(g: pen, size: {width: number, height: number, time: number})`")),
            }
        }
        if el.tag == "camera" {
            self.camera(&p, &v, out);
        }
        // `video of=peer`: the peer's camera, or (`screen`) what they share.
        if el.tag == "video" {
            let of = p.dyns.iter().find_map(|d| match d {
                Dyn::Reel(n, e, pos) if n == "of" => Some((e.clone(), *pos)),
                _ => None,
            });
            if let Some((e, pos)) = of {
                self.pos = pos;
                self.u("RTC");
                self.rtc = true;
                let screen = p.dyns.iter().any(|d| matches!(d, Dyn::Reel(n, Expr::Bool(true), _) if n == "screen"));
                let read = self.read(&e);
                out.push_str(&format!("RTCV({v},()=>{read},{});", screen as u8));
            }
        }
        if matches!(el.tag.as_str(), "audio" | "video") {
            self.media(&p, &v, out);
        }
        // A widget: its own attributes go to the runtime as getters, and as
        // setters where the page's expression can be assigned.
        if let Some(w) = tables::widget(&el.tag) {
            self.u(w.sec);
            // A chart of a rarer layout brings that battery; so does a kind worked out as it runs.
            if w.sec == "CH" {
                // (What the chart's part uses: `fmt` and `time` write its words, `U` reads untracked.)
                for p in ["FM", "TI", "U"] {
                    self.u(p);
                }
                let kind = el.attrs.iter().find(|a| a.name == "kind").map(|a| &a.val);
                if match kind {
                    Some(Expr::Str(k)) => tables::chart_rare(k),
                    Some(_) => true,
                    None => false,
                } {
                    self.chart_layouts = true;
                }
            }
            // A letter is cleaned by the `html` battery, in the worker pool.
            if w.sec == "HF" {
                self.u("HT");
                self.off_used = true;
                self.batteries.insert("html");
            }
            // The editor colours its text with the `syntax` battery, in the worker pool.
            if w.sec == "ED" {
                self.u("SY");
                self.off_used = true;
                self.batteries.insert("syntax");
            }
            // What the runtime draws follows the page's colours: every role
            // goes out as a variable, used by the page's own markup or not.
            for r in ["fg", "bg", "dim", "card", "line", "accent", "danger", "ok", "warn"] {
                self.css.roles.insert(r.into());
            }
            if w.sec == "RX" {
                self.richtext_said(el);
                if el.attrs.iter().any(|a| a.name == "log") {
                    self.u("RXL");
                }
                // A paste of HTML is cleaned by the `html` battery first, in the worker pool.
                self.u("HT");
                self.off_used = true;
                self.batteries.insert("html");
            }
            let mut gets = Vec::new();
            let mut sets = Vec::new();
            for d in &p.dyns {
                if let Dyn::Reel(n, e, pos) = d {
                    self.pos = *pos;
                    // A handler the widget calls itself, with what it hands over (`w`).
                    if w.props.iter().any(|(name, kind)| name == n && *kind == 'h') {
                        gets.push(format!("{n}:w=>{{{}}}", self.handler(e, Some("w"), *pos)));
                        continue;
                    }
                    gets.push(format!("{n}:()=>{}", self.body(e)));
                    if self.assignable(e) {
                        let set = Stmt::Assign(e.clone(), "=", Expr::Raw("v".into()), *pos);
                        let body = self.handler(&Expr::Block(vec![set]), None, *pos);
                        sets.push(format!("{n}:v=>{{{body}}}"));
                    }
                }
            }
            // (An `htmlframe` with a `link=` of the page's leaves links to it.)
            if w.sec == "HF" && p.dyns.iter().any(|d| matches!(d, Dyn::Event(n, ..) if n == "link")) {
                gets.push("linked:()=>1".into());
            }
            out.push_str(&format!("{}({v},{{{}}},{{{}}});", w.sec, gets.join(","), sets.join(",")));
        }
        // Things in space: `boxes=` (a list of boxes) or `scene=` (meshes, groups, lights).
        if el.tag == "canvas" && p.dyns.iter().any(|d| matches!(d, Dyn::Reel(n, ..) if n == "boxes" || n == "scene")) {
            self.u("BX");
            let mut parts = Vec::new();
            for name in ["boxes", "view", "tool"] {
                let found = p.dyns.iter().find_map(|d| match d {
                    Dyn::Reel(n, e, pos) if n == name || (name == "boxes" && n == "scene") => Some((e.clone(), *pos)),
                    _ => None,
                });
                parts.push(match found {
                    Some((e, pos)) => {
                        self.pos = pos;
                        format!("()=>{}", self.body(&e))
                    }
                    None => {
                        if name == "tool" {
                            "()=>\"orbit\"".into()
                        } else {
                            "()=>\"iso\"".into()
                        }
                    }
                });
            }
            // The lit picture: only a canvas that says `render` carries the tracer.
            let said = |n: &str| p.dyns.iter().any(|d| matches!(d, Dyn::Reel(m, ..) if m == n));
            if said("render") {
                self.u("BT");
                let mut opts = Vec::new();
                let mut render = String::from("()=>\"plain\"");
                for name in ["render", "samples", "sun", "exposure"] {
                    let found = p.dyns.iter().find_map(|d| match d {
                        Dyn::Reel(n, e, pos) if n == name => Some((e.clone(), *pos)),
                        _ => None,
                    });
                    if let Some((e, pos)) = found {
                        self.pos = pos;
                        let read = self.body(&e);
                        if name == "render" {
                            render = format!("()=>{read}");
                        } else {
                            opts.push(format!("{name}:{read}"));
                        }
                    }
                }
                parts.push(render);
                parts.push(format!("()=>({{{}}})", opts.join(",")));
                parts.push("BT".into());
            }
            // `camera=`: where the eye is, said outright.
            let camera = p.dyns.iter().find_map(|d| match d {
                Dyn::Reel(n, e, pos) if n == "camera" => Some((e.clone(), *pos)),
                _ => None,
            });
            if let Some((e, pos)) = camera {
                while parts.len() < 6 {
                    parts.push("0".into());
                }
                self.pos = pos;
                parts.push(format!("()=>{}", self.body(&e)));
            }
            out.push_str(&format!("BX({v},{});", parts.join(",")));
        }
        if el.tag == "canvas" && p.dyns.iter().any(|d| matches!(d, Dyn::Reel(n, ..) if n == "layers")) {
            self.u("PA");
            let mut parts = Vec::new();
            for name in ["layers", "width", "height"] {
                let found = p.dyns.iter().find_map(|d| match d {
                    Dyn::Reel(n, e, pos) if n == name => Some((e.clone(), *pos)),
                    _ => None,
                });
                parts.push(match found {
                    Some((e, pos)) => {
                        self.pos = pos;
                        format!("()=>{}", self.body(&e))
                    }
                    None => "()=>300".into(),
                });
            }
            out.push_str(&format!("PV({v},{});", parts.join(",")));
        }
        // Where the browser can, glass also bends what is behind its edges.
        if let Some(blur) = &p.glass {
            self.u("GL");
            out.push_str(&format!("GL({v},{blur});"));
        }
        out.push_str(&format!("{parent}.append({v});"));
        if matches!(el.tag.as_str(), "popover" | "tip") {
            self.u("PO");
            out.push_str(&format!("PO({v},{});", (el.tag == "tip") as u8));
        }
    }

    /// `drag=value` on `v`: what is carried is read when the drag starts.
    fn carried(&mut self, v: &str, value: &Expr, kind: Option<&Expr>) -> String {
        self.u("DD");
        let val = self.read(value);
        // (A record written out is `()=>({…})`: a bare brace would be a block.)
        let val = if val.starts_with('{') { format!("({val})") } else { val };
        let kind = kind.map(|k| format!(",()=>{}", self.body(k))).unwrap_or_default();
        format!("DD({v},()=>{val}{kind});")
    }

    /// What a `richtext` is given that can be refused as the program is built: a document that
    /// nothing would keep (`H400`), a tool it has not (`H401`), a list of edits with nothing to
    /// send this editor's to it, or the other way round (`H500`).
    fn richtext_said(&mut self, el: &El) {
        let said = |n: &str| el.attrs.iter().find(|a| a.name == n);
        match (said("log"), said("send")) {
            (Some(a), None) => {
                let msg = "the `richtext` takes others' edits from `log=`, and nothing sends its own: they would never reach the others";
                let fix = "hear them with `send=`: `richtext log=entries send=post`, where `post` seals the unit and stores it";
                self.err(a.pos, "H500", msg, Some(fix));
            }
            (None, Some(a)) => {
                let msg = "the `richtext` sends its edits with `send=`, and has no `log=` to take them back from: it would send one and wait for ever";
                let fix = "give it the list the server keeps: `richtext log=entries send=post`";
                self.err(a.pos, "H500", msg, Some(fix));
            }
            _ => {}
        }
        if let Some(a) = said("value") {
            let heard = ["input", "change", "edit"].iter().any(|n| said(n).is_some());
            if !self.assignable(&a.val) && !heard {
                let msg = "the `richtext`'s `value=` cannot be written, and nothing hears its edits: every edit would be lost";
                let fix = "give it a state (`state doc: json = none`, `richtext value=doc`), or hear it: `input=`, `change=` or `edit=`";
                self.err(a.pos, "H400", msg, Some(fix));
            }
        }
        if let Some(Attr { val: Expr::Str(t), pos, .. }) = said("tools") {
            for word in t.split_whitespace() {
                if word != "|" && !tables::RICHTEXT_TOOLS.contains(&word) {
                    let msg = format!("`{word}` is not a tool of the `richtext`'s toolbar");
                    let fix = format!("one of {}, and `|` between groups", tables::RICHTEXT_TOOLS.join(", "));
                    self.err(*pos, "H401", &msg, Some(&fix));
                }
            }
        }
    }

    /// `pointerdown=` and what ends it, on one element: the runtime sees to it that each press ends once.
    fn drags(&mut self, v: &str, evs: &[(String, Expr, Pos)]) -> String {
        self.u("PCD");
        let mut parts = Vec::new();
        for name in HELD {
            parts.push(match evs.iter().find(|(n, ..)| n == name) {
                Some((_, e, pos)) => format!("d=>{{{}}}", self.handler(e, Some("d"), *pos)),
                None => "0".into(),
            });
        }
        while parts.last().is_some_and(|p| p == "0") {
            parts.pop();
        }
        let has = |n: &str| evs.iter().any(|e| e.0 == n);
        format!("PCD({v},{},{});", (has("pointerdown") && has("pointermove")) as u8, parts.join(","))
    }

    /// One event's listener on `v`, with what the event hands over.
    fn listen(&mut self, v: &str, name: &str, e: &Expr, pos: Pos, on: &Listen) -> String {
        self.u("O");
        let payload = match name {
            "input" | "change" => {
                self.u("P");
                // (Through a component it is the field the event came from, which may be inside its first element.)
                Some(if on.tag.is_some() { format!("P({v})") } else { "P(e.target)".to_string() })
            }
            "key" | "keyup" => Some("e.key".to_string()),
            // Where the pointer is, measured from the element's corner.
            "pointerdown" | "pointerup" | "pointermove" | "contextmenu" | "dblclick" => {
                self.u("PT");
                Some("PT(e)".to_string())
            }
            // Where the pointer is and how far the wheel turned.
            "wheel" => {
                self.u("WH");
                Some("WH(e)".to_string())
            }
            // An `htmlframe`'s: a link's address, what cleaning found.
            "link" | "cleaned" => Some("e.detail".to_string()),
            // A file let go over the element, or something of the page's carried to it (`d`, below).
            "drop" | "paste" | "pastefiles" | "dropped" | "over" | "pinch" | "swipe" | "seen" => Some("d".to_string()),
            "resized" => Some(format!("{{width:{v}.clientWidth,height:{v}.clientHeight}}")),
            _ => None,
        };
        let body = self.handler(e, payload.as_deref(), pos);
        let dom = tables::event(name).unwrap();
        match (name, on.tag) {
            // Its own size: told once it is on the page, and on every change after.
            ("resized", _) => format!("new ResizeObserver(e=>{{{body}}}).observe({v});"),
            ("contents", _) => format!(
                "new MutationObserver(e=>{{{body}}}).observe({v},{{childList:true,subtree:true,characterData:true}});"
            ),
            ("submit", Some("form")) => {
                format!("O({v},\"submit\",e=>{{e.preventDefault();{body}}});")
            }
            // On a field, submit is the Enter key: not the one that confirms what an
            // input method was composing (isComposing; Safari's comes after compositionend,
            // with keyCode 229).
            ("submit", Some(_)) => {
                format!("O({v},\"keydown\",e=>{{if(e.key==\"Enter\"&&!e.isComposing&&e.keyCode!=229){{{body}}}}});")
            }
            // (Which of the two a component's first element is, is known when it is made.)
            ("submit", None) => format!(
                "O({v},{v}.tagName==\"FORM\"?\"submit\":\"keydown\",e=>{{if(e.type==\"submit\")e.preventDefault();else if(e.key!=\"Enter\"||e.isComposing||e.keyCode==229)return;{body}}});"
            ),
            // A handler for the menu button takes the browser's menu's place.
            ("contextmenu", _) => {
                format!("O({v},\"contextmenu\",e=>{{e.preventDefault();{body}}});")
            }
            // Keys on anything but a field are shortcuts: what is typed into a field
            // inside it is not for them, but for Escape and the chords with a modifier
            // that the element names in `keys=` (the runtime's `KF`).
            ("key" | "keyup", t) => {
                // `keys="mod+s tab"`: those chords are the element's, not the browser's.
                let chords = on.chords.as_ref().map(|c| {
                    self.u("KM");
                    self.expr(c)
                });
                if on.widget || matches!(t, Some("input" | "textarea" | "select")) {
                    let take = chords.map(|c| format!("KP(e,{c})&&e.preventDefault();")).unwrap_or_default();
                    format!("O({v},\"{dom}\",e=>{{{take}{body}}});")
                } else {
                    self.u("KF");
                    match chords {
                        Some(c) => format!(
                            "O({v},\"{dom}\",e=>{{const _k=KP(e,{c});if(KF(e,_k))return;_k&&e.preventDefault();{body}}});"
                        ),
                        None => format!("O({v},\"{dom}\",e=>{{if(KF(e))return;{body}}});"),
                    }
                }
            }
            // A widget's keyboard is in a field inside it, and so may a component's be:
            // focus and blur are the keyboard coming into the element and leaving it.
            ("focus" | "blur", t) if on.widget || t.is_none() => {
                let dom = if name == "focus" { "focusin" } else { "focusout" };
                format!("O({v},\"{dom}\",e=>{{if({v}.contains(e.relatedTarget))return;{body}}});")
            }
            // Files dropped on it: the handler runs once for each,
            // with its name and its bytes.
            ("drop", _) => {
                self.u("DR");
                format!("DR({v},d=>{{{body}}});")
            }
            // It came into view or left it: `{visible, ratio}`, with the margin `seen-margin=` gives.
            ("seen", _) => {
                self.u("SEEN");
                let margin = match &on.margin {
                    None => "0".to_string(),
                    Some(e) => match self.sval(e) {
                        Some(SV::N(s)) => s,
                        Some(SV::S(s)) => json_str(&s),
                        _ => self.read(e),
                    },
                };
                format!("SEEN({v},d=>{{{body}}},{margin});")
            }
            // Two fingers on it, or a trackpad's pinch: how far apart, and where.
            ("pinch", _) => {
                self.u("PN");
                format!("PN({v},d=>{{{body}}});")
            }
            // One finger drawn along it: which way, or a fn that says (none: not now).
            ("swipe", _) => {
                self.u("SW");
                let way = match &on.swipes {
                    None => "\"x\"".to_string(),
                    Some(e) => match self.sval(e) {
                        Some(SV::S(s)) => json_str(&s),
                        _ => format!("()=>{}", self.body(e)),
                    },
                };
                format!("SW({v},d=>{{{body}}},{way},{});", on.free as u8)
            }
            // The wheel turned that way; the other way it is the page's (it scrolls).
            ("wheel", _) if on.wheels.is_some() => {
                self.u("WHW");
                let way = match &on.wheels {
                    Some(e) => match self.sval(e) {
                        Some(SV::S(s)) => json_str(&s),
                        _ => self.expr(e),
                    },
                    None => String::new(),
                };
                format!("O({v},\"wheel\",e=>{{if(!WHW(e,{way}))return;{body}}});")
            }
            // What is pasted while the keyboard is in it (or nowhere): its words and files.
            ("paste", _) => {
                self.u("PST");
                format!("PST({v},d=>{{{body}}});")
            }
            // The same, of a paste that carries files, in a field inside it too; the field keeps the words.
            ("pastefiles", _) => {
                self.u("PST");
                format!("PST({v},d=>{{{body}}},1);")
            }
            // What was carried here from an element that says `drag=`.
            // And while it is held over this one (`none` once it is not).
            ("dropped" | "over", _) => {
                self.u("DD");
                let takes = on.takes.as_ref().map(|t| format!(",()=>{}", self.body(t))).unwrap_or_default();
                format!("{}({v},d=>{{{body}}}{takes});", if name == "over" { "DDO" } else { "DDT" })
            }
            // A press on something inside that takes presses itself is not this element's too.
            ("press", _) if !on.plain => {
                self.u("PR");
                format!("PR({v},e=>{{{body}}});")
            }
            _ => format!("O({v},\"{dom}\",e=>{{{body}}});"),
        }
    }

    /// Whether an `image`'s source is a file of the app's own to look for in
    /// `assets/`: not an address elsewhere, and not one of `public/`'s.
    fn local_picture(&self, name: &str) -> bool {
        let elsewhere = name.contains(':') || name.starts_with('/') || name.starts_with('#') || name.is_empty();
        self.assets.dir.is_some() && !elsewhere && !self.assets.public(name)
    }

    /// A `camera`: whether it is on (and a way to say it went off), which
    /// way it faces, and what to do with a code it sees.
    fn camera(&mut self, p: &Prep, v: &str, out: &mut String) {
        self.u("CM");
        let get = |name: &str| {
            p.dyns.iter().find_map(|d| match d {
                Dyn::Reel(n, e, pos) if n == name => Some((e.clone(), *pos)),
                _ => None,
            })
        };
        let on = match get("on") {
            Some((e, pos)) => {
                self.pos = pos;
                let read = self.body(&e);
                if self.assignable(&e) {
                    let set = Stmt::Assign(e.clone(), "=", Expr::Raw("v".into()), pos);
                    let body = self.handler(&Expr::Block(vec![set]), None, pos);
                    format!("()=>{read},v=>{{{body}}}")
                } else {
                    format!("()=>{read},0")
                }
            }
            None => "()=>1,0".into(),
        };
        let facing = match get("facing") {
            Some((e, pos)) => {
                self.pos = pos;
                match self.sval(&e) {
                    Some(SV::S(s)) => json_str(&s),
                    _ => self.read(&e),
                }
            }
            None => "\"back\"".into(),
        };
        let scan = match get("scan") {
            Some((e, pos)) => {
                self.u("SR");
                self.off_used = true;
                self.batteries.insert("scan");
                let body = self.handler(&e, Some("c"), pos);
                format!(",c=>{{{body}}},SR")
            }
            None => String::new(),
        };
        out.push_str(&format!("CM({v},{on},{facing}{scan});"));
    }

    /// An `audio` or a `video` led from the page: `playing=` and `at=` are read and written back
    /// (as a `reel`'s are), `rate=` and `volume=` are read, `duration=` is only written (how long
    /// it is, once the browser knows), `ended=` is what happens at its end.
    fn media(&mut self, p: &Prep, v: &str, out: &mut String) {
        let said = |name: &str| {
            p.dyns.iter().find_map(|d| match d {
                Dyn::Reel(n, e, pos) if n == name => Some((e.clone(), *pos)),
                _ => None,
            })
        };
        let mut parts = Vec::new();
        let mut any = false;
        for name in ["playing", "at", "rate", "volume", "duration", "ended"] {
            let Some((e, pos)) = said(name) else {
                parts.push(if matches!(name, "playing" | "at") { "0,0" } else { "0" }.to_string());
                continue;
            };
            any = true;
            self.pos = pos;
            if name == "ended" {
                let body = self.handler(&e, None, pos);
                parts.push(format!("()=>{{{body}}}"));
                continue;
            }
            let set = |g: &mut Self| {
                g.assignable(&e).then(|| {
                    let set = Stmt::Assign(e.clone(), "=", Expr::Raw("v".into()), pos);
                    format!("v=>{{{}}}", g.handler(&Expr::Block(vec![set]), None, pos))
                })
            };
            if name == "duration" {
                // Only written: how long it is, in seconds.
                match set(self) {
                    Some(set) => parts.push(set),
                    None => {
                        let fix = "name a state: `state length = 0`, then `duration=length`";
                        self.err(pos, "H049", "`duration` is written to: it needs a state", Some(fix));
                        parts.push("0".to_string());
                    }
                }
                continue;
            }
            let get = self.body(&e);
            match (name, set(self)) {
                ("playing" | "at", Some(set)) => parts.push(format!("()=>{get},{set}")),
                ("playing" | "at", None) => parts.push(format!("()=>{get},0")),
                _ => parts.push(format!("()=>{get}")),
            }
        }
        if any {
            self.u("MEL");
            out.push_str(&format!("MEL({v},{});", parts.join(",")));
        }
    }

    /// A `reel`: its canvas, what it reads (`clips`, `at`, `playing`), and
    /// how it writes the time and the playing flag back while it plays.
    fn reel(&mut self, p: &Prep, v: &str, at: Pos, out: &mut String) {
        self.u("RL");
        self.off_used = true;
        self.batteries.insert("mp4");
        self.batteries.insert("aud");
        let mut parts = Vec::new();
        for name in ["clips", "at", "playing", "layers", "sounds", "levels", "frame"] {
            let found = p.dyns.iter().find_map(|d| match d {
                Dyn::Reel(n, e, pos) if n == name => Some((e.clone(), *pos)),
                _ => None,
            });
            let Some((e, pos)) = found else {
                if name == "clips" {
                    let fix = "reel clips=clips at=time playing=playing: clips are {src, from, to}";
                    self.err(at, "H049", "`reel` needs `clips`", Some(fix));
                }
                parts.push(
                    match name {
                        "clips" => "()=>[]",
                        "layers" | "sounds" | "levels" | "frame" => "0",
                        _ => "()=>0,0",
                    }
                    .to_string(),
                );
                continue;
            };
            self.pos = pos;
            let get = self.body(&e);
            if matches!(name, "clips" | "layers" | "sounds" | "frame") {
                parts.push(format!("()=>{get}"));
            } else if name == "levels" {
                // Only written: how loud the film is, each frame it plays.
                if self.assignable(&e) {
                    let set = Stmt::Assign(e.clone(), "=", Expr::Raw("v".into()), pos);
                    let body = self.handler(&Expr::Block(vec![set]), None, pos);
                    parts.push(format!("v=>{{{body}}}"));
                } else {
                    let fix = "name a state: `state heard = {peak: [0, 0], rms: [0, 0]}`, then `levels=heard`";
                    self.err(pos, "H049", "`levels` on a `reel` is written to: it needs a state", Some(fix));
                    parts.push("0".to_string());
                }
            } else if self.assignable(&e) {
                let set = Stmt::Assign(e.clone(), "=", Expr::Raw("v".into()), pos);
                let body = self.handler(&Expr::Block(vec![set]), None, pos);
                parts.push(format!("()=>{get},v=>{{{body}}}"));
            } else {
                parts.push(format!("()=>{get},0"));
            }
        }
        out.push_str(&format!("RL({v},{});", parts.join(",")));
    }

    /// A component instance. Each prop is passed as a thunk so the component's
    /// bindings track what the caller's expression reads.
    fn instance(&mut self, el: &El, parent: &str, out: &mut String) {
        let Some(K::Comp(params)) = self.lookup(&el.tag) else {
            let fix = format!("declare it: `component {}`", el.tag);
            self.err(el.pos, "H044", &format!("unknown component `{}`", el.tag), Some(&fix));
            return;
        };
        let mut props = Vec::new();
        // What is not one of its props goes on the component's first
        // element: attributes, styles (which win over its own) and events.
        let mut rest = String::new();
        for a in &el.attrs {
            self.pos = a.pos;
            if !params.contains(&a.name) {
                let name = a.name.as_str();
                let said = |n: &str| el.attrs.iter().find(|b| b.name == n && !params.contains(&b.name));
                let drag = held_pointer(
                    el.attrs.iter().filter(|b| !params.contains(&b.name)).map(|b| (&b.name, &b.val, b.pos)),
                );
                if drag.iter().any(|(n, ..)| n == name) {
                    if drag[0].0 == name {
                        let code = self.drags("n", &drag);
                        rest.push_str(&code);
                    }
                } else if tables::event(name).is_some() {
                    // The same listener as on an element, with what the event hands over.
                    let on = Listen {
                        tag: None,
                        widget: false,
                        swipes: said("swipes").map(|b| b.val.clone()),
                        wheels: said("wheels").map(|b| b.val.clone()),
                        margin: said("seen-margin").map(|b| b.val.clone()),
                        free: own_touch(&el.attrs),
                        chords: said("keys").map(|b| b.val.clone()),
                        takes: said("takes").map(|b| b.val.clone()),
                        plain: false,
                    };
                    let code = self.listen("n", name, &a.val, a.pos, &on);
                    rest.push_str(&code);
                } else if name == "drag" {
                    let kind = said("kind").map(|b| b.val.clone());
                    let code = self.carried("n", &a.val, kind.as_ref());
                    rest.push_str(&code);
                } else if (name == "kind" && said("drag").is_some())
                    || (name == "takes" && (said("dropped").is_some() || said("over").is_some()))
                    || (name == "keys" && (said("key").is_some() || said("keyup").is_some()))
                    || (name == "swipes" && said("swipe").is_some())
                    || (name == "wheels" && said("wheel").is_some())
                    || (name == "seen-margin" && said("seen").is_some())
                {
                    // (Read with the attribute it belongs to.)
                } else if name == "class" {
                    // A class is added to the element's own (which carry its
                    // styles), never put in their place.
                    match self.sval(&a.val) {
                        Some(SV::S(s) | SV::N(s)) => {
                            let words: Vec<String> = s.split_whitespace().map(json_str).collect();
                            if !words.is_empty() {
                                rest.push_str(&format!("n.classList.add({});", words.join(",")));
                            }
                        }
                        Some(SV::B(_)) => {}
                        None => {
                            self.u("core");
                            let v = self.read(&a.val);
                            rest.push_str(&format!(
                                "{{const c=n.className;E(()=>{{n.className=c+\" \"+({v}??\"\")}})}}"
                            ));
                        }
                    }
                } else if let Some(w) = match &a.val {
                    // `translate=no` on a component: HTML's, on its first element.
                    Expr::Str(s) | Expr::Id(s, _) if tables::translate_attr(name, &Expr::Str(s.clone())) => {
                        Some(s.as_str())
                    }
                    Expr::Bool(b) if name == "translate" => Some(if *b { "yes" } else { "no" }),
                    _ => None,
                } {
                    rest.push_str(&format!("n.setAttribute(\"translate\",{});", json_str(w)));
                } else if tables::is_html_attr("view", name) {
                    match self.sval(&a.val) {
                        Some(SV::B(false)) => {}
                        Some(SV::B(true)) => rest.push_str(&format!("n.setAttribute({},\"\");", json_str(name))),
                        Some(SV::S(s) | SV::N(s)) => {
                            rest.push_str(&format!("n.setAttribute({},{});", json_str(name), json_str(&s)))
                        }
                        None => {
                            self.u("A");
                            self.u("core");
                            let v = self.read(&a.val);
                            rest.push_str(&format!("E(()=>A(n,{},{v}));", json_str(name)));
                        }
                    }
                } else if tables::is_css(name) {
                    let none = matches!(a.val, Expr::None).then(|| SV::S("none".into()));
                    match none.or_else(|| self.style_word(&a.val)) {
                        Some(v) => {
                            let v = self.style_val(name, v);
                            rest.push_str(&format!(
                                "n.style.setProperty({},{},\"important\");",
                                json_str(name),
                                json_str(&v)
                            ));
                        }
                        None => {
                            self.u("core");
                            let e = self.roleize(&a.val, tables::takes_color(name));
                            let e = self.read(&e);
                            let val = if tables::unitless(name) {
                                e
                            } else {
                                self.u("PX");
                                format!("PX({e})")
                            };
                            rest.push_str(&format!(
                                "E(()=>{{n.style.setProperty({},{val},\"important\")}});",
                                json_str(name)
                            ));
                        }
                    }
                } else if name == "swipes" {
                    self.err(a.pos, "H181", NO_SWIPE.0, Some(NO_SWIPE.1));
                } else if name == "wheels" {
                    self.err(a.pos, "H195", NO_WHEEL.0, Some(NO_WHEEL.1));
                } else if name == "seen-margin" {
                    self.err(a.pos, "H219", NO_SEEN.0, Some(NO_SEEN.1));
                } else {
                    let fix = format!(
                        "`{}` takes: {}; and any attribute, style or event, for its first element",
                        el.tag,
                        params.join(", ")
                    );
                    self.err(a.pos, "H046", &format!("`{}` has no prop `{}`", el.tag, a.name), Some(&fix));
                }
                continue;
            }
            // An event's name on a component is a handler for it to call,
            // with whatever the event hands over.
            if tables::event(&a.name).is_some() {
                let body = self.handler(&a.val, Some("v"), a.pos);
                props.push(format!("{}:()=>v=>{{{body}}}", a.name));
                continue;
            }
            // What can be written is passed with a way to write it.
            if !matches!(a.val, Expr::Block(_)) && self.sval(&a.val).is_none() && self.assignable(&a.val) {
                let set = Stmt::Assign(a.val.clone(), "=", Expr::Raw("v".into()), a.pos);
                let body = self.handler(&Expr::Block(vec![set]), None, a.pos);
                props.push(format!("{}$:v=>{{{body}}}", a.name));
            }
            // One that writes into what it is handed is given the way to tell of it: the states
            // this value is made from, or whoever handed it to this one.
            if self.writers.contains(&el.tag) && !matches!(a.val, Expr::Block(_)) && self.sval(&a.val).is_none() {
                let told = self.tells(&a.val);
                if !told.is_empty() {
                    props.push(format!("{}$n:()=>{{{told}}}", a.name));
                }
            }
            let v = match &a.val {
                Expr::Block(_) => format!("()=>{{{}}}", self.handler(&a.val, None, a.pos)),
                e => match self.sval(e) {
                    Some(SV::S(s)) => json_str(&s),
                    Some(SV::N(n)) => n,
                    Some(SV::B(b)) => b.to_string(),
                    None => self.read(e),
                },
            };
            // (A record written out is `()=>({…})`: a bare brace would be a block.)
            let v = if v.starts_with('{') { format!("({v})") } else { v };
            props.push(format!("{}:()=>{v}", a.name));
        }
        // Children (and a positional text) are built in the caller's scope and
        // handed over as the component's `slot`.
        let mut kids = Vec::new();
        if let Some(t) = &el.text {
            let text = El {
                tag: "text".into(),
                pos: el.pos,
                text: Some(t.clone()),
                attrs: vec![],
                pseudo: vec![],
                children: vec![],
            };
            kids.push(Node::El(text));
        }
        kids.extend(el.children.iter().cloned());
        if !kids.is_empty() {
            props.push(format!("_:{}", self.frag(&kids)));
        }
        if !rest.is_empty() {
            props.push(format!("$:n=>{{{rest}}}"));
        }
        out.push_str(&format!("{parent}.append(${}({{{}}}));", el.tag, props.join(",")));
    }
}
