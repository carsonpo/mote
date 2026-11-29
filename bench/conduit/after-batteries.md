# Mote's Conduit after the batteries left the page

Not published numbers: [README.md](README.md) and [results.json](results.json) are as they were.
This is Mote alone, measured again after `mote build` stopped writing a page's batteries into its
HTML (CHANGELOG.md, "Batteries are files of the build"): the same app ([mote/app.mote](mote/app.mote),
unchanged), built by two compilers and measured side by side.

- **before**: the build the published run measured (`mote-dist` of its work folder, made by the
  compiler at `7464764`). Its bytes here are the published ones to the tenth of a KB (home 150.6 KB of
  HTML, 151.9 KB before pictures, 4 requests), so the two runs can be read together.
- **after**: the same source built by this branch's compiler (`batteries`, at `abb21b9`).

## How it was measured

```sh
mote build bench/conduit/mote/app.mote --out /tmp/after          # this branch's compiler
SOFTBENCH=… BEFORE=<the published run's work/mote-dist> AFTER=/tmp/after RUNS=5 bench/conduit/before-after.sh
```

[before-after.sh](before-after.sh) is run.sh for two builds of Mote and nothing else: the same API
(`api/server.ts`, Bun 1.4.2), each build served by its own back end (`bun server/main.js`), the same
[measure.mjs](measure.mjs) through `tests/real.mjs`, a fresh Chrome with a profile of its own for
every run, both servers warmed as run.sh warms them. It uses ports of its own (6168 the API, 6154
after, 6159 before), because run.sh's are fixed (6100 to 6105, all five apps) and were in use. Each
round measures "after" and then "before", so what else the machine was doing fell on both alike.
Five rounds, 260 runs, every one of which gave a result.

2026-11-29, the same machine (Apple M3 Ultra, 96 GB, macOS 26.5.1) and the same Chrome (160.0.8191.0
Canary, headless, with its GPU) as the published run. The machine was not idle (other work was
running on it; load average about 7 of 28 cores), as the "before" columns show by being the
published ones within a few milliseconds. A cell is the median, then the fastest and slowest run.

One thing is measured that run.sh does not: the presses made early and the interactions at rest are
measured a second time **with no service worker** (`NOSW=1`: the page is told the browser has none).
The protocol's network profile does not slow a service worker's own requests, so in the first set a
worker that is being installed fetches what it stores (the page; and now the batteries) at the
machine's speed, and a slowed page that asks for a battery a moment later finds it in the browser's
cache. On a real slow connection the worker's fetches are slow too. The second set is what the page
does by itself; a real first visit lies between the two, nearer the second the sooner the press.

## What changed

**Bytes on the wire, first load, 1280 × 900, unthrottled** (KB, median; as sent / as read):

| Page | Build | HTML | Batteries (wasm) | Manifest, icons | All but pictures | Requests (no pictures) | Pictures (requests, KB) |
|---|---|---|---|---|---|---|---|
| home | before | 150.6 / 259.1 | 0.0 / 0.0 | 1.2 | 151.9 / 259.7 | 4 | 20, 7.9 |
| home | after | 29.9 / 102.6 | 0.0 / 0.0 | 1.2 | 31.2 / 103.2 | 4 | 20, 7.9 |
| article | before | 150.2 / 253.9 | 0.0 / 0.0 | 1.2 | 151.4 / 254.5 | 4 | 18, 7.2 |
| article | after | 29.5 / 97.5 | 118.9 / 301.4 | 1.2 | 149.6 / 399.5 | 6 | 18, 7.2 |

**Cold load, 1280 × 900, unthrottled** (ms, median (fastest–slowest)):

| Page | Build | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |
|---|---|---|---|---|---|---|---|---|---|
| home | before | 11 (11–13) | 60 (56–64) | 96 (92–100) | 60 (56–64) | 13 (12–14) | 60 (57–64) | 0 | 0.000 |
| home | after | 9 (8–10) | 52 (52–60) | 88 (84–96) | 52 (52–60) | 9 (9–10) | 54 (53–60) | 0 | 0.000 |
| article | before | 15 (15–16) | 64 (56–68) | 64 (56–68) | 64 (56–68) | 17 (16–18) | 64 (59–68) | 0 | 0.000 |
| article | after | 15 (14–16) | 64 (60–68) | 64 (60–68) | 64 (60–68) | 20 (18–22) | 64 (64–68) | 0 | 0.000 |

