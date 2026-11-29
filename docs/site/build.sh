#!/bin/sh
# Builds the docs site, or checks the docs.
#
#   docs/site/build.sh                the site, into docs/site/dist
#   docs/site/build.sh --out DIR      somewhere else
#   docs/site/build.sh --check        only check the docs: links, anchors, examples,
#                                     pages no page leads to. Exit 1 if anything is wrong.
#
# Two steps: build.mjs reads docs/*.md and writes public/ (pages.json, a .md
# copy of every page, llms.txt, llms-full.txt, each whole-program example
# compiled to a page of its own); then `mote build` makes the app, which
# ships public/ as it is; with MOTE_URL set (where the site will be), a
# sitemap.xml of its pages and a robots.txt that names it. MOTE_BIN names the compiler (default:
# compiler/target/debug/mote). Needs node or bun; nothing is installed.
#
# To serve what it built:
#   mote serve docs/site/dist --port 5540                 as plain files
#   MOTE_DOCS_RUN=1 MOTE_BIN=/path/to/mote MOTE_DATA=/tmp/mote-docs \
#     bun docs/site/dist/server/main.js --port 5540        with examples that can be edited
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mote="${MOTE_BIN:-$here/../../compiler/target/debug/mote}"
out="$here/dist"
check=0
while [ $# -gt 0 ]; do
  case "$1" in
    --check) check=1 ;;
    --out) shift; out="$1" ;;
    *) echo "build.sh: unknown argument $1" >&2; exit 2 ;;
  esac
  shift
done
if command -v node >/dev/null 2>&1; then js=node
elif command -v bun >/dev/null 2>&1; then js=bun
else echo "build.sh: needs node or bun to run build.mjs" >&2; exit 2
fi
if [ ! -x "$mote" ]; then
  echo "build.sh: no compiler at $mote (build it, or set MOTE_BIN)" >&2
  exit 2
fi
if [ $check = 1 ]; then
  exec "$js" "$here/build.mjs" --mote "$mote" --check
fi
"$js" "$here/build.mjs" --mote "$mote"
"$mote" build "$here/app.mote" --out "$out" | sed -e 's/ bytes in all, with .*/ bytes in all/'
"$js" "$here/build.mjs" --finish "$out"
