//! The back end's tools: `proc`, `fs.folder`, `server start` / `server every` /
//! `detach`, `net.send` and `net.stream`: what is typed, written out, and refused in a page.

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
    format!("server fn f(dir: string): string\n{body}\n  return \"\"\naction go\n  log(f(\"x\")?)\nbutton \"go\" press=go\n")
}

#[test]
fn a_program_is_run_from_a_list_and_its_end_is_a_record() {
    let (page, server) = ok(&back(
        "  let r = proc.run([\"git\", \"status\"], {cwd: dir, env: {A: \"1\"}, input: \"in\", timeout: 500, max: 100})?\n  log(r.code + 1, r.out.length, r.err.trim(), r.cut ? 1 : 0)",
    ));
    assert!(server.contains("(await PRR([\"git\",\"status\"],{\"cwd\":$dir,"), "{server}");
    assert!(server.contains("PRR=async") && !page.contains("PRR"), "the part is the back end's alone");
    // A line of text is not a command; nor is a field the result has not, or an option there is not.
    let no = said(&back("  let r = proc.run(\"git status\")?"));
    assert!(
        no.contains("H064]: `proc.run` takes a command as a list") && no.contains("[\"sh\", \"-c\", line]"),
        "{no}"
    );
    assert!(said(&back("  let r = proc.run([\"ls\"])?\n  log(r.status)")).contains("H063]"));
    assert!(said(&back("  let r = proc.run([\"ls\"], {shell: true})?")).contains("has no field `shell`"));
    assert!(said(&back("  let r = proc.run([\"ls\"], {timeout: \"1s\"})?")).contains("H067]"));
    assert!(said(&back("  let r = proc.run([\"ls\", 2])?")).contains("H067]"));
    assert!(said(&back("  proc.run([\"ls\"])")).contains("H081]"), "it can fail");
    assert!(said(&back("  proc.spawn([\"ls\"])?")).contains("proc has run, start"));
}

#[test]
fn a_started_program_is_a_handle_whose_calls_wait() {
    let (_, server) = ok(&back(
        "  let run = proc.start([\"make\"], {cwd: dir})?\n  while true\n    let line = run.line()\n    if line == none\n      break\n    log(line.length)\n  run.stop()\n  let done = run.done()?\n  log(done.code, run.pid)",
    ));
    assert!(server.contains("let $run=(await PRS([\"make\"],{\"cwd\":$dir}));"), "{server}");
    assert!(server.contains("let $line=(await $run.line());"), "{server}");
    assert!(server.contains("$run.stop();let $done=(await $run.done());"), "{server}");
    // The handle has a type with a name, which a fn can take; a fn that asks it something waits, and so do its callers.
    let (_, server) = ok("fn last(run: child): string\n  let done = run.done()?\n  return done.out\nserver fn f(): string\n  let run = proc.start([\"ls\"])?\n  return last(run)?\naction go\n  log(f()?)\nbutton \"go\" press=go\n");
    assert!(server.contains("async function $last($run){let $done=(await $run.done());"), "{server}");
    assert!(server.contains("return (await $last.call(this,$run));"), "{server}");
    assert!(
        said(&back("  let run = proc.start([\"ls\"])?\n  run.kill()")).contains("a child has pid, line, stop, done")
    );
    assert!(said(&back("  let run = proc.start([\"ls\"])?\n  run.line(3)")).contains("H064]"));
    assert!(said(&back("  let run = proc.start([\"ls\"])?\n  run.done()")).contains("H081]"));
}

