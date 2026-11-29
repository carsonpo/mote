//! Drags that end (`pointercancel=`), `swipe=`, `wheels=`, and `el.transform`: what is written out, what a
//! page that uses none of it does not carry, and what is refused.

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

const PAGE: &str = "state n = 0\nstate way = \"x\"\naction go\n  n += 1\naction at(p: {x: number, id: number})\n  n = p.x + p.id\naction slid(p: {dx: number, vx: number, phase: string, tx: number, width: number, type: string})\n  if p.phase == \"end\" n = p.tx + p.dx + p.vx + p.width\n";

fn page(markup: &str) -> String {
    format!("{PAGE}{markup}\ntext `${{n}} ${{way}}`\n")
}

#[test]
fn a_drag_is_told_in_one_and_captured_behind_a_guard() {
    let h = ok(&page("view pointerdown=at pointermove=at pointerup=go press=go pointercancel=at"));
    assert!(h.contains("PCD(_1,1,d=>{$at(d);},d=>{$at(d);},d=>{$go(d);},d=>{$at(d);});"), "{h}");
    assert!(h.contains("O(_1,\"click\"") || h.contains("PR(_1,"), "{h}");
    // (The one place that captures: in a `try`.)
    assert_eq!(h.matches("setPointerCapture").count(), 1, "{h}");
    assert!(h.contains("try{a.node.setPointerCapture(a.id);"), "{h}");
    // With no end to hear, and through a component.
    assert!(
        ok(&page("surface draw=(() => none) pointerdown=at pointermove=at")).contains(",1,d=>{$at(d);},d=>{$at(d);});")
    );
    let h = ok(&page("component Box(words: string)\n  text words\nBox words=\"a\" pointermove=at pointerdown=at pointercancel={n = it.x}"));
    assert!(h.contains("PCD(n,1,d=>{$at(d);},d=>{$at(d);},0,d=>{"), "{h}");
    // No `pointermove=`: not captured, its end heard all the same.
    assert!(ok(&page("view pointerdown=at pointercancel=at")).contains("PCD(_1,0,d=>{$at(d);},0,0,d=>{$at(d);});"));
    assert_eq!(ids(&page("view pointercancel={n = it.nope}")), ["H063"]);
}

#[test]
fn a_page_without_them_is_as_it_was() {
    for markup in [
        "view pointerdown=at pointerup=at",
        "view pointermove=at pointerup=at",
        "view pinch={n = it.scale}",
        "view press=go drag=\"a\"",
    ] {
        let h = ok(&page(markup));
        assert!(!h.contains("PCD=") && !h.contains("SW=") && !h.contains("DOMMatrix"), "{markup}");
    }
    assert!(ok(&page("view pointerdown=at pointerup=at")).contains("O(_1,\"pointerdown\",e=>{$at(PT(e));});"));
    // And a drag brings no swipe.
    assert!(!ok(&page("view pointerdown=at pointermove=at")).contains("touchmove"));
}

#[test]
fn a_swipe_goes_the_way_it_says() {
    assert!(ok(&page("view swipe=slid")).contains("SW(_1,d=>{$slid(d);},\"x\",0);"));
    assert!(ok(&page("view swipe=slid swipes=\"down\"")).contains(",\"down\",0);"));
    assert!(ok(&page("view swipe={n = it.dy} swipes=y")).contains(",\"y\",0);"));
    assert!(ok(&page("view swipe=slid swipes=(n > 1 ? way : none)")).contains(",()=>(($n.v>1)?$way.v:null),0);"));
    // What a touch does there is the page's to say: it says so, pinches, or scrolls that way itself.
    for own in
        ["touch-action=none", "pinch={n = it.scale}", "overflow-x=auto", "overflow=auto", "swipes=way overflow-y=auto"]
    {
        let h = ok(&page(&format!("view swipe=slid {own}")));
        assert!(h.contains(",1);") && h.contains("SW(_1,"), "{own}");
    }
    assert!(ok(&page("view swipe=slid overflow-y=auto")).contains(",\"x\",0);"), "it scrolls the other way");
    assert!(ok(&page("view swipe=slid overflow=hidden")).contains(",\"x\",0);"));
    // On a component; and a prop of that name is the component's own.
    let comp = "component Box(words: string)\n  text words\n";
    assert!(
        ok(&page(&format!("{comp}Box words=\"a\" swipe=slid swipes=\"y\""))).contains("SW(n,d=>{$slid(d);},\"y\",0);")
    );
    let own = "component Turn(swipes: string)\n  text swipes\nTurn swipes=\"sideways\"";
    assert!(!ok(&page(own)).contains("SW("));
    assert_eq!(ids(&page("view swipe={n = it.x}")), ["H063"]);
    assert_eq!(ids(&page("action bad(p: {phase: number})\n  n = p.phase\nview swipe=bad")), ["H067"]);
}

