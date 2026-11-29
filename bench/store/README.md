# A store, in Mote and in Exact

The same clothing store twice, measured in the same Chrome: once as Expo's
[Exact](https://github.com/expo/exact) builds it (Softwear, from
[expo/exact-templates](https://github.com/expo/exact-templates), `softwear/`), and once written in
Mote ([app.mote](app.mote) and the files beside it). Both draw the same catalogue of 46 styles, the
same photo files at the same sizes, and the same live data from one API: Softwear's own `server.ts`
(Bun and SQLite: stock per size, promo codes, the mailing list, accounts, orders), run as it is.

Nothing of Softwear is in this repository. Its catalogue, photos and brand belong to its authors
(the repository carries no licence, and its photos are retailers' shots of another company's
clothes, kept for demonstration). [prepare.sh](prepare.sh) clones it into a scratch folder; Mote's
back end reads the catalogue (`catalog.json`, written from its `catalog.ts`) and the photos from
there as it runs, and Mote's page asks the API for the rest. Mote's store is called "Store", in
colours of its own, with words of its own; the comparison is of speed, not of looks.

## What each store is

| | Exact (Softwear) | Mote (Store) |
|---|---|---|
| Pages | home, shop, product, photo, story, search, bag, checkout, order, account | home, shop, product, photo, about, search, bag, checkout, order, account |
| Rendering | home and shop rendered when built; a product page rendered for each request (`render=request`, with its stock); the page script then takes them over. The rest are drawn in the browser | every page drawn by one page's script: by the back end for each request, with the catalogue (`render=ahead`), and then by the browser, which takes that drawing over |
| What is sent first | the page's HTML (about 200 KB, the catalogue drawn in it), seven scripts (1.5 MB, 127 KB in brotli) and a stylesheet (150 KB) | one HTML file with its script and styles inside, the page drawn in it and the catalogue's answer beside (about 200 KB, 49 KB in gzip) |
| Served by | `bun exact.mjs serve dist`, as its README says: brotli or gzip, ETags | `bun dist/server/main.js`, Mote's own back end: gzip, ETags |
| The shop's filters | the address's query (`/shop?c=hoodies&g=women&s=price-asc&z=M`) | the same query, by `route.query` and `route.setQuery` |
| Photos | `loading=lazy` on every one, the hero's and the product's too (Exact's own way) | the same (`loading=lazy`, written out: Mote's `image` says nothing unless asked), from `/photos/t/…` and `/photos/p/…`, files byte for byte the same as Exact's |
| Long lists | the 46 cards drawn whole | the same: 46 is not long, so a plain `for` (a `for … virtual` grid would draw only a screenful and change what the memory and scroll rows compare) |
| Icon | the template's own: a 1024-pixel PNG of 875 KB, fetched twice on a first load | the icon Mote makes for an app that names none (under 1 KB) |
| Not in Mote's | a photo that flies from the card into the product page (a view transition), the photo viewer's pan and pull-to-dismiss, the per-page title, the installed apps for iOS and Android, a toast with a link to the bag | |

## How to run it

```sh
SOFTBENCH=/tmp/softbench bench/store/prepare.sh   # clones and builds Exact's store: the only step that downloads
SOFTBENCH=/tmp/softbench bench/store/run.sh       # serves both, measures, prints the tables below
```

`prepare.sh` needs git, Bun, rustup (Exact pins Rust 1.97) and about 1 GB; it fetches Bun 1.4.2
(Exact asks for it) unless `BUN` names one, and Exact from GitHub unless `EXACT_SRC` names a local
clone. It checks Exact out at the commit the template pins (`softwear/exact.json`). `run.sh` needs a
full Chrome (`CHROME`, or Chrome Canary in /Applications) and Node; `RUNS` (5) is how many times each
measurement is made, each in a fresh browser with a profile of its own. It is not part of
`tests/all.sh` and nothing in Mote's build or tests depends on it.

What is measured ([measure.mjs](measure.mjs)), in a window of 1280 × 900 at one pixel per pixel:

- **Bytes and requests** of a first load, the cache off: each kind as sent and as read.
- **Cold loads** of home, the shop and a product page, unthrottled, and slowed (the processor four
  times slower, Chrome's Slow 4G: 150 ms there and back, 1.6 Mbit/s down), and slowed again without
  the manifest's and icons' requests (to tell the template's icon from the framework). First and
  largest contentful paint as Chrome reports them; when the photos in the first view have all
  arrived; *answers input*: the end of the last long task (50 ms or more), and no sooner than the
  first paint and the document's own scripts; *blocking time*: the long tasks' time over 50 ms.
- **Interactions**: from the input (the event's own time stamp) to the frame after the one in which
  the result was first in the page, which is when it is on the screen. A choice in a native select
  (which the protocol cannot open) is made by setting it and sending `input` and `change`, timed from
  just before; everything else is a real press or key over the protocol.
- **Scrolling** the shop from top to bottom in six seconds, a step every frame: the gaps between frames.
- **Memory** after a collection: the JS heap, the DOM nodes Chrome counts, and the elements in the
  document, after the shop has loaded and after twenty products have been opened from it (a card
  pressed, then Back).

## Results

Measured 2026-11-28 on an Apple M3 Ultra (macOS 26, Darwin 25.5), Chrome 160.0.8190.0 (Canary),
both stores and the API served by Bun 1.4.2 from the same machine; Exact at `1cbce180` (the
template's pin), Mote at the commit that gave the store `render=ahead`. Five runs of each measurement, 140 in
all, each in a fresh browser. A cell is the median, then the fastest and slowest run.

**Bytes on the wire, first load, unthrottled** (KB, median; each as sent / as read: compressed / raw):

| Page | Store | HTML | JS | CSS | Data (API, back end) | Manifest, icons | Requests (no photos) | Photos | Photos KB |
|---|---|---|---|---|---|---|---|---|---|
| home | Exact | 22.1 / 197.5 | 127.3 / 1501.4 | 15.0 / 152.8 | 0.0 / 0.0 | 876.0 | 12 | 21 | 729.0 |
| home | Mote | 48.7 / 201.9 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 / 0.0 | 1.2 | 4 | 21 | 730.3 |
| catalogue | Exact | 22.4 / 239.7 | 127.3 / 1501.4 | 15.0 / 152.8 | 0.0 / 0.0 | 876.0 | 12 | 36 | 1368.8 |
| catalogue | Mote | 49.3 / 223.7 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 / 0.0 | 1.2 | 4 | 36 | 1370.6 |
| product | Exact | 25.7 / 197.2 | 127.3 / 1501.4 | 15.0 / 152.8 | 0.0 / 0.0 | 876.0 | 12 | 13 | 650.2 |
| product | Mote | 48.5 / 201.4 | 0.0 / 0.0 | 0.0 / 0.0 | 0.5 / 0.2 | 1.2 | 5 | 13 | 650.8 |

**Cold load, unthrottled** (ms, median (fastest–slowest)):

| Page | Store | First contentful paint | Largest contentful paint | Photos in view arrived | Answers input | Blocking time | Load event |
|---|---|---|---|---|---|---|---|
| home | Exact | 56 (52–68) | 72 (68–88) | 36 (34–36) | 56 (52–68) | 0 | 36 (35–37) |
| home | Mote | 72 (68–120) | 84 (84–136) | 40 (39–103) | 72 (68–120) | 0 | 41 (41–101) |
| catalogue | Exact | 60 (60–64) | 60 (60–64) | 33 (31–34) | 60 (60–64) | 0 | 38 (38–40) |
| catalogue | Mote | 56 (56–68) | 76 (72–84) | 38 (37–40) | 56 (56–68) | 0 | 44 (43–44) |
| product | Exact | 84 (80–124) | 100 (92–140) | 55 (53–93) | 84 (80–124) | 0 | 59 (57–97) |
| product | Mote | 56 (56–64) | 72 (72–80) | 34 (33–36) | 56 (56–64) | 0 | 38 (38–39) |

**Cold load, 4x processor, Slow 4G** (ms, median (fastest–slowest)):

| Page | Store | First contentful paint | Largest contentful paint | Photos in view arrived | Answers input | Blocking time | Load event |
|---|---|---|---|---|---|---|---|
| home | Exact | 252 (244–264) | 3,940 (3,932–4,184) | 4,238 (4,213–4,748) | 3,489 (3,464–3,529) | 24 (21–25) | 308 (301–327) |
| home | Mote | 252 (248–280) | 3,496 (276–3,512) | 3,504 (3,478–3,641) | 511 (488–544) | 0 | 4,237 (496–4,239) |
| catalogue | Exact | 256 (244–276) | 256 (244–276) | 4,829 (4,787–4,912) | 3,651 (3,552–3,785) | 28 (25–28) | 321 (308–333) |
| catalogue | Mote | 272 (248–288) | 2,968 (1,380–2,976) | 3,712 (3,697–3,756) | 501 (493–551) | 0 | 513 (504–7,575) |
| product | Exact | 264 (260–272) | 3,460 (3,460–3,464) | 3,455 (3,454–3,456) | 3,171 (3,133–3,174) | 30 (27–34) | 316 (315–323) |
| product | Mote | 248 (244–284) | 3,536 (3,512–3,548) | 3,522 (3,507–3,529) | 545 (497–550) | 0 | 3,806 (505–3,810) |

**Cold load, 4x processor, Slow 4G, without the manifest and icons** (ms, median (fastest–slowest)):

| Page | Store | First contentful paint | Largest contentful paint | Photos in view arrived | Answers input | Blocking time | Load event |
|---|---|---|---|---|---|---|---|
| home | Exact | 256 (240–272) | 4,012 (3,980–4,052) | 3,641 (3,477–4,031) | 3,492 (3,410–3,537) | 23 (22–24) | 312 (307–328) |
| home | Mote | 256 (216–288) | 284 (256–3,512) | 3,592 (3,487–3,613) | 446 (440–495) | 0 | 454 (448–4,232) |
| catalogue | Exact | 256 (244–260) | 256 (244–260) | 4,003 (3,930–4,704) | 3,717 (3,580–3,764) | 27 (26–29) | 315 (313–318) |
| catalogue | Mote | 276 (220–284) | 276 (220–284) | 3,851 (3,634–4,878) | 469 (451–486) | 0 (0–1) | 481 (462–487) |
| product | Exact | 256 (252–264) | 3,784 (3,772–3,856) | 3,778 (3,767–3,839) | 3,471 (3,460–3,947) | 31 (28–34) | 318 (305–330) |
| product | Mote | 248 (220–288) | 3,548 (3,536–3,568) | 3,529 (3,523–3,562) | 464 (449–502) | 0 | 472 (458–3,802) |

**Interactions** (ms from the input to the frame that shows its result on the screen; median (fastest–slowest)):

| Interaction | Exact 1x | Mote 1x | Exact 4x | Mote 4x |
|---|---|---|---|---|
| Filter: For → Women | 53.8 (53.1–61.3) | 24.5 (20.3–33.1) | 135.3 (122.6–140.1) | 21.5 (18.7–28.7) |
| Search: the last key of "fleece" | 22.8 (19.8–28.6) | 20.8 (16.8–26.8) | 35.9 (33.9–44.8) | 19.0 (16.3–26.1) |
| Catalogue → product | 67.2 (57.5–83.3) | 23.9 (19.9–28.9) | 152.6 (146.5–159.7) | 27.9 (23.1–28.5) |
| Product → Back to the catalogue | 39.5 (28.1–42.5) | 30.0 (21.9–33.8) | 140.3 (135.2–141.4) | 23.8 (18.6–26.8) |
| Pick a colour | 44.8 (34.2–47.4) | 30.2 (28.3–32.0) | 62.3 (48.8–70.4) | 23.4 (18.9–29.2) |
| Pick a size | 21.2 (20.6–24.7) | 22.7 (19.9–24.3) | 22.4 (16.1–35.1) | 25.4 (20.8–28.4) |
| Add to bag | 28.7 (12.4–31.6) | 17.0 (14.7–28.7) | 27.2 (20.5–31.0) | 16.4 (13.7–26.3) |
| Bag: one more | 29.3 (25.0–32.7) | 30.6 (23.2–33.8) | 24.9 (15.2–33.7) | 26.8 (16.6–32.7) |

**Scrolling the whole catalogue** (46 styles, top to bottom in 6 s; frame gaps in ms, median of the runs' own figures):

| Store | CPU | Frames | Median gap | 95th | Worst | Dropped frames |
|---|---|---|---|---|---|---|
| Exact | 1x | 361 | 16.7 | 16.7 (16.7–16.8) | 16.8 | 0 |
| Mote | 1x | 361 | 16.7 | 16.7 (16.7–16.8) | 16.8 | 0 |
| Exact | 4x | 361 | 16.7 | 16.8 (16.7–16.8) | 16.8 | 0 |
| Mote | 4x | 361 | 16.7 | 16.7 (16.7–16.8) | 16.8 | 0 |

**Memory** (after a collection; median (lowest–highest)):

| Store | JS heap, catalogue (MB) | DOM nodes, catalogue | Elements | JS heap after 20 products (MB) | DOM nodes after 20 | Elements after 20 |
|---|---|---|---|---|---|---|
| Exact | 4.39 | 2,244 | 901 | 7.00 (6.99–7.07) | 5,023 | 902 |
| Mote | 1.71 | 1,848 | 756 | 2.21 | 1,618 | 756 |

## What it says

**Both show the page at once; Mote's answers seven times sooner, and sends a third as much.** Each
store sends its page already drawn, catalogue and all, and each paints it at a quarter of a second
slowed. Exact's page then does not answer a press until its scripts have come and run: 3.2 to 3.7
seconds (1.5 MB of JavaScript, 127 KB in brotli, then parsed and run on a slow processor; a link
still works meanwhile, as a link that loads a whole page). Mote's page is one file of 49 KB, its
script inside it, and answers from 0.5 s. Before photos, a first load is 164 KB on the wire for
Exact (HTML, seven scripts, CSS; 1.85 MB once unpacked) against 49 KB for Mote, in 12 requests
against 4. On the fast machine and the local network, with nothing slowed, the two load alike.

**How Mote draws it.** The store says `render=ahead`: for each page asked for, Mote's back end runs
the page's own script against a stand-in for a browser, with the catalogue the script asks for,
and writes what it drew and what the call answered into the page (5 to 6 ms a page here). The
script in the browser draws the same thing from that answer, with no call of its own, and takes
the first drawing's pictures as its own. An earlier measurement of this store, before Mote could
do this, had its products appear at about 0.8 s slowed, after a second round trip for the
catalogue: that was the one place Mote was clearly behind.

**Photos arrive alike, or a little sooner on Mote's.** With every photo lazy on both sides and the
same files, a slowed load is bound by the 1.6 Mbit/s line: with the template's icon set aside, the
photos in the first view are all there at 3.6 s on Mote's home against 3.6 s on Exact's, 3.9 s
against 4.0 s on the shop, 3.5 s against 3.8 s on a product. With the icon in (the template's 875
KB PNG), Exact's photos wait behind it: 4.2 s on home and 4.8 s on the shop, against 3.5 s and 3.7
s. That is the template's choice, not the framework's, hence the third table. (A load here is a
first visit with the cache empty and working. An earlier version of this harness switched the
cache off, which makes a browser fetch one picture twice when two elements name it; no visit does
that.)

**Interactions: Mote's land in the next frame or two; Exact's heavier ones take two to five times
longer, and more on a slow processor.** A frame is 16.7 ms here, so anything under about 34 ms is
"the next frame or the one after" and the rows for picking a size, adding to the bag, one more in
the bag and (unslowed) search are a tie. Where the page changes a lot (the shop filtered, a product
opened from the shop, Back), Exact takes 40 to 67 ms, and 135 to 153 ms with the processor slowed
four times; Mote takes 22 to 30 ms either way. Part of Exact's time on opening a product is its view
transition (the card's photo flies into the product's), which Mote's store does not do: the new page
is drawn only after the old one has been captured. The rest is work on the main thread, as the 4x
column shows.

**Scrolling is no contest at this size.** 46 cards scroll without a dropped frame on either, even
slowed. Neither store's catalogue is long enough to need a virtual list.

**Memory: less than half the heap, and it stays put.** After the shop has loaded Mote holds 1.7 MB of
JS heap against Exact's 4.4 MB; after twenty products opened and left, 2.2 MB against 7.0 MB. Chrome
counts 5,023 DOM nodes in Exact's page by then, with 902 elements in the document: something still
holds nodes of the pages it has left (we did not look for what; its navigation keeps a stack of
entries). Mote's count is no higher after twenty products than before them (1,618 against 1,848).

**What this does not say.**

- One machine, one Chrome, desktop size, a local network shaped by Chrome's own profile. No phone,
  no Safari or Firefox, no real network, and no repeat visit with a warm cache or Mote's service
  worker (the protocol's network profile does not slow a service worker's own requests, so the
  measurements send every request past it).
- Exact's store does more than Mote's: the photo's flight into the product page, a photo viewer
  with pan and pull-to-dismiss, a title per page, and the installed iOS and Android apps from the
  same source. None of that is measured, and Mote has no counterpart to most of it.
- Chrome's largest contentful paint is not the same thing on the two. On Mote's home, slowed, it
  stopped at the hero's words and never counted the hero's photo when it came. We did not find out
  for certain why; the likeliest cause is a scroll event Chrome sees as the bestsellers' rail snaps
  into place when it is drawn (one is fired then, and Chrome takes no later candidates after a
  scroll). On both shops it is the first paint's text. The photos column is the like-for-like one.
- *Answers input* is when the main thread is free of long tasks, not a press tried and timed. On
  Mote's page that is when its script has run and taken the drawing over (about 0.5 s slowed); a
  press between the first paint and then lands on the first drawing, which answers a link and
  nothing else.
- Mote draws each page for each request (5 to 6 ms here, one process, no cache of pages); Exact
  builds home and the shop once. Neither server was put under load.
- Exact's server speaks brotli; Mote's speaks gzip.
