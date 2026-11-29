# Changelog

Every change people can see, newest first. Versions follow
[semantic versioning](https://semver.org); before 1.0 a minor version may
change what a program means, and says so here.

## Unreleased

- **Batteries are files of the build, not part of the page.** `mote build`
  (and `mote dev`) writes each battery a program can use once, as
  `assets/<battery>.<hash>.wasm` (`zip`, `img`, `pdf`, `xlsx`, `search`,
  `syntax`, `font`, `scan`, `argon2`, a video's `mp4` and `aud`, a chart's
  `plot` and `layouts`, a grammar's, `sqlite` and its glue, `re`), and the
  page fetches one when something first calls it: a page that never calls a
  battery never downloads it, and one that does keeps it (the name has its
  contents' hash; the back end and `mote serve` send it `immutable`,
  gzipped, as `application/wasm`). Before, each was inside the page's HTML
  as base64: a page that used the kit's `Markdown` anywhere carried some
  130 KB of `syntax` and `re` on every route and every navigation. `re`,
  which cannot wait where it is called, is fetched before the code that can
  run a pattern does: a component that runs one is drawn when the engine
  arrives, and a page whose own top-level lines run one waits for it as it
  loads. The service worker stores the files, so an installed app works
  offline as before; a page drawn ahead (`render=ahead`) is drawn with them
  and says in its head which ones the browser should fetch at once.
  `mote build --single` is unchanged: one file, everything inside. A
  battery whose file cannot be fetched fails the call (kind `offline`), and
  the next call tries again. If you host a build yourself, serve
  `assets/*.wasm` as `application/wasm`.

- **A press on a page drawn ahead is no longer lost** when it comes after
  the page's script has run and before its drawing has taken the first
  one's place (`render=ahead`): the press makes the drawings change places,
  as before, and is now a press on what the script drew there. Before, the
  thing pressed went from under the pointer and the browser made no click of
  it: a link or a button pressed in that moment did nothing.

## 0.1.0

The first public release.
