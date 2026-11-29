//! What a large chat app asked of the model engine, third batch: `T.take` (one
//! row claimed by one caller), `caller.page` in a model's hook, and a model
//! named as a component is (the kit's `Command`) on the back end. (What each
//! does when it runs, with several callers at once, and reads that do not wait
//! for another call's `atomic`, is tests/engine_scale.real.mjs.)

use crate::build::compile_str;

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

fn page(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// The back end's JavaScript of a program.
fn server(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.server.map(|s| s.0).unwrap_or_default(),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

const JOB: &str =
    "model Job\n  kind: string\n  payload: json\n  state: string = \"waiting\"\n  tries: int = 0\n  due: time = now\n";
const PAGE: &str = "action go\n  log(f() else \"\")\nbutton \"go\" press=go\n";

#[test]
fn take_changes_the_first_row_a_filter_finds_and_gives_it() {
    let back = |body: &str| format!("{JOB}server fn f(): string\n{body}\n  return \"\"\n{PAGE}");
    // It gives the row, or none: so what it gives is looked at before it is used.
    let s = server(&back(
        "  let j = Job.take({state: \"waiting\"}, {state: \"running\"}, {order: \"due\"})?\n  if j\n    return j.kind",
    ));
    assert!(
        s.contains("MD(\"Job\",\"take\",[{\"state\":\"waiting\"},{\"state\":\"running\"},{\"order\":\"due\"}],0)"),
        "{s}"
    );
    assert!(
        said(&back("  let j = Job.take({state: \"waiting\"}, {state: \"running\"})?\n  return j.kind")).contains("H0")
    );
    // Inside `atomic` it stands in the block, as any operation does.
    let s = server(&back("  atomic\n    Job.take({state: \"waiting\"}, {tries: 1})?"));
    assert!(s.contains("MD(\"Job\",\"take\",[{\"state\":\"waiting\"},{\"tries\":1}],0,"), "{s}");
    // Its filter and its changes are typed as `setAll`'s are; its options have `order`, and no more.
    let bad = |call: &str| said(&back(&format!("  {call}?")));
    assert!(
        bad("Job.take({stat: \"waiting\"}, {state: \"running\"})").contains("H063]"),
        "{}",
        bad("Job.take({stat: 1}, {})")
    );
    assert!(bad("Job.take({state: \"waiting\"}, {tries: \"one\"})").contains("H067]"));
    assert!(bad("Job.take({state: \"waiting\"})").contains("H064]: `Job.take` takes (filter, changes, {order})"));
    let limit = bad("Job.take({}, {tries: 1}, {limit: 2})");
    assert!(limit.contains("H064]: `Job.take` has no option `limit`") && limit.contains("one row is taken"), "{limit}");
    assert!(bad("Job.take({}, {tries: 1}, {order: \"payload\"})")
        .contains("H064]: `order: \"payload\"` does not name a field"));
    assert!(bad("Job.take({}, {tries: 1}, {order: \"due desc\"})").is_empty());
    // A model with no rule is the back end's alone: the page cannot take from it.
    let closed = said(&format!(
        "{JOB}action go\n  Job.take({{state: \"waiting\"}}, {{state: \"running\"}})?\nbutton \"go\" press=go\n"
    ));
    assert!(
        closed.contains("H112]: `Job` has no `change` rule, so the page may not: `Job.take` is closed"),
        "{closed}"
    );
    // With a `change` rule the page may, under that rule: the fields the rule names, and no others.
    let ruled = format!("{JOB}  read anyone\n  change state if state == \"waiting\"\n");
    let h = page(&format!("{ruled}action go\n  let j = Job.take({{state: \"waiting\"}}, {{state: \"running\"}})?\n  log(j?.kind)\nbutton \"go\" press=go\n"));
    assert!(h.contains("RPC(\"Job.take\",[{\"state\":\"waiting\"},{\"state\":\"running\"}])"), "{h}");
    let other =
        said(&format!("{ruled}action go\n  Job.take({{state: \"waiting\"}}, {{tries: 3}})?\nbutton \"go\" press=go\n"));
    assert!(other.contains("H112]"), "{other}");
    // A local model has it too.
    let h = page("local model Note\n  title: string\n  done: bool = false\naction go\n  let n = Note.take({done: false}, {done: true}, {order: \"title\"})?\n  log(n?.title)\nbutton \"go\" press=go\n");
    assert!(h.contains("MD(\"Note\",\"take\",[{\"done\":false},{\"done\":true},{\"order\":\"title\"}])"), "{h}");
}

#[test]
fn a_hook_is_told_whether_the_page_is_writing() {
    let model = "model Upload\n  name: string\n  at: time = now\n  read anyone\n  add if me != none\n";
    let with = |hook: &str| {
        format!("{model}{hook}\nlive all: Upload[] = Upload.find({{}}) else []\nfor u in all\n  text u.name\n")
    };
    // Every hook has it, after its rows: a bool.
    let s = server(&with(
        "server before Upload.add(u)\n  if caller.page\n    u.at = 0\nserver before Upload.change(was, now)\n  if !caller.page\n    now.name = was.name\nserver after Upload.remove(u)\n  log(caller.page ? \"page\" : \"back end\")",
    ));
    assert!(s.contains("($u,$caller)") && s.contains("($was,$now,$caller)") && s.contains("$caller.page"), "{s}");
    assert!(said(&with("server before Upload.add(u)\n  u.name = caller.page")).contains("H0"));
    assert!(said(&with("server before Upload.add(u)\n  log(caller.who)")).contains("H063]"));
    // A hook still takes its rows and no more; one that calls a row `caller` has that row.
    assert!(
        said(&with("server before Upload.add(u, v)\n  log(u.name)")).contains("H110]: `before Upload.add` takes 1 row")
    );
    assert!(said(&with("server before Upload.change(now)\n  log(now.name)"))
        .contains("H110]: `before Upload.change` takes 2 rows"));
    assert_eq!(said(&with("server before Upload.add(caller)\n  log(caller.name)")), "");
    // Outside a hook there is no such name, and the message says where there is.
    let out = said(&with("server fn f(): bool\n  return caller.page"));
    assert!(out.contains("H020]: unknown name `caller`") && out.contains("in a model's hook"), "{out}");
    // (A fn a hook calls is handed it, as any value.)
    assert_eq!(
        said(&with("fn stamp(u: Upload, page: bool): number\n  return page ? u.at : 0\nserver before Upload.add(u)\n  u.at = stamp(u, caller.page)")),
        ""
    );
}

#[test]
fn a_model_named_as_a_component_is_the_model_on_the_back_end() {
    // The kit has components called Command, Dialog, Table and Select; the page draws them,
    // and the back end's code (a server fn, a fn only it uses, a hook, `server start`,
    // `server every`, `atomic`, a type) means the models.
    let mut src = String::new();
    for name in ["Command", "Dialog", "Table", "Select"] {
        src.push_str(&format!("model {name}\n  name: string\n  uses: int = 0\n  read anyone\n  add anyone\n"));
    }
    src.push_str(
        "server before Command.add(c)\n  if Command.has({name: c.name})? fail(\"taken\")?\n\
         server after Dialog.add(d)\n  Table.add({name: d.name})?\n\
         fn busiest(all: Command[]): Command?\n  return all.toSorted((a, b) => b.uses - a.uses)[0]\n\
         fn kept(name: string): Command?\n  return Command.one({name})?\n\
         server fn save(name: string): Command\n  let had = kept(name)?\n  if had\n    return had\n  return Command.add({name})?\n\
         server fn top(): Command?\n  let all: Command[] = Command.find({})?\n  return busiest(all)\n\
         server fn open(name: string): Dialog\n  atomic\n    Select.add({name})?\n    return Dialog.add({name})?\n\
         server start\n  if Command.count({})? == 0\n    Command.add({name: \"help\"})?\n\
         server every 60000\n  Select.del({name: \"old\"})?\n\
         live commands: Command[] = Command.find({}, {order: \"name\"}) else []\n\
         live tables: Table[] = Table.find({}) else []\n\
         state menu: json = {}\n\
         action keep\n  save(\"x\")?\n  open(\"y\")?\n  Select.add({name: \"z\"})?\n\
         column\n  for c in commands\n    text c.name\n  for t in tables\n    text t.name\n\
         \x20 Command\n    CommandInput nav=menu\n  Dialog open=false title=\"A dialog\"\n    text \"in it\"\n\
         \x20 Table\n    TableBody\n      TableRow\n        TableCell\n          text \"a\"\n\
         \x20 Select value=\"a\" options=[\"a\", \"b\"]\n  button \"Keep\" press=keep\n",
    );
    assert_eq!(said(&src), "");
    let s = server(&src);
    for call in [
        "MD(\"Command\",\"has\"",
        "MD(\"Command\",\"one\"",
        "MD(\"Command\",\"add\"",
        "MD(\"Command\",\"find\"",
        "MD(\"Command\",\"count\"",
        "MD(\"Table\",\"add\"",
        "MD(\"Dialog\",\"add\"",
        "MD(\"Select\",\"add\"",
        "MD(\"Select\",\"del\"",
    ] {
        assert!(s.contains(call), "{call}\n{s}");
    }
    // (Nothing of the kit's components went to the back end with them.)
    assert!(!s.contains("$CommandInput") && !s.contains("$TableRow"), "{s}");
    let h = page(&src);
    assert!(h.contains("MW(\"Select\",\"add\"") && h.contains("$CommandInput"), "{h}");
    // What is the page's is still not the back end's: a state, a component that is no model.
    let bad = said("model Command\n  name: string\n  read anyone\nstate draft = \"\"\nserver fn f(): number\n  return draft.length + Command.count({})?\nbutton \"go\" press={f()?}\n");
    assert!(bad.contains("H090]: a `server fn` runs on the back end, where the page's `draft` is not"), "{bad}");
}
