//! Large files a piece at a time (`fs.open`, `fs.writer`, `zip.entries`, `zip.open`,
//! `zip.gunzipStream`, `tar.entries`), `screen.awake`, a page's `net.send` of a file with its
//! progress: what is typed, written out, sent to a worker, and refused (H410 to H413).

use crate::build::compile_str;

fn ok(src: &str) -> (String, String) {
    match compile_str(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

fn act(body: &str) -> String {
    format!("state s = \"\"\nstate f: picked? = none\naction go\n{body}\nbutton \"go\" press=go\ntext s\n")
}

#[test]
fn a_reader_is_typed_and_its_calls_wait() {
    let (page, _) = ok(&act("  let r = fs.open(\"a.bin\")?\n  let b = r.read(4)?\n  let l = r.line()?\n  let at = r.find(\"x\")?\n  r.seek(0)?\n  let c = r.readAt(1, 2)?\n  s = `${r.size ?? 0} ${r.at} ${b?.length ?? 0} ${l ?? \"\"} ${at ?? 0} ${c.length}`\n  r.close()"));
    assert!(page.contains("await FSO(\"a.bin\")") && page.contains(".read(4)") && page.contains("RDR="), "{page}");
    assert!(!page.contains("WK("), "a reader of a private file needs no worker");
    let (page, _) = ok(&act("  if f == none return\n  let es = zip.entries(f)?\n  let r = zip.open(f, es[0])?\n  let g = zip.gunzipStream(r)?\n  let t = tar.entries(g)?\n  let e = t.next()?\n  s = e == none ? \"\" : `${e.name} ${e.kind} ${e.modified} ${e.line()? ?? \"\"}`\n  t.close()"));
    for call in ["await ZPN(", "await ZPO(", "await ZPG(", "await TRE(", "zip."] {
        assert!(page.contains(call), "{call}");
    }
    let no = said(&act("  let r = fs.open(\"a\")?\n  r.peek()?"));
    assert!(no.contains("H063]: a reader has no `peek`") && no.contains("readUntil(end)"), "{no}");
    assert!(said(&act("  let r = fs.open(\"a\")?\n  let b = r.read(1)")).contains("H081]"));
    assert!(said(&act("  let r = fs.open(3)?")).contains("H064]"));
    assert!(said(&act("  let r = zip.gunzipStream(\"a.gz\")?")).contains("takes a reader"));
    assert!(said(&act("  let r = zip.open(\"a.zip\", 3)?")).contains("by its name, or as `zip.entries` gave it"));
    // A writer, and what it is told.
    let (page, _) =
        ok(&act("  let w = fs.writer(\"a\", {append: true})?\n  w.write(\"x\")?\n  w.close()?\n  s = `${w.size}`"));
    assert!(page.contains("await FWR(\"a\",{\"append\":true})"), "{page}");
    assert!(said(&act("  let w = fs.writer(\"a\", {keep: true})?")).contains("H413]"));
    // On the back end the same calls, over the data folder.
    let (_, server) = ok("server fn f(): number\n  let r = fs.open(\"a.zip\")?\n  let e = zip.open(r, \"b\")?\n  return e.size ?? 0\ntext \"x\"\n");
    assert!(server.contains("FSOP=") && server.contains("ZPO("), "{server}");
}

#[test]
fn files_go_to_an_off_fn_and_what_needs_a_window_does_not() {
    let (page, _) = ok("off fn size(path: string): number\n  let r = fs.open(path)?\n  let n = 0\n  while (r.read(1000)?) != none\n    n += 1\n  return n\nstate n = 0\naction go\n  n = size(\"a\")?\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(page.contains("RDR,RDB,FSO,FSOP") && page.contains("W:{toString"), "{page}");
    let no = said("off fn pick(): number\n  let f = fs.pick(\"*\")?\n  return 1\nstate n = 0\naction go\n  n = pick()?\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(no.contains("H410]: `pick` runs in a worker, which has no window, and `fs.pick` needs one"), "{no}");
    let no = said("off fn count(r: reader): number\n  return r.at\nstate n = 0\naction go\n  let r = fs.open(\"a\")?\n  n = count(r)\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(no.contains("H410]: `count` runs in a worker, and is handed a reader"), "{no}");
    // A fn handed a reader that loops stays where it is called, and is still a worker's to call.
    let (page, _) = ok("fn lines(r: reader): number\n  let n = 0\n  while (r.line()?) != none\n    n += 1\n  return n\nstate n = 0\naction go\n  let r = fs.open(\"a\")?\n  n = lines(r)?\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(!page.contains("W(\"lines\""), "{page}");
    // A program that reads no file sends a worker nothing of it.
    let (page, _) = ok("off fn sq(n: number): number = n * n\nstate n = 0\naction go\n  n = sq(3)\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(!page.contains("RDR"), "{page}");
}

#[test]
fn the_screen_kept_on_and_a_file_sent_from_a_page() {
    let (page, _) = ok(&act("  screen.awake(true)?"));
    assert!(page.contains("await SCW(true)") && page.contains("wakeLock"), "{page}");
    assert!(said(&act("  screen.awake()?")).contains("H411]"));
    assert!(said("server fn f(): number\n  screen.awake(true)?\n  return 1\ntext \"x\"\n").contains("H411]"));
    let (page, _) = ok("state n = 0\nstate f: picked? = none\naction moved(s: number)\n  n = s\naction go\n  if f == none return\n  let a = net.send(\"POST\", \"/up\", {body: {file: f, from: 10, length: 20}, progress: (s, t) => moved(s)})?\n  n = a.status\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(page.contains("await NFP(") && page.contains(",NXP)") && page.contains("XMLHttpRequest"), "{page}");
    let no = said("server fn f(u: string): number\n  let a = net.send(\"POST\", u, {body: \"x\", progress: (s, t) => s})?\n  return a.status\ntext \"x\"\n");
    assert!(no.contains("H412]"), "{no}");
}

#[test]
fn bytes_in_a_character_set_can_fail_and_go_to_a_worker() {
    let (page, _) = ok(&act("  let b = bytes(\"x\")\n  s = b.text(\"koi8-r\")?"));
    assert!(page.contains("TXC(") && page.contains("TXL="), "{page}");
    assert!(said(&act("  let b = bytes(\"x\")\n  s = b.text(\"koi8-r\")")).contains("H081]"));
    assert!(said(&act("  let b = bytes(\"x\")\n  s = b.text(3)?")).contains("character set"));
    // (A folder's `text(p)` is its own, and `b.text()` is UTF-8 as before.)
    let (page, _) = ok(&act("  s = bytes(\"x\").text()"));
    assert!(!page.contains("TXC("), "{page}");
    // In an `off fn`: the worker is sent what reads it, and bytes.find and bytes.buffer.
    let (page, _) = ok("state s = \"\"\noff fn read(b: bytes): string\n  let at = bytes.find(b, \"x\")\n  let w = bytes.buffer().add(b)\n  return `${at} ${w.length} ${b.text(\"latin2\")?}`\naction go\n  s = read(bytes(\"x\"))?\nbutton \"go\" press=go\ntext s\n");
    for name in ["TXC,TXA,TXS,TXL,TXT", "BYF", "BYW,BRD,BWR"] {
        assert!(page.contains(name), "{name}");
    }
}

#[test]
fn a_sealed_file_is_written_and_read_by_its_own_calls() {
    // `seal` written out: the sealed calls, and their part; a plain one is as it was.
    let (page, _) = ok(&act("  let k = crypto.randomBytes(32)\n  let w = fs.writer(\"a\", {seal: k})?\n  w.write(\"x\")?\n  w.close()?\n  let r = fs.open(\"a\", {seal: k})?\n  s = `${r.size ?? 0}`\n  r.close()"));
    assert!(
        page.contains("await SLW(\"a\",{\"seal\":")
            && page.contains("await SLO(\"a\",{\"seal\":")
            && page.contains("SLO="),
        "{page}"
    );
    let (page, _) = ok(&act("  let w = fs.writer(\"a\")?\n  w.close()?\n  let r = fs.open(\"a\")?\n  r.close()"));
    assert!(!page.contains("SLO") && !page.contains("SLW"), "{page}");
    // A key the host keeps is a key too; on the back end the same.
    let (_, server) = ok("server fn f(): number\n  let k = crypto.aes.key(crypto.randomBytes(32))?\n  let r = fs.open(\"a\", {seal: k})?\n  return r.size ?? 0\ntext \"x\"\n");
    assert!(server.contains("SLO(\"a\",{\"seal\":") && server.contains("SLO="), "{server}");
    // In an off fn: sent to the worker by name.
    let (page, _) = ok("off fn size(path: string, k: bytes): number\n  let r = fs.open(path, {seal: k})?\n  return r.size ?? 0\nstate n = 0\naction go\n  n = size(\"a\", crypto.randomBytes(32))?\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(page.contains("SLK,SLN,SLW,SLO"), "{page}");
    // Refused: a key that is no key, a choice in a value, appending, a choice it has not.
    assert!(said(&act("  let r = fs.open(\"a\", {seal: \"k\"})?")).contains("H064]: `fs.open`'s `seal` is a key"));
    assert!(said(&act("  let o = {seal: crypto.randomBytes(32)}\n  let w = fs.writer(\"a\", o)?")).contains("H475]"));
    assert!(said(&act("  let o = {seal: crypto.randomBytes(32)}\n  let r = fs.open(\"a\", o)?")).contains("H475]"));
    assert!(said(&act("  let w = fs.writer(\"a\", {seal: crypto.randomBytes(32), append: true})?")).contains("H476]"));
    assert!(said(&act("  let r = fs.open(\"a\", {key: crypto.randomBytes(32)})?"))
        .contains("H413]: `fs.open` has no choice `key`"));
}
