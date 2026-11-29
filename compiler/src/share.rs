//! What a link to the page shows where it is shared (a chat, a feed, a search result, a phone's
//! share sheet): the page's title and description, and its Open Graph and Twitter card tags, from
//! the `app` line and from each `route` that says its own (docs/markup.md, "A shared link").
//!
//! Unsaid, the title is the app's, and the picture is found by its name: `share.png` (or `.jpg`,
//! or `og.png`) beside the entry or in `public/`; with none, the app's icon, as a small card. A
//! picture of the app's own needs the page's whole address: `url=`, or, where the program's back
//! end serves the page, the address each request was sent to (runtime/server/share.mote, `SHP`).

use crate::ast::*;
use crate::diag::{json_str, Diag};
use crate::view::esc;
use std::path::Path;

/// The names a picture is found by, in the order they are looked for.
pub const NAMES: &[&str] = &["share.png", "share.jpg", "share.jpeg", "og.png", "og.jpg", "og.jpeg"];

/// Where the origin goes in what the back end is handed, and where the path goes.
const ORIGIN: &str = "\u{0}";
const PATH: &str = "\u{1}";

pub struct Picture {
    /// A whole address, or a path of the built app (`share.png`).
    pub src: String,
    pub size: Option<(u32, u32)>,
    /// The app's icon, for want of a picture: the card is the small one.
    pub icon: bool,
    /// Where it was said (`image="…"`); none when it was found by its name.
    pub said: Option<Pos>,
}

impl Picture {
    fn whole(&self) -> bool {
        whole(&self.src)
    }
}

/// What a `route` says of itself: `route "/pricing" title="Pricing" description="…" image="p.png"`.
pub struct Route {
    pub pattern: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub image: Option<Picture>,
}

#[derive(Default)]
pub struct Share {
    pub description: Option<String>,
    pub image: Option<Picture>,
    /// `url=`: where the app lives, without a `/` at its end.
    pub url: Option<String>,
    pub routes: Vec<Route>,
    /// The files beside the entry (not in `public/`) that a picture is: the build ships them.
    pub ship: Vec<(String, Vec<u8>)>,
}

fn whole(s: &str) -> bool {
    s.starts_with("https://") || s.starts_with("http://")
}

/// Where the build looks for a file of the program's own: `public/` first, then beside the entry.
/// Gives its bytes, and whether it is beside the entry (and so is shipped by this).
fn own_file(dir: &Path, path: &str) -> Option<(Vec<u8>, bool)> {
    if path.contains("..") {
        return None;
    }
    if let Ok(b) = std::fs::read(dir.join("public").join(path)) {
        return Some((b, false));
    }
    std::fs::read(dir.join(path)).ok().map(|b| (b, true))
}

impl Share {
    /// A picture said with `image="…"` (on the app line, or a route's).
    /// `dir` is the entry's folder when the build ships files (`mote build`).
    pub fn picture(&mut self, s: &str, pos: Pos, dir: Option<&Path>, errs: &mut Vec<Diag>) -> Option<Picture> {
        let low = s.to_ascii_lowercase();
        if low.ends_with(".svg") {
            let msg =
                "a shared link's picture cannot be an SVG: X, Facebook, LinkedIn, Slack and iMessage do not show one";
            errs.push(Diag::new(pos, "H169", msg).fix("draw it as share.svg if you like, and ship it as a PNG (1200 × 630): share.png beside the entry is taken without a word"));
            return None;
        }
        let mut size = None;
        if !whole(s) {
            // A file of the program's own: it must be there when the app is built.
            let path = s.trim_start_matches('/');
            if let Some(d) = dir {
                match own_file(d, path) {
                    Some((bytes, beside)) => {
                        size = crate::pwa::picture_size(&bytes);
                        if beside && !self.ship.iter().any(|f| f.0 == path) {
                            self.ship.push((path.to_string(), bytes));
                        }
                    }
                    None => {
                        let msg = format!("`image=\"{s}\"` is not a file in public/ or beside the entry");
                        errs.push(Diag::new(pos, "H169", &msg).fix(
                            "put the picture beside the entry (share.png) or in public/, or give its whole address",
                        ));
                        return None;
                    }
                }
            }
        }
        Some(Picture { src: s.trim_start_matches('/').to_string(), size, icon: false, said: Some(pos) })
    }

