# Changelog

Every change people can see, newest first. Versions follow
[semantic versioning](https://semver.org); before 1.0 a minor version may
change what a program means, and says so here.

## Unreleased

- **Cryptography of a page's own**, the same in a page, in a worker and on
  the back end; keys are raw `bytes`. `crypto.aes.seal(key, nonce, data,
  {aad})` and `crypto.aes.open(…)` are AES-256-GCM with the nonce and the
  bound data the caller gives, and nothing added: the ciphertext and its
  16-byte tag, which any other implementation opens. `crypto.x25519.keyPair(seed?)`
  and `crypto.x25519.shared(private, public)` (RFC 7748; an all-zero result
  is refused). `crypto.ed25519.keyPair(seed?)`, `.sign` and `.verify` (RFC
  8032, from a 32-byte seed). `crypto.mlkem768.keyPair(seed?)`, `.encaps`
  and `.decaps`: ML-KEM-768 (FIPS 203), Mote's own code in a new battery
  (17 KB, 6 KB gzipped), written to run in constant time. `crypto.pow(prefix,
  {bits, length})` finds a proof of work (SHA-256 with leading zero bits) in
  a worker: 18 bits in some tens of milliseconds. `crypto.randomBytes(n)` is random
  `bytes`. `crypto.argon2id` takes `bytes: true` (bytes, not hex), Argon2's
  `secret` and `data`, and runs in a `server fn` now. `crypto.hash` has
  `"sha3-256"`, `"sha3-512"`, `"shake128"`, `"shake256"` and `"blake2b"`
  where one is written out. `crypto.aes.key(raw)` gives a key the browser
  keeps and nothing reads back (`db.set` keeps it). An `off fn` may call
  `crypto`. AES-GCM, X25519 and Ed25519 are the browser's own (WebCrypto):
  in a browser without the two curves (before Safari 17, Firefox 130,
  Chrome 137) those calls fail, kind `"unsupported"`. Held to RFC 7748,
  8032 and 9106, and to published vector sets (NIST's ACVP and C2SP's CCTV
  for ML-KEM-768, the Keccak team's for SHA-3 and SHAKE, BLAKE2's, and the
  Argon2 reference's), in all three places (`tests/all.sh real_crypto
  real_crypto_vectors`). Those sets are not in the repository:
  `tests/crypto/fetch.sh` fetches them at pinned commits and checks each
  file's SHA-256, and the two entries run it first, so they need the
  network once. `H340`, `H341`. A page
  that calls none of it is the same bytes as before; a battery is fetched
  when it is first called.
  [docs/data.md](docs/data.md#keys-of-the-pages-own).

- **What stands after `#`, where routes are paths.** `route.fragment` reads
  it (reactive), `route.setFragment(text)` changes it where it stands (no
  new entry in the history; `""` takes it away), and
  `route.takeFragment()` reads it and takes it out of the address in one
  step, for a secret one site's page hands another's
  (`go("https://id.example.com/#…")` leaves with the fragment as written).
  A page that calls `route.takeFragment()` is built with one more script,
  its first, which takes the fragment out of the address and the entry of
  the history before any other script of the page runs, and again when one
  arrives while the page is open; the value is handed over once. Where
  routes are after `#` the fragment is the route, and all three are refused
  (`H355`, with the fix: `routes=paths`).
  [docs/markup.md](docs/markup.md#the-fragment).
- **Fixed: in an app whose routes are paths, a fragment changed under the
  page was taken for a route.** Typing `#x` after the address, or moving
  back over an `href="#plans"` link, made `route.path` the fragment (or
  `/`) and showed the wrong route. The route now stays, and `route.url`
  follows the address.
- **A `GET` route answers `HEAD`**, with its status and its headers and no
  body (it was a 405); `server route HEAD` is a method a route may take, and
  is asked first where one is written. A 405's `allow` names `HEAD` beside
  `GET`, and a 405 says `cache-control: no-store`. `mote serve` and
  `mote dev` sent a page's or a file's whole body to a `HEAD`; they send
  its head.
  [docs/back-end.md](docs/back-end.md#head).
- **`cors=` on a `server route`**: which other origins' pages may ask it
  (`"*"`, an origin, a list, `setting.list("APP_ORIGINS")`, or a record with
  `headers`, `expose`, `maxAge`, `credentials`). Every answer of the route
  carries `access-control-allow-origin` for an origin that may ask, and the
  `OPTIONS` preflight at its path is written for it. At such a route a
  request from another origin is nobody's, whatever cookie it carries,
  unless the route says `credentials: true` and names the origin. What is
  wrong with one is said when compiled (`H356`). A route that says no
  `cors=` answers as before.
  [docs/back-end.md](docs/back-end.md#other-origins-cors).

- **Accounts that are not an email and a password.** `auth.create()` with
  no address makes an account that has none (its `email` is `""`; any
  number of accounts have none; `me.email` in a rule is none for it), and
  `auth.setEmail(userId, none)` takes an address away. **`auth.limit(key)`**
  in a `server fn` counts a try at a sign-in of the program's own in the
  very buckets `auth.signIn` counts its own in (10 a minute for one key, 30
  from one address, `MOTE_AUTH_LIMIT`). `auth.signIn` now takes as long for
  an address with no account as for a wrong password. `auth.list` shows
  accounts with no address first, by id; the admin panel shows the id where
  an address would be. A program that makes every account with an address
  is as it was.
  [docs/back-end.md](docs/back-end.md#a-sign-in-of-the-programs-own).

- **A key from a passkey: the PRF extension** (CTAP2 `hmac-secret`), and
  passkeys in a page with no back end. `passkey.create` and `passkey.get`
  take `extensions: {prf: {eval: {first, second}}}` (and, in a get,
  `{prf: {evalByCredential: {[id]: {first}}}}`), a salt being base64url or
  bytes, and give `prf` `{enabled, first, second}`: 32 bytes that are the
  same for the same passkey and salt every time. They are a secret, and
  `prf` is not enumerable: a result handed whole to a `server fn`, logged,
  spread or kept goes without it. Both calls also give `attachment`
  (`"platform"`, `"cross-platform"`), and `passkey.create` `aaguid` and
  `authenticator`; `passkey.prfSupported()?` says whether the browser can
  at all. Neither needs a `server fn`: a `challenge`, `rp`, `user.id` and
  `pubKeyCredParams` unsaid have defaults, and `userVerification`,
  `residentKey` and `attachment` may be said beside the rest. The passkey
  extension takes four fns a program may declare: `passkeyMax(user)` (how
  many passkeys an account keeps), `passkeyPrf()` (a salt kept per passkey
  and said with each challenge), `passkeyAttestation()` (asked for and
  kept, **not checked**) and `passkeyMay(about)` (by AAGUID, UV, whether it
  may be backed up, the account's others); `passkeyList()` shows each
  passkey's `aaguid`, `backup` and `transports`. A program that says none
  of this is as it was, but that its page with passkeys is some 2 KB
  larger. [docs/second-factor.md](docs/second-factor.md#a-key-from-a-passkey-the-prf-extension).

- **How the app is delivered**, for a program that has to be sure of it
  ([docs/delivery.md](docs/delivery.md)).
  **The same build every time.** The same source and the same `mote` give
  the same bytes in `dist/`, in any folder, on any day, as any user. Two
  things varied and no longer do: a back end that says `app.access()`
  carried the path the command line gave for the entry (it is named by its
  file alone now), and the pages a build writes drawn (`render=ahead` with
  no back end of the program's own) carried the address of the back end
  that drew them, this machine's at a port of the moment
  (`og:url`, the canonical link, the picture's address: left out now, unless
  `url=` or `MOTE_URL` says where the site lives). `mote build app.mote
  --check dir` builds the program apart and says whether `dir` is that
  build, byte for byte.
  **The build's hash.** Every build writes `dist/build.txt`: a line for each
  file a browser is sent, with its SHA-256, as `shasum -a 256` writes it
  and `shasum -a 256 -c` checks. The SHA-256 of that list is the build's
  hash: `mote build` prints it, and `app.build()` gives it, in a page (of
  the list the page was sent, kept by the service worker with the build)
  and on the back end.
  **`app "Mail" policy=strict`** sends the page with a
  Content-Security-Policy made from the page as built: each inline script
  and the page's `<style>` by its hash, `'self'` and `'wasm-unsafe-eval'`
  only where this build needs them, `worker-src blob:` only where it has
  workers, `connect=`, `images=`, `media=` and `frames=` for the origins
  the program lists, and never `unsafe-inline` or `unsafe-eval`; with
  `Strict-Transport-Security`, `Referrer-Policy: no-referrer`,
  `Cross-Origin-Opener-Policy: same-origin` and a `Permissions-Policy` read
  off what the page uses. The back end sends them as headers; the page
  carries the policy in a `<meta>`; a build with no back end writes
  `_headers` for its host, which `mote serve` reads. A page drawn ahead is
  sent with no `style=` (its drawing's styles are one sheet, whose hash is
  in that page's policy). The editor, the terminal, `flow`, long lists,
  `print(el)` and a chart's hover card, which wrote styles in ways the
  policy refuses, do it another way under it. The kit's page and its eight
  galleries run under the policy with nothing refused, and say what they say
  without it.
  **`app "Mail" update=ask`**: an installed app keeps its build until the
  page says `app.update()`. Its service worker names no build (it is the
  same bytes for every build), keeps each build whole and only as its list
  names it, and tells the page when a newer one waits: `on app.update(u:
  {build: string, forced: bool})`, `app.check()`, `app.update()`.
  Refused: `H365` to `H370`.
  A program that says none of this is built as it was: every page, and
  every part of the runtime, is the same bytes (the source maps beside a
  back end, which are not served, name other lines of the runtime's own
  files), and every build has one more file, `build.txt`, and one more line
  of what `mote build` prints. The runtime dialect has `if STRICT`, `if
  ASK` and `node.strictHTML = …` for writing such a thing
  ([runtime/README.md](runtime/README.md#the-dialect)).

- **Pictures on materials** in the 3D canvas, `canvas scene=` and
  `canvas boxes=`, plain and lit. `three.material({color, map, mapSize:
  [600, 600]})` puts a picture (its address, its bytes, or one decoded) on
  a material at a size in the scene's own units, repeating, so grain is the
  same size on every panel; `mapOffset`, `mapTurn` and `tint: true` move,
  turn and colour it, and with no `mapSize` one copy covers each face. A
  mesh says which way the grain runs (`grain: "x"`) and may give its sides
  a second material (`sides: band`: a panel's four edges, an extrusion's
  sides); a box of `boxes=` says the same words. `color` is drawn until the
  picture arrives and if it cannot be had; `input` hears `{phase:
  "materials", loaded, of, failed, ready}`, and `{phase: "limit"}` once in a
  scene of more than 128 distinct pictures, where the rest are their
  `color`. The lit picture waits for the scene's pictures. What can be seen
  to be wrong where it is written is said when compiled (`H296` to `H298`).
  A scene that says neither `map` nor `sides` is drawn as before, pixel for
  pixel, and carries none of this (its page is some 400 bytes larger).
  [docs/scene.md](docs/scene.md#pictures-on-materials-map).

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
