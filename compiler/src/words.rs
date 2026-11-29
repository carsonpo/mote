//! The app's own strings (`words "en"` blocks, `words "de" from "./de.words"`): what each
//! language says, checked against the first (the language they are written in), the table the
//! page is given (runtime/page/words.mote, part WD), and what a call of `t("key", {…})` must
//! say.

use crate::ast::*;
use crate::diag::{json_str, Diag};
use std::collections::{BTreeMap, BTreeSet};

/// A count's forms, as `Intl.PluralRules` names them; `zero` is also "none at all" where given.
pub const FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// What the first language says of a key: the `{name}`s its text (or its forms) has, and
/// whether it has forms for a count (then `{n}` is the count).
#[derive(Clone, Debug, Default)]
pub struct Key {
    pub names: BTreeSet<String>,
    pub counted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub langs: Vec<String>,
    pub keys: BTreeMap<String, Key>,
}

thread_local! {
    /// The keys of the program being checked (`types.rs` reads them for `t(…)`); none without `words`.
    pub static TABLE: std::cell::RefCell<Option<Table>> = const { std::cell::RefCell::new(None) };
}

/// A language tag as `<html lang>` and `Intl` take it: two or three letters, then parts of
/// letters and digits after a `-` (`de`, `pt-BR`, `zh-Hant`, `es-419`).
pub fn language_tag(s: &str) -> bool {
    let mut parts = s.split('-');
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// The `{name}`s a text has.
pub fn names(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        rest = &rest[i + 1..];
        let Some(j) = rest.find('}') else { break };
        let name = &rest[..j];
        if !name.is_empty()
            && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            out.insert(name.to_string());
            rest = &rest[j + 1..];
        }
    }
    out
}

fn key_of(l: &WordLine) -> Key {
    let counted = !(l.forms.len() == 1 && l.forms[0].0.is_empty());
    let mut names: BTreeSet<String> = l.forms.iter().flat_map(|f| self::names(&f.1)).collect();
    if counted {
        names.insert("n".into());
    }
    Key { names, counted }
}

