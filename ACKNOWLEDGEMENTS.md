# Acknowledgements

Mote is its own code, written for it; nothing is copied from a library and
nothing is downloaded when it is built. One file is someone else's work as
it is, some data is, and much of it follows what others worked out first.

## Carried as it is

- **Icons: [Lucide](https://lucide.dev)**, ISC licence, and the icons Lucide
  took from **[Feather](https://feathericons.com)** (Cole Bemis), MIT licence.
  The paths are in `icons/lucide.txt`, taken from the `lucide-static`
  package; both licences are in `icons/LICENSE`. (Which release of the
  package they were taken from was not recorded; `tools/icons.py` makes the
  file again from any release.)
- **[SQLite](https://sqlite.org)** 3.50.4, `batteries/sqlite/sqlite3.wasm`,
  unchanged from the SQLite project's own WebAssembly release. SQLite is in
  the public domain. That build carries Emscripten's C library (musl-based),
  under the MIT licence (Emscripten's own terms allow MIT or the University of
  Illinois/NCSA licence). None of the release's JavaScript is used.

## Followed

- **JPEG.** The decoder in `batteries/img/jpeg.rs` follows libjpeg's integer
  inverse DCT (`jidctint`), its "fancy" upsampling, and the AAN forward DCT.
  This software is based in part on the work of the Independent JPEG Group.
- **QR codes.** The reader in `batteries/scan/` follows
  [ZXing](https://github.com/zxing/zxing)'s detector and its hybrid
  binarizer (Apache License 2.0), and uses the tables as they are laid out in
  [Project Nayuki](https://www.nayuki.io/page/qr-code-generator-library)'s
  QR code generator (MIT licence).
- **The kit's parts** are named and shaped after
  [shadcn/ui](https://ui.shadcn.com)'s components (MIT licence) and Vercel's
  [AI Elements](https://elements.ai-sdk.dev), so that
  someone who knows those knows these. None of their code is used.
- **Markdown** follows the [CommonMark](https://commonmark.org) specification
  (CC BY-SA 4.0), with GitHub's tables, struck text and task lists.
