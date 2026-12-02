//! What the build reads back of the JavaScript it wrote, before it ships it: no parser, a
//! reading of its tokens, enough for two mistakes of the compiler's own that would otherwise be
//! found only by a browser or Bun refusing the file.
//!
//! - `names`: the names the code calls by (not a field after `.`, not a key before `:`, not a
//!   name it declares itself, not one only asked after with `typeof`). The build holds these
//!   against the runtime's parts: a name a part ships whose part is not in the file is a call
//!   that would fail with `ReferenceError` (`build.rs`, `unsupplied`).
//! - `check`: brackets that do not pair, a text or a pattern with no end, and an `await` in a fn
//!   that is not `async` (`SyntaxError: Unexpected reserved word`: the page's module does not
//!   load, and nothing on it runs). The top of the file may wait: a page's script is a module,
//!   and so is the back end.
//!
//! It reads JavaScript as the compiler and the runtime's compiler write it (`sys.rs`): `;`
//! between statements, no `class`, a fn written `function`, `async function`, `=>` or as a
//! method of an object. The marks of where code came from (`srcmap.rs`) are passed over.

#[derive(Clone, Copy, PartialEq, Debug)]
enum T {
    /// A name, or a word of the language.
    Id,
    Num,
    /// A text, a whole template with no `${`, or a pattern: one value.
    Val,
    /// The start of a template that holds `${`: what comes after it is code, to the `}`.
    TplOpen,
    /// One character of punctuation, or `=>`, `?.`, `...`.
    P,
    /// A line's end, kept where it may end an arrow's body.
    Nl,
}

#[derive(Clone, Copy, Debug)]
struct Tok {
    t: T,
    s: usize,
    e: usize,
}

const OPEN_MARK: char = '\u{E000}';
const SHUT_MARK: char = '\u{E001}';

/// Words after which a `/` begins a pattern, not a division.
const BEFORE_VALUE: &[&str] = &[
    "return",
    "typeof",
    "case",
    "do",
    "else",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "instanceof",
    "await",
    "yield",
];

/// The language's own words, which are no names.
const WORDS: &[&str] = &[
    "async",
    "await",
    "break",
    "case",
    "catch",
    "const",
    "continue",
    "default",
    "delete",
    "do",
    "else",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "in",
    "instanceof",
    "let",
    "new",
    "null",
    "of",
    "return",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "yield",
];

