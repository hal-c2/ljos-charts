# Results: Ljós Charts against ECharts

Measured on 2026-11-28 with `node bench/run.mjs --rounds 3` (see [README.md](README.md) for how).
The raw runs are in [results.json](results.json); `node bench/summary.mjs` prints this table.

## In short

- **Where Ljós loses.**
  - Appending to one long line: at 100 000 + 10 000 points a frame, ECharts canvas is fastest
    (2.5 fps median, against 1.9 native and 1.6 on ljos-web). At 10 000 + 1 000 all four are
    within noise of each other (7.6–8.6 fps).
  - First paint: ECharts paints first in nearly every case (150–560 ms). Ljós takes
    290–1250 ms natively (window, GPU and QML start-up) and 340–4300 ms on ljos-web (the wasm
    module and the QML scene).
  - Many lines on the web, in the table below: at 500 × 500 and 1000 × 1000, ljos-web was
    slower than ECharts (1.2 fps against 1.9–2.8; 0.4 against 0.6) and held the most memory
    (1.45 GB at 1000 × 1000). Since series reach the core as columns it is level or ahead
    (2.0 against 1.8; 0.7 against 0.6; 921 MB), *The web, series as columns*.
  - Native scatter of 1 000 points is still no faster than the browsers (55 fps against 55–59,
    *Native, before and after*).
  - Many lines natively hold the most memory of any native case: 750 MB at 1000 × 1000
    (1 GB before a line's points were hit as one run, *Native, a line's points as one compact run*).
  - The native rows for many lines in the table below were wrong: the chart drew nothing (see
    *Native, before and after*). Measured again with the lines drawn, native is 8.5 fps at
    500 × 500 and 1.9 at 1000 × 1000. That is still ahead of every browser, but not the 100 fps
    the table showed.
- **Where Ljós wins.**
  - Many lines natively: 8.5 fps at 500 × 500 and 1.9 at 1000 × 1000, where every browser chart
    is under 3 fps and 0.7 fps (measured 2026-11-29, not interleaved with the browsers).
  - Native scatter of 10 000 points: 48 fps since the declarative API, against 14–17 for ECharts
    on 2026-11-28.
  - 100 000 scattered points: native 6 fps and ljos-web 2.5, against ECharts canvas 1.3 and
    SVG 0.9.
  - Scatter of 10 000 points on ljos-web: 27 fps, against 14–17.
  - Memory: the native process holds 75–215 MB in every case except append 100k (535 MB). Each
    browser holds 500 MB–1.4 GB.

## Table

Medians over 3 rounds. "fps" is the frames timed in the 3 s run, with the range over rounds.
Frame times are the gaps between frames. Peak RSS covers the whole process tree: the native
binary, or the browser and its renderer and GPU processes. The load is the 1-minute load
average before each run.

AMD RYZEN AI MAX+ 395 w/ Radeon 8060S, 32 threads, 94 GB, Linux 7.2.15-1-omarchy; 3 rounds of 3000 ms each.

