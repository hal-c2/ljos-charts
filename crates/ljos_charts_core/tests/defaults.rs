//! What the chart takes when an option is left out, and what the options do
//! that go with it. The numbers are what ECharts 6 gives for the same options.

use ljos_charts_core::chart::Chart;
use ljos_charts_core::model::HitShape;
use ljos_charts_core::scene::{Estimate, Fill, Mark, Point};
use ljos_charts_core::{Anim, Step};
use serde_json::{Value, json};

const SIZE: (f64, f64) = (640.0, 400.0);

fn built(option: Value) -> Chart {
    let mut c = Chart::new();
    c.replace_option(option);
    c.build(SIZE, &Estimate, Anim::default());
    c
}

/// Every text drawn.
fn texts(c: &mut Chart) -> Vec<String> {
    let text = |m: &Mark| match m {
        Mark::Text(t) => Some(t.text.clone()),
        _ => None,
    };
    let scene = c.build(SIZE, &Estimate, Anim::default());
    scene.marks.iter().filter_map(text).collect()
}

fn axis(c: &Chart, key: &str) -> Value {
    let all = c.describe()["axes"].clone();
    let all = all.as_array().unwrap();
    all.iter().find(|a| a["axis"] == key).unwrap().clone()
}

/// The labels of an axis, as they are drawn.
fn labels(c: &Chart, key: &str) -> Vec<String> {
    let labels = axis(c, key)["labels"].clone();
    let text = |l: &Value| l["text"].as_str().unwrap().replace(',', "");
    labels.as_array().unwrap().iter().map(text).collect()
}

