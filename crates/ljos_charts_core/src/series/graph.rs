//! Graph series: `none` (the nodes' own x and y fitted into the box),
//! `circular` and `force` layouts.
//!
//! Ported from ECharts `src/chart/graph/GraphSeries.ts` (the defaults:
//! circles of 10, grey edges at 0.5, the force's repulsion 0–50, gravity
//! 0.1, edge length 30, friction 0.6), `simpleLayout.ts` and
//! `createView.ts` (the data's box fitted into the series' box, keeping
//! its aspect), `circularLayout.ts` and `circularLayoutHelper.ts` (around
//! the circle by symbol size, edges pulled towards the centre),
//! `forceLayout.ts` and `forceHelper.ts` (the step, run here until the
//! friction has cooled, so the drawn layout is the settled one), and
//! `categoryVisual.ts` (a node's colour from its category).
//! Edge symbols and roaming are not ported yet.

use super::{boxed, item_color, number, value_of};
use crate::cartesian::draw_symbol;
use crate::color::Color;
use crate::model::{Ctx, Hit, HitShape, Layout, SeriesRef};
use crate::option::{at, color, flag, list, num, text};
use crate::scene::{Align, Baseline, Path, Point, Rect, Scene, Stroke, Text};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};

/// A small deterministic generator, so a force layout starts the same way
/// every time it is drawn (ECharts uses `Math.random`).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn linear(v: f64, from: (f64, f64), to: (f64, f64)) -> f64 {
    if from.1 == from.0 {
        (to.0 + to.1) / 2.0
    } else {
        to.0 + (to.1 - to.0) * ((v - from.0) / (from.1 - from.0)).clamp(0.0, 1.0)
    }
}

fn pair(v: Option<&Value>, default: (f64, f64)) -> (f64, f64) {
    match v {
        Some(Value::Array(a)) if a.len() == 2 => (
            a[0].as_f64().unwrap_or(default.0),
            a[1].as_f64().unwrap_or(default.1),
        ),
        Some(Value::Number(n)) => {
            let n = n.as_f64().unwrap_or(default.0);
            (n, n)
        }
        _ => default,
    }
}