    /// The picture by its name, when none was said: `share.png` and the rest, beside the entry
    /// or in `public/`; else the app's icon (`icon` is the one the build ships, if it is a PNG).
    pub fn find(&mut self, dir: &Path, icon: Option<(&str, Option<(u32, u32)>)>, first: Pos, errs: &mut Vec<Diag>) {
        if self.image.is_some() {
            return;
        }
        for name in NAMES {
            if let Some((bytes, beside)) = own_file(dir, name) {
                let size = crate::pwa::picture_size(&bytes);
                if beside {
                    self.ship.push((name.to_string(), bytes));
                }
                self.image = Some(Picture { src: name.to_string(), size, icon: false, said: None });
                return;
            }
        }
        // A drawing with no picture made of it: the sites that show a link would show nothing.
        for name in ["share.svg", "og.svg"] {
            if own_file(dir, name).is_some() {
                let msg = format!("{name} is a drawing, and a shared link's picture cannot be one: X, Facebook, LinkedIn, Slack and iMessage show only a PNG or a JPEG");
                let png = name.replace(".svg", ".png");
                let fix = format!("make a PNG of it, 1200 × 630, beside it as {png} (it is then the picture, and {name} stays as its source): e.g. open it in a browser and save a screenshot of that size");
                errs.push(Diag::new(first, "H169", &msg).fix(&fix));
                return;
            }
        }
        if let Some((src, size)) = icon {
            self.image = Some(Picture { src: src.to_string(), size, icon: true, said: None });
        }
    }

    /// What each `route` says of itself, from the program's markup and its components'.
    pub fn routes(&mut self, body: &Body, dir: Option<&Path>, errs: &mut Vec<Diag>) {
        let mut found: Vec<(String, Vec<Attr>)> = Vec::new();
        fn walk(ns: &[Node], out: &mut Vec<(String, Vec<Attr>)>) {
            for n in ns {
                match n {
                    Node::Route { pattern, attrs, body, .. } => {
                        if !attrs.is_empty() {
                            out.push((pattern.clone(), attrs.clone()));
                        }
                        walk(body, out);
                    }
                    Node::El(el) => walk(&el.children, out),
                    Node::If(_, a, b, _) => {
                        walk(a, out);
                        walk(b, out);
                    }
                    Node::For { body, .. } => walk(body, out),
                    _ => {}
                }
            }
        }
        walk(&body.view, &mut found);
        for it in &body.items {
            if let Item::Component { body, .. } = it {
                walk(&body.view, &mut found);
            }
        }
        for (pattern, attrs) in found {
            let mut r = Route { pattern: pattern.clone(), title: None, description: None, image: None };
            for a in &attrs {
                match (a.name.as_str(), &a.val) {
                    ("title", Expr::Str(s)) => r.title = Some(s.clone()),
                    ("description", Expr::Str(s)) => r.description = Some(s.clone()),
                    ("image", Expr::Str(s)) => r.image = self.picture(s, a.pos, dir, errs),
                    ("title" | "description" | "image", _) => {
                        let msg = format!("a route's `{}=` is what its tab and a shared link to it say, and takes a string written out: the back end writes it into the page before any code runs", a.name);
                        errs.push(Diag::new(a.pos, "H172", &msg).fix("route \"/pricing\" title=\"Pricing\"; a title that changes as the page is used is `title(…)` in an action, or `root title=(…)`"));
                    }
                    _ => {
                        let msg = format!("a route has no setting `{}`", a.name);
                        errs.push(Diag::new(a.pos, "H172", &msg).fix("route \"/pricing\" title=\"Pricing\" description=\"…\" image=\"pricing.png\": what the tab and a shared link to it say"));
                    }
                }
            }
            if pattern == "*" {
                let msg = "`route \"*\"` is every address no other route is: it has no title or description of its own";
                errs.push(
                    Diag::new(attrs[0].pos, "H172", msg).fix(
                        "give them to the routes that have an address, or to the app: app \"Shop\" \"What it is\"",
                    ),
                );
                continue;
            }
            if !self.routes.iter().any(|o| o.pattern == pattern) {
                self.routes.push(r);
            }
        }
    }

    /// Whether a picture is a file of the program's own, which needs the page's whole address.
    fn own_picture(&self) -> bool {
        self.image.as_ref().is_some_and(|p| !p.whole())
            || self.routes.iter().any(|r| r.image.as_ref().is_some_and(|p| !p.whole()))
    }

