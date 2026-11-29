//! `shortcut` lines, and where fns run said once (`fns main`, mote.toml).

use crate::build::{compile, compile_str, Mode, Output};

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

/// A program of several files in folders (the first is the entry), built as an app.
fn built(name: &str, files: &[(&str, &str)]) -> Result<Output, String> {
    let dir = std::env::temp_dir().join(format!("mote-a1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (f, src) in files {
        let at = dir.join(f);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, src).unwrap();
    }
    let out = compile(&dir.join(files[0].0), Mode::Pwa);
    let _ = std::fs::remove_dir_all(&dir);
    let at = format!("{}/", dir.display());
    let real = format!("{}/", dir.canonicalize().unwrap_or(dir.clone()).display());
    out.map_err(|e| {
        e.iter().map(|d| d.human().replace(&real, "").replace(&at, "").replace("./", "")).collect::<Vec<_>>().join("\n")
    })
}

const PAGE: &str = "state n = 0\naction undo\n  n -= 1\naction pick(k: number)\n  n = k\n";

#[test]
fn a_shortcut_is_an_action_a_call_or_a_block() {
    let h = ok(&format!(
        "{PAGE}shortcut \"mod+z\" undo\nshortcut \"mod+1\" pick(1)\nshortcut \"Escape\" {{n = 0}}\nshortcut \"mod+s\" undo fields\nshortcut \"mod+j mod+shift+j\"\n  n += 1\n  n += 1\ntext `${{n}}`\n"
    ));
    assert!(h.contains("KS(f,\"mod+z\",0,()=>{$undo();})"), "{h}");
    assert!(h.contains("KS(f,\"mod+1\",0,()=>{$pick(1);})"), "{h}");
    assert!(h.contains("KS(f,\"Escape\",0,()=>{$n.v=0;})"), "{h}");
    assert!(h.contains("KS(f,\"mod+s\",1,()=>{$undo();})"), "{h}");
    assert!(h.contains("KS(f,\"mod+j mod+shift+j\",0,()=>{$n.v+=1;$n.v+=1;})"), "{h}");
    // The part that hears them comes with the page, and the matcher it shares with `keys=`.
    assert!(h.contains("KS=(") && h.contains("KP=("), "the runtime's parts");
    // A page with none carries neither.
    let none = ok(&format!("{PAGE}button \"undo\" press=undo\ntext `${{n}}`\n"));
    assert!(!none.contains("KS=("), "no shortcut, no part");
}

#[test]
fn a_shortcut_that_waits_runs_on_its_own() {
    let h = ok("state n = 0\naction load\n  n = net.get(\"/n\")?\nshortcut \"mod+r\" load\nshortcut \"mod+g\" {n = net.get(\"/g\")?}\ntext `${n}`\n");
    assert!(h.contains("KS(f,\"mod+r\",0,()=>{$load();})"), "{h}");
    assert!(h.contains("KS(f,\"mod+g\",0,()=>{(async()=>{try{"), "{h}");
}

#[test]
fn a_shortcut_lives_where_it_is_written() {
    // Under an `if`, a route, an element and in a component: each is made with what is around it.
    let h = ok(&format!(
        "{PAGE}state open = false\ncomponent Tools\n  shortcut \"mod+e\" undo\n  text \"tools\"\nif open\n  shortcut \"mod+k\" undo\n  Tools\ndialog open=open\n  shortcut \"enter\" {{open = false}}\n  text \"sure?\"\nroute \"/a\"\n  shortcut \"mod+k\" pick(2)\n  text \"a\"\ntext `${{n}}`\n"
    ));
    assert_eq!(h.matches("KS(").count(), 4, "{h}");
    // (In the dialog its mark is the dialog's child: the runtime reads from it whether that is open.)
    let dialog = h.split("\"dialog\"").nth(1).unwrap();
    let var = dialog.split("KS(").nth(1).unwrap().split(',').next().unwrap();
    assert!(var.starts_with('_'), "the dialog's own element: {var}");
    // The same chord in two places that take turns is no error.
    assert!(ids(&format!(
        "{PAGE}state open = false\nshortcut \"mod+k\" undo\nif open\n  shortcut \"mod+k\" pick(1)\ntext `${{n}}`\n"
    ))
    .is_empty());
}