/// The ends of an axis, its first and its last value.
fn ends(c: &Chart, key: &str) -> [f64; 2] {
    let g = &c.layout().grids[0];
    let a = g.axes.iter().find(|a| a.key == key).unwrap();
    match &a.scale {
        ljos_charts_core::scale::Scale::Value(s) => s.extent,
        s => panic!("{s:?}"),
    }
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

#[test]
fn an_axis_without_a_type_is_a_category_axis_only_with_categories() {
    let kind = |x: Value, y: Value| {
        let c = built(json!({
            "xAxis": x, "yAxis": y,
            "series": [{"type": "bar", "data": [[1, 2], [2, 4]]}],
        }));
        ["x0", "y0"].map(|k| axis(&c, k)["type"].as_str().unwrap().to_owned())
    };
    assert_eq!(kind(json!({}), json!({})), ["value", "value"]);
    assert_eq!(kind(json!({"name": "n"}), json!({})), ["value", "value"]);
    assert_eq!(kind(json!({"data": ["A", "B"]}), json!({}))[0], "category");
    // An empty list is a list: the names may come later.
    assert_eq!(
        kind(json!({"type": "category", "data": []}), json!({}))[0],
        "category"
    );
    assert_eq!(
        kind(json!({}), json!({"data": ["A", "B", "C", "D", "E"]})),
        ["value", "category"]
    );
}

#[test]
fn bars_lie_down_beside_an_untyped_axis_with_the_categories() {
    let c = built(json!({
        "xAxis": {}, "yAxis": {"data": ["A", "B"]},
        "series": [{"type": "bar", "data": [3, 6]}],
    }));
    let width = |i| match c.layout().hit_of(0, i).unwrap().shape {
        HitShape::Rect(r) => r.w,
        ref s => panic!("{s:?}"),
    };
    assert!((width(1) - 2.0 * width(0)).abs() < 0.01);
}

fn log(x: Value, data: &[f64]) -> Chart {
    let mut axis = json!({"type": "log"});
    for (k, v) in x.as_object().unwrap() {
        axis[k] = v.clone();
    }
    let data: Vec<_> = data.iter().map(|v| json!([1, v])).collect();
    built(json!({"xAxis": {}, "yAxis": axis, "series": [{"type": "scatter", "data": data}]}))
}

#[test]
fn a_log_axis_starts_and_ends_where_it_is_told() {
    let at = |x: Value, data: &[f64]| labels(&log(x, data), "y0");
    let data = [3.0, 20.0, 300.0, 9000.0];
    assert_eq!(at(json!({}), &data), ["1", "10", "100", "1000", "10000"]);
    assert_eq!(
        at(json!({"min": 2}), &data),
        ["2", "10", "100", "1000", "10000"]
    );
    assert_eq!(
        at(json!({"max": 2000}), &data),
        ["1", "10", "100", "1000", "2000"]
    );
    assert_eq!(
        at(json!({"min": 5, "max": 500}), &data),
        ["5", "10", "100", "500"]
    );
}

#[test]
fn a_log_axis_goes_by_the_powers_of_its_base() {
    let c = log(
        json!({"logBase": 2, "min": 3, "max": 100}),
        &[3.0, 20.0, 90.0],
    );
    assert_eq!(labels(&c, "y0"), ["3", "4", "8", "16", "32", "64", "100"]);
    // One value has the powers beside it.
    assert!(close(ends(&log(json!({}), &[50.0]), "y0"), [0.0, 3.0]));
}

#[test]
fn boundary_gap_gives_an_axis_room_round_its_data() {
    let at = |y: Value| {
        let mut axis = json!({"type": "value"});
        for (k, v) in y.as_object().unwrap() {
            axis[k] = v.clone();
        }
        ends(
            &built(json!({
                "xAxis": {"data": ["A", "B"]}, "yAxis": axis,
                "series": [{"type": "line", "data": [20, 60]}],
            })),
            "y0",
        )
    };
    let gap = json!(["10%", "20%"]);
    assert_eq!(at(json!({"scale": true})), [20.0, 60.0]);
    let room = json!({"scale": true, "boundaryGap": gap});
    assert_eq!(at(room), [10.0, 70.0]);
    // An end that is written stands.
    assert_eq!(at(json!({"min": 0, "boundaryGap": gap})), [0.0, 70.0]);
    assert_eq!(
        at(json!({"scale": true, "boundaryGap": [0, "50%"]})),
        [20.0, 80.0]
    );
}

/// The y axis under a window of its own, over the values 20 to 60.
fn windowed(zoom: Value, y: Value, stack: bool) -> [f64; 2] {
    let mut axis = json!({"type": "value"});
    for (k, v) in y.as_object().unwrap() {
        axis[k] = v.clone();
    }
    let mut series = json!({"type": "line", "data": [20, 60]});
    let series = if stack {
        series["stack"] = json!("s");
        json!([series, series])
    } else {
        json!([series])
    };
    let mut z = json!({"type": "inside", "yAxisIndex": 0, "filterMode": "none"});
    for (k, v) in zoom.as_object().unwrap() {
        z[k] = v.clone();
    }
    let c = built(json!({
        "xAxis": {"data": ["A", "B"]}, "yAxis": axis, "dataZoom": z, "series": series,
    }));
    let a = &c.layout().grids[0].axes.iter().find(|a| a.key == "y0");
    let a = a.unwrap();
    [a.start, a.end]
}

#[test]
fn a_window_in_percent_is_of_what_the_axis_would_show() {
    let of = |start: f64, end: f64| json!({"start": start, "end": end});
    let plain = json!({});
    assert!(close(
        windowed(of(50.0, 100.0), plain.clone(), false),
        [30.0, 60.0]
    ));
    assert!(close(
        windowed(of(0.0, 50.0), plain.clone(), false),
        [0.0, 30.0]
    ));
    assert!(close(
        windowed(of(25.0, 75.0), plain.clone(), false),
        [15.0, 45.0]
    ));
    assert!(close(windowed(of(50.0, 100.0), plain, true), [60.0, 120.0]));
    let to_200 = json!({"max": 200});
    assert!(close(
        windowed(of(50.0, 100.0), to_200, false),
        [100.0, 200.0]
    ));
}

#[test]
fn a_filter_mode_says_what_becomes_of_an_item_outside_the_window() {
    let items = |mode: &str| {
        let c = built(json!({
            "xAxis": {"type": "value", "min": 0, "max": 10}, "yAxis": {},
            "dataZoom": {"type": "inside", "startValue": 4, "endValue": 6, "filterMode": mode},
            "series": [{"type": "scatter", "data": [[1, 5], [5, 7], [9, 40]]}],
        }));
        let drawn = c.layout().all_hits().map(|h| h.index).collect::<Vec<_>>();
        (drawn, ends(&c, "y0")[1])
    };
    // The y axis fits what is left.
    assert_eq!(items("filter"), (vec![1], 8.0));
    assert_eq!(items("weakFilter"), (vec![1], 8.0));
    assert_eq!(items("empty").0, [1]);
    // None is taken out, so the axis still has room for all.
    assert_eq!(items("none").1, 40.0);
}

#[test]
fn a_weak_filter_keeps_an_item_that_spans_the_window() {
    let open = |mode: &str| {
        let c = built(json!({
            "xAxis": {"data": ["A", "B"]}, "yAxis": {"scale": true},
            "dataZoom": {"type": "inside", "yAxisIndex": 0, "startValue": 20, "endValue": 30, "filterMode": mode},
            // Open, close, lowest, highest: A goes through the window, B is under it.
            "series": [{"type": "candlestick", "data": [[22, 28, 10, 50], [2, 3, 1, 4]]}],
        }));
        c.layout().all_hits().map(|h| h.index).collect::<Vec<_>>()
    };
    assert!(open("filter").is_empty());
    assert_eq!(open("weakFilter"), [0]);
}

#[test]
fn a_least_span_over_the_greatest_is_the_one_that_holds() {
    let mut c = built(json!({
        "xAxis": {"data": ["A", "B"]}, "yAxis": {},
        "dataZoom": {"type": "inside", "minSpan": 80, "maxSpan": 20},
        "series": [{"type": "bar", "data": [1, 2]}],
    }));
    let p = c.point_of("grid:0").unwrap();
    c.pointer_move(p);
    c.wheel(p, 3.0);
    c.build(SIZE, &Estimate, Anim::default());
    assert_eq!(c.layout().all_hits().count(), 2);
}

#[test]
fn a_zoom_without_an_axis_takes_all_of_the_first_grid_s() {
    let c = built(json!({
        "grid": [{"bottom": "60%"}, {"top": "60%"}],
        "xAxis": [
            {"data": ["A", "B", "C", "D"]},
            {"data": ["a", "b", "c", "d"], "position": "top"},
            {"data": ["1", "2", "3", "4"], "gridIndex": 1},
        ],
        "yAxis": [{}, {"gridIndex": 1}],
        "dataZoom": {"type": "slider", "start": 50, "end": 100},
        "series": [
            {"type": "line", "data": [1, 2, 3, 4]},
            {"type": "line", "data": [1, 2, 3, 4], "xAxisIndex": 1},
            {"type": "line", "data": [1, 2, 3, 4], "xAxisIndex": 2, "yAxisIndex": 1},
        ],
    }));
    assert_eq!(axis(&c, "x0")["ticks"], json!(["C", "D"]));
    assert_eq!(axis(&c, "x1")["ticks"], json!(["c", "d"]));
    assert_eq!(axis(&c, "x2")["ticks"], json!(["1", "2", "3", "4"]));
}

#[test]
fn numbers_on_their_own_are_a_funnel_s_gauge_s_and_radar_s_items() {
    let c = built(json!({"series": [{"type": "funnel", "data": [60, 40]}]}));
    assert_eq!(c.layout().all_hits().count(), 2);
    let mut c = built(json!({"series": [{"type": "gauge", "data": [40]}]}));
    assert!(texts(&mut c).contains(&"40".to_owned()));
    let c = built(json!({
        "radar": {"indicator": [{"max": 9}, {"max": 9}, {"max": 9}]},
        "series": [{"type": "radar", "data": [[1, 2, 3]]}],
    }));
    assert!(c.layout().all_hits().count() > 0);
}

#[test]
fn a_gauge_s_number_counts_only_when_told_to() {
    let half_in = |detail: Value| {
        let mut c = Chart::new();
        c.replace_option(json!({
            "series": [{"type": "gauge", "detail": detail, "axisLabel": {"show": false},
                "data": [{"value": 80}]}],
        }));
        let reveal = 0.3;
        let scene = c.build(
            SIZE,
            &Estimate,
            Anim {
                reveal,
                ..Anim::default()
            },
        );
        scene
            .marks
            .iter()
            .any(|m| matches!(m, Mark::Text(t) if t.text == "80"))
    };
    assert!(half_in(json!({})));
    assert!(!half_in(json!({"valueAnimation": true})));
}

/// How many marks of a scene are as faint as what is outside a focus.
fn faint(c: &mut Chart) -> usize {
    let scene = c.build(SIZE, &Estimate, Anim::default());
    let alpha = |m: &Mark| match m {
        Mark::Rect { fill, stroke, .. } | Mark::Path { fill, stroke, .. } => match (fill, stroke) {
            (Some(Fill::Solid(c)), _) => c.a,
            (None, Some(s)) => s.color.a,
            _ => 1.0,
        },
        _ => 1.0,
    };
    let alphas = scene.marks.iter().map(alpha);
    alphas.filter(|a| *a > 0.0 && *a <= 0.11).count()
}

/// Whether anything fades with the pointer over `over`.
fn fades(option: Value, over: &str) -> bool {
    let mut c = built(option);
    let rest = faint(&mut c);
    let p = c.point_of(over).unwrap();
    c.pointer_move(p);
    faint(&mut c) > rest
}

#[test]
fn a_focus_fades_what_it_does_not_hold() {
    let bars = |focus: Value, scope: Value| {
        json!({
            "xAxis": {"data": ["A", "B"]}, "yAxis": {},
            "series": [
                {"type": "bar", "data": [1, 2], "emphasis": {"focus": focus, "blurScope": scope}},
                {"type": "bar", "data": [3, 4]},
            ],
        })
    };
    assert!(!fades(bars(json!("none"), Value::Null), "item:0:0"));
    // The other series, and with `self` the series' own other item too.
    assert!(fades(bars(json!("series"), Value::Null), "item:0:0"));
    assert!(fades(bars(json!("self"), Value::Null), "item:0:0"));
    assert!(!fades(bars(json!("series"), json!("series")), "item:0:0"));
    assert!(fades(bars(json!("self"), json!("series")), "item:0:0"));
    // The focus is that of the series the pointer is on.
    assert!(!fades(bars(json!("series"), Value::Null), "item:1:0"));
}

#[test]
fn a_focus_reaches_another_grid_only_with_the_whole_chart_for_its_scope() {
    let two = |scope: Value| {
        json!({
            "grid": [{"bottom": "60%"}, {"top": "60%"}],
            "xAxis": [{"data": ["A"]}, {"data": ["A"], "gridIndex": 1}],
            "yAxis": [{}, {"gridIndex": 1}],
            "series": [
                {"type": "bar", "data": [1], "emphasis": {"focus": "self", "blurScope": scope}},
                {"type": "bar", "data": [3], "xAxisIndex": 1, "yAxisIndex": 1},
            ],
        })
    };
    assert!(!fades(two(Value::Null), "item:0:0"));
    assert!(fades(two(json!("global")), "item:0:0"));
}

#[test]
fn a_sunburst_fades_all_but_what_is_under_the_pointer_and_a_graph_its_neighbours() {
    let sunburst = |emphasis: Value| {
        json!({"series": [{"type": "sunburst", "emphasis": emphasis, "data": [
            {"name": "a", "value": 1, "children": [{"name": "b", "value": 1}]},
            {"name": "c", "value": 1},
        ]}]})
    };
    assert!(fades(sunburst(json!({})), "item:0:0"));
    assert!(!fades(sunburst(json!({"focus": "none"})), "item:0:0"));

    let graph = |links: Value| {
        json!({"series": [{"type": "graph", "emphasis": {"focus": "adjacency"},
            "data": [{"name": "a", "x": 0, "y": 0}, {"name": "b", "x": 9, "y": 9}],
            "links": links,
        }]})
    };
    assert!(!fades(
        graph(json!([{"source": "a", "target": "b"}])),
        "item:0:0"
    ));
    assert!(fades(graph(json!([])), "item:0:0"));
}

#[test]
fn a_heatmap_is_coloured_by_the_dimension_its_visual_map_names() {
    let colours = |vm: Value| {
        let c = built(json!({
            "xAxis": {"data": ["A", "B"]}, "yAxis": {"data": ["m", "n"]}, "visualMap": vm,
            "series": [{"type": "heatmap", "data": [[0, 0, 5, 1], [1, 1, 5, 9]]}],
        }));
        c.layout()
            .all_hits()
            .map(|h| h.color.css())
            .collect::<Vec<_>>()
    };
    let map = |d: Value| json!({"min": 0, "max": 10, "dimension": d, "inRange": {"color": ["#000000", "#ffffff"]}});
    let own = colours(map(Value::Null));
    assert_eq!(own[0], own[1]);
    assert_eq!(colours(map(json!(2))), own);
    for d in [1, 3] {
        let c = colours(map(json!(d)));
        assert_ne!(c[0], c[1], "dimension {d}");
    }
}

fn two_areas() -> Value {
    json!({
        "tooltip": {"trigger": "axis"},
        "grid": [{"bottom": "60%"}, {"top": "60%"}],
        "xAxis": [
            {"data": ["A", "B", "C"]},
            {"data": ["A", "B", "C"], "gridIndex": 1},
        ],
        "yAxis": [{}, {"gridIndex": 1}],
        "series": [
            {"type": "line", "name": "over", "data": [1, 2, 3]},
            {"type": "line", "name": "under", "data": [4, 5, 6], "xAxisIndex": 1, "yAxisIndex": 1},
        ],
    })
}

#[test]
fn keys_across_the_axis_go_to_the_next_plot_area_at_the_same_category() {
    let mut c = built(two_areas());
    let mut press = |s| {
        let took = c.step(s).is_some();
        c.build(SIZE, &Estimate, Anim::default());
        (took, c.tooltip_text().to_owned())
    };
    // Nothing is shown yet, so there is nowhere to go down from.
    assert!(!press(Step::Down).0);
    press(Step::First);
    assert_eq!(press(Step::Right).1, "B\nover: 2");
    assert_eq!(press(Step::Down), (true, "B\nunder: 5".into()));
    // At the last one the key is not taken, and the tooltip stays.
    assert_eq!(press(Step::Down), (false, "B\nunder: 5".into()));
    assert_eq!(press(Step::Left).1, "A\nunder: 4");
    assert_eq!(press(Step::Up), (true, "A\nover: 1".into()));
    assert!(!press(Step::Up).0);
}

#[test]
fn a_slider_s_handle_is_as_thick_as_it_is_told_and_gone_at_nothing() {
    let slider = |size: Value| {
        let c = built(json!({
            "xAxis": {"data": ["A", "B", "C"]}, "yAxis": {},
            "dataZoom": {"type": "slider", "moveHandleSize": size},
            "series": [{"type": "line", "data": [1, 2, 3]}],
        }));
        let s = &c.layout().sliders[0];
        let under = Point::new(s.frame.x + s.frame.w / 2.0, s.frame.bottom() + 9.0);
        (s.move_handle, under.y < s.frame.bottom() + s.move_handle)
    };
    assert_eq!(slider(Value::Null).0, 7.0);
    assert_eq!(slider(json!(20)), (20.0, true));
    assert_eq!(slider(json!(0)), (0.0, false));
}
