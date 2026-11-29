//! The batteries as files of a build (build.rs, `Carry`; runtime/page/lazy.mote): what a page of
//! `mote build` names and what it holds, what `--single` holds, and where `re`'s engine is waited
//! for (lazy.rs).
use crate::build::{batteries, battery_at, compile, Mode, Output};

const PAGE: &str = "app \"X\"\nstate n = 0\nstate packed = \"\"\naction pack\n  packed = `${zip.gzip(bytes(\"aa\"))?.length}`\ncolumn\n  button `${n}` press={n += 1}\n  button \"Pack\" press=pack\n  route \"/doc\"\n    Markdown text=\"# A [link](https://example.com)\"\n";

fn built(name: &str, src: &str, mode: Mode) -> Output {
    let dir = std::env::temp_dir().join(format!("mote-batteries-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.mote"), src).unwrap();
    let o = compile(&dir.join("app.mote"), mode);
    let _ = std::fs::remove_dir_all(&dir);
    match o {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn path(name: &str) -> &'static str {
    &batteries().iter().find(|b| b.name == name).unwrap().path
}

#[test]
fn every_battery_is_a_file_with_its_hash_in_its_name() {
    let all = batteries();
    for b in all {
        let (stem, ext) = if b.name == "sqlite.js" { ("sqlite", "js") } else { (b.name, "wasm") };
        let hash = b.path.strip_prefix(&format!("assets/{stem}.")).and_then(|r| r.strip_suffix(&format!(".{ext}")));
        assert!(hash.is_some_and(|h| h.len() == 8 && h.bytes().all(|c| c.is_ascii_hexdigit())), "{}", b.path);
        assert_eq!(battery_at(&b.path), Some(&*b.bytes));
        if ext == "wasm" {
            assert!(b.bytes.starts_with(b"\0asm"), "{}", b.name);
        }
        // (A path has a `.` in it, and base64 never has: the runtime tells them apart by that.)
        assert!(b.path.contains('.'));
    }
    let mut paths: Vec<&String> = all.iter().map(|b| &b.path).collect();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), all.len());
    assert_eq!(battery_at("assets/zip.00000000.wasm"), None);
}

#[test]
fn a_build_writes_the_batteries_beside_the_page_and_the_page_names_them() {
    let o = built("pwa", PAGE, Mode::Pwa);
    for name in ["zip", "syntax", "re"] {
        let b = batteries().iter().find(|b| b.name == name).unwrap();
        assert!(o.html.contains(&format!("\"{}\"", b.path)), "{name}");
        assert_eq!(o.files.iter().find(|f| f.0 == b.path).map(|f| f.1.as_slice()), Some(&*b.bytes), "{name}");
    }
    // (Only the ones the program can use.)
    assert!(o.files.iter().all(|f| !f.0.starts_with("assets/img.") && !f.0.starts_with("assets/pdf.")));
    // The page holds none of them: it is its own script, and far under one battery's size.
    assert!(o.html.len() < 100_000, "{}", o.html.len());
    assert!(o.html.contains("WXL") || o.html.contains("wka=BLS"), "the page answers its workers");
    assert!(!o.html.contains("INF("), "nothing is inflated on the page");
    // An installed app has them with the server gone: the service worker stores each.
    let sw = String::from_utf8_lossy(&o.files.iter().find(|f| f.0 == "sw.js").unwrap().1).into_owned();
    for name in ["zip", "syntax", "re"] {
        assert!(sw.contains(&format!("\"./{}\"", path(name))), "{name}: {sw}");
    }
    // `mote dev` names the same files, and writes none (it answers them itself: dev.rs).
    let d = built("dev", PAGE, Mode::Dev);
    assert!(d.html.contains(path("syntax")) && d.html.len() < 200_000);
}

