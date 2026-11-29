//! Pictures from a phone and where they are kept: the file chooser's choices and files picked
//! unread (types/picks.rs), `img.decode`'s `fit`, storage that stays, and the screen's edges.

use crate::build::compile_str;

fn page(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A page whose action does `body`.
fn act(body: &str) -> String {
    format!("state out = \"\"\nstate all: picked[] = []\naction go\n{body}\nbutton \"go\" press=go\ntext out\n")
}

#[test]
fn a_chooser_is_told_which_camera_and_whether_to_read() {
    let h = page(&act("  let f = fs.pick(\"image/*\", {camera: \"back\"})?\n  if f out = `${f.data.length}`"));
    assert!(h.contains("FSK(\"image/*\",0,\"environment\")"), "{h}");
    let h = page(&act(
        "  let f = fs.pick(\"image/*\", {camera: \"front\", read: false})?\n  if f out = `${f.size} ${f.type} ${f.modified}`",
    ));
    assert!(h.contains("FSK(\"image/*\",0,\"user\",1)"), "{h}");
    let h = page(&act(
        "  all = fs.pickMany(\"image/*\", {read: false})?\n  for f in all\n    out = `${fs.bytes(f)?.length} ${fs.text(f)?}`",
    ));
    assert!(h.contains("FSK(\"image/*\",1,0,1)") && h.contains("await FSB($f)") && h.contains("await FSR($f)"), "{h}");
    let h = page(&act("  for f in fs.pickFolder(\".txt\", {read: false})?\n    out = f.path"));
    assert!(h.contains("FSK(\".txt\",2,0,1)"), "{h}");
    // What is said by default is as it was.
    let h = page(&act("  let f = fs.pick(\"image/*\", {read: true})?\n  if f out = `${f.data.length}`"));
    assert!(h.contains("FSK(\"image/*\")"), "{h}");
    // The chooser is a part of its own: `fs.write` does not bring it.
    assert!(!page(&act("  fs.write(\"a\", \"b\")?")).contains("FSK="));
    // A camera is one of two, written there, and for one picture.
    for bad in ["{camera: \"rear\"}", "{camera: out}", "{camera: true}"] {
        let e = said(&act(&format!("  let f = fs.pick(\"image/*\", {bad})?")));
        assert!(e.contains("H185]: `camera` is \"back\" or \"front\", written there"), "{e}");
    }
    for m in ["pickMany", "pickFolder"] {
        let e = said(&act(&format!("  let f = fs.{m}(\"image/*\", {{camera: \"back\"}})?")));
        assert!(e.contains(&format!("H185]: `fs.{m}` takes no `camera`")), "{e}");
    }
    let e = said(&act("  let how = {camera: \"back\"}\n  let f = fs.pick(\"image/*\", how)?"));
    assert!(e.contains("H185]: what `fs.pick` is told after the kinds is a record, written there"), "{e}");
    let e = said(&act("  let how = {camera: \"back\"}\n  let f = fs.pick(\"image/*\", {...how})?"));
    assert!(e.contains("H185]: what `fs.pick` is told is written out"), "{e}");
    let e = said(&act("  let f = fs.pick(\"image/*\", {capture: \"environment\"})?"));
    assert!(e.contains("H185]: `fs.pick` has no choice `capture`") && e.contains("camera: \"back\""), "{e}");
    let e = said(&act("  let f = fs.pickMany(\"image/*\", {read: out == \"\"})?"));
    assert!(e.contains("H185]: `read` is `true` or `false`, written there"), "{e}");
    let e = said(
        "server fn a(): string requires anyone\n  let f = fs.pick(\"image/*\")?\n  return \"\"\nstate s = \"\"\naction go\n  s = a()?\nbutton \"go\" press=go\ntext s\n",
    );
    assert!(e.contains("H185]: `fs.pick` opens the file chooser"), "{e}");
}

#[test]
fn a_file_picked_unread_is_a_hold_on_it() {
    // What takes it as it is.
    let h = page(&act(
        "  for f in fs.pickMany(\"\", {read: false})?\n    let i = img.info(f)?\n    let p = img.decode(f)?\n    let x = {photo: f, n: 1}\n    all.push({...f, name: \"a\"})\n    out = `${i.width} ${p.width} ${x.photo.name}`",
    ));
    assert!(h.contains("W(\"IM\",[16,$f])") && h.contains("W(\"IM\",[0,$f])"), "{h}");
    // It has no bytes of its own, and none of its own calls.
    let e = said(&act("  let f = fs.pick(\"\", {read: false})?\n  if f out = `${f.data.length}`"));
    assert!(e.contains("H063"), "{e}");
    let e = said(&act("  let f = fs.pick(\"\", {read: false})?\n  if f out = f.text()?"));
    assert!(e.contains("H063]: a picked has no `text`") && e.contains("fs.text(f)?"), "{e}");
    // One that was read is not read again.
    let e = said(&act("  let f = fs.pick(\"\")?\n  if f out = `${fs.bytes(f)?.length}`"));
    assert!(e.contains("H064]: `fs.bytes` takes a path") && e.contains("its bytes are its `data`"), "{e}");
    // It is not text to be kept, nor data to be sent.
    let e = said("state all: picked[] = [] persist\ntext `${all.length}`\n");
    assert!(e.contains("H186]: `all` is kept between visits as text"), "{e}");
    let e = said(
        "shape Row\n  f: picked?\nserver fn a(r: Row): number requires anyone\n  return 1\nstate n = 0\naction go\n  n = a({f: none})?\nbutton \"go\" press=go\ntext `${n}`\n",
    );
    assert!(e.contains("H186]: `a` runs on the back end") && e.contains("files.upload(f)?"), "{e}");
    let e = said("model Photo\n  f: picked\n  read anyone\ntext \"x\"\n");
    assert!(e.contains("H186]: `Photo.f` is kept as data"), "{e}");
    // A shape of the program's own by that name is the program's.
    page("shape picked\n  n: number\nstate x: picked[] = [] persist\ntext `${x.length}`\n");
}

#[test]
fn a_decoded_picture_may_be_told_to_fit() {
    let h = page(&act("  let p = img.decode(bytes.new(9), {fit: 2560, orient: false})?\n  out = `${p.width}`"));
    assert!(h.contains("W(\"IM\",[0,new Uint8Array(9),{\"fit\":2560,\"orient\":false}]"), "{h}");
    page(&act("  let p = img.decode(bytes.new(9), {fit: out.length})?\n  out = `${p.width}`"));
    for bad in ["0", "0.5", "-4"] {
        let e = said(&act(&format!("  let p = img.decode(bytes.new(9), {{fit: {bad}}})?\n  out = `${{p.width}}`")));
        assert!(e.contains("H187]: `fit` is the most pixels") && e.contains("{fit: 2560}"), "{e}");
    }
    let e = said(&act("  let p = img.decode(bytes.new(9), {fit: \"2560\"})?\n  out = `${p.width}`"));
    assert!(e.contains("H067"), "{e}");
    let e = said(&act("  let p = img.decode(bytes.new(9), {size: 2560})?\n  out = `${p.width}`"));
    assert!(e.contains("H063"), "{e}");
}

#[test]
fn storage_is_asked_for_and_measured() {
    let h = page(&act("  let a = db.persist()?\n  let b = db.persisted()?\n  let r = db.room()?\n  out = `${a} ${b} ${r.used} ${r.left}`"));
    assert!(h.contains("await DBP()") && h.contains("await DBK()") && h.contains("await DBM()"), "{h}");
    // Reading it brings no database.
    let h = page(&act("  out = `${db.persisted()?}`"));
    assert!(h.contains("DBK=") && !h.contains("indexedDB"), "{h}");
    for m in ["persist", "persisted", "room"] {
        let e = said(&act(&format!("  let a = db.{m}(1)?")));
        assert!(e.contains(&format!("H064]: `db.{m}` takes nothing")), "{e}");
    }
    let e = said(&act("  let a = db.estimate()?"));
    assert!(e.contains("H063") && e.contains("persisted, room"), "{e}");
    // A `persist` state is written through one door, which a full storage does not break.
    let h = page("state n = 0 persist\nbutton \"go\" press={n += 1}\ntext `${n}`\n");
    assert!(h.contains("E(()=>{PW(\"n\",$n.v)});") && h.contains("catch"), "{h}");
}

#[test]
fn a_page_may_go_to_the_screens_edges() {
    let body = "state on = true\nSheet open=on side=\"bottom\" title=\"x\"\n  text \"y\"\nbutton \"go\" press=toast(\"Saved\")\nrow padding=8 padding-bottom=\"max(8px, env(safe-area-inset-bottom))\"\n  text \"z\"\n";
    let h = page(&format!("app \"Shop\" edges=cover\n{body}"));
    assert!(h.contains("content=\"width=device-width,initial-scale=1,viewport-fit=cover\""), "{h}");
    assert!(h.contains("max(24px, env(safe-area-inset-bottom))"), "the kit's sheet: {h}");
    assert!(h.contains("body>div[popover=manual][role=status]{margin-block:env(safe-area-inset-top)"), "{h}");
    // Without it: the page's own lengths, and nothing of the kit's.
    let h = page(&format!("app \"Shop\"\n{body}"));
    assert!(!h.contains("viewport-fit") && !h.contains("max(24px, env(") && !h.contains("[popover=manual]"), "{h}");
    assert!(
        h.contains("max(8px,env(safe-area-inset-bottom))") || h.contains("max(8px, env(safe-area-inset-bottom))"),
        "{h}"
    );
    // Notes in the centre are placed by margins at their sides, which are left alone.
    let h = page("app \"Shop\" edges=cover toasts=\"top\"\nbutton \"go\" press=toast(\"Saved\")\n");
    assert!(h.contains("margin-block:env(") && !h.contains("margin-inline:env("), "{h}");
    for bad in ["edges=full", "edges=true", "edges=\"cover\"", "edges=off"] {
        let e = said(&format!("app \"Shop\" {bad}\ntext \"x\"\n"));
        assert!(e.contains("H188]: `edges=cover` is the one word"), "{bad}: {e}");
    }
}
