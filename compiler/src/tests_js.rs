//! `extern js` and `extern script` (js.rs): the declarations, the files they name, the stubs each side
//! writes, what ships, and what is refused.

use crate::build::{compile, Mode, Output};

/// A program built in a folder of its own, with these files beside the entry.
fn built(name: &str, src: &str, files: &[(&str, &str)], mode: Mode) -> Result<Output, String> {
    let dir = std::env::temp_dir().join(format!("mote-js-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.mote"), src).unwrap();
    for (f, text) in files {
        std::fs::write(dir.join(f), text).unwrap();
    }
    let out = compile(&dir.join("app.mote"), mode);
    let _ = std::fs::remove_dir_all(&dir);
    let at = format!("{}/", dir.display());
    out.map_err(|e| e.iter().map(|d| d.human().replace(&at, "")).collect::<Vec<_>>().join("\n"))
}

const GLUE: &str = "export function double(n) { return n * 2 }\nexport async function later(s) { return s }\n// export function commented() {}\nconst inner = 1;\nexport { inner as renamed };\n";

const PAGE: &str = "state n = 0\naction go\n  n = double(2)?\nbutton \"go\" press=go\ntext `${n}`\n";

#[test]
fn a_fn_of_an_extern_js_file_is_a_stub_that_loads_it_and_checks_what_it_gives() {
    let src = format!(
        "extern js \"./glue.js\"\n  fn double(n: number): number\n  fn renamed(): {{a: string, b: number[]}}\n{PAGE}"
    );
    let o = built("stub", &src, &[("glue.js", GLUE)], Mode::Pwa).unwrap();
    assert!(o.html.contains("async function $double($n){return XJ(()=>import(new URL(\"assets/glue."), "{}", o.html);
    assert!(o.html.contains(",\"glue.js\",\"double\",[$n],\"n\")}"));
    // (The call waits, and the action with it.)
    assert!(o.html.contains("await $double(2)"));
    let shipped: Vec<&str> = o.files.iter().map(|f| f.0.as_str()).filter(|f| f.starts_with("assets/glue.")).collect();
    assert_eq!(shipped.len(), 1);
    let sw = &o.files.iter().find(|f| f.0 == "sw.js").unwrap().1;
    assert!(String::from_utf8_lossy(sw).contains(&format!("\"./{}\"", shipped[0])));
    // (One nothing calls is written all the same: a stub is small. Its type, as the runtime checks it.)
    assert!(o.html.contains("[\"r\",{\"a\":\"s\",\"b\":[\"a\",\"n\"]}]"));
    // In one file, the file is inside the page.
    let o = built("single", &src, &[("glue.js", GLUE)], Mode::Single).unwrap();
    assert!(o.html.contains("import(\"data:text/javascript;base64,"));
    assert!(o.files.iter().all(|f| !f.0.starts_with("assets/")));
}

#[test]
fn a_program_without_extern_js_is_as_it_was() {
    let o = built("none", PAGE.replace("double(2)?", "2").as_str(), &[], Mode::Pwa).unwrap();
    assert!(!o.html.contains("XJ"));
    assert!(!o.html.contains("<script defer"));
}

#[test]
fn on_the_back_end_the_file_ships_beside_it_and_never_beside_the_page() {
    let src = "extern js \"./pdf.js\"\n  fn render(html: string): bytes\nserver fn make(s: string): number\n  let b = render(s)?\n  return b.length\nstate n = 0\naction go\n  n = make(\"x\")?\nbutton \"go\" press=go\n";
    let o =
        built("back", src, &[("pdf.js", "export async function render(h) { return new Uint8Array(3) }")], Mode::Pwa)
            .unwrap();
    let names: Vec<&str> = o.files.iter().map(|f| f.0.as_str()).collect();
    assert!(names.iter().any(|n| n.starts_with("server/js/pdf.")), "{names:?}");
    assert!(!names.iter().any(|n| n.starts_with("assets/pdf.")), "{names:?}");
    assert!(!o.html.contains("render"));
    let (code, _, _) = o.server.unwrap();
    assert!(code.contains("XJ(()=>import(\"./js/pdf."), "{code}");
    assert!(code.contains(",\"pdf.js\",\"render\",[$html],\"y\")"));
}

