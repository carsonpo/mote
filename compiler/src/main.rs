//! `mote`: the compiler's command line.

extern crate alloc;

mod access;
mod agents;
mod api;
mod assets;
mod ast;
mod atomic;
#[cfg(test)]
#[path = "../../batteries/aud/core.rs"]
#[allow(clippy::needless_range_loop)]
mod aud;
mod build;
mod c3;
mod desktop;
mod dev;
mod diag;
mod editor;
mod emit;
#[path = "../../batteries/flate/core.rs"]
#[allow(dead_code)]
mod flate;
// The syntax battery's reading of a grammar: the compiler checks `grammar Name from "file"`
// with it as the program is built (H310, H311). Only that part of it is used here; the rest
// (parsing text by the grammar) runs in the battery's wasm, so its dead code is not a mistake.
#[path = "../../batteries/syntax/grammar.rs"]
#[allow(dead_code)]
mod grammar;
mod guard;
mod keyflow;
// The html battery's reading, cleaning and text, tested here (`tests_html.rs`); the battery itself is its wasm.
#[cfg(test)]
#[path = "../../batteries/html/core.rs"]
#[allow(dead_code)]
mod html;
mod icons;
#[cfg(test)]
#[path = "../../batteries/img/core.rs"]
// Index loops over 8×8 blocks read better as they are.
#[allow(clippy::needless_range_loop, clippy::type_complexity)]
mod img;
mod index;
mod js;
mod jscheck;
mod lazy;
mod lex;
mod listen;
mod lsp;
mod model;
mod moves;
#[cfg(test)]
#[path = "../../batteries/mp4/core.rs"]
mod mp4;
mod openapi;
mod ops;
mod parse;
#[cfg(test)]
#[path = "../../batteries/pdf/core.rs"]
#[allow(dead_code, clippy::all)]
mod pdf;
mod perf;
// The plot battery's numbers, tested here (`tests_plot.rs`); the battery itself is its wasm.
#[cfg(test)]
#[path = "../../batteries/plot/core.rs"]
#[allow(dead_code)]
mod plot;
mod policy;
mod pwa;
mod sw;
// The `re` engine: the compiler reads written-out patterns with it.
#[path = "../../batteries/re/core.rs"]
#[allow(dead_code)]
mod regex;
// The labels of the legacy multi-byte character sets, which the charsets battery reads: a
// program that can name one to `b.text` is given it (lazy.rs).
#[path = "../../batteries/charsets/labels.rs"]
mod charset_labels;
// The charsets battery's decoders, tested here natively (tests_charsets.rs).
#[cfg(test)]
#[path = "../../batteries/charsets/core.rs"]
#[allow(dead_code)]
mod charsets_core;
mod routes;
#[cfg(test)]
#[path = "../../batteries/scan/core.rs"]
#[allow(
    dead_code,
    clippy::needless_range_loop,
    clippy::too_many_arguments,
    clippy::manual_range_contains,
    clippy::unnecessary_map_or,
    clippy::nonminimal_bool
)]
mod scan;
mod share;
mod split;
mod srcmap;
mod stream;
mod sys;
mod tables;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_access;
#[cfg(test)]
mod tests_admin;
#[cfg(test)]
mod tests_back;
#[cfg(test)]
mod tests_back_edges;
#[cfg(test)]
mod tests_back_more;
#[cfg(test)]
mod tests_batteries;
#[cfg(test)]
mod tests_charsets;
#[cfg(test)]
mod tests_crypto;
#[cfg(test)]
mod tests_data;
#[cfg(test)]
mod tests_e2;
#[cfg(test)]
mod tests_e2b;
#[cfg(test)]
mod tests_e2c;
#[cfg(test)]
mod tests_engine_more;
#[cfg(test)]
mod tests_extensions_asked;
#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_fulltext;
#[cfg(test)]
mod tests_grammar;
#[cfg(test)]
mod tests_guarding;
#[cfg(test)]
mod tests_html;
#[cfg(test)]
mod tests_img;
#[cfg(test)]
mod tests_js;
#[cfg(test)]
mod tests_keyflow;
#[cfg(test)]
mod tests_lang_page_kit;
#[cfg(test)]
mod tests_later;
#[cfg(test)]
mod tests_live_rows;
#[cfg(test)]
mod tests_media_page;
#[cfg(test)]
mod tests_model;
#[cfg(test)]
mod tests_names_kit;
#[cfg(test)]
mod tests_newest;
#[cfg(test)]
mod tests_openapi;
#[cfg(test)]
mod tests_outside;
#[cfg(test)]
mod tests_page;
#[cfg(test)]
mod tests_paths;
#[cfg(test)]
mod tests_photos;
#[cfg(test)]
mod tests_plot;
#[cfg(test)]
mod tests_re;
#[cfg(test)]
mod tests_review;
#[cfg(test)]
mod tests_richtext;
#[cfg(test)]
mod tests_rtc;
#[cfg(test)]
mod tests_schema;
#[cfg(test)]
mod tests_search;
#[cfg(test)]
mod tests_seen_failures;
#[cfg(test)]
mod tests_share;
#[cfg(test)]
mod tests_shortcuts_fns;
#[cfg(test)]
mod tests_signin_by_others;
#[cfg(test)]
mod tests_sockets;
#[cfg(test)]
mod tests_staying_up;
#[cfg(test)]
mod tests_stream;
#[cfg(test)]
mod tests_sw;
#[cfg(test)]
mod tests_touch;
#[cfg(test)]
mod tests_virtual;
#[cfg(test)]
mod tests_way_out;
#[cfg(test)]
mod tests_window;
#[cfg(test)]
mod tests_words;
#[cfg(test)]
mod tests_writes;
#[cfg(test)]
mod tests_written;
#[cfg(test)]
mod tests_xlsx;
mod toks;
mod tree;
mod types;
mod usage;
mod view;
mod wasm;
mod words;
#[cfg(test)]
#[path = "../../batteries/xlsx/core.rs"]
#[allow(dead_code)]
mod xlsx;
#[cfg(test)]
#[path = "../../batteries/zip/core.rs"]
mod zip;

use build::Mode;
use std::path::PathBuf;
use std::process::ExitCode;

/// The driver of a page (`mote drive` writes it out; `mote test` gives it to the harness).
const DRIVE: &str = include_str!("../../tools/drive/mote-drive.mjs");

const HELP: &str = "mote: .mote in, static HTML out

  mote build [entry] [--out dir]   write an installable app into dir (default: app.mote, dist)
             [--single]            one HTML file: no manifest, no service worker
             [--lib]               an ES module of the file's fns for Bun (no browser, no server)
             [--desktop] [--standalone] [--remote url] [--target macos|windows|linux]
                                   [--dmg] [--sign identity] [--notarize profile]
                                   package a native desktop app (.app/.dmg, Windows, Linux AppDir/.deb)
  mote sign-update --keygen        generate an Ed25519 keypair for desktop auto-updates
  mote sign-update <zip> --version v --url u --key hex [--notes n] [--out latest.json]
                                   sign a desktop update manifest (Ed25519 + SHA-256)
             [--api]               beside server/api.json (always written), openapi.json and client.ts
             [--check dir]         build it apart, and say whether dir (a build someone else made, or
                                   the files a server sends) is the same, byte for byte; writes nothing there
  mote run   [entry] [--fn name] [--args file.json|json|-]
                                   run one fn headless in Bun with JSON arguments and print its JSON result
  mote serve [dir] [--port n]      serve a built directory (default: dist, 4870)
             [--404]               an address with no file gets 404.html, with the status 404
  mote dev   [entry] [--port n] [--desktop] [--remote url]
                                   serve it and reload on every save (default: 4870; --desktop opens native window)
  mote check [entry] [--json]      report what is wrong, and the fix
             [--perf]              what is copied to workers, and what `mote dev` measured
             [--strict]            what is only a warning (a `server fn` with no `requires`) is an error
             [--access [Name]]     who may do what: every model operation, call and route with its rule, in
                                   words, and what is worth a look (one model or call: its name; --json: as data)
             [--disk]              what the back end keeps on its own disk, and what keeps each elsewhere
             [--against other]     against another program (its entry, or its dist/server/api.json): the models
                                   both keep in one database (MOTE_SQL), and its `extern server fn`s
  mote test  [entry] [words] [--json]  run the program's `test` blocks (those whose name has the words): Bun runs them
  mote migrate [entry] --plan      the SQL the models' last changes ask of a database, and nothing done
               [--drop Name.field] say that a removed field (or model: Name) may go, with what it held
  mote migrate [entry] --to postgres [--data dir] [--dry-run] [--replace]
                                   move the data folder's SQLite stores to MOTE_SQL's Postgres, checked
  mote restore <snapshot> <data>   put a snapshot's databases and files (MOTE_BACKUP) back into a data folder; stop the back end first
  mote editor [name]               set an editor up for Mote: vscode, cursor, neovim, vim, helix, emacs…
