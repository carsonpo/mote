//! Who may do what: `mote check --access`. Each reading of a rule, each door, and
//! each thing found worth a look, on small programs; then the whole of tests/check_access/app.mote,
//! which tests/check_access.real.mjs also runs through the command itself, beside examples/slick.

use crate::access::survey;
use crate::api::{parse, Json};
use crate::build::compile_str;

const CLUB: &str = include_str!("../../tests/check_access/app.mote");

fn report(src: &str) -> crate::access::Report {
    let o = match compile_str(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    };
    let schema = o.models.as_ref().map(|m| m.schema.clone()).unwrap_or_default();
    survey(o.program.as_ref().expect("a back end"), &schema, &o.sources, "page.mote")
}

fn text(src: &str) -> String {
    report(src).text(None)
}

/// The part of a report under "WORTH A LOOK".
fn looks(src: &str) -> String {
    let all = text(src);
    all[all.find("WORTH A LOOK").expect("the list")..].to_string()
}

/// One model's block of the table.
fn block(all: &str, model: &str) -> String {
    let from = all.find(&format!("\n{model}  (")).unwrap_or_else(|| panic!("no block for {model} in:\n{all}"));
    let rest = &all[from + 1..];
    rest[..rest.find("\n\n").unwrap_or(rest.len())].to_string()
}

const PAGE: &str = "action go\n  log(1)\nbutton \"go\" press=go\n";

/// (Lines are wrapped: what is looked for is found whatever the breaks.)
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has(all: &str, want: &str) {
    assert!(flat(all).contains(&flat(want)), "expected `{want}` in:\n{all}");
}

fn lacks(all: &str, not: &str) {
    assert!(!flat(all).contains(&flat(not)), "did not expect `{not}` in:\n{all}");
}

#[test]
fn a_rule_is_read_in_words() {
    let src = format!(
        "model Member\n  id: id = me\n  name: string\n  read anyone\n  add if me != none\n  change name if id == me\n\
         model Room\n  name: string\n  owner: Member = me\n  open: bool = false\n  read if open || owner == me\n  add if me == none\n  remove if owner != me\n\
         model Seat\n  room: Room cascade\n  who: id = me\n  role: string = \"member\"\n  read if exists(Seat, {{room: room, who: me}})\n  \
         add if exists(Seat, {{room: room, who: me, role: \"owner\"}}) || exists(Seat, {{room: room, who: me, role: \"admin\"}})\n  \
         change role if room.owner == me then role in [\"member\", \"admin\"]\n  remove if !(who == me) && exists(Room, {{id: room, open: true}})\n{PAGE}"
    );
    let all = text(&src);
    let member = block(&all, "Member");
    has(&member, "read    anyone\n            = anyone, signed in or not");
    has(&member, "add     if me != none\n            = anyone signed in");
    has(&member, "a page's add gives any field but: id");
    has(&member, "change  name\n          if id == me\n            = the row's own `id`");
    has(&member, "remove: closed to the page");
    let room = block(&all, "Room");
    has(&room, "= anyone (nothing here asks who), when open\n           or the row's own `owner`");
    has(&room, "= only someone not signed in");
    has(&room, "= anyone but the row's own `owner`");
    let seat = block(&all, "Seat");
    // (No rule tests `role` here, so its absence is said; two tests that differ in one value are one.)
    has(&seat, "= whoever has a `Seat` row (who: me) with room: this row's [not tested here: role]");
    has(&seat, "= whoever has a `Seat` row (who: me) with room: this row's, role: \"owner\" or \"admin\"");
    has(&seat, "= the `owner` of the row's `room`");
    has(&seat, "if room.owner == me then role in [\"member\", \"admin\"]");
    has(&seat, "and the row as it would become: anyone (nothing here asks who), when role in [\"member\", \"admin\"]");
    has(&seat, "= anyone but the row's own `who`, when a row of `Room` exists with id: this row's room, open: true");
    has(&seat, "no rule names (so no page changes): room, who");
}