#[test]
fn a_folder_is_a_handle_and_the_data_folder_has_the_same_calls() {
    let (_, server) = ok(&back(
        "  let repo = fs.folder(dir)?\n  repo.write(\"a/b.txt\", \"one\")?\n  repo.append(\"a/b.txt\", \"two\")?\n  let t = repo.text(\"a/b.txt\")?\n  let b = repo.bytes(\"a/b.txt\")?\n  let i = repo.info(\"a\")?\n  repo.mkdir(\"c\")?\n  repo.move(\"a/b.txt\", \"c/b.txt\")?\n  let names = repo.list(\"c\")?\n  let all = repo.entries()?\n  repo.del(\"c\")?\n  let there = repo.exists(\"c\")?\n  log(t.length, b.length, i.size, i.changed, i.folder, names.join(\",\"), all.map(e => e.name + (e.folder ? \"/\" : \"\")), there ? 1 : 0, repo.path.length)",
    ));
    for call in [
        "let $repo=(await FSF($dir));",
        "(await $repo.write(\"a/b.txt\",\"one\"));",
        "(await $repo.append(\"a/b.txt\",\"two\"));",
        "let $t=(await $repo.text(\"a/b.txt\"));",
        "let $b=(await $repo.bytes(\"a/b.txt\"));",
        "(await $repo.move(\"a/b.txt\",\"c/b.txt\"));",
        "let $all=(await $repo.entries());",
        "let $there=(await $repo.exists(\"c\"));",
        "$repo.path.length",
    ] {
        assert!(server.contains(call), "{call}\n{server}");
    }
    let (_, server) = ok(&back(
        "  fs.append(\"log.txt\", \"line\")?\n  fs.mkdir(\"kept\")?\n  fs.move(\"log.txt\", \"kept/log.txt\")?\n  let i = fs.info(\"kept/log.txt\")?\n  let all = fs.entries(\"kept\")?\n  let there = fs.exists(\"kept\")?\n  log(i.size, all.length, there ? 1 : 0)",
    ));
    for call in
        ["FSA(\"log.txt\",\"line\")", "FSN(\"kept\")", "FSM(\"log.txt\",\"kept/log.txt\")", "FSI(", "FSX(", "FSE("]
    {
        assert!(server.contains(call), "{call}\n{server}");
    }
    // A fn takes one by its type's name.
    let (_, server) = ok("fn readme(repo: folder): string = repo.text(\"README.md\") else \"\"\nserver fn f(dir: string): string\n  let repo = fs.folder(dir)?\n  return readme(repo)\naction go\n  log(f(\"x\")?)\nbutton \"go\" press=go\n");
    assert!(server.contains("return (await $repo.text(\"README.md\"))"), "{server}");
    let no = said(&back("  let repo = fs.folder(dir)?\n  repo.read(\"x\")?"));
    assert!(no.contains("H063]: a folder has no `read`") && no.contains("a folder has path, text, bytes"), "{no}");
    assert!(said(&back("  let repo = fs.folder(dir)?\n  repo.text(3)?")).contains("H067]"));
    assert!(said(&back("  let repo = fs.folder(dir)?\n  repo.move(\"a\")?")).contains("H064]"));
    assert!(said(&back("  let repo = fs.folder(dir)?\n  repo.text(\"a\")")).contains("H081]"));
    assert!(said(&back("  let repo = fs.folder(dir)?\n  log(repo.root)")).contains("H063]"));
    assert!(said(&back("  let repo: folder = {path: dir}")).contains("H067]"), "a record is not a folder");
    assert!(said(&back("  fs.chmod(\"x\")?")).contains("append, exists, info, entries, move, mkdir, open, writer"));
    // A handle is the back end's own: it does not cross to the page.
    let no = said("server fn open(repo: folder): string\n  return repo.path\ntext \"x\"\n");
    assert!(no.contains("H093]: a `folder` stays on the back end: a `server fn` cannot take one (`repo`)"), "{no}");
    let no = said("server fn begin(): child\n  return proc.start([\"ls\"])?\ntext \"x\"\n");
    assert!(no.contains("H093]: a `child` stays on the back end: a `server fn` cannot return one"), "{no}");
}

#[test]
fn the_back_ends_own_work_starts_and_repeats() {
    let src = "model Job\n  name: string\n  state: string = \"running\"\nfn work(id: string)\n  Job.set(id, {state: \"done\"})?\n  emit(\"done\", id)\nserver start\n  for job in Job.find({state: \"running\"})?\n    detach work(job.id)\nserver every 60 * 1000\n  log(Job.count({})?)\nserver fn begin(name: string): string\n  let job = Job.add({name})?\n  atomic\n    detach work(job.id)\n  return job.id\naction go\n  log(begin(\"x\")?)\nbutton \"go\" press=go\n";
    let (page, server) = ok(src);
    assert!(
        server.contains(
            "BG([[\"server start (line 7)\",$start$7_1]],[[\"server every (line 10)\",(60*1000),$every$10_1]],[]);"
        ),
        "{server}"
    );
    assert!(
        server.contains("async function $start$7_1(){") && server.contains("async function $every$10_1(){"),
        "{server}"
    );
    // `detach` begins the call and does not wait for it; inside `atomic` it is handed no turn.
    assert!(server.contains("DET(\"work\",async()=>(await $work.call(this,$job.id)));"), "{server}");
    assert!(!server.contains("await DET") && server.contains("let DET=") && server.contains("let BG="), "{server}");
    assert!(!page.contains("$start$") && !page.contains("$work"), "none of it is in the page");
    // What is refused.
    assert!(said("server every \"soon\"\n  log(1)\ntext \"x\"\n").contains("H067]: how often a `server every` runs"));
    let no = said("model Job\n  name: string\nserver fn f(): string\n  detach Job.add({name: \"x\"})\n  return \"\"\ntext \"x\"\n");
    assert!(no.contains("H064]: `detach` takes a call of a fn"), "{no}");
    // `server start` alone makes a back end; `start` and `every` are still names a page may use.
    let (_, server) = ok("server start\n  log(\"up\")\ntext \"x\"\n");
    assert!(server.contains("BG([[\"server start (line 1)\",$start$1_1]],[],[]);"), "{server}");
    ok("state start = 1\nstate detach = 2\ntext `${start + detach}`\nevery 1000\n  start += 1\n");
}

