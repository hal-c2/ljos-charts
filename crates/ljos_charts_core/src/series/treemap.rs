//! Treemap series.
//!
//! Ported from ECharts `src/chart/treemap/treemapLayout.ts` (squarify: rows
//! of children added while the worst aspect ratio does not get worse, with
//! `squareRatio` the golden ratio; children inset by the border and gap),
//! `TreemapSeries.ts` (the defaults: a box 20/50/20/50, descending,
//! `visibleMin` 10, labels inside in white, the first level coloured from
//! the palette and the levels below inheriting it) and `TreemapView.ts`.
//! Drilling down and the breadcrumb are not ported yet.

use super::{Node, boxed, item_color, number, root};
use crate::color::Color;
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::option::{at, color, flag, num, text};
use crate::scene::{Align, Baseline, Fill, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};

struct Cell<'n, 'a> {
    node: &'n Node<'a>,
    rect: Rect,
}

/// `squarify`: `children` (sorted, of total `total`) into `rect`.
fn squarify<'n, 'a>(
    children: &'n [Node<'a>],
    rect: Rect,
    ratio: f64,
    visible_min: f64,
) -> Vec<Cell<'n, 'a>> {
    let total: f64 = children.iter().map(|c| c.value.max(0.0)).sum();
    if total <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
        return Vec::new();
    }
    let scale = rect.w * rect.h / total;
    let areas: Vec<(usize, f64)> = children
        .iter()
        .enumerate()
        .map(|(i, c)| (i, c.value.max(0.0) * scale))
        .filter(|(_, a)| *a >= visible_min && *a > 0.0)
        .collect();
    let mut out = Vec::new();
    let mut r = rect;
    let mut row: Vec<(usize, f64)> = Vec::new();
    let mut row_area = 0.0;
    let mut best = f64::INFINITY;
    let worst = |row: &[(usize, f64)], row_area: f64, fixed: f64| {
        if row.is_empty() {
            return f64::INFINITY;
        }
        let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
        for (_, a) in row {
            lo = lo.min(*a);
            hi = hi.max(*a);
        }
        let sq = row_area * row_area;
        let f = fixed * fixed * ratio;
        if sq == 0.0 || lo == 0.0 {
            f64::INFINITY
        } else {
            (f * hi / sq).max(sq / (f * lo))
        }
    };
    let lay =
        |row: &mut Vec<(usize, f64)>, row_area: f64, r: &mut Rect, out: &mut Vec<Cell<'n, 'a>>| {
            // A row runs along the shorter side.
            let horizontal = r.w >= r.h;
            let fixed = if horizontal { r.h } else { r.w };
            let thick = if fixed > 0.0 { row_area / fixed } else { 0.0 };
            let mut at = 0.0;
            for (i, a) in row.iter() {
                let len = if thick > 0.0 { a / thick } else { 0.0 };
                let cell = if horizontal {
                    Rect::new(r.x, r.y + at, thick, len)
                } else {
                    Rect::new(r.x + at, r.y, len, thick)
                };
                out.push(Cell {
                    node: &children[*i],
                    rect: cell,
                });
                at += len;
            }
            if horizontal {
                *r = Rect::new(r.x + thick, r.y, (r.w - thick).max(0.0), r.h);
            } else {
                *r = Rect::new(r.x, r.y + thick, r.w, (r.h - thick).max(0.0));
            }
            row.clear();
        };
    let mut q = areas.into_iter().peekable();
    while let Some(&(i, a)) = q.peek() {
        let fixed = r.w.min(r.h);
        row.push((i, a));
        row_area += a;
        let score = worst(&row, row_area, fixed);
        if score <= best {
            q.next();
            best = score;
        } else {
            row.pop();
            row_area -= a;
            lay(&mut row, row_area, &mut r, &mut out);
            row_area = 0.0;
            best = f64::INFINITY;
        }
    }
    if !row.is_empty() {
        lay(&mut row, row_area, &mut r, &mut out);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn walk(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    s: &SeriesRef,
    node: &Node,
    rect: Rect,
    depth: usize,
    inherited: Option<Color>,
    serial: &mut usize,
    max_depth: usize,
) {
    let opt = s.opt;
    let level = crate::option::list(opt, "levels").get(depth).copied();
    let style = |path: &str| {
        at(node.item, path)
            .or_else(|| level.and_then(|l| at(l, path)))
            .or_else(|| at(opt, path))
    };
    let gap = style("itemStyle.gapWidth")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let border = style("itemStyle.borderWidth")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let ratio = num(opt, "squareRatio").unwrap_or(0.5 * (1.0 + 5f64.sqrt()));
    let visible_min = num(opt, "visibleMin").unwrap_or(10.0);
    let inner = Rect::new(
        rect.x + border,
        rect.y + border,
        (rect.w - 2.0 * border).max(0.0),
        (rect.h - 2.0 * border).max(0.0),
    );
    let cells = squarify(&node.children, inner, ratio, visible_min);
    for (i, cell) in cells.into_iter().enumerate() {
        let child = cell.node;
        let index = *serial;
        *serial += 1;
        let r = Rect::new(
            cell.rect.x + gap / 2.0,
            cell.rect.y + gap / 2.0,
            (cell.rect.w - gap).max(0.0),
            (cell.rect.h - gap).max(0.0),
        );
        let base = inherited.unwrap_or_else(|| ctx.theme.series_color(i));
        let col = item_color(
            child.item,
            color(opt, "itemStyle.color")
                .filter(|_| depth > 0)
                .unwrap_or(base),
        );
        let leaf = child.children.is_empty() || depth + 1 >= max_depth;
        let border_c = at(child.item, "itemStyle.borderColor")
            .or_else(|| {
                crate::option::list(opt, "levels")
                    .get(depth + 1)
                    .and_then(|l| at(l, "itemStyle.borderColor"))
            })
            .and_then(Value::as_str)
            .and_then(Color::parse)
            .or(color(opt, "itemStyle.borderColor"))
            .unwrap_or(ctx.theme.surface);
        scene.rect(r, Fill::Solid(if leaf { col } else { border_c }));
        if !leaf {
            walk(
                ctx,
                scene,
                out,
                s,
                child,
                r,
                depth + 1,
                Some(col),
                serial,
                max_depth,
            );
            continue;
        }
        let hovered = ctx
            .hover
            .is_some_and(|(si, ii)| si == s.index && ii == index);
        if hovered {
            scene.rounded(
                r,
                0.0,
                None,
                Some(Stroke {
                    color: ctx.theme.text_primary.with_alpha(0.6),
                    width: 2.0,
                }),
            );
        }
        if flag(opt, "label.show").unwrap_or(true) && r.w > 20.0 && r.h > 16.0 {
            let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
            let text_w = ctx.measure.width(&child.name, size, false);
            if text_w + 10.0 <= r.w {
                scene.text(Text {
                    at: crate::scene::Point::new(r.x + 5.0, r.y + 5.0),
                    text: child.name.clone(),
                    size,
                    color: color(opt, "label.color").unwrap_or(Color::WHITE),
                    align: Align::Left,
                    baseline: Baseline::Top,
                    bold: false,
                    rotate: 0.0,
                });
            }
        }
        out.hits.push(Hit {
            series: s.index,
            index,
            shape: HitShape::Rect(r),
            series_name: s.display_name().into(),
            name: child.name.clone(),
            value: number(child.value).into(),
            percent: None,
            color: col,
            raw: child
                .item
                .get("value")
                .cloned()
                .unwrap_or(Value::Null)
                .into(),
        });
    }
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let mut tree = root(opt);
    tree.sort(text(opt, "sort"));
    let b = boxed(
        opt,
        json!({"left": 20, "top": 50, "right": 20, "bottom": 50}),
        area,
    );
    let grow = ctx.grow();
    let b = Rect::new(b.x, b.y, b.w * grow.max(0.01), b.h);
    let max_depth = num(opt, "leafDepth").map_or(usize::MAX, |d| d.max(1.0) as usize);
    let mut serial = 0;
    walk(
        ctx,
        scene,
        out,
        s,
        &tree,
        b,
        0,
        None,
        &mut serial,
        max_depth,
    );
}
