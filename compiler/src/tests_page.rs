//! What a page hears and knows of itself: a field's caret, keys inside
//! fields, its own address, whether it is in front; and shapes of emitted
//! JavaScript that must never ship.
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

fn says(src: &str) -> String {
    compile_str(src)
        .err()
        .unwrap_or_default()
        .iter()
        .map(|d| format!("{} {} {}", d.id, d.msg, d.fix.clone().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The JavaScript of a page: what stands in its `<script>` elements.
fn scripts(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find("<script") {
        let from = &rest[i..];
        let Some(open) = from.find('>') else { break };
        let Some(close) = from.find("</script>") else { break };
        out.push_str(&from[open + 1..close]);
        out.push('\n');
        rest = &from[close + 9..];
    }
    out
}

/// Where an arrow's body is a record that JavaScript reads as a block
/// (`=>{"a":1}`, `=>{...x}`): a syntax error when the page loads, or a body
/// that gives nothing. Strings and templates are stepped over.
fn record_read_as_a_block(js: &str) -> Option<String> {
    let b = js.as_bytes();
    let (mut i, mut depth, mut in_template) = (0, 0usize, false);
    // The brace depth each `${` of a template was opened at.
    let mut holes: Vec<usize> = Vec::new();
    while i < b.len() {
        let c = b[i];
        if in_template {
            match c {
                b'\\' => i += 1,
                b'`' => in_template = false,
                b'$' if b.get(i + 1) == Some(&b'{') => {
                    holes.push(depth);
                    depth += 1;
                    in_template = false;
                    i += 1;
                }
                _ => {}
            }
            i += 1;
            continue;
        }
        match c {
            b'"' | b'\'' => {
                i += 1;
                while i < b.len() && b[i] != c {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'`' => in_template = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if holes.last() == Some(&depth) {
                    holes.pop();
                    in_template = true;
                }
            }
            b'=' if b[i..].starts_with(b"=>{") => {
                let after = &b[i + 3..];
                let mut bad = after.starts_with(b"...");
                if after.first() == Some(&b'"') {
                    let mut j = 1;
                    while j < after.len() && after[j] != b'"' {
                        if after[j] == b'\\' {
                            j += 1;
                        }
                        j += 1;
                    }
                    bad = after.get(j + 1) == Some(&b':');
                }
                if bad {
                    let from = i.saturating_sub(40);
                    let to = (i + 40).min(b.len());
                    return Some(String::from_utf8_lossy(&b[from..to]).into_owned());
                }
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

#[test]
fn the_scanner_knows_a_record_from_a_block() {
    assert!(record_read_as_a_block("f(()=>{\"ok\":false})").is_some());
    assert!(record_read_as_a_block("f(x=>{...x,a:1})").is_some());
    assert!(record_read_as_a_block("f(()=>({\"ok\":false}),()=>{\"use strict\";g()},()=>{})").is_none());
    assert!(record_read_as_a_block("f(\"=>{\\\"a\\\":1}\",`=>{\"a\":${x=>{y}}}`)").is_none());
}

#[test]
fn a_record_is_never_the_block_of_an_arrow() {
    // Every place a value written in the page becomes the body of an arrow.
    let page = "shape R\n  ok: bool\n  n: number\ncomponent Show(r: R)\n  text `${r.ok} ${r.n}`\nstate k = 1\nstate at = {x: 0, y: 0}\n";
    let shapes = [
        "resource x: R = net.get(`/x?${k}`) else {ok: false, n: 0}\ntext `${x.n}`\n",
        "derive d = {ok: true, n: k}\ntext `${d.n}`\n",
        "watch {ok: true, n: k}\n  log(\"w\")\n",
        "Show r=({ok: true, n: k})\n",
        "for r in [1, 2] key=({ok: true, n: r})\n  text \"a\"\n",
        "if ({ok: true, n: k})\n  text \"a\"\n",
        "column\n  let r = {ok: true, n: k}\n  text `${r.n}`\n",
        "view drag=({ok: true, n: k}) kind=\"r\"\n",
        "server live fn rows(q: R): R[]\n  return [q]\nlive xs: R[] = rows({ok: true, n: k}) else []\ntext `${xs.length}`\n",
    ];
    for s in shapes {
        let h = ok(&format!("{page}{s}"));
        if let Some(at) = record_read_as_a_block(&scripts(&h)) {
            panic!("a record is read as a block in what `{s}` compiles to: …{at}…");
        }
    }
    let h = ok(&format!("{page}{}", shapes[0]));
    assert!(h.contains(",()=>({\"ok\":false,\"n\":0}));"), "{h}");
}

#[test]
fn no_example_ships_a_record_read_as_a_block() {
    // The runtime, the kit and every page in the tree that compiles on its own.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let mut entries = Vec::new();
    for dir in ["tests", "tests/pages", "examples"] {
        for e in std::fs::read_dir(root.join(dir)).into_iter().flatten().flatten() {
            let app = e.path().join("app.mote");
            if app.exists() {
                entries.push(app);
            }
        }
    }
    assert!(entries.len() > 20, "the examples were not found from {}", root.display());
    for app in entries {
        // (One that does not compile here, for want of its data folder say, has its own test.)
        let Ok(o) = compile(&app, Mode::Single) else { continue };
        let mut js = scripts(&o.html);
        if let Some((server, ..)) = &o.server {
            js.push_str(server);
        }
        if let Some(at) = record_read_as_a_block(&js) {
            panic!("{}: a record is read as a block: …{at}…", app.display());
        }
    }
}

#[test]
fn a_fields_caret_is_read_and_set() {
    let page = "state box: element? = none\nstate said = \"\"\nstate at = {x: 0, y: 0, height: 0}\ntextarea ref=box\n";
    let h = ok(&format!(
        "{page}action bold\n  let s = el.selection(box)\n  el.replace(box, s.start, s.end, `**${{s.text}}**`)\n  el.select(box, s.start + 2, s.end + 2)\n  el.select(box, 0)\n  at = el.caret(box)\n  at = el.caret(box, s.start)\nbutton \"B\" press=bold\n"
    ));
    assert!(h.contains("let $s=CAS($box.v);CAR($box.v,$s.start,$s.end,`**${$s.text}**`);CAT($box.v,($s.start+2),($s.end+2));CAT($box.v,0);"), "{h}");
    assert!(h.contains("$at.v=CAC($box.v);$at.v=CAC($box.v,$s.start);"), "{h}");
    assert!(h.contains("execCommand"), "the runtime's part came with it: {h}");
    // What they give and take is typed.
    assert_eq!(ids(&format!("{page}action a\n  said = el.selection(box).nope\n")), ["H063"]);
    assert_eq!(ids(&format!("{page}action a\n  said = el.selection(box).start\n")), ["H067"]);
    assert_eq!(ids(&format!("{page}action a\n  el.select(box, \"3\")\n")), ["H067"]);
    assert_eq!(ids(&format!("{page}action a\n  el.select(box)\n")), ["H064"]);
    assert_eq!(ids(&format!("{page}action a\n  el.replace(box, 0, 1)\n")), ["H064"]);
    assert_eq!(ids(&format!("{page}action a\n  el.replace(box, 0, 1, 5)\n")), ["H067"]);
    assert_eq!(ids(&format!("{page}action a\n  said = el.caret(box).width\n")), ["H063"]);
    assert!(says(&format!("{page}action a\n  el.caretAt(box)\n")).contains("selection, select, replace, caret"));
    // A page that asks for none of it carries none of it.
    assert!(!ok(&format!("{page}action a\n  el.focus(box)\nbutton \"f\" press=a\n")).contains("execCommand"));
}

#[test]
fn keys_from_inside_a_field() {
    let page = "state n = 0\naction key(k: string)\n  n += 1\n";
    // With chords named: whether it is one of them is worked out once, and decides both
    // whether a key typed in a field is heard and whether the browser is kept from it.
    let h = ok(&format!("{page}column key=key keys=\"mod+k\" tabindex=0\n  input\n  text `${{n}}`\n"));
    assert!(
        h.contains(
            "\"keydown\",e=>{const _k=KP(e,\"mod+k\");if(KF(e,_k))return;_k&&e.preventDefault();$key(e.key);});"
        ),
        "{h}"
    );
    // On a field itself, and on a widget, every key is heard as before.
    let h = ok(&format!("{page}input key=key keys=\"enter\"\n"));
    assert!(
        h.contains("\"keydown\",e=>{KP(e,\"enter\")&&e.preventDefault();$key(e.key);});") && !h.contains("KF("),
        "{h}"
    );
}

#[test]
fn a_page_knows_its_address_and_whether_it_is_in_front() {
    let h = ok("text `${route.origin} ${route.url} ${route.link(\"/join/abc\")} ${route.path}`\n");
    assert!(h.contains("`${RTO()} ${RTA.v} ${RTL(\"/join/abc\")} ${RT.v}`"), "{h}");
    assert!(ids("text `${route.nope}`\n").contains(&"H063"));
    assert_eq!(ids("text `${route.link(3)}`\n"), ["H067"]);
    assert_eq!(ids("text `${route.link()}`\n"), ["H064"]);
    assert_eq!(ids("state n = 0\ntext `${n * route.origin}`\n").len(), 1, "the origin is text");
    // The back end has the origin its caller reached it at, and nothing else of an address.
    let o = compile_str("server fn where(): string\n  return route.origin\nstate s = \"\"\nbutton \"w\" press={s = where() else \"\"}\ntext s\n").ok().unwrap();
    let server = o.server.unwrap().0;
    assert!(server.contains("return CTXO()") && server.contains("x-forwarded-host"), "{server}");
    assert_eq!(ids("server fn where(): string\n  return route.url\ntext \"x\"\n"), ["H092"]);
    assert_eq!(ids("server fn where(): string\n  return route.link(\"/a\")\ntext \"x\"\n"), ["H092"]);

    let h = ok("text `${screen.visible} ${screen.focused} ${screen.idle(60000)}`\n");
    assert!(h.contains("`${SC.visible} ${SC.focused} ${SCI(60000)}`"), "{h}");
    assert_eq!(ids("text `${screen.idle(\"1m\")}`\n"), ["H067"]);
    assert_eq!(ids("text `${screen.idle()}`\n"), ["H064"]);
    assert_eq!(ids("state n = 0\ntext `${n * screen.visible}`\n").len(), 1, "a bool");
    // Nothing listens for the pointer in a page that does not ask whether anyone is at it.
    assert!(!ok("text `${screen.visible}`\n").contains("pointermove"));
}

#[test]
fn the_innermost_thing_pressed_hears_the_press() {
    let page = "state n = 0\n";
    // A button of words alone is listened to as it always was.
    let h = ok(&format!("{page}button \"+\" press={{n += 1}}\ntext `${{n}}`\n"));
    assert!(h.contains("O(_1,\"click\",e=>{") && !h.contains("PR("), "{h}");
    // One with things inside, or anything that is not a button, tells presses inside it apart.
    let h = ok(&format!("{page}row press={{n += 1}}\n  button \"-\" press={{n -= 1}}\n  text `${{n}}`\n"));
    assert!(h.contains("PR(_1,e=>{") && h.contains("O(_2,\"click\",e=>{"), "{h}");
    let h = ok(&format!("{page}view \"+\" press={{n += 1}}\ntext `${{n}}`\n"));
    assert!(h.contains("PR(_1,e=>{"), "{h}");
    // Through a component, on its first element.
    let h = ok(&format!("{page}component Card(title: string)\n  column\n    text title\n    slot\nCard title=\"a\" press={{n += 1}}\n  button \"-\" press={{n -= 1}}\ntext `${{n}}`\n"));
    assert!(h.contains("PR(n,e=>{"), "{h}");
    // `presses=` is every press on the element or inside it: a plain listener.
    let h = ok(&format!("{page}view presses={{n += 1}}\n  button \"-\" press={{n -= 1}}\ntext `${{n}}`\n"));
    assert!(h.contains("O(_1,\"click\",e=>{") && !h.contains("PR("), "{h}");
}

#[test]
fn focus_leaves_the_caret_unless_told_to_select() {
    let h = ok("button \"a\" press={focus(\"name\")}\nbutton \"b\" press={focus(\"name\", true)}\ninput id=\"name\"\n");
    assert!(h.contains("UTF(\"name\");") && h.contains("UTF(\"name\",true);"), "{h}");
    assert_eq!(ids("button \"b\" press={focus(\"name\", \"all\")}\n"), ["H067"]);
    assert_eq!(ids("button \"b\" press={focus()}\n"), ["H064"]);
}

#[test]
fn the_page_says_its_language() {
    assert!(ok("text \"x\"\n").contains("<html lang=en>"));
    assert!(ok("app \"A\" lang=\"pt-BR\" scheme=dark\ntext \"x\"\n").contains("<html lang=pt-BR data-scheme=dark>"));
    for bad in ["english", "d", "de_DE", "de-", ""] {
        assert_eq!(ids(&format!("app \"A\" lang=\"{bad}\"\ntext \"x\"\n")), ["H231"], "{bad}");
    }
    // On `root`, `lang`, `dir` and `translate` are HTML's attributes, kept current; not `data-…` values.
    let h = ok("state loc = \"fr\"\nroot lang=loc dir=rtl translate=false\ntext \"x\"\n");
    assert!(
        h.contains("ROH(\"lang\",$loc.v)")
            && h.contains("ROH(\"dir\",\"rtl\")")
            && h.contains("ROH(\"translate\",\"no\")"),
        "{h}"
    );
    // On an element, `translate="no"` is HTML's; a length is CSS's, which moves it.
    let h = ok("text \"Mote\" translate=\"no\"\ntext \"a\" translate=no\ntext \"b\" translate=false\ntext \"c\" translate=\"4px 2px\"\n");
    assert_eq!(h.matches("translate=\"no\"").count(), 3, "{h}");
    assert!(h.contains("translate:4px 2px"), "{h}");
}

#[test]
fn an_iframe_says_what_the_page_in_it_may_do() {
    let h = ok("iframe src=\"https://example.com/\" sandbox=\"allow-scripts allow-forms\" allow=\"fullscreen; camera\" allowfullscreen\n");
    assert!(h.contains("sandbox=\"allow-scripts allow-forms\" allow=\"fullscreen; camera\" allowfullscreen"), "{h}");
    let h = ok("state d = \"<b>x</b>\"\niframe sandbox srcdoc=\"<p class=\\\"a\\\">hi</p>\"\niframe sandbox=\"allow-scripts\" srcdoc=d\n");
    assert!(h.contains("srcdoc=\\\"&lt;p class=&quot;a&quot;>hi"), "{h}");
    // What it holds would run as this page without a sandbox, or with one that gives it the page's origin and scripts.
    assert_eq!(ids("iframe srcdoc=\"<p>x</p>\"\n"), ["H232"]);
    assert_eq!(ids("iframe srcdoc=\"<p>x</p>\" sandbox=\"allow-same-origin allow-scripts\"\n"), ["H232"]);
    assert!(ids("iframe srcdoc=\"<p>x</p>\" sandbox=\"allow-same-origin\"\n").is_empty());
}

#[test]
fn notes_stand_where_the_app_says() {
    let h = ok("app \"A\" toasts=\"top\"\nbutton \"n\" press={toast(\"Saved\")}\n");
    assert!(h.contains("<html lang=en data-toasts=\"top\">"), "{h}");
    let h = ok("app \"A\" scheme=dark toasts=\"bottom centre\"\nbutton \"n\" press={toast(\"Saved\")}\n");
    assert!(h.contains("<html lang=en data-scheme=dark data-toasts=\"bottom center\">"), "{h}");
    assert!(
        !ok("button \"n\" press={toast(\"Saved\")}\n").contains("<html lang=en data-"),
        "unsaid, nothing is written"
    );
    for bad in ["middle", "left", "top bottom", "top left right", ""] {
        assert_eq!(ids(&format!("app \"A\" toasts=\"{bad}\"\ntext \"x\"\n")), ["H047"], "{bad}");
    }
    assert!(says("app \"A\" notes=\"top\"\ntext \"x\"\n").contains("toasts="));
}

#[test]
fn a_conditional_style_takes_a_value_worked_out_when_the_page_runs() {
    let page = "state skin = {hover: \"#123456\", wide: 3}\nstate done = false\n";
    let h = ok(&format!(
        "{page}row\n  hover background=skin.hover outline-width=skin.wide opacity=(done ? 0.5 : 1)\n  text \"x\"\n"
    ));
    // The rule reads a custom property; the element is given it, and keeps it current.
    assert!(h.contains(":hover{background:var(--hover-background)}"), "{h}");
    assert!(h.contains(".style.setProperty(\"--hover-background\",PX($skin.v.hover))"), "{h}");
    assert!(h.contains(".style.setProperty(\"--hover-outline-width\",PX($skin.v.wide))"), "{h}");
    assert!(
        h.contains(":hover{opacity:var(--hover-opacity)}")
            && h.contains("setProperty(\"--hover-opacity\",($done.v?0.5:1))"),
        "{h}"
    );
    // A constant is still a class and nothing else; a role may be computed; other states too.
    let h = ok(&format!("{page}row\n  hover background=card\n  text \"x\"\n"));
    assert!(!h.contains("--hover-background") && h.contains(":hover{background:var(--card)}"), "{h}");
    let h = ok(&format!(
        "{page}row group\n  text \"x\"\n    in hover color=(done ? \"dim\" : \"fg\")\n    phone padding=skin.wide\n"
    ));
    assert!(h.contains("color:var(--in-hover-color)") && h.contains("?\"var(--dim)\":\"var(--fg)\")"), "{h}");
    assert!(
        h.contains("{padding:var(--phone-padding)}") && h.contains("setProperty(\"--phone-padding\",PX($skin.v.wide))"),
        "{h}"
    );
    // What it reads is checked as any value is.
    assert_eq!(ids(&format!("{page}row\n  hover background=skin\n  text \"x\"\n")), ["H069"]);
    assert!(!ids(&format!("{page}row\n  hover background=nope.hover\n  text \"x\"\n")).is_empty());
    assert_eq!(ids(&format!("{page}row\n  hover press={{done = true}}\n  text \"x\"\n")), ["H043"]);
}

#[test]
fn a_markup_let_named_in_an_action_says_what_it_is() {
    let src = "component Line(n: number)\n  state said = \"\"\n  action say\n    said = `${on}`\n  let on = n > 1\n  button \"say\" press=say\n  text said\nLine n=2\n";
    let told = says(src);
    assert!(
        told.contains("H020 `on` is a `let` in the markup")
            && told.contains("`derive on = …`")
            && told.contains("(in the component)"),
        "{told}"
    );
    // In the page too; and a name that is nobody's is still only unknown.
    let told = says("state said = \"\"\naction say\n  said = `${wide}`\ncolumn\n  let wide = said.length > 3\n  button \"say\" press=say\n");
    assert!(told.contains("`wide` is a `let` in the markup") && !told.contains("(in the component)"), "{told}");
    assert!(says("state said = \"\"\naction say\n  said = `${nope}`\nbutton \"say\" press=say\n")
        .contains("unknown name `nope`"));
    // Under it, in the markup, it is seen as before.
    ok("state said = \"abcd\"\ncolumn\n  let wide = said.length > 3\n  text `${wide}`\n");
}

#[test]
fn a_question_mark_that_ends_a_call_is_told_from_one_that_starts_a_choice() {
    let page = "model Room\n  name: string\n  read anyone\nstate s = \"\"\n";
    // `if call()? stmt`: no `:` follows, so the `?` passes the failure on.
    let h = ok(&format!("{page}action a\n  if Room.has({{name: \"den\"}})? s = \"there\"\n  if Room.has({{name: \"den\"}})? return\n  s = \"gone\"\nbutton \"a\" press=a\ntext s\n"));
    assert!(h.contains("$s.v=\"there\""), "{h}");
    // With its `:`, it is a choice, as before; and so inside brackets.
    let h = ok(&format!("{page}state n = 1\naction a\n  if n > 0 ? n > 1 : n < 0 s = \"y\"\n  s = n > 0 ? \"a\" : \"b\"\n  let r = {{k: n > 0 ? 1 : 2}}\nbutton \"a\" press=a\ntext s\n"));
    assert!(h.contains("(($n.v>0)?($n.v>1):($n.v<0))") && h.contains("(($n.v>0)?\"a\":\"b\")"), "{h}");
}

#[test]
fn the_kits_switches_can_be_driven() {
    let page = "state flag = false\nstate row = {muted: false}\naction mute(on: bool)\n  log(on)\n";
    // Two-way as before; `value=` with `change=` is typed, and takes what `change` hands over.
    ok(&format!("{page}Switch on=flag\nCheckbox \"c\" checked=flag\nToggle \"t\" on=flag\n"));
    ok(&format!("{page}Switch value=row.muted change=mute\nCheckbox \"c\" value=row.muted change=mute\nToggle \"t\" value=row.muted change=mute\n"));
    assert_eq!(ids(&format!("{page}Switch value=\"yes\" change=mute\n")), ["H067"]);
}
