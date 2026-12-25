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
        let first = scene.len();
        pie(ctx, scene, out, area, &s, nth);
        scene.fade_from(first, ctx.blur_series(&s));
        if on_dataset {
            nth += 1;
        }
    }
}

/// How far an arc goes from `start` to `end` (radians, screen angles) in the
/// direction it is drawn: at most once round, and never the short way back.
/// zrender's `normalizeArcAngles`.
pub fn sweep(start: f64, end: f64, clockwise: bool) -> f64 {
    let dir = if clockwise { 1.0 } else { -1.0 };
    let ahead = (end - start) * dir;
    let ahead = if ahead >= TAU {
        TAU
    } else if ahead < 0.0 {
        // To eight places, so that a whole turn back is a whole turn on.
        let turns = (-ahead / PI * 1e8).round() / 1e8;
        TAU - turns % 2.0 * PI
    } else {
        ahead
    };
    ahead * dir
}

/// The angles a pie shares among its items: `pieLayout`.
struct Shares {
    start: f64,
    /// Negative against the clock.
    sweep: f64,
    /// `minAngle` and `padAngle`.
    least: f64,
    pad: f64,
    /// `roseType: 'area'`: every item as wide as the next.
    even: bool,
    zero_sum: bool,
}

impl Shares {
    /// Where each item starts and ends, in the direction of the sweep.
    /// `None` is an item that takes no share.
    fn of(&self, items: &[Option<f64>]) -> Vec<Option<(f64, f64)>> {
        let (range, dir) = (self.sweep.abs(), if self.sweep < 0.0 { -1.0 } else { 1.0 });
        let count = items.iter().flatten().count() as f64;
        let sum: f64 = items.iter().flatten().sum();
        let even = self.even || (sum == 0.0 && self.zero_sum);
        // What an item weighs, and the angle of one unit of it.
        let weight = |v: f64| if even { 1.0 } else { v };
        let total = if even { count } else { sum };
        // Of a value the whole circle's share, whatever the range: the test
        // for the least angle is made on that.
        let whole = if self.even { range } else { TAU };
        let unit = if total > 0.0 { whole / total } else { 0.0 };
        let least = self.least + self.pad;
        let held = |v: f64| weight(v) * unit < least;
        let (mut rest, mut free) = (range, 0.0);
        for &v in items.iter().flatten() {
            if held(v) {
                rest -= least;
            } else {
                free += weight(v);
            }
        }
        // Once: one that gave can end below the least angle, as in ECharts.
        let unit = if free > 0.0 { rest / free } else { 0.0 };
        let mut from = self.start;
        items
            .iter()
            .map(|v| {
                let v = (*v)?;
                let angle = if rest <= 1e-3 {
                    range / count
                } else if held(v) {
                    least
                } else {
                    weight(v) * unit
                };
                let to = from + dir * angle;
                let ends = if self.pad > angle {
                    ((from + to) / 2.0, (from + to) / 2.0)
                } else {
                    (from + dir * self.pad / 2.0, to - dir * self.pad / 2.0)
                };
                from = to;
                Some(ends)
            })
            .collect()
    }
}

struct Laid {
    k: usize,
    a0: f64,
    a1: f64,
    r0: f64,
    r1: f64,
}