#[test]
fn net_sends_anything_and_streams_on_both_sides() {
    let body = "  let a = net.send(\"POST\", \"https://api.example/v1\", {headers: {authorization: dir}, body: {n: 1}, timeout: 30000})?\n  log(a.status + 1, a.ok ? 1 : 0, a.headers[\"retry-after\"], a.text.length, a.json.id, a.bytes.length)\n  let s = net.stream(\"POST\", \"https://api.example/v1\", {body: \"x\"})?\n  log(s.status, s.ok, s.headers)\n  while true\n    let e = s.event()?\n    if e == none\n      break\n    log(e.event, e.data.length, e.id)\n  let piece = s.chunk()?\n  let rest = s.rest()?\n  s.stop()\n  log(piece?.length ?? 0, rest.length)";
    let (_, server) = ok(&back(body));
    for call in [
        "let $a=(await NSS(\"POST\",\"https://api.example/v1\",{\"headers\":{\"authorization\":$dir},\"body\":{\"n\":1},\"timeout\":30000}));",
        "let $s=(await NTS(\"POST\",\"https://api.example/v1\",{\"body\":\"x\"}));",
        "let $e=(await $s.event());",
        "let $piece=(await $s.chunk());",
        "let $rest=(await $s.rest());$s.stop();",
    ] {
        assert!(server.contains(call), "{call}\n{server}");
    }
    // The same in a page's action.
    let (page, _) = ok("state heard = \"\"\naction listen\n  let s = net.stream(\"GET\", \"/events\")?\n  while true\n    let e = s.event()?\n    if e == none\n      break\n    heard = e.data\n  let a = net.send(\"GET\", \"/x\")?\n  heard = `${a.status}`\nbutton \"listen\" press=listen\ntext heard\n");
    assert!(
        page.contains("(await NST(\"GET\",\"/events\",void 0))") && page.contains("let $e=(await $s.event());"),
        "{page}"
    );
    assert!(page.contains("(await NSD(\"GET\",\"/x\",void 0))"), "{page}");
    assert!(said(&back("  let a = net.send(\"GET\")?")).contains("H064]: `net.send` takes a method, an address"));
    assert!(said(&back("  let a = net.send(\"GET\", \"/x\", {tries: 3})?")).contains("has no field `tries`"));
    assert!(said(&back("  let a = net.send(\"GET\", \"/x\")?\n  log(a.body)")).contains("H063]"));
    assert!(said(&back("  let s = net.stream(\"GET\", \"/x\", {bytes: true})?")).contains("has no field `bytes`"));
    assert!(said(&back("  let s = net.stream(\"GET\", \"/x\")?\n  s.next()?"))
        .contains("a stream has status, ok, url, headers, chunk, chunkBytes, event, rest, stop"));
    assert!(said(&back("  net.patch(\"/x\")?")).contains("net has get, text, bytes, post, put, del, send, stream"));
}

#[test]
fn a_page_is_refused_what_only_the_back_end_can_do() {
    let page = |body: &str| said(&format!("state s = \"\"\naction go\n{body}\nbutton \"go\" press=go\ntext s\n"));
    let no = page("  let r = proc.run([\"ls\"])?\n  s = r.out");
    assert!(no.contains("H092]: `proc` is the back end's") && no.contains("call it in a `server fn`"), "{no}");
    assert!(page("  let run = proc.start([\"ls\"])?").contains("H092]: `proc` is the back end's"));
    assert!(page("  let repo = fs.folder(\"/etc\")?\n  s = repo.text(\"hosts\")?")
        .contains("H092]: `fs.folder` is the back end's"));
    // (The private files' own calls are the page's too now: runtime/page/storage.mote.)
    for call in [
        "fs.append(\"a\", \"b\")?",
        "fs.mkdir(\"a\")?",
        "fs.move(\"a\", \"b\")?",
        "s = `${fs.exists(\"a\")?}`",
        "s = `${(fs.info(\"a\")?).size}`",
        "s = `${(fs.entries(\"a\")?).length}`",
    ] {
        assert!(!page(&format!("  {call}")).contains("H092]"), "{call}");
    }
    let no = said("state s = \"\"\naction work(n: number)\n  s = `${n}`\naction go\n  detach work(1)\nbutton \"go\" press=go\ntext s\n");
    assert!(no.contains("H092]: `detach` is the back end's"), "{no}");
    // What a page had, it has.
    ok("state s = \"\"\naction go\n  fs.write(\"a.txt\", \"x\")?\n  s = fs.text(\"a.txt\")?\n  s = (fs.list(\"\")?).join(\",\")\nbutton \"go\" press=go\ntext s\n");
}

