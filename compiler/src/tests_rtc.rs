//! Calls (`rtc.join`, a call's handle, `video of=`, `on rtc.message`, `server call`):
//! what is typed, what is written out on each side, and what is refused.

use crate::build::compile_str;

/// The page, and the back end's module.
fn ok(src: &str) -> (String, String) {
    match compile_str(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

const GUARD: &str = "server call(room: string): bool\n  let u = auth.me()?\n  return u != none\n";

/// A page in a call, with this in its `go` action (where `call` is the call).
fn page(body: &str) -> String {
    format!("{GUARD}state call: call? = none\naction join\n  call = rtc.join(\"den\", {{audio: true}})?\naction go\n  if call\n{body}\nbutton \"join\" press=join\nbutton \"go\" press=go\n")
}

#[test]
fn a_call_is_joined_shown_and_heard() {
    let src = format!(
        "{GUARD}state call: call? = none\nstate heard = \"\"\naction join\n  call = rtc.join(\"den\", {{audio: true, video: false, name: \"Ada\", levels: true}})?\naction leave\n  call?.leave()\n  call = none\non rtc.message(m: {{room: string, from: string, data: json}})\n  heard = m.from\nbutton \"join\" press=join\nbutton \"leave\" press=leave\ntext heard\nif call\n  video of=call.me\n  for p in call.peers key=p.id\n    text `${{p.name}} ${{p.user ?? \"\"}} ${{p.audio}} ${{p.level + 1}} ${{p.speaking}} ${{p.state}}`\n    video of=p\n    video of=p screen width=320\n"
    );
    let (page, server) = ok(&src);
    assert!(
        page.contains(
            "$call.v=(await RTCJ(\"den\",{\"audio\":true,\"video\":false,\"name\":\"Ada\",\"levels\":true}));"
        ),
        "{page}"
    );
    assert!(page.contains("$call.v?.leave();"), "{page}");
    // The picture of the page's own camera, of a peer's, and of a peer's screen.
    assert!(
        page.contains(",()=>$call.v.me,0);") && page.contains(",()=>$p.v,0);") && page.contains(",()=>$p.v,1);"),
        "{page}"
    );
    // What a peer sent is heard from the call, not from the back end's events.
    assert!(page.contains("RTCH($on$rtc$message$") && !page.contains("ON(\"rtc"), "{page}");
    // The back end: the rooms, and the program's word on who may be in one. The page has neither.
    assert!(server.contains("RTSG($call$guard);") && server.contains("async function $call$guard($room)"), "{server}");
    assert!(server.contains("RTSM=") && !page.contains("RTSM") && !page.contains("call$guard"), "{server}");
    // The guard is the runtime's to ask: it is not a call a page can make.
    assert!(!server.contains("\"call$guard\":[") && !server.contains("guard:["), "{server}");
}

#[test]
fn with_no_guard_the_back_end_has_rooms_and_lets_nobody_in() {
    let (page, server) =
        ok("state call: call? = none\naction join\n  call = rtc.join(\"den\")?\nbutton \"join\" press=join\n");
    assert!(page.contains("RTCJ(\"den\")"), "{page}");
    assert!(server.contains("RTSM=") && !server.contains("RTSG("), "{server}");
}

#[test]
fn a_call_s_own_calls_are_typed_and_those_that_wait_are_awaited() {
    let (p, _) = ok(&page(
        "    call.mute(call.me.audio)?\n    call.camera(!call.me.video)?\n    call.share()?\n    call.share(false)?\n    call.use({mic: \"a\", speaker: \"b\"})?\n    call.send({wave: 1})\n    call.send(\"hi\", call.peers[0].id)\n    let all = call.stats()?\n    log(all.map(s => s.audio + s.video + s.sent + s.rtt).join(), all.some(s => s.relay), call.room, call.state, call.error ?? \"\")\n    let d = rtc.devices()?\n    log(d.mics.map(m => m.label).join(), d.cameras.length, d.speakers[0].id)",
    ));
    assert!(p.contains("(await $call.v.mute($call.v.me.audio));(await $call.v.camera((!$call.v.me.video)));(await $call.v.share());(await $call.v.share(false));"), "{p}");
    assert!(p.contains("$call.v.send({\"wave\":1});") && p.contains("let $all=(await $call.v.stats());"), "{p}");
    assert!(p.contains("let $d=(await RTCD());"), "{p}");
    // What can fail meets `?` or `else`; a call has what it has, and each takes what it takes.
    assert!(said(&page("    call.mute(true)")).contains("H081]"));
    assert!(said(&page("    call.hangUp()")).contains("a call has room, peers, me, state, error, mute, camera"));
    assert!(said(&page("    call.mute(\"yes\")?")).contains("H067]"));
    assert!(said(&page("    call.camera(true, 2)?")).contains("H064]"));
    assert!(said(&page("    call.use({microphone: \"a\"})?")).contains("has no field `microphone`"));
    assert!(said(&page("    call.send()")).contains("H064]"));
    assert!(said(&page("    log(call.peers[0].volume)")).contains("H063]"));
    assert!(said(&page("    log(call.me.name * 2)")).contains("error[H"));
    // A peer is the call's to make: the page cannot write one, nor show anything else as one.
    assert!(said(&page("    log(1)\nvideo of={id: \"x\", name: \"y\"}")).contains("error[H"));
    assert!(said(&page("    log(1)\nvideo of=3")).contains("H067]"));
    assert!(said(&page("    log(1)\nif call\n  video of=call.me screen=\"yes\""))
        .contains("`screen` on a `video of=` is written alone"));
}

#[test]
fn joining_is_typed() {
    let join = |call: &str| format!("{GUARD}action go\n  let c = {call}\n  log(c.room)\nbutton \"go\" press=go\n");
    ok(&join("rtc.join(\"den\", {video: true, mic: \"m\", camera: \"c\", speaker: \"s\"})?"));
    assert!(said(&join("rtc.join()?")).contains("H064]: `rtc.join` takes a room"));
    assert!(said(&join("rtc.join(7)?")).contains("H067]"));
    assert!(said(&join("rtc.join(\"den\", {audio: 1})?")).contains("H067]"));
    assert!(said(&join("rtc.join(\"den\", {sound: true})?")).contains("has no field `sound`"));
    // A key the connections are proved with, and only relays.
    ok(&join("rtc.join(\"den\", {verify: bytes(\"sixteen bytes or more\"), relay: true})?"));
    assert!(said(&join("rtc.join(\"den\", {verify: \"a text\"})?")).contains("H067]"));
    assert!(said(&join("rtc.join(\"den\", {relay: \"yes\"})?")).contains("H067]"));
    let peer = "rtc.join(\"den\", {verify: bytes(\"sixteen bytes or more\")})?\n  for p in c.peers\n    log(p.verified, p.error ?? \"\", p.fingerprints.local, p.fingerprints.remote)";
    ok(&join(peer));
    assert!(said(&join("rtc.join(\"den\")")).contains("H081]"), "it can fail");
    assert!(said(&join("rtc.call(\"den\")?")).contains("rtc has join, devices, rings, decline"));
    // Ringing: offered from a call, followed in `call.rings`; heard in `rtc.rings()`, turned down with `rtc.decline`.
    ok(&join("rtc.join(\"den\")?\n  c.ring([\"u1\", \"u2\"])\n  log(c.rings.map(r => `${r.user} ${r.state} ${r.at}`).join())"));
    assert!(said(&join("rtc.join(\"den\")?\n  c.ring(\"u1\")")).contains("H067]"));
    let (page, _) = ok(&format!("{GUARD}action no(id: string)\n  rtc.decline(id)\nfor r in rtc.rings() key=r.id\n  text `${{r.name}} ${{r.from ?? \"\"}} ${{r.room}} ${{r.at}}`\n  button \"no\" press=no(r.id)\n"));
    assert!(page.contains("RTCR()") && page.contains("RTCN($id)") && !page.contains("await RTCN"), "{page}");
    assert!(said(&format!("{GUARD}action no\n  rtc.decline()\nbutton \"no\" press=no\n")).contains("H064]"));
    // It waits: not in a binding.
    assert!(said(&format!("{GUARD}text rtc.join(\"den\")?.room\n")).contains("error[H"));
    // And it is the page's: the back end has no microphone.
    let no = said(&format!("{GUARD}server fn f(): string\n  let c = rtc.join(\"den\")?\n  return c.room\naction go\n  log(f()?)\nbutton \"go\" press=go\n"));
    assert!(no.contains("H091]"), "{no}");
}

#[test]
fn the_guard_and_the_listener_have_one_shape() {
    let with = |guard: &str| {
        format!("{guard}action go\n  let c = rtc.join(\"den\")?\n  log(c.room)\nbutton \"go\" press=go\n")
    };
    ok(&with("server call(room: string): bool = room == \"lobby\"\n"));
    for wrong in [
        "server call(room: number): bool\n  return true\n",
        "server call(room: string): string\n  return room\n",
        "server call(room: string, who: string): bool\n  return true\n",
        "server call(): bool\n  return true\n",
        "server call(room: string)\n  return true\n",
    ] {
        let no = said(&with(wrong));
        assert!(
            no.contains("H116]: `server call` takes the room") && no.contains("server call(room: string): bool"),
            "{wrong}: {no}"
        );
    }
    assert!(said(&with(&format!("{GUARD}{GUARD}"))).contains("H116]: there is one `server call`"));
    // It runs on the back end: it cannot read the page's state.
    assert!(said(&with("state open = true\nserver call(room: string): bool\n  return open\n")).contains("error[H"));
    // A `server fn` named call is still a fn of the program's.
    ok("server fn call(room: string): bool\n  return true\naction go\n  log(call(\"x\")?)\nbutton \"go\" press=go\n");
    let hears = |params: &str| format!("{GUARD}state n = 0\non rtc.message({params})\n  n += 1\ntext `${{n}}`\n");
    ok(&hears("m: {room: string, from: string, data: json}"));
    ok(&hears("m: {from: string, data: {x: number}}"));
    assert!(said(&hears("m: number")).contains("H116]: `on rtc.message` is handed"));
    assert!(said(&hears("a: string, b: string")).contains("H116]"));
    // An event of the back end's named `rtc` is still an event.
    let (page, _) = ok("state n = 0\nserver fn f(): number\n  emit(\"rtc\", 1)\n  return 1\non rtc(e: number)\n  n = e\naction go\n  f()?\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(page.contains("ON(\"rtc\","), "{page}");
}

#[test]
fn a_ring_goes_to_devices_where_the_pages_show_rings_and_the_program_notifies() {
    let shows = "state call: call? = none\nstate heard = \"\"\naction join\n  call = rtc.join(\"den\")?\naction ring\n  call?.ring([\"b\"], {url: \"/#/call/den\"})\naction enable\n  notify.enable()?\non rtc.answer(r: {id: string, room: string, from: string, name: string})\n  heard = r.room\nbutton \"join\" press=join\nbutton \"ring\" press=ring\nbutton \"enable\" press=enable\nfor r in rtc.rings() key=r.id\n  text r.name\ntext heard\n";
    let (html, server) = ok(&format!("{GUARD}{shows}"));
    assert!(html.contains("RTCA($on$rtc$answer$"), "{html}");
    assert!(
        server.contains("\"rtc.decline\":[RTSD,[\"s\"],[\"id\"],\"signedIn\"]") && server.contains("RTSPU"),
        "{server}"
    );
    // Without notifications, a ring is the open line's alone: no push, no call of the runtime's.
    let (_, server) = ok(&format!("{GUARD}{}", shows.replace("notify.enable()?", "log(1)")));
    assert!(!server.contains("rtc.decline") && !server.contains("function RTSPU"), "{server}");
    // The service worker shows a ring with its buttons only then.
    let with = |rings| {
        let more = crate::pwa::More { rings, ..Default::default() };
        crate::pwa::service_worker("Rings", "b", &[], true, false, &more)
    };
    assert!(with(true).contains("mote-ring:") && with(true).contains("/rpc/rtc.decline"));
    assert!(!with(false).contains("mote-ring"));
    // What `on rtc.answer` is handed, and what a ring is offered with.
    let hears = |params: &str| format!("{GUARD}state n = 0\non rtc.answer({params})\n  n += 1\ntext `${{n}}`\n");
    ok(&hears("r: {id: string, room: string, from: string, name: string}"));
    ok(&hears("r: {room: string}"));
    assert!(said(&hears("r: number")).contains("H116]: `on rtc.answer` is handed"));
    assert!(said(&page("    call?.ring([\"b\"], {url: 3})")).contains("error[H"));
    assert!(said(&page("    call?.ring([\"b\"], {url: \"/x\"}, 1)")).contains("H064]"));
}

#[test]
fn rooms_go_across_back_ends_only_where_there_are_models() {
    let join = format!("{GUARD}state call: call? = none\naction join\n  call = rtc.join(\"den\", {{audio: true}})?\nbutton \"join\" press=join\n");
    // (No models: the rooms are the one back end's, and nothing of Postgres's rooms is carried.)
    let (_, alone) = ok(&join);
    assert!(alone.contains("\"rtc\"") && !alone.contains("mote_rtc_member"), "{alone}");
    // With models, which MOTE_SQL may keep in Postgres: the rooms' table and the notes between back ends.
    let (_, shared) = ok(&format!("model Mark\n  text: string\n{join}"));
    assert!(
        shared.contains("mote_rtc_member") && shared.contains("mote_rtc_note") && shared.contains("pg_notify"),
        "{shared}"
    );
}
