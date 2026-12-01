//! The back end's means for outside services: `webhook.check` and `webhook.once`: what is
//! written out, and what is refused.

use crate::build::compile_str;

/// The back end's module.
fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.server.map(|s| s.0).unwrap_or_default(),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// What is said of a source that is refused: each message with its fix.
fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A route with this body.
fn route(body: &str) -> String {
    format!("model Seen\n  id: string key\nserver route POST \"/hook\"(req) requires anyone\n{body}\n  return {{status: 200}}\ntext \"x\"\n")
}

#[test]
fn a_webhook_is_checked_over_its_bytes_and_done_once_in_one_turn() {
    let server = ok(&route(
        "  let e = webhook.check(req, \"stripe\", secret(\"K\"), {tolerance: 60})?\n  webhook.once(`${e.id}`)\n    Seen.add({id: `${e.id}`})?",
    ));
    assert!(server.contains("await WHC($req,\"stripe\","), "{server}");
    assert!(server.contains("{\"tolerance\":60}"), "{server}");
    // (The id and the block's writes are one turn: an `atomic` block, the id asked first.)
    assert!(server.contains("await MDB(") && server.contains("await WHO("), "{server}");
    assert!(
        server.find("await WHO(").unwrap()
            < server.find("Seen").map(|_| server.rfind("\"Seen\",\"add\"").unwrap_or(usize::MAX)).unwrap(),
        "{server}"
    );
    assert!(server.contains("hookOnce") || server.contains("WHO="), "the part is there");
    // A record stands in for a request (a test; a webhook read from a queue).
    ok(&route("  let e = webhook.check({body: \"{}\", headers: {\"x-hub-signature-256\": \"sha256=00\"}}, \"github\", \"k\")?"));
    // A scheme of the program's own.
    ok(&route("  let e = webhook.check(req, {hmac: \"sha512\", over: [\"timestamp\", \".\", \"body\"], encoding: \"base64\", header: \"x-sig\", timestamp: \"x-ts\"}, secret(\"K\"))?"));
    // `webhook.once(id)` alone is whether the id is new.
    ok(&route("  let fresh = webhook.once(\"a\")?\n  log(fresh ? 1 : 0)"));
}

#[test]
fn a_scheme_that_is_not_one_and_a_page_that_asks_are_refused() {
    let no = said(&route("  let e = webhook.check(req, \"strpe\", secret(\"K\"))?"));
    assert!(no.contains("H316]: `webhook.check` has no scheme \"strpe\"") && no.contains("stripe"), "{no}");
    let no = said(&route("  let e = webhook.check(req, \"acme\", secret(\"K\"))?"));
    assert!(no.contains("H316]") && no.contains("standard, svix"), "{no}");
    let no = said(&route("  let e = webhook.check(req, {hmac: \"md5\", over: [\"body\"], header: \"x-sig\"}, \"k\")?"));
    assert!(no.contains("H317]: `hmac` in a scheme of your own is \"sha256\""), "{no}");
    let no = said(&route("  let e = webhook.check(req, {hmac: \"sha256\", over: [\"body\"]}, \"k\")?"));
    assert!(no.contains("H317]: a scheme of your own says which header the signature is in"), "{no}");
    let no = said(&route("  let e = webhook.check(req, {hmac: \"sha256\", body: 1, header: \"x\"}, \"k\")?"));
    assert!(no.contains("H317]: a scheme of your own has no field `body`"), "{no}");
    let no = said(&route("  let e = webhook.check(req, \"stripe\")?"));
    assert!(no.contains("H064]: `webhook.check` takes the request, a scheme and the secret"), "{no}");
    let no = said(&route("  let e = webhook.check(req, \"stripe\", \"k\", {tolerence: 5})?"));
    assert!(no.contains("has no field `tolerence`"), "{no}");
    let no = said(&route("  let e = webhook.check(5, \"stripe\", \"k\")?"));
    assert!(no.contains("H064]: `webhook.check` takes the route's request"), "{no}");
    let no = said(&route("  webhook.once()\n    log(1)"));
    assert!(no.contains("H064]: `webhook.once` takes the event's id"), "{no}");
    let no = said(&route("  let x = webhook.nope()?"));
    assert!(no.contains("H063]: webhook has no `nope`"), "{no}");
    // A page is sent no webhook and holds no secret.
    let no = said("action go\n  let e = webhook.check({body: \"\", headers: {}}, \"stripe\", \"k\") else none\nbutton \"go\" press=go\n");
    assert!(no.contains("H092]: `webhook.check` is the back end's"), "{no}");
}

