//! Pie and doughnut series.
//!
//! Ported from ECharts `src/chart/pie/pieLayout.ts` (angles, `minAngle`,
//! `padAngle`, `roseType`), `src/chart/pie/labelLayout.ts` (outer labels,
//! their two-segment lines and the per-side overlap shift),
//! `src/chart/pie/PieView.ts` (the expansion entrance, the hover scale) and
//! `src/chart/pie/PieSeries.ts` (defaults).

use crate::data::{Shape, series_data};
use crate::layout::{Fields, template};
use crate::model::{Ctx, Hit, HitShape, Layout, fill_of};
use crate::number::{add_commas, parse_percent, round};
use crate::option::{at, flag, num, text};
use crate::scene::{Align, Baseline, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::Value;
use std::f64::consts::{PI, TAU};

/// A pie's items: name, value, the colour it takes, its own option.
pub struct Slice {
    pub name: String,
    pub value: f64,
    pub color: crate::color::Color,
    pub item: Option<Value>,
}

/// The items of a pie series, coloured by item as `colorBy: 'data'` does.
pub fn slices(ctx: &Ctx, series: &Value, nth: usize) -> Vec<Slice> {
    let data = series_data(series, &ctx.datasets, Shape::Named, nth);
    data.into_iter()
        .enumerate()
        .map(|(i, d)| {
            let value = d.get(0).num().unwrap_or(f64::NAN);
            let name = d.name.clone().unwrap_or_default();
            let style = d.item.as_ref().and_then(|v| v.get("itemStyle"));
            let color = style
                .and_then(|s| crate::option::color(s, "color"))
                .unwrap_or_else(|| ctx.theme.series_color(i));
            Slice {
                name,
                value,
                color,
                item: d.item,
            }
        })
        .collect()
}

pub fn layout(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect) {
    let mut nth = 0;
    for s in ctx.series().into_iter().filter(|s| s.kind == "pie") {
        let on_dataset = s.opt.get("data").is_none();
        pie(ctx, scene, out, area, s.index, s.opt, nth, s.display_name());
        if on_dataset {
            nth += 1;
        }
    }
}

struct Laid {
    k: usize,
    a0: f64,
    a1: f64,
    r0: f64,
    r1: f64,
}

#[allow(clippy::too_many_arguments)]
fn pie(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    area: Rect,
    si: usize,
    opt: &Value,
    nth: usize,
    series_name: &str,
) {
    let items = slices(ctx, opt, nth);
    let (w, h) = (area.w, area.h);
    let center = match opt.get("center") {
        Some(Value::Array(c)) if c.len() == 2 => (
            parse_percent(&c[0], w).unwrap_or(w / 2.0),
            parse_percent(&c[1], h).unwrap_or(h / 2.0),
        ),
        _ => (w / 2.0, h / 2.0),
    };
    let c = Point::new(area.x + center.0, area.y + center.1);
    let half = w.min(h) / 2.0;
    let (mut r0, mut r1) = match opt.get("radius") {
        Some(Value::Array(r)) if r.len() == 2 => (
            parse_percent(&r[0], half).unwrap_or(0.0),
            parse_percent(&r[1], half).unwrap_or(half * 0.5),
        ),
        Some(v @ (Value::Number(_) | Value::String(_))) => {
            (0.0, parse_percent(v, half).unwrap_or(half * 0.5))
        }
        _ => (0.0, half * 0.5),
    };
    if r0 > r1 {
        std::mem::swap(&mut r0, &mut r1);
    }
    let clockwise = flag(opt, "clockwise").unwrap_or(true);
    let dir = if clockwise { 1.0 } else { -1.0 };
    let start = -num(opt, "startAngle").unwrap_or(90.0).to_radians();
    let end_angle = match opt.get("endAngle") {
        Some(Value::Number(n)) => Some(-n.as_f64().unwrap_or(0.0).to_radians()),
        _ => None,
    };
    let total_angle = end_angle.map_or(TAU, |e| (e - start).abs().min(TAU));
    let min_angle = num(opt, "minAngle").unwrap_or(0.0).to_radians();
    let pad = num(opt, "padAngle").unwrap_or(0.0).to_radians();
    let rose = text(opt, "roseType");

    // Values, tweened; hidden ones count as nothing.
    let values: Vec<f64> = items
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let v = if ctx.hidden.contains(&s.name) || !s.value.is_finite() {
                0.0
            } else {
                s.value.max(0.0)
            };
            ctx.tween_value(si, k, 0, v)
        })
        .collect();
    let sum: f64 = values.iter().sum();
    let shown = values.iter().filter(|v| **v > 0.0).count().max(1) as f64;
    let max = values.iter().copied().fold(0.0, f64::max);
    let grow = ctx.grow();
    let sweep_total = total_angle * grow;
    let pad_total = pad * shown;
    let available = (sweep_total - pad_total).max(0.0);
    // minAngle takes from the others.
    let mut angles: Vec<f64> = values
        .iter()
        .map(|v| {
            if sum == 0.0 {
                if *v == 0.0 && sum == 0.0 {
                    available / items.len().max(1) as f64
                } else {
                    0.0
                }
            } else if rose == Some("area") {
                if *v > 0.0 { available / shown } else { 0.0 }
            } else {
                v / sum * available
            }
        })
        .collect();
    if min_angle > 0.0 {
        let small: f64 = angles
            .iter()
            .filter(|a| **a > 0.0 && **a < min_angle)
            .map(|a| min_angle - a)
            .sum();
        let big: f64 = angles.iter().filter(|a| **a >= min_angle).sum();
        if big > 0.0 && small < big {
            for a in &mut angles {
                if *a > 0.0 && *a < min_angle {
                    *a = min_angle;
                } else if *a >= min_angle {
                    *a -= small * (*a / big);
                }
            }
        }
    }
    let mut laid = Vec::new();
    let mut a = start;
    for (k, ang) in angles.iter().enumerate() {
        if *ang <= 0.0 && values[k] <= 0.0 {
            continue;
        }
        let a0 = a;
        let a1 = a + dir * ang;
        a = a1 + dir * pad;
        let rr = match rose {
            Some(_) if max > 0.0 => r0 + (r1 - r0) * (values[k] / max),
            _ => r1,
        };
        laid.push(Laid {
            k,
            a0: a0.min(a1),
            a1: a0.max(a1),
            r0,
            r1: rr,
        });
    }

    let border_w =
        num(opt, "itemStyle.borderWidth").unwrap_or(if r0 > 0.0 || pad > 0.0 { 0.0 } else { 1.0 });
    let border_c = crate::option::color(opt, "itemStyle.borderColor").unwrap_or(ctx.theme.surface);
    let radius_corner = num(opt, "itemStyle.borderRadius").unwrap_or(0.0);
    let scale_size = num(opt, "emphasis.scaleSize").unwrap_or(5.0);
    let label_show = flag(opt, "label.show").unwrap_or(true);
    let label_pos = text(opt, "label.position").unwrap_or("outside");
    let fmt = text(opt, "label.formatter").unwrap_or("{b}");
    let first = scene.len();
    let mut labels: Vec<(usize, Point, f64, String)> = Vec::new();
    for l in &laid {
        let s = &items[l.k];
        let hovered = ctx.hover == Some((si, l.k));
        let selected = s
            .item
            .as_ref()
            .and_then(|i| i.get("selected"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mid = (l.a0 + l.a1) / 2.0;
        let shift = if selected {
            num(opt, "selectedOffset").unwrap_or(10.0)
        } else {
            0.0
        };
        let cc = Point::new(c.x + shift * mid.cos(), c.y + shift * mid.sin());
        let r1 = if hovered { l.r1 + scale_size } else { l.r1 };
        let mut path = sector(cc, l.r0, r1, l.a0, l.a1, radius_corner);
        path.close();
        let style = s.item.as_ref().and_then(|v| v.get("itemStyle"));
        let fill = fill_of(
            style.and_then(|st| st.get("color")),
            Rect::new(cc.x - r1, cc.y - r1, r1 * 2.0, r1 * 2.0),
            s.color,
        );
        let opacity = style
            .and_then(|st| num(st, "opacity"))
            .or(num(opt, "itemStyle.opacity"))
            .unwrap_or(1.0) as f32;
        let stroke = (border_w > 0.0 && l.a1 - l.a0 < TAU - 1e-6).then_some(Stroke {
            color: border_c,
            width: border_w,
        });
        scene.marks.push(crate::scene::Mark::Path {
            path,
            fill: Some(fill.faded(opacity)),
            stroke,
        });
        let total: f64 = values.iter().sum();
        let pct = if total > 0.0 {
            round(values[l.k] / total * 100.0, 2)
        } else {
            0.0
        };
        let value_text = add_commas(round(s.value, 10));
        let pct_text = crate::number::js_number(pct);
        out.hits.push(Hit {
            series: si,
            index: l.k,
            shape: HitShape::Sector {
                c: cc,
                r0: l.r0,
                r1,
                a0: l.a0,
                a1: l.a1,
            },
            series_name: series_name.into(),
            name: s.name.clone(),
            value: value_text.clone().into(),
            percent: Some(pct_text.clone()),
            color: s.color,
            raw: serde_json::json!(s.value).into(),
        });
        if label_show && grow >= 1.0 {
            let label = template(
                fmt,
                &Fields {
                    series: series_name,
                    name: &s.name,
                    value: &value_text,
                    percent: &pct_text,
                },
            );
            labels.push((l.k, cc, mid, label));
        }
    }
    scene.fade_from(first, ctx.entrance_opacity());

    // Labels.
    let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
    let color = crate::option::color(opt, "label.color");
    if label_pos == "inside" || label_pos == "inner" || label_pos == "center" {
        for (k, cc, mid, label) in labels {
            let l = laid.iter().find(|l| l.k == k).unwrap();
            let (at_pt, text_color) = if label_pos == "center" {
                (c, color.unwrap_or(ctx.theme.text_primary))
            } else {
                let r = (l.r0 + l.r1) / 2.0;
                (
                    Point::new(cc.x + r * mid.cos(), cc.y + r * mid.sin()),
                    color.unwrap_or(ctx.theme.text_on(items[k].color)),
                )
            };
            scene.text(Text {
                at: at_pt,
                text: label,
                size,
                color: text_color,
                align: Align::Center,
                baseline: Baseline::Middle,
                bold: false,
                rotate: 0.0,
            });
        }
        return;
    }
    let len1 = num(opt, "labelLine.length").unwrap_or(15.0);
    let len2 = num(opt, "labelLine.length2").unwrap_or(30.0);
    let line_show = flag(opt, "labelLine.show").unwrap_or(true);
    let line_h = f64::from(size) * 1.3;
    // (side, y, the bend, the edge point, label, colour)
    struct Outer {
        right: bool,
        y: f64,
        edge: Point,
        bend: Point,
        label: String,
        color: crate::color::Color,
    }
    let mut outer: Vec<Outer> = labels
        .into_iter()
        .map(|(k, cc, mid, label)| {
            let l = laid.iter().find(|l| l.k == k).unwrap();
            let (cos, sin) = (mid.cos(), mid.sin());
            let edge = Point::new(cc.x + l.r1 * cos, cc.y + l.r1 * sin);
            let bend = Point::new(cc.x + (l.r1 + len1) * cos, cc.y + (l.r1 + len1) * sin);
            Outer {
                right: cos >= 0.0,
                y: bend.y,
                edge,
                bend,
                label,
                color: items[k].color,
            }
        })
        .collect();
    // avoidLabelOverlap: push labels apart on each side, then pull back into view.
    if flag(opt, "avoidLabelOverlap").unwrap_or(true) {
        for right in [false, true] {
            let mut side: Vec<&mut Outer> = outer.iter_mut().filter(|o| o.right == right).collect();
            side.sort_by(|a, b| a.y.total_cmp(&b.y));
            for i in 1..side.len() {
                let min = side[i - 1].y + line_h;
                if side[i].y < min {
                    side[i].y = min;
                }
            }
            if let Some(last) = side.last() {
                let over = last.y - (area.bottom() - line_h / 2.0);
                if over > 0.0 {
                    for o in side.iter_mut() {
                        o.y -= over;
                    }
                    for i in (0..side.len().saturating_sub(1)).rev() {
                        let max = side[i + 1].y - line_h;
                        if side[i].y > max {
                            side[i].y = max;
                        }
                    }
                }
            }
        }
    }
    for o in outer {
        let bend = Point::new(o.bend.x, o.y);
        let end = Point::new(
            if o.right {
                bend.x + len2
            } else {
                bend.x - len2
            },
            o.y,
        );
        if line_show {
            let line_color =
                crate::option::color(opt, "labelLine.lineStyle.color").unwrap_or(o.color);
            let mut p = Path::new();
            p.move_to(o.edge);
            p.line_to(bend);
            p.line_to(end);
            scene.stroke_path(
                p,
                Stroke {
                    color: line_color,
                    width: 1.0,
                },
            );
        }
        let pad = 5.0;
        scene.text(Text {
            at: Point::new(if o.right { end.x + pad } else { end.x - pad }, o.y),
            text: o.label,
            size,
            color: color.unwrap_or(ctx.theme.text_primary),
            align: if o.right { Align::Left } else { Align::Right },
            baseline: Baseline::Middle,
            bold: false,
            rotate: 0.0,
        });
    }
}

/// A ring sector from `a0` to `a1` (screen radians, `a0 < a1`).
pub fn sector(c: Point, r0: f64, r1: f64, a0: f64, a1: f64, corner: f64) -> Path {
    let mut p = Path::new();
    let _ = corner;
    if a1 - a0 >= TAU - 1e-9 {
        p.arc(c, r1, 0.0, PI, true);
        p.arc(c, r1, PI, TAU, false);
        p.close();
        if r0 > 0.0 {
            p.arc(c, r0, TAU, PI, true);
            p.arc(c, r0, PI, 0.0, false);
            p.close();
        }
        return p;
    }
    p.arc(c, r1, a0, a1, true);
    if r0 > 0.0 {
        p.arc(c, r0, a1, a0, false);
    } else {
        p.line_to(c);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sector_is_closed_round_its_centre() {
        let p = sector(Point::new(0.0, 0.0), 0.0, 10.0, 0.0, PI / 2.0, 0.0);
        assert!(p.segs.len() >= 3);
    }
}
