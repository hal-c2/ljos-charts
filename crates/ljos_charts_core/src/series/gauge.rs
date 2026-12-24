//! Gauge series.
//!
//! Ported from ECharts `src/chart/gauge/GaugeSeries.ts` (the defaults: a
//! 75 % radius from 225° to −45°, ten splits of five ticks, a 10 px axis
//! line, the pointer at 60 % of the radius, the title and detail offset
//! below the centre) and `GaugeView.ts` (the axis line as one ring sector
//! per colour stop, split lines, ticks and labels around the inside, the
//! pointer, progress, title and detail), with `PointerPath.ts` (the
//! pointer's kite shape).

use super::{item_color, number, polar};
use crate::color::Color;
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::number::parse_percent;
use crate::option::{at, color, flag, list, num, text};
use crate::pie::sector;
use crate::scene::{Align, Baseline, Fill, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::Value;

/// The radius ECharts' pixel defaults are drawn for. A smaller dial draws
/// them smaller in proportion, or its labels run into its score; a larger
/// one keeps them.
const FULL_RADIUS: f64 = 120.0;

/// The `[[stop, colour]…]` of `axisLine.lineStyle.color`.
fn stops(s: &Value, ctx: &Ctx) -> Vec<(f64, Color)> {
    let out: Vec<(f64, Color)> = match at(s, "axisLine.lineStyle.color") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|p| {
                let p = p.as_array()?;
                Some((p.first()?.as_f64()?, Color::parse(p.get(1)?.as_str()?)?))
            })
            .collect(),
        _ => Vec::new(),
    };
    if out.is_empty() {
        vec![(1.0, ctx.theme.neutral(10))]
    } else {
        out
    }
}

/// `getColor(percent)`: the first stop at or past `p`.
fn stop_color(stops: &[(f64, Color)], p: f64) -> Color {
    stops
        .iter()
        .find(|(at, _)| *at >= p)
        .or(stops.last())
        .map_or(Color::BLACK, |(_, c)| *c)
}

