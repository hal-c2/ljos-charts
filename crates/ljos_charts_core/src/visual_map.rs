//! The visualMap: a value range mapped onto a run of colours, which a
//! heatmap's cells read, and the control that shows that mapping: a bar
//! whose handles narrow the range (continuous), or a list of pieces each
//! switched on and off (piecewise). Values a map leaves out are not drawn.
//!
//! Ported from ECharts `src/component/visualMap/VisualMapModel.ts`
//! (`formatValueText`, `inactiveColor`), `ContinuousModel.ts` (the
//! defaults: `min` 0, `max` 200, a 20×140 bar at the bottom left,
//! `inRange.color` the theme's gradient colours, `range`),
//! `PiecewiseModel.ts` (the pieces from `splitNumber` or `pieces`, their
//! texts, and which are selected), `ContinuousView.ts` (the bar, its
//! gradient, its end texts, the handles and their labels), `PiecewiseView.ts`
//! (the items, their order and a click on one), `helper.ts`
//! (`getItemAlign`), `src/visual/VisualMapping.ts` (`findPieceIndex` and
//! the piecewise normalizer), `src/component/helper/sliderMove.ts`,
//! `src/util/number.ts` (`reformIntervals`) and `src/util/layout.ts`
//! (`box`), with ZRender `src/tool/color.ts` (`fastLerp` over the stops).
//! Pieces by category (`categories`), `inverse` and the hover indicator are
//! not ported.

use std::collections::BTreeSet;

use crate::color::Color;
use crate::model::{Ctx, Layout, VisualArea, VisualBar, VisualPart, VisualShown};
use crate::number::{parse_percent, to_fixed};
use crate::option::{at, color, flag, list, num, text};
use crate::scene::{Align, Baseline, Fill, Point, Rect, Scene, Stop, Stroke, Text};
use serde_json::Value;

/// A piece of a piecewise map.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// What its selection is kept under: its place in `pieces`, or in the
    /// `splitNumber` steps from low to high.
    pub key: usize,
    pub interval: [f64; 2],
    /// Whether each end belongs to the piece.
    pub close: [bool; 2],
    /// The one value it holds, which wins over any interval.
    pub value: Option<f64>,
    pub text: String,
    pub color: Option<Color>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Continuous {
        range: [f64; 2],
    },
    Pieces {
        pieces: Vec<Piece>,
        selected: BTreeSet<usize>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub min: f64,
    pub max: f64,
    pub stops: Vec<Color>,
    pub kind: Kind,
    /// The dimension of an item it reads: the one a heatmap is told its
    /// values are in, else the last.
    pub dimension: Option<usize>,
}

impl Map {
    /// The colour of `v`, or none when it is out of range or in a piece
    /// switched off.
    pub fn color(&self, v: f64) -> Option<Color> {
        if !v.is_finite() {
            return None;
        }
        match &self.kind {
            Kind::Continuous { range } => {
                let (lo, hi) = (self.min.min(self.max), self.max.max(self.min));
                if v < lo || v > hi || v < range[0] || v > range[1] {
                    return None;
                }
                Some(lerp(&self.stops, self.t(v)))
            }
            Kind::Pieces { pieces, selected } => {
                let i = find_piece(v, pieces)?;
                selected
                    .contains(&pieces[i].key)
                    .then(|| self.piece_color(i))
            }
        }
    }

    /// How far `v` is from `min` to `max`.
    fn t(&self, v: f64) -> f64 {
        let span = self.max - self.min;
        if span == 0.0 {
            1.0
        } else {
            (v - self.min) / span
        }
    }

    /// Piece `i`'s own colour, else its place among the pieces along the
    /// stops.
    fn piece_color(&self, i: usize) -> Color {
        let Kind::Pieces { pieces, .. } = &self.kind else {
            return lerp(&self.stops, 0.0);
        };
        pieces[i].color.unwrap_or_else(|| {
            let n = pieces.len();
            let t = if n <= 1 {
                0.5
            } else {
                i as f64 / (n - 1) as f64
            };
            lerp(&self.stops, t)
        })
    }
}

fn lerp(stops: &[Color], t: f64) -> Color {
    match stops.len() {
        0 => Color::BLACK,
        1 => stops[0],
        n => {
            let v = t.clamp(0.0, 1.0) * (n - 1) as f64;
            let (i, j) = (v.floor() as usize, v.ceil() as usize);
            stops[i].lerp(stops[j], (v - i as f64) as f32)
        }
    }
}

/// `findPieceIndex`: a piece holding exactly `v` first, else the first
/// whose interval does.
fn find_piece(v: f64, pieces: &[Piece]) -> Option<usize> {
    if let Some(i) = pieces.iter().position(|p| p.value == Some(v)) {
        return Some(i);
    }
    let le = |close: bool, a: f64, b: f64| if close { a <= b } else { a < b };
    pieces.iter().position(|p| {
        let ([lo, hi], [c0, c1]) = (p.interval, p.close);
        if lo == f64::NEG_INFINITY {
            le(c1, v, hi)
        } else if hi == f64::INFINITY {
            le(c0, lo, v)
        } else {
            le(c0, lo, v) && le(c1, v, hi)
        }
    })
}

