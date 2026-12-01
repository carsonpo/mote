//! A document's tree held to an allow-list, and written out again from what was kept: as
//! HTML text, as a tree for a frame to build (no text of the message is ever parsed by the
//! browser there), and as plain text.
//!
//! What is kept: the elements of a letter (text, headings, lists, tables, links, pictures,
//! quotes), the attributes that only describe them, `style=` and `<style>` held to a list of
//! CSS properties whose values can fetch nothing, and addresses of four kinds (http, https,
//! mailto, tel) in links. A picture's address is the program's choice (`images`). Nothing
//! else: no script, no form, no frame, no object, no SVG or MathML, no comment.

use super::css::{self, T};
use super::{Kind, Tree, HTML};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// What the program asked for.
pub struct Opts {
    /// 0: remote pictures are left out; 1: they are fetched through `proxy`; 2: as they are.
    pub images: u8,
    /// An address with `{url}` in it (the picture's address, encoded as a URI component).
    pub proxy: String,
    /// Content-ids (without `<>`) and the local address (`blob:`, `data:image/…`) of each.
    pub cid: Vec<(String, String)>,
    /// Styles kept (`style=`, `<style>`, classes, ids, colours and sizes given as attributes).
    /// Off, only the structure is kept: what a paste into an editor wants.
    pub styles: bool,
}

pub enum Node {
    El(El),
    Text(String),
}

