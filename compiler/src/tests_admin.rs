//! The back end's words an admin page is made of: `models.list()`, `models.of(name)`,
//! `auth.list`, `auth.sessions`, `app.info()`, `app.access()` (`types/e3.rs`, `emit/e3.rs`,
//! runtime/server/zz_admin.mote), and that a program without them has nothing of them.

use crate::build::{compile_str, compile_str_built};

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

const MODELS: &str = "model Thing\n  name: string\n  at: time = now\n  kept: string = \"\" hidden\n  by: id = me private\n  read if by == me\n  add if me != none\nlocal model Draft\n  text: string\n";

#[test]
fn a_model_chosen_at_run_time_is_the_engine_asked_by_name() {
    let src = format!(
        "{MODELS}server fn rows(model: string, mine: bool): json[] requires signedIn\n  if mine return models.of(model).as(me).find({{}}, {{limit: 5}})?\n  return models.of(model).find({{}})?\nserver fn swap(model: string, a: json, b: json): number requires signedIn\n  atomic\n    models.of(model).as(me).set(a, {{name: \"a\"}})?\n    models.of(model).del(b)?\n  return models.of(model).count({{}})?\nserver fn names(): string[] requires signedIn\n  let all = models.list()?\n  return all.map(m => m.name)\nstate n = 0\naction go\n  n = rows(\"Thing\", true)?.length + swap(\"Thing\", \"a\", \"b\")? + names()?.length\nbutton \"Go\" press=go\n"
    );
    let (page, server) = ok(&src);
    // Under the rules (the last 1) and past them (0); the name is a value, checked as the program runs.
    assert!(server.contains("(await MDGO($model,\"find\",[{},{\"limit\":5}],1))"), "{server}");
    assert!(server.contains("(await MDGO($model,\"find\",[{}],0))"), "{server}");
    // Inside `atomic`: in the block's own turn.
    assert!(server.contains("MDGO($model,\"set\",[$a,{\"name\":\"a\"}],1,"), "{server}");
    assert!(server.contains("MDGO($model,\"del\",[$b],0,"), "{server}");
    assert!(server.contains("(await MDGL())"), "{server}");
    // What each field was declared as, for the models the back end keeps (not a local one).
    assert!(
        server.contains("\nMDGT({Thing:{id:\"id\",name:\"string\",at:\"time\",kept:\"string\",by:\"id\"}});"),
        "{server}"
    );
    // No call of these names: the table has the program's fns and the models' own doors, no more.
    assert!(!server.contains("\"models."), "{server}");
    assert!(!page.contains("MDGO") && !page.contains("MDGL"), "the page has none of it");
}

#[test]
fn the_accounts_and_what_the_back_end_is() {
    let src = "server fn people(q: string): number requires signedIn\n  let all = auth.list({search: q, limit: 10})?\n  let one = auth.sessions(all.rows[0].id)?\n  return all.total + one.sessions.length + (all.next == none ? 0 : 1) + (one.who == none ? 0 : 1)\nserver fn about(): string requires signedIn\n  let info = app.info()?\n  let report: json = app.access()?\n  if secret(\"KEY\") == \"\" fail(\"unset\")?\n  return `${info.name} ${info.build} ${info.settings.length} ${env(\"PLAIN\")} ${report.calls.length}`\nstate n = 0\naction go\n  n = people(\"a\")? + about()?.length\nbutton \"Go\" press=go\n";
    let (page, server) = ok(src);
    assert!(server.contains("(await AULL({\"search\":$q,\"limit\":10}))"), "{server}");
    assert!(server.contains("(await AULS("), "{server}");
    assert!(server.contains("(await INFO())") && server.contains("(await INFA())"), "{server}");
    // The build is told its name (as api.json has it: sixteen hex digits), the settings it
    // reads, and, since the program asks, the access report.
    let told = server.split("\nINFS(").nth(1).expect("the build says what it is");
    assert!(told.starts_with("{name:\"Page\",build:\""), "{told}");
    let build = &told["{name:\"Page\",build:\"".len()..];
    assert!(build[..16].chars().all(|c| c.is_ascii_hexdigit()) && build[16..].starts_with("\","), "{told}");
    // (The report is written without its line ends: a string of JSON holds none of its own.)
    assert!(told.contains("env:[\"PLAIN\"],secrets:[\"KEY\"]},{\"program\": \"page.mote\","), "{told}");
    assert!(told.contains("\"worth_a_look\"") && told.contains("\"name\": \"about\""), "{told}");
    assert!(!server.contains("@@mote"), "no mark is left where the build's name and the report go");
    assert!(!page.contains("AULL") && !page.contains("INFO("), "the page has none of it");
    // Without `app.access()` the report is not kept.
    let (_, lean) = ok(&src.replace("  let report: json = app.access()?\n", "").replace(" ${report.calls.length}", ""));
    assert!(lean.contains("secrets:[\"KEY\"]});") && !lean.contains("worth_a_look"), "{lean}");
}

