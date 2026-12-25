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
//! `categoryVisual.ts` (a node's colour from its category),
//! `edgeVisual.ts` and `adjustEdge.ts` (an edge's end symbols, the edge
//! cut back to its nodes' rims where one is drawn), `helper/Line.ts` (the
//! symbols turned along the edge, the edge label's positions),
//! `graphHelper.ts` (`nodeScaleRatio`: nodes grow more slowly than the
//! view) and `roamHelper.ts` (the view panned and zoomed by `roam`).

use super::{boxed_plain, item_color, label_of, number, value_of, value_text};
use crate::cartesian::draw_symbol;
use crate::color::Color;
use crate::layout::{Fields, template};
use crate::model::{Ctx, Hit, HitShape, Layout, RoamArea, SeriesRef};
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
    let b = boxed_plain(opt, json!({"left": "center", "top": "center"}), area);
    let b = if opt.get("width").is_none() && opt.get("right").is_none() && opt.get("left").is_none()
    {
        area
    } else {
        b
    };
    let layout = text(opt, "layout").unwrap_or("none");
    // An item's [w, h] size counts as their mean, as `getSymbolSize` has it.
    let symbol_size = |it: &Value| match it.get("symbolSize").or(opt.get("symbolSize")) {
        Some(Value::Array(a)) => {
            let n: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
            if n.is_empty() {
                10.0
            } else {
                n.iter().sum::<f64>() / n.len() as f64
            }
        }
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
    let grow = ctx.grow(opt, super::marks(opt));
    // The person's pan and zoom, `[x, y, scale]`: a drawn point is
    // `scale * p + (x, y)`. It moves at once, not by a tween.
    let roam = ctx
        .views
        .get(&s.index)
        .and_then(|v| v.roam)
        .unwrap_or([0.0, 0.0, 1.0]);
    let view = |p: Point| Point::new(roam[0] + p.x * roam[2], roam[1] + p.y * roam[2]);
    let moved = ctx.moves(s.index, opt, pos.len());
    let pos: Vec<Point> = pos
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let p = Point::new(moved(k, 0, p.x, None), moved(k, 1, p.y, None));
            view(Point::new(
                c.x + (p.x - c.x) * grow,
                c.y + (p.y - c.y) * grow,
            ))
        })
        .collect();
    let circular_center = circular_center.map(view);
    let node_scale = (roam[2] - 1.0) * num(opt, "nodeScaleRatio").unwrap_or(0.6) + 1.0;
    let (lt, rb) = (
        view(Point::new(b.x, b.y)),
        view(Point::new(b.right(), b.bottom())),
    );
    let roam_rect = if text(opt, "roamTrigger") == Some("global") {
        area
    } else {
        Rect::new(lt.x, lt.y, rb.x - lt.x, rb.y - lt.y)
    };
    if let Some(a) = RoamArea::of(s.index, opt, roam_rect) {
        out.roams.push(a);
    }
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
        let first = scene.len();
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
        let (from_symbol, to_symbol) = ends(at(l, "symbol").or(opt.get("edgeSymbol")), "none");
        let (from_size, to_size) =
            ends_size(at(l, "symbolSize").or(opt.get("edgeSymbolSize")), 10.0);
        let (mut p1, mut p2) = (pos[a], pos[bb]);
        let mut cp = (curve != 0.0).then(|| match circular_center {
            Some(cc) => {
                let c3 = curve * 3.0;
                let (mx, my) = ((p1.x + p2.x) / 2.0, (p1.y + p2.y) / 2.0);
                Point::new(cc.x * c3 + mx * (1.0 - c3), cc.y * c3 + my * (1.0 - c3))
            }
            None => Point::new(
                (p1.x + p2.x) / 2.0 - (p1.y - p2.y) * curve,
                (p1.y + p2.y) / 2.0 - (p2.x - p1.x) * curve,
            ),
        });
        // An end with a symbol stops at its node's rim, so the symbol
        // shows (`adjustEdge.ts`).
        let rim = |k: usize| symbol_size(items[k]) * node_scale / 2.0;
        let (o1, o2) = (p1, p2);
        match cp.as_mut() {
            Some(q) => {
                if from_symbol != "none" {
                    let t = intersect_curve_circle([p1, *q, p2], o1, rim(a));
                    let (m, r) = (quad_at(p1, *q, p2, t), q.lerp(p2, t));
                    p1 = m;
                    *q = r;
                }
                if to_symbol != "none" {
                    let t = intersect_curve_circle([p1, *q, p2], o2, rim(bb));
                    let (l1, m) = (p1.lerp(*q, t), quad_at(p1, *q, p2, t));
                    *q = l1;
                    p2 = m;
                }
            }
            None => {
                let (dx, dy) = (o2.x - o1.x, o2.y - o1.y);
                let len = dx.hypot(dy);
                if len > 0.0 {
                    let (ux, uy) = (dx / len, dy / len);
                    if from_symbol != "none" {
                        let r = rim(a);
                        p1 = Point::new(o1.x + ux * r, o1.y + uy * r);
                    }
                    if to_symbol != "none" {
                        let r = rim(bb);
                        p2 = Point::new(o2.x - ux * r, o2.y - uy * r);
                    }
                }
            }
        }
        let mut path = Path::new();
        path.move_to(p1);
        match cp {
            // A quadratic as a cubic.
            Some(q) => path.cubic_to(p1.lerp(q, 2.0 / 3.0), p2.lerp(q, 2.0 / 3.0), p2),
            None => path.line_to(p2),
        }
        let shown = col.faded(if lit { 1.0 } else { opacity });
        scene.stroke_path(
            path,
            Stroke {
                color: shown,
                width: if lit { width + 1.0 } else { width },
            },
        );
        // The symbols point away from the edge at both ends.
        let (t0, t1) = match cp {
            Some(q) => ((q.x - p1.x, q.y - p1.y), (p2.x - q.x, p2.y - q.y)),
            None => ((p2.x - p1.x, p2.y - p1.y), (p2.x - p1.x, p2.y - p1.y)),
        };
        edge_symbol(
            scene,
            from_symbol,
            p1,
            (-t0.0, -t0.1),
            from_size,
            shown,
            ctx.theme.surface,
        );
        edge_symbol(scene, to_symbol, p2, t1, to_size, shown, ctx.theme.surface);
        let label =
            |p: &str| at(l, &format!("label.{p}")).or_else(|| at(opt, &format!("edgeLabel.{p}")));
        if label("show").and_then(Value::as_bool).unwrap_or(false) {
            let value = l.get("value").and_then(Value::as_f64);
            let name = text(l, "name").unwrap_or_default();
            let shown_value = value.map(number).unwrap_or_default();
            let words = match label("formatter").and_then(Value::as_str) {
                Some(tpl) => template(
                    tpl,
                    &Fields {
                        series: s.display_name(),
                        name,
                        value: &shown_value,
                        percent: "",
                    },
                ),
                None => value.map_or(name.to_owned(), |v| crate::layout::value_label(v, 0)),
            };
            if !words.is_empty() {
                let distance = label("distance").and_then(Value::as_f64).unwrap_or(5.0);
                let position = label("position")
                    .and_then(Value::as_str)
                    .unwrap_or("middle");
                let (at_p, align, baseline, rotate) =
                    edge_label_place(p1, cp, p2, position, distance);
                let size = ctx.font(at(opt, "edgeLabel"), ctx.theme.font_size);
                scene.text(Text {
                    at: at_p,
                    text: words,
                    size,
                    color: color(l, "label.color")
                        .or_else(|| color(opt, "edgeLabel.color"))
                        .unwrap_or(ctx.theme.text_primary)
                        .faded(opacity),
                    align,
                    baseline,
                    bold: false,
                    rotate,
                });
            }
        }
        // `adjacency` holds a node's own links and the nodes at their ends.
        let held = ctx.blur_item(s, |focus, h| focus == "adjacency" && (h == a || h == bb));
        scene.fade_from(first, held);
    }
    let joined = |k: usize, h: usize| {
        links
            .iter()
            .any(|&(a, b, _)| (a == k && b == h) || (a == h && b == k))
    };
    let symbol = text(opt, "symbol").unwrap_or("circle");
    let label_show = flag(opt, "label.show").unwrap_or(false);
    let size = ctx.font(at(opt, "label"), ctx.theme.font_size);
    for (k, it) in items.iter().enumerate() {
        if hidden_cat(it) {
            continue;
        }
        let p = pos[k];
        let sz = symbol_size(it) * node_scale * if hover == Some(k) { 1.2 } else { 1.0 };
        let sym = text(it, "symbol").unwrap_or(symbol);
        let first = scene.len();
        draw_symbol(scene, sym, p, sz, colors[k], ctx.theme.surface);
        let name = text(it, "name").unwrap_or_default().to_owned();
        let show = flag(it, "label.show").unwrap_or(label_show) || hover == Some(k);
        let words = show.then(|| label_of(s, &name, &value_text(it), ""));
        if let Some(words) = words.flatten() {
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
                text: words,
                size,
                color: color(opt, "label.color").unwrap_or(ctx.theme.text_primary),
                align,
                baseline: Baseline::Middle,
                bold: false,
                rotate: rot,
            });
        }
        let held = ctx.blur_item(s, |focus, h| {
            h == k || (focus == "adjacency" && joined(k, h))
        });
        scene.fade_from(first, held);
        out.hits.push(Hit {
            series: s.index,
            index: k,
            shape: HitShape::Circle(p, (sz / 2.0).max(5.0)),
            series_name: s.display_name().into(),
            name,
            value: value_text(it).into(),
            percent: None,
            color: colors[k],
            raw: it.get("value").cloned().unwrap_or(Value::Null).into(),
        });
    }
}

