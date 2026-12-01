//! What the checker knows of large files read a piece at a time and written as they are
//! made: `fs.open` and the reader it gives, `fs.writer`, `zip.entries`, `zip.open`,
//! `zip.gunzipStream`, `tar.entries`; and `screen.awake` (runtime/shared/files.mote,
//! runtime/page/storage.mote, runtime/page/screen.mote).

use super::{opt, picks, Checker, Type, Y};
use crate::ast::{Expr, Pos};

/// A reader (`fs.open`, `zip.open`, `zip.gunzipStream`): how many bytes there are (none where
/// that is not known before the end: what gunzip gives), and where it is.
pub(super) fn reader() -> Type {
    Y::Rec(vec![("size".into(), opt(Y::Num)), ("at".into(), Y::Num), ("$opened".into(), Y::Num)])
}

/// An entry of a tar archive (`t.next()`): a reader of its bytes, and what it is.
fn tar_entry() -> Type {
    Y::Rec(vec![
        ("name".into(), Y::Str),
        ("kind".into(), Y::Str),
        ("modified".into(), Y::Num),
        ("size".into(), opt(Y::Num)),
        ("at".into(), Y::Num),
        ("$opened".into(), Y::Num),
    ])
}

/// A tar archive read an entry at a time (`tar.entries`).
fn tar_list() -> Type {
    Y::Rec(vec![("$tar".into(), Y::Num)])
}

/// A file written as it is made (`fs.writer`).
pub(super) fn writer() -> Type {
    Y::Rec(vec![("path".into(), Y::Str), ("size".into(), Y::Num), ("$writer".into(), Y::Num)])
}

/// An entry of a .zip, as `zip.entries` lists it.
fn zip_entry() -> Type {
    Y::Rec(vec![
        ("name".into(), Y::Str),
        ("size".into(), Y::Num),
        ("packed".into(), Y::Num),
        ("modified".into(), Y::Num),
        ("folder".into(), Y::Bool),
    ])
}

pub(super) fn is_reader(t: &Type) -> bool {
    matches!(t, Y::Rec(fs) if fs.iter().any(|(k, _)| k == "$opened"))
}

pub(super) const READER_HAS: &str =
    "a reader has size, at, read(n), readAt(offset, n), readUntil(end), line(), find(end), seek(offset), close()";
pub(super) const WRITER_HAS: &str = "a writer has path, size, write(data), close()";
pub(super) const TAR_HAS: &str = "a tar list has next(), close()";
const OPEN_FIX: &str =
    "fs.open(\"cache/index.bin\")?, fs.open(picked)? (a file picked with {read: false}), fs.open(bytes)?";

impl Checker {
    /// What `fs.open`, `zip.entries` and `zip.open` read: a path, a file picked unread, bytes
    /// (and for the zip calls a reader that can read anywhere, `fs.open`'s).
    fn file_arg(&mut self, a: Option<&Expr>, what: &str, reader_too: bool, p: Pos) {
        let Some(a) = a else {
            self.err(p, "H064", &format!("{what} takes a file"), Some(OPEN_FIX));
            return;
        };
        let t = self.infer(a, None);
        let fits = match &t {
            Y::Str | Y::Bytes | Y::Unknown => true,
            t if picks::is_picked(t) => !self.server,
            t if is_reader(t) => reader_too,
            _ => false,
        };
        if !fits {
            let shown = self.show(&t);
            let more = if reader_too { ", a reader," } else { "" };
            let msg = format!("{what} takes a path, a file picked unread{more} or bytes, and this is {shown}");
            let fix = if matches!(&t, Y::Rec(fs) if fs.iter().any(|(k, _)| k == "data")) {
                "this file is read already: pick it with {read: false}, or hand over its `data`"
            } else {
                OPEN_FIX
            };
            self.err(self.at(a), "H064", &msg, Some(fix));
        }
    }

    /// A sealed file's key (`{seal: key}` of `fs.open` and `fs.writer`): 32 bytes, or what
    /// `crypto.aes.key` gave.
    fn seal_key(&mut self, v: &Expr, what: &str) {
        let t = self.infer(v, None);
        let held = matches!(&t, Y::Rec(fs) if fs.iter().any(|f| f.0 == "$key"));
        if !held && !matches!(t, Y::Bytes | Y::Unknown) {
            let msg = format!(
                "{what}'s `seal` is a key of 32 bytes, or what `crypto.aes.key` gave, and this is {}",
                self.show(&t)
            );
            self.err(self.at(v), "H064", &msg, Some("{seal: crypto.aes.key(bytes.hex(secret(\"SPOOL_KEY\"))?)?}"));
        }
    }

