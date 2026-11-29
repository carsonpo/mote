//! What the checker knows of logs and facts (`crate::stream`): their rows as shapes, and each
//! operation's arguments and what it gives.

use super::*;
use crate::stream::Stream;

/// The words a query of a fact may say, and which operation takes which.
const SPAN: &[&str] = &["last", "from", "to", "where", "name"];

fn rec(fields: &[(&str, Type)]) -> Type {
    Y::Rec(fields.iter().map(|(k, t)| (k.to_string(), t.clone())).collect())
}

fn list(t: Type) -> Type {
    Y::Array(Box::new(t))
}

/// What each query gives: a row of it.
fn answer(op: &str) -> Type {
    match op {
        "trend" => rec(&[("bucket", Y::Str), ("by", Y::Str), ("value", Y::Num)]),
        "funnel" => rec(&[
            ("step", Y::Str),
            ("index", Y::Num),
            ("by", Y::Str),
            ("people", Y::Num),
            ("rate", Y::Num),
            ("dropped", Y::Num),
            ("ms", Y::Num),
        ]),
        "retention" => rec(&[("cohort", Y::Str), ("people", Y::Num), ("after", list(Y::Num)), ("kept", list(Y::Num))]),
        "paths" => rec(&[("step", Y::Num), ("from", Y::Str), ("to", Y::Str), ("people", Y::Num)]),
        "stickiness" => rec(&[("periods", Y::Num), ("people", Y::Num)]),
        "lifecycle" => rec(&[
            ("bucket", Y::Str),
            ("fresh", Y::Num),
            ("returning", Y::Num),
            ("resurrecting", Y::Num),
            ("dormant", Y::Num),
        ]),
        "frequency" => rec(&[("times", Y::Str), ("people", Y::Num)]),
        "people" => rec(&[("who", Y::Str), ("first", Y::Num), ("last", Y::Num), ("events", Y::Num)]),
        _ => Y::Unknown,
    }
}

/// The words each query takes beyond the span (`last`, `from`, `to`, `where`, `name`).
fn words(op: &str) -> &'static [&'static str] {
    match op {
        "trend" => &["every", "by", "measure", "of", "limit"],
        "funnel" => &["steps", "within", "by"],
        "retention" => &["start", "again", "every", "periods", "by"],
        "paths" => &["start", "steps", "limit"],
        "stickiness" => &["every"],
        "lifecycle" => &["every"],
        "frequency" => &["count"],
        "people" => &["limit", "order"],
        "rows" => &["limit", "order"],
        _ => &[],
    }
}

impl Checker {
    /// Each log and fact as a shape of its fields (a log's rows, as read, carry their `offset`).
    pub(super) fn stream_shapes(&mut self) {
        let schema = self.schema.clone();
        for s in &schema.streams {
            let mut real = Vec::new();
            for f in &s.info.fields {
                let t = match &f.ty {
                    Ty::Name(n, _) if n == "id" => Y::Str,
                    Ty::Name(n, _) if n == "time" => Y::Num,
                    t => self.resolve(t),
                };
                real.push((f.name.clone(), if f.opt { opt(t) } else { t }));
            }
            self.mtypes.insert(s.name().to_string(), real.clone());
            if !s.fact() {
                real.push(("offset".into(), Y::Num));
            }
            self.shapes.insert(s.name().to_string(), real);
        }
    }

    /// `Events`, where it names a log or a fact and nothing of the program's.
    pub(super) fn stream_recv(&self, recv: &Expr) -> Option<Stream> {
        match recv {
            Expr::Id(g, _) if self.lookup(g).is_none() => self.schema.stream(g).cloned(),
            _ => None,
        }
    }