/// A link's `symbol` or the series' `edgeSymbol`: one for both ends, or
/// `[from, to]`.
fn ends<'a>(v: Option<&'a Value>, default: &'a str) -> (&'a str, &'a str) {
    match v {
        Some(Value::String(s)) => (s.as_str(), s.as_str()),
        Some(Value::Array(a)) => (
            a.first().and_then(Value::as_str).unwrap_or(default),
            a.get(1).and_then(Value::as_str).unwrap_or(default),
        ),
        _ => (default, default),
    }
}

fn ends_size(v: Option<&Value>, default: f64) -> (f64, f64) {
    match v {
        Some(Value::Number(n)) => {
            let n = n.as_f64().unwrap_or(default);
            (n, n)
        }
        Some(Value::Array(a)) => (
            a.first().and_then(Value::as_f64).unwrap_or(default),
            a.get(1).and_then(Value::as_f64).unwrap_or(default),
        ),
        _ => (default, default),
    }
}

fn quad_at(p0: Point, p1: Point, p2: Point, t: f64) -> Point {
    p0.lerp(p1, t).lerp(p1.lerp(p2, t), t)
}

/// Where a quadratic edge crosses a node's rim: the nearest tenth, then
/// bisection (`adjustEdge.ts`, `intersectCurveCircle`).
fn intersect_curve_circle(q: [Point; 3], c: Point, r: f64) -> f64 {
    let d2 = |t: f64| {
        let p = quad_at(q[0], q[1], q[2], t);
        (p.x - c.x).powi(2) + (p.y - c.y).powi(2) - r * r
    };
    let mut t = 0.1;
    let mut best = f64::INFINITY;
    for k in 1..=9 {
        let at = k as f64 / 10.0;
        if d2(at).abs() < best {
            best = d2(at).abs();
            t = at;
        }
    }
    let mut interval = 0.1;
    for _ in 0..32 {
        let diff = d2(t);
        if diff.abs() < 1e-2 {
            break;
        }
        let next = d2(t + interval);
        interval /= 2.0;
        t += if (diff < 0.0) == (next >= 0.0) {
            interval
        } else {
            -interval
        };
    }
    t
}