/// Each language's lines checked, the first's keys kept for `t(…)` (`TABLE`): errors for what is
/// wrong, warnings for a key a later language does not have yet (the first's words are shown).
pub fn settle(body: &Body, errs: &mut Vec<Diag>, warnings: &mut Vec<Diag>) {
    TABLE.with(|t| *t.borrow_mut() = None);
    if body.words.is_empty() {
        return;
    }
    let mut table = Table::default();
    let mut first: Option<&Words> = None;
    for w in &body.words {
        if !language_tag(&w.lang) {
            let fix = "words \"de\", words \"pt-BR\", words \"zh-Hant\": a language's two or three letters, then a region or script after a `-`";
            errs.push(
                Diag::new(w.pos, "H249", &format!("`words \"{}\"`: that is not a language tag", w.lang)).fix(fix),
            );
            continue;
        }
        if table.langs.contains(&w.lang) {
            let fix = "one `words` for each language: put its lines together";
            errs.push(Diag::new(w.pos, "H249", &format!("`words \"{}\"` is said twice", w.lang)).fix(fix));
            continue;
        }
        table.langs.push(w.lang.clone());
        let mut seen = BTreeSet::new();
        for l in &w.lines {
            if !seen.insert(l.key.clone()) {
                errs.push(
                    Diag::new(l.pos, "H249", &format!("`{}` is said twice in `words \"{}\"`", l.key, w.lang))
                        .fix("say each key once"),
                );
            }
            let counted = !(l.forms.len() == 1 && l.forms[0].0.is_empty());
            if counted {
                let fix = "a count's forms: {one: \"{n} item\", other: \"{n} items\"}; also zero (none at all), two, few, many, as the language has them";
                for (form, text) in &l.forms {
                    if !FORMS.contains(&form.as_str()) {
                        errs.push(Diag::new(l.pos, "H249", &format!("`{form}` is not a form of a count")).fix(fix));
                    }
                    if text == "\u{0}" {
                        let msg = format!("`{}`'s `{form}` is a text written out", l.key);
                        errs.push(Diag::new(l.pos, "H249", &msg).fix(fix));
                    }
                }
                if !l.forms.iter().any(|f| f.0 == "other") {
                    let msg = format!("`{}` has forms for a count, and none for `other`", l.key);
                    errs.push(Diag::new(l.pos, "H249", &msg).fix(fix));
                }
            }
        }
        match first {
            None => {
                first = Some(w);
                for l in &w.lines {
                    table.keys.insert(l.key.clone(), key_of(l));
                }
            }
            Some(f) => {
                // (Each key of a later language is one the first has, with no `{name}` it has not.)
                for l in &w.lines {
                    match table.keys.get(&l.key) {
                        None => {
                            let fix = format!(
                                "a key of `words \"{}\"`, the language the words are written in; or say it there first",
                                f.lang
                            );
                            let msg = format!(
                                "`words \"{}\"` says `{}`, which `words \"{}\"` does not",
                                w.lang, l.key, f.lang
                            );
                            errs.push(Diag::new(l.pos, "H250", &msg).fix(&fix));
                        }
                        Some(k) => {
                            let own = key_of(l);
                            if own.counted != k.counted {
                                let msg = if k.counted {
                                    format!("`{}` has forms for a count in `words \"{}\"`: here too", l.key, f.lang)
                                } else {
                                    format!("`{}` is one text in `words \"{}\"`: here too", l.key, f.lang)
                                };
                                errs.push(
                                    Diag::new(l.pos, "H250", &msg)
                                        .fix("{one: \"…\", other: \"…\"} in both, or a text in both"),
                                );
                            }
                            for n in own.names.difference(&k.names) {
                                let msg = format!(
                                    "`{}` in `words \"{}\"` says `{{{n}}}`, which it is not given",
                                    l.key, w.lang
                                );
                                let fix = format!(
                                    "the names of `words \"{}\"`'s text: {}",
                                    f.lang,
                                    k.names.iter().map(|n| format!("{{{n}}}")).collect::<Vec<_>>().join(" ")
                                );
                                errs.push(Diag::new(l.pos, "H250", &msg).fix(&fix));
                            }
                        }
                    }
                }
                let has: BTreeSet<&str> = w.lines.iter().map(|l| l.key.as_str()).collect();
                let missing: Vec<&str> = table.keys.keys().map(|k| k.as_str()).filter(|k| !has.contains(k)).collect();
                if !missing.is_empty() {
                    let msg = format!(
                        "`words \"{}\"` does not say {}: those are shown in `words \"{}\"`",
                        w.lang,
                        missing.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", "),
                        f.lang
                    );
                    warnings.push(Diag::new(w.pos, "H251", &msg).fix("say each in this language too"));
                }
            }
        }
    }
    TABLE.with(|t| *t.borrow_mut() = Some(table));
}

/// The table the page is given: `WDI({"en":{"hello":"Hello, {name}!","cart.items":{"one":…}}},["en",…])`.
pub fn init(body: &Body) -> String {
    let mut langs = Vec::new();
    let mut all = Vec::new();
    for w in &body.words {
        if langs.contains(&json_str(&w.lang)) {
            continue;
        }
        langs.push(json_str(&w.lang));
        let lines: Vec<String> = w
            .lines
            .iter()
            .map(|l| {
                let v = if l.forms.len() == 1 && l.forms[0].0.is_empty() {
                    json_str(&l.forms[0].1)
                } else {
                    let fs: Vec<String> =
                        l.forms.iter().map(|(k, t)| format!("{}:{}", json_str(k), json_str(t))).collect();
                    format!("{{{}}}", fs.join(","))
                };
                format!("{}:{v}", json_str(&l.key))
            })
            .collect();
        all.push(format!("{}:{{{}}}", json_str(&w.lang), lines.join(",")));
    }
    format!("WDI({{{}}},[{}]);", all.join(","), langs.join(","))
}
