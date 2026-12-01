# Contributing to Mote

Thank you for looking. [docs/internals.md](docs/internals.md) is the map of
the compiler and the runtime, and says how to add a tag, a kit component or
a diagnostic; read it first.

## Build

```
rustup target add wasm32-unknown-unknown   # the batteries are built to wasm
cd compiler && cargo build                 # target/debug/mote
```

The compiler has no dependencies (no crates; nothing is downloaded when it is
built). Everything the binary needs (the runtime, the kit, the batteries'
wasm, the icons) is embedded by `compiler/build.rs`. The tests and the docs'
checks use the compiler of the tree they are in (`tests/all.sh` takes
`compiler/target/release/mote` when it is up to date, and otherwise builds
one: [docs/testing.md](docs/testing.md#which-compiler)).

## Test

| | |
|---|---|
| `cd compiler && cargo test` | the compiler's own tests |
| `tests/all.sh name …` | the named browser runs (`tests/all.sh real_kit counter`); with no name, all of them (about 50 minutes one after another) |
| `tests/all.sh --affected main` | the runs that the changes since `main` touch |
| `tests/all.sh -j 8 …` | eight runs at once (all of them in about 12 minutes); never two that share a port, a folder or the clipboard |
| `tests/all.sh --accept name …` | the same, rewriting `tests/expect/<name>.txt` with what was seen: read the diff before committing it |
| `docs/check.sh` | every `// docs: whole` example in the docs passes `mote check` |
| `docs/site/build.sh --check` | the docs' links, anchors and examples |
| `bash -n tests/all.sh` | the test script still parses |

Run the runs a change touches, not the whole suite each time: a change to one
example needs only that example's runs (`--affected` picks them).

What the tests need:

- **Node** runs the drivers (`tests/real.mjs`), which talk to the browser
  over its debugging protocol.
- **[Bun](https://bun.sh)** runs every back end (`mote build` writes
  `server/main.js` for it).
- **Headless Chrome**: a Playwright `chrome-headless-shell` under
  `~/Library/Caches/ms-playwright` is found by itself; anywhere else, set
  `CHROME` to a Chromium binary.
- **macOS** for a few runs: some fixtures were made with its tools (`sips`,
  `tiffutil`), and the runs that need a full Chrome (a camera, notifications)
  look for it in `/Applications`.

## Before sending a change

- `cargo fmt` in `compiler/` (it has its own `rustfmt.toml`), and
  `cargo build` with no warnings.
- `cargo test`, `docs/check.sh`, `docs/site/build.sh --check`, and the
  affected `tests/all.sh` runs.
- A new diagnostic takes the next free id of its kind
  ([docs/cli.md](docs/cli.md#the-ids)); ids are never reused. Every
  diagnostic says what is wrong and gives the fix as text to write.
- Docs are plain English. A change that users can see changes the docs in
  the same commit, and a line in [CHANGELOG.md](CHANGELOG.md).

By sending a change you agree that it is published under the
[MIT licence](LICENSE).
