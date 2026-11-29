//! What the checker knows of the app's own words and of formats: `t("key", {…})` against the
//! keys of the first `words` (`crate::words`), `words.lang`, `words.choose`, `fmt.…`, `screen.lang`.

use super::*;

impl Checker {
    /// `t("cart.items", {n: count})`: the key written out and one the app's words have; the
    /// values every `{name}` of its text, and no others; `n`, a number, where it has forms for a count.
    pub(super) fn words_say(&mut self, args: &[Expr], p: Pos) -> Type {
        let table = crate::words::TABLE.with(|t| t.borrow().clone());
        let Some(table) = table else {
            self.each(args);
            let fix = "words \"en\"\n  hello = \"Hello, {name}!\"\nthen t(\"hello\", {name})";
            self.err(p, "H248", "`t(…)` says the app's own words, and it has none", Some(fix));
            return Y::Str;
        };
        if self.server {
            let fix = "say it on the page, or hand the words in from the page as an argument";
            self.err(
                p,
                "H248",
                "`t(…)` is the page's: the language is the reader's, and a `server fn` has none",
                Some(fix),
            );
        }
        let first = table.langs.first().cloned().unwrap_or_default();
        let (key, values) = match args {
            [Expr::Str(k)] => (k.clone(), None),
            [Expr::Str(k), v] => (k.clone(), Some(v)),
            _ => {
                self.each(args);
                let fix = "t(\"cart.items\", {n: count}): the key as it is written in `words`, then the values of its `{name}`s";
                self.err(p, "H248", "`t` takes a key written out, and the values of its text", Some(fix));
                return Y::Str;
            }
        };
        let Some(k) = table.keys.get(&key) else {
            if let Some(v) = values {
                self.infer(v, None);
            }
            let fix = near(&key, table.keys.keys().map(|k| k.as_str()))
                .unwrap_or_else(|| format!("say it in `words \"{first}\"` first: `{key} = \"…\"`"));
            self.err(p, "H248", &format!("the app's words have no `{key}`"), Some(&fix));
            return Y::Str;
        };
        let given: Vec<(String, Expr)> = match values {
            None => Vec::new(),
            Some(Expr::Object(fs)) if fs.iter().all(|(n, _)| !n.is_empty()) => fs.clone(),
            Some(v) => {
                // (A record made elsewhere: only its type is known.)
                let t = self.infer(v, None);
                if !matches!(strip(&t), Y::Rec(_) | Y::Shape(_) | Y::Unknown) {
                    self.err(p, "H248", "the values of `t` are a record: `{name: who, n: count}`", None);
                }
                return Y::Str;
            }
        };
        let said: Vec<String> = k.names.iter().map(|n| format!("{{{n}}}")).collect();
        for (n, v) in &given {
            if n == "n" && k.counted {
                self.fit(v, &Y::Num, "the count, `n`,");
            } else {
                let t = self.infer(v, None);
                self.showable(v, &t, "the words");
            }
            if !k.names.contains(n) {
                let msg = format!("`{key}` has no `{{{n}}}`");
                let fix = if said.is_empty() {
                    "it is given nothing".to_string()
                } else {
                    format!("it says {}", said.join(" "))
                };
                self.err(p, "H248", &msg, Some(&fix));
            }
        }
        for n in &k.names {
            if !given.iter().any(|(g, _)| g == n) {
                let msg = if n == "n" && k.counted {
                    format!("`{key}` has forms for a count: give it `n`")
                } else {
                    format!("`{key}` says `{{{n}}}`, and it is not given")
                };
                let fix = format!(
                    "t(\"{key}\", {{{}}})",
                    k.names.iter().map(|n| format!("{n}: …")).collect::<Vec<_>>().join(", ")
                );
                self.err(p, "H248", &msg, Some(&fix));
            }
        }
        Y::Str
    }

