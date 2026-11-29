//! What the checker knows of `re`: each call's arguments and what it gives, a
//! match typed with the names of its pattern's groups when the pattern is
//! written out, and a written-out pattern read with the engine itself
//! (`batteries/re/core.rs`), so a wrong one is a diagnostic at the place in it
//! that is wrong (H300 to H303), not a fault when the page runs.

use super::*;
use crate::regex::{PatternError, Regex};

/// What a call takes: the place of its pattern and of its flags among the arguments, the
/// arguments it must have, and how it is written.
fn shape(m: &str) -> Option<(usize, usize, usize, &'static str)> {
    Some(match m {
        "test" => (1, 2, 2, "re.test(text, pattern, flags?)"),
        "find" => (1, 2, 2, "re.find(text, pattern, flags?)"),
        "all" => (1, 2, 2, "re.all(text, pattern, flags?)"),
        "split" => (1, 2, 2, "re.split(text, pattern, flags?)"),
        "at" => (1, 3, 3, "re.at(text, pattern, i, flags?)"),
        "from" => (1, 3, 3, "re.from(text, pattern, i, flags?)"),
        "replace" => (1, 3, 3, "re.replace(text, pattern, \"with $1\" or (m => …), flags?)"),
        "check" => (0, 1, 1, "re.check(pattern, flags?)"),
        "escape" => (usize::MAX, usize::MAX, 1, "re.escape(text)"),
        _ => return None,
    })
}

/// A match: what matched, where, each group's text, the first group that took part, and the
/// named groups by name (typed when the pattern is known).
pub fn match_type(names: Option<&[(String, usize)]>) -> Type {
    let named = match names {
        Some(ns) => Y::Rec(ns.iter().map(|(n, _)| (n.clone(), Y::Str)).collect()),
        None => Y::Unknown,
    };
    Y::Rec(vec![
        ("text".into(), Y::Str),
        ("at".into(), Y::Num),
        ("end".into(), Y::Num),
        ("groups".into(), Y::Array(Box::new(Y::Str))),
        ("group".into(), Y::Num),
        ("named".into(), named),
    ])
}

/// Where the `k`-th place of a written-out string is on the screen: a raw string `r"…"` and a
/// plain one with no escape in it are written as they are read; another plain one, only its
/// start is known.
fn place_in(span: &Span, value: &str, at: usize) -> (Pos, bool) {
    let chars = value.chars().count() as u32;
    let k = value.get(..at).map_or(0, |s| s.chars().count()) as u32;
    if span.start.0 == span.end.0 {
        let width = span.end.1 - span.start.1;
        if width == chars + 3 {
            return ((span.start.0, span.start.1 + 2 + k), true);
        }
        if width == chars + 2 {
            return ((span.start.0, span.start.1 + 1 + k), true);
        }
    }
    (span.start, false)
}

impl Checker {
    /// The places of a call's arguments as written: the parts directly inside the call that
    /// begins at `p` (the `re` of `re.test(…)`), after its callee.
    fn arg_spans(&self, p: Pos, m: &str) -> Vec<Span> {
        let tree = &self.tree;
        let Some(callee) =
            tree.iter().filter(|s| s.start == p && s.kind == "member" && s.name == m).min_by_key(|s| s.end)
        else {
            return Vec::new();
        };
        let Some(call) =
            tree.iter().filter(|s| s.start == p && s.kind == "call" && s.end > callee.end).min_by_key(|s| s.end)
        else {
            return Vec::new();
        };
        let inside = |s: &Span| s.start >= callee.end && s.end <= call.end && s != call;
        let parts: Vec<&Span> = tree.iter().filter(|s| inside(s)).collect();
        let mut args: Vec<Span> = parts
            .iter()
            .filter(|s| {
                !parts
                    .iter()
                    .any(|o| o != *s && o.start <= s.start && s.end <= o.end && (o.start, o.end) != (s.start, s.end))
            })
            .map(|s| (*s).clone())
            .collect();
        args.sort_by_key(|s| s.start);
        args.dedup_by_key(|s| (s.start, s.end));
        args
    }

    /// A written-out pattern (and flags, if they are written out too) read now: the compiled
    /// pattern, or none when it is not written out or is wrong (said here).
    fn re_literal(&mut self, p: Pos, m: &str, args: &[Expr], at: usize, fat: usize) -> Option<Regex> {
        let Some(Expr::Str(pattern)) = args.get(at) else { return None };
        let flags = match args.get(fat) {
            None => "",
            Some(Expr::Str(f)) => f.as_str(),
            Some(_) => return None,
        };
        let e: PatternError = match Regex::compile(pattern, flags) {
            Ok(r) => return Some(r),
            Err(e) => e,
        };
        let spans = self.arg_spans(p, m);
        let (k, value) = if e.in_flags { (fat, flags) } else { (at, pattern.as_str()) };
        let (start, end) = match spans.get(k) {
            Some(span) => {
                let (a, exact) = place_in(span, value, e.at);
                let (b, _) = place_in(span, value, e.end.max(e.at + 1).min(value.len()));
                if exact {
                    (a, if b.1 > a.1 { b } else { (a.0, a.1 + 1) })
                } else {
                    (span.start, span.end)
                }
            }
            None => (p, (0, 0)),
        };
        let (wrong, fix) = e.what.split_once(": ").unwrap_or((e.what.as_str(), ""));
        let (id, msg) = if e.in_flags {
            ("H302", format!("the flags of this pattern are wrong: {wrong}"))
        } else if e.refused {
            ("H301", format!("this pattern asks for what `re` does not run: {wrong}"))
        } else {
            let col = value.get(..e.at).map_or(e.at, |s| s.chars().count()) + 1;
            ("H300", format!("this pattern is wrong at its character {col}: {wrong}"))
        };
        let mut d = Diag::new(start, id, &msg);
        d.end = end;
        if !fix.is_empty() {
            d.fix = Some(fix.to_string());
        }
        self.errs.push(d);
        None
    }

