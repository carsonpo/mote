//! Signing in by another service's word: the calls the back end's own code makes
//! accounts with (`auth.create`, `auth.setEmail`, `auth.verified`, `auth.setVerified`), `go`
//! with a whole address, and that the Google extension (`extensions/google`), which is
//! ordinary Mote, compiles as a program takes it.

use crate::build::{compile_str, compile_str_built};

/// The page, and the back end's module.
fn ok(src: &str) -> (String, String) {
    match compile_str_built(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// What is said of a source that is refused: each message with its fix.
fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// The extension as one source: its two files, without the line that takes one from the other.
fn google() -> String {
    let oauth = include_str!("../../extensions/oauth/oauth.mote");
    let google = include_str!("../../extensions/google/google.mote").replace("use \"../oauth/oauth.mote\"\n", "");
    format!("{oauth}\n{google}\n")
}

#[test]
fn an_account_is_made_and_marked_by_the_back_ends_own_code() {
    let (page, server) = ok("state s = \"\"\nserver fn invite(email: string): string requires signedIn\n  let u = auth.create(email)?\n  auth.setVerified(u.id)?\n  auth.setVerified(u.id, false)?\n  auth.setEmail(u.id, email)?\n  let proven = auth.verified(u.id)?\n  return proven ? u.email : u.id\naction ask\n  s = invite(\"a@b.c\")?\nbutton \"x\" press=ask\ntext s\n");
    for call in [
        "(await AUCR($email))",
        "(await AUVS($u.id))",
        "(await AUVS($u.id,false))",
        "(await AUSE($u.id,$email))",
        "(await AUVQ($u.id))",
    ] {
        assert!(server.contains(call), "{call}\n{server}");
    }
    // The runtime has them, and answers no call of a page's by their names.
    for part in ["AUCR=", "AUSE=", "AUVQ=", "AUVS=", "create table if not exists proven"] {
        assert!(server.contains(part), "{part}");
    }
    for name in ["auth.create", "auth.setEmail", "auth.verified", "auth.setVerified"] {
        assert!(!server.contains(&format!("\"{name}\"")), "{name} is a call a page can make");
        assert!(!page.contains(name), "{name}");
    }
}

#[test]
fn they_are_the_back_ends_alone_and_say_what_they_take() {
    for call in [
        "auth.create(\"a@b.c\")",
        "auth.setEmail(\"id\", \"a@b.c\")",
        "auth.verified(\"id\")",
        "auth.setVerified(\"id\")",
        "auth.create()",
        "auth.limit(\"ada@b.c\")",
    ] {
        let no = said(&format!("action go1\n  let x = {call}?\n  log(x)\nbutton \"x\" press=go1\n"));
        assert!(
            no.contains("H092]") && no.contains("is the back end's: it does not ask who is calling"),
            "{call}: {no}"
        );
    }
    let wrong = |body: &str| {
        said(&format!("server fn f(id: string): string requires signedIn\n{body}\n  return id\ntext \"x\"\n"))
    };
    // (`auth.create()` is an account with no address; `auth.setEmail(id, none)` takes one away;
    // `auth.limit(key)` counts a try of the program's own sign-in.)
    assert_eq!(wrong("  auth.create()?\n  auth.setEmail(id, none)?\n  auth.limit(id)?"), "");
    assert!(wrong("  auth.create(id, id)?").contains("H064]: `auth.create` takes an email, or nothing"));
    assert!(wrong("  auth.create(id, id)?").contains("auth.create(email): a new account with no password"));
    assert!(wrong("  auth.create(1)?").contains("error["));
    assert!(wrong("  auth.setEmail(id)?").contains("H064]: `auth.setEmail` takes someone's id and an email"));
    assert!(wrong("  auth.setEmail(id, 1)?").contains("error["));
    assert!(wrong("  auth.limit()?").contains("H064]: `auth.limit` takes what the try is for"));
    assert!(wrong("  auth.verified()?").contains("H064]: `auth.verified` takes someone's id"));
    assert!(
        wrong("  auth.setVerified()?").contains("H064]: `auth.setVerified` takes someone's id, and perhaps yes or no")
    );
    assert!(wrong("  auth.setVerified(id, \"yes\")?").contains("whether the address is theirs"));
    assert!(wrong("  auth.verify(id)?").contains("create, setEmail, verified, setVerified"));
    // An account made with no password is not a password given away: nothing to return but who.
    assert!(wrong("  let made = auth.create(id)?\n  log(made.hash)").contains("H063]"));
}

#[test]
fn go_with_a_whole_address_leaves_the_page() {
    let (page, _) = ok("action out\n  go(route.origin + \"/auth/google/start\")\naction about\n  go(\"/about\")\nbutton \"a\" press=out\nbutton \"b\" press=about\nroute \"/about\"\n  text \"About\"\n");
    assert!(page.contains("(a=>/^[a-z][a-z0-9+.-]*:\\/\\//i.test(a)?location.assign(a):(location.hash=a))"), "{page}");
}

#[test]
fn the_google_extension_is_ordinary_mote() {
    let app = format!(
        "{}\nstate who = \"\"\ntask me\n  who = (auth.me() else none)?.email ?? \"\"\ncolumn\n  text who\n  GoogleButton\n  button \"Continue with Google\" press=googleSignIn\n  button \"Orders\" press=googleSignInTo(\"/orders\")\n  button \"Connect\" press=googleConnect\n",
        google()
    );
    assert_eq!(said(&app), "", "the extension compiles with nothing said, warnings among them");
    let (page, server) = ok(&app);
    // Two routes, each limited by address; the secret is one the back end does not start without.
    assert!(
        server.contains("\"GET\",\"/auth/google/start\"") && server.contains("\"GET\",\"/auth/google/callback\""),
        "{server}"
    );
    assert_eq!(server.matches("{l:[30,60,\"ip\"]}").count(), 2, "the routes' limits\n{server}");
    assert!(server.contains("GOOGLE_CLIENT_SECRET"));
    // The page has the button (a link to the start route) and nothing of the flow. (What it
    // says of the models, for agents, is their names and fields, and that no call reaches them.)
    assert!(page.contains("/auth/google/start?to="), "{page}");
    assert!(
        page.contains("{\"name\":\"OidcLink\",\"kept\":\"the back end\"") && page.contains("\"calls\":[]"),
        "{page}"
    );
    for inside in ["OidcLink.", "oauthFinish", "client_secret", "code_verifier", "GOOGLE_CLIENT", "id_token"] {
        assert!(!page.contains(inside), "{inside} is in the page");
    }
    // No page can reach its models, and its door for connecting asks for a session.
    for call in ["\"OidcLink.find\"", "\"OidcPending.find\"", "\"OidcSignIn.add\"", "\"OidcCache.get\""] {
        assert!(!server.contains(call), "{call}");
    }
    assert!(server.contains("\"googleConnectHandle\":[") && server.contains("\"googleProfile\":["));
}

#[test]
fn a_program_says_who_may_come_in_with_a_hook_of_its_own() {
    let app = format!(
        "{}\nserver before OidcSignIn.add(who)\n  if !who.email.endsWith(\"@shop.example\") fail(\"Only people of the shop sign in here.\")?\nGoogleButton to=\"/orders\" label=\"Sign in with Google\"\nroute \"/orders\"\n  text \"Orders\"\n",
        google()
    );
    assert_eq!(said(&app), "");
    let (_, server) = ok(&app);
    assert!(server.contains("Only people of the shop sign in here."));
}
