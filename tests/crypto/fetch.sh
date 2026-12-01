#!/bin/sh
# The published test vectors tests/crypto checks `crypto` against, fetched from where their
# authors publish them, each at a pinned commit and held to the SHA-256 written here. They are kept
# in tests/crypto/vectors/ (or $VECTORS), which git ignores; a file already there with the right
# hash is not fetched again. A download that fails, or a file whose hash is not the one below, is
# a failure that names the file and its address: nothing is skipped quietly.
#
#   sh tests/crypto/fetch.sh
#
# Needs sh, curl, and shasum (or sha256sum); gunzip for the one file published compressed.
# tests/crypto/README.md says what each file holds and what is checked of it.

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

acvp=https://raw.githubusercontent.com/usnistgov/ACVP-Server/975de31eb83d87039ec88934fdc47d8c312b892d/gen-val/json-files
cctv=https://raw.githubusercontent.com/C2SP/CCTV/b88c4b206254ac543df240097e0f1fcc6a664821/ML-KEM
blake2=https://raw.githubusercontent.com/BLAKE2/BLAKE2/ed1974ea83433eba7b2d95c5dcd9ac33cb847913/testvectors
xkcp=https://raw.githubusercontent.com/XKCP/XKCP/d789b57c26dd7d5f628f7527c2bd006bc33b6a93/tests/TestVectors
argon2=https://raw.githubusercontent.com/P-H-C/phc-winner-argon2/f57e61e19229e23c4445b85494dbf7c07de721cb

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

# `unzipped name sha256 from`: `from` (fetched compressed) as it is published uncompressed.
unzipped() {
  if [ -f "$dir/$1" ] && [ "$(sha256 "$dir/$1")" = "$2" ]; then
    return 0
  fi
  [ -f "$dir/$3" ] || return 1
  if ! gunzip -c "$dir/$3" >"$dir/$1.part" 2>/dev/null; then
    echo "fetch.sh: FAILED to uncompress $3 into $1 (is gunzip here?)" >&2
    rm -f "$dir/$1.part"
    failed=1
    return 1
  fi
  got=$(sha256 "$dir/$1.part")
  if [ "$got" != "$2" ]; then
    echo "fetch.sh: WRONG SHA-256 for $1, uncompressed from $3: it is $got, and should be $2" >&2
    rm -f "$dir/$1.part"
    failed=1
    return 1
  fi
  mv "$dir/$1.part" "$dir/$1"
}

# NIST's ACVP-Server: ML-KEM (FIPS 203) key generation, encapsulation and decapsulation, and the
# key checks; every parameter set (the checks take ML-KEM-768's).
get acvp-mlkem-keygen.json d7a62a2c3476957f56dd8d24f9004ea6776ccfe995ffe71a65bb9506dc9c7b1b "$acvp/ML-KEM-keyGen-FIPS203/internalProjection.json"
get acvp-mlkem-encapdecap.json a556952ce869bb89c3a3196a701dad89647c193a34c86eafb61a9d710d5b810f "$acvp/ML-KEM-encapDecap-FIPS203/internalProjection.json"

# C2SP's CCTV: ML-KEM-768's strcmp and unlucky-sampling vectors, and every encapsulation key with
# a coefficient out of range (published compressed).
get cctv-mlkem768-strcmp.txt 2b09aa46d8b1c7b9a549a25f009cbd3937b98df177e868d3eb6395930079e4fa "$cctv/strcmp/ML-KEM-768.txt"
get cctv-mlkem768-unluckysample.txt fede6f787581dc708e5c3337d7e49de33333d23023470668cd0588b65ad0ba90 "$cctv/unluckysample/ML-KEM-768.txt"
get cctv-mlkem768-modulus.txt.gz 22308df988866e2731c9b79bfa0ce754ea962a77b198436d56bde6481a526af7 "$cctv/modulus/ML-KEM-768.txt.gz"
unzipped cctv-mlkem768-modulus.txt 1070efdae5c268a57935a33097316990831e7d4bb45d59abf0bfe4812535839a cctv-mlkem768-modulus.txt.gz

# BLAKE2's own known answers (BLAKE2b, BLAKE2s and their parallel forms; the checks take BLAKE2b's,
# with no key and with one).
get blake2-kat.json 5031ac14800798ae15cee79c04d65e326a575f2c968c7e2846a79bd07a1c0e61 "$blake2/blake2-kat.json"

# The Keccak team's (XKCP) known answers for short messages: SHA3-256, SHA3-512, SHAKE128, SHAKE256.
get ShortMsgKAT_SHA3-256.txt bc2506ecea3d2ffc2ddfb53982327688ea429a668a98fec571ede949c913f0d0 "$xkcp/ShortMsgKAT_SHA3-256.txt"
get ShortMsgKAT_SHA3-512.txt 87a5d329f3d6cb362542531560ad2b8fae1904c50e776538536711c60e8ee93f "$xkcp/ShortMsgKAT_SHA3-512.txt"
get ShortMsgKAT_SHAKE128.txt 7a1bde3a3ad79ecd851a1f36a4ed5a87a793287d37426038e3326cdfb3f03e11 "$xkcp/ShortMsgKAT_SHAKE128.txt"
get ShortMsgKAT_SHAKE256.txt 965170bc74bd0c243adfad5014341471e5cc35269e4e5634eaeff526d3140c12 "$xkcp/ShortMsgKAT_SHAKE256.txt"

# The Argon2 reference implementation (the Password Hashing Competition's winner): its known answer
# for Argon2id, and its own tests (src/test.c), whose Argon2id cases the checks take.
get argon2id-kat.txt ba05643e504fc5778dda99e2d9f42ebe7d22ebb3923cc719fd591b1b14a8d28d "$argon2/kats/argon2id"
get argon2-test.c ec518844e823fb6a1bd38f79f2b5d1bbddf23f490c0a343c450aa8e3f5af5988 "$argon2/src/test.c"

if [ "$failed" != 0 ]; then
  echo "fetch.sh: the vectors in $dir are not all there: the checks that need them cannot run" >&2
  exit 1
fi
