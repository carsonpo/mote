//! The back end's own connections (`tcp.open`, `tcp.take`, `ws.open`), `bytes.buffer`,
//! `bytes.find` and the crypto calls added beside them: what is typed, written out, refused in
//! a page, and named by the access report.

use crate::access::survey;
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

fn back(body: &str) -> String {
    format!("server fn f(host: string): string\n{body}\n  return \"\"\naction go\n  log(f(\"x\")?)\nbutton \"go\" press=go\n")
}

#[test]
fn a_connection_is_the_back_ends_and_its_reads_wait() {
    let (page, server) = ok(&back(
        "  let c = tcp.open(host, 5432, {tls: true, servername: host, timeout: 1000})?\n  c.write(\"x\")?\n  let n = c.read(4)?.read(0, \"i32be\")\n  let l = c.line(200)?\n  let b = c.readUntil(\"\\r\\n\")?\n  c.startTls({ca: \"pem\"})?\n  c.keep(\"k\", 1)\n  log(n, l, b.length, c.kept(\"k\"), c.open, c.tls)\n  c.give()",
    ));
    assert!(server.contains("(await TCO($host,5432,{"), "{server}");
    assert!(server.contains("(await $c.read(4))") && server.contains("(await $c.line(200))"), "{server}");
    assert!(server.contains("$c.give();") && !page.contains("TCO"), "{server}");
    // A page has none of it, and says why.
    let no = said("action go\n  let c = tcp.open(\"db\", 5432)?\nbutton \"go\" press=go\n");
    assert!(no.contains("H092]: `tcp` is the back end's"), "{no}");
    let no = said("action go\n  let w = ws.open(\"wss://x\")?\nbutton \"go\" press=go\n");
    assert!(no.contains("H092]: `ws.open` is the back end's"), "{no}");
    // A handle stays on the back end.
    let no =
        said("server fn f(): socket\n  return tcp.open(\"db\", 1)?\naction go\n  log(f()?)\nbutton \"go\" press=go\n");
    assert!(no.contains("H093]: a `socket` stays on the back end"), "{no}");
}

#[test]
fn what_is_written_out_is_checked_where_it_is_written() {
    assert!(said(&back("  let c = tcp.open(host, 70000)?")).contains("H291]: 70000 is not a port"));
    assert!(said(&back("  let c = tcp.open(host, 1, {ca: \"pem\"})?")).contains("H293]: this says how TLS is checked"));
    assert!(said(&back("  let c = tcp.open(host, 1, {tls: true, verify: false, pin: \"ab\"})?")).contains("H293]"));
    assert!(said(&back("  let w = ws.open(\"https://x\")?")).contains("H292]"));
    assert!(said(&back("  let w = ws.open(\"wss://x\", {reconnect: 3})?")).contains("H292]"));
    assert!(said(&back("  let w = ws.open(\"wss://x\")?\n  w.close(1006)")).contains("H294]"));
    assert!(said(&back("  let c = tcp.open(host, 1)?\n  c.send(\"x\")")).contains("a socket has host, port"));
    assert!(said(&back("  let c = tcp.open(host, 1, {tsl: true})?")).contains("has no field `tsl`"));
    assert!(said(&back("  let c = tcp.open(host, 1)?\n  c.read()")).contains("H064]"));
    assert!(said(&back("  tcp.listen(1)")).contains("tcp has open"));
}

