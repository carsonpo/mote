//! What the checker knows of the means for outside services: `webhook.check` and
//! `webhook.once` (runtime/server/webhook.mote), the back end's alone; `check(value, Shape)`
//! and `schema(Shape)` (runtime/shared/check.mote), on either side.

use super::*;

/// The schemes `webhook.check` knows by name (runtime/server/webhook.mote, `hookSchemes`).
pub const SCHEMES: &[&str] = &[
    "stripe",
    "workos",
    "mux",
    "persona",
    "calendly",
    "standard",
    "svix",
    "resend",
    "clerk",
    "polar",
    "loops",
    "supabase",
    "openai",
    "replicate",
    "github",
    "lemonsqueezy",
    "razorpay",
    "linear",
    "notion",
    "calcom",
    "hex",
    "shopify",
    "docusign",
    "square",
    "base64",
    "slack",
    "zoom",
    "twilio",
    "paddle",
    "token",
    "telegram",
    "gitlab",
    "discord",
    "sendgrid",
    "sns",
    "paypal",
    "plaid",
];

/// The fields of a scheme of the program's own, and what each takes.
const CUSTOM: &[(&str, &str)] = &[
    ("hmac", "\"sha256\", \"sha1\", \"sha384\" or \"sha512\""),
    ("over", "a list of parts: \"body\", \"timestamp\", \"id\", \"url\", \"header:<name>\", or text as it is"),
    ("encoding", "\"hex\" or \"base64\""),
    ("header", "the header the signature is in"),
    ("prefix", "what the signature begins with, as `sha256=`"),
    ("timestamp", "the header the moment is in (seconds), held to the tolerance"),
    ("id", "the header the event's id is in, for \"id\" in `over`"),
    ("key", "\"text\" (the secret as it is), \"base64\" or \"hex\""),
];

const CHECK_FIX: &str = "let event = webhook.check(req, \"stripe\", secret(\"STRIPE_WEBHOOK_SECRET\"))?; or {tolerance: 300, url: \"https://…\", header: \"x-…\"} as a fourth value";

impl Checker {
    fn outside_free(&self, e: &Expr, ns: &str) -> bool {
        matches!(e, Expr::Id(n, _) if n == ns && self.lookup(n).is_none())
    }

    /// A call that is one of these, and its type; `None` for any other call.
    pub(super) fn outside_call(&mut self, e: &Expr, callee: &Expr, args: &[Expr]) -> Option<Type> {
        if let Expr::Id(n, at) = callee {
            if (n == "check" || n == "schema") && self.lookup(n).is_none() {
                return Some(self.shape_call(n, *at, args, self.at(e)));
            }
            if n == "lock$" {
                return Some(self.lock_call(args, *at));
            }
            return None;
        }
        let Expr::Member(o, m, _) = callee else { return None };
        if self.outside_free(o, "net") && matches!(m.as_str(), "pace" | "breaker" | "health") {
            return Some(self.host_call(m, args, self.at(e)));
        }
        if !self.outside_free(o, "webhook") {
            return None;
        }
        let p = self.at(e);
        if !self.server {
            self.each(args);
            let msg = format!(
                "`webhook.{m}` is the back end's: a page is never sent a service's webhook, and holds no secret"
            );
            self.err(p, "H092", &msg, Some("call it in a `server route`"));
            return Some(Y::Unknown);
        }
        Some(match m.as_str() {
            "check" => {
                if args.len() < 3 || args.len() > 4 {
                    self.err(p, "H064", "`webhook.check` takes the request, a scheme and the secret", Some(CHECK_FIX));
                }
                if let Some(a) = args.first() {
                    let t = self.infer(a, None);
                    if !(handle_of(&t) == Some("request") || matches!(t, Y::Unknown | Y::Rec(_) | Y::Shape(_))) {
                        let msg = format!(
                            "`webhook.check` takes the route's request (or {{body, headers, url}}), and this is {}",
                            self.show(&t)
                        );
                        self.err(self.at(a), "H064", &msg, Some(CHECK_FIX));
                    }
                }
                if let Some(s) = args.get(1) {
                    self.webhook_scheme(s);
                }
                self.data_arg(args.get(2), "`webhook.check`'s secret", p);
                if let Some(a) = args.get(3) {
                    let want = Y::Rec(vec![
                        ("tolerance".into(), opt(Y::Num)),
                        ("url".into(), opt(Y::Str)),
                        ("header".into(), opt(Y::Str)),
                        ("prefix".into(), opt(Y::Str)),
                        ("hmac".into(), opt(Y::Str)),
                        // (SNS's and PayPal's: the certificate the message names, fetched by the caller.)
                        ("cert".into(), opt(Y::Str)),
                    ]);
                    self.fit(a, &want, "the options of `webhook.check`");
                }
                Y::Fail(Box::new(Y::Unknown))
            }
            "once" => {
                match args {
                    [a] => {
                        self.fit(a, &Y::Str, "the event's id `webhook.once` takes");
                    }
                    _ => {
                        self.each(args);
                        self.err(
                            p,
                            "H064",
                            "`webhook.once` takes the event's id",
                            Some("webhook.once(event.id) and, under it, what is done once for that event"),
                        );
                    }
                }
                Y::Fail(Box::new(Y::Bool))
            }
            _ => {
                self.each(args);
                self.err(p, "H063", &format!("webhook has no `{m}`"), Some("webhook has check, once"));
                Y::Unknown
            }
        })
    }

