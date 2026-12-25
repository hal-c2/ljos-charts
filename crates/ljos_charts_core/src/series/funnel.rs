//! Funnel series.
//!
//! Ported from ECharts `src/chart/funnel/funnelLayout.ts` (the trapezoids:
//! equal heights less the gaps, widths mapped linearly from the values,
//! sorted, aligned, each one's bottom the next one's top, or from left to
//! right when `orient` is `horizontal`) and
//! `FunnelSeries.ts` / `FunnelView.ts` (the defaults: a box 80/60/80/65,
//! descending, labels outside on the right with a guide line, white
//! borders, one colour per item).

use super::{boxed_plain, formatted, item_color, number, value_of};
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::number::parse_percent;
use crate::option::{at, color, flag, item_value, items, num, text};
use crate::scene::{Align, Baseline, Fill, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let theme = ctx.theme;
    let (top, bottom) = crate::component::margins(ctx, 60.0, 65.0);
    let all = items(opt, "data");
    let mut items: Vec<(usize, &Value, f64)> = all
        .iter()
        .enumerate()
        .filter(|(_, it)| !ctx.hidden.contains(text(it, "name").unwrap_or_default()))
        .filter_map(|(k, it)| Some((k, *it, value_of(it)?)))
        .collect();
    if items.is_empty() {
        return;
    }
    let label_show = flag(opt, "label.show").unwrap_or(true);
    let label_pos = text(opt, "label.position").unwrap_or("outer");
    let label_inside = matches!(label_pos, "inside" | "inner" | "center");
    let horizontal = text(opt, "orient") == Some("horizontal");
    // Before the funnel, which is on its left or above it, else past it. A
    // place the way it goes has none, and falls to one that has.
    let label_before = match label_pos {
        "top" => true,
        "left" | "outside-left" | "bottom" => !horizontal,
        _ => false,
    };
    let line_len = num(opt, "labelLine.length").unwrap_or(20.0);
    let sort = text(opt, "sort").unwrap_or("descending");
    match sort {
        "ascending" => items.sort_by(|a, b| a.2.total_cmp(&b.2)),
        "none" => {}
        _ => items.sort_by(|a, b| b.2.total_cmp(&a.2)),
    }
    let data_min = items.iter().map(|i| i.2).fold(f64::INFINITY, f64::min);
    let data_max = items.iter().map(|i| i.2).fold(f64::NEG_INFINITY, f64::max);
    let min = num(opt, "min").unwrap_or(data_min.min(0.0));
    let max = num(opt, "max").unwrap_or(data_max);
    let gap = num(opt, "gap").unwrap_or(0.0);
    let n = items.len();
    let align = text(opt, "funnelAlign").unwrap_or("center");
    let grow = ctx.grow(opt, super::marks(opt));
    // Ascending has the narrowest first, so that each is as wide at its
    // start as the one before it is at its end.
    let ascending = sort == "ascending";
    let border_w = num(opt, "itemStyle.borderWidth").unwrap_or(1.0);
    let border_c = color(opt, "itemStyle.borderColor").unwrap_or(theme.surface);
    let label_size = ctx.font(at(opt, "label"), theme.font_size);
    // The item at `i` in the box `b`, the entrance `grow` through: the corners
    // from the top left round, or down the left side first when it goes to the
    // right, which is the same funnel with its axes changed over.
    let turned = |p: Point| if horizontal { Point::new(p.y, p.x) } else { p };
    let corners = |b: Rect, i: usize, grow: f64| {
        let b = if horizontal {
            Rect::new(b.y, b.x, b.h, b.w)
        } else {
            b
        };
        let size = |path: &str, default: f64| {
            at(opt, path)
                .and_then(|v| parse_percent(v, b.w))
                .unwrap_or(default)
        };
        let (min_size, max_size) = (size("minSize", 0.0), size("maxSize", b.w));
        let width_of = |v: f64| {
            let t = if max == min {
                1.0
            } else {
                (v - min) / (max - min)
            };
            (min_size + (max_size - min_size) * t.clamp(0.0, 1.0)) * grow
        };
        let x_of = |w: f64| match align {
            "left" | "top" => b.x,
            "right" | "bottom" => b.x + b.w - w,
            _ => b.x + (b.w - w) / 2.0,
        };
        let next = if ascending {
            if i == 0 { None } else { Some(items[i - 1].2) }
        } else {
            items.get(i + 1).map(|n| n.2)
        };
        let (own, next) = (width_of(items[i].2), next.map_or(0.0, width_of));
        let (w_top, w_bottom) = if ascending { (next, own) } else { (own, next) };
        let item_h = ((b.h - gap * (n as f64 - 1.0)) / n as f64).max(0.0);
        let y0 = b.y + i as f64 * (item_h + gap);
        let y1 = y0 + item_h;
        [
            Point::new(x_of(w_top), y0),
            Point::new(x_of(w_top) + w_top, y0),
            Point::new(x_of(w_bottom) + w_bottom, y1),
            Point::new(x_of(w_bottom), y1),
        ]
        .map(turned)
    };
    let total: f64 = items.iter().map(|i| i.2).sum();
    let share = |v: f64| {
        (total > 0.0).then(|| crate::number::js_number(crate::number::round(v / total * 100.0, 2)))
    };
    // Its label's words, where it has a name.
    let words = |item: &Value, v: f64| {
        let name = text(item, "name").filter(|name| !name.is_empty())?;
        let percent = share(v).unwrap_or_default();
        Some(formatted(s, name, &number(v), &percent).unwrap_or_else(|| name.to_owned()))
    };
    // Its name, and where the guide line to it starts, or in its middle.
    let name_at = |pts: &[Point; 4], words: String, size: f32| {
        let (from, away) = if label_inside {
            let mid = pts[0].lerp(pts[2], 0.5).lerp(pts[1].lerp(pts[3], 0.5), 0.5);
            (mid, 0.0)
        } else if label_before {
            (pts[0].lerp(pts[3], 0.5), -line_len - 5.0)
        } else {
            (pts[1].lerp(pts[2], 0.5), line_len + 5.0)
        };
        let (at, align) = match away {
            _ if horizontal => (Point::new(from.x, from.y + away), Align::Center),
            0.0 => (from, Align::Center),
            _ if label_before => (Point::new(from.x + away, from.y), Align::Right),
            _ => (Point::new(from.x + away, from.y), Align::Left),
        };
        let label = Text {
            at,
            text: words,
            size,
            color: theme.text_secondary,
            align,
            baseline: Baseline::Middle,
            bold: false,
            rotate: 0.0,
        };
        (from, label)
    };
    let own = boxed_plain(
        opt,
        json!({"left": 80, "top": top, "right": 80, "bottom": bottom}),
        area,
    );
    let b = if label_show {
        super::room(ctx, opt, at(opt, "label"), area, own, |b, size| {
            let named = items.iter().enumerate();
            named
                .filter_map(|(i, (_, item, v))| {
                    Some(name_at(&corners(b, i, 1.0), words(item, *v)?, size))
                })
                .collect()
        })
    } else {
        own
    };
    let moved = ctx.moves(s.index, opt, items.len());
    for (i, &(k, item, v)) in items.iter().enumerate() {
        // The shape moves, as far as its neighbours have to with it.
        let mut dim = 0;
        let pts = corners(b, i, grow).map(|p| {
            dim += 2;
            Point::new(moved(k, dim - 2, p.x, None), moved(k, dim - 1, p.y, None))
        });
        let col = item_color(
            item,
            color(opt, "itemStyle.color").unwrap_or(theme.series_color(k)),
        );
        let hovered = ctx.hover.is_some_and(|(si, ii)| si == s.index && ii == k);
        let mut path = Path::polyline(&pts);
        path.close();
        let edge = |of: fn(&Point) -> f64, pick: fn(f64, f64) -> f64| {
            pts[1..].iter().map(of).fold(of(&pts[0]), pick)
        };
        let (x0, y0) = (edge(|p| p.x, f64::min), edge(|p| p.y, f64::min));
        let (w, h) = (edge(|p| p.x, f64::max) - x0, edge(|p| p.y, f64::max) - y0);
        // One with no width still takes the pointer.
        let bounds = if horizontal {
            Rect::new(x0, y0, w, h.max(1.0))
        } else {
            Rect::new(x0, y0, w.max(1.0), h)
        };
        let first = scene.len();
        if hovered {
            scene.marks.push(crate::scene::Mark::Shadow {
                rect: bounds,
                radius: 0.0,
                blur: 10.0,
                color: theme.shadow,
            });
        }
        scene.fill_path(path.clone(), Fill::Solid(col));
        if border_w > 0.0 {
            scene.stroke_path(
                path,
                Stroke {
                    color: border_c,
                    width: border_w,
                },
            );
        }
        let name = text(item, "name").unwrap_or_default().to_owned();
        if let Some(words) = words(item, v).filter(|_| label_show) {
            let (from, mut t) = name_at(&pts, words, label_size);
            if label_inside {
                t.color = color(opt, "label.color").unwrap_or_else(|| theme.text_on(col));
            } else {
                let len = if label_before { -line_len } else { line_len };
                let end = if horizontal {
                    Point::new(from.x, from.y + len)
                } else {
                    Point::new(from.x + len, from.y)
                };
                if flag(opt, "labelLine.show").unwrap_or(true) {
                    scene.line(
                        from,
                        end,
                        Stroke {
                            color: col,
                            width: 1.0,
                        },
                    );
                }
                t.color = color(opt, "label.color").unwrap_or(col);
            }
            scene.text(t);
        }
        scene.fade_from(first, ctx.blur_item(s, |_, h| h == k));
        out.hits.push(Hit {
            series: s.index,
            index: k,
            shape: HitShape::Rect(bounds),
            series_name: s.display_name().into(),
            name,
            value: number(v).into(),
            percent: share(v),
            color: col,
            raw: item_value(item).clone().into(),
        });
    }
}