| case | implementation | fps (median, range) | frame p50 / p95 / max ms | first paint ms | peak RSS MB | load (1 min) |
|---|---|---|---|---|---|---|
| lines 100×100 | native | 36.5 (24.3–46.0) | 27 / 35 / 40 | 506 | 84 | 34–84 |
| lines 100×100 | ljos-web | 28.5 (21.0–35.9) | 33 / 50 / 50 | 379 | 520 | 33–84 |
| lines 100×100 | echarts-canvas | 28.8 (15.2–38.9) | 33 / 50 / 267 | 240 | 630 | 33–85 |
| lines 100×100 | echarts-svg | 38.2 (22.4–55.0) | 33 / 33 / 150 | 216 | 713 | 33–84 |
| lines 500×500 | native | 106.0 (93.5–111.4) | 9 / 11 / 18 | 409 | 76 | 30–85 |
| lines 500×500 | ljos-web | 1.2 (0.9–1.6) | 867 / 883 / 883 | 1329 | 780 | 32–84 |
| lines 500×500 | echarts-canvas | 1.9 (0.6–2.8) | 383 / 1233 / 1233 | 273 | 705 | 32–86 |
| lines 500×500 | echarts-svg | 2.8 (0.9–4.5) | 283 / 1050 / 1050 | 261 | 880 | 30–85 |
| lines 1000×1000 | native | 103.3 (94.0–110.9) | 9 / 12 / 20 | 405 | 75 | 28–86 |
| lines 1000×1000 | ljos-web | 0.4 (0.2–0.4) | 3000 / 3000 / 3000 | 4267 | 1450 | 27–85 |
| lines 1000×1000 | echarts-canvas | 0.6 (0.2–0.6) | 2417 / 2417 / 2417 | 154 | 936 | 29–85 |
| lines 1000×1000 | echarts-svg | 0.6 (0.5–1.1) | 2383 / 2383 / 2383 | 184 | 1208 | 29–81 |
| scatter 1000 | native | 46.3 (23.3–60.2) | 17 / 37 / 54 | 289 | 76 | 26–81 |
| scatter 1000 | ljos-web | 55.0 (53.7–60.0) | 17 / 17 / 83 | 620 | 523 | 26–80 |
| scatter 1000 | echarts-canvas | 58.3 (28.4–58.7) | 17 / 17 / 100 | 270 | 513 | 25–78 |
| scatter 1000 | echarts-svg | 58.7 (37.7–59.0) | 17 / 17 / 67 | 207 | 548 | 26–82 |
| scatter 10000 | native | 14.3 (7.3–19.3) | 59 / 120 / 196 | 661 | 101 | 25–86 |
| scatter 10000 | ljos-web | 27.0 (16.7–38.5) | 33 / 50 / 83 | 335 | 557 | 25–86 |
| scatter 10000 | echarts-canvas | 16.7 (8.3–24.4) | 50 / 100 / 183 | 220 | 645 | 27–84 |
| scatter 10000 | echarts-svg | 13.9 (6.1–27.4) | 67 / 117 / 250 | 388 | 755 | 27–86 |
| scatter 100000 | native | 6.0 (6.0–6.0) | 149 / 268 / 504 | 1022 | 214 | 35–35 |
| scatter 100000 | ljos-web | 2.5 (1.7–3.6) | 383 / 483 / 483 | 842 | 753 | 27–83 |
| scatter 100000 | echarts-canvas | 1.3 (0.9–2.2) | 700 / 1233 / 1233 | 262 | 959 | 26–73 |
| scatter 100000 | echarts-svg | 0.9 (0.7–1.2) | 1283 / 1550 / 1550 | 350 | 1135 | 29–88 |
| append 1000+100 | native | 30.2 (19.6–38.8) | 34 / 50 / 61 | 642 | 112 | 50–87 |
| append 1000+100 | ljos-web | 37.6 (29.7–44.1) | 17 / 67 / 100 | 403 | 544 | 48–88 |
| append 1000+100 | echarts-canvas | 34.9 (25.9–56.7) | 17 / 50 / 217 | 556 | 564 | 54–87 |
| append 1000+100 | echarts-svg | 29.2 (20.7–53.4) | 17 / 100 / 267 | 422 | 565 | 52–86 |
| append 10000+1000 | native | 7.6 (7.3–13.9) | 112 / 266 / 269 | 1253 | 161 | 46–86 |
| append 10000+1000 | ljos-web | 8.6 (5.5–13.6) | 100 / 217 / 250 | 608 | 548 | 43–86 |
| append 10000+1000 | echarts-canvas | 8.1 (6.8–17.9) | 100 / 267 / 367 | 385 | 630 | 43–86 |
| append 10000+1000 | echarts-svg | 8.2 (7.0–19.9) | 83 / 267 / 367 | 322 | 674 | 48–86 |
| append 100000+10000 | native | 1.9 (1.9–2.3) | 534 / 655 / 655 | 739 | 535 | 41–87 |
| append 100000+10000 | ljos-web | 1.6 (1.4–1.6) | 667 / 850 / 850 | 1409 | 810 | 41–87 |
| append 100000+10000 | echarts-canvas | 2.5 (1.5–3.5) | 317 / 883 / 883 | 505 | 1016 | 42–85 |
| append 100000+10000 | echarts-svg | 1.5 (1.4–3.6) | 467 / 1017 / 1017 | 358 | 967 | 40–84 |

## Native, before and after (2026-11-29)

The declarative API (`ChartData` filled in Rust by `Workload`, no JSON text) and the core's
layout changes, against the build before them (6f90f8c). Run with
`node bench/run.mjs --rounds 3 --impl native-before,native`, the two interleaved, 1-minute
load 19–69. The raw runs are in [results-native-2026-11-29.json](results-native-2026-11-29.json).