fn pie(
    ctx: &Ctx,
    scene: &mut Scene,
    out: &mut Layout,
    area: Rect,
    series: &crate::model::SeriesRef,
    nth: usize,
) {
    let (si, opt, series_name) = (series.index, series.opt, series.display_name());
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
    let start = -num(opt, "startAngle").unwrap_or(90.0).to_radians();
    // `'auto'` is once round.
    let end = num(opt, "endAngle").map_or(start - TAU, |e| -e.to_radians());
    let pad = num(opt, "padAngle").unwrap_or(0.0).to_radians();
    let rose = text(opt, "roseType");

    let off = |s: &Slice| ctx.hidden.contains(&s.name) || !s.value.is_finite();
    let targets: Vec<Option<f64>> = items
        .iter()
        .map(|s| (!off(s)).then(|| s.value.max(0.0)))
        .collect();
    let values: Vec<f64> = targets
        .iter()
        .enumerate()
        .map(|(k, v)| ctx.tween_value(si, k, 0, v.unwrap_or(0.0)))
        .collect();
    let max = values.iter().copied().fold(0.0, f64::max);
    let total: f64 = values.iter().sum();
    let grow = ctx.grow();
    let ends = Shares {
        start,
        sweep: sweep(start, end, clockwise),
        least: num(opt, "minAngle").unwrap_or(0.0).to_radians(),
        pad,
        even: rose == Some("area"),
        zero_sum: flag(opt, "stillShowZeroSum").unwrap_or(true),
    }
    .of(&targets);
    // A change moves the angles from where they were to where they will be,
    // as ECharts does, so that the least angle or an equal share is given
    // and taken by degrees. An item with no share is no wider than the end
    // of the one before it: it closes to there, and opens from there.
    let (mut settled, mut before) = (start, Some(start));
    let ends: Vec<Option<(f64, f64)>> = ends
        .into_iter()
        .enumerate()
        .map(|(k, ends)| {
            let to = ends.unwrap_or((settled, settled));
            settled = to.1;
            let a0 = ctx.tween_value_from(si, k, 1, to.0, before);
            let a1 = ctx.tween_value_from(si, k, 2, to.1, before);
            before = ctx.shown_before(si, k, 2).or(before);
            (ends.is_some() || a0 != a1).then_some((a0, a1))
        })
        .collect();
    // It appears by sweeping open, every sector keeping its proportion.
    let swept = |a: f64| start + (a - start) * grow;
    let laid: Vec<Laid> = ends
        .into_iter()
        .enumerate()
        .filter_map(|(k, ends)| {
            let (from, to) = ends.map(|(a, b)| (swept(a), swept(b)))?;
            Some(Laid {
                k,
                a0: from.min(to),
                a1: from.max(to),
                r0,
                r1: match rose {
                    Some(_) if max > 0.0 => r0 + (r1 - r0) * (values[k] / max),
                    Some(_) => (r0 + r1) / 2.0,
                    None => r1,
                },
            })
        })
        .collect();

    let border_w =
        num(opt, "itemStyle.borderWidth").unwrap_or(if r0 > 0.0 || pad > 0.0 { 0.0 } else { 1.0 });
    let border_c = crate::option::color(opt, "itemStyle.borderColor").unwrap_or(ctx.theme.surface);
    let scale_size = num(opt, "emphasis.scaleSize").unwrap_or(5.0);
    let label_show = flag(opt, "label.show").unwrap_or(true);
    let label_pos = text(opt, "label.position").unwrap_or("outside");
    let fmt = text(opt, "label.formatter").unwrap_or("{b}");
    let first = scene.len();
    let mut labels: Vec<(&Laid, Point, f64, String)> = Vec::new();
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
        let style = s.item.as_ref().and_then(|v| v.get("itemStyle"));
        let radius = style
            .and_then(|st| st.get("borderRadius"))
            .or(at(opt, "itemStyle.borderRadius"));
        let corners = sector_corners(radius, r1, clockwise);
        let mut path = sector(cc, l.r0, r1, l.a0, l.a1, corners);
        path.close();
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
        let mark = scene.len() - 1;
        scene.fade_from(mark, ctx.blur_item(series, |_, h| h == l.k));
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
            labels.push((l, cc, mid, label));
        }
    }
    scene.fade_from(first, ctx.entrance_opacity());

    // Labels.
    let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
    let color = crate::option::color(opt, "label.color");
    if label_pos == "inside" || label_pos == "inner" || label_pos == "center" {
        for (l, cc, mid, label) in labels {
            let (at_pt, text_color) = if label_pos == "center" {
                (c, color.unwrap_or(ctx.theme.text_primary))
            } else {
                let r = (l.r0 + l.r1) / 2.0;
                (
                    Point::new(cc.x + r * mid.cos(), cc.y + r * mid.sin()),
                    color.unwrap_or(ctx.theme.text_on(items[l.k].color)),
                )
            };
            let first = scene.len();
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
            scene.fade_from(first, ctx.blur_item(series, |_, h| h == l.k));
        }
        return;
    }
    let len1 = num(opt, "labelLine.length").unwrap_or(15.0);
    let len2 = num(opt, "labelLine.length2").unwrap_or(30.0);
    let line_show = flag(opt, "labelLine.show").unwrap_or(true);
    let line_h = f64::from(size) * 1.3;
    // (side, y, the bend, the edge point, label, colour)
    struct Outer {
        k: usize,
        right: bool,
        y: f64,
        edge: Point,
        bend: Point,
        label: String,
        color: crate::color::Color,
    }
    let mut outer: Vec<Outer> = labels
        .into_iter()
        .map(|(l, cc, mid, label)| {
            let (cos, sin) = (mid.cos(), mid.sin());
            let edge = Point::new(cc.x + l.r1 * cos, cc.y + l.r1 * sin);
            let bend = Point::new(cc.x + (l.r1 + len1) * cos, cc.y + (l.r1 + len1) * sin);
            Outer {
                k: l.k,
                right: cos >= 0.0,
                y: bend.y,
                edge,
                bend,
                label,
                color: items[l.k].color,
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
        let first = scene.len();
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
        scene.fade_from(first, ctx.blur_item(series, |_, h| h == o.k));
    }
}

/// `borderRadius` as [`sector`] takes it. One is for every corner; a list is
/// inner before outer, its start before its end as the pie goes round
/// (`getSectorCornerRadius` in `src/chart/helper/sectorHelper.ts` and
/// zrender's `normalizeCornerRadius`). A percentage is of the outer radius.
fn sector_corners(v: Option<&Value>, r1: f64, clockwise: bool) -> [f64; 4] {
    let n = |v: &Value| parse_percent(v, r1).unwrap_or(0.0).max(0.0);
    let [is, ie, os, oe] = match v {
        Some(Value::Array(a)) => match a.iter().map(n).collect::<Vec<_>>()[..] {
            [] => [0.0; 4],
            [a] => [a, a, 0.0, 0.0],
            [a, b] => [a, a, b, b],
            [a, b, c] => [a, b, c, c],
            [a, b, c, d, ..] => [a, b, c, d],
        },
        Some(v) => [n(v); 4],
        None => [0.0; 4],
    };
    if clockwise {
        [is, ie, os, oe]
    } else {
        [ie, is, oe, os]
    }
}

/// Where two lines cross, each through two points, unless they are parallel.
fn crossing(a: [Point; 2], b: [Point; 2]) -> Option<Point> {
    let (da, db) = (minus(a[1], a[0]), minus(b[1], b[0]));
    let t = db.y * da.x - db.x * da.y;
    (t * t >= 1e-4).then(|| {
        let along = (db.x * (a[0].y - b[0].y) - db.y * (a[0].x - b[0].x)) / t;
        a[0].lerp(a[1], along)
    })
}

fn minus(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}

/// The circle that rounds one corner of a sector, about the sector's centre:
/// its own centre, and from there where it leaves the straight side and where
/// it meets the arc.
struct Corner {
    c: Point,
    side: Point,
    arc: Point,
}

/// The circle of radius `cr` that touches both the line from `a` to `b` and
/// the arc of `radius`, outside it when `cr` is negative
/// (`computeCornerTangents` in zrender's `roundSector.ts`).
fn corner(a: Point, b: Point, radius: f64, cr: f64) -> Corner {
    let d = minus(a, b);
    let lo = cr / d.x.hypot(d.y);
    let (ox, oy) = (lo * d.y, -lo * d.x);
    let p = Point::new(a.x + ox, a.y + oy);
    let q = Point::new(b.x + ox, b.y + oy);
    let mid = p.lerp(q, 0.5);
    let d = minus(q, p);
    let d2 = d.x * d.x + d.y * d.y;
    let r = radius - cr;
    let s = p.x * q.y - q.x * p.y;
    let root = (r * r * d2 - s * s).max(0.0).sqrt() * if d.y < 0.0 { -1.0 } else { 1.0 };
    let one = Point::new((s * d.y - d.x * root) / d2, (-s * d.x - d.y * root) / d2);
    let other = Point::new((s * d.y + d.x * root) / d2, (-s * d.x + d.y * root) / d2);
    let far = |p: Point| minus(p, mid).x.hypot(minus(p, mid).y);
    let c = if far(one) > far(other) { other } else { one };
    let out = radius / r - 1.0;
    Corner {
        c,
        side: Point::new(-ox, -oy),
        arc: Point::new(c.x * out, c.y * out),
    }
}

impl Corner {
    /// The way to where it meets the arc, from the sector's centre.
    fn on_arc(&self) -> f64 {
        (self.c.y + self.arc.y).atan2(self.c.x + self.arc.x)
    }
}

/// A ring sector from `a0` to `a1` (screen radians, `a0 < a1`), its corners
/// rounded by the radii in `corners`: the inner ones at `a0` and `a1`, then
/// the outer ones (zrender `src/graphic/helper/roundSector.ts`). A whole ring
/// has none.
pub fn sector(c: Point, r0: f64, r1: f64, a0: f64, a1: f64, corners: [f64; 4]) -> Path {
    const LEAST: f64 = 1e-4;
    let mut p = Path::new();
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
    let half = (r1 - r0).abs() / 2.0;
    let [is, ie, os, oe] = corners.map(|r| r.min(half));
    let (outer, inner) = (os.max(oe), is.max(ie));
    let (mut most_outer, mut most_inner) = (outer, inner);
    let on = |r: f64, a: f64| Point::new(r * a.cos(), r * a.sin());
    let (start, end) = ([on(r1, a0), on(r0, a0)], [on(r1, a1), on(r0, a1)]);
    let round = a1 - a0 > LEAST && outer.max(inner) > LEAST;
    // In a narrow one the two corners at an end meet before they are whole.
    if round
        && a1 - a0 < PI
        && let Some(tip) = crossing(start, end)
    {
        let (u, v) = (minus(start[0], tip), minus(end[0], tip));
        let cos = (u.x * v.x + u.y * v.y) / (u.x.hypot(u.y) * v.x.hypot(v.y));
        let a = 1.0 / (cos.clamp(-1.0, 1.0).acos() / 2.0).sin();
        let b = tip.x.hypot(tip.y);
        most_outer = outer.min((r1 - b) / (a + 1.0));
        most_inner = inner.min((r0 - b) / (a - 1.0));
    }
    // Round one corner's own circle, clockwise as a canvas goes.
    let turn = |p: &mut Path, k: &Corner, r: f64, from: Point, to: Point, first: bool| {
        let (from, mut to) = (from.y.atan2(from.x), to.y.atan2(to.x));
        while to < from - 1e-9 {
            to += TAU;
        }
        p.arc(Point::new(c.x + k.c.x, c.y + k.c.y), r, from, to, first);
    };
    if round && most_outer > LEAST {
        let (rs, re) = (os.min(most_outer), oe.min(most_outer));
        let k0 = corner(start[1], start[0], r1, rs);
        let k1 = corner(end[0], end[1], r1, re);
        if most_outer < outer && rs == re {
            turn(&mut p, &k0, most_outer, k0.side, k1.side, true);
        } else {
            let (from, mut to) = (k0.on_arc(), k1.on_arc());
            while to < from - 1e-9 {
                to += TAU;
            }
            if rs > 0.0 {
                turn(&mut p, &k0, rs, k0.side, k0.arc, true);
            }
            p.arc(c, r1, from, to, rs <= 0.0);
            if re > 0.0 {
                turn(&mut p, &k1, re, k1.arc, k1.side, false);
            }
        }
    } else {
        p.arc(c, r1, a0, a1, true);
    }
    if r0 <= 0.0 {
        p.line_to(c);
    } else if round && most_inner > LEAST {
        let (rs, re) = (is.min(most_inner), ie.min(most_inner));
        let k0 = corner(end[1], end[0], r0, -re);
        let k1 = corner(start[0], start[1], r0, -rs);
        if most_inner < inner && rs == re {
            turn(&mut p, &k0, most_inner, k0.side, k1.side, false);
        } else {
            let (mut from, to) = (k0.on_arc(), k1.on_arc());
            while from < to - 1e-9 {
                from += TAU;
            }
            if re > 0.0 {
                turn(&mut p, &k0, re, k0.side, k0.arc, false);
            }
            p.arc(c, r0, from, to, false);
            if rs > 0.0 {
                turn(&mut p, &k1, rs, k1.arc, k1.side, false);
            }
        }
    } else {
        p.arc(c, r0, a1, a0, false);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_sector_is_closed_round_its_centre() {
        let p = sector(Point::new(0.0, 0.0), 0.0, 10.0, 0.0, PI / 2.0, [0.0; 4]);
        assert!(p.segs.len() >= 3);
    }

    /// Where zrender's `roundSector` starts and ends its pieces, for a ring
    /// or a slice of radius 100.
    #[test]
    fn a_sector_s_corners_are_round_as_zrender_s_are() {
        let has = |r0: f64, [a0, a1]: [f64; 2], corners: [f64; 4], want: &[(f64, f64)]| {
            let p = sector(Point::new(0.0, 0.0), r0, 100.0, a0, a1, corners).points();
            for &(x, y) in want {
                let near = |p: &Point| (p.x - x).abs() < 2e-3 && (p.y - y).abs() < 2e-3;
                assert!(p.iter().any(near), "no {x}, {y} in {p:?}");
            }
        };
        let quarter = [0.0, PI / 2.0];
        let outer = [
            (89.443, 0.0),
            (99.381, 11.111),
            (11.111, 99.381),
            (0.0, 89.443),
        ];
        let inner = [
            (0.0, 59.161),
            (8.333, 49.301),
            (49.301, 8.333),
            (59.161, 0.0),
        ];
        has(50.0, quarter, [10.0; 4], &outer);
        has(50.0, quarter, [10.0; 4], &inner);
        has(0.0, quarter, [10.0; 4], &outer);
        has(0.0, quarter, [10.0; 4], &[(0.0, 0.0)]);
        has(
            50.0,
            quarter,
            [4.0, 6.0, 8.0, 10.0],
            &[
                (91.652, 0.0),
                (99.621, 8.696),
                (11.111, 99.381),
                (0.0, 89.443),
                (0.0, 55.678),
                (5.357, 49.712),
                (49.863, 3.704),
                (53.852, 0.0),
            ],
        );
        // Two corners that meet are one round end.
        has(
            50.0,
            [0.0, 0.1],
            [20.0; 4],
            &[
                (95.121, 0.0),
                (94.646, 9.496),
                (52.302, 5.248),
                (52.565, 0.0),
            ],
        );
        has(
            50.0,
            [-1.0, 3.0],
            [10.0; 4],
            &[
                (48.326, -75.263),
                (63.045, -77.623),
                (-96.818, 25.025),
                (-88.548, 12.622),
                (-58.569, 8.349),
                (-47.631, 15.207),
                (33.650, -36.983),
                (31.965, -49.782),
            ],
        );
    }

    #[test]
    fn a_list_of_corners_is_inner_before_outer_and_a_percentage_of_the_radius() {
        let of = |v: Value, clockwise: bool| sector_corners(Some(&v), 200.0, clockwise);
        assert_eq!(of(json!(4), true), [4.0; 4]);
        assert_eq!(of(json!("10%"), true), [20.0; 4]);
        assert_eq!(of(json!([4]), true), [4.0, 4.0, 0.0, 0.0]);
        assert_eq!(of(json!([4, 6]), true), [4.0, 4.0, 6.0, 6.0]);
        assert_eq!(of(json!([4, 6, 8]), true), [4.0, 6.0, 8.0, 8.0]);
        assert_eq!(of(json!([4, 6, 8, "5%"]), true), [4.0, 6.0, 8.0, 10.0]);
        // The start is where the pie starts, whichever way it goes.
        assert_eq!(of(json!([4, 6, 8, 10]), false), [6.0, 4.0, 10.0, 8.0]);
        assert_eq!(sector_corners(None, 200.0, true), [0.0; 4]);
    }

    /// The start and end of each item in ECharts' degrees less the turns its
    /// layout adds, from a pie over the whole of `option`.
    fn degrees(
        values: &[f64],
        least: f64,
        pad: f64,
        start: f64,
        end: Option<f64>,
        clockwise: bool,
    ) -> Vec<(f64, f64)> {
        let start = -start.to_radians();
        let end = end.map_or(start - TAU, |e| -e.to_radians());
        let shares: Vec<Option<f64>> = values
            .iter()
            .map(|&value| value.is_finite().then_some(value))
            .collect();
        Shares {
            start,
            sweep: sweep(start, end, clockwise),
            least: least.to_radians(),
            pad: pad.to_radians(),
            even: false,
            zero_sum: true,
        }
        .of(&shares)
        .into_iter()
        .flatten()
        .map(|(a, b)| ((a - start).to_degrees(), (b - start).to_degrees()))
        .collect()
    }

    fn same(got: Vec<(f64, f64)>, want: &[(f64, f64)]) {
        let near = got.len() == want.len()
            && got
                .iter()
                .zip(want)
                .all(|(g, w)| (g.0 - w.0).abs() < 1e-3 && (g.1 - w.1).abs() < 1e-3);
        assert!(near, "{got:?} is not {want:?}");
    }

    /// The numbers are what ECharts lays the same series out with.
    #[test]
    fn a_pie_sweeps_the_way_it_is_drawn() {
        let whole = |start, end, clockwise| degrees(&[1.0], 0.0, 0.0, start, Some(end), clockwise);
        same(whole(90.0, 180.0, true), &[(0.0, 270.0)]);
        same(whole(90.0, 180.0, false), &[(0.0, -90.0)]);
        same(whole(180.0, 360.0, true), &[(0.0, 180.0)]);
        same(whole(180.0, 0.0, true), &[(0.0, 180.0)]);
        same(whole(0.0, 180.0, false), &[(0.0, -180.0)]);
        same(whole(90.0, 90.0, true), &[(0.0, 0.0)]);
        same(whole(90.0, -270.0, true), &[(0.0, 360.0)]);
        same(whole(90.0, 450.0, false), &[(0.0, -360.0)]);
        same(whole(90.0, -400.0, true), &[(0.0, 360.0)]);
        same(
            degrees(&[1.0], 0.0, 0.0, 90.0, None, false),
            &[(0.0, -360.0)],
        );
    }

    #[test]
    fn a_least_angle_is_taken_from_the_others_once() {
        let least = |values: &[f64], least| degrees(values, least, 0.0, 90.0, None, true);
        same(
            least(&[10.0, 17.0, 73.0], 60.0),
            &[(0.0, 60.0), (60.0, 116.6667), (116.6667, 360.0)],
        );
        same(
            least(&[0.0, 1.0, 9.0], 20.0),
            &[(0.0, 20.0), (20.0, 54.0), (54.0, 360.0)],
        );
        // Not enough for all of them: each has the same.
        same(
            least(&[1.0, 1.0, 1.0, 97.0], 130.0),
            &[(0.0, 90.0), (90.0, 180.0), (180.0, 270.0), (270.0, 360.0)],
        );
        same(
            least(&[0.0, 0.0, 0.0], 0.0),
            &[(0.0, 120.0), (120.0, 240.0), (240.0, 360.0)],
        );
        // Beside half a circle, a value is measured against the whole one.
        same(
            degrees(&[1.0, 9.0], 30.0, 0.0, 180.0, Some(0.0), true),
            &[(0.0, 18.0), (18.0, 180.0)],
        );
    }

    #[test]
    fn a_gap_is_half_on_each_side() {
        let pad =
            |values: &[f64], least, clockwise| degrees(values, least, 5.0, 90.0, None, clockwise);
        same(pad(&[10.0, 90.0], 0.0, true), &[(2.5, 33.5), (38.5, 357.5)]);
        same(
            pad(&[10.0, 90.0], 0.0, false),
            &[(-2.5, -33.5), (-38.5, -357.5)],
        );
        same(
            pad(&[10.0, 90.0], 60.0, true),
            &[(2.5, 62.5), (67.5, 357.5)],
        );
        // An item narrower than the gap takes the gap and shows none of itself.
        same(pad(&[1.0, 99.0], 0.0, true), &[(2.5, 2.5), (7.5, 357.5)]);
        same(
            pad(&[1.0, f64::NAN, 3.0], 0.0, true),
            &[(2.5, 87.5), (92.5, 357.5)],
        );
        same(
            degrees(&[1.0, 1.0, 1.0], 0.0, 150.0, 90.0, None, true),
            &[(60.0, 60.0), (180.0, 180.0), (300.0, 300.0)],
        );
    }
}
