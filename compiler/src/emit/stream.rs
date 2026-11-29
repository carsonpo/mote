//! What is written for a log's or a fact's operation (`crate::stream`): a call of the
//! runtime's `ST` (runtime/server/stream.mote), which waits.

use super::*;

impl Gen {
    /// `Events.appendAll(rows)` → `await ST("Events","appendAll",[rows])`. None: `recv` is no log or fact.
    pub(crate) fn stream_call(&mut self, recv: &Expr, op: &str, args: &[Expr]) -> Option<String> {
        let Expr::Id(name, _) = recv else { return None };
        if self.lookup(name).is_some() || self.schema.stream(name).is_none() {
            return None;
        }
        // (In the page it is refused by the checker: nothing is written.)
        if !self.server_mode {
            return Some("0".into());
        }
        self.u("ST");
        let a = self.args(args);
        Some(self.wait(format!("ST({},{},[{a}])", json_str(name), json_str(op))))
    }
}