**Cold load, 1280 × 900, 4x processor, Slow 4G** (ms, median (fastest–slowest)):

| Page | Build | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |
|---|---|---|---|---|---|---|---|---|---|
| home | before | 151 | 264 (252–284) | 264 (252–284) | 264 (252–284) | 967 (965–967) | 1,019 (1,018–1,020) | 0 | 0.000 |
| home | after | 151 | 264 (256–268) | 268 (256–280) | 264 (256–268) | 313 (312–314) | 366 (364–366) | 0 | 0.000 |
| article | before | 151 | 272 (248–284) | 272 (248–284) | 272 (248–284) | 964 (958–967) | 1,019 (1,010–1,020) | 0 | 0.000 |
| article | after | 151 | 260 (256–280) | 280 (260–280) | 270 (260–280) | 980 (973–983) | 371 (364–372) | 0 (0–2) | 0.000 |

**Cold load, phone, 412 × 915, unthrottled** (ms, median (fastest–slowest)):

| Page | Build | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |
|---|---|---|---|---|---|---|---|---|---|
| home | before | 10 (8–16) | 64 (56–68) | 100 (92–100) | 64 (56–68) | 11 (10–18) | 64 (56–68) | 0 | 0.000 |
| home | after | 8 (7–8) | 56 (48–60) | 88 (80–92) | 56 (48–60) | 8 (8–9) | 56 (53–60) | 0 | 0.000 |
| article | before | 15 (15–16) | 56 (56–60) | 56 (56–60) | 56 (56–60) | 16 (16–18) | 60 (58–61) | 0 | 0.000 |
| article | after | 13 (13–14) | 56 (56–100) | 56 (56–100) | 56 (56–100) | 20 (19–20) | 61 (60–100) | 0 | 0.000 |

**Cold load, phone, 412 × 915, 4x processor, Slow 4G** (ms, median (fastest–slowest)):

| Page | Build | First byte | First contentful paint | Largest contentful paint | List (or article body) on screen | Code all arrived | Answers input | Blocking time | Layout shift |
|---|---|---|---|---|---|---|---|---|---|
| home | before | 151 | 268 (252–276) | 268 (252–276) | 268 (252–276) | 965 (965–968) | 1,018 (1,017–1,021) | 0 | 0.000 |
| home | after | 151 | 272 (264–284) | 272 (264–284) | 272 (264–284) | 314 (312–314) | 364 (361–365) | 0 | 0.000 |
| article | before | 151 | 272 (224–288) | 272 (256–288) | 272 (254–288) | 966 (965–967) | 1,017 (1,017–1,022) | 0 | 0.000 |
| article | after | 151 | 264 (248–308) | 264 (260–308) | 264 (248–308) | 983 (972–1,010) | 369 (364–371) | 0 (0–2) | 0.000 |

**A press made early, with the app's service worker installing as it does** (100 ms after what is pressed was first on the screen, and after the first contentful paint; ms from the press to its result on the screen, median (fastest–slowest); when the press was made, ms after the page was asked for; in how many runs the link was followed as a link and the page loaded whole; in how many the press had no answer):

| Press | Build | Unthrottled: to the result | pressed at | loaded whole | no answer | 4x, Slow 4G: to the result | pressed at | loaded whole | no answer | 4x, Slow 4G: result on screen, ms after the page was asked for |
|---|---|---|---|---|---|---|---|---|---|---|
| 1280 × 900: a tag in the sidebar → its list | before | 111 (93–113) | 161 (154–161) | 0 of 5 | 0 of 5 | 293 (283–307) | 371 (361–384) | 5 of 5 | 0 of 5 | 667 |
| 1280 × 900: a tag in the sidebar → its list | after | 110 (94–111) | 157 (153–165) | 0 of 5 | 0 of 5 | 229 (212–308) | 372 (367–385) | 0 of 5 | 0 of 5 | 614 |
| 1280 × 900: the first article → its body | before | 127 (112–130) | 165 (157–169) | 0 of 5 | 0 of 5 | 303 (283–328) | 365 (357–369) | 5 of 5 | 0 of 5 | 668 |
| 1280 × 900: the first article → its body | after | 112 (105–129) | 161 (149–237) | 0 of 5 | 0 of 5 | 314 (224–327) | 369 (361–388) | 0 of 5 | 0 of 5 | 675 |
| phone: the first article → its body | before | 61 (61–63) | 160 (157–165) | 0 of 5 | 0 of 5 | 235 (232–252) | 369 (348–384) | 5 of 5 | 0 of 5 | 612 |
| phone: the first article → its body | after | 62 (58–64) | 153 (149–162) | 0 of 5 | 0 of 5 | 245 (230–247) | 369 (352–373) | 0 of 5 | 0 of 5 | 605 |

