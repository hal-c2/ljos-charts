# Ljós Charts: design

Ljós Charts is Apache ECharts ported to Ljós. An app declares a chart from
typed elements (`LineSeries`, `ValueAxis`, `Legend`, …) and gets ECharts'
chart natively (egui, through Ljós's display list) and on the web
(ljos-web), from one Rust source. This document says how that is split, and what Ljós still lacks.

It is a derived work of Apache ECharts and ZRender (see `NOTICE`). It is not
affiliated with or endorsed by the Apache Software Foundation.

## 1. Shape

A chart is declared, not handed over. The app nests typed elements in a
`Chart`, binds their properties like any other item's, and feeds them data
from a model, an array or a Rust column source:

```qml
import Ljos.Charts

Chart {
    Title { text: "Weekly visits" }
    Tooltip { trigger: "axis" }
    Legend {}
    CategoryAxis { categories: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] }
    ValueAxis {}
    LineSeries { name: "Visits"; smooth: true; values: [820, 932, 901, 934, 1290, 1330, 1320] }
    LineSeries {
        name: "Sign-ups"
        step: "middle"
        model: signups          // a ListModel, a Ljos.Models model, any item model
        valueRole: "count"      // appending a row streams the point in
    }
}
```

```
 QML / TypeScript app                 ljos_charts (native types)            ljos_charts_core (pure Rust)
 ───────────────────                  ──────────────────────────            ────────────────────────────
 Chart {                         ──►  Chart: Item, default list      ──►    Chart::set_component(slot, value)
   LineSeries { values; model }       elements; each element's              Chart::set_columns(series, cols)
   ValueAxis { min: … }               `change` hook marks it dirty          model: merge, theme, defaults
   Legend {} Tooltip {} …             read(): dirty elements only           layout, series, interaction
 }                                    model listener: rows → columns        Chart::build(size, measure, anim)
 NumberAnimation on reveal / morph    paint: Scene → display list                → Scene of marks
 signals: clicked, legendToggled …    pointer/wheel hooks → core            svg::to_svg(scene) for DOM/SVG
```

Two crates:

- **`ljos_charts_core`** holds everything ECharts does between `setOption` and
  ZRender: option merging and normalisation, the dataset and its encode, scales
  and nice ticks, the layout of grid, title, legend and axes, every series'
  layout, sampling, hit testing, the tooltip's content and place, legend
  selection, and the dataZoom windows. It knows nothing of Ljós or egui. Its
  output is a `Scene`: rectangles, paths, text and shadows in pixels. It
  builds for wasm32 unchanged.
- **`ljos_charts`** is the module `Ljos.Charts`: the item `Chart` and the
  element types below. It reads the elements, hands each one's part to the
  core, and translates the scene into Ljós's display list. With
  `features = ["web"]` the same file builds against ljos-web's facade, and
  `ljos-web faces` gives every type a face in the page.

## 2. The API

- DECISION: the chart is a tree of native types, declared once in Rust
  (`#[derive(QmlObject)]`) for both runtimes. No option object, no JSON
  text: every property is typed, bindable, and seen by the observer as
  itself. This replaces the first slice's `option: JSON.stringify(…)`,
  which hid the chart from bindings, from the type checker and from the
  observer, and re-read the whole option on every change.
- DECISION: Ljós's own names. A type says what it is (`LineSeries`,
  `CategoryAxis`, `PlotArea`); a property says what it sets, flat, with the
  ECharts style object folded into its name (`lineWidth`, not
  `lineStyle.width`). Section 2.5 maps every ECharts key the port reads to
  its type and property, so ECharts' documentation stays usable.
- DECISION: an unset property is `undefined` (`Option<T>` in Rust) and the
  chart uses ECharts' default for it, which often depends on the series type
  or the theme. Setting it back to `undefined` restores the default.
- DECISION: closed sets of values (`trigger`, `orient`, `step`, symbol names)
  are strings, checked against their list: an unknown one is a warning and
  the default. Both runtimes read strings the same way today; when the web
  facade has enumerations they become enums with the same names.

### 2.1 Types

`Chart` extends `Item`. Its default property is `elements`, a list of the
types below in any order; the order of series is the order they are
declared in, which is the legend's order and the palette's.

