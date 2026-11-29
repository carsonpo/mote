# Charts

What the kit's charts cost on large data ([../../docs/charts.md](../../docs/charts.md)): frames
while zooming and panning, the time to the first picture, memory, and bytes.

`bench/charts/run.sh [runs]` builds [tests/charts_big/app.mote](../../tests/charts_big/app.mote)
and drives it as the test `real_charts_big` does (`tests/charts_big.real.mjs`, with `BENCH=1`):
the wheel with Ctrl to zoom in twelve times, a drag of 300 px over a second, the wheel to zoom
out; every frame is timed while it happens. The page:

| Case | Data |
|---|---|
| line | a million minutes (`{t, v}` as columns), `LineChart … scale="utc" zoom` |
| scatter | 200,000 points (columns), `ScatterChart … zoom` |
| bars | 50,000 categories (columns), `BarChart … zoom` |
| heat map | 1000 × 1000 cells (three columns of a million), `HeatMap … zoom` |
| feed | a row pushed every 16 ms (`every 16`), the oldest let go past 600 |
| table | 200 rows of a `for … virtual` list, each with a `Sparkline` of 30 numbers |

Measured 2026-11-28 on an Apple M3 Ultra (macOS 26.5.1) in Chrome for Testing 149.0.7827.55's
headless shell, software-rendered (no GPU), 940 × 900 at density 1; two runs, the second shown
where they differ.

## Frames

**paint** is what one picture costs the page's main thread (the draw list onto the canvas, the
axes' words measured and written); **picture** is the worker's work for one view (the battery:
the reduction, the layout, the draw list); **round trip** is from asking for a view to having it
(the worker's queue, copying in and out, and the picture). **frames** are the gaps between frames
while it was driven: the median, the 95th percentile and the longest, and how many were longer
than 34 ms (two frames).

| Case | paint p50 / p95 | picture p50 / p95 | round trip p50 / p95 | frame gap p50 / p95 / max | over 34 ms |
|---|---|---|---|---|---|
| (nothing being done) | | | | 10.6 / 25.6 / 27.3 ms | 0 of 191 |
| line, 1,000,000 points | 0.1 / 0.3 ms | 4.0 / 7.8 ms | 4.0 / 11.4 ms | 10.8 / 27.1 / 74.1 ms | 1 of 239 |
| scatter, 200,000 | 0.2 / 0.8 ms | 0.5 / 13.7 ms | 2.8 / 13.8 ms | 6.4 / 16.7 / 27.4 ms | 0 of 476 |
| bars, 50,000 | 0.1 / 0.5 ms | 2.2 / 3.3 ms | 2.4 / 4.4 ms | 10.9 / 27.1 / 83.5 ms | 1 of 176 |
| heat map, 1000 × 1000 | 0.1 / 0.2 ms | 9.7 / 15.8 ms | 9.8 / 15.9 ms | 10.2 / 18.2 / 27.3 ms | 0 of 148 |
| feed, 60 rows a second | 0.1 / 0.3 ms | 0.1 / 0.2 ms | 1.2 / 1.8 ms | 10.8 / 26.7 / 77 ms | 2 of 256 |

**What this says.** The page's share of a frame is under a millisecond in every case: the
charts never hold a frame up. A new view of a million points takes the worker 4 to 8 ms (the
pyramid gives each pixel column's least and most in a few steps, so this hardly grows with the
rows); a 1000 × 1000 grid 10 to 16 ms (the coarse level is laid out a cell a pixel); a fed line
a tenth of a millisecond a row. While a view is on its way, the last picture is drawn moved and
stretched, so a slower answer is a frame of slightly stale detail, not a dropped frame.

**Where it is slow, or this does not say.** The frame gaps are the headless shell's: with nothing
at all to do, its frames already come 10 to 26 ms apart (it has no display to keep time to), so
these runs show that the charts add almost nothing to that, not that a phone keeps 60 frames a
second. One frame in two to three hundred took 70 to 90 ms in the line, bar and feed runs; the
page's own lists are tens of megabytes there (a million-row walk made by the page), and those
frames are not the charts' paints (all under 1 ms), most likely a collection of that garbage,
but this was not proven. Nothing here was measured on a phone or with a GPU.

## First picture

From the page's start to each chart's first paint, in the same page (the charts start together):
the line 304 to 315 ms, the scatter 322 to 333 ms, the bars 324 to 336 ms, the heat map 410 to
422 ms. That includes making the data itself (the page builds a million-point walk, 200,000
points and a million cells in its own code first) and turning it into columns once; a page
handed the data from the network pays its parsing instead.

## Memory

| | |
|---|---|
| the page's heap | 103 MB (most of it the page's own data: a million rows of a walk, three million numbers of the grid, …) |
| the plot battery (the line, the scatter, the bars, the sparklines) | 54 MB |
| the fuller battery (the heat map) | 78 MB |

A battery's memory is wasm memory, which never shrinks; a chart that goes (a row scrolled away)
gives its blocks back to be used again. The heat map holds its grid and the coarser grids over it
(a third more). Blocks are a power of two, so a column of a million (8 MB) takes 8 MB and one of
1.5 million takes 16.

## Many small charts

Of the table's 200 sparklines, 18 are made (those in view and a few either side); scrolled to the
end, still 18, and the worker holds the data of 23 charts (those 18 and the page's five large
ones): the ones scrolled away let theirs go.

## Bytes

| | raw | deflated |
|---|---|---|
| `batteries/plot` (the common charts) | 97,904 | 40,846 (54,448 as the page's base64) |
| `batteries/layouts` (all of the above, and the rarer charts) | 165,047 | 67,099 |
| `runtime/page/chart.mote` (part `CH`) | 50,444 | 19,411 (gzip) |
| a page with nothing | 860 | 505 (gzip) |
| the same with one `LineChart` | 120,693 | 66,881 (gzip) |
| the same with one `PieChart` (both batteries) | 207,678 | 133,929 (gzip) |
| the usage panel's page (`tests/e2_usage`), before | 223,679 | 106,055 (gzip) |
| the same, after | 316,843 | 165,324 (gzip) |

A page that draws no chart is the same, byte for byte, as before (checked on the kit's pages,
`tests/surface`, `tests/grammar`, `tests/markup_try`, `examples/kreative/designs`). The usage
panel's charts are bars only, so it carries the plot battery and not the fuller one: 93 kB more
before compression and 59 kB more after, where it was drawing its charts with SVG masks before.
