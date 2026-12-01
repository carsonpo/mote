//! `richtext`, the rich text editor, and `richtext.…`, its document made into mail: what is
//! written out, what a page that uses none of it does not carry, and what is refused.

use crate::build::{compile, compile_str, Mode};

fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn ids(src: &str) -> Vec<&'static str> {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.id).collect()
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A program with a back end, built: its page and its back end's module.
fn built(name: &str, src: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("mote-richtext-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.mote"), src).unwrap();
    let out = compile(&dir.join("app.mote"), Mode::Pwa);
    let _ = std::fs::remove_dir_all(&dir);
    match out {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

const PAGE: &str = "state doc: json = none\nstate n = 0\naction edited(ops: json[])\n  n += ops.length\naction took(p: {ref: string, name: string, type: string, data: bytes})\n  n += p.data.length\n";

#[test]
fn the_element_is_the_runtimes_and_its_handlers_are_handed_over() {
    let h = ok(&format!(
        "{PAGE}richtext value=doc edit=edited picture=took placeholder=\"Write\" tools=\"bold | bullet\" height=200\n"
    ));
    // The part and the document's own, with a getter per attribute, a setter for the value, and
    // the handlers as fns the element calls.
    assert!(h.contains("let RX=") && h.contains("let RXM="), "{h}");
    assert!(h.contains("edit:w=>{$edited(w);}"), "{h}");
    assert!(h.contains("picture:w=>{$took(w);}"), "{h}");
    assert!(h.contains("value:()=>$doc.v") && h.contains("value:v=>{"), "{h}");
    // It is a div, sized by the page.
    assert!(h.contains("height:200px"), "{h}");
    // A page that uses neither the element nor `richtext.…` carries none of it.
    let plain = ok("state s = \"\"\neditor value=s\n");
    assert!(!plain.contains("let RX=") && !plain.contains("let RXM="), "{plain}");
    // A page that only makes mail of a document carries the document's part alone.
    let mail = ok("state doc: json = none\ntext richtext.html(doc)\ntext richtext.text(doc)\n");
    assert!(mail.contains("let RXM=") && !mail.contains("let RX="), "{mail}");
    assert!(mail.contains("RXM(0,$doc.v)") && mail.contains("RXM(1,$doc.v)"), "{mail}");
}

#[test]
fn what_it_is_given_is_checked() {
    // A document nothing keeps: refused, unless something hears the edits.
    assert_eq!(ids("derive doc: json = none\nrichtext value=doc\n"), ["H400"]);
    assert!(said("derive doc: json = none\nrichtext value=doc\n").contains("every edit would be lost"));
    assert!(ids("derive doc: json = none\naction e(ops: json[])\n  log(ops.length)\nrichtext value=doc edit=e\n")
        .is_empty());
    assert!(ids("state doc: json = none\nrichtext value=doc\n").is_empty());
    // A tool it has not, written out.
    assert_eq!(ids("state doc: json = none\nrichtext value=doc tools=\"bold wobble | quote\"\n"), ["H401"]);
    assert!(said("state doc: json = none\nrichtext value=doc tools=\"bold wobble\"\n")
        .contains("one of bold, italic, code, link"));
    // The handlers are handed what they say they take.
    assert_eq!(ids("state doc: json = none\naction e(n: number)\n  log(n)\nrichtext value=doc edit=e\n"), ["H067"]);
    assert_eq!(ids("state doc: json = none\naction t(s: string)\n  log(s)\nrichtext value=doc picture=t\n"), ["H067"]);
    // The attributes' own types.
    assert_eq!(ids("state doc: json = none\nrichtext value=doc readonly=\"yes\"\n"), ["H067"]);
    // A drag in it is its own.
    assert_eq!(ids("state doc: json = none\naction s(d: json)\n  log(1)\nrichtext value=doc swipe=s\n"), ["H183"]);
}

#[test]
fn the_documents_calls_are_typed() {
    assert!(ids("state doc: json = none\nstate h = \"\"\naction go\n  h = richtext.html(doc, {pictures: {a: \"cid:a\"}}) + richtext.text(doc)\n  let d = richtext.apply(richtext.quote(richtext.from(\"a\")), [])\n  let refs: string[] = richtext.pictures(d)\n  log(refs)\n").is_empty());
    assert_eq!(ids("state doc: json = none\ntext richtext.nope(doc)\n"), ["H063"]);
    assert!(said("state doc: json = none\ntext richtext.nope(doc)\n")
        .contains("richtext has html, text, from, apply, pictures, quote"));
    assert_eq!(ids("text richtext.html()\n"), ["H064"]);
    assert_eq!(ids("text richtext.from(3)\n"), ["H067"]);
    assert_eq!(ids("state doc: json = none\nstate n = 0\naction go\n  n = richtext.text(doc)\n"), ["H067"]);
    // A program's own `richtext` is its own.
    assert!(ids("fn richtext(): number\n  return 1\ntext `${richtext()}`\n").is_empty());
}

#[test]
fn the_document_is_made_into_mail_on_either_side_and_in_a_worker() {
    let src = "state doc: json = none\nstate a = \"\"\nstate b = \"\"\nserver fn back(d: json): string\n  return richtext.html(d)\noff fn away(d: json): string\n  return richtext.text(d)\naction go\n  a = back(doc)?\n  b = away(doc)\nbutton \"Go\" press=go\n";
    let (page, server) = built("sides", src);
    assert!(server.contains("RXM=") && server.contains("RXM(0,"), "{server}");
    // The worker is sent the document's fn by name, beside the fn that calls it.
    let sent = &page[page.find("WK([").expect("the worker pool")..];
    assert!(sent.contains("RXM"), "{sent}");
}

const TOGETHER: &str = "state doc: json = none\nstate entries: json[] = []\naction post(u: json)\n  log(u)\n";

#[test]
fn a_list_of_edits_others_make_brings_the_merge_and_the_hooks_and_only_then() {
    let h = ok(&format!("{TOGETHER}richtext value=doc log=entries send=post\n"));
    // The merge (RXO), the editor's part for the list (RXL), and the editor's hooks for it.
    assert!(h.contains("let RXO=") && h.contains("let RXL="), "{h}");
    assert!(h.contains(".rxl"), "{h}");
    assert!(h.contains("log:()=>$entries.v") && h.contains("send:w=>{$post(w);}"), "{h}");
    // One that says nothing of it carries none of it: not the parts, not the hooks.
    let alone = ok("state doc: json = none\nrichtext value=doc\n");
    assert!(!alone.contains("let RXO=") && !alone.contains("let RXL=") && !alone.contains(".rxl"), "{alone}");
    // A component's `richtext` with `log=` counts as the page's.
    let inner = ok(&format!(
        "{TOGETHER}component Doc(d: json, l: json[])\n  richtext value=d log=l send=post\nDoc d=doc l=entries\n"
    ));
    assert!(inner.contains(".rxl"), "{inner}");
}

#[test]
fn a_list_with_nothing_to_send_to_it_or_the_other_way_round_is_refused() {
    assert_eq!(ids(&format!("{TOGETHER}richtext value=doc log=entries\n")), ["H500"]);
    assert!(said(&format!("{TOGETHER}richtext value=doc log=entries\n")).contains("they would never reach the others"));
    assert_eq!(ids(&format!("{TOGETHER}richtext value=doc send=post\n")), ["H500"]);
    assert!(said(&format!("{TOGETHER}richtext value=doc send=post\n")).contains("wait for ever"));
}

#[test]
fn the_merges_calls_are_typed_and_go_to_their_own_part() {
    let h = ok("state c: json = richtext.copy()\nstate t: json = none\naction go(ops: json[], es: json[])\n  c = richtext.edit(c, ops)\n  c = richtext.take(c, es)\n  t = [richtext.transform(ops, ops), richtext.snapshot(c), richtext.copy(c.doc)]\nbutton \"Go\" press={go([], [])}\ntext JSON.stringify(t)\n");
    assert!(
        h.contains("RXO(1)")
            && h.contains("RXO(2,")
            && h.contains("RXO(3,")
            && h.contains("RXO(0,")
            && h.contains("RXO(4,"),
        "{h}"
    );
    assert!(h.contains("let RXO=") && h.contains("let RXM=") && !h.contains("let RXL="), "{h}");
    assert_eq!(ids("state c: json = none\ntext `${richtext.take(c)}`\n"), ["H064"]);
    assert_eq!(ids("state c: json = none\ntext `${richtext.snapshot()}`\n"), ["H064"]);
    assert!(said("state doc: json = none\ntext richtext.nope(doc)\n").contains("transform, copy, edit, take, snapshot"));
}

#[test]
fn the_merge_is_the_same_on_either_side_and_in_a_worker() {
    let src = "state es: json[] = []\nstate a: json = none\nstate b: json = none\nserver fn back(e: json[]): json\n  return richtext.take(richtext.copy(), e).doc\noff fn away(e: json[]): json\n  return richtext.take(richtext.copy(), e).doc\naction go\n  a = back(es)?\n  b = away(es)\nbutton \"Go\" press=go\n";
    let (page, server) = built("merge", src);
    assert!(server.contains("RXO=") && server.contains("RXM=") && server.contains("RXO(3,"), "{server}");
    // The worker is sent both fns by name.
    let sent = &page[page.find("WK([").expect("the worker pool")..];
    assert!(sent.contains("RXM") && sent.contains("RXO"), "{sent}");
}
