#!/bin/sh
# Mote's Conduit alone, two builds of it side by side: BEFORE and AFTER, each a folder `mote build` made of
# mote/app.mote (by two compilers). Measured as run.sh measures the five (the same measure.mjs, the same Chrome,
# the same API), on ports of its own, so that it can run beside run.sh's servers: the API on API_PORT (6168),
# AFTER on AFTER_PORT (6154), BEFORE on BEFORE_PORT (6159). Each round measures both builds, one after the other.
#
#   SOFTBENCH=/tmp/softbench BEFORE=/tmp/mote-dist-before AFTER=/tmp/mote-dist-after bench/conduit/before-after.sh
#
# Writes OUT (bench/conduit/out/before-after) /results.jsonl, a line a run (its "site" is "before" or "after"),
# and prints the tables (before-after.mjs). Beyond what run.sh measures, the presses made early and the
# interactions at rest are measured a second time with no service worker ("nosw": NOSW=1 of measure.mjs): a
# worker's own requests are not slowed by the protocol, so with one, what it stores as it is installed (the page,
# and after the batteries left the page, the batteries) is in the browser's cache before a slowed page asks.
set -u
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
soft=$(cd "${SOFTBENCH:?SOFTBENCH: the folder bench/store/prepare.sh prepared}" && pwd)
before=$(cd "${BEFORE:?BEFORE: a folder mote build made}" && pwd)
after=$(cd "${AFTER:?AFTER: a folder mote build made}" && pwd)
chrome=${CHROME:-/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary}
runs=${RUNS:-5}
# KINDS: which measurements ("load": the cold loads; "sw": the early presses and the interactions with the
# app's service worker; "nosw": the same with none). KEEP=1 adds to results.jsonl instead of starting it again.
kinds=${KINDS:-load sw nosw}
bun=${BUN:-$(ls "$soft"/bun-1.4.2/bun-*/bun 2>/dev/null | head -1)}
[ -x "$bun" ] || { echo "before-after.sh: no Bun 1.4.2 in $soft" >&2; exit 1; }
api_port=${API_PORT:-6168}
api="http://127.0.0.1:$api_port/api"
out=${OUT:-$here/out/before-after}
mkdir -p "$out/run/tmp"
pids=""
stop() { for p in $pids; do kill "$p" 2>/dev/null; done; }
trap stop EXIT
trap 'exit 1' INT TERM
up() { for i in $(seq 1 150); do curl -sf -o /dev/null "$1" && return 0; sleep 0.2; done; echo "before-after.sh: nothing answers at $1" >&2; exit 1; }
port() { case $1 in after) echo "${AFTER_PORT:-6154}" ;; before) echo "${BEFORE_PORT:-6159}" ;; esac; }
"$bun" "$here/api/server.ts" --port "$api_port" > "$out/run/api.log" 2>&1 &
pids="$pids $!"
up "http://127.0.0.1:$api_port/health"
curl -sf "$api/dump" > "$out/run/dump.json"
CONDUIT_API="$api" MOTE_DATA="$out/run/after-data" MOTE_LOG=warn "$bun" "$after/server/main.js" --port "$(port after)" > "$out/run/after.log" 2>&1 &
pids="$pids $!"
CONDUIT_API="$api" MOTE_DATA="$out/run/before-data" MOTE_LOG=warn "$bun" "$before/server/main.js" --port "$(port before)" > "$out/run/before.log" 2>&1 &
pids="$pids $!"
for s in after before; do up "http://127.0.0.1:$(port $s)/"; done

# one BUILD MODE VIEW CPU NET [PAGE] [PRESS] [nosw]
tmp="$out/run/tmp"
one() {
  TMPDIR="$tmp" SITE=mote BASE=http://127.0.0.1:$(port $1) MODE=$2 VIEW=$3 CPU=$4 NET=$5 PAGE=${6:-home} PRESS=${7:-tag} NOSW=${8:+1} GPU=1 CHROME="$chrome" DUMP="$out/run/dump.json" \
    node "$root/tests/real.mjs" about:blank "$here/measure.mjs" > "$out/run/last.txt" 2>&1
  if grep -q '^RESULT ' "$out/run/last.txt"; then
    grep '^RESULT ' "$out/run/last.txt" | sed "s/^RESULT {\"site\":\"mote\"/{\"site\":\"$1\"${8:+,\"nosw\":1}/" >> "$results"
  else
    echo "before-after.sh: a run gave no result ($*):" >&2
    cat "$out/run/last.txt" >&2
    echo "$* : $(head -c 300 "$out/run/last.txt")" >> "$out/run/failed.txt"
  fi
  rm -rf "$tmp"/mote-* 2>/dev/null
}
# (Each server has answered every kind of page once, to curl and then to a browser, before anything is timed.)
results="$out/warm.jsonl"
: > "$results"
slug=$(sed 's/.*"articles":\[{"slug":"\([^"]*\)".*/\1/' "$out/run/dump.json" | head -c 200)
for s in after before; do
  for p in / "/article/$slug" /tag/rust "/?page=2"; do curl -s -o /dev/null -H 'accept-encoding: gzip, br' "http://127.0.0.1:$(port $s)$p"; done
done
sleep 3
for s in after before; do one $s load desk 1 none home; one $s load desk 1 none article; done
results="$out/results.jsonl"
[ -n "${KEEP:-}" ] || : > "$results"
[ -n "${KEEP:-}" ] || rm -f "$out/run/failed.txt"
want() { case " $kinds " in *" $1 "*) return 0 ;; esac; return 1; }
for i in $(seq 1 "$runs"); do
  for site in after before; do
    for view in desk phone; do
      if want load; then
        for page in home article; do
          one $site load $view 1 none $page
          one $site load $view 4 slow $page
        done
      fi
      for sw in "" nosw; do
        want "${sw:-sw}" || continue
        [ $view = desk ] && { one $site early $view 1 none home tag $sw; one $site early $view 4 slow home tag $sw; }
        one $site early $view 1 none home article $sw
        one $site early $view 4 slow home article $sw
        [ $view = desk ] && one $site interact $view 1 none home tag $sw
        one $site interact $view 4 none home tag $sw
      done
    done
  done
  echo "before-after.sh: round $i of $runs done" >&2
done
node "$here/before-after.mjs" "$out/results.jsonl" > "$out/results.md"
cat "$out/results.md"
[ -f "$out/run/failed.txt" ] && { echo; echo "runs that gave no result:"; cat "$out/run/failed.txt"; }
exit 0
