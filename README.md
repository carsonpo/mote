# Mote

Mote is a language for apps that run in a browser. One `.mote` file is an
app: state, actions and markup in one indented syntax. The compiler, a
single binary with no dependencies, turns it into one static HTML page that
carries only what the program uses, and, when the program has `server fn`s,
one JavaScript module for Bun.

```mote
// docs: whole
state n = 0 persist
derive double = n * 2

row gap=12 padding=24 align-items=center
  button "−" press={n -= 1} disabled=(n <= 0)
  text `${n}` font-size=24
  button "+" press={n += 1}
  if n > 0
    text `doubled: ${double}` color=dim
```

## Build and run

The compiler is written in [Flint](https://github.com/carsonpo/flint) and is
one binary with no dependencies. It is made and tested on macOS (Apple
silicon); Linux works the same. To build it, in a checkout of Mote, you need
Flint and [Bun](https://bun.sh):

```
tools/get-flint.sh                                          # Flint, the language the compiler is written in
./build.sh && ./build.sh compiler                           # the batteries, then build/mote
export PATH="$PWD/build:$PATH"                              # `mote` on your PATH

mote dev app.mote                  # serve it at http://localhost:4870, reload on save
mote check app.mote                # say what is wrong, and the fix
mote build app.mote                # dist/: an installable app that opens offline
mote build app.mote --single       # dist/index.html: one file, opens from file://
mote editor vscode                 # colours and the language server in VS Code (or cursor, neovim, vim, helix, emacs…)
```

`tools/get-flint.sh` has a Flint for macOS on Apple silicon and for Linux on
x86-64. Elsewhere, build Flint from its source and name it in `FLINT_BIN`.

A page needs nothing but a browser. A program with `server fn`s also gets a
back end, `dist/server/main.js`, which runs on [Bun](https://bun.sh)
(`bun dist/server/main.js`); `mote dev` needs Bun for those too.

## What is here

| | |
|---|---|
| `compiler-fl/` | The compiler, in Flint. |
| `desktop/` | The native window a desktop app runs in, in Flint. |
| `runtime/` | What a page and the back end run on, written in Mote. |
| `batteries/` | The standard library's heavy parts (Flint, built to wasm), and SQLite. |
| `kit/` | The components that come with Mote. |
| `extensions/` | Packages a program can take with one `use`: usage, an admin page, Google sign-in. |
| `icons/` | The icons a program can name (Lucide's), and their licence. |
| `examples/` | Kit galleries, a playground, larger apps. |
| `tests/` | Browser tests and their expectations. |
| `bench/` | Measurements of Mote itself, and how to run them again. |
| `tools/` | Editor support (`vscode-mote/`, `editors/`; `mote editor <name>` sets one up, `mote lsp` is the language server) and the script that makes the icon file. |
| `docs/` | The documentation, and the docs site (`docs/site/`). |

## Docs

At <https://motelang.com>, and every component live at
<https://playground.motelang.com>. Start at **[docs/README.md](docs/README.md)**: the map of every page, with a
"how do I…" index. [docs/card.md](docs/card.md) is the language in brief
(`mote card` prints it).

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) says how to build and test;
[SECURITY.md](SECURITY.md) how to report a vulnerability;
[CHANGELOG.md](CHANGELOG.md) what changed. Mote is under the
[MIT licence](LICENSE); what it carries or follows from others is in
[ACKNOWLEDGEMENTS.md](ACKNOWLEDGEMENTS.md).
