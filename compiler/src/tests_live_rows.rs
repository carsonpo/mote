//! Lists kept by their rows: what a page that keeps a model's read carries, what the
//! back end carries to send rows, `--perf`'s word on a list with no bound, and a
//! column's default in the table a back end makes.

use crate::build::compile_str;
use crate::perf::report;

const MSG: &str = "model Msg\n  room: string\n  text: string\n  at: int\n  state: string = \"said\"\n  rank: number = 0\n  seen: bool = false\n  tags: json = []\n  read anyone\n  add anyone\n";

fn ok(src: &str) -> crate::build::Output {
    match compile_str(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

#[test]
fn a_page_that_keeps_a_models_read_can_take_its_rows() {
    let o = ok(&format!("{MSG}live msgs: Msg[] = Msg.find({{room: \"a\"}}, {{order: \"at\", last: 50}}) else []\nfor m in msgs key=m.id\n  text m.text\n"));
    // The part that puts a row in the value held, and what it needs: the order SQLite gives, a filter against a row.
    assert!(o.html.contains("ROWM=") && o.html.contains("ROWA=") && o.html.contains("self.__moterows="), "{}", o.html);
    assert!(o.html.contains("MDMO=") && o.html.contains("MDMH="), "{}", o.html);
    // The line hands it the messages of rows.
    assert!(o.html.contains("typeof ROWM!==\"undefined\""), "{}", o.html);
    // A `for` over a list kept so leaves a row alone whose item is the one it holds.
    assert!(o.html.contains(".__s"), "{}", o.html);
    // The back end: sends rows, counts its commits, and can be told to check or to stop.
    let server = o.server.unwrap().0;
    assert!(server.contains("t:\"row\"") && server.contains("t:\"chk\""), "{server}");
    assert!(server.contains("MOTE_ROWS_CHECK") && server.contains("process.env.MOTE_ROWS===\"0\""), "{server}");
    assert!(server.contains("MXC=()=>mxcc"), "{server}");
}

#[test]
fn a_page_with_no_models_read_kept_carries_none_of_it() {
    // A `server live fn`: the line, and nothing for rows.
    let o = ok("server live fn nums(): number[]\n  return [1]\nlive ns: number[] = nums() else []\nfor n in ns\n  text `${n}`\n");
    assert!(!o.html.contains("ROWM=") && !o.html.contains("__moterows"), "{}", o.html);
    assert!(o.html.contains("typeof ROWM!==\"undefined\""), "{}", o.html);
    // A model read once (a resource) is not kept by rows either.
    let o = ok(&format!("{MSG}resource msgs: Msg[] = Msg.find({{}}) else []\nfor m in msgs\n  text m.text\n"));
    assert!(!o.html.contains("ROWM="), "{}", o.html);
}

#[test]
fn perf_names_a_live_list_with_no_bound() {
    let src = format!("{MSG}state room = \"a\"\nlive all: Msg[] = Msg.find({{room: room}}, {{order: \"at\"}}) else []\nlive every: Msg[] = Msg.find() else []\nlive newest: Msg[] = Msg.find({{room: room}}, {{order: \"at\", last: 50}}) else []\nlive first: Msg[] = Msg.find({{}}, {{limit: 10}}) else []\nlive n: number = Msg.count({{}}) else 0\ntext `${{all.length}} ${{every.length}} ${{newest.length}} ${{first.length}} ${{n}}`\n");
    let o = ok(&src);
    let lists: Vec<&str> = o.notes.iter().filter(|d| d.id == "P002").map(|d| d.msg.as_str()).collect();
    assert_eq!(
        lists,
        vec![
            "`all` keeps `Msg.find(…)` with no `limit` or `last`",
            "`every` keeps `Msg.find(…)` with no `limit` or `last`"
        ]
    );
    let said = report(&o.notes, &o.placed, None, false);
    assert!(said.contains("live lists with no bound (sent whole when a page first asks"), "{said}");
    assert!(said.contains("page.mote:12:1: `all` keeps `Msg.find(…)` with no `limit` or `last`"), "{said}");
    // (They are not among what is copied to a worker.)
    assert!(said.starts_with("copied to a worker: nothing with a name."), "{said}");
    let json = report(&o.notes, &o.placed, None, true);
    assert!(json.starts_with("{\"copied\":[],\"live_lists_with_no_bound\":[{"), "{json}");
    // A program with none is told nothing more than before.
    let o = ok(&format!("{MSG}live newest: Msg[] = Msg.find({{}}, {{last: 5}}) else []\ntext `${{newest.length}}`\n"));
    assert!(!report(&o.notes, &o.placed, None, false).contains("live lists"), "a bounded list was named");
}

#[test]
fn a_back_ends_table_is_made_with_its_columns_defaults() {
    let o = ok(&format!("{MSG}live n: number = Msg.count({{}}) else 0\ntext `${{n}}`\n"));
    let server = o.server.unwrap().0;
    // Text, a number, yes or no, JSON: each a default of the column itself; the key, and a field with none, have none.
    let want = "CREATE TABLE IF NOT EXISTS \\\"Msg\\\" (\\\"id\\\" TEXT PRIMARY KEY, \\\"room\\\" TEXT, \\\"text\\\" TEXT, \\\"at\\\" INTEGER, \\\"state\\\" TEXT DEFAULT 'said', \\\"rank\\\" REAL DEFAULT 0, \\\"seen\\\" INTEGER DEFAULT 0, \\\"tags\\\" TEXT DEFAULT '[]')";
    assert!(server.contains(want), "{server}");
    // The page's own database is one program's: its tables are made as they were.
    let o = ok("local model Note\n  title: string\n  body: string = \"\"\nresource notes: Note[] = Note.find({}) else []\nfor n in notes\n  text n.title\n");
    assert!(o.html.contains("(\\\"id\\\" TEXT PRIMARY KEY, \\\"title\\\" TEXT, \\\"body\\\" TEXT)"), "{}", o.html);
}
