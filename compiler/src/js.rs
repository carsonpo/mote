//! `extern js "./glue.js"`: JavaScript of the program's own, behind typed fns; and
//! `extern script "https://…"`: another site's script, in the page's head.
//!
//! A fn under `extern js` is a plain fn (`Item::Func`, thread 0) whose body is only marks
//! (`marks`, read back by `of`): the file as written, where it is, and whether it may run in a
//! worker. So it is placed as any plain fn is: on the page when the page reaches it, on the back
//! end when a `server fn` does (it runs in Bun there), in a worker when an `off fn` does and the
//! file says `off`. Each place writes it as a stub that loads the file once (`import()`), calls
//! the export, waits for what it gives, and checks that against the declared type (part `XJ`,
//! runtime/shared/js.mote). The checker makes every call one that can fail.
//!
//! The build ships the file: beside the page as `assets/<name>.<hash>.js` (in the service
//! worker's list), or inside it as a `data:` address in `--single`; beside the back end as
//! `server/js/<name>.<hash>.js`; under `mote dev`, as it lies.

use crate::ast::*;
use crate::diag::Diag;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The body of a fn under `extern js`: marks, never run. (`page$`, a name nothing has, keeps a fn of
/// a file that does not say `off` out of the workers: `emit::find_off` sees it read the page.)
pub fn marks(file: &str, off: bool, pos: Pos) -> Vec<Stmt> {
    let mut out = vec![
        Stmt::Let("js$".into(), Expr::Str(file.into()), pos),
        Stmt::Let("jsat$".into(), Expr::Str(String::new()), pos),
        Stmt::Let("jsoff$".into(), Expr::Bool(off), pos),
    ];
    if !off {
        out.push(Stmt::Expr(Expr::Id("page$".into(), pos), pos));
    }
    out
}

/// What the marks say: the file as written, where it is (once `place` has been), and `off`.
pub struct Of<'a> {
    pub file: &'a str,
    pub at: &'a str,
    pub off: bool,
}

pub fn of(body: &[Stmt]) -> Option<Of<'_>> {
    match body {
        [Stmt::Let(a, Expr::Str(file), _), Stmt::Let(b, Expr::Str(at), _), Stmt::Let(c, Expr::Bool(off), _), ..]
            if a == "js$" && b == "jsat$" && c == "jsoff$" =>
        {
            Some(Of { file, at, off: *off })
        }
        _ => None,
    }
}

/// Where each `extern js` file of these items is: beside the file that declares it.
pub fn place(items: &mut [Item], dir: &Path) {
    for it in items {
        if let Item::Func { body, .. } = it {
            if let [Stmt::Let(a, Expr::Str(file), _), Stmt::Let(b, Expr::Str(at), _), ..] = body.as_mut_slice() {
                if a == "js$" && b == "jsat$" {
                    *at = dir.join(file.as_str()).display().to_string();
                }
            }
        }
    }
}

/// What the checker says of a declaration: every parameter and the answer have a type.
pub fn declared(name: &str, params: &[String], types: &[Option<Ty>], ret: Option<&Ty>, pos: Pos) -> Vec<Diag> {
    let mut out = Vec::new();
    if let Some(p) = params.iter().zip(types).find(|(_, t)| t.is_none()).map(|(p, _)| p) {
        let d = Diag::new(pos, "H243", &format!("`{name}` of an `extern js` file: `{p}` has no type"));
        out.push(d.fix(&format!("say what the file is handed: `{p}: string` (or `json`, unchecked)")));
    }
    if ret.is_none() {
        let d = Diag::new(pos, "H243", &format!("`{name}` of an `extern js` file does not say what it gives"));
        out.push(d.fix(&format!(
            "say it after the parameters: `fn {name}(…): number`, or `: none` (what comes back is checked against it)"
        )));
    }
    out
}

