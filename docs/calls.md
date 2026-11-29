# Calls

Sound, pictures, a shared screen and small messages between the people in a
room, browser to browser. The page says which room and what it brings; the
back end says who may be in it; the runtime does the rest.

```mote
// docs: whole
// Who may be in a room's call: here, anyone in the lobby and nobody anywhere else.
server call(room: string): bool = room == "lobby"

state call: call? = none
state name = "Guest"
state notes: string[] = []

action join
  call = rtc.join("lobby", {audio: true, video: true, name, levels: true})?

action leave
  call?.leave()
  call = none

action mute
  if call
    call.mute(call.me.audio)?

action camera
  if call
    call.camera(!call.me.video)?

action share
  if call
    call.share(!call.me.screen)?

action wave
  call?.send({wave: name})

on rtc.message(m: {room: string, from: string, data: json})
  notes.push(`${call?.peers?.find(p => p.id == m.from)?.name ?? "someone"} waved`)

component Tile(who: peer)
  column gap=6 padding=8 border-radius=12 background=card border=(who.speaking ? "2px solid #0a84ff" : "2px solid transparent")
    if who.video
      video of=who width=224 border-radius=8
    else
      row width=224 height=126 align-items=center justify-content=center background=line border-radius=8
        text who.name.slice(0, 1) font-size=40
    if who.screen
      video of=who screen width=224 border-radius=8
    row gap=6 align-items=center
      text (who.me ? `${who.name} (you)` : who.name)
      if !who.audio
        icon "mic-off" size=14
      if who.state != "connected"
        text who.state color=dim font-size=12

column gap=12 padding=16
  if call
    row gap=8 flex-wrap=wrap
      Tile who=call.me
      for p in call.peers key=p.id
        Tile who=p
    row gap=8
      button (call.me.audio ? "Mute" : "Unmute") press=mute
      button (call.me.video ? "Camera off" : "Camera on") press=camera
      button (call.me.screen ? "Stop sharing" : "Share screen") press=share
      button "Wave" press=wave
      button "Leave" press=leave
    text (call.error ?? failure(mute) ?? failure(camera) ?? failure(share) ?? "") color=danger
    for n in notes
      text n color=dim
  else
    row gap=8
      input value=name placeholder="Your name"
      button "Join the call" press=join disabled=pending(join)
    text (failure(join) ?? "") color=danger
```

Open it in two windows and press "Join the call" in both: each shows the
other's tile and plays the other's sound. There is no element for sound, no
offer, no answer and no candidate anywhere in the program.

## Mental model

- **A call is a room.** `rtc.join(room, {…})` gives a `call`: a handle the
  page keeps in state. Everyone who has joined the same room is in
  `call.peers`. A room is a text of the program's choosing (a channel's id,
  say); it exists while someone is in it.