mote drive [--out file]          the driver for a built page (real taps, keys and swipes; no waits): prints it, or writes it
  mote api expand app.mote [Name]  the Mote an `api Name from \"spec.json\"` is made into, to start an extension from
  mote tree app.mote [--json]      the file's syntax tree: every part, its kind, name, start and end
  mote lsp                         the language server an editor talks to (docs/editor-plugin.md)
  mote card                        the language in brief (the whole of it: docs/README.md)
  mote runtime [part] [--server]   the runtime's parts and their sizes, or one part's JavaScript
  mote --version                   which version this is
";

/// `mote migrate app.mote --to postgres --data data`: the program built as the mover, which Bun
/// runs with the data folder as MOTE_DATA and MOTE_SQL (and MOTE_SQL_DIRECT, MOTE_SQL_CA,
/// MOTE_ACCOUNTS) as they are set; what it prints is the report, and its status the command's.
fn migrate_to(entry: &std::path::Path, data: Option<PathBuf>, replace: bool, dry: bool) -> ExitCode {
    let o = match build::compile_move(entry) {
        Ok(o) => o,
        Err(errs) => return report(&errs, false),
    };
    let Some((code, _, _)) = o.server.filter(|_| o.models.is_some()) else {
        eprintln!(
            "mote: {} keeps no models, so nothing of it is kept in Postgres: there is nothing to move",
            entry.display()
        );
        return ExitCode::FAILURE;
    };
    if o.models.as_ref().is_some_and(|m| !m.pending.is_empty()) {
        eprintln!("mote: schema.lock is behind the source ({} statement(s) the data has not run: `mote migrate --plan`). Move the data the deployed build wrote, with the source that built it", o.models.as_ref().map_or(0, |m| m.pending.len()));
        return ExitCode::FAILURE;
    }
    let data =
        data.or_else(|| std::env::var_os("MOTE_DATA").map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("data"));
    if !data.is_dir() {
        eprintln!("mote: --data {}: there is no such folder", data.display());
        return ExitCode::FAILURE;
    }
    let dir = std::env::temp_dir().join(format!("mote-move-{}", std::process::id()));
    let main = dir.join("main.js");
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&main, code)) {
        eprintln!("mote: can't write {}: {e}", main.display());
        return ExitCode::FAILURE;
    }
    let mut bun = std::process::Command::new("bun");
    bun.arg(&main).env("MOTE_DATA", &data).env("MOTE_LOG", std::env::var("MOTE_LOG").unwrap_or_else(|_| "warn".into()));
    if replace {
        bun.arg("--replace");
    }
    if dry {
        bun.arg("--dry-run");
    }
    let status = bun.status();
    let _ = std::fs::remove_dir_all(&dir);
    match status {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("mote: the data is moved by Bun, and `bun` could not be started: {e}");
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(|s| s.as_str()), Some("--version" | "-V" | "version")) {
        println!("mote {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if matches!(args.first().map(|s| s.as_str()), Some("sign-update")) {
        return match desktop::run_sign_update(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("mote: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let mut pos = Vec::new();
    let (mut out, mut port, mut json, mut single, mut perf) = (PathBuf::from("dist"), 4870u16, false, false, false);
    let (mut lib, mut run_fn, mut run_args): (bool, Option<String>, Option<String>) = (false, None, None);
    let (mut desktop, mut standalone, mut remote): (bool, bool, Option<String>) = (false, false, None);
    let (mut target_os, mut dmg, mut sign_id, mut notarize_prof): (
        Option<String>,
        bool,
        Option<String>,
        Option<String>,
    ) = (None, false, None, None);
    let mut server = false;
    let (mut plan, mut drops) = (false, Vec::new());
    // `mote migrate --to postgres`: where to, the data folder, and its two words.
    let (mut to, mut data, mut replace, mut dry): (Option<String>, Option<PathBuf>, bool, bool) =
        (None, None, false, false);
    let mut strict = false;
    let (mut api, mut against) = (false, Vec::new());
    let (mut access, mut access_name): (bool, Option<String>) = (false, None);
    let mut disk = false;
    let mut not_found = false;
    let mut check_dir: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json = true,
            "--single" => single = true,
            "--lib" => lib = true,
            "--desktop" => desktop = true,
            "--standalone" => standalone = true,
            "--dmg" => dmg = true,
            "--target" | "--sign" | "--notarize" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("mote: {} needs a value", args[i]);
                    return ExitCode::from(2);
                };
                match args[i].as_str() {
                    "--target" => target_os = Some(v.clone()),
                    "--sign" => sign_id = Some(v.clone()),
                    _ => notarize_prof = Some(v.clone()),
                }
                i += 1;
            }
            "--remote" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("mote: --remote needs a URL");
                    return ExitCode::from(2);
                };
                remote = Some(v.clone());
                i += 1;
            }
            "--fn" | "--args" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("mote: {} needs a value", args[i]);
                    return ExitCode::from(2);
                };
                if args[i] == "--fn" {
                    run_fn = Some(v.clone());
                } else {
                    run_args = Some(v.clone());
                }
                i += 1;
            }
            "--perf" => perf = true,
            "--strict" => strict = true,
            "--server" => server = true,
            "--plan" => plan = true,
            "--replace" => replace = true,
            "--dry-run" => dry = true,
            "--to" | "--data" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("mote: {} needs a value: `mote migrate app.mote --to postgres --data data`", args[i]);
                    return ExitCode::from(2);
                };
                if args[i] == "--to" {
                    to = Some(v.clone());
                } else {
                    data = Some(PathBuf::from(v));
                }
                i += 1;
            }
            "--api" => api = true,
            "--disk" => disk = true,
            "--404" => not_found = true,
            // (`--access Invite`: one model or one call. A word that ends in `.mote` is the entry.)
            "--access" => {
                access = true;
                if let Some(v) = args.get(i + 1).filter(|v| !v.starts_with("--") && !v.ends_with(".mote")) {
                    access_name = Some(v.clone());
                    i += 1;
                }
            }
            "--against" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("mote: --against needs the other program: its entry (`mote check pro/app.mote --against customer/app.mote`), or its `dist/server/api.json`");
                    return ExitCode::from(2);
                };
                against.push(PathBuf::from(v));
                i += 1;
            }
            "--check" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!(
                        "mote: --check needs the folder to hold the build against: `mote build app.mote --check dist`"
                    );
                    return ExitCode::from(2);
                };
                check_dir = Some(PathBuf::from(v));
                i += 1;
            }
            "--drop" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("mote: --drop needs a name: `Model.field`, or `Model`");
                    return ExitCode::from(2);
                };
                drops.push(v.clone());
                i += 1;
            }
            "--out" | "--port" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("mote: {} needs a value", args[i]);
                    return ExitCode::from(2);
                };
                if args[i] == "--out" {
                    out = PathBuf::from(v);
                } else if let Ok(p) = v.parse() {
                    port = p;
                } else {
                    eprintln!("mote: --port needs a number");
                    return ExitCode::from(2);
                }
                i += 1;
            }
            a if a.starts_with("--") => {
                eprintln!("mote: unknown flag {a}");
                return ExitCode::from(2);
            }
            a => pos.push(a.to_string()),
        }
        i += 1;
    }
    let entry = PathBuf::from(pos.first().map(|s| s.as_str()).unwrap_or("app.mote"));
    match args.first().map(|s| s.as_str()) {
        Some("build") if check_dir.is_some() => check_build(&entry, &check_dir.unwrap_or_default(), single, api),
        Some("build") if lib => match build::compile_lib(&entry) {
            Ok(o) => {
                let target = if out.extension().is_some_and(|e| e == "js" || e == "mjs") {
                    out.clone()
                } else {
                    out.join("lib.js")
                };
                let made = std::fs::create_dir_all(target.parent().unwrap_or(std::path::Path::new(".")));
                if let Err(e) = made.and_then(|_| std::fs::write(&target, &o.js)) {
                    eprintln!("mote: can't write {}: {e}", target.display());
                    return ExitCode::FAILURE;
                }
                let names: Vec<&str> = o.exports.iter().map(|(n, _)| n.as_str()).collect();
                println!(
                    "{}  {} bytes ({} exported fn{}: {})",
                    target.display(),
                    o.js.len(),
                    names.len(),
                    if names.len() == 1 { "" } else { "s" },
                    names.join(", ")
                );
                ExitCode::SUCCESS
            }
            Err(errs) => report(&errs, json),
        },
        Some("run") => match build::compile_lib(&entry) {
            Ok(o) => {
                let fn_name = run_fn.unwrap_or_else(|| "main".into());
                let Some((_, params)) = o.exports.iter().find(|(n, _)| n == &fn_name) else {
                    let avail: Vec<&str> = o.exports.iter().map(|(n, _)| n.as_str()).collect();
                    eprintln!(
                        "mote: `{fn_name}` is not a top-level fn of {} (available: {})",
                        entry.display(),
                        if avail.is_empty() { "none".into() } else { avail.join(", ") }
                    );
                    return ExitCode::FAILURE;
                };
                let dir = std::env::temp_dir().join(format!("mote-run-{}", std::process::id()));
                let lib_path = dir.join("lib.mjs");
                let runner_path = dir.join("run.mjs");
                let params_json: Vec<String> = params.iter().map(|p| diag::json_str(p)).collect();
                let args_spec = run_args.as_deref().map(diag::json_str).unwrap_or_else(|| "null".into());
                let runner = format!(
                    concat!(
                        "import {{ readFileSync, existsSync }} from \"node:fs\";\n",
                        "import {{ {fn_name} as _fn }} from \"./lib.mjs\";\n",
                        "const params = [{params}];\n",
                        "const spec = {spec};\n",
                        "let callArgs = [];\n",
                        "if (spec !== null) {{\n",
                        "  const raw = spec === \"-\" ? readFileSync(0, \"utf8\") : (existsSync(spec) ? readFileSync(spec, \"utf8\") : spec);\n",
                        "  const parsed = JSON.parse(raw);\n",
                        "  if (Array.isArray(parsed)) callArgs = parsed;\n",
                        "  else if (parsed && typeof parsed === \"object\" && ((params.length > 1) || (params.length === 1 && Object.keys(parsed).length === 1 && Object.prototype.hasOwnProperty.call(parsed, params[0])))) callArgs = params.map(p => parsed[p]);\n",
                        "  else callArgs = [parsed];\n",
                        "}}\n",
                        "const res = await _fn(...callArgs);\n",
                        "if (res !== undefined) process.stdout.write(JSON.stringify(res) + \"\\n\");\n",
                    ),
                    fn_name = fn_name,
                    params = params_json.join(","),
                    spec = args_spec,
                );
                let ok = std::fs::create_dir_all(&dir)
                    .and_then(|_| std::fs::write(&lib_path, &o.js))
                    .and_then(|_| std::fs::write(&runner_path, &runner));
                if let Err(e) = ok {
                    eprintln!("mote: can't write {}: {e}", runner_path.display());
                    return ExitCode::FAILURE;
                }
                let status = std::process::Command::new("bun").arg(&runner_path).status();
                let _ = std::fs::remove_dir_all(&dir);
                match status {
                    Ok(s) if s.success() => ExitCode::SUCCESS,
                    Ok(s) => ExitCode::from(s.code().unwrap_or(1) as u8),
                    Err(e) => {
                        eprintln!("mote: can't run bun: {e}");
                        ExitCode::FAILURE
                    }
                }
            }
            Err(errs) => report(&errs, json),
        },
        Some("build") => match build::compile(&entry, if single { Mode::Single } else { Mode::Pwa }) {
            Ok(o) => {
                if let Err(e) = build::keep_lock(&o) {
                    eprintln!("mote: {e}");
                    return ExitCode::FAILURE;
                }
                // (What is not wrong yet and will be, in one line: `mote check` says each.)
                for line in guard::warned(&o.warnings) {
                    eprintln!("{line}");
                }
                if api && o.server.is_none() {
                    eprintln!("mote: --api: {} has no back end to describe", entry.display());
                }
                let file = out.join("index.html");
                let mut all = vec![("index.html".to_string(), o.html.clone().into_bytes())];
                all.extend(o.files);
                let mut total = 0;
                for (name, bytes) in &all {
                    let path = out.join(name);
                    let made = std::fs::create_dir_all(path.parent().unwrap_or(&out));
                    if let Err(e) = made.and_then(|_| std::fs::write(&path, bytes)) {
                        eprintln!("mote: can't write {}: {e}", path.display());
                        return ExitCode::FAILURE;
                    }
                    total += bytes.len();
                }
                println!("{}  {} bytes ({} of JavaScript)", file.display(), o.html.len(), o.js);
                for line in &o.edge {
                    println!("  outside what is checked: {line}");
                }
                if all.len() > 1 {
                    let names: Vec<&str> = all[1..].iter().map(|f| f.0.as_str()).collect();
                    println!("{}  {} bytes in all, with {}", out.display(), total, names.join(", "));
                }
                // The back end, and what is kept there and out of the page.
                if let Some((js, calls, kept)) = &o.server {
                    let path = out.join("server").join("main.js");
                    if let Err(e) = std::fs::create_dir_all(out.join("server")).and_then(|_| std::fs::write(&path, js))
                    {
                        eprintln!("mote: can't write {}: {e}", path.display());
                        return ExitCode::FAILURE;
                    }
                    // The source maps, beside it: where nothing is served (the back end reads them when a
                    // fault is to be told by its `.mote` lines). (A page with no back end has no map: every
                    // file of a build without one is the page's, and a static host serves them all.)
                    let maps = [("main.js.map", o.server_map.as_ref()), ("page.map", o.page_map.as_ref())];
                    for (name, map) in maps {
                        let path = out.join("server").join(name);
                        let done = match map {
                            Some(m) => std::fs::write(&path, m),
                            None => std::fs::remove_file(&path).or(Ok(())),
                        };
                        if let Err(e) = done {
                            eprintln!("mote: can't write {}: {e}", path.display());
                            return ExitCode::FAILURE;
                        }
                    }
                    let answers = if calls.is_empty() { "its models".to_string() } else { calls.join(", ") };
                    println!("{}  {} bytes: the back end, answering {answers}", path.display(), js.len());
                    // The back end described: always `api.json`; with `--api`, what is made from it.
                    let mut described = vec![("api.json", o.api.clone().unwrap_or_default())];
                    if api {
                        match api::parse(&described[0].1) {
                            Ok(a) => {
                                described.push(("openapi.json", api::openapi(&a)));
                                described.push(("client.ts", api::client_ts(&a)));
                            }
                            Err(e) => {
                                eprintln!("mote: its own api.json does not read: {e}");
                                return ExitCode::FAILURE;
                            }
                        }
                    }
                    for (name, text) in &described {
                        let path = out.join("server").join(name);
                        if let Err(e) = std::fs::write(&path, text) {
                            eprintln!("mote: can't write {}: {e}", path.display());
                            return ExitCode::FAILURE;
                        }
                    }
                    let names: Vec<&str> = described.iter().map(|d| d.0).collect();
                    println!("  described in: {} (beside it, and never served)", names.join(", "));
                    if !kept.is_empty() {
                        println!("  only on the back end, not in the page: {}", kept.join(", "));
                    }
                    println!("  run it with: bun {} --port 4870", path.display());
                    // For whoever runs it: a container's recipe, and every setting it reads. And beside each
                    // text file of the page a `.gz`, which the back end sends to whoever takes one (one left
                    // by an earlier build, beside a file that no longer gets one, is removed).
                    let mut written = vec![
                        ("Dockerfile".to_string(), ops::dockerfile().into_bytes()),
                        (".env.example".to_string(), ops::env_example_with(&o.env, &o.secrets, js).into_bytes()),
                    ];
                    let mut zipped = 0;
                    for (name, bytes) in &all {
                        if ops::zips(name, bytes.len()) {
                            written.push((format!("{name}.gz"), flate::gzip(bytes, 9)));
                            zipped += 1;
                        } else {
                            let _ = std::fs::remove_file(out.join(format!("{name}.gz")));
                        }
                    }
                    for (name, bytes) in &written {
                        if let Err(e) = std::fs::write(out.join(name), bytes) {
                            eprintln!("mote: can't write {}: {e}", out.join(name).display());
                            return ExitCode::FAILURE;
                        }
                    }
                    println!(
                        "  for whoever runs it: {} and {} ({} setting(s) of the program's own); {zipped} file(s) also as .gz",
                        out.join("Dockerfile").display(),
                        out.join(".env.example").display(),
                        o.env.len()
                    );
                    if !o.secrets.is_empty() {
                        let names: Vec<&str> = o.secrets.iter().map(|k| k.0.as_str()).collect();
                        println!("  it does not start without its secrets: {}", names.join(", "));
                    }
                }
                // The desktop local host (`native fn`s): written to `desktop/host.js` beside its source map.
                if let Some((djs, dcalls)) = &o.desktop_host {
                    let dpath = out.join("desktop").join("host.js");
                    if let Err(e) =
                        std::fs::create_dir_all(out.join("desktop")).and_then(|_| std::fs::write(&dpath, djs))
                    {
                        eprintln!("mote: can't write {}: {e}", dpath.display());
                        return ExitCode::FAILURE;
                    }
                    if let Some(dmap) = &o.desktop_map {
                        let _ = std::fs::write(out.join("desktop").join("host.js.map"), dmap);
                    }
                    let answers = if dcalls.is_empty() { "lifecycle hooks".to_string() } else { dcalls.join(", ") };
                    println!("{}  {} bytes: the desktop local host, answering {answers}", dpath.display(), djs.len());
                }
                // Native desktop bundle (`mote build --desktop`): packages the native shell + web assets + local host.
                if desktop {
                    let popts = desktop::PackageOpts {
                        target: target_os.as_deref(),
                        remote: remote.as_deref(),
                        standalone,
                        dmg,
                        sign: sign_id.as_deref(),
                        notarize: notarize_prof.as_deref(),
                    };
                    match desktop::package_desktop(
                        &entry,
                        &out,
                        &o.title,
                        &all,
                        o.desktop_host.as_ref().map(|(js, _)| (js.as_str(), o.desktop_map.as_deref())),
                        &popts,
                    ) {
                        Ok((bundle, notes)) => {
                            println!("{}  native desktop bundle", bundle.display());
                            for n in notes {
                                println!("  {n}");
                            }
                        }
                        Err(e) => {
                            eprintln!("mote: --desktop failed: {e}");
                            return ExitCode::FAILURE;
                        }
                    }
                }
                // A program drawn ahead with no back end of its own: its pages are written drawn, as
                // files, so that a host that only serves files sends them with their words too.
                // (What an earlier build drew is not this build's.)
                let _ = std::fs::remove_file(out.join("server").join("index.html"));
                if !o.drawn.is_empty() {
                    for path in o.drawn.iter().filter(|p| p.as_str() != "/") {
                        let was = out.join(path.trim_start_matches('/')).join("index.html");
                        let _ = std::fs::remove_file(was.with_extension("html.gz"));
                        let _ = std::fs::remove_file(was);
                    }
                    match draw_pages(&out, &o.drawn) {
                        Ok(n) => println!(
                            "  drawn for a host that only serves files: {n} of {} page(s) ({}); the page to draw from is kept as server/index.html",
                            o.drawn.len(),
                            o.drawn.join(", ")
                        ),
                        Err(why) => eprintln!("mote: the pages were not written drawn ({why}); the back end still draws them when it runs"),
                    }
                }
                // What names the build (policy.rs): `build.txt`, a line for each file a browser is sent
                // with its SHA-256, as the files now stand in the folder; the build's hash is the
                // SHA-256 of that list. (A page that is one file is its own list: nothing is written.)
                if !single {
                    let mut names: Vec<String> = all.iter().map(|f| f.0.clone()).collect();
                    names.extend(
                        o.drawn
                            .iter()
                            .filter(|p| p.as_str() != "/")
                            .map(|p| format!("{}/index.html", p.trim_matches('/'))),
                    );
                    let mut listed: Vec<(String, Vec<u8>)> = Vec::new();
                    for name in names.into_iter().filter(|n| policy::listed(n)) {
                        if let Ok(bytes) = std::fs::read(out.join(&name)) {
                            listed.push((name, bytes));
                        }
                    }
                    // (The pages a build wrote drawn carry the hash of their drawing's styles: a host that
                    // reads `_headers` is told them too, or its header would refuse what the page's own allows.)
                    let headers = out.join(policy::HEADERS_FILE);
                    if let Ok(was) = std::fs::read_to_string(&headers) {
                        let mut now = was.clone();
                        for (name, bytes) in listed.iter().filter(|f| f.0.ends_with(".html")) {
                            let _ = name;
                            now = policy::with_styles_of(&now, &String::from_utf8_lossy(bytes));
                        }
                        if now != was {
                            let _ = std::fs::write(&headers, now);
                        }
                    }
                    let list = policy::build_list(&listed);
                    let path = out.join(policy::BUILD_FILE);
                    if let Err(e) = std::fs::write(&path, &list) {
                        eprintln!("mote: can't write {}: {e}", path.display());
                        return ExitCode::FAILURE;
                    }
                    println!("{}  the build's hash: {}", path.display(), policy::build_hash(&list));
                } else {
                    println!(
                        "the build's hash (the page's own SHA-256): {}",
                        policy::hex(&policy::sha256(o.html.as_bytes()))
                    );
                }
                // The models: who may do what from the page, so that it is seen.
                if let Some(m) = &o.models {
                    if !m.table.is_empty() {
                        println!("models (schema {}), and what the page may do:", m.version);
                        for line in &m.table {
                            println!("  {line}");
                        }
                    }
                    if !m.pending.is_empty() {
                        println!("  schema.lock: {} new statement(s) for the data to follow (`mote migrate --plan` shows them)", m.pending.len());
                    }
                }
                ExitCode::SUCCESS
            }
            Err(errs) => report(&errs, json),
        },
        // What the models' changes ask of a database. `--plan` shows the SQL and writes
        // nothing; without it `schema.lock` is brought up to the source, and `--drop`
        // is the word that lets a removed field or model go.
        // An app's data moved from its SQLite files to Postgres (MOTE_SQL), by the mover built
        // from the program (runtime/server/move.mote).
        Some("migrate") if to.is_some() => {
            if to.as_deref() != Some("postgres") {
                eprintln!("mote: --to takes `postgres` (the data folder's SQLite files, moved to MOTE_SQL's database)");
                return ExitCode::from(2);
            }
            if !drops.is_empty() {
                eprintln!(
                    "mote: --drop is said to `mote migrate` without --to: change the schema first, then move the data"
                );
                return ExitCode::from(2);
            }
            migrate_to(&entry, data, replace, dry || plan)
        }
        Some("migrate") if replace || dry || data.is_some() => {
            eprintln!("mote: --replace, --dry-run and --data go with --to postgres: `mote migrate app.mote --to postgres --data data`");
            ExitCode::from(2)
        }
        Some("migrate") => match build::compile_with(&entry, Mode::Single, &drops) {
            Ok(o) => {
                let Some(m) = &o.models else {
                    println!("{}: no models, nothing to do", entry.display());
                    return ExitCode::SUCCESS;
                };
                if m.pending.is_empty() {
                    println!("schema {}: the lock is what the source says; nothing to run", m.version);
                } else {
                    println!(
                        "schema {}: {}",
                        m.version,
                        if plan { "what a database would run" } else { "what a database will run" }
                    );
                    for (local, sql) in &m.pending {
                        println!("  {}  {sql};", if *local { "browser " } else { "back end" });
                    }
                }
                if plan {
                    return ExitCode::SUCCESS;
                }
                match build::keep_lock(&o) {
                    Ok(()) => {
                        if m.lock.is_some() {
                            println!("wrote schema.lock: the back end applies it when it next starts, a page when it next opens");
                        }
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("mote: {e}");
                        ExitCode::FAILURE
                    }
                }
            }
            Err(errs) => report(&errs, json),
        },
        // Held against other programs: the models they keep in one database, and the calls
        // one back end makes to another.
        Some("check") if !against.is_empty() => check_against(&entry, &against, json),
        // Who may do what: a report, so the exit code is 0 for any program that compiles.
        // What the back end keeps on its own disk (docs/back-end.md, "Containers with an ephemeral disk").
        Some("check") if disk => match build::compile(&entry, Mode::Single) {
            Ok(o) => {
                let none = model::Schema::default();
                let schema = o.models.as_ref().map(|m| &m.schema).unwrap_or(&none);
                let Some(p) = &o.program else {
                    println!("{}: no back end, so nothing kept on its disk", entry.display());
                    return ExitCode::SUCCESS;
                };
                let report = access::survey(p, schema, &o.sources, &entry.display().to_string());
                print!("{}", if json { report.disk_json() } else { report.disk_text() });
                ExitCode::SUCCESS
            }
            Err(errs) => report(&errs, json),
        },
        Some("check") if access => match build::compile(&entry, Mode::Single) {
            Ok(o) => {
                let none = model::Schema::default();
                let schema = o.models.as_ref().map(|m| &m.schema).unwrap_or(&none);
                // (Where the checks stop: code of the program's own JavaScript, and other sites'.)
                if !json && access_name.is_none() {
                    for line in &o.edge {
                        println!("outside what is checked: {line}");
                    }
                }
                let Some(p) = &o.program else {
                    println!("{}: no back end, so nothing outside the page to ask: no model kept there, no `server fn`, no route", entry.display());
                    return ExitCode::SUCCESS;
                };
                let report = access::survey(p, schema, &o.sources, &entry.display().to_string());
                if let Some(name) = access_name.as_deref().filter(|n| !report.has(n)) {
                    eprintln!("mote: --access {name}: the back end has no model and no call of that name");
                    return ExitCode::from(2);
                }
                print!(
                    "{}",
                    if json { report.json(access_name.as_deref()) } else { report.text(access_name.as_deref()) }
                );
                ExitCode::SUCCESS
            }
            Err(errs) => report(&errs, json),
        },
        Some("check") => match build::compile(&entry, Mode::Single) {
            Ok(o) if perf => {
                let measured = std::fs::read_to_string(perf::path(&entry)).ok().map(|t| perf::parse(&t));
                print!("{}", perf::report(&o.notes, &o.placed, measured.as_deref(), json));
                ExitCode::SUCCESS
            }
            // (A warning is said, and fails nothing unless `--strict` asks: then it is an error like any.)
            Ok(o) if strict && !o.warnings.is_empty() => report(&o.warnings, json),
            Ok(o) => {
                if json {
                    let all: Vec<String> = o.warnings.iter().map(|d| d.json_warning()).collect();
                    println!("[{}]", all.join(","));
                } else {
                    for w in &o.warnings {
                        eprintln!("{}", w.shown(true));
                    }
                    // (Where the checks stop, said each time: docs/js.md.)
                    for line in &o.edge {
                        eprintln!("mote: outside what is checked: {line}");
                    }
                    if !o.warnings.is_empty() {
                        let n = o.warnings.len();
                        eprintln!(
                            "mote: {n} warning{}: nothing is refused yet (`mote check --strict` refuses them)",
                            if n == 1 { "" } else { "s" }
                        );
                    }
                }
                ExitCode::SUCCESS
            }
            Err(errs) => report(&errs, json),
        },
        // The program's own tests (`test "…"` blocks): the back end is built with a harness where
        // its listener would be, and Bun runs it: a line a test, status 1 if any failed.
        Some("test") => match build::compile(&entry, Mode::Test) {
            Ok(o) => {
                let Some((code, _, _)) = o.server else {
                    println!("no tests: write `test \"what is so\"` and lines under it");
                    return ExitCode::SUCCESS;
                };
                let dir = std::env::temp_dir().join(format!("mote-test-{}", std::process::id()));
                let main = dir.join("server").join("main.js");
                if let Err(e) = std::fs::create_dir_all(dir.join("server")).and_then(|_| std::fs::write(&main, code)) {
                    eprintln!("mote: can't write {}: {e}", main.display());
                    return ExitCode::FAILURE;
                }
                let mut bun = std::process::Command::new("bun");
                bun.arg(&main).args(pos.iter().skip(1));
                // A test of the page among them: the page is built beside the back end, as `mote build`
                // builds it, and the driver written there, for the harness to open a browser with.
                if std::fs::read_to_string(&main).is_ok_and(|code| code.contains(c3::PAGE_MARK)) {
                    let page = match build::compile(&entry, Mode::Pwa) {
                        Ok(o) => o,
                        Err(errs) => return report(&errs, json),
                    };
                    let mut all = vec![("index.html".to_string(), page.html.into_bytes())];
                    all.extend(page.files);
                    all.push(("server/mote-drive.mjs".to_string(), DRIVE.as_bytes().to_vec()));
                    for (name, bytes) in &all {
                        let path = dir.join(name);
                        let made = std::fs::create_dir_all(path.parent().unwrap_or(&dir));
                        if let Err(e) = made.and_then(|_| std::fs::write(&path, bytes)) {
                            eprintln!("mote: can't write {}: {e}", path.display());
                            return ExitCode::FAILURE;
                        }
                    }
                    bun.env("MOTE_DRIVE", dir.join("server").join("mote-drive.mjs"));
                }
                if json {
                    bun.arg("--json");
                }
                // (Nothing of the machine's own back end reaches a test: its data, its settings.)
                bun.env("MOTE_DATA", dir.join("data"));
                for name in ["MOTE_SQL", "MOTE_BACKUP", "MOTE_ACCOUNTS", "MOTE_JOBS", "MOTE_DEV", "MOTE_COOKIE_DOMAIN"]
                {
                    bun.env_remove(name);
                }
                if std::env::var_os("MOTE_LOG").is_none() {
                    bun.env("MOTE_LOG", "off");
                }
                if std::env::var_os("MOTE_PEER_SECRET").is_none() {
                    bun.env("MOTE_PEER_SECRET", "0123456789abcdef0123456789abcdef01234567");
                }
                let status = bun.status();
                let _ = std::fs::remove_dir_all(&dir);
                match status {
                    Ok(s) if s.success() => ExitCode::SUCCESS,
                    Ok(_) => ExitCode::FAILURE,
                    Err(e) => {
                        eprintln!("mote: tests are run by Bun, and `bun` could not be started: {e}");
                        ExitCode::from(2)
                    }
                }
            }
            Err(errs) => report(&errs, json),
        },
        Some("dev") if desktop => dev::serve_desktop(&entry, port, remote.as_deref()),
        Some("dev") => dev::serve(&entry, port),
        Some("serve") => {
            dev::serve_dir(&PathBuf::from(pos.first().map(|s| s.as_str()).unwrap_or("dist")), port, not_found)
        }
        // The runtime's own Mote: `mote runtime` says whether it compiles and how big each
        // part is; `mote runtime NAME` prints that part's JavaScript (`--server`: the back end's).
        Some("runtime") => match build::mote_parts(server) {
            Ok(parts) => {
                match pos.first() {
                    Some(name) => match parts.iter().find(|p| &p.name == name) {
                        // (`--strict`: as a page that says `policy=strict` and `update=ask` carries it.)
                        Some(p) => println!("{}", sys::pick(&p.js, if strict { "SA" } else { "" })),
                        None => {
                            eprintln!("mote: no part `{name}` is written in Mote");
                            return ExitCode::FAILURE;
                        }
                    },
                    None => {
                        for p in &parts {
                            println!(
                                "{:8} {:6} bytes  needs {}",
                                p.name,
                                sys::pick(&p.js, "").len(),
                                p.needs.join(" ")
                            );
                        }
                        println!(
                            "ok: {} parts, {} bytes",
                            parts.len(),
                            parts.iter().map(|p| sys::pick(&p.js, "").len()).sum::<usize>()
                        );
                    }
                }
                ExitCode::SUCCESS
            }
            Err(errs) => {
                for e in errs {
                    eprintln!("runtime/{e}");
                }
                ExitCode::FAILURE
            }
        },
        // A snapshot's databases, put back into a data folder.
        Some("restore") => match (pos.first(), pos.get(1)) {
            (Some(from), Some(to)) => match restore(&PathBuf::from(from), &PathBuf::from(to)) {
                Ok(names) => {
                    println!("restored into {to}: {}", names.join(", "));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("mote: {e}");
                    ExitCode::FAILURE
                }
            },
            _ => {
                eprintln!("mote: restore takes a snapshot's folder and the data folder: `mote restore data/backups/2026-11-20T14-00-00Z data`");
                ExitCode::from(2)
            }
        },
        // The Mote an `api … from "spec.json"` is made into, written out to start an extension from.
        Some("api") => match (pos.first().map(|s| s.as_str()), pos.get(1)) {
            (Some("expand"), Some(file)) => {
                match build::api_expand(&PathBuf::from(file), pos.get(2).map(|s| s.as_str())) {
                    Ok(text) => {
                        print!("{text}");
                        ExitCode::SUCCESS
                    }
                    Err(errs) => report(&errs, json),
                }
            }
            _ => {
                eprintln!("mote: `mote api expand app.mote [Name]` writes out the Mote each `api Name from \"spec.json\"` of the file is made into");
                ExitCode::from(2)
            }
        },
        Some("lsp") => lsp::serve(),
        Some("tree") => match std::fs::read_to_string(&entry) {
            Ok(src) => {
                let nodes = tree::of(&src);
                if json {
                    println!("{}", tree::json(&nodes));
                } else {
                    let mut out = String::new();
                    tree::text(&nodes, 0, &mut out);
                    print!("{out}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("mote: can't read {}: {e}", entry.display());
                ExitCode::from(2)
            }
        },
        Some("editor") => editor::run(&args[1..]),
        // `mote drive [--out file]`: the driver for a Mote page (tools/drive/mote-drive.mjs), written
        // out to use from a script of one's own.
        Some("drive") => match args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)) {
            Some(to) => match std::fs::write(to, DRIVE) {
                Ok(()) => {
                    let name = std::path::Path::new(to).file_name().and_then(|n| n.to_str()).unwrap_or(to);
                    println!("wrote {to}: import {{ launch }} from \"./{name}\"");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("mote drive: can't write {to}: {e}");
                    ExitCode::from(1)
                }
            },
            None => {
                print!("{DRIVE}");
                ExitCode::SUCCESS
            }
        },
        Some("card") => {
            print!("{}", include_str!("../../docs/card.md"));
            ExitCode::SUCCESS
        }
        _ => {
            print!("{HELP}");
            ExitCode::from(if args.is_empty() { 0 } else { 2 })
        }
    }
}

