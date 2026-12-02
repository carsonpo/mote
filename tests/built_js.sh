#!/bin/sh
# Every program in the repository built, and every script of every build read by Node: the
# compiler's output, held to what a browser and Bun accept, over all of it at once. Each build
# also reads back what it wrote itself (`mote build` refuses a script that calls a part of the
# runtime it does not carry, H535, or that would not load, H536: compiler/src/jscheck.rs); this
# is the slower, surer check, Node's own parser, for the test suite and not for each build.
#
#   tests/built_js.sh [work folder]
#
# The programs: each tests/**/app.mote, each examples/**/app.mote, and each whole program of the
# docs (`// docs: whole`, as docs/check.sh finds them). They are copied into the work folder first
# (a build writes schema.lock beside its entry), with a mote.toml above them naming every
# extension as a package. Built with `mote build` (the files a server sends) and with `--single`
# (one file: the batteries and the agent's script inside it).
#
# Prints what is wrong: a build refused for a fault of the compiler's own (H535, H536), and every
# script Node does not read, with what it said. Nothing else: then "every script reads". How many
# were built and read, and the programs that do not build on their own (one that needs its test's
# set-up: refused for its own reasons, not this check's), are written to <work>/report.txt.
# MOTE_BIN names the compiler (default compiler/target/release/mote); JOBS how many build at once.
set -u
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
mote="${MOTE_BIN:-$root/compiler/target/release/mote}"
work="${1:-${TMPDIR:-/tmp}/mote-built-js}"
jobs="${JOBS:-8}"
rm -rf "$work"
mkdir -p "$work/src" "$work/dist" "$work/log"

# The programs, copied.
rsync -a --exclude 'out/' --exclude 'node_modules/' --exclude 'schema.lock' "$root/tests/" "$work/src/tests/"
rsync -a --exclude 'node_modules/' --exclude 'schema.lock' "$root/examples/" "$work/src/examples/"
ln -s "$root/extensions" "$work/src/extensions"
{
  echo "[packages]"
  for e in "$root"/extensions/*/; do
    n=$(basename "$e")
    echo "$n = \"$root/extensions/$n\""
  done
} > "$work/src/mote.toml"
TMPDIR="$work" MOTE_BIN="$mote" "$root/docs/check.sh" --keep >/dev/null 2>&1
mkdir -p "$work/src/docs"
for d in "$work"/mote-docs/*/; do
  [ -f "$d/app.mote" ] && mv "$d" "$work/src/docs/$(basename "$d")"
done
rm -rf "$work/mote-docs"


# Each program, built both ways, a few at once; its scripts read at once, and its builds let go
# of (all of them at once would take gigabytes).
(cd "$work/src" && find . -name app.mote | sed 's|^\./||' | sort) > "$work/programs.txt"
mkdir -p "$work/unread" "$work/read"
cat > "$work/build_one.sh" <<'ONE'
#!/bin/sh
p=$1
id=$(printf '%s' "$p" | sed 's|/app.mote$||; s|/|__|g')
d="$work/dist/$id"
if "$mote" build "$work/src/$p" --out "$d" >"$work/log/$id.txt" 2>&1 &&
  "$mote" build "$work/src/$p" --out "$d--single" --single >>"$work/log/$id.txt" 2>&1; then
  echo "built $p"
  node "$here/built_js.mjs" "$work/node/$id" "$d" "$d--single" 2>"$work/read/$id.txt" | sed "s|$work/dist/||" > "$work/unread/$id.txt"
else
  echo "unbuilt $p"
fi
rm -rf "$d" "$d--single" "$work/node/$id"
ONE
chmod +x "$work/build_one.sh"
export mote work here
xargs -P "$jobs" -n 1 "$work/build_one.sh" < "$work/programs.txt" > "$work/built.txt"

# A build refused for a fault of the compiler's: said.
bad=0
for f in "$work"/log/*.txt; do
  if grep -q 'error\[H53[56]\]' "$f"; then
    echo "$(basename "$f" .txt): $(grep 'error\[H53[56]\]' "$f" | head -1 | sed "s|$work/src/||")"
    bad=$((bad + 1))
  fi
done

# Every script Node does not read: said.
cat "$work"/unread/*.txt 2>/dev/null | sort > "$work/unread.txt"
cat "$work/unread.txt"
[ -s "$work/unread.txt" ] && bad=$((bad + 1))

{
  echo "programs: $(wc -l < "$work/programs.txt" | tr -d ' ')"
  echo "built both ways: $(grep -c '^built' "$work/built.txt")"
  echo "scripts read: $(cat "$work"/read/*.txt 2>/dev/null | awk '{n += $1} END {print n + 0}')"
  echo "not built on their own (their logs: $work/log):"
  grep '^unbuilt' "$work/built.txt" | sed 's/^unbuilt /  /' | sort
} > "$work/report.txt"
rm -rf "$work/node" "$work/dist"
[ $bad = 0 ] && echo "every script reads"
exit $bad
