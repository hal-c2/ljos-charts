//! What every part of a chart reads while it is laid out: the option, the
//! theme, which series are shown, the zoom windows and where the animations
//! are; and what it leaves for interaction to find (hit shapes, grids).
//!
//! The series colours follow ECharts `src/model/mixin/palette.ts`; the
//! gradient objects are those of ZRender `src/graphic/LinearGradient.ts` and
//! `RadialGradient.ts`.

use crate::color::Color;
use crate::data::{Datum, Read, SeriesColumns, Shape};
use crate::option::{at, list, num, text};
use crate::scale::{IntervalScale, Scale};
use crate::scene::{Fill, Measure, Point, Rect, Stop};
use crate::theme::Theme;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Where the chart's animations are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anim {
    /// The entrance, 0 (nothing yet) to 1 (all drawn).
    pub reveal: f64,
    /// The change to the last option, 0 (as it was) to 1 (as it is now).
    pub morph: f64,
    /// The person asked for less motion: things fade instead of moving.
    pub reduced: bool,
}

impl Default for Anim {
    fn default() -> Self {
        Self {
            reveal: 1.0,
            morph: 1.0,
            reduced: false,
        }
    }
}

/// The values a chart showed, so a change can move from them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub values: Shown,
    pub extents: HashMap<String, [f64; 2]>,
    /// The scale each held value axis was shown with, which the next
    /// layout keeps while its data stays inside it
    /// ([`IntervalScale::hold`]).
    pub held: HashMap<String, Held>,
}

/// A held axis's scale, and the options it was made nice with: a change to
/// them makes the axis nice again rather than keep a scale they no longer make.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub scale: IntervalScale,
    pub include_zero: bool,
    pub split: u32,
    pub min_interval: Option<f64>,
}

/// Each item's shown values, by series and dimension. Items numbered from
/// 0 up, as a grid's and a pie's are, are kept in a plain list: a map entry
/// per value made a chart of a thousand lines of a thousand points hold
/// three maps of a million entries, most of its memory on the web.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown(HashMap<(usize, usize), Values>);

#[derive(Clone, Debug, Default, PartialEq)]
struct Values {
    /// Item `i`'s value, or [`ABSENT`] for one not shown.
    dense: Vec<f64>,
    /// Items far past the end of `dense`: a tree's, keyed by their path.
    sparse: HashMap<usize, f64>,
}

/// A NaN no arithmetic makes, so an item shown as NaN still counts as shown.
const ABSENT: u64 = 0x7ff8_dead_beef_0001;

/// How far past the end of the list an item may be and still go into it.
const GAP: usize = 64;

impl Shown {
    pub fn insert(&mut self, (series, index, dim): (usize, usize, usize), v: f64) {
        let vals = self.0.entry((series, dim)).or_default();
        // A NaN is kept as the plain one, never as the absent mark.
        let v = if v.is_nan() { f64::NAN } else { v };
        if index < vals.dense.len() {
            vals.dense[index] = v;
        } else if index <= vals.dense.len() + GAP {
            vals.dense.resize(index, f64::from_bits(ABSENT));
            vals.dense.push(v);
        } else {
            vals.sparse.insert(index, v);
        }
    }

    pub fn get(&self, &(series, index, dim): &(usize, usize, usize)) -> Option<&f64> {
        let vals = self.0.get(&(series, dim))?;
        match vals.dense.get(index) {
            Some(v) if v.to_bits() == ABSENT => None,
            Some(v) => Some(v),
            None => vals.sparse.get(&index),
        }
    }

    pub fn contains_key(&self, key: &(usize, usize, usize)) -> bool {
        self.get(key).is_some()
    }
}

/// An axis, as `"x0"` or `"y1"`.
pub type AxisKey = String;

pub struct Ctx<'a> {
    /// The option, with `data` written for a pie or the like that reads it
    /// from a dataset ([`crate::data::Tables`]).
    pub option: &'a Value,
    pub theme: &'a Theme,
    pub measure: &'a dyn Measure,
    pub size: (f64, f64),
    /// Legend names switched off.
    pub hidden: &'a BTreeSet<String>,
    /// Zoom windows, per axis, as percentages.
    pub zoom: &'a BTreeMap<AxisKey, [f64; 2]>,
    /// What each series on a grid reads of its dataset, by series index.
    pub reads: &'a BTreeMap<usize, Read>,
    /// The series handed their values as columns, by index.
    pub columns: &'a BTreeMap<usize, SeriesColumns>,
    pub anim: Anim,
    pub prev: Option<&'a Snapshot>,
    /// The scales the held value axes were last shown with, by axis.
    pub held: &'a HashMap<AxisKey, Held>,
    /// How far from `prev` the values have moved, 0 to 1.
    pub tween: f64,
    pub record: RefCell<Snapshot>,
    pub hover: Option<(usize, usize)>,
    /// What `hover`'s series holds in focus, read once for all that asks.
    pub focus: Option<Focus<'a>>,
    /// The option's `animation`: false shows every change at once, so
    /// nothing is kept to move from.
    pub animation: bool,
    /// What the person has done to each series' own view, by series index.
    pub views: &'a BTreeMap<usize, SeriesView>,
    /// What the person chose on each visualMap, by its index.
    pub visual: &'a BTreeMap<usize, VisualView>,
    /// The name a scroll legend's page starts from, when the person or the
    /// app turned it; else the option's `scrollDataIndex`.
    pub legend_scroll: Option<usize>,
    /// What the option's functions make of labels and tooltips.
    pub formatters: &'a crate::formatter::Formatters,
}

