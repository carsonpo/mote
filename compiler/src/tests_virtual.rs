//! Long lists (`for … virtual`), `seen=`, a row of one brought into view, and which rows show: what is
//! written out, what a page that says none of it does not carry, and what is refused.

use crate::build::compile_str;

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

const PAGE: &str = "shape Row\n  id: string\n  head: bool\n  words: string\n\nstate rows: Row[] = []\nstate tall = 32\nstate n = 0\nstate at = \"\"\n";

fn page(markup: &str) -> String {
    format!("{PAGE}{markup}\ntext `${{n}} ${{at}}`\n")
}

#[test]
fn a_virtual_for_is_written_out() {
    let h =
        ok(&page("column overflow-y=auto height=300\n  for r, i in rows key=r.id virtual\n    text `${i} ${r.words}`"));
    assert!(h.contains("VR(_1,()=>$rows.v,($r,$i)=>$r.id,($r,$i)=>{const f=F();"), "{h}");
    // Measured (0), no heads (0), and its place in the source.
    assert!(h.contains("return f},0,0,\"11:3\");"), "{h}");
    assert!(h.contains("VR=") && !h.contains("L=(") && !h.contains("let L="), "{h}");
    // One size for all, worked out; the heads of groups.
    let h = ok(&page("column overflow-y=auto height=300\n  for r in rows key=r.id virtual=(tall + 8) sticky=r.head\n    text r.words"));
    assert!(h.contains(",()=>($tall.v+8),($r,$_i)=>$r.head,\""), "{h}");
    let h = ok(&page("column overflow-y=auto height=300\n  for r in rows virtual=32 key=r.id\n    text r.words"));
    assert!(h.contains("($r,$_i)=>$r.id,") && h.contains(",()=>32,0,\""), "{h}");
}

#[test]
fn a_page_without_it_is_as_it_was() {
    let h = ok(&page("column\n  for r in rows key=r.id\n    text r.words"));
    assert!(h.contains("L(_1,()=>$rows.v,($r,$_i)=>$r.id,"), "{h}");
    assert!(!h.contains("VR=") && !h.contains("SEEN=") && !h.contains("IntersectionObserver"), "{h}");
    // `scroll` without a row is the old one.
    let h = ok(&page("button press={scroll(\"list\", {block: \"center\"})}"));
    assert!(h.contains("UTS(") && !h.contains("VLS"), "{h}");
}

#[test]
fn seen_and_its_margin() {
    let h = ok(&page("view seen={n += 1}"));
    assert!(h.contains("SEEN(_1,d=>{$n.v+=1;},0);"), "{h}");
    assert!(h.contains("IntersectionObserver"), "{h}");
    assert!(ok(&page("view seen={n += 1} seen-margin=400")).contains("SEEN(_1,d=>{$n.v+=1;},400);"));
    assert!(ok(&page("view seen={n += 1} seen-margin=\"600px 0px\"")).contains(",\"600px 0px\");"));
    assert!(ok(&page("view seen={n += 1} seen-margin=tall")).contains(",$tall.v);"));
    // What it hands over, by name.
    let h = ok(&page("view seen={if it.visible && it.ratio > 0 n += 1}"));
    assert!(h.contains(".visible") && h.contains(".ratio"), "{h}");
    assert_eq!(ids(&page("view seen={n = it.nope}")), ["H063"]);
    // On a component: its first element's.
    let h = ok(&page("component Pic(src: string)\n  image src=src\nPic src=\"a.png\" seen={n += 1} seen-margin=200"));
    assert!(h.contains("SEEN(n,d=>{$n.v+=1;},200);"), "{h}");
}

#[test]
fn a_row_brought_into_view_and_which_show() {
    let h = ok(&page("button press={scroll(\"list\", {row: at, block: \"center\"})}"));
    assert!(h.contains("VLS(\"list\",{\"row\":$at.v,\"block\":\"center\"})"), "{h}");
    let h = ok(&page("button press={scroll(\"list\", {index: 5000, behavior: \"instant\"})}"));
    assert!(h.contains("VLS(\"list\",{\"index\":5000,"), "{h}");
    let h = ok(&page("button press={n = el.inView(\"list\", at) ? 1 : 0; let s = el.shown(\"list\"); n += s.first + s.last + s.count}"));
    assert!(h.contains("VRV(\"list\",$at.v)") && h.contains("VLW(\"list\")"), "{h}");
}

#[test]
fn refused() {
    // `sticky=` with no `virtual`.
    assert_eq!(ids(&page("column\n  for r in rows key=r.id sticky=r.head\n    text r.words")), ["H216"]);
    assert!(said(&page("column\n  for r in rows key=r.id sticky=r.head\n    text r.words"))
        .contains("this `for` is not virtual"));
    // A size that is not a number.
    assert_eq!(ids(&page("column\n  for r in rows key=r.id virtual=\"32px\"\n    text r.words")), ["H217"]);
    assert_eq!(ids(&page("column\n  for r in rows key=r.id virtual=r.words\n    text r.words")), ["H020"]);
    // Anything else on a `for` line.
    assert_eq!(ids(&page("column\n  for r in rows key=r.id height=32\n    text r.words")), ["H218"]);
    assert!(said(&page("column\n  for r in rows key=r.id press={n += 1}\n    text r.words"))
        .contains("takes `key=`, `virtual` and `sticky=`"));
    // `seen-margin=` with no `seen=`, and one that is not a length.
    assert_eq!(ids(&page("view seen-margin=200")), ["H219"]);
    assert_eq!(ids(&page("component Pic(src: string)\n  image src=src\nPic src=\"a.png\" seen-margin=200")), ["H219"]);
    assert_eq!(ids(&page("view seen={n += 1} seen-margin=true")), ["H219"]);
    // A row by key and by place at once; `inside` beside a row.
    assert_eq!(ids(&page("button press={scroll(\"list\", {row: at, index: 3})}")), ["H282"]);
    assert_eq!(ids(&page("button press={scroll(\"list\", {row: at, inside: \"box\"})}")), ["H282"]);
    assert_eq!(ids(&page("button press={scroll(\"list\", {index: at})}")), ["H067"]);
    // Which rows show: what it takes.
    assert_eq!(ids(&page("button press={n = el.inView(\"list\") ? 1 : 0}")), ["H283"]);
    assert_eq!(ids(&page("button press={n = el.shown(\"list\", at).count}")), ["H283"]);
}
