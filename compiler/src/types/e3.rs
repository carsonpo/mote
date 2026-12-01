//! What the checker knows of the back end's words an admin page is made of (`crate::e3`):
//! `models.list()`, `models.of(name)`, `auth.list`, `auth.sessions`, `app.info()`,
//! `app.access()`. Each is the back end's alone: none asks who is calling.

use super::*;

/// The operations of a model chosen at run time.
pub const GENERIC: &[&str] = &["get", "one", "find", "count", "has", "search", "searchCount", "add", "set", "del"];

const MODELS_FIX: &str = "models.list() describes the program's models; models.of(name).find(filter, options) is an operation on one (get one find count has search searchCount add set del), past the rules; models.of(name).as(me).find(…) asks as the caller's page would";

fn person() -> Type {
    Y::Rec(vec![("id".into(), Y::Str), ("email".into(), Y::Str)])
}

fn acting() -> Type {
    Y::Array(Box::new(Y::Rec(vec![
        ("who".into(), person()),
        ("look".into(), Y::Bool),
        ("until".into(), Y::Num),
        ("app".into(), Y::Str),
    ])))
}

/// One model, as `models.list()` describes it.
fn described() -> Type {
    let field = Y::Rec(vec![
        ("name".into(), Y::Str),
        ("type".into(), Y::Str),
        ("kind".into(), Y::Str),
        ("file".into(), Y::Bool),
        ("ref".into(), opt(Y::Str)),
        ("optional".into(), Y::Bool),
        ("hidden".into(), Y::Bool),
        ("private".into(), Y::Bool),
        ("unique".into(), Y::Bool),
        ("filled".into(), opt(Y::Str)),
    ]);
    Y::Rec(vec![
        ("name".into(), Y::Str),
        ("key".into(), Y::Str),
        ("fields".into(), Y::Array(Box::new(field))),
        (
            "rules".into(),
            Y::Rec(vec![
                ("read".into(), Y::Bool),
                ("add".into(), Y::Bool),
                ("change".into(), Y::Bool),
                ("remove".into(), Y::Bool),
            ]),
        ),
        ("changes".into(), opt(Y::Array(Box::new(Y::Str)))),
        ("readonly".into(), Y::Bool),
        ("search".into(), Y::Array(Box::new(Y::Str))),
        ("pointedAt".into(), Y::Array(Box::new(Y::Rec(vec![("model".into(), Y::Str), ("field".into(), Y::Str)])))),
    ])
}

impl Checker {
    fn e3_free(&self, e: &Expr, ns: &str) -> bool {
        matches!(e, Expr::Id(n, _) if n == ns && self.lookup(n).is_none())
    }

