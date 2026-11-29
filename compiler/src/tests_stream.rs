//! Logs and facts (`stream.rs`, `types/stream.rs`): `log Events`, the event log, and `fact Event`,
//! the analytics store, declared like a model; what each is handed to the runtime as, and what is
//! refused (H200 to H214), each with its fix. A program that says neither has none of it.

use crate::build::{compile_str, compile_str_built};

fn ok(src: &str) -> (String, String) {
    match compile_str_built(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A program of a log and a fact, with `more` after them.
fn shop(more: &str) -> String {
    format!(
        "app \"Shop\"\n\nlog Events\n  plan: string = \"\"\n  keep 7 days\n  capture\n\nfact Event\n  plan: string = \"\"\n  total: number = 0\n  keep 400 days\n  rollup daily by name, day count, uniq(who)\n\nserver on Events(batch) as store\n  Event.addAll(batch)?\n\n{more}\ntext \"Hi\"\n"
    )
}

fn refused(src: &str, code: &str, words: &[&str]) {
    let s = said(src);
    assert!(s.contains(code), "wanted {code}:\n{s}\n--- of:\n{src}");
    for w in words {
        assert!(s.contains(w), "wanted {w:?} in:\n{s}");
    }
}

#[test]
fn a_log_and_a_fact_are_declared_like_models_with_their_fields_already_there() {
    let (page, server) = ok(&shop(
        "server fn send(n: number): number\n  return Events.appendAll([{name: \"screen\", who: \"ada\", plan: \"pro\"}])?\n\nserver fn ask(): json\n  let t = Event.trend({last: \"7 days\", every: \"day\", by: \"plan\"})?\n  let f = Event.funnel({steps: [\"screen\", \"checkout\"], within: 24})?\n  let r = Event.retention({every: \"week\", periods: 8})?\n  let d = Event.rollup(\"daily\", {last: \"7 days\"})?\n  return {t, f, r, d, s: Events.stats()?}\n",
    ));
    // What the runtime is told: each one's fields (the defaults, then its own), its lines.
    assert!(server.contains("STS({Events:{"), "{server}");
    for f in ["at:", "name:", "who:", "session:", "app:", "props:", "plan:", "id:"] {
        assert!(server.contains(f), "{f} in {server}");
    }
    assert!(server.contains("fact:0,keep:[7,0],capture:1"), "{server}");
    assert!(server.contains("fact:1,keep:[400,0],order:[\"app\",\"name\",\"at\"],part:\"month\""), "{server}");
    assert!(server.contains("rollups:[{name:\"daily\",by:[\"name\",\"day\"],m:[[\"count\",\"\",\"count\"],[\"uniq\",\"who\",\"uniqWho\"]]}]"), "{server}");
    // Its consumer, and each operation a call of the runtime that waits.
    assert!(server.contains("STC(\"Events\",\"store\","), "{server}");
    assert!(server.contains("ST(\"Events\",\"appendAll\",["), "{server}");
    assert!(server.contains("ST(\"Event\",\"funnel\",["), "{server}");
    // The page has none of it.
    assert!(!page.contains("STS(") && !page.contains("\"appendAll\""), "{page}");
}

#[test]
fn a_program_that_says_neither_has_none_of_it() {
    let (_, server) =
        ok("app \"Shop\"\nmodel Note\n  text: string\nserver fn n(): number = Note.count({})?\ntext \"Hi\"\n");
    assert!(
        !server.contains("STS(") && !server.contains("log.sqlite") && !server.contains("analytics.sqlite"),
        "{server}"
    );
    // (`log` and `fact` stay names: a fn called log, a state called fact.)
    let (page, _) =
        ok("app \"A\"\nstate fact = 1\nfn note(s: string)\n  log(s)\nbutton \"x\" press={log(\"x\"); fact += 1}\n");
    assert!(page.contains("fact"), "{page}");
}

#[test]
fn a_facts_own_lines_order_partition_and_a_rollup_of_its_numbers() {
    let (_, server) = ok("app \"A\"\nfact Sale\n  total: number = 0\n  country: string = \"\"\n  order country, at\n  partition day\n  keep 2 years\n  index who\n  rollup monthly by month, country sum(total), max(total) as top, count\nserver fn n(): json = Sale.rollup(\"monthly\", {where: {country: \"DE\"}})?\ntext \"x\"\n");
    assert!(server.contains("keep:[730,0],order:[\"country\",\"at\"],part:\"day\",indexes:[[\"who\"]]"), "{server}");
    assert!(
        server.contains("m:[[\"sum\",\"total\",\"sumTotal\"],[\"max\",\"total\",\"top\"],[\"count\",\"\",\"count\"]]"),
        "{server}"
    );
    // A log by size as well as by age.
    let (_, server) =
        ok("app \"A\"\nlog Clicks\n  keep 3 days\n  keep 2 GB\nserver fn n(): number = Clicks.last()?\ntext \"x\"\n");
    assert!(server.contains("keep:[3,2000000000]"), "{server}");
}

#[test]
fn keep_is_how_long_or_how_much() {
    let base = "app \"A\"\nlog Clicks\n  KEEP\ntext \"x\"\n";
    refused(&base.replace("KEEP", "keep 0 days"), "H200", &["a day at least"]);
    refused(
        &base.replace("KEEP", "keep 5 parsecs"),
        "H200",
        &["`parsecs` is not how long or how much", "keep 30 days"],
    );
    refused(&base.replace("KEEP", "keep 10 KB"), "H200", &["a megabyte at least"]);
    refused(&base.replace("KEEP", "keep forever"), "H200", &["how long, or how much"]);
    refused("app \"A\"\nfact Sale\n  keep 2 GB\ntext \"x\"\n", "H200", &["`Sale` is a fact", "keep 400 days"]);
}

#[test]
fn a_models_lines_are_not_a_logs() {
    refused(
        "app \"A\"\nlog Clicks\n  read anyone\ntext \"x\"\n",
        "H201",
        &["a rule is a model's", "a log has fields, `keep` and `capture` lines"],
    );
    refused(
        "app \"A\"\nfact Sale\n  code: string unique\ntext \"x\"\n",
        "H201",
        &["takes no word after its type", "`id` (made for each row)"],
    );
    refused("app \"A\"\nlog Clicks\n  index who\ntext \"x\"\n", "H201", &["`index` is a model's", "read in order"]);
}

#[test]
fn order_and_partition_are_a_facts_and_name_what_it_has() {
    refused(
        "app \"A\"\nlog Clicks\n  order at\ntext \"x\"\n",
        "H202",
        &["kept in the order its rows came", "take the line away"],
    );
    refused("app \"A\"\nfact Sale\n  order shop, at\ntext \"x\"\n", "H202", &["no field `shop`", "its fields:"]);
    refused(
        "app \"A\"\nfact Sale\n  partition week\ntext \"x\"\n",
        "H202",
        &["by month, by day, or not at all", "`partition none`"],
    );
    refused("app \"A\"\nlog Clicks\n  partition day\ntext \"x\"\n", "H202", &["cut into segments by itself"]);
}

#[test]
fn a_rollup_says_what_it_counts_and_by_what() {
    refused("app \"A\"\nlog Clicks\n  rollup daily by day count\ntext \"x\"\n", "H203", &["a rollup is a fact's"]);
    refused("app \"A\"\nfact Sale\n  rollup daily by day\ntext \"x\"\n", "H203", &["counts nothing", "uniq(who)"]);
    refused(
        "app \"A\"\nfact Sale\n  rollup daily name, day count\ntext \"x\"\n",
        "H203",
        &["says what it is counted by"],
    );
    refused(
        "app \"A\"\nfact Sale\n  rollup daily by shop count\ntext \"x\"\n",
        "H203",
        &["by `shop`", "a bucket of its time"],
    );
    refused(
        "app \"A\"\nfact Sale\n  rollup daily by day sum(name)\ntext \"x\"\n",
        "H203",
        &["`sum(name)`: `name` is not a number"],
    );
    refused(
        "app \"A\"\nfact Sale\n  rollup a by day count\n  rollup a by name count\ntext \"x\"\n",
        "H203",
        &["two rollups of `Sale` are called `a`"],
    );
    refused("app \"A\"\nfact Sale\n  rollup daily by day count\nserver fn n(): json = Sale.rollup(\"weekly\")?\ntext \"x\"\n", "H203", &["has no rollup `weekly`", "its rollups: daily"]);
}

#[test]
fn capture_is_a_logs_door() {
    refused("app \"A\"\nfact Sale\n  capture\ntext \"x\"\n", "H204", &["`Sale` is a fact", "server on Events(batch)"]);
}

#[test]
fn a_consumer_reads_a_log_it_names_and_each_has_its_own_name() {
    refused(
        "app \"A\"\nserver on Clicks(batch)\n  log(batch)\ntext \"x\"\n",
        "H205",
        &["there is no log `Clicks`", "log Events"],
    );
    refused(
        "app \"A\"\nfact Sale\n  total: number = 0\nserver on Sale(batch)\n  log(batch)\ntext \"x\"\n",
        "H205",
        &["`Sale` is a fact", "it is asked"],
    );
    refused(
        "app \"A\"\nlog Clicks\nserver on Clicks(batch)\n  log(1)\nserver on Clicks(rows)\n  log(2)\ntext \"x\"\n",
        "H205",
        &["two consumers of `Clicks` are called `main`", "as warehouse"],
    );
    refused("app \"A\"\nlog Clicks\nserver on Clicks(a, b)\n  log(a)\ntext \"x\"\n", "H205", &["is handed one value"]);
    refused("app \"A\"\nlog Clicks\nserver on Clicks(batch) as copy\n  log(batch.length)\nserver fn again()\n  Clicks.rewind(\"store\", 0)?\ntext \"x\"\n", "H205", &["has no consumer `store`", "its consumers: copy"]);
}

#[test]
fn a_consumers_batch_is_a_list_of_its_rows() {
    let (_, server) = ok("app \"A\"\nlog Clicks\n  plan: string = \"\"\nserver on Clicks(batch) as copy\n  for c in batch\n    log(`${c.offset} ${c.plan} ${c.name} ${c.at + 1}`)\ntext \"x\"\n");
    assert!(server.contains("STC(\"Clicks\",\"copy\","), "{server}");
    refused(
        "app \"A\"\nlog Clicks\nserver on Clicks(batch)\n  for c in batch\n    log(c.colour)\ntext \"x\"\n",
        "colour",
        &[],
    );
}

#[test]
fn a_log_and_a_fact_are_the_back_ends() {
    refused(
        "app \"A\"\nlog Clicks\naction go\n  Clicks.append({name: \"x\"})\nbutton \"go\" press=go\n",
        "H206",
        &["the log `Clicks` is the back end's", "in a `server fn`"],
    );
}

#[test]
fn each_operation_is_one_it_has_with_the_arguments_it_takes() {
    refused(
        &shop("server fn n(): number = Events.add({name: \"x\"})?\n"),
        "H207",
        &["the log `Events` has no `add`", "append"],
    );
    refused(&shop("server fn n(): json = Event.trends({})?\n"), "H207", &["has no `trends`", "trend"]);
    refused(&shop("server fn n(): json = Events.read()?\n"), "H208", &["`Events.read` takes (offset, max)"]);
    refused(
        &shop("server fn n(): number = Events.appendAll(3)?\n"),
        "H208",
        &["takes a list of rows", "one row is `Events.append`"],
    );
    refused(&shop("server fn n(): number = Events.append({name: \"x\", plan: 3})?\n"), "plan", &[]);
}

#[test]
fn a_query_says_only_words_its_question_takes() {
    refused(
        &shop("server fn n(): json = Event.trend({last: \"30 days\", every: \"fortnight\"})?\n"),
        "H209",
        &["not a bucket of time", "\"week\""],
    );
    refused(
        &shop("server fn n(): json = Event.trend({last: \"a while\"})?\n"),
        "H209",
        &["is not a span", "\"30 days\""],
    );
    refused(
        &shop("server fn n(): json = Event.trend({steps: [\"a\", \"b\"]})?\n"),
        "H209",
        &["`Event.trend` has no `steps`"],
    );
    refused(&shop("server fn n(): json = Event.funnel({within: 24})?\n"), "H209", &["a funnel says its steps"]);
    refused(&shop("server fn n(): json = Event.funnel({steps: [\"a\"]})?\n"), "H209", &["2 to 12 steps"]);
    refused(&shop("server fn n(): json = Event.trend({measure: \"p95\"})?\n"), "H209", &["say which", "of: \"ms\""]);
    refused(
        &shop("server fn n(): json = Event.trend({measure: \"median\", of: \"total\"})?\n"),
        "H209",
        &["is not a measure", "p50"],
    );
    refused(
        &shop("server fn n(): json = Event.people({order: \"name\"})?\n"),
        "H209",
        &["not one `Event.people` knows", "last"],
    );
    refused(
        &shop("server fn n(): json = Event.trend({where: {props: {plan: {a: 1}}}})?\n"),
        "H209",
        &["a property is matched by a text"],
    );
    refused(&shop("server fn n(): json = Event.trend(3)?\n"), "H209", &["a query of the fact `Event` is a record"]);
}

#[test]
fn by_and_of_name_a_field_or_a_property() {
    refused(
        &shop("server fn n(): json = Event.trend({by: \"colour\"})?\n"),
        "H210",
        &["has no field `colour`", "\"props.plan\""],
    );
    refused(
        &shop("server fn n(): json = Event.trend({measure: \"sum\", of: \"plan\"})?\n"),
        "H210",
        &["`plan` is not"],
    );
    // A property is any name; a field, one it has.
    ok(&shop("server fn n(): json = Event.trend({by: \"props.colour\", measure: \"p95\", of: \"total\"})?\n"));
}

#[test]
fn a_log_keeps_plain_values() {
    refused(
        "app \"A\"\nmodel Order\n  total: number\nfact Sale\n  order: Order\ntext \"x\"\n",
        "H211",
        &["names the model `Order`", "its key: `order: string`"],
    );
    refused("app \"A\"\nlog Clicks\n  shot: bytes\ntext \"x\"\n", "H211", &[]);
}

#[test]
fn a_name_is_one_things() {
    refused(
        "app \"A\"\nmodel Sale\n  total: number\nfact Sale\n  total: number = 0\ntext \"x\"\n",
        "H212",
        &["the name of two things", "its own name"],
    );
    refused("app \"A\"\nlog Sale\nfact Sale\ntext \"x\"\n", "H212", &[]);
}

#[test]
fn the_fields_every_log_has_keep_their_types() {
    refused(
        "app \"A\"\nlog Clicks\n  at: string = \"\"\ntext \"x\"\n",
        "H213",
        &["a field every log has, a `time`", "`at: time`"],
    );
    refused("app \"A\"\nfact Sale\n  id: string = \"\"\ntext \"x\"\n", "H213", &["made for each row"]);
    refused("app \"A\"\nlog Clicks\n  offset: number = 0\ntext \"x\"\n", "H213", &["made for each row"]);
    // (Said with its own type and a default of its own, it is the program's.)
    let (_, server) =
        ok("app \"A\"\nlog Clicks\n  app: string = \"shop\"\nserver fn n(): number = Clicks.last()?\ntext \"x\"\n");
    assert!(server.contains("\"shop\""), "{server}");
}

#[test]
fn values_go_apart_from_the_text_of_sql() {
    refused(
        &shop("server fn n(who: string): json = Event.sql(`SELECT * FROM Event WHERE who = '${who}'`)?\n"),
        "H214",
        &["can change what it does", "each `?` is a value"],
    );
    ok(&shop(
        "server fn n(who: string): json = Event.sql(\"SELECT count(*) AS n FROM Event WHERE who = ?\", [who])?\n",
    ));
}