/// `reformIntervals`: the pieces from low to high, each starting where
/// the one before ends, and those left empty taken out.
fn reform(list: &mut Vec<Piece>) {
    fn less(a: &Piece, b: &Piece, lg: usize) -> bool {
        let (ca, cb) = (a.close[lg] as i32, b.close[lg] as i32);
        a.interval[lg] < b.interval[lg]
            || (a.interval[lg] == b.interval[lg]
                && (ca - cb == if lg == 0 { 1 } else { -1 } || (lg == 0 && less(a, b, 1))))
    }
    list.sort_by(|a, b| {
        if less(a, b, 0) {
            std::cmp::Ordering::Less
        } else if less(b, a, 0) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let (mut curr, mut curr_close) = (f64::NEG_INFINITY, true);
    let mut i = 0;
    while i < list.len() {
        let p = &mut list[i];
        for lg in 0..2 {
            if p.interval[lg] <= curr {
                p.interval[lg] = curr;
                p.close[lg] = if lg == 0 { !curr_close } else { true };
            }
            curr = p.interval[lg];
            curr_close = p.close[lg];
        }
        if p.interval[0] == p.interval[1] && !(p.close[0] && p.close[1]) {
            list.remove(i);
        } else {
            i += 1;
        }
    }
}

/// `formatValueText`: a value, or an interval with an open end written
/// with `edges`, to `precision` decimals, or through a `{value}`
/// `{value2}` formatter.
fn format_value(vm: &Value, v: &[f64], precision: usize, edges: [&str; 2]) -> String {
    let fixed = |v: f64| {
        if v == f64::NEG_INFINITY {
            "min".to_owned()
        } else if v == f64::INFINITY {
            "max".to_owned()
        } else {
            to_fixed(v, precision.min(20))
        }
    };
    let texts: Vec<String> = v.iter().map(|&v| fixed(v)).collect();
    if let Some(f) = text(vm, "formatter") {
        let (a, b) = (&texts[0], texts.get(1).unwrap_or(&texts[0]));
        return f.replace("{value}", a).replace("{value2}", b);
    }
    match v {
        [lo, _] if *lo == f64::NEG_INFINITY => format!("{} {}", edges[0], texts[1]),
        [_, hi] if *hi == f64::INFINITY => format!("{} {}", edges[1], texts[0]),
        [_, _] => format!("{} - {}", texts[0], texts[1]),
        _ => texts[0].clone(),
    }
}

/// The pieces of `splitNumber` equal steps over `[min, max]`, and the
/// precision their texts are written to.
fn split_pieces(vm: &Value, min: f64, max: f64) -> (Vec<Piece>, usize) {
    let split = num(vm, "splitNumber").unwrap_or(5.0).trunc().max(1.0);
    let mut precision = num(vm, "precision").unwrap_or(0.0).clamp(0.0, 20.0) as usize;
    let mut step = (max - min) / split;
    while to_fixed(step, precision).parse::<f64>().ok() != Some(step) && precision < 5 {
        precision += 1;
    }
    step = to_fixed(step, precision).parse().unwrap_or(step);
    let piece = |interval, close| Piece {
        key: 0,
        interval,
        close,
        value: None,
        text: String::new(),
        color: None,
    };
    let mut out = Vec::new();
    if flag(vm, "minOpen") == Some(true) {
        out.push(piece([f64::NEG_INFINITY, min], [false, false]));
    }
    let (n, mut curr) = (split as usize, min);
    for i in 0..n {
        let hi = if i == n - 1 { max } else { curr + step };
        out.push(piece([curr, hi], [true, true]));
        curr += step;
    }
    if flag(vm, "maxOpen") == Some(true) {
        out.push(piece([max, f64::INFINITY], [false, false]));
    }
    reform(&mut out);
    for (i, p) in out.iter_mut().enumerate() {
        p.key = i;
        p.text = format_value(vm, &p.interval, precision, ["<", ">"]);
    }
    (out, precision)
}

/// The pieces `pieces` lists: `{ value }`, or bounds from `gte`, `gt`,
/// `min` and `lte`, `lt`, `max`, each with its `label` and `color`.
fn listed_pieces(vm: &Value, items: &[Value]) -> Vec<Piece> {
    let precision = num(vm, "precision").unwrap_or(0.0).clamp(0.0, 20.0) as usize;
    let mut out: Vec<Piece> = items
        .iter()
        .enumerate()
        .map(|(key, item)| {
            let mut p = Piece {
                key,
                interval: [f64::NEG_INFINITY, f64::INFINITY],
                close: [false, false],
                value: None,
                text: text(item, "label").unwrap_or("").to_owned(),
                color: color(item, "color"),
            };
            let value = match item {
                Value::Object(o) => o.get("value").and_then(Value::as_f64),
                v => v.as_f64(),
            };
            if let Some(v) = value {
                p.value = Some(v);
                p.interval = [v, v];
                p.close = [true, true];
                return p;
            }
            let mut min_max = [false, false];
            for lg in 0..2 {
                let names = [["gte", "gt", "min"], ["lte", "lt", "max"]][lg];
                // Each name tried in turn sets the end's closeness, even
                // when it is not there, as ECharts' loop does.
                let mut found = None;
                for (i, name) in names.iter().enumerate() {
                    p.close[lg] = [true, false, true][i];
                    min_max[lg] = i == 2;
                    if let Some(v) = num(item, name) {
                        found = Some(v);
                        break;
                    }
                }
                p.interval[lg] = found.unwrap_or([f64::NEG_INFINITY, f64::INFINITY][lg]);
            }
            if min_max[0] && p.interval[1] == f64::INFINITY {
                p.close[0] = false;
            }
            if min_max[1] && p.interval[0] == f64::NEG_INFINITY {
                p.close[1] = false;
            }
            if p.interval[0] == p.interval[1] && p.close[0] && p.close[1] {
                p.value = Some(p.interval[0]);
            }
            p
        })
        .collect();
    reform(&mut out);
    for p in &mut out {
        if p.text.is_empty() {
            let edges = [
                ["<", "≤"][p.close[1] as usize],
                [">", "≥"][p.close[0] as usize],
            ];
            p.text = match p.value {
                Some(v) => format_value(vm, &[v], precision, edges),
                None => format_value(vm, &p.interval, precision, edges),
            };
        }
    }
    out
}

/// How a piecewise map lets its pieces be chosen (`selectedMode`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelectedMode {
    None,
    Single,
    Multiple,
}

pub fn selected_mode(vm: &Value) -> SelectedMode {
    match vm.get("selectedMode") {
        Some(Value::Bool(false)) => SelectedMode::None,
        Some(Value::Bool(true)) => SelectedMode::Single,
        Some(Value::String(s)) if s == "single" => SelectedMode::Single,
        // A declared element writes `false` as a word.
        Some(Value::String(s)) if s == "none" || s == "false" => SelectedMode::None,
        _ => SelectedMode::Multiple,
    }
}

/// The visualMaps of the option, by index, with whether each is piecewise
/// (`typeDefaulter`: so when it gives pieces, steps or categories).
fn maps<'a>(ctx: &Ctx<'a>) -> Vec<(usize, &'a Value, bool)> {
    list(ctx.option, "visualMap")
        .into_iter()
        .enumerate()
        .map(|(i, vm)| {
            let piecewise = match text(vm, "type") {
                Some(t) => t == "piecewise",
                None => ["pieces", "splitNumber", "categories"]
                    .iter()
                    .any(|k| vm.get(*k).is_some_and(|v| !v.is_null())),
            };
            (i, vm, piecewise)
        })
        .collect()
}

