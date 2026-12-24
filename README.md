# ljos-charts

Charts for [Ljós](https://github.com/hal-c2/ljos-ui) apps, native and on the
web: Apache ECharts' option model and layout, ported to Rust and drawn by Ljós.

```qml
import Ljos.Charts

Chart {
    anchors.fill: parent
    dark: Qt.styleHints.colorScheme === Qt.ColorScheme.Dark

    Tooltip { trigger: "axis" }
    CategoryAxis { categories: ["Mon", "Tue", "Wed"] }
    ValueAxis {}
    LineSeries { values: [820, 932, 901] }
}
```

Series, axes and components are QML elements with typed, bindable properties,
so a binding changes only the part of the chart it is about. A series reads
its numbers from an array property, from an item model by its roles, or from
a `ChartData` that holds columns in Rust; rows a model or a `ChartData` adds
at the end reach the chart as those rows only. An option written for ECharts comes
over once through `ljos-charts from-option option.json`, which writes these
elements. The chart
has no clock and no renderer of its own:

- Ljós animations drive it, and reduced motion fades changes in place rather
  than moving them.
- It draws into Ljós's display list, so the same scene paints on the desktop
  through egui and on the web through ljos-web.
- It takes its light and dark colours from the app's palette.

`describe()` tells a test, an inspector or an agent what the chart shows: its
axes and ticks, its legend, its zoom windows, and every item with its value and
colour.

[docs/DESIGN.md](docs/DESIGN.md) gives the design:

- the option model;
- coordinate systems and layout;
- the split between Rust and the declarative layer;
- what replaces ZRender, natively and on the web;
- animation;
- themes;
- the primitives Ljós does not have yet.

## What is here

| | native | web |
|---|---|---|
| line (smooth, step), bar, scatter, pie (ring, rose) | ✓ | ✓ |
| axes (category, value, log, time), grid | ✓ | ✓ |
| legend, tooltip (axis and item), formatters as templates and functions | ✓ | ✓ |
| read with the keyboard, told to screen readers | ✓ | ✓ |
| dataZoom (inside and slider) | ✓ | ✓ |
| dataset, light and dark themes, the app's palette | ✓ | ✓ |
| area and stack, candlestick, boxplot, heatmap (continuous visualMap) | ✓ | ✓ |
| radar, gauge, funnel | ✓ | ✓ |
| graph (none, circular, force), tree, treemap, sunburst, sankey, parallel | ✓ | ✓ |

[docs/DESIGN.md](docs/DESIGN.md) §9 lists what these series do not do yet, such as treemap
drill-down, graph roam and parallel brushing.

[bench/RESULTS.md](bench/RESULTS.md) measures Ljós against ECharts' canvas and SVG renderers, and
says where Ljós is slower.

## Running it

```sh
mise trust && mise run setup           # ljos-web at its pin, web packages, qmlc
mise run test                          # the core's unit tests and the item's
mise run picture Line                  # a picture of a demo, off-screen
mise run web:dev                       # the demos in a browser: /?scene=Line&dark=true
mise run web:prebuilt                  # the faces, committed in web/prebuilt, for pages with no Rust
mise run features                      # the Gherkin scenarios, native and in Chromium
mise run bench                         # against ECharts (bench/RESULTS.md)
```

The scenarios in [features/](features/README.md) run each step the same way on
both platforms, as a person would: pointer, wheel and time. Natively they go
through Ljós's off-screen test window, and on the web through Chromium.

## Licence and provenance

This is a derived work of [Apache ECharts](https://github.com/apache/echarts)
6.1.0 and [ZRender](https://github.com/ecomfe/zrender) 6.1.0:

- Licensed under the Apache License 2.0 ([LICENSE](LICENSE)).
- ZRender's BSD 3-Clause licence is in [LICENSE-zrender](LICENSE-zrender), and
  both notices are in [NOTICE](NOTICE).
- Each ported file names the ECharts or ZRender file it came from.

It is not affiliated with or endorsed by The Apache Software Foundation.
Apache ECharts, ECharts and Apache are trademarks of The Apache Software
Foundation.
