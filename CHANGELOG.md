# Changelog

Every change people can see, newest first. Versions follow
[semantic versioning](https://semver.org); before 1.0 a minor version may
change what a program means, and says so here.

## Unreleased

- **A call rung on people's devices** ([calls.md](docs/calls.md#ringing)).
  Where the program notifies through the back end and its pages show rings,
  `call.ring` also pushes the ring to every device of each person rung, as
  each would be rung on a line (the guard, asked as them, admits them). The
  service worker shows it with Answer and Decline until it is dealt with:
  Answer brings the app's window forward or opens the app at the ring's
  `url` (`call.ring(accounts, {url})`), and runs `on rtc.answer(r: {id, room,
  from, name})` there, which joins; Decline is `rtc.decline`, made by the
  worker as whoever is signed in on that browser. When the ring is over it
  is closed on every device, and a quiet note of how it ended is shown where
  no window of the app is in view. The states of `call.rings` are as they
  were; `"offline"` is now no line and no device. The push carries the ring's
  id, the room, who rang and their name, sealed to the device's key like
  every push; it is not kept in the inbox. `tests/all.sh real_rtc_ring_push`.

- **Models in Postgres.** `MOTE_SQL=postgres://…` keeps a program's models,
  its `job fn` queue, the answers kept by a call's id, the leases of
  `server every … once` and `lock`, `server at`'s and `migrate`'s records,
  `webhook.once`'s ids and the records `live` values follow in Postgres,
  for several back ends of the program at once; the same build runs on
  either, and unset nothing changes. Writes take turns across every back
  end (each turn takes `pg_advisory_xact_lock`), so `unique`, create-once
  and `atomic` mean what they meant; reads are REPEATABLE READ and wait for
  no turn; the schema is brought to each build's in one transaction under
  that lock; `live` values follow other back ends' writes by LISTEN/NOTIFY.
  Behind a transaction pooler (`pooler=transaction`, port 6543) nothing is
  left on a connection between transactions, and `MOTE_SQL_DIRECT` names
  the database for LISTEN (else other back ends' writes are polled). The
  protocol is the runtime's own (`runtime/server/pg.mote`), with no
  driver. Accounts and sessions are kept there too (a session made on one
  back end is good on all, and `auth.signOutAll` ends it on all), and the
  counts of `limit` and `auth.limit` are one for all the back ends (an
  upsert a limited call). Not yet: a full-text index (refused at start),
  the inbox and devices of `notify`. `tests/all.sh real_pg_models`,
  `real_pg_suite`.
- **The Postgres extension at a real server.** `tests/all.sh real_pg_real`
  starts a PostgreSQL 17 of its own (`initdb` and `pg_ctl` from `PG_BIN`;
  no system service) and runs the extension's checks there: SCRAM-SHA-256,
  TLS checked and not, values at their edges, NULLs, a megabyte of `bytea`,
  100,000 rows, forty calls at once, the server restarted under the back
  end. It printed what the stand-in prints; nothing in the extension needed
  a change.

- **The mail extension's library** ([docs/mail-library.md](docs/mail-library.md)),
  in a page, an `off fn` and the back end alike. `pkg:mail/parse.mote`:
  `mailParse(reader)?` reads a message in one pass (RFC 5322 and MIME:
  folded headers, RFC 2047's encoded words, RFC 2231's parameters, nested
  multiparts, a message inside a message, address lists with groups, dates)
  and gives its header and every part's place; `mailPiece`, `mailSave`,
  `mailBody`, `mailText` decode a body from base64 or quoted-printable a
  piece at a time; malformed mail is taken and said in `problems`.
  `pkg:mail/mbox.mote`: `mailMboxNext(reader)?`, a message at a time with
  its offsets, mboxrd's and mboxo's quoting taken back. `pkg:mail/address.mote`:
  addresses checked and compared, Punycode (RFC 3492), the Public Suffix
  List (shipped, made by `tools/psl-table.mjs` at a pinned commit) and
  DMARC's organisational domain. Runs `real_mail_lib`: one message, one
  structure in the three places; an mbox of 5 GB in a worker.
- **An SMTP server** in the mail extension (`pkg:mail/server.mote`):
  `smtpServe(c)` in a `server listen` block is ESMTP with STARTTLS, SIZE,
  PIPELINING, 8BITMIME, SMTPUTF8, CHUNKING (BDAT) and enhanced status codes;
  the program says who it takes mail for (`smtpRecipient`: accept, refuse,
  defer) and what becomes of a message (`smtpMessage`, handed a file the
  body was written to as it came). Runs `real_mail_server`.
- **Who sent a message** (`pkg:mail/auth.mote`, the back end's): DKIM
  verified and signed (`rsa-sha256`, `ed25519-sha256`, simple and relaxed,
  the body hashed as it is read), SPF (every mechanism, macros, the lookup
  limits), DMARC (alignment, `p`, `sp`, `pct`, the organisational domain),
  ARC verified and sealed; an `Authentication-Results` field. RFC 8463's
  signed message passes, both signatures.
- **Sending to the world** (`pkg:mail/deliver.mote`): `mailDeliver` to each
  recipient's MX hosts in order (the domain itself with none, a null MX
  bounced), STARTTLS whenever offered, MTA-STS fetched, kept and kept to
  (`enforce`, `testing`); `mailQueue` tries again on a schedule through a
  `job fn` and tells the program when all are settled; bounces (RFC 3464)
  made and read (`mailDsnMake`, `mailDsnRead`). Runs `real_mail_deliver`.
  `docs/mail-library.md` ends with what to run to check it against Gmail,
  Outlook.com and Fastmail.
- **`b.text(label)?`**: bytes as text in a character set named by a WHATWG
  label; the single-byte sets by tables of the standard's own
  (`runtime/shared/charsets.mote`, made by `tools/charset-tables.mjs`), the
  same everywhere; the multi-byte ones in a page and its workers.
  `bytes.find`, `bytes.buffer` and base32/base64url now work in an `off fn`
  too (they were not sent to the workers).

- **`server listen name(c) port=…`**: a block run for each connection the back
  end accepts below HTTP, handed it as a `socket` (the reads and writes of
  `tcp.open`'s, `c.remote`, `c.local`), closed when the block ends.
  `cert=` and `key=` are PEM files read again when they change; `tls` is TLS
  from the first byte; `c.startTls()` is STARTTLS as the server. `max=` and
  `maxIp=` cap the connections at once, `limit … by ip` how many an address
  opens, `refuse=` what one turned away is told, `timeout=` each read's wait.
  At the back end's stop no new connection is taken, `c.stopping` is true and
  a read that would wait fails (`stopping`). A program may have only these
  blocks. A socket's `line`, `readUntil` and `readSome` take a `max`: a part
  longer fails (`toobig`) and its rest is let go. In the access report,
  `CONNECTIONS IT ACCEPTS`. New errors `H390` to `H393`.

- **Large files a piece at a time**, in a page, in an `off fn` and on the
  back end. `fs.open(file)?` is a reader of a private file, a file picked
  unread, or bytes: `r.read(n)`, `r.readUntil(end)`, `r.line()`,
  `r.find(end)`, `r.seek(offset)`, `r.readAt(offset, n)`, `r.at`, `r.size`,
  `r.close()`; it holds a piece, never the file. `fs.writer(path,
  {append})?` writes a file as it is made. `zip.entries(file)?` reads a
  .zip's list from its end, zip64 too (over 4 GB, over 65,535 entries);
  `zip.open(file, entry)?` reads an entry, inflated as it is read and its
  CRC-32 checked at its end (a stored one is read where it lies);
  `zip.gunzipStream(reader)?` and `tar.entries(reader)?` read a .tgz an
  entry at a time. The inflater goes on from a state it hands back
  (`flate::inflate_more`, the zip battery's op 8). In an `off fn` private
  files are read and written in place (the browser's sync access handles).
  `fs.append`, `fs.exists`, `fs.info`, `fs.entries`, `fs.move` and `fs.mkdir`
  work in a page too. A page's `net.send` sends a file, or part of one, as
  its `body: {file, from, length}`, and `progress: (sent, total) => …` is
  told how much has gone. `screen.awake(on)?` keeps the screen on, asked for
  again whenever the page is seen. Types `reader` and `writer`; `H410` to
  `H413`. Tested with a .zip of about 3 GB holding an .mbox, read message by
  message across a reload with the page's memory flat (`real_bigfiles`).

- **HTML from elsewhere, made safe** ([docs/text.md](docs/text.md#html)). `html.clean(text,
  {images, proxy, cid, styles})` reads HTML as a browser does (the standard's
  tokenizer and tree builder, in a new battery, `html`: 231 KB, 84 KB
  gzipped), keeps what an allow-list of elements, attributes, addresses and
  CSS keeps, and writes it out from its own tree; it says which remote
  pictures and links it found, what it took out, and how many pictures were
  there to learn the letter was read. Remote pictures are left out, asked of
  a proxy, or kept; `cid:` pictures are what the program hands it.
  `{styles: false}` keeps the structure alone, for a paste. `html.text(text)`
  is the same document as plain text (lines, lists, quotes after `> `,
  links' addresses), for snippets, search and replies. Both in a page, an
  `off fn` and a `server fn`. `htmlframe html=letter` shows a letter cleaned,
  in a sandboxed frame with no scripts and a policy of its own, as tall as
  the letter, styled under `policy=strict` with nothing refused; a press on
  a link is the page's (`link=`), and `cleaned=` hands the report. Held to
  DOMPurify's fixtures and OWASP's filter-evasion cheat sheet in a browser
  (`tests/all.sh real_html`: no script run, no request, nothing refused).
  New id: H395.

- **`richtext`, a rich text editor** for writing mail and documents
  ([kit/richtext.md](docs/kit/richtext.md)): bold, italic, code, links,
  headings, lists six levels deep, quotes at any depth, pictures, a toolbar
  (one stop for Tab, its buttons by the arrow keys), the usual keys, and
  `# `, `- `, `1. `, `> ` at a paragraph's start. Its document is the page's
  value (`value=doc`, a list of blocks with ids and marks), not the DOM;
  every edit is a list of operations, handed to `edit=` and done elsewhere
  by `richtext.apply`. `richtext.html(doc)` is mail-safe HTML (inline styles,
  pictures as `cid:` the mail fills), `richtext.text(doc)` its plain text
  (`- `, `1. `, `> `, links in angle brackets); `richtext.from(text)`,
  `richtext.quote(doc)` and `richtext.pictures(doc)` besides, the same in a
  page, a worker and a `server fn`. Typing goes through `beforeinput`, and
  an input method's composition is read back when it ends; pasted HTML is
  cleaned by `html.clean` in a worker and then by the editor's own
  allow-list (so a program with a `richtext` carries the `html` battery,
  fetched on the first paste of HTML); a picture put in as a file is handed to
  `picture=`. Refused: a document nothing keeps (`H400`), a tool it has not
  (`H401`).

- **Search that grows.** `search` indexes are segments: `search.find` takes
  one segment, a list of them or a searcher, and ranks across them with one
  set of statistics (a document scores the same whichever segment it is
  in); `search.merge([a, b], {removed})` joins them (the same bytes as
  indexing their documents at once); `removed: [ids]` and `search.remove`
  leave documents out, and the same id in a later segment hides the earlier
  copy. `search.open(segments)` loads them once in a worker of their own
  (a **searcher**: `search.add`, `search.remove`, `search.close`,
  `search.count`), so 500,000 short documents in 40 segments answer a
  two-word query in 3 to 54 ms on a main thread slowed down four times
  (bench/search). Documents may have named fields (`{id, fields: {subject,
  body}}`, eight at most) with weights at query time (BM25F); a query may
  say `"a phrase"`, `prefix*` and `field:word`, and `{all: true}` asks for
  every word. Each hit has `matches`, the positions of what it matched in
  each field, and `search.marks(text, query)` gives where the words are in
  a text, for a snippet. Case and accents are folded (NFKD less accents,
  lower case; `ß` is `ss`, `ı` is `i`, `ø` `o`); Chinese, Japanese and
  Korean are indexed as pairs of characters. `search` may be called in an
  `off fn`. **Changed:** an index made before this is refused (`this is not
  a segment`): make it again; a segment's format is named in its first
  bytes and will be read by every later Mote. A hit's score for a plain
  `{id, text}` index is as it was.

- **Calls that prove who is on the other end**: `rtc.join(room, {verify:
  key})`. On every connection each side sends, over the call's own
  channel, an HMAC-SHA-256 under the shared key of both DTLS fingerprints
  (its own first) and the room; until the other's proof is checked
  nothing of the page's is sent on it and nothing of the peer's is played
  or shown. A peer whose proof does not match, or who sends none within
  ten seconds, is `"refused"` and its connection closed, so a back end
  that replaces the fingerprints to stand in the middle of a call is
  refused by both sides. A peer has `verified`, `error` and
  `fingerprints` (`{local, remote}`, in every call); its `state` may be
  `"verifying"` and `"refused"`. **`relay: true`**: the page's connections
  go only through the TURN server (`iceTransportPolicy: "relay"`), so no
  peer learns its address; the join fails when the back end names no TURN
  server. **Ringing** over the open line: `call.ring(accounts)` offers
  the call to people not in the room, on every open page of theirs the
  guard admits them on; `rtc.rings()` is what is offered to this page's
  person, `rtc.decline(id)` turns one down, and the caller follows each
  in `call.rings` (`ringing`, `answered`, `declined`, `missed`,
  `offline`, with when). The calls page says what keeping rooms in
  Postgres would take.

- **A push the app's own code opens**: `on push.received(p)` runs in the
  service worker when a push arrives, also with no page open, with `db`
  (the page's store: a key handle kept there opens what came), `crypto`
  (but its batteries), `notify.show`, plain fns and `server fn`s. It is a
  file of the build of its own, `push.js`; the page carries none of it.
  What needs a page is refused, with the fix (`H425`–`H429`). A push it
  shows nothing for is shown as the app's name and "Something new", never
  what the push carried. Under `update=ask` the worker runs only the
  handler of the build the app keeps. `notify.show(title, body, {actions,
  data, url, id, tag, silent, renotify, sticky})` shows buttons, and `on
  notify.opened` is told which (`n.action`); with no window open, the one
  opened is told too (in a program that uses either). An app whose page is
  only the bytes it was before is unchanged.
- **The installed app**, on the `app` line: `id=`, `scope=`, `share=`
  (a share target: text, links, kinds of files, taken by the service
  worker), `handles="mailto"` (links), `opens=".eml"` (files),
  `shortcuts="New: #/compose; …"`; and `on app.handed(h)` hears what was
  given (`H430`–`H434`). Unsaid, the manifest is what it was.
- **Fixed**: an `update=ask` app that never says `app.build()` failed as
  its page started (`APB is not defined`).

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