#[test]
fn a_chord_twice_at_the_top_names_both_places() {
    let got = said(&format!("{PAGE}shortcut \"mod+k\" undo\nshortcut \"mod+z Mod+K\" pick(1)\ntext `${{n}}`\n"));
    assert!(got.contains("page.mote:7:1: error[H022]: `mod+k` is a shortcut twice: here, and at page.mote:6"), "{got}");
    // (Held keys in another order are the same chord.)
    let got = said(&format!("{PAGE}shortcut \"mod+shift+z\" undo\nshortcut \"shift+mod+z\" pick(1)\ntext `${{n}}`\n"));
    assert!(got.contains("H022]: `mod+shift+z` is a shortcut twice"), "{got}");
    // In two files: the message names the other file.
    let got = built(
        "twice",
        &[
            ("app.mote", "use \"./more.mote\"\nstate n = 0\nshortcut \"mod+k\" {n = 1}\ntext `${n}`\n"),
            ("more.mote", "state m = 0\nshortcut \"mod+k\" {m = 1}\n"),
        ],
    )
    .err()
    .unwrap();
    assert!(
        got.contains("app.mote:3:1: error[H022]: `mod+k` is a shortcut twice: here, and at")
            && got.contains("more.mote:2"),
        "{got}"
    );
}

#[test]
fn a_used_files_shortcut_starts_with_the_page() {
    let o = built(
        "used",
        &[
            ("app.mote", "use \"./more.mote\"\nstate n = 0\nshortcut \"mod+k\" {n = 1}\ntext `${n} ${m}`\n"),
            (
                "more.mote",
                "state m = 0\nshortcut \"mod+m\" {m = 1}\ntext \"not shown: a used file gives declarations\"\n",
            ),
        ],
    )
    .unwrap();
    assert!(o.html.contains("KS(f,\"mod+m\",0,()=>{$m.v=1;})") && o.html.contains("KS(f,\"mod+k\""), "{}", o.html);
    assert!(!o.html.contains("not shown"));
    // And agents are told: the chords, the action when it is one, and whether fields hear it.
    let o = built(
        "agents",
        &[("app.mote", "state n = 0\naction undo\n  n -= 1\nshortcut \"mod+z\" undo\nshortcut \"mod+s\" {n = 0} fields\ntext `${n}`\n")],
    )
    .unwrap();
    let json = String::from_utf8(o.files.iter().find(|f| f.0 == "agent.json").unwrap().1.clone()).unwrap();
    assert!(
        json.contains("\"shortcuts\":[{\"keys\":\"mod+z\",\"runs\":\"undo\",\"fields\":false},{\"keys\":\"mod+s\",\"fields\":true}]"),
        "{json}"
    );
    let prose = String::from_utf8(o.files.iter().find(|f| f.0 == "llms.txt").unwrap().1.clone()).unwrap();
    assert!(
        prose.contains("## Shortcuts")
            && prose.contains("- `mod+z`: runs `undo`\n- `mod+s` (also while a field has the caret)"),
        "{prose}"
    );
}

