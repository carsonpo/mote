# Benchmarks

Measurements of Mote itself, each with the program that was timed and the way to run it again.
Numbers are from one machine and one day; run them on yours before leaning on them.

| Folder | What it measures |
|---|---|
| [wasm/](wasm/) | `wasm fn`: the same fns as JavaScript and as WebAssembly, in Chrome and in Bun |
| [feed/](feed/) | a page with a long feed of pictures: requests, bytes, frames |
| [scan/](scan/) | reading codes from pictures |
| [analytics/](analytics/) | the event log, the analytics store, a question, the capture door |
| [re/](re/) | `re` on Mote's own engine against the host's RegExp, in Chrome and in Bun |
| [virtual/](virtual/) | long lists (`for … virtual`): first paint, memory and frames while flung, against a plain `for`; a model's rows kept a window at a time against kept whole |
| [store/](store/) | a whole store against the same store in Exact, on one API and the same photos: bytes, loads, interactions, scrolling, memory |
| [conduit/](conduit/) | the RealWorld "Conduit" app five ways (Mote, Exact, a React SPA, Next.js, SvelteKit) on one API: bytes, loads, a press made early, interactions, memory |
| [charts/](charts/) | charts of large data: a million points, 200,000, 50,000 bars, 1000 × 1000 cells, a fed line, sparklines in a long list; frames, first picture, memory, bytes |
| [textures/](textures/) | the 3D canvas with pictures on materials: 2,000 panels wearing 20 materials, a frame of them as colours and as pictures |
| [search/](search/) | `search` over 500,000 generated mail-like documents in 40 segments: two-word queries, a phrase, a prefix, on a main thread slowed down four times and in the page's search worker; a new segment of 500; memory |

## wasm fn against JavaScript

`bench/wasm/run.sh` builds [wasm/app.mote](wasm/app.mote) and times six kernels both ways: each
is a `wasm fn` with its loop inside it, so what is timed is the work and not the way in. Every
answer is compared: they are the same, to the last bit, in every row.

Measured 2026-11-27 on an Apple M3 Ultra (macOS 26, arm64), Chrome's headless shell (V8) and
Bun 1.2.20 (JavaScriptCore), release build; the median of 9 runs (Chrome) or 7 (Bun) after
warming up. Above 1x, WebAssembly is faster.

| Kernel | What it is | Chrome: JS | Chrome: wasm | | Bun: JS | Bun: wasm | |
|---|---|---|---|---|---|---|---|
| geometry | an outline offset 150,000 times: small records made in a loop | 55 ms | 41 ms | **1.34x** | 72 ms | 45 ms | **1.60x** |
| nbody | 40 bodies, 20,000 steps: fields of records read and written | 62 ms | 57 ms | **1.09x** | 75 ms | 54 ms | **1.39x** |
| mandelbrot | 900 × 900, 200 steps: arithmetic in locals | 97 ms | 103 ms | **0.94x** | 117 ms | 115 ms | **1.02x** |
| matrix | 96 × 96 multiplied 60 times: a flat list by index | 62 ms | 77 ms | **0.81x** | 44 ms | 76 ms | **0.58x** |
| sieve | primes to 20 million: a list of bools | 140 ms | 135 ms | **1.04x** | 158 ms | 163 ms | **0.97x** |
| sorting | 1.5 million numbers, Shell sort in place | 283 ms | 211 ms | **1.34x** | 248 ms | 251 ms | **0.99x** |

**What this says.** With whole numbers kept as whole numbers, WebAssembly is ahead where the
work is counters, indexes and small records (1.1x to 1.6x), level on plain float arithmetic,
and still behind on a flat list read by a computed index (matrix), where the engines' own
compilers lift the bounds check and the list's address out of the loop and this one does not yet.

