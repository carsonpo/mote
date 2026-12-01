//! `search` (the battery, segments, searchers): what is typed, refused and written out. (What
//! a search finds, in a page, a worker and on the back end, is recorded by `real_search` and
//! `real_search_grows`.)

use crate::build::compile_str;

fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

#[test]
fn segments_searchers_and_hits_are_typed() {
    let h = ok(r#"state s: searcher? = none
state words = 0
state out = ""
action go
  let a = search.index([{id: "a", fields: {subject: "oak", body: "door"}}])?
  let b = search.merge([a, search.index([{id: "b", text: "maple"}])?], {removed: ["x"]})?
  let open = search.open([a, b])?
  search.add(open, a)?
  search.remove(open, ["a"])?
  let hits = search.find(open, "oak \"a door\" ma* subject:oak", {limit: 3, prefix: true, all: false, weights: {subject: 2}})?
  words = hits[0].matches[0].words.length + search.count([a, b])?
  out = search.marks("oak door", "oak", {field: "subject"})?.map(m => `${m.from}-${m.to}`).join(",")
  search.close(open)?
  s = open
button "Go" press=go
"#);
    // A page's searcher calls go through `SK`, which is shipped with the pool and the battery.
    assert!(h.contains("SK([3,"), "{h}");
    assert!(h.contains("let SK="), "{h}");
    assert!(h.contains("SEW:"), "{h}");
}

#[test]
fn what_search_has_and_how_it_is_called() {
    let e = said("action go\n  search.nothing(1)?\nbutton \"Go\" press=go\n");
    assert!(
        e.contains("H063") && e.contains("search has index, find, merge, open, add, remove, close, marks, count"),
        "{e}"
    );
    let e = said("action go\n  search.add(search.open([])?)?\nbutton \"Go\" press=go\n");
    assert!(e.contains("H064") && e.contains("search.add(searcher, segment)"), "{e}");
    let e = said("action go\n  search.marks(1, \"x\")?\nbutton \"Go\" press=go\n");
    assert!(e.contains("H067") || e.contains("string"), "{e}");
}

#[test]
fn an_off_fn_may_search_in_its_worker() {
    let h = ok(r#"state n = 0
off fn count(segments: bytes[], q: string): number
  let s = search.open(segments)?
  let hits = search.find(s, q)?
  search.close(s)?
  return hits.length
action go
  n = count([search.index([{id: "a", text: "oak"}])?], "oak")?
button "Go" press=go
"#);
    // In the worker the battery is called where it is: its own `SK`.
    assert!(h.contains(r#"SK:{toString:()=>"a=>SE(...a)"}"#), "{h}");
    // A page that searches only on the page sends no `SK` to its workers.
    let h = ok("state n = 0\naction go\n  n = search.find(search.index([{id: \"a\", text: \"oak\"}])?, \"oak\")?.length\nbutton \"Go\" press=go\n");
    assert!(!h.contains(r#"SK:{toString"#), "{h}");
}
