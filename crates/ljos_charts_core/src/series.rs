//! The series beyond the first slice, each in its own module, laid out
//! after the grids and pies: radar, gauge, funnel, treemap, sunburst, tree,
//! graph, sankey and parallel. The visualMap a heatmap reads is drawn here
//! too, over them all.

mod funnel;
mod gauge;
mod graph;
mod parallel;
mod radar;
mod sankey;
mod sunburst;
mod tree;
mod treemap;

use crate::cartesian::{CLAMP, Reach, hold, label_box};
use crate::color::Color;
use crate::layout::{Fields, template};
use crate::model::{Ctx, Layout, SeriesRef};
use crate::number::parse_percent;
use crate::option::text;
use crate::scene::{Point, Rect, Scene, Text};
use serde_json::Value;

pub fn layout(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect) {
    for s in ctx.series() {
        if !s.visible {
            continue;
        }
        let first = scene.len();
        match s.kind {
            "radar" => radar::draw(ctx, scene, out, area, &s),
            "gauge" => gauge::draw(ctx, scene, out, area, &s),
            "funnel" => funnel::draw(ctx, scene, out, area, &s),
            "treemap" => treemap::draw(ctx, scene, out, area, &s),
            "sunburst" => sunburst::draw(ctx, scene, out, area, &s),
            "tree" => tree::draw(ctx, scene, out, area, &s),
            "graph" => graph::draw(ctx, scene, out, area, &s),
            "sankey" => sankey::draw(ctx, scene, out, area, &s),
            "parallel" => parallel::draw(ctx, scene, out, area, &s),
            _ => continue,
        }
        scene.fade_from(first, ctx.entrance_opacity(s.opt, marks(s.opt)));
        // These two draw what their series share, so they fade their own.
        if !matches!(s.kind, "radar" | "parallel") {
            scene.fade_from(first, ctx.blur_series(&s));
        }
    }
    crate::visual_map::draw(ctx, scene, out, area);
}

/// [`value_of`] in words, empty for an item without one.
pub(crate) fn value_text(item: &Value) -> String {
    value_of(item).map(number).unwrap_or_default()
}

/// An item's label as `label.formatter` writes it, where the series has one.
pub(crate) fn formatted(s: &SeriesRef, name: &str, value: &str, percent: &str) -> Option<String> {
    let fields = Fields {
        series: s.display_name(),
        name,
        value,
        percent,
    };
    text(s.opt, "label.formatter").map(|f| template(f, &fields))
}

/// What an item's label says: what its formatter writes, which an item
/// without a name has too, else its name. `None` where that is nothing.
pub(crate) fn label_of(s: &SeriesRef, name: &str, value: &str, percent: &str) -> Option<String> {
    let words = formatted(s, name, value, percent).unwrap_or_else(|| name.to_owned());
    Some(words).filter(|words| !words.is_empty())
}

/// How many items a series has, as `animationThreshold` counts them: its
/// `data` or `nodes`, with the children of each.
pub(crate) fn marks(opt: &Value) -> usize {
    let items = opt.get("data").or_else(|| opt.get("nodes"));
    fn count(items: Option<&Value>) -> usize {
        let items = items.and_then(Value::as_array);
        items.map_or(0, |l| l.iter().map(|i| 1 + count(i.get("children"))).sum())
    }
    count(items)
}

/// `center` and `radius` as pie, radar, gauge and sunburst read them: the
/// centre as fractions of the area, the radii of half its shorter side.
pub(crate) fn polar(opt: &Value, area: Rect, radius: (f64, &str)) -> (Point, f64, f64) {
    let (w, h) = (area.w, area.h);
    let (cx, cy) = match opt.get("center") {
        Some(Value::Array(c)) if c.len() == 2 => (
            parse_percent(&c[0], w).unwrap_or(w / 2.0),
            parse_percent(&c[1], h).unwrap_or(h / 2.0),
        ),
        _ => (w / 2.0, h / 2.0),
    };
    let half = w.min(h) / 2.0;
    let default = parse_percent(&Value::from(radius.1), half).unwrap_or(half * 0.75);
    let (r0, r1) = match opt.get("radius") {
        Some(Value::Array(r)) if r.len() == 2 => (
            parse_percent(&r[0], half).unwrap_or(radius.0),
            parse_percent(&r[1], half).unwrap_or(default),
        ),
        Some(v @ (Value::Number(_) | Value::String(_))) => {
            (0.0, parse_percent(v, half).unwrap_or(default))
        }
        _ => (radius.0, default),
    };
    (Point::new(area.x + cx, area.y + cy), r0.min(r1), r0.max(r1))
}