#[test]
fn a_password_is_set_from_a_server_fn_and_never_from_the_page() {
    let (page, server) = ok(&back(
        "  let u = auth.find(dir)?\n  if u != none\n    auth.setPassword(u.id, \"a new password\")?\n    auth.setPassword(u.id, \"a new password\", {keepSessions: true})?\n    auth.signOutAll(u.id)?\n    let now = auth.signInAs(u.id)?\n    log(now.email, now.id)\n  auth.changePassword(\"old\", dir)?",
    ));
    for call in [
        "(await AUQ($dir))",
        "(await AUP($u.id,\"a new password\"))",
        "(await AUP($u.id,\"a new password\",{\"keepSessions\":true}))",
        "(await AUX($u.id))",
        "(await AUA($u.id))",
        "(await AUW(\"old\",$dir))",
    ] {
        assert!(server.contains(call), "{call}\n{server}");
    }
    // None of it is a call the page's own code makes, or one the back end answers a page.
    assert!(!page.contains("auth.setPassword") && !page.contains("auth.find"), "{page}");
    assert!(server.contains("\"auth.changePassword\":[AUW") && !server.contains("\"auth.setPassword\""), "{server}");
    // The signed-in person's own password is theirs to change from the page.
    let (page, _) = ok("server fn f(): string\n  return (auth.me()?)?.id ?? \"\"\nstate s = \"\"\naction go\n  auth.changePassword(\"old one\", \"new one\")?\n  s = f()?\nbutton \"go\" press=go\ntext s\n");
    assert!(page.contains("RPC(\"auth.changePassword\",[\"old one\",\"new one\"])"), "{page}");

    let page = |body: &str| said(&format!("state s = \"\"\naction go\n{body}\nbutton \"go\" press=go\ntext s\n"));
    for (call, name) in [
        ("auth.setPassword(s, \"a new password\")?", "setPassword"),
        ("s = (auth.find(s)?)?.id ?? \"\"", "find"),
        ("s = (auth.signInAs(s)?).email", "signInAs"),
        ("auth.signOutAll(s)?", "signOutAll"),
    ] {
        let no = page(&format!("  {call}"));
        assert!(
            no.contains(&format!("H092]: `auth.{name}` is the back end's"))
                && no.contains("in a `server fn` that checks who may"),
            "{no}"
        );
    }

    assert!(
        said(&back("  auth.setPassword(dir)?")).contains("H064]: `auth.setPassword` takes someone's id, a password")
    );
    assert!(said(&back("  auth.setPassword(dir, 12345678)?")).contains("H067]"));
    assert!(said(&back("  auth.setPassword(dir, dir, {keep: true})?")).contains("has no field `keep`"));
    assert!(said(&back("  auth.setPassword(dir, dir, {keepSessions: 1})?")).contains("H067]"));
    assert!(said(&back("  auth.find()?")).contains("H064]: `auth.find` takes an email"));
    assert!(said(&back("  auth.signInAs(1)?")).contains("H067]"));
    assert!(said(&back("  auth.signOutAll(dir, dir)?")).contains("H064]: `auth.signOutAll` takes someone's id"));
    assert!(
        said(&back("  auth.changePassword(dir)?")).contains("H064]: `auth.changePassword` takes the password as it is")
    );
    // What they give is typed: an account or none, an account.
    assert!(said(&back("  let u = auth.find(dir)?\n  log(u.id)")).contains("error["));
    assert!(said(&back("  let u = auth.signInAs(dir)?\n  log(u.name)")).contains("H063]"));
    assert!(said(&back("  auth.reset(dir)?")).contains(
        "auth has signUp, signIn, signOut, me, owed, changePassword; and in a `server fn` find, setPassword, signInAs, signOutAll"
    ));
}

/// A route with this body, and a page.
fn route(line: &str, body: &str) -> String {
    format!("server route {line}\n{body}\ntext \"x\"\n")
}