/// What is left of a colour outside the focus (`createBlurDefaultStyle`).
pub const BLURRED: f32 = 0.1;

/// The item under the pointer or the keys, of a series that fades the rest.
#[derive(Clone, Copy, Debug)]
pub struct Focus<'a> {
    series: usize,
    item: usize,
    opt: &'a Value,
    /// Its `emphasis.focus`: what stays with the item.
    on: &'a str,
}

impl<'a> Focus<'a> {
    /// `None` where series `series` asks for no focus. A sunburst has
    /// `descendant` of its own (`SunburstSeries.ts`).
    pub fn of(option: &'a Value, (series, item): (usize, usize)) -> Option<Self> {
        let opt = *list(option, "series").get(series)?;
        let own = (text(opt, "type") == Some("sunburst")).then_some("descendant");
        let on = text(opt, "emphasis.focus")
            .or(own)
            .filter(|f| !f.is_empty() && *f != "none")?;
        Some(Focus {
            series,
            item,
            opt,
            on,
        })
    }
}

/// A node of a tree-shaped series, as the indices of its items in each
/// `children` list from the series' `data` down.
pub type NodePath = Vec<usize>;

/// A stable number for the node at a path, which its tweens are kept under.
pub fn path_key(path: &[usize]) -> usize {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    h.finish() as usize
}

/// What the person has done to one series' view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeriesView {
    /// Treemap and sunburst: the node drilled down to (`treemapRootToNode`,
    /// `sunburstRootToNode`); the root when empty.
    pub root: NodePath,
    /// Treemap: the node zoomed to (`treemapZoomToNode`), which the view
    /// root is laid out around.
    pub target: Option<NodePath>,
    /// Tree: the nodes folded or unfolded, against how the series starts
    /// them (`initialTreeDepth`, an item's `collapsed`).
    pub toggled: BTreeSet<NodePath>,
    /// Graph: the roam's move and scale, `[dx, dy, scale]`.
    pub roam: Option<[f64; 3]>,
    /// Parallel: the brushed interval on each axis, by its dimension, in
    /// the axis' values.
    pub brush: BTreeMap<usize, [f64; 2]>,
}

/// What a click on a part of the chart does to a series' view.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Treemap and sunburst: drill to a node, or back up to it from the
    /// breadcrumb or the piece in the middle.
    RootToNode(NodePath),
    /// Treemap: zoom to a node.
    ZoomToNode(NodePath),
    /// Tree: fold or unfold a node.
    Toggle(NodePath),
}

/// A place that does an [`Action`] when clicked.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionArea {
    pub series: usize,
    pub shape: HitShape,
    pub action: Action,
    /// What the area reads, for one drawn as a control (a breadcrumb's
    /// item), so that it can be found by it.
    pub label: Option<String>,
}

/// Where a series pans and zooms by drag and wheel (`roam`), and how.
#[derive(Clone, Debug, PartialEq)]
pub struct RoamArea {
    pub series: usize,
    /// The series' view as it is drawn now: the wheel and a drag act here.
    pub rect: Rect,
    /// `roam: true`, `"move"` or `"pan"`.
    pub pan: bool,
    /// `roam: true`, `"scale"` or `"zoom"`.
    pub zoom: bool,
    /// `scaleLimit`: how far it zooms out and in.
    pub limit: (f64, f64),
}

/// Where a drag along a parallel axis selects an interval of it
/// (`areaSelect`), and how its places map to the axis' values.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushArea {
    /// The series whose view keeps the system's intervals: the first on it.
    pub series: usize,
    /// The axis' dimension, which the interval is kept by.
    pub dim: usize,
    /// The band about the axis a press starts a brush in.
    pub rect: Rect,
    /// The axis' low end and high end, as drawn.
    pub low: Point,
    pub high: Point,
    pub scale: BrushScale,
}

/// What the person chose on a visualMap, over what its option says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VisualView {
    /// The range a continuous map's handles hold.
    pub range: Option<[f64; 2]>,
    /// The pieces of a piecewise map switched on, by their keys.
    pub selected: Option<BTreeSet<usize>>,
}

/// A place on a visualMap that a press acts on.
#[derive(Clone, Debug, PartialEq)]
pub struct VisualArea {
    /// The visualMap's index in the option's list.
    pub index: usize,
    pub rect: Rect,
    pub part: VisualPart,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VisualPart {
    /// A handle of a continuous bar, 0 at the low end: a drag moves it.
    Handle(usize, VisualBar),
    /// The part of the bar between the handles: a drag moves both.
    Range(VisualBar),
    /// A piece, by its key: a click switches it.
    Piece(usize),
}

/// A continuous bar as drawn, and how a drag along it reads as values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualBar {
    pub bar: Rect,
    pub min: f64,
    pub max: f64,
    pub horizontal: bool,
    /// Tell the range on every step of a drag, not only when it ends.
    pub realtime: bool,
}

