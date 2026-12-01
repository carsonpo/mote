//! What a large chat app asked for, second batch: names across files, the kit's own names,
//! and the rest as each was built.

use crate::build::{compile, compile_str, Mode};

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

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A program of several files (the first is the entry), and what the compiler says of it.
fn project(name: &str, files: &[(&str, &str)]) -> String {
    let dir = std::env::temp_dir().join(format!("mote-zone_lang_page-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (f, src) in files {
        std::fs::write(dir.join(f), src).unwrap();
    }
    let out = compile(&dir.join(files[0].0), Mode::Single);
    let _ = std::fs::remove_dir_all(&dir);
    let at = format!("{}/", dir.display());
    out.err()
        .unwrap_or_default()
        .iter()
        .map(|d| d.human().replace(&at, "").replace("./", ""))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_name_two_files_declare_is_said_with_both_places() {
    let app = "use \"./lib.mote\"\nuse \"./extras.mote\"\ntext clockOf(1)\n";
    let lib = "fn clockOf(at: number) = `${at}`\nstate open = false\nshape Vote\n  n: number\ncomponent Face\n  text \"a\"\nresource feed = net.get(\"/x\") else none\n";
    let extras = "fn clockOf(h: string, m: string): number\n  return 1\naction open\n  log(1)\nmodel Vote\n  n: number\ncomponent Face\n  text \"b\"\nderive feed = 2\n";
    let got = project("twice", &[("app.mote", app), ("lib.mote", lib), ("extras.mote", extras)]);
    for line in [
        "extras.mote:1:1: error[H022]: `clockOf` is declared twice: a fn here, and a fn at lib.mote:1 (",
        "extras.mote:3:1: error[H022]: `open` is declared twice: an action here, and a state at lib.mote:2",
        "extras.mote:5:1: error[H022]: `Vote` is declared twice: a model here, and a shape at lib.mote:3",
        "extras.mote:7:1: error[H022]: `Face` is declared twice: a component here, and a component at lib.mote:5",
        "extras.mote:9:1: error[H022]: `feed` is declared twice: a derive here, and a resource at lib.mote:7",
    ] {
        assert!(got.contains(line), "{line}\n{got}");
    }
    // Said once each, not again in the older words.
    assert_eq!(got.matches("is declared twice").count(), 5, "{got}");
    assert!(got.contains("rename one of the two"), "{got}");
    // The call in app.mote fits one declaration and not the other: nothing is said of it.
    assert!(!got.contains("H064"), "{got}");
    // In one file too, and a component's own names are its own.
    assert!(said("state n = 0\nfn n() = 1\ntext `${n}`\n").contains("a fn here, and a state at page.mote:1"));
    ok("fn label() = \"a\"\ncomponent A\n  fn label() = \"b\"\n  text label()\ncomponent B\n  fn label() = \"c\"\n  text label()\nA\nB\ntext label()\n");
}

#[test]
fn a_kit_component_keeps_its_own_names() {
    // The kit's Calendar has a `fn picked`; the page's action of that name waits. Each is its own.
    let h = ok("server fn save(d: string): string\n  return d\ncomponent DayJump\n  state got = \"\"\n  action picked(day: string)\n    got = save(day)?\n  Calendar\n  text got\nDayJump\n");
    assert!(h.contains("RPC(\"save\""), "{h}");
    // At the top of the page as well, and a fn the back end keeps does not make the kit's the back end's.
    ok("server fn save(d: string): string\n  return d\nstate got = \"\"\naction picked(day: string)\n  got = save(day)?\nCalendar\nbutton \"go\" press=picked(\"x\")\ntext got\n");
}

#[test]
fn a_model_and_a_component_may_share_a_name() {
    // The kit has a `Command`; so may the program, as a model, kept current.
    let src = "model Command\n  name: string\n  read, add anyone\nlive cmds: Command[] = Command.find({}) else []\naction add\n  Command.add({name: \"shrug\"})?\nfor c in cmds\n  text c.name\nCommand\n  button \"add\" press=add\n";
    let h = ok(src);
    assert!(h.contains("LV(") && h.contains("\"Command.find\""), "{h}");
    // And a component of the page's own.
    ok("model Note\n  title: string\n  read anyone\nresource notes: Note[] = Note.find({}) else []\ncomponent Note(title: string)\n  text title\nfor n in notes\n  Note title=n.title\n");
}

/// The back end's JavaScript of a program.
fn server(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.server.map(|s| s.0).unwrap_or_default(),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

#[test]
fn a_request_says_how_it_meets_redirects_and_may_refuse_the_inside() {
    let page = "action go\n  log(look(\"http://example.com\") else \"\")\nbutton \"go\" press=go\n";
    // On the back end: its own `send`, which leads the request itself when `public: true`.
    let s = server(&format!("server fn look(url: string): string\n  let a = net.send(\"GET\", url, {{public: true, redirect: \"manual\", allow: [\"wiki.corp\"], max: 65536, timeout: 5000}})?\n  let where = net.lookup(\"example.com\")?\n  if !net.public(where[0]) return \"\"\n  return a.location + a.url\n{page}"));
    assert!(s.contains("NSS(\"GET\",$url,{\"public\":true,\"redirect\":\"manual\""), "{s}");
    assert!(s.contains("(await NLK(\"example.com\"))") && s.contains("NPB($where[0])"), "{s}");
    assert!(s.contains("checkServerIdentity"), "{s}");
    // In the page: `redirect` and the answer's `url`, as fetch has them; the rest is the back end's.
    let h = ok("state at = \"\"\naction go\n  let a = net.send(\"GET\", \"/x\", {redirect: \"error\"})?\n  at = a.url + a.location\nbutton \"go\" press=go\ntext at\n");
    assert!(h.contains("NSD(\"GET\",\"/x\",{\"redirect\":\"error\"})"), "{h}");
    let bad = |opts: &str| {
        said(&format!("state at = \"\"\naction go\n  let a = net.send(\"GET\", \"/x\", {opts})?\n  at = a.url\nbutton \"go\" press=go\ntext at\n"))
    };
    assert!(bad("{public: true}").contains("H092]: `public` is the back end's"), "{}", bad("{public: true}"));
    assert!(bad("{allow: [\"a\"]}").contains("H092"));
    assert!(bad("{redirect: \"sideways\"}").contains("H064]: `redirect: \"sideways\"` is not a way to meet a redirect"));
    assert!(bad("{redirect: 3}").contains("H06"), "{}", bad("{redirect: 3}"));
    let lookup =
        said("state at = \"\"\naction go\n  at = (net.lookup(\"example.com\")?)[0]\nbutton \"go\" press=go\ntext at\n");
    assert!(lookup.contains("H092]: `net.lookup` is the back end's"), "{lookup}");
    assert!(said(&format!("server fn look(url: string): string\n  return net.lookup(3)?[0]\n{page}")).contains("H06"));
    assert!(said(&format!("server fn look(url: string): string\n  net.resolve(url)?\n  return \"\"\n{page}"))
        .contains("and on the back end lookup, public"));
}

#[test]
fn a_moment_in_a_zone_and_a_language() {
    // With nothing asked, the browser's own line, as before; with options, the runtime's part.
    let h = ok("state at = 0\nstate zone = \"Asia/Tokyo\"\ntext time.clock(at)\ntext time.clock(at, {zone, lang: \"de\", hours: 24})\ntext time.date(at, {zone, style: \"long\"})\nbutton \"x\" press={at = now()}\n");
    assert!(
        h.contains("toLocaleTimeString([],")
            && h.contains("TIC($at.v,{\"zone\":$zone.v,\"lang\":\"de\",\"hours\":24})"),
        "{h}"
    );
    assert!(h.contains("TID($at.v,{\"zone\":$zone.v,\"style\":\"long\"})"), "{h}");
    // Parts are numbers; `of` takes them back with some changed; `read` may give none.
    let h = ok("state at = 0\nfn nine(from: number, z: string): number\n  let p = time.parts(from, z)\n  return time.of({...p, day: p.day + 1, hour: 9, minute: 0}, z)\ntext time.stamp(nine(at, time.zone()))\ntext `${time.read(\"2026-11-12T09:00\") ?? 0} ${time.startOf(at, \"week\", {first: 1})} ${time.endOf(at, \"day\")} ${time.add(at, {days: 1})} ${time.weekStart()} ${time.zones().length} ${time.words(at, {from: at})}`\nbutton \"x\" press={at = now()}\n");
    for call in
        ["TIP($from,$z)", "TIO({...$p,", "TSTP(", "TIZ()", "TIG(", "TIS(", "TIE(", "TIA(", "TIW()", "TIL()", "TIR("]
    {
        assert!(h.contains(call), "{call}\n{h}");
    }
    let bad = |e: &str| said(&format!("state at = 0\ntext `${{{e}}}`\nbutton \"x\" press={{at = now()}}\n"));
    assert!(bad("time.clock(at, {hours: 13})").contains("H064]: `hours: 13`: a clock has 12 hours or 24"));
    assert!(bad("time.date(at, {style: \"fancy\"})").contains("is not a way to write a date"));
    assert!(bad("time.startOf(at, \"fortnight\")").contains("`\"fortnight\"` is not a unit of time"));
    assert!(bad("time.clock(at, {zone: 9})").contains("H06"));
    assert!(bad("time.parts(\"today\")").contains("H06"));
    assert!(bad("time.parts(at).month.length").contains("H0"));
    assert!(bad("time.read(\"2026-11-12\") + 1").contains("H0"), "{}", bad("time.read(\"2026-11-12\") + 1"));
    assert!(bad("time.nope(at)").contains(
        "time has clock, date, words, parts, of, add, next, startOf, endOf, stamp, read, zone, zones, weekStart"
    ));
    // The back end has no reader: the zone is said there, and `time.zone()` is the page's.
    let page = "action go\n  log(f(1) else \"\")\nbutton \"go\" press=go\n";
    let s = server(&format!("server fn f(at: number): string\n  return time.clock(at, {{zone: \"UTC\"}}) + time.date(at, {{zone: \"UTC\"}}) + time.stamp(at, \"UTC\")\n{page}"));
    assert!(
        s.contains("TIC($at,{\"zone\":\"UTC\"})") && s.contains("TID($at,") && s.contains("Intl.DateTimeFormat"),
        "{s}"
    );
    let back = |e: &str| said(&format!("server fn f(at: number): string\n  return `${{{e}}}`\n{page}"));
    assert!(
        back("time.clock(at)").contains("H064]: on the back end `time.clock` needs its zone"),
        "{}",
        back("time.clock(at)")
    );
    assert!(back("time.date(at, {lang: \"de\"})").contains("needs its zone"));
    assert!(back("time.parts(at).hour").contains("needs its zone"));
    assert!(back("time.startOf(at, \"day\")").contains("needs its zone"));
    assert!(back("time.zone()").contains("H092]: `time.zone()` is the reader's device's"));
    assert_eq!(back("time.words(at, {from: at})"), "");
}

#[test]
fn values_of_the_whole_page_and_lines_that_ask_about_them() {
    let h = ok("state density = \"cozy\"\nstate brand = \"#f06\"\nroot density=density var-brand=brand zoom=1.1 font-size=18 motion=\"less\"\ncolumn padding=8\n  in root[density=compact] padding=2 gap=(density.length)\n  in root[contrast] outline=\"2px solid\"\n  text \"x\" color=\"var(--brand)\" transition=\"opacity 1s\"\n    still transition=none\n  text `${screen.still}`\nbutton \"c\" press={density = \"compact\"}\n");
    // On the root: a value, a variable, a style of its own (pixels where a length goes).
    for js in [
        "ROA(\"density\",$density.v)",
        "ROS(\"--brand\",$brand.v)",
        "ROS(\"zoom\",1.1)",
        "ROS(\"font-size\",PX(18))",
        "ROA(\"motion\",\"less\")",
    ] {
        assert!(h.contains(js), "{js}\n{h}");
    }
    // Asked about in CSS, by lines of any element; a worked-out value goes through a property of the element's.
    assert!(h.contains(":root[data-density=\"compact\"] ._") && h.contains("{padding:2px}"), "{h}");
    assert!(h.contains(":root[data-contrast] ._"), "{h}");
    assert!(h.contains("var(--root-density-compact-gap)"), "{h}");
    // Less motion: the system's wish unless the page says full, or the page's own; and `still` lines.
    assert!(
        h.contains(
            "@media(prefers-reduced-motion:reduce){:root:not([data-motion=full]) *{animation-duration:.01ms!important"
        ),
        "{h}"
    );
    assert!(h.contains(":root[data-motion=less] ._") && h.contains("{transition:none}"), "{h}");
    assert!(h.contains("SC.still"), "{h}");
    // A page with nothing that moves carries none of it.
    assert!(!ok("state n = 0\nbutton `${n}` press={n += 1}\n").contains("prefers-reduced-motion"));
    assert!(said("root density=\"x\"\n  text \"under\"\ntext \"a\"\n")
        .contains("H043]: `root` sets values of the whole page"));
    assert!(said("state n = 0\nroot press={n += 1}\ntext `${n}`\n")
        .contains("H043]: `root` takes values, and `press` is not one"));
    assert!(said("root motion=\"slow\"\ntext \"a\"\n").contains("is not a say about motion"));
    assert!(said("component A\n  root density=\"x\"\n  text \"a\"\nA\n")
        .contains("`root` is not written inside a component"));
    assert!(said("text \"a\"\n  in root[density=compact] press=3\n").contains("H0"));
}

#[test]
fn a_popover_and_a_dialog_close_by_a_call() {
    let h = ok("state open = false\naction save\n  let t = net.text(\"/x\") else \"\"\n  close()\nbutton \"who\"\n  popover id=\"card\"\n    button \"x\" press={close()}\n    button \"save\" press=save\nbutton \"out\" press={close(\"card\")}\ndialog open=open\n  button \"done\" press={close()}\n");
    assert!(h.contains("CL();") && h.contains("CL(\"card\")") && h.contains(":popover-open,dialog[open]"), "{h}");
    // A program's own `close` is its own.
    let h = ok("state n = 0\naction close\n  n = 0\nbutton `${n}` press=close\nbutton \"x\" press={close()}\n");
    assert!(h.contains("$close()") && !h.contains("CL("), "{h}");
    assert!(said("button \"x\" press={close(1)}\n").contains("H06"));
    assert!(said("button \"x\" press={close(\"a\", \"b\")}\n").contains("H064]: `close` takes an id, or nothing"));
}

#[test]
fn links_stay_in_a_program_that_keeps_its_own_place() {
    // No `route` blocks: the program reads `route.path` (or calls `go`), and its links are the page's own.
    let h = ok("state room = \"general\"\ntext route.path\nlink \"Scheduled\" href=\"/scheduled\"\nlink \"Room\" href=`/c/${room}`\nlink \"File\" href=\"/file/abc\"\nlink \"Export\" href=\"/export.zip\" download=\"x.zip\"\nlink \"Tab\" href=`/print/${room}` target=\"_blank\"\nbutton \"x\" press={room = \"random\"}\n");
    assert!(h.contains("#/scheduled"), "{h}");
    assert!(h.contains("HR(`/c/${$room.v}`)"), "{h}");
    assert!(h.contains("/file/abc") && !h.contains("#/file/abc"), "{h}");
    assert!(h.contains("/export.zip") && !h.contains("#/export.zip"), "{h}");
    assert!(h.contains("A(_") && h.contains("\"href\",`/print/${$room.v}`)"), "{h}");
    let h = ok("state n = 0\nlink \"Later\" href=\"/later\"\nbutton \"go\" press={go(\"/x\")}\n");
    assert!(h.contains("#/later"), "{h}");
    // A program with no routing of its own: a path is a path (another page of the site).
    let h = ok("link \"About\" href=\"/about\"\n");
    assert!(h.contains("href=\"/about\""), "{h}");
}

#[test]
fn a_failure_made_on_purpose_is_kept_for_the_page() {
    // An action that fails without waiting keeps its failure, as one that waits does.
    let h = ok("state when = \"\"\nstate n = 0\naction schedule\n  if when == \"\" fail(\"say when\")?\n  n += 1\ninput value=when\nbutton \"go\" press=schedule\ntext (failure(schedule) ?? `${n}`)\n");
    assert!(h.contains("function $schedule(){return ACS($schedule,()=>{"), "{h}");
    // Only a fault is logged: what was said on purpose (here, or by the back end with 422) is an answer.
    assert!(h.contains("if(!c?.said){console.error(c)}") || h.contains("?.said){console.error("), "{h}");
    let h = ok("server fn book(w: string): string\n  if w == \"\" fail(\"say when\")?\n  return w\nstate got = \"\"\naction go\n  got = book(\"\")?\nbutton \"go\" press=go\ntext (failure(go) ?? got)\n");
    assert!(h.contains("said:") && h.contains("status===422"), "{h}");
    // An action with nothing that can fail is as plain as it was.
    let h = ok("state n = 0\naction add\n  n += 1\nbutton `${n}` press=add\n");
    assert!(h.contains("function $add(){$n.v+=1;}"), "{h}");
}

#[test]
fn a_thing_is_scrolled_into_view_and_an_element_is_found_by_its_id() {
    let h = ok("state list: element? = none\nstate at = 0\naction show(n: number)\n  scroll(`m-${n}`, {inside: \"msgs\", block: \"center\", behavior: \"instant\"})\n  scroll(\"m-1\", {inside: list})\n  scroll(\"msgs\", \"end\", {behavior: \"instant\"})\n  at = el.rect(\"m-3\", list).y + el.rect(`m-${n}`).x + el.scrollTop(\"msgs\")\n  el.select(\"composer\", 0, 2)\n  el.focus(list)\n  focus(list)\ncolumn ref=list id=\"msgs\"\n  text `${at}`\nbutton \"go\" press=show(2)\n");
    for js in [
        "UTS(`m-${$n}`,{\"inside\":\"msgs\",\"block\":\"center\",\"behavior\":\"instant\"})",
        "UTS(\"m-1\",{\"inside\":$list.v})",
        "UTS(\"msgs\",\"end\",{\"behavior\":\"instant\"})",
        "UTR(document.getElementById(\"m-3\"),$list.v)",
        "document.getElementById(`m-${$n}`)?.getBoundingClientRect()",
        "(document.getElementById(\"msgs\")?.scrollTop??0)",
        // (What is done by id waits for the element, if the action has only just made it appear.)
        "UTW(\"composer\",n=>CAT(n,0,2))",
        "UTF($list.v)",
    ] {
        assert!(h.contains(js), "{js}\n{h}");
    }
    let bad = |line: &str| said(&format!("state n = 0\naction go\n  {line}\nbutton `${{n}}` press=go\n"));
    assert!(bad("scroll(\"a\", {block: \"middle\"})").contains("H064]: `block: \"middle\"` is not a place in the view"));
    assert!(bad("scroll(\"a\", {behavior: \"fast\"})").contains("is not a way to scroll"));
    assert!(bad("scroll(\"a\", {inside: 3})")
        .contains("H065]: the scroller `scroll` moves (`inside`) is an element (`ref=`) or the id of one, not number"));
    assert!(bad("scroll(\"a\", {speed: 3})").contains("H063"));
    assert!(bad("scroll(n, \"end\")").contains("H065"));
    assert!(bad("n = el.width(n)")
        .contains("H065]: the element `el.width` is asked about is an element (`ref=`) or the id of one"));
    assert!(bad("n = el.rect(\"a\", 4).x").contains("H065"));
    assert!(bad("focus(4)").contains("H065"));
}

#[test]
fn notes_show_three_at_a_time_and_let_presses_by() {
    let h = ok("state n = 0\nbutton `${n}` press={n += 1; toast(`Saved ${n}`)}\n");
    // The stack takes no presses, a note does; a note leaves by the clock, and waits while the pointer is on it.
    assert!(
        h.contains("overflow:visible;pointer-events:none") && h.contains("\"pointer-events:auto;min-width:240px"),
        "{h}"
    );
    assert!(h.contains("\"pointerenter\"") && h.contains("\"visibilitychange\"") && h.contains("Date.now()"), "{h}");
}

#[test]
fn a_let_in_markup_may_say_its_type() {
    // What is json (a row's free field) takes the type the `let` gives it, as in logic.
    let h = ok("state m: json = {options: [\"a\", \"b\"]}\ncomponent Poll(data: json)\n  let options: string[] = data.options ?? []\n  let n: number = options.length\n  for o in options\n    text o.toUpperCase()\n  text `${n} choices`\nPoll data=m\nbutton \"x\" press={m = {options: []}}\n");
    assert!(h.contains("toUpperCase()"), "{h}");
    // And is checked against it.
    assert!(said("state n = 1\nlet words: string[] = n\nfor w in words\n  text w\nbutton \"x\" press={n += 1}\n")
        .contains("H06"));
    assert!(said("state m: json = {}\nlet options: string[] = m.options ?? []\ntext `${options.length + options[0].nope}`\nbutton \"x\" press={m = {}}\n").contains("H0"));
}

#[test]
fn a_fn_nothing_calls_yet_is_right_if_either_side_would_take_it() {
    let models = "model Member\n  id: id = me\n  name: string\n  read anyone\n  add if me != none\nmodel Emoji\n  name: string\n  by: Member = me\n  read anyone\n  add if me != none\n";
    // A helper for another file's `server fn`, before that line exists: it gives a field the
    // page could not, and reads `env`.
    let helper = "fn seedEmoji(who: string): number\n  Emoji.add({name: \"shrug\", by: who})?\n  return env(\"SEED\").length + time.clock(now(), {zone: \"UTC\"}).length\n";
    let page = "state n = 0\nbutton `${n}` press={n += 1}\n";
    assert_eq!(said(&format!("{models}{helper}{page}")), "");
    // A page's helper nothing calls yet is as right as it was.
    assert_eq!(
        said(&format!("{models}fn label(at: number) = time.clock(at)\nfn first() = Emoji.one({{}})?\n{page}")),
        ""
    );
    // What is wrong on both sides is still said, once.
    let both = said(&format!("{models}fn broken(): number\n  return nope + 1\n{page}"));
    assert_eq!(both.matches("H020").count(), 1, "{both}");
    // Called by a `server fn`: the back end's, in the back end only.
    let out = compile_str(&format!("{models}{helper}server fn seed(): number\n  return seedEmoji(\"u1\")?\naction go\n  n = seed() else 0\nstate n = 0\nbutton `${{n}}` press=go\n")).unwrap();
    assert!(
        !out.html.contains("$seedEmoji") && out.server.as_ref().unwrap().0.contains("function $seedEmoji"),
        "{}",
        out.html
    );
    assert_eq!(out.server.unwrap().2, ["seedEmoji"]);
    // Called by the page: the page's, and the message says who calls it and what to write.
    let by_page = said(&format!(
        "{models}{helper}action tryDemo\n  n = seedEmoji(\"u1\") else 0\nstate n = 0\nbutton `${{n}}` press=tryDemo\n"
    ));
    assert!(
        by_page.contains("H112]: `Emoji.by` is filled from who is signed in: the page cannot give it"),
        "{by_page}"
    );
    assert!(
        by_page.contains("`seedEmoji` is a plain fn that the action `tryDemo` calls, so it is the page's too"),
        "{by_page}"
    );
    assert!(
        by_page.contains("H092]: `env` is the back end's")
            && by_page.contains("Call it from a `server fn` alone, or make it one"),
        "{by_page}"
    );
}

#[test]
fn zip_and_img_are_the_back_ends_too() {
    let page = "state n = 0\naction go\n  n = (pack(\"a\") else bytes(\"\")).length\nbutton `${n}` press=go\n";
    let s = server(&format!("server fn pack(words: string): bytes\n  let z = zip.pack([{{name: \"a.txt\", data: bytes(words)}}])?\n  let small = zip.gzip(z)?\n  let p = img.decode(small)?\n  let t = img.resize(p, 16, 0)?\n  return img.png(t)?\n{page}"));
    // The same calls, the same wasm, run in place.
    assert!(s.contains("(await W(\"ZP\",[4,") && s.contains("(await W(\"IM\",[0,"), "{s}");
    assert!(s.contains("const ZPW=\"") && s.contains("const IMW=\""), "{s}");
    assert!(s.contains("ZP:typeof ZP!==\"undefined\"?ZP:0"), "{s}");
    // (argon2id is the back end's too now: tests_crypto.rs.) What is still the page's alone says so.
    assert!(said(&format!("server fn pack(words: string): bytes\n  copy(words)\n  return bytes(words)\n{page}"))
        .contains("H091"));
}

#[test]
fn a_private_field_is_its_owners_alone() {
    let models = "model Member\n  id: id = me\n  name: string\n  read anyone\n  add if me != none\nmodel Vote\n  poll: string\n  choice: number\n  who: Member = me private\n  unique poll, who\n  read anyone\n  add if me != none\n  remove if who == me\n";
    let page = "resource votes: Vote[] = Vote.find({poll: \"p\"}) else []\nfor v in votes\n  text `${v.choice} ${v.who ?? \"someone\"}`\n";
    let out =
        compile_str(&format!("{models}server fn tally(poll: string): Vote[]\n  return Vote.find({{poll}})?\n{page}"))
            .unwrap();
    let s = out.server.unwrap().0;
    // The engine is told, and what a `server fn` returns is kept the same way.
    assert!(s.contains("who:{kind:\"s\",fill:\"me\",priv:1,ref:\"Member\""), "{s}");
    assert!(s.contains("[\"a\",[\"m\",[\"?who\"],{}]]"), "{s}");
    // In the page it may be none; a filter on it is allowed (it finds one's own); an order and a `with` are not.
    let with = |line: &str| {
        said(&format!("{models}resource votes: Vote[] = {line} else []\nfor v in votes\n  text `${{v.choice}}`\n"))
    };
    assert_eq!(with("Vote.find({who: \"u1\"})"), "");
    assert!(with("Vote.find({}, {order: \"who\"})").contains("H0"), "{}", with("Vote.find({}, {order: \"who\"})"));
    assert!(with("Vote.find({}, {with: [\"who\"]})").contains("H0"));
    assert!(said(&format!(
        "{models}resource votes: Vote[] = Vote.find({{}}) else []\nfor v in votes\n  text v.who.length\n"
    ))
    .contains("H0"));
    // Only a field that is `= me`, and neither hidden nor the key.
    let field = |line: &str| {
        said(&format!("model Member\n  id: id = me\n  name: string\n  read anyone\nmodel Vote\n  {line}\n  read anyone\ntext \"x\"\n"))
    };
    assert!(field("who: string private")
        .contains("H110]: `private` is for a field that says whose the row is, and `who` is not `= me`"));
    assert!(field("who: Member = me private hidden").contains("is `private` and also `hidden`"));
    assert!(field("id: id = me private key").contains("is `private` and also the key"));
    assert_eq!(field("who: Member = me private"), "");
}