pub struct El {
    pub tag: &'static str,
    pub attrs: Vec<(&'static str, String)>,
    /// Declarations: property, value, important.
    pub style: Vec<(String, String, bool)>,
    pub kids: Vec<Node>,
}

#[derive(Default)]
pub struct Report {
    /// Remote pictures found (each address once, in the order met).
    pub images: Vec<String>,
    /// Links kept (http, https, mailto, tel), each once.
    pub links: Vec<String>,
    /// What was taken out because it could run, fetch, or post: `<script>`, `onclick`, `javascript:`, …
    pub removed: BTreeSet<String>,
    /// Remote pictures of at most 2 by 2 pixels, or hidden: the usual way to learn a letter was opened.
    pub trackers: u32,
}

pub struct Cleaned {
    pub kids: Vec<Node>,
    /// The body's own look, as declarations.
    pub body: Vec<(String, String, bool)>,
    /// Every `<style>` of the document, held to the list, as one sheet.
    pub sheet: String,
    /// "quirks", "limited" or "standards": how the document asked to be laid out.
    pub mode: &'static str,
    pub report: Report,
}

/// What becomes of an element: kept, its children kept in its place, or left out whole.
#[derive(PartialEq, Clone, Copy)]
enum Fate {
    Keep(&'static str),
    Unwrap,
    Drop,
}

fn fate(tag: &str) -> Fate {
    const KEEP: &[&str] = &[
        "a",
        "abbr",
        "acronym",
        "address",
        "article",
        "aside",
        "b",
        "bdi",
        "bdo",
        "big",
        "blockquote",
        "br",
        "caption",
        "center",
        "cite",
        "code",
        "col",
        "colgroup",
        "dd",
        "del",
        "details",
        "dfn",
        "div",
        "dl",
        "dt",
        "em",
        "figcaption",
        "figure",
        "font",
        "footer",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "header",
        "hgroup",
        "hr",
        "i",
        "img",
        "ins",
        "kbd",
        "li",
        "main",
        "mark",
        "nav",
        "ol",
        "p",
        "pre",
        "q",
        "rp",
        "rt",
        "ruby",
        "s",
        "samp",
        "section",
        "small",
        "span",
        "strike",
        "strong",
        "sub",
        "summary",
        "sup",
        "table",
        "tbody",
        "td",
        "tfoot",
        "th",
        "thead",
        "time",
        "tr",
        "tt",
        "u",
        "ul",
        "var",
        "wbr",
    ];
    if let Some(k) = KEEP.iter().find(|k| **k == tag) {
        return Fate::Keep(k);
    }
    match tag {
        // Text that was written to be shown as it is.
        "xmp" | "listing" | "plaintext" => Fate::Keep("pre"),
        "nobr" => Fate::Keep("span"),
        "script" | "style" | "template" | "noscript" | "noembed" | "noframes" | "iframe" | "frame" | "frameset"
        | "object" | "embed" | "applet" | "param" | "audio" | "video" | "source" | "track" | "canvas" | "map"
        | "area" | "svg" | "math" | "select" | "textarea" | "input" | "option" | "optgroup" | "datalist" | "output"
        | "progress" | "meter" | "title" | "head" | "meta" | "link" | "base" | "basefont" | "bgsound" | "dialog"
        | "slot" | "portal" | "fencedframe" | "keygen" | "picture" | "image" => Fate::Drop,
        _ => Fate::Unwrap,
    }
}

/// Dropped elements that are worth saying: those that run, fetch, post or embed.
fn worth_saying(tag: &str) -> bool {
    !matches!(
        tag,
        "title" | "head" | "meta" | "style" | "option" | "optgroup" | "datalist" | "source" | "track" | "param"
    )
}

/// Attributes kept (besides `style`, `class` and `id`, which go by `Opts::styles`).
fn attr_kept(tag: &str, name: &str, styles: bool) -> Option<&'static str> {
    const ALL: &[&str] = &["dir", "lang", "title", "hidden", "role", "aria-label", "aria-hidden"];
    const LOOK: &[&str] = &["align", "valign", "width", "height", "bgcolor", "border"];
    if let Some(a) = ALL.iter().find(|a| **a == name) {
        return Some(a);
    }
    if styles {
        if let Some(a) = LOOK.iter().find(|a| **a == name) {
            return Some(a);
        }
    }
    let own: &[&'static str] = match tag {
        "a" => &["href", "name"],
        "img" => &["src", "alt", "width", "height", "border", "hspace", "vspace", "align"],
        "table" => &["cellpadding", "cellspacing", "frame", "rules", "summary", "background", "width", "border"],
        "td" | "th" => &["colspan", "rowspan", "nowrap", "abbr", "scope", "headers", "background"],
        "tr" | "tbody" | "thead" | "tfoot" => &["background"],
        "col" | "colgroup" => &["span"],
        "ol" => &["start", "type", "reversed"],
        "ul" => &["type"],
        "li" => &["value", "type"],
        "font" => &["color", "face", "size"],
        "hr" => &["size", "noshade", "color"],
        "br" => &["clear"],
        "del" | "ins" | "time" => &["datetime"],
        "details" => &["open"],
        _ => &[],
    };
    let a = own.iter().find(|a| **a == name)?;
    // Without styles, only what is not a look: a link's, a picture's, a table's spans, a list's numbers.
    if !styles
        && matches!(
            *a,
            "width"
                | "height"
                | "border"
                | "hspace"
                | "vspace"
                | "align"
                | "background"
                | "cellpadding"
                | "cellspacing"
                | "frame"
                | "rules"
                | "nowrap"
                | "color"
                | "face"
                | "size"
                | "noshade"
                | "clear"
        )
    {
        return None;
    }
    Some(a)
}

/// The CSS properties kept: none of them can name an address (pictures in `background` and
/// `background-image` go by `Opts::images`).
const PROPS: &[&str] = &[
    "color",
    "background",
    "background-color",
    "background-image",
    "background-position",
    "background-repeat",
    "background-size",
    "background-clip",
    "background-origin",
    "border",
    "border-top",
    "border-right",
    "border-bottom",
    "border-left",
    "border-color",
    "border-style",
    "border-width",
    "border-top-color",
    "border-right-color",
    "border-bottom-color",
    "border-left-color",
    "border-top-style",
    "border-right-style",
    "border-bottom-style",
    "border-left-style",
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
    "border-radius",
    "border-top-left-radius",
    "border-top-right-radius",
    "border-bottom-left-radius",
    "border-bottom-right-radius",
    "border-collapse",
    "border-spacing",
    "margin",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "padding",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "width",
    "min-width",
    "max-width",
    "height",
    "min-height",
    "max-height",
    "font",
    "font-family",
    "font-size",
    "font-style",
    "font-variant",
    "font-weight",
    "line-height",
    "letter-spacing",
    "word-spacing",
    "text-align",
    "text-decoration",
    "text-decoration-color",
    "text-decoration-line",
    "text-decoration-style",
    "text-indent",
    "text-transform",
    "text-shadow",
    "white-space",
    "word-break",
    "word-wrap",
    "overflow-wrap",
    "hyphens",
    "vertical-align",
    "direction",
    "display",
    "float",
    "clear",
    "overflow",
    "overflow-x",
    "overflow-y",
    "visibility",
    "opacity",
    "box-sizing",
    "box-shadow",
    "list-style-type",
    "list-style-position",
    "table-layout",
    "caption-side",
    "empty-cells",
    "position",
    "top",
    "right",
    "bottom",
    "left",
    "text-size-adjust",
    "-webkit-text-size-adjust",
    "-ms-text-size-adjust",
    "-webkit-font-smoothing",
    "-moz-osx-font-smoothing",
    "flex",
    "flex-direction",
    "flex-wrap",
    "flex-grow",
    "flex-shrink",
    "flex-basis",
    "justify-content",
    "align-items",
    "align-self",
    "align-content",
    "gap",
    "row-gap",
    "column-gap",
    "object-fit",
    "object-position",
    "outline",
    "outline-color",
    "outline-style",
    "outline-width",
    "text-overflow",
    "tab-size",
    "font-feature-settings",
];
/// CSS functions kept: colours, sums and gradients. None fetches anything.
const FUNCS: &[&str] = &[
    "rgb",
    "rgba",
    "hsl",
    "hsla",
    "hwb",
    "lab",
    "lch",
    "oklab",
    "oklch",
    "color-mix",
    "calc",
    "min",
    "max",
    "clamp",
    "linear-gradient",
    "radial-gradient",
    "repeating-linear-gradient",
    "repeating-radial-gradient",
    "conic-gradient",
];
/// What may be written in a selector.
const SELECTOR_FUNCS: &[&str] =
    &["not", "is", "where", "nth-child", "nth-last-child", "nth-of-type", "nth-last-of-type", "lang", "dir"];

/// Ids and names of a letter get this before them, so none is one of the page's (an `id` of
/// the page's own can be a name its script uses), and `href="#x"` and `#x { … }` follow.
pub const PREFIX: &str = "h-";

struct Cleaner<'a> {
    t: &'a Tree,
    o: &'a Opts,
    r: Report,
}

