//! Staying up and seeing: `log.info` and its like, failures with a kind (`fail`'s second
//! argument, `err.kind`, `failure(a)?.kind`, `on failure`, `server on failure`), `server stop`,
//! the default time allowed outbound, and what a build writes for whoever runs it.

use crate::build::compile_str;

/// The page, and the back end's module.
fn ok(src: &str) -> (String, String) {
    match compile_str(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// What is said of a source that is refused: each message with its fix.
fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A `server fn` with this body, and a page that calls it.
fn back(body: &str) -> String {
    format!("server fn f(dir: string): string\n{body}\n  return \"\"\naction go\n  f(\"x\")?\nbutton \"go\" press=go\n")
}

#[test]
fn a_log_line_is_the_back_ends_json_and_the_pages_console() {
    let (page, server) = ok(&back(
        "  log.info(\"placed\", {dir, n: 2})\n  log.warn(\"slow\")\n  log.error(\"broke\", {dir})\n  log.debug(\"fine\")\n  log(dir, 3)",
    ));
    assert!(server.contains("LOG(\"info\",\"placed\",{\"dir\":$dir,\"n\":2});"), "{server}");
    assert!(server.contains("LOG(\"warn\",\"slow\");") && server.contains("LOG(\"error\",\"broke\",{\"dir\":$dir});"));
    assert!(server.contains("LOG(\"debug\",\"fine\");") && server.contains("LOGP($dir,3);"), "{server}");
    assert!(!server.contains("console.log($dir"), "`log(x)` on the back end is a line of its log");
    // (Every back end has the log and the one place that hears signals; none of it is in the page.)
    assert!(server.contains("let CID=") && server.contains("LOG=(") && server.contains("STO=("), "{server}");
    assert!(server.contains("process.on(") && !page.contains("LOGP") && !page.contains("MOTE_LOG"), "{page}");
    // In a page they are the console's, and `log(x)` is what it was.
    let (page, _) = ok("action go\n  log.info(\"a\", {n: 1})\n  log.warn(\"b\")\n  log.error(\"c\")\n  log.debug(\"d\")\n  log(\"e\", 1)\nbutton \"go\" press=go\n");
    assert!(page.contains("console.info(\"a\",{\"n\":1});console.warn(\"b\");console.error(\"c\");console.debug(\"d\");console.log(\"e\",1);"), "{page}");
    // Refused, with the fix.
    let no = said(&back("  log.trace(\"x\")"));
    assert!(no.contains("H125]: log has no `trace`") && no.contains("log has debug, info, warn and error"), "{no}");
    let no = said(&back("  log.info()"));
    assert!(no.contains("H125]: `log.info` takes a message, and fields if there are any"), "{no}");
    assert!(said(&back("  log.info(3)")).contains("H067]"), "the message is a text");
    let no = said(&back("  log.info(\"x\", \"y\")"));
    assert!(no.contains("H125]: the fields `log.info` takes are a record"), "{no}");
    assert!(said(&back("  log.info(\"x\", {a: 1}, 2)")).contains("H125]"));
}

#[test]
fn a_failure_may_say_a_cause_for_the_log_alone() {
    let src = "state note = \"\"\nserver fn check(n: number): number\n  if n > 3 fail(\"no\", {kind: \"invalid\", log: `too many: ${n}`})?\n  return n\nserver fn again(n: number): string\n  return `${check(n) else err => err.log}`\naction a\n  note = String(check(5) else err => `${err.kind} ${err.log}`)\nbutton \"a\" press=a\ntext note\n";
    let (page, server) = ok(src);
    // Thrown by FKL (FKM's failure, with `forLog`), and read straight off what was thrown.
    assert!(server.contains("FKL(\"no\",{\"kind\":\"invalid\",\"log\":`too many: ${$n}`})"), "{server}");
    assert!(server.contains("FKL=(") && server.contains("forLog"), "{server}");
    assert!(server.contains("($err$f?.forLog??\"\")"), "{server}");
    // The back end writes it on the call's line (`if LOGGED`), and in no answer.
    assert!(server.contains(".cause="), "{server}");
    assert!(page.contains("($err$f?.forLog??\"\")") && !page.contains("FKL="), "{page}");
    // A program that says no `log`: neither FKL nor the call line's cause.
    let (_, plain) = ok(
        "server fn check(n: number): number\n  if n > 3 fail(\"no\", {kind: \"invalid\"})?\n  return n\ntext \"x\"\n",
    );
    assert!(!plain.contains("FKL") && !plain.contains(".cause="), "{plain}");
    // A log is a text.
    assert!(said(&back("  fail(\"no\", {log: 3})?")).contains("H067]"), "a log is a text");
}

#[test]
fn a_failure_has_a_kind_and_is_still_its_words() {
    let src = "state note = \"\"\nserver fn stock(sku: string): number\n  if sku == \"\" fail(\"which?\")?\n  if sku == \"gone\" fail(\"out of stock\", {kind: \"stock\", data: {sku, left: 0}})?\n  return 3\naction a\n  note = String(stock(\"x\") else err => err)\naction b\n  note = String(stock(\"x\") else err => `${err.kind} ${err.id} ${err.where} ${err.words} ${err.data.left} ${err.length}`)\naction c\n  stock(\"x\")?\ntext `${failure(c) ?? \"\"} ${failure(c)?.kind ?? \"\"} ${failure(c)?.data?.left ?? \"\"}`\nbutton \"a\" press=a\nbutton \"b\" press=b\nbutton \"c\" press=c\n";
    let (page, server) = ok(src);
    // The second argument of `fail` rides on what is thrown; with none, what was written before is written.
    assert!(
        server.contains("FKM(\"out of stock\",{\"kind\":\"stock\",\"data\":{\"sku\":$sku,\"left\":0}})"),
        "{server}"
    );
    assert!(server.contains("(()=>{throw Object.assign(Error(\"which?\"),{said:1})})()"), "{server}");
    assert!(server.contains("FKM=("), "{server}");
    // A handler that only reads the words is as it was; one that reads a field is handed the failure too.
    assert!(page.contains("catch(e){return (($err)=>($err))(ER(e))}"), "{page}");
    assert!(page.contains("catch(e){return ($err$f=>(($err)=>(`${FK($err$f).kind} ${FK($err$f).id} ${FK($err$f).where} ${FK($err$f).words} ${FK($err$f).data.left} ${$err.length}`))(ER(e)))(e)}"), "{page}");
    // `failure(c)` is its words; `failure(c)?.kind` reads the whole failure the action kept.
    assert!(
        page.contains("FLR($c)") && page.contains("FLK($c)?.kind") && page.contains("FLK($c)?.data?.left"),
        "{page}"
    );
    assert!(page.contains("FK=(") && page.contains("FLK="), "{page}");
    // The kinds the page gives a status, and the id it sends with every call.
    assert!(
        page.contains("\"x-mote-call\":") && page.contains("401:\"signin\"") && page.contains("413:\"toobig\""),
        "{page}"
    );
    // Refused, with the fix.
    let no = said(&back("  fail(\"no\", {sort: \"x\"})?"));
    assert!(no.contains("H124]: `fail` takes `kind`, `data` and `log`, and this gives `sort`"), "{no}");
    assert!(no.contains("fail(\"out of stock\", {kind: \"stock\", data: {sku}})?"), "{no}");
    assert!(said(&back("  fail(\"no\", \"stock\")?")).contains("H124]: what follows a failure's words is written out"));
    assert!(said(&back("  fail(\"no\", {kind: 3})?")).contains("H067]"), "a kind is a text");
    assert!(said(&back("  fail(\"no\", {kind: \"a\"}, 1)?")).contains("H124]"));
    let no = said("server fn f(): number\n  return 1\naction go\n  f()?\ntext (failure(go)?.status ?? \"\")\nbutton \"go\" press=go\n");
    assert!(
        no.contains("H124]: a failure has no `status`")
            && no.contains("a failure has words, kind, id, data, where and at"),
        "{no}"
    );
    // (Outside an `else err =>`, a string has no `kind`.)
    assert!(said("state s = \"x\"\ntext s.kind\n").contains("H063]"));
}

#[test]
fn the_page_and_the_back_end_each_hear_what_nothing_else_did() {
    let src = "state top = \"\"\nmodel Fault\n  words: string\nserver fn f(): number\n  return 1\nserver on failure(f)\n  Fault.add({words: `${f.where} ${f.words} ${f.kind} ${f.call ?? \"\"} ${f.user ?? \"\"} ${f.id} ${f.stack.length}`})?\nserver on failure(g: Fault)\n  log.error(g.words)\nserver stop\n  log.info(\"bye\")\non failure(f)\n  top = `${f.kind} ${f.words} ${f.id} ${f.where} ${f.data}`\non failure(f: Failure)\n  if f.kind == \"signin\" go(\"/signin\")\naction run\n  f()?\nbutton \"go\" press=run\ntext top\n";
    let (page, server) = ok(src);
    // The back end's hearers, in the order written; `server stop` is the third list of its own work.
    let (first, second) = (server.find("LOGH($onfail$6_1);").unwrap(), server.find("LOGH($onfail$8_1);").unwrap());
    assert!(first < second, "{server}");
    assert!(server.contains("BG([],[],[[\"server stop (line 10)\",$stop$10_1]]);"), "{server}");
    assert!(
        server.contains("async function $onfail$6_1($f){")
            && server.contains("function $stop$10_1(){LOG(\"info\",\"bye\");}"),
        "{server}"
    );
    assert!(
        !page.contains("$onfail$") && !page.contains("$stop$") && !page.contains("LOGH"),
        "none of it is in the page"
    );
    // The page's, both; neither is an event of the open line.
    assert!(page.contains("FH($on$failure$12_1);") && page.contains("FH($on$failure$14_1);"), "{page}");
    assert!(!page.contains("ON(\"failure\"") && page.contains("FHT=("), "{page}");
    // What each is handed is known: a field it has not is refused.
    let no = said("server fn f(): number\n  return 1\nserver on failure(f)\n  log(f.status)\naction go\n  f()?\nbutton \"go\" press=go\n");
    assert!(no.contains("H063]"), "{no}");
    let no = said("on failure(f)\n  log(f.stack)\ntext \"x\"\n");
    assert!(no.contains("H063]"), "{no}");
    let no = said("server fn f(): number\n  return 1\nserver on failure(a, b)\n  log(a.words)\naction go\n  f()?\nbutton \"go\" press=go\n");
    assert!(
        no.contains("H124]: `server on failure` is handed the fault: one value")
            && no.contains("f.where, f.words, f.stack"),
        "{no}"
    );
    let no = said("on failure()\n  log(\"x\")\ntext \"x\"\n");
    assert!(no.contains("H124]: `on failure` is handed the failure: one value"), "{no}");
    // A task or a handler that waits tells `on failure` when it fails, in a page that has one, and only there.
    let task = "server fn f(): number\n  return 1\ntask\n  f()?\ntext \"x\"\n";
    let (with, _) = ok(&format!("on failure(f)\n  log(f.words)\n{task}"));
    assert!(with.contains("catch(x){console.error(x);FHT(x,\"task\")}"), "{with}");
    let (without, _) = ok(task);
    assert!(without.contains("catch(x){console.error(x)}") && !without.contains("FHT"), "{without}");
    // An event cannot take the name.
    let no = said(
        "server fn f(): number\n  emit(\"failure\", 1)\n  return 1\naction run\n  f()?\nbutton \"go\" press=run\n",
    );
    assert!(no.contains("H124]: an event cannot be called `failure`"), "{no}");
    // A program with nothing but a block of the back end's own has a back end.
    let (_, server) = ok("server stop\n  log(\"bye\")\ntext \"x\"\n");
    assert!(server.contains("BG([],[],[[\"server stop (line 1)\",$stop$1_1]]);"), "{server}");
}

#[test]
fn a_request_from_the_back_end_goes_out_under_its_limit() {
    let (page, server) = ok(&back(
        "  let a = net.get(dir)?\n  let b = net.text(dir, {timeout: 5})?\n  net.post(dir, {a: 1})?\n  let c = net.send(\"GET\", dir)?\n  log(a, b, c.status)",
    ));
    assert!(
        server.contains("NETH(\"GET\",$dir,void 0,void 0)")
            && server.contains("NETH(\"GET\",$dir,void 0,{\"timeout\":5},1)"),
        "{server}"
    );
    assert!(
        server.contains("NETH(\"POST\",$dir,{\"a\":1},void 0)") && server.contains("NSS(\"GET\",$dir,void 0)"),
        "{server}"
    );
    assert!(server.contains("MOTE_NET_TIMEOUT") && !page.contains("NETH"), "{server}");
    // A page's requests are the browser's, as they were.
    let (page, _) = ok("state s = \"\"\naction go\n  s = net.text(\"/x\")?\nbutton \"go\" press=go\ntext s\n");
    assert!(page.contains("NET(\"GET\",\"/x\",void 0,void 0,1)") && !page.contains("MOTE_NET_TIMEOUT"), "{page}");
}

#[test]
fn a_build_says_what_the_back_end_reads_and_how_to_run_it() {
    let src = "model Note\n  text: string\n  read anyone\nserver fn a(): string\n  return env(\"API_KEY\") + env(\"SITE\")\nserver fn b(name: string): string\n  let x = net.text(env(\"API_KEY\"))?\n  return env(name) + x\naction go\n  a()?\nbutton \"go\" press=go\n";
    let o = compile_str(src).ok().unwrap();
    // Each key written out, where it is read, in the order met; a key that is worked out is nobody's to list.
    assert_eq!(
        o.env,
        vec![
            ("API_KEY".to_string(), vec!["line:5".to_string(), "line:7".to_string()]),
            ("SITE".to_string(), vec!["line:5".to_string()])
        ]
    );
    let js = o.server.unwrap().0;
    let example = crate::ops::env_example(&o.env, &js);
    assert!(example.contains("# line:5, line:7\nAPI_KEY=\n# line:5\nSITE=\n"), "{example}");
    // The runtime's own settings: those this program's back end reads, and no others.
    for name in [
        "# PORT=4870",
        "# MOTE_DATA=data",
        "# MOTE_LOG=info",
        "# MOTE_STOP_MS=10000",
        "# MOTE_MAX_BODY=16777216",
        "# MOTE_NET_TIMEOUT=30000",
    ] {
        assert!(example.contains(&format!("\n{name}\n")), "{name} in\n{example}");
    }
    for name in ["MOTE_TURN", "MOTE_MAX_FILE", "MOTE_ACCOUNTS", "MOTE_COOKIE_DOMAIN", "MOTE_CONTACT", "MOTE_DEV"] {
        assert!(!example.contains(name), "{name} in\n{example}");
    }
    // A program that signs people in has the accounts' settings too; one that keeps nothing has no data folder to name.
    let signs = compile_str("server fn a(): string requires signedIn\n  return \"\"\naction go\n  auth.signIn(\"a\", \"b\")?\n  a()?\nbutton \"go\" press=go\n").ok().unwrap();
    let example = crate::ops::env_example(&signs.env, &signs.server.unwrap().0);
    assert!(example.contains("# MOTE_ACCOUNTS=\n") && example.contains("# MOTE_COOKIE_DOMAIN=\n"), "{example}");
    assert!(!example.contains("The program's own"), "{example}");
    let plain =
        compile_str("server fn a(): string\n  return \"\"\naction go\n  a()?\nbutton \"go\" press=go\n").ok().unwrap();
    let example = crate::ops::env_example(&plain.env, &plain.server.unwrap().0);
    assert!(!example.contains("MOTE_DATA") && !example.contains("MOTE_NET_TIMEOUT"), "{example}");
    // (No open line, no pages to tell that it is going.)
    assert!(!example.contains("MOTE_BYE_MS"), "{example}");
    // The container: a version of Bun (never `latest`), not root, its data in /data, watched through /healthz.
    let docker = crate::ops::dockerfile();
    assert!(
        docker.contains(&format!("\nFROM {}\n", crate::ops::BUN_IMAGE)) && !crate::ops::BUN_IMAGE.contains("latest")
    );
    assert!(crate::ops::BUN_IMAGE.split(':').nth(1).is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())));
    for line in [
        "\nUSER bun\n",
        "\nENV MOTE_DATA=/data PORT=4870\n",
        "\nCMD [\"bun\", \"server/main.js\"]\n",
        "/healthz",
        "\nSTOPSIGNAL SIGTERM\n",
    ] {
        assert!(docker.contains(line), "{line} in\n{docker}");
    }
    assert!(docker.find("USER bun").unwrap() < docker.find("CMD [").unwrap());
    // Which files get a `.gz` beside them: text, and not the small ones; what is written unzips to the file.
    assert!(
        crate::ops::zips("index.html", 5000)
            && crate::ops::zips("assets/a.1a2b3c4d.svg", 2000)
            && crate::ops::zips("sw.js", 1024)
    );
    assert!(
        !crate::ops::zips("index.html", 1023)
            && !crate::ops::zips("icon-512.png", 90000)
            && !crate::ops::zips("font.woff2", 90000)
    );
    let bytes = "a line of the page, again and again\n".repeat(200).into_bytes();
    let zipped = crate::flate::gzip(&bytes, 9);
    assert!(zipped.len() < bytes.len() / 4 && crate::flate::gunzip(&zipped).ok() == Some(bytes));
}

