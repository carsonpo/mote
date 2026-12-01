# tests/crypto

`crypto`'s own cryptography (`crypto.aes`, `crypto.x25519`, `crypto.ed25519`, `crypto.mlkem768`,
`crypto.argon2id`, `crypto.pow`, the SHA-3 and BLAKE2b of `crypto.hash`) held to its standards'
vectors, in a page, in a worker (an `off fn`) and on the back end.

- `checks.mote`: every check, as fns that take their vectors and say what they found; each reads
  a published file in the format its authors publish it in.
- `app.mote`: a page that runs them on the page, in a worker and through a `server fn`
  (`tests/all.sh real_crypto`, driven by `tests/crypto.real.mjs`), and `test` blocks that run them
  on the back end (`tests/all.sh real_crypto_vectors`). The back end reads the vector files from
  the folder `VECTORS` names (the two entries give it); the page and the worker are sent them.
- `fetch.sh`: fetches the published vectors into `vectors/`, which git ignores: they are not in
  the repository. `compiler/src/tests_crypto.rs` holds the batteries' Rust to the same files
  natively (`cargo test`).
- The RFCs' own vectors are written out in `checks.mote`: RFC 7748 (5.2 and 6.1), RFC 8032
  (7.1: tests 1, 2, 3, 1024 and SHA(abc)), RFC 9106 (5.3), and the AES-256-GCM cases 13, 14 and
  16 of McGrew and Viega's GCM specification. So are the checks no published set covers: X25519
  and ML-KEM-768 together through HKDF, a record sealed with its address bound, ML-KEM-768 keys
  the same from one seed, its implicit rejection (a changed ciphertext gives another key, the same
  each time), proofs of work, and what each call says of an argument that is wrong.

## Fetching

    sh tests/crypto/fetch.sh

Each file comes from `raw.githubusercontent.com` at the commit below, never a branch, and is held
to the SHA-256 written in `fetch.sh`; a file already there with that hash is not fetched again. A
download that fails, or a hash that differs, is a failure naming the file and its address. It
needs `sh`, `curl`, `shasum` (or `sha256sum`), and `gunzip` for the one file published
compressed: 12 files, 11,293,464 bytes in all, 13 MB on disk with that one uncompressed.

`tests/all.sh real_crypto` and `real_crypto_vectors` run it first, so their first run needs the
network; offline, with nothing fetched, each says why and fails. `cargo test` passes offline: the
five tests that read these files (`sha3_and_shake_match_the_keccak_teams_kats`,
`mlkem768_matches_nist_acvp`, `mlkem768_matches_cctv`, `blake2b_matches_blake2_own_kat`,
`argon2id_matches_the_reference`) each print one line saying they did not run and how to fetch
the files, and the rest run.

## What is fetched, and what is checked of it

| Files | From | What is checked |
|---|---|---|
| `acvp-mlkem-keygen.json`, `acvp-mlkem-encapdecap.json` | NIST's [ACVP-Server](https://github.com/usnistgov/ACVP-Server), `gen-val/json-files/ML-KEM-keyGen-FIPS203/internalProjection.json` and `ML-KEM-encapDecap-FIPS203/internalProjection.json`, commit `975de31eb83d87039ec88934fdc47d8c312b892d` | Their ML-KEM-768 groups: 25 key generations, 25 encapsulations, 10 decapsulations (valid, and of changed ciphertexts), 20 key checks (10 refused). |
| `cctv-mlkem768-strcmp.txt`, `cctv-mlkem768-unluckysample.txt`, `cctv-mlkem768-modulus.txt.gz` | C2SP's [CCTV](https://github.com/C2SP/CCTV), `ML-KEM/strcmp/`, `unluckysample/` and `modulus/ML-KEM-768.txt(.gz)`, commit `b88c4b206254ac543df240097e0f1fcc6a664821` | A ciphertext that a comparison stopping at a zero byte would take for the right one; encapsulation and decapsulation with a key whose matrix takes unusually many reads of SHAKE128; 780 encapsulation keys with one coefficient out of range (every value from q to 4095, every place), each refused. |
| `blake2-kat.json` | [BLAKE2](https://github.com/BLAKE2/BLAKE2), `testvectors/blake2-kat.json`, commit `ed1974ea83433eba7b2d95c5dcd9ac33cb847913` | Its 512 BLAKE2b cases: inputs of 0 to 255 bytes, with no key and with a key of 64 bytes (natively, the 256 with no key: the battery's BLAKE2b takes none). It holds the same keyed cases as `blake2b-kat.txt`, and the unkeyed ones too. |
| `ShortMsgKAT_SHA3-256.txt`, `ShortMsgKAT_SHA3-512.txt`, `ShortMsgKAT_SHAKE128.txt`, `ShortMsgKAT_SHAKE256.txt` | The Keccak team's [XKCP](https://github.com/XKCP/XKCP), `tests/TestVectors/`, commit `d789b57c26dd7d5f628f7527c2bd006bc33b6a93` | The 256 messages of whole bytes (0 to 255) of each; of a SHAKE its 512 bytes, and a shorter run of each that must be how they begin. |
| `argon2id-kat.txt`, `argon2-test.c` | The Argon2 reference implementation, [phc-winner-argon2](https://github.com/P-H-C/phc-winner-argon2), `kats/argon2id` and `src/test.c`, commit `f57e61e19229e23c4445b85494dbf7c07de721cb` | The known answer (32 KiB, t = 3, p = 4, a secret and associated data: the case of RFC 9106 5.3); the eight Argon2id cases of its tests (256 KiB to 256 MiB, t = 1 to 4, p = 1 and 2), the five at 64 MiB also as bytes. (The repository's own `kats/argon2id.shasum` gives the same SHA-256 as `fetch.sh`.) |

## What is not checked, and why

- CCTV's `unluckysample` keys were made by FIPS 203's draft, whose key generation hashed `d`
  alone where the standard hashes `d` and `k`: from the file's `d` and `z` the standard makes
  other keys. So only encapsulation and decapsulation with the file's own keys are checked (the
  unlucky matrix comes from the key's public seed, so it is still met).
- CCTV's accumulated pq-crystals vectors (10,000 and 1,000,000 tests drawn from one SHAKE128,
  whose hashes its README gives) were made by the draft too (December 2023): the standard's keys
  hash to another value, so they are not run. Its `intermediate/` values are the steps inside
  ML-KEM, which `crypto.mlkem768` does not show.
- XKCP's messages of bits (not whole bytes) are not something `crypto.hash` takes, and there are no
  `LongMsgKAT` files at that commit. `kats/argon2id` also lists every block after each pass, which
  `crypto.argon2id` does not show. ACVP's ML-KEM-512 and ML-KEM-1024 are not Mote's.