fn of(ctx: &Ctx, index: usize, vm: &Value, piecewise: bool) -> Option<Map> {
    let stops: Vec<Color> = match at(vm, "inRange.color") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str().and_then(Color::parse))
            .collect(),
        Some(Value::String(s)) => Color::parse(s).into_iter().collect(),
        _ => Vec::new(),
    };
    let stops = if stops.is_empty() {
        // `gradientColor`: the first palette colour, lightened to 90 %, then itself.
        let c = ctx.theme.series_color(0);
        vec![c.lerp(Color::WHITE, 0.75), c]
    } else {
        stops
    };
    let (min, max) = (
        num(vm, "min").unwrap_or(0.0),
        num(vm, "max").unwrap_or(200.0),
    );
    let view = ctx.visual.get(&index);
    let kind = if piecewise {
        let pieces = match vm.get("pieces") {
            Some(Value::Array(a)) if !a.is_empty() => listed_pieces(vm, a),
            // Pieces by category are not ported: such a map colours nothing.
            _ if vm.get("categories").is_some_and(|c| !c.is_null()) => return None,
            _ => split_pieces(vm, min, max).0,
        };
        let selected = match view.and_then(|v| v.selected.clone()) {
            Some(s) => s,
            None => {
                // Pieces `selected` leaves out are on; `single` keeps the first.
                let given = vm.get("selected");
                let mut on: BTreeSet<usize> = pieces
                    .iter()
                    .filter(|p| {
                        given
                            .and_then(|g| g.get(p.key.to_string()))
                            .and_then(Value::as_bool)
                            != Some(false)
                    })
                    .map(|p| p.key)
                    .collect();
                if selected_mode(vm) == SelectedMode::Single
                    && let Some(first) = pieces.iter().map(|p| p.key).find(|k| on.contains(k))
                {
                    on = BTreeSet::from([first]);
                }
                on
            }
        };
        Kind::Pieces { pieces, selected }
    } else {
        let given = match vm.get("range") {
            Some(Value::Array(a)) if a.len() == 2 => match (a[0].as_f64(), a[1].as_f64()) {
                (Some(a), Some(b)) => Some([a.min(b).max(min), a.max(b).min(max)]),
                _ => None,
            },
            _ => None,
        };
        let range = view.and_then(|v| v.range).or(given).unwrap_or([min, max]);
        Kind::Continuous { range }
    };
    Some(Map {
        min,
        max,
        stops,
        kind,
        dimension: num(vm, "dimension")
            .filter(|d| *d >= 0.0)
            .map(|d| d as usize),
    })
}

