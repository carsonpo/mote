#!/bin/sh
# Builds the five Conduits that bench/conduit compares, into CONDUIT_WORK (a folder of your choosing; unsaid,
# bench/conduit/out/work, which git ignores). This is the only step that downloads anything (npm's packages
# for the React, Next.js and SvelteKit apps); nothing it fetches or builds is kept in this repository.
#
#   SOFTBENCH=/tmp/softbench bench/store/prepare.sh       # once: Exact's checkout and Bun 1.4.2
#   SOFTBENCH=/tmp/softbench bench/conduit/prepare.sh
#
# Needs: SOFTBENCH as bench/store/prepare.sh leaves it (exact/ at the commit measured, bun-1.4.2/); Node 22
# and npm; the Mote compiler (MOTE_BIN, else compiler/target/release/mote); for Exact's web build, rustup with
# the toolchain its checkout pins and the nightly it builds its wasm with:
#   rustup toolchain install nightly-2026-08-21 --profile minimal --component rust-src --component llvm-tools --target wasm32-unknown-unknown
# API_PORT (6100) is where run.sh will run the API: Exact's app and the React app have it built in.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work=${CONDUIT_WORK:-$here/out/work}
soft=$(cd "${SOFTBENCH:?SOFTBENCH: the folder bench/store/prepare.sh prepared (Exact, Bun 1.4.2)}" && pwd)
api_port=${API_PORT:-6100}
api="http://127.0.0.1:$api_port/api"
mote="${MOTE_BIN:-$root/compiler/target/release/mote}"
mkdir -p "$work/logs" "$work/build"
work=$(cd "$work" && pwd)
bun=${BUN:-$(ls "$soft"/bun-1.4.2/bun-*/bun 2>/dev/null | head -1)}
[ -x "$bun" ] || { echo "prepare.sh: no Bun 1.4.2 in $soft: run bench/store/prepare.sh, or set BUN" >&2; exit 1; }
[ -f "$soft/exact/apps/realworld/app.contract" ] || { echo "prepare.sh: no Exact checkout with apps/realworld in $soft/exact: run bench/store/prepare.sh" >&2; exit 1; }
step() { echo "prepare.sh: $1" >&2; }

# 1. Mote. (The one avatar every app shows is shared/avatar.svg: each gets its copy where it keeps such files.)
step "Mote"
mkdir -p "$here/mote/public"
cp "$here/shared/avatar.svg" "$here/mote/public/avatar.svg"
"$mote" build "$here/mote/app.mote" --out "$work/mote-dist" > "$work/logs/mote-build.log" 2>&1 || { cat "$work/logs/mote-build.log"; exit 1; }

# 2. Exact's own Conduit (apps/realworld of its repository), as it is but for where the API is: the two
#    strings of app.ts that name the hosted API (the address, and the grant to fetch from it).
step "Exact"
rm -rf "$work/exact-app"
mkdir -p "$work/exact-app"
cp -R "$soft/exact/apps/realworld/app.contract" "$soft/exact/apps/realworld/app.json" "$soft/exact/apps/realworld/app.ts" "$soft/exact/apps/realworld/assets" "$work/exact-app/"
sed -i.bak "s#https://api.realworld.show/api#$api#; s#net.fetch https://api.realworld.show#net.fetch http://127.0.0.1:$api_port#" "$work/exact-app/app.ts"
sed -i.bak "s#\"../../scripts/app.schema.json\"#\"$soft/exact/scripts/app.schema.json\"#" "$work/exact-app/app.json"
rm -f "$work/exact-app"/*.bak
grep -q "$api" "$work/exact-app/app.ts" || { echo "prepare.sh: Exact's app.ts no longer names its API as it did" >&2; exit 1; }
# (What `exact new` writes beside an app: the app's commands, from the checkout's scripts/app-cli.mjs.)
cat > "$work/exact-app/exact.mjs" <<EOF
import { resolve } from 'node:path';
const EXACT2 = process.env.EXACT2;
const { run } = await import(resolve(EXACT2, 'scripts/app-cli.mjs'));
process.exit(await run({ dir: import.meta.dir, name: 'realworld', exact2: EXACT2, args: process.argv.slice(2) }));
EOF
(cd "$work/exact-app" && PATH="$(dirname "$bun"):$PATH" BUN="$bun" EXACT2="$soft/exact" EXACT_FEEDBACK=0 "$bun" exact.mjs web-build --out dist > "$work/logs/exact-build.log" 2>&1) \
  || { grep -v '^warning: patch' "$work/logs/exact-build.log" | tail -20 >&2; exit 1; }

# 3. React, Next.js, SvelteKit: each copied out of the repository, installed from its lock file, built.
for app in react next svelte; do
  step "$app"
  mkdir -p "$work/build/$app"
  (cd "$here/$app" && tar cf - --exclude node_modules --exclude dist --exclude build --exclude .next --exclude .svelte-kit .) | (cd "$work/build/$app" && tar xf -)
  # (Conduit's stylesheet and the avatar are kept once, in shared/: each app imports the one and serves the other.)
  case $app in react) css=src pub=public ;; next) css=app pub=public ;; svelte) css=src pub=static ;; esac
  mkdir -p "$work/build/$app/$pub"
  cp "$here/shared/conduit.css" "$work/build/$app/$css/conduit.css"
  cp "$here/shared/avatar.svg" "$work/build/$app/$pub/avatar.svg"
  (cd "$work/build/$app" && npm ci --no-audit --no-fund > "$work/logs/$app-install.log" 2>&1) || { tail -20 "$work/logs/$app-install.log" >&2; exit 1; }
  (cd "$work/build/$app" && NEXT_TELEMETRY_DISABLED=1 VITE_CONDUIT_API="$api" npm run build > "$work/logs/$app-build.log" 2>&1) || { tail -30 "$work/logs/$app-build.log" >&2; exit 1; }
done

echo "prepare.sh: ready in $work"