**Interactions on a page at rest, with the app's service worker installing as it does** (ms from the input to the frame that shows its result; median (fastest–slowest); network unthrottled):

| Where | Build | First press in the browser (page 2) | A tag → its list | The first article → its body | Back → the list | Page 2 → its list |
|---|---|---|---|---|---|---|
| 1280 × 900 | before | 78.1 (69.7–90.9) | 39.9 (36.6–40.9) | 53.3 (50.1–65.0) | 26.9 (26.4–28.6) | 37.6 (35.3–49.3) |
| 1280 × 900 | after | 77.3 (70.6–89.7) | 38.1 (33.2–41.8) | 53.5 (49.0–65.7) | 26.7 (25.9–27.7) | 35.2 (33.6–48.7) |
| 1280 × 900, 4x processor | before | 77.7 (71.2–94.0) | 40.5 (38.2–42.4) | 77.1 (70.3–81.6) | 26.7 (26.5–40.6) | 41.3 (37.1–49.5) |
| 1280 × 900, 4x processor | after | 87.7 (75.6–99.4) | 41.0 (38.0–48.4) | 81.7 (74.3–156.5) | 26.4 (23.8–40.8) | 39.8 (34.5–44.9) |
| phone, 4x processor | before | 54.3 (53.0–64.5) | 59.9 (52.8–64.4) | 97.4 (83.1–113.2) | 27.4 (23.5–28.7) | 51.4 (50.2–64.3) |
| phone, 4x processor | after | 58.9 (52.7–64.9) | 53.2 (50.2–60.8) | 92.2 (83.9–95.5) | 28.5 (25.1–39.3) | 53.9 (50.5–60.4) |

**A press made early, with no service worker** (100 ms after what is pressed was first on the screen, and after the first contentful paint; ms from the press to its result on the screen, median (fastest–slowest); when the press was made, ms after the page was asked for; in how many runs the link was followed as a link and the page loaded whole; in how many the press had no answer):

| Press | Build | Unthrottled: to the result | pressed at | loaded whole | no answer | 4x, Slow 4G: to the result | pressed at | loaded whole | no answer | 4x, Slow 4G: result on screen, ms after the page was asked for |
|---|---|---|---|---|---|---|---|---|---|---|
| 1280 × 900: a tag in the sidebar → its list | before | 96 (95–111) | 161 (153–165) | 0 of 5 | 0 of 5 | 287 (278–295) | 373 (365–376) | 5 of 5 | 0 of 5 | 660 |
| 1280 × 900: a tag in the sidebar → its list | after | 95 (84–97) | 157 (153–165) | 0 of 5 | 0 of 5 | 299 (212–314) | 369 (359–375) | 0 of 5 | 0 of 5 | 658 |
| 1280 × 900: the first article → its body | before | 113 (110–113) | 157 (152–165) | 0 of 5 | 0 of 5 | 287 (267–304) | 365 (356–373) | 5 of 5 | 0 of 5 | 651 |
| 1280 × 900: the first article → its body | after | 112 (109–113) | 157 (149–157) | 0 of 5 | 0 of 5 | 932 (860–953) | 369 (352–373) | 0 of 5 | 0 of 5 | 1301 |
| phone: the first article → its body | before | 60 (59–63) | 157 (153–173) | 0 of 5 | 0 of 5 | 239 (231–254) | 365 (353–372) | 5 of 5 | 0 of 5 | 600 |
| phone: the first article → its body | after | 60 (59–63) | 153 (149–165) | 0 of 5 | 0 of 5 | 863 (856–884) | 373 (353–437) | 0 of 5 | 0 of 5 | 1237 |

**Interactions on a page at rest, with no service worker** (ms from the input to the frame that shows its result; median (fastest–slowest); network unthrottled):

