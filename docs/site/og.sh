#!/bin/sh
# Draws the sites' pictures from their SVGs with the headless Chrome the tests
# use: og.png (a shared link's picture, 1200 × 630) from og.svg, and icon.png
# (a home screen's icon, 512 × 512, which takes no SVG) from icon.svg, for the
# docs site and the playground. Run it after changing any of them:
#
#   docs/site/og.sh                 both sites
#   docs/site/og.sh DIR...          the sites in these folders
set -eu
here=$(cd "$(dirname "$0")" && pwd)
chrome=${CHROME:-$(find "$HOME/Library/Caches/ms-playwright" "$HOME/.cache/ms-playwright" -name chrome-headless-shell -type f 2>/dev/null | head -1)}
[ -x "$chrome" ] || { echo "og.sh: no chrome-headless-shell (set CHROME)" >&2; exit 2; }
[ $# -gt 0 ] || set -- "$here" "$here/../../examples/playground"
# draw SVG PNG WIDTH HEIGHT: the SVG at full size on a page with no margin, and a screenshot of it.
draw() {
  page="$(dirname "$2")/.draw.html"
  printf '<!doctype html><style>html,body{margin:0;background:transparent}svg{display:block;width:%spx;height:%spx}</style>%s' "$3" "$4" "$(cat "$1")" > "$page"
  "$chrome" --headless --hide-scrollbars --allow-file-access-from-files --default-background-color=00000000 --window-size="$3,$4" --screenshot="$2" "file://$page" >/dev/null 2>&1
  rm -f "$page"
  echo "og.sh: $2"
}
for dir in "$@"; do
  dir=$(cd "$dir" && pwd)
  [ -f "$dir/og.svg" ] && draw "$dir/og.svg" "$dir/og.png" 1200 630
  [ -f "$dir/icon.svg" ] && draw "$dir/icon.svg" "$dir/icon.png" 512 512
done
true
