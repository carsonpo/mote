//! Usage over the open line, and autocapture: `app … usage=on autocapture=on` (`usage.rs`).
//! A page with usage on keeps the line (/live) whether or not it keeps a `live` value, and
//! its back end answers it; with usage off, neither has any of it.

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

fn app(line: &str) -> String {
    format!("{line}\nstate n = 0\nserver on usage(batch)\n  log(batch.length)\naction bump\n  n += 1\nbutton \"Bump\" press=bump\n")
}

#[test]
fn autocapture_on_is_said_to_the_page() {
    let (page, _) = ok(&app("app \"Shop\" usage=on autocapture=on"));
    assert!(page.contains("UG(0,0,0,0,0,1,10,1);"), "{page}");
    let (page, _) = ok(&app("app \"Shop\" usage=on autocapture=off"));
    assert!(page.contains("UG(0,0,0,0,0,1,10,0);"), "{page}");
    let (page, _) = ok(&app("app \"Shop\" usage=on"));
    assert!(page.contains("UG(0,0,0,0,0,1,10,0);"), "{page}");
}

#[test]
fn with_usage_on_the_page_keeps_the_open_line_and_the_back_end_answers_it() {
    // (No `live` value, no event: the line is usage's.)
    let (page, server) = ok(&app("app \"Shop\" usage=on"));
    assert!(page.contains("\"/live\""), "{page}");
    assert!(server.contains("LVW=("), "{server}");
}

#[test]
fn with_usage_off_autocapture_is_nothing_and_there_is_no_line() {
    let (page, server) = ok(&app("app \"Shop\" autocapture=on"));
    assert!(!page.contains("UG(") && !page.contains("\"/live\"") && !page.contains("MutationObserver"), "{page}");
    assert!(!server.contains("LVW=("), "{server}");
}

#[test]
fn autocapture_is_on_or_off() {
    let s = said(&app("app \"Shop\" usage=on autocapture=clicks"));
    assert!(s.contains("H215") && s.contains("`autocapture` is on or off"), "{s}");
    assert!(s.contains("never their values"), "{s}");
}
