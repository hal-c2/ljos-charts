//! What every part of a chart reads while it is laid out: the option, the
//! theme, which series are shown, the zoom windows and where the animations
//! are; and what it leaves for interaction to find (hit shapes, grids).
//!
//! The series colours follow ECharts `src/model/mixin/palette.ts`; the
//! gradient objects are those of ZRender `src/graphic/LinearGradient.ts` and
//! `RadialGradient.ts`.

use crate::color::Color;
use crate::data::Dataset;
use crate::option::{at, list};
use crate::scale::Scale;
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
    pub values: HashMap<(usize, usize, usize), f64>,
    pub extents: HashMap<String, [f64; 2]>,
}

/// An axis, as `"x0"` or `"y1"`.
pub type AxisKey = String;

pub struct Ctx<'a> {
    pub option: &'a Value,
    pub theme: &'a Theme,
    pub measure: &'a dyn Measure,
    pub size: (f64, f64),
    /// Legend names switched off.
    pub hidden: &'a BTreeSet<String>,
    /// Zoom windows, per axis, as percentages.
    pub zoom: &'a BTreeMap<AxisKey, [f64; 2]>,
    pub datasets: Vec<Dataset>,
    pub anim: Anim,
    pub prev: Option<&'a Snapshot>,
    /// How far from `prev` the values have moved, 0 to 1.
    pub tween: f64,
    pub record: RefCell<Snapshot>,
    pub hover: Option<(usize, usize)>,
    /// The option's `animation`: false shows every change at once, so
    /// nothing is kept to move from.
    pub animation: bool,
}

impl Ctx<'_> {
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

    /// How far the entrance has drawn things: 1 under reduced motion, which fades instead.
    /// `reveal` comes eased by the app's animation, so it is used as it is.
    pub fn grow(&self) -> f64 {
        if self.anim.reduced {
            1.0
        } else {
            self.anim.reveal.clamp(0.0, 1.0)
        }
    }

    /// The opacity of series marks during the entrance.
    pub fn entrance_opacity(&self) -> f32 {
        if self.anim.reduced {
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
}

impl Label {
    pub fn text(&self) -> std::borrow::Cow<'_, str> {
        use crate::number::{add_commas, js_number, round};
        match self {
            Label::Text(t) => t.as_str().into(),
            Label::Num(v) => add_commas(round(*v, 10)).into(),
            Label::Pair(a, b) => format!("{}, {}", js_number(*a), js_number(*b)).into(),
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
    /// Every category or the whole data extent, before zooming.
    pub full: [f64; 2],
    /// A series' outline over the full extent, `(t, v)` both 0 to 1, for a slider's shadow.
    pub shadow: Vec<(f64, f64)>,
    pub precision: i32,
}

impl AxisInfo {
    pub fn to_px(&self, v: f64) -> f64 {
        let t = self.scale.normalize(v - self.offset);
        self.start + t * (self.end - self.start)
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

/// What laying a chart out leaves for interaction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub hits: Vec<Hit>,
    pub grids: Vec<GridInfo>,
    pub legend: Vec<(Rect, String)>,
    pub sliders: Vec<crate::zoom::SliderInfo>,
    /// What the tooltip shows, as plain lines: its header, then one
    /// `name value` row per item, or a formatter's text.
    pub tooltip: Option<String>,
    /// Windows the option set by value, as the percent of their axes they
    /// came to; the chart keeps them, so that the wheel and a drag go on from there.
    pub resolved_zoom: std::collections::BTreeMap<AxisKey, [f64; 2]>,
}
