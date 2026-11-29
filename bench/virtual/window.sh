#!/bin/sh
# A model's rows kept a window at a time against kept whole, at 1,000, 10,000 and 100,000 rows: what
# the open line carries before the first rows show, when they show, and the page's heap after; three
# runs of each, the medians. Needs bun, Node and a Chrome (CHROME, else the one tests/real.mjs finds).
#
#   bench/virtual/window.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
root="$here/../.."
mote="${MOTE_BIN:-$root/compiler/target/debug/mote}"
out="$here/out/window"
port=${PORT:-6430}
mkdir -p "$out"
: > "$out/results.jsonl"
for n in 1000 10000 100000; do
  for way in window whole; do
    name="$way-$n"
    rm -rf "$out/$name" "$out/$name-src"
    mkdir -p "$out/$name-src"
    if [ $way = window ]; then read='Order.find({}, {order: "placed", window: 200}) else []'; else read='every() else []'; fi
    sed "s/ROWS/$n/g; s/READ/$read/" "$here/window.mote" > "$out/$name-src/app.mote"
    "$mote" build "$out/$name-src/app.mote" --out "$out/$name" >/dev/null || exit 1
    (cd "$out/$name" && MOTE_DATA="$out/$name-data" exec bun server/main.js --port $port >/dev/null 2>&1) &
    pid=$!
    # (The rows are made as the back end first starts: it is ready when it counts them all.)
    for i in $(seq 1 100); do
      [ "$(curl -s -X POST -H 'content-type: application/json' -d '[{}]' http://127.0.0.1:$port/rpc/Order.count 2>/dev/null)" = "{\"v\":$n}" ] && break
      sleep 0.2
    done
    for slow in "" 1; do
      for i in 1 2 3; do
        SLOW=$slow node "$root/tests/real.mjs" http://127.0.0.1:$port/ "$here/window.mjs" | grep '^RESULT ' | sed "s#^RESULT #{\"page\":\"$name${slow:+ (slow line)}\",\"r\":#; s/\$/}/" >> "$out/results.jsonl"
      done
    done
    kill $pid 2>/dev/null
    wait $pid 2>/dev/null
  done
done
node -e '
const runs = require("fs").readFileSync(process.argv[1], "utf8").trim().split("\n").map((l) => JSON.parse(l));
const med = (xs) => [...xs].sort((a, b) => a - b)[xs.length >> 1];
for (const page of [...new Set(runs.map((r) => r.page))]) {
  const rs = runs.filter((r) => r.page === page).map((r) => r.r);
  console.log(`${page}: first rows at ${med(rs.map((r) => r.first))} ms, ${med(rs.map((r) => r.rows))} rows and ${med(rs.map((r) => r.bytes))} bytes on the line, heap ${med(rs.map((r) => r.heapMB))} MB`);
}' "$out/results.jsonl"