#[test]
fn what_is_wrong_with_a_declaration_is_said() {
    let bad = |decl: &str, files: &[(&str, &str)]| {
        built("bad", &format!("{decl}\n{PAGE}"), files, Mode::Single).err().unwrap_or_default()
    };
    let glue = [("glue.js", GLUE)];
    let s = bad("extern js \"./glue.js\"\n  fn double(n): number", &glue);
    assert!(s.contains("H243") && s.contains("`n` has no type"), "{s}");
    let s = bad("extern js \"./glue.js\"\n  fn double(n: number)", &glue);
    assert!(s.contains("H243") && s.contains("does not say what it gives"), "{s}");
    let s = bad("extern js \"./glue.js\"\n  fn double(n: number): number\n  fn commented(): none", &glue);
    assert!(
        s.contains("H242") && s.contains("`./glue.js` has no export `commented`: it exports double, later, renamed"),
        "{s}"
    );
    let s = bad("extern js \"./gone.js\"\n  fn double(n: number): number", &glue);
    assert!(s.contains("H241") && s.contains("no file `./gone.js`"), "{s}");
    let s = bad("extern js \"./glue.ts\"\n  fn double(n: number): number", &glue);
    assert!(s.contains("H241") && s.contains("not a JavaScript file"), "{s}");
    let s = bad("extern js \"./glue.js\"", &glue);
    assert!(s.contains("H240") && s.contains("declares no fn"), "{s}");
    let s = bad("extern js \"./glue.js\"\n  state x = 1", &glue);
    assert!(s.contains("H240") && s.contains("a line under `extern js` is a fn the file exports"), "{s}");
    let s = bad("extern js \"./glue.js\"\n  fn double(n: number): number\n    return 2", &glue);
    assert!(s.contains("H240") && s.contains("has no body"), "{s}");
    // (`export *` says nothing of the names until it runs: nothing is said of them.)
    let s = bad("extern js \"./star.js\"\n  fn double(n: number): number", &[("star.js", "export * from './glue.js'")]);
    assert!(!s.contains("H24"), "{s}");
    // A call of one can fail: it meets `else` or `?`.
    let s = built(
        "unsettled",
        "extern js \"./glue.js\"\n  fn double(n: number): number\nstate n = 0\naction go\n  n = double(2)\n",
        &glue,
        Mode::Single,
    )
    .err()
    .unwrap_or_default();
    assert!(s.contains("H081"), "{s}");
}

#[test]
fn a_worker_runs_only_a_file_that_says_off() {
    let off_fn = "off fn total(n: number): number\n  return double(n)?\nstate n = 0\naction go\n  n = total(2)?\nbutton \"go\" press=go\n";
    let glue = [("glue.js", GLUE)];
    let s = built(
        "page-only",
        &format!("extern js \"./glue.js\"\n  fn double(n: number): number\n{off_fn}"),
        &glue,
        Mode::Single,
    )
    .err()
    .unwrap_or_default();
    assert!(s.contains("H244") && s.contains("`extern js \"./glue.js\" off`"), "{s}");
    let o = built(
        "off",
        &format!("extern js \"./glue.js\" off\n  fn double(n: number): number\n{off_fn}"),
        &glue,
        Mode::Single,
    )
    .unwrap();
    assert!(o.html.contains("WK([$double,$total],{XJ,XJB})"), "{}", o.html);
    // (A plain fn that loops and calls a file's fn stays on the page with it, unless the file says `off`.)
    let looping = "fn many(n: number): number\n  let t = 0\n  let i = 0\n  while i < n\n    t += double(i)?\n    i += 1\n  return t\nstate n = 0\naction go\n  n = many(3)?\nbutton \"go\" press=go\n";
    let o = built(
        "loop",
        &format!("extern js \"./glue.js\"\n  fn double(n: number): number\n{looping}"),
        &glue,
        Mode::Single,
    )
    .unwrap();
    assert!(!o.html.contains("WK("));
}