#[test]
fn fields_say_what_a_page_is_given_and_gives() {
    let src = format!(
        "model Member\n  id: id = me\n  name: string\n  read anyone\n  add if me != none\n\
         model Note\n  by: Member = me\n  text: string\n  token: string = \"\" hidden\n  mine: id = me private\n  photo: file?\n  read anyone\n  add if me != none\n\
         model Log\n  what: string\n\
         model Price\n  cents: int\n  read anyone\n  write if me != none\nreadonly Price\n\
         local model Draft\n  text: string = \"\"\n{PAGE}"
    );
    let all = text(&src);
    let note = block(&all, "Note");
    has(&note, "by (→ Member, = me) · text · token (hidden) · mine (= me, private) · photo (file)");
    has(&note, "a page's add gives any field but: by, token, mine");
    has(&note, "file    photo: GET /file/Note/<id>/photo, for whoever may read the row");
    has(&block(&all, "Log"), "read, add, change, remove: closed to the page");
    // (`readonly`: the writes its declaration opens are not this program's.)
    let price = block(&all, "Price");
    has(&price, "readonly: this program only reads it");
    has(&price, "add, change, remove: not this program's to do, or closed to the page");
    lacks(&price, "if me != none");
    has(&all, "kept in each browser, the page's own (no rules): Draft");
    has(&all, "GET /file/Note/<id>/photo\n      whoever may read the `Note` row");
    has(&all, "POST /file\n      who is signed in");
}

#[test]
fn calls_say_who_may_and_what_they_touch() {
    let all = text(CLUB);
    has(&all, "saveBadge(club: string, label: string): string   requires signedIn   (line 104)\n      writes Badge, Log · reads Seat · 2 `fail`");
    // (`seatOf` is a plain fn: what it reads is the fn's that calls it.)
    has(&all, "join(code: string): string   no requires: OPEN TO ANYONE ON THE INTERNET");
    has(&all, "writes Seat · reads Invite · 1 `fail` · emit · asks who is calling (auth.me)");
    has(
        &all,
        "ping(): number   no requires: OPEN TO ANYONE ON THE INTERNET   (line 122)\n      never asks who is calling",
    );
    has(&all, "live mine(): Note[]   requires signedIn   (line 125)\n      reads Note (as me)");
    has(&all, "receive(k: Kitchen): string   requires peer: other back ends only");
    has(&all, "send(k: Kitchen): string   requires signedIn   (line 128)\n      calls `takeKitchen` on another back end, notify.send");
    has(&all, "takeKitchen at env(\"SHOP_URL\")   called by send");
    has(&all, "10 models · 6 calls · 2 open to anyone on the internet · 1 route");
    // Under the models: who of the back end writes and reads each, and its hooks.
    has(&block(&all, "Note"), "hooks   before add (line 98, can refuse) · after remove (line 101)");
    has(&block(&all, "Note"), "read by    mine (as me)");
    has(
        &block(&all, "Log"),
        "written by after Note.remove, saveBadge, receive, POST /hooks/:code, server start, server every 60000",
    );
}

#[test]
fn routes_rooms_and_the_runtimes_own_doors() {
    let all = text(CLUB);
    has(&all, "ROUTES\n  POST /hooks/:code   no session assumed: anyone who reaches the address   (line 136)\n      writes Log · reads Invite");
    has(&all, "CALL ROOMS\n  server call   (line 142)\n      reads Seat");
    has(&all, "THE BACK END'S OWN WORK  (no door: nobody calls these)\n  server start");
    has(&all, "auth.signUp(email, password) · auth.signIn(email, password) · auth.signOut() · auth.me()\n      anyone");
    has(&all, "notify.register · notify.devices · notify.forget · notify.inbox · notify.read\n      who is signed in");
    has(&all, "every open page, signed in or not, hears: \"joined\"");
    has(&all, "rtc.join(room)\n      a call's room: `server call` (line 142) says who may be in one");
    has(&all, "a `requires peer` fn\n      only a back end that signs with MOTE_PEER_SECRET");
    // A program that uses rooms and declares no guard: every room is refused, and that is said.
    let src = "state call: call? = none\nserver fn hi(): number\n  return 1\naction go\n  call = rtc.join(\"a\", {audio: true})?\n  log(hi()?)\nbutton \"go\" press=go\n";
    has(&text(src), "no `server call` is declared, so every room is refused");
}

#[test]
fn a_program_where_nobody_signs_in_has_no_open_calls() {
    let src = "model Note\n  text: string\n  read anyone\n  add anyone\nserver fn hi(): number\n  return Note.count({})?\naction go\n  log(hi()?)\n  Note.add({text: \"a\"})?\nbutton \"go\" press=go\n";
    let all = text(src);
    has(&all, "Nobody signs in here (the program does not use `auth`): every caller is anyone.");
    has(&all, "hi(): number   no requires   (line 5)");
    lacks(&all, "OPEN TO ANYONE");
    lacks(&all, "with no `requires`, in a program where people sign in");
    has(&all, "POST /rpc/<Model>.<operation>");
}

