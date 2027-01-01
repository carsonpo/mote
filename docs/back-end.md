# The back end

`server fn`, signing in, `live` values, events, notifications, routes for
other services to call (`server route`), sending mail, other programs (`proc`), folders
(`fs.folder`), work of the back end's own (`server start`, `server every`,
`server at`, `detach`), work that is done later (`job fn`), calls between back ends (`extern server fn`, `requires peer`), the
back end described (`api.json`, `mote build --api`), guarding a call (`rule`,
`requires`, `limit`), secrets (`secret`), acting as someone (`auth.as`), who
may do what (`mote check --access`), what ships where, and running it. Back to
the [map](README.md).

```mote
// docs: whole
shape Line
  sku: string
  qty: number

shape Quote
  lines: number
  total: number

state lines: Line[] = [{sku: "door", qty: 2}, {sku: "pull", qty: 4}]
state quote: Quote? = none

// Only the back end uses this, so it is not in the page at all.
fn secretPrice(sku: string): number = sku == "door" ? 4175 : (sku == "pull" ? 650 : 0)

server fn price(order: Line[]): Quote
  let total = 0
  for l in order
    if secretPrice(l.sku) == 0 fail(`no such thing as a ${l.sku}`)?
    total += secretPrice(l.sku) * l.qty
  return {lines: order.length, total}

action ask
  quote = price(lines)?

column gap=8 padding=16
  button "Quote" press=ask disabled=pending(ask)
  if quote
    text `${quote.lines} lines, ${quote.total} cents`
  if failed(ask)
    text (failure(ask) ?? "") color=danger
```

## Mental model

A `server fn` is a fn that runs on a server, and the page calls it by name
as if it were its own. One source file holds both sides. The compiler splits
it:

- **The page** (`index.html`) holds everything but the `server fn`s and the
  fns only they use. A call to a `server fn` compiles to
  `RPC("price", [args])`: a `POST /rpc/price` with the arguments as a JSON
  list (`runtime/page/rpc.mote`).
- **The back end** (`server/main.js`) is one module that Bun runs. It holds
  the `server fn`s, every fn they reach, the runtime parts they use, and a
  table of each call's parameter types. It serves the built page too.

From the page, a `server fn` is **a call that waits and can fail**, like
`net.get`: settle it with `?` or `else`, load it with a `resource`, read
`failure(action)`.

The back end trusts nothing the page sends. Before a `server fn` runs, each
argument is checked against the parameter's declared type (`runtime/server/
serve.mote`, part `VAL`), which is why its parameters need types.

A program with no `server fn` (and no `model`, `auth`, `live`, `on`,
`server route`, `server start`, `server every`, `server at`, `job fn`, or
back-end `notify`) has no back end, and is a static site.

**Data that is rows** is declared as a `model`: the back end then keeps the
table and answers typed reads and writes checked by the model's rules, with
no `server fn` and no SQL written. That is [models.md](models.md); a
`server fn` remains the place for what a model does not say.

## server fn

```mote
server fn quote(job: Job): Quote
  let rows = sql.run(sql.open("shop")?, "select …", [job.id])?
  return priceJob(job, rows)
```

- **Parameters need types** (`H060`). What arrives is checked against them
  before the fn runs: `string`, `number`, `bool`, lists, `T?`, records and
  shapes, field by field. `json` is not checked. A wrong argument is refused
  with a message that names the place: `price: order[1].qty is to be a
  number`.
- **It cannot read the page's state** (`H090`): pass what it needs. A
  `derive` written out whole, with no name in it (`derive pageSize = 50`, a
  list of texts, a grammar read at the build), is no state: it is the back
  end's too.
- **`bytes` cross as they are**, as a parameter, in what is returned, and
  inside a list, a record or a shape either way (`server fn thumb(picture:
  bytes, width: number): bytes`). They are not turned into text: a call with
  bytes in it, or an answer, is one binary body ([the wire](#the-wire)).
  A `json` parameter cannot hold bytes, and nor can a `live` value (`H096`).
- **What a call may be sent is 16 MB at most**, bytes and all
  (`MOTE_MAX_BODY`, in bytes, changes it). More is refused before the fn
  runs: `thumb: what was sent is more than 16777216 bytes` (status 413), a
  failure the page settles like any other. For anything large, a model's
  [`file` field](models.md#files) sends the bytes straight to disk.
- **No 10-second idle cut-off on RPC calls.** Once a request passes auth,
  validation and rate-limit guards, `/rpc/<name>` lifts Bun's default 10 s
  idle timeout (`server.timeout(req, 0)`), so a `server fn` waiting on a
  slow upstream call or running longer than 10 s is not dropped by Bun
  (the page's optional `app … timeout=` sets a client-side limit; unset,
  the page waits until it finishes). Non-RPC requests keep Bun's 10 s idle
  timeout. Reverse proxies in front of the back end often enforce their own
  idle read timeout (typically 30–60 s) on plain `server fn` responses;
  use [`server off fn`](#server-off-fn) for longer work.
- **A fn only a `server fn` uses is not in the page at all.** `mote build`
  says which: `only on the back end, not in the page: secretPrice`. A fn
  both sides use is in both.
- **Whose a plain `fn` is, is decided by who calls it**; there is no word
  to write on it. Called only by `server fn`s (in any file), it is the back
  end's and may do what a `server fn` may. Called by anything of the page
  (markup, an action, a component, a state's first value, a fn any of those
  calls), it is the page's too, and must work there. **Called by nothing
  yet** (a helper offered to another file, written before its caller), it
  is in neither and is right if it would be right on either side: so
  `fn seedEmoji(ws: string)` that writes rows and reads `env` compiles
  before the `server fn` that will call it exists. When a fn of the page's
  does what only the back end can, the message names what calls it:

  ```text
  seed.mote:12:3: error[H092]: `env` is the back end's: the page has none (read it in a
  `server fn` and return what the page may know; `seedEmoji` is a plain fn that the action
  `tryDemo` calls, so it is the page's too: a fn is the back end's when only `server fn`s call
  it (or nothing does yet). Call it from a `server fn` alone, or make it one)
  ```
- From the page, a call is settled like any call that can fail:

  ```mote
  quote = quote(job)?
  resource q: Quote = quote(job) else noQuote()
  let r = pay(order) else err => `refused: ${err}`
  ```

- `fail("out of stock")?` ends the fn with that failure. The caller's `else`
  or `failure(action)` gets the words. A failure made with `fail` is an
  answer (status 422); anything else that goes wrong is a fault (500). A
  fault is logged on the back end and its own message is kept from the
  page, which is told only `<name> could not be done (id …)`: the id its
  [log line](#logs) has. Under `mote dev` the page is told the fault's
  message, and the back end's log shows in the terminal. A failure also has
  a kind, and `fail` can give it one: [when something fails](#when-something-fails).

### What a server fn can use

Its parameters, its own variables, other fns, and what the back end has:

| | |
|---|---|
| `sql` | SQLite, a file per name in the data folder ([data.md](data.md#sql)). |
| a `model`'s operations | `Message.find(…)`, `Message.add(…)`: not checked by its rules here, unless `Message.as(me).…` ([models.md](models.md#in-a-server-fn-and-hooks)). |
| `fs` | Files in the data folder: `fs.text` `fs.bytes` `fs.write` `fs.append` `fs.del` `fs.list` `fs.entries` `fs.exists` `fs.info` `fs.move` `fs.mkdir`. Paths stay inside it. `fs.folder(path)` is any other folder ([below](#folders)). |
| `proc` | Other programs: `proc.run`, `proc.start` ([below](#other-programs)). |
| `tcp`, `ws` | A connection below HTTP, plain or TLS, and pools of them; a WebSocket the back end opens ([below](#connections-of-its-own)). |
| `net` | Requests to other machines, any status, streams; `public: true` for an address a person gave, `net.lookup`, `net.public` ([data.md](data.md#an-address-a-person-gave)). |
| `files` | What a model's `file` field keeps: `files.keep(data, name)`, `files.bytes(f)`, `files.path(f)`, `files.derive(f, "thumb", bytes)` ([models.md](models.md#files)). |
| `detach f(x)` | A call that goes on after this one has answered, and is lost if the back end stops ([below](#work-of-its-own)). |
| a `job fn`, `jobs.list` `jobs.cancel` `jobs.retry` | Work that is done later, at least once: calling a `job fn` queues it ([below](#later-job-fn)). |
| `crypto.hash(data)` `crypto.random(n)` | SHA-256 as hex; n random bytes as hex. |
| `crypto.hmac(key, data)` `crypto.equal(a, b)` `crypto.crc32(data)` | A keyed hash, as bytes; a compare that takes the same time wherever two values differ; a CRC-32 ([data.md](data.md#crypto)). |
| `env("KEY")` | A setting of its surroundings (an environment variable), `""` if unset. Never in the page (`H092` there). |
| `secret("KEY")` | A setting the back end does not start without, and never writes to its log ([below](#secrets)). |
| `route.origin` | The origin the caller reached the back end at (`"https://chat.example.com"`): what a proxy in front said it was (`Forwarded`, or `X-Forwarded-Proto` and `X-Forwarded-Host`), else the request's own `Host`. `""` where no call is being answered (`server start`, `server every`). The page's `route.path`, `route.url` and `route.link` are not here (`H092`). |
| `re`, `search`, `syntax` | Patterns, full-text search, text to a tree ([text.md](text.md)). |
| `zip`, `img` | Archives and compression; picture codecs and edits. The page's own calls, run in place: an export built where the data is, a thumbnail made where the file is kept ([data.md](data.md#zip), [media.md](media.md#img)). |
| `time` | A moment in a zone and a language; the zone is said here ([language.md](language.md#time)). |
| `auth.me()` | Who made this call ([below](#signing-in)). |
| `auth.find` `auth.setPassword` `auth.signInAs` `auth.signOutAll` | Accounts, from the program's own code ([below](#passwords-from-the-programs-own-code)). |
| `auth.create` `auth.setEmail` `auth.verified` `auth.setVerified` | An account with no password, and perhaps no address; its address; whether that address was shown to be theirs ([below](#accounts-made-by-the-programs-own-code)). |
| `auth.limit(key)` | A try at a sign-in of the program's own, counted as `auth.signIn` counts its own ([below](#a-sign-in-of-the-programs-own)). |
| `auth.as` `auth.actor` `auth.asEnd` | Acting as someone, and who is really there ([below](#acting-as-someone)). |
| `changed(…)` `emit(…)` `emitTo(…)` | Telling pages ([below](#live-values)). |
| `notify.send(…)` `notify.devices(…)` | A notification to a person, to all their devices or to some; the devices they have ([below](#notifications)). |
| `bytes(…)`, `b.base64()`, …, `now()`, `uid()`, `log()`, `fail()` | As in the page. (`now()` and `Date.now()` are the back end's one clock, which a [test](testing.md#tests-in-the-program) can set.) |

Anything that is only the page's is refused in a `server fn` (`H091`):
`db`, `paint`, `vid`, `fs.pick`, `fs.save`.
And what is only the back end's is refused in the page (`H092`): `env`,
`proc`, `tcp`, `ws`, `fs.folder`, the `fs` calls a page has not (`append`, `entries`,
`exists`, `info`, `move`, `mkdir`), `net.lookup`, `net.public` and
`net.send`'s `public` and `allow`, `detach`, `secret`, and `auth.find`,
`auth.setPassword`, `auth.signInAs`, `auth.signOutAll`, `auth.create`,
`auth.setEmail`, `auth.limit`, `auth.verified`, `auth.setVerified`, `auth.as`,
`auth.actor`.

**The data folder** is what `MOTE_DATA` names. Default: `./data` where the
back end was started. Under `mote dev`: `.data` beside the entry. It is made
if it is not there.

**Every database in it is kept with a write-ahead log**: the models'
(`app.sqlite`), each the program opens by name (`sql.open("shop")` is
`shop.sqlite`), the accounts' (`mote_auth.sqlite`) and the inbox's
(`mote_notify.sqlite`). While the back end runs (and after it is killed)
`app.sqlite-wal` and `app.sqlite-shm` stand beside `app.sqlite`, and the
newest writes are in the log, not yet in the file. The three are one
database: SQLite puts the log back into the file as it goes, and whenever
the file is next opened.

- **More than one process may have a file open.** A reader never waits for
  a writer nor a writer for a reader, in this process or another; a write
  waits up to five seconds for another process's write (a second back end,
  a backup tool, `sqlite3`), and is not failed on.
- **A back end that is killed loses nothing it answered.** What was
  answered is in the log, and is read back at the next start.
- **The models' writes are on the disk before they are answered**
  (`synchronous = FULL`: the log is synced at each commit). The other
  databases sync at each checkpoint (`NORMAL`): a power cut may lose their
  last moments' writes, whole, and never leaves a file broken.
- The log is what lets [a read go on while a write waits](models.md#atomic):
  the back end reads its models on a second connection, which sees the last
  state kept. `sql.run` on `sql.open("app")` is on the first, with the writes.
- The log is put back into the file every thousand pages written, and cut
  back to 64 MB at most if it ever grew.
- On a file system that cannot keep a log (some network shares) a database
  is opened as it was before there were logs; the back end says so once, on
  stderr, and goes on. There a read waits for a write.
- A database made from bytes (`sql.load`) is in memory, and none of this
  is about it.
- **To copy one while the back end runs**, take a [snapshot](#snapshots),
  or ask the back end: `sql.bytes(sql.open("app")?)?` is the whole database
  as one file's bytes, of one moment, with no log to go with it. Copying
  the files by hand is for a back end that is stopped, and takes the
  `-wal` file too if it is there.

### Snapshots

```sh
MOTE_BACKUP="backups?every=1h&keep=30" bun dist/server/main.js
```

- **`MOTE_BACKUP`** names a folder (inside the data folder, unless it is a
  whole path), then, after a `?`: `every`, how often (a number and `s`, `m`,
  `h` or `d`; an hour if unsaid), and `keep`, how many (30 if unsaid). Unset,
  no snapshot is taken. A setting that cannot be read stops the back end
  as it starts, with why.
- **A snapshot is a folder named for when it was taken**
  (`backups/2026-11-20T14-00-00Z/`, UTC) holding a whole copy of every
  database: `app.sqlite`, `mote_auth.sqlite`, `mote_notify.sqlite`, and each
  the program opened by name. Each copy is the data as it was kept at one
  moment (SQLite's `VACUUM INTO`), one file with no log beside it, whatever
  was being written meanwhile. It is made by a process of its own, so the
  calls being answered do not wait for it.
- **The stored files are in it too** (`files/`: what a model's `file`
  field and `files.keep` keep; not with [`MOTE_FILES`](#stored-files-in-an-object-store),
  where they are in the store, and the store's own versions or copies
  keep them), and `vapid.json`, the key devices signed up
  for notifications with. The files are gathered before the databases are
  copied and again after, so every file a row of the snapshot names is in
  it. A file the snapshot before has, at the same size and time, is shared
  with that one on disk (a hard link: snapshots never change), so thirty
  snapshots of the same photos take the room of one; any other is copied
  (a clone, on a disk that makes them). So a snapshot folder is best copied
  elsewhere with something that keeps hard links (`rsync -aH`, `tar`).
- One is taken when the newest is `every` old: soon after the start if there
  is none (or an old one), then on the timer. The folder is written as
  `….part` and given its name once it is whole; the oldest go when there are
  more than `keep`. One is taken at a time. A second one in the same second
  (another back end with the same folder) is named `…T14-00-00Z-2/`, and
  sorts after the first.
- **One that fails is a fault** ([the log](#logs) has it, `where:
  "snapshot"`, and [`server on failure`](#when-something-fails) hears it)
  and the back end goes on: a snapshot never stops it.
- **One more is taken as the back end stops** ([`SIGTERM`](#health-and-stopping)),
  after its calls have been answered and before its databases are closed, so
  that what was written since the timer's last is in it. It has what is left
  of `MOTE_STOP_MS`; one that is not whole by then is left as `….part`, said
  in the log, and cleared away later. One the timer is taking at that moment
  is waited for, in the same time; and where one was whole within the last
  second, that one is the last (the log says so) and no second copy is made:
  it may lack what was written while it was being taken. Not under `mote dev`.
- **The folder is never served**, wherever it is.
- **Not in a snapshot:** what the program wrote with `fs`.
- Keep them on another disk or another machine: a snapshot beside the data
  is lost with it. `MOTE_BACKUP=/mnt/backup/shop?every=6h` names any folder.

**To restore**, stop the back end, then:

```sh
mote restore data/backups/2026-11-20T14-00-00Z data
```

It copies each database of the snapshot over the one of that name in the
data folder and takes away the log beside it (`-wal`, `-shm`: they belong
to the database that was there). By hand it is the same two steps: copy the
`.sqlite` files in, delete those two files for each. It puts back each
stored file of the snapshot's `files/` that the data folder lacks (one
there now that the snapshot does not have is named by no row once the
databases are back: the back end keeps it, and counts it in its log, as
[below](#files-no-row-knows)),
and `vapid.json`. Where accounts are in another folder (`MOTE_ACCOUNTS`),
copy `mote_auth.sqlite` there; where the models are (`MOTE_SQL`'s
folder), `app.sqlite` and `files/`. Then start
the back end. What was written after the snapshot is gone: that is what a
restore is. Try it once before it is needed, on a copy.

## server off fn

A long-running back-end computation can be declared `server off fn` so it runs on a dedicated Bun Worker thread instead of blocking other RPCs, `/healthz`, or `SIGTERM` shutdown:

```mote
// docs: whole
server off fn crunch(n: number): number requires anyone
  let total = 0
  let i = 0
  while i < n
    if cancelled() return -1
    total += i
    if i % 1000 == 0 progress({done: i, total: n})
    i += 1
  return total

state result = 0

action run
  result = crunch(50000)?

column gap=8 padding=16
  row gap=8
    button "Run" press=run disabled=pending(run)
    button "Cancel" press={cancel(run)} disabled=(!pending(run))
  if pending(run) && progress(run) != none
    text `${progress(run)?.done ?? 0} / ${progress(run)?.total ?? 0}` color=dim
  text `Result: ${result}`
  if failed(run)
    text (failure(run) ?? "") color=danger
```

- Inside a `server off fn`: call `progress(value)` to stream live progress updates to the caller, and check `cancelled()` (backed by `SharedArrayBuffer` / `Atomics`) to stop early when the client cancels, disconnects, or the server receives `SIGTERM`.
- On the page: read `progress(action)` (reactive, reset to `none` when finished) and call `cancel(action)` to abort the in-flight run.
- Calling a `server off fn` from another `server fn` (or a `route` / `job`) also dispatches it onto a Worker thread off the main event loop; calls from inside another `server off fn` run inline in that Worker.
- Long runs do not need to call `progress()` to stay alive: `/rpc/<name>` lifts Bun's 10 s idle timeout (`server.timeout(req, 0)`) and the `application/x-mote-stream` response sends a silent `k:` keep-alive frame every 4 seconds so neither Bun nor reverse proxies drop an idle stream.

## Signing in

```mote
// docs: whole
shape Order
  item: string

state who = "nobody"
state email = ""
state password = ""
state receipt = ""

server fn pay(o: Order): string requires signedIn
  let u = auth.me()?
  return `paid for ${o.item} by ${u?.email ?? "?"}`

action join
  let u = auth.signUp(email, password)?
  who = u.email

action enter
  let u = auth.signIn(email, password)?
  who = u.email

action leave
  auth.signOut()?
  who = "nobody"

action buy
  receipt = pay({item: "door"}) else err => `refused: ${err}`

task whoAmI
  let u = auth.me() else none
  who = u?.email ?? "nobody"

column gap=8 padding=16 max-width=320
  input value=email placeholder="Email" type=email
  input value=password placeholder="Password" type=password
  row gap=8
    button "Sign up" press=join
    button "Sign in" press=enter
    button "Sign out" press=leave
  text `Signed in: ${who}`
  text (failure(join) ?? failure(enter) ?? "") color=danger
  button "Buy" press=buy
  text receipt
```

| Call | Gives |
|---|---|
| `auth.signUp(email, password)` | A new account, signed in at once: `{id, email}`. |
| `auth.signIn(email, password)` | `{id, email}`. |
| `auth.signOut()` | Nothing. |
| `auth.me()` | Who is signed in: `{id, email}` or `none`. |
| `auth.changePassword(old, new)` | Nothing. The signed-in person's own password ([below](#passwords-from-the-programs-own-code)). |

All five can fail. From the page each is a call to the back end, which keeps
the accounts and the session. In a `server fn`, `auth.me()` is who made this
call. Four more are the back end's alone:
`auth.find`, `auth.setPassword`, `auth.signInAs`, `auth.signOutAll`
([below](#passwords-from-the-programs-own-code)), and four more for accounts
that do not begin with a password
([below](#accounts-made-by-the-programs-own-code)). An account need be
neither an email nor a password: one that is found and let in by the
program's own check is [further down](#a-sign-in-of-the-programs-own).

**Continue with Google** is an extension over those calls: a package line,
a `use`, two settings and `GoogleButton`, into the same accounts and
sessions. [google.md](google.md). So are GitHub, Microsoft, Apple, Discord,
GitLab, LinkedIn, Slack, any OpenID provider by its issuer and a single
sign-on connection for each customer: [oauth.md](oauth.md).

**A second factor** (a code from an app, a passkey): an account that has
one is not signed in by its password alone. `auth.signIn` then fails with
the kind `"second"`, the session owes the factor (`auth.owed()`) until the
program checks it (`auth.secondPassed()`), and `requires secondFactor(10)`
asks for one shown in the last ten minutes. [second-factor.md](second-factor.md).

**Accounts from another system**: `auth.importUsers([{email, hash, salt}],
{verified, firebase})` in a `server fn` that says who may, with each
password's hash as that system kept it: bcrypt (`$2a$`, `$2b$`, `$2y$`),
Django's `pbkdf2_sha256$…` (and `pbkdf2_sha1`), or Firebase's scrypt (its
`hash` and `salt`, and the project's `{signerKey, saltSeparator, rounds,
memCost}` from its console). Each signs in with the password it had; that
first sign-in keeps it as argon2id, and the other form is gone. An address
with an account here already, or a hash in no form taken, is left out:
`{made, left: [{email, why}]}`. Checked against hashes Apache's `htpasswd`,
Python's `hashlib` and OpenSSL made (`tests/identity/import.mote`);
Firebase's scheme is written from its published description and has not
met a real export.

**API keys and tokens** for a public API: `auth.keyMake`, `auth.keys`,
`auth.keyRevoke`, `auth.token`, `auth.jwks`, `auth.rotateKeys`; a call with
`Authorization: Bearer …` is the key's person where `requires` says
`scope("orders:read")` or `apiCall`, and nobody anywhere else. [jwt.md](jwt.md).

`server fn pay(o: Order): Receipt requires signedIn` is refused with "sign in
first" for anyone else, before it runs. Anything finer is a
[rule](#rules) of the program's own (`requires admin && member(channel)`),
or an `if` in the fn with `auth.me()`. `requires anyone` says a fn is open
on purpose, and `requires peer` is for a fn only
[another back end](#another-back-end) calls. `requires` on anything but a
`server fn` or a route is `H094`.

What the back end does (`runtime/server/auth.mote`):

- Accounts and sessions are rows in `mote_auth.sqlite` in the data folder,
  or in the folder `MOTE_ACCOUNTS` names
  ([accounts several apps share](#accounts-several-apps-share)); or, where
  the program keeps its models in Postgres, [there](#models-in-postgres).
- A password is at least 8 characters, and is kept as an argon2id hash.
- An email is trimmed and lower-cased; it must be unique. An account the
  program made may have none (`auth.create()`): any number do.
- A session is a random id in a cookie (`mote_sid`) that scripts cannot read
  (`HttpOnly`, `SameSite=Lax`), good for thirty days. It is `Secure` when
  the call came over https: the request itself, or an `X-Forwarded-Proto:
  https` from the proxy in front. Over plain http (localhost) it is not.
- Every call looks the session up, so a session that was ended (signed out,
  here or elsewhere; a password reset) is nobody at the very next call.
- A wrong password and an unknown email are told the same way, and take
  the same time: for an address with no account the password is still
  checked, against a hash that is nobody's.
- Tries are [limited](#limits) with nothing written: 10 a minute for one
  email, 30 from one address, for signing in, signing up and changing a
  password.
- Failures the person should see come back as the failure's message:
  "that is not an email address", "a password is at least 8 characters",
  "there is already an account for that email", "that email and password do
  not match", "that password does not match", "there is no such account".

### Passwords from the program's own code

Only Mote writes a password's hash. A reset link, an invitation, an admin's
"set a temporary password" are the program's to write, on these:

| Call | Gives |
|---|---|
| `auth.changePassword(old, new)` | Nothing. For whoever is signed in: fails unless `old` is their password ("that password does not match") and `new` is one `signUp` would take. Their other sessions end; the one that asked goes on. A page may call it. |
| `auth.find(email)` | The account for an address, `{id, email}`, or `none`. |
| `auth.setPassword(userId, password)` | Nothing. Fails as `signUp` does for a password too short, and with "there is no such account". Their sessions end, everywhere (but the one making this call, if it is theirs). `auth.setPassword(id, password, {keepSessions: true})` leaves them. |
| `auth.signInAs(userId)` | `{id, email}`: whoever made this call is signed in as that person, as `signIn` would have done. Fails with "there is no such account". |
| `auth.signOutAll(userId)` | Nothing. Every session of theirs ends. |
| `auth.list({search, after, limit})` | The accounts there are, by email (those with [no address](#a-sign-in-of-the-programs-own) first, by id, their `email` `""`): `{rows: [{id, email, made, sessions}], total, next}`. `search`: those whose email holds it. `limit`: how many (50; 200 at most). `after`: the `next` the page before gave, or nothing. `total`: how many `search` finds in all. `sessions`: how many of theirs still hold. |
| `auth.sessions(userId)` | `{who, sessions, actedAs, actingAs}`: the account (`{id, email}`, or `none`); their sessions that still hold, newest first, each `{made, until, here}` (`here`: this call came on it); and who is [acting](#acting-as-someone) as them, and as whom they are, in any app: each `{who: {id, email}, look, until, app}`. Never a session's id: it is the cookie. |

All can fail. All but the first are **the back end's alone**: in the page they
are refused (`H092`), and the back end answers no call by those names.
The last two are what a page of an admin's own lists people with (the
[admin extension](admin.md) does); when someone was last seen is not kept.

**They ask nothing of who is calling.** `auth.setPassword` in a `server fn`
sets anyone's password for anyone who can call that fn. The fn is where the
check belongs, and it is yours to write:

- **a token** the app made (`crypto.random(32)`), sent to the address, and
  kept only as its hash (`crypto.hash`) with an expiry, good once; or
- **who is calling**: `requires signedIn`, then a role in a row of yours
  (`auth.me()`, a `Staff` model).

A fn with neither is a way for anyone to become anyone.

```mote
// docs: whole
// A link that was sent: the token's hash (never the token), whose it is, until
// when it is good, whether it was used. No rules, so no page can reach it.
model Reset
  hash: string key
  user: string
  until: time
  used: bool = false

// This app's own row about a person; `admin` is set by whoever runs the app.
model Staff
  id: id = me
  admin: bool = false
  read if id == me
  add if me != none

fn mail(to: string, token: string)
  net.send("POST", env("MAIL_URL"), {headers: {authorization: `Bearer ${env("MAIL_KEY")}`}, body: {to, subject: "Your link", text: `${env("SITE")}/reset/${token}`}})?

// The same answer whether or not the address has an account: the page (and
// whoever is typing addresses into it) learns nothing. Anyone may ask, and
// one address is sent three links an hour at most.
server fn forgot(email: string): string requires anyone limit 3 per hour by email
  let u = auth.find(email)?
  if u != none
    let token = crypto.random(32)
    Reset.add({hash: crypto.hash(token)?, user: u.id, until: Date.now() + 900000})?
    detach mail(u.email, token)
  return "If that address has an account, a link is on its way."

// The token is the check: good once, for a quarter of an hour. Spending it
// and setting the password are one (`atomic`), so a password that is refused
// leaves the link good.
server fn reset(token: string, password: string): string requires anyone limit 10 per minute by ip
  let hash = crypto.hash(token)?
  let email = ""
  atomic
    if Reset.setAll({hash, used: false, until: after(Date.now())}, {used: true})? != 1
      fail("That link is no longer good.")?
    let link = Reset.get(hash)?
    auth.setPassword(link?.user ?? "", password)?
    email = (auth.signInAs(link?.user ?? "")?).email
  return email

// An admin sets someone a temporary password. The check is this app's own row.
server fn setTemporary(email: string, password: string): string requires signedIn
  let me = Staff.get((auth.me()?)?.id ?? "")?
  if me?.admin != true
    fail("Only an admin does that.")?
  let u = auth.find(email)?
  auth.setPassword(u?.id ?? "", password)?
  return "set"

state email = ""
state password = ""
state said = ""

action ask
  said = forgot(email)?

action finish(token: string)
  said = `Signed in as ${reset(token, password)?}.`
  go("/")

column gap=8 padding=16 max-width=320
  route "/"
    input value=email type=email placeholder="Email"
    button "Send me a link" press=ask
  route "/reset/:token"
    input value=password type=password placeholder="A new password"
    button "Set it" press=finish(token)
  text (failure(ask) ?? failure(finish) ?? said)
```

- **`forgot` always answers the same.** `auth.find` gives the page nothing:
  the fn returns one sentence whether or not there is an account, and the
  mail is `detach`ed, so the answer does not wait for it either. Return the
  account, or fail for an unknown address, and the fn is a way to learn who
  has an account.
- **The token is kept hashed.** Someone who reads the table cannot use what
  is in it. `Reset` has no rules, so no page can read it anyway.
- **Good once, and not for long.** One `setAll` both tests and spends the
  link (unused, not expired), so two calls at once cannot both pass.
- **`auth.setPassword` ended her other sessions**, in every app that shares
  the accounts: whoever had her old password is out. `auth.signInAs` then
  signs in the browser that held the link.
- A page whose `server fn` signed someone in or out opens its line again as
  them, as after `auth.signIn`.

### Accounts made by the program's own code

An account need not begin with a password. An invitation, or
[another service's word for who someone is](google.md), makes one for an
address and lets the person in some other way. And "is this address
theirs?" is a thing a program comes to know (they opened a link mailed
there), which Mote itself never does: signing up proves nothing.

| Call | Gives |
|---|---|
| `auth.create(email)` | A new account with **no password**, `{id, email}`. Nobody is signed in by it. Fails as `signUp` does: "that is not an email address", "there is already an account for that email". `auth.signIn` fails for it as for any wrong password, and takes as long, until a password is set (`auth.setPassword`). |
| `auth.create()` | The same with **no address** either: `{id, email: ""}`. For accounts that are found some other way, or get their address later ([below](#a-sign-in-of-the-programs-own)). |
| `auth.setEmail(userId, email)` | Nothing. The account's address is now that one. Fails with "there is already an account for that email", "there is no such account". The new address is not verified (below) until the program says so. `auth.setEmail(userId, none)`: it has no address, and the one it had is free for another account. |
| `auth.verified(userId)` | Whether the account's address has been shown to be its holder's: a `bool`. False until `auth.setVerified`. |
| `auth.setVerified(userId)` | Nothing. Says so. `auth.setVerified(userId, false)` takes it back. |

All of them can fail, and all are the back end's alone (`H092` in a
page; the back end answers no call by those names). Like the calls above
they **ask nothing of who is calling**: the fn that calls them is the
check.

```mote
// docs: whole
// An invitation: an account is made for the address, with no password, and a link is
// sent there. Opening the link shows the address is theirs, and signs them in.
model Invite
  hash: string key
  user: string
  until: time
  used: bool = false

rule owner = exists(Staff, {who: me, owner: true})

model Staff
  who: id unique
  owner: bool = false
  read if who == me

server fn invite(email: string): string requires owner limit 20 per hour
  let made = auth.create(email)?
  let token = crypto.random(32)
  Invite.add({hash: crypto.hash(token)?, user: made.id, until: now() + 7 * 86400000})?
  net.send("POST", env("MAIL_URL"), {body: {to: made.email, subject: "You are invited", text: `${env("SITE")}/#/join/${token}`}})?
  return made.email

server fn join(token: string): string requires anyone limit 10 per minute by ip
  let hash = crypto.hash(token)?
  if Invite.setAll({hash, used: false, until: after(now())}, {used: true})? != 1
    fail("That invitation is no longer good.")?
  let user = (Invite.get(hash)?)?.user ?? ""
  // (They opened a link that was mailed to the address: it is theirs.)
  auth.setVerified(user)?
  return (auth.signInAs(user)?).email

state email = ""
state said = ""

action send
  said = `Invited ${invite(email)?}.`

action accept(token: string)
  said = `Welcome, ${join(token)?}.`
  go("/")

column gap=8 padding=16 max-width=320
  route "/"
    input value=email type=email placeholder="Whom to invite"
    button "Invite" press=send
  route "/join/:token"
    button "Join" press=accept(token)
  text (failure(send) ?? failure(accept) ?? said)
```

- **The mark is the accounts' own**, so with
  [shared accounts](#accounts-several-apps-share) every app sees it. It is
  kept in a table beside the accounts, which a build from before there was
  one neither reads nor disturbs.
- **What it is for**: deciding what another proof of the same address is
  worth. [Continue with Google](google.md#whose-account-it-is) takes an
  account whose address was verified as it is, and treats one that never
  was as possibly somebody else's.
- With [usage](usage.md) on, `auth.create` is a `signup` event and
  `auth.signInAs` a `signin` (one that follows `auth.create` of the same
  person in the same call is not told twice).

### A sign-in of the program's own

An account need be neither an email nor a password. A program whose people
prove who they are some other way (a signature by a key only they hold, a
passkey, a card reader's word) makes its accounts with `auth.create()`,
finds one at sign-in by a row of its own, checks what it was shown, and
calls `auth.signInAs`. No password reaches the back end, and none is kept.

```mote
// docs: whole
// How an account is found and checked at sign-in: by an id its holder's own
// secrets give, with the public half of a key those secrets give too. No
// rules, so no page reads it.
model Login
  loginId: string key
  user: string
  key: string

// A challenge handed out: for which sign-in id, until when, whether spent.
model Challenge
  hash: string key
  loginId: string
  until: time
  used: bool = false

model Note
  text: string
  owner: id = me
  read, add if owner == me

// A public key that is nobody's, for a try at an id nobody has.
fn decoy(): string = "T1PNoYwrqgwDVLtfmj7L5IEf1fFYDSNLUuRJ4vWNJnk"

server fn signUp(loginId: string, key: string): string requires anyone limit 5 per hour by ip
  if Login.get(loginId)? != none
    fail("that sign-in id is taken")?
  let made = auth.create()?
  Login.add({loginId, user: made.id, key})?
  auth.signInAs(made.id)?
  return made.id

// The same answer whether or not anyone has the id.
server fn begin(loginId: string): string requires anyone limit 30 per minute by ip
  let challenge = crypto.random(32)
  Challenge.add({hash: crypto.hash(challenge)?, loginId, until: now() + 120000})?
  return challenge

server fn finish(loginId: string, challenge: string, signature: string): string requires anyone
  auth.limit(loginId)?
  let fresh = Challenge.setAll({hash: crypto.hash(challenge)?, loginId, used: false, until: after(now())}, {used: true})? == 1
  let login = Login.get(loginId)?
  let holds = crypto.verify({kty: "OKP", crv: "Ed25519", x: login?.key ?? decoy()}, `login ${challenge}`, signature, {alg: "EdDSA"}) else false
  if !fresh || login == none || !holds
    log.warn("sign-in failed", {loginId: loginId.slice(0, 4)})
    fail("that sign-in did not hold")?
  return (auth.signInAs(login?.user ?? "")?).id

