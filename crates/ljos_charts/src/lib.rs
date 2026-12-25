//! `Ljos.Charts`: the `Chart` item and the elements it is declared from.
//!
//! ```qml
//! Chart {
//!     Legend {}
//!     CategoryAxis { categories: ["Mon", "Tue", "Wed"] }
//!     ValueAxis {}
//!     BarSeries { name: "Sales"; values: [120, 200, 150] }
//! }
//! ```
//!
//! A derived work of Apache ECharts (`src/core/echarts.ts`, the `ECharts`
//! instance: its option, `dispatchAction`, the events it fires) and of
//! ZRender (`src/zrender.ts`, `src/Handler.ts`: the painter and the pointer
//! handling it hands to elements). Not affiliated with or endorsed by the
//! Apache Software Foundation.
//!
//! Everything a chart decides is in `ljos_charts_core`, which knows no
//! toolkit. This crate is the seam to Ljós: each element's typed properties
//! become one part of the core's option, and only the parts that changed
//! cross again; the core's marks become display-list ops; and pointer and
//! wheel input and keys go back to the core. A formatter that is a function
//! is called here too ([`ask`]), before the paint that shows its text. The
//! same source builds for the
//! desktop and, with the `web` feature, for ljos-web, whose facade replays
//! the ops on a canvas.

mod access;
mod data;
mod elements;
mod host;
pub mod import;
#[cfg(test)]
mod properties;
#[cfg(feature = "workload")]
mod workload;
#[cfg(feature = "workload")]
pub use workload::Workload;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use ljos::item::{self, DisplayListBuilder, ItemPaint, Rgba, TextEngine, kurbo};
use ljos::prelude::*;
use ljos_charts_core::scene::{self as cs, Align, Baseline, Fill, Mark, Measure, Seg};
use ljos_charts_core::{Anim, Question, Response, Spoken, Step, formatter};
use serde_json::{Map, Value as Json, json};

pub use data::{ChartData, Columns};
pub use elements::*;

use data::Rows;
use elements::Parts;

/// A chart: the series, axes and components declared in it, drawn.
///
/// `reveal` and `morph` are the entrance and the change to the last
/// values, each 0 to 1, for an animation to drive: the item never runs a
/// clock of its own, so a chart that is still costs nothing. `animate`
/// tells when a change wants `morph` played.
#[derive(Debug, QmlObject)]
#[qml(module = "Ljos.Charts", name = "Chart", extends = Item)]
pub struct Chart {
    #[qml(base)]
    pub item: Item,
    /// `"light"` or `"dark"` for ECharts' own colours; empty, the app's
    /// `Ljos.Design` colours where it imports them, else the one `dark` says.
    #[qml(notify)]
    pub theme: String,
    /// The app's palette is dark: what an empty `theme` follows without
    /// `Ljos.Design`.
    #[qml(notify)]
    pub dark: bool,
    /// The series colours, in turn, in place of the theme's.
    #[qml(notify)]
    pub palette: Vec<String>,
    /// The background, in place of the theme's.
    #[qml(notify)]
    pub background_color: String,
    /// The labels' colour, in place of the theme's.
    #[qml(notify)]
    pub text_color: String,
    /// The family every label, title and tooltip is measured and drawn in:
    /// one family name, as a `Text`'s `font.family` takes it. Empty, the
    /// toolkit's own.
    #[qml(notify)]
    pub font_family: String,
    /// The size of its text, in pixels: labels, legend and names in this
    /// size, and what is drawn larger (the title, the tooltip, a gauge's
    /// number) in proportion. 0, the theme's own: 12.
    #[qml(notify)]
    pub font_size: f64,
    /// The entrance, 0 (nothing drawn) to 1 (all drawn).
    #[qml(notify)]
    pub reveal: f64,
    /// The change to the last values, 0 (as they were) to 1 (as they are).
    #[qml(notify)]
    pub morph: f64,
    /// The person asked for less movement: changes fade, nothing slides.
    #[qml(notify)]
    pub reduced_motion: bool,
    /// The cursor the pointer should show over what it is on: `""`,
    /// `"pointer"`, `"grab"`, `"grabbing"`, `"ew-resize"`, `"crosshair"`.
    /// The item writes it as the pointer moves. It is not read-only, as it
    /// should be, because the web's facade cannot yet write a read-only
    /// property from native code (docs/DESIGN.md, missing primitive 8).
    #[qml(notify)]
    pub cursor: String,
    #[qml(skip)]
    core: Core,
}

impl Default for Chart {
    // `Item` is a unit struct on the web and holds state natively; one
    // spelling serves both.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(clippy::default_constructed_unit_structs)
    )]
    fn default() -> Self {
        Self {
            item: Item::default(),
            theme: String::new(),
            dark: false,
            palette: Vec::new(),
            background_color: String::new(),
            text_color: String::new(),
            font_family: String::new(),
            font_size: 0.0,
            reveal: 1.0,
            morph: 1.0,
            reduced_motion: false,
            cursor: String::new(),
            core: Core::default(),
        }
    }
}

#[qml_impl]
impl Chart {
    /// A person clicked an item: a bar, a point, a slice, a node.
    /// `value` is the item's number, or NaN where it has several.
    #[qml(signal)]
    fn clicked(series_index: i32, data_index: i32, series_name: String, name: String, value: f64);

    /// The pointer came onto an item.
    #[qml(signal)]
    fn hovered(series_index: i32, data_index: i32, series_name: String, name: String, value: f64);

    /// The pointer left an item.
    #[qml(signal)]
    fn unhovered(series_index: i32, data_index: i32, series_name: String, name: String, value: f64);

    /// A legend entry was switched: its series is `shown` or hidden.
    #[qml(signal)]
    fn legend_toggled(name: String, shown: bool);

    /// A scroll legend turned to the page that starts with entry `index`.
    #[qml(signal)]
    fn legend_scrolled(index: i32);

    /// Zoom window `index` moved to `start`..`end`, in percent.
    #[qml(signal)]
    fn zoomed(index: i32, start: f64, end: f64);

    /// A person moved a series' view: `action` is `rootToNode` (a
    /// treemap or a sunburst drilled into, or back up to, the node at `path`),
    /// `zoomToNode` or `toggle` (a tree node folded or unfolded), and
    /// `path` is the node's place, the index among its parent's children at
    /// each level from the root. For `roam` (a graph panned or zoomed),
    /// `path` is the view it came to: `[x, y, scale]`. For `brush` (a
    /// parallel axis brushed), `path` is the axis' column, then the
    /// interval's low and high values, or the column alone when a click
    /// took the interval away; a category axis' interval is in its
    /// categories' indices.
    #[qml(signal)]
    fn navigated(series_index: i32, action: String, path: Vec<f64>);

    /// A person chose what colour map `index` shows: for a `ColorScale`,
    /// `selected` is the range its handles came to, `[low, high]`; for
    /// `ColorSteps`, the pieces switched on, by their place.
    #[qml(signal)]
    fn range_selected(index: i32, selected: Vec<f64>);

    /// The values changed, under the person's hand or from a property:
    /// play `morph` from 0 to 1.
    #[qml(signal)]
    fn animate();

    /// The pointer is at (`x`, `y`) in the item, not pressed: what a
    /// `HoverHandler` sees. Shows the tooltip and the hover emphasis.
    #[qml(invokable)]
    fn hover(cx: &Cx, x: f64, y: f64) {
        with_core(cx.engine, cx.this, |c| c.pointer_move(cs::Point::new(x, y)));
    }

    /// The pointer left the item.
    #[qml(invokable)]
    fn leave(cx: &Cx) {
        with_core(cx.engine, cx.this, |c| c.leave());
    }