**How whole numbers are kept.** Every `number` in Mote is a 64-bit float. The compiler takes a
name for a whole number when it is given only whole numbers (a literal, a list's length, a sum
or product of those, `Math.floor`), and a `number` parameter when it is used as one (counted
against a length, used in an index). Such a number is 64 bits of integer, and each step is
checked to stay what a JavaScript number holds exactly. When a check fails (a parameter that
was not whole after all, a sum past 2^53, an index outside its list) the module stops that call
and the fn is run again as JavaScript, which is always there: so the answers are the same, to
the last bit, in every row above and in the test (`tests/wasm`). The first version of this
compiler had no whole numbers: it was 0.4x to 1.0x on the same kernels.

**What is left to do**, in the order of what each is likely worth:

1. A list's bounds check and address lifted out of a loop that walks it (matrix).
2. Memory given back inside a call: a list or record that does not outlive its loop turn freed
   at the end of the turn (today memory only grows until the outermost call returns).
3. Checks dropped where the compiler can show they cannot fail (a counter held under a length).
4. `f32` fields and lists for those who ask for them, then SIMD.

`wasm fn` stays marked experimental until 1 and 2 are done. Not measured here: Safari, phones,
and a fn's first calls (where WebAssembly should lead: JavaScript takes a few calls to warm up).

## Analytics

`bench/analytics/run.sh` builds [analytics/app.mote](analytics/app.mote) (a log, a fact with a
rollup, a consumer between them, the capture door), starts it, and times each part from outside
(`run.mjs`), over the back end's own calls. Measured 2026-11-27 on an Apple M3 Ultra (macOS 26),
Bun 1.2.20, the log synced on each write (`synchronous = FULL`); rows of about 200 bytes. One run;
the door's numbers move by half from run to run, as the consumer shares the process with it.

| What | Rows a second |
|---|---|
| `appendAll` to a log, 1 row a call (each waits for its own sync) | 736 |
| … 10 a call | 7,133 |
| … 100 a call | 60,386 |
| … 1000 a call | 243,506 |
| … 10 000 a call | 373,972 |
| `addAll` into the store (SQLite), 1000 a call, no rollup | 62,305 |
| … with a rollup by name and day, its count and `uniq(who)` | 26,113 |
| `appendAll` while the consumer keeps the store, 100 a call / 1000 a call | 30,321 / 18,306 |
| the capture door, 100 events a request: 1 client, 8, 32 | 15,508, 19,881, 7,759 events |

`PG=1 bench/analytics/run.sh` times the same with the log and the store in Postgres (a cluster of
its own, `tests/pg_cluster.sh`, on 8446, `fsync` on). Measured 2026-12-01, Apple M3 Ultra, Bun
1.4.5, PostgreSQL 17 on the same machine over the loopback; SQLite again the same day beside it:

| What | Postgres | SQLite |
|---|---|---|
| `appendAll`, 1 row a call | 735 | 787 |
| … 10 a call | 6,821 | 7,734 |
| … 100 a call | 47,237 | 62,854 |
| … 1000 a call | 117,878 | 252,951 |
| … 10 000 a call | 140,410 | 421,585 |
| `addAll` into the store, no rollup / with the rollup | 72,754 / 48,228 | 54,142 / 23,943 |
| `appendAll` while the consumer keeps the store, 100 / 1000 a call | 44,984 / 100,773 | 29,138 / 23,548 |
| the capture door: 1 client, 8, 32 | 40,104, 129,942, 137,088 events | 14,334, 20,725, 22,678 events |
| questions at 600 000 rows: trend, uniq, funnel, retention | 421, 212, 833, 597 ms | 438, 307, 547, 450 ms |

Questions of the store at 600 000 rows: a trend by hour and name 410 ms, people 326 ms, a funnel
508 ms, a retention by day 452 ms. A log in files of a format of its own (framed records, synced
each batch) was measured against SQLite before SQLite was chosen: about twice as fast one row at
a time (26 000 against 13 000 rows a second, raw, outside Mote), the same from 100 rows a call.

## re against the host's RegExp

`node bench/re/run.mjs` builds the engine (`batteries/re`) as the compiler does and times the
runtime's own part `RE` over it against what `re` was before, the host's RegExp, on the same
calls; each workload's answer is compared and is the same both ways. Measured 2026-11-27 on an
Apple M3 Ultra, Chrome's headless shell (V8) and Bun 1.2.20 (JavaScriptCore); the median of 5
runs after one to warm up (the backtracking rows: one run). Above 1x, Mote's engine is faster.