    fn one_reader(&mut self, a: Option<&Expr>, what: &str, fix: &str, p: Pos) {
        match a {
            Some(a) => {
                let t = self.infer(a, None);
                if !is_reader(&t) && t != Y::Unknown {
                    let msg = format!("{what} takes a reader, and this is {}", self.show(&t));
                    self.err(self.at(a), "H064", &msg, Some(fix));
                }
            }
            None => self.err(p, "H064", &format!("{what} takes a reader"), Some(fix)),
        }
    }

    /// `fs.open`, `fs.writer`, `zip.entries`, `zip.open`, `zip.gunzipStream`, `tar.entries`,
    /// `screen.awake`; None for any other call.
    pub(super) fn files_call(&mut self, g: &str, m: &str, args: &[Expr], p: Pos) -> Option<Type> {
        Some(match (g, m) {
            ("fs", "open") => {
                self.file_arg(args.first(), "`fs.open`", false, p);
                if let Some(a) = args.get(1) {
                    let fix = "fs.open(path, {seal: key})? reads a file fs.writer(path, {seal: key})? wrote";
                    match a {
                        Expr::Object(fs) => {
                            for (k, v) in fs {
                                if k == "seal" {
                                    self.seal_key(v, "`fs.open`");
                                } else {
                                    let msg = format!("`fs.open` has no choice `{k}`: it has `seal`");
                                    self.err(p, "H413", &msg, Some(fix));
                                }
                            }
                            if !fs.iter().any(|f| f.0 == "seal") {
                                self.err(p, "H475", "`fs.open`'s choices say `seal`, written out", Some(fix));
                            }
                        }
                        _ => {
                            self.infer(a, None);
                            self.err(
                                self.at(a),
                                "H475",
                                "`fs.open`'s choices are written out where it is called: `{seal: key}`",
                                Some(fix),
                            );
                        }
                    }
                }
                if args.len() > 2 {
                    self.err(p, "H064", "`fs.open` takes one file, and perhaps {seal}", Some(OPEN_FIX));
                }
                Y::Fail(Box::new(reader()))
            }
            ("fs", "writer") => {
                let fix = "fs.writer(\"cache/mail.bin\")?, or fs.writer(path, {append: true})? to go on at its end";
                match args.first() {
                    Some(a) => {
                        self.fit(a, &Y::Str, "the path `fs.writer` writes");
                    }
                    None => self.err(p, "H064", "`fs.writer` takes a path", Some(fix)),
                }
                match args.get(1) {
                    None => {}
                    Some(Expr::Object(fs)) => {
                        for (k, v) in fs {
                            if k == "append" {
                                self.fit(v, &Y::Bool, "whether `fs.writer` goes on at the file's end");
                            } else if k == "seal" {
                                self.seal_key(v, "`fs.writer`");
                            } else {
                                let msg = format!("`fs.writer` has no choice `{k}`: it has `append` and `seal`");
                                self.err(p, "H413", &msg, Some(fix));
                            }
                        }
                        let has = |n: &str| fs.iter().any(|f| f.0 == n);
                        if has("seal") && has("append") {
                            self.err(
                                p,
                                "H476",
                                "a sealed file is written whole, from its start: `fs.writer` cannot append to one",
                                Some("fs.writer(path, {seal: key})? writes it afresh; to add to one, read it with fs.open(path, {seal: key})? and write a new one"),
                            );
                        }
                    }
                    Some(a) => {
                        // (`seal` is written out where it is called, never carried in a value: a
                        // file meant to be sealed is never written plain by a choice that got lost.)
                        let t = self.infer(a, None);
                        if matches!(&t, Y::Rec(fs) if fs.iter().any(|f| f.0 == "seal")) {
                            self.err(
                                self.at(a),
                                "H475",
                                "`fs.writer`'s `seal` is written out where it is called: `{seal: key}`",
                                Some("fs.writer(path, {seal: key})?"),
                            );
                        } else {
                            let want = Y::Rec(vec![("append".into(), opt(Y::Bool))]);
                            self.fit(a, &want, "the choices of `fs.writer`");
                        }
                    }
                }
                if args.len() > 2 {
                    self.err(p, "H064", "`fs.writer` takes a path and its choices", Some(fix));
                }
                Y::Fail(Box::new(writer()))
            }
            ("zip", "entries") => {
                self.file_arg(args.first(), "`zip.entries`", true, p);
                if args.len() > 1 {
                    self.err(p, "H064", "`zip.entries` takes one file", None);
                }
                Y::Fail(Box::new(Y::Array(Box::new(zip_entry()))))
            }
            ("zip", "open") => {
                let fix = "zip.open(f, \"Takeout/Mail/All mail.mbox\")?, or zip.open(f, entry)? with an entry of zip.entries(f)?";
                self.file_arg(args.first(), "`zip.open`", true, p);
                match args.get(1) {
                    Some(a) => {
                        let t = self.infer(a, None);
                        if !matches!(t, Y::Str | Y::Unknown) && !self.fits(&t, &zip_entry()) {
                            let msg = format!(
                                "`zip.open` opens an entry by its name, or as `zip.entries` gave it, and this is {}",
                                self.show(&t)
                            );
                            self.err(self.at(a), "H064", &msg, Some(fix));
                        }
                    }
                    None => self.err(p, "H064", "`zip.open` takes the archive and which entry", Some(fix)),
                }
                if args.len() > 2 {
                    self.err(p, "H064", "`zip.open` takes the archive and which entry", Some(fix));
                }
                Y::Fail(Box::new(reader()))
            }
            ("zip", "gunzipStream") => {
                let fix = "zip.gunzipStream(fs.open(f)?)?: what the .gz holds, inflated as it is read";
                self.one_reader(args.first(), "`zip.gunzipStream`", fix, p);
                if args.len() > 1 {
                    self.err(p, "H064", "`zip.gunzipStream` takes one reader", Some(fix));
                }
                Y::Fail(Box::new(reader()))
            }
            ("tar", "entries") => {
                let fix = "tar.entries(zip.gunzipStream(fs.open(f)?)?)?, then t.next()? for each entry";
                self.one_reader(args.first(), "`tar.entries`", fix, p);
                if args.len() > 1 {
                    self.err(p, "H064", "`tar.entries` takes one reader", Some(fix));
                }
                Y::Fail(Box::new(tar_list()))
            }
            ("tar", _) => {
                self.err(p, "H063", &format!("tar has no `{m}`"), Some("tar has entries(reader)"));
                Y::Unknown
            }
            ("screen", "awake") => {
                let fix = "screen.awake(true)? while the work goes on, screen.awake(false)? after";
                if self.server {
                    self.err(p, "H411", "`screen.awake` keeps the person's screen on: it is the page's", Some(fix));
                }
                match args {
                    [a] => {
                        self.fit(a, &Y::Bool, "whether the screen is kept on");
                    }
                    _ => self.err(p, "H411", "`screen.awake` takes true or false", Some(fix)),
                }
                Y::Fail(Box::new(Y::None))
            }
            _ => return None,
        })
    }