    /// Moves zoom window `index` to `start`..`end`, in percent.
    #[qml(invokable)]
    fn zoom_to(cx: &Cx, index: i32, start: f64, end: f64) {
        with_core(cx.engine, cx.this, |c| {
            c.zoom_to(index.max(0) as usize, start, end)
        });
    }

    /// Switches the legend entry `name`, as a click on it does.
    #[qml(invokable)]
    fn toggle_legend(cx: &Cx, name: String) {
        with_core(cx.engine, cx.this, |c| c.toggle_legend(&name));
    }

    /// Turns a scroll legend to the page holding entry `index`, as its
    /// arrows do.
    #[qml(invokable)]
    fn scroll_legend(cx: &Cx, index: i32) {
        with_core(cx.engine, cx.this, |c| {
            c.scroll_legend(index.max(0) as usize)
        });
    }

    /// Zoom window `index` as `[start, end]`, in percent.
    #[qml(invokable)]
    fn zoom_window(cx: &Cx, index: i32) -> Vec<f64> {
        let core = core_of(cx.engine, cx.this);
        let state = core.0.borrow();
        ljos_charts_core::zoom::zooms(state.chart.option())
            .get(index.max(0) as usize)
            .and_then(|z| {
                z.axes
                    .first()
                    .and_then(|k| state.chart.zoom_windows().get(k).copied())
            })
            .unwrap_or([0.0, 100.0])
            .to_vec()
    }

    /// What the tooltip shows as last painted, as lines of text (its header,
    /// then `name value` per row); empty when none shows.
    #[qml(invokable)]
    fn tooltip_text(cx: &Cx) -> String {
        core_of(cx.engine, cx.this)
            .0
            .borrow()
            .chart
            .tooltip_text()
            .to_owned()
    }

    /// Where a part was last drawn, as `[x, y]` in the item, or `[]`:
    /// `item:<series>:<data>`, `legend:<name>`, `grid:<index>`,
    /// `slider:<index>:start|end|filler`. For placing things by the chart
    /// (a popup by a bar) and for driving it as a person would.
    #[qml(invokable)]
    fn point_of(cx: &Cx, part: String) -> Vec<f64> {
        let p = core_of(cx.engine, cx.this).0.borrow().chart.point_of(&part);
        p.map_or_else(Vec::new, |p| vec![p.x, p.y])
    }

    /// The series names the legend has switched off.
    #[qml(invokable)]
    fn hidden_series(cx: &Cx) -> Vec<String> {
        core_of(cx.engine, cx.this)
            .0
            .borrow()
            .chart
            .hidden()
            .iter()
            .cloned()
            .collect()
    }

    /// A diagnostic, for tests and tools that inspect a chart: what it
    /// shows as last drawn, as JSON text: `grids`, `axes` (each with its
    /// `ticks`), `legend` (each `name` and whether `selected`), `sliders`
    /// (each window), `items` (each `name`, `value`, `color`), and the
    /// theme's `background` and `palette`. Not a way to change it.
    #[qml(invokable)]
    fn describe(cx: &Cx) -> String {
        core_of(cx.engine, cx.this)
            .0
            .borrow()
            .chart
            .describe()
            .to_string()
    }
}

/// An item model a series or a dataset reads, and its listener.
struct Watch {
    key: Option<usize>,
    model: host::Model,
    id: u64,
}

