//! Later, durably, and tested: `job fn` and `jobs.…`, `server on jobFailed`, `server at`,
//! the back end's one clock, what waits inside `atomic`, `migrate`, and `test` blocks
//! (`mote test`).

use crate::build::{compile_str, compile_str_test};

/// The page, and the back end's module.
fn ok(src: &str) -> (String, String) {
    match compile_str(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// The back end as `mote test` builds it.
fn tested(src: &str) -> String {
    match compile_str_test(src) {
        Ok(o) => o.server.map(|s| s.0).unwrap_or_default(),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// What is said of a source that is refused: each message with its fix.
fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// What a build is warned of (and is built all the same).
fn warned(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.warnings.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n"),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

const PAGE: &str = "action go\n  ask(\"x\")?\nbutton \"go\" press=go\n";

#[test]
fn a_job_fn_is_queued_by_its_name_and_run_by_a_worker() {
    let src = format!(
        "job fn welcome(user: string, n: number) retries=3 timeout=60000\n  log(user, n)\njob fn sweep(room: string) unique as me\n  log(room)\nserver fn ask(who: string): string\n  let id = welcome(who, 1)\n  sweep.in(60000, who)\n  sweep.at(now() + 5, who)\n  return id\n{PAGE}"
    );
    let (page, server) = ok(&src);
    // The name queues it (and waits for the row to be written); `.at` and `.in` say when it is due.
    assert!(server.contains("async function $welcome($user,$n){return JOBQ(\"welcome\",[$user,$n])}"));
    assert!(server
        .contains("$welcome.at=(w,...a)=>JOBQ(\"welcome\",a,w);$welcome.in=(m,...a)=>JOBQ(\"welcome\",a,NOW()+m);"));
    assert!(server.contains("let $id=(await $welcome.call(this,$who,1));"));
    assert!(server.contains("(await $sweep.in(60000,$who));(await $sweep.at((NOW()+5),$who));"));
    // Its work is a fn of another name, with the types its arguments are checked against when it runs, and its options.
    assert!(server.contains("function $job$welcome($user,$n){LOGP($user,$n);}"));
    assert!(
        server.contains("JOBS({\"welcome\":[$job$welcome,[\"s\",\"n\"],[\"user\",\"n\"],{retries:3,timeout:60000,unique:false,me:false}],\"sweep\":[$job$sweep,[\"s\"],[\"room\"],{retries:5,timeout:300000,unique:true,me:true}]},{"),
        "{server}"
    );
    // A program with a job has the models' database, models or not; the queue is not a call a page can make.
    assert!(server.contains("MDS({},{app:\"Page\"") && server.contains("mote_jobs"));
    assert!(!server.contains("\"welcome\":[$welcome") && !server.contains("\"job$welcome\":"), "no door: {server}");
    assert!(!page.contains("welcome") && !page.contains("JOBQ"));
    // `jobs.…`, for the back end's own code.
    let src = format!(
        "job fn sweep(room: string)\n  log(room)\nserver fn ask(id: string): string\n  let all = jobs.list({{name: \"sweep\", state: \"failed\"}})?\n  if all.length > 0 && all[0].tries > 1 jobs.retry(all[0].id)?\n  let gone = jobs.cancel(id)?\n  return gone ? all[0].words : all[0].kind\n{PAGE}"
    );
    let (_, server) = ok(&src);
    assert!(server.contains("(await JOBL({\"name\":\"sweep\",\"state\":\"failed\"}))"));
    assert!(server.contains("(await JOBR($all[0].id))") && server.contains("(await JOBC($id))"));
}

#[test]
fn what_a_job_fn_may_not_be() {
    let job = "job fn sweep(room: string)\n  log(room)\n";
    // A page cannot queue one, nor reach `jobs`.
    let no = said(&format!("{job}action go\n  sweep(\"den\")\nbutton \"go\" press=go\n"));
    assert!(no.contains("H142]: `sweep` is a `job fn`: the back end queues it, and a page cannot"), "{no}");
    assert!(no.contains("queue it in a `server fn` the page may call, which says who may"), "{no}");
    let no = said(&format!("{job}action go\n  sweep.in(5, \"den\")\nbutton \"go\" press=go\n"));
    assert!(no.contains("H142]: `sweep` is a `job fn`"), "{no}");
    let no = said(&format!("{job}action go\n  jobs.cancel(\"x\")?\nbutton \"go\" press=go\n"));
    assert!(no.contains("H142]: `jobs` is the back end's: a page cannot list, cancel or retry a job"), "{no}");
    // Its arguments are kept as JSON: no bytes, no handle; each has a type; it gives nothing back.
    let no = said("job fn keep(data: bytes)\n  log(data.length)\ntext \"x\"\n");
    assert!(no.contains("H140]: `job fn keep`: `data` holds bytes") && no.contains("pass the file's id"), "{no}");
    let no = said("shape Pack\n  name: string\n  data: bytes\njob fn keep(p: Pack)\n  log(p.name)\ntext \"x\"\n");
    assert!(no.contains("H140]: `job fn keep`: `p` holds bytes"), "{no}");
    let no = said("job fn keep(dir: folder)\n  log(dir.path)\ntext \"x\"\n");
    assert!(
        no.contains("H140]: `job fn keep`: `dir` is a `folder`, which does not outlive the call that made it"),
        "{no}"
    );
    assert!(said("job fn loose(what)\n  log(what)\ntext \"x\"\n").contains("H060]: parameter `what` needs a type"));
    let no = said("job fn answer(n: number): number\n  return n\ntext \"x\"\n");
    assert!(no.contains("H140]: `job fn answer` gives nothing back: it runs later, and nobody is waiting"), "{no}");
    // What follows its parameters.
    let no = said("job fn odd(n: number) retries=many\n  log(n)\ntext \"x\"\n");
    assert!(no.contains("H140]: `retries=` of a `job fn` is a number written out"), "{no}");
    let no = said("job fn odd(n: number) often\n  log(n)\ntext \"x\"\n");
    assert!(
        no.contains("H140]: after a `job fn`'s parameters come only `retries=`, `timeout=`, `unique` and `as me`"),
        "{no}"
    );
    // How it is called: its arguments are checked; what it gives is the job's id, a text, which cannot fail.
    let back = |line: &str| format!("{job}server fn ask(x: string): string\n{line}\n  return x\n{PAGE}");
    assert!(said(&back("  sweep(3)")).contains("H067]"), "an argument of the wrong type");
    assert!(
        said(&back("  sweep.in(\"soon\", x)")).contains("how long until the job is due, in milliseconds, is number")
    );
    assert!(said(&back("  sweep.at(now(), 3)")).contains("H067]: what `sweep` takes is string, not number"));
    assert!(said(&back("  sweep.at(now(), x, x)"))
        .contains("H064]: `sweep` takes 1 value, and after the first this gives 2"));
    let no = said(&back("  sweep.soon(x)"));
    assert!(
        no.contains("H140]: a `job fn` has no `soon`") && no.contains("`sweep.in(ms, …)` for that long from now"),
        "{no}"
    );
    assert!(said(&back("  let n: number = sweep(x)")).contains("H067]"), "what it gives is a text");
    assert!(said(&back("  sweep(x)?")).contains("H080]: `?` is for a value that can fail, and this cannot"));
    assert!(said(&back("  jobs.forget(x)?"))
        .contains("H063]: jobs has no `forget` (jobs has list({name, state}), cancel(id), retry(id))"));
    assert_eq!(said(&back("  let id = sweep(x)\n  jobs.cancel(id)?")), "");
}

#[test]
fn server_on_job_failed_hears_what_was_given_up_on() {
    let src = format!(
        "job fn sweep(room: string)\n  log(room)\nserver on jobFailed(j)\n  log(j.name, j.args[0], j.tries, j.words, j.kind, j.id)\nserver fn ask(x: string): string\n  return sweep(x)\n{PAGE}"
    );
    let (_, server) = ok(&src);
    assert!(server.contains("JOBH($onjob$3_1);"));
    assert!(server.contains("LOGP($j.name,$j.args[0],$j.tries,$j.words,$j.kind,$j.id)"));
    let no = said("job fn sweep(room: string)\n  log(room)\nserver on jobFailed(j)\n  log(j.missing)\ntext \"x\"\n");
    assert!(no.contains("H06"), "what it is handed has no such field: {no}");
    let no = said("job fn sweep(room: string)\n  log(room)\nserver on jobFailed(a, b)\n  log(a.name)\ntext \"x\"\n");
    assert!(no.contains("H140]: `server on jobFailed` is handed the job: one value"), "{no}");
}

#[test]
fn server_at_names_a_time_of_day() {
    let (_, server) = ok("server at \"03:00\"\n  log(\"night\")\nserver at \"mon,thu 18:30\" zone=\"America/New_York\"\n  log(\"evening\")\ntext \"x\"\n");
    assert!(
        server.contains("AT([[\"server at (line 1)\",{days:[],hour:3,minute:0,zone:\"UTC\"},$at$1_1],[\"server at (line 3)\",{days:[1,4],hour:18,minute:30,zone:\"America/New_York\"},$at$3_1]]);"),
        "{server}"
    );
    // (It writes down what it ran in the models' database: a program with one has it.)
    assert!(server.contains("MDS({},{app:\"Page\"") && server.contains("mote_ran"));
    let bad = |spec: &str| said(&format!("server at {spec}\n  log(\"x\")\ntext \"x\"\n"));
    assert!(bad("\"25:00\"").contains("H141]: `server at \"25:00\"`: `25:00` is not a time of day"));
    assert!(
        bad("\"9:00\"").contains("H141]") && bad("\"09:60\"").contains("H141]") && bad("\"noon\"").contains("H141]")
    );
    assert!(bad("\"funday 09:00\"").contains("`funday` is not a day: there are sun, mon, tue, wed, thu, fri, sat"));
    assert!(bad("\"mon 09:00 sharp\"").contains("H141]: `server at \"mon 09:00 sharp\"`: it is a time of day"));
    assert!(bad("\"09:00\" zone=\"Mars\"").contains("H141]: `zone=\"Mars\"` is not a zone's name"));
    assert!(bad("\"09:00\" zone=5").contains("H141]: `zone=` of a `server at` is a zone's name in quotes"));
    assert_eq!(bad("\"sun 00:00\" zone=\"UTC\""), "");
}

#[test]
fn the_back_end_asks_the_time_of_one_clock() {
    let src = "model Note\n  text: string\n  at: time = now\n  read anyone\nserver fn ask(x: string): number\n  return now() + Date.now()\naction go\n  log(ask(\"x\") else 0)\n  log(now() + Date.now())\nbutton \"go\" press=go\n";
    let (page, server) = ok(src);
    assert!(server.contains("return (NOW()+NOW());"));
    assert!(server.contains("NOW=()=>clka??Date.now()"), "the clock itself: {server}");
    // (A row's `= now`, and `time.next` with no moment given, ask it too.)
    assert!(server.contains("\"now\"){l=NOW()}") || server.contains("=NOW()"));
    // The page's clock is the browser's, as it was.
    assert!(page.contains("console.log((Date.now()+Date.now()))") && !page.contains("NOW()+NOW()"));
}

#[test]
fn inside_atomic_only_the_data_waits() {
    let model = "model Note\n  text: string\n  read anyone\n";
    let back = |body: &str| {
        format!("{model}job fn tell(id: string)\n  log(id)\nfn mail(to: string)\n  net.send(\"POST\", \"https://mail.example\", {{body: {{to}}}})?\nfn deep(to: string)\n  mail(to)?\nserver fn ask(x: string): string\n  atomic\n{body}\n  return x\n{PAGE}")
    };
    let w = warned(&back("    Note.add({text: x})?\n    net.send(\"POST\", \"https://other.example\", {body: {x}})?"));
    assert!(w.contains("page.mote:13:5: error[H144]: inside `atomic` nothing waits but the data, and `net.send` waits on something else"), "{w}");
    assert!(w.contains("do it before or after the block, or queue a `job fn` inside it: a job queued in the block runs only if the block is kept"), "{w}");
    // Through a fn the block calls, however far down: it says through what.
    let w = warned(&back("    Note.add({text: x})?\n    deep(x)?"));
    assert!(w.contains("`deep(…)` waits on something else (it calls `mail(…)`, and it calls `net.send`)"), "{w}");
    // A program that is run, a battery, another back end.
    assert!(warned(&back("    proc.run([\"sleep\", \"1\"])?")).contains("`proc.run` waits on something else"));
    assert!(warned(&back("    let z = zip.deflate(bytes(x))?\n    log(z.length)"))
        .contains("`zip.deflate` waits on something else"));
    let ext = format!("{model}extern server fn price(sku: string): number at env(\"PRICING_URL\")\nserver fn ask(x: string): string\n  atomic\n    Note.add({{text: `${{price(x)?}}`}})?\n  return x\n{PAGE}");
    assert!(
        warned(&ext).contains("`price(…)` waits on something else (another back end answers it)"),
        "{}",
        warned(&ext)
    );
    // `detach` in a block: its work is outside it.
    let w = warned(&back("    Note.add({text: x})?\n    detach mail(x)"));
    assert!(w.contains("H144]: `detach mail(…)` inside `atomic` begins its work outside the block"), "{w}");
    assert!(w.contains("make the work a `job fn` and queue it inside"), "{w}");
    // What is the data's own: models, sql, accounts, a job queued, a hash, a file of the data folder.
    let fine = "    Note.add({text: x})?\n    let d = sql.open(\"shop\")?\n    sql.run(d, \"select 1\")?\n    tell(x)\n    log(crypto.hash(x)?)\n    fs.append(\"log.txt\", x)?\n    if x == \"\" fail(\"no\")?";
    assert_eq!(warned(&back(fine)), "");
    // Outside a block, and after it, anything.
    assert_eq!(warned(&format!("{model}server fn ask(x: string): string\n  atomic\n    Note.add({{text: x}})?\n  net.send(\"POST\", \"https://other.example\", {{}})?\n  return x\n{PAGE}")), "");
    // (A local of a battery's name is a value.)
    assert_eq!(warned(&format!("{model}server fn ask(x: string): string\n  let net = {{send: 1}}\n  atomic\n    Note.add({{text: `${{net.send}}`}})?\n  return x\n{PAGE}")), "");
}

#[test]
fn a_migrate_block_runs_once_for_a_database() {
    let src = "model Note\n  text: string\n  size: int = 0\n  read anyone\nmigrate \"note sizes\"\n  for n in Note.find({})?\n    Note.set(n.id, {size: n.text.length})?\n  sql.run(sql.open(\"app\")?, \"update Note set text = trim(text)\")?\ntext \"x\"\n";
    let (page, server) = ok(src);
    assert!(server.contains("MIG([[\"note sizes\",\"migrate (line 5)\",$migrate$5_1]]);"));
    assert!(server.contains("mote_migrated") && !page.contains("migrate"));
    let no = said("migrate \"one\"\n  log(1)\nmigrate \"one\"\n  log(2)\ntext \"x\"\n");
    assert!(no.contains("H145]: `migrate \"one\"` is written twice (the other is at line 1)"), "{no}");
    assert!(no.contains("a migration's name is how a database knows it has been run"), "{no}");
    assert!(said("migrate \"\"\n  log(1)\ntext \"x\"\n").contains("H145]: a `migrate` has a name"));
    // It waits on nothing but the data: a request in one is refused, since every start would wait on it.
    let no = said("model Note\n  text: string\n  read anyone\nmigrate \"fetch\"\n  let t = net.text(\"https://example.com\")?\n  Note.add({text: t})?\ntext \"x\"\n");
    assert!(
        no.contains("H145]: a `migrate` block changes the data and waits on nothing else, and `net.text` does"),
        "{no}"
    );
}

#[test]
fn a_test_is_checked_by_every_build_and_written_by_mote_test() {
    let src = "model Note\n  text: string\n  by: id = me\n  read if by == me\n  add if me != none\njob fn tell(id: string)\n  net.send(\"POST\", \"https://hook.example\", {body: {id}})?\nserver fn add(text: string): Note requires signedIn\n  let n = Note.add({text})?\n  tell(n.id)\n  return n\ntest \"a note is told\"\n  given net \"https://hook.example*\" answers {status: 200, json: {ok: true}}\n  clock \"2026-03-01T09:00\"\n  as \"ada@example.com\"\n  let n = add(\"one\")?\n  expect Note.count({}) == 1\n  expect queued(tell).length == 1\n  run jobs\n  expect sent(net)[0].url.startsWith(\"https://hook.\")\n  clock +1 day\n  as none\n  expect add(\"two\") fails \"sign in first\"\n  expect add(\"two\") fails kind \"signin\"\n  trusted\n    Note.add({text: \"three\", by: n.by})?\n    expect Note.count({}) == 2\naction go\n  add(\"x\")?\nbutton \"go\" press=go\n";
    // A build has none of it.
    let (page, server) = ok(src);
    assert!(!server.contains("TEXP") && !server.contains("MOTE$") && !server.contains("a note is told"));
    assert!(server.contains("SRV({") && !page.contains("a note is told"));
    // `mote test`'s: the whole back end as a fn, with the harness where the listener would be.
    let t = tested(src);
    // (After the stand-in where a fn's constructor was, as in every back end.)
    assert!(
        t.starts_with("// Made by mote test: do not edit.\nfunction MOTEH(){")
            && t.contains("MOTEH();\nasync function MOTE$(T$){const TESTM=1;\n"),
        "{t}"
    );
    assert!(t.ends_with(",MOTE$,T$,0);\n}\nMOTE$();\n") && !t.contains("SRV({"));
    assert!(t.contains(
        "return TEST([[\"a note is told\",\"line 12\",$test$12_1]],{\"add\":[$add,[\"s\"],[\"text\"],\"signedIn\""
    ));
    // Each line says which it is; a call of a `server fn` and a model's operation go through the door.
    assert!(t.contains("TLN(16,\"\");let $n=(await TCALL(\"add\",[\"one\"]));"));
    assert!(t.contains("TEXP(17,\"\",\"==\",(await TCALL(\"Note.count\",[{}])),1);"));
    assert!(t.contains("TGIVEN(\"net\",\"https://hook.example*\",{\"status\":200,\"json\":{\"ok\":true}});"));
    assert!(
        t.contains("(await TCLK(14,\"\",\"2026-03-01T09:00\",null));")
            && t.contains("(await TCLK(21,\"\",1,\"day\"));")
    );
    assert!(t.contains("(await TASP(\"ada@example.com\"));") && t.contains("(await TASP(null));"));
    assert!(t.contains("TEXP(18,\"\",\"==\",(await TQ(\"tell\")).length,1);") && t.contains("(await TRUN());"));
    assert!(t.contains("TSENT(\"net\")[0].url.startsWith(\"https://hook.\")"));
    assert!(t.contains("(await TFAIL(23,\"\",async()=>(await TCALL(\"add\",[\"two\"])),\"sign in first\",null));"));
    assert!(t.contains("(await TFAIL(24,\"\",async()=>(await TCALL(\"add\",[\"two\"])),null,\"signin\"));"));
    // In `trusted`, the back end's own: the engine, past the rules.
    assert!(t.contains("{TLN(26,\"\");(await MD(\"Note\",\"add\",[{\"text\":\"three\",\"by\":$n.by}],0));TLN(27,\"\");TEXP(27,\"\",\"==\",(await MD(\"Note\",\"count\",[{}],0)),2);}"));
    // (The server fn's own body is the back end's, as ever.)
    assert!(t.contains(
        "let $n=(await MD(\"Note\",\"add\",[{\"text\":$text}],0));(await $tell.call(this,$n.id));return $n;"
    ));
}

#[test]
fn what_a_test_may_not_say() {
    let model = "model Note\n  text: string\n  read anyone\n  add if me != none\njob fn sweep(room: string)\n  log(room)\nserver fn add(text: string): Note\n  return Note.add({text})?\n";
    let test = |lines: &str| said(&format!("{model}test \"one\"\n{lines}\ntext \"x\"\n"));
    assert_eq!(test("  expect add(\"x\").text == \"x\"\n  expect Note.count({}) > 0\n  expect true"), "");
    assert!(
        test("  expect \"words\"").contains("H143]: `expect` takes what is to be true: a comparison, or a yes or no")
    );
    assert!(test("  expect add(3).text == \"x\"").contains("H067]"), "a test is type-checked");
    assert!(test("  expect add(\"x\").text fails")
        .contains("H143]: `expect … fails` takes a call that can fail, and this cannot"));
    assert!(test("  expect add(\"x\") fails 3").contains("H01"), "the words are a text");
    assert!(test("  as 7").contains("who a test's lines are run as (an email) is string, not number"));
    assert!(test("  clock +3 fortnights").contains("H143]: `clock +… fortnights`: `fortnights` is not a span of time"));
    assert!(test("  clock 12").contains("what a test's clock is set to is string, not number"));
    assert!(test("  given mail \"x\" answers {status: 200}")
        .contains("H143]: `given mail`: a test stands in for `net`, `proc` and `dns`"));
    assert!(test("  given net \"x\" answers {status: \"fine\"}").contains("`status` is number?, not string"));
    assert!(test("  given net \"x\"").contains("H143]: `given` says what a request is answered"));
    assert!(test("  expect queued(add).length == 1").contains("H143]: `queued` takes a `job fn`'s name"));
    assert!(test("  expect sent(letters).length == 1")
        .contains("H143]: `sent` takes what was sent through: net, notify, emit, proc or dns"));
    assert!(test("  let n = nothing + 1").contains("H020]: unknown name `nothing`"));
    // Two of one name; one with none.
    let no = said("test \"one\"\n  expect true\ntest \"one\"\n  expect true\ntext \"x\"\n");
    assert!(no.contains("H143]: `test \"one\"` is written twice (the other is at line 1)"), "{no}");
    assert!(said("test \"\"\n  expect true\ntext \"x\"\n").contains("H143]: a `test` has a name"));
    // Outside a test its words are names like any other.
    let no = said(&format!("{model}server fn ask(x: string): number\n  return queued(sweep).length\n{PAGE}"));
    assert!(no.contains("H020]: unknown name `queued`"), "{no}");
    let (_, server) = ok("state expect = 1\nstate clock = 2\nstate given = 3\nstate run = 4\naction go\n  expect = clock + given + run\nbutton \"go\" press=go\ntext `${expect}`\n");
    assert_eq!(server, "", "a page that names a state `expect` is as it was");
    // A program whose only back end is its tests has none when built.
    let (_, server) =
        ok("fn double(n: number): number = n * 2\ntest \"doubling\"\n  expect double(2) == 4\ntext `${double(1)}`\n");
    assert_eq!(server, "");
    assert!(tested(
        "fn double(n: number): number = n * 2\ntest \"doubling\"\n  expect double(2) == 4\ntext `${double(1)}`\n"
    )
    .contains("TEXP(3,\"\",\"==\",$double(2),4)"));
}

#[test]
fn a_build_names_the_settings_of_jobs_and_schedules() {
    let src = format!("job fn sweep(room: string)\n  log(room)\nserver at \"03:00\"\n  log(\"night\")\nserver fn ask(x: string): string\n  return sweep(x)\n{PAGE}");
    let o = compile_str(&src).ok().unwrap();
    let example = crate::ops::env_example(&o.env, &o.server.unwrap().0);
    for name in ["# MOTE_JOBS=4", "# MOTE_JOBS_DONE=24h", "# MOTE_JOBS_FAILED=30d", "# MOTE_AT_LATE=1h"] {
        assert!(example.contains(&format!("\n{name}\n")), "{name} in\n{example}");
    }
    // A back end with neither names none of them.
    let o = compile_str(&format!("server fn ask(x: string): string\n  return x\n{PAGE}")).ok().unwrap();
    let example = crate::ops::env_example(&o.env, &o.server.unwrap().0);
    assert!(!example.contains("MOTE_JOBS") && !example.contains("MOTE_AT_LATE"), "{example}");
}

// ---- With rows on the open line: what follows a turn that is kept.

#[test]
fn after_a_turn_is_kept_pages_are_told_then_jobs_woken_then_after_hooks_run() {
    let src = "model Note\n  text: string\n  read anyone\n  add anyone\njob fn send(id: string)\n  log.info(id)\nserver after Note.add(n)\n  log.info(n.text)\nserver fn add(text: string): string\n  let id = \"\"\n  atomic\n    let n = Note.add({text})?\n    send(n.id)\n    id = n.id\n  return id\nlive notes: Note[] = Note.find({}, {order: \"text\"}) else []\naction go\n  add(\"a\")?\nbutton \"go\" press=go\nfor n in notes\n  text n.text\n";
    let (_, server) = ok(src);
    // What waited on the turn (a job queued in it) is handed to what tells the pages and runs the hooks.
    assert!(server.contains("await MXD(mds,a.changes,a.after)"), "the turn's end does not hand on what waited");
    let done = &server[server.find("MXD=async(a,b,c)=>").expect("modelDone takes what waited")..];
    let (told, woken, hooks) = (done.find("MXT(a,b)"), done.find(" of c??[])"), done.find("\"after add\""));
    assert!(told.is_some() && told < woken && woken < hooks, "{told:?} {woken:?} {hooks:?}: {}", &done[..600]);
}

// ---- With writes that show at once: a test has no page.

#[test]
fn a_write_that_shows_at_once_is_the_pages_and_never_the_back_ends_or_a_tests() {
    let src = "model Note\n  text: string\n  check text.length > 0 else \"say something\"\n  read anyone\n  add anyone\nmodel Kept\n  text: string\n  confirmed\n  read anyone\n  add anyone\njob fn later(text: string)\n  Note.add({text})?\nserver after Note.add(n)\n  Kept.add({text: n.text})?\nserver fn both(text: string): string\n  Note.add({text})?\n  later(text)\n  return text\ntest \"an empty note is refused\"\n  expect Note.add({text: \"\"}) fails \"say something\"\n  expect Note.add({text: \"a\"}).text == \"a\"\naction note\n  Note.add({text: \"a\"})?\naction keep\n  Kept.add({text: \"a\"})?\n  both(\"b\")?\nbutton \"note\" press=note\nbutton \"keep\" press=keep\n";
    let (page, server) = ok(src);
    // In the page: the one model's write shows at once, the `confirmed` one's is a call that is waited for.
    assert!(page.contains("MW(\"Note\",\"add\"") && page.contains("RPC(\"Kept.add\""), "{page}");
    // On the back end (a `server fn`, a hook, a job) a write is the engine's own, in the build and in a test's.
    for (what, js) in [("the back end", server), ("a test's back end", tested(src))] {
        assert!(!js.contains("MW(") && !js.contains("MWS("), "{what} has a page's write in it");
        assert!(js.contains("mote_answered"), "{what} does not keep what it answered");
    }
    // A test's own write goes through the door and is answered in the same line: a refusal is there to expect.
    assert!(tested(src).contains("TCALL(\"Note.add\""), "a test's write is not asked at the door");
}