/// An address as a browser reads it from an attribute: no spaces or control characters at
/// either end, and no tab or line break inside.
fn tidy_url(s: &str) -> String {
    s.trim_matches(|c: char| c as u32 <= 0x20).chars().filter(|&c| !matches!(c, '\t' | '\n' | '\r')).collect()
}

/// The scheme of an address, lower-cased, if it has one.
fn scheme(u: &str) -> Option<String> {
    let colon = u.find(':')?;
    let s = &u[..colon];
    if !s.is_empty()
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        Some(s.to_ascii_lowercase())
    } else {
        None
    }
}

/// Percent-encoded as `encodeURIComponent` does.
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Whether a `data:` address is a picture a browser shows without fetching or running anything.
fn data_picture(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    [
        "data:image/png",
        "data:image/gif",
        "data:image/jpeg",
        "data:image/jpg",
        "data:image/webp",
        "data:image/bmp",
        "data:image/avif",
    ]
    .iter()
    .any(|p| l.starts_with(p) && matches!(l.as_bytes().get(p.len()), Some(b';' | b',')))
}

impl Cleaner<'_> {
    fn remove(&mut self, what: &str) {
        self.r.removed.insert(what.to_string());
    }

    /// A picture's address, as `images` says: Some(address to use), or None (left out).
    fn picture(&mut self, raw: &str, tracker: bool) -> Option<String> {
        let u = tidy_url(raw);
        if u.is_empty() {
            return None;
        }
        let u = if u.starts_with("//") { format!("https:{u}") } else { u };
        match scheme(&u).as_deref() {
            Some("http" | "https") => {
                if !self.r.images.contains(&u) {
                    self.r.images.push(u.clone());
                }
                if tracker {
                    self.r.trackers += 1;
                }
                match self.o.images {
                    1 => Some(if self.o.proxy.contains("{url}") {
                        self.o.proxy.replace("{url}", &encode(&u))
                    } else {
                        format!("{}{}", self.o.proxy, encode(&u))
                    }),
                    2 => Some(u),
                    _ => None,
                }
            }
            Some("data") if data_picture(&u) => Some(u),
            Some("cid") => {
                let id = u[4..].trim_matches(|c| c == '<' || c == '>');
                let found = self.o.cid.iter().find(|(k, _)| k.trim_matches(|c| c == '<' || c == '>') == id);
                match found {
                    Some((_, local)) if local.starts_with("blob:") || data_picture(local) => Some(local.clone()),
                    _ => None,
                }
            }
            Some(s) => {
                self.remove(&format!("{s}: picture"));
                None
            }
            None => None,
        }
    }

    /// A link's address: Some(address), or None (the link is left without one).
    fn link(&mut self, raw: &str) -> Option<String> {
        let u = tidy_url(raw);
        if let Some(frag) = u.strip_prefix('#') {
            if !self.o.styles {
                return None;
            }
            return Some(format!("#{PREFIX}{frag}"));
        }
        let u = if u.starts_with("//") { format!("https:{u}") } else { u };
        match scheme(&u).as_deref() {
            Some("http" | "https" | "mailto" | "tel") => {
                if !self.r.links.contains(&u) {
                    self.r.links.push(u.clone());
                }
                Some(u)
            }
            Some(s) => {
                self.remove(&format!("{s}: link"));
                None
            }
            // (An address with no scheme means nothing outside the site it was written for.)
            None => None,
        }
    }

    /// One CSS value held to the list. None: the declaration is left out.
    fn value(&mut self, prop: &str, ts: &[T]) -> Option<Vec<T>> {
        let pictures = matches!(prop, "background" | "background-image");
        let mut out = Vec::new();
        let mut depth = 0;
        let mut i = 0;
        while i < ts.len() {
            let t = &ts[i];
            match t {
                T::Ident(_) | T::Num(_) | T::Pct(_) | T::Dim(..) | T::Hash(_) | T::Ws | T::Comma => out.push(t.clone()),
                T::Str(_) => out.push(t.clone()),
                T::Delim('/' | '+' | '-' | '*' | '.' | '%') => out.push(t.clone()),
                T::Func(f) if FUNCS.contains(&f.to_ascii_lowercase().as_str()) => {
                    depth += 1;
                    out.push(T::Func(f.to_ascii_lowercase()));
                }
                T::LPar => {
                    depth += 1;
                    out.push(t.clone());
                }
                T::RPar if depth > 0 => {
                    depth -= 1;
                    out.push(t.clone());
                }
                T::Url(u) => {
                    if !pictures {
                        self.remove(&format!("css url() in {prop}"));
                        return None;
                    }
                    out.push(match self.picture(u, false) {
                        Some(a) => T::Url(a),
                        None => T::Ident("none".into()),
                    });
                }
                // `url("…")`: the same, quoted.
                T::Func(f) if f.eq_ignore_ascii_case("url") => {
                    let mut j = i + 1;
                    while ts.get(j) == Some(&T::Ws) {
                        j += 1;
                    }
                    let Some(T::Str(u)) = ts.get(j) else { return None };
                    j += 1;
                    while ts.get(j) == Some(&T::Ws) {
                        j += 1;
                    }
                    if ts.get(j) != Some(&T::RPar) {
                        return None;
                    }
                    if !pictures {
                        self.remove(&format!("css url() in {prop}"));
                        return None;
                    }
                    out.push(match self.picture(u, false) {
                        Some(a) => T::Url(a),
                        None => T::Ident("none".into()),
                    });
                    i = j;
                }
                T::Func(f) => {
                    self.remove(&format!("css {}()", f.to_ascii_lowercase()));
                    return None;
                }
                _ => return None,
            }
            i += 1;
        }
        if depth != 0 || out.is_empty() {
            return None;
        }
        // Nothing is placed against the window, and nothing is put over the page's own.
        if prop == "position" {
            let ok = matches!(out.as_slice(), [T::Ident(v)] if v.eq_ignore_ascii_case("static") || v.eq_ignore_ascii_case("relative"));
            if !ok {
                self.remove("css position");
                return None;
            }
        }
        Some(out)
    }

    /// A list of declarations held to the list, written out.
    fn decls(&mut self, ts: &[T]) -> Vec<(String, String, bool)> {
        let mut out = Vec::new();
        for (prop, value, important) in css::declarations(ts) {
            if !PROPS.contains(&prop.as_str()) {
                if matches!(prop.as_str(), "behavior" | "-moz-binding" | "-ms-behavior") {
                    self.remove(&format!("css {prop}"));
                }
                continue;
            }
            let Some(v) = self.value(&prop, &value) else { continue };
            let Some(text) = css::write(&v) else { continue };
            if text.is_empty() {
                continue;
            }
            out.push((prop, text, important));
        }
        out
    }

    fn style_attr(&mut self, s: &str) -> Vec<(String, String, bool)> {
        self.decls(&css::tokens(s))
    }

    /// A selector held to the list (ids given the prefix), written out; None leaves its rule out.
    fn selector(&self, ts: &[T]) -> Option<String> {
        let mut out = Vec::new();
        let mut depth = 0;
        for t in ts {
            match t {
                T::Ident(_) | T::Ws | T::Comma | T::Colon | T::LBr | T::RBr | T::Str(_) | T::Num(_) | T::Dim(..) => {
                    out.push(t.clone())
                }
                T::Delim('.' | '*' | '>' | '+' | '~' | '=' | '|' | '^' | '$' | '-') => out.push(t.clone()),
                T::Hash(h) => out.push(T::Hash(format!("{PREFIX}{h}"))),
                T::Func(f) if SELECTOR_FUNCS.contains(&f.to_ascii_lowercase().as_str()) => {
                    depth += 1;
                    out.push(t.clone());
                }
                T::RPar if depth > 0 => {
                    depth -= 1;
                    out.push(t.clone());
                }
                _ => return None,
            }
        }
        let s = css::write(&out)?;
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    /// A sheet's rules held to the list, written out.
    fn sheet(&mut self, ts: &[T], depth: u32, out: &mut String) {
        for rule in css::rules(ts) {
            match rule.at.as_deref() {
                None => {
                    let Some(sel) = self.selector(&rule.prelude) else { continue };
                    let decls = self.decls(rule.block.as_deref().unwrap_or(&[]));
                    if decls.is_empty() {
                        continue;
                    }
                    out.push_str(&sel);
                    out.push('{');
                    out.push_str(&write_decls(&decls));
                    out.push('}');
                }
                Some("media") if depth < 3 => {
                    let ok = rule.prelude.iter().all(|t| {
                        matches!(
                            t,
                            T::Ident(_) | T::Num(_) | T::Dim(..) | T::Ws | T::Comma | T::Colon | T::LPar | T::RPar
                        )
                    });
                    let Some(block) = rule.block else { continue };
                    let Some(q) = (if ok { css::write(&rule.prelude) } else { None }) else { continue };
                    let mut inner = String::new();
                    self.sheet(&block, depth + 1, &mut inner);
                    if !inner.is_empty() {
                        out.push_str(&format!("@media {q}{{{inner}}}"));
                    }
                }
                Some(a @ ("import" | "font-face" | "namespace")) => self.remove(&format!("css @{a}")),
                _ => {}
            }
        }
    }

    fn el(&mut self, n: usize, out: &mut Vec<Node>, depth: usize) {
        let t = self.t;
        let (name, attrs) = match &t.nodes[n].kind {
            Kind::El { name, ns, attrs } if *ns == HTML => (name.as_str(), attrs),
            Kind::El { name, .. } => {
                self.remove(&format!("<{name}>"));
                return;
            }
            Kind::Text(s) => {
                if let Some(Node::Text(prev)) = out.last_mut() {
                    prev.push_str(s);
                } else {
                    out.push(Node::Text(s.clone()));
                }
                return;
            }
            _ => return,
        };
        // (Without styles, a `font` is only a look: what it holds is kept without it.)
        let fate = if name == "font" && !self.o.styles { Fate::Unwrap } else { fate(name) };
        let tag = match fate {
            Fate::Drop => {
                if worth_saying(name) {
                    self.remove(&format!("<{name}>"));
                }
                return;
            }
            Fate::Unwrap => {
                if matches!(name, "form" | "button" | "fieldset") {
                    self.remove(&format!("<{name}>"));
                }
                for &k in &t.nodes[n].kids {
                    self.el(k, out, depth);
                }
                return;
            }
            Fate::Keep(tag) => tag,
        };
        let mut e = El { tag, attrs: Vec::new(), style: Vec::new(), kids: Vec::new() };
        if name == "nobr" && self.o.styles {
            e.style.push(("white-space".into(), "nowrap".into(), false));
        }
        let small = |v: Option<&str>| {
            v.and_then(|v| v.trim().trim_end_matches("px").parse::<u32>().ok()).is_some_and(|n| n <= 2)
        };
        let get = |a: &str| attrs.iter().find(|x| x.0 == a).map(|x| x.1.as_str());
        for (an, av) in attrs {
            let an = an.as_str();
            if an.starts_with("on") {
                self.remove(an);
                continue;
            }
            match an {
                "style" => {
                    if self.o.styles {
                        let mut d = self.style_attr(av);
                        e.style.append(&mut d);
                    }
                    continue;
                }
                "class" if self.o.styles => {
                    let v: String = av.split_ascii_whitespace().filter(|c| c.len() < 100).collect::<Vec<_>>().join(" ");
                    if !v.is_empty() {
                        e.attrs.push(("class", v));
                    }
                    continue;
                }
                "id" if self.o.styles => {
                    e.attrs.push(("id", format!("{PREFIX}{av}")));
                    continue;
                }
                "srcset" | "formaction" | "action" | "xlink:href" | "ping" | "poster" | "lowsrc" | "dynsrc"
                | "data" | "codebase" | "manifest" | "http-equiv" => {
                    self.remove(an);
                    continue;
                }
                _ => {}
            }
            let Some(keep) = attr_kept(tag, an, self.o.styles) else { continue };
            match keep {
                "href" => {
                    if let Some(u) = self.link(av) {
                        e.attrs.push(("href", u));
                    }
                }
                "name" => {
                    if self.o.styles {
                        e.attrs.push(("name", format!("{PREFIX}{av}")));
                    }
                }
                "src" => {
                    let hidden = e.style.iter().any(|d| d.0 == "display" && d.1 == "none")
                        || get("style")
                            .is_some_and(|s| s.replace(' ', "").to_ascii_lowercase().contains("display:none"));
                    let tracker = (small(get("width")) && small(get("height"))) || hidden;
                    if let Some(u) = self.picture(av, tracker) {
                        e.attrs.push(("src", u));
                    }
                }
                "background" => {
                    if let Some(u) = self.picture(av, false) {
                        e.attrs.push(("background", u));
                    }
                }
                k => e.attrs.push((k, av.chars().take(2000).collect())),
            }
        }
        // (`style` before its picture: a 1×1 picture can be said so in its style too.)
        if tag == "img" && e.attrs.iter().any(|a| a.0 == "src") {
            let w = e.style.iter().find(|d| d.0 == "width").map(|d| d.1.as_str());
            let h = e.style.iter().find(|d| d.0 == "height").map(|d| d.1.as_str());
            if small(w) && small(h) && !(small(get("width")) && small(get("height"))) {
                self.r.trackers += 1;
            }
        }
        if tag == "a" && e.attrs.iter().any(|a| a.0 == "href" && !a.1.starts_with('#')) {
            e.attrs.push(("target", "_blank".into()));
            e.attrs.push(("rel", "noopener noreferrer".into()));
        }
        // Past the browsers' depth, what is inside is put beside (as the parser does).
        let kids = &t.nodes[n].kids;
        if depth > 500 {
            out.push(Node::El(e));
            for &k in kids {
                self.el(k, out, depth);
            }
            return;
        }
        for &k in kids {
            self.el(k, &mut e.kids, depth + 1);
        }
        out.push(Node::El(e));
    }
}