/// An item's own colour (`itemStyle.color` on the item), else `fallback`.
pub(crate) fn item_color(item: &Value, fallback: Color) -> Color {
    crate::option::color(item, "itemStyle.color").unwrap_or(fallback)
}

/// A number with ECharts' thousands separators, as tooltips show values.
pub(crate) fn number(v: f64) -> String {
    crate::number::add_commas(crate::number::round(v, 10))
}

/// An item's one value: its `value` (or the item itself, a plain number),
/// or the first entry when that is a list.
pub(crate) fn value_of(item: &Value) -> Option<f64> {
    match crate::option::item_value(item) {
        Value::Array(a) => a.first()?.as_f64(),
        v => v.as_f64(),
    }
}

/// A series' box (`left`, `top`, `right`, `bottom`, `width`, `height`) over
/// the type's own defaults, as `getLayoutRect` places it.
pub(crate) fn boxed(opt: &Value, defaults: Value, area: Rect) -> Rect {
    let o = crate::layout::merged(&defaults, opt);
    crate::layout::place(&o, area, (area.w, area.h))
}

/// [`boxed`] for a series ECharts has no `layoutMode` for, a funnel or a
/// graph: a default stays beside whatever is set, and `left` counts before
/// `right`.
pub(crate) fn boxed_plain(opt: &Value, mut defaults: Value, area: Rect) -> Rect {
    for k in ["left", "top", "right", "bottom", "width", "height"] {
        if let Some(v) = opt.get(k) {
            defaults[k] = v.clone();
        }
    }
    crate::layout::place(&defaults, area, (area.w, area.h))
}

/// `b`, a series' box by ECharts' margins, with room for the names it draws
/// in a theme's text larger than the 12 pixels those margins are for.
///
/// `names` gives every name as it is drawn in a box at a size, each with the
/// point the box carries it by (its node, its tick): the name keeps its
/// distance in pixels to that, wherever it is in the box. The box draws in
/// from the sides `opt` leaves to the defaults until each name is in `area`,
/// or no further out of it than ECharts lets it run at 12 pixels, down to a
/// quarter of its own length as a plot does.
pub(crate) fn room(
    ctx: &Ctx,
    opt: &Value,
    label: Option<&Value>,
    area: Rect,
    b: Rect,
    mut names: impl FnMut(Rect, f32) -> Vec<(Point, Text)>,
) -> Rect {
    let now = ctx.font(label, ctx.theme.font_size);
    let plain = ctx.font(label, ctx.theme.font_size.min(12.0));
    // A size the option gives is the author's own, and so are its margins.
    if plain == now || b.w <= 0.0 || b.h <= 0.0 {
        return b;
    }
    // How far each name is out of the chart: left, top, right and bottom.
    let out = |t: &Text| {
        let r = label_box(ctx, t);
        [
            area.x - r.x,
            area.y - r.y,
            r.right() - area.right(),
            r.bottom() - area.bottom(),
        ]
    };
    let let_out: Vec<[f64; 4]> = (names(b, plain).iter())
        .map(|(_, t)| out(t).map(|by| by.max(0.0)))
        .collect();
    let set = |keys: [&str; 3]| keys.map(|k| opt.get(k).is_some());
    let (across, down) = (
        set(["left", "right", "width"]),
        set(["top", "bottom", "height"]),
    );
    let mut fitted = b;
    // One round does where a name's place is a share of the box. A sankey's
    // nodes keep their gaps and a circle its shorter side, so what is left
    // of those takes another.
    for _ in 0..6 {
        let named = names(fitted, now);
        let held = |((_, t), let_out): (&(Point, Text), &[f64; 4])| {
            out(t).iter().zip(let_out).all(|(by, ok)| by - ok < 0.01)
        };
        if named.iter().zip(&let_out).all(held) {
            break;
        }
        let (mut x, mut y) = (Vec::new(), Vec::new());
        for ((at, t), let_out) in named.iter().zip(&let_out) {
            let r = label_box(ctx, t);
            let (lo, hi) = (r.x + let_out[0], r.right() - let_out[2]);
            let share = (at.x - fitted.x) / fitted.w;
            x.push(Reach::at(share, fitted.x, fitted.w, lo, hi));
            let (lo, hi) = (r.y + let_out[1], r.bottom() - let_out[3]);
            let share = (at.y - fitted.y) / fitted.h;
            y.push(Reach::at(share, fitted.y, fitted.h, lo, hi));
        }
        let (x, w) = draw_in(&x, across, (b.x, b.w), (area.x, area.w));
        let (y, h) = draw_in(&y, down, (b.y, b.h), (area.y, area.h));
        fitted = Rect::new(x, y, w, h);
    }
    fitted
}