    /// A scheme: a name `webhook.check` knows, or a record of the program's own.
    fn webhook_scheme(&mut self, s: &Expr) {
        match s {
            Expr::Str(name) if !SCHEMES.contains(&name.as_str()) => {
                let fix = match near(name, SCHEMES.iter().copied()) {
                    Some(n) => n,
                    None => format!("one of {}, or a record {{hmac, over, header, …}}", SCHEMES.join(", ")),
                };
                self.err(self.at(s), "H316", &format!("`webhook.check` has no scheme \"{name}\""), Some(&fix));
            }
            Expr::Object(fs) => {
                let pos = self.at(s);
                let all = CUSTOM.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ");
                for (k, v) in fs {
                    let Some((_, takes)) = CUSTOM.iter().find(|(n, _)| n == k) else {
                        let msg = format!("a scheme of your own has no field `{k}`");
                        self.err(self.at(v), "H317", &msg, Some(&format!("its fields are {all}")));
                        continue;
                    };
                    let fine = match (k.as_str(), v) {
                        ("hmac", Expr::Str(x)) => matches!(x.as_str(), "sha1" | "sha256" | "sha384" | "sha512"),
                        ("encoding", Expr::Str(x)) => matches!(x.as_str(), "hex" | "base64"),
                        ("key", Expr::Str(x)) => matches!(x.as_str(), "text" | "base64" | "hex"),
                        ("over", Expr::Array(_)) => true,
                        ("over", _) => false,
                        (_, Expr::Str(_)) => true,
                        _ => {
                            self.fit(v, &Y::Str, &format!("`{k}`"));
                            true
                        }
                    };
                    if !fine {
                        let msg = format!("`{k}` in a scheme of your own is {takes}");
                        self.err(self.at(v), "H317", &msg, None);
                    }
                    if let Expr::Array(xs) = v {
                        for x in xs {
                            self.fit(x, &Y::Str, "a part of `over`");
                        }
                    }
                }
                if !fs.iter().any(|(k, _)| k == "header") {
                    self.err(
                        pos,
                        "H317",
                        "a scheme of your own says which header the signature is in",
                        Some("{hmac: \"sha256\", over: [\"timestamp\", \".\", \"body\"], header: \"x-signature\", timestamp: \"x-timestamp\"}"),
                    );
                }
            }
            _ => {
                let t = self.infer(s, None);
                if !matches!(t, Y::Str | Y::Unknown | Y::Rec(_) | Y::Shape(_)) {
                    let msg =
                        format!("the scheme of `webhook.check` is a name or a record, and this is {}", self.show(&t));
                    self.err(self.at(s), "H316", &msg, Some(CHECK_FIX));
                }
            }
        }
    }
}

