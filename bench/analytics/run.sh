#!/bin/bash
# The log, the consumer, the store and the capture door of app.mote, timed (bench/README.md).
# Uses the compiler of this tree (compiler/target/debug/mote unless MOTE_BIN says another) and a
# data folder of its own, gone after. MOTE_LOG_SYNC=normal or full times those instead.
here="$(cd "$(dirname "$0")" && pwd)"
mote="${MOTE_BIN:-$here/../../compiler/target/debug/mote}"
out="$(mktemp -d)"
"$mote" build "$here/app.mote" --out "$out/dist" >/dev/null || exit 1
(cd "$out/dist" && MOTE_DATA="$out/data" MOTE_LOG=warn MOTE_CAPTURE_KEYS="pk_bench_key1" MOTE_CAPTURE_RATE=100000000 MOTE_CAPTURE_ADDRESS=100000000 exec bun server/main.js --port 6730) &
pid=$!
sleep 1
bun "$here/run.mjs" http://localhost:6730/
echo "the log's file: $(du -h "$out/data/log.sqlite" | cut -f1); the store's: $(du -h "$out/data/analytics.sqlite" | cut -f1)"
kill $pid
wait $pid 2>/dev/null
rm -rf "$out"
