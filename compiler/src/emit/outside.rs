//! What is written for the means for outside services: `webhook.check` and `webhook.once`
//! (runtime/server/webhook.mote; in a page nothing is written: the checker has refused it),
//! `check(value, Shape)` (runtime/shared/check.mote) and `schema(Shape)`, a JSON Schema
//! written out whole (checked, and described, in `types/outside.rs`).

use super::*;

/// Whether `r` is what one of these is called on (`webhook`): a call on it waits. (`net.pace`,
/// `net.breaker` and `net.health` are `net`'s, which waits already.)
pub fn waits(r: &Expr, locals: &HashSet<String>) -> bool {
    matches!(r, Expr::Id(ns, _) if ns == "webhook" && !locals.contains(ns))
}

impl Gen {
    /// A call that is one of these, written; `None` for any other.
    pub(super) fn outside_call(&mut self, callee: &Expr, args: &[Expr]) -> Option<String> {
        if let Expr::Id(n, at) = callee {
            if !matches!(n.as_str(), "check" | "schema") || self.lookup(n).is_some() {
                return None;
            }
            // (What the checker made of the shape; none where it refused it.)
            let Some(described) = self.outside.get(at).cloned() else { return Some("0".into()) };
            if n == "schema" {
                return Some(format!("({described})"));
            }
            self.u("CHK");
            let value = args.first().map(|a| self.expr(a)).unwrap_or_else(|| "undefined".into());
            let options = args.get(2).map(|a| format!(",{}", self.expr(a))).unwrap_or_default();
            return Some(format!("CHKV({value},{described}{options})"));
        }
        let Expr::Member(o, m, _) = callee else { return None };
        // How the back end treats a host: its pace, its breaker; and how each stands.
        if matches!(&**o, Expr::Id(n, _) if n == "net" && self.lookup(n).is_none())
            && matches!(m.as_str(), "pace" | "breaker" | "health")
        {
            if !self.server_mode {
                return Some("0".into());
            }
            self.u("NETS");
            self.u("NPC");
            let a = self.args(args);
            return Some(match m.as_str() {
                "pace" => format!("NPA({a})"),
                "breaker" => format!("NBK({a})"),
                _ => self.wait("NHL()".into()),
            });
        }
        if !matches!(&**o, Expr::Id(n, _) if n == "webhook" && self.lookup(n).is_none()) {
            return None;
        }
        if !self.server_mode {
            return Some("0".into());
        }
        let (part, f) = match m.as_str() {
            "check" => ("WHK", "WHC"),
            "once" => ("WHO", "WHO"),
            _ => return Some("0".into()),
        };
        self.u(part);
        let a = self.args(args);
        Some(self.wait(format!("{f}({a})")))
    }
}

impl Gen {
    /// `lock(name, {for})` + a block (the parser's `lock$`): the lease taken, the block, and the
    /// lease let go however the block ends.
    pub(super) fn outside_stmt(&mut self, s: &Stmt) -> Option<String> {
        let Stmt::If(Expr::Call(c, args), body, None) = s else { return None };
        if !matches!(&**c, Expr::Id(n, _) if n == "lock$") {
            return None;
        }
        if !self.server_mode {
            return Some(String::new());
        }
        self.u("LCK");
        let a = self.args(args);
        let t = self.fresh();
        let take = self.wait(format!("LCK({a})"));
        let b = self.stmts(body);
        Some(format!("{{const {t}={take};try{{{b}}}finally{{await LCKG({t})}}}}"))
    }
}
