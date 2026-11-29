//! Logs and facts: `log Events`, the event log (an append-only, ordered, durable log the back
//! end writes to in bulk and its consumers read by offset), and `fact Event`, an analytics table
//! (wide, append-mostly, asked by time and grouped). Both are declared like a model, with fields
//! a log of events always wants already there; neither is a model: no page reaches them, no
//! rule is theirs, no `schema.lock` holds them. What they mean at run time is
//! `runtime/server/stream.mote`: a log is tables of segments in a database file of its own, a fact
//! a table in another (SQLite), or in ClickHouse where `MOTE_ANALYTICS` says so.
//!
//! `read` turns the declarations into `Stream`s, refusing what does not fit (H200 to H214); the
//! checker types their operations (`types/stream.rs`); the emitter writes each as a call of the
//! runtime (`emit/stream.rs`), and the build hands the runtime what each is (`data`).

use crate::ast::*;
use crate::diag::{json_str, Diag};
use crate::model::Info;

/// `server on Events(batch)`, `server on Events(batch) as warehouse`: a consumer of a log.
pub const ON_LOG: u8 = 27;

/// The operations of a log, and of a fact.
pub const LOG_OPS: &[&str] = &["append", "appendAll", "read", "since", "last", "rewind", "stats"];
pub const FACT_OPS: &[&str] = &[
    "add",
    "addAll",
    "trend",
    "funnel",
    "retention",
    "paths",
    "stickiness",
    "lifecycle",
    "frequency",
    "people",
    "rows",
    "rollup",
    "forget",
    "alias",
    "sql",
    "dialect",
];

/// The fields every log and fact has unless it says them itself: the type each must keep.
pub const DEFAULTS: &[(&str, &str)] = &[
    ("at", "time"),
    ("name", "string"),
    ("who", "string"),
    ("session", "string"),
    ("app", "string"),
    ("props", "json"),
];

/// The buckets of time a rollup or a query may count by.
pub const BUCKETS: &[&str] = &["hour", "day", "week", "month"];

/// One `log` or `fact`: what it says, and its fields as a model's (`Info`), which is how the
/// checker types its rows and its filters.
#[derive(Clone, Debug)]
pub struct Stream {
    pub decl: StreamDecl,
    pub info: Info,
    /// The consumers of a log: (their name, the fn the block is).
    pub consumers: Vec<(String, String)>,
}

impl Stream {
    pub fn name(&self) -> &str {
        &self.info.name
    }
    pub fn fact(&self) -> bool {
        self.decl.fact
    }
    /// What it is, in a message: "the log `Events`".
    pub fn said(&self) -> String {
        format!("the {} `{}`", if self.fact() { "fact" } else { "log" }, self.name())
    }
    /// A field a query may count by or measure: one of its own, not the id.
    pub fn column(&self, name: &str) -> bool {
        name != "id" && self.info.field(name).is_some()
    }
}

fn bad(errs: &mut Vec<Diag>, pos: Pos, id: &'static str, msg: &str, fix: &str) {
    errs.push(Diag::new(pos, id, msg).fix(fix));
}

fn def(name: &str, ty: &str, pos: Pos) -> ModelField {
    let default = match name {
        "at" => Some(Expr::Id("now".into(), pos)),
        "name" => None,
        "props" => Some(Expr::Object(Vec::new())),
        _ => Some(Expr::Str(String::new())),
    };
    ModelField {
        name: name.into(),
        ty: Ty::Name(ty.into(), pos),
        default,
        always: false,
        key: false,
        unique: false,
        hidden: false,
        private: false,
        gone: 0,
        was: None,
        pos,
    }
}