/// The visualMap that covers series `index`: the first naming it in
/// `seriesIndex`, or naming no series at all.
pub fn for_series(ctx: &Ctx, index: usize) -> Option<Map> {
    maps(ctx)
        .into_iter()
        .find(|(_, vm, _)| match vm.get("seriesIndex") {
            Some(Value::Array(a)) => a.iter().any(|v| v.as_u64() == Some(index as u64)),
            Some(v) if v.is_number() => v.as_u64() == Some(index as u64),
            _ => true,
        })
        .and_then(|(i, vm, pw)| of(ctx, i, vm, pw))
}

/// `sliderMove`: moves end `handle` (or both, for `None`) of `ends` by
/// `delta`, kept in `extent`; with `min_span` the ends push each other
/// rather than cross.
pub fn slider_move(
    delta: f64,
    ends: &mut [f64; 2],
    extent: [f64; 2],
    handle: Option<usize>,
    min_span: Option<f64>,
    max_span: Option<f64>,
) {
    let restrict = |v: f64, e: [f64; 2]| v.max(e[0]).min(e[1]);
    let extent_span = extent[1] - extent[0];
    let mut min_span = min_span.map(|m| restrict(m, [0.0, extent_span]));
    let mut max_span = max_span.map(|m| m.max(min_span.unwrap_or(0.0)));
    let handle = match handle {
        Some(h) => h,
        None => {
            let span = restrict((ends[1] - ends[0]).abs(), [0.0, extent_span]);
            let span = restrict(
                span,
                [
                    min_span.unwrap_or(f64::NEG_INFINITY),
                    max_span.unwrap_or(f64::INFINITY),
                ],
            );
            min_span = Some(span);
            max_span = Some(span);
            0
        }
    };
    ends[0] = restrict(ends[0], extent);
    ends[1] = restrict(ends[1], extent);
    let sign = |ends: &[f64; 2]| {
        let d = ends[handle] - ends[1 - handle];
        let s = if d > 0.0 {
            -1.0
        } else if d < 0.0 {
            1.0
        } else if handle == 1 {
            -1.0
        } else {
            1.0
        };
        (d.abs(), s)
    };
    let (_, original) = sign(ends);
    ends[handle] += delta;
    let mut real = extent;
    if original < 0.0 {
        real[0] += min_span.unwrap_or(0.0);
    } else {
        real[1] -= min_span.unwrap_or(0.0);
    }
    ends[handle] = restrict(ends[handle], real);
    let (span, now) = sign(ends);
    if let Some(m) = min_span
        && (now != original || span < m)
    {
        ends[1 - handle] = ends[handle] + original * m;
    }
    let (span, now) = sign(ends);
    if let Some(m) = max_span
        && span > m
    {
        ends[1 - handle] = ends[handle] + now * m;
    }
}

/// Where a visualMap sits: its own `left`/`top`/`right`/`bottom` over the
/// bottom left corner.
fn place(vm: &Value, inner: Rect, size: (f64, f64)) -> Rect {
    let mut o = serde_json::json!({ "left": 0, "bottom": 0 });
    for k in ["left", "top", "right", "bottom"] {
        if let Some(v) = vm.get(k) {
            o[k] = v.clone();
            if (k == "right" && vm.get("left").is_none())
                || (k == "top" && vm.get("bottom").is_none())
            {
                o[if k == "right" { "left" } else { "bottom" }] = Value::Null;
            }
        }
    }
    crate::layout::place(&o, inner, size)
}

/// `getItemAlign`: which way the labels go from the bar or the items,
/// towards the middle of the chart unless `align` says.
fn item_align(ctx: &Ctx, vm: &Value, inner: Rect, w: f64, horizontal: bool) -> &'static str {
    match text(vm, "align") {
        Some("left") => return "left",
        Some("right") => return "right",
        Some("top") => return "top",
        Some("bottom") => return "bottom",
        _ => {}
    }
    if horizontal {
        let b = place(vm, inner, (10.0, w));
        if b.y + w / 2.0 < ctx.size.1 / 2.0 {
            "top"
        } else {
            "bottom"
        }
    } else {
        let b = place(vm, inner, (w, 10.0));
        if b.x + w / 2.0 < ctx.size.0 / 2.0 {
            "left"
        } else {
            "right"
        }
    }
}