/// A type written where a value stands, as `check` and `schema` take one: a name (a shape, a
/// model's row, `string`, `number`, …), `[T]` a list of them, `{field: T, …}` a record.
pub fn shape_ty(e: &Expr) -> Option<Ty> {
    match e {
        Expr::Id(n, p) => Some(Ty::Name(n.clone(), *p)),
        Expr::Array(xs) if xs.len() == 1 => shape_ty(&xs[0]).map(|t| Ty::Array(Box::new(t))),
        Expr::Object(fs) if !fs.is_empty() => {
            let mut out = Vec::new();
            for (k, v) in fs {
                out.push((k.clone(), shape_ty(v)?));
            }
            Some(Ty::Record(out))
        }
        _ => None,
    }
}

const SHAPE_FIX: &str = "check(value, Order)? is the value as an Order, or a failure that says where it differs; [Order] a list of them; {total: number, items: [Item]} a record; {extra: \"keep\" | \"drop\" | \"refuse\"} as a third value. schema(Order) is its JSON Schema ({strict: true} for every field required and no others)";

impl Checker {
    /// `check(value, T, {extra})` and `schema(T, {strict})`.
    fn shape_call(&mut self, n: &str, at: Pos, args: &[Expr], p: Pos) -> Type {
        let (wanted, takes) = if n == "check" { (2, "a value and a shape") } else { (1, "a shape") };
        if args.len() < wanted || args.len() > wanted + 1 {
            self.each(args);
            self.err(p, "H318", &format!("`{n}` takes {takes}, and options"), Some(SHAPE_FIX));
            return Y::Unknown;
        }
        if n == "check" {
            self.infer(&args[0], None);
        }
        let named = &args[wanted - 1];
        // (`schema(weatherIn)`: a fn's parameters, what a tool the model may call takes: schema.rs.)
        if n == "schema" {
            if let Expr::Id(f, _) = named {
                if !self.shapes.contains_key(f) && matches!(self.lookup(f).map(|v| &v.declared), Some(Y::Fn(..))) {
                    let strict = Self::strict_of(args.get(1));
                    self.schema_of_fn(f, at, strict, p);
                    return Y::Unknown;
                }
            }
        }
        let Some(ty) = shape_ty(named) else {
            self.err(
                self.at(named),
                "H318",
                &format!("`{n}` takes a shape's name, `[Shape]` or `{{field: Shape}}`"),
                Some(SHAPE_FIX),
            );
            return Y::Unknown;
        };
        let before = self.errs.len();
        let t = self.resolve(&ty);
        if self.errs.len() > before {
            return Y::Unknown;
        }
        if let Some(o) = args.get(wanted) {
            let want = if n == "check" {
                Y::Rec(vec![("extra".into(), opt(Y::Str))])
            } else {
                Y::Rec(vec![("strict".into(), opt(Y::Bool))])
            };
            self.fit(o, &want, &format!("the options of `{n}`"));
            if let Expr::Object(fs) = o {
                if let Some((_, Expr::Str(x))) = fs.iter().find(|f| f.0 == "extra") {
                    if !matches!(x.as_str(), "keep" | "drop" | "refuse") {
                        self.err(
                            self.at(o),
                            "H318",
                            &format!("`extra` is \"keep\", \"drop\" or \"refuse\", and this is \"{x}\""),
                            None,
                        );
                    }
                }
            }
        }
        let mut reached = std::collections::BTreeSet::new();
        if n == "check" {
            let root = self.check_type(&t, &mut reached);
            let mut table = Vec::new();
            let mut done = std::collections::BTreeSet::new();
            while let Some(name) = reached.iter().find(|r| !done.contains(*r)).cloned() {
                done.insert(name.clone());
                let fields = self.shapes.get(&name).cloned().unwrap_or_default();
                let d = self.check_type(&Y::Rec(fields), &mut reached);
                table.push(format!("{}:{d}", crate::diag::json_str(&name)));
            }
            self.outside.borrow_mut().insert(at, format!("{root},{{{}}}", table.join(",")));
            Y::Fail(Box::new(t))
        } else {
            let strict = Self::strict_of(args.get(1));
            let name = match &t {
                Y::Shape(name) => Some(name.clone()),
                _ => None,
            };
            self.schema_of_type(&t, name.as_deref(), at, strict, p);
            Y::Unknown
        }
    }