| Where | Build | First press in the browser (page 2) | A tag → its list | The first article → its body | Back → the list | Page 2 → its list |
|---|---|---|---|---|---|---|
| 1280 × 900 | before | 71.6 (67.2–76.0) | 39.0 (34.0–46.5) | 54.8 (40.6–56.6) | 26.1 (24.3–27.5) | 37.5 (35.3–49.1) |
| 1280 × 900 | after | 79.7 (71.1–88.1) | 41.4 (37.6–44.9) | 52.0 (46.2–54.3) | 26.7 (25.9–27.4) | 39.6 (34.9–41.7) |
| 1280 × 900, 4x processor | before | 81.9 (77.8–89.2) | 46.2 (40.4–49.3) | 79.8 (70.3–82.1) | 26.2 (25.0–28.1) | 39.4 (34.2–48.7) |
| 1280 × 900, 4x processor | after | 81.3 (73.5–96.7) | 44.5 (39.0–46.3) | 78.7 (73.8–82.0) | 26.4 (22.3–27.3) | 37.1 (35.0–48.8) |
| phone, 4x processor | before | 56.6 (53.0–59.2) | 64.3 (54.5–65.4) | 94.5 (83.1–95.9) | 26.6 (24.5–27.4) | 56.1 (53.9–59.7) |
| phone, 4x processor | after | 58.8 (50.8–65.4) | 60.8 (53.0–63.0) | 94.0 (90.5–111.8) | 25.4 (24.1–27.2) | 57.4 (52.1–62.9) |

## What it says

**Home no longer carries what it does not use.** Its HTML is 29.9 KB on the wire where it was 150.6
(31.2 KB before pictures, where it was 151.9), in the same 4 requests: no battery is asked for. On
the slowed desktop its code has all arrived at 313 ms where it took 967, and it answers input at
366 ms where it took 1,019; on the slowed phone 314 and 364, from 965 and 1,018. First paint is
where it was (the page is drawn ahead either way). The page is not down to the 17.8 KB of the same
app with its article as plain text: the kit's `Markdown` (its own code, in Mote) and the driver of
`syntax` are still in the script.

**An article costs what it did, in three requests where it was one.** 149.6 KB before pictures
where it was 151.4: the page (29.5 KB) and the two batteries it is drawn with, `syntax` and `re`
(118.9 KB together, gzipped by the back end; the files are kept for good, so the next article, and
the next build that does not change them, sends 29.5). The back end names both in the head of the
page it drew, so they are asked for as the page arrives: the code has all arrived at 980 ms on the
slowed desktop where it took 964 (16 ms later: three answers where there was one), and the page
answers input at 371 ms where it took 1,019.

**A press made early is the page's own, not a page loaded whole.** Slowed, the published build's
script had not arrived when the press came (it arrived at 967 ms; the press came at about 370), so
the link was followed as a link in 5 runs of 5 and the page loaded again. Now the script is there:
0 of 5 load whole, and none is lost. A tag's list is on the screen 229 ms after the press where the
reload took 293.

**Where it is worse, plainly.** The first article ever opened *by a press in the page*, on a slow
connection, before the batteries are in the browser: with no service worker, 932 ms from the press
on the slowed desktop and 863 on the slowed phone, where the published build's reload took 287 and
239. The page asks for `syntax` (and `re`) when the article's Markdown is first drawn, and on Slow 4G
121 KB is some 600 ms. It is paid once: the files are kept, and every article after is as fast as
before. With the service worker installing as it does in this harness (unslowed), the same press
takes 314 and 245 ms, level with before; on a real slow connection the worker is slowed too, and a
press in the first second or so of a first visit waits as in the "no service worker" row. Unslowed,
nothing differs: an article opened at rest at 4x takes 81.7 ms with the worker and 78.7 without,
where it took 77.1 and 79.8.

**One more first view, not Conduit's:** a page whose own top-level line runs a pattern, and that is
drawn by its script (not `render=ahead`), waits for `re` before it starts, and the file is a second
request. A page of one `derive` with `re.replace`, slowed (4x, Slow 4G, no service worker, ten cold
loads of each build, same back end): first contentful paint at 656 ms (652–688) where it was 540
(536–588), 66.4 KB on the wire where it was 67.6. That is one round trip more on the first view,
for a page of 5.6 KB (it was 66.4) on every later one. Conduit has no such line: its patterns are
inside the Markdown's links, which are drawn when `re` arrives.

**Not measured again:** memory (nothing in this change is about it).