// ---- With the other stages: several apps at one database, calls between back ends, `fns`.

#[test]
fn a_build_lists_the_settings_of_what_the_program_uses_and_no_others() {
    let example = |src: &str| {
        let o = compile_str(src)
            .unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
        crate::ops::env_example(&o.env, &o.server.unwrap().0)
    };
    let page = "action go\n  a()?\nbutton \"go\" press=go\n";
    // A back end that keeps nothing reads the folders' settings only to know what never to serve.
    let plain = example(&format!("server fn a(): string\n  return \"\"\n{page}"));
    for name in ["MOTE_DATA", "MOTE_SQL", "MOTE_BACKUP", "MOTE_PEER_SECRET", "MOTE_ACCOUNTS"] {
        assert!(!plain.contains(name), "{name} in\n{plain}");
    }
    // Models: the database several apps may share, and its snapshots.
    let models = example(&format!(
        "model Note\n  text: string\n  read anyone\nserver fn a(): number\n  return Note.count()?\n{page}"
    ));
    for name in ["# MOTE_DATA=data\n", "# MOTE_SQL=\n", "# MOTE_BACKUP=\n"] {
        assert!(models.contains(name), "{name} in\n{models}");
    }
    assert!(!models.contains("MOTE_PEER_SECRET"), "{models}");
    // (What is only for looking at how `live` lists are kept is read by the back end, and is no setting to list.)
    assert!(!models.contains("MOTE_ROWS"), "{models}");
    // A database of the program's own has snapshots, and no models to share.
    let sql = example(&format!(
        "server fn a(): number\n  let db = sql.open(\"shop\")?\n  return (sql.run(db, \"select 1\")?).length\n{page}"
    ));
    assert!(sql.contains("# MOTE_BACKUP=\n") && !sql.contains("MOTE_SQL"), "{sql}");
    // Calls between back ends: the secret, on either side of one.
    let calls = example(&format!(
        "extern server fn b(n: number): number at env(\"SHOP_URL\")\nserver fn a(): number\n  return b(1)?\n{page}"
    ));
    assert!(calls.contains("# MOTE_PEER_SECRET=\n") && calls.contains("\nSHOP_URL=\n"), "{calls}");
    let called = example(&format!(
        "server fn b(n: number): number requires peer\n  return n\nserver fn a(): string\n  return \"\"\n{page}"
    ));
    assert!(called.contains("# MOTE_PEER_SECRET=\n"), "{called}");
}