    /// `re.<m>(args)`: the arguments checked, the pattern read if it is written out, and what it gives.
    pub(super) fn re_call(&mut self, p: Pos, m: &str, args: &[Expr]) -> Type {
        let Some((at, fat, need, form)) = shape(m) else {
            self.each(args);
            let fix = "re has test, find, at, from, all, replace, split, escape, check";
            self.err(p, "H063", &format!("re has no `{m}`"), Some(fix));
            return Y::Unknown;
        };
        if args.len() < need || args.len() > need + 1 - usize::from(m == "escape") {
            self.each(args);
            let msg = format!("`re.{m}` takes {}", &form[form.find('(').unwrap_or(0)..]);
            self.err(p, "H064", &msg, Some(form));
            return Y::Unknown;
        }
        // (`re.check` is for a pattern that is not known until the page runs: one written out is not read here.)
        let re = if m == "check" { None } else { self.re_literal(p, m, args, at, fat) };
        let names = re.as_ref().map(|r| r.group_names().to_vec());
        let found = match_type(names.as_deref());
        for (k, a) in args.iter().enumerate() {
            if k == 2 && m == "replace" {
                continue;
            }
            let want = if k == 2 && (m == "at" || m == "from") { Y::Num } else { Y::Str };
            let what = match k {
                _ if k == at => "the pattern",
                _ if k == fat => "the flags",
                0 => "the text",
                _ => "where to look",
            };
            self.fit(a, &want, what);
        }
        match m {
            "test" => Y::Bool,
            "find" | "at" | "from" => opt(found),
            "all" => Y::Array(Box::new(found)),
            "split" => Y::Array(Box::new(Y::Str)),
            "check" => opt(Y::Str),
            "escape" => Y::Str,
            _ => {
                // `re.replace`: a template, or a fn of each match that gives its text.
                match &args[2] {
                    with @ Expr::Lambda(..) => {
                        let t = self.infer(with, Some(&Y::Fn(vec![found], Box::new(Y::Str))));
                        if let Y::Fn(_, r) = t {
                            if !matches!(*r, Y::Str | Y::Unknown) {
                                let msg = format!(
                                    "the fn `re.replace` takes gives {}, and a match is replaced by a text",
                                    self.show(&r)
                                );
                                self.err(p, "H303", &msg, Some("give back a string: m => m.text.toUpperCase()"));
                            }
                        }
                    }
                    Expr::Str(with) => {
                        if let Some(r) = &re {
                            self.re_template(p, with, r);
                        }
                    }
                    with => {
                        self.fit(with, &Y::Str, "what each match is replaced by");
                    }
                }
                Y::Str
            }
        }
    }

    /// A written-out replacement against a written-out pattern: a `$1` or `$<name>` that names
    /// no group of it is a mistake (JavaScript would write it as it is).
    fn re_template(&mut self, p: Pos, with: &str, r: &Regex) {
        let b = with.as_bytes();
        let groups = r.group_count();
        let mut i = 0;
        while i + 1 < b.len() {
            if b[i] != b'$' {
                i += 1;
                continue;
            }
            let d = b[i + 1];
            let bad = match d {
                b'$' | b'&' | b'`' | b'\'' => {
                    i += 2;
                    continue;
                }
                b'0' => Some((
                    "`$0` is not the whole match".to_string(),
                    "write `$&` for the whole match, or `$$0` for the text",
                )),
                b'1'..=b'9' => {
                    let one = (d - b'0') as usize;
                    let two = b.get(i + 2).filter(|c| c.is_ascii_digit()).map(|c| one * 10 + (c - b'0') as usize);
                    match two {
                        Some(n) if n >= 1 && n <= groups => {
                            i += 3;
                            continue;
                        }
                        _ if one <= groups => {
                            i += 2;
                            continue;
                        }
                        _ => Some((
                            format!("`${one}` in the replacement names no group: the pattern has {groups}"),
                            "use a group the pattern has, or write `$$` for a dollar",
                        )),
                    }
                }
                b'<' => match with[i + 2..].find('>') {
                    Some(close) if r.group_index(&with[i + 2..i + 2 + close]).is_some() => {
                        i += close + 3;
                        continue;
                    }
                    _ if r.group_names().is_empty() => Some((
                        "`$<…>` in the replacement names a group, and the pattern names none".to_string(),
                        "name a group in the pattern, `(?<year>\\d+)`, or write `$$<` for the text",
                    )),
                    _ => Some((
                        "`$<…>` in the replacement names no group of the pattern".to_string(),
                        "use one of the pattern's names, `$<name>`",
                    )),
                },
                _ => None,
            };
            if let Some((msg, fix)) = bad {
                self.err(p, "H303", &msg, Some(fix));
                return;
            }
            i += 1;
        }
    }
}
