//! What the build writes, read back before it ships (`jscheck.rs`, `build::written_wrong`): a
//! `fail` whose words wait, written so that the wait is inside an `async` fn; a fn that only the
//! checker reads, which leaves nothing behind that the page then calls (`MWS`, `WK`); and a fn no
//! page reaches, which is not held to the page's rule about what it was handed.

use crate::build::compile_str;
use std::collections::BTreeSet;

fn ok(src: &str) -> (String, String) {
    match compile_str(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// The page's module script.
fn module(html: &str) -> &str {
    let at = html.find("<script type=module>").expect("a module script") + "<script type=module>".len();
    &html[at..at + html[at..].find("</script>").unwrap()]
}

const OTHER: &str = "state said = \"\"\nstate n = 0\nserver fn why(a: string): string\n  return \"no \" + a\n";

#[test]
fn a_fail_whose_words_wait_works_them_out_before_it_throws() {
    // In an action: the words, then the throw (an `await` inside the arrow would be outside
    // any `async` fn, and the page's module would not load).
    let src = format!(
        "{OTHER}action go\n  if n == 0 fail(said == \"\" ? (why(\"x\") else \"?\") : \"plain\")?\n  said = \"ok\"\nbutton \"go\" press=go\ntext said\n"
    );
    let (page, _) = ok(&src);
    let js = module(&page);
    assert!(js.contains("($m=>{throw Object.assign(Error($m),{said:1})})((($said.v===\"\")?(await "), "{js}");
    assert!(!js.contains("(()=>{throw Object.assign(Error((($said.v"), "{js}");
    assert_eq!(crate::jscheck::check(js), Ok(()));
    // Words that are the whole wait, and words in a template.
    for words in ["(why(\"x\") else \"?\")", "`said: ${(why(\"y\") else \"?\")}`"] {
        let src =
            format!("{OTHER}action go\n  if n == 0\n    fail({words})?\n  said = \"ok\"\nbutton \"go\" press=go\n");
        let (page, _) = ok(&src);
        let js = module(&page);
        assert!(js.contains("($m=>{throw"), "{words}: {js}");
        assert_eq!(crate::jscheck::check(js), Ok(()), "{words}");
    }
    // In a fn that waits, which an action calls; and with `?` on what it gives.
    let src = format!(
        "{OTHER}fn checked(a: string): string\n  if a == \"\"\n    fail(why(\"a\") else \"?\")?\n  return a\naction go\n  said = checked(said)?\nbutton \"go\" press=go\n"
    );
    let (page, _) = ok(&src);
    let js = module(&page);
    assert!(js.contains("async function $checked($a){if(($a===\"\")){($m=>{throw"), "{js}");
    assert_eq!(crate::jscheck::check(js), Ok(()));
    // In a `newest` action (whose waits are written another way).
    let src = format!("{OTHER}action go newest\n  if n == 0\n    fail(why(\"x\") else \"?\")?\n  said = \"ok\"\nbutton \"go\" press=go\n");
    let (page, _) = ok(&src);
    assert_eq!(crate::jscheck::check(module(&page)), Ok(()));
    // On the back end: a `server fn` that fails with words it asked for (of a model, which
    // the back end waits for; a `server fn` it calls is called as it is).
    let src = format!(
        "{OTHER}model Note\n  text: string\nserver fn f(a: string): string\n  if a == \"\"\n    fail(`${{Note.count() else 0}} notes`)?\n  return a\naction go\n  said = f(\"\")?\nbutton \"go\" press=go\n"
    );
    let (_, server) = ok(&src);
    assert!(server.contains("($m=>{throw Object.assign(Error($m),{said:1})})("), "{server}");
    assert_eq!(crate::jscheck::check(&server), Ok(()));
    // An `else` whose fallback waits, and a failure handed on (`err?`) in the handler of one.
    let src = format!(
        "{OTHER}action go\n  said = why(\"a\") else (why(\"b\") else \"c\")\n  said = why(\"c\") else err => (said == \"\" ? \"none\" : err?)\nbutton \"go\" press=go\n"
    );
    let (page, _) = ok(&src);
    assert_eq!(crate::jscheck::check(module(&page)), Ok(()));
    // A `fail` with a kind (a call of the runtime's: its words are an argument, worked out first).
    let src = format!(
        "{OTHER}action go\n  if n == 1\n    fail(why(\"d\") else \"?\", {{kind: \"k\"}})?\nbutton \"go\" press=go\n"
    );
    let (page, _) = ok(&src);
    assert_eq!(crate::jscheck::check(module(&page)), Ok(()));
}

#[test]
fn a_fail_that_waits_for_nothing_is_written_as_before() {
    let (page, _) = ok("state n = 0\naction go\n  if n == 0 fail(\"no\")?\n  n += 1\nbutton \"go\" press=go\n");
    assert!(page.contains("(()=>{throw Object.assign(Error(\"no\"),{said:1})})()"), "{page}");
    assert!(!page.contains("$m=>"), "{page}");
}

/// A program with a back end, a page whose state is a list, and fns nothing reaches.
fn unreached(fns: &str) -> String {
    format!(
        "model Kept\n  id: string\n  why: string\n  read anyone\n  add anyone\nstate seen: string[] = []\nstate said = \"\"\nserver fn ping(): string\n  return \"p\"\n{fns}\naction go\n  let h = crypto.hash(bytes(\"x\"))?\n  said = bytes(h).base32() + bytes(h).base64url()\nbutton \"go\" press=go\ntext said\n"
    )
}

#[test]
fn a_fn_no_page_reaches_leaves_nothing_the_page_then_calls() {
    // A write the page would show at once (`MWS`), a hash written out (a worker's battery,
    // `WK`): in a fn nothing calls, neither is carried, and neither is called.
    let (page, _) = ok(&unreached(
        "fn keep(id: string)\n  Kept.add({id, why: \"x\"}) else none\nfn sha3(b: bytes): string = crypto.hash(b, \"sha3-256\")?\n",
    ));
    let js = module(&page);
    assert!(!js.contains("MWS(") && !js.contains("WK("), "{js}");
    assert!(crate::build::unsupplied(js, &BTreeSet::new(), false)
        .iter()
        .all(|m| !m.contains("MWS") && !m.contains("WK")));
    // Called from the page, both are there, with what makes them.
    let src = unreached("fn keep(id: string)\n  Kept.add({id, why: \"x\"}) else none\nfn sha3(b: bytes): string = crypto.hash(b, \"sha3-256\")?\naction more\n  keep(\"a\")\n  said = sha3(bytes(\"y\"))?\nbutton \"more\" press=more\n");
    let (page, _) = ok(&src);
    let js = module(&page);
    assert!(js.contains("WK([],{") && js.contains("WK=("), "{js}");
    assert_eq!(js.contains("MWS("), js.contains("MWS="), "{js}");
}

#[test]
fn a_fn_no_page_reaches_may_write_into_what_it_was_handed() {
    // (As a `server fn` may: no page's state can be in it.)
    let fns = "shape Count\n  n: number\nfn bump(c: Count): number\n  c.n += 1\n  return c.n\n";
    ok(&unreached(fns));
    // Passing a fresh local to a helper fn is allowed consistently whether or not the entry has unrelated state.
    let local_ok = unreached(&format!(
        "{fns}action more\n  let c = {{n: 1}}\n  said = String(bump(c))\nbutton \"more\" press=more\n"
    ));
    ok(&local_ok);
    // Once reactive `state` flows into a non-`mut` parameter, H030 fires.
    let reached = unreached(&format!(
        "{fns}state c: Count = {{n: 1}}\naction more\n  said = String(bump(c))\nbutton \"more\" press=more\n"
    ));
    assert!(said(&reached).contains("H030]: a `fn` can't write into `c`, which it was handed"), "{}", said(&reached));
    // Marking the parameter `mut` lets an action pass state (and notifies it), while still refusing pure callers.
    let mut_fns = "shape Count\n  n: number\nfn bump(mut c: Count): number\n  c.n += 1\n  return c.n\n";
    let (mut_page, _) = ok(&unreached(&format!(
        "{mut_fns}state c: Count = {{n: 1}}\naction more\n  said = String(bump(c))\nbutton \"more\" press=more\n"
    )));
    assert!(mut_page.contains("$c$.n()"), "{mut_page}");
    let mut_from_fn =
        unreached(&format!("{mut_fns}state c: Count = {{n: 1}}\nfn bad(): number = bump(c)\ntext `${{bad()}}`\n"));
    assert!(said(&mut_from_fn).contains("H030"), "{}", said(&mut_from_fn));
    // And a `server fn` reaching it is the back end's, as it was.
    ok(&unreached(&format!("{fns}server fn counted(): number\n  return bump({{n: 2}})\n")));
}

#[test]
fn what_the_build_wrote_is_read_back() {
    let none: BTreeSet<&'static str> = BTreeSet::new();
    // A call of a part's name, with the part not carried: H535, naming the part.
    let mut mw = BTreeSet::new();
    mw.insert("MW");
    assert_eq!(crate::build::unsupplied("MWS({});", &none, false), ["`MWS` (part MW)"]);
    assert!(crate::build::unsupplied("MWS({});", &mw, false).is_empty());
    // (A field, a key, a name it declares, one only asked after: none of them a call.)
    assert!(crate::build::unsupplied("x.MWS;({MWS:1});const WK=2;WK;typeof MWS", &none, false).is_empty());
    let errs = crate::build::written_wrong("the page's script", "WK([],{});", "WK([],{});", &none, false);
    assert!(errs.iter().any(|d| d.id == "H535" && d.msg.contains("`WK` (part WK)")), "{errs:?}");
    // An `await` outside any `async` fn: H536, with where.
    let js = "function $go(){return AC($go,async()=>{(()=>{throw Error((await RPC(\"f\",[])))})()})}";
    let errs = crate::build::written_wrong("the page's script", js, js, &none, false);
    assert!(errs.iter().any(|d| d.id == "H536" && d.msg.contains("`await` in a fn that is not `async`")), "{errs:?}");
}
