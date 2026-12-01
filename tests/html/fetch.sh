#!/bin/sh
# The published sets of sanitizer bypasses tests/html runs through `html.clean` and `htmlframe`,
# fetched from where their authors publish them, each at a pinned commit and held to the SHA-256
# written here. They are kept in tests/html/corpus/ (or $CORPUS), which git ignores; a file
# already there with the right hash is not fetched again. A download that fails, or a file whose
# hash is not the one below, is a failure that names the file and its address: nothing is skipped.
#
#   sh tests/html/fetch.sh
#
# Needs sh, curl, and shasum (or sha256sum). Neither file is run: the test reads each as text
# (tests/html/README.md says how).

set -u
here=$(cd "$(dirname "$0")" && pwd)
dir=${CORPUS:-$here/corpus}

if command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
elif command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
  echo "fetch.sh: neither shasum nor sha256sum is here: the corpus cannot be checked" >&2
  exit 1
fi
command -v curl >/dev/null 2>&1 || { echo "fetch.sh: curl is not here: the corpus cannot be fetched" >&2; exit 1; }
mkdir -p "$dir" || { echo "fetch.sh: cannot make $dir" >&2; exit 1; }

failed=0

# `get name sha256 url`: the file at `url`, kept as `name`, if it is not there already as it should be.
get() {
  if [ -f "$dir/$1" ] && [ "$(sha256 "$dir/$1")" = "$2" ]; then
    return 0
  fi
  rm -f "$dir/$1.part"
  if ! curl -fsSL --retry 2 --connect-timeout 20 -o "$dir/$1.part" "$3"; then
    echo "fetch.sh: FAILED to download $1 from $3" >&2
    rm -f "$dir/$1.part"
    failed=1
    return 1
  fi
  got=$(sha256 "$dir/$1.part")
  if [ "$got" != "$2" ]; then
    echo "fetch.sh: WRONG SHA-256 for $1 from $3: it is $got, and should be $2" >&2
    rm -f "$dir/$1.part"
    failed=1
    return 1
  fi
  mv "$dir/$1.part" "$dir/$1"
  echo "fetched $1 ($(wc -c <"$dir/$1" | tr -d ' ') bytes)"
}

# DOMPurify's own test fixtures: 223 payloads (a title, the payload, what DOMPurify makes of it).
get dompurify-expect.mjs 1c8f8dad1874fcd375665070a8e2be8e011b63a6d6b2ce27ab08585e324eef75 \
  "https://raw.githubusercontent.com/cure53/DOMPurify/f8bd12e111f5e6a87b32531c3a9db8aa27803c82/test/fixtures/expect.mjs"

# OWASP's XSS Filter Evasion Cheat Sheet: its payloads are the page's fenced code blocks.
get owasp-xss-filter-evasion.md 1b60dc7673a1d97e8d41b4aea5788e9a617d534bcc3153d7b34dee0835ca89d9 \
  "https://raw.githubusercontent.com/OWASP/CheatSheetSeries/7fdbe1d332733c4c6308da5a756d1f59d0c5e569/cheatsheets/XSS_Filter_Evasion_Cheat_Sheet.md"

if [ "$failed" != 0 ]; then
  echo "fetch.sh: the corpus in $dir is not all there: the checks that need it cannot run" >&2
  exit 1
fi
