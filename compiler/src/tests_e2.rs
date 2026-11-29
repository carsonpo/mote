//! Usage: `app … usage=on`, `server on usage(batch)`, `track(…)`, and that a program
//! without them has nothing of it in what is built (`usage.rs`).

use crate::build::{compile_str, compile_str_built, compile_str_test};

/// The page, and the back end's module.
fn ok(src: &str) -> (String, String) {
    match compile_str_built(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// What is said of a source that is refused: each message with its fix.
fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A small program with everything usage hears of: routes, actions of each sort, a call, a
/// job, `track` on both sides, and a block that takes what is gathered.
fn shop(app: &str, block: bool) -> String {
    let hears = if block {
        "server on usage(batch)\n  for e in batch\n    log(e.name, e.kind, e.at, e.user ?? e.anon ?? \"\", e.session, e.route ?? \"\", e.ms ?? 0, e.ok ?? true, e.failKind ?? \"\")\n"
    } else {
        ""
    };
    format!(
        "{app}\nstate n = 0\nserver fn price(sku: string): number\n  track(\"priced\", {{sku}})\n  if sku == \"\" fail(\"which?\")?\n  return 1\njob fn tidy(n: number)\n  log(n)\nserver fn later(): string\n  return tidy(1)\n{hears}action bump\n  n += 1\n  track(\"bumped\", {{n, big: n > 9}})\naction ask\n  n = price(\"door\")?\naction sure\n  if n > 3 fail(\"enough\")?\n  n += 1\naction soon\n  later()?\nroute \"/\"\n  button \"Bump\" press=bump\n  button \"Ask\" press=ask\n  button \"Sure\" press=sure\n  button \"Soon\" press=soon\nroute \"/job/:id\"\n  text `job ${{id}}`\n"
    )
}

#[test]
fn with_usage_on_the_page_and_the_back_end_say_what_was_done() {
    let (page, server) = ok(&shop("app \"Shop\" usage=on", true));
    // The page: usage starts before anything is drawn; each action's run is told (one that
    // keeps its failure hands itself over, so the failure can be asked of it); each route
    // says its pattern, never an address; `track` is the page's own.
    assert!(page.contains("UG(0,0,0,1,0,1,10,0);"), "{page}");
    assert!(
        page.contains(
            "function $bump(){return UGA(\"bump\",0,()=>{$n.v+=1;UGT(\"bumped\",{\"n\":$n.v,\"big\":($n.v>9)});})}"
        ),
        "{page}"
    );
    assert!(page.contains("function $ask(){return UGA(\"ask\",$ask,()=>AC($ask,async()=>{"), "{page}");
    assert!(page.contains("function $sure(){return UGA(\"sure\",$sure,()=>ACS($sure,()=>{"), "{page}");
    assert!(
        page.contains("[\"/\",({})=>{UGS(\"/\");const f=F();") && page.contains("=>{UGS(\"/job/:id\");const f=F();"),
        "{page}"
    );
    assert!(page.contains("\"/rpc/usage.send\""), "{page}");
    // The back end: each block is told, the calls and the jobs are wrapped, the door is one
    // more call, and the handing over is one more `server every`.
    assert!(server.contains("UGT(\"priced\",{\"sku\":$sku})"), "{server}");
    assert!(server.contains("\nUGH($onusage$") && server.contains("\nUG(1,1);"), "{server}");
    assert!(server.contains("JOBS(UGJ({\"tidy\":[$job$tidy,"), "{server}");
    assert!(
        server.contains("SRV({...UGW({\"price\":[$price,[\"s\"],[\"sku\"]],") && server.contains("...UGD()})},"),
        "{server}"
    );
    assert!(server.contains("BG([],[[\"server on usage\",UGE(),UGF]],[]);"), "{server}");
    // Who is counted, and how, is said on the `app` line.
    let (page, server) = ok(&shop("app \"Shop\" usage=\"signed in\" dnt=ignore visitors=kept", true));
    // (`dnt=ignore` is the back end's to know too: it counts such a browser's calls for its person.)
    assert!(page.contains("UG(1,1,1,1,0,1,10,0);") && server.contains("\nUG(2,1,1);"), "{page}");
    // A page with no routes says so, and is one screen.
    let (page, _) = ok("app \"One\" usage=on\nserver on usage(batch)\n  log(batch.length)\naction go\n  track(\"went\")\nbutton \"Go\" press=go\n");
    assert!(page.contains("UG(0,0,0,0,0,1,10,0);") && page.contains("UGT(\"went\")"), "{page}");
}

#[test]
fn without_usage_nothing_of_it_is_built() {
    // No setting and no block: the program is what it was, and `track` is nothing.
    let plain = shop("app \"Shop\"", false);
    let (page, server) = ok(&plain);
    for part in ["UG(", "UGA(", "UGS(", "UGT(", "UGW(", "UGD(", "UGJ(", "UGH(", "UGF", "usage.send", "mote_visitor"] {
        assert!(!page.contains(part) && !server.contains(part), "`{part}` is in a program that does not say usage");
    }
    assert!(page.contains("function $bump(){$n.v+=1;void 0;}"), "{page}");
    assert!(server.contains("function $price($sku){void 0;"), "{server}");
    // A block with usage unsaid (an extension taken, and not turned on) is compiled, and never told.
    let (page, server) = ok(&shop("app \"Shop\"", true));
    assert!(server.contains("function $onusage$"), "{server}");
    for part in ["UG(", "UGA(", "UGS(", "UGT(", "UGW(", "UGD(", "UGJ(", "UGH(", "UGF", "usage.send"] {
        assert!(!page.contains(part) && !server.contains(part), "`{part}` is in a program whose usage is off");
    }
    // `usage=off` says the same; and the page of the two is byte for byte the page with neither.
    let (off, _) = ok(&shop("app \"Shop\" usage=off", true));
    assert_eq!(off, page);
    assert_eq!(ok(&plain).0, page);
    // A page built as one file has no back end to send to: nothing is gathered in it.
    let one = compile_str(&shop("app \"Shop\" usage=on", true)).ok().map(|o| o.html).unwrap_or_default();
    assert!(one.contains("function $bump(){$n.v+=1;void 0;}") && !one.contains("usage.send"), "{one}");
}

#[test]
fn in_a_test_usage_is_handed_over_as_the_clock_moves() {
    let src = shop("app \"Shop\" usage=on", true) + "test \"it is told\"\n  price(\"door\")?\n  clock +1 second\n";
    let server = compile_str_test(&src).ok().and_then(|o| o.server).map(|s| s.0).unwrap_or_default();
    // No timer of its own: the harness hands over whenever the test's clock is moved.
    assert!(server.contains("\nUG(1,1);") && !server.contains("UGE(),UGF]"), "{server}");
    assert!(server.contains("typeof UGF!==\"undefined\""), "{server}");
}

#[test]
fn a_parameter_at_the_end_that_may_be_none_may_be_left_out() {
    // (So `usageTake(batch)` and `usageTake(batch, "planner")` are one fn, and a question takes `app` or not.)
    let src = "fn take(xs: number[], app: string?, more: number?): string = app ?? \"\"\nserver fn top(kind: string, app: string?): string requires anyone\n  return kind + (app ?? \"\")\nstate a = take([1])\nstate b = take([1], \"planner\")\nstate c = take([1], none, 2)\nresource t: string = top(\"screen\") else \"\"\ntext `${a}${b}${c}${t}`\n";
    let (page, _) = ok(src);
    assert!(page.contains("take([1])") && page.contains("take([1],\"planner\")"), "{page}");
    // One that must be given still must: what is said counts the ones that may be left out.
    let no =
        said("fn take(xs: number[], n: number, app: string?): string = app ?? \"\"\nstate a = take([1])\ntext a\n");
    assert!(
        no.contains("H064]: `take` takes 2 to 3 arguments, not 1")
            && no.contains("the parameters at the end that may be none (`T?`) may be left out"),
        "{no}"
    );
    let no = said("fn take(xs: number[], app: string?): string = app ?? \"\"\nstate a = take([1], \"x\", 3)\ntext a\n");
    assert!(no.contains("H064]: `take` takes 2 arguments, not 3"), "{no}");
}

#[test]
fn usage_said_wrongly_is_refused_with_the_fix() {
    let no = said(&shop("app \"Shop\" usage=on", false));
    assert!(
        no.contains("H151]: `usage` is on, and nothing in the program takes what is gathered")
            && no.contains("use \"pkg:usage/usage.mote\""),
        "{no}"
    );
    let no = said(&shop("app \"Shop\" usage=sometimes", true));
    assert!(no.contains("H150]: `usage` is on, \"signed in\" or off"), "{no}");
    let no = said(&shop("app \"Shop\" usage=on dnt=maybe visitors=forever", true));
    assert!(
        no.contains("H150]: `dnt` is respect or ignore") && no.contains("H150]: `visitors` is session or kept"),
        "{no}"
    );
    let no = said("app \"Shop\" usage=on\nserver on usage(a, b)\n  log(a.length)\ntext \"x\"\n");
    assert!(no.contains("H152]: `server on usage` is handed what was gathered: one value"), "{no}");
    // What it is handed is a list of events, and an event has the fields it has.
    let no = said("app \"Shop\" usage=on\nserver on usage(batch)\n  for e in batch\n    log(e.address)\ntext \"x\"\n");
    assert!(no.contains("address"), "{no}");
    // The type has a name, for a fn that takes a batch.
    ok("app \"Shop\" usage=on\nfn keep(batch: UsageEvent[]): number = batch.filter(e => e.kind == \"track\").length\nserver on usage(batch)\n  log(keep(batch))\ntext \"x\"\n");
}

#[test]
fn track_takes_a_name_and_a_flat_record() {
    let page = |line: &str| {
        format!("shape Cart\n  plan: string\n  lines: string[]\nstate cart: Cart = {{plan: \"pro\", lines: []}}\nstate anything: json = none\naction go\n  {line}\nbutton \"Go\" press=go\n")
    };
    // It type-checks with usage off, and is then nothing.
    for fine in [
        "track(\"checkout\")",
        "track(\"checkout done\", {plan: cart.plan, lines: cart.lines.length, big: cart.lines.length > 9})",
        "track(cart.plan, anything)",
        "track(\"a.b-c:d\", {})",
    ] {
        let (html, _) = ok(&page(fine));
        assert!(html.contains("function $go(){void 0;}"), "{fine}: {html}");
    }
    let no = said(&page("track()"));
    assert!(no.contains("H153]: `track` takes a name, and if wanted a record of properties"), "{no}");
    let no = said(&page("track(\"2 fast\")"));
    assert!(no.contains("H153]: `2 fast` is not a name `track` can keep"), "{no}");
    let no = said(&page("track(\"checkout\", cart)"));
    assert!(no.contains("H153]: `track`'s property `lines` is `string[]`") && no.contains("a list's length"), "{no}");
    let no = said(&page("track(\"checkout\", \"pro\")"));
    assert!(no.contains("H153]: `track`'s properties are a record, and this is `string`"), "{no}");
    let no = said(&page("track(\"checkout\", {\"the plan\": cart.plan})"));
    assert!(no.contains("H153]: `the plan` is not a property's name"), "{no}");
    let no = said(&page(
        "track(\"checkout\", {a: 1, b: 1, c: 1, d: 1, e: 1, f: 1, g: 1, h: 1, i: 1, j: 1, k: 1, l: 1, m: 1})",
    ));
    assert!(no.contains("H153]: `track` keeps 12 properties at most, and this has 13"), "{no}");
    assert!(said(&page("track(3)")).contains("H067]"), "the name is a text");
    // A program's own `track` is its own: the word is taken only where nothing declares it.
    let (html, _) = ok("state n = 0\naction track(by: number)\n  n += by\nbutton \"Go\" press=track(2)\n");
    assert!(html.contains("function $track($by){$n.v+=$by;}"), "{html}");
}

// ---- With the door's order, acting and writes that show at once (stages C2 and A2).

#[test]
fn the_usage_door_is_the_runtimes_own_and_a_program_without_usage_is_described_as_it_was() {
    let with = "app \"Shop\" usage=on\nmodel Note\n  text: string\n  read anyone\n  add anyone\nserver on usage(batch)\n  log.info(`${batch.length}`)\nserver fn buy(sku: string): string requires anyone\n  track(\"bought\", {sku})\n  return sku\naction go\n  buy(\"door\")?\n  Note.add({text: \"a\"})?\nbutton \"Buy\" press=go\n";
    let o = compile_str_built(with)
        .unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
    let server = o.server.as_ref().unwrap().0.clone();
    // The door is an entry of the call table marked as the runtime's own for the page (its seventh field, 3):
    // asked where it came from, never answered once, its line at debug. The server reads the mark three times.
    assert!(server.contains("\"usage.send\":[") && server.contains(",3]}"), "the door is not marked");
    assert!(
        server.matches("[6]===3").count() + server.matches("[6]!==3").count() >= 3,
        "the server does not read the mark"
    );
    // Nothing of someone acting as another is counted, on either side.
    assert!(server.contains("?.acting"), "the back end counts someone acting");
    assert!(o.html.contains("typeof ACT!==\"undefined\"&&ACT()"), "the page notes while acting");
    // The page's own write of a model shows at once and is the door's one call; the action is told as it ends.
    assert!(o.html.contains("MW(\"Note\",\"add\"") && o.html.contains("UGA(\"go\""), "{}", o.html);
    // api.json says usage is gathered, and does not list the door among the calls.
    let api = o.api.unwrap();
    assert!(api.contains("\"usage\": \"on\"") && !api.contains("usage.send"), "{api}");
    // With no usage said: none of it, and api.json has no word of it.
    let without = with
        .replace(" usage=on", "")
        .replace("server on usage(batch)\n  log.info(`${batch.length}`)\n", "")
        .replace("  track(\"bought\", {sku})\n", "");
    let o = compile_str_built(&without)
        .unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
    assert!(!o.api.unwrap().contains("usage"), "a program without usage is described with it");
    assert!(!o.server.unwrap().0.contains("usage.send") && !o.html.contains("UGA("));
}