    /// With no `url=`, and nothing to serve the page that knows its address (no back end): a
    /// picture that was said is refused, one found by its name is left out and said, the icon is
    /// left out quietly. (`served`: a back end serves the page, and writes the address in.)
    pub fn settle(&mut self, served: bool, errs: &mut Vec<Diag>, warnings: &mut Vec<Diag>, first: Pos) {
        if self.url.is_some() || served || !self.own_picture() {
            return;
        }
        let fix = "say where the app lives: app … url=\"https://example.com\" (the picture is then https://example.com/share.png); a page its own back end serves needs none";
        let mut told = |p: &Picture| {
            if let Some(pos) = p.said {
                let msg = format!(
                    "`image=\"{}\"` needs the page's whole address: a site showing the link fetches the picture itself",
                    p.src
                );
                errs.push(Diag::new(pos, "H169", &msg).fix(fix));
            } else if !p.icon {
                let msg = format!("{} is not in the page's tags: a site showing a link fetches the picture itself, and nothing says the page's whole address", p.src);
                warnings.push(Diag::new(first, "H169", &msg).fix(fix));
            }
        };
        if let Some(p) = &self.image {
            if !p.whole() {
                told(p);
                self.image = None;
            }
        }
        for r in &mut self.routes {
            if let Some(p) = &r.image {
                if !p.whole() {
                    told(p);
                    r.image = None;
                }
            }
        }
    }

    /// The paths of the built app that are a shared link's pictures (not cached by the service
    /// worker: a site showing the link fetches them, a reader's page never does).
    pub fn pictures(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in self.image.iter().chain(self.routes.iter().filter_map(|r| r.image.as_ref())) {
            if !p.whole() && !p.icon && !out.contains(&p.src) {
                out.push(p.src.clone());
            }
        }
        out
    }

    /// The page's title and the tags after it, for the app (`route` none) or a route. `origin` is
    /// the page's whole address without a `/` at its end, when it is known; `path` the address
    /// in the app (`/`, `/pricing`).
    pub fn block(&self, app: &str, origin: Option<&str>, path: &str, route: Option<&Route>) -> String {
        let title = route.and_then(|r| r.title.as_deref()).unwrap_or(app);
        let description = route.and_then(|r| r.description.as_deref()).or(self.description.as_deref());
        let picture = route.and_then(|r| r.image.as_ref()).or(self.image.as_ref());
        let meta = |k: &str, n: &str, v: &str| format!("<meta {k}=\"{n}\" content=\"{}\">", esc(v, true));
        let mut o = format!("<title>{}</title>", esc(title, false));
        if let Some(d) = description {
            o.push_str(&meta("name", "description", d));
        }
        o.push_str(&meta("property", "og:type", "website"));
        o.push_str(&meta("property", "og:site_name", app));
        o.push_str(&meta("property", "og:title", title));
        if let Some(d) = description {
            o.push_str(&meta("property", "og:description", d));
        }
        if let Some(u) = origin {
            let here = format!("{u}{path}");
            o.push_str(&meta("property", "og:url", &here));
            o.push_str(&format!("<link rel=canonical href=\"{}\">", esc(&here, true)));
        }
        let image = picture.and_then(|p| match (p.whole(), origin) {
            (true, _) => Some(p.src.clone()),
            (false, Some(u)) => Some(format!("{u}/{}", p.src)),
            (false, None) => None,
        });
        if let (Some(i), Some(p)) = (&image, picture) {
            o.push_str(&meta("property", "og:image", i));
            if let Some((w, h)) = p.size {
                o.push_str(&meta("property", "og:image:width", &w.to_string()));
                o.push_str(&meta("property", "og:image:height", &h.to_string()));
            }
        }
        let large = image.is_some() && picture.is_some_and(|p| !p.icon);
        o.push_str(&meta("name", "twitter:card", if large { "summary_large_image" } else { "summary" }));
        o.push_str(&meta("name", "twitter:title", title));
        if let Some(d) = description {
            o.push_str(&meta("name", "twitter:description", d));
        }
        if let Some(i) = &image {
            o.push_str(&meta("name", "twitter:image", i));
        }
        o
    }

    /// The page's own block, as the built file has it: whole addresses only where `url=` says them.
    pub fn page(&self, app: &str) -> String {
        self.block(app, self.url.as_deref(), "/", None)
    }

    /// What the back end is handed to write each page it serves (`SHPS(…)`, runtime/server/share.mote):
    /// the block the built file has, and the app's and each route's with the origin and the path
    /// left to be put in. None when the built file is already what every address is to show.
    pub fn for_back_end(&self, app: &str) -> Option<String> {
        if self.url.is_some() && self.routes.is_empty() {
            return None;
        }
        let origin = self.url.as_deref().unwrap_or(ORIGIN);
        let routes: Vec<String> = self
            .routes
            .iter()
            .map(|r| format!("[{},{}]", json_str(&r.pattern), json_str(&self.block(app, Some(origin), PATH, Some(r)))))
            .collect();
        Some(format!(
            "SHPS({{page:{},app:{},routes:[{}]}});",
            json_str(&self.page(app)),
            json_str(&self.block(app, Some(origin), PATH, None)),
            routes.join(",")
        ))
    }
}
