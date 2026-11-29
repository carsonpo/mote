//! What a large chat app asked of sound and of the page's own face, third batch: a microphone
//! recorded and measured (`mic.record`, `mic.meter`), an `audio` or `video` led from the page,
//! sounds with no element (`sound.play`), the title and the badge, and uploads that each say how
//! far they are (`files.sending`): what is typed, what is written out, and what is refused.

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

// ---- a microphone, recorded and measured

#[test]
fn a_microphone_is_recorded_into_bytes() {
    let page = ok("state rec: recording? = none\nstate size = 0\nstate peaks: number[] = []\naction record\n  rec = mic.record({levels: true, mime: \"audio/webm\"})?\naction stop\n  if rec\n    rec.pause()\n    rec.resume()\n    let clip = rec.stop()?\n    size = clip.bytes.length + clip.length\n    peaks = clip.peaks\n    log(clip.type)\naction drop\n  rec?.cancel()\nbutton \"record\" press=record\nbutton \"stop\" press=stop\nbutton \"drop\" press=drop\nif rec\n  text `${rec.state} ${rec.time + 1} ${rec.level * 100}`\n");
    assert!(page.contains("$rec.v=(await MRC({\"levels\":true,\"mime\":\"audio/webm\"}));"), "{page}");
    // `stop()` waits; pausing, going on and letting go do not.
    assert!(page.contains("$rec.v.pause();$rec.v.resume();let $clip=(await $rec.v.stop());"), "{page}");
    assert!(page.contains("$rec.v?.cancel();"), "{page}");
    // The part that records ships; the one that speaks and lists microphones does not.
    assert!(page.contains("MRC=") && !page.contains("SPL="), "{page}");
}

#[test]
fn a_microphone_is_measured_without_being_kept() {
    let page = ok("state ear: meter? = none\naction listen\n  ear = mic.meter({mic: \"abc\"})?\naction deaf\n  ear?.stop()\n  ear = none\nbutton \"listen\" press=listen\nbutton \"deaf\" press=deaf\ntext `${ear?.level ?? 0}`\n");
    assert!(page.contains("$ear.v=(await MMT({\"mic\":\"abc\"}));"), "{page}");
    assert!(page.contains("$ear.v?.stop();"), "{page}");
}

#[test]
fn what_a_recording_does_not_have_is_said() {
    let page =
        |body: &str| format!("state rec: recording? = none\naction go\n  if rec\n{body}\nbutton \"go\" press=go\n");
    let got = said(&page("    rec.finish()"));
    assert!(got.contains("error[H063]: a recording has no `finish`"), "{got}");
    assert!(got.contains("a recording has level, time, state, pause(), resume(), stop(), cancel()"), "{got}");
    let got = said(&page("    rec.pause(1)"));
    assert!(got.contains("error[H064]: a recording's `pause` takes nothing"), "{got}");
    let got = said(&page("    log(rec.loudness)"));
    assert!(got.contains("H063") && got.contains("loudness"), "{got}");
    let got = said("action go\n  let m = mic.meter()?\n  m.pause()\nbutton \"go\" press=go\n");
    assert!(got.contains("error[H063]: a meter has no `pause`") && got.contains("a meter has level, stop()"), "{got}");
    let got = said("action go\n  mic.tape()?\nbutton \"go\" press=go\n");
    assert!(got.contains("error[H063]: mic has no `tape`") && got.contains("mic has list, record, meter"), "{got}");
    let got = said("action go\n  mic.record({level: true})?\nbutton \"go\" press=go\n");
    assert!(got.contains("has no field `level` (did you mean `levels`?)"), "{got}");
    let got = said("action go\n  mic.record({}, 2)?\nbutton \"go\" press=go\n");
    assert!(got.contains("error[H064]: `mic.record` takes its options, or nothing"), "{got}");
    // Recording waits: not in a binding.
    let got = said("text `${mic.meter()}`\n");
    assert!(got.contains("H082"), "{got}");
}

// ---- an `audio` or a `video` led from the page

#[test]
fn an_audio_is_led_from_the_page() {
    let page = ok("state on = false\nstate pos = 0\nstate long = 0\nstate fast = 1\nstate ends = 0\naction over\n  ends = ends + 1\naudio src=\"a.mp3\" preload=\"none\" playing=on at=pos rate=fast volume=0.5 duration=long ended=over\nbutton \"play\" press={on = !on}\ntext `${pos} of ${long}, ${ends}`\n");
    // Whether it plays and where it is are read and written back; how long it is is only written.
    assert!(
        page.contains(
            ",()=>$on.v,v=>{$on.v=v;},()=>$pos.v,v=>{$pos.v=v;},()=>$fast.v,()=>0.5,v=>{$long.v=v;},()=>{$over()"
        ),
        "{page}"
    );
    assert!(page.contains("\"preload\":\"none\""), "{page}");
    // A `video` takes the same; one with nothing of it ships none of the part.
    let page = ok("state on = false\nvideo src=\"a.mp4\" playing=on\nbutton \"play\" press={on = true}\n");
    assert!(page.contains(",()=>$on.v,v=>{$on.v=v;},0,0,0,0,0,0);"), "{page}");
    let page = ok("audio src=\"a.mp3\" controls preload=\"metadata\"\nvideo src=\"a.mp4\" controls\n");
    assert!(!page.contains("MEL("), "{page}");
}

