#!/bin/sh
# Times bench/wasm's kernels as JavaScript and as WebAssembly: in Chrome (the page) and in Bun
# (the back end). Needs a release build of the compiler, node, bun, and the headless Chrome the
# tests use. Prints two tables.
#   bench/wasm/run.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mote="${MOTE_BIN:-$here/../../compiler/target/release/mote}"
out="${TMPDIR:-/tmp}/mote-bench-wasm"
rm -rf "$out"
"$mote" build "$here/app.mote" --single --out "$out/page" >/dev/null
echo "Chrome:"
node "$here/../../tests/real.mjs" "$out/page/index.html" "$here/steps.mjs"
"$mote" build "$here/app.mote" --out "$out/back" >/dev/null 2>&1
for mode in off on; do
  (cd "$out/back" && MOTE_WASM=$mode MOTE_DATA="$out/data" exec bun server/main.js --port 6791 >/dev/null 2>&1) &
  pid=$!
  sleep 1.5
  echo "Bun, WebAssembly $mode (kernel, ms, answer):"
  bun "$here/bun.mjs" http://localhost:6791
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null || true
done
