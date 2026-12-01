//! What a file chooser is told (`fs.pick`, `fs.pickMany`, `fs.pickFolder`), and the
//! files it hands over unread (`picked`).

use super::{file, opt, Checker, Type, Y};
use crate::ast::{Expr, Pos};

/// A file that was chosen and not yet read (`{read: false}`): the browser's own hold on it,
/// and what it says of itself. `fs.bytes(f)` reads it.
pub(super) fn picked() -> Type {
    Y::Rec(vec![
        ("name".into(), Y::Str),
        ("path".into(), Y::Str),
        ("size".into(), Y::Num),
        ("type".into(), Y::Str),
        ("modified".into(), Y::Num),
        ("$picked".into(), Y::Num),
    ])
}

pub(super) const PICKED_HAS: &str = "a picked file has name, path, size, type and modified; its bytes are `fs.bytes(f)?`, its text `fs.text(f)?`, and `img.decode(f)`, `img.info(f)` and `files.upload(f)` take it as it is";

pub(super) fn is_picked(t: &Type) -> bool {
    matches!(t, Y::Rec(fs) if fs.iter().any(|(k, _)| k == "$picked"))
}

impl Checker {
    /// `fs.pick(accept, {camera, read})` and the two that choose several.
    pub(super) fn pick(&mut self, m: &str, args: &[Expr], p: Pos) -> Type {
        let fix = match m {
            "pick" => {
                "fs.pick(\"image/*\", {camera: \"back\"}), or {camera: \"front\"}; {read: false} gives the file unread"
            }
            "pickMany" => "fs.pickMany(\"image/*\", {read: false}) gives the files unread, each read with fs.bytes(f)?",
            _ => "fs.pickFolder(\"image/*\", {read: false}) gives the files unread, each read with fs.bytes(f)?",
        };
        if let Some(a) = args.first() {
            self.fit(a, &Y::Str, &format!("the kinds of file `fs.{m}` offers"));
        }
        if self.server {
            let msg = format!(
                "`fs.{m}` opens the file chooser of the person's device: it is the page's, and the back end has none"
            );
            self.err(p, "H185", &msg, Some("pick in an action of the page, and send the file with files.upload(f)?"));
        }
        let mut unread = false;
        match args {
            [] | [_] => {}
            [_, Expr::Object(fs)] => {
                for (k, v) in fs {
                    match (k.as_str(), v) {
                        ("camera", _) if m != "pick" => {
                            let msg = format!("`fs.{m}` takes no `camera`: a camera gives one picture at a time");
                            let fix = "fs.pick(\"image/*\", {camera: \"back\"}), once for each picture";
                            self.err(p, "H185", &msg, Some(fix));
                        }
                        ("camera", Expr::Str(side)) if matches!(side.as_str(), "back" | "front") => {}
                        ("camera", _) => {
                            let msg = "`camera` is \"back\" or \"front\", written there: which camera a phone opens";
                            self.err(p, "H185", msg, Some(fix));
                        }
                        ("read", Expr::Bool(read)) => unread = !read,
                        ("read", _) => {
                            let msg = "`read` is `true` or `false`, written there: it says what the call gives";
                            self.err(p, "H185", msg, Some(fix));
                        }
                        ("", _) => {
                            let msg = format!("what `fs.{m}` is told is written out, with nothing spread into it");
                            self.err(p, "H185", &msg, Some(fix));
                        }
                        (k, _) => {
                            self.err(p, "H185", &format!("`fs.{m}` has no choice `{k}`"), Some(fix));
                        }
                    }
                }
            }
            [_, _] => {
                let msg = format!("what `fs.{m}` is told after the kinds is a record, written there");
                self.err(p, "H185", &msg, Some(fix));
            }
            _ => {
                let msg = format!("`fs.{m}` takes the kinds of file, and one record of choices");
                self.err(p, "H185", &msg, Some(fix));
            }
        }
        let one = if unread { picked() } else { file() };
        // Several, or a folder's: a list, empty if they choose nothing.
        Y::Fail(Box::new(if m == "pick" { opt(one) } else { Y::Array(Box::new(one)) }))
    }

    /// Says that a file picked unread cannot be kept, or sent, as data, if `t` holds one.
    pub(super) fn no_picked(&mut self, t: &Type, p: Pos, why: &str, fix: &str) {
        if self.holds_picked(t, 0) {
            self.err(p, "H186", why, Some(fix));
        }
    }

    fn holds_picked(&self, t: &Type, depth: u32) -> bool {
        if depth > 8 {
            return false;
        }
        match t {
            t if is_picked(t) => true,
            Y::Array(t) | Y::Opt(t) | Y::Fail(t) => self.holds_picked(t, depth + 1),
            Y::Rec(fs) => fs.iter().any(|(_, t)| self.holds_picked(t, depth + 1)),
            Y::Shape(n) => self.shapes.get(n).is_some_and(|fs| fs.iter().any(|(_, t)| self.holds_picked(t, depth + 1))),
            _ => false,
        }
    }

    /// What `img.decode` and `img.info` are handed: a file's bytes, or a file picked unread.
    pub(super) fn bytes_or_picked(&mut self, a: &Expr, what: &str) {
        if !is_picked(&self.infer(a, None)) {
            self.fit(a, &Y::Bytes, what);
        }
    }

    /// What `fs.bytes` and `fs.text` are handed: a path, or (in a page) a file picked unread.
    pub(super) fn path_or_picked(&mut self, m: &str, args: &[Expr], p: Pos) {
        let Some(a) = args.first() else { return };
        let t = self.infer(a, None);
        if is_picked(&t) && !self.server {
            return;
        }
        if let Y::Rec(fs) = &t {
            let read = fs.iter().any(|(k, _)| k == "data");
            let shown = self.show(&t);
            let msg = format!("`fs.{m}` takes a path, or a file picked with `{{read: false}}`, and this is {shown}");
            let fix = if read { "this one is read: its bytes are its `data`" } else { "fs.bytes(\"notes/last.bin\")?" };
            self.err(p, "H064", &msg, Some(fix));
        }
    }
}