#[test]
fn a_page_that_is_one_file_holds_them_all() {
    let o = built("single", PAGE, Mode::Single);
    assert!(o.files.iter().all(|f| !f.0.ends_with(".wasm")));
    assert!(!o.html.contains("assets/") && !o.html.contains("REQ") && !o.html.contains("REP()"));
    assert!(o.html.contains("const REW=\"") && o.html.contains("ZPW:\"") && o.html.contains("SYW:\""));
    assert!(o.html.contains("INF("), "`re` is inflated where it is first run");
    assert!(o.html.len() > 200_000, "{}", o.html.len());
}

#[test]
fn a_component_that_runs_a_pattern_is_drawn_when_the_engine_is_here() {
    // Markdown's links are (the kit's own components), and the Markdown asks for the engine as it is drawn.
    let o = built("gate", PAGE, Mode::Pwa);
    assert!(o.html.contains(",REQ,") && o.html.contains("REP();"), "gated, and asked for early");
    assert!(!o.html.contains("await REP()") && !o.html.contains("rel=preload"), "the page does not wait");
    // A component of the program's own.
    let src = "app \"X\"\ncomponent Year(t: string)\n  derive y = re.find(t, r\"\\d+\")?.text ?? \"\"\n  text y\ncolumn\n  route \"/y\"\n    Year t=\"in 2026\"\n";
    let o = built("own", src, Mode::Pwa);
    assert!(o.html.contains(",REQ,") && !o.html.contains("await REP()"), "{}", o.html.len());
    assert!(o.html.contains(&format!("const REW=\"{}\"", path("re"))));
}

#[test]
fn a_page_whose_own_lines_run_a_pattern_waits_for_the_engine_before_it_starts() {
    let src = "app \"X\"\nstate s = \"a1\"\nderive ok = re.test(s, r\"\\d\")\ntext `${ok}`\n";
    let o = built("start", src, Mode::Pwa);
    assert!(o.html.contains("await REP();"), "the start waits");
    assert!(
        o.html.contains(&format!("<link rel=preload as=fetch crossorigin href=\"{}\">", path("re"))),
        "and the head asks"
    );
    assert!(o.files.iter().any(|f| f.0 == path("re")));
    // (One file: nothing to wait for.)
    let o = built("start-single", src, Mode::Single);
    assert!(!o.html.contains("await REP()") && !o.html.contains("rel=preload") && o.html.contains("const REW=\""));
}

#[test]
fn only_the_back_end_running_patterns_leaves_the_page_without_the_engine() {
    let src = "app \"X\"\nstate s = \"\"\nserver fn clean(t: string): string requires anyone\n  return re.replace(t, r\"\\s+\", \" \")\naction go\n  s = clean(\"a  b\")?\nbutton \"go\" press=go\ntext s\n";
    let o = built("back", src, Mode::Pwa);
    assert!(!o.html.contains("REW") && o.files.iter().all(|f| !f.0.starts_with("assets/re.")));
    // (The back end carries its own, as it did.)
    assert!(o.server.unwrap().0.contains("const REW=\""));
}

mod lazy {
    use crate::lazy::{re, Lazy};
    use crate::parse::Parser;
    use std::collections::HashSet;

