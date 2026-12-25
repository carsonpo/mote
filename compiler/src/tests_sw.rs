//! The service worker and the manifest: the program's own `on push.received` (sw.rs) in a file
//! of its own and refused what needs a page; notifications with buttons; `on app.handed`; the
//! manifest's fields from the `app` line. (What each does in a browser: tests/sw_push.real.mjs.)

use crate::build::{compile_str, compile_str_built};

fn built(src: &str) -> crate::build::Output {
    compile_str_built(src).unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")))
}

fn file(o: &crate::build::Output, name: &str) -> String {
    o.files.iter().find(|f| f.0 == name).map(|f| String::from_utf8_lossy(&f.1).into_owned()).unwrap_or_default()
}

fn said(src: &str) -> String {
    compile_str_built(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

const HANDLER: &str = "fn opened(key: json, s: string): string\n  let all = bytes.base64(s)?\n  return crypto.aes.open(key, all.slice(0, 12), all.slice(12))?.text()\n\non push.received(p: {data: {sealed: string}})\n  let key = db.get(\"key\")?\n  notify.show(\"New\", opened(key, p.data.sealed)?, {actions: [{id: \"archive\", title: \"Archive\"}], data: {n: 1}})?\n\ntext \"hi\"\n";

#[test]
fn a_push_handler_is_a_file_of_its_own_and_the_page_carries_none_of_it() {
    let o = built(&format!("app \"Sealed\"\n{HANDLER}"));
    let push = file(&o, "push.js");
    assert!(
        push.starts_with("self.MPF=function(){\"use strict\";") && push.ends_with("return $on$push$received$6_1};"),
        "{push}"
    );
    // Its parts as they stand in a service worker: the store is the app's (named for the folder
    // of `sw.js`, as the page's is for its root), a note is counted.
    assert!(push.contains("dbnm=()=>\"mote:\"+new URL(\".\",location.href).pathname"), "{push}");
    assert!(push.contains("self.__motenotes=(self.__motenotes??0)+1"), "{push}");
    assert!(push.contains("async function $opened(") && push.contains("let AES="), "{push}");
    // (No mark of where a line came from is left in it.)
    assert!(!push.contains('\u{1}') && !push.contains("rcore"), "{push}");
    assert!(!o.html.contains("push$received") && !o.html.contains("let AES="), "{}", o.html);
    // The worker loads it, hands each push to it, and shows its own where it showed nothing.
    let sw = file(&o, "sw.js");
    assert!(sw.contains("importScripts(\"push.js\")") && sw.contains("\"./push.js\""), "{sw}");
    assert!(sw.contains("showNotification(\"Sealed\",{body:\"Something new\""), "{sw}");
    assert!(sw.contains("d.action=e.action||\"\""), "{sw}");
    // Under `update=ask`: the same bytes for every build, a handler held against the build's copy.
    let a = built(&format!("app \"Sealed\" update=ask\n{HANDLER}"));
    let b = built(&format!("app \"Sealed\" update=ask\n{}", HANDLER.replace("\"New\"", "\"Newer\"")));
    assert_eq!(file(&a, "sw.js"), file(&b, "sw.js"));
    assert_ne!(file(&a, "push.js"), file(&b, "push.js"));
    let sw = file(&a, "sw.js");
    assert!(
        sw.contains("m.text()==\"self.MPF=\"+H$+\";\"") && sw.contains("push.js is not the one of the build"),
        "{sw}"
    );
    assert!(sw.contains(";registration.update().catch(()=>0)"), "{sw}");
}

#[test]
fn what_a_push_handler_cannot_do_is_refused_with_the_fix() {
    let with = |body: &str| {
        said(&format!(
            "state count = 0\naction bump\n  count += 1\non push.received(p: {{title: string}})\n{body}\ntext \"hi\"\n"
        ))
    };
    let e = with("  notify.show(`${count}`)?");
    assert!(
        e.contains("H426") && e.contains("reads `count`") && e.contains("db.set(\\\"count\\\"")
            || e.contains("db.set(\"count\""),
        "{e}"
    );
    let e = with("  bump()");
    assert!(e.contains("H427") && e.contains("`bump` is an action"), "{e}");
    let e = with("  toast(\"hi\")");
    assert!(e.contains("H427") && e.contains("`toast` is a note on the page"), "{e}");
    let e = with("  notify.ask()?");
    assert!(e.contains("H427") && e.contains("`notify.ask` is the page's"), "{e}");
    let e = with("  let k = crypto.mlkem768.keyPair()?");
    assert!(e.contains("H428") && e.contains("battery"), "{e}");
    // (And in a fn it calls, by its name.)
    let e = said("state count = 0\nfn n(): number\n  return count\non push.received(p: {title: string})\n  notify.show(`${n()}`)?\ntext \"hi\"\n");
    assert!(e.contains("H426") && e.contains("`n`, which `on push.received` calls,"), "{e}");
    let e = said("on push.received(p: json)\n  return\non push.received(p: json)\n  return\ntext \"hi\"\n");
    assert!(e.contains("H429"), "{e}");
    let e = said("on push.received()\n  return\ntext \"hi\"\n");
    assert!(e.contains("H425"), "{e}");
    // A server fn is called as the page calls it.
    let o = built("server fn seen(id: number): number\n  return id\non push.received(p: {id: number})\n  seen(p.id)?\ntext \"hi\"\n");
    assert!(file(&o, "push.js").contains("RPC("), "{}", file(&o, "push.js"));
}

#[test]
fn notify_show_takes_buttons_and_a_page_that_says_only_two_values_is_as_it_was() {
    let o = compile_str("action go\n  notify.show(\"Ada\", \"calling\", {actions: [{id: \"answer\", title: \"Answer\"}], data: {room: \"r1\"}, tag: \"call\", sticky: true})?\nbutton \"go\" press=go\n").unwrap();
    assert!(o.html.contains("NTSO(\"Ada\",\"calling\",{\"actions\":[{\"id\":\"answer\""), "{}", o.html);
    let plain = compile_str("action go\n  notify.show(\"Ada\", \"hi\")?\nbutton \"go\" press=go\n").unwrap();
    assert!(
        !plain.html.contains("NTSO") && !plain.html.contains("NTW") && !plain.html.contains("__motenotes"),
        "{}",
        plain.html
    );
    let e = compile_str("action go\n  notify.show(\"Ada\", \"hi\", {actions: [{id: 1}]})?\nbutton \"go\" press=go\n")
        .err()
        .unwrap();
    assert!(e.iter().any(|d| d.id == "H067"), "{}", e[0].human());
}

#[test]
fn the_manifest_says_what_the_app_line_says_and_nothing_when_it_says_nothing() {
    let o = built("app \"Mail\" id=\"mail\" scope=\"/\" share=\"text links image/* .eml\" handles=\"mailto web+notes\" opens=\".eml .ics .EML\" shortcuts=\"New message: #/compose; Inbox: #/inbox\"\nstate got = \"\"\non app.handed(h: {how: string, title: string, text: string, url: string, files: picked[]})\n  got = h.how\ntext got\n");
    let m = file(&o, "manifest.webmanifest");
    assert!(m.contains("\"id\":\"mail\"") && m.contains("\"scope\":\"/\""), "{m}");
    assert!(m.contains("\"share_target\":{\"action\":\"./mote-share\",\"method\":\"POST\",\"enctype\":\"multipart/form-data\",\"params\":{\"title\":\"title\",\"text\":\"text\",\"url\":\"url\",\"files\":[{\"name\":\"files\",\"accept\":[\"image/*\",\".eml\"]}]}}"), "{m}");
    assert!(
        m.contains(
            "\"protocol_handlers\":[{\"protocol\":\"mailto\",\"url\":\"./?mote-link=%s\"},{\"protocol\":\"web+notes\""
        ),
        "{m}"
    );
    assert!(m.contains("\"file_handlers\":[{\"action\":\"./\",\"accept\":{\"message/rfc822\":[\".eml\",\".eml\"],\"text/calendar\":[\".ics\"]}}]"), "{m}");
    assert!(
        m.contains(
            "\"shortcuts\":[{\"name\":\"New message\",\"url\":\"#/compose\"},{\"name\":\"Inbox\",\"url\":\"#/inbox\"}]"
        ),
        "{m}"
    );
    assert!(o.html.contains("APH($on$app$handed$"), "{}", o.html);
    assert!(file(&o, "sw.js").contains("u.pathname!=s+\"mote-share\""));
    // Unsaid: the manifest and the worker are what they were.
    let plain = built("app \"Mail\"\ntext \"hi\"\n");
    let m = file(&plain, "manifest.webmanifest");
    assert!(m.contains("\"id\":\"./\"") && m.contains("\"scope\":\"./\"") && !m.contains("share_target"), "{m}");
    assert!(!file(&plain, "sw.js").contains("mote-share"));
    // Refused, with the fix.
    for (line, id) in [
        ("share=\"text pictures\"", "H431"),
        ("handles=\"javascript\"", "H431"),
        ("opens=\"eml\"", "H431"),
        ("scope=\"/mail\"", "H430"),
        ("id=3", "H430"),
        ("shortcuts=\"New message #/compose\"", "H433"),
    ] {
        let e = said(&format!("app \"Mail\" {line}\ntext \"hi\"\n"));
        assert!(e.contains(id), "{line}: {e}");
    }
    let e = said("app \"Mail\"\non app.handed(h: {how: string, title: string, text: string, url: string, files: picked[]})\n  log(h.how)\ntext \"hi\"\n");
    assert!(e.contains("H434"), "{e}");
    let e = said("app \"Mail\" handles=\"mailto\"\non app.handed(h: string)\n  log(h)\ntext \"hi\"\n");
    assert!(e.contains("H432"), "{e}");
}

#[test]
fn offline_off_emits_self_unregistering_worker_and_no_cache_registration() {
    let o = built("app \"Site\" offline=off\ntext \"fresh\"\n");
    assert!(!o.html.contains("serviceWorker?.register(\"sw.js\")"), "{}", o.html);
    assert!(o.html.contains("getRegistrations"), "{}", o.html);
    let sw = file(&o, "sw.js");
    assert!(sw.contains("registration.unregister()"), "{sw}");
    assert!(!sw.contains("caches.open("), "{sw}");
    assert!(!sw.contains("addEventListener(\"fetch\""), "{sw}");

    let bad = said("app \"Site\" offline=maybe\ntext \"hi\"\n");
    assert!(bad.contains("H435"), "{bad}");
    let conflict = said("app \"Site\" update=ask offline=off\non app.update(u: {build: string, forced: bool})\n  log(u.build)\ntext \"hi\"\n");
    assert!(conflict.contains("H368"), "{conflict}");
}
