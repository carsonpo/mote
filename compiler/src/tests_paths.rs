//! Path routes (`app … routes=paths`, runtime/page/routes.mote part RTP), `route.query`, and
//! `root unsaved=`: what the page is written with, and what is refused.
use crate::build::{compile, compile_str, Mode};

fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn says(src: &str) -> String {
    compile_str(src)
        .err()
        .unwrap_or_default()
        .iter()
        .map(|d| format!("{} {} {}", d.id, d.msg, d.fix.clone().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join("\n")
}

const ROUTES: &str = "column\n  link \"Notes\" href=\"/notes\"\n  link \"Home\" href=\"/\"\n  link \"Seven\" href=(`/notes/${7}`)\n  button \"Go\" press={go(\"/notes/3\")}\n  route \"/\"\n    text \"Home\"\n  route \"/notes\"\n    text \"Notes\"\n";

#[test]
fn routes_that_are_paths_are_links_from_the_root() {
    let h = ok(&format!("app \"X\" routes=paths\n{ROUTES}"));
    assert!(h.contains("<html lang=en data-routes=paths><meta charset=utf-8><base href=\"/\">"), "{h}");
    // (A link of the app is a path from the page's root: `<base>` makes it one at any depth.)
    assert!(h.contains("href=\\\"notes\\\"") && h.contains("href=\\\"./\\\""), "{h}");
    assert!(h.contains("RTPH(`/notes/${7}`)") && h.contains("RTPG(\"/notes/3\")"), "{h}");
    assert!(!h.contains("#/notes"), "{h}");
    let h = ok(&format!("app \"X\" routes=paths base=\"/shop/\"\n{ROUTES}"));
    assert!(h.contains("<base href=\"/shop/\">"), "{h}");
}

#[test]
fn an_app_that_says_nothing_is_as_it_was() {
    for src in [format!("app \"X\"\n{ROUTES}"), format!("app \"X\" routes=hash\n{ROUTES}")] {
        let h = ok(&src);
        assert!(h.contains("href=\\\"#/notes\\\"") && !h.contains("data-routes") && !h.contains("<base"), "{h}");
        assert!(!h.contains("RTP") && !h.contains("UNS"), "{h}");
    }
    // (Nor does `routes=paths` change a page with no route.)
    let h = ok("app \"X\" routes=paths\ntext \"hi\"\n");
    assert!(!h.contains("data-routes") && !h.contains("<base"), "{h}");
}

#[test]
fn a_static_build_has_the_page_as_its_404() {
    let dir = std::env::temp_dir().join(format!("mote-paths-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.mote"), format!("app \"X\" routes=paths\n{ROUTES}")).unwrap();
    let o = compile(&dir.join("app.mote"), Mode::Pwa).unwrap_or_else(|_| panic!("built"));
    let page = o.files.iter().find(|f| f.0 == "404.html").map(|f| f.1.clone()).unwrap();
    assert_eq!(page, o.html.as_bytes());
    // (Not kept by the service worker: it is the page under another name.)
    let sw = &o.files.iter().find(|f| f.0 == "sw.js").unwrap().1;
    assert!(!String::from_utf8_lossy(sw).contains("404.html"));
    std::fs::write(dir.join("app.mote"), format!("app \"X\"\n{ROUTES}")).unwrap();
    let o = compile(&dir.join("app.mote"), Mode::Pwa).unwrap_or_else(|_| panic!("built"));
    assert!(o.files.iter().all(|f| f.0 != "404.html"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_is_wrong_with_routes_and_base_is_said() {
    let s = says(&format!("app \"X\" routes=path\n{ROUTES}"));
    assert!(s.contains("H247") && s.contains("`paths` (`/notes/3`) or `hash`"), "{s}");
    let s = says(&format!("app \"X\" routes=paths base=\"shop\"\n{ROUTES}"));
    assert!(s.contains("H247") && s.contains("with a `/` at each end"), "{s}");
    let s = says(&format!("app \"X\" base=\"/shop/\"\n{ROUTES}"));
    assert!(s.contains("H247") && s.contains("routes=paths base="), "{s}");
}

#[test]
fn the_query_is_read_and_written() {
    let h = ok("state q = \"\"\ntext (route.query(\"q\") ?? \"\")\nbutton \"x\" press={route.setQuery({q: \"oak\", page: none})}\n");
    assert!(h.contains("RTQ(\"q\")") && h.contains("RTQS({"), "{h}");
    let s = says("text (route.query(1) ?? \"\")\n");
    assert!(s.contains("H067") && s.contains("the name of a value of the query"), "{s}");
    let s = says("button \"x\" press={route.setQuery(\"q=oak\")}\n");
    assert!(s.contains("H064") && s.contains("takes a record"), "{s}");
    let s = says("server fn f(): string = route.query(\"q\") ?? \"\"\ntext \"x\"\n");
    assert!(s.contains("H092"), "{s}");
}

#[test]
fn unsaved_work_is_asked_about() {
    let h = ok("state draft = \"\"\nstate saved = \"\"\nroot unsaved=(draft != saved)\ncolumn\n  input value=draft\n  button \"Go\" press={go(\"/x\")}\n  route \"/x\"\n    text \"x\"\n");
    assert!(h.contains("UNS(") && h.contains("GO(\"/x\")"), "{h}");
    let s = says("root unsaved=3\ntext \"x\"\n");
    assert!(s.contains("H253") && s.contains("a bool, or the words to ask with"), "{s}");
}

#[test]
fn what_stands_after_the_hash_is_read_set_and_taken() {
    let h = ok("app \"X\" routes=paths\nstate key = \"\"\ntask\n  key = route.takeFragment()\ntext route.fragment\nbutton \"x\" press={route.setFragment(\"plans\")}\n");
    assert!(h.contains("RTT()") && h.contains("RTF.v") && h.contains("RTFS(\"plans\")"), "{h}");
    // The script that takes it is the page's first, before its `<base>` and every other script.
    let first = h.find("<script").unwrap_or(0);
    assert!(
        h[first..].starts_with(crate::build::TAKE_FRAGMENT) && h.find("<meta charset=utf-8>").unwrap() < first,
        "{h}"
    );
    // A page that only reads or sets it has no such script.
    let h = ok("app \"X\" routes=paths\ntext route.fragment\n");
    assert!(!h.contains("MOTEF") && h.contains("RTF.v"), "{h}");
    // Where routes are after `#`, there is no fragment beside the route.
    for use_ in [
        "text route.fragment\n",
        "button \"x\" press={route.setFragment(\"a\")}\n",
        "state k = route.takeFragment()\ntext k\n",
    ] {
        let s = says(use_);
        assert!(s.contains("H355") && s.contains("routes are after `#`") && s.contains("routes=paths"), "{s}");
        let s = says(&format!("app \"X\" routes=hash\n{use_}"));
        assert!(s.contains("H355"), "{s}");
    }
    // (A value of the program's own called `route` is that value.)
    ok("state route = {fragment: \"x\"}\ntext route.fragment\n");
    let s = says("app \"X\" routes=paths\nbutton \"x\" press={route.setFragment(3)}\n");
    assert!(s.contains("H067") && s.contains("the text to stand after `#`"), "{s}");
    let s = says("app \"X\" routes=paths\nstate k = route.takeFragment(1)\ntext k\n");
    assert!(s.contains("H064") && s.contains("takes nothing"), "{s}");
    let s = says("app \"X\" routes=paths\nserver fn f(): string = route.fragment\nserver fn g(): string = route.takeFragment()\ntext \"x\"\n");
    assert!(s.matches("H092").count() == 2 && s.contains("never reaches a back end"), "{s}");
}