| Type | What it is |
|---|---|
| `Chart` | the item: `elements`, `reveal`, `morph`, `reducedMotion`, `animation`, `palette`, `theme`, `dark`, `backgroundColor`, `textColor`, `fontFamily` (one family every text is measured and drawn in), `fontSize` (what every text's size follows; 12), `cursor` (written by the chart) |
| `Title` | `text`, `subtext`, `left`, `top`, `right`, `bottom`, `textAlign`, `textSize`, `textColor`, `subtextSize`, `subtextColor`, `itemGap`, `visible` |
| `Legend` | `kind` (`plain`, `scroll`), `orient`, `left`, `top`, `right`, `bottom`, `width`, `selectedMode` (`multiple`, `single`, `false`), `names` (the order shown), `hidden` (names deselected), `icon`, `itemGap`, `scrollIndex`, `pageFormatter`, `textSize`, `textColor`, `itemWidth`, `itemHeight`, `padding`, `visible` |
| `Tooltip` | `trigger` (`item`, `axis`, `none`), `pointer` (`line`, `shadow`, `cross`, `none`), `formatter` (ECharts' `{a} {b} {c}` template, or a function), `textSize`, `textColor`, `backgroundColor`, `borderColor`, `borderWidth`, `padding`, `pointerColor`, `pointerWidth`, `pointerLineType`, `pointerShadowColor`, `visible` |
| `PlotArea` | the rectangle a cartesian chart plots in: `left`, `top`, `right`, `bottom`, `width`, `height`, `containLabel` |
| `ValueAxis`, `CategoryAxis`, `TimeAxis`, `LogAxis` | `dimension` (`x`, `y`), `name`, `nameLocation`, `inverse`, `position`, `offset`, `splitLines`, `splitAreas`, `labelRotate`, `labelFormatter` (a template or a function), `labelSize` (in place of the chart's `fontSize`), `labelColor`, `labelMargin`, `labelsInside`, `labelsVisible`, `ticksVisible`, `ticksInside`, `tickLength`, `tickColor`, `lineVisible`, `lineColor`, `lineWidth`, `onZero`, `splitLineColor`, `splitLineWidth`, `splitLineType`, `nameGap`, `nameSize`, `nameColor`, `visible`, `plotArea`. Of the three with numbers `min`, `max`, `splitNumber`, and `boundaryGap`, the room under and over the data (numbers or shares, `["10%", 5]`) |
| `ValueAxis` | also `scale`, `stable`, `minInterval` |
| `TimeAxis` | also `stable`, `minInterval` |
| `LogAxis` | also `logBase` |
| `CategoryAxis` | also `categories`, `boundaryGap` (a bool), `ticksAtLabels`, `labelInterval` |
| `DataZoom` | `kind` (`inside`, `slider`), `axis` (an axis element; the first along `orient` by default, with the others that way in its plot area), `orient`, `start`, `end`, `startValue`, `endValue`, `startCategory`, `endCategory`, `filterMode` (`filter`, `weakFilter`, `empty`, `none`), `minSpan`, `maxSpan`, `zoomLock`; of `inside` alone `disabled`, `zoomOnMouseWheel`; of `slider` alone `visible`, `left`, `right`, `top`, `bottom`, `width`, `height`, `backgroundColor`, `borderColor`, `fillerColor`, `handleColor`, `handleBorderColor`, `moveHandleSize`, `dataShadow`, `details`, `textSize`, `textColor` |
| `ColorScale` | a continuous visualMap: `min`, `max`, `range`, `colors`, `dimension` (the column of the data it colours by; the one a heatmap's `valueRole` names, else the last), `series`, `calculable`, `realtime`, `orient`, `left`, `top`, `right`, `bottom`, `align`, `padding`, `visible`, `text`, `textGap`, `textSize`, `textColor`, `precision`, `formatter`, `inactiveColor`, `itemWidth`, `itemHeight`, `handleSize`, `handleBorderColor`, `handleBorderWidth` |
| `ColorSteps` | a piecewise visualMap: `pieces` or `splitNumber` over `min`/`max` with `minOpen`/`maxOpen`, `selectedMode` (`multiple`, `single`, `none`), `selected` (`{ key: false }`), `showLabel`, `itemGap`, the rest as `ColorScale` but `range`, `calculable`, `realtime` and the handles |
| `Dataset` | a table several series read by column: `model` or `rows`, `dimensions`, `sourceHeader`; a series names it with `dataset`, and its columns with roles, or with ECharts' `encode` and `seriesLayoutBy` (`column`, `row`; 2.2) |
| `RadarAxes` | the radar coordinate system: `indicators` (`[{ name, max }]`), `shape`, `center`, `radius`, `splitNumber`, `startAngle`, `clockwise`, `namesVisible`, `nameColor`, `nameSize`, `nameGap`, `linesVisible`, `lineColor`, `lineWidth`, `splitLines`, `splitLineColors`, `splitLineWidth`, `splitAreas`, `splitAreaColors`, `splitAreaOpacity` |
| `ParallelArea` | the rectangle a parallel chart's axes stand in: `left`, `top`, `right`, `bottom`, `width`, `height`, `layout` (`horizontal`, `vertical`), `axisDefaults` (ECharts' `parallelAxisDefault`) |
| `ParallelAxis` | one axis of a parallel chart: `name`, `nameGap`, `column` (the column of the rows it shows), `kind` (`value`, `category`), `categories`, `min`, `max`, `scale`, `splitNumber`, `inverse`, `labelsVisible`, `labelColor`, `lineVisible`, `lineColor`, `brushWidth`, `brushColor`, `brushOpacity`, `brushBorderColor`, `brushBorderWidth`, `parallelArea` (the element; the first by default) |

`Chart.fontSize` is the size of plain text. What ECharts draws larger keeps
its proportion to it: a title is one and a half times it, the tooltip 14/12, a
gauge's name 16/12 and its number 30/12. An element's own size
(`Title.textSize`, an axis' `labelSize`, a series' `labelSize`) is in pixels
and wins.

ECharts' default margins are for its 12 pixel text. With a larger `fontSize`
they grow, by what the title, the legend, a treemap's breadcrumb and the axes'
lines of text are taller. The box of a sankey, tree, parallel or funnel chart
draws in until every name it draws, at whichever node or axis, is in the
chart, or no further out of it than ECharts lets the same name run at 12
pixels. It keeps a quarter of its width and height, and a side that is set
stays where it is set. A gauge's name and number move down as they grow, clear
of each other and of the dial's labels, and all three grow together only as
far as they have the room. At 12 pixels each is where ECharts has it.

A cartesian plot also stays clear of its own text, as ECharts 6's
`outerBoundsMode: "auto"` keeps it: where an axis' label or name would leave
the chart, the plot gives that side the room, down to a quarter of its width
and height. That goes for a margin that is set too, which otherwise stays as
set.

Every series has `name`, `color`, `emphasisFocus` (`none`, `self`, `series`;
`adjacency` in a graph or a sankey, `trajectory` in a sankey, `ancestor`,
`descendant` and `relative` in a tree of any kind), `emphasisBlurScope`
(`coordinateSystem`, `series`, `global`), `animation` and
`animationThreshold`. What several of them have, each has only where it does
something:

| Properties | Series that have them |
|---|---|
| `xAxis`, `yAxis` (an axis element; the first of each dimension by default) | line, area, bar, scatter, candlestick, boxplot, heatmap |
| `opacity` | bar, scatter, pie; elsewhere a colour with an alpha says it, or `lineOpacity` and `areaOpacity` |
| `labelVisible`, `labelFormatter`, `labelColor`, `labelSize` | all but candlestick, boxplot, radar, gauge (its `detail…` and `title…`) and parallel |
| `labelPosition` | those with a label but the graph, the tree, the treemap and the sunburst |
| `labelRotate` (degrees, anticlockwise) | line, area, bar, scatter, heatmap, tree |
| the data properties | 2.2 |

A label stands as in ECharts: over a line's point (`top`, 5 pixels from it)
and `inside` a bar, a symbol or a cell unless `labelPosition` says otherwise.
It is the item's value: the y of a point, the last coordinate where both axes
are numbers. In a `labelFormatter`, `{a}` is
the series' name, `{b}` the item's own name or else its category, `{c}` its
value (both coordinates of a scatter's) and `{d}` a slice's or a funnel's
share in percent. Numbers keep their thousands separators. A scatter drawn as
large has no labels.

| Series | Its own properties |
|---|---|
| `LineSeries` | `smooth` (`true`, or 0 to 1), `smoothMonotone` (`x`, `y`), `step` (`start`, `middle`, `end`), `stack`, `symbol`, `symbolSize`, `showSymbol`, `showAllSymbol`, `lineWidth`, `lineType` (`solid`, `dashed`, `dotted`), `lineOpacity`, `lineColor`, `connectNulls`, `sampling`, `area` (fill under the line), `areaColor`, `areaOpacity`, `clip`, `z` |
| `AreaSeries` | a `LineSeries` with `area` true |
| `BarSeries` | `stack`, `barWidth`, `barMaxWidth`, `barMinWidth` (each a number of pixels or a share of the band, `"60%"`), `barMinHeight`, `barGap`, `barCategoryGap`, `borderRadius`, `cornerRadii` (one for each corner), `borderColor`, `borderWidth`, `showBackground`, `backgroundColor`, `backgroundRadius`, `z`; a range per bar, which ECharts has not: `low`, `high` (or `lowRole`, `highRole`), `rangeColor`, `rangeWidth` |
| `ScatterSeries` | `symbol`, `symbolSize`, `borderColor`, `borderWidth`, `large`, `largeThreshold`, `z` |
| `PieSeries` | `radius` (`[inner, outer]`), `center`, `roseType`, `startAngle`, `endAngle`, `clockwise`, `padAngle`, `minAngle`, `borderRadius`, `cornerRadii` (the inner edge's start and end, then the outer edge's; `[inner, outer]` for both ends alike), `borderColor`, `borderWidth`, `selectedOffset`, `emphasisScaleSize`, `stillShowZeroSum`, `labelLineVisible`, `labelLineLength`, `labelLineLength2`, `labelLineColor`, `avoidLabelOverlap` |
| `CandlestickSeries` | `upColor`, `downColor`, `upBorderColor`, `downBorderColor`, `borderWidth`, `barWidth`, `barMaxWidth`, `barMinWidth`, `z` |
| `BoxplotSeries` | `boxWidth`, `borderColor`, `borderWidth`, `z` |
| `HeatmapSeries` | `yValues` (or `yRole`), `borderColor`, `borderWidth`, `z` (cell values; the colours come from a `ColorScale` or `ColorSteps`) |
| `RadarSeries` | `radarAxes` (the element; the first by default), `rows`, `symbol`, `symbolSize`, `lineWidth`, `lineColor`, `area`, `areaColor`, `areaOpacity` |
| `GaugeSeries` | `min`, `max`, `startAngle`, `endAngle`, `clockwise`, `splitNumber`, `center`, `radius`; `progress`, `progressWidth`, `progressOverlap`; `pointer`, `pointerColor`, `pointerLength`, `pointerWidth`; `anchor`, `anchorSize`, `anchorColor`; `detailVisible`, `detailFormatter`, `detailAnimates` (the number counts up to its value; it stands there at once by default), `detailColor`, `detailSize`, `detailOffset`; `titleVisible`, `titleColor`, `titleSize`, `titleOffset`; `axisLineVisible`, `axisLineWidth`, `axisLineColors` (`[[0.3, "#…"], [1, "#…"]]`); `axisLabelsVisible`, `axisLabelColor`, `axisLabelSize`, `axisLabelDistance`, `axisLabelFormatter`; `splitLines`, `splitLineColor`, `splitLineWidth`, `splitLineLength`, `splitLineDistance`; `ticksVisible`, `tickSplitNumber`, `tickColor`, `tickWidth`, `tickLength`, `tickDistance` |
| `FunnelSeries` | `min`, `max`, `minSize`, `maxSize`, `sort` (`descending`, `ascending`, `none`), `gap`, `orient` (`vertical`, `horizontal`), `funnelAlign` (`left`, `center`, `right`; `top`, `center`, `bottom` when horizontal), `labelLineVisible`, `labelLineLength`, `borderColor`, `borderWidth`, `left`, `top`, `right`, `bottom`, `width`, `height` |
| `GraphSeries` | `layout` (`none`, `circular`, `force`), `nodes`, `links`, `categories`, `symbol`, `symbolSize`, `roam`, `roamTrigger`, `edgeSymbols`, `edgeSymbolSize`, `edgeLabelVisible`, `edgeLabelSize`, `edgeLabelColor`, `edgeLabelFormatter`, `edgeLabelPosition`, `edgeLabelDistance`, `scaleMin`, `scaleMax`, `nodeScaleRatio`, `lineWidth`, `lineOpacity`, `lineColor`, `curveness`, `repulsion`, `edgeLength`, `gravity`, `friction`, `rotateLabels` (of `circular`), `left`, `top`, `right`, `bottom`, `width`, `height` |
| `TreeSeries` | `root`, `layout` (`orthogonal`, `radial`), `orient`, `edgeShape` (`curve`, `polyline`), `lineColor`, `lineWidth`, `curveness`, `initialTreeDepth`, `expandAndCollapse`, `symbol`, `symbolSize`, `left`, `top`, `right`, `bottom`, `width`, `height` |
| `TreemapSeries` | `root`, `leafDepth`, `levels`, `sort`, `squareRatio`, `visibleMin`, `nodeClick` (`zoomToNode`, `link`, `false`), `zoomToNodeRatio`, `breadcrumb`, `breadcrumbColor`, `breadcrumbTextColor`, `breadcrumbTextSize`, `breadcrumbHeight`, `breadcrumbEmptyWidth`, `breadcrumbLeft`, `breadcrumbTop`, `breadcrumbRight`, `breadcrumbBottom`, `gapWidth`, `borderColor`, `borderWidth`, `left`, `top`, `right`, `bottom`, `width`, `height` |
| `SunburstSeries` | `root`, `radius`, `center`, `startAngle`, `clockwise`, `sort`, `borderColor`, `borderWidth`, `nodeClick` (`rootToNode`, `false`), `labelTurn` (`radial`, `tangential`) |
| `SankeySeries` | `nodes`, `links`, `orient`, `nodeWidth`, `nodeGap`, `nodeAlign`, `layoutIterations`, `sort` (`desc`, `none`), `curveness`, `lineColor`, `lineOpacity`, `left`, `top`, `right`, `bottom`, `width`, `height` |
| `ParallelSeries` | `rows`, `parallelArea` (the element; the first by default), `lineWidth`, `lineColor`, `lineOpacity`, `smooth` (`true`, or 0 to 1), `activeOpacity`, `inactiveOpacity` |

A bar's range is Ljós' own. Its `low` and `high` are a whisker across the
bar's end: a line from low to high through the bar's middle, with a cap at
either end half the bar's width, in `rangeColor` (the theme's text colour)
and `rangeWidth` (1). It grows with the bar, stands on a stack where the bar
does, and the value axis reaches every end of it. A label outside the bar
(`top`, `bottom`, `left`, `right`) stands past the whisker; one inside stays
in the bar. A bar's label and `{c}` are its value; the tooltip writes
`value (low–high)`; `describe()` gives each item its `low`, `high`,
`whisker` and `label`. In the option a ranged bar's item is
`{ value, low, high }`; a bar with neither is a plain bar.

### 2.2 Data

A series takes its data from exactly one of these; the first one set wins,
in this order. A type has only the properties of those it reads:

1. **Structured data** where the data is a tree, a graph or rows: `root` (a
   tree of `{ name, value, children }`) on tree, treemap and sunburst;
   `nodes` and `links` on graph and sankey; `rows` on radar
   (`[{ name, value: […] }]`) and parallel (a list of values each). These are
   plain QML values (`var`), not text.
2. **`items`**, ECharts' per-item form (`{ name, value, itemStyle, label }`)
   when items differ in style: on the types on two axes, pie, gauge and
   funnel.
3. **`dataset`**, a `Dataset` element several series share (below).
4. **`model`**, any item model (`ListModel`, a `Ljos.Models` model, a model a
   native type provides), with roles named by `xRole`, `valueRole` (the y, or
   the value of a pie slice), `nameRole`, for a heatmap `yRole`, for a
   candlestick `openRole`, `closeRole`, `lowRole`, `highRole`, and for a
   boxplot `minRole`, `q1Role`, `medianRole`, `q3Role`, `maxRole`. The chart
   listens to the model: rows inserted at the end are appended to the series'
   columns and the chart draws the new points (`appendData`); other changes
   re-read the rows the change names.
5. **`source`**, a `ChartData` object: a column store in Rust. An app's Rust
   code (or a bench, or a stream) fills it with `ChartData::set_columns`,
   `ChartData::append` and `ChartData::update`, which hand over whole `f64`
   columns without a value per point crossing into QML. Script can fill one
   too, with `setColumns({ x: […], y: […] })` and `appendColumns(…)`. A
   series names its columns with the same roles. This is the path for series
   of 10 000 points and more.
6. **Arrays**: `values` (`list<real>`), with `xValues` for a value x axis
   (scatter, a line over numbers) and `names` for the item names (pie,
   funnel, the categories a series brings). A heatmap has `yValues` too.
   Candlestick takes `open`, `close`, `low`, `high`; boxplot `min`, `q1`,
   `median`, `q3`, `max`.

In a dataset a role names a column by its dimension's name: `xRole` the one
along the x axis and `valueRole` the one along the y axis, whichever way the
chart stands, so horizontal bars have their numbers in `xRole`. A heatmap's
`valueRole` is the column of its colours, and its `yRole` the one along the y
axis. `encode` says the same in ECharts' words, and says more: names, the
columns of a radar or a parallel chart, and a column by its place, which a
role does not: `encode: ({ y: 2 })` is the third. Where both tell of the same
thing the role wins, one column at a time: `openRole` beside
`encode: ({ y: ["a", "b", "c", "d"] })` takes the place of `"a"` alone.

| Series | Keys of `encode` |
|---|---|
| line, area, bar, scatter | `x`, `y`, `itemName`, `seriesName` |
| candlestick, boxplot | the same, with the four or five columns on the axis of values: `{ y: ["open", "close", "low", "high"] }`, `{ y: ["min", "q1", "median", "q3", "max"] }` |
| heatmap | `x`, `y`, `value` |
| pie, funnel, gauge | `value`, `itemName` |
| radar | `indicator_0`, `indicator_1` …, `itemName` |
| parallel | `dim0`, `dim1` …, `itemName` |

What neither says is guessed as ECharts does. On two axes of which one is of
categories, the first column is the categories, whatever is in it, and the
series take the columns after it in turn; without an axis of categories they
take the columns in pairs. A pie and a funnel have their names in the first
column that is not numbers and their values in the first that is, and a gauge
has its value in the first column. Graph, tree, treemap, sunburst and sankey have no
`dataset`, here as in ECharts: a table has no links and no children.

- DECISION: rows that are objects, in a `Dataset` without `dimensions`, have
  their columns in the order of their names and not of the first row's keys,
  which are not kept in order on their way through the core. Name the columns
  with `dimensions`, a role or `encode` where the order counts.
- DECISION: the API keeps a series' numbers as columns (`Vec<f64>` per
  dimension), as ECharts' `SeriesData` does (`src/data/DataStore.ts`).
- Not yet: the core still reads a series' data as ECharts' JSON array of
  points, which the chart builds from the columns, the model or the arrays
  when a series changes (and only the new rows when rows are appended). At
  100 000 points that is about a twentieth of a frame (bench/RESULTS.md);
  reading the columns in place is the next step for the large cases.

### 2.3 Changes are incremental

Every element property has a `change` hook. A change marks that element and
that part dirty and asks the chart to repaint; the chart's paint read reads
only the dirty elements and patches only their part of the core
(`set_part`, and `append_data` for rows added at the end). An
axis's `min` changing does not re-read 1 000 series' data; a row appended to
a model appends one point. Layout still runs again on a change, as ECharts'
does.

The chart's state is the elements', so there is no `setOption`, no
`getOption` and no `notMerge`: an app changes a property, and the chart
moves to it (`morph`, section 6).

Signals replace the event JSON: `clicked(seriesIndex, dataIndex, name,
value)`, `hovered(seriesIndex, dataIndex)`, `legendToggled(name, shown)`,
`zoomed(index, start, end)`, `navigated(seriesIndex, action, path)` (a
treemap or a sunburst drilled into, a treemap zoomed to a node, or a tree
node folded: ECharts' `treemapRootToNode`, `sunburstRootToNode`,
`treemapZoomToNode` and `treeExpandAndCollapse`, with
`path` the node's index among its parent's children at each level; or a
graph roamed: ECharts' `graphRoam`, with action `roam` and `path` the
view's `[x, y, scale]`; or a parallel axis brushed: ECharts'
`axisareaselected`, with action `brush` and `path` the axis' column and the
interval's low and high, or the column alone when the interval was taken
away), and
`animate()`. Methods: `hover(x, y)`,
`leave()`, `zoomTo(index, start, end)`, `toggleLegend(name)`,
`zoomWindow(index)` (`list<real>`), `pointOf(part)` (`list<real>`),
`hiddenSeries()` (`list<string>`), `tooltipText()`. `pointOf` also finds
a breadcrumb's item, as `breadcrumb:<series>:<name>`. `describe()` stays as a
diagnostic for scenarios and the observer.

Logic an app writes about a chart (a formatter, a handler, a data
transform) is typed TypeScript in the app; the chart's own types have
TypeScript declarations from the same Rust source.

### 2.4 Repeated elements

A chart's elements are the objects written in it. An `Instantiator` among
them stands for the objects it made, in row order, so a chart of `n` series
is one `Instantiator { model: n; LineSeries { … } }`, and the chart follows
the Instantiator when its model changes. Not yet: an element given to the
chart's `resources` from script after it is made is not read until the
chart's elements change otherwise.

`Workload` (with the `workload` feature only, which the benchmarks turn on)
fills a `ChartData` with the benchmarks' random walks and moving points in
Rust: a bench of a million numbers made in script would run into the
engine's watchdog before it drew them. It is the benchmarks' and not part of
the API.

### 2.5 From ECharts

`fromOption` is a secondary path for bringing an existing ECharts chart
over: `ljos-charts from-option option.json` (and `ljos_charts::from_option`
in Rust) writes the equivalent `Chart { … }` QML, from the same table the
types are declared with, and refuses a key it has no property for rather
than drop it. It is a one-time conversion, not a run-time path.

The table below is the whole mapping the port reads. ECharts' style objects
fold into flat names by one rule each: `lineStyle.x` → `lineX`,
`areaStyle.x` → `areaX`, `itemStyle.x` → `x` on the series, `label.show` →
`labelVisible`, `label.x` → `labelX`, `emphasis.focus` → `emphasisFocus`,
`edgeLabel.show` → `edgeLabelVisible`, `edgeLabel.x` → `edgeLabelX`. The
parts of a component fold the same way: a gauge's `splitLine.x` →
`splitLineX`, a treemap's `breadcrumb.x` → `breadcrumbX`, a slider's
`handleStyle.x` → `handleX`, a parallel axis' `areaSelectStyle.x` → `brushX`,
and `show` → `…Visible`, or the part's name in the plural (`splitLines`).

| ECharts | Ljós |
|---|---|
| `title.text`, `.subtext`, `.left`, `.top` | `Title` `text`, `subtext`, `left`, `top` |
| `textStyle.fontSize`, `.color` of `title`, `legend` and `tooltip`; `title.subtextStyle` | `textSize`, `textColor`; `subtextSize`, `subtextColor` |
| `tooltip.axisPointer.lineStyle.color`, `.width`, `.type`, `.shadowStyle.color` | `Tooltip` `pointerColor`, `pointerWidth`, `pointerLineType`, `pointerShadowColor` |
| `legend.data`, `.selected`, `.selectedMode`, `.orient`, `.top` … | `Legend` `names`, `hidden` (the names `selected` maps to false), `selectedMode`, `orient`, `top` … |
| `tooltip.trigger`, `.formatter`, `.axisPointer.type` | `Tooltip` `trigger`, `formatter`, `pointer` |
| `grid.left`/`top`/`right`/`bottom`, `.containLabel` | `PlotArea` `left`, `top`, `right`, `bottom`, `containLabel` |
| `xAxis`, `yAxis` with `type: "value"` / `"category"` / `"time"` / `"log"` | `ValueAxis` / `CategoryAxis` / `TimeAxis` / `LogAxis` with `dimension: "x"` / `"y"`; with no `type` a `CategoryAxis` when it has `data`, else a `ValueAxis` |
| `xAxis.data` | `CategoryAxis.categories` |
| `xAxis.boundaryGap`, `.scale`, `.min`, `.max`, `.name`, `.position`, `.inverse`, `.splitNumber` | the same names on the axis |
| `xAxis.splitLine.show`, `.splitArea.show`, `.axisLabel.rotate`, `.axisLabel.interval`, `.axisLabel.formatter` | `splitLines`, `splitAreas`, `labelRotate`, `labelInterval`, `labelFormatter` |
| `xAxis.axisLabel.fontSize`, `.color`, `.margin`, `.inside`, `.show` | `labelSize`, `labelColor`, `labelMargin`, `labelsInside`, `labelsVisible` |
| `xAxis.axisTick.show`, `.inside`, `.length`, `.lineStyle.color`, `.alignWithLabel` | `ticksVisible`, `ticksInside`, `tickLength`, `tickColor`, `ticksAtLabels` |
| `xAxis.axisLine.show`, `.onZero`, `.lineStyle.color`, `.lineStyle.width`, `xAxis.splitLine.lineStyle.color`, `.width`, `.type` | `lineVisible`, `onZero`, `lineColor`, `lineWidth`, `splitLineColor`, `splitLineWidth`, `splitLineType` |
| `xAxis.nameGap`, `.nameTextStyle.fontSize`, `.nameTextStyle.color`, `.show` | `nameGap`, `nameSize`, `nameColor`, `visible` |
| `series[i].xAxisIndex`, `.yAxisIndex`, `xAxis.gridIndex`, `series[i].radarIndex`, `.parallelIndex`, `parallelAxis[i].parallelIndex` | `xAxis`, `yAxis`, `plotArea`, `radarAxes`, `parallelArea` (each the element) |
| `dataZoom.type`, `.start`, `.end`, `.startValue`, `.endValue`, `.filterMode`, `.xAxisIndex` | `DataZoom` `kind`, `start`, `end`, `startValue`, `endValue`, `filterMode`, `axis` |
| `visualMap` `type: "continuous"` / `"piecewise"` | `ColorScale` / `ColorSteps` |
| `visualMap.min`, `.max`, `.range`, `.inRange.color`, `.calculable`, `.realtime`, `.orient`, `.left`, `.bottom`, `.pieces`, `.minOpen`, `.maxOpen`, `.selectedMode`, `.seriesIndex`, `.dimension` | `min`, `max`, `range`, `colors`, `calculable`, `realtime`, `orient`, `left`, `bottom`, `pieces`, `minOpen`, `maxOpen`, `selectedMode`, `series`, `dimension` |
| `datarangeselected` event | `rangeSelected(index, selected)` signal |
| `dataset.source`, `.dimensions` | `Dataset` `rows` (or `model`), `dimensions` |
| `series[i].encode.x`, `.encode.y`, `.datasetIndex`, any other `.encode` | `xRole`, `valueRole`, `dataset`, `encode` |
| `radar.indicator`, `.shape`, `.center`, `.radius` | `RadarAxes` `indicators`, `shape`, `center`, `radius` |
| `parallel.left`, `.top`, `.right`, `.bottom`, `.width`, `.height`, `.layout` | `ParallelArea` `left`, `top`, `right`, `bottom`, `width`, `height`, `layout` |
| `parallelAxis[i].name`, `.type`, `.data`, `.min`, `.max` | `ParallelAxis` `name`, `kind`, `categories`, `min`, `max` |
| `series` `type: "line"` (with `areaStyle`: `AreaSeries`), `"bar"`, `"scatter"`, `"pie"`, `"candlestick"`, `"boxplot"`, `"heatmap"`, `"radar"`, `"gauge"`, `"funnel"`, `"graph"`, `"tree"`, `"treemap"`, `"sunburst"`, `"sankey"`, `"parallel"` | `LineSeries`, `BarSeries`, `ScatterSeries`, `PieSeries`, `CandlestickSeries`, `BoxplotSeries`, `HeatmapSeries`, `RadarSeries`, `GaugeSeries`, `FunnelSeries`, `GraphSeries`, `TreeSeries`, `TreemapSeries`, `SunburstSeries`, `SankeySeries`, `ParallelSeries` |
| `series[i].data` of numbers | `values` |
| `series[i].data` of `[x, y]` | `xValues`, `values` |
| `series[i].data` of `{ name, value }` all plain | `names`, `values` |
| `series[i].data` of items with their own style | `items` |
| `series[i].data` of `[open, close, low, high]` (candlestick) | `open`, `close`, `low`, `high` |
| `series[i].data` of `[min, q1, median, q3, max]` (boxplot) | `min`, `q1`, `median`, `q3`, `max` |
| `series[i].data` of `[x, y, value]` (heatmap) | `xValues`, `yValues`, `values` |
| `series[i].data` (tree, treemap, sunburst) | `root` (one root; several roots are its `children`) |
| `series[i].data`/`.nodes`, `.links`/`.edges` (graph, sankey) | `nodes`, `links` |
| `series[i].data` (parallel), (radar) | `rows`, `rows` |
| `series[i].lineStyle.width`, `.type`, `.opacity`, `.curveness` | `lineWidth`, `lineType`, `lineOpacity`, `curveness` |
| `series[i].areaStyle`, `.areaStyle.color`, `.opacity` | `area: true`, `areaColor`, `areaOpacity` |
| `series[i].itemStyle.color`, `.borderColor`, `.borderWidth`, `.borderRadius`, `.opacity` | `color`, `borderColor`, `borderWidth`, `borderRadius`, `opacity` |
| `series[i].label.show`, `.position`, `.formatter`, `.rotate` | `labelVisible`, `labelPosition`, `labelFormatter`, `labelRotate` |
| `series[i].edgeSymbol`, `.edgeSymbolSize`, `.edgeLabel.show`, `.edgeLabel.fontSize` | `edgeSymbols`, `edgeSymbolSize`, `edgeLabelVisible`, `edgeLabelSize` |
| `series[i].detail.formatter`, `.detail.valueAnimation`, `.progress.show`, `.progress.width` | `detailFormatter`, `detailAnimates`, `progress`, `progressWidth` |
| `series[i].breadcrumb.show` | `breadcrumb` |
| any other `series[i].key` the port reads (`smooth`, `step`, `stack`, `symbol`, `symbolSize`, `showSymbol`, `radius`, `center`, `sort`, `gap`, `layout`, `roam`, `initialTreeDepth`, …) | the same name |
| `color` (the palette), `backgroundColor`, `textStyle.color` | `Chart` `palette`, `backgroundColor`, `textColor` |
| `animation` | `Chart.animation`, or a series' `animation` |

### 2.6 Formatters that are functions

`labelFormatter` of an axis and `formatter` of the `Tooltip` take ECharts'
template or a function, `(value, index) => text` and `points => text`, with
the arguments ECharts gives them. The other formatters (a series' label, a
gauge's, a `ColorScale`'s) are templates.

- The core cannot call a script. A function stands in its option as a
  number, a layout that needs a text it makes writes the question down, and
  the item calls the function and lays out again until nothing is asked.
  That happens as the item is read, before its paint, so a property a
  function reads is a dependency of the chart.
- An answer is kept while a drawing uses it, so a chart that stands still
  calls nothing.
- DECISION: every text is asked for again whenever the chart is drawn: a
  handler of its own (`onHovered`, say) can write what one label's function
  reads before the paint the pointer asked for. Only a frame of an entrance
  or a morph asks each function for its first and its last text alone, and
  for the texts not seen before. So a property that only a label in the
  middle reads is not followed in the middle of an animation; it is from its
  last frame on.
- DECISION: a function that throws, or returns something that is neither
  text nor a number, does not take the chart with it: that text is written
  as it would be without a function, and the log says so once for each
  option, however many functions a binding makes for it. Empty text from
  the tooltip's shows no box.

### 2.7 For who does not see it, or has no pointer

- A chart is a graphic (`Accessible.Graphic`, `role="img"`), named by its
  `Title`, or "Chart", and described in the words of ECharts' `aria`: its
  series, and the first ten values of the first ten. `Accessible.name` and
  `Accessible.description` replace them; an app in another language than
  English gives its own. The words are taken from the drawing a paint has
  made, when it changed what they say, so a change costs no layout for them;
  natively they are made only once an assistive technology asks. There a
  chart that is asked about before it was painted, or that changes out of
  view, is laid out for its words alone, at most once in 100 ms.
- With the focus, Left and Right (Up and Down where the categories go up)
  move the axis pointer and its tooltip from category to category, Home and
  End to the first and the last, and Escape takes them away; so does the
  focus leaving. With an item tooltip they go from item to item. The place
  is kept as the category, value or item it is and not as a pixel, so new
  data or another size takes the tooltip along. On an axis of values the
  keys, like the pointer, stop where a value is missing only when the
  tooltip has a function, which is told of it. A key the
  chart has no use for is its parent's, and a chart without a `Tooltip` takes
  none.
- In a chart of several plot areas every one with something to stop at can be
  reached; one that is empty, or whose series are all hidden, is passed over.
  Along the axis, the key past a plot area's last stop goes on to the
  first of the next one in the order they are declared (and back, to the last
  of the one before); at the very end the pointer stays where it is. Across
  the axis, Up and Down (Left and Right where the categories go up) go to the
  nearest plot area that lies that way, one that overlaps this one sideways
  before one that does not: from the upper right of four to the lower right.
  There it stops at the same value where the two have the same kind of axis,
  else at the place nearest on the screen; in a plot area that stands the
  other way at its first stop, or its last when going back. With none that way
  the key is the parent's, so it still scrolls the page. Home and End are the
  plot area's own.
- DECISION: that makes the keys along the axis the ones that reach every plot
  area in any layout; those across it are the short way between plot areas
  over and under each other.
- `activeFocusOnTab: true` puts a chart in the tab order, as any item, and a
  press then gives it the focus too.

### 2.8 What the core reads

The elements become ECharts' option inside Rust, and the core reads it:

| Component | Ported from | State |
|---|---|---|
| `series` line, bar, scatter, pie | `src/chart/{line,bar,scatter,pie}` | working |
| `xAxis`/`yAxis` category, value, log, time | `src/coord/axisHelper.ts`, `src/scale/*` | working; time axis labels are plain dates |
| `grid`, `containLabel` | `src/coord/cartesian/Grid.ts` | working |
| `legend` plain, `selected`, `selectedMode` | `src/component/legend` | working; `type: scroll` pages on one line (`scrollDataIndex`, `pageFormatter`, `legendscroll`, `legendScroll`), horizontal only |
| `tooltip` item and axis, `formatter` as a template or a function | `src/component/tooltip` | working |
| `aria` | `src/visual/aria.ts` | the description in ECharts' English, for `Accessible` |
| `dataZoom` inside and slider | `src/component/dataZoom` | working |
| `visualMap` continuous and piecewise | `src/component/visualMap` | working; pieces by category, `inverse` and the hover indicator not yet |
| `dataset` with `source`, `dimensions`, `encode`, `seriesLayoutBy` | `src/data/helper/sourceHelper.ts` | working |
| `title` | `src/component/title` | working |
| themes `light`, `dark`, and a theme object | `src/theme/*` | working |

An option that is not given takes ECharts 6.1's default, and so does a
property that is not set. Where that is easy to miss:

- An axis with no `type` holds categories when it has `data`, else values;
  a `parallelAxis` too.
- A log axis' ticks are the powers of its base; `min` and `max` are values
  and end the axis where they are, a power or not. Its bars start at 1.
- `emphasisFocus` fades what is not in focus to a tenth, in the series on the
  same coordinate system unless `emphasisBlurScope` says otherwise. A
  sunburst focuses `descendant` and fades its pieces to a fifth; every other
  series focuses nothing.
- A `ColorScale` or `ColorSteps` without a `dimension` colours by the last
  column of the data. DECISION: a heatmap told which column its values are in
  (`valueRole`, or `encode.value`) is coloured by that one, where ECharts
  takes the last whatever `encode` says.
- A treemap's breadcrumb stands at the bottom in the middle; `breadcrumbRight`
  and `breadcrumbTop` win over that default.
- A sankey keeps the nodes of a column apart in the order of the places their
  links have pulled them to, round after round; `sort: "none"` (ECharts'
  `null`) keeps the order of `nodes`.
- `animation: false`, or more items than `animationThreshold` (2000), shows a
  series at once, entering and changing, also when others in the chart move.
- A scatter is drawn as large only when `large` is true, above
  `largeThreshold` points.
- A `DataZoom`'s percent on a value axis is of the data's own extent, of a
  stack's when there is one. `weakFilter` keeps a row while one of its values
  is in the window, or they lie on both sides of it.

It differs in these, each on purpose:

- DECISION: a chart of `series` on a plot area with no x axis element has a
  category axis. ECharts stops with `xAxis "0" not found`.
- DECISION: the single values of a line or a bar on an x axis of values stand
  at their index, 0, 1, 2. ECharts reads such a value as both x and y.
- DECISION: a focus fades at once, without ECharts' 300 ms: the scene is
  drawn when something changes, and hover is not an animation.
- DECISION: a scatter's label that is wider than its symbol is in the text's
  colour and not in the white of a label inside a mark, which would stand on
  the background.
- DECISION: a `DataZoom` whose `minSpan` is over its `maxSpan` takes the
  `minSpan`.

A property the core would not read is not declared, on the type where it
would do nothing. QML that sets it still compiles: the compiler warns of the
property and leaves it out. These options of ECharts' have no property, and are
not read:

| Option | Why |
|---|---|
| `large`, `largeThreshold` of `line` and `bar` | lines have none in ECharts either, `sampling` is theirs; bars are drawn one by one here, and look the same |
| `roam` of `treemap` | not ported. ECharts pans and zooms a treemap by default, which takes the wheel from the page it is on |
| `draggable` of `graph` | the force layout is settled before it is drawn, so there is nothing for a dragged node to pull at |
| `stackStrategy`, `stackOrder` | not read: a stack is ECharts' default, `samesign` in the order of the series |
| `grid.outerBoundsMode` | not read: a plot whose labels or names would leave the chart always gives them the room (`"auto"`), and `containLabel` keeps the labels inside its margins |
| `emphasis`, `blur` and `select` styles but `emphasis.scaleSize` of a pie | not read: what is under the pointer is drawn in ECharts' default emphasis |

And these the core reads, but the QML types say otherwise or not at all. The
elements of a row are the ones it is about, or all.

<!-- options-without-a-property -->

| Option | Of | Why |
|---|---|---|
| `type` | | the element's own type says it |
| `xAxisIndex`, `yAxisIndex`, `gridIndex`, `radarIndex`, `parallelIndex`, `datasetIndex`, `seriesIndex` | | the element itself is named: `xAxis`, `yAxis`, `plotArea`, `radarAxes`, `parallelArea`, `dataset`, `series` |
| `data`, `nodes`, `links`, `edges`, `encode`, `source` | | the data properties of 2.2 |
| `categories` | `ColorSteps` | not ported: pieces by category |
| `color`, `backgroundColor`, `textColor`, `fontFamily`, `fontSize` | `Chart` | `Chart`'s own `palette`, `backgroundColor`, `textColor`, `fontFamily` and `fontSize`, which go into the theme |
| `axisColor`, `splitLineColor`, `surfaceColor`, `tooltipBackgroundColor`, `accentColor` | `Chart` | a theme's, taken from `Ljos.Design`; an axis, a tooltip or a zoom has its own colours |
| `animation`, `animationThreshold` | `Chart` | each series has both; a chart that is not to move at all leaves `reveal` and `morph` at 1 |

Three tests in `src/properties.rs` of `ljos_charts` hold this. One sets every
option a property stands for, type by type, on the charts of
`src/properties.json`, and expects a chart that differs. One goes the other
way: it sets every option whose name is in the core's source, on every type,
and where the chart differs expects a property or a row of the last table. The
third writes in QML each property that stands for no option of its own (the
data, the roles, the elements named).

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
| Colours | `Ljos.Design`'s tokens, or `theme`, `palette` | section 7 |
| The chart, events | typed element properties and typed signals | the app owns the chart; section 2 |
| Large data | `ChartData` columns filled in Rust | no value per point crosses into QML |

On the web, the Rust is the same Rust built for wasm32 (`ljos-web faces`), so
data processing, layout and hit testing run as wasm, which ljos-web's render
split allows: wasm holds the app's logic, the DOM shows the result.

## 5. Drawing: ZRender's replacement

ZRender is a retained scene graph with its own animation loop, painted to a
canvas, SVG or VML. Ljós already has a retained display list, so the port keeps
ZRender's *shapes* (`src/graphic/shape/*`: rect, sector, ring, polyline,
smooth lines from `src/chart/line/poly.ts`) and drops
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
- `morph` (0 → 1) moves from the last layout to the new one when a property or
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

- DECISION: a chart's colours are the app's design tokens. When the app
  uses `Ljos.Design`, the chart reads its `Colors` singleton (a tracked read,
  so a change of scheme, contrast or seed hue repaints the chart):
  `canvas` is the background, `text` and `textMuted` the titles and labels,
  `border` the axis lines and split lines, `surface` what marks sit on and
  the tooltip's ground, and `Colors.dark` picks the dark variant of
  everything else. The series palette is `accent`, `info`, `success`,
  `warning`, `danger` and `link`, then ECharts' own nine for the rest, so a
  chart's first series is in the app's accent colour.
- Without `Ljos.Design`, `theme` is `"light"` or `"dark"` (ECharts' own,
  `src/theme/dark.ts`), and an empty `theme` follows `dark`.
- `palette` (`list<color>`), `backgroundColor` and `textColor` on `Chart`
  override any of it, and a series' `color` overrides the palette for that
  series.

## 8. Ljós primitives that are missing

Each is a gap the port works around today, and each belongs in Ljós rather
than in this repository:

1. **A transform op in the display list** (rotate/scale a run of ops). On the
   desktop every turned label (`axisLabel.rotate`, an axis name turned a
   quarter beside a vertical axis, the labels of a tree, a sunburst and a
   circular graph, and those along a graph's edges) is drawn as its glyphs'
   outlines (`item::GlyphOutlines`), turned about its anchor and filled; a
   label with a glyph that has no outline (a bitmap emoji) stands upright
   whole instead. On the web a glyph run is the page's own text, with no
   outlines to turn, so all of these stand upright there.
   An axis's labels are laid out by the core as they will be drawn: the
   backend says through `Measure::turns` whether it can turn a label, and
   an axis whose labels it cannot all turn has them all laid out upright,
   spaced, placed and given room as unturned labels. So on the web, and on
   the desktop for labels with a bitmap emoji, `describe()` gives those
   labels upright with no `rotate`, and a grid that contains its labels
   makes room for the upright text. Elsewhere `describe()` gives a turned
   label's box as drawn and its `rotate` in ECharts' degrees. The scenarios
   that check a turned label are `@native-only`.
2. **A clip op.** The series are clipped to the grid (`clip: true`) by
   geometry in the core: lines are cut, bars are clamped. Text and symbols
   half outside are left whole or dropped.
3. **Dashed strokes.** `lineStyle.type: "dashed"` is cut into segments in the
   core. A dash pattern on `PathStyle` would be one op instead of hundreds.
4. **Pointer position on hover move** in the item hook. `PointerItem.hover`
   only says in or out, so the demos add a `HoverHandler` and call
   `hover(x, y)`. A hover-move hook would make `Chart` work without it.
5. **Object lists, item models and structured values in ljos-web's
   facade.** Natively a type has `#[qml(list)]` lists, reads any item model
   (`Engine::model_from_value`, with its change listener) and takes a
   `serde_json::Value`; the web facade had none of the three, and the
   elements need all of them (the `elements` list, `model`, and `root`,
   `nodes`, `links`, `items`). They go to ljos-ui and ljos-web, not here.
6. **Text measurement without layout** in the paint context: the core asks
   only for a width, and a full layout per label is more than it needs.
7. **An off-screen picture for a crate's own types** in the `ljos` CLI
   (`ljos render` knows only QML's own types), so this repository needs its own
   `picture` binary.
8. **`Engine::set_internal` in ljos-web's facade.** On the desktop a native
   type writes its own read-only property with `set_internal`; the facade on
   wasm32 has only `set`. So `Chart.cursor`, which only the item should
   write, is a writable property for now.
9. **Text measured outside a paint in ljos-web's facade.** Natively
   `item::with_text_engine` lends the text engine; the facade's is made only
   for a paint, so a chart with a formatter function measures its labels on
   a canvas of its own there.
10. **A type's own accessible words in the `ljos` facade.** The hooks a
    native type tells its role, name and description with
    (`register_accessible_defaults`) are in `ljos_quick` and not in
    `ljos::item`, so this crate depends on `ljos_quick` for them alone; the
    web's facade has none, and the item writes its element's attributes.
11. **An `Instantiator`'s objects in ljos-web's facade.** Closed: the facade
   calls a method by name (`Engine::invoke_by_name`, hal-c2/ljos-ui#869) and
   ljos-web's `objectAt` is tracked (hal-c2/ljos-web#233), so on the web, as
   natively, a chart lists what an `Instantiator` made and follows it.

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

A treemap drills and zooms as ECharts' does (`TreemapView.ts`,
`treemapLayout.ts`, `Breadcrumb.ts`): a click on a node that `leafDepth`
cuts off shows its children, a click on any other moves it to the middle,
enlarged until it takes `zoomToNodeRatio` of the box, and the breadcrumb
goes back up. Each rectangle moves from where it was. Its roam is not
ported. Where the person has drilled to is the chart's, not an element's:
setting the series' properties again keeps it while the node is still
there.

A sunburst drills as ECharts' does (`SunburstView.ts`, `SunburstPiece.ts`,
`sunburstLayout.ts`): a click on a sector gives it the whole circle, with
its descendants in the rings outside, and a click on the middle goes one
level back up. `describe()` lists the middle as a breadcrumb, with the name
of the series.

A tree folds as ECharts' does (`TreeView.ts`, `layoutHelper.ts`): levels
deeper than `initialTreeDepth` start folded, a click on a node with
children folds or unfolds it and tells `navigated` with action `toggle`,
and `expandAndCollapse: false` shows every level and ignores clicks. Nodes
that appear grow out of where their parent was. Nodes that fold away go at
once, not into their parent. `layout: "radial"` puts the root in the middle
and each level on a ring further out. Each label sits along its ray, but it
is turned along it on the desktop and drawn upright on the web (see
"Missing").

A graph's edges end in symbols and carry labels as ECharts' do
(`edgeVisual.ts`, `adjustEdge.ts`, `helper/Line.ts`): an end with a symbol
(`arrow`, `triangle`, `diamond`, `rect`, `circle`, or an `empty` one) is cut
back to the node's rim, along the curve when it bends, and the symbol points
out of the line. A label sits at the `middle`, `start`, `end` or `inside*`
of its edge, from its formatter (`{b}` the name, `{c}` the value), else the
value, else the name. `roam` (`graphHelper.ts`, `roamHelper.ts`) pans by
drag and zooms by wheel about the pointer, 1.2 per notch, kept within
`scaleMin`/`scaleMax`; nodes grow by `nodeScaleRatio` of the zoom and labels
keep their size. A press that does not move is still a click. In the
declarative API `roam` is a bool; the option's `"move"` and `"scale"`
strings pan or zoom alone. The option's `zoom` and `center` are not ported.

A parallel axis brushes as ECharts' does (`ParallelAxisView.ts`,
`ParallelAxisModel.ts`, `Parallel.ts`, `parallelVisual.ts`): a drag in the
band `brushWidth` wide about an axis, reaching up to 30 px past its ends,
selects the values it passes, and a click there takes them away. Each axis
keeps one interval, in its values, or in its categories' indices for a
category axis. While any axis is brushed, a row inside every interval is
drawn at `activeOpacity` and the rest at `inactiveOpacity`. The interval
moves with the drag and is told at every step, as `realtime: true` does. A
drag on a brushed interval draws a new one rather than moving it, and the
intervals are the first series' on the system, as the axes are.

A visualMap chooses its values as ECharts' does (`ContinuousView.ts`,
`PiecewiseModel.ts`, `PiecewiseView.ts`, `sliderMove.ts`). A continuous map
with `calculable` has a handle at each end of its `range`, labelled with its
value to `precision` decimals: a handle dragged along the bar moves its end
and pushes the other rather than cross it, and a drag on the bar between
them moves both. A piecewise map lists its pieces from high at the top (low
at the left when horizontal), each a rounded symbol beside its text, from
`pieces` or from `splitNumber` equal steps, whose precision grows until the
step is written exactly. A click switches a piece, or in `single` mode makes
it the only one on. Values outside the range, or in a piece switched off,
are not drawn, and that part of the bar, or that piece's symbol, takes
`inactiveColor`. Either tells `rangeSelected`: the range `[low, high]`,
while it moves unless `realtime` is false, or the keys of the pieces on.
What the person chose is the chart's: a visualMap given again (or its
element changed) starts from its own `range` and pieces. The map's box is
sized for the labels at its whole extent, so it does not shift as a handle
moves. Only heatmap reads a visualMap, the values of the column `dimension`
names. Pieces by category, `inverse` and the
hover indicator are not ported.

The radar's colours come from the theme's neutral steps rather than ECharts' fixed greys. Its
scale is always `splitNumber` equal parts.

The force layout seeds its random start from a fixed value, so the same graph settles the same
way on every platform and every run, which a scenario or a picture test can rely on.

## 10. Testing

- `cargo test -p ljos_charts_core`: the option model, scales, layout and
  interaction, with no window.
- `cargo test -p ljos_charts --features picture,drive`: how the item paints
  text, what it tells a screen reader and when, in a window off-screen, and
  that every property does something and every option has one (2.8).
- `features/`: Gherkin scenarios per behaviour, run against the native
  picture and the core's events, and in Chromium against ljos-web
  (`mise run features`).
- `bench/`: the abtsoftware suite's line, append and scatter cases, Ljós
  native, Ljós web, ECharts canvas and ECharts SVG (`bench/RESULTS.md`).