/// Grows a box to hold another.
fn grow(b: &mut [f64; 4], x0: f64, y0: f64, x1: f64, y1: f64) {
    b[0] = b[0].min(x0);
    b[1] = b[1].min(y0);
    b[2] = b[2].max(x1);
    b[3] = b[3].max(y1);
}

struct Common<'a> {
    vm: &'a Value,
    size: f64,
    gap: f64,
    inner: Rect,
    texts: Vec<String>,
    col: Color,
    inactive: Color,
}

impl Common<'_> {
    fn text(&self, at: Point, t: &str, align: Align, baseline: Baseline) -> Text {
        Text {
            at,
            text: t.to_owned(),
            size: self.size as f32,
            color: self.col,
            align,
            baseline,
            bold: false,
            rotate: 0.0,
        }
    }
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect) {
    for (index, vm, piecewise) in maps(ctx) {
        if !crate::option::shown(vm) {
            continue;
        }
        let Some(map) = of(ctx, index, vm, piecewise) else {
            continue;
        };
        let padding = num(vm, "padding").unwrap_or(15.0);
        let c = Common {
            vm,
            size: ctx.font(at(vm, "textStyle"), ctx.theme.font_size) as f64,
            gap: num(vm, "textGap").unwrap_or(10.0),
            inner: Rect::new(
                area.x + padding,
                area.y + padding,
                (area.w - 2.0 * padding).max(0.0),
                (area.h - 2.0 * padding).max(0.0),
            ),
            texts: match vm.get("text") {
                Some(Value::Array(a)) if a.len() == 2 => a
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| v.to_string())
                    })
                    .collect(),
                _ => Vec::new(),
            },
            col: color(vm, "textStyle.color").unwrap_or(ctx.theme.axis_label),
            // `tokens.color.disabled`.
            inactive: color(vm, "inactiveColor").unwrap_or(Color::from_u8(0xcf, 0xd2, 0xd7, 1.0)),
        };
        match &map.kind {
            Kind::Continuous { range } => bar(ctx, scene, out, index, &c, &map, *range),
            Kind::Pieces { pieces, selected } => {
                items(ctx, scene, out, index, &c, &map, pieces, selected)
            }
        }
    }
}

