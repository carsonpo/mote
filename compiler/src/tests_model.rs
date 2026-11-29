//! Models: what is parsed, typed, written out and refused.

use crate::build::compile_str;
use crate::model::{plan, read, Lock};

/// The page, and the back end's module if there is one.
fn ok(src: &str) -> (String, String) {
    match compile_str(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn ids(src: &str) -> Vec<&'static str> {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.id).collect()
}

/// What is said of a source that is refused: each message with its fix.
fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

const NOTES: &str = "local model Note\n  title: string\n  body: string = \"\"\n  rank: number = 0\n  done: bool = false\n  tags: string[] = []\n  changed: time = now always\n  index rank\n  check title.trim() != \"\" else \"a note needs a title\"\n";

const ROOMS: &str = "model User\n  id: id = me\n  name: string\n  pass: string = \"\" hidden\n  read anyone\n  add if me != none\nmodel Room\n  name: string unique\n  owner: User = me\n  open: bool = true\n  read if open || owner == me\n  add if me != none\n  change, remove if owner == me\nmodel Message\n  room: Room cascade\n  from: User = me\n  text: string\n  at: time = now\n  kind: string = \"said\"\n  index room, at\n  check text.trim() != \"\"\n  read if exists(Room, {id: room, owner: me})\n  add if exists(Room, {id: room, owner: me})\n  change if from == me then kind in [\"said\", \"edited\"]\nmodel Log\n  what: string\n";

#[test]
fn a_local_model_is_a_table_the_page_keeps() {
    let (h, server) = ok(&format!("{NOTES}resource notes: Note[] = Note.find({{done: false}}, {{order: \"rank desc\", limit: 5}}) else []\naction add\n  let n = Note.add({{title: \"New\"}})?\n  Note.set(n.id, {{done: true}})?\n  Note.del({{rank: after(3)}})?\nbutton \"Add\" press=add\nfor n in notes\n  text n.title\n"));
    // No back end; the schema, the steps for a database that has none, and the operations as calls of the engine.
    assert!(server.is_empty());
    assert!(h.contains("MDS({Note:{local:1,key:\"id\",fields:{id:{kind:\"s\",fill:\"uid\"},title:{kind:\"s\"},body:{kind:\"s\",def:\"\"},rank:{kind:\"n\",def:0},done:{kind:\"b\",def:false},tags:{kind:\"j\",def:[]},changed:{kind:\"i\",fill:\"now\",always:1}}"), "{h}");
    assert!(h.contains("checks:[[($row)=>(($row.title.trim()!==\"\")),\"a note needs a title\",[\"title\"]]]"), "{h}");
    assert!(h.contains("{version:1,reads:1,create:[\"CREATE TABLE IF NOT EXISTS \\\"Note\\\" (\\\"id\\\" TEXT PRIMARY KEY, \\\"title\\\" TEXT, \\\"body\\\" TEXT, \\\"rank\\\" REAL, \\\"done\\\" INTEGER, \\\"tags\\\" TEXT, \\\"changed\\\" INTEGER)\",\"CREATE INDEX IF NOT EXISTS \\\"Note_x_rank\\\" ON \\\"Note\\\"(\\\"rank\\\")\"],steps:[]}"), "{h}");
    assert!(h.contains("const $notes=RC(async function(){return (await MD(\"Note\",\"find\",[{\"done\":false},{\"order\":\"rank desc\",\"limit\":5}]))},()=>[]);"), "{h}");
    assert!(
        h.contains("(await MD(\"Note\",\"add\",[{\"title\":\"New\"}]))")
            && h.contains("(await MD(\"Note\",\"del\",[{\"rank\":{after:3}}]))"),
        "{h}"
    );
    // (SQLite's worker comes with it.)
    assert!(h.contains("SQI(atob("), "no SQLite");
    // A page that only declares a model carries none of it.
    let (h, _) = ok(&format!("{NOTES}state n = 0\nbutton \"x\" press={{n += 1}}\ntext `${{n}}`\n"));
    assert!(!h.contains("MDS(") && !h.contains("SQI("), "{h}");
}

#[test]
fn a_model_is_a_type_and_its_calls_are_typed() {
    let page = |line: &str| {
        format!("{NOTES}fn title(n: Note): string = n.title\naction go\n  {line}\nbutton \"go\" press=go\n")
    };
    for good in [
        "let n = Note.get(\"a\")?\n  log(n?.title, title(Note.add({title: \"x\", tags: [\"a\"]})?))",
        "let ns = Note.find()?\n  log(ns.length, Note.count()?, Note.has({done: true})?, Note.one({title: \"x\"})?)",
        "let id = Note.add({title: \"x\"})?.id\n  log(id.length, Note.find({}, {order: \"rank\", last: 3})?.length)",
        "let ns = Note.find({rank: between(1, 2), title: startsWith(\"a\"), done: [true, false]}, {after: \"k\"})?\n  log(Note.find({}, {after: ns.at(-1)})?)",
        "log(Note.setAll({done: false}, {rank: 2})?, Note.del(\"key\")?, Note.addAll([{title: \"a\"}, {title: \"b\"}])?)",
        "if Note.count({})? == 0 log(1)",
    ] {
        ok(&page(good));
    }
    let bad = |line: &str| said(&page(line));
    assert!(
        bad("Note.find({titel: \"x\"})?").contains("H063]: Note has no field `titel` (did you mean `title`?)"),
        "{}",
        bad("Note.find({titel: \"x\"})?")
    );
    assert!(bad("Note.find({rank: \"high\"})?").contains("H067]: `rank` is number, not string"));
    assert!(bad("Note.find({done: after(1)})?")
        .contains("H064]: `after` compares numbers, times and text, and `done` is bool"));
    assert!(bad("Note.find({rank: startsWith(\"a\")})?").contains("`startsWith` is for text, and `rank` is number"));
    assert!(
        bad("Note.find({tags: [\"a\"]})?").contains("H064]: `tags` is kept as JSON: a filter cannot look inside it")
    );
    assert!(bad("Note.find({}, {order: \"rnk\"})?")
        .contains("H064]: `order: \"rnk\"` does not name a field of Note (did you mean `rank`?)"));
    assert!(bad("Note.find({}, {order: \"rank down\"})?").contains("does not name a field"));
    assert!(bad("Note.find({}, {sort: \"rank\"})?").contains("H063]: `find` has no option `sort`"));
    assert!(bad("Note.find({}, {limit: \"3\"})?").contains("H067]: `limit` is number, not string"));
    assert!(bad("Note.find({}, {with: [\"title\"]})?")
        .contains("H063]: `with` follows a reference, and `title` is not one"));
    assert!(bad("Note.add({body: \"x\"})?").contains("H067]: `Note.add` needs `title`"));
    assert!(bad("Note.add({title: 3})?").contains("H067]: `title` is string, not number"));
    assert!(bad("Note.add({title: \"x\", colour: 1})?").contains("H063]: Note has no field `colour`"));
    assert!(bad("Note.set(\"k\", {id: \"other\"})?")
        .contains("H064]: `id` is the key of Note, and a row's key does not change"));
    assert!(bad("Note.set(3, {done: true})?").contains("H067]: the key `Note.set` takes is string, not number"));
    assert!(bad("Note.findAll({})?").contains("H063]: a model has no `findAll`"));
    assert!(bad("Note.remove(\"k\")?")
        .contains("a model has get, one, find, count, has, add, addAll, set, setAll, take, del"));
    assert!(bad("Note.find({}, {}, 3)?").contains("H064]: `Note.find` takes (filter, options)"));
    assert!(bad("Note.del(true)?").contains("H067]: `Note.del` takes a key (string) or a filter, and this is bool"));
    // Every operation can fail, and is settled like any call that can.
    assert_eq!(ids(&page("Note.add({title: \"x\"})")), ["H081"]);
    // The comparison words stand in a filter and nowhere else.
    assert!(bad("log(after(3))").contains("H064]: `after(…)` is a word of a model's filter"));
    // A binding cannot wait for the database: a resource does.
    assert_eq!(ids(&format!("{NOTES}derive n = Note.count({{}}) else 0\ntext `${{n}}`\n")), ["H082"]);
}

#[test]
fn a_declaration_that_is_wrong_says_how() {
    let model = |body: &str| said(&format!("local model T\n{body}text \"x\"\n"));
    assert!(model("  a: string\n  a: number\n").contains("H110]: `T` has two fields called `a`"));
    assert!(model("  a: string key\n  b: string key\n").contains("H110]: `T` has two keys"));
    assert!(model("  a: string = 3\n").contains("H110]: the default `3` is not what `a` holds"));
    assert!(model("  a: string = now\n").contains("`= now` is a moment, and `a` is not a `time`"));
    assert!(model("  a: string = uid()\n").contains("a default is a value written out, `now` or `me`"));
    assert!(model("  a: time = now\n  b: string always\n").contains("`always` goes with `= now`"));
    assert!(model("  a: string cascade\n").contains("`cascade` is for a reference to another model's row"));
    assert!(model("  a: string loud\n").contains("`loud` is not a word a model's field takes"));
    assert!(model("  a: string[] unique\n").contains("kept as JSON or bytes, and cannot be a key or unique"));
    assert!(model("  a: string\n  index b\n").contains("H110]: `T` has no field `b` to index (it has: id, a)"));
    assert!(model("  a: string\n  whatever a\n").contains("H110]: this is not a line of a model"));
    assert!(model("  a: string = me\n")
        .contains("a `local model` belongs to the browser, whoever is signed in: it has no `me`"));
    assert!(model("  a: string\n  read anyone\n").contains("a `local model` has no rules"));
    assert!(model("  a: string hidden\n").contains("nothing in it is hidden from the page"));
    assert!(model("  a: Tee\n").contains("H073]: unknown type `Tee`"));
    assert!(model("  a: string\n  check a.length\n").contains("H110]: a check is a test, and `a.length` is number"));
    assert!(model("  a: string\n  dropped a\n")
        .contains("`dropped a` lets a removed field's data go, and `T.a` is still declared"));
    assert!(said("local model t\n  a: string\ntext \"x\"\n")
        .contains("a model's name is a word that starts with a capital"));
    assert!(said("synced model T\n  a: string\ntext \"x\"\n").contains("H110]: `synced model` is reserved"));
    assert!(said("local model Date\n  a: string\ntext \"x\"\n").contains("`Date` is a name the language already has"));
    assert!(model("  __proto__: string\n").contains("H110]: `__proto__` cannot be a field's name"));
    assert!(
        said("shape T\n  a: string\nlocal model T\n  a: string\ntext \"x\"\n").contains("H022]: `T` is declared twice")
    );
    assert!(said("model A\n  n: string\nlocal model B\n  a: A\ntext \"x\"\n")
        .contains("one is kept in this browser and the other on the back end"));
    assert!(said("model A\n  n: string hidden\n  add anyone\ntext \"x\"\n")
        .contains("can never give the hidden `n`, which has no default"));
    assert!(said("component C()\n  local model T\n    a: string\n  text \"x\"\nC\n")
        .contains("a model is the whole program's"));
    // A check reads the row and nothing else of the program.
    assert!(said(&format!("fn fine(s: string): bool = s != \"\"\nlocal model T\n  a: string\n  check fine(a)\ntask\n  T.add({{a: \"x\"}})?\n")).contains("H020]: unknown name `fine`"));
}

#[test]
fn a_rule_is_something_that_becomes_sql() {
    let (_, s) = ok(&format!("{ROOMS}text \"x\"\n"));
    // The rules as the engine reads them, and the models the `read` rule looks into.
    assert!(s.contains("rules:{add:[\"!=\",[\"me\"],[\"v\",null]],change:[[0,[\"==\",[\"f\",\"owner\"],[\"me\"]],0]],read:[\"or\",[\"f\",\"open\"],[\"==\",[\"f\",\"owner\"],[\"me\"]]],remove:[\"==\",[\"f\",\"owner\"],[\"me\"]]},near:[]}"), "{s}");
    assert!(s.contains("change:[[0,[\"==\",[\"f\",\"from\"],[\"me\"]],[\"in\",[\"f\",\"kind\"],[[\"v\",\"said\"],[\"v\",\"edited\"]]]]],read:[\"exists\",\"Room\",[[\"id\",[\"f\",\"room\"]],[\"owner\",[\"me\"]]]]},near:[[\"Room\",\"owner\"]]}"), "{s}");
    // A rule that asks of another model's rows in two ways, one of them not about the caller, names no one.
    let (_, two) = ok("model Seat\n  room: string\n  who: id = me\n  read anyone\nmodel Note\n  room: string\n  read if exists(Seat, {room: room, who: me}) || exists(Seat, {room: \"open\"})\ntext \"x\"\n");
    assert!(two.contains("near:[[\"Seat\",0]]"), "{two}");
    assert!(
        s.contains("pass:{kind:\"s\",def:\"\",hide:1}")
            && s.contains("room:{kind:\"s\",ref:\"Room\",gone:\"cascade\"}")
            && s.contains("from:{kind:\"s\",fill:\"me\",ref:\"User\",gone:\"restrict\"}"),
        "{s}"
    );
    // The door and who is asking come with it.
    assert!(s.contains("...MDD()") && s.contains("mote_auth.sqlite"), "{s}");
    let rule = |line: &str| {
        said(&format!("model User\n  name: string\nmodel T\n  owner: User = me\n  n: number = 0\n  on: bool = true\n  {line}\ntext \"x\"\n"))
    };
    assert!(rule("read if n > 3").contains("H111]: a rule cannot say `n > 3`"), "{}", rule("read if n > 3"));
    assert!(rule("read if owner.length == 3")
        .contains("H111]: a rule of `T` reads `owner.length`, and the row `owner` points at has no such field"));
    assert!(rule("read if ownr == me").contains(
        "H111]: a rule of `T` reads `ownr`, which is not one of its fields (it has: id, owner, n, on, and `me`)"
    ));
    assert!(rule("read if n == \"3\"").contains("compares two different kinds of value"));
    assert!(rule("read if n in 3").contains("`in` takes a list written out"));
    assert!(rule("read if exists(Nope, {a: me})").contains("`exists` takes a model and a record of its fields"));
    assert!(rule("read if exists(User, {nam: me})")
        .contains("H111]: `User` has no field `nam` to match on (it has: id, name)"));
    assert!(rule("read anyone\n  read if on").contains("H110]: `T` has two rules for `read`"));
    assert!(rule("read sometimes").contains("H110]: a rule says who: `anyone`, or `if` and a test"));
    assert!(rule("read if on then on").contains("`then` is the second test of a `change` rule"));
    assert!(rule("check n > 0\n  read if !on && (n == 1 || n in [2, 3]) && owner != none").is_empty());
}

#[test]
fn a_model_on_the_back_end_is_a_call_checked_by_its_rules() {
    let page = "state at = \"\"\nlive msgs: Message[] = Message.find({room: at}, {order: \"at\", last: 50}) else []\naction send(text: string)\n  Message.add({room: at, text})?\n  Room.setAll({open: true}, {open: false})?\nbutton \"s\" press=send(\"hi\")\nfor m in msgs\n  text m.text\n";
    let (h, s) = ok(&format!("{ROOMS}{page}"));
    // From the page: a call to the back end, the check tried first; a `live` value on the find.
    assert!(
        h.contains("const $msgs=LV(()=>[\"Message.find\",{\"room\":$at.v},{\"order\":\"at\",\"last\":50}],()=>[]);"),
        "{h}"
    );
    // (A write of one row is shown at once: the runtime is handed the action it stands in. tests_writes.rs.)
    assert!(
        h.contains("(await MW(\"Message\",\"add\",[MDK(\"Message\",{\"room\":$at.v,\"text\":$text})],$send,0))"),
        "{h}"
    );
    assert!(h.contains("MDKS({Message:[[($row)=>(($row.text.trim()!==\"\")),"), "{h}");
    assert!(h.contains("RPC(\"Room.setAll\",[{\"open\":true},{\"open\":false}])"), "{h}");
    // Nothing of the engine, the rules or SQLite is in the page.
    assert!(!h.contains("MDS(") && !h.contains("SQI(") && !h.contains("[\"me\"]"), "{h}");
    assert!(s.contains("MDS({User:{local:0,key:\"id\",fields:{id:{kind:\"s\",fill:\"me\"}"), "{s}");
    let refused = |line: &str| said(&format!("{ROOMS}action go\n  {line}\nbutton \"go\" press=go\n"));
    // Closed by default; who is signed in and what is hidden are not the page's to give.
    assert!(
        refused("Log.add({what: \"x\"})?")
            .contains("H112]: `Log` has no `add` rule, so the page may not: `Log.add` is closed"),
        "{}",
        refused("Log.add({what: \"x\"})?")
    );
    assert!(refused("Message.del(\"k\")?").contains("H112]: `Message` has no `remove` rule"));
    assert!(refused("Room.add({name: \"a\", owner: \"me\"})?")
        .contains("H112]: `Room.owner` is filled from who is signed in: the page cannot give it"));
    assert!(refused("User.add({name: \"a\", pass: \"p\"})?")
        .contains("H112]: `User.pass` is hidden from the page: it cannot be given there"));
    assert!(refused("User.find({pass: \"p\"})?")
        .contains("H112]: `User.pass` is hidden from the page: it cannot filter on it"));
    assert!(
        refused("User.find({}, {order: \"pass\"})?").contains("H064]: `order: \"pass\"` does not name a field of User")
    );
    assert!(refused("Room.as(me).find({})?").contains("H113]: `Room.as(me)` is for a `server fn`"));
    assert!(refused("atomic\n    Room.add({name: \"a\"})?")
        .contains("H114]: `atomic` in the page makes one of operations on local models"));
    // A hidden field may be none in the row's type: the page never has it.
    assert!(refused("let u = User.get(\"k\")?\n  log(u?.pass.length)").contains("H062"));
    assert!(said(&format!("{ROOMS}live n = Log.count({{}}) else 0\ntext `${{n}}`\n"))
        .contains("H112]: `Log` has no `read` rule"));
    assert!(said(&format!("{ROOMS}live n = Room.add({{name: \"a\"}})\ntext \"x\"\n")).contains("H096"));
}

#[test]
fn the_back_ends_own_code_is_not_checked_by_rules() {
    let fns = "fn total(): number\n  return Log.count({})?\nserver fn note(what: string): number\n  Log.add({what})?\n  let u = User.get(\"k\")?\n  User.add({id: \"k\", name: \"n\", pass: u?.pass ?? \"p\"})?\n  return total()?\nserver fn mine(): Room[]\n  return Room.as(me).find({})?\nserver fn both(a: string, b: string): number\n  atomic\n    Log.add({what: a})?\n    Log.add({what: b})?\n  return 2\nserver before Message.add(m)\n  m.text = m.text.trim()\nserver after Message.change(was, now)\n  Log.add({what: `${was.text} to ${now.text}`})?\nserver after Message.remove(was)\n  log(was.id)\naction go\n  log(note(\"x\")?, mine()?, both(\"a\", \"b\")?)\nbutton \"go\" press=go\n";
    let (h, s) = ok(&format!("{ROOMS}{fns}"));
    // In a `server fn`: the engine itself, with no rules; `.as(me)` asks as the page would.
    assert!(s.contains("(await MD(\"Log\",\"add\",[{\"what\":$what}],0))"), "{s}");
    assert!(s.contains("(await MD(\"Room\",\"find\",[{}],1))"), "{s}");
    // `atomic`: one turn, kept if the block reaches its end, undone if it fails.
    assert!(s.contains("const _1=(await MDB());let _1f=0;try{(await MD(\"Log\",\"add\",[{\"what\":$a}],0,_1));(await MD(\"Log\",\"add\",[{\"what\":$b}],0,_1));}catch(_1e){_1f=1;throw _1e}finally{await MDE(_1,!_1f)}"), "{s}");
    // The hooks, by model and moment; a fn only the back end uses stays out of the page.
    assert!(
        s.contains("MDH({Message:{\"after change\":[$hook$after$Message$change$")
            && s.contains("\"before add\":[$hook$before$Message$add$"),
        "{s}"
    );
    assert!(s.contains("$m.text=$m.text.trim();"), "{s}");
    assert!(!h.contains("$total") && !h.contains("hook$"), "{h}");
    // The page calls the fns, and none of the hooks.
    assert!(h.contains("RPC(\"note\",[\"x\"])") && !s.contains("\"hook$"), "{h}");
    // A page may have a state called `me`: in `.as(me)` it is still the word for who is calling.
    ok(&format!("{ROOMS}state me = \"\"\nserver fn mine(): number\n  return Room.as(me).count({{}})?\naction go\n  log(mine()?, me)\nbutton \"g\" press=go\n"));
    let bad = |src: &str| said(&format!("{ROOMS}local model Draft\n  text: string = \"\"\n{src}text \"x\"\n"));
    assert!(bad("server fn f(): number\n  return Draft.count({})?\n")
        .contains("H113]: `Draft` is a `local model`, kept in the browser: the back end cannot reach it"));
    assert!(bad("server before Draft.add(d)\n  log(d.text)\n")
        .contains("H113]: `Draft` is a `local model`: it has no hooks"));
    assert!(bad("server before Message.change(m)\n  log(m.text)\n")
        .contains("`before Message.change` takes 2 rows: as it was, and as it is now"));
    assert!(
        bad("server before Message.find(m)\n  log(m.text)\n").contains("H110]: there is no hook `before Message.find`")
    );
    assert!(bad("server after Message.change(m)\n  log(m.text)\n")
        .contains("`after Message.change` takes 2 rows: as it was, and as it is now"));
    assert!(bad("server after Nope.add(m)\n  log(1)\n").contains("H110]: a hook is on a model, and `Nope` is not one"));
    assert!(bad("server fn f(): number\n  return Room.as(you).count({})?\n")
        .contains("H064]: `Room.as` takes `me`, and nothing else"));
    assert!(bad("live d = Draft.find({}) else []\n").contains("H113]: `Draft` is a `local model`: it needs no `live`"));
    // In the page a turn is the block's own: a fn that waits cannot be called inside it.
    assert!(bad("fn n(): number\n  return Draft.count({})?\naction go\n  atomic\n    Draft.add({})?\n    log(n()?)\nbutton \"g\" press=go\n").contains("H114]: inside `atomic` in the page, models are read and written in the block itself"));
    assert!(bad("atomic\n  log(1)\n").contains("H01") || !bad("atomic\n  log(1)\n").is_empty());
}

#[test]
fn the_lock_says_what_a_database_must_do() {
    let schema = |src: &str| {
        let mut p = crate::parse::Parser::new(src);
        let body = p.body();
        let mut errs = p.errs;
        let s = read(&body, &mut errs);
        assert!(errs.is_empty(), "{errs:?}");
        s
    };
    let v1 = schema("local model Thing\n  name: string\n  old: string = \"x\"\nmodel Room\n  title: string unique\n");
    let (lock1, sql) = plan(None, &v1, &[], &mut Vec::new());
    assert!(sql.is_empty() && lock1.version == 1);
    // The lock reads back as it was written.
    let kept = Lock::parse(&lock1.text());
    assert_eq!(kept.models, lock1.models);
    // Nothing changed: nothing to run, the same version.
    let (same, sql) = plan(Some(&kept), &v1, &[], &mut Vec::new());
    assert!(sql.is_empty() && same.version == 1 && same.text() == lock1.text());
    // What the data can follow by itself: each as a statement for the side that keeps it.
    let v2 = schema("local model Thing\n  title: string was name\n  old: string = \"x\"\n  size: number = 3\n  note: string?\n  made: time = now\n  on: bool = true\n  tags: string[] = []\n  index size\nmodel Space was Room\n  title: string\nmodel Pin\n  space: Space cascade\n");
    let mut errs = Vec::new();
    let (lock2, sql) = plan(Some(&kept), &v2, &[], &mut errs);
    assert!(errs.is_empty(), "{errs:?}");
    let all: Vec<String> = sql.iter().map(|(local, s)| format!("{} {s}", if *local { "L" } else { "S" })).collect();
    assert_eq!(
        all,
        [
            "L ALTER TABLE \"Thing\" RENAME COLUMN \"name\" TO \"title\"",
            "L ALTER TABLE \"Thing\" ADD COLUMN \"size\" REAL DEFAULT 3",
            "L ALTER TABLE \"Thing\" ADD COLUMN \"note\" TEXT",
            "L ALTER TABLE \"Thing\" ADD COLUMN \"made\" INTEGER",
            "L UPDATE \"Thing\" SET \"made\" = CAST(strftime('%s','now') AS INTEGER) * 1000",
            "L ALTER TABLE \"Thing\" ADD COLUMN \"on\" INTEGER DEFAULT 1",
            "L ALTER TABLE \"Thing\" ADD COLUMN \"tags\" TEXT DEFAULT '[]'",
            "L CREATE INDEX IF NOT EXISTS \"Thing_x_size\" ON \"Thing\"(\"size\")",
            "S ALTER TABLE \"Room\" RENAME TO \"Space\"",
            "S DROP INDEX IF EXISTS \"Room_u_title\"",
            "S CREATE TABLE IF NOT EXISTS \"Pin\" (\"id\" TEXT PRIMARY KEY, \"space\" TEXT)",
            "S CREATE INDEX IF NOT EXISTS \"Pin_r_space\" ON \"Pin\"(\"space\")",
        ]
    );
    assert_eq!(lock2.version, 2);
    // Each side's database runs its own steps; one with nothing takes the whole schema as it is now.
    let local = lock2.plan(&v2, true);
    assert!(local.starts_with("{version:2,reads:2,create:[\"CREATE TABLE IF NOT EXISTS \\\"Thing\\\" (\\\"id\\\" TEXT PRIMARY KEY, \\\"title\\\" TEXT,"), "{local}");
    assert!(
        local.contains("steps:[[2,[\"ALTER TABLE \\\"Thing\\\" RENAME COLUMN") && !local.contains("Space"),
        "{local}"
    );
    assert!(lock2.plan(&v2, false).contains("steps:[[2,[\"ALTER TABLE \\\"Room\\\" RENAME TO \\\"Space\\\"\""));
    // What could lose data needs a word from a person: each refusal names the way through.
    let v3 = schema("local model Thing\n  title: string\n  size: string = \"\"\n  note: string\n  made: time = now\n  on: bool = true\n  tags: string[] = []\n  weight: number\nmodel Pin\n  space: string\n");
    let mut errs = Vec::new();
    let (lock3, sql) = plan(Some(&lock2), &v3, &[], &mut errs);
    assert!(sql.is_empty() && lock3.version == 2);
    let why: Vec<String> =
        errs.iter().map(|d| format!("{} {} ({})", d.id, d.msg, d.fix.clone().unwrap_or_default())).collect();
    let why = why.join("\n");
    assert!(why.contains("H115 `Thing.old` was kept and is not in the source any more: removing a field loses what it held (renamed? `newName: type was old`. To let it go: `mote migrate --drop Thing.old`, or the line `dropped old` in the model, once)"), "{why}");
    assert!(why.contains("H115 `Thing.size` was kept as REAL and is now TEXT"), "{why}");
    assert!(why.contains("H115 `Thing.note` could be none and now must be there"), "{why}");
    assert!(why.contains("H115 `Thing.weight` is new and must be there, and the rows already kept have nothing for it (give it a default (`weight: … = 0`)"), "{why}");
    assert!(why.contains("H115 the model `Space` was kept and is not in the source any more: removing it loses its rows (renamed? `model NewName was Space`. To let its rows go: `mote migrate --drop Space`, or the line `dropped Space`, once)"), "{why}");
    // The word given: on the command line, or in the source.
    let v4 = schema("local model Thing\n  title: string\n  size: number = 3\n  note: string = \"\"\n  made: time = now\n  on: bool = true\n  tags: string[] = []\n  index size\n  dropped old\nmodel Pin\n  space: string\ndropped Space\n");
    let mut errs = Vec::new();
    let (lock4, sql) = plan(Some(&lock2), &v4, &[], &mut errs);
    assert!(errs.is_empty(), "{errs:?}");
    let all: Vec<&str> = sql.iter().map(|s| s.1.as_str()).collect();
    assert_eq!(
        all,
        [
            "ALTER TABLE \"Thing\" DROP COLUMN \"old\"",
            "UPDATE \"Thing\" SET \"note\" = '' WHERE \"note\" IS NULL",
            "DROP INDEX IF EXISTS \"Pin_r_space\"",
            "DROP TABLE IF EXISTS \"Space\""
        ]
    );
    assert_eq!(lock4.version, 3);
    let v5 = schema("local model Thing\n  title: string\n  size: number = 3\n  note: string = \"\"\n  made: time = now\n  on: bool = true\n  tags: string[] = []\n  index size\nmodel Pin\n  space: string\n");
    let (_, sql) = plan(Some(&lock2), &v5, &["Thing.old".into(), "Space".into()], &mut errs);
    assert!(errs.is_empty() && sql.len() == 4, "{errs:?} {sql:?}");
}

#[test]
fn models_are_told_to_agents() {
    let (h, _) = ok(&format!("{ROOMS}{NOTES}state at = \"\"\nlive msgs: Message[] = Message.find({{room: at}}) else []\nfor m in msgs\n  text m.text\n"));
    let block = h.split("id=\"mote-agent\">").nth(1).unwrap_or("").split("</script>").next().unwrap_or("");
    assert!(block.contains("\"models\":[{\"name\":\"User\",\"kept\":\"the back end\",\"fields\":[{\"name\":\"id\",\"type\":\"id\"},{\"name\":\"name\",\"type\":\"string\"}],\"calls\":[{\"name\":\"get\",\"takes\":\"[key]\",\"gives\":\"User?\",\"call\":\"POST /rpc/User.get with a JSON array of the arguments\",\"may\":\"anyone\"}"), "{block}");
    // What is hidden is not named; a closed model has no calls; a local one is the page's.
    assert!(!block.contains("pass") && block.contains("{\"name\":\"Log\",\"kept\":\"the back end\",\"fields\":[{\"name\":\"id\",\"type\":\"id\"},{\"name\":\"what\",\"type\":\"string\"}],\"calls\":[]}"), "{block}");
    assert!(block.contains("{\"name\":\"Note\",\"kept\":\"this browser\"") && block.contains("{\"name\":\"set\",\"takes\":\"[key, changes]\",\"gives\":\"Message\",\"call\":\"POST /rpc/Message.set with a JSON array of the arguments\",\"may\":\"if from == me then kind in [\\\"said\\\", \\\"edited\\\"]\"}"), "{block}");
}

/// A model whose `change` rules name fields, and a page that changes a row of it.
fn fielded(rules: &str, page: &str) -> String {
    format!("model Msg\n  from: id = me\n  text: string\n  edited: bool = false\n  pinned: bool = false\n  tags: string[] = []\n  secret: string = \"\" hidden\n  at: time = now always\n  read anyone\n{rules}action go(id: string)\n  {page}\nbutton \"go\" press=go(\"k\")\n")
}

#[test]
fn a_change_rule_may_name_the_fields_it_is_for() {
    let rules = "  change text, edited if from == me\n  change pinned, tags if me != none then pinned\n";
    let (h, s) = ok(&fielded(rules, "Msg.set(id, {text: \"a\", tags: [\"x\"]})?"));
    // Each rule as data: the fields it is for, its test, its `then`.
    assert!(s.contains("change:[[[\"text\",\"edited\"],[\"==\",[\"f\",\"from\"],[\"me\"]],0],[[\"pinned\",\"tags\"],[\"!=\",[\"me\"],[\"v\",null]],[\"f\",\"pinned\"]]]"), "{s}");
    assert!(h.contains("MW(\"Msg\",\"set\",[$id,{\"text\":\"a\",\"tags\":[\"x\"]}],$go,0)"), "{h}");
    // A rule with no fields is for any; the two kinds may stand together, and `then` keeps its old form.
    let (_, s) = ok(&fielded(
        "  change if from == me then from == me\n  change pinned if me != none\n",
        "Msg.set(id, {at: 1, text: \"a\"})?",
    ));
    assert!(
        s.contains("change:[[0,[\"==\",[\"f\",\"from\"],[\"me\"]],[\"==\",[\"f\",\"from\"],[\"me\"]]],[[\"pinned\"],"),
        "{s}"
    );
    // The page cannot change a field no rule names: said when it is compiled.
    let no = said(&fielded(rules, "Msg.set(id, {at: 5})?"));
    assert!(no.contains("H112]: no `change` rule of `Msg` names `at`: the page may not change it"), "{no}");
    assert!(no.contains("the page may change: text, edited, pinned, tags"), "{no}");
    assert!(said(&fielded(rules, "Msg.setAll({pinned: true}, {from: \"x\"})?")).contains("H112]"));
    // The back end's own code is not checked by them; `.as(me)` is.
    ok(&fielded(rules, "log(f(id)?)")
        .replace("action go", "server fn f(id: string): number\n  return Msg.set(id, {at: 5})?.at\naction go"));
    let no =
        said(&fielded(rules, "log(f(id)?)").replace(
            "action go",
            "server fn f(id: string): number\n  return Msg.as(me).set(id, {at: 5})?.at\naction go",
        ));
    assert!(no.contains("H112]: no `change` rule of `Msg` names `at`"), "{no}");
    // What a rule cannot name, and two rules for every field.
    let bad = |rules: &str| said(&fielded(rules, "log(id)"));
    assert!(bad("  change titel if from == me\n").contains("H110]: `Msg` has no field `titel` for a rule to name"));
    for never in ["id", "secret", "from", "at"] {
        let no = bad(&format!("  change {never} if from == me\n"));
        assert!(
            no.contains(&format!("H110]: `Msg.{never}` is never the page's to change: a `change` rule cannot name it")),
            "{no}"
        );
    }
    let no = bad("  change if from == me\n  change, remove if me != none\n");
    assert!(no.contains("H110]: `Msg` has two rules for `change` that name no fields"), "{no}");
    assert!(bad("  read text if me != none\n").contains("H110]"));
    // What the build prints.
    let table =
        compile_str(&fielded(rules, "log(id)")).ok().and_then(|o| o.models).map(|m| m.table).unwrap_or_default();
    assert!(table[0].ends_with("read anyone · change text, edited if from == me · change pinned, tags if me != none then pinned · add, remove closed"), "{table:?}");
}

#[test]
fn hooks_run_before_a_change_and_a_removal() {
    let hooks = "server before Msg.change(was, now)\n  if now.text != was.text\n    now.edited = true\nserver before Msg.remove(was)\n  if was.pinned\n    fail(\"unpin it first\")?\n";
    let (h, s) = ok(&fielded(&format!("  change text if from == me\n{hooks}"), "Msg.set(id, {text: \"a\"})?"));
    assert!(
        s.contains("\"before change\":[$hook$before$Msg$change$")
            && s.contains("\"before remove\":[$hook$before$Msg$remove$"),
        "{s}"
    );
    assert!(s.contains("$now.edited=true;") && !h.contains("hook$"), "{s}");
    assert!(said(&fielded("server before Msg.remove(was, now)\n  log(1)\n", "log(id)"))
        .contains("`before Msg.remove` takes 1 row"));
}

#[test]
fn what_a_server_fn_returns_is_without_what_a_model_hides() {
    let models = "model Note\n  text: string\n  secret: string = \"\" hidden\n  read anyone\nmodel Plain\n  text: string\n  read anyone\nshape Page\n  rows: Note[]\n  n: number\nshape Tree\n  note: Note?\n  under: Tree[]\n";
    let fns = "server fn one(): Note?\n  return Note.one({})?\nserver fn all()\n  return Note.find({})?\nserver fn page(): Page\n  return {rows: Note.find({})?, n: 1}\nserver fn tree(): Tree\n  return {note: none, under: []}\nserver fn rec(): {a: Note, b: string}\n  return {a: Note.add({text: \"x\"})?, b: \"\"}\nserver fn plain(): Plain[]\n  return Plain.find({})?\nserver fn text(): string requires signedIn\n  return \"\"\nserver fn guarded(): Note[] requires signedIn\n  return []\n";
    let (_, s) = ok(&format!("{models}{fns}action go\n  log(one()?, all()?, page()?, tree()?, rec()?, plain()?, text()?, guarded()?)\nbutton \"go\" press=go\n"));
    // The plan the door follows stands after who may call; a fn that returns no such row has none.
    assert!(s.contains("\"one\":[$one,[],[],null,[\"m\",[\"secret\"],{}]]"), "{s}");
    assert!(s.contains("\"all\":[$all,[],[],null,[\"a\",[\"m\",[\"secret\"],{}]]]"), "{s}");
    assert!(
        s.contains("\"page\":[$page,[],[],null,[\"$\",\"Page\"]]")
            && s.contains("\"tree\":[$tree,[],[],null,[\"$\",\"Tree\"]]"),
        "{s}"
    );
    assert!(s.contains("\"rec\":[$rec,[],[],null,[\"m\",[],{\"a\":[\"m\",[\"secret\"],{}]}]]"), "{s}");
    assert!(s.contains("\"plain\":[$plain,[],[]],") && s.contains("\"text\":[$text,[],[],\"signedIn\"],"), "{s}");
    assert!(s.contains("\"guarded\":[$guarded,[],[],\"signedIn\",[\"a\",[\"m\",[\"secret\"],{}]]]"), "{s}");
    // The shapes' own plans: a shape that holds itself names itself.
    assert!(s.contains("{\"Page\":[\"m\",[],{\"rows\":[\"a\",[\"m\",[\"secret\"],{}]]}],\"Tree\":[\"m\",[],{\"note\":[\"m\",[\"secret\"],{}],\"under\":[\"a\",[\"$\",\"Tree\"]]}]},[]);"), "{s}");
}

#[test]
fn a_filter_may_ask_for_any_of_several() {
    let (h, _) = ok(&format!("{NOTES}resource notes: Note[] = Note.find({{done: false, any: [{{rank: after(3)}}, {{title: startsWith(\"a\")}}]}}) else []\nfor n in notes\n  text n.title\n"));
    assert!(
        h.contains(
            "MD(\"Note\",\"find\",[{\"done\":false,\"any\":[{\"rank\":{after:3}},{\"title\":{startsWith:\"a\"}}]}])"
        ),
        "{h}"
    );
    // Each of its filters is checked as a filter is.
    let no = |filter: &str| said(&format!("{NOTES}task\n  log(Note.count({filter})?)\n"));
    assert!(no("{any: [{titel: \"x\"}]}").contains("H063]: Note has no field `titel`"));
    assert!(no("{any: [{rank: \"high\"}]}").contains("H067]"));
    assert!(no("{any: [{tags: none}]}").contains("a filter cannot look inside it"));
    assert!(no("{any: {rank: 1}}").contains("H064]: `any` in a filter is a list of filters, written out"));
    assert!(no("{any: [{any: [{rank: 1}]}]}").contains("H064]: an `any` does not hold another `any`"));
    // From the page, a hidden field stays out of them too.
    let hidden =
        said(&format!("{ROOMS}action go\n  log(User.count({{any: [{{pass: \"x\"}}]}})?)\nbutton \"g\" press=go\n"));
    assert!(hidden.contains("H112]: `User.pass` is hidden from the page"), "{hidden}");
    // In a model with a field of that name, the word is the field.
    ok("local model T\n  any: bool = false\ntask\n  log(T.count({any: true})?)\n");
}

#[test]
fn a_rule_follows_a_reference_one_step() {
    let models = "model Joined\n  space: string\n  who: id = me\n  read anyone\nmodel Board\n  space: string\n  owner: id = me\n  read anyone\nmodel Card\n  board: Board cascade\n  text: string\n";
    let (_, s) = ok(&format!(
        "{models}  read if exists(Joined, {{space: board.space, who: me}}) || board.owner == me\ntext \"x\"\n"
    ));
    // As data: the reference and the field of the row it points at; and the model it reads is one whose writes matter.
    assert!(s.contains("read:[\"or\",[\"exists\",\"Joined\",[[\"space\",[\"r\",\"board\",\"space\"]],[\"who\",[\"me\"]]]],[\"==\",[\"r\",\"board\",\"owner\"],[\"me\"]]]"), "{s}");
    assert!(s.contains("near:[[\"Joined\",\"who\"],[\"Board\",0]]"), "{s}");
    let no = |rule: &str| said(&format!("{models}  read if {rule}\ntext \"x\"\n"));
    assert!(no("board.nope == me")
        .contains("H111]: a rule of `Card` reads `board.nope`, and the row `board` points at has no such field"));
    assert!(no("board.space == 3").contains("H111]"), "kinds are checked through the step");
    assert!(no("exists(Joined, {space: board.space.length, who: me})").contains("H111]: a rule cannot say"));
    assert!(no("text.length == 3").contains("H111]: a rule cannot say"));
}

/// A tree with every operator's reach written out: what two trees are compared by.
fn reach(e: &crate::ast::Expr) -> String {
    use crate::ast::Expr;
    match e {
        Expr::Unary(op, a) => format!("[{op} {}]", reach(a)),
        Expr::Bin(op, a, b) => format!("[{} {op} {}]", reach(a), reach(b)),
        Expr::Cond(c, a, b) => format!("[{} ? {} : {}]", reach(c), reach(a), reach(b)),
        Expr::Member(o, f, opt) => format!("[{}{}{f}]", reach(o), if *opt { "?." } else { "." }),
        Expr::Index(o, i) => format!("[{} at {}]", reach(o), reach(i)),
        Expr::Call(c, args) => format!("[{} of {}]", reach(c), args.iter().map(reach).collect::<Vec<_>>().join(", ")),
        Expr::Array(xs) => format!("[list {}]", xs.iter().map(reach).collect::<Vec<_>>().join(", ")),
        Expr::Object(fs) => {
            format!("[rec {}]", fs.iter().map(|(k, v)| format!("{k}: {}", reach(v))).collect::<Vec<_>>().join(", "))
        }
        e => crate::model::show(e),
    }
}

/// The test of a rule, read from a model that has only it.
fn rule_test(test: &str) -> crate::ast::Expr {
    let src = format!("model Team\n  who: id\nmodel Note\n  who: id\n  kind: string\n  n: int\n  open: bool\n  team: id\n  read if {test}\n");
    let mut p = crate::parse::Parser::new(&src);
    let body = p.body();
    assert!(p.errs.is_empty(), "{test}: {:?}", p.errs.iter().map(|e| e.msg.clone()).collect::<Vec<_>>());
    let found = body.items.iter().find_map(|it| match it {
        crate::ast::Item::Model(m) if m.name == "Note" => m.rules[0].cond.clone(),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{test}: no rule read"))
}

#[test]
fn a_rule_as_written_reads_back_as_the_same_rule() {
    // (`model::show` is what `mote check --access` and api.json give as a rule's text: the
    // tree keeps no parentheses, so the text must have each one the tree needs.)
    for (test, shown) in [
        ("!(who == me)", "!(who == me)"),
        ("!open", "!open"),
        ("!!(open && who == me)", "!!(open && who == me)"),
        ("!(open || who == me) && kind == \"a\"", "!(open || who == me) && kind == \"a\""),
        ("(open || who == me) && kind == \"a\"", "(open || who == me) && kind == \"a\""),
        ("open || who == me && kind == \"a\"", "open || (who == me && kind == \"a\")"),
        ("open && (who == me || (kind == \"a\" && n > 1))", "open && (who == me || (kind == \"a\" && n > 1))"),
        ("!(kind in [\"a\", \"b\"])", "!(kind in [\"a\", \"b\"])"),
        ("kind in [\"a\", \"b\"] && !exists(Team, {who: me})", "kind in [\"a\", \"b\"] && !exists(Team, {who: me})"),
        ("!exists(Team, {who: me, id: team}) || open", "!exists(Team, {who: me, id: team}) || open"),
        ("n - (n - 1) > 0", "n - (n - 1) > 0"),
        ("(n + 1) * 2 == n - 1 - 1", "(n + 1) * 2 == n - 1 - 1"),
        ("-(n + 1) < 0", "-(n + 1) < 0"),
        ("(open == (who == me)) != (n > 1)", "open == (who == me) != n > 1"),
        ("(open ? who : team) == me", "(open ? who : team) == me"),
        ("(who ?? team) == me", "(who ?? team) == me"),
        ("!(who != me) == open", "!(who != me) == open"),
    ] {
        let first = rule_test(test);
        let text = crate::model::show(&first);
        assert_eq!(text, shown, "{test}");
        assert_eq!(reach(&rule_test(&text)), reach(&first), "{test} was written back as {text}");
    }
}

#[test]
fn a_rule_that_is_always_the_same_answer_is_warned_of() {
    let warned = |rule: &str| -> Vec<String> {
        let src = format!("model Note\n  kind: string\n  n: int\n  who: id = me\n  {rule}\ntext \"x\"\n");
        let o = compile_str(&src).unwrap_or_else(|e| panic!("{rule}: {}", e[0].human()));
        o.warnings.iter().map(|d| format!("{} {}:{} {}", d.id, d.line, d.col, d.msg)).collect()
    };
    // Never: two values for one field; a value and not that value; an empty list.
    assert_eq!(
        warned("change n if kind == \"a\" && kind == \"b\""),
        ["H162 5:3 `Note`: the rule for `change` can never pass: `kind` cannot be both \"a\" and \"b\""]
    );
    assert_eq!(
        warned("read if who == me && \"a\" == kind && n == 1 && kind == \"b\""),
        ["H162 5:3 `Note`: the rule for `read` can never pass: `kind` cannot be both \"a\" and \"b\""]
    );
    assert_eq!(
        warned("read, add if kind == \"a\" && kind != \"a\""),
        ["H162 5:3 `Note`: the rule for `read, add` can never pass: `kind` cannot be \"a\" and not be it"]
    );
    assert_eq!(
        warned("add if who == me && kind in []"),
        ["H162 5:3 `Note`: the rule for `add` can never pass: nothing is in an empty list"]
    );
    assert_eq!(warned("read if n == 1 && n == 2")[0].contains("`n` cannot be both 1 and 2"), true);
    // Always: other than one value or other than another; and `!` of what never passes.
    assert_eq!(
        warned("read if kind != \"a\" || kind != \"b\""),
        ["H162 5:3 `Note`: the rule for `read` passes for anyone, whatever the row: `kind` is always other than \"a\" or other than \"b\""]
    );
    assert_eq!(warned("read if !(kind == \"a\" && kind == \"b\")").len(), 1);
    assert_eq!(warned("read if kind == \"a\" || kind != \"a\"").len(), 1);
    // A named rule is one too.
    let o = compile_str(
        "rule odd(k: string) = k == \"a\" && k == \"b\"\nmodel Note\n  kind: string\n  read if odd(kind)\ntext \"x\"\n",
    )
    .unwrap();
    let said: Vec<String> = o.warnings.iter().map(|d| d.human_warning()).collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("page.mote:1:1: warning[H162]: the rule `odd` can never pass: `k` cannot be both \"a\" and \"b\" (to pass for either value write `kind in [\"a\", \"b\"]`"), "{said:?}");
    assert_eq!(crate::guard::warned(&o.warnings), ["mote: warning[H162]: 1 rule whose answer is the same for everyone (never, or always). `mote check` says each and the fix"]);
    // What depends on the row or on who asks is not said: the same value twice, two fields,
    // one number written two ways, a part of an `||`, `!=` under `&&`, `==` under `||`.
    for fine in [
        "read if kind == \"a\" && kind == \"a\"",
        "read if kind == \"a\" && n == 2",
        "read if n == 1 && n == 1.0",
        "read if who == me || (kind == \"a\" && kind == \"b\")",
        "read if kind != \"a\" && kind != \"b\"",
        "read if kind == \"a\" || kind == \"b\"",
        "read if kind in [\"a\", \"b\"]",
        "read if kind == \"a\" && (n == 1 || kind == \"b\")",
        "read anyone",
    ] {
        assert!(warned(fine).is_empty(), "{fine}: {:?}", warned(fine));
    }
}

#[test]
fn an_older_build_may_use_data_whose_newer_steps_only_added() {
    let schema = |src: &str| {
        let mut p = crate::parse::Parser::new(src);
        let body = p.body();
        let mut errs = p.errs;
        let s = read(&body, &mut errs);
        assert!(errs.is_empty(), "{errs:?}");
        s
    };
    // `reads`: the oldest version of the schema that may use a database at this one.
    let v1 = schema("model Room\n  name: string\n");
    let (lock1, _) = plan(None, &v1, &[], &mut Vec::new());
    assert_eq!(lock1.reads(false), 1);
    // A model, a field that may be none, one with a default, a plain index, a full-text index: only added.
    let v2 = schema("model Room\n  name: string\n  badge: string?\n  size: number = 1\n  index size\n  index name fulltext\nmodel Tag\n  word: string\n");
    let mut errs = Vec::new();
    let (lock2, sql) = plan(Some(&lock1), &v2, &[], &mut errs);
    assert!(errs.is_empty() && !sql.is_empty(), "{errs:?}");
    assert_eq!((lock2.version, lock2.reads(false)), (2, 1), "{sql:?}");
    assert!(lock2.plan(&v2, false).starts_with("{version:2,reads:1,"));
    // A rename since: what was there changed, and a build before it may not use the data.
    let v3 = schema("model Room\n  title: string was name\n  badge: string?\n  size: number = 1\n  index size\n  index title fulltext\nmodel Tag\n  word: string\n");
    let (lock3, _) = plan(Some(&lock2), &v3, &[], &mut errs);
    assert_eq!((lock3.version, lock3.reads(false)), (3, 3));
    // Then only adds again: a build at 3 may use 4's data, one at 2 still not.
    let v4 = schema("model Room\n  title: string was name\n  badge: string?\n  size: number = 1\n  index size\n  index title fulltext\nmodel Tag\n  word: string\n  n: number?\n");
    let (lock4, _) = plan(Some(&lock3), &v4, &[], &mut errs);
    assert_eq!((lock4.version, lock4.reads(false)), (4, 3));
    // A field filled in for the rows there (`= now`), and a unique index: not only added.
    for (src, what) in [
        ("model Room\n  title: string was name\n  badge: string?\n  size: number = 1\n  index size\n  index title fulltext\n  made: time = now\nmodel Tag\n  word: string\n  n: number?\n", "a time filled in"),
        ("model Room\n  title: string was name\n  badge: string?\n  size: number = 1\n  index size\n  index title fulltext\n  unique badge\nmodel Tag\n  word: string\n  n: number?\n", "a unique index"),
    ] {
        let (lock5, _) = plan(Some(&lock4), &schema(src), &[], &mut errs);
        assert_eq!((lock5.version, lock5.reads(false)), (5, 5), "{what}");
    }
    assert!(errs.is_empty(), "{errs:?}");
}