    /// `Events.appendAll(rows)`, `Event.trend({…})`: an operation of a log or a fact.
    pub(super) fn stream_call(&mut self, s: &Stream, op: &str, args: &[Expr], p: Pos) -> Type {
        let name = s.name().to_string();
        let call = format!("{name}.{op}");
        let ops = if s.fact() { crate::stream::FACT_OPS } else { crate::stream::LOG_OPS };
        if !ops.contains(&op) {
            self.each(args);
            let fix = near(op, ops.iter().copied()).unwrap_or_else(|| format!("{} has {}", s.said(), ops.join(", ")));
            self.err(p, "H207", &format!("{} has no `{op}`", s.said()), Some(&fix));
            return Y::Unknown;
        }
        if !self.server {
            self.each(args);
            let msg = format!("{} is the back end's: `{call}` is asked in a `server fn`", s.said());
            let fix =
                "ask it in a `server fn` (or a consumer, a job, `server every`) and give the page what it may know";
            self.err(p, "H206", &msg, Some(fix));
            return Y::Fail(Box::new(Y::Unknown));
        }
        let (least, most, form) = match op {
            "append" | "add" => (1, 1, "(row)"),
            "appendAll" | "addAll" => (1, 1, "(rows)"),
            "read" => (1, 2, "(offset, max)"),
            "since" => (1, 2, "(time, max)"),
            "last" | "stats" | "dialect" => (0, 0, "()"),
            "rewind" => (2, 2, "(consumer, offset)"),
            "rollup" => (1, 2, "(\"name\", {last, from, to, where})"),
            "forget" => (1, 1, "(who)"),
            "alias" => (2, 2, "(visitor, person)"),
            "sql" => (1, 2, "(text, [values])"),
            _ => (1, 1, "({…})"),
        };
        if args.len() < least || args.len() > most || args.iter().any(|a| matches!(a, Expr::Spread(_))) {
            self.each(args);
            self.err(p, "H208", &format!("`{call}` takes {form}"), Some(&format!("`{call}{form}`")));
            return Y::Fail(Box::new(Y::Unknown));
        }
        let row = Y::Shape(name.clone());
        let out = match op {
            "append" | "add" => {
                self.model_row(&s.info, &args[0], false, true, &call);
                Y::Num
            }
            "appendAll" | "addAll" => {
                match &args[0] {
                    Expr::Array(xs) if xs.iter().all(|x| !matches!(x, Expr::Spread(_))) => {
                        for x in xs {
                            self.model_row(&s.info, x, false, true, &call);
                        }
                    }
                    a => {
                        let t = self.infer(a, None);
                        let fits = match strip(&t) {
                            Y::Array(el) => match &*el {
                                // (A log's rows, or another stream's, go in as they are: the fields that are not this one's are let go.)
                                Y::Shape(_) | Y::Unknown | Y::Rec(_) => true,
                                _ => false,
                            },
                            Y::Unknown => true,
                            _ => false,
                        };
                        if !fits {
                            let msg = format!("`{call}` takes a list of rows, and this is {}", self.show(&t));
                            self.err(
                                self.at(a),
                                "H208",
                                &msg,
                                Some(&format!("one row is `{name}.{}`", if s.fact() { "add" } else { "append" })),
                            );
                        }
                    }
                }
                Y::Num
            }
            "read" | "since" => {
                self.fit(&args[0], &Y::Num, &format!("where `{call}` starts"));
                if let Some(m) = args.get(1) {
                    self.fit(m, &Y::Num, "how many rows at most");
                }
                list(row)
            }
            "last" => Y::Num,
            "rewind" => {
                self.fit(&args[0], &Y::Str, "the consumer's name");
                self.fit(&args[1], &Y::Num, "the offset it reads from next");
                if let Expr::Str(c) = &args[0] {
                    if !s.consumers.iter().any(|(n, _)| n == c) {
                        let have: Vec<&str> = s.consumers.iter().map(|(n, _)| n.as_str()).collect();
                        let msg = format!("{} has no consumer `{c}`", s.said());
                        let fix = if have.is_empty() {
                            format!("a consumer is a block: `server on {name}(batch) as {c}`")
                        } else {
                            format!("its consumers: {}", have.join(", "))
                        };
                        self.err(self.at(&args[0]), "H205", &msg, Some(&fix));
                    }
                }
                Y::None
            }
            "stats" => rec(&[
                ("first", Y::Num),
                ("last", Y::Num),
                ("rows", Y::Num),
                ("segments", Y::Num),
                ("bytes", Y::Num),
                ("waiting", Y::Num),
                ("consumers", list(rec(&[("name", Y::Str), ("offset", Y::Num), ("lag", Y::Num)]))),
            ]),
            "dialect" => return Y::Str,
            "forget" => {
                self.fit(&args[0], &Y::Str, "whose rows go");
                Y::Num
            }
            // (A visitor's id is the person's from now on, and back to their first row: `who` goes by the person.)
            "alias" => {
                self.fit(&args[0], &Y::Str, "the visitor's id");
                self.fit(&args[1], &Y::Str, "the person's id");
                Y::None
            }
            "sql" => {
                // (A text with values in it is how SQL is broken into: the values go apart.)
                if matches!(&args[0], Expr::Tpl(ps) if ps.iter().any(|p| matches!(p, TplE::Code(_)))) {
                    let fix = format!(
                        "`{call}(\"… where name = ? and at > ?\", [name, t])`: each `?` is a value, given apart"
                    );
                    self.err(
                        self.at(&args[0]),
                        "H214",
                        "values written into the text of SQL can change what it does",
                        Some(&fix),
                    );
                }
                self.fit(&args[0], &Y::Str, "the SQL");
                if let Some(a) = args.get(1) {
                    self.fit(a, &list(Y::Unknown), "the values of its `?`s");
                }
                Y::Unknown
            }
            "rollup" => {
                let Expr::Str(r) = &args[0] else {
                    self.fit(&args[0], &Y::Str, "the rollup's name");
                    return Y::Fail(Box::new(list(Y::Unknown)));
                };
                let Some(roll) = s.decl.rollups.iter().find(|x| &x.name == r).cloned() else {
                    let have: Vec<&str> = s.decl.rollups.iter().map(|x| x.name.as_str()).collect();
                    let msg = format!("{} has no rollup `{r}`", s.said());
                    let fix = if have.is_empty() {
                        format!("say one in it: `rollup {r} by name, day count, uniq(who)`")
                    } else {
                        format!("its rollups: {}", have.join(", "))
                    };
                    self.err(self.at(&args[0]), "H203", &msg, Some(&fix));
                    return Y::Fail(Box::new(list(Y::Unknown)));
                };
                if let Some(q) = args.get(1) {
                    self.stream_query(s, "rollup", q);
                }
                let mut fields: Vec<(String, Type)> = Vec::new();
                for b in &roll.by {
                    let t = if crate::stream::BUCKETS.contains(&b.as_str()) {
                        Y::Str
                    } else {
                        strip(&self.model_field(&name, b))
                    };
                    fields.push((b.clone(), t));
                }
                for (_, _, n) in &roll.measures {
                    fields.push((n.clone(), Y::Num));
                }
                list(Y::Rec(fields))
            }
            _ => {
                self.stream_query(s, op, &args[0]);
                if op == "rows" {
                    list(row)
                } else {
                    list(answer(op))
                }
            }
        };
        Y::Fail(Box::new(out))
    }