/// A continuous map: the bar from `min` to `max`, the part outside the
/// range in the inactive colour, and with `calculable` a handle at each
/// end of the range, labelled with its value.
fn bar(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    index: usize,
    c: &Common,
    map: &Map,
    range: [f64; 2],
) {
    let vm = c.vm;
    let w = num(vm, "itemWidth").unwrap_or(20.0);
    let h = num(vm, "itemHeight").unwrap_or(140.0);
    let horizontal = text(vm, "orient") == Some("horizontal");
    let (bw, bh) = if horizontal { (h, w) } else { (w, h) };
    let calculable = flag(vm, "calculable") == Some(true);
    let precision = num(vm, "precision").unwrap_or(0.0).clamp(0.0, 20.0) as usize;
    let label = |v: f64| format_value(vm, &[v], precision, ["<", ">"]);
    let handle = vm
        .get("handleSize")
        .and_then(|v| parse_percent(v, w))
        .unwrap_or(w * 1.2);
    // The handle icon's path is 29 by 7.
    let thick = handle * 7.0 / 29.0;
    let align = item_align(ctx, vm, c.inner, w, horizontal);
    let has_text = c.texts.len() == 2;
    let wide = |t: &str| ctx.measure.width(t, c.size as f32, false);
    // The box about the bar, from its top left corner.
    let mut b = [0.0, 0.0, bw, bh];
    if has_text {
        if horizontal {
            grow(
                &mut b,
                -(wide(&c.texts[1]) + c.gap),
                0.0,
                bw + wide(&c.texts[0]) + c.gap,
                bh,
            );
        } else {
            let extra = c.size + c.gap;
            grow(&mut b, 0.0, -extra, bw, bh + extra);
        }
    }
    if calculable {
        // Sized for the labels at the ends of the whole extent, so that the
        // map stays put while a handle moves.
        let lw = wide(&label(map.min)).max(wide(&label(map.max)));
        let half = c.size / 2.0;
        if horizontal {
            let mid = bh / 2.0;
            if align == "top" {
                grow(
                    &mut b,
                    -lw / 2.0,
                    mid - handle / 2.0,
                    bw + lw / 2.0,
                    mid + handle + half,
                );
            } else {
                grow(
                    &mut b,
                    -lw / 2.0,
                    mid - handle - half,
                    bw + lw / 2.0,
                    mid + handle / 2.0,
                );
            }
        } else {
            let mid = bw / 2.0;
            if align == "right" {
                grow(
                    &mut b,
                    mid - handle - lw,
                    -half,
                    mid + handle / 2.0,
                    bh + half,
                );
            } else {
                grow(
                    &mut b,
                    mid - handle / 2.0,
                    -half,
                    mid + handle + lw,
                    bh + half,
                );
            }
        }
    }
    let at = place(vm, c.inner, (b[2] - b[0], b[3] - b[1]));
    let bar = Rect::new(at.x - b[0], at.y - b[1], bw, bh);
    let t = |v: f64| map.t(v).clamp(0.0, 1.0);
    // The high end at the top (or the right), as ContinuousView flips it.
    let along = |r: Rect| {
        if horizontal {
            (Point::new(r.x, r.y), Point::new(r.x + r.w, r.y))
        } else {
            (Point::new(r.x, r.y + r.h), Point::new(r.x, r.y))
        }
    };
    let gradient = |r: Rect, t0: f64, t1: f64| {
        let (start, end) = along(r);
        let stops = (0..=20)
            .map(|i| {
                let k = i as f64 / 20.0;
                Stop {
                    offset: k as f32,
                    color: lerp(&map.stops, t0 + (t1 - t0) * k),
                }
            })
            .collect();
        Fill::Linear { start, end, stops }
    };
    let (t0, t1) = (t(range[0]), t(range[1]));
    let inside = if horizontal {
        Rect::new(bar.x + t0 * bar.w, bar.y, (t1 - t0) * bar.w, bar.h)
    } else {
        Rect::new(bar.x, bar.bottom() - t1 * bar.h, bar.w, (t1 - t0) * bar.h)
    };
    if t0 <= 0.0 && t1 >= 1.0 {
        scene.rounded(bar, 3.0, Some(gradient(bar, 0.0, 1.0)), None);
    } else {
        scene.rounded(bar, 3.0, Some(Fill::Solid(c.inactive)), None);
        if inside.w > 0.0 && inside.h > 0.0 {
            scene.rounded(inside, 0.0, Some(gradient(inside, t0, t1)), None);
        }
    }
    if has_text {
        if horizontal {
            let y = bar.y + bar.h / 2.0;
            scene.text(c.text(
                Point::new(bar.x - c.gap, y),
                &c.texts[1],
                Align::Right,
                Baseline::Middle,
            ));
            scene.text(c.text(
                Point::new(bar.x + bar.w + c.gap, y),
                &c.texts[0],
                Align::Left,
                Baseline::Middle,
            ));
        } else {
            let x = bar.x + bar.w / 2.0;
            scene.text(c.text(
                Point::new(x, bar.y - c.gap),
                &c.texts[0],
                Align::Center,
                Baseline::Bottom,
            ));
            scene.text(c.text(
                Point::new(x, bar.y + bar.h + c.gap),
                &c.texts[1],
                Align::Center,
                Baseline::Top,
            ));
        }
    }
    out.visual_maps.push(VisualShown {
        index,
        range: Some(range),
        pieces: Vec::new(),
    });
    if !calculable {
        return;
    }
    let vbar = VisualBar {
        bar,
        min: map.min,
        max: map.max,
        horizontal,
        realtime: flag(vm, "realtime") != Some(false),
    };
    out.visual.push(VisualArea {
        index,
        rect: inside,
        part: VisualPart::Range(vbar),
    });
    let border = Stroke {
        color: color(vm, "handleStyle.borderColor").unwrap_or(Color::WHITE),
        // The border is drawn under the fill, at twice its width.
        width: 2.0 * num(vm, "handleStyle.borderWidth").unwrap_or(1.0),
    };
    for (end, v) in range.into_iter().enumerate() {
        let k = t(v);
        let fill = lerp(&map.stops, k);
        let (thumb, at, align, baseline) = if horizontal {
            let x = bar.x + k * bar.w;
            let mid = bar.y + bar.h / 2.0;
            let side = if align == "top" { 1.0 } else { -1.0 };
            (
                Rect::new(x - thick / 2.0, mid - handle / 2.0, thick, handle),
                Point::new(x, mid + side * handle),
                Align::Center,
                Baseline::Middle,
            )
        } else {
            let y = bar.bottom() - k * bar.h;
            let mid = bar.x + bar.w / 2.0;
            let (side, a) = if align == "right" {
                (-1.0, Align::Right)
            } else {
                (1.0, Align::Left)
            };
            (
                Rect::new(mid - handle / 2.0, y - thick / 2.0, handle, thick),
                Point::new(mid + side * handle, y),
                a,
                Baseline::Middle,
            )
        };
        scene.rounded(thumb, thick / 2.0, None, Some(border));
        scene.rounded(thumb, thick / 2.0, Some(Fill::Solid(fill)), None);
        let words = label(v);
        let lw = wide(&words);
        let x = match align {
            Align::Left => at.x,
            Align::Right => at.x - lw,
            _ => at.x - lw / 2.0,
        };
        let label_rect = Rect::new(x, at.y - c.size / 2.0, lw, c.size);
        scene.text(c.text(at, &words, align, baseline));
        for rect in [label_rect, thumb] {
            out.visual.push(VisualArea {
                index,
                rect,
                part: VisualPart::Handle(end, vbar),
            });
        }
    }
}