#[test]
fn a_value_is_checked_against_a_shape_on_either_side_and_a_schema_is_written_out() {
    let shapes = "shape Amount\n  value: number\n  currency: string\nshape Event\n  id: string\n  amount: Amount\n  note: string?\n";
    let src = format!("{shapes}server fn f(raw: string): number\n  let e = check(JSON.parse(raw), Event)?\n  return e.amount.value\naction go\n  let a = check(JSON.parse(\"[]\"), [Amount]) else []\n  log(a.length, f(\"x\") else 0)\nbutton \"go\" press=go\n");
    let out =
        compile_str(&src).unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
    let server = out.server.map(|s| s.0).unwrap_or_default();
    assert!(server.contains("CHKV(JSON.parse($raw),{\"shape\":\"Event\"},{\"Event\":{\"record\":{\"id\":\"string\",\"amount\":{\"shape\":\"Amount\"},\"note\":{\"optional\":\"string\"}}},\"Amount\":{\"record\":{\"value\":\"number\",\"currency\":\"string\"}}})"), "{server}");
    assert!(out.html.contains("CHKV(JSON.parse(\"[]\"),{\"list\":{\"shape\":\"Amount\"}},"), "the page has it too");
    // What it gives is typed: a field the shape has not is refused when compiled.
    let no = said(&format!(
        "{shapes}server fn f(raw: string): number\n  return check(JSON.parse(raw), Event)?.amount.cost\ntext \"x\"\n"
    ));
    assert!(no.contains("H063]"), "{no}");
    // schema(Shape): written out whole (a shape inside where it stands), nothing run.
    let server = ok(&format!("{shapes}server fn s(): json\n  return schema(Event, {{strict: true}})\ntext \"x\"\n"))
        .replace(' ', "");
    assert!(server.contains("\"properties\":{\"id\":{\"type\":\"string\"},\"amount\":{\"type\":\"object\",\"properties\":{\"value\":{\"type\":\"number\"},\"currency\":{\"type\":\"string\"}},\"required\":[\"value\",\"currency\"],\"additionalProperties\":false},\"note\":{\"anyOf\":[{\"type\":\"string\"},{\"type\":\"null\"}]}},\"required\":[\"id\",\"amount\",\"note\"],\"additionalProperties\":false"), "{server}");
    // A program's own `check` is its own.
    ok("fn check(a: number, b: number): number = a + b\nserver fn f(): number\n  return check(1, 2)\ntext \"x\"\n");
}

#[test]
fn a_check_of_what_is_not_a_shape_is_refused() {
    let fnb =
        |b: &str| said(&format!("shape A\n  x: number\nserver fn f(raw: json): json\n{b}\n  return 1\ntext \"x\"\n"));
    assert!(
        fnb("  let a = check(raw, Nope)?").contains("H073]: unknown type `Nope`"),
        "{}",
        fnb("  let a = check(raw, Nope)?")
    );
    assert!(fnb("  let a = check(raw, \"A\")?").contains("H318]: `check` takes a shape's name"));
    assert!(fnb("  let a = check(raw)?").contains("H318]: `check` takes a value and a shape"));
    assert!(fnb("  let a = check(raw, A, {extra: \"ignore\"})?")
        .contains("H318]: `extra` is \"keep\", \"drop\" or \"refuse\""));
    assert!(fnb("  let a = check(raw, A, {strict: true})?").contains("has no field `strict`"));
    assert!(fnb("  let a = schema()").contains("H318]: `schema` takes a shape"));
    // It can fail, so it is settled.
    assert!(fnb("  let a = check(raw, A)").contains("H081]"));
}