| Workload | Chrome: RegExp | Chrome: re | | Bun: RegExp | Bun: re | |
|---|---|---|---|---|---|---|
| a tokeniser: `re.at` with 6 rules over 170 KB of code | 18.1 ms | 20.8 ms | **0.87x** | 19.0 ms | 22.4 ms | **0.85x** |
| `re.all` of `\bqu\w+`, any case, in 1 MB of prose | 4.5 ms | 23.6 ms | **0.19x** | 5.2 ms | 25.6 ms | **0.20x** |
| `re.test` of a word that is not there, 1 MB | 0.1 ms | 0.3 ms | **0.33x** | 0.1 ms | 0.3 ms | **0.46x** |
| `re.replace` of `\s+` by a space, 1 MB (200,000 matches) | 3.0 ms | 23.1 ms | **0.13x** | 2.8 ms | 24.8 ms | **0.11x** |
| `re.all` of `[aeiou]{2}`, 1 MB | 3.6 ms | 27.1 ms | **0.13x** | 5.9 ms | 28.2 ms | **0.21x** |
| `^(a+)+$` on 20 `a`s and a `b` | 32.5 ms | under 0.1 ms | | 3.8 ms | 0.4 µs | |
| `^(a+)+$` on 24 `a`s and a `b` | 92.4 ms | under 0.1 ms | | 59.6 ms | 0.4 µs | |
| `^(a+)+$` on 28 `a`s and a `b` | 1,513 ms | under 0.1 ms | | 365 ms | 0.5 µs | |
| `^(a+)+$` on a million `a`s and a `b` | (not tried) | 2.8 ms | | (not tried) | 3.3 ms | |

(Chrome's clock reads no finer than a tenth of a millisecond here.)

**What this says.** The host's RegExp compiles a pattern to machine code and backtracks: on
ordinary patterns it is ahead, by 5x to 9x where a long text has many matches (each match is a
call into the module and a record made in JavaScript, and the engine finds a match's start with
its VM). A tokeniser's loop, a match's end at a given place, runs on the engine's lazy DFA and is
about level. On a pattern that makes backtracking blow up, the host's time doubles with each
character, and an engine that runs in time linear in the text answers at once: that is what a
pattern from anyone (a search box, a filter rule) needs. The module is a file of the build
(`assets/re.<hash>.wasm`: 156 KB, 60 KB gzipped), fetched once, before the first code that can
run a pattern, and kept; a page built `--single` carries it instead, as 78 KB of base64.


## Long lists

`bench/virtual/run.sh` builds three pages and measures each three times in Chrome Canary (headless,
with its GPU), the medians below: [rows.mote](virtual/rows.mote), 100,000 rows of uneven height
(one line to six) in a `for … virtual`; [plain.mote](virtual/plain.mote), the same rows in a plain
`for`; [million.mote](virtual/million.mote), a million rows of `virtual=32`. Each is opened, then
flung by a finger eight times (`Input.synthesizeScrollGesture`, touch, 30,000 px at 12,000 px a
second, carried on after the finger lifts: six down, two back), at full speed and with the processor
slowed four times (`Emulation.setCPUThrottlingRate`). Frames are the intervals between
`requestAnimationFrame`s; a frame is dropped for each 16.7 ms an interval runs past one; main
thread is script, style and layout over the run (`Performance.getMetrics`), by frames.

Measured 2026-11-27 on an Apple M3 Ultra (macOS 26.5), Chrome Canary, a 1000 × 900 window.

| Page | First paint | Elements | JS heap | Flung: frames, dropped | p95 / worst frame | Main thread a frame | Slowed 4×: dropped | p95 / worst | Main thread |
|---|---|---|---|---|---|---|---|---|---|
| 100,000 uneven, `virtual` | 60 ms | 93 | 23 MB | 1693, **0** | 16.7 / 16.8 ms | 0.27 ms | **0** | 16.7 / 16.8 ms | 0.42 ms |
| 100,000 uneven, plain `for` | 3,248 ms | 500,016 | 184 MB | 1223, 526 | 33.4 / 917 ms | (see below) | 1394 of 1737 | 150 / 183 ms | (see below) |
| 1,000,000 of 32 px, `virtual=32` | 56 ms | 168 | 4.5 MB | 1701, **0** | 16.7 / 16.8 ms | 0.19 ms | **0** | 16.7 / 16.8 ms | 0.56 ms |

**What this says.** Drawn in part, 100,000 uneven rows paint in 60 ms against 3.2 s, hold 93
elements against half a million and a seventh of the memory (most of the 23 MB is the rows' own
words), and are flung without a dropped frame, slowed four times too: each frame's pass (drawing
the rows that came into view, measuring them, sizing the spacers, holding the top row still) is
well under a millisecond. A million rows of one height cost less than 100,000 measured ones, since
nothing is measured. The plain list drops half its frames at full speed and nearly all of them
slowed down; its main-thread figure reads near zero because its cost is the browser's own paint
and layout of half a million elements, which `getMetrics` does not count as the page's: the frames
are the honest measure of it. A million rows in a plain `for` was not measured (it does not finish
opening in reasonable time).