/// One thing in a piecewise map's list: a piece or an end text.
enum Item {
    Piece(usize),
    Ends(String),
}

/// A piecewise map: a symbol per piece in its colour (the inactive one
/// when switched off) beside its text, from high at the top, or from low
/// at the left.
#[allow(clippy::too_many_arguments)]
fn items(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    index: usize,
    c: &Common,
    map: &Map,
    pieces: &[Piece],
    selected: &BTreeSet<usize>,
) {
    let vm = c.vm;
    let (iw, ih) = (
        num(vm, "itemWidth").unwrap_or(20.0),
        num(vm, "itemHeight").unwrap_or(14.0),
    );
    let item_gap = num(vm, "itemGap").unwrap_or(10.0);
    let horizontal = text(vm, "orient") == Some("horizontal");
    let has_text = c.texts.len() == 2;
    let show_label = flag(vm, "showLabel").unwrap_or(!has_text);
    let align = if horizontal {
        match text(vm, "align") {
            Some("right") => "right",
            _ => "left",
        }
    } else {
        item_align(ctx, vm, c.inner, iw, false)
    };
    let mut list: Vec<Item> = (0..pieces.len()).map(Item::Piece).collect();
    let mut ends = c.texts.clone();
    if horizontal {
        // The texts name the high end first.
        ends.reverse();
    } else {
        list.reverse();
    }
    if has_text {
        list.insert(0, Item::Ends(ends[0].clone()));
        list.push(Item::Ends(ends[1].clone()));
    }
    let wide = |t: &str| ctx.measure.width(t, c.size as f32, false);
    let half = c.size / 2.0;
    // Each item's box about its own origin.
    let boxes: Vec<[f64; 4]> = list
        .iter()
        .map(|it| match it {
            Item::Piece(i) => {
                let mut b = [0.0, 0.0, iw, ih];
                if show_label {
                    let tw = wide(&pieces[*i].text);
                    let x = if align == "right" {
                        -c.gap - tw
                    } else {
                        iw + c.gap
                    };
                    grow(&mut b, x, ih / 2.0 - half, x + tw, ih / 2.0 + half);
                }
                b
            }
            Item::Ends(t) => {
                let tw = wide(t);
                let x = match (show_label, align) {
                    (false, _) => iw / 2.0 - tw / 2.0,
                    (true, "right") => iw - tw,
                    _ => 0.0,
                };
                [x, ih / 2.0 - half, x + tw, ih / 2.0 + half]
            }
        })
        .collect();
    // `layout.box`: each item placed after the last, `itemGap` apart.
    let mut origins = Vec::with_capacity(boxes.len());
    let (mut x, mut y) = (0.0, 0.0);
    for (k, b) in boxes.iter().enumerate() {
        origins.push((x, y));
        let next = boxes.get(k + 1);
        if horizontal {
            x += b[2] - b[0] + next.map_or(0.0, |n| b[0] - n[0]) + item_gap;
        } else {
            y += b[3] - b[1] + next.map_or(0.0, |n| b[1] - n[1]) + item_gap;
        }
    }
    let mut all = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for (b, (ox, oy)) in boxes.iter().zip(&origins) {
        grow(&mut all, ox + b[0], oy + b[1], ox + b[2], oy + b[3]);
    }
    if !all[0].is_finite() {
        return;
    }
    let at = place(vm, c.inner, (all[2] - all[0], all[3] - all[1]));
    let (dx, dy) = (at.x - all[0], at.y - all[1]);
    let mode = selected_mode(vm);
    for ((it, b), (ox, oy)) in list.iter().zip(&boxes).zip(&origins) {
        let (ox, oy) = (ox + dx, oy + dy);
        match it {
            Item::Piece(i) => {
                let p = &pieces[*i];
                let on = selected.contains(&p.key);
                let fill = if on { map.piece_color(*i) } else { c.inactive };
                let symbol = Rect::new(ox, oy, iw, ih);
                scene.rounded(symbol, iw.min(ih) / 4.0, Some(Fill::Solid(fill)), None);
                if show_label {
                    let (x, a) = if align == "right" {
                        (ox - c.gap, Align::Right)
                    } else {
                        (ox + iw + c.gap, Align::Left)
                    };
                    let mut t = c.text(Point::new(x, oy + ih / 2.0), &p.text, a, Baseline::Middle);
                    if !on {
                        t.color = t.color.faded(0.5);
                    }
                    scene.text(t);
                }
                if mode != SelectedMode::None {
                    out.visual.push(VisualArea {
                        index,
                        rect: Rect::new(ox + b[0], oy + b[1], b[2] - b[0], b[3] - b[1]),
                        part: VisualPart::Piece(p.key),
                    });
                }
            }
            Item::Ends(t) => {
                let (x, a) = match (show_label, align) {
                    (false, _) => (ox + iw / 2.0, Align::Center),
                    (true, "right") => (ox + iw, Align::Right),
                    _ => (ox, Align::Left),
                };
                scene.text(c.text(Point::new(x, oy + ih / 2.0), t, a, Baseline::Middle));
            }
        }
    }
    out.visual_maps.push(VisualShown {
        index,
        range: None,
        pieces: pieces
            .iter()
            .map(|p| (p.key, p.text.clone(), selected.contains(&p.key)))
            .collect(),
    });
}