/// The logs and facts of a program, each checked.
pub fn read(body: &Body, errs: &mut Vec<Diag>) -> Vec<Stream> {
    let mut out: Vec<Stream> = Vec::new();
    let models: Vec<&str> =
        body.items.iter().filter_map(|it| if let Item::Model(m) = it { Some(m.name.as_str()) } else { None }).collect();
    for it in &body.items {
        let Item::Stream(d, st) = it else { continue };
        let what = if st.fact { "fact" } else { "log" };
        if models.contains(&d.name.as_str()) || out.iter().any(|s| s.name() == d.name) {
            let msg = format!("`{}` is the name of two things: a {what} and another model, log or fact", d.name);
            bad(errs, d.pos, "H212", &msg, "give each its own name");
            continue;
        }
        // Lines of a model that a log or a fact has no use for.
        let mut refuse = |pos: Pos, line: &str, why: &str| {
            let msg = format!("{line} is a model's, and `{}` is a {what}: {why}", d.name);
            let fix = if st.fact {
                "a fact has fields, `order`, `partition`, `keep` and `rollup` lines"
            } else {
                "a log has fields, `keep` and `capture` lines"
            };
            bad(errs, pos, "H201", &msg, fix);
        };
        if let Some(r) = d.rules.first() {
            refuse(r.pos, "a rule", "no page reaches it; what a page may know of it is a `server fn`'s to answer");
        }
        if let Some(c) = d.checks.first() {
            refuse(c.2, "`check`", "a row is checked against the fields' types as it comes in");
        }
        if let Some(u) = d.uniques.first() {
            refuse(u.1, "`unique`", "every row is kept as it comes; the id is what is not kept twice");
        }
        if let Some(u) = d.fulltext.first() {
            refuse(u.1, "a full-text index", "ask it by time and by name");
        }
        if let Some(p) = d.confirmed.first() {
            refuse(*p, "`confirmed`", "no page writes it");
        }
        if !st.fact {
            if let Some(i) = d.indexes.first() {
                refuse(i.1, "`index`", "a log is read in order, by offset or by time");
            }
        }
        // A fact's index lines are its own: an index in SQLite, a skipping index elsewhere is not said yet.
        let mut fields: Vec<ModelField> = Vec::new();
        for (n, ty) in DEFAULTS {
            if !d.fields.iter().any(|f| f.name == *n) {
                fields.push(def(n, ty, d.pos));
            }
        }
        for f in &d.fields {
            if f.key || f.unique || f.hidden || f.private || f.always || f.gone != 0 {
                let msg = format!("`{}.{}`: a field of a {what} is a value as it came, and takes no word after its type but `= default`", d.name, f.name);
                bad(errs, f.pos, "H201", &msg, "take the word away; `id` (made for each row) is what tells rows apart");
            }
            if let Some((_, want)) = DEFAULTS.iter().find(|(n, _)| *n == f.name) {
                let given = match &f.ty {
                    Ty::Name(t, _) => t.as_str(),
                    _ => "",
                };
                if given != *want {
                    let msg =
                        format!("`{}.{}` is a field every {what} has, a `{want}`: its type stays", d.name, f.name);
                    bad(errs, f.pos, "H213", &msg, &format!("`{}: {want}`, or a field of another name", f.name));
                    continue;
                }
            }
            // (A model's name as a type: a reference, which a row here cannot hold.)
            let named = match &f.ty {
                Ty::Name(t, _) => Some(t.as_str()),
                Ty::Opt(t) => match &**t {
                    Ty::Name(t, _) => Some(t.as_str()),
                    _ => None,
                },
                _ => None,
            };
            if let Some(m) = named.filter(|t| models.contains(t)) {
                let msg = format!(
                    "`{}.{}` names the model `{m}`, and a {what} keeps texts, numbers, yes-or-nos, times and json",
                    d.name, f.name
                );
                let fix = format!("its key: `{}: string`, and a row says the `{m}`'s id", f.name);
                bad(errs, f.pos, "H211", &msg, &fix);
                continue;
            }
            if f.name == "id" || f.name == "offset" {
                let msg = format!("`{}.{}` is made for each row: a {what} cannot declare it", d.name, f.name);
                bad(errs, f.pos, "H213", &msg, "a field of another name");
                continue;
            }
            fields.push(f.clone());
        }
        let model = Model {
            name: d.name.clone(),
            local: false,
            was: None,
            fields,
            uniques: Vec::new(),
            indexes: if st.fact { d.indexes.clone() } else { Vec::new() },
            fulltext: Vec::new(),
            checks: Vec::new(),
            rules: Vec::new(),
            dropped: Vec::new(),
            confirmed: Vec::new(),
            pos: d.pos,
        };
        // (Its fields as a model's: the shapes of the program are known to it, so a field may be one.)
        let mut alone = Body::default();
        alone.items.push(Item::Model(model));
        for it in &body.items {
            if let Item::Shape { .. } = it {
                alone.items.push(it.clone());
            }
        }
        let schema = crate::model::read(&alone, errs);
        let Some(info) = schema.models.into_iter().next() else { continue };
        for f in &info.fields {
            let file = f.file || matches!(&f.ty, Ty::Name(n, _) if n == "bytes");
            if f.refm.is_some() || file || f.kind == 'y' {
                let msg = format!("`{}.{}`: a {what} keeps texts, numbers, yes-or-nos, times and json", d.name, f.name);
                let fix = "a reference is its key (`order: string`); a file is kept by the program's models, and a row here says its id";
                bad(errs, f.pos, "H211", &msg, fix);
            }
        }
        // `keep`
        if let Some((n, p)) = st.keep_days {
            if n < 1.0 {
                bad(errs, p, "H200", "`keep` keeps a day at least", "`keep 1 day`, `keep 30 days`");
            }
        }
        if let (Some((_, p)), true) = (st.keep_bytes, st.fact) {
            let msg =
                format!("`{}` is a fact, kept as long as `keep … days` says: how much is the log's to say", d.name);
            bad(errs, p, "H200", &msg, "`keep 400 days`");
        }
        if let Some((n, p)) = st.keep_bytes {
            if n < 1e6 {
                bad(errs, p, "H200", "a log keeps a megabyte at least", "`keep 500 MB`, `keep 2 GB`");
            }
        }
        if let (Some(p), true) = (st.capture, st.fact) {
            let msg = format!("`capture` takes events from outside into a log, and `{}` is a fact", d.name);
            bad(errs, p, "H204", &msg, "say `capture` in a `log`, and move its events here with a consumer: `server on Events(batch)`, then `Event.addAll(batch)`");
        }
        // `order`, `partition`
        let own: Vec<&str> = info.fields.iter().map(|f| f.name.as_str()).collect();
        if let Some((names, p)) = &st.order {
            if !st.fact {
                bad(
                    errs,
                    *p,
                    "H202",
                    "a log is kept in the order its rows came: `order` is a fact's",
                    "take the line away",
                );
            }
            for n in names {
                if !own.contains(&n.as_str()) || n == "props" {
                    let msg = format!("`order {n}`: `{}` has no field `{n}` to keep its rows in order by", d.name);
                    let have: Vec<&str> = own.iter().copied().filter(|n| *n != "props").collect();
                    bad(errs, *p, "H202", &msg, &format!("its fields: {}", have.join(", ")));
                }
            }
        }
        if let Some((w, p)) = &st.partition {
            if !st.fact {
                bad(
                    errs,
                    *p,
                    "H202",
                    "a log is cut into segments by itself: `partition` is a fact's",
                    "take the line away",
                );
            } else if !matches!(w.as_str(), "month" | "day" | "none") {
                let msg = format!("`partition {w}`: a fact is partitioned by month, by day, or not at all");
                bad(errs, *p, "H202", &msg, "`partition month` (unsaid), `partition day`, `partition none`");
            }
        }
        // `rollup`
        for (i, r) in st.rollups.iter().enumerate() {
            if !st.fact {
                bad(
                    errs,
                    r.pos,
                    "H203",
                    "a rollup is a fact's: a log is read in order by its consumers",
                    "say the rollup in a `fact`, and move the log's events there with a consumer",
                );
                break;
            }
            if st.rollups[..i].iter().any(|o| o.name == r.name) {
                bad(
                    errs,
                    r.pos,
                    "H203",
                    &format!("two rollups of `{}` are called `{}`", d.name, r.name),
                    "give each its own name",
                );
            }
            if r.measures.is_empty() {
                let msg = format!("`rollup {}` counts nothing", r.name);
                bad(errs, r.pos, "H203", &msg, "say what: `count`, `uniq(who)`, `sum(total)`, `min(ms)`, `max(ms)`");
            }
            for b in &r.by {
                if !BUCKETS.contains(&b.as_str()) && (!own.contains(&b.as_str()) || b == "props" || b == "id") {
                    let msg = format!("`rollup {}` is by `{b}`, and `{}` has no such field", r.name, d.name);
                    let fix = format!(
                        "a field ({}) or a bucket of its time: hour, day, week, month",
                        own.iter().copied().filter(|n| *n != "props" && *n != "id").collect::<Vec<_>>().join(", ")
                    );
                    bad(errs, r.pos, "H203", &msg, &fix);
                }
            }
            for (m, f, _) in &r.measures {
                if m == "count" {
                    continue;
                }
                let field = info.field(f);
                let number = field.is_some_and(|x| matches!(x.kind, 'n' | 'i'));
                let ok = match m.as_str() {
                    "uniq" => field.is_some_and(|x| x.kind != 'j'),
                    _ => number,
                };
                if !ok {
                    let msg = match (m.as_str(), field) {
                        (_, None) => format!("`{m}({f})`: `{}` has no field `{f}`", d.name),
                        ("uniq", _) => {
                            format!("`uniq({f})`: `{f}` is json, and different values of it are not counted")
                        }
                        _ => format!("`{m}({f})`: `{f}` is not a number"),
                    };
                    bad(
                        errs,
                        r.pos,
                        "H203",
                        &msg,
                        "`count`, `uniq(field)`, and of a number `sum`, `min`, `max`, `avg`",
                    );
                }
            }
        }
        out.push(Stream { decl: st.clone(), info, consumers: Vec::new() });
    }
    // The consumers of each log.
    for it in &body.items {
        let Item::Func { name, params, thread: ON_LOG, pos, .. } = it else { continue };
        let mut parts = name.split('$');
        let (_, log, consumer) = (parts.next(), parts.next().unwrap_or(""), parts.next().unwrap_or("main"));
        let Some(s) = out.iter_mut().find(|s| s.name() == log) else {
            let logs: Vec<String> = Vec::new();
            let fix = crate::types::near(log, logs.iter().map(|s| s.as_str()))
                .unwrap_or_else(|| "declare it: `log Events`, and its fields".into());
            bad(errs, *pos, "H205", &format!("`server on {log}(batch)`: there is no log `{log}`"), &fix);
            continue;
        };
        if s.fact() {
            let msg =
                format!("`server on {log}(batch)` reads a log, and `{log}` is a fact: it is asked, not read in order");
            bad(
                errs,
                *pos,
                "H205",
                &msg,
                "a consumer reads a `log`: `server on Events(batch)`, and in it `Event.addAll(…)`",
            );
            continue;
        }
        if params.len() != 1 {
            let msg = format!("`server on {log}` is handed one value: the batch, a list of `{log}` rows");
            bad(
                errs,
                *pos,
                "H205",
                &msg,
                &format!("`server on {log}(batch)`, or `server on {log}(batch) as warehouse`"),
            );
        }
        if s.consumers.iter().any(|(c, _)| c == consumer) {
            let msg = format!("two consumers of `{log}` are called `{consumer}`: each keeps its own place in the log");
            bad(errs, *pos, "H205", &msg, &format!("name one: `server on {log}(batch) as warehouse`"));
            continue;
        }
        s.consumers.push((consumer.to_string(), name.clone()));
    }
    out
}