#[test]
fn a_names_records_are_asked_by_kind_and_typed() {
    let server = ok("server fn mx(host: string): string\n  let r = net.lookup(host, \"MX\", {timeout: 2000, servers: [\"1.1.1.1\"]})?\n  return r[0].exchange\ntext \"x\"\n");
    assert!(server.contains("await NRC($host,\"MX\",{\"timeout\":2000,\"servers\":[\"1.1.1.1\"]})"), "{server}");
    // (One argument is the addresses, as it was.)
    assert!(ok("server fn a(host: string): string\n  let r = net.lookup(host)?\n  return r[0]\ntext \"x\"\n")
        .contains("await NLK($host)"));
    let no = said(
        "server fn t(host: string): number\n  let r = net.lookup(host, \"TXT\")?\n  return r[0].priority\ntext \"x\"\n",
    );
    assert!(no.contains("H063]"), "a TXT record is a text: {no}");
    let no = said("server fn t(host: string): number\n  return net.lookup(host, \"mx\")?.length\ntext \"x\"\n");
    assert!(no.contains("H319]: `net.lookup` has no kind of record \"mx\"") && no.contains("write \"MX\""), "{no}");
    let no = said("server fn t(host: string): number\n  return net.lookup(host, \"SPF\")?.length\ntext \"x\"\n");
    assert!(no.contains("H319]") && no.contains("CAA"), "{no}");
    let no =
        said("server fn t(host: string): number\n  return net.lookup(host, \"MX\", {wait: 1})?.length\ntext \"x\"\n");
    assert!(no.contains("has no field `wait`"), "{no}");
}

#[test]
fn a_form_at_a_route_is_its_fields_and_its_files() {
    let server = ok(&route("  let f = req.form({file: 1000000, files: 4})?\n  for one in f.files\n    log(one.field, one.name, one.type, one.data.length)\n  log(f.fields.title)"));
    assert!(server.contains("await $req.form({\"file\":1000000,\"files\":4})"), "{server}");
    assert!(server.contains("routeForm") || server.contains("rtf("), "the runtime reads it");
    ok(&route("  let f = req.form()?\n  log(f.files.length)"));
    let no = said(&route("  let f = req.form({most: 5})?"));
    assert!(no.contains("has no field `most`"), "{no}");
    let no = said(&route("  let f = req.form()?\n  log(f.files[0].size)"));
    assert!(no.contains("H063]"), "a file is {{field, name, type, data}}: {no}");
    let no = said(&route("  let f = req.form({}, 2)?"));
    assert!(no.contains("H064]: a request's `form` takes its options, or nothing"), "{no}");
    let no = said(&route("  let f = req.form()"));
    assert!(no.contains("H081]"), "it can fail: {no}");
}

#[test]
fn an_answer_goes_to_a_file_and_a_file_is_a_body_on_the_back_end_alone() {
    let server = ok("server fn get(url: string): number\n  let a = net.send(\"GET\", url, {to: {path: \"in/a.bin\", resume: true}})?\n  return a.written + a.size\ntext \"x\"\n");
    assert!(
        server.contains("NSS($url,")
            || server.contains("NSS(\"GET\",$url,{\"to\":{\"path\":\"in/a.bin\",\"resume\":true}})"),
        "{server}"
    );
    assert!(server.contains("NSF=") || server.contains("netToFile"), "the part that writes it is there");
    let server = ok("server fn put(url: string, at: number): number\n  let a = net.send(\"PUT\", url, {body: {file: \"in/a.bin\", from: at, length: 5000000}})?\n  return a.status\ntext \"x\"\n");
    assert!(server.contains("body\":NFB({\"file\":\"in/a.bin\",\"from\":$at,\"length\":5000000})"), "{server}");
    // A record with more than a file's fields is JSON, as always.
    let server = ok("server fn post(url: string): number\n  let a = net.send(\"POST\", url, {body: {file: \"a\", name: \"b\"}})?\n  return a.status\ntext \"x\"\n");
    assert!(!server.contains("NFB("), "{server}");
    // So is one whose `file` is written as a record: no path is one (an upload's `{file: {display_name}}`).
    let server = ok("server fn post(url: string, name: string): number\n  let a = net.send(\"POST\", url, {body: {file: {display_name: name}}})?\n  return a.status\ntext \"x\"\n");
    assert!(!server.contains("NFB("), "{server}");
    let no = said("server fn put(url: string): number\n  let a = net.send(\"PUT\", url, {body: {file: 3}})?\n  return a.status\ntext \"x\"\n");
    assert!(no.contains("H067]") || no.contains("`file`"), "{no}");
    let no = said("server fn get(url: string): number\n  let a = net.send(\"GET\", url, {to: {file: \"a\"}})?\n  return a.status\ntext \"x\"\n");
    assert!(no.contains("has no field `file`"), "{no}");
    // A page writes no file of the machine's, and sends none from it.
    let no = said("action go\n  let a = net.send(\"GET\", \"https://x.test/\", {to: {path: \"a\"}}) else none\nbutton \"go\" press=go\n");
    assert!(no.contains("H320]: `to` is the back end's"), "{no}");
    // A page sends a private file, or one picked unread, from the disk as it is read (NFP); not a folder's.
    let no = said("action go\n  let a = net.send(\"PUT\", \"https://x.test/\", {body: {file: \"a\", folder: none}}) else none\nbutton \"go\" press=go\n");
    assert!(no.contains("H320]: `folder` is the back end's"), "{no}");
    // A stream has no `to`.
    let no = said("server fn s(url: string): number\n  let a = net.stream(\"GET\", url, {to: {path: \"a\"}})?\n  return a.status\ntext \"x\"\n");
    assert!(no.contains("has no field `to`"), "{no}");
}

