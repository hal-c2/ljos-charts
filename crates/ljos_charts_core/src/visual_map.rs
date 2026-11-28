//! The continuous visualMap: a value range mapped onto a run of colours,
//! which a heatmap's cells read, and the bar that shows that mapping.
//!
//! Ported from ECharts `src/component/visualMap/VisualMapModel.ts` and
//! `ContinuousModel.ts` (the defaults: `min` 0, `max` 200, a 20×140 bar at
//! the bottom left, `inRange.color` the theme's gradient colours),
//! `src/visual/VisualMapping.ts` with ZRender `src/tool/color.ts`
//! (`fastLerp` over the stops) and `ContinuousView.ts` (the bar, its
//! gradient and its end texts). Handles (`calculable`) are not drawn yet.

use crate::color::Color;
use crate::model::Ctx;
use crate::option::{at, color, list, num, text};
use crate::scene::{Align, Baseline, Fill, Point, Rect, Scene, Stop, Text};
use serde_json::Value;

pub struct Map {
    pub min: f64,
    pub max: f64,
    pub stops: Vec<Color>,
}

impl Map {
    /// The colour of `v`, or none when it is out of range.
    pub fn color(&self, v: f64) -> Option<Color> {
        if !v.is_finite() || v < self.min.min(self.max) || v > self.max.max(self.min) {
            return None;
        }
        let span = self.max - self.min;
        let t = if span == 0.0 {
            1.0
        } else {
            (v - self.min) / span
        };
        Some(lerp(&self.stops, t))
    }
}

fn lerp(stops: &[Color], t: f64) -> Color {
    match stops.len() {
        0 => Color::BLACK,
        1 => stops[0],
        n => {
            let v = t.clamp(0.0, 1.0) * (n - 1) as f64;
            let (i, j) = (v.floor() as usize, v.ceil() as usize);
            stops[i].lerp(stops[j], (v - i as f64) as f32)
        }
    }
}

fn of(ctx: &Ctx, vm: &Value) -> Map {
    let stops: Vec<Color> = match at(vm, "inRange.color") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str().and_then(Color::parse))
            .collect(),
        Some(Value::String(s)) => Color::parse(s).into_iter().collect(),
        _ => Vec::new(),
    };
    let stops = if stops.is_empty() {
        // `gradientColor`: the first palette colour, lightened to 90 %, then itself.
        let c = ctx.theme.series_color(0);
        vec![c.lerp(Color::WHITE, 0.75), c]
    } else {
        stops
    };
    Map {
        min: num(vm, "min").unwrap_or(0.0),
        max: num(vm, "max").unwrap_or(200.0),
        stops,
    }
}

fn continuous<'a>(ctx: &Ctx<'a>) -> Vec<&'a Value> {
    list(ctx.option, "visualMap")
        .into_iter()
        .filter(|vm| text(vm, "type").unwrap_or("continuous") == "continuous")
        .collect()
}

/// The visualMap that covers series `index`: one naming it in
/// `seriesIndex`, else one that names no series at all.
pub fn for_series(ctx: &Ctx, index: usize) -> Option<Map> {
    continuous(ctx)
        .into_iter()
        .find(|vm| match vm.get("seriesIndex") {
            Some(Value::Array(a)) => a.iter().any(|v| v.as_u64() == Some(index as u64)),
            Some(v) if v.is_number() => v.as_u64() == Some(index as u64),
            _ => true,
        })
        .map(|vm| of(ctx, vm))
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, area: Rect) {
    for vm in continuous(ctx) {
        if !crate::option::shown(vm) {
            continue;
        }
        let map = of(ctx, vm);
        let w = num(vm, "itemWidth").unwrap_or(20.0);
        let h = num(vm, "itemHeight").unwrap_or(140.0);
        let horizontal = text(vm, "orient") == Some("horizontal");
        let (bw, bh) = if horizontal { (h, w) } else { (w, h) };
        let gap = num(vm, "textGap").unwrap_or(10.0);
        let padding = num(vm, "padding").unwrap_or(15.0);
        let size = ctx.font(at(vm, "textStyle"), ctx.theme.font_size) as f64;
        let texts: Vec<String> = match vm.get("text") {
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                })
                .collect(),
            _ => Vec::new(),
        };
        let has_text = texts.len() == 2;
        let extra = if has_text { size + gap } else { 0.0 };
        let wide = |t: &str| ctx.measure.width(t, size as f32, false) + gap;
        let (lead, trail) = if has_text && horizontal {
            (wide(&texts[1]), wide(&texts[0]))
        } else {
            (0.0, 0.0)
        };
        let (cw, ch) = if horizontal {
            (bw + lead + trail, bh)
        } else {
            (bw, bh + 2.0 * extra)
        };
        let mut o = serde_json::json!({ "left": 0, "bottom": 0 });
        for k in ["left", "top", "right", "bottom"] {
            if let Some(v) = vm.get(k) {
                o[k] = v.clone();
                if (k == "right" && vm.get("left").is_none())
                    || (k == "top" && vm.get("bottom").is_none())
                {
                    o[if k == "right" { "left" } else { "bottom" }] = Value::Null;
                }
            }
        }
        let inner = Rect::new(
            area.x + padding,
            area.y + padding,
            (area.w - 2.0 * padding).max(0.0),
            (area.h - 2.0 * padding).max(0.0),
        );
        let b = crate::layout::place(&o, inner, (cw, ch));
        let bar = if horizontal {
            Rect::new(b.x + lead, b.y, bw, bh)
        } else {
            Rect::new(b.x, b.y + extra, bw, bh)
        };
        // The high end at the top (or the right), as ContinuousView flips it.
        let (start, end) = if horizontal {
            (Point::new(bar.x, bar.y), Point::new(bar.x + bar.w, bar.y))
        } else {
            (Point::new(bar.x, bar.y + bar.h), Point::new(bar.x, bar.y))
        };
        let stops = (0..=20)
            .map(|i| {
                let t = i as f64 / 20.0;
                Stop {
                    offset: t as f32,
                    color: lerp(&map.stops, t),
                }
            })
            .collect();
        scene.rounded(bar, 3.0, Some(Fill::Linear { start, end, stops }), None);
        if has_text {
            let col = color(vm, "textStyle.color").unwrap_or(ctx.theme.axis_label);
            let mk = |at: Point, t: &str, align, baseline| Text {
                at,
                text: t.to_owned(),
                size: size as f32,
                color: col,
                align,
                baseline,
                bold: false,
                rotate: 0.0,
            };
            if horizontal {
                let y = bar.y + bar.h / 2.0;
                scene.text(mk(
                    Point::new(bar.x - gap, y),
                    &texts[1],
                    Align::Right,
                    Baseline::Middle,
                ));
                scene.text(mk(
                    Point::new(bar.x + bar.w + gap, y),
                    &texts[0],
                    Align::Left,
                    Baseline::Middle,
                ));
            } else {
                let x = bar.x + bar.w / 2.0;
                scene.text(mk(
                    Point::new(x, bar.y - gap),
                    &texts[0],
                    Align::Center,
                    Baseline::Bottom,
                ));
                scene.text(mk(
                    Point::new(x, bar.y + bar.h + gap),
                    &texts[1],
                    Align::Center,
                    Baseline::Top,
                ));
            }
        }
    }
}