/// One direction of [`room`]: `own` (the box's start and length) drawn in to
/// hold every reach inside `chart`, off the sides that are not `set`: its
/// start, its end, its length.
fn draw_in(reaches: &[Reach], set: [bool; 3], own: (f64, f64), chart: (f64, f64)) -> (f64, f64) {
    let (start, len) = own;
    let (from, to) = (chart.0, chart.0 + chart.1);
    let least = CLAMP * len;
    match set {
        [true, true, _] | [true, _, true] | [_, true, true] => own,
        [false, false, false] => hold(reaches, own, chart),
        // Its length is set: it moves.
        [false, false, true] => {
            let low = (reaches.iter())
                .filter_map(|r| Some(from + r.before? - r.share * len))
                .fold(f64::MIN, f64::max);
            let high = (reaches.iter())
                .filter_map(|r| Some(to - r.after? - r.share * len))
                .fold(f64::MAX, f64::min);
            (start.min(high).max(low), len)
        }
        // Its start is set: the end draws in.
        [true, ..] => {
            let most = (reaches.iter())
                .filter(|r| r.share > 1e-4)
                .filter_map(|r| Some((to - r.after? - start) / r.share))
                .fold(len, f64::min);
            (start, most.max(least))
        }
        [_, true, _] => {
            let end = start + len;
            let most = (reaches.iter())
                .filter(|r| 1.0 - r.share > 1e-4)
                .filter_map(|r| Some((end - from - r.before?) / (1.0 - r.share)))
                .fold(len, f64::min);
            let w = most.max(least);
            (end - w, w)
        }
    }
}

/// A node of a tree, treemap or sunburst's `data`: its value is its own,
/// else the sum of its children's (ECharts `src/data/Tree.ts`).
pub(crate) struct Node<'a> {
    /// Where the item is in its parent's `children` (or the series' `data`).
    pub at: usize,
    pub item: &'a Value,
    pub name: String,
    pub value: f64,
    pub children: Vec<Node<'a>>,
}

impl<'a> Node<'a> {
    pub fn of(at: usize, item: &'a Value) -> Self {
        let children: Vec<Node> = crate::option::list(item, "children")
            .into_iter()
            .enumerate()
            .map(|(i, c)| Node::of(i, c))
            .collect();
        let sum: f64 = children.iter().map(|c| c.value).sum();
        Node {
            at,
            item,
            name: crate::option::text(item, "name")
                .unwrap_or_default()
                .to_owned(),
            value: value_of(item).filter(|v| v.is_finite()).unwrap_or(sum),
            children,
        }
    }
    /// The node at `path` below this one, if the data still has it.
    pub fn find(&self, path: &[usize]) -> Option<&Node<'a>> {
        match path.split_first() {
            None => Some(self),
            Some((first, rest)) => self.children.iter().find(|c| c.at == *first)?.find(rest),
        }
    }
    /// It and all below it.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Node::count).sum::<usize>()
    }
    pub fn height(&self) -> usize {
        1 + self.children.iter().map(Node::height).max().unwrap_or(0)
    }
    /// `sort` as treemap and sunburst read it: `desc` (the default), `asc`
    /// or anything else for the data's own order.
    pub fn sort(&mut self, how: Option<&str>) {
        match how.unwrap_or("desc") {
            "desc" => self.children.sort_by(|a, b| b.value.total_cmp(&a.value)),
            "asc" => self.children.sort_by(|a, b| a.value.total_cmp(&b.value)),
            _ => {}
        }
        for c in &mut self.children {
            c.sort(how);
        }
    }
}

/// A root over a series' `data` list.
pub(crate) fn root(opt: &Value) -> Node<'_> {
    let children: Vec<Node> = crate::option::list(opt, "data")
        .into_iter()
        .enumerate()
        .map(|(i, c)| Node::of(i, c))
        .collect();
    Node {
        at: 0,
        item: opt,
        name: String::new(),
        value: children.iter().map(|c| c.value).sum(),
        children,
    }
}
