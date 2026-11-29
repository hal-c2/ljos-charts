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
#[derive(Debug, Default, QmlObject)]
#[qml(module = "Ljos.Charts", name = "Workload", extends = QtObject)]
pub struct Workload {
    #[qml(base)]
    pub object: QtObject,
    /// Where the numbers start from.
    pub seed: i32,
    #[qml(skip)]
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
    match v {
        Value::Object(id) => Some(*id),
        _ => None,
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

#[qml_impl]
impl Workload {
    /// `lines` random walks of `count` steps: column `x` is 0, 1, …, and
    /// columns `y0`, `y1`, … are the walks.
    #[qml(invokable)]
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
    #[qml(invokable)]
    fn scatter(cx: &Cx, data: Value, count: i32) {
        let Some(data) = data_of(&data) else { return };
        let mut r = Self::lcg(cx);
        let mut x = Vec::with_capacity(count.max(0) as usize);
        let mut y = Vec::with_capacity(count.max(0) as usize);
        for _ in 0..count {
            x.push((r.next() * 100.0).round());
            y.push((r.next() * 50.0).round());
        }
        Self::keep(cx, &r);
        ChartData::set_columns(cx.engine, data, vec![("x".into(), x), ("y".into(), y)]);
    }

    /// Moves every point of columns `x` and `y` by up to half a unit each way.
    #[qml(invokable)]
    fn jitter(cx: &Cx, data: Value) {
        let Some(data) = data_of(&data) else { return };
        let mut r = Self::lcg(cx);
        ChartData::update(cx.engine, data, |cols| {
            for (_, c) in cols.iter_mut().filter(|(n, _)| n == "x" || n == "y") {
                for v in c.iter_mut() {
                    *v += r.next() - 0.5;
                }
            }
        });
        Self::keep(cx, &r);
    }

    /// Carries the walks on by `count` steps: column `x` counts on, and
    /// every other column walks on from its last value.
    #[qml(invokable, name = "walkOn")]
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