#[test]
fn worth_a_look_a_write_past_a_server_fn() {
    let all = looks(CLUB);
    has(&all, "`Badge`: a page may write it directly, past the `server fn` that writes it");
    has(&all, "`saveBadge` (requires signedIn, line 104) does it for the page, and around the write: 2 `fail` checks; writes Log");
    has(&all, "no page code of this program asks for `Badge.add` itself");
    has(&all, "`Badge` has no `before` hook");
    // Not said of a model whose rule is for one's own rows (a fn that clears them up is no guard),
    // nor where the fn asks as the caller, nor of a fn only other back ends call.
    let own = format!(
        "model Member\n  id: id = me\n  read anyone\n  add if me != none\n\
         model Mark\n  who: Member = me\n  n: int = 0\n  read anyone\n  add if me != none\n  remove if who == me\n\
         model Card\n  owner: Member = me\n  read anyone\n  add if me != none\n  remove if exists(Member, {{id: me}})\n\
         server fn clear(who: string): number requires signedIn\n  return Mark.del({{who}})?\n\
         server fn drop(id: string): number requires signedIn\n  return Card.as(me).del(id)?\n\
         server fn sweep(id: string): number requires peer\n  return Card.del(id)?\n{PAGE}"
    );
    lacks(&looks(&own), "past the `server fn`");
    // Where the page does ask for the operation itself, it is one line among the rest.
    let both = format!(
        "model Member\n  id: id = me\n  read anyone\n  add if me != none\n\
         model Card\n  title: string\n  read anyone\n  add if exists(Member, {{id: me}})\n\
         server fn bring(title: string): string requires signedIn\n  return Card.add({{title}})?.id\n\
         action go\n  Card.add({{title: \"a\"}})?\n  log(bring(\"b\")?)\nbutton \"go\" press=go\n"
    );
    let said = looks(&both);
    lacks(&said, "past the `server fn`");
    has(&said, "written by a page directly and by `server fn`s too (the fn's own checks are not the rule's)\n     Card.add (bring)");
}

#[test]
fn worth_a_look_a_secret_more_may_read_than_write() {
    let all = looks(CLUB);
    has(&all, "`Invite.code` is sent to everyone who may read the row");
    has(&all, "`join`, `POST /hooks/:code` find the `Invite` row by `code` alone, from a value the caller sends");
    has(&all, "none of its write rules (Invite.remove) admits all of those readers");
    has(&all, "page code reads a `.code` in 1 place");
    // By its name alone; and what `hidden` would do, where no page reads it.
    let named = format!(
        "model Member\n  id: id = me\n  read anyone\n  add if me != none\n\
         model Hook\n  owner: Member = me\n  apiToken: string = \"\"\n  key: string = \"\"\n  read if exists(Member, {{id: me}})\n  change key if owner == me\n{PAGE}"
    );
    let said = looks(&named);
    has(&said, "`Hook.apiToken` is sent to everyone who may read the row");
    has(&said, "its name says a secret (`apiToken`); nothing here finds a row by it");
    has(&said, "no page code of this program reads a `.apiToken`: `hidden` would keep it from every page");
    // (A `key` alone is anything.)
    lacks(&said, "`Hook.key`");
    // Not said where each row is its reader's own, where the field is hidden, or where every
    // reader may write the row anyway.
    for rules in [
        "  token: string = \"\"\n  read if owner == me",
        "  token: string = \"\" hidden\n  read anyone",
        "  token: string = \"\"\n  read, change if exists(Member, {id: me})",
    ] {
        let quiet =
            format!("model Member\n  id: id = me\n  read anyone\n  add if me != none\nmodel Hook\n  owner: Member = me\n{rules}\n{PAGE}");
        lacks(&looks(&quiet), "is sent to everyone");
    }
}