    fn of(src: &str) -> Lazy {
        let mut p = Parser::new(src);
        let body = p.body();
        assert!(p.errs.is_empty(), "{}", p.errs.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n"));
        re(&body, &HashSet::new())
    }

    fn names(s: &HashSet<String>) -> Vec<&str> {
        let mut v: Vec<&str> = s.iter().map(|n| n.as_str()).collect();
        v.sort();
        v
    }

    const YEAR: &str = "component Year(t: string)\n  text (re.find(t, r\"\\d+\")?.text ?? \"\")\n";

    #[test]
    fn a_component_is_gated_where_its_own_code_runs_a_pattern() {
        let l = of(&format!("{YEAR}column\n  if true\n    Year t=\"a\"\n"));
        assert!(!l.start);
        assert_eq!(names(&l.gate), ["Year"]);
        assert!(l.warm.is_empty());
    }

    #[test]
    fn by_a_fn_it_calls_however_far() {
        let src = "fn has(t: string): bool = re.test(t, r\"\\d\")\nfn ok(t: string): bool = has(t)\ncomponent A(t: string)\n  text `${ok(t)}`\ncomponent B\n  text \"b\"\ncolumn\n  route \"/a\"\n    A t=\"1\"\n  B\n";
        let l = of(src);
        assert!(!l.start);
        assert_eq!(names(&l.gate), ["A"]);
    }

    #[test]
    fn in_a_handler_and_in_a_fn_of_its_own() {
        let l = of("state hit = false\ncomponent A\n  button \"x\" press={hit = re.test(\"a\", \"a\")}\ncolumn\n  for i in [1]\n    A\n");
        assert_eq!(names(&l.gate), ["A"]);
        let l = of("component A(u: string)\n  main fn safe(u: string): bool = re.test(u, \"^https:\")\n  if safe(u)\n    text u\ncolumn\n  route \"/a\"\n    A u=\"x\"\n");
        assert_eq!(names(&l.gate), ["A"]);
        assert!(!l.start);
    }

    #[test]
    fn what_draws_it_asks_for_the_engine_early() {
        let l = of(&format!("{YEAR}component Page\n  if true\n    Year t=\"a\"\ncomponent Shell\n  Page\ncolumn\n  route \"/p\"\n    Shell\n"));
        assert!(!l.start);
        assert_eq!(names(&l.gate), ["Year"]);
        assert_eq!(names(&l.warm), ["Page", "Shell"]);
    }

    #[test]
    fn the_page_waits_where_its_own_lines_run_one() {
        // A derive, a state, a resource; the markup outside every component; a task; a model's check.
        for src in [
            "state s = \"\"\nderive ok = re.test(s, \"a\")\ntext `${ok}`\n",
            "state s = re.replace(\"a\", \"a\", \"b\")\ntext s\n",
            "state s = \"\"\ncolumn\n  route \"/x\"\n    text re.replace(s, \"a\", \"b\")\n",
            "state s = \"\"\ntask\n  s = re.escape(\"a.b\")\ntext s\n",
            "fn has(t: string): bool = re.test(t, \"a\")\nstate s = \"\"\ncolumn\n  if has(s)\n    text s\n",
            "local model Note\n  text: string\n  check re.test(text, \"a\") else \"no\"\ntext \"x\"\n",
        ] {
            let l = of(src);
            assert!(l.start, "{src}");
            assert!(l.gate.is_empty() && l.warm.is_empty(), "{src}");
        }
    }

    #[test]
    fn and_where_a_component_that_does_is_always_drawn() {
        let l = of(&format!("{YEAR}column\n  Year t=\"a\"\n"));
        assert!(l.start);
        // (Through a component that always draws it; not through one that may not.)
        let l = of(&format!("{YEAR}component Shell\n  Year t=\"a\"\ncolumn\n  Shell\n"));
        assert!(l.start);
        let l = of(&format!("{YEAR}component Shell\n  route \"/y\"\n    Year t=\"a\"\ncolumn\n  Shell\n"));
        assert!(!l.start);
        assert_eq!((names(&l.gate), names(&l.warm)), (vec!["Year"], vec!["Shell"]));
    }

    #[test]
    fn and_where_a_fn_that_does_is_one_nothing_is_seen_to_call() {
        let l = of("fn has(t: string): bool = re.test(t, \"a\")\ntext \"x\"\n");
        assert!(l.start);
        // (A fn only the back end reaches is not the page's.)
        let mut p = Parser::new("fn has(t: string): bool = re.test(t, \"a\")\ntext \"x\"\n");
        let body = p.body();
        let l = re(&body, &HashSet::from(["has".to_string()]));
        assert!(!l.start && l.gate.is_empty());
    }

    #[test]
    fn a_program_with_no_pattern_waits_for_nothing() {
        let l = of("component A\n  text \"a\"\ncolumn\n  A\n");
        assert!(!l.start && l.gate.is_empty() && l.warm.is_empty());
    }
}
