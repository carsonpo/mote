# Conduit, five ways

The RealWorld "Conduit" Medium clone, read side (the home feed with article previews, popular tags
and pages; a tag's feed; an article with its body and comments; moving between them without
loading a page), built five ways and measured in the same Chrome:

> **Since these tables were measured**, `mote build` stopped writing a page's batteries into its
> HTML: each is a file of the build, fetched when first called. Mote alone was measured again, the
> old build beside the new: [after-batteries.md](after-batteries.md). Home is 31.2 KB before
> pictures where the tables below say 151.9 (SvelteKit's is 47.5), and slowed it answers input at
> 366 ms where they say 1,019; an article costs what it did, in three requests; and the first
> article opened by a press on a cold, slow connection is slower (932 ms where a reload took 287).
> The tables, [results.json](results.json) and the words under them are the run of 2026-11-29 as it
> was, Mote's rows included; the other four are not changed by this.

1. **Mote**: [mote/app.mote](mote/app.mote), one file, `routes=paths render=ahead`.
2. **Exact** (Expo's framework): its own Conduit, `apps/realworld` of
   [expo/exact](https://github.com/expo/exact), as it is.
3. **React SPA**: React 19, Vite, react-router: [react/](react/).
4. **Next.js**: App Router, pages rendered on the server for each request, `next start`: [next/](next/).
5. **SvelteKit**: Svelte 5, server rendering, adapter-node: [svelte/](svelte/).

All five read one local API ([api/server.ts](api/server.ts), Bun): 200 articles with Markdown
bodies by 12 authors under 20 tags, each with 2 to 7 comments, made by a seeded generator (every
start gives the same bytes), in the shape of the RealWorld API (`GET /api/articles?limit=&offset=&tag=`,
`/api/articles/:slug`, `/api/articles/:slug/comments`, `/api/tags`). Nothing leaves the machine
while it is measured: every run counts the requests to any other host, and every count is 0.

Nothing of Exact is in this repository; [prepare.sh](prepare.sh) copies its app out of a checkout.
[shared/conduit.css](shared/conduit.css) is RealWorld's own stylesheet ("Conduit Minimal CSS v4",
from [realworld-apps/realworld](https://github.com/realworld-apps/realworld), MIT), unchanged.

## What each app is

| | Mote | Exact | React SPA | Next.js | SvelteKit |
|---|---|---|---|---|---|
| Written by | this bench | Exact's authors | this bench | this bench | this bench |
| Source | 217 lines, one file | 1,211 lines of contract and 292 of TypeScript: the whole of RealWorld (sign-in, editor, profiles, favourites, follows too) | about 240 lines | about 240 lines | about 270 lines |
| First page | drawn by the back end for each request, with its data (`render=ahead`); the script in the page takes it over | rendered by its server and kept 60 s (`render=cached`); its runtime loads after the first paint | an empty page; the script asks the API and draws | rendered on the server for each request (React Server Components), then hydrated | rendered on the server for each request, then hydrated |
| Where the data comes from | the page asks its own back end (`server fn`), which asks the API | the page asks the API | the page asks the API (route loaders) | the server asks the API; a move in the page asks the server (RSC) | the server asks the API (`+page.server.ts`); a move in the page asks the server (`__data.json`) |
| Markdown | the kit's `Markdown` (the `syntax` and `re` batteries: wasm, in a worker), in the page | its own (`markup="markdown"`, a wasm module fetched when an article is shown) | `marked`, in the article route's own chunk | `marked`, on the server only | `marked`, on the server only |
| Styles | Conduit's stylesheet written out as Mote writes styles, on the elements | the same stylesheet written out as Exact's styles | the stylesheet, imported | the stylesheet, imported | the stylesheet, imported |
| What is sent | one HTML file: the page drawn, its styles, its script and both batteries inside | HTML, two scripts, a stylesheet | HTML, a script (and the article's), a stylesheet | HTML, six scripts, a stylesheet, then a fetch for every link in view | HTML, twelve or thirteen scripts, a stylesheet |
| Served by | `bun server/main.js`, its own back end: gzip | `bun exact.mjs serve dist`, its own server: brotli | a static host ([react/serve.ts](react/serve.ts)): brotli made ahead | `next start` (Node): gzip | `node server.js` (adapter-node behind `@polka/compression`, as its docs describe): files brotli made ahead, pages gzip |
| Remembers answers | no: each move asks again | yes: a list or article seen is shown again from memory | no | yes, for Back and Forward (its router's) | no |
| Fetches ahead of a press | no | no | no | yes: every link in view, when the page is idle (the framework's default) | yes: a link, when the pointer rests on it or a finger comes down (the template's default) |
| The list's page | in the address (`/?page=2`) | in the page's state (a button) | in the address | in the address | in the address |

The React, Next.js and SvelteKit apps are written the way their own documentation writes such an
app (route loaders; server components with `next/link`; `+page.server.ts` with `load`), built
for production with every default left as it is. They and Mote's have the same elements in the
same order, with Conduit's class names. Sign-in, writing and profiles are not in the four written
here; Exact's has them, and carries their code.

## How to run it

```sh
SOFTBENCH=/tmp/softbench bench/store/prepare.sh     # once: Exact's checkout (at 1cbce180) and Bun 1.4.2
SOFTBENCH=/tmp/softbench bench/conduit/prepare.sh   # builds the five; npm's packages are the only download
SOFTBENCH=/tmp/softbench bench/conduit/run.sh       # serves them, measures, writes out/results.{jsonl,json,md}
```

`prepare.sh` needs Node 22 with npm, the Mote compiler built from this checkout (`cargo build
--release` in `compiler/`; or `MOTE_BIN`), and for Exact's web build rustup with the nightly it
names (`rustup toolchain install nightly-2026-08-21 --profile minimal --component rust-src
--component llvm-tools --target wasm32-unknown-unknown`). The three npm apps are installed from the
lock files kept here. Of Exact's app only two strings change: the API's address in `app.ts`, and
the grant to fetch from it. `run.sh` needs a full Chrome (`CHROME`, or Chrome Canary in
/Applications); `RUNS` (5) is how many times each measurement is made, each in a fresh browser with
a profile of its own, removed when the browser closes. It uses ports 6100 to 6105 and stops what it
started. `SERVE=1 run.sh` only serves the five, to look at. About 600 MB of disk, most of it
`node_modules`. It is not part of `tests/all.sh` and nothing in Mote's build or tests depends on it.

What is measured ([measure.mjs](measure.mjs)), at 1280 × 900 and on a phone's screen (412 × 915 at
2.625, touch, a phone's user agent), each unthrottled and slowed (the processor four times slower,
Chrome's Slow 4G: 150 ms there and back, 1.6 Mbit/s down):

- **Bytes and requests** of a first load of home and of an article: each kind as sent (compressed,
  with headers) and as read.
- **Cold loads**: first and largest contentful paint as Chrome reports them; *on screen*: the first
  article's title (home), or the article's title and first paragraph (article), in the page, at the
  frame after, and no sooner than the first paint; *code all arrived*: the document and the last
  script or wasm file have come; *answers input*, as bench/store has it: the end of the last long
  task (50 ms or more), and no sooner than the first paint and DOMContentLoaded; *blocking time*:
  the long tasks' time over 50 ms.
- **A press made early**: a real press (a mouse's, or on the phone a finger's) 100 ms after the
  thing pressed was first on the screen and after the first contentful paint: a tag in the sidebar,
  or the first article. Timed from the press's own time stamp until the tag's list, or the
  article's body, is on the screen, in whatever way the app gets it there: if the press is followed
  as a plain link and the whole page loads again, that load is what is timed, and it is counted.
  (The press came a median of 1 ms after its moment; in 5 of the 150 runs more than 5 ms after, 65
  at most, four of them Exact's, whose first paint the harness heard of late.)
- **Interactions on a page at rest** (loaded, nothing on the wire for 1.5 s; the network
  unthrottled): from the input's time stamp to the frame after the one in which the result was
  first in the page. First the first press made in the browser (page 2 of the list), which pays
  for code that has never run; then a tag, the first article, Back, and page 2 again.
- **Memory** after a collection: the JS heap, the DOM nodes Chrome counts, the elements in the
  document; after home has loaded, and after twenty articles opened from the list and left by Back.

Every server has answered each kind of page once before anything is timed.

## Results

Measured 2026-11-29 on an Apple M3 Ultra (96 GB, macOS 26.5.1, Darwin 25.5), Chrome 160.0.8191.0
(Canary, headless, with its GPU). Mote at `7464764`, its compiler built from that commit; Exact at
`1cbce180`; React 19.3.1 and react-dom 19.3.1, react-router 8.5.3, Vite 8.4.0; Next.js 16.4.6 (React
19.3.1); Svelte 5.59.2, SvelteKit 3.4.1, adapter-node 6.0.6, Vite 8.4.0; marked 18.3.0 in all
three. Bun 1.4.2 runs the API, Mote's back end, Exact's server and the React SPA's static host; Node
22.23.1 runs Next.js and SvelteKit. Every lock file is here, and [results.json](results.json) has
every version and every median, minimum and maximum below as numbers. Five runs of each
measurement, 450 in all, each in a fresh browser; a cell is the median, then the fastest and slowest
run.

**Bytes on the wire, first load, 1280 × 900, unthrottled** (KB, median; each as sent / as read: compressed / raw):

| Page | App | HTML | JS | CSS | Data (API, back end) | Link prefetches | Manifest, icons | All but pictures | Requests (no pictures) | Pictures (requests, KB) |
|---|---|---|---|---|---|---|---|---|---|---|
| home | Mote | 150.6 / 259.1 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 / 0.0 | 1.2 | 151.9 / 259.7 | 4 | 20, 7.9 |
| home | Exact | 8.6 / 68.9 | 76.9 / 281.0 | 12.2 / 128.2 | 0.0 / 0.0 | 0.0 / 0.0 | 0.4 | 98.1 / 478.4 | 5 | 20, 4.6 |
| home | React SPA | 0.7 / 0.5 | 85.8 / 316.6 | 3.6 / 18.6 | 5.4 / 4.9 | 0.0 / 0.0 | 0.0 | 95.4 / 340.6 | 5 | 10, 3.7 |
| home | Next.js | 7.1 / 38.4 | 137.3 / 454.3 | 4.3 / 18.6 | 0.0 / 0.0 | 30.4 / 27.9 | 0.0 | 179.1 / 539.3 | 40 | 10, 2.6 |
| home | SvelteKit | 3.9 / 19.1 | 39.9 / 101.0 | 3.7 / 18.6 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 | 47.5 / 138.7 | 15 | 10, 2.1 |
| article | Mote | 150.2 / 253.9 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 / 0.0 | 1.2 | 151.4 / 254.5 | 4 | 18, 7.2 |
| article | Exact | 7.7 / 46.2 | 76.9 / 281.0 | 12.2 / 128.2 | 0.0 / 0.0 | 0.0 / 0.0 | 0.4 | 97.2 / 455.7 | 5 | 8, 2.1 |
| article | React SPA | 0.7 / 0.5 | 100.7 / 370.5 | 3.6 / 18.6 | 6.4 / 5.9 | 0.0 / 0.0 | 0.0 | 111.4 / 395.4 | 6 | 9, 3.3 |
| article | Next.js | 6.4 / 27.7 | 137.3 / 454.3 | 4.3 / 18.6 | 0.0 / 0.0 | 1.5 / 1.1 | 0.0 | 149.5 / 501.7 | 10 | 9, 2.4 |
| article | SvelteKit | 3.5 / 17.3 | 39.4 / 100.8 | 3.7 / 18.6 | 0.0 / 0.0 | 0.0 / 0.0 | 0.0 | 46.6 / 136.7 | 14 | 9, 1.9 |

**Cold load, 1280 × 900, unthrottled** (ms, median (fastest–slowest)):

| Page | App | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |
|---|---|---|---|---|---|---|---|---|---|
| home | Mote | 12 (11–14) | 60 (56–64) | 96 (88–96) | 60 (56–64) | 13 (13–16) | 60 (58–64) | 0 | 0.000 |
| home | Exact | 17 (15–20) | 64 (56–124) | 64 (56–124) | 64 (56–124) | 97 (88–147) | 64 (56–124) | 0 | 0.000 |
| home | React SPA | 1 | 68 (60–76) | 68 (60–76) | 68 (60–76) | 7 (7–8) | 68 (60–76) | 0 | 0.000 |
| home | Next.js | 7 (6–12) | 56 (52–72) | 56 (52–72) | 56 (52–72) | 20 (19–28) | 56 (55–72) | 0 | 0.000 |
| home | SvelteKit | 3 (3–5) | 56 (52–68) | 56 (52–68) | 56 (52–68) | 47 (47–49) | 56 (52–68) | 0 | 0.000 |
| article | Mote | 16 (15–16) | 68 (60–76) | 68 (60–76) | 68 (60–76) | 17 (17–18) | 68 (61–76) | 0 | 0.000 |
| article | Exact | 11 (10–12) | 60 (56–64) | 60 (56–64) | 60 (56–64) | 89 (84–95) | 60 (56–64) | 0 | 0.000 |
| article | React SPA | 1 | 88 (76–92) | 88 (76–92) | 88 (76–92) | 31 (29–34) | 88 (76–92) | 0 | 0.000 |
| article | Next.js | 6 (5–8) | 56 (52–68) | 56 (52–68) | 56 (52–68) | 18 (17–20) | 58 (53–68) | 0 | 0.000 |
| article | SvelteKit | 3 (3–4) | 56 (56–60) | 56 (56–60) | 56 (56–60) | 47 (46–58) | 56 (56–60) | 0 | 0.000 |

**Cold load, 1280 × 900, 4x processor, Slow 4G** (ms, median (fastest–slowest)):

| Page | App | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |
|---|---|---|---|---|---|---|---|---|---|
| home | Mote | 151 | 260 (224–280) | 268 (252–280) | 260 (252–280) | 965 (957–966) | 1,021 (1,016–1,027) | 0 (0–1) | 0.000 |
| home | Exact | 151 | 308 (224–356) | 308 (280–356) | 308 (255–356) | 1,220 (1,213–1,293) | 308 (224–356) | 0 | 0.000 |
| home | React SPA | 151 | 1,168 (1,156–1,180) | 1,168 (1,156–1,180) | 1,168 (1,156–1,180) | 785 (785–794) | 1,168 (1,156–1,180) | 0 | 0.000 |
| home | Next.js | 151 | 500 (460–504) | 500 (460–504) | 500 (460–504) | 1,115 (1,103–1,116) | 500 (460–504) | 0 | 0.000 |
| home | SvelteKit | 151 | 636 (488–656) | 636 (488–656) | 636 (488–656) | 810 (733–830) | 636 (488–656) | 0 | 0.000 |
| article | Mote | 151 | 276 (256–284) | 276 (256–284) | 276 (256–284) | 965 (956–969) | 1,022 (1,016–1,026) | 0 | 0.000 |
| article | Exact | 151 | 240 (224–316) | 300 (296–324) | 296 (289–316) | 1,196 (1,186–1,197) | 296 (290–316) | 13 (0–22) | 0.000 |
| article | React SPA | 151 | 1,432 (1,416–1,456) | 1,432 (1,416–1,456) | 1,432 (1,416–1,456) | 1,099 (1,085–1,102) | 1,432 (1,416–1,456) | 0 | 0.000 |
| article | Next.js | 151 | 500 (488–516) | 500 (488–516) | 500 (488–516) | 1,113 (1,107–1,123) | 516 (488–1,165) | 0 (0–7) | 0.000 |
| article | SvelteKit | 151 | 652 (508–676) | 652 (508–676) | 652 (508–676) | 823 (739–852) | 652 (508–676) | 0 | 0.000 |

**Cold load, phone, 412 × 915, unthrottled** (ms, median (fastest–slowest)):

| Page | App | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |
|---|---|---|---|---|---|---|---|---|---|
| home | Mote | 11 (10–16) | 60 (56–264) | 96 (92–268) | 60 (56–264) | 12 (12–18) | 60 (58–264) | 0 | 0.000 |
| home | Exact | 11 (11–13) | 56 (48–60) | 56 (48–60) | 56 (48–60) | 92 (85–97) | 56 (48–60) | 0 | 0.000 |
| home | React SPA | 1 | 72 (64–76) | 72 (64–76) | 72 (64–76) | 10 | 72 (64–76) | 0 | 0.000 |
| home | Next.js | 6 (6–7) | 64 (48–72) | 64 (48–72) | 64 (48–72) | 18 (17–20) | 64 (53–72) | 0 | 0.000 |
| home | SvelteKit | 4 (3–4) | 52 (52–64) | 52 (52–64) | 52 (52–64) | 48 (46–54) | 52 (52–64) | 0 | 0.000 |
| article | Mote | 15 (15–16) | 68 (60–72) | 68 (60–72) | 68 (60–72) | 17 (16–18) | 68 (60–72) | 0 | 0.000 |
| article | Exact | 10 | 52 (52–64) | 52 (52–64) | 52 (52–64) | 86 (85–96) | 52 (52–64) | 0 | 0.000 |
| article | React SPA | 1 | 84 (80–92) | 84 (80–92) | 84 (80–92) | 31 (30–34) | 84 (80–92) | 0 | 0.000 |
| article | Next.js | 5 (5–6) | 60 (56–64) | 60 (56–64) | 60 (56–64) | 18 (17–19) | 60 (56–64) | 0 | 0.000 |
| article | SvelteKit | 3 (3–4) | 60 (52–64) | 60 (52–64) | 60 (52–64) | 48 (46–53) | 60 (52–64) | 0 | 0.000 |

**Cold load, phone, 412 × 915, 4x processor, Slow 4G** (ms, median (fastest–slowest)):

| Page | App | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |
|---|---|---|---|---|---|---|---|---|---|
| home | Mote | 151 | 284 (264–292) | 284 (264–292) | 284 (264–292) | 964 (957–966) | 1,021 (1,017–1,027) | 0 (0–7) | 0.000 |
| home | Exact | 151 | 288 (216–308) | 288 (276–308) | 288 (259–308) | 1,212 (1,210–1,230) | 288 (218–308) | 0 | 0.000 |
| home | React SPA | 151 | 1,172 (1,160–1,180) | 1,172 (1,160–1,180) | 1,172 (1,160–1,180) | 799 (785–809) | 1,172 (1,160–1,180) | 0 | 0.000 |
| home | Next.js | 151 | 472 (460–492) | 472 (460–492) | 472 (460–492) | 1,115 (1,107–1,116) | 472 (460–492) | 0 | 0.000 |
| home | SvelteKit | 151 | 656 (640–660) | 656 (640–660) | 656 (640–660) | 823 (815–831) | 656 (640–660) | 0 | 0.000 |
| article | Mote | 151 | 288 (272–292) | 288 (272–292) | 288 (272–292) | 964 (957–965) | 1,020 (1,017–1,029) | 0 (0–3) | 0.000 |
| article | Exact | 151 | 232 (216–304) | 300 (288–308) | 281 (278–304) | 1,198 (1,184–1,206) | 294 (283–304) | 14 (0–19) | 0.000 |
| article | React SPA | 151 | 1,440 (1,428–1,456) | 1,440 (1,428–1,456) | 1,440 (1,428–1,456) | 1,103 (1,094–1,114) | 1,440 (1,428–1,456) | 0 | 0.000 |
| article | Next.js | 151 | 472 (448–484) | 472 (448–484) | 472 (448–484) | 1,114 (1,104–1,121) | 472 (448–484) | 0 | 0.000 |
| article | SvelteKit | 151 | 652 (644–676) | 652 (644–676) | 652 (644–676) | 830 (816–836) | 652 (644–676) | 0 | 0.000 |

**A press made early** (100 ms after what is pressed was first on the screen, and after the first contentful paint; ms from the press to its result on the screen, median (fastest–slowest); then when the press was made, ms after the page was asked for; then in how many runs the link was followed as a link and the page loaded whole):

| Press | App | Unthrottled: press → result | pressed at | whole-page loads | 4x, Slow 4G: press → result | pressed at | whole-page loads | press + wait: result at |
|---|---|---|---|---|---|---|---|---|
| 1280 × 900: a tag in the sidebar → its list | Mote | 112 (108–113) | 161 (157–173) | 0 of 5 | 301 (285–314) | 377 (369–380) | 5 of 5 | 677 |
| 1280 × 900: a tag in the sidebar → its list | Exact | 123 (95–158) | 149 (145–193) | 0 of 5 | 344 (316–405) | 398 (355–406) | 5 of 5 | 732 |
| 1280 × 900: a tag in the sidebar → its list | React SPA | 36 (35–41) | 177 (168–181) | 0 of 5 | 235 (223–235) | 1,265 (1,253–1,297) | 0 of 5 | 1,491 |
| 1280 × 900: a tag in the sidebar → its list | Next.js | 96 (77–97) | 161 (153–169) | 0 of 5 | 309 (289–328) | 601 (593–633) | 5 of 5 | 921 |
| 1280 × 900: a tag in the sidebar → its list | SvelteKit | 79 (73–94) | 157 (153–166) | 0 of 5 | 286 (281–297) | 609 (597–749) | 5 of 5 | 906 |
| 1280 × 900: the first article → its body | Mote | 129 (112–144) | 161 (157–173) | 0 of 5 | 299 (286–344) | 373 (357–381) | 5 of 5 | 676 |
| 1280 × 900: the first article → its body | Exact | 116 (95–179) | 146 (141–185) | 0 of 5 | 349 (320–364) | 372 (357–445) | 5 of 5 | 721 |
| 1280 × 900: the first article → its body | React SPA | 86 (79–172) | 177 (169–210) | 0 of 5 | 515 (497–525) | 1,269 (1,261–1,285) | 0 of 5 | 1,778 |
| 1280 × 900: the first article → its body | Next.js | 96 (77–109) | 157 (149–165) | 0 of 5 | 316 (294–333) | 597 (594–608) | 5 of 5 | 913 |
| 1280 × 900: the first article → its body | SvelteKit | 81 (62–96) | 153 (145–161) | 0 of 5 | 309 (282–362) | 752 (597–761) | 5 of 5 | 1,043 |
| phone: the first article → its body | Mote | 63 (61–64) | 164 (157–165) | 0 of 5 | 247 (232–259) | 368 (363–385) | 5 of 5 | 617 |
| phone: the first article → its body | Exact | 62 (60–110) | 146 (137–197) | 0 of 5 | 282 (266–294) | 365 (351–380) | 5 of 5 | 646 |
| phone: the first article → its body | React SPA | 57 (55–59) | 169 (165–177) | 0 of 5 | 519 (503–527) | 1,277 (1,261–1,289) | 0 of 5 | 1,784 |
| phone: the first article → its body | Next.js | 61 (59–63) | 161 (149–169) | 0 of 5 | 265 (250–269) | 577 (533–605) | 5 of 5 | 845 |
| phone: the first article → its body | SvelteKit | 61 (53–63) | 160 (149–165) | 0 of 5 | 233 (224–240) | 757 (737–768) | 5 of 5 | 997 |

**Interactions on a page at rest** (ms from the input to the frame that shows its result on the screen; median (fastest–slowest); network unthrottled; the first row is the first press made in a fresh browser, the rest come after it):

1280 × 900, 1x:

| Interaction | Mote | Exact | React SPA | Next.js | SvelteKit |
|---|---|---|---|---|---|
| The first press in the browser: page 2 → its list | 84.9 (70.6–178.6) | 34.7 (33.7–61.8) | 88.2 (77.5–100.8) | 87.1 (83.4–116.0) | 97.1 (68.3–258.1) |
| A tag → its list | 36.3 (34.0–47.4) | 38.4 (36.4–40.0) | 42.0 (35.5–49.4) | 38.5 (33.8–44.2) | 41.2 (34.8–48.2) |
| The first article → its body | 51.4 (50.0–62.8) | 43.6 (33.5–49.8) | 54.9 (40.6–59.1) | 37.0 (35.5–49.6) | 37.8 (32.8–45.5) |
| Back → the list | 27.7 (26.7–29.6) | 29.1 (25.6–29.5) | 28.0 (26.4–28.4) | 28.1 (26.4–28.7) | 27.9 (24.4–44.6) |
| Page 2 → its list | 42.2 (33.6–49.0) | 38.9 (35.5–40.8) | 39.3 (35.5–46.5) | 48.4 (36.1–49.4) | 36.4 (33.2–49.6) |

1280 × 900, 4x:

| Interaction | Mote | Exact | React SPA | Next.js | SvelteKit |
|---|---|---|---|---|---|
| The first press in the browser: page 2 → its list | 95.6 (68.3–97.0) | 67.0 (65.6–75.0) | 108.1 (100.9–115.1) | 96.1 (91.8–112.3) | 93.3 (79.4–117.9) |
| A tag → its list | 39.7 (33.8–45.6) | 54.3 (39.8–55.3) | 46.8 (35.3–49.5) | 61.3 (58.1–71.9) | 40.0 (37.7–49.2) |
| The first article → its body | 82.3 (72.3–121.3) | 109.9 (99.5–139.8) | 111.1 (106.1–117.3) | 64.6 (37.4–87.6) | 56.3 (50.3–64.6) |
| Back → the list | 32.8 (24.7–41.1) | 27.6 (19.9–30.4) | 47.3 (33.2–49.8) | 38.8 (19.0–41.6) | 40.2 (26.0–40.7) |
| Page 2 → its list | 39.3 (38.3–40.3) | 43.3 (35.4–49.6) | 64.7 (50.1–67.9) | 62.7 (58.5–79.8) | 45.7 (33.8–49.5) |

phone, 4x:

| Interaction | Mote | Exact | React SPA | Next.js | SvelteKit |
|---|---|---|---|---|---|
| The first press in the browser: page 2 → its list | 62.6 (52.5–64.8) | 61.8 (53.9–64.8) | 84.3 (83.9–93.1) | 66.4 (58.6–106.2) | 62.1 (56.3–75.6) |
| A tag → its list | 63.5 (51.6–65.5) | 58.3 (50.1–65.1) | 55.1 (53.9–78.4) | 69.2 (57.2–80.6) | 59.5 (54.3–64.8) |
| The first article → its body | 90.1 (86.3–122.1) | 110.9 (90.9–125.2) | 130.9 (103.8–145.6) | 81.1 (72.2–95.3) | 77.6 (57.9–99.7) |
| Back → the list | 36.5 (24.9–41.6) | 24.9 (18.5–28.3) | 46.5 (44.2–60.1) | 42.4 (39.4–47.6) | 29.0 (26.1–41.4) |
| Page 2 → its list | 64.7 (58.7–66.4) | 53.5 (50.5–58.6) | 76.9 (74.3–92.6) | 73.0 (68.0–112.5) | 60.8 (54.8–65.9) |

**Memory, 1280 × 900** (after a collection; median (lowest–highest)):

| App | JS heap, home (MB) | DOM nodes, home | Elements | JS heap after 20 articles (MB) | DOM nodes after 20 | Elements after 20 |
|---|---|---|---|---|---|---|
| Mote | 1.13 | 635 | 299 | 1.50 (1.49–1.50) | 710 (580–780) | 299 |
| Exact | 2.55 | 823 | 376 | 3.83 (3.82–3.88) | 1,097 (822–1,097) | 376 |
| React SPA | 1.76 | 473 | 260 | 3.67 | 823 (473–1,083) | 260 |
| Next.js | 2.46 | 493 | 272 | 3.86 (3.86–3.87) | 972 (577–1,047) | 272 |
| SvelteKit | 1.26 | 658 | 274 | 1.96 | 980 (960–1,030) | 275 |

## What it says

**Slowed, Mote and Exact show the list first; unthrottled, nobody is ahead.** On the slowed
desktop the first article is on the screen at 260 ms in Mote and 308 ms in Exact (their runs
overlap: 224 to 280 against 224 to 356), 500 ms in Next.js and 636 ms in SvelteKit (both wait for
their stylesheet, a second request), and 1,168 ms in the React SPA, which has nothing to show until
its script has come and has asked the API. An article is the same story (276, 296, 500, 652, 1,432),
and so is the phone. Unthrottled, on the machine's own line, all five paint between 52 and 88 ms and
the differences are a frame.

**Mote sends the most.** A first load of home is 152 KB on the wire for Mote, against 48 KB for
SvelteKit, 95 KB for the React SPA, 98 KB for Exact and 179 KB for Next.js (149 KB before the 30 KB
it fetches for the links in view). Mote's is one file in 4 requests (5, 5, 15 and 40 for the
others), but 132 KB of it is the two wasm batteries the kit's `Markdown` reads with (`syntax` and
`re`), written into the page: every page carries them, home too, where nothing is Markdown. The
same app built with the article's body as plain paragraphs is 18 KB on the wire (see the aside
below). Next.js and SvelteKit turn the Markdown into HTML on the server and send no parser at all;
Exact fetches its own (wasm) only when an article is shown; React keeps `marked` in the article's
chunk.

**So Mote's code is all there third of the five, at about a second.** Slowed, the page's code has all arrived
at 785 ms in the React SPA, 810 ms in SvelteKit, 965 ms in Mote, 1,115 ms in Next.js and 1,220 ms in
Exact. Mote's script runs then (the page answers at 1,021 ms). The *answers input* column reads
far better for Exact, Next.js and SvelteKit (308, 500, 636 ms) than for Mote, and that is the
measure, not the pages: it is the end of the last long task, and their scripts come later and run
in tasks under 50 ms, which it does not see. None of the three can answer a press in the page
before its code has come.

**A press made early is answered by a whole new page in all four that draw on the server.** A
hundred milliseconds after the list was painted none of them had its code, so the press on a tag
was followed as a plain link and the page loaded again, in every run of Mote, Exact, Next.js and
SvelteKit. That took 286 ms (SvelteKit), 301 ms (Mote), 309 ms (Next.js) and 344 ms (Exact), which
overlap; counted from when the page was asked for, the tag's list was on the screen at 677 ms in
Mote, 732 ms in Exact, 906 ms in SvelteKit, 921 ms in Next.js. The React SPA answers in the page,
in 235 ms, but there is nothing to press until 1,265 ms: its list is there at 1,491 ms. Unthrottled
every press is answered in the page, and Mote and Exact are the slow ones: 36 ms for React, 79 for
SvelteKit, 96 for Next.js, 112 for Mote, 123 for Exact (Mote's script is still taking the first
drawing over when the press comes).

**At rest, on a fast processor, every interaction is two or three frames in all five.** A frame is
16.7 ms; at 1x every interaction after the first press is between 27 and 55 ms and the rows are ties. Slowed four times on the
desktop: a tag's list takes 40 ms in Mote and SvelteKit, 47 in React, 54 in Exact, 61 in Next.js;
page 2 takes 39 ms in Mote, 43 in Exact, 46 in SvelteKit, 63 in Next.js, 65 in React. **Opening an
article, Mote is third**: 56 ms in SvelteKit and 65 in Next.js, whose servers send the body as
HTML, then 82 in Mote, 110 in Exact and 111 in React, which turn Markdown into elements in the
page. Back is 28 ms in Exact (which keeps what it has shown), 33 in Mote, 39 in Next.js, 40 in
SvelteKit, 47 in React. On the phone's screen at 4x the order is much the same, and Exact is ahead
of Mote on Back (25 against 37 ms) and page 2 (54 against 65), and a tag's list is within a
frame in all five (55 to 69 ms; Mote's 64 is fourth).

**The first press in a fresh browser costs Mote more than Exact.** Page 2, pressed first: 35 ms in
Exact, and 85 to 97 ms in the other four (Mote 85); at 4x, 67 ms in Exact against 93 to 108 (Mote
96). On the phone's screen the five are within 62 to 84 ms.

**Memory: Mote holds the least, SvelteKit next.** After home has loaded: 1.13 MB of JS heap in
Mote, 1.26 in SvelteKit, 1.76 in React, 2.46 in Next.js, 2.55 in Exact. After twenty articles
opened and left: 1.50, 1.96, 3.67, 3.86, 3.83. Mote's page has more DOM nodes at home than React's
or Next.js's (635 against 473 and 493), and fewer than any after the twenty articles (710 against
823 to 1,097).

**One run of 450 gave nothing**: in the first round Mote's page on the desktop, slowed four
times, did not show an article's body within 15 s of the press on its title. Its cell (the
interactions at 1280 × 900, 4x, Mote) is the median of the other four rounds. The same measurement
was then made 37 more times: 36 gave a result, and one stalled the same way, and there the page
could be looked at: the result was in it, and Chrome had marked the page hidden
(`document.visibilityState`) and was drawing it no frames, which the harness waits for. It was seen
in none of the other kinds of run, or the other four apps (about 490 runs); whether Mote's page has
any part in it is not known.

### An aside: the same Mote app without the Markdown batteries

To see what the batteries cost, the Mote app was built once more with one line changed: the
article's body as plain paragraphs (`for para in post.body.split("\n\n")`) in place of
`Markdown text=post.body`. It is not the same app (an article's `**bold**` and `## heading` show
as written), so it is in no table above; five runs each, the same day, the same harness:

| | Mote | Mote, body as plain paragraphs |
|---|---|---|
| Home's HTML on the wire / as read | 150.6 / 259.1 KB | 17.8 / 60.3 KB |
| Slowed desktop, home: first contentful paint | 260 ms | 268 ms |
| code all arrived | 965 ms | 252 ms |
| answers input | 1,021 ms | 312 ms |
| An early press on a tag, slowed: whole-page loads | 5 of 5 | 0 of 5 |
| press → the tag's list | 301 ms | 214 ms |
| JS heap at home, after 20 articles | 1.13, 1.50 MB | 0.96, 1.17 MB |
| At rest, 4x: the first article → its body | 82 ms | 40 ms |

## What this does not say

- **Where Mote loses or only ties, in one place**: bytes sent (the most of the five, but for
  Next.js with its prefetches); when its code has arrived (third of five) and the *answers input*
  column (last but one); an early press unthrottled (fourth of five); opening an article at rest
  (third, behind the two that render Markdown on the server); the first press in a fresh browser
  and, on the phone's screen, Back and page 2 (behind Exact) and a tag (fourth, within a frame); DOM nodes at home (more than React's
  and Next.js's); largest contentful paint on home unthrottled (96 ms against a first paint of 60:
  the others' are the same number); every unthrottled load and every interaction at 1x (ties).
- One machine, one Chrome (Canary, headless), a local network shaped by Chrome's own profile. The
  phone is a phone's screen, touch and user agent on a desktop processor slowed four times, not a
  phone. No Safari, no Firefox, no real network, no repeat visit with a warm cache or a service
  worker (Mote's and Exact's are passed by: the protocol's network profile does not slow a
  worker's own requests).
- Four of the five apps were written for this bench by the same hand, Mote's among them; a
  specialist in any of the other three might write it differently. They are small, and here to be
  read. Exact's is its authors' own and does more: sign-in, an editor, profiles, favourites and
  follows are in its 77 KB of script and its 12 KB stylesheet, and none of that is in the other
  four. It also keeps the list's page in the page's state, not in the address.
- The API is beside every server: what a server asks it for costs a millisecond. Slowed, only
  what the browser asks for is slowed, so the React SPA and Exact pay the slow line for the API's
  answers and the other three pay it for their own server's.
- The servers differ in what they do for a request: Mote, Next.js and SvelteKit draw the page each
  time (first byte at 3 to 16 ms unthrottled), Exact draws it once a minute, the React SPA's host
  sends a file. None was put under load. Exact and the React SPA's host speak brotli for
  everything; SvelteKit for its files; Mote and Next.js speak gzip.
- *Answers input* is when the main thread was last busy for 50 ms or more, not a press tried.
  *Code all arrived* is when the last script file had come, not when it had run. The early press
  is one press at one moment: a press at 500 ms or at a second would find each app in another
  state, and nothing here measures when each first answers a press in the page.
- Next.js fetches for every link it can see (32 requests on home), and SvelteKit begins to fetch
  when a pointer rests on a link or a finger comes down; both are their defaults, both help the
  interactions above, and the first costs the 30 KB counted above.
- Every app asks for the one avatar picture once for each place it is shown (8 to 20 requests of
  200 to 400 bytes: the "pictures" column). It is the same file in all five and is not in any time
  above.
- An interaction at rest is timed with the API at no distance. On a real line, the three that ask
  their own server (Mote, Next.js, SvelteKit) and the two that ask the API (React, Exact) all wait
  one round trip more, except where Exact shows what it kept.
- The heap and the node counts are Chrome's own, after a collection it was asked for.