#[test]
fn the_blocks_of_every_stage_are_told_apart_in_one_program() {
    // `fns main` (where plain fns run), an `extern server fn`, `server every … once`, `server stop`
    // and `server on failure` in one program: each is what it says, whatever number it is kept under.
    let src = "fns main\nfn twice(n: number): number\n  return n * 2\nmodel Tick\n  by: string\n  read anyone\nextern server fn there(n: number): number at env(\"SHOP_URL\") timeout=5000\nserver fn here(n: number): number requires peer\n  return n\nserver every 60000 once\n  Tick.add({by: \"timer\"})?\nserver stop\n  log.info(\"bye\")\nserver on failure(f)\n  log.error(f.words)\nserver fn a(): number\n  let n = there(1) else err => (err.kind == \"timeout\" ? -1 : 0)\n  return n\nstate n = 0\naction go\n  n = twice(a() else 0)\nbutton \"go\" press=go\ntext `${n}`\n";
    let o =
        compile_str(src).unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
    let (server, calls, _) = o.server.unwrap();
    // What it answers: the fn for other back ends, and the page's. (The call it makes is not one it answers.)
    assert_eq!(calls, ["here", "a"], "{calls:?}");
    assert!(!o.html.contains("\"here\"") && !o.html.contains("\"there\""), "a page knows nothing of either");
    // The timer's block is one back end's, the stop's block is run at the stop, the hearer is told of faults.
    let bg = server.lines().find(|l| l.starts_with("BG(")).unwrap_or_default();
    assert!(
        bg.contains(
            "[],[[\"server every (line 10)\",60000,$every$10_1$once,1]],[[\"server stop (line 12)\",$stop$12_1]]"
        ),
        "{bg}"
    );
    assert!(server.contains("LOGH($onfail$14_1);"), "{server}");
    // The call across has its own limit, and the kinds a failure of it can have.
    assert!(server.contains("PEER(\"there\",ENV(\"SHOP_URL\"),[$n],\"n\",5000,0)"), "{server}");
    for part in ["\"timeout\"", "\"offline\"", "peer:true", "mote_lease"] {
        assert!(server.contains(part), "{part} is not in the back end");
    }
    // The page's fn stays on the page (`fns main`), and no block of the back end is taken for one of the page's.
    assert_eq!(o.placed.0, Vec::<String>::new());
}

