//! Usage's web numbers (E2b): `paths=`, `geo=` and `vitals=` on the `app` line, what the
//! page and the back end are told of them, what a `server on usage` block is handed of a
//! page's browser (`e.client`, `e.path`, `e.utm` …), and that none of it is built without usage.

use crate::build::{compile_str, compile_str_built};

fn ok(src: &str) -> (String, String) {
    match compile_str_built(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A program with routes, a block that reads what a page's browser said, and an `app` line.
fn site(app: &str) -> String {
    format!(
        "{app}\nserver on usage(batch)\n  for e in batch\n    log(e.path ?? e.name, e.title ?? \"\", e.referrer ?? \"\", e.utm?.campaign ?? \"\", e.client?.country ?? \"\", e.client?.ua ?? \"\", e.client?.zone ?? \"\")\nroute \"/\"\n  text \"Home\"\nroute \"/job/:id\"\n  text `Job ${{id}}`\n"
    )
}

#[test]
fn the_web_settings_are_said_to_the_page_and_the_back_end() {
    // Unsaid: addresses with their ids as names, the country, one load in ten measured.
    let (page, server) = ok(&site("app \"Site\" usage=on"));
    assert!(page.contains("UG(0,0,0,1,0,1,10,0);"), "{page}");
    assert!(server.contains("\nUG(1,1);"), "{server}");
    let (page, server) = ok(&site("app \"Site\" usage=on paths=full geo=city vitals=all"));
    assert!(page.contains("UG(0,0,0,1,1,2,1,0);"), "{page}");
    assert!(server.contains("\nUG(1,2);"), "{server}");
    let (page, server) = ok(&site("app \"Site\" usage=on paths=named geo=off vitals=off"));
    assert!(page.contains("UG(0,0,0,1,0,0,0,0);"), "{page}");
    assert!(server.contains("\nUG(1,0);"), "{server}");
    let (page, _) = ok(&site("app \"Site\" usage=on geo=country vitals=25"));
    assert!(page.contains("UG(0,0,0,1,0,1,25,0);"), "{page}");
    // The page's half: an address read where the route is shown, where a visit came from, how fast.
    assert!(page.contains("UGS(\"/job/:id\")"), "{page}");
    assert!(page.contains("\"largest-contentful-paint\"") && page.contains("utm_campaign"), "{page}");
    // The back end's half: the request's headers within reach of the door, the proxy's country, the file.
    assert!(
        server.contains("MOTE_GEO_HEADER") && server.contains("MOTE_GEO_DB") && server.contains("cf-ipcountry"),
        "{server}"
    );
}

#[test]
fn the_web_settings_said_wrongly_are_refused_with_the_fix() {
    let wrong = said(&site("app \"Site\" usage=on paths=some geo=street vitals=0"));
    assert!(wrong.contains("H150") && wrong.contains("`paths` is named or full"), "{wrong}");
    assert!(wrong.contains("paths=full: a screen's address is kept as it is"), "{wrong}");
    assert!(wrong.contains("`geo` is country, city or off"), "{wrong}");
    assert!(wrong.contains("geo=city: a region and a city too, where a proxy in front says them"), "{wrong}");
    assert!(
        wrong.contains("`vitals` is how many page loads of each one is measured: 1 to 1000, all or off"),
        "{wrong}"
    );
    let wrong = said(&site("app \"Site\" usage=on vitals=1001"));
    assert!(wrong.contains("`vitals` is how many"), "{wrong}");
    let wrong = said(&site("app \"Site\" usage=on vitals=\"often\""));
    assert!(wrong.contains("`vitals` is how many"), "{wrong}");
}

#[test]
fn a_block_is_handed_what_a_pages_browser_said() {
    // Each field has its type: a block that treats one as another is told so.
    let wrong = said("app \"Site\" usage=on\nserver on usage(batch)\n  for e in batch\n    let n: number = e.client?.ua ?? \"\"\n    log(n)\ntext \"x\"\n");
    assert!(wrong.contains("H06"), "{wrong}");
    // A shape of its own for it, by name, and a record of an event made in the program's own code
    // (a test's, say) needs none of the new fields.
    ok("app \"Site\" usage=on\nfn where(c: UsageClient): string = c.country ?? c.zone\nfn made(): UsageEvent = {name: \"/\", kind: \"screen\", at: 0, user: none, anon: none, session: \"\", route: \"/\", ms: none, ok: none, failKind: none, props: none}\nserver on usage(batch)\n  for e in batch\n    let c = e.client\n    if c != none log(where(c))\n  log(made().name)\ntext \"x\"\n");
}

#[test]
fn without_usage_the_web_settings_build_nothing() {
    // The settings alone are no usage: the page and the back end are as they are without them.
    let (plain, plain_server) =
        ok("app \"Site\"\nroute \"/\"\n  text \"Home\"\nserver fn hi(): string\n  return \"hi\"\n");
    let (with, with_server) = ok("app \"Site\" paths=full geo=city vitals=all\nroute \"/\"\n  text \"Home\"\nserver fn hi(): string\n  return \"hi\"\n");
    assert_eq!(plain, with);
    assert_eq!(plain_server, with_server);
    assert!(!with.contains("UG(") && !with_server.contains("MOTE_GEO"), "{with_server}");
}