#[test]
fn a_websocket_a_buffer_and_the_crypto_beside_them() {
    let (_, server) = ok(&back(
        "  let w = ws.open(\"wss://stream.example/v1\", {headers: {a: \"b\"}, protocols: [\"p\"], reconnect: {tries: 3}})?\n  w.send(\"hi\")?\n  let m = w.next(1000)?\n  log(m?.text, w.ping()?, w.state)\n  w.close(4000, \"done\")\n  let b = bytes.buffer()\n  b.add(\"x\").byte(0).put(\"u32be\", 7)\n  log(bytes.find(b.bytes(), \"x\"), crypto.pbkdf2(\"p\", \"s\", {iterations: 2})?.hex(), crypto.hash(\"a\", \"md5\")?)\n  let k = crypto.hkdf(\"k\", {info: \"i\"})?\n  let s = crypto.seal(k, \"x\", {aad: \"r\"})?\n  log(crypto.open(k, s)?.text(), crypto.encrypt(\"pem\", \"x\", {alg: \"RSA-OAEP-256\"})?.length)",
    ));
    assert!(server.contains("(await WSO(\"wss://stream.example/v1\""), "{server}");
    assert!(server.contains("(await $w.next(1000))") && server.contains("$w.close(4000,\"done\")"), "{server}");
    assert!(server.contains("BYW()") && server.contains("BYF(") && server.contains("(await PBK("), "{server}");
    assert!(
        server.contains("(await SEAL(") && server.contains("(await OPEN(") && server.contains("(await ENC("),
        "{server}"
    );
    assert!(said(&back("  let b = bytes.buffer()\n  b.put(\"u33\", 1)")).contains("a kind of number"));
    assert!(said(&back("  log(crypto.hmac(\"k\", \"d\", \"md5\")?)")).contains("MD5 is only `crypto.hash`'s"));
    assert!(said(&back("  log(crypto.pbkdf2(\"p\", \"s\")?)")).contains("H064]"));
    assert!(said(&back("  log(crypto.encrypt(\"k\", \"d\", {alg: \"RSA1_5\"})?)")).contains("has no alg"));
    let no = said("action go\n  log(crypto.decrypt(\"k\", \"d\", {alg: \"RSA-OAEP\"})?)\nbutton \"go\" press=go\n");
    assert!(no.contains("H092]: `crypto.decrypt` is the back end's"), "{no}");
    // The page has hkdf, pbkdf2 and md5 (WebCrypto's, and Mote's own MD5); seal and open are
    // the back end's, beside its keys (sign.mote).
    let (page, _) =
        ok("action go\n  log(crypto.hkdf(\"k\")?.length, crypto.hash(\"a\", \"md5\")?)\nbutton \"go\" press=go\n");
    assert!(page.contains("HKDF(") && page.contains("md5"), "the page has them");
    assert!(said("action go\n  log(crypto.seal(crypto.random(32), \"x\")?.length)\nbutton \"go\" press=go\n")
        .contains("H092]"));
}

#[test]
fn the_access_report_names_every_host_and_port_written_out() {
    let src = "server fn a(): string\n  let c = tcp.open(\"db.internal\", 5432, {tls: true})?\n  return c.host\nserver fn b(h: string): string\n  let c = tcp.open(env(\"REDIS_HOST\"), 6379)?\n  let d = tcp.open(h, 1)?\n  let w = ws.open(\"wss://stream.example/v1\")?\n  return w.url\naction go\n  log(a()?, b(\"x\")?)\nbutton \"go\" press=go\n";
    let o =
        compile_str(src).unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
    let schema = o.models.as_ref().map(|m| m.schema.clone()).unwrap_or_default();
    let r = survey(o.program.as_ref().expect("a back end"), &schema, &o.sources, "page.mote");
    let text = r.text(None);
    let part = &text[text.find("CONNECTIONS IT MAY OPEN").expect("the part")..];
    assert!(part.contains("db.internal:5432 (TLS)   opened by a()"), "{part}");
    assert!(part.contains("(the host in REDIS_HOST):6379   opened by b()"), "{part}");
    assert!(part.contains("(a host chosen as it runs):1   opened by b()"), "{part}");
    assert!(part.contains("wss://stream.example/v1   opened by b()"), "{part}");
    let json = r.json(None);
    assert!(json.contains("\"connections\"") && json.contains("\"to\": \"db.internal:5432 (TLS)\""), "{json}");
}

#[test]
fn a_template_takes_a_carriage_return_as_a_string_does() {
    // (A protocol's lines end in \r\n: in a template they were read as "r" and a line end.)
    let (_, server) = ok(&back("  let n = 3\n  log(`*${n}\\r\\n`, \"a\\r\\n\", `x\\0y`)"));
    assert!(server.contains("`*${$n}\\r\n`") && server.contains("`x\\x00y`"), "{server}");
}
