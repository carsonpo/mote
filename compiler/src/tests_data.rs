//! Data that is safe for more than one process, and one database for several
//! apps: `mote restore`, what the back end's runtime opens its databases
//! with, `readonly`, `server every … once`, and `mote check --against`. (What
//! each does when it runs is tests/wal_snapshots.real.mjs and tests/shared_db.real.mjs.)

use crate::build::compile_str;

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// The back end's JavaScript of a program.
fn server(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.server.map(|s| s.0).unwrap_or_default(),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mote-tests-data-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn restore_puts_a_snapshots_databases_back_and_takes_the_old_log_away() {
    let dir = scratch("restore");
    let (snap, data) = (dir.join("backups/2026-11-20T14-00-00Z"), dir.join("data"));
    std::fs::create_dir_all(snap.join("shops")).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(snap.join("app.sqlite"), "the snapshot's").unwrap();
    std::fs::write(snap.join("shops/north.sqlite"), "north").unwrap();
    std::fs::write(snap.join("notes.txt"), "not a database").unwrap();
    // What is there now: a database, its log, and something that is nobody's to touch.
    std::fs::write(data.join("app.sqlite"), "what went wrong").unwrap();
    std::fs::write(data.join("app.sqlite-wal"), "a log of what went wrong").unwrap();
    std::fs::write(data.join("app.sqlite-shm"), "its index").unwrap();
    std::fs::write(data.join("vapid.json"), "{}").unwrap();
    let names = crate::restore(&snap, &data).unwrap();
    assert_eq!(names, ["app.sqlite", "shops/north.sqlite"]);
    assert_eq!(std::fs::read_to_string(data.join("app.sqlite")).unwrap(), "the snapshot's");
    assert_eq!(std::fs::read_to_string(data.join("shops/north.sqlite")).unwrap(), "north");
    assert!(!data.join("app.sqlite-wal").exists() && !data.join("app.sqlite-shm").exists());
    assert!(data.join("vapid.json").exists() && !data.join("notes.txt").exists());
    assert!(!data.join("app.sqlite.restoring").exists());
    // The stored files and the notification key come back too: a file the snapshot has and the
    // data folder lacks (or has otherwise) is put back; one only the data folder has is left
    // for the back end's sweep; the snapshot's own `files/` is not read as databases.
    std::fs::create_dir_all(snap.join("files")).unwrap();
    std::fs::create_dir_all(data.join("files")).unwrap();
    std::fs::write(snap.join("files/aa"), "a photo").unwrap();
    std::fs::write(snap.join("files/bb"), "kept").unwrap();
    std::fs::write(snap.join("files/x.sqlite"), "a file a row names").unwrap();
    std::fs::write(data.join("files/bb"), "kept").unwrap();
    std::fs::write(data.join("files/cc"), "newer than the snapshot").unwrap();
    std::fs::write(snap.join("vapid.json"), "{\"the\":\"key\"}").unwrap();
    let names = crate::restore(&snap, &data).unwrap();
    assert_eq!(names, ["app.sqlite", "shops/north.sqlite", "files/ (2 put back)", "vapid.json"]);
    assert_eq!(std::fs::read_to_string(data.join("files/aa")).unwrap(), "a photo");
    assert_eq!(std::fs::read_to_string(data.join("files/x.sqlite")).unwrap(), "a file a row names");
    assert!(data.join("files/cc").exists() && !data.join("x.sqlite").exists());
    assert_eq!(std::fs::read_to_string(data.join("vapid.json")).unwrap(), "{\"the\":\"key\"}");
    // A folder with no database in it is not a snapshot, and nothing is touched.
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(crate::restore(&empty, &data).unwrap_err().contains("holds no database"));
    assert!(crate::restore(&dir.join("nowhere"), &data).unwrap_err().contains("can't read the snapshot"));
    assert_eq!(std::fs::read_to_string(data.join("app.sqlite")).unwrap(), "the snapshot's");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_database_the_back_end_keeps_is_opened_in_one_place() {
    // A model, a database by name, accounts and the inbox: one opening fn (`DBO`), which
    // gives each its log and its wait; nothing else makes a database on disk.
    let s = server(
        "model Entry\n  n: int\n  owner: id = me\n  read anyone\nserver fn f(): number\n  let d = sql.open(\"shop\")?\n  let u = auth.me()?\n  notify.send(u?.id ?? \"\", {title: \"t\", body: \"b\", url: \"/\"})?\n  return 1\naction go\n  log(f() else 0)\nbutton \"go\" press=go\n",
    );
    assert!(s.contains("journal_mode = WAL") && s.contains("busy_timeout = 5000"), "{s}");
    assert!(s.contains("synchronous = "), "{s}");
    assert_eq!(s.matches("journal_mode = WAL").count(), 1, "one place sets the log");
    // (The reading connection of the models, and a snapshot's copy, only read: `readonly`.)
    for made in s.match_indices("new Database(") {
        let rest = &s[made.0..(made.0 + 120).min(s.len())];
        let fine = rest.contains("create:") && s[..made.0].ends_with("=")
            || rest.contains("readonly")
            || rest.contains(":memory:");
        assert!(fine, "{rest}");
    }
    assert_eq!(s.matches("{create:").count(), 1, "{s}");
    // Snapshots come with it, and are off unless MOTE_BACKUP says where.
    assert!(s.contains("VACUUM INTO") && s.contains("MOTE_BACKUP"), "{s}");
}

// ---- One database for several apps

const SHOP: &str = "model Price\n  item: string unique\n  cents: int\n  read anyone\n  add anyone\nmodel Order\n  price: Price cascade\n  note: string?\n  read anyone\n  write anyone\n";

#[test]
fn readonly_is_the_apps_own_word_on_a_model_it_only_reads() {
    let page = "live prices: Price[] = Price.find({}) else []\nfor p in prices key=p.id\n  text p.item\n";
    // The model's data says so (`ro`), for the engine and the door; the other model is as it was.
    let s = server(&format!("{SHOP}readonly Price\n{page}"));
    let price = &s[s.find("Price:{local:0").unwrap()..s.find("Order:{local:0").unwrap()];
    assert!(price.contains(",ro:1}"), "{price}");
    assert_eq!(s.matches("ro:1").count(), 1, "{s}");
    assert!(!server(&format!("{SHOP}{page}")).contains("ro:1"));
    // Several on a line; reads of them are as ever.
    let ok = format!("{SHOP}readonly Price, Order\n{page}server fn n(): number\n  return Order.count({{}})?\naction go\n  log(n() else 0)\nbutton \"go\" press=go\n");
    assert_eq!(said(&ok), "");
    // A write of one, in the page or in a `server fn`, is refused where it is written.
    let writes = |body: &str| said(&format!("{SHOP}readonly Price\n{page}{body}"));
    let in_page = writes("action free\n  Price.add({item: \"a chair\", cents: 0})?\nbutton \"free\" press=free\n");
    assert!(in_page.contains("H118") && in_page.contains("this program only reads `Price`"), "{in_page}");
    assert!(in_page.contains("`Price.add` writes it"), "{in_page}");
    for op in [
        "Price.set(\"a\", {cents: 1})",
        "Price.setAll({}, {cents: 1})",
        "Price.del(\"a\")",
        "Price.addAll([])",
        "Price.take({}, {cents: 1})",
    ] {
        let e = writes(&format!(
            "server fn f(): number\n  {op}?\n  return 1\naction go\n  log(f() else 0)\nbutton \"go\" press=go\n"
        ));
        assert!(e.contains("H118") && e.contains("writes it"), "{op}: {e}");
    }
    // (The other model is still this program's to write.)
    assert_eq!(writes("action more\n  Order.add({price: \"p\"})?\nbutton \"more\" press=more\n"), "");
    // A hook on it would never run: hooks run in the app that writes.
    let hook = writes("server after Price.add(p)\n  log(p.item)\n");
    assert!(hook.contains("H118") && hook.contains("a hook on it would never run"), "{hook}");
    // What the line may name: a model of the back end that is there, once.
    let unknown = said(&format!("{SHOP}readonly Prise\n{page}"));
    assert!(unknown.contains("H118") && unknown.contains("there is no model `Prise`"), "{unknown}");
    assert!(unknown.contains("Price"), "{unknown}");
    let local = said(&format!("{SHOP}local model Draft\n  text: string = \"\"\nreadonly Draft\n{page}"));
    assert!(local.contains("H118") && local.contains("`local model`"), "{local}");
    let twice = said(&format!("{SHOP}readonly Price, Price\n{page}"));
    assert!(twice.contains("H118") && twice.contains("said twice"), "{twice}");
    // (A state may still be called so.)
    assert_eq!(said("state readonly = false\ntext `${readonly}`\n"), "");
}

#[test]
fn the_back_end_is_told_what_its_program_is_called_and_which_blocks_one_process_runs() {
    let src = format!("app \"Pro\"\n{SHOP}server every 60000 once\n  Price.add({{item: \"x\", cents: 1}})?\nserver every 500\n  log(\"tick\")\nlive prices: Price[] = Price.find({{}}) else []\nfor p in prices key=p.id\n  text p.item\n");
    let s = server(&src);
    // The name goes with the plan: what the program is, among those at one database.
    assert!(s.contains("{app:\"Pro\",version:1,reads:1,create:["), "{s}");
    // `once` is the fourth of a block's entry; a block without it has three.
    let work = &s[s.find("BG([").unwrap()..];
    assert!(work.contains("$once,1]") && work.matches(",1]").count() == 1, "{work}");
    // What several back ends at one database need comes with the models, and is asked for by a setting.
    for part in ["MOTE_SQL", "mote_changes", "mote_lease", "mote_apps", "data_version"] {
        assert!(s.contains(part), "{part}");
    }
    let plain = server("server fn f(): number = 1\naction go\n  log(f() else 0)\nbutton \"go\" press=go\n");
    assert!(!plain.contains("mote_changes"));
}

#[test]
fn check_against_says_where_two_programs_disagree_about_a_model_both_keep() {
    let schema = |src: &str| {
        let mut p = crate::parse::Parser::new(src);
        let body = p.body();
        let mut errs = Vec::new();
        let s = crate::model::read(&body, &mut errs);
        assert!(errs.is_empty() && p.errs.is_empty(), "{src}");
        s
    };
    let against = |a: &str, b: &str| crate::model::against(&schema(a), &schema(b), "pro", "customer");
    let price = |fields: &str, more: &str| format!("model Price\n  item: string unique\n{fields}  read anyone\n{more}");
    // The same declaration: nothing to say, and the model is named as shared.
    let (wrong, both) = against(&price("  cents: int\n", "model Tick\n  by: string\n"), &price("  cents: int\n", ""));
    assert!(wrong.is_empty() && both == ["Price"], "{wrong:?} {both:?}");
    // A field kept differently: named, with both declarations.
    let (wrong, _) = against(&price("  cents: int\n", ""), &price("  cents: string\n", ""));
    assert_eq!(wrong, ["`Price.cents`: `int` in pro, `string` in customer: the two keep it differently"]);
    // (`int` and `time` are kept alike, and so are `string` and `id`.)
    assert!(against(&price("  at: int\n  who: string\n", ""), &price("  at: time\n  who: id\n", "")).0.is_empty());
    // May be none in one, must be there in the other: the first could add what the second cannot read…
    let (wrong, _) = against(&price("  cents: int?\n", ""), &price("  cents: int\n", ""));
    assert!(wrong.len() == 1 && wrong[0].contains("may be none in pro and must be there in customer"), "{wrong:?}");
    // …unless the first only reads the model.
    assert!(against(&price("  cents: int?\n", "readonly Price\n"), &price("  cents: int\n", "")).0.is_empty());
    // A field only one declares: fine if it may be none, or if the other never adds rows.
    assert!(against(&price("  cents: int\n  note: string?\n", ""), &price("  cents: int\n", "")).0.is_empty());
    let (wrong, _) = against(&price("  cents: int\n  tax: int\n", ""), &price("  cents: int\n", ""));
    let want = "`Price.tax`: `int` in pro, and not declared in customer, which adds `Price` rows";
    assert!(wrong.len() == 1 && wrong[0].contains(want), "{wrong:?}");
    assert!(against(&price("  cents: int\n  tax: int\n", ""), &price("  cents: int\n", "readonly Price\n"))
        .0
        .is_empty());
    // One with a default that is a value is fine: the column has the default too, and the database fills it in.
    assert!(against(&price("  cents: int\n", ""), &price("  cents: int\n  label: string = \"plain\"\n", ""))
        .0
        .is_empty());
    // (Not one the engine makes, `= now`: the other program's rows would have none.)
    let (wrong, _) = against(&price("  cents: int\n", ""), &price("  cents: int\n  at: time = now\n", ""));
    assert!(wrong.len() == 1 && wrong[0].contains("`time` with a default in customer"), "{wrong:?}");
    // Another key.
    let (wrong, _) =
        against("model Price\n  item: string key\n  cents: int\n", "model Price\n  item: string\n  cents: int\n");
    assert!(wrong.iter().any(|w| w.contains("the key is `item` in pro and `id` in customer")), "{wrong:?}");
    // No model in common: nothing to disagree about. A `local model` is each browser's own.
    let (wrong, both) = against(
        "model A\n  x: int\nlocal model D\n  t: string = \"\"\n",
        "model B\n  x: string\nlocal model D\n  t: int = 0\n",
    );
    assert!(wrong.is_empty() && both.is_empty());
}

/// `mote migrate --to postgres`: the program built as the mover (part MOVE and `MOVE(schema,
/// plan)` where the server would start), and an ordinary build with none of it.
#[test]
fn the_mover_is_built_in_place_of_the_server_and_in_no_other_build() {
    let dir = scratch("mover");
    let entry = dir.join("app.mote");
    let src =
        "app \"Shop\"\nmodel Order\n  item: string\n  read anyone\nserver fn n(): number requires anyone\n  return 1\n";
    std::fs::write(&entry, src).unwrap();
    let moved = crate::build::compile_move(&entry).unwrap().server.unwrap().0;
    assert!(moved.contains("MOVE({Order:") && moved.contains("app:\"Shop\""), "{moved}");
    assert!(!moved.contains("\nSRV(") && !moved.contains("MDS({Order"));
    let built = crate::build::compile(&entry, crate::build::Mode::Single).unwrap().server.unwrap().0;
    assert!(built.contains("\nSRV(") && !built.contains("moveStores") && !built.contains("MOVE("));
    assert_eq!(server(src), built);
}
