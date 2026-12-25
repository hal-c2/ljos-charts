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
use crate::cartesian::label_box;
use crate::color::Color;
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::number::parse_percent;
use crate::option::{at, color, flag, item_value, items, num, text};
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

/// The option's own `offsetCenter` of a `title` or `detail`, the item's
/// before the series'.
fn offset(item: &Value, opt: &Value, path: &str, r: f64) -> Option<(f64, f64)> {
    let pair = at(item, path)
        .or_else(|| at(opt, path))?
        .as_array()
        .filter(|a| a.len() == 2)?;
    Some((parse_percent(&pair[0], r)?, parse_percent(&pair[1], r)?))
}

/// The size of a text at ECharts' size and at the theme's, the same where
/// the option gives it one of its own.
#[derive(Clone, Copy)]
struct Grown {
    plain: f32,
    full: f32,
}

impl Grown {
    fn by(self, f: f64) -> f32 {
        self.plain + (self.full - self.plain) * f as f32
    }
    /// A text's box when `f` grown, of `full`, the one at the theme's size.
    fn boxed(self, at: Point, full: Rect, f: f64) -> Rect {
        let q = f64::from(self.by(f) / self.full.max(f32::MIN_POSITIVE));
        let (x, y) = (at.x + (full.x - at.x) * q, at.y + (full.y - at.y) * q);
        Rect::new(x, y, full.w * q, full.h * q)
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
            scene.fill_path(
                sector(c, r - line_w, r, lo, hi, [0.0; 4]),
                Fill::Solid(*col),
            );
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
    let grown = |path: &str, now: f32, echarts: f32| Grown {
        plain: font(path, now.min(echarts)),
        full: font(path, now),
    };
    let label_font = grown("axisLabel", theme.font_size, 12.0);
    // A label is the text's colour; only `"auto"` takes the arc's at its place.
    let label_auto = text(opt, "axisLabel.color") == Some("auto");
    let label_color = color(opt, "axisLabel.color").unwrap_or(theme.text_secondary);
    let line_color = |path: &str, default: Color| {
        color(opt, &format!("{path}.lineStyle.color")).unwrap_or(default)
    };
    let labels: Vec<Text> = if flag(opt, "axisLabel.show").unwrap_or(true) {
        (0..=split)
            .map(|i| {
                let t = i as f64 / split as f64;
                let a = a0 + (a1 - a0) * t;
                let v = crate::number::round(t * (max - min) + min, 10);
                let label = match at(opt, "axisLabel.formatter") {
                    Some(Value::String(f)) => f.replace("{value}", &number(v)),
                    _ => number(v.round()),
                };
                let rr = r - split_len - (label_dist + split_dist) - line_w;
                let (ux, uy) = (a.cos(), a.sin());
                Text {
                    at: at_r(a, rr),
                    text: label,
                    size: label_font.full,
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
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    // The name and the score stand below the centre with 7 px between them
    // at ECharts' sizes. Larger ones by the theme grow downwards from there,
    // each from where the one above ends and below the dial's numbers.
    let data = items(opt, "data");
    let title_font = grown("title", theme.sized(16.0), 16.0);
    let detail_font = grown("detail", theme.sized(30.0), 30.0);
    let title_show = flag(opt, "title.show").unwrap_or(true);
    let detail_show = flag(opt, "detail.show").unwrap_or(true);
    let score = |v: f64| match at(opt, "detail.formatter") {
        Some(Value::String(f)) => f.replace("{value}", &number(crate::number::round(v, 2))),
        _ => number(crate::number::round(v, 2)),
    };
    let title_at =
        |item: &Value, y: f64| offset(item, opt, "title.offsetCenter", r).unwrap_or((0.0, y));
    let detail_at =
        |item: &Value, y: f64| offset(item, opt, "detail.offsetCenter", r).unwrap_or((0.0, y));
    // How far the texts are grown, and how far below the centre the name and
    // the score then are.
    let (share, title_y, detail_y) = if [label_font, title_font, detail_font]
        .iter()
        .all(|g| g.plain == g.full)
    {
        (1.0, 0.2 * r, 0.4 * r)
    } else {
        let middle = |text: String, size: f32, bold: bool| {
            label_box(
                ctx,
                &Text {
                    at: c,
                    text,
                    size,
                    color: Color::BLACK,
                    align: Align::Center,
                    baseline: Baseline::Middle,
                    bold,
                    rotate: 0.0,
                },
            )
        };
        // The widest a score can be, so that it stands still as it counts.
        let widest = |a: Rect, b: Rect| if b.w > a.w { b } else { a };
        let score_box = (data.iter().filter_map(|item| super::value_of(item)))
            .chain([min, max])
            .map(|v| middle(score(v), detail_font.full, true))
            .reduce(widest)
            .unwrap_or_default();
        let names: Vec<(&Value, Rect)> = (data.iter().filter(|_| title_show))
            .filter_map(|item| {
                let name = text(item, "name").filter(|name| !name.is_empty())?;
                Some((*item, middle(name.to_owned(), title_font.full, false)))
            })
            .collect();
        // The names that stand where they do by default.
        let name_box = (names.iter())
            .filter(|(item, _)| offset(item, opt, "title.offsetCenter", r).is_none())
            .map(|(_, full)| *full)
            .reduce(widest);
        let numbers: Vec<(Point, Rect)> = (labels.iter())
            .map(|label| (label.at, label_box(ctx, label)))
            .collect();
        // More than the rounding of a place worked out two ways.
        let meet = |a: &Rect, b: &Rect| a.intersect(b).is_some_and(|r| r.w.min(r.h) > 1e-6);
        // The box of each text when `f` grown, in the same order for any `f`,
        // and where the name and the score are.
        let stand = |f: f64| -> (Vec<Rect>, f64, f64) {
            let mut boxes: Vec<Rect> = (numbers.iter())
                .map(|(at, full)| label_font.boxed(*at, *full, f))
                .collect();
            let mut down = boxes.clone();
            down.sort_by(|a, b| a.y.total_cmp(&b.y));
            // `b`'s middle, its top at `top` or below the numbers it is on.
            let below = |mut b: Rect, top: f64| {
                b.y = top;
                for label in &down {
                    if f > 0.0 && meet(&b, label) {
                        b.y = label.bottom();
                    }
                }
                b.y + b.h / 2.0 - c.y
            };
            let score_plain = detail_font.boxed(c, score_box, 0.0);
            let score_box = detail_font.boxed(c, score_box, f);
            let mut score_top = c.y + 0.4 * r - score_plain.h / 2.0;
            let mut title_y = 0.2 * r;
            if let Some(full) = name_box {
                let plain = title_font.boxed(c, full, 0.0);
                let name = title_font.boxed(c, full, f);
                let top = c.y + 0.2 * r - plain.h / 2.0;
                let gap = score_top - (top + plain.h);
                title_y = below(name, top);
                score_top = c.y + title_y + name.h / 2.0 + gap;
            }
            let detail_y = below(score_box, score_top);
            let moved = |b: Rect, (x, y): (f64, f64)| Rect::new(b.x + x, b.y + y, b.w, b.h);
            for (item, full) in &names {
                let name = title_font.boxed(c, *full, f);
                boxes.push(moved(name, title_at(item, title_y)));
            }
            if detail_show {
                let scores = data.iter().filter(|item| super::value_of(item).is_some());
                boxes.extend(scores.map(|item| moved(score_box, detail_at(item, detail_y))));
            }
            (boxes, title_y, detail_y)
        };
        // As large as they can be with none on another, nor out of the chart,
        // that is not at ECharts' sizes.
        let plain = stand(0.0).0;
        let out = |b: &Rect| {
            let across = [area.x - b.x, b.right() - area.right()];
            let down = [area.y - b.y, b.bottom() - area.bottom()];
            [across, down].concat()
        };
        let fits = |boxes: &[Rect]| {
            let inside = boxes.iter().zip(&plain).all(|(b, was)| {
                (out(b).iter().zip(out(was))).all(|(by, was)| *by <= was.max(0.0) + 1e-6)
            });
            inside
                && (0..boxes.len()).all(|i| {
                    (0..i).all(|j| !meet(&boxes[i], &boxes[j]) || meet(&plain[i], &plain[j]))
                })
        };
        (0..20)
            .map(|step| 1.0 - f64::from(step) / 20.0)
            .find_map(|f| {
                let (boxes, title_y, detail_y) = stand(f);
                fits(&boxes).then_some((f, title_y, detail_y))
            })
            .unwrap_or((0.0, 0.2 * r, 0.4 * r))
    };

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
        if let Some(label) = labels.get(i) {
            scene.text(Text {
                size: label_font.by(share),
                ..label.clone()
            });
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

    let grow = ctx.grow(opt, super::marks(opt));
    let pointer_len = at(opt, "pointer.length")
        .and_then(|v| parse_percent(v, r))
        .unwrap_or(0.6 * r);
    let pointer_w = px("pointer.width", 6.0);
    let progress = flag(opt, "progress.show").unwrap_or(false);
    let progress_w = px("progress.width", 10.0);
    let moved = ctx.moves(s.index, opt, data.len());
    for (k, item) in data.iter().enumerate() {
        let Some(v) = super::value_of(item) else {
            continue;
        };
        // The number is the value itself at once; `valueAnimation` counts to
        // it as the pointer goes there.
        let told = v;
        let v = moved(k, 0, v, None);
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
        let first = scene.len();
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
            scene.fill_path(sector(c, rin, rout, lo, hi, [0.0; 4]), Fill::Solid(col));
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
            let (ox, oy) = title_at(item, title_y);
            scene.text(Text {
                at: Point::new(c.x + ox, c.y + oy),
                text: name.clone(),
                size: title_font.by(share),
                color: color(opt, "title.color").unwrap_or(theme.text_secondary),
                align: Align::Center,
                baseline: Baseline::Middle,
                bold: false,
                rotate: 0.0,
            });
        }
        if detail_show {
            let (ox, oy) = detail_at(item, detail_y);
            let counted = flag(opt, "detail.valueAnimation") == Some(true);
            let dcol = match text(opt, "detail.color") {
                Some("inherit") => col,
                _ => color(opt, "detail.color").unwrap_or(theme.text_primary),
            };
            scene.text(Text {
                at: Point::new(c.x + ox, c.y + oy),
                text: score(if counted { shown } else { told }),
                size: detail_font.by(share),
                color: dcol,
                align: Align::Center,
                baseline: Baseline::Middle,
                bold: true,
                rotate: 0.0,
            });
        }
        scene.fade_from(first, ctx.blur_item(s, |_, h| h == k));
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
            value: number(told).into(),
            percent: None,
            color: col,
            raw: item_value(item).clone().into(),
        });
    }
}