/// A type as the runtime checks what a file gave (part `XJ`): "s" "n" "b" "y" "e" (an element),
/// "j" (anything), "z" (nothing is kept), ["a", t], ["o", t], ["r", {field: t}]. A shape is
/// written out as its record (one that holds itself, past a few levels, is not checked).
pub fn wire(t: &Ty, shapes: &HashMap<String, Vec<(String, Ty)>>, depth: u32) -> String {
    match t {
        Ty::Name(n, _) => match n.as_str() {
            "string" | "id" => "\"s\"".into(),
            "number" | "int" | "time" => "\"n\"".into(),
            "bool" => "\"b\"".into(),
            "bytes" => "\"y\"".into(),
            "none" => "\"z\"".into(),
            "element" => "\"e\"".into(),
            n => match shapes.get(n) {
                Some(fs) if depth < 6 => wire(&Ty::Record(fs.clone()), shapes, depth + 1),
                _ => "\"j\"".into(),
            },
        },
        Ty::Array(t) => format!("[\"a\",{}]", wire(t, shapes, depth)),
        Ty::Opt(t) => format!("[\"o\",{}]", wire(t, shapes, depth)),
        Ty::Record(fs) => {
            let all: Vec<String> =
                fs.iter().map(|(k, t)| format!("{}:{}", crate::diag::json_str(k), wire(t, shapes, depth))).collect();
            format!("[\"r\",{{{}}}]", all.join(","))
        }
        Ty::Unknown => "\"j\"".into(),
    }
}