    /// A type as `check` holds a value to it (api.json's words), noting the shapes it names.
    fn check_type(&self, t: &Type, reached: &mut std::collections::BTreeSet<String>) -> String {
        match t {
            Y::Array(t) => format!("{{\"list\":{}}}", self.check_type(t, reached)),
            Y::Opt(t) => format!("{{\"optional\":{}}}", self.check_type(t, reached)),
            Y::Fail(t) => self.check_type(t, reached),
            Y::Shape(n) => {
                reached.insert(n.clone());
                format!("{{\"shape\":{}}}", crate::diag::json_str(n))
            }
            Y::Rec(fs) => {
                let all: Vec<String> = fs
                    .iter()
                    .filter(|(k, _)| !k.starts_with('$'))
                    .map(|(k, t)| format!("{}:{}", crate::diag::json_str(k), self.check_type(t, reached)))
                    .collect();
                format!("{{\"record\":{{{}}}}}", all.join(","))
            }
            t => api_type(t),
        }
    }
}

/// The kinds of record `net.lookup(host, kind)` asks for.
pub const RECORDS: &[&str] = &["A", "AAAA", "CNAME", "NS", "PTR", "TXT", "MX", "SRV", "CAA"];

/// `net.lookup(host, "MX", {timeout, servers})`: the records of one kind, each kind typed.
pub(super) fn records(c: &mut Checker, args: &[Expr], p: Pos) -> Type {
    let fix = "net.lookup(\"example.com\", \"TXT\")? is its TXT records; MX, SRV and CAA are records, A AAAA CNAME NS PTR TXT texts; {timeout: 5000, servers: [\"1.1.1.1\"]} as a third value";
    if args.len() > 3 {
        c.err(p, "H319", "`net.lookup` takes a host's name, a kind of record, and options", Some(fix));
    }
    c.fit(&args[0], &Y::Str, "the host's name `net.lookup` takes");
    let kind = match &args[1] {
        Expr::Str(k) => {
            if !RECORDS.contains(&k.as_str()) {
                let msg = format!("`net.lookup` has no kind of record \"{k}\"");
                let near = RECORDS.iter().find(|r| r.eq_ignore_ascii_case(k)).map(|r| format!("write \"{r}\""));
                c.err(c.at(&args[1]), "H319", &msg, Some(near.as_deref().unwrap_or(fix)));
            }
            Some(k.as_str())
        }
        other => {
            c.fit(other, &Y::Str, "the kind of record `net.lookup` takes");
            None
        }
    };
    if let Some(o) = args.get(2) {
        let want = Y::Rec(vec![("timeout".into(), opt(Y::Num)), ("servers".into(), opt(Y::Array(Box::new(Y::Str))))]);
        c.fit(o, &want, "the options of `net.lookup`");
    }
    let row = match kind {
        Some("MX") => Y::Rec(vec![("exchange".into(), Y::Str), ("priority".into(), Y::Num)]),
        Some("SRV") => Y::Rec(vec![
            ("name".into(), Y::Str),
            ("port".into(), Y::Num),
            ("priority".into(), Y::Num),
            ("weight".into(), Y::Num),
        ]),
        Some("CAA") => Y::Rec(vec![("critical".into(), Y::Num), ("tag".into(), Y::Str), ("value".into(), Y::Str)]),
        Some(_) => Y::Str,
        None => Y::Unknown,
    };
    Y::Fail(Box::new(Y::Array(Box::new(row))))
}

/// `to` of `net.send`: where the answer is written as it arrives.
pub(super) fn to_file() -> Type {
    Y::Rec(vec![
        ("path".into(), Y::Str),
        ("folder".into(), Y::Opt(Box::new(folder()))),
        ("resume".into(), opt(Y::Bool)),
    ])
}

/// `body: {file, folder, from, length, type}`: a file, or a part of one, sent as it is read.
pub(super) fn file_sent() -> Type {
    Y::Rec(vec![
        ("file".into(), Y::Str),
        ("folder".into(), Y::Opt(Box::new(folder()))),
        ("from".into(), opt(Y::Num)),
        ("length".into(), opt(Y::Num)),
        ("type".into(), opt(Y::Str)),
    ])
}

