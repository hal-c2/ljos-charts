# Ljós Charts: design

Ljós Charts is Apache ECharts ported to Ljós. An app writes the same
option object an ECharts page writes, and gets the same chart natively
(egui, through Ljós's display list) and on the web (ljos-web), from one Rust
source. This document says how that is split, and what Ljós still lacks.

It is a derived work of Apache ECharts and ZRender (see `NOTICE`). It is not
affiliated with or endorsed by the Apache Software Foundation.

## 1. Shape

```
 QML / TypeScript app                       ljos_charts (item)             ljos_charts_core (pure Rust)
 ───────────────────                        ──────────────────             ────────────────────────────
 Chart { option: JSON.stringify(opt) } ──►  Chart: QmlObject         ──►   Chart::set_option(json, notMerge)
   NumberAnimation on reveal / morph        read(): props → core            model: merge, theme, defaults
   HoverHandler → hover(x, y)               paint: Scene → display list     layout: grid, legend, title, axes
   onChartEvent(json)                       pointer/wheel hooks → core      series: line, bar, scatter, pie, …
                                                                            interaction: hover, legend, zoom
                                                                            Chart::build(size, measure, anim)
                                                                                 → Scene of marks
                                                                            svg::to_svg(scene) for DOM/SVG
```

Two crates:

- **`ljos_charts_core`** holds everything ECharts does between `setOption` and
  ZRender: option merging and normalisation, the dataset and its encode, scales
  and nice ticks, the layout of grid, title, legend and axes, every series'
  layout, sampling, hit testing, the tooltip's content and place, legend
  selection, and the dataZoom windows. It knows nothing of Ljós or egui. Its
  output is a `Scene`: rectangles, paths, text and shadows in pixels. It
  builds for wasm32 unchanged.
- **`ljos_charts`** is the Ljós item `Chart` (module `Ljos.Charts`). It reads
  its properties, hands them to the core, and translates the scene into
  Ljós's display list. With `features = ["web"]` the same file builds against
  ljos-web's facade, and `ljos-web faces` gives it a face in the page.

## 2. The option model

The option is ECharts' own (https://echarts.apache.org/en/option.html), so
an existing ECharts option works unchanged, and so does ECharts' documentation.
The TypeScript types are ECharts' `EChartsOption`: an app that writes
TypeScript imports them from the `echarts` package as types only
(`import type { EChartsOption } from "echarts"`), which costs nothing at run
time, and `JSON.stringify` hands the object over.

- DECISION: the option crosses as JSON text (`option: string`), not as a
  `var`. QML's `var` crosses natively as a QJSValue tree and on the web as a
  JS object; JSON is the one form both sides already agree on, and `serde_json`
  is what the core reads. The cost is one stringify on the JS side and one
  parse in Rust per change, which the benchmarks below include.
- `setOption(json, notMerge)` merges like ECharts (`src/model/Global.ts`
  `mergeOption`): components match by `id`, then `name`, then index; arrays of
  `data` replace. `notMerge` replaces the whole option.

What the core reads today:

| Component | Ported from | State |
|---|---|---|
| `series` line, bar, scatter, pie | `src/chart/{line,bar,scatter,pie}` | working |
| `xAxis`/`yAxis` category, value, log, time | `src/coord/axisHelper.ts`, `src/scale/*` | working; time axis labels are plain dates |
| `grid`, `containLabel` | `src/coord/cartesian/Grid.ts` | working |
| `legend` plain, `selected`, `selectedMode` | `src/component/legend` | working; scroll legend not yet |
| `tooltip` item and axis, `formatter` templates | `src/component/tooltip` | working; function formatters need JS |
| `dataZoom` inside and slider | `src/component/dataZoom` | working |
| `visualMap` | `src/component/visualMap` | not yet |
| `dataset` with `source`, `dimensions`, `encode`, `seriesLayoutBy` | `src/data/helper/sourceHelper.ts` | working |
| `title` | `src/component/title` | working |
| themes `light`, `dark`, and a theme object | `src/theme/*` | working |

## 3. Layout and coordinate systems

The core follows ECharts' order (`src/core/echarts.ts` `updateMethods`):

1. **Model.** Merge the option over the theme's defaults (`src/model/globalDefault.ts`).
2. **Data.** Each series' data comes from its own `data` or from a dataset
   through its encode (`src/data/helper/sourceManager.ts`). Filtering by
   dataZoom and legend selection happens here, as in ECharts' `dataZoom`
   processor.
3. **Box layout.** Title, then legend, take their space; what is left is
   where the grids go, as `src/util/layout.ts` `getLayoutRect` places them.
4. **Coordinate systems.** Cartesian 2D (`src/coord/cartesian`): each axis
   gets its scale from the extent of the series on it (`src/coord/scaleRawExtentInfo.ts`),
   then nice ticks (`src/scale/helper.ts` `intervalScaleNiceTicks`). Category
   axes have bands; `boundaryGap` decides whether points sit on ticks or in
   bands. Polar, radar, single-axis, parallel and geo are coordinate systems
   of later chart types (section 9).
5. **Series layout.** Each series turns data into pixel geometry: points,
   bar rectangles (`src/layout/barGrid.ts`), pie sectors (`src/chart/pie/pieLayout.ts`)
   with label placement (`labelLayout.ts`).
6. **Scene.** Marks in paint order: grid lines, axes, series, labels,
   legend, title, dataZoom, then pointer and tooltip.

Hit testing stays in pixel space, on the layout the last build made: hover
asks which bar, sector or symbol contains the point, or which category is
nearest for an axis tooltip, without re-running layout.

## 4. What runs in Rust, what is declarative

| Concern | Where | Why |
|---|---|---|
| Option merge, dataset, encode | Rust core | identical on both platforms; testable without a window |
| Scales, ticks, layout, sampling (LTTB, min/max) | Rust core | the hot path for large data; wasm on the web |
| Hit testing, tooltip content, legend toggles, zoom windows | Rust core | one behaviour, no per-platform drift |
| Drawing | `ljos_charts` item | the display list natively, the same ops replayed on the web |
| Time: entrance, data morph | QML `NumberAnimation`s | Ljós animations, so reduced motion and the app's motion rules apply |
| Pointer input | Ljós pointer/wheel hooks plus a `HoverHandler` | stacking, grabs and focus are Ljós's |
| Colours | the app's palette, through `theme` and `dark` | section 7 |
| Option, events | QML properties and a signal | the app owns the option |

On the web, the Rust is the same Rust built for wasm32 (`ljos-web faces`), so
data processing, layout and hit testing run as wasm, which ljos-web's render
split allows: wasm holds the app's logic, the DOM shows the result.

## 5. Drawing: ZRender's replacement

ZRender is a retained scene graph with its own animation loop, painted to a
canvas, SVG or VML. Ljós already has a retained display list, so the port keeps
ZRender's *shapes* (`src/graphic/shape/*`: rect, sector, ring, polyline,
smooth monotone curves from `src/graphic/helper/smoothBezier.ts`) and drops
its *loop*: the core emits `Mark`s each build, the item translates them.