/// Copies every `.sqlite` of a snapshot's folder (and of the folders in it) over the one of
/// that name in `data`. The write-ahead log beside each (`-wal`, `-shm`) belongs to the
/// database that was there, and goes: left, it would be read into the one put back.
/// Then the stored files (`files/`): each the snapshot has that the data folder lacks, or
/// has at another size, is copied in (one it has that the snapshot does not is named by no
/// row now, and the back end's sweep takes it away). And `vapid.json`, the notification key.
/// Gives the names it put back.
pub fn restore(snapshot: &std::path::Path, data: &std::path::Path) -> Result<Vec<String>, String> {
    fn walk(dir: &std::path::Path, under: &str, out: &mut Vec<String>) -> std::io::Result<()> {
        let mut names: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
        names.sort_by_key(|e| e.file_name());
        for e in names {
            let name = format!("{under}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                // (The stored files are put back on their own, below.)
                if under.is_empty() && name == "files" {
                    continue;
                }
                walk(&e.path(), &format!("{name}/"), out)?;
            } else if name.ends_with(".sqlite") {
                out.push(name);
            }
        }
        Ok(())
    }
    let mut names = Vec::new();
    walk(snapshot, "", &mut names).map_err(|e| format!("can't read the snapshot {}: {e}", snapshot.display()))?;
    if names.is_empty() {
        return Err(format!(
            "{} holds no database: a snapshot is a folder of `.sqlite` files, named for when it was taken",
            snapshot.display()
        ));
    }
    for name in &names {
        let to = data.join(name);
        let put = || -> std::io::Result<()> {
            std::fs::create_dir_all(to.parent().unwrap_or(data))?;
            let part = data.join(format!("{name}.restoring"));
            std::fs::copy(snapshot.join(name), &part)?;
            for end in ["-wal", "-shm"] {
                match std::fs::remove_file(data.join(format!("{name}{end}"))) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
            std::fs::rename(&part, &to)
        };
        put().map_err(|e| format!("can't put {name} back into {}: {e}", data.display()))?;
    }
    let copy_in = |from: &std::path::Path, to: &std::path::Path| -> std::io::Result<()> {
        let part = to.with_file_name(format!("{}.restoring", to.file_name().unwrap_or_default().to_string_lossy()));
        std::fs::copy(from, &part)?;
        std::fs::rename(&part, to)
    };
    let held = snapshot.join("files");
    if held.is_dir() {
        let into = data.join("files");
        let mut put = 0;
        let mut each = || -> std::io::Result<()> {
            std::fs::create_dir_all(&into)?;
            for e in std::fs::read_dir(&held)? {
                let e = e?;
                if !e.file_type()?.is_file() {
                    continue;
                }
                let to = into.join(e.file_name());
                let same =
                    std::fs::metadata(&to).is_ok_and(|m| m.len() == e.metadata().map(|m| m.len()).unwrap_or(u64::MAX));
                if !same {
                    copy_in(&e.path(), &to)?;
                    put += 1;
                }
            }
            Ok(())
        };
        each().map_err(|e| format!("can't put the stored files back into {}: {e}", into.display()))?;
        names.push(format!("files/ ({put} put back)"));
    }
    let key = snapshot.join("vapid.json");
    if key.is_file() {
        copy_in(&key, &data.join("vapid.json"))
            .map_err(|e| format!("can't put vapid.json back into {}: {e}", data.display()))?;
        names.push("vapid.json".into());
    }
    Ok(names)
}

/// A program `--against` names: its entry, compiled here (nothing is written), or the
/// `api.json` its build wrote.
pub enum Other {
    Program(Box<build::Output>),
    Described(api::Json),
}

/// What holding a program against others gave (`mote check app.mote --against other`).
#[derive(Default)]
pub struct Held {
    /// Where it and another declare a model differently: the other, and the line.
    pub models: Vec<(String, String)>,
    /// Each other that declares models this one declares too, and which: what was compared.
    pub shared: Vec<(String, Vec<String>)>,
    /// Each `api.json` that lists models this one declares too: an `api.json` says a model's
    /// rows as a page is given them, not how they are kept, so these are not compared.
    pub unread: Vec<(String, Vec<String>)>,
    /// How many `extern server fn`s it declares, and a line for each that does not fit.
    pub declared: usize,
    pub externs: Vec<String>,
}

/// Holds a program against others, both ways at once: the models it and each other keep
/// (`model::against`: they may share a database, `MOTE_SQL`), and its `extern server fn`s
/// against the back ends that answer them (`api::against`: each call is looked for in all
/// of them). A side with nothing to compare says nothing. `a` is what to call the program.
pub fn hold(a: &str, ours: &build::Output, others: &[(String, Other)]) -> Held {
    let mut held = Held::default();
    let none = model::Schema::default();
    let schema = |o: &build::Output| o.models.as_ref().map(|m| m.schema.clone()).unwrap_or_else(|| none.clone());
    let read = |o: &build::Output| o.api.as_deref().and_then(|t| api::parse(t).ok()).unwrap_or(api::Json::Null);
    let mine = schema(ours);
    let mut theirs = Vec::new();
    for (b, other) in others {
        match other {
            Other::Program(o) => {
                let (wrong, both) = model::against(&mine, &schema(o), a, b);
                held.models.extend(wrong.into_iter().map(|w| (b.clone(), w)));
                if !both.is_empty() {
                    held.shared.push((b.clone(), both));
                }
                theirs.push(read(o));
            }
            Other::Described(api) => {
                let listed: Vec<&str> = api.get("models").arr().iter().map(|m| m.get("name").str()).collect();
                let both: Vec<String> = mine
                    .models
                    .iter()
                    .filter(|m| !m.local && listed.contains(&m.name.as_str()))
                    .map(|m| m.name.clone())
                    .collect();
                if !both.is_empty() {
                    held.unread.push((b.clone(), both));
                }
                theirs.push(api.clone());
            }
        }
    }
    let api = read(ours);
    held.declared = api.get("externs").arr().len();
    held.externs = api::against(&api, &theirs);
    held
}

/// `mote check app.mote --against other [--against another]`: what `hold` finds, said. A
/// line for each difference (exit 1); where what was compared fits, a line for each kind
/// saying what was (exit 0); and where there was nothing of either kind to compare, that (exit 2).
fn check_against(entry: &std::path::Path, others: &[PathBuf], json: bool) -> ExitCode {
    let mut errs = Vec::new();
    let ours = build::compile(entry, Mode::Single).map_err(|e| errs.extend(e)).ok();
    let mut all = Vec::new();
    for path in others {
        let other = if path.extension().is_some_and(|e| e == "json") {
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("mote: can't read {}: {e}", path.display());
                    return ExitCode::from(2);
                }
            };
            match api::parse(&text) {
                Ok(a) => Other::Described(a),
                Err(e) => {
                    eprintln!("mote: {} is not an api.json: {e}", path.display());
                    return ExitCode::from(2);
                }
            }
        } else {
            match build::compile(path, Mode::Single) {
                Ok(o) if o.api.is_none() => {
                    eprintln!("mote: {} has no back end", path.display());
                    return ExitCode::from(2);
                }
                Ok(o) => Other::Program(Box::new(o)),
                Err(e) => {
                    errs.extend(e);
                    continue;
                }
            }
        };
        all.push((path.display().to_string(), other));
    }
    let Some(ours) = ours.filter(|_| errs.is_empty()) else { return report(&errs, json) };
    let a = entry.display().to_string();
    let held = hold(&a, &ours, &all);
    let wrong = !held.models.is_empty() || !held.externs.is_empty();
    if json {
        let mut said: Vec<String> = Vec::new();
        for (b, line) in &held.models {
            said.push(format!(
                "{{\"kind\":\"model\",\"against\":{},\"message\":{}}}",
                diag::json_strict(b),
                diag::json_strict(line)
            ));
        }
        for line in &held.externs {
            said.push(format!("{{\"kind\":\"extern\",\"id\":\"H123\",\"message\":{}}}", diag::json_strict(line)));
        }
        println!("[{}]", said.join(","));
    } else {
        for (_, line) in &held.models {
            eprintln!("{line}");
        }
        for line in &held.externs {
            eprintln!("{a}: error[H123]: {line}");
        }
    }
    for (b, names) in &held.unread {
        eprintln!("mote: {b}: models are compared only against a program's entry, and both declare {}: give its `.mote` to have them compared", names.join(", "));
    }
    if held.declared == 0 && held.shared.is_empty() {
        let names: Vec<&str> = all.iter().map(|o| o.0.as_str()).collect();
        eprintln!(
            "mote: {a} declares no `extern server fn`, and no model that {} declares too: there is nothing to hold against {}",
            names.join(" or "),
            if names.len() == 1 { "it" } else { "them" }
        );
        return ExitCode::from(2);
    }
    if !json {
        for (b, both) in &held.shared {
            if !held.models.iter().any(|m| &m.0 == b) {
                let which = if all.len() == 1 { String::new() } else { format!("{b}: ") };
                println!("{which}both declare {}, and agree", both.join(", "));
            }
        }
        if held.declared > 0 && held.externs.is_empty() {
            let n = held.declared;
            println!(
                "{a}: {n} `extern server fn`{} fit{} what the other back end{}",
                if n == 1 { "" } else { "s" },
                if n == 1 { "s" } else { "" },
                if all.len() == 1 { " declares" } else { "s declare" }
            );
        }
    }
    if wrong {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// One GET of the back end just built, at `port`: the status and the body.
fn get_page(port: u16, path: &str) -> Result<(u16, Vec<u8>), String> {
    use std::io::{Read, Write};
    let mut line = std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let _ = line.set_read_timeout(Some(std::time::Duration::from_secs(20)));
    let ask = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    line.write_all(ask.as_bytes()).map_err(|e| e.to_string())?;
    let mut got = Vec::new();
    line.read_to_end(&mut got).map_err(|e| e.to_string())?;
    let end = got.windows(4).position(|w| w == b"\r\n\r\n").ok_or("an answer with no end to its headers")?;
    let head = String::from_utf8_lossy(&got[..end]).to_lowercase();
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut body = got[end + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        let mut whole = Vec::new();
        let mut rest = &body[..];
        while let Some(at) = rest.windows(2).position(|w| w == b"\r\n") {
            let size = usize::from_str_radix(String::from_utf8_lossy(&rest[..at]).trim(), 16).unwrap_or(0);
            if size == 0 || rest.len() < at + 2 + size {
                break;
            }
            whole.extend_from_slice(&rest[at + 2..at + 2 + size]);
            rest = &rest[(at + 4 + size).min(rest.len())..];
        }
        body = whole;
    }
    Ok((status, body))
}

/// Writes the pages of a build drawn (`Output::drawn`): the back end just built is run for a
/// moment at a port of its own, asked for each address, and what it sends is the file at that
/// address (`index.html`, `about/index.html`). The page as built is kept as `server/index.html`,
/// which the back end draws from when it is run. How many were written.
/// A page drawn where it was built, without the address it was drawn at. The back end that
/// draws it writes each page's whole address into what a shared link shows (`og:url`, the
/// canonical link, the picture's address): here that is this machine's, at a port taken for
/// the moment, which is no address of the site's and another one at every build. The tags of
/// the page's head that name it are left out. (A build that knows where the site will live
/// says so: `url=` on `app`, or MOTE_URL set as it is built, and then no tag names this one.)
fn unaddressed(page: Vec<u8>, port: u16) -> Vec<u8> {
    let Ok(text) = String::from_utf8(page.clone()) else { return page };
    let here = format!("http://127.0.0.1:{port}");
    let head_end = text.find("<style>").unwrap_or(0);
    if !text[..head_end].contains(&here) {
        return page;
    }
    let (head, rest) = text.split_at(head_end);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(open) = head[at..].find('<').map(|i| at + i) {
        let close = head[open..].find('>').map(|i| open + i + 1).unwrap_or(head.len());
        out.push_str(&head[at..open]);
        if !head[open..close].contains(&here) {
            out.push_str(&head[open..close]);
        }
        at = close;
    }
    out.push_str(&head[at..]);
    out.push_str(rest);
    out.into_bytes()
}

fn draw_pages(out: &std::path::Path, paths: &[String]) -> Result<usize, String> {
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .map_err(|e| format!("no port to draw at: {e}"))?;
    let data = std::env::temp_dir().join(format!("mote-draw-{}", std::process::id()));
    let mut back = std::process::Command::new("bun")
        .arg("server/main.js")
        .args(["--port", &port.to_string()])
        .current_dir(out)
        .env("MOTE_DATA", &data)
        .env("MOTE_LOG", "off")
        .env_remove("MOTE_AHEAD")
        .env_remove("MOTE_AHEAD_KEEP")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("they are drawn by Bun, and `bun` could not be started: {e}"))?;
    let done = (|| {
        let mut up = false;
        for _ in 0..100 {
            if matches!(get_page(port, "/healthz"), Ok((200, _))) {
                up = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if !up {
            return Err("the back end did not come up".to_string());
        }
        let mut pages = Vec::new();
        for path in paths {
            let (status, body) = get_page(port, path)?;
            // (One that was not drawn there goes as built: nothing is written for it.)
            if status == 200 && body.windows(18).any(|w| w == b"<div id=mote-ahead") {
                pages.push((path, unaddressed(body, port)));
            }
        }
        Ok(pages)
    })();
    let _ = back.kill();
    let _ = back.wait();
    let _ = std::fs::remove_dir_all(&data);
    let pages = done?;
    if pages.is_empty() {
        return Ok(0);
    }
    // (The page as built, for the back end to draw from; then the files.)
    std::fs::copy(out.join("index.html"), out.join("server").join("index.html")).map_err(|e| e.to_string())?;
    for (path, body) in &pages {
        let file = out.join(path.trim_start_matches('/')).join("index.html");
        std::fs::create_dir_all(file.parent().unwrap_or(out)).map_err(|e| e.to_string())?;
        std::fs::write(&file, body).map_err(|e| format!("can't write {}: {e}", file.display()))?;
        if ops::zips("index.html", body.len()) {
            let _ = std::fs::write(file.with_extension("html.gz"), flate::gzip(body, 9));
        }
    }
    Ok(pages.len())
}

/// `mote build app.mote --check dir`: the program is built apart (by this same compiler, into a
/// folder beside `dir` that is removed after), and every file of the two is held against the
/// other. Status 0 when `dir` is that build, byte for byte, with nothing more in it; 1 with a line
/// for each file that differs, is missing, or is there and is no file of the build.
fn check_build(entry: &std::path::Path, dir: &std::path::Path, single: bool, api: bool) -> ExitCode {
    fn walk(root: &std::path::Path, rel: &str, all: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(root.join(rel)) else { return };
        for e in rd.flatten() {
            let name = format!("{rel}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                walk(root, &format!("{name}/"), all);
            } else {
                all.push(name);
            }
        }
    }
    if !dir.is_dir() {
        eprintln!("mote: --check: {} is no folder", dir.display());
        return ExitCode::from(2);
    }
    let apart = dir.with_file_name(format!(
        ".mote-check-{}-{}",
        dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        std::process::id()
    ));
    let me = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mote"));
    let mut build = std::process::Command::new(me);
    build.arg("build").arg(entry).arg("--out").arg(&apart);
    if single {
        build.arg("--single");
    }
    if api {
        build.arg("--api");
    }
    let built = build.stdout(std::process::Stdio::null()).status();
    if !matches!(built, Ok(s) if s.success()) {
        let _ = std::fs::remove_dir_all(&apart);
        eprintln!("mote: --check: {} did not build", entry.display());
        return ExitCode::FAILURE;
    }
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    walk(&apart, "", &mut ours);
    walk(dir, "", &mut theirs);
    ours.sort();
    theirs.sort();
    let mut wrong = Vec::new();
    for name in &ours {
        match (std::fs::read(apart.join(name)), std::fs::read(dir.join(name))) {
            (Ok(a), Ok(b)) if a == b => {}
            (Ok(a), Ok(b)) => wrong.push(format!(
                "differs  {name}  (this build {}, there {})",
                &policy::hex(&policy::sha256(&a))[..16],
                &policy::hex(&policy::sha256(&b))[..16]
            )),
            _ => wrong.push(format!("missing  {name}")),
        }
    }
    for name in theirs.iter().filter(|n| !ours.contains(n)) {
        wrong.push(format!("extra    {name}  (no file of this build)"));
    }
    let hash = std::fs::read_to_string(apart.join(policy::BUILD_FILE)).map(|l| policy::build_hash(&l)).ok();
    let _ = std::fs::remove_dir_all(&apart);
    if wrong.is_empty() {
        println!(
            "{} is this build of {}, byte for byte: {} file(s){}",
            dir.display(),
            entry.display(),
            ours.len(),
            hash.map(|h| format!("; the build's hash: {h}")).unwrap_or_default()
        );
        return ExitCode::SUCCESS;
    }
    for line in &wrong {
        println!("{line}");
    }
    println!(
        "{} is not this build of {}: {} file(s) differ, are missing or are extra",
        dir.display(),
        entry.display(),
        wrong.len()
    );
    ExitCode::FAILURE
}

fn report(errs: &[diag::Diag], json: bool) -> ExitCode {
    if json {
        let all: Vec<String> = errs.iter().map(|d| d.json()).collect();
        println!("[{}]", all.join(","));
    } else {
        for d in errs {
            eprintln!("{}", d.shown(false));
        }
    }
    ExitCode::FAILURE
}
