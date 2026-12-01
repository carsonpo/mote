//! What a large chat app's back end asked for, third batch: notifications to
//! some of a person's devices and with data, keyed hashes, the next nine
//! o'clock in a zone, a picture kept beside a file. (What each gives when it
//! runs, against the RFCs' examples and the nights the clocks change, is
//! tests/notify.real.mjs and tests/notify.page.mjs.)

use crate::build::compile_str;

fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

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

const PAGE: &str = "action go\n  log(f(\"a\") else \"\")\nbutton \"go\" press=go\n";

#[test]
fn a_notification_goes_to_some_devices_and_carries_data() {
    let back = |body: &str| format!("server fn f(to: string): string\n{body}\n  return \"\"\n{PAGE}");
    // Two values, as it always was; a third says how.
    let s = server(&back("  notify.send(to, {title: \"Hi\", body: \"\", url: \"/\"})?"));
    assert!(s.contains("NTSEND($to,{\"title\":\"Hi\""), "{s}");
    let s = server(&back(
        "  notify.send(to, {title: \"Hi\", body: \"\", url: \"/\"}, {data: {why: \"mention\", n: 3}, only: \"phone\", tag: \"dm\", silent: true, renotify: true})?",
    ));
    assert!(s.contains("{\"data\":{\"why\":\"mention\",\"n\":3},\"only\":\"phone\",\"tag\":\"dm\",\"silent\":true,\"renotify\":true})"), "{s}");
    // (The back end's part: the devices' kinds and ids, the cap on data, the address checked.)
    assert!(
        s.contains("pragma_table_info") && s.contains("MOTE_PUSH_ALLOW") && s.contains("\"notify.devices\""),
        "{s}"
    );
    // `only` is the two words, or device ids: a list of them, or whatever a value holds.
    assert_eq!(
        said(&back("  let ids = notify.devices(to)?.map(d => d.id)\n  notify.send(to, {title: \"\"}, {only: ids})?")),
        ""
    );
    assert_eq!(said(&back("  notify.send(to, {title: \"\"}, {only: [to]})?")), "");
    let bad = said(&back("  notify.send(to, {title: \"\"}, {only: \"tablet\"})?"));
    assert!(bad.contains("H064]: `only` is \"desk\", \"phone\", or a list of device ids"), "{bad}");
    assert!(said(&back("  notify.send(to, {title: \"\"}, {only: 3})?")).contains("H064]: `only` is"));
    assert!(said(&back("  notify.send(to, {title: \"\"}, {silent: \"yes\"})?")).contains("H06"));
    assert!(said(&back("  notify.send(to, {title: \"\"}, {sound: \"knock\"})?")).contains("H0"));
    assert!(said(&back("  notify.send(to)?")).contains("H064]: `notify.send` takes who it is for"));
    assert!(
        said(&back("  notify.send(to, {title: \"\"}, {}, 4)?")).contains("H064]: `notify.send` takes who it is for")
    );
    // The back end may ask for anyone's devices; and what is the page's stays the page's.
    let s = server(&back("  return `${notify.devices(to)?.length} ${notify.devices()?.length}`"));
    assert!(s.contains("NTDEV($to)") && s.contains("NTDEV()"), "{s}");
    for call in ["notify.allowed()", "notify.kind()"] {
        let e = said(&back(&format!("  return {call}")));
        assert!(e.contains("H097]") && e.contains("is the page's"), "{call}: {e}");
    }
    for call in ["notify.enable()?", "notify.disable()?"] {
        let e = said(&back(&format!("  {call}")));
        assert!(e.contains("H097]") && e.contains("is the page's"), "{call}: {e}");
    }
}

