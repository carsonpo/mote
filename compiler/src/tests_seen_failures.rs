//! Failures you can see and contain: source maps that name `.mote` lines (`srcmap.rs`), and
//! `try` in markup.

use crate::build::compile_str;
use crate::srcmap::{decode, find, place};

/// The page, the back end, and their source maps.
fn built(src: &str) -> (String, String, String, String) {
    match compile_str(src) {
        Ok(o) => (
            o.html,
            o.server.map(|s| s.0).unwrap_or_default(),
            o.page_map.unwrap_or_default(),
            o.server_map.unwrap_or_default(),
        ),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// Where the map says the text `what` (its first place in `text`) came from: the source, and
/// its line and column as a person counts them (from 1); with the name, for a runtime part.
fn from(text: &str, map: &str, what: &str) -> (String, u32, u32, Option<String>) {
    let at = text.find(what).unwrap_or_else(|| panic!("no `{what}` in {text}"));
    let (line, col) = place(text, at);
    let segs = decode(map);
    let s = find(&segs, line, col).unwrap_or_else(|| panic!("nothing maps {line}:{col} (`{what}`)"));
    (s.2.clone(), s.3 + 1, s.4 + 1, s.5.clone())
}

#[test]
fn a_statement_of_a_server_fn_and_of_a_fn_it_calls_maps_to_its_line() {
    let src = "server fn place(n: number): number\n  let x = double(n)\n  if x > 10\n    log.info(\"big\")\n  return x + 1\n\nfn double(n: number): number\n  return n * 2\n\naction go\n  place(1)?\nbutton \"go\" press=go\n";
    let (html, server, _, map) = built(src);
    // Nothing of the marks is left in what ships.
    assert!(!server.contains('\u{E000}') && !html.contains('\u{E000}'));
    assert_eq!(from(&server, &map, "let $x="), ("page.mote".into(), 2, 3, None));
    assert_eq!(from(&server, &map, "LOG(\"info\",\"big\")"), ("page.mote".into(), 4, 5, None));
    assert_eq!(from(&server, &map, "return ($x+1)"), ("page.mote".into(), 5, 10, None));
    // A plain fn the back end reaches: its own line.
    assert_eq!(from(&server, &map, "return ($n*2)"), ("page.mote".into(), 8, 10, None));
    assert!(map.starts_with("{\"version\":3,\"file\":\"main.js\""), "{map}");
}

#[test]
fn a_components_handler_and_the_pages_markup_map_where_they_stand_in_the_document() {
    let src = "state count = 0\n\ncomponent Counter(label: string)\n  button label press={count += 1}\n\ncolumn\n  Counter label=\"add\"\n  text `${count}`\n";
    let (html, _, map, _) = built(src);
    assert!(map.starts_with("{\"version\":3,\"file\":\"index.html\""), "{map}");
    // In the page's HTML, as a browser counts the script's places (the script inside the document).
    assert_eq!(from(&html, &map, "$count.v+=1").0, "page.mote");
    assert_eq!(from(&html, &map, "$count.v+=1").1, 4);
    assert_eq!(from(&html, &map, "const $count=S(0)").1, 1);
    assert_eq!(from(&html, &map, "function $Counter(").1, 3);
}

#[test]
fn a_part_of_the_runtime_maps_to_its_own_file_by_name() {
    let src = "server fn f(): number\n  return 1\naction go\n  f()?\nbutton \"go\" press=go\n";
    let (html, server, page_map, map) = built(src);
    let (file, line, _, name) = from(&server, &map, "let CID=");
    assert_eq!((file.as_str(), name.as_deref()), ("mote:runtime/server/log.mote", Some("CID")));
    assert!(line > 1);
    // The page's: the reactive core is `page/core.mote`.
    let (file, _, _, name) = from(&html, &page_map, "let fl=");
    assert_eq!((file.as_str(), name.as_deref()), ("mote:runtime/page/core.mote", Some("core")));
}

#[test]
fn a_page_with_nothing_that_changes_has_no_map_and_one_without_a_back_end_has_no_server_map() {
    let o = compile_str("text \"hello\"\n").unwrap();
    assert!(o.page_map.is_none() && o.server_map.is_none());
    let o = compile_str("state n = 0\nbutton \"+\" press={n += 1}\n").unwrap();
    assert!(o.page_map.is_some() && o.server_map.is_none());
}

/// What is said of a source that is refused: each message with its fix.
fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_back_end_folds_its_stacks_through_the_map_and_a_page_with_on_failure_tells_it_its_faults() {
    let src = "server fn f(): number\n  return 1\naction go\n  f()?\non failure(e)\n  log.info(e.at ?? \"\")\nbutton \"go\" press=go\n";
    let (html, server, _, _) = built(src);
    // Every fault of the back end's goes through the map (part STK, which the log needs).
    assert!(server.contains("STKS=") && server.contains("=STKS("), "{server}");
    // The page tells its back end, at a door of the runtime's own for the page (entry[6] == 3).
    assert!(html.contains("FRS=") && html.contains("/rpc/mote.fault"), "{html}");
    assert!(server.contains("...PFD()"), "{server}");
    assert!(server.contains("{\"mote.fault\":[pfd,[\"j\"],[\"report\"],undefined,undefined,undefined,3]}"), "{server}");
    // Not without `on failure`, nor with `faults=off`, nor in a page with no back end.
    let (html, server, _, _) = built("server fn f(): number\n  return 1\naction go\n  f()?\nbutton \"go\" press=go\n");
    assert!(!html.contains("FRS=") && !server.contains("PFD"));
    let (html, server, _, _) = built(&format!("app \"A\" faults=off\n{src}"));
    assert!(!html.contains("FRS=") && !server.contains("PFD") && html.contains("FHT="));
    let (html, _, _, _) =
        built("action go\n  log.info(\"x\")\non failure(e)\n  log.info(e.words)\nbutton \"go\" press=go\n");
    assert!(!html.contains("FRS=") && html.contains("FHT="));
    assert!(said("app \"A\" faults=maybe\ntext \"x\"\n").contains("H126]: `faults=` says whether"));
    // `f.at` is a text or none, on both sides.
    assert!(said("on failure(e)\n  let n: number = e.at\nbutton \"x\" press={}\n").contains("error["));
    let (_, server, _, _) = built("server on failure(f)\n  log.info(f.at ?? \"somewhere\")\nserver fn f(): number\n  return 1\naction go\n  f()?\nbutton \"go\" press=go\n");
    assert!(server.contains("LOGH("), "{server}");
}

#[test]
fn try_builds_what_is_under_it_in_a_guard_and_the_else_is_a_fn_of_the_failure_and_again() {
    let src = "state n = 1\nderive d = 10 / n\ntry\n  text `${d}`\nelse err\n  text `${err.kind}: ${err}`\n  button \"again\" press=again\n";
    let (html, _, _, _) = built(src);
    assert!(html.contains("TRY(f,()=>{const f=F();"), "{html}");
    assert!(html.contains("(x,$again)=>{const $err=ER(x),$err$f=x;const f=F();"), "{html}");
    assert!(html.contains("FK($err$f).kind") && html.contains("${$err}") && html.contains("$again();"), "{html}");
    // A program with a `try` keeps a derive's failure for whatever reads it.
    assert!(html.contains("const $d=DT(()=>") && html.contains("let DT=") && !html.contains("const $d=D("), "{html}");
    // With no `else`, and with no name for the failure.
    let (html, _, _, _) = built("state n = 1\ntry\n  text `${n}`\ntext \"after\"\n");
    assert!(html.contains("return f},0,0);"), "{html}");
    let (html, _, _, _) = built("state n = 1\ntry\n  text `${n}`\nelse\n  text \"no\"\n");
    assert!(html.contains("(x,$again)=>{const f=F();"), "{html}");
    // A resource or a `live` value with no `else` throws its failure where a `try` reads it.
    let (html, _, _, _) = built("server fn f(): number\n  return 1\nserver live fn g(): number\n  return 2\nresource r: number = f()\nresource s: number = f() else 0\nlive l: number = g()\ntry\n  text `${r} ${s} ${l}`\n");
    assert!(html.contains("const $r=TRV(RC(") && html.contains("const $s=RC("), "{html}");
    assert!(html.contains("const $l=TRV(LV(()=>[\"g\"],0),\"g\")"), "{html}");
}

#[test]
fn a_program_with_no_try_is_written_as_it_was() {
    let (html, _, _, _) = built("state n = 1\nderive d = 10 / n\ntext `${d}`\n");
    assert!(html.contains("const $d=D(()=>") && !html.contains("DT") && !html.contains("TRY"), "{html}");
}

#[test]
fn try_and_else_and_again_where_they_cannot_be() {
    let no = said("state n = 1\ntry\ntext \"x\"\n");
    assert!(no.contains("H170]: `try` guards nothing"), "{no}");
    let no = said("state n = 1\nfor x in [1]\n  text \"x\"\nelse\n  text \"y\"\n");
    assert!(no.contains("H170]: this `else` follows no `if` or `try`"), "{no}");
    let no = said("state n = 1\nbutton \"again\" press=again\n");
    assert!(no.contains("H171]: `again` rebuilds what is under a `try`"), "{no}");
    // Not under the `try` itself either: only in its `else`.
    let no = said("state n = 1\ntry\n  button \"again\" press=again\nelse\n  text \"no\"\n");
    assert!(no.contains("H171]"), "{no}");
    // `err` is the failure's words, with its fields: one that is not there is refused.
    let no = said("state n = 1\ntry\n  text \"x\"\nelse err\n  text err.status\n");
    assert!(no.contains("error["), "{no}");
    // A program with a state named `try` still has it: `try` alone on its line is the word.
    let (html, _, _, _) = built("state try = 1\ntext `${try}`\n");
    assert!(html.contains("$try"), "{html}");
}

#[test]
fn a_try_maps_its_parts_to_their_lines() {
    let src = "state n = 1\ntry\n  text `${n}`\nelse err\n  text err.words\n";
    let (html, _, map, _) = built(src);
    assert_eq!(from(&html, &map, "TRY(f,").1, 2);
    assert_eq!(from(&html, &map, "const $err=ER(x)").0, "page.mote");
}

#[test]
fn check_perf_says_what_the_back_end_asks_its_database_in_a_loop_and_live_fns_that_read_me() {
    let src = "model Order\n  total: number\n  owner: string\n\nserver fn sums(ids: string[]): number\n  let n = 0\n  for id in ids\n    let o = Order.get(id)?\n    n += o?.total ?? 0\n  while n > 100\n    n -= Order.count({owner: \"x\"})?\n  return n\n\nserver fn once(): number\n  return Order.count()?\n\nfn each(xs: string[]): number\n  let d = sql.open(\"x\")?\n  for x in xs\n    sql.run(d, \"select 1\")?\n  return 0\n\nserver fn deeper(): number\n  return each([\"a\"])?\n\nserver live fn mine(): number\n  let who = auth.me()?\n  return Order.count({owner: who?.id ?? \"\"})?\n\naction go\n  sums([])?\n  deeper()?\nlive m: number = mine() else 0\nbutton \"go\" press=go\ntext `${m}`\n";
    let o =
        compile_str(src).unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
    let said: Vec<String> = o.notes.iter().map(|d| format!("{} {}:{} {}", d.id, d.line, d.col, d.msg)).collect();
    assert!(said.contains(&"P003 8:13 `Order.get(…)` in a loop, in `sums`: one query a turn".to_string()), "{said:?}");
    assert!(said.iter().any(|s| s.starts_with("P003 11:") && s.contains("Order.count")), "{said:?}");
    assert!(
        said.iter().any(|s| s.starts_with("P003 20:") && s.contains("`sql.run(…)` in a loop, in `each`")),
        "{said:?}"
    );
    assert!(!said.iter().any(|s| s.contains("in `once`")), "{said:?}");
    assert!(
        said.contains(&"P004 26:13 `server live fn mine` reads who is asking (`me`, `auth.me()`)".to_string()),
        "{said:?}"
    );
    let text = crate::perf::report(&o.notes, &o.placed, None, false);
    assert!(
        text.contains("the back end asks its database in a loop")
            && text.contains("live values each reader is sent alone"),
        "{text}"
    );
    let json = crate::perf::report(&o.notes, &o.placed, None, true);
    assert!(json.contains("\"back_end\":[{") && json.contains("\"P004\""), "{json}");
    // A program whose back end does none of that is told nothing more.
    let o = compile_str("server fn f(): number\n  return 1\naction go\n  f()?\nbutton \"go\" press=go\n").unwrap();
    let text = crate::perf::report(&o.notes, &o.placed, None, false);
    assert!(!text.contains("back end asks") && !text.contains("each reader"), "{text}");
}
