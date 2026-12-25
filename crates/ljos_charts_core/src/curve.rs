//! Smooth lines: the curve through a line's points, its cut to a rectangle,
//! and the same curve as short straight pieces for what is filled or dashed.
//!
//! Ported from ECharts `src/chart/line/poly.ts` (`drawSegment`: the control
//! points, `smoothMonotone`). Each control point is kept inside the box of
//! the two points its piece joins, and the other one at that point is moved
//! to match, so the line never leaves its values' extremes.

use crate::option::{at, text};
use crate::scene::{Path, Point, Rect, clip_segment};
use serde_json::Value;

/// How far a curve's straight pieces may be from it, in pixels.
const FLAT: f64 = 0.1;

/// One piece of a curve, between two of its points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cubic {
    pub from: Point,
    pub c1: Point,
    pub c2: Point,
    pub to: Point,
}

impl Cubic {
    fn line(from: Point, to: Point) -> Self {
        Self {
            from,
            c1: from,
            c2: to,
            to,
        }
    }

    /// The box of its four points, which holds the curve.
    fn hull(&self) -> Rect {
        box_of([self.from, self.c1, self.c2, self.to])
    }

    /// The box of the curve itself.
    pub fn bounds(&self) -> Rect {
        let ends = box_of([self.from, self.to]);
        if self.hull() == ends {
            return ends;
        }
        let mut points = vec![self.from];
        self.flatten(&mut points);
        box_of(points)
    }

    /// Both halves, by de Casteljau.
    fn halves(&self) -> (Cubic, Cubic) {
        let mid = |a: Point, b: Point| a.lerp(b, 0.5);
        let (a, b, c) = (
            mid(self.from, self.c1),
            mid(self.c1, self.c2),
            mid(self.c2, self.to),
        );
        let (d, e) = (mid(a, b), mid(b, c));
        let m = mid(d, e);
        (
            Cubic {
                from: self.from,
                c1: a,
                c2: d,
                to: m,
            },
            Cubic {
                from: m,
                c1: e,
                c2: c,
                to: self.to,
            },
        )
    }

    fn at(&self, t: f64) -> Point {
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        Point::new(
            a * self.from.x + b * self.c1.x + c * self.c2.x + d * self.to.x,
            a * self.from.y + b * self.c1.y + c * self.c2.y + d * self.to.y,
        )
    }

    /// The curve after `from`, as the ends of straight pieces no further
    /// than [`FLAT`] from it.
    fn flatten(&self, out: &mut Vec<Point>) {
        let bend =
            |a: Point, b: Point, c: Point| (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y);
        let d = bend(self.from, self.c1, self.c2).max(bend(self.c1, self.c2, self.to));
        let n = (0.75 * d / FLAT).sqrt().ceil().clamp(1.0, 256.0) as usize;
        out.extend((1..n).map(|i| self.at(i as f64 / n as f64)));
        out.push(self.to);
    }

    /// The parts of it inside `r`, added to `out`.
    fn clip(&self, r: &Rect, out: &mut Vec<Cubic>) {
        let h = self.hull();
        if h.within(r).is_none() {
            return;
        }
        if r.contains(Point::new(h.x, h.y)) && r.contains(Point::new(h.right(), h.bottom())) {
            out.push(*self);
        } else if h.w.max(h.h) < 0.5 {
            if let Some((a, b)) = clip_segment(self.from, self.to, r) {
                out.push(Cubic::line(a, b));
            }
        } else {
            let (a, b) = self.halves();
            a.clip(r, out);
            b.clip(r, out);
        }
    }
}

/// The box of `points`.
pub fn box_of(points: impl IntoIterator<Item = Point>) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in points {
        (x0, y0) = (x0.min(p.x), y0.min(p.y));
        (x1, y1) = (x1.max(p.x), y1.max(p.y));
    }
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// The axis along which a curve keeps going the way its points go
/// (`smoothMonotone`): along `X`, it is flat at every point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Monotone {
    X,
    Y,
}

/// How a line is smoothed; not at all by default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Smoothing {
    /// `smooth`: 0 is straight, and `true` is a half.
    pub amount: f64,
    pub monotone: Option<Monotone>,
}

impl Smoothing {
    /// What a line series' option says. A stepped line is not smoothed.
    pub fn of(opt: &Value) -> Self {
        let stepped = matches!(opt.get("step"), Some(Value::Bool(true) | Value::String(_)));
        let amount = match at(opt, "smooth") {
            Some(Value::Bool(true)) => 0.5,
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            _ => 0.0,
        };
        Self {
            amount: if stepped { 0.0 } else { amount.max(0.0) },
            monotone: match text(opt, "smoothMonotone") {
                Some("x") => Some(Monotone::X),
                Some("y") => Some(Monotone::Y),
                _ => None,
            },
        }
    }