    /// A reader's, a writer's and a tar list's methods: what each gives, and whether it waits.
    pub(super) fn files_method(&mut self, handle: &str, m: &str, args: &[Expr], p: Pos) -> (Type, bool) {
        let n = |c: &mut Self, a: Option<&Expr>, what: &str| match a {
            Some(a) => {
                c.fit(a, &Y::Num, what);
            }
            None => c.err(p, "H064", &format!("`{m}` takes {what}"), None),
        };
        let most = |c: &mut Self, k: usize, form: &str| {
            if args.len() > k {
                c.err(p, "H064", &format!("`{m}` takes {form}"), None);
            }
        };
        match (handle, m) {
            ("opened", "read") => {
                n(self, args.first(), "how many bytes");
                most(self, 1, "how many bytes");
                (Y::Fail(Box::new(opt(Y::Bytes))), true)
            }
            ("opened", "readAt") => {
                n(self, args.first(), "where to read from");
                n(self, args.get(1), "how many bytes");
                most(self, 2, "where to read from and how many bytes");
                (Y::Fail(Box::new(Y::Bytes)), true)
            }
            ("opened", "readUntil" | "find") => {
                self.data_arg(args.first(), &format!("a reader's `{m}`"), p);
                most(self, 1, "what to look for, a text or bytes");
                (Y::Fail(Box::new(opt(if m == "find" { Y::Num } else { Y::Bytes }))), true)
            }
            ("opened", "line") => {
                most(self, 0, "nothing");
                (Y::Fail(Box::new(opt(Y::Str))), true)
            }
            ("opened", "seek") => {
                n(self, args.first(), "where to go");
                most(self, 1, "where to go");
                (Y::Fail(Box::new(Y::None)), true)
            }
            ("opened" | "tar", "close") => {
                most(self, 0, "nothing");
                (Y::None, false)
            }
            ("tar", "next") => {
                most(self, 0, "nothing");
                (Y::Fail(Box::new(opt(tar_entry()))), true)
            }
            ("writer", "write") => {
                self.data_arg(args.first(), "a writer's `write`", p);
                most(self, 1, "text or bytes");
                (Y::Fail(Box::new(Y::None)), true)
            }
            ("writer", "close") => {
                most(self, 0, "nothing");
                (Y::Fail(Box::new(Y::None)), true)
            }
            _ => (Y::Unknown, false),
        }
    }
}