#[test]
fn a_route_is_an_address_of_the_back_ends_own() {
    let (page, server) = ok(&route(
        "POST \"/hooks/:token\"(req)",
        "  let body = req.json()?\n  let words = req.text()?\n  let raw = req.bytes()?\n  let me = auth.me()?\n  log(req.params.token.length, req.query(\"q\") ?? \"\", req.header(\"x-key\") ?? \"\", req.method, req.path, raw.length, words.length)\n  return {status: 201, headers: {\"x-a\": \"b\"}, json: {ok: true, text: body.text, who: me?.email}}",
    ));
    // The table the back end reads: method, path, fn; its calls on the request wait.
    assert!(server.contains("SRV({},{},{},[[\"POST\",\"/hooks/:token\",$route$POST$1_1]]);"), "{server}");
    assert!(
        server.contains("let $body=(await $req.json());let $words=(await $req.text());let $raw=(await $req.bytes());"),
        "{server}"
    );
    assert!(
        server.contains("$req.query(\"q\")") && server.contains("RTE=async") && !page.contains("route$"),
        "{server}"
    );
    let (_, server) = ok(&route("GET \"/api/me\"(req) requires signedIn", "  return {text: \"me\"}"));
    assert!(server.contains("[[\"GET\",\"/api/me\",$route$GET$1_1,\"signedIn\"]]"), "{server}");
    // A fn may take the request; a `server fn` may not.
    ok("fn key(req: request): string\n  return req.header(\"x-key\") ?? \"\"\nserver route GET \"/api/k\"(req)\n  return {text: key(req)}\ntext \"x\"\n");
    assert!(said("server fn f(req: request): string\n  return \"\"\ntext \"x\"\n")
        .contains("H093]: a `request` stays on the back end"));
    // What it reads and returns is typed.
    let no = |body: &str| said(&route("POST \"/hooks/:token\"(req)", body));
    assert!(no("  log(req.params.tokn)").contains("H063]"), "{}", no("  log(req.params.tokn)"));
    assert!(no("  log(req.body())").contains(
        "a request has method, path, url, params, query(name), header(name), text(), json(), bytes(), form()"
    ));
    assert!(no("  let t = req.text()\n  log(t)").contains("H081]"), "its body can fail to arrive");
    assert!(no("  log(req.query())").contains("H064]: a request's `query` takes a name"));
    assert!(no("  return {status: \"ok\"}").contains("H067]"));
    assert!(no("  return {body: \"ok\"}").contains("H063]"), "{}", no("  return {body: \"ok\"}"));
    assert!(no("  return \"ok\"").contains("H067]"));
}

#[test]
fn a_route_cannot_stand_in_front_of_what_is_already_answered() {
    let no = |line: &str| said(&route(line, "  return {text: \"x\"}"));
    assert!(no("POST \"/rpc/price\"(req)")
        .contains("H120]: `/rpc/…` is where the page's calls go: a route cannot be there (`/rpc/price`)"));
    assert!(no("GET \"/live\"(req)").contains("H120]: `/live` is the page's open line"));
    assert!(no("GET \"/file/:a/:b/:c\"(req)")
        .contains("H120]: `/file/…` is where a model's files are sent to and served from"));
    assert!(no("GET \"/server/main.js\"(req)").contains("H120]: nothing under `/server` is ever served"));
    assert!(no("GET \"/\"(req)").contains("H120]: `GET /` is the page itself"));
    assert!(no("GET \"/sw.js\"(req)")
        .contains("H120]: `GET /sw.js` would stand in front of the file `/sw.js`, which ships with the page"));
    assert!(no("GET \"/:name\"(req)").contains("would stand in front of the file `/manifest.webmanifest`"));
    ok(&route("POST \"/:name\"(req)", "  return {text: \"x\"}"));
    // The page's own addresses.
    let both = "server route GET \"/note/:id\"(req)\n  return {text: \"x\"}\ncolumn\n  route \"/note/:n\"\n    text \"a note\"\n";
    assert!(
        said(both).contains("H120]: `GET /note/:id` is also an address of the page (`route \"/note/:n\"`)"),
        "{}",
        said(both)
    );
    ok(&both.replace("GET", "POST"));
    // A path that is not one, a method that is not one, two routes for one address.
    for path in ["hooks", "/a//b", "/a/../b", "/a/*", "/a b", "/a/:", "/a/:1x", "/a?b=c", ""] {
        let said = no(&format!("POST \"{path}\"(req)"));
        assert!(said.contains(&format!("H120]: `{path}` is not a path a route can have")), "{path}: {said}");
    }
    assert!(no("POST \"/a/:x/:x\"(req)").contains("H120]: `/a/:x/:x` names `:x` twice"));
    assert!(no("FETCH \"/a\"(req)").contains("H120]: `FETCH` is not a method a route answers"));
    assert!(no("POST \"/a\"()").contains("H120]: a route takes one thing: the request"));
    assert!(no("POST \"/a\"(req) requires admin").contains("H131]"));
    let twice = "server route POST \"/a/:x\"(req)\n  return {text: \"1\"}\nserver route POST \"/a/:y\"(req)\n  return {text: \"2\"}\ntext \"x\"\n";
    assert!(said(twice).contains("H120]: `POST /a/:y` is already answered by the route at line 1"), "{}", said(twice));
    ok(&twice.replace("POST \"/a/:y\"", "PUT \"/a/:y\""));
    ok(&twice.replace("\"/a/:y\"", "\"/a/b\""));
    // A page cannot call one, and has none of it.
    assert!(said(
        "server route POST \"/a\"(req)\n  return {text: \"1\"}\naction go\n  log(req)\nbutton \"g\" press=go\n"
    )
    .contains("H020]"));
}

