//! A back end's edges: what one with no page answers at an address nothing names, `err?` under
//! `else err => …`, and `body=` on a route or a fn. (What each does when it runs, on SQLite and
//! Postgres and in a page: tests/all.sh real_back_edges.)

use crate::build::compile_str;

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// The back end's JavaScript of a program.
fn server(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.server.map(|s| s.0).unwrap_or_default(),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

const ROUTE: &str = "server route GET \"/v1/x\"(req)\n  return {text: \"x\"}\n";

#[test]
fn a_back_end_with_no_page_answers_404_where_nothing_is() {
    // No markup and no code of the page's: the page's answer for an address with no file is not there.
    let none = server(ROUTE);
    assert!(none.contains("return new Response(\"not found\",{status:404});if(!"), "{none}");
    // With a page, it is as it was: the page.
    let page = server(&format!("{ROUTE}text \"Hello\"\n"));
    assert!(!page.contains("return new Response(\"not found\",{status:404});if(!"), "{page}");
    // (No switch is left in either.)
    assert!(!none.contains('\u{1}') && !page.contains('\u{1}'));
}

#[test]
fn a_failure_is_passed_on_as_it_came() {
    let src = "model T\n  name: string unique\n\nfn f(name: string): string\n  T.add({name})?\n  return \"\"\n\nserver fn g(name: string): string requires anyone\n  return f(name) else err => (err.kind == \"taken\" ? err? : \"other\")\n";
    let s = server(src);
    assert!(s.contains("throw $err$f"), "{s}");
    // Outside an `else`'s handler, `?` after a name that cannot fail is refused as before.
    let no = said("server fn g(name: string): string requires anyone\n  let s = name\n  return s?\n");
    assert!(no.contains("H080"), "{no}");
}

#[test]
fn a_route_or_a_fn_says_how_much_it_may_be_sent() {
    let s = server("server route POST \"/in\"(req) body=4096\n  return {text: \"ok\"}\n\nserver fn note(s: string): number requires anyone body=64\n  return s.length\n");
    assert!(s.contains("BCAPS({\"POST /in\":4096,\"note\":64})"), "{s}");
    assert!(s.contains("BCAP(") && !s.contains('\u{1}'), "{s}");
    // After `cors=` too.
    let s = server("server route PUT \"/in\"(req) cors=\"*\" body=10\n  return {text: \"ok\"}\n");
    assert!(s.contains("BCAPS({\"PUT /in\":10})"), "{s}");
    // None says it: none of it is there.
    let s = server(ROUTE);
    assert!(!s.contains("BCAP"), "{s}");
    // What it cannot be.
    for (src, words) in [
        ("server route POST \"/in\"(req) body=0\n  return {}\n", "a whole number, written out"),
        ("server route POST \"/in\"(req) body=1.5\n  return {}\n", "a whole number, written out"),
        ("server route POST \"/in\"(req) body=\"big\"\n  return {}\n", "a whole number, written out"),
        ("server route GET \"/in\"(req) body=10\n  return {}\n", "a GET is sent no body"),
        (
            "fn f(): number body=10\n  return 1\naction go\n  log(f())\nbutton \"go\" press=go\n",
            "is for a `server route` or a `server fn`",
        ),
    ] {
        let got = said(src);
        assert!(got.contains("H480") && got.contains(words), "{src}: {got}");
    }
}
