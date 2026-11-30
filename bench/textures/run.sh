#!/bin/sh
# Pictures on materials: 2,000 panels wearing 20 materials, as colours and as pictures of wood
# (app.mote); what one frame of each costs, on the GPU and in software. Needs a full Chrome
# (CHROME, or Chrome Canary in /Applications) and Node.
#
#   bench/textures/run.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
root="$here/../.."
mote="${MOTE_BIN:-$root/compiler/target/debug/mote}"
chrome=${CHROME:-/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary}
mkdir -p "$here/out"
"$mote" build "$here/app.mote" --out "$here/out/app" --single >/dev/null || exit 1
echo "on the GPU:"
GPU=1 CHROME="$chrome" node "$root/tests/real.mjs" "$here/out/app/index.html" "$here/steps.mjs" | grep '^RESULT '
echo "in software (SwiftShader):"
GPU=1 CHROME="$chrome" CHROME_FLAGS="--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist" node "$root/tests/real.mjs" "$here/out/app/index.html" "$here/steps.mjs" | grep '^RESULT '