impl VisualBar {
    /// The values a move of the pointer by `dx`, `dy` covers along the bar,
    /// up or right towards `max`.
    pub fn delta(&self, dx: f64, dy: f64) -> f64 {
        let span = self.max - self.min;
        if self.horizontal {
            dx / self.bar.w.max(1e-9) * span
        } else {
            -dy / self.bar.h.max(1e-9) * span
        }
    }
}

/// What a visualMap shows selected, for a host or a test to read.
#[derive(Clone, Debug, PartialEq)]
pub struct VisualShown {
    pub index: usize,
    /// A continuous map's range.
    pub range: Option<[f64; 2]>,
    /// A piecewise map's pieces, in their order from low to high: their
    /// keys, texts and whether each is on.
    pub pieces: Vec<(usize, String, bool)>,
}

/// How a place along a parallel axis reads as a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BrushScale {
    /// A value axis from `lo` to `hi`.
    Linear(f64, f64),
    /// A category axis of so many categories, read as their indices.
    Ordinal(usize),
}

impl BrushScale {
    /// The value at `t`, 0 at the low end to 1 at the high end.
    pub fn value(&self, t: f64) -> f64 {
        match *self {
            BrushScale::Linear(lo, hi) => lo + (hi - lo) * t,
            BrushScale::Ordinal(n) => t * n as f64 - 0.5,
        }
    }
}

impl BrushArea {
    /// How far along the axis `p` is, kept to its ends.
    pub fn t(&self, p: Point) -> f64 {
        let (dx, dy) = (self.high.x - self.low.x, self.high.y - self.low.y);
        let len2 = (dx * dx + dy * dy).max(1e-9);
        (((p.x - self.low.x) * dx + (p.y - self.low.y) * dy) / len2).clamp(0.0, 1.0)
    }
}

impl RoamArea {
    /// The series' `roam`, `scaleLimit` and box, as an area; none when it
    /// does not roam.
    pub fn of(series: usize, opt: &Value, rect: Rect) -> Option<RoamArea> {
        let (pan, zoom) = match opt.get("roam") {
            Some(Value::Bool(true)) => (true, true),
            Some(Value::String(s)) => match s.as_str() {
                "move" | "pan" => (true, false),
                "scale" | "zoom" => (false, true),
                _ => (false, false),
            },
            _ => (false, false),
        };
        let limit = (
            crate::option::num(opt, "scaleLimit.min").unwrap_or(0.0),
            crate::option::num(opt, "scaleLimit.max").unwrap_or(f64::INFINITY),
        );
        (pan || zoom).then_some(RoamArea {
            series,
            rect,
            pan,
            zoom,
            limit,
        })
    }
}