/// The names a module exports, read from its text; none when it says `export *` (then
/// nothing can be told of it before it runs).
pub fn exports(src: &str) -> Option<BTreeSet<String>> {
    // (Comments and the insides of strings first made blank, so that neither is read as code.)
    let mut code = String::with_capacity(src.len());
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            code.push(' ');
            continue;
        }
        if c == '"' || c == '\'' || c == '`' {
            i += 1;
            while i < b.len() && b[i] != c {
                if b[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            code.push_str("\"\"");
            continue;
        }
        code.push(c);
        i += 1;
    }
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let toks: Vec<String> = {
        let mut out = Vec::new();
        let mut cur = String::new();
        for c in code.chars() {
            if word(c) {
                cur.push(c);
            } else {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                if !c.is_whitespace() {
                    out.push(c.to_string());
                }
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    };
    let mut names = BTreeSet::new();
    let mut i = 0;
    while i < toks.len() {
        // (`x.export` is a field, not the word.)
        if toks[i] != "export" || (i > 0 && toks[i - 1] == ".") {
            i += 1;
            continue;
        }
        i += 1;
        let at = |k: usize| toks.get(k).map(|s| s.as_str()).unwrap_or("");
        match at(i) {
            "*" => return None,
            "async" if at(i + 1) == "function" => {
                let k = if at(i + 2) == "*" { i + 3 } else { i + 2 };
                names.insert(at(k).to_string());
            }
            "function" => {
                let k = if at(i + 1) == "*" { i + 2 } else { i + 1 };
                names.insert(at(k).to_string());
            }
            "const" | "let" | "var" | "class" => {
                names.insert(at(i + 1).to_string());
            }
            "{" => {
                let mut k = i + 1;
                while k < toks.len() && toks[k] != "}" {
                    // `a`, `a as b`: the name it is exported under.
                    let mut name = toks[k].clone();
                    if at(k + 1) == "as" {
                        name = at(k + 2).to_string();
                        k += 2;
                    }
                    if name != "," {
                        names.insert(name);
                    }
                    k += 1;
                }
            }
            _ => {}
        }
    }
    names.retain(|n| !n.is_empty() && n.chars().all(word));
    Some(names)
}

/// Each `extern js` file a program names, said wrong where it is: not there, not JavaScript, or
/// without an export the program declares. `sources` are the program's files by number.
pub fn check_files(body: &Body, errs: &mut Vec<Diag>) {
    let mut read: HashMap<String, Option<Option<BTreeSet<String>>>> = HashMap::new();
    for it in &body.items {
        let Item::Func { name, body: marks, pos, .. } = it else { continue };
        let Some(x) = of(marks) else { continue };
        if !(x.file.ends_with(".js") || x.file.ends_with(".mjs")) {
            let d = Diag::new(*pos, "H241", &format!("`extern js \"{}\"` is not a JavaScript file", x.file));
            errs.push(d.fix("name a module of the program's own ending .js or .mjs: `extern js \"./glue.js\"` (another site's script is `extern script \"https://…\"`)"));
            continue;
        }
        let said =
            read.entry(x.at.to_string()).or_insert_with(|| std::fs::read_to_string(x.at).ok().map(|s| exports(&s)));
        match said {
            None => {
                let d = Diag::new(*pos, "H241", &format!("no file `{}` for `extern js`", x.file));
                errs.push(d.fix("the path is from the file that declares it: `extern js \"./glue.js\"` is beside it"));
            }
            Some(Some(names)) if !names.contains(name) => {
                let has: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                let there = if has.is_empty() {
                    "it exports nothing".to_string()
                } else {
                    format!("it exports {}", has.join(", "))
                };
                let d = Diag::new(*pos, "H242", &format!("`{}` has no export `{name}`: {there}", x.file));
                errs.push(d.fix(&format!("in the file: `export function {name}(…) {{ … }}`, or declare one it has")));
            }
            _ => {}
        }
    }
    for (url, integrity, pos) in &body.scripts {
        if !url.starts_with("https://")
            || url.len() <= "https://".len()
            || url.contains(char::is_whitespace)
            || url.contains('"')
        {
            let d = Diag::new(*pos, "H245", &format!("`extern script \"{url}\"` is not a whole https address"));
            errs.push(d.fix("another site's script by its exact address: `extern script \"https://js.stripe.com/v3/\"` (a file of the program's own is `extern js \"./glue.js\"`)"));
        }
        if let Some(i) = integrity {
            let ok = ["sha256-", "sha384-", "sha512-"].iter().any(|p| i.starts_with(p))
                && i.len() > 7
                && i[7..].chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='));
            if !ok {
                let d = Diag::new(*pos, "H245", "`integrity=` is a hash of the script: `sha384-` and its base64");
                errs.push(d.fix("integrity=\"sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC\" (the site that serves the script says it)"));
            }
        }
    }
}

/// The `<script>` lines `extern script` puts in the head, each once, in the order written. They
/// are `defer`: run in order, before the page's own module, which is deferred too.
pub fn head(body: &Body) -> String {
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    for (url, integrity, _) in &body.scripts {
        if !seen.insert(url.clone()) {
            continue;
        }
        let url = url.replace('&', "&amp;");
        match integrity {
            Some(i) => {
                out.push_str(&format!("<script defer src=\"{url}\" integrity=\"{i}\" crossorigin=anonymous></script>"))
            }
            None => out.push_str(&format!("<script defer src=\"{url}\"></script>")),
        }
    }
    out
}

/// Where each side loads each file from, and what of it was written (by `Gen`, `stub`).
#[derive(Default, Clone)]
pub struct Files {
    /// By where the file is: what the stub `import()`s, as JavaScript (a page's is a path from
    /// its address, `XJB`; the back end's from `server/main.js`).
    pub load: HashMap<String, String>,
    /// The files a stub was written for.
    pub used: BTreeSet<String>,
}

/// How a file is named once shipped: its name, the first eight of its bytes' hash, `.js`.
pub fn shipped(at: &str, bytes: &[u8]) -> String {
    let stem = Path::new(at).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "glue".into());
    let stem: String =
        stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    format!("{stem}.{}.js", &crate::pwa::hash(&[bytes])[..8])
}

/// Where the compiler's checks stop, in words for a reviewer: `extern js "./glue.js": double, later`
/// (`off` where it says so), and `extern script "https://…"` (with `integrity` where it has one).
pub fn edge(body: &Body) -> Vec<String> {
    let mut files: Vec<(String, bool, Vec<String>)> = Vec::new();
    for it in &body.items {
        if let Item::Func { name, body, .. } = it {
            if let Some(x) = of(body) {
                match files.iter_mut().find(|f| f.0 == x.file) {
                    Some(f) => f.2.push(name.clone()),
                    None => files.push((x.file.to_string(), x.off, vec![name.clone()])),
                }
            }
        }
    }
    let mut out: Vec<String> = files
        .into_iter()
        .map(|(f, off, fns)| format!("extern js \"{f}\"{}: {}", if off { " off" } else { "" }, fns.join(", ")))
        .collect();
    let mut seen = BTreeSet::new();
    for (url, integrity, _) in &body.scripts {
        if seen.insert(url.clone()) {
            out.push(format!("extern script \"{url}\"{}", if integrity.is_some() { " (integrity)" } else { "" }));
        }
    }
    out
}

/// Every file the program's `extern js` lines name, by where it is.
pub fn all(body: &Body) -> BTreeSet<String> {
    body.items
        .iter()
        .filter_map(|it| match it {
            Item::Func { body, .. } => of(body).map(|x| x.at.to_string()),
            _ => None,
        })
        .collect()
}

/// What the page's stubs load each file by. `how`: 0 `mote dev` (as it lies, from the entry's
/// folder), 1 a build (`assets/…`), 2 inside the page (`data:`).
pub fn page_loads(body: &Body, how: u8, dir: Option<&Path>) -> Files {
    let mut f = Files::default();
    for at in all(body) {
        let bytes = std::fs::read(&at).unwrap_or_default();
        let load = match how {
            0 => {
                let rel = dir
                    .and_then(|d| Path::new(&at).strip_prefix(d).ok())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(&at));
                let rel = rel
                    .components()
                    .filter(|c| !matches!(c, std::path::Component::CurDir))
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                format!("import(new URL({},XJB).href)", crate::diag::json_str(&rel))
            }
            1 => format!(
                "import(new URL({},XJB).href)",
                crate::diag::json_str(&format!("assets/{}", shipped(&at, &bytes)))
            ),
            _ => format!(
                "import({})",
                crate::diag::json_str(&format!("data:text/javascript;base64,{}", crate::pwa::base64(&bytes)))
            ),
        };
        f.load.insert(at, load);
    }
    f
}

