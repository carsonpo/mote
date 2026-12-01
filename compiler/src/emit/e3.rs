//! What is written for the back end's words an admin page is made of: `models.list()`,
//! `models.of(name)`, `auth.list`, `auth.sessions`, `app.info()`, `app.access()`
//! (runtime/server/zz_admin.mote; checked in `types/e3.rs`).
//!
//! Each is written only into the back end's own code. In a page nothing is written (the
//! checker has refused it), and the runtime answers no call of these names: there is no
//! entry for any in the server's table.

use super::*;

/// Whether `r` is what one of these is called on: `models`, `app`, `models.of(name)`,
/// `models.of(name).as(me)`. A call on it waits.
pub fn waits(r: &Expr, locals: &HashSet<String>) -> bool {
    match r {
        Expr::Id(ns, _) => (ns == "models" || ns == "app") && !locals.contains(ns),
        Expr::Call(c, _) => matches!(&**c, Expr::Member(o, m, _) if (m == "of" || m == "as") && waits(o, locals)),
        _ => false,
    }
}

impl Gen {
    fn e3_free(&self, e: &Expr, ns: &str) -> bool {
        matches!(e, Expr::Id(n, _) if n == ns && self.lookup(n).is_none())
    }

    /// `models.of(name)` (false) or `models.of(name).as(me)` (true), and the name's expression.
    fn e3_of<'a>(&self, recv: &'a Expr) -> Option<(&'a Expr, bool)> {
        let Expr::Call(c, args) = recv else { return None };
        match &**c {
            Expr::Member(o, m, _) if m == "of" && self.e3_free(o, "models") => args.first().map(|n| (n, false)),
            Expr::Member(o, m, _) if m == "as" => self.e3_of(o).map(|(n, _)| (n, true)),
            _ => None,
        }
    }

    /// A call that is one of these, written; `None` for any other.
    pub(super) fn e3_call(&mut self, callee: &Expr, args: &[Expr]) -> Option<String> {
        let Expr::Member(o, m, _) = callee else { return None };
        if let Some((name, as_me)) = self.e3_of(o) {
            if !self.server_mode || !crate::types::GENERIC.contains(&m.as_str()) {
                return Some("0".into());
            }
            self.u("MDG");
            let name = self.expr(name);
            let parts = self.args(args);
            let tx = self.atomic.as_ref().map(|t| format!(",{t}")).unwrap_or_default();
            return Some(self.wait(format!("MDGO({name},{},[{parts}],{}{tx})", json_str(m), as_me as u8)));
        }
        // How the app was delivered (runtime/page/delivery.mote, runtime/server/delivery.mote):
        // `app.build()` anywhere but a worker; `app.check()` and `app.update()` in a page.
        if self.e3_free(o, "app") && matches!(m.as_str(), "build" | "check" | "update") {
            if self.server_mode {
                if m == "build" {
                    self.u("APBS");
                    return Some(self.wait("APBS()".into()));
                }
                return Some("0".into());
            }
            let f = match m.as_str() {
                "build" => {
                    self.u("APB");
                    self.build_asked = true;
                    "APB()"
                }
                "check" => "APUC()",
                _ => "APUS()",
            };
            if m != "build" {
                self.u("APU");
                if !self.ask_said {
                    self.err(
                        self.pos,
                        "H369",
                        &format!("`app.{m}` is for a build that waits to be asked for, and this app's builds take over by themselves"),
                        Some("app \"Mail\" update=ask"),
                    );
                }
            }
            return Some(self.wait(f.into()));
        }
        let ns = ["models", "app", "auth"].into_iter().find(|ns| self.e3_free(o, ns))?;
        let (part, f): (&'static str, &str) = match (ns, m.as_str()) {
            ("models", "list") => ("MDG", "MDGL"),
            ("app", "info") => ("INFO", "INFO"),
            ("app", "access") => ("INFO", "INFA"),
            ("auth", "list") => ("AUL", "AULL"),
            ("auth", "sessions") => ("AUL", "AULS"),
            // (Any other word of `auth` is written where the rest of `auth` is.)
            ("auth", _) => return None,
            _ => return Some("0".into()),
        };
        if !self.server_mode {
            // (`models` and `app` in a page: the checker has said so. `auth`: said here, as for `auth.find`.)
            if ns == "auth" {
                self.err(
                    self.pos,
                    "H092",
                    &format!("`auth.{m}` is the back end's: it does not ask who is calling"),
                    Some("call it in a `server fn` whose `requires` says who may, and return what the page may know"),
                );
            }
            return Some("0".into());
        }
        if m == "access" {
            self.e3_access = true;
        }
        if ns == "auth" {
            self.auth = true;
            self.u("AUTH");
        }
        self.u(part);
        let a = self.args(args);
        Some(self.wait(format!("{f}({a})")))
    }
}