impl Ctx<'_> {
    /// The items of series `s` of a grid: its columns, what it reads of a
    /// dataset, else what its option writes.
    pub fn series_data(&self, s: &SeriesRef, shape: Shape) -> Vec<Datum> {
        match (self.columns.get(&s.index), self.reads.get(&s.index)) {
            (Some(c), _) => c.data(shape),
            (_, Some(r)) => r.data(),
            _ => crate::data::series_data(s.opt, shape),
        }
    }

    /// Whether a series of `count` items moves when its values change:
    /// ECharts' `animation` of the chart and of the series, and its
    /// `animationThreshold` (2000), over which a series changes at once.
    pub fn series_animates(&self, series: &Value, count: usize) -> bool {
        self.animation
            && series.get("animation").and_then(Value::as_bool) != Some(false)
            && count as f64
                <= crate::option::num(series, "animationThreshold")
                    .or_else(|| crate::option::num(self.option, "animationThreshold"))
                    .unwrap_or(2000.0)
    }

    /// How the `count` items of a series move when their values change:
    /// [`Self::tween_value_from`], or at once where it does not animate.
    pub fn moves(
        &self,
        series: usize,
        opt: &Value,
        count: usize,
    ) -> impl Fn(usize, usize, f64, Option<f64>) -> f64 {
        let animates = self.series_animates(opt, count);
        move |index, dim, v, start| match animates {
            true => self.tween_value_from(series, index, dim, v, start),
            false => v,
        }
    }

    /// `v`, moved from what the chart showed before as far as `tween` says.
    pub fn tween_value(&self, series: usize, index: usize, dim: usize, v: f64) -> f64 {
        if !self.animation {
            return v;
        }
        self.record
            .borrow_mut()
            .values
            .insert((series, index, dim), v);
        match self.prev.and_then(|p| p.values.get(&(series, index, dim))) {
            Some(&from) if self.tween < 1.0 && from.is_finite() => from + (v - from) * self.tween,
            _ => v,
        }
    }

    /// [`Self::tween_value`] for an item that was not shown before: it
    /// moves from `start` (where its parent was, say) while the chart
    /// changes, rather than standing where it ends.
    pub fn tween_value_from(
        &self,
        series: usize,
        index: usize,
        dim: usize,
        v: f64,
        start: Option<f64>,
    ) -> f64 {
        if !self.animation {
            return v;
        }
        let known = self
            .prev
            .is_some_and(|p| p.values.contains_key(&(series, index, dim)));
        match start {
            Some(from) if !known && self.prev.is_some() && self.tween < 1.0 && from.is_finite() => {
                self.record
                    .borrow_mut()
                    .values
                    .insert((series, index, dim), v);
                from + (v - from) * self.tween
            }
            _ => self.tween_value(series, index, dim, v),
        }
    }

    /// Where the chart showed an item before this change, if it did.
    pub fn shown_before(&self, series: usize, index: usize, dim: usize) -> Option<f64> {
        self.prev?.values.get(&(series, index, dim)).copied()
    }

    pub fn tween_extent(&self, key: &str, e: [f64; 2]) -> [f64; 2] {
        self.record.borrow_mut().extents.insert(key.to_owned(), e);
        match self.prev.and_then(|p| p.extents.get(key)) {
            Some(from) if self.tween < 1.0 => [
                from[0] + (e[0] - from[0]) * self.tween,
                from[1] + (e[1] - from[1]) * self.tween,
            ],
            _ => e,
        }
    }

    /// How far the entrance has drawn a series of `count` items: all of it
    /// where the series does not animate, and under reduced motion, which
    /// fades instead. `reveal` comes eased by the app's animation, so it is
    /// used as it is.
    pub fn grow(&self, series: &Value, count: usize) -> f64 {
        if self.anim.reduced || !self.series_animates(series, count) {
            1.0
        } else {
            self.anim.reveal.clamp(0.0, 1.0)
        }
    }

    /// How strongly series `s` is drawn beside an item under the pointer or
    /// the keys that is another series': `emphasis.focus` fades what shares
    /// its coordinate system, or what `emphasis.blurScope` says
    /// (`blurSeries` in ECharts' `src/util/states.ts`).
    pub fn blur_series(&self, s: &SeriesRef) -> f32 {
        let Some(focus) = self.focus.filter(|f| f.series != s.index) else {
            return 1.0;
        };
        let blurs = match text(focus.opt, "emphasis.blurScope") {
            Some("series") => false,
            Some("global") => true,
            _ => self
                .coordinates(focus.opt)
                .is_some_and(|c| self.coordinates(s.opt) == Some(c)),
        };
        if blurs { BLURRED } else { 1.0 }
    }

    /// How strongly a part of series `s` is drawn beside the series' item
    /// under the pointer or the keys: `lit` says, of the focus' name and
    /// that item's index, whether the focus holds the part.
    pub fn blur_item(&self, s: &SeriesRef, lit: impl FnOnce(&str, usize) -> bool) -> f32 {
        match self.focus {
            Some(f) if f.series == s.index && f.on != "series" && !lit(f.on, f.item) => BLURRED,
            _ => 1.0,
        }
    }

    /// The coordinate system a series is on, which ECharts' blur reaches
    /// across: a grid, a radar or a parallel. The others stand alone.
    fn coordinates(&self, opt: &Value) -> Option<(&'static str, usize)> {
        let index = |o: &Value, key: &str| num(o, key).unwrap_or(0.0) as usize;
        match text(opt, "type").unwrap_or("line") {
            "radar" => Some(("radar", index(opt, "radarIndex"))),
            "parallel" => Some(("parallel", index(opt, "parallelIndex"))),
            "line" | "bar" | "scatter" | "effectScatter" | "candlestick" | "k" | "boxplot"
            | "heatmap" => {
                let axes = list(self.option, "xAxis");
                let axis = axes.get(index(opt, "xAxisIndex"));
                Some(("grid", axis.map_or(0, |a| index(a, "gridIndex"))))
            }
            _ => None,
        }
    }

    /// The opacity of the marks of a series of `count` items during the
    /// entrance.
    pub fn entrance_opacity(&self, series: &Value, count: usize) -> f32 {
        if self.anim.reduced && self.series_animates(series, count) {
            self.anim.reveal.clamp(0.0, 1.0) as f32
        } else {
            1.0
        }
    }

    pub fn font(&self, v: Option<&Value>, default: f32) -> f32 {
        v.and_then(|v| crate::option::num(v, "fontSize"))
            .map_or(default, |s| s as f32)
    }

    pub fn series(&self) -> Vec<SeriesRef<'_>> {
        let mut out = Vec::new();
        for (index, s) in list(self.option, "series").into_iter().enumerate() {
            let kind = s.get("type").and_then(Value::as_str).unwrap_or("line");
            let name = s
                .get("name")
                .map(|n| crate::data::Cell::from_json(n).label())
                .unwrap_or_else(|| format!("series\u{0}{index}"));
            let color = at(s, "itemStyle.color")
                .and_then(Value::as_str)
                .and_then(Color::parse)
                .or_else(|| at(s, "itemStyle.color").and_then(gradient_first))
                .or_else(|| {
                    at(s, "lineStyle.color")
                        .and_then(Value::as_str)
                        .and_then(Color::parse)
                })
                .unwrap_or_else(|| self.theme.series_color(index));
            let visible = !self.hidden.contains(&name);
            out.push(SeriesRef {
                index,
                kind,
                name,
                color,
                opt: s,
                visible,
            });
        }
        out
    }
}

/// A series as the option writes it.
#[derive(Clone, Debug)]
pub struct SeriesRef<'a> {
    pub index: usize,
    pub kind: &'a str,
    /// Its name; an unnamed series gets one no legend shows.
    pub name: String,
    pub color: Color,
    pub opt: &'a Value,
    pub visible: bool,
}

impl SeriesRef<'_> {
    pub fn display_name(&self) -> &str {
        if self.name.contains('\u{0}') {
            ""
        } else {
            &self.name
        }
    }
}