    /// `models.of(name)` or `models.of(name).as(me)`: the name's expression.
    fn e3_of<'a>(&self, recv: &'a Expr) -> Option<&'a [Expr]> {
        let Expr::Call(c, args) = recv else { return None };
        match &**c {
            Expr::Member(o, m, _) if m == "of" && self.e3_free(o, "models") => Some(args),
            Expr::Member(o, m, _) if m == "as" => self.e3_of(o),
            _ => None,
        }
    }

    /// The back end's alone: a page that says it is told so. True when it was said in a page.
    fn e3_page(&mut self, p: Pos, what: &str, id: &'static str, args: &[Expr]) -> bool {
        if self.server {
            return false;
        }
        self.each(args);
        let msg = format!("`{what}` is the back end's: it does not ask who is calling");
        self.err(
            p,
            id,
            &msg,
            Some("call it in a `server fn` whose `requires` says who may, and return what the page may know"),
        );
        true
    }

    /// A call that is one of these, and its type; `None` for any other call.
    pub(super) fn e3_call(&mut self, e: &Expr, callee: &Expr, args: &[Expr]) -> Option<Type> {
        let Expr::Member(o, m, _) = callee else { return None };
        let p = self.at(e);
        // `models.of(name).find(…)`, `models.of(name).as(me).find(…)`.
        if let Some(name) = self.e3_of(o) {
            let name = name.to_vec();
            if self.e3_page(p, "models.of", "H160", args) {
                self.each(&name);
                return Some(Y::Unknown);
            }
            match name.as_slice() {
                [n] => {
                    self.fit(n, &Y::Str, "the name of the model `models.of` takes");
                }
                _ => {
                    self.each(&name);
                    self.err(p, "H160", "`models.of` takes a model's name", Some(MODELS_FIX));
                }
            }
            self.each(args);
            if m == "as" {
                self.err(p, "H160", "`models.of(name).as(me)` goes before an operation", Some(MODELS_FIX));
                return Some(Y::Unknown);
            }
            if !GENERIC.contains(&m.as_str()) {
                let msg = format!("a model chosen at run time has no `{m}`");
                self.err(p, "H160", &msg, Some(MODELS_FIX));
                return Some(Y::Unknown);
            }
            // (A row is `json`: what its fields are is known only as the program runs.)
            return Some(Y::Fail(Box::new(match m.as_str() {
                "count" | "searchCount" => Y::Num,
                "has" => Y::Bool,
                "find" | "search" => Y::Array(Box::new(Y::Unknown)),
                _ => Y::Unknown,
            })));
        }
        if self.e3_free(o, "models") {
            if self.e3_page(p, &format!("models.{m}"), "H160", args) {
                return Some(Y::Unknown);
            }
            self.each(args);
            return Some(match m.as_str() {
                "list" if args.is_empty() => Y::Fail(Box::new(Y::Array(Box::new(described())))),
                "list" => {
                    self.err(p, "H160", "`models.list` takes nothing", Some(MODELS_FIX));
                    Y::Unknown
                }
                "of" => {
                    self.err(p, "H160", "`models.of(name)` is followed by an operation", Some(MODELS_FIX));
                    Y::Unknown
                }
                _ => {
                    self.err(p, "H160", &format!("models has no `{m}`"), Some(MODELS_FIX));
                    Y::Unknown
                }
            });
        }
        // How the app was delivered: `app.build()` (the page's and the back end's), and in a page
        // `app.check()` and `app.update()`.
        if self.e3_free(o, "app") && matches!(m.as_str(), "build" | "check" | "update") {
            self.each(args);
            let fix = "app.build(): the hash of the build this is, a string; app.check(): asks now whether a newer build waits, and gives its hash or \"\"; app.update(): changes to it, and loads the app's windows again (docs/delivery.md)";
            if !args.is_empty() {
                self.err(p, "H370", &format!("`app.{m}` takes nothing"), Some(fix));
            } else if self.server && m != "build" {
                let msg = format!("`app.{m}` is the page's: it is about the build a person's browser keeps");
                self.err(p, "H370", &msg, Some(fix));
            }
            return Some(if m == "update" { Y::Bool } else { Y::Str });
        }
        if self.e3_free(o, "app") {
            if self.e3_page(p, &format!("app.{m}"), "H161", args) {
                return Some(Y::Unknown);
            }
            self.each(args);
            let fix = "app.info(): what this back end is and stands on; app.access(): what `mote check --access --json` says of the program; app.build(): the hash of the build";
            if !args.is_empty() || (m != "info" && m != "access") {
                let msg = if m == "info" || m == "access" {
                    format!("`app.{m}` takes nothing")
                } else {
                    format!("app has no `{m}`")
                };
                self.err(p, "H161", &msg, Some(fix));
                return Some(Y::Unknown);
            }
            if m == "access" {
                return Some(Y::Fail(Box::new(Y::Unknown)));
            }
            let file = Y::Rec(vec![("name".into(), Y::Str), ("bytes".into(), Y::Num)]);
            let setting = Y::Rec(vec![
                ("name".into(), Y::Str),
                ("secret".into(), Y::Bool),
                ("set".into(), Y::Bool),
                ("value".into(), Y::Str),
            ]);
            let snapshots = Y::Rec(vec![
                ("folder".into(), Y::Str),
                ("every".into(), Y::Num),
                ("keep".into(), Y::Num),
                ("taken".into(), Y::Array(Box::new(Y::Num))),
            ]);
            return Some(Y::Fail(Box::new(Y::Rec(vec![
                ("name".into(), Y::Str),
                ("build".into(), Y::Str),
                ("started".into(), Y::Num),
                ("bun".into(), Y::Str),
                ("lines".into(), Y::Num),
                ("data".into(), Y::Array(Box::new(file))),
                ("snapshots".into(), opt(snapshots)),
                ("settings".into(), Y::Array(Box::new(setting))),
                ("shared".into(), Y::Bool),
                ("accounts".into(), Y::Bool),
                ("apps".into(), Y::Array(Box::new(Y::Rec(vec![("name".into(), Y::Str), ("at".into(), Y::Num)])))),
            ]))));
        }
        if self.e3_free(o, "auth") && (m == "list" || m == "sessions") {
            // (In a page it is refused where it is written out, as `auth.find` is: H092.)
            if m == "list" {
                if args.len() > 1 {
                    self.err(
                        p,
                        "H064",
                        "`auth.list` takes what to list, if anything",
                        Some("auth.list({search: \"ada\", after: last, limit: 50}): {rows: [{id, email, made, sessions}], total, next}"),
                    );
                }
                if let Some(a) = args.first() {
                    self.fit(
                        a,
                        &Y::Rec(vec![
                            ("search".into(), opt(Y::Str)),
                            ("after".into(), opt(Y::Str)),
                            ("limit".into(), opt(Y::Num)),
                        ]),
                        "which accounts `auth.list` gives",
                    );
                }
                let row = Y::Rec(vec![
                    ("id".into(), Y::Str),
                    ("email".into(), Y::Str),
                    ("made".into(), Y::Num),
                    ("sessions".into(), Y::Num),
                ]);
                return Some(Y::Fail(Box::new(Y::Rec(vec![
                    ("rows".into(), Y::Array(Box::new(row))),
                    ("total".into(), Y::Num),
                    ("next".into(), opt(Y::Str)),
                ]))));
            }
            self.auth_texts(
                args,
                1,
                "`auth.sessions` takes someone's id",
                "auth.sessions(userId): {who, sessions: [{made, until, here}], actedAs, actingAs}",
                p,
            );
            let session = Y::Rec(vec![("made".into(), Y::Num), ("until".into(), Y::Num), ("here".into(), Y::Bool)]);
            return Some(Y::Fail(Box::new(Y::Rec(vec![
                ("who".into(), opt(person())),
                ("sessions".into(), Y::Array(Box::new(session))),
                ("actedAs".into(), acting()),
                ("actingAs".into(), acting()),
            ]))));
        }
        None
    }
}