- **Each pair is connected directly** (a mesh), over the browser's own
  WebRTC: sound and pictures go from browser to browser, encrypted, and never
  through the back end. So a room has a practical size:
  [how many](#how-many).
- **The back end lets people in and passes their notes.** To reach each
  other, two browsers exchange offers, answers and candidates. Those ride the
  open line the page already has (`/live`, the one `live` values and events
  use), through the back end, to the room's members only.
- **Who may be in a room is the program's decision**: one
  `server call(room: string): bool`, asked as the person on the line. With
  none declared every room is refused, as a model with no rules is closed.
- **Everything of a call is reactive.** `call.peers`, a peer's `audio`,
  `speaking`, `state`: a binding that reads one follows it.

## The guard: server call

```mote
server call(room: string): bool
  let u = auth.me()?
  if u == none return false
  return ChannelMember.has({channel: room, user: u.id})?
```

- One per program (`H116`), taking the room and answering a `bool`. It runs
  on the back end like a `server fn`, as whoever is asking (`auth.me()`), and
  may read models, `sql`, anything a `server fn` can. The page cannot call it.
- It is asked when someone joins, again each time their line opens again
  (after a drop, after signing in or out), and **again every half minute**
  while they are in the room. Someone it no longer admits is put out: the
  others see them leave, and their `call.state` becomes `"left"` with
  `call.error` "you are no longer in this call".
- A guard that fails (a `?` that passes a failure on, a fault) refuses.
- **Someone refused learns nothing.** They are told "the call was refused",
  the same for a room full of people, an empty one and one that never was;
  nothing about a room (who is in it, their names, what they say to each
  other) is ever sent to a line that is not in it, and what such a line sends
  to a room is dropped without an answer.

## Joining: rtc.join

`rtc.join(room, options)` waits and can fail. The options, all optional:

| Option | |
|---|---|
| `audio: true` | Bring the microphone. The browser asks leave the first time. |
| `video: true` | Bring the camera. |
| `name: "Ada"` | What the others see as this peer's `name`. It is the page's word: for who someone *is*, read `user`. |
| `levels: true` | Measure how loud everyone is (`level`, `speaking`). Off unless asked for: it costs a little work five times a second. |
| `mic`, `camera`, `speaker` | A device to use, by its id from `rtc.devices()`. |

With neither `audio` nor `video` the page joins to listen, watch and send
messages; either can be turned on later.

It fails, with the reason as the failure's words, when:

| | |
|---|---|
| the guard says no, or there is no guard | `rtc: the call was refused` |
| the room is full ([how many](#how-many)) | `rtc: the call is full` |
| the microphone or camera is refused | `rtc: the microphone was not allowed` |
| there is none | `rtc: there is no camera` |
| another program holds it | `rtc: the camera could not be started (is something else using it?)` |
| the page is not on https (or localhost) | `rtc: this page cannot use a microphone, a camera or a screen (it needs https, or localhost)` |
| the back end does not answer within ten seconds | `rtc: the back end did not answer` |
| the page is in that room already | `rtc: this page is in that call already` |

The devices are asked for first, so someone who refuses them was never in
the room. A page may be in several rooms at once, each its own `call`.

## The call

`state call: call? = none` holds one (`call` is a type, like `image`).

| | |
|---|---|
| `call.room` | The room. |
| `call.peers` | The others: a list of [peers](#a-peer), in the order they came. |
| `call.me` | This page, as a peer (`me` is true). |
| `call.state` | `"joined"`, or `"left"` once it is over (left, refused when the line came back, no longer admitted). |
| `call.error` | Why it ended, if that was not the page's doing: a `string?`. |
| `call.mute(on)?` | Mutes the microphone (`true`, or nothing) or unmutes it. A microphone that was never asked for is asked for when first unmuted. The others see `audio` change. |
| `call.camera(on)?` | The camera on or off. Off lets the camera go (its light goes out). |
| `call.share(on)?` | Shares the screen: the browser asks which screen, window or tab. `call.share(false)` stops; so does the browser's own "Stop sharing". |
| `call.use({mic, camera, speaker})?` | Other devices, by id. Any of the three. |
| `call.send(data)` | A small message (anything JSON holds, 16 KB at most) to everyone in the room now; `call.send(data, peer.id)` to one. Heard with `on rtc.message`. |
| `call.stats()?` | What has crossed: for each peer `{id, audio, video, sent, rtt, relay}`: bytes received of sound and of pictures, bytes sent, the round trip in ms, and whether it goes through a TURN server. |
| `call.leave()` | Leaves. The others see it at once. A page that closes leaves by itself. |

`mute`, `camera`, `share`, `use` and `stats` wait and can fail (`?` or
`else`); `send` and `leave` do neither.

### A peer

| | |
|---|---|
| `id` | This peer in this room: new each time a page joins. The key for a `for`. |
| `user` | Who is signed in there: their account's id (what `auth.me()` gives), or `none`. The back end says this, not the peer. |
| `name` | The name their page gave when joining. |
| `me` | Whether this is the page itself. |
| `audio`, `video`, `screen` | What they have on: an unmuted microphone, a camera, a shared screen. |
| `level` | How loud they are now, 0 to 1 (with `levels: true`; else 0). |
| `speaking` | Whether they made a sound in the last 600 ms (with `levels: true`). |
| `state` | `"connecting"`, `"connected"`, `"reconnecting"` (the way between the two dropped and is being found again) or `"lost"` (not found for a while: they are dropped from the list soon after). |

`peer` is a type too: `component Tile(who: peer)`.

### video of=

```mote
video of=p width=320
video of=p screen width=640
```

`video of=peer` shows a peer's camera while they have one on; with the word
`screen`, what they share. `video of=call.me` is the page's own camera (and
`video of=call.me screen` its own shared screen). It is an HTML `video`:
size and style it as one. It is always silent: **a peer's sound is played by
the call**, once, whether or not the page shows that peer at all.

`of` takes a peer or `none` (nothing is shown).

### Messages

```mote
on rtc.message(m: {room: string, from: string, data: json})
  if m.data.kind == "hand"
    hands.push(m.from)
```

A top-level `on rtc.message` hears what any peer of any call of the page
sent with `call.send`: the room, the sender's peer `id`, and the data. Its
body is like an action's. Messages go straight from browser to browser over
the same connection as the sound, in the order sent; they are not kept, and
someone who joins later never hears an earlier one. They come from a member
of the room, not from the back end: treat `data` as you would anything a
person typed.

## Devices

```mote
resource found = rtc.devices() else {mics: [], cameras: [], speakers: []}
state mic = ""

action pick(id: string)
  mic = id
  call?.use({mic: id})?
```

`rtc.devices()` gives `{mics, cameras, speakers}`, each a list of
`{id, label}`. It waits and can fail. Until the page has been let use a
microphone or camera, browsers hide the names (the labels read "Microphone
1") and some list nothing: ask after joining, or `refresh(found)` then.
`speakers` is empty where the browser cannot choose one (Safari, Firefox on
some systems); `call.use({speaker})` fails there.

## What the runtime takes care of

- **Both offering at once.** Either side may need to settle things again
  (a camera turned on) at the same moment as the other. One of each pair is
  "polite" (the lesser id) and gives way: the standard *perfect negotiation*.
- **Late joiners.** Whoever joins is told who is there, and each of them is
  told of the newcomer; they connect to everyone.
- **Turning things on and off.** A camera turned on mid-call and a screen
  shared or stopped are settled again between each pair, with nobody
  dropped. Muting sends silence and tells the others; nothing is settled
  again.
- **A network that changes.** When the way between two browsers drops
  (Wi-Fi to cellular, a router restarted), the peer shows `"reconnecting"`
  and the candidates are gathered again (an ICE restart), at once if the
  browser says the way failed, after 4 s if it only went quiet. After 12 s
  the connection is built anew, once. If that has not reached them in
  another 12 s the peer shows `"lost"`, and at 30 s it is dropped from
  `call.peers` (until they join again).
- **Someone vanishing.** A page that closes says so on its way out. A
  browser that dies, or loses its network, says nothing: the back end
  notices its line close, and the others drop that peer as soon as the
  connection to it is seen to be dead too, 12 s later at most.
- **The line to the back end dropping.** The call goes on: the sound does
  not pass through the back end. When the line opens again each page asks to
  be let in again, as the same peer, and is told who else is (still) there.
  The same when the back end itself is restarted (`mote dev` restarts it on
  every save).
- **Signing in or out** opens the line again as the new person, and so asks
  the guard again.

## How many

Every member sends their sound and picture to every other, and receives
from each. With pictures that is comfortable for **about four people** and
strained past six (a laptop encoding the same camera five times, each at a
megabit or so); with sound alone, **about eight**. The back end refuses a
ninth member ("the call is full"); `MOTE_CALL_MAX` sets another limit.
Rooms larger than that need a server that receives each picture once and
passes it on (an SFU), which Mote does not have.

## Deploying

- **https.** A browser gives a page the microphone, camera and screen only
  on https (or on `localhost`). Behind a proxy, `/live` must be passed on as
  a WebSocket, as for [live values](back-end.md#live-values).
- **One process.** Who is in which room is in the back end's memory, like
  the open lines themselves. Run one back end for the app.
- **With nothing set, there are no ICE servers.** Browsers on one network
  (or one machine) find each other; across the internet most will not.
- **STUN** lets a browser learn its public address, which is enough for
  most home networks. **TURN** relays everything for the pairs that cannot
  reach each other at all (strict company firewalls, some mobile networks:
  roughly one pair in five to ten), and so carries real traffic. Run one
  (coturn is the usual choice) and tell the back end:

| Setting | |
|---|---|
| `MOTE_STUN` | STUN addresses, with commas between: `stun:turn.example.com:3478` |
| `MOTE_TURN` | TURN addresses: `turn:turn.example.com:3478,turns:turn.example.com:5349?transport=tcp` |
| `MOTE_TURN_SECRET` | The secret shared with the TURN server (coturn: `use-auth-secret` and `static-auth-secret=…`). Each member is then given a name and password of their own that stop working after a while: the name is `<when it ends, in seconds since 1970>:<their account's id, or their peer id>` and the password that name signed with the secret (HMAC-SHA1, in base64). The secret never leaves the back end. |
| `MOTE_TURN_TTL` | How long such a password lasts, in seconds (3600). A page in a call asks for a new one when half that has gone. |
| `MOTE_TURN_USER`, `MOTE_TURN_PASSWORD` | Instead of a secret: one name and password for everybody. Every member can read them, so prefer the secret. |
| `MOTE_CALL_MAX` | The most members a room takes (8). |
| `MOTE_CALL_RECHECK` | How often the guard is asked again about everyone in a call, in seconds (30). |

  The servers are given only to someone the guard has let into a room.

- **What others can learn.** The members of a room connect to each other
  directly, so each can see the others' network addresses, as in any
  peer-to-peer call. (Through TURN only the relay's is seen; Mote has no
  setting yet to force everything through it.)

## Pitfalls

- **No `server call`, no calls.** Every `rtc.join` is refused until the
  program says who may be in a room.
- **`name` is whatever the page said.** Show it, but decide nothing by it:
  `user` is the account the back end saw.
- **A peer's `id` is not a person.** The same person in two tabs is two
  peers with one `user`; someone who leaves and joins again has a new `id`.
- **Leaving does not clear the state.** `call.leave()` ends the call; the
  page's `call` still holds it (its `state` is `"left"`) until the page
  writes `call = none`.
- **A call that ended by itself is still in the state too**, with
  `call.error` saying why. Show it, or `watch` `call?.state` and clear it.
- **`video of=` shows nothing for a peer with their camera off.** Draw the
  tile's other face under an `else`, as the example does.
- **`level` changes five times a second.** Bind it to one small thing (a
  bar's width), not to a whole list's layout. `speaking` changes far less.
- **Messages are not kept, not for latecomers, and 16 KB at most.** What
  must last goes through a `model` or a `server fn`.
- **The browser may hold sound back until the person has pressed
  something.** Joining from a button, as one does, satisfies it; if it was
  held back anyway the runtime starts it at the next press anywhere.
- **Sharing a screen is desktop browsers only** (phones do not offer it):
  `call.share()` fails there with the reason.
- **Checked in Chrome.** The run that tests this drives headless Chrome;
  Firefox and Safari have the same standard calls the runtime uses, but have
  not been driven through it.

## The wire

For someone debugging. All of it is JSON on `/live`, with `t: "rtc"`:

| From the page | |
|---|---|
| `{o: "join", r, id, n, m}` | Asks to be let into room `r` as peer `id` (the page's choice: 8 to 64 of `a-z0-9`), named `n`, with `m` on. |
| `{o: "sig", r, to, d}` | For one member: an offer or answer (`d.sdp`) or a candidate (`d.ice`), with the connection's generation (`d.g`). |
| `{o: "st", r, m}` | What is on now: `{a, v, s, c, x, n}` (microphone, camera, screen, the ids of their two streams, a count). |
| `{o: "ice", r}` | The ICE servers again. |
| `{o: "leave", r}` | |

| From the back end | |
|---|---|
| `{o: "in", r, u, peers, ice, ttl}` | Let in: the account id it saw, who is there (`{id, u, n, m}` each), the ICE servers. |
| `{o: "no", r}` | Not let in (`e: "full"` for someone admitted to a full room). |
| `{o: "peer", r, p}` | Someone came, or came back. |
| `{o: "gone", r, id, hard}` | Someone left (`hard: 1`) or their line dropped. |
| `{o: "sig", r, from, d}`, `{o: "st", r, id, m}`, `{o: "ice", r, ice, ttl}` | As above, passed on. |
| `{o: "out", r}` | No longer admitted. |

Between two browsers, on a data channel named `mote`: `{d: data}` (a
message), `{m: …}` (what is on), `{bye: 1}`.

## Where a new call goes

A method of a call: `call_says` in `compiler/src/types.rs` (what it takes
and gives, whether it waits), the method on `call.pub` in
`runtime/page/rtc.mote`, and its row in [the call](#the-call) above. A
peer's field: `peer()` in `types.rs` and `peer.pub` in the runtime.

## In the source

| What | Where |
|---|---|
| The page's side: joining, each pair's connection, tracks, levels, `video of=` | `runtime/page/rtc.mote`, part `RTC` |
| The back end's side: rooms, the guard, passing notes on, ICE servers and TURN passwords | `runtime/server/rtc.mote`, part `RTS` |
| Where the open line hands a call's messages over | `runtime/page/rpc.mote` (`liveOther`), `runtime/server/live.mote` (`RTSM`, `RTSX`) |
| `server call`, `on rtc.message` | `compiler/src/parse.rs`; checked in `types.rs` (`H116`); wired in `build.rs` (`RTSG`) and `emit.rs` (`RTCH`) |
| The types `call` and `peer`, `rtc.join`, a call's methods | `compiler/src/types.rs`: `call`, `peer`, `call_options`, `call_says` |
| `video of=` | `compiler/src/view.rs` (`RTCV`) |
| Recorded behaviour | `tests/rtc` with `tests/rtc.real.mjs` (`tests/all.sh real_rtc`), `compiler/src/tests_rtc.rs` |