/// The pieces switched on after a click on piece `key`: in `single` mode
/// that one alone, else it switches.
pub fn click_piece(mode: SelectedMode, selected: &BTreeSet<usize>, key: usize) -> BTreeSet<usize> {
    match mode {
        SelectedMode::None => selected.clone(),
        SelectedMode::Single => BTreeSet::from([key]),
        SelectedMode::Multiple => {
            let mut s = selected.clone();
            if !s.remove(&key) {
                s.insert(key);
            }
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces_of(vm: Value) -> Vec<(String, [f64; 2], [bool; 2])> {
        let items = vm["pieces"].as_array().cloned();
        let ps = match items {
            Some(a) => listed_pieces(&vm, &a),
            None => {
                split_pieces(
                    &vm,
                    num(&vm, "min").unwrap_or(0.0),
                    num(&vm, "max").unwrap_or(200.0),
                )
                .0
            }
        };
        ps.into_iter()
            .map(|p| (p.text, p.interval, p.close))
            .collect()
    }

    #[test]
    fn split_number_cuts_the_extent_into_equal_steps() {
        let p = pieces_of(serde_json::json!({ "min": 0, "max": 10, "splitNumber": 4 }));
        let texts: Vec<&str> = p.iter().map(|p| p.0.as_str()).collect();
        // A step of 2.5 needs a decimal.
        assert_eq!(texts, ["0.0 - 2.5", "2.5 - 5.0", "5.0 - 7.5", "7.5 - 10.0"]);
        // Each piece starts where the one before ends, which it leaves out.
        assert_eq!(p[1].1, [2.5, 5.0]);
        assert_eq!(p[1].2, [false, true]);
        assert_eq!(p[0].2, [true, true]);
    }

    #[test]
    fn open_ends_hold_what_is_beyond_the_extent() {
        let p = pieces_of(serde_json::json!({
            "min": 0, "max": 100, "splitNumber": 2, "minOpen": true, "maxOpen": true
        }));
        let texts: Vec<&str> = p.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(texts, ["< 0", "0 - 50", "50 - 100", "> 100"]);
    }

    #[test]
    fn listed_pieces_are_sorted_and_written_with_their_bounds() {
        let p = pieces_of(serde_json::json!({ "pieces": [
            { "gt": 10 }, { "lte": 0 }, { "gt": 0, "lte": 4, "label": "some" }, { "value": 5 }
        ] }));
        let texts: Vec<&str> = p.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(texts, ["≤ 0", "some", "5", "> 10"]);
    }

    #[test]
    fn a_value_falls_in_its_piece_and_an_exact_one_wins() {
        let vm = serde_json::json!({ "pieces": [{ "gte": 0, "lt": 10 }, { "value": 5 }] });
        let ps = listed_pieces(&vm, vm["pieces"].as_array().unwrap());
        let key = |v| find_piece(v, &ps).map(|i| ps[i].key);
        assert_eq!(key(5.0), Some(1));
        assert_eq!(key(9.9), Some(0));
        // The exact piece is moved to where the interval ends, as
        // reformIntervals does, so the end falls in it.
        assert_eq!(key(10.0), Some(1));
        assert_eq!(key(10.5), None);
        assert_eq!(key(-1.0), None);
    }

    #[test]
    fn handles_push_each_other_rather_than_cross() {
        let mut ends = [20.0, 60.0];
        slider_move(50.0, &mut ends, [0.0, 100.0], Some(0), Some(0.0), None);
        assert_eq!(ends, [70.0, 70.0]);
        let mut ends = [20.0, 60.0];
        slider_move(-50.0, &mut ends, [0.0, 100.0], Some(1), Some(0.0), None);
        assert_eq!(ends, [10.0, 10.0]);
        // Both together keep their span and stop at the end.
        let mut ends = [20.0, 60.0];
        slider_move(70.0, &mut ends, [0.0, 100.0], None, Some(0.0), None);
        assert_eq!(ends, [60.0, 100.0]);
    }
}