#[test]
fn a_page_may_say_none_of_them() {
    let no = said(&format!(
        "{MODELS}state n = 0\naction pry\n  let a = models.list()?\n  let b = models.of(\"Thing\").find({{}})?\n  let c = models.of(\"Thing\").as(me).get(\"x\")?\n  let d = auth.list({{}})?\n  let e = auth.sessions(\"x\")?\n  let f = app.info()?\n  let g: json = app.access()?\n  n = a.length\nbutton \"Pry\" press=pry\n"
    ));
    assert!(no.contains("H160]: `models.list` is the back end's: it does not ask who is calling"), "{no}");
    assert_eq!(no.matches("H160]: `models.of` is the back end's").count(), 2, "{no}");
    assert!(no.contains("H092]: `auth.list` is the back end's"), "{no}");
    assert!(no.contains("H092]: `auth.sessions` is the back end's"), "{no}");
    assert!(no.contains("H161]: `app.info` is the back end's"), "{no}");
    assert!(no.contains("H161]: `app.access` is the back end's"), "{no}");
    assert!(no.contains("call it in a `server fn` whose `requires` says who may"), "{no}");
}

#[test]
fn said_wrongly_each_is_told_how_it_is_said() {
    let no = said(&format!(
        "{MODELS}server fn wrong(name: string): number requires signedIn\n  models.of(name).drop()?\n  models.of(name).addAll([])?\n  models.of(name)\n  models.of(name).as(me)\n  models.of().find({{}})?\n  models.of(1).find({{}})?\n  models.every()?\n  models.list(name)?\n  app.version()?\n  app.info(name)?\n  auth.list({{search: 1}})?\n  auth.sessions()?\n  return 1\nstate n = 0\naction go\n  n = wrong(\"Thing\")?\nbutton \"Go\" press=go\n"
    ));
    assert!(no.contains("H160]: a model chosen at run time has no `drop`"), "{no}");
    assert!(no.contains("H160]: a model chosen at run time has no `addAll`"), "{no}");
    assert!(no.contains("H160]: `models.of(name)` is followed by an operation"), "{no}");
    assert!(no.contains("H160]: `models.of(name).as(me)` goes before an operation"), "{no}");
    assert!(no.contains("H160]: `models.of` takes a model's name"), "{no}");
    assert!(no.contains("the name of the model `models.of` takes is string, not number"), "{no}");
    assert!(no.contains("H160]: models has no `every`"), "{no}");
    assert!(no.contains("H160]: `models.list` takes nothing"), "{no}");
    assert!(no.contains("H161]: app has no `version`"), "{no}");
    assert!(no.contains("H161]: `app.info` takes nothing"), "{no}");
    assert!(no.contains("`search` is string?, not number"), "{no}");
    assert!(no.contains("H064]: `auth.sessions` takes someone's id"), "{no}");
    assert!(no.contains("get one find count has search searchCount add set del"), "the fix names what there is: {no}");
}

#[test]
fn a_name_of_the_program_s_own_is_not_taken_for_them() {
    // A state called `models`, a parameter called `app`: the program's, as before.
    let (page, _) = ok("state models = [\"a\", \"b\"]\nfn first(app: {info: string}): string = app.info\ntext `${models.length} ${first({info: \"x\"})}`\n");
    assert!(!page.contains("MDGL") && !page.contains("INFO("), "{page}");
}

#[test]
fn a_program_that_says_none_of_them_carries_none() {
    let (_, server) = ok(&format!(
        "{MODELS}server fn mine(): number requires signedIn\n  let who = auth.find(\"a@b.c\")?\n  return Thing.as(me).count({{}})? + (who == none ? 0 : 1)\nstate n = 0\naction go\n  n = mine()?\nbutton \"Go\" press=go\n"
    ));
    for part in ["MDGO", "MDGL", "MDGT(", "AULL", "AULS", "INFS(", "INFA", "INFO("] {
        assert!(!server.contains(part), "`{part}` is in a back end that asked for none of it");
    }
}

#[test]
fn the_access_report_says_what_a_fn_reaches_by_a_name_chosen_as_it_runs() {
    let src = format!(
        "{MODELS}rule staff = exists(Thing, {{by: me, name: \"staff\"}})\nserver fn peek(model: string): json[] requires staff\n  return models.of(model).find({{}})?\nserver fn poke(model: string, key: string): json requires staff\n  return models.of(model).as(me).set(key, {{name: \"x\"}})?\nserver fn who(): number requires staff\n  return (auth.list({{}})?).total\nstate n = 0\naction go\n  n = peek(\"Thing\")?.length\nbutton \"Go\" press=go\n"
    );
    let o = compile_str_built(&src).unwrap_or_else(|e| panic!("{}", e[0].human()));
    let program = o.program.expect("a back end");
    let schema = o.models.expect("models").schema;
    let report = crate::access::survey(&program, &schema, &o.sources, "app.mote").text(None);
    let report = report.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(report.contains("reads any model, chosen as it runs (`models.of`), with no rule asked"), "{report}");
    assert!(report.contains("requires, written out: exists(Thing, {by: me, name: \"staff\"}) writes any model, chosen as it runs (`models.of`), under its rules, as me"), "{report}");
    assert!(report.contains("auth.list"), "{report}");
}