#[test]
fn a_page_follows_whether_it_may_notify_and_hears_a_press() {
    let src = "state heard = \"\"\nserver fn f(to: string): string\n  notify.send(to, {title: \"\"}, {data: {why: \"x\"}})?\n  return \"\"\non notified(n: {title: string, data: {why: string}})\n  heard = n.data.why\non notify.opened(n: {id: number, title: string, body: string, url: string, data: {why: string}?})\n  heard = n.url\naction on\n  let ok = notify.enable({kind: \"phone\"})?\n  let all = notify.devices()?\n  heard = `${ok} ${all.filter(d => d.here).map(d => d.kind + d.id).join()}`\naction off\n  notify.disable()?\ntext `${notify.allowed()} ${notify.kind()} ${heard}`\nbutton \"on\" press=on\nbutton \"off\" press=off\n";
    let h = ok(src);
    // The value is read where it is shown, and neither call waits.
    assert!(h.contains("NTP()") && h.contains("NTKH()") && !h.contains("await NTP()"), "{h}");
    // `on notified` is heard through the device's own kind; `on notify.opened` from the service worker.
    assert!(h.contains("ON(\"notified\",NTH($on$notified))"), "{h}");
    assert!(h.contains("NTO($on$notify$opened$"), "{h}");
    assert!(h.contains("NTE({\"kind\":\"phone\"})") && h.contains("NTD()") && h.contains("NTX()"), "{h}");
    assert!(h.contains("\"notify.register\"") && h.contains("userAgentData") && h.contains("startMessages"), "{h}");
    // Another event's handler is as it was.
    let other = ok("state heard = \"\"\nserver fn f(to: string): string\n  emit(\"said\", {who: to})\n  return \"\"\non said(e: {who: string})\n  heard = e.who\ntext heard\nbutton \"x\" press={heard = \"\"}\n");
    assert!(other.contains("ON(\"said\",$on$said)") && !other.contains("NTH("), "{other}");
    let bad = |line: &str| said(&src.replace("  notify.disable()?", line));
    assert!(bad("  notify.enable({kind: \"tablet\"})?")
        .contains("H064]: `kind: \"tablet\"`: a device is a \"desk\" or a \"phone\""));
    assert!(bad("  notify.devices(\"someone\")?").contains("H064]: in the page `notify.devices` takes nothing"));
    assert!(bad("  notify.send(\"someone\", {title: \"\"}, {only: \"desk\"})?")
        .contains("H097]: `notify.send` is the back end's"));
    assert!(bad("  notify.allowed(1)").contains("H064]: `notify.allowed` takes nothing"));
    assert!(bad("  notify.nope()").contains("notify has ask, show, allowed, kind"));
    let two = said(&src.replace(
        "on notify.opened(n: {id: number, title: string, body: string, url: string, data: {why: string}?})",
        "on notify.opened(n: {url: string}, m: number)",
    ));
    assert!(two.contains("H116]: `on notify.opened` is handed the notification that was pressed"), "{two}");
}

#[test]
fn the_service_worker_shows_a_push_and_tells_the_page_of_a_press() {
    let w = crate::pwa::service_worker("App", "b1", &["index.html".to_string()], true, false, &Default::default());
    // What arrives is kept with the notification; a tag, silence and renotify only where they are sent.
    assert!(w.contains("data:{id:d.id||0,title:String(d.title||\"\"),body:String(d.body||\"\"),url:String(d.url||\"\"),data:d.data??null}"), "{w}");
    assert!(w.contains("if(d.tag){o.tag=String(d.tag);if(d.renotify)o.renotify=true}if(d.silent)o.silent=true"), "{w}");
    // A press: the window is told, then brought forward; with no window the app opens at the note's url.
    assert!(
        w.contains("includeUncontrolled:true")
            && w.contains("c.postMessage({mote:\"opened\",note:d});return c.focus()"),
        "{w}"
    );
    assert!(w.contains("if(!c)return clients.openWindow(d.url||\"./\")"), "{w}");
    // (One shown by an older worker kept its url alone.)
    assert!(w.contains("url:typeof k==\"string\"?k:\"\""), "{w}");
    assert!(
        !crate::pwa::service_worker("App", "b1", &[], false, false, &Default::default()).contains("notificationclick")
    );
    // (A file named twice is stored once: a list with an address twice is refused whole.)
    let twice = crate::pwa::service_worker(
        "App",
        "b1",
        &["llms.txt".to_string(), "a.js".to_string(), "llms.txt".to_string()],
        false,
        false,
        &Default::default(),
    );
    assert_eq!(twice.matches("\"./llms.txt\"").count(), 1, "{twice}");
    // (A page drawn ahead is asked of the back end first: the stored one holds old data.)
    let plain = crate::pwa::service_worker("App", "b1", &[], false, false, &Default::default());
    let drawn = crate::pwa::service_worker("App", "b1", &[], false, true, &Default::default());
    assert!(
        !plain.contains("r.mode==\"navigate\"){")
            && drawn.contains("if(r.mode==\"navigate\"){e.respondWith(fetch(r).catch(")
    );
}

