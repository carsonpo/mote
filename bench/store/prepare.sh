#!/bin/sh
# Fetches and builds what bench/store compares Mote's store with: the exact-templates repository (its
# softwear/ template: the store, its API, its catalogue and photos) and Exact at the commit that template
# pins, then builds the template's production web build. This is the only step of the bench that
# downloads anything, and nothing of what it fetches is kept in this repository: it all goes to
# SOFTBENCH (a folder of your choosing; unsaid, bench/store/out/work, which git ignores).
#
#   SOFTBENCH=/tmp/softbench bench/store/prepare.sh
#
# Needs git, Bun, and Rust's rustup (Exact pins its toolchain; rustup fetches it on first use). Exact
# asks for Bun 1.4.2 or later: BUN names one, else one is fetched into SOFTBENCH. EXACT_SRC names a
# local clone of Exact to clone from instead of GitHub. About 1 GB of disk, most of it Exact's checkout.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=${SOFTBENCH:-$here/out/work}
api_port=${API_PORT:-18787}
mkdir -p "$work"
work=$(cd "$work" && pwd)
cd "$work"

free=$(df -g "$work" | awk 'NR==2 {print $4}')
if [ "$free" -lt 10 ]; then
  echo "prepare.sh: only ${free} GB free where $work is; the Exact build needs about 1 GB and this stops under 10." >&2
  exit 1
fi

# The template.
if [ ! -d exact-templates/softwear ]; then
  git clone --quiet https://github.com/expo/exact-templates exact-templates
fi
pin=$(sed -n 's/.*"commit": *"\([0-9a-f]*\)".*/\1/p' exact-templates/softwear/exact.json)

# Exact, at the template's pin.
if [ ! -d exact/.git ]; then
  git clone --quiet "${EXACT_SRC:-https://github.com/expo/exact}" exact
fi
if ! git -C exact cat-file -e "$pin^{commit}" 2>/dev/null; then
  git -C exact fetch --quiet origin "$pin" || { echo "prepare.sh: Exact's clone has no commit $pin, which softwear/exact.json pins." >&2; exit 1; }
fi
git -C exact checkout --quiet "$pin"

# A Bun as new as Exact asks for.
bun=${BUN:-}
if [ -z "$bun" ]; then
  if [ ! -x bun-1.4.2/bun-darwin-aarch64/bun ] && [ ! -x bun-1.4.2/bun-linux-x64/bun ]; then
    case "$(uname -s)-$(uname -m)" in
      Darwin-arm64) asset=bun-darwin-aarch64 ;;
      Darwin-x86_64) asset=bun-darwin-x64 ;;
      Linux-x86_64) asset=bun-linux-x64 ;;
      Linux-aarch64) asset=bun-linux-aarch64 ;;
      *) echo "prepare.sh: no Bun for $(uname -s)-$(uname -m) here; set BUN to a Bun 1.4.2 or later." >&2; exit 1 ;;
    esac
    mkdir -p bun-1.4.2
    curl -sSfL -o bun-1.4.2/bun.zip "https://github.com/oven-sh/bun/releases/download/bun-v1.4.2/$asset.zip"
    (cd bun-1.4.2 && unzip -qo bun.zip)
  fi
  bun=$(ls "$work"/bun-1.4.2/bun-*/bun | head -1)
fi
export BUN="$bun"
PATH=$(dirname "$bun"):$PATH
export PATH

(cd exact && bun install --frozen-lockfile >/dev/null)

# The store as an app of its own, made from the template the way its README says, and its production build.
if [ ! -f store-exact/app.contract ]; then
  rm -rf store-exact
  bun exact-templates/new.mjs softwear store-exact --name Softwear --bundle-id com.example.softwear --exact2 exact
fi
(cd store-exact && API_BASE_URL="http://127.0.0.1:$api_port" bun exact.mjs web-build --out dist)

# The catalogue as JSON, for Mote's back end to read (catalog.ts is TypeScript; Bun reads it as it is).
mkdir -p data
bun -e "const {CATALOG} = await import('$work/exact-templates/softwear/app/catalog.ts'); await Bun.write('$work/data/catalog.json', JSON.stringify(CATALOG));"

echo "prepare.sh: ready in $work (Exact $(git -C exact rev-parse --short HEAD), $(ls data/catalog.json))"
