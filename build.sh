#!/usr/bin/env bash
# Build Mote's Flint-ported WASM batteries into build/wasm/<name>.wasm,
# native desktop shells into build/desktop/mote-desktop{,-linux,-linux-arm64,.exe},
# and/or the native Mote compiler into build/mote{,-linux,-linux-arm64,.exe}.
# Usage:
#   ./build.sh                 # build all batteries that have a lib.fl
#   ./build.sh pow argon2      # build specific batteries
#   ./build.sh desktop         # build the native desktop shells
#   ./build.sh compiler        # build the native mote compiler binaries
#   FLINT_BIN=/path/to/flint ./build.sh

set -euo pipefail
cd "$(dirname "$0")"

find_flint() {
  if [[ -n "${FLINT_BIN:-}" && -x "${FLINT_BIN}" ]]; then
    printf '%s\n' "$FLINT_BIN"
    return 0
  fi
  local os arch bundled
  os="$(uname -s | tr '[:upper:]' '[:lower:]')"
  arch="$(uname -m)"
  bundled="./tools/bin/flint-${os}-${arch}"
  if [[ -x "$bundled" ]]; then
    printf '%s\n' "$bundled"
    return 0
  fi
  if [[ -x "$HOME/flint/target/release/flint" ]]; then
    printf '%s\n' "$HOME/flint/target/release/flint"
    return 0
  fi
  if command -v flint >/dev/null 2>&1; then
    command -v flint
    return 0
  fi
  echo "error: flint compiler not found (set FLINT_BIN or build ~/flint)" >&2
  return 1
}

FLINT="$(find_flint)"
OUT_DIR="build/wasm"
mkdir -p "$OUT_DIR"

# Batteries whose Mote JS drivers discard the WASM instance after each call
# (or never reset the heap) can use `--no-glue` for maximum size stripping.
is_oneshot() {
  case "$1" in
    pow|argon2|mlkem|charsets) return 0 ;;
    *) return 1 ;;
  esac
}

if [[ $# -gt 0 ]]; then
  TARGETS=("$@")
else
  TARGETS=()
  for f in batteries/*/lib.fl; do
    [[ -f "$f" ]] || continue
    name="$(basename "$(dirname "$f")")"
    TARGETS+=("$name")
  done
fi

if [[ ${#TARGETS[@]} -eq 0 ]]; then
  echo "No Flint batteries found (batteries/*/lib.fl)."
  exit 0
fi

# Every output is built under a temporary name beside its place and moved there once it is
# whole: a build that fails leaves the last good one as it was.
size_of() { wc -c < "$1" | tr -d ' '; }

build_exe() { # <label> <source> <target> <out> [option of flint]...
  local tmp="$4.new.$$"
  if ! "$FLINT" build "$2" --target "$3" -O1 "${@:5}" -o "$tmp"; then
    rm -f "$tmp"
    return 1
  fi
  mv -f "$tmp" "$4"
  printf '  %-12s %8s bytes  (%s)\n' "$1" "$(size_of "$4")" "$4"
}

# (A Flint from before it could make ARM64 Linux programs makes the others.)
has_target() { [[ "$("$FLINT" build --help 2>&1 || true)" == *"|$1|"* ]]; }
skipped() { echo "  $1: skipped, this Flint has no $2 target" >&2; }

build_desktop() {
  mkdir -p build/desktop
  if [[ "$(uname -s)" == "Darwin" ]]; then
    build_exe desktop-mac desktop/fl/main.fl arm64 build/desktop/mote-desktop
  fi
  build_exe desktop-lin desktop/fl/main.fl x86_64-linux build/desktop/mote-desktop-linux
  if has_target arm64-linux; then build_exe desktop-arm desktop/fl/main.fl arm64-linux build/desktop/mote-desktop-linux-arm64
  else skipped desktop-arm arm64-linux; fi
  if has_target x86_64-windows; then build_exe desktop-win desktop/fl/main.fl x86_64-windows build/desktop/mote-desktop.exe --gui
  else skipped desktop-win x86_64-windows; fi
}

build_compiler() {
  mkdir -p build
  # (The binary holds the runtime, the kit and the batteries as they are now.)
  local host=arm64 own=build/mote-linux
  if [[ "$(uname -s)" != "Darwin" ]]; then
    host=x86_64-linux
    if [[ "$(uname -m)" == aarch64 || "$(uname -m)" == arm64 ]]; then host=arm64-linux own=build/mote-linux-arm64; fi
  fi
  build_exe pack compiler-fl/pack.fl "$host" build/pack
  bun compiler-fl/gen_embed.mjs
  if [[ "$(uname -s)" == "Darwin" ]]; then
    build_exe mote-mac compiler-fl/main.fl arm64 build/mote
  fi
  build_exe mote-lin compiler-fl/main.fl x86_64-linux build/mote-linux
  if has_target arm64-linux; then build_exe mote-arm compiler-fl/main.fl arm64-linux build/mote-linux-arm64
  else skipped mote-arm arm64-linux; fi
  if has_target x86_64-windows; then build_exe mote-win compiler-fl/main.fl x86_64-windows build/mote.exe
  else skipped mote-win x86_64-windows; fi
  # (On Linux itself it is also `build/mote`, which the tests and the docs' scripts use.)
  if [[ "$(uname -s)" != "Darwin" ]]; then cp "$own" build/mote.new.$$ && mv -f build/mote.new.$$ build/mote; fi
}

build_battery() {
  local name="$1" src="batteries/$1/lib.fl" out="${OUT_DIR}/$1.wasm"
  if [[ ! -f "$src" ]]; then
    echo "error: missing ${src}" >&2
    return 1
  fi
  local extra=() tmp="${OUT_DIR}/$1.new.$$"
  if is_oneshot "$name"; then extra+=(--no-glue); fi
  if [[ "$name" == "layouts" ]]; then extra+=(--cfg rare); fi
  if ! "$FLINT" build "$src" --target wasm32 -Oz ${extra[@]+"${extra[@]}"} -o "$tmp.wasm"; then
    rm -f "$tmp".*
    return 1
  fi
  # (The glue is emitted for `__flint_reset_heap`, which is in the module; the files are not used.)
  rm -f "$tmp.mjs" "$tmp.d.ts"
  mv -f "$tmp.wasm" "$out"
  printf '  %-12s %8s bytes  (%s)\n' "$name" "$(size_of "$out")" "$out"
}

# The batteries, a few at once (JOBS=n says how many), then what embeds them.
JOBS="${JOBS:-6}"
failed=0
pids=()
settle() { # waits for the batteries started, and says whether one failed
  local pid
  for pid in ${pids[@]+"${pids[@]}"}; do wait "$pid" || failed=1; done
  pids=()
}
for name in "${TARGETS[@]}"; do
  case "$name" in desktop|compiler) continue ;; esac
  build_battery "$name" &
  pids+=($!)
  if [[ ${#pids[@]} -ge "$JOBS" ]]; then settle; fi
done
settle
if [[ $failed != 0 ]]; then
  echo "error: a battery did not build" >&2
  exit 1
fi
for name in "${TARGETS[@]}"; do
  case "$name" in
    desktop) build_desktop ;;
    compiler) build_compiler ;;
  esac
done