#[test]
fn keyed_hashes_and_a_compare_that_does_not_tell() {
    let src = |e: &str| format!("state out = \"\"\naction go\n  out = `${{{e}}}`\nbutton \"go\" press=go\ntext out\n");
    let h = ok(&src("crypto.hmac(\"key\", bytes(\"data\"), \"sha512\")?.hex()"));
    assert!(h.contains("(await HMAC(\"key\",") && h.contains("\"sha512\")"), "{h}");
    assert!(h.contains("name:\"HMAC\"") && h.contains("sha384:\"SHA-384\""), "{h}");
    let h = ok(&src("crypto.equal(out, \"x\")"));
    assert!(h.contains("CEQ($out.v,\"x\")") && !h.contains("await CEQ"), "{h}");
    let h = ok(&src("crypto.crc32(\"123456789\") + crypto.crc32(bytes(\"x\"))"));
    assert!(h.contains("CRC(\"123456789\")") && h.contains("0xedb88320") && !h.contains("await CRC"), "{h}");
    let h = ok(&src("crypto.hash(\"abc\", \"sha1\")?"));
    assert!(h.contains("SHA(\"abc\",\"sha1\")"), "{h}");
    assert!(ok(&src("crypto.hash(\"abc\")?")).contains("SHA(\"abc\")"));
    // The back end has them too, the same.
    let s = server(&format!("server fn f(a: string): string\n  if !crypto.equal(a, crypto.hmac(\"k\", a)?.hex())\n    return \"\"\n  return `${{crypto.crc32(a)}} ${{crypto.hash(a, \"sha512\")?}}`\n{PAGE}"));
    assert!(
        s.contains("CEQ($a,")
            && s.contains("await HMAC(\"k\",$a)")
            && s.contains("CRC($a)")
            && s.contains("SHA($a,\"sha512\")"),
        "{s}"
    );
    let bad = |e: &str| said(&src(e));
    assert!(bad("crypto.hmac(\"k\", \"d\", \"md5\")?.hex()").contains("H064]: MD5 is only `crypto.hash`'s"));
    assert!(bad("crypto.hmac(\"k\", \"d\", \"sha3\")?.hex()")
        .contains("H064]: `\"sha3\"` is not a hash: there are sha1, sha256, sha384 and sha512"));
    assert!(bad("crypto.hash(\"d\", \"crc\")?").contains("is not a hash"));
    assert!(bad("crypto.hmac(\"k\")?.hex()").contains("H064]: `crypto.hmac` takes a key and what to sign"));
    assert!(bad("crypto.hmac(\"k\", 3)?.hex()").contains("H064]: `crypto.hmac` takes text or bytes"));
    assert!(bad("crypto.equal(\"a\")").contains("H064]: `crypto.equal` takes two texts, or two byte arrays"));
    assert!(bad("crypto.equal(\"a\", 3)").contains("takes text or bytes"));
    assert!(bad("crypto.crc32(3)").contains("takes text or bytes"));
    // (What comes back: bytes, a yes or no, a number.)
    assert!(bad("crypto.hmac(\"k\", \"d\")?.length.nope").contains("H0"));
    assert!(bad("crypto.equal(\"a\", \"b\").length").contains("H0"));
    assert!(bad("crypto.crc32(\"a\").length").contains("H0"));
    assert!(bad("crypto.nope()")
        .contains("crypto has argon2id, hash, hmac, equal, crc32, random, randomBytes, pbkdf2, hkdf, pow, aes.seal"));
}