#[test]
fn bytes_cross_to_and_from_a_server_fn() {
    let (page, server) = ok("shape Parcel\n  name: string\n  parts: bytes[]\nserver fn echo(b: bytes): bytes\n  return b\nserver fn pack(p: Parcel, maybe: bytes?): Parcel\n  return p\naction go\n  let b = echo(bytes(\"x\"))?\n  log(b.length, pack({name: \"n\", parts: [b]}, none)?.parts.length)\nbutton \"go\" press=go\n");
    // The types the door checks: bytes are `y`, wherever they stand.
    assert!(server.contains("\"echo\":[$echo,[\"y\"],[\"b\"]]"), "{server}");
    assert!(server.contains("\"pack\":[$pack,[[\"$\",\"Parcel\"],[\"o\",\"y\"]],[\"p\",\"maybe\"]]"), "{server}");
    assert!(server.contains("\"Parcel\":[\"r\",{\"name\":\"s\",\"parts\":[\"a\",\"y\"]}]"), "{server}");
    // Both sides can pack and unpack them; a program with no bytes in its calls carries none of that.
    assert!(
        server.contains("WBU=") && server.contains("WBP=") && page.contains("WBP=") && page.contains("WBU="),
        "{page}"
    );
    let (page, server) =
        ok("server fn f(s: string): string\n  return s\naction go\n  log(f(\"x\")?)\nbutton \"go\" press=go\n");
    assert!(!page.contains("WBP=") && !server.contains("WBP="), "{page}");
    // What a fn returns is enough, with no type written; and a model's field.
    let (page, _) = ok("server fn made()\n  return {data: bytes(\"x\")}\naction go\n  log(made()?.data.length)\nbutton \"go\" press=go\n");
    assert!(page.contains("WBU="), "{page}");
    let (page, server) = ok("model Thumb\n  data: bytes\n  read, add anyone\naction go\n  log(Thumb.add({data: bytes(\"x\")})?.data.length)\nbutton \"go\" press=go\n");
    assert!(page.contains("WBP=") && server.contains("data:{kind:\"y\"}"), "{server}");
    // The open line carries JSON: a value kept current cannot hold bytes.
    let no = said(
        "model Thumb\n  data: bytes\n  read anyone\nlive thumbs = Thumb.find({}) else []\ntext `${thumbs.length}`\n",
    );
    assert!(no.contains("H096]: a `live` value cannot hold bytes: the open line carries JSON"), "{no}");
    let no = said("server live fn raw(): bytes\n  return bytes(\"x\")\nlive b = raw()\ntext `${b?.length ?? 0}`\n");
    assert!(no.contains("H096]: a `live` value cannot hold bytes"), "{no}");
}

/// A model with a file, and this beside it.
fn filed(rest: &str) -> String {
    format!("model Photo\n  owner: id = me\n  picture: file\n  spare: file?\n  read anyone\n  add if me != none\n  change spare if owner == me\n{rest}")
}