    pub fn is_straight(&self) -> bool {
        self.amount == 0.0
    }

    /// The curve through `points`: `drawSegment`.
    pub fn curve(&self, points: &[Point]) -> Vec<Cubic> {
        let smooth = self.amount;
        let mut out = Vec::with_capacity(points.len().saturating_sub(1));
        let Some(&first) = points.first() else {
            return out;
        };
        let (mut from, mut c1) = (first, first);
        for (i, &p) in points.iter().enumerate().skip(1) {
            let (dx, dy) = (p.x - from.x, p.y - from.y);
            // Too near the last one to give a direction.
            if dx * dx + dy * dy < 0.5 {
                continue;
            }
            let next = points[i + 1..].iter().copied().find(|n| *n != p);
            let (c2, leave) = match (next, self.monotone) {
                (None, _) => (p, p),
                (Some(n), Some(Monotone::X)) => {
                    let way = if n.x > from.x { smooth } else { -smooth };
                    (
                        Point::new(p.x - way * dx.abs(), p.y),
                        Point::new(p.x + way * (n.x - p.x).abs(), p.y),
                    )
                }
                (Some(n), Some(Monotone::Y)) => {
                    let way = if n.y > from.y { smooth } else { -smooth };
                    (
                        Point::new(p.x, p.y - way * dy.abs()),
                        Point::new(p.x, p.y + way * (n.y - p.y).abs()),
                    )
                }
                (Some(n), None) => {
                    let (before, after) = (dx.hypot(dy), (n.x - p.x).hypot(n.y - p.y));
                    let k = smooth * after / (before + after);
                    // Along the neighbours' direction, but inside the box of
                    // the points it goes between; the one arriving is
                    // opposite it, then inside its own box; the one leaving
                    // follows that.
                    let leave = Point::new(p.x + (n.x - from.x) * k, p.y + (n.y - from.y) * k);
                    let leave = held(leave, p, n);
                    let arrive = held(opposite(leave, p, before / after), from, p);
                    (arrive, opposite(arrive, p, after / before))
                }
            };
            out.push(Cubic {
                from,
                c1,
                c2,
                to: p,
            });
            (from, c1) = (p, leave);
        }
        out
    }

    /// The line through `points` as straight pieces: `points` themselves
    /// where it is not smoothed.
    pub fn line(&self, points: &[Point]) -> Vec<Point> {
        if self.is_straight() || points.len() < 2 {
            points.to_vec()
        } else {
            flatten(points[0], &self.curve(points))
        }
    }
}

/// `p` kept inside the box of `a` and `b`.
fn held(p: Point, a: Point, b: Point) -> Point {
    Point::new(
        p.x.clamp(a.x.min(b.x), a.x.max(b.x)),
        p.y.clamp(a.y.min(b.y), a.y.max(b.y)),
    )
}

/// The point across `about` from `p`, `k` times as far.
fn opposite(p: Point, about: Point, k: f64) -> Point {
    Point::new(about.x - (p.x - about.x) * k, about.y - (p.y - about.y) * k)
}

/// The curve as a polyline from `start`.
pub fn flatten(start: Point, curve: &[Cubic]) -> Vec<Point> {
    let mut out = vec![start];
    for c in curve {
        c.flatten(&mut out);
    }
    out
}

/// Whether `next` goes on where `c` ends.
fn joins(c: &Cubic, next: &Cubic) -> bool {
    (c.to.x - next.from.x).abs() < 1e-6 && (c.to.y - next.from.y).abs() < 1e-6
}

/// The curve as a path, broken where a piece does not start at the end of
/// the one before it.
pub fn path(curve: &[Cubic]) -> Path {
    let mut path = Path::new();
    for (i, c) in curve.iter().enumerate() {
        if i == 0 || !joins(&curve[i - 1], c) {
            path.move_to(c.from);
        }
        path.cubic_to(c.c1, c.c2, c.to);
    }
    path
}

/// The runs of a curve inside `r`. The pieces kept are the curve's own, so
/// it has the same shape however much of it `r` shows.
pub fn clip(curve: &[Cubic], r: &Rect) -> Vec<Vec<Cubic>> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return Vec::new();
    }
    // A line along the edge is inside, rounding or not.
    let r = r.inset(-1e-6);
    let mut pieces = Vec::with_capacity(curve.len());
    for c in curve {
        c.clip(&r, &mut pieces);
    }
    let mut runs: Vec<Vec<Cubic>> = Vec::new();
    for c in pieces {
        match runs.last_mut() {
            Some(run) if run.last().is_some_and(|l| joins(l, &c)) => {
                run.push(c);
            }
            _ => runs.push(vec![c]),
        }
    }
    runs
}