#[test]
fn what_an_audio_cannot_take_is_said() {
    let got = said("state on = 1\naudio src=\"a.mp3\" playing=on\n");
    assert!(got.contains("whether an `audio` is playing"), "{got}");
    let got = said("state pos = \"0\"\nvideo src=\"a.mp4\" at=pos\n");
    assert!(got.contains("where the `video` is, in seconds,"), "{got}");
    // `duration` is written to: it needs a state.
    let got = said("audio src=\"a.mp3\" duration=12\n");
    assert!(got.contains("error[H049]: `duration` is written to: it needs a state"), "{got}");
    // The same names mean nothing on other elements.
    let got = said("state on = false\nrow playing=on\n  text \"a\"\n");
    assert!(got.contains("error[H041]: unknown attribute `playing` on `row`"), "{got}");
}

// ---- sounds with no element

#[test]
fn a_sound_is_played_and_says_whether_it_was() {
    let page = ok("state note = \"\"\nstate tone: bytes? = none\naction ping\n  let r = sound.play(\"ping\", {volume: 0.4})\n  note = r.played ? \"\" : r.why\naction ring\n  sound.play(\"ring\", {loop: true, id: \"call\"})\naction hush\n  sound.stop(\"call\")\n  sound.stop()\naction clip\n  if tone\n    sound.play(tone)\n  sound.play(asset(\"missing.mp3\"))\n  sound.play(\"/sounds/knock.mp3\")\nbutton \"ping\" press=ping\nbutton \"ring\" press=ring\nbutton \"hush\" press=hush\nbutton \"clip\" press=clip\nif !sound.ready\n  text \"Press to turn sound on\"\ntext (sound.error ?? note)\n");
    assert!(page.contains("let $r=SDP(\"ping\",{\"volume\":0.4});"), "{page}");
    assert!(page.contains("SDP(\"ring\",{\"loop\":true,\"id\":\"call\"});"), "{page}");
    assert!(page.contains("SDS(\"call\");SDS();"), "{page}");
    assert!(page.contains("SDP($tone.v);") && page.contains("SDP(\"/sounds/knock.mp3\");"), "{page}");
    assert!(page.contains("SDR.v") && page.contains("SDE.v"), "{page}");
    // Nothing of it waits: the action is a plain one.
    assert!(page.contains("function $ping(){let $r=SDP("), "{page}");
}

#[test]
fn a_sound_that_cannot_be_is_said() {
    let page = |line: &str| format!("action go\n  {line}\nbutton \"go\" press=go\n");
    let got = said(&page("sound.play(\"pong\")"));
    assert!(got.contains("error[H064]: there is no tone `pong`"), "{got}");
    assert!(got.contains("ping"), "{got}");
    let got = said(&page("sound.play(\"whistle\")"));
    assert!(got.contains("the tones are ping, pop, ring, error, join, leave"), "{got}");
    let got = said(&page("sound.play(3)"));
    assert!(got.contains("`sound.play` takes bytes, an address or a tone's name, and this is number"), "{got}");
    let got = said(&page("sound.play()"));
    assert!(got.contains("error[H064]: `sound.play` takes what to play"), "{got}");
    let got = said(&page("sound.play(\"ping\", {loud: 1})"));
    assert!(got.contains("has no field `loud` (did you mean `loop`?)"), "{got}");
    let got = said(&page("sound.pause()"));
    assert!(got.contains("error[H063]: sound has no `pause`"), "{got}");
    let got = said("text `${sound.volume}`\n");
    assert!(got.contains("error[H063]: sound has no `volume`"), "{got}");
    // What comes back is {played, why}, not a failure to `?`.
    let got = said(&page("let r = sound.play(\"ping\")\n  log(r.heard)"));
    assert!(got.contains("H063") && got.contains("heard"), "{got}");
}

#[test]
fn the_type_sound_and_a_state_called_sound_are_still_themselves() {
    // `sound` is also a type (what `aud.open` gives), and a name a page may take.
    let page = ok("state sound = \"off\"\nbutton \"on\" press={sound = \"on\"}\ntext sound\n");
    assert!(page.contains("$sound.v=\"on\""), "{page}");
    let got = said("fn long(s: sound): number\n  return s.duration\ntext \"a\"\n");
    assert_eq!(got, "");
}

// ---- the title and the badge

#[test]
fn what_the_page_says_of_itself_is_set_from_state() {
    let page = ok("state about = \"\"\nroot description=about\ntext \"x\"\n");
    assert!(page.contains("E(()=>DSC($about.v));"), "{page}");
    assert!(said("state n = 0\nroot description=n\ntext \"x\"\n").contains("H"), "a description is words");
}