**Not measured here:** whether the compositor showed blank space for a moment ahead of the rows
during the fastest flings (the main thread keeps up, which is what rows depend on, but a frame the
compositor scrolls before the page has drawn is not seen by `requestAnimationFrame`); Safari,
Firefox and real phones; a page whose rows are heavier than these (each row here is two lines of
text and a border). Run `bench/virtual/run.sh` again after a change to `runtime/page/virtual.mote`.

## A store against Exact

[store/](store/) is a clothing store written in Mote and the same store as Expo's Exact builds it
(the Softwear template), both drawing one catalogue, one set of photos and one API, measured in
the same Chrome: what each sends, how soon each page shows and answers, how long each of eight
interactions takes to show its result, frames while the catalogue scrolls, and memory. Its
[README](store/README.md) has the tables, how to run it again, and a reading of where each
wins and why. `prepare.sh` fetches and builds the other store (the only step that downloads
anything), `run.sh` measures both.
## Conduit, five ways

[conduit/](conduit/) is the RealWorld "Conduit" Medium clone (the feed with its tags and pages, a
tag's feed, an article with its comments) written in Mote, as a React SPA, in Next.js and in
SvelteKit, beside Exact's own Conduit, all reading one local API of fixed data and measured in the
same Chrome, at a desktop's size and a phone's, unthrottled and slowed: what each sends, how soon
the list shows, when its code has arrived, how long a press made 100 ms after the first paint takes
to be answered, four interactions at rest, and memory. Its [README](conduit/README.md) has the
tables, how to run it again, where Mote wins (first paint slowed, memory, the list's interactions)
and where it does not (bytes: the kit's `Markdown` writes 132 KB of wasm into every page; opening an
article; the first press). `prepare.sh` builds the five (npm's packages are the only download),
`run.sh` measures them.

## A long list, a window at a time

`bench/virtual/window.sh` builds [window.mote](virtual/window.mote) six ways: a model of 1,000,
10,000 and 100,000 rows (four fields: a key, a name, two numbers) made by the back end as it first
starts, read by a `live` value **a window at a time** (`Order.find({}, {order: "placed", window:
200})`) or **whole** (a `server live fn` that gives every row: what a page holds without windows,
since a page's own `find` is given 10,000 rows at most), drawn by the same `for … virtual=36`. Each
page is opened three times on the machine's own line and three times on a slow one (Chrome's
`Network.emulateNetworkConditions`: 1.6 Mbit/s down, 150 ms there and back, which holds the open
line back too); the medians below. "On the line" is every message the open line brought until the
first rows were drawn and a second and a half after; "first rows", when the first row was drawn,
from the page's start; the heap is the page's JS heap after a collection.

Measured 2026-11-28 on an Apple M3 Ultra (macOS 26.5), in the headless Chrome `tests/real.mjs`
finds, a 1000 × 900 window, the back end on the same machine.

| Rows | Kept | On the line: rows, bytes | First rows | First rows, slow line | JS heap |
|---|---|---|---|---|---|
| 1,000 | a window at a time | 200, 11.4 KB | 30 ms | 271 ms | 0.9 MB |
| 1,000 | whole | 1,000, 57.5 KB | 31 ms | 613 ms | 0.8 MB |
| 10,000 | a window at a time | 200, 11.4 KB | 30 ms | 279 ms | 0.8 MB |
| 10,000 | whole | 10,000, 595 KB | 33 ms | 4,658 ms | 1.0 MB |
| 100,000 | a window at a time | 200, 11.4 KB | 32 ms | 270 ms | 1.2 MB |
| 100,000 | whole | 100,000, 6.15 MB | 70 ms | 46,372 ms | 3.8 MB |

**What this says.** Kept a window at a time, the first answer is the count and one window, so what
the line carries and when the rows show do not grow with the read: 11 KB and about a quarter of a
second on the slow line, whether the read is a thousand rows or a hundred thousand. Kept whole,
both grow with it: on the slow line 10,000 rows take four and a half seconds and 100,000 take three
quarters of a minute before anything shows. On the machine's own line the two are level until the
whole read is large, since nothing is waited for but the parse. The heap is small either way at
these sizes (the rows are four short fields; a page's own work is most of the rest); the window
holds a list as long as the count, of none but the rows held, which is the 0.4 MB the 100,000-row
page has over the thousand-row one.

**Not measured here:** the cost of a write to each page that holds a window (a row's message, as
for any read; and where a turn's rows do not say what it did, a count and a read of each window
held: models.md says when), the back end's memory for many pages each holding windows, Safari,
Firefox and phones. Run `bench/virtual/window.sh` again after a change to the `window.mote` files
of `runtime/`.


## Pictures on materials

`bench/textures/run.sh` builds [textures/app.mote](textures/app.mote): 2,000 panels (each 500 by
18 by 700, forty rows of fifty) wearing 20 materials, once as 20 colours and once as 20 pictures
of wood grain at a `mapSize` of 300 ([docs/scene.md](../docs/scene.md#pictures-on-materials-map)),
in one `canvas scene=` 1280 by 720, drawn plain with its outlines. A frame is one drawing of the
whole scene (a turn of the wheel makes one) and one pixel read back, so the GPU's work is in the
time; the median of three runs of 120 frames, after 30 to warm up, each way measured twice in
turn. "Paced" is frames a second when one is drawn for every frame the screen asks for.

Measured 2026-11-30 on an Apple M3 Ultra (macOS 26.5), Chrome Canary 160 headless, three runs
of the script on the GPU and two in software; the range over them.

| | Colours: a frame | Pictures: a frame | | Colours: paced | Pictures: paced |
|---|---|---|---|---|---|
| On the GPU (ANGLE on Metal) | 4.1 to 4.2 ms | 4.4 to 4.5 ms | **+7%** | 60 fps | 60 fps |
| In software (SwiftShader) | 76 to 78 ms | 75 to 77 ms | level | 14 fps | 14 fps |

**What this says.** A panel in a picture costs what a panel in a colour costs: the same two
draws (its faces, its outline), with one more list of numbers handed to the shader, so the
frame is within a tenth of the coloured one (0.3 ms in 4 here) and both hold the screen's 60
frames a second. Nearly all of a frame at this size is the 4,000 draws themselves, made one a
thing, in colours as in pictures; that, not the pictures, is what a larger scene will meet first.

**Not measured here:** a scene of a hundred large pictures (memory: docs/scene.md gives the
arithmetic), the first drawing while pictures are still being decoded, the lit picture
(`render=`: its time is the tracer's), Safari, Firefox and phones. Run `bench/textures/run.sh`
again after a change to `runtime/page/boxes.mote` or `pictures.mote`.

## Search that grows

`MOTE_BIN=compiler/target/release/mote node bench/search/run.mjs` builds
[app.mote](search/app.mote) and measures it twice in Chrome's headless shell (through
`tests/real.mjs`): as a program uses it ([steps.mjs](search/steps.mjs): 40 segments of 12,500
documents made in workers by `off fn segment`, opened as a searcher in the page's search worker,
asked from an action, five segments of 500 made and added), and with the battery the build
carries and the runtime's own driver (part `SE`) on the page's main thread, slowed down four
times by `Emulation.setCPUThrottlingRate` ([main.steps.mjs](search/main.steps.mjs) over
[main.html](search/run.mjs), the same documents from [docs.js](search/docs.js)).

**The documents** are made by a generator, the same every run, nothing copied: a vocabulary of
60,000 words built of syllables, the common ones short; each word drawn by its rank from a Zipf
distribution (s = 1.07), so a few words are in most documents and most words in few. A document
is a mail's: a subject of 3 to 9 words, a sender (two names and an address), a body of 15 to 60
words; about fifty words in all. The queries: a common word and a rare one, two rare words, two
of the commonest, a phrase in quotes, a prefix (`nagl*`), and a common word and the first three
letters of another as typed (`prefix: true`); each asked 31 times, the first not counted, for
the 20 best.

**Four times slower is a stand-in for a mid-range phone**, as Chrome's DevTools offers it; it is
not a phone. Chrome slows only a page's main thread this way: a worker is not slowed (the
protocol answers "Operation is only supported for pages, not workers", and the same loop takes
the same time in a worker either way: `spin` in the results), so the searcher's own worker
cannot be measured slowed down. The slowed figures are the battery and its driver on the main
thread, where the slowing is real (a loop of 7 ms takes 30): the same work the search worker
does, less the message to it and back (about 0.2 ms at full speed: the two right-hand columns).

Measured 2026-12-01 on an Apple M3 Ultra (macOS 26.5), Chrome's headless shell:

| Query | Main thread, slowed 4×: median / p95 | Main thread | From the page to the search worker |
|---|---|---|---|
| common + rare (`pla mecrepunu`) | 29.5 / 30.6 ms | 6.6 / 6.9 ms | 6.8 / 7.1 ms |
| rare + rare (`baeu dimema`) | 3.2 / 3.7 ms | 0.7 / 0.8 ms | 0.7 / 0.8 ms |
| common + common (`ro to`) | 53.1 / 54.2 ms | 12.5 / 12.9 ms | 12.7 / 13.0 ms |
| a phrase (`"vo rei"`) | 24.4 / 26.0 ms | 5.8 / 6.1 ms | 5.8 / 6.1 ms |
| a prefix (`nagl*`) | 4.3 / 5.1 ms | 0.9 / 1.1 ms | 1.0 / 1.2 ms |
| common + a prefix, as typed (`pla mep`) | 32.6 / 33.5 ms | 7.6 / 8.0 ms | 7.6 / 8.0 ms |

| | |
|---|---|
| Adding a segment of 500, slowed 4× | `search.index`: 24 to 28 ms; `search.add`: under 1 ms |
| The same from the page, at full speed | made in a worker (its 500 documents generated too): 14 ms; `search.add`: under 1 ms |
| 500,000 documents in 40 segments | 104.5 MB of segments; the searcher's memory 105.6 MB (its segments, and room for a query) |
| Making them, one segment after another in an `off fn` | 8.4 s; opening the searcher: 57 ms |

**What this says.** Every query asked is under the 100 ms aimed at slowed down four times, the
slowest (two of the commonest words, each in about half the documents) at 54 ms; queries with a
rare word are a few milliseconds. The time goes with how many documents hold the words, not
with how many segments there are: each segment costs a few lookups. A segment of 500 is made in
about 25 ms slowed down, and adding it costs nothing but copying it. Memory is the price: about
210 bytes a document of fifty words, with every word's position kept (for phrases and for
`matches`). **Not measured here:** real phones (Safari's and Android's engines, a phone's
memory); queries of three words and more; a word in nearly every document; merging (`search.merge` of these 40 into one); the first query after opening,
which finds its memory not yet grown. Run it again after a change to `batteries/search/lib.rs`
or part `SE`.