/// A call nothing answered fails with one sentence a person can be shown, whatever the browser
/// or a proxy called it; the kind (`offline`) is never the words. (The words of every kind are
/// pinned by the run `real_failure_kinds`.)
#[test]
fn a_call_nothing_answered_says_one_plain_sentence() {
    let (page, server) = ok("model Note\n  text: string\n  read anyone\n  add anyone\nserver fn f(): string\n  return \"\"\naction go\n  f()?\n  Note.add({text: \"a\"})?\nbutton \"go\" press=go\nlive notes: Note[] = Note.find({}) else []\nfor n in notes\n  text n.text\n");
    assert!(page.contains("\"could not reach the server\""), "the sentence is in the page");
    assert!(
        page.contains("\"could not reach the server: it was not sent\""),
        "a kept write that could not be sent says so too"
    );
    // Neither the kind as the words, nor the browser's own message, nor a proxy's status line.
    for no in ["Error(\"offline\")", "words:\"offline\"", "Error(\"offline:"] {
        assert!(!page.contains(no), "{no}");
    }
    // The back end's own words are what they were before failures had kinds.
    for words in ["\"sign in first\"", "\"no such call\"", " could not be done (id "] {
        assert!(server.contains(words), "{words}");
    }
    // How long its pages take to come back after it stops is a setting, a second unless said.
    assert!(server.contains("process.env.MOTE_BYE_MS??1000"), "MOTE_BYE_MS");
    assert!(crate::ops::env_example(&[], &server).contains("\n# MOTE_BYE_MS=1000\n"), "named in .env.example");
}
