//! Full-text search on a model (`index text, title fulltext`, `T.search`,
//! `T.searchCount`): what is parsed, typed, written out, planned and refused.
//! (What a search gives when it runs, and what someone hostile is told, is
//! tests/fulltext_server.real.mjs; the words a person types, made into what the
//! index is asked, are tried there too.)

use crate::build::compile_str;
use crate::model::{plan, read, Lock};

fn ok(src: &str) -> (String, String) {
    match compile_str(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

const CHAT: &str = "model Member\n  id: id = me\n  name: string\n  read anyone\n  add if me != none\nmodel Message\n  from: Member = me\n  text: string\n  title: string?\n  at: time = now\n  tags: string[] = []\n  secret: string = \"\" hidden\n  mine: Member = me private\n  index text, title fulltext\n  read if from == me\n  add if me != none\nmodel Ledger\n  entry: string\n  index entry fulltext\nmodel Plain\n  body: string\n  read anyone\n";

fn schema_of(src: &str) -> crate::model::Schema {
    let mut p = crate::parse::Parser::new(src);
    let body = p.body();
    let mut errs = p.errs;
    let s = read(&body, &mut errs);
    assert!(errs.is_empty(), "{}", errs.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n"));
    s
}

#[test]
fn a_full_text_index_is_a_line_of_the_model() {
    let page = "live hits = Message.search(\"fox\") else []\nfor h in hits\n  text h.snippet\n";
    let (h, server) = ok(&format!("{CHAT}{page}"));
    // The engine is told which fields the index has, in its order.
    assert!(server.contains("fts:[\"text\",\"title\"]"), "{server}");
    assert!(server.contains("Ledger:{") && server.contains("fts:[\"entry\"]"), "{server}");
    // A new database gets the index table, its three triggers, and the index built.
    for part in [
        "CREATE VIRTUAL TABLE IF NOT EXISTS \\\"Message_fts\\\" USING fts5(\\\"text\\\", \\\"title\\\", content=\\\"Message\\\", content_rowid=\\\"rowid\\\", tokenize=\\\"unicode61 remove_diacritics 2\\\")",
        "CREATE TRIGGER IF NOT EXISTS \\\"Message_fts_ai\\\" AFTER INSERT ON \\\"Message\\\" BEGIN INSERT INTO \\\"Message_fts\\\"(rowid, \\\"text\\\", \\\"title\\\") VALUES (new.rowid, new.\\\"text\\\", new.\\\"title\\\"); END",
        "CREATE TRIGGER IF NOT EXISTS \\\"Message_fts_ad\\\" AFTER DELETE ON \\\"Message\\\" BEGIN INSERT INTO \\\"Message_fts\\\"(\\\"Message_fts\\\", rowid, \\\"text\\\", \\\"title\\\") VALUES ('delete', old.rowid, old.\\\"text\\\", old.\\\"title\\\"); END",
        "CREATE TRIGGER IF NOT EXISTS \\\"Message_fts_au\\\" AFTER UPDATE OF \\\"text\\\", \\\"title\\\" ON \\\"Message\\\" BEGIN INSERT INTO \\\"Message_fts\\\"(\\\"Message_fts\\\", rowid,",
        "INSERT INTO \\\"Message_fts\\\"(\\\"Message_fts\\\") VALUES ('rebuild')",
    ] {
        assert!(server.contains(part), "{part}\n{server}");
    }
    // The page asks through the door, and a `live` value may be a search.
    assert!(h.contains("\"Message.search\""), "{h}");
    // A local model has one too, in the page's own SQLite.
    let (h, server) = ok("local model Draft\n  words: string\n  index words fulltext\nresource ds = Draft.search(\"plan\", {}, {order: \"words\"}) else []\nresource n: number = Draft.searchCount(\"plan\") else 0\nfor d in ds\n  text `${d.snippet} ${d.rank} ${n}`\n");
    assert!(server.is_empty());
    assert!(h.contains("fts:[\"words\"]") && h.contains("USING fts5(\\\"words\\\""), "{h}");
    assert!(h.contains("MD(\"Draft\",\"search\",[\"plan\",{},{\"order\":\"words\"}])"), "{h}");
    assert!(h.contains("MD(\"Draft\",\"searchCount\",[\"plan\"])"), "{h}");
}

#[test]
fn only_text_every_reader_may_read_is_indexed() {
    let model = |lines: &str| {
        format!("model User\n  id: id = me\n  read anyone\nmodel M\n  text: string\n  n: number = 0\n  tags: string[] = []\n  who: User = me private\n  pass: string = \"\" hidden\n  slug: string key\n  other: User?\n{lines}  read anyone\ntext \"x\"\n")
    };
    for (lines, why) in [
        ("  index pass fulltext\n", "`M.pass` is `hidden`, and what a search finds and quotes is read by the page: it cannot be in the full-text index"),
        ("  index text, who fulltext\n", "`M.who` is `private`, and what a search finds and quotes is read by the page"),
        ("  index slug fulltext\n", "`M.slug` is the key"),
        ("  index n fulltext\n", "a full-text index is of text, and `M.n` is not a `string`"),
        ("  index tags fulltext\n", "`M.tags` is not a `string`"),
        ("  index other fulltext\n", "`M.other` is not a `string`"),
        ("  index nothing fulltext\n", "`M` has no field `nothing` to index"),
        ("  index text, text fulltext\n", "names `text` twice"),
        ("  index text fulltext\n  index text fulltext\n", "`M` has two full-text indexes"),
        ("  rank: number = 0\n  index text fulltext\n", "`M.search` gives each row a `rank` and a `snippet`, and `M` has a field called `rank`"),
        ("  snippet: string = \"\"\n  index text fulltext\n", "has a field called `snippet`"),
    ] {
        let s = said(&model(lines));
        assert!(s.contains("H110") && s.contains(why), "{lines}: {s}");
    }
    // (A field called `fulltext` is still a field: the word counts only at the end of the line.)
    ok("local model N\n  fulltext: string\n  body: string\n  index fulltext, body\n  index body, fulltext fulltext\ntext \"x\"\n");
    let s =
        said("model M\n  text: string\n  index text fulltext\n  read anyone\nmodel M_fts\n  a: string\ntext \"x\"\n");
    assert!(s.contains("H110") && s.contains("a table called `M_fts`"), "{s}");
}

#[test]
fn a_search_is_typed_like_the_other_reads() {
    let page = |line: &str| format!("{CHAT}state q = \"\"\naction go\n  {line}\nbutton \"go\" press=go\n");
    for good in [
        "let hits = Message.search(q)?\n  log(hits.length, hits[0].rank + 1, hits[0].snippet.split(\"*\"), hits[0].text, hits[0].title)",
        "log(Message.search(q, {from: \"a\"}, {limit: 20, order: \"rank\"})?.map(h => h.id))",
        "let page = Message.search(q, {}, {order: \"at desc\", limit: 2})?\n  log(Message.search(q, {}, {after: page.at(-1)})?, Message.search(q, {}, {after: \"key\"})?)",
        "log(Message.search(q, {any: [{at: after(3)}, {title: none}]}, {snippet: {field: \"title\", around: 20, mark: \"**\"}})?)",
        "log(Message.searchCount(q)? + 1, Message.searchCount(q, {at: before(9)})?)",
        "let s: string = Message.search(q)?.map(h => h.snippet).join(\" \")\n  log(s)",
    ] {
        ok(&page(good));
    }
    for (bad, id, why) in [
        (
            "log(Plain.search(q)?)",
            "H110",
            "`Plain` has no full-text index, so there is nothing for `Plain.search` to look in",
        ),
        ("log(Plain.searchCount(q)?)", "H110", "in the model: `index body fulltext`"),
        (
            "log(Ledger.search(q)?)",
            "H112",
            "`Ledger` has no `read` rule, so the page may not: `Ledger.search` is closed",
        ),
        ("log(Ledger.searchCount(q)?)", "H112", "`Ledger.searchCount` is closed"),
        ("log(Message.search()?)", "H064", "`Message.search` takes (words, filter, options)"),
        ("log(Message.searchCount(q, {}, {})?)", "H064", "`Message.searchCount` takes (words, filter)"),
        ("log(Message.search(7)?)", "H067", "the words `Message.search` looks for"),
        ("log(Message.search(q, {secret: \"x\"})?)", "H112", "`Message.secret` is hidden from the page"),
        ("log(Message.search(q, {txt: \"x\"})?)", "H063", "Message has no field `txt`"),
        ("log(Message.search(q, {tags: \"x\"})?)", "H064", "a filter cannot look inside it"),
        ("log(Message.search(q, {}, {order: \"mine\"})?)", "H064", "does not name a field of Message"),
        ("log(Message.search(q, {}, {order: \"secret desc\"})?)", "H064", "does not name a field of Message"),
        ("log(Message.search(q, {}, {order: \"bm25\"})?)", "H064", "does not name a field of Message"),
        ("log(Message.search(q, {}, {with: [\"from\"]})?)", "H063", "`search` has no option `with`"),
        ("log(Message.search(q, {}, {last: 3})?)", "H063", "`search` has no option `last`"),
        ("log(Message.search(q, {}, {limit: \"3\"})?)", "H067", "`limit`"),
        ("log(Message.search(q, {}, {after: 3})?)", "H067", "`after` is the last row you have, or its key"),
        (
            "log(Message.search(q, {}, {snippet: {field: \"secret\"}})?)",
            "H063",
            "a snippet is of a field in the full-text index, and `secret` is not in Message's",
        ),
        ("log(Message.search(q, {}, {snippet: {field: \"at\"}})?)", "H063", "the index has: text, title"),
        (
            "log(Message.search(q, {}, {snippet: {around: 65}})?)",
            "H064",
            "`around: 65` is not a number of words from 1 to 64",
        ),
        ("log(Message.search(q, {}, {snippet: {around: 0}})?)", "H064", "from 1 to 64"),
        ("log(Message.search(q, {}, {snippet: {mark: 1}})?)", "H067", "`snippet.mark`"),
        ("log(Message.search(q, {}, {snippet: {colour: \"red\"}})?)", "H063", "`snippet` has no `colour`"),
        ("let hs = Message.search(q)?\n  log(hs[0].secret.length)", "H0", "none"),
        ("let hs = Message.search(q)?\n  let n: number = hs[0].snippet", "H0", "string"),
        ("let hs = Message.search(q)?\n  log(hs[0].rank.length)", "H0", "number"),
        ("let x = Message.search(q)", "H0", ""),
    ] {
        let s = said(&page(bad));
        assert!(s.contains(id) && s.contains(why), "{bad}: {s}");
    }
}

#[test]
fn the_back_end_searches_without_the_rules_unless_it_says_as_me() {
    let src = format!("{CHAT}server fn all(q: string): number\n  return Ledger.searchCount(q)? + Message.search(q, {{secret: \"x\"}}, {{order: \"secret\", limit: 5000}})?.length\nserver fn mine(q: string)\n  return Message.as(me).search(q, {{}}, {{snippet: {{mark: \"*\"}}}})?\nserver fn whole(q: string)\n  return Message.search(q)?\naction go\n  let ms = mine(\"a\")?\n  let ws = whole(\"a\")?\n  log(all(\"a\")?, ms[0].snippet, ws[0].rank + 1, ws[0].text)\nbutton \"go\" press=go\n");
    let (_, server) = ok(&src);
    assert!(server.contains("MD(\"Ledger\",\"searchCount\",[$q],0)"), "{server}");
    assert!(server.contains("MD(\"Message\",\"search\",[$q,{},{\"snippet\":{\"mark\":\"*\"}}],1)"), "{server}");
    // What a `server fn` returns of a search is without what the model hides, as a find's rows are.
    assert!(server.contains("[\"a\",[\"m\",[\"secret\",\"?mine\"],{}]]"), "{server}");
    // Through `.as(me)` the rules hold: a hidden field is no filter, a model with no `read` rule is closed.
    let bad = |line: &str| {
        said(&format!("{CHAT}server fn f(q: string): number\n  {line}\n  return 1\naction go\n  log(f(\"a\")?)\nbutton \"go\" press=go\n"))
    };
    let s = bad("log(Message.as(me).search(q, {secret: \"x\"})?)");
    assert!(s.contains("H112") && s.contains("hidden from the page"), "{s}");
    let s = bad("log(Ledger.as(me).searchCount(q)?)");
    assert!(s.contains("H112") && s.contains("nobody may through `.as(me)`"), "{s}");
    // A local model is not the back end's.
    let s = said("local model Draft\n  words: string\n  index words fulltext\nserver fn f(q: string): number\n  return Draft.searchCount(q)?\naction go\n  log(f(\"a\")?)\nbutton \"go\" press=go\n");
    assert!(s.contains("H113"), "{s}");
}

#[test]
fn the_lock_says_what_an_index_asks_of_a_database() {
    let v1 = schema_of("model Doc\n  body: string\n  title: string = \"\"\nmodel Memo\n  body: string\n  index body fulltext\nmodel Gone\n  body: string\n  index body fulltext\n");
    let (lock1, sql) = plan(None, &v1, &[], &mut Vec::new());
    assert!(sql.is_empty() && lock1.version == 1);
    // The lock remembers the index, and reads back what it wrote.
    let text = lock1.text();
    assert!(text.contains("model Memo key id\n  field id s must\n  field body s must\n  fulltext body\n"), "{text}");
    let kept = Lock::parse(&text);
    assert_eq!(kept.models, lock1.models);
    let (same, sql) = plan(Some(&kept), &v1, &[], &mut Vec::new());
    assert!(sql.is_empty() && same.version == 1);
    // An index for a model that had none: made, and built from the rows already there.
    let v2 = schema_of("model Doc\n  body: string\n  title: string = \"\"\n  index body fulltext\nmodel Memo\n  body: string\n  index body fulltext\nmodel Gone\n  body: string\n  index body fulltext\n");
    let mut errs = Vec::new();
    let (lock2, sql) = plan(Some(&kept), &v2, &[], &mut errs);
    assert!(errs.is_empty());
    let steps: Vec<&str> = sql.iter().map(|s| s.1.as_str()).collect();
    assert_eq!(steps.len(), 5, "{steps:?}");
    assert!(
        steps[0].starts_with("CREATE VIRTUAL TABLE IF NOT EXISTS \"Doc_fts\" USING fts5(\"body\", content=\"Doc\""),
        "{steps:?}"
    );
    assert_eq!(steps[4], "INSERT INTO \"Doc_fts\"(\"Doc_fts\") VALUES ('rebuild')");
    assert_eq!(lock2.version, 2);
    // Its fields change; a model with one is renamed, and so is an indexed field; one is taken
    // away (no data is lost by that: nothing is asked); a model with one is dropped.
    let v3 = schema_of("model Doc\n  body: string\n  title: string = \"\"\n  index title, body fulltext\nmodel Jotting was Memo\n  words: string was body\n  index words fulltext\nmodel Gone\n  body: string\n");
    let mut errs = Vec::new();
    let (lock3, sql) = plan(Some(&lock2), &v3, &[], &mut errs);
    assert!(errs.is_empty(), "{}", errs.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n"));
    let steps: Vec<&str> = sql.iter().map(|s| s.1.as_str()).collect();
    let at = |what: &str| {
        steps.iter().position(|s| s.starts_with(what)).unwrap_or_else(|| panic!("no step {what}: {steps:#?}"))
    };
    // (Taken away before the table is touched, made again after.)
    assert!(
        at("DROP TABLE IF EXISTS \"Doc_fts\"")
            < at("CREATE VIRTUAL TABLE IF NOT EXISTS \"Doc_fts\" USING fts5(\"title\", \"body\"")
    );
    assert!(at("DROP TRIGGER IF EXISTS \"Memo_fts_au\"") < at("ALTER TABLE \"Memo\" RENAME TO \"Jotting\""));
    assert!(at("DROP TABLE IF EXISTS \"Memo_fts\"") < at("ALTER TABLE \"Memo\" RENAME TO \"Jotting\""));
    assert!(
        at("ALTER TABLE \"Jotting\" RENAME COLUMN \"body\" TO \"words\"")
            < at("CREATE VIRTUAL TABLE IF NOT EXISTS \"Jotting_fts\" USING fts5(\"words\", content=\"Jotting\"")
    );
    assert!(
        at("CREATE TRIGGER IF NOT EXISTS \"Jotting_fts_au\" AFTER UPDATE OF \"words\" ON \"Jotting\"")
            < at("INSERT INTO \"Jotting_fts\"(\"Jotting_fts\") VALUES ('rebuild')")
    );
    assert!(
        at("DROP TABLE IF EXISTS \"Gone_fts\"") > 0
            && !steps.iter().any(|s| s.contains("CREATE VIRTUAL TABLE IF NOT EXISTS \"Gone_fts\""))
    );
    assert!(lock3.text().contains("model Jotting key id\n  field id s must\n  field words s must\n  fulltext words\n"));
    // A field of the index removed: the index goes first, so the column can.
    let v4 = schema_of("model Doc\n  body: string\n  dropped title\n  index body fulltext\nmodel Jotting\n  words: string\n  index words fulltext\ndropped Gone\n");
    let mut errs = Vec::new();
    let (_, sql) = plan(Some(&lock3), &v4, &[], &mut errs);
    assert!(errs.is_empty(), "{}", errs.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n"));
    let steps: Vec<&str> = sql.iter().map(|s| s.1.as_str()).collect();
    let at = |what: &str| {
        steps.iter().position(|s| s.starts_with(what)).unwrap_or_else(|| panic!("no step {what}: {steps:#?}"))
    };
    assert!(at("DROP TABLE IF EXISTS \"Doc_fts\"") < at("ALTER TABLE \"Doc\" DROP COLUMN \"title\""));
    assert!(
        at("ALTER TABLE \"Doc\" DROP COLUMN \"title\"")
            < at("CREATE VIRTUAL TABLE IF NOT EXISTS \"Doc_fts\" USING fts5(\"body\"")
    );
    assert!(steps.contains(&"DROP TABLE IF EXISTS \"Gone\""), "{steps:#?}");
    assert!(!steps.iter().any(|s| s.contains("Jotting")), "{steps:#?}");
}

#[test]
fn a_search_is_told_to_agents() {
    let src = format!("{CHAT}live hits = Message.search(\"fox\") else []\nfor h in hits\n  text h.snippet\n");
    let (h, _) = ok(&src);
    let said = h.split("id=\"mote-agent\">").nth(1).unwrap_or("").split("</script>").next().unwrap_or("");
    assert!(said.contains("{\"name\":\"search\",\"takes\":\"[words, filter, {order, limit, after, snippet: {field, around, mark}}]\",\"gives\":\"(Message & {rank: number, snippet: string})[]\",\"call\":\"POST /rpc/Message.search with a JSON array of the arguments\",\"may\":\"if from == me\"}"), "{said}");
    assert!(said.contains("{\"name\":\"searchCount\",\"takes\":\"[words, filter]\",\"gives\":\"number\",\"call\":\"POST /rpc/Message.searchCount"), "{said}");
    // (Not for a model with no index.)
    assert!(!said.contains("Plain.search") && !said.contains("Member.search"), "{said}");
}