    /// A query of a fact, written out: each word is one the operation takes, of the type it is.
    fn stream_query(&mut self, s: &Stream, op: &str, q: &Expr) {
        let Expr::Object(fs) = q else {
            // (A query worked out elsewhere is checked as it runs.)
            let t = self.infer(q, None);
            if !matches!(strip(&t), Y::Unknown | Y::Rec(_) | Y::Shape(_)) {
                let msg = format!("a query of {} is a record, and this is {}", s.said(), self.show(&t));
                self.err(self.at(q), "H209", &msg, Some("`{last: \"30 days\", every: \"day\"}`"));
            }
            return;
        };
        let own = if op == "rollup" { &[][..] } else { words(op) };
        let fields_of = |s: &Stream| -> String {
            let fs: Vec<&str> = s.info.fields.iter().filter(|f| f.name != "id").map(|f| f.name.as_str()).collect();
            fs.join(", ")
        };
        for (k, v) in fs {
            let at = self.at(v);
            // (`{...base, last}`: what is spread in is checked as it runs.)
            if k.is_empty() {
                self.infer(v, None);
                continue;
            }
            if !SPAN.contains(&k.as_str()) && !own.contains(&k.as_str()) {
                let all: Vec<&str> = SPAN.iter().chain(own.iter()).copied().collect();
                let fix = near(k, all.iter().copied())
                    .unwrap_or_else(|| format!("`{}.{op}` takes {}", s.name(), all.join(", ")));
                self.err(at, "H209", &format!("`{}.{op}` has no `{k}`", s.name()), Some(&fix));
                self.infer(v, None);
                continue;
            }
            match k.as_str() {
                "last" => {
                    let t = self.infer(v, None);
                    if !matches!(strip(&t), Y::Str | Y::Num | Y::Unknown) {
                        self.err(at, "H209", "`last` is a span: \"30 days\", \"12 weeks\", or a number of days", None);
                    }
                    if let Expr::Str(t) = v {
                        if !span_ok(t) {
                            let msg = format!("`last: \"{t}\"` is not a span");
                            self.err(
                                at,
                                "H209",
                                &msg,
                                Some("\"today\", \"24 hours\", \"30 days\", \"12 weeks\", \"6 months\", \"1 year\""),
                            );
                        }
                    }
                }
                "from" | "to" | "within" | "periods" | "limit" => {
                    self.fit(v, &Y::Num, &format!("`{k}`"));
                }
                "steps" if op == "paths" => {
                    self.fit(v, &Y::Num, "how many steps a path is followed");
                }
                "steps" => {
                    self.fit(v, &list(Y::Str), "the steps, each an event's name");
                    if let Expr::Array(xs) = v {
                        if xs.len() < 2 || xs.len() > 12 {
                            self.err(
                                at,
                                "H209",
                                "a funnel has 2 to 12 steps",
                                Some("`steps: [\"signup\", \"/cart\", \"checkout\"]`"),
                            );
                        }
                    }
                }
                "name" => {
                    let t = self.infer(v, None);
                    let ok = match strip(&t) {
                        Y::Str | Y::Unknown => true,
                        Y::Array(el) => matches!(*el, Y::Str | Y::Unknown),
                        _ => false,
                    };
                    if !ok {
                        self.err(at, "H209", "`name` is an event's name, or a list of them", None);
                    }
                }
                "start" | "again" | "order" | "count" => {
                    self.fit(v, &Y::Str, &format!("`{k}`"));
                    let allowed: &[&str] = match k.as_str() {
                        "order" => &["at", "at desc", "events", "last", "first"],
                        "count" => &["days", "sessions", "events", "recency"],
                        _ => &[],
                    };
                    if let (Expr::Str(w), false) = (v, allowed.is_empty()) {
                        if !allowed.contains(&w.as_str()) {
                            let msg = format!("`{k}: \"{w}\"` is not one `{}.{op}` knows", s.name());
                            self.err(at, "H209", &msg, Some(&format!("one of: {}", allowed.join(", "))));
                        }
                    }
                }
                "every" => {
                    self.fit(v, &Y::Str, "`every`");
                    if let Expr::Str(w) = v {
                        let ok = crate::stream::BUCKETS.contains(&w.as_str()) || (op == "trend" && w == "all");
                        if !ok {
                            let msg = format!("`every: \"{w}\"` is not a bucket of time");
                            self.err(
                                at,
                                "H209",
                                &msg,
                                Some("\"hour\", \"day\", \"week\", \"month\" (and for a trend \"all\": one number)"),
                            );
                        }
                    }
                }
                "measure" => {
                    self.fit(v, &Y::Str, "`measure`");
                    if let Expr::Str(w) = v {
                        if !MEASURES.contains(&w.as_str()) {
                            let msg = format!("`measure: \"{w}\"` is not a measure");
                            self.err(at, "H209", &msg, Some(&format!("one of: {}", MEASURES.join(", "))));
                        }
                    }
                }
                "by" | "of" => {
                    self.fit(v, &Y::Str, &format!("`{k}`"));
                    if let Expr::Str(f) = v {
                        let ok = s.column(f) && f != "props"
                            || f.strip_prefix("props.").is_some_and(|p| crate::usage::name_ok(p) && !p.contains(' '));
                        if !ok {
                            let msg = format!("`{k}: \"{f}\"`: {} has no field `{f}`", s.said());
                            let fix = format!("a field ({}), or a property: \"props.plan\"", fields_of(s));
                            self.err(at, "H210", &msg, Some(&fix));
                        } else if k == "of"
                            && !f.starts_with("props.")
                            && !s.info.field(f).is_some_and(|x| matches!(x.kind, 'n' | 'i'))
                        {
                            let msg = format!("`of: \"{f}\"`: what is measured is a number, and `{f}` is not");
                            self.err(at, "H210", &msg, Some("a number field, or a property: \"props.total\""));
                        }
                    }
                }
                "where" => self.stream_where(s, v),
                _ => {
                    self.infer(v, None);
                }
            }
        }
        let has = |w: &str| fs.iter().any(|(k, _)| k == w);
        if op == "funnel" && !has("steps") {
            self.err(
                self.at(q),
                "H209",
                "a funnel says its steps",
                Some("`{steps: [\"signup\", \"checkout\"], within: 24}`"),
            );
        }
        if op == "trend" {
            let measure = fs.iter().find(|(k, _)| k == "measure").and_then(|(_, v)| {
                if let Expr::Str(w) = v {
                    Some(w.as_str())
                } else {
                    None
                }
            });
            if measure.is_some_and(|m| m != "count" && m != "uniq") && !has("of") {
                self.err(
                    self.at(q),
                    "H209",
                    "a sum, an average or a percentile is of a number: say which",
                    Some("`{measure: \"p95\", of: \"ms\"}`"),
                );
            }
        }
    }