/// The curve through `points` that ZRender's `smoothBezier.ts` draws for a
/// polyline's `smooth`: each control point along the line between the
/// points on either side, as far as its share of the way.
pub fn bezier(points: &[Point], smooth: f64) -> Vec<Cubic> {
    let far = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
    // The controls before and after each point; the ends are their own.
    let controls: Vec<(Point, Point)> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let (Some(&a), Some(&b)) = (
                i.checked_sub(1).and_then(|i| points.get(i)),
                points.get(i + 1),
            ) else {
                return (p, p);
            };
            let (dx, dy) = ((b.x - a.x) * smooth, (b.y - a.y) * smooth);
            let (d0, d1) = (far(p, a), far(p, b));
            let sum = if d0 + d1 == 0.0 { 1.0 } else { d0 + d1 };
            let (t0, t1) = (d0 / sum, d1 / sum);
            (
                Point::new(p.x - dx * t0, p.y - dy * t0),
                Point::new(p.x + dx * t1, p.y + dy * t1),
            )
        })
        .collect();
    points
        .windows(2)
        .zip(controls.windows(2))
        .map(|(p, c)| Cubic {
            from: p[0],
            c1: c[0].1,
            c2: c[1].0,
            to: p[1],
        })
        .collect()
}

/// What of a curve is left of `x`, in as many runs as it goes there and back.
pub fn left_of(curve: &[Cubic], x: f64) -> Vec<Cubic> {
    let all = box_of(curve.iter().flat_map(|c| [c.from, c.c1, c.c2, c.to]));
    let left = Rect::new(all.x - 1.0, all.y - 1.0, x - all.x + 1.0, all.h + 2.0);
    clip(curve, &left).concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn points(list: &[(f64, f64)]) -> Vec<Point> {
        list.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    fn smoothing(opt: Value) -> Smoothing {
        Smoothing::of(&opt)
    }

    #[test]
    fn what_is_left_of_a_line_is_all_of_it_where_a_curve_turns_back() {
        let ends = points(&[(0.0, 0.0), (100.0, 0.0), (200.0, 1000.0), (300.0, 1000.0)]);
        let curve = bezier(&ends, 0.8);
        // The middle piece swings out to the right, back and out again.
        let whole = flatten(curve[0].from, &curve);
        let turns = whole.windows(2).any(|w| w[1].x < w[0].x);
        assert!(turns, "the curve goes one way");
        let left = left_of(&curve, 155.0);
        assert!(left.iter().all(|c| c.from.x < 155.5 && c.to.x < 155.5));
        // Each point of the whole that is left of the line is on what is left.
        let drawn: Vec<Point> = left.iter().flat_map(|c| flatten(c.from, &[*c])).collect();
        for p in whole.iter().filter(|p| p.x < 154.0) {
            let off = drawn.windows(2).map(|w| {
                let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
                let along = (p.x - w[0].x) * dx + (p.y - w[0].y) * dy;
                let t = (along / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
                (w[0].x + dx * t - p.x).hypot(w[0].y + dy * t - p.y)
            });
            let off = off.fold(f64::INFINITY, f64::min);
            assert!(off < 1.0, "{p:?} is {off} from what is drawn");
        }
        // Two runs, and a path that lifts its pen between them.
        let starts = 1 + left.windows(2).filter(|w| !joins(&w[0], &w[1])).count();
        assert_eq!(starts, 2);
    }

    /// Values 0, 0, 10, 0, 0 a hundred pixels apart on a hundred high.
    fn bump() -> Vec<Point> {
        points(&[
            (0.0, 100.0),
            (100.0, 100.0),
            (200.0, 0.0),
            (300.0, 100.0),
            (400.0, 100.0),
        ])
    }

    #[test]
    fn a_smooth_line_keeps_between_the_values_it_joins() {
        for amount in [json!(true), json!(0.2), json!(1)] {
            let s = smoothing(json!({"smooth": amount}));
            for c in s.curve(&bump()) {
                let ends = box_of([c.from, c.to]);
                let b = c.bounds();
                assert!(
                    b.y >= ends.y - 1e-9 && b.bottom() <= ends.bottom() + 1e-9,
                    "{c:?} leaves its values at {amount}"
                );
            }
            // Flat where two values are the same.
            let flat = s.curve(&bump())[0];
            assert_eq!(flat.bounds(), Rect::new(0.0, 100.0, 100.0, 0.0));
        }
    }

    #[test]
    fn a_smooth_line_bends_through_a_rise() {
        let c = smoothing(json!({"smooth": true})).curve(&points(&[
            (0.0, 0.0),
            (100.0, 50.0),
            (200.0, 100.0),
            (300.0, 0.0),
        ]));
        // Half way up a straight rise, both control points lie on it.
        assert_eq!(c[0].c2, Point::new(50.0, 25.0));
        assert_eq!(c[1].c1, Point::new(150.0, 75.0));
        assert_eq!(c[2].to, Point::new(300.0, 0.0));
    }

    #[test]
    fn monotone_in_x_is_flat_at_every_point() {
        let s = smoothing(json!({"smooth": 0.5, "smoothMonotone": "x"}));
        for c in &s.curve(&bump())[1..3] {
            assert_eq!(c.c1.y, c.from.y);
            assert_eq!(c.c2.y, c.to.y);
            assert_eq!(c.c1.x, c.from.x + 50.0);
            assert_eq!(c.c2.x, c.to.x - 50.0);
        }
    }

    #[test]
    fn monotone_in_y_is_upright_at_every_point() {
        let s = smoothing(json!({"smooth": 0.5, "smoothMonotone": "y"}));
        let down: Vec<Point> = bump().iter().map(|p| Point::new(p.y, p.x)).collect();
        for c in &s.curve(&down)[1..3] {
            assert_eq!(c.c1.x, c.from.x);
            assert_eq!(c.c2.x, c.to.x);
        }
    }

    #[test]
    fn a_stepped_line_is_not_smoothed() {
        assert!(smoothing(json!({"smooth": true, "step": "end"})).is_straight());
        assert!(!smoothing(json!({"smooth": true, "step": false})).is_straight());
    }

    #[test]
    fn points_that_repeat_are_passed_over() {
        let s = smoothing(json!({"smooth": true}));
        let twice = points(&[
            (0.0, 0.0),
            (0.0, 0.0),
            (50.0, 20.0),
            (50.0, 20.0),
            (90.0, 0.0),
        ]);
        let once = points(&[(0.0, 0.0), (50.0, 20.0), (90.0, 0.0)]);
        assert_eq!(s.curve(&twice), s.curve(&once));
        assert!(s.curve(&twice[..2]).is_empty());
        assert!(s.curve(&[]).is_empty());
    }

    #[test]
    fn a_cut_curve_keeps_its_shape() {
        let s = smoothing(json!({"smooth": true}));
        let whole = s.curve(&bump());
        let cut = clip(&whole, &Rect::new(0.0, 0.0, 150.0, 100.0));
        assert_eq!(cut.len(), 1);
        // What was wholly inside is the same piece.
        assert_eq!(cut[0][0], whole[0]);
        let end = cut[0].last().unwrap().to;
        assert!((end.x - 150.0).abs() < 1e-3, "{end:?}");
        // Where it is cut it is where the whole curve is.
        let all = flatten(whole[0].from, &whole);
        let near = all
            .windows(2)
            .find(|w| w[0].x <= end.x && w[1].x >= end.x)
            .map(|w| w[0].lerp(w[1], (end.x - w[0].x) / (w[1].x - w[0].x)))
            .unwrap();
        assert!((near.y - end.y).abs() < 0.3, "{near:?} is not {end:?}");
    }

    #[test]
    fn a_curve_leaving_the_top_comes_back_as_another_run() {
        let whole = smoothing(json!({"smooth": true})).curve(&bump());
        let cut = clip(&whole, &Rect::new(0.0, 50.0, 400.0, 50.0));
        assert_eq!(cut.len(), 2);
        assert!(cut.iter().flatten().all(|c| c.bounds().y >= 49.999));
        assert!(clip(&whole, &Rect::new(0.0, 0.0, 0.0, 100.0)).is_empty());
    }

    #[test]
    fn straight_pieces_follow_the_curve() {
        let s = smoothing(json!({"smooth": true}));
        let line = s.line(&bump());
        assert_eq!(line.first(), Some(&Point::new(0.0, 100.0)));
        assert_eq!(line.last(), Some(&Point::new(400.0, 100.0)));
        assert!(line.contains(&Point::new(200.0, 0.0)));
        assert!(line.len() > 20 && line.len() < 200, "{}", line.len());
        assert_eq!(Smoothing::default().line(&bump()), bump());
    }
}