#[test]
fn worth_a_look_membership_alone_and_with_more() {
    let all = looks(CLUB);
    has(&all, "`exists(Seat, {who: me, …})` alone decides some writes, and not others");
    has(&all, "it is all that is asked of who, for: Note.change (text) · Note.remove");
    has(&all, "the same row with guest: false: Note.add");
    has(&all, "the same row with role: \"owner\" or \"admin\": Badge.add, Badge.change, Badge.remove");
    has(&all, "so the first group never asks about `Seat.guest`, `Seat.role`");
    has(&all, "nor about who made the row, which it says (`Note.by`)");
    // A second model's row that asks more than the program's other tests of that model do (the
    // shape of Slick's guests): said. One that asks only what every test of it asks: not.
    let two = |extra: &str| {
        format!(
            "model Member\n  space: string\n  user: id = me\n  active: bool = true\n  guest: bool = false\n  read anyone\n\
             model Seat\n  room: string\n  user: id = me\n  active: bool = true\n  read anyone\n\
             model Pin\n  space: string\n  room: string\n  by: id = me\n  read if exists(Member, {{space: space, user: me, active: true}})\n  remove if exists(Seat, {{room: room, user: me, active: true}})\n\
             model Room\n  space: string\n  name: string\n  read anyone\n  \
             change name if exists(Seat, {{room: id, user: me, active: true}}) && exists(Member, {{space: space, user: me, active: true{extra}}})\n{PAGE}"
        )
    };
    let said = looks(&two(", guest: false"));
    has(&said, "`exists(Seat, {user: me, …, active: true})` alone decides some writes, and not others");
    has(&said, "it is all that is asked of who, for: Pin.remove");
    has(&said, "and exists(Member, {user: me, …, active: true, guest: false}): Room.change (name)");
    has(&said, "so the first group never asks about `Member.guest`");
    lacks(&looks(&two("")), "alone decides some writes");
}

#[test]
fn worth_a_look_wider_writes_and_constant_rules() {
    let all = looks(CLUB);
    has(&all, "`Rule.remove`: more people may remove a row than may add one\n     add `if club.owner == me` (line 65)\n     remove `if me != none` (line 66)");
    // (What a look at membership has named is not said a second time.)
    lacks(&all, "`Note.change (text)`: more people may change a row than may add one");
    has(&all, "`Board.add` passes for anyone, signed in or not\n     `anyone` (line 73)");
    has(&all, "`Board.change (text)` can never pass: its tests cannot hold together, so it is closed to the page");
    has(&all, "`Board.remove` passes for anyone, signed in or not\n     `if me != none || me == none` (line 75)");
    // The usual shape is not said: whoever is signed in adds, and each removes their own.
    let usual = format!(
        "model Member\n  id: id = me\n  read anyone\n  add if me != none\nmodel Card\n  owner: Member = me\n  read anyone\n  add if me != none\n  change, remove if owner == me\n{PAGE}"
    );
    let said = looks(&usual);
    lacks(&said, "more people may");
    lacks(&said, "passes for anyone");
    has(&said, "WORTH A LOOK (1)");
    has(&said, "open to a page by a rule, and asked for by no page code of this program");
}

#[test]
fn worth_a_look_open_calls_routes_and_events() {
    let all = looks(CLUB);
    has(&all, "2 `server fn`s with no `requires`, in a program where people sign in");
    has(&all, "these never ask who is calling, and take nothing named as a secret:\n       `ping()` (line 122): touches no model");
    has(&all, "these ask who is calling in their own body (`auth.me`, `T.as(me)`): `join` (line 114)");
    has(&all, "the route `POST /hooks/:code` writes Log and assumes no session");
    has(&all, "it finds a row by `Invite.code`");
    has(&all, "`emit` reaches every open page, signed in or not\n     \"joined\": sent by `join`");
    // A fn that takes a secret says so: it is listed apart.
    let keyed = "model Member\n  id: id = me\n  read anyone\n  add if me != none\nmodel Log\n  what: string\n\
                 server fn hook(secret: string, what: string): number\n  if secret != env(\"S\") fail(\"refused\")?\n  Log.add({what})?\n  return 1\naction go\n  log(1)\nbutton \"go\" press=go\n";
    has(&looks(keyed), "these take a parameter named as a secret, and what they do with it is in their body: `hook` (`secret`, line 7)");
}

#[test]
fn worth_a_look_doors_no_page_uses() {
    let all = looks(CLUB);
    has(&all, "open to a page by a rule, and asked for by no page code of this program");
    has(&all, "Member: change · Seat: add, remove · Club: remove · Invite: remove · Badge: add, change, remove · Board: change, remove");
    // (A `read` the page uses through `with`, or that a row it writes points at, is used.)
    let with = "model Member\n  id: id = me\n  name: string\n  read anyone\n  add if me != none\n\
                model Note\n  from: Member = me\n  text: string\n  read anyone\n\
                live notes = Note.find({}, {with: [\"from\"]}) else []\naction go\n  Member.add({name: \"a\"})?\ntext `${notes.length}`\nbutton \"go\" press=go\n";
    lacks(&looks(with), "asked for by no page code");
}

