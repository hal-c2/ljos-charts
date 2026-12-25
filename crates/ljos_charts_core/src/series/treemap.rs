//! Treemap series.
//!
//! Ported from ECharts `src/chart/treemap/treemapLayout.ts` (squarify: rows
//! of children added while the worst aspect ratio does not get worse, with
//! `squareRatio` the golden ratio; children inset by the border and gap),
//! `TreemapSeries.ts` (the defaults: a box 20/50/20/50, descending,
//! `visibleMin` 10, labels inside in white, the first level coloured from
//! the palette and the levels below inheriting it, `nodeClick`
//! `zoomToNode`, `zoomToNodeRatio` 0.32²), `TreemapView.ts` (a click drills
//! into a node cut off by `leafDepth` and zooms to any other;
//! `treemapLayout.ts` `estimateRootSize` and `calculateRootPosition` for
//! the zoom) and `Breadcrumb.ts` (the path from the root, its arrows and
//! where it sits). Not ported: the roam, and labels on the upper levels.

use super::{Node, boxed, formatted, item_color, number, root};
use crate::color::Color;
use crate::model::{Action, ActionArea, Ctx, Hit, HitShape, Layout, NodePath, SeriesRef};
use crate::option::{at, color, flag, num, text};
use crate::scene::{Align, Baseline, Fill, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};