**Native.** `Face::paint` maps:

| Mark | Display list op |
|---|---|
| `Rect` solid / linear | `rounded_rect` with `Paint::Solid` / `Paint::LinearGradient` and a border |
| `Rect` radial, `Path` gradient | `shape` with a `Brush::Gradient` |
| `Path` solid fill and stroke | `path` with `PathStyle` |
| `Shadow` | `shadow` |
| `Text` | the text engine's layout, then `glyphs` positioned by align and baseline |

Nothing redraws unless a property the item read changed, the size changed,
or the core says the hover changed: 0 % CPU when idle.

**Web.** ljos-web paints a visual native type by replaying the same display
list onto a `<canvas>` in the item's node (ljos-web `docs/LJOS_WEB.md` A22).
So the web chart is the native chart, op for op, with no second renderer to
keep in step.

- DECISION: canvas on the web, measured against SVG. ljos-web's render split
  says DOM/SVG first, and canvas only where justified and measured. A chart is
  that case: a 100 000-point line is one path either way, but SVG pays for
  layout and style resolution of every element on every frame of a zoom or a
  hover, and its text is not the text the native build measured. The core also
  writes SVG (`svg::to_svg`, one element per mark, after ZRender's
  `src/svg/Painter.ts`), so the two are measured on the same scenes, and the
  results are in `bench/RESULTS.md`. Where SVG wins (a few marks, print,
  accessibility trees), a host can show the SVG instead.

## 6. Animation

ECharts animates inside ZRender with its own clock. Here the chart has no
clock: two properties say where it is, and QML animates them.

- `reveal` (0 → 1) is the entrance: lines draw along their length, bars grow
  from the axis, pie sectors sweep, symbols scale in.
- `morph` (0 → 1) moves from the last layout to the new one when the option or
  a legend toggle or a zoom changes the data. The item emits `animate()` and
  the app's `NumberAnimation` restarts.

