//! What the checker knows of usage: the event a `server on usage(batch)` block is handed,
//! and `track("name", {…})` (`crate::usage`).

use super::*;

/// One thing someone did, as `server on usage(batch)` is handed it (`UsageEvent`).
pub fn event() -> Type {
    Y::Rec(vec![
        ("name".into(), Y::Str),
        ("kind".into(), Y::Str),
        ("at".into(), Y::Num),
        ("user".into(), opt(Y::Str)),
        ("anon".into(), opt(Y::Str)),
        ("session".into(), Y::Str),
        ("route".into(), opt(Y::Str)),
        ("ms".into(), opt(Y::Num)),
        ("ok".into(), opt(Y::Bool)),
        ("failKind".into(), opt(Y::Str)),
        ("props".into(), Y::Unknown),
        ("path".into(), opt(Y::Str)),
        ("title".into(), opt(Y::Str)),
        ("referrer".into(), opt(Y::Str)),
        (
            "utm".into(),
            opt(Y::Rec(
                ["source", "medium", "campaign", "term", "content"]
                    .iter()
                    .map(|k| (k.to_string(), opt(Y::Str)))
                    .collect(),
            )),
        ),
        ("client".into(), opt(client())),
    ])
}

/// What a page's browser is, as its back end was told at the door (`UsageEvent.client`): the
/// browser's own words and settings, and where it is as far as a proxy or a file of addresses
/// says. Never its address.
pub fn client() -> Type {
    Y::Rec(vec![
        ("ua".into(), Y::Str),
        ("brands".into(), Y::Str),
        ("mobile".into(), opt(Y::Bool)),
        ("platform".into(), Y::Str),
        ("lang".into(), Y::Str),
        ("zone".into(), Y::Str),
        ("screen".into(), Y::Num),
        ("viewport".into(), Y::Num),
        ("dpr".into(), Y::Num),
        ("webdriver".into(), Y::Bool),
        ("country".into(), opt(Y::Str)),
        ("region".into(), opt(Y::Str)),
        ("city".into(), opt(Y::Str)),
        ("geoFrom".into(), Y::Str),
    ])
}

const TRACK: &str = "track(\"checkout\"), or track(\"checkout\", {plan: cart.plan, total: cart.total}): a name, and if wanted a flat record of texts, numbers and yes-or-nos";

impl Checker {
    /// `server on usage(batch)`: handed a list of events, and nothing else.
    pub(super) fn usage_block(&mut self, params: &[String], pos: Pos) -> Vec<Type> {
        if params.len() != 1 {
            let fix = "server on usage(batch), and in it: for e in batch, with e.name, e.kind, e.at, e.user, e.anon, e.session, e.route, e.ms, e.ok, e.failKind, e.props";
            self.err(
                pos,
                "H152",
                "`server on usage` is handed what was gathered: one value, a list of events",
                Some(fix),
            );
        }
        params.iter().map(|_| Y::Array(Box::new(event()))).collect()
    }

    /// `track("checkout", {plan, total})`: a measure of the program's own. It gives nothing,
    /// cannot fail, and with usage off is nothing at all.
    pub(super) fn track(&mut self, args: &[Expr], p: Pos) -> Type {
        if args.is_empty() || args.len() > 2 {
            self.each(args);
            self.err(p, "H153", "`track` takes a name, and if wanted a record of properties", Some(TRACK));
            return Y::None;
        }
        self.fit(&args[0], &Y::Str, "what `track` is told happened");
        if let Expr::Str(name) = &args[0] {
            if !crate::usage::name_ok(name) {
                let msg = format!("`{name}` is not a name `track` can keep");
                let fix =
                    "a letter first, then letters, digits, spaces and _ . - : (64 at most): track(\"checkout done\")";
                self.err(self.at(&args[0]), "H153", &msg, Some(fix));
            }
        }
        let Some(props) = args.get(1) else { return Y::None };
        let t = self.infer(props, None);
        // (A `json` value is checked as it is sent: what is not a flat record is dropped.)
        if matches!(t, Y::Unknown) {
            return Y::None;
        }
        let at = self.at(props);
        let Some(fields) = self.fields(&t) else {
            let msg = format!("`track`'s properties are a record, and this is `{}`", self.show(&t));
            self.err(at, "H153", &msg, Some(TRACK));
            return Y::None;
        };
        if fields.len() > 12 {
            let msg = format!("`track` keeps 12 properties at most, and this has {}", fields.len());
            self.err(
                at,
                "H153",
                &msg,
                Some("say the few that are asked about: each is a column someone will break the numbers down by"),
            );
        }
        for (name, t) in &fields {
            let inner = match t {
                Y::Opt(inner) => inner,
                other => other,
            };
            if !matches!(inner, Y::Str | Y::Num | Y::Bool | Y::None | Y::Unknown) {
                let msg = format!(
                    "`track`'s property `{name}` is `{}`: a property is a text, a number or a yes-or-no",
                    self.show(t)
                );
                let fix = "say what is asked about: a list's length (`lines: cart.lines.length`), one field of a record (`plan: cart.plan.name`)";
                self.err(at, "H153", &msg, Some(fix));
            } else if !crate::usage::name_ok(name) || name.contains(' ') {
                let msg = format!("`{name}` is not a property's name `track` can keep");
                self.err(at, "H153", &msg, Some("a letter first, then letters, digits and _ . - : (64 at most)"));
            }
        }
        Y::None
    }
}