fn write_decls(d: &[(String, String, bool)]) -> String {
    let mut s = String::new();
    for (i, (p, v, imp)) in d.iter().enumerate() {
        if i > 0 {
            s.push(';');
        }
        s.push_str(p);
        s.push(':');
        s.push_str(v);
        if *imp {
            s.push_str(" !important");
        }
    }
    s
}

/// The document's `<style>` elements, wherever they are, in order.
fn styles(t: &Tree, n: usize, out: &mut Vec<String>) {
    for &k in &t.nodes[n].kids {
        match &t.nodes[k].kind {
            Kind::El { name, ns, .. } if *ns == HTML && name == "style" => {
                let mut s = String::new();
                for &c in &t.nodes[k].kids {
                    if let Kind::Text(x) = &t.nodes[c].kind {
                        s.push_str(x);
                    }
                }
                out.push(s);
            }
            Kind::El { ns, .. } if *ns == HTML => styles(t, k, out),
            _ => {}
        }
    }
}

/// Whether the document asked for limited quirks (an XHTML 1.0 or HTML 4.01 transitional or
/// frameset doctype), where a picture alone in a table cell has no gap below it.
fn limited(src: &str) -> bool {
    let head: String = src.chars().take(400).collect::<String>().to_ascii_lowercase();
    let Some(at) = head.find("<!doctype") else { return false };
    let d = &head[at..];
    let d = &d[..d.find('>').unwrap_or(d.len())];
    d.contains("-//w3c//dtd xhtml 1.0 transitional//")
        || d.contains("-//w3c//dtd xhtml 1.0 frameset//")
        || ((d.contains("-//w3c//dtd html 4.01 transitional//") || d.contains("-//w3c//dtd html 4.01 frameset//"))
            && d.matches('"').count() >= 4)
}