| case | implementation | fps (median, range) | frame p50 / p95 / max ms | first paint ms | peak RSS MB |
|---|---|---|---|---|---|
| lines 100×100 | before | 49.8 (40.2–59.2) | 19 / 27 / 38 | 362 | 82 |
| lines 100×100 | after | 58.4 (37.2–60.1) | 17 / 20 / 25 | 318 | 84 |
| lines 500×500 | before | *drew nothing* (110.2) | 9 / 10 / 11 | 325 | 78 |
| lines 500×500 | after | 8.5 (6.2–10.9) | 120 / 135 / 154 | 493 | 321 |
| lines 1000×1000 | before | *drew nothing* (109.3) | 9 / 10 / 17 | 382 | 77 |
| lines 1000×1000 | after | 1.9 (1.4–2.5) | 543 / 644 / 644 | 526 | 1058 |
| scatter 1000 | before | 47.5 (44.6–59.2) | 19 / 32 / 59 | 509 | 74 |
| scatter 1000 | after | 55.0 (54.2–60.0) | 17 / 28 / 52 | 424 | 76 |
| scatter 10000 | before | 15.1 (12.6–16.3) | 58 / 116 / 146 | 762 | 91 |
| scatter 10000 | after | 47.9 (21.9–49.9) | 21 / 24 / 28 | 269 | 88 |
| scatter 100000 | before | 6.4 (5.1–7.7), 1 of 3 cut off | 130 / 247 / 269 | 402 | 209 |
| scatter 100000 | after | 5.1 (3.8–9.5), 3 of 3 ran | 204 / 279 / 279 | 525 | 178 |
| append 1000+100 | before | 40.3 (35.5–41.4) | 25 / 37 / 50 | 242 | 119 |
| append 1000+100 | after | 54.2 (43.6–55.7) | 17 / 23 / 32 | 298 | 117 |
| append 10000+1000 | before | 14.7 (11.9–14.9) | 70 / 105 / 113 | 288 | 210 |
| append 10000+1000 | after | 22.3 (21.7–23.0) | 45 / 71 / 76 | 240 | 238 |
| append 100000+10000 | before | 3.4 (2.9–3.5) | 313 / 435 / 435 | 300 | 592 |
| append 100000+10000 | after | 6.1 (5.7–6.4) | 169 / 251 / 251 | 390 | 682 |

- **The "before" lines rows drew nothing.** Building 250 000 or a million numbers in script
  ran into the JS watchdog, so the chart had no data and the frames timed an empty chart (note
  the 78 MB). The same is true of the native lines rows in the table above. The workloads are
  now made in Rust, so every case draws its data.
- **Lines 100 × 100 against 500 × 500.** Measured correctly, 100 × 100 is the faster of the
  two (58 fps against 8.5), as it should be. The profile below shows what changed in the core.