text "Sign in"
```

**An account with no address** is an account like any other: it has an id,
sessions, [second factors](second-factor.md), API keys, and `= me` fields
and `me` rules read it as they read anyone.

- **Its `email` is `""`** wherever a program reads one: `auth.me()`,
  `auth.signInAs`, `auth.sessions(id).who`, `auth.list`. In a
  [rule](#a-rule-that-reads-a-setting) `me.email` is `none` for it, as for
  nobody, so `me.email == setting("ADMIN")` is not true of it while the
  setting is unset.
- **Any number of accounts have none.** `auth.find("")` finds nobody, and
  `auth.signIn` never signs one in, whatever is typed.
- **It gets one with `auth.setEmail(id, address)`**, and loses it with
  `auth.setEmail(id, none)`. The account has one address at a time; where a
  person has several that come and go, they are rows of the program's own
  (a model keyed by the address), and `auth.setEmail` says which one the
  account is known by. `auth.find` looks at that one only.
- `auth.signOutAll`, `auth.sessions`, `auth.as`, `requires signedIn`, and
  [accounts several apps share](#accounts-several-apps-share) are the same
  for it. `auth.list` shows such accounts first, by id, and the
  [admin panel](admin.md) shows the id where an address would be.
  `auth.setPassword` gives one a password, which nothing can then be signed
  in with until it has an address too.

**What `auth.signIn` does for itself, and how a fn of yours gets each.**

| `auth.signIn` | In a `server fn` of the program's |
|---|---|
| Counts each try, right or wrong, before anything is looked up: 10 a minute for one email, 30 from one caller's address ([limits](#limits)); more is `429`, kind `limited`, and a line of the log at `warn`. | **`auth.limit(key)?`** as the fn's first line: the same two buckets (`key` is what the try is for, trimmed and lower-cased as an email is: a try through `auth.signIn("ada@x.example", …)` and one through `auth.limit("ada@x.example")` are counted together), the same `MOTE_AUTH_LIMIT`, the same failure and line. A [`limit … per … by …`](#limits) on the fn's own line is a bucket of the fn's alone, with numbers of its own: `begin` above has one, by address. |
| Has no lockout: an account is never closed for wrong tries, only slowed. Someone guessing can hold its owner out for as long as they keep guessing, and no longer. | The same with `auth.limit`. A lockout is a row of the program's (`fails`, `until`) read before the check. |
| One answer for an unknown email and a wrong password: "that email and password do not match". | One `fail` for every way the check does not hold, as `finish` has: an id nobody has, a wrong signature, a challenge that was spent. And a first step (`begin`) that answers the same for an id nobody has. |
| Takes as long for an unknown email as for a wrong password: a hash is checked either way. | Do the costly check either way: `finish` verifies against a key that is nobody's. Compare secrets with [`crypto.equal`](data.md#crypto), never `==`. |
| Says a failed try in the log, the email in part (`a…@example.com`). | `log.warn(…)`, with no more of what was sent than tells the tries apart. |
| A second factor is owed where the account has one ([second-factor.md](second-factor.md)). | `auth.signInAs(id)` owes it too, and fails with the kind `"second"`. Where the program's check was itself two factors, `auth.signInAs(id, {second: true})`. |
| The session: a new random id, the cookie `HttpOnly` and `SameSite=Lax`, `Secure` over https; calls that ride on it come from the app's own pages ([origins](#the-open-line-origins-and-frames)). | `auth.signInAs` makes the same session. |

- **A challenge is good once and not for long**, and is spent whether or
  not the signature held: one `setAll` tests and spends it, so two calls at
  once cannot both pass. It is kept as its hash, and bound to the sign-in
  id it was asked for.
- **What is signed says what it is for** (`login ` and the challenge, here):
  a key that signs other things too is never made to sign a sign-in by
  being handed something else.
- `auth.limit` is the back end's alone (`H092` in a page). It counts in the
  memory of one process, as every [limit](#limits) does (in Postgres, in
  the database, for every back end).
- With [usage](usage.md) on, `auth.create()` is a `signup` and
  `auth.signInAs` a `signin`, as above.

Recorded in `tests/expect/real_accounts_shared.txt`: the program's own `mote
test`, then two apps on sibling subdomains in one browser
(`tests/accounts_shared/`).

### Accounts several apps share

Each app keeps its accounts in its own data folder, so three apps are three
sign-ins. Give them one folder for accounts and they are one:

```sh
MOTE_ACCOUNTS=/srv/accounts MOTE_DATA=/srv/desk/data bun desk/server/main.js --port 4870
MOTE_ACCOUNTS=/srv/accounts MOTE_DATA=/srv/shop/data bun shop/server/main.js --port 4871
```

- **`MOTE_ACCOUNTS`** names the folder `mote_auth.sqlite` is in (made if it is
  not there). Unset, it is the data folder (or, for apps that share their
  models with `MOTE_SQL`, [that folder](#several-apps-one-database)). Only accounts and sessions go
  there; models, `sql`, `fs`, the inbox stay in each app's own data folder.
- **Signing in to one is signing in to all**, and signing out of one (the
  session's row goes) is signing out of all. Another app's open page finds
  out at its next call: the call is nobody's (`auth.me()` is none, `requires
  signedIn` refuses). Its open line finds out the next time one of its live
  values is worked out (a `requires signedIn` value answers "sign in
  first", any other is worked out as nobody) or an `emitTo` is for it; the
  line is not told at the moment of signing out. A page that must notice at
  once asks `auth.me()` on a timer.
- **A person's id is the same in every app**, so `= me` fields line up
  across them. What an app knows about a person is its own row
  (`model Member` with `id: id = me`, [models.md](models.md#models-on-the-back-end)):
  accounts are shared, and each app keeps its own row about the person,
  made the first time they come.
- The apps are separate builds and separate processes, started in any order
  or at once. The file is kept as [every database is](#what-a-server-fn-can-use):
  with a write-ahead log, and a write waits up to five seconds for another app's. It must be a folder all of them reach as a
  local disk (WAL does not work over a network share): the apps run on one
  machine.

**The cookie must reach every app.**

| The apps are at | Do |
|---|---|
| one host, different ports or paths (`localhost:4870` and `:4871`; one domain behind a proxy) | Nothing: a cookie is not scoped by port, so `mote_sid` already goes to all of them. |
| sibling subdomains (`desk.example.com`, `shop.example.com`) | Give every one of them `MOTE_COOKIE_DOMAIN=.example.com`. (Two apps so placed, in one browser: `tests/expect/real_accounts_shared.txt`.) |
| unrelated domains | Not with a cookie: a browser will not send one site's to another. |

`MOTE_COOKIE_DOMAIN` is the cookie's `Domain`, on setting it and on taking
it back. It must be a domain's name (letters, digits, `-`, `.`; a leading
`.` is allowed): anything else stops the back end when it starts, with why.
Every page under that domain is then sent the cookie, so name the narrowest
domain that covers the apps, and only one whose every subdomain is yours.
Serve them over https there: the cookie is then `Secure`.

A `Domain` cookie and `SameSite=Lax` together mean a call from one app's
page to another's back end is a cross-origin call, which Mote does not
make: each page calls its own back end, which reads the shared accounts.

## Several apps, one database

A product can be several apps: one for the people who do the work, one for
their customers, one for whoever runs it. They are separate programs,
built and started separately, and they are about the same rows. Give them
one folder for their models and they keep them in one database:

```sh
MOTE_SQL=file:/srv/shop/shared MOTE_DATA=/srv/shop/pro      bun pro/server/main.js --port 4870
MOTE_SQL=file:/srv/shop/shared MOTE_DATA=/srv/shop/customer bun customer/server/main.js --port 4871
```

Neither app calls the other. An order a customer adds in one is a row the
shop's app reads, and its pages' `live` lists have it within a moment, with
no reload. Who may read and write what is the models' rules, which are the
same in both because the declarations are.

**The models are declared once**, in a package both apps take with `use`
([packages](language.md#packages): a folder named in each app's
`mote.toml`):

```mote
// docs: whole
// shop/models.mote: the rows both apps keep, declared once.
model Customer
  name: string
  owner: id = me
  read if owner == me || exists(Staff, {who: me})
  add if me != none

model Staff
  who: id unique
  read if who == me

model Order
  customer: Customer cascade
  item: string
  state: string = "new"
  at: time = now
  read if customer.owner == me || exists(Staff, {who: me})
  add if customer.owner == me
  change state if exists(Staff, {who: me})

model Price
  item: string unique
  cents: int
  read anyone
```

```toml
# pro/mote.toml and customer/mote.toml
[packages]
shop = "../shop"
```

The shop's app (`pro/app.mote`): every order, moved on by whoever works there.

```mote
app "Pro"
use "pkg:shop/models.mote"

server fn price(item: string, cents: int): number requires signedIn
  let u = auth.me()?
  if !Staff.has({who: u?.id ?? ""})? fail("the shop sets the prices")?
  Price.add({item, cents})?
  return cents

live orders: Order[] = Order.find({}, {order: "at"}) else []

action ready(id: string)
  Order.set(id, {state: "ready"})?

for o in orders key=o.id
  row
    text `${o.item}: ${o.state}`
    button "Ready" press=ready(o.id)
```

The customers' app (`customer/app.mote`): a person's own orders, and the
price list, which it only reads.

```mote
app "Customer"
use "pkg:shop/models.mote"
readonly Price, Staff

state mine = ""
live orders: Order[] = Order.find({}, {order: "at"}) else []
live prices: Price[] = Price.find({}, {order: "item"}) else []

action join(name: string)
  let c = Customer.add({name})?
  mine = c.id

action order(item: string)
  Order.add({customer: mine, item})?

for p in prices key=p.id
  button `${p.item} ${p.cents / 100}` press=order(p.item)
for o in orders key=o.id
  text `${o.item}: ${o.state}`
```

(Both are run whole, with a third app and several that are refused, by
`tests/all.sh real_shared_db`: `tests/shared_db/`.)

### What is shared, and what is each app's own

| | With `MOTE_SQL=file:<folder>` |
|---|---|
| The models' database (`app.sqlite`, which is also `sql.open("app")`) | **shared**: in the folder |
| Stored files (a model's `file` fields) | **shared**: `files/` in the folder (or the store [`MOTE_FILES`](#stored-files-in-an-object-store) names, given to each app), so either app serves a row's file, under that row's `read` rule, and the bytes go when either removes the row |
| Accounts and sessions | **shared**: `mote_auth.sqlite` in the folder, unless `MOTE_ACCOUNTS` names another. A row's `= me` must be the same person in every app that reads it, so apps that share rows share [sign-in](#accounts-several-apps-share) |
| A database the program opens by name (`sql.open("shop")`) | each app's own, in its `MOTE_DATA` |
| The inbox and devices (`notify`), `vapid.json` | each app's own: a device signs up with one app's page |
| `fs`, [snapshots](#snapshots) | each app's own data folder. A snapshot holds the shared database too |
| `schema.lock` | each program's own, beside its entry |

- **`MOTE_SQL=file:<folder>`**: the folder is made if it is not there. It
  must be a folder all the apps reach as a local disk: they run on one
  machine. After a `?`: `poll=50`, how often (milliseconds) a back end
  looks for what the others wrote, and `wait=5000`, how long a write waits
  for another back end's. Anything else, or anything but `file:`, stops the
  back end as it starts. Unset, nothing here applies and an app's models
  are in its own data folder, as they always were.
- **Moving an app that has data in.** Stop it, move `app.sqlite` (and
  `app.sqlite-wal` if it is there) and `files/` from its data folder into
  the shared one, and either move `mote_auth.sqlite` too or point
  `MOTE_ACCOUNTS` at where it is. Then start it with `MOTE_SQL`. A database
  that is shared stays shared: do not start a program on it without the
  setting again.
- **Each app says what it is called**: `app "Pro"`. Two different programs
  at one database need two names.

### A write in one app reaches the other's pages

- **`live` values over a model follow every app's writes.** Each write
  appends a small record to a table in the shared database, in its own
  transaction (kept with it or not at all); the other back ends look for
  new records every `poll` milliseconds (first asking SQLite whether
  anything was written at all, which reads no table), and bring up to date
  the kept values a changed row could be in, each for its own reader,
  under that reader's rules: [by the row](models.md#what-a-write-sends-a-page)
  where that is enough (the row is read again by its key, as that reader,
  before it is sent: a record says which row, and is not what a page is
  sent), else by working the read out again (always, for a `count`; and
  for a record too large to carry its row). From a write to the other app's page is well
  under a second on one machine; after two seconds with nothing to hear a
  back end looks less often (half a second apart at most) until there is.
- **`changed("name", …)` reaches every app's pages**, so a write made around
  the models with `sql.run` and told with `changed("Order")` is followed
  everywhere.
- **`emit` and `emitTo` reach the pages of the same program**, in whichever
  back end they are open (two back ends of one app hear each other). An
  event is a program's own: the customers' app is not sent what the shop's
  app emits. To tell another app something, write a row it keeps a `live`
  value on.
- **Hooks run in the app that made the write.** `server after Order.add(o)`
  in the shop's app runs for the orders the shop's app adds, not for a
  customer's. What must happen whoever adds the row is in both programs
  (put it in the package), or is a `server every` that takes waiting rows
  with [`T.take`](models.md#a-queue-the-page-never-sees).
- A record holds the changed row's text, number and yes-or-no fields, for
  a minute: enough to tell whose kept values it touches. It is in the same
  file as the row itself. A record nobody's write made (anything that can
  write the database can append one) can only cause rows to be read again
  and kept values to be worked out again, each under its reader's rule: a
  page is never sent what a record says a row holds.
- Calls ([`rtc`](calls.md)) are not carried: the people in a room are on
  one back end's lines.

### `readonly`: a model an app only reads

```mote
// docs: whole
app "Customer"

model Price
  item: string unique
  cents: int
  read anyone

model Order
  item: string
  by: id = me
  state: string = "new"
  read if by == me
  add if me != none

// This app reads the price list; the shop's app writes it.
readonly Price

// Of the back ends at one database, one sends the reminders.
server every 3600000 once
  let waiting = Order.count({state: "new"})?
  log(`${waiting} orders are waiting`)

live prices: Price[] = Price.find({}, {order: "item"}) else []
live mine: Order[] = Order.find({}, {order: "item"}) else []

action order(item: string)
  Order.add({item})?

for p in prices key=p.id
  row
    text `${p.item}: ${p.cents / 100}`
    button "Order" press=order(p.item)
for o in mine key=o.id
  text `${o.item} is ${o.state}`
```

- **`readonly Price, Staff`** is a line of the app, not of the model: the
  declaration is shared, and which app writes it is each app's to say.
  Both apps may write a model under its rules unless one says this.
- A write of it anywhere in the program, page or `server fn`, is refused
  when compiled (`H118`), and so is a hook on it (it would never run).
- The back end has no call that writes it (`POST /rpc/Price.add` is "no
  such call", whoever asks), and the engine refuses any write that would
  reach it another way (removing a row it points at with `cascade`):
  `this app only reads Price`.
- It does not cover `sql.run` on `sql.open("app")`: raw SQL is the
  program's own word.
- An app that only reads a model may lack a field of it the others must
  have: it never adds a row (the rules of [starting up](#starting-up-whose-schema)).

### Starting up: whose schema

Each program brings the database to what **it** declares, and leaves the
rest alone:

- **A table it does not declare is not touched**, nor a column it does not
  declare in a table it does. An app that keeps two of the product's ten
  models starts on the same database as the others.
- A table it declares and the database lacks is made; a column it declares
  and the table lacks is added (with its default; a field that must be
  there and has none, only while the table has no rows).
- **Two programs that declare the same model must agree on it.** Each
  records what it declares when it starts; one that starts later and says
  something else is stopped, with the model, the field and both
  declarations:

  ```text
  mote: the shared database (MOTE_SQL) cannot take this program: `Price.cents`
  is `string` in this program (Rogue) and `int` in `Pro`, which keeps its rows
  in the same database. Declare a model once, in a package every app that
  keeps it takes with `use`
  ```

  What must agree: the key; a field's kind; whether it may be none (unless
  the app that says it may only reads the model). A field only one of them
  declares must be able to be none, or have a default that is a value
  (`= "plain"`, `= 0`, `= false`: the column is made with it, so the
  database fills it in for the app that does not know the field), or the
  app that lacks it must be `readonly` for the model: otherwise that app
  would add rows without it. (A table made by a build from before columns
  were made with their defaults has none: there the field is refused, as
  it was, until it is declared in both.)
- **One build knowing a newer field is the ordinary case**, between two
  deploys: the shop's new build adds `rush: bool = false` to the package's
  `Order`; it starts beside the customers' old build, adds the column with
  its default, and the old build's new orders have `false`. The same
  [safe changes](models.md#changing-a-schema) as for one app.
- **`schema.lock` stays each program's own.** A build still refuses a
  change that could lose data (`H115`) against its own lock. At a shared
  database a program runs only its lock's renames and drops (`was`,
  `dropped`), once, and passes over one another app already did; what is
  added comes from the declarations and the database as it is, so two
  locks that both say "add this column" add it once.
- **Removing or renaming a field several apps declare**: deploy them
  together. The first to start does it; an app still running the old build
  asks for a column that is gone, and its calls on that model fail until it
  is started again. The back end that dropped it says so on stderr.
- **Two that start at the same instant do not both migrate.** The work is
  one transaction, by the one process holding a lease in the database; the
  other waits, then finds it done.
- An app that no longer exists still has its record. Take it away with
  `delete from mote_apps where app = 'Old'` (the shared `app.sqlite`,
  back ends stopped or not).
- **Before deploying**, `mote check pro/app.mote --against customer/app.mote`
  compares the two programs' models and says where they disagree
  ([cli.md](cli.md#mote-check)). Give the other program's entry file: its
  `api.json` does not say how a model is kept. The same command holds each
  `extern server fn` of the first against the second, if it has any
  ([calls between back ends](#another-back-end)).

### Writes from two apps

- Writes take turns across the apps, as they do across calls: an `atomic`
  block in one holds every other write, in every app, and no read.
- **A write that waits longer than `wait` (five seconds unset) fails as
  `fail` does**, with `the data is busy: another app is writing it. Try
  again`: 422 to a page, and a failure a `server fn` meets with `else` or
  `?`. The wait holds up nothing else in the back end that waits: its reads
  and its other calls go on.
- So keep `atomic` blocks short, and wait on nothing but the database
  inside one, more than ever.
- `sql.run` on `sql.open("app")` waits as SQLite does (five seconds, the
  whole back end with it) and fails with SQLite's own message.

### `server every … once`

`server every 60000 once` is run by one back end of the several at a
database ([`server at`](#at-a-time-of-day) always is): whichever holds the block's lease (a row in the database, named
for the program and the block), which it keeps for as long as it goes on
running. A back end that is [asked to stop](#health-and-stopping) lets its
leases go, and another takes the block over at its next turn; when one dies
(or is killed outright), another takes over after the lease runs out (twice
the interval and five seconds). Without `once`, every back end
runs the block. In a program with no models there is no database to hold a
lease, and `once` changes nothing. `server start` runs in every back end.

### `lock(name)`: one run at a time

`lock(name, {for: ms})` + a block runs the block in one run at a time, of
every call, job and back end at the models' database. One that finds it held
fails at once as **"busy"** (a 409 from a route), with `err.data.lock` the
name:

```mote
// docs: whole
model Export
  id: id
  rows: number
  at: time = now

server fn exportNow(): number requires signedIn
  lock("nightly-export", {for: 600000})
    let n = Export.count({})?
    Export.add({rows: n})?
    return n
  return 0

action go
  let n = exportNow() else err => (err.kind == "busy" ? -1 : 0)
  log(n)

button "Export" press=go
```

- It is the lease `server every … once` takes (named `lock:` and the name),
  so it holds between back ends at one database as well as within one.
- `for` (60 s unsaid) is how long it lasts without its holder: while the
  block runs it is asked again every third of that, so a long block keeps
  it; a back end that dies holding it loses it when `for` is out.
- It is let go at the block's end however that comes: its last line, a
  `return`, a failure.
- It does not wait for a lock that is held, and does not hold the models'
  write turn: what the block writes is written as anywhere else (put an
  `atomic` inside it for that). A `lock` inside a `lock` of the same name is
  busy.
- Refused when compiled (`H321`): in a page, outside a fn, or without a name.

## Models in Postgres

Give `MOTE_SQL` a Postgres connection string, and the models, with the
stores of the back end's own that go with them, are kept there instead of
in SQLite. Nothing in the program changes: the same build runs on either.

```sh
MOTE_SQL='postgres://app:…@db.example.com:5432/shop?sslmode=verify-full' bun dist/server/main.js
```

Several back ends of the program can then run at once, on as many
machines, at the one database: each is the others' equal, as with
[`MOTE_SQL=file:`](#several-apps-one-database), and none is told about the
others. Unset, or `file:`, nothing here applies.

| Kept in Postgres | |
|---|---|
| Every `model` (not `local model`): its rows, and its schema | made, and brought to each new build's, as in SQLite ([below](#the-schema-in-postgres)) |
| A call's answer, kept by its id ([answered once](#a-call-is-answered-once)) | `mote_answered` |
| The queue of [`job fn`](#later-job-fn)s | `mote_jobs`: a job is taken by one back end, of all of them |
| [`migrate`](models.md) blocks run, [`server at`](#at-a-time-of-day) moments run, [`webhook.once`](#webhooks) ids | `mote_migrated`, `mote_ran`, `mote_webhooks` |
| The leases of [`server every … once`](#server-every-once) and [`lock(name)`](#lockname-one-run-at-a-time) | `mote_lease` |
| What one back end tells the others (the rows a turn changed, `changed`, `emit`) | `mote_changes`, a minute at a time |
| Accounts and sessions: passwords' hashes, second factors' marks, acting as someone, API keys, the keys tokens are signed with | `mote_user`, `mote_session`, `mote_acting`, `mote_factor`, `mote_proven`, `mote_apikey`, `mote_tokenkey`, in place of `mote_auth.sqlite` |
| The counts of [`limit`](#limits) and of sign-in tries (`auth.limit`, `MOTE_AUTH_LIMIT`) | `mote_limits`: counted once for every back end ([below](#accounts-and-limits-in-postgres)) |
| The inbox and devices of [`notify`](#notifications), and the key pushes are signed with | `mote_inbox`, `mote_device`, in place of `mote_notify.sqlite` ([below](#notifications-and-calls-in-postgres)); `mote_vapid`, in place of `vapid.json` ([the key](#the-key-pushes-are-signed-with)) |
| Who is in which [call](calls.md), and the notes between back ends that set the calls up | `mote_rtc_member`, `mote_rtc_proc`, `mote_rtc_note` ([calls across back ends](calls.md#more-than-one-process)) |
| Every [`log`](analytics.md#log): its rows, segments, consumers' places and leases | `mote_log_rows`, `mote_log_segments`, `mote_log_readers`, `mote_log_head`, in place of `log.sqlite`, unless `MOTE_LOG_FILE` names a file ([the log in Postgres](analytics.md#in-postgres)) |
| Every [`fact`](analytics.md#fact), its aliases and rollups | a table each (`"Event"`, `"Event__alias"`, `"Event__r_daily"` …), in place of `analytics.sqlite`, unless `MOTE_ANALYTICS` names another store ([facts in Postgres](analytics.md#postgres-where-the-models-are)) |

**Stored files** (a model's `file` fields) have their records in
Postgres (`mote_files`) and their bytes in `files/` of the data folder,
or, with [`MOTE_FILES`](#stored-files-in-an-object-store), in an object
store every back end reaches. A program with
accounts, notifications, calls, logs or facts and no models keeps them as
it always did (`mote_auth.sqlite`, `mote_notify.sqlite`, `log.sqlite`,
`analytics.sqlite`, the back end's memory), whatever `MOTE_SQL` says: give
it a model to move them. An app that has kept its data in SQLite is moved
with `mote migrate --to postgres`
([below](#moving-an-app-from-sqlite-to-postgres)).

### Settings

`MOTE_SQL` is the string the host gives (`postgres://` or
`postgresql://`), a [secret](#secrets) like any other: it holds the
password, and nothing the back end logs or answers says it.

| | |
|---|---|
| `sslmode` | `disable`, `prefer` (unsaid), `require`, `verify-ca`, `verify-full`, as libpq has them. `require` encrypts and checks nothing; `verify-ca` and `verify-full` check the certificate and the host's name against Bun's own authorities (Mozilla's list), or those `sslrootcert` and `MOTE_SQL_CA` give in their place |
| `sslrootcert` | `system`: the authorities this machine trusts as well as Bun's own (`tls.getCACertificates("system")` where Bun lists them, `SSL_CERT_FILE` or the system's file of them, `NODE_EXTRA_CA_CERTS`); it makes the unsaid `sslmode` `verify-full`, and with a weaker one the back end does not start, as libpq has it. PlanetScale's string says it. Anything else: a file of authorities (PEM) read as the back end starts; with `sslmode=require` it checks the chain, as `verify-ca` (libpq's way). A file it cannot read stops the back end as it starts |
| `MOTE_SQL_CA` | a setting of its own: the PEM text of the authorities (one, or several one after another) to check against in place of Bun's own, as a file named by `sslrootcert` is; with `sslrootcert=system`, beside the machine's and Bun's. For a host whose chain Bun's own do not reach: a self-signed server, RDS's bundle ([which Bun](#which-authorities-which-bun)) |
| `pool`, `idle`, `pool_wait` | connections each back end keeps (10), how long one may stand idle (30000 ms), how long a call waits for one (10000 ms) |
| `pooler` | `transaction` when a transaction pooler stands before the database (PgBouncer, Supavisor, Neon's, PlanetScale's); said by itself for port 6543 or a host whose name holds `pooler`. `pooler=none` says there is none |
| `wait` | how long a write waits for another back end's turn: 5000 ms. Then it fails, as below |
| `poll` | how often, in ms, a back end looks for what the others wrote when it has no connection that LISTENs: 250. `0`: by LISTEN alone |
| `hostaddr`, `application_name`, `connect_timeout` | as libpq has them |
| `MOTE_SQL_DIRECT` | the same database reached directly, where `MOTE_SQL` goes through a pooler: for what a pooler cannot carry (LISTEN). Given a pooler's address, it stops the back end as it starts |

```sh
# Behind a transaction pooler, and the database itself for LISTEN:
MOTE_SQL='postgres://app:…@pooler.example.com:6543/shop?sslmode=require' \
MOTE_SQL_DIRECT='postgres://app:…@db.example.com:5432/shop?sslmode=require' \
  bun dist/server/main.js
```

```sh
# PlanetScale's string, as its console gives it: checked against this machine's authorities.
MOTE_SQL='postgresql://app:…@<its host>:5432/postgres?sslmode=verify-full&sslrootcert=system'
```

#### Which authorities, which Bun

Bun's `Bun.connect`, which the back end's connections stand on, checked a
certificate against no authority at all before 1.4.5: on Bun 1.3.2 and
1.3.4 every chain, a public host's too, failed with
`UNABLE_TO_GET_ISSUER_CERT_LOCALLY`, and `NODE_EXTRA_CA_CERTS` was passed
over (1.2.20 was reported to do the same, at a host whose chain ends at
ISRG Root X2). On those, the back end gives it Bun's own list
(`tls.rootCertificates`, the one Bun's `fetch` uses; ISRG Root X1 and X2
are in it) and `NODE_EXTRA_CA_CERTS`'s file itself, for `MOTE_SQL`,
`tcp.open` and every other TLS connection of its own, so `verify-full` at
a public host works on each. Bun 1.4.5 has its own, and is left to them.
Checked against Let's Encrypt's test hosts, `valid-isrgrootx2` and
`valid-isrgrootx1.letsencrypt.org` (their chains end at ISRG Root X2 and
X1), on 1.3.2, 1.3.4 and 1.4.5. Where a host's chain still is not reached,
give its root as `MOTE_SQL_CA` (for Let's Encrypt, ISRG Root X1 and X2,
from letsencrypt.org/certificates, one after the other). macOS's
`/etc/ssl/cert.pem` has no ISRG Root X2, which is why `sslrootcert=system`
is the machine's authorities and Bun's own together.

### Values and their types

Each value of a statement is sent with its type, as its JavaScript value
has it: a whole number as `int8`, any other number as `float8`, text,
bytes, yes or no. A statement kept by name on its connection is kept for
those types: the same statement given `0.5` where it was first given `1`
is parsed again, as another. (It used to be sent as the first one's `int8`
and refused, `22P02`: a `limit 30 per minute` asked after a `limit 60 per
minute`, a `number` field given `1.5` after `1`.)

### What a write and a read are

- **Writes take turns across every back end**, as they do across calls in
  one: a turn (an operation that writes, an `atomic` block) is a
  transaction that takes one lock of the database's first
  (`pg_advisory_xact_lock`, a lock of the transaction, which a transaction
  pooler carries), and holds it to its COMMIT. So what a turn reads it can
  count on until it ends: two back ends that add the same `unique` value or
  key at the same moment, one is told `… is taken`, and an `atomic` that
  reads a count and writes it plus one never loses one. It is SQLite's one
  writer, kept across machines: a serializable transaction retried on
  conflict would let more turns run at once, but not run a block that
  waits on a hook, a job or the program's own code a second time.