/// Reads a document and keeps what the allow-list keeps.
pub fn clean(src: &str, o: &Opts) -> Cleaned {
    let t = super::parse(src);
    let mut c = Cleaner { t: &t, o, r: Report::default() };
    let mut sheet = String::new();
    // Styles held anywhere, in order, as one sheet.
    let mut found = Vec::new();
    styles(&t, 0, &mut found);
    if o.styles {
        for s in &found {
            c.sheet(&css::tokens(s), 0, &mut sheet);
        }
    }
    // Things in the head that act: a refresh, a base, a sheet or script from elsewhere.
    for (i, node) in t.nodes.iter().enumerate() {
        if let Kind::El { name, ns, attrs } = &node.kind {
            if *ns != HTML {
                continue;
            }
            match name.as_str() {
                "meta" if attrs.iter().any(|a| a.0 == "http-equiv") => c.remove("<meta http-equiv>"),
                "link" => c.remove("<link>"),
                "base" => c.remove("<base>"),
                "script" if t.part("head").is_some_and(|h| t.nodes[i].parent == h) => c.remove("<script>"),
                _ => {}
            }
        }
    }
    let mut kids = Vec::new();
    let mut body = Vec::new();
    let root = t.part("body").or_else(|| t.part("frameset"));
    if let Some(b) = root {
        if t.name(b) == "frameset" {
            c.remove("<frameset>");
        } else {
            if o.styles {
                let get = |a: &str| t.attr(b, a);
                if let Some(v) = get("bgcolor") {
                    let mut d = c.style_attr(&format!("background-color:{v}"));
                    body.append(&mut d);
                }
                if let Some(v) = get("text") {
                    let mut d = c.style_attr(&format!("color:{v}"));
                    body.append(&mut d);
                }
                if let Some(v) = get("background") {
                    if let Some(u) = c.picture(v, false) {
                        body.push(("background-image".into(), format!("url({})", css::quote(&u)), false));
                    }
                }
                if let Some(v) = get("style") {
                    let mut d = c.style_attr(v);
                    body.append(&mut d);
                }
            }
            if let Kind::El { attrs, .. } = &t.nodes[b].kind {
                for (an, _) in attrs {
                    if an.starts_with("on") {
                        c.remove(an);
                    }
                }
            }
            for &k in &t.nodes[b].kids {
                c.el(k, &mut kids, 1);
            }
        }
    }
    let mode = if t.quirks {
        "quirks"
    } else if limited(src) {
        "limited"
    } else {
        "standards"
    };
    Cleaned { kids, body, sheet, mode, report: c.r }
}