So a chart's animation is a Ljós animation: it is seen by the observer, paused
by the app, and timed by the app's motion settings. The curve is the
animation's too: the chart takes `reveal` and `morph` as they come and eases
nothing itself, so an app that asks for `Easing.Linear` gets linear motion
(ECharts' default, `cubicInOut`, is what the demos ask for).

**Reduced motion reduces movement; it never snaps.** With `reducedMotion`
true (in the demos, from `Qt.styleHints.accessibility.motionPreference`):

- the entrance is a cross-fade of the finished chart, not growth or sweep;
- a data change cross-fades from the old shapes to the new ones instead of
  moving them;
- the tooltip appears in place, without sliding after the pointer.

Durations stay as they are: change is still shown, only the travel goes.

## 7. Light and dark from the app's palette

`theme` is `""` (the default), `"light"`, `"dark"`, or a theme object in
ECharts' format (`src/theme/dark.ts` is the model) as JSON. `dark` follows the
app (`Qt.styleHints.colorScheme` in the demos). A theme object may carry a
`light` and a `dark` part; the chart picks one by `dark`. An app passes its own
palette there: series colours, text, axis lines and the background, so a chart
sits in the app rather than on an ECharts-coloured card.

## 8. Ljós primitives that are missing

Each is a gap the port works around today, and each belongs in Ljós rather
than in this repository:

1. **A transform op in the display list** (rotate/scale a run of ops). Rotated
   axis labels (`axisLabel.rotate`) and vertical axis names are drawn upright
   for now. ECharts rotates them.
2. **A clip op.** The series are clipped to the grid (`clip: true`) by
   geometry in the core: lines are cut, bars are clamped. Text and symbols
   half outside are left whole or dropped.
3. **Dashed strokes.** `lineStyle.type: "dashed"` is cut into segments in the
   core. A dash pattern on `PathStyle` would be one op instead of hundreds.
4. **Pointer position on hover move** in the item hook. `PointerItem.hover`
   only says in or out, so the demos add a `HoverHandler` and call
   `hover(x, y)`. A hover-move hook would make `Chart` work without it.
5. **A structured value across the boundary** (`serde_json::Value` as a
   `QmlValue`, both natively and in ljos-web's facade), so `option` can be an
   object rather than JSON text.
6. **Text measurement without layout** in the paint context: the core asks
   only for a width, and a full layout per label is more than it needs.
7. **An off-screen picture for a crate's own types** in the `ljos` CLI
   (`ljos render` knows only QML's own types), so this repository needs its own
   `picture` binary.
8. **`Engine::set_internal` in ljos-web's facade.** On the desktop a native
   type writes its own read-only property with `set_internal`; the facade on
   wasm32 has only `set`. So `Chart.cursor`, which only the item should
   write, is a writable property for now.

## 9. Chart types after the first slice

All of these are ported, each with a demo in `demos/qml` and scenarios in `features/series`.
The table gives each type's coordinate system and its source:

| Type | Coordinate system | Ported from |
|---|---|---|
| area, stack | cartesian | `src/chart/line`, `src/processor/dataStack.ts` |
| candlestick, boxplot | cartesian | `src/chart/candlestick`, `src/chart/boxplot` |
| heatmap | cartesian (later calendar, geo) | `src/chart/heatmap` |
| radar | radar | `src/coord/radar`, `src/chart/radar` |
| gauge | none | `src/chart/gauge` |
| funnel | box | `src/chart/funnel` |
| graph | none or cartesian | `src/chart/graph` (force layout in Rust) |
| tree | box | `src/chart/tree` |
| treemap | box | `src/chart/treemap` (squarify) |
| sunburst | polar box | `src/chart/sunburst` |
| sankey | box | `src/chart/sankey` |
| parallel | parallel | `src/coord/parallel`, `src/chart/parallel` |

Not ported yet:

- treemap: drill-down and the breadcrumb;
- tree: the radial layout, and folding a node on click;
- graph: edge symbols, edge labels and roam;
- parallel: brushing;
- visualMap: the drag handles. Only continuous maps are ported, and only heatmap reads them.

The radar's colours come from the theme's neutral steps rather than ECharts' fixed greys. Its
scale is always `splitNumber` equal parts.

The force layout seeds its random start from a fixed value, so the same option settles the same
way on every platform and every run, which a scenario or a picture test can rely on.

## 10. Testing

- `cargo test -p ljos_charts_core`: the option model, scales, layout and
  interaction, with no window.
- `features/`: Gherkin scenarios per behaviour, run against the native
  picture and the core's events, and in Chromium against ljos-web
  (`mise run features`).
- `bench/`: the abtsoftware suite's line, append and scatter cases, Ljós
  native, Ljós web, ECharts canvas and ECharts SVG (`bench/RESULTS.md`).
