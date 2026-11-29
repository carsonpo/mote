#!/bin/sh
# The five Conduits side by side, each reading the one API (api/server.ts), measured in the same Chrome. Run
# prepare.sh first, with the same CONDUIT_WORK and SOFTBENCH. Then this:
#
#   1. starts the API (Bun) on 6100;
#   2. serves each app as it is meant to be served:
#        Mote      bun mote-dist/server/main.js              6101   its own back end: draws each page, gzip
#        Exact     bun exact.mjs serve dist                  6102   its own server: renders, keeps 60 s, brotli
#        React     bun react/serve.ts dist                   6103   a static host: brotli and gzip made ahead
#        Next.js   next start                                6104   Node: renders each request, gzip
#        SvelteKit node server.js (adapter-node)             6105   Node: renders each request, brotli and gzip
#   3. measures each (measure.mjs, through tests/real.mjs), RUNS times (5), a fresh Chrome per measurement;
#   4. writes out/results.jsonl (a line a run), out/results.json and out/results.md (summary.mjs).
#
#   SOFTBENCH=/tmp/softbench bench/conduit/run.sh
#
# Needs a full Chrome (CHROME, or Chrome Canary in /Applications) and Node. Only the ports 6100 to 6105 are
# used. Not part of tests/all.sh. ONLY="mote next" measures just those; MODES="load early" just those kinds.
set -u
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$(cd "${CONDUIT_WORK:-$here/out/work}" && pwd) || { echo "run.sh: no work folder: run prepare.sh first" >&2; exit 1; }
soft=$(cd "${SOFTBENCH:?SOFTBENCH: the folder bench/store/prepare.sh prepared}" && pwd)
chrome=${CHROME:-/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary}
runs=${RUNS:-5}
sites=${ONLY:-mote exact react next svelte}
modes=${MODES:-load early interact memory}
bun=${BUN:-$(ls "$soft"/bun-1.4.2/bun-*/bun 2>/dev/null | head -1)}
[ -x "$bun" ] || { echo "run.sh: no Bun 1.4.2 in $soft" >&2; exit 1; }
api_port=${API_PORT:-6100}
api="http://127.0.0.1:$api_port/api"
out=${CONDUIT_OUT:-$here/out}
mkdir -p "$out/run"
pids=""
stop() { for p in $pids; do kill "$p" 2>/dev/null; done; }
trap stop EXIT
trap 'exit 1' INT TERM
up() { for i in $(seq 1 150); do curl -sf -o /dev/null "$1" && return 0; sleep 0.2; done; echo "run.sh: nothing answers at $1" >&2; exit 1; }
port() { case $1 in mote) echo 6101 ;; exact) echo 6102 ;; react) echo 6103 ;; next) echo 6104 ;; svelte) echo 6105 ;; esac; }

# 1. The API, and all it holds for the harness to know what each page should show.
"$bun" "$here/api/server.ts" --port "$api_port" > "$out/run/api.log" 2>&1 &
pids="$pids $!"
up "http://127.0.0.1:$api_port/health"
curl -sf "$api/dump" > "$out/run/dump.json"