- **Scatter 100 000 is not faster.** It no longer meets the watchdog, but its fps is level with
  before, within the noise. In a 120 ms frame the core takes about 23 ms (6 ms writing the
  series' part, 16 ms laying it out). The rest is the renderer tessellating 100 000
  anti-aliased rectangles. `ljos_render` has no rectangle without anti-aliasing, and a path's
  fill tessellates each subpath on its own, so batching the points into one path gains nothing.
  That is the next thing to change, upstream.
- **Many lines hold memory.** 1000 × 1000 peaks at 1 GB natively: the core still reads a
  series as ECharts' JSON array of points, which the chart builds from the columns
  (docs/DESIGN.md section 2.2).
- **Core profile** (`cargo run --release -p ljos_charts_core --example profile`, the same load
  for both):

  | case | layout ms before | after |
  |---|---|---|
  | lines 100×100 | 4.9 | 1.6 |
  | lines 500×500 | 101.6 | 40.6 |
  | lines 1000×1000 | 427.7 | 211.9 |
  | scatter 100 000 | 21.9 | 15.6 |
  | append 100 000 + 10 000 | 44.1 | 23.5 |

  Under callgrind, laying out 100 000 scattered points went from 784 M to 498 M instructions.

## Native, a line's points as one compact run (2026-11-29)

A line's plain points (no name, one number) are kept for hit testing as one `PointRun` per
series instead of one `Hit` of about 200 bytes each. Against the build before it (c96d364),
`node bench/run.mjs --rounds 3 --only lines,append --impl native-before,native`, the two
interleaved, 1-minute load 10–21. The raw runs are in
[results-native-compact-2026-11-29.json](results-native-compact-2026-11-29.json).

| case | implementation | fps (median, range) | frame p50 / p95 / max ms | first paint ms | peak RSS MB |
|---|---|---|---|---|---|
| lines 100×100 | before | 60.2 (50.8–60.2) | 17 / 17 / 17 | 307 | 84 |
| lines 100×100 | after | 60.1 (59.0–60.2) | 17 / 17 / 18 | 138 | 81 |
| lines 500×500 | before | 12.6 (10.3–13.3) | 77 / 107 / 110 | 102 | 325 |
| lines 500×500 | after | 14.0 (11.4–14.1) | 72 / 77 / 93 | 123 | 247 |
| lines 1000×1000 | before | 3.1 (2.7–4.0) | 325 / 445 / 445 | 202 | 1056 |
| lines 1000×1000 | after | 3.6 (3.6–4.4) | 279 / 346 / 346 | 134 | 747 |
| append 1000+100 | before | 56.3 (55.3–58.2) | 17 / 21 / 23 | 199 | 126 |
| append 1000+100 | after | 57.0 (54.6–59.0) | 17 / 21 / 22 | 162 | 119 |
| append 10000+1000 | before | 23.8 (22.8–26.0) | 40 / 64 / 68 | 191 | 291 |
| append 10000+1000 | after | 25.2 (24.6–28.0) | 41 / 57 / 62 | 347 | 275 |
| append 100000+10000 | before | 7.0 (6.2–8.2) | 143 / 225 / 227 | 215 | 804 |
| append 100000+10000 | after | 7.4 (6.5–8.6) | 137 / 207 / 221 | 200 | 802 |

- **Memory.** Many lines hold 30 % less at 1000 × 1000 (747 MB against 1056) and 24 % less
  at 500 × 500. Under massif, the core alone laying out 200 lines of 1000 points
  (`--example profile lines:200x1000`) peaks at 123 MB against 216 MB.
- **Time.** The core lays out 1000 × 1000 in 110 ms against 131–163 ms (`--example profile`,
  two rounds each, interleaved). The fps gains on lines are inside the noise floor stated
  below, but none of the cases got slower.
- **Append is unchanged.** One line of 100 000 points was never held down by its hits: its
  800 MB is the series kept as ECharts' JSON array of points (docs/DESIGN.md section 2.2).
- The machine was quieter than on 2026-11-28 (load 10–21 against 25–88), so these absolute
  numbers are higher than the ones in the main table. Compare the rows only with each other.

## The web, series as columns (2026-11-29)

ljos-web against ECharts canvas after a series of numbers reaches the core as columns and the
core keeps less per point (03a8ed0), `node bench/run.mjs --rounds 3 --impl ljos-web,echarts-canvas`
against `vite preview` of `web/`, 1-minute load 28–54. The raw runs are in
[results-web-2026-11-29.json](results-web-2026-11-29.json).

The web rows of the table above could not be run again between 50b45ca and this: a chart of
an `Instantiator`'s series needed `Engine::invoke_by_name` from ljos-web's facade (ljos-ui
#869), and this build has it. First paint here is the frame the chart is first painted in,
not the first frame of the page as above, so the two columns are not the same clock.

| case | implementation | fps (median, range) | frame p50 / p95 / max ms | first paint ms | peak RSS MB |
|---|---|---|---|---|---|
| lines 100×100 | ljos-web | 50.4 (29.5–59.3) | 17 / 33 / 67 | 238 | 530 |
| lines 100×100 | echarts-canvas | 35.1 (8.6–47.4) | 33 / 33 / 183 | 292 | 618 |
| lines 500×500 | ljos-web | 2.0 (1.7–2.4) | 517 / 567 / 567 | 1642 | 617 |
| lines 500×500 | echarts-canvas | 1.8 (0.2–3.4) | 433 / 1117 / 1117 | 1217 | 691 |
| lines 1000×1000 | ljos-web | 0.7 (0.6–0.8) | 1650 / 1650 / 1650 | 3484 | 921 |
| lines 1000×1000 | echarts-canvas | 0.6 (0.2–0.8) | 2650 / 2650 / 2650 | 2770 | 950 |
| scatter 1000 | ljos-web | 60.0 (55.0–60.3) | 17 / 17 / 17 | 143 | 497 |
| scatter 1000 | echarts-canvas | 59.3 (59.3–59.3) | 17 / 17 / 50 | 138 | 483 |
| scatter 10000 | ljos-web | 60.0 (52.0–60.0) | 17 / 17 / 17 | 161 | 522 |
| scatter 10000 | echarts-canvas | 32.6 (20.8–34.8) | 33 / 50 / 100 | 191 | 641 |
| scatter 100000 | ljos-web | 11.7 (7.0–12.2) | 83 / 100 / 100 | 319 | 649 |
| scatter 100000 | echarts-canvas | 3.1 (1.8–3.2) | 283 / 583 / 583 | 696 | 1041 |
| append 1000+100 | ljos-web | 57.4 (50.7–59.0) | 17 / 17 / 33 | 130 | 507 |
| append 1000+100 | echarts-canvas | 52.7 (40.6–57.7) | 17 / 33 / 100 | 177 | 547 |
| append 10000+1000 | ljos-web | 18.2 (9.6–19.9) | 50 / 100 / 117 | 295 | 541 |
| append 10000+1000 | echarts-canvas | 15.2 (11.7–17.9) | 50 / 233 / 250 | 276 | 755 |
| append 100000+10000 | ljos-web | 3.5 (2.5–4.2) | 267 / 483 / 483 | 711 | 671 |
| append 100000+10000 | echarts-canvas | 2.7 (2.5–2.8) | 333 / 717 / 717 | 715 | 967 |

- **Many lines.** ljos-web went from behind ECharts to level with it or ahead: 2.0 fps at
  500 × 500 (1.2 in the table above; ECharts 1.8 here) and 0.7 at 1000 × 1000 (0.4; 0.6). The
  browser holds 921 MB at 1000 × 1000, from 1450.
- **Memory of the module.** The wasm linear memory, which never shrinks, peaks at 5 / 87 /
  340 MB for lines 100 / 500 / 1000 (`mem-bench`: `WebAssembly.Memory` read after the
  run), from 7 / 117 / 459 MB before this work.
- **Scatter and append.** ljos-web holds 60 fps at 10 000 scattered points (27 before), 11.7
  at 100 000 (2.5), and is ahead of ECharts canvas in every append case (3.5 against 2.7 fps
  at 100 000 + 10 000).

## How it was run

- **Workloads.** `lines` draws m series of n points and widens the y axis every frame. `scatter`
  moves n points every frame. `append` grows a line by `inc` points every frame. These are the
  parameters of the abtsoftware JavaScript chart performance suite. The workloads were written
  again from those parameters: the suite is GPL-2.0, and none of its code is copied.
  Animation is off for every chart.
- **Native.** The release `bench` binary in a real Wayland window, in ljos-ui's headless sway
  sandbox (`scripts/cua-sandbox.sh`), drawn by Ljós's wgpu/egui renderer.
  - [qml/Bench.qml](qml/Bench.qml) drives the workload with a `FrameAnimation` and times its
    ticks with `Date.now()`.
- **Web.** Each run gets its own headless Chromium (Playwright's chromium-1254) on an 800 × 600
  page from the Vite dev server ([web/bench.js](../web/bench.js)). One `requestAnimationFrame`
  loop drives every chart and times it the same way.
  - **ljos-web** runs the same `Bench.qml` through ljos-web.
  - **ECharts** is the npm build 6.0.0, with the canvas renderer (dirty rects on) or SVG.
- **Interleaving.** Every round runs every case on each implementation, in an order that
  rotates from case to case and round to round. Load from the machine therefore falls on all
  four alike.

## Caveats

- **The machine was not quiet.** Other builds and agents ran alongside: the 1-minute load ran
  from 25 to 88 on 32 threads, and each row gives the range its runs saw. The rounds differ by up
  to 2× in places. Read differences under about 30 % as noise.
- **Headless Chromium has no GPU here.** It ran with Playwright's defaults and no GPU flags, so it
  rasterised without the GPU. A desktop browser with a GPU would likely draw ECharts canvas and
  ljos-web faster than this. The native window
  had the GPU.
- **Versions.** The port follows ECharts 6.1.0, while the npm build measured is 6.0.0. We have not checked
  whether the two differ in the code these workloads use.
- **What "frame" means natively.** A native frame is one `FrameAnimation` tick, timed with
  `Date.now()` in QuickJS. The script's work and the paint that follows fall in it, but a frame
  the compositor dropped would not show.
  - In scatter 100 000 the one native run that finished took longer than its 3 s budget. When
    ticks come late, the time is counted as a long frame, so the fps stays honest. The first
    paint, though, includes the slow first tick.
- **Native lines 100 × 100 looked slower than 500 × 500.** It was not: the 500 × 500 chart drew
  nothing (*Native, before and after*).
- **The JS watchdog.** Ljós stops a signal handler that runs longer than its budget and warns.
  In scatter 100 000, building 100 000 `[x, y]` pairs and their JSON each frame takes over
  120 ms in QuickJS. Two of three native runs hit the 90 s time-out instead of finishing.
  - Since 2026-11-29 the benchmark fills a `ChartData` from Rust instead, and no case meets
    the watchdog.
- **Memory is resident set size,** sampled every 100 ms. A browser's figure includes its
  renderer and GPU processes. The JS heap of the page is in results.json as `heapMB`.
