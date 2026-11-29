#!/bin/sh
# Keeps the docs honest: every fenced `mote` block in docs/*.md (and the
# top-level README.md) whose first line is `// docs: whole` is a whole
# program, and each one must pass `mote check`.
#
#   docs/check.sh              check them all
#   docs/check.sh language     only docs/language.md (any number of names)
#   docs/check.sh --keep       leave the extracted programs in $TMPDIR/mote-docs
#
# MOTE_BIN names the compiler; the default is compiler/target/debug/mote.
# A block that is a fragment (one declaration, a few lines of markup) has no
# marker and is not checked: mark every example that can stand alone.
set -u
here=$(cd "$(dirname "$0")" && pwd)
mote="${MOTE_BIN:-$here/../compiler/target/debug/mote}"
if [ ! -x "$mote" ]; then
  echo "no compiler at $mote: build it (cd compiler && cargo build) or set MOTE_BIN" >&2
  exit 2
fi
keep=0
if [ "${1:-}" = "--keep" ]; then keep=1; shift; fi
work="${TMPDIR:-/tmp}/mote-docs"
rm -rf "$work"
mkdir -p "$work"

files=""
if [ $# -gt 0 ]; then
  for n in "$@"; do files="$files $here/${n%.md}.md"; done
else
  files="$(ls "$here"/*.md) $here/../README.md"
fi

total=0
bad=0
for f in $files; do
  [ -f "$f" ] || { echo "no such page: $f" >&2; bad=$((bad + 1)); continue; }
  page=$(basename "$f" .md)
  # (The top-level README is not docs/README.)
  shown="docs/$page.md"
  case "$f" in "$here"/../*) shown="$page.md"; page="top-$page" ;; esac
  # Each whole program becomes $work/<page>-<line>/app.mote, where <line> is
  # the line of the page its fence opens on.
  awk -v out="$work/$page" '
    /^```mote[ \t]*$/ { inside = 1; first = 1; start = NR; next }
    /^```[ \t]*$/ && inside { inside = 0; if (file) close(file); file = ""; next }
    inside && first {
      first = 0
      if ($0 ~ /^\/\/ docs: whole/) {
        dir = out "-" start
        system("mkdir -p \"" dir "\"")
        file = dir "/app.mote"
      }
    }
    inside && file { print > file }
  ' "$f"
  for dir in "$work/$page"-*; do
    [ -f "$dir/app.mote" ] || continue
    total=$((total + 1))
    line=${dir##*-}
    if got=$("$mote" check "$dir/app.mote" 2>&1); then
      :
    else
      bad=$((bad + 1))
      echo "FAILED $shown:$line"
      printf '%s\n' "$got" | sed "s|$dir/app.mote|  line|"
    fi
  done
done
[ $keep = 1 ] || rm -rf "$work"
# A fragment is not compiled, but it may not use a name Mote does not have: the browser's
# own objects (`window.…`, `document.…`, `navigator.…`, `globalThis.…`, a `win.…` that
# stands for one) and the host's ways of running text (`eval(…)`, `Function(…)`), in a
# `mote` or `text` block; nor `win.…` in code in a line of prose.
names=$(awk '
  /^```/ {
    if (inside) { inside = 0; next }
    inside = 1; lang = substr($0, 4); gsub(/[ \t]/, "", lang); check = (lang == "mote" || lang == "text" || lang == ""); next
  }
  inside && !check { next }
  {
    line = $0
    # (In prose, where the names of the browser are told about: only a win. written as Mote.)
    if (!inside) { code = ""; n = split(line, part, "`"); for (i = 2; i <= n; i += 2) code = code " " part[i]; if (code ~ /(^|[^.A-Za-z0-9_$])win\./) print FILENAME ":" FNR ": " $0; next }
    if (line ~ /(^|[^.A-Za-z0-9_$])(window|document|globalThis|navigator|win)\.|(^|[^.A-Za-z0-9_$])(eval|Function)\(/) print FILENAME ":" FNR ": " $0
  }
' $files)
if [ -n "$names" ]; then
  printf '%s\n' "$names" | sed "s|$here/\.\./|| ; s|$here/|docs/|" | while IFS= read -r l; do echo "NOT MOTE $l"; done
  echo "  (these are the browser's names, not Mote's: write what exists, or say it is JavaScript in a \`\`\`js block)"
  bad=$((bad + $(printf '%s\n' "$names" | wc -l)))
fi
if [ $bad = 0 ]; then
  echo "ok: $total whole programs pass mote check"
else
  echo "$bad of $total failed"
  exit 1
fi
