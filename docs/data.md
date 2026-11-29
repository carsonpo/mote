# Data

Keeping and fetching: `persist` and `store`, `db`, `sql`, `fs`, `net`, the
system's clipboard and share sheet, and the calls that work on bytes (`crypto`, `zip`). Also
notifications a page shows by itself. CSV and Excel workbooks are
[tables.md](tables.md). Back to the [map](README.md).

```mote
// docs: whole
shape Post
  id: number
  title: string

state saved: number[] = []
state note = ""

resource posts: Post[] = net.get("posts.json") else []

action restore
  saved = db.get("saved")? ?? []
  note = fs.text("notes/last.txt") else ""

action keep(id: number)
  if saved.includes(id) return
  saved.push(id)
  db.set("saved", saved)?

task
  restore()

column gap=8 padding=16
  for p in posts key=p.id
    row gap=8
      text p.title flex=1
      button (saved.includes(p.id) ? "Kept" : "Keep") press=keep(p.id) disabled=saved.includes(p.id)
  text note color=dim
```

## Mental model

Everything here leaves the page, so **every call can fail** and must be
settled with `else` or `?` ([language.md](language.md#a-call-that-can-fail)).
None says `async` or `await`: the compiler waits for it. So these calls go
in an action, a fn, a handler, a task or a resource, never in a binding or a
derive (`H082`).

Where each keeps its data, in the page:

| | Kept in | Good for |
|---|---|---|
| `persist`, `store` | `localStorage` | a few small settings; read at once, no waiting |
| `db` | IndexedDB, one store of keys to values | records, lists, bytes |
| `sql` | SQLite, a file per name in the site's private files | anything you would query |
| `fs` | the site's private files (the origin's private file system) | files: text or bytes |
| `local model` | SQLite, the database `app` | rows with a declared schema, read and written with no SQL, that lists follow ([models.md](models.md)) |

All four belong to the browser and the site's address: another browser or
device has its own. Data every device should see belongs on a back end
([back-end.md](back-end.md)), where `sql` and `fs` exist too and keep their
data in the back end's data folder.

`data` below means text or bytes, wherever it appears.

## A file read as the program is built

Data that ships with the program (a catalogue, a price list, the countries
of the world) is a JSON file beside it, and one line:

```text
shape Style
  id: string
  name: string
  price: number
  sizes: string[]

data styles: Style[] from "./styles.json"

for s in styles key=s.id
  text `${s.name}: ${s.price}`
```

- **Read once, when the program is built.** `styles` is what the file
  holds, written out in the page: there is no request for it and nothing to
  wait for or to fail. It is a `derive` of a value written out whole, so a
  `server fn` may name it too ([back-end.md](back-end.md#server-fn)).
- **With a type, it is checked against it**: a row with no `price`, or with
  a text where a number is wanted, is a diagnostic at the `data` line.
  Without one (`data prices from "./prices.json"`), its type is what the
  file holds.
- **It is in every page that names it**, whole. A megabyte of JSON is a
  megabyte of page: for that, keep it on the back end (`fs.read` there, or a
  [model](models.md)) and send what a page asks for.
- A file that is not there is `H333`; one that is not JSON, `H334`, at the
  place in the file. The path is from the file that says it.

## persist and store

`state theme = "light" persist` keeps the state in `localStorage` under its
name ([language.md](language.md#state)).

**A `persist` state is kept as soon as it changes**: at the end of the turn
that changed it, before the page does anything else. Nothing waits for the
page to be left, hidden or closed, so a page that a phone closes while its
camera is open comes back with its states as they were (recorded with the
page's process killed right after a press: `tests/room`). Where
`localStorage` is full, or not allowed, the page goes on and says on the
console what it could not keep. It holds some 5 MB in all: pictures go in
`db` or `fs`.

`store.get(k)` · `store.set(k, v)` · `store.remove(k)`: the same storage by
your own keys, values as JSON. `store.get` gives `none` when there is
nothing. These do not wait and cannot fail.

## net

```text
net.get(url)   net.post(url, body)   net.put(url, body)   net.del(url)
net.text(url)  net.bytes(url)
net.send(method, url, options?)      any status is an answer
net.stream(method, url, options?)    the answer's head, then its body as it arrives
net.lookup(host)   net.public(address)      back end only: a name's addresses; whether one is public
net.lookup(host, "MX")                       back end only: its records of one kind, typed (back-end.md#dns-records)
net.pace(host, {per, max})   net.breaker(host, {after, rest})   net.health()   back end only (back-end.md#a-host-paced-and-a-breaker)
```

- JSON in, `json` out. `body` is sent as JSON.
- Any status outside 200 to 299 is a failure; its message is the status and
  what the answer's body said, up to 500 characters
  (`404 Not Found: no such post`).
- An answer with no content (204) gives `none`.
- `net.text(url)` gives the answer as text; `net.bytes(url)` as bytes.
- A last argument `{headers: {…}}` is passed to `fetch` (with any other
  option `fetch` takes).
- `json` takes the type its `let` gives it: `let xs: Post[] = net.get(url)?`.
- Files in `public/` beside the entry ship as they are:
  `net.get("posts.json")`.

`net` works the same in a `server fn` (`runtime/shared/net.mote`), which
has `public: true`, `net.lookup` and `net.public` besides
(`runtime/server/net.mote`).

### net.send

For an API that says things with its status and its headers (a limit, a
refusal with a reason), `net.send` gives the whole answer and fails only
when no answer arrives (nobody there, the line dropped, out of time):

```mote
server fn ask(prompt: string): string
  let a = net.send("POST", "https://api.example.com/v1/answers", {headers: {authorization: `Bearer ${env("API_KEY")}`}, body: {prompt}, timeout: 30000})?
  if a.status == 429 fail(`busy: try again in ${a.headers["retry-after"]} s`)?
  if !a.ok fail(`${a.status}: ${a.text}`)?
  return a.json.answer
```

| | |
|---|---|
| `a.status` `a.ok` | The status, and whether it is 200 to 299. |
| `a.url` | Where the answer came from: the address asked, or the last one a redirect led to. |
| `a.location` | For a 3xx, the whole address it points at (its `location` header, made whole against `a.url`); else `""`. |
| `a.headers` | The answer's headers, a record (`json`) with each name in small letters: `a.headers["retry-after"]`. One that was not sent is `none`. |
| `a.text` | The body as text. |
| `a.json` | The body as `json`, when it says it is JSON or begins like JSON; else `none`. |
| `a.bytes` | The body as bytes, with the option `bytes: true` (then `text` is empty). |
| `a.tries` | How many times it was asked: 1, unless `retries` asked again. |
| `a.written` `a.size` | With `to` (below): the bytes written to the file now, and the file's size after. Else 0. |

Options, all optional: `headers` (a record), `body`, `form`, `multipart`,
`auth`, `idempotency`, `retries`, `retryOn`, `retryWait`, `timeout` (milliseconds, for
the whole answer, each try), `bytes`, `max`, `redirect`, and on the back end
`public` and `allow`. A `body` that is text is sent as it is; bytes as they
are; anything else as JSON, and said to be (`content-type:
application/json`, unless `headers` names one).

| Option | |
|---|---|
| `form: {email, items: [{price: "p_1"}]}` | The body as a form (`application/x-www-form-urlencoded`), the way Stripe, Twilio and OAuth token endpoints take one: a record inside is `items[0][price]=p_1`, a list counts from 0, `none` is left out, `true` is the word. `net.form(record)` gives the same text (for a signature over it). |
| `multipart: {file: {data, name, type}, purpose: "x"}` | The body as parts (`multipart/form-data`): each field a text, bytes (a file named for the field), a file `{data, name, type}`, or a list of those. The boundary is made for you, and said in `content-type`. |
| `auth: {bearer: key}` · `auth: {user, password}` | The `authorization` header: `Bearer …`, or `Basic` and the two in base64. |
| `idempotency: key` | The `Idempotency-Key` header, the same on every try: a service that keeps it does the thing once, however often it is asked. |
| `retries: 3` | Asked again, up to 3 more times, when no answer came or the answer was 408, 425, 429, 500, 502, 503 or 504: after what its `retry-after` says (seconds, or a date; or `retry-after-ms`, in milliseconds), else after half a second, one, two, four, eight at most, each give or take a half. `a.tries` says how many were made. A `POST` or `PATCH` is tried again only with an `idempotency` key (or an `idempotency-key` header): written out without one it is refused when compiled (`H290`), else it fails. Each try has its own `timeout`. In a test nothing is waited for. |
| `retryOn: [429, 529]` | The statuses tried again, in place of the ones above. Said with only 429 ("too many requests") and 529 ("overloaded"), answers that say nothing was done, a `POST` needs no `idempotency` key (`H290` is not said), and one that got no answer at all is not sent again: what a model's API wants, which keeps no keys and charges for what it did. |
| `retryWait: 60000` | The longest `retry-after` that is waited for (a minute unsaid). Asked to wait longer, the answer that asked is the answer: `a.status` 429, `a.headers["retry-after"]`. How these go with a host's pace and breaker: [back-end.md](back-end.md#a-host-paced-and-a-breaker). |
| `http2: true` | Back end only. Over HTTP/2, for a service that speaks nothing else (Apple's push service): Bun's `fetch` speaks HTTP/1.1 only (Bun 1.2), so the request goes over `node:http2`, one connection kept for each origin and used again. `https` addresses only. In a test it is `fetch`'s, so `given net` answers it. |

Only one of `body`, `form` and `multipart`. With `net.stream`, `retries` is
about the answer beginning: once its body is coming, it is not asked again.

| Option | |
|---|---|
| `redirect: "follow"` | Unsaid. A 3xx is followed (ten steps at most with `public`, else as `fetch` does), and `a.url` says where it ended. |
| `redirect: "manual"` | The 3xx is the answer: `a.status` 302, `a.location` where it points. (In a page the browser hides a redirect it did not follow: `a.status` is 0. Use it on the back end.) |
| `redirect: "error"` | A 3xx is a failure. |
| `max: 1000000` | The most bytes of body taken; a longer answer is let go of and is a failure. |
| `public: true` | Back end only. Refuses any address that is not of the open internet, at every step. Below. |
| `to: {path, folder, resume}` | Back end only. The answer (200 to 299) is written to a file as it arrives, never held whole: [below](#to-and-from-files). |
| `body: {file, folder, from, length, type}` | Back end only. A file, or `length` bytes of it from `from`, is the body, read from the disk as it is sent: [below](#to-and-from-files). |
| `allow: ["wiki.corp", "*.corp", "10.1.0.0/16"]` | With `public`: hosts (a name, `*.` and a name's ending), addresses and IPv4 networks let through all the same. |

#### To and from files

On the back end a request can send a file and write its answer to one,
neither held in memory whole: a download of gigabytes, an export sent to a
store, an upload in pieces.

```mote
// The night's export, sent in pieces of 8 MB (a service that takes parts by their offset).
server fn sendExport(url: string): number
  let info = fs.info("exports/night.csv")?
  let from = 0
  while from < info.size
    let a = net.send("PUT", url, {body: {file: "exports/night.csv", from, length: 8000000}, headers: {"content-range": `bytes ${from}-${Math.min(info.size, from + 8000000) - 1}/${info.size}`}, timeout: 120000})?
    if !a.ok fail(`the store said ${a.status}: ${a.text}`)?
    from += 8000000
  return info.size

// A large file fetched, and picked up where it broke off when asked again.
server fn fetchVideo(url: string): number
  let a = net.send("GET", url, {to: {path: "videos/raw.mp4", resume: true}})?
  if !a.ok fail(`${a.status}: ${a.text}`)?
  return a.size
```

- **`to: {path, folder, resume}`**: an answer of 200 to 299 is written to
  `path` in the data folder (or in `folder`, a [`fs.folder`](back-end.md#folders)
  handle) a piece at a time as it arrives; `a.text` is `""`, `a.written`
  the bytes written, `a.size` the file's size after. Any other answer is
  read as text, as always, and no file is written.
- A transfer that breaks off leaves **nothing** at `path` (it is written
  beside and moved into place when whole), and fails. With **`resume:
  true`** what came is kept, and the next send asks for the rest
  (`Range: bytes=<size>-`): a 206 that goes on from where the file ends is
  added to it, a 200 is written over it, a 416 (nothing more) leaves it as
  it is. An answer longer or shorter than its `content-length` said is a
  failure, and a resumed file is cut back to where it was.
- With `to`, `timeout` is how long the answer takes to begin; unsaid, the
  file arrives as long as it takes. `max` is the most bytes written.
- **`body: {file, folder, from, length, type}`**: the file, or `length`
  bytes of it from `from`, sent as the body with its `content-length`, read
  from the disk as it goes, and opened again for each of `retries`. `type`
  is its `content-type` (`application/octet-stream` unsaid). A file that is
  not there fails as `"missing"`, a `from` past its end as `"invalid"`. Only
  a body written out with `file` and nothing a file does not take is a file:
  `{file: "a", name: "b"}` is JSON, and so is `{file: {display_name}}`,
  whose `file` is a record and no path.
- In a page both are refused when compiled (`H320`): a page has no files of
  the machine's.
- What Mote's own code holds is one piece of the answer at a time (64 KB
  from a file). Bun's `fetch` may read ahead of that when the network is
  faster than the disk, and gives memory back when it collects: a download
  of 256 MB was measured, in Bun 1.2.20, at between 60 and 400 MB more of
  the process at its peak. For files much larger than the machine's memory,
  test on the machine first.

Tested in `tests/files/app.mote` (`mote test`) and against a stand-in file
service: 256 MB written as it arrives, a slow answer seen on the disk before
it ends, one broken off and resumed, one broken off and not resumed, a file
and a part of one sent (`tests/all.sh real_netfiles`,
`tests/files_standin.mjs`). Source: `runtime/server/net.mote` (part `NFL`).

#### An address a person gave

A `server fn` that fetches what a person typed (a link's preview, a
webhook, a picture by its address) can be pointed at the back end's own
network: `http://localhost:8080/admin`, `http://169.254.169.254/` (a
cloud's keys), a public page that redirects there, or a name that answers
a public address when it is checked and a private one when it is fetched.
`public: true` closes all four:

```mote
server fn preview(url: string): string
  let a = net.send("GET", url, {public: true, timeout: 5000, max: 500000}) else err => fail("that link cannot be read")?
  if !a.ok fail(`the link answered ${a.status}`)?
  return a.text.slice(0, 2000)
```

With it the back end leads the request itself, one step at a time. For
each step (the address given, then every redirect) it looks the host's
name up **once**, refuses if any address it got is not public, and
connects **to that very address**: the `Host` header, the name the server
is asked for (SNI) and the name its certificate is checked against are
still the host's. Nothing is looked up a second time, so nothing can
answer the second time differently. Only `http:` and `https:` addresses
are taken, and none with a name and password in it.

Refused as not public: this machine (`127.0.0.0/8`, `::1`, `0.0.0.0/8`,
`::`), private networks (`10/8`, `172.16/12`, `192.168/16`, `fc00::/7`),
link-local (`169.254/16`, `fe80::/10`), carriers' inside (`100.64/10`),
multicast and what is kept back (`224.0.0.0` and above, `ff00::/8`,
`192.0.0.0/24`, `198.18/15`), and an IPv4 address written as an IPv6 one
(`::ffff:10.0.0.1`, NAT64, 6to4, Teredo). An address written oddly
(`http://2130706433/`, `http://0x7f.1/`) is read as the address it is.
The failure says which: `net: wiki.corp is at 10.1.2.3, which is not a
public address: refused`.

After a 303 (and a 301 or 302 to a `POST`) the next step is a `GET` with
no body, as in a browser; `authorization` and `cookie` headers do not
follow to another origin.

`net.lookup(host)` gives a name's addresses (`string[]`; a name with none
is a failure) and `net.public(address)` says whether one is of the open
internet, for a program that wants to decide for itself; both are the
back end's. Checking with them and then fetching by name is the mistake
`public: true` exists to prevent: the name is then looked up twice.

What it leans on: Bun's `fetch` connecting to the address in the URL it
is given and honouring `tls.serverName` and `tls.checkServerIdentity`
(checked against Bun 1.2). If the back end is run behind an outbound
proxy (`HTTPS_PROXY`), it is the proxy that connects, to the address it
is handed.

### net.stream

`net.stream` comes back when the answer has begun, with its status and
headers, and gives the body piece by piece as it arrives: a model's reply
token by token, a long job's log.

```mote
// docs: whole
state prompt = ""
state reply = ""

server fn ask(prompt: string): string requires signedIn
  let me = auth.me()?
  let s = net.stream("POST", "https://api.example.com/v1/answers", {headers: {authorization: `Bearer ${env("API_KEY")}`}, body: {prompt, stream: true}, timeout: 30000})?
  if !s.ok fail(`${s.status}: ${s.rest()?}`)?
  let all = ""
  while true
    let e = s.event()?
    if e == none
      break
    if e.event == "delta"
      all += e.data
      emitTo(me?.id ?? "", "token", e.data)
  return all

on token(piece: string)
  reply += piece

action send
  reply = ""
  ask(prompt)?

column gap=8 padding=16
  input value=prompt submit=send
  text reply
  text (failure(send) ?? "") color=danger
```

| | |
|---|---|
| `s.status` `s.ok` `s.url` `s.headers` | As for `net.send`, there before any of the body. |
| `s.chunk()` | The next piece of the body's text, as it arrived; `none` at the end. |
| `s.chunkBytes()` | The next piece of the body as bytes, as it arrived; `none` at the end. For a stream that is not text: AWS's event stream, audio. Read a stream one way or the other. |
| `s.event()` | The next event of a `text/event-stream`: `{event, data, id}`; `none` at the end. |
| `s.rest()` | All that is left of the body, as text. |
| `s.stop()` | Lets go of the answer: nothing more is read, and the next `chunk()` or `event()` is `none`. |

- `chunk()`, `event()` and `rest()` wait and can fail (the line dropped).
- **An event** is the lines up to a blank one. `event:` names it
  (`"message"` if nothing does), each `data:` line is a line of `data`
  (several are joined with line ends), `id:` is its id (`""` if none). A
  line that begins with `:` is a comment and is skipped; so is a block with
  no `data` and no `event`. `data` is text: `JSON.parse(e.data)` where it is
  JSON.
- `timeout` is for the answer to begin. A stream may go on as long as it
  likes; stop one that has gone quiet with a `server every`, or do not.
- Options: `headers`, `body`, `form`, `multipart`, `auth`, `idempotency`, `retries`, `retryOn`, `retryWait`, `timeout`, `redirect`, and on the back end `public` and `allow`, as for `net.send`.
- A fn takes one as `s: stream`.

Both work in a page as well, under the browser's rules ([pitfalls](#pitfalls)).

## check

What comes from outside (a service's answer, a webhook's body, a file
read, `JSON.parse`) is `json`: it is whatever was sent. `check(value,
Shape)` holds it to a declared shape as the program runs, and is the value
typed, or a failure (kind `"invalid"`) that says where it differs and what
is there:

```mote
// docs: whole
shape Amount
  value: number
  currency: string

shape Charge
  id: string
  amount: Amount
  refunded: bool
  note: string?

server fn charges(): Charge[]
  let a = net.send("GET", "https://api.pay.example/v1/charges", {timeout: 10000})?
  return check(a.json?.data, [Charge])?

action load
  let cs = charges() else []
  log(cs.length)

button "Load" press=load
```

```text
[3].amount.value: a number was wanted, and there is "12"
refunded: yes or no was wanted, and there is none
```

- **What it takes**: a shape's name, a model's (its row), `string`,
  `number`, `bool`, `json`; `[T]` for a list of them; `{field: T, …}` for a
  record written there. A field that is `T?` may be `none` or missing; any
  other must be there. A shape that holds itself is followed as deep as the
  value goes.
- **Fields the shape has not**: `{extra: "keep"}` (unsaid) gives the value
  back as it came; `{extra: "drop"}` a copy without them; `{extra: "refuse"}`
  fails (`colour: the shape has no such field (it has value, currency)`).
- The failure's `data.path` is where (`err.data.path`), for a program that
  says it otherwise. Nothing is changed or turned into something else: `"12"`
  is not a number here.
- On either side, and it does not wait (it can fail: `?` or `else`).

**`schema(Shape)`** is its [JSON Schema](https://json-schema.org) (2020-12)
as a value, for a model service's structured output, a tool's parameters,
or an OpenAPI file: written out when compiled, nothing run. A shape inside
is written out where it stands (one that holds itself, once under `$defs`);
an object allows no field it has not (`additionalProperties: false`); an
optional field is not `required` and may be `null`; comments above a shape
and its fields are `description`s; `schema(fn)` is a fn's parameters.
`schema(Shape, {strict: true})` lists every field as `required`, as
OpenAI's and Anthropic's strict modes ask. The whole of it is
[language.md](language.md#a-shape-as-a-json-schema).

```mote
let tool = {name: "refund", description: "Refund a charge", input_schema: schema(Refund)}
```

Source: `runtime/shared/check.mote` (part `CHK`), `compiler/src/types/outside.rs`
(the shape described, `H318`), `compiler/src/types/schema.rs` (the schema).

## db

```text
db.get(k)   db.set(k, v)   db.del(k)   db.keys()   db.all()
db.persist()   db.persisted()   db.room()        of all the site keeps here
```

IndexedDB, keys to values. Values may be anything the browser can clone:
records, lists, bytes.

- `db.get(k)` gives `json`, or `none` when there is nothing: give it a type
  and a default, `saved = db.get("saved")? ?? []`.
- `db.keys()` is every key (`string[]`); `db.all()` is every `{key, value}`
  at once.
- `db.set` is done when the browser has it: one that there was no room for
  fails.

One store per page, named for the page's path
(`runtime/page/storage.mote`, part `DB`).

### Storage that stays

What a site keeps in a browser (`persist`, `db`, `fs`, `sql`, local models)
the browser may clear by itself when the device runs short of room, and
Safari after some weeks without a visit. It can be asked not to:

```mote
// docs: whole
state kept = false
state room = ""

task
  kept = db.persisted() else false
  let r = db.room() else none
  room = r == none ? "" : `${Math.round(r.left / 1048576)} MB left`

action keep
  kept = db.persist() else false

action save(photo: bytes)
  fs.write("roof.jpg", photo) else err => (err.kind == "full" ? toast("No room left on this phone.") : toast(`${err}`))

column gap=8 padding=16
  if !kept
    button "Keep my photos on this phone" press=keep
  text room color=dim
  button "Save" press=save(bytes.new(1000))
```

| | |
|---|---|
| `db.persist()` | Asks. `true` if the browser agreed (false if it has not said within three seconds). Firefox asks the person; Chrome and Safari decide by themselves, by whether the site is installed, bookmarked or much used, so it is worth asking again later. |
| `db.persisted()` | Whether it has agreed, and nobody is asked. |
| `db.room()` | `{used, left}` in bytes, as the browser says. A figure to go by, no more: every browser rounds it, and Chrome says 10 GB are left whatever the disk holds. |

**A full disk** (or the site's share of it) fails the write with a kind of
its own, `err.kind == "full"`: `fs.write`, `db.set`, `sql`, and a local
model's `add` and `set`. What was there before is still there: a file is
what it was (and a new one is not there), and a statement that did not fit
was not done.

## sql

SQLite itself: version 3.50.4, the SQLite project's own wasm, pinned
(`batteries/sqlite/README.md`), in a worker of its own.

```mote
// docs: whole
shape Row
  id: number
  name: string

state rows: Row[] = []
state said = ""

action seed
  let d = sql.open("shop")?
  sql.run(d, "create table if not exists wood(id integer primary key, name text)")?
  sql.run(d, "insert into wood(name) values (?)", ["oak"])?
  sql.batch(d, [["insert into wood(name) values (?)", ["ash"]], ["update wood set name = upper(name)"]])?
  rows = sql.run(d, "select id, name from wood where id > ?", [0])?
  let file = sql.bytes(d)?
  said = `SQLite ${sql.version()?}, ${file.length} bytes`

column gap=8 padding=16
  button "Seed" press=seed
  for r in rows key=r.id
    text `${r.id}: ${r.name}`
  text said color=dim
  text (failure(seed) ?? "") color=danger
```

| Call | Gives |
|---|---|
| `sql.open("shop")` | The database of that name, a `database`. Kept in the site's private files. |
| `sql.run(d, "select * from t where n > ?", [5])` | Its rows, as records by column name (`json`). Several statements separated by `;` run in turn, each taking as many of the values as it has `?`s, in order; the last rows are given. |
| `sql.batch(d, [["insert into t(a) values (?)", [1]], ["update …"]])` | All of them or none (one transaction). |
| `sql.bytes(d)` | It as a `.sqlite` file's bytes. |
| `sql.load(bytes)` | A database from such a file, in memory. |
| `sql.close(d)` · `sql.version()` | |

- A named database is written to its file after every statement that
  changes it, before the answer comes back (only the pages that changed).
- **The windows of one origin share a named database.** Two tabs that open
  the same name read and write the same rows: the file is one window's at
  a time, and they take it by turns. A window that wants it asks; the one
  that has it writes back what it changed and lets go between two calls (a
  `sql.batch`, and a model's `atomic` block, are one call for this); the
  one that takes it reads the file again if the other wrote to it. A window
  with no other beside it keeps the file and pays nothing. Two windows that
  both write at once each pay a re-read of the database per turn: fine for
  drafts and settings, not for a table two tabs fill at speed. (It rests
  on the browser's Web Locks, `BroadcastChannel` and private files' sync
  handles: Chrome, Edge, and Safari 15.4 and later, Firefox 111 and later.
  Recorded in Chrome by `tests/tabs`, and not yet run in the others; where a browser has no Web Locks, a
  second window's `sql.open` fails as it used to: `` `app` is open in
  another window``.)
- Values go in and come out as numbers, text, `none` and bytes. A record or
  a list is stored as its JSON; a bool as 1 or 0.
- Give the rows a type: `let rows: Row[] = sql.run(…)?`.
- A statement that there is no room for fails with the kind `"full"`
  ([storage that stays](#storage-that-stays)) and leaves the database, in
  memory and on the disk, as it was before it.
- An integer too large for a number (beyond 2^53) comes out as text.
- Several statements in one `sql.run` are cut at each `;` that is not
  inside a string or a comment, and the values are dealt out in order: each
  statement takes as many as it has `?`s. It is the same in the page and on
  the back end. They are not one transaction: for all or none, use
  `sql.batch`.

In a `server fn` the same calls run on Bun's SQLite; a named database is
`<name>.sqlite` in the data folder (`runtime/server/data.mote`, part `SQ`),
kept with a write-ahead log like every database there, and in its
[snapshots](back-end.md#snapshots).

**Before writing tables by hand, see [models.md](models.md).** A `model`
declares the table, gives typed `find`/`add`/`set`/`del` with no SQL, keeps
lists current, and follows a schema as it changes. Models are kept in the
database `app` on each side, so `sql.open("app")` reads their tables for
what a model does not say (a count across tables, `like`).

## fs

```text
fs.text(path)   fs.bytes(path)   fs.write(path, data)   fs.del(path)   fs.list(dir)
fs.append(path, text)   fs.exists(path)   fs.info(path)   fs.entries(dir)
fs.move(from, to)   fs.mkdir(path)   fs.folder(path)       in a server fn only
fs.save(data, name)                 downloads it
fs.pick("image/png,image/jpeg")     a file the user chooses
fs.pickMany("image/*")              several
fs.pickFolder(".txt,.md")           every such file in a folder they choose
fs.pick("image/*", {camera: "back"})          a phone's camera
fs.pickMany("image/*", {read: false})         several, not read yet: fs.bytes(f) reads one
```

- Private files: the page's are in the origin's private file system, which
  the user never sees. Folders on the way are made by `fs.write`.
- `fs.list(dir)` is the names in a folder (`string[]`).
- `fs.save(data, name)` hands the user a file to keep (a download).
- `fs.pick(accept)` opens the file chooser: `{name, path, data: bytes}`, or
  `none` if they choose nothing. `accept` is what an `<input type=file>`
  takes: kinds (`"image/png"`, `"image/*"`) or endings (`".txt"`),
  separated by commas. It may be left out.
- `fs.pickMany(accept)` lets them choose several: a list of the same
  records, empty if they choose none.
- `fs.pickFolder(accept?)` lets them choose a folder: every file in it and
  in the folders inside it that `accept` allows, in the order of their
  paths.
- **`path`** is where a file is from the folder that was chosen
  (`"trip/day1/a.jpg"`); for a lone file it is its name.
- A pick that is begun while another is still open ends the first, with
  nothing chosen.
- Files dropped on the page arrive through the `drop` event, a folder's
  files with their paths; pasted ones through `paste`
  ([events.md](events.md#the-events)).

A file a person sends for others to see (an attachment, a photo) is not
`fs`: it is a model's [`file` field](models.md#files), sent with
`files.upload`, kept by the back end and served by it under the model's
rules.

In a `server fn`, `fs` is files in the data folder; `fs.pick`,
`fs.pickMany`, `fs.pickFolder` and `fs.save` are the page's alone (a picker
there is `H185`).

### The camera

`fs.pick("image/*", {camera: "back"})` opens a phone's camera instead of the
file chooser, `{camera: "front"}` the one that looks at the person. What
comes back is the file the phone made, byte for byte (`img.info(f.data)`
reads its Exif).

- **It is a wish.** A desktop browser ignores it and opens its file chooser;
  so may a phone with no such camera, or one that was told no.
- `"back"` or `"front"` is written there; another word, a value worked out,
  or `camera` on `fs.pickMany` or `fs.pickFolder`, is `H185`.
- Say it in the press itself: after a call that waits, a browser may no
  longer open anything.
- A camera that is left gives `none`. Where the browser says nothing of it,
  that is ten seconds after the page is back in front (a photo may arrive
  well after the page does), or at the next pick, whichever is first.
- A phone may close the page while its camera is open. What is in `persist`
  states is kept ([above](#persist-and-store)); keep there what the page
  needs to go on with.

### Files not read yet

A picker reads every file it was given into memory before it answers: ten
photos of a phone's are 100 MB. With `{read: false}` the files come back
unread, at once, as **picked** files (the type `picked`):

```mote
// docs: whole
state photos: picked[] = []
state notes: string[] = []

action choose
  photos = fs.pickMany("image/*", {read: false})?

action small
  notes = []
  for f in photos
    let im = img.decode(f, {fit: 1600}) else err => none
    notes.push(im == none ? `${f.name} could not be read` : `${f.name}: ${im.width} by ${im.height}`)

column gap=8 padding=16
  button "Choose photos" press=choose
  for f in photos
    text `${f.name}, ${Math.round(f.size / 1024)} KB`
  button "Shrink them" press=small disabled=pending(small)
  for n in notes
    text n color=dim
```

| | |
|---|---|
| `f.name` `f.path` | As for any picked file. |
| `f.size` | In bytes. |
| `f.type` | What the browser takes it to be (`"image/jpeg"`), `""` if it cannot say. |
| `f.modified` | When it was last changed, in milliseconds. |
| `fs.bytes(f)?` `fs.text(f)?` | Its bytes, or its text, read now. Each call reads it again; the page holds only what you keep. |
| `img.decode(f)?` `img.info(f)?` `img.frames(f)?` | Read in the worker: its bytes never come to the page. |
| `files.upload(f)?` | Sent from the disk as it is read, never whole in memory. |

- **Each call fails for its own file**: one that was moved, deleted or
  changed since, or is in a cloud that cannot be reached, says so
  (``fs: `roof.jpg` could not be read``), and the others are unharmed.
- It is a value like another: it can stand in state, in a record or a
  shape (`{photo: f, note: ""}`), in a `for`, and be handed to an `off fn`
  and back. `db.set(k, f)` keeps it, and the file with it.
- It is a hold on a file, not data: a `persist` state, a model's field, or
  a `server fn`'s parameter that has one in it is `H186`. Nor can it be
  written by hand.
- All three pickers take `{read: false}`, and `fs.pick` both it and
  `camera`. `read` is written there (`H185`).
- A drop and a paste hand over files read.

## clipboard

```mote
// docs: whole
state names: string[] = []
state said = ""

action many
  let files = fs.pickMany("image/*")?
  names = files.map(f => f.name)

action folder
  let files = fs.pickFolder(".txt,.md")?
  names = files.map(f => `${f.path} (${f.data.length})`)

action share
  clipboard.put(names.join("\n"))?
  said = "copied"

action read
  said = clipboard.text() else err => `refused: ${err}`

column gap=8 padding=16
  row gap=8
    button "Pictures" press=many
    button "A folder" press=folder
    button "Copy the names" press=share
    button "What is on the clipboard?" press=read
  for n in names
    text n
  text said color=dim
```

| Call | Gives |
|---|---|
| `clipboard.text()` | The words on the system's clipboard; `""` if it holds none. |
| `clipboard.image()` | The picture on it, an `image`, or `none` if it holds none. |
| `clipboard.put(text or picture)` | Puts words, or an `image` (as a PNG), on it. |

- **Each can fail.** The browser decides whether the page may: it wants a
  press or a key just before, may ask the reader, and needs a secure page
  (https or localhost). Settle each call with `else` or `?`.
- `clipboard.put` takes text or an `image`; anything else is refused
  (`H064`). A sheet's picture is `paint.image(sheet)`; a file's is
  `img.decode(bytes)?`.
- `copy(text)` is the one that never waits or fails
  ([language.md](language.md#built-in)).
- A `paste=` handler is told what is pasted and needs nobody's leave
  ([events.md](events.md#the-events)).

Source: `runtime/page/popover.mote`, part `CB`.

## share

The share sheet of the person's phone (or of a desktop that has one), with
the page in it:

```mote
// docs: whole
app "Shop" "Cabinets drawn by you."

state said = ""

action table
  said = share({title: "Oak table", text: "Drawn by Ada", url: route.link("/t/7")})

action photo
  let f = fs.pick("image/*")?
  if f == none return
  said = share({files: [f], title: f.name})

column gap=8 padding=16
  button "Share" press=share()
  button "Share the table" press=table
  button "Share a photo" press=photo
  text said color=dim
```

| Call | Gives |
|---|---|
| `share()` | Opens the share sheet with this page: its title (a route's own, if it says one), its description and its address. |
| `share({title, text, url, files})` | The same, saying any of them itself. `files` are `{name, data}`, as `fs.pick` gives them, where the sheet takes files (else they are left out). |

- **It gives how it went, and never fails**: `"shared"`, `"cancelled"`
  (the person closed the sheet: not a failure, nothing is logged),
  `"copied"` or `"shown"`.
- **With no share sheet** (most desktops), or one that will not take
  this, the address is copied and a toast says so ("Link copied", and the
  address): `"copied"`. With no clipboard either (a page not served over
  https), the toast holds the address to copy by hand: `"shown"`.
- A phone opens the sheet only for a press: call it from a `press=`, or
  an action a press starts, before anything else waits.
- The address of a route that says its own title, description or picture
  is its path (`https://shop.example/pricing`) where the back end serves
  the page, so the preview a chat shows is the route's
  ([markup.md](markup.md#a-shared-link)); otherwise the address as it
  stands (`…/#/pricing`).
- It is the page's: in a `server fn` it is `H173`, as is anything but one
  record of those four fields. A program with a `share` of its own (a
  fn, a state) has its own.

Source: `runtime/page/share.mote`, part `SHR`. Recorded in
`tests/expect/real_share.txt`.

## crypto

| Call | Gives |
|---|---|
| `crypto.hash(data, kind?)` | SHA-256, as hex. `kind` asks for another: `"sha1"`, `"sha256"`, `"sha384"`, `"sha512"`; and `"md5"`, **not for security** (MD5 is broken: anyone can make two inputs of one MD5), only for a protocol that still asks for it (Postgres's `md5` password exchange, an old checksum). Written out where it is asked for: `"md5"` in a value fails. |
| `crypto.hmac(key, data, kind?)` | The HMAC (RFC 2104) of `data` under `key`, as `bytes`: `.hex()` writes it out, `.base64()` too. Key and data are each a text (taken as UTF-8) or bytes; SHA-256 unless `kind` says otherwise. |
| `crypto.equal(a, b)` | Whether two texts, or two byte arrays, are the same: a `bool`. It looks at every byte whatever it finds, so how long it takes tells nobody where they differ (only how long they are). This one cannot fail and does not wait. |
| `crypto.crc32(data)` | The CRC-32 of bytes or of a text (the one zip, gzip and PNG use): a number from 0 to 4294967295. `crypto.crc32("123456789")` is `0xcbf43926`. Cannot fail, does not wait. |
| `crypto.random(n)` | n random bytes, as hex. This one cannot fail and does not wait. |
| `crypto.pbkdf2(password, salt, {iterations, length, kind})` | PBKDF2 (RFC 8018) with an HMAC of SHA-256 (or `kind`), `length` bytes (32 unsaid), as `bytes`. `iterations` must be said: what the other side asks (SCRAM says it), or 600000 for a password kept today. |
| `crypto.hkdf(key, {salt, info, length, kind})` | HKDF (RFC 5869) with an HMAC of SHA-256 (or `kind`): `length` bytes (32 unsaid) from key material, a salt and a label (text or bytes, each optional), as `bytes`. A key for each use from one secret: `crypto.hkdf(secret("MASTER"), {info: "sessions"})`. |
| `crypto.argon2id(password, salt, {memory: 19456, time: 2, parallelism: 1, length: 32})` | The argon2id hash, as hex. The options are optional and those are their defaults (memory in KiB). Mote's own wasm, run in a worker. |

All but `crypto.argon2id` work in a `server fn` too, the same. Sealing a value at
rest (`crypto.seal`, `crypto.open`) is the back end's: it is [below](#signatures-with-a-key-pair), beside its keys.

A secret is compared with `crypto.equal`, never with `==`, which stops at
the first letter that differs and so tells an attacker, by how long it
took, how much of a guess was right. A webhook whose sender signs the body
is checked so:

```mote
server route POST "/hooks/orders"(req)
  let body = req.text()?
  let signed = "sha256=" + crypto.hmac(env("HOOK_SECRET"), body)?.hex()
  if !crypto.equal(req.header("x-signature") ?? "", signed)
    return {status: 401, text: "that signature is not ours"}
  return {status: 200, text: "ok"}
```

`crypto.hash` and `crypto.hmac` with a `kind` that is not one of the four are
refused where it is written out (`H064`), and fail when it is a value.

### Signatures with a key pair

On the back end. `crypto.hmac` is for two parties that share one secret;
these are for a signature anyone holding the public key can check, and for
tokens another service signed.

```mote
// docs: whole
state said = ""

// What a service that signs people in says of someone, as a token (a JWT): taken only
// when one of that service's own keys signed it, and it is for this app, and not over.
server fn whoIs(token: string): string requires anyone limit 20 per minute by ip
  let keys = net.get(env("ISSUER_KEYS_URL"))?
  let claims = crypto.jwt.verify(token, keys, {iss: env("ISSUER"), aud: env("CLIENT_ID")})?
  return `${claims.email ?? claims.sub}`

// A receipt this back end signs, which anyone with its public key can check.
server fn receipt(order: string): string requires signedIn
  let signature = crypto.sign(secret("RECEIPT_KEY"), order, {alg: "ES256"})?
  return `${order}.${signature.hex()}`

server fn receiptHolds(order: string, signature: string): bool requires anyone
  return crypto.verify(env("RECEIPT_PUBLIC_KEY"), order, bytes.hex(signature)?, {alg: "ES256"})?

action ask
  said = receipt("order-17")?
button "Receipt" press=ask
text `${said}${failure(ask) ?? ""}`
```

| Call | Gives |
|---|---|
| `crypto.sign(privateKey, data, {alg})` | The signature of `data` (a text, taken as UTF-8, or bytes), as `bytes`. |
| `crypto.verify(publicKey, data, signature, {alg})` | Whether `signature` (bytes; or text in base64url, as a token carries it) is that key's signature of `data`: a `bool`. |
| `crypto.encrypt(publicKey, data, {alg})` | RSA-OAEP: `data` that only the private key's holder can read, as `bytes`. `alg` is `"RSA-OAEP-256"` (SHA-256), or `"RSA-OAEP"` (SHA-1) where an older service asks for it. It takes a few bytes (a 2048-bit key: 190 with SHA-256): for more, `crypto.seal` the data and encrypt its key. |
| `crypto.decrypt(privateKey, data, {alg})` | The bytes, back; it fails (kind `"invalid"`) with another key or alg, or a changed byte. |
| `crypto.jwt.read(token)` | A token taken apart: `{header, payload, signed, signature}` (`header` and `payload` are `json`; `signed` is the text the signature is of). **Nothing is checked**: whoever made the token wrote every word of it. For looking at one, never for believing it. |
| `crypto.jwt.verify(token, keys, {aud, iss, leeway, algs, maxAge})` | The token's payload (`json`), once its signature is one of `keys`' and its claims hold. Fails otherwise, with why. |
| `crypto.jwt.sign(privateKey, claims, {alg, kid, typ})` | A token this back end signs: the claims as given (say `exp`, `iat`, `iss`, `aud` yourself, or use the [jwt extension](jwt.md)). HS256 takes `{secret: …}` as its key. |
| `crypto.keyPair(alg)` | A new key pair for that alg: `{private, public, kid}`, two JWKs, each with `kid` (the public key's [RFC 7638](https://www.rfc-editor.org/rfc/rfc7638) thumbprint), `alg` and `use: "sig"`. |
| `crypto.thumbprint(jwk)` | A public key's RFC 7638 thumbprint, in base64url. |
| `crypto.cert(pem)` | A certificate (X.509, `-----BEGIN CERTIFICATE-----`) read: `{publicKey, subject, issuer, notBefore, notAfter, serial, sha1, sha256}`. `publicKey` is PEM; `subject` and `issuer` are written as OpenSSL writes them (`C=GB, O=Shop, CN=shop.example`); the two times are ms; `sha1` and `sha256` are the certificate's fingerprints in hex (Microsoft's `x5t` is the SHA-1 one in base64url). **Nothing is checked**: not who issued it, not whether it holds now. A certificate in PEM is also taken wherever a public key is. |
| `crypto.seal(key, data, {aad})` | `data` (a text or bytes) sealed with AES-256-GCM, as bytes: for what is kept and must not be read by whoever reads the database (a refresh token, a second factor's secret). `key` is a [secret](back-end.md#secrets) of 16 bytes or more (`crypto.random(32)` makes one); `aad` is what it is bound to, a row's id say. What it gives is one byte that says the form (1), the 12-byte nonce (random, new each time), then the ciphertext and its 16-byte tag; the AES key is HKDF-SHA256 of the key given, so any long secret will do. |
| `crypto.open(key, sealed, {aad})` | The bytes that were sealed (`.text()` for a text). Fails for anything this key and this `aad` did not seal, or that was changed by one bit. |

All of them wait and can fail; all are the back end's (`H092` in a page: what a
page checked proves nothing to the back end, and a private key is never the
page's).

- **`alg`** is `"RS256"`, `"RS384"`, `"RS512"` (RSA, PKCS #1 v1.5, with
  SHA-256, -384, -512), `"PS256"` (RSA-PSS, SHA-256, a salt of 32 bytes),
  `"ES256"`, `"ES384"` (ECDSA on P-256 with SHA-256, on P-384 with SHA-384;
  the signature is `r` and `s` end to end, 64 or 96 bytes, as a token
  carries it), `"EdDSA"` (Ed25519), or `"RS1"` (RSA, PKCS #1 v1.5, SHA-1),
  which `crypto.verify` takes and nothing signs with: it is there for the
  services that still sign so (Amazon SNS's signature version 1). Written
  out, any other is refused (`H064`). There is no HMAC among them on purpose.
- **`der: true`** (ECDSA only): the signature is the DER sequence of two
  integers that X.509, WebAuthn, OpenSSL and SendGrid's webhooks write,
  both for what `crypto.sign` gives and for what `crypto.verify` reads. A token may also be HS256, and only where
  its key is given as a shared secret, `{secret: secret("KEY")}` (32 bytes
  or more): `crypto.jwt.verify` with `{secret}` checks HS256 tokens and
  nothing else, and with public keys never checks an HS256 token. So a
  token that says HS256 and was signed with a public key as its "secret"
  (the old key-confusion attack) is refused whatever key it names.
- **A key** is PEM text or a JWK (a record, or its JSON as text). In PEM, a
  public key is `PUBLIC KEY` (SPKI), `RSA PUBLIC KEY` (PKCS #1) or a
  `CERTIFICATE` (its key); a private key is `PRIVATE KEY` (PKCS #8), `RSA
  PRIVATE KEY` (PKCS #1: what GitHub Apps and DocuSign hand out) or `EC
  PRIVATE KEY` (SEC 1). An encrypted private key is refused with how to
  write it out without its password. It must be of the kind `alg` signs with: an RSA key is not taken
  for `ES256`, whatever else is said. A private key is not taken to check
  with. Keep a private key in a [`secret`](back-end.md#secrets).
- **`crypto.jwt.verify`**: `keys` is a JWKS (`{keys: […]}`, as a service
  publishes it), a list of JWKs, one JWK, or one key in PEM; or `{secret}`
  for HS256. It refuses: a token whose `alg` is not one of the four (so
  `none`, and every `HS…`: a public key is never taken for a shared
  secret), or not HS256 against a secret; an `alg` that `algs` does not
  list, when it is given; a key of another kind than the token's `alg`, or
  one that says another `alg` or a `use` that is not `sig`; a `kid` none of
  the keys has; a signature that is none of theirs; a token with no `exp`,
  or past it, or before its `nbf`, or whose `iat` is later than now (give
  or take `leeway` seconds, 60 unsaid); older by its `iat` than `maxAge`
  seconds, when that is given; an `iss` that is not the one given (or one
  of a list); an `aud` (a text or a list) that does not include the one
  given (or one of those given). `iss` and `aud` are asked only when
  given: give them.
- Fetching a service's keys, keeping them for a while, and what a sign-in
  with another service does with the claims are the
  [oauth extension](oauth.md)'s; a back end that issues tokens of its own
  and takes them back as a bearer is in [jwt.md](jwt.md).
- The published examples these are checked against (RFC 7515 A.1 and A.3,
  RFC 8037 A.3 and A.4) and every token made to be refused are in
  `tests/identity/vectors.mote` (`tests/all.sh real_identity_vectors`).

## cbor

CBOR ([RFC 8949](https://www.rfc-editor.org/rfc/rfc8949)), the binary JSON
that WebAuthn, COSE keys and CTAP write. Page and back end alike.

| Call | Gives |
|---|---|
| `cbor.decode(b)` | The value (`json`): numbers, texts, bools, none, lists, records; a byte string is `bytes`; a tag's value is the value itself. A map's keys, which COSE writes as numbers, are read as text: `key["-2"]`. |
| `cbor.read(b)` | `{value, length}`: one value at the front of more bytes, and how many it took (a passkey's public key sits in the middle of its authenticator data). |
| `cbor.encode(value)` | Bytes, in the canonical form CTAP2 asks for: the shortest heads, a map's keys shorter first and then byte by byte. A record's key that is an integer written as text (`"-1"`) is written as that integer. |

Each can fail. Refused, with why: a length not given ahead (indefinite), a
map that says a key twice, a value that ends too soon, an integer past
2^53, and (for `decode`) bytes left after the value. Tested against RFC
8949 appendix A in `tests/identity/formats.mote`.

## xml

```text
xml.parse(text, {depth, size}?)   the root element, or a failure that says where
xml.find(node, "a/b")   xml.all(node, "a/b")   xml.text(node, "a/b")   xml.attr(node, name)
xml.write(node, declaration?)   xml.of(name, value, attrs?)   xml.escape(text)
```

XML, for the services that answer in it (S3, SQS's and SNS's query API,
STS, Azure Blob Storage), a feed, a sitemap. In a page and in a `server fn`
alike (`runtime/shared/xml.mote`).

```mote
// docs: whole
state said = ""

action read
  let doc = xml.parse("<ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Contents><Key>a &amp; b.png</Key><Size>12</Size></Contents><IsTruncated>false</IsTruncated></ListBucketResult>")?
  let keys = xml.all(doc, "Contents").map(c => `${xml.text(c, "Key")} (${xml.text(c, "Size")} bytes)`)
  let made = xml.write(xml.of("Delete", {Object: [{Key: "a"}, {Key: "b"}], Quiet: true}, {xmlns: "http://s3.amazonaws.com/doc/2006-03-01/"})?)
  said = `${keys.join(", ")} in ${doc.ns}; ${made}`

button "Read" press=read
text said
```

- **A node** is `{name, local, ns, attrs, children, text}`: its name as
  written (`s3:Key`), its local name (`Key`), its namespace's URI (`""` for
  none), its attributes (a record, by the names as written), the elements
  inside it (`json`, nodes alike), and the text inside it (entities read,
  CDATA as it is, the pieces between its elements joined).
- **A path** is local names with `/` between, below the node given:
  `xml.find` is the first element there or none, `xml.all` every one,
  `xml.text` the first one's text or `""`. Namespaces are not in a path:
  `Contents` finds `<s3:Contents>` too; check `.ns` where it matters.
- **Read**: elements, attributes, the five named entities and numeric ones
  (`&#233;`, `&#x1F600;`), CDATA, namespaces; the declaration, comments and
  processing instructions are passed over.
- **Refused**: a `DOCTYPE` (so no entity of a document's own, nor one from
  outside: one that expands to a thousand more is how a small document
  fills a machine); more than `size` characters (10,000,000 unsaid); elements
  deeper than `depth` (100). Every failure says the line and column, kind
  `"invalid"`.
- **Written**: `xml.write` writes a node (text escaped, attributes in their
  order; `<a/>` when empty); `true` puts the declaration first. `xml.of`
  makes one from JSON: a record's fields are elements in their order, a list
  is its element said once for each, `none` is left out, the rest is text.
- Not streamed: a document is read whole.

## zip

```text
zip.gzip(data)   zip.gunzip(b)   zip.deflate(data)   zip.inflate(b)      bytes out
zip.zlib(data)   zip.unzlib(b)           deflate in the zlib wrapper
zip.pack([{name: "a.txt", data}])        a .zip, as bytes
zip.unpack(b)                            its files, as {name, data: bytes}[]
```

Mote's own wasm, in a worker. `deflate` and `inflate` are raw DEFLATE;
`zlib` and `unzlib` are the same in the zlib wrapper (what a PDF's
FlateDecode and a PNG's chunks hold); `gzip` and `gunzip` in gzip's.

**On the back end too**: the same calls in a `server fn` or a route, where
the same wasm runs in place. So an export is built where the data is, and
either handed to the page as `bytes` or served as a file:

```mote
// docs: whole
model Note
  title: string
  body: string
  read, add anyone

server fn exportNotes(): bytes
  let notes = Note.find({}, {order: "title"})?
  let files = notes.map(n => ({name: `${n.title}.txt`, data: bytes(n.body)}))
  return zip.pack(files)?

// Served as a file: a link to it downloads it.
server route GET "/export.zip"(req)
  return {bytes: exportNotes()?, headers: {"content-type": "application/zip", "content-disposition": "attachment; filename=\"notes.zip\""}}

// Or asked for by the page, as bytes, and saved from there.
action save
  fs.save("notes.zip", exportNotes()?)?

link "Download" href="/export.zip" download="notes.zip"
button "Save a copy" press=save
```

An archive is built in memory: for one too large for that, write the
parts with `fs` and run `zip` or `tar` with [`proc`](back-end.md#other-programs).

```mote
// docs: whole
state said = ""

action pack
  let z = zip.gzip("hello hello hello")?
  let back = zip.gunzip(z)?
  let archive = zip.pack([{name: "a.txt", data: "hello"}, {name: "b.bin", data: back}])?
  let files = zip.unpack(archive)?
  fs.save(archive, "both.zip")?
  said = `${z.length} bytes gzipped; ${files.map(f => f.name).join(", ")}`

button "Pack" press=pack
text said
```

## Notifications without a back end

| Call | Does |
|---|---|
| `notify.ask()` | Asks to show notifications: `true` if allowed. |
| `notify.allowed()` | `"granted"`, `"denied"` or `"default"` (not asked yet): what the browser holds, as a value the page follows. Does not wait. |
| `notify.show("Title", "A line")` | Shows one (through the service worker where the app has one, so it outlives the page). The second line is optional. |
| `push.subscribe(serverPublicKey)` | This device's subscription, as `json`, for a server of your own to send to. The key is the server's VAPID public key, base64url. |
| `push.unsubscribe()` | Gives it up. |

A built app's service worker shows what a push carries (`{title, body, url}`
as JSON; and `data`, `tag`, `silent`, `renotify`). On a press it brings the
app's window forward and tells it (`on notify.opened(n: {title: string, body:
string, url: string, data: json})`), or opens the app at `url` if it has no
window. With these calls, sending is
your server's work. With a Mote back end, `notify.send` and
`notify.enable()` do all of it ([back-end.md](back-end.md#notifications)).

## Pitfalls

- **Settle every call.** `db.get("k")` alone is refused (`H081`).
- **`json` is not checked.** `let xs: Post[] = net.get(url)?` trusts the
  server. Check what matters before using it.
- **`db.get` gives `none` for a missing key**, not a failure: `?` then `??`.
- **A named `sql` database is one tab's at a time.**
- **Private files and databases are per browser.** Clearing site data
  removes them; [`db.persist()`](#storage-that-stays) asks the browser not
  to do so on its own.
- **`net` from a page is subject to the browser's rules** (same origin,
  CORS). To call a service that does not allow the page's origin, call it
  from a `server fn`.
- **Large bytes are moved, not copied, to workers** when the page is done
  with them ([reactivity.md](reactivity.md#what-is-copied-and-what-is-moved)).

## Where a new call goes

One heading per namespace, in the order above (`clipboard` sits after `fs`:
both ask the machine the page is on). A new storage or network
call goes under its namespace's heading; a new namespace that keeps or
fetches data gets a `##` heading of its own here, and a line in the
[map](README.md#namespaces).

## In the source

| What | Where |
|---|---|
| Signatures and messages | `compiler/src/types.rs`: `Checker::call` |
| Recorded behaviour of storage | `tests/room` (a full disk, a page killed), `tests/photos` (the pickers) |
| What each call compiles to | `compiler/src/emit.rs`: `Gen::call` |
| `db`, `fs`, `sql` in the page | `runtime/page/storage.mote`: parts `DB`, `FS` `FSK` (the chooser), `SQ`; `compiler/src/types/picks.rs` |
| `clipboard` | `runtime/page/popover.mote`: part `CB` |
| `sql`, `fs` on the back end | `runtime/server/data.mote` (`SQS` cuts SQL into statements) |
| `net` | `runtime/shared/net.mote`; the back end's `public: true`, `net.lookup`, `net.public`: `runtime/server/net.mote` (part `NETS`); tested by `tests/server_net.real.mjs` |
| `crypto.hash`, `crypto.random`, bytes | `runtime/shared/bytes.mote` |
| `xml` | `runtime/shared/xml.mote`: part `XM`; tested by `tests/xml/unit.mote` (`tests/all.sh real_xml`) |
| `crypto.sign`, `crypto.verify`, `crypto.jwt` | `runtime/server/sign.mote`: part `SIG`; tested by `tests/signatures.real.mjs` (keys made there, RFC 8037 A.4, RFC 7515 A.3, and every token refused) |
| `crypto.argon2id`, `zip` | `runtime/page/batteries.mote`: parts `A2`, `ZP`; `batteries/argon2`, `batteries/zip` |
| SQLite | `batteries/sqlite/` (`README.md`, `glue.js`) |
| `notify`, `push` | `runtime/page/notify.mote`; `compiler/src/pwa.rs`, `service_worker` |
| Recorded behaviour | `tests/pages/feed`, `tests/sql`, `tests/pages/pack`, `tests/pages/vault`, `tests/desk`, `tests/bytes` (`zip.zlib`) |
