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

use crate::color::Color;
use crate::model::{Ctx, Layout};
use crate::number::parse_percent;
use crate::scene::{Point, Rect, Scene};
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
        scene.fade_from(first, ctx.entrance_opacity());
    }
    crate::visual_map::draw(ctx, scene, out, area);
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

/// The value of a tree or graph item: `value`, or its first entry when a list.
pub(crate) fn value_of(item: &Value) -> Option<f64> {
    match item.get("value")? {
        Value::Array(a) => a.first()?.as_f64(),
        v => v.as_f64(),
    }
}

/// A series' box (`left`, `top`, `right`, `bottom`, `width`, `height`) over
/// the type's own defaults, as `getLayoutRect` places it.
pub(crate) fn boxed(opt: &Value, defaults: Value, area: Rect) -> Rect {
    let mut o = defaults;
    if let Value::Object(d) = &mut o {
        for k in ["left", "top", "right", "bottom", "width", "height"] {
            if let Some(v) = opt.get(k) {
                d.insert(k.to_owned(), v.clone());
            }
        }
    }
    crate::layout::place(&o, area, (area.w, area.h))
}

/// How wide the widest of `names` is at ECharts' 12 pixels and at the size
/// they are drawn at. A size the option gives is the author's own: both are
/// that. So is a theme's smaller one.
pub(crate) fn widest<'a>(
    ctx: &Ctx,
    label: Option<&Value>,
    names: impl Iterator<Item = &'a str>,
) -> (f64, f64) {
    let now = ctx.font(label, ctx.theme.font_size);
    let plain = ctx.font(label, ctx.theme.font_size.min(12.0));
    if plain == now {
        return (0.0, 0.0);
    }
    names.fold((0.0, 0.0), |(a, b), name| {
        (
            f64::max(a, ctx.measure.width(name, plain, false)),
            f64::max(b, ctx.measure.width(name, now, false)),
        )
    })
}

/// A default margin, `margin` of `len`, with room for text that takes
/// `plain` of it at ECharts' 12 pixels and `now` at the theme's size: wider
/// by what the larger text needs more than the margin has, or, where even
/// the plain text ran out of it, by what it needs more than that. The box
/// keeps a quarter of `len`, whatever the text on both its sides.
pub(crate) fn beside(margin: f64, plain: f64, now: f64, len: f64) -> f64 {
    let most = (len * 0.375).max(margin);
    (margin + (now - plain.max(margin)).max(0.0)).min(most)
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