#[test]
fn a_shortcut_that_is_wrong_says_what_to_write() {
    let line = |l: &str| said(&format!("{PAGE}{l}\ntext `${{n}}`\n"));
    // A key's name that is not one.
    let got = line("shortcut \"cmd+k\" undo");
    assert!(got.contains("page.mote:6:10: error[H101]: `cmd` in `cmd+k` is not a key that is held (`mod`)"), "{got}");
    let got = line("shortcut \"esc\" undo");
    assert!(got.contains("error[H101]: `esc` in `esc` is not a key's name (`escape`)"), "{got}");
    let got = line("shortcut \"mod+return\" undo");
    assert!(got.contains("`return` in `mod+return` is not a key's name (`enter`)"), "{got}");
    let got = line("shortcut \"mod+up\" undo");
    assert!(got.contains("(`arrowup`)"), "{got}");
    let got = line("shortcut \"mod+wibble\" undo");
    assert!(
        got.contains(
            "`wibble` in `mod+wibble` is not a key's name (a key is one character (k, 1, /) or space enter escape"
        ),
        "{got}"
    );
    let got = line("shortcut \"mod+shift\" undo");
    assert!(got.contains("`mod+shift` ends in a key that is held"), "{got}");
    let got = line("shortcut \"mod+\" undo");
    assert!(got.contains("`mod+` names no key"), "{got}");
    let got = line("shortcut \"all\" undo");
    assert!(got.contains("hears the chords it names, not every key"), "{got}");
    let got = line("shortcut \"\" undo");
    assert!(got.contains("a `shortcut` needs the keys it hears"), "{got}");
    // What the keyboard has is taken: letters, digits, signs, named keys, f-keys, any case.
    for fine in
        ["k", "mod+1", "shift+?", "alt+arrowdown", "F5", "ctrl+meta+alt+shift+space", "Mod+Shift+P", "mod+/ mod+."]
    {
        assert!(line(&format!("shortcut \"{fine}\" undo")).is_empty(), "{fine}");
    }
    // No chord; nothing to run.
    let got = line("shortcut undo");
    assert!(got.contains("page.mote:6:1: error[H101]: `shortcut` needs its chord (the keys in quotes, then what they run: shortcut \"mod+k\" openSearch)"), "{got}");
    let got = line("shortcut");
    assert!(got.contains("error[H101]: `shortcut` needs its chord"), "{got}");
    let got = line("shortcut \"mod+k\"");
    assert!(
        got.contains("page.mote:6:1: error[H101]: a `shortcut` needs what it runs (an action, a call or a block:"),
        "{got}"
    );
    let got = line("shortcut \"mod+k\" fields");
    assert!(got.contains("a `shortcut` needs what it runs"), "{got}");
    // An action that takes arguments, given none; and what is not an action.
    let got = line("shortcut \"mod+1\" pick");
    assert!(got.contains("page.mote:6:1: error[H071]: `pick` takes arguments, and a `shortcut` hands it none (pass them: `shortcut \"…\" pick(…)`)"), "{got}");
    let got = line("shortcut \"mod+1\" pick(\"one\")");
    assert!(got.contains("H067]"), "{got}");
    let got = line("shortcut \"mod+1\" n");
    assert!(got.contains("H070]: `n` is number, not an action (write a block: `shortcut \"…\" {…}`)"), "{got}");
    let got = line("shortcut \"mod+1\" nothing");
    assert!(got.contains("H020]"), "{got}");
}

#[test]
fn the_word_shortcut_is_still_a_name() {
    // A program that named an action `shortcut` before the line existed compiles as it did.
    let h = ok("state said = \"\"\naction shortcut(k: string)\n  said = k\naction again\n  shortcut(\"k\")\ncolumn key=shortcut keys=\"mod+k\" tabindex=-1\n  button \"again\" press=again\n  text said\n");
    assert!(h.contains("function $shortcut("), "{h}");
    assert!(!h.contains("KS("), "{h}");
}

const LOOPS: &str = "(k: number): number\n  let t = 0\n  for i in [1, 2, 3]\n    t += i * k\n  return t\n";
const ASK: &str = "state n = 0\naction go\n  n = a(1) + b(1) + c(1)\nbutton \"go\" press=go\ntext `${n}`\n";

/// The fns a page hands its workers, from the built page.
fn in_worker(h: &str) -> String {
    h.split("\nWK([").nth(1).map(|r| r.split(']').next().unwrap().to_string()).unwrap_or_default()
}

#[test]
fn fns_main_keeps_a_files_fns_on_the_page() {
    // As the compiler finds: all three loop, all three go.
    let auto = ok(&format!("fn a{LOOPS}fn b{LOOPS}fn c{LOOPS}{ASK}"));
    assert_eq!(in_worker(&auto), "$a,$b,$c");
    // Said once: none goes, and the page is what `main fn` on each gives, to the byte.
    let once = ok(&format!("fns main\nfn a{LOOPS}fn b{LOOPS}fn c{LOOPS}{ASK}"));
    let each = ok(&format!("main fn a{LOOPS}main fn b{LOOPS}main fn c{LOOPS}{ASK}"));
    assert_eq!(in_worker(&once), "");
    assert!(once == each, "said once is not what `main fn` on each gives");
    // A fn's own word wins.
    let h = ok(&format!("fns main\nfn a{LOOPS}off fn b{LOOPS}fn c{LOOPS}{ASK}"));
    assert_eq!(in_worker(&h), "$b");
    // `fns off` sends the light ones too, and one that reads state stays, with no complaint.
    let h = ok(&format!("fns off\nfn a(k: number) = k + 1\nfn b(k: number) = k + n\nmain fn c{LOOPS}{ASK}"));
    assert_eq!(in_worker(&h), "$a");
    assert!(
        ids(&format!("off fn b(k: number) = k + n\nfn a{LOOPS}fn c{LOOPS}{ASK}")).contains(&"H084"),
        "its own `off` is still held to it"
    );
    // `fns auto` is the compiler's rule again.
    let h = ok(&format!("fns auto\nfn a{LOOPS}fn b(k: number) = k + 1\nfn c{LOOPS}{ASK}"));
    assert_eq!(in_worker(&h), "$a,$c");
}