#[test]
fn a_lock_is_a_block_and_a_host_is_paced_and_guarded() {
    let server = ok("server fn go(): number\n  lock(\"export\", {for: 5000})\n    return 1\n  return 0\ntext \"x\"\n");
    assert!(
        server.contains("=(await LCK(\"export\",{\"for\":5000}));try{") && server.contains("finally{await LCKG("),
        "{server}"
    );
    assert!(server.contains("async function $go"), "it waits: {server}");
    let server = ok("server start\n  net.pace(\"api.github.com\", {per: 1000, max: 10})\n  net.breaker(\"*\", {after: 3})\nserver fn h(): number\n  let hs = net.health()?\n  return hs.length\ntext \"x\"\n");
    assert!(
        server.contains("NPA(\"api.github.com\",{\"per\":1000,\"max\":10})")
            && server.contains("NBK(\"*\",{\"after\":3})"),
        "{server}"
    );
    assert!(server.contains("await NHL()"), "{server}");
    let no = said("server fn go(): number\n  lock(\"a\", {ms: 5})\n    return 1\n  return 0\ntext \"x\"\n");
    assert!(no.contains("has no field `ms`"), "{no}");
    let no = said("server fn go(): number\n  lock(5)\n    return 1\n  return 0\ntext \"x\"\n");
    assert!(no.contains("H067]") || no.contains("the name of the lock"), "{no}");
    let no = said("action go\n  lock(\"a\")\n    log(1)\nbutton \"go\" press=go\n");
    assert!(no.contains("H321]: `lock` is the back end's"), "{no}");
    let no = said("server start\n  net.pace(\"https://api.github.com/\", {per: 1000, max: 10})\ntext \"x\"\n");
    assert!(no.contains("H321]: `net.pace` takes a host's name"), "{no}");
    let no = said("server start\n  net.pace(\"api.github.com\", {per: 1000})\ntext \"x\"\n");
    assert!(no.contains("H06") && no.contains("max"), "{no}");
    let no = said("server start\n  net.breaker(\"api.github.com\")\ntext \"x\"\n");
    assert!(no.contains("H321]: `net.breaker` takes a host, and {after, rest}"), "{no}");
    let no = said("action go\n  net.pace(\"a.test\", {per: 1, max: 1})\nbutton \"go\" press=go\n");
    assert!(no.contains("H092]: `net.pace` is the back end's"), "{no}");
}

#[test]
fn a_derive_written_out_whole_is_the_back_ends_too() {
    let out = crate::build::compile_str("derive most = 50\nderive kinds = [\"a\", \"b\"]\nstate n = 1\nserver fn page(at: number): number\n  return at * most + kinds.length\ntext `${n} ${most}`\n").unwrap();
    let server = out.server.unwrap().0;
    assert!(server.contains("const $most={v:50};") && server.contains("$most.v"), "{server}");
    // (One that reads the page is still the page's.)
    let no = crate::build::compile_str(
        "state n = 1\nderive twice = n * 2\nserver fn page(at: number): number\n  return at * twice\ntext `${twice}`\n",
    )
    .err()
    .unwrap_or_default();
    assert!(no.iter().any(|d| d.id == "H090"), "{:?}", no.iter().map(|d| d.id).collect::<Vec<_>>());
}

