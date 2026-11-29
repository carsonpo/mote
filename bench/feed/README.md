# Shelf: a feed of pictures

`tests/pages/shelf` is a shopping feed written in Mote: a rail, a search
pill, a hero that turns, shelves of stores and products, a grid of
categories, all with invented data. `run.sh` builds it, serves it from this
machine, loads it in a fresh browser profile and prints what it cost. Any
other page given by its address is loaded the same way and measured beside
it.

## What was measured (2026-11-12)

Chrome Canary 160, headless with the GPU on, 1280 × 900, an empty profile for
every load, the network shaped to 10 Mbit/s and 40 ms. Medians of three
loads. "Loaded" is the load event plus two seconds with nothing arriving.
The scroll is top to bottom over six seconds, a step each frame.

| | Full speed | Processor slowed 4× |
|---|---|---|
| requests | 55 | |
| transferred | 1.5 MB | |
| of which document | 33 KB | |
| of which scripts | 0 (27 KB, inside the document) | |
| of which images | 1.5 MB | |
| first contentful paint | 120 ms | 160 ms |
| largest contentful paint | 464 ms | 476 ms |
| total blocking time | 0 ms | 0 ms |
| script time | 27 ms | 80 ms |
| style and layout time | 15 ms | 58 ms |
| JS heap | 1.3 MB | |
| elements | 833 | |
| scroll, frames a second | 60 | 60 |
| scroll, frames over 25 ms | 0 of 361 | |

## Reading the numbers

- **The page is served from the same machine.** The network is shaped, but a
  connection to localhost still has no TLS handshake, no DNS and no server
  think time, so the paint times are some hundreds of milliseconds better
  than the same page would be from a host across the internet.
- **The pictures are not photographs.** They are drawn by ffmpeg's
  generators at about the size of product photos (121 of them, 34 KB each on
  average).
- **`mote serve` does not compress.** The 33 KB document would be about
  10 KB from a host that does.
- **A built Mote app also fetches everything it ships into its cache** after
  the page is up (4.1 MB here), so that it opens offline. That is not in the
  transferred figure, which stops when the page is loaded.
- Measuring another page beside it compares two different programs: one that
  does more (sign-in, a cart, analytics, consent) costs more for that, not
  only for how it is built.

`run.sh` writes every run to `out/results.jsonl` (not kept in the
repository).