- **A write that waits longer than `wait`** fails with `the data is busy:
  another back end is writing it. Try again` (422 to a page; a failure a
  `server fn` meets with `else` or `?`), as with
  [`MOTE_SQL=file:`](#writes-from-two-apps). Keep `atomic` blocks short.
- **A read that stands in no turn** is a transaction of its own (REPEATABLE
  READ, READ ONLY) on another connection: all it reads, a `find` and the
  rows its `with` follows, is the data at one moment, and it waits for no
  turn. A read a call makes waits for the turns this back end had begun
  before it, so a page's read after its own write sees it.
- **A statement Postgres refuses inside a turn ends the turn**: the call
  fails, and nothing of the turn is kept. (In SQLite the turn could go on.
  The engine looks before it writes, so such a refusal is a fault, not
  something a program meets.)

### The schema in Postgres

- The schema is brought to each build's (`schema.lock`, its steps, `was`,
  [H115](models.md#changing-a-schema) and all, as for SQLite) in one transaction, under the
  same lock as every write: of several back ends that start at once, one
  does it and the rest find it done. Each step is SQLite's statement said
  again in Postgres's words: `INTEGER` is `BIGINT`, `REAL` is `DOUBLE
  PRECISION`, `BLOB` is `BYTEA`, text is `TEXT COLLATE "C"` (ordered by its
  bytes, as SQLite orders it), and each table has a `mote_rowid` column
  (`GENERATED BY DEFAULT AS IDENTITY`) that rows are ordered by when no
  order is asked for, as SQLite's `rowid`.
- A build older than the database starts on it where every step since only
  added, and is refused otherwise, as with SQLite.
- `migrate` blocks run once for the database, each in a turn of its own.
- **A database holds one program's models.** The program's name (`app
  "…"`) is kept with the schema, and a program of another name is refused
  as it starts: give each its own database. (Apps that keep the same models
  share a [SQLite folder](#several-apps-one-database).)

### What another back end wrote

`live` values follow what every back end writes. A turn that changes rows
writes a record of them to `mote_changes` and says `NOTIFY mote_changes`,
both in the turn: kept with it, or not at all. Each back end LISTENs on a
connection of its own (`MOTE_SQL`, or `MOTE_SQL_DIRECT` behind a pooler),
reads the records after the last one it read when told, and looks every
two seconds besides. Without such a connection it looks every `poll` ms.

When the LISTEN connection is lost (the server restarted, a network cut it,
an idle timeout) the back end says so in its log (`listen`, a warning),
looks every `poll` ms meanwhile, and connects again after a second, then
longer, up to 30 s. Nothing is missed: the records are kept a minute, and a
back end that stood still for longer than 30 s works out every value again.
While the database cannot be reached at all, that is said the same way
(`listen`, a warning every ten seconds at most); the `job fn` queue, which
looks for work every second, waits for it without a line of its own.

### Accounts and limits in Postgres

- **A session made on one back end is good on every other**, and every
  call asks the database who its cookie is: `auth.signOut`,
  `auth.signOutAll`, a new password, ended on one back end, is nobody's on
  the next call to any of them. An open line (`live` values, events) learns
  it within about two seconds, at its value's next run: the line checks its
  session as it runs, from what it last learnt, and asks again when that is
  more than two seconds old.
- `MOTE_ACCOUNTS` is not read: the accounts are the database's. Apps that
  share accounts but not models are [`file:`](#several-apps-one-database)'s.
- **`limit` and the sign-in tries are counted once for all the back ends.**
  Each count is a row of `mote_limits` (a bucket: how many are left, and
  when it was last taken from), changed by one statement, an upsert that
  Postgres makes one at a time for a key: one round trip a limited call
  (two for a sign-in: by address and by email), outside any turn, waiting
  for no other key. So three back ends given `limit 5 per minute` answer
  five calls a minute between them, not fifteen.
- Each statement of the accounts is a transaction of its own, beside the
  models' turns, as `mote_auth.sqlite` was a database of its own.

### Notifications and calls in Postgres

- **`notify.send` on any back end reaches every device**, wherever it was
  enabled: the devices are rows of `mote_device`, and the inbox of
  `mote_inbox`, read and written by every back end (made on first use;
  each statement a transaction of its own, as the accounts'). The
  `notified` event reaches the person's open pages on every back end, as
  every `emitTo` does ([what another back end
  wrote](#what-another-back-end-wrote)).
- **The key pushes are signed with is one for every back end**: the row
  of `mote_vapid` ([below](#the-key-pushes-are-signed-with)).
- **A call's members may be on different back ends**: who is in which
  room is in the database, and what their pages say to each other goes
  from back end to back end over `LISTEN`/`NOTIFY` ([calls across back
  ends](calls.md#more-than-one-process)). A ring reaches the person's lines
  and devices whichever back end holds them.

### Behind a transaction pooler

A transaction pooler (PgBouncer in transaction mode, and the poolers
hosts put before their databases) gives each transaction whatever server
connection is free, so nothing may be left on a connection between two:
the back end then keeps no statement by name (each is parsed where it is
sent), sets nothing for the session (`SET LOCAL` only, inside a
transaction), takes only locks of a transaction, makes no temporary table,
and does not LISTEN. Its only loss is LISTEN: it looks every `poll` ms, or
LISTENs on `MOTE_SQL_DIRECT`. `poll=0` (LISTEN alone) with a pooler and no
`MOTE_SQL_DIRECT` stops the back end as it starts, with why.

### Not as in SQLite

- **A full-text index** (`index … fulltext`) is not kept in Postgres yet:
  a program with one is refused as it starts.
- **`sql.open("app")` is still a SQLite file**: `sql.run` reaches the
  program's own SQLite databases, not the models' tables in Postgres.
- **Text holds no U+0000** in Postgres: one in a text value is kept as
  U+FFFF.
- **An `int` field given a fraction** keeps it rounded (`BIGINT`), where
  SQLite would have kept the fraction.
- **A whole number past 2^53** (an `int` or `time` of 9007199254740992 or
  more) is kept exactly, and read back as its text (`"9007199254740992"`),
  where SQLite gives the nearest number.
- **Each statement is a round trip**: a turn that writes a thousand rows
  makes some thousands of them, and holds the lock for that long. Rows by
  the thousand are `addAll`'s, in a `job fn` or a `migrate` block.
- **`mote test`** keeps its models in SQLite in memory, whatever
  `MOTE_SQL` says.

### What was checked

Against PostgreSQL 17, started by the tests themselves: `tests/all.sh
real_pg_models` (three back ends of one program at one database, two of
them started at the same moment on an empty one: the schema and a
`migrate` block made once; a page on one following what the others write;
25 create-once races, each won by one; 30 `atomic` read-and-writes over
three back ends; 40 jobs run once each; a session made on one back end
known on the other two, and `auth.signOutAll` on one ending it on all; a
`limit 5 per minute` answering 5 of 15 calls over three back ends, and
`MOTE_AUTH_LIMIT` counted across them; a turn that waits for another
back end's and is told the data is busy; a LISTEN connection cut by the
server; the server restarted under them; then every statement the back end told it is behind a pooler sent,
read from the server's log: none kept by name, no LISTEN, no `SET`, no
lock of the session, no temporary table) and `real_pg_suite` (sixteen entries of
the suite that keep models, `real_e2d_analytics`'s log, store and panel among them, run again in Postgres and held against what
they print with SQLite: all print the same but for the line where
`sql.run` writes the models' table, which in Postgres it does not reach)
and `real_pg_log` (the log and facts: three back ends appending to one log
at once while another reads it, and the same questions asked of SQLite and
of Postgres; [analytics.md](analytics.md#in-postgres)). **Not tried against a hosted Postgres or a real
pooler** (PlanetScale, Supabase, Neon, PgBouncer). To try one: start two
back ends of a program at it with `MOTE_SQL` the pooled address and
`MOTE_SQL_DIRECT` the direct one, then a third with only the pooled one,
and run `tests/pg_models.real.mjs`'s steps against them (ports 8106, 8107,
8108).

### Moving an app from SQLite to Postgres

An app that has run on the SQLite files of its data folder is moved to
Postgres by its own source, with the back end stopped:

```sh
MOTE_SQL='postgres://app:…@db.example.com:5432/shop?sslmode=verify-full' \
  mote migrate app.mote --to postgres --data /srv/shop/data --dry-run   # what it would do
MOTE_SQL='postgres://app:…@db.example.com:5432/shop?sslmode=verify-full' \
  mote migrate app.mote --to postgres --data /srv/shop/data
```

`mote migrate --to postgres` builds the program as a mover (its models,
`schema.lock`, and the runtime of its models' stores, with part `MOVE` in
place of the server: `runtime/server/move.mote`; none of the program's own
code, and none of its settings or secrets is asked for) and Bun runs it, with the data folder
(`--data`, else `MOTE_DATA`, else `data`) and `MOTE_SQL` as they are set
(`MOTE_SQL_DIRECT` and `MOTE_SQL_CA` too; accounts are read from
`MOTE_ACCOUNTS` when it names their folder: in Postgres they are the
database's, so accounts several apps shared are copied whole into each
app's database that is moved). Then the same build is started
with `MOTE_SQL` set as it was, on any data folder.

1. **The target's schema is made by the back end's own code**: the same
   statements, the same lock, the same tables of the back end's own, as a
   back end of this build makes them as it starts. `migrate` blocks are not
   run: the ones the data had run are copied as run.
2. **Each store is copied by its copier**, a table at a time, 5000 rows a
   transaction (`MOTE_MOVE_BATCH`), read from SQLite a batch at a time by
   rowid: no table is ever held whole. Each batch writes down how far it
   went (`mote_move`, in the same transaction), so **a move that was stopped**
   (killed, the line to the database cut) **goes on from the last batch
   kept** when the same command is run again.
3. **Every table is counted and summed on both sides**: a SHA-256 of each
   row as Postgres reads it back, added up, so that the order rows come in
   does not count. Then the report:

```text
moving `Shop` from /srv/shop/data to Postgres at db.example.com:5432/shop
store     table                         SQLite    Postgres  sum of the rows
models    Order                         1204311   1204311   same (79feb8729416)
records   mote_jobs                     3         3         same (63aaff13634e)
accounts  user → mote_user              5120      5120      same (b1144e431859)
…
schema 4 made as the back end makes it, and the 2 `migrate` block(s) the data had run written as run: a back end of this build starts on it as it is
not copied, as a back end on Postgres does not need them:
  mote_lease                  the leases of `server every … once` and `lock(name)`: taken again by whichever back end asks first
…
moved: start the same build with MOTE_SQL set as it is here
```

| Store | From | To |
|---|---|---|
| models | every `model`'s table in `app.sqlite`, and `mote_files` | the same names. Each value as the engine in Postgres reads it back: `int`, `time` and `bool` as `BIGINT` (a whole number past 2^53 too, exactly; the engine in Postgres gives one back as its text, [below](#not-as-in-sqlite)), `number` as `DOUBLE PRECISION`, text and JSON as text (U+0000 as U+FFFF), `bytes` as `BYTEA`, none as NULL. SQLite's rowid is carried as `mote_rowid`, so rows come in the same order and an id that is a rowid stays; the identity is set past the largest |
| records | `mote_migrated`, `mote_ran`, `mote_webhooks`, `mote_answered`, `mote_jobs` | the same: `migrate` blocks run, `server at` moments run, `webhook.once` ids, calls answered once, and the jobs as they stand (a waiting one keeps when it is due and how often it was tried; one that was running is taken again once its time is out, as after a crash) |
| accounts | `mote_auth.sqlite`: `user`, `session`, `acting`, `proven`, `factor`, `apikey`, `tokenkey` | `mote_user`, `mote_session`, …: password hashes, second factors' marks, API keys and the keys tokens are signed with, as they are. Who was signed in stays signed in; a token made before is good after |
| notify | `mote_notify.sqlite`: `inbox`, `device` | `mote_inbox`, `mote_device` |
| not copied | `mote_lease`, `mote_changes`, `mote_schema`, `mote_apps` | leases are taken again by whoever asks first; the records between back ends are read within a minute or never; the schema is made again at the same version. `limit` counts, sign-in tries and call rooms are in the back end's memory with SQLite: none is on disk, and they start full |
| stored files | `files/`: each `<id>`, `<id>.thumb`, `<id>.preview`, `<id>.poster` that a row of `mote_files` names, when `MOTE_FILES` is set ([an object store](#stored-files-in-an-object-store)) | the store, under the key the back end keeps it at (`<folder>/<name>`), the bytes as they are, with the row's type (a picture's, as it is sniffed); one over 8 MB in parts of 8 MB, as the back end sends one. Sent **after the rows**, which are in Postgres by then (a back end with the store takes away, an hour on, what no row knows). One the store has already at its size is not sent again, so a run that goes on sends only the rest; then the folder is listed, and each must be there at its size, or the move is not over. A file no row names, and anything else in `files/` (a `.part`), is not sent: the report counts them. Without `MOTE_FILES` they stay in `files/`, which a back end on Postgres without the setting still reads |
| log | `log.sqlite`: each `log`'s segment tables (`"Events__s000001"`: `offset`, `at`, `row`), `mote_log_segments`, `mote_log_readers` | `mote_log_rows` (`log` the log's name, the offsets as they are, `row` the JSON text as SQLite keeps it), `mote_log_segments` and `mote_log_readers` row for row (a reader already there is replaced). The tables and the append (`mote_log_append`) are made by the back end's own code; `mote_log_head` is left without rows, and the first append makes its row from the segments, so it goes on from the last offset ([analytics.md](analytics.md#in-postgres)). Each segment is counted and summed against its range of offsets. Not moved where `MOTE_LOG_FILE` keeps the log in a file of its own |
| facts | `analytics.sqlite`: each `fact`'s table, `"F__alias"`, each rollup's `"F__r_name"` and `"F__r_name__u"` | the same tables, made by the back end's own code ([analytics.md](analytics.md#postgres-where-the-models-are)), the same columns: a yes-or-no as `BOOLEAN`, `props` and json as `JSONB` (U+0000 as U+FFFF), the rollups' keys as they are. Not moved where `MOTE_ANALYTICS` names another store |
| push key | `vapid.json`, the key devices signed up for notifications with | the one row of `mote_vapid`, written by notify's own code ([the key](#the-key-pushes-are-signed-with)) before the move is marked finished, then read back: it must be the file's key, or the move is not over. So every device signed up on SQLite is still reached from Postgres, with no file on the new back end's disk. (`MOTE_VAPID`, where it is set, is still the key a back end signs with.) Not moved for a program that sends no notifications |
| left as it is | a database of the program's own (`sql.open`), the program's own files | they stay in the data folder. (The mail queue's messages are stored files, moved with the rest; rows an earlier build of the mail extension queued are carried as the new build first starts on the folder, which it must have done before a move: the move asks for the data at the build's schema) |

**What it refuses**, having written nothing:

- **A data folder a back end has open**: each SQLite file is taken with
  SQLite's exclusive lock for the whole move, which a file another process
  has open cannot be given ("… is open in another process: stop the back
  end that keeps this data folder"). A back end started on the folder while
  the move runs cannot open it.
- **Data at another schema than the build's**: a folder written by an older
  build is brought to this one by starting this build on it once; one
  written by a newer build is moved with that build's source. A
  `schema.lock` behind the source is refused too.
- **A target that holds this program's data already**: its rows (a back end
  started on it, a move that finished: "this data was moved into it
  already"), or a move begun from SQLite files that have changed since.
  `--replace` says which tables it drops, drops them (this program's models'
  and the back end's own, in one transaction) and moves the data again.
- **A program Postgres cannot keep yet**: one with a full-text index
  (`index … fulltext`), as its back end would be refused there.
- **A database of another program's** (its `app` name is kept with the
  schema), even with `--replace`. And a target that other back ends are
  connected to (by their `application_name`), but for a dry run or a move
  that goes on.

**While a move is not over** the schema is kept under a name that is not
the program's: a back end started on the database is refused as it starts
("this database keeps the models of `Shop (being moved from SQLite: …)`"),
and the name is the program's only once every table is the same on both
sides. A table that is not stops there: the report says which, and
`--replace` moves it again.

**`--dry-run`** (or `--plan`) prints the schema's statements as Postgres
would run them, each table with its rows, what is not copied and why, and
whether the target is empty, holds data, or has a move to go on with; it
writes nothing.

Measured on this machine (PostgreSQL 17 and Bun 1.4.5 on the same Mac): a
model of 3 000 000 rows (550 MB of SQLite), copied and summed on both sides
in 57 s, the mover's memory at 300 MB, as it was for 300 000 rows (250 MB).
`tests/all.sh real_pg_move` checks it against a Postgres 17 of its own: a
program run on SQLite and given rows of every kind, accounts with
passwords, a second factor, an API key and a token, jobs waiting (one
tried twice), a `migrate` block run, a webhook's id, notify's inbox and
devices, two stored files (one of 9 MB) and a picture kept beside one; the move refused while the back end runs, at another program's
database, with no `MOTE_SQL`; a dry run; the move, the files into a stand-in object store
(`tests/svc_standin.mjs`, asking what R2 asks of parts) and one no row
names left; the same build started on Postgres with `MOTE_FILES` and an
empty data folder, answering every call as before
(the rows value by value, the old sessions and passwords, the second
factor still asked for, the key and the token, devices, inbox, jobs, the
files and the picture read from the store, the push key the same), its
page drawing the same list, a job queued on SQLite run there; a second
move refused, `--replace`; then 200 000 rows more, a move killed part
way, a back end refused on the half-moved database, and the move run again
going on from where it stopped, the identity past the last row; then
`tests/pg_log` on SQLite (a log in 14 segments of two logs, a consumer
that has read it all, facts with rollups, an alias, a text with U+0000),
moved, and on Postgres answering 16 of 16 questions as on SQLite, its next
append taking the offset after the last, and no `log.sqlite` or
`analytics.sqlite` made in its folder. By hand,
not in the suite: `examples/playground` (schema 9) run on SQLite, moved,
started on Postgres, and signed in to with the password given on SQLite.

## Stored files in an object store

Give `MOTE_FILES` a bucket of an S3-compatible store (Cloudflare R2, AWS
S3, Backblaze B2, MinIO, …) and the bytes of a model's `file` fields are
kept there, not in `files/` of the data folder. Nothing in the program
changes, and nothing of a file is on the back end's disk: it is sent to
the store as it arrives and to the browser as the store sends it.

```sh
MOTE_FILES='s3://shop-files/app?endpoint=https://<account>.r2.cloudflarestorage.com' \
MOTE_FILES_KEY_ID=… MOTE_FILES_SECRET=… bun dist/server/main.js
```

| | |
|---|---|
| `s3://<bucket>/<folder>` | The bucket, and the folder in it the files are kept under (none: its top). Several programs can share a bucket, each with a folder of its own. |
| `endpoint` | The store's address: `https://<account>.r2.cloudflarestorage.com` for R2. Unsaid: AWS's, `https://s3.<region>.amazonaws.com`. |
| `region` | What requests are signed for: `auto` unsaid with an `endpoint` (what R2 takes), else `AWS_REGION`, else `us-east-1`. |
| `style` | `path` (`https://endpoint/bucket/key`) or `virtual` (`https://bucket.endpoint/key`): path unsaid with an `endpoint`, virtual at AWS. |
| `MOTE_FILES_KEY_ID`, `MOTE_FILES_SECRET` | The store's key: for R2, an API token's "Access Key ID" and "Secret Access Key", allowed to read and write objects in that bucket. Unset, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` and `AWS_SESSION_TOKEN`. The secret is a [secret](#secrets): no line of the log holds it. |

Anything else, a key not set, or an address that is not one stops the
back end as it starts, with why. Unset, the files are in `files/` as they
always were. `mote test` keeps them on disk whatever it says.

- **Each file is the object `<folder>/<id>`**, its id the 32 letters of
  its value's `id`; a picture kept beside it
  ([`files.derive`](models.md#a-picture-kept-beside-a-file)) is
  `<folder>/<id>.thumb` (`.preview`, `.poster`). The object's
  `Content-Type` is the file's type. What a file is called, whose it is
  and its size are its row of `mote_files`, in the models' database (in
  Postgres with [`MOTE_SQL`](#models-in-postgres)), as on disk.
- **Sending a file** (`files.upload`, `POST /file`, `files.keep`): up to
  8 MB is one request; a larger file is sent in parts of 8 MB as it
  arrives (an upload in parts: every part the same size but the last, as
  R2 asks, and 5 MB at least, as S3 and R2 ask), one part held at a time.
  The cap (`MOTE_MAX_FILE`) is counted as it comes; a file over it, or
  one whose sending fails, is let go of, with what the store had of it.
  The store is told no ACL (R2 has none) and no checksum but the
  signature's own (`x-amz-content-sha256`, of each request's bytes).
- **Serving it** is as from disk: the row's `read` rule first (the same
  `404` to whoever may not read it), the same headers, `ETag`, `304`,
  `Range` (`206`, `416`): a piece is asked of the store as the browser
  asked for it, and what the store sends is passed on as it comes. The
  back end never sends the browser to the store (a presigned address):
  the address would work for anyone who had it, for as long as it was
  signed for, and the store could not send the headers that keep a file
  from running as a page of the site. Its size is the one its row keeps;
  a `304` is answered from the row, without asking the store.
- **A file goes when its row lets it go**, as on disk, once the turn is
  kept: its row of `mote_files` is marked, the objects (it and the
  pictures beside it) deleted, then the row. A turn that is undone
  deletes nothing: the file a row would have let go of stays that row's,
  and a file it would have taken stays pending, for another row to take
  or the sweep. Where the store does not answer then (it is asked three
  times), the row stays marked, and the sweep deletes the objects later.
- **The sweep** (every ten minutes, one back end at a time of those at
  the database) deletes only what the database says may go: a pending
  file nobody took within the hour, and the objects of every marked row.
  A file is written to `mote_files` before its first byte is sent, so
  everything this deployment puts in the store has a row first.
- **An object no row knows is never deleted of the sweep's own accord**
  ([files no row knows](#files-no-row-knows)). As a back end starts and
  once a day it lists the folder, counts the objects of the form above
  (`<id>`, `<id>.thumb`, …) that no row of `mote_files` knows and that are
  an hour old, and says how many in its log. Anything else in the folder
  is let be.
- **`files.bytes(f)`** reads it from the store, whole. **`files.path(f)`**
  brings it to the machine first, into `files-cache/` of the data folder
  (written as it comes; one there already is used again), for `proc.run`
  and the like; the sweep takes away what has not been asked for in an
  hour.
- **Not in a [snapshot](#snapshots)**: the store keeps them. Turn on the
  bucket's own versioning or replication if they must be kept from a
  delete. `mote restore` puts back the databases, and the files are where
  they were.
- **Moving the files of an app** into a store: `mote migrate --to
  postgres` with `MOTE_FILES` set does it, after the rows
  ([moving an app](#moving-an-app-from-sqlite-to-postgres)). By hand: copy
  each file of `files/` to `<folder>/<its name>` (the name is already
  `<id>` or `<id>.<kind>`), with `Content-Type` the type its row of
  `mote_files` says, then start the back end with the setting. Nothing in
  the databases changes. **The rows first**: a back end with the store
  takes away, once they are an hour old, the keys no row of `mote_files`
  knows, so the rows must be in its database before it starts, or within
  the hour.
- **Several back ends, one store**: give each the same `MOTE_FILES` and
  the same database (`MOTE_SQL`): a file sent to one is served by the
  others.

Run by `tests/all.sh real_files_store`, against a stand-in store that
checks every signature and asks what R2 asks of parts: two back ends at
one database and one store, and two with their models in Postgres; 256 MB
sent to one and read from the other, neither holding more than a few MB
of it; pieces; the rules; a file replaced, removed, its turn undone; the
store not answering as a row goes; the sweep; the cap; a wrong key;
settings refused; then the drivers of `real_backend3`, `real_photos`,
`real_media_page` and `real_slick_files` with the setting on, each
printing what it prints with the files on disk. **Not tried against R2
or S3 themselves.** To try one: set `MOTE_FILES` and the key at a
bucket, and run `tests/files_store.real.mjs`'s first half against two back
ends (ports 8461, 8462), reading the store's keys from its own listing.

### Files no row knows

A stored file (in the store, or in `files/` of the data folder) that no
row of `mote_files` knows is **kept**, however old. A table that is empty
or behind (a database set up by hand, restored from an older backup,
rows not moved yet, `MOTE_SQL` pointed at the wrong one) would otherwise
have the sweep delete every file people kept. The sweep counts them
instead (an hour old at least, of the form the files are kept under) and
says so in the log, once for each count it finds:

```json
{"level":"warn","msg":"stored files no row knows: kept","where":"app/","count":2817,"first":["0a1b…","…"],"words":"none was taken away. …"}
```

**To take them away**, once the database is known to be the right one
and whole: start the back end with `MOTE_FILES_SWEEP_UNKNOWN=1`. Its first
sweep (two seconds after it starts) deletes them, and the log says how
many; then start it again without the setting. It is a setting of the
back end's, not a `mote` command, because only the back end reaches both
the database and the store with their keys.

What the sweep still takes away by itself is what the database says may
go: a pending file nobody took within the hour (with its bytes), a row's
file once the row lets it go (the store's objects of a row marked to go),
and in `files/`, a `<id>.part` an upload left an hour ago. A file a back
end wrote to `files/` and stopped before recording (between the two
steps) is one no row knows, and is counted with them.

### Containers with an ephemeral disk

A back end in a container whose disk goes with it (Cloudflare Containers,
a Kubernetes pod without a volume, Fly.io without a volume) loses what it
kept in its data folder each time it is started again, and several of
them each have a folder of their own. What a program keeps there, and
what keeps each elsewhere:

| In the data folder | What | Kept elsewhere by |
|---|---|---|
| `app.sqlite` | the models' rows, jobs, answered calls, leases | `MOTE_SQL=postgres://…` ([models in Postgres](#models-in-postgres)) |
| `mote_auth.sqlite` | accounts and sessions | `MOTE_SQL=postgres://…`, where the program has models (with none, they stay in SQLite) |
| `mote_notify.sqlite` | the notifications' inbox and devices | the same |
| `vapid.json` | the key devices were signed up for notifications with | `MOTE_VAPID`, or `MOTE_SQL=postgres://…` with models ([the key](#the-key-pushes-are-signed-with)) |
| `files/` | the stored files of `file` fields | `MOTE_FILES=s3://…` ([above](#stored-files-in-an-object-store)). A back end whose database has no row for a file there, or in the store, keeps it and says so ([files no row knows](#files-no-row-knows)): a container started at a database that is not the right one deletes nothing |
| `files-cache/` | what `files.path` brought from the store | nothing needed: brought again when asked |
| `log.sqlite` | the program's [`log`](analytics.md#log)s | `MOTE_SQL=postgres://…` where the program has a model, with `MOTE_LOG_FILE` unset ([in Postgres](analytics.md#in-postgres)); `MOTE_LOG_FILE` keeps it in a file, on this disk unless that is a volume |
| `analytics.sqlite` | its [`fact`](analytics.md#fact) tables | `MOTE_SQL=postgres://…` where the program has a model, with `MOTE_ANALYTICS` unset ([Postgres, where the models are](analytics.md#postgres-where-the-models-are)), or `MOTE_ANALYTICS=clickhouse://…`; `MOTE_ANALYTICS=sqlite:…` keeps them on a disk |
| the folder itself | what it writes and reads with `fs` (and the folders `fs.folder` names), `<name>.sqlite` of `sql.open(name)`, answers written with `net.send(…, {to})`, files its routes answer with (`{file}`) | nothing: the program's own. What must last goes in a model or a `file` field |
| `smtp/spool/` | a message an SMTP server of the [mail extension](mail.md) is receiving | nothing needed: only until `smtpMessage` has answered; the sender sends again what was not answered |
| `backups/` | [snapshots](#snapshots) | `MOTE_BACKUP` naming a disk that lasts; Postgres and the store keep their own |

**`mote check --disk`** says which of these a program keeps, from its
code, before it is deployed: each with what keeps it elsewhere, and, for
what is the program's own doing, the calls and routes whose code does it
(`--json`: the same as data):

```text
app.mote: what the back end keeps on its own disk (the data folder, MOTE_DATA)
  (A container's disk that goes with it loses each of these; set what is after `elsewhere` to keep it elsewhere.)
  app.sqlite: the models' rows
      elsewhere: MOTE_SQL=postgres://…
  the data folder: what it writes and reads with `fs` (and `fs.folder`'s folders)
      elsewhere: nothing: the program's own; a model, or `files.keep`, for what must last
      by: note, GET /report
```

**As it starts**, a back end says it once in its log, a warning (`kept on
this machine's disk, and lost with it`, with `folder` and `kept`: what is
left of that list once its settings are read, so that `MOTE_SQL`,
`MOTE_FILES`, `MOTE_VAPID` and ClickHouse each take theirs off it):

| `MOTE_DISK` | |
|---|---|
| unset | said where the models are in Postgres (several back ends, each with a disk of its own), not otherwise |
| `ephemeral` | said: the disk goes with the machine |
| `kept` | never said: the disk lasts, and what is on it is each back end's own on purpose |

Anything else stops the back end as it starts. Under `mote test`, never.

A program built with the mail extension's queue (`mailQueue`) keeps the
message it queued in a file of the data folder until every recipient is
settled, up to five days, and a retry may be taken by another back end:
such a queue needs a disk that lasts and is shared, until it keeps its
messages elsewhere.

### The key pushes are signed with

A device signed up for notifications through a page is reached only with
the key the page was given (`notify.key`): a back end with another one is
refused by the push service. Which key a back end has:

1. **`MOTE_VAPID`**, when it is set: a [secret](#secrets), the private key
   as the JWK `vapid.json` holds (`{"kty":"EC","crv":"P-256","x":…,"y":…,"d":…}`),
   or its 32 bytes alone in base64url. Nothing is written. One that is not
   a P-256 key stops the back end as it starts.
2. **With the models in Postgres**, the one row of `mote_vapid`: made by
   the first back end that needs it (under the lock the schema is made
   under, so that of several started at once on an empty database, one
   makes it and the others read it), and read by every other. A
   `vapid.json` the data folder already holds is the one kept there, so
   the devices signed up before are still reached.
3. Otherwise **`vapid.json`** in the data folder, made on first use, as
   it always was.

To give a key to back ends that kept theirs in `vapid.json`:
`MOTE_VAPID="$(cat data/vapid.json)"`; or, moving the app's data to
Postgres, `mote migrate --to postgres` writes the file as the row of
`mote_vapid` ([moving an app](#moving-an-app-from-sqlite-to-postgres)).

Run by `tests/all.sh real_ephemeral`: two back ends at one Postgres
started at once on an empty database give pages one key, a device enabled
through one is pushed to by the other, and again after both start with
fresh data folders (a push service of the test's own refuses a push
signed with any other key); `MOTE_VAPID` in both forms; a `vapid.json`
carried into Postgres; what each says of its disk, under each setting.

## A host paced, and a breaker

`net.pace(host, {per, max})` and `net.breaker(host, {after, rest})` say how
the back end treats a host, for every request it makes there
(`net.send`, `net.stream`, `net.get` and the rest), said once in a `server
start` block. `host` is its name (`"api.github.com"`), or `"*"` for every
host no other line names.

```mote
server start
  net.pace("api.github.com", {per: 1000, max: 10})
  net.breaker("api.github.com", {after: 5, rest: 30000})
  net.breaker("*", {after: 10, rest: 60000})
```

- **Pace**: at most `max` requests begin in any `per` milliseconds; one more
  waits for its turn, in the order they came. Kept by each process: two
  back ends at one service pace each its own. (With `retries`, each try
  takes a turn.)
- **Breaker**: after `after` tries running (5 unsaid) that got no answer, or
  a 5xx, the host is not asked for `rest` milliseconds (30 s unsaid): each
  request fails at once as **"offline"**, `net: api.example.com has not
  answered 5 times running, and is not asked again until 30 s from now`
  (`err.data` is `{host, until}`). Then one request is let through: if it is
  answered (anything but a 5xx) the host is asked as before, else it rests
  again. A 429 is a limit, which `retries` and Retry-After are for: it does
  not count. The rest is by the back end's clock, so a test moves it on.
- **`net.health()`**: each host so named and how it stands now (`[{host,
  pace: {per, max, recent, waiting}, breaker: {after, rest, failures, open,
  until, opened}}]`). The [admin](admin.md) extension's Health shows it.
- A program that says neither has its requests made as before.
- **With a call's own `retries`, `retryOn` and `idempotency`**
  ([data.md](data.md#netsend)), in this order, for each try: the try waits
  for its turn at the host's pace; the breaker, if it is open, refuses it at
  once, and then the call is not tried again (its tries would only meet the
  same refusal); else it is sent, over HTTP/2 where `http2: true` says so.
  An answer in `retryOn` (or the usual 408, 425, 429, 5xx) is tried again
  after its Retry-After, and a 5xx or no answer counts toward the breaker. A
  POST or PATCH is tried again only with an idempotency key (`H290` where
  it is written without one), but for `retryOn: [429, 529]`, answers that
  say nothing was done.
- Refused when compiled (`H321`): a host written with a scheme or a path,
  options missing.

Tested in `tests/lock/app.mote` (`mote test`), and over HTTP with two back
ends of one app at one database and a stand-in that is up, then down
(`tests/all.sh real_lock`). Source: `runtime/server/shared.mote` (part
`LCK`), `runtime/server/net.mote` (part `NPC`).

## Live values

```mote
// docs: whole
shape Msg
  who: string
  text: string

state room = "kitchen"
state draft = ""
state heard = ""

server live fn messages(room: string): Msg[]
  let d = sql.open("chat")?
  sql.run(d, "create table if not exists msg(room text, who text, text text)")?
  let rows: Msg[] = sql.run(d, "select who, text from msg where room = ? order by rowid", [room])?
  return rows

server fn say(room: string, who: string, text: string): number
  let d = sql.open("chat")?
  sql.run(d, "create table if not exists msg(room text, who text, text text)")?
  sql.run(d, "insert into msg values (?, ?, ?)", [room, who, text])?
  changed("messages", room)
  emit("said", {who, room})
  return 1

live msgs: Msg[] = messages(room) else []

on said(e: {who: string, room: string})
  heard = `${e.who} spoke in ${e.room}`

action send
  say(room, "me", draft)?
  draft = ""

column gap=8 padding=16
  row gap=8
    for r in ["kitchen", "garage"]
      button r press={room = r}
  input value=draft submit=send
  button "Send" press=send
  for m in msgs
    text `${m.who}: ${m.text}`
  text heard color=dim
```

- `server live fn messages(room: string): Msg[]` is a `server fn` the page
  may also keep a value on. It can still be called like any `server fn`.
- `live msgs: Msg[] = messages(room) else []` keeps it. The value is sent
  once, again when `room` changes, and again whenever a `server fn` says
  `changed("messages", room)`.
- `changed(name, …args)`: every page whose call to `name` **starts with
  those arguments** gets the new answer. `changed("messages")` alone
  refreshes every room.
- `else` is the value until the first answer. Without it the value is
  `none` until then.
- A `live` value must be a call to a `server live fn`, or a read of a
  `model` (`live msgs = Message.find({room}) else []`), which needs no
  `changed` at all ([models.md](models.md#models-on-the-back-end)) (`H096`).
- `changed`, `emit` and `emitTo` are the back end's to say: in the page they
  are refused (`H095`).
- A value kept on a **model's** read is not sent whole after each write:
  the page is sent the row that changed, and puts it in the list it holds
  ([models.md](models.md#what-a-write-sends-a-page)). A `server live fn` is
  program code: its value is worked out again and sent whole, when the
  program says `changed`.

One WebSocket (`/live`) carries every live value and event of a page. It is
opened when first wanted and opened again after it drops (0.4 s after the
first drop, doubling, 8 s at most, each wait shortened by a random part;
after a back end that [said it was stopping](#health-and-stopping), a random
part of a second, or of `MOTE_BYE_MS`); what the page keeps is asked for again
on every opening. Signing in or out reopens it as the new person. A
`server live fn` with `requires signedIn` is refused to a line nobody is
signed in on, quietly: that is how things are before anyone signs in, so
nothing is logged, the value is its `else` (or `none`), and it starts by
itself when someone signs in (and goes back to its `else` when they sign
out). Who a line speaks for is asked again each time a value of
its is worked out, so a session ended elsewhere (another tab, another app
that [shares the accounts](#accounts-several-apps-share)) stops being
served as that person.

### Is there a line: net.online

`net.online` is a bool the page follows: whether it can reach out. It is
false when the browser says there is no network, when the open line
(`/live`) has dropped and is not yet open again, and after a call to the
back end got no answer at all (until one does). So a page that keeps a
`live` value or hears an event knows within a moment that the back end is
gone, and, since the line opens itself again, that it is back:

```mote
// docs: whole
state unsent: string[] = []
state draft = ""
state sent = 0

server live fn count(): number
  return 7

server fn post(words: string): number
  return words.length

live kept: number = count() else 0

action send
  if !net.online
    unsent.push(draft)
    draft = ""
    return
  post(draft)?
  sent += 1
  draft = ""

action flush
  for words in unsent
    post(words)?
    sent += 1
  unsent = []

watch net.online
  if net.online flush()

column gap=8 padding=16
  if !net.online
    text "No connection: what you write is kept and sent when it is back." color=danger
  input value=draft
  button "Send" press=send
  text `${sent} sent, ${unsent.length} waiting, ${kept} kept`
```

A page with no `live` and no `on` has no open line: there `net.online` is
the browser's word and what the last call found. It is the page's to ask
(`H092` on the back end).

**A page this machine serves to itself** (from `localhost`, `127.0.0.0/8` or
`[::1]`) reaches its back end with no network at all, and a browser may say
there is none while it answers (Chromium does, in a container with only a
loopback). So there the browser's word is not asked: `net.online` is the
open line and what the last call found, and a call is always tried (once,
with no wait, while the browser says there is no network).

**A call that finds nobody there is not a fault.** When a call to a `server
fn` or a model gets no answer (no network, the back end stopped), it is
[sent again](#a-call-is-answered-once), twice, and then fails
like any call: `else` gives the fallback, and with `?` the action stops and
`failure(action)` has the words. Nothing is written to the console by the
runtime for it, in either case. (The browser's own line in its console
about the request, `net::ERR_…`, is the browser's and cannot be kept out.)

**A write of a model the page has shown is not failed: it is kept.**
`Message.add(row)` made while the line is down stays on the page,
`pending`, and is sent when the line is back
([models.md](models.md#a-write-shows-at-once)). So the page above keeps an
outbox by hand only because `post` is a `server fn`; with a model it would
need none of it.

Source: `runtime/page/rpc.mote` (parts `NO`, `LV`, `RPC`), `runtime/server/live.mote`.

## Events

A `server fn` says:

- `emit("said", {who, room})`: every open page hears it.
- `emitTo(userId, "said", …)`: that person's pages hear it.

A page hears it with a top-level `on`:

```mote
on said(e: {who: string, room: string})
  heard = `${e.who} spoke`
```

The body is like an action's: it may write state and wait. Events are not
kept: a page that is not open when one is sent never hears it.

The same line carries what the browsers in a call say to each other to get
connected, and `server call(room: string): bool` is the back end's word on
who may be in one: [calls.md](calls.md).

## Notifications

Through the back end:

```mote
// docs: whole
// A direct message: pushed to the person's phones only, with what the page needs to act on it.
state heard = ""

server fn dm(to: string, text: string): number requires signedIn
  let from = auth.me()?
  let note = {title: "New message", body: text, url: `/#/dm/${from?.id ?? ""}`}
  notify.send(to, note, {data: {why: "dm", from: from?.id ?? ""}, only: "phone", tag: "dm"})?
  return 1

on notified(n: {id: number, title: string, body: string, url: string, data: {why: string, from: string}})
  heard = `${n.data.why} from ${n.data.from}: ${n.body}`

// A notification was pressed, and this window was brought forward for it.
on notify.opened(n: {id: number, title: string, body: string, url: string, data: {why: string, from: string}?})
  heard = `opened ${n.url}`

action allow
  notify.enable()?

column gap=8 padding=16
  if notify.allowed() == "default"
    button "Tell me about new messages" press=allow
  if notify.allowed() == "denied"
    text "Notifications are turned off for this site in the browser." color=dim
  text heard
```

`notify.send(userId, {title, body, url})` in a `server fn`:

1. puts it in that person's inbox;
2. tells their open pages (the event `notified`, with
   `{id, title, body, url, at, read, data}`);
3. pushes it to their devices (Web Push; the keys are the back end's own,
   made on first use and kept as `vapid.json` in the data folder; with
   the models in Postgres, in the database, and `MOTE_VAPID` gives them:
   [the key](#the-key-pushes-are-signed-with)).

A third value says how, each part optional:
`notify.send(userId, note, {data, only, tag, silent, renotify})`.

| | |
|---|---|
| `data` | Anything that is JSON, of the program's own: why the person is told, which message, what sound. It is handed to `on notified`, kept in the inbox, and carried by the push to `on notify.opened`. 2000 bytes as JSON at most (a push is small: send an id, and let the page ask for the rest); more is a failure of the call. |
| `only: "desk"` or `"phone"` | Only the devices of that kind are pushed to, and only open pages of that kind hear `notified`. What a device is, is [below](#what-a-device-is). |
| `only: [id, …]` | Only those devices, by their ids (as `notify.devices` gives them), and the pages open in those browsers. An id that is not one of that person's devices reaches nobody. |
| `tag` | Notifications with one tag take each other's place on the device instead of piling up. |
| `silent: true` | No sound or buzz. |
| `renotify: true` | With a `tag`: the one that takes another's place makes its sound again. |

The inbox gets every notification, whatever `only` says: it is the person's,
not a device's. A long `title` or `body` is kept whole in the inbox and cut
in the push (300 and 900 bytes), which a push service takes only up to 4096.

In the page, for whoever is signed in:

| Call | Gives |
|---|---|
| `notify.allowed()` | `"granted"`, `"denied"` or `"default"` (not asked yet): what the browser holds, as a value the page follows. It changes when the person answers, and when they change it in the browser's settings. Does not wait and cannot fail. |
| `notify.enable()` | Asks, and signs this device up for pushes: `true` if allowed. `notify.enable({kind: "phone"})` says what the device is. |
| `notify.disable()` | Signs this device off: `true` if it was signed up. |
| `notify.devices()` | The signed-in person's devices, each `{id, kind, here}`; `here` is true of this one. Never anyone else's, and never an address or a key. |
| `notify.kind()` | `"desk"` or `"phone"`: what this page says its device is. Does not wait. |
| `notify.inbox()` | The last 200, newest first, each `{id, title, body, url, at, read, data}`. |
| `notify.read(id)` | Marks one read. |

- **`on notified(n: {…})`** runs in every open page of that person the
  notification is for. Say the type of `data` there as you send it.
- **`on notify.opened(n: {id, title, body, url, data})`** runs when the
  person presses a notification the system showed: the app's window in front
  (or any, if none is) is brought forward and told which one. With no window
  open, the app is opened at the note's `url` instead (and no page is told:
  the address says where to go), unless the program has an `on
  push.received` or shows notifications with buttons: then that window is
  told too, and `n.action` is the button pressed (`""` for the notification
  itself; [below](#a-push-the-apps-own-code-opens)). One the page showed
  itself with `notify.show` is heard too, with `id: 0`, `url: ""` and no
  `data`, unless it said them.
- In a `server fn`, `notify.devices(userId)` is that person's devices
  (`notify.devices()`: the caller's), to choose from for `only`.
- `notify.send` in the page is refused (`H097`), and so are `notify.enable`,
  `notify.disable`, `notify.allowed` and `notify.kind` in a `server fn`.
- The inbox and the devices are rows in `mote_notify.sqlite` in the data
  folder, or, with the models in Postgres, in `mote_inbox` and `mote_device`
  there ([notifications in Postgres](#notifications-and-calls-in-postgres)). A push needs a built app (`mote build`, not `--single`): its
  service worker shows what arrives. `MOTE_CONTACT` (a `mailto:` address) is
  what the push service is told about who sends.

### What a device is

A back end cannot see a device; it has the page's word, said when the page
calls `notify.enable()` and kept with that device's subscription:

1. what the browser says of itself, where it says
   (`navigator.userAgentData.mobile`: Chrome, Edge, Android's browsers);
2. else whether the browser's name has `Mobi`, `Android`, `iPhone`, `iPad`
   or `iPod` in it (Safari and Firefox on a phone);
3. else whether the first thing to point with is a finger and nothing hovers
   (an iPad, which names itself as a desktop).

`"phone"` if so, `"desk"` if not: a tablet with a keyboard and a mouse can be
either. Where the program knows better (a setting, the window's width),
`notify.enable({kind: "phone"})` says so, and that is what the device stays
until it is enabled again. A page that never enabled anything answers
`notify.kind()` by the same three questions. It is one person's own word
about their own device: it decides which of *their* devices are told, and
nothing else.

### Who can do what

- **Only the back end's own code sends.** There is no call a page can make
  that notifies anyone: `notify.send` is a `server fn`'s, and who that fn
  lets notify whom is the program's to decide (`requires signedIn`, a rule,
  a check of who is in the conversation).
- **A device is signed up by whoever is signed in, as theirs.** The call
  takes no person's id, so a page cannot sign a device up under someone
  else's, nor say what kind anyone else's device is. One person has 20
  devices at most (the oldest goes when another comes).
- **`notify.devices()` in the page is the caller's own**, ids and kinds: no
  call tells a page of another person's devices. An id means something only
  among its own person's devices.
- **Where a push goes is checked.** A subscription's address is whatever
  the page handed over, so it is taken only if it is an `https` address with
  no name and password in it; when a push is sent, the host it names must
  have only public addresses (not this machine, not a private network), and
  an answer that points elsewhere is not followed. One that fails this is
  forgotten. `MOTE_PUSH_ALLOW` (names, `*.names`, addresses, `10.1.0.0/16`,
  with commas between) lets a push service of your own through, over `http`
  too.
- A browser's subscription belongs to whoever enabled it there last: when
  another person signs in on the same browser and enables notifications,
  the device is theirs and no longer the first person's.

Notifications without a back end (`notify.ask`, `notify.show`,
`push.subscribe`) are in [data.md](data.md#notifications-without-a-back-end).

### A push the app's own code opens

What a push carries is shown as it is, unless the program says otherwise.
For a push it cannot show as it is (sealed to a key only the device holds),
`on push.received(p)` is the program's own code, run in the service worker
when a push arrives, also when no page of the app is open:

```mote
// docs: whole
app "Mail"

state note = ""

// The back end sends {data: {sealed}}: what it cannot read itself.
fn openNote(key: json, sealed: string): string
  let all = bytes.base64(sealed)?
  return crypto.aes.open(key, all.slice(0, 12), all.slice(12), {aad: "push"})?.text()

on push.received(p: {data: {sealed: string, from: string}})
  let key = db.get("device-key")?
  let text = openNote(key, p.data.sealed)?
  let buttons = [{id: "archive", title: "Archive"}, {id: "reply", title: "Reply"}]
  notify.show("New message", text, {actions: buttons, data: {from: p.data.from}, tag: p.data.from})?

// A press on it, or on one of its buttons (`n.action`: "archive", "reply", or "" for the notification).
on notify.opened(n: {id: number, title: string, body: string, url: string, data: {from: string}?, action: string})
  note = `${n.action == "" ? "opened" : n.action}: ${n.body}`

text note
```

- **What it is handed** is what the push carries, read as JSON (a text that
  is not JSON is handed as the text). From `notify.send` that is `{id,
  title, body, url, data}`: send the sealed bytes in `data`, and a `title`
  and `body` that say nothing (they are kept in the inbox as they are).
- **What it may use**: `db` (the store of the page at the app's start: what
  the page kept there, a key handle from `crypto.aes.key` too), `crypto`
  (`aes`, `x25519`, `ed25519`, `hash`, `hmac`, `hkdf`, `random`, …), `notify.show`,
  `bytes`, the program's plain fns, and its `server fn`s (called as the page
  calls them, with the browser's own cookie: as the person signed in there).
  There is no page: a state, an action, a component, `toast`, `route`,
  `fs`, `net` and the rest of the page's are refused (`H426`, `H427`, each
  with what to do instead), and so is `crypto.argon2id`, `crypto.mlkem768`
  and `crypto.pow` (`H428`: batteries, which the worker does not carry).
  There is one `on push.received` (`H429`), and it takes one value (`H425`).
- **If it shows nothing**, the worker shows one of its own, as a browser
  requires for every push: the app's name, and `Something new`. It never
  holds anything the push carried. It is shown too when the handler fails
  (a key that does not open what came, `fail(…)`), and the failure is
  written to the worker's console, by its message alone.
- **`notify.show(title, body, {…})`**, there and in a page, says how:
  `actions: [{id, title}]` (buttons: Chrome and Edge show up to two; a
  browser that draws none shows the notification without them), `data` and `url`
  (handed to `on notify.opened`; `url` is where the app opens when no
  window is), `id`, `tag`, `silent`, `renotify`, `sticky` (it stays until
  it is dealt with).
- **A press** brings a window of the app forward and tells it, with
  `action`: the button's `id`, or `""`. With no window open, the app is
  opened at the note's `url` and that window is told once it listens.
  (`tests/all.sh real_sw_push` presses a button in a page that is open; a
  press with no window open cannot be made from a test, since a browser
  opens a window only for a person's own press.)
- **It is a file of its own**, `push.js`, with the handler, the fns it
  calls and what of the runtime they use; the page carries none of it, and
  the worker loads it as it starts. Under `update=ask` it is held to the
  build the app runs: [delivery.md](delivery.md#a-push-handler-under-updateask).
  With `policy=strict`, a page's policy names `'self'` among its scripts
  (a host that sends the policy as a header sends it with the worker too,
  and the worker loads a script of the app's own).
- **A call's ring** pushed to a device ([calls.md](calls.md#ringing)) is the
  runtime's own: the worker shows it with Answer and Decline, and neither `on
  push.received` nor `on notify.opened` ever sees it.
- **Where it runs**: in Chrome, Edge and Firefox, and Safari (on an iPhone,
  only in an app added to the Home Screen), with the browser running; on a
  phone a push also wakes the browser.

## Routes

A `server fn` is called by the program's own page. A **route** is an address
of the back end's own, for anything else to call: another service's webhook,
a link in a mail, a feed.

```mote
// docs: whole
// Another service posts here when something happens; the token in the path
// says which channel it is for, and is the only check there is.
model Hook
  token: string key
  channel: string

model Post
  channel: string
  text: string
  at: time = now
  read anyone

server fn hookFor(channel: string): string requires signedIn
  return Hook.add({token: crypto.random(16), channel})?.token

server route POST "/hooks/:token"(req)
  let hook = Hook.get(req.params.token)?
  if hook == none
    return {status: 404, text: "no such hook"}
  let body = req.json()?
  Post.add({channel: hook.channel, text: `${body.text}`})?
  return {status: 201, json: {ok: true}}

// A feed anyone may read, as plain text.
server route GET "/feed/:channel"(req)
  let posts = Post.find({channel: req.params.channel}, {order: "at desc", limit: 20})?
  return {text: posts.map(p => p.text).join("\n"), headers: {"cache-control": "max-age=60"}}

live posts = Post.find({channel: "den"}, {order: "at"}) else []

for p in posts key=p.id
  text p.text
```

```sh
curl -X POST localhost:4870/hooks/3f9c… -d '{"text": "deployed"}'
```

`server route METHOD "/path"(req)` + a block. The method is `GET`, `HEAD`,
`POST`, `PUT`, `PATCH`, `DELETE` or `OPTIONS`. Each part of the path is a
word or `:name`; a `:name` matches any one part that is not empty. A `GET`
route answers `HEAD` too ([below](#head)), and a route may say which other
origins' pages may ask it ([`cors=`](#other-origins-cors)).

**What it is given**, `req`:

| | |
|---|---|
| `req.method` `req.path` | As it arrived; the path decoded. (`"HEAD"` in a `GET` route asked with `HEAD`.) |
| `req.url` | The whole address as the caller wrote it: the origin a proxy in front says (`Forwarded`, `X-Forwarded-Proto`, `X-Forwarded-Host`), the path and the query. What Twilio and Square sign. |
| `req.params.token` | The `:name` parts of the path, decoded: text. A name the path has not is refused when compiled (`H063`). |
| `req.query("page")` | One value of the query (`?page=2`), or none. |
| `req.header("x-signature")` | One header, or none. The name's case does not count. |
| `req.text()` `req.json()` `req.bytes()` | The body as it was sent: text, JSON (not checked: it is `json`), or bytes, exactly those that arrived (nothing is decoded, trimmed or parsed). Each waits and can fail: `?` or `else`. |
| `req.form({file, files})` | A form's body (`multipart/form-data`, or `application/x-www-form-urlencoded`) as `{fields, files}`: `fields` each text field (`json`; a name sent twice is a list), `files` each file in the order sent, `{field, name, type, data}` with `data` as bytes. `file` is the most bytes one file may be (the body's cap unsaid), `files` how many there may be (100 unsaid): past either it fails as `"toobig"` (a 413); a body that is no form, or whose parts cannot be read, as `"invalid"` (a 400). |
| `req.lastEventId` | The `Last-Event-ID` header (`""` when none): the id of the last event a client that comes back had ([below](#events-out-of-a-route)). |
| `req.event(name?, data, id?)` | The answer as server-sent events from this one on ([below](#events-out-of-a-route)): a `bool`, whether the one asking is still there. |
| `req.write(piece)` `req.head({status, headers})` | The answer's body in pieces, and its head ([below](#a-body-in-pieces)). |
| `req.closed()` | Whether the one asking has gone: a `bool`, nothing sent. |

**What it returns**: a record, every part of which may be left out.

| | |
|---|---|
| `status` | 200, or 204 when there is no body. |
| `text` · `json` · `bytes` | The body: one of them. It is sent as `text/plain`, `application/json`, `application/octet-stream`. |
| `stream` | A [`net.stream`](data.md#netstream)'s answer, passed on as it arrives ([below](#a-netstream-passed-on)). |
| `file` (and `folder`) | A file of the data folder, or of a `folder`, sent as it is read, with `Range` ([below](#a-file-with-range)). |
| `headers` | A record of headers, set over the ones Mote sends (`content-type` as above, `cache-control: no-store`, `x-content-type-options: nosniff`). |

- `return {status: 302, headers: {location: "/"}}` is a redirect. Returning
  nothing is a 204.
- `fail("why")?` answers `{"e": "why"}` with status 422; a fault answers 500
  and is logged, as for a `server fn`. Every hit is a line of the
  [log](#logs), and every answer carries the hit's id in `x-mote-call`. A body that is not JSON where
  `req.json()` is asked is a 400; a body over the cap is a 413.
- **A body is 16 MB at most** (`MOTE_MAX_BODY`, in bytes, changes it; it is
  the cap of a call's arguments too, and of a form's files together). A
  route or a fn that says **`body=`** has its own ([below](#how-much-may-be-sent-body)).
- A form posted from another site's page, or by a program, is a route like
  any other:

  ```mote
  server route POST "/inbound/mail"(req) requires anyone limit 120 per minute by ip
    let form = req.form({file: 10000000, files: 10})?
    for f in form.files
      log("attached", {name: f.name, type: f.type, size: f.data.length})
    return {status: 200}
  ```
- A fn takes the request as `req: request`. It stays on the back end
  (`H093`), like a `folder`.

**Who is calling.** Nobody is assumed to be: another service has no cookie.
If the browser of someone signed in makes the request, `auth.me()` is that
person, and `Message.as(me)` asks with their rules. `server route GET
"/export"(req) requires signedIn` answers 401 to anyone else, and a route
takes a [rule](#rules) and a [limit](#limits) as a `server fn` does
(`requires member(channel)` over the `:channel` of its path).

**A route that changes something and trusts the cookie needs a check of its
own.** A page on any other site can make a visitor's browser send a request
here (a form, a link, an image), and the browser adds the visitor's cookie
when it is a top-level GET (`SameSite=Lax` keeps it off other sites' POSTs,
and off requests from inside their pages). So:

- **A `GET` route changes nothing.** A link that does something ("unsubscribe",
  "confirm") carries a token in its path that says what and for whom, and is
  good once.
- A route for another service checks **what that service sent**: a token in
  the path, or its signature of the body ([`webhook.check`](#webhooks)),
  never the cookie.
- A route for the app's own page that changes things does not need to be a
  route: a `server fn` is the same call with typed arguments. If it must be
  one, check `req.header("origin")` against the site's own address, since
  sites that share its registrable domain (`a.example.com` and
  `b.example.com`) count as the same site to `SameSite`.

**Which answers.** The back end looks at a request in this order:

1. its own: `/live`, `/rpc/…`, `/file/…`; nothing under `/server` is served;
2. the routes, in the order written: the first whose method and path match.
   A `HEAD` no route takes is the `GET` route's of that path; an `OPTIONS`
   no route takes, at a path whose routes say `cors=`, is the preflight's
   answer. A path that matches a route under another method is a 405, with
   `allow` and `cache-control: no-store`;
3. a file that ships with the page (`public/…`, the manifest, the icons);
4. the page, for any other address without an extension; in a program with
   **no page** (no markup, and no code of the page's: a back end alone),
   404 instead. Its `/` is still the built `index.html`, which shows nothing.
   An address with an extension and no file is 404 in every program.

A program with a page answers every address of the app with the page,
whether its routes are after `#` or are paths: the page's own `route "*"`
(or its view of `route.path`) says what is there, and an address no route of
the page names is answered 200 with it, as a host that only serves files
answers its `404.html`.

A route cannot be put where it would hide one of the others, and is refused
when compiled (`H120`): one under `/rpc`, `/live`, `/file` or `/server`;
`GET "/"`; a `GET` that a shipped file's address or one of the page's own
`route`s also matches (`GET "/:name"` would stand in front of `/sw.js`: give
it a first part of its own, `"/api/:name"`); two routes for one method and
the same paths.

**What a `:name` holds is whatever was sent**, decoded: `..`, a `/` (sent as
`%2f`), anything. Dots written in the address itself (`/a/../b`) are
resolved before any route is looked for, so a route's own words cannot be
climbed out of; a parameter can hold them. Used as a file's name it cannot
leave the data folder or a `folder` (`fs` refuses a path with `..` in it, or
one that starts with `/`); used in SQL it is a parameter. Check it anyway.

Source: `compiler-fl/routes.fl`, `runtime/server/serve.mote` (part `RTE`).

### How much may be sent: body=

`body=` after a route's path (or a `server fn`'s `requires` and `limit`)
is the most bytes it may be sent, in place of `MOTE_MAX_BODY`:

```mote
// docs: whole
model Block
  path: string key
  data: bytes

server route PUT "/blocks/:path"(req) requires anyone limit 600 per minute by ip body=4096
  let data = req.bytes()?
  Block.put({path: req.params.path, data})?
  return {status: 201}

server fn note(words: string): number requires anyone body=2000
  return words.length

text "Blocks"
```

- **A route** is answered 413 (`{"e": "what was sent is more than 4096
  bytes"}`) before it runs when the request says a longer `content-length`;
  one sent in pieces with no length said is read no further than the cap,
  and `req.bytes()`, `req.text()`, `req.json()` or `req.form()` fails with
  413 there (as a route's own failure would, so the route says nothing
  more). A route that never reads its body, sent a longer one with its
  length said, is refused all the same.
- **A `server fn`**: its arguments, as sent, at most that many bytes (413,
  kind `"toobig"` in the page), asked where `MOTE_MAX_BODY` is
  ([what stands at a call's door](#a-call-is-answered-once): step 5).
- It may be more than `MOTE_MAX_BODY` (an upload route, where every other
  is kept small) or less. Bun's own cap is raised to let the largest through.
- A whole number of bytes, written out, from 1 to 2147483647; only on a
  route that takes a body (not `GET`, `HEAD`, `OPTIONS`) or a `server fn`
  (`H480`). A program that says none is built as it was.

Run: `tests/all.sh real_back_edges`.

### HEAD

**A `GET` route answers `HEAD`**: the route runs as it is, and its status
and headers are sent with no body. A client that asks whether something is
there, or how large it is, needs no route of its own.

```mote
// docs: whole
model Block
  path: string key
  data: bytes

server route GET "/blocks/:path"(req) requires anyone
  let block = Block.get(req.params.path)?
  if block == none
    return {status: 404, text: "not found"}
  return {bytes: block.data}

text "Blocks"
```

```sh
curl -I localhost:4870/blocks/abc     # HEAD: 200, content-length: 4096, no body; or 404
```

- The headers are the `GET`'s: its `content-type`, its `content-length`
  (the body's, which is not sent), what the route set, and
  `cache-control: no-store` unless the route said another. A refusal (401,
  403, 422, 429) and a fault (500) are the same statuses, without their
  words.
- `req.method` is `"HEAD"` in the route, for one that would rather not make
  a body nobody reads: `if req.method == "HEAD" return {status: 200}`.
- An answer that goes as it is made
  ([below](#answers-that-go-as-they-are-made)) sends its head and stops:
  `req.event` and `req.write` give `false` from the first (the one asking
  wants nothing more), a `net.stream` passed on is let go of, a file is not
  sent. An answer made of events, of pieces or of a stream passed on says no
  `content-length`, as its `GET` says none (RFC 9110: a `HEAD`'s length is
  the `GET`'s, or none).
- A 204 says no `content-length`, to a `GET` or a `HEAD` (RFC 9110 forbids
  one). Under Bun 1.2 it says `content-length: 0`, which Bun adds itself.
- **`server route HEAD "/path"(req)`** is asked first, where one is written:
  for a `HEAD` that must not do what the `GET` does. What it returns as a
  body is not sent. `HEAD "/"` and a `HEAD` at a file's or a page's address
  are refused as a `GET` there is (`H120`).
- A path with routes but no `GET` answers `HEAD` with 405.

**What is not a route answers `HEAD` as it answers `GET`, with no body**:
the page (`/` and every address of the app: 200, its `etag`, `no-cache`),
and a file that ships with it (its type, its length, `no-cache`, or
`immutable` under a hashed name). `mote serve` and `mote dev` answer a
`HEAD` for a page or a file the same way.

**Who may keep an answer.** `cache-control` is what says, and a `HEAD`'s is
its `GET`'s:

| | |
|---|---|
| A route | `no-store` unless the route sets another: neither a browser, nor a proxy or a CDN in front, may keep the answer, a `HEAD`'s or a `GET`'s, a 200 or a 404. A client that probes with `HEAD` and a random query (`?n=…`) is answered afresh each time; the query is not needed for that, and does no harm. |
| The service worker | Never keeps or answers a `HEAD`, or any request that is not a `GET`: they go to the network. Of `GET`s it answers only what the build listed (the page and its files), so a route's answer is never its. |
| Bun | Keeps nothing: every request reaches the route. |
| A proxy or a CDN in front | Is to obey `cache-control`. One set to keep everything whatever the headers say would keep a 404 for something that has since been made: do not set it so for a route's paths. |

Run: `tests/all.sh real_routes_head`.

### Other origins: cors=

A page of another origin (`https://app.example` calling
`https://api.example`) is stopped by its browser unless the answer says it
may ask. `cors=` on a route says so:

```mote
// docs: whole
model Block
  path: string key
  data: bytes

server route GET "/v1/:path"(req) requires anyone cors="*"
  let block = Block.get(req.params.path)?
  return block == none ? {status: 404} : {bytes: block.data}

server route PUT "/v1/:path"(req) requires anyone limit 60 per minute by ip cors={origins: setting.list("APP_ORIGINS"), headers: ["content-type", "x-proof"], maxAge: 86400}
  Block.add({path: req.params.path, data: req.bytes()?})?
  return {status: 201}

text "A store"
```

`cors=` comes last on the route's line, after `requires` and `limit`.

| | |
|---|---|
| `cors="*"` | A page of any origin may ask. |
| `cors="https://app.example"` | A page of that origin: scheme, host and port, with no path. |
| `cors=["https://a.example", "https://b.example"]` | Any of them. |
| `cors=setting.list("APP_ORIGINS")` | The origins a setting lists, with commas between ([as a rule reads one](#a-rule-that-reads-a-setting)): read once, as the back end starts, and written into `.env.example`. |
| `cors={origins: …, headers: […], expose: […], maxAge: 600, credentials: true}` | `origins` as above, and any of: `headers`, the request headers such a page may send (unsaid: whatever its preflight asks for); `expose`, the answer's headers its script may read beyond the few a browser always shows; `maxAge`, how many seconds a browser may keep the preflight's answer (600 unsaid, 86400 at most); `credentials`, below. |

**What it does.**

- **Every answer of the route** to a request whose `Origin` may ask carries
  `access-control-allow-origin` (that origin, or `*`), `vary: Origin` where
  the answer depends on it, and `access-control-expose-headers` if `expose`
  is said. A refusal (401, 403, 422, 429), a fault and a `HEAD`'s answer
  carry them too, so the page's script can read why.
- **A request from an origin that may not ask is answered all the same**,
  without the header: the browser then keeps the answer from that page's
  script. CORS is a rule browsers keep, and no gate: a program that is not
  a browser never asks. What stands at the route's door is its `requires`,
  its `limit`, and what the route itself checks.
- **The preflight is written for it.** Before a request that is not a plain
  `GET`, `HEAD` or form `POST`, a browser asks `OPTIONS` at the path. Where
  no `server route OPTIONS` of the program's own takes it, a path with a
  route that says `cors=` answers 204: for an origin that may ask the
  method it names, `access-control-allow-origin`,
  `access-control-allow-methods` (the methods of the path's routes that say
  `cors=`, and `HEAD` beside `GET`), `access-control-allow-headers` (the
  `headers` said, or those the preflight asks for) and
  `access-control-max-age`; for any other origin, none of them. A preflight
  for a method whose route says no `cors=` is the 405 it always was. A
  preflight never reaches the route, and is not counted by its `limit`.
- **The session's cookie is not heard from another origin.** At a route
  that says `cors=`, a request with another origin's `Origin` is nobody's,
  whatever cookie it carries: `auth.me()` is none and `requires signedIn`
  is a 401. `credentials: true` is the one way a page of another origin
  asks as the person signed in here: only for the origins named (`*` with
  it is refused, `H356`), with `access-control-allow-credentials: true`,
  and only if the browser sends the cookie at all (browsers do to a host of
  the same site, `app.example.com` to `id.example.com`; not across sites,
  where `SameSite=Lax` keeps it back). A bearer token, where the route's
  `requires` takes one, is said on purpose and is heard.
- Origins are compared whole and exactly, without regard to case: the
  scheme, the host and the port. `null` (what a page from a file or a
  sandboxed frame says) is never one.
- What is wrong with a `cors=` is said when compiled (`H356`): an origin
  with a path or no scheme, a part it has not, `*` with `credentials`, one
  on an `OPTIONS` route.
- **A call of a `server fn` is not a route**: `/rpc/…` and the open line
  are taken from the app's own pages only, whatever any route says
  (`MOTE_ORIGINS` lists other origins of the same app:
  [the open line, origins and frames](#the-open-line-origins-and-frames)).

Source: `compiler-fl/routes.fl` (`cors_plan`), `runtime/server/serve.mote`
(part `RTE`: `routeCors`). Run: `tests/all.sh real_routes_head`; and
`tests/all.sh real_store`, a store of blocks that other origins read and
write (`tests/store/app.mote`: a block made once, two `PUT`s at once of
which one is told 409, deleted by a token, proof of work).

### Answers that go as they are made

A route can answer before it is done: with server-sent events, with a body
written piece by piece, with another service's answer passed on as it
arrives, or with a file read as it is sent. For clients that are not the
program's own pages (a Mote page is told things by [`emitTo`](#events), over
the line it already has).

#### Events out of a route

[Server-sent
events](https://html.spec.whatwg.org/multipage/server-sent-events.html) are
for another service, a script, `curl -N`, a browser's `EventSource`, a
model's answer streamed to an app written in something else.

```mote
// docs: whole
server route POST "/api/words"(req) requires anyone limit 30 per minute by ip
  let b = req.json()?
  let words = `${b.text ?? ""}`.split(" ")
  for word in words
    if !req.event("delta", word)
      return
    time.sleep(50)
  req.event("done", {words: words.length})

text "A stream for whoever asks"
```

```sh
curl -N -X POST localhost:4870/api/words -d '{"text": "one two three"}'
# event: delta
# data: one
# …
# event: done
# data: {"words":3}
```

- **`req.event("delta", data)`**, or `req.event(data)` for an event of no
  name, or `req.event("delta", data, id)` with an id: the first one begins
  the answer (status 200, `content-type: text/event-stream`, its headers sent
  at once), each one after sends one more. `data` is sent as it is when it is
  a text, as JSON otherwise; each of its lines is a `data:` line.
- **Each gives whether the one asking is still there**: `false` once they
  have gone. Stop there; what is sent after is dropped. **`req.closed()`**
  says the same without sending anything: for a route that waits between
  events.
- **The route's body returning ends it.** What it returns then is not sent.
- **A failure after the first event** can no longer be a status: it is the
  stream's last event, `error`, with `{"e": "…"}` (a `fail`'s words; a
  fault's are kept back, as for any route, and it is logged).
- A comment line (`: still here`) every 8 seconds keeps the line open
  through proxies and idle limits; `EventSource` and SSE readers skip it.
- Its `limit` and `requires` are asked before the first event, as for any
  route. Until the first event the route can still answer as any other
  (`return {status: 404, …}`).

**Picking up where a client left off.** An event sent with an id is one a
client can come back after: `EventSource` does by itself when the line
drops, with the last id it had as the `Last-Event-ID` header, and the route
reads it as `req.lastEventId` (`""` the first time):

```mote
// docs: whole
model Note
  text: string
  at: time = now
  index at

server route GET "/api/notes"(req) requires anyone
  let sent = Number(req.lastEventId) || 0
  while !req.closed()
    for n in Note.find({at: after(sent)}, {order: "at", limit: 100})?
      req.event("note", {text: n.text}, `${n.at}`)
      sent = n.at
    time.sleep(1000)

text "Notes, as they are written"
```

#### A body in pieces

`req.write(piece)` sends a piece of the body (a text, or bytes) at once:
lines of JSON as they are made, a long export without holding it all.
`req.head({status, headers})`, before the first, says the answer's status
and headers; unsaid, it is 200 and the first piece's type (`text/plain` for
a text, `application/octet-stream` for bytes).

```mote
// docs: whole
model Order
  total: number
  at: time = now

server route GET "/api/orders.ndjson"(req) requires signedIn
  req.head({headers: {"content-type": "application/x-ndjson"}})
  let last = 0
  while true
    let page = Order.find({at: after(last)}, {order: "at", limit: 500})?
    if page.length == 0 || !req.write(page.map(o => JSON.stringify({total: o.total, at: o.at}) + "\n").join(""))
      return
    last = page[page.length - 1].at

text "Orders, as lines of JSON"
```

- Each `write` gives whether the one asking is still there; the body ends
  when the route returns.
- **A failure after the first piece ends the body where it was**, and is
  logged: the reader cannot tell it from the end. Where that matters, end the
  format with something of its own (a last line, a count), or send events.
- A route sends events or pieces, not both (the second kind is a fault).

#### A net.stream passed on

`return {stream: s}`, `s` a [`net.stream`](data.md#netstream)'s answer: what
is left of its body is sent on as it arrives, under its status (or the one
the route says) and the headers that say what it is (`content-type`,
`content-disposition`, `content-language`, `etag`, `last-modified`; not its
length or encoding, since the body has been undone and goes in pieces). A
route that holds a key the client may not see stands in front of a service:

```mote
// docs: whole
server route POST "/api/speak"(req) requires signedIn limit 20 per minute
  let b = req.json()?
  let s = net.stream("POST", "https://api.example.com/v1/speech", {auth: {bearer: secret("SPEECH_KEY")}, body: {text: `${b.text ?? ""}`}, timeout: 30000})?
  if !s.ok
    return {status: 502, json: {error: `the speech service said ${s.status}`}}
  return {stream: s, headers: {"cache-control": "no-store"}}

text "Speech, passed on"
```

What was read of it already with `chunk()` or `event()` and not given is
sent first. When the client goes, the stream is let go of.

#### A file with Range

`return {file: "videos/intro.mp4"}` sends a file of the data folder as it is
read; `{file: name, folder: shared}` one of a [`folder`](#folders). Either
path stays inside its folder (one that leaves is a 403; no such file, a
404). The answer has the file's type by its name, `accept-ranges: bytes`, an
`etag` and `last-modified`, and:

| The request | The answer |
|---|---|
| no `range` | 200, the whole file |
| `range: bytes=0-999`, `bytes=1000-`, `bytes=-500` | 206, that part, with `content-range: bytes 0-999/<size>` |
| a range that begins past the end, or `bytes=-0` | 416, `content-range: bytes */<size>` |
| several ranges, another unit, or a range that ends before it begins | 200, the whole file |
| `if-none-match` its etag | 304 |
| `if-range` that is not its etag or date | 200, the whole file (it has changed) |

So a `<video>` or `<audio>` can seek in it, and a download that broke off
goes on where it was.

```mote
// docs: whole
server route GET "/media/:name"(req) requires signedIn
  return {file: `media/${req.params.name}`, headers: {"cache-control": "private, max-age=3600"}}

text "Media"
```

Source: `runtime/server/serve.mote` (part `RTE`: `routeEvents`, `routeAnswer`,
`routeFile`) and `runtime/shared/net.mote` (`pass`). Run: `tests/all.sh
real_routes_stream`.

### Webhooks

A service that posts to a route signs what it posts. `webhook.check`
works the signature out again and compares; `webhook.once` does an event's
work once, however often the service sends it.

```mote
// docs: whole
model Order
  id: string key
  paid: number = 0

job fn fulfil(order: string, amount: number) retries=5
  Order.set(order, {paid: amount})?

server route POST "/stripe/webhook"(req) requires anyone limit 600 per minute by ip
  let event = webhook.check(req, "stripe", secret("STRIPE_WEBHOOK_SECRET"))?
  webhook.once(`${event.id}`)
    if event.type == "checkout.session.completed"
      fulfil(`${event.data.object.client_reference_id}`, Number(event.data.object.amount_total))
  return {status: 200, json: {received: true}}

text "A shop"
```

**`webhook.check(req, scheme, secret, options)`** is the body, read
(`json`: JSON as a value, a form's fields as a record, other text as text),
once the request is shown to be the service's:

- the signature is worked out over **the bytes as they were sent**
  (`req.bytes()`), never over a body read as JSON and written out again;
- it is compared in constant time with each signature the request carries
  (several are sent while a secret is being rolled: one is enough);
- where the scheme signs a moment, it must be within `tolerance` seconds of
  now (300 unsaid, by the back end's clock, which a test sets): a
  request caught and sent again later is refused.

Anything else fails as kind **"refused"**: in a route, `?` answers it 400
with the sentence, and the log has a line (`a webhook was refused`, the
scheme and why). The sentence says what was wrong ("no signature in the
stripe-signature header is this body's under the signing secret", "the
signature is more than 300 seconds from now: a replay is refused"), never
the secret or the signature expected. An empty secret is refused the same
way: nothing can be believed.

`req` is the route's request, or a record `{body, headers, url}` (a test; a
webhook read from a queue). The options: `tolerance` (seconds), `url` (the
address the service posted to, where it signs it: unsaid, `req.url`),
`header` and `prefix` (for `"hex"`, `"base64"` and `"token"`), `hmac`
(`"sha1"`, `"sha256"`, `"sha384"`, `"sha512"` for `"hex"` and `"base64"`).

| Scheme | What is signed, and where | Services |
|---|---|---|
| `"stripe"` `"workos"` `"mux"` `"persona"` `"calendly"` | `t=<seconds>,v1=<hex>`: HMAC-SHA256 of `<t>.<body>` (`Stripe-Signature`, `WorkOS-Signature`, `Mux-Signature`, `Persona-Signature`, `Calendly-Webhook-Signature`; a `t` in milliseconds is read as such) | Stripe, WorkOS, Mux, Persona, Calendly |
| `"standard"` (or `"svix"` `"resend"` `"clerk"` `"polar"` `"loops"` `"supabase"` `"openai"` `"replicate"`) | [Standard Webhooks](https://www.standardwebhooks.com): `webhook-id`, `webhook-timestamp`, `webhook-signature` (or `svix-…`), `v1,<base64>` of HMAC-SHA256 of `<id>.<ts>.<body>` under the base64 of a `whsec_…` secret; with a `whpk_…` public key, `v1a,<base64>` Ed25519 | Resend, Clerk, Polar, Loops, Supabase, OpenAI, Replicate, any Svix sender |
| `"github"` `"notion"` | `sha256=<hex>` of HMAC-SHA256 of the body (`X-Hub-Signature-256`, `X-Notion-Signature`) | GitHub, Notion |
| `"lemonsqueezy"` `"razorpay"` `"linear"` `"calcom"` | hex HMAC-SHA256 of the body (`X-Signature`, `X-Razorpay-Signature`, `Linear-Signature`, `X-Cal-Signature-256`) | Lemon Squeezy, Razorpay, Linear, Cal.com |
| `"hex"` | the same, in the `header` given (and `prefix`, `hmac`) | others |
| `"shopify"` `"docusign"` | base64 HMAC-SHA256 of the body (`X-Shopify-Hmac-Sha256`, `X-DocuSign-Signature-1`) | Shopify, DocuSign |
| `"square"` | base64 HMAC-SHA256 of the address and the body (`X-Square-Hmacsha256-Signature`) | Square |
| `"base64"` | base64 HMAC of the body, in the `header` given | others |
| `"slack"` `"zoom"` | `v0=<hex>` of HMAC-SHA256 of `v0:<ts>:<body>` (`X-Slack-Signature` and `X-Slack-Request-Timestamp`; `X-Zm-Signature` and `X-Zm-Request-Timestamp`) | Slack, Zoom |
| `"twilio"` | base64 HMAC-SHA1, under the auth token, of the address and each form field's name and value, sorted (`X-Twilio-Signature`); a JSON body by its SHA-256 in the address's `bodySHA256`. The address is taken with and without its port, as Twilio's libraries do | Twilio |
| `"paddle"` | `ts=<s>;h1=<hex>`: HMAC-SHA256 of `<ts>:<body>` (`Paddle-Signature`) | Paddle Billing |
| `"telegram"` `"gitlab"` `"token"` | the header is the secret itself (`X-Telegram-Bot-Api-Secret-Token`, `X-Gitlab-Token`, or the `header` given), compared in constant time | Telegram, GitLab |
| `"discord"` | Ed25519 over `<timestamp><body>` (`X-Signature-Ed25519`, `X-Signature-Timestamp`); the secret is the application's public key, in hex | Discord |
| `"sendgrid"` | ECDSA P-256 over `<timestamp><body>`, the signature base64 DER (`X-Twilio-Email-Event-Webhook-Signature`, `X-Twilio-Email-Event-Webhook-Timestamp`); the secret is the verification key SendGrid shows (base64), or PEM | SendGrid's Event Webhook |
| `"sns"` | The message's own fields, as SNS lists them, signed with SHA-1 (SignatureVersion 1, by `RS1`) or SHA-256 (2) under the key of the certificate it names; that address must be an `sns.<region>.amazonaws.com` one, and the message within an hour. No secret (`""`): the certificate is given as `{cert}`, fetched by the caller from that address ([aws](aws.md)'s `awsSnsCheck` fetches and keeps it) | Amazon SNS |
| `"paypal"` | `<paypal-transmission-id>\|<paypal-transmission-time>\|<webhook id>\|<CRC-32 of the body>`, SHA256withRSA (`PayPal-Transmission-Sig`); the secret is the webhook's id, `{cert}` the certificate at `PayPal-Cert-Url`, fetched by the caller from PayPal's own hosts ([paypal](paypal.md) does), which must be good now and made out to `messageverificationcerts.…` | PayPal |
| `"plaid"` | Not here: it fails with how. Plaid's is a JWT whose key is asked of Plaid by its id (`/webhook_verification_key/get`): `crypto.jwt.read`, then `crypto.jwt.verify` with that key, then the body's SHA-256 against `request_body_sha256` | |

**A scheme of your own** is a record, for a service not in the table:

```mote
let body = webhook.check(req, {hmac: "sha512", over: ["timestamp", ".", "body"], encoding: "base64", header: "x-acme-signature", prefix: "s=", timestamp: "x-acme-time"}, secret("ACME_SECRET"))?
```

`over` is what is signed, end to end: `"body"` (the bytes), `"timestamp"`
(the `timestamp` header's value, which is then held to the tolerance),
`"id"` (the `id` header's), `"url"`, `"header:<name>"`, or any other text as
it is. `encoding` is `"hex"` (unsaid) or `"base64"`; `key` says how the
secret is written: `"text"` (unsaid), `"base64"` (a `whsec_` in front is
taken off) or `"hex"`. A field it has not, or a value it does not take, is
refused when compiled (`H317`), as is a scheme's name that is not in the
table (`H316`, with the nearest).

**`webhook.once(id)` + a block** runs the block the first time `id` is
seen. The id is written down (`mote_webhooks`, in the models' database) in
the same turn as what the block writes, as an [`atomic`](models.md#atomic)
block's: if the block fails, neither is kept, and the service's next
attempt does the work. A redelivery, or the same event sent twice at once,
finds the id and skips the block; the route goes on and answers 200, which
is what tells the service to stop. Ids are kept thirty days
(`MOTE_WEBHOOK_KEEP`: `90m`, `24h`, `30d`), longer than any service sends
again for. Two services' ids may meet: put the service's name in front
(`` `stripe:${event.id}` ``).

- **Answer at once.** A service waits a few seconds, then counts the
  delivery as failed and sends it again. Inside the block nothing waits but
  the data (a `net.send` there is warned of, as in `atomic`): write the
  event, queue a [`job fn`](#later-job-fn) for the rest. The job is queued
  in the block's turn, so it runs only if the id was kept.
- `let fresh = webhook.once(id)?` without a block is whether the id is new
  (and it is now kept): for work that is its own record of being done.

What `webhook.check` gives is `json`: hold it to a shape with
[`check(body, StripeEvent)?`](data.md#check) where its fields matter.

Tested: each service's own published example (Standard Webhooks', Slack's,
GitHub's, Twilio's) and the refusals in `tests/webhook/app.mote`, and the
routes over HTTP with bodies that are not UTF-8 (`tests/all.sh
real_webhook`). Source: `runtime/server/webhook.mote` (parts `WHK`, `WHO`),
`compiler-fl/ty_outside.fl`.

## DNS records

`net.lookup(host, kind, {timeout, servers})` is a name's records of one
kind, asked of the machine's resolvers (or the `servers` given: `"1.1.1.1"`,
`"10.0.0.2:5353"`), each kind typed:

| Kind | Each record |
|---|---|
| `"A"` `"AAAA"` `"CNAME"` `"NS"` `"PTR"` | a text: an address, or a name |
| `"TXT"` | a text: the record's strings joined, as SPF, DKIM and a verification token are read |
| `"MX"` | `{exchange, priority}` |
| `"SRV"` | `{name, port, priority, weight}` |
| `"CAA"` | `{critical, tag, value}`: `tag` is `issue`, `issuewild`, `iodef`, … |

- A name that has no record of that kind is `[]`, and so is a name that does
  not exist (Bun's resolver says the two the same way).
- No answer within `timeout` (5000 ms unsaid; each server is asked twice), or
  a resolver that refuses, fails as **"offline"**: try again later, and do
  not take it for "the record is not there".
- A kind there is not is refused when compiled (`H319`, `"mx"` → `"MX"`).
- `net.lookup(host)` alone is still the name's addresses (`string[]`), as the
  machine's own lookup gives them.
- In a test nothing is asked of a resolver: `given dns "example.com TXT"
  answers {records: [...]}` ([testing.md](testing.md#tests-in-the-program)),
  `sent(dns)`.

**A customer's own domain, verified.** The customer points their domain at
the app (a CNAME) and proves it is theirs (a TXT record with a token the
app gave them); a job looks until both are there.

```mote
// docs: whole
model Domain
  name: string key
  token: string
  owner: string
  verified: bool = false
  why: string = ""
  read if owner == me

fn domainTarget(): string = "custom.myapp.example"

// What is wrong with a domain's records, or "" when they are right.
fn domainWrong(name: string, token: string): string
  let points = net.lookup(name, "CNAME", {timeout: 3000})?
  if !points.includes(domainTarget())
    return `${name} is to be a CNAME of ${domainTarget()}`
  let said = net.lookup(`_myapp.${name}`, "TXT", {timeout: 3000})?
  if !said.includes(`myapp-verify=${token}`)
    return `_myapp.${name} is to have a TXT record myapp-verify=${token}`
  return ""

server fn domainAdd(name: string): Domain requires signedIn
  let d = Domain.add({name: name.toLowerCase(), token: crypto.random(16), owner: auth.me()?.id ?? ""})?
  domainLook(d.name, 0)
  return d

// Looked at again and again (a minute, then longer), for a day; "offline" is tried again too.
job fn domainLook(name: string, turn: number) retries=3
  let d = Domain.get(name)?
  if d == none || d.verified return
  let wrong = domainWrong(d.name, d.token)?
  Domain.set(d.name, {verified: wrong == "", why: wrong})?
  if wrong != "" && turn < 40
    domainLook.in(Math.min(3600000, 60000 * Math.pow(2, Math.min(turn, 6))), name, turn + 1)

live mine = Domain.find({}) else []

for d in mine key=d.name
  row gap=8
    text d.name
    text (d.verified ? "verified" : d.why) color=dim
```

Tested in `tests/dns/app.mote`: `mote test` with `given dns`, then against
a stand-in DNS server that answers each kind, says a name does not exist,
and does not answer at all (`tests/all.sh real_dns`, `tests/dns_standin.mjs`).
Under Bun (1.2.20 and 1.4.5 alike) a TXT record of several strings (a long DKIM
key) comes back as several records, one a string: join them yourself where it matters.
Source: `runtime/server/net.mote` (part `NRC`).

## Sending mail

Mote sends no mail itself. A mail service does (Postmark, Resend, Mailgun,
SES, a relay of your own), and every one of them takes a message as an HTTP
request: so mail is `net.send` from a `server fn`.

```mote
// docs: whole
model Invite
  code: string key
  email: string
  from: id = me
  until: time
  read if from == me

// One place that knows the mail service. What it is given is the service's
// own JSON; its address and its key are the back end's surroundings, never
// the page's.
fn mail(to: string, subject: string, text: string): string
  let r = net.send("POST", `${env("MAIL_URL")}/messages`, {headers: {authorization: `Bearer ${env("MAIL_KEY")}`}, body: {from: env("MAIL_FROM"), to, subject, text}, timeout: 10000}) else none
  if r?.ok != true
    fail(`the mail was not sent (${r?.status ?? "the mail service did not answer"})`)?
  return `${r?.json.id}`

server fn invite(email: string): string requires signedIn
  let me = auth.me()?
  if !email.includes("@")
    fail("that is not an address")?
  let code = crypto.random(16)
  Invite.add({code, email, until: now() + 7 * 24 * 3600000})?
  mail(email, "You are invited", `${me?.email ?? "Someone"} invites you: ${env("SITE")}/#/join/${code}`)?
  return "sent"

state email = ""
state said = ""

action send
  said = invite(email)?
  email = ""

column gap=8 padding=16 max-width=320
  input value=email type=email placeholder="Their address" submit=send
  button "Invite" press=send disabled=pending(send)
  text (failure(send) ?? said)
```

```sh
MAIL_URL=https://api.mail.example MAIL_KEY=… MAIL_FROM=team@example.com SITE=https://example.com \
  bun dist/server/main.js
```

- **The body is the service's to say.** `body:` a record is sent as JSON
  (`content-type: application/json`); each service names its fields its own
  way (`{From, To, Subject, TextBody}` for one, `{from, to, subject, text}`
  for another), and some take a form (`body:` text, with its own
  `content-type` header). Read its page for the request; this fn is the only
  place that changes.
- **Any status is an answer** ([data.md](data.md#netsend)): `r.ok` says
  whether the service took the message, `r.status` and `r.json` why not. A
  service that cannot be reached, or does not answer within `timeout`, is a
  failure of the call: `else none` settles it, so the person is told
  something of the program's own and not `invite could not be done`.
- **Waiting or not.** `mail(…)?` waits for the service, and the page is told
  if it refused. `detach mail(…)` answers at once and sends after
  ([work of its own](#work-of-its-own)): right when the answer must not say
  whether there was anyone to write to (a reset link,
  [above](#passwords-from-the-programs-own-code)). A failure is then only in
  the log. Mail that must not be lost is a [`job fn`](#later-job-fn):
  queued in the same turn as the write, kept across restarts, and tried
  again (`retries=`) until the service takes it.
- **An address a page gave is text in a JSON body**: it cannot add a header
  or a second recipient there, as it could in a raw message. Check it is one
  address anyway, and that the person may write to it: a fn that mails any
  address any text for anyone who calls it is a way to send spam in your
  name. `requires signedIn`, your own words in the body, and a
  [`limit`](#limits) on how many each person may send
  (`limit 20 per day`: by who is signed in).
- **The key is `env`**, which a page does not have (`H092`); in a real
  program make it [`secret("MAIL_KEY")`](#secrets), so that it is kept out of
  the log and the back end does not start without it. `mail` is used
  only by `server fn`s, so it is not in the page at all (`mote build` lists
  it under "only on the back end").
- **Mail coming in** (a reply, a bounce the service reports) is a
  [route](#routes) the service calls: `server route POST "/mail/in/:token"`.

Recorded in `tests/backend3` (`invite`), against a stand-in for the service:
what it is sent, a refusal, the service down.

## Other programs

```mote
server fn status(): string
  let repo = fs.folder(env("REPO"))?
  let r = proc.run(["git", "status", "--short"], {cwd: repo.path, timeout: 10000})?
  if r.code != 0 fail(r.err)?
  return r.out
```

`proc.run(command, options?)` runs a program to its end and gives
`{code, out, err, cut}`: its exit code, what it printed (text), what it
printed as errors, and whether either was cut short.

- **The command is a list**: the program, then each argument as it is to
  arrive. Nothing splits it, nothing expands it, no shell reads it. A line of
  text is refused (`H064`). For a shell's line, say so, and it shows in the
  source: `proc.run(["sh", "-c", line])`.
- **A code that is not 0 is an answer**, not a failure: read `r.code`. The
  call fails only when the program cannot be started, or runs out of time.
  A program a signal ended has the code a shell gives it (128 and the
  signal's number: 143 for one that was stopped).
- Options, all optional:

  | | |
  |---|---|
  | `cwd` | The folder it runs in. Default: where the back end was started. |
  | `env` | A record of settings added to the back end's own surroundings. |
  | `input` | Text, or bytes, for it to read (its standard input). Default: nothing to read. |
  | `timeout` | Milliseconds. Past that it is stopped, and the call fails. |
  | `max` | How many characters of `out`, and of `err`, are kept. Default 10 MB. More than that sets `cut`. |
  | `bytes` | `true`: what it prints is kept as bytes, in `r.bytes` (up to `max` of them), and `out` is empty: a picture a converter writes to its standard output. |

**Every program a back end may run is in its access report**:
`mote check --access` has a part `PROGRAMS IT MAY RUN` (`programs` in
`--json`), each with what runs it: the command's first word where it is
written out (`"git"`), and `(a program chosen as it runs)` where it is not,
which is the one to read.

`proc.start(command, options?)` starts one and comes back at once with a
`child`, for a program whose lines are wanted as it prints them:

```mote
server fn test(): number
  let run = proc.start(["bun", "test"], {cwd: env("REPO"), timeout: 600000})?
  while true
    let line = run.line()
    if line == none
      break
    emit("line", line)
  let done = run.done()?
  return done.code
```

| | |
|---|---|
| `run.line()` | The next line it printed, of either kind, without its line end. It waits for one; `none` when the program has ended and every line has been given. |
| `run.done()` | Waits for its end: the same `{code, out, err, cut}`. Fails if it ran out of time. |
| `run.stop()` | Stops it, and what it started. Then `done()` gives its code (143). |
| `run.pid` | Its number on the machine. |

Lines not yet asked for wait, up to `max` characters of them. A fn takes one
as `run: child`; a `server fn` cannot take or return one (`H093`): a handle
stays on the back end, and so do a `folder` and a `stream`.

A program is started as the head of a group of its own, so stopping it
(`stop()`, `timeout`) stops what it started too. **When the back end is
stopped** (SIGTERM, SIGINT, or its own end) every program it started and has
not seen end is stopped with it. One killed outright (SIGKILL) cannot do
that.

Source: `runtime/server/proc.mote` (on `Bun.spawn`).

## Connections of its own

Below HTTP: a connection the back end opens to another machine and talks its protocol on,
byte by byte (a database, a cache, a broker, a mail server). What the
[postgres](postgres.md) and [redis](redis.md) extensions are written on.

```mote
// docs: whole
// A line-based protocol of a made-up service: a greeting, a command, an answer of a length.
server fn price(sku: string): number
  let c = tcp.open(env("QUOTES_HOST"), 7070, {tls: true, timeout: 5000})?
  let hello = c.line()?
  if hello == none || !hello.startsWith("QUOTES") fail("that is not the quote service")?
  c.write(`PRICE ${sku}\r\n`)?
  let size = c.read(4)?.read(0, "u32be")
  let body = c.read(size)?.text()
  c.close()
  return Number(body)

action ask
  log(price("oak-3")?)
button "Ask" press=ask
```

`tcp.open(host, port, options?)` connects and gives a `socket` once it may be used (for
TLS: once the handshake is done and the certificate checked). It waits and can fail.

| Option | |
|---|---|
| `tls` | `true`: TLS from the first byte. |
| `servername` | The name the certificate must be for, and the one sent (SNI). Unsaid: `host`. Give it when `host` is an address. |
| `ca` | The authority that signs the server's certificate (PEM text, or a list of them), where this machine's own do not (a database's own authority: RDS, a self-signed one). |
| `pin` | The certificate's SHA-256 fingerprint (as `openssl x509 -noout -fingerprint -sha256` writes it, colons or none): that certificate and no other, whoever signed it. The name is still checked. |
| `cert`, `key` | A certificate of the back end's own (PEM) and its private key, for a server that asks who the client is. Keep the key in a [`secret`](#secrets). |
| `verify` | `false`: nothing about the certificate is checked (encrypted, and with anyone). Only for what a protocol calls that (Postgres's `sslmode=require`). |
| `timeout` | Milliseconds for connecting, and for each wait after unless the wait says its own. Unsaid: `MOTE_NET_TIMEOUT`, 30 seconds; `0`: no limit. |
| `max` | How many bytes may wait unread (16 MB unsaid); past it the connection is closed and the read fails (`toobig`). |
| `proxy` | Through an HTTP proxy's `CONNECT` (`"http://user:password@proxy:3128"`), or `true` for `HTTPS_PROXY`'s (none where `NO_PROXY` names the host). TLS, when asked, is inside the tunnel, with the host's own name. |
| `pool` | The pool whose room `tcp.take` held for this one ([below](#pools)). |

**What a socket does.** Every read waits for what it asks, at most its own limit (`ms`) or
the socket's:

| | |
|---|---|
| `c.read(n, ms?)` | Exactly `n` bytes. Fails (`closed`) when the other side ends first. |
| `c.readUntil(end, ms?, max?)` | The bytes before `end` (a text or bytes); `end` is taken too and not given. |
| `c.line(ms?, max?)` | The text before the next line end (`\n`, or `\r\n`); `none` when the other side has ended and all is read (the last line without its end is given first). |
| `c.readSome(ms?, max?)` | What has come (at least a byte, at most `max`); `none` at the end. |
| `c.write(data)` | Text (UTF-8) or bytes, sent; it waits while the other side is slow to take them. |
| `c.startTls({servername, ca, pin, cert, key, verify}?)` | TLS on a connection that is open (STARTTLS, Postgres's SSLRequest), checked as `tcp.open` checks it; what was not yet read is let go. |
| `c.end()` | Half-closed: nothing more is sent, and what the other side still sends can be read. |
| `c.close()` | Closed, at once. |
| `c.host` `c.port` `c.tls` `c.open` | Where it is, whether it is TLS, whether it is still open both ways. |
| `c.remote` `c.local` | `{address, port}` of each end: the other side's, and this side's. |

**`max` on a read** is the most bytes the part (a line without its end, the bytes before
`end`) may be: past it the read fails (`toobig`) and the rest of that part is let go as it
comes, so that the next read begins after its end, and a program can answer "line too
long" and go on. On `readSome` it is the most it gives at once. Unsaid, a part may be as
long as what may wait unread.

**A failure says its kind**: `refused` (nothing listens there), `lookup` (no such host),
`reset` (the other side broke it off), `timeout`, `tls` (the certificate is not one this
machine trusts, is for another name, is not the pinned one, or the handshake failed: the
words say which), `closed` (it ended before what was asked was there, or was written to
after it closed), `toobig`, `busy` (a pool's), `auth` (a proxy's).

**TLS is checked by default**: the certificate's chain against this machine's authorities
(or `ca`), and its name against `servername` (or `host`). Bun goes on through a certificate
it could not verify; the runtime looks at the handshake itself and closes a connection that
fails it before a byte is read or written (`runtime/server/socket.mote`). The checks and their
words are the runtime's own, the same under Bun 1.2 and Bun 1.4 (Bun 1.4 calls a finished
handshake failed when the name is wrong; the runtime reads past that to its own checks).

**A connection is the back end's alone.** A page cannot open one (`H092`), a `server fn`
cannot take or return one (`H093`), and a `job fn` cannot be handed one. **Every
connection still open is closed when the back end stops.**

**Every host and port a back end may connect to is in its access report**:
`mote check --access` has a part `CONNECTIONS IT MAY OPEN` (`connections` in `--json`),
each with the doors that reach it: `db.internal:5432 (TLS)` where it is written out,
`(the host in PG_HOST)` where it is `env("PG_HOST")`, and `(a host chosen as it runs)`
where it is worked out (as an extension's connection string is: read that one).

### Pools

A connection that is opened, signed in and closed for every call costs a round trip or
three each time. A pool keeps them between calls, which nothing else on the back end does:

```text
let c = tcp.take("pg main", {size: 10, idle: 30000, wait: 10000})?   // an idle one, still open
if c == none
  c = tcp.open(host, 5432, {pool: "pg main"})?                     // none: room for one more, held for you
  …sign in…
…use it…
c.give()          // back to the pool; or c.close() when it went wrong
```

- `tcp.take(name, {size, idle, wait})` gives an idle connection of that pool that is still
  open; or `none`, which says there is room for one more and holds it for the next
  `tcp.open(…, {pool: name})` (for a minute at most); or, with `size` out (10 unsaid), waits
  up to `wait` ms (10 seconds) for one given back, and then fails (`busy`).
- `c.give()` puts it back, to be closed after `idle` ms unused (30 seconds). One that is
  closed, or still holds bytes nobody read, is closed instead. One the other side closed
  while it stood idle is let go by the next `tcp.take`.
- `c.keep(name, value)` and `c.kept(name)` are notes kept with the connection, for as long
  as it lives: what was set up on it (Postgres's prepared statements, a database chosen).
- `tcp.pools()`: `[{name, size, out, idle}]`, for a health page.
- One pool for all: Postgres's and Redis's pools are `tcp.take`'s. It takes no fn that
  makes a connection, because a `=>` cannot wait; the two lines above are that fn.

### Accepting connections: server listen

A block of the program's own is run for each connection the back end accepts on a port,
below HTTP: a mail exchanger, a line protocol of a device's, anything that is not HTTP.

```mote
// docs: whole
// A little line protocol: a greeting, then one command a line, each answered with a code.
fn session(c: socket)
  while true
    let l = c.line(none, 512) else err => `!${err.kind}`
    if l == "!toobig"
      c.write("500 that line is too long\r\n")?
      continue
    if l == "!stopping"
      c.write("421 going away\r\n")?
      return
    if l == none || l.startsWith("!")
      return
    if l == "STARTTLS"
      c.write("220 go ahead\r\n")?
      c.startTls()?
    else if l == "QUIT"
      c.write("221 bye\r\n")?
      return
    else
      c.write(`250 ${c.remote.address} said ${l}\r\n`)?

server listen lines(c) port=env("LINES_PORT") cert=env("TLS_CERT") key=env("TLS_KEY") timeout=60000 refuse="421 too busy\r\n" limit 20 per minute by ip
  c.write("220 ready\r\n")?
  session(c)?
```

`server listen name(c)` + a block, at the top of a file. Each connection is handed to the
block as a `socket`, with everything [`tcp.open`'s](#connections-of-its-own) has: the
reads (each with its wait, and its `max`), `write`, `end`, `close`, and `c.remote`, the
`{address, port}` it comes from. It may be passed to a fn (`fn session(c: socket)`). **When
the block ends, however it ends, the connection is closed.**

| After the name | |
|---|---|
| `port=` | Required. A number, or a setting's text (`port=env("SMTP_PORT")`), read as it starts. |
| `host=` | The address it listens at: `"127.0.0.1"` for this machine only. Unsaid: every address. |
| `cert=` `key=` | PEM files: the certificate (its chain after it) and its key, a path whole or from where the back end was started. **Read again whenever either file changes**: a connection after a renewal has the new one, those open keep theirs. A pair whose key is not the certificate's is not taken, the one before is kept, and the log says so (`warn`); one that cannot be used at start stops the back end. |
| `tls` | TLS from the first byte (port 465, 993), with `cert=` and `key=`. Without it a connection is plain until `c.startTls()`. |
| `timeout=` | Milliseconds each read waits unless it says its own: `MOTE_NET_TIMEOUT` (30 s) unsaid. |
| `max=` | How many connections at once, in all: 1000 unsaid. |
| `maxIp=` | How many at once from one address (an IPv6 address by its `/64`): 20 unsaid. |
| `refuse=` | What a connection turned away is told before it is closed (`"421 too busy\r\n"`). Not on a `tls` listener, where it would arrive before any handshake (`H392`). |
| `limit 20 per minute by ip` | How many connections one address may open: each is counted once, as it is accepted. |

**`c.startTls()`** is TLS from here on, this side the server, with the listener's
certificate; `c.startTls({cert, key})` with PEM text of the program's own. It waits for the
handshake (within `timeout`). What the client sent in the clear after its STARTTLS and
before the handshake is let go, never read as if it came inside TLS. Who the client is is
not asked.

**Turned away, before the block sees it**: a connection past `max`, past `maxIp`, or past
its `limit` is told `refuse` (if said) and closed. **A limit is on connections, not on
lines or commands**: what a client does once in is the block's to count (`c.keep` is there
for it). **The address is the socket's own**: no proxy stands before a raw TCP port that
Mote would read (`MOTE_PROXY` is for HTTP), and the PROXY protocol of a load balancer is
not read; put the back end where clients reach it directly.

**A body read as it comes**: `c.readSome(ms, 65536)` gives at most 64 KB at a time, and a
line at a time is `c.line(ms, 1000)` (or `c.readUntil("\n", ms, 1000)`, the bytes, for
text that is not UTF-8). While more than 256 KB waits unread and no read is waiting for
more, the connection is paused, so that a sender faster than the program is held back by
TCP and nothing grows without bound (`tests/listen.drive.mjs` sends 60 MB to a block that
reads nothing for a second and a half, and counts what left the client meanwhile).

**The back end stopping** ([below](#health-and-stopping)): no new connection is taken; on
each that is open `c.stopping` is true, and a read that would wait fails at once, kind
`stopping` (what has already come is still read), so that the block can say goodbye and
end; the blocks are waited for (in `MOTE_STOP_MS`), and what is still open is closed with
the rest.

**A failure of the other side's doing** (`timeout`, `closed`, `reset`, `toobig`, `tls`,
`stopping`) that ends the block is a line of the log at `debug`; any other is a fault, as
for a `server start` block. A port that cannot be listened on (taken, or 25 without the
right to it) stops the back end at start, with the reason in the log: a mail exchanger that
takes no mail must not look as if it were up. A program may have only `server listen`
blocks and no page.

Every listener is in the access report, `CONNECTIONS IT ACCEPTS` (`listens` in `--json`).
Source: `runtime/server/socket.mote`, part `LSN`. (Bun 1.2's own server-side `upgradeTLS`
crashes the process when such a connection closes, so TLS on an accepted connection is
handed, over 127.0.0.1, to a TLS listener of the runtime's own, one for each certificate. Bun
1.4.5, the image a build's `Dockerfile` names, no longer crashes there; the hand-over stays so that
a back end run on Bun 1.2 is safe too.)
Recorded in `tests/expect/real_listen.txt`.

### A WebSocket from the back end

```mote
// docs: whole
// Prices as a service streams them: told what to send, then each message as it comes.
fn follow(symbol: string)
  let w = ws.open("wss://stream.example/v1", {headers: {authorization: `Bearer ${secret("STREAM_KEY")}`}, reconnect: true})?
  w.send(JSON.stringify({subscribe: symbol}))?
  while true
    let m = w.next(60000) else err => none
    if m == none
      if w.state == "closed" break
      w.ping()?
      continue
    if m.reopened
      w.send(JSON.stringify({subscribe: symbol}))?
      continue
    emit("price", JSON.parse(m.text))

server start
  detach follow("OAK")

state last = ""
on price(p: json)
  last = `${p}`
text last
```

`ws.open(url, {headers, protocols, timeout, reconnect, max}?)` opens a `websocket`
(`ws://` or `wss://`), and gives it once it is open. It waits and can fail (`refused`,
`timeout`).

| | |
|---|---|
| `w.send(data)` | Text, or bytes (a binary message). Fails (`closed`) unless it is open. |
| `w.next(ms?)` | The next message, `{text, bytes, binary, reopened}` (text's `bytes` are its UTF-8); `none` when it has closed for good and every message has been given. With `ms`, it fails (`timeout`) when none came in that long. |
| `w.ping(ms?)` | Sends a ping and waits for the pong: the round trip in ms. |
| `w.close(code?, reason?)` | Closed by this side: 1000, or a code of the program's own, 3000 to 4999 (`H294` otherwise). |
| `w.state` | `"open"`, `"reconnecting"` or `"closed"`. |
| `w.code` `w.reason` | How the other side closed it (0 until then). |
| `w.protocol` | The one of `protocols` the other side chose, `""` for none. Under Bun 1.2 it is always `""`: its `WebSocket` does not say. |
| `w.opens` `w.dropped` | How many times it has opened; how many messages were let go (more than `max` waiting, 10 000 unsaid). |

**`reconnect`**: `true`, or `{tries, wait, most}` (10 tries, 500 ms first, 30 s at most;
`tries: 0` for ever). When the other side closes it, or the line breaks, it opens again,
waiting twice as long each time (and a little less or more at random); `next()` goes on
waiting through it, and gives `{reopened: true}` once it is open again: what was asked of
the other side (a subscription) is to be asked again. A close of this side's own is never
reopened. Messages sent while it was down are the other side's to keep or lose.

Connections opened by `ws.open` are in the access report beside the others, and closed
(1001) when the back end stops. Source: `runtime/server/socket.mote`, part `WSC` (the host's
`WebSocket`).

## Folders

A `server fn`'s files are in the data folder, and `fs.text("a.txt")` cannot
leave it. A folder anywhere else is asked for by name, so every place a
program reaches outside its data folder is a line in its source:

```mote
server fn readme(): string
  let repo = fs.folder(env("REPO"))?
  repo.append("log/reads.txt", `${now()}\n`)?
  return repo.text("README.md")?
```

`fs.folder(path)` gives a `folder`: a handle on a folder that is there
(it fails if none is). `path` is a path on the back end's machine, whole or
from where the back end was started. Every path given to the handle is
inside it:

| | |
|---|---|
| `repo.path` | Its whole path, links followed: what `cwd` of `proc.run` takes. |
| `repo.text(p)` `repo.bytes(p)` | A file's text, or its bytes. |
| `repo.write(p, data)` | Text or bytes, replacing what was there. Folders on the way are made. |
| `repo.append(p, text)` | Adds to a file's end; makes the file if there is none. |
| `repo.del(p)` | A file, or a folder and all in it. Nothing there is no failure. |
| `repo.list(p?)` | The names in a folder, sorted: `string[]`, empty if there is no such folder. |
| `repo.entries(p?)` | The same, each as `{name, size, changed, folder}`. A link is not followed: it is a small file, not a folder. |
| `repo.exists(p)` | Whether anything is there. |
| `repo.info(p)` | `{size, changed, folder}`: bytes, when it was last changed (milliseconds, as `now()`), whether it is a folder. Fails if nothing is there. |
| `repo.move(from, to)` | Renames or moves, inside the folder. |
| `repo.mkdir(p)` | Makes a folder, and those on the way. |

All but `path` wait and can fail. The data folder has the same calls under
`fs` (`fs.append`, `fs.entries`, `fs.exists`, `fs.info`, `fs.move`,
`fs.mkdir`), in a `server fn` only.

**A path cannot leave its folder.** One that is absolute, or has `..` in
it, is refused. So is one that a link (a symlink) would lead out: the path
is followed as the machine would follow it, as far as it exists, and must
still be inside. A link to a place inside the folder is fine. The failure
says `a path stays inside its folder`. (The check and the read are two
steps: a program on the same machine that swaps a folder for a link between
them is not stopped by this.)

A fn takes one as `repo: folder`.

Source: `runtime/server/data.mote` (part `FS`).

## Work of its own

A `server fn` runs when a page calls it and ends when it answers. Four
things run without a call waiting on them: `server start`, `server every`,
[`server at`](#at-a-time-of-day) and `detach`. A fifth, a
[`job fn`](#later-job-fn), is for work that must not be lost.

```mote
// docs: whole
// Runs the tests of a checkout, and tells every page each line as it is printed.
model Run
  state: string = "running"
  output: string = ""
  at: time = now
  read anyone

state heard = ""
live runs = Run.find({}, {order: "at desc", limit: 5}) else []

fn work(id: string)
  let repo = fs.folder(env("REPO"))?
  let job = proc.start(["bun", "test"], {cwd: repo.path, timeout: 600000})?
  while true
    let line = job.line()
    if line == none
      break
    emit("line", line)
  let done = job.done()?
  Run.set(id, {state: done.code == 0 ? "passed" : "failed", output: done.out + done.err})?

// Answers at once; the work goes on.
server fn test(): string requires signedIn
  let run = Run.add({})?
  detach work(run.id)
  return run.id

// The back end was stopped with runs under way: each is begun again.
server start
  for run in Run.find({state: "running"})?
    detach work(run.id)

// Every hour, runs older than a week go.
server every 3600000
  Run.del({at: before(now() - 7 * 24 * 3600000)})?

on line(text: string)
  heard = text

action go
  test()?

column gap=8 padding=16
  button "Run the tests" press=go
  text heard color=dim
  for r in runs
    text `${time.clock(r.at)}: ${r.state}`
```

- **`server start`** + a block runs once, when the back end has started and
  its models are open and at this build's schema. There may be several;
  each runs on its own, in the order written.
- **`server every 60000`** + a block runs it every so many milliseconds, the
  first time after that long. One run at a time: while a run is still going,
  the timer's next turn is skipped.
- **`detach f(x)`** is a statement, in a `server fn` or anything it calls:
  it begins the call and goes on at once without waiting for it. The work
  outlives the call that began it. `f` is a fn; what it returns is dropped.
  **It may be lost**: it is in this process's memory, and is gone if the
  back end stops. Work that must be done is a [`job fn`](#later-job-fn).
- **One that fails is logged**, and nothing else stops: a line of the
  [log](#logs) with `block` (`server start (app.mote:31)`, `work
  (detached)`). A failure made with `fail` is a warning with its words; any
  other is a fault, with where it happened, and
  [`server on failure`](#when-something-fails) hears it.
- **Who is calling.** Inside `server start` and `server every` nobody is:
  `auth.me()` is `none`, and so is a model's `me`. Detached work runs as
  whoever made the call that detached it (`auth.me()` there is that
  person), and as nobody when a `server start` detached it.
- **Models, `emit`, `emitTo`, `changed`, `notify.send`** work in all three as
  in a `server fn`.
- **`detach` inside `atomic`** begins the work at once, outside the block:
  its first write to a model waits for the block to end, and is not undone
  if the block fails (and what it reads before then is the data without the
  block's writes). To make work depend on the block, detach after it, or
  better, queue a [`job fn`](#later-job-fn) inside it (`mote check` says so
  of a `detach` in a block: `H144`).

### At a time of day

```mote
// docs: whole
model Order
  item: string
  state: string = "new"
  at: time = now
  read anyone

model Report
  day: string key
  orders: int

// Each night at three (UTC, unless a zone is said): yesterday's orders, counted.
server at "03:00"
  let from = time.startOf(now() - 86400000, "day", {zone: "UTC"})
  Report.add({day: time.stamp(from, "UTC").slice(0, 10), orders: Order.count({at: between(from, from + 86400000)})?})?

// Monday and Thursday at half past six in the evening, by New York's clock.
server at "mon,thu 18:30" zone="America/New_York"
  log.info("the week's list goes out")

live orders = Order.find({}, {order: "at"}) else []

for o in orders key=o.id
  text o.item
```

- **`server at "HH:MM"`** + a block runs it each day when a clock reads that
  time: two digits, a colon, two digits. Days may stand before it, with
  commas between (`"mon 09:00"`, `"sat,sun 10:30"`; `sun mon tue wed thu fri
  sat`). Anything else is refused (`H141`).
- **The clock is UTC's unless `zone="Europe/Paris"` says whose.** On the day
  the clocks change there, a time they skip is met an hour later, and one
  they repeat is met the first time only ([`time.next`](language.md#time)).
- **With several back ends of a program at one database, one runs it.**
  Whichever holds the block's lease (as for [`server every …
  once`](#server-every-once)) and is first to write the moment down as run
  (`mote_ran`, in the models' database) does.
- **A moment the back end was down for is made up at the next start**, once,
  if it passed less than an hour before (`MOTE_AT_LATE=30m` or `2h` says
  another span; `0s`: never). A block the database has not seen before is
  due from now on: nothing is made up for it.
- Nobody is signed in in it, a failure is logged, and a fault is told to
  [`server on failure`](#when-something-fails), as for `server every`
  (`where: "at"`).

Source: `runtime/server/at.mote`.

**By each person's own clock.** Work that is due "at nine in the morning,
wherever each person is" is not one time of day: it is a
row that says when it is next due, and a `server every` that looks for the
rows whose time has come. `time.next({hour, minute}, zone, from)` is the
next moment a clock in that zone reads so
([language.md](language.md#time)):

```mote
// docs: whole
// A digest at 09:00 in each person's own zone, every day.
model Member
  id: id = me
  name: string
  zone: string = "UTC"
  // When their next digest is due (0: not asked for).
  due: time = 0
  read anyone
  add if me != none
  change name, zone, due if id == me

state said = ""

// The page says which zone its person is in, and the first digest is set.
server fn wantDigest(zone: string): number requires signedIn
  let me = auth.me()?
  let due = time.next({hour: 9, minute: 0}, zone, now())
  Member.set(me?.id ?? "", {zone, due})?
  return due

// Each minute: whoever is due is sent theirs, and their next is set.
server every 60000
  for m in Member.find({due: between(1, now())})?
    notify.send(m.id, {title: "Your morning digest", body: `Good morning, ${m.name}`, url: "/#/digest"}, {tag: "digest"})?
    Member.set(m.id, {due: time.next({hour: 9, minute: 0}, m.zone, now())})?

action want
  let due = wantDigest(time.zone())?
  said = `The first comes ${time.words(due)}, at ${time.clock(due)}`

column gap=8 padding=16
  button "Send me a digest every morning" press=want
  text said
```

- The row keeps a moment, not a rule: the back end may be stopped over nine
  o'clock, and the digest goes when it is next up (`due` is in the past, so
  the row is found); it is sent once, because `due` is moved on right
  after.
- `time.next` is asked again after each one, with the zone: the day the
  clocks change, the next nine o'clock is 23 or 25 hours on, and it says so.
- A person who moves sets their zone again (`wantDigest(time.zone())` when
  the page opens does it).
- **Starting again is the program's to do**, for detached work. What was
  under way when the back end stopped is gone. Keep what is running in a
  model, as above, and let `server start` begin it again; or make it a
  [`job fn`](#later-job-fn), which is begun again without being asked.
- **Under `mote dev` the back end is started again on every change** to the
  source: programs it started are stopped, detached work is cut off, `server
  start` runs again and timers begin again.
- In the page, `server start` has no meaning and `detach` is refused
  (`H092`): there, `task`, `every` and an action already do this
  ([reactivity.md](reactivity.md#tasks)).

Source: `runtime/server/serve.mote` (parts `DET`, `BG`).

## Later: job fn

`detach` begins work that is lost if the back end stops. A `job fn` is work
that is not: calling it writes it down, and it is run later, at least once,
by whichever back end is up.

```mote
// docs: whole
model Person
  id: id = me
  name: string
  welcomed: bool = false
  read anyone
  add if me != none

model Order
  item: string
  by: id = me
  state: string = "new"
  read if by == me
  add if me != none

// Runs later, and again if it fails: 1 s, 4 s, 16 s on, three times at most.
job fn welcome(who: id) retries=3
  let p = Person.get(who)?
  if p == none || p.welcomed return
  let said = net.send("POST", env("MAIL_URL"), {body: {to: who, text: `Welcome, ${p.name}`}})?
  if said.status != 200 fail(`the mail service said ${said.status}`)?
  Person.set(who, {welcomed: true})?

// One sweep of an order at a time: asked for twice while it waits, it is queued once.
job fn settle(order: id) unique timeout=60000
  Order.set(order, {state: "settled"})?

// Queued by the back end's own code, wherever a row is added from.
server after Person.add(p)
  welcome(p.id)

// The order and its job are one: kept together, or neither.
server fn place(item: string): string requires signedIn
  let id = ""
  atomic
    let o = Order.add({item})?
    id = settle.in(60000, o.id)
  return id

server fn unplace(job: string): bool requires signedIn
  return jobs.cancel(job)?

// A job that was given up on.
server on jobFailed(j)
  log.error("gave up", {job: j.name, tries: j.tries, why: j.words})

state name = ""
action join
  Person.add({name})?
action buy
  place("door")?

column gap=8 padding=16
  input value=name placeholder="Your name"
  button "Join" press=join
  button "Buy a door" press=buy
```

- **`job fn name(…)`** is a fn of the back end's, like `server fn`: the word
  before `fn` says where and when it runs. Its parameters need types; it
  gives nothing back (`H140`).
- **Calling it queues it.** `welcome(p.id)` writes the job down and goes on:
  the line cannot fail, and what it gives is the job's id, a text.
  `welcome.at(when, p.id)` queues it for a moment (a time, in milliseconds),
  `welcome.in(60000, p.id)` for that long from now.
- **Only the back end queues one.** A page's call of a `job fn` is refused
  when compiled (`H142`): queue it in a `server fn` that says who may. The
  back end answers no call by its name, nor by any name, that reaches a job.
- **Its arguments are kept as JSON** until it runs, and checked against their
  types then. Bytes and handles cannot be kept so (`H140`): keep the bytes
  (`files.keep`, a row) and pass the id.
- **It runs later, as nobody**: `auth.me()` is `none`, as in `server start`.
  Declared `as me` (`job fn digest() as me`), it runs as whoever was signed in
  on the call that queued it, if their account is still there.
- **A job may run more than once: make it safe to.** A run that fails (a
  `fail`, or a fault) is tried again after 1 s, then 4 s, 16 s, … (an hour at
  most, each wait up to a fifth longer), `retries` times (5 unless said).
  Then it is kept as failed with its last failure, a line of the log at
  `error` says so, and each `server on jobFailed(j)` block is told: `j` is
  `{id, name, args, tries, words, kind, state, due, at}`. A fault is told to
  [`server on failure`](#when-something-fails) each time, with `where:
  "job"`.
- **`timeout=60000`**: how long one run may take, in milliseconds (five
  minutes unless said). A run that takes longer counts as failed (`kind:
  "timeout"`); the run itself is not stopped, and may still finish.
- **`unique`**: while a job of this name with these arguments is waiting,
  queuing it again adds nothing, and gives the id of the one there is.
- **Queued inside [`atomic`](models.md#atomic), it is queued only if the
  block is kept**: the job is a row in the models' database (`mote_jobs` in
  `app.sqlite`, or in [Postgres](#models-in-postgres), a table of the
  runtime's own), written in the block's turn.
  That is what to do for work that must follow a write and only if it was
  made: a request to another service does not belong in the block itself
  ([below](#nothing-but-the-data-waits-inside-atomic)).
- **It outlives the back end.** A job that was waiting when the back end
  stopped, or was killed, is run by the next one. One that was running when
  its back end was killed is taken again once the time it was allowed has
  passed (its `timeout`, and five seconds).
- **`jobs.list({name, state})`** gives the program's jobs, the newest first
  (a thousand at most; `state`: `"waiting"`, `"running"`, `"done"`,
  `"failed"`, `"cancelled"`), each `{id, name, args, state, due, tries,
  words, kind, at}`. **`jobs.cancel(id)`** stops one that is still waiting,
  and **`jobs.retry(id)`** sets one that failed (or was cancelled) to wait
  again, from its first try: each gives `true` if there was such a job. All
  three can fail (`?`), and are the back end's alone (`H142` in a page): an
  admin's page reaches them through a `server fn` that checks who is asking.
- **Each run is a line of the log**: `msg: "job"`, with `job`, `tries`, `ms`,
  `status` (`ok`; `said`, `fault`, `timeout`), `block: "job welcome"`, an
  `id` of its own that every line the run writes carries, and `from`: the id
  of the call that queued it.

**How many, and where.**

| | |
|---|---|
| `MOTE_JOBS` | How many jobs one back end runs at once: 4 unless set. `0`: this back end runs none (it still queues them). |
| `MOTE_JOBS_DONE` | How long a finished job's row is kept: `24h` unless set (`90m`, `7d`). |
| `MOTE_JOBS_FAILED` | The same for one that failed or was cancelled: `30d`. |

- A back end looks for work each second, and at once when a job is queued:
  in it, or (where [several share a database](#several-apps-one-database),
  or [Postgres](#models-in-postgres)) in another back end of the same program.
- **With several back ends of a program at one database, any of them may run
  a job, and one does.** A job is taken by one statement in a write turn, as
  [`T.take`](models.md#a-queue-the-page-never-sees) takes a row. Another
  program at the same database neither runs nor lists it, though it declare
  a `job fn` of the same name: a job is its program's own.
- **Stopping** ([`SIGTERM`](#health-and-stopping)): no more are taken; those
  running are let finish, for as long as stopping may wait (`MOTE_STOP_MS`);
  one still running then is let go, to wait again without the try being
  counted, and another back end takes it at once.
- This is a queue for work a program has to do, thousands of jobs a second
  at most, each done at least once. It is not a log, and keeps no order
  between jobs but when each is due.

Source: `runtime/server/jobs.mote`.

### Nothing but the data waits inside atomic

An [`atomic`](models.md#atomic) block holds the models' one write turn from
its first line to its last: every other write waits for it, in this back end
and in any other at the same database. A request to another machine written
in the block holds them all for as long as that machine takes.

`mote check` says where a block does that, as a warning (the program is
built all the same: there are programs written before the rule):

```text
app.mote:14:5: warning[H144]: inside `atomic` nothing waits but the data, and `net.send`
waits on something else: every other write would wait with it (do it before or after the
block, or queue a `job fn` inside it: a job queued in the block runs only if the block is kept)
```

- What it names: `net.…`, `proc.…`, a battery's work (`zip`, `img`, `font`,
  `syntax`), a call [another back end](#another-back-end) answers, and
  `detach` (whose work is begun outside the block, and is not undone with
  it): written in the block, or in a fn the block calls, however far down
  (`it calls mail(…), and it calls net.send`).
- What a block may do: the models' operations, `sql`, `auth.…`,
  `notify.send`, `fs` in the data folder, `crypto`, and queuing a `job fn`.

## Another back end

Two Mote programs, each with its own back end, and one needs the other to do
something: a planner sends a kitchen to the shop's program. The program that
answers marks the fn `requires peer`; the program that calls declares it
with `extern server fn`. Neither names a secret.

The shop's program, which answers:

```mote
// docs: whole
shape Cabinet
  name: string
  width: number

shape Kitchen
  id: string
  cabinets: Cabinet[]

server fn receiveKitchen(pack: Kitchen): string requires peer
  if pack.cabinets.length == 0 fail("A kitchen with no cabinets is not sent to the shop.")?
  return `job-${pack.id}`

text "The shop"
```

The planner's, which calls:

```mote
// docs: whole
shape Cabinet
  name: string
  width: number

shape Kitchen
  id: string
  cabinets: Cabinet[]

extern server fn receiveKitchen(pack: Kitchen): string at env("SHOP_URL")

server fn send(k: Kitchen): string requires signedIn
  return receiveKitchen(k)?

state job = ""
action sendIt
  job = send({id: "k1", cabinets: [{name: "B1", width: 600}]})?
button "Send to the shop" press=sendIt
text `${job} ${failure(sendIt) ?? ""}`
```

```sh
MOTE_PEER_SECRET=$SECRET bun shop/server/main.js --port 4871
MOTE_PEER_SECRET=$SECRET SHOP_URL=http://localhost:4871 bun planner/server/main.js --port 4870
```

**`server fn name(…): T requires peer`** is a fn other back ends call, and
nobody else:

- No page has a stub of it, and no page of its own program may call it
  (`H122`). Its name is in nothing a browser is sent: not the page, not
  `agent.json`, not `llms.txt`.
- A request for it that is not signed with the secret is answered `404 {"e":
  "no such call"}`, byte for byte what a name that is no fn gets: over
  `POST /rpc/…`, with a `GET`, over the open line. It cannot be found by
  asking.
- Its arguments are checked against its types as any call's are, and the
  program's own back-end code calls it as any fn.
- It is for a plain `server fn`: not a `server live fn`, not a route
  (`H094`).

**`extern server fn name(params): T at <address>`** declares a call another
back end answers. (JavaScript of the program's own, an npm package in Bun
say, is `extern js` instead: [js.md](js.md#where-it-runs).) It has no body (`H121`). Every parameter has a type and
the return type is written (`H121`): both sides check against them.

- It is called like any fn of the back end, from a `server fn`, a hook, a
  route, `server start`, `server every`: it waits, and it can fail (`?` or
  `else`). A page cannot call it (`H122`); a page-callable one is a line:
  `server fn send(k: Kitchen): string requires signedIn` with `return
  receiveKitchen(k)?` in it, which is also where who may ask is decided.
- **`at`** is a text, worked out at each call: `env("SHOP_URL")`, or any
  expression of the back end's (`at shopOf(region())`). The call goes to
  `<address>/rpc/<name>`. When `at` is one of the fn's own parameters, the
  caller gives the address and it is not sent: `extern server fn hook(to:
  string, event: json): number at to`, called `hook(app.url, event)?`. That
  is for one program talking to several others of a kind.
- **`timeout=60000`** after the address: how long it may take, in
  milliseconds. 30 seconds unless said. It is the call's own limit:
  [`MOTE_NET_TIMEOUT`](#requests-to-other-machines-have-a-limit) is `net`'s,
  and is not asked here.
- **`as me`** after the address: the call is made as whoever is signed in
  here. The other back end runs the fn with that person as `auth.me()` and
  `me` when the two [share their accounts](#accounts-several-apps-share)
  (`MOTE_ACCOUNTS`) and it has an account of that id; otherwise nobody is
  signed in there. Without `as me` nobody ever is: say it where the other
  program's rules are to apply to the person, and pass an id as an ordinary
  argument where it only needs to know who.
- Bytes cross as they are, as parameters and as what comes back.

**What comes back is checked.** The answer is held against the declared
return type before the program sees it: another back end that gives a
record where a text was declared is a failure here, not a wrong value
three calls later.

| The other side | Here | `err.kind` |
|---|---|---|
| answers | the value, checked against the return type | |
| refuses with `fail("…")`, or a model's rule does | a failure with the same words, and the kind and data it gave (`fail("…", {kind: "stock", data})`). Not caught, it reaches this program's page as its own `fail` would (422), kind and data with it | its own, else `"said"` |
| gives something else than declared | a failure: "`receiveKitchen` at `http://…`: it did not give what is declared here: what it gave.job is to be a text" | `"fault"` |
| takes longer than the timeout | "…: no answer in 30000 ms" | `"timeout"` |
| is not there | "…: no answer (…)" | `"offline"` |
| has no such fn, or another secret, or a clock more than five minutes off | "…: no such call there (404). Either it has no `server fn receiveKitchen … requires peer`, or its MOTE_PEER_SECRET is not this back end's, or the two clocks are more than five minutes apart" | `"invalid"` |
| says the arguments are not what it takes (400) | "…: it answered 400: …" | `"invalid"` |
| breaks inside (500) | "…: it answered 500: receiveKitchen could not be done (id 3f9c…)" | `"fault"` |
| answers anything else | "…: it answered 503" | `"toobig"` for 413, `"signin"` for 401, `"refused"` for 403, else `"fault"` |

Every failure but the second is a fault: caught with `else`, it is words
and a [kind](#when-something-fails) to act on; not caught, it is logged
with the call and the address, and the page is told only "`send` could not
be done (id …)".

```mote
// docs: whole
shape Kitchen
  id: string

extern server fn receiveKitchen(pack: Kitchen): string at env("SHOP_URL") timeout=5000

// Kept to send again when the shop cannot be reached; dropped when the shop said no.
server fn send(k: Kitchen): string
  let job = receiveKitchen(k) else err => (err.kind == "offline" || err.kind == "timeout" ? "later" : err.kind == "fault" ? `broken (id ${err.id})` : "")
  if job == "" fail("The shop did not take it.", {kind: "refused-by-shop"})?
  return job

action go
  send({id: "k1"})?
button "Send" press=go
text (failure(go) ?? "")
```

**One call, one id.** The call goes to the other back end under the
[id](#the-calls-id) of the call being answered here (inside what is signed),
so both logs have it under one id: this one's `call` line for `send`, the
other's for `receiveKitchen`, which also says `"peer": true`. `err.id` is
that id. Work that is nobody's call (`server every`) is given an id for the
call it makes. A request for a `requires peer` fn that is not a back end's
is one line at `debug` (`status: "invalid"`), and no fault: asking cannot
fill the log, and `server on failure` is not told.

**The secret** is `MOTE_PEER_SECRET`, the same on both back ends, at least
16 characters (`openssl rand -hex 32` makes one). A back end whose program
has an `extern server fn` or a `requires peer` fn does not start without it,
and says so. Under `mote dev` there is a fixed one, so two programs under
`mote dev` talk to each other with nothing set.

The secret never travels. The caller signs each request with it (the fn's
path, who it is made as, the body's hash, the time, a number used once, and
the call's id when there is one) and the other side checks the signature in
a time that does not depend on where it differs. So a request that is
overheard cannot be changed, pointed at another fn, or made as someone
else; one older or newer than five minutes is refused, and so is one this
process has already taken. The header is in [the wire](#the-wire). It is a
signature, not secrecy: run the two over https, or on one machine.

**To change the secret**, give every back end both, the new one first:
`MOTE_PEER_SECRET=new,old`. The first signs; any of them is accepted. When
all have it, give them `new` alone.

**To keep the two in step**, `mote check` holds this program's declarations
against the other program:

```sh
mote check planner/app.mote --against shop/app.mote
mote check planner/app.mote --against shop/dist/server/api.json
```

```text
planner/app.mote: error[H123]: `receiveKitchen`: it returns `Receipt` there, and `string` here (written out: `{from: string, job: string, width: number}` there, `string` here). There: `server fn receiveKitchen(pack: Kitchen): Receipt`; here: `extern server fn receiveKitchen(pack: Kitchen): string`
```

It says, one line each, every `extern server fn` whose fn is not there,
takes other parameters, returns something else, or is not marked `requires
peer` (so pages can call it, and the call from here is not checked to be a
back end's). Types are compared as they are on the wire: a shape is its
fields, whatever each program calls it and in whatever order, so each
program declares its own copy of a shape and `--against` says when the
copies part. The other program is its entry file (compiled, nothing
written) or the [`api.json`](#describing-the-back-end) its build wrote;
`--against` may be given several times, for a program that calls several.
It ends with 1 when anything differs. Run it in each program's checks.
Given an entry file, the same command also compares the models the two
programs both declare, for those that keep them in
[one database](#several-apps-one-database); a program with no
`extern server fn` is held against the other's models alone
([cli.md](cli.md#mote-check)).

A back end that is not a Mote program is not an `extern server fn`: call it
with [`net.send`](data.md#net), its own headers and its own key.

## Describing the back end

`mote build` writes `dist/server/api.json` whenever there is a back end: what
it answers and what it asks of others, as data. It is beside `main.js`, and
like everything under `server/` it is never served.

```json
{
  "mote": "0.1.0",
  "build": "5e1ffc77fe397260",
  "calls": [
    {
      "name": "price",
      "live": false,
      "requires": null,
      "params": [
        {"name": "lines", "type": {"list": {"shape": "Line"}}},
        {"name": "rush", "type": {"optional": "bool"}}
      ],
      "returns": {"shape": "Quote"},
      "doc": "What some lines cost. A rush costs half as much again."
    }
  ],
  "externs": [],
  "models": [
    {
      "name": "Order",
      "key": "id",
      "fields": [
        {"name": "id", "type": "string"},
        {"name": "sku", "type": "string"},
        {"name": "cost", "type": {"optional": "number"}, "hidden": true}
      ],
      "page": {"read": "anyone", "add": "if me != none"}
    }
  ],
  "shapes": [
    {
      "name": "Line",
      "fields": [{"name": "sku", "type": "string"}, {"name": "qty", "type": "number"}]
    }
  ],
  "events": [{"name": "shipped", "payload": {"record": {"sku": "string", "at": "number"}}}],
  "routes": [{"method": "POST", "path": "/hooks/paid/:order", "requires": null}],
  "rules": [{"name": "staff", "params": [], "test": "exists(Staff, {who: me})"}],
  "env": ["SHOP_NAME"],
  "secrets": ["PAY_KEY"]
}
```

| Field | Holds |
|---|---|
| `mote` | The compiler's version. |
| `build` | What names this build: it changes when the page or the back end does. |
| `calls` | Every `server fn`, in the order written: `name`; `live` (a `server live fn`); `requires` (`null`, `"signedIn"`, `"anyone"`, `"peer"`, or a [rule](#rules)'s test as written: `"admin && member(channel)"`); `limit`, where it has one (`{count, per, by}`); `params` (`name` and `type` of each); `returns` (the type written, or the one the compiler found); `doc`, when comment lines stand right above the fn (an aside in brackets is not one). Each is `POST /rpc/<name>` ([the wire](#the-wire)). |
| `externs` | Every `extern server fn`: `name`, `at` (the address as written), `as` (`"me"` or `null`), `timeout` (milliseconds), `params` (without an address the caller gives), `returns`, `doc`. |
| `models` | Every model kept on the back end: `name`, `key`, `fields` (a row as a `server fn` returns it; `hidden` and `private` where they are), and `page`: each of `read`, `add`, `change`, `remove` a page may ask for, with its rule as written. One that is not there is closed to the page. A model this program only reads ([`readonly`](#several-apps-one-database)) has `"readonly": true`, and no write in `page`. |
| `shapes` | Every `shape` of the program: `name`, `fields`. |
| `events` | Every event the back end sends with `emit` or `emitTo` and every one a page hears with `on`: `name`, and `payload` as an `on` declares it (`"json"` where none does). In the order of their names. |
| `routes` | Every `server route`, in the order written: `method`, `path`, `requires`, `limit`, `doc`. |
| `rules` | Every `rule`, in the order written: `name`, `params`, and `test` as written. |
| `env` | The settings the back end's code reads with `env("…")`, in order of name. |
| `secrets` | Those it reads with `secret("…")`: it does not start without them. |

**A type** is a text or a record with one field:

| Written | Is |
|---|---|
| `"string"`, `"number"`, `"bool"` | themselves |
| `"bytes"` | bytes ([how they cross](#the-wire)) |
| `"none"` | nothing |
| `"json"` | anything JSON holds |
| `{"list": T}` | `T[]` |
| `{"optional": T}` | `T?`: a `T`, or none |
| `{"record": {"a": T, "b": U}}` | `{a: T, b: U}`, the fields in the order written |
| `{"shape": "Name"}` | the shape or model of that name, in `shapes` or `models` |

The file is the same from one build of the same source to the next, laid
out so that a change to one fn is a change to a few lines: keep it in
version control and a review shows what a change did to the API. New
fields may be added to it; the ones here keep their meaning.

**`mote build --api`** writes two more beside it, both made from `api.json`
alone:

- **`server/openapi.json`**: OpenAPI 3.1. Each call is a `POST
  /rpc/<name>` whose body is the list of its arguments (`prefixItems`, one
  schema an argument, and how many must be there); each route is there
  with its path's parts; shapes and models' rows are
  `components.schemas`; the session's cookie and the signature of a
  [call between back ends](#another-back-end) are the two security
  schemes. For generators in other languages, and gateways.
- **`server/client.ts`**: a typed TypeScript client with one async
  function a call, over `fetch`, with nothing to install.

```ts
import { client, MoteError } from "./dist/server/client.ts";

const shop = client("https://shop.example.com");
const quote = await shop.price([{ sku: "walnut", qty: 2 }], true);
try {
  await shop.mine();
} catch (x) {
  if (x instanceof MoteError) console.log(x.status, x.why); // 401 "sign in first"
}
await shop.call("auth.signIn", ["ada@example.com", "…"]);
```

`client(base, {headers, fetch})`: `headers` is a record, or a fn that gives
one, sent with every call. A call that fails throws `MoteError`: `status`
(422 is the program's own refusal; 0 is no answer at all), `why` in the back
end's words, `call`, and what a page's failure has: `kind` (`"said"`, the
program's own, `"offline"`, `"signin"`, `"refused"`, `"invalid"`,
`"toobig"`, `"limited"`, `"fault"`), `data`, and `id`. A call that got no
answer is sent again, twice, under the same id, which the back end
[answers once](#a-call-is-answered-once) (`retry: false` among the options:
never). Every call is sent with an
[id](#the-calls-id) the client makes (or the `x-mote-call` among `headers`),
which the back end's log has the call under: `id` is what to quote. `call(name, args)` is any call by name: the runtime's
(`auth.signIn`, `Order.find`) as well as the program's. Outside a browser
the client keeps the session's cookie itself, so after `auth.signIn` its
calls are that person's. A `requires peer` fn is described in `api.json`
and `openapi.json` and is not in the client: only a back end can sign for
it.

## A page drawn ahead

A page is drawn by its script: the browser gets a page with nothing in it,
runs the script, the script asks the back end for its data, and then there
is something to see. `render=ahead` has the back end do that first, for
each page it sends:

```mote
// docs: whole
app "Shop" routes=paths render=ahead

shape Item
  id: number
  name: string

server fn items(): Item[] = [{id: 1, name: "Oak shelf"}, {id: 2, name: "Pine box"}]

resource all: Item[] = items() else []

column gap=8 padding=16
  route "/"
    h1 "Shop"
    for it in all key=it.id
      link it.name href=(`/item/${it.id}`)
  route "/item/:id"
    text (all.find(x => `${x.id}` == id)?.name ?? "No such thing")
```

Asked for `/item/2`, the back end runs the page's own script against a
stand-in for a browser, lets it make its calls, and writes what it drew
into the page: "Pine box" is in the HTML that arrives, and is on the screen
before the script has loaded. The script then runs as it always does and
puts its own drawing where that one stood, in one turn, so no frame shows
an empty page. Its first calls are not sent again: what each answered came
with the page.

What to know:

- **It is the same program.** Nothing is written twice and no code is
  marked for one side. What the back end draws is what the script would
  draw at that address with those answers.
- **A call is the asker's.** A `server fn` called while the page is drawn
  runs as the same request, with the same cookie: a signed-in person's page
  is drawn with what they may see. So the page is made for each request
  (the answer says `vary: cookie`); a small page of twelve cards takes
  about three thousandths of a second (tests/ahead), and the 5 MB playground's
  first page about a fortieth.
- **The first drawing stands until the script's is whole.** The answers
  that came with the page are in at once, and then the drawings change
  places in one turn. Where the script still waits for something of its own
  (a file too long to come with the page, what a worker works out), the
  first drawing stays on the screen until that is in, and the script's
  drawing is laid out behind it, unseen; three seconds at most, or until
  the person presses a key or a pointer. So nothing blinks to a page that
  is still filling. Before the script has run, only the first drawing's
  links answer (as links: the page loads whole). Once it has, a press on
  the first drawing puts the script's drawing in its place at once and is
  a press on that: the button or the link the script drew there takes it.
  What is typed into one of the first drawing's fields, and the caret, go
  over to the script's own field as the drawings change places.
- **Batteries and split routes are drawn with, and asked for early.** A page that draws
  with a battery (the kit's `Markdown` and `Highlight` with `syntax`, a
  pattern with `re`) or a [split route chunk](markup.md#routes) (`assets/r.<slug>.<hash>.js`)
  is drawn with them here too: the route's markup and Markdown are in the HTML
  that arrives. In the browser the script fetches those files
  before its own drawing is whole ([text.md](text.md#mental-model)), so the
  page sent names them in its head (`<link rel=preload as=fetch>` for batteries,
  `<link rel=modulepreload>` for split route chunks): the
  browser asks for them beside the page, and the first drawing stays on screen
  until they are in (zero layout shift). A page drawn without them names none.
- **Its head says what the page is.** The title (`root title=`, `title(…)`),
  description ([`root description=`](markup.md#values-of-the-whole-page)), and
  share picture (`root image=`) the page set as it was drawn are written into
  `<title>`, `description`, `og:title`, `og:description`, `og:image`, and
  `twitter:*` (upgrading `twitter:card` to `summary_large_image` when `root
  image=` is set, and resolving relative paths like `"/og/" + slug + ".png"`
  against `MOTE_URL` or the request origin): what a search engine and a shared
  link read is the page asked for, not the app's one line. Pair `root image=`
  with a `server route` calling [`img.draw`](media.md#img) + `img.png`
  to generate per-page OG cards dynamically on the back end.
- **An installed app asks first.** The app's service worker answers a page
  from the back end while it can be reached, and from what it stored only
  offline: a stored page holds the data of the day it was stored. (Without
  `render=ahead` the stored page is the app with nothing in it, and is
  answered at once.)
- **Its pictures are kept.** An `image` the first drawing shows is the
  very element the script goes on with: a photo is asked for once, and
  goes on arriving as the drawings change places.
- **What the device keeps is not there.** `persist` state and `db` are the
  browser's. The back end draws their first values ("Bag 0"), and the
  browser's script shows the kept ones when it runs.
- **It does not wait for clocks.** The page is drawn until it is at rest: no
  call out, nothing due at once. An `every` or an `after` has not rung:
  what waits for one shows its `else` or `pending`. `MOTE_AHEAD_MS` is the
  longest a drawing may take (300 unset).
- **What a worker works out is in the drawing.** A fn the page runs in a
  [worker](reactivity.md#workers) is run where the page is drawn, and the
  page waits for it as for a call: a `resource` over one, the kit's
  `Markdown` and `Highlight`, are drawn with their answers.
- **`MOTE_AHEAD_KEEP=600`** keeps a drawing for that many seconds, for its
  address and for who is signed in, and sends it to whoever asks next. One
  that is older is still sent, at once, and drawn again behind for the next
  asker. For pages that are the same for everyone and slow to draw (a long
  document); unset, every page is drawn for its request and is never out of
  date.
- **A live value is read once.** A [`live` value](#live-values) is read
  where the page is drawn, as the asker's, and the page in the browser
  starts from what it gave; from then on it is kept over the page's own
  line as ever. Not a list kept [a window at a time](models.md#a-long-list-a-window-at-a-time):
  that one shows its `else` until the browser asks.
- **A canvas goes empty, at its size.** A chart, a `surface`, a `flow`, an
  editor, a terminal and a 3D canvas are their box, and the browser draws
  them. A page that makes pictures as it starts (`paint.new`, `vid.open`)
  has nothing to make them with on the back end: it goes as it was built,
  as does any page whose script fails there, and the log says so once for
  its path (`"msg":"ahead"`). Such a path is not tried again for a minute.
- **It is drawn in a process of its own.** The page's script never runs in
  the back end's process, and sees nothing of it: not its settings, not its
  secrets, not the asker's cookie. Its calls are handed across and answered
  as the asker's. A script that does not come back (two seconds for its
  first turn, then `MOTE_AHEAD_MS`, then a second more) has its process
  ended: the pages being drawn there go as built, the next page begins
  another, and the back end answered everyone else meanwhile. What a script
  throws after its page was sent is nobody's. The process is also let go
  when it has grown past `MOTE_AHEAD_MB` megabytes (400) or drawn
  `MOTE_AHEAD_TURNS` pages (500), so what pages leave behind never adds up
  in the back end.
- **Routes that are paths.** The back end knows the route from the path,
  so say [`routes=paths`](markup.md#routes). With routes after `#` it only
  ever sees the first page.
- **Only this back end is reached.** A request the page makes to another
  host while it is drawn is never answered.
- `MOTE_AHEAD=0` turns it off for a run: every page goes as built.
- A program with `render=ahead` has a back end even with no `server fn`: it
  is what draws. `mote build --single` (one file, no back end) leaves the
  word aside.
- **With no back end of its own, the pages are also written drawn.** A
  program that asks nothing but its own files (no `server fn`, no model, no
  sign-in) is the same page for everyone, so `mote build` draws it there
  and then: it runs the back end it has just made for a moment and writes
  `/` and each route whose path is written out (`/about`, not
  `/item/:id`) as files, `index.html` and `about/index.html`, with their
  words and their own titles. A host that only serves files then sends
  them drawn; any other address gets the page as built (`404.html`), and a
  first drawing that reaches a browser at another address than its own is
  taken away before it is seen. The page as built is kept as
  `server/index.html`, which the back end draws from if it is run instead.
  It needs Bun where the build runs; without it the build says so and
  writes the pages as built.

In the source: `runtime/server/ahead.mote` (the back end's side: the process
begun, its calls answered, the page written), `runtime/server/aheadwork.mote`
(that process: the script run), `runtime/server/dom.mote` (the stand-in),
`runtime/page/ahead.mote` (the browser's side).

## Logs

Everything the back end writes is one line of JSON on standard output, which
is what every host collects.

```mote
// docs: whole
shape Order
  id: string
  total: number

server fn place(o: Order): string
  log.info("order placed", {order: o.id, total: o.total})
  if o.total > 10000 log.warn("a large order", {order: o.id})
  let key = secret("PAY_KEY")
  log.debug("asking the payment service", {key})
  return o.id

action buy
  place({id: uid(), total: 12})?
button "Buy" press=buy
```

```text
{"time":"2026-11-20T09:14:02.118Z","level":"info","msg":"order placed","call":"place","user":"7c1e…","id":"3f9c2e0b71aa4c55d0e1b9f2","fields":{"order":"o1","total":12}}
{"time":"2026-11-20T09:14:02.120Z","level":"info","msg":"call","call":"place","user":"7c1e…","id":"3f9c2e0b71aa4c55d0e1b9f2","status":"ok","ms":2}
```

- **`log.debug`, `log.info`, `log.warn`, `log.error`** take a message and,
  if wanted, a record of fields. `log(x)` is still there and is `log.info`:
  several values become one message. In a page the four are the console's
  (`console.info` …).
- **What a line says without being asked**: the `time`, the `level`, and
  where it was written: `call` (the call's name) or `route`, `block` for work
  of the back end's own (`server start (app.mote:31)`, `work (detached)`),
  `user` (the id of whoever is signed in) and `id` (the call's id, below).
- **The runtime writes a line for every call**: `msg: "call"`, its name,
  `status` (`ok`; `said`: the program said no with `fail`; `fault`: it
  broke; `refused`: `requires` said no, or nobody is signed in; `limited`:
  called too often; `invalid`: no such call, or arguments of the wrong type
  or too large), `ms`, `user`, `id`, and `actor` while someone
  [acts as](#acting-as-someone) the user. A call that ended with a `fail`
  that said a `log` has it as `cause` (`"status":"said","cause":"its
  counter went back"`): [below](#when-something-fails).
  A [route](#routes) hit is `msg: "route"` with `route`, `status`, `code` (the
  HTTP status) and `ms`. A [job](#later-job-fn)'s run is `msg: "job"` with
  `job`, `tries`, `ms`, `status`, and `from` (the id of the call that queued
  it). A fault is `msg: "fault"` at `error`, with `where`
  (`call`, `route`, `live`, `start`, `every`, `at`, `detach`, `hook`, `job`), `words`,
  `at` (where the program's own code that broke was written, `app.mote:12`)
  and the `stack`, by the program's lines ([below](#where-a-fault-was-written)).
  A fault of a page's own code that the page told its back end is
  `msg: "page fault"` at `warn`, with `where`, `words`, `at` and `stack`. Starting and stopping are lines too (`listening`,
  `stopping`, `stopped`). A call [another back end](#another-back-end) made
  says `"peer": true`. The runtime's own work is in the log the same way: a
  snapshot that failed, or the bus between back ends at one database, is a
  fault (`where`: `snapshot`, `bus`, `lease`); a database that could not be
  given a write-ahead log, or a field another app dropped, is a line at
  `warn`. (What stops the back end as it starts is plain words on standard
  error, as it was: a setting that cannot be read, a database it cannot
  take.)
- **`MOTE_LOG`** is the least level written: `debug`, `info` (when unset),
  `warn`, `error`, `off`. The line for each call is `info`.
- **A secret is not written.** What [`secret("KEY")`](#secrets) gave the
  program, and the runtime's own secrets, read `[secret]` wherever they
  stand in a line: in the message, in a field, inside a longer text. What
  `env("KEY")` gave is a plain setting, and is written as it is. (Every
  value read with `env` used to be hidden, an address as much as a key:
  read a key with `secret` to have it hidden now.)
- **Under `mote dev`** the same lines are written for a person: the time of
  day, the level, the message, then `key=value`, and a fault's stack under
  it.

### Where a fault was written

`mote build` writes two source maps beside the back end: `server/main.js.map`
and `server/page.map` (the page's script, as it stands in `index.html`). They
are under `server/`, which is never served, and have no `.gz`: the source's
lines stay on the machine. When the back end logs a fault, and before `server
on failure` hears it, the stack is put through the map: each frame of the
program's reads as the fn and where it was written, and the runtime's own
frames (and Bun's) are folded into one line.

```mote
// docs: whole
server fn place(n: number): number
  let rows: json = none
  return total(rows) + n

fn total(rows: json): number
  return rows.count

server on failure(f)
  log.warn("noted", {at: f.at ?? "", stack: f.stack})

state said = ""

action go
  said = `${place(1) else err => err.kind}`

fn broken(): number
  let nothing: json = none
  return nothing.y

action bad
  said = `${broken()}`

on failure(f)
  said = `${f.words} (${f.at ?? "somewhere"})`

column gap=8 padding=16
  button "Place" press=go
  button "Break" press=bad
  text said
```

```text
{"level":"error","msg":"fault","call":"place","where":"call","words":"null is not an object (evaluating '$rows.count')","at":"app.mote:6","stack":"TypeError: null is not an object (evaluating '$rows.count')\n  at total (app.mote:6:10)\n  at place (app.mote:3:10)\n  in Mote's runtime: SRV",…}
{"level":"warn","msg":"page fault","where":"page","words":"Cannot read properties of null (reading 'y')","at":"app.mote:21","stack":"TypeError: …\n  at broken (app.mote:21:10)\n  at bad (app.mote:24:3)\n  at HTMLButtonElement.<anonymous> (app.mote:31:3)",…}
```

- **`f.stack`** and the log's `stack` read `at place (app.mote:3:10)`: the
  fn, then the file (from the entry's folder), line and column. A block's
  fn is named for what it is (`route GET`, `every`). `in Mote's runtime:
  SRV, RTE` stands for the runtime's frames, by the parts they are of.
  Bun 1.4 also writes the awaits that led to a fault (`at async …`); the
  runtime's and Bun's among them are left out, so the same fault reads the
  same under Bun 1.2 and 1.4, and only the program's own fns that awaited
  it may add lines under 1.4.
- **`f.at`** (and the log's `at`) is where the program's first frame was
  written, `app.mote:6`; `none` where no frame of the program's is in the
  stack. `server on failure` has it, and so does the page's `on failure`
  for a fault of the page's own code.
- **The page's faults.** A page with an `on failure` block and a back end
  tells its back end of a fault of its own code (`POST /rpc/mote.fault`: a
  door of the runtime's own, taken from the app's own pages only, never
  answered once, 20 a minute from one caller and 200 from everyone, its own
  line at `debug`). The back end puts the stack through `page.map`, writes
  the `page fault` line, and answers with `at`, which `on failure` is given
  as `f.at` (and the console says: `… (at app.mote:21)`). The page waits
  1.5 s at most for that, and sends ten a minute at most. It costs the page
  about 700 bytes (270 gzipped): `app "Shop" faults=off` leaves it out, and
  then `f.at` is `none`. (`server on failure` is not told of a page's
  faults: what a page says is not the back end's fault, and anyone may say
  it.)
- **Under `mote dev`** the same maps are beside the dev back end, and the
  page's script carries its map inline, so the browser's own tools show
  `.mote` lines in a stack and in the debugger. A built page has no map in
  it.
- **`MOTE_STACKS=raw`** writes stacks as Bun gave them, by `main.js`'s lines.
  A back end built before there were maps has none, and its stacks are as
  they were. (Bun reads no map of a file's itself: the runtime does, the
  first time a fault needs it.)

### The call's id

Every call the page makes carries an id the page made (24 hex digits, in the
`x-mote-call` header). The back end keeps it for the length of the call:
every line the log has of that call carries it as `id`, work the call
[detached](#work-of-its-own) keeps it, and the answer gives it back in
`x-mote-call`. Another client may send its own (8 to 64 letters, digits, `-`
and `_`); anything else is not an id, and the back end makes one. A route's
answer carries one too. It is how a person's report ("it said id 3f9c…")
finds its line.

### A call is answered once

A call may be sent twice: the answer was lost on the way and the caller
tried again, a proxy gave up and somebody pressed the button once more, a
page came back from sleep. The back end makes that safe. It remembers, for
each caller and each [id](#the-calls-id), the answer it gave, for ten
minutes: a call that comes again under the same id is given that answer,
and **its fn is not run again**. One that comes while the first is still
being answered waits for it and is given the same answer.

So the page's runtime sends a call again by itself when it got no answer,
and a program writes nothing for it:

```mote
// docs: whole
app "Till" timeout=20000

server fn charge(cents: number): string
  return `charged ${cents}`

state said = ""

action pay
  said = charge(1200) else err => `${err.kind}: ${err}`

column gap=8 padding=16
  button "Pay" press=pay disabled=pending(pay)
  text said
```

| | |
|---|---|
| **No answer** | The request failed (no network, the connection dropped, the back end [stopping](#health-and-stopping)); what stands in front of the back end said it could not reach it (502, 503, 504); or, where the program says how long a call may take, nothing came within that time. |
| **What the page does** | Sends the call again under the same id: twice, about 0.3 s and 1.2 s later (each a little more or less). Still nothing: the call fails as `"offline"`, with the words `could not reach the server` (as `"timeout"`, `<the call> took too long`, if it last ran out of time). While `net.online` is already false it tries once and fails with no wait; where the browser itself says there is no network, it fails untried (but for [a page this machine serves to itself](#is-there-a-line-netonline), which tries once). |
| **The time a call may take** | As long as it takes, unless the program says: `app "Till" timeout=20000` (ms) is a limit for every call the program's page makes (`timeout=0` is none, as unsaid). With no limit only a real no-answer is one: a fn that runs for two minutes is waited for. With a limit, say one longer than the slowest fn a page calls: a call still running at the limit is counted unanswered, sent again (the back end makes the repeat wait for the first, and runs nothing twice), and after the third wait given up as `"timeout"`, though the fn goes on. |
| **An answer is never asked for twice** | Anything the back end itself said is an answer: a value, a failure made on purpose, a refusal, a bad argument, a fault. The one exception is 429 (too many calls, kind `"limited"`): tried once more after the wait its `Retry-After` names, if that is 2 s or less. |

What the back end remembers, and for whom:

- **Under who asked, never the id alone.** An id is the caller's own word.
  The answer is kept under the person signed in and the id; with nobody
  signed in, under the address the request came from and the id. The same
  id from someone else is another call, and runs.
- **Remembered:** an answer (200), and a failure the program made on
  purpose (`fail`, a rule's or a check's refusal: 422), which is given
  again as it was. **Not remembered:** a fault (500), which may be tried
  again for real; a call refused before its fn ran (a bad argument, `sign
  in first`, no such call); a read of a model (`T.find`, `get`, `one`,
  `count`, `has`, `search`), which runs as often as it is asked. A call
  that sends no id, or something that is not one, is not remembered. An id
  that was used for one call and is sent with another is refused (400).
- **Where.** In the back end's memory: 20000 answers at most
  (`MOTE_ONCE_MOST`) and 32 MB, the oldest going first, each for ten
  minutes (`MOTE_ONCE_MS`, in ms). And **a write of a model that a page
  asked for** (`T.add`, `T.set`, `T.del` and the rest, through the door) is
  also remembered in the models' database, in the very turn that made the
  write (the table `mote_answered`): the row and the memory of its id are
  kept together or not at all. So a repeat that arrives after the back end
  [started again](#health-and-stopping), or at
  [another back end at the same database](#several-apps-one-database), still
  adds nothing twice. (Not a model with a `bytes` field: the answer is kept
  as text.)
- **A `server fn`'s answer is in memory only.** Sent again to a back end
  that has started since, or to another one, it runs again. (Keeping every
  fn's answer in the database would cost each call a write of its own, and
  would still not be one with the writes the fn made. A fn whose effect
  must happen once across a restart checks for itself, by a key of its
  own: a `unique` field.)
- **After the ten minutes** the id is forgotten, and a call under it runs.

**Another program that calls the back end** gets the same by sending an id
of its own choosing with each call, and the same one when it tries again:
`x-mote-call`, 8 to 64 letters, digits, `-` and `_`, different for each
call, and not guessable where callers share an address and nobody is
signed in (24 hex digits of a good random source, as the page makes them).
The generated [`client.ts`](#describing-the-back-end) does: it makes an id
a call and sends a call again, twice, when it got no answer (`retry: false`
in its options turns that off).

The log's line for a call that was given a remembered answer says
`"again": true`. Recorded: `tests/expect/real_answered_once.txt` (a page whose
answers a proxy loses; the same id at once, from another person, for
another call, after a fault, a restart, the ten minutes, and at two back
ends on one database).

## When something fails

A failure is words, as it always was (`else err => …`, `failure(save)`), and
now also says what kind it is.

```mote
// docs: whole
state note = ""

server fn reserve(sku: string, n: number): number
  if n > 3 fail("out of stock", {kind: "stock", data: {sku, left: 3}})?
  return n

action take
  note = ""
  let got = reserve("lamp", 5) else err => (err.kind == "stock" ? -1 : 0)
  if got < 0 note = "Only a few left."

action buy
  reserve("lamp", 5)?

on failure(f)
  if f.kind == "signin" go("/signin")
  else toast(f.words)

column gap=8 padding=16
  button "Take" press=take
  button "Buy" press=buy
  text note
  text `${failure(buy) ?? ""} ${failure(buy)?.kind ?? ""} ${failure(buy)?.data?.left ?? ""}`
```

| Field | |
|---|---|
| `words` | What to show a person. A failure written into text is its words: `text err`, `` `${failure(save) ?? ""}` `` are what they were. The words of each kind are [below](#the-words-of-each-kind). |
| `kind` | `"offline"` (nothing answered: no network, or no back end, after the call was [tried again](#a-call-is-answered-once)), `"timeout"` (a call that took longer than the program's `app … timeout=` allows, where it says one; a [call to another back end](#another-back-end) that gave up waiting), `"limited"` (429: called too often, a [`limit`](#limits)), `"signin"` (401: `requires signedIn`, and nobody is), `"refused"` (403: a [rule](#rules) said no, or the call did not come from the app's own pages), `"invalid"` (400: an argument of the wrong type; 404: no such call), `"toobig"` (413), `"full"` (in a page: [no room left on the device](data.md#storage-that-stays)), `"memory"` (`img`: [no memory for the picture](media.md#a-photo-that-fits)), `"taken"` (a row's key, or a `unique` value, another row has: [a create that loses](#a-create-that-loses-taken)), `"fault"` (500: the back end broke; in a page, an error nobody made on purpose), `"said"` (the program said no with `fail`, or a model's rule or check did), or the program's own word. |
| `id` | The [call's id](#the-calls-id), for a failure that came from a call. `""` otherwise. |
| `data` | What `fail` was given as `data` (`json`). |
| `where` | The call it came from, else the action; `"resource"`, `"live"`, `"page"`. |
| `log` | Under `else err => …` only: what `fail` was given as `log`, `""` where it was given none. |

**A cause for the log, and not for the caller.** `fail("That could not be
done.", {kind: "invalid", log: "its counter went back"})?` keeps `log` where
the failure was made: a handler on the back end reads it as `err.log`, and a
`server fn` that ends with it writes it on the line of its call (`cause`),
but no answer to a page carries it (the page's `err.log` is `""`). So a
check that must not say which of its causes it was (a passkey and a
password checked together, say) fails one way for every cause, and the log
still says which: [extensions/passkey's checks](second-factor.md#checks-for-a-sign-in-of-the-programs-own)
are made so. A `fail` that says no `log` builds as before.

### A create that loses: taken

Two people ask for one name at once; a client sends a block that must be
made once, twice. The second **fails with the kind `"taken"`**, with
`data: {model, fields}` (the fields whose values were there; never the
values), wherever the write is made:

```mote
// docs: whole
model Account
  handle: string unique
  email: string

fn made(handle: string, email: string): string
  Account.add({handle, email})?
  return "made"

server route PUT "/accounts/:handle"(req) requires anyone body=256
  let row = Account.add({handle: req.params.handle, email: req.text()?}) else err => (err.kind == "taken" ? none : err?)
  return row != none ? {status: 201} : {status: 409, text: "taken"}

server fn claim(handle: string): string requires anyone
  return made(handle, "") else err => (err.kind == "taken" ? `${err.data.fields.join(", ")} is someone else's` : "")

text "Accounts"
```

- **Every write that can lose to a key**: `add`, `set` (a change to a
  `unique` value another row has), `put` (an add, or a change, that does),
  an `atomic` block (the whole turn is undone, and the failure is the
  block's), and `auth.create`, `auth.signUp`, `auth.setEmail` for an address
  another account has (`data: {fields: ["email"]}`). In SQLite and in
  Postgres alike: a turn looks for the key before it writes, and turns are
  one at a time across every back end at the database, so of two at once
  the second always sees the first's row
  ([writes take turns](#what-a-write-and-a-read-are)). A key the database
  itself refuses (a write that did not look first, as `put` with `inc` on a
  `unique` number) is the same `taken`.
- **`else err => … err? …`** passes a failure on as it came, its kind, data
  and id with it (a fault stays a fault, whose words the caller is not
  told), where `fail(err)?` makes a new one of the kind `"said"` from its
  words. So a create can answer 409 for `taken` and let anything else go to
  the caller.
- **In a page**, a write that [showed at once](models.md#a-write-shows-at-once)
  and loses is taken back, and the failure is `taken` there too
  (`failure(add)?.kind`, the `else` beside it).
- A row of a model the page may not read is a refusal (`"refused"`'s words,
  kind `"said"`), not `taken`: that would tell it the row is there.
- **What changed.** These failures were of the kind `"said"`, with the same
  words. A program that asked `err.kind == "said"` to find them is to ask
  `"taken"`; one that asked by the words still finds them. (Nothing in the
  examples, the extensions or the tests asked `"said"` of them.)

Run: `tests/all.sh real_back_edges`.

### The words of each kind

The kind is what a program tells failures apart by; the words are for a
person. The words are never a kind's name, and those the back end gives are
what they were before failures had kinds, so a program that told them apart
by their words still does.

| Kind | Words | |
|---|---|---|
| `"offline"` | `could not reach the server` | One sentence for every way of getting no answer: the request failed, the browser says there is no network, a proxy in front answered 502, 503 or 504. |
| `"offline"` | `could not reach the server: it was not sent` | A [write kept while the line was down](models.md#a-write-shows-at-once), given up on. |
| `"timeout"` | `save took too long` | The call's name first. Only where the program says `app … timeout=`. |
| `"signin"` | `sign in first` | 401. |
| `"refused"` | `you may not do that`; `this call is taken from the app's own pages only` | 403: a [rule](#rules); a call from another origin. |
| `"invalid"` | `save: n is to be a number`; `no such call` | 400: the call's name, then what was wrong with what it was sent. 404. |
| `"toobig"` | `save: what was sent is more than 16777216 bytes` | 413. |
| `"limited"` | `too many tries: wait 30 seconds and try again` | 429. |
| `"fault"` | `save could not be done (id 3f9c2e0b71aa4c55d0e1b9f2)` | 500. (It was `save could not be done` before a fault had an id: test for the beginning, or the kind.) An answer that is not the back end's own (a proxy's page, say) is its status line: `500 Internal Server Error`. |
| `"taken"` | `there is already a Note with that id`; `email is taken`; `room and seat is taken`; `there is already an account for that email` | 422: a row's key, or a value of a `unique` field or set, another row has ([a create that loses](#a-create-that-loses-taken)). `data` is `{model, fields}`. |
| `"said"`, or the program's own | what `fail` was given | 422. |

**What changed for an unanswered call.** A call nobody answered used to fail
with the browser's own message, which is not the same in any two browsers
(`Failed to fetch` in Chrome, `Load failed` in Safari, `NetworkError when
attempting to fetch resource.` in Firefox), or with a proxy's status line
(`502 Bad Gateway`). It now says `could not reach the server` in all of
them. A program that matched on those messages is to ask the kind:

```mote
// docs: whole
state note = ""

server fn save(text: string): string
  return "Saved."

action keep
  note = save("x") else err => (err.kind == "offline" || err.kind == "timeout" ? "No connection. Try again." : `${err}`)

button "Save" press=keep
text note
```

- **`fail("words", {kind: "stock", data: {…}})?`** gives a failure its kind
  and its data, on either side. From a `server fn` both reach the page
  (status 422). The data goes as it is: it is not passed through a model's
  `hidden`, so put in it only what the page may read.
- **Reading them.** Under `else err => …`, `err` is the words and
  `err.kind`, `err.id`, `err.data`, `err.where`, `err.words` are the
  failure's. Of an action or a resource, `failure(save)?.kind` (and the
  rest) are `none` while there is no failure. These are read where the
  failure is: a failure put in a `let` or handed to a fn is its words, a
  string.
- **A fault tells the page nothing but its id.** The page is given
  `place could not be done (id 3f9c2e0b71aa4c55d0e1b9f2)`; the real message
  and the stack are in the log, under that id. A `live` value that breaks is
  told the same way (it used to be sent the error's own message). Under
  `mote dev` the real message is shown, since whoever is looking wrote the
  program.
- **`on failure(f)`**, at the top level of a page, hears every failure that
  nothing else did: an action's whose failure no `failure(action)` or
  `failed(action)` has read; a resource's that has no `else` (and that
  nothing reads `failure(…)` of); a `live` value's; a `task`'s or a `{…}`
  handler's that waits and fails; an error nobody caught; a promise nobody
  waited for. Not what a [`try`](markup.md#try) in the markup caught. `f` is
  a `Failure` (the fields above, and `f.at`: where a fault of the page's own
  code was written, [below](#where-a-fault-was-written)). There
  may be several; each is told, in the order written (one that fails itself
  is not told of its own failure). It is where "sign in
  again" and "tell the user something broke" are written once.
  "Has read" is decided as the page runs: an action is looked after from the
  moment something drawn has asked for its failure.
- **`server on failure(f)`**, at the top level, hears every fault the back
  end had: in a call, a route, a `live` value, a `server start`, `server
  every` or `server at` block, detached work, a job's run, a model's hook
  (an `after` hook runs once the pages have been told of the write:
  [models.md](models.md#in-a-server-fn-and-hooks)), a snapshot, the bus between
  back ends at one database. `f` is `{where, words, stack, at,
  kind, call, user, id}` (`call`: the call, route or block; `user`: who was
  signed in, if anyone; `id`: the id its log line has; `stack` and `at`: by
  the program's lines, [above](#where-a-fault-was-written)). It runs after the
  answer is on its way, as nobody. Several run in the order written. One
  that fails itself is logged, and is not told of its own failure. It hears
  faults, not what the program said with `fail`: that is an answer.

```mote
// docs: whole
model Fault
  where: string
  call: string
  words: string
  ref: string
  at: time = now

server on failure(f)
  Fault.add({where: f.where, call: f.call ?? "", words: f.words, ref: f.id})?
  if env("ALERT_URL") != ""
    net.post(env("ALERT_URL"), {text: `${f.call ?? f.where}: ${f.words} (id ${f.id})`})?

server fn risky(n: number): number
  let rows: json = none
  return rows.count + n

action go
  risky(1)?
button "Go" press=go
text (failure(go) ?? "")
```

### Requests to other machines have a limit

`net.get`, `net.post`, `net.send` and the rest, made from the back end with no
`timeout`, give up after 30 seconds and fail as `net: no answer from … in
30000 ms`. (They used to wait for as long as the other machine kept the line
open, holding the call and whoever waited for it.) `MOTE_NET_TIMEOUT` (ms)
sets another default; a request says its own with `timeout: 5000` among its
options (`net.get(url, {timeout: 5000})`, `net.send("POST", url, {timeout:
5000, …})`), and `timeout: 0` is no limit. For `net.stream` the limit is on
the answer beginning, not on how long the stream runs. A page's requests are
the browser's, and are as they were.

## Health and stopping

| | |
|---|---|
| `GET /healthz` | `200 ok` whenever the process is up. For a liveness check. |
| `GET /readyz` | `200 ok` once the back end takes calls (its models' database is open and at this build's schema); `503 not ready` before that, and from the moment it is asked to stop. For a load balancer. |

Neither says anything else. A [route](#routes) of the program's own at either
address answers in its place.

On `SIGTERM` (or `SIGINT`, `SIGHUP`) the back end stops without dropping
what it is doing:

1. `/readyz` answers 503, and no new connection is taken (a
   [`server listen`](#accepting-connections-server-listen)'s neither: on those open, a
   read that would wait fails, kind `stopping`).
2. Every open page is told on its line that the back end is going. Each
   comes back after 0.1 s and a random part of `MOTE_BYE_MS` (1000 ms unless
   set), so that they do not all arrive at the next back end in the same
   instant: a second is not felt at a deploy and is many round trips wide;
   with tens of thousands of pages on one back end, say more. `0`: no
   spread. Under `mote dev` it is 0. (A line that simply
   drops is opened again after 0.4 s, then twice as long each time up to
   8 s, each wait shortened by a random part.)
3. The calls being answered are waited for, up to `MOTE_STOP_MS`
   (10000 ms unless set) for everything that is waited for.
4. No more [jobs](#later-job-fn) are taken, and timers stop; a `server
   every` block that is running, and the jobs that are, are let finish.
5. What [usage](#usage) gathered and has not handed over is handed to the
   `server on usage` blocks; then each `server stop` block runs, once, in
   the order written.
6. What it holds for the back ends it shares a database with is let go:
   a job still running (it waits again, for another back end to take at
   once), and every lease (so that a [`server every …
   once`](#server-every-once) block is another's at once).
7. Programs `proc` started are stopped; the open lines are closed, and it
   stops looking for what other back ends wrote.
8. Where [`MOTE_BACKUP`](#snapshots) is set, a last snapshot is taken, in
   what is left of `MOTE_STOP_MS`.
9. Every database is closed (the models', the accounts', the
   notifications', each the program opened), its log folded into its file
   first, and it exits with status 0.

A second signal ends it at once (status 143, or 130 for `SIGINT`).

```mote
// docs: whole
state said = ""

server fn work(job: string): string
  fs.append("jobs.txt", job + "\n")?
  return job

server every 60000
  fs.append("beat.txt", `${now()}\n`)?

// Run once, when the back end is asked to stop: after the calls in flight, before the databases close.
server stop
  fs.append("jobs.txt", "stopped cleanly\n")?
  log.info("goodbye")

action go
  said = work("door")?
button "Go" press=go
text said
```

Detached work is not waited for: [keep what is running in a row](#work-of-its-own),
or make it a [`job fn`](#later-job-fn).

### What the back end is

For a page of an admin's own, the back end's code can ask what it is and
what it stands on:

```mote
// docs: whole
rule staff = exists(Staff, {who: me})

model Staff
  who: id unique

server fn health(): string requires staff
  let info = app.info()?
  let unset = info.settings.filter(s => !s.set).map(s => s.name)
  return `${info.name} ${info.build}, up since ${time.stamp(info.started, "UTC")}; ${info.data.length} databases; not set: ${unset.join(", ")}; mail from ${env("MAIL_FROM")}`

state said = ""
action ask
  said = health()?
button "Health" press=ask
text said
```

| `app.info()` gives | |
|---|---|
| `name`, `build` | The app's name, and the build's: the one [`api.json`](#describing-the-back-end) has. |
| `started`, `bun`, `lines` | When this process started, the Bun it runs on, how many pages hold the open line to it now. |
| `data` | `[{name, bytes}]`: each database (the models', the accounts', any `sql.open` made), with its log. |
| `snapshots` | `none` where [`MOTE_BACKUP`](#snapshots) is unset; else `{folder, every, keep, taken}`, `taken` the last twenty, newest first. |
| `settings` | `[{name, secret, set, value}]`: every `secret("KEY")` and `env("KEY")` the program reads, and every `MOTE_` setting that is set. `value` is a plain setting's own (200 characters of it); **a secret's and a `MOTE_` setting's is never there**, only whether it is set. |
| `shared`, `accounts`, `apps` | Whether the models' database is [shared](#several-apps-one-database), whether the accounts are, and the apps at the database: `[{name, at}]`, `at` when each last started. |

`app.access()` gives what [`mote check --access
--json`](#who-may-do-what) prints for the program, as a value; the build
keeps the report in the back end only where the program says `app.access()`.
Both can fail, and both are the back end's alone (`H161` in a page; no call
of either name is answered): who may read them is the `requires` of the
`server fn` that does.

## Guarding a call

What stands at a call's door, before any of its body runs: who may call it
(`requires`), and how often (`limit`). Both are written on the fn's own
line, and both are the runtime's to enforce.

### Rules

A `rule` is a test with a name. It is written in the language a model's
rules already use ([models.md](models.md#rules)), and both a model's line
and a `server fn`'s `requires` may name it, so that "who is a member" is
said once.

```mote
// docs: whole
rule member(channel: id) = exists(Member, {channel: channel, who: me})
rule admin = exists(Member, {who: me, role: "admin"})

model Member
  channel: string
  who: id = me
  role: string = "member"
  read if who == me || admin
  add if me != none

model Message
  channel: string
  from: id = me
  text: string
  read, add if member(channel)
  remove if from == me || admin

shape Post
  channel: string
  text: string

// Only an admin who is in the channel empties it.
server fn purge(channel: id): number requires admin && member(channel)
  return Message.del({channel})?

server fn post(p: Post): string requires member(p.channel)
  return (Message.as(me).add({channel: p.channel, text: p.text})?).id

// Open to anyone who reaches the back end, and says so.
server fn status(): string requires anyone
  return "up"

server live fn count(channel: id): number requires member(channel)
  return Message.count({channel})?

server route GET "/export/:channel"(req) requires member(channel)
  return {text: (Message.find({channel: req.params.channel})?).map(m => m.text).join("\n")}

state channel = "den"
state said = ""
live messages: Message[] = Message.find({channel}) else []

action empty
  said = `${purge(channel) else err => (err.kind == "refused" ? "Only an admin does that." : err)}`

column gap=8 padding=16
  for m in messages key=m.id
    text m.text
  button "Empty the channel" press=empty
  text said
```

- **`rule name(params) = test`**, at the top level. A parameter is an `id`,
  a `string`, a `number` (`int`, `time`) or a `bool`: hand a rule the id,
  not the row. The test is what a model's rule may say: its parameters,
  `me`, `me.email` and `setting("KEY")` ([below](#a-rule-that-reads-a-setting)),
  values written out, `==` `!=` `&&` `||` `!`, `x in [..]`,
  `exists(Model, {field: value})`, `signedIn`, and other rules. A rule may
  not lead back to itself (`H130`).
- **In a model's line** a rule is handed the row's fields
  (`read if member(channel)`), and is then exactly the test written in its
  place: the same SQL, the same `live` values kept current, the same reading
  by [`mote check --access`](#who-may-do-what), which shows the rule's name
  and what it stands for. Where a model has a field of a rule's name
  (`admin: bool`), the bare word is the field; `admin()` is always the rule.
- **`requires` takes a test** of rules and `signedIn`, joined with `&&`,
  `||`, `!` and brackets, over the fn's own parameters: one that is an id, a
  text, a number or a bool, or such a field of one that is a shape
  (`member(p.channel)`). Anything else is refused when compiled (`H132`),
  with the fix: pass the id as its own parameter. A route's test reads the
  `:name` parts of its path, as text (`member(channel)`, or
  `member(req.params.channel)`).
- **When it is asked**: after the arguments have been checked against their
  types (an `id` is a text there: a record or a list where one belongs is
  `400` before any rule sees it), and before the body. For a `live` value,
  again at every run, as `requires signedIn` is: someone who stops being a
  member stops being sent the value. (A `live` read of a model whose line
  names a rule is kept [row by row](models.md#what-a-write-sends-a-page) as
  one whose test is written out: each row goes through the rule for each
  reader before it is sent.)
- **The order at the door**, for a call: the call is there (`404`); who is
  calling, and whom they act as; where it came from
  ([origins](#the-open-line-origins-and-frames), `403`); `requires signedIn`
  (`401`), `requires peer`; the body and its arguments (`400`, `413`);
  `requires` a rule (`403`); then, if the call came under an id it was
  [answered under before](#a-call-is-answered-once), that answer; its
  [`limit`](#limits) (`429`); the fn. So a refusal is never remembered as a
  call's answer (only what the fn gave, and what it refused with `fail`,
  are): a call the rule refused, or the limit did, is asked again each time
  it comes. And a call sent again because its answer was lost is given that
  answer and takes nothing from the limit's bucket: what is counted is each
  call that would run the fn.
- **What the caller is told.** A test that reads `me` (itself, or in a rule
  it names) asks for a session first: nobody signed in is `401`, "sign in
  first", kind `signin`. Signed in and the rule says no: `403`, "you may not
  do that", kind `refused`. It does not say which rule, or why.
- **Once in a call.** A rule's answer for given values is worked out once in
  a call, however many tests of that call name it.
- **`requires anyone`** says a fn is open to whoever reaches the back end,
  on purpose. It stands alone, as `requires peer` does (`H131`).
- **`requires signedIn`** is the test that someone is signed in; it may be
  joined with rules like any other (`requires signedIn && !muted`).
- **About the call**, in `requires` only (`H295` in a rule, which a model's
  line reads with no call): `secondFactor(minutes)` (a session that showed a
  second factor that recently; `secondFactor` alone, at all:
  [second-factor.md](second-factor.md)), `scope("orders:read")` (a session,
  or an API key or token that holds the scope) and `apiCall` (a key or a
  token, not a session: [jwt.md](jwt.md)). A refused `secondFactor` is the
  kind `"second"`, for the page to ask for it.
  [`requires peer`](#another-back-end) stands alone.

**A `server fn` that says nothing.** Where a program signs people in, a
`server fn` or `server live fn` with no `requires` answers anyone, signed in
or not, which is seldom what was meant. It is a warning for now, and will be
an error:

```text
app.mote:56:8: warning[H134]: `promote` has no `requires`: anyone who reaches the back end may call it,
signed in or not (say who may: `requires signedIn` (or a rule: `requires admin`), `requires anyone` if it
is meant to be open, or `requires peer` for a fn only other back ends call. This will be an error)
```

`mote check` says each; `mote build` and `mote dev` say them in one line.
Nothing is refused and the exit code is 0, unless `mote check --strict` is
asked, which makes them errors ([cli.md](cli.md#mote-check)).

A rule is not the whole of a check that needs more than a row: what depends
on the arguments' contents, on the time, or on another service is still an
`if` in the body.

#### A rule that reads a setting

Who is an admin is often a list of addresses the back end is started with,
not rows. A test may read the signed-in account's address and a setting:

```mote
// docs: whole
rule admin = me.email in setting.list("SHOP_ADMINS")
rule open = setting("SHOP_MODE") == "open"

model Note
  text: string
  owner: id = me
  read if owner == me || admin
  add if me != none
  change, remove if admin

server fn wipe(): number requires admin
  return Note.del({})?

server fn hours(): string requires open || admin
  return "9 to 5"

text "Notes"
```

- **`me.email`**: the address of whoever is signed in (of whom an admin
  [acts as](#acting-as-someone), while they do), or none: for nobody, and
  for an account that [has no address](#a-sign-in-of-the-programs-own). Accounts keep
  addresses in lower case (`auth.signUp("Ada@Shop.example", …)` is
  `ada@shop.example`), so `me.email` always is: an address written out
  against it with a capital in it would never match, and is refused
  (`H163`, with the address in lower case as the fix).
- **`setting("KEY")`**: the setting's text, "" when it is not set.
  **`setting.list("KEY")`**, after `in`: its items, split at commas, each
  trimmed, the empty ones left out (`SHOP_ADMINS="ada@shop.example,
  Bo@Shop.example"` is two). Compared with `me.email`, a setting is taken in
  lower case, as the addresses are.
- **Read once, as the back end starts**, and the same for the life of the
  process: a rule is then the same test from its first call to its last, a
  `live` value's rows are sent by the same test they were checked by, and
  the answer of a rule is worked out once in a call as before. A change to
  the setting needs a restart. Each one is listed in `.env.example` and in
  `api.json`'s `env`, with the settings `env("KEY")` reads.
- **In SQL** `me.email` and a setting are values of the call, bound as
  parameters, as `me` is: `read if admin` above is `WHERE (? IN (?, ?))` for
  a find, and is worked out from the row itself for a row a write sends to
  a page ([row by row](models.md#what-a-write-sends-a-page)).
- **Not a secret.** `secret("KEY")` in a rule is refused (`H163`): a rule's
  text is printed by [`mote check --access`](#who-may-do-what) and kept in
  `api.json`, and a secret is shown nowhere. A test that needs one is the
  body of a `server fn`. `env("KEY")` in a rule is refused too, with
  `setting("KEY")` as the fix: a rule reads what it reads once.
- `mote check --access` says it in words: `= whoever's address is in the
  setting SHOP_ADMINS`.

### Limits

```mote
// docs: whole
state said = ""
state email = ""

// By who is signed in; for someone who is not, by their address.
server fn search(q: string): string requires anyone limit 30 per minute
  return `nothing for ${q}`

// By what it is for: one address is sent two links an hour, whoever asks.
server fn sendLink(to: string): string requires anyone limit 2 per hour by to
  return "If that address has an account, a link is on its way."

server route POST "/hooks/:token"(req) limit 60 per minute by token
  return {json: {ok: true}}

action ask
  said = sendLink(email) else err => (err.kind == "limited" ? `Try again in ${err.data.retryAfter} seconds.` : err)

column gap=8 padding=16
  input value=email type=email
  button "Send me a link" press=ask
  text said
```

- **`limit 5 per minute`** after a fn's `requires` (or its type, when it has
  none), and on a `server route`: also `per second`, `per hour`, `per day`.
  Then, if wanted, what it is counted by: **`by me`** (who is signed in;
  a caller who is not, by their address),
  **`by ip`** (the caller's address), or **`by` a parameter** (an id, a
  text, a number or a bool; for a route, a `:name` of its path). Unsaid, it
  is by who is signed in, and by address for someone who is not.
- **Over the limit**: `429`, kind `limited`, "too many tries: wait 20 seconds
  and try again". `err.data.retryAfter` is the seconds to wait, and the
  answer's `retry-after` header says the same. A call that the rule refused
  was not counted. The page's runtime tries a call that was limited once
  more by itself, when the wait named is two seconds or less; a longer wait
  is the program's to show (`err.data.retryAfter`). On a `server live fn` the limit is on calls of it: a
  `live` value kept on it is not counted (the line has
  [bounds of its own](#the-open-line-origins-and-frames)).
- It is a bucket of that many calls which fills again evenly (`5 per
  minute`: five at once, then one every twelve seconds), kept in the
  process's memory. **Several back ends each keep their own**: two at one
  database let through twice as many, and a restart empties them; except
  with the models in Postgres, where the counts are the database's, one for
  them all ([accounts and limits in Postgres](#accounts-and-limits-in-postgres)).
- **Signing in is limited with nothing written.** `auth.signIn`,
  `auth.signUp` and `auth.changePassword` take 10 tries a minute for one
  email and 30 from one address; more is `429` before any password is looked
  at, so that guessing is slow. `MOTE_AUTH_LIMIT=20` is another number for
  one email (an address has three times it); `MOTE_AUTH_LIMIT=off` is none.
  A sign-in that failed is a line of the [log](#logs) at `warn`, the email
  in part (`a…@example.com`), and so is a try that was refused. The limit
  is on tries, right or wrong: someone guessing at an account can hold its
  owner out for as long as they keep guessing, which is the lesser harm.
  **`auth.limit(key)?`** in a `server fn` counts a try at a
  [sign-in of the program's own](#a-sign-in-of-the-programs-own) in the
  same buckets.

**The caller's address** is the socket's own, unless a setting says a proxy
stands in front:

| | The address is |
|---|---|
| `MOTE_PROXY` unset | the socket's. `X-Forwarded-For`, `Forwarded` and the like are not read: anyone can write them. |
| `MOTE_PROXY=1` | what the proxy wrote: the last entry of `X-Forwarded-For`. What a caller put in that header stands before it, and is not read. |
| `MOTE_PROXY=2` | the entry before the last (a CDN in front of a proxy), and so on. |

Behind a proxy, set it: unset, every visitor has the proxy's address and
shares one bucket, so that ten sign-ins a minute is the whole site's. The
back end says so once in its log, at `warn`, when a request arrives with
`X-Forwarded-For` and the setting is not there. An IPv6 address is counted
by its first half (`/64`).

**The page's own address**, which the back end writes into the page it
serves for a shared link (`og:url`, `og:image`, the canonical link;
[markup.md](markup.md#a-shared-link)), is `MOTE_URL` where it is set
(`https://shop.example`), else the request's `Host` and scheme; with
`MOTE_PROXY` set, what the proxy says (`Forwarded`, `X-Forwarded-Host`,
`X-Forwarded-Proto`). Behind a proxy that ends TLS, set one of the two, or
the links say `http://`.

### The open line, origins and frames

- **The open line has bounds**: 500 `live` values a page (one more is
  refused with kind `limited`, the rest go on; `MOTE_LIVE_SUBS`); 50
  messages a second from a page, and ten seconds' worth in one burst, as a
  page sends when it opens its line (more closes the line with code 1008,
  and a line of the log at `warn`; `MOTE_LIVE_RATE`); 1 MB a message (longer
  closes the line with code 1009, "message too big", and a line of the log at
  `warn`; `MOTE_LIVE_MESSAGE`, bytes; one of more than twice that, and 64 KB
  more, is not read at all: Bun closes the line itself, with 1009 under Bun
  1.4 and with no code, 1006, under Bun 1.2, and nothing is logged); 1000 lines held open from
  one address (one more is `429`; `MOTE_LIVE_SOCKETS`).
- **Calls that ride on the cookie come from the app's own pages.** A `POST
  /rpc/…` that carries the session's cookie, a file sent (`POST /file`), and
  every opening of the line: if the request has an `Origin`, its host (and
  port) must be the host the request was sent to
  ([`route.origin`](#what-a-server-fn-can-use): it understands a proxy), or
  the origin one of `MOTE_ORIGINS` (with commas between). `http` against
  `https` is not compared: a proxy that ends TLS and does not say so leaves
  the back end believing it was reached over http, and the same host is the
  app's own page either way. Otherwise `403`, kind `refused`, and one line
  of the log at `debug`; the first such refusal is a line at `warn`, with
  both origins and what to set, so that a back end behind a proxy that
  changes the host is seen to be refusing its own pages. A
  request with no `Origin` (a script, another back end) passes, as does one
  with no cookie: nothing rides on it. The cookie's `SameSite=Lax` already
  keeps other sites' requests from carrying it; this is a second lock. A
  [`requires peer`](#another-back-end) fn and the program's
  [routes](#routes) are not checked: neither trusts a cookie (a route that
  does checks `req.header("origin")` itself). Under `mote dev` the page and
  the back end are on two ports of one host, and the host's name is what
  is compared.
- **The page is not shown inside another site's frame**: it is sent with
  `content-security-policy: frame-ancestors 'self'`: a page of the app's own
  origin may show it in a frame (as it could before there was a header), and
  no other site's may. `MOTE_FRAME=none` is nobody at all; `MOTE_FRAME=any`
  takes the header away; `MOTE_FRAME="https://a.example https://b.example"`
  names who may. No wider content security policy is sent: see
  [pitfalls](#pitfalls).

## Secrets

```mote
// docs: whole
state said = ""

server fn pay(order: string, cents: number): string requires signedIn
  let key = secret("PAY_KEY")
  log.info("paying", {order, key})
  let answer = net.send("POST", env("PAY_URL"), {headers: {authorization: `Bearer ${key}`}, body: {order, cents}})?
  return answer.ok ? "paid" : "refused"

action buy
  said = pay("o1", 1200)?
button "Pay" press=buy
text `${said}${failure(buy) ?? ""}`
```

| | `env("KEY")` | `secret("KEY")` |
|---|---|---|
| Unset | `""` | the back end does not start |
| In the [log](#logs) | as it is | `[secret]` |
| The key | any text, worked out or written | written out (`H135`) |
| May be unset | always | with `secret("KEY", "")` |

- **The back end does not start without its secrets.** It says which are
  not set, all of them at once, on standard error, and ends with status 1:

  ```text
  mote: this back end does not start without its secrets, and 2 are not set: PAY_KEY, HOOK_KEY. Set each
  where the back end runs (an environment variable; `.env.example` beside the build lists them). A setting
  that may be left unset is read with `env`, not `secret`.
  ```

  `mote build` lists them (`it does not start without its secrets: PAY_KEY`),
  `dist/.env.example` has them first, marked required, and
  [`api.json`](#describing-the-back-end) has them as `secrets`.
- **`secret("KEY", "")` is one that may be left unset**: `""` then, and the
  back end starts without it; set, it is hidden from the log like any other.
  For a key the program can do without (keys of its own beside a cloud
  role's, a provider's key beside another provider that signs its own way).
  `""` is the only second argument (`H135`). It is listed among the settings
  that may be unset in `.env.example`, and in a test it is `""` unless the
  test gives it.
- **It is never written to the log**: wherever its value stands in a line
  (the message, a field, inside a longer text) it reads `[secret]`. So are
  the runtime's own: `MOTE_PEER_SECRET`, `MOTE_TURN_SECRET`,
  `MOTE_TURN_PASSWORD`. A value of fewer than 6 characters is let be (it
  would blank half of every line): a secret is longer than that. What a
  program read with `env` is a plain setting and is written as it is; a
  secret that arrived another way (in a row, in a request) is the program's
  to keep out.
- **It does not leave the back end**, as far as one fn shows: returning it
  from a `server fn`, handing it to `emit` or `emitTo`, writing it into a
  model's row, or putting it in `fail`'s words is refused when compiled
  (`H136`). The value is followed through the `let`s of the fn that read it
  and the text made from it, not into the fns that fn calls: it is a best
  effort, and says so. What was made *with* it (a signature, another
  service's answer) is not it.

## Acting as someone

Whoever supports an app's users needs to see what one of them sees.
`auth.as(userId)` makes the caller that person, in this app, until they end
it: every rule, every row and every page is as it is for them. Who is really
there is not forgotten, and by default nothing can be changed.

```mote
// docs: whole
rule support = exists(Staff, {who: me, support: true})

model Staff
  who: id unique
  support: bool = false
  read if who == me

model Note
  by: id = me
  text: string
  read if by == me
  add if me != none

// The program's own record of who looked at whose account. No rule: no page reads it.
model Looked
  by: id
  at: id
  toWrite: bool
  when: time = now

// Who may is this fn's `requires`: without one it does not compile.
server fn lookAs(email: string): string requires support
  let them = auth.find(email)?
  if them == none return fail("There is no such account.")?
  Looked.add({by: (auth.me()?)?.id ?? "", at: them.id, toWrite: false})?
  return (auth.as(them.id)?).email

server fn whoIsHere(): string requires signedIn
  let real = auth.actor()?
  return real == none ? "nobody is acting" : `${real.email} is acting`

state email = ""
state said = ""
live notes: Note[] = Note.find({}) else []

action look
  said = lookAs(email)?

column gap=8 padding=16
  if auth.acting
    text `You see what ${auth.acting?.as?.email ?? ""} sees${auth.acting?.look ? ", and change nothing" : ""}.`
    button "Back to myself" press={auth.asEnd() else none}
  else
    input value=email type=email placeholder="A user's email"
    button "See what they see" press=look
  for n in notes key=n.id
    text n.text
  text (failure(look) ?? said)
```

| | |
|---|---|
| `auth.as(userId)` | Whoever made this call is taken for that person from now on: `{id, email}` of them. Only to look, for 30 minutes. In a `server fn`. |
| `auth.as(userId, {look: false, minutes: 10})` | To act: writes are theirs. `minutes` is how long; the most is `MOTE_AS_MINUTES` (240 unset). |
| `auth.actor()` | On the back end: the real person, `{id, email}`, while they act as someone; `none` otherwise. `auth.me()` and `me` are who they act as. |
| `auth.asEnd()` | Back to one's own session. A page may call it. |
| `auth.acting` | In a page: `none`, or `{as: {id, email}, by: {id, email}, look, until}`. It follows what the back end says. |

All but the last can fail.

- **Who may is the fn's `requires`.** `auth.as` asks nothing of who is
  calling, so it compiles only inside a `server fn` whose `requires` says
  who may, and not `anyone` (`H137`). The back end answers no call named
  `auth.as`: a page cannot begin one except through that fn.
- **`me` is them, everywhere**: a model's rules, `T.as(me)`, `= me` fields,
  `requires`, `emitTo`, the open line (which the page opens again as them).
  That is the point: the page shows what they would see.
- **The caller's own session is kept.** Acting is a second cookie
  (`mote_as`, which scripts cannot read) beside the session's. It counts
  only with the session that began it and only in the app that began it
  (an app is known by its name, `app "Desk"`): another app at
  [the same accounts](#accounts-several-apps-share) sees the real person. Taken alone, copied to another session, or made up, it is
  nothing.
- **Only to look, unless said.** With `look` (the default), every write on
  that session's behalf is refused with `looking only: nothing is changed
  while acting as ada@example.com` (403, kind `refused`): a model's `add`,
  `set`, `del` and the rest, from the page or from a `server fn` (the
  engine refuses, so the fn's own checks are not relied on); a file sent;
  `notify.send`, and the page's own `notify` calls that write;
  `auth.setPassword`, `auth.create`, `auth.setEmail`, `auth.setVerified`;
  a [`job fn`](#later-job-fn) queued (work for later is
  something changed), `jobs.cancel` and `jobs.retry` (`jobs.list` only
  reads); `files.keep`; a call to [another back end](#another-back-end)
  declared `as me` (the other side is told who the call is made as, and not
  that someone else is really there, so it could not refuse its own
  writes). A `server fn` still runs, and meets the refusal where
  it writes. In the page, a model's write does not
  [show at once](models.md#a-write-shows-at-once) while looking only: it
  waits for the back end's word, which is no. Not covered: `sql.run`, `fs`, `net`, `proc`, which are the
  program's own words, and `emit` and `emitTo` (which tell open pages
  something, and keep nothing); a fn that changes things through those asks
  `auth.actor()` itself.
- **Never while acting**, to look or not: `auth.changePassword`,
  `auth.setPassword` on the person acted as, `auth.signOutAll`, signing in
  (`auth.signIn`, `auth.signUp`, `auth.signInAs`), and acting as someone
  else from there.
- **To act** (`look: false`), a job queued `as me` runs later as the person
  acted as; the line of the call that queued it has `actor`, and the job's
  lines carry that call's id. A call to another back end `as me` is made as
  them. What a call made while acting was
  [answered](#a-call-is-answered-once) is remembered apart from what either
  person is answered on a session of their own.
- **It ends** when `auth.asEnd()` is called, when its minutes are up, when
  the real person signs out, and when either of the two is signed out
  everywhere (`auth.signOutAll`, a password set). The real person is then
  themselves again, on the session they had.
- **The page says so.** While this browser acts as someone, a banner stands
  at the top of every page of the app, above everything: `Acting as
  ada@example.com — looking only`, and a button, `End`. It is the
  runtime's, not the program's: it is in no markup, it is put back if it is
  taken out of the page, and its style is written again when changed. It
  takes its colours from the `warn` and `bg` roles. Ending, or the time
  running out, loads the page again as the real person.
- **The log has it**: `acting began` (`as`, `by`, `look`, `minutes`),
  `acting ended`, `acting expired`, and `acting: refused` for each thing
  refused (`what`, `as`, `by`), all at `info`. Every line of a call made
  while acting has `user` (who is acted as) and `actor` (who is there).
- **A record of the program's own** is a model the fn writes before it
  calls `auth.as`, as `Looked` above: after it, the call is the other
  person's, and in looking only it writes nothing. `auth.actor()` is there
  for a hook that records who really made a change
  (`server before Note.add(n)`: `auth.actor()?`).

## Usage

What people do in the program (screens shown, actions run, calls answered,
sign-ins, jobs, and the program's own `track("checkout", {plan})`) can be
gathered by the runtime and handed to the program's own code:

```mote
// docs: whole
app "Shop" usage=on

model Seen
  what: string
  who: string = ""
  at: time = now

// Every five seconds, and once more as the back end stops: what was gathered since.
server on usage(batch)
  for e in batch
    if e.kind == "track" || e.kind == "signup"
      Seen.add({what: e.name, who: e.user ?? ""})?

server fn buy(sku: string): string
  track("bought", {sku})
  return sku

action go
  buy("door")?
button "Buy" press=go
```

- **`app … usage=on`** (or `usage="signed in"`) and at least one **`server
  on usage(batch)`** block: with both, events are gathered; with either
  missing, nothing is, and nothing of it is built. `usage=on` with no block
  is refused (`H151`).
- **`batch`** is a list of `UsageEvent`: `{name, kind, at, user, anon,
  session, route, ms, ok, failKind, props}`. `kind` is `"screen"`,
  `"leave"`, `"action"`, `"failure"`, `"track"` (what a page saw, posted to
  `POST /rpc/usage.send`), `"call"`, `"signin"`, `"signup"`, `"job"` (the
  back end's own). `user` is the session's, never a page's word.
- **`track(name, props?)`** adds an event of the program's own, in a page or
  on the back end; with usage off it is nothing.
- The block runs as nobody; one that fails is logged and the batch is not
  handed over again. It runs at [stopping](#health-and-stopping) after the
  calls and jobs have finished, before `server stop` blocks.

The whole of it (what is gathered and what never is, the limits a page is
held to, and the extension that keeps it and draws the admin panel) is
[usage.md](usage.md).

## Who may do what

A back end has many doors: each model's operations as a page may ask for
them, each `server fn`, each route, the call rooms, and the doors the runtime
keeps itself (`auth.*`, `notify.*`, files). The rules that guard them are
written in many places. `mote check app.mote --access` prints them all in one
table, each rule beside what it admits in words, and ends with a list of what
is worth a look. It only reads: nothing is built, and the exit code is 0 for
any program that compiles.

```mote
// docs: whole
model Member
  id: id = me
  name: string
  read anyone
  add if me != none

model Seat
  room: string
  who: Member = me
  guest: bool = false
  read if who == me
  add if me != none

model Note
  room: string
  by: Member = me
  text: string
  read if exists(Seat, {room: room, who: me})
  add if exists(Seat, {room: room, who: me, guest: false})
  remove if exists(Seat, {room: room, who: me})

model Invite
  room: string
  code: string unique
  read if exists(Seat, {room: room, who: me})

// Whoever holds an invitation's code is seated in its room.
server fn join(code: string): string
  let i = Invite.one({code})?
  if i == none return fail("that invitation is not valid")?
  return Seat.as(me).add({room: i.room})?.room

state room = ""
state text = ""
live notes: Note[] = Note.find({room}) else []

action enter(code: string)
  room = join(code)?

action say
  Note.add({room, text})?
  text = ""

column gap=8 padding=16
  input value=text submit=say placeholder="A note"
  for n in notes key=n.id
    row gap=8
      text n.text flex=1
      button "×" press={Note.del(n.id) else 0}
  button "Join" press=enter("den-4f2a")
  text (failure(enter) ?? failure(say) ?? "") color=danger
```

```text
mote check app.mote --access

Who may do what: app.mote
  4 models · 1 call · 1 open to anyone on the internet · 0 routes · 4 worth a look
  People sign in here: `me` is who is signed in on the call, or none.
  …
Note  (app.mote:14)
  fields  id (key) · room · by (→ Member, = me) · text
  read, remove if exists(Seat, {room: room, who: me})
            = whoever has a `Seat` row (who: me) with room: this row's [not tested here: guest]
  add     if exists(Seat, {room: room, who: me, guest: false})
            = whoever has a `Seat` row (who: me) with room: this row's, guest: false
            a page's add gives any field but: by
  change: closed to the page

Invite  (app.mote:22)
  fields  id (key) · room · code
  read    if exists(Seat, {room: room, who: me})
            = whoever has a `Seat` row (who: me) with room: this row's [not tested here: guest]
  add, change, remove: closed to the page
  read by    join

CALLS  (POST /rpc/<name>; a `server fn` reads and writes models with no rule asked, unless marked `as me`)
  join(code: string): string   no requires: OPEN TO ANYONE ON THE INTERNET   (app.mote:28)
      writes Seat (as me) · reads Invite · 1 `fail` · asks who is calling (auth.me)

THE RUNTIME'S OWN DOORS
  POST /rpc/<Model>.<operation>
      the models above: each operation under its rule, a closed one not there (404)
  auth.signUp(email, password) · auth.signIn(email, password) · auth.signOut() · auth.me()
      anyone: whoever reaches the back end may make an account, and sign in to one
  …
WORTH A LOOK (4)
  Facts about the rules, set side by side; none is a verdict. Whether a rule is the right one is yours to
  say.
  1. `Invite.code` is sent to everyone who may read the row
     read `if exists(Seat, {room: room, who: me})` (app.mote:25)
       = whoever has a `Seat` row (who: me) with room: this row's [not tested here: guest]
     `join` finds the `Invite` row by `code` alone, from a value the caller sends: whoever knows it is taken
     at its word
     no page code of this program reads a `.code`: `hidden` would keep it from every page
  2. `exists(Seat, {who: me, …})` alone decides some writes, and not others
     it is all that is asked of who, for: Note.remove
     elsewhere the same test comes with more:
       the same row with guest: false: Note.add
     so the first group never asks about `Seat.guest`: whoever has such a `Seat` row passes, whatever it
     says
     nor about who made the row, which it says (`Note.by`): one such person may change or remove another's
  3. 1 `server fn` with no `requires`, in a program where people sign in
     these ask who is calling in their own body (`auth.me`, `T.as(me)`): `join` (app.mote:28)
     each answers whoever reaches the back end, signed in or not; `requires signedIn` (or a rule: `requires
     admin`) on the line refuses the rest at the door, and `requires anyone` says it is meant to be open
  4. open to a page by a rule, and asked for by no page code of this program
     Member: add · Invite: read
     (an agent, a script or another client may still ask: the rule is the door)
```

Three of those four are mistakes in the example, each written the way they
are usually made: every seat in a room, a guest's too, reads its invitations'
codes, and a code is all `join` asks for; a guest may not add a note and may
remove anyone's; and `join` answers people who are not signed in. The table
does not say they are mistakes. It says what the rules admit, and a person
who knows what was meant sees the difference in a minute.

**The table.**

- **A model**: its fields, with what a page is never given or never gives
  (`hidden`, `= me`, `private`, a `file`'s address); each operation's rule
  as written, and under it `=` who that admits; what is closed; its hooks
  (and whether a `before` hook can refuse); and which of the back end's own
  code writes and reads it, where no rule is asked.
- **Reading a rule**: `anyone, signed in or not` · `anyone signed in`
  (`me != none`) · `the row's own owner` (`owner == me`) · `the owner of the
  row's channel` (`channel.owner == me`) · `whoever has a Member row (user:
  me) with workspace: this row's, role: "owner" or "admin"` (an `exists`
  that names `me`; two that differ in one written-out value are read as
  one) · `when …` for what is asked of the row and not of the person
  (`!archived`, an `exists` with no `me` in it). Alternatives (`||`) are a
  line each, under `or`.
- **`[not tested here: guest, role]`** after an `exists`: fields of that
  model that some other rule of the program does test against a value, and
  this one leaves out. Nothing is guessed about what was meant: it is the
  list of what this test does not ask.
- **A rule**: under `RULES`, each [`rule`](#rules) as declared, and what
  names it. A model's line or a `requires` that names one shows it as
  written and, under `written out:`, with every rule replaced by its test;
  what it admits is read from that.
- **A call**: its parameters, its `requires` and `limit` (a `server fn`
  with no `requires`, in a program where people sign in, is marked `OPEN TO
  ANYONE ON THE INTERNET`; `requires anyone` is said as what it is; the
  second line of the report counts both, and says how many are open by that
  word), and
  the models it writes and reads, followed through the
  plain fns it calls. `(as me)` marks an operation asked with
  `T.as(me)`, which is under the rules; the rest are not. Then its `fail`s,
  what it sends out (`net.send`, `notify.send`, `emit`, `proc.run`,
  `sql.run`, a call to another back end) and whether its body asks who is
  calling (`auth.me`).
- **Routes**, the **call rooms**' guard, `server start` and `server every`
  (no door, but they write), and **the runtime's own doors**, so that the
  list is every way in.

**Worth a look** is a list of facts, never a verdict, and each kind is
there because it is how a rule is usually written too open:

| What is said | Why it is worth reading |
|---|---|
| a page may write a model directly, past the `server fn` that writes it | the rule opens `add`, `change` or `remove` to a page, no page code of the program uses it, and a `server fn` does that write with checks and other writes around it: whoever sends the model's own call skips them |
| a field is sent to everyone who may read the row | a `server fn` or a route finds the row by that field alone, from a value the caller sends (an invitation's code), or its name says a secret (`token`, `secret`, `password`, `apiKey`); and those who may read the row are more than those who may write it |
| a test of membership alone decides some writes, and not others | `exists(Seat, {who: me, …})` is all that is asked for one write, while other rules add `guest: false`, a role, or a second row: the first group never asks |
| more people may change or remove a row than may add one | |
| a rule passes for anyone, or can never pass | `anyone` on a write; tests that cannot hold together |
| `server fn`s with no `requires`, where people sign in | apart: those that never ask who is calling, those that do in their body, those that take a parameter named as a secret |
| a route writes models | it assumes no session |
| `emit` reaches every open page, signed in or not | |
| written by a page directly and by `server fn`s too | one line: the fn's checks are not the rule's |
| open to a page by a rule, and asked for by no page code | a door nothing of the program uses |

A list that is all noise is not read, so some things are left out on
purpose: a rule for one's own rows (`remove if user == me`) is never said to
go past a fn; a fn that writes many other models (a seed, a clean-up) is not
taken for a model's keeper; a `key` or a `code` in a field's name says
nothing alone.

**One model or one call**: `mote check app.mote --access Invite` prints
that model's block and what is worth a look about it (`--access join`: that
call). A name that is not there is exit code 2.

**As data**: `--access --json`.

```json
{
  "program": "app.mote",
  "auth": true,
  "open_calls": 1,
  "models": [
    {
      "name": "Note", "at": "app.mote:14", "readonly": false,
      "fields": [{"name": "by", "type": "Member", "marks": ["→ Member", "= me"]}],
      "rules": [
        {
          "op": "add", "fields": [],
          "rule": "if exists(Seat, {room: room, who: me, guest: false})",
          "admits": ["whoever has a `Seat` row (who: me) with room: this row's, guest: false"],
          "at": "app.mote:19", "asked_by_page": true
        }
      ],
      "closed": ["change"], "add_never_gives": ["by"], "hooks": [], "files": [],
      "written_by": [], "read_by": []
    }
  ],
  "local_models": [],
  "calls": [
    {
      "name": "join", "kind": "fn", "requires": null, "open": true,
      "params": [{"name": "code", "type": "string"}], "returns": "string", "at": "app.mote:28",
      "writes": [{"model": "Seat", "op": "add", "as_me": true}],
      "reads": [{"model": "Invite", "op": "one", "as_me": false}],
      "fails": 1, "asks_who": true, "effects": [], "reaches": []
    }
  ],
  "externs": [], "routes": [], "rooms": [], "hooks": [], "work": [], "programs": [], "connections": [],
  "runtime": [{"door": "POST /rpc/<Model>.<operation>", "who": "…"}],
  "worth_a_look": [
    {"kind": "secret", "about": ["Invite", "join"], "head": "`Invite.code` is sent to …", "lines": ["…"], "parts": []}
  ]
}
```

- `rules`: one for each operation a rule opens (`change` once for each
  line that names its fields; a `then` adds `then` and `then_admits`;
  `written_out` where the line names a `rule`); `admits` is a line for each
  alternative. At the top level, `rules` is the program's `rule`s: `rule`,
  `test`, `at`, `named_by`.
- A call or a route also has `requires_written_out` and `limit` (each
  `null` when there is none).
- `routes`, `rooms`, `hooks` and `work` (`server start`, `server every`,
  `server at`, a `job fn`, `migrate`)
  have the shape of `calls`: `kind` is `fn`, `live fn`, `route`, `room`,
  `hook`, `start`, `every`, `at`, `job` or `migrate`. `externs`: `name`, `at_address`, `as_me`,
  `called_by`. `programs`: each program the back end may run (`proc.run`,
  `proc.start`), `program` (its name, or `(a program chosen as it runs)`)
  and `run_by`. `connections`: each host and port a back end may connect to
  (`tcp.open`) and each WebSocket it may open (`ws.open`): `to` (as the text
  report writes it) and `opened_by`.
- `worth_a_look`: `kind` is one of `past-a-fn` `secret` `membership`
  `wider-write` `constant` `open-call` `route-writes` `emit` `both-ways`
  `unused`; `about` the models and calls it names; `parts` the operations
  of a look that is a list.

What it cannot say: that a rule is the right one, or what an `if` inside a
`server fn` checks. A fn's `fail`s are counted, not read.

## What this lets a program do

`proc` and `fs.folder` give the back end everything its account on the
machine can do: read and write any file that account can, run any program
it can. Nothing in Mote narrows that; the machine does (run the back end as
an account with only the rights it needs, in a container if what it runs is
not yours).

**Never pass what a page sent into a command or a path unchecked.** A
`server fn`'s arguments are checked against their types, and a `string` is
still any string. A command is a list for this reason: an argument cannot
become a second command, as it could in a shell's line. It can still be an
option the program obeys (`--output=/etc/passwd`, a branch named `-rf`), so
check it against what you expect, or put `--` before it where the program
takes that. A path given to a `folder` cannot leave the folder; which
folder is yours to decide, so take it from `env` or from a row the back end
wrote, not from an argument. And say who may call: `requires signedIn`,
then `auth.me()`.

## What ships where

`mote build app.mote` writes, for a program with a back end:

```text
dist/index.html            the page (and manifest, service worker, icons, assets, public files)
dist/server/main.js        the back end: one module for Bun
dist/server/api.json       the back end described (and, with --api, openapi.json and client.ts)
dist/*.gz                  beside each text file of 1 KB or more, and each battery's .wasm: what the back end sends a browser that takes gzip
dist/Dockerfile            the folder in a container: a named version of Bun, not root, data in /data, a health check
dist/.env.example          every secret("KEY") (required) and env("KEY") the program reads, with where, and the MOTE_* settings it uses
```

The last two are text the compiler composes; nothing is downloaded or run to
make them, and the back end never serves either
([cli.md](cli.md#what-a-build-writes-for-whoever-runs-it)).

and prints what the back end answers and what stayed out of the page:

```text
dist/server/main.js  8291 bytes: the back end, answering price, pay
  described in: api.json (beside it, and never served)
  only on the back end, not in the page: secretPrice
  run it with: bun dist/server/main.js --port 4870
```

## Running it

```sh
bun dist/server/main.js --port 4870
```

serves the page and answers its calls. The port is `--port`, else `PORT`,
else 4870. `MOTE_DATA` names the data folder; `MOTE_SQL` a folder
[several apps keep their models in](#several-apps-one-database); `MOTE_BACKUP` has
[snapshots](#snapshots) of its databases taken; `MOTE_ACCOUNTS` and
`MOTE_COOKIE_DOMAIN` are for [apps that share their accounts](#accounts-several-apps-share).
`MOTE_GZIP=0` stops the back end compressing the answers of calls (it does,
unset, for those over 1,400 characters). `MOTE_AHEAD=0` stops it drawing pages ahead, `MOTE_AHEAD_MS` is how
long a page drawn ahead may take, `MOTE_AHEAD_KEEP` how many seconds a drawing is kept for the next asker, and `MOTE_AHEAD_MB` and `MOTE_AHEAD_TURNS` when the process that draws is let go for a new one ([`render=ahead`](#a-page-drawn-ahead)). `MOTE_MAX_BODY` is the most a call or a route may be sent (bytes; 16 MB
unset), `MOTE_MAX_FILE` the most a [file](models.md#files) may be (bytes;
100 MB unset). `MOTE_PEER_SECRET` is what
[back ends that call each other](#another-back-end) share. `MOTE_LOG`,
`MOTE_STOP_MS`, `MOTE_BYE_MS` and `MOTE_NET_TIMEOUT` are in [Logs](#logs),
[Health and stopping](#health-and-stopping) and
[above](#requests-to-other-machines-have-a-limit). `MOTE_ROWS=0` and
`MOTE_ONCE_MS` (ten minutes, in ms) is how long the answer to a call's id
is remembered, and `MOTE_ONCE_MOST` (20000) how many are
([a call is answered once](#a-call-is-answered-once)).
`MOTE_ROWS_CHECK=1` are for looking at how `live` lists are kept
([models.md](models.md#what-a-write-sends-a-page)). `MOTE_PROXY`,
`MOTE_AUTH_LIMIT`, `MOTE_ORIGINS`, `MOTE_FRAME` and the `MOTE_LIVE_…` bounds
are in [Limits](#limits) and [after them](#the-open-line-origins-and-frames);
`MOTE_AS_MINUTES` in [Acting as someone](#acting-as-someone). Nothing under `server/`
is ever served, and nothing in the data folder, the accounts' folder, the
shared models' folder or the snapshots' folder, wherever they are; nor
`Dockerfile`, nor any file whose name begins with a dot (`.env`,
`.env.example`), but for what is under `.well-known/`. A path with no file
and no extension gets the page.

How the page's files are sent:

| | |
|---|---|
| A file whose name carries its hash (`assets/logo.1a2b3c4d.png`: every file named with `asset("…")` or as an `image`'s source; and each battery the page can use, `assets/syntax.1a2b3c4d.wasm`, which the page fetches when it first calls it, as `application/wasm`) | `cache-control: public, max-age=31536000, immutable`: a browser or a CDN keeps it and never asks again. A changed file is a new name. |
| Everything else (`index.html`, `sw.js`, the manifest, icons, what is in `public/`) | `cache-control: no-cache`: kept, and asked about each time. |
| The page (`/`, `index.html`, any address in the app) | an `etag` of its contents; a request with that `If-None-Match` is answered `304` with no body. |
| A text file, or a battery's `.wasm`, with a `.gz` beside it | the `.gz`, with `content-encoding: gzip` and the file's own `content-type`, to a request whose `accept-encoding` takes gzip; `vary: accept-encoding` either way. A `.gz` older than its file is not used. |
| `Range: bytes=…` | `206` with that part of the file itself (never of the `.gz`), `416` for a part that is not there. |
| Every answer the back end gives | `x-content-type-options: nosniff`. |
| The page | `content-security-policy: frame-ancestors 'self'` ([`MOTE_FRAME`](#the-open-line-origins-and-frames) says otherwise). With [`policy=strict`](delivery.md#the-strict-policy): the whole policy made from the build, `strict-transport-security` (over https), `referrer-policy: no-referrer`, `cross-origin-opener-policy: same-origin` and `permissions-policy`. |

There is no Brotli: gzip is what the compiler can write with nothing added.

The back end runs on Bun and uses nothing but Bun (`bun:sqlite`,
`Bun.serve`, `Bun.file`, `Bun.password`, `Bun.spawn`).

`mote dev app.mote` runs both: the page on its port, the back end with Bun on
the next port up, started again on every change (so `server start` runs
again, and work that was under way is gone: see
[above](#work-of-its-own)). Calls (`/rpc/…`), files (`/file/…`) and the
program's routes are passed on to it; the open line goes straight to it.
A change is taken whole: while the new back end starts, what is passed on
waits for it (as long as 5 seconds, then `503` with `Retry-After`), and a
build that fails leaves the last good back end answering
([cli.md](cli.md#mote-dev)).

`mote serve dist` serves files only: a page with a back end needs
`bun dist/server/main.js`. (It sends no cache headers and no gzip; like the
back end, it does not serve `Dockerfile` or a file whose name begins with a
dot.)

### The wire

For someone calling the back end from elsewhere, or debugging:

| | |
|---|---|
| A call | `POST /rpc/<name>`, body: the arguments as a JSON list. `x-mote-call: <id>` if the caller has [an id for it](#the-calls-id) |
| An answer | `200 {"v": value}` (and `"w": 1` when a fn of the program's signed someone in or out: the page opens its line again; `"u": 1` when a model's `add` or `set` kept a row its writer may not read). A call sent again under an id it was sent under before is given the answer it was given then ([once](#a-call-is-answered-once)). `x-mote-call` carries the call's id, on a failure too |
| An answer of some length | Over 1,400 characters, to a caller that says `accept-encoding: gzip`, it goes gzipped (`content-encoding: gzip`): a list of rows is about a sixth of itself. Not an answer with bytes in it. `MOTE_GZIP=0` turns it off, for where a proxy in front compresses |
| A failure | `{"e": "why"}` with status 400 (a bad argument), 401 (sign in first), 403 (a rule said no: "you may not do that"; or not from the app's own pages), 404 (no such call), 413 (too large), 429 (called too often: `"d": {"retryAfter": seconds}`, and a `retry-after` header), 422 (`fail`: with `"k"`, its kind, and `"d"`, its data, when it gave them), 500 (a fault: `"e"` is `<name> could not be done (id <id>)`) |
| A call or an answer with bytes in it | `Content-Type: application/x-mote-bytes`, one binary body: 4 bytes, how long the head is (a whole number, the big end first); the head, JSON in UTF-8: `{"j": value, "b": [[path, length]…]}`, where `value` is the arguments' list (or the answer, `{"v": …}`) with `null` where each run of bytes stands, and each `path` is the keys and indexes that lead to one (`[0, "parts", 2]`); then the runs, end to end, in the order of `"b"`. A value with no bytes in it goes as plain JSON, as above |
| A file sent | `POST /file?name=<its name>`, the body the bytes as they are; the answer `{"v": {id, name, type, size, url}}` ([files](models.md#files)) |
| A file asked for | `GET /file/<Model>/<key>/<field>[/<name>]`, with the cookie: the bytes, or 404. `Range` and `If-None-Match` are answered; `?download` makes it a download |
| A route | whatever the program declared: `server route POST "/hooks/:token"` is `POST /hooks/<token>` with any body ([routes](#routes)) |
| A call from another back end | A call, with `x-mote-peer: v1;t=<when, ms>;n=<16 hex digits, used once>;u=<who it is made as, URL-encoded, or nothing>;s=<signature>`. The signature is the HMAC-SHA256, in hex, under the secret, of eight lines joined by `\n`: `v1`, `POST`, the path (`/rpc/<name>`), `t`, `n`, `u`, the `x-mote-call` header (empty when there is none), and the SHA-256 of the body in hex. Anything that does not check out is `404 {"e": "no such call"}` ([another back end](#another-back-end)) |
| The open line | a WebSocket at `/live`: `{t: "sub", id, n, a}` and `{t: "unsub", id}` out (and `{t: "who"}`, answered `{t: "who", v: <the id of who the line speaks for, or null>}`); `{t: "val", id, v}`, `{t: "ev", n, v}`, `{t: "err", id, e, k}` (`k`: the failure's kind; a fault's `e` is `<name> could not be done (id <i>)`) and `{t: "bye", ms}` (the back end is stopping: come back after a random part of `ms`) in |
| A model's read, row by row | only for a `sub` that says `"rows": 1` (a page does): after the first `val`, `{t: "row", id, k, o}`: `k` the name of the model's key, `o` what to do, in order: `[1, row, how]` (have this row; `how` 1: just added, it comes last of rows equal in the order; 2: it was found before and stands where it stood; 0: neither is known) or `[0, key]` (have no row of this key). A reader that cannot place a row sends its `sub` again and is sent the value whole. Without `"rows"`, every value comes whole, as `val` ([models.md](models.md#what-a-write-sends-a-page)) |
| A model's read, a window at a time | a `sub` of `T.find` whose options say `window` (and `wanted`: `[[from, to)…]`, the places wanted; `after` is the page's own mark, and not read), then `{t: "want", id, wanted}` as the page scrolls. Each answer is a `val` whose value is `{"~": [n, step…]}`: `n` the count once the steps are done; a step `[0, n, key name]` (begin again: n places, none held), `[1, at, rows]` (these rows at these places), `[2, at, key]` (a place comes in at `at`, not held), `[3, at, key]` (the place at `at` goes), `[4, at, length]` (these places are let go of), `[5, at, row]` (a place comes in holding this row) ([models.md](models.md#a-long-list-a-window-at-a-time)) |
| Health | `GET /healthz`, `GET /readyz` ([above](#health-and-stopping)) |

## Pitfalls

- **`route.origin` is what the request said.** Behind a proxy that sets the
  forwarded headers it is the address people use. With no proxy, a caller
  can send any `Host` it likes: fine for a link handed back to that same
  caller (an invitation shown on their page), not for one kept or sent to
  someone else (a password reset by mail). For those, read a setting
  (`env("SITE_URL")`) and fall back to `route.origin` only when it is unset.

- **A `server fn` is the only safe place for a secret or a rule.** Anything
  the page uses ships to the browser. A fn used by both sides is in both.
  Check the build's "only on the back end" line.
- **Say who may call, on the fn's line.** `requires signedIn` says someone
  is signed in, not who: a [rule](#rules) says who (`requires admin`), and
  what a rule cannot say is an `if` in the body. The page's state is not
  proof of anything. A `server fn` with no `requires` answers the whole
  internet.
- **Behind a proxy, set `MOTE_PROXY`.** Without it every visitor is counted
  as the proxy's one address, and the limits on signing in are the whole
  site's ([limits](#limits)).
- **There is no content security policy beyond the frame rule.** A Mote
  page is one document with its script and styles in it, and a policy that
  allowed exactly that script would have to name its hash, the workers and
  wasm it starts, and every host its `net` calls may reach, which the
  compiler does not know. Set one at the proxy if the app's hosts are
  known.
- **`secret` for keys, `env` for settings.** Only what `secret` gave is
  kept out of the log.
- **`auth.setPassword` and `auth.signInAs` do what they are told.** The fn
  that calls them is the only check there is: a token it made and kept
  hashed, or a role ([above](#passwords-from-the-programs-own-code)).
- **Behind a proxy, pass `X-Forwarded-Proto`.** It is how the back end
  knows the page came over https, and so marks the cookie `Secure`.
- **The back end keeps no state between calls except what it stores.** Use
  a `model`, `sql` or `fs`. Each call may also run while another is waiting.
- **A model's writes take turns; its reads do not wait for them.** An
  `atomic` block that waits on `net` holds every other write for as long,
  and no read: what a read sees meanwhile is
  [the last state kept](models.md#atomic).
- **Two apps on the same rows are one database, not two that call each
  other**: [`MOTE_SQL`](#several-apps-one-database). A hook runs only in
  the app that wrote; an event is heard only by the program that emitted it.
- **Work for later is a row**, in a model with no rule, taken with `T.take`
  by a `server every`: [a queue the page never sees](models.md#a-queue-the-page-never-sees).
- **A page's text in a command or a path is an attack until checked.** See
  [what this lets a program do](#what-this-lets-a-program-do).
- **A `GET` route that changes something can be set off by any page on the
  web**, as the visitor. See [routes](#routes).
- **Detached work dies with the back end.** Keep what is running in a model
  and begin it again in `server start`.
- **What is in `fail`'s `data` reaches the page as it is.** A model's `hidden`
  is not applied to it.
- **`on failure` is a last resort, not a place to handle a call.** Meet the
  failure where it happens (`else`, `failure(action)`) when the page should
  say something particular.
- **`run.line()` and `repo.text(p)` wait**, like any call that leaves the
  fn: they cannot stand in a `=>`. Loop with `while` or `for`.
- **`changed` matches by leading arguments, compared as JSON.**
  `changed("messages", room)` must pass `room` exactly as the page did.
- **Start the back end where its data should be, or say where.** With no
  `MOTE_DATA` the data folder is `./data` of wherever `bun` was started.
  It is never served, but name a place outside the built folder anyway: a
  new build replaces that folder.
- **A static host cannot answer calls.** `/rpc/…` and `/live` need the Bun
  process on the same origin as the page.
- **A missing argument is checked as `none`**, so it passes only for a `T?`
  parameter.

## In the source

| What | Where |
|---|---|
| Which fns are the back end's, which stay out of the page | `compiler-fl/emit_off.fl`: `find_server` |
| Building `server/main.js`, the type table | `compiler-fl/build.fl`: `finish`; `build_server.fl`: `fn_wire_params` |
| The server, argument checks | `runtime/server/serve.mote`: parts `VAL`, `CTX`, `SRV` |
| `server off fn` workers, `progress`/`cancelled`, `k:` keep-alives | `runtime/server/off.mote`: parts `SOFF`, `SOFFR` |
| `sql`, `fs`, `fs.folder`, `env`, the data folder | `runtime/server/data.mote` |
| `proc` | `runtime/server/proc.mote` |
| Bytes across the door | `runtime/shared/bytes.mote`: part `WB`; `runtime/page/rpc.mote`: `RPC`; `runtime/server/serve.mote`: `VAL` (`y`), `SRV` |
| Files | [models.md](models.md#in-the-source) |
| `extern server fn`, `requires peer` | `compiler-fl/parse.fl` (thread 10), `ty_decl.fl` (`H121`, `H094`), `view.fl` (`PEER(…)`), `emit_expr.fl` ( `H122`); `runtime/server/peer.mote`: part `PEER` (signing, checking, the answer held against its type) |
| `api.json`, `openapi.json`, `client.ts`, `--against` | `compiler-fl/api_desc.fl`; the types in it: `compiler-fl/ty_arena.fl`, `api_type`; `--against` as a whole (the externs here, the models in `model_diff.fl`): `compiler-fl/cli_ops.fl`, `check_against` |
| `rule`, `requires` a test, `limit`, the warning for a fn that says nothing, `secret` leaving, `auth.as` guarded | `compiler-fl/guard.fl` (`plan`, `unguarded`), `guard_checks.fl` (`secrets_leaving`, `acting_guarded`); `runtime/server/guard.mote`: parts `GRD`, `LIM` |
| The caller's address, the origin check, the frame rule | `runtime/server/serve.mote`: part `CTX` (`addressOf`, `originOk`), `SRV` |
| The open line's bounds | `runtime/server/live.mote` (`liveBounds`, `liveTooMuch`) |
| `secret` | `runtime/server/data.mote`: part `SEC`; what the log hides: `runtime/server/log.mote` (`hide`, `masked`) |
| Acting as someone | `runtime/server/auth.mote` (`actAs`, `actingOf`, `looking`, `never`); the engine's door: `runtime/shared/model.mote` (`act`); the banner: `runtime/page/acting.mote` |
| `mote check --access` | `compiler-fl/access_survey.fl`, `access_who.fl`, `access_dnf.fl`, `access_looks.fl`: `survey` (a rule read: `who_of`; compared: `dnf_of`, `dnf_people`, `dnf_within`; `compute_looks`), `text`, `json`; the program kept for it: `build.fl`, `BuildOutput` |
| Routes | `compiler-fl/routes.fl` (what is refused), `compiler-fl/ty_builtins.fl` (`t_request`, `t_response`), `runtime/server/serve.mote`: part `RTE` |
| `server start`, `server every`, `server stop`, `detach` | `compiler-fl/parse.fl` (thread 6, 7, 11; `detach`), `compiler-fl/build_server.fl` (`BG(…)`), `runtime/server/serve.mote`: parts `DET`, `BG` |
| `job fn`, `jobs.…`, `server on jobFailed`, `server at`, `migrate`, `test` | `compiler-fl/c3.fl` (their `thread`s, `server at`'s grammar), `parse_items.fl`, `ty_c3.fl` (`H140`–`H143`), `emit_expr.fl`, `build_server.fl` (`JOBS(…)`, `AT(…)`, `MIG(…)`); `runtime/server/jobs.mote` (`JOB`), `at.mote` (`AT`), `migrate.mote` (`MIG`), `test.mote` (`TEST`) |
| What waits inside `atomic` (`H144`), and in a `migrate` (`H145`) | `compiler-fl/atomic.fl` |
| The back end's one clock | `runtime/shared/clock.mote`: part `CLK` (`NOW`); `compiler-fl/emit_expr.fl` (`now()`, `Date.now()`) |
| A call answered once; a call sent again | `runtime/server/once.mote`: part `ANS`; `runtime/server/serve.mote` (`SRV`, around the fn); `runtime/server/model.mote`: `modelAnswered` (a write's id kept in its turn, `mote_answered`), `runtime/shared/model.mote`: `modelOp`; `runtime/page/rpc.mote`: part `RPC` (`callOnce`, the tries, `RPCT`); `compiler-fl/build.fl` (`app … timeout=`); `compiler-fl/api_desc.fl` (`client.ts`) |
| The log, the call's id, faults and `server on failure`, stopping | `runtime/server/log.mote`: parts `CID`, `LOG`, `STOP`; `compiler-fl/parse.fl` (thread 10), `emit_expr.fl` (`log.…`, `LOG`, `LOGP`) |
| A failure's kind, `on failure` | `runtime/shared/failure.mote` (`FK`), `runtime/page/actions.mote` (`FH`, `AC`), `runtime/page/rpc.mote` (the kinds of a status); `compiler-fl/ty_builtins.fl` (`t_failure_whole`), `emit_expr.fl` |
| `/healthz`, `/readyz`, cache headers, gzip, ranges | `runtime/server/serve.mote`: part `SRV` (`sendFile`) |
| The default time allowed outbound | `runtime/server/net.mote`: `netTimed`, `NETH` |
| `Dockerfile`, `.env.example`, the `.gz` files | `compiler-fl/ops.fl`, written in `main.fl` |
| Which of a handle's calls wait (`repo.text(p)`, `run.line()`) | `compiler-fl/ty_builtins2.fl`: `call_key`; `ty_core.fl`: `WaitEntry`; read by `emit_scan.fl` |
| Accounts and sessions | `runtime/server/auth.mote` |
| Live values and events, back end | `runtime/server/live.mote` |
| Web Push, notifications | `runtime/server/push.mote` |
| Calls: rooms, `server call`, ICE servers | `runtime/server/rtc.mote` ([calls.md](calls.md)) |
| Calls, live values and events, page | `runtime/page/rpc.mote`: parts `RPC`, `LV` |
| `mote dev` with a back end | `compiler-fl/dev.fl`: `take`, `back`, `pass` |
| Models: the engine, the door, rules, hooks | [models.md](models.md#in-the-source) |
| Recorded behaviour | `tests/server_log`, `tests/failure_kinds`, `tests/stopping`, `tests/static_serve` (the log, failures, stopping, the built app served); `tests/backend3` (with `tests/backend3.real.mjs`: routes, files, bytes, asked by someone hostile), `tests/server`, `tests/live`, `tests/models_server`, `tests/tools` (with `tests/tools.real.mjs`), `tests/accounts` (with `tests/accounts.real.mjs`), `tests/peer_calls` (with `tests/peer_calls.real.mjs`: two back ends, and someone with no secret), `tests/api_described` (with `tests/api_described.real.mjs`: `api.json`, and the client called), `tests/rules`, `tests/limits`, `tests/acting_as` (rules and `requires`; limits, the address, the line, origins, secrets; acting as someone, with a browser), `tests/slick.real.mjs`, `examples/slick` |
