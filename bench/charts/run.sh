#!/bin/sh
# The numbers in README.md: builds tests/charts_big/app.mote and drives it as the test does, with
# BENCH=1, which prints what was measured instead of whether it kept to its budget.
#   bench/charts/run.sh [runs]
set -e
here=$(cd "$(dirname "$0")" && pwd)
root="$here/../.."
mote="${MOTE_BIN:-$root/compiler/target/release/mote}"
[ -x "$mote" ] || mote="$root/compiler/target/debug/mote"
out="${TMPDIR:-/tmp}/mote-bench-charts"
"$mote" build "$root/tests/charts_big/app.mote" --single --out "$out" >/dev/null
ls -l "$out/index.html" | awk '{print "page: " $5 " bytes"}'
for i in $(seq 1 "${1:-1}"); do
  BENCH=1 node "$root/tests/real.mjs" "$out/index.html" "$root/tests/charts_big.real.mjs"
done