pub fn draw(ctx: &Ctx, scene: &mut Scene, out: &mut Layout, area: Rect, s: &SeriesRef) {
    let opt = s.opt;
    let items = if opt.get("data").is_some() {
        list(opt, "data")
    } else {
        list(opt, "nodes")
    };
    if items.is_empty() {
        return;
    }
    let categories = list(opt, "categories");
    let hidden_cat = |item: &Value| {
        item.get("category")
            .and_then(Value::as_u64)
            .and_then(|c| categories.get(c as usize))
            .and_then(|c| text(c, "name"))
            .is_some_and(|n| ctx.hidden.contains(n))
    };
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (k, it) in items.iter().enumerate() {
        let name = it
            .get("id")
            .or(it.get("name"))
            .map(|n| crate::data::Cell::from_json(n).label())
            .unwrap_or_else(|| k.to_string());
        by_name.insert(name, k);
        if let Some(n) = it.get("name") {
            by_name
                .entry(crate::data::Cell::from_json(n).label())
                .or_insert(k);
        }
    }
    let find = |v: Option<&Value>| -> Option<usize> {
        match v? {
            Value::Number(k) => k.as_u64().map(|k| k as usize).filter(|k| *k < items.len()),
            other => by_name
                .get(&crate::data::Cell::from_json(other).label())
                .copied(),
        }
    };
    let links: Vec<(usize, usize, &Value)> = (if opt.get("links").is_some() {
        list(opt, "links")
    } else {
        list(opt, "edges")
    })
    .into_iter()
    .filter_map(|l| Some((find(l.get("source"))?, find(l.get("target"))?, l)))
    .collect();
    let b = boxed(opt, json!({"left": "center", "top": "center"}), area);
    let b = if opt.get("width").is_none() && opt.get("right").is_none() && opt.get("left").is_none()
    {
        area
    } else {
        b
    };
    let layout = text(opt, "layout").unwrap_or("none");
    let symbol_size = |it: &Value| match it.get("symbolSize").or(opt.get("symbolSize")) {
        Some(Value::Array(a)) => a.first().and_then(Value::as_f64).unwrap_or(10.0),
        Some(v) => v.as_f64().unwrap_or(10.0),
        None => 10.0,
    };
    let n = items.len();
    let mut pos: Vec<Point> = vec![Point::new(0.0, 0.0); n];
    let c = Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0);
    let r = b.w.min(b.h) / 2.0;
    let mut circular_center = None;
    match layout {
        "circular" => {
            let sizes: Vec<f64> = items.iter().map(|it| symbol_size(it).max(0.0)).collect();
            let halves: Vec<f64> = sizes
                .iter()
                .map(|s| {
                    let h = (s / 2.0 / r).asin();
                    if h.is_nan() { FRAC_PI_2 } else { h }
                })
                .collect();
            let sum: f64 = halves.iter().map(|h| 2.0 * h).sum();
            let remain = (TAU - sum) / n as f64 / 2.0;
            let mut angle = 0.0;
            for k in 0..n {
                angle += remain + halves[k];
                pos[k] = Point::new(c.x + r * angle.cos(), c.y + r * angle.sin());
                angle += remain + halves[k];
            }
            circular_center = Some(c);
        }
        "force" => {
            let mut rng = Lcg(0x5eed ^ n as u64);
            for (k, it) in items.iter().enumerate() {
                pos[k] = match (num(it, "x"), num(it, "y")) {
                    (Some(x), Some(y)) => Point::new(x, y),
                    _ => Point::new(
                        c.x + b.w * (rng.next() - 0.5),
                        c.y + b.h * (rng.next() - 0.5),
                    ),
                };
            }
            let values: Vec<f64> = items.iter().map(|it| value_of(it).unwrap_or(0.0)).collect();
            let vext = values
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                    (a.min(*v), b.max(*v))
                });
            let rep_range = pair(at(opt, "force.repulsion"), (50.0, 50.0));
            let rep_range = if at(opt, "force.repulsion").is_none() {
                (0.0, 50.0)
            } else {
                rep_range
            };
            let rep: Vec<f64> = values.iter().map(|v| linear(*v, vext, rep_range)).collect();
            let len_range = pair(at(opt, "force.edgeLength"), (30.0, 30.0));
            let evals: Vec<f64> = links
                .iter()
                .map(|l| num(l.2, "value").unwrap_or(0.0))
                .collect();
            let eext = evals
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                    (a.min(*v), b.max(*v))
                });
            let lens: Vec<f64> = evals
                .iter()
                .map(|v| linear(*v, eext, (len_range.1, len_range.0)))
                .collect();
            let gravity = num(opt, "force.gravity").unwrap_or(0.1);
            let fixed: Vec<bool> = items
                .iter()
                .map(|it| flag(it, "fixed").unwrap_or(false))
                .collect();
            let weights: Vec<f64> = rep.clone();
            let mut prev = pos.clone();
            let mut friction = num(opt, "force.friction").unwrap_or(0.6) * 0.8;
            while friction >= 0.01 {
                for (e, &(a, bb, _)) in links.iter().enumerate() {
                    if a == bb {
                        continue;
                    }
                    let (pa, pb) = (pos[a], pos[bb]);
                    let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
                    let dist = dx.hypot(dy).max(1e-6);
                    let d = dist - lens[e];
                    let (ux, uy) = (dx / dist, dy / dist);
                    let w = {
                        let s = weights[a] + weights[bb];
                        if s > 0.0 { weights[bb] / s } else { 0.5 }
                    };
                    if !fixed[a] {
                        pos[a].x += ux * w * d * friction;
                        pos[a].y += uy * w * d * friction;
                    }
                    if !fixed[bb] {
                        pos[bb].x -= ux * (1.0 - w) * d * friction;
                        pos[bb].y -= uy * (1.0 - w) * d * friction;
                    }
                }
                for k in 0..n {
                    if !fixed[k] {
                        pos[k].x += (c.x - pos[k].x) * gravity * friction;
                        pos[k].y += (c.y - pos[k].y) * gravity * friction;
                    }
                }
                for i in 0..n {
                    for j in (i + 1)..n {
                        let (dx, dy) = (pos[j].x - pos[i].x, pos[j].y - pos[i].y);
                        let d2 = (dx * dx + dy * dy).max(25.0);
                        let rr = (rep[i] + rep[j]) / d2;
                        if !fixed[i] {
                            prev[i].x += dx * rr;
                            prev[i].y += dy * rr;
                        }
                        if !fixed[j] {
                            prev[j].x -= dx * rr;
                            prev[j].y -= dy * rr;
                        }
                    }
                }
                for k in 0..n {
                    if !fixed[k] {
                        let (vx, vy) = (pos[k].x - prev[k].x, pos[k].y - prev[k].y);
                        prev[k] = pos[k];
                        pos[k].x += vx * friction;
                        pos[k].y += vy * friction;
                    }
                }
                friction *= 0.992;
            }
        }
        _ => {
            // `none`: the data's box fitted into the series' box, its aspect kept.
            let pts: Vec<(f64, f64)> = items
                .iter()
                .map(|it| (num(it, "x").unwrap_or(0.0), num(it, "y").unwrap_or(0.0)))
                .collect();
            let (mut x0, mut y0, mut x1, mut y1) = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for (x, y) in &pts {
                x0 = x0.min(*x);
                y0 = y0.min(*y);
                x1 = x1.max(*x);
                y1 = y1.max(*y);
            }
            if x1 - x0 == 0.0 {
                x0 -= 1.0;
                x1 += 1.0;
            }
            if y1 - y0 == 0.0 {
                y0 -= 1.0;
                y1 += 1.0;
            }
            let k = (b.w / (x1 - x0)).min(b.h / (y1 - y0));
            let ox = b.x + (b.w - (x1 - x0) * k) / 2.0;
            let oy = b.y + (b.h - (y1 - y0) * k) / 2.0;
            for (i, (x, y)) in pts.iter().enumerate() {
                pos[i] = Point::new(ox + (x - x0) * k, oy + (y - y0) * k);
            }
        }
    }
    let grow = ctx.grow();
    let pos: Vec<Point> = pos
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let p = Point::new(
                ctx.tween_value(s.index, k, 0, p.x),
                ctx.tween_value(s.index, k, 1, p.y),
            );
            Point::new(c.x + (p.x - c.x) * grow, c.y + (p.y - c.y) * grow)
        })
        .collect();
    let colors: Vec<Color> = items
        .iter()
        .enumerate()
        .map(|(k, it)| {
            let cat = it
                .get("category")
                .and_then(Value::as_u64)
                .map(|c| c as usize);
            let fallback = match cat {
                Some(ci) => categories
                    .get(ci)
                    .and_then(|c| color(c, "itemStyle.color"))
                    .unwrap_or_else(|| ctx.theme.series_color(ci)),
                None => color(opt, "itemStyle.color").unwrap_or(if categories.is_empty() {
                    s.color
                } else {
                    ctx.theme.series_color(k)
                }),
            };
            item_color(it, fallback)
        })
        .collect();
    let hover = ctx.hover.filter(|(si, _)| *si == s.index).map(|(_, i)| i);
    let base_opacity = num(opt, "lineStyle.opacity").unwrap_or(0.5) as f32;
    for &(a, bb, l) in &links {
        if hidden_cat(items[a]) || hidden_cat(items[bb]) {
            continue;
        }
        let style = |p: &str| at(l, p).or_else(|| at(opt, p));
        let lit = hover.is_some_and(|h| h == a || h == bb);
        let opacity = style("lineStyle.opacity")
            .and_then(Value::as_f64)
            .map_or(base_opacity, |o| o as f32);
        let col = match style("lineStyle.color").and_then(Value::as_str) {
            Some("source") => colors[a],
            Some("target") => colors[bb],
            Some(cs) => Color::parse(cs).unwrap_or(ctx.theme.neutral(50)),
            None => ctx.theme.neutral(50),
        };
        let width = style("lineStyle.width")
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        let curve = style("lineStyle.curveness")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let (p1, p2) = (pos[a], pos[bb]);
        let mut path = Path::new();
        path.move_to(p1);
        if curve != 0.0 {
            let cp = match circular_center {
                Some(cc) => {
                    let c3 = curve * 3.0;
                    let (mx, my) = ((p1.x + p2.x) / 2.0, (p1.y + p2.y) / 2.0);
                    Point::new(cc.x * c3 + mx * (1.0 - c3), cc.y * c3 + my * (1.0 - c3))
                }
                None => Point::new(
                    (p1.x + p2.x) / 2.0 - (p1.y - p2.y) * curve,
                    (p1.y + p2.y) / 2.0 - (p2.x - p1.x) * curve,
                ),
            };
            // A quadratic as a cubic.
            path.cubic_to(
                Point::new(
                    p1.x + 2.0 / 3.0 * (cp.x - p1.x),
                    p1.y + 2.0 / 3.0 * (cp.y - p1.y),
                ),
                Point::new(
                    p2.x + 2.0 / 3.0 * (cp.x - p2.x),
                    p2.y + 2.0 / 3.0 * (cp.y - p2.y),
                ),
                p2,
            );
        } else {
            path.line_to(p2);
        }
        scene.stroke_path(
            path,
            Stroke {
                color: col.faded(if lit { 1.0 } else { opacity }),
                width: if lit { width + 1.0 } else { width },
            },
        );
    }
    let symbol = text(opt, "symbol").unwrap_or("circle");
    let label_show = flag(opt, "label.show").unwrap_or(false);
    let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
    for (k, it) in items.iter().enumerate() {
        if hidden_cat(it) {
            continue;
        }
        let p = pos[k];
        let sz = symbol_size(it) * if hover == Some(k) { 1.2 } else { 1.0 };
        let sym = text(it, "symbol").unwrap_or(symbol);
        draw_symbol(scene, sym, p, sz, colors[k], ctx.theme.surface);
        let name = text(it, "name").unwrap_or_default().to_owned();
        let show = flag(it, "label.show").unwrap_or(label_show) || hover == Some(k);
        if show && !name.is_empty() {
            let (at_p, align, rot) = match circular_center
                .filter(|_| flag(opt, "circular.rotateLabel").unwrap_or(false))
            {
                Some(cc) => {
                    let a = (p.y - cc.y).atan2(p.x - cc.x);
                    let left = p.x < cc.x;
                    let off = sz / 2.0 + 5.0;
                    (
                        Point::new(p.x + a.cos() * off, p.y + a.sin() * off),
                        if left { Align::Right } else { Align::Left },
                        if left { a - std::f64::consts::PI } else { a },
                    )
                }
                None => (Point::new(p.x + sz / 2.0 + 5.0, p.y), Align::Left, 0.0),
            };
            scene.text(Text {
                at: at_p,
                text: name.clone(),
                size,
                color: color(opt, "label.color").unwrap_or(ctx.theme.text_primary),
                align,
                baseline: Baseline::Middle,
                bold: false,
                rotate: rot,
            });
        }
        out.hits.push(Hit {
            series: s.index,
            index: k,
            shape: HitShape::Circle(p, (sz / 2.0).max(5.0)),
            series_name: s.display_name().into(),
            name,
            value: value_of(it).map(number).unwrap_or_default().into(),
            percent: None,
            color: colors[k],
            raw: it.get("value").cloned().unwrap_or(Value::Null).into(),
        });
    }
}
