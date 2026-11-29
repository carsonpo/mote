# SQLite, as the SQLite project builds it

`sqlite3.wasm` is taken unchanged from the SQLite project's own WebAssembly
release, pinned:

    version   3.50.4
    from      https://sqlite.org/2025/sqlite-wasm-3500400.zip  (jswasm/sqlite3.wasm)
    zip       sha256 36f8ad58338ddfa09080ff921a1fe3566e33e5a88b97b650495a7f4a1c1497df
    wasm      sha256 3c924f7de0fd0979da11615be99ec826a066f8fc804a91c3ec9c45b7d8f1655f

SQLite is in the public domain. This is the one thing in Mote that is not
its own Rust: the owner's decision (2026-11-12), for the `sql` namespace.
Nothing is downloaded when Mote is built; the file is here. To move to
another version, replace it, update the lines above, and run the tests.

None of the release's JavaScript is used. `glue.js` drives the C API the
wasm exports and answers its 34 imports (a clock, memory growth, and a file
system that is never there: databases are kept in memory and written out
whole). A page that never names `sql` carries none of this.