#[test]
fn a_fns_line_that_is_wrong_says_what_to_write() {
    let got = said(&format!("fn a{LOOPS}fns main\nfn b{LOOPS}fn c{LOOPS}{ASK}"));
    assert!(got.contains("page.mote:6:1: error[H102]: `fns main` comes before the file's first fn (move the line to the top of the file; one fn that differs says so itself: `main fn`, `off fn`)"), "{got}");
    let got = said(&format!("fns page\nfn a{LOOPS}fn b{LOOPS}fn c{LOOPS}{ASK}"));
    assert!(got.contains("page.mote:1:1: error[H102]: `fns page`: `page` is not a place fns run (`fns main` (on the page), `fns off`"), "{got}");
    let got = said(&format!("fns\nfn a{LOOPS}fn b{LOOPS}fn c{LOOPS}{ASK}"));
    assert!(got.contains("error[H102]: `fns` needs a word"), "{got}");
    // State, shapes, actions and a server fn before it are no fn of the page's to place... but a
    // `server fn` is a fn: the line is the file's first word on fns.
    assert!(ids(&format!(
        "state z = 0\nshape P\n  x: number\naction first\n  z = 1\nfns main\nfn a{LOOPS}fn b{LOOPS}fn c{LOOPS}{ASK}"
    ))
    .is_empty());
}

#[test]
fn the_back_end_is_not_placed() {
    // A `server fn`, and a fn only it reaches, under `fns off` and `fns main`: the back end's
    // module and the page's worker list are what they are with no line at all.
    let program = |line: &str| {
        format!("{line}fn only(k: number): number\n  let t = 0\n  for i in [1, 2, 3]\n    t += i * k\n  return t\nserver fn ask(k: number): number\n  return only(k)\nstate n = 0\naction go\n  n = ask(2)?\nbutton \"go\" press=go\ntext `${{n}}`\n")
    };
    let plain = built("back", &[("app.mote", &program(""))]).unwrap();
    for line in ["fns main\n", "fns off\n"] {
        let o = built("back", &[("app.mote", &program(line))]).unwrap();
        assert!(o.html == plain.html, "{line}: the page differs");
        assert!(o.server.as_ref().unwrap().0 == plain.server.as_ref().unwrap().0, "{line}: the back end differs");
        assert!(o.placed.0.is_empty() && o.placed.1.is_empty(), "{line}: {:?}", o.placed);
    }
    assert_eq!(in_worker(&plain.html), "");
}