/// The core's chart, and what of the elements it was last given.
#[derive(Default)]
struct State {
    chart: ljos_charts_core::Chart,
    /// Every object declared in the chart as last read, and whether it is
    /// an element.
    seen: HashMap<ObjectId, bool>,
    /// The elements, in the order written.
    elements: Vec<ObjectId>,
    /// Each element's properties as last read.
    parts: HashMap<ObjectId, Parts>,
    /// Each element's list and index in the core's option.
    placed: HashMap<ObjectId, (&'static str, usize)>,
    watches: HashMap<ObjectId, Watch>,
    theme: Option<Json>,
    /// The formatters that are functions, by the element and the option
    /// each is of, and the number that stands for it in the core's option.
    functions: HashMap<(ObjectId, &'static str), (u64, Value)>,
    next_function: u64,
    /// The options a warning was given for: by where they are written, as a
    /// binding can make a new function each time it is evaluated.
    warned: HashSet<(ObjectId, &'static str)>,
    /// What the elements say changed since the functions were asked.
    changed: bool,
    /// Input asked for the repaint.
    nudged: bool,
    /// The moment and the size the functions were last asked for.
    asked_at: Option<(Anim, (f64, f64))>,
    /// The chart had the focus as it was last read with a tooltip the
    /// keyboard put there.
    focused: bool,
    /// What the chart says may be other than it was last told to.
    stale: bool,
    /// The chart was painted before.
    #[cfg(not(target_arch = "wasm32"))]
    painted: bool,
    /// What a screen reader was last told of it.
    told: access::Told,
}

#[derive(Clone, Default)]
struct Core(Rc<RefCell<State>>);

impl std::fmt::Debug for Core {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Core")
    }
}

fn core_of(engine: &Engine, chart: ObjectId) -> Core {
    engine
        .with(chart, |c: &Chart| c.core.clone())
        .unwrap_or_default()
}

fn int(v: Option<&Json>) -> i32 {
    v.and_then(Json::as_i64).unwrap_or(-1) as i32
}

fn text(v: Option<&Json>) -> String {
    v.and_then(Json::as_str).unwrap_or_default().to_owned()
}

/// What an input did, done: a repaint, the signals emitted, the morph asked for.
fn respond(engine: &Engine, chart: ObjectId, r: Response) {
    let cursor = r.cursor.unwrap_or("").to_owned();
    if item::prop(engine, chart, Chart::CURSOR) != cursor {
        let _ = engine.set(chart, Chart::CURSOR, cursor);
    }
    if r.repaint || r.animate {
        core_of(engine, chart).0.borrow_mut().nudged = true;
        item::repaint(engine, chart);
    }
    // A series switched off or a window moved is another chart to tell of;
    // the pointer over it is not.
    if r.events.iter().any(|e| {
        !matches!(
            e.get("type").and_then(Json::as_str),
            Some("click" | "mouseover" | "mouseout")
        )
    }) {
        core_of(engine, chart).0.borrow_mut().stale = true;
        access::reword(engine, chart);
    }
    let cx = Cx::new(engine, chart);
    for e in r.events {
        let item = || {
            (
                int(e.get("seriesIndex")),
                int(e.get("dataIndex")),
                text(e.get("seriesName")),
                text(e.get("name")),
                e.get("value").and_then(Json::as_f64).unwrap_or(f64::NAN),
            )
        };
        let _ = match e.get("type").and_then(Json::as_str) {
            Some("click") => {
                let (s, d, sn, n, v) = item();
                Chart::emit_clicked(&cx, s, d, sn, n, v)
            }
            Some("mouseover") => {
                let (s, d, sn, n, v) = item();
                Chart::emit_hovered(&cx, s, d, sn, n, v)
            }
            Some("mouseout") => {
                let (s, d, sn, n, v) = item();
                Chart::emit_unhovered(&cx, s, d, sn, n, v)
            }
            Some("legendselectchanged") => {
                // `selected` holds every legend item's state, by name.
                let name = text(e.get("name"));
                let shown = e
                    .get("selected")
                    .and_then(|s| s.get(&name))
                    .and_then(Json::as_bool)
                    .unwrap_or(true);
                Chart::emit_legend_toggled(&cx, name, shown)
            }
            Some("legendscroll") => Chart::emit_legend_scrolled(&cx, int(e.get("scrollDataIndex"))),
            Some("datazoom") => Chart::emit_zoomed(
                &cx,
                int(e.get("dataZoomIndex")),
                e.get("start").and_then(Json::as_f64).unwrap_or(0.0),
                e.get("end").and_then(Json::as_f64).unwrap_or(100.0),
            ),
            Some(
                t @ ("treemapRootToNode"
                | "sunburstRootToNode"
                | "treemapZoomToNode"
                | "treeExpandAndCollapse"
                | "graphRoam"
                | "axisareaselected"),
            ) => {
                let (action, key) = match t {
                    "treemapRootToNode" | "sunburstRootToNode" => ("rootToNode", "path"),
                    "treemapZoomToNode" => ("zoomToNode", "path"),
                    // A roam tells the view it came to, `[x, y, scale]`.
                    "graphRoam" => ("roam", "roam"),
                    // A brush tells the axis' dimension, then its interval;
                    // the dimension alone when it was taken away.
                    "axisareaselected" => ("brush", "path"),
                    _ => ("toggle", "path"),
                };
                let path = e
                    .get(key)
                    .and_then(Json::as_array)
                    .map(|p| p.iter().filter_map(Json::as_f64).collect())
                    .unwrap_or_default();
                Chart::emit_navigated(&cx, int(e.get("seriesIndex")), action.into(), path)
            }
            Some("datarangeselected") => Chart::emit_range_selected(
                &cx,
                int(e.get("visualMapIndex")),
                e.get("selected")
                    .and_then(Json::as_array)
                    .map(|p| p.iter().filter_map(Json::as_f64).collect())
                    .unwrap_or_default(),
            ),
            _ => Ok(()),
        };
    }
    if r.animate {
        let _ = Chart::emit_animate(&cx);
    }
}

/// What the chart draws this frame.
#[derive(Debug)]
struct Face {
    #[cfg(not(target_arch = "wasm32"))]
    engine: ljos::ljos_engine::WeakEngine,
    chart: ObjectId,
    core: Core,
    anim: Anim,
    family: Arc<str>,
}

/// The theme the core is given: the chart's own, else the app's design
/// colours, else ECharts' light or dark; then the chart's overrides.
fn theme_of(engine: &Engine, chart: ObjectId) -> Json {
    let theme: String = item::prop(engine, chart, Chart::THEME);
    let dark: bool = item::prop(engine, chart, Chart::DARK);
    let palette: Vec<String> = item::prop(engine, chart, Chart::PALETTE);
    let background: String = item::prop(engine, chart, Chart::BACKGROUND_COLOR);
    let text: String = item::prop(engine, chart, Chart::TEXT_COLOR);
    let family: String = item::prop(engine, chart, Chart::FONT_FAMILY);
    let size: f64 = item::prop(engine, chart, Chart::FONT_SIZE);
    let mut t = match theme.as_str() {
        "dark" | "light" => Map::new(),
        _ => match host::design_theme(engine) {
            Some(Json::Object(o)) => o,
            _ => Map::new(),
        },
    };
    let is_dark = match theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => t.get("dark").and_then(Json::as_bool).unwrap_or(dark),
    };
    t.insert("dark".into(), Json::Bool(is_dark));
    if !palette.is_empty() {
        t.insert("color".into(), json!(palette));
    }
    if !background.is_empty() {
        t.insert("backgroundColor".into(), Json::String(background));
    }
    if !text.is_empty() {
        t.insert("textColor".into(), Json::String(text));
    }
    // In the theme, so a new family lays the chart out again with the
    // widths it measures.
    if !family.is_empty() {
        t.insert("fontFamily".into(), Json::String(family));
    }
    if size > 0.0 {
        t.insert("fontSize".into(), json!(size));
    }
    Json::Object(t)
}

/// Each element's list and index: series, axes and components in the order
/// written, an axis by its `dimension` (the first unsaid one x, then y).
fn place(
    order: &[ObjectId],
    parts: &HashMap<ObjectId, Parts>,
) -> HashMap<ObjectId, (&'static str, usize)> {
    let mut count: HashMap<&'static str, usize> = HashMap::new();
    let mut out = HashMap::new();
    for id in order {
        let Some(p) = parts.get(id) else { continue };
        let slot = match p.slot {
            "axis" => match p.word("dimension") {
                Some("y") => "yAxis",
                Some("x") => "xAxis",
                _ if count.get("xAxis").copied().unwrap_or(0) == 0 => "xAxis",
                _ => "yAxis",
            },
            s => s,
        };
        let n = count.entry(slot).or_default();
        out.insert(*id, (slot, *n));
        *n += 1;
    }
    out
}

/// The option part element `id` is, with the other elements it names as
/// their indices and its rows read from wherever they are.
fn fragment(engine: &Engine, state: &State, id: ObjectId) -> Json {
    let p = &state.parts[&id];
    let mut f = p.frag.clone();
    if let Some(k) = p.kind {
        f.entry("type")
            .or_insert_with(|| Json::String(k.to_owned()));
    }
    for (name, other) in &p.refs {
        let Some((slot, index)) = state.placed.get(other) else {
            continue;
        };
        let key = match *name {
            "x_axis" => "xAxisIndex",
            "y_axis" => "yAxisIndex",
            "plot_area" => "gridIndex",
            "radar_axes" => "radarIndex",
            "parallel_area" => "parallelIndex",
            "dataset" => "datasetIndex",
            "axis" if *slot == "yAxis" => "yAxisIndex",
            "axis" => "xAxisIndex",
            _ => continue,
        };
        f.insert(key.into(), json!(index));
    }
    if p.word("area") == Some("true") {
        f.entry("areaStyle").or_insert_with(|| json!({}));
    }
    match p.slot {
        "series" => series_data(engine, state, id, p, &mut f),
        "dataset" => {
            if let Some(w) = state.watches.get(&id) {
                let roles = host::roles(&w.model);
                let mut rows = vec![json!(roles)];
                for r in 0..host::rows(&w.model) {
                    rows.push(Json::Array(
                        roles
                            .iter()
                            .map(|role| host::cell(engine, &w.model, r, role))
                            .collect(),
                    ));
                }
                f.insert("source".into(), Json::Array(rows));
            }
        }
        "legend" => {
            let hidden = p.text("hidden").unwrap_or_default();
            if !hidden.is_empty() {
                f.insert(
                    "selected".into(),
                    Json::Object(
                        hidden
                            .iter()
                            .map(|n| (n.clone(), Json::Bool(false)))
                            .collect(),
                    ),
                );
            }
        }
        _ => {}
    }
    Json::Object(f)
}

/// What the roles of a series of type `kind` are in a dataset's `encode`:
/// those that are one key each, and those that are the columns of `y`.
fn encoded_roles(
    kind: &str,
) -> (
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
) {
    match kind {
        "pie" | "funnel" | "gauge" => (&[("value_role", "value"), ("name_role", "itemName")], &[]),
        "radar" | "parallel" => (&[("name_role", "itemName")], &[]),
        "heatmap" => (
            &[
                ("x_role", "x"),
                ("y_role", "y"),
                ("value_role", "value"),
                ("name_role", "itemName"),
            ],
            &[],
        ),
        "candlestick" => (
            &[("x_role", "x"), ("name_role", "itemName")],
            &["open_role", "close_role", "low_role", "high_role"],
        ),
        "boxplot" => (
            &[("x_role", "x"), ("name_role", "itemName")],
            &["min_role", "q1_role", "median_role", "q3_role", "max_role"],
        ),
        _ => (
            &[
                ("x_role", "x"),
                ("value_role", "y"),
                ("name_role", "itemName"),
            ],
            &[],
        ),
    }
}

fn series_data(engine: &Engine, state: &State, id: ObjectId, p: &Parts, f: &mut Map<String, Json>) {
    let kind = p.kind.unwrap_or("line");
    let structured = |name| p.structured(name).cloned();
    match kind {
        "tree" | "treemap" | "sunburst" => {
            if let Some(root) = structured("root") {
                let data = if root.is_array() { root } else { json!([root]) };
                f.insert("data".into(), data);
                return;
            }
        }
        "graph" | "sankey" => {
            if let Some(nodes) = structured("nodes") {
                f.insert("data".into(), nodes);
            }
            if let Some(links) = structured("links") {
                f.insert("links".into(), links);
            }
            return;
        }
        "radar" | "parallel" => {
            if let Some(rows) = structured("rows") {
                f.insert("data".into(), rows);
                return;
            }
        }
        _ => {}
    }
    if let Some(items) = structured("items") {
        f.insert("data".into(), items);
        return;
    }
    if p.reference("dataset").is_some() {
        let mut encode = match f.remove("encode") {
            Some(Json::Object(given)) => given,
            _ => Map::new(),
        };
        let (one, several) = encoded_roles(kind);
        for (word, key) in one {
            if let Some(r) = p.word(word) {
                encode.insert((*key).into(), Json::String(r.to_owned()));
            }
        }
        // Values that are several columns: a role goes before what `encode`
        // has in its place, and one neither tells of is left empty.
        let roles: Vec<_> = several.iter().map(|word| p.word(word)).collect();
        if roles.iter().any(Option::is_some) {
            let given = match encode.remove("y") {
                Some(Json::Array(given)) => given,
                one => one.into_iter().collect(),
            };
            let place = |(i, role): (usize, &Option<&str>)| match role {
                Some(role) => json!(role),
                None => given.get(i).cloned().unwrap_or_default(),
            };
            let columns = roles.iter().enumerate().map(place).collect();
            encode.insert("y".into(), columns);
        }
        if !encode.is_empty() {
            f.insert("encode".into(), Json::Object(encode));
        }
        return;
    }
    // Handed over as columns after the option, by `columns_of`.
    let data = rows_of(engine, state, id, p, |rows| {
        if rows.by_columns(kind) {
            Vec::new()
        } else {
            rows.rows(kind, 0, rows.len())
        }
    });
    f.insert("data".into(), Json::Array(data));
}

/// Whether series `p` has its values from its model, store or arrays, as
/// [`rows_of`] reads them: it has none of what goes before those.
fn reads_rows(p: &Parts) -> bool {
    let first = ["items", "root", "nodes", "rows"];
    first.iter().all(|name| p.structured(name).is_none()) && p.reference("dataset").is_none()
}

/// Series `id`'s values as columns, when it is handed them so.
fn columns_of(
    engine: &Engine,
    state: &State,
    id: ObjectId,
    shared: &mut data::Shared,
) -> Option<ljos_charts_core::data::SeriesColumns> {
    let p = &state.parts[&id];
    if !reads_rows(p) {
        return None;
    }
    let kind = p.kind.unwrap_or("line");
    rows_of(engine, state, id, p, |rows| {
        rows.by_columns(kind)
            .then(|| rows.columns(shared))
            .flatten()
    })
}

/// `read` over the rows of series `id`, from its model, store or arrays.
fn rows_of<R>(
    engine: &Engine,
    state: &State,
    id: ObjectId,
    p: &Parts,
    read: impl FnOnce(&Rows<'_>) -> R,
) -> R {
    if let Some(w) = state.watches.get(&id) {
        return read(&Rows::model(engine, &w.model, p));
    }
    if let Some(store) = p
        .reference("source")
        .and_then(|s| data::store_of(engine, s))
    {
        return read(&Rows::store(&store, p));
    }
    read(&Rows::Arrays(p))
}

/// Keeps `id`'s model watched, for the rows it adds and its other changes.
fn watch(engine: &Engine, state: &mut State, chart: ObjectId, id: ObjectId) {
    let wanted = state.parts.get(&id).and_then(|p| p.model.clone());
    let key = wanted.as_ref().and_then(host::model_key);
    if let Some(w) = state.watches.get(&id)
        && wanted.is_some()
        && w.key == key
        && key.is_some()
    {
        return;
    }
    if let Some(w) = state.watches.remove(&id) {
        host::unsubscribe(&w.model, w.id);
    }
    let Some(v) = wanted else { return };
    let model = host::model(engine, &v, chart);
    let appends = state.parts.get(&id).is_some_and(|p| p.slot == "series");
    let id_ = id;
    let sub = host::subscribe(&model, move |engine, change| match change {
        host::Change::Appended { first, count } if appends => {
            elements::appended(engine, id_, first, count);
        }
        _ => elements::touch(engine, id_),
    });
    state.watches.insert(
        id,
        Watch {
            key,
            model,
            id: sub,
        },
    );
}

/// Brings the core up to the elements: all of them when one came or went,
/// else only the ones that changed, and only the rows added where that is
/// all that changed.
fn sync(engine: &Engine, chart: ObjectId, state: &mut State) {
    let kids = host::children(engine, chart);
    let mut order = Vec::with_capacity(kids.len());
    for k in &kids {
        let is = match state.seen.get(k) {
            Some(b) => *b,
            None => {
                let parts = elements::parts_of(engine, *k);
                let is = parts.is_some();
                if let Some(p) = parts {
                    elements::take_dirty(*k);
                    state.parts.insert(*k, p);
                    elements::adopt(*k, chart);
                }
                state.seen.insert(*k, is);
                is
            }
        };
        if is {
            order.push(*k);
        }
    }
    let mut structural = order != state.elements;
    if structural {
        for gone in state.elements.iter().filter(|e| !order.contains(e)) {
            state.parts.remove(gone);
            if let Some(w) = state.watches.remove(gone) {
                host::unsubscribe(&w.model, w.id);
            }
            elements::forget(*gone);
        }
        state.seen.retain(|k, _| kids.contains(k));
        state.functions.retain(|(e, _), _| order.contains(e));
        state.warned.retain(|(e, _)| order.contains(e));
    }
    let mut dirty = Vec::new();
    for e in &order {
        if elements::take_dirty(*e)
            && let Some(p) = elements::parts_of(engine, *e)
        {
            state.parts.insert(*e, p);
            dirty.push(*e);
        }
    }
    for e in &order {
        number(state, *e);
    }
    let placed = place(&order, &state.parts);
    structural |= placed != state.placed;
    state.placed = placed;
    if structural || !dirty.is_empty() {
        state.changed = true;
        state.stale = true;
    }
    for e in &order {
        if structural || dirty.contains(e) {
            watch(engine, state, chart, *e);
        }
        if let Some(store) = state.parts[e].reference("source") {
            data::uses(store, *e);
        }
    }
    if structural {
        let mut option = Map::new();
        for e in &order {
            let (slot, index) = state.placed[e];
            let list = option
                .entry(slot)
                .or_insert_with(|| Json::Array(Vec::new()))
                .as_array_mut()
                .expect("an array");
            debug_assert_eq!(list.len(), index);
            list.push(fragment(engine, state, *e));
            elements::take_appends(*e);
        }
        state.chart.replace_option(Json::Object(option));
        let mut shared = data::Shared::new();
        for e in &order {
            if let (&("series", index), Some(c)) =
                (&state.placed[e], columns_of(engine, state, *e, &mut shared))
            {
                state.chart.set_columns(index, Some(c));
            }
        }
        state.elements = order;
        return;
    }
    let mut shared = data::Shared::new();
    for e in &order {
        let (slot, index) = state.placed[e];
        if dirty.contains(e) {
            elements::take_appends(*e);
            let part = fragment(engine, state, *e);
            state.chart.set_part(slot, index, part);
            if slot == "series" {
                let c = columns_of(engine, state, *e, &mut shared);
                state.chart.set_columns(index, c);
            }
            if slot == "legend" {
                let hidden = state.parts[e].text("hidden").unwrap_or_default().to_vec();
                state.chart.set_hidden(hidden);
            }
            continue;
        }
        let appends = elements::take_appends(*e);
        if appends.is_empty() || slot != "series" || !reads_rows(&state.parts[e]) {
            continue;
        }
        state.changed = true;
        state.stale = true;
        if let Some(c) = columns_of(engine, state, *e, &mut shared) {
            // Columns grow by being handed over again: a copy of numbers,
            // not rows of JSON added to.
            state.chart.set_columns(index, Some(c));
            continue;
        }
        let p = &state.parts[e];
        let kind = p.kind.unwrap_or("line");
        let rows: Vec<Json> = rows_of(engine, state, *e, p, |rows| {
            appends
                .iter()
                .flat_map(|(first, count)| rows.rows(kind, *first, *count))
                .collect()
        });
        state.chart.append_data(index, rows);
    }
}

/// Puts in the option of element `e`, as just read, the number that stands
/// for each formatter of it that is a function. The same function keeps its
/// number, and with it what it answered.
fn number(state: &mut State, e: ObjectId) {
    let Some(parts) = state.parts.get_mut(&e) else {
        return;
    };
    if !std::mem::take(&mut parts.fresh) {
        return;
    }
    let funcs = std::mem::take(&mut parts.funcs);
    state
        .functions
        .retain(|(of, path), _| *of != e || funcs.iter().any(|(p, _)| p == path));
    for (path, f) in funcs {
        let id = match state.functions.get(&(e, path)) {
            Some((id, was)) if host::same(was, &f) => *id,
            _ => {
                state.next_function += 1;
                state.functions.insert((e, path), (state.next_function, f));
                state.next_function
            }
        };
        elements::put_path(&mut parts.frag, path, formatter::marker(id));
    }
}

/// How often a chart is laid out again for what its functions answered: a
/// longer label can move the axis, which can want other labels.
const ROUNDS: usize = 8;

/// Asks the chart's functions for the texts the coming paint shows, and
/// gives them to the core. Called as the chart is read, so a property a
/// function reads repaints the chart when it changes.
///
/// All are asked for afresh, whatever repaints the chart: an element that
/// changed, a property one function reads for one label, or input, whose
/// handlers may have written such a property before this paint. Only the
/// frames of an entrance or a morph, which nothing but the time asks for,
/// keep what was answered and ask for each function's first and last text
/// alone: that tells whether what all the texts read changed in the same
/// frame. The rest are tracked again from the animation's last frame.
fn ask(
    engine: &Engine,
    chart: ObjectId,
    core: &Core,
    anim: Anim,
    family: &Arc<str>,
    restyled: bool,
) {
    let size: (f64, f64) = (
        item::prop(engine, chart, Item::WIDTH),
        item::prop(engine, chart, Item::HEIGHT),
    );
    if !(size.0 > 0.0 && size.1 > 0.0) {
        return;
    }
    let probes = {
        let mut state = core.0.borrow_mut();
        let state = &mut *state;
        let nudged = std::mem::take(&mut state.nudged);
        let moved = state.asked_at.replace((anim, size)) != Some((anim, size));
        let still = anim.reveal >= 1.0 && anim.morph >= 1.0;
        let changed = std::mem::take(&mut state.changed);
        if changed || nudged || still || !(moved || restyled) {
            for (id, _) in state.functions.values() {
                state.chart.formatters().forget(*id);
            }
            Vec::new()
        } else {
            state.chart.formatters().probes()
        }
    };
    let said: Vec<Option<String>> = probes.iter().map(|q| call(engine, core, q)).collect();
    {
        let mut state = core.0.borrow_mut();
        let known = state.chart.formatters();
        let other: Vec<u64> = probes
            .iter()
            .zip(&said)
            .filter(|(q, text)| known.answer_to(q) != Some(*text))
            .map(|(q, _)| q.function)
            .collect();
        for function in other {
            known.forget(function);
        }
        for (q, text) in probes.iter().zip(said) {
            known.answer(q, text);
        }
    }
    for _ in 0..ROUNDS {
        let open = host::measured(family, |measure, same| {
            let mut state = core.0.borrow_mut();
            state.chart.prepare(size, measure, anim, same)
        });
        if open.is_empty() {
            break;
        }
        for q in open {
            let text = call(engine, core, &q);
            core.0.borrow_mut().chart.formatters().answer(&q, text);
        }
    }
    core.0.borrow_mut().chart.formatters().prune();
}

/// The text the function `q` asks makes, or `None` where it makes none:
/// said once for each option.
fn call(engine: &Engine, core: &Core, q: &Question) -> Option<String> {
    let found = core
        .0
        .borrow()
        .functions
        .iter()
        .find(|(_, (id, _))| *id == q.function)
        .map(|(at, (_, f))| (*at, f.clone()));
    let (at, f) = found?;
    // The core is let go of: a function may read the chart.
    let why = match host::call(engine, &f, &q.args) {
        Ok(text) => return Some(text),
        Err(why) => why,
    };
    if core.0.borrow_mut().warned.insert(at) {
        let what = match at.1 {
            "axisLabel.formatter" => "an axis's labelFormatter",
            _ => "the Tooltip's formatter",
        };
        host::warn(
            engine,
            &format!("{what} {why}; the chart writes its own text instead"),
        );
    }
    None
}

/// Takes away the tooltip the keyboard put there when the focus goes: the
/// next chart's is the one to read then.
fn unfocus(engine: &Engine, chart: ObjectId, core: &Core) {
    if !core.0.borrow().chart.is_stepped() {
        core.0.borrow_mut().focused = false;
        return;
    }
    let focused = host::flag(engine, chart, "activeFocus");
    let had = std::mem::replace(&mut core.0.borrow_mut().focused, focused);
    // Without the focus before either, the keys came by `Keys.forwardTo`.
    if focused || !had {
        return;
    }
    let left = core.0.borrow_mut().chart.leave();
    // This read is the repaint.
    core.0.borrow_mut().nudged = true;
    respond(
        engine,
        chart,
        Response {
            repaint: false,
            ..left
        },
    );
}

fn read(engine: &Engine, chart: ObjectId) -> Rc<dyn ItemPaint> {
    // Read here, so a change to any of them repaints the item.
    let anim = Anim {
        reveal: item::prop(engine, chart, Chart::REVEAL),
        morph: item::prop(engine, chart, Chart::MORPH),
        reduced: item::prop(engine, chart, Chart::REDUCED_MOTION),
    };
    let theme = theme_of(engine, chart);
    let family = Arc::from(
        theme
            .get("fontFamily")
            .and_then(Json::as_str)
            .unwrap_or_default(),
    );
    let core = core_of(engine, chart);
    unfocus(engine, chart, &core);
    let (restyled, asks) = {
        let mut state = core.0.borrow_mut();
        let restyled = state.theme.as_ref() != Some(&theme);
        if restyled {
            let dark = theme.get("dark").and_then(Json::as_bool).unwrap_or(false);
            state.chart.set_theme(theme.clone(), dark);
            state.theme = Some(theme);
        }
        sync(engine, chart, &mut state);
        (restyled, !state.functions.is_empty())
    };
    if asks {
        ask(engine, chart, &core, anim, &family, restyled);
    }
    Rc::new(Face {
        #[cfg(not(target_arch = "wasm32"))]
        engine: engine.downgrade(),
        chart,
        core,
        anim,
        family,
    })
}

/// Text widths as the toolkit lays the text out.
struct Measured<'a>(RefCell<&'a mut TextEngine>, &'a Arc<str>);

fn style(size: f32, bold: bool, family: &Arc<str>) -> item::TextStyle {
    let mut s = item::TextStyle::sized(size);
    s.family = family.clone();
    if bold {
        s.weight = 700.0;
    }
    s
}

impl Measure for Measured<'_> {
    fn width(&self, text: &str, size: f32, bold: bool) -> f64 {
        let layout = self.0.borrow_mut().layout(
            text,
            &style(size, bold, self.1),
            &item::LayoutParams::default(),
        );
        layout.lines.iter().map(|l| l.width).fold(0.0, f64::max)
    }

    fn line_height(&self, size: f32, bold: bool) -> f64 {
        let layout = self.0.borrow_mut().layout(
            "M",
            &style(size, bold, self.1),
            &item::LayoutParams::default(),
        );
        text_height(&layout)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn turns(&self, text: &str, size: f32, bold: bool) -> bool {
        ink_is_outlined(&mut self.0.borrow_mut(), text, &style(size, bold, self.1))
    }

    // On the web a glyph run is the page's own text, with no outlines to
    // turn (docs/DESIGN.md §8).
    #[cfg(target_arch = "wasm32")]
    fn turns(&self, _text: &str, _size: f32, _bold: bool) -> bool {
        false
    }
}

/// How tall a layout paints: its lines are its font's own height apart, the
/// height `Measured::line_height` gives the core for each line of a label.
fn text_height(layout: &item::TextLayout) -> f64 {
    layout.content_height.max(
        layout
            .lines
            .iter()
            .map(|l| l.top + l.height)
            .fold(0.0, f64::max),
    )
}

impl ItemPaint for Face {
    fn paint(&self, size: kurbo::Size, text: &mut TextEngine, out: &mut DisplayListBuilder) {
        let scene = {
            let measure = Measured(RefCell::new(&mut *text), &self.family);
            self.core
                .0
                .borrow_mut()
                .chart
                .build((size.width, size.height), &measure, self.anim)
        };
        #[cfg(not(target_arch = "wasm32"))]
        access::tell(&self.engine, self.chart, &self.core, self.anim);
        #[cfg(target_arch = "wasm32")]
        access::tell(self.chart, &self.core, self.anim);
        out.reserve(scene.marks.len());
        for mark in &scene.marks {
            paint_mark(mark, text, &self.family, out);
        }
    }
}

fn rgba(c: ljos_charts_core::color::Color) -> Rgba {
    Rgba::from_straight(c.r, c.g, c.b, c.a)
}

fn kpt(p: cs::Point) -> kurbo::Point {
    kurbo::Point::new(p.x, p.y)
}

fn krect(r: cs::Rect) -> kurbo::Rect {
    kurbo::Rect::new(r.x, r.y, r.right(), r.bottom())
}

fn bez(path: &cs::Path) -> kurbo::BezPath {
    let mut b = kurbo::BezPath::new();
    for seg in &path.segs {
        match *seg {
            Seg::Move(p) => b.move_to(kpt(p)),
            Seg::Line(p) => b.line_to(kpt(p)),
            Seg::Quad(c, p) => b.quad_to(kpt(c), kpt(p)),
            Seg::Cubic(c1, c2, p) => b.curve_to(kpt(c1), kpt(c2), kpt(p)),
            Seg::Close => b.close_path(),
        }
    }
    b
}

fn stops(stops: &[cs::Stop]) -> Vec<item::GradientStop> {
    stops
        .iter()
        .map(|s| item::GradientStop {
            offset: s.offset,
            color: rgba(s.color),
        })
        .collect()
}

fn brush(fill: &Fill) -> item::Brush {
    match fill {
        Fill::Solid(c) => item::Brush::Solid(rgba(*c)),
        Fill::Linear {
            start,
            end,
            stops: s,
        } => item::Brush::Gradient(Arc::new(item::BrushGradient::new(
            item::GradientGeometry::Linear {
                start: kpt(*start),
                end: kpt(*end),
            },
            stops(s),
            item::Spread::Pad,
        ))),
        Fill::Radial {
            center,
            radius,
            stops: s,
        } => item::Brush::Gradient(Arc::new(item::BrushGradient::new(
            item::GradientGeometry::Radial {
                focal: kpt(*center),
                focal_radius: 0.0,
                center: kpt(*center),
                radius: *radius,
            },
            stops(s),
            item::Spread::Pad,
        ))),
    }
}

/// A rectangle's fill as a `Paint`, where one says it: a radial gradient has none.
fn paint_of(fill: &Fill) -> Option<item::Paint> {
    match fill {
        Fill::Solid(c) => Some(item::Paint::Solid(rgba(*c))),
        Fill::Linear {
            start,
            end,
            stops: s,
        } => Some(item::Paint::LinearGradient(Arc::new(
            item::LinearGradient::new(kpt(*start), kpt(*end), stops(s)),
        ))),
        Fill::Radial { .. } => None,
    }
}

fn rounded_path(rect: kurbo::Rect, radius: f64) -> kurbo::BezPath {
    use kurbo::Shape as _;
    kurbo::RoundedRect::from_rect(rect, radius).to_path(0.1)
}

fn paint_mark(mark: &Mark, text: &mut TextEngine, family: &Arc<str>, out: &mut DisplayListBuilder) {
    match mark {
        Mark::Rect {
            rect,
            radius,
            fill,
            stroke,
        } => {
            let r = krect(*rect);
            let radii = [*radius as f32; 4];
            let border = stroke.map(|s| item::Border {
                width: s.width as f32,
                paint: item::Paint::Solid(rgba(s.color)),
            });
            match fill.as_ref().map(|f| (f, paint_of(f))) {
                Some((_, Some(paint))) => {
                    out.rounded_rect(r, radii, paint, border);
                }
                Some((f, None)) => {
                    out.shape(
                        Arc::new(rounded_path(r, *radius)),
                        item::ShapeStyle::Fill(item::FillRule::NonZero),
                        brush(f),
                    );
                    if border.is_some() {
                        out.rounded_rect(r, radii, item::Paint::Solid(Rgba::TRANSPARENT), border);
                    }
                }
                None => {
                    if border.is_some() {
                        out.rounded_rect(r, radii, item::Paint::Solid(Rgba::TRANSPARENT), border);
                    }
                }
            }
        }
        Mark::Path { path, fill, stroke } => {
            if let Some(f) = fill {
                match f {
                    Fill::Solid(c) => {
                        out.path(
                            bez(path),
                            item::PathStyle::Fill,
                            item::Paint::Solid(rgba(*c)),
                        );
                    }
                    _ => {
                        out.shape(
                            Arc::new(bez(path)),
                            item::ShapeStyle::Fill(item::FillRule::NonZero),
                            brush(f),
                        );
                    }
                }
            }
            if let Some(s) = stroke {
                out.path(
                    bez(path),
                    item::PathStyle::Stroke {
                        width: s.width as f32,
                    },
                    item::Paint::Solid(rgba(s.color)),
                );
            }
        }
        Mark::Shadow {
            rect,
            radius,
            blur,
            color,
        } => {
            out.shadow(
                krect(*rect),
                [*radius as f32; 4],
                *blur as f32,
                0.0,
                rgba(*color),
            );
        }
        Mark::Text(t) => paint_text(t, text, family, out),
    }
}

fn paint_text(
    t: &cs::Text,
    text: &mut TextEngine,
    family: &Arc<str>,
    out: &mut DisplayListBuilder,
) {
    let layout = text.layout(
        &t.text,
        &style(t.size, t.bold, family),
        &item::LayoutParams::default(),
    );
    let w = layout.lines.iter().map(|l| l.width).fold(0.0, f64::max);
    let h = text_height(&layout);
    // The box's corner from the anchor, before any turn: ECharts aligns a
    // turned label in its own frame, about the point it turns on.
    let dx = match t.align {
        Align::Left => 0.0,
        Align::Center => -w / 2.0,
        Align::Right => -w,
    };
    let dy = match t.baseline {
        Baseline::Top => 0.0,
        Baseline::Middle => -h / 2.0,
        Baseline::Bottom => -h,
    };
    let color = rgba(t.color);
    #[cfg(not(target_arch = "wasm32"))]
    if t.rotate != 0.0
        && paint_turned(
            t,
            &layout,
            text,
            family,
            kurbo::Point::new(dx, dy),
            color,
            out,
        )
    {
        return;
    }
    // On the web a glyph run is the page's own text, with no outlines to
    // turn, so a turned label stands upright there (docs/DESIGN.md §8), as
    // one with a glyph that has no outline does on the desktop. An axis's
    // labels never come here turned: the core asked `Measure::turns` and
    // laid them out upright, in the room it made for them.
    let (x, y) = (t.at.x + dx, t.at.y + dy);
    for line in &layout.lines {
        for run in &line.runs {
            out.glyphs(
                Arc::clone(&run.glyphs),
                kurbo::Vec2::new(x, y),
                color,
                run.decorations,
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    /// Glyph outlines by font and glyph, kept across frames and charts so a
    /// turned label reads each glyph from its font once.
    static OUTLINES: RefCell<item::GlyphOutlines> = RefCell::new(item::GlyphOutlines::new());
}

/// A turned label: the display list draws a glyph run only upright, so
/// its glyphs' outlines are turned about the anchor and filled instead.
///
/// False, with nothing drawn, when a glyph has no outline (a bitmap emoji):
/// turned, the label would lose it, so the caller draws it upright whole.
#[cfg(not(target_arch = "wasm32"))]
fn paint_turned(
    t: &cs::Text,
    layout: &item::TextLayout,
    text: &mut TextEngine,
    family: &Arc<str>,
    corner: kurbo::Point,
    color: Rgba,
    out: &mut DisplayListBuilder,
) -> bool {
    if !ink_is_outlined(text, &t.text, &style(t.size, t.bold, family)) {
        return false;
    }
    let mut path = kurbo::BezPath::new();
    OUTLINES.with_borrow_mut(|outlines| {
        outlined(layout, outlines, corner, |glyph| {
            path.extend(glyph);
            true
        })
    });
    if path.is_empty() {
        return false;
    }
    path.apply_affine(kurbo::Affine::translate((t.at.x, t.at.y)) * kurbo::Affine::rotate(t.rotate));
    out.shape(
        Arc::new(path),
        item::ShapeStyle::Fill(item::FillRule::NonZero),
        item::Brush::Solid(color),
    );
    true
}

/// Whether every glyph that draws ink in `text` has an outline to turn.
///
/// A glyph without an outline is either blank, as a space or a line break
/// is, or a picture (a bitmap emoji), and a layout's glyphs do not say which
/// characters they draw. Laid out with its blanks taken away, the text's
/// every glyph is ink, so an empty one there is a picture. The core asks
/// this through `Measure::turns` to lay such a label out upright, and the
/// painter asks it again for the turned text the core lays out elsewhere.
#[cfg(not(target_arch = "wasm32"))]
fn ink_is_outlined(text: &mut TextEngine, label: &str, style: &item::TextStyle) -> bool {
    let ink: String = label.chars().filter(|c| !c.is_whitespace()).collect();
    let probe = text.layout(&ink, style, &item::LayoutParams::default());
    OUTLINES.with_borrow_mut(|outlines| {
        outlined(&probe, outlines, kurbo::Point::ZERO, |glyph| {
            !glyph.is_empty()
        })
    })
}

/// Each glyph's outline in `layout`, from `corner`, until `each` says stop;
/// false if it did.
#[cfg(not(target_arch = "wasm32"))]
fn outlined(
    layout: &item::TextLayout,
    outlines: &mut item::GlyphOutlines,
    corner: kurbo::Point,
    mut each: impl FnMut(kurbo::BezPath) -> bool,
) -> bool {
    layout.lines.iter().flat_map(|line| &line.runs).all(|run| {
        let mut one = item::GlyphRun {
            glyphs: Vec::with_capacity(1),
            ..(*run.glyphs).clone()
        };
        run.glyphs.glyphs.iter().all(|g| {
            one.glyphs.clear();
            one.glyphs.push(*g);
            each(outlines.path(&one, corner))
        })
    })
}

fn point(at: kurbo::Point) -> cs::Point {
    cs::Point::new(at.x, at.y)
}

fn with_core(
    engine: &Engine,
    chart: ObjectId,
    f: impl FnOnce(&mut ljos_charts_core::Chart) -> Response,
) {
    let core = core_of(engine, chart);
    let r = f(&mut core.0.borrow_mut().chart);
    respond(engine, chart, r);
}

/// Registers `Ljos.Charts` and the hooks its `Chart` paints and is handled with.
pub fn register(engine: &Engine) {
    macro_rules! register_all {
        ($($t:ident),*) => {
            #[cfg(not(feature = "workload"))]
            engine.register_module(ljos::module!("Ljos.Charts" 1.0 => [Chart, ChartData, $($t),*]));
            #[cfg(feature = "workload")]
            engine.register_module(ljos::module!("Ljos.Charts" 1.0 => [Chart, ChartData, Workload, $($t),*]));
        };
    }
    elements::every_element!(register_all);
    item::register_paint_item::<Chart>(engine, read);
    item::register_pointer_item::<Chart>(
        engine,
        item::PointerItem {
            press: |engine, chart, _, at| {
                // A chart the Tab key goes to is one a click goes to too.
                if host::flag(engine, chart, "activeFocusOnTab") {
                    item::force_active_focus(engine, chart, item::FocusReason::Mouse);
                }
                with_core(engine, chart, |c| c.press(point(at)));
                true
            },
            moved: |engine, chart, _, at| with_core(engine, chart, |c| c.pointer_move(point(at))),
            release: |engine, chart, _, at| with_core(engine, chart, |c| c.release(point(at))),
            cancel: |engine, chart| with_core(engine, chart, |c| c.leave()),
            hover: |engine, chart, inside| {
                if !inside {
                    with_core(engine, chart, |c| c.leave());
                }
            },
        },
    );
    item::register_wheel_item::<Chart>(
        engine,
        item::WheelItem {
            wheel: |engine, chart, event, at| {
                let notches = event.angle_delta.y / item::WheelEvent::NOTCH;
                let core = core_of(engine, chart);
                let r = core.0.borrow_mut().chart.wheel(point(at), notches);
                let used = r.repaint;
                respond(engine, chart, r);
                used
            },
        },
    );
    item::register_key_item::<Chart>(
        engine,
        item::KeyItem {
            shortcut_override: |_, _, _| false,
            press: key_pressed,
            release: |_, _, _| false,
        },
    );
    access::register(engine);
}

/// The arrow keys, Home and End move the axis pointer and its tooltip, and
/// Escape takes them away. False for a key the chart has no use for, which
/// is then for what the chart is in.
fn key_pressed(engine: &Engine, chart: ObjectId, event: &item::KeyEvent) -> bool {
    use item::{Modifiers, key};
    let held = [
        Modifiers::SHIFT,
        Modifiers::CONTROL,
        Modifiers::ALT,
        Modifiers::META,
    ];
    if held.into_iter().any(|m| event.modifiers.contains(m)) {
        return false;
    }
    let step = match event.key {
        key::LEFT => Some(Step::Left),
        key::RIGHT => Some(Step::Right),
        key::UP => Some(Step::Up),
        key::DOWN => Some(Step::Down),
        key::HOME => Some(Step::First),
        key::END => Some(Step::Last),
        key::ESCAPE => None,
        _ => return false,
    };
    let core = core_of(engine, chart);
    let r = {
        let chart = &mut core.0.borrow_mut().chart;
        match step {
            Some(step) => chart.step(step),
            None => chart.dismiss(),
        }
    };
    let Some(r) = r else { return false };
    // Known from here on, so that a focus lost before the next paint takes
    // the tooltip with it.
    let focused = host::flag(engine, chart, "activeFocus");
    core.0.borrow_mut().focused = focused;
    respond(engine, chart, r);
    true
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use ljos::item::{DrawOp, kurbo::Shape};
    use ljos_charts_core::color::Color;

    fn label(rotate_degrees: f64) -> cs::Text {
        labelled("Category number 1", rotate_degrees)
    }

    fn labelled(text: &str, rotate_degrees: f64) -> cs::Text {
        cs::Text {
            at: cs::Point::new(300.0, 200.0),
            text: text.into(),
            size: 12.0,
            color: Color::BLACK,
            align: Align::Right,
            baseline: Baseline::Middle,
            bold: false,
            // The core keeps ECharts' anticlockwise degrees as clockwise radians.
            rotate: -rotate_degrees.to_radians(),
        }
    }

    fn painted(t: &cs::Text) -> Vec<DrawOp> {
        let mut text = TextEngine::new();
        let mut out = DisplayListBuilder::new();
        paint_text(t, &mut text, &Arc::from(""), &mut out);
        out.finish().ops().to_vec()
    }

    #[test]
    fn an_upright_label_is_drawn_as_its_glyphs() {
        let ops = painted(&label(0.0));
        assert!(matches!(ops.as_slice(), [DrawOp::Glyphs { .. }]), "{ops:?}");
    }

    #[test]
    fn a_turned_label_is_drawn_turned_about_its_anchor() {
        let ops = painted(&label(45.0));
        let [DrawOp::Shape { path, .. }] = ops.as_slice() else {
            panic!("a turned label is one filled shape, not an upright run: {ops:?}");
        };
        let ink = path.bounding_box();
        // Upright, the name is one line high and ends at the anchor. Turned
        // 45 degrees anticlockwise about its right end, it hangs down and to
        // the left of it, about as tall as it is wide.
        assert!(ink.height() > 3.0 * 12.0, "turned: {ink:?}");
        assert!((ink.width() - ink.height()).abs() < 12.0, "{ink:?}");
        assert!(ink.x1 <= 300.0 + 12.0 && ink.x0 < 300.0 - 40.0, "{ink:?}");
        assert!(ink.y1 > 200.0 + 40.0 && ink.y0 > 200.0 - 12.0, "{ink:?}");
    }

    /// The ink of what `ops` fill: one turned label.
    fn ink(ops: &[DrawOp]) -> kurbo::Rect {
        let [DrawOp::Shape { path, .. }] = ops else {
            panic!("a turned label is one filled shape, not an upright run: {ops:?}");
        };
        path.bounding_box()
    }

    /// Whether this machine's font for `c` gives it an outline to turn.
    fn has_outline(c: &str) -> bool {
        let layout = TextEngine::new().layout(
            c,
            &style(12.0, false, &Arc::from("")),
            &item::LayoutParams::default(),
        );
        let mut found = false;
        OUTLINES.with_borrow_mut(|outlines| {
            outlined(&layout, outlines, kurbo::Point::ZERO, |glyph| {
                found |= !glyph.is_empty();
                true
            })
        });
        found
    }

    #[test]
    fn a_turned_label_of_lines_is_drawn_turned() {
        // A line break draws nothing, and is no picture lost.
        let one = ink(&painted(&labelled("Sales", 90.0)));
        let two = ink(&painted(&labelled("Sales\r\nNorth", 90.0)));
        // Turned a quarter, the lines stand side by side.
        assert!(two.width() > one.width() + 6.0, "{one:?} against {two:?}");
    }

    #[test]
    fn a_turned_label_keeps_a_picture_before_a_line_break() {
        let t = labelled("\u{1F4C8}\r\nSales", 45.0);
        let ops = painted(&t);
        if has_outline("\u{1F4C8}") {
            ink(&ops);
        } else {
            // The break's blanks do not hide the picture: the label stands
            // upright whole.
            assert!(
                matches!(ops.first(), Some(DrawOp::Glyphs { .. })),
                "{ops:?}"
            );
        }
    }

    #[test]
    fn a_turned_label_of_lines_paints_inside_the_box_it_is_described_by() {
        // The core counts each line of a label as tall as the toolkit sets
        // its lines apart, so the box it makes room for is the one painted.
        let mut text = TextEngine::new();
        let family: Arc<str> = Arc::from("");
        let mut chart = ljos_charts_core::Chart::new();
        chart.set_option(
            &json!({
                "grid": {"left": 8, "top": 16, "right": 24, "bottom": 8, "containLabel": true},
                "xAxis": {"type": "category", "data": ["a", "First line\nsecond line\nthird line", "b"],
                          "axisLabel": {"rotate": 45, "interval": 0}},
                "yAxis": {"type": "value"},
                "series": [{"type": "bar", "data": [1, 2, 3]}],
            }),
            true,
        );
        let (width, height) = (640.0, 400.0);
        let scene = {
            let measure = Measured(RefCell::new(&mut text), &family);
            chart.build((width, height), &measure, Anim::default())
        };
        let t = scene
            .marks
            .iter()
            .find_map(|m| match m {
                Mark::Text(t) if t.text.starts_with("First") => Some(t.clone()),
                _ => None,
            })
            .expect("the long name is labelled");
        let mut out = DisplayListBuilder::new();
        paint_text(&t, &mut text, &family, &mut out);
        let ink = ink(out.finish().ops());
        let described = chart.describe();
        let b = &described["axes"][0]["labels"][1];
        let at = |k: &str| b[k].as_f64().unwrap();
        let slack = 1.0;
        assert!(
            ink.x0 >= at("x") - slack
                && ink.y0 >= at("y") - slack
                && ink.x1 <= at("x") + at("width") + slack
                && ink.y1 <= at("y") + at("height") + slack,
            "{ink:?} painted outside {b}"
        );
        assert!(
            ink.x0 >= 8.0 - slack
                && ink.x1 <= width - 24.0 + slack
                && ink.y1 <= height - 8.0 + slack,
            "{ink:?} past the margins"
        );
    }

    #[test]
    fn a_line_of_a_label_counts_as_tall_as_it_is_painted() {
        let mut text = TextEngine::new();
        let family: Arc<str> = Arc::from("");
        let line = Measured(RefCell::new(&mut text), &family).line_height(12.0, false);
        let three = text.layout(
            "First\nsecond\nthird",
            &style(12.0, false, &family),
            &item::LayoutParams::default(),
        );
        assert!(
            (text_height(&three) - 3.0 * line).abs() < 0.5,
            "{line} a line"
        );
    }

    #[test]
    fn a_turned_label_keeps_a_glyph_that_has_no_outline() {
        // A colour emoji font draws its glyphs as pictures, with no outline
        // to turn: the label stands upright whole rather than turned
        // without them. Where the emoji has an outline, it is turned with
        // the rest, so the label is as long turned as upright.
        let t = labelled("\u{1F4C8} Sales", 45.0);
        let width = TextEngine::new()
            .layout(
                &t.text,
                &style(t.size, t.bold, &Arc::from("")),
                &item::LayoutParams::default(),
            )
            .lines
            .iter()
            .map(|l| l.width)
            .fold(0.0, f64::max);
        match painted(&t).as_slice() {
            [DrawOp::Glyphs { .. }, ..] => {}
            [DrawOp::Shape { path, .. }] => {
                let ink = path.bounding_box();
                let along = (ink.width() + ink.height()) / std::f64::consts::SQRT_2;
                assert!(along > width - 2.0, "{ink:?} for a label {width} wide");
            }
            ops => panic!("{ops:?}"),
        }
    }
}
