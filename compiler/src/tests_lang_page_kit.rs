//! What a large chat app asked for, third batch: language, page and kit.

use crate::build::{compile, compile_str, Mode, Output};

#[allow(dead_code)]
fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

#[allow(dead_code)]
fn ids(src: &str) -> Vec<&'static str> {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.id).collect()
}

#[allow(dead_code)]
fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A program of several files (the first is the entry), built as an app.
fn built(name: &str, files: &[(&str, &str)]) -> Result<Output, String> {
    let dir = std::env::temp_dir().join(format!("mote-slots_page-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (f, src) in files {
        std::fs::write(dir.join(f), src).unwrap();
    }
    let out = compile(&dir.join(files[0].0), Mode::Pwa);
    let _ = std::fs::remove_dir_all(&dir);
    let at = format!("{}/", dir.display());
    out.map_err(|e| e.iter().map(|d| d.human().replace(&at, "").replace("./", "")).collect::<Vec<_>>().join("\n"))
}

#[test]
fn an_angle_bracket_in_agents_mote_is_still_json() {
    let o = built(
        "agentjson",
        &[
            ("app.mote", "state n = 0\naction add\n  n += 1\nbutton \"add\" press=add\ntext n\n"),
            (
                "agents.mote",
                "about \"Open /<workspace>/c/<channel>; a </script> is only words.\"\naction add \"Adds 1 if n < 10.\"\n",
            ),
        ],
    )
    .unwrap();
    let block = o.html.split("id=\"mote-agent\">").nth(1).unwrap().split("</script>").next().unwrap().to_string();
    // JSON has no `\x`: in the page's block a `<` is `\u003c` (so that no `</script>` can end it),
    assert!(!block.contains("\\x") && !block.contains('<'), "{block}");
    assert!(block.contains("Open /\\u003cworkspace>/c/\\u003cchannel>; a \\u003c/script> is only words."), "{block}");
    assert!(block.contains("Adds 1 if n \\u003c 10."), "{block}");
    // and in agent.json it is itself.
    let file = String::from_utf8(o.files.iter().find(|f| f.0 == "agent.json").unwrap().1.clone()).unwrap();
    assert!(
        file.contains("Open /<workspace>/c/<channel>; a </script> is only words.") && !file.contains("\\x"),
        "{file}"
    );
}

const ROWS: &str = "shape Row\n  id: string\n  n: number\nstate rows: Row[] = []\nfn find(id: string): Row?\n  return rows.find(r => r.id == id)\n";

#[test]
fn a_let_written_twice_in_a_block_is_refused() {
    // The second `let` of a block, a `let` of a parameter's name, a `let` of the loop's own name.
    let s = said("state n = 0\nfn f(m: number): number\n  let a = m\n  let a = 2\n  let m = 3\n  for r in [1, 2]\n    let r = 4\n  return a\ntext f(1)\n");
    assert!(s.contains("page.mote:4:3: error[H022]: `a` is declared twice in this block (to change it write `a = …`, with no `let`; or give the second another name)"), "{s}");
    assert!(s.contains("page.mote:5:3: error[H022]: `m` is declared twice in this block"), "{s}");
    assert!(s.contains("page.mote:7:5: error[H022]: `r` is declared twice in this block"), "{s}");
    assert_eq!(s.lines().count(), 3, "{s}");
    // An inner block may have a name an outer one has (and a state's, a fn's); the outer one is back after it.
    let h = ok("state n = 0\nfn f(m: number): number\n  let a = m\n  if m > 1\n    let a = 5\n    let n = a\n    return a + n\n  return a\ntext f(1)\n");
    assert!(h.contains("let $a=$m;if(($m>1)){let $a=5;let $n=$a;"), "{h}");
    // But not while reading the one it hides: JavaScript would read the new one, which is not there yet.
    let s = said("state n = 0\naction go\n  let n = n + 1\n  n = 2\nbutton \"go\" press=go\n");
    assert!(s.contains("page.mote:3:3: error[H022]: this `let n` reads `n`: the new one, which has no value yet (give the new one another name, or write `n = …` to change the one there is)"), "{s}");
    // (A prop is read through the component, so a local may take its name and its value.)
    ok("component C(title: string?)\n  action go\n    let title = title ?? \"none\"\n    log(title)\n  button \"go\" press=go\nC\n");
    // In a handler's block too; and in markup, where an `if`, a `for` or a component's body is the scope.
    let s = said("state n = 0\nbutton \"x\" press={ let b = 1; let b = 2; n = b }\n");
    assert!(s.contains("error[H022]: `b` is declared twice in this block"), "{s}");
    let s = said("state n = 0\nlet a = n + 1\ncolumn\n  let a = n + 2\n  text a\n");
    assert!(s.contains("page.mote:4:3: error[H022]: `a` is declared twice in this part of the markup (a `let` is seen from its line to the end of the `if`, `for` or component it is in: give the second another name)"), "{s}");
    ok("state n = 0\nlet a = n + 1\ntext a\nif n > 0\n  let a = 7\n  text a\nfor q in [1, 2]\n  let a = q\n  text a\n");
}

#[test]
fn leaving_early_tells_the_rest_of_the_block() {
    // `fail(…)?` ends the fn as `return` does: what was none there is not none after it.
    ok(&format!("{ROWS}fn must(id: string): number\n  let r = find(id)\n  if r == none fail(\"no such row\")?\n  return r.n\ntext (must(\"a\") else 0)\n"));
    // On its own line under the `if`, and as the last line of an `else`.
    ok(&format!("{ROWS}fn must(id: string): number\n  let r = find(id)\n  if r == none\n    log(id)\n    fail(\"no such row\")?\n  return r.n\ntext (must(\"a\") else 0)\n"));
    ok(&format!("{ROWS}fn must(id: string): number\n  let r = find(id)\n  if r\n    log(r.n)\n  else\n    fail(\"no such row\")?\n  return r.n\ntext (must(\"a\") else 0)\n"));
    // `continue` and `break` in a loop; a branch whose two halves both leave.
    ok(&format!("{ROWS}fn sum(): number\n  let t = 0\n  for x in rows\n    let q = find(x.id)\n    if q == none continue\n    t += q.n\n  while true\n    let q = find(\"a\")\n    if q == none break\n    t += q.n\n  return t\ntext sum()\n"));
    ok(&format!("{ROWS}fn must(id: string, loud: bool): number\n  let r = find(id)\n  if r == none\n    if loud\n      fail(\"no such row\")?\n    else\n      return 0\n  return r.n\ntext (must(\"a\", true) else 0)\n"));
    // A call that is not `fail` leaves nothing.
    assert_eq!(ids(&format!("{ROWS}fn must(id: string): number\n  let r = find(id)\n  if r == none log(\"gone\")\n  return r.n\ntext must(\"a\")\n")), ["H062"]);
}

/// What the compiler says of a program of several files.
fn project(name: &str, files: &[(&str, &str)]) -> String {
    built(name, files).err().unwrap_or_default()
}

#[test]
fn a_file_fills_a_slot_another_file_owns() {
    let app = "use \"./files.mote\"\nuse \"./calls.mote\"\nstate channel = \"general\"\nstate draft = \"\"\ncomponent Composer(to: string)\n  column\n    slot \"composer.above\" channel=to draft=draft\n    input value=draft\ncolumn\n  slot \"page.top\"\n  Composer to=channel\n  for c in [\"a\", \"b\"]\n    slot \"row.tools\" channel=c\n";
    let files = "state waiting = 0\nfill \"composer.above\"(channel: string, draft: string)\n  text `files for ${channel}: ${waiting}` id=\"tray\"\n  button \"clear\" press={draft = \"\"}\nfill \"page.top\"\n  text \"offline\" id=\"banner\"\n";
    let calls = "fill \"page.top\"\n  text \"a call\" id=\"call-bar\"\nfill \"row.tools\"(channel: string, loud: bool?)\n  button `call ${channel}`\n";
    let o = built("slots", &[("app.mote", app), ("files.mote", files), ("calls.mote", calls)]).unwrap();
    // Each fill is drawn where the slot stands, in the order of `use` then of the lines; a slot in a
    // `for` draws once a row; a prop the fill assigns is written back to what the slot gave.
    let h = &o.html;
    assert!(h.find("id=\\\"banner\\\"").or(h.find("banner")).unwrap() < h.find("call-bar").unwrap(), "{h}");
    assert!(h.contains("files for ") && h.contains("draft$:"), "{h}");
    // A slot that gives less than a fill takes; a fill for a slot nobody wrote; a fill in a component.
    let s = project("slots2", &[("app.mote", "use \"./f.mote\"\ncolumn\n  slot \"top\"\n"), ("f.mote", "fill \"top\"(channel: string)\n  text channel\nfill \"nowhere\"\n  text \"x\"\ncomponent C\n  fill \"top\"\n    text \"y\"\n  text \"c\"\n")]);
    assert!(s.contains("app.mote:3:3: error[H072]: `slot \"top\"` gives no `channel`, which the fill at f.mote:1 takes (give it here (`slot \"top\" channel=…`), or make the fill's prop optional: `T?`)"), "{s}");
    assert!(s.contains("f.mote:3:1: error[H048]: `fill \"nowhere\"`: no `slot \"nowhere\"` is written anywhere in the program (write `slot \"nowhere\"` where this should be drawn)"), "{s}");
    assert!(s.contains("f.mote:6:3: error[H048]: `fill \"top\"` is written inside a component"), "{s}");
    // What the slot gives is checked against the fill's types, at the slot.
    let s = project(
        "slots3",
        &[
            ("app.mote", "use \"./f.mote\"\ncolumn\n  slot \"top\" n=\"three\"\n"),
            ("f.mote", "fill \"top\"(n: number)\n  text n\n"),
        ],
    );
    assert!(s.contains("app.mote:3:14: error[H067]: prop `n` is number, not string"), "{s}");
    // A slot nobody fills draws nothing, and is no error.
    ok("column\n  slot \"empty\" a=1\n  text \"x\"\n");
}

#[test]
fn a_lambda_starts_an_action_that_waits_and_wait_takes_a_promise() {
    let page = "state got = \"\"\nstate n = 0\nstate win: json = none\naction heard(v: string)\n  got = net.text(v) else \"none\"\n";
    // `x => heard(x)`: the action is begun, not waited for; the `=>` gives none.
    let h = ok(&format!("{page}action go\n  [\"a\", \"b\"].forEach(x => heard(x))\n  win.addEventListener(\"paste\", e => heard(e.type))\nbutton \"go\" press=go\ntext got\n"));
    assert!(h.contains("forEach((($x)=>{$heard($x)}))") && h.contains("(($e)=>{$heard($e.type)})"), "{h}");
    // Anything else that waits in a `=>` is still refused, and so is a binding that would start one.
    assert_eq!(ids(&format!("{page}action go\n  let xs = [\"a\"].map(x => net.text(x) else \"\")\n  got = xs.join(\"\")\nbutton \"go\" press=go\n")), ["H082"]);
    assert_eq!(ids(&format!("{page}text [\"a\"].map(x => heard(x)).length\n")), ["H030"]);
    // `wait(p)`: what a promise in a `json` value comes to; it can fail, and it makes its action wait.
    let h = ok(&format!("{page}action read\n  let t = wait(win.navigator.clipboard.readText()) else \"\"\n  got = t\n  n = wait(win.Promise.resolve(41))? + 1\nbutton \"read\" press=read\ntext got\ntext n\n"));
    assert!(
        h.contains("return AC($read,async()=>") && h.contains("return (await ($win.v.navigator.clipboard.readText()))"),
        "{h}"
    );
    assert_eq!(ids(&format!("{page}action read\n  got = wait(win.x)\nbutton \"read\" press=read\n")), ["H081"]);
    assert_eq!(ids(&format!("{page}text (wait(win.x) else \"\")\n")), ["H082"]);
    assert_eq!(
        ids(&format!("{page}action read\n  got = wait(win.x, 2) else \"\"\nbutton \"read\" press=read\n")),
        ["H064"]
    );
    // An action that calls one that waits through `wait` waits too.
    let h =
        ok(&format!("{page}action a\n  n = wait(win.p)?\naction b\n  a()\n  n += 1\nbutton \"b\" press=b\ntext n\n"));
    assert!(h.contains("(await $a())"), "{h}");
}

#[test]
fn forward_is_the_other_half_of_back() {
    let h = ok("button \"back\" press=back()\nbutton \"on\" press=forward()\n");
    assert!(h.contains("history.back()") && h.contains("history.forward()"), "{h}");
    // (A program's own `forward` is its own.)
    let h = ok("state n = 0\naction forward\n  n += 1\nbutton \"on\" press=forward\ntext n\n");
    assert!(!h.contains("history.forward()"), "{h}");
}

#[test]
fn an_icon_takes_a_name_that_is_a_value() {
    let h = ok("component Head(glyph: string)\n  icon glyph size=16\nstate tab = icon(\"hash\")\nHead glyph=tab\nHead glyph=icon(\"lock\")\nicon \"camera\"\nbutton \"x\" press={tab = icon(\"at-sign\")}\n");
    // The icons named with `icon(…)` are in the page once, as a table; one written out is in the markup only.
    assert!(h.contains("ICS({\"at-sign\":") && h.contains(",\"hash\":") && h.contains(",\"lock\":"), "{h}");
    assert!(!h.contains("\"camera\":") && h.contains("E(()=>IC(_"), "{h}");
    // A page with no icon that takes a value has no table and no runtime for one.
    let h = ok("state n = icon(\"hash\")\ntext n\nicon \"camera\"\nbutton \"x\" press={n = \"\"}\n");
    assert!(!h.contains("ICS(") && !h.contains("stroke-dasharray"), "{h}");
    // `icon(…)` is checked like the tag's name.
    let s = said("state n = icon(\"camra\")\nicon n\n");
    assert!(s.contains("error[H045]: no icon is called `camra` (there is: camera, car)"), "{s}");
    let s = said("state n = \"x\"\nstate m = icon(n)\nicon m\n");
    assert!(s.contains("error[H045]: `icon(…)` takes an icon's name in quotes"), "{s}");
}

#[test]
fn a_handler_is_told_where_and_an_action_reaches_what_it_made_appear() {
    let page = "state ns = [1, 2]\nstate say = \"\"\nstate open = false\nstate box: element? = none\n";
    // `el.from()`, `el.at(x, y)`: {id, row, data}; `el.row(list, key)`: an element, for the other calls.
    let h = ok(&format!("{page}action keyed(k: string)\n  let at = el.from()\n  say = `${{k}} ${{at.row}} ${{at.id}} ${{at.data.kind}}`\n  say = el.at(10, 20).row\n  let r = el.row(\"list\", \"m1\")\n  el.scrollTo(\"list\", el.rect(r, \"list\").y)\n  el.focus(r)\n  scroll(r, {{block: \"center\"}})\ncolumn id=\"list\" key=keyed\n  for n in ns key=`m${{n}}`\n    text n\ntext say\n"));
    assert!(
        h.contains("ELW()") && h.contains("ELA(10,20)") && h.contains("ELR(document.getElementById(\"list\"),\"m1\")"),
        "{h}"
    );
    assert_eq!(ids(&format!("{page}action a\n  say = el.from().nothing\nbutton \"a\" press=a\n")), ["H063"]);
    assert_eq!(ids(&format!("{page}action a\n  say = el.at(1).row\nbutton \"a\" press=a\n")), ["H064"]);
    assert_eq!(ids(&format!("{page}action a\n  say = el.from(1).row\nbutton \"a\" press=a\n")), ["H064"]);
    // What is done by id waits for the element (`UTW`); a ref and a read are as they were.
    let h = ok(&format!("{page}action a\n  open = true\n  el.focus(\"f\")\n  el.select(\"f\", 1, 2)\n  el.focus(box)\n  say = `${{el.width(\"f\")}}`\nbutton \"a\" press=a\nif open\n  input id=\"f\" ref=box\n"));
    assert!(h.contains("UTW(\"f\",n=>n?.focus())") && h.contains("UTW(\"f\",n=>CAT(n,1,2))"), "{h}");
    assert!(h.contains("$box.v?.focus()") && h.contains("document.getElementById(\"f\")?.clientWidth"), "{h}");
    // `drawn()` makes its action wait.
    let h = ok(&format!("{page}action a\n  open = true\n  drawn()\n  say = `${{el.width(\"f\")}}`\nbutton \"a\" press=a\nif open\n  input id=\"f\"\n"));
    assert!(h.contains("AC($a,async()=>{$open.v=true;(await DRW());"), "{h}");
    assert_eq!(ids(&format!("{page}text (drawn() ?? \"\")\n")), ["H082"]);
}

#[test]
fn files_over_the_window_and_the_page_is_not_left() {
    // `screen.filesOver` is a bool the page follows, and brings the guard against being left for a file.
    let h = ok("if screen.filesOver\n  text \"Drop here\"\n");
    assert!(h.contains("SC.filesOver") && h.contains("dropEffect=\"none\""), "{h}");
    // So does a `drop=`; a page with neither has no such listener.
    let h = ok("state n = \"\"\nbox drop={n = it.name}\ntext n\n");
    assert!(h.contains("dropEffect=\"none\""), "{h}");
    let h = ok("state n = 0\nbutton \"x\" press={n += 1}\ntext (screen.visible ? n : 0)\n");
    assert!(!h.contains("dropEffect"), "{h}");
    assert_eq!(ids("text screen.filesOver.length\n"), ["H063"]);
    // `pastefiles=`: a paste that carries files, a field inside too (the runtime's `PST`, told so).
    let h = ok("state n = \"\"\ncolumn pastefiles={n = it.files[0].name}\n  textarea value=n\n");
    assert!(h.contains("},1);"), "{h}");
}

#[test]
fn net_online_is_the_pages_to_follow() {
    let h = ok("if !net.online\n  text \"No connection\"\n");
    assert!(h.contains("NO()") && h.contains("addEventListener(\"offline\""), "{h}");
    assert_eq!(ids("text net.online.length\n"), ["H063"]);
    // (A program's own `net` is its own.)
    ok("state net = {online: 3}\ntext net.online\nbutton \"x\" press={net.online += 1}\n");
}

#[test]
fn bit_operators_bind_tighter_than_comparisons() {
    let h = ok("fn f(a: number, b: number): number\n  if a & 1 == 0 return a >>> 1\n  return (a ^ b) & 0xff | ~b << 2 + 1\ntext f(6, 3)\n");
    // `a & 1 == 0` is `(a & 1) == 0`; shifts bind looser than `+`; `|` loosest of the six; `0xff` is 255.
    assert!(h.contains("if(((($a&1)===0)))") || h.contains("if((($a&1)===0))"), "{h}");
    assert!(h.contains("return ($a>>>1)") && h.contains("return ((($a^$b)&255)|((~$b)<<(2+1)))"), "{h}");
    // They are for numbers, as arithmetic is.
    assert_eq!(ids("fn f(a: string): number\n  return a & 1\ntext f(\"x\")\n"), ["H065"]);
    assert_eq!(ids("fn f(a: string): number\n  return ~a\ntext f(\"x\")\n"), ["H065"]);
    // After a `?`, an operator goes on: `count()? & 1`.
    ok("fn n(): number\n  return Number(\"3\")\nfn f(): number\n  let c = n() | 4\n  return c << 1\ntext f()\n");
}

#[test]
fn a_backtick_in_a_raw_string_is_a_backtick() {
    let h = ok("fn strip(s: string): string\n  let clean = re.replace(s, r\"[*`~]+\", \"\")\n  for w in clean.split(\" \")\n    log(w)\n  return clean\ntext strip(\"a`b\")\ntext `a ${re.replace(\"x`\", r\"[`]\", \"\")} b`\n");
    assert!(h.contains("[*`~]+"), "{h}");
}

#[test]
fn a_loop_in_a_fn_counts_its_turns() {
    // `for x, i in xs` in a fn and an action, as in markup; `continue` counts; `i` is a number.
    let h = ok("state said = \"\"\nfn numbered(xs: string[]): string[]\n  let out: string[] = []\n  for x, i in xs\n    if x == \"\" continue\n    out.push(`${i + 1}. ${x}`)\n  return out\naction go\n  for w, at in [\"a\", \"b\"]\n    said = `${said}${at}${w}`\nbutton \"go\" press=go\ntext numbered([\"a\"]).join(\" \")\ntext said\n");
    assert!(h.contains("+=1;let $i=$i$4_7;"), "{h}");
    assert_eq!(
        ids("fn f(xs: string[]): string\n  for x, i in xs\n    return i.toUpperCase()\n  return \"\"\ntext f([])\n"),
        ["H063"]
    );
    // The index is the loop's own name: a second `let` of it is refused, and an outer `i` is untouched.
    assert_eq!(ids("fn f(xs: string[]): number\n  for x, i in xs\n    let i = 2\n  return 0\ntext f([])\n"), ["H022"]);
    ok("fn f(xs: string[]): number\n  let i = 10\n  for x, i in xs\n    log(x, i)\n  for y, i in xs\n    log(y, i)\n  return i\ntext f([])\n");
}

#[test]
fn url_takes_an_address_apart() {
    let h = ok("fn told(a: string): string\n  let u = url.parse(a)?\n  return `${u.host}:${u.port}${u.path} ${u.query.q}`\ntext (told(\"https://example.com/x\") else \"bad\")\ntext url.encode(\"a b\")\ntext (url.decode(\"a%20b\") else \"\")\ntext url.build({host: \"example.com\", query: {q: 1}})\ntext url.form({a: 1})\n");
    assert!(h.contains("UR.parse($a)") && h.contains("UR.encode(\"a b\")") && h.contains("UR.build("), "{h}");
    // What can fail meets `else` or `?`; the parts are typed; the names are checked.
    assert_eq!(ids("text url.decode(\"a%20b\")\n"), ["H081"]);
    assert_eq!(
        ids("fn f(a: string): number\n  let u = url.parse(a)?\n  return u.port.length\ntext (f(\"x\") else 0)\n"),
        ["H063"]
    );
    assert_eq!(ids("text url.build({path: \"/x\"})\n"), ["H067"]);
    assert_eq!(ids("text url.encode(3)\n"), ["H067"]);
    assert_eq!(ids("text url.host(\"x\")\n"), ["H063"]);
    // (A program's own `url` is its own.)
    ok("state url = \"https://example.com\"\ntext url.length\ninput value=url\n");
}

#[test]
fn styles_and_attributes_take_their_own_words() {
    // `lines=2`; a property that begins with a hyphen; a number on it as on the property without its prefix.
    let h = ok("text \"long\" lines=2\ntext \"p\" -webkit-text-stroke-width=1 -webkit-line-clamp=3\n");
    assert!(
        h.contains("-webkit-line-clamp:2") && h.contains("line-clamp:2") && h.contains("display:-webkit-box"),
        "{h}"
    );
    assert!(h.contains("-webkit-box-orient:vertical") && h.contains("overflow:hidden"), "{h}");
    assert!(h.contains("-webkit-text-stroke-width:1px") && h.contains("-webkit-line-clamp:3"), "{h}");
    // A style's word beside an action or a fn of that name, on an element, a conditional line and a component.
    let h = ok("state n = 0\naction wrap\n  n += 1\nfn center(): number\n  return 1\ncomponent Chips\n  row\n    slot\nrow flex-wrap=wrap justify-content=center\n  hover align-items=center\n  Chips flex-wrap=wrap\n    text n\nbutton \"w\" press=wrap\ntext center()\n");
    assert!(
        h.contains("flex-wrap:wrap") && h.contains("justify-content:center") && h.contains("align-items:center"),
        "{h}"
    );
    assert!(h.contains("n.style.setProperty(\"flex-wrap\",\"wrap\",\"important\")"), "{h}");
    // (A state of that name is still the state, as it was; and a fn is still no attribute's value.)
    assert_eq!(ids("fn tip(): string\n  return \"x\"\nbutton \"b\" title=tip\n"), ["H069"]);
    // HTML's own attributes and their words; `none` is a word of `preload`.
    let h = ok("audio src=\"a.wav\" preload=none controls\ninput inputmode=numeric enterkeyhint=send autocapitalize=none autocorrect=off spellcheck=false\nimg src=\"a.png\" alt=\"\" decoding=async fetchpriority=low loading=lazy\nlink \"get\" href=\"/a\" download=\"a.txt\" lang=\"en\" dir=ltr\n");
    for a in [
        "preload=\"none\"",
        "inputmode=\"numeric\"",
        "enterkeyhint=\"send\"",
        "autocapitalize=\"none\"",
        "spellcheck=\"false\"",
        "decoding=\"async\"",
        "fetchpriority=\"low\"",
        "download=\"a.txt\"",
        "dir=\"ltr\"",
    ] {
        assert!(h.contains(a), "{a}\n{h}");
    }
    assert_eq!(ids("audio src=\"a.wav\" preloading=none\n"), ["H041"]);
}

#[test]
fn what_is_not_a_prop_goes_where_it_can_be_pressed() {
    // A first element that is a form taking no room: the first element inside it takes the rest.
    let h = ok("component Close(press: () => none)\n  form method=dialog display=contents\n    button type=submit press=press\n      slot\nstate n = 0\nClose \"x\" id=\"yes\" press={n += 1}\ntext n\n");
    assert!(h.contains("p.$((f.firstElementChild?.firstElementChild??f.firstElementChild))"), "{h}");
    let h = ok("component Plain\n  row display=contents\n    slot\nPlain id=\"p\"\n  text \"x\"\nbutton \"b\" press={log(1)}\n");
    assert!(h.contains("p.$(f.firstElementChild)"), "{h}");
    // The kit's wrappers, and its Select with `items=`: a native select with the same choices.
    let h = ok("state v = \"a\"\nSelect value=v items=[{value: \"a\", label: \"A\"}]\n");
    assert!(h.contains("el(\"option\",") && h.contains("p.items?.()??[]"), "{}", h.len());
}

#[test]
fn a_check_takes_in_and_a_one_line_if_keeps_its_else() {
    // `check kind in [...]`, as a rule has it.
    let h = ok("local model Block\n  kind: string\n  n: number = 0\n  check kind in [\"text\", \"todo\"] && n >= 0 else \"no such kind\"\nresource blocks: Block[] = Block.find({}) else []\nfor b in blocks\n  text b.kind\n");
    assert!(h.contains("[\"text\",\"todo\"].includes($row.kind)"), "{}", &h[h.len().saturating_sub(3000)..]);
    assert!(
        said("local model Block\n  kind: string\n  check kind in 3\ntext \"x\"\n").contains("error["),
        "a number has no includes"
    );
    // On one line an `else` is the `if`'s: a call that can fail there is told what to write.
    let page = "fn risky(n: number): number\n  if n < 0 fail(\"no\")?\n  return n\nstate got = 0\n";
    let s =
        said(&format!("{page}action go(p: number)\n  if p > 0 risky(p) else p\nbutton \"go\" press=go(1)\ntext got\n"));
    assert!(s.contains("error[H081]: `risky(…)` can fail (the `else` on this line is the `if`'s, not the call's: put the call, with its own `else fallback` (or `?`), on a line of its own under the `if`)"), "{s}");
    ok(&format!("{page}action go(p: number)\n  if p > 1\n    got = risky(p) else p\n  else\n    got = p\nbutton \"go\" press=go(1)\ntext got\n"));
    // (Anywhere else the message is as it was.)
    let s = said(&format!("{page}action go(p: number)\n  if p > 0 risky(p)\nbutton \"go\" press=go(1)\ntext got\n"));
    assert!(s.contains("can fail (add `else fallback`, or `?`"), "{s}");
}

#[test]
fn a_pointer_says_which_it_is_and_a_pinch_is_an_event() {
    let h = ok("state said = \"\"\nstate zoom = 1\naction down(p: {id: number, type: string, primary: bool})\n  said = `${p.type} ${p.id} ${p.primary}`\naction pinched(p: {scale: number, x: number, y: number, done: bool})\n  if p.done zoom = zoom * p.scale\nbox pointerdown=down pinch=pinched\nbox pinch={zoom = it.scale}\ntext `${said} ${zoom}`\n");
    assert!(h.contains("PN(_") && h.contains("touchAction=\"none\"") && h.contains("id:a.pointerId??0"), "{}", h.len());
    assert_eq!(
        ids("state z = \"\"\naction pinched(p: {scale: string})\n  z = p.scale\nbox pinch=pinched\ntext z\n"),
        ["H067"]
    );
    assert_eq!(ids("state z = 0\nbox pinch={z = it.angle}\ntext z\n"), ["H063"]);
}