#[test]
fn the_next_time_a_clock_reads_so() {
    let h = ok("state at = 0\ntext time.stamp(time.next({hour: 9}))\ntext `${time.next({hour: 9, minute: 30, weekday: 1}, \"Europe/Berlin\", at)}`\nbutton \"x\" press={at = now()}\n");
    assert!(
        h.contains("TIN({\"hour\":9})")
            && h.contains("TIN({\"hour\":9,\"minute\":30,\"weekday\":1},\"Europe/Berlin\",$at.v)"),
        "{h}"
    );
    let bad = |e: &str| said(&format!("state at = 0\ntext `${{{e}}}`\nbutton \"x\" press={{at = now()}}\n"));
    assert!(
        bad("time.next({hour: 24})").contains("H064]: `hour: 24`: hour is a whole number from 0 to 23"),
        "{}",
        bad("time.next({hour: 24})")
    );
    assert!(bad("time.next({hour: 9, minute: 60})").contains("minute is a whole number from 0 to 59"));
    assert!(bad("time.next({hour: 9, weekday: 7})").contains("weekday is a whole number from 0 to 6"));
    assert!(bad("time.next({minute: 5})").contains("H06"));
    assert!(bad("time.next(9)").contains("H06"));
    assert!(bad("time.next({hour: 9}, 2)").contains("H06"));
    assert!(bad("time.next({hour: 9}).length").contains("H0"));
    assert!(bad("time.next()")
        .contains("H064]: `time.next` is written time.next({hour: 9, minute: 0}, \"Europe/Berlin\", from)"));
    // On the back end the zone is said, as for the rest of `time`.
    let back = |e: &str| {
        said(&format!(
            "server fn f(at: number): number\n  return {e}\naction go\n  log(f(1) else 0)\nbutton \"go\" press=go\n"
        ))
    };
    assert!(back("time.next({hour: 9})").contains("H064]: on the back end `time.next` needs its zone"));
    assert_eq!(back("time.next({hour: 9}, \"America/New_York\", at)"), "");
    // A daily job: `server every` asks which are due, and sets each one's next.
    let s = server("model Digest\n  zone: string\n  due: number\nserver every 60000\n  for d in Digest.find({due: before(now())})?\n    Digest.set(d.id, {due: time.next({hour: 9}, d.zone, now())})?\naction go\n  log(1)\nbutton \"go\" press=go\n");
    // (`now()` on the back end is the runtime's one clock: runtime/shared/clock.mote.)
    assert!(s.contains("TIN({\"hour\":9},$d.zone,NOW())"), "{s}");
}

#[test]
fn a_picture_is_kept_beside_a_file() {
    let model = "model Photo\n  file: file\n  read anyone\n  add if me != none\n";
    let page = "action go\n  log(f(\"1\") else \"\")\nbutton \"go\" press=go\n";
    let back = |body: &str| {
        format!("{model}server fn f(id: string): string\n  let p = Photo.get(id)?\n  if p == none\n    return \"\"\n{body}\n  return p.file.url + \"/thumb\"\n{page}")
    };
    let s = server(&back("  files.derive(p.file, \"thumb\", files.bytes(p.file)?)?"));
    assert!(s.contains("await FLV($p.file,\"thumb\","), "{s}");
    // (Served under the row's rule, sniffed, and gone with the file; a download's name keeps the kept ending.)
    assert!(s.contains("[\"thumb\",\"preview\",\"poster\"]") && s.contains("searchParams.get(\"download\")"), "{s}");
    let bad = |body: &str| said(&back(body));
    assert!(bad("  files.derive(p.file, \"exe\", bytes(\"x\"))?")
        .contains("H064]: `\"exe\"` is not a picture a file keeps: there are thumb, preview and poster"));
    assert!(
        bad("  files.derive(p.file, \"thumb\")?").contains("H064]: `files.derive` takes a file, which picture of it")
    );
    assert!(bad("  files.derive(p.file, \"thumb\", \"text\")?").contains("H06"));
    assert!(bad("  files.derive(\"id\", \"thumb\", bytes(\"x\"))?").contains("H06"));
    assert!(bad("  files.nope(p.file)?").contains("derive(file, \"thumb\", bytes) in a `server fn`"));
    // The page has no such call: what a file is shown as is the back end's to say.
    let e = said(&format!("{model}state out = \"\"\naction go\n  let p = Photo.get(\"1\")?\n  if p != none\n    files.derive(p.file, \"thumb\", bytes(\"x\"))?\nbutton \"go\" press=go\ntext out\n"));
    assert!(e.contains("H092]: `files.derive` is the back end's"), "{e}");
}
