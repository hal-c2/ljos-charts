//! Parallel series and the parallel coordinate system they are drawn on.
//!
//! Ported from ECharts `src/coord/parallel/Parallel.ts` and
//! `ParallelModel.ts` (the box 80/60/80/60, the axes evenly spaced across
//! it, each with its own nice scale, low values at the bottom),
//! `src/component/parallel/install.ts` and `src/coord/axisDefault.ts` (the
//! axis defaults), `src/chart/parallel/ParallelSeries.ts` and
//! `ParallelView.ts` (one polyline per item, width 1 at 0.45 opacity).
//! Brushing an axis is `src/component/axis/ParallelAxisView.ts` (a band
//! `areaSelectStyle.width` wide about the axis, reaching past its ends by
//! up to 30 px, one interval per axis), `ParallelAxisModel.ts`
//! (`getActiveState`), `Parallel.ts` (`eachActiveState`: a row is active
//! when it is inside every brushed axis' interval) and `parallelVisual.ts`
//! (`activeOpacity` 1, `inactiveOpacity` 0.05). Expanding axes is not
//! ported yet.

use super::{boxed, number};
use crate::color::Color;
use crate::data::Cell;
use crate::model::{BrushArea, BrushScale, Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::option::{at, color, list, num, text};
use crate::scale::{Fixed, IntervalScale};
use crate::scene::{Align, Baseline, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};
use std::collections::HashSet;

enum AxisScale {
    Value(IntervalScale),
    Category {
        names: Vec<String>,
        /// Whether they are the axis's `data`, not those of its column.
        written: bool,
    },
}

/// An axis of categories: of those in its `data`, else of those in its
/// column of `rows`, each once.
fn categories(data: Option<&Value>, rows: &[Vec<Value>], dim: usize) -> AxisScale {
    let label = |v: &Value| Cell::from_json(v).label();
    let data = data.and_then(Value::as_array);
    let names = match data {
        Some(data) => (data.iter())
            .map(|v| label(v.get("value").unwrap_or(v)))
            .collect(),
        None => {
            let mut seen = HashSet::new();
            let column = rows.iter().filter_map(|r| r.get(dim));
            let names = column.filter(|v| !v.is_null()).map(label);
            names.filter(|name| seen.insert(name.clone())).collect()
        }
    };
    let written = data.is_some();
    AxisScale::Category { names, written }
}

impl AxisScale {
    /// A row's value on this axis as an interval reads it: the value, or
    /// a category's index.
    fn brushed(&self, v: &Value) -> Option<f64> {
        match self {
            AxisScale::Value(_) => v.as_f64().or_else(|| v.as_str()?.parse().ok()),
            // `OrdinalMeta.parseAndCollect`: a number is the place of one of
            // the names an axis was given, anything else is one of them.
            AxisScale::Category { names, written } => match v.as_f64().filter(|_| *written) {
                Some(place) => {
                    let place = (place + 0.5).floor();
                    (0.0..names.len() as f64).contains(&place).then_some(place)
                }
                None if v.is_null() => None,
                None => {
                    let name = Cell::from_json(v).label();
                    names.iter().position(|n| *n == name).map(|i| i as f64)
                }
            },
        }
    }

    fn brush_scale(&self) -> BrushScale {
        match self {
            AxisScale::Value(s) => BrushScale::Linear(s.extent[0], s.extent[1]),
            AxisScale::Category { names, .. } => BrushScale::Ordinal(names.len()),
        }
    }

    /// Where a value of an interval is, 0 at the low end to 1 at the high.
    fn t_of(&self, x: f64) -> f64 {
        match self {
            AxisScale::Value(s) => s.normalize(x),
            AxisScale::Category { names, .. } => (x + 0.5) / names.len().max(1) as f64,
        }
    }

    /// 0 at the low end to 1 at the high end.
    fn t(&self, v: &Value) -> Option<f64> {
        self.brushed(v).map(|x| self.t_of(x))
    }
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let pi = num(opt, "parallelIndex").unwrap_or(0.0) as usize;
    let parallels = list(ctx.option, "parallel");
    let coord = parallels.get(pi).copied().unwrap_or(&Value::Null);
    let defaults = coord.get("parallelAxisDefault");
    let mut axes: Vec<&Value> = list(ctx.option, "parallelAxis")
        .into_iter()
        .filter(|a| num(a, "parallelIndex").unwrap_or(0.0) as usize == pi)
        .collect();
    axes.sort_by_key(|a| num(a, "dim").unwrap_or(0.0) as i64);
    if axes.is_empty() {
        return;
    }
    let get = |a: &Value, p: &str| {
        at(a, p)
            .or_else(|| defaults.and_then(|d| at(d, p)))
            .cloned()
    };
    let vertical = text(coord, "layout") == Some("vertical");
    let raw: Vec<&Value> = opt
        .get("data")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let values = |row: &Value| -> Vec<Value> {
        match row {
            Value::Array(a) => a.clone(),
            Value::Object(_) => row
                .get("value")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    };
    // Every axis's scale, from the data of every series on this system.
    let all_rows: Vec<Vec<Value>> = list(ctx.option, "series")
        .into_iter()
        .filter(|o| {
            text(o, "type") == Some("parallel")
                && num(o, "parallelIndex").unwrap_or(0.0) as usize == pi
        })
        .flat_map(|o| {
            o.get("data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .map(|r| values(&r))
        .collect();
    let scales: Vec<AxisScale> = axes
        .iter()
        .map(|a| {
            let dim = num(a, "dim").unwrap_or(0.0) as usize;
            // `getAxisType`: with names and no type it is one of categories.
            let kind = get(a, "type");
            let named = match kind.as_ref().and_then(Value::as_str) {
                Some(kind) => kind == "category",
                None => get(a, "data").is_some_and(|d| !d.is_null()),
            };
            if named {
                return categories(get(a, "data").as_ref(), &all_rows, dim);
            }
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for r in &all_rows {
                if let Some(v) = r.get(dim).and_then(|v| v.as_f64()) {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            let fixed = Fixed {
                min: get(a, "min").and_then(|v| v.as_f64()),
                max: get(a, "max").and_then(|v| v.as_f64()),
            };
            let include_zero = !get(a, "scale").and_then(|v| v.as_bool()).unwrap_or(false);
            let split = get(a, "splitNumber")
                .and_then(|v| v.as_f64())
                .unwrap_or(5.0) as u32;
            AxisScale::Value(IntervalScale::nice(
                [lo, hi],
                fixed,
                include_zero,
                split,
                None,
            ))
        })
        .collect();
    let ticks: Vec<Vec<(f64, String)>> = scales
        .iter()
        .map(|scale| match scale {
            AxisScale::Value(sc) => sc
                .ticks()
                .into_iter()
                .map(|t| (sc.normalize(t), number(t)))
                .collect(),
            AxisScale::Category { names, .. } => (names.iter().enumerate())
                .map(|(k, name)| (scale.t_of(k as f64), name.clone()))
                .collect(),
        })
        .collect();
    let labelled = |i: usize| {
        get(axes[i], "axisLabel.show")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    };
    let n = axes.len();
    // Horizontal: the axes stand upright, low at the bottom.
    let point_in = |b: Rect, i: usize, t: f64, inverse: bool| {
        let t = if inverse { 1.0 - t } else { t };
        let along = if n > 1 {
            i as f64 / (n - 1) as f64
        } else {
            0.0
        };
        if vertical {
            Point::new(b.x + t * b.w, b.y + b.h * along)
        } else {
            Point::new(b.x + b.w * along, b.y + b.h - t * b.h)
        }
    };
    // A tick's label at `p`: under the axis, or left of an upright one.
    let label_at = |p: Point, label: &str, size: f32, color: Color| Text {
        at: if vertical {
            Point::new(p.x, p.y + 8.0)
        } else {
            Point::new(p.x - 8.0, p.y)
        },
        text: label.to_owned(),
        size,
        color,
        align: if vertical {
            Align::Center
        } else {
            Align::Right
        },
        baseline: if vertical {
            Baseline::Top
        } else {
            Baseline::Middle
        },
        bold: false,
        rotate: 0.0,
    };
    // An axis' name past its high end: after it, or over an upright one.
    let name_at = |i: usize, end: Point, size: f32| {
        let gap = get(axes[i], "nameGap")
            .and_then(|v| v.as_f64())
            .unwrap_or(15.0);
        text(axes[i], "name").map(|name| Text {
            at: if vertical {
                Point::new(end.x + gap, end.y)
            } else {
                Point::new(end.x, end.y - gap)
            },
            text: name.to_owned(),
            size,
            color: ctx.theme.axis_label,
            align: if vertical { Align::Left } else { Align::Center },
            baseline: if vertical {
                Baseline::Middle
            } else {
                Baseline::Bottom
            },
            bold: false,
            rotate: 0.0,
        })
    };
    let b = {
        let (top, bottom) = crate::component::margins(ctx, 60.0, 60.0);
        // The names over upright axes are a line taller, under the title.
        let line = if vertical {
            0.0
        } else {
            f64::from(ctx.theme.font_size - 12.0).max(0.0)
        };
        let own = boxed(
            coord,
            json!({"left": 80, "top": top + line, "right": 80, "bottom": bottom}),
            area,
        );
        super::room(ctx, coord, None, area, own, |b, size| {
            let mut names = Vec::new();
            for i in 0..n {
                let inverse = get(axes[i], "inverse").and_then(|v| v.as_bool()) == Some(true);
                if labelled(i) {
                    names.extend(ticks[i].iter().map(|(t, label)| {
                        let p = point_in(b, i, *t, inverse);
                        (p, label_at(p, label, size, ctx.theme.axis_label))
                    }));
                }
                let end = point_in(b, i, 1.0, false);
                names.extend(name_at(i, end, size).map(|name| (end, name)));
            }
            names
        })
    };
    let len = if vertical { b.w } else { b.h };
    let point = |i: usize, t: f64, inverse: bool| point_in(b, i, t, inverse);
    let inverse: Vec<bool> = axes
        .iter()
        .map(|a| get(a, "inverse").and_then(|v| v.as_bool()).unwrap_or(false))
        .collect();

    // The series whose view keeps this system's brushed intervals, and
    // which draws the axes: the first visible one on it.
    let first = ctx
        .series()
        .into_iter()
        .find(|o| {
            o.kind == "parallel"
                && o.visible
                && num(o.opt, "parallelIndex").unwrap_or(0.0) as usize == pi
        })
        .map(|o| o.index);
    let empty = std::collections::BTreeMap::new();
    let brush = first
        .and_then(|f| ctx.views.get(&f))
        .map_or(&empty, |v| &v.brush);
    let active_opacity = num(opt, "activeOpacity").unwrap_or(1.0) as f32;
    let inactive_opacity = num(opt, "inactiveOpacity").unwrap_or(0.05) as f32;
    let active = |vals: &[Value]| {
        axes.iter().enumerate().all(|(i, a)| {
            let dim = num(a, "dim").unwrap_or(0.0) as usize;
            brush.get(&dim).is_none_or(|[lo, hi]| {
                vals.get(dim)
                    .and_then(|v| scales[i].brushed(v))
                    .is_some_and(|v| *lo <= v && v <= *hi)
            })
        })
    };

    // The lines first, under the axes.
    let lines = scene.len();
    let width = num(opt, "lineStyle.width").unwrap_or(1.0);
    let opacity = num(opt, "lineStyle.opacity").unwrap_or(0.45) as f32;
    let line_color = color(opt, "lineStyle.color").unwrap_or(s.color);
    let smooth = match opt.get("smooth") {
        Some(Value::Bool(true)) => 0.3,
        Some(v) => v.as_f64().unwrap_or(0.0),
        None => 0.0,
    };
    let grow = ctx.grow(opt, super::marks(opt));
    let hover = ctx.hover.filter(|(si, _)| *si == s.index).map(|(_, i)| i);
    for (k, row) in raw.iter().enumerate() {
        let vals = values(row);
        let pts: Vec<Point> = axes
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                let dim = num(a, "dim").unwrap_or(0.0) as usize;
                let v = vals.get(dim)?;
                let t = scales[i].t(v)?;
                Some(point(i, t, inverse[i]))
            })
            .collect();
        if pts.len() < 2 {
            continue;
        }
        // The entrance draws the lines from the first axis across, as
        // ParallelView's clip widens.
        let reach = pts[0].x + (pts.last().map_or(0.0, |p| p.x) - pts[0].x) * grow;
        let path = if smooth > 0.0 {
            let mut curve = crate::curve::bezier(&pts, smooth);
            if !vertical && grow < 1.0 {
                curve = crate::curve::left_of(&curve, reach);
            }
            crate::curve::path(&curve)
        } else {
            let mut path = Path::new();
            path.move_to(pts[0]);
            for w in pts.windows(2) {
                let (p, q) = (w[0], w[1]);
                if vertical || q.x <= reach {
                    path.line_to(q);
                } else {
                    let t = if q.x > p.x {
                        ((reach - p.x) / (q.x - p.x)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    path.line_to(Point::new(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t));
                    break;
                }
            }
            path
        };
        let item_style = if row.is_object() {
            color(row, "lineStyle.color")
        } else {
            None
        };
        let o = if !brush.is_empty() {
            if active(&vals) {
                active_opacity
            } else {
                inactive_opacity
            }
        } else if row.is_object() {
            num(row, "lineStyle.opacity").map_or(opacity, |o| o as f32)
        } else {
            opacity
        };
        let lit = hover == Some(k);
        let first = scene.len();
        scene.stroke_path(
            path,
            Stroke {
                color: item_style
                    .unwrap_or(line_color)
                    .faded(if lit { 1.0 } else { o }),
                width: if lit { width + 1.0 } else { width },
            },
        );
        scene.fade_from(first, ctx.blur_item(s, |_, h| h == k));
        let name = if row.is_object() {
            text(row, "name").unwrap_or_default().to_owned()
        } else {
            String::new()
        };
        let value = axes
            .iter()
            .map(|a| {
                let dim = num(a, "dim").unwrap_or(0.0) as usize;
                let v = vals.get(dim).map_or("-".to_owned(), |v| {
                    v.as_f64()
                        .map_or_else(|| Cell::from_json(v).label(), number)
                });
                format!("{}: {}", text(a, "name").unwrap_or_default(), v)
            })
            .collect::<Vec<_>>()
            .join(", ");
        for p in &pts {
            out.hits.push(Hit {
                series: s.index,
                index: k,
                shape: HitShape::Circle(*p, 4.0),
                series_name: s.display_name().into(),
                name: name.clone(),
                value: value.clone().into(),
                percent: None,
                color: item_style.unwrap_or(line_color),
                raw: Value::Array(vals.clone()).into(),
            });
        }
    }

    scene.fade_from(lines, ctx.blur_series(s));

    // The axes, once, under the first parallel series of this system.
    if first != Some(s.index) {
        return;
    }
    let theme = ctx.theme;
    for (i, a) in axes.iter().enumerate() {
        let a0 = point(i, 0.0, false);
        let a1 = point(i, 1.0, false);
        let dim = num(a, "dim").unwrap_or(0.0) as usize;
        // The band a drag brushes, and the interval brushed in it.
        let band = get(a, "areaSelectStyle.width")
            .and_then(|v| v.as_f64())
            .unwrap_or(20.0);
        let extra = (len * 0.1).min(30.0);
        let (low, high) = (point(i, 0.0, inverse[i]), point(i, 1.0, inverse[i]));
        let rect = if vertical {
            Rect::new(b.x - extra, a0.y - band / 2.0, len + 2.0 * extra, band)
        } else {
            Rect::new(a0.x - band / 2.0, b.y - extra, band, len + 2.0 * extra)
        };
        out.brushes.push(BrushArea {
            series: s.index,
            dim,
            rect,
            low,
            high,
            scale: scales[i].brush_scale(),
        });
        if let Some([lo, hi]) = brush.get(&dim) {
            let (p, q) = (
                point(i, scales[i].t_of(*lo), inverse[i]),
                point(i, scales[i].t_of(*hi), inverse[i]),
            );
            let cover = if vertical {
                Rect::new(p.x.min(q.x), a0.y - band / 2.0, (q.x - p.x).abs(), band)
            } else {
                Rect::new(a0.x - band / 2.0, p.y.min(q.y), band, (q.y - p.y).abs())
            };
            let fill = get(a, "areaSelectStyle.color")
                .and_then(|v| v.as_str().and_then(crate::color::Color::parse))
                .unwrap_or(crate::color::Color::from_u8(160, 197, 232, 1.0));
            let border = get(a, "areaSelectStyle.borderColor")
                .and_then(|v| v.as_str().and_then(crate::color::Color::parse))
                .unwrap_or(crate::color::Color::from_u8(160, 197, 232, 1.0));
            let area_opacity = get(a, "areaSelectStyle.opacity")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.3) as f32;
            let border_width = get(a, "areaSelectStyle.borderWidth")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0);
            scene.rounded(
                cover,
                0.0,
                Some(crate::scene::Fill::Solid(fill.faded(area_opacity))),
                (border_width > 0.0).then_some(Stroke {
                    color: border.faded(area_opacity),
                    width: border_width,
                }),
            );
        }
        let axis_color = get(a, "axisLine.lineStyle.color")
            .and_then(|v| v.as_str().and_then(crate::color::Color::parse))
            .unwrap_or(theme.axis_line);
        if get(a, "axisLine.show")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
        {
            scene.line(
                a0,
                a1,
                Stroke {
                    color: axis_color,
                    width: 1.0,
                },
            );
        }
        let label_size = theme.font_size;
        let label_color = get(a, "axisLabel.color")
            .and_then(|v| v.as_str().and_then(crate::color::Color::parse))
            .unwrap_or(theme.axis_label);
        for (t, label) in &ticks[i] {
            let p = point(i, *t, inverse[i]);
            if vertical {
                scene.line(
                    p,
                    Point::new(p.x, p.y + 5.0),
                    Stroke {
                        color: axis_color,
                        width: 1.0,
                    },
                );
            } else {
                scene.line(
                    p,
                    Point::new(p.x - 5.0, p.y),
                    Stroke {
                        color: axis_color,
                        width: 1.0,
                    },
                );
            }
            if labelled(i) {
                scene.text(label_at(p, label, label_size, label_color));
            }
        }
        if let Some(name) = name_at(i, a1, theme.font_size) {
            scene.text(name);
        }
    }
}