#[test]
fn mote_toml_says_it_for_a_project_and_a_package() {
    let app = format!("use \"./own.mote\"\nuse \"pkg:calc/sums.mote\"\nfn a{LOOPS}{ASK}");
    let own = format!("fn b{LOOPS}");
    let sums = format!("fn c{LOOPS}");
    let with = |name: &str, toml: &str, own: &str, sums: &str| {
        built(name, &[("app.mote", &app), ("own.mote", own), ("calc/sums.mote", sums), ("mote.toml", toml)])
    };
    let packages = "[packages]\ncalc = \"calc\"\n";
    // Nothing said: all three go.
    let o = with("toml0", packages, &own, &sums).unwrap();
    assert_eq!(o.placed.0, ["a", "b", "c"]);
    // The project's own files; the package is not the project's.
    let o = with("toml1", &format!("fns = \"main\"  # ours\n{packages}"), &own, &sums).unwrap();
    assert_eq!(
        (o.placed.0.clone(), o.placed.1.clone()),
        (vec!["c".to_string()], vec!["a".to_string(), "b".to_string()])
    );
    // The package alone.
    let o = with("toml2", &format!("{packages}[fns]\ncalc = \"main\"\n"), &own, &sums).unwrap();
    assert_eq!(
        (o.placed.0.clone(), o.placed.1.clone()),
        (vec!["a".to_string(), "b".to_string()], vec!["c".to_string()])
    );
    // Both; and a file's own line wins over either.
    let both = format!("fns = \"main\"\n{packages}[fns]\ncalc = \"main\"\n");
    let o = with("toml3", &both, &own, &sums).unwrap();
    assert!(o.placed.0.is_empty(), "{:?}", o.placed);
    let o = with("toml4", &both, &format!("fns auto\n{own}"), &format!("fns auto\n{sums}")).unwrap();
    assert_eq!(o.placed.0, ["b", "c"]);
    // Said in mote.toml or on every fn: the same page, to the byte.
    let each = built(
        "toml5",
        &[
            ("app.mote", &format!("use \"./own.mote\"\nuse \"pkg:calc/sums.mote\"\nmain fn a{LOOPS}{ASK}")),
            ("own.mote", &format!("main fn b{LOOPS}")),
            ("calc/sums.mote", &format!("main fn c{LOOPS}")),
            ("mote.toml", packages),
        ],
    )
    .unwrap();
    let once = with("toml5", &both, &own, &sums).unwrap();
    assert!(once.html == each.html, "said once is not what saying it on each fn gives");
    // What is wrong in it is said of mote.toml, by line.
    let got = with("toml7", &format!("fns = \"page\"\n{packages}"), &own, &sums).err().unwrap();
    assert!(got.contains("mote.toml:1:1: error[H102]: `fns = \"page\"`: \"page\" is not a place fns run (\"main\" (on the page), \"off\""), "{got}");
    let got = with("toml8", &format!("{packages}[fns]\nengine = \"main\"\n"), &own, &sums).err().unwrap();
    assert!(
        got.contains("mote.toml:4:1: error[H102]: `[fns]` names `engine`, and `[packages]` has no `engine`"),
        "{got}"
    );
}

#[test]
fn a_package_may_guard_a_call_of_a_fn_its_taker_declares() {
    // A package calls `may()`, which the program that takes it declares: whether that fn can
    // fail is the program's to say, so `else` and `?` after the call are right either way.
    let pack = "fn guarded(): string\n  let yes = may() else false\n  return yes ? \"in\" : \"out\"\nfn passed(): bool\n  return may()?\n";
    let toml = "[packages]\ngate = \"gate\"\n";
    let with = |name: &str, may: &str, pack: &str| {
        let app = format!("use \"pkg:gate/gate.mote\"\n{may}\ntext guarded()\n");
        built(name, &[("app.mote", &app), ("gate/gate.mote", pack), ("mote.toml", toml)])
    };
    assert!(with("gate0", "fn may(): bool = true", pack).is_ok());
    let failing = "fn may(): bool\n  if 1 > 2 fail(\"no\")?\n  return true";
    assert!(with("gate1", failing, pack).is_ok());
    // What the package declares itself is still its own to know; and so is the program's own code.
    let own = "fn sure(): bool = true\nfn guarded(): string\n  let yes = sure() else false\n  return yes ? \"in\" : \"out\"\n";
    let got = with("gate2", "fn may(): bool = true", own).err().unwrap();
    assert!(got.contains("gate.mote:3:13: error[H080]"), "{got}");
    let got = with("gate3", "fn may(): bool = true\nfn mine(): bool = may() else false", pack).err().unwrap();
    assert!(got.contains("app.mote:3:19: error[H080]"), "{got}");
}

#[test]
fn what_only_the_back_end_calls_is_not_handed_to_workers() {
    // `heavy` loops and only a `server fn` calls it; `shared` is called by it and by the page.
    // The page's workers get what the page's own worker fns need, and nothing for `heavy`.
    let o = built(
        "backcalls",
        &[(
            "app.mote",
            &format!("fn shared(k: number) = k + 1\nfn lone(k: number) = k * 2\nfn heavy(k: number): number\n  let t = lone(k)\n  for i in [1, 2, 3]\n    t += shared(i)\n  return t\nfn a{LOOPS}server fn ask(k: number): number\n  return heavy(k)\nstate n = 0\naction go\n  n = ask(2)? + a(1) + shared(1)\nbutton \"go\" press=go\ntext `${{n}}`\n"),
        )],
    )
    .unwrap();
    assert_eq!(in_worker(&o.html), "$a", "{}", in_worker(&o.html));
}