# 2. The five.
CONDUIT_API="$api" MOTE_DATA="$out/run/mote-data" MOTE_LOG=warn "$bun" "$work/mote-dist/server/main.js" --port 6101 > "$out/run/mote.log" 2>&1 &
pids="$pids $!"
(cd "$work/exact-app" && PATH="$(dirname "$bun"):$PATH" BUN="$bun" EXACT2="$soft/exact" EXACT_FEEDBACK=0 exec "$bun" exact.mjs serve dist --port 6102) > "$out/run/exact.log" 2>&1 &
pids="$pids $!"
(cd "$work/build/react" && exec "$bun" serve.ts dist --port 6103) > "$out/run/react.log" 2>&1 &
pids="$pids $!"
(cd "$work/build/next" && NEXT_TELEMETRY_DISABLED=1 NODE_ENV=production CONDUIT_API="$api" exec node node_modules/next/dist/bin/next start -p 6104 -H 127.0.0.1) > "$out/run/next.log" 2>&1 &
pids="$pids $!"
(cd "$work/build/svelte" && NODE_ENV=production PORT=6105 ORIGIN=http://127.0.0.1:6105 CONDUIT_API="$api" exec node server.js) > "$out/run/svelte.log" 2>&1 &
pids="$pids $!"
for s in mote exact react next svelte; do up "http://127.0.0.1:$(port $s)/"; done

# (SERVE=1: only serve them, to look at, until this is stopped.)
if [ -n "${SERVE:-}" ]; then
  echo "run.sh: Mote 6101, Exact 6102, React 6103, Next.js 6104, SvelteKit 6105, the API $api_port" >&2
  while :; do sleep 3600 & wait $!; done
fi

# 3. The measurements. Each line of results.jsonl is one run.   one SITE MODE VIEW CPU NET [PAGE] [PRESS]
# (Each browser's profile is made under out/run/tmp and taken away after its run: tests/real.mjs removes its own
# as it ends, but a browser still writing as it is closed can leave the folder behind.)
tmp="$out/run/tmp"
mkdir -p "$tmp"
one() {
  TMPDIR="$tmp" SITE=$1 BASE=http://127.0.0.1:$(port $1) MODE=$2 VIEW=$3 CPU=$4 NET=$5 PAGE=${6:-home} PRESS=${7:-tag} GPU=1 CHROME="$chrome" DUMP="$out/run/dump.json" \
    node "$root/tests/real.mjs" about:blank "$here/measure.mjs" > "$out/run/last.txt" 2>&1
  if grep -q '^RESULT ' "$out/run/last.txt"; then
    grep '^RESULT ' "$out/run/last.txt" | sed 's/^RESULT //' >> "$results"
  else
    echo "run.sh: a run gave no result ($*):" >&2
    cat "$out/run/last.txt" >&2
    echo "$* : $(head -c 300 "$out/run/last.txt")" >> "$out/run/failed.txt"
  fi
  rm -rf "$tmp"/mote-*
}
# (Each server has answered every kind of page once, to curl and then to a browser, before anything is timed:
# the first answers of a server just started are not what it serves from then on. Exact's, for one, sends its
# files uncompressed until it has compressed them.)
results="$out/warm.jsonl"
: > "$results"
slug=$(sed 's/.*"articles":\[{"slug":"\([^"]*\)".*/\1/' "$out/run/dump.json" | head -c 200)
for s in mote exact react next svelte; do
  for p in / "/article/$slug" /tag/rust "/?page=2"; do curl -s -o /dev/null -H 'accept-encoding: gzip, br' "http://127.0.0.1:$(port $s)$p"; done
done
sleep 3
for s in $sites; do one $s load desk 1 none home; one $s load desk 1 none article; done
results="$out/results.jsonl"
[ -n "${KEEP:-}" ] || : > "$results"
[ -n "${KEEP:-}" ] || rm -f "$out/run/failed.txt"

want() { case " $modes " in *" $1 "*) return 0 ;; esac; return 1; }
for i in $(seq 1 "$runs"); do
  for site in $sites; do
    for view in desk phone; do
      if want load; then
        for page in home article; do
          one $site load $view 1 none $page
          one $site load $view 4 slow $page
        done
      fi
      if want early; then
        # A press made early: a tag (the desk's sidebar is in view; the phone's is below its list) and the first article.
        [ $view = desk ] && { one $site early $view 1 none home tag; one $site early $view 4 slow home tag; }
        one $site early $view 1 none home article
        one $site early $view 4 slow home article
      fi
      if want interact; then
        [ $view = desk ] && one $site interact $view 1 none
        one $site interact $view 4 none
      fi
    done
    want memory && one $site memory desk 1 none
  done
  echo "run.sh: round $i of $runs done" >&2
done

# 4.
node "$here/versions.mjs" "$work" "$soft" "$root" "$chrome" "$bun" > "$out/versions.json"
node "$here/summary.mjs" "$out/results.jsonl" "$out/versions.json" "$out/results.json" "$out/run/failed.txt" > "$out/results.md"
cat "$out/results.md"