/// The tokens of `js`, or what is wrong with it (a text or a pattern with no end, a bracket
/// that does not pair) and where.
fn tokens(js: &str) -> Result<Vec<Tok>, (usize, String)> {
    let b = js.as_bytes();
    let mut out: Vec<Tok> = Vec::new();
    // The brackets open: `(`, `[`, `{`, and `$` for a template's `${`.
    let mut open: Vec<(u8, usize)> = Vec::new();
    let mut i = 0;
    let value_ends = |out: &Vec<Tok>| match out.iter().rev().find(|t| t.t != T::Nl) {
        None => false,
        Some(t) => match t.t {
            T::Id => !BEFORE_VALUE.contains(&&js[t.s..t.e]),
            T::Num | T::Val => true,
            T::P => matches!(&js[t.s..t.e], ")" | "]" | "}"),
            _ => false,
        },
    };
    // A template's text from `i` (just after the backtick, or after a `}` that closed a `${`):
    // to its end (a value), or to a `${` (code follows).
    fn tpl(b: &[u8], mut i: usize) -> Result<(usize, bool), usize> {
        while i < b.len() {
            match b[i] {
                b'\\' => i += 2,
                b'`' => return Ok((i + 1, false)),
                b'$' if b.get(i + 1) == Some(&b'{') => return Ok((i + 2, true)),
                _ => i += 1,
            }
        }
        Err(i)
    }
    while i < b.len() {
        let c = b[i];
        let s = i;
        match c {
            b'\n' => {
                out.push(Tok { t: T::Nl, s, e: s + 1 });
                i += 1;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            b'"' | b'\'' => {
                i += 1;
                while i < b.len() && b[i] != c {
                    if b[i] == b'\\' {
                        i += 1;
                    } else if b[i] == b'\n' {
                        return Err((s, "a text has no end on its line".into()));
                    }
                    i += 1;
                }
                if i >= b.len() {
                    return Err((s, "a text has no end".into()));
                }
                i += 1;
                out.push(Tok { t: T::Val, s, e: i });
            }
            b'`' => match tpl(b, i + 1) {
                Ok((e, more)) => {
                    out.push(Tok { t: if more { T::TplOpen } else { T::Val }, s, e });
                    if more {
                        open.push((b'$', s));
                    }
                    i = e;
                }
                Err(_) => return Err((s, "a template has no end".into())),
            },
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => match js[i + 2..].find("*/") {
                Some(k) => i = i + 2 + k + 2,
                None => return Err((s, "a comment has no end".into())),
            },
            b'/' if !value_ends(&out) => {
                // A pattern: to the `/` that is not in a class nor after a `\`, then its flags.
                i += 1;
                let mut class = false;
                loop {
                    match b.get(i) {
                        None | Some(b'\n') => return Err((s, "a pattern has no end".into())),
                        Some(b'\\') => i += 2,
                        Some(b'[') => {
                            class = true;
                            i += 1
                        }
                        Some(b']') => {
                            class = false;
                            i += 1
                        }
                        Some(b'/') if !class => {
                            i += 1;
                            break;
                        }
                        _ => i += 1,
                    }
                }
                while i < b.len() && b[i].is_ascii_alphabetic() {
                    i += 1;
                }
                out.push(Tok { t: T::Val, s, e: i });
            }
            b'0'..=b'9' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'_') {
                    // (An exponent's sign: `1e-7`.)
                    if (b[i] == b'e' || b[i] == b'E')
                        && matches!(b.get(i + 1), Some(b'-' | b'+'))
                        && !js[s..i].starts_with("0x")
                    {
                        i += 1;
                    }
                    i += 1;
                }
                out.push(Tok { t: T::Num, s, e: i });
            }
            b'.' if b.get(i + 1).is_some_and(|d| d.is_ascii_digit()) && !value_ends(&out) => {
                i += 1;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                out.push(Tok { t: T::Num, s, e: i });
            }
            b'(' | b'[' | b'{' => {
                open.push((c, s));
                i += 1;
                out.push(Tok { t: T::P, s, e: i });
            }
            b')' | b']' | b'}' => {
                let want = match c {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                match open.pop() {
                    Some((b'$', _)) if c == b'}' => match tpl(b, i + 1) {
                        // (The template goes on: its next piece of text.)
                        Ok((e, more)) => {
                            if more {
                                open.push((b'$', s));
                            }
                            i = e;
                            out.push(Tok { t: if more { T::P } else { T::Val }, s, e });
                            continue;
                        }
                        Err(_) => return Err((s, "a template has no end".into())),
                    },
                    Some((o, _)) if o == want => {}
                    Some((o, at)) => {
                        let o = if o == b'$' { "${".to_string() } else { (o as char).to_string() };
                        return Err((s, format!("`{}` closes the `{o}` at byte {at}", c as char)));
                    }
                    None => return Err((s, format!("`{}` closes nothing", c as char))),
                }
                i += 1;
                out.push(Tok { t: T::P, s, e: i });
            }
            _ if c == b'=' && b.get(i + 1) == Some(&b'>') => {
                i += 2;
                out.push(Tok { t: T::P, s, e: i });
            }
            _ if c == b'.' && b.get(i + 1) == Some(&b'.') && b.get(i + 2) == Some(&b'.') => {
                i += 3;
                out.push(Tok { t: T::P, s, e: i });
            }
            _ if c == b'?' && b.get(i + 1) == Some(&b'.') && !b.get(i + 2).is_some_and(|d| d.is_ascii_digit()) => {
                i += 2;
                out.push(Tok { t: T::P, s, e: i });
            }
            _ if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80 => {
                // (A mark of where code came from is no part of it.)
                if js[i..].starts_with(OPEN_MARK) {
                    match js[i..].find(SHUT_MARK) {
                        Some(k) => {
                            i += k + SHUT_MARK.len_utf8();
                            continue;
                        }
                        None => return Err((s, "a mark has no end".into())),
                    }
                }
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$' || b[i] >= 0x80) {
                    if js[i..].starts_with(OPEN_MARK) {
                        break;
                    }
                    i += 1;
                }
                out.push(Tok { t: T::Id, s, e: i });
            }
            _ => {
                i += 1;
                out.push(Tok { t: T::P, s, e: i });
            }
        }
    }
    if let Some((o, at)) = open.pop() {
        let o = if o == b'$' { "${".to_string() } else { (o as char).to_string() };
        return Err((at, format!("`{o}` is never closed")));
    }
    Ok(out)
}

/// The names `js` calls by that it does not declare itself (see the top of the file).
pub fn names(js: &str) -> std::collections::BTreeSet<&str> {
    let Ok(ts) = tokens(js) else { return Default::default() };
    let ts: Vec<Tok> = ts.into_iter().filter(|t| t.t != T::Nl).collect();
    let text = |t: &Tok| &js[t.s..t.e];
    let mut declared: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut said: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for (k, t) in ts.iter().enumerate() {
        if t.t != T::Id {
            continue;
        }
        let before = k.checked_sub(1).map(|p| text(&ts[p]));
        let after = ts.get(k + 1).map(text);
        match before {
            Some("const" | "let" | "var" | "function") => {
                declared.insert(text(t));
                continue;
            }
            Some("." | "?." | "typeof") => continue,
            // A key of an object, `{a:1,b:2}`; not `c?a:b`.
            Some("{" | ",") if after == Some(":") => continue,
            _ => {}
        }
        said.insert(text(t));
    }
    said.retain(|n| !declared.contains(n) && !WORDS.contains(n));
    said
}