/// One end's symbol, centred on the end and pointing along `dir`
/// (`symbol.ts`: the arrow, the triangle, …), in the edge's colour.
fn edge_symbol(
    scene: &mut Scene,
    kind: &str,
    at: Point,
    dir: (f64, f64),
    size: f64,
    color: Color,
    surface: Color,
) {
    let len = dir.0.hypot(dir.1);
    if kind == "none" || size <= 0.0 || len == 0.0 {
        return;
    }
    let (empty, shape) = match kind.strip_prefix("empty") {
        Some(rest) => (true, rest.to_ascii_lowercase()),
        None => (false, kind.to_owned()),
    };
    // Local x runs across the edge and local y back along it, so the
    // symbol's top (negative y) points along `dir`.
    let (ux, uy) = (dir.0 / len, dir.1 / len);
    let place = |x: f64, y: f64| Point::new(at.x - uy * x - ux * y, at.y + ux * x - uy * y);
    let h = size / 2.0;
    let path = match shape.as_str() {
        "arrow" => {
            let dx = size / 3.0 * 2.0;
            Path::polyline(&[
                place(0.0, -h),
                place(dx, h),
                place(0.0, h / 2.0),
                place(-dx, h),
                place(0.0, -h),
            ])
        }
        "triangle" => Path::polyline(&[place(0.0, -h), place(h, h), place(-h, h), place(0.0, -h)]),
        "diamond" => Path::polyline(&[
            place(0.0, -h),
            place(h, 0.0),
            place(0.0, h),
            place(-h, 0.0),
            place(0.0, -h),
        ]),
        "rect" | "roundrect" | "roundRect" | "square" => Path::polyline(&[
            place(-h, -h),
            place(h, -h),
            place(h, h),
            place(-h, h),
            place(-h, -h),
        ]),
        _ => Path::circle(at, h),
    };
    if empty {
        scene.marks.push(crate::scene::Mark::Path {
            path,
            fill: Some(crate::scene::Fill::Solid(surface)),
            stroke: Some(Stroke { color, width: 1.5 }),
        });
    } else {
        scene.fill_path(path, crate::scene::Fill::Solid(color));
    }
}