#[test]
fn a_model_keeps_a_file_and_the_page_sends_one() {
    let (page, server) = ok(&filed("state shown = \"\"\naction go\n  let picked = fs.pick(\"image/*\")?\n  if picked\n    let kept = files.upload(picked)?\n    let again = files.upload(picked.data, picked.name)?\n    let p = Photo.add({picture: kept, spare: again})?\n    shown = p.picture.url\n    log(kept.id, kept.name, kept.type, kept.size + 1, p.spare?.url ?? \"\")\nbutton \"go\" press=go\nimage shown\ntext `${files.progress * 100}`\n"));
    // The schema says which fields are files; the back end has the part that keeps and serves them, the page the one that sends.
    assert!(server.contains("picture:{kind:\"j\",file:1},spare:{kind:\"j\",opt:1,file:1}"), "{server}");
    assert!(server.contains("FLX=async") && server.contains("FLA=async") && !page.contains("FLX"), "{server}");
    assert!(
        page.contains("let $kept=(await FUP($picked));let $again=(await FUP($picked.data,$picked.name));"),
        "{page}"
    );
    assert!(page.contains("FUV.v*100") && page.contains("FUP=(") && !server.contains("FUP=("), "{page}");
    // In a `server fn`: bytes kept as a file, a file's bytes and its place.
    let (page, server) = ok(&filed("server fn made(text: string): string\n  let f = files.keep(text, \"a.txt\")?\n  let p = Photo.add({picture: f})?\n  let b = files.bytes(p.picture)?\n  return `${b.length} ${files.path(p.picture)?}`\naction go\n  log(made(\"x\")?)\nbutton \"go\" press=go\n"));
    assert!(
        server.contains("let $f=(await FLK($text,\"a.txt\"));")
            && server.contains("(await FLB($p.picture))")
            && server.contains("(await FLP($p.picture))"),
        "{server}"
    );
    assert!(!page.contains("FLK"), "{page}");
    // Each side has its own calls.
    let no = said(&filed("action go\n  let f = files.keep(\"x\", \"a.txt\")?\n  log(f.id)\nbutton \"go\" press=go\n"));
    assert!(no.contains("H092]: `files.keep` is the back end's: the files are kept there"), "{no}");
    let no = said(&filed("server fn f(b: bytes): string\n  return files.upload(b, \"a\")?.id\naction go\n  log(f(bytes(\"x\"))?)\nbutton \"go\" press=go\n"));
    assert!(no.contains("H091]: `files.upload` is the page's: it sends a file to the back end"), "{no}");
    let page_says = |line: &str| said(&filed(&format!("action go\n  {line}\nbutton \"go\" press=go\n")));
    assert!(page_says("log(files.upload(bytes(\"x\"))?.id)").contains("H067]"), "bytes alone are not a picked file");
    assert!(page_says("log(files.upload()?.id)").contains("H064]: `files.upload` takes the bytes and the file's name"));
    assert!(page_says("log(files.send(1)?)").contains("H063]: files has no `send`"));
    assert!(page_says("files.upload(bytes(\"x\"), \"a\")").contains("H081]"), "it can fail");
    assert!(page_says("Photo.add({picture: \"a.png\"})?").contains("H067]"), "a file is what `files.upload` gave");
    assert!(
        page_says("log(Photo.find({picture: none})?.length)").contains("no field `picture`")
            || page_says("log(Photo.find({picture: none})?.length)").contains("H06"),
        "a file is not filtered on"
    );
    // What a file field cannot be.
    assert!(said("local model Draft\n  picture: file?\ntext \"x\"\n")
        .contains("H110]: a `file` is kept by the back end (`picture`): a `local model` has none"));
    assert!(said("model A\n  pictures: file[]\n  read anyone\ntext \"x\"\n")
        .contains("H110]: a `file` is a field of its own, and `pictures` holds one inside a list or a record"));
    assert!(said("model A\n  picture: file unique\n  read anyone\ntext \"x\"\n").contains("H110]"));
    // `files` with no model to keep one in.
    let no = said("server fn f(): string\n  return files.keep(\"x\", \"a.txt\")?.id\naction go\n  log(f()?)\nbutton \"go\" press=go\n");
    assert!(no.contains("H110]: `files` keeps what a model's `file` field holds, and no model has one"), "{no}");
    // A shape of the program's own called `file` is that shape, as before.
    ok("shape file\n  name: string\nmodel A\n  f: file\n  read anyone\ntext \"x\"\n");
}

/// What a service's API wants of a request: a form, parts, who is asking, a key that makes it
/// once, tries again (H290 for a POST that would be done twice); a program's bytes.
#[test]
fn a_request_says_a_form_parts_auth_and_tries_and_a_program_gives_bytes() {
    let (page, server) = ok(&back(
        "  let a = net.send(\"POST\", \"https://api.example/v1\", {form: {a: [1]}, auth: {bearer: dir}, idempotency: dir, retries: 2, retryWait: 5000})?\n  let b = net.send(\"PUT\", \"https://api.example/v1\", {multipart: {f: bytes(\"x\")}, retries: 1})?\n  log(a.tries, b.status, net.form({a: 1}))\n  let r = proc.run([\"cat\"], {input: bytes(\"x\"), bytes: true})?\n  log(r.bytes.hex())",
    ));
    assert!(server.contains("NFM({\"a\":1})") && server.contains("\"idempotency\":$dir"), "{server}");
    assert!(server.contains("NFM=") && !page.contains("NFM="), "the page has none of it unless it asks");
    let no = said(&back("  let a = net.send(\"POST\", \"https://api.example/v1\", {body: {}, retries: 3})?"));
    assert!(no.contains("H290]: a POST with `retries` may be done twice") && no.contains("idempotency: key"), "{no}");
    let keyed =
        back("  let a = net.send(\"POST\", \"https://x.example\", {headers: {\"Idempotency-Key\": dir}, retries: 3})?");
    assert!(!said(&keyed).contains("H290"), "a key in the headers is a key");
    assert!(said(&back("  log(net.form(1, 2))")).contains("H064]: `net.form` takes one record"));
}

/// `x else err => fail(…)?` is `x`'s value, a handle and all: a stream's `event()` is waited
/// for. `time.sleep` waits. A helper nothing calls yet may `emitTo` and use `atomic` on the
/// back end's models (an extension's, before the program calls it).
#[test]
fn a_handle_kept_through_else_fail_is_waited_for_and_sleep_waits() {
    let (_, server) = ok(&back(
        "  let s = net.stream(\"GET\", dir, {timeout: 1000}) else err => fail(\"no answer\")?\n  let e = s.event()?\n  time.sleep(5)\n  log(e?.data ?? \"\")",
    ));
    assert!(server.contains("let $e=(await $s.event());"), "{server}");
    assert!(server.contains("await new Promise(r=>setTimeout(r,globalThis.moteNoWait?0:+(5)||0))"), "{server}");
    assert!(said(&back("  time.sleep(\"5\")")).contains("H067]"));
    let unreached = "model R\n  n: number\nfn tell(to: string)\n  emitTo(to, \"x\", 1)\n  atomic\n    R.add({n: 1})?\nserver fn f(): number\n  return 1\naction go\n  log(f()?)\nbutton \"go\" press=go\n";
    assert!(compile_str(unreached).is_ok(), "{}", said(unreached));
}