// ---------------------------------------------------------------------------------------------
// Written out

fn esc_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{A0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
}
fn esc_attr(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{A0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
}

const VOID: &[&str] = &["br", "col", "hr", "img", "wbr"];

fn html_node(n: &Node, out: &mut String) {
    match n {
        Node::Text(s) => esc_text(s, out),
        Node::El(e) => {
            out.push('<');
            out.push_str(e.tag);
            for (k, v) in &e.attrs {
                out.push(' ');
                out.push_str(k);
                out.push_str("=\"");
                esc_attr(v, out);
                out.push('"');
            }
            if !e.style.is_empty() {
                out.push_str(" style=\"");
                esc_attr(&write_decls(&e.style), out);
                out.push('"');
            }
            out.push('>');
            // (A `pre` that begins with a line break would lose it when read again.)
            if e.tag == "pre" && matches!(e.kids.first(), Some(Node::Text(s)) if s.starts_with('\n')) {
                out.push('\n');
            }
            if VOID.contains(&e.tag) {
                return;
            }
            for k in &e.kids {
                html_node(k, out);
            }
            out.push_str("</");
            out.push_str(e.tag);
            out.push('>');
        }
    }
}

/// As HTML: the sheet first (in a `<style>`), then the body's content, in a `<div>` with the
/// body's look when it has one.
pub fn html(c: &Cleaned) -> String {
    let mut out = String::new();
    if !c.sheet.is_empty() {
        out.push_str("<style>");
        out.push_str(&c.sheet);
        out.push_str("</style>");
    }
    if !c.body.is_empty() {
        out.push_str("<div style=\"");
        esc_attr(&write_decls(&c.body), &mut out);
        out.push_str("\">");
    }
    for k in &c.kids {
        html_node(k, &mut out);
    }
    if !c.body.is_empty() {
        out.push_str("</div>");
    }
    out
}

pub fn json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_decls(d: &[(String, String, bool)], out: &mut String) {
    out.push('[');
    for (i, (p, v, imp)) in d.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json_str(p, out);
        out.push(',');
        json_str(v, out);
        out.push_str(if *imp { ",1" } else { ",0" });
    }
    out.push(']');
}