/// What the runtime is told of every log and fact (`STS({…})`): the fields as the model engine
/// reads them, and each one's own lines.
pub fn data(streams: &[Stream]) -> String {
    let mut out = Vec::new();
    for s in streams {
        let model = crate::model::data(&s.info, "");
        // (`Name:{…}`: the part after the name, without its closing brace, to add to.)
        let inner = &model[s.name().len() + 2..model.len() - 1];
        let d = &s.decl;
        let mut more = vec![format!("fact:{}", d.fact as u8)];
        let days = d.keep_days.map(|k| k.0).unwrap_or(if d.fact { 400.0 } else { 7.0 });
        more.push(format!("keep:[{days},{}]", d.keep_bytes.map(|k| k.0).unwrap_or(0.0)));
        if d.capture.is_some() {
            more.push("capture:1".into());
        }
        if d.fact {
            let order = match &d.order {
                Some((names, _)) => names.clone(),
                None => ["app", "name", "at"].iter().map(|s| s.to_string()).collect(),
            };
            more.push(format!("order:[{}]", order.iter().map(|n| json_str(n)).collect::<Vec<_>>().join(",")));
            let part = d.partition.as_ref().map(|p| p.0.as_str()).unwrap_or("month");
            more.push(format!("part:{}", json_str(part)));
            let indexes: Vec<String> = s
                .info
                .indexes
                .iter()
                .map(|l| format!("[{}]", l.iter().map(|n| json_str(n)).collect::<Vec<_>>().join(",")))
                .collect();
            more.push(format!("indexes:[{}]", indexes.join(",")));
            let rollups: Vec<String> = d
                .rollups
                .iter()
                .map(|r| {
                    let by: Vec<String> = r.by.iter().map(|b| json_str(b)).collect();
                    let ms: Vec<String> = r
                        .measures
                        .iter()
                        .map(|(m, f, n)| format!("[{},{},{}]", json_str(m), json_str(f), json_str(n)))
                        .collect();
                    format!("{{name:{},by:[{}],m:[{}]}}", json_str(&r.name), by.join(","), ms.join(","))
                })
                .collect();
            more.push(format!("rollups:[{}]", rollups.join(",")));
        }
        out.push(format!("{}:{{{inner},{}}}", s.name(), more.join(",")));
    }
    format!("{{{}}}", out.join(","))
}
