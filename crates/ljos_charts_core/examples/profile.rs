//! Where a frame of the benchmark workloads (bench/qml/Bench.qml) spends its
//! time in the core, without a window, as the declared elements drive it:
//! the changed element's rows made into the core's values, the element put
//! in its place (`set_part`, `append_data`), and the chart laid out and
//! drawn into a scene.
//!
//! usage: cargo run --release -p ljos_charts_core --example profile [case…]
//!
//! A case is `lines:<m>x<n>`, `scatter:<n>` or `append:<n>+<inc>`; with none
//! it runs the cases of bench/RESULTS.md. Each prints the median over its
//! frames of each phase, in milliseconds.

use std::time::Instant;

use ljos_charts_core::{Anim, Chart, scene::Measure};
use serde_json::{Value, json};

/// Every glyph 7 px wide: the layout's text widths, which these cases barely use.
struct Fixed;

impl Measure for Fixed {
    fn width(&self, text: &str, size: f32, _bold: bool) -> f64 {
        text.chars().count() as f64 * f64::from(size) * 0.55
    }
}

/// The same pseudo-random numbers on every run.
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

fn walk(r: &mut Lcg, count: usize, from: f64, start: usize) -> Vec<[f64; 2]> {
    let mut prev = from;
    (0..count)
        .map(|i| {
            prev += r.next() * 10.0 - 5.0;
            [(start + i) as f64, prev]
        })
        .collect()
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn run(case: &str, frames: usize) {
    let mut r = Lcg(7);
    let mut chart = Chart::new();
    let (kind, arg) = case.split_once(':').expect("case is kind:args");
    let frames = std::env::var("FRAMES")
        .ok()
        .and_then(|f| f.parse().ok())
        .unwrap_or(frames);
    let anim = Anim {
        reveal: 1.0,
        morph: 1.0,
        reduced: false,
    };
    let size = (800.0, 600.0);
    let grid = json!({ "left": 50, "right": 50, "top": 20, "bottom": 50 });
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    let (mut y_min, mut y_max) = (-300.0, 300.0);
    let (mut inc, mut n) = (0, 0);
    let setup = match kind {
        "lines" => {
            let (m, count) = arg.split_once('x').unwrap();
            let (m, count): (usize, usize) = (m.parse().unwrap(), count.parse().unwrap());
            n = count;
            let series: Vec<Value> = (0..m)
                .map(|s| {
                    json!({
                        "type": "line", "data": walk(&mut r, count, 0.0, 0), "symbol": "none",
                        "lineStyle": { "width": 2, "color": format!("hsl({}, 70%, 50%)", (s * 360 / m) % 360) },
                        "large": true, "largeThreshold": 100
                    })
                })
                .collect();
            json!({ "animation": false, "grid": grid, "xAxis": { "type": "value", "min": 0, "max": count },
                    "yAxis": { "type": "value", "min": -300, "max": 300 }, "series": series })
        }
        "scatter" => {
            let count: usize = arg.parse().unwrap();
            for _ in 0..count {
                xs.push((r.next() * 100.0).round());
                ys.push((r.next() * 50.0).round());
            }
            let data: Vec<[f64; 2]> = xs.iter().zip(&ys).map(|(x, y)| [*x, *y]).collect();
            json!({ "animation": false, "grid": grid, "xAxis": { "type": "value", "min": -10, "max": 110 },
                    "yAxis": { "type": "value", "min": -10, "max": 60 },
                    "series": [{ "type": "scatter", "data": data, "symbolSize": 5,
                                 "itemStyle": { "color": "#00FF00" }, "large": true, "largeThreshold": 100 }] })
        }
        "append" => {
            let (count, step) = arg.split_once('+').unwrap();
            inc = step.parse().unwrap();
            let w = walk(&mut r, count.parse().unwrap(), 0.0, 0);
            xs = w.iter().map(|p| p[0]).collect();
            ys = w.iter().map(|p| p[1]).collect();
            json!({ "animation": false, "grid": grid, "xAxis": { "type": "value" },
                    "yAxis": { "type": "value", "scale": true },
                    "series": [{ "type": "line", "data": w, "symbol": "none", "large": true, "largeThreshold": 100 }] })
        }
        _ => panic!("no case {kind}"),
    };
    chart.set_option(&setup, true);
    chart.build(size, &Fixed, anim);

    let (mut rows_ms, mut set_ms, mut build_ms) = (vec![], vec![], vec![]);
    let mut marks = 0;
    let series = |data: Vec<[f64; 2]>, kind: &str| {
        let mut s = setup["series"][0].clone();
        s["data"] = json!(data);
        let _ = kind;
        s
    };
    for _ in 0..frames {
        let t0 = Instant::now();
        // What changed, as the element's part: the axis, or the series with
        // its rows; append hands over the new rows only.
        let (slot, part, more) = match kind {
            "lines" => {
                y_min -= 1.0;
                y_max += 1.0;
                let mut a = setup["yAxis"].clone();
                a["min"] = json!(y_min);
                a["max"] = json!(y_max);
                ("yAxis", Some(a), vec![])
            }
            "scatter" => {
                for i in 0..xs.len() {
                    xs[i] += r.next() - 0.5;
                    ys[i] += r.next() - 0.5;
                }
                let data: Vec<[f64; 2]> = xs.iter().zip(&ys).map(|(x, y)| [*x, *y]).collect();
                ("series", Some(series(data, kind)), vec![])
            }
            _ => {
                let w = walk(&mut r, inc, *ys.last().unwrap(), xs.len());
                xs.extend(w.iter().map(|p| p[0]));
                ys.extend(w.iter().map(|p| p[1]));
                ("series", None, w.iter().map(|p| json!(p)).collect())
            }
        };
        let t1 = Instant::now();
        match part {
            Some(p) => chart.set_part(slot, 0, p),
            None => chart.append_data(0, more),
        }
        let t2 = Instant::now();
        let scene = chart.build(size, &Fixed, anim);
        let t3 = Instant::now();
        marks = scene.marks.len();
        let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1e3;
        rows_ms.push(ms(t0, t1));
        set_ms.push(ms(t1, t2));
        build_ms.push(ms(t2, t3));
    }
    let _ = n;
    println!(
        "{case:<20} rows {:>8.2}  set {:>8.2}  build {:>8.2}  marks {marks}",
        median(&mut rows_ms),
        median(&mut set_ms),
        median(&mut build_ms),
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cases: Vec<&str> = if args.is_empty() {
        vec![
            "lines:100x100",
            "lines:500x500",
            "lines:1000x1000",
            "scatter:1000",
            "scatter:10000",
            "scatter:100000",
            "append:1000+100",
            "append:10000+1000",
            "append:100000+10000",
        ]
    } else {
        args.iter().map(String::as_str).collect()
    };
    for c in cases {
        run(
            c,
            if c.contains("1000x1000") || c.contains("100000") {
                5
            } else {
                20
            },
        );
    }
}
