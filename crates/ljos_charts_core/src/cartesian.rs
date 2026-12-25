//! The rectangular coordinate system: grids, their axes, and the line, bar
//! and scatter series drawn on them.
//!
//! Ported from ECharts `src/coord/cartesian/Grid.ts` (axes placed in a grid,
//! `onZero`), `src/coord/cartesian/cartesianAxisHelper.ts`,
//! `src/component/axis/AxisBuilder.ts` and `CartesianAxisView.ts` (axis line,
//! ticks, labels, names, split lines), `src/coord/axisTickLabelBuilder.ts`
//! (the automatic label interval), `src/layout/barGrid.ts`
//! (`calcBarWidthAndOffset`, `layout`), `src/processor/dataStack.ts`
//! (`samesign` stacking), `src/chart/line/LineView.ts`
//! (segments, `step`, area; `poly.ts`'s curves are in `curve.rs`), `src/chart/bar/BarView.ts`,
//! `src/chart/scatter/ScatterView.ts` and `src/util/symbol.ts`; candlestick
//! from `src/chart/candlestick/candlestickLayout.ts`, `CandlestickSeries.ts`
//! and `CandlestickView.ts`; boxplot from `src/chart/boxplot/boxplotLayout.ts`,
//! `BoxplotSeries.ts` and `BoxplotView.ts`; heatmap from
//! `src/chart/heatmap/HeatmapView.ts` and `HeatmapSeries.ts`.

use crate::color::Color;
use crate::curve::{self, Smoothing};
use crate::data::{Cell, Shape, cell_json};
use crate::formatter::Formatters;
use crate::layout::{Fields, parse_date, place, template, time_label, value_label};
use crate::model::{
    AxisInfo, AxisLabel, Ctx, GridInfo, Held, Hit, HitShape, ItemExtras, Label, LabelShown, Layout,
    PointRun, Raw, RunPoint, SeriesRef, Track, exponent, fill_of,
};
use crate::number::{add_commas, js_number, parse_percent, round};
use crate::option::{at, flag, list, num, text};
use crate::scale::{Fixed, IntervalScale, Scale};
use crate::scene::{
    Align, Baseline, Fill, Path, Point, Rect, Scene, Stroke, Text, clip_polygon, clip_polyline,
    line_feeds, lines,
};
use crate::zoom::FilterMode;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The series types drawn on a grid.
pub fn is_cartesian(kind: &str) -> bool {
    matches!(
        kind,
        "line" | "bar" | "scatter" | "effectScatter" | "candlestick" | "k" | "boxplot" | "heatmap"
    )
}

/// The series whose items are several values at one base: `[open, close,
/// lowest, highest]` or `[min, Q1, median, Q3, max]`.
fn is_multi(kind: &str) -> bool {
    matches!(kind, "candlestick" | "k" | "boxplot")
}

/// What each of a multi-value item's values is called in its tooltip.
fn multi_names(kind: &str) -> &'static [&'static str] {
    if kind == "boxplot" {
        &["min", "Q1", "median", "Q3", "max"]
    } else {
        &["open", "close", "lowest", "highest"]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Category,
    Value,
    Time,
    Log,
}

struct AxisDef<'a> {
    key: String,
    x: bool,
    index: usize,
    opt: &'a Value,
    kind: Kind,
    categories: Vec<String>,
    /// Categories found in the data rather than written on the axis.
    open: bool,
}

impl AxisDef<'_> {
    fn cell(&mut self, c: &Cell) -> Option<f64> {
        match (self.kind, c) {
            (_, Cell::Empty) => None,
            (Kind::Category, Cell::Str(s)) => match self.categories.iter().position(|c| c == s) {
                Some(i) => Some(i as f64),
                None if self.open => {
                    self.categories.push(s.clone());
                    Some((self.categories.len() - 1) as f64)
                }
                None => None,
            },
            (Kind::Time, Cell::Str(s)) => parse_date(s),
            (Kind::Log, c) => c.num().filter(|v| *v > 0.0),
            (_, c) => c.num(),
        }
    }
}

/// One item laid on the grid: its base value and the span of its value.
#[derive(Clone, Copy, Debug)]
struct Item {
    index: usize,
    base: f64,
    /// Where the value starts: the stack below it, or the axis's base.
    from: Option<f64>,
    to: f64,
    /// A scatter item's other values (`[x, y, size, …]` keeps `size` here).
    extra: Option<f64>,
    /// A bar's range around its value, `[low, high]`, on the value axis:
    /// moved with the stack it stands on, as `from` and `to` are.
    range: Option<[f64; 2]>,
}

struct Laid<'a> {
    s: SeriesRef<'a>,
    x_axis: usize,
    y_axis: usize,
    base_is_y: bool,
    items: Vec<Item>,
    names: Sparse<String>,
    raw: Vec<Raw>,
    styles: Sparse<Value>,
    /// A multi-value item's values, in the order the option writes them.
    vals: Sparse<Vec<f64>>,
}

/// What only some items have, one per item: nothing is held until an item
/// has one, as most of a large series' items have no name or style of
/// their own.
struct Sparse<T> {
    has: Vec<Option<T>>,
    len: usize,
}

impl<T> Sparse<T> {
    fn new() -> Self {
        Sparse {
            has: Vec::new(),
            len: 0,
        }
    }

    fn push(&mut self, v: Option<T>) {
        if v.is_some() && self.has.is_empty() {
            self.has.resize_with(self.len, || None);
        }
        if !self.has.is_empty() || v.is_some() {
            self.has.push(v);
        }
        self.len += 1;
    }

    fn get(&self, k: usize) -> Option<&T> {
        self.has.get(k)?.as_ref()
    }

    fn retain_by(&mut self, keep: &[bool]) {
        if !self.has.is_empty() {
            retain_by(&mut self.has, keep);
        }
        self.len = keep.iter().filter(|k| **k).count();
    }
}

/// `getAxisType`: an axis with no `type` is one of categories when it has
/// `data`, and of values when it has none, whichever way it lies.
fn axis_kind(opt: &Value) -> Kind {
    match text(opt, "type") {
        Some("category") => Kind::Category,
        Some("time") => Kind::Time,
        Some("log") => Kind::Log,
        Some("value") => Kind::Value,
        _ if at(opt, "data").is_some_and(|d| !d.is_null()) => Kind::Category,
        _ => Kind::Value,
    }
}

/// Whether an axis is one of names, on a grid or in a parallel.
pub fn holds_names(axis: &Value) -> bool {
    axis_kind(axis) == Kind::Category
}

/// Whether the x (or the y) axis `series` is on is one of names. An x axis
/// no one wrote is, as [`layout`] has it.
pub fn names_along(option: &Value, series: &Value, x: bool) -> bool {
    let (axes, index) = if x {
        ("xAxis", "xAxisIndex")
    } else {
        ("yAxis", "yAxisIndex")
    };
    let axes = list(option, axes);
    match axes.get(num(series, index).unwrap_or(0.0) as usize) {
        Some(axis) => holds_names(axis),
        None => x && axes.is_empty(),
    }
}