/// What the back end's stubs load each file by: from beside `server/main.js`, or, under `mote dev`
/// and `mote test` (`as_lies`), the file where it is (so what it imports is found from there).
pub fn server_loads(body: &Body, as_lies: bool) -> Files {
    let mut f = Files::default();
    for at in all(body) {
        let load = if as_lies {
            let whole = std::fs::canonicalize(&at).unwrap_or_else(|_| PathBuf::from(&at));
            format!("import({})", crate::diag::json_str(&format!("file://{}", whole.display())))
        } else {
            let bytes = std::fs::read(&at).unwrap_or_default();
            format!("import({})", crate::diag::json_str(&format!("./js/{}", shipped(&at, &bytes))))
        };
        f.load.insert(at, load);
    }
    f
}

/// The files to ship: `(name in the build, bytes)` for each file a side's stub was written for.
pub fn ship(page: &Files, server: Option<&Files>, page_files: bool) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    if page_files {
        for at in &page.used {
            let bytes = std::fs::read(at).unwrap_or_default();
            out.push((format!("assets/{}", shipped(at, &bytes)), bytes));
        }
    }
    if let Some(s) = server {
        for at in &s.used {
            let bytes = std::fs::read(at).unwrap_or_default();
            out.push((format!("server/js/{}", shipped(at, &bytes)), bytes));
        }
    }
    out
}

/// The stub a side writes for one fn: `async function $name(…){return XJ(load, file, name, [args], type)}`.
pub fn stub(name: &str, params: &[String], file: &str, load: &str, ty: &str) -> String {
    let ps: Vec<String> = params.iter().map(|p| format!("${p}")).collect();
    format!(
        "async function ${name}({0}){{return XJ(()=>{load},{1},{2},[{0}],{ty})}}",
        ps.join(","),
        crate::diag::json_str(file),
        crate::diag::json_str(name),
    )
}

/// What each fn of an `extern js` file is to give, as the runtime checks it, by name.
pub fn rets(body: &Body) -> HashMap<String, String> {
    let shapes: HashMap<String, Vec<(String, Ty)>> = body
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Shape { name, fields, .. } => Some((name.clone(), fields.clone())),
            _ => None,
        })
        .collect();
    body.items
        .iter()
        .filter_map(|it| match it {
            Item::Func { name, body, ret, .. } if of(body).is_some() => {
                Some((name.clone(), ret.as_ref().map(|t| wire(t, &shapes, 0)).unwrap_or("\"j\"".into())))
            }
            _ => None,
        })
        .collect()
}