#[test]
fn a_fn_that_sleeps_waits_and_so_do_its_callers() {
    // (`time.sleep` waits: a fn that calls one that sleeps waits for it, in a template too.)
    let (_, server) = ok("fn slow(n: number): number\n  time.sleep(5)\n  return n\nfn told(): string = `${slow(2)}`\nserver fn f(): string requires anyone\n  return told()\naction go\n  log(f()?)\nbutton \"go\" press=go\n");
    assert!(server.contains("async function $told(){return `${(await $slow.call(this,2))}`;}"), "{server}");
}

#[test]
fn a_route_answers_head_and_says_which_origins_may_ask() {
    // HEAD is a method a route may take; a GET route's row is as it always was.
    let (_, server) = ok(&route("HEAD \"/api/x\"(req)", "  return {status: 200}"));
    assert!(server.contains("[[\"HEAD\",\"/api/x\",$route$HEAD$1_1]]"), "{server}");
    let no = |line: &str| said(&route(line, "  return {text: \"x\"}"));
    assert!(no("HEAD \"/\"(req)").contains("H120]: `HEAD /` is the page itself"), "{}", no("HEAD \"/\"(req)"));
    assert!(no("TRACE \"/api/x\"(req)").contains("GET, HEAD, POST, PUT, PATCH, DELETE or OPTIONS"));
    // `cors=`: the sixth of the route's row, after its word and its guard (none where there is none).
    let row = |line: &str| {
        let (_, server) = ok(&route(line, "  return {text: \"x\"}"));
        server[server.find("SRV(").unwrap()..].lines().next().unwrap_or("").to_string()
    };
    assert!(row("GET \"/api/x\"(req) cors=\"*\"").contains("$route$GET$1_1,null,null,{\"o\":[\"*\"]}]"));
    assert!(row("GET \"/api/x\"(req) requires anyone cors=\"https://app.example\"")
        .contains("$route$GET$1_1,\"anyone\",null,{\"o\":[\"https://app.example\"]}]"));
    assert!(row("PUT \"/api/x\"(req) requires signedIn limit 5 per minute cors=[\"https://a.example\", \"http://localhost:5173\"]")
        .contains("\"signedIn\",{l:[5,60,0]},{\"o\":[\"https://a.example\",\"http://localhost:5173\"]}]"));
    assert!(row("GET \"/api/x\"(req) cors=setting.list(\"APP_ORIGINS\")").contains("{\"o\":{\"s\":\"APP_ORIGINS\"}}]"));
    assert!(row("POST \"/api/x\"(req) cors={origins: [\"https://a.example\"], headers: [\"Content-Type\", \"x-key\"], expose: [\"ETag\"], maxAge: 120, credentials: true}")
        .contains("{\"o\":[\"https://a.example\"],\"h\":[\"content-type\",\"x-key\"],\"x\":[\"etag\"],\"a\":120,\"c\":1}]"));
    // What is wrong with one is said, with the forms it has.
    let bad = no("GET \"/api/x\"(req) cors=\"app.example\"");
    assert!(
        bad.contains("H356]: `app.example` is not an origin") && bad.contains("cors=setting.list(\"APP_ORIGINS\")"),
        "{bad}"
    );
    assert!(no("GET \"/api/x\"(req) cors=\"https://app.example/path\"").contains("H356]"));
    assert!(no("GET \"/api/x\"(req) cors=env(\"ORIGIN\")").contains("H356]: `cors=` says which origins may ask"));
    assert!(no("GET \"/api/x\"(req) cors={headers: [\"x-key\"]}")
        .contains("H356]: `cors=` says which origins may ask: `origins` is missing"));
    assert!(no("GET \"/api/x\"(req) cors={origins: \"*\", credentials: true}")
        .contains("H356]: `cors=` with `credentials: true` names its origins"));
    assert!(no("GET \"/api/x\"(req) cors={origins: \"*\", maxAge: 100000}").contains("H356]: `maxAge` of `cors=`"));
    assert!(
        no("GET \"/api/x\"(req) cors={origins: \"*\", methods: [\"GET\"]}").contains("H356]: `cors=` has no `methods`")
    );
    assert!(
        no("GET \"/api/x\"(req) cors={origins: \"*\", headers: [\"x key\"]}").contains("H356]: `headers` of `cors=`")
    );
    assert!(no("OPTIONS \"/api/x\"(req) cors=\"*\"").contains("H356]: an `OPTIONS` route answers the preflight itself"));
}
