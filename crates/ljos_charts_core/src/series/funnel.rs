//! Funnel series.
//!
//! Ported from ECharts `src/chart/funnel/funnelLayout.ts` (the trapezoids:
//! equal heights less the gaps, widths mapped linearly from the values,
//! sorted, aligned, each one's bottom the next one's top) and
//! `FunnelSeries.ts` / `FunnelView.ts` (the defaults: a box 80/60/80/65,
//! descending, labels outside on the right with a guide line, white
//! borders, one colour per item).

use super::{beside, boxed, item_color, number, value_of, widest};
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::number::parse_percent;
use crate::option::{at, color, flag, list, num, text};
use crate::scene::{Align, Baseline, Fill, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let theme = ctx.theme;
    let (top, bottom) = crate::component::margins(ctx, 60.0, 65.0);
    let all = list(opt, "data");
    let mut items: Vec<(usize, &Value, f64)> = all
        .iter()
        .enumerate()
        .filter(|(_, it)| !ctx.hidden.contains(text(it, "name").unwrap_or_default()))
        .filter_map(|(k, it)| Some((k, *it, value_of(it).or_else(|| it.as_f64())?)))
        .collect();
    if items.is_empty() {
        return;
    }
    let label_show = flag(opt, "label.show").unwrap_or(true);
    let label_pos = text(opt, "label.position").unwrap_or("outer");
    let label_inside = matches!(label_pos, "inside" | "inner" | "center");
    let label_left = matches!(label_pos, "left" | "outside-left");
    let line_len = num(opt, "labelLine.length").unwrap_or(20.0);
    // Room for the names beside the trapezoids, past their guide lines.
    let (mut left, mut right) = (80.0, 80.0);
    if label_show && !label_inside {
        let names = items.iter().filter_map(|(_, it, _)| text(it, "name"));
        let (plain, now) = widest(ctx, at(opt, "label"), names);
        let gap = line_len + 5.0;
        let side = if label_left { &mut left } else { &mut right };
        *side = beside(80.0, plain + gap, now + gap, area.w);
    }
    let b = boxed(
        opt,
        json!({"left": left, "top": top, "right": right, "bottom": bottom}),
        area,
    );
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
    let min_size = at(opt, "minSize")
        .and_then(|v| parse_percent(v, b.w))
        .unwrap_or(0.0);
    let max_size = at(opt, "maxSize")
        .and_then(|v| parse_percent(v, b.w))
        .unwrap_or(b.w);
    let gap = num(opt, "gap").unwrap_or(0.0);
    let n = items.len();
    let item_h = ((b.h - gap * (n as f64 - 1.0)) / n as f64).max(0.0);
    let align = text(opt, "funnelAlign").unwrap_or("center");
    let grow = ctx.grow();
    let width_of = |v: f64| {
        let t = if max == min {
            1.0
        } else {
            (v - min) / (max - min)
        };
        (min_size + (max_size - min_size) * t.clamp(0.0, 1.0)) * grow
    };
    let x_of = |w: f64| match align {
        "left" => b.x,
        "right" => b.x + b.w - w,
        _ => b.x + (b.w - w) / 2.0,
    };
    // Ascending is laid from the bottom up, so that the widest is still at
    // the top.
    let ascending = sort == "ascending";
    let total: f64 = items.iter().map(|i| i.2).sum();
    let border_w = num(opt, "itemStyle.borderWidth").unwrap_or(1.0);
    let border_c = color(opt, "itemStyle.borderColor").unwrap_or(theme.surface);
    let label_size = ctx.font(at(opt, "label"), theme.font_size);
    for (i, &(k, item, v)) in items.iter().enumerate() {
        let v = ctx.tween_value(s.index, k, 0, v);
        let w_top = width_of(v);
        let next = if ascending {
            if i == 0 { None } else { Some(items[i - 1].2) }
        } else {
            items.get(i + 1).map(|n| n.2)
        };
        let w_bottom = next.map_or(0.0, width_of);
        let (w_top, w_bottom) = if ascending {
            (w_bottom, w_top)
        } else {
            (w_top, w_bottom)
        };
        let slot = if ascending { n - 1 - i } else { i };
        let y0 = b.y + slot as f64 * (item_h + gap);
        let y1 = y0 + item_h;
        let pts = [
            Point::new(x_of(w_top), y0),
            Point::new(x_of(w_top) + w_top, y0),
            Point::new(x_of(w_bottom) + w_bottom, y1),
            Point::new(x_of(w_bottom), y1),
        ];
        let col = item_color(
            item,
            color(opt, "itemStyle.color").unwrap_or(theme.series_color(k)),
        );
        let hovered = ctx.hover.is_some_and(|(si, ii)| si == s.index && ii == k);
        let mut path = Path::polyline(&pts);
        path.close();
        let bounds = Rect::new(
            pts[0].x.min(pts[3].x),
            y0,
            (pts[1].x.max(pts[2].x) - pts[0].x.min(pts[3].x)).max(1.0),
            item_h,
        );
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
        if label_show && !name.is_empty() {
            let text_of = |t: &str| Text {
                at: Point::new(0.0, 0.0),
                text: t.to_owned(),
                size: label_size,
                color: theme.text_secondary,
                align: Align::Left,
                baseline: Baseline::Middle,
                bold: false,
                rotate: 0.0,
            };
            let mut t = text_of(&name);
            if label_inside {
                t.at = Point::new(pts.iter().map(|p| p.x).sum::<f64>() / 4.0, (y0 + y1) / 2.0);
                t.align = Align::Center;
                t.color = color(opt, "label.color").unwrap_or_else(|| theme.text_on(col));
            } else {
                let left = label_left;
                let (a, bb) = if left {
                    (pts[0], pts[3])
                } else {
                    (pts[1], pts[2])
                };
                let mid = Point::new((a.x + bb.x) / 2.0, (y0 + y1) / 2.0);
                let len = if left { -line_len } else { line_len };
                let end = Point::new(mid.x + len, mid.y);
                if flag(opt, "labelLine.show").unwrap_or(true) {
                    scene.line(
                        mid,
                        end,
                        Stroke {
                            color: col,
                            width: 1.0,
                        },
                    );
                }
                t.at = Point::new(if left { end.x - 5.0 } else { end.x + 5.0 }, mid.y);
                t.align = if left { Align::Right } else { Align::Left };
                t.color = color(opt, "label.color").unwrap_or(col);
            }
            scene.text(t);
        }
        out.hits.push(Hit {
            series: s.index,
            index: k,
            shape: HitShape::Rect(bounds),
            series_name: s.display_name().into(),
            name,
            value: number(v).into(),
            percent: (total > 0.0)
                .then(|| crate::number::js_number(crate::number::round(v / total * 100.0, 2))),
            color: col,
            raw: item.get("value").cloned().unwrap_or(Value::Null).into(),
        });
    }
}
