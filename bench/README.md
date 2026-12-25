# Benchmarks

Ljós Charts natively and on ljos-web, against ECharts' canvas and SVG renderers, on the
workloads of the abtsoftware JavaScript chart performance suite:

- `lines`: m series of n points, with the y axis widened every frame;
- `scatter`: n points, each moving a little every frame;
- `append`: a line of n points that grows by `inc` every frame.

The suite itself is GPL-2.0. The workloads here were written again from its published
parameters, and none of its code is copied. The results are in [RESULTS.md](RESULTS.md).

```sh
cargo build --release -p ljos_charts --features bench --bin bench
mise run web:dev &                                   # the pages, at CHARTS_WEB_URL
LJOS_UI_DIR=../ljos-ui node bench/run.mjs --rounds 3 # writes bench/results.json
node bench/summary.mjs                               # the table of RESULTS.md
```

`--only lines,scatter`, `--impl native,echarts-canvas` and `--duration 3000` narrow a run.

A change is set against the commit before it in the same rounds, natively and on the web, with
`--impl native-before,native,ljos-web-before,ljos-web`: `BENCH_BEFORE_BIN` and `BENCH_BEFORE_QML`
name the other tree's `bench` binary and its `bench/qml`, `BENCH_BEFORE_URL` its `web:dev`.

| File | What it is |
|---|---|
| [qml/Bench.qml](qml/Bench.qml) | the workloads as a Ljós scene, for native and ljos-web |
| [../web/bench.js](../web/bench.js) | the page: ECharts or the scene, timed by one `requestAnimationFrame` loop |
| [../crates/ljos_charts/src/bin/bench.rs](../crates/ljos_charts/src/bin/bench.rs) | the native window |
| [run.mjs](run.mjs) | runs them all interleaved and samples memory and load |
| [summary.mjs](summary.mjs) | results.json as a table |

The native window runs in ljos-ui's off-screen sandbox (`scripts/cua-sandbox.sh`), which needs
`LJOS_UI_DIR` to point at a ljos-ui checkout.