/// As a tree for the frame: a text is a string; an element is
/// `[tag, [name, value, …], [property, value, important, …], child, …]`.
fn json_node(n: &Node, out: &mut String) {
    match n {
        Node::Text(s) => json_str(s, out),
        Node::El(e) => {
            out.push('[');
            json_str(e.tag, out);
            out.push_str(",[");
            for (i, (k, v)) in e.attrs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_str(k, out);
                out.push(',');
                json_str(v, out);
            }
            out.push_str("],");
            json_decls(&e.style, out);
            for k in &e.kids {
                out.push(',');
                json_node(k, out);
            }
            out.push(']');
        }
    }
}

fn json_list(l: &[String], out: &mut String) {
    out.push('[');
    for (i, s) in l.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json_str(s, out);
    }
    out.push(']');
}

/// The answer, as JSON: `html`, the report, and with `tree`, what the frame builds.
pub fn answer(c: &Cleaned, tree: bool) -> String {
    let mut out = String::from("{\"html\":");
    json_str(&html(c), &mut out);
    out.push_str(",\"images\":");
    json_list(&c.report.images, &mut out);
    out.push_str(",\"links\":");
    json_list(&c.report.links, &mut out);
    out.push_str(",\"removed\":");
    json_list(&c.report.removed.iter().cloned().collect::<Vec<_>>(), &mut out);
    out.push_str(&format!(",\"trackers\":{}", c.report.trackers));
    if tree {
        out.push_str(",\"mode\":");
        json_str(c.mode, &mut out);
        out.push_str(",\"sheet\":");
        json_str(&c.sheet, &mut out);
        out.push_str(",\"body\":");
        json_decls(&c.body, &mut out);
        out.push_str(",\"tree\":[");
        for (i, k) in c.kids.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            json_node(k, &mut out);
        }
        out.push(']');
    }
    out.push('}');
    out
}

// ---------------------------------------------------------------------------------------------
// As plain text

struct Text<'a> {
    t: &'a Tree,
    links: bool,
    /// The lines so far: how deep in quotes each is, and its words.
    lines: Vec<(usize, String)>,
    /// Line breaks owed before the next words (1: a new line; 2: a blank line between).
    owed: u8,
    /// A space owed before the next words.
    space: bool,
    quote: usize,
    pre: usize,
    /// Each open list: Some(next number) for a numbered one.
    lists: Vec<Option<i64>>,
    /// The words of the link being read, to tell whether its address says the same.
    link_words: Option<String>,
}

const BLOCK: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "center",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dd",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "li",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "thead",
    "tfoot",
    "tr",
    "ul",
    "caption",
    "listing",
    "xmp",
    "plaintext",
];
const PARAGRAPH: &[&str] =
    &["p", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre", "table", "hr", "dl", "figure"];

/// Characters with no width that letters use to hide in or pad a preview.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}' | '\u{034F}' | '\u{00AD}' | '\u{180E}')
}

