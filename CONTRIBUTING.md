# Contributing to Mote

Thank you for looking. [docs/internals.md](docs/internals.md) is the map of
the compiler and the runtime, and says how to add a tag, a kit component or
a diagnostic; read it first.

## Build

```
./build.sh             # the batteries, into build/wasm
./build.sh compiler    # build/mote
```

The compiler is written in [Flint](https://github.com/carsonpo/flint)
(`compiler-fl/`), and so are the batteries. `build.sh` uses the `flint`
that `tools/get-flint.sh` downloads, one on your PATH, or the one `FLINT_BIN`
names. Everything the binary needs (the
runtime, the kit, the batteries' wasm, the icons) is embedded in it. On a Mac,
`build.sh` also makes the compiler and the desktop shell for Linux (x86-64 and
ARM64) and for Windows (x86-64), as far as the `flint` it uses has those
targets; it names the ones it skips. The tests
and the docs' checks use `build/mote`, which `tests/all.sh` makes again when
it is out of date ([docs/testing.md](docs/testing.md#which-compiler)).

## Test

| | |
|---|---|
| `bun tests/programs.mjs` | what the compiler says of 2,500 small programs, and builds from them |
| `bun tests/battery_cases/run.mjs` | the batteries' answers to 137,000 calls |
| `flint test compiler-fl/main.fl` | the tests in the compiler's sources |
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

- The three quick runs above, `docs/check.sh`, `docs/site/build.sh --check`, and the
  affected `tests/all.sh` runs.
- A new diagnostic takes the next free id of its kind
  ([docs/cli.md](docs/cli.md#the-ids)); ids are never reused. Every
  diagnostic says what is wrong and gives the fix as text to write.
- Docs are plain English. A change that users can see changes the docs in
  the same commit, and a line in [CHANGELOG.md](CHANGELOG.md).

By sending a change you agree that it is published under the
[MIT licence](LICENSE).