/// A fn being read: whether it may wait, and how it ends (the `{` of its body, or, for an arrow
/// whose body is an expression, at the depth where that expression ends).
struct Frame {
    async_: bool,
    /// The depth of brackets inside which its body lies (its own `{` counted).
    depth: usize,
    /// An arrow's body that is an expression, and the `?` it has seen whose `:` is still to come.
    expr: Option<usize>,
}

/// What is wrong with `js` that would stop it loading, and the byte where: brackets that do
/// not pair, a text or a pattern with no end, an `await` in a fn that is not `async`.
pub fn check(js: &str) -> Result<(), (usize, String)> {
    let ts = tokens(js)?;
    let text = |t: &Tok| &js[t.s..t.e];
    // For each bracket open: what it is, and the index of the token before it.
    let mut open: Vec<(&str, Option<usize>)> = Vec::new();
    // For the last `)` closed: the index of the token before its `(`.
    let mut closed_before: Option<usize> = None;
    let mut frames: Vec<Frame> = vec![Frame { async_: true, depth: 0, expr: None }];
    // A `function` (or a method) whose body's `{` is to come, and whether it may wait.
    let mut pending: Option<bool> = None;
    let prev = |k: usize| -> Option<usize> {
        // (The token before `k`, lines' ends left out.)
        let mut j = k;
        while j > 0 {
            j -= 1;
            if ts[j].t != T::Nl {
                return Some(j);
            }
        }
        None
    };
    let mut k = 0;
    while k < ts.len() {
        let t = ts[k];
        let s = text(&t);
        // An arrow whose body is an expression ends at `,` `;` a line's end, or a bracket that
        // closes around it, at its own depth; and at a `:` whose `?` is not its own.
        loop {
            let Some(f) = frames.last_mut() else { break };
            let Some(q) = f.expr else { break };
            let d = open.len();
            let ends = match (t.t, s) {
                (T::Nl, _) | (T::P, "," | ";") => d == f.depth,
                (T::P | T::Val, x) if x == ")" || x == "]" || x.starts_with('}') => d == f.depth,
                (T::P, ":") if d == f.depth => q == 0,
                _ => false,
            };
            if t.t == T::P && d == f.depth {
                if s == "?" {
                    f.expr = Some(q + 1);
                } else if s == ":" && q > 0 {
                    f.expr = Some(q - 1);
                }
            }
            if ends {
                frames.pop();
            } else {
                break;
            }
        }
        match (t.t, s) {
            (T::Nl, _) => {}
            (T::Id, "function") => {
                let a = prev(k).is_some_and(|p| text(&ts[p]) == "async");
                pending = Some(a);
            }
            (T::Id, "await") => {
                let field = prev(k).is_some_and(|p| matches!(text(&ts[p]), "." | "?."));
                let key = ts.get(k + 1).is_some_and(|n| text(n) == ":")
                    && prev(k).is_some_and(|p| matches!(text(&ts[p]), "{" | ","));
                if !field && !key && !frames.last().is_some_and(|f| f.async_) {
                    return Err((t.s, "`await` in a fn that is not `async`".into()));
                }
            }
            (T::P, "=>") => {
                // `async x=>`, `async(…)=>`: the word before its parameters.
                let a = match prev(k) {
                    Some(p) if text(&ts[p]) == ")" => closed_before.is_some_and(|b| text(&ts[b]) == "async"),
                    Some(p) => prev(p).is_some_and(|b| text(&ts[b]) == "async"),
                    None => false,
                };
                let next = ((k + 1)..ts.len()).find(|&j| ts[j].t != T::Nl);
                if next.is_some_and(|j| text(&ts[j]) == "{") {
                    pending = Some(a);
                } else {
                    frames.push(Frame { async_: a, depth: open.len(), expr: Some(0) });
                }
            }
            (T::P, "(" | "[" | "{") | (T::TplOpen, _) => {
                let before = prev(k);
                if s == "{" {
                    let after_paren = before.is_some_and(|p| text(&ts[p]) == ")");
                    let fn_body = match pending.take() {
                        Some(a) if after_paren || before.is_some_and(|p| text(&ts[p]) == "=>") => Some(a),
                        Some(a) => {
                            pending = Some(a);
                            None
                        }
                        None if after_paren => {
                            // `name(…){`: a method of an object, unless the word is `if`, `for`,
                            // `while`, `catch`, `switch`, `with`.
                            match closed_before.map(|b| text(&ts[b])) {
                                Some("if" | "for" | "while" | "catch" | "switch" | "with" | "await") => None,
                                Some(w)
                                    if w.bytes()
                                        .next()
                                        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_' || c == b'$') =>
                                {
                                    let b = closed_before.unwrap();
                                    Some(prev(b).is_some_and(|p| text(&ts[p]) == "async"))
                                }
                                _ => None,
                            }
                        }
                        None => None,
                    };
                    open.push(("{", before));
                    if let Some(a) = fn_body {
                        frames.push(Frame { async_: a, depth: open.len(), expr: None });
                    }
                } else {
                    open.push((if t.t == T::TplOpen { "${" } else { s }, before));
                }
            }
            (T::P, ")" | "]" | "}") => {
                // (A `}` that goes on a template, `}…${`: the `${` stays open.)
                let goes_on = s.len() > 1;
                let d = open.len();
                if frames.last().is_some_and(|f| f.expr.is_none() && f.depth == d && frames.len() > 1) {
                    frames.pop();
                }
                if !goes_on {
                    if let Some((o, before)) = open.pop() {
                        if o == "(" {
                            closed_before = before;
                        }
                    }
                }
            }
            (T::P, s) if s.starts_with('}') => {
                // (A template's `}` that goes on to more of it.)
            }
            (T::Val, s) if s.starts_with('}') => {
                // (A template's last `}…\``: the `${` closes.)
                let d = open.len();
                if frames.last().is_some_and(|f| f.expr.is_none() && f.depth == d && frames.len() > 1) {
                    frames.pop();
                }
                open.pop();
            }
            _ => {}
        }
        k += 1;
    }
    Ok(())
}