#[test]
fn assume_is_assignments_in_an_action_of_the_page() {
    let ids = |src: &str| -> Vec<&'static str> {
        crate::build::compile_str(src).err().unwrap_or_default().iter().map(|d| d.id).collect()
    };
    let head = "state n = 0\nserver fn up(by: number): number\n  return by\n";
    assert!(ids(&format!("{head}action go\n  assume\n    n += 1\n  up(1)?\nbutton \"go\" press=go\ntext `${{n}}`\n"))
        .is_empty());
    // (What is not an assignment could not be taken back.)
    assert_eq!(
        ids(&format!(
            "{head}action go\n  assume\n    n += 1\n    log(\"x\")\n  up(1)?\nbutton \"go\" press=go\ntext `${{n}}`\n"
        )),
        ["H326"]
    );
    // (The back end has no page to take anything back on.)
    assert!(ids(&format!("{head}server fn twice(by: number): number\n  let m = 0\n  assume\n    m = by\n  return m\naction go\n  n = twice(1)?\nbutton \"go\" press=go\ntext `${{n}}`\n")).contains(&"H326"));
    let out = crate::build::compile_str(&format!(
        "{head}action go\n  assume\n    n += 1\n  up(1)?\nbutton \"go\" press=go\ntext `${{n}}`\n"
    ))
    .ok()
    .unwrap();
    assert!(out.html.contains("catch(x$){ASU(U$);throw x$}finally{ASD(U$)}"), "{}", out.html);
}

