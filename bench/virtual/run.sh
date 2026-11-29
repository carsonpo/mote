#!/bin/sh
# Long lists (`for … virtual`): first paint, what the page holds, and frames while it is flung, for
# 100,000 uneven rows drawn in part (rows.mote) and drawn whole (plain.mote), and a million rows of
# one height (million.mote); three runs of each, at full speed and with the processor slowed four
# times. Needs a full Chrome (CHROME, or Chrome Canary in /Applications) and Node.
#
#   bench/virtual/run.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
root="$here/../.."
mote="${MOTE_BIN:-$root/compiler/target/debug/mote}"
chrome=${CHROME:-/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary}
mkdir -p "$here/out"
: > "$here/out/results.jsonl"
for p in rows plain million; do
  "$mote" build "$here/$p.mote" --out "$here/out/$p" --single >/dev/null || exit 1
  for i in 1 2 3; do
    GPU=1 CHROME="$chrome" node "$root/tests/real.mjs" "$here/out/$p/index.html" "$here/steps.mjs" | grep '^RESULT ' | sed "s#^RESULT #{\"page\":\"$p\",\"r\":#; s/\$/}/" >> "$here/out/results.jsonl"
  done
done
node "$here/summary.mjs" "$here/out/results.jsonl"
