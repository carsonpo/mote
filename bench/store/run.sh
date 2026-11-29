#!/bin/sh
# The two stores side by side: Softwear as Exact builds it, and the same store in Mote (app.mote here), both
# reading one API (Softwear's own server.ts, run as it is) and showing the same photos. Run prepare.sh first,
# with the same SOFTBENCH. Then this:
#
#   1. starts the API on API_PORT (18787), on an empty database of its own;
#   2. serves Exact's production build as Exact means it to be served (`bun exact.mjs serve dist`: the pages
#      built ahead, a product page rendered for each request, brotli and gzip) on 18790;
#   3. builds the Mote store (`mote build`) and runs its back end (`bun dist/server/main.js`) on 18791;
#   4. measures each, in a fresh Chrome per run (measure.mjs, through tests/real.mjs), RUNS times (5): cold
#      loads of home, the catalogue and a product, at full speed and slowed (4x processor, Slow 4G);
#      interactions and a scroll of the catalogue at 1x and 4x; memory after the catalogue and 20 products;
#   5. prints the medians and their spread (summary.mjs), from out/results.jsonl.
#
#   SOFTBENCH=/tmp/softbench bench/store/run.sh
#
# Needs a full Chrome (CHROME, or Chrome Canary in /Applications) and Node. Not part of tests/all.sh.
set -u
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$(cd "${SOFTBENCH:-$here/out/work}" && pwd) || { echo "run.sh: no $SOFTBENCH: run prepare.sh first" >&2; exit 1; }
mote="${MOTE_BIN:-$root/compiler/target/debug/mote}"
chrome=${CHROME:-/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary}
runs=${RUNS:-5}
api_port=${API_PORT:-18787}
exact_port=18790
mote_port=18791
bun=${BUN:-$(ls "$work"/bun-1.4.2/bun-*/bun 2>/dev/null | head -1)}
[ -x "$bun" ] || { echo "run.sh: no Bun 1.4.2 in $work: run prepare.sh, or set BUN" >&2; exit 1; }
out="$here/out"
mkdir -p "$out" "$out/run"
rm -rf "$out/run"/*
pids=""
stop() { for p in $pids; do kill "$p" 2>/dev/null; done; }
trap stop EXIT INT TERM
up() { for i in $(seq 1 100); do curl -sf -o /dev/null "$1" && return 0; sleep 0.2; done; echo "run.sh: nothing answers at $1" >&2; exit 1; }

# 1. The API.
(cd "$work/exact-templates/softwear/app" && API_BASE_URL="http://127.0.0.1:$api_port" DB="$out/run/api.db" exec "$bun" server.ts) > "$out/run/api.log" 2>&1 &
pids="$pids $!"
up "http://127.0.0.1:$api_port/health"

# 2. Exact's store.
(cd "$work/store-exact" && PATH="$(dirname "$bun"):$PATH" BUN="$bun" API_BASE_URL="http://127.0.0.1:$api_port" exec "$bun" exact.mjs serve dist --port $exact_port) > "$out/run/exact.log" 2>&1 &
pids="$pids $!"
up "http://127.0.0.1:$exact_port/"

# 3. Mote's store.
"$mote" build "$here/app.mote" --out "$out/mote" > "$out/run/build.log" 2>&1 || { cat "$out/run/build.log"; exit 1; }
STORE_DATA="$work/data" STORE_PHOTOS="$work/exact-templates/softwear/app/assets" STORE_API="http://127.0.0.1:$api_port" MOTE_DATA="$out/run/mote-data" MOTE_LOG=warn \
  "$bun" "$out/mote/server/main.js" --port $mote_port > "$out/run/mote.log" 2>&1 &
pids="$pids $!"
up "http://127.0.0.1:$mote_port/healthz"

# 4. The measurements. Each line of results.jsonl is one run. one SITE MODE [PAGE] [CPU] [NET] [ICONS]
: > "$out/results.jsonl"
one() {
  case $1 in exact) base=http://127.0.0.1:$exact_port ;; *) base=http://127.0.0.1:$mote_port ;; esac
  SITE=$1 BASE=$base MODE=$2 PAGE=${3:-/} CPU=${4:-1} NET=${5:-none} ICONS=${6:-on} GPU=1 CHROME="$chrome" CATALOG="$work/data/catalog.json" \
    node "$root/tests/real.mjs" about:blank "$here/measure.mjs" > "$out/run/last.txt" 2>&1
  if grep -q '^RESULT ' "$out/run/last.txt"; then
    grep '^RESULT ' "$out/run/last.txt" | sed 's/^RESULT //' >> "$out/results.jsonl"
  else
    echo "run.sh: a run gave no result ($*):" >&2
    cat "$out/run/last.txt" >&2
  fi
}
for i in $(seq 1 "$runs"); do
  for site in exact mote; do
    for page in / /shop /p/challenger-eco-fleece-hoodie; do
      one $site load $page
      one $site load $page 4 slow
      # (Softwear names a 1024-pixel PNG of 875 KB as its icon, which a browser fetches on the first load:
      # slowed, it holds the line for seconds. The same load without the manifest's and the icons' requests
      # tells the template's choice from the framework's.)
      one $site load $page 4 slow off
    done
    for cpu in 1 4; do
      one $site interact / $cpu
      one $site scroll / $cpu
    done
    one $site memory
  done
  echo "run.sh: round $i of $runs done" >&2
done

# 5.
{
  echo "Chrome: $("$chrome" --version 2>/dev/null)"
  echo "Machine: $(sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m), $(uname -sr)"
  echo "Exact: $(git -C "$work/exact" rev-parse --short HEAD); Bun $("$bun" --version) serving both"
  echo "Mote: $(git -C "$root" rev-parse --short HEAD)"
} > "$out/machine.txt"
cat "$out/machine.txt"
node "$here/summary.mjs" "$out/results.jsonl"
