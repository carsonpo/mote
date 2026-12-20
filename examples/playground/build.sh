#!/bin/sh
# Builds the Mote playground as a static site (no back end, no database), with shell route
# splitting, pre-rendered route HTML, and pre-generated per-page 1200x630 OG PNG cards.
#
#   examples/playground/build.sh
#   MOTE_URL=https://playground.motelang.com examples/playground/build.sh --out DIR
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mote="${MOTE_BIN:-$here/../../compiler/target/release/mote}"
out="$here/dist"
while [ $# -gt 0 ]; do
  case "$1" in
    --out) shift; out="$1" ;;
    *) echo "build.sh: unknown argument $1" >&2; exit 2 ;;
  esac
  shift
done
if [ ! -x "$mote" ]; then
  mote="$here/../../compiler/target/debug/mote"
fi
if [ ! -x "$mote" ]; then
  echo "build.sh: no compiler at $mote (build it, or set MOTE_BIN)" >&2
  exit 2
fi
if command -v bun >/dev/null 2>&1; then js=bun
elif command -v node >/dev/null 2>&1; then js=node
else echo "build.sh: needs bun or node" >&2; exit 2
fi
rm -rf "$out"
"$mote" build "$here/app.mote" --out "$out"
exec "$js" "$here/build.mjs" --mote "$mote" --out "$out"
