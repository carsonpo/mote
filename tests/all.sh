#!/bin/sh
# Every example with a driver, in a headless browser, against what it should
# print (tests/expect/<name>.txt). `tests/all.sh --accept` rewrites those.
#   tests/all.sh [--accept] [-j N] [--affected <git-ref>] [name …]
# (docs/testing.md: which compiler is used, -j, TIMES=, --affected, and the sizes of the big runs.)
set -u
here=$(cd "$(dirname "$0")" && pwd)
fail=0
# (The compiler is chosen, and built if it has to be, once it is known what runs: the end of this file.)
mote="${MOTE_BIN:-}"

# Whether a port a run is about to start a back end on is free. A back end left from a run that
# was cut short (its driver stopped before `kill`) keeps the port, the new one cannot start, and
# the driver would talk to the old one: this says so instead, and the run stops.
taken() {
  who=$(lsof -nP -t -iTCP:"$1" -sTCP:LISTEN 2>/dev/null | head -1)
  [ -n "$who" ] || return 1
  echo "port $1 is held by another process (pid $who, in $(lsof -a -p "$who" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p')): stop it, and run this again"
}

# Under Bun 1.2 (what a built app's Dockerfile pins, compiler/src/ops.rs BUN_IMAGE): the few
# things Bun 1.2 itself does wrong and Mote cannot set right from inside it, written as Bun 1.4
# does them, so that one expectation holds under both. Each use says what it covers; a line of
# any other form passes through as it is. Under any other Bun, nothing is changed.
bun12=$(bun --version 2>/dev/null | grep -c '^1\.2\.')
bun12_as_14() {
  if [ "$bun12" = 1 ]; then sed "$@"; else cat; fi
}

# `ready <pid> <port>`: waits until the back end of Mote's that is <pid> answers /readyz on <port>
# (it is up, and its data is open); `listening <pid> <port>`: until it listens there (a `mote
# serve`, a stand-in). Either also waits until what listens on the port is <pid> or a process
# it began, so that another program on the port is never taken for it. Either gives up when
# <pid> ("" for none known: then anything listening will do) has stopped, or after 20 seconds,
# and then says who holds the port if another does; the driver then says what it found. (In
# place of a fixed sleep that only "gave it time": too long on a quiet machine, too short on a
# busy one.)
ours() {
  [ -n "$1" ] || return 0
  for l in $(lsof -nP -t -iTCP:"$2" -sTCP:LISTEN 2>/dev/null); do
    q=$l
    n=0
    while [ -n "$q" ] && [ "$q" -gt 1 ] && [ $n -lt 20 ]; do
      [ "$q" = "$1" ] && return 0
      q=$(ps -o ppid= -p "$q" 2>/dev/null | tr -d ' ')
      n=$((n + 1))
    done
  done
  return 1
}
gave_up() {
  who=$(holder "$1") && echo "port $1 is held by pid $who, not this run's"
  return 1
}
ready() {
  i=0
  until curl -s -f -o /dev/null -m 1 "http://localhost:$2/readyz" && ours "$1" "$2"; do
    if [ -n "$1" ] && ! kill -0 "$1" 2>/dev/null; then gave_up "$2"; return 1; fi
    i=$((i + 1))
    [ $i -ge 200 ] && { gave_up "$2"; return 1; }
    sleep 0.1
  done
}
listening() {
  i=0
  until lsof -nP -iTCP:"$2" -sTCP:LISTEN >/dev/null 2>&1 && ours "$1" "$2"; do
    if [ -n "$1" ] && ! kill -0 "$1" 2>/dev/null; then gave_up "$2"; return 1; fi
    i=$((i + 1))
    [ $i -ge 200 ] && { gave_up "$2"; return 1; }
    sleep 0.1
  done
}
# `holder <port>`: who listens on the port over TCP (127.0.0.1, ::1 or every address) or has it
# bound over UDP, as `<pid> (<command>, cwd <folder>)`; nothing, and false, when no one does.
holder() {
  pid=$(lsof -nP -t -iTCP:"$1" -sTCP:LISTEN 2>/dev/null | head -1)
  [ -n "$pid" ] || pid=$(lsof -nP -iUDP:"$1" -Fpn 2>/dev/null | awk -v p=":$1" '/^p/ {pid = substr($0, 2)} /^n/ {split(substr($0, 2), a, "->"); if (substr(a[1], length(a[1]) - length(p) + 1) == p) {print pid; exit}}')
  [ -n "$pid" ] || return 1
  echo "$pid ($(ps -o comm= -p "$pid" 2>/dev/null | sed 's|.*/||'), cwd $(lsof -a -p "$pid" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p'))"
}

# `action name newest`: a later run calls an earlier one off, where it waits: for a worker (which
# is ended), the queue, the back end, a block that is one.
real_newest() {
  out="$here/out"
  rm -rf "$out/newest" "$out/newest-data"
  "$mote" build "$here/newest/app.mote" --out "$out/newest" >/dev/null
  taken 6640 && return
  (cd "$out/newest" && MOTE_DATA="$out/newest-data" exec bun server/main.js --port 6640 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 6640
  node "$here/real.mjs" http://localhost:6640/ "$here/newest.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# `server off fn` from a built page: live progress, final result, cancel(action), and a plain
# `server fn` dispatching a `server off fn` onto a Worker without blocking the main thread.
real_server_off() {
  out="$here/out"
  rm -rf "$out/server_off" "$out/server_off-data"
  "$mote" build "$here/server_off/app.mote" --out "$out/server_off" >/dev/null
  taken 8660 && return
  (cd "$out/server_off" && MOTE_DATA="$out/server_off-data" exec bun server/main.js --port 8660 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 8660
  node "$here/real.mjs" http://localhost:8660/ "$here/server_off.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# A dialog closed and opened again at once, each way one is closed.
real_dialog_again() {
  "$mote" build "$here/dialog_again/app.mote" --out "$here/out/dialog_again" --single >/dev/null
  node "$here/real.mjs" "$here/out/dialog_again/index.html" "$here/dialog_again.real.mjs"
}

# The notes example with real clicks and keys.
real_notes() {
  "$mote" build "$here/pages/notes/app.mote" --out "$here/out/notes" --single >/dev/null
  node "$here/real.mjs" "$here/out/notes/index.html" "$here/notes.real.mjs"
}

# The todo example as an installed app: served, cached, then the server stopped.
real_pwa() {
  "$mote" build "$here/pages/todo/app.mote" --out "$here/out/pwa-todo" >/dev/null
  "$mote" serve "$here/out/pwa-todo" --port 4872 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4872
  MOTE_SERVER_PID=$pid node "$here/real.mjs" http://localhost:4872/ "$here/pwa.real.mjs"
  kill $pid 2>/dev/null
}

# The feed example over HTTP: resources, net, db, fs, failures.
real_feed() {
  "$mote" build "$here/pages/feed/app.mote" --out "$here/out/feed" >/dev/null
  "$mote" serve "$here/out/feed" --port 4873 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4873
  node "$here/real.mjs" http://localhost:4873/ "$here/feed.real.mjs"
  kill $pid 2>/dev/null
}

# The Atlas demo: everything at once, then again with the server stopped.
real_atlas() {
  "$mote" build "$here/pages/atlas/app.mote" --out "$here/out/atlas" >/dev/null
  "$mote" serve "$here/out/atlas" --port 4874 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4874
  MOTE_SERVER_PID=$pid node "$here/real.mjs" http://localhost:4874/ "$here/atlas.real.mjs"
  kill $pid 2>/dev/null
}

# The crunch example from a file: a task, a timer, and the worker pool.
real_crunch() {
  "$mote" build "$here/pages/crunch/app.mote" --out "$here/out/crunch" --single >/dev/null
  node "$here/real.mjs" "$here/out/crunch/index.html" "$here/crunch.real.mjs"
}

# The vault example from a file: the argon2id wasm battery, in a worker.
real_vault() {
  "$mote" build "$here/pages/vault/app.mote" --out "$here/out/vault" --single >/dev/null
  node "$here/real.mjs" "$here/out/vault/index.html" "$here/vault.real.mjs"
}

# The pack example over HTTP: bytes, and the zip battery against the browser's inflate.
real_pack() {
  "$mote" build "$here/pages/pack/app.mote" --out "$here/out/pack" >/dev/null
  "$mote" serve "$here/out/pack" --port 4875 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4875
  node "$here/real.mjs" http://localhost:4875/ "$here/pack.real.mjs"
  kill $pid 2>/dev/null
}

# The darkroom example over HTTP: the img battery against the browser's codecs, and 20 megapixels.
real_darkroom() {
  "$mote" build "$here/pages/darkroom/app.mote" --out "$here/out/darkroom" >/dev/null
  "$mote" serve "$here/out/darkroom" --port 4876 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4876
  node "$here/real.mjs" http://localhost:4876/ "$here/darkroom.real.mjs"
  kill $pid 2>/dev/null
}

# `vid` and `reel` on a bench page, with the MP4 fixtures as its public files.
real_vid() {
  rm -rf "$here/out/vid-src"
  mkdir -p "$here/out/vid-src/public"
  cp "$here/vid/app.mote" "$here/out/vid-src/"
  cp "$here"/fixtures/mp4/*.mp4 "$here"/fixtures/mp4/*.mov "$here"/fixtures/mp4/*.wav "$here/out/vid-src/public/"
  "$mote" build "$here/out/vid-src/app.mote" --out "$here/out/vid" >/dev/null
  "$mote" serve "$here/out/vid" --port 4877 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4877
  node "$here/real.mjs" http://localhost:4877/ "$here/vid.real.mjs"
  kill $pid 2>/dev/null
}

# What a film is made of beyond a row of cuts (tracks, crop, blend, wipes, keys, reverse,
# hold, grades, sounds with speed and pan, levels): seen on the reel, exported, seen in the file.
real_film() {
  rm -rf "$here/out/film-src"
  mkdir -p "$here/out/film-src/public"
  cp "$here/film/app.mote" "$here/out/film-src/"
  cp "$here"/fixtures/mp4/count.mp4 "$here"/fixtures/mp4/tone.wav "$here/out/film-src/public/"
  "$mote" build "$here/out/film-src/app.mote" --out "$here/out/film" >/dev/null
  "$mote" serve "$here/out/film" --port 5480 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 5480
  # (Grades are worked by the graphics card: the browser is given one, in software.)
  GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" http://localhost:5480/ "$here/film.real.mjs"
  kill $pid 2>/dev/null
}

# The cut example over HTTP: a video editor, driven with the mouse and the keys.
real_cut() {
  "$mote" build "$here/pages/cut/app.mote" --out "$here/out/cut" >/dev/null
  "$mote" serve "$here/out/cut" --port 4878 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4878
  node "$here/real.mjs" http://localhost:4878/ "$here/cut.real.mjs"
  kill $pid 2>/dev/null
}

# The kit example over HTTP: built-in components, icons, assets, widths and schemes.
real_kit() {
  "$mote" build "$here/../examples/kit/app.mote" --out "$here/out/kit" >/dev/null
  "$mote" serve "$here/out/kit" --port 4880 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4880
  node "$here/real.mjs" http://localhost:4880/ "$here/kit.real.mjs"
  kill $pid 2>/dev/null
}

# `scan`, `camera` and `cam` on a bench page, with the code fixtures as its
# public files and a pretend camera that plays one of them.
real_scan() {
  rm -rf "$here/out/scan-src"
  mkdir -p "$here/out/scan-src/public"
  cp "$here/scan/app.mote" "$here/out/scan-src/"
  cp "$here"/fixtures/scan/*.png "$here/out/scan-src/public/"
  "$mote" build "$here/out/scan-src/app.mote" --out "$here/out/scan" >/dev/null
  "$mote" serve "$here/out/scan" --port 4881 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4881
  # The headless shell the other tests use takes a camera but never shows
  # its frames, so this one runs in a full Chrome where there is one.
  full=${CHROME:-}
  for c in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary"; do
    [ -z "$full" ] && [ -x "$c" ] && full=$c
  done
  CHROME="$full" CHROME_FLAGS="--use-fake-ui-for-media-stream --use-fake-device-for-media-stream --use-file-for-fake-video-capture=$here/fixtures/scan/camera.y4m" \
    node "$here/real.mjs" http://localhost:4881/ "$here/scan.real.mjs"
  kill $pid 2>/dev/null
}

# The glass example from a file: the `glass` material.
real_glass() {
  "$mote" build "$here/pages/glass/app.mote" --out "$here/out/glass" --single >/dev/null
  node "$here/real.mjs" "$here/out/glass/index.html" "$here/glass.real.mjs"
}

# The shelf example over HTTP: a shopping feed.
real_shelf() {
  "$mote" build "$here/pages/shelf/app.mote" --out "$here/out/shelf" >/dev/null
  "$mote" serve "$here/out/shelf" --port 4883 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4883
  node "$here/real.mjs" http://localhost:4883/ "$here/shelf.real.mjs"
  kill $pid 2>/dev/null
}

# The rewind example from a file: a desktop and a phone, then and now.
real_rewind() {
  "$mote" build "$here/pages/rewind/app.mote" --out "$here/out/rewind" --single >/dev/null
  node "$here/real.mjs" "$here/out/rewind/index.html" "$here/rewind.real.mjs"
}

# The studio example from a file: `paint`, layers, and the image battery.
real_studio() {
  "$mote" build "$here/pages/studio/app.mote" --out "$here/out/studio" --single >/dev/null
  node "$here/real.mjs" "$here/out/studio/index.html" "$here/studio.real.mjs"
}

# `sql`: SQLite (batteries/sqlite) in a page, kept across a reload.
real_sql() {
  "$mote" dev "$here/sql/app.mote" --port 4887 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4887
  node "$here/real.mjs" http://localhost:4887/ "$here/sql.real.mjs"
  kill $pid 2>/dev/null
}

# `canvas boxes=`: WebGL 2, which the headless shell has only in software.
real_boxes() {
  "$mote" build "$here/boxes/app.mote" --out "$here/out/boxes" --single >/dev/null
  GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" "$here/out/boxes/index.html" "$here/boxes.real.mjs"
}

# The kit's galleries (examples/kit/<name>.mote), each with its own test.
real_kitall() {
  for g in base more chat code flow editor markdown terminal; do
    "$mote" dev "$here/../examples/kit/$g.mote" --port 4910 >/dev/null 2>&1 &
    pid=$!
    listening "$pid" 4910
    echo "== $g"
    GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" http://localhost:4910/ "$here/kit_$g.real.mjs"
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
  done
}

# `richtext` (examples/kit/richtext.mote, tests/richtext): typing, Enter and Backspace at a
# block's edges, marks, links, lists and quotes, an input method's composition and what a phone
# keyboard commits, pastes cleaned on the way in, pictures, the keyboard and what a screen reader
# is told; then the document made into mail in the page, a worker and a server fn alike, and each
# edit's operations applied to a copy; then the gallery again under `policy=strict`, which is to
# say the same with nothing refused. Ports 8160 to 8162.
real_richtext() {
  out="$here/out"
  rm -rf "$out/richtext" "$out/richtext-sides" "$out/richtext-sides-data" "$out/richtext-strict"
  "$mote" build "$here/../examples/kit/richtext.mote" --out "$out/richtext" >/dev/null || return
  taken 8160 && return
  "$mote" serve "$out/richtext" --port 8160 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 8160
  node "$here/real.mjs" http://localhost:8160/ "$here/kit_richtext.real.mjs" > "$out/richtext.out" 2>&1
  cat "$out/richtext.out"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "== both sides"
  "$mote" build "$here/richtext/app.mote" --out "$out/richtext-sides" >/dev/null || return
  taken 8161 && return
  (cd "$out/richtext-sides" && MOTE_LOG=off MOTE_DATA="$out/richtext-sides-data" exec bun server/main.js --port 8161 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:8161/healthz && break; sleep 0.1; done
  node "$here/real.mjs" http://localhost:8161/ "$here/richtext.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "== under policy=strict"
  mkdir -p "$out/richtext-strict/src"
  sed -E 's/^(app "[^"]*")/\1 policy=strict/' "$here/../examples/kit/richtext.mote" > "$out/richtext-strict/src/richtext.mote"
  "$mote" build "$out/richtext-strict/src/richtext.mote" --out "$out/richtext-strict/build" >/dev/null || return
  taken 8162 && return
  "$mote" serve "$out/richtext-strict/build" --port 8162 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 8162
  VIOLATIONS=1 node "$here/real.mjs" http://localhost:8162/ "$here/kit_richtext.real.mjs" > "$out/richtext-strict/got" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "$(grep -v '^refused by the policy' "$out/richtext-strict/got" | diff "$out/richtext.out" - | grep -c '^[<>]') line(s) not as without the policy"
  grep -v '^refused by the policy' "$out/richtext-strict/got" | diff "$out/richtext.out" - | grep '^[<>]' | cut -c1-200
  grep '^refused by the policy' "$out/richtext-strict/got" | cut -c1-240
}

# Edits made at once in a `richtext`, merged (runtime/shared/richmerge.mote, part RXO, over the
# document's part RXM), alone in Node as `mote runtime` prints them: pairs of edits made on one
# document, each done after the other both ways; ten thousand seeded runs of 3 to 5 copies
# editing at once, going offline and back, units lost and stored twice, ending the same as the
# server's list replayed from nothing; a copy away past the window; a copy started from a
# snapshot; the cases the literature names; undo of one's own edit after others'.
real_richtext_merge() {
  out="$here/out"
  mkdir -p "$out"
  { "$mote" runtime RXM && "$mote" runtime RXO; } >"$out/richtext_merge.js" 2>&1 || { cat "$out/richtext_merge.js"; return; }
  node "$here/richtext_merge.mjs" "$out/richtext_merge.js" 10000 1 2>&1
}

# Three pages editing one `richtext` at once (tests/together): sealed with crypto.aes, stored and
# numbered by a back end that cannot read them, fanned out by `live`, one page offline (its
# network cut by the driver's relay, on the next port) and back; undo after others' edits, a word
# composed while another's edit comes, the merge alike in a worker and a server fn; then whether
# a word of the document is anywhere in the back end's data. Ports 8421 and 8422.
real_together() {
  out="$here/out"
  rm -rf "$out/together" "$out/together-data"
  "$mote" build "$here/together/app.mote" --out "$out/together" >/dev/null || return
  taken 8421 && return
  taken 8422 && return
  (cd "$out/together" && MOTE_LOG=off MOTE_DATA="$out/together-data" exec bun server/main.js --port 8421 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:8421/healthz && break; sleep 0.1; done
  node "$here/real.mjs" http://localhost:8421/ "$here/together.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "units the back end stored: $(cd "$out/together-data" && bun -e 'const {Database}=require("bun:sqlite");const d=new Database("rooms.sqlite");const r=d.query("select count(*) n, sum(blob like \"%plans%\" or blob like \"%Monday%\") plain from unit").get();console.log(r.n > 20 ? "more than 20" : r.n, "of them readable:", r.plain)')"
  echo "files of its data with a word of the document in them: $(grep -rl -e 'Monday' -e 'Written offline' -e 'Bring the plans' "$out/together-data" | wc -l | tr -d ' ')"
  rm -rf "$out/together-data"
}

# Element handles: `ref=`, `el.…`, `resized`.
real_el() {
  "$mote" build "$here/el/app.mote" --out "$here/out/el" --single >/dev/null
  node "$here/real.mjs" "$here/out/el/index.html" "$here/el.real.mjs"
}

# `surface`: a canvas drawn by the page's own code.
real_surface() {
  "$mote" build "$here/surface/app.mote" --out "$here/out/surface" --single >/dev/null
  GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" "$here/out/surface/index.html" "$here/surface.real.mjs"
}

# `paint`: outlines, sheets drawn on sheets, layers with masks, words measured, brushes with tips.
real_paint2() {
  "$mote" build "$here/paint2/app.mote" --out "$here/out/paint2" --single >/dev/null
  node "$here/real.mjs" "$here/out/paint2/index.html" "$here/paint2.real.mjs"
}

# `gl` read back: targets and the screen as pictures, a pen not on the page, a picture through a shader.
real_glread() {
  "$mote" build "$here/glread/app.mote" --out "$here/out/glread" --single >/dev/null
  GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" "$here/out/glread/index.html" "$here/glread.real.mjs"
}

# Patterns: `re`, raw strings, in the page and on the back end.
real_re() {
  "$mote" build "$here/re/app.mote" --out "$here/out/re" >/dev/null
  (cd "$here/out/re" && exec bun server/main.js --port 4916 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 4916
  node "$here/real.mjs" http://localhost:4916/ "$here/re.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Mote's own `re` engine (batteries/re), in the page and on the back end, the same lines on both.
real_re2() {
  rm -rf "$here/out/re2"
  "$mote" build "$here/re2/app.mote" --out "$here/out/re2" >/dev/null || return
  (cd "$here/out/re2" && exec bun server/main.js --port 6840 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 6840
  node "$here/real.mjs" http://localhost:6840/ "$here/re2.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# `re`, `url`, `xml`, `cbor`, `fmt` and `time` in an `off fn`: the same lines on the page, in a
# worker (`re`'s engine made there from the module the page hands it: fetched once) and on the
# back end; built with the engine as a file and as one file (inside the page). And a page whose
# `off fn` uses `url` and no pattern: nothing of `re` written or fetched. Ports 8620 to 8622.
real_off_patterns() {
  out="$here/out"
  rm -rf "$out/off_patterns" "$out/off_patterns_single" "$out/off_patterns_plain"
  "$mote" build "$here/off_patterns/app.mote" --out "$out/off_patterns" >/dev/null || return
  "$mote" build "$here/off_patterns/app.mote" --out "$out/off_patterns_single" --single >/dev/null || return
  "$mote" build "$here/off_patterns/plain.mote" --out "$out/off_patterns_plain" >/dev/null || return
  taken 8620 && return
  taken 8621 && return
  taken 8622 && return
  echo "-- the engine as a file"
  (cd "$out/off_patterns" && exec bun server/main.js --port 8620 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 8620
  node "$here/real.mjs" http://localhost:8620/ "$here/off_patterns.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- one file"
  (cd "$out/off_patterns_single" && exec bun server/main.js --port 8621 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 8621
  node "$here/real.mjs" http://localhost:8621/ "$here/off_patterns.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- url and no pattern"
  ls "$out/off_patterns_plain/assets" 2>/dev/null | grep -c '^re\.' | sed 's/^/files of re written: /'
  "$mote" serve "$out/off_patterns_plain" --port 8622 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 8622
  node "$here/real.mjs" http://localhost:8622/ "$here/off_patterns_plain.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Fonts: the font battery, in the page and on the back end, over the fonts
# tests/fixtures/font/make.mjs makes; and one of them given to the browser.
real_font() {
  "$mote" build "$here/font/app.mote" --out "$here/out/font" >/dev/null
  cp "$here"/fixtures/font/mote-test* "$here/out/font/"
  (cd "$here/out/font" && exec bun server/main.js --port 5500 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5500
  node "$here/real.mjs" http://localhost:5500/ "$here/font.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# PDF files: the pdf battery, in the page and on the back end, over a form and odd files
# tests/fixtures/pdf/make.mjs makes and a font of tests/fixtures/font.
real_pdf() {
  "$mote" build "$here/pdf/app.mote" --out "$here/out/pdf" >/dev/null
  cp "$here"/fixtures/pdf/*.pdf "$here"/fixtures/font/mote-test.ttf "$here/out/pdf/"
  (cd "$here/out/pdf" && exec bun server/main.js --port 6770 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 6770
  node "$here/real.mjs" http://localhost:6770/ "$here/pdf.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Full-text search: the BM25 battery, in the page and on the back end.
real_search() {
  "$mote" build "$here/search/app.mote" --out "$here/out/search" >/dev/null
  (cd "$here/out/search" && exec bun server/main.js --port 4917 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 4917
  node "$here/real.mjs" http://localhost:4917/ "$here/search.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Search that grows: segments searched with one set of statistics, merged, ids removed, a searcher
# kept loaded (the page's search worker, an `off fn`, the back end), fields, phrases, prefixes,
# folding, CJK pairs, marks. Port 8200.
real_search_grows() {
  "$mote" build "$here/search_grows/app.mote" --out "$here/out/search_grows" >/dev/null
  taken 8200 && return
  (cd "$here/out/search_grows" && exec bun server/main.js --port 8200 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 8200
  node "$here/real.mjs" http://localhost:8200/ "$here/search_grows.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# The syntax battery: code and Markdown to a tree, in the page and on the back end.
real_syntax() {
  "$mote" build "$here/syntax/app.mote" --out "$here/out/syntax" >/dev/null
  (cd "$here/out/syntax" && exec bun server/main.js --port 4918 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 4918
  node "$here/real.mjs" http://localhost:4918/ "$here/syntax.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Slick, the team chat (examples/slick): its core start to finish. The page is one
# person; three more are the driver, calling the back end with sessions of their own.
real_slick() {
  "$mote" build "$here/../examples/slick/app.mote" --out "$here/out/slick" >/dev/null
  rm -rf "$here/out/slick-data"
  (cd "$here/out/slick" && MOTE_DATA="$here/out/slick-data" exec bun server/main.js --port 4915 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 4915
  node "$here/real.mjs" http://localhost:4915/ "$here/slick.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Slick's messaging extras (pins, Later, reminders, scheduled send, sharing, links to a
# message, slash commands, polls, link previews, code). The driver stops this back end and
# starts it again itself (BACK_*), and is the two web servers the previews are tried on
# (ports 5771, 5772).
real_slick_extras() {
  "$mote" build "$here/../examples/slick/app.mote" --out "$here/out/slick_extras" >/dev/null
  rm -rf "$here/out/slick_extras-data"
  (cd "$here/out/slick_extras" && MOTE_DATA="$here/out/slick_extras-data" SLICK_PREVIEW_ALLOW=127.0.0.1:5771 exec bun server/main.js --port 5770 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5770
  BACK_PID=$pid BACK_DIR="$here/out/slick_extras" BACK_DATA="$here/out/slick_extras-data" node "$here/real.mjs" http://localhost:5770/ "$here/slick_extras.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  # (The driver's own back end, if it was left running.)
  pkill -f "server/main.js --port 5770" 2>/dev/null
}

# Slick's people, admin and preferences (examples/slick: people.mote, admin.mote,
# prefs.mote, emoji.mote, session.mote). The page is the owner; a member, an admin, a
# guest and an outsider are the driver. The back end's log is kept: mail is written there.
real_slick_people() {
  "$mote" build "$here/../examples/slick/app.mote" --out "$here/out/slick-people" >/dev/null
  rm -rf "$here/out/slick-people-data"
  (cd "$here/out/slick-people" && MOTE_DATA="$here/out/slick-people-data" SLICK_URL=http://localhost:5780 exec bun server/main.js --port 5780 >"$here/out/slick-people.log" 2>&1) &
  pid=$!
  ready "$pid" 5780
  SLICK_LOG="$here/out/slick-people.log" node "$here/real.mjs" http://localhost:5780/ "$here/slick_people.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Slick's search, activity and notification preferences (examples/slick/search.mote,
# activity.mote): what a member, a guest and an outsider can and cannot find, the modifiers,
# who is told about a message and why (a table of cases), and the views, as two people and more.
real_slick_search() {
  "$mote" build "$here/../examples/slick/app.mote" --out "$here/out/slick-search" >/dev/null
  rm -rf "$here/out/slick-search-data"
  (cd "$here/out/slick-search" && MOTE_DATA="$here/out/slick-search-data" exec bun server/main.js --port 5775 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5775
  node "$here/real.mjs" http://localhost:5775/ "$here/slick_search.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Slick's files, bookmarks and canvas (examples/slick: files*.mote, canvas*.mote), two
# drivers each with a back end of its own. Files: the page is the owner; a member, a
# second member (let in and then removed), a guest and an outsider are the driver, and
# ask for every file by its address. A file is 400 KB at most here, so the cap is met.
# Canvas: two pages write in one document at once; versions are kept every 1.5 s.
real_slick_files() {
  "$mote" build "$here/../examples/slick/app.mote" --out "$here/out/slick-files" >/dev/null
  rm -rf "$here/out/slick-files-data" "$here/out/slick-canvas-data"
  (cd "$here/out/slick-files" && MOTE_DATA="$here/out/slick-files-data" SLICK_MAX_FILE=400000 exec bun server/main.js --port 5785 >"$here/out/slick-files.log" 2>&1) &
  pid=$!
  ready "$pid" 5785
  node "$here/real.mjs" http://localhost:5785/ "$here/slick_files.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  (cd "$here/out/slick-files" && MOTE_DATA="$here/out/slick-canvas-data" SLICK_SNAPSHOT_MS=1500 SLICK_PREVIEW_ALLOW=127.0.0.1:5788 exec bun server/main.js --port 5786 >"$here/out/slick-canvas.log" 2>&1) &
  pid=$!
  ready "$pid" 5786
  node "$here/real.mjs" http://localhost:5786/ "$here/slick_canvas.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Slick's core since stage 2 (examples/slick: composer.mote, messages.mote, thread.mote,
# sidebar.mote, channels.mote, dms.mote, store.mote): the composer at the caret, shortcuts
# from any field, presence, cards on names, the list by keyboard, sections, the channel
# browser, group conversations. The page is the owner; a member, a guest and an outsider
# are the driver.
real_slick_core() {
  "$mote" build "$here/../examples/slick/app.mote" --out "$here/out/slick-core" >/dev/null
  rm -rf "$here/out/slick-core-data"
  (cd "$here/out/slick-core" && MOTE_DATA="$here/out/slick-core-data" exec bun server/main.js --port 5795 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5795
  node "$here/real.mjs" http://localhost:5795/ "$here/slick_core.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Slick's calls, automation and what it does with no line (examples/slick: calls.mote,
# automation*.mote, offline.mote, agents.mote). Three browsers with pretend microphones and
# cameras for the calls; the driver is the web server that outgoing webhooks and a command's
# address are sent to (5791; 5792 is one they must never reach), and stops and starts this
# back end itself (BACK_*).
real_slick_auto() {
  "$mote" build "$here/../examples/slick/app.mote" --out "$here/out/slick_auto" >/dev/null
  rm -rf "$here/out/slick_auto-data"
  export MOTE_CALL_RECHECK=2 SLICK_HOOK_ALLOW=127.0.0.1:5791 SLICK_HOOK_RATE=8 SLICK_HOOK_RETRY_MS=400 SLICK_WELCOME=on SLICK_URL=http://localhost:5790
  (cd "$here/out/slick_auto" && MOTE_DATA="$here/out/slick_auto-data" exec bun server/main.js --port 5790 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5790
  GPU=1 BACK_PID=$pid BACK_DIR="$here/out/slick_auto" BACK_DATA="$here/out/slick_auto-data" \
    CHROME_FLAGS="--use-fake-device-for-media-stream --use-fake-ui-for-media-stream --auto-select-desktop-capture-source=Entire --autoplay-policy=no-user-gesture-required --disable-features=WebRtcHideLocalIpsWithMdns" \
    node "$here/real.mjs" http://localhost:5790/ "$here/slick_auto.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  pkill -f "server/main.js --port 5790" 2>/dev/null
  unset MOTE_CALL_RECHECK SLICK_HOOK_ALLOW SLICK_HOOK_RATE SLICK_HOOK_RETRY_MS SLICK_WELCOME SLICK_URL
}

# Local models: every operation on the page's own SQLite, lists that follow the page's
# writes, a reload, and a schema that changes (the driver builds each next version).
real_models() {
  rm -rf "$here/out/models-src" "$here/out/models" "$here/out/models-mig-src" "$here/out/models-mig"
  mkdir -p "$here/out/models-src" "$here/out/models-mig-src" "$here/out/models-mig"
  cp "$here/models/app.mote" "$here/out/models-src/app.mote"
  "$mote" build "$here/out/models-src/app.mote" --out "$here/out/models" --single >/dev/null
  "$mote" serve "$here/out/models" --port 5700 >/dev/null 2>&1 &
  pid=$!
  "$mote" serve "$here/out/models-mig" --port 5701 >/dev/null 2>&1 &
  pid2=$!
  listening "$pid" 5700; listening "$pid2" 5701
  MOTE="$mote" MODELS_SRC="$here/models" MODELS_OUT="$here/out" node "$here/real.mjs" http://localhost:5700/ "$here/models.real.mjs"
  kill $pid $pid2 2>/dev/null
}

# Models kept on the back end: rules for two people and nobody, what none of them can find
# out, hidden fields, hooks, `live` finds, `atomic`; then the schema changes and the back end,
# started again, brings its data along; and an older build refuses data newer than itself.
real_models_server() {
  rm -rf "$here/out/models_server-src" "$here/out/models_server" "$here/out/models_server-old" "$here/out/models_server-data"
  mkdir -p "$here/out/models_server-src"
  cp "$here/models_server/app.mote" "$here/out/models_server-src/app.mote"
  "$mote" build "$here/out/models_server-src/app.mote" --out "$here/out/models_server" | sed -n '/^models/,$p'
  cp -R "$here/out/models_server" "$here/out/models_server-old"
  (cd "$here/out/models_server" && MOTE_DATA="$here/out/models_server-data" exec bun server/main.js --port 5710 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5710
  node "$here/real.mjs" http://localhost:5710/ "$here/models_server.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  # The schema changes: a field with a default, a rename, a new model. The back end is started again on the same data.
  cp "$here/models_server/v2.mote" "$here/out/models_server-src/app.mote"
  "$mote" migrate "$here/out/models_server-src/app.mote" --plan
  "$mote" build "$here/out/models_server-src/app.mote" --out "$here/out/models_server" >/dev/null
  (cd "$here/out/models_server" && MOTE_DATA="$here/out/models_server-data" exec bun server/main.js --port 5710 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5710
  node "$here/models_server.after.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  # The build from before, on the data as it is now: refused, since a step since renamed a field.
  (cd "$here/out/models_server-old" && MOTE_DATA="$here/out/models_server-data" bun server/main.js --port 5711 2>&1 | grep "mote:")
  # A build that only adds (v3.mote); then v2's build, older than the data, starts on it, since
  # every step since v2 only added; then v3's again, which reads what the older one wrote.
  rm -rf "$here/out/models_server-v2"
  cp -R "$here/out/models_server" "$here/out/models_server-v2"
  cp "$here/models_server/v3.mote" "$here/out/models_server-src/app.mote"
  "$mote" migrate "$here/out/models_server-src/app.mote" --plan
  "$mote" build "$here/out/models_server-src/app.mote" --out "$here/out/models_server" >/dev/null
  for build in models_server: models_server-v2:older models_server:newer; do
    (cd "$here/out/${build%%:*}" && MOTE_DATA="$here/out/models_server-data" exec bun server/main.js --port 5710 >"$here/out/models_server.log" 2>&1) &
    pid=$!
    ready "$pid" 5710
    node "$here/models_server.v3.mjs" "${build#*:}"
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
    grep "mote:" "$here/out/models_server.log"
  done
}

# Local models in two windows of one origin at once: each sees what the other wrote.
real_tabs() {
  rm -rf "$here/out/tabs-src" "$here/out/tabs"
  mkdir -p "$here/out/tabs-src"
  cp "$here/tabs/app.mote" "$here/out/tabs-src/app.mote"
  "$mote" build "$here/out/tabs-src/app.mote" --out "$here/out/tabs" --single >/dev/null
  "$mote" serve "$here/out/tabs" --port 5755 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 5755
  node "$here/real.mjs" http://localhost:5755/ "$here/tabs.real.mjs"
  kill $pid 2>/dev/null
}

# The back end's doors, asked by someone hostile (tests/backend3.real.mjs): a hidden field in
# every shape a `server fn` returns, a page changing a field its rule does not name, routes
# (a name that climbs out of its folder, a body over the cap), files and bytes. (The caps are
# set small, so that going over them is quick; and the data folder is put inside the folder the
# page is served from, where a careless start would put it.)
real_backend3() {
  out="$here/out"
  rm -rf "$out/backend3-src" "$out/backend3" "$out/backend3.log"
  mkdir -p "$out/backend3-src"
  cp -R "$here/backend3/." "$out/backend3-src/"
  "$mote" build "$out/backend3-src/app.mote" --out "$out/backend3" | sed -n 's/^.*: the back end, answering/the back end answers/p;/^models/,$p'
  (cd "$out/backend3" && MAIL_URL=http://localhost:5751 MAIL_KEY=a-key-from-the-service MAIL_FROM=rookery@example.test SITE=https://rookery.example.test MOTE_MAX_BODY=200000 MOTE_MAX_FILE=3000000 MOTE_DATA="$out/backend3/data" exec bun server/main.js --port 5750 >/dev/null 2>"$out/backend3.log") &
  pid=$!
  ready "$pid" 5750
  node "$here/backend3.real.mjs" "$out/backend3/data" 2>&1
  echo "-- the page, in a browser"
  node "$here/real.mjs" http://localhost:5750/ "$here/backend3.page.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Two apps that share their accounts: two programs built separately, two processes, two data
# folders, one MOTE_ACCOUNTS folder, both started at once with that folder empty. Signing in to one
# is signing in to both, under one id; a password is reset and set from Mote. (The shop is run a
# second time, on 5732, with a Domain for its cookie; and once with a Domain that is not one.)
real_accounts() {
  out="$here/out"
  rm -rf "$out"/accounts-*
  # (Each in a folder of its own, as two programs are: a schema.lock is written beside the entry.)
  for app in desk shop; do
    mkdir -p "$out/accounts-$app-src"
    cp "$here/accounts/$app.mote" "$out/accounts-$app-src/app.mote"
    "$mote" build "$out/accounts-$app-src/app.mote" --out "$out/accounts-$app" >/dev/null
  done
  (cd "$out/accounts-desk" && ADMIN_KEY=let-me-in MOTE_ACCOUNTS="$out/accounts-shared" MOTE_DATA="$out/accounts-desk-data" exec bun server/main.js --port 5730 >/dev/null 2>&1) &
  desk=$!
  (cd "$out/accounts-shop" && MOTE_ACCOUNTS="$out/accounts-shared" MOTE_DATA="$out/accounts-shop-data" exec bun server/main.js --port 5731 >/dev/null 2>&1) &
  shop=$!
  (cd "$out/accounts-shop" && MOTE_COOKIE_DOMAIN=.example.test MOTE_ACCOUNTS="$out/accounts-shared" MOTE_DATA="$out/accounts-wide-data" exec bun server/main.js --port 5732 >/dev/null 2>&1) &
  wide=$!
  bun "$here/accounts.real.mjs" "$out/accounts-desk-data" "$out/accounts-shop-data" "$out/accounts-shared" 2>&1
  kill $desk $shop $wide 2>/dev/null
  wait $desk $shop $wide 2>/dev/null
  (cd "$out/accounts-shop" && MOTE_COOKIE_DOMAIN="example.test; Secure" MOTE_DATA="$out/accounts-wide-data" bun server/main.js --port 5733 2>&1 | grep "mote:")
}

# Accounts that are not an email and a password, in two apps on sibling subdomains that share
# them (tests/accounts_shared/id.mote at id.suite.localhost:7180, mail.mote at mail.suite.localhost:7181; one
# MOTE_ACCOUNTS folder, MOTE_COOKIE_DOMAIN=.suite.localhost: every name under localhost is this
# machine to a browser, and a secure context, which a page asks for). First the identity app's own `mote test`: an account with no address, signed in by
# the program's own check, reading a model under a `me` rule. Then both apps in one browser.
real_accounts_shared() {
  out="$here/out"
  rm -rf "$out"/accounts_shared-*
  for app in id mail; do
    mkdir -p "$out/accounts_shared-$app-src"
    cp "$here/accounts_shared/$app.mote" "$out/accounts_shared-$app-src/app.mote"
  done
  echo "-- mote test (the identity app's own)"
  "$mote" test "$out/accounts_shared-id-src/app.mote" 2>&1
  echo "  (exit $?)"
  echo "-- two apps, one browser"
  for app in id mail; do
    "$mote" build "$out/accounts_shared-$app-src/app.mote" --out "$out/accounts_shared-$app" >/dev/null
  done
  taken 7180 && return
  taken 7181 && return
  (cd "$out/accounts_shared-id" && MOTE_COOKIE_DOMAIN=.suite.localhost MOTE_ACCOUNTS="$out/accounts_shared-shared" MOTE_DATA="$out/accounts_shared-id-data" exec bun server/main.js --port 7180 >/dev/null 2>&1) &
  one=$!
  (cd "$out/accounts_shared-mail" && MOTE_COOKIE_DOMAIN=.suite.localhost MOTE_ACCOUNTS="$out/accounts_shared-shared" MOTE_DATA="$out/accounts_shared-mail-data" exec bun server/main.js --port 7181 >/dev/null 2>&1) &
  two=$!
  ready "$one" 7180; ready "$two" 7181
  node "$here/real.mjs" http://id.suite.localhost:7180/ "$here/accounts_shared.real.mjs" 2>&1
  kill $one $two 2>/dev/null
  wait $one $two 2>/dev/null
}

# A page the back end keeps current: `live` values and events over one WebSocket.
real_live() {
  "$mote" build "$here/live/app.mote" --out "$here/out/live" >/dev/null
  rm -rf "$here/out/live-data"
  (cd "$here/out/live" && MOTE_DATA="$here/out/live-data" exec bun server/main.js --port 4914 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 4914
  node "$here/real.mjs" http://localhost:4914/ "$here/live.real.mjs"
  # (Web Push itself, with no push service: sealed as the back end seals it, opened as a browser would.)
  bun "$here/push_check.mjs" "$here/out/live/server/main.js" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Calls: two browsers (pretend microphones, cameras and screens) in a room's call, a third person
# who is not admitted, the back end stopped and started under them. (Ports 5760-5769.)
real_rtc() {
  rm -rf "$here/out/rtc-src" "$here/out/rtc" "$here/out/rtc-data"
  mkdir -p "$here/out/rtc-src"
  cp "$here/rtc/app.mote" "$here/out/rtc-src/app.mote"
  "$mote" build "$here/out/rtc-src/app.mote" --out "$here/out/rtc" >/dev/null
  export MOTE_DATA="$here/out/rtc-data" MOTE_CALL_RECHECK=2
  export MOTE_STUN="stun:127.0.0.1:5761" MOTE_TURN="turn:127.0.0.1:5762,turn:127.0.0.1:5762?transport=tcp" MOTE_TURN_SECRET="s3cret-of-the-turn-server"
  (cd "$here/out/rtc" && exec bun server/main.js --port 5760 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5760
  GPU=1 MOTE_SERVER_PID=$pid RTC_OUT="$here/out/rtc" \
    CHROME_FLAGS="--use-fake-device-for-media-stream --use-fake-ui-for-media-stream --auto-select-desktop-capture-source=Entire --autoplay-policy=no-user-gesture-required --disable-features=WebRtcHideLocalIpsWithMdns" \
    node "$here/real.mjs" http://localhost:5760/ "$here/rtc.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  pkill -f "server/main.js --port 5760" 2>/dev/null
  unset MOTE_DATA MOTE_CALL_RECHECK MOTE_STUN MOTE_TURN MOTE_TURN_SECRET
}

# A ring pushed to the devices of people whose app is closed (tests/rtc_ring_push): the back end
# asked directly, with a push service of the test's own that opens what it is sent with the
# device's key (who is pushed to and what each reads; declined from a device, missed, answered on
# a line, the caller gone); then the service worker and the page in a full Chrome (shown with
# Answer and Decline, Answer heard by `on rtc.answer`, Decline the call `rtc.decline`, closed when
# over). Ports 8270 (the back end) and 8272 (the push service).
real_rtc_ring_push() {
  out="$here/out"
  rm -rf "$out/rtc_ring_push" "$out/rtc_ring_push-data"
  "$mote" build "$here/rtc_ring_push/app.mote" --out "$out/rtc_ring_push" >/dev/null || return
  taken 8270 && return
  taken 8272 && return
  (cd "$out/rtc_ring_push" && MOTE_PUSH_ALLOW=::1 MOTE_RING_TIME=2 MOTE_DATA="$out/rtc_ring_push-data" exec bun server/main.js --port 8270 >/dev/null 2>"$out/rtc_ring_push.log") &
  local server=$!
  ready "$server" 8270
  node "$here/rtc_ring_push.real.mjs" 2>&1
  echo "-- the service worker and the page, in a browser"
  local full=${CHROME:-}
  [ -z "$full" ] && full=$(find "$HOME/Library/Caches/ms-playwright" -type f -name "Google Chrome for Testing" 2>/dev/null | head -1)
  for c in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary"; do
    [ -z "$full" ] && [ -x "$c" ] && full=$c
  done
  CHROME="$full" node "$here/real.mjs" http://localhost:8270/ "$here/rtc_ring_push.page.mjs" 2>&1
  kill $server 2>/dev/null
  wait $server 2>/dev/null
  echo "what the back end logged: $(grep -c . "$out/rtc_ring_push.log") lines on standard error"
}

# Calls that prove their connections with a key the back end never has, and calls only through a
# relay: two browsers, a relay of the open line that can put Mallory (a third page) in the middle,
# and a TURN server of the test's own (tests/rtc_verify/relay.mjs). (Ports 8240-8259.)
real_rtc_verify() {
  rm -rf "$here/out/rtc-verify" "$here/out/rtc-verify-data"
  "$mote" build "$here/rtc_verify/app.mote" --out "$here/out/rtc-verify" >/dev/null
  (cd "$here/out/rtc-verify" && MOTE_DATA="$here/out/rtc-verify-data" MOTE_ORIGINS="http://localhost:8241" \
    MOTE_TURN="turn:127.0.0.1:8242" MOTE_TURN_SECRET="s3cret-of-the-turn-server" MOTE_RING_TIME=3 \
    exec bun server/main.js --port 8240 >/dev/null 2>&1) &
  local server=$!
  bun "$here/rtc_verify/relay.mjs" 8241 8240 8242 8243 8258 "s3cret-of-the-turn-server" >/dev/null 2>&1 &
  local relay=$!
  sleep 0.8
  GPU=1 RELAY_PORT=8241 \
    CHROME_FLAGS="--use-fake-device-for-media-stream --use-fake-ui-for-media-stream --autoplay-policy=no-user-gesture-required --disable-features=WebRtcHideLocalIpsWithMdns" \
    node "$here/real.mjs" http://localhost:8241/ "$here/rtc_verify.real.mjs"
  kill $server $relay 2>/dev/null
  wait $server $relay 2>/dev/null
  rm -rf "$here/out/rtc-verify" "$here/out/rtc-verify-data"
}

# A page with a back end: built, then run by Bun, which serves the page and answers its calls.
real_server() {
  "$mote" build "$here/server/app.mote" --out "$here/out/server" >/dev/null
  rm -rf "$here/out/server-data"
  (cd "$here/out/server" && MARGIN_RULE=A7 MOTE_DATA="$here/out/server-data" exec bun server/main.js --port 4912 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 4912
  node "$here/real.mjs" http://localhost:4912/ "$here/server.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# What a back end does besides answering: `proc`, `fs.folder`, `server start`, `server every`,
# `detach`, `net.send` and `net.stream` (against tests/tools.upstream.mjs, another machine on
# 5721). Then it is stopped with work under way and started again on the same data.
real_tools() {
  rm -rf "$here/out/tools-src" "$here/out/tools" "$here/out/tools-data" "$here/out/tools-work" "$here/out/tools.log"
  mkdir -p "$here/out/tools-src"
  cp "$here/tools/app.mote" "$here/out/tools-src/app.mote"
  "$mote" build "$here/out/tools-src/app.mote" --out "$here/out/tools" >/dev/null
  (cd "$here/out/tools" && MOTE_DATA="$here/out/tools-data" exec bun server/main.js --port 5720 >"$here/out/tools.log" 2>&1) &
  pid=$!
  ready "$pid" 5720
  node "$here/tools.real.mjs" first "$here/out/tools-work"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  sleep 0.2
  echo "programs it left running when it was stopped: $(pgrep -f 'sleep 321' | wc -l | tr -d ' ')"
  for said in '"block":"server start (app.mote:[0-9]*)".*this start fails on purpose' '"block":"breaks (detached)".*this detached work fails on purpose'; do
    grep -q "$said" "$here/out/tools.log" && echo "the log says: $said" || echo "the log does NOT say: $said"
  done
  (cd "$here/out/tools" && MOTE_DATA="$here/out/tools-data" exec bun server/main.js --port 5720 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5720
  node "$here/tools.real.mjs" again "$here/out/tools-work"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# `mote check --perf`: before any page has run, and after one has under
# `mote dev`. Times vary, so each is shown as N; the lines are sorted.
real_perf() {
  "$mote" dev "$here/perf/app.mote" --port 4879 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4879
  (cd "$here" && "$mote" check perf/app.mote --perf)
  node "$here/real.mjs" http://localhost:4879/ "$here/perf.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  (cd "$here" && "$mote" check perf/app.mote --perf) | sed -n '/^measured/,$p' | sed -E 's/[0-9.]+ ms/N ms/g' | tr -s ' ' | sort
}

# `mote dev` takes a change whole (tests/dev_swap.mjs, on 8640 and its back end on 8641): the
# program's source saved again and again (in two goes, as some editors do) while clients ask for
# its page, call its `server fn`, ask its back end for the page directly and hold its open line;
# every answer is the build before or after, or 503 with Retry-After, never an ENOENT or a page
# cut short; a change that breaks the build and the one that mends it; the line opened again.
real_dev_swap() {
  taken 8641 && return
  node "$here/dev_swap.mjs" "$mote" "$here/out/dev_swap" 8640
  rm -rf "$here/out/dev_swap"
}

# `shortcut` lines: chords the whole page hears, with real keys: with the keyboard nowhere, in
# a field (`fields`, Escape), on an element that takes the chord, under an `if`, in a component,
# in a dialog and a popover inside it, under a route, and from a used file.
real_shortcuts() {
  "$mote" build "$here/shortcuts/app.mote" --out "$here/out/shortcuts" --single >/dev/null
  node "$here/real.mjs" "$here/out/shortcuts/index.html" "$here/shortcuts.real.mjs"
}

# Where fns run, said once: `fns = "main"` and `[fns]` in mote.toml, a file's `fns` line, a
# fn's own word; what `check --perf` says of it, and whether a worker is asked when each runs.
real_fns_where() {
  (cd "$here" && "$mote" check fns_where/app.mote --perf) | grep -E '^(in a worker|kept on the page)'
  "$mote" build "$here/fns_where/app.mote" --out "$here/out/fns_where" --single >/dev/null
  node "$here/real.mjs" "$here/out/fns_where/index.html" "$here/fns_where.real.mjs"
}

# Modifier keys: on pointer events, as `keys.*`, and the chords an element takes from the browser.
real_keys() {
  "$mote" build "$here/keys/app.mote" --out "$here/out/keys" --single >/dev/null
  node "$here/real.mjs" "$here/out/keys/index.html" "$here/keys.real.mjs"
}

# `canvas scene=`: meshes, groups, materials, lights and a camera; drawn plain and lit.
real_three() {
  "$mote" build "$here/three/app.mote" --out "$here/out/three" --single >/dev/null
  GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" "$here/out/three/index.html" "$here/three.real.mjs"
}

# `three.extrude`: outlines pushed up (an L, a turned wedge, glass, a hole), drawn plain and lit, and outlines that draw nothing.
real_extrude() {
  "$mote" build "$here/extrude/app.mote" --out "$here/out/extrude" --single >/dev/null
  GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" "$here/out/extrude/index.html" "$here/extrude.real.mjs"
}

# Pictures on materials: `map`, `mapSize`, `grain`, `sides`, in `canvas scene=` and `boxes=`, drawn plain and lit, saved, and past the limit.
real_textures() {
  "$mote" build "$here/textures/app.mote" --out "$here/out/textures" --single >/dev/null
  GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" "$here/out/textures/index.html" "$here/textures.real.mjs"
}

# The 2D surface beyond flat shapes: gradients, contours, clips, blends, layers, text, reading back, typing.
real_draw2() {
  "$mote" build "$here/draw2/app.mote" --out "$here/out/draw2" --single >/dev/null
  node "$here/real.mjs" "$here/out/draw2/index.html" "$here/draw2.real.mjs"
}

# A page that says what can be done on it: the driver uses only the `mote-agent` block and `data-mote`.
real_agents() {
  "$mote" build "$here/agents/app.mote" --out "$here/out/agents" >/dev/null
  "$mote" serve "$here/out/agents" --port 4921 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 4921
  node "$here/real.mjs" http://localhost:4921/ "$here/agents.real.mjs"
  kill $pid 2>/dev/null
}

# Every drag ends, by each way it can be cut short: mouse and finger (tests/drags).
real_drags() {
  "$mote" build "$here/drags/app.mote" --out "$here/out/drags" --single >/dev/null
  node "$here/real.mjs" "$here/out/drags/index.html" "$here/drags.real.mjs"
}

# `swipe=` and `el.transform`, by finger and by mouse (tests/swipe).
real_swipe() {
  "$mote" build "$here/swipe/app.mote" --out "$here/out/swipe" --single >/dev/null
  node "$here/real.mjs" "$here/out/swipe/index.html" "$here/swipe.real.mjs"
}

# The kit's Carousel (tests/carousel).
# Long lists drawn in part (`for … virtual`): uneven rows, a million even ones, the window's scroll,
# across, cards, a thread with older messages, heads of groups, a wide table, keys, fingers (tests/virtual).
real_virtual() {
  "$mote" build "$here/virtual/app.mote" --out "$here/out/virtual" --single >/dev/null
  node "$here/real.mjs" "$here/out/virtual/index.html" "$here/virtual.real.mjs"
}

# The same with a back end: 100,000 orders read a hundred at a time as their places come into view.
real_virtual_paged() {
  out="$here/out"
  rm -rf "$out/virtual_paged" "$out/virtual_paged-data"
  "$mote" build "$here/virtual_paged/app.mote" --out "$out/virtual_paged" >/dev/null
  taken 6852 && return
  (cd "$out/virtual_paged" && MOTE_DATA="$out/virtual_paged-data" exec bun server/main.js --port 6852 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 6852
  node "$here/real.mjs" http://localhost:6852/ "$here/virtual_paged.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

real_carousel() {
  "$mote" build "$here/carousel/app.mote" --out "$here/out/carousel" --single >/dev/null
  node "$here/real.mjs" "$here/out/carousel/index.html" "$here/carousel.real.mjs"
}

# The kit's Drawer: the one that stays on the page, and the modal one; and under a phone's notch and bar (tests/drawer).
real_drawer() {
  "$mote" build "$here/drawer/app.mote" --out "$here/out/drawer" --single >/dev/null
  node "$here/real.mjs" "$here/out/drawer/index.html" "$here/drawer.real.mjs"
  echo "-- the screen's edges"
  "$mote" build "$here/drawer/edges.mote" --out "$here/out/drawer-edges" --single >/dev/null
  node "$here/real.mjs" "$here/out/drawer-edges/index.html" "$here/drawer_edges.real.mjs"
}

# `it` in handler blocks, events through components and on the built-in widgets, `watch`.
real_events2() {
  "$mote" build "$here/events2/app.mote" --out "$here/out/events2" --single >/dev/null
  node "$here/real.mjs" "$here/out/events2/index.html" "$here/events2.real.mjs"
}

# `drag=` and `dropped=`: carrying from one element to another, with a mouse and a finger.
real_drag() {
  "$mote" build "$here/drag/app.mote" --out "$here/out/drag" --single >/dev/null
  node "$here/real.mjs" "$here/out/drag/index.html" "$here/drag.real.mjs"
}

# Bytes made and written in Mote: on the page, in a worker fn, on the back end.
real_bytes() {
  "$mote" build "$here/bytes/app.mote" --out "$here/out/bytes" >/dev/null
  (cd "$here/out/bytes" && exec bun server/main.js --port 5400 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5400
  node "$here/real.mjs" http://localhost:5400/ "$here/bytes.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Tables: CSV as the world writes it, workbooks made by hand in both date systems, one written and
# read back, what is refused; through the back end too; and a million rows streamed from a picked file.
real_sheets() {
  "$mote" build "$here/sheets/app.mote" --out "$here/out/sheets" >/dev/null
  rm -rf "$here/out/sheets-data"
  (cd "$here/out/sheets" && MOTE_DATA="$here/out/sheets-data" exec bun server/main.js --port 6780 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 6780
  node "$here/real.mjs" http://localhost:6780/ "$here/sheets.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# What a page asks of the machine: several files, a folder, the clipboard, print, the whole screen.
real_desk() {
  "$mote" build "$here/desk/app.mote" --out "$here/out/desk" >/dev/null
  "$mote" serve "$here/out/desk" --port 5401 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 5401
  node "$here/real.mjs" http://localhost:5401/ "$here/desk.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# The picture battery's other formats (TIFF, GIF, BMP, WebP, raw previews), deep pictures and
# colour, on a bench page with the fixtures as its public files.
real_formats() {
  rm -rf "$here/out/formats-src"
  mkdir -p "$here/out/formats-src/public"
  cp "$here/formats/app.mote" "$here/out/formats-src/"
  cp "$here"/fixtures/img/formats/* "$here/out/formats-src/public/"
  cp "$here/fixtures/img/rgb8.png" "$here/fixtures/img/rgba8.png" "$here/fixtures/img/rgb16.png" "$here/fixtures/img/base444.jpg" "$here/out/formats-src/public/"
  "$mote" build "$here/out/formats-src/app.mote" --out "$here/out/formats" >/dev/null
  "$mote" serve "$here/out/formats" --port 5520 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 5520
  node "$here/real.mjs" http://localhost:5520/ "$here/formats.real.mjs"
  kill $pid 2>/dev/null
}

# What a page hears and knows of itself: a field's caret and selection, keys typed in fields,
# its own address, whether it is in front, and the small things beside them.
real_input2() {
  "$mote" build "$here/input2/app.mote" --out "$here/out/input2" >/dev/null
  rm -rf "$here/out/input2-data"
  (cd "$here/out/input2" && MOTE_DATA="$here/out/input2-data" exec bun server/main.js --port 5740 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5740
  node "$here/real.mjs" http://localhost:5740/ "$here/input2.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# What a large chat app asked of a page, second batch: a moment in a zone and a language, and
# the rest as each was built.
real_zone_lang_page() {
  "$mote" build "$here/zone_lang_page/app.mote" --out "$here/out/zone_lang_page" >/dev/null
  "$mote" serve "$here/out/zone_lang_page" --port 5805 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 5805
  node "$here/real.mjs" http://localhost:5805/ "$here/zone_lang_page.real.mjs"
  kill $pid 2>/dev/null
}

# What a large chat app's back end asked for, second batch, asked directly: a request that
# refuses the back end's own network at every step (two servers of this machine's stand for
# "the web" and "the inside"; the resolver is the test's own, `server_net/fake-dns.js`,
# with one name that answers differently the second time), and the rest as each was built.
real_server_net() {
  out="$here/out"
  rm -rf "$out/server_net-src" "$out/server_net" "$out/server_net-data" "$out/server_net.dns"
  # (Built from a copy: the schema's lock is written beside what is built.)
  mkdir -p "$out/server_net-src"
  cp "$here/server_net/app.mote" "$out/server_net-src/"
  "$mote" build "$out/server_net-src/app.mote" --out "$out/server_net" >/dev/null
  (cd "$out/server_net" && FAKE_DNS_LOG="$out/server_net.dns" NODE_EXTRA_CA_CERTS="$here/fixtures/tls/cert.pem" MOTE_DATA="$out/server_net-data" exec bun --preload "$here/server_net/fake-dns.js" server/main.js --port 5800 >/dev/null 2>"$out/server_net.log") &
  pid=$!
  sleep 0.6
  node "$here/server_net.real.mjs" "$out/server_net-data" "$out/server_net.dns" 2>&1
  echo "-- the page, in a browser"
  node "$here/real.mjs" http://localhost:5800/ "$here/server_net.page.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# What a large chat app asked of the language, a page and the kit, third batch: named slots
# across files, and the rest as each was built.
real_slots_page() {
  "$mote" build "$here/slots_page/app.mote" --out "$here/out/slots_page" >/dev/null
  "$mote" serve "$here/out/slots_page" --port 5810 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 5810
  node "$here/real.mjs" http://localhost:5810/ "$here/slots_page.real.mjs"
  kill $pid 2>/dev/null
}

# The same, of a page with a back end, which is stopped and started under it: `net.online`, and
# a call that finds nobody there.
real_page_backend() {
  "$mote" build "$here/page_backend/app.mote" --out "$here/out/page_backend" >/dev/null
  rm -rf "$here/out/page_backend-data"
  export MOTE_DATA="$here/out/page_backend-data"
  (cd "$here/out/page_backend" && exec bun server/main.js --port 5811 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5811
  MOTE_SERVER_PID=$pid PAGE_BACKEND_OUT="$here/out/page_backend" node "$here/real.mjs" http://localhost:5811/ "$here/page_backend.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  pkill -f "server/main.js --port 5811" 2>/dev/null
  unset MOTE_DATA
}

# What a large chat app asked of sound and of the page's own face, third batch: a microphone
# recorded and measured (the browser's pretend one, which beeps), an `audio` led from the page,
# sounds with no element, the title and the badge, uploads that each say how far they are.
# The browser keeps its rule about sound (none until the page was pressed): no flag lifts it.
real_media_page() {
  out="$here/out"
  rm -rf "$out/media_page-src" "$out/media_page" "$out/media_page-data"
  # (Built from a copy: the schema's lock is written beside what is built.)
  mkdir -p "$out/media_page-src"
  cp -R "$here/media_page/." "$out/media_page-src/"
  "$mote" build "$out/media_page-src/app.mote" --out "$out/media_page" >/dev/null
  (cd "$out/media_page" && MOTE_DATA="$out/media_page-data" exec bun server/main.js --port 5830 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5830
  CHROME_FLAGS="--use-fake-device-for-media-stream --use-fake-ui-for-media-stream" \
    node "$here/real.mjs" http://localhost:5830/ "$here/media_page.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# What a large chat app asked of the model engine, third batch (ports 5840-5842: the back end; a
# slow server of the test's own; a second back end). Reads that go on beside another call's
# `atomic` block (which waits 1.5 s on the slow server), a write that waits for it, a block that
# fails, many readers beside many writers; `T.take` by eight drainers at once; `caller.page` and
# the order of a write's steps; and models named as the kit's components are, on the back end
# and in a page. How long things took is written to out/engine_scale.times, not printed.
real_engine_scale() {
  out="$here/out"
  rm -rf "$out/engine_scale-src" "$out/engine_scale" "$out/engine_scale-data" "$out/engine_scale-names" "$out/engine_scale-names-data"
  # (Built from a copy: the schema's lock is written beside what is built.)
  mkdir -p "$out/engine_scale-src"
  cp -R "$here/engine_scale/." "$out/engine_scale-src/"
  "$mote" build "$out/engine_scale-src/app.mote" --out "$out/engine_scale" | sed -n '/^models/,$p'
  (cd "$out/engine_scale" && MOTE_DATA="$out/engine_scale-data" exec bun server/main.js --port 5840 >/dev/null 2>"$out/engine_scale.log") &
  pid=$!
  ready "$pid" 5840
  node "$here/engine_scale.real.mjs" "$out/engine_scale-data" "$out/engine_scale.times" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "what the back end logged: $(grep -c . "$out/engine_scale.log") lines"
  "$mote" build "$out/engine_scale-src/names/app.mote" --out "$out/engine_scale-names" >/dev/null
  (cd "$out/engine_scale-names" && MOTE_DATA="$out/engine_scale-names-data" exec bun server/main.js --port 5842 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5842
  node "$here/engine_scale.names.mjs" 2>&1
  node "$here/real.mjs" http://localhost:5842/ "$here/engine_scale.page.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Every database safe for more than one process, and snapshots: each file kept with a
# write-ahead log, the back end stopped hard (SIGKILL) in the middle of a burst of writes and
# nothing that was answered lost, a snapshot taken on the timer, never served, and put back
# with `mote restore`. The driver starts and stops the back end itself. Port 5871.
real_wal_snapshots() {
  out="$here/out"
  rm -rf "$out/wal_snapshots-src" "$out/wal_snapshots" "$out/wal_snapshots-data"
  # (Built from a copy: the schema's lock is written beside what is built.)
  mkdir -p "$out/wal_snapshots-src"
  cp "$here/wal_snapshots/app.mote" "$out/wal_snapshots-src/"
  "$mote" build "$out/wal_snapshots-src/app.mote" --out "$out/wal_snapshots" >/dev/null
  node "$here/wal_snapshots.real.mjs" "$out/wal_snapshots" "$out/wal_snapshots-data" "$mote" 2>&1
}

# One database for several apps: two different programs (the shop's app and the customers',
# which take their models from one package), two back ends, one MOTE_SQL folder. Started at
# the same instant on an empty folder; a write in one in the other's `live` lists; a model
# one app only reads; forged change records; events; `server every … once`; an `atomic`
# block in one and a write in the other; files; programs the database refuses. Then a page
# of each, in two browsers. The driver starts and stops the back ends itself. Ports 5872-5876.
real_shared_db() {
  out="$here/out"
  rm -rf "$out"/shared_db-*
  # (Built from a copy: each program's schema lock is written beside it.)
  cp -R "$here/shared_db" "$out/shared_db-src"
  echo "-- what the customers' app may not say"
  "$mote" check "$out/shared_db-src/customer/writes.mote" 2>&1 | sed "s|$out/shared_db-src/||"
  echo "-- mote check --against: two programs' models, compared before either is started"
  for other in customer kiosk rogue_type rogue_must newer; do
    (cd "$out/shared_db-src" && "$mote" check pro/app.mote --against "$other/app.mote" 2>&1; echo "  (exit $?)")
  done
  for app in pro customer kiosk rogue_type rogue_must newer; do
    "$mote" build "$out/shared_db-src/$app/app.mote" --out "$out/shared_db-$app" | sed -n '/^models/,$p' | sed "s/^models/$app: models/"
  done
  bun "$here/shared_db.real.mjs" "$out" "$mote" 2>&1
  echo "-- a page of each, in two browsers"
  (cd "$out/shared_db-pro" && STAFF_KEY=the-key WHO=pro MOTE_SQL="file:$out/shared_db-db" MOTE_DATA="$out/shared_db-pro-data" exec bun server/main.js --port 5872 >/dev/null 2>&1) &
  pid=$!
  (cd "$out/shared_db-customer" && MOTE_SQL="file:$out/shared_db-db" MOTE_DATA="$out/shared_db-customer-data" exec bun server/main.js --port 5873 >/dev/null 2>&1) &
  pid2=$!
  ready "$pid" 5872; ready "$pid2" 5873
  node "$here/real.mjs" http://localhost:5873/ "$here/shared_db.page.mjs"
  kill $pid $pid2 2>/dev/null
  wait $pid $pid2 2>/dev/null
}

# What a large chat app's back end asked for, third batch, the part about notifications, keyed
# hashes, a download's name, the next nine o'clock in a zone and a picture kept beside a file,
# asked directly and mostly by someone hostile (ports 5817-5819: the back end; a push service of
# the test's own, which the back end is told it may send to; a server nobody should reach).
# `notify_part` is the whole of it, for a run that has other parts to call.
notify_part() {
  out="$here/out"
  rm -rf "$out/notify-src" "$out/notify" "$out/notify-data"
  # (Built from a copy: the schema's lock is written beside what is built.)
  mkdir -p "$out/notify-src"
  cp "$here/notify/app.mote" "$out/notify-src/"
  "$mote" build "$out/notify-src/app.mote" --out "$out/notify" >/dev/null
  (cd "$out/notify" && MOTE_PUSH_ALLOW=::1 MOTE_MAX_FILE=3000 MOTE_DATA="$out/notify-data" exec bun server/main.js --port 5817 >/dev/null 2>"$out/notify.log") &
  n3pid=$!
  ready "$n3pid" 5817
  node "$here/notify.real.mjs" "$out/notify-data" 2>&1
  echo "-- the page, in a browser"
  # (The headless shell the other tests use never shows a notification, whatever it is allowed:
  # this page runs in a full Chrome, headless, the one that is installed beside the shell.)
  n3full=${CHROME:-}
  [ -z "$n3full" ] && n3full=$(find "$HOME/Library/Caches/ms-playwright" -type f -name "Google Chrome for Testing" 2>/dev/null | head -1)
  for c in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary"; do
    [ -z "$n3full" ] && [ -x "$c" ] && n3full=$c
  done
  CHROME="$n3full" node "$here/real.mjs" http://localhost:5817/ "$here/notify.page.mjs"
  kill $n3pid 2>/dev/null
  wait $n3pid 2>/dev/null
}
real_notify() {
  notify_part
}

# What a large chat app's back end asked for, third batch: full-text search on a model, under
# its rules, asked directly by two people and by nobody (tests/fulltext_server.real.mjs: what
# none of them can find, count, page past or have quoted to them; the index's own syntax typed
# as words; the caps), then by a page (a `live` search, and a `local model` searched in the
# page); then the schema changes (tests/fulltext_server/v2.mote) and the back end, started again,
# has the indexes follow. Ports 5815 and 5816. The notifications' part runs after it.
real_fulltext_server() {
  out="$here/out"
  rm -rf "$out/fulltext_server-src" "$out/fulltext_server" "$out/fulltext_server-data"
  # (Built from a copy: the schema's lock is written beside what is built.)
  mkdir -p "$out/fulltext_server-src"
  cp "$here/fulltext_server/app.mote" "$out/fulltext_server-src/app.mote"
  "$mote" build "$out/fulltext_server-src/app.mote" --out "$out/fulltext_server" | sed -n '/^models/,$p'
  (cd "$out/fulltext_server" && MOTE_DATA="$out/fulltext_server-data" exec bun server/main.js --port 5815 >/dev/null 2>"$out/fulltext_server.log") &
  pid=$!
  ready "$pid" 5815
  MOTE="$mote" node "$here/fulltext_server.real.mjs" 2>&1
  echo "-- the page, in a browser"
  node "$here/real.mjs" http://localhost:5815/ "$here/fulltext_server.page.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  # The schema changes: an index for a model that had none, an index with other fields, a
  # field and a model with new names, an index taken away. The back end is started again on the same data.
  echo "-- the schema changes"
  cp "$here/fulltext_server/v2.mote" "$out/fulltext_server-src/app.mote"
  "$mote" migrate "$out/fulltext_server-src/app.mote" --plan
  "$mote" build "$out/fulltext_server-src/app.mote" --out "$out/fulltext_server" >/dev/null
  (cd "$out/fulltext_server" && MOTE_DATA="$out/fulltext_server-data" exec bun server/main.js --port 5815 >/dev/null 2>>"$out/fulltext_server.log") &
  pid=$!
  ready "$pid" 5815
  node "$here/fulltext_server.after.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- notifications, keyed hashes, a download's name, the next nine o'clock, a picture beside a file"
  notify_part
}

# Calls between back ends: two programs, the shop that is called and the planner
# that calls it (tests/peer_calls/design.mote on 5850, planner.mote on 5851), sharing a secret and
# their accounts. A typed call across with a shape, with bytes each way, as whoever is signed
# in; what the shop refuses, in its words, in the planner's page; an answer of the wrong shape
# refused. Then someone with no secret, with an old signed request, with a changed one, with
# another secret (the planner again on 5852); and the secret changed (the shop on 5853 with
# `new,old`). Last, declarations that have drifted, held against the shop's program.
real_peer_calls() {
  out="$here/out"
  rm -rf "$out"/peer_calls-*
  old=3f1c9a52e0b74d86a1f0c2d4e6b8a0c1d3e5f7a9
  new=9b7d5f3e1c0a8e6d4b2f0a1c3e5d7f9b1a3c5e7d
  for app in design planner; do
    mkdir -p "$out/peer_calls-$app-src"
    cp "$here/peer_calls/$app.mote" "$out/peer_calls-$app-src/app.mote"
    "$mote" build "$out/peer_calls-$app-src/app.mote" --out "$out/peer_calls-$app" | sed -n 's/^.*: the back end, answering/the back end answers/p;s/^  only on the back end/  only on the back end/p'
  done
  echo "-- no secret, no start"
  (cd "$out/peer_calls-design" && (MOTE_DATA="$out/peer_calls-none-data" bun server/main.js --port 5854 2>&1; echo "the shop stopped with $?") | grep -E "mote:|stopped")
  (cd "$out/peer_calls-planner" && (MOTE_PEER_SECRET=short MOTE_DATA="$out/peer_calls-none-data" bun server/main.js --port 5854 2>&1; echo "the planner stopped with $?") | grep -E "mote:|stopped")
  (cd "$out/peer_calls-design" && MOTE_PEER_SECRET=$old MOTE_MAX_BODY=200000 MOTE_ACCOUNTS="$out/peer_calls-accounts" MOTE_DATA="$out/peer_calls-design-data" exec bun server/main.js --port 5850 >"$out/peer_calls-design.out" 2>"$out/peer_calls-design.log") &
  shop=$!
  (cd "$out/peer_calls-planner" && MOTE_PEER_SECRET=$old DESIGN_URL=http://localhost:5850/ MOTE_ACCOUNTS="$out/peer_calls-accounts" MOTE_DATA="$out/peer_calls-planner-data" exec bun server/main.js --port 5851 >"$out/peer_calls-planner.out" 2>"$out/peer_calls-planner.log") &
  planner=$!
  (cd "$out/peer_calls-planner" && MOTE_PEER_SECRET=$new DESIGN_URL=http://localhost:5850 MOTE_DATA="$out/peer_calls-stranger-data" exec bun server/main.js --port 5852 >"$out/peer_calls-stranger.out" 2>"$out/peer_calls-stranger.log") &
  stranger=$!
  (cd "$out/peer_calls-design" && MOTE_PEER_SECRET="$new, $old" MOTE_DATA="$out/peer_calls-rotated-data" exec bun server/main.js --port 5853 >/dev/null 2>&1) &
  rotated=$!
  bun "$here/peer_calls.real.mjs" $old $new "$out/peer_calls-design" "$out/peer_calls-planner" 2>&1
  echo "-- the planner's page, in a browser"
  node "$here/real.mjs" http://localhost:5851/ "$here/peer_calls.page.mjs"
  kill $shop $planner $stranger $rotated 2>/dev/null
  wait $shop $planner $stranger $rotated 2>/dev/null
  echo "-- what was logged: a fault says the call and where it went; what was refused with fail, or caught, is not there"
  echo "the planner's faults: $(grep -c '"msg":"fault"' "$out/peer_calls-planner.out"), and on standard error: $(grep -c . "$out/peer_calls-planner.log") lines"
  echo "the planner with another secret: $(grep '"msg":"fault"' "$out/peer_calls-stranger.out" | sed -E 's/.*"words":"([^"]*)".*/\1/' | sort -u)"
  # One call, one id: the driver sent `kinds` to the planner under an id of its own; the calls the
  # planner then made to the shop are in the shop's log under that id, each marked as a back end's.
  id=c4c4c4c4c4c4c4c4c4c4c4c4
  echo "the planner's line for the call: $(grep "\"id\":\"$id\"" "$out/peer_calls-planner.out" | grep '"msg":"call"' | sed -E 's/.*"call":"([^"]*)".*"status":"([^"]*)".*/\1 \2/')"
  echo "the shop's lines under the same id: $(grep "\"id\":\"$id\"" "$out/peer_calls-design.out" | grep '"msg":"call"' | sed -E 's/.*"call":"([^"]*)".*"status":"([^"]*)","ms":[0-9]+(,"peer":true)?.*/\1 \2\3/' | sort | tr '\n' ';' | sed 's/,"peer":true/ (a back end asked)/g')"
  echo "the shop's fault under it: $(grep "\"id\":\"$id\"" "$out/peer_calls-design.out" | grep '"msg":"fault"' | sed -E 's/.*"call":"([^"]*)".*"where":"([^"]*)".*/\1 (\2)/')"
  # Asking for a fn between back ends without the secret is no fault, and no line unless the log is at debug.
  echo "lines the shop wrote for requests it did not take as a back end's: $(grep '"msg":"call"' "$out/peer_calls-design.out" | grep -v '"peer":true' | grep -cE '"call":"(receiveKitchen|whoAmI|weigh|count)"'); its faults in all: $(grep -c '"msg":"fault"' "$out/peer_calls-design.out")"
  echo "-- declarations held against the other program"
  (cd "$here" && "$mote" check peer_calls/drifted.mote --against peer_calls/design.mote 2>&1; echo "(it ended with $?)")
  (cd "$here" && "$mote" check peer_calls/planner.mote --against "$out/peer_calls-design/server/api.json" 2>&1; echo "(it ended with $?)")
  (cd "$here" && "$mote" check peer_calls/drifted.mote --against peer_calls/design.mote --json | cut -c1-120)
  echo "-- one --against, both kinds: a model the two keep in one database, and a call"
  (cd "$here" && "$mote" check peer_calls/both.mote --against peer_calls/ledger.mote 2>&1; echo "(it ended with $?)")
  (cd "$here" && "$mote" check peer_calls/both.mote --against peer_calls/ledger.mote --json | sed 's/},{/},\n {/g')
  echo "-- several, and an api.json: the calls are looked for in all of them, the models compared with the entry"
  (cd "$here" && ("$mote" check peer_calls/both.mote --against peer_calls/design.mote --against peer_calls/ledger.mote 2>&1; echo "(it ended with $?)") | cut -c1-150)
  # (Built from a copy: the schema's lock is written beside what is built.)
  mkdir -p "$out/peer_calls-ledger-src"
  cp "$here/peer_calls/ledger.mote" "$out/peer_calls-ledger-src/app.mote"
  "$mote" build "$out/peer_calls-ledger-src/app.mote" --out "$out/peer_calls-ledger" >/dev/null
  (cd "$here" && ("$mote" check peer_calls/both.mote --against "$out/peer_calls-ledger/server/api.json" 2>&1; echo "(it ended with $?)") | sed "s|$out/||")
  echo "-- nothing of either kind to compare"
  (cd "$here" && "$mote" check peer_calls/design.mote --against peer_calls/ledger.mote 2>&1; echo "(it ended with $?)")
}

# A back end described: tests/api_described/app.mote built with `--api`, twice. What
# server/api.json says, whole; that the three files are the same from one build to the next
# and are never served; what openapi.json holds; and the back end, on 5855, driven through
# the generated client.ts by a Bun script (Bun runs TypeScript as it is: the types are not
# checked here, for nothing on this machine checks them without a download).
real_api_described() {
  out="$here/out"
  rm -rf "$out"/api_described-*
  mkdir -p "$out/api_described-src"
  cp "$here/api_described/app.mote" "$out/api_described-src/app.mote"
  "$mote" build "$out/api_described-src/app.mote" --out "$out/api_described" --api | sed -n 's/^.*: the back end, answering/the back end answers/p;s/^  described in/  described in/p'
  "$mote" build "$out/api_described-src/app.mote" --out "$out/api_described-again" --api >/dev/null
  echo "without --api: $(mkdir -p "$out/api_described-plain" && "$mote" build "$out/api_described-src/app.mote" --out "$out/api_described-plain" >/dev/null && ls "$out/api_described-plain/server" | tr '\n' ' ')"
  (cd "$out/api_described" && MOTE_PEER_SECRET=0123456789abcdef0123456789abcdef SHOP_NAME="the shop" MOTE_DATA="$out/api_described-data" exec bun server/main.js --port 5855 >"$out/api_described.out" 2>"$out/api_described.log") &
  pid=$!
  bun "$here/api_described.real.mjs" "$out/api_described" "$out/api_described-again" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# The back end's log (tests/server_log): a page's calls in a browser, each one line of JSON under
# the id the page was answered with, and a fault's id in the page and in the log
# (tests/server_log.page.mjs); then the back end started several times with its output read: a
# secret, the levels, `mote dev`'s form, and what a caller cannot write (tests/server_log.real.mjs, on 5961).
real_server_log() {
  out="$here/out"
  rm -rf "$out/server_log-src" "$out/server_log" "$out/server_log-data" "$out/server_log.log"
  mkdir -p "$out/server_log-src"
  cp "$here/server_log/app.mote" "$out/server_log-src/app.mote"
  "$mote" build "$out/server_log-src/app.mote" --out "$out/server_log" | sed -n 's/^.*: the back end, answering/the back end answers/p'
  (cd "$out/server_log" && MOTE_DATA="$out/server_log-data" API_KEY=example-key-0123456789 SHORT=12345 exec bun server/main.js --port 5960 >"$out/server_log.log" 2>&1) &
  pid=$!
  ready "$pid" 5960
  C1_LOG="$out/server_log.log" node "$here/real.mjs" http://localhost:5960/ "$here/server_log.page.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  node "$here/server_log.real.mjs" "$out/server_log" "$out/server_log-data" 2>&1
}

# Failures have a kind (tests/failure_kinds): what a page is told for each, what `on failure`
# hears and what it does not, what the back end's `server on failure` heard of a call, a route,
# a live value and a block on a timer; then the back end is stopped, and a call is `offline`.
real_failure_kinds() {
  out="$here/out"
  rm -rf "$out/failure_kinds-src" "$out/failure_kinds" "$out/failure_kinds-data"
  mkdir -p "$out/failure_kinds-src"
  cp "$here/failure_kinds/app.mote" "$out/failure_kinds-src/app.mote"
  "$mote" build "$out/failure_kinds-src/app.mote" --out "$out/failure_kinds" | sed -n 's/^.*: the back end, answering/the back end answers/p'
  (cd "$out/failure_kinds" && MOTE_DATA="$out/failure_kinds-data" MOTE_MAX_BODY=20000 exec bun server/main.js --port 5951 >"$out/failure_kinds.log" 2>&1) &
  pid=$!
  ready "$pid" 5951
  MOTE_SERVER_PID=$pid node "$here/real.mjs" http://localhost:5951/ "$here/failure_kinds.page.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "faults in the back end's log, by where: $(grep -o '"msg":"fault"[^}]*"where":"[a-z ]*"' "$out/failure_kinds.log" | sed 's/.*"where":"//; s/"//' | sort | uniq -c | tr -s ' ' | tr '\n' ';' | sed 's/,"peer":true/ (a back end asked)/g')"
}

# Stopping (tests/stopping): a back end told to stop while a call is being answered, twice, and
# with a call that outlasts the time allowed (tests/stopping.real.mjs, on 5963); then a page whose
# back end is stopped and replaced: its call is answered, its line is told, and it comes back
# (tests/stopping.page.mjs, on 5962).
real_stopping() {
  out="$here/out"
  rm -rf "$out/stopping-src" "$out/stopping" "$out/stopping-data" "$out/stopping-page-data"
  mkdir -p "$out/stopping-src"
  cp "$here/stopping/app.mote" "$out/stopping-src/app.mote"
  "$mote" build "$out/stopping-src/app.mote" --out "$out/stopping" | sed -n 's/^.*: the back end, answering/the back end answers/p'
  node "$here/stopping.real.mjs" "$out/stopping" "$out/stopping-data" 2>&1
  echo "-- a page, while its back end is stopped and another started"
  (cd "$out/stopping" && MOTE_DATA="$out/stopping-page-data" MOTE_BYE_MS=3000 exec bun server/main.js --port 5962 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5962
  MOTE_SERVER_PID=$pid C1_DIST="$out/stopping" C1_DATA="$out/stopping-page-data" node "$here/real.mjs" http://localhost:5962/ "$here/stopping.page.mjs"
  wait $pid 2>/dev/null
  echo "the first back end's exit code: $?"
  pkill -f "server/main.js --port 5962" 2>/dev/null
}

# The built app, served by its own back end (tests/static_serve): what may be kept and what is
# asked for again, the page's tag, gzip, a part of a big file, and the Dockerfile and
# .env.example a build writes, which nobody is served (tests/static_serve.real.mjs).
real_static_serve() {
  out="$here/out"
  rm -rf "$out/static_serve-src" "$out/static_serve"
  mkdir -p "$out/static_serve-src"
  cp -R "$here/static_serve/." "$out/static_serve-src/"
  # (A big file that does not compress, made here: it is asked for in parts.)
  node -e 'let s=7;const b=Buffer.alloc(1500000);for(let i=0;i<b.length;i++){s=(s*1103515245+12345)&0x7fffffff;b[i]=s>>16}require("fs").writeFileSync(process.argv[1],b)' "$out/static_serve-src/public/big.bin"
  "$mote" build "$out/static_serve-src/app.mote" --out "$out/static_serve" | sed -n 's/^.*: the back end, answering/the back end answers/p;s/^  for whoever runs it: .*Dockerfile and .*\.env\.example/  for whoever runs it: Dockerfile and .env.example/p'
  printf 'GREETING=salut\n' > "$out/static_serve/.env"
  (cd "$out/static_serve" && exec bun server/main.js --port 5953 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5953
  node "$here/static_serve.real.mjs" "$out/static_serve" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- mote serve, of the same folder"
  "$mote" serve "$out/static_serve" --port 5954 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 5954
  for path in /Dockerfile /.env.example /.env /notes.txt; do
    echo "$path: $(curl -s -o /dev/null -w '%{http_code}' "http://localhost:5954$path")"
  done
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Who may do what: `mote check --access`. The table of tests/check_access/app.mote,
# whole (a small program with every construct, and each thing worth a look); then, by a Bun
# script, one model and one call of it, the same as data, the exit codes, and Slick
# (examples/slick): that the three rules a review by hand found too open are each there.
# Nothing is built and nothing runs: the command only reads.
real_check_access() {
  (cd "$here" && "$mote" check check_access/app.mote --access)
  bun "$here/check_access.real.mjs" "$mote" "$here" 2>&1
}

# Lists kept by their rows: a write sends the pages that hold a `live` read of a model the row
# that changed, and each page puts it in the value it holds. Two browsers on one page that
# keeps every kind of read (a list of 500 in order with `last`, a limit, ties, no order, text
# in order, `any`, `with`, count, has, one, get); the back end says after each row what the
# whole value comes to (MOTE_ROWS_CHECK), and the pages count how often theirs was the same.
# Port 5880.
d1b_run() {
  out="$here/out"
  rm -rf "$out/$1-src" "$out/$1" "$out/$1-data"
  # (Built from a copy: the schema's lock is written beside what is built.)
  mkdir -p "$out/$1-src"
  cp -R "$here/$1/." "$out/$1-src/"
  "$mote" build "$out/$1-src/app.mote" --out "$out/$1" | sed -n '/^models/,$p'
  (cd "$out/$1" && MOTE_ROWS_CHECK=1 MOTE_DATA="$out/$1-data" exec bun server/main.js --port $2 >"$out/$1.out" 2>"$out/$1.log") &
  pid=$!
  ready "$pid" $2
  node "$here/real.mjs" http://localhost:$2/ "$here/$1.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  # (Its log is standard output, a line of JSON each: the warnings and faults in it are counted.)
  echo "what the back end logged: $(grep -c . "$out/$1.log") lines on standard error, $(grep -cE '"level":"(warn|error)"' "$out/$1.out") warnings or faults in its log"
}
real_live_rows() {
  d1b_run live_rows 5880
}

# The same, and what a page must never be sent: rules that look into another model, at the
# row a reference points at, and at the row and `me`; a hidden field and a private one.
# Three browsers (two people and nobody); every frame each socket is sent is read. Port 5882.
real_live_rules() {
  d1b_run live_rules 5882
}

# The same across two programs at one database (MOTE_SQL): rows one writes reach the other's
# pages as rows, read again by their key; a record no write made changes nothing. Ports 5884, 5885.
real_live_shared() {
  out="$here/out"
  rm -rf "$out"/live_shared-*
  cp -R "$here/live_shared" "$out/live_shared-src"
  for app in desk floor; do
    "$mote" build "$out/live_shared-src/$app/app.mote" --out "$out/live_shared-$app" >/dev/null
  done
  # (The floor's first: it declares a field the desk's does not, and makes the tables.)
  (cd "$out/live_shared-floor" && MOTE_ROWS_CHECK=1 MOTE_SQL="file:$out/live_shared-db" MOTE_DATA="$out/live_shared-floor-data" exec bun server/main.js --port 5885 >"$out/live_shared-floor.out" 2>"$out/live_shared-floor.log") &
  pid2=$!
  ready "$pid2" 5885
  (cd "$out/live_shared-desk" && MOTE_ROWS_CHECK=1 MOTE_SQL="file:$out/live_shared-db" MOTE_DATA="$out/live_shared-desk-data" exec bun server/main.js --port 5884 >"$out/live_shared-desk.out" 2>"$out/live_shared-desk.log") &
  pid=$!
  ready "$pid" 5884
  node "$here/real.mjs" http://localhost:5884/ "$here/live_shared.real.mjs"
  kill $pid $pid2 2>/dev/null
  wait $pid $pid2 2>/dev/null
  echo "what the back ends logged: $(cat "$out/live_shared-desk.log" "$out/live_shared-floor.log" | grep -c .) lines on standard error, $(cat "$out/live_shared-desk.out" "$out/live_shared-floor.out" | grep -cE '"level":"(warn|error)"') warnings or faults in their logs"
}

# `job fn`, in a back end that is really running: tests/jobs/. What the checker
# refuses first (a page's call of one, bytes, an answer; `server at` that names no time); then a
# job queued by a call and run after it, with its lines in the log; one that is refused, tried
# again and given up on (`server on jobFailed`), `jobs.retry`; a fault and a run that is too
# long; a job queued inside `atomic`; `unique`, `.in`, `.at`, `jobs.cancel`; that no call of a
# page's reaches any of it; a job that outlives a back end that is killed, and one whose worker
# is killed mid-run; stopping (a job let finish, one let go); MOTE_JOBS=0; `as me`; and two back
# ends of the program at one database beside another program with a job of the same name
# (tests/jobs.real.mjs: 6130 and 6132, the other program on 6133, the run's own hook on 6131).
real_jobs() {
  out="$here/out"
  rm -rf "$out/jobs" "$out/jobs-other" "$out/jobs-src" "$out/jobs-other-src" "$out/jobs-bad-src"
  mkdir -p "$out/jobs-src" "$out/jobs-other-src" "$out/jobs-bad-src"
  cp "$here/jobs/app.mote" "$out/jobs-src/app.mote"
  cp "$here/jobs/other.mote" "$out/jobs-other-src/app.mote"
  cp "$here/jobs/bad.mote" "$out/jobs-bad-src/app.mote"
  echo "-- what a job fn may not be"
  "$mote" check "$out/jobs-bad-src/app.mote" 2>&1 | sed "s|$out/jobs-bad-src/||"
  "$mote" build "$out/jobs-src/app.mote" --out "$out/jobs" | sed -n 's/^.*: the back end, answering/the back end answers/p'
  "$mote" build "$out/jobs-other-src/app.mote" --out "$out/jobs-other" >/dev/null
  bun "$here/jobs.real.mjs" "$out" 2>&1
}

# `server at`, by the machine's own clock: a program whose blocks are due at the next
# minute (by UTC's clock, by Tokyo's, on today's day, on tomorrow's), started twice at one
# database: one back end runs each; and a moment both were down for is made up at the next start,
# once, unless it is more than MOTE_AT_LATE ago (tests/server_at.real.mjs, on 6135 and 6136).
# It waits for the minute: up to 70 seconds.
real_server_at() {
  bun "$here/server_at.real.mjs" "$here/out" "$mote" 2>&1
}

# `mote test`: tests/mote_test/app.mote, a back end with rules, hooks, jobs, a schedule
# and requests to another service, and its own `test` blocks. What `mote check` says of tests
# that are wrong; every test run; some picked by a word of their names; as JSON; what a failure
# prints, each kind of it (failing.mote), and the status it ends with; and that a build has none
# of it. No port: a test's back end listens to nothing.
real_mote_test() {
  out="$here/out"
  rm -rf "$out/mote_test-src" "$out/mote_test"
  mkdir -p "$out/mote_test-src"
  cp "$here"/mote_test/*.mote "$out/mote_test-src/"
  echo "-- mote check reads tests too"
  "$mote" check "$out/mote_test-src/bad.mote" 2>&1 | sed "s|$out/mote_test-src/||"
  echo "-- mote test"
  "$mote" test "$out/mote_test-src/app.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote test app.mote muted"
  "$mote" test "$out/mote_test-src/app.mote" muted 2>&1
  echo "-- mote test app.mote clock --json"
  "$mote" test "$out/mote_test-src/app.mote" clock --json 2>&1 | sed -E 's/"ms":[0-9]+/"ms":N/g'
  echo "-- mote test app.mote nothing-of-that-name"
  "$mote" test "$out/mote_test-src/app.mote" nothing-of-that-name 2>&1
  echo "-- tests that fail"
  "$mote" test "$out/mote_test-src/failing.mote" 2>&1
  echo "  (exit $?)"
  echo "-- a build has no test in it"
  "$mote" build "$out/mote_test-src/app.mote" --out "$out/mote_test" | sed -n 's/^.*: the back end, answering/the back end answers/p'
  echo "the harness, or a test's line, in the built back end: $(grep -c 'TLN(\|TEXP(\|MOTE\$' "$out/mote_test/server/main.js")"
}

# `test "…" page`: tests/page_tests/app.mote, a page drawn ahead with a model, a live list and a
# timer, and tests that drive it in a browser the harness opens (press, type, see, the back end
# asked in the same test, another person, a phone, the one clock); failing.mote, what each kind
# of failure of the page prints; and that neither a build nor a plain test's module has any of
# it. No port is named: each test's back end takes a free one.
real_page_tests() {
  out="$here/out"
  rm -rf "$out/page_tests-src" "$out/page_tests"
  mkdir -p "$out/page_tests-src"
  cp "$here"/page_tests/*.mote "$out/page_tests-src/"
  echo "-- mote test"
  "$mote" test "$out/page_tests-src/app.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote test app.mote clock --json"
  "$mote" test "$out/page_tests-src/app.mote" clock --json 2>&1 | sed -E 's/"ms":[0-9]+/"ms":N/g'
  echo "-- tests that fail"
  "$mote" test "$out/page_tests-src/failing.mote" 2>&1
  echo "  (exit $?)"
  echo "-- a build has no test in it"
  "$mote" build "$out/page_tests-src/app.mote" --out "$out/page_tests" >/dev/null 2>&1
  echo "the harness, or a test's line, in the built back end: $(grep -c 'TPG(\|TLN(\|MOTE\$' "$out/page_tests/server/main.js")"
}

# Usage (E2): the extension in extensions/usage, taken by a small shop, three ways. With
# usage=on: what a browser does is gathered and the admin's panel prints it; a second
# browser signed out is another person; what a page cannot read, forge or flood; a browser
# that asks not to be tracked; the panel in light, dark and at a phone's width. With
# usage="signed in": nobody signed out is counted. With no usage: nothing on the wire,
# nothing kept, and nothing of it in what was built.
real_e2_usage() {
  out="$here/out"
  rm -rf "$out/e2_usage-src" "$out/e2_usage-on" "$out/e2_usage-signed" "$out/e2_usage-off" "$out/e2_usage-data"
  for mode in on signed off; do
    mkdir -p "$out/e2_usage-src/$mode"
    printf '[packages]\nusage = "%s"\n' "$here/../extensions/usage" > "$out/e2_usage-src/$mode/mote.toml"
  done
  cp "$here/e2_usage/app.mote" "$out/e2_usage-src/on/app.mote"
  sed 's/ usage=on/ usage="signed in"/' "$here/e2_usage/app.mote" > "$out/e2_usage-src/signed/app.mote"
  sed 's/ usage=on//' "$here/e2_usage/app.mote" > "$out/e2_usage-src/off/app.mote"
  port=6140
  for mode in on signed off; do
    "$mote" build "$out/e2_usage-src/$mode/app.mote" --out "$out/e2_usage-$mode" >/dev/null || echo "the build failed ($mode)"
    (cd "$out/e2_usage-$mode" && MOTE_DATA="$out/e2_usage-data/$mode" MOTE_USAGE_MS=150 USAGE_AUTOMATION=count exec bun server/main.js --port $port >"$out/e2_usage-$mode.log" 2>&1) &
    pid=$!
    ready "$pid" $port
    E2_MODE=$mode E2_URL="http://localhost:$port/" node "$here/real.mjs" "http://localhost:$port/" "$here/e2_usage.real.mjs"
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
    port=$((port + 1))
  done
  echo "-- what was built, and what the back end's log has"
  echo "events the flood lost, as the log counts them: $(grep -o '"msg":"usage","block":"server on usage","dropped":[0-9]*' "$out/e2_usage-on.log" | sed 's/.*://' | paste -sd+ - | bc)"
  echo "lines of the log for the usage door at info: $(grep '"call":"usage.send"' "$out/e2_usage-on.log" | grep -vc '"level":"debug"')"
  echo "faults in the three logs: $(cat "$out"/e2_usage-on.log "$out"/e2_usage-signed.log "$out"/e2_usage-off.log | grep -c '"msg":"fault"')"
  echo "the page with no usage said: lines of it that name the door or an action's telling: $(grep -c 'usage\.send\|UGA(\|UGS(\|UGT(' "$out/e2_usage-off/index.html")"
  # (Not the line of re's engine, `const REW="…"`: base64, it may hold "UGF" by chance.)
  echo "its back end: lines that wrap a call, open the door or hand over: $(grep -v '^const REW=' "$out/e2_usage-off/server/main.js" | grep -c 'UGW(\|UGD(\|UGF\|usage\.send')"
  echo "with usage on, the page has them: $(grep -c 'usage\.send' "$out/e2_usage-on/index.html"), and the back end: $(grep -c 'UGW(' "$out/e2_usage-on/server/main.js")"
}

# Usage, by the clock (E2): the extension's own tests (extensions/usage/tests.mote: roll-ups
# across days, people by day, week and month, a funnel's time, who came back, what goes after
# the days it is kept) run with `mote test` from a program that takes it; and the seam under
# `mote test`, with usage on. Then what the compiler says of a program that gets it wrong.
real_e2_rollup() {
  out="$here/out"
  rm -rf "$out/e2_rollup-src"
  mkdir -p "$out/e2_rollup-src"
  cp "$here"/e2_rollup/*.mote "$out/e2_rollup-src/"
  printf '[packages]\nusage = "%s"\nusage-forward = "%s"\n' "$here/../extensions/usage" "$here/../extensions/usage-forward" > "$out/e2_rollup-src/mote.toml"
  echo "-- mote test app.mote (the extension's tests; usage is not on)"
  "$mote" test "$out/e2_rollup-src/app.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote test seam.mote (usage=on)"
  "$mote" test "$out/e2_rollup-src/seam.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote test open.mote (a \`usageMay\` that cannot fail: no H080 in the extension's file)"
  "$mote" test "$out/e2_rollup-src/open.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote test forward.mote (the extension that sends it elsewhere; each test says its settings)"
  "$mote" test "$out/e2_rollup-src/forward.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote check, of programs that get it wrong"
  for bad in nohearer noguard badtrack; do
    "$mote" check "$out/e2_rollup-src/$bad.mote" 2>&1 | sed "s|$out/e2_rollup-src/||; s|$here/../extensions/usage/||; s|^.*/extensions/usage/||"
  done
}

# Continue with Google (extensions/google): the extension in a small shop, against a pretend
# Google (tests/google_fakeidp.mjs on 6150; nothing reaches the network). The shop on 6151, the same
# build as a second app on 6152 at the same accounts (MOTE_ACCOUNTS), and on 6153 with a
# Workspace domain, GOOGLE_LINK=ask, GOOGLE_REDIRECT and its endpoints read from discovery.
google_build() {
  out="$here/out"
  rm -rf "$out/google_signin-src" "$out/google_signin-unit" "$out/google_signin"
  mkdir -p "$out/google_signin-src" "$out/google_signin-unit"
  cp "$here/google_signin/app.mote" "$out/google_signin-src/"
  cp "$here/google_signin/unit.mote" "$out/google_signin-unit/"
  printf '[packages]\ngoogle = "%s"\n' "$here/../extensions/google" > "$out/google_signin-src/mote.toml"
  cp "$out/google_signin-src/mote.toml" "$out/google_signin-unit/mote.toml"
  "$mote" build "$out/google_signin-src/app.mote" --out "$out/google_signin" >/dev/null || echo "the build failed"
}
# google_app <name> <port> <provider's port> [settings…]: the shop, started with Google's four addresses at the pretend one.
google_app() {
  google_name=$1; google_port=$2; google_idp=$3; shift 3
  (cd "$here/out/google_signin" && exec env SHOP_KEY=run-key MOTE_PROXY=1 MOTE_USAGE_MS=150 GOOGLE_CLIENT_ID=client-1 GOOGLE_CLIENT_SECRET=secret-0123456789abcdef \
    GOOGLE_AUTH_URL=http://localhost:$google_idp/authorize GOOGLE_TOKEN_URL=http://localhost:$google_idp/token GOOGLE_KEYS_URL=http://localhost:$google_idp/keys GOOGLE_ISSUER=http://localhost:$google_idp \
    MOTE_DATA="$here/out/$google_name-data" "$@" bun server/main.js --port $google_port >"$here/out/$google_name.log" 2>&1) &
}
real_google_signin() {
  google_build
  out="$here/out"
  rm -rf "$out"/google_signin-*-data "$out/google_signin-accounts"
  node "$here/google_fakeidp.mjs" 6150 client-1 secret-0123456789abcdef >/dev/null 2>&1 &
  idp=$!
  google_app google_signin-a 6151 6150 MOTE_ACCOUNTS="$out/google_signin-accounts"
  a=$!
  google_app google_signin-b 6152 6150 MOTE_ACCOUNTS="$out/google_signin-accounts"
  b=$!
  google_app google_signin-c 6153 6150 GOOGLE_AUTH_URL= GOOGLE_TOKEN_URL= GOOGLE_KEYS_URL= GOOGLE_ISSUER= GOOGLE_DISCOVERY=http://localhost:6150/.well-known/openid-configuration \
    GOOGLE_DOMAIN=shop.test GOOGLE_LINK=ask GOOGLE_REDIRECT=http://127.0.0.1:6153/auth/google/callback
  c=$!
  sleep 0.8
  RUN_OUT="$out" node "$here/real.mjs" http://localhost:6151/ "$here/google_signin.real.mjs"
  kill $idp $a $b $c 2>/dev/null
  wait $idp $a $b $c 2>/dev/null
  echo "-- the three logs"
  echo "faults: $(cat "$out"/google_signin-a.log "$out"/google_signin-b.log "$out"/google_signin-c.log | grep -c '"msg":"fault"')"
  echo "lines that hold the client's secret, a code, or a token: $(cat "$out"/google_signin-a.log "$out"/google_signin-b.log "$out"/google_signin-c.log | grep -c 'secret-0123456789abcdef\|code-[0-9a-f]\{24\}\|access-[0-9a-f]\|eyJ')"
}

# extensions/oauth: every provider's quirks (GitHub's and Discord's APIs, Microsoft's tenants and the
# `common` issuer, Apple's client secret and form, Slack's ok:false), tokens sealed and refreshed, client
# credentials, the device code, connections by issuer: the extension's own tests (tests/oauth/unit.mote).
real_oauth() {
  out="$here/out"
  rm -rf "$out/oauth-unit"
  mkdir -p "$out/oauth-unit"
  cp "$here/oauth/unit.mote" "$out/oauth-unit/"
  printf '[packages]\noauth = "%s"\n' "$here/../extensions/oauth" > "$out/oauth-unit/mote.toml"
  "$mote" test "$out/oauth-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# extensions/totp: RFC 4226 and RFC 6238's examples, a code app turned on and asked for at sign-in,
# codes once, recovery codes, `requires secondFactor(10)` (tests/totp/unit.mote, `mote test`); then
# the QR codes qr.mote writes, read back in a browser by Mote's reader and by the browser's own.
real_totp() {
  out="$here/out"
  rm -rf "$out/totp-unit" "$out/totp-qr-src" "$out/totp-qr"
  mkdir -p "$out/totp-unit" "$out/totp-qr-src"
  cp "$here/totp/unit.mote" "$out/totp-unit/"
  cp "$here/totp/qr/app.mote" "$out/totp-qr-src/"
  printf '[packages]\ntotp = "%s"\n' "$here/../extensions/totp" > "$out/totp-unit/mote.toml"
  cp "$out/totp-unit/mote.toml" "$out/totp-qr-src/mote.toml"
  "$mote" test "$out/totp-unit/unit.mote" 2>&1
  echo "  (exit $?)"
  echo "-- QR codes, read back"
  "$mote" build "$out/totp-qr-src/app.mote" --out "$out/totp-qr" >/dev/null || echo "the build failed"
  taken 6890 && return
  "$mote" serve "$out/totp-qr" --port 6890 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 6890
  node "$here/real.mjs" http://localhost:6890/ "$here/totp_qr.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# API keys and tokens (extensions/jwt, the back end's auth) at a route and at server fns, over HTTP:
# what a key and a token of this back end may do, and every forged or stray one refused.
real_identity_api() {
  out="$here/out"
  rm -rf "$out/identity_api-src" "$out/identity_api" "$out/identity_api-data"
  mkdir -p "$out/identity_api-src"
  cp "$here/identity/api/app.mote" "$out/identity_api-src/"
  printf '[packages]\njwt = "%s"\n' "$here/../extensions/jwt" > "$out/identity_api-src/mote.toml"
  "$mote" build "$out/identity_api-src/app.mote" --out "$out/identity_api" >/dev/null || echo "the build failed"
  taken 6891 && return
  (cd "$out/identity_api" && MOTE_DATA="$out/identity_api-data" exec bun server/main.js --port 6891 >"$out/identity_api.log" 2>&1) &
  pid=$!
  ready "$pid" 6891
  node "$here/identity_api.mjs" 6891 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/identity_api.log")"
  echo "lines that hold a key's secret: $(grep -c 'mk_[0-9a-f]\{12\}_[0-9a-f]\{64\}' "$out/identity_api.log")"
}

# extensions/passkey: made and used with each alg, a password that owes it, every answer made to be
# refused, against a pretend authenticator (tests/passkey/unit.mote, `mote test`); then the same page
# in Chrome with its virtual authenticator, through passkey.create and passkey.get.
real_passkey() {
  out="$here/out"
  rm -rf "$out/passkey-src" "$out/passkey" "$out/passkey-data"
  mkdir -p "$out/passkey-src"
  cp "$here/passkey/unit.mote" "$out/passkey-src/"
  printf '[packages]\npasskey = "%s"\n' "$here/../extensions/passkey" > "$out/passkey-src/mote.toml"
  "$mote" test "$out/passkey-src/unit.mote" 2>&1
  echo "  (exit $?)"
  echo "-- in Chrome, with its virtual authenticator"
  "$mote" build "$out/passkey-src/unit.mote" --out "$out/passkey" >/dev/null || echo "the build failed"
  taken 6892 && return
  (cd "$out/passkey" && MOTE_DATA="$out/passkey-data" exec bun server/main.js --port 6892 >"$out/passkey.log" 2>&1) &
  pid=$!
  ready "$pid" 6892
  node "$here/real.mjs" http://localhost:6892/ "$here/passkey.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/passkey.log")"
}

# Attestation: `crypto.cert` read whole and `crypto.cert.chain` (tests/attest/certs.mote), and
# extensions/passkey's checks of each statement format with a pretend authenticator
# (tests/attest/app.mote) and its reader of the FIDO Metadata Service's BLOB (tests/attest/mds.mote),
# all against certificates OpenSSL makes for this run
# (tests/attest/make.sh, into out/attest-certs); then Chrome's virtual authenticators through
# the extension (tests/attest/real.mote, tests/attest.real.mjs, on 8400); then published
# attestation objects of real authenticators (tests/attest/fetch.sh, git-ignored).
real_attest() {
  out="$here/out"
  rm -rf "$out/attest-certs" "$out/attest-src" "$out/attest-real-src" "$out/attest-vectors-src" "$out/attest" "$out/attest-data"
  sh "$here/attest/make.sh" "$out/attest-certs" >/dev/null || { echo "the certificates could not be made"; return; }
  # (Each program its own folder: a build keeps what its models were beside its source.)
  for d in attest-src attest-real-src attest-vectors-src; do
    mkdir -p "$out/$d"
    printf '[packages]\npasskey = "%s"\n' "$here/../extensions/passkey" > "$out/$d/mote.toml"
  done
  cp "$here/attest/app.mote" "$here/attest/mds.mote" "$out/attest-src/"
  cp "$here/attest/real.mote" "$out/attest-real-src/"
  cp "$here/attest/vectors.mote" "$out/attest-vectors-src/"
  echo "-- certificates and chains"
  CERTS="$out/attest-certs" "$mote" test "$here/attest/certs.mote" 2>&1
  echo "  (exit $?)"
  echo "-- each format, through the extension"
  CERTS="$out/attest-certs" "$mote" test "$out/attest-src/app.mote" 2>&1
  echo "  (exit $?)"
  echo "-- the FIDO Metadata Service's BLOB, made and signed here"
  CERTS="$out/attest-certs" "$mote" test "$out/attest-src/mds.mote" 2>&1
  echo "  (exit $?)"
  echo "-- in Chrome, with its virtual authenticators"
  "$mote" build "$out/attest-real-src/real.mote" --out "$out/attest" >/dev/null || echo "the build failed"
  taken 8400 && return
  (cd "$out/attest" && MOTE_DATA="$out/attest-data" exec bun server/main.js --port 8400 >"$out/attest.log" 2>&1) &
  pid=$!
  for _ in $(seq 1 50); do grep -q '"msg":"listening"' "$out/attest.log" 2>/dev/null && break; sleep 0.1; done
  node "$here/real.mjs" http://localhost:8400/ "$here/attest.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/attest.log")"
  rm -rf "$out/attest-certs" "$out/attest-data"
  echo "-- published attestation objects"
  said=$(VECTORS="$here/attest/vectors" sh "$here/attest/fetch.sh" 2>&1) || { echo "they could not be fetched, so their checks did not run:"; echo "$said" | sed 's/^/  /'; return; }
  VECTORS="$here/attest/vectors" "$mote" test "$out/attest-vectors-src/vectors.mote" 2>&1
  echo "  (exit $?)"
}

# The PRF extension (CTAP2 hmac-secret) and what a program says of its passkeys. A device record
# (a key kept under two passkeys' PRF outputs) round-tripped (tests/passkey/device.mote, `mote test`); the extension's
# tests under a program that keeps at most two passkeys an account, asks each for a PRF output and
# refuses a make and model (tests/passkey/prf.mote); then Chrome with two virtual authenticators
# that have the PRF: a page with NO back end (tests/passkey/local.mote, served as files on 7120)
# and the page with one (7121), two passkeys made, either answering, the same key each time.
real_passkey_prf() {
  out="$here/out"
  rm -rf "$out/passkey-prf-src" "$out/passkey-prf" "$out/passkey-prf-data" "$out/passkey-local"
  mkdir -p "$out/passkey-prf-src"
  cp "$here/passkey/prf.mote" "$here/passkey/device.mote" "$here/passkey/local.mote" "$out/passkey-prf-src/"
  printf '[packages]\npasskey = "%s"\n' "$here/../extensions/passkey" > "$out/passkey-prf-src/mote.toml"
  echo "-- the device record"
  "$mote" test "$out/passkey-prf-src/device.mote" 2>&1
  echo "  (exit $?)"
  echo "-- what a program says of its passkeys"
  "$mote" test "$out/passkey-prf-src/prf.mote" 2>&1
  echo "  (exit $?)"
  echo "-- in Chrome, a page with no back end"
  "$mote" build "$out/passkey-prf-src/local.mote" --out "$out/passkey-local" >/dev/null || echo "the build failed"
  echo "the build has a back end: $([ -e "$out/passkey-local/server" ] && echo yes || echo no)"
  taken 7120 && return
  "$mote" serve "$out/passkey-local" --port 7120 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 7120
  node "$here/real.mjs" http://localhost:7120/ "$here/passkey_local.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- in Chrome, a page with a back end"
  "$mote" build "$out/passkey-prf-src/prf.mote" --out "$out/passkey-prf" >/dev/null || echo "the build failed"
  taken 7121 && return
  (cd "$out/passkey-prf" && MOTE_DATA="$out/passkey-prf-data" exec bun server/main.js --port 7121 >"$out/passkey-prf.log" 2>&1) &
  pid=$!
  ready "$pid" 7121
  node "$here/real.mjs" http://localhost:7121/ "$here/passkey_prf.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/passkey-prf.log")"
  echo "lines of the log that say prf: $(grep -ci 'prf' "$out/passkey-prf.log")"
}

# extensions/passkey's checks alone (check.mote: passkeyCheckCreate, passkeyCheckGet) under a
# program with a sign-in of its own and its own rows (tests/passkey/own.mote): made and used with
# each alg, every cause of a refusal made to happen, each failing the same way with the cause in
# `err.log` (`mote test`); attestation through them, with certificates OpenSSL makes for this run
# (tests/attest/check.mote); then the page in Chrome with its virtual authenticator, on 8580
# (tests/passkey_own.real.mjs), and the causes its back end's log was told.
real_passkey_own() {
  out="$here/out"
  rm -rf "$out/passkey-own-src" "$out/passkey-own" "$out/passkey-own-data" "$out/passkey-own-certs"
  mkdir -p "$out/passkey-own-src"
  cp "$here/passkey/own.mote" "$here/attest/check.mote" "$out/passkey-own-src/"
  printf '[packages]\npasskey = "%s"\n' "$here/../extensions/passkey" > "$out/passkey-own-src/mote.toml"
  echo "-- a sign-in of its own"
  "$mote" test "$out/passkey-own-src/own.mote" 2>&1
  echo "  (exit $?)"
  echo "-- attestation through the checks"
  if sh "$here/attest/make.sh" "$out/passkey-own-certs" >/dev/null 2>&1; then
    CERTS="$out/passkey-own-certs" "$mote" test "$out/passkey-own-src/check.mote" 2>&1
    echo "  (exit $?)"
  else
    echo "the certificates could not be made"
  fi
  rm -rf "$out/passkey-own-certs"
  echo "-- in Chrome, with its virtual authenticator"
  "$mote" build "$out/passkey-own-src/own.mote" --out "$out/passkey-own" >/dev/null || echo "the build failed"
  echo "the build holds the extension's sign-in: $(grep -c 'passkeySignIn' "$out/passkey-own/server/main.js")"
  taken 8580 && return
  (cd "$out/passkey-own" && MOTE_DATA="$out/passkey-own-data" exec bun server/main.js --port 8580 >"$out/passkey-own.log" 2>&1) &
  pid=$!
  ready "$pid" 8580
  node "$here/real.mjs" http://localhost:8580/ "$here/passkey_own.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "the causes the log was told: $(grep -o '"cause":"[^"]*"' "$out/passkey-own.log" | sed 's/"cause":"//; s/"$//' | paste -sd ';' -)"
  echo "faults: $(grep -c '"msg":"fault"' "$out/passkey-own.log")"
}

# A passkey's PRF output where none is given as the passkey is made, and where it is: none held
# as none by `==`, `!=` and `??`, and a result handed to a fn on the page and to one in a worker,
# which see its hidden output and give it back (tests/passkey/missing.mote, served as files on
# 8581; tests/passkey_missing.real.mjs).
real_passkey_missing() {
  out="$here/out"
  rm -rf "$out/passkey-missing-src" "$out/passkey-missing"
  mkdir -p "$out/passkey-missing-src"
  cp "$here/passkey/missing.mote" "$out/passkey-missing-src/"
  "$mote" build "$out/passkey-missing-src/missing.mote" --out "$out/passkey-missing" >/dev/null || echo "the build failed"
  taken 8581 && return
  "$mote" serve "$out/passkey-missing" --port 8581 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 8581
  node "$here/real.mjs" http://localhost:8581/ "$here/passkey_missing.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# extensions/oauth over HTTP, in a shop that has GitHub, Microsoft and Google side by side, against
# the pretend provider on 6893 (GitHub's shape under /gh, Microsoft's under /ms, refresh tokens turned
# over, revocation); the shop on 6894. A browser that follows redirects and keeps cookies (google_client.mjs).
real_oauth_flows() {
  out="$here/out"
  rm -rf "$out/oauth_flows-src" "$out/oauth_flows" "$out/oauth_flows-data"
  mkdir -p "$out/oauth_flows-src"
  cp "$here/oauth/shop.mote" "$out/oauth_flows-src/app.mote"
  printf '[packages]\ngoogle = "%s"\noauth = "%s"\n' "$here/../extensions/google" "$here/../extensions/oauth" > "$out/oauth_flows-src/mote.toml"
  "$mote" build "$out/oauth_flows-src/app.mote" --out "$out/oauth_flows" >/dev/null || echo "the build failed"
  taken 6893 && return
  taken 6894 && return
  node "$here/google_fakeidp.mjs" 6893 client-1 secret-0123456789abcdef >/dev/null 2>&1 &
  idp=$!
  i=http://localhost:6893
  (cd "$out/oauth_flows" && exec env MOTE_PROXY=1 OAUTH_TOKEN_KEY=0123456789abcdef0123456789abcdef \
    GOOGLE_CLIENT_ID=client-1 GOOGLE_CLIENT_SECRET=secret-0123456789abcdef GOOGLE_KEEP=1 GOOGLE_AUTH_URL=$i/authorize GOOGLE_TOKEN_URL=$i/token GOOGLE_KEYS_URL=$i/keys GOOGLE_ISSUER=$i GOOGLE_REVOKE_URL=$i/revoke \
    GITHUB_CLIENT_ID=client-1 GITHUB_CLIENT_SECRET=secret-0123456789abcdef GITHUB_URL=$i/gh GITHUB_API=$i/gh/api \
    MICROSOFT_CLIENT_ID=client-1 MICROSOFT_CLIENT_SECRET=secret-0123456789abcdef MICROSOFT_AUTHORITY=$i/ms MICROSOFT_TRUSTED_TENANTS=11111111-1111-1111-1111-111111111111 \
    MOTE_DATA="$out/oauth_flows-data" bun server/main.js --port 6894 >"$out/oauth_flows.log" 2>&1) &
  shop=$!
  ready "$shop" 6894
  RUN_OUT="$out" node "$here/oauth_flows.mjs" 2>&1
  kill $idp $shop 2>/dev/null
  wait $idp $shop 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/oauth_flows.log")"
  echo "lines that hold the secret, a code, or a token: $(grep -c 'secret-0123456789abcdef\|code-[0-9a-f]\{24\}\|access-[0-9a-f]\|refresh-[0-9a-f]\|eyJ' "$out/oauth_flows.log")"
}

# extensions/magic: signing in by a link or a code in a mail (over extensions/mail): `mote test`.
real_magic() {
  out="$here/out"
  rm -rf "$out/magic-unit"
  mkdir -p "$out/magic-unit"
  cp "$here/magic/unit.mote" "$out/magic-unit/"
  printf '[packages]\nmagic = "%s"\nmail = "%s"\n' "$here/../extensions/magic" "$here/../extensions/mail" > "$out/magic-unit/mote.toml"
  "$mote" test "$out/magic-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# What Continue with Google refuses: the shop of real_google_signin on 6156 against a pretend
# Google on 6155 that can be told to mint wrong tokens, and on 6157 with a secret that is not
# the client's; then the extension's own tests (extensions/google/tests.mote) with `mote test`.
real_google_hostile() {
  google_build
  out="$here/out"
  rm -rf "$out"/google_hostile-*-data
  node "$here/google_fakeidp.mjs" 6155 client-1 secret-0123456789abcdef >/dev/null 2>&1 &
  idp=$!
  google_app google_hostile-h 6156 6155
  h=$!
  google_app google_hostile-w 6157 6155 GOOGLE_CLIENT_SECRET=not-the-clients-secret
  w=$!
  sleep 0.8
  RUN_OUT="$out" node "$here/google_hostile.real.mjs" 2>&1
  kill $idp $h $w 2>/dev/null
  wait $idp $h $w 2>/dev/null
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/google_signin-unit/unit.mote" 2>&1
  echo "  (exit $?)"
  echo "-- a back end that is not given the client's secret"
  (cd "$out/google_signin" && GOOGLE_CLIENT_ID=client-1 bun server/main.js --port 6158 2>&1 | grep -o "mote: this back end does not start without its secrets, and one is not set: GOOGLE_CLIENT_SECRET")
}

# The admin extension's own tests (extensions/admin/tests.mote), run with `mote test` from a
# program that takes it, once: each test says the settings its back end starts with (`given
# env`: the admins' addresses, and those that widen what an admin may do). Then what `mote check` says of programs
# that get it wrong (bad.mote: the back end's words for an admin page, said in a page and said
# wrongly; norule.mote: no rule `admin`), and that a program which takes none of it carries none.
real_admin_logic() {
  out="$here/out"
  rm -rf "$out/admin_logic-src" "$out/admin_logic-without" "$out/admin_logic-with"
  mkdir -p "$out/admin_logic-src"
  cp "$here"/admin_logic/*.mote "$out/admin_logic-src/"
  printf '[packages]\nadmin = "%s"\n' "$here/../extensions/admin" > "$out/admin_logic-src/mote.toml"
  echo "-- mote test app.mote (each test says the settings it runs with: \`given env\`)"
  "$mote" test "$out/admin_logic-src/app.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote test seam.mote (the back end's words themselves, with no extension)"
  SEAM_SECRET=a-secret-of-the-test "$mote" test "$out/admin_logic-src/seam.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote check, of programs that get it wrong"
  "$mote" check "$out/admin_logic-src/bad.mote" 2>&1 | sed "s|$out/admin_logic-src/||"
  echo "(no rule \`admin\`: the first lines of $("$mote" check "$out/admin_logic-src/norule.mote" 2>&1 | grep -c 'H131'), one for each door)"
  "$mote" check "$out/admin_logic-src/norule.mote" 2>&1 | sed "s|^.*/extensions/admin/||" | head -2
  echo "-- a program that takes none of it carries none of it"
  mkdir -p "$out/admin_logic-src/without"
  mv "$out/admin_logic-src/without.mote" "$out/admin_logic-src/without/app.mote"
  "$mote" build "$out/admin_logic-src/without/app.mote" --out "$out/admin_logic-without" >/dev/null
  echo "lines of its back end that name a part of runtime/server/zz_admin.mote: $(grep -c 'MDGO\|MDGL\|MDGT\|AULL\|AULS\|INFS\|INFA\|INFO(' "$out/admin_logic-without/server/main.js")"
  "$mote" build "$out/admin_logic-src/app.mote" --out "$out/admin_logic-with" >/dev/null
  echo "and of one that takes the extension: $(grep -c 'MDGO' "$out/admin_logic-with/server/main.js")"
}

# The admin extension in a browser (tests/admin): a depot with customers, orders, a file,
# a hundred thousand readings, jobs and usage; two admins and two who are not. Three back ends:
# the program as written (6160), the same with no usage at the same accounts (6162), and the
# program with ADMIN_READ_ALL, ADMIN_ACT_WRITE and snapshots (6161). Then what the logs have.
real_admin() {
  out="$here/out"
  rm -rf "$out"/admin-*
  mkdir -p "$out/admin-src/full" "$out/admin-src/plain"
  for kind in full plain; do
    printf '[packages]\nadmin = "%s"\nusage = "%s"\n' "$here/../extensions/admin" "$here/../extensions/usage" > "$out/admin-src/$kind/mote.toml"
  done
  cp "$here/admin/app.mote" "$out/admin-src/full/app.mote"
  sed 's/ usage=on//; /^use "pkg:usage\/usage.mote"$/d; /^use "pkg:admin\/usage.mote"$/d; /UsageChart/d' "$here/admin/app.mote" > "$out/admin-src/plain/app.mote"
  for kind in full plain; do
    "$mote" build "$out/admin-src/$kind/app.mote" --out "$out/admin-$kind" >/dev/null || echo "the build failed ($kind)"
  done
  looks=$("$mote" check "$out/admin-src/full/app.mote" --access | grep -o 'WORTH A LOOK ([0-9]*)')
  admins="ada@depot.test, root@depot.test"
  (cd "$out/admin-full" && ADMIN_EMAILS="$admins" MOTE_ACCOUNTS="$out/admin-accounts" MOTE_DATA="$out/admin-data/full" MOTE_USAGE_MS=150 USAGE_AUTOMATION=count exec bun server/main.js --port 6160 >"$out/admin-full.log" 2>&1) &
  full=$!
  (cd "$out/admin-plain" && ADMIN_EMAILS="$admins" MOTE_ACCOUNTS="$out/admin-accounts" MOTE_DATA="$out/admin-data/plain" exec bun server/main.js --port 6162 >"$out/admin-plain.log" 2>&1) &
  plain=$!
  ready "$full" 6160; ready "$plain" 6162
  E3_MODE=rules E3_URL="http://localhost:6160/" E3_PLAIN="http://localhost:6162/" E3_API="$out/admin-full/server/api.json" E3_ACCOUNTS="$out/admin-accounts" E3_LOOKS="$looks" node "$here/real.mjs" "http://localhost:6160/" "$here/admin.real.mjs"
  kill $full $plain 2>/dev/null
  wait $full $plain 2>/dev/null
  (cd "$out/admin-full" && ADMIN_EMAILS="$admins" ADMIN_READ_ALL=1 ADMIN_ACT_WRITE=1 MOTE_BACKUP="snaps?every=3s&keep=3" MOTE_DATA="$out/admin-data/all" MOTE_USAGE_MS=150 USAGE_AUTOMATION=count exec bun server/main.js --port 6161 >"$out/admin-all.log" 2>&1) &
  all=$!
  ready "$all" 6161
  E3_MODE=all E3_URL="http://localhost:6161/" node "$here/real.mjs" "http://localhost:6161/" "$here/admin.real.mjs"
  kill $all 2>/dev/null
  wait $all 2>/dev/null
  echo "-- what the back ends' logs have"
  echo "a change, as the log says it (names of fields, never what they hold): $(grep -o '"msg":"admin: changed".*' "$out/admin-full.log" | head -1 | sed -E 's/"(user|id|key)":"[^"]*"/"\1":"<…>"/g')"
  # (Without each line's time, whose seconds may read 45.5.)
  echo "lines that hold what was typed into the change (45.5, checked by ada): $(sed 's/"time":"[^"]*"//' "$out/admin-full.log" | grep -c 'checked by ada\|45\.5')"
  echo "acting, in the first log: began $(grep -c '"msg":"acting began"' "$out/admin-full.log"), ended $(grep -c '"msg":"acting ended"' "$out/admin-full.log"), refused $(grep -c '"msg":"acting: refused"' "$out/admin-full.log")"
  echo "acting to write, in the second: $(grep -c '"msg":"acting began".*"look":false' "$out/admin-all.log")"
  echo "faults: $(grep -c '"msg":"fault"' "$out/admin-full.log") in the first (the one the run made), $(grep -c '"msg":"fault"' "$out/admin-plain.log") and $(grep -c '"msg":"fault"' "$out/admin-all.log") in the others"
  echo "the build with no usage: lines of its page that name the usage door: $(grep -c 'usage\.send' "$out/admin-plain/index.html")"
}

# `mote test` on Slick: a copy of examples/slick, with tests/test_slick/tests.mote
# added to it (the example's own source is not changed). The checks of its browser runs that
# depend on the hour of the day, with the clock set to noon, to 23:42 and to 00:30.
real_test_slick() {
  out="$here/out"
  rm -rf "$out/test_slick-src"
  cp -R "$here/../examples/slick" "$out/test_slick-src"
  cp "$here/test_slick/tests.mote" "$out/test_slick-src/clock_tests.mote"
  printf '\nuse "./clock_tests.mote"\n' >> "$out/test_slick-src/app.mote"
  "$mote" test "$out/test_slick-src/app.mote" 2>&1
  echo "  (exit $?)"
}

# `migrate "name"`: tests/migrate_blocks/, three builds of one program on one data folder.
# What a `migrate` may not be; the second build's two blocks run once, in order, before `server
# start`, and not at the next start; the third's fails, and the back end does not start, with
# nothing of it kept; two back ends started at once on an empty shared database run each block
# once between them (tests/migrate_blocks.real.mjs, on 6137 and 6138). And `mote test` on the second
# build: a test's database is migrated too.
real_migrate_blocks() {
  out="$here/out"
  rm -rf "$out"/migrate_blocks-*
  mkdir -p "$out/migrate_blocks-src" "$out/migrate_blocks-bad"
  printf 'model Note\n  text: string\n  read anyone\nmigrate "one"\n  let t = net.text("https://example.com")?\n  Note.add({text: t})?\nmigrate "one"\n  log(1)\ntext "x"\n' > "$out/migrate_blocks-bad/app.mote"
  echo "-- what a migrate may not be"
  "$mote" check "$out/migrate_blocks-bad/app.mote" 2>&1 | sed "s|$out/migrate_blocks-bad/||"
  # (One source folder, built three times as the program changes: its schema's lock is beside it.)
  for v in v1 v2 v3; do
    cp "$here/migrate_blocks/$v.mote" "$out/migrate_blocks-src/app.mote"
    "$mote" build "$out/migrate_blocks-src/app.mote" --out "$out/migrate_blocks-$v" | sed -n '/^models/,$p' | sed "s/^models/$v: models/"
    [ $v = v2 ] && "$mote" test "$out/migrate_blocks-src/app.mote" 2>&1
  done
  bun "$here/migrate_blocks.real.mjs" "$out" 2>&1
}

# A write that shows at once, and a call that is answered once: a program's back end with
# tests/slowproxy.mjs in front of it, which makes the line slow, lossy or dead as the driver
# says. The page is reached through the proxy. `$1` the run, `$2` the back end's port, `$3`
# the proxy's. (The back end is started with MOTE_ROWS_CHECK=1: what a page holds is held
# against a fresh read.)
a2_run() {
  out="$here/out"
  rm -rf "$out/$1-src" "$out/$1" "$out/$1-data"
  mkdir -p "$out/$1-src"
  cp -R "$here/$1/." "$out/$1-src/"
  "$mote" build "$out/$1-src/app.mote" --out "$out/$1" | sed -n '/^models/,$p'
  (cd "$out/$1" && MOTE_ROWS_CHECK=1 MOTE_DATA="$out/$1-data" exec bun server/main.js --port $2 >"$out/$1.out" 2>"$out/$1.log") &
  pid=$!
  node "$here/slowproxy.mjs" $3 $2 &
  proxy=$!
  sleep 0.7
  A2_PROXY=http://127.0.0.1:$3 A2_BACK=http://127.0.0.1:$2 A2_OUT="$out" node "$here/real.mjs" http://127.0.0.1:$3/ "$here/$1.real.mjs"
  kill $pid $proxy 2>/dev/null
  wait $pid $proxy 2>/dev/null
  echo "what the back end logged: $(grep -c . "$out/$1.log") lines on standard error, $(grep -cE '"level":"(warn|error)"' "$out/$1.out") warnings or faults in its log"
}

# Writes that show at once (tests/instant_writes), on a line 600 ms there and back: a row is there
# in the frame of the key that added it, `pending` until the answer, and the same node after;
# set and del likewise; lists with an order and a limit, a count; two browsers; `confirmed` at a
# call and in a model wait, and so does a second program that says `writes=confirmed`.
# Ports 5990 (back end), 5991 (proxy), 5992 and 5993 (the second program and its proxy).
real_instant_writes() {
  out="$here/out"
  rm -rf "$out/a2_whole" "$out/a2_whole-data"
  mkdir -p "$out/a2_whole-src"
  cp "$here/instant_writes/whole/app.mote" "$out/a2_whole-src/app.mote"
  "$mote" build "$out/a2_whole-src/app.mote" --out "$out/a2_whole" >/dev/null
  (cd "$out/a2_whole" && MOTE_DATA="$out/a2_whole-data" exec bun server/main.js --port 5992 >/dev/null 2>&1) &
  whole=$!
  node "$here/slowproxy.mjs" 5993 5992 &
  wholeproxy=$!
  A2_WHOLE=http://127.0.0.1:5993 a2_run instant_writes 5990 5991
  kill $whole $wholeproxy 2>/dev/null
  wait $whole $wholeproxy 2>/dev/null
}

# A long list a window at a time (tests/window): 100,000 orders made by the back end as it starts,
# kept by `live … window: 200` and drawn by a `for … virtual`, through the slow proxy. What is on the
# line at first against the whole read; the middle and the end; a second browser's writes above,
# inside and below the window in view, and rows whose order changes; a write of this page shown at
# once, and one refused; the line cut and back. Each step held against the back end. Ports 6420, 6421.
real_window() {
  a2_run window 6420 6421
}

# A write that showed at once and is refused (tests/refused_writes): a rule the page cannot ask, a
# name taken by a row it does not hold, a `before` hook that fails. The row is seen and taken
# back; `failure(action)`, the `else` beside the write and `on failure` each hear what is theirs;
# a refused change and a refused removal put the row back as it was. Ports 5994, 5995.
real_refused_writes() {
  a2_run refused_writes 5994 5995
}

# The page as an agent and a test meet it (tests/agent, runtime/page/agent.mote, tools/drive):
# read as text, driven by name with real input, a slow call and another page waited for by
# themselves, the page's clock in hand; a built app (mote.js beside the page). Port 5964.
real_agent() {
  out="$here/out"
  rm -rf "$out/agent" "$out/agent-data"
  "$mote" build "$here/agent/app.mote" --out "$out/agent" >/dev/null
  (cd "$out/agent" && MOTE_DATA="$out/agent-data" exec bun server/main.js --port 5964 >"$out/agent.out" 2>"$out/agent.log") &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:5964/ && break; done
  CHROME="${CHROME:-$(find "$HOME/Library/Caches/ms-playwright" -type f -name chrome-headless-shell | head -1)}" node "$here/agent.drive.mjs" http://127.0.0.1:5964/ 2>&1
  echo "a long answer, to one that takes gzip: $(curl -s -o /dev/null -D - -X POST -H 'accept-encoding: gzip' -H 'content-type: application/json' -d '[]' http://127.0.0.1:5964/rpc/many | tr -d '\r' | grep -i '^content-encoding' || echo plain); to one that does not: $(curl -s -o /dev/null -D - -X POST -H 'content-type: application/json' -d '[]' http://127.0.0.1:5964/rpc/many | tr -d '\r' | grep -i '^content-encoding' || echo plain); a short one: $(curl -s -o /dev/null -D - -X POST -H 'accept-encoding: gzip' -H 'content-type: application/json' -d '["Tea"]' http://127.0.0.1:5964/rpc/price | tr -d '\r' | grep -i '^content-encoding' || echo plain); read back whole: $(curl -s --compressed -X POST -H 'content-type: application/json' -d '[]' http://127.0.0.1:5964/rpc/many | grep -o 'row number' | wc -l | tr -d ' ') rows"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "mote.js is served beside the page: $(test -s "$out/agent/mote.js" && echo yes || echo no); the page itself carries $(grep -c 'agentSetTimer' "$out/agent/index.html") of it"
}

# `render=ahead` (tests/ahead): the back end sends each page drawn, with its data and what its calls
# answered; the browser's script takes its place and sends no call again. A canvas goes empty at
# its size, a timer is drawn waiting, a page whose script fails goes as built (and the log says
# so), MOTE_AHEAD=0 turns it off. Port 5975.
real_ahead() {
  out="$here/out"
  rm -rf "$out/ahead" "$out/ahead-data"
  "$mote" build "$here/ahead/app.mote" --out "$out/ahead" >/dev/null
  (cd "$out/ahead" && MOTE_DATA="$out/ahead-data" exec bun server/main.js --port 5975 >"$out/ahead.log" 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:5975/healthz && break; done
  for p in / /item/4 /item/99 /notes /chart /later /worked /broken /nope; do
    page=$(curl -s "http://127.0.0.1:5975$p")
    drawn=$(echo "$page" | grep -o '<div id=mote-ahead .*<script type=application/json id=mote-ahead-calls>')
    echo "$p: drawn $(echo "$page" | grep -c 'id=mote-ahead ') | $(echo "$drawn" | grep -o '<h1>[^<]*\|<span id="n">[^<]*\|<span id="ticks">[^<]*\|<span id="sum">[^<]*\|<span class="note">[^<]*\|No such thing\|Nothing at [^<]*' | tr '\n' ' ')| cards $(echo "$drawn" | grep -o '<a class="[^"]*" href="/item/' | wc -l | tr -d ' ') | canvases $(echo "$drawn" | grep -o '<canvas' | wc -l | tr -d ' ') | calls answered $(echo "$page" | grep -o 'mote-ahead-calls>.*' | grep -o '\["/rpc/[a-z]*\|\[0,"[A-Za-z.]*"' | tr -d '[' | tr '\n' ' ')"
  done
  for p in / /about; do
    echo "$p, its head: $(curl -s "http://127.0.0.1:5975$p" | grep -o '<title>[^<]*</title>\|<meta name="description" content="[^"]*">\|<meta property="og:title" content="[^"]*">' | tr '\n' ' ')"
  done
  # A page whose script hangs where it is drawn: it goes as built when the thread is stopped; the
  # back end answers others meanwhile, and draws the next page on a thread begun for it.
  curl -s -o "$out/ahead-hang.html" http://127.0.0.1:5975/hang &
  hang=$!
  sleep 1
  echo "while a page's script hangs, the back end answers: $(curl -s -m 1 -o /dev/null -w '%{http_code}' http://127.0.0.1:5975/healthz)"
  wait $hang
  echo "/hang: drawn $(grep -c 'id=mote-ahead ' "$out/ahead-hang.html") | sent as built $(grep -c '<script type=module>' "$out/ahead-hang.html") | and / after it: drawn $(curl -s http://127.0.0.1:5975/ | grep -c 'id=mote-ahead ')"
  echo "the same page again answers 304: $(tag=$(curl -s -o /dev/null -D - http://127.0.0.1:5975/ | tr -d '\r' | sed -n 's/^etag: //ip'); curl -s -o /dev/null -w '%{http_code}' -H "if-none-match: $tag" http://127.0.0.1:5975/); it varies by: $(curl -s -o /dev/null -D - http://127.0.0.1:5975/ | tr -d '\r' | sed -n 's/^vary: //ip')"
  CHROME="${CHROME:-$(find "$HOME/Library/Caches/ms-playwright" -type f -name chrome-headless-shell | head -1)}" node "$here/ahead.drive.mjs" http://127.0.0.1:5975 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "the log, of the page not drawn: $(grep -c '"msg":"ahead","path":"/broken"' "$out/ahead.log") line(s); of the one that hung: $(grep -c '"msg":"ahead","path":"/hang".*did not come back' "$out/ahead.log")"
  (cd "$out/ahead" && MOTE_AHEAD=0 MOTE_DATA="$out/ahead-data" exec bun server/main.js --port 5975 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:5975/healthz && break; done
  echo "MOTE_AHEAD=0: drawn $(curl -s http://127.0.0.1:5975/ | grep -c 'id=mote-ahead ')"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  # MOTE_AHEAD_KEEP: a drawing is kept for its address; a note added meanwhile is not in it, and
  # is in the page of another address, drawn then.
  # MOTE_AHEAD_TURNS: the process that draws is let go after that many pages, and the next
  # page is drawn by another.
  (cd "$out/ahead" && MOTE_AHEAD_TURNS=3 MOTE_DATA="$out/ahead-data" exec bun server/main.js --port 5975 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:5975/healthz && break; done
  drawn=0
  seen=""
  for i in 1 2 3 4 5 6 7; do
    [ "$(curl -s "http://127.0.0.1:5975/worked?i=$i" | grep -c 'id=mote-ahead ')" = 1 ] && drawn=$((drawn + 1))
    seen="$seen $(pgrep -P $pid | head -1)"
  done
  echo "MOTE_AHEAD_TURNS=3: drawn $drawn of 7; processes that drew them: $(echo $seen | tr ' ' '\n' | sort -u | grep -c .)"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  (cd "$out/ahead" && MOTE_AHEAD_KEEP=60 MOTE_DATA="$out/ahead-data" exec bun server/main.js --port 5975 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:5975/healthz && break; done
  notes() { curl -s "http://127.0.0.1:5975$1" | grep -o '<span class="note">' | wc -l | tr -d ' '; }
  before=$(notes /notes)
  curl -s -o /dev/null -X POST -H "content-type: application/json" -d '[{"id":77,"words":"added behind"}]' http://127.0.0.1:5975/rpc/Note.add
  echo "MOTE_AHEAD_KEEP=60: the kept drawing has as many notes after one is added: $([ "$before" = "$(notes /notes)" ] && echo yes || echo no); another address is drawn with one more: $([ "$((before + 1))" = "$(notes '/notes?again=1')" ] && echo yes || echo no)"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# `assume` + a block (tests/assume): what an action assigns before a `server fn` answers shows at
# once, stays when the call is done, and is taken back when the action fails. Ports 5966, 5967.
real_assume() {
  a2_run assume 5966 5967
}

# A call is answered once (tests/answered_once): a page whose answers the proxy loses sends its call
# again under the same id, and one row is added; the same id while the first is running, from
# another person, for another call, after a fault, after the back end started again, after the
# time an answer is kept, and at two back ends on one database. Ports 5996, 5997; the driver
# starts back ends of its own on 5980 to 5983.
real_answered_once() {
  a2_run answered_once 5996 5997
}

# Writes made while the line is down (tests/offline_writes): kept, pending, and sent in order when
# it is back; more than may be kept, or kept too long, fail as "offline" and are taken back.
# Ports 5998, 5999.
real_offline_writes() {
  a2_run offline_writes 5998 5999
}

# `wasm fn` (tests/wasm): fns compiled to one WebAssembly module, each answer the same as the
# JavaScript's; memory given back after a call; an index past a list's end.
real_wasm() {
  "$mote" build "$here/wasm/app.mote" --single --out "$here/out/wasm" >/dev/null
  node "$here/real.mjs" "$here/out/wasm/index.html" "$here/wasm.real.mjs" 2>&1
}

# Charts (tests/charts): every chart of the kit recorded as what it drew (`el.chartMarks()`: its
# operations, its axes' words, its labels, its legend), then zoom, pan, a brush, a press, the
# legend, the keyboard, a group of two, and light and dark.
real_charts() {
  "$mote" build "$here/charts/app.mote" --single --out "$here/out/charts" >/dev/null
  node "$here/real.mjs" "$here/out/charts/index.html" "$here/charts.real.mjs" 2>&1
}

# Charts of large data (tests/charts_big): a million points and 200,000 zoomed and panned, 50,000
# bars, 1000 × 1000 cells, a line fed 60 times a second, 200 small charts in a long list; each
# case's frames timed against its budget (bench/charts/run.sh gives the numbers).
real_charts_big() {
  "$mote" build "$here/charts_big/app.mote" --single --out "$here/out/charts_big" >/dev/null
  node "$here/real.mjs" "$here/out/charts_big/index.html" "$here/charts_big.real.mjs" 2>&1
}

# A language of one's own (tests/grammar): `syntax.grammar` reads a grammar, `syntax.parse` gives a
# text's whole tree by it, `syntax.tokens` its colours; a wrong text, one read on, a wrong grammar.
real_grammar() {
  "$mote" build "$here/grammar/app.mote" --single --out "$here/out/grammar" >/dev/null
  node "$here/real.mjs" "$here/out/grammar/index.html" "$here/grammar.real.mjs" 2>&1
  "$mote" test "$here/grammar/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Pages written drawn at build (tests/ahead_static): a program that says render=ahead and has no
# back end of its own. `mote build` runs the back end it made for a moment and writes `/` and each
# route written out as files, keeping the page as built in server/index.html. What the files hold;
# served as plain files (`mote serve`, port 5976): a route's own file, the page as built for any
# other address, the pages taken over in a browser; and the back end run from the same folder
# draws every address as ever.
real_ahead_static() {
  out="$here/out"
  rm -rf "$out/ahead_static" "$out/ahead_static-data"
  "$mote" build "$here/ahead_static/app.mote" --out "$out/ahead_static" 2>&1 | grep 'drawn for a host' | sed 's/^ *//'
  for f in index.html about/index.html server/index.html 404.html; do
    echo "$f: drawn $(grep -c 'id=mote-ahead ' "$out/ahead_static/$f") | $(grep -o '<title>[^<]*</title>\|data-at="[^"]*"\|<h1>[^<]*\|<span class="[^"]*item">[^<]*' "$out/ahead_static/$f" | tr '\n' ' ')"
  done
  "$mote" serve "$out/ahead_static" --port 5976 >/dev/null 2>&1 &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:5976/ && break; sleep 0.1; done
  for p in / /about /about/ /item/1 /nope; do
    echo "as files, $p: $(curl -s "http://127.0.0.1:5976$p" | grep -o 'data-at="[^"]*"' || echo 'the page as built')"
  done
  CHROME="${CHROME:-$(find "$HOME/Library/Caches/ms-playwright" -type f -name chrome-headless-shell | head -1)}" node "$here/ahead_static.drive.mjs" http://127.0.0.1:5976 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  (cd "$out/ahead_static" && MOTE_DATA="$out/ahead_static-data" exec bun server/main.js --port 5976 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:5976/healthz && break; sleep 0.1; done
  for p in / /about /about/ /item/1; do
    echo "its back end, $p: $(curl -s "http://127.0.0.1:5976$p" | grep -o 'data-at="[^"]*"\|<h1>[^<]*' | tr '\n' ' ')"
  done
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# The back end's stand-in for a page's DOM, alone (runtime/server/dom.mote, part DOM): the part's
# JavaScript as `mote runtime DOM --server` prints it, loaded and checked by tests/ahead_dom.mjs.
real_ahead_dom() {
  out="$here/out"
  mkdir -p "$out"
  "$mote" runtime DOM --server >"$out/ahead_dom.js" 2>&1 || { cat "$out/ahead_dom.js"; return; }
  node "$here/ahead_dom.mjs" "$out/ahead_dom.js" 2>&1
}

# XML read and written (`xml`, runtime/shared/xml.mote): an S3 answer, namespaces, CDATA, what is
# not well formed and where, a DOCTYPE and too deep and too long refused, written and read back.
real_xml() {
  "$mote" test "$here/xml/unit.mote" 2>&1
  echo "  (exit $?)"
}

# The language server (`mote lsp`), spoken to as an editor speaks: what is wrong in text not yet
# saved, hover with the comment above a declaration and the type found, where a name is declared
# and used across files, renaming, what is offered, the outline, colours by meaning, types beside lets.
real_lsp() {
  node "$here/lsp.mjs" "$mote" "$here/lsp" 2>&1
}

# A page this machine serves to itself, in a browser that says there is no network (tests/loopback):
# it signs up, writes, uploads and calls; the same page under another name is not tried, as ever; and
# a line that is really cut fails a call at once, and is found again. Port 5974.
real_loopback() {
  out="$here/out"
  rm -rf "$out/loopback" "$out/loopback-data"
  "$mote" build "$here/loopback/app.mote" --out "$out/loopback" >/dev/null
  (cd "$out/loopback" && MOTE_DATA="$out/loopback-data" exec bun server/main.js --port 5974 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 5974
  CHROME_FLAGS="--host-resolver-rules=MAP%20shop.test%20127.0.0.1" LOOPBACK_OTHER=http://shop.test:5974/ node "$here/real.mjs" http://localhost:5974/ "$here/loopback.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Rules that read more, the language's own (tests/rule_reads_logic): a rule that reads the address and a setting,
# each test saying its settings (`given env`); `put` and `inc` through rules, hooks and checks;
# rows taken together, past the rules and under them; a package that wants a fn of the program
# and takes another package for it. Then what `mote check` refuses (bad.mote, nowant.mote), the
# words of `--access`, and the settings a build lists.
real_rule_reads_logic() {
  out="$here/out"
  rm -rf "$out/rule_reads_logic-src" "$out/rule_reads_logic"
  cp -R "$here/rule_reads_logic" "$out/rule_reads_logic-src"
  echo "-- mote test app.mote"
  "$mote" test "$out/rule_reads_logic-src/app.mote" 2>&1
  echo "  (exit $?)"
  echo "-- mote check, of programs that get it wrong"
  "$mote" check "$out/rule_reads_logic-src/bad.mote" 2>&1 | sed "s|$out/rule_reads_logic-src/||"
  "$mote" check "$out/rule_reads_logic-src/nowant.mote" 2>&1 | sed "s|$out/rule_reads_logic-src/||"
  echo "-- mote check --access: who the rule admits, in words"
  "$mote" check "$out/rule_reads_logic-src/app.mote" --access | grep -A5 '^  staff = \|^Note  ('
  echo "-- what the build lists for whoever runs it"
  "$mote" build "$out/rule_reads_logic-src/app.mote" --out "$out/rule_reads_logic" >/dev/null || echo "the build failed"
  grep -B1 '^# G1_\|^G1_' "$out/rule_reads_logic/.env.example"
  grep -o '"env": *\[[^]]*\]' "$out/rule_reads_logic/server/api.json"
}

# The same in a page (tests/rule_reads_rows): a `live` list whose rule reads the reader's address and a
# setting, sent row by row only to whom it admits; counters by `put` and `inc`, from the back
# end's own code and from pages (a set with inc shown at once, a put waited for). Three browsers
# on 6500; every frame each is sent is read; MOTE_ROWS_CHECK=1.
real_rule_reads_rows() {
  out="$here/out"
  rm -rf "$out/rule_reads_rows-src" "$out/rule_reads_rows" "$out/rule_reads_rows-data"
  mkdir -p "$out/rule_reads_rows-src"
  cp -R "$here/rule_reads_rows/." "$out/rule_reads_rows-src/"
  "$mote" build "$out/rule_reads_rows-src/app.mote" --out "$out/rule_reads_rows" | sed -n '/^models/,$p'
  (cd "$out/rule_reads_rows" && G1_STAFF=" Ada@Counters.test" MOTE_ROWS_CHECK=1 MOTE_DATA="$out/rule_reads_rows-data" exec bun server/main.js --port 6500 >"$out/rule_reads_rows.out" 2>"$out/rule_reads_rows.log") &
  pid=$!
  ready "$pid" 6500
  node "$here/real.mjs" http://localhost:6500/ "$here/rule_reads_rows.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "what the back end logged: $(grep -c . "$out/rule_reads_rows.log") lines on standard error, $(grep -cE '"level":"(warn|error)"' "$out/rule_reads_rows.out") warnings or faults in its log"
}

# Rules, said once (tests/rules): `rule`, in a model's lines and after `requires`; `requires
# anyone`; the warning for a `server fn` that says nothing, as a build, `mote check`, `--json` and
# `--strict` say it; then the back end asked by three people, by nobody, and by someone hostile.
real_rules() {
  out="$here/out"
  rm -rf "$out/rules-src" "$out/rules" "$out/rules-data"
  mkdir -p "$out/rules-src"
  cp "$here/rules/app.mote" "$out/rules-src/app.mote"
  echo "-- mote build"
  (cd "$out/rules-src" && "$mote" build app.mote --out ../rules 2>&1 | grep -v '^\.\./rules\|^  [dr]\|^  for whoever')
  echo "-- mote check"
  (cd "$out/rules-src" && "$mote" check app.mote; echo "exit code $?")
  echo "-- mote check --json"
  (cd "$out/rules-src" && "$mote" check app.mote --json; echo "exit code $?")
  echo "-- mote check --strict"
  (cd "$out/rules-src" && "$mote" check app.mote --strict; echo "exit code $?")
  echo "-- mote check --access purge"
  (cd "$out/rules-src" && "$mote" check app.mote --access purge)
  echo "-- api.json"
  bun -e 'const a=JSON.parse(require("fs").readFileSync(process.argv[1]+"/server/api.json","utf8"));console.log(JSON.stringify(a.rules));for(const c of a.calls)console.log(c.name+": requires "+JSON.stringify(c.requires));console.log("Message, for a page: "+JSON.stringify(a.models.find(m=>m.name=="Message").page))' "$out/rules"
  (cd "$out/rules" && MOTE_DATA="$out/rules-data" exec bun server/main.js --port 6020 >"$out/rules.log" 2>&1) &
  pid=$!
  ready "$pid" 6020
  bun "$here/rules.real.mjs" 6020 "$out/rules-data" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- the log: how each refusal is told"
  bun -e 'const ls=require("fs").readFileSync(process.argv[1],"utf8").split("\n").filter(l=>l).map(l=>JSON.parse(l));const n={};for(const l of ls.filter(l=>l.msg=="call"||l.msg=="route")){const k=(l.call??l.route).replace(/^(Member|Message|auth)\..*/,"$1.*")+" "+l.status;n[k]=(n[k]??0)+1}for(const k of Object.keys(n).sort())console.log(k+" x"+n[k]);console.log("faults: "+ls.filter(l=>l.msg=="fault").length)' "$out/rules.log"
}

# Limits and what stands around them (tests/limits): `limit` by who is signed in, by address,
# by a parameter, on a route; the limits `auth` has with nothing written; the caller's address,
# with and without a proxy said to be in front (a header anyone can write is not read); the open
# line's bounds; the origin check; the frame rule; and `secret`: what a build says of it, a back end
# that does not start without it, and a log it is never in.
real_limits() {
  out="$here/out"
  rm -rf "$out/limits-src" "$out/limits" "$out/limits-data" "$out/limits-data-b" "$out/limits.log"
  mkdir -p "$out/limits-src"
  cp "$here/limits/app.mote" "$out/limits-src/app.mote"
  (cd "$out/limits-src" && "$mote" build app.mote --out ../limits 2>&1 | grep 'secrets\|warning')
  echo "-- .env.example"
  sed -n '/REQUIRED/,/SITE_URL=/p' "$out/limits/.env.example"
  # (A setting's own line, `# NAME=…`: another's words may name one, as MOTE_URL's do MOTE_PROXY.)
  grep -c '^# \(MOTE_PROXY\|MOTE_ORIGINS\|MOTE_FRAME\|MOTE_AUTH_LIMIT\|MOTE_LIVE_SUBS\|MOTE_LIVE_RATE\|MOTE_LIVE_MESSAGE\|MOTE_LIVE_SOCKETS\)=' "$out/limits/.env.example" | sed 's/^/the settings of the limits it lists: /'
  echo "-- started with no secret"
  (cd "$out/limits" && MOTE_DATA="$out/limits-data" bun server/main.js --port 6024 2>&1; echo "exit code $?")
  (cd "$out/limits" && MOTE_DATA="$out/limits-data" PAY_KEY=example-key-0123456789 SITE_URL=https://gate.example.com MOTE_LIVE_SUBS=3 MOTE_LIVE_RATE=20 MOTE_LIVE_MESSAGE=2000 MOTE_LIVE_SOCKETS=3 exec bun server/main.js --port 6022 >"$out/limits.log" 2>&1) &
  a=$!
  (cd "$out/limits" && MOTE_DATA="$out/limits-data-b" PAY_KEY=example-key-0123456789 MOTE_PROXY=1 MOTE_ORIGINS="https://partner.example" MOTE_AUTH_LIMIT=3 MOTE_FRAME="https://frame.example" exec bun server/main.js --port 6023 >/dev/null 2>&1) &
  b=$!
  ready "$a" 6022; ready "$b" 6023
  bun "$here/limits.real.mjs" 6022 6023 "$out/limits.log" 2>&1
  kill $a $b 2>/dev/null
  wait $a $b 2>/dev/null
}

# Acting as someone (tests/acting_as): `auth.as` begun by a `server fn` under a rule; `me` and
# `auth.actor()`; looking only, with every door that writes refused; what is never done while
# acting; cookies and headers forged; another app at the same accounts; ending, running out, and
# the sessions ended under it; the log. Then a browser: the banner through a change of address and
# a reload, a page that tries to be rid of it, and its End.
real_acting_as() {
  out="$here/out"
  rm -rf "$out"/acting_as-*
  for app in desk shop; do
    mkdir -p "$out/acting_as-$app-src"
    sed "s/^app \"Desk\"/app \"$app\"/" "$here/acting_as/app.mote" > "$out/acting_as-$app-src/app.mote"
    "$mote" build "$out/acting_as-$app-src/app.mote" --out "$out/acting_as-$app" >/dev/null
  done
  (cd "$out/acting_as-desk" && SEED_KEY=seed-key-of-the-test MOTE_ACCOUNTS="$out/acting_as-accounts" MOTE_DATA="$out/acting_as-desk-data" exec bun server/main.js --port 6026 >"$out/acting_as-desk.log" 2>&1) &
  desk=$!
  (cd "$out/acting_as-shop" && MOTE_ACCOUNTS="$out/acting_as-accounts" MOTE_DATA="$out/acting_as-shop-data" exec bun server/main.js --port 6027 >/dev/null 2>&1) &
  shop=$!
  ready "$desk" 6026; ready "$shop" 6027
  bun "$here/acting_as.real.mjs" 6026 6027 "$out/acting_as-accounts" "$out/acting_as-desk.log" 2>&1
  echo "== in a browser"
  node "$here/real.mjs" http://localhost:6026/ "$here/acting_as.page.mjs"
  kill $desk $shop 2>/dev/null
  wait $desk $shop 2>/dev/null
}

# Signatures with a key pair (tests/signatures): `crypto.sign` and `crypto.verify` for RS256, ES256
# and EdDSA, with keys made in the test (JWK and PEM) and held against WebCrypto's own; two
# published examples (RFC 8037 A.4, RFC 7515 A.3); `crypto.jwt.read`, and `crypto.jwt.verify` with
# every token it must refuse (alg none, an HMAC made with the public key, a changed payload, …).
real_signatures() {
  out="$here/out"
  rm -rf "$out/signatures-src" "$out/signatures" "$out/signatures-data"
  mkdir -p "$out/signatures-src"
  cp "$here/signatures/app.mote" "$out/signatures-src/app.mote"
  "$mote" build "$out/signatures-src/app.mote" --out "$out/signatures" >/dev/null
  (cd "$out/signatures" && MOTE_DATA="$out/signatures-data" exec bun server/main.js --port 6028 >"$out/signatures.log" 2>&1) &
  pid=$!
  ready "$pid" 6028
  bun "$here/signatures.real.mjs" 6028 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  grep -c '"fault"' "$out/signatures.log" | sed 's/^/faults in the log: /'
}

# The runtime's signatures, tokens and sealing against published examples (RFC 7515 A.1, A.3,
# RFC 8037 A.3, A.4) and every token made to be refused (tests/identity/vectors.mote); key formats,
# certificates, ECDSA in DER, RS1/RS384/RS512/ES384/PS256 against OpenSSL's signatures, base32
# (RFC 4648) and CBOR (RFC 8949 appendix A) (tests/identity/formats.mote). Both with `mote test`.
real_identity_vectors() {
  "$mote" test "$here/identity/vectors.mote" 2>&1
  echo "  (exit $?)"
  "$mote" test "$here/identity/formats.mote" 2>&1
  echo "  (exit $?)"
  "$mote" test "$here/identity/import.mote" 2>&1
  echo "  (exit $?)"
}

# What `mote check --json` prints is JSON (tests/check_json): a refused program, a warning, `--strict`,
# `--access`, `--against` and `--perf`, each read by JSON.parse, from a folder with a `<` in its name.
real_check_json() {
  out="$here/out"
  rm -rf "$out/check_json-src"
  mkdir -p "$out/check_json-src/a<b"
  cp "$here"/check_json/*.mote "$out/check_json-src/a<b/"
  cd "$out/check_json-src" || return
  for asked in "wrong.mote" "a.mote" "a.mote --strict" "a.mote --access" "a.mote --against a<b/b.mote" "a.mote --perf"; do
    # shellcheck disable=SC2086
    "$mote" check "a<b/"$asked --json 2>/dev/null | bun "$here/check_json.mjs" "mote check $asked --json"
  done
  cd "$here" || return
}

# `try` in markup (tests/markup_try): a derive that throws, a component given none, a live value
# and a resource that fail, a `try` in a `try`, `again`, a `try` with no `else`, and a fault outside
# any `try` (which `on failure` hears, with where it was written: the back end's page.map).
real_markup_try() {
  out="$here/out"
  rm -rf "$out/markup_try-src" "$out/markup_try" "$out/markup_try-data"
  mkdir -p "$out/markup_try-src"
  cp "$here/markup_try/app.mote" "$out/markup_try-src/app.mote"
  "$mote" build "$out/markup_try-src/app.mote" --out "$out/markup_try" >/dev/null
  (cd "$out/markup_try" && MOTE_DATA="$out/markup_try-data" exec bun server/main.js --port 6520 >"$out/markup_try.log" 2>&1) &
  pid=$!
  ready "$pid" 6520
  node "$here/real.mjs" http://localhost:6520/ "$here/markup_try.page.mjs" 2>&1 | grep -v '^console.error: \(TypeError\|Error\|live: \|Failed to load\)\|^page error\|^    at '
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "the back end's lines of a page fault: $(grep -c '"msg":"page fault"' "$out/markup_try.log")"
}

# Stacks by the program's lines (tests/stacks): a `server fn` that breaks in a fn it calls, a
# route, a block on a timer, and the page's own action and component's handler; what the log, `server
# on failure` and the page's `on failure` say of each; the source maps beside the back end, decoded,
# and never served.
real_stacks() {
  out="$here/out"
  rm -rf "$out/stacks-src" "$out/stacks" "$out/stacks-data"
  mkdir -p "$out/stacks-src/parts"
  cp "$here/stacks/app.mote" "$out/stacks-src/app.mote"
  cp "$here/stacks/parts/sums.mote" "$out/stacks-src/parts/sums.mote"
  "$mote" build "$out/stacks-src/app.mote" --out "$out/stacks" >/dev/null
  (cd "$out/stacks" && MOTE_DATA="$out/stacks-data" exec bun server/main.js --port 6522 >"$out/stacks.log" 2>&1) &
  pid=$!
  ready "$pid" 6522
  node "$here/real.mjs" http://localhost:6522/ "$here/stacks.page.mjs" 2>&1 | grep -v '^\(console.error\|page error\|    at \)'
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  node "$here/stacks.real.mjs" "$out/stacks" "$out/stacks.log" 2>&1
}

# The playground (examples/playground), built with its back end and served by
# Bun: every route with every demo the registry lists, and one thing worked
# per family, the back end's pages included (tests/playground.real.mjs). Its
# build is to say no warning.
real_pg_playground() {
  out="$here/out"
  rm -rf "$out/pg_playground" "$out/pg_playground-data"
  "$mote" build "$here/../examples/playground/app.mote" --out "$out/pg_playground" 2>&1 | grep -E 'warning|error' | sed 's/ ([0-9]* bytes.*//'
  (cd "$out/pg_playground" && PLAYGROUND_ADMINS="ada@playground.test" USAGE_AUTOMATION=count MOTE_PEER_SECRET=pg-test-secret-0123456789abcdef0123456789abcdef MOTE_URL=https://playground.motelang.com MOTE_DATA="$out/pg_playground-data" exec bun server/main.js --port 6541 >"$out/pg_playground.out" 2>"$out/pg_playground.log") &
  pid=$!
  ready "$pid" 6541
  node "$here/real.mjs" http://localhost:6541/ "$here/playground.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "what the back end logged: $(grep -c . "$out/pg_playground.log") lines on standard error, $(grep -cE '"level":"error"' "$out/pg_playground.out") faults in its log"
}

# The docs site, built from this checkout and served by its back end: every
# page, the sections of the map, the extensions' pages, search, an example
# that runs, a phone, dark, and no error in the console.
real_pg_site() {
  out="$here/out"
  rm -rf "$out/pg_site"
  MOTE_BIN="$mote" "$here/../docs/site/build.sh" --out "$out/pg_site" >/dev/null 2>&1 || echo "the site did not build"
  # Served by its own back end, as on motelang.com: it writes the whole addresses of what a link shows.
  rm -rf "$out/pg_site-data"
  (cd "$out/pg_site" && MOTE_URL=https://motelang.com MOTE_PEER_SECRET=pg-test-secret-0123456789abcdef0123456789abcdef MOTE_DATA="$out/pg_site-data" exec bun server/main.js --port 6540 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 6540
  node "$here/real.mjs" http://localhost:6540/ "$here/pg_site.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# The docs site as plain files (docs/site/build.sh --static): app.mote with its back end left out,
# every page drawn at build as <page>/index.html, a small file at each heading's address, _headers,
# sitemap.xml and robots.txt, and nothing of a back end. What the folder holds; served by
# `mote serve --404` (port 8500) as a file host serves it: the headers asked for, a page as it
# arrives, an address with no file; then a browser (tests/docs_static.real.mjs).
real_docs_static() {
  out="$here/out"
  d="$out/docs_static"
  rm -rf "$d"
  MOTE_URL=https://motelang.com MOTE_BIN="$mote" "$here/../docs/site/build.sh" --static --out "$d" > "$out/docs_static.log" 2>&1 || echo "the site did not build: $(tail -3 "$out/docs_static.log")"
  pages=$(node -e 'console.log(require(process.argv[1]).pages.length)' "$d/pages.json" 2>/dev/null)
  echo "built from: $(grep -o 'app.mote less [0-9]* item(s) of its back end and usage=, with static.mote' "$out/docs_static.log")"
  drawn=0
  for f in $(node -e 'for (const p of require(process.argv[1]).pages) console.log((p.path ? p.path + "/" : "") + "index.html")' "$d/pages.json"); do
    grep -q '<div id=mote-ahead data-at=' "$d/$f" && drawn=$((drawn + 1))
  done
  echo "pages drawn as files: $([ "$drawn" = "$pages" ] && echo every one || echo "NOT every one: $drawn of $pages")"
  echo "the files at /language's headings lead to it: $(grep -l 'location.replace("/language#h:' "$d"/language/*/index.html 2>/dev/null | wc -l | tr -d ' ' | sed 's/^0$/NONE/;s/^[1-9][0-9]*$/yes/')"
  for f in 404.html sw.js manifest.webmanifest og.png llms.txt llms-full.txt language.md sitemap.xml robots.txt _headers; do
    [ -f "$d/$f" ] || echo "missing: $f"
  done
  echo "sitemap: $(grep -c '<loc>https://motelang.com/' "$d/sitemap.xml" | sed "s/^$pages\$/a line for each page/"); robots: $(grep 'Sitemap' "$d/robots.txt")"
  echo "of a back end: server/ $([ -e "$d/server" ] && echo THERE || echo gone), Dockerfile $([ -e "$d/Dockerfile" ] && echo THERE || echo gone), .gz files $(find "$d" -name '*.gz' | wc -l | tr -d ' ')"
  echo "404.html is the page as built, not drawn: $(grep -c 'id=mote-ahead ' "$d/404.html" | sed 's/^0$/yes/;s/^[1-9].*/NO/')"
  "$mote" serve "$d" --port 8500 --404 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 8500
  for p in / /language /language/ "/assets/$(cd "$d/assets" && ls search.*.wasm)" /sw.js /language.md /no/such-page; do
    curl -s -D - -o "$out/docs_static.body" "http://localhost:8500$p" | tr -d '\r' > "$out/docs_static.head"
    echo "$p: $(head -1 "$out/docs_static.head" | cut -d' ' -f2) | $(grep -i '^cache-control:' "$out/docs_static.head" | cut -d' ' -f2-) | $(grep -ci '^x-content-type-options: nosniff' "$out/docs_static.head" | sed 's/^1$/nosniff/') | $(grep -i '^referrer-policy:' "$out/docs_static.head" | cut -d' ' -f2-) | $(grep -i '^content-security-policy:' "$out/docs_static.head" | cut -d' ' -f2-) | $(grep -o 'data-at="[^"]*"\|data-routes=paths' "$out/docs_static.body" | head -1)" | sed 's/search\.[0-9a-f]*\.wasm/search.<hash>.wasm/'
  done
  rm -f "$out/docs_static.head" "$out/docs_static.body"
  node "$here/real.mjs" http://localhost:8500/ "$here/docs_static.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Usage over the open line (E2c): tests/e2c_live/app.mote with usage=on autocapture=on, its
# page's events going over /live, the line's life as who is here (two tabs of one browser, a
# line that drops and opens again, one cut for good, a tab closed), presses, changes, rage and
# dead clicks, a browser that asks not to be tracked; then built with no usage: no line.
real_e2c_live() {
  out="$here/out"
  rm -rf "$out"/e2c_live-*
  for mode in on off; do
    mkdir -p "$out/e2c_live-src/$mode"
    printf '[packages]\nusage = "%s"\n' "$here/../extensions/usage" > "$out/e2c_live-src/$mode/mote.toml"
  done
  cp "$here/e2c_live/app.mote" "$out/e2c_live-src/on/app.mote"
  sed 's/ usage=on autocapture=on//' "$here/e2c_live/app.mote" > "$out/e2c_live-src/off/app.mote"
  port=6700
  for mode in on off; do
    "$mote" build "$out/e2c_live-src/$mode/app.mote" --out "$out/e2c_live-$mode" >/dev/null || echo "the build failed ($mode)"
    (cd "$out/e2c_live-$mode" && MOTE_DATA="$out/e2c_live-data-$mode" MOTE_USAGE_MS=150 MOTE_USAGE_GRACE=1500 USAGE_AUTOMATION=count exec bun server/main.js --port $port >"$out/e2c_live-$mode.log" 2>&1) &
    pid=$!
    ready "$pid" $port
    E2_MODE=$mode E2_URL="http://localhost:$port/" node "$here/real.mjs" "http://localhost:$port/" "$here/e2c_live.real.mjs"
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
    port=$((port + 1))
  done
  echo "-- what was built, and what the back end's log has"
  echo "faults in the logs: $(cat "$out"/e2c_live-on.log "$out"/e2c_live-off.log | grep -c '"msg":"fault"')"
  echo "the page with usage names the line: $(grep -c '"/live"' "$out/e2c_live-on/index.html"); the page without: $(grep -c '"/live"' "$out/e2c_live-off/index.html")"
  found=0
  for ip in 127.0.0.1 ::1; do
    n=$(cat "$out"/e2c_live-data-on/* 2>/dev/null | LC_ALL=C grep -a -c -F "$ip")
    found=$((found + n))
  done
  echo "the address the browsers came from, in the database's bytes: $found times"
}

# Product analytics (E2d): the extension's analytics tests (tests/e2d_analytics/app.mote with
# extensions/usage/analytics_tests.mote); then tests/e2d_analytics/shop.mote on SQLite (6710): its
# page's events by the log into the store, the capture door, the panel in a browser; then the same
# shop told to use ClickHouse (6712), against tests/e2d_clickhouse.mjs, a stand-in for ClickHouse's
# HTTP interface (6711): what SQL it is sent and what the shop makes of the answers. No ClickHouse
# is installed or reached.
real_e2d_analytics() {
  out="$here/out"
  rm -rf "$out"/e2d_analytics-*
  mkdir -p "$out/e2d_analytics-src"
  cp "$here"/e2d_analytics/*.mote "$out/e2d_analytics-src/"
  printf '[packages]\nusage = "%s"\n' "$here/../extensions/usage" > "$out/e2d_analytics-src/mote.toml"
  echo "-- mote test app.mote (the extension's analytics tests)"
  "$mote" test "$out/e2d_analytics-src/app.mote" 2>&1
  echo "  (exit $?)"
  "$mote" build "$out/e2d_analytics-src/shop.mote" --out "$out/e2d_analytics-shop" >/dev/null || echo "the build failed"
  (cd "$out/e2d_analytics-shop" && MOTE_DATA="$out/e2d_analytics-data" MOTE_CAPTURE_KEYS="site:pk_test_site1" MOTE_CAPTURE_RATE=100 MOTE_USAGE_MS=150 USAGE_AUTOMATION=count exec bun server/main.js --port 6710 >"$out/e2d_analytics-sqlite.log" 2>&1) &
  pid=$!
  ready "$pid" 6710
  E2_URL="http://localhost:6710/" node "$here/real.mjs" "http://localhost:6710/" "$here/e2d_analytics.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  # (Its own models and log, in a folder: under real_pg_suite too, where the run above had the database.)
  (cd "$out/e2d_analytics-shop" && MOTE_SQL= MOTE_DATA="$out/e2d_analytics-data-ch" MOTE_ANALYTICS="clickhouse://mote:sekret@localhost:6711/shop" MOTE_CAPTURE_KEYS="site:pk_test_site1" exec bun server/main.js --port 6712 >"$out/e2d_analytics-ch.log" 2>&1) &
  pid=$!
  node "$here/e2d_clickhouse.mjs" 6711 "http://localhost:6712/"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- what the back ends' logs have"
  echo "faults in the logs: $(cat "$out"/e2d_analytics-sqlite.log "$out"/e2d_analytics-ch.log | grep -c '"msg":"fault"')"
  found=0
  for ip in 127.0.0.1 ::1 203.0.113.9; do
    n=$(cat "$out"/e2d_analytics-data/* "$out"/e2d_analytics-data-ch/* 2>/dev/null | LC_ALL=C grep -a -c -F "$ip")
    found=$((found + n))
  done
  echo "an address (the browser's, or one a client sent as a property), in the databases' bytes: $found times"
}

# The web's own numbers (E2b): tests/e2b_web/app.mote in browsers that differ as people's do,
# against back ends that find the country five ways (a proxy's header, a file of address ranges,
# the time zone, nothing, and a browser a program drives that is not counted); then a file of
# ranges that is wrong, which the back end does not start with; and no address in anything kept.
real_e2b_web() {
  out="$here/out"
  rm -rf "$out"/e2b_web-*
  for kind in city country off; do
    mkdir -p "$out/e2b_web-src/$kind"
    printf '[packages]\nusage = "%s"\n' "$here/../extensions/usage" > "$out/e2b_web-src/$kind/mote.toml"
  done
  cp "$here/e2b_web/app.mote" "$out/e2b_web-src/city/app.mote"
  sed 's/ geo=city//' "$here/e2b_web/app.mote" > "$out/e2b_web-src/country/app.mote"
  sed 's/ geo=city/ geo=off/' "$here/e2b_web/app.mote" > "$out/e2b_web-src/off/app.mote"
  for kind in city country off; do
    "$mote" build "$out/e2b_web-src/$kind/app.mote" --out "$out/e2b_web-$kind" >/dev/null || echo "the build failed ($kind)"
  done
  port=6560
  for mode in header file zone off bots; do
    case $mode in
      header) kind=city; set -- MOTE_PROXY=1 MOTE_GEO_HEADER=cf-ipcountry MOTE_GEO_REGION_HEADER=cf-region MOTE_GEO_CITY_HEADER=cf-ipcity USAGE_AUTOMATION=count ;;
      file) kind=country; set -- MOTE_PROXY=1 MOTE_GEO_DB="$here/e2b_web/ranges.csv" USAGE_AUTOMATION=count ;;
      zone) kind=country; set -- MOTE_GEO_HEADER=cf-ipcountry USAGE_AUTOMATION=count ;;
      off) kind=off; set -- MOTE_PROXY=1 MOTE_GEO_HEADER=cf-ipcountry USAGE_AUTOMATION=count ;;
      bots) kind=country; set -- MOTE_PROXY=1 ;;
    esac
    (cd "$out/e2b_web-$kind" && exec env "$@" USAGE_SESSION_MINUTES=0.05 MOTE_DATA="$out/e2b_web-data-$mode" MOTE_USAGE_MS=150 bun server/main.js --port $port >"$out/e2b_web-$mode.log" 2>&1) &
    pid=$!
    ready "$pid" $port
    E2B_MODE=$mode E2B_URL="http://localhost:$port/" node "$here/real.mjs" "http://localhost:$port/" "$here/e2b_web.real.mjs"
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
    port=$((port + 1))
  done
  echo "-- what the back ends said, and kept"
  echo "the file of ranges, as the log says it was read: $(grep -o '"msg":"usage: the file of address ranges is read","ranges":[0-9]*' "$out/e2b_web-file.log" | sed 's/.*://')"
  echo "the header not believed without MOTE_PROXY, as the log says: $(grep -c 'MOTE_GEO_HEADER is set and MOTE_PROXY is not' "$out/e2b_web-zone.log")"
  echo "faults in the logs: $(cat "$out"/e2b_web-*.log | grep -c '"msg":"fault"')"
  ips="203.0.113.77 198.51.100.9 192.0.2.44 192.0.2.50 198.51.100.200 198.51.100.127 2001:db8::5 2001:db8:1::ff 10.0.0.1"
  found=0
  for ip in $ips; do
    n=$(cat "$out"/e2b_web-data-*/* "$out"/e2b_web-data-*/*/* "$out"/e2b_web-*.log 2>/dev/null | LC_ALL=C grep -a -c -F "$ip")
    found=$((found + n))
  done
  echo "the addresses the browsers came from, in the databases' bytes and the logs: $found times (of $(echo $ips | wc -w | tr -d ' ') addresses)"
  echo "-- a file of ranges that overlap: the back end does not start"
  (cd "$out/e2b_web-country" && MOTE_PROXY=1 MOTE_GEO_DB="$here/e2b_web/bad.csv" MOTE_DATA="$out/e2b_web-data-bad" exec bun server/main.js --port $port >"$out/e2b_web-bad.log" 2>&1) &
  pid=$!
  ready "$pid" $port
  if kill -0 $pid 2>/dev/null; then echo "it started"; kill $pid; fi
  wait $pid 2>/dev/null
  echo "what it said: $(grep -o 'MOTE_GEO_DB [^"]*line [0-9]*: [^"\\]*' "$out/e2b_web-bad.log" | sed "s#$here/##" | head -1)"
  (cd "$out/e2b_web-country" && MOTE_GEO_HEADER=x-real-ip MOTE_DATA="$out/e2b_web-data-bad" exec bun server/main.js --port $port >"$out/e2b_web-bad2.log" 2>&1) &
  pid=$!
  ready "$pid" $port
  if kill -0 $pid 2>/dev/null; then echo "it started"; kill $pid; fi
  wait $pid 2>/dev/null
  echo "a header that is not a country's: $(grep -o 'MOTE_GEO_HEADER is the header[^"\\]*' "$out/e2b_web-bad2.log" | head -1)"
}

# Several apps, one panel (E2b): tests/e2b_apps/site.mote built once and run as "site" (6571)
# and "planner" (6572), each passing its batches over a signed call to tests/e2b_apps/keeper.mote
# (6570), which keeps them under their app (`usageTake(batch, app)`) and does not count its own
# pages. The panel for each app, switched in place; a visitor who signs up, one person; and the
# keeper's door, which only a back end with the secret may call.
real_e2b_apps() {
  out="$here/out"
  rm -rf "$out"/e2b_apps-*
  secret=5a1e7c9b3d2f4a6e8c0b1d3f5a7c9e1b3d5f7a9c
  for app in site keeper; do
    mkdir -p "$out/e2b_apps-src/$app"
    printf '[packages]\nusage = "%s"\n' "$here/../extensions/usage" > "$out/e2b_apps-src/$app/mote.toml"
    cp "$here/e2b_apps/$app.mote" "$out/e2b_apps-src/$app/app.mote"
    "$mote" build "$out/e2b_apps-src/$app/app.mote" --out "$out/e2b_apps-$app" >/dev/null || echo "the build failed ($app)"
  done
  (cd "$out/e2b_apps-keeper" && MOTE_PEER_SECRET=$secret USAGE_AUTOMATION=count MOTE_DATA="$out/e2b_apps-data-keeper" exec bun server/main.js --port 6570 >"$out/e2b_apps-keeper.log" 2>&1) &
  keeper=$!
  (cd "$out/e2b_apps-site" && MOTE_PEER_SECRET=$secret USAGE_TO=http://localhost:6570/ USAGE_APP=site MOTE_USAGE_MS=150 MOTE_DATA="$out/e2b_apps-data-site" exec bun server/main.js --port 6571 >"$out/e2b_apps-site.log" 2>&1) &
  site=$!
  (cd "$out/e2b_apps-site" && MOTE_PEER_SECRET=$secret USAGE_TO=http://localhost:6570/ USAGE_APP=planner MOTE_USAGE_MS=150 MOTE_DATA="$out/e2b_apps-data-planner" exec bun server/main.js --port 6572 >"$out/e2b_apps-planner.log" 2>&1) &
  planner=$!
  ready "$keeper" 6570; ready "$site" 6571; ready "$planner" 6572
  E2B_PLANNER=http://localhost:6572/ E2B_KEEPER=http://localhost:6570/ node "$here/real.mjs" http://localhost:6571/ "$here/e2b_apps.real.mjs"
  kill $keeper $site $planner 2>/dev/null
  wait $keeper $site $planner 2>/dev/null
  echo "faults in the logs: $(cat "$out"/e2b_apps-*.log | grep -c '"msg":"fault"')"
  echo "the site and the planner keep no usage of their own: $(cat "$out"/e2b_apps-data-site/*.sqlite "$out"/e2b_apps-data-planner/*.sqlite 2>/dev/null | LC_ALL=C grep -a -c 'UsageRaw')"
}
# What a shared link shows, as the back end serves the page: the tags made whole from
# the request's address (as it is; behind a proxy; MOTE_URL), a route's own at its path,
# what a request cannot write in; then `share()` in a browser, with a share sheet and without.
real_share() {
  out="$here/out"
  rm -rf "$out/share-src" "$out/share" "$out"/share-data-*
  mkdir -p "$out/share-src"
  cp "$here/share/app.mote" "$here/share/share.png" "$here/share/pricing.png" "$out/share-src/"
  "$mote" build "$out/share-src/app.mote" --out "$out/share" | sed -n 's/^.* bytes in all, with /ships: /p'
  (cd "$out/share" && MOTE_DATA="$out/share-data-1" exec bun server/main.js --port 5971 >/dev/null 2>"$out/share-1.log") &
  one=$!
  (cd "$out/share" && MOTE_PROXY=1 MOTE_DATA="$out/share-data-2" exec bun server/main.js --port 5972 >/dev/null 2>"$out/share-2.log") &
  two=$!
  (cd "$out/share" && MOTE_URL=https://shop.example/ MOTE_DATA="$out/share-data-3" exec bun server/main.js --port 5973 >/dev/null 2>"$out/share-3.log") &
  three=$!
  ready "$one" 5971; ready "$two" 5972; ready "$three" 5973
  node "$here/share.real.mjs" "$out/share" 2>&1
  echo "-- the page, in a browser"
  node "$here/real.mjs" http://localhost:5971/pricing "$here/share.page.mjs"
  kill $one $two $three 2>/dev/null
  wait $one $two $three 2>/dev/null
}

# Pictures from a phone: the camera, and files chosen and not read.
real_photos() {
  rm -rf "$here/out/photos" "$here/out/photos-data"
  "$mote" build "$here/photos/app.mote" --out "$here/out/photos" >/dev/null 2>&1
  (cd "$here/out/photos" && MOTE_DATA="$here/out/photos-data" exec bun server/main.js --port 6620 >/dev/null 2>"$here/out/photos.log") &
  pid=$!
  ready "$pid" 6620
  node "$here/real.mjs" http://localhost:6620/ "$here/photos.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# A photo decoded no larger than it is wanted, and one there is no memory for.
real_photos_fit() {
  rm -rf "$here/out/photos_fit" "$here/out/photos_fit-data"
  "$mote" build "$here/photos_fit/app.mote" --out "$here/out/photos_fit" >/dev/null 2>&1
  (cd "$here/out/photos_fit" && MOTE_DATA="$here/out/photos_fit-data" exec bun server/main.js --port 6621 >/dev/null 2>"$here/out/photos_fit.log") &
  pid=$!
  ready "$pid" 6621
  node "$here/real.mjs" http://localhost:6621/ "$here/photos_fit.real.mjs"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# Storage that stays: asked for, read, measured, found full, and kept through a page that is killed.
real_room() {
  "$mote" build "$here/room/app.mote" --out "$here/out/room" >/dev/null
  "$mote" serve "$here/out/room" --port 6622 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 6622
  node "$here/real.mjs" http://localhost:6622/ "$here/room.real.mjs"
  kill $pid 2>/dev/null
}

# A page to the screen's edges, and the same without the word.
real_edges() {
  rm -rf "$here/out/edges-src"
  mkdir -p "$here/out/edges-src"
  sed 's/ edges=cover//' "$here/edges/app.mote" > "$here/out/edges-src/app.mote"
  "$mote" build "$here/edges/app.mote" --out "$here/out/edges" --single >/dev/null
  "$mote" build "$here/out/edges-src/app.mote" --out "$here/out/edges-plain" --single >/dev/null
  node "$here/real.mjs" "$here/out/edges/index.html" "$here/edges.real.mjs"
  echo "-- without the word"
  node "$here/real.mjs" "$here/out/edges-plain/index.html" "$here/edges.real.mjs"
}

# `extern js` and `extern script`: the program's own JavaScript on the page, in a worker and on the back end.
real_externjs() {
  out="$here/out"
  rm -rf "$out/externjs" "$out/externjs-data"
  "$mote" build "$here/externjs/app.mote" --out "$out/externjs" >/dev/null
  (cd "$out/externjs" && MOTE_DATA="$out/externjs-data" exec bun server/main.js --port 6740 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 6740
  node "$here/real.mjs" http://localhost:6740/ "$here/externjs.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- one file (--single): the files inside the page"
  "$mote" build "$here/externjs/app.mote" --out "$out/externjs-single" --single >/dev/null
  node "$here/real.mjs" "$out/externjs-single/index.html" "$here/externjs.real.mjs" 2>&1
}

real_paths() {
  out="$here/out"
  rm -rf "$out/paths" "$out/paths-data" "$out/paths-single"
  "$mote" build "$here/paths/app.mote" --out "$out/paths" >/dev/null
  (cd "$out/paths" && MOTE_DATA="$out/paths-data" exec bun server/main.js --port 6745 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 6745
  echo "-- the back end: every route's path is the page, a route's own tags, no move to #"
  for p in /notes/3 /notes "/no/such/place"; do
    page=$(curl -s "http://localhost:6745$p")
    echo "$p: $(curl -s -o /dev/null -w '%{http_code}' "http://localhost:6745$p") paths=$(echo "$page" | grep -c 'data-routes=paths') base=$(echo "$page" | grep -o '<base href="[^"]*">' | tr '\n' ' ')moved=$(echo "$page" | grep -c 'replaceState(null') og=$(echo "$page" | grep -o '<meta property="og:title" content="[^"]*">')"
  done
  node "$here/real.mjs" "http://localhost:6745/notes/3?q=fir" "$here/paths.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- a static host: 404.html is the page; mote serve answers a path with it"
  cmp -s "$out/paths/index.html" "$out/paths/404.html" && echo "404.html is the page"
  "$mote" serve "$out/paths" --port 6742 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 6742
  echo "mote serve /notes/3: $(curl -s -o /dev/null -w '%{http_code}' http://localhost:6742/notes/3) $(curl -s http://localhost:6742/notes/3 | grep -c 'data-routes=paths')"
  node "$here/real.mjs" "http://localhost:6742/notes/3?q=fir" "$here/paths.real.mjs" 2>&1 | grep -E "^(opened|a link|go|back|reloaded)"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- below a sub-path (base=\"/shop/\"), on a host that answers what it has no file for with the page"
  rm -rf "$out/paths-sub-src" "$out/paths-sub"
  mkdir -p "$out/paths-sub-src"
  cp -R "$here/paths/public" "$out/paths-sub-src/"
  sed 's|routes=paths|routes=paths base="/shop/"|' "$here/paths/app.mote" > "$out/paths-sub-src/app.mote"
  "$mote" build "$out/paths-sub-src/app.mote" --out "$out/paths-sub/shop" >/dev/null
  (cd "$out/paths-sub" && exec bun -e 'Bun.serve({port: 6746, async fetch(r) { const p = decodeURIComponent(new URL(r.url).pathname); const f = Bun.file("." + p); return (!p.endsWith("/") && !p.includes("..") && await f.exists()) ? new Response(f) : new Response(Bun.file("./shop/index.html"), {headers: {"content-type": "text/html"}}) }})' >/dev/null 2>&1) &
  pid=$!
  sleep 0.5
  node "$here/real.mjs" "http://localhost:6746/shop/notes/3?q=fir" "$here/paths.real.mjs" 2>&1 | grep -E "^(opened|a link|the whole|back|go|a file|reloaded)"
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- mote dev answers a path with the page"
  "$mote" dev "$here/paths/app.mote" --port 6743 >/dev/null 2>&1 &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10; do curl -s -o /dev/null http://localhost:6743/ && break; sleep 0.3; done
  echo "mote dev /notes/3: $(curl -s -o /dev/null -w '%{http_code}' http://localhost:6743/notes/3) $(curl -s http://localhost:6743/notes/3 | grep -c 'data-routes=paths')"
  kill $pid 2>/dev/null
  # (And the back end it started, on the port after its own.)
  kill $(lsof -ti tcp:6744 -sTCP:LISTEN) 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- one file, from file://: the routes are after #"
  "$mote" build "$here/paths/app.mote" --out "$out/paths-single" --single >/dev/null
  node "$here/real.mjs" "$out/paths-single/index.html" "$here/paths.real.mjs" 2>&1
  echo "-- routes after #, as unsaid: the query and unsaved work there"
  rm -rf "$out/paths-hash-src" "$out/paths-hash"
  mkdir -p "$out/paths-hash-src"
  sed 's| routes=paths||' "$here/paths/app.mote" > "$out/paths-hash-src/app.mote"
  "$mote" build "$out/paths-hash-src/app.mote" --out "$out/paths-hash" --single >/dev/null
  node "$here/real.mjs" "$out/paths-hash/index.html" "$here/paths.hash.mjs" 2>&1
}

real_words() {
  out="$here/out"
  rm -rf "$out/words"
  "$mote" build "$here/words/app.mote" --out "$out/words" --single >/dev/null 2>&1
  echo "-- a browser that asks for English"
  CHROME_FLAGS="--lang=en-US" node "$here/real.mjs" "$out/words/index.html" "$here/words.real.mjs" 2>&1
  echo "-- a browser that asks for Austrian German: the app's de"
  CHROME_FLAGS="--lang=de-AT" node "$here/real.mjs" "$out/words/index.html" "$here/words.real.mjs" 2>&1 | grep -E "^(the reader|opened)"
  echo "-- an app with no words: its own lang=, and root lang= over it"
  rm -rf "$out/words-plain"
  "$mote" build "$here/words/plain.mote" --out "$out/words-plain" --single >/dev/null 2>&1
  node "$here/real.mjs" "$out/words-plain/index.html" "$here/words.plain.mjs" 2>&1
}

# The extensions for other services (extensions/stripe, …), each against a stand-in of its
# service (tests/svc_standin.mjs <service> <port>), which answers in the service's shape and
# keeps what it was sent; nothing reaches the network. `svc_build <name> <ext…>`: the program
# tests/svc_<name>/app.mote built with those extensions, and its unit.mote beside it for `mote test`.
svc_build() {
  svc=$1; shift
  out="$here/out"
  rm -rf "$out/svc_$svc-src" "$out/svc_$svc-unit" "$out/svc_$svc" "$out/svc_$svc-data"
  mkdir -p "$out/svc_$svc-src" "$out/svc_$svc-unit"
  cp "$here/svc_$svc/app.mote" "$out/svc_$svc-src/"
  cp "$here/svc_$svc/unit.mote" "$out/svc_$svc-unit/"
  printf '[packages]\n' > "$out/svc_$svc-src/mote.toml"
  for ext in "$@"; do printf '%s = "%s"\n' "$ext" "$here/../extensions/$ext" >> "$out/svc_$svc-src/mote.toml"; done
  cp "$out/svc_$svc-src/mote.toml" "$out/svc_$svc-unit/mote.toml"
  "$mote" build "$out/svc_$svc-src/app.mote" --out "$out/svc_$svc" >/dev/null || echo "the build failed"
}

# Stripe (extensions/stripe): the stand-in on 6800, the shop on 6801. Then the extension's own
# tests, and that the shop's log never held the key or the webhook's secret.
real_svc_stripe() {
  svc_build stripe stripe
  out="$here/out"
  node "$here/svc_standin.mjs" stripe 6800 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_stripe" && exec env STRIPE_API=http://localhost:6800 STRIPE_KEY=sk_test_standin_0123456789 STRIPE_WEBHOOK_SECRET=whsec_standin_abcdef \
    STRIPE_CONNECT_WEBHOOK_SECRET=whsec_standin_connect STRIPE_FILES_API=http://localhost:6800 \
    MOTE_DATA="$out/svc_stripe-data" bun server/main.js --port 6801 >"$out/svc_stripe.log" 2>&1) &
  shop=$!
  listening "$standin" 6800; ready "$shop" 6801
  node "$here/svc_stripe.mjs" 6801 6800 whsec_standin_abcdef whsec_standin_connect 2>&1
  kill $standin $shop 2>/dev/null
  wait $standin $shop 2>/dev/null
  echo "-- the shop's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_stripe.log")"
  echo "lines that hold the key or the webhook's secret: $(grep -c 'sk_test_standin\|whsec_standin' "$out/svc_stripe.log")"
  echo "-- mote test unit.mote (the extension's tests, and the hooks')"
  "$mote" test "$out/svc_stripe-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Mail (extensions/mail): one build, at a stand-in Resend (6802, the shop on 6803) and at a
# stand-in Cloudflare Email Service (6804, the shop on 6805). Then the extension's own tests.
real_svc_mail() {
  svc_build mail mail
  out="$here/out"
  node "$here/svc_standin.mjs" resend 6802 >/dev/null 2>&1 &
  r=$!
  node "$here/svc_standin.mjs" cloudflare 6804 >/dev/null 2>&1 &
  c=$!
  rm -rf "$out/svc_mail-data-r" "$out/svc_mail-data-c"
  (cd "$out/svc_mail" && exec env MAIL_FROM=hello@shop.test MAIL_API=http://localhost:6802 MAIL_KEY=re_standin_0123456789 MAIL_WEBHOOK_SECRET=whsec_c3RhbmRpbi1zZWNyZXQtMDEyMzQ1Njc4OQ== \
    MOTE_DATA="$out/svc_mail-data-r" bun server/main.js --port 6803 >"$out/svc_mail-r.log" 2>&1) &
  rs=$!
  (cd "$out/svc_mail" && exec env MAIL_FROM=hello@shop.test MAIL_PROVIDER=cloudflare MAIL_ACCOUNT=acc_standin MAIL_API=http://localhost:6804/client/v4 MAIL_KEY=cf_standin_0123456789 MAIL_WEBHOOK_SECRET=whsec_c3RhbmRpbi1zZWNyZXQtMDEyMzQ1Njc4OQ== \
    MOTE_DATA="$out/svc_mail-data-c" bun server/main.js --port 6805 >"$out/svc_mail-c.log" 2>&1) &
  cs=$!
  ready "$rs" 6803; ready "$cs" 6805
  node "$here/svc_mail.mjs" 6803 6802 6805 6804 whsec_c3RhbmRpbi1zZWNyZXQtMDEyMzQ1Njc4OQ== 2>&1
  kill $r $c $rs $cs 2>/dev/null
  wait $r $c $rs $cs 2>/dev/null
  echo "-- the two logs"
  echo "faults: $(cat "$out/svc_mail-r.log" "$out/svc_mail-c.log" | grep -c '"msg":"fault"')"
  echo "lines that hold a key or the webhook's secret: $(cat "$out/svc_mail-r.log" "$out/svc_mail-c.log" | grep -c '_standin_0123\|c3RhbmRpbi1zZWNyZXQ')"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_mail-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# PayPal (extensions/paypal): the stand-in on 6912; the shop on 6913, checking events by
# PayPal's verify call, and again on 6914 set to PAYPAL_VERIFY=cert, which is refused until
# crypto.cert is on main. Then the
# extension's own tests, and that no log held the secret or a token.
real_svc_paypal() {
  svc_build paypal paypal
  out="$here/out"
  node "$here/svc_standin.mjs" paypal 6912 >/dev/null 2>&1 &
  standin=$!
  rm -rf "$out/svc_paypal-data-a" "$out/svc_paypal-data-c"
  (cd "$out/svc_paypal" && exec env PAYPAL_API=http://localhost:6912 PAYPAL_CLIENT_ID=paypal-client-standin PAYPAL_SECRET=paypal-secret-standin PAYPAL_WEBHOOK_ID=WH-STANDIN-HOOK \
    MOTE_DATA="$out/svc_paypal-data-a" bun server/main.js --port 6913 >"$out/svc_paypal-a.log" 2>&1) &
  shop=$!
  (cd "$out/svc_paypal" && exec env PAYPAL_API=http://localhost:6912 PAYPAL_CLIENT_ID=paypal-client-standin PAYPAL_SECRET=paypal-secret-standin PAYPAL_WEBHOOK_ID=WH-STANDIN-HOOK PAYPAL_VERIFY=cert \
    MOTE_DATA="$out/svc_paypal-data-c" bun server/main.js --port 6914 >"$out/svc_paypal-c.log" 2>&1) &
  certs=$!
  ready "$shop" 6913; ready "$certs" 6914
  node "$here/svc_paypal.mjs" 6913 6914 6912 2>&1
  kill $standin $shop $certs 2>/dev/null
  wait $standin $shop $certs 2>/dev/null
  echo "-- the shops' logs"
  echo "faults: $(cat "$out/svc_paypal-a.log" "$out/svc_paypal-c.log" | grep -c '"msg":"fault"')"
  echo "lines that hold the secret or a token: $(cat "$out/svc_paypal-a.log" "$out/svc_paypal-c.log" | grep -c 'paypal-secret-standin\|A21AA-standin')"
  echo "-- mote test unit.mote (the extension's tests, and the hooks')"
  "$mote" test "$out/svc_paypal-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Paddle (extensions/paddle): the stand-in on 6915, the shop on 6916. Then the extension's own
# tests, and that the shop's log never held the key or the webhook's secret.
real_svc_paddle() {
  svc_build paddle paddle
  out="$here/out"
  node "$here/svc_standin.mjs" paddle 6915 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_paddle" && exec env PADDLE_API=http://localhost:6915 PADDLE_KEY=pdl_sdbx_apikey_standin_0123456789 PADDLE_WEBHOOK_SECRET=pdl_ntfset_standin_secret \
    MOTE_DATA="$out/svc_paddle-data" bun server/main.js --port 6916 >"$out/svc_paddle.log" 2>&1) &
  shop=$!
  listening "$standin" 6915; ready "$shop" 6916
  node "$here/svc_paddle.mjs" 6916 6915 2>&1
  kill $standin $shop 2>/dev/null
  wait $standin $shop 2>/dev/null
  echo "-- the shop's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_paddle.log")"
  echo "lines that hold the key or the webhook's secret: $(grep -c 'apikey_standin\|ntfset_standin' "$out/svc_paddle.log")"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_paddle-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Polar (extensions/polar, with extensions/mail for its Standard Webhooks check): the stand-in
# on 6917, the shop on 6918. Then the extension's own tests, and that the shop's log never held
# the token or the webhook's secret.
real_svc_polar() {
  svc_build polar polar
  out="$here/out"
  node "$here/svc_standin.mjs" polar 6917 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_polar" && exec env POLAR_API=http://localhost:6917 POLAR_TOKEN=polar_oat_standin_0123456789 POLAR_WEBHOOK_SECRET=polar_whs_standin_secret \
    MOTE_DATA="$out/svc_polar-data" bun server/main.js --port 6918 >"$out/svc_polar.log" 2>&1) &
  shop=$!
  listening "$standin" 6917; ready "$shop" 6918
  node "$here/svc_polar.mjs" 6918 6917 2>&1
  kill $standin $shop 2>/dev/null
  wait $standin $shop 2>/dev/null
  echo "-- the shop's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_polar.log")"
  echo "lines that hold the token or the webhook's secret: $(grep -c 'polar_oat_standin\|polar_whs_standin' "$out/svc_polar.log")"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_polar-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Replicate (extensions/replicate): the stand-in on 6806, the studio on 6807; the stand-in
# posts its webhooks to the studio. Then the extension's own tests.
real_svc_replicate() {
  svc_build replicate replicate
  out="$here/out"
  node "$here/svc_standin.mjs" replicate 6806 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_replicate" && exec env REPLICATE_API=http://localhost:6806 REPLICATE_KEY=r8_standin_0123456789 REPLICATE_WEBHOOK=http://localhost:6807/replicate/webhook \
    REPLICATE_SECRET=whsec_cmVwbGljYXRlLXN0YW5kaW4tc2VjcmV0 MOTE_DATA="$out/svc_replicate-data" bun server/main.js --port 6807 >"$out/svc_replicate.log" 2>&1) &
  studio=$!
  listening "$standin" 6806; ready "$studio" 6807
  node "$here/svc_replicate.mjs" 6807 6806 2>&1
  kill $standin $studio 2>/dev/null
  wait $standin $studio 2>/dev/null
  echo "-- the studio's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_replicate.log")"
  echo "lines that hold the token: $(grep -c 'r8_standin' "$out/svc_replicate.log")"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_replicate-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# S3 (extensions/s3): a stand-in store on 6808 that checks every signature itself, the
# program on 6809 (path style, region auto, parts of 5000 bytes). Then the extension's tests,
# which hold AWS's published SigV4 examples.
real_svc_s3() {
  svc_build s3 s3 aws
  out="$here/out"
  node "$here/svc_standin.mjs" s3 6808 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_s3" && exec env S3_ENDPOINT=http://localhost:6808 S3_BUCKET=shop S3_REGION=auto S3_KEY_ID=standin-key-id S3_SECRET=standin-secret-0123456789 S3_PART_SIZE=5000 \
    MOTE_DATA="$out/svc_s3-data" bun server/main.js --port 6809 >"$out/svc_s3.log" 2>&1) &
  app=$!
  sleep 0.8
  node "$here/svc_s3.mjs" 6809 6808 2>&1
  kill $standin $app 2>/dev/null
  wait $standin $app 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_s3.log")"
  echo "lines that hold the secret: $(grep -c 'standin-secret' "$out/svc_s3.log")"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_s3-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# A back end where its disk does not last: `mote check --disk` (tests/ephemeral, and two programs
# of the suite), then tests/ephemeral.real.mjs: the key notifications are signed with, kept in a
# Postgres the run starts (8474) for back ends on 8475 and 8476 that start again with fresh data
# folders, a push service of the test's own (8477) that refuses a push signed with another key;
# MOTE_VAPID (8478); a vapid.json carried into Postgres (8479); the warning each says as it starts.
real_ephemeral() {
  out="$here/out"
  rm -rf "$out"/ephemeral*
  for port in 8474 8475 8476 8477 8478 8479; do taken $port && return; done
  echo "-- mote check --disk"
  (cd "$here" && "$mote" check ephemeral/app.mote --disk)
  (cd "$here" && "$mote" check ephemeral/app.mote --disk --json) | node -e 'let t="";process.stdin.on("data",(d)=>(t+=d)).on("end",()=>console.log("--json: " + JSON.parse(t).disk.map((d)=>d.key).join(" ")))'
  (cd "$here" && "$mote" check files_store/app.mote --disk)
  (cd "$here" && "$mote" check pages/todo/app.mote --disk)
  mkdir -p "$out/ephemeral-src"
  cp "$here/ephemeral/app.mote" "$out/ephemeral-src/"
  "$mote" build "$out/ephemeral-src/app.mote" --out "$out/ephemeral" >/dev/null || echo "the build failed"
  . "$here/pg_cluster.sh"
  trap 'pg_down "$out/ephemeral-pg"' EXIT
  pg_up "$out/ephemeral-pg" 8474 || return
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8474 -U mote -d postgres -c "create database disk" -c "create database disk2"
  bun "$here/ephemeral.real.mjs" "$out" "postgres://mote@127.0.0.1:8474/disk?sslmode=disable" "postgres://mote@127.0.0.1:8474/disk2?sslmode=disable" 2>&1
  pg_down "$out/ephemeral-pg"
}

# A model's `file` fields with their bytes in an S3-compatible store (MOTE_FILES), not on disk:
# the stand-in store of svc_standin.mjs on 8460, asking what Cloudflare R2 asks of parts. First
# tests/files_store (bun tests/files_store.real.mjs, back ends on 8461-8464 and 8470): two back
# ends at one database and one store, a large file both ways in bounded memory, pieces, rules,
# deletion, turns undone, the sweep, the cap, a wrong key, settings refused; and two back ends with
# their models in a Postgres the run starts (tests/pg_cluster.sh, 8471; 8472, 8473). Then the drivers of
# real_backend3 (8465, its mail stand-in 8466), real_photos (8467), real_media_page (8468) and
# real_slick_files' files half (8469), against the same programs with the setting on, each held
# against that test's own expectation.
real_files_store() {
  out="$here/out"
  rm -rf "$out"/files_store*
  for port in 8460 8461 8462 8463 8464 8465 8466 8467 8468 8469 8470 8471 8472 8473; do taken $port && return; done
  mkdir -p "$out/files_store-src"
  cp "$here/files_store/app.mote" "$out/files_store-src/"
  "$mote" build "$out/files_store-src/app.mote" --out "$out/files_store" >/dev/null || echo "the build failed"
  S3_LIKE_R2=1 node "$here/svc_standin.mjs" s3 8460 >/dev/null 2>&1 &
  standin=$!
  listening "$standin" 8460
  . "$here/pg_cluster.sh"
  trap 'pg_down "$out/files_store-pg"' EXIT
  pg_up "$out/files_store-pg" 8471 || { kill $standin; return; }
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8471 -U mote -d postgres -c "create database files"
  FILES_PG_URL="postgres://mote@127.0.0.1:8471/files?sslmode=disable" bun "$here/files_store.real.mjs" "$out" 8460 2>&1
  pg_down "$out/files_store-pg"
  store="MOTE_FILES=s3://shop/%s?endpoint=http://localhost:8460 MOTE_FILES_KEY_ID=standin-key-id MOTE_FILES_SECRET=standin-secret-0123456789"
  # (Each test's output against its own expectation; for slick_files, the files half of it.)
  same() {
    sed -E -i.raw 's/\(id [0-9a-f]{24}\)/(id <of the call>)/g' "$out/files_store-$1.txt"
    n=$(wc -l <"$out/files_store-$1.txt")
    head -n "$n" "$here/expect/$1.txt" >"$out/files_store-$1.want"
    [ "$1" = real_slick_files ] || cp "$here/expect/$1.txt" "$out/files_store-$1.want"
    if diff "$out/files_store-$1.want" "$out/files_store-$1.txt" >"$out/files_store-$1.diff"; then
      echo "$1, its files in the store: the same as its own expectation"
    else
      echo "$1, its files in the store: NOT as its own expectation"
      cat "$out/files_store-$1.diff"
    fi
  }
  # real_backend3, as it runs there.
  mkdir -p "$out/files_store-backend3-src"
  cp -R "$here/backend3/." "$out/files_store-backend3-src/"
  {
    "$mote" build "$out/files_store-backend3-src/app.mote" --out "$out/files_store-backend3" | sed -n 's/^.*: the back end, answering/the back end answers/p;/^models/,$p'
    (cd "$out/files_store-backend3" && exec env $(printf "$store" backend3) MAIL_URL=http://localhost:8466 MAIL_KEY=a-key-from-the-service MAIL_FROM=rookery@example.test SITE=https://rookery.example.test MOTE_MAX_BODY=200000 MOTE_MAX_FILE=3000000 MOTE_DATA="$out/files_store-backend3/data" bun server/main.js --port 8465 >/dev/null 2>"$out/files_store-backend3.log") &
    pid=$!
    ready "$pid" 8465
    FILES_STORE=http://localhost:8460 BACKEND3_PORT=8465 BACKEND3_MAIL_PORT=8466 node "$here/backend3.real.mjs" "$out/files_store-backend3/data" 2>&1
    echo "-- the page, in a browser"
    node "$here/real.mjs" http://localhost:8465/ "$here/backend3.page.mjs"
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
  } >"$out/files_store-real_backend3.txt" 2>&1
  same real_backend3
  echo "  files/ in its data folder: $(ls "$out/files_store-backend3/data/files" 2>/dev/null | wc -l | tr -d ' ')"
  # real_photos, real_media_page and the files half of real_slick_files: a page, in a browser.
  for t in "photos 8467 tests/photos" "media_page 8468 tests/media_page" "slick_files 8469 examples/slick"; do
    set -- $t
    mkdir -p "$out/files_store-$1-src"
    cp -R "$here/../$3/." "$out/files_store-$1-src/"
    # (What the build says on its standard error is the test's first lines, as there; but for real_photos.)
    "$mote" build "$out/files_store-$1-src/app.mote" --out "$out/files_store-$1" >/dev/null 2>"$out/files_store-real_$1.txt"
    [ "$1" = photos ] && : >"$out/files_store-real_$1.txt"
    (cd "$out/files_store-$1" && exec env $(printf "$store" "$1") SLICK_MAX_FILE=400000 MOTE_DATA="$out/files_store-$1-data" bun server/main.js --port $2 >/dev/null 2>"$out/files_store-$1.log") &
    pid=$!
    ready "$pid" $2
    flags=""
    [ "$1" = media_page ] && flags="--use-fake-device-for-media-stream --use-fake-ui-for-media-stream"
    CHROME_FLAGS="$flags" node "$here/real.mjs" http://localhost:$2/ "$here/$1.real.mjs" >>"$out/files_store-real_$1.txt" 2>&1
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
    same "real_$1"
    echo "  files/ in its data folder: $(ls "$out/files_store-$1-data/files" 2>/dev/null | wc -l | tr -d ' ')"
  done
  echo "-- the store at the end: the folders that hold keys"
  curl -s http://localhost:8460/_s3/keys | node -e 'let t="";process.stdin.on("data",(d)=>(t+=d)).on("end",()=>console.log([...new Set(JSON.parse(t).keys.map((k)=>k.key.split("/")[0]))].sort().join(" ")))'
  kill $standin 2>/dev/null
  wait $standin 2>/dev/null
}

# AWS (extensions/aws): a stand-in on 6930 that lends the program a role's keys by IMDSv2 and
# checks every SigV4 signature itself (SQS, DynamoDB, Lambda, Secrets Manager, SSM, EventBridge,
# SNS, SES, Bedrock and its event stream), the program on 6931 (SES as mailSend's provider,
# Bedrock as the ai extension's). Then the extension's own tests, AWS's SigV4 suite among them.
real_svc_aws() {
  svc_build aws aws mail ai
  out="$here/out"
  node "$here/svc_aws_standin.mjs" 6930 6931 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_aws" && exec env AWS_REGION=us-east-1 AWS_ENDPOINT_URL=http://localhost:6930 AWS_EC2_METADATA_SERVICE_ENDPOINT=http://localhost:6930 \
    MAIL_PROVIDER=ses MAIL_FROM=hello@shop.test AWS_SNS_TOPICS=arn:aws:sns:us-east-1:123456789012:mail-events AI_PROVIDER=bedrock AI_MODEL=us.anthropic.claude-standin-v1:0 \
    MOTE_DATA="$out/svc_aws-data" bun server/main.js --port 6931 >"$out/svc_aws.log" 2>&1) &
  app=$!
  listening "$standin" 6930; ready "$app" 6931
  node "$here/svc_aws.mjs" 6931 6930 2>&1
  kill $standin $app 2>/dev/null; wait $standin $app 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_aws.log")"
  echo "lines that hold the lent secret or token: $(grep -c 'lent-secret\|lent-session' "$out/svc_aws.log")"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_aws-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Azure (extensions/azure): Blob Storage's SharedKey and SAS and Communication Services' HMAC,
# each against the signature Node's crypto works out from Microsoft's documented strings to sign;
# the requests and answers by `given net`. (No stand-in server: `mote test` only.)
real_svc_azure() {
  svc_build azure azure mail
  out="$here/out"
  "$mote" test "$out/svc_azure-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Google Cloud (extensions/gcloud): a stand-in of Google's APIs on 6940 that checks each service
# account's JWT and V4 signature itself (APNs, over cleartext HTTP/2, on 6942), the program on 6941
# (Gmail as mailSend's provider, Vertex as the ai extension's). Then the extension's own tests.
real_svc_gcloud() {
  svc_build gcloud gcloud mail ai
  out="$here/out"
  rm -rf "$out/svc_gcloud-keys"; mkdir -p "$out/svc_gcloud-keys"
  node "$here/svc_gcloud_standin.mjs" 6940 "$out/svc_gcloud-keys" >/dev/null 2>&1 &
  standin=$!
  listening "$standin" 6940
  (cd "$out/svc_gcloud" && exec env GOOGLE_SERVICE_ACCOUNT="$(cat "$out/svc_gcloud-keys/sa.json")" GOOGLE_API_URL=http://localhost:6940 GCS_BUCKET=shop GCS_CHUNK_SIZE=262144 GOOGLE_PROJECT=proj \
    MAIL_PROVIDER=gmail MAIL_FROM=ada@shop.test GMAIL_SENDER=ada@shop.test AI_PROVIDER=vertex AI_MODEL=gemini-2.5-flash \
    GOOGLE_CERTS_URL=http://localhost:6940/oauth2/v3/certs PUBSUB_PUSH_EMAIL=push@proj.iam.gserviceaccount.com \
    APNS_API=http://localhost:6942 MOTE_HTTP2_PLAIN=1 APNS_KEY="$(cat "$out/svc_gcloud-keys/apns.p8")" APNS_KEY_ID=APNSKEY001 APNS_TEAM_ID=TEAM000001 APNS_TOPIC=test.shop.app \
    MOTE_DATA="$out/svc_gcloud-data" bun server/main.js --port 6941 >"$out/svc_gcloud.log" 2>&1) &
  app=$!
  ready "$app" 6941
  node "$here/svc_gcloud.mjs" 6941 6940 2>&1
  kill $standin $app 2>/dev/null; wait $standin $app 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_gcloud.log")"
  echo "lines that hold the key: $(grep -c 'PRIVATE KEY\|MIIEvQ' "$out/svc_gcloud.log")"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_gcloud-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# AI (extensions/ai): one build, at a stand-in Anthropic (6810, the app on 6811) and at a
# stand-in OpenAI-style service (6812, the app on 6813); then AiChat in a browser, at the
# first; then the extension's own tests.
real_svc_ai() {
  svc_build ai ai
  out="$here/out"
  node "$here/svc_standin.mjs" anthropic 6810 >/dev/null 2>&1 &
  a=$!
  node "$here/svc_standin.mjs" openai 6812 >/dev/null 2>&1 &
  o=$!
  rm -rf "$out/svc_ai-data-a" "$out/svc_ai-data-o"
  (cd "$out/svc_ai" && exec env AI_API=http://localhost:6810 AI_KEY=sk-ant-standin-0123456789 \
    MOTE_DATA="$out/svc_ai-data-a" bun server/main.js --port 6811 >"$out/svc_ai-a.log" 2>&1) &
  as=$!
  (cd "$out/svc_ai" && exec env AI_PROVIDER=openai AI_MODEL=standin-model AI_API=http://localhost:6812/v1 AI_KEY=sk-standin-0123456789 \
    MOTE_DATA="$out/svc_ai-data-o" bun server/main.js --port 6813 >"$out/svc_ai-o.log" 2>&1) &
  os=$!
  ready "$as" 6811; ready "$os" 6813
  node "$here/svc_ai.mjs" 6811 6810 6813 6812 2>&1
  echo "-- AiChat in a browser"
  node "$here/real.mjs" http://localhost:6811/ "$here/svc_ai.real.mjs" 2>&1
  kill $a $o $as $os 2>/dev/null
  wait $a $o $as $os 2>/dev/null
  echo "-- the two logs"
  echo "faults: $(cat "$out/svc_ai-a.log" "$out/svc_ai-o.log" | grep -c '"msg":"fault"')"
  echo "lines that hold a key: $(cat "$out/svc_ai-a.log" "$out/svc_ai-o.log" | grep -c 'standin-0123')"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_ai-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# AI, more of it (extensions/ai): one build of tests/svc_ai2/app.mote at a stand-in of OpenAI's
# Responses API (6950, the app on 6951) and at a stand-in Gemini (6952, the app on 6953): typed
# tools, answers in a shape, retries, embeddings into the vector store, and server-sent events out
# of a route. Then a program's own replies under `mote test`.
real_svc_ai2() {
  svc_build ai2 ai
  out="$here/out"
  node "$here/svc_standin.mjs" responses 6950 >/dev/null 2>&1 &
  r=$!
  node "$here/svc_standin.mjs" gemini 6952 >/dev/null 2>&1 &
  g=$!
  rm -rf "$out/svc_ai2-data-r" "$out/svc_ai2-data-g"
  (cd "$out/svc_ai2" && exec env AI_PROVIDER=responses AI_EMBED=openai AI_MODEL=standin-model AI_API=http://localhost:6950/v1 AI_KEY=sk-standin-0123456789 \
    MOTE_DATA="$out/svc_ai2-data-r" bun server/main.js --port 6951 >"$out/svc_ai2-r.log" 2>&1) &
  rs=$!
  (cd "$out/svc_ai2" && exec env AI_PROVIDER=gemini AI_API=http://localhost:6952 AI_KEY=g-standin-0123456789 \
    MOTE_DATA="$out/svc_ai2-data-g" bun server/main.js --port 6953 >"$out/svc_ai2-g.log" 2>&1) &
  gs=$!
  ready "$rs" 6951; ready "$gs" 6953
  node "$here/svc_ai2.mjs" 6951 6950 6953 6952 2>&1
  kill $r $g $rs $gs 2>/dev/null
  wait $r $g $rs $gs 2>/dev/null
  echo "-- the two logs"
  echo "faults: $(cat "$out/svc_ai2-r.log" "$out/svc_ai2-g.log" | grep -c '"msg":"fault"')"
  echo "lines that hold a key: $(cat "$out/svc_ai2-r.log" "$out/svc_ai2-g.log" | grep -c 'standin-0123')"
  echo "-- mote test unit.mote (a program's own replies)"
  "$mote" test "$out/svc_ai2-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Twilio, alert, Sentry and captcha (extensions/twilio, alert, sentry, captcha): one stand-in
# of the four on 6814, the shop on 6815. Then the extensions' own tests.
real_svc_more() {
  svc_build more twilio alert sentry captcha
  out="$here/out"
  node "$here/svc_standin.mjs" more 6814 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_more" && exec env TWILIO_API=http://localhost:6814 TWILIO_VERIFY_API=http://localhost:6814 TWILIO_SID=ACstandin TWILIO_TOKEN=twilio-token-0123456789 \
    TWILIO_FROM=+15550001111 TWILIO_VERIFY=VAstandin TWILIO_STATUS=http://localhost:6815/twilio/status \
    ALERT_SLACK=http://localhost:6814/services/T0/B0/standin ALERT_DISCORD=http://localhost:6814/api/webhooks/1/standin ALERT_NAME=Shop ALERT_FAULTS=on \
    SENTRY_DSN=http://standinkey@localhost:6814/42 SENTRY_RELEASE=shop@1.0.0 \
    CAPTCHA_SECRET=turnstile-secret-standin CAPTCHA_API=http://localhost:6814/turnstile/v0/siteverify CAPTCHA_HOSTNAME=shop.test \
    MOTE_DATA="$out/svc_more-data" bun server/main.js --port 6815 >"$out/svc_more.log" 2>&1) &
  shop=$!
  listening "$standin" 6814; ready "$shop" 6815
  node "$here/svc_more.mjs" 6815 6814 2>&1
  kill $standin $shop 2>/dev/null
  wait $standin $shop 2>/dev/null
  echo "-- the shop's log"
  echo "lines that hold the token or a secret: $(grep -c 'twilio-token-0123\|turnstile-secret' "$out/svc_more.log")"
  echo "-- mote test unit.mote (the extensions' tests)"
  "$mote" test "$out/svc_more-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Postgres (extensions/postgres): a stand-in server (tests/pg_standin.mjs) with TLS on 6871 and
# one without on 6872, the program on 6873. The ways in, what goes on the wire, the stand-in made
# to misbehave, the pool; then the extension's own tests (SCRAM by RFC 7677's and 5802's vectors).
real_svc_postgres() {
  svc_build postgres postgres
  out="$here/out"
  node "$here/pg_standin.mjs" 6871 "$out/svc_postgres-standin.log" >/dev/null 2>&1 &
  a=$!
  node "$here/pg_standin.mjs" 6872 "$out/svc_postgres-plain.log" notls >/dev/null 2>&1 &
  b=$!
  (cd "$out/svc_postgres" && exec env PG_URL="postgres://mote_scram:pencil@127.0.0.1:6871/shop?sslmode=require" PG_CA="$(cat "$here/fixtures/tls/cert.pem")" \
    MOTE_DATA="$out/svc_postgres-data" bun server/main.js --port 6873 >"$out/svc_postgres.log" 2>&1) &
  app=$!
  listening "$a" 6871; listening "$b" 6872; ready "$app" 6873
  node "$here/svc_postgres.mjs" 6873 6871 6872 "$out/svc_postgres-standin.log" 2>&1
  kill $a $b $app 2>/dev/null
  wait $a $b $app 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_postgres.log")"
  echo "lines that hold a password: $(grep -c 'pencil\|secret@\|:plain@' "$out/svc_postgres.log")"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_postgres-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# The checks of tests/svc_postgres/app.mote that mean the same at any Postgres (types, parameters,
# rows, refusals, transactions, savepoints, COPY, LISTEN/NOTIFY, a cancel), inside a schema the run
# makes and drops. Against the stand-in (6874, the program on 6875) unless MOTE_PG_URL names a real
# server: `MOTE_PG_URL='postgres://user:password@host:5432/db?sslmode=require' tests/all.sh real_pg_live`
# must print the same.
real_pg_live() {
  svc_build postgres postgres
  out="$here/out"
  url="${MOTE_PG_URL:-}"
  s=""
  if [ -z "$url" ]; then
    node "$here/pg_standin.mjs" 6874 "$out/pg_live-standin.log" >/dev/null 2>&1 &
    s=$!
    url="postgres://mote_scram:pencil@127.0.0.1:6874/shop?sslmode=require"
  fi
  (cd "$out/svc_postgres" && exec env PG_URL="$url" MOTE_DATA="$out/pg_live-data" bun server/main.js --port 6875 >"$out/pg_live.log" 2>&1) &
  app=$!
  ready "$app" 6875
  curl -s -X POST http://localhost:6875/t/portable | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>{for(const l of JSON.parse(t))console.log(l)})'
  kill $app $s 2>/dev/null
  wait $app $s 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/pg_live.log")"
}

# The same checks as real_pg_live, at a real Postgres of the run's own (tests/pg_cluster.sh,
# PG_BIN; ports 8100, the program on 8102): signed in by SCRAM-SHA-256, over TLS checked
# against the server's certificate (verify-full), over TLS checking nothing (require), and
# without TLS. Then what only a real server shows (tests/svc_postgres/app.mote `/t/real`).
real_pg_real() {
  . "$here/pg_cluster.sh"
  svc_build postgres postgres
  out="$here/out"
  taken 8100 && return
  taken 8102 && return
  trap 'pg_down "$out/pg-real"' EXIT
  pg_up "$out/pg-real" 8100 scram || return
  for how in "verify-full&hostaddr=127.0.0.1" "require" "disable"; do
    host=127.0.0.1
    case $how in verify-full*) host=secure.test ;; esac
    echo "-- sslmode=$how"
    (cd "$out/svc_postgres" && exec env PG_URL="postgres://mote:pencil@$host:8100/postgres?sslmode=$how" PG_CA="$(cat "$here/fixtures/tls/cert.pem")" \
      MOTE_DATA="$out/pg_real-data" bun server/main.js --port 8102 >"$out/pg_real.log" 2>&1) &
    app=$!
    ready "$app" 8102
    curl -s -X POST http://localhost:8102/t/portable | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>{for(const l of JSON.parse(t))console.log(l)})'
    if [ "$how" = require ]; then
      echo "-- what only a real server shows"
      curl -s -X POST http://localhost:8102/t/real | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>{for(const l of JSON.parse(t))console.log(l)})'
      node "$here/pg_real.mjs" 8102 "postgres://mote:pencil@127.0.0.1:8100/postgres?sslmode=require" before
      echo "-- the server restarts under the program"
      "$PG_BIN/pg_ctl" -D "$out/pg-real/data" -m fast -w restart -o "-p 8100 -k $out/pg-real" >/dev/null 2>&1
      node "$here/pg_real.mjs" 8102 "postgres://mote:pencil@127.0.0.1:8100/postgres?sslmode=require" after
    fi
    kill $app 2>/dev/null
    wait $app 2>/dev/null
    echo "faults: $(grep -c '"msg":"fault"' "$out/pg_real.log")"
    echo "lines that hold the password: $(grep -c 'pencil' "$out/pg_real.log")"
  done
  pg_down "$out/pg-real"
}

# Models kept in Postgres (MOTE_SQL=postgres://…): tests/pg_models/app.mote, three back ends of it at
# one database of a Postgres the run starts (tests/pg_cluster.sh; 8105), A on 8106 and B on 8107
# started at the same moment on an empty database, C on 8108 told a transaction pooler stands before
# it. What the schema and a `migrate` block were made by; a page that follows another back end's
# writes; create-once races; `atomic` over three back ends; a turn that waits for another's; a LISTEN
# connection cut; the server restarted under them; then every statement C sent, held against what a
# transaction pooler forbids
# (tests/pg_models.real.mjs).
real_pg_models() {
  . "$here/pg_cluster.sh"
  out="$here/out"
  for p in 8105 8106 8107 8108; do taken $p && return; done
  rm -rf "$out/pg_models" "$out/pg_models-"* "$out/pg-models"
  "$mote" build "$here/pg_models/app.mote" --out "$out/pg_models" >/dev/null || echo "the build failed"
  trap 'pg_down "$out/pg-models"' EXIT
  PG_CONF="log_statement = 'all'
log_line_prefix = '%a|'" pg_up "$out/pg-models" 8105 || return
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8105 -U mote -d postgres -c "create database tally"
  url="postgres://mote@127.0.0.1:8105/tally?sslmode=disable"
  for one in a:8106 b:8107; do
    (cd "$out/pg_models" && MOTE_AUTH_LIMIT=4 TALLY_NAME=${one%%:*} MOTE_SQL="$url&application_name=mote-${one%%:*}&wait=500" MOTE_DATA="$out/pg_models-${one%%:*}" exec bun server/main.js --port ${one#*:} >"$out/pg_models-${one%%:*}.log" 2>&1) &
  done
  ready "" 8106; ready "" 8107
  echo "-- two back ends started at once on an empty database"
  "$PG_BIN/psql" -h 127.0.0.1 -p 8105 -U mote -d tally -tAc "select 'schema ' || version || ' of ' || app || ', made once' from mote_schema"
  echo "the migrate block, run by: $("$PG_BIN/psql" -h 127.0.0.1 -p 8105 -U mote -d tally -tAc "select count(*) from mote_migrated") back end; its rows: $("$PG_BIN/psql" -h 127.0.0.1 -p 8105 -U mote -d tally -tAc "select count(*) from \"Tick\" where label = 'seeded'")"
  echo "tables: $("$PG_BIN/psql" -h 127.0.0.1 -p 8105 -U mote -d tally -tAc "select string_agg(tablename, ' ' order by tablename) from pg_tables where schemaname = 'public'")"
  (cd "$out/pg_models" && MOTE_AUTH_LIMIT=4 TALLY_NAME=c MOTE_SQL="$url&application_name=mote-c&pooler=transaction&poll=100" MOTE_DATA="$out/pg_models-c" exec bun server/main.js --port 8108 >"$out/pg_models-c.log" 2>&1) &
  ready "" 8108
  PG_CTL="$PG_BIN/pg_ctl" PG_DIR="$out/pg-models" PG_PSQL="$PG_BIN/psql -h 127.0.0.1 -p 8105 -U mote -d tally" node "$here/real.mjs" http://localhost:8106/ "$here/pg_models.real.mjs"
  kill $(jobs -p) 2>/dev/null
  wait 2>/dev/null
  echo "-- what C sent, behind its pooler"
  grep '^mote-c|' "$out/pg-models/pg.log" > "$out/pg_models-c.sql"
  echo "statements: over 100: $([ "$(grep -c 'statement:\|execute' "$out/pg_models-c.sql")" -gt 100 ] && echo true)"
  echo "kept by name (execute m…): $(grep -c 'execute m[0-9]' "$out/pg_models-c.sql")"
  echo "LISTEN: $(grep -ci 'LISTEN' "$out/pg_models-c.sql")"
  echo "SET outside a transaction (not SET LOCAL): $(grep -i 'statement: .*\bSET ' "$out/pg_models-c.sql" | grep -vci 'SET LOCAL')"
  echo "a lock of the session (pg_advisory_lock, not _xact_): $(grep -ci 'pg_advisory_lock(\|pg_try_advisory_lock(\|pg_advisory_unlock' "$out/pg_models-c.sql")"
  echo "a temporary table: $(grep -ci 'TEMP' "$out/pg_models-c.sql")"
  echo "-- told a pooler stands before the database, and to hear the others by LISTEN alone"
  (cd "$out/pg_models" && MOTE_SQL="$url&pooler=transaction&poll=0" MOTE_DATA="$out/pg_models-d" bun server/main.js --port 8108 2>&1 | grep 'mote:')
  echo "-- and A, which reaches the database directly"
  echo "kept statements by name: $([ "$(grep -c '^mote-a|.*execute m[0-9]' "$out/pg-models/pg.log")" -gt 10 ] && echo true); LISTENed: $(grep -c '^mote-a|.*LISTEN' "$out/pg-models/pg.log") times"
  echo "what the back ends logged: $(cat "$out"/pg_models-[abc].log | grep -E '"level":"(warn|error)"' | grep -v '"msg":"listen"\|"msg":"sign-in failed"\|"msg":"auth limited"' | grep -c .) warnings or faults but of LISTEN and of the wrong passwords; A's LISTEN lost: $(grep -c 'administrator command: made again' "$out/pg_models-a.log") times; faults: $(cat "$out"/pg_models-[abc].log | grep -c '"msg":"fault"')"
  pg_down "$out/pg-models"
}

# Calls across back ends (tests/pg_rooms): three back ends of one program at one Postgres
# database of the run's own (8320), A on 8321, B on 8322, C on 8323; three browsers on different
# back ends in one call that each proves (real WebRTC, as real_rtc); `emit` and `notify` reaching
# pages and devices from another back end; an offer too long for NOTIFY; one id asked for twice
# at once on one line (each join waits with notes of its own: no fault); rings to a line on
# another back end, to a device, to nobody; then B killed mid-call (tests/pg_rooms.real.mjs:
# 8324 a push service, 8325 the one address, a TCP proxy that is pointed at A once B is gone).
real_pg_rooms() {
  . "$here/pg_cluster.sh"
  out="$here/out"
  for p in 8320 8321 8322 8323 8324 8325; do taken $p && return; done
  rm -rf "$out/pg_rooms" "$out/pg_rooms-"* "$out/pg-rooms"
  "$mote" build "$here/pg_rooms/app.mote" --out "$out/pg_rooms" >/dev/null || { echo "the build failed"; return; }
  trap 'pg_down "$out/pg-rooms"' EXIT
  pg_up "$out/pg-rooms" 8320 || return
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8320 -U mote -d postgres -c "create database rooms"
  url="postgres://mote@127.0.0.1:8320/rooms?sslmode=disable"
  for one in a:8321 b:8322 c:8323; do
    (cd "$out/pg_rooms" && ROOMS_NAME=${one%%:*} MOTE_SQL="$url&application_name=mote-${one%%:*}" MOTE_DATA="$out/pg_rooms-${one%%:*}" \
      MOTE_CALL_BEAT=1 MOTE_CALL_MAX=4 MOTE_RING_TIME=6 MOTE_PUSH_ALLOW=::1 exec bun server/main.js --port ${one#*:} >"$out/pg_rooms-${one%%:*}.log" 2>&1) &
    eval "pid_${one%%:*}=\$!"
  done
  ready "$pid_a" 8321; ready "$pid_b" 8322; ready "$pid_c" 8323
  GPU=1 ROOMS_B_PID=$pid_b PG_PSQL_BIN="$PG_BIN/psql" PG_PSQL_ARGS="-h 127.0.0.1 -p 8320 -U mote -d rooms" \
    CHROME_FLAGS="--use-fake-device-for-media-stream --use-fake-ui-for-media-stream --autoplay-policy=no-user-gesture-required --disable-features=WebRtcHideLocalIpsWithMdns" \
    node "$here/real.mjs" http://localhost:8321/ "$here/pg_rooms.real.mjs"
  kill $pid_a $pid_c 2>/dev/null
  wait $pid_a $pid_b $pid_c 2>/dev/null
  echo "what the back ends logged: $(cat "$out"/pg_rooms-[abc].log | grep -E '"level":"(warn|error)"' | grep -c .) warnings or faults; faults: $(cat "$out"/pg_rooms-[abc].log | grep -c '"msg":"fault"')"
  pg_down "$out/pg-rooms"
  rm -rf "$out/pg_rooms" "$out/pg_rooms-"[abc] "$out/pg-rooms"
}

# Moving an app's data from SQLite to Postgres (`mote migrate --to postgres`, runtime/server/move.mote):
# tests/pg_move/app.mote on SQLite (8481), given data of every kind (tests/pg_move.real.mjs seed and
# jobs); the move refused while it runs, at another program's database, with no MOTE_SQL, at a
# folder with no data; a dry run; then moved into a Postgres of the run's own (8480), the same build
# started there on an empty data folder (8482) and asked the same (check: the calls, the page, the
# rows value by value, the old passwords, the second factor, an API key and a token, devices,
# inbox, jobs), a job queued on SQLite run there; a second move refused, --replace; then 200000
# rows more, a move killed part way, a back end refused on the half-moved database, the move run
# again and going on from where it stopped.
real_pg_move() {
  . "$here/pg_cluster.sh"
  out="$here/out"
  for p in 8480 8481 8482 8483 8484 8485; do taken $p && return; done
  rm -rf "$out/pg_move" "$out/pg_move-"* "$out/pg-move"
  mkdir -p "$out/pg_move-src"
  cp "$here/pg_move/app.mote" "$out/pg_move-src/"
  "$mote" build "$out/pg_move-src/app.mote" --out "$out/pg_move" >/dev/null || { echo "the build failed"; return; }
  trap 'pg_down "$out/pg-move"' EXIT
  pg_up "$out/pg-move" 8480 || return
  psql="$PG_BIN/psql -q -h 127.0.0.1 -p 8480 -U mote"
  for d in moved other big; do $psql -d postgres -c "create database $d"; done
  url="postgres://mote@127.0.0.1:8480"
  data="$out/pg_move-data"
  # (What changes from run to run is said once: the sums of rows made with ids of their own, the folders, the moment.)
  move() { "$mote" migrate "$out/pg_move-src/app.mote" --to postgres "$@" 2>&1 | grep -v '^mote: [0-9]* rows in' | sed -E "s|$out|<out>|g; s/same \([0-9a-f]{12}\)/same/; s/ \([0-9]{4}-[0-9T:.-]+Z\)/ (…)/"; }
  # (The object store the stored files go to: the stand-in, asking what Cloudflare R2 asks of parts.)
  S3_LIKE_R2=1 node "$here/svc_standin.mjs" s3 8483 >/dev/null 2>&1 &
  standin=$!
  trap 'kill $standin 2>/dev/null; pg_down "$out/pg-move"' EXIT
  listening $standin 8483
  store="MOTE_FILES=s3://shop/moved/files?endpoint=http://localhost:8483 MOTE_FILES_KEY_ID=standin-key-id MOTE_FILES_SECRET=standin-secret-0123456789"
  echo "-- on SQLite"
  (cd "$out/pg_move" && MOTE_PUSH_ALLOW=::1 MOTE_DATA="$data" exec bun server/main.js --port 8481 >"$out/pg_move-sqlite.log" 2>&1) &
  pid=$!
  ready $pid 8481 || { echo "the back end did not start on SQLite"; return; }
  node "$here/pg_move.real.mjs" seed 8481 "$out/pg_move-kept.json"
  node "$here/real.mjs" http://localhost:8481/ "$here/pg_move.page.mjs"
  echo "-- moved while the back end runs"
  MOTE_SQL="$url/moved?sslmode=disable" move --data "$data"
  node "$here/pg_move.real.mjs" jobs 8481 "$out/pg_move-kept.json"
  kill $pid; wait $pid 2>/dev/null
  echo "-- a dry run"
  MOTE_SQL="$url/moved?sslmode=disable" move --data "$data" --dry-run
  echo "-- at a database that keeps another program's models"
  $psql -d other -c "create table mote_schema (id bigint primary key, version bigint, at bigint, reads bigint, app text); insert into mote_schema values (1, 1, 0, 1, 'Other')"
  MOTE_SQL="$url/other?sslmode=disable" move --data "$data"
  echo "-- with no MOTE_SQL, and at a folder with no data"
  (unset MOTE_SQL; move --data "$data")
  MOTE_SQL="$url/moved?sslmode=disable" move --data "$out/pg_move-src"
  echo "-- moved, the stored files into the object store"
  printf 'nobody' > "$data/files/0123456789abcdef0123456789abcdef"
  (export $store; MOTE_SQL="$url/moved?sslmode=disable" move --data "$data")
  echo "the object store holds: $(curl -s http://localhost:8483/_s3/keys | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>{const k=JSON.parse(t).keys??JSON.parse(t);console.log((Array.isArray(k)?k:[]).map(o=>o.key.replace(/[0-9a-f]{32}/,"<id>")+" "+o.size+" "+o.type).sort().join(", "))})')"
  echo "-- the same build, on Postgres, its data folder empty"
  (cd "$out/pg_move" && export $store && MOTE_JOBS=0 MOTE_PUSH_ALLOW=::1 MOTE_SQL="$url/moved?sslmode=disable" MOTE_DATA="$out/pg_move-pg" exec bun server/main.js --port 8482 >"$out/pg_move-pg.log" 2>&1) &
  pid=$!
  ready $pid 8482 || { echo "the back end did not start on Postgres"; return; }
  node "$here/pg_move.real.mjs" check 8482 "$out/pg_move-kept.json"
  node "$here/real.mjs" http://localhost:8482/ "$here/pg_move.page.mjs"
  kill $pid; wait $pid 2>/dev/null
  echo "-- again, with jobs run"
  (cd "$out/pg_move" && export $store && MOTE_SQL="$url/moved?sslmode=disable" MOTE_DATA="$out/pg_move-pg" exec bun server/main.js --port 8482 >>"$out/pg_move-pg.log" 2>&1) &
  pid=$!
  ready $pid 8482 || { echo "the back end did not start on Postgres again"; return; }
  node "$here/pg_move.real.mjs" ran 8482 "$out/pg_move-kept.json"
  kill $pid; wait $pid 2>/dev/null
  echo "faults in the back ends' logs: $(cat "$out/pg_move-sqlite.log" "$out/pg_move-pg.log" | grep -c '"msg":"fault"')"
  echo "-- moved a second time"
  MOTE_SQL="$url/moved?sslmode=disable" move --data "$data"
  echo "-- --replace"
  (export $store; MOTE_SQL="$url/moved?sslmode=disable" move --data "$data" --replace) | grep -v '^  [^f]\|^not \|^left '
  echo "-- 200000 rows more, a move stopped part way"
  cp -R "$data" "$out/pg_move-big"
  bun "$here/pg_move_rows.mjs" "$out/pg_move-big" 200000
  (MOTE_MOVE_BATCH=2000 MOTE_SQL="$url/big?sslmode=disable" exec "$mote" migrate "$out/pg_move-src/app.mote" --to postgres --data "$out/pg_move-big" >"$out/pg_move-big.log" 2>&1) &
  mpid=$!
  i=0
  until [ "$($psql -d big -tAc "select coalesce(max(rows), 0) > 20000 from mote_move where tbl = 'Item'" 2>/dev/null)" = t ] || [ $i -ge 600 ]; do i=$((i + 1)); sleep 0.05; done
  pkill -9 -P $mpid
  wait $mpid 2>/dev/null
  copied=$($psql -d big -tAc 'select count(*) from "Item"')
  echo "killed with some of Item copied: $([ "$copied" -gt 20000 ] && [ "$copied" -lt 200000 ] && echo yes || echo "no ($copied)")"
  echo "-- a back end started on the database meanwhile"
  (cd "$out/pg_move" && MOTE_SQL="$url/big?sslmode=disable" MOTE_DATA="$out/pg_move-pg2" exec bun server/main.js --port 8482 >"$out/pg_move-pg2.log" 2>&1) &
  pid=$!
  i=0
  while kill -0 $pid 2>/dev/null && [ $i -lt 100 ]; do i=$((i + 1)); sleep 0.1; done
  if kill -0 $pid 2>/dev/null; then echo "it STARTED"; kill $pid; fi
  wait $pid 2>/dev/null
  grep '^mote:' "$out/pg_move-pg2.log"
  echo "-- the move, run again"
  MOTE_MOVE_BATCH=2000 MOTE_SQL="$url/big?sslmode=disable" move --data "$out/pg_move-big" | grep -v '^  \|^not \|^left '
  echo "rows of Item in Postgres: $($psql -d big -tAc 'select count(*) from "Item"'); its next mote_rowid past the last: $($psql -d big -tAc "select nextval(pg_get_serial_sequence('\"Item\"', 'mote_rowid')) > (select max(mote_rowid) from \"Item\")")"
  echo "-- what a dry run says of the stores that stay in the data folder"
  mkdir -p "$out/pg_move-big/files"
  printf 'a stored file' > "$out/pg_move-big/files/0123abcd"
  printf '{}' > "$out/pg_move-big/vapid.json"
  for n in log analytics notes; do bun -e "const {Database} = require('bun:sqlite'); new Database('$out/pg_move-big/$n.sqlite').close()"; done
  MOTE_SQL="$url/big?sslmode=disable" move --data "$out/pg_move-big" --dry-run --replace | sed -n '/^not moved:/,$p'
  echo "-- a log and facts: tests/pg_log on SQLite (8484), moved, then on Postgres (8485)"
  mkdir -p "$out/pg_move-log-src"
  cp "$here/pg_log/app.mote" "$here/pg_log/schema.lock" "$out/pg_move-log-src/"
  "$mote" build "$out/pg_move-log-src/app.mote" --out "$out/pg_move-log" >/dev/null || echo "the build failed"
  $psql -d postgres -c "create database logs"
  (cd "$out/pg_move-log" && PGLOG_NAME=s MOTE_LOG_SEGMENT=50 ANALYTICS_ZONE=Asia/Tokyo MOTE_DATA="$out/pg_move-log-data" exec bun server/main.js --port 8484 >"$out/pg_move-log-s.log" 2>&1) &
  pid=$!
  ready $pid 8484 || { echo "the back end did not start on SQLite"; return; }
  node "$here/pg_move_log.mjs" seed 8484 "$out/pg_move-log-kept.json"
  kill $pid; wait $pid 2>/dev/null
  MOTE_SQL="$url/logs?sslmode=disable" "$mote" migrate "$out/pg_move-log-src/app.mote" --to postgres --data "$out/pg_move-log-data" --dry-run 2>&1 | grep -c '__s0000[0-9][0-9] → mote_log_rows' | sed 's/^/segments the dry run would copy: /'
  MOTE_SQL="$url/logs?sslmode=disable" "$mote" migrate "$out/pg_move-log-src/app.mote" --to postgres --data "$out/pg_move-log-data" 2>&1 | grep -v '^mote: [0-9]* rows in\|^  ' | sed -E "s|$out|<out>|g; s/same \([0-9a-f]{12}\)/same/"
  echo "the log's head, in Postgres: $($psql -d logs -tAc 'select count(*) from mote_log_head') rows"
  (cd "$out/pg_move-log" && PGLOG_NAME=a MOTE_LOG_SEGMENT=50 ANALYTICS_ZONE=Asia/Tokyo MOTE_SQL="$url/logs?sslmode=disable" MOTE_DATA="$out/pg_move-log-pg" exec bun server/main.js --port 8485 >"$out/pg_move-log-a.log" 2>&1) &
  pid=$!
  ready $pid 8485 || { echo "the back end did not start on Postgres"; return; }
  node "$here/pg_move_log.mjs" check 8485 "$out/pg_move-log-kept.json"
  kill $pid; wait $pid 2>/dev/null
  echo "faults: $(cat "$out/pg_move-log-s.log" "$out/pg_move-log-a.log" | grep -c '"msg":"fault"'); a file of the log or the facts in the Postgres back end's folder: $(ls "$out/pg_move-log-pg" 2>/dev/null | grep -c 'log.sqlite\|analytics.sqlite')"
  kill $standin 2>/dev/null; wait $standin 2>/dev/null
  pg_down "$out/pg-move"
  rm -rf "$out/pg_move" "$out/pg_move-"* "$out/pg-move"
}

# The log and the facts in Postgres (MOTE_SQL=postgres://…): tests/pg_log/app.mote, three back ends
# of it at one database of a Postgres the run starts (8440), A on 8441 and B on 8442 started at the
# same moment on an empty database, C on 8443 told a transaction pooler stands before it, and S on
# 8444, the same program on SQLite. 24 writers on the three appending at once while a reader
# follows, the consumer, a rewind, a back end killed after an append, the same questions of the
# same rows asked of SQLite and of Postgres, retention (tests/pg_log.mjs); what C sent, against what
# a pooler forbids; then the playground on Postgres (8445), its analytics panel over the demo shop
# in a browser (tests/pg_log_playground.real.mjs).
real_pg_log() {
  . "$here/pg_cluster.sh"
  out="$here/out"
  for p in 8440 8441 8442 8443 8444 8445; do taken $p && return; done
  rm -rf "$out/pg_log" "$out/pg_log-"* "$out/pg-log"
  "$mote" build "$here/pg_log/app.mote" --out "$out/pg_log" >/dev/null || echo "the build failed"
  trap 'pg_down "$out/pg-log"' EXIT
  PG_CONF="log_statement = 'all'
log_line_prefix = '%a|'" pg_up "$out/pg-log" 8440 || return
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8440 -U mote -d postgres -c "create database events" -c "create database playground"
  url="postgres://mote@127.0.0.1:8440/events?sslmode=disable"
  for one in a:8441 b:8442 c:8443 s:8444; do
    name=${one%%:*}
    sql="$url&application_name=mote-$name"
    [ $name = c ] && sql="$sql&pooler=transaction&poll=100"
    [ $name = s ] && sql=""
    (cd "$out/pg_log" && PGLOG_NAME=$name MOTE_LOG_SEGMENT=100 ANALYTICS_ZONE=Asia/Tokyo MOTE_SQL="$sql" MOTE_DATA="$out/pg_log-$name" exec bun server/main.js --port ${one#*:} >"$out/pg_log-$name.log" 2>&1) &
    eval "pid_$name=\$!"
  done
  ready "$pid_a" 8441; ready "$pid_b" 8442; ready "$pid_c" 8443; ready "$pid_s" 8444
  C_PID=$pid_c PG_PSQL="$PG_BIN/psql -h 127.0.0.1 -p 8440 -U mote -d events" node "$here/pg_log.mjs" http://localhost:8441/ http://localhost:8442/ http://localhost:8443/ http://localhost:8444/ 2>&1
  kill $pid_a $pid_b $pid_c $pid_s 2>/dev/null
  wait $pid_a $pid_b $pid_c $pid_s 2>/dev/null
  echo "-- what C sent, behind its pooler"
  grep '^mote-c|' "$out/pg-log/pg.log" > "$out/pg_log-c.sql"
  echo "appends: over 10: $([ "$(grep -c "mote_log_append" "$out/pg_log-c.sql")" -gt 10 ] && echo true)"
  echo "kept by name (execute m…): $(grep -c 'execute m[0-9]' "$out/pg_log-c.sql")"
  echo "LISTEN: $(grep -ci 'LISTEN' "$out/pg_log-c.sql")"
  echo "SET outside a transaction (not SET LOCAL): $(grep -i 'statement: .*\bSET ' "$out/pg_log-c.sql" | grep -vci 'SET LOCAL')"
  echo "a lock of the session (pg_advisory_lock, not _xact_): $(grep -ci 'pg_advisory_lock(\|pg_try_advisory_lock(\|pg_advisory_unlock' "$out/pg_log-c.sql")"
  echo "a temporary table: $(grep -ci 'TEMP' "$out/pg_log-c.sql")"
  echo "what the back ends logged: $(cat "$out"/pg_log-[abcs].log | grep -E '"level":"(warn|error)"' | grep -c .) warnings or faults; faults: $(cat "$out"/pg_log-[abcs].log | grep -c '"msg":"fault"')"
  echo "-- the playground on Postgres: its analytics panel"
  rm -rf "$out/pg_log-playground"
  "$mote" build "$here/../examples/playground/app.mote" --out "$out/pg_log-playground" >/dev/null || echo "the build failed"
  (cd "$out/pg_log-playground" && PLAYGROUND_ADMINS="ada@playground.test" USAGE_AUTOMATION=count MOTE_PEER_SECRET=pg-test-secret-0123456789abcdef0123456789abcdef MOTE_SQL="postgres://mote@127.0.0.1:8440/playground?sslmode=disable" MOTE_DATA="$out/pg_log-playground-data" exec bun server/main.js --port 8445 >"$out/pg_log-playground.log" 2>&1) &
  pid=$!
  ready "$pid" 8445
  node "$here/real.mjs" http://localhost:8445/backend/analytics "$here/pg_log_playground.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "the demo's events, in Postgres: $("$PG_BIN/psql" -h 127.0.0.1 -p 8440 -U mote -d playground -tAc "select count(*) > 5000 from \"UsageEvents\"" | sed 's/t/over 5000/'); the playground's log: $(grep -c '"msg":"fault"' "$out/pg_log-playground.log") faults; a file of the log or the store in its data folder: $(ls "$out/pg_log-playground-data" 2>/dev/null | grep -c 'log.sqlite\|analytics.sqlite')"
  pg_down "$out/pg-log"
  rm -rf "$out/pg_log-"[abcs] "$out/pg-log" "$out/pg_log-playground" "$out/pg_log-playground-data"
}

# Entries of this file, run again with their models in Postgres: a database of their own in a
# Postgres the run starts (8109), as MOTE_SQL (and MOTE_TEST_SQL, which the entries that start two
# back ends of one program at a shared database give them instead of a folder). Each prints what it
# prints with SQLite (its own tests/expect file), or where it differs. Not here: entries that
# start two programs at one database (refused in Postgres), that read app.sqlite themselves or
# write the models' tables with `sql.run`, that count on a new data folder being a new database,
# or whose rows (FTS5) Postgres cannot keep yet.
real_pg_suite() {
  . "$here/pg_cluster.sh"
  out="$here/out"
  taken 8109 && return
  trap 'pg_down "$out/pg-suite"' EXIT
  rm -rf "$out/pg-suite"
  pg_up "$out/pg-suite" 8109 || return
  for e in real_models_server real_lock real_backend3 real_check_access real_store real_form real_offline_writes real_refused_writes real_live_rules real_rule_reads_rows real_passkey_prf real_totp real_limits real_rtc real_notify real_e2d_analytics; do
    db=$(echo "$e" | tr -d _)
    "$PG_BIN/psql" -q -h 127.0.0.1 -p 8109 -U mote -d postgres -c "create database $db"
    # (Its own run of the entry: no other of this checkout's may be under way. The ports are held already, as this entry's.)
    until take_lock "$here/out/.locks/$e"; do sleep 1; done
    url="postgres://mote@127.0.0.1:8109/$db?sslmode=disable"
    got=$(MOTE_SQL="$url" MOTE_TEST_SQL="$url" $e 2>&1)
    got=$(printf '%s\n' "$got" | sed -E 's/("tomorrow" is read as )[0-9]{4}-[0-9]{2}-[0-9]{2}/\1<the day after today>/; s/\(id [0-9a-f]{24}\)/(id <of the call>)/g')
    rm -rf "$here/out/.locks/$e"
    if [ "$got" = "$(cat "$here/expect/$e.txt")" ]; then
      echo "as with SQLite: $e"
    else
      echo "not as with SQLite: $e"
      printf '%s\n' "$got" | diff "$here/expect/$e.txt" - | grep '^[<>]' | cut -c1-240
    fi
  done
  pg_down "$out/pg-suite"
}

# With the models in Postgres (a cluster of the run's own, 8560; the back end on 8561, on one
# connection, `pool=1`, that keeps its statements by name): a statement sent a whole number and
# then a fraction for one value (tests/pg_rates/app.mote, tests/pg_rates.real.mjs): `limit 60 per
# minute` (one token a second) asked first, then 30 a minute, 7 an hour and 5 a day; a number
# field given 1, then 1.5. Then `sslrootcert` at a cluster that takes TLS with a certificate of
# the run's own (8562; the back end on 8563): `system` (which does not trust it), `system` beside
# a weaker sslmode, a file that holds its authority and one that does not (with verify-full, and
# with require, which a file makes verify-ca), a file that is not there, and MOTE_SQL_CA.
real_pg_rates() {
  . "$here/pg_cluster.sh"
  out="$here/out"
  for p in 8560 8561 8562 8563; do taken $p && return; done
  rm -rf "$out/pg_rates" "$out/pg_rates-"* "$out/pg-rates" "$out/pg-rates-tls"
  "$mote" build "$here/pg_rates/app.mote" --out "$out/pg_rates" >/dev/null || echo "the build failed"
  trap 'pg_down "$out/pg-rates"; pg_down "$out/pg-rates-tls"' EXIT
  PG_CONF="log_statement = 'all'" pg_up "$out/pg-rates" 8560 || return
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8560 -U mote -d postgres -c "create database rates"
  (cd "$out/pg_rates" && MOTE_SQL="postgres://mote@127.0.0.1:8560/rates?sslmode=disable&pool=1" MOTE_DATA="$out/pg_rates-data" exec bun server/main.js --port 8561 >"$out/pg_rates.log" 2>&1) &
  app=$!
  ready "$app" 8561
  bun "$here/pg_rates.real.mjs" 8561 2>&1
  kill $app 2>/dev/null
  wait $app 2>/dev/null
  echo "the limits' statement, parsed by name: $(grep -c 'execute m[0-9]*: INSERT INTO mote_limits' "$out/pg-rates/pg.log" | sed 's/^[1-9][0-9]*$/more than once/'); refused: $(grep -c 'ERROR' "$out/pg-rates/pg.log")"
  echo "faults: $(grep -c '"msg":"fault"' "$out/pg_rates.log")"
  pg_down "$out/pg-rates"
  pg_up "$out/pg-rates-tls" 8562 scram || return
  ca="$here/fixtures/tls/cert.pem"
  at="postgres://mote:pencil@secure.test:8562/postgres?hostaddr=127.0.0.1"
  # (Another authority, not this certificate's: the first of Bun's own.)
  bun -e 'console.log(require("node:tls").rootCertificates[0])' > "$out/pg-rates-other.pem"
  other="$out/pg-rates-other.pem"
  for how in "sslrootcert=system" "sslrootcert=system&sslmode=require" "sslrootcert=$ca&sslmode=verify-full" "sslrootcert=$other&sslmode=verify-full" "sslrootcert=$ca&sslmode=require" "sslrootcert=$other&sslmode=require" "sslrootcert=$out/pg-rates-none.pem" "sslmode=verify-full&MOTE_SQL_CA" "sslrootcert=system&MOTE_SQL_CA"; do
    echo "-- $(echo "$how" | sed "s|$out/|tests/out/|g; s|$here/|tests/|g")"
    given=""
    case $how in *MOTE_SQL_CA) given=$(cat "$ca"); how=${how%&MOTE_SQL_CA} ;; esac
    (cd "$out/pg_rates" && MOTE_SQL_CA="$given" MOTE_SQL="$at&$how" MOTE_DATA="$out/pg_rates-tls-data" exec bun server/main.js --port 8563 >"$out/pg_rates-tls.log" 2>&1) &
    app=$!
    if ready "$app" 8563 2>/dev/null; then
      echo "started; a call: $(curl -s -X POST -H 'content-type: application/json' -d '[]' http://localhost:8563/rpc/total)"
    else
      grep -o 'mote: .*' "$out/pg_rates-tls.log" | sed "s|$here/|tests/|g; s|$out/|tests/out/|g" | head -2
    fi
    kill $app 2>/dev/null
    wait $app 2>/dev/null
    echo "lines that hold the password: $(grep -c 'pencil' "$out/pg_rates-tls.log")"
  done
  pg_down "$out/pg-rates-tls"
}

# Redis (extensions/redis): a stand-in (tests/redis_standin.mjs) over TCP on 6876, TLS on 6877 and
# Upstash's REST API on 6878; the same program three times, at each (6879, 6880, 6881). Then the
# extension's own tests.
real_svc_redis() {
  svc_build redis redis
  out="$here/out"
  node "$here/redis_standin.mjs" 6876 6877 6878 "$out/svc_redis-standin.log" >/dev/null 2>&1 &
  s=$!
  (cd "$out/svc_redis" && exec env REDIS_URL="redis://app:hunter2@127.0.0.1:6876/0?pool=2" MOTE_DATA="$out/svc_redis-data1" bun server/main.js --port 6879 >"$out/svc_redis-1.log" 2>&1) &
  a=$!
  (cd "$out/svc_redis" && exec env REDIS_URL="rediss://app:hunter2@secure.test:6877/0?addr=127.0.0.1" REDIS_CA="$(cat "$here/fixtures/tls/cert.pem")" MOTE_DATA="$out/svc_redis-data2" bun server/main.js --port 6880 >"$out/svc_redis-2.log" 2>&1) &
  b=$!
  (cd "$out/svc_redis" && exec env REDIS_URL="http://:upstash-token@127.0.0.1:6878" MOTE_DATA="$out/svc_redis-data3" bun server/main.js --port 6881 >"$out/svc_redis-3.log" 2>&1) &
  c=$!
  listening "$s" 6876; ready "$a" 6879; ready "$b" 6880; ready "$c" 6881
  node "$here/svc_redis.mjs" 6879 6880 6881 "$out/svc_redis-standin.log" 2>&1
  kill $s $a $b $c 2>/dev/null
  wait $s $a $b $c 2>/dev/null
  echo "-- the programs' logs"
  echo "faults: $(cat "$out"/svc_redis-[123].log | grep -c '"msg":"fault"')"
  echo "lines that hold the password or the token: $(cat "$out"/svc_redis-[123].log | grep -c 'hunter2\|upstash-token')"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_redis-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# The calls of tests/svc_redis/app.mote that mean the same at any Redis 6 or later, every key
# under a prefix of the run's own (mote_test_<random>), taken away after. Against the stand-in
# (6882, the program on 6883) unless MOTE_REDIS_URL names a real server:
# `MOTE_REDIS_URL='rediss://default:password@host:6379' tests/all.sh real_redis_live` must print the same.
real_redis_live() {
  svc_build redis redis
  out="$here/out"
  url="${MOTE_REDIS_URL:-}"
  s=""
  if [ -z "$url" ]; then
    node "$here/redis_standin.mjs" 6882 6884 6885 "$out/redis_live-standin.log" >/dev/null 2>&1 &
    s=$!
    url="redis://app:hunter2@127.0.0.1:6882/0"
  fi
  (cd "$out/svc_redis" && exec env REDIS_URL="$url" MOTE_DATA="$out/redis_live-data" bun server/main.js --port 6883 >"$out/redis_live.log" 2>&1) &
  app=$!
  ready "$app" 6883
  prefix="mote_test_$(od -An -N4 -tx1 /dev/urandom | tr -d ' \n')"
  for path in common sub wait; do
    curl -s -X POST http://localhost:6883/t/$path -d "{\"prefix\":\"$prefix\"}" | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>{for(const l of JSON.parse(t))console.log(l)})'
  done
  echo "keys taken away: $(curl -s -X POST http://localhost:6883/t/clean -d "{\"prefix\":\"$prefix\"}" | tr -d '\n' | sed 's/[0-9][0-9]*/some/')"
  kill $app $s 2>/dev/null
  wait $app $s 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/redis_live.log")"
}

# The back end's own connections (tcp.open, tcp.take, ws.open; runtime/server/socket.mote):
# tests/sockets_standin.mjs on 6886 (plain) and 6887 (TLS), tests/ws_standin.mjs on 6888, the
# program on 6889. Then that a connection still open is closed when the back end stops, and
# the crypto calls' own tests (tests/sockets/crypto.mote).
real_sockets() {
  out="$here/out"
  rm -rf "$out/sockets" "$out/sockets-data"
  "$mote" build "$here/sockets/app.mote" --out "$out/sockets" >/dev/null || echo "the build failed"
  node "$here/sockets_standin.mjs" 6886 6887 "$out/sockets-standin.log" >/dev/null 2>&1 &
  s=$!
  bun "$here/ws_standin.mjs" 6888 >/dev/null 2>&1 &
  w=$!
  nobody=$(node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})')
  pin=$(node -e 'console.log(new (require("crypto").X509Certificate)(require("fs").readFileSync(process.argv[1])).fingerprint256)' "$here/fixtures/tls/cert.pem")
  (cd "$out/sockets" && exec env PLAIN_PORT=6886 TLS_PORT=6887 WS_PORT=6888 NOBODY_PORT="$nobody" PIN="$pin" CA="$(cat "$here/fixtures/tls/cert.pem")" CLIENT_KEY="$(cat "$here/fixtures/tls/key.pem")" \
    MOTE_DATA="$out/sockets-data" bun server/main.js --port 6889 >"$out/sockets.log" 2>&1) &
  app=$!
  ready "$app" 6889
  # (Bun 1.2's WebSocket client never says the protocol the server chose: its `protocol` is "".)
  curl -s -X POST http://localhost:6889/t/run | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>{for(const l of JSON.parse(t))console.log(l)})' \
    | bun12_as_14 's/^\(opened: hi k1 graphql-ws, state open, protocol \)$/\1graphql-ws/'
  echo "-- a connection held when the back end stops"
  curl -s -X POST http://localhost:6889/t/hold >/dev/null
  sleep 0.3
  before=$(grep -c '"ended":"by the client"' "$out/sockets-standin.log")
  kill $app 2>/dev/null
  wait $app 2>/dev/null
  sleep 0.3
  after=$(grep -c '"ended":"by the client"' "$out/sockets-standin.log")
  echo "  the other side was told the end as the back end stopped: $([ "$after" -gt "$before" ] && echo yes || echo no)"
  kill $s $w 2>/dev/null
  wait $s $w 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/sockets.log")"
  echo "-- mote test crypto.mote"
  "$mote" test "$here/sockets/crypto.mote" 2>&1
  echo "  (exit $?)"
}

# Connections the back end accepts (`server listen`, runtime/server/socket.mote, part LSN): a
# program with no page (tests/listen/app.mote) listening on 8120 (lines, STARTTLS), 8121 (TLS
# from the first byte), 8122 (a limit), its HTTP on 8123; a program that is its client in Mote
# (tests/listen/client.mote) on 8124; the driver's relay on 8125. The certificates are made here, with openssl, and let go
# after; tests/listen.drive.mjs is every client, and stops the back end at its end.
real_listen() {
  out="$here/out"
  rm -rf "$out/listen" "$out/listen-client" "$out/listen-tls"
  for p in 8120 8121 8122 8123 8124 8125; do taken $p && return; done
  "$mote" build "$here/listen/app.mote" --out "$out/listen" >/dev/null || echo "the build failed"
  "$mote" build "$here/listen/client.mote" --out "$out/listen-client" >/dev/null || echo "the client's build failed"
  mkdir -p "$out/listen-tls"
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout "$out/listen-tls/key.pem" \
    -out "$out/listen-tls/cert.pem" -days 1 -subj "/CN=one.test" -addext "subjectAltName=DNS:one.test" >/dev/null 2>&1 || echo "openssl made no certificate"
  cp "$out/listen-tls/cert.pem" "$out/listen-tls/ca.pem"
  (cd "$out/listen" && exec env LINES_PORT=8120 SECURE_PORT=8121 COUNTED_PORT=8122 CERT_FILE="$out/listen-tls/cert.pem" KEY_FILE="$out/listen-tls/key.pem" \
    MOTE_DATA="$out/listen-data" bun server/main.js --port 8123 >"$out/listen.log" 2>&1) &
  app=$!
  (cd "$out/listen-client" && exec env LINES_PORT=8120 CA="$(cat "$out/listen-tls/ca.pem")" MOTE_DATA="$out/listen-client-data" bun server/main.js --port 8124 >"$out/listen-client.log" 2>&1) &
  client=$!
  # (Listening is said in the log once each listener is open.)
  for _ in $(seq 1 50); do [ "$(grep -c '"msg":"listening"' "$out/listen.log" 2>/dev/null)" -ge 4 ] && break; sleep 0.1; done
  grep '"msg":"listening","block"' "$out/listen.log" | sed -E 's/.*"block":"([^"]*)".*"address":"([^"]*)".*"tls":([a-z]*).*/listening: \1 at \2, tls \3/'
  MOTE_SERVER_PID=$app node "$here/listen.drive.mjs" 8120 8121 8122 "$out/listen-tls" http://localhost:8124 2>&1 | cut -c1-300
  # (Stopped by the driver; by this, if the driver did not get that far.)
  kill -0 $app 2>/dev/null && { echo "the driver did not stop the back end"; kill $app; }
  wait $app 2>/dev/null
  echo "the back end's exit status: $?"
  kill $client 2>/dev/null
  wait $client 2>/dev/null
  echo "certificate read again: $(grep -c '"msg":"certificate read again"' "$out/listen.log"), not taken: $(grep -c '"msg":"certificate not taken' "$out/listen.log")"
  echo "the key's text in the log: $(grep -c 'PRIVATE KEY' "$out/listen.log")"
  echo "faults: $(grep -c '"msg":"fault"' "$out/listen.log") and $(grep -c '"msg":"fault"' "$out/listen-client.log")"
  grep '"msg":"fault"' "$out/listen.log" "$out/listen-client.log" | cut -c1-300
  rm -rf "$out/listen-tls" "$out/listen-data" "$out/listen-client-data"
}

# Mail by SMTP (extensions/mail/smtp.mote): a stand-in server (tests/smtp_standin.mjs) with STARTTLS
# on 6886, implicit TLS on 6887, none on 6888; one program for each (6889, 6885, 6884).
real_svc_smtp() {
  svc_build smtp mail
  out="$here/out"
  node "$here/smtp_standin.mjs" 6886 6887 6888 "$out/svc_smtp-standin.log" >/dev/null 2>&1 &
  s=$!
  ca="$(cat "$here/fixtures/tls/cert.pem")"
  (cd "$out/svc_smtp" && exec env MAIL_PROVIDER=smtp MAIL_SMTP="smtp://shop@secure.test:6886?addr=127.0.0.1" MAIL_SMTP_CA="$ca" MAIL_KEY=smtp-pass MOTE_DATA="$out/svc_smtp-data1" bun server/main.js --port 6889 >"$out/svc_smtp-1.log" 2>&1) &
  a=$!
  (cd "$out/svc_smtp" && exec env MAIL_PROVIDER=smtp MAIL_SMTP="smtps://shop@secure.test:6887?addr=127.0.0.1" MAIL_SMTP_CA="$ca" MAIL_KEY=wrong-pass MOTE_DATA="$out/svc_smtp-data2" bun server/main.js --port 6885 >"$out/svc_smtp-2.log" 2>&1) &
  b=$!
  (cd "$out/svc_smtp" && exec env MAIL_PROVIDER=smtp MAIL_SMTP="smtp://shop@secure.test:6888?addr=127.0.0.1" MAIL_SMTP_CA="$ca" MAIL_KEY=smtp-pass MOTE_DATA="$out/svc_smtp-data3" bun server/main.js --port 6884 >"$out/svc_smtp-3.log" 2>&1) &
  c=$!
  ready "$a" 6889; ready "$b" 6885; ready "$c" 6884
  node "$here/svc_smtp.mjs" 6889 6885 6884 "$out/svc_smtp-standin.log" 2>&1
  kill $s $a $b $c 2>/dev/null
  wait $s $a $b $c 2>/dev/null
  echo "faults: $(cat "$out"/svc_smtp-[123].log | grep -c '"msg":"fault"')"
  echo "lines that hold a password: $(cat "$out"/svc_smtp-[123].log | grep -c 'smtp-pass\|wrong-pass')"
}

# Slack and Discord (extensions/slack, extensions/discord): one stand-in of both on 6956, the
# program on 6957. The run posts to its routes as Slack and Discord would, signed (Discord with
# RFC 8032's first test key, whose public half is DISCORD_PUBLIC_KEY). Then the extensions' own tests.
real_svc_chat() {
  svc_build chat slack discord
  out="$here/out"
  node "$here/svc_standin.mjs" chat 6956 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_chat" && exec env SLACK_API=http://localhost:6956/slack/api SLACK_BOT_TOKEN=xoxb-standin-0123456789 SLACK_SIGNING_SECRET=slack-signing-standin-0123 \
    DISCORD_API=http://localhost:6956/discord/api/v10 DISCORD_BOT_TOKEN=discord-standin-0123456789 DISCORD_APP_ID=4242 \
    DISCORD_PUBLIC_KEY=d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a \
    MOTE_DATA="$out/svc_chat-data" bun server/main.js --port 6957 >"$out/svc_chat.log" 2>&1) &
  desk=$!
  listening "$standin" 6956; ready "$desk" 6957
  node "$here/svc_chat.mjs" 6957 6956 slack-signing-standin-0123 2>&1
  kill $standin $desk 2>/dev/null
  wait $standin $desk 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_chat.log")"
  echo "lines that hold a token or the signing secret: $(grep -c 'standin-0123' "$out/svc_chat.log")"
  echo "-- mote test unit.mote (the extensions' tests)"
  "$mote" test "$out/svc_chat-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Routes that answer as they go (runtime/server/serve.mote, part RTE): events with ids and
# Last-Event-ID, a client that leaves, a body in pieces, a net.stream passed on, files with
# Range, failures once begun. The program on 6958, asked by plain fetch (tests/routes_stream.mjs).
real_routes_stream() {
  out="$here/out"
  rm -rf "$out/routes_stream" "$out/routes_stream-data" "$out/routes_stream-shared"
  mkdir -p "$out/routes_stream-shared"
  printf 'hello, shared\n' > "$out/routes_stream-shared/hello.txt"
  "$mote" build "$here/routes_stream/app.mote" --out "$out/routes_stream" >/dev/null || echo "the build failed"
  (cd "$out/routes_stream" && exec env PORT_SELF=6958 SHARED="$out/routes_stream-shared" MOTE_DATA="$out/routes_stream-data" \
    bun server/main.js --port 6958 >"$out/routes_stream.log" 2>&1) &
  app=$!
  ready "$app" 6958
  node "$here/routes_stream.mjs" 6958 2>&1
  kill $app 2>/dev/null
  wait $app 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/routes_stream.log")"
}

# A value handed from one origin's page to another's after `#` (tests/fragment): the sender
# (routes after `#`) on http://localhost:7144 leaves with `go` for the receiver (`routes=paths`,
# drawn ahead, with a service worker, usage with addresses in full, and faults told to its back
# end) on http://127.0.0.1:7145, which takes it as it opens (`route.takeFragment()`). The run
# (tests/fragment.real.mjs) then looks for the value in the address, the history, the page's
# storage, the worker's caches and what the agent reads; and here in the back end's log and data.
real_fragment() {
  out="$here/out"
  rm -rf "$out/fragment-sender" "$out/fragment-receiver" "$out/fragment-src" "$out/fragment-data"
  mkdir -p "$out/fragment-src"
  cp "$here/fragment/receiver/app.mote" "$out/fragment-src/app.mote"
  printf '[packages]\nusage = "%s"\n' "$here/../extensions/usage" > "$out/fragment-src/mote.toml"
  "$mote" build "$here/fragment/sender/app.mote" --out "$out/fragment-sender" >/dev/null || echo "the build failed (sender)"
  "$mote" build "$out/fragment-src/app.mote" --out "$out/fragment-receiver" >/dev/null || echo "the build failed (receiver)"
  taken 7144 && return
  taken 7145 && return
  "$mote" serve "$out/fragment-sender" --port 7144 >/dev/null 2>&1 &
  sender=$!
  (cd "$out/fragment-receiver" && exec env USAGE_AUTOMATION=count MOTE_LOG=debug MOTE_DATA="$out/fragment-data" bun server/main.js --port 7145 >"$out/fragment.log" 2>&1) &
  app=$!
  listening "$sender" 7144; ready "$app" 7145
  node "$here/real.mjs" "http://localhost:7144/" "$here/fragment.real.mjs" 2>&1
  kill $sender $app 2>/dev/null
  wait $sender $app 2>/dev/null
  echo "-- the receiver's back end"
  echo "  lines of its log with the value: $(grep -c 'c2VjcmV0' "$out/fragment.log"); faults told by the page: $(grep -c '"msg":"page fault"' "$out/fragment.log")"
  echo "  usage was sent: $([ "$(grep -c '"msg":"call","call":"usage.send"' "$out/fragment.log")" -gt 0 ] && echo yes || echo no); files of its data with the value: $(grep -arl 'c2VjcmV0' "$out/fragment-data" 2>/dev/null | wc -l | tr -d ' ')"
  echo "-- compiled"
  echo "  the built page's first script takes it: $(grep -o '<meta charset=utf-8><script>{const f=self.MOTEF' "$out/fragment-receiver/index.html" | wc -l | tr -d ' '); the sender's page has no such script: $(grep -c 'MOTEF' "$out/fragment-sender/index.html")"
}

# HEAD and other origins at a `server route` (tests/routes_head/app.mote), on 7143, asked by plain
# fetch (tests/routes_head.mjs): a GET route answering HEAD with its status and headers and no
# body, in each way a route answers; a HEAD route of its own; a page and a file asked with HEAD;
# `cors=` in each form, the preflight it writes, and the session's cookie from another origin.
real_routes_head() {
  out="$here/out"
  rm -rf "$out/routes_head" "$out/routes_head-data"
  "$mote" build "$here/routes_head/app.mote" --out "$out/routes_head" >/dev/null || echo "the build failed"
  taken 7143 && return
  (cd "$out/routes_head" && exec env PORT_SELF=7143 HEADS_ORIGINS="https://a.example, https://b.example/" MOTE_DATA="$out/routes_head-data" \
    bun server/main.js --port 7143 >"$out/routes_head.log" 2>&1) &
  app=$!
  ready "$app" 7143
  # (Bun 1.2 says `content-length: 0` in a 204, which RFC 9110 (8.6) forbids, and cannot be told not to.)
  node "$here/routes_head.mjs" 7143 2>&1 | bun12_as_14 's/^\(  \/h\/none: GET 204 (0 bytes), HEAD 204; content-type: null; content-length: \)0;/\1null;/'
  kill $app 2>/dev/null
  wait $app 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/routes_head.log") (the route that breaks)"
  echo "preflights said at info: $(grep -c '"route":"OPTIONS /c/any"' "$out/routes_head.log")"
  echo "-- mote serve (a static host): a HEAD is the GET's head, and no body"
  taken 7149 && return
  "$mote" serve "$out/routes_head" --port 7149 >/dev/null 2>&1 &
  app=$!
  listening "$app" 7149
  for p in / /sw.js /none.txt; do
    echo "  $p: $(curl -s -o /dev/null -I -w '%{http_code}' "http://localhost:7149$p"); a length said: $(curl -s -I "http://localhost:7149$p" | grep -ci '^content-length: [1-9]'); body $(curl -s -m 2 -X HEAD "http://localhost:7149$p" | wc -c | tr -d ' ') bytes; the GET's $([ "$(curl -s "http://localhost:7149$p" | wc -c | tr -d ' ')" -gt 0 ] && echo "has one" || echo "is empty")"
  done
  kill $app 2>/dev/null
  wait $app 2>/dev/null
}

# A store of sealed blocks as a Mote back end (tests/store/app.mote), on 7141, asked by plain
# fetch (tests/store.mjs) at each endpoint: a block made once (two PUTs
# at once: one 201, one 409), read, deleted by its token; HEAD answered by the GET route with no
# body and never to be kept; what is not ciphertext, a wrong size, a wrong path, weak or borrowed
# work and a wrong tag refused; a handle's record replaced in one turn; `cors=` and the preflight
# it writes, and what a real browser's page of another origin is let do (tests/store.real.mjs, a
# static page on 7150). Then two back ends at one database (7141 and 7142), a PUT to each at once. Then the
# program's own tests (`mote test`): the checks with no request, and the hourly sweep.
real_store() {
  out="$here/out"
  rm -rf "$out/store" "$out/store-data" "$out/store-shared"
  "$mote" build "$here/store/app.mote" --out "$out/store" >/dev/null || echo "the build failed"
  taken 7141 && return
  taken 7142 && return
  taken 7150 && return
  (cd "$out/store" && exec env APP_ORIGINS="https://app.example, https://vault.example, http://localhost:7150" POW_BITS=10 MOTE_DATA="$out/store-data" \
    bun server/main.js --port 7141 >"$out/store.log" 2>&1) &
  app=$!
  ready "$app" 7141
  node "$here/store.mjs" 7141 10 2>&1
  # (A browser's page of an origin the store names, and one of another: the same static page, reached two ways.)
  echo "-- asked by a browser's page of another origin"
  "$mote" serve "$out/store" --port 7150 >/dev/null 2>&1 &
  page=$!
  listening "$page" 7150
  for origin in http://localhost:7150 http://127.0.0.1:7150; do
    node "$here/real.mjs" "$origin/" "$here/store.real.mjs" 2>&1 | grep '^  '
  done
  kill $app $page 2>/dev/null
  wait $app $page 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/store.log")"
  echo "-- two back ends at one database"
  for port in 7141 7142; do
    (cd "$out/store" && exec env POW_BITS=10 MOTE_SQL="${MOTE_TEST_SQL:-file:$out/store-shared}" MOTE_DATA="$out/store-data-$port" \
      bun server/main.js --port $port >"$out/store-$port.log" 2>&1) &
    eval "app$port=$!"
  done
  ready "" 7141; ready "" 7142
  node "$here/store.mjs" 7141 10 7142 2>&1
  kill $app7141 $app7142 2>/dev/null
  wait $app7141 $app7142 2>/dev/null
  echo "faults: $(cat "$out/store-7141.log" "$out/store-7142.log" | grep -c '"msg":"fault"')"
  rm -rf "$out/store-data-7141" "$out/store-data-7142"
  echo "-- mote test (the store's own tests)"
  "$mote" test "$here/store/app.mote" 2>&1
  echo "  (exit $?)"
}

# A back end's edges (tests/back_edges), on 8380-8387: a program with no page answers 404 at an
# address that no route and no file is (one with a page, routes after `#` or paths, answers the
# page); a create that loses fails with the kind `taken` and says which fields (add, set, put, a
# unique pair, an `atomic` block, what the database itself refused, `auth.create`, `err?` passing
# it on), and two PUTs of one handle at once are one 201 and one 409, also from two back ends at
# one database; `body=` on a route (refused before it runs, and as it arrives) and on a fn, above
# and below MOTE_MAX_BODY. Then the same with the models in Postgres (8384), and the page's
# write that loses, in a browser (tests/back_edges.real.mjs).
real_back_edges() {
  . "$here/pg_cluster.sh"
  out="$here/out"
  for p in 8380 8381 8382 8383 8384 8385 8386 8387; do taken $p && return; done
  rm -rf "$out/back_edges"* "$out/pg-back-edges"
  "$mote" build "$here/back_edges/app.mote" --out "$out/back_edges" >/dev/null || echo "the build failed"
  "$mote" build "$here/back_edges_hash/app.mote" --out "$out/back_edges-hash" >/dev/null || echo "the build failed"
  "$mote" build "$here/back_edges_paths/app.mote" --out "$out/back_edges-paths" >/dev/null || echo "the build failed"
  for port in 8380 8381; do
    (cd "$out/back_edges" && exec env MOTE_MAX_BODY=40 MOTE_SQL="file:$out/back_edges-shared" MOTE_DATA="$out/back_edges-data-$port" \
      bun server/main.js --port $port >"$out/back_edges-$port.log" 2>&1) &
  done
  (cd "$out/back_edges-hash" && exec env MOTE_DATA="$out/back_edges-hash-data" bun server/main.js --port 8382 >"$out/back_edges-hash.log" 2>&1) &
  (cd "$out/back_edges-paths" && exec env MOTE_DATA="$out/back_edges-paths-data" bun server/main.js --port 8383 >"$out/back_edges-paths.log" 2>&1) &
  for p in 8380 8381 8382 8383; do ready "" $p; done
  node "$here/back_edges.mjs" 8380 8381 2>&1
  echo "-- a program with a page: an address with no file is the page's"
  for p in / /nope /a/b /x.png /api/v /api/nope; do
    echo "  routes after #: GET $p: $(curl -s -o /dev/null -w '%{http_code} %{content_type}' "http://localhost:8382$p"); routes as paths: $(curl -s -o /dev/null -w '%{http_code} %{content_type}' "http://localhost:8383$p")"
  done
  echo "-- the page's own write that loses (on a line 400 ms there and back: 8387)"
  node "$here/slowproxy.mjs" 8387 8383 &
  listening "$!" 8387
  A2_PROXY=http://127.0.0.1:8387 node "$here/real.mjs" http://127.0.0.1:8387/ "$here/back_edges.real.mjs" 2>&1
  kill $(jobs -p) 2>/dev/null
  wait 2>/dev/null
  echo "faults: $(cat "$out"/back_edges-*.log | grep -c '"msg":"fault"')"
  echo "-- the same, the models in Postgres"
  trap 'pg_down "$out/pg-back-edges"' EXIT
  pg_up "$out/pg-back-edges" 8384 || return
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8384 -U mote -d postgres -c "create database edges"
  url="postgres://mote@127.0.0.1:8384/edges?sslmode=disable"
  for port in 8385 8386; do
    (cd "$out/back_edges" && exec env MOTE_MAX_BODY=40 MOTE_SQL="$url" MOTE_DATA="$out/back_edges-pg-$port" \
      bun server/main.js --port $port >"$out/back_edges-pg-$port.log" 2>&1) &
  done
  ready "" 8385; ready "" 8386
  node "$here/back_edges.mjs" 8385 8386 2>&1
  kill $(jobs -p) 2>/dev/null
  wait 2>/dev/null
  echo "faults: $(cat "$out"/back_edges-pg-*.log | grep -c '"msg":"fault"')"
  pg_down "$out/pg-back-edges"
  echo "-- mote test (its own tests: fails kind \"taken\")"
  "$mote" test "$here/back_edges/app.mote" 2>&1
  echo "  (exit $?)"
}

# MCP (extensions/mcp): a program that is an MCP server at /mcp and a client of itself, on 6960,
# asked by a plain fetch client that speaks the protocol (tests/svc_mcp.mjs) and through its own
# routes. Then the extension's own tests.
real_svc_mcp() {
  svc_build mcp mcp ai
  out="$here/out"
  (cd "$out/svc_mcp" && exec env PORT_SELF=6960 MOTE_DATA="$out/svc_mcp-data" bun server/main.js --port 6960 >"$out/svc_mcp.log" 2>&1) &
  app=$!
  ready "$app" 6960
  node "$here/svc_mcp.mjs" 6960 2>&1
  kill $app 2>/dev/null
  wait $app 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_mcp.log")"
  echo "lines that hold a token: $(grep -c 'desk-token' "$out/svc_mcp.log")"
  echo "-- mote test unit.mote (the extension's tests)"
  "$mote" test "$out/svc_mcp-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# Notion, Airtable and Linear (extensions/notion, airtable, linear): one stand-in of the three on
# 6966, the program on 6967, which the stand-in pings with Airtable's webhooks. Then the
# extensions' own tests, and that the log never held a token.
real_svc_work() {
  svc_build work notion airtable linear graphql
  out="$here/out"
  node "$here/svc_standin.mjs" work 6966 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_work" && exec env NOTION_API=http://localhost:6966 NOTION_TOKEN=ntn_standin_0123456789 \
    AIRTABLE_API=http://localhost:6966 AIRTABLE_TOKEN=pat_standin.0123456789 \
    LINEAR_API=http://localhost:6966/graphql LINEAR_KEY=lin_api_standin_0123456789 LINEAR_WEBHOOK_SECRET=lin_wh_standin_0123456789 \
    MOTE_DATA="$out/svc_work-data" bun server/main.js --port 6967 >"$out/svc_work.log" 2>&1) &
  desk=$!
  listening "$standin" 6966; ready "$desk" 6967
  node "$here/svc_work.mjs" 6967 6966 lin_wh_standin_0123456789 2>&1
  kill $standin $desk 2>/dev/null
  wait $standin $desk 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_work.log")"
  echo "lines that hold a token or a secret: $(grep -c 'standin.0123\|standin_0123' "$out/svc_work.log")"
  echo "-- mote test unit.mote (the extensions' tests)"
  "$mote" test "$out/svc_work-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# GitHub and Telegram (extensions/github with its App and webhooks, graphql, telegram): one
# stand-in of both on 6962, the program on 6963, as an App (the key of tests/fixtures/github,
# which the stand-in checks JWTs with) and polling Telegram. Then the extensions' own tests.
real_svc_code() {
  svc_build code github graphql telegram
  out="$here/out"
  node "$here/svc_standin.mjs" code 6962 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/svc_code" && exec env GITHUB_API=http://localhost:6962 GITHUB_TOKEN=ghp_standin_0123456789 GITHUB_APP_ID=1001 GITHUB_APP_KEY="$(cat "$here/fixtures/github/app-key.pem")" \
    GITHUB_WEBHOOK_SECRET=gh-hook-standin-secret GITHUB_WAIT=5 TELEGRAM_API=http://localhost:6962 TELEGRAM_TOKEN=123456:standin-token-abc \
    TELEGRAM_WEBHOOK_SECRET=the_webhook_secret-1 TELEGRAM_POLL=on MOTE_DATA="$out/svc_code-data" bun server/main.js --port 6963 >"$out/svc_code.log" 2>&1) &
  app=$!
  listening "$standin" 6962; ready "$app" 6963
  node "$here/svc_code.mjs" 6963 6962 gh-hook-standin-secret the_webhook_secret-1 2>&1
  kill $standin $app 2>/dev/null
  wait $standin $app 2>/dev/null
  echo "-- the program's log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/svc_code.log")"
  echo "lines that hold a token, the key or a secret: $(grep -c 'standin_0123\|standin-token\|BEGIN RSA\|ghs_standin\|gh-hook-standin\|the_webhook_secret' "$out/svc_code.log")"
  echo "-- mote test unit.mote (the extensions' tests)"
  "$mote" test "$out/svc_code-unit/unit.mote" 2>&1
  echo "  (exit $?)"
}

# webhook.check and webhook.once (runtime/server/webhook.mote): the services' own published
# examples and the refusals as `mote test`, then the routes over HTTP on 6970.
real_webhook() {
  out="$here/out"
  rm -rf "$out/webhook" "$out/webhook-data"
  echo "-- mote test"
  "$mote" test "$here/webhook/app.mote" 2>&1
  echo "  (exit $?)"
  "$mote" build "$here/webhook/app.mote" --out "$out/webhook" >/dev/null || echo "the build failed"
  taken 6970 && return
  (cd "$out/webhook" && STRIPE_WEBHOOK_SECRET=whsec_run_abcdef TWILIO_TOKEN=twilio-run-token MOTE_DATA="$out/webhook-data" exec bun server/main.js --port 6970 >"$out/webhook.log" 2>&1) &
  pid=$!
  ready "$pid" 6970
  node "$here/webhook.mjs" 6970 whsec_run_abcdef twilio-run-token 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- the log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/webhook.log")"
  echo "lines that hold a secret: $(grep -c 'whsec_run\|twilio-run-token' "$out/webhook.log")"
}

# check(value, Shape) and schema(Shape) (runtime/shared/check.mote): `mote test`, then a route
# that checks what is posted to it, on 6971.
real_shapecheck() {
  out="$here/out"
  rm -rf "$out/shapecheck" "$out/shapecheck-data"
  echo "-- mote test"
  "$mote" test "$here/shapecheck/app.mote" 2>&1
  echo "  (exit $?)"
  "$mote" build "$here/shapecheck/app.mote" --out "$out/shapecheck" >/dev/null || echo "the build failed"
  taken 6971 && return
  (cd "$out/shapecheck" && MOTE_DATA="$out/shapecheck-data" exec bun server/main.js --port 6971 >"$out/shapecheck.log" 2>&1) &
  pid=$!
  ready "$pid" 6971
  node -e '
    const base = "http://localhost:6971";
    const post = async (b) => { const r = await fetch(base + "/t/batch", {method: "POST", headers: {"content-type": "application/json"}, body: JSON.stringify(b)}); return `${r.status} ${await r.text()}`; };
    const ev = (v) => ({id: "e", amount: {value: v, currency: "usd"}, tags: []});
    (async () => {
      console.log("fits:", await post({events: [ev(12), ev(3)]}));
      console.log("a text for a number:", await post({events: [ev(12), ev("12")]}));
      console.log("a field it has not:", await post({events: [], colour: 1}));
      console.log("deep:", await post({events: [], next: {events: [{id: 1}]}}));
      const s = await (await fetch(base + "/t/schema")).json();
      console.log("schema:", JSON.stringify(s.required), s.additionalProperties, Object.keys(s.$defs).join(" "), JSON.stringify(s.properties.next));
    })();
  ' 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/shapecheck.log")"
}

# DNS records (net.lookup(host, kind), runtime/server/net.mote part NRC): `mote test`, then a
# customer's domain verified against a stand-in DNS server (UDP on 6972; the app on 6973).
real_dns() {
  out="$here/out"
  rm -rf "$out/dns" "$out/dns-data"
  echo "-- mote test"
  "$mote" test "$here/dns/app.mote" 2>&1
  echo "  (exit $?)"
  "$mote" build "$here/dns/app.mote" --out "$out/dns" >/dev/null || echo "the build failed"
  taken 6973 && return
  node "$here/dns_standin.mjs" 6972 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/dns" && DNS_SERVER=127.0.0.1:6972 MOTE_DATA="$out/dns-data" exec bun server/main.js --port 6973 >"$out/dns.log" 2>&1) &
  pid=$!
  ready "$pid" 6973
  node -e '
    const base = "http://localhost:6973";
    const get = async (p) => { const r = await fetch(base + p); return `${r.status} ${await r.text()}`; };
    (async () => {
      await fetch(base + "/t/add/shop.example.com/4f1c2a9e", {method: "POST"});
      await fetch(base + "/t/add/wrong.example.com/4f1c2a9e", {method: "POST"});
      await fetch(base + "/t/add/gone.example.com/4f1c2a9e", {method: "POST"});
      console.log("shop.example.com:", await get("/t/check/shop.example.com"));
      console.log("wrong.example.com:", await get("/t/check/wrong.example.com"));
      console.log("gone.example.com:", await get("/t/check/gone.example.com"));
      for (const [n, k] of [["example.test", "MX"], ["example.test", "TXT"], ["example.test", "NS"], ["example.test", "CAA"], ["example.test", "A"], ["example.test", "AAAA"], ["_sip._tcp.example.test", "SRV"], ["example.test", "SRV"], ["nothere.test", "TXT"], ["slow.test", "TXT"], ["example.test", "SPF"]])
        console.log(`${n} ${k}:`, await get(`/t/records/${n}/${k}`));
    })();
  ' 2>&1
  kill $pid $standin 2>/dev/null
  wait $pid $standin 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/dns.log")"
}

# req.form() (runtime/server/serve.mote, routeForm): forms posted as a browser posts them, on 6974.
real_form() {
  out="$here/out"
  rm -rf "$out/form" "$out/form-data"
  "$mote" build "$here/form/app.mote" --out "$out/form" >/dev/null || echo "the build failed"
  taken 6974 && return
  (cd "$out/form" && MOTE_MAX_BODY=300000 MOTE_DATA="$out/form-data" exec bun server/main.js --port 6974 >"$out/form.log" 2>&1) &
  pid=$!
  ready "$pid" 6974
  node -e '
    const crypto = require("node:crypto");
    const base = "http://localhost:6974/t/form";
    const post = async (body, headers) => { const r = await fetch(base, {method: "POST", body, headers}); return `${r.status} ${await r.text()}`; };
    const bytes = (n) => { const b = new Uint8Array(n); for (let i = 0; i < n; i++) b[i] = (i * 7 + 3) & 255; return b; };
    (async () => {
      const f = new FormData();
      f.append("title", "A lamp");
      f.append("tag", "light");
      f.append("tag", "brass");
      f.append("photo", new Blob([bytes(5000)], {type: "image/png"}), "lamp.png");
      f.append("notes", new Blob(["read me"], {type: "text/plain"}), "notes.txt");
      console.log("multipart:", await post(f));
      console.log("the sum of the photo as sent:", crypto.createHash("sha256").update(bytes(5000)).digest("hex").slice(0, 12));
      console.log("urlencoded:", await post("a=1&b=two+words&a=3", {"content-type": "application/x-www-form-urlencoded"}));
      const big = new FormData();
      big.append("photo", new Blob([bytes(150000)], {type: "image/png"}), "big.png");
      console.log("a file over the route cap:", await post(big));
      const many = new FormData();
      for (const n of [1, 2, 3]) many.append("f" + n, new Blob(["x"]), n + ".txt");
      console.log("too many files:", await post(many));
      const huge = new FormData();
      huge.append("photo", new Blob([bytes(400000)]), "huge.bin");
      console.log("over MOTE_MAX_BODY:", await post(huge));
      console.log("not a form:", await post(JSON.stringify({a: 1}), {"content-type": "application/json"}));
      console.log("a broken form:", await post("--x" + String.fromCharCode(13, 10) + "nonsense", {"content-type": "multipart/form-data; boundary=x"}));
    })();
  ' 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/form.log")"
}

# net.send to and from files (runtime/server/net.mote, part NFL): `mote test`, then a stand-in
# file service on 6975 (tests/files_standin.mjs) and the app on 6976: a 256 MB answer written to a
# file, a slow one seen on the disk before it ends, one broken off and resumed, files sent.
real_netfiles() {
  out="$here/out"
  rm -rf "$out/netfiles" "$out/netfiles-data"
  echo "-- mote test"
  "$mote" test "$here/files/app.mote" 2>&1
  echo "  (exit $?)"
  "$mote" build "$here/files/app.mote" --out "$out/netfiles" >/dev/null || echo "the build failed"
  taken 6976 && return
  node "$here/files_standin.mjs" 6975 >/dev/null 2>&1 &
  standin=$!
  mkdir -p "$out/netfiles-data"
  (cd "$out/netfiles" && STANDIN=http://127.0.0.1:6975 MOTE_DATA="$out/netfiles-data" exec bun server/main.js --port 6976 >"$out/netfiles.log" 2>&1) &
  pid=$!
  ready "$pid" 6976
  post() { curl -s -X POST "http://localhost:6976$1"; echo; }
  echo "big: $(post /t/fetch/big)"
  # (Written as it arrives: halfway through a slow answer, part of it is on the disk already.)
  post /t/fetch/slow > "$out/netfiles-slow.txt" &
  slow=$!
  sleep 0.7
  part=$(ls "$out/netfiles-data/downloads/" | grep '^slow.part-' | head -1)
  size=$( [ -n "$part" ] && wc -c < "$out/netfiles-data/downloads/$part" | tr -d ' ' || echo 0)
  echo "halfway, a part of the slow one is on the disk: $([ "$size" -gt 0 ] && [ "$size" -lt 2097152 ] && echo yes || echo "no ($size)")"
  wait $slow
  echo "slow: $(cat "$out/netfiles-slow.txt")"
  echo "the file is the bytes sent: $(node -e '
    const fs = require("node:fs"); const b = fs.readFileSync(process.argv[1]); let ok = b.length === 256 * 1024 * 1024;
    for (let i = 0; ok && i < b.length; i += 4093) ok = b[i] === ((i * 31 + 7) & 255);
    console.log(ok);' "$out/netfiles-data/downloads/big")"
  # (Where the line is cut differs from run to run: what is said is that a part was kept, and
  # that the rest, asked for from there, made it whole.)
  kept=$(post /t/resume/broken | sed -E 's/.*"kept":([0-9-]+).*/\1/')
  echo "broken off, a part kept: $([ "$kept" -gt 0 ] && [ "$kept" -lt 4194304 ] && echo yes || echo "no ($kept)")"
  rest=$(post /t/resume/broken)
  echo "asked again from there, the rest: $(echo "$rest" | sed -E 's/.*"status":([0-9]+).*"written":([0-9]+).*"size":([0-9]+).*/\1 \3 \2/' | while read st sz wr; do echo "$st, size $sz, the part and the rest $([ $((kept + wr)) = "$sz" ] && echo "add up" || echo "do not add up ($kept + $wr)")"; done)"
  echo "and again, nothing more: $(post /t/resume/broken)"
  echo "an answer of 404 writes no file: $(post /t/fetch/nothere)"
  echo "one broken off, not resumed, leaves nothing: $(post /t/fetch/cut)"
  echo "sent whole: $(post /t/send/broken)"
  echo "sent in part: $(post '/t/send/broken?from=1048576&length=65536')"
  # (Bun 1.2's fetch sends a GET whose connection broke once more by itself, to a host it has asked before.)
  echo "the stand-in saw: $(curl -s http://127.0.0.1:6975/_seen | sed -E "s/bytes=$kept-/bytes=<the part kept>-/" | bun12_as_14 's/"cut whole","cut whole"\]$/"cut whole"]/')"
  echo "into a folder: $(post /t/folder)"
  node -e '
    const crypto = require("node:crypto"); const b = Buffer.alloc(65536); for (let i = 0; i < b.length; i++) b[i] = ((1048576 + i) * 31 + 7) & 255;
    const whole = Buffer.alloc(4 * 1024 * 1024); for (let i = 0; i < whole.length; i++) whole[i] = (i * 31 + 7) & 255;
    console.log("what those should be: whole " + crypto.createHash("sha256").update(whole).digest("hex").slice(0, 16) + ", the part " + crypto.createHash("sha256").update(b).digest("hex").slice(0, 16));'
  kill $pid $standin 2>/dev/null
  wait $pid $standin 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/netfiles.log")"
  rm -rf "$out/netfiles-data/downloads"
}

# lock(name) and net.pace / net.breaker: `mote test`, then two back ends of one app at one
# database (6977, 6978) and a stand-in (6979, tests/lock_standin.mjs).
real_lock() {
  out="$here/out"
  rm -rf "$out/lock" "$out/lock-data-a" "$out/lock-data-b" "$out/lock-shared"
  echo "-- mote test"
  "$mote" test "$here/lock/app.mote" 2>&1
  echo "  (exit $?)"
  "$mote" build "$here/lock/app.mote" --out "$out/lock" >/dev/null || echo "the build failed"
  taken 6977 && return
  taken 6978 && return
  mkdir -p "$out/lock-shared"
  node "$here/lock_standin.mjs" 6979 >/dev/null 2>&1 &
  standin=$!
  (cd "$out/lock" && STANDIN=http://127.0.0.1:6979 MOTE_SQL="${MOTE_TEST_SQL:-file:$out/lock-shared}" MOTE_DATA="$out/lock-data-a" exec bun server/main.js --port 6977 >"$out/lock-a.log" 2>&1) &
  a=$!
  listening "$standin" 6979; ready "$a" 6977
  (cd "$out/lock" && STANDIN=http://127.0.0.1:6979 MOTE_SQL="${MOTE_TEST_SQL:-file:$out/lock-shared}" MOTE_DATA="$out/lock-data-b" exec bun server/main.js --port 6978 >"$out/lock-b.log" 2>&1) &
  b=$!
  ready "$b" 6978
  node -e '
    const post = async (port, p) => (await fetch(`http://localhost:${port}${p}`, {method: "POST"})).text();
    const get = async (port, p) => (await fetch(`http://localhost:${port}${p}`)).text();
    (async () => {
      const [one, two] = await Promise.all([post(6977, "/t/export/800"), (async () => { await new Promise(ok => setTimeout(ok, 200)); return post(6978, "/t/export/0"); })()]);
      console.log("one back end exports:", one);
      console.log("the other, meanwhile:", two);
      console.log("the other, after:", await post(6978, "/t/export/0"));
      const began = Date.now();
      await Promise.all([1, 2, 3, 4, 5, 6].map(() => get(6977, "/t/ask?path=/up")));
      const times = JSON.parse(await (await fetch("http://127.0.0.1:6979/_times")).text());
      const first = times.slice(0, 3).every(t => t < 300), later = times.slice(3).every(t => t >= 550);
      console.log(`paced, three in any 600 ms: the first three at once ${first}, the next three a turn later ${later}`);
      for (const n of [1, 2, 3]) console.log(`down, ${n}:`, await get(6977, "/t/ask?path=/down"));
      console.log("then at once:", await get(6977, "/t/ask?path=/up"));
      const h = JSON.parse(await get(6977, "/t/hosts"))[0];
      console.log(`health: ${h.host}, open ${h.breaker.open}, failures ${h.breaker.failures}, paced ${h.pace.max} in ${h.pace.per} ms`);
      await new Promise(ok => setTimeout(ok, 2100));
      console.log("after its rest:", await get(6977, "/t/ask?path=/up"));
      console.log("the other back end keeps its own:", JSON.parse(await get(6978, "/t/hosts"))[0].breaker.open);
    })();
  ' 2>&1
  kill $a $b $standin 2>/dev/null
  wait $a $b $standin 2>/dev/null
  echo "faults: $(cat "$out/lock-a.log" "$out/lock-b.log" | grep -c '"msg":"fault"')"
}

# `api Harbor from "./harbor.json"` (compiler/src/openapi.rs): what is made of the file
# (`mote api expand`), its own `mote test`, then the shop on 6981 against the stand-in Harbor
# of tests/openapi.mjs on 6980; and the shop's log never holds the key.
real_openapi() {
  out="$here/out"
  rm -rf "$out/openapi" "$out/openapi-data"
  echo "-- mote api expand: the shapes and fns, by name"
  "$mote" api expand "$here/openapi/app.mote" 2>&1 | grep -E '^(shape|fn) ' | sed 's/^/  /'
  echo "-- mote test"
  "$mote" test "$here/openapi/app.mote" 2>&1
  echo "  (exit $?)"
  "$mote" build "$here/openapi/app.mote" --out "$out/openapi" >/dev/null || echo "the build failed"
  taken 6981 && return
  (cd "$out/openapi" && HARBOR_API=http://localhost:6980/v1 HARBOR_KEY=hk_run_secret MOTE_DATA="$out/openapi-data" exec bun server/main.js --port 6981 >"$out/openapi.log" 2>&1) &
  pid=$!
  ready "$pid" 6981
  node "$here/openapi.mjs" 6981 6980 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  echo "-- the log"
  echo "faults: $(grep -c '"msg":"fault"' "$out/openapi.log")"
  echo "lines that hold the key: $(grep -c 'hk_run_secret' "$out/openapi.log")"
}

# The batteries as files of the build: none in the page, each fetched when first needed (the
# page asks for nothing at home), a file that is gone fails the call and the next call fetches
# it, an installed app has them with the server stopped; and `--single` holds them all.
real_batteries() {
  out="$here/out"
  rm -rf "$out/batteries" "$out/batteries-broken" "$out/batteries-single"
  "$mote" build "$here/batteries/app.mote" --out "$out/batteries" >/dev/null || return
  "$mote" build "$here/batteries/app.mote" --out "$out/batteries-single" --single >/dev/null || return
  cp -R "$out/batteries" "$out/batteries-broken"
  rm "$out/batteries-broken"/assets/zip.*.wasm
  taken 6164 && return
  taken 6165 && return
  "$mote" serve "$out/batteries" --port 6164 >/dev/null 2>&1 &
  pid=$!
  "$mote" serve "$out/batteries-broken" --port 6165 >/dev/null 2>&1 &
  broken=$!
  listening "$pid" 6164; listening "$broken" 6165
  MOTE_SERVER_PID=$pid WHOLE=http://localhost:6164/ BROKEN=http://localhost:6165/ WHOLE_DIR="$out/batteries" BROKEN_DIR="$out/batteries-broken" \
    node "$here/real.mjs" http://localhost:6164/ "$here/batteries.real.mjs" 2>&1
  kill $pid $broken 2>/dev/null
  wait $pid $broken 2>/dev/null
  SINGLE_DIR="$out/batteries-single" node "$here/real.mjs" "$out/batteries-single/index.html" "$here/batteries.real.mjs" 2>&1
  # Drawn ahead (`render=ahead`): the Markdown is in the page the back end sends, which names in
  # its head the batteries it was drawn with, and no other page names any; and a page whose own
  # line runs a pattern is drawn with it, and waits for `re` as it starts.
  taken 6166 && return
  taken 6167 && return
  rm -rf "$out/batteries-ahead" "$out/batteries-start" "$out/batteries-ahead-data"
  "$mote" build "$here/batteries_ahead/app.mote" --out "$out/batteries-ahead" >/dev/null || return
  "$mote" build "$here/batteries_start/app.mote" --out "$out/batteries-start" >/dev/null || return
  (cd "$out/batteries-ahead" && MOTE_LOG=off MOTE_DATA="$out/batteries-ahead-data" exec bun server/main.js --port 6166 >/dev/null 2>&1) &
  pid=$!
  (cd "$out/batteries-start" && MOTE_LOG=off MOTE_DATA="$out/batteries-ahead-data" exec bun server/main.js --port 6167 >/dev/null 2>&1) &
  start=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:6166/healthz && curl -s -o /dev/null http://127.0.0.1:6167/healthz && break; sleep 0.1; done
  sent() {
    page=$(curl -s "$1")
    echo "$2: drawn $(echo "$page" | grep -c 'id=mote-ahead ') | $(echo "$page" | grep -o '<div id=mote-ahead .*<script type=application/json id=mote-ahead-calls>' | grep -o 'id="drawn-ahead"\|href="https://example.com/a"\|data-lang="js"\|<span id="plain">[^<]*\|<span id="digits">[^<]*' | tr '\n' ' ')| its head asks for: $(echo "$page" | grep -o '<link rel=preload as=fetch crossorigin href="[^"]*">' | sed -E 's/.*href="assets\/([a-z0-9]+)\.[0-9a-f]{8}\.([a-z]+)">/\1.\2/' | tr '\n' ' ')| it holds a battery: $(echo "$page" | grep -c 'const REW="[A-Za-z0-9+/]\{200\}')"
  }
  sent http://127.0.0.1:6166/ "the page sent for /"
  sent http://127.0.0.1:6166/doc "the page sent for /doc"
  sent http://127.0.0.1:6167/ "the page whose own line runs a pattern"
  echo "the battery as the back end sends it: $(curl -s -o /dev/null -D - -H 'accept-encoding: gzip' "http://127.0.0.1:6166/$(cd "$out/batteries-ahead" && ls assets/syntax.*.wasm)" | tr -d '\r' | grep -i '^content-type\|^content-encoding\|^cache-control' | sort | tr '\n' ' ')"
  PHASE=ahead AHEAD=http://127.0.0.1:6166/ node "$here/real.mjs" about:blank "$here/batteries.real.mjs" 2>&1
  PHASE=start node "$here/real.mjs" http://127.0.0.1:6167/ "$here/batteries.real.mjs" 2>&1
  kill $pid $start 2>/dev/null
  wait $pid $start 2>/dev/null
}

# `crypto`'s own cryptography against its vectors (tests/crypto): on the page, in a worker (an
# `off fn`) and through a `server fn`, each the same eleven checks: RFC 7748, 8032 and 9106,
# AES-256-GCM, and the published vectors tests/crypto/fetch.sh fetches (Argon2's reference, BLAKE2's,
# the Keccak team's SHA-3 and SHAKE, NIST's ACVP and C2SP's CCTV for ML-KEM-768); X25519 and
# ML-KEM-768 together, a sealed record and a proof of work. Then how long a proof of work of 18
# bits takes, that a page which calls none of it fetches no battery, and that an old browser with
# no X25519 or Ed25519 is told so. The vectors are fetched first (over the network, once: then
# they are kept); where they cannot be, the entry says why and fails.
crypto_vectors() {
  said=$(VECTORS="$here/crypto/vectors" sh "$here/crypto/fetch.sh" 2>&1) && return 0
  echo "the vectors could not be fetched, so the checks did not run:"
  echo "$said" | sed 's/^/  /'
  return 1
}

real_crypto() {
  out="$here/out"
  crypto_vectors || return
  rm -rf "$out/crypto" "$out/crypto-data"
  "$mote" build "$here/crypto/app.mote" --out "$out/crypto" >/dev/null || return
  taken 7100 && return
  (cd "$out/crypto" && VECTORS="$here/crypto/vectors" MOTE_LOG=off MOTE_DATA="$out/crypto-data" exec bun server/main.js --port 7100 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:7100/healthz && break; sleep 0.1; done
  DIR="$out/crypto" node "$here/real.mjs" http://localhost:7100/ "$here/crypto.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# How the app is delivered (docs/delivery.md). Ports 7160 to 7169.

# The same program built twice is the same bytes: from two copies in two folders (the second
# made in the other order), at two times, as two users with two homes, two temporary folders,
# two locales and two time zones, one named from its own folder and one by its whole path.
# A small page, the same as one file, the kit's page, the playground (a back end, packages,
# every battery), and one drawn ahead for a host that only serves files. Then `--check`: a
# folder held against the program's build.
real_build_same() {
  out="$here/out/build_same"
  rm -rf "$out"
  mkdir -p "$out/tree/tests"
  cp -R "$here/../examples" "$here/../extensions" "$out/tree/"
  cp -R "$here/pages" "$here/ahead_static" "$out/tree/tests/"
  twice() {
    a="$out/$1/a"; b="$out/$1/deeper/down/b"
    mkdir -p "$a/src" "$b/src" "$out/$1/home" "$out/$1/tmp"
    (cd "$out/tree" && find . -type d | sort | while read -r d; do mkdir -p "$a/src/$d"; done; find . -type f | sort | while read -r f; do cp "$f" "$a/src/$f"; done)
    (cd "$out/tree" && find . -type d | sort -r | while read -r d; do mkdir -p "$b/src/$d"; done; find . -type f | sort -r | while read -r f; do cp "$f" "$b/src/$f"; done)
    (cd "$a/src/$(dirname "$2")" && "$mote" build "$(basename "$2")" --out "$a/dist" $3 >/dev/null 2>&1)
    sleep 1
    (cd / && env -i PATH="$PATH" HOME="$out/$1/home" TMPDIR="$out/$1/tmp" LANG=de_DE.UTF-8 LC_ALL=de_DE.UTF-8 TZ=Asia/Tokyo USER=other "$mote" build "$b/src/$2" --out "$b/dist" $3 >/dev/null 2>&1)
    if [ ! -f "$a/dist/index.html" ]; then echo "$1: did not build"
    elif diff -r "$a/dist" "$b/dist" >"$out/$1/diff.txt" 2>&1; then echo "$1: the same, $(find "$a/dist" -type f | wc -l | tr -d ' ') file(s)$( [ -f "$a/dist/build.txt" ] && echo "; build.txt lists $(grep -c . "$a/dist/build.txt"), and shasum -c finds $(cd "$a/dist" && shasum -a 256 -c build.txt 2>/dev/null | grep -vc ': OK$') wrong")"
    else echo "$1: DIFFERENT"; sed 's/^/  /' "$out/$1/diff.txt" | cut -c1-200 | head -5
    fi
    rm -rf "$a/src" "$b/src"
  }
  twice counter tests/pages/counter/app.mote ""
  twice counter-single tests/pages/counter/app.mote --single
  twice kit examples/kit/app.mote ""
  twice playground examples/playground/app.mote ""
  twice kreative-photos examples/kreative/photos/app.mote ""
  twice drawn-ahead tests/ahead_static/app.mote ""
  # `mote build --check`: the folder is this program's build, or it says what is not.
  kept="$out/counter/a/dist"
  said=$(cd "$here/pages/counter" && "$mote" build app.mote --check "$kept")
  echo "status $?: $said" | sed "s|$kept|dist|"
  printf 'x' >> "$kept/index.html"
  echo 'alert(1)' > "$kept/more.js"
  rm "$kept/icon-192.png"
  said=$(cd "$here/pages/counter" && "$mote" build app.mote --check "$kept")
  echo "status $?:"
  echo "$said" | sed "s|$kept|dist|; s/(this build [0-9a-f]*, there [0-9a-f]*)/(this build <hash>, there <hash>)/"
  echo "nothing left beside it: $(ls -a "$out/counter/a" | grep -c mote-check)"
}

# The service worker and the manifest (tests/sw_push): a push sealed to a key the device keeps
# in IndexedDB, opened by the program's own `on push.received` with no page open, the default
# shown when it shows nothing, a press on a button heard by `on notify.opened`, a share posted to
# the worker and a mailto: link heard by `on app.handed`, the manifest as Chrome reads it. Built
# twice: under `update=ask` and `policy=strict` as written (port 8220; a `push.js` the server
# changed is not taken), and with neither (port 8221). In a full Chrome, headless: the shell the
# other tests use never shows a notification.
real_sw_push() {
  out="$here/out"
  rm -rf "$out/sw_push" "$out/sw_push-auto" "$out/sw_push-src"
  mkdir -p "$out/sw_push-src"
  sed 's/ update=ask policy=strict//' "$here/sw_push/app.mote" > "$out/sw_push-src/app.mote"
  "$mote" build "$here/sw_push/app.mote" --out "$out/sw_push" >/dev/null
  "$mote" build "$out/sw_push-src/app.mote" --out "$out/sw_push-auto" >/dev/null
  taken 8220 && return
  taken 8221 && return
  full=${CHROME:-}
  [ -z "$full" ] && full=$(find "$HOME/Library/Caches/ms-playwright" -type f -name "Google Chrome for Testing" 2>/dev/null | head -1)
  for c in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary"; do
    [ -z "$full" ] && [ -x "$c" ] && full=$c
  done
  "$mote" serve "$out/sw_push" --port 8220 >/dev/null 2>&1 &
  pid=$!
  "$mote" serve "$out/sw_push-auto" --port 8221 >/dev/null 2>&1 &
  auto=$!
  listening "$pid" 8220; listening "$auto" 8221
  echo "== update=ask, policy=strict"
  ASK=1 OUT="$out/sw_push" VIOLATIONS=1 CHROME="$full" node "$here/real.mjs" http://localhost:8220/ "$here/sw_push.real.mjs" 2>&1
  echo "== builds that take over by themselves"
  CHROME="$full" node "$here/real.mjs" http://localhost:8221/ "$here/sw_push.real.mjs" 2>&1
  kill $pid $auto 2>/dev/null
  wait $pid $auto 2>/dev/null
}

# `update=ask` (tests/update_ask): an installed app keeps its build until the person agrees to
# another: a newer build on the server waits, and is told to the page with its hash; `app.update()`
# changes to it, in every window; a build whose files are not the ones its list names is not kept;
# a service worker of other bytes; and the server gone. Under the strict policy. Port 7161.
real_update_ask() {
  out="$here/out"
  rm -rf "$out/update_ask" "$out/update_ask-src"
  mkdir -p "$out/update_ask-src"
  cp "$here/update_ask/app.mote" "$out/update_ask-src/"
  "$mote" build "$out/update_ask-src/app.mote" --out "$out/update_ask" >/dev/null
  taken 7161 && return
  "$mote" serve "$out/update_ask" --port 7161 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 7161
  VIOLATIONS=1 MOTE="$mote" SRC="$out/update_ask-src" OUT="$out/update_ask" SERVER_PID=$pid node "$here/real.mjs" http://localhost:7161/ "$here/update_ask.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# `update=ask` and a build that cannot run (tests/update_broken.real.mjs, with tests/update_ask's
# program): a broken build that waits is never taken while the one the app has starts; one the
# app has that never starts is left by the worker for a fixed one, waiting or asked of the server
# then, and the page is told it was forced; nothing the site keeps is cleared. Port 8520.
real_update_broken() {
  out="$here/out"
  rm -rf "$out/update_broken" "$out/update_broken-src"
  mkdir -p "$out/update_broken-src"
  cp "$here/update_ask/app.mote" "$out/update_broken-src/"
  "$mote" build "$out/update_broken-src/app.mote" --out "$out/update_broken" >/dev/null
  taken 8520 && return
  "$mote" serve "$out/update_broken" --port 8520 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 8520
  VIOLATIONS=1 MOTE="$mote" SRC="$out/update_broken-src" OUT="$out/update_broken" node "$here/real.mjs" http://localhost:8520/ "$here/update_broken.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# `db` is the app's, at every route (tests/db_root): a record written at /signup is read at
# /account; the stores an older build kept for each path are moved in, and another app's are
# let be. Port 8521.
real_db_root() {
  out="$here/out"
  rm -rf "$out/db_root"
  "$mote" build "$here/db_root/app.mote" --out "$out/db_root" >/dev/null || return
  taken 8521 && return
  "$mote" serve "$out/db_root" --port 8521 >/dev/null 2>&1 &
  pid=$!
  listening "$pid" 8521
  node "$here/real.mjs" http://localhost:8521/signup "$here/db_root.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# `html.clean`, `html.text` and `htmlframe` (tests/html): the published sets of sanitizer bypasses
# (fetched first, as the crypto vectors are: tests/html/fetch.sh) shown in the frame under the
# strict policy, with no script run, no request made, nothing refused, and what the browser reads
# of the cleaned text held to the allow-list; pictures through a proxy; the hand-written letters
# drawn as written and as cleaned. Ports 8150 (the page), 8151 (the picture proxy).
real_html() {
  out="$here/out"
  said=$(CORPUS="$here/html/corpus" sh "$here/html/fetch.sh" 2>&1) || {
    echo "the corpus could not be fetched, so the checks did not run:"
    echo "$said" | sed 's/^/  /'
    return 1
  }
  rm -rf "$out/html" "$out/html-shots"
  mkdir -p "$out/html-shots"
  "$mote" build "$here/html/app.mote" --out "$out/html" >/dev/null || return
  taken 8150 && return
  taken 8151 && return
  "$mote" serve "$out/html" --port 8150 >/dev/null 2>&1 &
  pid=$!
  node "$here/html/proxy.mjs" 8151 &
  proxy=$!
  listening "$pid" 8150; listening "$proxy" 8151
  VIOLATIONS=1 CORPUS="$here/html/corpus" LETTERS="$here/html/letters" SHOTS="$out/html-shots" LOG="$out/html.log" node "$here/real.mjs" http://localhost:8150/ "$here/html.real.mjs" 2>&1
  kill $pid $proxy 2>/dev/null
  wait $pid $proxy 2>/dev/null
}

# The same checks as `test` blocks, on the back end (`mote test`), the vectors fetched first.
real_crypto_vectors() {
  crypto_vectors || return
  VECTORS="$here/crypto/vectors" "$mote" test "$here/crypto/app.mote" 2>&1
  echo "  (exit $?)"
}

# `crypto.hkdf` into a key the host keeps (tests/derived): RFC 5869's cases as bytes and as
# handles, on the page, in a worker and on the back end, then as `test` blocks. Port 8300.
real_derived() {
  out="$here/out"
  rm -rf "$out/derived" "$out/derived-data"
  "$mote" build "$here/derived/app.mote" --out "$out/derived" >/dev/null || return
  taken 8300 && return
  (cd "$out/derived" && MOTE_LOG=off MOTE_DATA="$out/derived-data" exec bun server/main.js --port 8300 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:8300/healthz && break; sleep 0.1; done
  node "$here/real.mjs" http://localhost:8300/ "$here/derived.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  "$mote" test "$here/derived/app.mote" 2>&1
  echo "  (exit $?)"
  rm -rf "$out/derived" "$out/derived-data"
}

# `policy=strict` (tests/policy): a page under the policy made from its own build: what it
# sends, what it leaves open (the page's script and styles, a worker, a battery, an origin the
# program lists) and what it refuses; then the same folder from a host that sends no header,
# where the page's `<meta>` is the policy. Ports 7165 (the page), 7166 (the listed origin), 7168 (no headers).
real_policy() {
  out="$here/out"
  rm -rf "$out/policy" "$out/policy-bare"
  "$mote" build "$here/policy/app.mote" --out "$out/policy" | grep -c "the build's hash: [0-9a-f]\{64\}$" | sed 's/^/the build says its hash: /'
  echo "_headers: $(sed -E "s/'sha256-[^']*'/'sha256-…'/g" "$out/policy/_headers" | cut -c1-160 | tr '\n' '|')"
  taken 7165 && return
  taken 7166 && return
  taken 7168 && return
  "$mote" serve "$out/policy" --port 7165 >/dev/null 2>&1 &
  pid=$!
  "$mote" serve "$out/policy" --port 7166 >/dev/null 2>&1 &
  listed=$!
  # (A host that knows nothing of `_headers`: the folder without the file.)
  cp -R "$out/policy" "$out/policy-bare"
  rm "$out/policy-bare/_headers"
  "$mote" serve "$out/policy-bare" --port 7168 >/dev/null 2>&1 &
  bare=$!
  listening "$bare" 7168
  echo "_headers itself is not served: $(curl -s -o /dev/null -w '%{http_code}' http://localhost:7165/_headers)"
  OUT="$out/policy" VIOLATIONS=1 node "$here/real.mjs" http://localhost:7165/ "$here/policy.real.mjs" 2>&1
  echo "== with no header: the page's own <meta>"
  PHASE=meta OUT="$out/policy" VIOLATIONS=1 node "$here/real.mjs" http://localhost:7168/ "$here/policy.real.mjs" 2>&1
  kill $pid $listed $bare 2>/dev/null
  wait $pid $listed $bare 2>/dev/null
}

# The kit under the strict policy: the kit's page and each of its galleries (examples/kit),
# built with `policy=strict` and served by `mote serve`, each driven by its own test (the ones
# `real_kit` and `real_kitall` run), which is to say what it says without the policy, with
# nothing refused. Port 7162.
real_policy_kit() {
  out="$here/out/policy_kit"
  rm -rf "$out"
  mkdir -p "$out"
  cp -R "$here/../examples/kit" "$out/src"
  for f in "$out"/src/*.mote; do sed -i.bak -E 's/^(app "[^"]*")/\1 policy=strict/' "$f"; done
  for g in app base more chat code flow editor markdown terminal; do
    "$mote" build "$out/src/$g.mote" --out "$out/$g" >/dev/null 2>&1 || { echo "== $g: did not build"; continue; }
    taken 7162 && return
    "$mote" serve "$out/$g" --port 7162 >/dev/null 2>&1 &
    pid=$!
    listening "$pid" 7162
    steps="$here/kit_$g.real.mjs"
    [ "$g" = app ] && steps="$here/kit.real.mjs"
    VIOLATIONS=1 GPU=1 CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$here/real.mjs" http://localhost:7162/ "$steps" > "$out/$g.out" 2>&1
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
    # (What the same test says without the policy: its own expectation.)
    if [ "$g" = app ]; then cp "$here/expect/real_kit.txt" "$out/$g.want"; else awk -v g="== $g" '$0==g{on=1;next} /^== /{on=0} on' "$here/expect/real_kitall.txt" > "$out/$g.want"; fi
    grep -v '^refused by the policy' "$out/$g.out" | sed -E 's/("tomorrow" is read as )[0-9]{4}-[0-9]{2}-[0-9]{2}/\1<the day after today>/' > "$out/$g.got"
    echo "== $g: $(grep -c . "$out/$g.got") line(s), $(diff "$out/$g.want" "$out/$g.got" | grep -c '^[<>]') not as without the policy"
    diff "$out/$g.want" "$out/$g.got" | grep '^[<>]' | cut -c1-200
    grep '^refused by the policy' "$out/$g.out" | cut -c1-240
  done
}

# A page drawn ahead under the strict policy (tests/policy_ahead): no
# `style=` is sent, the drawing's styles are a sheet whose hash the page's policy names, and
# nothing is refused, before the page's script runs or after. Port 7163.
real_policy_ahead() {
  out="$here/out"
  rm -rf "$out/policy_ahead" "$out/policy_ahead-data"
  "$mote" build "$here/policy_ahead/app.mote" --out "$out/policy_ahead" >/dev/null
  taken 7163 && return
  (cd "$out/policy_ahead" && MOTE_DATA="$out/policy_ahead-data" exec bun server/main.js --port 7163 >/dev/null 2>&1) &
  pid=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null http://127.0.0.1:7163/healthz && break; sleep 0.1; done
  echo "the page's headers: $(curl -s -o /dev/null -D - http://127.0.0.1:7163/ | tr -d '\r' | grep -i '^content-security-policy\|^referrer-policy\|^cross-origin-opener-policy\|^permissions-policy\|^strict-transport-security\|^x-content-type-options' | sed -E "s/'sha256-[^']*'/'sha256-…'/g" | sort | tr '\n' '|')"
  echo "over https (a proxy in front says so): $(curl -s -o /dev/null -D - -H 'x-forwarded-proto: https' http://127.0.0.1:7163/ | tr -d '\r' | grep -i '^strict-transport-security')"
  echo "a call's answer has no page's policy: $(curl -s -o /dev/null -D - -X POST http://127.0.0.1:7163/rpc/bars -H 'content-type: application/json' -d '[]' | tr -d '\r' | grep -ci '^content-security-policy')"
  VIOLATIONS=1 node "$here/real.mjs" http://127.0.0.1:7163/ "$here/policy_ahead.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
}

# The playground under the strict policy (examples/playground, built with `policy=strict`),
# served by its back end: the run `real_pg_playground` makes, which is to say what it says
# without the policy; and what the policy refused, each with its cause (docs/delivery.md). Port 7164.
real_policy_playground() {
  out="$here/out/policy_playground"
  rm -rf "$out"
  mkdir -p "$out/tree"
  cp -R "$here/../examples" "$here/../extensions" "$out/tree/"
  sed -i.bak -E 's/^(app "Mote playground" .*)$/\1 policy=strict/' "$out/tree/examples/playground/app.mote"
  "$mote" build "$out/tree/examples/playground/app.mote" --out "$out/dist" 2>&1 | grep -E 'warning|error' | sed 's/ ([0-9]* bytes.*//'
  taken 7164 && return
  (cd "$out/dist" && PLAYGROUND_ADMINS="ada@playground.test" USAGE_AUTOMATION=count MOTE_PEER_SECRET=pg-test-secret-0123456789abcdef0123456789abcdef MOTE_URL=https://playground.motelang.com MOTE_DATA="$out/data" exec bun server/main.js --port 7164 >"$out/back.out" 2>"$out/back.log") &
  pid=$!
  ready "$pid" 7164
  VIOLATIONS=1 node "$here/real.mjs" http://localhost:7164/ "$here/playground.real.mjs" > "$out/run.out" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  grep -v '^refused by the policy' "$out/run.out" > "$out/run.got"
  grep -v '^what the back end logged' "$here/expect/real_pg_playground.txt" > "$out/run.want"
  echo "the playground's run: $(grep -c . "$out/run.got") line(s), $(diff "$out/run.want" "$out/run.got" | grep -c '^[<>]') not as without the policy"
  diff "$out/run.want" "$out/run.got" | grep '^[<>]' | cut -c1-200
  grep '^refused by the policy' "$out/run.out" | cut -c1-260
}

# A page sent at a route's own path under the strict policy (tests/share, built with
# `policy=strict`): where routes are after `#` the back end puts a `<base>` and a line of script
# at the head of such a page, and both stand under that page's policy. The browser's part of
# `real_share`, which is to say what it says without the policy, with nothing refused. Port 7169.
real_policy_share() {
  out="$here/out"
  rm -rf "$out/policy_share-src" "$out/policy_share" "$out/policy_share-data"
  mkdir -p "$out/policy_share-src"
  cp "$here/share/app.mote" "$here/share/share.png" "$here/share/pricing.png" "$out/policy_share-src/"
  sed -i.bak -E 's/^(app "Shop" .*)$/\1 policy=strict/' "$out/policy_share-src/app.mote"
  "$mote" build "$out/policy_share-src/app.mote" --out "$out/policy_share" >/dev/null
  taken 7169 && return
  (cd "$out/policy_share" && MOTE_DATA="$out/policy_share-data" exec bun server/main.js --port 7169 >/dev/null 2>&1) &
  pid=$!
  ready "$pid" 7169
  for p in / /pricing; do
    echo "$p: $(curl -s -D - "http://localhost:7169$p" | tr -d '\r' | awk 'BEGIN{h=1} h&&tolower($0)~/^content-security-policy:/{n=gsub(/sha256-/,"");print n" hashes in the header; base-uri " ($0~/base-uri .self./?"self":"none")} /^$/{h=0}') $(curl -s "http://localhost:7169$p" | grep -c '<base href="./"><script>history.replaceState') line(s) of the back end's own at its head"
  done
  VIOLATIONS=1 node "$here/real.mjs" http://localhost:7169/pricing "$here/share.page.mjs" > "$out/policy_share.out" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  grep -v '^refused by the policy' "$out/policy_share.out" | sed 's/localhost:7169/localhost:5971/g' > "$out/policy_share.got"
  sed -n '/^-- the page, in a browser$/,$p' "$here/expect/real_share.txt" | sed 1d > "$out/policy_share.want"
  echo "the page in a browser: $(grep -c . "$out/policy_share.got") line(s), $(diff "$out/policy_share.want" "$out/policy_share.got" | grep -c '^[<>]') not as without the policy"
  diff "$out/policy_share.want" "$out/policy_share.got" | grep '^[<>]' | cut -c1-200
  grep '^refused by the policy' "$out/policy_share.out" | cut -c1-240
}

# Large files a piece at a time (tests/bigfiles/app.mote): a .zip of about 3 GB (BIGFILES_GB)
# holding an .mbox, made here by tests/bigfiles_make.mjs into a folder of its own under out/,
# read a message at a time with the tab's memory watched, across a reload; a private file read
# in a worker; a .tgz; the page's own files; a part of a file sent; the screen kept on. The
# files are deleted when the run ends, however it ends; a disk with less than 8 GB free is
# not written to. What the memory came to, in numbers: out/bigfiles-memory.txt.
real_bigfiles() {
  out="$here/out"
  files="$out/bigfiles-files"
  rm -rf "$out/bigfiles" "$out/bigfiles-data" "$files"
  free=$(df -k "$out" | awk 'NR==2 {print $4}')
  if [ "$free" -lt 8388608 ]; then
    echo "refused: $((free / 1048576)) GB free on the disk, and this run wants 8"
    return
  fi
  echo "-- the back end's, in mote test"
  "$mote" test "$here/bigfiles_server/app.mote" 2>&1
  echo "-- in a browser"
  trap 'rm -rf "$files"' EXIT INT TERM
  node "$here/bigfiles_make.mjs" "$files" "${BIGFILES_GB:-3}" >/dev/null || echo "the files could not be made"
  "$mote" build "$here/bigfiles/app.mote" --out "$out/bigfiles" >/dev/null || echo "the build failed"
  taken 8180 && return
  (cd "$out/bigfiles" && MOTE_DATA="$out/bigfiles-data" exec bun server/main.js --port 8180 >"$out/bigfiles.log" 2>&1) &
  pid=$!
  ready "$pid" 8180
  BIGFILES_DIR="$files" BIGFILES_REPORT="$out/bigfiles-memory.txt" node "$here/real.mjs" http://localhost:8180/ "$here/bigfiles.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  rm -rf "$files"
  trap - EXIT INT TERM
}

# What the build writes, run in a browser and Bun (tests/built_whole/app.mote, on 8540): a `fail`
# whose words wait for the back end, in an action and in a `server fn`; keys, a hash of pieces of
# bytes, base32 and base64url on a page with no worker; fns nothing calls, which leave nothing the
# page calls.
real_built_whole() {
  out="$here/out"
  rm -rf "$out/built_whole" "$out/built_whole-data"
  "$mote" build "$here/built_whole/app.mote" --out "$out/built_whole" >/dev/null || echo "the build failed"
  echo "WK in the page: $(grep -c 'WK(' "$out/built_whole/index.html"), MWS: $(grep -c 'MWS(' "$out/built_whole/index.html")"
  if ! taken 8540; then
    (cd "$out/built_whole" && MOTE_DATA="$out/built_whole-data" exec bun server/main.js --port 8540 >"$out/built_whole.log" 2>&1) &
    pid=$!
    ready "$pid" 8540
    node "$here/real.mjs" http://localhost:8540/ "$here/built_whole.real.mjs" 2>&1
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
    rm -rf "$out/built_whole-data"
  fi
}

# Every program of the repository (tests/**/app.mote, examples, the docs' whole programs) built
# both ways, and every script of every build read by Node: tests/built_js.sh. It prints only
# what is wrong; what it counted is in tests/out/built_js/report.txt. (About two minutes.)
real_built_js() {
  MOTE_BIN="$mote" "$here/built_js.sh" "$here/out/built_js"
}

# The mail extension's library in a program with a page (tests/mail_page/app.mote, on 8541): the
# sending part, the parser and the checks of who sent a message, with a page whose state is a
# list; the page parses a message itself and in a worker.
real_mail_page() {
  out="$here/out"
  src="$out/mail_page-src"
  rm -rf "$src" "$out/mail_page" "$out/mail_page-data"
  mkdir -p "$src"
  cp -R "$here/mail_page/." "$src/"
  printf '[packages]\nmail = "%s"\n' "$here/../extensions/mail" > "$src/mote.toml"
  "$mote" build "$src/app.mote" --out "$out/mail_page" >/dev/null || "$mote" check "$src/app.mote" 2>&1 | sed "s|$src/||; s|$here/../||"
  taken 8541 && return
  (cd "$out/mail_page" && MOTE_DATA="$out/mail_page-data" exec bun server/main.js --port 8541 >"$out/mail_page.log" 2>&1) &
  pid=$!
  ready "$pid" 8541
  node "$here/real.mjs" http://localhost:8541/ "$here/mail_page.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  rm -rf "$out/mail_page-data"
}

# The mail extension's library (extensions/mail: parse.mote, mbox.mote, …): its own tests
# (`mote test` of tests/mail_lib/unit.mote), then a page on 8260 that parses one message on the
# page, in a worker and on the back end to the same structure, and reads an mbox of 5 GB (1 GB
# when the disk has less than 12 GB free; MAIL_LIB_GB says another) in a worker, every message
# parsed, its memory watched (the numbers: tests/out/mail_lib-memory.txt). The mbox is made for
# the run and deleted after it. MOTE_TEST_SIZE=quick makes it 1 GB (what is printed is the same:
# every message read, the memory flat; what is not shown is that it stays flat for 5).
real_mail_lib() {
  out="$here/out"
  src="$out/mail_lib-src"
  files="$out/mail_lib-files"
  rm -rf "$src" "$out/mail_lib" "$out/mail_lib-data" "$files"
  mkdir -p "$src"
  cp -R "$here/mail_lib/." "$src/"
  printf '[packages]\nmail = "%s"\n' "$here/../extensions/mail" > "$src/mote.toml"
  echo "-- mote test (the library's own tests)"
  "$mote" test "$src/unit.mote" 2>&1
  echo "  (exit $?)"
  "$mote" build "$src/app.mote" --out "$out/mail_lib" >/dev/null || echo "the build failed"
  taken 8260 && return
  free=$(df -k "$out" | awk 'NR==2 {print $4}')
  gb=5
  if [ "$free" -lt 12582912 ] || [ "${MOTE_TEST_SIZE:-full}" = quick ]; then gb=1; fi
  gb=${MAIL_LIB_GB:-$gb}
  trap 'rm -rf "$files"' EXIT INT TERM
  node "$here/mail_lib_make.mjs" "$files" "$gb" >"$out/mail_lib-make.txt" || echo "the mbox could not be made"
  (cd "$out/mail_lib" && MOTE_DATA="$out/mail_lib-data" exec bun server/main.js --port 8260 >"$out/mail_lib.log" 2>&1) &
  pid=$!
  ready "$pid" 8260
  MAIL_LIB_DIR="$files" MAIL_LIB_REPORT="$out/mail_lib-memory.txt" node "$here/real.mjs" http://localhost:8260/ "$here/mail_lib.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  rm -rf "$files" "$out/mail_lib-data"
  trap - EXIT INT TERM
  echo "faults: $(grep -c '"msg":"fault"' "$out/mail_lib.log")"
}

# The legacy multi-byte character sets (Shift_JIS, EUC-JP, ISO-2022-JP, GBK, gb18030, Big5,
# EUC-KR): every code point each index maps and some hundreds of thousands of malformed records,
# read by `b.text` on the page, in a worker and by the back end (the charsets battery in all
# three), held to the standard's index and to each other; then to the browser's own TextDecoder,
# record by record. The corpora are made from the WHATWG index files, fetched at a pinned commit
# with their SHA-256s checked (tests/charsets_make.mjs; a failed fetch fails the run). Also: a
# program whose labels are all written out and none of these builds with no battery at all.
real_charsets() {
  out="$here/out"
  rm -rf "$out/charsets" "$out/charsets-data" "$out/charsets-latin"
  "$mote" build "$here/charsets/app.mote" --out "$out/charsets" >/dev/null || echo "the build failed"
  node "$here/charsets_make.mjs" "$out/charsets/corpus" >/dev/null || { echo "the corpora could not be made"; return; }
  # (A program that reads only sets it names, none of them multi-byte: nothing of the battery.)
  mkdir -p "$out/charsets-latin-src"
  printf 'app "Latin"\nstate b = bytes.of([233])\ntext (b.text("latin1") else "?")\ntext (b.text("koi8-r") else "?")\n' > "$out/charsets-latin-src/app.mote"
  "$mote" build "$out/charsets-latin-src/app.mote" --out "$out/charsets-latin" >/dev/null || echo "the second build failed"
  echo "a program that names only single-byte sets: battery files $(ls "$out/charsets-latin/assets" 2>/dev/null | grep -c charsets), CSW in its page $(grep -c CSW "$out/charsets-latin/index.html")"
  taken 8340 && return
  (cd "$out/charsets" && MOTE_DATA="$out/charsets-data" exec bun server/main.js --port 8340 >"$out/charsets.log" 2>&1) &
  pid=$!
  for _ in $(seq 1 50); do curl -fs http://localhost:8340/ >/dev/null 2>&1 && break; sleep 0.1; done
  CHARSETS_DIR="$out/charsets" node "$here/real.mjs" http://localhost:8340/ "$here/charsets.real.mjs" 2>&1
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  rm -rf "$out/charsets/corpus" "$out/charsets-data" "$out/charsets-latin-src"
  echo "faults: $(grep -c '"msg":"fault"' "$out/charsets.log")"
}

# The mail extension's SMTP server (extensions/mail/server.mote) on `server listen`: SMTP on 8261,
# the program's routes on 8262; tests/mail_server.drive.mjs talks to it with raw sockets and
# through the extension's own SMTP client (STARTTLS to a certificate made for the run).
real_mail_server() {
  out="$here/out"
  src="$out/mail_server-src"
  rm -rf "$src" "$out/mail_server" "$out/mail_server-data" "$out/mail_server-tls"
  for p in 8261 8262; do taken $p && return; done
  mkdir -p "$src" "$out/mail_server-tls"
  cp -R "$here/mail_server/." "$src/"
  printf '[packages]\nmail = "%s"\n' "$here/../extensions/mail" > "$src/mote.toml"
  "$mote" build "$src/app.mote" --out "$out/mail_server" >/dev/null || echo "the build failed"
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout "$out/mail_server-tls/key.pem" \
    -out "$out/mail_server-tls/cert.pem" -days 1 -subj "/CN=mx.test" -addext "subjectAltName=DNS:mx.test" >/dev/null 2>&1 || echo "openssl made no certificate"
  (cd "$out/mail_server" && exec env SMTP_PORT=8261 SMTP_NAME=mx.test SMTP_MAX=100000 CERT_FILE="$out/mail_server-tls/cert.pem" KEY_FILE="$out/mail_server-tls/key.pem" \
    MAIL_PROVIDER=smtp MAIL_SMTP="smtp://mx.test:8261?addr=127.0.0.1&helo=client.test" MAIL_SMTP_CA="$(cat "$out/mail_server-tls/cert.pem")" MAIL_FROM="Shop <shop@sender.example>" \
    MOTE_DATA="$out/mail_server-data" bun server/main.js --port 8262 >"$out/mail_server.log" 2>&1) &
  app=$!
  for _ in $(seq 1 50); do [ "$(grep -c '"msg":"listening"' "$out/mail_server.log" 2>/dev/null)" -ge 2 ] && break; sleep 0.1; done
  node "$here/mail_server.drive.mjs" 8261 http://localhost:8262 "$out/mail_server-tls/cert.pem" 2>&1 | cut -c1-400
  kill $app 2>/dev/null
  wait $app 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/mail_server.log")"
  grep '"msg":"fault"' "$out/mail_server.log" | cut -c1-300
  echo "the key's text in the log: $(grep -c 'PRIVATE KEY' "$out/mail_server.log")"
  rm -rf "$out/mail_server-tls" "$out/mail_server-data"
}

# The SMTP server's spool (extensions/mail/server.mote, `smtpSpool`) and sealed files
# (`fs.writer(path, {seal})`, `fs.open(path, {seal})`): first the sealed files' own tests
# (tests/sealed/app.mote, `mote test`); then tests/mail_spool/app.mote run three times, SMTP on
# 8360 and its routes on 8361, DNS for its DKIM key from a stand-in on 8362 (UDP): sealed with the
# program's key, sealed with a key of each message's own, and in memory with SIZE just over
# 20 MB. tests/mail_spool.drive.mjs sends 20 MB by DATA and 3 MB by BDAT in each, scanning the
# data folder for the body in the clear the while.
real_mail_spool() {
  out="$here/out"
  src="$out/mail_spool-src"
  rm -rf "$src" "$out/mail_spool" "$out/mail_spool-data"
  echo "-- sealed files, in mote test"
  "$mote" test "$here/sealed/app.mote" 2>&1
  for p in 8360 8361; do taken $p && return; done
  mkdir -p "$src"
  cp -R "$here/mail_spool/." "$src/"
  printf '[packages]\nmail = "%s"\n' "$here/../extensions/mail" > "$src/mote.toml"
  "$mote" build "$src/app.mote" --out "$out/mail_spool" >/dev/null || echo "the build failed"
  node "$here/dns_standin.mjs" 8362 "$here/mail_spool/dns.json" >/dev/null 2>&1 &
  dns=$!
  key=$(node -e 'console.log(require("crypto").randomBytes(32).toString("hex"))')
  for run in "sealed $key 26214400" "sealed-own - 26214400" "memory - 21000000"; do
    set -- $run
    spool=${1%-own}
    k=$2
    [ "$k" = "-" ] && k=""
    rm -rf "$out/mail_spool-data"
    (cd "$out/mail_spool" && exec env SMTP_PORT=8360 SMTP_NAME=mx.test SMTP_TLS=off SMTP_MAX="$3" SMTP_SPOOL="$spool" SPOOL_KEY="$k" DNS_PORT=8362 \
      MOTE_DATA="$out/mail_spool-data" bun server/main.js --port 8361 >"$out/mail_spool-$1.log" 2>&1) &
    app=$!
    for _ in $(seq 1 50); do [ "$(grep -c '"msg":"listening"' "$out/mail_spool-$1.log" 2>/dev/null)" -ge 2 ] && break; sleep 0.1; done
    node "$here/mail_spool.drive.mjs" 8360 http://localhost:8361 "$out/mail_spool-data" "$1" "$k" 2>&1 | cut -c1-400
    kill $app 2>/dev/null
    wait $app 2>/dev/null
    echo "faults: $(grep -c '"msg":"fault"' "$out/mail_spool-$1.log")"
    grep '"msg":"fault"' "$out/mail_spool-$1.log" | cut -c1-300
    [ -n "$k" ] && echo "the key in the log: $(grep -c "$k" "$out/mail_spool-$1.log")"
    rm -rf "$out/mail_spool-data"
  done
  kill $dns 2>/dev/null
  wait $dns 2>/dev/null
}

# Sending to the world (extensions/mail/deliver.mote): a program with three SMTP servers of its
# own on loopback (8263 with STARTTLS, 8264 that turns all away, 8267 with none), its routes on
# 8265, DNS from a stand-in on 8266 (UDP) answering from tests/mail_deliver/dns.json; driven by
# tests/mail_deliver.drive.mjs.
real_mail_deliver() {
  out="$here/out"
  src="$out/mail_deliver-src"
  rm -rf "$src" "$out/mail_deliver" "$out/mail_deliver-data" "$out/mail_deliver-tls"
  for p in 8263 8264 8265 8267; do taken $p && return; done
  mkdir -p "$src" "$out/mail_deliver-tls"
  cp -R "$here/mail_deliver/." "$src/"
  printf '[packages]\nmail = "%s"\n' "$here/../extensions/mail" > "$src/mote.toml"
  "$mote" build "$src/app.mote" --out "$out/mail_deliver" >/dev/null || echo "the build failed"
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout "$out/mail_deliver-tls/key.pem" \
    -out "$out/mail_deliver-tls/cert.pem" -days 1 -subj "/CN=mx1.dest.test" -addext "subjectAltName=DNS:mx1.dest.test" >/dev/null 2>&1 || echo "openssl made no certificate"
  node "$here/dns_standin.mjs" 8266 "$here/mail_deliver/dns.json" >/dev/null 2>&1 &
  dns=$!
  (cd "$out/mail_deliver" && exec env MX1_PORT=8263 MX2_PORT=8264 MX3_PORT=8267 HTTP_PORT=8265 DNS_PORT=8266 MAIL_RETRY=1500,1500 \
    CERT_FILE="$out/mail_deliver-tls/cert.pem" KEY_FILE="$out/mail_deliver-tls/key.pem" CA="$(cat "$out/mail_deliver-tls/cert.pem")" \
    MOTE_DATA="$out/mail_deliver-data" bun server/main.js --port 8265 >"$out/mail_deliver.log" 2>&1) &
  app=$!
  for _ in $(seq 1 50); do [ "$(grep -c '"msg":"listening"' "$out/mail_deliver.log" 2>/dev/null)" -ge 4 ] && break; sleep 0.1; done
  node "$here/mail_deliver.drive.mjs" http://localhost:8265 2>&1 | cut -c1-500
  kill $app $dns 2>/dev/null
  wait $app $dns 2>/dev/null
  echo "faults: $(grep -c '"msg":"fault"' "$out/mail_deliver.log")"
  grep '"msg":"fault"' "$out/mail_deliver.log" | cut -c1-300
  rm -rf "$out/mail_deliver-tls" "$out/mail_deliver-data"
}

# The mail queue's message kept as a stored file (extensions/mail/deliver.mote), against
# tests/mail_deliver/app.mote (tests/mail_handover.mjs): a row queued as a build before stored files
# queued it, carried as the back end starts again (A on 8490, its servers 8491-8493, DNS 8488);
# then two back ends at one Postgres (8486) and one stand-in object store (8487): A queues a
# message whose first try is deferred and is stopped, and B (8494, its servers 8495-8497), with
# an empty data folder, takes the next try and delivers it.
real_mail_handover() {
  . "$here/pg_cluster.sh"
  out="$here/out"
  for p in 8486 8487 8488 8490 8491 8492 8493 8494 8495 8496 8497; do taken $p && return; done
  src="$out/mail_handover-src"
  rm -rf "$out/mail_handover" "$out/mail_handover-"* "$out/pg-mail"
  mkdir -p "$src" "$out/mail_handover-tls"
  cp -R "$here/mail_deliver/." "$src/"
  printf '[packages]\nmail = "%s"\n' "$here/../extensions/mail" > "$src/mote.toml"
  "$mote" build "$src/app.mote" --out "$out/mail_handover" >/dev/null || { echo "the build failed"; return; }
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout "$out/mail_handover-tls/key.pem" \
    -out "$out/mail_handover-tls/cert.pem" -days 1 -subj "/CN=mx1.dest.test" -addext "subjectAltName=DNS:mx1.dest.test" >/dev/null 2>&1 || echo "openssl made no certificate"
  node "$here/dns_standin.mjs" 8488 "$here/mail_deliver/dns.json" >/dev/null 2>&1 &
  dns=$!
  # (One back end: its four listeners up.)
  start() {
    name=$1; port=$2; shift 2
    cat "$out/mail_handover-$name.log" >>"$out/mail_handover-all.log" 2>/dev/null
    : >"$out/mail_handover-$name.log"
    (cd "$out/mail_handover" && exec env CERT_FILE="$out/mail_handover-tls/cert.pem" KEY_FILE="$out/mail_handover-tls/key.pem" CA="$(cat "$out/mail_handover-tls/cert.pem")" \
      DNS_PORT=8488 MAIL_RETRY=2500,2500,2500 "$@" bun server/main.js --port $port >>"$out/mail_handover-$name.log" 2>&1) &
    eval "pid_$name=\$!"
    for _ in $(seq 1 100); do [ "$(grep -c '"msg":"listening"' "$out/mail_handover-$name.log" 2>/dev/null)" -ge 4 ] && break; sleep 0.1; done
  }
  stop() { eval "kill \$pid_$1"; eval "wait \$pid_$1" 2>/dev/null; }
  echo "-- a message queued before stored files, carried as the back end starts again"
  a="MX1_PORT=8491 MX2_PORT=8492 MX3_PORT=8493 HTTP_PORT=8490"
  start a 8490 $a MOTE_DATA="$out/mail_handover-a1"
  stop a
  bun "$here/mail_handover.mjs" old "$out/mail_handover-a1"
  start a 8490 $a MOTE_DATA="$out/mail_handover-a1"
  bun "$here/mail_handover.mjs" upgraded http://localhost:8490 "$out/mail_handover-a1"
  echo "the block that carried it ran: $(grep -c '"msg":"migrated".*queued messages kept as stored files' "$out/mail_handover-a.log")"
  stop a
  echo "-- two back ends at one database and one store: the next try taken by the other"
  trap 'kill $dns $standin 2>/dev/null; pg_down "$out/pg-mail"' EXIT
  pg_up "$out/pg-mail" 8486 || return
  "$PG_BIN/psql" -q -h 127.0.0.1 -p 8486 -U mote -d postgres -c "create database mail"
  S3_LIKE_R2=1 node "$here/svc_standin.mjs" s3 8487 >/dev/null 2>&1 &
  standin=$!
  listening $standin 8487
  shared="MOTE_SQL=postgres://mote@127.0.0.1:8486/mail?sslmode=disable MOTE_FILES=s3://shop/mail?endpoint=http://localhost:8487 MOTE_FILES_KEY_ID=standin-key-id MOTE_FILES_SECRET=standin-secret-0123456789"
  start a 8490 $a $shared MOTE_DATA="$out/mail_handover-a2"
  bun "$here/mail_handover.mjs" queue http://localhost:8490
  echo "the message, in the store: $(curl -s http://localhost:8487/_s3/keys | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>console.log(JSON.parse(t).keys.length))') file(s)"
  stop a
  start b 8494 MX1_PORT=8495 MX2_PORT=8496 MX3_PORT=8497 HTTP_PORT=8494 $shared MOTE_DATA="$out/mail_handover-b"
  bun "$here/mail_handover.mjs" taken http://localhost:8494
  echo "the message, in the store once delivered: $(curl -s http://localhost:8487/_s3/keys | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>console.log(JSON.parse(t).keys.length))') file(s)"
  stop b
  echo "faults: $(cat "$out"/mail_handover-*.log | grep -c '"msg":"fault"'); a back end that did not start: $(cat "$out"/mail_handover-*.log | grep -c '^mote:')"
  kill $dns $standin 2>/dev/null; wait $dns $standin 2>/dev/null
  pg_down "$out/pg-mail"
  rm -rf "$out/mail_handover" "$out/mail_handover-"* "$out/pg-mail"
}

# Which to run: every one, or only those named (`tests/all.sh real_boxes counter`,
# `tests/all.sh --accept real_kit`), or those a change since a git ref touches
# (`tests/all.sh --affected main`: tests/entries.mjs reads what each entry builds and drives).
# `-j N` runs N at once (tests/parallel.mjs): two that share a port or a folder never together.
# `TIMES=<file>` appends `name seconds status` for each run. Each entry runs under a time
# limit (`limit` below; MOTE_TEST_LIMIT seconds, 900 unsaid): one past it is stopped, TIMEOUT.
accept=0
jobs=1
affected=""
one=0
wanted=""
while [ $# -gt 0 ]; do
  case $1 in
    --accept) accept=1 ;;
    -j) jobs=${2:-1}; shift ;;
    -j*) jobs=${1#-j} ;;
    --affected) affected=${2:-}; shift ;;
    --affected=*) affected=${1#--affected=} ;;
    # (One entry, run by tests/parallel.mjs: the compiler and the ports are its.)
    --one) one=1 ;;
    -*) echo "all.sh: no option $1 (--accept, -j N, --affected <git-ref>)" >&2; exit 2 ;;
    *) wanted="$wanted $1" ;;
  esac
  shift
done
case $jobs in ''|*[!0-9]*|0) echo "all.sh: -j takes a number" >&2; exit 2 ;; esac
# (TIMES is the runner's, not the entries': a driver may read a TIMES of its own. The runs of -j are given it as MOTE_TEST_TIMES.)
times_file=${TIMES:-${MOTE_TEST_TIMES:-}}
unset TIMES
[ -n "$times_file" ] && export MOTE_TEST_TIMES="$times_file"
if [ -n "$affected" ]; then
  picked=$(node "$here/entries.mjs" affected "$affected") || exit 2
  if [ -z "$picked" ]; then echo "nothing that tests/all.sh runs is touched by the changes since $affected"; exit 0; fi
  wanted="$wanted $(echo $picked)"
  echo "since $affected: $(echo $picked | wc -w | tr -d ' ') entries ($(echo $picked | cut -c1-200)…)"
fi
# What runs, in order: the .drive.html pages, then every `real_<name>()` above as written.
all=""
for drive in "$here"/*.drive.html $(grep -o '^real_[a-z0-9_]*()' "$0" | tr -d '()'); do
  case $drive in real_*) name=$drive ;; *) name=$(basename "$drive" .drive.html) ;; esac
  if [ -n "$wanted" ]; then
    case " $wanted " in *" $name "*) ;; *) continue ;; esac
  fi
  all="$all $name"
done
for w in $wanted; do
  case " $all " in *" $w "*) ;; *) echo "all.sh: no entry called $w" >&2; exit 2 ;; esac
done
count=$(echo $all | wc -w | tr -d ' ')

# The compiler. MOTE_BIN is used as it is (MOTE_RUNTIME, if set, is the runtime folder it reads
# instead of the one built into it). Otherwise compiler/target/release/mote when it is up to date:
# nothing it was built from (target/release/mote.d lists it: the compiler's sources, the runtime,
# the batteries, the kit, the icons) is newer than it. When it is not, a run of more than ten
# entries builds it (a minute once; then each program builds two to four times faster than with
# a debug compiler), and a run of ten or fewer builds the debug one, as quick to make as it is
# slow to use. MOTE_PROFILE=release or debug says which instead.
if [ -z "$mote" ]; then
  rel="$here/../compiler/target/release/mote"
  profile=${MOTE_PROFILE:-}
  if [ -z "$profile" ]; then
    if [ -x "$rel" ] && [ -f "$rel.d" ] && [ -z "$(find $(sed 's/^[^:]*: //; s/\\ /?/g' "$rel.d") -newer "$rel" -type f 2>/dev/null | head -1)" ]; then
      profile=fresh
    elif [ "$count" -gt 10 ]; then profile=release
    else profile=debug
    fi
  fi
  case $profile in
    fresh) mote=$rel ;;
    release) (cd "$here/../compiler" && cargo build --release --quiet) || exit 1; mote=$rel ;;
    *) (cd "$here/../compiler" && cargo build --quiet) || exit 1; mote="$here/../compiler/target/debug/mote" ;;
  esac
fi
# (tests/browser.sh and the drivers that build use the same one.)
export MOTE_BIN="$mote"

# Locks. A lock is a folder holding the pid of the run that made it; one whose run is gone is
# taken over. One run of an entry at a time in this checkout (tests/out/.locks/<name>: two at once
# would trample its folders under out/), and one run on a port at a time on this machine, whatever
# checkout it is from or what TMPDIR it has (/tmp/mote-test-ports/<port>).
portlocks=/tmp/mote-test-ports
mkdir -p "$here/out/.locks" "$portlocks" 2>/dev/null
chmod 1777 "$portlocks" 2>/dev/null
take_lock() {
  if mkdir "$1" 2>/dev/null; then echo $$ > "$1/pid"; return 0; fi
  lockpid=$(cat "$1/pid" 2>/dev/null)
  # (No pid yet: it is being made, or it was left by an older runner; an hour old, it is stale.)
  if { [ -n "$lockpid" ] && ! kill -0 "$lockpid" 2>/dev/null; } || [ -n "$(find "$1" -maxdepth 0 -mmin +60 2>/dev/null)" ]; then
    rm -rf "$1"
    mkdir "$1" 2>/dev/null && { echo $$ > "$1/pid"; return 0; }
  fi
  return 1
}
held=""
release_held() {
  for l in $held; do rm -rf "$l"; done
  held=""
}
trap 'release_held' EXIT
trap 'release_held; exit 130' INT TERM
# The ports each entry uses (tests/entries.mjs reads them off this file and the drivers), once a run.
if [ -z "${MOTE_TEST_PORTS:-}" ] || [ ! -f "$MOTE_TEST_PORTS" ]; then
  MOTE_TEST_PORTS="$here/out/.ports"
  node "$here/entries.mjs" ports > "$MOTE_TEST_PORTS.$$" && mv "$MOTE_TEST_PORTS.$$" "$MOTE_TEST_PORTS"
fi
export MOTE_TEST_PORTS
# (And those it surely listens on or talks to: held by another program when it starts, it is not run.)
if [ -z "${MOTE_TEST_SURE:-}" ] || [ ! -f "$MOTE_TEST_SURE" ]; then
  MOTE_TEST_SURE="$here/out/.ports-sure"
  node "$here/entries.mjs" sure > "$MOTE_TEST_SURE.$$" && mv "$MOTE_TEST_SURE.$$" "$MOTE_TEST_SURE"
fi
export MOTE_TEST_SURE
# `held name`: the first port the entry surely uses that another program holds, said as
# `port 4877 held by pid 56488 (mote, cwd …)`; false when none is. Its locks are this run's by
# then, so whatever holds one is not; one that is still going away is given three seconds.
held() {
  for p in $(sed -n "s/^$1 //p" "$MOTE_TEST_SURE"); do
    tries=0
    while who=$(holder "$p"); do
      tries=$((tries + 1))
      if [ $tries -ge 30 ]; then echo "port $p held by pid $who"; return 0; fi
      sleep 0.1
    done
  done
  return 1
}
# `acquire name`: the entry's lock and its ports' all at once, or none and wait (in order, so two
# runs that want the same two never hold one each).
acquire() {
  waited=0
  while :; do
    got=""
    ok=1
    for l in "$here/out/.locks/$1" $(sed -n "s/^$1 //p" "$MOTE_TEST_PORTS" | tr ' ' '\n' | sort -n | sed "s|^|$portlocks/|"); do
      if take_lock "$l"; then got="$got $l"; else ok=0; break; fi
    done
    if [ $ok = 1 ]; then held=$got; return; fi
    for l in $got; do rm -rf "$l"; done
    # (Who held it when it was tried: by the time this is said, it may be gone.)
    if [ $waited = 0 ]; then echo "($1 waits for $l, held by pid ${lockpid:-unknown}$( [ -n "${lockpid:-}" ] && ps -o comm= -p "$lockpid" 2>/dev/null | sed 's|.*/| |'))" >&2; fi
    waited=$((waited + 1))
    sleep 1
  done
}
now() { perl -MTime::HiRes=time -e 'printf "%.1f", time' 2>/dev/null || date +%s; }
# `limit name`: how many seconds an entry may run before it is stopped: MOTE_TEST_LIMIT (900, a
# quarter of an hour, unsaid), or three times as long as it last took (tests/out/.times) when
# that is longer: real_bigfiles, real_mail_lib, real_kitall and real_policy_kit take minutes.
limit() {
  base=${MOTE_TEST_LIMIT:-900}
  case $base in ''|*[!0-9]*|0) base=900 ;; esac
  last=$(awk -v n="$1" '$1 == n && $3 != "TIMEOUT" && $3 != "skip" { t = $2 } END { print t + 0 }' "$here/out/.times" 2>/dev/null)
  awk -v b="$base" -v l="${last:-0}" 'BEGIN { x = int(l * 3 + 0.5); print (x > b ? x : b) }'
}
# `stop_tree pid signal`: the process and everything it started, children first.
stop_tree() {
  for c in $(pgrep -P "$1" 2>/dev/null); do stop_tree "$c" "$2"; done
  kill "-${2:-TERM}" "$1" 2>/dev/null
}
# `watch_entry seconds`: started beside an entry, which writes the pid of its shell to $run_pid as
# it starts; if it is still running after that many seconds, it is stopped with every process it
# started (asked to, then made to five seconds later), and the file $timed_out says so. (The
# entry runs as it always has, in the shell of `got=$(…)`: the watch is no process of its.)
watch_entry() {
  trap 'kill $nap 2>/dev/null; exit 0' TERM
  sleep "$1" &
  nap=$!
  wait $nap
  run=$(cat "$run_pid" 2>/dev/null)
  [ -n "$run" ] && kill -0 "$run" 2>/dev/null || exit 0
  : > "$timed_out"
  stop_tree "$run" TERM
  for _ in $(seq 1 50); do kill -0 "$run" 2>/dev/null || exit 0; sleep 0.1; done
  stop_tree "$run" KILL
}

if [ "$jobs" -gt 1 ] && [ "$count" -gt 1 ] && [ $one = 0 ]; then
  trap - EXIT INT TERM
  set -- $all
  [ $accept = 1 ] && set -- --accept "$@"
  exec node "$here/parallel.mjs" -j "$jobs" "$@"
fi

started=$(now)
failed=0
skipped=0
for name in $all; do
  acquire "$name"
  # Not run when another program holds a port of its: its driver would drive that program.
  # A skip is not a failure, unless STRICT_PORTS=1.
  if why=$(held "$name"); then
    release_held
    printf '%-6s %-28s %s\n' skip "$name" "$why"
    skipped=$((skipped + 1))
    [ "${STRICT_PORTS:-0}" = 1 ] && fail=1
    [ -n "$times_file" ] && echo "$name 0 skip" >> "$times_file"
    continue
  fi
  t0=$(now)
  # (Run with a time limit: one that hangs is stopped, every process of it, and its locks let go.)
  most=$(limit "$name")
  timed_out="$here/out/.timeout-$$"
  run_pid="$here/out/.run-$$"
  rm -f "$timed_out" "$run_pid"
  watch_entry "$most" >/dev/null 2>&1 &
  watcher=$!
  case $name in
    real_*) got=$(sh -c 'echo $PPID' > "$run_pid"; $name 2>&1) ;;
    *) got=$(sh -c 'echo $PPID' > "$run_pid"; "$here/browser.sh" "$name" 2>&1) ;;
  esac
  kill $watcher 2>/dev/null
  wait $watcher 2>/dev/null
  rm -f "$run_pid"
  case $name in
    # (One kit check reads "tomorrow" as a date, which is a different one every day: the day is not what is tested.)
    # (And a fault is told with the id its call had, which is a new one every time.)
    real_*) got=$(printf '%s\n' "$got" | sed -E 's/("tomorrow" is read as )[0-9]{4}-[0-9]{2}-[0-9]{2}/\1<the day after today>/; s/\(id [0-9a-f]{24}\)/(id <of the call>)/g') ;;
  esac
  secs=$(echo "$(now) $t0" | awk '{printf "%.1f", $1 - $2}')
  release_held
  if [ -f "$timed_out" ]; then
    rm -f "$timed_out"
    fail=1
    failed=$((failed + 1))
    printf 'TIMEOUT %-28s %6s s\n' "$name" "$most"
    printf '%s\n' "$got" | tail -20 | sed 's/^/  /'
    [ -n "$times_file" ] && echo "$name $secs TIMEOUT" >> "$times_file"
    echo "$name $secs TIMEOUT" >> "$here/out/.times"
    continue
  fi
  if [ $accept = 1 ]; then
    printf '%s\n' "$got" > "$here/expect/$name.txt"
    status=wrote
  elif [ "$got" = "$(cat "$here/expect/$name.txt" 2>/dev/null)" ]; then
    status=ok
  else
    status=FAILED
    fail=1
    failed=$((failed + 1))
  fi
  printf '%-6s %-28s %6s s\n' "$status" "$name" "$secs"
  [ $status = FAILED ] && printf '%s\n' "$got" | diff "$here/expect/$name.txt" - | sed 's/^/  /'
  [ -n "$times_file" ] && echo "$name $secs $status" >> "$times_file"
  echo "$name $secs $status" >> "$here/out/.times"
done
if [ "$count" -gt 1 ]; then
  echo "$count entries, $failed failed, $skipped skipped (a port held), $(echo "$(now) $started" | awk '{s = $1 - $2; printf "%.1f s (%d:%02d)", s, s / 60, s % 60}')"
fi
exit $fail
