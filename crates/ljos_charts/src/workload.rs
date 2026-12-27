//! The benchmarks' workloads (bench/qml/Bench.qml), built in Rust into a
//! [`ChartData`]: the random walks and the moving points are made where the
//! chart reads them, so no frame's numbers pass through script. A scene
//! that made a million numbers in script would run into the engine's
//! watchdog before it drew them.
//!
//! Only with the `workload` feature: it is the benchmarks', not the API's.

use std::cell::Cell;

use ljos::prelude::*;

use crate::data::ChartData;

/// Makes and changes a benchmark's numbers in a `ChartData`, the same ones
/// from the same `seed` on every run.
///
/// ```qml
/// ChartData { id: points }
/// Workload { id: work }
/// Component.onCompleted: work.walks(points, 10, 1000)
/// ```
#[derive(Debug, Default, LjosObject)]
#[ljos(module = "Ljos.Charts", name = "Workload", extends = QtObject)]
pub struct Workload {
    #[ljos(base)]
    pub object: QtObject,
    /// Where the numbers start from.
    pub seed: i32,
    #[ljos(skip)]
    state: Cell<Option<u64>>,
}

/// The same pseudo-random numbers on every run, in [0, 1).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The `ChartData` a script handed over.
fn data_of(v: &Value) -> Option<ObjectId> {
    v.as_object()
}

/// The box the scattered points stay in: [0, `SCATTER_X`] × [0, `SCATTER_Y`].
const SCATTER_X: f64 = 100.0;
const SCATTER_Y: f64 = 50.0;

/// `v` brought back into [0, `top`] off the edge it passed, as a ball off
/// a wall. A step is under a unit, far less than the box, so once is enough.
fn within(v: f64, top: f64) -> f64 {
    if v < 0.0 {
        -v
    } else if v > top {
        2.0 * top - v
    } else {
        v
    }
}

fn walk(r: &mut Lcg, count: usize, from: f64) -> Vec<f64> {
    let mut prev = from;
    (0..count)
        .map(|_| {
            prev += r.next() * 10.0 - 5.0;
            prev
        })
        .collect()
}

#[ljos_impl]
impl Workload {
    /// `lines` random walks of `count` steps: column `x` is 0, 1, …, and
    /// columns `y0`, `y1`, … are the walks.
    #[ljos(invokable)]
    fn walks(cx: &Cx, data: Value, lines: i32, count: i32) {
        let Some(data) = data_of(&data) else { return };
        let (lines, count) = (lines.max(0) as usize, count.max(0) as usize);
        let mut r = Self::lcg(cx);
        let mut cols = vec![("x".to_owned(), (0..count).map(|i| i as f64).collect())];
        for l in 0..lines {
            cols.push((format!("y{l}"), walk(&mut r, count, 0.0)));
        }
        Self::keep(cx, &r);
        ChartData::set_columns(cx.engine, data, cols);
    }

    /// `count` points at whole numbers in [0, 100] × [0, 50], as columns
    /// `x` and `y`.
    #[ljos(invokable)]
    fn scatter(cx: &Cx, data: Value, count: i32) {
        let Some(data) = data_of(&data) else { return };
        let mut r = Self::lcg(cx);
        let mut x = Vec::with_capacity(count.max(0) as usize);
        let mut y = Vec::with_capacity(count.max(0) as usize);
        for _ in 0..count {
            x.push((r.next() * SCATTER_X).round());
            y.push((r.next() * SCATTER_Y).round());
        }
        Self::keep(cx, &r);
        ChartData::set_columns(cx.engine, data, vec![("x".into(), x), ("y".into(), y)]);
    }

    /// Moves every point of columns `x` and `y` by up to half a unit each
    /// way, inside the box [`scatter`](Self::scatter) made them in: a point
    /// that would leave it comes back off its edge. Left to wander, the
    /// points would spread without end and the chart's axes with them.
    #[ljos(invokable)]
    fn jitter(cx: &Cx, data: Value) {
        let Some(data) = data_of(&data) else { return };
        let mut r = Self::lcg(cx);
        ChartData::update(cx.engine, data, |cols| {
            for (name, c) in cols.iter_mut() {
                let top = match name.as_str() {
                    "x" => SCATTER_X,
                    "y" => SCATTER_Y,
                    _ => continue,
                };
                for v in c.iter_mut() {
                    *v = within(*v + r.next() - 0.5, top);
                }
            }
        });
        Self::keep(cx, &r);
    }

    /// Carries the walks on by `count` steps: column `x` counts on, and
    /// every other column walks on from its last value.
    #[ljos(invokable, name = "walkOn")]
    fn walk_on(cx: &Cx, data: Value, count: i32) {
        let Some(data) = data_of(&data) else { return };
        let count = count.max(0) as usize;
        let mut r = Self::lcg(cx);
        let more: Vec<(String, Vec<f64>)> = ChartData::with_columns(cx.engine, data, |cols| {
            cols.iter()
                .map(|(name, c)| {
                    let next = if name == "x" {
                        (c.len()..c.len() + count).map(|i| i as f64).collect()
                    } else {
                        walk(&mut r, count, c.last().copied().unwrap_or(0.0))
                    };
                    (name.clone(), next)
                })
                .collect()
        })
        .unwrap_or_default();
        Self::keep(cx, &r);
        let refs: Vec<(&str, &[f64])> = more
            .iter()
            .map(|(n, c)| (n.as_str(), c.as_slice()))
            .collect();
        ChartData::append(cx.engine, data, &refs);
    }
}

impl Workload {
    fn lcg(cx: &Cx) -> Lcg {
        let (seed, state) = cx
            .engine
            .with(cx.this, |w: &Workload| (w.seed, w.state.get()))
            .unwrap_or((0, None));
        Lcg(state.unwrap_or(seed as u64 ^ 0x9e37_79b9_7f4a_7c15))
    }

    /// Keeps where the numbers got to, for the next call to carry on from.
    fn keep(cx: &Cx, r: &Lcg) {
        let _ = cx
            .engine
            .with(cx.this, |w: &Workload| w.state.set(Some(r.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_that_would_leave_the_box_comes_back_off_its_edge() {
        assert_eq!(within(-0.25, 50.0), 0.25);
        assert_eq!(within(50.5, 50.0), 49.5);
        assert_eq!(within(12.0, 50.0), 12.0);
        assert_eq!(within(0.0, 50.0), 0.0);
        assert_eq!(within(50.0, 50.0), 50.0);
    }

    #[test]
    fn points_moved_frame_after_frame_stay_in_the_box_they_started_in() {
        let mut r = Lcg(7);
        let mut points: Vec<f64> = (0..1000).map(|_| (r.next() * SCATTER_Y).round()).collect();
        for _ in 0..10_000 {
            for v in points.iter_mut() {
                *v = within(*v + r.next() - 0.5, SCATTER_Y);
            }
        }
        let (low, high) = points
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        assert!(low >= 0.0 && high <= SCATTER_Y, "{low}..{high}");
        // Still spread over the box, not gathered at its edges.
        let middle = points.iter().filter(|v| (10.0..40.0).contains(*v)).count();
        assert!(middle > 500, "{middle} of 1000 in the middle");
    }
}