fn gradient_first(v: &Value) -> Option<Color> {
    at(v, "colorStops")?
        .as_array()?
        .first()
        .and_then(|s| crate::option::color(s, "color"))
}

/// A colour as an option writes it: a CSS string or a gradient object whose
/// coordinates are fractions of `bounds`.
pub fn fill_of(v: Option<&Value>, bounds: Rect, fallback: Color) -> Fill {
    let Some(v) = v else {
        return Fill::Solid(fallback);
    };
    if let Some(c) = v.as_str().and_then(Color::parse) {
        return Fill::Solid(c);
    }
    let stops: Vec<Stop> = at(v, "colorStops")
        .and_then(Value::as_array)
        .map(|s| {
            s.iter()
                .filter_map(|s| {
                    Some(Stop {
                        offset: crate::option::num(s, "offset")? as f32,
                        color: crate::option::color(s, "color")?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    if stops.is_empty() {
        return Fill::Solid(fallback);
    }
    let global = crate::option::flag(v, "global").unwrap_or(false);
    let pt = |x: f64, y: f64| {
        if global {
            Point::new(x, y)
        } else {
            Point::new(bounds.x + x * bounds.w, bounds.y + y * bounds.h)
        }
    };
    let n = |k: &str, d: f64| crate::option::num(v, k).unwrap_or(d);
    match crate::option::text(v, "type") {
        Some("radial") => {
            let r = n("r", 0.5) * if global { 1.0 } else { bounds.w.min(bounds.h) };
            Fill::Radial {
                center: pt(n("x", 0.5), n("y", 0.5)),
                radius: r,
                stops,
            }
        }
        _ => Fill::Linear {
            start: pt(n("x", 0.0), n("y", 0.0)),
            end: pt(n("x2", 1.0), n("y2", 0.0)),
            stops,
        },
    }
}

/// Where an item is, for hover and click.
#[derive(Clone, Debug, PartialEq)]
pub enum HitShape {
    Rect(Rect),
    Circle(Point, f64),
    /// A ring sector; angles in radians on screen, `a0 < a1`.
    Sector {
        c: Point,
        r0: f64,
        r1: f64,
        a0: f64,
        a1: f64,
    },
}

impl HitShape {
    pub fn contains(&self, p: Point) -> bool {
        match self {
            HitShape::Rect(r) => r.contains(p),
            HitShape::Circle(c, r) => (p.x - c.x).powi(2) + (p.y - c.y).powi(2) <= r * r,
            HitShape::Sector { c, r0, r1, a0, a1 } => {
                let (dx, dy) = (p.x - c.x, p.y - c.y);
                let d = (dx * dx + dy * dy).sqrt();
                if d < *r0 || d > *r1 {
                    return false;
                }
                let tau = std::f64::consts::TAU;
                let mut a = dy.atan2(dx);
                while a < *a0 {
                    a += tau;
                }
                while a > *a0 + tau {
                    a -= tau;
                }
                a <= *a1
            }
        }
    }
    /// Where a tooltip for it points.
    pub fn anchor(&self) -> Point {
        match self {
            HitShape::Rect(r) => Point::new(r.x + r.w / 2.0, r.y),
            HitShape::Circle(c, _) => *c,
            HitShape::Sector { c, r0, r1, a0, a1 } => {
                let a = (a0 + a1) / 2.0;
                let r = (r0 + r1) / 2.0;
                Point::new(c.x + r * a.cos(), c.y + r * a.sin())
            }
        }
    }
}

/// An item a pointer can be over.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub series: usize,
    pub index: usize,
    pub shape: HitShape,
    /// Shared by every item of the series: a series of a million points
    /// names itself once.
    pub series_name: std::sync::Arc<str>,
    pub name: String,
    pub value: Label,
    /// `{d}`: a pie item's share.
    pub percent: Option<String>,
    pub color: Color,
    /// The item's value as the option wrote it, for events.
    pub raw: Raw,
}

/// The plain points of one series, which differ only in where they are and
/// in their number: no name but their category's, the value written as one
/// number.
#[derive(Clone, Debug, PartialEq)]
pub struct PointRun {
    pub series: usize,
    pub series_name: std::sync::Arc<str>,
    pub color: Color,
    /// Every point's hit radius.
    pub radius: f64,
    /// Where the run sits among `hits`: before `hits[at]`.
    pub at: usize,
    pub points: Vec<RunPoint>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunPoint {
    pub p: Point,
    pub index: usize,
    /// The value shown (`Label::Num`), and the one written (`Raw::Num`),
    /// which differ on a stack.
    pub value: f64,
    pub raw: f64,
}

impl PointRun {
    fn hit(&self, q: &RunPoint, name: String) -> Hit {
        Hit {
            series: self.series,
            index: q.index,
            shape: HitShape::Circle(q.p, self.radius),
            series_name: self.series_name.clone(),
            name,
            value: Label::Num(q.value),
            percent: None,
            color: self.color,
            raw: Raw::Num(q.raw),
        }
    }
}

impl Layout {
    /// A run's point as a hit, named by its category. The run keeps no name
    /// and no base value for each of a million points; the grid's track,
    /// in the order written too, has the value.
    fn run_hit(&self, run: &PointRun, q: &RunPoint) -> Hit {
        let named = self.grids.iter().find_map(|g| {
            let track = g.tracks.iter().find(|t| t.series == run.series)?;
            let i = track
                .items
                .binary_search_by_key(&q.index, |item| item.3)
                .ok()?;
            Some(g.base.as_ref()?.category(track.items[i].0))
        });
        run.hit(q, named.unwrap_or_default())
    }

    /// The topmost item at `p`.
    pub fn hit_at(&self, p: Point) -> Option<std::borrow::Cow<'_, Hit>> {
        use std::borrow::Cow;
        let r2 = |run: &PointRun, q: &RunPoint| {
            (p.x - q.p.x).powi(2) + (p.y - q.p.y).powi(2) <= run.radius * run.radius
        };
        let mut runs = self.runs.iter().rev().peekable();
        for i in (0..=self.hits.len()).rev() {
            while let Some(run) = runs.next_if(|r| r.at >= i) {
                if let Some(q) = run.points.iter().rev().find(|q| r2(run, q)) {
                    return Some(Cow::Owned(self.run_hit(run, q)));
                }
            }
            if i > 0 && self.hits[i - 1].shape.contains(p) {
                return Some(Cow::Borrowed(&self.hits[i - 1]));
            }
        }
        None
    }

    /// The item `index` of `series`, where it was drawn.
    pub fn hit_of(&self, series: usize, index: usize) -> Option<std::borrow::Cow<'_, Hit>> {
        use std::borrow::Cow;
        if let Some(h) = self
            .hits
            .iter()
            .find(|h| h.series == series && h.index == index)
        {
            return Some(Cow::Borrowed(h));
        }
        self.runs
            .iter()
            .filter(|r| r.series == series)
            .find_map(|r| {
                r.points
                    .iter()
                    .find(|q| q.index == index)
                    .map(|q| Cow::Owned(self.run_hit(r, q)))
            })
    }

    /// Every item, in the order drawn.
    pub fn all_hits(&self) -> impl Iterator<Item = std::borrow::Cow<'_, Hit>> {
        use std::borrow::Cow;
        let mut runs = self.runs.iter().peekable();
        let mut out = Vec::new();
        for i in 0..=self.hits.len() {
            while let Some(run) = runs.next_if(|r| r.at <= i) {
                out.extend(run.points.iter().map(|q| Cow::Owned(self.run_hit(run, q))));
            }
            if let Some(h) = self.hits.get(i) {
                out.push(Cow::Borrowed(h));
            }
        }
        out.into_iter()
    }

    /// The `most` items of `series` written first, in the order written,
    /// and how many it has: without making a hit of each of a million.
    pub fn first_hits(
        &self,
        series: usize,
        most: usize,
    ) -> (Vec<std::borrow::Cow<'_, Hit>>, usize) {
        use std::borrow::Cow;
        let mut own: Vec<&Hit> = self.hits.iter().filter(|h| h.series == series).collect();
        own.sort_by_key(|h| h.index);
        let runs = || self.runs.iter().filter(|r| r.series == series);
        let count = own.len() + runs().map(|r| r.points.len()).sum::<usize>();
        let mut out: Vec<Cow<'_, Hit>> = own.into_iter().take(most).map(Cow::Borrowed).collect();
        for r in runs() {
            // A run's points are in the order written.
            out.extend(
                r.points
                    .iter()
                    .take(most)
                    .map(|q| Cow::Owned(self.run_hit(r, q))),
            );
        }
        out.sort_by_key(|h| h.index);
        out.truncate(most);
        (out, count)
    }

    /// Every item's series and index, in the order written.
    pub fn item_keys(&self) -> Vec<(usize, usize)> {
        let runs = self
            .runs
            .iter()
            .flat_map(|r| r.points.iter().map(|q| (r.series, q.index)));
        let mut keys: Vec<(usize, usize)> = self
            .hits
            .iter()
            .map(|h| (h.series, h.index))
            .chain(runs)
            .collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    /// How many items there are.
    pub fn hit_count(&self) -> usize {
        self.hits.len() + self.runs.iter().map(|r| r.points.len()).sum::<usize>()
    }
}

/// An item's value as the option wrote it. A grid item's one or two numbers
/// stay numbers until an event reads them: a scatter of a million points
/// made a million small JSON arrays, and cloned each into its hit.
#[derive(Clone, Debug, PartialEq)]
pub enum Raw {
    Num(f64),
    Pair(f64, f64),
    Json(Value),
}

impl Raw {
    /// Whether it is no value: `null`, `"-"`, or a pair missing one of its two.
    pub fn is_missing(&self) -> bool {
        match self {
            Raw::Num(n) => !n.is_finite(),
            Raw::Pair(a, b) => !a.is_finite() || !b.is_finite(),
            Raw::Json(Value::Array(a)) => a.iter().any(Value::is_null),
            Raw::Json(v) => v.is_null(),
        }
    }

    pub fn json(&self) -> Value {
        match self {
            Raw::Num(n) => serde_json::json!(n),
            Raw::Pair(a, b) => serde_json::json!([a, b]),
            Raw::Json(v) => v.clone(),
        }
    }
}

impl From<Value> for Raw {
    fn from(v: Value) -> Raw {
        Raw::Json(v)
    }
}

/// One series' items along a grid's base axis, for an axis tooltip.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub series: usize,
    pub name: String,
    pub color: Color,
    pub kind: String,
    /// (base value, the value as text, where it is drawn, the item's index).
    pub items: Vec<(f64, Label, Point, usize)>,
    /// The items written with no value, by base value and index: a gap in
    /// a line, a bar that is not there. Drawn nowhere, but a tooltip's
    /// function is told of them.
    pub gaps: Vec<(f64, usize)>,
}

/// An item's value as a tooltip or a label shows it. A number is made into
/// text only when something reads it: a chart of a million points lays out
/// every one of them for the pointer, and few are ever pointed at.
#[derive(Clone, Debug, PartialEq)]
pub enum Label {
    Text(String),
    /// Rounded to ten places, with thousands separators.
    Num(f64),
    /// A scatter point's two values, as JavaScript writes numbers.
    Pair(f64, f64),
    /// A value with the range around it (a bar's `low` and `high`), each
    /// as [`Label::Num`] writes it: `value (low–high)`.
    Range {
        value: f64,
        low: f64,
        high: f64,
    },
}

impl Label {
    pub fn text(&self) -> std::borrow::Cow<'_, str> {
        use crate::number::{add_commas, js_number, round};
        match self {
            Label::Text(t) => t.as_str().into(),
            Label::Num(v) => add_commas(round(*v, 10)).into(),
            Label::Pair(a, b) => format!("{}, {}", js_number(*a), js_number(*b)).into(),
            Label::Range { value, low, high } => format!(
                "{} ({}–{})",
                add_commas(round(*value, 10)),
                add_commas(round(*low, 10)),
                add_commas(round(*high, 10))
            )
            .into(),
        }
    }

    /// The value alone, without its range: what `{c}` fills in and a bar's
    /// label shows.
    pub fn value_text(&self) -> std::borrow::Cow<'_, str> {
        match self {
            Label::Range { value, .. } => Label::Num(*value).text().into_owned().into(),
            l => l.text(),
        }
    }

    /// The range around the value, `[low, high]`, where it has one.
    pub fn range(&self) -> Option<[f64; 2]> {
        match self {
            Label::Range { low, high, .. } => Some([*low, *high]),
            _ => None,
        }
    }
}

impl From<String> for Label {
    fn from(t: String) -> Self {
        Label::Text(t)
    }
}

impl std::fmt::Display for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

/// An axis as laid out, for pointers and zoom.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisInfo {
    pub key: AxisKey,
    pub horizontal: bool,
    pub scale: Scale,
    /// The first category the window shows, on a category axis.
    pub offset: f64,
    /// Pixels of its start and end (bottom to top on a vertical axis).
    pub start: f64,
    pub end: f64,
    pub categories: Vec<String>,
    pub time: bool,
    /// The base of the logarithms its scale is of, on a log axis.
    pub log: Option<f64>,
    /// Every category or the whole data extent, before zooming.
    pub full: [f64; 2],
    /// A series' outline over the full extent, `(t, v)` both 0 to 1, for a slider's shadow.
    pub shadow: Vec<(f64, f64)>,
    pub precision: i32,
    /// The labels it draws.
    pub labels: Vec<AxisLabel>,
}

