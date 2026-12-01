#!/bin/sh
# The attestation objects of real authenticators tests/attest/vectors.mote checks extensions/passkey
# against: py_webauthn's own test fixtures (Duo Labs, BSD-3-Clause), fetched at a pinned commit
# and held to the SHA-256 written here, with the roots it publishes beside them (Apple's WebAuthn
# root, Google's hardware attestation roots). They are kept in tests/attest/vectors/ (or $VECTORS),
# which git ignores; a file already there with the right hash is not fetched again. A download
# that fails, or a file whose hash is not the one below, is a failure that names the file and its
# address: nothing is skipped quietly.
#
#   sh tests/attest/fetch.sh
#
# Needs sh, curl, and shasum (or sha256sum).

set -u
here=$(cd "$(dirname "$0")" && pwd)
dir=${VECTORS:-$here/vectors}

if command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
elif command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
  echo "fetch.sh: neither shasum nor sha256sum is here: the vectors cannot be checked" >&2
  exit 1
fi
command -v curl >/dev/null 2>&1 || { echo "fetch.sh: curl is not here: the vectors cannot be fetched" >&2; exit 1; }
mkdir -p "$dir" || { echo "fetch.sh: cannot make $dir" >&2; exit 1; }

py=https://raw.githubusercontent.com/duo-labs/py_webauthn/c9ba2b7dad6b76bec89e44c76c8ed81fc43287bb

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

# py_webauthn's registrations of real authenticators, each format's in its own file (the
# attestation object and client data of each, in JSON inside the Python), and the roots.
get packed.py d9ad6943b6f903193ad896f20a50ac44bc86118a1ce1a5569e705d145dcc90cc $py/tests/test_verify_registration_response_packed.py
get fido-u2f.py 7e370f005c7c4edd6d37742d8b910bacde3ae6f1c2c419af4c2caa7fa01f493e $py/tests/test_verify_registration_response_fido_u2f.py
get tpm.py 767b585cd1ad5ba55ebe1becc2119df15262228c27db28bfa36a64b06a9d893f $py/tests/test_verify_registration_response_tpm.py
get apple.py 29f4330bde33b3dc43584081dc5eb0e05a604b1d34edf8fdfe5db66d49918f60 $py/tests/test_verify_registration_response_apple.py
get android-key.py d265bdf4326f4ec4cf7b9a99ede8b0b30a964dfeb9ba98df0a6ef64969735e99 $py/tests/test_verify_registration_response_android_key.py
get roots.py c6c541cbece91214d96050368c7e8ee8bc771a449ecfd75522ff7bf209141db0 $py/webauthn/helpers/known_root_certs.py

if [ "$failed" != 0 ]; then
  echo "fetch.sh: the vectors in $dir are not all there: the checks that need them cannot run" >&2
  exit 1
fi