#[test]
fn a_script_of_another_site_is_in_the_head_once() {
    let src = format!("extern script \"https://js.stripe.com/v3/\" integrity=\"sha384-abc+/=\"\nextern script \"https://js.stripe.com/v3/\"\nextern script \"https://a.example/b.js?x=1&y=2\"\n{}", PAGE.replace("double(2)?", "2"));
    let o = built("script", &src, &[], Mode::Single).unwrap();
    assert!(o.html.contains("<script defer src=\"https://js.stripe.com/v3/\" integrity=\"sha384-abc+/=\" crossorigin=anonymous></script><script defer src=\"https://a.example/b.js?x=1&amp;y=2\"></script>"), "{}", o.html);
    let bad = |s: &str| built("script-bad", &format!("{s}\n{PAGE}"), &[], Mode::Single).err().unwrap_or_default();
    let s = bad("extern script \"http://a.example/x.js\"");
    assert!(s.contains("H245") && s.contains("not a whole https address"), "{s}");
    let s = bad("extern script \"./x.js\"");
    assert!(s.contains("H245"), "{s}");
    let s = bad("extern script \"https://a.example/x.js\" integrity=\"md5-x\"");
    assert!(s.contains("H245") && s.contains("`integrity=` is a hash"), "{s}");
    let s = bad("extern script \"https://a.example/x.js\" async");
    assert!(s.contains("H245") && s.contains("comes only `integrity="), "{s}");
}

#[test]
fn exports_are_read_from_the_text() {
    let names = crate::js::exports("export function a(){}\nexport async function* b(){}\nexport const c = 1, d = 2\nexport class E {}\nexport { f, g as h }\nlet s = \"export function no(){}\"\nx.export\n/* export const no2 = 1 */").unwrap();
    assert_eq!(names.into_iter().collect::<Vec<_>>(), ["E", "a", "b", "c", "f", "h"]);
    assert!(crate::js::exports("export * from './x.js'").is_none());
}

#[test]
fn the_way_past_every_check_is_closed() {
    // (`.constructor` of any value is JavaScript's Function: the page's `window`, unchecked.)
    for src in [
        "state n = 0\naction go\n  let w: json = performance.constructor.constructor(\"return window\")()\n  n = 1\nbutton \"go\" press=go\n",
        "state n = 0\naction go\n  let w: json = JSON.parse(\"{}\")\n  let f = w[\"__proto__\"]\n  n = 1\nbutton \"go\" press=go\n",
        "state n = 0\naction go\n  let w: json = JSON.parse(\"{}\")\n  let f = w.prototype\n  n = 1\nbutton \"go\" press=go\n",
    ] {
        let s = built("sealed", src, &[], Mode::Single).err().unwrap_or_default();
        assert!(s.contains("H246") && s.contains("extern js"), "{s}");
    }
    // (A text that says the word is only a text.)
    let src = "state n = 0\naction go\n  let xs = [\"constructor\", \"__proto__\"]\n  n = xs.length\nbutton \"go\" press=go\n";
    assert!(built("words", src, &[], Mode::Single).is_ok());
}

#[test]
fn where_the_checks_stop_is_listed_for_a_reviewer() {
    let src = format!("extern script \"https://js.example.com/v3/\"\nextern js \"./glue.js\"\n  fn double(n: number): number\n  fn later(s: string): string\n{PAGE}");
    let o = built("edge", &src, &[("glue.js", GLUE)], Mode::Single).unwrap();
    assert_eq!(o.edge, vec!["extern js \"./glue.js\": double, later", "extern script \"https://js.example.com/v3/\""]);
    let o = built("noedge", PAGE.replace("double(2)?", "2").as_str(), &[], Mode::Single).unwrap();
    assert!(o.edge.is_empty());
}
