//! A write that shows at once: which writes of a model a page hands to the part that shows
//! them (`MW`), which wait as they always did, `confirmed` in its three places, what the page
//! is told of a model to say what the back end will keep, `pending(row)`, and the back end's
//! part that answers a call once.

use crate::build::compile_str;

const TASK: &str = "model Task\n  title: string\n  done: bool = false\n  owner: Person = me\n  at: time = now\n  seen: time = now always\n  secret: string = \"\" hidden\n  check title.trim() != \"\"\n  read anyone\n  add anyone\n  change anyone\n  remove anyone\nmodel Person\n  id: id = me\n  name: string\n  read anyone\n";
const PAGE: &str = "state draft = \"\"\nlive all: Task[] = Task.find({}, {order: \"at\"}) else []\nfor t in all key=t.id\n  text t.title opacity=(pending(t) ? 0.5 : 1)\n";

fn ok(src: &str) -> crate::build::Output {
    match compile_str(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    match compile_str(src) {
        Ok(_) => String::new(),
        Err(e) => e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n"),
    }
}

#[test]
fn a_write_of_one_row_from_the_page_shows_at_once() {
    let o = ok(&format!("{TASK}{PAGE}action add\n  Task.add({{title: draft}})?\n  draft = \"\"\naction toggle(t: Task)\n  Task.set(t.id, {{done: !t.done}})?\naction drop(t: Task)\n  Task.del(t.id)?\nbutton \"a\" press=add\n"));
    let h = &o.html;
    // Each is handed to the part that shows it, with the action it stands in; the check is still tried first.
    assert!(h.contains("(await MW(\"Task\",\"add\",[MDK(\"Task\",{\"title\":$draft.v})],$add,0))"), "{h}");
    assert!(h.contains("MW(\"Task\",\"set\",[$t.id,MDK(\"Task\",{\"done\":(!$t.done)})],$toggle,0)"), "{h}");
    assert!(h.contains("MW(\"Task\",\"del\",[$t.id],$drop,0)"), "{h}");
    // What the page is told of the model: its key, what fills a field left out, what is set on
    // every change, what a reference points at (and that model's key). Nothing of the hidden field, and no rule.
    assert!(
        h.contains("MWS({Task:{key:\"id\",fields:{id:{fill:\"uid\"},title:{},done:{def:false},owner:{fill:\"me\",ref:[\"Person\",\"id\"]},at:{fill:\"now\"},seen:{fill:\"now\",always:1}}}});"),
        "{h}"
    );
    assert!(!h.contains("secret") && !h.contains("[\"me\"]"), "{h}");
    // The part itself, the rows it puts in `live` values, and `pending(row)`: the row is handed over as it is.
    assert!(h.contains("MW=") && h.contains("MWP=") && h.contains("ROWM="), "{h}");
    assert!(h.contains("PD($t.v)"), "{h}");
    // The open line is asked who is signed in (for `= me`), and the back end says.
    assert!(h.contains("t:\"who\""), "{h}");
    assert!(o.server.unwrap().0.contains("t:\"who\""));
}

#[test]
fn confirmed_at_a_call_in_a_model_and_for_a_program() {
    let add = "action add\n  Task.add({title: draft})?\nbutton \"a\" press=add\n";
    // At a call: this one waits, and the one beside it does not.
    let o = ok(&format!("{TASK}{PAGE}action add\n  let t = confirmed Task.add({{title: draft}})?\n  Task.set(t.id, {{done: true}})?\n  confirmed Task.del(t.id) else 0\nbutton \"a\" press=add\n"));
    assert!(o.html.contains("(await RPC(\"Task.add\",[MDK(\"Task\",{\"title\":$draft.v})]))"), "{}", o.html);
    assert!(o.html.contains("MW(\"Task\",\"set\"") && o.html.contains("RPC(\"Task.del\",[$t.id])"), "{}", o.html);
    // In the model: every write of it from the page waits; the page is told nothing of it.
    let model =
        TASK.replace("  read anyone\n  add anyone\n  change", "  confirmed\n  read anyone\n  add anyone\n  change");
    let o = ok(&format!("{model}{PAGE}{add}"));
    assert!(o.html.contains("RPC(\"Task.add\"") && !o.html.contains("MW(") && !o.html.contains("MWS("), "{}", o.html);
    // For the program.
    let o = ok(&format!("app \"T\" writes=confirmed\n{TASK}{PAGE}{add}"));
    assert!(o.html.contains("RPC(\"Task.add\"") && !o.html.contains("MW("), "{}", o.html);
    // (`pending(row)` is still a question a page may ask: it is false.)
    assert!(o.html.contains("PD($t.v)") && o.html.contains("typeof MWP!==\"undefined\""), "{}", o.html);
    let o = ok(&format!("app \"T\" writes=instant timeout=5000\n{TASK}{PAGE}{add}"));
    assert!(o.html.contains("MW(\"Task\",\"add\"") && o.html.contains("RPCT(5000);"), "{}", o.html);
    // Unsaid, a call has no time limit: a fn that runs for minutes is waited for, not counted unanswered.
    let o = ok(&format!("{TASK}{PAGE}{add}"));
    assert!(!o.html.contains("RPCT(") && o.html.contains("rpt=0,"), "{}", o.html);
}

#[test]
fn confirmed_where_it_cannot_stand_is_refused() {
    let page = format!("{TASK}{PAGE}");
    let e = said(&format!(
        "{page}action a\n  let n = confirmed Task.count({{}})?\n  draft = `${{n}}`\nbutton \"a\" press=a\n"
    ));
    assert!(e.contains("H126]: `confirmed` stands before a write of a model"), "{e}");
    let e = said(&format!("local model Jot\n  text: string\n{page}action a\n  confirmed Jot.add({{text: draft}})?\nbutton \"a\" press=a\n"));
    assert!(e.contains("H126]: `confirmed` before a write of `Jot`, a `local model`"), "{e}");
    let e = said(&format!("{page}server fn f(): number\n  confirmed Task.del({{}})?\n  return 1\n"));
    assert!(e.contains("H126]: `confirmed` is the page's word"), "{e}");
    let e = said("local model Jot\n  text: string\n  confirmed\ntext \"x\"\n");
    assert!(e.contains("H126]: `confirmed` in `local model Jot`"), "{e}");
    let e = said("model Jot\n  text: string\n  confirmed\n  confirmed\n  read anyone\ntext \"x\"\n");
    assert!(e.contains("H126]: `confirmed` is said twice in `Jot`"), "{e}");
    let e = said(&format!("app \"T\" writes=later\n{page}"));
    assert!(e.contains("H126]: `writes=` says whether a write of a model from the page shows at once"), "{e}");
    let e = said(&format!("app \"T\" timeout=soon\n{page}"));
    assert!(e.contains("H126]: `timeout=` is how long a call to the back end may take"), "{e}");
    // A name of the program's own is still a name.
    let o = ok("state confirmed = false\nbutton \"x\" press={confirmed = !confirmed}\ntext `${confirmed}`\n");
    assert!(o.html.contains("$confirmed"), "{}", o.html);
}

#[test]
fn what_cannot_be_shown_soundly_waits_as_it_always_did() {
    let page = format!("{TASK}{PAGE}");
    // Many rows, or a row the page cannot name: `addAll`, `setAll`, `take`.
    let o = ok(&format!("{page}action a\n  Task.addAll([{{title: \"a\"}}])?\n  Task.setAll({{done: false}}, {{done: true}})?\n  Task.take({{done: false}}, {{done: true}})?\nbutton \"a\" press=a\n"));
    assert!(
        o.html.contains("RPC(\"Task.addAll\"")
            && o.html.contains("RPC(\"Task.setAll\"")
            && o.html.contains("RPC(\"Task.take\"")
            && !o.html.contains("MW("),
        "{}",
        o.html
    );
    // In a `fn`, a write's failure is its caller's to settle: the caller waits. With an `else` of its own it does not.
    let o = ok(&format!("{page}fn make(title: string): Task\n  return Task.add({{title}})?\nfn quiet(title: string): number\n  Task.add({{title}}) else none\n  return 1\naction a\n  make(draft)?\n  quiet(draft)\nbutton \"a\" press=a\n"));
    assert!(o.html.contains("RPC(\"Task.add\",[MDK(\"Task\",{\"title\":$title})])"), "{}", o.html);
    assert!(o.html.contains("const $l=e=>null;try{return (await MW(\"Task\",\"add\",[MDK(\"Task\",{\"title\":$title})],0,$l))}catch(e){return $l(e)}"), "{}", o.html);
    // A check the page cannot try (it reads a hidden field): the back end is asked first.
    let hidden = TASK.replace("check title.trim() != \"\"", "check secret != title");
    let o = ok(&format!("{hidden}{PAGE}action a\n  Task.add({{title: draft}})?\nbutton \"a\" press=a\n"));
    assert!(o.html.contains("RPC(\"Task.add\"") && !o.html.contains("MW("), "{}", o.html);
    // A `before` hook may keep another row than the one given: where the action goes on to use
    // the row, it waits for it; where it does not, the write shows at once.
    let hook = "server before Task.add(t)\n  t.title = t.title.trim()\n";
    let o = ok(&format!("{page}{hook}action a\n  let t = Task.add({{title: draft}})?\n  draft = t.title\naction b\n  Task.add({{title: draft}})?\n  Task.add({{title: draft}}) else none\n  let t = Task.set(draft, {{done: true}})?\n  draft = t.title\nbutton \"a\" press=a\nbutton \"b\" press=b\n"));
    assert!(o.html.contains("let $t=(await RPC(\"Task.add\""), "{}", o.html);
    assert!(o.html.contains("(await MW(\"Task\",\"add\",[MDK(\"Task\",{\"title\":$draft.v})],$b,0));"), "{}", o.html);
    assert!(o.html.contains("MW(\"Task\",\"add\",[MDK(\"Task\",{\"title\":$draft.v})],$b,$l)"), "{}", o.html);
    assert!(o.html.contains("let $t=(await MW(\"Task\",\"set\""), "{}", o.html);
    // A local model's writes are the page's own, as they were.
    let o =
        ok("local model Jot\n  text: string\nstate d = \"\"\naction a\n  Jot.add({text: d})?\nbutton \"a\" press=a\n");
    assert!(o.html.contains("MD(\"Jot\",\"add\"") && !o.html.contains("MW("), "{}", o.html);
    // And on the back end a write is a write.
    let o = ok(&format!("{page}server fn make(title: string): Task\n  return Task.add({{title}})?\naction a\n  make(draft)?\nbutton \"a\" press=a\n"));
    assert!(o.server.unwrap().0.contains("MD(\"Task\",\"add\""));
}

#[test]
fn the_else_beside_a_write_is_handed_over_for_a_refusal_that_comes_later() {
    let o = ok(&format!("{TASK}{PAGE}state why = \"\"\naction say(words: string)\n  why = words\naction a\n  Task.add({{title: draft}}) else err => say(`${{err.kind}}: ${{err}}`)\n  draft = \"\"\nbutton \"a\" press=a\n"));
    let h = &o.html;
    // The handler is one fn: called if the write fails before it is sent, and by the runtime if it is refused after.
    assert!(h.contains("const $l=e=>($err$f=>(($err)=>"), "{h}");
    assert!(
        h.contains(
            "try{return (await MW(\"Task\",\"add\",[MDK(\"Task\",{\"title\":$draft.v})],$a,$l))}catch(e){return $l(e)}"
        ),
        "{h}"
    );
}

#[test]
fn pending_takes_an_action_a_resource_or_a_row() {
    let o = ok(&format!("{TASK}{PAGE}resource n: number = Task.count({{}}) else 0\nstate picked: Task? = none\naction a\n  Task.add({{title: draft}})?\nbutton \"a\" press=a disabled=pending(a)\ntext `${{pending(n)}} ${{pending(picked)}} ${{pending(all[0])}} ${{n}}`\n"));
    let h = &o.html;
    assert!(
        h.contains("PD($a)") && h.contains("PD($n)") && h.contains("PD($picked)") && h.contains("PD($all.v[0])"),
        "{h}"
    );
    // (Still refused: nothing to ask about.)
    let e = said("action a\n  let x = 1\nbutton \"a\" press=a disabled=pending()\n");
    assert!(e.contains("H083"), "{e}");
}

#[test]
fn the_back_end_answers_a_call_once() {
    let o = ok(&format!(
        "{TASK}{PAGE}server fn hello(): string\n  return \"hi\"\naction a\n  draft = hello()?\nbutton \"a\" press=a\n"
    ));
    let s = o.server.unwrap().0;
    // The part that remembers answers, its settings, and the models' own memory of a write's id.
    assert!(s.contains("MOTE_ONCE_MS") && s.contains("MOTE_ONCE_MOST"), "{s}");
    assert!(s.contains("mote_answered"), "{s}");
    assert!(s.contains("this call's id was used for another call"), "{s}");
    // The page: a call that got no answer is sent again under its id, and may take so long.
    assert!(o.html.contains("\"x-mote-call\"") && o.html.contains("AbortController"), "{}", o.html);
}