#[test]
fn a_page_with_controls_carries_mote_unrun_and_one_without_has_none() {
    let dir = std::env::temp_dir().join(format!("mote-agent-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let built = |src: &str| -> String {
        let file = dir.join("app.mote");
        std::fs::write(&file, src).unwrap();
        crate::build::compile(&file, crate::build::Mode::Single).ok().unwrap().html
    };
    // (Made only when something asks for it: the page's own timers and requests are untouched until then.)
    let html = built("state n = 0\nbutton \"up\" press={n += 1}\ntext `${n}`\n");
    assert!(html.contains("self.mote||(self.mote=p(()=>self.mote),self.MOTE_AGENT&&l())"), "{}", html.len());
    assert!(html.contains("d||(d=1,(()=>{") && html.contains("self.mote={help:"));
    assert!(
        !built("app \"X\" agents=off\nstate n = 0\nbutton \"up\" press={n += 1}\ntext `${n}`\n").contains("self.mote")
    );
    assert!(!built("text \"hello\"\n").contains("self.mote"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_data_file_is_read_as_the_program_is_built() {
    let dir = std::env::temp_dir().join(format!("mote-data-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let built = |json: Option<&str>, src: &str| {
        let _ = std::fs::remove_file(dir.join("styles.json"));
        if let Some(j) = json {
            std::fs::write(dir.join("styles.json"), j).unwrap();
        }
        let file = dir.join("app.mote");
        std::fs::write(&file, src).unwrap();
        crate::build::compile(&file, crate::build::Mode::Single)
    };
    let ids = |r: Result<crate::build::Output, Vec<crate::diag::Diag>>| -> Vec<&'static str> {
        r.err().unwrap_or_default().iter().map(|d| d.id).collect()
    };
    let shape = "shape Style\n  id: string\n  price: number\n  sale: number?\n";
    let page = "for s in styles key=s.id\n  text `${s.id} ${s.price}`\n";
    let good = r#"[{"id": "a", "price": -2.5, "sale": null}, {"id": "b", "price": 3, "sale": 0.2}]"#;
    // Typed: written out in the page, and the back end's too.
    let src = format!("{shape}data styles: Style[] from \"./styles.json\"\nstate q = \"\"\nserver fn first(): string\n  return styles[0].id\naction ask\n  q = first()?\nbutton \"ask\" press=ask\n{page}text q\n");
    let out = built(Some(good), &src).ok().unwrap();
    assert!(out.html.contains("2.5") && out.html.contains("0.2"), "the page has the rows");
    assert!(out.server.unwrap().0.contains("const $styles={v:["));
    // Untyped: what the file holds.
    assert!(ids(built(Some(good), &format!("data styles from \"./styles.json\"\n{page}"))).is_empty());
    // A row that does not fit the type said, a file that is not there, one that is not JSON.
    let wrong = r#"[{"id": "a", "price": "dear", "sale": null}]"#;
    assert!(!ids(built(Some(wrong), &format!("{shape}data styles: Style[] from \"./styles.json\"\n{page}"))).is_empty());
    assert_eq!(ids(built(None, &format!("{shape}data styles: Style[] from \"./styles.json\"\n{page}"))), ["H333"]);
    assert!(ids(built(Some("[{\"id\": }"), &format!("data styles from \"./styles.json\"\n{page}"))).contains(&"H334"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn render_ahead_is_an_app_word() {
    // `render=ahead`: the page's drawing takes the place of the one the back end sent, and the
    // program has a back end to send it even with no `server fn`.
    let page = "state n = 0\nbutton \"x\" press={n += 1}\ntext `${n}`\n";
    let o = crate::build::compile_str_built(&format!("app \"A\" render=ahead\n{page}")).ok().expect("it builds");
    assert!(o.html.contains("AHT(f);") && !o.html.contains("document.body.append(f);"), "{}", o.html);
    let server = o.server.as_ref().expect("a back end").0.clone();
    assert!(server.contains("node:vm") && server.contains("mote-ahead-calls"), "the back end draws");
    // Unsaid, or `render=page`, nothing of it is in either; nor in a page that is one file.
    for app in ["app \"A\"\n", "app \"A\" render=page\n", "app \"A\" render=ahead\n"] {
        let o = compile_str(&format!("{app}{page}")).ok().expect("it builds");
        assert!(o.html.contains("document.body.append(f);") && !o.html.contains("mote-ahead"), "{}", o.html);
        assert!(o.server.is_none());
    }
    assert!(said(&format!("app \"A\" render=later\n{page}")).contains("H335"));
}

#[test]
fn a_test_of_the_page_has_a_browser() {
    // `test "…" page`: `page.…` is asked of the test's browser, the listener is handed to the
    // harness, and the module says so first (`mote test` then builds the page beside it).
    let app = "server fn up(s: string): string\n  return s.toUpperCase()\n\nstate n = 0\nbutton \"Add\" press={n += 1}\ntext `${n}`\n";
    let paged = format!("{app}\ntest \"it counts\" page\n  as \"a@b.c\"\n  page.press(\"Add\")\n  expect page.has(\"1\")\n  expect up(\"a\") == \"A\"\n");
    let server = crate::build::compile_str_test(&paged).ok().expect("it builds").server.expect("a back end").0;
    assert!(server.contains(crate::c3::PAGE_MARK), "the mark");
    assert!(server.contains("TPG(") && server.contains("\"press\",[\"Add\"]"), "the browser is asked");
    assert!(server.contains("()=>SRV("), "the listener is the harness's to begin");
    // A plain test's module has none of it, and `page` in one is refused.
    let plain = format!("{app}\ntest \"it shouts\"\n  expect up(\"a\") == \"A\"\n");
    let server = crate::build::compile_str_test(&plain).ok().expect("it builds").server.expect("a back end").0;
    assert!(!server.contains(crate::c3::PAGE_MARK) && !server.contains("()=>SRV("));
    assert!(said(&format!("{app}\ntest \"no browser\"\n  page.press(\"Add\")\n")).contains("H336"));
    // What `page` has is checked: its names, and what each takes.
    assert!(said(&format!("{app}\ntest \"t\" page\n  page.click(\"Add\")\n")).contains("H063"));
    assert!(said(&format!("{app}\ntest \"t\" page\n  page.see(3)\n")).contains("H0"));
    assert!(said(&format!("{app}\ntest \"t\" page\n  page.type(\"x\")\n")).contains("H064"));
    // A program's own `page` is the program's.
    let own = format!("{app}\ntest \"t\"\n  let page = {{press: 1}}\n  expect page.press == 1\n");
    assert!(crate::build::compile_str_test(&own).is_ok());
    // And a build that is not `mote test` has no test in it.
    let built = compile_str(&paged).ok().expect("it builds");
    assert!(!built.server.expect("a back end").0.contains("TPG("));
}

#[test]
fn pages_are_written_drawn_only_where_the_program_has_no_back_end_of_its_own() {
    // `render=ahead` with nothing but files to ask: `/` and each route written out are drawn at
    // build. With a back end of its own the pages are that back end's to draw, for each asker.
    let page = "column\n  route \"/\"\n    text \"Home\"\n  route \"/about\"\n    text \"About\"\n  route \"/item/:id\"\n    text id\n  route \"*\"\n    text \"None\"\n";
    let o = crate::build::compile_str_built(&format!("app \"A\" routes=paths render=ahead\n{page}"))
        .ok()
        .expect("it builds");
    assert_eq!(o.drawn, vec!["/".to_string(), "/about".to_string()]);
    let o = crate::build::compile_str_built(&format!(
        "app \"A\" routes=paths render=ahead\nserver fn n(): number = 1\n{page}"
    ))
    .ok()
    .expect("it builds");
    assert!(o.drawn.is_empty());
    let o = crate::build::compile_str_built(&format!("app \"A\" routes=paths\n{page}")).ok().expect("it builds");
    assert!(o.drawn.is_empty());
}