impl Text<'_> {
    fn breaks(&mut self, n: u8) {
        if !self.lines.is_empty() {
            self.owed = self.owed.max(n);
        }
        self.space = false;
    }
    fn newline(&mut self) {
        self.lines.push((self.quote, String::new()));
    }
    fn words(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        if self.owed > 0 && !self.lines.is_empty() {
            for _ in 0..self.owed {
                self.newline();
            }
        }
        self.owed = 0;
        if self.lines.is_empty() {
            self.newline();
        }
        let quote = self.quote;
        let space = self.space;
        self.space = false;
        let line = self.lines.last_mut().unwrap();
        if line.1.is_empty() {
            // (A line is as deep in quotes as where its first words are.)
            line.0 = quote;
        } else if space {
            line.1.push(' ');
        }
        line.1.push_str(s);
        if let Some(w) = &mut self.link_words {
            w.push_str(s);
        }
    }
    fn text(&mut self, s: &str) {
        if self.pre > 0 {
            for (i, line) in s.split('\n').enumerate() {
                if i > 0 && !self.lines.is_empty() {
                    self.owed = (self.owed + 1).min(3);
                }
                let l: String = line.chars().filter(|&c| !invisible(c)).collect();
                if !l.is_empty() {
                    self.words(&l);
                }
            }
            return;
        }
        let mut word = String::new();
        for c in s.chars() {
            if invisible(c) {
                continue;
            }
            if c.is_whitespace() {
                if !word.is_empty() {
                    let w = core::mem::take(&mut word);
                    self.words(&w);
                }
                self.space = true;
            } else {
                word.push(c);
            }
        }
        if !word.is_empty() {
            self.words(&word);
        }
    }
    fn hidden(&self, n: usize) -> bool {
        self.t.attr(n, "hidden").is_some()
            || self.t.attr(n, "style").is_some_and(|s| {
                let s = s.to_ascii_lowercase().replace([' ', '\t', '\n'], "");
                s.contains("display:none") || s.contains("visibility:hidden")
            })
    }
    fn node(&mut self, n: usize) {
        let t = self.t;
        let (name, ns) = match &t.nodes[n].kind {
            Kind::Text(s) => {
                let s = s.clone();
                self.text(&s);
                return;
            }
            Kind::El { name, ns, .. } => (name.as_str(), *ns),
            _ => return,
        };
        if ns != HTML {
            return;
        }
        if matches!(
            name,
            "head"
                | "script"
                | "style"
                | "template"
                | "noscript"
                | "title"
                | "iframe"
                | "object"
                | "embed"
                | "select"
                | "textarea"
                | "noembed"
                | "noframes"
                | "audio"
                | "video"
                | "canvas"
                | "map"
        ) || self.hidden(n)
        {
            return;
        }
        let block = BLOCK.contains(&name);
        let para = PARAGRAPH.contains(&name) || (matches!(name, "ul" | "ol") && self.lists.is_empty());
        if block {
            self.breaks(if para { 2 } else { 1 });
        }
        match name {
            "br" => {
                // (Each `<br>` is a line break; two in a row leave a blank line.)
                if !self.lines.is_empty() {
                    self.owed = (self.owed + 1).min(3);
                }
                self.space = false;
                return;
            }
            "hr" => {
                self.words("---");
                self.breaks(2);
                return;
            }
            "img" => {
                if let Some(alt) = self.t.attr(n, "alt") {
                    let alt = alt.trim().to_string();
                    if !alt.is_empty() {
                        self.text(&alt);
                    }
                }
                return;
            }
            "td" | "th" => {
                let first = self.t.nodes[n].parent != usize::MAX && {
                    let p = self.t.nodes[n].parent;
                    self.t.nodes[p].kids.iter().find(|&&k| matches!(self.t.nodes[k].kind, Kind::El { .. })) == Some(&n)
                };
                if !first {
                    self.space = true;
                }
            }
            "ul" | "ol" => {
                let start = self.t.attr(n, "start").and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(1);
                self.lists.push(if name == "ol" { Some(start) } else { None });
            }
            "li" => {
                let depth = self.lists.len().max(1);
                let mark = match self.lists.last_mut() {
                    Some(Some(k)) => {
                        let m = format!("{k}.");
                        *k += 1;
                        m
                    }
                    _ => "-".to_string(),
                };
                let indent = "  ".repeat(depth - 1);
                self.words(&format!("{indent}{mark}"));
                self.space = true;
            }
            "blockquote" => self.quote += 1,
            "pre" | "listing" | "xmp" | "plaintext" => self.pre += 1,
            "a" => {
                if self.links {
                    self.link_words = Some(String::new());
                }
            }
            _ => {}
        }
        let kids = self.t.nodes[n].kids.clone();
        for k in kids {
            self.node(k);
        }
        match name {
            "ul" | "ol" => {
                self.lists.pop();
            }
            "blockquote" => {
                self.breaks(2);
                self.quote -= 1;
            }
            "pre" | "listing" | "xmp" | "plaintext" => self.pre -= 1,
            "a" => {
                if let Some(words) = self.link_words.take() {
                    if let Some(href) = self.t.attr(n, "href") {
                        let href = tidy_url(href);
                        let shown = |u: &str| {
                            u.trim_start_matches("mailto:")
                                .trim_start_matches("tel:")
                                .trim_start_matches("https://")
                                .trim_start_matches("http://")
                                .trim_end_matches('/')
                                .to_string()
                        };
                        let fits = matches!(scheme(&href).as_deref(), Some("http" | "https" | "mailto" | "tel"));
                        if fits && shown(&href) != shown(words.trim()) {
                            if words.trim().is_empty() {
                                self.words(&href);
                            } else {
                                self.space = true;
                                self.words(&format!("<{href}>"));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        if block {
            self.breaks(if para { 2 } else { 1 });
        }
    }
}

/// A document as plain text: block elements on lines of their own (a paragraph, a heading, a
/// table or a list with a blank line around it), `<br>` a line break, an item of a list after
/// `-` or its number, a quote's lines after `> `, a link's address after its words in `<…>`
/// (unless the words are the address), a picture as its `alt`. Spaces run together as a
/// browser runs them, but in `pre`. What is not shown is not said (the head, scripts, styles,
/// what is `hidden` or `display: none`), nor are characters with no width.
pub fn text(src: &str, links: bool) -> String {
    let t = super::parse(src);
    let mut w = Text {
        t: &t,
        links,
        lines: Vec::new(),
        owed: 0,
        space: false,
        quote: 0,
        pre: 0,
        lists: Vec::new(),
        link_words: None,
    };
    if let Some(b) = t.part("body") {
        for &k in &t.nodes[b].kids.clone() {
            w.node(k);
        }
    }
    // A blank line is as deep in quotes as the shallower of the lines around it.
    let mut lines: Vec<(usize, String)> = w.lines.into_iter().map(|(d, l)| (d, l.trim_end().to_string())).collect();
    while lines.last().is_some_and(|l| l.1.is_empty()) {
        lines.pop();
    }
    for i in 0..lines.len() {
        if lines[i].1.is_empty() {
            let before = lines[..i].iter().rev().find(|l| !l.1.is_empty()).map_or(0, |l| l.0);
            let after = lines[i..].iter().find(|l| !l.1.is_empty()).map_or(0, |l| l.0);
            lines[i].0 = before.min(after);
        }
    }
    let mut out = String::new();
    for (i, (d, l)) in lines.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if *d > 0 {
            out.push_str(&">".repeat(*d));
            if !l.is_empty() {
                out.push(' ');
            }
        }
        out.push_str(l);
    }
    out
}