fn axis_defs<'a>(option: &'a Value, x: bool, defaults: &'a Value) -> Vec<AxisDef<'a>> {
    let key = if x { "xAxis" } else { "yAxis" };
    let mut opts = list(option, key);
    if opts.is_empty() {
        opts.push(defaults);
    }
    opts.into_iter()
        .enumerate()
        .map(|(index, opt)| {
            let kind = axis_kind(opt);
            let written: Vec<String> = match opt.get("data") {
                Some(Value::Array(d)) => d
                    .iter()
                    .map(|c| match c {
                        Value::Object(o) => o
                            .get("value")
                            .map(|v| Cell::from_json(v).label())
                            .unwrap_or_default(),
                        v => Cell::from_json(v).label(),
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let open = written.is_empty();
            AxisDef {
                key: format!("{}{index}", if x { 'x' } else { 'y' }),
                x,
                index,
                opt,
                kind,
                categories: written,
                open,
            }
        })
        .collect()
}

fn axis_grid(opt: &Value) -> usize {
    num(opt, "gridIndex").unwrap_or(0.0) as usize
}

/// Lay out every grid and the series on them.
/// The window a dataZoom sets on `def` by `startValue`/`endValue`, in percent
/// of `full` and in the axis's values. ECharts' `AxisProxy.calculateDataWindow`.
fn value_window(ctx: &Ctx, def: &AxisDef, full: [f64; 2]) -> Option<([f64; 2], [f64; 2])> {
    let z = crate::zoom::zooms(ctx.option).into_iter().find(|z| {
        z.axes.contains(&def.key) && (z.start_value.is_some() || z.end_value.is_some())
    })?;
    let at = |v: &Option<Value>, pc: f64| -> f64 {
        let named = v.as_ref().and_then(|v| match v {
            Value::String(name) if def.kind == Kind::Category => def
                .categories
                .iter()
                .position(|c| c == name)
                .map(|i| i as f64),
            other => crate::data::Cell::from_json(other).num(),
        });
        named.unwrap_or(full[0] + (full[1] - full[0]) * pc / 100.0)
    };
    let (a, b) = (at(&z.start_value, z.start), at(&z.end_value, z.end));
    let w = [a.min(b).max(full[0]), a.max(b).min(full[1])];
    let span = full[1] - full[0];
    let pc = if span > 0.0 {
        [
            (w[0] - full[0]) / span * 100.0,
            (w[1] - full[0]) / span * 100.0,
        ]
    } else {
        [0.0, 100.0]
    };
    Some((pc, w))
}

pub fn layout(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect) {
    let series: Vec<SeriesRef> = ctx
        .series()
        .into_iter()
        .filter(|s| is_cartesian(s.kind))
        .collect();
    if series.is_empty() {
        return;
    }
    // ECharts draws nothing without both axes. Here one that is not written
    // at all is the usual one: categories along x, values along y.
    let (none, categories) = (json!({}), json!({"type": "category"}));
    let mut xs = axis_defs(ctx.option, true, &categories);
    let mut ys = axis_defs(ctx.option, false, &none);
    let mut grids = list(ctx.option, "grid");
    if grids.is_empty() {
        grids.push(&none);
    }
    for (g, grid_opt) in grids.iter().enumerate() {
        grid(
            ctx, scene, out, area, g, grid_opt, &series, &mut xs, &mut ys,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn grid<'a>(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    area: Rect,
    g: usize,
    grid_opt: &Value,
    all_series: &[SeriesRef<'a>],
    xs: &mut [AxisDef<'a>],
    ys: &mut [AxisDef<'a>],
) {
    let in_grid = |defs: &[AxisDef], i: usize| defs.get(i).is_some_and(|a| axis_grid(a.opt) == g);
    let mut laid: Vec<Laid> = Vec::new();
    for s in all_series {
        let xi = num(s.opt, "xAxisIndex").unwrap_or(0.0) as usize;
        let yi = num(s.opt, "yAxisIndex").unwrap_or(0.0) as usize;
        if !in_grid(xs, xi) || !in_grid(ys, yi) {
            continue;
        }
        let base_is_y = xs[xi].kind != Kind::Category && ys[yi].kind == Kind::Category;
        let shape = match s.kind {
            "boxplot" => Shape::Tuple { width: 6 },
            k if is_multi(k) => Shape::Tuple { width: 5 },
            _ => Shape::Cartesian { base_is_y },
        };
        let data = ctx.series_data(s, shape);
        let mut s = s.clone();
        if s.name.contains('\u{0}')
            && let Some(n) = ctx.reads.get(&s.index).and_then(|r| r.series_name.clone())
        {
            s.visible = !ctx.hidden.contains(&n);
            out.dataset_names.insert(s.index, n.clone());
            s.name = n;
        }
        let mut items = Vec::new();
        let mut names = Sparse::new();
        let mut raw = Vec::new();
        let mut styles = Sparse::new();
        let mut vals = Sparse::new();
        let multi = is_multi(s.kind);
        for (i, d) in data.iter().enumerate() {
            if multi {
                let base_def = if base_is_y { &mut ys[yi] } else { &mut xs[xi] };
                let Some(base) = base_def.cell(d.get(0)) else {
                    continue;
                };
                let v: Vec<f64> = d
                    .dims
                    .iter()
                    .skip(1)
                    .map(|c| c.num().unwrap_or(f64::NAN))
                    .collect();
                let lo = v
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .fold(f64::INFINITY, f64::min);
                let hi = v
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .fold(f64::NEG_INFINITY, f64::max);
                items.push(Item {
                    index: i,
                    base,
                    from: lo.is_finite().then_some(lo),
                    to: if hi.is_finite() { hi } else { f64::NAN },
                    extra: None,
                    range: None,
                });
                names.push(d.name.clone());
                raw.push(Raw::Json(Value::Array(
                    d.dims.iter().skip(1).map(cell_json).collect(),
                )));
                styles.push(d.item.clone());
                vals.push(Some(v));
                continue;
            }
            let x = xs[xi].cell(d.get(0));
            let y = ys[yi].cell(d.get(1));
            let (base, value) = if base_is_y { (y, x) } else { (x, y) };
            let Some(base) = base else { continue };
            let extra = d.get(2).num();
            let to = value.unwrap_or(f64::NAN);
            items.push(Item {
                index: i,
                base,
                from: None,
                to,
                extra,
                range: if s.kind == "bar" {
                    range_of(d.item.as_ref(), to)
                } else {
                    None
                },
            });
            names.push(d.name.clone());
            raw.push(match &d.dims[..] {
                [] | [_] => Raw::Json(Value::Null),
                [..] if d.dims.len() == 2 && s.kind != "scatter" => {
                    cell_raw(d.get(if base_is_y { 0 } else { 1 }))
                }
                [Cell::Num(a), Cell::Num(b)] if a.is_finite() && b.is_finite() => Raw::Pair(*a, *b),
                dims => Raw::Json(Value::Array(dims.iter().map(cell_json).collect())),
            });
            styles.push(d.item.clone());
            vals.push(None);
        }
        laid.push(Laid {
            s,
            x_axis: xi,
            y_axis: yi,
            base_is_y,
            items,
            names,
            raw,
            styles,
            vals,
        });
    }
    if laid.is_empty() {
        return;
    }

    // Zoom windows, from the full extent of each axis: what it would span
    // unzoomed, before its ends go out to a tick.
    let totals = stack_totals(&laid);
    let mut windows: HashMap<String, [f64; 2]> = HashMap::new();
    // Which ends of a window hold: one at 0% or 100% is the axis's own.
    let mut holds: HashMap<String, [bool; 2]> = HashMap::new();
    let mut fulls: HashMap<String, [f64; 2]> = HashMap::new();
    for def in xs.iter().chain(ys.iter()).filter(|a| axis_grid(a.opt) == g) {
        let full = if def.kind == Kind::Category {
            [
                0.0,
                (def.categories.len().max(max_count(&laid, def)) as f64 - 1.0).max(0.0),
            ]
        } else {
            let e = raw_extent(&laid, def, data_extent(&laid, def, true, &totals));
            let zero = def.kind == Kind::Value && !flag(def.opt, "scale").unwrap_or(false);
            match e {
                ([lo, hi], [false, _]) if zero && lo > 0.0 && hi > 0.0 => [0.0, hi],
                ([lo, hi], [_, false]) if zero && lo < 0.0 && hi < 0.0 => [lo, 0.0],
                (e, _) => e,
            }
        };
        fulls.insert(def.key.clone(), full);
        let ends = |pc: [f64; 2]| [pc[0] > 0.0, pc[1] < 100.0];
        let by_value = if ctx.zoom.contains_key(&def.key) {
            None
        } else {
            value_window(ctx, def, full)
        };
        if let Some((pc, w)) = by_value {
            out.resolved_zoom.insert(def.key.clone(), pc);
            if pc[0] > 0.0 || pc[1] < 100.0 {
                windows.insert(def.key.clone(), w);
                holds.insert(def.key.clone(), ends(pc));
            }
        } else if let Some(pc) = ctx
            .zoom
            .get(&def.key)
            .filter(|pc| pc[0] > 0.0 || pc[1] < 100.0)
        {
            let span = full[1] - full[0];
            let mut w = [
                full[0] + span * pc[0] / 100.0,
                full[0] + span * pc[1] / 100.0,
            ];
            if def.kind == Kind::Category {
                w = [w[0].round(), w[1].round().max(w[0].round())];
            }
            windows.insert(def.key.clone(), w);
            holds.insert(def.key.clone(), ends(*pc));
        }
    }
    let axis_of = |l: &Laid, base: bool| -> String {
        let x = if base { !l.base_is_y } else { l.base_is_y };
        if x {
            format!("x{}", l.x_axis)
        } else {
            format!("y{}", l.y_axis)
        }
    };
    // `empty` takes away where an item stands, not its value: the axis across
    // still has room for it.
    let has_room: HashMap<String, [f64; 2]> = xs
        .iter()
        .chain(ys.iter())
        .filter(|a| axis_grid(a.opt) == g && a.kind != Kind::Category)
        .filter(|a| {
            laid.iter().any(|l| {
                let base = axis_of(l, true);
                l.s.visible
                    && axis_of(l, false) == a.key
                    && windows.contains_key(&base)
                    && crate::zoom::filter_mode(ctx.option, &base) == FilterMode::Empty
            })
        })
        .map(|a| (a.key.clone(), data_extent(&laid, a, false, &totals)))
        .collect();
    for l in &mut laid {
        for base in [true, false] {
            let axis = axis_of(l, base);
            let Some(w) = windows.get(&axis) else {
                continue;
            };
            let (lo, hi) = if base {
                (w[0] - 1e-9, w[1] + 1e-9)
            } else {
                (w[0], w[1])
            };
            let inside = |v: f64| v >= lo && v <= hi;
            let mode = crate::zoom::filter_mode(ctx.option, &axis);
            if mode == FilterMode::None {
                continue;
            }
            // An item's values on this axis: its place along the base, or
            // all it writes for the other (a candle's four).
            let values = |k: usize, it: &Item| -> Vec<f64> {
                match l.vals.get(k) {
                    _ if base => vec![it.base],
                    Some(v) => v.clone(),
                    None => vec![it.to],
                }
            };
            if mode == FilterMode::Empty && !base {
                for it in &mut l.items {
                    if !inside(it.to) {
                        it.to = f64::NAN;
                        it.range = None;
                    }
                }
                continue;
            }
            let keep: Vec<bool> = l
                .items
                .iter()
                .enumerate()
                .map(|(k, it)| {
                    let v = values(k, it);
                    let out = |v: &f64| !v.is_nan() && !inside(*v);
                    match mode {
                        // One that reaches across the whole window stays.
                        FilterMode::Weak => {
                            !v.iter().any(out)
                                || v.iter().any(|v| inside(*v))
                                || v.iter().any(|v| *v < lo) && v.iter().any(|v| *v > hi)
                        }
                        _ => !v.iter().any(out),
                    }
                })
                .collect();
            retain_by(&mut l.items, &keep);
            l.names.retain_by(&keep);
            retain_by(&mut l.raw, &keep);
            l.styles.retain_by(&keep);
            l.vals.retain_by(&keep);
        }
    }

    // Tweens, then stacks.
    let mut stacks: HashMap<(String, String, u64), (f64, f64)> = HashMap::new();
    for l in &mut laid {
        let si = l.s.index;
        if is_multi(l.s.kind) || l.s.kind == "heatmap" {
            continue;
        }
        let stack = text(l.s.opt, "stack").map(str::to_owned);
        let base_key = axis_of(l, true);
        let moves = ctx.series_animates(l.s.opt, l.items.len());
        for it in &mut l.items {
            if moves && it.to.is_finite() {
                it.to = ctx.tween_value(si, it.index, 1, it.to);
            }
            if moves && let Some([lo, hi]) = it.range {
                it.range = Some([
                    ctx.tween_value(si, it.index, 2, lo),
                    ctx.tween_value(si, it.index, 3, hi),
                ]);
            }
            if moves && (l.s.kind == "scatter" || l.s.kind == "effectScatter") {
                it.base = ctx.tween_value(si, it.index, 0, it.base);
            }
            if let (Some(st), true) = (&stack, l.s.visible && it.to.is_finite()) {
                let e = stacks
                    .entry((st.clone(), base_key.clone(), it.base.to_bits()))
                    .or_insert((0.0, 0.0));
                let v = it.to;
                let below = if v >= 0.0 { e.0 } else { e.1 };
                if v >= 0.0 {
                    it.from = Some(e.0);
                    e.0 += v;
                    it.to = e.0;
                } else {
                    it.from = Some(e.1);
                    e.1 += v;
                    it.to = e.1;
                }
                it.range = it.range.map(|[lo, hi]| [below + lo, below + hi]);
            }
        }
    }

    // Scales.
    let mut scales: HashMap<String, (Scale, f64)> = HashMap::new();
    for def in xs.iter().chain(ys.iter()).filter(|a| axis_grid(a.opt) == g) {
        let scale = if def.kind == Kind::Category {
            let (offset, count) = match windows.get(&def.key) {
                Some(w) => (w[0], (w[1] - w[0]) as usize + 1),
                None => (0.0, def.categories.len().max(max_count(&laid, def))),
            };
            let boundary_gap = at(def.opt, "boundaryGap")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            (
                Scale::Category {
                    count,
                    boundary_gap,
                },
                offset,
            )
        } else {
            let shown = has_room
                .get(&def.key)
                .copied()
                .unwrap_or_else(|| data_extent(&laid, def, false, &HashMap::new()));
            let (mut data, mut fix) = raw_extent(&laid, def, shown);
            if let (Some(w), Some(held)) = (windows.get(&def.key), holds.get(&def.key)) {
                data = fulls[&def.key];
                for end in 0..2 {
                    if held[end] {
                        (data[end], fix[end]) = (w[end], true);
                    }
                }
            }
            let fixed = Fixed {
                min: fix[0].then_some(data[0]),
                max: fix[1].then_some(data[1]),
            };
            let include_zero = !flag(def.opt, "scale").unwrap_or(false) && def.kind == Kind::Value;
            let split = num(def.opt, "splitNumber").unwrap_or(if def.kind == Kind::Time {
                6.0
            } else {
                5.0
            }) as u32;
            let mut s = if def.kind == Kind::Log {
                let lg = |v: f64| exponent(v, log_base(def));
                let fixed = Fixed {
                    min: fixed.min.map(lg),
                    max: fixed.max.map(lg),
                };
                IntervalScale::log(data.map(lg), fixed, split)
            } else {
                let min_interval = num(def.opt, "minInterval");
                let renice =
                    |d: [f64; 2]| IntervalScale::nice(d, fixed, include_zero, split, min_interval);
                // A held axis keeps its extent and ticks while its data moves
                // inside it, so an axis over data that changes every frame
                // does not jump between nice extents. Ends the option or a
                // zoom window fixes are not held: they are where they are put.
                let held = fixed.min.is_none()
                    && fixed.max.is_none()
                    && flag(def.opt, "stable").unwrap_or_else(|| streams(ctx, &laid, def));
                let s = match ctx.held.get(&def.key) {
                    Some(last)
                        if held
                            && last.include_zero == include_zero
                            && last.split == split
                            && last.min_interval == min_interval =>
                    {
                        // Values a morph has moved part way are not where
                        // the data is going: only the last frame may shrink.
                        let settled = ctx.tween >= 1.0 || !morphs(ctx, &laid, def);
                        last.scale.hold(data, include_zero, settled, renice)
                    }
                    _ => renice(data),
                };
                if held {
                    ctx.record.borrow_mut().held.insert(
                        def.key.clone(),
                        Held {
                            scale: s.clone(),
                            include_zero,
                            split,
                            min_interval,
                        },
                    );
                }
                s
            };
            let e = ctx.tween_extent(&def.key, s.extent);
            if e != s.extent {
                let ends = Fixed {
                    min: Some(e[0]),
                    max: Some(e[1]),
                };
                s = if def.kind == Kind::Log {
                    IntervalScale::log(e, ends, split)
                } else {
                    IntervalScale::nice(e, ends, false, split, None)
                };
            }
            (Scale::Value(s), 0.0)
        };
        scales.insert(def.key.clone(), scale);
    }

    // The grid's rectangle.
    let (top, bottom) = crate::component::margins(ctx, 65.0, 80.0);
    // Lines of the axes' own text over and under the plot, each as much
    // taller as the theme's text is: the labels of an axis there and a name
    // beyond them, and a vertical axis's name over the plot.
    let more = f64::from((ctx.theme.font_size - 12.0).max(0.0));
    let middle = |a: &AxisDef| matches!(text(a.opt, "nameLocation"), Some("middle" | "center"));
    let named = |a: &AxisDef| {
        flag(a.opt, "show").unwrap_or(true) && text(a.opt, "name").is_some_and(|n| !n.is_empty())
    };
    let (mut lines_over, mut lines_under) = (0.0f64, 1.0f64);
    for a in xs.iter().filter(|a| axis_grid(a.opt) == g) {
        let lines = 1.0 + f64::from(u8::from(named(a) && middle(a)));
        if !matches!(position(a), Side::Top) {
            lines_under = lines_under.max(lines);
        } else if flag(a.opt, "show").unwrap_or(true) {
            lines_over = lines_over.max(lines);
        }
    }
    let over = |a: &AxisDef| {
        let start = text(a.opt, "nameLocation") == Some("start");
        !middle(a) && start == flag(a.opt, "inverse").unwrap_or(false)
    };
    if ys
        .iter()
        .any(|a| axis_grid(a.opt) == g && named(a) && over(a))
    {
        lines_over = lines_over.max(1.0);
    }
    let grid_defaults = json!({
        "left": "15%", "top": top + more * lines_over,
        "right": "10%", "bottom": bottom + more * lines_under,
    });
    let gopt = crate::layout::merged(&grid_defaults, grid_opt);
    // Each axis laid along a rectangle's sides.
    let infos_at = |rect: Rect| -> HashMap<String, AxisInfo> {
        xs.iter()
            .chain(ys.iter())
            .filter(|a| axis_grid(a.opt) == g)
            .map(|def| {
                let (scale, offset) = scales[&def.key].clone();
                let inverse = flag(def.opt, "inverse").unwrap_or(false);
                let (mut start, mut end) = if def.x {
                    (rect.x, rect.right())
                } else {
                    (rect.bottom(), rect.y)
                };
                if inverse {
                    std::mem::swap(&mut start, &mut end);
                }
                let precision = match &scale {
                    Scale::Value(s) => s.precision,
                    _ => 0,
                };
                let info = AxisInfo {
                    key: def.key.clone(),
                    horizontal: def.x,
                    scale,
                    offset,
                    start,
                    end,
                    categories: def.categories.clone(),
                    time: def.kind == Kind::Time,
                    log: (def.kind == Kind::Log).then(|| log_base(def)),
                    full: fulls[&def.key],
                    shadow: Vec::new(),
                    precision: if def.kind == Kind::Time { 0 } else { precision },
                    labels: Vec::new(),
                };
                (def.key.clone(), info)
            })
            .collect()
    };

    let mut rect = place(&gopt, area, (area.w, area.h));
    let on_grid = || {
        xs.iter()
            .chain(ys.iter())
            .filter(move |a| axis_grid(a.opt) == g)
    };
    // How each axis shows its labels on the grid it ends with.
    let mut plans: HashMap<String, Plan> = HashMap::new();
    // The labels of a grid that was found to hold them all as it was.
    let mut held: HashMap<String, Vec<Text>> = HashMap::new();
    if rect.w >= 1.0 && rect.h >= 1.0 {
        // The grid shrinks so that all the text its axes draw stays inside:
        // with `containLabel` every label inside the margins, and else, as
        // ECharts 6's `outerBoundsMode: 'auto'`, every label and name inside
        // the chart. Beside an axis that is the room its labels take, and
        // along it the half of an end label centred on the grid's first or
        // last tick. A label sits at a fixed share of the grid's width or
        // height (a category's band, the side its axis is on, or the other
        // axis's zero it crosses at) and reaches a fixed distance either
        // side of that, so the widest grid that holds every label is solved
        // for directly, one direction at a time.
        //
        // Only which labels are drawn, and whether they are turned, depends
        // on the grid's size: an automatic interval keeps fewer labels on a
        // shorter axis. Each pass plans the labels on the grid the last one
        // found, holding on to the longest interval and an upright plan
        // once seen, so the plans only move one way and the passes end; the
        // grid drawn is the one solved for the labels it draws.
        let outer = rect;
        let contain = flag(grid_opt, "containLabel").unwrap_or(false);
        let mut infos = infos_at(rect);
        for def in on_grid() {
            plans.insert(def.key.clone(), plan(ctx, def, &infos[&def.key], Plan::ANY));
        }
        for pass in 0..64 {
            let (mut across, mut down) = (Vec::new(), Vec::new());
            for def in on_grid() {
                let info = &infos[&def.key];
                let others: &[AxisDef] = if def.x { ys } else { xs };
                let zero = on_zero(def, others, &infos, g);
                let inside = flag(def.opt, "axisLabel.inside").unwrap_or(false);
                let far = matches!(position(def), Side::Right | Side::Bottom);
                let cross = zero.unwrap_or_else(|| edge(def, rect));
                // The axis line, and its labels with it, is moved onto
                // the pixel grid by up to half a pixel, and which way
                // changes as the grid does: each label is held in
                // wherever that puts it, so the grid found holds it too.
                let snap = crisp(cross, line_width(def)) - cross;
                let (along, beside) = if def.x {
                    (&mut across, &mut down)
                } else {
                    (&mut down, &mut across)
                };
                let (a_start, a_len, s_start, s_len) = if def.x {
                    (rect.x, rect.w, rect.y, rect.h)
                } else {
                    (rect.y, rect.h, rect.x, rect.w)
                };
                // An axis on its side of the grid stays there as the grid
                // moves, its offset out from it; one on the other's zero
                // stays at that value's share of the grid.
                let share = match zero {
                    Some(z) => (z - s_start) / s_len,
                    None if far => 1.0,
                    None => 0.0,
                };
                let labels = axis_labels(ctx, def, info, rect, zero, plans[&def.key]);
                let name = if contain {
                    None
                } else {
                    axis_name(ctx, def, info, rect, zero, &labels)
                };
                // Where along the axis each is tied to it: a label at its
                // tick, a name at the end or the middle it stands by.
                let texts = labels
                    .iter()
                    .map(|t| (t, if def.x { t.at.x } else { t.at.y }, inside))
                    .chain(name.as_ref().map(|(t, by)| (t, *by, false)));
                for (label, a_at, inside) in texts {
                    let b = label_box(ctx, label);
                    let (a_lo, a_hi, s_lo, s_hi) = if def.x {
                        (b.x, b.right(), b.y, b.bottom())
                    } else {
                        (b.y, b.bottom(), b.x, b.right())
                    };
                    along.push(Reach::at(
                        (a_at - a_start) / a_len,
                        a_start,
                        a_len,
                        a_lo,
                        a_hi,
                    ));
                    let mut reach = Reach::at(share, s_start, s_len, s_lo, s_hi);
                    reach.before = reach.before.map(|by| by + snap + 0.5);
                    reach.after = reach.after.map(|by| by - snap + 0.5);
                    // A label drawn inside the grid from its edge hangs
                    // into it: shrinking the grid cannot pull it back
                    // across the far margin, so only its outer edge is
                    // held. One on the other axis's zero moves with the
                    // grid on both sides, and is held on both.
                    if inside && zero.is_none() {
                        if far {
                            reach.before = None;
                        } else {
                            reach.after = None;
                        }
                    }
                    beside.push(reach);
                }
                held.insert(def.key.clone(), labels);
            }
            let ((x, w), (y, h)) = if contain {
                (fit(&across, outer.x, outer.w), fit(&down, outer.y, outer.h))
            } else {
                (
                    hold(&across, (outer.x, outer.w), (area.x, area.w)),
                    hold(&down, (outer.y, outer.h), (area.y, area.h)),
                )
            };
            let found = Rect::new(x, y, w, h);
            if found == rect {
                break;
            }
            held.clear();
            rect = found;
            infos = infos_at(rect);
            let next: HashMap<String, Plan> = on_grid()
                .map(|def| {
                    let p = plan(ctx, def, &infos[&def.key], plans[&def.key]);
                    (def.key.clone(), p)
                })
                .collect();
            // The last pass keeps the plans it was solved for, so the
            // grid still holds every label it draws.
            if next == plans || pass == 63 {
                break;
            }
            plans = next;
        }
    }

    let mut infos = infos_at(rect);

    // Split lines and areas sit under everything.
    for def in xs.iter().chain(ys.iter()).filter(|a| axis_grid(a.opt) == g) {
        split_lines(ctx, scene, def, &infos[&def.key], rect);
    }

    // Axes, under the series.
    let mut zero_cross: HashMap<String, f64> = HashMap::new();
    for def in xs.iter().filter(|a| axis_grid(a.opt) == g) {
        if let Some(y) = on_zero(def, ys, &infos, g) {
            zero_cross.insert(def.key.clone(), y);
        }
    }
    for def in ys.iter().filter(|a| axis_grid(a.opt) == g) {
        if let Some(x) = on_zero(def, xs, &infos, g) {
            zero_cross.insert(def.key.clone(), x);
        }
    }
    let other_is_value = |def: &AxisDef| {
        let others: &[AxisDef] = if def.x { ys } else { xs };
        others
            .iter()
            .filter(|a| axis_grid(a.opt) == g)
            .all(|a| a.kind != Kind::Category)
    };
    for def in xs.iter().chain(ys.iter()).filter(|a| axis_grid(a.opt) == g) {
        let zero = zero_cross.get(&def.key).copied();
        let plan = plans
            .get(&def.key)
            .copied()
            .unwrap_or_else(|| plan(ctx, def, &infos[&def.key], Plan::ANY));
        let labels = held
            .remove(&def.key)
            .unwrap_or_else(|| axis_labels(ctx, def, &infos[&def.key], rect, zero, plan));
        let boxes = labels
            .iter()
            .map(|t| AxisLabel {
                text: t.text.clone(),
                bounds: label_box(ctx, t),
                turn: t.rotate,
                size: t.size,
            })
            .collect();
        draw_axis(
            ctx,
            scene,
            def,
            &infos[&def.key],
            rect,
            zero,
            other_is_value(def),
            labels,
        );
        if let Some(info) = infos.get_mut(&def.key) {
            info.labels = boxes;
        }
    }

    // Bars share each band of their base axis.
    let bar_slots = bar_layout(&laid, &infos, &axis_of);
    let box_slots = box_layout(&laid, &infos, &axis_of);

    let mut order: Vec<usize> = (0..laid.len()).collect();
    order.sort_by_key(|&i| {
        let z = num(laid[i].s.opt, "z").unwrap_or(match laid[i].s.kind {
            "line" => 3.0,
            _ => 2.0,
        });
        (z * 100.0) as i64
    });
    let mut tracks = Vec::new();
    // An area's foot is smoothed as much as the series before it in the stack,
    // on whichever side of zero that is, and along the area's own
    // `smoothMonotone`: ECharts' `stackedOnSeries` and `stackedOnSmooth`.
    let foot = |li: usize| {
        let stack = text(laid[li].s.opt, "stack")?;
        let axes = |l: &Laid| (axis_of(l, true), axis_of(l, false));
        let on = axes(&laid[li]);
        let below = laid[..li]
            .iter()
            .rev()
            .find(|b| b.s.visible && text(b.s.opt, "stack") == Some(stack) && axes(b) == on)?;
        (below.s.kind == "line").then(|| Smoothing {
            monotone: Smoothing::of(laid[li].s.opt).monotone,
            ..Smoothing::of(below.s.opt)
        })
    };
    for &li in &order {
        let l = &laid[li];
        if !l.s.visible {
            continue;
        }
        let first = scene.len();
        let grow = ctx.grow(l.s.opt, l.items.len());
        let base_key = axis_of(l, true);
        let value_key = axis_of(l, false);
        // The axes found once per series, not once per point.
        let (base_info, value_info) = (&infos[&base_key], &infos[&value_key]);
        let point = |base: f64, v: f64| {
            let (bx, vy) = (base_info.px_of(base), value_info.px_of(v));
            if l.base_is_y {
                Point::new(vy, bx)
            } else {
                Point::new(bx, vy)
            }
        };
        let value_base = {
            let info = &infos[&value_key];
            match &info.scale {
                Scale::Value(s) => match info.log {
                    // A bar on a log axis starts at 1, ECharts'
                    // `getDefaultStartValue`; an area at the axis's end.
                    Some(b) if l.s.kind == "bar" => b.powf(0f64.clamp(s.extent[0], s.extent[1])),
                    Some(b) => b.powf(s.extent[0]),
                    None => 0f64.clamp(s.extent[0], s.extent[1]),
                },
                _ => 0.0,
            }
        };
        // Where an item stands: on what is under it in its stack, else on the
        // axis, as does the first of a stack on a log axis, which has no 0.
        let on_log = value_info.log.is_some();
        let foot_of = |it: &Item| {
            it.from
                .filter(|from| !on_log || *from > 0.0)
                .unwrap_or(value_base)
        };
        let mut track = Track {
            series: l.s.index,
            name: l.s.display_name().to_owned(),
            color: l.s.color,
            kind: l.s.kind.to_owned(),
            // At most one per item: grown by doubling, a million points
            // held up to twice the room for a moment.
            items: Vec::with_capacity(l.items.len()),
            gaps: l
                .items
                .iter()
                .zip(&l.raw)
                .filter(|(it, raw)| !it.to.is_finite() && raw.is_missing())
                .map(|(it, _)| (it.base, it.index))
                .collect(),
        };
        match l.s.kind {
            "bar" => draw_bars(
                ctx,
                scene,
                out,
                l,
                &bar_slots,
                &infos[&base_key],
                rect,
                grow,
                &foot_of,
                &point,
                &mut track,
            ),
            "line" => draw_line(
                ctx,
                scene,
                out,
                l,
                foot(li).unwrap_or_default(),
                &infos[&base_key],
                rect,
                reveal_rect(rect, l.base_is_y, grow),
                &foot_of,
                &point,
                &mut track,
            ),
            "candlestick" | "k" => {
                let width = candle_width(l, &infos[&base_key]);
                draw_multi(
                    ctx,
                    scene,
                    out,
                    l,
                    &infos[&base_key],
                    rect,
                    width,
                    0.0,
                    grow,
                    &point,
                    &mut track,
                );
            }
            "boxplot" => {
                let (width, offset) = box_slots.get(&l.s.index).copied().unwrap_or((10.0, 0.0));
                draw_multi(
                    ctx,
                    scene,
                    out,
                    l,
                    &infos[&base_key],
                    rect,
                    width,
                    offset,
                    grow,
                    &point,
                    &mut track,
                );
            }
            "heatmap" => {
                let axes = [
                    &infos[&format!("x{}", l.x_axis)],
                    &infos[&format!("y{}", l.y_axis)],
                ];
                draw_heatmap(ctx, scene, out, l, rect, axes, &point, &mut track);
            }
            _ => draw_scatter(
                ctx,
                scene,
                out,
                l,
                &infos[&base_key],
                rect,
                grow,
                &point,
                &mut track,
            ),
        }
        scene.fade_from(first, ctx.entrance_opacity(l.s.opt, l.items.len()));
        scene.fade_from(first, ctx.blur_series(&l.s));
        track.items.shrink_to_fit();
        tracks.push(track);
    }

    let mut axes: Vec<AxisInfo> = infos.into_values().collect();
    axes.sort_by(|a, b| a.key.cmp(&b.key));
    for a in &mut axes {
        a.shadow = shadow_of(&laid, a, &fulls);
    }
    let base = laid
        .iter()
        .find(|l| l.s.visible)
        .or(laid.first())
        .and_then(|l| {
            let key = axis_of(l, true);
            axes.iter().find(|a| a.key == key).cloned()
        });
    out.grids.push(GridInfo {
        rect,
        base,
        axes,
        tracks,
    });
}

fn cell_raw(c: &Cell) -> Raw {
    match c {
        Cell::Num(n) if n.is_finite() => Raw::Num(*n),
        c => Raw::Json(cell_json(c)),
    }
}

fn retain_by<T>(v: &mut Vec<T>, keep: &[bool]) {
    let mut i = 0;
    v.retain(|_| {
        i += 1;
        keep[i - 1]
    });
}

fn max_count(laid: &[Laid], def: &AxisDef) -> usize {
    laid.iter()
        .filter(|l| {
            if def.x {
                l.x_axis == def.index && !l.base_is_y
            } else {
                l.y_axis == def.index && l.base_is_y
            }
        })
        .flat_map(|l| l.items.iter().map(|i| i.base as usize + 1))
        .max()
        .unwrap_or(0)
}

/// Whether a series on the axis streams its values as columns from a store
/// (a `ChartData`), whose axes are held unless the axis says `stable: false`.
/// Columns of numbers a series writes inline do not: their axes fit each change.
fn streams(ctx: &Ctx, laid: &[Laid], def: &AxisDef) -> bool {
    laid.iter().any(|l| {
        (if def.x { l.x_axis } else { l.y_axis }) == def.index
            && ctx.columns.get(&l.s.index).is_some_and(|c| c.streams)
    })
}

/// Whether a series on the axis tweens its values: a stream that says
/// `animation: false` is where it is each frame, though the chart's tween
/// starts again with every change.
fn morphs(ctx: &Ctx, laid: &[Laid], def: &AxisDef) -> bool {
    laid.iter().any(|l| {
        (if def.x { l.x_axis } else { l.y_axis }) == def.index
            && ctx.series_animates(l.s.opt, l.items.len())
    })
}

/// The totals each stack reaches, by its items' places in `laid`, for an
/// extent wanted before the stacks are laid.
fn stack_totals(laid: &[Laid]) -> HashMap<(usize, usize), f64> {
    let mut sums: HashMap<(&str, bool, usize, u64, bool), f64> = HashMap::new();
    let mut out = HashMap::new();
    for (li, l) in laid.iter().enumerate() {
        let Some(stack) = text(l.s.opt, "stack") else {
            continue;
        };
        if !l.s.visible || is_multi(l.s.kind) || l.s.kind == "heatmap" {
            continue;
        }
        let axis = if l.base_is_y { l.y_axis } else { l.x_axis };
        for (k, it) in l.items.iter().enumerate() {
            if it.to.is_finite() {
                let sum = sums
                    .entry((stack, l.base_is_y, axis, it.base.to_bits(), it.to >= 0.0))
                    .or_default();
                *sum += it.to;
                out.insert((li, k), *sum);
            }
        }
    }
    out
}

fn log_base(def: &AxisDef) -> f64 {
    num(def.opt, "logBase")
        .filter(|b| *b > 0.0 && *b != 1.0)
        .unwrap_or(10.0)
}

/// `ScaleRawExtentInfo`: an axis's ends before they go out to a tick, from
/// its data's, and which of them the option fixes. `boundaryGap` is room
/// beyond the data, a share of what it spans.
fn raw_extent(laid: &[Laid], def: &AxisDef, data: [f64; 2]) -> ([f64; 2], [bool; 2]) {
    let mut span = data[1] - data[0];
    if span == 0.0 {
        span = data[0].abs();
    }
    let gap = |end: usize| {
        let gap = match at(def.opt, "boundaryGap") {
            Some(Value::Array(a)) => a.get(end),
            Some(Value::Bool(_)) => None,
            other => other,
        };
        gap.and_then(|g| parse_percent(g, 1.0)).unwrap_or(0.0) * span
    };
    let fixed = [
        bound(def.opt.get("min"), data[0]),
        bound(def.opt.get("max"), data[1]),
    ];
    let mut e = [
        fixed[0].unwrap_or_else(|| data[0] - gap(0)),
        fixed[1].unwrap_or_else(|| data[1] + gap(1)),
    ];
    let mut fix = fixed.map(|f| f.is_some());
    if def.kind == Kind::Log {
        for end in &mut e {
            if *end <= 0.0 {
                *end = data[0];
            }
        }
        // Bars start at 1, so the axis reaches it.
        let bars = laid.iter().any(|l| {
            let (axis, value) = if def.x {
                (l.x_axis, l.base_is_y)
            } else {
                (l.y_axis, !l.base_is_y)
            };
            l.s.kind == "bar" && l.s.visible && value && axis == def.index
        });
        if bars && e[0] > 1.0 && !fix[0] {
            (e[0], fix[0]) = (1.0, true);
        } else if bars && e[1] < 1.0 && !fix[1] {
            (e[1], fix[1]) = (1.0, true);
        }
    }
    (e, fix)
}

/// The least and the most of `def`'s values: of every series on it (`all`),
/// or only of the shown ones. `totals` are the
/// stacks' ([`stack_totals`]) when they are not laid yet.
fn data_extent(
    laid: &[Laid],
    def: &AxisDef,
    all: bool,
    totals: &HashMap<(usize, usize), f64>,
) -> [f64; 2] {
    let mut e = [f64::INFINITY, f64::NEG_INFINITY];
    for (li, l) in laid.iter().enumerate().filter(|(_, l)| all || l.s.visible) {
        let on = if def.x {
            l.x_axis == def.index
        } else {
            l.y_axis == def.index
        };
        if !on {
            continue;
        }
        let is_base = if def.x { !l.base_is_y } else { l.base_is_y };
        for (k, it) in l.items.iter().enumerate() {
            let vals = if is_base {
                [it.base, it.base, it.base, it.base]
            } else {
                let [lo, hi] = it.range.unwrap_or([it.to, it.to]);
                let to = totals.get(&(li, k)).copied().unwrap_or(it.to);
                [it.from.unwrap_or(it.to), to, lo, hi]
            };
            for v in vals {
                // A log axis has no place for nothing and what is under it:
                // the foot of a stack, say.
                if v.is_finite() && (is_base || def.kind != Kind::Log || v > 0.0) {
                    e[0] = e[0].min(v);
                    e[1] = e[1].max(v);
                }
            }
        }
    }
    match def.kind {
        _ if e[0] <= e[1] => e,
        Kind::Log => [1.0, 10.0],
        _ => [0.0, 1.0],
    }
}

/// A bar item's range, `{ value, low, high }`: either end left out is the
/// value itself; neither written, or no value, is no range.
fn range_of(item: Option<&Value>, value: f64) -> Option<[f64; 2]> {
    let item = item?;
    let end = |k| {
        item.get(k)
            .and_then(|v| Cell::from_json(v).num())
            .filter(|v| v.is_finite())
    };
    let (low, high) = (end("low"), end("high"));
    if !value.is_finite() || (low.is_none() && high.is_none()) {
        return None;
    }
    let (a, b) = (low.unwrap_or(value), high.unwrap_or(value));
    Some([a.min(b), a.max(b)])
}

fn bound(v: Option<&Value>, data: f64) -> Option<f64> {
    match v? {
        Value::String(s) if s == "dataMin" || s == "dataMax" => Some(data),
        Value::String(s) => parse_date(s).or_else(|| s.parse().ok()),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

fn position(def: &AxisDef) -> Side {
    match text(def.opt, "position") {
        Some("top") => Side::Top,
        Some("bottom") => Side::Bottom,
        Some("left") => Side::Left,
        Some("right") => Side::Right,
        _ => match (def.x, def.index) {
            (true, 0) => Side::Bottom,
            (true, _) => Side::Top,
            (false, 0) => Side::Left,
            (false, _) => Side::Right,
        },
    }
}

/// `axisLine.onZero`: an axis crosses the other at its zero when that is inside.
fn on_zero(
    def: &AxisDef,
    others: &[AxisDef],
    infos: &HashMap<String, AxisInfo>,
    g: usize,
) -> Option<f64> {
    if flag(def.opt, "axisLine.onZero") == Some(false)
        || text(def.opt, "position").is_some() && def.index > 0
    {
        return None;
    }
    let other = others
        .iter()
        .find(|a| axis_grid(a.opt) == g && a.kind == Kind::Value)?;
    if others.iter().filter(|a| axis_grid(a.opt) == g).count() > 1 && def.index > 0 {
        return None;
    }
    let info = &infos[&other.key];
    match &info.scale {
        Scale::Value(s) if s.extent[0] < 0.0 && s.extent[1] > 0.0 => Some(info.to_px(0.0)),
        _ => None,
    }
}

/// `makeLabelFormatter`: the text of an axis's label, from its plain text
/// and what a function is given for it: the category's name or the number,
/// and the label's place among the ticks.
fn formatted(
    ctx: &Ctx,
    def: &AxisDef,
    plain: String,
    value: impl FnOnce() -> Value,
    index: usize,
) -> String {
    const PATH: &str = "axisLabel.formatter";
    if let Some(f) = text(def.opt, PATH) {
        let fields = Fields {
            value: &plain,
            ..Default::default()
        };
        return template(f, &fields);
    }
    if !Formatters::is_function(def.opt, PATH) {
        return plain;
    }
    ctx.formatters
        .ask(def.opt, PATH, vec![value(), json!(index)])
        .unwrap_or(plain)
}

/// The label of the `i`th category in view.
fn category_label(ctx: &Ctx, def: &AxisDef, offset: f64, i: usize) -> String {
    let v = i as f64 + offset;
    let name = def
        .categories
        .get(v as usize)
        .cloned()
        .unwrap_or_else(|| js_number(v));
    formatted(ctx, def, name.clone(), || Value::String(name), i)
}

/// `(value, label)` of each label an axis shows, every `step`th on a category axis.
fn tick_labels(
    ctx: &Ctx,
    def: &AxisDef,
    scale: &Scale,
    offset: f64,
    step: usize,
) -> Vec<(f64, String)> {
    match scale {
        Scale::Category { count, .. } => (0..*count)
            .step_by(step.max(1))
            .map(|i| (i as f64 + offset, category_label(ctx, def, offset, i)))
            .collect(),
        Scale::Value(s) => s
            .ticks()
            .into_iter()
            .enumerate()
            .map(|(i, v)| {
                let (plain, value) = match def.kind {
                    Kind::Time => (time_label(v, s.interval), v),
                    Kind::Log => {
                        // An end the option fixed is written as it was, not as
                        // its logarithm comes back (5.999999999999999).
                        let v = log_base(def).powf(v);
                        let v = format!("{v:.12e}").parse().unwrap_or(v);
                        (add_commas(v), v)
                    }
                    // Rounded as the label is: no `0.30000000000000004`.
                    _ => (value_label(v, s.precision), round(v, s.precision.max(0))),
                };
                (v, formatted(ctx, def, plain, || js_value(value), i))
            })
            .collect(),
    }
}

/// A number as a function is given it: a whole one without a fraction, and
/// never a negative zero.
fn js_value(v: f64) -> Value {
    if v == 0.0 { json!(0.0) } else { json!(v) }
}

/// How an axis shows its labels: every `step`th, turned as `axisLabel.rotate`
/// asks or upright.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plan {
    step: usize,
    turned: bool,
}

impl Plan {
    /// No plan yet: every label, turned if asked.
    const ANY: Plan = Plan {
        step: 1,
        turned: true,
    };
}

/// The labels of an axis on the grid it has, with an interval no shorter
/// than `least`'s, and turned only if `least`'s are and the backend can turn
/// every one of them. An axis whose labels cannot all turn shows them all
/// upright, laid out, spaced and given room as upright labels, so the room
/// a grid makes is the room they are drawn in on every backend.
fn plan(ctx: &Ctx, def: &AxisDef, info: &AxisInfo, least: Plan) -> Plan {
    let size = ctx.font(at(def.opt, "axisLabel"), ctx.theme.font_size);
    let upright = || Plan {
        step: label_step(ctx, def, info, size, false).max(least.step),
        turned: false,
    };
    if num(def.opt, "axisLabel.rotate").unwrap_or(0.0) == 0.0 || !least.turned {
        return upright();
    }
    let step = label_step(ctx, def, info, size, true).max(least.step);
    let turns = tick_labels(ctx, def, &info.scale, info.offset, step)
        .iter()
        .all(|(_, label)| ctx.measure.turns(&line_feeds(label), size, false));
    if turns {
        Plan { step, turned: true }
    } else {
        upright()
    }
}

/// `axisTickLabelBuilder`'s automatic interval: every how many categories a
/// label fits, upright or turned.
fn label_step(ctx: &Ctx, def: &AxisDef, info: &AxisInfo, size: f32, turned: bool) -> usize {
    let Scale::Category { count, .. } = info.scale else {
        return 1;
    };
    if let Some(n) = num(def.opt, "axisLabel.interval") {
        return n as usize + 1;
    }
    let band = (info.end - info.start).abs() * info.scale.band();
    if band <= 0.0 || count == 0 {
        return 1;
    }
    let need = if def.x && !turned {
        // The labels as they read. A script writes a function's, so of
        // many categories only some 40 are asked for, as ECharts' own
        // interval measures (`calculateCategoryInterval`).
        let width = |label: &str| ctx.measure.width(label, size, false);
        let widest = if Formatters::is_function(def.opt, "axisLabel.formatter") {
            (0..count)
                .step_by((count / 40).max(1))
                .map(|i| width(&category_label(ctx, def, info.offset, i)))
                .fold(0.0, f64::max)
        } else {
            let names = def.categories.iter().enumerate();
            names
                .map(|(i, c)| width(&formatted(ctx, def, c.clone(), || Value::Null, i)))
                .fold(0.0, f64::max)
        };
        widest + 4.0
    } else {
        f64::from(size) * 1.3
    };
    ((need / band).ceil() as usize).max(1)
}

fn split_lines(ctx: &Ctx, scene: &mut Scene, def: &AxisDef, info: &AxisInfo, rect: Rect) {
    let show_default = def.kind != Kind::Category && def.kind != Kind::Time;
    if !flag(def.opt, "show").unwrap_or(true) {
        return;
    }
    let color =
        crate::option::color(def.opt, "splitLine.lineStyle.color").unwrap_or(ctx.theme.split_line);
    let width = num(def.opt, "splitLine.lineStyle.width").unwrap_or(1.0);
    let dashed = text(def.opt, "splitLine.lineStyle.type").is_some_and(|t| t != "solid");
    let positions: Vec<f64> = match &info.scale {
        Scale::Category {
            count,
            boundary_gap,
        } => {
            let n = if *boundary_gap { *count + 1 } else { *count };
            let band = (info.end - info.start) * info.scale.band();
            (0..n).map(|i| info.start + band * i as f64).collect()
        }
        Scale::Value(s) => s.ticks().into_iter().map(|v| info.to_px(v)).collect(),
    };
    if flag(def.opt, "splitArea.show").unwrap_or(false) {
        let colors = [ctx.theme.split_line.with_alpha(0.25), Color::TRANSPARENT];
        for (i, w) in positions.windows(2).enumerate() {
            let r = if def.x {
                Rect::new(w[0], rect.y, w[1] - w[0], rect.h)
            } else {
                Rect::new(rect.x, w[1], rect.w, w[0] - w[1])
            };
            scene.rect(r, Fill::Solid(colors[i % 2]));
        }
    }
    if !flag(def.opt, "splitLine.show").unwrap_or(show_default) {
        return;
    }
    let stroke = Stroke { color, width };
    for p in positions {
        let p = crisp(p, width);
        let (a, b) = if def.x {
            (Point::new(p, rect.y), Point::new(p, rect.bottom()))
        } else {
            (Point::new(rect.x, p), Point::new(rect.right(), p))
        };
        if dashed {
            scene.dashed(&[a, b], stroke, [5.0, 5.0])
        } else {
            scene.line(a, b, stroke)
        }
    }
}

/// A one-pixel line on a pixel's middle, so it is not smeared over two.
fn crisp(v: f64, width: f64) -> f64 {
    if (width.round() as i64) % 2 == 1 {
        v.floor() + 0.5
    } else {
        v.round()
    }
}

/// Where an axis's line runs across the grid when nothing crosses it: on
/// its side of the grid, moved out by its offset.
fn edge(def: &AxisDef, rect: Rect) -> f64 {
    let offset = num(def.opt, "offset").unwrap_or(0.0);
    match position(def) {
        Side::Bottom => rect.bottom() + offset,
        Side::Top => rect.y - offset,
        Side::Left => rect.x - offset,
        Side::Right => rect.right() + offset,
    }
}

fn line_width(def: &AxisDef) -> f64 {
    num(def.opt, "axisLine.lineStyle.width").unwrap_or(1.0)
}

/// The labels an axis draws, placed as `plan` says, beside the line where
/// it crosses the other axis. A label the scene would not draw (empty, or
/// wholly transparent) is left out, so it takes no room and is not listed.
fn axis_labels(
    ctx: &Ctx,
    def: &AxisDef,
    info: &AxisInfo,
    rect: Rect,
    zero: Option<f64>,
    plan: Plan,
) -> Vec<Text> {
    if !flag(def.opt, "show").unwrap_or(true) || !flag(def.opt, "axisLabel.show").unwrap_or(true) {
        return Vec::new();
    }
    let theme = ctx.theme;
    let side = position(def);
    let cross = zero.unwrap_or_else(|| edge(def, rect));
    let c = crisp(cross, line_width(def));
    let out_dir = match side {
        Side::Bottom | Side::Right => 1.0,
        Side::Top | Side::Left => -1.0,
    };
    let size = ctx.font(at(def.opt, "axisLabel"), theme.font_size);
    let margin = num(def.opt, "axisLabel.margin").unwrap_or(8.0);
    let label_color = crate::option::color(def.opt, "axisLabel.color").unwrap_or(theme.axis_label);
    let rotate = if plan.turned {
        num(def.opt, "axisLabel.rotate").unwrap_or(0.0).to_radians()
    } else {
        0.0
    };
    let step = plan.step;
    let label_inside = flag(def.opt, "axisLabel.inside").unwrap_or(false);
    let ldir = if label_inside { -out_dir } else { out_dir };
    tick_labels(ctx, def, &info.scale, info.offset, step)
        .into_iter()
        .map(|(v, label)| {
            let p = info.to_px(v);
            let (at_pt, align, baseline) = if def.x {
                let y = c + ldir * margin;
                let align = if rotate == 0.0 {
                    Align::Center
                } else if (rotate > 0.0) == (ldir > 0.0) {
                    Align::Right
                } else {
                    Align::Left
                };
                let baseline = if rotate != 0.0 {
                    Baseline::Middle
                } else if ldir > 0.0 {
                    Baseline::Top
                } else {
                    Baseline::Bottom
                };
                (Point::new(p, y), align, baseline)
            } else {
                let x = c + ldir * margin;
                (
                    Point::new(x, p),
                    if ldir < 0.0 {
                        Align::Right
                    } else {
                        Align::Left
                    },
                    Baseline::Middle,
                )
            };
            Text {
                at: at_pt,
                text: line_feeds(&label).into_owned(),
                size,
                color: label_color,
                align,
                baseline,
                bold: false,
                rotate: -rotate,
            }
        })
        .filter(Text::drawn)
        .collect()
}

/// How a label reaches past the margins of one direction of a grid: from
/// its base, at a fixed `share` of the grid's length, by `before` towards
/// the start and `after` towards the end. `None` holds that edge free.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    pub share: f64,
    pub before: Option<f64>,
    pub after: Option<f64>,
}

impl Reach {
    /// The reach of a box from `lo` to `hi` that moves with the base at
    /// `share` of a grid running `len` from `start`. A box set off from its
    /// base by a fixed distance (an axis's offset, a label's margin) reaches
    /// that much further on one side and less on the other.
    pub fn at(share: f64, start: f64, len: f64, lo: f64, hi: f64) -> Self {
        let base = start + share * len;
        Reach {
            share,
            before: Some(base - lo),
            after: Some(hi - base),
        }
    }
}

/// The longest grid within `len` from `start` that keeps every reach inside
/// it, as its start and length. A grid `w` long from `l` holds a reach when
/// `l + share * w - before >= start` and `l + share * w + after <= start +
/// len`; the widest `w` for which some `l` meets them all is solved for in
/// [`solve`]. Labels that cannot fit even on their own are left out, as no
/// grid would hold them, and if the rest still cannot leave a grid a pixel
/// long the grid keeps the whole length rather than collapse.
fn fit(reaches: &[Reach], start: f64, len: f64) -> (f64, f64) {
    let alone = |r: &Reach| r.before.unwrap_or(0.0) + r.after.unwrap_or(0.0) <= len;
    let kept: Vec<Reach> = reaches.iter().copied().filter(alone).collect();
    #[cfg(test)]
    let before = WORK.with(|w| w.get());
    let fitted = solve(&kept, start, len);
    #[cfg(test)]
    MOST.with(|m| m.set(m.get().max((WORK.with(|w| w.get()) - before, kept.len()))));
    fitted.unwrap_or((start, len))
}

/// The least part of its own length [`hold`] leaves a grid, ECharts'
/// `outerBoundsClampWidth` and `outerBoundsClampHeight`.
pub(crate) const CLAMP: f64 = 0.25;

/// The longest part of `grid` (its start and length) that keeps every reach
/// inside `chart`, and `grid` itself where all of them are already. Text
/// the chart has no room for leaves a quarter of the grid, off the sides it
/// reaches past, as `expandOrShrinkRect` does.
pub(crate) fn hold(reaches: &[Reach], grid: (f64, f64), chart: (f64, f64)) -> (f64, f64) {
    let (start, len) = grid;
    let before = start - chart.0;
    let after = chart.0 + chart.1 - (start + len);
    let mut past = (0f64, 0f64);
    let mut inner = Vec::with_capacity(reaches.len());
    for r in reaches {
        let r = Reach {
            share: r.share,
            before: r.before.map(|by| by - before),
            after: r.after.map(|by| by - after),
        };
        // How much shorter the grid is once this side is inside, were it
        // moved on that side only.
        let shorter = |by: Option<f64>, share: f64| {
            let over = by.map_or(0.0, |by| by - share * len);
            if over > 0.0 && 1.0 - share > 1e-4 {
                over / (1.0 - share)
            } else {
                over
            }
        };
        past.0 = past.0.max(shorter(r.before, r.share));
        past.1 = past.1.max(shorter(r.after, 1.0 - r.share));
        inner.push(r);
    }
    if past.0 <= 0.0 && past.1 <= 0.0 {
        return grid;
    }
    match solve(&inner, start, len) {
        Some((s, w)) if w >= CLAMP * len => (s, w),
        _ => {
            let w = CLAMP * len;
            (start + (len - w) * past.0 / (past.0 + past.1), w)
        }
    }
}

/// A bound on the grid as a line in its length `w`: how far it needs the
/// grid's start to sit from `start` (a floor) or how much of `len` it takes
/// up past the grid's start (a cap), `at + slope * w`.
#[derive(Clone, Copy, Debug)]
struct Line {
    slope: f64,
    at: f64,
}

impl Line {
    fn of(&self, w: f64) -> f64 {
        self.at + self.slope * w
    }
}

/// The lines that are highest for some length, by rising slope, and the
/// lengths where each hands over to the next. Every label of a dense axis
/// is a bound, so this keeps the solve near linear: comparing every floor
/// with every cap made one pass quadratic in the labels drawn.
fn envelope(mut lines: Vec<Line>) -> (Vec<Line>, Vec<f64>) {
    lines.sort_by(|a, b| {
        work(1);
        a.slope.total_cmp(&b.slope).then(a.at.total_cmp(&b.at))
    });
    let mut hull: Vec<Line> = Vec::with_capacity(lines.len());
    for l in lines {
        work(1);
        // Of lines as steep, only the highest is ever the top one.
        if hull.last().is_some_and(|h| h.slope == l.slope) {
            hull.pop();
        }
        // A middle line that the two beside it overtake before it ever
        // leads is never the highest.
        while hull.len() >= 2 {
            work(1);
            let (a, b) = (hull[hull.len() - 2], hull[hull.len() - 1]);
            if (a.at - l.at) * (b.slope - a.slope) <= (a.at - b.at) * (l.slope - a.slope) {
                hull.pop();
            } else {
                break;
            }
        }
        hull.push(l);
    }
    let cuts = hull
        .windows(2)
        .map(|p| (p[0].at - p[1].at) / (p[1].slope - p[0].slope))
        .collect();
    (hull, cuts)
}

/// Walks an envelope's lines along rising lengths.
struct Walk<'a> {
    hull: &'a [Line],
    cuts: &'a [f64],
    k: usize,
}

impl Walk<'_> {
    fn at(&mut self, w: f64) -> Line {
        while self.k < self.cuts.len() && self.cuts[self.k] < w {
            work(1);
            self.k += 1;
        }
        self.hull[self.k]
    }
}

fn solve(reaches: &[Reach], start: f64, len: f64) -> Option<(f64, f64)> {
    // The grid's own ends: it starts no earlier than `start` and ends no
    // later than `start + len`. A grid `w` long, from `start + s`, needs
    // `s >= before - share * w` for every floor and `s <= len - after -
    // share * w` for every cap, so it fits when the highest floor line
    // plus the highest cap line stays within `len`. That sum only bends
    // upwards as `w` grows, so the lengths that fit are one run, and the
    // widest is where it last stays within `len`.
    let mut lows: Vec<(f64, f64)> = vec![(0.0, 0.0)];
    let mut highs: Vec<(f64, f64)> = vec![(1.0, 0.0)];
    for r in reaches {
        if let Some(before) = r.before {
            lows.push((r.share, before));
        }
        if let Some(after) = r.after {
            highs.push((r.share, after));
        }
    }
    let line = |sign: f64| {
        move |&(share, by): &(f64, f64)| Line {
            slope: sign * share,
            at: by,
        }
    };
    let (low, low_cuts) = envelope(lows.iter().map(line(-1.0)).collect());
    let (high, high_cuts) = envelope(highs.iter().map(line(1.0)).collect());
    // Between these lengths the same two lines lead, so the sum is
    // straight and need only be read at them.
    let mut at: Vec<f64> = low_cuts
        .iter()
        .chain(&high_cuts)
        .copied()
        .filter(|&w| w > 0.0 && w < len)
        .collect();
    at.push(0.0);
    at.push(len);
    at.sort_by(|a, b| {
        work(1);
        a.total_cmp(b)
    });
    at.dedup();
    let mut lw = Walk {
        hull: &low,
        cuts: &low_cuts,
        k: 0,
    };
    let mut hw = Walk {
        hull: &high,
        cuts: &high_cuts,
        k: 0,
    };
    let mut last = None;
    for (i, &w) in at.iter().enumerate() {
        work(1);
        if lw.at(w).of(w) + hw.at(w).of(w) <= len {
            last = Some(i);
        }
    }
    let i = last?;
    let most = match at.get(i + 1) {
        None => len,
        Some(&next) => {
            // The sum crosses `len` on the straight run after the last
            // length that fits: solve the two lines leading there.
            let mid = at[i] + (next - at[i]) / 2.0;
            let (lw, hw) = (
                Walk {
                    hull: &low,
                    cuts: &low_cuts,
                    k: 0,
                }
                .at(mid),
                Walk {
                    hull: &high,
                    cuts: &high_cuts,
                    k: 0,
                }
                .at(mid),
            );
            let d = lw.slope + hw.slope;
            if d > 1e-12 {
                ((len - lw.at - hw.at) / d).clamp(at[i], next)
            } else {
                at[i]
            }
        }
    };
    if most < 1.0 {
        return None;
    }
    let from = lows
        .iter()
        .map(|&(share, by)| start + by - share * most)
        .fold(start, f64::max);
    Some((from, most))
}

#[cfg(test)]
thread_local! {
    /// The steps each solve took, for tests that bound them.
    static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The most steps one fit took, with the labels it held.
    static MOST: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

#[inline]
fn work(_n: usize) {
    #[cfg(test)]
    WORK.with(|w| w.set(w.get() + _n));
}

/// The most steps any one fit on this thread took since the last call,
/// and how many labels that fit held.
#[cfg(test)]
pub(crate) fn take_most_work() -> (usize, usize) {
    MOST.with(|m| m.replace((0, 0)))
}

/// Steps taken by solves on this thread since the last call.
#[cfg(test)]
pub(crate) fn take_work() -> usize {
    WORK.with(|w| w.replace(0))
}

/// The box a label covers, a line as tall as its size, turned about its
/// anchor as it is drawn.
pub(crate) fn label_box(ctx: &Ctx, t: &Text) -> Rect {
    // Each line counts as tall as the backend sets its lines apart.
    let lines = lines(&t.text);
    let w = lines
        .iter()
        .map(|line| ctx.measure.width(line, t.size, t.bold))
        .fold(0.0, f64::max);
    let h = ctx.measure.line_height(t.size, t.bold) * lines.len() as f64;
    let x = match t.align {
        Align::Left => 0.0,
        Align::Center => -w / 2.0,
        Align::Right => -w,
    };
    let y = match t.baseline {
        Baseline::Top => 0.0,
        Baseline::Middle => -h / 2.0,
        Baseline::Bottom => -h,
    };
    if t.rotate == 0.0 {
        return Rect::new(t.at.x + x, t.at.y + y, w, h);
    }
    let (sin, cos) = t.rotate.sin_cos();
    let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
        .map(|(cx, cy)| (t.at.x + cx * cos - cy * sin, t.at.y + cx * sin + cy * cos));
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (cx, cy) in corners {
        x0 = x0.min(cx);
        y0 = y0.min(cy);
        x1 = x1.max(cx);
        y1 = y1.max(cy);
    }
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

#[allow(clippy::too_many_arguments)]
fn draw_axis(
    ctx: &Ctx,
    scene: &mut Scene,
    def: &AxisDef,
    info: &AxisInfo,
    rect: Rect,
    zero: Option<f64>,
    both_value: bool,
    labels: Vec<Text>,
) {
    if !flag(def.opt, "show").unwrap_or(true) {
        return;
    }
    let theme = ctx.theme;
    let side = position(def);
    let offset = num(def.opt, "offset").unwrap_or(0.0);
    let cross = zero.unwrap_or(match side {
        Side::Bottom => rect.bottom() + offset,
        Side::Top => rect.y - offset,
        Side::Left => rect.x - offset,
        Side::Right => rect.right() + offset,
    });
    let auto = def.kind == Kind::Category || both_value;
    let line_color =
        crate::option::color(def.opt, "axisLine.lineStyle.color").unwrap_or(theme.axis_line);
    let line_width = num(def.opt, "axisLine.lineStyle.width").unwrap_or(1.0);
    let c = crisp(cross, line_width);
    let along = |p: f64| {
        if def.x {
            Point::new(p, c)
        } else {
            Point::new(c, p)
        }
    };
    if flag(def.opt, "axisLine.show").unwrap_or(auto) {
        scene.line(
            along(info.start),
            along(info.end),
            Stroke {
                color: line_color,
                width: line_width,
            },
        );
    }
    // Ticks point away from the grid.
    let out_dir = match side {
        Side::Bottom | Side::Right => 1.0,
        Side::Top | Side::Left => -1.0,
    };
    let inside = flag(def.opt, "axisTick.inside").unwrap_or(false);
    let dir = if inside { -out_dir } else { out_dir };
    let tick_len = num(def.opt, "axisTick.length").unwrap_or(5.0);
    if flag(def.opt, "axisTick.show").unwrap_or(auto) {
        let tick_color =
            crate::option::color(def.opt, "axisTick.lineStyle.color").unwrap_or(line_color);
        let stroke = Stroke {
            color: tick_color,
            width: 1.0,
        };
        let ticks: Vec<f64> = match &info.scale {
            Scale::Category {
                count,
                boundary_gap,
            } => {
                let band = (info.end - info.start) * info.scale.band();
                let align = flag(def.opt, "axisTick.alignWithLabel").unwrap_or(false);
                if *boundary_gap && !align {
                    (0..=*count).map(|i| info.start + band * i as f64).collect()
                } else {
                    (0..*count)
                        .map(|i| info.to_px(i as f64 + info.offset))
                        .collect()
                }
            }
            Scale::Value(s) => s.ticks().into_iter().map(|v| info.to_px(v)).collect(),
        };
        for t in ticks {
            let t = crisp(t, 1.0);
            let (a, b) = if def.x {
                (Point::new(t, c), Point::new(t, c + dir * tick_len))
            } else {
                (Point::new(c, t), Point::new(c + dir * tick_len, t))
            };
            scene.line(a, b, stroke);
        }
    }
    let name = axis_name(ctx, def, info, rect, zero, &labels);
    for label in labels {
        scene.text(label);
    }
    if let Some((name, _)) = name {
        scene.text(name);
    }
}

/// An axis's name as it is drawn beyond its `labels`, with where along the
/// axis it stands by: one of the ends, or the middle.
fn axis_name(
    ctx: &Ctx,
    def: &AxisDef,
    info: &AxisInfo,
    rect: Rect,
    zero: Option<f64>,
    labels: &[Text],
) -> Option<(Text, f64)> {
    if !flag(def.opt, "show").unwrap_or(true) {
        return None;
    }
    let name = text(def.opt, "name").filter(|n| !n.is_empty())?;
    let theme = ctx.theme;
    let c = crisp(zero.unwrap_or_else(|| edge(def, rect)), line_width(def));
    let out_dir = match position(def) {
        Side::Bottom | Side::Right => 1.0,
        Side::Top | Side::Left => -1.0,
    };
    let size = f64::from(ctx.font(at(def.opt, "axisLabel"), theme.font_size));
    let margin = num(def.opt, "axisLabel.margin").unwrap_or(8.0);
    let extent = labels
        .iter()
        .map(|label| {
            let w = ctx.measure.width(&label.text, label.size, false);
            if def.x {
                size + w * label.rotate.sin().abs()
            } else {
                w
            }
        })
        .fold(0.0, f64::max);
    let gap = num(def.opt, "nameGap").unwrap_or(15.0);
    let loc = text(def.opt, "nameLocation").unwrap_or("end");
    let (first, last) = (info.start, info.end);
    let t = match loc {
        "start" => first,
        "middle" | "center" => (first + last) / 2.0,
        _ => last,
    };
    let dir_along = if last >= first { 1.0 } else { -1.0 };
    let mut txt = Text {
        at: Point::new(0.0, 0.0),
        text: name.to_owned(),
        size: ctx.font(at(def.opt, "nameTextStyle"), theme.font_size),
        color: crate::option::color(def.opt, "nameTextStyle.color").unwrap_or(theme.text_secondary),
        align: Align::Center,
        baseline: Baseline::Middle,
        bold: false,
        rotate: 0.0,
    };
    match (def.x, loc) {
        (true, "middle" | "center") => {
            txt.at = Point::new(t, c + out_dir * (gap + extent.max(size) + margin));
            txt.baseline = if out_dir > 0.0 {
                Baseline::Top
            } else {
                Baseline::Bottom
            };
        }
        (true, "start") => {
            txt.at = Point::new(t - dir_along * gap, c);
            txt.align = Align::Right;
        }
        (true, _) => {
            txt.at = Point::new(t + dir_along * gap, c);
            txt.align = Align::Left;
        }
        (false, "middle" | "center") => {
            txt.at = Point::new(c + out_dir * (gap + extent + margin), t);
            txt.rotate = std::f64::consts::FRAC_PI_2.copysign(out_dir);
        }
        (false, "start") => {
            txt.at = Point::new(c, t - dir_along * gap);
            txt.baseline = Baseline::Top;
        }
        (false, _) => {
            txt.at = Point::new(c, t + dir_along * gap);
            txt.baseline = Baseline::Bottom;
        }
    }
    Some((txt, t))
}

/// `calcBarWidthAndOffset`: per bar series, its width and its offset from the band's centre.
fn bar_layout(
    laid: &[Laid],
    infos: &HashMap<String, AxisInfo>,
    axis_of: &dyn Fn(&Laid, bool) -> String,
) -> HashMap<usize, (f64, f64)> {
    let mut out = HashMap::new();
    let mut by_axis: Vec<(String, Vec<&Laid>)> = Vec::new();
    for l in laid.iter().filter(|l| l.s.kind == "bar" && l.s.visible) {
        let key = axis_of(l, true);
        match by_axis.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(l),
            None => by_axis.push((key, vec![l])),
        }
    }
    for (key, bars) in by_axis {
        let info = &infos[&key];
        let length = (info.end - info.start).abs();
        let band = match info.scale {
            Scale::Category { .. } => length * info.scale.band(),
            Scale::Value(_) => {
                let n = bars.iter().map(|l| l.items.len()).max().unwrap_or(1).max(1);
                length / n as f64
            }
        };
        struct Column {
            stack: String,
            width: f64,
            max: Option<f64>,
            min: Option<f64>,
        }
        let mut columns: Vec<Column> = Vec::new();
        let mut gap_opt: Value = json!("10%");
        let mut cat_gap_opt: Option<Value> = None;
        let mut remained = band;
        for (i, l) in bars.iter().enumerate() {
            let stack =
                text(l.s.opt, "stack").map_or_else(|| format!("__ec_stack_{i}"), str::to_owned);
            let width = l.s.opt.get("barWidth").and_then(|v| parse_percent(v, band));
            let col = match columns.iter_mut().position(|c| c.stack == stack) {
                Some(p) => p,
                None => {
                    columns.push(Column {
                        stack: stack.clone(),
                        width: 0.0,
                        max: None,
                        min: None,
                    });
                    columns.len() - 1
                }
            };
            let c = &mut columns[col];
            if let Some(w) = width
                && c.width == 0.0
            {
                c.width = w;
                remained -= w.min(remained);
            }
            if let Some(m) =
                l.s.opt
                    .get("barMaxWidth")
                    .and_then(|v| parse_percent(v, band))
            {
                c.max = Some(m);
            }
            if let Some(m) =
                l.s.opt
                    .get("barMinWidth")
                    .and_then(|v| parse_percent(v, band))
            {
                c.min = Some(m);
            }
            if let Some(g) = l.s.opt.get("barGap") {
                gap_opt = g.clone();
            }
            if let Some(g) = l.s.opt.get("barCategoryGap") {
                cat_gap_opt = Some(g.clone());
            }
        }
        let n = columns.len() as f64;
        let cat_gap =
            cat_gap_opt.unwrap_or_else(|| json!(format!("{}%", (35.0 - n * 4.0).max(15.0))));
        let cat_gap = parse_percent(&cat_gap, band).unwrap_or(0.0);
        let gap = parse_percent(&gap_opt, 1.0).unwrap_or(0.0);
        let mut auto_count = columns.iter().filter(|c| c.width == 0.0).count() as f64;
        let auto = |remained: f64, count: f64| {
            ((remained - cat_gap) / (count + (count - 1.0) * gap)).max(0.0)
        };
        let mut auto_width = auto(remained, auto_count);
        for c in &mut columns {
            if c.width == 0.0 {
                let mut w = auto_width;
                if let Some(m) = c.max.filter(|m| *m < w) {
                    w = m.min(remained);
                }
                if let Some(m) = c.min.filter(|m| *m > w) {
                    w = m;
                }
                if w != auto_width {
                    c.width = w;
                    remained -= w + gap * w;
                    auto_count -= 1.0;
                }
            } else {
                let mut w = c.width;
                if let Some(m) = c.max {
                    w = w.min(m);
                }
                if let Some(m) = c.min {
                    w = w.max(m);
                }
                c.width = w;
                remained -= w + gap * w;
                auto_count -= 1.0;
            }
        }
        auto_width = auto(remained, auto_count);
        let mut sum = 0.0;
        let mut last = 0.0;
        for c in &mut columns {
            if c.width == 0.0 {
                c.width = auto_width;
            }
            last = c.width;
            sum += c.width * (1.0 + gap);
        }
        sum -= last * gap;
        let mut offset = -sum / 2.0;
        let mut offsets: HashMap<String, (f64, f64)> = HashMap::new();
        for c in &columns {
            offsets.insert(c.stack.clone(), (c.width, offset));
            offset += c.width * (1.0 + gap);
        }
        for (i, l) in bars.iter().enumerate() {
            let stack =
                text(l.s.opt, "stack").map_or_else(|| format!("__ec_stack_{i}"), str::to_owned);
            out.insert(l.s.index, offsets[&stack]);
        }
    }
    out
}

/// How much of the grid the entrance has uncovered: lines are wiped in along their base axis.
fn reveal_rect(rect: Rect, base_is_y: bool, t: f64) -> Rect {
    if base_is_y {
        Rect::new(
            rect.x - 50.0,
            rect.y - 50.0,
            rect.w + 100.0,
            (rect.h + 100.0) * t,
        )
    } else {
        Rect::new(
            rect.x - 50.0,
            rect.y - 50.0,
            (rect.w + 100.0) * t,
            rect.h + 100.0,
        )
    }
}

fn style_color(style: Option<&Value>, path: &str) -> Option<Color> {
    style.and_then(|s| crate::option::color(s, path))
}

#[allow(clippy::too_many_arguments)]
fn draw_bars(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    l: &Laid,
    slots: &HashMap<usize, (f64, f64)>,
    base_info: &AxisInfo,
    rect: Rect,
    grow: f64,
    foot_of: &dyn Fn(&Item) -> f64,
    point: &dyn Fn(f64, f64) -> Point,
    track: &mut Track,
) {
    let series_name: std::sync::Arc<str> = l.s.display_name().into();
    let Some(&(width, offset)) = slots.get(&l.s.index) else {
        return;
    };
    let radii = radii_of(at(l.s.opt, "itemStyle.borderRadius"));
    let bg_radii = radii_of(at(l.s.opt, "backgroundStyle.borderRadius"));
    let min_height = num(l.s.opt, "barMinHeight").unwrap_or(0.0);
    let show_bg = flag(l.s.opt, "showBackground").unwrap_or(false);
    let bg = crate::option::color(l.s.opt, "backgroundStyle.color")
        .unwrap_or(Color::from_u8(180, 180, 180, 0.2));
    let opacity = num(l.s.opt, "itemStyle.opacity").unwrap_or(1.0) as f32;
    let label_on = flag(l.s.opt, "label.show").unwrap_or(false);
    let sign = if base_info.end >= base_info.start {
        1.0
    } else {
        -1.0
    };
    for (k, it) in l.items.iter().enumerate() {
        let center = base_info.px_of(it.base);
        let lo_b = center + sign * offset;
        let v = it.to;
        if !v.is_finite() {
            continue;
        }
        let from = foot_of(it);
        let p0 = point(it.base, from);
        let p1 = point(it.base, v);
        let style = l.styles.get(k).and_then(|s| s.get("itemStyle"));
        let (mut r, bg_rect) = if l.base_is_y {
            let mut long = p1.x - p0.x;
            if long.abs() < min_height {
                long = if long < 0.0 { -min_height } else { min_height };
            }
            (
                Rect::new(p0.x, lo_b, long * grow, sign * width),
                Rect::new(rect.x, lo_b, rect.w, sign * width),
            )
        } else {
            // Up for a value of nothing, as ECharts has it.
            let mut long = p1.y - p0.y;
            if long.abs() < min_height {
                long = if long <= 0.0 { -min_height } else { min_height };
            }
            (
                Rect::new(lo_b, p0.y, sign * width, long * grow),
                Rect::new(lo_b, rect.y, sign * width, rect.h),
            )
        };
        r = r.normalized();
        let first = scene.len();
        if show_bg && let Some(b) = bg_rect.normalized().intersect(&rect) {
            round_box(scene, b, bg_radii, Fill::Solid(bg), None);
        }
        let Some(clipped) = r
            .intersect(&rect.inset(-0.5))
            .or((r.w == 0.0 || r.h == 0.0).then_some(r))
        else {
            continue;
        };
        let color = style_color(style, "color").unwrap_or(l.s.color);
        let fill = fill_of(
            style
                .and_then(|s| s.get("color"))
                .or(at(l.s.opt, "itemStyle.color")),
            clipped,
            color,
        );
        let hovered = ctx.hover == Some((l.s.index, it.index));
        let fill = if hovered { emphasis(&fill) } else { fill };
        let border = num(l.s.opt, "itemStyle.borderWidth")
            .filter(|w| *w > 0.0)
            .map(|w| Stroke {
                color: crate::option::color(l.s.opt, "itemStyle.borderColor").unwrap_or(color),
                width: w,
            });
        round_box(scene, clipped, radii, fill.faded(opacity), border);
        // The range: a line along the value axis through the bar's middle,
        // from low to high, with a cap across each end half the bar wide.
        // It grows from the axis with the bar.
        let whisker = it.range.map(|[lo, hi]| {
            let grown = |value: f64| {
                let p = point(it.base, value);
                if l.base_is_y {
                    p0.x + (p.x - p0.x) * grow
                } else {
                    p0.y + (p.y - p0.y) * grow
                }
            };
            let (a, b) = (grown(lo), grown(hi));
            let middle = lo_b + sign * width / 2.0;
            across(l.base_is_y, middle, width / 2.0, a, b)
        });
        // Kept to the grid, as the bar is; a range of no length stays a cap.
        let whisker = whisker.and_then(|w| w.within(&rect.inset(-0.5)));
        if let Some(w) = whisker {
            let stroke = Stroke {
                color: crate::option::color(l.s.opt, "rangeStyle.color")
                    .unwrap_or(ctx.theme.text_primary),
                width: num(l.s.opt, "rangeStyle.width").unwrap_or(1.0),
            };
            let (a, b, caps) = if l.base_is_y {
                let y = w.y + w.h / 2.0;
                (
                    Point::new(w.x, y),
                    Point::new(w.right(), y),
                    [
                        (Point::new(w.x, w.y), Point::new(w.x, w.bottom())),
                        (
                            Point::new(w.right(), w.y),
                            Point::new(w.right(), w.bottom()),
                        ),
                    ],
                )
            } else {
                let x = w.x + w.w / 2.0;
                (
                    Point::new(x, w.y),
                    Point::new(x, w.bottom()),
                    [
                        (Point::new(w.x, w.y), Point::new(w.right(), w.y)),
                        (
                            Point::new(w.x, w.bottom()),
                            Point::new(w.right(), w.bottom()),
                        ),
                    ],
                )
            };
            scene.line(a, b, stroke);
            for (a, b) in caps {
                scene.line(a, b, stroke);
            }
        }
        let value_text = display_value(l, k, it);
        let label = label_on.then(|| {
            let value = value_text.value_text();
            let words = label_text(l, k, base_info, &value, &value);
            let place = LabelPlace {
                mark: clipped,
                // Outside the bar, the label stands past the range too, so
                // the two never overlap.
                outer: whisker.map_or(clipped, |w| clipped.union(&w)),
                position: if l.base_is_y { "right" } else { "top" },
                negative: v < from,
                inside: ctx.theme.text_on(l.s.color),
            };
            item_label(ctx, scene, l.s.opt, words, place)
        });
        scene.fade_from(first, ctx.blur_item(&l.s, |_, h| h == it.index));
        if whisker.is_some() || label.is_some() {
            out.extras.push(ItemExtras {
                series: l.s.index,
                index: it.index,
                whisker,
                label,
            });
        }
        let name = item_name(l, k, base_info, it.base);
        track.items.push((
            it.base,
            value_text.clone(),
            Point::new(clipped.x + clipped.w / 2.0, clipped.y),
            it.index,
        ));
        out.hits.push(Hit {
            series: l.s.index,
            index: it.index,
            shape: HitShape::Rect(clipped),
            series_name: series_name.clone(),
            name,
            value: value_text,
            percent: None,
            color,
            raw: l.raw[k].clone(),
        });
    }
}

/// An item lit up under the pointer.
fn emphasis(fill: &Fill) -> Fill {
    match fill {
        Fill::Solid(c) => Fill::Solid(c.modify_hsl(|s| s, |l| (l * 1.1).min(0.95))),
        f => f.clone(),
    }
}

fn display_value(l: &Laid, k: usize, it: &Item) -> Label {
    let number = |v: f64| crate::number::add_commas(crate::number::round(v, 10));
    if is_multi(l.s.kind) {
        return Label::Text(
            multi_names(l.s.kind)
                .iter()
                .zip(l.vals.get(k).into_iter().flatten())
                .map(|(n, v)| format!("{n}: {}", number(*v)))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if l.s.kind == "heatmap" {
        return it
            .extra
            .map_or_else(|| Label::Text("-".to_owned()), Label::Num);
    }
    let scatter = l.s.kind == "scatter" || l.s.kind == "effectScatter";
    if scatter && let Raw::Pair(x, y) = l.raw[k] {
        return Label::Pair(x, y);
    }
    if scatter && let Raw::Json(Value::Array(a)) = &l.raw[k] {
        if let [Value::Number(x), Value::Number(y)] = a.as_slice()
            && let (Some(x), Some(y)) = (x.as_f64(), y.as_f64())
        {
            return Label::Pair(x, y);
        }
        return Label::Text(
            a.iter()
                .map(|v| Cell::from_json(v).label())
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    let value = match it.from {
        Some(f) if text(l.s.opt, "stack").is_some() => it.to - f,
        _ => it.to,
    };
    // The range as written, not where the stack moved it to.
    match (it.range, it.from) {
        (Some([low, high]), from) => {
            let below = from
                .filter(|_| text(l.s.opt, "stack").is_some())
                .unwrap_or(0.0);
            Label::Range {
                value,
                low: low - below,
                high: high - below,
            }
        }
        (None, _) => Label::Num(value),
    }
}

fn item_name(l: &Laid, k: usize, base: &AxisInfo, value: f64) -> String {
    l.names.get(k).cloned().unwrap_or_else(|| base.label(value))
}

/// A line's or a scatter's point's name: its own or its category's.
fn point_name(l: &Laid, k: usize, base: &AxisInfo, value: f64) -> String {
    let own = l.names.get(k).filter(|n| !n.is_empty());
    own.cloned().unwrap_or_else(|| base.category(value))
}

/// The words of item `k`'s label: `label.formatter` filled in with `value`,
/// or `plain`.
fn label_text(l: &Laid, k: usize, base: &AxisInfo, value: &str, plain: &str) -> String {
    let name = point_name(l, k, base, l.items[k].base);
    crate::series::formatted(&l.s, &name, value, "").unwrap_or_else(|| plain.to_owned())
}

/// Where an item's label may go.
struct LabelPlace {
    mark: Rect,
    /// The mark and whatever is drawn beside it: what a label outside
    /// keeps clear of.
    outer: Rect,
    /// Where it goes unless `label.position` says.
    position: &'static str,
    /// Whether the mark goes down or backwards, and its outside with it.
    negative: bool,
    /// Its colour inside the mark, unless `label.color` says.
    inside: Color,
}

/// An item's label, placed by `label.position`: inside its mark, or
/// outside of it.
fn item_label(
    ctx: &Ctx,
    scene: &mut Scene,
    opt: &Value,
    label: String,
    place: LabelPlace,
) -> LabelShown {
    let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
    let pos = text(opt, "label.position").unwrap_or(place.position);
    let outside = matches!(pos, "top" | "bottom" | "left" | "right");
    let r = if outside { place.outer } else { place.mark };
    let color = crate::option::color(opt, "label.color").unwrap_or(if outside {
        ctx.theme.text_secondary
    } else {
        place.inside
    });
    let d = 5.0;
    let (at_pt, align, baseline) = match (pos, place.negative) {
        ("top", false) | ("bottom", true) => (
            Point::new(r.x + r.w / 2.0, r.y - d),
            Align::Center,
            Baseline::Bottom,
        ),
        ("top", true) | ("bottom", false) => (
            Point::new(r.x + r.w / 2.0, r.bottom() + d),
            Align::Center,
            Baseline::Top,
        ),
        ("right", false) | ("left", true) => (
            Point::new(r.right() + d, r.y + r.h / 2.0),
            Align::Left,
            Baseline::Middle,
        ),
        ("right", true) | ("left", false) => (
            Point::new(r.x - d, r.y + r.h / 2.0),
            Align::Right,
            Baseline::Middle,
        ),
        ("insideTop", _) => (
            Point::new(r.x + r.w / 2.0, r.y + d),
            Align::Center,
            Baseline::Top,
        ),
        ("insideBottom", _) => (
            Point::new(r.x + r.w / 2.0, r.bottom() - d),
            Align::Center,
            Baseline::Bottom,
        ),
        ("insideLeft", _) => (
            Point::new(r.x + d, r.y + r.h / 2.0),
            Align::Left,
            Baseline::Middle,
        ),
        ("insideRight", _) => (
            Point::new(r.right() - d, r.y + r.h / 2.0),
            Align::Right,
            Baseline::Middle,
        ),
        _ => (
            Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0),
            Align::Center,
            Baseline::Middle,
        ),
    };
    let shown = LabelShown {
        text: label.clone(),
        at: at_pt,
        align: match align {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
        },
        baseline: match baseline {
            Baseline::Top => "top",
            Baseline::Middle => "middle",
            Baseline::Bottom => "bottom",
        },
    };
    scene.text(Text {
        at: at_pt,
        text: label,
        size,
        color,
        align,
        baseline,
        bold: false,
        // ECharts' degrees go anticlockwise, the scene's angle clockwise.
        rotate: -num(opt, "label.rotate").unwrap_or(0.0).to_radians(),
    });
    shown
}

fn step_points(points: &[Point], step: &str, base_is_y: bool) -> Vec<Point> {
    let mut out = Vec::with_capacity(points.len() * 2);
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            let q = points[i - 1];
            let mid = |a: f64, b: f64| (a + b) / 2.0;
            if base_is_y {
                match step {
                    "end" => out.push(Point::new(q.x, p.y)),
                    "middle" => {
                        out.push(Point::new(q.x, mid(q.y, p.y)));
                        out.push(Point::new(p.x, mid(q.y, p.y)));
                    }
                    _ => out.push(Point::new(p.x, q.y)),
                }
            } else {
                match step {
                    "end" => out.push(Point::new(p.x, q.y)),
                    "middle" => {
                        out.push(Point::new(mid(q.x, p.x), q.y));
                        out.push(Point::new(mid(q.x, p.x), p.y));
                    }
                    _ => out.push(Point::new(q.x, p.y)),
                }
            }
        }
        out.push(*p);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    l: &Laid,
    foot: Smoothing,
    base: &AxisInfo,
    rect: Rect,
    reveal: Rect,
    foot_of: &dyn Fn(&Item) -> f64,
    point: &dyn Fn(f64, f64) -> Point,
    track: &mut Track,
) {
    let series_name: std::sync::Arc<str> = l.s.display_name().into();
    let color = l.s.color;
    let width = num(l.s.opt, "lineStyle.width").unwrap_or(2.0);
    let line_color = crate::option::color(l.s.opt, "lineStyle.color").unwrap_or(color);
    let smoothing = Smoothing::of(l.s.opt);
    let step = match l.s.opt.get("step") {
        Some(Value::Bool(true)) => Some("start"),
        Some(Value::String(s)) => Some(s.as_str()),
        _ => None,
    };
    let connect = flag(l.s.opt, "connectNulls").unwrap_or(false);
    let clip = flag(l.s.opt, "clip").unwrap_or(true);
    let bounds = if clip {
        rect.intersect(&reveal)
            .unwrap_or(Rect::new(rect.x, rect.y, 0.0, 0.0))
    } else {
        reveal
    };

    // Sampling: when there are more points than pixels along the base axis.
    let span_px = if l.base_is_y { rect.h } else { rect.w };
    let mut keep: Vec<usize> = (0..l.items.len()).collect();
    if let Some(how) = text(l.s.opt, "sampling").filter(|s| *s != "none")
        && span_px > 0.0
    {
        let rate = (l.items.len() as f64 / span_px).round() as usize;
        if rate > 1 {
            let values: Vec<Option<f64>> = l
                .items
                .iter()
                .map(|i| i.to.is_finite().then_some(i.to))
                .collect();
            keep = match how {
                "lttb" => crate::data::lttb(&values, rate),
                "minmax" => crate::data::minmax(&values, rate),
                _ => crate::data::fold(&values, rate, how)
                    .into_iter()
                    .map(|(i, _)| i)
                    .collect(),
            };
        }
    }

    // Runs of points, broken at gaps. Each point is placed once: the
    // symbols below take it from `placed`, and only an area needs a bottom.
    let area = l.s.opt.get("areaStyle").filter(|a| a.is_object());
    let mut runs: Vec<Vec<(Point, Point)>> = vec![Vec::new()];
    let mut placed: Vec<Point> = Vec::with_capacity(keep.len());
    for &k in &keep {
        let it = &l.items[k];
        if !it.to.is_finite() {
            placed.push(Point::new(f64::NAN, f64::NAN));
            if !connect && !runs.last().is_some_and(Vec::is_empty) {
                runs.push(Vec::new());
            }
            continue;
        }
        let top = point(it.base, it.to);
        let bottom = if area.is_some() {
            point(it.base, foot_of(it))
        } else {
            top
        };
        placed.push(top);
        runs.last_mut().unwrap().push((top, bottom));
    }
    let first = scene.len();
    let opacity = num(l.s.opt, "lineStyle.opacity").unwrap_or(1.0) as f32;
    let dash = text(l.s.opt, "lineStyle.type")
        .filter(|t| *t != "solid")
        .map(|t| [if t == "dotted" { width } else { width * 4.0 }, width * 2.0]);
    // Where the line is drawn, for whoever observes the chart.
    let mut extent: Option<Rect> = None;
    for run in runs.iter().filter(|r| !r.is_empty()) {
        let tops: Vec<Point> = run.iter().map(|p| p.0).collect();
        let tops = match step {
            Some(s) => step_points(&tops, s, l.base_is_y),
            None => tops,
        };
        if let Some(a) = area {
            let mut poly = smoothing.line(&tops);
            let bottoms: Vec<Point> = run.iter().map(|p| p.1).collect();
            let bottoms = match step {
                Some(s) => step_points(&bottoms, s, l.base_is_y),
                None => foot.line(&bottoms),
            };
            poly.extend(bottoms.into_iter().rev());
            let poly = clip_polygon(&poly, &bounds);
            if poly.len() > 2 {
                let bbox = curve::box_of(poly.iter().copied());
                let fill = fill_of(a.get("color"), bbox, color);
                let op = num(a, "opacity").unwrap_or(0.7) as f32;
                let mut path = Path::polyline(&poly);
                path.close();
                scene.fill_path(path, fill.faded(op));
            }
        }
        if width > 0.0 {
            let stroke = Stroke {
                color: line_color.faded(opacity),
                width,
            };
            let mut drawn = |r: Rect| extent = Some(extent.map_or(r, |e| e.union(&r)));
            if smoothing.is_straight() {
                for piece in clip_polyline(&tops, &bounds) {
                    drawn(curve::box_of(piece.iter().copied()));
                    match dash {
                        Some(dash) => scene.dashed(&piece, stroke, dash),
                        None => scene.stroke_path(Path::polyline(&piece), stroke),
                    }
                }
            } else {
                // The whole curve, then cut: cut first, it would bend anew
                // with each step of the entrance and at a window's edge.
                for piece in curve::clip(&smoothing.curve(&tops), &bounds) {
                    for c in &piece {
                        drawn(c.bounds());
                    }
                    match dash {
                        Some(dash) => {
                            scene.dashed(&curve::flatten(piece[0].from, &piece), stroke, dash)
                        }
                        None => scene.stroke_path(curve::path(&piece), stroke),
                    }
                }
            }
        }
    }
    if let Some(r) = extent {
        out.lines.push((l.s.index, r));
    }

    // A focus that is not the whole series holds one point, not the line.
    scene.fade_from(first, ctx.blur_item(&l.s, |_, _| false));

    // Symbols, unless too many to see.
    let size = symbol_size(l.s.opt, 6.0);
    let symbol = text(l.s.opt, "symbol").unwrap_or("emptyCircle");
    let show = flag(l.s.opt, "showSymbol").unwrap_or(true);
    let dense = keep.len() as f64 * (size + 2.0) > span_px * 1.2
        && at(l.s.opt, "showAllSymbol").and_then(Value::as_bool) != Some(true);
    let label_on = flag(l.s.opt, "label.show").unwrap_or(false);
    let mut run = PointRun {
        series: l.s.index,
        series_name: series_name.clone(),
        color,
        radius: (size / 2.0 + 3.0).max(6.0),
        at: out.hits.len(),
        points: Vec::with_capacity(keep.len()),
    };
    for (&k, &p) in keep.iter().zip(&placed) {
        let it = &l.items[k];
        if !it.to.is_finite() {
            continue;
        }
        let value_text = display_value(l, k, it);
        track.items.push((it.base, value_text.clone(), p, it.index));
        if !bounds.contains(p) {
            continue;
        }
        let hovered = ctx.hover == Some((l.s.index, it.index));
        let first = scene.len();
        if (show && !dense && symbol != "none") || hovered {
            let s = if hovered { size * 1.5 } else { size };
            draw_symbol(scene, symbol, p, s, color, ctx.theme.surface);
        }
        if label_on && !dense {
            let value = value_text.text();
            let words = label_text(l, k, base, &value, &value);
            let mark = Rect::new(p.x - size / 2.0, p.y - size / 2.0, size, size);
            let place = LabelPlace {
                mark,
                outer: mark,
                position: "top",
                negative: false,
                inside: ctx.theme.text_primary,
            };
            out.extras.push(ItemExtras {
                series: l.s.index,
                index: it.index,
                whisker: None,
                label: Some(item_label(ctx, scene, l.s.opt, words, place)),
            });
        }
        scene.fade_from(first, ctx.blur_item(&l.s, |_, h| h == it.index));
        // A plain point goes in the run while no other hit came after it.
        if let (None, Label::Num(value), Raw::Num(raw)) = (l.names.get(k), &value_text, &l.raw[k])
            && run.at == out.hits.len()
        {
            run.points.push(RunPoint {
                p,
                index: it.index,
                value: *value,
                raw: *raw,
            });
            continue;
        }
        out.hits.push(Hit {
            series: l.s.index,
            index: it.index,
            shape: HitShape::Circle(p, run.radius),
            series_name: series_name.clone(),
            name: point_name(l, k, base, it.base),
            value: value_text,
            percent: None,
            color,
            raw: l.raw[k].clone(),
        });
    }
    if !run.points.is_empty() {
        run.points.shrink_to_fit();
        out.runs.push(run);
    }
}

fn symbol_size(opt: &Value, default: f64) -> f64 {
    match opt.get("symbolSize") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
        Some(Value::Array(a)) => a.first().and_then(Value::as_f64).unwrap_or(default),
        _ => default,
    }
}

/// `borderRadius`: one for every corner, or one for each from the top left
/// round, of which some may be left out as in CSS (`roundRect.ts`).
fn radii_of(v: Option<&Value>) -> [f64; 4] {
    let n = |v: &Value| v.as_f64().unwrap_or(0.0);
    match v {
        Some(Value::Array(a)) => match a.iter().map(n).collect::<Vec<_>>()[..] {
            [] => [0.0; 4],
            [a] => [a; 4],
            [a, b] => [a, b, a, b],
            [a, b, c] => [a, b, c, b],
            [a, b, c, d, ..] => [a, b, c, d],
        },
        Some(v) => [n(v); 4],
        None => [0.0; 4],
    }
}

/// A box with round corners: a plain mark where all are alike.
fn round_box(scene: &mut Scene, r: Rect, radii: [f64; 4], fill: Fill, border: Option<Stroke>) {
    if radii.iter().all(|c| *c == radii[0]) {
        let radius = radii[0].min(r.w / 2.0).min(r.h / 2.0);
        scene.rounded(r, radius, Some(fill), border);
    } else {
        scene.marks.push(crate::scene::Mark::Path {
            path: Path::round_rect(r, radii),
            fill: Some(fill),
            stroke: border,
        });
    }
}

/// `createSymbol` for the built-in symbols.
pub fn draw_symbol(
    scene: &mut Scene,
    symbol: &str,
    c: Point,
    size: f64,
    color: Color,
    surface: Color,
) {
    draw_edged_symbol(scene, symbol, c, size, color, surface, None);
}

/// A symbol with `border` round it, which an `empty` one, whose edge is its
/// own colour, does not take (`symbolPathSetColor` in `src/util/symbol.ts`).
fn draw_edged_symbol(
    scene: &mut Scene,
    symbol: &str,
    c: Point,
    size: f64,
    color: Color,
    surface: Color,
    border: Option<Stroke>,
) {
    let r = size / 2.0;
    let (empty, shape) = match symbol.strip_prefix("empty") {
        Some(rest) => (true, rest.to_ascii_lowercase()),
        None => (false, symbol.to_owned()),
    };
    let path = match shape.as_str() {
        "rect" => Path::rect(Rect::new(c.x - r, c.y - r, size, size)),
        "roundRect" | "roundrect" => {
            scene.rounded(
                Rect::new(c.x - r, c.y - r, size, size),
                r / 4.0,
                Some(Fill::Solid(if empty { surface } else { color })),
                if empty {
                    Some(Stroke { color, width: 1.5 })
                } else {
                    border
                },
            );
            return;
        }
        "triangle" => Path::polyline(&[
            Point::new(c.x, c.y - r),
            Point::new(c.x + r, c.y + r),
            Point::new(c.x - r, c.y + r),
            Point::new(c.x, c.y - r),
        ]),
        "diamond" => Path::polyline(&[
            Point::new(c.x, c.y - r),
            Point::new(c.x + r, c.y),
            Point::new(c.x, c.y + r),
            Point::new(c.x - r, c.y),
            Point::new(c.x, c.y - r),
        ]),
        "none" => return,
        _ => Path::circle(c, r),
    };
    if empty {
        scene.marks.push(crate::scene::Mark::Path {
            path,
            fill: Some(Fill::Solid(surface)),
            stroke: Some(Stroke { color, width: 1.5 }),
        });
    } else if border.is_some() {
        scene.marks.push(crate::scene::Mark::Path {
            path,
            fill: Some(Fill::Solid(color)),
            stroke: border,
        });
    } else {
        scene.fill_path(path, Fill::Solid(color));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_scatter(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    l: &Laid,
    base: &AxisInfo,
    rect: Rect,
    grow: f64,
    point: &dyn Fn(f64, f64) -> Point,
    track: &mut Track,
) {
    let series_name: std::sync::Arc<str> = l.s.display_name().into();
    let size = symbol_size(l.s.opt, 10.0);
    let symbol = text(l.s.opt, "symbol").unwrap_or("circle");
    let opacity = num(l.s.opt, "itemStyle.opacity").unwrap_or(0.8) as f32;
    let label_on = flag(l.s.opt, "label.show").unwrap_or(false);
    let large = flag(l.s.opt, "large") == Some(true)
        && l.items.len() > num(l.s.opt, "largeThreshold").unwrap_or(2000.0) as usize;
    // A border is one that has a colour, a pixel wide unless it says.
    let border = crate::option::color(l.s.opt, "itemStyle.borderColor")
        .map(|c| Stroke {
            color: c.faded(opacity),
            width: num(l.s.opt, "itemStyle.borderWidth").unwrap_or(1.0),
        })
        .filter(|b| b.width > 0.0);
    for (k, it) in l.items.iter().enumerate() {
        if !it.to.is_finite() {
            continue;
        }
        let p = point(it.base, it.to);
        if !rect.inset(-size / 2.0).contains(p) {
            continue;
        }
        let style = l.styles.get(k).and_then(|s| s.get("itemStyle"));
        let color = style_color(style, "color")
            .unwrap_or(l.s.color)
            .faded(opacity);
        let hovered = ctx.hover == Some((l.s.index, it.index));
        let s = size * grow * if hovered { 1.3 } else { 1.0 };
        let first = scene.len();
        if large {
            scene.rect(
                Rect::new(p.x - s / 4.0, p.y - s / 4.0, s / 2.0, s / 2.0),
                Fill::Solid(color),
            );
        } else {
            draw_edged_symbol(scene, symbol, p, s, color, ctx.theme.surface, border);
        }
        let value_text = display_value(l, k, it);
        if label_on && !large {
            // On its own the label is the last coordinate alone, as
            // ECharts' `getDefaultLabel` has it.
            let plain = crate::series::number(it.to);
            let words = label_text(l, k, base, &value_text.text(), &plain);
            let mark = Rect::new(p.x - size / 2.0, p.y - size / 2.0, size, size);
            let label_size = ctx.font(at(l.s.opt, "label"), ctx.theme.font_size);
            let place = LabelPlace {
                mark,
                outer: mark,
                position: "inside",
                negative: false,
                // One wider than its symbol is read against the chart.
                inside: if ctx.measure.width(&words, label_size, false) <= size {
                    ctx.theme.text_on(l.s.color)
                } else {
                    ctx.theme.text_primary
                },
            };
            out.extras.push(ItemExtras {
                series: l.s.index,
                index: it.index,
                whisker: None,
                label: Some(item_label(ctx, scene, l.s.opt, words, place)),
            });
        }
        scene.fade_from(first, ctx.blur_item(&l.s, |_, h| h == it.index));
        track.items.push((it.base, value_text.clone(), p, it.index));
        if !large || out.hit_count() < 20_000 {
            out.hits.push(Hit {
                series: l.s.index,
                index: it.index,
                shape: HitShape::Circle(p, (size / 2.0).max(4.0)),
                series_name: series_name.clone(),
                name: point_name(l, k, base, it.base),
                value: value_text,
                percent: None,
                color: l.s.color,
                raw: l.raw[k].clone(),
            });
        }
    }
}

/// A slider's shadow: the first shown series on the axis, over all its data.
fn shadow_of(laid: &[Laid], axis: &AxisInfo, fulls: &HashMap<String, [f64; 2]>) -> Vec<(f64, f64)> {
    let Some(l) = laid.iter().find(|l| {
        let key = if l.base_is_y {
            format!("y{}", l.y_axis)
        } else {
            format!("x{}", l.x_axis)
        };
        key == axis.key
    }) else {
        return Vec::new();
    };
    let full = fulls.get(&axis.key).copied().unwrap_or([0.0, 1.0]);
    let span = (full[1] - full[0]).max(1e-12);
    let vals: Vec<(f64, f64)> = l
        .items
        .iter()
        .filter(|i| i.to.is_finite())
        .map(|i| ((i.base - full[0]) / span, i.to))
        .collect();
    let (lo, hi) = vals.iter().fold((f64::MAX, f64::MIN), |(a, b), (_, v)| {
        (a.min(*v), b.max(*v))
    });
    let lo = lo.min(0.0);
    let range = (hi - lo).max(1e-12);
    let step = (vals.len() / 400).max(1);
    vals.into_iter()
        .step_by(step)
        .map(|(t, v)| (t, (v - lo) / range))
        .collect()
}

/// The band one item of `l` has along its base axis, in pixels.
fn band_px(l: &Laid, base: &AxisInfo) -> f64 {
    let length = (base.end - base.start).abs();
    match base.scale {
        Scale::Category { .. } => length * base.scale.band(),
        Scale::Value(_) => length / l.items.len().max(1) as f64,
    }
}

/// candlestickLayout.ts `calculateCandleWidth`.
fn candle_width(l: &Laid, base: &AxisInfo) -> f64 {
    let band = band_px(l, base);
    let pct = |key: &str, default: f64| {
        l.s.opt
            .get(key)
            .and_then(|v| parse_percent(v, band))
            .unwrap_or(default)
    };
    match l.s.opt.get("barWidth").and_then(|v| parse_percent(v, band)) {
        Some(w) => w,
        None => (band / 2.0)
            .min(pct("barMaxWidth", band))
            .max(pct("barMinWidth", 1.0)),
    }
}

/// boxplotLayout.ts: the boxplots on one base axis share its band, each a
/// box of `boxWidth` bounds with gaps of 30 % of a box between them.
fn box_layout(
    laid: &[Laid],
    infos: &HashMap<String, AxisInfo>,
    axis_of: &dyn Fn(&Laid, bool) -> String,
) -> HashMap<usize, (f64, f64)> {
    let mut out = HashMap::new();
    let mut by_axis: Vec<(String, Vec<&Laid>)> = Vec::new();
    for l in laid.iter().filter(|l| l.s.kind == "boxplot" && l.s.visible) {
        let key = axis_of(l, true);
        match by_axis.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(l),
            None => by_axis.push((key, vec![l])),
        }
    }
    for (key, boxes) in by_axis {
        let band = band_px(boxes[0], &infos[&key]);
        let n = boxes.len() as f64;
        let available = band * 0.8 - 2.0;
        let gap = available / n * 0.3;
        let mut width = (available - gap * (n - 1.0)) / n;
        let bounds = match at(boxes[0].s.opt, "boxWidth") {
            Some(Value::Array(b)) if b.len() == 2 => [
                parse_percent(&b[0], band).unwrap_or(7.0),
                parse_percent(&b[1], band).unwrap_or(50.0),
            ],
            _ => [7.0, 50.0],
        };
        width = width.clamp(bounds[0].min(bounds[1]), bounds[1].max(bounds[0]));
        let mut offset = width / 2.0 - available / 2.0;
        for l in boxes {
            out.insert(l.s.index, (width, offset));
            offset += gap + width;
        }
    }
    out
}

/// A rectangle across the base axis at `at` (its centre, in pixels along
/// the base) from value pixel `v0` to `v1`.
fn across(base_is_y: bool, at: f64, width: f64, v0: f64, v1: f64) -> Rect {
    if base_is_y {
        Rect::new(v0.min(v1), at - width / 2.0, (v1 - v0).abs(), width)
    } else {
        Rect::new(at - width / 2.0, v0.min(v1), width, (v1 - v0).abs())
    }
}

/// Candlesticks (`[open, close, lowest, highest]`: a body from open to
/// close, a wick from lowest to highest, red rising and green falling, as
/// CandlestickSeries' defaults) and boxplots (`[min, Q1, median, Q3, max]`:
/// a box from Q1 to Q3, whiskers out to min and max, lines across at min,
/// median and max).
#[allow(clippy::too_many_arguments)]
fn draw_multi(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    l: &Laid,
    base: &AxisInfo,
    rect: Rect,
    width: f64,
    offset: f64,
    grow: f64,
    point: &dyn Fn(f64, f64) -> Point,
    track: &mut Track,
) {
    let series_name: std::sync::Arc<str> = l.s.display_name().into();
    let candle = l.s.kind != "boxplot";
    let opt = l.s.opt;
    let up = crate::option::color(opt, "itemStyle.color").unwrap_or_else(|| {
        if candle {
            Color::parse("#eb5454").unwrap_or(Color::BLACK)
        } else {
            ctx.theme.surface
        }
    });
    let down = crate::option::color(opt, "itemStyle.color0")
        .unwrap_or_else(|| Color::parse("#47b262").unwrap_or(Color::BLACK));
    let up_border = crate::option::color(opt, "itemStyle.borderColor").unwrap_or(if candle {
        up
    } else {
        l.s.color
    });
    let down_border = crate::option::color(opt, "itemStyle.borderColor0").unwrap_or(down);
    let border_w = num(opt, "itemStyle.borderWidth").unwrap_or(1.0);
    let along = |p: Point| if l.base_is_y { p.y } else { p.x };
    let across_px = |p: Point| if l.base_is_y { p.x } else { p.y };
    let mut prev_close: Option<f64> = None;
    for (k, it) in l.items.iter().enumerate() {
        let v = l.vals.get(k).map_or(&[][..], Vec::as_slice);
        if v.len() < if candle { 4 } else { 5 } || v.iter().any(|x| !x.is_finite()) {
            prev_close = None;
            continue;
        }
        let at_rest = |value: f64| across_px(point(it.base, value));
        // It comes in from where it opens, a box from its median
        // (`initBaseline`).
        let from = at_rest(if candle { v[0] } else { v[2] });
        let px = |value: f64| from + (at_rest(value) - from) * grow;
        let c = along(point(it.base, v[0])) + offset;
        let style = l.styles.get(k).and_then(|s| s.get("itemStyle"));
        let hovered = ctx.hover == Some((l.s.index, it.index));
        let stroke_w = if hovered { border_w + 1.0 } else { border_w };
        let first = scene.len();
        let (shape, color) = if candle {
            let (open, close, low, high) = (v[0], v[1], v[2], v[3]);
            // A flat candle takes the sign of the change from the last close.
            let rising = match close.partial_cmp(&open) {
                Some(std::cmp::Ordering::Greater) => true,
                Some(std::cmp::Ordering::Less) => false,
                _ => prev_close.is_none_or(|p| close >= p),
            };
            prev_close = Some(close);
            let (fill, border) = if rising {
                (
                    style_color(style, "color").unwrap_or(up),
                    style_color(style, "borderColor").unwrap_or(up_border),
                )
            } else {
                (
                    style_color(style, "color0").unwrap_or(down),
                    style_color(style, "borderColor0").unwrap_or(down_border),
                )
            };
            let stroke = Stroke {
                color: border,
                width: stroke_w,
            };
            let body = across(l.base_is_y, c, width, px(open), px(close));
            let (b0, b1) = (px(open.max(close)), px(open.min(close)));
            let wick = |a: f64, b: f64| {
                if l.base_is_y {
                    (Point::new(a, c), Point::new(b, c))
                } else {
                    (Point::new(c, a), Point::new(c, b))
                }
            };
            let (a, b) = wick(px(high), b0);
            scene.line(a, b, stroke);
            let (a, b) = wick(b1, px(low));
            scene.line(a, b, stroke);
            scene.rounded(body, 0.0, Some(Fill::Solid(fill)), Some(stroke));
            (
                across(l.base_is_y, c, width, at_rest(low), at_rest(high)),
                fill,
            )
        } else {
            let fill = style_color(style, "color").unwrap_or(up);
            let border = style_color(style, "borderColor").unwrap_or(up_border);
            let stroke = Stroke {
                color: border,
                width: stroke_w,
            };
            let (min, q1, median, q3, max) = (v[0], v[1], v[2], v[3], v[4]);
            let at_v = |a: f64, value: f64| {
                if l.base_is_y {
                    Point::new(px(value), a)
                } else {
                    Point::new(a, px(value))
                }
            };
            let half = width / 2.0;
            scene.rounded(
                across(l.base_is_y, c, width, px(q1), px(q3)),
                0.0,
                Some(Fill::Solid(fill)),
                Some(stroke),
            );
            scene.line(at_v(c, q3), at_v(c, max), stroke);
            scene.line(at_v(c, q1), at_v(c, min), stroke);
            for value in [min, median, max] {
                scene.line(at_v(c - half, value), at_v(c + half, value), stroke);
            }
            (
                across(l.base_is_y, c, width, at_rest(min), at_rest(max)),
                border,
            )
        };
        scene.fade_from(first, ctx.blur_item(&l.s, |_, h| h == it.index));
        if rect.intersect(&shape).is_none() {
            continue;
        }
        let value_text = display_value(l, k, it);
        let anchor = if l.base_is_y {
            Point::new(shape.right(), c)
        } else {
            Point::new(c, shape.y)
        };
        track
            .items
            .push((it.base, value_text.clone(), anchor, it.index));
        out.hits.push(Hit {
            series: l.s.index,
            index: it.index,
            shape: HitShape::Rect(shape),
            series_name: series_name.clone(),
            name: item_name(l, k, base, it.base),
            value: value_text,
            percent: None,
            color,
            raw: l.raw[k].clone(),
        });
    }
}

/// Heatmap cells on two category axes, coloured by the visualMap that
/// covers the series (or the series' colour when none does).
#[allow(clippy::too_many_arguments)]
fn draw_heatmap(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    l: &Laid,
    rect: Rect,
    axes: [&AxisInfo; 2],
    point: &dyn Fn(f64, f64) -> Point,
    track: &mut Track,
) {
    let series_name: std::sync::Arc<str> = l.s.display_name().into();
    let size = |a: &AxisInfo| match a.scale {
        Scale::Category { .. } => (a.end - a.start).abs() * a.scale.band(),
        Scale::Value(_) => 1.0,
    };
    let (w, h) = (size(axes[0]), size(axes[1]));
    let map = crate::visual_map::for_series(ctx, l.s.index);
    let border_w = num(l.s.opt, "itemStyle.borderWidth").unwrap_or(0.0);
    let border_c =
        crate::option::color(l.s.opt, "itemStyle.borderColor").unwrap_or(ctx.theme.surface);
    let label_show = flag(l.s.opt, "label.show").unwrap_or(false);
    // Which of an item's values the colours go by: the last of them, or, of
    // a series on a dataset, the last of its dimensions
    // (`VisualMapModel.getDataDimensionIndex`).
    let colored_by = map.as_ref().and_then(|m| {
        if let Some(read) = ctx.reads.get(&l.s.index) {
            return read.place(m.dimension);
        }
        let values = l.raw.iter().find_map(|raw| match raw {
            Raw::Json(Value::Array(values)) => Some(values.len()),
            _ => None,
        });
        Some(m.dimension.unwrap_or(values.unwrap_or(3).max(3) - 1))
    });
    for (k, it) in l.items.iter().enumerate() {
        let Some(value) = it.extra.filter(|v| v.is_finite()) else {
            continue;
        };
        if !it.to.is_finite() {
            continue;
        }
        let p = point(it.base, it.to);
        // Of two category axes either may be the base.
        let (x, y) = if l.base_is_y {
            (it.to, it.base)
        } else {
            (it.base, it.to)
        };
        let cell = Rect::new(
            (p.x - w / 2.0).round(),
            (p.y - h / 2.0).round(),
            w.round(),
            h.round(),
        );
        let Some(shown) = rect.intersect(&cell) else {
            continue;
        };
        let color = match &map {
            Some(m) => {
                let read = match colored_by {
                    Some(0) => x,
                    Some(1) => y,
                    Some(2) => value,
                    Some(place) => match &l.raw[k] {
                        Raw::Json(Value::Array(values)) => values
                            .get(place)
                            .and_then(|v| Cell::from_json(v).num())
                            .unwrap_or(f64::NAN),
                        _ => f64::NAN,
                    },
                    None => f64::NAN,
                };
                match m.color(read) {
                    Some(c) => c,
                    None => continue,
                }
            }
            None => l.s.color,
        };
        let style = l.styles.get(k).and_then(|s| s.get("itemStyle"));
        let color = style_color(style, "color").unwrap_or(color);
        let hovered = ctx.hover == Some((l.s.index, it.index));
        let fill = if hovered {
            emphasis(&Fill::Solid(color))
        } else {
            Fill::Solid(color)
        };
        let stroke = (border_w > 0.0).then_some(Stroke {
            color: border_c,
            width: border_w,
        });
        let first = scene.len();
        scene.rounded(shown, 0.0, Some(fill), stroke);
        if hovered {
            scene.marks.push(crate::scene::Mark::Shadow {
                rect: shown,
                radius: 0.0,
                blur: 10.0,
                color: ctx.theme.shadow,
            });
        }
        let value_text = display_value(l, k, it);
        if label_show {
            let words = value_text.text();
            let words = label_text(l, k, axes[usize::from(l.base_is_y)], &words, &words);
            let place = LabelPlace {
                mark: shown,
                outer: shown,
                position: "inside",
                negative: false,
                inside: ctx.theme.text_on(color),
            };
            out.extras.push(ItemExtras {
                series: l.s.index,
                index: it.index,
                whisker: None,
                label: Some(item_label(ctx, scene, l.s.opt, words, place)),
            });
        }
        scene.fade_from(first, ctx.blur_item(&l.s, |_, h| h == it.index));
        track.items.push((it.base, value_text.clone(), p, it.index));
        let name = match (
            axes[0].categories.get(x as usize),
            axes[1].categories.get(y as usize),
        ) {
            (Some(x), Some(y)) => format!("{x}, {y}"),
            _ => l.names.get(k).cloned().unwrap_or_default(),
        };
        out.hits.push(Hit {
            series: l.s.index,
            index: it.index,
            shape: HitShape::Rect(shown),
            series_name: series_name.clone(),
            name,
            value: value_text,
            percent: None,
            color,
            raw: l.raw[k].clone(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Reach, fit, solve, take_work};

    /// The solve as first written: every floor against every cap. Right,
    /// but quadratic in the labels; the envelope solve must agree with it.
    fn solve_pairs(reaches: &[Reach], start: f64, len: f64) -> Option<(f64, f64)> {
        pairs(reaches, start, len).0
    }

    /// The pairwise solve's result, and how many pairs it compared.
    fn pairs(reaches: &[Reach], start: f64, len: f64) -> (Option<(f64, f64)>, usize) {
        let mut lows: Vec<(f64, f64)> = vec![(0.0, 0.0)];
        let mut highs: Vec<(f64, f64)> = vec![(1.0, 0.0)];
        for r in reaches {
            if let Some(before) = r.before {
                lows.push((r.share, before));
            }
            if let Some(after) = r.after {
                highs.push((r.share, after));
            }
        }
        let front = |mut v: Vec<(f64, f64)>, rising: bool| {
            v.sort_by(|a, b| {
                let o = a.0.total_cmp(&b.0);
                if rising { o } else { o.reverse() }
            });
            let mut out: Vec<(f64, f64)> = Vec::new();
            for (share, by) in v {
                if out.last().is_none_or(|&(_, top)| by > top) {
                    out.push((share, by));
                }
            }
            out
        };
        let lows = front(lows, true);
        let highs = front(highs, false);
        let compared = lows.len() * highs.len();
        let (mut most, mut least) = (len, 0.0f64);
        for &(fl, a) in &lows {
            for &(fh, b) in &highs {
                let room = len - a - b;
                let d = fh - fl;
                if d > 1e-12 {
                    most = most.min(room / d);
                } else if d < -1e-12 {
                    least = least.max(room / d);
                } else if room < 0.0 {
                    return (None, compared);
                }
            }
        }
        if most < least || most < 1.0 {
            return (None, compared);
        }
        let from = lows
            .iter()
            .map(|&(share, by)| start + by - share * most)
            .fold(start, f64::max);
        (Some((from, most)), compared)
    }

    fn reach(share: f64, before: Option<f64>, after: Option<f64>) -> Reach {
        Reach {
            share,
            before,
            after,
        }
    }

    /// A small fixed-seed generator, so a failing case can be replayed.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Labels along an axis of `n` categories with differing widths, as a
    /// dense category axis with every label drawn gives them.
    fn dense(rng: &mut Lcg, n: usize, len: f64) -> Vec<Reach> {
        (0..n)
            .map(|i| {
                let share = (i as f64 + 0.5) / n as f64;
                let half = 2.0 + rng.next() * len * 0.2;
                let roll = rng.next();
                reach(
                    share,
                    (roll > 0.1).then_some(share * len + half),
                    (roll < 0.9).then_some((1.0 - share) * len + half - len * rng.next() * 0.5),
                )
            })
            .collect()
    }

    #[test]
    fn the_envelope_solve_agrees_with_every_pair() {
        let mut rng = Lcg(7);
        for case in 0..4000 {
            let len = 50.0 + rng.next() * 900.0;
            let n = 1 + (rng.next() * 40.0) as usize;
            let reaches: Vec<Reach> = if case % 2 == 0 {
                dense(&mut rng, n, len)
            } else {
                // Free shares, repeats among them, and reaches of any sign.
                (0..n)
                    .map(|_| {
                        let share = (rng.next() * 8.0).round() / 8.0;
                        let by = |r: &mut Lcg| (r.next() > 0.2).then(|| (r.next() - 0.3) * len);
                        let before = by(&mut rng);
                        reach(share, before, by(&mut rng))
                    })
                    .collect()
            };
            let start = rng.next() * 20.0;
            let got = solve(&reaches, start, len);
            let want = solve_pairs(&reaches, start, len);
            match (got, want) {
                (None, None) => {}
                (Some((f, w)), Some((wf, ww))) => assert!(
                    (w - ww).abs() < 1e-6 && (f - wf).abs() < 1e-6,
                    "case {case}: {got:?} != {want:?} for {reaches:?} in {len}"
                ),
                _ => panic!("case {case}: {got:?} != {want:?} for {reaches:?} in {len}"),
            }
        }
    }

    #[test]
    fn one_solve_of_ten_thousand_labels_takes_near_linear_work() {
        // 10,000 labels, every one drawn (`interval: 0`), reaching further
        // back the further along they sit and further on the further back,
        // each less than the last: every label is a floor and a cap that
        // can bind, so the pairwise solve compared all n * n of them.
        // Steps are counted, not timed.
        let n = 10_000;
        let len = 4000.0;
        let reaches: Vec<Reach> = (0..n)
            .map(|i| {
                let share = (i as f64 + 0.5) / n as f64;
                reach(
                    share,
                    Some(2.0 + 300.0 * share.sqrt()),
                    Some(2.0 + 300.0 * (1.0 - share).sqrt()),
                )
            })
            .collect();
        take_work();
        let fitted = solve(&reaches, 0.0, len);
        let steps = take_work();
        let (want, compared) = pairs(&reaches, 0.0, len);
        assert!(compared >= n * n, "the pairwise solve compared {compared}");
        let m = (2 * n + 2) as f64;
        let bound = (8.0 * m * m.log2()) as usize;
        assert!(
            steps > n && steps <= bound,
            "{steps} steps for {n} labels, past {bound}"
        );
        let (Some((f, w)), Some((wf, ww))) = (fitted, want) else {
            panic!("{fitted:?} != {want:?}");
        };
        assert!(
            (f - wf).abs() < 1e-6 && (w - ww).abs() < 1e-6,
            "{fitted:?} != {want:?}"
        );
    }

    #[test]
    fn a_label_near_the_far_end_is_held_in_by_the_widest_grid() {
        // The last of 100 categories reaches 389 back from its tick, in 390.
        // Moving the grid's start moves the tick by a 200th of that, so
        // shrinking by what sticks out would take thousands of rounds; the
        // grid is solved for: its tick at 389 on a grid 200 long.
        let (from, len) = fit(&[reach(0.995, Some(389.0), None)], 0.0, 390.0);
        assert!(
            (len - 200.0).abs() < 1e-9 && (from - 190.0).abs() < 1e-9,
            "{from} {len}"
        );
        assert!((from + 0.995 * len - 389.0).abs() < 1e-9);
    }

    #[test]
    fn a_label_that_cannot_fit_takes_no_room() {
        // 537.6 wide, centred, in 128: it is left as drawn, and the end
        // labels that can fit are still held in.
        let reaches = [
            reach(0.5, Some(268.8), Some(268.8)),
            reach(1.0, Some(-8.0), Some(30.0)),
        ];
        assert_eq!(fit(&reaches, 8.0, 128.0), (8.0, 98.0));
    }

    #[test]
    fn labels_that_together_cannot_fit_leave_the_grid_whole() {
        // Each fits on its own, but both ends of the grid would have to
        // pass each other.
        let reaches = [
            reach(0.0, None, Some(100.0)),
            reach(1.0, Some(100.0), None),
            reach(0.0, Some(60.0), None),
            reach(1.0, None, Some(60.0)),
        ];
        assert_eq!(fit(&reaches, 0.0, 100.0), (0.0, 100.0));
    }

    #[test]
    fn an_edge_held_free_takes_no_room() {
        assert_eq!(
            fit(&[reach(1.0, None, Some(-50.0))], 0.0, 100.0),
            (0.0, 100.0)
        );
        assert_eq!(
            fit(&[reach(1.0, Some(500.0), Some(4.0))], 0.0, 100.0),
            (0.0, 100.0)
        );
        assert_eq!(fit(&[reach(1.0, None, Some(4.0))], 0.0, 100.0), (0.0, 96.0));
    }
}