#[test]
fn the_report_as_data_and_for_one_name() {
    let r = report(CLUB);
    let j = parse(&r.json(None)).expect("the report as JSON");
    assert_eq!(j.get("auth"), &Json::Bool(true));
    assert_eq!(j.get("open_calls"), &Json::Num("2".into()));
    assert_eq!(j.get("models").arr().len(), 10);
    let note = j.get("models").arr().iter().find(|m| m.get("name").str() == "Note").expect("Note");
    let add = note.get("rules").arr().iter().find(|r| r.get("op").str() == "add").expect("its add");
    assert_eq!(add.get("rule").str(), "if exists(Seat, {club: club, who: me, guest: false})");
    assert_eq!(
        add.get("admits").arr()[0].str(),
        "whoever has a `Seat` row (who: me) with club: this row's, guest: false [not tested here: role]"
    );
    assert_eq!(add.get("asked_by_page"), &Json::Bool(true));
    assert_eq!(note.get("add_never_gives").arr().len(), 2);
    assert_eq!(note.get("files").arr()[0].get("path").str(), "GET /file/Note/<id>/photo");
    let join = j.get("calls").arr().iter().find(|c| c.get("name").str() == "join").expect("join");
    assert_eq!(join.get("requires"), &Json::Null);
    assert_eq!(join.get("open"), &Json::Bool(true));
    assert_eq!(join.get("writes").arr()[0].get("model").str(), "Seat");
    assert_eq!(join.get("asks_who"), &Json::Bool(true));
    assert_eq!(j.get("routes").arr()[0].get("name").str(), "POST /hooks/:code");
    assert_eq!(j.get("rooms").arr().len(), 1);
    assert_eq!(j.get("externs").arr()[0].get("called_by").arr()[0].str(), "send");
    let kinds: Vec<&str> = j.get("worth_a_look").arr().iter().map(|l| l.get("kind").str()).collect();
    for kind in
        ["past-a-fn", "secret", "membership", "wider-write", "constant", "open-call", "route-writes", "emit", "unused"]
    {
        assert!(kinds.contains(&kind), "no `{kind}` among {kinds:?}");
    }
    // One model: its block, and what is worth a look about it alone.
    assert!(r.has("Invite") && r.has("join") && !r.has("Nope"));
    let one = r.text(Some("Invite"));
    assert!(one.starts_with("Invite  (line 33)"), "{one}");
    has(&one, "Worth a look (2)");
    has(&one, "`Invite.code` is sent to everyone who may read the row");
    has(&one, "asked for by no page code of this program\n     Invite: remove\n");
    lacks(&one, "Badge");
    let call = r.text(Some("join"));
    assert!(call.starts_with("  join(code: string): string"), "{call}");
    let j = parse(&r.json(Some("Invite"))).expect("one model as JSON");
    assert_eq!(j.get("models").arr().len(), 1);
    assert_eq!(j.get("calls").arr().len(), 0);
}

#[test]
fn a_program_with_no_back_end_has_no_report() {
    let o = compile_str("state n = 0\nbutton \"go\" press={n += 1}\ntext `${n}`\n").ok().expect("compiles");
    assert!(o.program.is_none());
}

/// Every program the back end may run is named, with what runs it: the first word where the
/// command is written out, and that it is chosen as it runs where it is not.
#[test]
fn the_programs_a_back_end_may_run_are_listed() {
    let src = format!(
        "fn tool(): string\n  return proc.run([env(\"TOOL\")])?.out\n\
         server fn status(): string requires anyone\n  return proc.run([\"git\", \"status\"])?.out + tool()?\n\
         server every 3600000\n  let s = proc.start([\"ffmpeg\", \"-i\", \"a\"])?\n{PAGE}"
    );
    let all = text(&src);
    has(&all, "PROGRAMS IT MAY RUN");
    has(&all, "\"git\" run by status() (line 3)");
    has(&all, "\"ffmpeg\" run by server every 3600000");
    has(&all, "(a program chosen as it runs) run by status()");
    let json = report(&src).json(None);
    assert!(json.contains("{\"program\": \"git\", \"run_by\": [\"status() (line 3)\"]}"), "{json}");
    lacks(&text(&format!("server fn f(): number requires anyone\n  return 1\n{PAGE}")), "PROGRAMS IT MAY RUN");
}
