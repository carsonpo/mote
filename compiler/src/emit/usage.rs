//! What is written for usage (`crate::usage`): `track(…)`, and in the page an action's run
//! and a route's showing. With usage off, none of it is written.

use super::*;

impl Gen {
    /// `track("checkout", {plan})`. With usage off it is nothing: its arguments are not worked out.
    pub(crate) fn usage_track(&mut self, args: &[Expr]) -> String {
        if !self.usage.on() {
            return "void 0".into();
        }
        self.u("UG");
        format!("UGT({})", self.args(args))
    }

    /// An action as the page runs it, when usage is on: its run goes through `UGA`, which
    /// says how long it took and whether it failed. (`kept`: the action keeps its own failure.)
    pub(crate) fn usage_action(&mut self, name: &str, kept: bool, run: &str) -> Option<String> {
        if !self.usage.on() || self.server_mode || name.contains('$') {
            return None;
        }
        self.u("UG");
        Some(format!("return UGA({},{},{run})", json_str(name), if kept { format!("${name}") } else { "0".into() }))
    }

    /// A route's markup being built is the route being shown: `UGS("/job/:id")`, the pattern
    /// as written and never the address.
    pub(crate) fn usage_route(&mut self, pattern: &str) -> String {
        if !self.usage.on() || self.server_mode {
            return String::new();
        }
        self.u("UG");
        format!("UGS({});", json_str(pattern))
    }
}