struct Cell<'n, 'a> {
    /// Where the child is among its parent's (sorted) children.
    pos: usize,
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
                    pos: *i,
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

/// A node laid out: where it is, relative to the view root's corner.
struct Placed<'n, 'a> {
    node: &'n Node<'a>,
    path: NodePath,
    rect: Rect,
    color: Color,
    border: Color,
    /// Drawn as a leaf: no children, or `leafDepth` cuts them off.
    leaf: bool,
}

/// The style a node's level gives `path`: the item's own, its level's
/// (`levels[depth]`), else the series'.
fn style<'v>(opt: &'v Value, item: &'v Value, depth: usize, path: &str) -> Option<&'v Value> {
    at(item, path)
        .or_else(|| {
            crate::option::list(opt, "levels")
                .get(depth)
                .and_then(|l| at(l, path))
        })
        .or_else(|| at(opt, path))
}

/// The colour a child at `pos` of a node at `depth` takes: its own, the
/// series' below the first level, else what it inherits (the palette's
/// `pos`th on the first level).
fn child_color(
    ctx: &Ctx,
    opt: &Value,
    child: &Node,
    pos: usize,
    depth: usize,
    inherited: Option<Color>,
) -> Color {
    let base = inherited.unwrap_or_else(|| ctx.theme.series_color(pos));
    item_color(
        child.item,
        color(opt, "itemStyle.color")
            .filter(|_| depth > 0)
            .unwrap_or(base),
    )
}

#[allow(clippy::too_many_arguments)]
fn lay<'n, 'a>(
    ctx: &Ctx,
    opt: &Value,
    node: &'n Node<'a>,
    path: &NodePath,
    rect: Rect,
    depth: usize,
    inherited: Option<Color>,
    max_depth: usize,
    out: &mut Vec<Placed<'n, 'a>>,
) {
    let gap = style(opt, node.item, depth, "itemStyle.gapWidth")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let border = style(opt, node.item, depth, "itemStyle.borderWidth")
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
    for cell in squarify(&node.children, inner, ratio, visible_min) {
        let child = cell.node;
        let r = Rect::new(
            cell.rect.x + gap / 2.0,
            cell.rect.y + gap / 2.0,
            (cell.rect.w - gap).max(0.0),
            (cell.rect.h - gap).max(0.0),
        );
        let col = child_color(ctx, opt, child, cell.pos, depth, inherited);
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
        let leaf = child.children.is_empty() || depth + 1 >= max_depth;
        let mut child_path = path.clone();
        child_path.push(child.at);
        out.push(Placed {
            node: child,
            path: child_path.clone(),
            rect: r,
            color: col,
            border: border_c,
            leaf,
        });
        if !leaf {
            lay(
                ctx,
                opt,
                child,
                &child_path,
                r,
                depth + 1,
                Some(col),
                max_depth,
                out,
            );
        }
    }
}

/// `estimateRootSize`: how large the view root is laid out for `target`
/// to take `zoomToNodeRatio` of the box, from its share of each parent up
/// to the view root.
fn root_size(
    opt: &Value,
    view: &Node,
    target: &[usize],
    depth: usize,
    size: (f64, f64),
) -> (f64, f64) {
    let view_area = size.0 * size.1;
    let mut area = view_area * num(opt, "zoomToNodeRatio").unwrap_or(0.32 * 0.32);
    // The chain from the view root down to the target.
    let mut chain = vec![view];
    for at in target {
        let Some(next) = chain.last().unwrap().children.iter().find(|c| c.at == *at) else {
            return size;
        };
        chain.push(next);
    }
    for (i, pair) in chain.windows(2).enumerate().rev() {
        let (parent, node) = (pair[0], pair[1]);
        let sum: f64 = parent.children.iter().map(|c| c.value).sum();
        if node.value == 0.0 {
            return size;
        }
        area *= sum / node.value;
        let border = style(opt, parent.item, depth + i, "itemStyle.borderWidth")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        area += 4.0 * border * border + 3.0 * border * area.sqrt();
        area = area.min(f64::MAX / 4.0);
    }
    let scale = (area.max(view_area) / view_area).sqrt();
    (size.0 * scale, size.1 * scale)
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let mut tree = root(opt);
    tree.sort(text(opt, "sort"));
    let (mut top, mut bottom) = crate::component::margins(ctx, 50.0, 50.0);
    if at(opt, "breadcrumb.top").is_some_and(|v| !v.is_null()) {
        top += crumb_more(ctx, opt);
    } else {
        bottom += crumb_more(ctx, opt);
    }
    let b = boxed(
        opt,
        json!({"left": 20, "top": top, "right": 20, "bottom": bottom}),
        area,
    );
    let grow = ctx.grow(opt, super::marks(opt));
    let b = Rect::new(b.x, b.y, b.w * grow.max(0.01), b.h);
    let max_depth = num(opt, "leafDepth").map_or(usize::MAX, |d| d.max(1.0) as usize);
    let view = ctx.views.get(&s.index);
    let root_path: NodePath = view
        .map(|v| v.root.clone())
        .filter(|p| tree.find(p).is_some())
        .unwrap_or_default();
    let view_root = tree.find(&root_path).unwrap_or(&tree);
    let target: Option<NodePath> = view
        .and_then(|v| v.target.clone())
        .filter(|t| t.starts_with(&root_path) && tree.find(t).is_some());

    // The colour the view root's children inherit, from the root down.
    let mut inherited = None;
    let mut node = &tree;
    for (depth, at) in root_path.iter().enumerate() {
        let Some(pos) = node.children.iter().position(|c| c.at == *at) else {
            break;
        };
        let child = &node.children[pos];
        inherited = Some(child_color(ctx, opt, child, pos, depth, inherited));
        node = child;
    }
    let depth = root_path.len();
    // `leafDepth` counts from the view root.
    let max_depth = max_depth.saturating_add(depth);

    let below = target
        .as_ref()
        .map(|t| &t[root_path.len()..])
        .unwrap_or(&[]);
    let size = if below.is_empty() {
        (b.w, b.h)
    } else {
        root_size(opt, view_root, below, depth, (b.w, b.h))
    };
    let mut placed = Vec::new();
    lay(
        ctx,
        opt,
        view_root,
        &root_path,
        Rect::new(0.0, 0.0, size.0, size.1),
        depth,
        inherited,
        max_depth,
        &mut placed,
    );
    // `calculateRootPosition`: the target's centre at the box's.
    let (dx, dy) = target
        .as_ref()
        .and_then(|t| placed.iter().find(|p| &p.path == t))
        .map_or((0.0, 0.0), |p| {
            (
                b.w / 2.0 - (p.rect.x + p.rect.w / 2.0),
                b.h / 2.0 - (p.rect.y + p.rect.h / 2.0),
            )
        });
    let animates = ctx.series_animates(opt, placed.len());
    let click = match opt.get("nodeClick") {
        Some(Value::Bool(false)) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        _ => Some("zoomToNode"),
    };
    let held = |index: usize, path: &NodePath| {
        ctx.blur_item(s, |focus, h| {
            index == h
                || placed.get(h).is_some_and(|at| match focus {
                    "ancestor" => at.path.starts_with(path),
                    "descendant" => path.starts_with(&at.path),
                    "relative" => at.path.starts_with(path) || path.starts_with(&at.path),
                    _ => false,
                })
        })
    };
    let mut drawn: Vec<(Rect, &NodePath)> = Vec::new();
    for (index, p) in placed.iter().enumerate() {
        let mut r = Rect::new(b.x + dx + p.rect.x, b.y + dy + p.rect.y, p.rect.w, p.rect.h);
        if animates {
            let key = crate::model::path_key(&p.path);
            r = Rect::new(
                ctx.tween_value(s.index, key, 0, r.x),
                ctx.tween_value(s.index, key, 1, r.y),
                ctx.tween_value(s.index, key, 2, r.w),
                ctx.tween_value(s.index, key, 3, r.h),
            );
        }
        let Some(r) = r.intersect(&area) else {
            continue;
        };
        drawn.push((r, &p.path));
        let first = scene.len();
        scene.rect(r, Fill::Solid(if p.leaf { p.color } else { p.border }));
        // `findTarget` takes the deepest node under the pointer, so a node
        // pushed later (deeper) is found first.
        let action = if p.leaf && !p.node.children.is_empty() {
            Some(Action::RootToNode(p.path.clone()))
        } else if click == Some("zoomToNode") {
            Some(Action::ZoomToNode(p.path.clone()))
        } else {
            None
        };
        if let Some(action) = action {
            out.actions.push(ActionArea {
                series: s.index,
                shape: HitShape::Rect(r),
                action,
                label: None,
            });
        }
        if !p.leaf {
            scene.fade_from(first, held(index, &p.path));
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
        let name = &p.node.name;
        let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
        let line = f64::from(size) + 4.0;
        if flag(opt, "label.show").unwrap_or(true) && r.w > 20.0 && r.h > line {
            let words =
                formatted(s, name, &number(p.node.value), "").unwrap_or_else(|| name.clone());
            let text_w = ctx.measure.width(&words, size, false);
            if text_w + 10.0 <= r.w {
                scene.text(Text {
                    at: Point::new(r.x + 5.0, r.y + 5.0),
                    text: words,
                    size,
                    color: color(opt, "label.color").unwrap_or(Color::WHITE),
                    align: Align::Left,
                    baseline: Baseline::Top,
                    bold: false,
                    rotate: 0.0,
                });
            }
        }
        scene.fade_from(first, held(index, &p.path));
        out.hits.push(Hit {
            series: s.index,
            index,
            shape: HitShape::Rect(r),
            series_name: s.display_name().into(),
            name: name.clone(),
            value: number(p.node.value).into(),
            percent: None,
            color: p.color,
            raw: p
                .node
                .item
                .get("value")
                .cloned()
                .unwrap_or(Value::Null)
                .into(),
        });
    }

    // The breadcrumb ends at the node zoomed to; else at the view root
    // when `leafDepth` is set; else at the deepest node under the chart's
    // centre, as `_renderBreadcrumb` finds it.
    let centre = Point::new(area.x + area.w / 2.0, area.y + area.h / 2.0);
    let tail: NodePath = target.clone().unwrap_or_else(|| {
        if num(opt, "leafDepth").is_some() {
            root_path.clone()
        } else {
            drawn
                .iter()
                .rev()
                .find(|(r, _)| r.contains(centre))
                .map(|(_, p)| (*p).clone())
                .unwrap_or_default()
        }
    });
    breadcrumb(ctx, scene, out, area, s, &tree, &root_path, &tail);
}

/// How much higher than ECharts' the breadcrumb is for the theme's text.
fn crumb_more(ctx: &Ctx, opt: &Value) -> f64 {
    let own = at(opt, "breadcrumb.height").is_some()
        || at(opt, "breadcrumb.itemStyle.textStyle.fontSize").is_some();
    if own || flag(opt, "breadcrumb.show") == Some(false) {
        0.0
    } else {
        f64::from((ctx.theme.font_size - 12.0).max(0.0))
    }
}

/// `Breadcrumb.ts`: the path from the root to `tail` as arrows, centred
/// at the bottom; a click on one goes up to it (`treemapRootToNode`) or,
/// when below the view root, zooms to it.
#[allow(clippy::too_many_arguments)]
fn breadcrumb(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    area: Rect,
    s: &SeriesRef,
    tree: &Node,
    root_path: &[usize],
    tail: &[usize],
) {
    const TEXT_PADDING: f64 = 8.0;
    const ITEM_GAP: f64 = 8.0;
    const ARROW: f64 = 5.0;
    let opt = s.opt;
    if flag(opt, "breadcrumb.show") == Some(false) {
        return;
    }
    let height = num(opt, "breadcrumb.height").unwrap_or_else(|| 22.0 + crumb_more(ctx, opt));
    let empty = num(opt, "breadcrumb.emptyItemWidth").unwrap_or(25.0);
    let size = ctx.font(
        at(opt, "breadcrumb.itemStyle.textStyle"),
        ctx.theme.font_size,
    );
    // From the root to the tail.
    let mut items: Vec<(NodePath, String)> = vec![(Vec::new(), s.display_name().to_owned())];
    let mut node = tree;
    for (i, at) in tail.iter().enumerate() {
        let Some(next) = node.children.iter().find(|c| c.at == *at) else {
            break;
        };
        items.push((tail[..=i].to_vec(), next.name.clone()));
        node = next;
    }
    let mut widths: Vec<(f64, Option<&str>)> = items
        .iter()
        .map(|(_, t)| {
            let w = (ctx.measure.width(t, size, false) + TEXT_PADDING * 2.0).max(empty);
            (w, Some(t.as_str()))
        })
        .collect();
    let mut total: f64 = widths.iter().map(|(w, _)| w + ITEM_GAP).sum();
    // Too wide: the items from the root on lose their text.
    for w in &mut widths {
        if total <= area.w {
            break;
        }
        total -= w.0 - empty;
        *w = (empty, None);
    }
    let width: f64 =
        widths.iter().map(|(w, _)| w).sum::<f64>() + ITEM_GAP * (widths.len() as f64 - 1.0);
    // It is in the middle of the bottom, unless told of another edge.
    let edge = |k: &str| at(opt, &format!("breadcrumb.{k}")).filter(|v| !v.is_null());
    let or = |own: Option<&Value>, other: &str, default: Value| match own {
        None if edge(other).is_none() => default,
        own => own.cloned().unwrap_or(Value::Null),
    };
    let box_ = crate::layout::place(
        &json!({
            "left": or(edge("left"), "right", json!("center")),
            "right": edge("right"),
            "top": edge("top"),
            "bottom": or(edge("bottom"), "top", json!(15)),
            "width": width,
            "height": height,
        }),
        area,
        (area.w, area.h),
    );
    let fill = color(opt, "breadcrumb.itemStyle.color").unwrap_or(ctx.theme.shade);
    let text_color =
        color(opt, "breadcrumb.itemStyle.textStyle.color").unwrap_or(ctx.theme.text_secondary);
    let last = items.len() - 1;
    let mut x = box_.x;
    let y = box_.y;
    for (i, ((path, name), (w, label))) in items.iter().zip(&widths).enumerate() {
        let (head, tail_item) = (i == 0, i == last);
        let left = if head { x } else { x - ARROW };
        let mut shape = Path::new();
        shape.move_to(Point::new(left, y));
        shape.line_to(Point::new(x + w, y));
        if !tail_item {
            shape.line_to(Point::new(x + w + ARROW, y + height / 2.0));
        }
        shape.line_to(Point::new(x + w, y + height));
        shape.line_to(Point::new(left, y + height));
        if !head {
            shape.line_to(Point::new(x, y + height / 2.0));
        }
        shape.close();
        scene.fill_path(shape, Fill::Solid(fill));
        if let Some(label) = label {
            scene.text(Text {
                at: Point::new(x + w / 2.0, y + height / 2.0),
                text: (*label).to_owned(),
                size,
                color: text_color,
                align: Align::Center,
                baseline: Baseline::Middle,
                bold: false,
                rotate: 0.0,
            });
        }
        let above = path.len() < root_path.len() && root_path.starts_with(path);
        out.actions.push(ActionArea {
            series: s.index,
            shape: HitShape::Rect(Rect::new(x, y, *w, height)),
            action: if above {
                Action::RootToNode(path.clone())
            } else {
                Action::ZoomToNode(path.clone())
            },
            label: Some(format!("breadcrumb:{name}")),
        });
        x += w + ITEM_GAP;
    }
}