#[test]
fn the_title_and_the_badge_are_set_from_state_and_in_an_action() {
    let page = ok("state unread = 0\nroot title=(unread > 0 ? `(${unread}) Inbox` : \"\") badge=unread\naction out\n  title(\"Signed out\")\n  badge(0)\nbutton \"more\" press={unread = unread + 1}\nbutton \"out\" press=out\n");
    assert!(page.contains("E(()=>TTL((($unread.v>0)?`(${$unread.v}) Inbox`:\"\")));E(()=>BDG($unread.v));"), "{page}");
    assert!(page.contains("TTL(\"Signed out\");BDG(0);"), "{page}");
    // (Neither is written on the root element as a value of the page's.)
    assert!(!page.contains("ROA(\"title\"") && !page.contains("ROA(\"badge\""), "{page}");
}

#[test]
fn a_title_that_is_no_text_is_said_and_a_name_of_the_pages_own_wins() {
    let got = said("action go\n  title(3)\nbutton \"go\" press=go\n");
    assert!(got.contains("the page's title"), "{got}");
    let got = said("action go\n  badge(\"3\")\nbutton \"go\" press=go\n");
    assert!(got.contains("the number on the app's icon"), "{got}");
    let got = said("action go\n  badge()\nbutton \"go\" press=go\n");
    assert!(got.contains("error[H064]: `badge` takes one thing"), "{got}");
    let got = said("state n = \"\"\nroot badge=n\ntext n\n");
    assert!(got.contains("the number on the app's icon, on `root`,"), "{got}");
    // A page's own `title` and `badge` are the page's.
    let page = ok("state title = \"Notes\"\nfn badge(n: number) = `${n} new`\ntext `${title} ${badge(2)}`\n");
    assert!(!page.contains("TTL(") && !page.contains("BDG("), "{page}");
}

// ---- uploads that each say how far they are

const DOC: &str = "model Doc\n  file: file\n  read, add if me != none\n";

#[test]
fn an_upload_has_its_own_progress_and_can_be_cancelled() {
    let src = format!("{DOC}state up: sending? = none\naction send(data: bytes)\n  let mine = files.sending()\n  up = mine\n  Doc.add({{file: files.upload(data, \"a.bin\", {{into: mine}})?}})?\naction drop(f: {{name: string, path: string, data: bytes}})\n  let mine = files.sending()\n  up = mine\n  Doc.add({{file: files.upload(f, {{into: mine}})?}})?\naction plain(f: {{name: string, path: string, data: bytes}})\n  Doc.add({{file: files.upload(f)?}})?\n  Doc.add({{file: files.upload(f.data, f.name)?}})?\naction cancel\n  up?.cancel()\nbutton \"send\" press=send(bytes(\"a\"))\nbutton \"cancel\" press=cancel\ncolumn drop=drop\n  text \"here\"\ncolumn drop=plain\n  text \"or here\"\nif up\n  progress value=up.sent max=1\n  text up.state\ntext `${{files.progress}}`\n");
    let page = ok(&src);
    assert!(page.contains("let $mine=FUS();$up.v=$mine;"), "{page}");
    assert!(page.contains("(await FUP($data,\"a.bin\",{\"into\":$mine}))"), "{page}");
    assert!(page.contains("(await FUP($f,{\"into\":$mine}))"), "{page}");
    // The forms there were are written as they were.
    assert!(page.contains("(await FUP($f))") && page.contains("(await FUP($f.data,$f.name))"), "{page}");
    assert!(page.contains("$up.v?.cancel();") && page.contains("FUV.v"), "{page}");
}

#[test]
fn an_upload_given_the_wrong_things_is_said() {
    let page = |line: &str| format!("{DOC}action go(data: bytes)\n  {line}\nbutton \"go\" press=go(bytes(\"a\"))\n");
    let got = said(&page("files.upload(data, \"a.bin\", {onto: 1})?"));
    assert!(got.contains("{into: sending?} has no field `onto` (did you mean `into`?)"), "{got}");
    let got = said(&page("files.upload(data, \"a.bin\", {into: 3})?"));
    assert!(got.contains("error[H067]: `into` is sending?, not number"), "{got}");
    let got = said(&page("let up = files.sending(1)"));
    assert!(got.contains("error[H064]: `files.sending` takes nothing"), "{got}");
    let got = said(&page("let up = files.sending()\n  up.stop()"));
    assert!(
        got.contains("error[H063]: a sending has no `stop`") && got.contains("a sending has sent, state, cancel()"),
        "{got}"
    );
    let got = said(&page("files.send(data)?"));
    assert!(got.contains("files has upload(data, name), sending() and `files.progress` in the page"), "{got}");
    // Making one does not wait: a fn that only does that is no action that waits.
    let ok_page = ok(&format!(
        "{DOC}state up: sending? = none\naction fresh\n  up = files.sending()\nbutton \"fresh\" press=fresh\n"
    ));
    assert!(ok_page.contains("function $fresh(){$up.v=FUS();"), "{ok_page}");
}
