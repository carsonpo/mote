#!/bin/sh
# Measures Shelf (tests/pages/shelf, built and served from this machine),
# three loads at full speed and three with the processor slowed four times,
# and prints the medians. Any other page named by its address is measured the
# same way beside it. Needs a full Chrome (CHROME, or Chrome Canary in
# /Applications) and Node.
#
#   bench/feed/run.sh                       Shelf
#   bench/feed/run.sh https://example.com/  Shelf, and that page beside it
set -u
here=$(cd "$(dirname "$0")" && pwd)
root="$here/../.."
mote="$root/compiler/target/release/mote"
(cd "$root/compiler" && cargo build --release --quiet) || exit 1
chrome=${CHROME:-/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary}
"$mote" build "$root/tests/pages/shelf/app.mote" --out "$here/out/shelf" >/dev/null || exit 1
"$mote" serve "$here/out/shelf" --port 4890 >/dev/null 2>&1 &
pid=$!
sleep 0.5
: > "$here/out/results.jsonl"
for url in http://localhost:4890/ "$@"; do
  for cpu in 1 4; do
    for i in 1 2 3; do
      GPU=1 CHROME="$chrome" URL="$url" CPU=$cpu node "$root/tests/real.mjs" "$here/start.html" "$here/measure.mjs" | grep '^RESULT ' | sed "s#^RESULT #{\"who\":\"$url\",\"r\":#; s/\$/}/" >> "$here/out/results.jsonl"
    done
  done
done
kill $pid 2>/dev/null
node "$here/summary.mjs" "$here/out/results.jsonl"
