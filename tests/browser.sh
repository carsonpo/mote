#!/bin/sh
# Builds an example, appends its driver script, runs the page in a headless
# Chromium and prints what the driver saw.
#   tests/browser.sh todo
# CHROME names the browser binary; the default is a Playwright headless shell.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
name=$1
chrome=${CHROME:-$(find "$HOME/Library/Caches/ms-playwright" -type f -name 'chrome-headless-shell' 2>/dev/null | head -1)}
if [ -z "$chrome" ]; then
  echo "no browser: set CHROME to a Chromium binary" >&2
  exit 2
fi
out="$here/out"
mkdir -p "$out"
"${MOTE_BIN:-$here/../compiler/target/debug/mote}" build "$here/pages/$name/app.mote" --out "$out/$name" >/dev/null
# Each run starts with empty storage, whatever the profile kept.
sed 's|<body>|<body><script>localStorage.clear()</script>|' "$out/$name/index.html" > "$out/$name.test.html"
cat "$here/$name.drive.html" >> "$out/$name.test.html"
"$chrome" --headless --no-sandbox --disable-gpu --allow-file-access-from-files \
  --user-data-dir="$out/profile-$name" --dump-dom --virtual-time-budget=3000 \
  "file://$out/$name.test.html" 2>/dev/null | sed -n '/<pre id="out">/,/<\/pre>/p' | sed -e 's/.*<pre id="out">//' -e 's/<\/pre>.*//'
