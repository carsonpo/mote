# Changelog

Every change people can see, newest first. Versions follow
[semantic versioning](https://semver.org); before 1.0 a minor version may
change what a program means, and says so here.

## Unreleased

- **Mote is written in Flint.** The compiler, the batteries and the desktop
  shell, which were Rust, are [Flint](https://github.com/carsonpo/flint) now,
  and say and build the same. `./build.sh` and `./build.sh compiler` make
  `build/mote` ([README](README.md#build-and-run)); `cargo install` no longer
  does. The batteries are smaller (0.8 MB gzipped in all, from 1.1), and a Mac
  also makes the compiler and the desktop shell for Linux (x86-64, ARM64) and
  Windows. Not made for now: a compiler for Macs with Intel processors. The
  last version in Rust is the tag `last-rust`.

- **Route-level code splitting for pages.** Standard builds (`mote build`) and `mote dev` now split non-trivial top-level `route` arms — along with components, fns, and heavy runtime parts (`CH`, `ED`, `RX`, `TM`, `BX`, `FL`, …) exclusive to that route — into hashed ES module chunks (`assets/r.<slug>.<hash>.js`) loaded on demand via `import()`, with `<link rel=modulepreload>` for `/` and full `policy=strict` CSP/Permissions-Policy and `routes=paths` support (`--single` stays inline; [Routes](docs/markup.md#routes)).

- **Typed numeric lists (`f64[]`, `i32[]`, `f32[]`, `u32[]`), integer types, `mut` parameters, and WASM zero-copy / in-place updates.** Construct typed arrays via `f64.new(n)`, `f64.of([...])`, or `f64.shared(n)` (persistent WASM linear-memory views backed by a non-mutating `WeakMap`); `int`/`i32`/`u32`/`f32`/`f64` stay native in `wasm fn` with hoisted `(data_ptr, len)` locals and a direct JS-to-WASM fast path; `mut` parameters (`fn f(mut xs: f64[])`) allow in-place writes in both JS (notifying `state` when called from an `action`) and WASM (in-place write-back and zero-duplication return); `for x in xs` over arrays, typed arrays, and bytes compiles to an indexed `for` loop; H030 checks are now consistent across entry points via interprocedural state-flow analysis ([Types](docs/language.md#types)).

- **Headless execution and library builds (`mote run`, `mote build --lib`).** Run any top-level `fn` headless in Bun with JSON arguments (`mote run file.mote --fn name --args args.json`) or emit a standalone ES module (`mote build file.mote --lib --out mod.mjs`) without launching a browser ([mote run](docs/cli.md#mote-run)).

- **Off-thread long `server off fn`s with streaming progress and cancellation.** `server off fn` runs on a Bun Worker thread (both when called from a page and when called from another `server fn`) so heavy work never blocks other RPCs or `SIGTERM`, with `progress(v)` and `cancelled()` on the back end and `progress(action)` and `cancel(action)` on the page ([server off fn](docs/back-end.md#server-off-fn)).

- **Text and bytes `data ... from`, lambda return types and block bodies, and `xlsx.write` column widths.** `data page: text from "./file.html"` and `data raw: bytes from "./file.bin"` embed files on page and back end; lambdas accept return types `(a: T): R => ...` and multi-statement block bodies `x => { let ...; return ... }`; `xlsx.write` accepts `widths: number[]` per sheet alongside `columns: [{width}]` and `freeze` ([Types](docs/language.md#types), [Tables](docs/tables.md)).

- **With the rooms of calls in Postgres, a join asked twice at once no
  longer faults.** Two joins of one id that waited for the database
  together (a page asks as its line opens and again once it is open, or two
  lines of one person) kept the notes that came meanwhile under one key:
  the second's list replaced the first's (what had come before it was
  lost), the first let in took it away, and the second was let in and then
  failed, `undefined is not an object` in part `RTS`, logged as a fault. Each join waits with a list of its own now,
  and each let in is sent them
  ([more than one process](docs/calls.md#more-than-one-process)).

- **With the models in Postgres, a statement given a fraction where it was
  first given a whole number no longer fails.** A statement kept by name on
  its connection was kept with the types of its first values, so a later
  `0.5` was sent as that first `int8` and refused (`22P02`, `invalid input
  syntax for type bigint`), and the call failed: a `limit 30 per minute`
  (or `7 per hour`, `5 per day`) asked after a limit of a whole number a
  second, a `number` field given `1.5` after `1`, a batch of `mote migrate
  --to postgres`. It is kept now for each set of types
  ([values and their types](docs/back-end.md#values-and-their-types)).

- **`MOTE_SQL` reads `sslrootcert`**: `system`, as PlanetScale's string
  says it, checks the certificate against this machine's authorities and
  Bun's own (`verify-full`; a weaker `sslmode` beside it stops the back end
  as it starts, as libpq has it), and a file is read as the authorities,
  with `sslmode=require` checking the chain as libpq does. The postgres
  extension takes `sslrootcert=system` too. `MOTE_SQL_CA` is read beside
  them ([settings](docs/back-end.md#settings)).

- **On a Bun before 1.4.5, TLS connections of the back end's own trust
  Bun's authorities.** Its `Bun.connect` checked against none (every public
  host `UNABLE_TO_GET_ISSUER_CERT_LOCALLY`, seen on 1.3.2 and 1.3.4, and
  `NODE_EXTRA_CA_CERTS` passed over), so `MOTE_SQL` with `verify-full`,
  `tcp.open(…, {tls: true})` and the extensions on it refused every
  certificate not given as a `ca`. They are given Bun's own list and
  `NODE_EXTRA_CA_CERTS`'s file now; on 1.4.5, Bun's own as before
  ([which Bun](docs/back-end.md#which-authorities-which-bun)).

- **`mote dev` takes a change whole** ([cli.md](docs/cli.md#mote-dev)): a
  save is waited out until the files stop changing, and a file saved again
  while it was built is built again; the back end's build is written into a
  folder of its own and renamed into place once complete, with the page
  beside it (the back end asked for the page on its own port no longer
  answers `ENOENT …/index.html`); calls, files and routes asked for while the
  new back end starts wait for its `/readyz` (as long as 5 seconds, then
  `503` with `Retry-After: 1`); a build that fails leaves the last good back
  end answering, and the page is the error with `503`, `Retry-After: 1` and
  `x-mote-build: failed`. The page and every answer passed on carry
  `x-mote-build`, the number of the build that answered.

- **`re`, `url`, `xml`, `cbor`, `fmt` and `time` in an `off fn`**
  ([reactivity.md](docs/reactivity.md#workers)): pure code that runs
  anywhere can now check and take apart text in a worker, with the same
  answers as on the page and on the back end. `re`'s engine is made in the
  worker from the module the page fetched (once, for the page and all its
  workers; inside the page in a page of one file); a page that uses no
  pattern fetches nothing. `fmt` and `time` only where the app has no words
  of its own (with words, the page chooses their language).
- **`H084` names what an `off fn` reached and where**: each fn between and
  its line, the name or call no worker has, why, and the fix: `` `off fn
  check` calls `validate` (line 4), which reads `k` (line 3): `k` is state of
  the page's, which a worker has none of (pass it in as a parameter) ``.
- **A fn of the back end's is no worker's**: an `off fn` that calls a
  `server fn` is `H084` (call it in the action and hand the `off fn` its
  answer), where it was built and then failed in the worker; and a plain fn
  that loops and calls one stays on the page.

- **The key-bytes check (`H460`) says each call by what that call hands it,
  keeps fields apart, and says the way the bytes went**
  ([data.md](docs/data.md#key-bytes-kept-or-shown)). A fn's answer is key
  bytes only where that call hands it key bytes that reach its answer by a
  way that does not pass through the host's crypto (a seal, a signature, a
  hash, a MAC): a helper that joins key material in one call and public
  pieces in another gives back key bytes in the first only, and a fn that
  seals or signs with a key gives back a ciphertext or a signature. Random
  bytes a fn makes are each call's own (a key where that call's are used as
  one). A record keeps its fields apart through fns, their parameters,
  states and lists (`keys.loginId` beside `keys.loc`), to four fields deep.
  The message names where the bytes were made (and its line), the names and
  calls they went through, and the argument and field they reach:
  `` `log` would write out key bytes: what `crypto.hkdf` gave (line 7) → `ikm` → `cat(…)` (its argument 1) → `both`, in argument 2 of 2 ``.
  Nothing the check refused before in Mote's own programs is let through,
  and nothing new is refused in them; a program's output is the same bytes.

- **The docs site as plain files: `docs/site/build.sh --static [--out DIR]`**,
  for a host with no back end (Workers Static Assets, Pages, any file host).
  The program is `app.mote` with its back end left out (its `server` items,
  found by `mote tree`, and `usage=`) and `docs/site/static.mote` in their
  place: Edit is not offered on examples, no call is made, and nothing is
  sent to a usage door. Every page is drawn at build as `<page>/index.html`,
  with its headings' anchors; each heading's address is a small file that
  leads to the page at it; `/#/…` addresses open their page as before; and
  the folder has `sitemap.xml`, `robots.txt` (with `MOTE_URL`), `llms.txt`,
  the `.md` copies, `404.html`, the service worker, the manifest, `og.png`,
  and a `_headers` with what the back end sent (nosniff, a referrer policy,
  `frame-ancestors 'self'`, `no-cache` for pages and `sw.js`, `immutable`
  for `assets/`). The site with its back end builds as before, byte for
  byte. Tests: `real_docs_static`.

- **`mote serve` reads all of `_headers`**, as Netlify and Cloudflare do
  ([cli.md](docs/cli.md#mote-serve)): every rule whose pattern matches the
  path, `*` and `:name` in patterns, headers two rules set joined, `! Name`
  to take one away, and a `Cache-Control` of its own in place of `mote
  serve`'s. (It read only the lines under `/*`.) **`mote serve --404`**
  answers an address with no file with `404.html` and the status 404, as a
  host told to does (`not_found_handling: "404-page"`).

- **`db` is the app's, at every route.** Its store was named for the path
  the page was at, so in an app whose routes are paths a record written at
  `/signup` was not there at `/account`. It is now named for the app's root
  (the page's `<base href>`, or the folder of its address; in the service
  worker, the folder of `sw.js`). The stores an older build kept for each
  path are moved in by the first `db` call and then deleted: a key the
  app's store has keeps its value, else the first old store by name gives
  it ([data.md](docs/data.md#db)). An app of routes after `#` at `/` or at
  `/app/` keeps the name it had.

- **Under `update=ask`, a build that never starts is not kept for ever.**
  A page tells the service worker it started once it is drawn; a build
  that has never started in this browser, whose window is still open 20
  seconds after it was opened without saying so, is left for the build
  that waits or the server's newest, every window loaded again, and the
  page hears `on app.update` with `forced: true`. A build that has started
  once is never left without the person's word
  ([delivery.md](docs/delivery.md#a-build-that-does-not-start)). The
  worker's own bytes change (a newer Mote's worker, as before, keeps the
  build it finds).

- **A file of a build that differs from its line in `build.txt`** is said
  with the likely cause, a CDN that changes pages on the way, and
  [delivery.md](docs/delivery.md#what-a-server-may-change) says how to turn
  Cloudflare's rewriting off.

- **A `fail` whose words wait loads.** `fail(f() else "…")?`, or words with
  any wait in them (a call to the back end, a model read on the back end, a
  stream's rest), in an action, a fn that waits or a `server fn`: the words
  are worked out first, then thrown. Before, the `await` stood in a plain
  arrow, and the page's module (or the back end) did not load at all
  (`SyntaxError: Unexpected reserved word`), with nothing said by `mote
  check`, `mote build` or `mote test`. A `fail` whose words wait for nothing
  is written as it was.

- **A fn nothing calls leaves nothing behind in the page.** A plain fn that
  no page and no back end reaches is written only to be checked and thrown
  away; what it would have needed is now thrown away with it. Before, a page
  could be built calling `WK(…)` (a worker's battery or a hash written out,
  in such a fn) or `MWS(…)` (a model's write in it: `pkg:mail/mail.mote`'s
  `mailSuppress`) with neither in the page: `ReferenceError`, and the page
  stopped before it drew.

- **A fn no page reaches may write into what it was handed**, as a `server
  fn` may (`H030` is for a fn a page reaches, where what it is handed may be
  the page's state). The mail library's `auth.mote` (its SPF count) and the
  rest of `extensions/mail` build into a program with a page whose state is
  a list; [mail-library.md](docs/mail-library.md).

- **The build reads back what it wrote**
  ([testing.md](docs/testing.md#what-the-build-writes-read-back)): a page's
  script, the back end and the push handler's script that would call a part
  of the runtime they do not carry (`H535`), or that would not load
  (brackets that do not pair, an `await` outside an `async` fn: `H536`), are
  refused by `mote check` and `mote build` as a fault of Mote's, with where.
  `tests/built_js.sh` builds every program of the repository both ways and
  has Node read every script of every build.

- **Passkey checks a program's own sign-in can call**:
  `extensions/passkey/check.mote` (`use "pkg:passkey/check.mote"`), with no
  model, `server fn` or action of the extension's.
  `passkeyCheckCreate(made, {challenge, rpId, origins, userVerification,
  attestation, roots})` gives `{credential, key, alg, counter, aaguid, backup,
  flags, verified, fmt, attestation, attested}`, the attestation statement
  checked where it is asked for and its chain followed up to `roots`;
  `passkeyCheckGet(got, {challenge, rpId, origins, key, alg, counter,
  userVerification, id, userHandle})` gives `{counter, flags, verified,
  authenticator, clientDataHash}`. UV is asked for unless said otherwise; the
  challenge is compared in constant time; an answer's signature is checked
  whatever came before it. Every refusal is one failure, the kind
  `"invalid"` and the words `That passkey could not be checked.`; the cause
  is only in `err.log`. The extension's own sign-in is built on them, and
  says what it said before
  ([second-factor.md](docs/second-factor.md#checks-for-a-sign-in-of-the-programs-own)).

- **`fail(words, {kind, data, log})`**: `log` is a cause for the back end's
  log that no caller is told: `err.log` under `else err =>`, and `cause` on
  the line of a `server fn`'s call that ended with it; no answer to a page
  carries it ([back-end.md](docs/back-end.md#when-something-fails)). A
  program that says no `log` builds as before.

- **A passkey's result handed to a fn that runs in a worker** (`off fn`, or
  one the compiler sends there) keeps its hidden PRF output (`prf.first`,
  `prf.second`), and so does one a worker gives back: before, a structured
  copy left `prf` behind, and the fn failed reading `made.prf`. Still never
  in what goes to a back end, a log or `JSON.stringify`. A page with no
  passkeys, or no workers, builds as before
  ([second-factor.md](docs/second-factor.md#a-key-from-a-passkey-the-prf-extension)).

- **The mail queue keeps its message as a stored file** (`MailQueued.message`,
  [mail-library.md](docs/mail-library.md)): whichever back end takes the next
  try has it, from an empty data folder too, and with `MOTE_FILES` it is in
  the object store. The file at `path` is taken away as it is queued. A
  `migrate` block carries rows an earlier build queued (their message only a
  file of the data folder) as the new build first starts.

- **`mote check --disk`, and what a back end says of its disk as it starts**,
  count a program's `log`s and `fact`s as kept in Postgres where its models
  are (`MOTE_SQL=postgres://…`), unless `MOTE_LOG_FILE` or `MOTE_ANALYTICS`
  keeps them elsewhere ([containers with an ephemeral disk](docs/back-end.md#containers-with-an-ephemeral-disk)).

- **`mote migrate app.mote --to postgres --data data`** moves an app's data
  from the SQLite files of its data folder into the Postgres database
  `MOTE_SQL` names, for the same build to run on
  ([back-end.md](docs/back-end.md#moving-an-app-from-sqlite-to-postgres)):
  the schema made by the back end's own code, the models (rowids carried as
  `mote_rowid`), `migrate` blocks run, `server at` moments, webhook ids,
  answered calls, jobs (waiting ones keep their schedule and tries),
  accounts, sessions, second factors, API keys, token keys, and notify's
  inbox and devices, copied in batches that a second run goes on from after
  an interruption; every table counted and summed on both sides; refused
  while a back end has the folder open, at a target that holds this
  program's data (`--replace`) or another program's; `--dry-run`. Leases,
  `mote_changes` and the in-memory limit counts are not copied. Logs
  (`log.sqlite`'s segments into `mote_log_rows`, offsets as they are) and
  facts (`analytics.sqlite`'s tables and rollups) are copied and summed
  too, unless `MOTE_LOG_FILE` or `MOTE_ANALYTICS` keeps them elsewhere.
  With `MOTE_FILES` set, the stored files of `files/` are sent to the
  object store after their rows, and listed there after; the push key
  (`vapid.json`) becomes the row of `mote_vapid`, checked, so devices
  signed up before are still reached.
- **A stored file no row knows is never deleted by the sweep** ([back-end.md](docs/back-end.md#files-no-row-knows)):
  in `files/` (it was, after an hour) and in a `MOTE_FILES` store, it is kept
  and counted in the log; `MOTE_FILES_SWEEP_UNKNOWN=1` deletes them, once
  someone has checked the database is the right one. A back end at an empty or
  older database no longer deletes the files people kept.

- **The key pushes are signed with, for every back end** ([back-end.md](docs/back-end.md#the-key-pushes-are-signed-with)):
  with the models in Postgres it is one row, `mote_vapid`, made once (a
  `vapid.json` already there is the one kept), so a device enabled through
  one back end is reached from any, and after a disk is lost. `MOTE_VAPID`
  (a secret) gives it instead. Without either, `vapid.json` as before.
- **`mote check --disk`** says what a back end keeps on its own disk and what
  keeps each elsewhere; a back end says it once as it starts where its models
  are in Postgres or `MOTE_DISK=ephemeral` (`MOTE_DISK=kept`: never)
  ([containers with an ephemeral disk](docs/back-end.md#containers-with-an-ephemeral-disk)).

- **A model's stored files in an object store** ([back-end.md](docs/back-end.md#stored-files-in-an-object-store)):
  `MOTE_FILES=s3://<bucket>/<folder>?endpoint=…` with `MOTE_FILES_KEY_ID` and
  `MOTE_FILES_SECRET` keeps the bytes of `file` fields in Cloudflare R2, S3 or
  any S3-compatible store, each under `<folder>/<id>`, instead of `files/` in
  the data folder. Uploads go to the store as they arrive (in parts of 8 MB,
  as R2 takes them), files are served from it as they come with the same
  rules, headers and ranges, and a file goes with its row as before (a sweep
  takes what a store that did not answer, or a stop, left). With `MOTE_SQL`
  in Postgres, nothing a program keeps in models needs the back end's disk:
  [containers with an ephemeral disk](docs/back-end.md#containers-with-an-ephemeral-disk)
  lists what to set and what is still there. Unset, nothing changes.
- **Logs and facts in Postgres** ([analytics.md](docs/analytics.md#in-postgres)): with the
  models in Postgres (`MOTE_SQL=postgres://…`), every `log` is kept there (`mote_log_rows`,
  `mote_log_segments`, `mote_log_readers`, `mote_log_head`) in place of `log.sqlite`, and every
  `fact` is a table there in place of `analytics.sqlite`, so a back end keeps nothing of them on
  its own disk. Several back ends append to one log at once, in order and with no gap a reader
  could skip (an append locks the log's head row to its commit); the consumers' places and leases,
  retention and the capture door work as before; the questions are Postgres's SQL and answer as
  SQLite's do; `Event.dialect()` may say `"postgres"`. `MOTE_LOG_FILE` and
  `MOTE_ANALYTICS=sqlite:…`/`clickhouse://…` still choose those. A program without
  `MOTE_SQL=postgres://…` is unchanged.
- **A browser test whose port another program holds is skipped, not run
  against that program** ([testing.md](docs/testing.md#tests-all-sh)).
  Before a test starts, `tests/all.sh` looks at each port it surely uses
  (TCP on 127.0.0.1, ::1 or every address; UDP where bound); one held by a
  program that is not the run's gives `skip   real_x   port N held by pid P
  (command, cwd …)`, counted apart from ok and FAILED, and not a failure
  unless `STRICT_PORTS=1`. `ready` and `listening` wait until the listener is
  the test's own server or a process it began. Nothing else is stopped.

- **The image is Bun 1.4.5**: a build's `Dockerfile` says `FROM oven/bun:1.4.5-slim`
  (it said 1.2.20). The back end passes the same checks under 1.4.5 and 1.2.20
  ([back-end.md](docs/back-end.md)); an app already deployed is unchanged until it is
  built again.
- **Sealed files and derived keys** ([data.md](docs/data.md#sealed-files)):
  a key `crypto.hkdf(…, {as: "aes"})` derives seals and opens files, and
  the bytes the same derivation gives open them too. The file key stays
  made by AES-GCM over the file's nonce, not by HKDF, since an AES key the
  host keeps cannot be HKDF's material; data.md says why. The format is
  unchanged (version 1).

- **The back end under Bun 1.4 as under Bun 1.2.** `tcp.open` and
  `startTls` check a certificate as before under both (Bun 1.4 calls a
  handshake failed when the name is wrong, and the runtime had taken that
  for a broken handshake: a connection given its authority as `ca`, a
  pinned one, one with `verify: false`, STARTTLS, Postgres over TLS and
  opportunistic STARTTLS in mail failed). A message on the open line over
  `MOTE_LIVE_MESSAGE` closes it with 1009 ("message too big") and a line of
  the log under both (Bun 1.2 closed it unlogged, with no code). A `HEAD`
  of an answer that goes as it is made says no `content-length` under both
  (Bun 1.4 said 0). A 204 says no `content-length` (RFC 9110), but under Bun
  1.2, which adds one itself. `w.protocol` of `ws.open` is now documented
  (always `""` under Bun 1.2).
- **`crypto.jwt.verify` takes an Ed25519 JWK whose `alg` is `"Ed25519"`**
  (RFC 9864's name for it, which Bun 1.4's WebCrypto writes when it exports
  one) for an `EdDSA` token, as one whose `alg` is `"EdDSA"`.

- **A back end's stacks read the same under Bun 1.4 as under Bun 1.2**: the
  frames Bun 1.4 adds for the awaits that led to a fault are left out where
  they are the runtime's or Bun's (an `every` block's fault no longer gains
  an `in Mote's runtime: BG` line).

- **The `job fn` queue in Postgres waits out a database that cannot be
  reached** (a restart) without logging a fault each time it looks: the
  back end already says it, as a `listen` warning every ten seconds at most.

- **Key bytes are refused where they would be kept or seen**
  ([data.md](docs/data.md#key-bytes-kept-or-shown)). The compiler follows
  what `crypto.hkdf`, `crypto.pbkdf2`, `crypto.argon2id(…, {bytes: true})`,
  `crypto.x25519.shared` and `crypto.mlkem768.decaps` give, the private
  parts of key pairs, a passkey's PRF output, and random bytes the program
  uses as a key, through `let`s, text, slices, joins, records and the
  program's own fns and components, and refuses them in a `persist` state,
  `store.set`, `db.set`, `log`, `toast`, `fail`, the page's text and the
  arguments of a `server fn` (`H460`), in a page, a worker and the back end.
  Ciphertexts, signatures, hashes, public keys and handles go anywhere.
  `crypto.reveal(x)` says a value is meant to be seen (a recovery key shown
  once). **A program that kept or showed such bytes no longer builds**: seal
  them, keep a handle, or say `crypto.reveal`.

- **HKDF into a key the host keeps** ([data.md](docs/data.md#a-derived-key-that-is-never-bytes)).
  `crypto.hkdf(material, {salt, info, as: "aes"})` derives an AES-GCM key
  with WebCrypto's `deriveKey`, which `crypto.aes.seal` and `open` take and
  nothing reads back: the derived key is never bytes. `crypto.hkdf.key(raw)`
  holds key material the same way, and `crypto.hkdf` derives from it;
  `as: "hkdf"` gives material to derive from again. In a page, a worker and
  on the back end; `H461`–`H463`. Tested against RFC 5869's cases
  (`tests/all.sh real_derived`). And an `off fn` that calls `crypto.hmac`,
  `crypto.pbkdf2` or `crypto.hkdf` but not `crypto.hash` no longer fails
  in its worker (`shb is not defined`).

- **A create that loses fails with the kind `taken`**
  ([back-end.md](docs/back-end.md#a-create-that-loses-taken)). A row whose
  key, or a value of a `unique` field or set, another row has (`add`, `set`,
  `put`, inside `atomic`, and what the database itself refused), and an
  address another account has (`auth.create`, `auth.signUp`,
  `auth.setEmail`), fail with `err.kind == "taken"` and `err.data` `{model,
  fields}`, in SQLite and Postgres, and in the page where a write that
  showed at once is taken back. The words are as they were. **What changed:**
  these were of the kind `"said"`; a program that asked `"said"` to find
  them asks `"taken"`. Two `auth.signUp`s at once for one address: the
  second is `taken`, where it could be a fault. A Postgres statement that
  was parsed and then refused (a key there) keeps its prepared name, so the
  next statement on that connection is not refused for reusing it.
- **`err?` in an `else` handler** passes the failure on as it came, kind,
  data and id with it: `T.add(row) else err => (err.kind == "taken" ? none :
  err?)` ([language.md](docs/language.md#a-call-that-can-fail)). It was
  refused (`H080`) before.
- **`body=` on a route or a `server fn`**: the most bytes it may be sent, in
  place of `MOTE_MAX_BODY`, more or less. A route is answered 413 before it
  runs when the request says it is longer, and a body sent with no length is
  read no further than the cap
  ([back-end.md](docs/back-end.md#how-much-may-be-sent-body); `H480`). A
  program that says none is built as it was.
- **A back end with no page answers 404** at an address that no route and
  no file is ([back-end.md](docs/back-end.md#routes)). It answered with its
  empty page, 200. A program with a page (routes after `#` or paths) answers
  such an address with the page, as before. The example store
  (`tests/store`) makes a block once with `taken`, where it asked `has` and
  then added in an `atomic` block, and caps its PUTs and DELETEs with
  `body=4096`. `tests/all.sh real_back_edges`.

- **Calls across back ends, and `notify` in Postgres**
  ([calls.md](docs/calls.md#more-than-one-process),
  [back-end.md](docs/back-end.md#notifications-and-calls-in-postgres)).
  With the models in Postgres (`MOTE_SQL=postgres://…`), several back ends
  behind one address share their calls' rooms: members whose lines are held
  by different back ends see each other, connect, prove each other
  (`verify`) and ring each other. Who is in which room is a table
  (`mote_rtc_member`; joining counts the room, `MOTE_CALL_MAX`, under a
  lock of the room's); what a page says to a member another back end holds
  goes to that back end with `NOTIFY` on a channel of its own (a note
  longer than 8000 bytes in a row the notification names; behind a pooler
  with no `MOTE_SQL_DIRECT`, every note a row, looked for every `poll` ms);
  each back end beats every `MOTE_CALL_BEAT` seconds (5) and one silent for
  three beats is gone with its members, which the others' pages are told.
  A line that comes back on another back end is let in again as the same
  peer, and the call goes on. A ring reaches the lines and devices of the
  person rung on any back end, and is declined, answered or missed there.
  `notify`'s inbox and devices are kept there too (`mote_inbox`,
  `mote_device`, in place of `mote_notify.sqlite`), so every back end sends
  to the same devices. Unset, or in a program with no models, nothing
  changes; a program with neither calls nor `notify` builds to the same
  bytes. `tests/all.sh real_pg_rooms`.

- **Sealed files, and an SMTP spool that is never plain on the disk**
  ([data.md](docs/data.md#sealed-files),
  [mail-library.md](docs/mail-library.md#where-an-arriving-body-is-kept-the-spool)).
  `fs.writer(path, {seal: key})` writes a file encrypted as it is made, and
  `fs.open(file, {seal: key})` reads it back a chunk at a time with every
  call a reader has: AES-256-GCM in chunks of 64 KiB (the STREAM
  construction, a key of the file's own drawn from the one given, the
  chunk's number and the last chunk marked in each nonce), its format
  written down for other programs to read. A bit changed, a chunk moved,
  dropped or added, a file cut short or another key are refused, kind
  `"damaged"`. The key is 32 bytes or what `crypto.aes.key` gave. In a page,
  an `off fn` and a `server fn`. `seal` is written out where the call is
  (`H475`) and never with `append` (`H476`). The mail extension's SMTP
  server takes `fn smtpSpool()` (or `SMTP_SPOOL`): `"file"` as before
  (unsaid), `"sealed"` (under `fn smtpSpoolKey()`, else a key of each
  message's own that nothing keeps), or `"memory"` up to `SIZE` (past it,
  552, never written to the disk instead); `smtpOpen(m)` reads a message
  whichever it is, and the parser and DKIM read through it.
  `SmtpMessage` has `spool`, `data` and `key` besides. `tests/all.sh
  real_mail_spool`.

- **Fixed: a back end's `c.readUntil` could miss what it looked for**
  ([back-end.md](docs/back-end.md#connections-of-its-own)) when part of
  what it had already searched was read before more came: it looked again
  from a place counted in the bytes held before, past the end it was
  waiting for, and waited on (to its time-out, or for ever). An SMTP
  session whose last line came in a packet of its own, after one read from
  the packet before, never ended. `tests/all.sh real_mail_spool` ("a line
  cut in two by a pause").

- **The legacy multi-byte character sets alike everywhere**
  ([language.md](docs/language.md#the-legacy-multi-byte-sets)).
  `b.text(label)` reads Shift_JIS, EUC-JP, ISO-2022-JP, GBK, gb18030 (its
  four-byte ranges too), Big5 (with Hong Kong's extensions) and EUC-KR with
  a battery of Mote's own, `batteries/charsets`: the WHATWG Encoding
  Standard's decoders as it writes them, error handling and all, over tables
  made from its index files at a pinned commit (`tools/charset-tables.mjs`,
  with each file's SHA-256). The same in a page, a worker and a `server fn`,
  so a message parses the same everywhere: before, the back end read a part
  in one of these as UTF-8, else windows-1252, and a page used the browser's
  decoder, which in Chrome parts from the standard on some malformed Big5
  and ISO-2022-JP. Only a program whose `b.text` can be given one of these
  labels carries it: inside the back end (about 90 KB deflated), and as a
  file a page fetches before the code that reads one runs (178 KB, 88 KB
  gzipped), as `re`'s engine is; `b.text("latin1")` brings nothing, and a
  program that reads none of these builds to the same bytes as before.
  `tests/all.sh real_charsets` reads every pointer of every index and every
  code point the standard's encoder writes, and some hundreds of thousands
  of malformed records, in all three places, and compares the browser's own
  decoder record by record; `real_mail_lib`'s message has a Shift_JIS and a
  Big5 part.

- **Passkeys' attestation checked** ([second-factor.md](docs/second-factor.md#attestation-checked)).
  Where a program asks for attestation (`passkeyAttestation()` other than
  `"none"`), the passkey extension checks the statement as WebAuthn Level 3
  section 8 has each format (`packed` with `x5c` and self, `fido-u2f`,
  `tpm`, `android-key`, `apple`, `none`), refuses a passkey whose statement
  does not hold, and follows its certificates up to the roots the program
  names for its make and model (`fn passkeyRoots(aaguid: string):
  string[]`, PEM or folders). `passkeyMay` is told `about.attested` and
  `about.attestation` (`{fmt, trust, root, rootSubject, aaguid, why}`), so
  a rule of security keys only is `about.attested && !about.backup`; each
  passkey keeps its `trust` and `root` (`passkeyList()`). The FIDO Metadata
  Service's BLOB is read by `pkg:passkey/metadata.mote` (`passkeyMdsLoad(blob,
  root)`, `passkeyMdsRoots(aaguid)`), checked up to the root the program
  pins. A program that asks for no attestation is checked as before; one
  that asked for it before and named no roots now has its statements
  checked, and none `attested`. Revocation is not checked. `tests/all.sh
  real_attest`.
- **`crypto.cert` reads a certificate whole, and `crypto.cert.chain`
  checks one up to a root** ([data.md](docs/data.md#certificates-read-whole-and-their-chains)).
  `crypto.cert` takes PEM or DER `bytes` and gives, beside what it gave,
  the signed part (`tbs`), its `signature` and `sigAlg`, the names as DER,
  the basic constraints (`ca`, `pathLen`), `keyUsage`, `extKeyUsage`,
  `altNames`, the FIDO extensions (`aaguid`, `transports`), Android's key
  description, Apple's nonce, and every extension as it came.
  `crypto.cert.chain(leaf, intermediates, roots, {at})` checks each
  signature (ECDSA P-256/P-384/P-521, RSA PKCS #1 v1.5 and PSS, Ed25519;
  SHA-1 refused), each certificate's dates at `at`, and that each
  certificate between leaf and root is a CA that may sign and whose path
  length allows what is below it. The back end's; a program that reads no
  certificate carries none of it.

- **Several people editing one `richtext` at once**
  ([kit/richtext.md](docs/kit/richtext.md#several-people-at-once)).
  `richtext value=doc log=entries send=post`: the editor hands `send=` its
  edits as units to store (seal them with `crypto.aes`; the server only
  keeps them in order and numbers them), takes the list's entries from
  `log=` as they come, draws the others' edits where they fall with the
  caret, the selection and the undo history moved past them (Mod+Z takes
  back only one's own edits), and leaves a word being composed alone until
  it ends. Operational transformation over the server's order, done by every
  copy alike, so every copy that has taken the same list holds the same
  document; a page offline for a while sends its edits when it is back.
  The same merge as values in a page, a worker and a `server fn`:
  `richtext.copy`, `richtext.edit`, `richtext.take`, `richtext.snapshot`,
  `richtext.transform`. `log=` with no `send=`, or the other way round, is
  refused (`H500`). A program whose `richtext`s say no `log=` is built to the
  same bytes as before. `tests/all.sh real_richtext_merge real_together`.

- **The browser tests, quicker to run** ([testing.md](docs/testing.md#tests-all-sh)).
  `tests/all.sh -j N` runs N tests at once and never two that share a port,
  a folder under `tests/out/` or a thing of the machine (the clipboard, a
  full Chrome); the output is the same, in the same order. Each line says
  how long its test took, and `TIMES=<file>` keeps the times.
  `tests/all.sh --affected <git-ref>` runs only the tests that the changes
  since that ref touch (`node tests/entries.mjs affected <ref> --why` says
  why each). Ports are locked across checkouts (`/tmp/mote-test-ports`),
  whatever `TMPDIR` a run has. A test waits for its back end's `/readyz` (or
  for a listener) in place of a fixed sleep after starting it. Without
  `MOTE_BIN`, an up-to-date `compiler/target/release/mote` is used as it is,
  and a run of more than ten tests builds that one rather than the debug
  compiler. `MOTE_TEST_SIZE=quick` makes `real_mail_lib`'s mbox 1 GB.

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
