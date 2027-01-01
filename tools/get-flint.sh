#!/usr/bin/env bash
# Download the Flint that builds Mote into build/flint, where build.sh finds it. There is one for
# macOS on Apple silicon and one for Linux on x86-64; on other systems build Flint from its source
# and set FLINT_BIN.
# Usage: tools/get-flint.sh

set -euo pipefail
cd "$(dirname "$0")/.."

# (A new version here needs its checksums below: they are in the release's SHA256SUMS.)
VERSION=v0.1.0

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) system=macos-arm64 want=7402f0d64630ee67e89295247edafdf56145f46fec5c968308ed5ef4b351110a ;;
  Linux-x86_64) system=linux-x86_64 want=eea177514749c62f4be32d3d6df06335684f89e7c5cb4cae9106e61b7506ce4a ;;
  *)
    echo "error: Flint has no release for $(uname -s) $(uname -m): build it from https://github.com/carsonpo/flint and set FLINT_BIN" >&2
    exit 1 ;;
esac
name="flint-$VERSION-$system"

mkdir -p build
tmp="$(mktemp -d build/flint.new.XXXXXX)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 -o "$tmp/$name.tar.gz" "https://github.com/carsonpo/flint/releases/download/$VERSION/$name.tar.gz"
if command -v sha256sum >/dev/null 2>&1; then got="$(sha256sum "$tmp/$name.tar.gz")"; else got="$(shasum -a 256 "$tmp/$name.tar.gz")"; fi
if [[ "${got%% *}" != "$want" ]]; then
  echo "error: $name.tar.gz does not have the checksum written in tools/get-flint.sh" >&2
  exit 1
fi
tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
"$tmp/$name/flint" --version
rm -rf build/flint
mv "$tmp/$name" build/flint
