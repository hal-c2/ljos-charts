//! Radar series and the radar coordinate system they are drawn on.
//!
//! Ported from ECharts `src/coord/radar/Radar.ts` and `RadarModel.ts`
//! (indicators, angles, `[r0, r]`, the default extents),
//! `src/component/radar/RadarView.ts` (split lines and areas, polygon or
//! circle, axis spokes and names), `src/chart/radar/radarLayout.ts`,
//! `RadarView.ts` and `RadarSeries.ts` (the polygons and their defaults).

use super::{item_color, number, polar};
use crate::cartesian::draw_symbol;
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::number::nice;
use crate::option::{at, color, flag, item_value, items, list, num, text};
use crate::scene::{Align, Baseline, Fill, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::Value;
use std::f64::consts::TAU;

struct Indicator {
    name: String,
    min: f64,
    max: f64,
}

/// The extent of each indicator: as written, else a nice extent of the
/// data cut into exactly `split` steps (`scaleCalcAlign` against a dummy
/// scale of `split` unit steps).
fn indicators(radar: &Value, series: &[&Value], radar_index: usize, split: f64) -> Vec<Indicator> {
    let defs = list(radar, "indicator");
    defs.iter()
        .enumerate()
        .map(|(k, d)| {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for s in series {
                if num(s, "radarIndex").unwrap_or(0.0) as usize != radar_index {
                    continue;
                }
                for item in items(s, "data") {
                    if let Some(v) = item_value(item).get(k).and_then(Value::as_f64) {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
            }
            let mut max = num(d, "max");
            let mut min = num(d, "min");
            // RadarModel: a positive max and no min start at 0, a negative
            // min and no max end at 0.
            if max.is_some_and(|m| m > 0.0) && min.is_none() {
                min = Some(0.0);
            } else if min.is_some_and(|m| m < 0.0) && max.is_none() {
                max = Some(0.0);
            }
            let (min, max) = match (min, max) {
                (Some(a), Some(b)) => (a, b),
                (a, b) => {
                    let lo = a.unwrap_or(if lo.is_finite() { lo.min(0.0) } else { 0.0 });
                    let hi = b.unwrap_or(if hi.is_finite() { hi } else { 1.0 });
                    let step = nice(((hi - lo) / split).max(1e-12), true);
                    match (a, b) {
                        (Some(a), None) => (a, a + step * (((hi - a) / step).ceil().max(1.0))),
                        (None, Some(b)) => (b - step * (((b - lo) / step).ceil().max(1.0)), b),
                        _ => {
                            let lo = (lo / step).floor() * step;
                            (lo, lo + step * split.max(((hi - lo) / step).ceil()))
                        }
                    }
                }
            };
            Indicator {
                name: text(d, "name")
                    .map(str::to_owned)
                    .or_else(|| d.get("text").and_then(Value::as_str).map(str::to_owned))
                    .unwrap_or_default(),
                min,
                max: if max > min { max } else { min + 1.0 },
            }
        })
        .collect()
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let radar_index = num(s.opt, "radarIndex").unwrap_or(0.0) as usize;
    let radars = list(ctx.option, "radar");
    let Some(radar) = radars.get(radar_index).copied() else {
        return;
    };
    // The radar's own grid is drawn once, under its first series.
    let all: Vec<&Value> = list(ctx.option, "series")
        .into_iter()
        .filter(|o| text(o, "type") == Some("radar"))
        .collect();
    let first_on_radar = ctx
        .series()
        .into_iter()
        .find(|o| {
            o.kind == "radar"
                && o.visible
                && num(o.opt, "radarIndex").unwrap_or(0.0) as usize == radar_index
        })
        .map(|o| o.index);
    let split = num(radar, "splitNumber").unwrap_or(5.0).max(1.0);
    let inds = indicators(radar, &all, radar_index, split);
    if inds.is_empty() {
        return;
    }
    let (c, r0, r) = polar(radar, area, (0.0, "50%"));
    let start = num(radar, "startAngle").unwrap_or(90.0).to_radians();
    let sign = if flag(radar, "clockwise").unwrap_or(false) {
        -1.0
    } else {
        1.0
    };
    let n = inds.len();
    let angle = |k: usize| start + sign * k as f64 * TAU / n as f64;
    let at_r = |k: usize, rr: f64| {
        let a = angle(k);
        Point::new(c.x + rr * a.cos(), c.y - rr * a.sin())
    };
    let to_r = |k: usize, v: f64| {
        let i = &inds[k];
        r0 + (r - r0) * ((v - i.min) / (i.max - i.min)).clamp(0.0, 1.0)
    };
    if first_on_radar == Some(s.index) {
        grid(ctx, scene, radar, &inds, c, r0, r, split as usize, &at_r);
    }

    // The polygons, one per item, coloured by item.
    let polygons = scene.len();
    let grow = ctx.grow(s.opt, super::marks(s.opt));
    let symbol = text(s.opt, "symbol").unwrap_or("circle");
    let symbol_size = num(s.opt, "symbolSize").unwrap_or(8.0);
    let width = num(s.opt, "lineStyle.width").unwrap_or(2.0);
    let data = items(s.opt, "data");
    let moved = ctx.moves(s.index, s.opt, data.len());
    for (k, item) in data.into_iter().enumerate() {
        let name = text(item, "name").unwrap_or_default().to_owned();
        if ctx.hidden.contains(&name) {
            continue;
        }
        let fallback = color(s.opt, "itemStyle.color").unwrap_or_else(|| ctx.theme.series_color(k));
        let col = item_color(item, fallback);
        let values: Vec<Option<f64>> = (0..n)
            .map(|i| item_value(item).get(i).and_then(Value::as_f64))
            .collect();
        let points: Vec<Point> = values
            .iter()
            .enumerate()
            .map(|(i, v)| match v {
                Some(v) => {
                    let v = moved(k, i, *v, None);
                    at_r(i, r0 + (to_r(i, v) - r0) * grow)
                }
                None => c,
            })
            .collect();
        let hovered = ctx.hover.is_some_and(|(si, ii)| si == s.index && ii == k);
        let mut path = Path::polyline(&points);
        path.close();
        let first = scene.len();
        let area_style = item.get("areaStyle").or(s.opt.get("areaStyle"));
        if let Some(a) = area_style {
            let opacity = num(a, "opacity").unwrap_or(0.7) as f32;
            let fill = color(a, "color").unwrap_or(col).faded(opacity);
            scene.fill_path(path.clone(), Fill::Solid(fill));
        }
        let line_color = color(item, "lineStyle.color")
            .or(color(s.opt, "lineStyle.color"))
            .unwrap_or(col);
        scene.stroke_path(
            path,
            Stroke {
                color: line_color,
                width: if hovered { width + 1.0 } else { width },
            },
        );
        let value_text = inds
            .iter()
            .zip(&values)
            .map(|(i, v)| format!("{}: {}", i.name, v.map_or("-".to_owned(), number)))
            .collect::<Vec<_>>()
            .join(", ");
        for (i, p) in points.iter().enumerate() {
            if values[i].is_none() {
                continue;
            }
            if symbol != "none" {
                let size = if hovered {
                    symbol_size * 1.3
                } else {
                    symbol_size
                };
                draw_symbol(scene, symbol, *p, size, col, ctx.theme.surface);
            }
            out.hits.push(Hit {
                series: s.index,
                index: k,
                shape: HitShape::Circle(*p, (symbol_size / 2.0).max(5.0)),
                series_name: s.display_name().into(),
                name: name.clone(),
                value: value_text.clone().into(),
                percent: None,
                color: col,
                raw: item_value(item).clone().into(),
            });
        }
        scene.fade_from(first, ctx.blur_item(s, |_, h| h == k));
    }
    scene.fade_from(polygons, ctx.blur_series(s));
}

#[allow(clippy::too_many_arguments)]
fn grid(
    ctx: &Ctx,
    scene: &mut Scene,
    radar: &Value,
    inds: &[Indicator],
    c: Point,
    r0: f64,
    r: f64,
    split: usize,
    at_r: &dyn Fn(usize, f64) -> Point,
) {
    let theme = ctx.theme;
    let n = inds.len();
    let circle = text(radar, "shape") == Some("circle");
    let ring = |i: usize| r0 + (r - r0) * i as f64 / split as f64;
    let ring_path = |i: usize| {
        if circle {
            Path::circle(c, ring(i))
        } else {
            let mut p = Path::polyline(&(0..n).map(|k| at_r(k, ring(i))).collect::<Vec<_>>());
            p.close();
            p
        }
    };
    // One colour or a list of them, as far as they are colours.
    let colors_of = |path: &str, default: Vec<crate::color::Color>| {
        let written: Vec<&Value> = match at(radar, path) {
            Some(Value::Array(a)) => a.iter().collect(),
            one => one.into_iter().collect(),
        };
        let parse = |v: &Value| v.as_str().and_then(crate::color::Color::parse);
        let colors: Vec<_> = written.into_iter().filter_map(parse).collect();
        if colors.is_empty() { default } else { colors }
    };
    if flag(radar, "splitArea.show").unwrap_or(true) {
        let light = crate::color::Color::from_u8(234, 237, 245, 0.5);
        let default = vec![
            if theme.dark {
                theme.neutral(10).with_alpha(0.3)
            } else {
                light
            },
            crate::color::Color::TRANSPARENT,
        ];
        let colors = colors_of("splitArea.areaStyle.color", default);
        let opacity = num(radar, "splitArea.areaStyle.opacity").unwrap_or(1.0) as f32;
        for i in 1..=split {
            let col = colors[(i - 1) % colors.len()];
            if col.a <= 0.0 {
                continue;
            }
            // A ring: the outer outline, then the inner one backwards.
            let mut p = Path::new();
            if circle {
                p.arc(c, ring(i), 0.0, TAU, true);
                p.close();
                p.arc(c, ring(i - 1), TAU, 0.0, true);
                p.close();
            } else {
                let outer: Vec<Point> = (0..n).map(|k| at_r(k, ring(i))).collect();
                let inner: Vec<Point> = (0..n).rev().map(|k| at_r(k, ring(i - 1))).collect();
                p.move_to(outer[0]);
                for q in &outer[1..] {
                    p.line_to(*q);
                }
                p.line_to(outer[0]);
                p.line_to(at_r(0, ring(i - 1)));
                for q in &inner {
                    p.line_to(*q);
                }
                p.close();
            }
            scene.fill_path(p, Fill::Solid(col.faded(opacity)));
        }
    }
    if flag(radar, "splitLine.show").unwrap_or(true) {
        let colors = colors_of("splitLine.lineStyle.color", vec![theme.split_line]);
        let width = num(radar, "splitLine.lineStyle.width").unwrap_or(1.0);
        for i in 0..=split {
            if ring(i) <= 0.0 {
                continue;
            }
            let col = colors[i % colors.len()];
            scene.stroke_path(ring_path(i), Stroke { color: col, width });
        }
    }
    if flag(radar, "axisLine.show").unwrap_or(true) {
        let col = color(radar, "axisLine.lineStyle.color").unwrap_or(theme.neutral(20));
        let width = num(radar, "axisLine.lineStyle.width").unwrap_or(1.0);
        for k in 0..n {
            scene.line(at_r(k, r0), at_r(k, r), Stroke { color: col, width });
        }
    }
    if flag(radar, "axisName.show").unwrap_or(true) {
        let gap = num(radar, "axisNameGap").unwrap_or(15.0);
        let size = ctx.font(at(radar, "axisName"), theme.font_size);
        let col = color(radar, "axisName.color").unwrap_or(theme.axis_label);
        for (k, ind) in inds.iter().enumerate() {
            let p = at_r(k, r + gap);
            let (dx, dy) = (p.x - c.x, p.y - c.y);
            let len = dx.hypot(dy).max(1e-9);
            let (ux, uy) = (dx / len, dy / len);
            scene.text(Text {
                at: p,
                text: ind.name.clone(),
                size,
                color: col,
                align: if ux > 0.1 {
                    Align::Left
                } else if ux < -0.1 {
                    Align::Right
                } else {
                    Align::Center
                },
                baseline: if uy < -0.1 {
                    Baseline::Bottom
                } else if uy > 0.1 {
                    Baseline::Top
                } else {
                    Baseline::Middle
                },
                bold: false,
                rotate: 0.0,
            });
        }
    }
}