/// A label an axis draws.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisLabel {
    pub text: String,
    /// The box it covers, turned.
    pub bounds: Rect,
    /// In radians, clockwise.
    pub turn: f64,
    pub size: f32,
}

/// The power of `base` that `v` is. A value of nothing or less has none, and
/// is far under every other.
pub fn exponent(v: f64, base: f64) -> f64 {
    let v = v.max(1e-300);
    // Whole for a whole power of the usual bases, which `log(base)` may miss.
    if base == 10.0 {
        v.log10()
    } else if base == 2.0 {
        v.log2()
    } else {
        v.ln() / base.ln()
    }
}

impl AxisInfo {
    /// Where `v` is, in the scale's own numbers: a tick's, which on a log
    /// axis is an exponent. [`AxisInfo::px_of`] is for a value of the data.
    pub fn to_px(&self, v: f64) -> f64 {
        let t = self.scale.normalize(v - self.offset);
        self.start + t * (self.end - self.start)
    }
    /// Where a value of the data is.
    pub fn px_of(&self, v: f64) -> f64 {
        self.to_px(self.log.map_or(v, |base| exponent(v, base)))
    }
    pub fn from_px(&self, px: f64) -> f64 {
        let span = self.end - self.start;
        let t = if span == 0.0 {
            0.0
        } else {
            (px - self.start) / span
        };
        self.scale.value_at(t) + self.offset
    }
    /// The category at `v`, or nothing on an axis of values: `getName` of an
    /// item written without a name of its own.
    pub fn category(&self, v: f64) -> String {
        if matches!(self.scale, Scale::Category { .. }) {
            self.label(v)
        } else {
            String::new()
        }
    }
    /// A value of this axis as its labels write it.
    pub fn label(&self, v: f64) -> String {
        if !self.categories.is_empty() || matches!(self.scale, Scale::Category { .. }) {
            self.categories
                .get(v.round().max(0.0) as usize)
                .cloned()
                .unwrap_or_else(|| crate::number::js_number(v))
        } else if self.time {
            crate::layout::time_text(v)
        } else {
            crate::layout::value_label(v, self.precision)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GridInfo {
    pub rect: Rect,
    /// The axis items line up along, which an axis tooltip follows.
    pub base: Option<AxisInfo>,
    pub axes: Vec<AxisInfo>,
    pub tracks: Vec<Track>,
}

impl GridInfo {
    /// The place in the plot at `px` along the base axis, in the middle of
    /// the other way. The edges count as in it.
    pub fn at(&self, px: f64) -> Option<Point> {
        let r = self.rect;
        let within = |from: f64, to: f64| px.clamp(from, (to - 0.01).max(from));
        Some(if self.base.as_ref()?.horizontal {
            Point::new(within(r.x, r.right()), r.y + r.h / 2.0)
        } else {
            Point::new(r.x + r.w / 2.0, within(r.y, r.bottom()))
        })
    }
}

/// A scroll legend's pages, as last laid out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LegendPages {
    /// Every name, on a page shown or not.
    pub names: Vec<String>,
    /// The index of each page's first name.
    pub starts: Vec<usize>,
    /// The page shown, from 0.
    pub current: usize,
    /// What shows between the arrows: `pageFormatter`, `{current}/{total}`.
    pub text: String,
    pub prev: Rect,
    pub next: Rect,
}

impl LegendPages {
    /// The names the page shown holds.
    pub fn shown(&self) -> std::ops::Range<usize> {
        let start = self.starts.get(self.current).copied().unwrap_or(0);
        let end = self
            .starts
            .get(self.current + 1)
            .copied()
            .unwrap_or(self.names.len());
        start..end
    }
}

/// What laying a chart out leaves for interaction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// The items a pointer can be over, topmost last, except the points
    /// kept in `runs`. Read them through [`Layout::hit_at`],
    /// [`Layout::hit_of`] and [`Layout::all_hits`], which see both.
    pub hits: Vec<Hit>,
    /// A line's plain points, kept compact: a chart of a thousand lines of
    /// a thousand points made a million hits of 200 bytes each.
    pub runs: Vec<PointRun>,
    pub grids: Vec<GridInfo>,
    /// The legend's names a click reaches: those shown, on a scroll
    /// legend only the page's.
    pub legend: Vec<(Rect, String)>,
    /// A scroll legend's pages and arrows.
    pub legend_pages: Option<LegendPages>,
    pub sliders: Vec<crate::zoom::SliderInfo>,
    /// What the tooltip shows, as plain lines: its header, then one
    /// `name value` row per item, or a formatter's text.
    pub tooltip: Option<String>,
    /// Windows the option set by value, as the percent of their axes they
    /// came to; the chart keeps them, so that the wheel and a drag go on from there.
    pub resolved_zoom: std::collections::BTreeMap<AxisKey, [f64; 2]>,
    /// The places a click changes a series' view, topmost last.
    pub actions: Vec<ActionArea>,
    /// The series that pan and zoom, topmost last.
    pub roams: Vec<RoamArea>,
    /// The parallel axes a drag brushes.
    pub brushes: Vec<BrushArea>,
    /// The handles, bars and pieces of the visualMaps, topmost last.
    pub visual: Vec<VisualArea>,
    /// What each visualMap shows selected, in order.
    pub visual_maps: Vec<VisualShown>,
    /// What items draw beside their shapes, for whoever observes the chart:
    /// a bar's range and its value label. Only the items that draw any.
    pub extras: Vec<ItemExtras>,
    /// The box of what each line series draws of its line, by series, for
    /// whoever observes the chart. A line out of sight has none.
    pub lines: Vec<(usize, Rect)>,
    /// The names series without one of their own take from a dataset's
    /// header, by series.
    pub dataset_names: std::collections::BTreeMap<usize, String>,
}

/// What an item draws beside its shape, as last drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemExtras {
    pub series: usize,
    pub index: usize,
    /// The box a bar's range takes: its whisker and the caps at its ends.
    pub whisker: Option<Rect>,
    /// The item's label: its text, where it is anchored and how it is
    /// aligned there (`left`, `center`, `right`; `top`, `middle`, `bottom`).
    pub label: Option<LabelShown>,
}

/// A label as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelShown {
    pub text: String,
    pub at: Point,
    pub align: &'static str,
    pub baseline: &'static str,
}

#[cfg(test)]
mod tests {
    use super::Shown;

    #[test]
    fn shown_values_keep_their_items_apart() {
        let mut s = Shown::default();
        s.insert((0, 0, 1), 1.0);
        s.insert((0, 3, 1), 4.0);
        // A tree's key, far past the rest.
        s.insert((0, 1 << 30, 1), 7.0);
        s.insert((0, 5, 1), f64::NAN);
        assert_eq!(s.get(&(0, 0, 1)), Some(&1.0));
        assert_eq!(s.get(&(0, 1, 1)), None);
        assert_eq!(s.get(&(0, 3, 1)), Some(&4.0));
        assert_eq!(s.get(&(0, 1 << 30, 1)), Some(&7.0));
        assert!(s.get(&(0, 5, 1)).is_some_and(|v| v.is_nan()));
        assert_eq!(s.get(&(0, 0, 0)), None);
        assert_eq!(s.get(&(1, 0, 1)), None);
        s.insert((0, 3, 1), 5.0);
        assert_eq!(s.get(&(0, 3, 1)), Some(&5.0));
    }
}