/// Where an edge's label goes, its alignment and its turn (clockwise
/// radians), as `helper/Line.ts` lays it out for each `position`.
fn edge_label_place(
    p1: Point,
    cp: Option<Point>,
    p2: Point,
    position: &str,
    distance: f64,
) -> (Point, Align, Baseline, f64) {
    let point_at = |t: f64| cp.map_or(p1.lerp(p2, t), |q| quad_at(p1, q, p2, t));
    let tangent_at = |t: f64| match cp {
        Some(q) => {
            let (a, b) = (p1.lerp(q, t), q.lerp(p2, t));
            (b.x - a.x, b.y - a.y)
        }
        None => (p2.x - p1.x, p2.y - p1.y),
    };
    let unit = |v: (f64, f64)| {
        let l = v.0.hypot(v.1);
        if l == 0.0 {
            (0.0, 0.0)
        } else {
            (v.0 / l, v.1 / l)
        }
    };
    let d = unit((p2.x - p1.x, p2.y - p1.y));
    let side = |v: f64, pos: Align, neg: Align| {
        if v > 0.8 {
            pos
        } else if v < -0.8 {
            neg
        } else {
            Align::Center
        }
    };
    let vside = |v: f64, pos: Baseline, neg: Baseline| {
        if v > 0.8 {
            pos
        } else if v < -0.8 {
            neg
        } else {
            Baseline::Middle
        }
    };
    match position {
        "end" => (
            Point::new(p2.x + d.0 * distance, p2.y + d.1 * distance),
            side(d.0, Align::Left, Align::Right),
            vside(d.1, Baseline::Top, Baseline::Bottom),
            0.0,
        ),
        "start" => (
            Point::new(p1.x - d.0 * distance, p1.y - d.1 * distance),
            side(d.0, Align::Right, Align::Left),
            vside(d.1, Baseline::Bottom, Baseline::Top),
            0.0,
        ),
        _ => {
            let (t, at) = match position {
                "insideStart" | "insideStartTop" | "insideStartBottom" => (0.0, p1),
                "insideEnd" | "insideEndTop" | "insideEndBottom" => (1.0, p2),
                _ => (0.5, point_at(0.5)),
            };
            let tan = unit(tangent_at(t));
            let mut rotate = tan.1.atan2(tan.0);
            if p2.x < p1.x {
                rotate -= std::f64::consts::PI;
            }
            let (dy, baseline) = match position {
                "insideStartTop" | "insideMiddleTop" | "insideEndTop" | "middle" => {
                    (-distance, Baseline::Bottom)
                }
                "insideStartBottom" | "insideMiddleBottom" | "insideEndBottom" => {
                    (distance, Baseline::Top)
                }
                _ => (0.0, Baseline::Middle),
            };
            let dir = if tan.0 < 0.0 { -1.0 } else { 1.0 };
            // `distance` in from an end and `dy` off the edge, in the
            // label's own frame, turned about the end or the middle.
            let (along, align) = match t {
                0.0 => (
                    distance * dir,
                    if tan.0 < 0.0 {
                        Align::Right
                    } else {
                        Align::Left
                    },
                ),
                1.0 => (
                    -distance * dir,
                    if tan.0 >= 0.0 {
                        Align::Right
                    } else {
                        Align::Left
                    },
                ),
                _ => (0.0, Align::Center),
            };
            let (sin, cos) = rotate.sin_cos();
            (
                Point::new(at.x + along * cos - dy * sin, at.y + along * sin + dy * cos),
                align,
                baseline,
                rotate,
            )
        }
    }
}