    /// `fmt.number(n, {…})` and the rest: a value, then options of known names.
    pub(super) fn fmt_call(&mut self, m: &str, args: &[Expr], p: Pos) -> Type {
        let o = |fs: &[(&str, Type)]| {
            let mut all = vec![("lang".to_string(), opt(Y::Str))];
            all.extend(fs.iter().map(|(n, t)| (n.to_string(), opt(t.clone()))));
            Y::Rec(all)
        };
        let places = [("digits", Y::Num), ("exact", Y::Num)];
        let (takes, fix): (Vec<Type>, &str) = match m {
            "number" => (
                vec![Y::Num, o(&[places[0].clone(), places[1].clone(), ("compact", Y::Bool), ("grouping", Y::Bool)])],
                "fmt.number(n, {lang: \"de\", digits: 2, compact: true})",
            ),
            "currency" => (
                vec![
                    Y::Num,
                    Y::Str,
                    o(&[places[0].clone(), places[1].clone(), ("compact", Y::Bool), ("sign", Y::Str)]),
                ],
                "fmt.currency(n, \"EUR\", {lang: \"de\"})",
            ),
            "percent" => (vec![Y::Num, o(&places)], "fmt.percent(0.25, {digits: 1}): \"25%\""),
            "list" => (vec![Y::Array(Box::new(Y::Unknown)), o(&[("type", Y::Str)])], "fmt.list(names, {type: \"or\"})"),
            "plural" => (
                vec![
                    Y::Num,
                    Y::Rec(crate::words::FORMS.iter().map(|f| (f.to_string(), opt(Y::Str))).collect()),
                    o(&[]),
                ],
                "fmt.plural(n, {one: \"{n} item\", other: \"{n} items\"})",
            ),
            _ => {
                self.each(args);
                let has = "fmt has number, currency, percent, list and plural (dates and times: time.date, time.clock, time.words)";
                self.err(p, "H252", &format!("fmt has no `{m}`"), Some(has));
                return Y::Str;
            }
        };
        let least = if m == "currency" || m == "plural" { 2 } else { 1 };
        if args.len() < least || args.len() > takes.len() {
            self.err(p, "H252", &format!("`fmt.{m}` is written {fix}"), None);
        }
        for (i, (a, t)) in args.iter().zip(&takes).enumerate() {
            let what = match (i, m) {
                (0, "list") => "what `fmt.list` lists".to_string(),
                (0, _) => format!("the number `fmt.{m}` writes"),
                (1, "currency") => "the currency's code".to_string(),
                (1, "plural") => "the words for each form of a count".to_string(),
                _ => format!("the options of `fmt.{m}`"),
            };
            self.fit(a, t, &what);
            match (a, i, m) {
                (Expr::Str(c), 1, "currency") if !(c.len() == 3 && c.chars().all(|c| c.is_ascii_alphabetic())) => {
                    let msg = format!("`\"{c}\"` is not a currency's code");
                    self.err(p, "H252", &msg, Some("three letters, as ISO 4217 has them: \"EUR\", \"USD\", \"JPY\""));
                }
                (Expr::Object(fs), 1, "plural") if !fs.iter().any(|(k, _)| k == "other") => {
                    self.err(
                        p,
                        "H252",
                        "a count's words need `other`: what every count the others do not take is",
                        Some(fix),
                    );
                }
                (Expr::Object(fs), _, _) => {
                    for (k, v) in fs {
                        match (k.as_str(), v) {
                            ("lang", Expr::Str(s)) if !crate::words::language_tag(s) => {
                                let msg = format!("`lang: \"{s}\"` is not a language tag");
                                self.err(p, "H252", &msg, Some("lang: \"de\", \"pt-BR\", \"zh-Hant\""));
                            }
                            ("type", Expr::Str(s)) if !matches!(s.as_str(), "and" | "or" | "unit") => {
                                let msg = format!("`type: \"{s}\"` is not a kind of list");
                                self.err(
                                    p,
                                    "H252",
                                    &msg,
                                    Some("type: \"and\" (unsaid), \"or\", or \"unit\" (3 ft, 7 in)"),
                                );
                            }
                            ("sign", Expr::Str(s)) if !matches!(s.as_str(), "symbol" | "code" | "name") => {
                                let msg = format!("`sign: \"{s}\"` is not a way to write a currency");
                                self.err(
                                    p,
                                    "H252",
                                    &msg,
                                    Some("sign: \"symbol\" (€, unsaid), \"code\" (EUR) or \"name\" (euros)"),
                                );
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        Y::Str
    }
}