#[test]
fn a_swipe_that_could_not_be_is_refused() {
    let comp = "component Box(words: string)\n  view pointermove=at\n    text words\n";
    for markup in [
        "view swipe=slid pointermove=at".to_string(),
        format!("{comp}Box words=\"a\" swipe=slid"),
        "component In(words: string)\n  text words\nIn words=\"a\" swipe=slid pointermove=at".to_string(),
    ] {
        let s = said(&page(&markup));
        assert!(s.contains("H180") && s.contains("each would take the pointer") && s.contains("`swipe=` alone"), "{s}");
    }
    // One in the other is the way.
    ok(&page("view swipe=slid\n  view pointerdown=at pointermove=at"));
    let s = said(&page("view swipes=\"y\""));
    assert!(s.contains("H181") && s.contains("write both"), "{s}");
    assert_eq!(ids(&page("component Box(words: string)\n  text words\nBox words=\"a\" swipes=\"y\"")), ["H181"]);
    for way in ["\"sideways\"", "both", "\"\""] {
        let s = said(&page(&format!("view swipe=slid swipes={way}")));
        assert!(s.contains("H182") && s.contains("\"down\""), "{way}: {s}");
    }
    for field in ["input value=way", "textarea value=way", "terminal"] {
        let s = said(&page(&format!("{field} swipe=slid")));
        assert!(s.contains("H183") && s.contains("around it"), "{field}: {s}");
    }
}

#[test]
fn an_element_says_where_it_is_drawn() {
    let h = ok(&page("state box: element? = none\nbutton \"a\" press={n = el.transform(box).tx + el.transform(\"b\").sy}\nview ref=box"));
    assert!(h.contains("TF($box.v).tx+TF(document.getElementById(\"b\")).sy"), "{h}");
    assert_eq!(ids(&page("button \"a\" press={n = el.transform()}")), ["H064", "H067"]);
    assert_eq!(ids(&page("button \"a\" press={n = el.transform(\"b\", 1).tx}")), ["H064"]);
    assert_eq!(ids(&page("button \"a\" press={n = el.transform(\"b\").x}")), ["H063"]);
}

#[test]
fn a_wheel_is_taken_the_way_it_says() {
    // Unsaid, it is every way, as it was.
    let h = ok(&page("view wheel={n = it.dx}"));
    assert!(!h.contains("WHW") && h.contains("WH(e)"), "{h}");
    let h = ok(&page("view wheel={n = it.dx} wheels=\"x\""));
    assert!(h.contains("O(_1,\"wheel\",e=>{if(!WHW(e,\"x\"))return;"), "{h}");
    assert!(
        ok(&page("view wheel={n = it.dx} wheels=(n > 1 ? way : none)")).contains("if(!WHW(e,(($n.v>1)?$way.v:null)))")
    );
    let comp = "component Box(words: string)\n  text words\n";
    assert!(ok(&page(&format!("{comp}Box words=\"a\" wheel=go wheels=y"))).contains("if(!WHW(e,\"y\"))return;"));
    let s = said(&page("view wheels=\"x\""));
    assert!(s.contains("H195") && s.contains("write both"), "{s}");
    assert_eq!(ids(&page(&format!("{comp}Box words=\"a\" wheels=\"x\""))), ["H195"]);
    for markup in ["view wheel=go wheels=\"across\"", "view wheel=go wheels=left"] {
        let s = said(&page(markup));
        assert!(s.contains("H196") && s.contains("every way"), "{markup}: {s}");
    }
    assert_eq!(ids(&page(&format!("{comp}Box words=\"a\" wheel=go wheels=\"z\""))), ["H196"]);
}

#[test]
fn the_keyboard_on_the_screen_is_a_number() {
    let h = ok(&page("view padding-bottom=screen.keyboard"));
    assert!(h.contains("SCK()") && h.contains("visualViewport"), "{h}");
    assert!(!ok(&page("view padding-bottom=screen.height")).contains("visualViewport"));
    assert_eq!(ids(&page("text screen.keyboard.length")), ["H063"]);
}

#[test]
fn a_drawer_takes_lengths_and_fractions() {
    for (points, more) in [
        ("[0.45, 1]", ""),
        ("[\"64px\", 0.86]", " modal=false label=\"Parts\""),
        ("(n > 1 ? [0.4, 1] : none)", " snap=n"),
        ("pts", " handle=false direction=\"left\""),
    ] {
        ok(&page(&format!(
            "state open = false\nstate pts: number[] = [1]\nDrawer open=open snapPoints={points}{more}\n  text \"a\""
        )));
    }
    // The sheet is in the pages that have one.
    let one = |m: &str| ok(&page(&format!("state open = false\nif n > 0\n  Drawer open=open{m}\n    text \"a\"")));
    assert!(!one("").contains("DrawerSheet") && one("").contains("DrawerDialog"));
    assert!(one(" modal=(n > 1)").contains("DrawerSheet"));
    // With the page to the screen's edges, and without.
    for edges in ["", " edges=cover"] {
        let src = format!(
            "app \"A\"{edges}\nstate open = false\nDrawer modal=false open=open\n  DrawerHeader\n    text \"a\"\n"
        );
        assert_eq!(ok(&src).contains("safe-area-inset-bottom"), !edges.is_empty());
    }
}