/// `offsetCenter` as fractions of the radius.
fn offset(opt: &Value, path: &str, r: f64, default: (f64, f64)) -> (f64, f64) {
    match at(opt, path) {
        Some(Value::Array(a)) if a.len() == 2 => (
            parse_percent(&a[0], r).unwrap_or(default.0 * r),
            parse_percent(&a[1], r).unwrap_or(default.1 * r),
        ),
        _ => (default.0 * r, default.1 * r),
    }
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let theme = ctx.theme;
    let (c, _, r) = polar(opt, area, (0.0, "75%"));
    // What the option leaves out, in proportion to the dial; what it says
    // is the author's.
    let k = (r / FULL_RADIUS).min(1.0);
    let px = |path: &str, default: f64| num(opt, path).unwrap_or(default * k);
    let font = |path: &str, default: f32| ctx.font(at(opt, path), default * k as f32);
    // Screen angles (y down): ECharts negates the option's degrees.
    let a0 = -num(opt, "startAngle").unwrap_or(225.0).to_radians();
    let a1 = -num(opt, "endAngle").unwrap_or(-45.0).to_radians();
    let clockwise = flag(opt, "clockwise").unwrap_or(true);
    let a1 = a0 + crate::pie::sweep(a0, a1, clockwise);
    let min = num(opt, "min").unwrap_or(0.0);
    let max = num(opt, "max").unwrap_or(100.0);
    let span = if max == min { 1.0 } else { max - min };
    let angle_of = |v: f64| a0 + (a1 - a0) * ((v - min) / span).clamp(0.0, 1.0);
    let at_r = |a: f64, rr: f64| Point::new(c.x + rr * a.cos(), c.y + rr * a.sin());
    let stops = stops(opt, ctx);
    let line_w = px("axisLine.lineStyle.width", 10.0);

    if flag(opt, "axisLine.show").unwrap_or(true) {
        let mut prev = 0.0;
        for (p, col) in &stops {
            let p = p.clamp(0.0, 1.0);
            let (s0, s1) = (a0 + (a1 - a0) * prev, a0 + (a1 - a0) * p);
            let (lo, hi) = if s0 <= s1 { (s0, s1) } else { (s1, s0) };
            scene.fill_path(sector(c, r - line_w, r, lo, hi, 0.0), Fill::Solid(*col));
            prev = p;
        }
    }

    let split = num(opt, "splitNumber").unwrap_or(10.0).max(1.0) as usize;
    let sub = num(opt, "axisTick.splitNumber").unwrap_or(5.0).max(1.0) as usize;
    let split_len = px("splitLine.length", 10.0);
    let split_dist = px("splitLine.distance", 10.0);
    let tick_len = px("axisTick.length", 6.0);
    let tick_dist = px("axisTick.distance", 10.0);
    let label_dist = px("axisLabel.distance", 15.0);
    let label_size = font("axisLabel", theme.font_size);
    // A label is the text's colour; only `"auto"` takes the arc's at its place.
    let label_auto = text(opt, "axisLabel.color") == Some("auto");
    let label_color = color(opt, "axisLabel.color").unwrap_or(theme.text_secondary);
    let line_color = |path: &str, default: Color| {
        color(opt, &format!("{path}.lineStyle.color")).unwrap_or(default)
    };
    let mut dial = Vec::new();
    for i in 0..=split {
        let t = i as f64 / split as f64;
        let a = a0 + (a1 - a0) * t;
        if flag(opt, "splitLine.show").unwrap_or(true) {
            let d = split_dist + line_w;
            scene.line(
                at_r(a, r - d),
                at_r(a, r - d - split_len),
                Stroke {
                    color: line_color("splitLine", theme.neutral(70)),
                    width: px("splitLine.lineStyle.width", 3.0),
                },
            );
        }
        if flag(opt, "axisLabel.show").unwrap_or(true) {
            let v = crate::number::round(t * (max - min) + min, 10);
            let label = match at(opt, "axisLabel.formatter") {
                Some(Value::String(f)) => f.replace("{value}", &number(v)),
                _ => number(v.round()),
            };
            let rr = r - split_len - (label_dist + split_dist) - line_w;
            let (ux, uy) = (a.cos(), a.sin());
            let label = Text {
                at: at_r(a, rr),
                text: label,
                size: label_size,
                color: if label_auto {
                    stop_color(&stops, t).with_alpha(1.0)
                } else {
                    label_color
                },
                align: if ux < -0.4 {
                    Align::Left
                } else if ux > 0.4 {
                    Align::Right
                } else {
                    Align::Center
                },
                baseline: if uy < -0.8 {
                    Baseline::Top
                } else if uy > 0.8 {
                    Baseline::Bottom
                } else {
                    Baseline::Middle
                },
                bold: false,
                rotate: 0.0,
            };
            dial.push(crate::cartesian::label_box(ctx, &label));
            scene.text(label);
        }
        if i < split && flag(opt, "axisTick.show").unwrap_or(true) {
            for j in 1..sub {
                let a = a0 + (a1 - a0) * (i as f64 + j as f64 / sub as f64) / split as f64;
                let d = tick_dist + line_w;
                scene.line(
                    at_r(a, r - d),
                    at_r(a, r - d - tick_len),
                    Stroke {
                        color: line_color("axisTick", theme.neutral(60)),
                        width: num(opt, "axisTick.lineStyle.width").unwrap_or(1.0),
                    },
                );
            }
        }
    }

    let grow = ctx.grow();
    let data = list(opt, "data");
    let pointer_len = at(opt, "pointer.length")
        .and_then(|v| parse_percent(v, r))
        .unwrap_or(0.6 * r);
    let pointer_w = px("pointer.width", 6.0);
    let progress = flag(opt, "progress.show").unwrap_or(false);
    let progress_w = px("progress.width", 10.0);
    // The name and the score stand below the centre with 7 px between them
    // at ECharts' sizes. Larger ones by the theme grow downwards from
    // there, each from where the one above ends.
    let title_size = font("title", theme.sized(16.0));
    let detail_size = font("detail", theme.sized(30.0));
    let title_more = f64::from(title_size - font("title", theme.sized(16.0).min(16.0)));
    let detail_more = f64::from(detail_size - font("detail", theme.sized(30.0).min(30.0)));
    let title_show = flag(opt, "title.show").unwrap_or(true);
    let titled =
        title_show && (data.iter()).any(|it| text(it, "name").is_some_and(|name| !name.is_empty()));
    let title_at = (0.0, 0.2 + title_more / 2.0 / r.max(1.0));
    let over = if titled { title_more } else { 0.0 };
    let mut detail_y = 0.4 * r + over + detail_more / 2.0;
    let score = |v: f64| match at(opt, "detail.formatter") {
        Some(Value::String(f)) => f.replace("{value}", &number(crate::number::round(v, 2))),
        _ => number(crate::number::round(v, 2)),
    };
    if detail_more > 0.0 {
        // Below the dial's own labels where it would run into them, for the
        // widest of what it can say, so that it stands still as it counts.
        let wide = data
            .iter()
            .filter_map(|it| super::value_of(it).or_else(|| it.as_f64()))
            .chain([min, max])
            .map(|v| ctx.measure.width(&score(v), detail_size, true))
            .fold(0.0, f64::max);
        let half = f64::from(detail_size) / 2.0;
        dial.sort_by(|a, b| a.y.total_cmp(&b.y));
        for label in &dial {
            let top = c.y + detail_y - half;
            if label.x < c.x + wide / 2.0
                && label.right() > c.x - wide / 2.0
                && label.y < top + 2.0 * half
                && label.bottom() > top
            {
                detail_y = label.bottom() + half - c.y;
            }
        }
    }
    let detail_at = (0.0, detail_y / r.max(1.0));
    for (k, item) in data.iter().enumerate() {
        let Some(v) = super::value_of(item).or_else(|| item.as_f64()) else {
            continue;
        };
        let v = ctx.tween_value(s.index, k, 0, v);
        let shown = min + (v - min) * grow;
        let a = angle_of(shown);
        let p = ((v - min) / span).clamp(0.0, 1.0);
        // Each value takes the palette's colour, as any series' data does;
        // only `"auto"` takes the arc's colour at the value's place.
        let fallback = if text(opt, "itemStyle.color") == Some("auto") {
            stop_color(&stops, p)
        } else {
            theme.series_color(k)
        };
        let col = item_color(item, color(opt, "itemStyle.color").unwrap_or(fallback));
        let name = text(item, "name").unwrap_or_default().to_owned();
        if progress {
            let (lo, hi) = if a0 <= a { (a0, a) } else { (a, a0) };
            let w = progress_w;
            let overlap = flag(opt, "progress.overlap").unwrap_or(true);
            let (rin, rout) = if overlap || data.len() == 1 {
                (r - w, r)
            } else {
                let step = w / data.len() as f64;
                (r - (k as f64 + 1.0) * step, r - k as f64 * step)
            };
            scene.fill_path(sector(c, rin, rout, lo, hi, 0.0), Fill::Solid(col));
        }
        if flag(opt, "pointer.show").unwrap_or(true) {
            // PointerPath: a kite from a tail behind the centre to the tip.
            let (dx, dy) = (a.cos(), a.sin());
            let (nx, ny) = (-dy, dx);
            let pt = |along: f64, side: f64| {
                Point::new(c.x + dx * along + nx * side, c.y + dy * along + ny * side)
            };
            let mut path = Path::new();
            path.move_to(pt(-pointer_w * 2.0, 0.0));
            path.line_to(pt(0.0, pointer_w));
            path.line_to(pt(pointer_len, 0.0));
            path.line_to(pt(0.0, -pointer_w));
            path.close();
            let pcol = color(opt, "pointer.itemStyle.color").unwrap_or(col);
            scene.fill_path(path, Fill::Solid(pcol));
        }
        if flag(opt, "anchor.show").unwrap_or(false) {
            let size = px("anchor.size", 6.0);
            let acol = color(opt, "anchor.itemStyle.color").unwrap_or(col);
            scene.fill_path(Path::circle(c, size / 2.0), Fill::Solid(acol));
        }
        if title_show && !name.is_empty() {
            let (ox, oy) = offset(item, "title.offsetCenter", r, title_at);
            let (ox, oy) = if item.get("title").is_some() {
                (ox, oy)
            } else {
                offset(opt, "title.offsetCenter", r, title_at)
            };
            scene.text(Text {
                at: Point::new(c.x + ox, c.y + oy),
                text: name.clone(),
                size: title_size,
                color: color(opt, "title.color").unwrap_or(theme.text_secondary),
                align: Align::Center,
                baseline: Baseline::Middle,
                bold: false,
                rotate: 0.0,
            });
        }
        if flag(opt, "detail.show").unwrap_or(true) {
            let (ox, oy) = if item.get("detail").is_some() {
                offset(item, "detail.offsetCenter", r, detail_at)
            } else {
                offset(opt, "detail.offsetCenter", r, detail_at)
            };
            let dcol = match text(opt, "detail.color") {
                Some("inherit") => col,
                _ => color(opt, "detail.color").unwrap_or(theme.text_primary),
            };
            scene.text(Text {
                at: Point::new(c.x + ox, c.y + oy),
                text: score(shown),
                size: detail_size,
                color: dcol,
                align: Align::Center,
                baseline: Baseline::Middle,
                bold: true,
                rotate: 0.0,
            });
        }
        out.hits.push(Hit {
            series: s.index,
            index: k,
            shape: HitShape::Sector {
                c,
                r0: 0.0,
                r1: pointer_len.max(r * 0.2),
                a0: a - 0.15,
                a1: a + 0.15,
            },
            series_name: s.display_name().into(),
            name,
            value: number(v).into(),
            percent: None,
            color: col,
            raw: item.get("value").cloned().unwrap_or(Value::Null).into(),
        });
    }
}