    /// `where:` a filter of the fact's fields, as a model's is; `props: {plan: "pro"}` looks inside its properties.
    fn stream_where(&mut self, s: &Stream, v: &Expr) {
        let Expr::Object(fs) = v else {
            self.model_filter(&s.info, v, false);
            return;
        };
        let mut plain = Vec::new();
        for (k, x) in fs {
            if k == "props" {
                match x {
                    Expr::Object(ps) => {
                        for (_, pv) in ps {
                            let t = self.infer(pv, None);
                            let ok = match strip(&t) {
                                Y::Str | Y::Num | Y::Bool | Y::Unknown => true,
                                Y::Array(el) => matches!(*el, Y::Str | Y::Num | Y::Bool),
                                _ => false,
                            };
                            if !ok {
                                let msg = "a property is matched by a text, a number, a yes-or-no, or a list of them";
                                self.err(self.at(pv), "H209", msg, Some("`where: {props: {plan: \"pro\"}}`"));
                            }
                        }
                    }
                    _ => {
                        let msg = "`props` in a filter is a record of the properties to match";
                        self.err(self.at(x), "H209", msg, Some("`where: {props: {plan: \"pro\", gift: false}}`"));
                    }
                }
                continue;
            }
            plain.push((k.clone(), x.clone()));
        }
        self.model_filter(&s.info, &Expr::Object(plain), false);
    }
}

/// What a trend may measure.
pub const MEASURES: &[&str] = &["count", "uniq", "sum", "avg", "min", "max", "p50", "p75", "p90", "p95", "p99"];

/// A span as `last:` says it: "today", "30 days", "12 weeks", "6 months", "1 year", "24 hours".
pub fn span_ok(t: &str) -> bool {
    if t == "today" {
        return true;
    }
    let mut parts = t.split(' ');
    let (Some(n), Some(u), None) = (parts.next(), parts.next(), parts.next()) else { return false };
    n.parse::<u32>().is_ok_and(|n| n >= 1)
        && matches!(u, "hour" | "hours" | "day" | "days" | "week" | "weeks" | "month" | "months" | "year" | "years")
}