/// Whether a body written out is a file: it says `file`, and nothing a file does not take.
/// (A JSON body that is only `{file: …}` is sent as JSON when it is not written there: a value;
/// and where its `file` is written as a record or a list, which no path is.)
pub fn file_body(fs: &[(String, Expr)]) -> bool {
    fs.iter().any(|(k, v)| k == "file" && !matches!(v, Expr::Object(_) | Expr::Array(_)))
        && fs.iter().all(|(k, _)| matches!(k.as_str(), "file" | "folder" | "from" | "length" | "type"))
}

const LOCK_FIX: &str = "lock(\"nightly-export\", {for: 600000}) and, under it, what one run at a time does: one that finds it held fails as \"busy\"";

impl Checker {
    /// `lock(name, {for})` + a block.
    fn lock_call(&mut self, args: &[Expr], p: Pos) -> Type {
        if !self.server {
            self.each(args);
            self.err(
                p,
                "H321",
                "`lock` is the back end's: it is held at the models' database",
                Some("lock in a `server fn`, a `job fn` or a route"),
            );
            return Y::Bool;
        }
        if self.fns.is_empty() {
            self.err(
                p,
                "H321",
                "`lock` holds a lease, which something must wait for",
                Some("put it in a `server fn`, a `job fn`, a route or a `server every` block"),
            );
        }
        match args {
            [n] | [n, _] => {
                self.fit(n, &Y::Str, "the name of the lock");
            }
            _ => {
                self.each(args);
                self.err(p, "H321", "`lock` takes a name, and {for: ms}", Some(LOCK_FIX));
            }
        }
        if let Some(o) = args.get(1) {
            self.fit(o, &Y::Rec(vec![("for".into(), opt(Y::Num))]), "the options of `lock`");
        }
        Y::Bool
    }

    /// `net.pace(host, {per, max})`, `net.breaker(host, {after, rest})`, `net.health()`.
    fn host_call(&mut self, m: &str, args: &[Expr], p: Pos) -> Type {
        if !self.server {
            self.each(args);
            let msg = format!("`net.{m}` is the back end's: a page's requests are the browser's");
            self.err(p, "H092", &msg, Some("say it in a `server start` block"));
            return Y::Unknown;
        }
        if m == "health" {
            if !args.is_empty() {
                self.err(p, "H064", "`net.health` takes nothing", None);
            }
            let pace = Y::Rec(vec![
                ("per".into(), Y::Num),
                ("max".into(), Y::Num),
                ("recent".into(), Y::Num),
                ("waiting".into(), Y::Num),
            ]);
            let breaker = Y::Rec(vec![
                ("after".into(), Y::Num),
                ("rest".into(), Y::Num),
                ("failures".into(), Y::Num),
                ("open".into(), Y::Bool),
                ("until".into(), Y::Num),
                ("opened".into(), Y::Num),
            ]);
            return Y::Fail(Box::new(Y::Array(Box::new(Y::Rec(vec![
                ("host".into(), Y::Str),
                ("pace".into(), opt(pace)),
                ("breaker".into(), opt(breaker)),
            ])))));
        }
        let (fields, fix): (&[&str], &str) = if m == "pace" {
            (&["per", "max"], "net.pace(\"api.github.com\", {per: 1000, max: 10}): ten requests begin in any second, and more wait their turn")
        } else {
            (&["after", "rest"], "net.breaker(\"api.example.com\", {after: 5, rest: 30000}): after five tries running that failed, the host is not asked for 30 s")
        };
        if args.len() != 2 {
            self.each(args);
            self.err(p, "H321", &format!("`net.{m}` takes a host, and {{{}}}", fields.join(", ")), Some(fix));
            return Y::None;
        }
        self.fit(&args[0], &Y::Str, "the host");
        if let Expr::Str(h) = &args[0] {
            if h.contains('/') || h.contains(':') || h.is_empty() {
                let msg = format!("`net.{m}` takes a host's name, and \"{h}\" is not one");
                self.err(self.at(&args[0]), "H321", &msg, Some(fix));
            }
        }
        let want =
            Y::Rec(fields.iter().map(|f| (f.to_string(), if m == "pace" { Y::Num } else { opt(Y::Num) })).collect());
        self.fit(&args[1], &want, &format!("the options of `net.{m}`"));
        Y::None
    }
}