/// Where byte `at` of `js` is, as a line and a column (both from 1), and the code around it.
pub fn place(js: &str, at: usize) -> (usize, usize, String) {
    let at = at.min(js.len());
    let before = &js[..at];
    let line = before.matches('\n').count() + 1;
    let col = before.len() - before.rfind('\n').map(|i| i + 1).unwrap_or(0) + 1;
    let mut a = at.saturating_sub(60);
    while !js.is_char_boundary(a) {
        a -= 1;
    }
    let mut z = (at + 60).min(js.len());
    while !js.is_char_boundary(z) {
        z += 1;
    }
    (line, col, js[a..z].replace('\n', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awaits_where_it_may() {
        for ok in [
            "async function f(){await g()}",
            "const f=async()=>{await g()};",
            "const f=async x=>await g(x);",
            "const f=async(a,b)=>(await g(a),b);",
            "await g();",
            "function f(){return AC(f,async()=>{if(x){(m=>{throw Error(m)})((await g()))}})}",
            "const o={async m(){await g()},n(){return 1}};",
            "x.await=1;const y={await:2};",
            "let a=`x${await g()}y${b}`;",
            "async function f(){return [1].map(x=>x+1).concat(await g())}",
            "async function f(){const h=x=>x?1:2;await g()}",
            "async function f(){let r=/a\\/[/]b/g.test(\"`\"),d=4/2/1;await g()}",
            "async function f(){if(a){b()}else{await c()}}",
            "async function f(){for(const x of y){await g(x)}}",
            "async function f(){try{await g()}catch(e){await h(e)}}",
            "async function f(){for await(let n of c){await g(n)}}",
            "let a=b=>c,d=await e();",
        ] {
            assert_eq!(check(ok), Ok(()), "{ok}");
        }
    }

    #[test]
    fn awaits_where_it_may_not() {
        for bad in [
            "function f(){await g()}",
            "async function f(){(()=>{throw Error(await g())})()}",
            "async function f(){[1].map(x=>await g(x))}",
            "async function f(){const o={m(){return await g()}}}",
            "async function f(){function h(){await g()}}",
            "async function f(){const h=x=>{await g(x)}}",
            "async function f(){let a=`${(()=>await g())()}`}",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn brackets_and_texts() {
        assert!(check("f(a,[b,{c:1}]);").is_ok());
        assert!(check("f(a,[b,{c:1}];").is_err());
        assert!(check("f(\"a);").is_err());
        assert!(check("let a=`x${b`;").is_err());
        assert!(check("a)").is_err());
    }

    #[test]
    fn names_called() {
        let n = names("const A=1;function B(){}MWS({MailSuppressed:{key:\"a\"}});x.WK(1);typeof WSL!=\"undefined\";C?D:E;WK([],{BY,TX});`${F}`");
        let n: Vec<&str> = n.into_iter().collect();
        assert_eq!(n, ["BY", "C", "D", "E", "F", "MWS", "TX", "WK", "x"]);
    }
}
